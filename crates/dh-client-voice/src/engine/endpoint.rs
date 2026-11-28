use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use dh_voice_proto::{decode_message, Dhv2Message, MAX_PACKET_SIZE};

#[cfg(windows)]
use windows::Win32::Networking::WinSock::{sendto, SOCKADDR, SOCKADDR_STORAGE, SOCKET};

use crate::consts::engine::{
    INVALID_RAW_SOCKET, SOCKADDR_AF_INET, SOCKADDR_AF_INET6, SOCKADDR_INET6_LEN, SOCKADDR_INET_LEN,
    SOCKADDR_STORAGE_SIZE,
};
use crate::consts::ue4::OFFSET_FINTERNET_ADDR_BSD_STORAGE;
use crate::engine::{
    rx_state, ASSIGNED_PEER_SLOT, CACHED_ENDPOINT_SOCKET_PTR, MATCH_GAME_SOCKET_PTR,
};
use crate::hooks::ptr_guard::checked_member_addr;
use crate::logger::log_line;
use crate::structs::engine::{GameSocketEndpoint, VoiceRxState};

/// Active UDP socket handle + destination `SOCKADDR_STORAGE` protected against concurrent `Close`.
static GAME_ENDPOINT: Mutex<Option<GameSocketEndpoint>> = Mutex::new(None);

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
    let _end_addr: usize = storage_addr.checked_add(SOCKADDR_STORAGE_SIZE)?;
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
    // Lock-free steady-state fast path once this game socket is already cached.
    if CACHED_ENDPOINT_SOCKET_PTR.load(Ordering::Acquire) == socket_ptr {
        return;
    }
    // SAFETY: `dest_addr_bsd` is passed directly from UE4's `FSocketBSD::SendTo`.
    let Some((remote_addr, remote_addr_len)): Option<([u8; SOCKADDR_STORAGE_SIZE], i32)> =
        (unsafe { read_internet_addr_bsd(dest_addr_bsd) })
    else {
        return;
    };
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
        }
    }
}

/// Stores the active game UDP socket endpoint and logs when it changes.
fn store_game_endpoint(endpoint: GameSocketEndpoint) {
    let mut guard: MutexGuard<'_, Option<GameSocketEndpoint>> =
        GAME_ENDPOINT.lock().unwrap_or_else(PoisonError::into_inner);
    let changed: bool = *guard != Some(endpoint);
    *guard = Some(endpoint);
    CACHED_ENDPOINT_SOCKET_PTR.store(endpoint.socket_ptr, Ordering::Release);
    if changed {
        log_line(&format!(
            "captured game UDP socket endpoint (fsocket=0x{:X}, raw_sock=0x{:X}, addr_len={})",
            endpoint.socket_ptr, endpoint.raw_socket, endpoint.remote_addr_len
        ));
    }
}

/// Clears the cached game UDP socket endpoint and resets its lock-free mirror.
pub(crate) fn clear_game_endpoint() {
    let mut guard: MutexGuard<'_, Option<GameSocketEndpoint>> =
        GAME_ENDPOINT.lock().unwrap_or_else(PoisonError::into_inner);
    *guard = None;
    CACHED_ENDPOINT_SOCKET_PTR.store(0, Ordering::Release);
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
    sent >= 0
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
            let mut rx: MutexGuard<'_, VoiceRxState> =
                rx_state().lock().unwrap_or_else(PoisonError::into_inner);
            rx.push_voice_frame(peer_slot, flags, seq, payload, now);
        }
        Dhv2Message::Hello { .. } | Dhv2Message::Bye { .. } => {}
    }
}
