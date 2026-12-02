//! `FSocketBSD::RecvFrom` and `FSocketBSD::Close` detours with FFI panic containment.

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::MutexGuard;

use dh_voice_proto::is_dhv2_packet;
use windows::core::PSTR;
use windows::Win32::Networking::WinSock::{
    getsockopt, sendto, setsockopt, WSAGetLastError, WSASetLastError, SOCKADDR, SOCKET, SOL_SOCKET,
    SO_RCVBUF, SO_SNDBUF, WSAEWOULDBLOCK,
};
use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::consts::patch::{
    ESOCKET_RECEIVE_FLAG_PEEK, ESOCKET_TYPE_DATAGRAM, OFFSET_FINTERNET_ADDR_STORAGE,
    OFFSET_FSOCKET_RAW_SOCKET, SOCKADDR_STORAGE_LEN,
};
use crate::consts::relay::{
    MAX_DHV2_DRAIN_PER_CALL, SERVER_UDP_RCVBUF_TARGETS, SERVER_UDP_SNDBUF_TARGETS,
};
use crate::hooks::{
    extract_peer_endpoint_checked, lock_relay_engine, read_raw_socket_checked,
    read_socket_type_checked, ORIG_CLOSE, ORIG_RECV_FROM,
};
use crate::logger::{is_logging_enabled, log_line};
use crate::patcher::is_plausible_user_ptr;
use crate::structs::patch::{CloseFn, RecvFromFn};
use crate::structs::relay::{
    AlignedSockAddr, OutboundControlPacket, PeerEndpoint, RelayDispatch, RelayEngine,
};

/// Ensures the first observed UDP `RecvFrom` call is logged at most once.
static FIRST_RECV_LOGGED: AtomicBool = AtomicBool::new(false);
/// Ensures the first silently dropped unauthenticated DHV2 packet is logged at most once.
static FIRST_UNAUTH_DROP_LOGGED: AtomicBool = AtomicBool::new(false);
/// Ensures the first transmitted DHV2 control batch is logged at most once.
static FIRST_CONTROL_SENT_LOGGED: AtomicBool = AtomicBool::new(false);
/// Ensures the first relayed DHV2 voice frame is logged at most once.
static FIRST_VOICE_RELAY_LOGGED: AtomicBool = AtomicBool::new(false);
/// Raw Win32 UDP `SOCKET` handle whose `SO_RCVBUF`/`SO_SNDBUF` were already raised (`0` = none).
static TUNED_UDP_RAW_SOCKET: AtomicUsize = AtomicUsize::new(0);

/// Raises a `WinSock` integer buffer option (`SO_RCVBUF` or `SO_SNDBUF`) to the largest accepted
/// size in `targets` (descending order), returning `(previous_bytes, applied_bytes)`.
fn raise_socket_buffer_with_fallback(sock: SOCKET, optname: i32, targets: &[i32]) -> (i32, i32) {
    let mut current_bytes: [u8; 4] = [0u8; 4];
    let mut opt_len: i32 = 4;
    // SAFETY: `current_bytes` is a 4-byte writable buffer matching `opt_len == 4` for `SOL_SOCKET`.
    let get_rc: i32 = unsafe {
        getsockopt(
            sock,
            SOL_SOCKET,
            optname,
            PSTR(current_bytes.as_mut_ptr()),
            &raw mut opt_len,
        )
    };
    let prev: i32 = if get_rc == 0 && opt_len == 4 {
        i32::from_ne_bytes(current_bytes)
    } else {
        0
    };
    for &target_bytes in targets {
        if prev >= target_bytes {
            return (prev, prev);
        }
        let target_raw: [u8; 4] = target_bytes.to_ne_bytes();
        // SAFETY: `sock` is a live UDP socket handle and `target_raw` is a valid 4-byte `i32` option.
        let set_rc: i32 = unsafe { setsockopt(sock, SOL_SOCKET, optname, Some(&target_raw)) };
        if set_rc == 0 {
            return (prev, target_bytes);
        }
    }
    (prev, prev)
}

/// Ensures the shared dedicated-server UE4 game UDP socket has generous OS receive (`2 MiB`) and
/// send (`4 MiB`) buffers with step-down fallback so 8-player 7x voice fan-out and 30 Hz combat
/// ticks never overflow UE4's `128 KiB` default kernel buffer while staying 2C4G-friendly.
fn ensure_udp_socket_buffers_tuned(raw_socket: usize) {
    if raw_socket == 0 || raw_socket == usize::MAX {
        return;
    }
    if TUNED_UDP_RAW_SOCKET.load(Ordering::Acquire) == raw_socket {
        return;
    }
    let sock: SOCKET = SOCKET(raw_socket);
    let (prev_rcv, new_rcv): (i32, i32) =
        raise_socket_buffer_with_fallback(sock, SO_RCVBUF, &SERVER_UDP_RCVBUF_TARGETS);
    let (prev_snd, new_snd): (i32, i32) =
        raise_socket_buffer_with_fallback(sock, SO_SNDBUF, &SERVER_UDP_SNDBUF_TARGETS);
    TUNED_UDP_RAW_SOCKET.store(raw_socket, Ordering::Release);
    if is_logging_enabled() && (new_rcv != prev_rcv || new_snd != prev_snd) {
        log_line(&format!(
            "tuned server UDP socket buffers: raw_socket={raw_socket} rcv={prev_rcv}->{new_rcv} snd={prev_snd}->{new_snd}"
        ));
    }
}

/// Transmits a raw UDP datagram over `raw_socket` to `target` via `WinSock` `sendto`.
fn send_udp_packet(raw_socket: usize, target: PeerEndpoint, payload: &[u8]) {
    let (raw_addr, addr_len): ([u8; 28], i32) = target.to_sockaddr_bytes();
    let aligned: AlignedSockAddr = AlignedSockAddr { bytes: raw_addr };
    let sockaddr_ptr: *const SOCKADDR = (&raw const aligned).cast::<SOCKADDR>();
    // SAFETY: `raw_socket` is the live Win32 UDP socket handle owned by `FSocketBSD`, `payload`
    // is a valid byte slice, and `aligned` holds an 8-byte-aligned `SOCKADDR_IN`/`SOCKADDR_IN6`
    // of exact length `addr_len`.
    let sent: i32 = unsafe { sendto(SOCKET(raw_socket), payload, 0, sockaddr_ptr, addr_len) };
    if sent < 0 && is_logging_enabled() {
        // SAFETY: `WSAGetLastError` reads thread-local WinSock error code after failed `sendto`.
        let wsa_err: i32 = unsafe { WSAGetLastError().0 };
        log_line(&format!(
            "sendto failed: raw_socket={raw_socket} len={} wsa_err={wsa_err}",
            payload.len()
        ));
    }
}

/// Sends a serialized DHV2 control packet (`HelloAck` or `PeerMap`) to its destination peer.
fn send_control_packet(raw_socket: usize, pkt: &OutboundControlPacket) {
    send_udp_packet(raw_socket, pkt.target, &pkt.payload);
}

/// Detour for `FSocketBSD::RecvFrom` (Win64 ABI), strictly wrapped in `catch_unwind`.
pub(crate) unsafe extern "system" fn hooked_recv_from(
    socket_ptr: *mut c_void,
    data: *mut u8,
    buffer_size: i32,
    bytes_read: *mut i32,
    source: *mut c_void,
    flags: u32,
) -> u8 {
    let outcome: std::thread::Result<u8> = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Forwarding live `FSocketBSD::RecvFrom` arguments into our guarded handler.
        unsafe { hooked_recv_from_inner(socket_ptr, data, buffer_size, bytes_read, source, flags) }
    }));
    outcome.unwrap_or(0)
}

/// Inner `FSocketBSD::RecvFrom` handler draining up to 256 DHV2 packets per UE4 receive call.
unsafe fn hooked_recv_from_inner(
    socket_ptr: *mut c_void,
    data: *mut u8,
    buffer_size: i32,
    bytes_read: *mut i32,
    source: *mut c_void,
    flags: u32,
) -> u8 {
    let orig_addr: usize = ORIG_RECV_FROM.load(Ordering::Acquire);
    if orig_addr == 0 {
        return 0;
    }
    // SAFETY: `orig_addr` points to our sealed `RX` trampoline executing the verified
    // `FSocketBSD::RecvFrom` prologue and resuming the original Win64 ABI function.
    let orig_fn: RecvFromFn = unsafe { std::mem::transmute::<usize, RecvFromFn>(orig_addr) };

    let Ok(max_buf): Result<usize, core::num::TryFromIntError> = usize::try_from(buffer_size)
    else {
        // SAFETY: Invalid/non-positive `buffer_size` delegates untouched to UE4.
        return unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, flags) };
    };
    let min_socket_span: usize = OFFSET_FSOCKET_RAW_SOCKET + std::mem::size_of::<usize>();
    let min_source_span: usize = OFFSET_FINTERNET_ADDR_STORAGE + SOCKADDR_STORAGE_LEN;

    if max_buf == 0
        || !is_plausible_user_ptr(socket_ptr as usize, 8, min_socket_span)
        || !is_plausible_user_ptr(data as usize, 1, max_buf)
        || !is_plausible_user_ptr(bytes_read as usize, 4, std::mem::size_of::<i32>())
        || !is_plausible_user_ptr(source as usize, 8, min_source_span)
    {
        // SAFETY: Forwarding edge/unverified arguments directly to original `FSocketBSD::RecvFrom`.
        return unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, flags) };
    }

    // SAFETY: `socket_ptr` is verified in canonical user space; check UDP datagram type (`1`).
    let Some(socket_type): Option<u32> = (unsafe { read_socket_type_checked(socket_ptr) }) else {
        // SAFETY: Fallback to original `FSocketBSD::RecvFrom`.
        return unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, flags) };
    };
    if socket_type != ESOCKET_TYPE_DATAGRAM {
        // SAFETY: Non-UDP sockets bypass voice demultiplexing untouched.
        return unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, flags) };
    }

    // SAFETY: `socket_ptr` is a verified UDP `FSocketBSD*`.
    let Some(raw_socket): Option<usize> = (unsafe { read_raw_socket_checked(socket_ptr) }) else {
        // SAFETY: Fallback to original `FSocketBSD::RecvFrom`.
        return unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, flags) };
    };
    if raw_socket == usize::MAX {
        // SAFETY: Invalid socket handle delegates directly to UE4.
        return unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, flags) };
    }

    ensure_udp_socket_buffers_tuned(raw_socket);

    if is_logging_enabled() && !FIRST_RECV_LOGGED.swap(true, Ordering::AcqRel) {
        log_line(&format!(
            "first UDP RecvFrom call: raw_socket={raw_socket} flags={flags}"
        ));
    }

    let is_peek: bool = (flags & ESOCKET_RECEIVE_FLAG_PEEK) != 0;

    for _iter in 0..MAX_DHV2_DRAIN_PER_CALL {
        // SAFETY: Invoking original `FSocketBSD::RecvFrom` with UE4's exact caller arguments.
        let ok: u8 = unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, flags) };
        if ok == 0 {
            return 0;
        }

        // SAFETY: `bytes_read` is verified 4-byte-aligned in user space and initialized by `orig_fn`.
        let mut read_len_i32: i32 = unsafe { *bytes_read };
        if read_len_i32 <= 0 {
            return ok;
        }

        let Ok(mut read_len): Result<usize, core::num::TryFromIntError> =
            usize::try_from(read_len_i32)
        else {
            return ok;
        };
        if read_len > max_buf {
            return ok;
        }

        // SAFETY: `data` has at least `read_len <= max_buf` initialized bytes from `orig_fn`.
        let initial_slice: &[u8] = unsafe { std::slice::from_raw_parts(data, read_len) };

        if !is_dhv2_packet(initial_slice) {
            // Normal UE4 game packet: return untouched to UE4. Peer authorization happens
            // STRICTLY post-handshake inside `UNetConnection::ReceivedPacket` (0x amplification).
            return ok;
        }

        if is_peek {
            let pop_flags: u32 = flags & !ESOCKET_RECEIVE_FLAG_PEEK;
            // SAFETY: Draining the peeked DHV2 datagram so UE4 never loops on the same packet.
            let pop_ok: u8 =
                unsafe { orig_fn(socket_ptr, data, buffer_size, bytes_read, source, pop_flags) };
            if pop_ok == 0 {
                return 0;
            }
            // SAFETY: `bytes_read` was populated by the consuming `orig_fn`.
            read_len_i32 = unsafe { *bytes_read };
            if read_len_i32 <= 0 {
                return pop_ok;
            }
            let Ok(popped_len): Result<usize, core::num::TryFromIntError> =
                usize::try_from(read_len_i32)
            else {
                return pop_ok;
            };
            if popped_len > max_buf {
                return pop_ok;
            }
            read_len = popped_len;

            // SAFETY: Re-verify the popped packet is still DHV2 in case of concurrent socket drain.
            let popped_check: &[u8] = unsafe { std::slice::from_raw_parts(data, read_len) };
            if !is_dhv2_packet(popped_check) {
                return pop_ok;
            }
        }

        // SAFETY: `source` is validated in user space and populated by `orig_fn`.
        if let Some(sender) = unsafe { extract_peer_endpoint_checked(source) } {
            // SAFETY: `data` is exclusively owned by this `RecvFrom` invocation for `read_len` bytes.
            let packet_mut: &mut [u8] = unsafe { std::slice::from_raw_parts_mut(data, read_len) };
            // SAFETY: Lock-free monotonic tick query.
            let now_ms: u64 = unsafe { GetTickCount64() };

            let dispatch: RelayDispatch = {
                let mut guard: MutexGuard<'static, RelayEngine> = lock_relay_engine();
                guard.handle_dhv2_packet(raw_socket, sender, packet_mut, now_ms)
            };

            // Mutex is released BEFORE any WinSock `sendto` syscalls!
            match dispatch {
                RelayDispatch::Drop => {
                    if is_logging_enabled()
                        && !FIRST_UNAUTH_DROP_LOGGED.swap(true, Ordering::AcqRel)
                    {
                        log_line(&format!(
                            "silently dropped unauthenticated/rejected DHV2 packet ({read_len}B)"
                        ));
                    }
                }
                RelayDispatch::SendControl(packets) => {
                    if is_logging_enabled()
                        && !FIRST_CONTROL_SENT_LOGGED.swap(true, Ordering::AcqRel)
                    {
                        log_line(&format!(
                            "first DHV2 control batch dispatched (count={}, raw_socket={raw_socket})",
                            packets.len()
                        ));
                    }
                    for pkt in packets {
                        send_control_packet(raw_socket, &pkt);
                    }
                }
                RelayDispatch::RelayVoice {
                    voice_packets,
                    control_packets,
                } => {
                    if is_logging_enabled()
                        && !FIRST_VOICE_RELAY_LOGGED.swap(true, Ordering::AcqRel)
                    {
                        log_line(&format!(
                            "first DHV3 encrypted VoiceFrame relayed (in_bytes={read_len}, recipients={}, raw_socket={raw_socket})",
                            voice_packets.len()
                        ));
                    }
                    for pkt in voice_packets {
                        send_control_packet(raw_socket, &pkt);
                    }
                    for pkt in control_packets {
                        send_control_packet(raw_socket, &pkt);
                    }
                }
            }
        }
    }

    // All `MAX_DHV2_DRAIN_PER_CALL` slots were DHV2 packets: match UE4's genuine UDP
    // `WSAEWOULDBLOCK` return contract (`*BytesRead = 0`, `WSASetLastError(WSAEWOULDBLOCK)`,
    // return `false`/`0`) so `UIpNetDriver::TickDispatch` exits cleanly without miscounting
    // leftover bytes or incrementing `FDDoSDetection::BadPacketCounter`.
    // SAFETY: Sets thread-local WinSock error code to `WSAEWOULDBLOCK` matching native `recvfrom`.
    unsafe {
        WSASetLastError(WSAEWOULDBLOCK.0);
    }
    // SAFETY: `bytes_read` is verified 4-byte-aligned in user space.
    unsafe {
        *bytes_read = 0;
    }
    0
}

/// Detour for `FSocketBSD::Close` (Win64 ABI), strictly wrapped in `catch_unwind`.
pub(crate) unsafe extern "system" fn hooked_close(socket_ptr: *mut c_void) -> u8 {
    let orig_addr: usize = ORIG_CLOSE.load(Ordering::Acquire);
    if orig_addr == 0 {
        return 0;
    }

    let _cleanup: std::thread::Result<()> = catch_unwind(AssertUnwindSafe(|| {
        let min_socket_span: usize = OFFSET_FSOCKET_RAW_SOCKET + std::mem::size_of::<usize>();
        if is_plausible_user_ptr(socket_ptr as usize, 8, min_socket_span) {
            // SAFETY: Read `FSocketBSD::Socket` BEFORE `orig_close` resets it to `INVALID_SOCKET`.
            if let Some(raw_socket) = unsafe { read_raw_socket_checked(socket_ptr) } {
                if raw_socket != usize::MAX {
                    let _cleared: Result<usize, usize> = TUNED_UDP_RAW_SOCKET.compare_exchange(
                        raw_socket,
                        0,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                    let mut guard: MutexGuard<'static, RelayEngine> = lock_relay_engine();
                    guard.on_socket_closed(raw_socket);
                }
            }
        }
    }));

    // SAFETY: `orig_addr` points to our sealed `RX` trampoline for `FSocketBSD::Close`.
    let orig_fn: CloseFn = unsafe { std::mem::transmute::<usize, CloseFn>(orig_addr) };
    // SAFETY: Always forward to original `FSocketBSD::Close` so the OS socket handle is never leaked.
    unsafe { orig_fn(socket_ptr) }
}
