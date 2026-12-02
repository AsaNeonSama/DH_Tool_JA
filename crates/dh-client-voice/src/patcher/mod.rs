pub mod asm;
pub mod install;
pub mod memory;

use crate::consts::patch::{
    PE_DOS_MAGIC, PE_LFANEW_OFFSET, PE_MIN_DOS_BYTES, PE_MIN_NT_BYTES, PE_NT_SIGNATURE,
    PE_OPTIONAL_HEADER_OFFSET, PE_OPT_MAGIC_PE32_PLUS, PE_SIZE_OF_IMAGE_OFFSET,
    TARGET_PROCESS_NAME,
};
use crate::structs::patch::PatchReport;

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};

#[cfg(windows)]
use crate::consts::patch::{TOTAL_PATCH_COUNT, TRAMPOLINE_ALLOC_SIZE};
#[cfg(windows)]
use crate::consts::proxy::{WIN32_PATH_BUF_CAPACITY, WIN32_PATH_BUF_MAX};
#[cfg(windows)]
use crate::hooks::ptr_guard::is_plausible_user_addr;
#[cfg(windows)]
use crate::hooks::set_module_image;
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use install::install_all_client_trampolines;

pub use asm::{
    align_down, align_up, encode_abs_jmp_stub, encode_eos_recv_guard_stub, encode_jmp_rel32,
    encode_original_trampoline,
};

/// Checks whether a full executable path or filename matches `DreadHunger-Win64-Shipping.exe`
/// case-insensitively.
#[must_use]
pub fn is_target_process_path(path: &str) -> bool {
    let trimmed: &str = path.trim_end_matches('\0');
    let basename: &str = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    basename.eq_ignore_ascii_case(TARGET_PROCESS_NAME)
}

/// Parses `SizeOfImage` from an in-memory PE32+ image header slice.
#[must_use]
pub fn parse_pe_size_of_image(header_bytes: &[u8]) -> Option<usize> {
    if header_bytes.len() < PE_MIN_DOS_BYTES {
        return None;
    }
    let dos_magic: u16 = u16::from_le_bytes([header_bytes[0], header_bytes[1]]);
    if dos_magic != PE_DOS_MAGIC {
        return None;
    }

    let lfanew_end: usize = PE_LFANEW_OFFSET.checked_add(4)?;
    let lfanew_slice: &[u8] = header_bytes.get(PE_LFANEW_OFFSET..lfanew_end)?;
    let lfanew: usize = usize::try_from(u32::from_le_bytes([
        lfanew_slice[0],
        lfanew_slice[1],
        lfanew_slice[2],
        lfanew_slice[3],
    ]))
    .ok()?;
    let nt_end: usize = lfanew.checked_add(PE_MIN_NT_BYTES)?;
    if header_bytes.len() < nt_end {
        return None;
    }

    let nt_sig_end: usize = lfanew.checked_add(4)?;
    let nt_slice: &[u8] = header_bytes.get(lfanew..nt_sig_end)?;
    let nt_sig: u32 = u32::from_le_bytes([nt_slice[0], nt_slice[1], nt_slice[2], nt_slice[3]]);
    if nt_sig != PE_NT_SIGNATURE {
        return None;
    }

    let opt_base: usize = lfanew.checked_add(PE_OPTIONAL_HEADER_OFFSET)?;
    let opt_magic_end: usize = opt_base.checked_add(2)?;
    let opt_slice: &[u8] = header_bytes.get(opt_base..opt_magic_end)?;
    let opt_magic: u16 = u16::from_le_bytes([opt_slice[0], opt_slice[1]]);
    if opt_magic != PE_OPT_MAGIC_PE32_PLUS {
        return None;
    }

    let size_off: usize = opt_base.checked_add(PE_SIZE_OF_IMAGE_OFFSET)?;
    let size_end: usize = size_off.checked_add(4)?;
    let size_slice: &[u8] = header_bytes.get(size_off..size_end)?;
    let size_of_image: u32 =
        u32::from_le_bytes([size_slice[0], size_slice[1], size_slice[2], size_slice[3]]);
    usize::try_from(size_of_image).ok()
}

/// Applies all 10 Plan A pure-Rust client voice detours if and only if running inside
/// `DreadHunger-Win64-Shipping.exe`.
#[cfg(windows)]
#[must_use]
pub fn apply_client_patches_if_target() -> PatchReport {
    let Some(exe_path): Option<String> = current_process_exe_path() else {
        return PatchReport {
            target_matched: false,
            applied: 0,
            already_applied: 0,
            skipped: 0,
        };
    };

    if !is_target_process_path(&exe_path) {
        return PatchReport {
            target_matched: false,
            applied: 0,
            already_applied: 0,
            skipped: 0,
        };
    }

    // SAFETY: Passing null queries the current process image handle without taking loader locks.
    let Ok(module_handle): Result<HMODULE, windows::core::Error> =
        (unsafe { GetModuleHandleW(PCWSTR::null()) })
    else {
        return PatchReport {
            target_matched: true,
            applied: 0,
            already_applied: 0,
            skipped: TOTAL_PATCH_COUNT,
        };
    };

    let module_base: usize = module_handle.0 as usize;
    let Some(image_size): Option<usize> = read_live_image_size(module_base) else {
        return PatchReport {
            target_matched: true,
            applied: 0,
            already_applied: 0,
            skipped: TOTAL_PATCH_COUNT,
        };
    };

    set_module_image(module_base, image_size);

    let mut report: PatchReport = PatchReport {
        target_matched: true,
        applied: 0,
        already_applied: 0,
        skipped: 0,
    };

    install_all_client_trampolines(module_base, image_size, &mut report);

    log_line(&format!(
        "Plan A voice startup summary: applied={}, already_applied={}, skipped={}, image_base=0x{module_base:X}, image_size=0x{image_size:X}",
        report.applied, report.already_applied, report.skipped
    ));

    report
}

/// Non-Windows stub returning an empty report.
#[cfg(not(windows))]
#[must_use]
pub fn apply_client_patches_if_target() -> PatchReport {
    PatchReport {
        target_matched: false,
        applied: 0,
        already_applied: 0,
        skipped: 0,
    }
}

/// Queries the full executable path of the current process via `GetModuleFileNameW`.
#[cfg(windows)]
fn current_process_exe_path() -> Option<String> {
    let mut capacity: usize = WIN32_PATH_BUF_CAPACITY;
    while capacity <= WIN32_PATH_BUF_MAX {
        let mut buf: Vec<u16> = vec![0u16; capacity];
        // SAFETY: `buf` is a writable UTF-16 buffer of length `capacity`.
        let written: u32 = unsafe { GetModuleFileNameW(None, &mut buf) };
        if written == 0 {
            return None;
        }
        let written_usize: usize = usize::try_from(written).ok()?;
        if written_usize < capacity {
            return Some(String::from_utf16_lossy(&buf[..written_usize]));
        }
        capacity = capacity.checked_mul(2)?;
    }
    None
}

/// Reads `SizeOfImage` from the mapped PE32+ headers at `module_base`.
#[cfg(windows)]
fn read_live_image_size(module_base: usize) -> Option<usize> {
    if !is_plausible_user_addr(module_base, 0x1000) {
        return None;
    }
    // SAFETY: The first `0x1000` bytes of the main executable image are always mapped readable.
    let header_slice: &[u8] =
        unsafe { std::slice::from_raw_parts(module_base as *const u8, TRAMPOLINE_ALLOC_SIZE) };
    parse_pe_size_of_image(header_slice)
}
