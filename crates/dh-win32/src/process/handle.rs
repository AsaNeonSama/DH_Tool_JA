//! RAII process/thread handle wrappers and PID liveness/termination helpers.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, HANDLE, STILL_ACTIVE, WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, ResumeThread, TerminateProcess, WaitForSingleObject,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};

use crate::error::{from_windows_err, last_error, Result};
use crate::structs::process::{OwnedHandle, SpawnedProcess};

impl OwnedHandle {
    /// Returns `true` when the wrapped Win32 `HANDLE` is neither NULL nor `INVALID_HANDLE_VALUE`.
    #[inline]
    pub(crate) fn is_valid(&self) -> bool {
        !self.0.is_invalid()
    }

    /// Returns a copy of the underlying raw Win32 `HANDLE` without transferring ownership.
    #[inline]
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    /// Closes the owned Win32 kernel handle via `CloseHandle` if valid.
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `OwnedHandle` uniquely owns this Win32 kernel handle and has not yet closed it.
            unsafe {
                let _ = CloseHandle(self.0);
            }
            self.0 = HANDLE::default();
        }
    }
}

// SAFETY: Win32 process and thread handles are safe to move between threads.
unsafe impl Send for SpawnedProcess {}
// SAFETY: All `&self` methods on `SpawnedProcess` only read immutable fields or invoke
// kernel-synchronized Win32 handle APIs (`GetExitCodeProcess`, `WaitForSingleObject`,
// `ResumeThread`, `TerminateProcess`, `ReadProcessMemory`); handle closure requires `&mut self` (`Drop`).
unsafe impl Sync for SpawnedProcess {}

impl SpawnedProcess {
    /// Returns the OS process identifier (PID) of the spawned child process.
    #[must_use]
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Raw process `HANDLE` value as `isize`.
    #[must_use]
    pub fn process_handle_raw(&self) -> isize {
        self.process_handle.raw().0 as isize
    }

    /// Resumes the primary thread of the spawned process, returning the previous suspend count.
    pub fn resume(&self) -> Result<u32> {
        // SAFETY: `self.thread_handle` is a valid primary thread handle owned by `SpawnedProcess`.
        let prev: u32 = unsafe { ResumeThread(self.thread_handle.raw()) };
        if prev == u32::MAX {
            return Err(last_error("ResumeThread"));
        }
        Ok(prev)
    }

    /// Force-terminates the process via `TerminateProcess`.
    pub fn terminate(&self, exit_code: u32) -> Result<()> {
        // SAFETY: `self.process_handle` is a valid process handle owned by `SpawnedProcess`.
        unsafe { TerminateProcess(self.process_handle.raw(), exit_code) }
            .map_err(|e: windows::core::Error| from_windows_err("TerminateProcess", &e))
    }

    /// Checks whether the process is still running (`STILL_ACTIVE`).
    #[must_use]
    pub fn is_alive(&self) -> bool {
        let mut exit_code: u32 = 0;
        // SAFETY: `self.process_handle` is valid and `&raw mut exit_code` points to writable `u32` storage.
        let ok: bool =
            unsafe { GetExitCodeProcess(self.process_handle.raw(), &raw mut exit_code) }.is_ok();
        ok && exit_code == STILL_ACTIVE.0.cast_unsigned()
    }

    /// Waits up to `timeout_ms` milliseconds for the process to exit.
    /// Returns `Ok(Some(exit_code))` if exited, or `Ok(None)` on timeout.
    pub fn wait_exit(&self, timeout_ms: u32) -> Result<Option<u32>> {
        // SAFETY: `self.process_handle` is a valid waitable process handle owned by `SpawnedProcess`.
        let wait: WAIT_EVENT =
            unsafe { WaitForSingleObject(self.process_handle.raw(), timeout_ms) };
        if wait == WAIT_OBJECT_0 {
            let mut code: u32 = 0;
            // SAFETY: `self.process_handle` is valid and `&raw mut code` points to writable `u32` storage.
            unsafe { GetExitCodeProcess(self.process_handle.raw(), &raw mut code) }
                .map_err(|e: windows::core::Error| from_windows_err("GetExitCodeProcess", &e))?;
            Ok(Some(code))
        } else if wait == WAIT_TIMEOUT {
            Ok(None)
        } else {
            Err(last_error("WaitForSingleObject"))
        }
    }
}

/// Returns `true` if a process with `pid` exists and has not exited (`STILL_ACTIVE`).
#[must_use]
pub fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` opens a read-only handle managed by `OwnedHandle`.
    let Ok(raw): std::result::Result<HANDLE, windows::core::Error> =
        (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return false;
    };
    let handle: OwnedHandle = OwnedHandle(raw);
    if !handle.is_valid() {
        return false;
    }
    let mut exit_code: u32 = 0;
    // SAFETY: `handle.raw()` is valid and `&raw mut exit_code` points to writable `u32` storage.
    unsafe { GetExitCodeProcess(handle.raw(), &raw mut exit_code) }.is_ok()
        && exit_code == STILL_ACTIVE.0.cast_unsigned()
}

/// Returns `true` if `pid` is currently alive (`STILL_ACTIVE`) or exists with restricted query
/// privileges (`ERROR_ACCESS_DENIED`, e.g. an elevated process such as Admin `steam.exe`).
#[must_use]
pub fn is_process_alive_or_denied(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is a read-only query; any
    // returned handle is immediately wrapped in `OwnedHandle` for guaranteed closure.
    let open_res: std::result::Result<HANDLE, windows::core::Error> =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
    match open_res {
        Ok(raw) => {
            let handle: OwnedHandle = OwnedHandle(raw);
            if !handle.is_valid() {
                return false;
            }
            let mut exit_code: u32 = 0;
            // SAFETY: `handle.raw()` is valid and `&raw mut exit_code` points to writable `u32` storage.
            unsafe { GetExitCodeProcess(handle.raw(), &raw mut exit_code) }.is_ok()
                && exit_code == STILL_ACTIVE.0.cast_unsigned()
        }
        Err(err) => err.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// Terminates the process identified by `pid`, returning `true` on success.
#[must_use]
pub fn terminate_process(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: `OpenProcess` with `PROCESS_TERMINATE` opens a handle managed by `OwnedHandle`.
    let Ok(raw): std::result::Result<HANDLE, windows::core::Error> =
        (unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) })
    else {
        return false;
    };
    let handle: OwnedHandle = OwnedHandle(raw);
    if !handle.is_valid() {
        return false;
    }
    // SAFETY: `handle.raw()` is a valid process handle opened with `PROCESS_TERMINATE`.
    unsafe { TerminateProcess(handle.raw(), 0) }.is_ok()
}
