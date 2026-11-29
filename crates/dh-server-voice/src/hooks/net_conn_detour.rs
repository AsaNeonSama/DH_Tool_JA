//! Post-handshake `UNetConnection::ReceivedPacket` detour for 0x-amplification peer authorization.

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::MutexGuard;

use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::consts::patch::{
    ESOCKET_TYPE_DATAGRAM, OFFSET_FINTERNET_ADDR_STORAGE, OFFSET_FSOCKET_RAW_SOCKET,
    OFFSET_UIP_CONNECTION_SOCKET, OFFSET_UNET_CONNECTION_REMOTE_ADDR,
    RVA_FINTERNET_ADDR_BSD_VTABLE, RVA_FSOCKET_BSD_VTABLE, RVA_UIP_CONNECTION_VTABLE,
    RVA_UNET_CONNECTION_EOS_VTABLE, RVA_USTEAM_NET_CONNECTION_VTABLE, SOCKADDR_STORAGE_LEN,
};
use crate::hooks::{
    extract_peer_endpoint_checked, lock_relay_engine, read_raw_socket_checked,
    read_socket_type_checked, read_usize_checked, MODULE_BASE, ORIG_RECEIVED_PACKET,
};
use crate::logger::{is_logging_enabled, log_line};
use crate::patcher::is_plausible_user_ptr;
use crate::structs::patch::ReceivedPacketFn;
use crate::structs::relay::{PeerEndpoint, RelayEngine};

/// Ensures the first authorized post-handshake `UIpConnection` peer is logged at most once.
static FIRST_AUTH_PEER_LOGGED: AtomicBool = AtomicBool::new(false);

/// Post-handshake authorization detour on `UNetConnection::ReceivedPacket`.
///
/// Only invoked AFTER UE4's `StatelessConnectHandlerComponent` 3-way UDP handshake succeeds and
/// `PacketHandler::Incoming_Internal` validates the packet. Authorizes the connection's
/// `FInternetAddrBSD` on its `FSocketBSD` raw socket for 30 seconds, strictly wrapped in
/// `catch_unwind` so panics can never unwind across FFI into UE4.
pub(crate) unsafe extern "system" fn hooked_received_packet(
    conn_ptr: *mut c_void,
    reader_ptr: *mut c_void,
    is_reinjected: u8,
) {
    let orig_addr: usize = ORIG_RECEIVED_PACKET.load(Ordering::Acquire);

    let _auth_res: std::thread::Result<()> = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Validated inside `authorize_connection_if_ip` using `is_plausible_user_ptr` and vtable checks.
        unsafe { authorize_connection_if_ip(conn_ptr) };
    }));

    if orig_addr != 0 {
        // SAFETY: `orig_addr` points to our sealed `RX` trampoline for `UNetConnection::ReceivedPacket`.
        let orig_fn: ReceivedPacketFn =
            unsafe { std::mem::transmute::<usize, ReceivedPacketFn>(orig_addr) };
        // SAFETY: Always forward original call arguments untouched.
        unsafe { orig_fn(conn_ptr, reader_ptr, is_reinjected) };
    }
}

/// Validates a live `UIpConnection` and refreshes its peer endpoint in the 30-second auth table.
unsafe fn authorize_connection_if_ip(conn_ptr: *mut c_void) {
    let module_base: usize = MODULE_BASE.load(Ordering::Acquire);
    let min_conn_span: usize = OFFSET_UIP_CONNECTION_SOCKET + std::mem::size_of::<usize>();
    if module_base == 0 || !is_plausible_user_ptr(conn_ptr as usize, 8, min_conn_span) {
        return;
    }

    // SAFETY: `conn_ptr` is an 8-byte-aligned live `UNetConnection*` in canonical user space.
    let Some(conn_vtable): Option<usize> = (unsafe { read_usize_checked(conn_ptr, 0) }) else {
        return;
    };
    let is_ip_connection: bool = conn_vtable == module_base.wrapping_add(RVA_UIP_CONNECTION_VTABLE)
        || conn_vtable == module_base.wrapping_add(RVA_UNET_CONNECTION_EOS_VTABLE)
        || conn_vtable == module_base.wrapping_add(RVA_USTEAM_NET_CONNECTION_VTABLE);
    if !is_ip_connection {
        return;
    }

    // SAFETY: Verified `UIpConnection` instance; `+0x110` is `RemoteAddr.Object`, `+0x1B58` is `SocketPrivate`.
    let Some(remote_addr_raw): Option<usize> =
        (unsafe { read_usize_checked(conn_ptr, OFFSET_UNET_CONNECTION_REMOTE_ADDR) })
    else {
        return;
    };
    // SAFETY: Verified `UIpConnection` instance; `+0x1B58` is `SocketPrivate`.
    let Some(socket_raw): Option<usize> =
        (unsafe { read_usize_checked(conn_ptr, OFFSET_UIP_CONNECTION_SOCKET) })
    else {
        return;
    };

    let min_addr_span: usize = OFFSET_FINTERNET_ADDR_STORAGE + SOCKADDR_STORAGE_LEN;
    let min_sock_span: usize = OFFSET_FSOCKET_RAW_SOCKET + std::mem::size_of::<usize>();
    if !is_plausible_user_ptr(remote_addr_raw, 8, min_addr_span)
        || !is_plausible_user_ptr(socket_raw, 8, min_sock_span)
    {
        return;
    }

    let remote_addr_ptr: *const c_void = remote_addr_raw as *const c_void;
    let socket_ptr: *const c_void = socket_raw as *const c_void;

    // SAFETY: Verify exact primary vtables for `FInternetAddrBSD` and `FSocketBSD` before reading fields.
    let Some(addr_vtable): Option<usize> = (unsafe { read_usize_checked(remote_addr_ptr, 0) })
    else {
        return;
    };
    // SAFETY: Verified canonical user-space `FSocket*`.
    let Some(sock_vtable): Option<usize> = (unsafe { read_usize_checked(socket_ptr, 0) }) else {
        return;
    };
    if addr_vtable != module_base.wrapping_add(RVA_FINTERNET_ADDR_BSD_VTABLE)
        || sock_vtable != module_base.wrapping_add(RVA_FSOCKET_BSD_VTABLE)
    {
        return;
    }

    // SAFETY: Verified `FSocketBSD*`.
    let Some(socket_type): Option<u32> = (unsafe { read_socket_type_checked(socket_ptr) }) else {
        return;
    };
    // SAFETY: Verified `FSocketBSD*`.
    let Some(raw_socket): Option<usize> = (unsafe { read_raw_socket_checked(socket_ptr) }) else {
        return;
    };
    if socket_type != ESOCKET_TYPE_DATAGRAM || raw_socket == usize::MAX {
        return;
    }

    // SAFETY: Verified `FInternetAddrBSD*`.
    if let Some(peer) = unsafe { extract_peer_endpoint_checked(remote_addr_ptr) } {
        // SAFETY: Lock-free monotonic tick query.
        let now_ms: u64 = unsafe { GetTickCount64() };
        let mut guard: MutexGuard<'static, RelayEngine> = lock_relay_engine();
        guard.record_authenticated_peer(raw_socket, peer, now_ms);
        if is_logging_enabled() && !FIRST_AUTH_PEER_LOGGED.swap(true, Ordering::AcqRel) {
            let family: &str = match peer {
                PeerEndpoint::V4 { .. } => "AF_INET",
                PeerEndpoint::V6 { .. } => "AF_INET6",
            };
            log_line(&format!(
                "first post-handshake peer authorized (raw_socket={raw_socket}, family={family})"
            ));
        }
    }
}
