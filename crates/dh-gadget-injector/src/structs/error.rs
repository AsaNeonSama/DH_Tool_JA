//! Error enum and crate-wide `Result` alias for `dh-gadget-injector`.

use std::path::PathBuf;

/// Error type returned by `dh-gadget-injector` operations.
#[derive(Debug, thiserror::Error)]
pub enum InjectorError {
    /// Underlying `dh-win32` Win32/NT API failure.
    #[error("Win32 error: {0}")]
    Win32(#[from] dh_win32::Win32Error),

    /// Standard filesystem or loopback socket I/O error.
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization error when generating `gadget.config` or `bundle.js`.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// Zstd decompression or SHA-256 verification failure on the embedded Frida Gadget DLL.
    #[error("failed to decompress embedded Frida Gadget: {0}")]
    Decompress(String),

    /// None of the candidate cache directories were writable.
    #[error("no writable cache directory available")]
    NoWritableCacheDir,

    /// A DLL path exceeded the remote stub's UTF-16 buffer capacity.
    #[error("DLL path too long for remote stub ({len} UTF-16 code units, max {max}): {path}")]
    PathTooLong {
        /// Path that exceeded the UTF-16 length cap.
        path: PathBuf,
        /// Actual UTF-16 code unit count (including NUL terminator).
        len: usize,
        /// Maximum supported UTF-16 code units.
        max: usize,
    },

    /// A user-requested DLL path did not exist on disk.
    #[error("DLL to inject not found: {path}")]
    DllNotFound {
        /// Missing DLL path supplied in the launch request.
        path: PathBuf,
    },

    /// Total DLL count (user DLLs + optional `gadget.dll`) exceeded `MAX_INJECT_DLLS`.
    #[error("too many DLLs requested for OEP injection ({count}, max {max})")]
    TooManyDlls {
        /// Requested total DLL count.
        count: usize,
        /// Maximum supported DLL count per OEP bootstrap.
        max: usize,
    },

    /// `LoadLibraryW` returned `NULL` in the target process when `fail_on_dll_load_error` was set.
    #[error("LoadLibraryW returned NULL in target process for DLL: {path}")]
    DllLoadFailed {
        /// Resolved path of the DLL that failed to load.
        path: PathBuf,
    },

    /// Remote memory I/O, stub assembly, or handshake infrastructure failure.
    #[error("remote injection failed: {0}")]
    Inject(String),

    /// An injected JS MOD threw an uncaught exception during initialization (`INIT_ERR`).
    #[error("MOD initialization failed in '{file_name}': {message}")]
    ModInit {
        /// Filename of the MOD script that failed.
        file_name: String,
        /// Exception message reported by `QuickJS`.
        message: String,
    },

    /// Injection did not complete before `init_timeout` elapsed.
    #[error("timed out waiting for Frida Gadget INIT_OK after {timeout_secs}s ({detail})")]
    InitTimeout {
        /// Configured initialization timeout in seconds.
        timeout_secs: u64,
        /// Diagnostic detail captured from remote stub state at timeout.
        detail: String,
    },

    /// Target process exited before DLL/JS injection handshake completed.
    #[error(
        "target process (PID {pid}) exited prematurely before INIT_OK (exit code: {exit_code:?})"
    )]
    PrematureExit {
        /// OS PID of the exited target process.
        pid: u32,
        /// Process exit code, if retrievable.
        exit_code: Option<u32>,
    },

    /// Launch or initialization wait was cancelled by the caller's cancellation future.
    #[error("injection cancelled")]
    Cancelled,
}

/// Convenience `Result` alias using [`InjectorError`].
pub type Result<T> = std::result::Result<T, InjectorError>;
