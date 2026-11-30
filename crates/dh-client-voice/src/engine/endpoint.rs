use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use dh_voice_proto::{decode_message, Dhv2Message, MAX_PACKET_SIZE};

#[cfg(windows)]
use windows::Win32::Networking::WinSock::{
    sendto, WSAGetLastError, SOCKADDR, SOCKADDR_STORAGE, SOCKET,
};

use crate::consts::engine::{
    ENDPOINT_FNV_OFFSET_BASIS, ENDPOINT_FNV_PRIME, INVALID_RAW_SOCKET, MAX_LOGGED_SENDTO_ERRORS,
    SOCKADDR_AF_INET, SOCKADDR_AF_INET6, SOCKADDR_INET6_LEN, SOCKADDR_INET_LEN,
    SOCKADDR_STORAGE_SIZE,
};
use crate::consts::ue4::OFFSET_FINTERNET_ADDR_BSD_STORAGE;
use crate::engine::{
    rx_state, ASSIGNED_PEER_SLOT, CACHED_ENDPOINT_SOCKET_PTR, MATCH_GAME_SOCKET_PTR,
};
use crate::hooks::ptr_guard::{checked_member_addr, is_plausible_user_addr};
use crate::logger::{is_logging_enabled, log_line};
use crate::structs::engine::{GameSocketEndpoint, VoiceRxState};

/// Active UDP socket handle + destination `SOCKADDR_STORAGE` protected against concurrent `Close`.
static GAME_ENDPOINT: Mutex<Option<GameSocketEndpoint>> = Mutex::new(None);
/// Lock-free FNV-1a fingerprint of the cached [`GameSocketEndpoint`] (`0` when uncached).
static CACHED_ENDPOINT_FINGERPRINT: AtomicU64 = AtomicU64::new(0);
/// Counter bounding logged `WinSock` `sendto` failures per session.
static LOGGED_SENDTO_ERRORS: AtomicU32 = AtomicU32::new(0);
/// Ensures the first received `DHV2::VoiceFrame` per match is logged at most once.
static LOGGED_FIRST_RX_VOICE: AtomicBool = AtomicBool::new(false);
/// Last logged `PeerMap` entry count (`u32::MAX` = unlogged).
static LAST_LOGGED_PEER_MAP_LEN: AtomicU32 = AtomicU32::new(u32::MAX);

/// Computes a non-zero 64-bit FNV-1a fingerprint of `(socket_ptr, raw_socket, remote_addr_len, remote_addr)`.
#[must_use]
pub fn endpoint_fingerprint(
    socket_ptr: usize,
    raw_socket: usize,
    remote_addr: &[u8; SOCKADDR_STORAGE_SIZE],
    remote_addr_len: i32,
) -> u64 {
    let mut hash: u64 = ENDPOINT_FNV_OFFSET_BASIS;
    for byte in (socket_ptr as u64).to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ENDPOINT_FNV_PRIME);
    }
    for byte in (raw_socket as u64).to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ENDPOINT_FNV_PRIME);
    }
    for byte in remote_addr_len.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ENDPOINT_FNV_PRIME);
    }
    let slice_len: usize = usize::try_from(remote_addr_len)
        .unwrap_or(0)
        .min(SOCKADDR_STORAGE_SIZE);
    for &byte in &remote_addr[..slice_len] {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(ENDPOINT_FNV_PRIME);
    }
    if hash == 0 {
        1
    } else {
        hash
    }
}

/// Returns a copy of the currently cached game UDP socket endpoint (primarily for diagnostics/tests).
#[must_use]
pub fn cached_game_endpoint() -> Option<GameSocketEndpoint> {
    let guard: MutexGuard<'_, Option<GameSocketEndpoint>> =
        GAME_ENDPOINT.lock().unwrap_or_else(PoisonError::into_inner);
    *guard
}

/// Validates and normalizes a raw `SOCKADDR_STORAGE` buffer, returning `(normalized_bytes, len)`.
#[must_use]
pub fn parse_sockaddr_storage(
    raw: &[u8; SOCKADDR_STORAGE_SIZE],
) -> Option<([u8; SOCKADDR_STORAGE_SIZE], i32)> {
    let family: u16 = u16::from_le_bytes([raw[0], raw[1]]);
    let port_be: u16 = u16::from_be_bytes([raw[2], raw[3]]);
    if port_be == 0 {
        return None;
    }
    let addr_len: i32 = match family {
        SOCKADDR_AF_INET => SOCKADDR_INET_LEN,
        SOCKADDR_AF_INET6 => SOCKADDR_INET6_LEN,
        _ => return None,
    };
    let len_usize: usize = usize::try_from(addr_len).ok()?;
    let mut normalized: [u8; SOCKADDR_STORAGE_SIZE] = [0u8; SOCKADDR_STORAGE_SIZE];
    normalized[..len_usize].copy_from_slice(&raw[..len_usize]);
    Some((normalized, addr_len))
}

/// Reads and validates `FInternetAddrBSD::Addr` (`+0x08`) from a live UE4 `FInternetAddr*`.
///
/// # Safety
/// `addr_bsd` must be null or point to a live `FInternetAddrBSD` with `128` readable bytes at `+0x08`.
unsafe fn read_internet_addr_bsd(
    addr_bsd: *const c_void,
) -> Option<([u8; SOCKADDR_STORAGE_SIZE], i32)> {
    let storage_addr: usize = checked_member_addr(addr_bsd, OFFSET_FINTERNET_ADDR_BSD_STORAGE, 1)?;
    let last_byte: usize = storage_addr.checked_add(SOCKADDR_STORAGE_SIZE - 1)?;
    if !is_plausible_user_addr(last_byte, 1) {
        return None;
    }
    let mut raw: [u8; SOCKADDR_STORAGE_SIZE] = [0u8; SOCKADDR_STORAGE_SIZE];
    // SAFETY: `storage_addr..storage_addr + 128` is verified inside user space and matches
    // `FInternetAddrBSD::Addr` (`SOCKADDR_STORAGE` at `+0x08`).
    unsafe {
        std::ptr::copy_nonoverlapping(
            storage_addr as *const u8,
            raw.as_mut_ptr(),
            SOCKADDR_STORAGE_SIZE,
        );
    }
    parse_sockaddr_storage(&raw)
}

/// Captures the Dedicated Server game UDP endpoint on `FSocketBSD::SendTo` when `socket_ptr`
/// matches `UIpNetDriver::GetSocket()`.
///
/// # Safety
/// `dest_addr_bsd` must be null or point to a valid `FInternetAddrBSD`.
pub unsafe fn on_socket_send_to_observed(
    socket_ptr: usize,
    raw_socket: usize,
    dest_addr_bsd: *const c_void,
) {
    if socket_ptr == 0 || raw_socket == 0 || raw_socket == INVALID_RAW_SOCKET {
        return;
    }
    let expected_sock: usize = MATCH_GAME_SOCKET_PTR.load(Ordering::Acquire);
    if expected_sock == 0 || socket_ptr != expected_sock {
        return;
    }
    // SAFETY: `dest_addr_bsd` is passed directly from UE4's `FSocketBSD::SendTo`.
    let Some((remote_addr, remote_addr_len)): Option<([u8; SOCKADDR_STORAGE_SIZE], i32)> =
        (unsafe { read_internet_addr_bsd(dest_addr_bsd) })
    else {
        return;
    };
    // Lock-free steady-state fast path when socket handle AND destination sockaddr are unchanged.
    let fp: u64 = endpoint_fingerprint(socket_ptr, raw_socket, &remote_addr, remote_addr_len);
    if CACHED_ENDPOINT_FINGERPRINT.load(Ordering::Acquire) == fp
        && CACHED_ENDPOINT_SOCKET_PTR.load(Ordering::Acquire) == socket_ptr
    {
        return;
    }
    store_game_endpoint(GameSocketEndpoint {
        socket_ptr,
        raw_socket,
        remote_addr,
        remote_addr_len,
    });
}

/// Clears any cached UDP endpoint referencing `socket_ptr` BEFORE `FSocketBSD::Close` closes
/// the underlying Win32 `SOCKET` handle.
pub fn on_socket_close_observed(socket_ptr: usize) {
    if socket_ptr == 0 {
        return;
    }
    if CACHED_ENDPOINT_SOCKET_PTR.load(Ordering::Acquire) != socket_ptr {
        return;
    }
    let mut guard: MutexGuard<'_, Option<GameSocketEndpoint>> =
        GAME_ENDPOINT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(ep) = *guard {
        if ep.socket_ptr == socket_ptr {
            *guard = None;
            CACHED_ENDPOINT_SOCKET_PTR.store(0, Ordering::Release);
            CACHED_ENDPOINT_FINGERPRINT.store(0, Ordering::Release);
        }
    }
}

/// Stores the active game UDP socket endpoint and logs when it changes.
fn store_game_endpoint(endpoint: GameSocketEndpoint) {
    let fp: u64 = endpoint_fingerprint(
        endpoint.socket_ptr,
        endpoint.raw_socket,
        &endpoint.remote_addr,
        endpoint.remote_addr_len,
    );
    let mut guard: MutexGuard<'_, Option<GameSocketEndpoint>> =
        GAME_ENDPOINT.lock().unwrap_or_else(PoisonError::into_inner);
    let changed: bool = *guard != Some(endpoint);
    *guard = Some(endpoint);
    CACHED_ENDPOINT_SOCKET_PTR.store(endpoint.socket_ptr, Ordering::Release);
    CACHED_ENDPOINT_FINGERPRINT.store(fp, Ordering::Release);
    if changed {
        log_line(&format!(
            "captured game UDP socket endpoint (fsocket=0x{:X}, raw_sock=0x{:X}, addr_len={})",
            endpoint.socket_ptr, endpoint.raw_socket, endpoint.remote_addr_len
        ));
    }
}

/// Clears the cached game UDP socket endpoint and resets its lock-free mirrors & diagnostic flags.
pub(crate) fn clear_game_endpoint() {
    let mut guard: MutexGuard<'_, Option<GameSocketEndpoint>> =
        GAME_ENDPOINT.lock().unwrap_or_else(PoisonError::into_inner);
    *guard = None;
    CACHED_ENDPOINT_SOCKET_PTR.store(0, Ordering::Release);
    CACHED_ENDPOINT_FINGERPRINT.store(0, Ordering::Release);
    LOGGED_SENDTO_ERRORS.store(0, Ordering::Release);
    LOGGED_FIRST_RX_VOICE.store(false, Ordering::Release);
    LAST_LOGGED_PEER_MAP_LEN.store(u32::MAX, Ordering::Release);
}

/// Resets lock-free endpoint mirrors without locking (for `DllMain(DLL_PROCESS_DETACH)`).
pub(crate) fn clear_endpoint_mirrors_nonblocking() {
    CACHED_ENDPOINT_SOCKET_PTR.store(0, Ordering::Release);
    CACHED_ENDPOINT_FINGERPRINT.store(0, Ordering::Release);
}

/// Sends a raw `DHV2` datagram directly over the active game UDP socket via `WinSock` `sendto`
/// while holding the short `GAME_ENDPOINT` lock (eliminating any `Close`/`sendto` handle race).
#[cfg(windows)]
pub fn send_raw_dhv2_packet(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_PACKET_SIZE {
        return false;
    }
    let guard: MutexGuard<'_, Option<GameSocketEndpoint>> =
        GAME_ENDPOINT.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(ep): Option<GameSocketEndpoint> = *guard else {
        return false;
    };
    if ep.raw_socket == 0 || ep.raw_socket == INVALID_RAW_SOCKET {
        return false;
    }
    let sock: SOCKET = SOCKET(ep.raw_socket);
    let mut aligned_storage: SOCKADDR_STORAGE = SOCKADDR_STORAGE::default();
    // SAFETY: `SOCKADDR_STORAGE` is 128 bytes (`SOCKADDR_STORAGE_SIZE`) and 8-byte aligned.
    unsafe {
        std::ptr::copy_nonoverlapping(
            ep.remote_addr.as_ptr(),
            (&raw mut aligned_storage).cast::<u8>(),
            SOCKADDR_STORAGE_SIZE.min(std::mem::size_of::<SOCKADDR_STORAGE>()),
        );
    }
    let addr_ptr: *const SOCKADDR = (&raw const aligned_storage).cast::<SOCKADDR>();
    // SAFETY: `sock` is guarded against concurrent `FSocketBSD::Close` by `GAME_ENDPOINT`, and
    // `addr_ptr` points to a properly aligned, validated `SOCKADDR_IN` (`16 B`) or `SOCKADDR_IN6` (`28 B`).
    let sent: i32 = unsafe { sendto(sock, bytes, 0, addr_ptr, ep.remote_addr_len) };
    if sent < 0 {
        if is_logging_enabled()
            && LOGGED_SENDTO_ERRORS.fetch_add(1, Ordering::Relaxed) < MAX_LOGGED_SENDTO_ERRORS
        {
            // SAFETY: Reads thread-local WinSock error code immediately after failed `sendto`.
            let wsa_err: i32 = unsafe { WSAGetLastError().0 };
            log_line(&format!(
                "sendto failed (raw_sock=0x{:X}, addr_len={}, bytes={}, wsa_err={wsa_err})",
                ep.raw_socket,
                ep.remote_addr_len,
                bytes.len()
            ));
        }
        return false;
    }
    true
}

/// Non-Windows stub returning `false`.
#[cfg(not(windows))]
pub fn send_raw_dhv2_packet(_bytes: &[u8]) -> bool {
    false
}

/// Processes a single verified `DHV2` datagram intercepted inside `FSocketBSD::RecvFrom`.
///
/// Safe to invoke from UE4's `FReceiveThreadRunnable` receive thread or game thread (touches
/// zero UE4 `UObjects`).
///
/// # Safety
/// `source_addr_bsd` must be null or point to a valid `FInternetAddrBSD`.
pub unsafe fn on_dhv2_datagram_received(
    socket_ptr: usize,
    raw_socket: usize,
    source_addr_bsd: *const c_void,
    packet: &[u8],
) {
    let Ok(msg): Result<Dhv2Message, dh_voice_proto::ProtoError> = decode_message(packet) else {
        return;
    };

    // Any valid server-sent `DHV2` datagram confirms the game UDP endpoint; `HelloAck` also
    // refreshes it in case NAT port rebinding occurred.
    let refresh_endpoint: bool = matches!(msg, Dhv2Message::HelloAck { .. })
        || CACHED_ENDPOINT_SOCKET_PTR.load(Ordering::Acquire) != socket_ptr;
    if refresh_endpoint && socket_ptr != 0 && raw_socket != 0 && raw_socket != INVALID_RAW_SOCKET {
        // SAFETY: `source_addr_bsd` was just populated by `FSocketBSD::RecvFrom`.
        let addr_opt: Option<([u8; SOCKADDR_STORAGE_SIZE], i32)> =
            unsafe { read_internet_addr_bsd(source_addr_bsd) };
        if let Some((remote_addr, remote_addr_len)) = addr_opt {
            store_game_endpoint(GameSocketEndpoint {
                socket_ptr,
                raw_socket,
                remote_addr,
                remote_addr_len,
            });
        }
    }

    let now: Instant = Instant::now();
    match msg {
        Dhv2Message::HelloAck { peer_slot } => {
            ASSIGNED_PEER_SLOT.store(peer_slot, Ordering::Release);
        }
        Dhv2Message::PeerMap { entries } => {
            if is_logging_enabled() {
                let count_u32: u32 = u32::try_from(entries.len()).unwrap_or(u32::MAX);
                let prev: u32 = LAST_LOGGED_PEER_MAP_LEN.swap(count_u32, Ordering::AcqRel);
                if prev != count_u32 {
                    log_line(&format!("DHV2 PeerMap applied (entries={count_u32})"));
                }
            }
            let mut rx: MutexGuard<'_, VoiceRxState> =
                rx_state().lock().unwrap_or_else(PoisonError::into_inner);
            rx.apply_peer_map(&entries);
        }
        Dhv2Message::VoiceFrame {
            peer_slot,
            flags,
            seq,
            timestamp: _,
            payload,
        } => {
            let my_slot: u16 = ASSIGNED_PEER_SLOT.load(Ordering::Acquire);
            if my_slot != 0 && peer_slot == my_slot {
                return;
            }
            if is_logging_enabled() && !LOGGED_FIRST_RX_VOICE.swap(true, Ordering::AcqRel) {
                log_line(&format!(
                    "first DHV2 VoiceFrame received (from_slot={peer_slot}, seq={seq}, opus_bytes={})",
                    payload.len()
                ));
            }
            let mut rx: MutexGuard<'_, VoiceRxState> =
                rx_state().lock().unwrap_or_else(PoisonError::into_inner);
            rx.push_voice_frame(peer_slot, flags, seq, payload, now);
        }
        Dhv2Message::Hello { .. } | Dhv2Message::Bye { .. } => {}
    }
}
