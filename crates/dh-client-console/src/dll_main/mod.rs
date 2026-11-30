#[cfg(windows)]
use std::ffi::c_void;

#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;

#[cfg(windows)]
use crate::console::install_client_console_if_target;
#[cfg(windows)]
use crate::consts::win32::DLL_PROCESS_ATTACH;
#[cfg(windows)]
use crate::structs::patch::PatchReport;

/// Windows DLL entry point for `client_console.dll`.
#[cfg(windows)]
#[no_mangle]
pub extern "system" fn DllMain(
    hinst_dll: *mut c_void,
    fdw_reason: u32,
    _lpv_reserved: *mut c_void,
) -> i32 {
    if fdw_reason == DLL_PROCESS_ATTACH {
        if !hinst_dll.is_null() {
            // SAFETY: `hinst_dll` is the valid module handle passed by the Windows loader.
            let _disabled: Result<(), windows::core::Error> =
                unsafe { DisableThreadLibraryCalls(HMODULE(hinst_dll)) };
        }
        let _guarded: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
            let _report: PatchReport = install_client_console_if_target();
        });
    }
    1
}
