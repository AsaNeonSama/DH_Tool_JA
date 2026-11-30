//! Windows `DllMain` entry point with panic containment.

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::panic::{catch_unwind, AssertUnwindSafe};

#[cfg(windows)]
use windows::core::BOOL;
#[cfg(windows)]
use windows::Win32::Foundation::{HINSTANCE, HMODULE};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;
#[cfg(windows)]
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

#[cfg(windows)]
use crate::hooks::install_server_hooks_if_target;
#[cfg(windows)]
use crate::structs::patch::HookInstallReport;

/// Windows DLL entry point installing server voice detours on process attach.
#[cfg(windows)]
#[no_mangle]
pub extern "system" fn DllMain(module: HINSTANCE, reason: u32, reserved: *mut c_void) -> BOOL {
    handle_dll_main(module, reason, reserved)
}

/// Handles `DllMain` safely without ever unwinding across the Windows loader FFI boundary.
#[cfg(windows)]
pub fn handle_dll_main(module: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    let result: std::thread::Result<BOOL> = catch_unwind(AssertUnwindSafe(|| {
        if reason == DLL_PROCESS_ATTACH {
            if !module.0.is_null() {
                // SAFETY: Disables unneeded `DLL_THREAD_ATTACH`/`DLL_THREAD_DETACH` notifications for
                // our own non-null module handle supplied by the Windows loader.
                let _disabled: Result<(), windows::core::Error> =
                    unsafe { DisableThreadLibraryCalls(HMODULE(module.0)) };
            }
            let _report: HookInstallReport = install_server_hooks_if_target();
        }
        BOOL(1)
    }));
    result.unwrap_or(BOOL(1))
}
