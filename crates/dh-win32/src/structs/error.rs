//! Error enum and crate-wide `Result` alias for `dh-win32`.

/// Error type returned by `dh-win32` operations.
#[derive(Debug, thiserror::Error)]
pub enum Win32Error {
    /// Standard Win32 API failure carrying API name, error code, and OS message.
    #[error("Win32 API '{api}' failed (code {code:#010x}): {message}")]
    Api {
        /// Win32 function name that reported the error.
        api: &'static str,
        /// Win32 or HRESULT error code.
        code: u32,
        /// Human-readable error message formatted by Windows.
        message: String,
    },

    /// Native NT syscall (`ntdll.dll`) failure carrying a negative `NTSTATUS` code.
    #[error("NT API '{api}' failed with NTSTATUS {status:#010x}")]
    NtStatus {
        /// NT API function name that failed.
        api: &'static str,
        /// Raw signed `NTSTATUS` return value.
        status: i32,
    },

    /// Caller passed an invalid handle, empty path, or malformed string argument.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),

    /// Remote PEB or PE32+ header validation failed.
    #[error("PE header parse error: {0}")]
    InvalidPe(String),
}

/// Convenience `Result` alias using [`Win32Error`].
pub type Result<T> = std::result::Result<T, Win32Error>;
