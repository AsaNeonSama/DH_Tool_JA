//! Windows virtual-memory helpers for nearby `RX` trampoline allocation and protected code writes.

use std::ffi::c_void;

use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT,
    MEM_FREE, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_PROTECTION_FLAGS, PAGE_READWRITE,
};
use windows::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows::Win32::System::Threading::GetCurrentProcess;

use crate::consts::patch::{
    DEFAULT_ALLOC_GRANULARITY, TRAMPOLINE_ALLOC_SIZE, TRAMPOLINE_MAX_DISTANCE, X64_INT3_BYTE,
};
use crate::patcher::asm::{align_down, align_up, is_plausible_user_ptr, parse_pe_size_of_image};
use crate::structs::patch::DetourError;

/// Reads `SizeOfImage` from a live PE module base in the current process.
#[must_use]
pub fn read_live_image_size(module_base: usize) -> Option<usize> {
    if !is_plausible_user_ptr(module_base, TRAMPOLINE_ALLOC_SIZE, TRAMPOLINE_ALLOC_SIZE) {
        return None;
    }
    // SAFETY: `module_base` is page-aligned within canonical user space and points to the mapped
    // main executable image whose first `0x1000` bytes are always readable.
    let header_slice: &[u8] =
        unsafe { std::slice::from_raw_parts(module_base as *const u8, TRAMPOLINE_ALLOC_SIZE) };
    parse_pe_size_of_image(header_slice)
}

/// Allocates a private `PAGE_READWRITE` page within `+/- TRAMPOLINE_MAX_DISTANCE` of `module_base`.
#[must_use]
pub fn allocate_nearby_rw_page(module_base: usize, image_size: usize) -> Option<usize> {
    let mut sys_info: SYSTEM_INFO = SYSTEM_INFO::default();
    // SAFETY: `GetSystemInfo` writes into our mutable `SYSTEM_INFO` struct.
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

    if let Some(addr) = search_free_slot_ascending(
        search_after_start,
        search_after_limit,
        granularity,
        TRAMPOLINE_ALLOC_SIZE,
    ) {
        return Some(addr);
    }

    let search_before_floor: usize = module_base
        .saturating_sub(TRAMPOLINE_MAX_DISTANCE)
        .max(min_app_addr);
    let search_before_start: usize = align_down(module_base, granularity)?;
    search_free_slot_descending(
        search_before_start,
        search_before_floor,
        granularity,
        TRAMPOLINE_ALLOC_SIZE,
    )
}

/// Releases an uncommitted/unused nearby trampoline page on setup failure.
pub fn free_trampoline_page(page_addr: usize) {
    if is_plausible_user_ptr(page_addr, TRAMPOLINE_ALLOC_SIZE, TRAMPOLINE_ALLOC_SIZE) {
        // SAFETY: Releases a private page allocated exclusively by `allocate_nearby_rw_page`.
        let _freed: Result<(), windows::core::Error> =
            unsafe { VirtualFree(page_addr as *mut c_void, 0, MEM_RELEASE) };
    }
}

/// Seals a freshly populated `RW` trampoline page as `PAGE_EXECUTE_READ` (zero persistent `RWX`)
/// and flushes the CPU instruction cache. Caller retains ownership of `page_addr` and is
/// responsible for calling [`free_trampoline_page`] on error (preventing double `VirtualFree`).
pub fn seal_trampoline_page_rx(page_addr: usize, payload: &[u8]) -> Result<(), DetourError> {
    if !is_plausible_user_ptr(page_addr, TRAMPOLINE_ALLOC_SIZE, TRAMPOLINE_ALLOC_SIZE)
        || payload.len() > TRAMPOLINE_ALLOC_SIZE
    {
        return Err(DetourError::MemoryError);
    }

    // SAFETY: `page_addr` is a freshly committed `PAGE_READWRITE` page of `TRAMPOLINE_ALLOC_SIZE`
    // bytes owned exclusively by this crate.
    unsafe {
        let page_slice: &mut [u8] =
            std::slice::from_raw_parts_mut(page_addr as *mut u8, TRAMPOLINE_ALLOC_SIZE);
        page_slice.fill(X64_INT3_BYTE);
        if let Some(dst) = page_slice.get_mut(..payload.len()) {
            dst.copy_from_slice(payload);
        }
    }

    let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Transitions the private trampoline page from `RW` to `RX` (no persistent `RWX`).
    let protect_res: Result<(), windows::core::Error> = unsafe {
        VirtualProtect(
            page_addr as *const c_void,
            TRAMPOLINE_ALLOC_SIZE,
            PAGE_EXECUTE_READ,
            &raw mut old_protect,
        )
    };
    if protect_res.is_err() {
        return Err(DetourError::MemoryError);
    }

    // SAFETY: Flushes CPU instruction caches for our newly executable trampoline page.
    let _flushed: Result<(), windows::core::Error> = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(page_addr as *const c_void),
            TRAMPOLINE_ALLOC_SIZE,
        )
    };
    Ok(())
}

/// Temporarily switches target code protection to `PAGE_EXECUTE_READWRITE`, writes `replacement`,
/// immediately restores the original page protection, and flushes the instruction cache.
pub fn write_protected_code(target_addr: usize, replacement: &[u8]) -> Result<(), DetourError> {
    if replacement.is_empty() || !is_plausible_user_ptr(target_addr, 1, replacement.len()) {
        return Err(DetourError::OutOfBounds);
    }

    let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: `target_addr..target_addr + replacement.len()` was bounds-checked and signature-
    // verified against the target process image prior to calling this helper.
    let protect_res: Result<(), windows::core::Error> = unsafe {
        VirtualProtect(
            target_addr as *const c_void,
            replacement.len(),
            PAGE_EXECUTE_READWRITE,
            &raw mut old_protect,
        )
    };
    if protect_res.is_err() {
        return Err(DetourError::MemoryError);
    }

    // SAFETY: The target range is temporarily writable for `replacement.len()` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(
            replacement.as_ptr(),
            target_addr as *mut u8,
            replacement.len(),
        );
    }

    let mut ignored_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Immediately restores the original page protection (`RX`) so no persistent `RWX` remains.
    let restore_res: Result<(), windows::core::Error> = unsafe {
        VirtualProtect(
            target_addr as *const c_void,
            replacement.len(),
            old_protect,
            &raw mut ignored_protect,
        )
    };

    // SAFETY: Ensures CPU instruction prefetch observes the newly written branch instruction.
    let _flushed: Result<(), windows::core::Error> = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(target_addr as *const c_void),
            replacement.len(),
        )
    };

    if restore_res.is_err() {
        return Err(DetourError::MemoryError);
    }
    Ok(())
}

/// Scans upward from `start` up to `limit` for a free region and commits an `RW` page.
fn search_free_slot_ascending(
    start: usize,
    limit: usize,
    granularity: usize,
    size: usize,
) -> Option<usize> {
    let mut cursor: usize = start;
    while cursor < limit {
        let mut mbi: MEMORY_BASIC_INFORMATION = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: `VirtualQuery` is read-only and populates `mbi`.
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

/// Scans downward from `start` down to `floor` for a free region and commits an `RW` page.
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
        // SAFETY: `VirtualQuery` is read-only and populates `mbi`.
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

/// Attempts to reserve and commit a private `PAGE_READWRITE` page at `address`.
fn try_commit_rw(address: usize, size: usize) -> Option<usize> {
    // SAFETY: Requests a fresh private `PAGE_READWRITE` page at a free virtual address.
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
