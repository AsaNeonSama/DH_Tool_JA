//! Constants and atomic sequence counters for the Frida Gadget DLL cache and per-round staging directories.

use std::sync::atomic::AtomicU64;

/// Embedded zstd-22 compressed `frida-gadget-17.27.4-windows-x86_64.dll`.
pub const EMBEDDED_GADGET_ZST: &[u8] = include_bytes!(env!("DH_FRIDA_GADGET_ZST_PATH"));
/// Frida Gadget version string embedded at build time.
pub const FRIDA_GADGET_VERSION: &str = env!("DH_FRIDA_GADGET_VERSION");
/// Expected lowercase hex SHA-256 of the uncompressed Frida Gadget DLL.
pub const FRIDA_GADGET_SHA256: &str = env!("DH_FRIDA_GADGET_SHA256");

/// Application subdirectory name under `%LOCALAPPDATA%` and `%TEMP%`.
pub const CACHE_APP_DIR_NAME: &str = "DH_Tool_JA";
/// Relative fallback cache directory when system cache locations are not writable.
pub const FALLBACK_LOCAL_CACHE_DIR: &str = ".dh_cache";
/// Filename prefix for isolated per-round Gadget staging directories (`run_<pid>_<round>`).
pub const RUN_DIR_PREFIX: &str = "run_";
/// Filename prefix for ephemeral directory write-permission probe files.
pub const WRITE_PROBE_PREFIX: &str = ".write_probe_";
/// Filename suffix used for atomic temporary files during cache writes and probes.
pub const TMP_FILE_SUFFIX: &str = ".tmp";
/// Staged Frida Gadget DLL filename inside each per-round directory.
pub const GADGET_DLL_FILE_NAME: &str = "gadget.dll";
/// Staged Frida Gadget JSON configuration filename inside each per-round directory.
pub const GADGET_CONFIG_FILE_NAME: &str = "gadget.config";
/// Staged aggregated JavaScript bundle filename inside each per-round directory.
pub const BUNDLE_JS_FILE_NAME: &str = "bundle.js";
/// Maximum retry attempts when removing a per-round staging directory after process exit.
pub const CLEANUP_RETRY_ATTEMPTS: u8 = 5;
/// Delay in milliseconds between per-round directory cleanup retry attempts.
pub const CLEANUP_RETRY_DELAY_MS: u64 = 60;
/// Maximum collision retry attempts when allocating a unique per-round staging directory.
pub const MAX_ROUND_DIR_COLLISION_RETRIES: u8 = 16;
/// Fixed streaming read buffer size in bytes for SHA-256 file hashing.
pub(crate) const SHA256_STREAM_BUF_SIZE: usize = 8192;

/// Monotonic counter disambiguating concurrent per-round staging directories within one PID.
pub(crate) static ROUND_SEQ: AtomicU64 = AtomicU64::new(1);
/// Monotonic sequence number ensuring unique write-probe filenames across threads.
pub(crate) static PROBE_SEQ: AtomicU64 = AtomicU64::new(1);
