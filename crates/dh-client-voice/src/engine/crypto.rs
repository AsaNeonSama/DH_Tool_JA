//! Client-side `DHV3` `Noise_NK` handshake, constant-time `SHA-512` fingerprint pinning,
//! lock-free concurrent TX `Arc<SessionTx>`, and server-liveness recovery.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use dh_voice_proto::{
    client_begin_handshake, client_verify_hello_ack, decode_outer_header, verify_pinned_identity,
    ClientHandshakeState, ClientPinnedIdentity, Dhv3Message, Dhv3OuterHeader, PacketKind,
    ProtoError, SessionRx, SessionTx, MAX_PACKET_SIZE, ZERO_PSK,
};

use crate::consts::engine::SERVER_LIVENESS_TIMEOUT_MS;
use crate::consts::identity::{
    CLIENT_PINNED_SERVER_PUBLIC_KEY, CLIENT_PINNED_SERVER_PUBLIC_KEY_SHA512,
};
use crate::engine::ASSIGNED_PEER_SLOT;
use crate::logger::log_line;
use crate::structs::engine::{ClientCryptoRxOutcome, ClientCryptoState, PendingClientHandshake};

/// Active lock-free TX encryptor handle (`Arc<SessionTx>` cloned briefly under lock; all AEAD
/// encryption & counter allocation happen outside the lock).
static ACTIVE_TX_SESSION: Mutex<Option<Arc<SessionTx>>> = Mutex::new(None);

/// Handshake, RX decryptor, and liveness state shared between Game Thread and `RecvFrom`.
static CLIENT_CRYPTO_STATE: OnceLock<Mutex<ClientCryptoState>> = OnceLock::new();

/// Returns the build-embedded pinned server identity (`public_key` + `SHA-512` fingerprint).
#[must_use]
pub const fn embedded_pinned_identity() -> ClientPinnedIdentity {
    ClientPinnedIdentity {
        public_key: CLIENT_PINNED_SERVER_PUBLIC_KEY,
        sha512_fingerprint: CLIENT_PINNED_SERVER_PUBLIC_KEY_SHA512,
    }
}

/// Returns the lazily initialized client cryptographic state mutex.
fn crypto_state() -> &'static Mutex<ClientCryptoState> {
    CLIENT_CRYPTO_STATE.get_or_init(|| {
        let pinned: ClientPinnedIdentity = embedded_pinned_identity();
        let verified: bool = verify_pinned_identity(&pinned).is_ok();
        if !verified {
            log_line("CRITICAL: pinned server X25519 SHA-512 fingerprint verification failed");
        }
        Mutex::new(ClientCryptoState {
            pinned,
            pinned_verified: verified,
            pending_handshake: None,
            rx_session: None,
            confirmed_by_server: false,
            last_server_rx: None,
        })
    })
}

/// Returns a lock-free clone of the active outbound `DHV3` [`SessionTx`] (`None` before handshake).
#[must_use]
pub fn active_tx_session() -> Option<Arc<SessionTx>> {
    let guard: MutexGuard<'_, Option<Arc<SessionTx>>> = ACTIVE_TX_SESSION
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    guard.clone()
}

/// Returns whether the active session has been confirmed by a server `KeepaliveAck` or `PeerMap`.
#[must_use]
pub fn is_session_confirmed() -> bool {
    let guard: MutexGuard<'_, ClientCryptoState> = crypto_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    guard.rx_session.is_some() && guard.confirmed_by_server
}

/// Clears handshake, RX, TX, and peer-slot state atomically while holding `CLIENT_CRYPTO_STATE`.
///
/// Lock hierarchy invariant: whenever both locks are needed, `CLIENT_CRYPTO_STATE` MUST be acquired
/// before `ACTIVE_TX_SESSION` (while `active_tx_session()` only ever takes the leaf lock).
fn clear_session_locked(state: &mut ClientCryptoState) {
    state.pending_handshake = None;
    state.rx_session = None;
    state.confirmed_by_server = false;
    state.last_server_rx = None;
    let mut tx_guard: MutexGuard<'_, Option<Arc<SessionTx>>> = ACTIVE_TX_SESSION
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    *tx_guard = None;
    ASSIGNED_PEER_SLOT.store(0, Ordering::Release);
}

/// Resets client cryptographic state for a fresh match or clean disconnect (zeroizing secrets).
pub fn reset_client_crypto_state() {
    let mut state: MutexGuard<'_, ClientCryptoState> = crypto_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    clear_session_locked(&mut state);
}

/// Checks if an established session has lost server liveness (`>= 10 s` without any authenticated
/// server packet) and, if so, tears it down atomically under the same lock so the next tick
/// immediately re-handshakes without racing incoming `RecvFrom` packets.
#[must_use]
pub fn reset_if_server_liveness_expired(now: Instant) -> bool {
    let expired: bool = {
        let mut state: MutexGuard<'_, ClientCryptoState> = crypto_state()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let is_expired: bool = match (state.rx_session.as_ref(), state.last_server_rx) {
            (Some(_rx), Some(last_rx)) => {
                now.saturating_duration_since(last_rx)
                    >= Duration::from_millis(SERVER_LIVENESS_TIMEOUT_MS)
            }
            _ => false,
        };
        if is_expired {
            clear_session_locked(&mut state);
        }
        is_expired
    };
    if expired {
        log_line(
            "DHV3 server liveness timeout (10s); resetting session for fresh Noise_NK handshake",
        );
    }
    expired
}

/// Begins a fresh client `Noise_NK` handshake (`HelloInit`), verifying the pinned `SHA-512`
/// fingerprint in constant time and writing the encrypted `HelloInit` packet into `out`.
pub fn begin_client_handshake(uid: &str, now: Instant, out: &mut [u8]) -> Option<usize> {
    let mut state: MutexGuard<'_, ClientCryptoState> = crypto_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if !state.pinned_verified {
        if verify_pinned_identity(&state.pinned).is_err() {
            return None;
        }
        state.pinned_verified = true;
    }
    let Ok((hs_state, wire_len)): Result<(ClientHandshakeState, usize), ProtoError> =
        client_begin_handshake(&state.pinned, uid, &ZERO_PSK, out)
    else {
        return None;
    };
    state.pending_handshake = Some(PendingClientHandshake {
        state: hs_state,
        started_at: now,
    });
    Some(wire_len)
}

/// Authenticates and processes an incoming `DHV3` datagram (`HelloAck` or encrypted `Data`).
///
/// Hard fail-closed: rejects legacy plaintext `v2` packets, forged/replayed `Data`, and bogus
/// `HelloAck` packets without destroying a legitimate in-flight `pending_handshake`.
#[must_use]
pub fn process_incoming_dhv3_packet(packet: &[u8], now: Instant) -> ClientCryptoRxOutcome {
    let Ok(outer): Result<Dhv3OuterHeader, ProtoError> = decode_outer_header(packet) else {
        return ClientCryptoRxOutcome::Drop;
    };

    match outer.kind {
        PacketKind::HelloAck => process_incoming_hello_ack(packet, now),
        PacketKind::Data => process_incoming_data_packet(packet, now),
        PacketKind::HelloInit => ClientCryptoRxOutcome::Drop,
    }
}

/// Verifies an incoming `HelloAck`, installs `(SessionTx, SessionRx)`, and prepares an immediate
/// encrypted `Keepalive` (`counter = 1`) for server-side session promotion.
fn process_incoming_hello_ack(packet: &[u8], now: Instant) -> ClientCryptoRxOutcome {
    let mut state: MutexGuard<'_, ClientCryptoState> = crypto_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(ref pending): Option<PendingClientHandshake> = state.pending_handshake else {
        return ClientCryptoRxOutcome::Drop;
    };

    let Ok((tx, rx)): Result<(SessionTx, SessionRx), ProtoError> =
        client_verify_hello_ack(&pending.state, &ZERO_PSK, packet)
    else {
        return ClientCryptoRxOutcome::Drop;
    };

    let rtt_ms: u64 = u64::try_from(
        now.saturating_duration_since(pending.started_at)
            .as_millis(),
    )
    .unwrap_or(0);
    // Drop pending handshake immediately so `client_eph_secret` and `dh1_shared` are zeroized!
    state.pending_handshake = None;

    let peer_slot: u16 = tx.peer_slot();
    let session_id: u32 = tx.session_id();
    let mut ka_scratch: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let confirm_keepalive: Vec<u8> = match tx.encrypt_keepalive_into(&mut ka_scratch, false) {
        Ok(len) => ka_scratch[..len].to_vec(),
        Err(_err) => Vec::new(),
    };

    let tx_arc: Arc<SessionTx> = Arc::new(tx);
    state.rx_session = Some(rx);
    state.confirmed_by_server = false;
    state.last_server_rx = Some(now);
    {
        let mut tx_guard: MutexGuard<'_, Option<Arc<SessionTx>>> = ACTIVE_TX_SESSION
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *tx_guard = Some(tx_arc);
    }
    ASSIGNED_PEER_SLOT.store(peer_slot, Ordering::Release);
    drop(state);

    ClientCryptoRxOutcome::HandshakeCompleted {
        peer_slot,
        session_id,
        rtt_ms,
        confirm_keepalive,
    }
}

/// Authenticates, replay-checks, and decrypts an incoming `DHV3` `Data` packet under `k_s2c`.
fn process_incoming_data_packet(packet: &[u8], now: Instant) -> ClientCryptoRxOutcome {
    let mut state: MutexGuard<'_, ClientCryptoState> = crypto_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(rx): Option<&mut SessionRx> = state.rx_session.as_mut() else {
        return ClientCryptoRxOutcome::Drop;
    };

    match rx.decrypt_packet(packet) {
        Ok(msg) => {
            state.last_server_rx = Some(now);
            if matches!(msg, Dhv3Message::KeepaliveAck | Dhv3Message::PeerMap { .. }) {
                state.confirmed_by_server = true;
            }
            ClientCryptoRxOutcome::Decrypted(msg)
        }
        Err(_err) => ClientCryptoRxOutcome::Drop,
    }
}

/// Overrides the pinned identity at runtime strictly for isolated cross-crate integration tests.
pub fn configure_pinned_identity_for_test(pinned: ClientPinnedIdentity) {
    let verified: bool = verify_pinned_identity(&pinned).is_ok();
    let mut state: MutexGuard<'_, ClientCryptoState> = crypto_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    clear_session_locked(&mut state);
    state.pinned = pinned;
    state.pinned_verified = verified;
}
