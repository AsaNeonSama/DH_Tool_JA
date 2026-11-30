//! Checked remote process memory I/O, page protection, icache flush, and stub progress decoding.

use std::ffi::c_void;

use windows::core::{s, w};
use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::System::Diagnostics::Debug::{
    FlushInstructionCache, ReadProcessMemory, WriteProcessMemory,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, VirtualProtectEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_PROTECTION_FLAGS, PAGE_READWRITE,
};

use crate::consts::oep_inject::{
    MAX_INJECT_DLLS, MULTI_STUB_HEADER_SIZE, OFFSET_MULTI_COMPLETED_COUNT,
    OFFSET_MULTI_LOADED_HANDLES, OFFSET_MULTI_STUB_FINISHED,
};
use crate::error::{InjectorError, Result};
use crate::structs::oep_inject::{RemoteAllocation, StubProgress};

impl RemoteAllocation {
    /// Allocates committed `PAGE_READWRITE` pages in the remote process under an RAII guard.
    pub(crate) fn alloc_rw_pages(handle: HANDLE, size: usize) -> Result<Self> {
        if size == 0 {
            return Err(InjectorError::Inject(
                "VirtualAllocEx size must be non-zero".to_string(),
            ));
        }
        // SAFETY: `handle` is a valid remote process handle; `VirtualAllocEx` allocates fresh committed RW pages in the target address space.
        let ptr: *mut c_void =
            unsafe { VirtualAllocEx(handle, None, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
        if ptr.is_null() {
            return Err(InjectorError::Inject(format!(
                "VirtualAllocEx(PAGE_READWRITE, {size}) failed: {}",
                windows::core::Error::from_thread()
            )));
        }
        Ok(Self {
            handle,
            addr: ptr as usize as u64,
        })
    }

    /// Returns the base address of the remote allocation.
    pub(crate) fn addr(&self) -> u64 {
        self.addr
    }

    /// Disarms automatic `VirtualFreeEx` and returns the committed remote base address.
    pub(crate) fn into_raw(mut self) -> u64 {
        let addr: u64 = self.addr;
        self.addr = 0;
        addr
    }
}

impl Drop for RemoteAllocation {
    /// Releases uncommitted remote pages via `VirtualFreeEx(MEM_RELEASE)` on error rollback.
    fn drop(&mut self) {
        if self.addr != 0 && !self.handle.is_invalid() {
            // SAFETY: `self.addr` is the base address of a remote allocation previously returned by `VirtualAllocEx`.
            unsafe {
                let _ = VirtualFreeEx(self.handle, self.addr as *mut c_void, 0, MEM_RELEASE);
            }
            self.addr = 0;
        }
    }
}

/// Resolves the shared x64 addresses of `kernel32!LoadLibraryW` and `kernel32!VirtualProtect`.
pub fn resolve_kernel32_apis() -> Result<(u64, u64)> {
    // SAFETY: `kernel32.dll` is loaded in every Win32 process; `w!("kernel32.dll")` is a static NUL-terminated wide string.
    let kernel32: HMODULE =
        unsafe { GetModuleHandleW(w!("kernel32.dll")) }.map_err(|e: windows::core::Error| {
            InjectorError::Inject(format!("GetModuleHandleW(kernel32.dll) failed: {e}"))
        })?;

    // SAFETY: `kernel32` is a valid module handle and `s!("LoadLibraryW")` is a static NUL-terminated ASCII string.
    let load_library_w: unsafe extern "system" fn() -> isize =
        unsafe { GetProcAddress(kernel32, s!("LoadLibraryW")) }.ok_or_else(|| {
            InjectorError::Inject("GetProcAddress(LoadLibraryW) returned NULL".to_string())
        })?;
    // SAFETY: `kernel32` is a valid module handle and `s!("VirtualProtect")` is a static NUL-terminated ASCII string.
    let virtual_protect: unsafe extern "system" fn() -> isize =
        unsafe { GetProcAddress(kernel32, s!("VirtualProtect")) }.ok_or_else(|| {
            InjectorError::Inject("GetProcAddress(VirtualProtect) returned NULL".to_string())
        })?;

    Ok((
        load_library_w as usize as u64,
        virtual_protect as usize as u64,
    ))
}

/// Reads exactly `buf.len()` bytes from remote address `addr`, verifying exact byte count.
pub(crate) fn read_remote_exact(handle: HANDLE, addr: u64, buf: &mut [u8]) -> Result<()> {
    if buf.is_empty() {
        return Ok(());
    }
    if addr == 0 {
        return Err(InjectorError::Inject(
            "ReadProcessMemory target address must not be null".to_string(),
        ));
    }
    let mut bytes_read: usize = 0;
    // SAFETY: `handle` is a valid process handle and `buf` provides `buf.len()` writable bytes.
    unsafe {
        ReadProcessMemory(
            handle,
            addr as *const c_void,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len(),
            Some(&raw mut bytes_read),
        )
    }
    .map_err(|e: windows::core::Error| {
        InjectorError::Inject(format!(
            "ReadProcessMemory({addr:#x}, {}) failed: {e}",
            buf.len()
        ))
    })?;

    if bytes_read != buf.len() {
        return Err(InjectorError::Inject(format!(
            "short ReadProcessMemory at {addr:#x}: expected {} bytes, got {bytes_read}",
            buf.len()
        )));
    }
    Ok(())
}

/// Writes exactly `data.len()` bytes to remote address `addr`, verifying exact byte count.
pub(crate) fn write_remote_exact(handle: HANDLE, addr: u64, data: &[u8]) -> Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    if addr == 0 {
        return Err(InjectorError::Inject(
            "WriteProcessMemory target address must not be null".to_string(),
        ));
    }
    let mut bytes_written: usize = 0;
    // SAFETY: `handle` is a valid process handle and `data` provides `data.len()` readable bytes.
    unsafe {
        WriteProcessMemory(
            handle,
            addr as *const c_void,
            data.as_ptr().cast::<c_void>(),
            data.len(),
            Some(&raw mut bytes_written),
        )
    }
    .map_err(|e: windows::core::Error| {
        InjectorError::Inject(format!(
            "WriteProcessMemory({addr:#x}, {}) failed: {e}",
            data.len()
        ))
    })?;

    if bytes_written != data.len() {
        return Err(InjectorError::Inject(format!(
            "short WriteProcessMemory at {addr:#x}: expected {} bytes, got {bytes_written}",
            data.len()
        )));
    }
    Ok(())
}

/// Changes remote virtual memory protection flags on `[addr, addr + size)` and returns previous flags.
pub(crate) fn protect_remote(
    handle: HANDLE,
    addr: u64,
    size: usize,
    new_protect: PAGE_PROTECTION_FLAGS,
) -> Result<PAGE_PROTECTION_FLAGS> {
    if addr == 0 || size == 0 {
        return Err(InjectorError::Inject(
            "VirtualProtectEx requires non-null address and non-zero size".to_string(),
        ));
    }
    let mut old_protect: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS::default();
    // SAFETY: `handle` is a valid remote process handle and `&raw mut old_protect` points to writable `PAGE_PROTECTION_FLAGS` storage.
    unsafe {
        VirtualProtectEx(
            handle,
            addr as *const c_void,
            size,
            new_protect,
            &raw mut old_protect,
        )
    }
    .map_err(|e: windows::core::Error| {
        InjectorError::Inject(format!(
            "VirtualProtectEx({addr:#x}, {size}, {:#x}) failed: {e}",
            new_protect.0
        ))
    })?;
    Ok(old_protect)
}

/// Flushes the CPU instruction cache for a patched remote code region `[addr, addr + size)`.
pub(crate) fn flush_remote_icache(
    handle: HANDLE,
    addr: u64,
    size: usize,
    label: &str,
) -> Result<()> {
    if addr == 0 || size == 0 {
        return Err(InjectorError::Inject(format!(
            "FlushInstructionCache({label}) requires non-null address and non-zero size"
        )));
    }
    // SAFETY: `handle` is valid and `[addr, addr + size)` is a committed remote executable range.
    unsafe { FlushInstructionCache(handle, Some(addr as *const c_void), size) }.map_err(
        |e: windows::core::Error| {
            InjectorError::Inject(format!(
                "FlushInstructionCache({label}={addr:#x}) failed: {e}"
            ))
        },
    )
}

/// Reads a little-endian `u32` at `offset` from `buf` if fully within bounds.
fn read_u32_le(buf: &[u8], offset: usize) -> Option<u32> {
    let end: usize = offset.checked_add(4)?;
    let bytes: [u8; 4] = buf.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// Reads a little-endian `u64` at `offset` from `buf` if fully within bounds.
fn read_u64_le(buf: &[u8], offset: usize) -> Option<u64> {
    let end: usize = offset.checked_add(8)?;
    let bytes: [u8; 8] = buf.get(offset..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(bytes))
}

/// Decodes a [`StubProgress`] snapshot from raw remote [`crate::MultiDllStubHeader`] bytes
/// using strict slice bounds checks and checked offset arithmetic.
#[must_use]
pub fn parse_stub_progress_header(header_buf: &[u8], dll_count: u32) -> Option<StubProgress> {
    let count_usize: usize = usize::try_from(dll_count).ok()?;
    if count_usize == 0
        || count_usize > MAX_INJECT_DLLS
        || header_buf.len() < MULTI_STUB_HEADER_SIZE
    {
        return None;
    }

    let completed_count: u32 = read_u32_le(header_buf, OFFSET_MULTI_COMPLETED_COUNT)?;
    let stub_finished_raw: u32 = read_u32_le(header_buf, OFFSET_MULTI_STUB_FINISHED)?;

    let mut loaded_handles: Vec<u64> = Vec::with_capacity(count_usize);
    for idx in 0..count_usize {
        let base: usize = OFFSET_MULTI_LOADED_HANDLES + idx * 8;
        loaded_handles.push(read_u64_le(header_buf, base)?);
    }

    Some(StubProgress {
        completed_count,
        stub_finished: stub_finished_raw != 0,
        loaded_handles,
    })
}
