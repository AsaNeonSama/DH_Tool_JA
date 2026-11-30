use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Identifiers for the 3 built-in client DLLs embedded directly into `DH_ClientLauncher.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinDllId {
    /// EOS reconnect and same-port restart fix DLL (`eos_fix.dll`).
    EosFix,
    /// UE4 debug console unlocker and EOS lobby router DLL (`client_console.dll`).
    ClientConsole,
    /// Rust 3D proximity voice client DLL (`dh_voice_client.dll`).
    VoiceClient,
}

/// Persistent toggles for the built-in embedded client MOD DLLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinDllConfig {
    /// Whether the built-in EOS reconnect fix DLL is enabled (default `true`).
    #[serde(default = "crate::builtin_dlls::default_eos_fix_enabled")]
    pub eos_fix: bool,
    /// Whether the built-in UE debug console DLL is enabled (default `true`).
    #[serde(default = "crate::builtin_dlls::default_client_console_enabled")]
    pub client_console: bool,
    /// Whether the built-in Rust 3D voice client DLL is enabled (default `false`).
    #[serde(default)]
    pub voice_chat: bool,
}

/// Read-only metadata for a built-in embedded DLL exposed to the frontend UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinDllMeta {
    /// Stable machine identifier matching config toggle keys.
    pub id: String,
    /// Localized Japanese display label.
    pub label: String,
    /// Authentic DLL filename extracted to cache.
    pub file_name: String,
    /// Concise Japanese feature summary shown in the UI.
    pub description: String,
    /// Expected lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Expected uncompressed PE size in bytes.
    pub raw_bytes: usize,
}

/// Verified on-disk cache path for an extracted built-in client DLL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedBuiltinDll {
    /// Identifier of the extracted built-in DLL.
    pub id: BuiltinDllId,
    /// Localized Japanese label for launcher logging.
    pub label: &'static str,
    /// Verified non-verbatim path passed to the OEP DLL injector.
    pub path: PathBuf,
    /// Verified lowercase SHA-256 hex digest.
    pub sha256: &'static str,
    /// `true` when an existing verified cache file was reused without re-extraction.
    pub cache_hit: bool,
}
