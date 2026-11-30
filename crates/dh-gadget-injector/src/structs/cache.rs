//! Cache, per-round staging directory, and temporary-file RAII structs.

use std::path::PathBuf;

/// Manages the persistent SHA-256 verified Frida Gadget DLL cache and per-round
/// isolated execution directories (using NTFS hard links when on the same volume).
#[derive(Debug, Clone)]
pub struct GadgetCache {
    /// Absolute root directory storing the verified Gadget DLL and `run_*` staging folders.
    pub(crate) root_dir: PathBuf,
    /// Absolute path to the SHA-256 verified cached `frida_gadget_*.dll`.
    pub(crate) cached_dll_path: PathBuf,
}

/// RAII owner for a single match round's `run_<pid>_<round>/` staging directory.
#[derive(Debug)]
pub struct RoundTempDir {
    /// Path to the isolated per-round staging directory.
    pub(crate) dir: PathBuf,
    /// Path to the staged `gadget.dll` (hard-linked or copied from cache).
    pub(crate) gadget_dll_path: PathBuf,
    /// Path to the staged `gadget.config` script-mode configuration file.
    pub(crate) config_path: PathBuf,
    /// Path to the staged aggregated `bundle.js` script.
    pub(crate) bundle_js_path: PathBuf,
    /// Guard flag preventing redundant or detached cleanup on drop.
    pub(crate) cleaned: bool,
}

/// RAII guard that removes a temporary file on drop unless disarmed after commit/rename.
pub(crate) struct TempFileGuard {
    /// Path to the temporary file managed by this guard.
    pub(crate) path: PathBuf,
    /// When `true`, `Drop` attempts to delete `path`.
    pub(crate) armed: bool,
}
