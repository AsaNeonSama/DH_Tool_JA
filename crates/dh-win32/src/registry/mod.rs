//! Read-only Windows Registry query helpers built on `RegGetValueW`.

use std::ffi::c_void;
use std::mem::size_of;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};

use crate::consts::registry::MAX_REG_STRING_BYTES;
use crate::error::{decode_utf16_until_nul, encode_wide_null_no_interior_nul};
use crate::structs::registry::RegRoot;

/// Maps [`RegRoot`] to the corresponding predefined Win32 `HKEY` handle.
const fn reg_root_hkey(root: RegRoot) -> HKEY {
    match root {
        RegRoot::CurrentUser => HKEY_CURRENT_USER,
        RegRoot::LocalMachine => HKEY_LOCAL_MACHINE,
    }
}

/// Reads a `REG_SZ` string value from the Windows Registry (automatically expanding
/// `REG_EXPAND_SZ` values via `RegGetValueW` with `RRF_RT_REG_SZ` and without `RRF_NOEXPAND`).
///
/// Returns `None` if the key/value does not exist, has an incompatible type, exceeds
/// [`MAX_REG_STRING_BYTES`], or contains interior NUL characters in `subkey`/`value_name`.
#[must_use]
pub fn read_reg_sz(root: RegRoot, subkey: &str, value_name: &str) -> Option<String> {
    let subkey_wide: Vec<u16> = encode_wide_null_no_interior_nul(subkey, "subkey").ok()?;
    let value_wide: Vec<u16> = encode_wide_null_no_interior_nul(value_name, "value_name").ok()?;
    let hkey: HKEY = reg_root_hkey(root);

    let mut required_bytes: u32 = 0;
    // SAFETY: `hkey` is a valid predefined hive, `subkey_wide` and `value_wide` are NUL-terminated
    // UTF-16LE strings alive across `RegGetValueW`, and passing `pvdata = None` queries only the
    // required byte length into `required_bytes`.
    let size_err: WIN32_ERROR = unsafe {
        RegGetValueW(
            hkey,
            PCWSTR::from_raw(subkey_wide.as_ptr()),
            PCWSTR::from_raw(value_wide.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&raw mut required_bytes),
        )
    };
    if size_err != ERROR_SUCCESS || required_bytes == 0 || required_bytes > MAX_REG_STRING_BYTES {
        return None;
    }

    let wchar_count: usize = usize::try_from(required_bytes).ok()?.div_ceil(2);
    let mut buf: Vec<u16> = vec![0u16; wchar_count];
    let mut actual_bytes: u32 = u32::try_from(buf.len().saturating_mul(2)).ok()?;

    // SAFETY: `buf` provides `actual_bytes` writable bytes aligned for UTF-16LE code units,
    // and `subkey_wide`/`value_wide` remain valid NUL-terminated UTF-16LE strings.
    let read_err: WIN32_ERROR = unsafe {
        RegGetValueW(
            hkey,
            PCWSTR::from_raw(subkey_wide.as_ptr()),
            PCWSTR::from_raw(value_wide.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            Some(&raw mut actual_bytes),
        )
    };
    if read_err != ERROR_SUCCESS {
        return None;
    }

    let valid_units: usize = usize::try_from(actual_bytes)
        .ok()?
        .div_ceil(2)
        .min(buf.len());
    let slice: &[u16] = buf.get(..valid_units)?;
    Some(decode_utf16_until_nul(slice))
}

/// Reads a 32-bit `REG_DWORD` value from the Windows Registry.
///
/// Returns `None` if the key/value does not exist, has an incompatible type, or contains
/// interior NUL characters in `subkey`/`value_name`.
#[must_use]
pub fn read_reg_dword(root: RegRoot, subkey: &str, value_name: &str) -> Option<u32> {
    let subkey_wide: Vec<u16> = encode_wide_null_no_interior_nul(subkey, "subkey").ok()?;
    let value_wide: Vec<u16> = encode_wide_null_no_interior_nul(value_name, "value_name").ok()?;
    let hkey: HKEY = reg_root_hkey(root);

    let mut value: u32 = 0;
    let mut byte_len: u32 = u32::try_from(size_of::<u32>()).ok()?;

    // SAFETY: `hkey` is a predefined hive, `subkey_wide`/`value_wide` are NUL-terminated UTF-16LE
    // strings, and `&raw mut value` points to 4 writable bytes matching `byte_len`.
    let err: WIN32_ERROR = unsafe {
        RegGetValueW(
            hkey,
            PCWSTR::from_raw(subkey_wide.as_ptr()),
            PCWSTR::from_raw(value_wide.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast::<c_void>()),
            Some(&raw mut byte_len),
        )
    };
    if err == ERROR_SUCCESS && byte_len == 4 {
        Some(value)
    } else {
        None
    }
}
