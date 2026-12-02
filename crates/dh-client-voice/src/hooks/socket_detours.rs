use std::ffi::c_void;
use std::sync::atomic::Ordering;

use dh_voice_proto::is_dhv2_packet;
#[cfg(windows)]
use windows::Win32::Networking::WinSock::{WSASetLastError, WSAEWOULDBLOCK};

use crate::consts::engine::{
    FSOCKET_TYPE_DATAGRAM, MAX_DHV2_DRAIN_PER_RECV, SOCKET_RECV_FLAG_PEEK,
};
use crate::consts::ue4::{OFFSET_FSOCKET_BSD_RAW_SOCKET, OFFSET_FSOCKET_BSD_SOCKET_TYPE};
use crate::engine::{
    on_dhv2_datagram_received, on_socket_close_observed, on_socket_send_to_observed,
};
use crate::hooks::ptr_guard::{is_plausible_user_ptr, read_u32_at, read_usize_at};
use crate::hooks::{
    IN_DEDICATED_MATCH, ORIG_SOCKET_CLOSE, ORIG_SOCKET_RECV_FROM, ORIG_SOCKET_SEND_TO,
};
use crate::structs::ue4::{SocketCloseFn, SocketRecvFromFn, SocketSendToFn};

/// Detour entry point for `FSocketBSD::RecvFrom(this, Data, BufSize, BytesRead, Source, Flags)`.
///
/// Drains up to `256` `DHV2` voice datagrams on UDP sockets before returning control to UE4
/// `UNetConnection`, including consuming `MSG_PEEK` (`flags & 2`) datagrams so UE4 never loops.
/// Wrapped in `catch_unwind` so Rust panics can never unwind across FFI into UE4.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `FSocketBSD::RecvFrom` detour with valid
/// pointer arguments matching UE4's `FSocketBSD::RecvFrom` ABI.
pub unsafe extern "C" fn detour_socket_recv_from(
    socket: *mut c_void,
    data: *mut u8,
    buffer_size: i32,
    bytes_read: *mut i32,
    source: *mut c_void,
    flags: u32,
) -> u8 {
    let res: Result<u8, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: Forwarding verified FFI arguments to internal handler.
            unsafe {
                detour_socket_recv_from_inner(socket, data, buffer_size, bytes_read, source, flags)
            }
        }));
    res.unwrap_or(0)
}

/// Drains intercepted `DHV2` UDP datagrams before returning non-voice traffic to `FSocketBSD::RecvFrom`.
unsafe fn detour_socket_recv_from_inner(
    socket: *mut c_void,
    data: *mut u8,
    buffer_size: i32,
    bytes_read: *mut i32,
    source: *mut c_void,
    flags: u32,
) -> u8 {
    let orig_addr: usize = ORIG_SOCKET_RECV_FROM.load(Ordering::Acquire);
    if orig_addr == 0 {
        return 0;
    }
    // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
    let orig_fn: SocketRecvFromFn =
        unsafe { std::mem::transmute::<usize, SocketRecvFromFn>(orig_addr) };

    if !is_plausible_user_ptr(socket, std::mem::align_of::<usize>())
        || !is_plausible_user_ptr(data, 1)
        || !is_plausible_user_ptr(bytes_read, std::mem::align_of::<i32>())
        || buffer_size <= 0
    {
        // SAFETY: Forwarding invalid/edge arguments directly to original `FSocketBSD::RecvFrom`.
        return unsafe { orig_fn(socket, data, buffer_size, bytes_read, source, flags) };
    }

    // SAFETY: `FSocketBSD::SocketType` (`u32`) is verified at `+0x08`.
    let Some(socket_type): Option<u32> =
        (unsafe { read_u32_at(socket, OFFSET_FSOCKET_BSD_SOCKET_TYPE) })
    else {
        // SAFETY: Forwarding directly on unreadable socket header.
        return unsafe { orig_fn(socket, data, buffer_size, bytes_read, source, flags) };
    };
    if socket_type != FSOCKET_TYPE_DATAGRAM {
        // SAFETY: Non-UDP (e.g., TCP) sockets pass straight through untouched.
        return unsafe { orig_fn(socket, data, buffer_size, bytes_read, source, flags) };
    }

    let max_buf_usize: usize = usize::try_from(buffer_size).unwrap_or(0);
    for _iter in 0..MAX_DHV2_DRAIN_PER_RECV {
        // SAFETY: Invoking original `FSocketBSD::RecvFrom` on live UDP socket.
        let ok: u8 = unsafe { orig_fn(socket, data, buffer_size, bytes_read, source, flags) };
        if ok == 0 {
            return 0;
        }
        // SAFETY: `bytes_read` is a verified aligned user-space output pointer.
        let read_i32: i32 = unsafe { *bytes_read };
        if read_i32 <= 0 {
            return ok;
        }
        let read_usize: usize = usize::try_from(read_i32).unwrap_or(0).min(max_buf_usize);
        // SAFETY: `data` holds `read_usize` readable bytes just populated by `orig_fn`.
        let packet_slice: &[u8] = unsafe { std::slice::from_raw_parts(data, read_usize) };
        if !is_dhv2_packet(packet_slice) {
            return ok;
        }

        // If UE4 peeked (`MSG_PEEK`, bit 1), consume the `DHV2` datagram from the OS queue so
        // UE4 does not repeatedly peek the same voice packet. Re-verify `is_dhv2_packet` in case
        // a concurrent socket drain left a normal UE4 game packet at the head of the queue.
        let effective_len: usize = if (flags & SOCKET_RECV_FLAG_PEEK) != 0 {
            // SAFETY: Consuming the peeked `DHV2` datagram with `MSG_PEEK` cleared.
            let consume_ok: u8 = unsafe {
                orig_fn(
                    socket,
                    data,
                    buffer_size,
                    bytes_read,
                    source,
                    flags & !SOCKET_RECV_FLAG_PEEK,
                )
            };
            if consume_ok == 0 {
                return 0;
            }
            // SAFETY: `bytes_read` holds the consumed byte count.
            let consumed_i32: i32 = unsafe { *bytes_read };
            if consumed_i32 <= 0 {
                return consume_ok;
            }
            let consumed_len: usize = usize::try_from(consumed_i32)
                .unwrap_or(0)
                .min(max_buf_usize);
            // SAFETY: `data` holds `consumed_len` readable bytes from the consuming `orig_fn`.
            let popped_slice: &[u8] = unsafe { std::slice::from_raw_parts(data, consumed_len) };
            if !is_dhv2_packet(popped_slice) {
                return consume_ok;
            }
            consumed_len
        } else {
            read_usize
        };

        // SAFETY: `FSocketBSD::Socket` (Win32 `SOCKET`) is verified at `+0x28`.
        let raw_socket: usize =
            unsafe { read_usize_at(socket, OFFSET_FSOCKET_BSD_RAW_SOCKET) }.unwrap_or(0);
        // SAFETY: `data` holds `effective_len` readable bytes of the `DHV2` packet.
        let dhv2_slice: &[u8] = unsafe { std::slice::from_raw_parts(data, effective_len) };
        // SAFETY: `source` was populated by `FSocketBSD::RecvFrom` as a live `FInternetAddrBSD`.
        unsafe {
            on_dhv2_datagram_received(socket as usize, raw_socket, source, dhv2_slice);
        }
    }

    // Flood guard: match UE4's genuine UDP `WSAEWOULDBLOCK` return contract (`*bytes_read = 0`,
    // `WSASetLastError(WSAEWOULDBLOCK)`, return `false`/`0`) so `UIpNetDriver::TickDispatch`
    // exits cleanly without miscounting leftover bytes or incrementing `BadPacketCounter`.
    #[cfg(windows)]
    // SAFETY: Sets thread-local WinSock error code to `WSAEWOULDBLOCK` matching native `recvfrom`.
    unsafe {
        WSASetLastError(WSAEWOULDBLOCK.0);
    }
    // SAFETY: `bytes_read` is a verified aligned user-space output pointer.
    unsafe {
        *bytes_read = 0;
    }
    0
}

/// Detour entry point for `FSocketBSD::SendTo(this, Data, Count, BytesSent, Dest)`.
///
/// Forwards untouched to original `FSocketBSD::SendTo`, then caches the Dedicated Server game
/// UDP socket handle and destination `SOCKADDR_STORAGE` when `socket == UIpNetDriver::GetSocket()`.
/// Wrapped in `catch_unwind` so Rust panics can never unwind across FFI into UE4.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `FSocketBSD::SendTo` detour.
pub unsafe extern "C" fn detour_socket_send_to(
    socket: *mut c_void,
    data: *const u8,
    count: i32,
    bytes_sent: *mut i32,
    dest: *const c_void,
) -> u8 {
    let res: Result<u8, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: Forwarding verified FFI arguments to internal handler.
            unsafe { detour_socket_send_to_inner(socket, data, count, bytes_sent, dest) }
        }));
    res.unwrap_or(0)
}

/// Forwards `FSocketBSD::SendTo` and caches the active Dedicated Server game UDP endpoint.
unsafe fn detour_socket_send_to_inner(
    socket: *mut c_void,
    data: *const u8,
    count: i32,
    bytes_sent: *mut i32,
    dest: *const c_void,
) -> u8 {
    let orig_addr: usize = ORIG_SOCKET_SEND_TO.load(Ordering::Acquire);
    if orig_addr == 0 {
        return 0;
    }
    // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
    let orig_fn: SocketSendToFn =
        unsafe { std::mem::transmute::<usize, SocketSendToFn>(orig_addr) };
    // SAFETY: Always forward UE4's outgoing packet untouched first.
    let ok: u8 = unsafe { orig_fn(socket, data, count, bytes_sent, dest) };

    if ok != 0
        && is_plausible_user_ptr(socket, std::mem::align_of::<usize>())
        && is_plausible_user_ptr(dest, 1)
        && IN_DEDICATED_MATCH.load(Ordering::Acquire)
    {
        // SAFETY: `FSocketBSD::SocketType` (`u32`) is verified at `+0x08`.
        let socket_type_opt: Option<u32> =
            unsafe { read_u32_at(socket, OFFSET_FSOCKET_BSD_SOCKET_TYPE) };
        if socket_type_opt == Some(FSOCKET_TYPE_DATAGRAM) {
            // SAFETY: `FSocketBSD::Socket` (Win32 `SOCKET`) is verified at `+0x28`.
            let raw_socket: usize =
                unsafe { read_usize_at(socket, OFFSET_FSOCKET_BSD_RAW_SOCKET) }.unwrap_or(0);
            // SAFETY: `dest` is a live `const FInternetAddrBSD*` from `FSocketBSD::SendTo`.
            unsafe {
                on_socket_send_to_observed(socket as usize, raw_socket, dest);
            }
        }
    }

    ok
}

/// Detour entry point for `FSocketBSD::Close(FSocketBSD* this)`.
///
/// Atomically invalidates any cached game UDP endpoint BEFORE invoking `closesocket`, preventing
/// the WASAPI capture thread from ever calling `sendto` on a closed or recycled socket handle.
/// Wrapped in `catch_unwind` so Rust panics can never unwind across FFI into UE4.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `FSocketBSD::Close` detour.
pub unsafe extern "C" fn detour_socket_close(socket: *mut c_void) -> u8 {
    let res: Result<u8, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if is_plausible_user_ptr(socket, 1) {
                on_socket_close_observed(socket as usize);
            }

            let orig_addr: usize = ORIG_SOCKET_CLOSE.load(Ordering::Acquire);
            if orig_addr == 0 {
                return 0;
            }
            // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
            let orig_fn: SocketCloseFn =
                unsafe { std::mem::transmute::<usize, SocketCloseFn>(orig_addr) };
            // SAFETY: Forwarding directly to original `FSocketBSD::Close`.
            unsafe { orig_fn(socket) }
        }));
    res.unwrap_or(0)
}
