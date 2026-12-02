//! Core `DHV3` encrypted server relay state machine (`Noise_NK` hybrid `X25519` + `HKDF-SHA256` +
//! `ChaCha20-Poly1305`) with post-handshake UE4 authorization, make-before-break replay defense,
//! and per-peer / global rate limiting.

use std::collections::HashMap;

use dh_voice_proto::consts::{
    MAX_PACKET_SIZE, MAX_PEER_MAP_ENTRIES_BYTES, MIN_PEER_SLOT, PEER_MAP_ENTRY_OVERHEAD, ZERO_PSK,
};
use dh_voice_proto::{
    decode_data_header, decode_outer_header, random_bytes_16, random_nonzero_session_id,
    server_decrypt_hello_init, server_finish_handshake, Dhv3DataHeader, Dhv3Message,
    Dhv3OuterHeader, PacketKind, ParsedHelloInit, PeerMapEntry, ProtoError, ServerStaticIdentity,
    SessionRx, SessionTx,
};

use crate::consts::identity::{
    SERVER_STATIC_PUBLIC_KEY, SERVER_STATIC_SECRET_MASK, SERVER_STATIC_SECRET_MASKED,
};
use crate::consts::relay::{
    GAME_PEER_AUTH_TTL_MS, GLOBAL_RELAY_BURST_PACKETS, GLOBAL_RELAY_RATE_PER_SEC,
    HELLO_BURST_PACKETS, HELLO_RATE_PER_SEC, MAX_AUTHORIZED_GAME_PEERS, MAX_PENDING_SESSIONS,
    MAX_SERVER_PEER_SLOT, MAX_SERVER_VOICE_PAYLOAD, MAX_VOICE_PEERS, PENDING_SESSION_TTL_MS,
    STALE_SWEEP_INTERVAL_MS, VOICE_BURST_PACKETS, VOICE_PEER_TIMEOUT_MS, VOICE_RATE_PER_SEC,
};
use crate::logger::log_line;
use crate::relay::endpoint::is_valid_server_uid;
use crate::structs::relay::{
    InboundVoiceFrame, OutboundControlPacket, PeerEndpoint, PeerKey, PendingVoiceSession,
    RelayDispatch, RelayEngine, SocketRelayState, TokenBucket, VoicePeerEntry,
};

impl SocketRelayState {
    /// Creates a fresh per-socket relay state with a new CSPRNG per-match `match_salt`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            match_salt: random_bytes_16(),
            authorized_game_peers: HashMap::new(),
            hello_limiters: HashMap::new(),
            pending_sessions: HashMap::new(),
            voice_peers: HashMap::new(),
            global_voice_limiter: None,
            last_sweep_ms: 0,
        }
    }
}

impl Default for SocketRelayState {
    /// Delegates to [`SocketRelayState::new`] so every socket receives a fresh `match_salt`.
    fn default() -> Self {
        Self::new()
    }
}

impl RelayEngine {
    /// Creates an empty relay engine loaded with the build-embedded server static `X25519` identity.
    #[must_use]
    pub fn new() -> Self {
        let identity: ServerStaticIdentity = match ServerStaticIdentity::from_masked_bytes(
            &SERVER_STATIC_SECRET_MASKED,
            &SERVER_STATIC_SECRET_MASK,
            &SERVER_STATIC_PUBLIC_KEY,
        ) {
            Ok(id) => id,
            Err(_err) => {
                log_line("CRITICAL: embedded server static X25519 identity failed unmask check; falling back to ephemeral identity");
                ServerStaticIdentity::generate()
            }
        };
        Self::with_identity(identity)
    }

    /// Creates an empty relay engine with an explicit [`ServerStaticIdentity`] (for unit tests).
    #[must_use]
    pub fn with_identity(identity: ServerStaticIdentity) -> Self {
        Self {
            identity,
            sockets: HashMap::new(),
        }
    }

    /// Returns the server's 32-byte `X25519` static public key.
    #[must_use]
    pub const fn server_public_key(&self) -> &[u8; 32] {
        self.identity.public_key()
    }

    /// Records or refreshes a post-handshake authenticated UE4 `UIpConnection` peer endpoint
    /// in the 30-second authorization table.
    ///
    /// Called EXCLUSIVELY from `UNetConnection::ReceivedPacket` (never from raw `RecvFrom`),
    /// enforcing `MAX_AUTHORIZED_GAME_PEERS` (`64`) per socket via expiry pruning + LRU eviction.
    pub fn record_authenticated_peer(
        &mut self,
        socket_handle: usize,
        peer: PeerEndpoint,
        now_ms: u64,
    ) {
        let peer_key: PeerKey = peer.canonical_key();
        let state: &mut SocketRelayState = self.sockets.entry(socket_handle).or_default();
        if let Some(seen) = state.authorized_game_peers.get_mut(&peer_key) {
            *seen = now_ms;
            return;
        }

        if state.authorized_game_peers.len() >= MAX_AUTHORIZED_GAME_PEERS {
            state
                .authorized_game_peers
                .retain(|_key: &PeerKey, seen: &mut u64| {
                    now_ms.saturating_sub(*seen) <= GAME_PEER_AUTH_TTL_MS
                });
            state
                .hello_limiters
                .retain(|key: &PeerKey, _b: &mut TokenBucket| {
                    state.authorized_game_peers.contains_key(key)
                });
        }

        if state.authorized_game_peers.len() >= MAX_AUTHORIZED_GAME_PEERS {
            let oldest: Option<PeerKey> = state
                .authorized_game_peers
                .iter()
                .min_by_key(|(_key, seen): &(&PeerKey, &u64)| **seen)
                .map(|(key, _seen): (&PeerKey, &u64)| *key);
            if let Some(evict_key) = oldest {
                state.authorized_game_peers.remove(&evict_key);
                state.hello_limiters.remove(&evict_key);
            }
        }

        state.authorized_game_peers.insert(peer_key, now_ms);
    }

    /// Processes an incoming `DHV3` datagram on `socket_handle` from `sender`.
    ///
    /// Hard fail-closed: rejects legacy `v2` plaintext packets, unauthorized endpoints (0x
    /// amplification against spoofed IPs), forged/replayed AEAD frames, oversized payloads
    /// (`> 512 B` Opus), and invalid UIDs.
    #[must_use]
    pub fn handle_dhv2_packet(
        &mut self,
        socket_handle: usize,
        sender: PeerEndpoint,
        packet_buf: &mut [u8],
        now_ms: u64,
    ) -> RelayDispatch {
        let Some(state): Option<&mut SocketRelayState> = self.sockets.get_mut(&socket_handle)
        else {
            return RelayDispatch::Drop;
        };

        let sender_key: PeerKey = sender.canonical_key();
        if !is_authorized_game_peer(state, sender_key, now_ms) {
            return RelayDispatch::Drop;
        }

        let evicted: bool = sweep_stale_peers(state, now_ms, false);

        let Ok(outer): Result<Dhv3OuterHeader, ProtoError> = decode_outer_header(packet_buf) else {
            return eviction_control_or_drop(state, evicted);
        };

        match outer.kind {
            PacketKind::HelloInit => handle_hello_init(
                &self.identity,
                state,
                sender,
                sender_key,
                packet_buf,
                now_ms,
                evicted,
            ),
            PacketKind::Data => {
                handle_data_packet(state, sender, sender_key, packet_buf, now_ms, evicted)
            }
            PacketKind::HelloAck => eviction_control_or_drop(state, evicted),
        }
    }

    /// Removes all authorized game peers, pending handshakes, rate limiters, and active voice peers
    /// for a closed socket.
    pub fn on_socket_closed(&mut self, socket_handle: usize) {
        self.sockets.remove(&socket_handle);
    }

    /// Returns the number of active authenticated voice peers registered on `socket_handle`.
    #[must_use]
    pub fn active_voice_peer_count(&self, socket_handle: usize) -> usize {
        self.sockets
            .get(&socket_handle)
            .map_or(0, |state: &SocketRelayState| state.voice_peers.len())
    }

    /// Returns the number of unconfirmed pending `Noise_NK` handshakes staged on `socket_handle`.
    #[must_use]
    pub fn pending_session_count(&self, socket_handle: usize) -> usize {
        self.sockets
            .get(&socket_handle)
            .map_or(0, |state: &SocketRelayState| state.pending_sessions.len())
    }
}

impl Default for RelayEngine {
    /// Delegates to [`RelayEngine::new`].
    fn default() -> Self {
        Self::new()
    }
}

/// Returns `true` if `peer_key` passed post-handshake UE4 packet authentication within the 30s TTL.
fn is_authorized_game_peer(state: &SocketRelayState, peer_key: PeerKey, now_ms: u64) -> bool {
    state
        .authorized_game_peers
        .get(&peer_key)
        .is_some_and(|seen: &u64| now_ms.saturating_sub(*seen) <= GAME_PEER_AUTH_TTL_MS)
}

/// Periodically prunes expired game-peer authorizations, stale pending handshakes, idle rate
/// limiters, and silent voice peers.
fn sweep_stale_peers(state: &mut SocketRelayState, now_ms: u64, force: bool) -> bool {
    if !force && now_ms.saturating_sub(state.last_sweep_ms) < STALE_SWEEP_INTERVAL_MS {
        return false;
    }
    state.last_sweep_ms = now_ms;

    state
        .authorized_game_peers
        .retain(|_key: &PeerKey, seen: &mut u64| {
            now_ms.saturating_sub(*seen) <= GAME_PEER_AUTH_TTL_MS
        });
    state
        .hello_limiters
        .retain(|key: &PeerKey, _b: &mut TokenBucket| {
            state.authorized_game_peers.contains_key(key)
        });
    state
        .pending_sessions
        .retain(|_key: &PeerKey, pending: &mut PendingVoiceSession| {
            now_ms.saturating_sub(pending.created_ms) <= PENDING_SESSION_TTL_MS
        });

    let before_count: usize = state.voice_peers.len();
    state
        .voice_peers
        .retain(|_key: &PeerKey, entry: &mut VoicePeerEntry| {
            now_ms.saturating_sub(entry.last_seen_ms) <= VOICE_PEER_TIMEOUT_MS
        });
    state.voice_peers.len() != before_count
}

/// Allocates the lowest unused peer slot in `1..=16` across active and pending sessions.
fn allocate_free_slot(state: &SocketRelayState, ignore_key: Option<PeerKey>) -> Option<u16> {
    let mut used_mask: u32 = 0;
    for (key, entry) in &state.voice_peers {
        if ignore_key == Some(*key) {
            continue;
        }
        if entry.peer_slot <= MAX_SERVER_PEER_SLOT {
            used_mask |= 1u32 << u32::from(entry.peer_slot);
        }
    }
    for (key, pending) in &state.pending_sessions {
        if ignore_key == Some(*key) {
            continue;
        }
        if pending.peer_slot <= MAX_SERVER_PEER_SLOT {
            used_mask |= 1u32 << u32::from(pending.peer_slot);
        }
    }
    (MIN_PEER_SLOT..=MAX_SERVER_PEER_SLOT)
        .find(|candidate: &u16| (used_mask & (1u32 << u32::from(*candidate))) == 0)
}

/// Generates a non-zero `session_id` guaranteed not to collide with active or pending sessions.
fn allocate_unique_session_id(state: &SocketRelayState) -> u32 {
    loop {
        let candidate: u32 = random_nonzero_session_id();
        let active_collision: bool = state
            .voice_peers
            .values()
            .any(|p: &VoicePeerEntry| p.tx.session_id() == candidate);
        let pending_collision: bool = state
            .pending_sessions
            .values()
            .any(|p: &PendingVoiceSession| p.tx.session_id() == candidate);
        if !active_collision && !pending_collision {
            return candidate;
        }
    }
}

/// Collects the active voice roster sorted by `peer_slot` within the `MAX_PEER_MAP_ENTRIES_BYTES` cap.
fn build_peer_map_entries(state: &SocketRelayState) -> Vec<PeerMapEntry> {
    let mut ordered: Vec<&VoicePeerEntry> = state.voice_peers.values().collect();
    ordered.sort_by_key(|entry: &&VoicePeerEntry| entry.peer_slot);

    let mut entries: Vec<PeerMapEntry> = Vec::with_capacity(ordered.len());
    let mut byte_budget: usize = 0;
    for peer in ordered {
        let needed: usize = PEER_MAP_ENTRY_OVERHEAD.saturating_add(peer.uid.len());
        if byte_budget.saturating_add(needed) > MAX_PEER_MAP_ENTRIES_BYTES {
            break;
        }
        byte_budget = byte_budget.saturating_add(needed);
        entries.push(PeerMapEntry {
            peer_slot: peer.peer_slot,
            uid: peer.uid.clone(),
        });
    }
    entries
}

/// Encrypts a `PeerMap` snapshot individually for every active peer under its own `k_s2c`.
fn build_peer_map_broadcast(state: &SocketRelayState) -> Vec<OutboundControlPacket> {
    if state.voice_peers.is_empty() {
        return Vec::new();
    }
    let entries: Vec<PeerMapEntry> = build_peer_map_entries(state);
    let mut ordered_peers: Vec<&VoicePeerEntry> = state.voice_peers.values().collect();
    ordered_peers.sort_by_key(|peer: &&VoicePeerEntry| peer.peer_slot);

    let mut out: Vec<OutboundControlPacket> = Vec::with_capacity(ordered_peers.len());
    let mut scratch: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    for peer in ordered_peers {
        if let Ok(len) = peer.tx.encrypt_peer_map_into(&mut scratch, &entries) {
            out.push(OutboundControlPacket {
                target: peer.endpoint,
                payload: scratch[..len].to_vec(),
            });
        }
    }
    out
}

/// Emits an encrypted `PeerMap` broadcast if stale peers were evicted, otherwise drops the packet.
fn eviction_control_or_drop(state: &SocketRelayState, evicted: bool) -> RelayDispatch {
    if evicted {
        let broadcasts: Vec<OutboundControlPacket> = build_peer_map_broadcast(state);
        if !broadcasts.is_empty() {
            return RelayDispatch::SendControl(broadcasts);
        }
    }
    RelayDispatch::Drop
}

/// Authenticates `HelloInit`, enforces rate limiting, generates fresh ephemeral `S_eph` & `HelloAck`,
/// and stages a make-before-break pending session without disrupting any active session.
fn handle_hello_init(
    identity: &ServerStaticIdentity,
    state: &mut SocketRelayState,
    sender: PeerEndpoint,
    sender_key: PeerKey,
    packet_buf: &[u8],
    now_ms: u64,
    evicted: bool,
) -> RelayDispatch {
    let Ok(parsed): Result<ParsedHelloInit, ProtoError> =
        server_decrypt_hello_init(identity, &ZERO_PSK, packet_buf)
    else {
        return eviction_control_or_drop(state, evicted);
    };

    if !is_valid_server_uid(&parsed.uid) {
        return eviction_control_or_drop(state, evicted);
    }

    let hello_bucket: &mut TokenBucket = state
        .hello_limiters
        .entry(sender_key)
        .or_insert_with(|| TokenBucket::new_full(HELLO_BURST_PACKETS, now_ms));
    if !hello_bucket.try_consume(1, now_ms, HELLO_RATE_PER_SEC, HELLO_BURST_PACKETS) {
        return eviction_control_or_drop(state, evicted);
    }

    let mut roster_changed: bool = evicted;
    let candidate_slot: u16 = if let Some(existing) = state.voice_peers.get(&sender_key) {
        existing.peer_slot
    } else if let Some(reused_slot) = state
        .voice_peers
        .values()
        .find(|entry: &&VoicePeerEntry| entry.uid == parsed.uid)
        .map(|entry: &VoicePeerEntry| entry.peer_slot)
    {
        reused_slot
    } else if let Some(existing_pending) = state.pending_sessions.get(&sender_key) {
        existing_pending.peer_slot
    } else {
        let first_try: Option<u16> = allocate_free_slot(state, Some(sender_key));
        if let Some(slot) = first_try {
            slot
        } else {
            let forced_eviction: bool = sweep_stale_peers(state, now_ms, true);
            if forced_eviction {
                roster_changed = true;
            }
            let Some(retry_slot): Option<u16> = allocate_free_slot(state, Some(sender_key)) else {
                return eviction_control_or_drop(state, roster_changed);
            };
            retry_slot
        }
    };

    if !state.pending_sessions.contains_key(&sender_key)
        && state.pending_sessions.len() >= MAX_PENDING_SESSIONS
    {
        if sweep_stale_peers(state, now_ms, true) {
            roster_changed = true;
        }
        if state.pending_sessions.len() >= MAX_PENDING_SESSIONS {
            let oldest_pending: Option<PeerKey> = state
                .pending_sessions
                .iter()
                .min_by_key(|(_k, p): &(&PeerKey, &PendingVoiceSession)| p.created_ms)
                .map(|(k, _p): (&PeerKey, &PendingVoiceSession)| *k);
            if let Some(evict_pending) = oldest_pending {
                state.pending_sessions.remove(&evict_pending);
            }
        }
    }

    let session_id: u32 = allocate_unique_session_id(state);
    let mut ack_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let Ok((tx, rx, ack_len)): Result<(SessionTx, SessionRx, usize), ProtoError> =
        server_finish_handshake(
            &parsed,
            &state.match_salt,
            &ZERO_PSK,
            candidate_slot,
            session_id,
            &mut ack_buf,
        )
    else {
        return eviction_control_or_drop(state, roster_changed);
    };

    state.pending_sessions.insert(
        sender_key,
        PendingVoiceSession {
            peer_slot: candidate_slot,
            endpoint: sender,
            uid: parsed.uid.clone(),
            created_ms: now_ms,
            tx,
            rx,
        },
    );

    let mut outbound: Vec<OutboundControlPacket> = Vec::new();
    outbound.push(OutboundControlPacket {
        target: sender,
        payload: ack_buf[..ack_len].to_vec(),
    });
    if roster_changed {
        outbound.extend(build_peer_map_broadcast(state));
    }
    RelayDispatch::SendControl(outbound)
}

/// Promotes a verified `PendingVoiceSession` into `voice_peers` atomically, evicting any stale
/// endpoint claiming the same `uid` only after verifying slot & capacity availability and
/// cryptographic proof of possession (`k_c2s`).
///
/// Returns `Some(roster_changed)` on promotion, or `None` without mutating `voice_peers` if the
/// negotiated `peer_slot` was claimed by another peer or the peer table is full.
fn promote_pending_session(
    state: &mut SocketRelayState,
    sender_key: PeerKey,
    sender: PeerEndpoint,
    pending: PendingVoiceSession,
    now_ms: u64,
) -> Option<bool> {
    let same_uid_old_key: Option<PeerKey> = state
        .voice_peers
        .iter()
        .find(|(k, e): &(&PeerKey, &VoicePeerEntry)| **k != sender_key && e.uid == pending.uid)
        .map(|(k, _e): (&PeerKey, &VoicePeerEntry)| *k);

    let existing_same_key: Option<(u16, bool)> = state
        .voice_peers
        .get(&sender_key)
        .map(|e: &VoicePeerEntry| (e.peer_slot, e.uid == pending.uid));

    let slot_taken: bool = state
        .voice_peers
        .iter()
        .any(|(k, e): (&PeerKey, &VoicePeerEntry)| {
            *k != sender_key && Some(*k) != same_uid_old_key && e.peer_slot == pending.peer_slot
        });
    if slot_taken {
        // Another peer claimed the slot before promotion completed; keep `voice_peers` untouched
        // so the client cleanly re-handshakes for a free slot.
        return None;
    }

    if existing_same_key.is_none()
        && same_uid_old_key.is_none()
        && state.voice_peers.len() >= MAX_VOICE_PEERS
    {
        return None;
    }

    let removed_old_uid: bool = same_uid_old_key
        .and_then(|old_key: PeerKey| state.voice_peers.remove(&old_key))
        .is_some();

    let roster_changed: bool = !matches!(
        existing_same_key,
        Some((old_slot, true)) if old_slot == pending.peer_slot && !removed_old_uid
    );

    state.voice_peers.insert(
        sender_key,
        VoicePeerEntry {
            peer_slot: pending.peer_slot,
            endpoint: sender,
            uid: pending.uid,
            last_seen_ms: now_ms,
            voice_limiter: TokenBucket::new_full(VOICE_BURST_PACKETS, now_ms),
            tx: pending.tx,
            rx: pending.rx,
        },
    );
    Some(roster_changed)
}

/// Decrypts an incoming `DHV3` `Data` packet (checking pending promotion first, then active peer)
/// and dispatches `VoiceFrame`, `Keepalive`, or `Bye`.
fn handle_data_packet(
    state: &mut SocketRelayState,
    sender: PeerEndpoint,
    sender_key: PeerKey,
    packet_buf: &[u8],
    now_ms: u64,
    evicted: bool,
) -> RelayDispatch {
    let Ok(data_hdr): Result<Dhv3DataHeader, ProtoError> = decode_data_header(packet_buf) else {
        return eviction_control_or_drop(state, evicted);
    };

    let mut promoted_roster_changed: bool = false;
    let mut just_promoted: bool = false;

    let matches_pending: bool = state
        .pending_sessions
        .get(&sender_key)
        .is_some_and(|p: &PendingVoiceSession| p.rx.session_id() == data_hdr.session_id);

    let decrypted: Dhv3Message = if matches_pending {
        let Some(mut pending): Option<PendingVoiceSession> =
            state.pending_sessions.remove(&sender_key)
        else {
            return eviction_control_or_drop(state, evicted);
        };
        if now_ms.saturating_sub(pending.created_ms) > PENDING_SESSION_TTL_MS {
            return eviction_control_or_drop(state, evicted);
        }
        match pending.rx.decrypt_packet(packet_buf) {
            Ok(msg) => {
                let Some(changed): Option<bool> =
                    promote_pending_session(state, sender_key, sender, pending, now_ms)
                else {
                    return eviction_control_or_drop(state, evicted);
                };
                promoted_roster_changed = changed;
                just_promoted = true;
                msg
            }
            Err(_err) => {
                // Restore unexpired pending session so a forged packet cannot cancel handshake.
                state.pending_sessions.insert(sender_key, pending);
                return eviction_control_or_drop(state, evicted);
            }
        }
    } else if let Some(active) = state.voice_peers.get_mut(&sender_key) {
        match active.rx.decrypt_packet(packet_buf) {
            Ok(msg) => {
                active.last_seen_ms = now_ms;
                active.endpoint = sender;
                msg
            }
            Err(_err) => {
                return eviction_control_or_drop(state, evicted);
            }
        }
    } else {
        return eviction_control_or_drop(state, evicted);
    };

    let roster_changed: bool = evicted || promoted_roster_changed;

    match decrypted {
        Dhv3Message::VoiceFrame {
            peer_slot: _,
            flags,
            seq,
            timestamp,
            payload,
        } => {
            let frame: InboundVoiceFrame<'_> = InboundVoiceFrame {
                flags,
                seq,
                timestamp,
                opus_payload: &payload,
            };
            handle_voice_frame(state, sender_key, &frame, now_ms, roster_changed)
        }
        Dhv3Message::Keepalive => {
            handle_keepalive(state, sender_key, roster_changed, just_promoted)
        }
        Dhv3Message::Bye { .. } => {
            let _cleared_pending: Option<PendingVoiceSession> =
                state.pending_sessions.remove(&sender_key);
            let removed: bool = state.voice_peers.remove(&sender_key).is_some();
            eviction_control_or_drop(state, removed || roster_changed)
        }
        Dhv3Message::PeerMap { .. } | Dhv3Message::KeepaliveAck => {
            eviction_control_or_drop(state, roster_changed)
        }
    }
}

/// Responds to an authenticated client `Keepalive` with encrypted `KeepaliveAck` (`41 B`) and,
/// when newly promoted or roster changed, broadcasts/sends encrypted `PeerMap`.
fn handle_keepalive(
    state: &SocketRelayState,
    sender_key: PeerKey,
    roster_changed: bool,
    just_promoted: bool,
) -> RelayDispatch {
    let mut outbound: Vec<OutboundControlPacket> = Vec::new();
    let mut scratch: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];

    if let Some(sender_entry) = state.voice_peers.get(&sender_key) {
        if let Ok(ack_len) = sender_entry.tx.encrypt_keepalive_into(&mut scratch, true) {
            outbound.push(OutboundControlPacket {
                target: sender_entry.endpoint,
                payload: scratch[..ack_len].to_vec(),
            });
        }
    }

    if roster_changed {
        outbound.extend(build_peer_map_broadcast(state));
    } else if just_promoted {
        if let Some(sender_entry) = state.voice_peers.get(&sender_key) {
            let entries: Vec<PeerMapEntry> = build_peer_map_entries(state);
            if let Ok(map_len) = sender_entry
                .tx
                .encrypt_peer_map_into(&mut scratch, &entries)
            {
                outbound.push(OutboundControlPacket {
                    target: sender_entry.endpoint,
                    payload: scratch[..map_len].to_vec(),
                });
            }
        }
    }

    if outbound.is_empty() {
        RelayDispatch::Drop
    } else {
        RelayDispatch::SendControl(outbound)
    }
}

/// Rate-limits, stamps authoritative `peer_slot`, and encrypts per-recipient `VoiceFrame` fan-out.
fn handle_voice_frame(
    state: &mut SocketRelayState,
    sender_key: PeerKey,
    frame: &InboundVoiceFrame<'_>,
    now_ms: u64,
    roster_changed: bool,
) -> RelayDispatch {
    if frame.opus_payload.len() > MAX_SERVER_VOICE_PAYLOAD {
        return eviction_control_or_drop(state, roster_changed);
    }

    let authoritative_slot: u16 = {
        let Some(sender_entry): Option<&mut VoicePeerEntry> =
            state.voice_peers.get_mut(&sender_key)
        else {
            return eviction_control_or_drop(state, roster_changed);
        };
        if !sender_entry.voice_limiter.try_consume(
            1,
            now_ms,
            VOICE_RATE_PER_SEC,
            VOICE_BURST_PACKETS,
        ) {
            return eviction_control_or_drop(state, roster_changed);
        }
        sender_entry.peer_slot
    };

    let recipient_count: usize = state
        .voice_peers
        .keys()
        .filter(|key: &&PeerKey| **key != sender_key)
        .count();

    if recipient_count > 0 {
        let cost: u64 = u64::try_from(recipient_count).unwrap_or(u64::MAX);
        let global_bucket: &mut TokenBucket = state
            .global_voice_limiter
            .get_or_insert_with(|| TokenBucket::new_full(GLOBAL_RELAY_BURST_PACKETS, now_ms));
        if !global_bucket.try_consume(
            cost,
            now_ms,
            GLOBAL_RELAY_RATE_PER_SEC,
            GLOBAL_RELAY_BURST_PACKETS,
        ) {
            return eviction_control_or_drop(state, roster_changed);
        }
    }

    let mut voice_packets: Vec<OutboundControlPacket> = Vec::with_capacity(recipient_count);
    let mut scratch: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    for (key, recipient) in &state.voice_peers {
        if *key == sender_key {
            continue;
        }
        if let Ok(wire_len) = recipient.tx.encrypt_voice_frame_into(
            &mut scratch,
            authoritative_slot,
            frame.flags,
            frame.seq,
            frame.timestamp,
            frame.opus_payload,
        ) {
            voice_packets.push(OutboundControlPacket {
                target: recipient.endpoint,
                payload: scratch[..wire_len].to_vec(),
            });
        }
    }

    let control_packets: Vec<OutboundControlPacket> = if roster_changed {
        build_peer_map_broadcast(state)
    } else {
        Vec::new()
    };

    if voice_packets.is_empty() && control_packets.is_empty() {
        RelayDispatch::Drop
    } else {
        RelayDispatch::RelayVoice {
            voice_packets,
            control_packets,
        }
    }
}
