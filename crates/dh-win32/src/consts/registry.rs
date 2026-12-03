//! Windows Registry and Shell launch constants.

/// Maximum UTF-16 byte length accepted when reading a single `REG_SZ` / `REG_EXPAND_SZ` value (8 KiB).
pub const MAX_REG_STRING_BYTES: u32 = 8192;

/// Exclusive lower bound above which a `ShellExecuteW` return value indicates success (`> 32`).
pub const SHELL_EXECUTE_SUCCESS_THRESHOLD: isize = 32;

/// Strictly allowlisted URI protocol scheme accepted by [`crate::process::shell_open_uri`].
pub const ALLOWED_SHELL_URI_SCHEME: &str = "steam";
