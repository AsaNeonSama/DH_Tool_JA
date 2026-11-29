use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Identifiers for the 3 built-in client DLLs embedded directly into `DH_TOOL_JA_ClientLauncher.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinDllId {
    EosFix,
    ClientConsole,
    VoiceClient,
}

/// Persistent toggles for the built-in embedded client MOD DLLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinDllConfig {
    #[serde(default = "crate::builtin_dlls::default_eos_fix_enabled")]
    pub eos_fix: bool,
    #[serde(default = "crate::builtin_dlls::default_client_console_enabled")]
    pub client_console: bool,
    #[serde(default)]
    pub voice_chat: bool,
}

/// Read-only metadata for a built-in embedded DLL exposed to the frontend UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinDllMeta {
    pub id: String,
    pub label: String,
    pub file_name: String,
    pub description: String,
    pub sha256: String,
    pub raw_bytes: usize,
}

/// Verified on-disk cache path for an extracted built-in client DLL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedBuiltinDll {
    pub id: BuiltinDllId,
    pub label: &'static str,
    pub path: PathBuf,
    pub sha256: &'static str,
    pub cache_hit: bool,
}
