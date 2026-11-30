use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::consts::pak_mods::R2_DEFAULT_BASE_URL;
use crate::structs::state::ActivePakDownloads;

/// Serde default returning [`R2_DEFAULT_BASE_URL`] when `r2_base_url` is omitted in a manifest.
fn default_r2_base_url() -> String {
    R2_DEFAULT_BASE_URL.to_string()
}

/// Root JSON schema of the embedded `pak_manifest.json` catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PakManifestFile {
    #[serde(default = "default_r2_base_url")]
    pub r2_base_url: String,
    pub mods: Vec<PakModManifestEntry>,
}

/// Single managed client PAK MOD entry embedded in `pak_manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PakModManifestEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub pak_filename: String,
    #[serde(default)]
    pub image_filename: Option<String>,
    pub sha512: String,
}

/// Verification status of a catalogued client PAK MOD inside `~dh_tool_mods`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PakModStatusKind {
    Verified,
    NotInstalled,
    HashMismatch,
    SigMismatch,
    UrlUnconfigured,
    GamePathInvalid,
}

/// Full UI-facing verification snapshot for a single catalogued client PAK MOD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PakModStatusItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub pak_filename: String,
    pub sig_filename: String,
    pub image_filename: String,
    pub image_url: Option<String>,
    pub download_url: Option<String>,
    pub expected_sha512: String,
    pub actual_sha512: Option<String>,
    pub installed_bytes: Option<u64>,
    pub status: PakModStatusKind,
    pub status_detail: String,
    pub download_configured: bool,
    pub installed: bool,
    pub needs_attention: bool,
}

/// Aggregate client PAK MOD management state exposed to the frontend UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PakModsOverview {
    pub game_root_valid: bool,
    pub base_sig_valid: bool,
    pub managed_dir: Option<String>,
    pub attention_count: usize,
    pub mods: Vec<PakModStatusItem>,
}

/// Lifecycle phase of an active Cloudflare R2 PAK MOD download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PakDownloadStage {
    Connecting,
    Downloading,
    Verifying,
    InstallingSig,
    Completed,
    Cancelled,
    Failed,
}

/// Real-time progress payload streamed to the `WebView` over `launcher://pak-mod-progress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PakDownloadProgressEvent {
    pub mod_id: String,
    pub stage: PakDownloadStage,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub speed_bps: u64,
    pub message: String,
}

/// Resolved game root, UE4 `Paks` folder, and isolated `~dh_tool_mods` directory paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPakPaths {
    pub game_root: PathBuf,
    pub paks_dir: PathBuf,
    pub managed_dir: PathBuf,
}

/// Parsed components of an HTTPS URL used for `WinHTTP` requests and redirect resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHttpsUrl {
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
}

/// RAII guard that removes a `mod_id` entry from [`ActivePakDownloads`] when a download task ends.
pub struct ActiveDownloadGuard {
    pub(crate) downloads: ActivePakDownloads,
    pub(crate) mod_id: String,
}

/// Progress callback invoked from the blocking `WinHTTP` download loop to report live progress.
pub type PakProgressCallback = Arc<dyn Fn(PakDownloadProgressEvent) + Send + Sync>;

/// Result of streaming an HTTPS binary download into a temporary `.part` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedPartOutcome {
    pub bytes_written: u64,
    pub sha512_hex: String,
}

/// RAII wrapper around a `WinHTTP` `HINTERNET` handle that calls `WinHttpCloseHandle` on drop.
#[cfg(windows)]
pub struct OwnedWinHttpHandle {
    pub(crate) raw: *mut std::ffi::c_void,
}
