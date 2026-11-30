//! Live detour installation, safe pointer inspection helpers, and shared relay state for
//! `DreadHungerServer-Win64-Shipping.exe`.

#[cfg(windows)]
pub mod net_conn_detour;
#[cfg(windows)]
pub mod socket_detours;

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(windows)]
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};

#[cfg(windows)]
use crate::consts::patch::{
    EXPECTED_CLOSE_PROLOGUE, EXPECTED_RECEIVED_PACKET_PROLOGUE, EXPECTED_RECV_FROM_PROLOGUE,
    OFFSET_FINTERNET_ADDR_STORAGE, OFFSET_FSOCKET_RAW_SOCKET, OFFSET_FSOCKET_SOCKET_TYPE,
    RVA_FINTERNET_ADDR_BSD_VTABLE, RVA_FSOCKET_BSD_CLOSE, RVA_FSOCKET_BSD_RECV_FROM,
    RVA_FSOCKET_BSD_VTABLE, RVA_UIP_CONNECTION_VTABLE, RVA_UNET_CONNECTION_EOS_VTABLE,
    RVA_UNET_CONNECTION_RECEIVED_PACKET, RVA_USTEAM_NET_CONNECTION_VTABLE, SERVER_DETOUR_COUNT,
    SOCKADDR_STORAGE_LEN, TRAMPOLINE_PAYLOAD_LEN, TRAMP_OFF_CLOSE_BRIDGE, TRAMP_OFF_CLOSE_ORIG,
    TRAMP_OFF_RECV_BRIDGE, TRAMP_OFF_RECV_ORIG, TRAMP_OFF_RECV_PKT_BRIDGE, TRAMP_OFF_RECV_PKT_ORIG,
    WIN32_PATH_BUF_CAPACITY, WIN32_PATH_BUF_MAX, X64_INT3_BYTE,
};
#[cfg(windows)]
use crate::hooks::net_conn_detour::hooked_received_packet;
#[cfg(windows)]
use crate::hooks::socket_detours::{hooked_close, hooked_recv_from};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::memory::free_trampoline_page;
#[cfg(windows)]
use crate::patcher::{
    allocate_nearby_rw_page, encode_detour_site_patch, encode_jmp_abs_indirect,
    encode_original_trampoline, is_plausible_user_ptr, is_target_process_path,
    is_valid_image_rva_range, read_live_image_size, seal_trampoline_page_rx, write_protected_code,
};
use crate::structs::patch::HookInstallReport;
#[cfg(windows)]
use crate::structs::patch::{DetourError, PreparedTrampolines};
#[cfg(windows)]
use crate::structs::relay::{PeerEndpoint, RelayEngine};

/// Guards one-time hook installation across repeated initialization calls.
#[cfg(windows)]
static HOOKS_INITIALIZED: AtomicBool = AtomicBool::new(false);
/// Base address of `DreadHungerServer-Win64-Shipping.exe` used for runtime vtable checks.
#[cfg(windows)]
pub(crate) static MODULE_BASE: AtomicUsize = AtomicUsize::new(0);
/// Sealed `RX` original-function trampoline address for `FSocketBSD::RecvFrom`.
#[cfg(windows)]
pub(crate) static ORIG_RECV_FROM: AtomicUsize = AtomicUsize::new(0);
/// Sealed `RX` original-function trampoline address for `FSocketBSD::Close`.
#[cfg(windows)]
pub(crate) static ORIG_CLOSE: AtomicUsize = AtomicUsize::new(0);
/// Sealed `RX` original-function trampoline address for `UNetConnection::ReceivedPacket`.
#[cfg(windows)]
pub(crate) static ORIG_RECEIVED_PACKET: AtomicUsize = AtomicUsize::new(0);
/// Cached hook installation report captured during initialization.
#[cfg(windows)]
static LAST_REPORT: OnceLock<HookInstallReport> = OnceLock::new();
/// Global voice relay state shared across `RecvFrom`, `Close`, and `ReceivedPacket` detours.
#[cfg(windows)]
static RELAY_ENGINE: OnceLock<Mutex<RelayEngine>> = OnceLock::new();

/// Returns the cached hook installation report from initialization, if available.
#[must_use]
pub fn last_install_report() -> Option<HookInstallReport> {
    #[cfg(windows)]
    {
        LAST_REPORT.get().copied()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Installs the `FSocketBSD::RecvFrom`, `FSocketBSD::Close`, and post-handshake
/// `UNetConnection::ReceivedPacket` detours if the current process is
/// `DreadHungerServer-Win64-Shipping.exe`.
///
/// Safe to invoke from `DllMain` (`DLL_PROCESS_ATTACH`): performs no `LoadLibrary`, thread spawn,
/// or `WinSock` calls during installation, and leaves zero persistent `RWX` pages.
#[cfg(windows)]
#[must_use]
pub fn install_server_hooks_if_target() -> HookInstallReport {
    if HOOKS_INITIALIZED.swap(true, Ordering::AcqRel) {
        return LAST_REPORT.get().copied().unwrap_or(HookInstallReport {
            target_matched: false,
            hooks_installed: 0,
            error: None,
        });
    }

    let report: HookInstallReport = install_server_hooks_inner();
    let _stored: Result<(), HookInstallReport> = LAST_REPORT.set(report);
    report
}

/// Non-Windows stub returning an inert report.
#[cfg(not(windows))]
#[must_use]
pub fn install_server_hooks_if_target() -> HookInstallReport {
    HookInstallReport {
        target_matched: false,
        hooks_installed: 0,
        error: None,
    }
}

/// Locks the global [`RelayEngine`], recovering cleanly if a prior panic poisoned the mutex.
#[cfg(windows)]
pub(crate) fn lock_relay_engine() -> MutexGuard<'static, RelayEngine> {
    let mutex: &Mutex<RelayEngine> = RELAY_ENGINE.get_or_init(|| Mutex::new(RelayEngine::new()));
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reads a `usize` field at `base_ptr + offset` after verifying canonical user-space bounds.
#[cfg(windows)]
pub(crate) unsafe fn read_usize_checked(base_ptr: *const c_void, offset: usize) -> Option<usize> {
    let base_addr: usize = base_ptr as usize;
    let field_addr: usize = base_addr.checked_add(offset)?;
    let width: usize = std::mem::size_of::<usize>();
    if !is_plausible_user_ptr(field_addr, 1, width) {
        return None;
    }
    // SAFETY: Caller verified `base_ptr` points to a live object containing `offset`, and
    // `[field_addr, field_addr + width)` is verified within canonical user-mode memory.
    let bytes: &[u8] = unsafe { std::slice::from_raw_parts(field_addr as *const u8, width) };
    let arr: [u8; std::mem::size_of::<usize>()] = bytes.try_into().ok()?;
    Some(usize::from_ne_bytes(arr))
}

/// Reads `FSocketBSD::SocketType` (`+0x08`) after verifying canonical user-space bounds.
#[cfg(windows)]
pub(crate) unsafe fn read_socket_type_checked(socket_ptr: *const c_void) -> Option<u32> {
    let base_addr: usize = socket_ptr as usize;
    let field_addr: usize = base_addr.checked_add(OFFSET_FSOCKET_SOCKET_TYPE)?;
    let width: usize = std::mem::size_of::<u32>();
    if !is_plausible_user_ptr(field_addr, 1, width) {
        return None;
    }
    // SAFETY: Caller verified `socket_ptr` is a valid `FSocketBSD*`, and `[field_addr, field_addr + 4)`
    // lies within canonical user-mode memory.
    let bytes: &[u8] = unsafe { std::slice::from_raw_parts(field_addr as *const u8, width) };
    let arr: [u8; 4] = bytes.try_into().ok()?;
    Some(u32::from_ne_bytes(arr))
}

/// Reads the raw Win32 `SOCKET` handle from `FSocketBSD::Socket` (`+0x28`).
#[cfg(windows)]
pub(crate) unsafe fn read_raw_socket_checked(socket_ptr: *const c_void) -> Option<usize> {
    // SAFETY: Caller verified `socket_ptr` is a live `FSocketBSD*`; `Socket` resides at `+0x28`.
    unsafe { read_usize_checked(socket_ptr, OFFSET_FSOCKET_RAW_SOCKET) }
}

/// Extracts a normalized [`PeerEndpoint`] from `FInternetAddrBSD::Addr` (`+0x08`).
#[cfg(windows)]
pub(crate) unsafe fn extract_peer_endpoint_checked(
    source_addr_ptr: *const c_void,
) -> Option<PeerEndpoint> {
    let base_addr: usize = source_addr_ptr as usize;
    let storage_addr: usize = base_addr.checked_add(OFFSET_FINTERNET_ADDR_STORAGE)?;
    if !is_plausible_user_ptr(storage_addr, 1, SOCKADDR_STORAGE_LEN) {
        return None;
    }
    // SAFETY: `FInternetAddrBSD::Addr` (`SOCKADDR_STORAGE`, 128 bytes) resides at `+0x08` and is
    // bounds-checked within canonical user-mode memory.
    let storage_slice: &[u8] =
        unsafe { std::slice::from_raw_parts(storage_addr as *const u8, SOCKADDR_STORAGE_LEN) };
    PeerEndpoint::from_sockaddr_bytes(storage_slice)
}

/// Checks the host process identity and installs all server voice detours on a match.
#[cfg(windows)]
fn install_server_hooks_inner() -> HookInstallReport {
    let Some(exe_path): Option<String> = current_process_exe_path() else {
        return HookInstallReport {
            target_matched: false,
            hooks_installed: 0,
            error: None,
        };
    };

    if !is_target_process_path(&exe_path) {
        return HookInstallReport {
            target_matched: false,
            hooks_installed: 0,
            error: None,
        };
    }

    // SAFETY: Passing `PCWSTR::null()` returns the base handle of the main executable image
    // already loaded in the current process.
    let Ok(module_handle): Result<HMODULE, windows::core::Error> =
        (unsafe { GetModuleHandleW(PCWSTR::null()) })
    else {
        return HookInstallReport {
            target_matched: true,
            hooks_installed: 0,
            error: Some(DetourError::MemoryError),
        };
    };

    let module_base: usize = module_handle.0 as usize;
    let Some(image_size): Option<usize> = read_live_image_size(module_base) else {
        return HookInstallReport {
            target_matched: true,
            hooks_installed: 0,
            error: Some(DetourError::OutOfBounds),
        };
    };

    match install_detours(module_base, image_size) {
        Ok(()) => {
            log_line(
                "installed FSocketBSD::RecvFrom, FSocketBSD::Close, and UNetConnection::ReceivedPacket detours",
            );
            HookInstallReport {
                target_matched: true,
                hooks_installed: SERVER_DETOUR_COUNT,
                error: None,
            }
        }
        Err(err) => {
            log_line(&format!("failed to install detours: {err:?}"));
            HookInstallReport {
                target_matched: true,
                hooks_installed: 0,
                error: Some(err),
            }
        }
    }
}

/// Verifies that all detour target RVAs and runtime vtable RVAs lie within `image_size`.
#[cfg(windows)]
fn validate_image_rvas(image_size: usize) -> Result<(), DetourError> {
    let ptr_width: usize = std::mem::size_of::<usize>();
    let valid: bool =
        is_valid_image_rva_range(
            RVA_FSOCKET_BSD_RECV_FROM,
            EXPECTED_RECV_FROM_PROLOGUE.len(),
            image_size,
        ) && is_valid_image_rva_range(
            RVA_FSOCKET_BSD_CLOSE,
            EXPECTED_CLOSE_PROLOGUE.len(),
            image_size,
        ) && is_valid_image_rva_range(
            RVA_UNET_CONNECTION_RECEIVED_PACKET,
            EXPECTED_RECEIVED_PACKET_PROLOGUE.len(),
            image_size,
        ) && is_valid_image_rva_range(RVA_UIP_CONNECTION_VTABLE, ptr_width, image_size)
            && is_valid_image_rva_range(RVA_UNET_CONNECTION_EOS_VTABLE, ptr_width, image_size)
            && is_valid_image_rva_range(RVA_USTEAM_NET_CONNECTION_VTABLE, ptr_width, image_size)
            && is_valid_image_rva_range(RVA_FINTERNET_ADDR_BSD_VTABLE, ptr_width, image_size)
            && is_valid_image_rva_range(RVA_FSOCKET_BSD_VTABLE, ptr_width, image_size);
    if valid {
        Ok(())
    } else {
        Err(DetourError::OutOfBounds)
    }
}

/// Copies encoded trampoline machine code into `payload[offset..offset + src.len()]`.
#[cfg(windows)]
fn copy_payload_slot(payload: &mut [u8], offset: usize, src: &[u8]) -> Result<(), DetourError> {
    let end: usize = offset
        .checked_add(src.len())
        .ok_or(DetourError::AddressOverflow)?;
    let dst: &mut [u8] = payload
        .get_mut(offset..end)
        .ok_or(DetourError::OutOfBounds)?;
    dst.copy_from_slice(src);
    Ok(())
}

/// Verifies target prologues, seals the nearby `RX` trampoline page, and patches all 3 detours.
#[cfg(windows)]
fn install_detours(module_base: usize, image_size: usize) -> Result<(), DetourError> {
    validate_image_rvas(image_size)?;

    let recv_addr: usize = module_base
        .checked_add(RVA_FSOCKET_BSD_RECV_FROM)
        .ok_or(DetourError::AddressOverflow)?;
    let close_addr: usize = module_base
        .checked_add(RVA_FSOCKET_BSD_CLOSE)
        .ok_or(DetourError::AddressOverflow)?;
    let recv_pkt_addr: usize = module_base
        .checked_add(RVA_UNET_CONNECTION_RECEIVED_PACKET)
        .ok_or(DetourError::AddressOverflow)?;

    if !is_plausible_user_ptr(recv_addr, 1, EXPECTED_RECV_FROM_PROLOGUE.len())
        || !is_plausible_user_ptr(close_addr, 1, EXPECTED_CLOSE_PROLOGUE.len())
        || !is_plausible_user_ptr(recv_pkt_addr, 1, EXPECTED_RECEIVED_PACKET_PROLOGUE.len())
    {
        return Err(DetourError::OutOfBounds);
    }

    // SAFETY: All three target addresses are verified within `[module_base, module_base + image_size)`.
    let recv_prologue_live: &[u8] = unsafe {
        std::slice::from_raw_parts(recv_addr as *const u8, EXPECTED_RECV_FROM_PROLOGUE.len())
    };
    if recv_prologue_live != EXPECTED_RECV_FROM_PROLOGUE {
        return Err(DetourError::SignatureMismatch);
    }

    // SAFETY: `close_addr` is verified within `[module_base, module_base + image_size)`.
    let close_prologue_live: &[u8] = unsafe {
        std::slice::from_raw_parts(close_addr as *const u8, EXPECTED_CLOSE_PROLOGUE.len())
    };
    if close_prologue_live != EXPECTED_CLOSE_PROLOGUE {
        return Err(DetourError::SignatureMismatch);
    }

    // SAFETY: `recv_pkt_addr` is verified within `[module_base, module_base + image_size)`.
    let recv_pkt_prologue_live: &[u8] = unsafe {
        std::slice::from_raw_parts(
            recv_pkt_addr as *const u8,
            EXPECTED_RECEIVED_PACKET_PROLOGUE.len(),
        )
    };
    if recv_pkt_prologue_live != EXPECTED_RECEIVED_PACKET_PROLOGUE {
        return Err(DetourError::SignatureMismatch);
    }

    let tramp_page: usize =
        allocate_nearby_rw_page(module_base, image_size).ok_or(DetourError::MemoryError)?;

    let setup_result: Result<PreparedTrampolines, DetourError> =
        build_and_seal_trampolines(tramp_page, recv_addr, close_addr, recv_pkt_addr);
    let prepared: PreparedTrampolines = match setup_result {
        Ok(tramps) => tramps,
        Err(err) => {
            free_trampoline_page(tramp_page);
            return Err(err);
        }
    };

    // Publish module base and original trampoline addresses BEFORE patching target entries.
    MODULE_BASE.store(module_base, Ordering::Release);
    ORIG_RECV_FROM.store(prepared.recv_orig_addr, Ordering::Release);
    ORIG_CLOSE.store(prepared.close_orig_addr, Ordering::Release);
    ORIG_RECEIVED_PACKET.store(prepared.recv_pkt_orig_addr, Ordering::Release);

    write_protected_code(recv_addr, &prepared.recv_site_patch)?;
    if let Err(err) = write_protected_code(close_addr, &prepared.close_site_patch) {
        let _rollback: Result<(), DetourError> =
            write_protected_code(recv_addr, &EXPECTED_RECV_FROM_PROLOGUE);
        return Err(err);
    }
    if let Err(err) = write_protected_code(recv_pkt_addr, &prepared.recv_pkt_site_patch) {
        let _rb_close: Result<(), DetourError> =
            write_protected_code(close_addr, &EXPECTED_CLOSE_PROLOGUE);
        let _rb_recv: Result<(), DetourError> =
            write_protected_code(recv_addr, &EXPECTED_RECV_FROM_PROLOGUE);
        return Err(err);
    }
    Ok(())
}

/// Encodes all 3 entry bridges and original-function trampolines, then seals the page `RX`.
#[cfg(windows)]
fn build_and_seal_trampolines(
    tramp_page: usize,
    recv_addr: usize,
    close_addr: usize,
    recv_pkt_addr: usize,
) -> Result<PreparedTrampolines, DetourError> {
    let recv_bridge_addr: usize = tramp_page
        .checked_add(TRAMP_OFF_RECV_BRIDGE)
        .ok_or(DetourError::AddressOverflow)?;
    let recv_orig_addr: usize = tramp_page
        .checked_add(TRAMP_OFF_RECV_ORIG)
        .ok_or(DetourError::AddressOverflow)?;
    let close_bridge_addr: usize = tramp_page
        .checked_add(TRAMP_OFF_CLOSE_BRIDGE)
        .ok_or(DetourError::AddressOverflow)?;
    let close_orig_addr: usize = tramp_page
        .checked_add(TRAMP_OFF_CLOSE_ORIG)
        .ok_or(DetourError::AddressOverflow)?;
    let recv_pkt_bridge_addr: usize = tramp_page
        .checked_add(TRAMP_OFF_RECV_PKT_BRIDGE)
        .ok_or(DetourError::AddressOverflow)?;
    let recv_pkt_orig_addr: usize = tramp_page
        .checked_add(TRAMP_OFF_RECV_PKT_ORIG)
        .ok_or(DetourError::AddressOverflow)?;

    let recv_bridge_bytes: [u8; 14] =
        encode_jmp_abs_indirect(hooked_recv_from as *const () as usize)?;
    let recv_orig_bytes: Vec<u8> = encode_original_trampoline(
        &EXPECTED_RECV_FROM_PROLOGUE,
        recv_addr
            .checked_add(EXPECTED_RECV_FROM_PROLOGUE.len())
            .ok_or(DetourError::AddressOverflow)?,
    )?;

    let close_bridge_bytes: [u8; 14] = encode_jmp_abs_indirect(hooked_close as *const () as usize)?;
    let close_orig_bytes: Vec<u8> = encode_original_trampoline(
        &EXPECTED_CLOSE_PROLOGUE,
        close_addr
            .checked_add(EXPECTED_CLOSE_PROLOGUE.len())
            .ok_or(DetourError::AddressOverflow)?,
    )?;

    let recv_pkt_bridge_bytes: [u8; 14] =
        encode_jmp_abs_indirect(hooked_received_packet as *const () as usize)?;
    let recv_pkt_orig_bytes: Vec<u8> = encode_original_trampoline(
        &EXPECTED_RECEIVED_PACKET_PROLOGUE,
        recv_pkt_addr
            .checked_add(EXPECTED_RECEIVED_PACKET_PROLOGUE.len())
            .ok_or(DetourError::AddressOverflow)?,
    )?;

    let recv_site_patch: Vec<u8> = encode_detour_site_patch(
        recv_addr,
        recv_bridge_addr,
        EXPECTED_RECV_FROM_PROLOGUE.len(),
    )?;
    let close_site_patch: Vec<u8> =
        encode_detour_site_patch(close_addr, close_bridge_addr, EXPECTED_CLOSE_PROLOGUE.len())?;
    let recv_pkt_site_patch: Vec<u8> = encode_detour_site_patch(
        recv_pkt_addr,
        recv_pkt_bridge_addr,
        EXPECTED_RECEIVED_PACKET_PROLOGUE.len(),
    )?;

    let mut page_payload: [u8; TRAMPOLINE_PAYLOAD_LEN] = [X64_INT3_BYTE; TRAMPOLINE_PAYLOAD_LEN];
    copy_payload_slot(&mut page_payload, TRAMP_OFF_RECV_BRIDGE, &recv_bridge_bytes)?;
    copy_payload_slot(&mut page_payload, TRAMP_OFF_RECV_ORIG, &recv_orig_bytes)?;
    copy_payload_slot(
        &mut page_payload,
        TRAMP_OFF_CLOSE_BRIDGE,
        &close_bridge_bytes,
    )?;
    copy_payload_slot(&mut page_payload, TRAMP_OFF_CLOSE_ORIG, &close_orig_bytes)?;
    copy_payload_slot(
        &mut page_payload,
        TRAMP_OFF_RECV_PKT_BRIDGE,
        &recv_pkt_bridge_bytes,
    )?;
    copy_payload_slot(
        &mut page_payload,
        TRAMP_OFF_RECV_PKT_ORIG,
        &recv_pkt_orig_bytes,
    )?;

    seal_trampoline_page_rx(tramp_page, &page_payload)?;
    Ok(PreparedTrampolines {
        recv_orig_addr,
        close_orig_addr,
        recv_pkt_orig_addr,
        recv_site_patch,
        close_site_patch,
        recv_pkt_site_patch,
    })
}

/// Queries the full filesystem path of the current process executable image.
#[cfg(windows)]
fn current_process_exe_path() -> Option<String> {
    let mut capacity: usize = WIN32_PATH_BUF_CAPACITY;
    while capacity <= WIN32_PATH_BUF_MAX {
        let mut buf: Vec<u16> = vec![0u16; capacity];
        // SAFETY: `buf` is a writable UTF-16 slice of length `capacity`, and `None` queries the
        // current process image path.
        let written: u32 = unsafe { GetModuleFileNameW(None, &mut buf) };
        if written == 0 {
            return None;
        }
        let written_usize: usize = usize::try_from(written).ok()?;
        if written_usize < capacity {
            let slice: &[u16] = buf.get(..written_usize)?;
            return Some(String::from_utf16_lossy(slice));
        }
        capacity = capacity.checked_mul(2)?;
    }
    None
}
