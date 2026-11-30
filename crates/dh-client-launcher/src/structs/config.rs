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
