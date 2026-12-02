pub mod capture;
pub mod crypto;
pub mod endpoint;
pub mod playout;

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use dh_voice_proto::{SessionTx, MAX_PACKET_SIZE};

use crate::consts::dsp::{DSP_FRAME_SAMPLES_10MS, LOCAL_ENERGY_STALE_WINDOW_MS};
use crate::consts::engine::{
    HELLO_KEEPALIVE_INTERVAL_MS, HELLO_RETRY_INTERVAL_MS, KEEPALIVE_CONFIRM_INTERVAL_MS,
};
use crate::dsp::decay_meter_energy;
use crate::engine::crypto::{
    active_tx_session, begin_client_handshake, is_session_confirmed, reset_client_crypto_state,
    reset_if_server_liveness_expired,
};
use crate::logger::log_line;
use crate::structs::engine::{
    ClientVoiceSession, DecodedPlayoutFrame, TxCapturePipeline, VoiceRxState,
};
use crate::structs::opus::{OpusApiTable, OpusEncoder};
use crate::structs::wasapi::{CaptureFrameFactory, CaptureFrameHandler, WasapiSession};

pub use crypto::{
    configure_pinned_identity_for_test, embedded_pinned_identity, process_incoming_dhv3_packet,
};
pub use endpoint::{
    cached_game_endpoint, endpoint_fingerprint, on_dhv2_datagram_received,
    on_socket_close_observed, on_socket_send_to_observed, parse_sockaddr_storage,
    send_raw_dhv2_packet,
};
pub use playout::{apply_plc_fade_in_place, encode_uid_utf16_nul};

/// Current `FSocketBSD*` owned by `UIpNetDriver::GetSocket()` while in a Dedicated Server match.
pub(crate) static MATCH_GAME_SOCKET_PTR: AtomicUsize = AtomicUsize::new(0);

/// Lock-free mirror of the currently cached `GameSocketEndpoint::socket_ptr` (`0` if unset).
pub(crate) static CACHED_ENDPOINT_SOCKET_PTR: AtomicUsize = AtomicUsize::new(0);

/// Active local transmit gate synchronized with `UDH_OnlineVoice::bWantsToTalk` (`+0x80`).
pub(crate) static LOCAL_WANTS_TO_TALK: AtomicBool = AtomicBool::new(false);

/// Server-assigned authoritative `peer_slot` (`1..=64`, or `0` prior to authenticated `HelloAck`).
pub(crate) static ASSIGNED_PEER_SLOT: AtomicU16 = AtomicU16::new(0);

/// Lock-free `f32::to_bits()` mirror of smoothed local microphone volume meter energy (`0.0..=1.0`).
static LOCAL_MIC_ENERGY_BITS: AtomicU32 = AtomicU32::new(0);

/// Monotonic millisecond timestamp (relative to `LOCAL_ENERGY_EPOCH`) of the latest local energy write.
static LOCAL_MIC_ENERGY_MS: AtomicU64 = AtomicU64::new(0);

/// Monotonic epoch anchoring lock-free `LOCAL_MIC_ENERGY_MS` timestamps.
static LOCAL_ENERGY_EPOCH: OnceLock<Instant> = OnceLock::new();

/// Lazy-initialized receive state shared between `FSocketBSD::RecvFrom` and `FEngineLoop::Tick`.
static VOICE_RX_STATE: OnceLock<Mutex<VoiceRxState>> = OnceLock::new();

/// Lazy-initialized match session state owned by the UE4 Game Thread (`FEngineLoop::Tick`).
static VOICE_SESSION: OnceLock<Mutex<ClientVoiceSession>> = OnceLock::new();

/// Returns the lazily initialized global receive jitter-buffer state mutex.
pub(crate) fn rx_state() -> &'static Mutex<VoiceRxState> {
    VOICE_RX_STATE.get_or_init(|| Mutex::new(VoiceRxState::new(None)))
}

/// Returns the lazily initialized match voice session state mutex.
fn session_state() -> &'static Mutex<ClientVoiceSession> {
    VOICE_SESSION.get_or_init(|| {
        Mutex::new(ClientVoiceSession {
            wasapi: None,
            local_uid: None,
            last_hello_sent: None,
            logged_ack_slot: 0,
            logged_first_hello: false,
        })
    })
}

/// Records the active Dedicated Server `UIpNetDriver::GetSocket()` pointer (`0` when outside match).
pub fn set_match_game_socket_ptr(socket_ptr: usize) {
    MATCH_GAME_SOCKET_PTR.store(socket_ptr, Ordering::Release);
}

/// Updates the lock-free local PTT / Toggle-to-Talk gate read by the WASAPI capture TX thread.
pub fn set_local_wants_to_talk(wants: bool) {
    LOCAL_WANTS_TO_TALK.store(wants, Ordering::Release);
}

/// Returns the monotonic millisecond timestamp relative to `LOCAL_ENERGY_EPOCH`.
fn local_energy_now_ms() -> u64 {
    let epoch: &Instant = LOCAL_ENERGY_EPOCH.get_or_init(Instant::now);
    u64::try_from(Instant::now().saturating_duration_since(*epoch).as_millis())
        .unwrap_or(u64::MAX - 1)
        .saturating_add(1)
}

/// Publishes the clamped local microphone energy and refreshes its timestamp atomically.
pub(crate) fn store_local_mic_energy(energy: f32) {
    let clamped: f32 = if energy.is_finite() {
        energy.clamp(0.0, 1.0)
    } else {
        0.0
    };
    LOCAL_MIC_ENERGY_BITS.store(clamped.to_bits(), Ordering::Release);
    LOCAL_MIC_ENERGY_MS.store(local_energy_now_ms(), Ordering::Release);
}

/// Resets the lock-free local microphone meter energy immediately to `0.0`.
pub fn reset_local_mic_energy() {
    LOCAL_MIC_ENERGY_BITS.store(0.0_f32.to_bits(), Ordering::Release);
    LOCAL_MIC_ENERGY_MS.store(0, Ordering::Release);
}

/// Reads the live smoothed local microphone HUD volume meter energy (`0.0..=1.0`), smoothly
/// decaying to `0.0` if capture frames stop arriving.
#[must_use]
pub fn read_local_mic_energy() -> f32 {
    let bits: u32 = LOCAL_MIC_ENERGY_BITS.load(Ordering::Acquire);
    let stored: f32 = f32::from_bits(bits);
    let updated_ms: u64 = LOCAL_MIC_ENERGY_MS.load(Ordering::Acquire);
    if updated_ms == 0 || stored <= 0.0 || !stored.is_finite() {
        return 0.0;
    }
    let elapsed_ms: u64 = local_energy_now_ms().saturating_sub(updated_ms);
    decay_meter_energy(stored, elapsed_ms, LOCAL_ENERGY_STALE_WINDOW_MS)
}

/// Starts the Pure-Rust Dedicated Server `DHV3` encrypted voice session (Opus, WASAPI, DSP TX,
/// RX jitter table, and `Noise_NK` crypto state). Called once on the UE4 Game Thread when entering
/// a Dedicated Server match.
pub fn start_match_session(opus_api: OpusApiTable) {
    reset_client_crypto_state();
    reset_local_mic_energy();

    {
        let mut rx: MutexGuard<'_, VoiceRxState> =
            rx_state().lock().unwrap_or_else(PoisonError::into_inner);
        rx.reset_for_new_match(Some(opus_api));
    }

    let encoder_res: Result<OpusEncoder, crate::structs::opus::OpusError> =
        OpusEncoder::new_voice_48k_mono(opus_api);
    let wasapi_session: Option<WasapiSession> = match encoder_res {
        Ok(encoder) => {
            let factory: CaptureFrameFactory = Box::new(move || -> CaptureFrameHandler {
                let mut tx: TxCapturePipeline = TxCapturePipeline::new(encoder);
                Box::new(
                    move |cap_frame: &[f32; DSP_FRAME_SAMPLES_10MS],
                          render_frames: &[[f32; DSP_FRAME_SAMPLES_10MS]]| {
                        tx.on_capture_10ms(cap_frame, render_frames);
                    },
                )
            });
            WasapiSession::start(factory)
        }
        Err(err) => {
            log_line(&format!(
                "failed to initialize in-process libopus encoder: {err:?}"
            ));
            None
        }
    };

    let mut session: MutexGuard<'_, ClientVoiceSession> = session_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(mut prev) = session.wasapi.take() {
        prev.stop();
    }
    session.wasapi = wasapi_session;
    session.local_uid = None;
    session.last_hello_sent = None;
    session.logged_ack_slot = 0;
    session.logged_first_hello = false;
}

/// Stops the Dedicated Server voice session cleanly: transmits encrypted `DHV3::Bye`, stops & joins
/// WASAPI threads (releasing mic handles for Lobby EOS), and clears crypto/RX/endpoint state.
pub fn stop_match_session() {
    let slot: u16 = ASSIGNED_PEER_SLOT.swap(0, Ordering::AcqRel);
    if let Some(tx_session) = active_tx_session() {
        let mut bye_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
        if let Ok(len) = tx_session.encrypt_bye_into(&mut bye_buf, slot) {
            let _sent: bool = send_raw_dhv2_packet(&bye_buf[..len]);
        }
    }

    LOCAL_WANTS_TO_TALK.store(false, Ordering::Release);
    MATCH_GAME_SOCKET_PTR.store(0, Ordering::Release);
    reset_local_mic_energy();

    {
        let mut session: MutexGuard<'_, ClientVoiceSession> = session_state()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(mut wasapi) = session.wasapi.take() {
            wasapi.stop();
        }
        session.local_uid = None;
        session.last_hello_sent = None;
        session.logged_ack_slot = 0;
        session.logged_first_hello = false;
    }

    reset_client_crypto_state();

    {
        let mut rx: MutexGuard<'_, VoiceRxState> =
            rx_state().lock().unwrap_or_else(PoisonError::into_inner);
        rx.reset_for_new_match(None);
    }

    endpoint::clear_game_endpoint();
}

/// Loader-lock-safe teardown invoked from `DllMain(DLL_PROCESS_DETACH)`:
/// - If `process_terminating` is `true` (`lpvReserved != null`), never blocks on mutexes or
///   `JoinHandle::join()` (only signals stop flags/events non-blockingly).
/// - If `process_terminating` is `false` (explicit `FreeLibrary`), performs full clean stop.
pub fn shutdown_for_process_detach(process_terminating: bool) {
    if !process_terminating {
        if VOICE_SESSION.get().is_some() {
            stop_match_session();
        }
        return;
    }

    LOCAL_WANTS_TO_TALK.store(false, Ordering::Release);
    MATCH_GAME_SOCKET_PTR.store(0, Ordering::Release);
    ASSIGNED_PEER_SLOT.store(0, Ordering::Release);
    endpoint::clear_endpoint_mirrors_nonblocking();
    reset_local_mic_energy();

    if let Some(session_lock) = VOICE_SESSION.get() {
        let try_guard: Result<
            MutexGuard<'_, ClientVoiceSession>,
            TryLockError<MutexGuard<'_, ClientVoiceSession>>,
        > = session_lock.try_lock();
        if let Ok(session) = try_guard {
            if let Some(ref wasapi) = session.wasapi {
                wasapi.signal_stop_nonblocking();
            }
        }
    }
}

/// Drives initial `DHV3::HelloInit` `Noise_NK` handshakes (`1 s` retry until authenticated
/// `HelloAck`), fast encrypted `Keepalive` confirmation (`500 ms` until `KeepaliveAck`/`PeerMap`),
/// steady-state `3 s` encrypted `Keepalive`s, and `10 s` server-liveness re-handshake recovery.
pub fn tick_hello_keepalive(discovered_local_uid: Option<&str>, now: Instant) {
    let mut session: MutexGuard<'_, ClientVoiceSession> = session_state()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);

    let rehandshake_triggered: bool = reset_if_server_liveness_expired(now);
    if rehandshake_triggered {
        session.last_hello_sent = None;
        session.logged_ack_slot = 0;
    }

    let current_slot: u16 = ASSIGNED_PEER_SLOT.load(Ordering::Acquire);
    if current_slot != 0 && session.logged_ack_slot != current_slot {
        session.logged_ack_slot = current_slot;
        log_line(&format!(
            "DHV3 Noise_NK HelloAck verified: assigned peer_slot={current_slot}"
        ));
    }

    if let Some(uid) = discovered_local_uid {
        if !uid.is_empty() && session.local_uid.as_deref() != Some(uid) {
            log_line(&format!(
                "local player UID discovered (utf8_len={})",
                uid.len()
            ));
            session.local_uid = Some(uid.to_owned());
            session.last_hello_sent = None;
        }
    }

    let Some(uid_ref): Option<&str> = session.local_uid.as_deref() else {
        return;
    };
    if CACHED_ENDPOINT_SOCKET_PTR.load(Ordering::Acquire) == 0 {
        return;
    }

    let active_tx: Option<Arc<SessionTx>> = active_tx_session();
    let interval_ms: u64 = if active_tx.is_none() || current_slot == 0 {
        HELLO_RETRY_INTERVAL_MS
    } else if !is_session_confirmed() {
        KEEPALIVE_CONFIRM_INTERVAL_MS
    } else {
        HELLO_KEEPALIVE_INTERVAL_MS
    };

    let should_send: bool = match session.last_hello_sent {
        None => true,
        Some(prev) => now.saturating_duration_since(prev) >= Duration::from_millis(interval_ms),
    };
    if !should_send {
        return;
    }

    let mut wire_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    if let Some(tx_session) = active_tx {
        if current_slot != 0 {
            if let Ok(wire_len) = tx_session.encrypt_keepalive_into(&mut wire_buf, false) {
                if send_raw_dhv2_packet(&wire_buf[..wire_len]) {
                    session.last_hello_sent = Some(now);
                }
            }
            return;
        }
    }

    if let Some(wire_len) = begin_client_handshake(uid_ref, now, &mut wire_buf) {
        if send_raw_dhv2_packet(&wire_buf[..wire_len]) {
            if !session.logged_first_hello {
                session.logged_first_hello = true;
                log_line(&format!(
                    "first DHV3 encrypted HelloInit sent (wire_bytes={wire_len})"
                ));
            }
            session.last_hello_sent = Some(now);
        }
    }
}

/// Advances the global RX playout cadence (`<= 100 ms` cap) and collects decoded `20 ms` PCM
/// frames into `out` so the UE4 Game Thread can deliver them without holding any engine mutex.
pub fn drain_ready_playout_frames(now: Instant, out: &mut Vec<DecodedPlayoutFrame>) {
    out.clear();
    let mut rx: MutexGuard<'_, VoiceRxState> =
        rx_state().lock().unwrap_or_else(PoisonError::into_inner);
    rx.drain_playout_frames(now, out);
}
