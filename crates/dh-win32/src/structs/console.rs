//! RAII guard structs for Windows clipboard and global-memory APIs.

use std::ffi::c_void;

use windows::Win32::Foundation::HGLOBAL;

/// RAII guard closing the Windows clipboard on drop.
pub(crate) struct ClipboardGuard;

/// RAII guard freeing an unowned `HGLOBAL` allocation unless ownership was transferred.
pub(crate) struct GlobalAllocGuard {
    /// Underlying Win32 `HGLOBAL` memory handle.
    pub(crate) handle: HGLOBAL,
    /// Set to `true` once `SetClipboardData` takes ownership of `handle`.
    pub(crate) transferred: bool,
}

/// RAII guard unlocking a locked `HGLOBAL` handle on drop.
pub(crate) struct GlobalLockGuard {
    /// Locked Win32 `HGLOBAL` memory handle.
    pub(crate) handle: HGLOBAL,
    /// Non-null pointer returned by `GlobalLock` while the lock is held.
    pub(crate) ptr: *mut c_void,
}
