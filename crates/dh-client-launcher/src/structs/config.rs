use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::structs::builtin_dlls::BuiltinDllConfig;

/// Persistent client launcher configuration saved to `./launcher_config.json`.
///
/// Legacy fields from older config files (`launchArgs`, `dlls`, `scripts`, `jsScripts`)
/// are safely ignored during deserialization for backwards compatibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherConfig {
    /// Configured relative or absolute path to `DreadHunger-Win64-Shipping.exe`.
    pub exe_path: String,
    /// Built-in embedded client DLL toggle settings.
    #[serde(default)]
    pub builtin: BuiltinDllConfig,
}

/// Live file-existence check results matching the current [`LauncherConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStatuses {
    /// Whether the configured game executable currently exists on disk.
    pub exe_exists: bool,
}

/// Outcome of loading or creating startup configuration with automatic executable detection fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupConfigInit {
    /// Effective launcher configuration after startup load/create and optional auto-detection.
    pub config: LauncherConfig,
    /// Relative or display executable path discovered by the startup auto-detect fallback, if any.
    pub auto_detected_path: Option<String>,
    /// Whether `launcher_config.json` already existed before startup initialization.
    pub had_existing_config: bool,
}

/// Snapshot of startup directory resolution inputs and selected `base_dir` for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseDirResolution {
    /// Process working directory reported by `std::env::current_dir()` at launcher start.
    pub initial_cwd: Option<PathBuf>,
    /// Full executable path reported by `std::env::current_exe()` at launcher start.
    pub current_exe: Option<PathBuf>,
    /// Selected base directory used to resolve relative paths and `launcher_config.json`.
    pub base_dir: PathBuf,
}
