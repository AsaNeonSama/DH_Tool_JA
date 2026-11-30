//! RAII-safe UTF-16LE Windows clipboard read/write utilities.

use std::ffi::c_void;
use std::mem::{align_of, size_of};
use std::ptr::{copy_nonoverlapping, read_unaligned};
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

use crate::consts::console::{
    CF_UNICODETEXT, CLIPBOARD_RETRY_ATTEMPTS, CLIPBOARD_RETRY_DELAY_MS,
    MAX_CLIPBOARD_INIT_CAPACITY_UNITS,
};
use crate::error::{
    decode_utf16_until_nul, encode_wide_null, from_windows_err, last_error, Result, Win32Error,
};
use crate::structs::console::{ClipboardGuard, GlobalAllocGuard, GlobalLockGuard};

impl Drop for ClipboardGuard {
    /// Closes the thread-owned Windows clipboard handle on scope exit.
    fn drop(&mut self) {
        // SAFETY: `ClipboardGuard` is only constructed after a successful `OpenClipboard` on this thread.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

impl GlobalAllocGuard {
    /// Allocates a moveable Win32 global memory block owned by this guard.
    fn alloc_moveable(byte_len: usize) -> Result<Self> {
        if byte_len == 0 {
            return Err(Win32Error::InvalidArgument(
                "GlobalAlloc byte_len must be non-zero".to_string(),
            ));
        }
        // SAFETY: `GlobalAlloc(GMEM_MOVEABLE, byte_len)` allocates movable global memory owned by this guard.
        let handle: HGLOBAL = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_len) }
            .map_err(|e: windows::core::Error| from_windows_err("GlobalAlloc", &e))?;
        if handle.0.is_null() {
            return Err(last_error("GlobalAlloc"));
        }
        Ok(Self {
            handle,
            transferred: false,
        })
    }

    /// Locks the underlying `HGLOBAL` block for direct memory access.
    fn lock(&self) -> Result<GlobalLockGuard> {
        GlobalLockGuard::lock(self.handle)
    }

    /// Marks ownership transferred to the system clipboard so drop skips `GlobalFree`.
    fn mark_transferred(&mut self) {
        self.transferred = true;
    }
}

impl Drop for GlobalAllocGuard {
    /// Frees the `HGLOBAL` buffer if ownership was not transferred to the clipboard.
    fn drop(&mut self) {
        if !self.transferred && !self.handle.0.is_null() {
            // SAFETY: Ownership was not transferred to the clipboard, so freeing `self.handle` prevents a leak.
            unsafe {
                let _ = GlobalFree(Some(self.handle));
            }
            self.handle = HGLOBAL::default();
        }
    }
}

impl GlobalLockGuard {
    /// Locks an `HGLOBAL` handle and returns an RAII guard holding its base pointer.
    fn lock(handle: HGLOBAL) -> Result<Self> {
        // SAFETY: `handle` is a valid `HGLOBAL` handle while locked by this guard.
        let ptr: *mut c_void = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            return Err(last_error("GlobalLock"));
        }
        Ok(Self { handle, ptr })
    }
}

impl Drop for GlobalLockGuard {
    /// Unlocks the `HGLOBAL` handle locked by `GlobalLockGuard::lock`.
    fn drop(&mut self) {
        // SAFETY: Balances the successful `GlobalLock(self.handle)` call in `GlobalLockGuard::lock`.
        unsafe {
            let _ = GlobalUnlock(self.handle);
        }
    }
}

/// Retries `OpenClipboard` briefly to tolerate transient contention from other desktop apps.
fn open_clipboard_with_retry() -> Result<ClipboardGuard> {
    for attempt in 0u8..CLIPBOARD_RETRY_ATTEMPTS {
        // SAFETY: Passing `None` (NULL HWND) associates clipboard ownership with the current task.
        match unsafe { OpenClipboard(None) } {
            Ok(()) => return Ok(ClipboardGuard),
            Err(e) => {
                if attempt.saturating_add(1) >= CLIPBOARD_RETRY_ATTEMPTS {
                    return Err(from_windows_err("OpenClipboard", &e));
                }
                std::thread::sleep(Duration::from_millis(CLIPBOARD_RETRY_DELAY_MS));
            }
        }
    }
    Err(last_error("OpenClipboard"))
}

/// Writes `text` (ASCII or Unicode/Japanese) to the Windows clipboard as `CF_UNICODETEXT`.
pub fn set_clipboard_text(text: &str) -> Result<()> {
    let wide: Vec<u16> = encode_wide_null(text);
    let byte_len: usize = wide.len().checked_mul(size_of::<u16>()).ok_or_else(|| {
        Win32Error::InvalidArgument("clipboard text UTF-16 byte length overflow".to_string())
    })?;

    let mut alloc_guard: GlobalAllocGuard = GlobalAllocGuard::alloc_moveable(byte_len)?;
    {
        let lock_guard: GlobalLockGuard = alloc_guard.lock()?;
        // SAFETY: `lock_guard.ptr` points to `byte_len` writable bytes allocated by `GlobalAlloc`;
        // `wide` has exact size `byte_len` and does not overlap.
        unsafe {
            copy_nonoverlapping(
                wide.as_ptr().cast::<u8>(),
                lock_guard.ptr.cast::<u8>(),
                byte_len,
            );
        }
    }

    let _clipboard_guard: ClipboardGuard = open_clipboard_with_retry()?;

    // SAFETY: Clipboard is open by this thread; emptying it is required before `SetClipboardData`.
    unsafe { EmptyClipboard() }
        .map_err(|e: windows::core::Error| from_windows_err("EmptyClipboard", &e))?;
    // SAFETY: Clipboard is open and `alloc_guard.handle` is a valid unlocked `GMEM_MOVEABLE` UTF-16LE buffer.
    unsafe { SetClipboardData(CF_UNICODETEXT, Some(HANDLE(alloc_guard.handle.0))) }
        .map_err(|e: windows::core::Error| from_windows_err("SetClipboardData", &e))?;
    // Ownership transfers to the system only after `SetClipboardData` succeeds.
    alloc_guard.mark_transferred();

    Ok(())
}

/// Reads `CF_UNICODETEXT` from the Windows clipboard.
pub fn get_clipboard_text() -> Result<String> {
    let _clipboard_guard: ClipboardGuard = open_clipboard_with_retry()?;

    // SAFETY: Clipboard is currently open by this thread.
    let handle: HANDLE = unsafe { GetClipboardData(CF_UNICODETEXT) }
        .map_err(|e: windows::core::Error| from_windows_err("GetClipboardData", &e))?;
    if handle.is_invalid() {
        return Ok(String::new());
    }
    let hmem: HGLOBAL = HGLOBAL(handle.0);

    // SAFETY: `hmem` is the `CF_UNICODETEXT` global handle owned by the clipboard while open.
    let size_bytes: usize = unsafe { GlobalSize(hmem) };
    if size_bytes < size_of::<u16>() {
        return Ok(String::new());
    }

    let lock_guard: GlobalLockGuard = GlobalLockGuard::lock(hmem)?;
    // Maximum whole UTF-16 code units fitting in `size_bytes`.
    let max_u16: usize = size_bytes / size_of::<u16>();

    let text: String = if (lock_guard.ptr as usize).is_multiple_of(align_of::<u16>()) {
        // SAFETY: `lock_guard.ptr` is non-null, `u16`-aligned, valid for `size_bytes >= max_u16 * 2` bytes,
        // and remains locked for the duration of this borrow.
        let slice: &[u16] =
            unsafe { std::slice::from_raw_parts(lock_guard.ptr.cast::<u16>(), max_u16) };
        decode_utf16_until_nul(slice)
    } else {
        // Cap initial capacity so huge clipboard payloads cannot trigger premature OOM.
        let mut units: Vec<u16> =
            Vec::with_capacity(max_u16.min(MAX_CLIPBOARD_INIT_CAPACITY_UNITS));
        let base_ptr: *const u8 = lock_guard.ptr.cast::<u8>();
        for idx in 0..max_u16 {
            let offset: usize = idx * size_of::<u16>();
            // SAFETY: `idx < max_u16 = size_bytes / 2` guarantees `offset + 2 <= size_bytes`,
            // and `read_unaligned` handles non-2-byte-aligned addresses safely.
            let unit: u16 = unsafe { read_unaligned(base_ptr.add(offset).cast::<u16>()) };
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        String::from_utf16_lossy(&units)
    };

    Ok(text)
}
