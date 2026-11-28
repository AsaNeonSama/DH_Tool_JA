use std::panic::catch_unwind;
#[cfg(windows)]
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::consts::proxy::{DSOUND_EXPORT_COUNT, E_FAIL_HRESULT, WIN32_PATH_BUF_MAX};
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
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
#[cfg(windows)]
use windows::Win32::System::Threading::{InitOnceExecuteOnce, INIT_ONCE};

#[cfg(windows)]
use crate::consts::proxy::{DSOUND_EXPORTS, REAL_DSOUND_DLL_NAME, WIN32_PATH_BUF_CAPACITY};
#[cfg(windows)]
use crate::patcher::apply_client_patches_if_target;

/// Resolved function pointers for the 12 real `System32\dsound.dll` exports.
///
/// Populated lazily outside `DllMain` via `InitOnceExecuteOnce` on first export call.
static DH_DSOUND_TARGETS: [AtomicUsize; DSOUND_EXPORT_COUNT] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];

/// Cached base `HMODULE` address of this DLL recorded during `DLL_PROCESS_ATTACH` to prevent self-recursion.
#[cfg(windows)]
static SELF_MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);

/// Win32 one-time initialization state synchronizing lazy loading of `System32\dsound.dll`.
#[cfg(windows)]
static mut REAL_DSOUND_INIT_ONCE: INIT_ONCE = INIT_ONCE {
    Ptr: std::ptr::null_mut(),
};

/// Startup `PatchReport` captured once during `DLL_PROCESS_ATTACH`.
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

/// Pure helper selecting a non-zero export address from `slots[index]`, falling back to
/// `fallback` if `index` is out of bounds or the slot has not been resolved (`0`).
#[must_use]
pub fn select_export_target(slots: &[AtomicUsize], index: usize, fallback: usize) -> usize {
    let Some(slot): Option<&AtomicUsize> = slots.get(index) else {
        return fallback;
    };
    let resolved: usize = slot.load(Ordering::Acquire);
    if resolved == 0 {
        fallback
    } else {
        resolved
    }
}

/// Builds a NUL-terminated UTF-16LE path `<sys_dir>\<dll_name>\0` with strict validation against
/// empty components, embedded NULs, path traversal in `dll_name`, and buffer overflow beyond
/// `WIN32_PATH_BUF_MAX`.
#[must_use]
pub fn format_system_dll_path_wide(sys_dir_utf16: &[u16], dll_name: &str) -> Option<Vec<u16>> {
    if sys_dir_utf16.is_empty()
        || dll_name.is_empty()
        || sys_dir_utf16.contains(&0u16)
        || dll_name.contains('\0')
        || dll_name.contains('\\')
        || dll_name.contains('/')
        || dll_name.contains("..")
    {
        return None;
    }

    let needs_sep: bool = sys_dir_utf16.last().copied() != Some(u16::from(b'\\'));
    let dll_utf16_len: usize = dll_name.encode_utf16().count();
    let total_len: usize = sys_dir_utf16
        .len()
        .checked_add(usize::from(needs_sep))?
        .checked_add(dll_utf16_len)?
        .checked_add(1)?;
    if total_len > WIN32_PATH_BUF_MAX {
        return None;
    }

    let mut result: Vec<u16> = Vec::with_capacity(total_len);
    result.extend_from_slice(sys_dir_utf16);
    if needs_sep {
        result.push(u16::from(b'\\'));
    }
    result.extend(dll_name.encode_utf16());
    result.push(0u16);
    Some(result)
}

/// DLL entry point invoked by the Windows loader.
///
/// Never calls `LoadLibraryW` (preventing Loader Lock deadlocks) and never unwinds across FFI;
/// disables thread notifications and applies verified in-memory patches when attached to
/// `DreadHunger-Win64-Shipping.exe`.
#[cfg(windows)]
#[no_mangle]
pub extern "system" fn DllMain(
    instance: HMODULE,
    call_reason: u32,
    _reserved: *mut c_void,
) -> BOOL {
    let _guarded: Result<(), Box<dyn std::any::Any + Send>> =
        catch_unwind(AssertUnwindSafe(|| {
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
            }
        }));
    BOOL::from(true)
}

/// Safe fallback stub returned if `System32\dsound.dll` or an individual export is unavailable.
extern "system" fn dh_missing_dsound_export() -> i32 {
    E_FAIL_HRESULT
}

/// Lazily loads `System32\dsound.dll` outside `DllMain` and returns the resolved address
/// for export `index` (`0..12`). Always returns a valid executable function pointer and never
/// unwinds across FFI.
extern "C" fn dh_resolve_dsound_export(index: usize) -> usize {
    let fallback: usize = dh_missing_dsound_export as *const () as usize;
    catch_unwind(|| {
        #[cfg(windows)]
        {
            ensure_real_dsound_loaded();
        }
        select_export_target(&DH_DSOUND_TARGETS, index, fallback)
    })
    .unwrap_or(fallback)
}

/// Triggers one-time thread-safe lazy resolution of `System32\dsound.dll` exports.
#[cfg(windows)]
fn ensure_real_dsound_loaded() {
    // SAFETY: `InitOnceExecuteOnce` synchronizes one-time lazy loading of `System32\dsound.dll`
    // across threads outside `DllMain`, using `REAL_DSOUND_INIT_ONCE` exclusively through this API.
    let _init_res: Result<(), windows::core::Error> = unsafe {
        InitOnceExecuteOnce(
            &raw mut REAL_DSOUND_INIT_ONCE,
            Some(init_real_dsound_callback),
            None,
            None,
        )
    };
}

/// `InitOnceExecuteOnce` callback that resolves real `dsound.dll` exports without unwinding across FFI.
#[cfg(windows)]
unsafe extern "system" fn init_real_dsound_callback(
    _init_once: *mut INIT_ONCE,
    _param: *mut c_void,
    _context: *mut *mut c_void,
) -> BOOL {
    let fallback: usize = dh_missing_dsound_export as *const () as usize;
    let init_res: Result<(), Box<dyn std::any::Any + Send>> = catch_unwind(|| {
        populate_real_dsound_targets(fallback);
    });
    if init_res.is_err() {
        store_fallback_targets(fallback);
    }
    BOOL::from(true)
}

/// Loads `System32\dsound.dll` (with self-load guard) and populates all 12 export target slots.
#[cfg(windows)]
fn populate_real_dsound_targets(fallback: usize) {
    let Some(system_dll_wide): Option<Vec<u16>> = build_system_dsound_path_wide() else {
        store_fallback_targets(fallback);
        return;
    };

    // SAFETY: `system_dll_wide` is NUL-terminated UTF-16LE pointing to `<System32>\dsound.dll`.
    // Called lazily outside `DllMain` via `InitOnceExecuteOnce`.
    let Ok(real_module): Result<HMODULE, windows::core::Error> =
        (unsafe { LoadLibraryW(PCWSTR(system_dll_wide.as_ptr())) })
    else {
        store_fallback_targets(fallback);
        return;
    };

    let real_handle_addr: usize = real_module.0 as usize;
    let self_handle_addr: usize = SELF_MODULE_HANDLE.load(Ordering::Acquire);
    if real_handle_addr == 0 || (self_handle_addr != 0 && real_handle_addr == self_handle_addr) {
        store_fallback_targets(fallback);
        return;
    }

    for spec in &DSOUND_EXPORTS {
        let ordinal_ptr: PCSTR = PCSTR(usize::from(spec.ordinal) as *const u8);
        // SAFETY: `real_module` is a valid loaded HMODULE and `ordinal_ptr` uses MAKEINTRESOURCEA
        // convention (`HIWORD == 0`) for fixed `dsound.dll` ordinals `1..=12`.
        let by_ordinal: Option<unsafe extern "system" fn() -> isize> =
            unsafe { GetProcAddress(real_module, ordinal_ptr) };

        let resolved_fn: Option<unsafe extern "system" fn() -> isize> = by_ordinal.or_else(|| {
            let name_ptr: PCSTR = PCSTR(spec.c_name.as_ptr().cast::<u8>());
            // SAFETY: `spec.c_name` is a static NUL-terminated ASCII CStr.
            unsafe { GetProcAddress(real_module, name_ptr) }
        });

        let addr: usize = resolved_fn
            .map_or(fallback, |func: unsafe extern "system" fn() -> isize| {
                func as usize
            });
        if let Some(slot) = DH_DSOUND_TARGETS.get(spec.index) {
            slot.store(addr, Ordering::Release);
        }
    }
}

/// Fills every export slot with the safe `E_FAIL` fallback stub address.
#[cfg(windows)]
fn store_fallback_targets(fallback: usize) {
    for slot in &DH_DSOUND_TARGETS {
        slot.store(fallback, Ordering::Release);
    }
}

/// Queries `GetSystemDirectoryW` and formats `<System32>\dsound.dll` as UTF-16LE.
#[cfg(windows)]
fn build_system_dsound_path_wide() -> Option<Vec<u16>> {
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
            return format_system_dll_path_wide(&buf[..written_usize], REAL_DSOUND_DLL_NAME);
        }
        capacity = written_usize.checked_add(1)?;
    }
    None
}

#[cfg(all(windows, target_arch = "x86_64"))]
core::arch::global_asm!(
    include_str!("../consts/assets/dsound_proxy_thunks.s"),
    targets = sym DH_DSOUND_TARGETS,
    resolver = sym dh_resolve_dsound_export,
    missing = sym dh_missing_dsound_export,
);
