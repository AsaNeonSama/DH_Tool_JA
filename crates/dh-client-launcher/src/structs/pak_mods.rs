use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::structs::state::ActivePakDownloads;

/// Root JSON schema of the embedded `pak_manifest.json` catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PakManifestFile {
    /// Base HTTPS URL of the Cloudflare R2 bucket serving client `.pak` files and preview images.
    #[serde(default = "crate::pak_mods::r2::default_r2_base_url")]
    pub r2_base_url: String,
    /// Ordered catalog of managed client PAK MOD entries.
    pub mods: Vec<PakModManifestEntry>,
}

/// Single managed client PAK MOD entry embedded in `pak_manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PakModManifestEntry {
    /// Stable unique MOD identifier.
    pub id: String,
    /// Localized Japanese display title.
    pub name: String,
    /// Localized Japanese feature description shown in the `MOD管理` tab.
    pub description: String,
    /// Single-component `.pak` archive filename stored inside `~dh_tool_mods`.
    pub pak_filename: String,
    /// Optional explicit preview image filename on R2 (defaults to `<pak_stem>.png`).
    #[serde(default)]
    pub image_filename: Option<String>,
    /// Expected 128-character lowercase SHA-512 hex digest of the `.pak` file.
    pub sha512: String,
}

/// Verification status of a catalogued client PAK MOD inside `~dh_tool_mods`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PakModStatusKind {
    /// Both `.pak` SHA-512 and paired official `.sig` SHA-512 match.
    Verified,
    /// Managed `.pak` is not installed yet and an R2 download URL is available.
    NotInstalled,
    /// Installed `.pak` SHA-512 does not match the embedded manifest (outdated or corrupted).
    HashMismatch,
    /// Installed `.pak` matches SHA-512, but the paired `.sig` is missing or mismatched.
    SigMismatch,
    /// R2 download URL is missing or invalid in the manifest.
    UrlUnconfigured,
    /// Configured client executable or `DreadHunger\Content\Paks` directory could not be resolved.
    GamePathInvalid,
}

/// Full UI-facing verification snapshot for a single catalogued client PAK MOD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PakModStatusItem {
    /// Stable unique MOD identifier.
    pub id: String,
    /// Localized Japanese MOD title.
    pub name: String,
    /// Localized Japanese MOD description.
    pub description: String,
    /// Target `.pak` filename inside `~dh_tool_mods`.
    pub pak_filename: String,
    /// Paired `<stem>.sig` filename inside `~dh_tool_mods`.
    pub sig_filename: String,
    /// Resolved preview image filename on R2.
    pub image_filename: String,
    /// Full HTTPS URL of the paired preview image when configured.
    pub image_url: Option<String>,
    /// Full HTTPS download URL of the `.pak` archive when configured.
    pub download_url: Option<String>,
    /// Expected lowercase 128-character SHA-512 digest.
    pub expected_sha512: String,
    /// Computed lowercase SHA-512 digest of the on-disk `.pak`, if present.
    pub actual_sha512: Option<String>,
    /// On-disk byte size of the installed `.pak`, if present.
    pub installed_bytes: Option<u64>,
    /// Evaluated verification state for this MOD.
    pub status: PakModStatusKind,
    /// Localized Japanese status detail displayed to the user.
    pub status_detail: String,
    /// Whether a valid HTTPS R2 download URL is available.
    pub download_configured: bool,
    /// Whether the `.pak` file currently exists inside `~dh_tool_mods`.
    pub installed: bool,
    /// Whether the MOD requires user action (update, repair, or removal).
    pub needs_attention: bool,
}

/// Aggregate client PAK MOD management state exposed to the frontend UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PakModsOverview {
    /// Whether `<GameRoot>\DreadHunger\Content\Paks` was resolved from the configured executable.
    pub game_root_valid: bool,
    /// Whether the embedded official UE4 `.sig` payload passed SHA-512 verification.
    pub base_sig_valid: bool,
    /// Resolved display path of the managed `~dh_tool_mods` directory, if available.
    pub managed_dir: Option<String>,
    /// Number of catalogued MODs whose `needs_attention` flag is `true`.
    pub attention_count: usize,
    /// Per-MOD verification snapshots in manifest order.
    pub mods: Vec<PakModStatusItem>,
}

/// Lifecycle phase of an active Cloudflare R2 PAK MOD download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PakDownloadStage {
    /// Opening HTTPS connection and following redirects.
    Connecting,
    /// Streaming `.pak` bytes into the temporary `.part` file.
    Downloading,
    /// Checking computed SHA-512 digest against the embedded manifest.
    Verifying,
    /// Writing and verifying the paired official `.sig` file.
    InstallingSig,
    /// Download, verification, and signature installation completed.
    Completed,
    /// Download cancelled by the user.
    Cancelled,
    /// Download or installation failed.
    Failed,
}

/// Real-time progress payload streamed to the `WebView` over `launcher://pak-mod-progress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PakDownloadProgressEvent {
    /// Identifier of the MOD being downloaded.
    pub mod_id: String,
    /// Current download lifecycle phase.
    pub stage: PakDownloadStage,
    /// Bytes written to disk so far.
    pub downloaded_bytes: u64,
    /// Expected total bytes when reported by `Content-Length` or on completion.
    pub total_bytes: Option<u64>,
    /// Integer completion percentage (`0..=100`) when total bytes are known.
    pub percent: Option<u8>,
    /// Estimated download throughput in bytes per second.
    pub speed_bps: u64,
    /// Localized Japanese status message shown in the UI.
    pub message: String,
}

/// Resolved game root, UE4 `Paks` folder, and isolated `~dh_tool_mods` directory paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPakPaths {
    /// Game installation root directory.
    pub game_root: PathBuf,
    /// Vanilla `DreadHunger\Content\Paks` directory.
    pub paks_dir: PathBuf,
    /// Launcher-owned isolated `~dh_tool_mods` subdirectory.
    pub managed_dir: PathBuf,
}

/// Parsed components of an HTTPS URL used for `WinHTTP` requests and redirect resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHttpsUrl {
    /// Validated ASCII hostname.
    pub host: String,
    /// Non-zero TCP port number (defaults to `443`).
    pub port: u16,
    /// Normalized request path and optional query string starting with `'/'`.
    pub path_and_query: String,
}

/// RAII guard that removes a `mod_id` entry from [`ActivePakDownloads`] when a download task ends.
pub struct ActiveDownloadGuard {
    /// Shared active-download registry mutex.
    pub(crate) downloads: ActivePakDownloads,
    /// Key removed from `downloads` when this guard drops.
    pub(crate) mod_id: String,
}

/// Progress callback invoked from the blocking `WinHTTP` download loop to report live progress.
pub type PakProgressCallback = Arc<dyn Fn(PakDownloadProgressEvent) + Send + Sync>;

/// Result of streaming an HTTPS binary download into a temporary `.part` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedPartOutcome {
    /// Total bytes written to the `.part` file.
    pub bytes_written: u64,
    /// Computed lowercase 128-character SHA-512 hex digest.
    pub sha512_hex: String,
}

/// RAII wrapper around a `WinHTTP` `HINTERNET` handle that calls `WinHttpCloseHandle` on drop.
#[cfg(windows)]
pub struct OwnedWinHttpHandle {
    /// Raw non-null `WinHTTP` `HINTERNET` pointer (`null` after drop).
    pub(crate) raw: *mut std::ffi::c_void,
}
