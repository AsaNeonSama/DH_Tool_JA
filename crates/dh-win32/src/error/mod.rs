//! Win32 error conversion, handle validation, and UTF-16 encoding helpers.

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::{GetLastError, HANDLE, WIN32_ERROR};

pub use crate::structs::error::{Result, Win32Error};

/// Converts a `windows::core::Error` into a contextual [`Win32Error::Api`].
pub(crate) fn from_windows_err(api: &'static str, err: &windows::core::Error) -> Win32Error {
    Win32Error::Api {
        api,
        code: err.code().0.cast_unsigned(),
        message: err.message(),
    }
}

/// Captures the calling thread's `GetLastError()` code into a [`Win32Error::Api`].
pub(crate) fn last_error(api: &'static str) -> Win32Error {
    // SAFETY: `GetLastError` reads the calling thread's last-error slot and has no preconditions.
    let win_err: WIN32_ERROR = unsafe { GetLastError() };
    let err: windows::core::Error = windows::core::Error::from(win_err.to_hresult());
    Win32Error::Api {
        api,
        code: win_err.0,
        message: err.message(),
    }
}

/// Validates that a raw `isize` handle value is neither NULL (`0`) nor `INVALID_HANDLE_VALUE` (`-1`).
pub(crate) fn validate_raw_handle(raw: isize) -> Result<HANDLE> {
    let handle: HANDLE = HANDLE(raw as *mut c_void);
    if handle.is_invalid() {
        return Err(Win32Error::InvalidArgument(
            "invalid process handle".to_string(),
        ));
    }
    Ok(handle)
}

/// Encodes a UTF-8 `&str` into a NUL-terminated UTF-16LE buffer.
pub(crate) fn encode_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0u16)).collect()
}

/// Encodes a UTF-8 `&str` into a NUL-terminated UTF-16LE buffer, rejecting interior NULs.
pub(crate) fn encode_wide_null_no_interior_nul(s: &str, field: &'static str) -> Result<Vec<u16>> {
    if s.contains('\0') {
        return Err(Win32Error::InvalidArgument(format!(
            "{field} must not contain interior NUL characters"
        )));
    }
    Ok(encode_wide_null(s))
}

/// Encodes a non-empty Windows `OsStr` into NUL-terminated UTF-16LE without lossy conversion, rejecting interior NULs.
pub(crate) fn encode_os_wide_null_no_interior_nul(
    s: &OsStr,
    field: &'static str,
) -> Result<Vec<u16>> {
    let mut wide: Vec<u16> = s.encode_wide().collect();
    if wide.is_empty() {
        return Err(Win32Error::InvalidArgument(format!(
            "{field} must not be empty"
        )));
    }
    if wide.contains(&0u16) {
        return Err(Win32Error::InvalidArgument(format!(
            "{field} must not contain interior NUL characters"
        )));
    }
    wide.push(0u16);
    Ok(wide)
}

/// Decodes a NUL-terminated UTF-16LE slice safely without panicking on missing terminators.
pub(crate) fn decode_utf16_until_nul(units: &[u16]) -> String {
    let nul_pos: usize = units
        .iter()
        .position(|&unit: &u16| unit == 0)
        .unwrap_or(units.len());
    let prefix: &[u16] = units.get(..nul_pos).unwrap_or(units);
    String::from_utf16_lossy(prefix)
}
