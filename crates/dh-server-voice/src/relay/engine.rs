//! Core DHV2 server relay state machine with post-handshake authorization and rate limiting.

use dh_voice_proto::consts::{
    DHV2_HEADER_LEN, MAX_PACKET_SIZE, MIN_PEER_SLOT, PEER_MAP_ENTRY_OVERHEAD,
};
use dh_voice_proto::{
    decode_header, decode_message, encode_hello_ack, encode_peer_map, patch_voice_frame_peer_slot,
    Dhv2Header, Dhv2Message, MsgType, PeerMapEntry,
};

use crate::consts::relay::{
    GAME_PEER_AUTH_TTL_MS, GLOBAL_RELAY_BURST_PACKETS, GLOBAL_RELAY_RATE_PER_SEC,
    HELLO_BURST_PACKETS, HELLO_RATE_PER_SEC, MAX_AUTHORIZED_GAME_PEERS, MAX_SERVER_PEER_SLOT,
    MAX_SERVER_VOICE_PAYLOAD, MAX_VOICE_PEERS, STALE_SWEEP_INTERVAL_MS, VOICE_BURST_PACKETS,
    VOICE_PEER_TIMEOUT_MS, VOICE_RATE_PER_SEC,
};
use crate::relay::endpoint::is_valid_server_uid;
use crate::structs::relay::{
    OutboundControlPacket, PeerEndpoint, PeerKey, RelayDispatch, RelayEngine, SocketRelayState,
    TokenBucket, VoicePeerEntry,
};

impl RelayEngine {
    /// Creates an empty relay engine.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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

    /// Processes an incoming `DHV2` datagram on `socket_handle` from `sender`.
    ///
    /// Rejects any endpoint that has not completed UE4's post-handshake `UNetConnection::ReceivedPacket`
    /// within the last 30s (`0x` amplification against spoofed IPs), enforces per-peer & global
    /// token-bucket rate limits, enforces `<= 16` voice peers, `<= 256` B Opus payload, and strict
    /// printable-ASCII `<= 128` B UIDs.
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

        let Ok(header): Result<Dhv2Header, dh_voice_proto::ProtoError> = decode_header(packet_buf)
        else {
            return eviction_control_or_drop(state, evicted);
        };

        match header.msg_type {
            MsgType::VoiceFrame => handle_voice_frame(
                state,
                sender,
                sender_key,
                packet_buf,
                header.payload_len,
                now_ms,
                evicted,
            ),
            MsgType::Hello => handle_hello(state, sender, sender_key, packet_buf, now_ms, evicted),
            MsgType::Bye => handle_bye(state, sender_key, packet_buf, evicted),
            MsgType::HelloAck | MsgType::PeerMap => eviction_control_or_drop(state, evicted),
        }
    }

    /// Removes all authorized game peers, rate limiters, and active voice peers for a closed socket.
    pub fn on_socket_closed(&mut self, socket_handle: usize) {
        self.sockets.remove(&socket_handle);
    }

    /// Returns the number of active voice peers registered on `socket_handle`.
    #[must_use]
    pub fn active_voice_peer_count(&self, socket_handle: usize) -> usize {
        self.sockets
            .get(&socket_handle)
            .map_or(0, |state: &SocketRelayState| state.voice_peers.len())
    }
}

/// Returns `true` if `peer_key` passed post-handshake UE4 packet authentication within the 30s TTL.
fn is_authorized_game_peer(state: &SocketRelayState, peer_key: PeerKey, now_ms: u64) -> bool {
    state
        .authorized_game_peers
        .get(&peer_key)
        .is_some_and(|seen: &u64| now_ms.saturating_sub(*seen) <= GAME_PEER_AUTH_TTL_MS)
}

/// Periodically prunes expired game-peer authorizations, idle rate limiters, and silent voice peers.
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

    let before_count: usize = state.voice_peers.len();
    state
        .voice_peers
        .retain(|_key: &PeerKey, entry: &mut VoicePeerEntry| {
            now_ms.saturating_sub(entry.last_seen_ms) <= VOICE_PEER_TIMEOUT_MS
        });
    state.voice_peers.len() != before_count
}

/// Allocates the lowest unused peer slot in `1..=16` in single-pass `O(n)` time via a bitmask.
fn allocate_free_slot(state: &SocketRelayState) -> Option<u16> {
    if state.voice_peers.len() >= MAX_VOICE_PEERS {
        return None;
    }
    let mut used_mask: u32 = 0;
    for entry in state.voice_peers.values() {
        if entry.peer_slot <= MAX_SERVER_PEER_SLOT {
            used_mask |= 1u32 << u32::from(entry.peer_slot);
        }
    }
    (MIN_PEER_SLOT..=MAX_SERVER_PEER_SLOT)
        .find(|candidate: &u16| (used_mask & (1u32 << u32::from(*candidate))) == 0)
}

/// Serializes the active voice roster sorted by `peer_slot` within the `MAX_PACKET_SIZE` cap.
fn build_peer_map_bytes(state: &SocketRelayState) -> Option<Vec<u8>> {
    let mut ordered: Vec<&VoicePeerEntry> = state.voice_peers.values().collect();
    ordered.sort_by_key(|entry: &&VoicePeerEntry| entry.peer_slot);

    let mut entries: Vec<PeerMapEntry> = Vec::with_capacity(ordered.len());
    let mut byte_budget: usize = DHV2_HEADER_LEN + 1;
    for peer in ordered {
        let needed: usize = PEER_MAP_ENTRY_OVERHEAD.saturating_add(peer.uid.len());
        if byte_budget.saturating_add(needed) > MAX_PACKET_SIZE {
            break;
        }
        byte_budget = byte_budget.saturating_add(needed);
        entries.push(PeerMapEntry {
            peer_slot: peer.peer_slot,
            uid: peer.uid.clone(),
        });
    }

    encode_peer_map(&entries).ok()
}

/// Builds a `PeerMap` broadcast list ordered by `peer_slot` for every active voice peer.
fn build_peer_map_broadcast(state: &SocketRelayState) -> Vec<OutboundControlPacket> {
    if state.voice_peers.is_empty() {
        return Vec::new();
    }
    let Some(map_bytes): Option<Vec<u8>> = build_peer_map_bytes(state) else {
        return Vec::new();
    };
    let mut targets: Vec<(PeerEndpoint, u16)> = state
        .voice_peers
        .values()
        .map(|peer: &VoicePeerEntry| (peer.endpoint, peer.peer_slot))
        .collect();
    targets.sort_by_key(|(_ep, slot): &(PeerEndpoint, u16)| *slot);

    targets
        .into_iter()
        .map(
            |(target, _slot): (PeerEndpoint, u16)| OutboundControlPacket {
                target,
                payload: map_bytes.clone(),
            },
        )
        .collect()
}

/// Emits a `PeerMap` broadcast if stale peers were evicted, otherwise drops the packet.
fn eviction_control_or_drop(state: &SocketRelayState, evicted: bool) -> RelayDispatch {
    if evicted {
        let broadcasts: Vec<OutboundControlPacket> = build_peer_map_broadcast(state);
        if !broadcasts.is_empty() {
            return RelayDispatch::SendControl(broadcasts);
        }
    }
    RelayDispatch::Drop
}

/// Validates, rate-limits, authoritatively rewrites `peer_slot`, and prepares `VoiceFrame` fan-out.
fn handle_voice_frame(
    state: &mut SocketRelayState,
    sender: PeerEndpoint,
    sender_key: PeerKey,
    packet_buf: &mut [u8],
    payload_len: u16,
    now_ms: u64,
    evicted: bool,
) -> RelayDispatch {
    if usize::from(payload_len) > MAX_SERVER_VOICE_PAYLOAD {
        return eviction_control_or_drop(state, evicted);
    }

    let Some(sender_entry): Option<&mut VoicePeerEntry> = state.voice_peers.get_mut(&sender_key)
    else {
        return eviction_control_or_drop(state, evicted);
    };
    sender_entry.last_seen_ms = now_ms;
    sender_entry.endpoint = sender;

    if !sender_entry
        .voice_limiter
        .try_consume(1, now_ms, VOICE_RATE_PER_SEC, VOICE_BURST_PACKETS)
    {
        return eviction_control_or_drop(state, evicted);
    }

    let authoritative_slot: u16 = sender_entry.peer_slot;
    if !patch_voice_frame_peer_slot(packet_buf, authoritative_slot) {
        return eviction_control_or_drop(state, evicted);
    }

    let recipients: Vec<PeerEndpoint> = state
        .voice_peers
        .iter()
        .filter(|(key, _entry): &(&PeerKey, &VoicePeerEntry)| **key != sender_key)
        .map(|(_key, entry): (&PeerKey, &VoicePeerEntry)| entry.endpoint)
        .collect();

    if !recipients.is_empty() {
        let cost: u64 = u64::try_from(recipients.len()).unwrap_or(u64::MAX);
        let global_bucket: &mut TokenBucket = state
            .global_voice_limiter
            .get_or_insert_with(|| TokenBucket::new_full(GLOBAL_RELAY_BURST_PACKETS, now_ms));
        if !global_bucket.try_consume(
            cost,
            now_ms,
            GLOBAL_RELAY_RATE_PER_SEC,
            GLOBAL_RELAY_BURST_PACKETS,
        ) {
            return eviction_control_or_drop(state, evicted);
        }
    }

    let control_packets: Vec<OutboundControlPacket> = if evicted {
        build_peer_map_broadcast(state)
    } else {
        Vec::new()
    };

    if recipients.is_empty() && control_packets.is_empty() {
        RelayDispatch::Drop
    } else {
        RelayDispatch::RelayVoice {
            recipients,
            control_packets,
        }
    }
}

/// Registers or refreshes a voice peer on `Hello`, rate-limits spam, and broadcasts `PeerMap`.
fn handle_hello(
    state: &mut SocketRelayState,
    sender: PeerEndpoint,
    sender_key: PeerKey,
    packet_buf: &[u8],
    now_ms: u64,
    evicted: bool,
) -> RelayDispatch {
    let Ok(Dhv2Message::Hello { uid }): Result<Dhv2Message, dh_voice_proto::ProtoError> =
        decode_message(packet_buf)
    else {
        return eviction_control_or_drop(state, evicted);
    };

    if !is_valid_server_uid(&uid) {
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
    let assigned_slot: u16 = if let Some(existing) = state.voice_peers.get_mut(&sender_key) {
        existing.last_seen_ms = now_ms;
        existing.endpoint = sender;
        if existing.uid != uid {
            existing.uid = uid;
            roster_changed = true;
        }
        existing.peer_slot
    } else {
        let existing_same_uid: Option<(PeerKey, u16)> = state
            .voice_peers
            .iter()
            .find(|(_key, entry): &(&PeerKey, &VoicePeerEntry)| entry.uid == uid)
            .map(|(key, entry): (&PeerKey, &VoicePeerEntry)| (*key, entry.peer_slot));

        let slot: u16 = if let Some((old_key, reused_slot)) = existing_same_uid {
            state.voice_peers.remove(&old_key);
            reused_slot
        } else {
            let first_try: Option<u16> = allocate_free_slot(state);
            if let Some(free_slot) = first_try {
                free_slot
            } else {
                let forced_eviction: bool = sweep_stale_peers(state, now_ms, true);
                if forced_eviction {
                    roster_changed = true;
                }
                let Some(retry_slot): Option<u16> = allocate_free_slot(state) else {
                    return eviction_control_or_drop(state, roster_changed);
                };
                retry_slot
            }
        };

        state.voice_peers.insert(
            sender_key,
            VoicePeerEntry {
                peer_slot: slot,
                endpoint: sender,
                uid,
                last_seen_ms: now_ms,
                voice_limiter: TokenBucket::new_full(VOICE_BURST_PACKETS, now_ms),
            },
        );
        roster_changed = true;
        slot
    };

    let mut outbound: Vec<OutboundControlPacket> = Vec::new();
    if let Ok(ack_bytes) = encode_hello_ack(assigned_slot) {
        outbound.push(OutboundControlPacket {
            target: sender,
            payload: ack_bytes,
        });
    }

    if roster_changed {
        outbound.extend(build_peer_map_broadcast(state));
    } else if let Some(map_bytes) = build_peer_map_bytes(state) {
        outbound.push(OutboundControlPacket {
            target: sender,
            payload: map_bytes,
        });
    }

    if outbound.is_empty() {
        RelayDispatch::Drop
    } else {
        RelayDispatch::SendControl(outbound)
    }
}

/// Removes a departing voice peer on `Bye` and broadcasts the updated `PeerMap`.
fn handle_bye(
    state: &mut SocketRelayState,
    sender_key: PeerKey,
    packet_buf: &[u8],
    evicted: bool,
) -> RelayDispatch {
    let Ok(Dhv2Message::Bye { .. }): Result<Dhv2Message, dh_voice_proto::ProtoError> =
        decode_message(packet_buf)
    else {
        return eviction_control_or_drop(state, evicted);
    };

    let removed: bool = state.voice_peers.remove(&sender_key).is_some();
    eviction_control_or_drop(state, removed || evicted)
}
