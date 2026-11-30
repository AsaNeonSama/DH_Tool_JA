#[cfg(windows)]
use std::ffi::c_void;

#[cfg(windows)]
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
#[cfg(windows)]
use windows::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT,
    MEM_FREE, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS,
    PAGE_READWRITE,
};
#[cfg(windows)]
use windows::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;

#[cfg(windows)]
use crate::consts::patch::{DEFAULT_ALLOC_GRANULARITY, TRAMPOLINE_MAX_DISTANCE};
#[cfg(windows)]
use crate::patcher::asm::{align_down, align_up};
#[cfg(windows)]
use crate::structs::patch::PatchOutcome;

/// Allocates a private `PAGE_READWRITE` page within `rel32` reach of `module_base`.
#[cfg(windows)]
pub(crate) fn allocate_nearby_rw_page(
    module_base: usize,
    image_size: usize,
    size: usize,
) -> Option<usize> {
    let mut sys_info: SYSTEM_INFO = SYSTEM_INFO::default();
    // SAFETY: `GetSystemInfo` writes into the valid `sys_info` output buffer.
    unsafe {
        GetSystemInfo(&raw mut sys_info);
    }
    let granularity: usize = usize::try_from(sys_info.dwAllocationGranularity)
        .ok()
        .filter(|value: &usize| *value > 0)
        .unwrap_or(DEFAULT_ALLOC_GRANULARITY);
    let min_app_addr: usize = sys_info.lpMinimumApplicationAddress as usize;
    let max_app_addr: usize = sys_info.lpMaximumApplicationAddress as usize;

    let search_after_start: usize = align_up(module_base.checked_add(image_size)?, granularity)?;
    let search_after_limit: usize = module_base
        .saturating_add(TRAMPOLINE_MAX_DISTANCE)
        .min(max_app_addr);

    if let Some(addr) =
        search_free_slot_ascending(search_after_start, search_after_limit, granularity, size)
    {
        return Some(addr);
    }

    let search_before_floor: usize = module_base
        .saturating_sub(TRAMPOLINE_MAX_DISTANCE)
        .max(min_app_addr);
    let search_before_start: usize = align_down(module_base, granularity)?;
    search_free_slot_descending(search_before_start, search_before_floor, granularity, size)
}

/// Releases an unactivated `VirtualAlloc` trampoline page reservation.
#[cfg(windows)]
pub(crate) fn release_unused_page(page_addr: usize) {
    if page_addr != 0 {
        // SAFETY: Releasing a private `VirtualAlloc` reservation that was never activated.
        let _freed: Result<(), windows::core::Error> =
            unsafe { VirtualFree(page_addr as *mut c_void, 0, MEM_RELEASE) };
    }
}

/// Scans free virtual memory regions upward from `start` to `limit` and commits an `RW` page.
#[cfg(windows)]
fn search_free_slot_ascending(
    start: usize,
    limit: usize,
    granularity: usize,
    size: usize,
) -> Option<usize> {
    let mut cursor: usize = start;
    while cursor < limit {
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: Querying virtual address space layout with `VirtualQuery` is read-only.
        let queried: usize = unsafe {
            VirtualQuery(
                Some(cursor as *const c_void),
                &raw mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 {
            break;
        }
        let region_base: usize = mbi.BaseAddress as usize;
        let region_end: usize = region_base.saturating_add(mbi.RegionSize);
        if mbi.State == MEM_FREE {
            if let Some(candidate) = align_up(cursor.max(region_base), granularity) {
                let fits: bool = candidate
                    .checked_add(size)
                    .is_some_and(|end: usize| end <= region_end && end <= limit);
                if fits {
                    if let Some(allocated) = try_commit_rw(candidate, size) {
                        return Some(allocated);
                    }
                }
            }
        }
        if region_end <= cursor {
            break;
        }
        cursor = region_end;
    }
    None
}

/// Scans free virtual memory regions downward from `start` to `floor` and commits an `RW` page.
#[cfg(windows)]
fn search_free_slot_descending(
    start: usize,
    floor: usize,
    granularity: usize,
    size: usize,
) -> Option<usize> {
    let mut cursor: usize = start;
    while cursor > floor {
        let Some(probe): Option<usize> = cursor.checked_sub(granularity) else {
            break;
        };
        if probe < floor {
            break;
        }
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: Querying virtual address space layout with `VirtualQuery` is read-only.
        let queried: usize = unsafe {
            VirtualQuery(
                Some(probe as *const c_void),
                &raw mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 {
            break;
        }
        let region_base: usize = mbi.BaseAddress as usize;
        let region_end: usize = region_base.saturating_add(mbi.RegionSize);
        if mbi.State == MEM_FREE {
            if let Some(candidate) = align_down(probe, granularity) {
                let fits: bool = candidate >= region_base
                    && candidate
                        .checked_add(size)
                        .is_some_and(|end: usize| end <= region_end);
                if fits {
                    if let Some(allocated) = try_commit_rw(candidate, size) {
                        return Some(allocated);
                    }
                }
            }
        }
        if region_base >= cursor {
            break;
        }
        cursor = region_base;
    }
    None
}

/// Attempts to reserve and commit a `PAGE_READWRITE` region of `size` bytes at `address`.
#[cfg(windows)]
fn try_commit_rw(address: usize, size: usize) -> Option<usize> {
    // SAFETY: Requesting a fresh private `PAGE_READWRITE` page at a free virtual address.
    let ptr: *mut c_void = unsafe {
        VirtualAlloc(
            Some(address as *const c_void),
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if ptr.is_null() {
        None
    } else {
        Some(ptr as usize)
    }
}

/// Temporarily unprotects `target_addr`, writes `replacement`, restores protection, and flushes I-cache.
#[cfg(windows)]
pub(crate) fn write_protected_code(target_addr: usize, replacement: &[u8]) -> PatchOutcome {
    if target_addr == 0 || replacement.is_empty() {
        return PatchOutcome::OutOfBounds;
    }
    let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Temporarily marks a verified code address writable, writes exact bytes, restores
    // original protection immediately, and flushes the instruction cache.
    let protect_ok: Result<(), windows::core::Error> = unsafe {
        VirtualProtect(
            target_addr as *const c_void,
            replacement.len(),
            PAGE_EXECUTE_READWRITE,
            &raw mut old_protect,
        )
    };
    if protect_ok.is_err() {
        return PatchOutcome::MemoryError;
    }

    // SAFETY: `target_addr` is writable for `replacement.len()` bytes inside the mapped image.
    unsafe {
        std::ptr::copy_nonoverlapping(
            replacement.as_ptr(),
            target_addr as *mut u8,
            replacement.len(),
        );
    }

    let mut ignored_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Restores the original protection (`PAGE_EXECUTE_READ`) so zero persistent `RWX` remains.
    let _restore_ok: Result<(), windows::core::Error> = unsafe {
        VirtualProtect(
            target_addr as *const c_void,
            replacement.len(),
            old_protect,
            &raw mut ignored_protect,
        )
    };

    // SAFETY: Ensures CPU instruction prefetch buffers observe the patched machine code.
    let _flush_ok: Result<(), windows::core::Error> = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(target_addr as *const c_void),
            replacement.len(),
        )
    };

    PatchOutcome::Applied
}
