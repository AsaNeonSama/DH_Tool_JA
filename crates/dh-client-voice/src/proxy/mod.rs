use std::sync::atomic::{AtomicUsize, Ordering};

use crate::consts::proxy::X3DAUDIO_EXPORT_COUNT;
use crate::structs::patch::PatchReport;

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::sync::OnceLock;
#[cfg(windows)]
use windows::core::{BOOL, PCSTR, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{
    DisableThreadLibraryCalls, GetProcAddress, LoadLibraryW,
};
#[cfg(windows)]
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
#[cfg(windows)]
use windows::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
#[cfg(windows)]
use windows::Win32::System::Threading::{InitOnceExecuteOnce, INIT_ONCE};

#[cfg(windows)]
use crate::consts::proxy::{
    REAL_X3DAUDIO_DLL_NAME, WIN32_PATH_BUF_CAPACITY, WIN32_PATH_BUF_MAX, X3DAUDIO_EXPORTS,
};
#[cfg(windows)]
use crate::engine::shutdown_for_process_detach;
#[cfg(windows)]
use crate::hooks::IN_DEDICATED_MATCH;
#[cfg(windows)]
use crate::patcher::apply_client_patches_if_target;

/// Resolved function pointers for the 2 real `System32\X3DAudio1_7.dll` exports.
static DH_VOICE_CLI_X3DAUDIO_TARGETS: [AtomicUsize; X3DAUDIO_EXPORT_COUNT] =
    [AtomicUsize::new(0), AtomicUsize::new(0)];

/// Cached base `HMODULE` address of this DLL recorded during `DLL_PROCESS_ATTACH` to prevent self-recursion.
#[cfg(windows)]
static SELF_MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);

/// One-time synchronization primitive guarding lazy loading of `System32\X3DAudio1_7.dll`.
#[cfg(windows)]
static mut REAL_X3DAUDIO_INIT_ONCE: INIT_ONCE = INIT_ONCE {
    Ptr: std::ptr::null_mut(),
};

/// Startup patch summary captured once during `DLL_PROCESS_ATTACH`.
#[cfg(windows)]
static LAST_PATCH_REPORT: OnceLock<PatchReport> = OnceLock::new();

/// Returns the startup patch report captured during `DLL_PROCESS_ATTACH`, if initialized.
#[cfg(windows)]
#[must_use]
pub fn last_patch_report() -> Option<PatchReport> {
    LAST_PATCH_REPORT.get().copied()
}

/// Non-Windows stub for `last_patch_report`.
#[cfg(not(windows))]
#[must_use]
pub fn last_patch_report() -> Option<PatchReport> {
    None
}

/// Safe fallback stub returned if `System32\X3DAudio1_7.dll` cannot be loaded.
extern "system" fn dh_voice_cli_missing_x3daudio_export() -> i32 {
    0
}

/// Lazily loads `System32\X3DAudio1_7.dll` outside `DllMain` and returns the resolved address
/// for export `index` (`0..2`). Always returns a valid executable function pointer and never
/// unwinds across FFI.
extern "C" fn dh_voice_cli_resolve_x3daudio_export(index: usize) -> usize {
    let fallback: usize = dh_voice_cli_missing_x3daudio_export as *const () as usize;
    let resolved_res: Result<usize, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(|| {
            #[cfg(windows)]
            {
                ensure_real_x3daudio_loaded();
            }

            let Some(slot): Option<&AtomicUsize> = DH_VOICE_CLI_X3DAUDIO_TARGETS.get(index) else {
                return fallback;
            };
            let resolved: usize = slot.load(Ordering::Acquire);
            if resolved == 0 {
                fallback
            } else {
                resolved
            }
        });
    resolved_res.unwrap_or(fallback)
}

/// DLL entry point invoked by the Windows loader.
///
/// Never calls `LoadLibraryW` (preventing Loader Lock deadlocks) and wraps both
/// `DLL_PROCESS_ATTACH` and `DLL_PROCESS_DETACH` in `std::panic::catch_unwind`.
#[cfg(windows)]
#[no_mangle]
extern "system" fn DllMain(instance: HMODULE, call_reason: u32, reserved: *mut c_void) -> BOOL {
    let _res: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        if call_reason == DLL_PROCESS_ATTACH {
            let module_addr: usize = instance.0 as usize;
            if module_addr != 0 {
                SELF_MODULE_HANDLE.store(module_addr, Ordering::Release);
                // SAFETY: `instance` is a non-null HMODULE supplied by the Windows loader.
                let _disabled: Result<(), windows::core::Error> =
                    unsafe { DisableThreadLibraryCalls(instance) };
            }

            let report: PatchReport = apply_client_patches_if_target();
            let _stored: Result<(), PatchReport> = LAST_PATCH_REPORT.set(report);
        } else if call_reason == DLL_PROCESS_DETACH {
            // When `reserved` is non-null the process is terminating under the Loader Lock:
            // never block on `JoinHandle::join()` (only signal stop events and drop flags).
            IN_DEDICATED_MATCH.store(false, Ordering::Release);
            let process_terminating: bool = !reserved.is_null();
            shutdown_for_process_detach(process_terminating);
        }
    });
    BOOL::from(true)
}

/// Ensures the real `System32\X3DAudio1_7.dll` exports have been resolved once outside `DllMain`.
#[cfg(windows)]
fn ensure_real_x3daudio_loaded() {
    // SAFETY: `InitOnceExecuteOnce` synchronizes one-time lazy loading of
    // `System32\X3DAudio1_7.dll` across threads outside `DllMain`.
    let _init_res: Result<(), windows::core::Error> = unsafe {
        InitOnceExecuteOnce(
            &raw mut REAL_X3DAUDIO_INIT_ONCE,
            Some(init_real_x3daudio_callback),
            None,
            None,
        )
    };
}

/// `InitOnceExecuteOnce` callback loading `System32\X3DAudio1_7.dll` and caching both exports.
#[cfg(windows)]
unsafe extern "system" fn init_real_x3daudio_callback(
    _init_once: *mut INIT_ONCE,
    _param: *mut c_void,
    _context: *mut *mut c_void,
) -> BOOL {
    let fallback: usize = dh_voice_cli_missing_x3daudio_export as *const () as usize;
    let init_res: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        let Some(system_dll_wide): Option<Vec<u16>> = build_system_x3daudio_path_wide() else {
            store_fallback_targets(fallback);
            return;
        };

        // SAFETY: `system_dll_wide` is NUL-terminated UTF-16LE pointing to
        // `<System32>\X3DAudio1_7.dll`. Called lazily outside `DllMain`.
        let Ok(real_module): Result<HMODULE, windows::core::Error> =
            (unsafe { LoadLibraryW(PCWSTR(system_dll_wide.as_ptr())) })
        else {
            store_fallback_targets(fallback);
            return;
        };

        let real_handle_addr: usize = real_module.0 as usize;
        let self_handle_addr: usize = SELF_MODULE_HANDLE.load(Ordering::Acquire);
        if real_handle_addr == 0 || (self_handle_addr != 0 && real_handle_addr == self_handle_addr)
        {
            store_fallback_targets(fallback);
            return;
        }

        for spec in &X3DAUDIO_EXPORTS {
            let name_ptr: PCSTR = PCSTR(spec.c_name.as_ptr().cast::<u8>());
            // SAFETY: `real_module` is a valid loaded HMODULE and `spec.c_name` is a static CStr.
            let by_name: Option<unsafe extern "system" fn() -> isize> =
                unsafe { GetProcAddress(real_module, name_ptr) };

            let resolved_fn: Option<unsafe extern "system" fn() -> isize> = by_name.or_else(|| {
                let ordinal_ptr: PCSTR = PCSTR(usize::from(spec.ordinal) as *const u8);
                // SAFETY: MAKEINTRESOURCEA fallback lookup by fixed ordinal `1..=2`.
                unsafe { GetProcAddress(real_module, ordinal_ptr) }
            });

            let addr: usize = resolved_fn
                .map_or(fallback, |func: unsafe extern "system" fn() -> isize| {
                    func as usize
                });
            if let Some(slot) = DH_VOICE_CLI_X3DAUDIO_TARGETS.get(spec.index) {
                slot.store(addr, Ordering::Release);
            }
        }
    });
    if init_res.is_err() {
        store_fallback_targets(fallback);
    }

    BOOL::from(true)
}

/// Populates all proxy export slots with the safe no-op fallback stub on load failure.
#[cfg(windows)]
fn store_fallback_targets(fallback: usize) {
    for slot in &DH_VOICE_CLI_X3DAUDIO_TARGETS {
        slot.store(fallback, Ordering::Release);
    }
}

/// Constructs the NUL-terminated UTF-16LE path to `<System32>\X3DAudio1_7.dll`.
#[cfg(windows)]
fn build_system_x3daudio_path_wide() -> Option<Vec<u16>> {
    let mut capacity: usize = WIN32_PATH_BUF_CAPACITY;
    while capacity <= WIN32_PATH_BUF_MAX {
        let mut buf: Vec<u16> = vec![0u16; capacity];
        // SAFETY: `buf` is a valid writable UTF-16 slice passed to `GetSystemDirectoryW`.
        let written: u32 = unsafe { GetSystemDirectoryW(Some(&mut buf)) };
        if written == 0 {
            return None;
        }
        let written_usize: usize = usize::try_from(written).ok()?;
        if written_usize < capacity {
            let mut result: Vec<u16> = buf[..written_usize].to_vec();
            if result.last().copied() != Some(u16::from(b'\\')) {
                result.push(u16::from(b'\\'));
            }
            result.extend(REAL_X3DAUDIO_DLL_NAME.encode_utf16());
            result.push(0u16);
            return Some(result);
        }
        capacity = written_usize.checked_add(1)?;
    }
    None
}

// Naked x86-64 tail-jump thunks for both `X3DAudio1_7.dll` exports loaded from `src/consts/assets/`.
#[cfg(all(windows, target_arch = "x86_64"))]
core::arch::global_asm!(
    include_str!("../consts/assets/x3daudio_proxy_thunks.s"),
    targets = sym DH_VOICE_CLI_X3DAUDIO_TARGETS,
    resolver = sym dh_voice_cli_resolve_x3daudio_export,
);
