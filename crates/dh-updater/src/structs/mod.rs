#[cfg(windows)]
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Parsed stable semantic version (`MAJOR.MINOR.PATCH`) without prerelease identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    /// Major version component.
    pub major: u64,
    /// Minor version component.
    pub minor: u64,
    /// Patch version component.
    pub patch: u64,
}

/// Minimal deserialized subset of a GitHub Release asset object.
#[derive(Debug, Clone, Deserialize)]
pub struct GitHubReleaseAsset {
    /// Asset filename as published on the GitHub Release.
    pub name: String,
    /// Asset byte length reported by the GitHub API (`0` when omitted).
    #[serde(default)]
    pub size: u64,
    /// Optional cryptographic digest string reported by GitHub (e.g. `"sha256:<hex>"`).
    #[serde(default)]
    pub digest: Option<String>,
    /// Direct HTTPS download URL for the release asset.
    pub browser_download_url: String,
}

/// Minimal deserialized subset of a GitHub Release REST API response.
#[derive(Debug, Clone, Deserialize)]
pub struct GitHubReleasePayload {
    /// Git tag name associated with the release (e.g. `"v2.1.0"`).
    pub tag_name: String,
    /// Optional human-readable release title.
    #[serde(default)]
    pub name: Option<String>,
    /// Optional Markdown release notes body.
    #[serde(default)]
    pub body: Option<String>,
    /// Whether the release is marked as a draft.
    #[serde(default)]
    pub draft: bool,
    /// Whether the release is marked as a prerelease.
    #[serde(default)]
    pub prerelease: bool,
    /// Web URL of the GitHub Release page.
    #[serde(default)]
    pub html_url: String,
    /// Optional ISO-8601 publication timestamp.
    #[serde(default)]
    pub published_at: Option<String>,
    /// List of downloadable release assets attached to this release.
    #[serde(default)]
    pub assets: Vec<GitHubReleaseAsset>,
}

/// Verified metadata for a newer official GitHub Release ready for user confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAvailableInfo {
    /// Currently running launcher version string.
    pub current_version: String,
    /// Normalized stable `MAJOR.MINOR.PATCH` version of the available release.
    pub latest_version: String,
    /// Original GitHub release tag name.
    pub tag_name: String,
    /// Display title of the release.
    pub release_name: String,
    /// Truncated UTF-8 safe release notes for display in the update modal.
    pub release_notes: String,
    /// Web URL of the GitHub Release page.
    pub release_url: String,
    /// Trimmed ISO-8601 publication timestamp (empty if omitted).
    pub published_at: String,
    /// Matched launcher executable asset filename.
    pub asset_name: String,
    /// Expected asset size in bytes (`0` if unspecified).
    pub asset_size: u64,
    /// Verified HTTPS GitHub download URL for the matched asset.
    pub download_url: String,
    /// Optional expected lowercase 64-character SHA-256 hex digest.
    pub expected_sha256: Option<String>,
}

/// Result returned to the launcher UI after checking GitHub for a newer official release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    /// Currently running launcher version string.
    pub current_version: String,
    /// `true` when a strictly newer official stable release with the target asset was found.
    pub update_available: bool,
    /// Detailed release metadata when `update_available` is `true`.
    pub update: Option<UpdateAvailableInfo>,
}

/// Lifecycle stage reported while downloading, verifying, and applying a launcher self-update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateProgressStage {
    /// Connecting to GitHub or resolving HTTPS redirects.
    Connecting,
    /// Streaming the release executable to disk.
    Downloading,
    /// Verifying byte length, SHA-256 digest, and x64 PE signature.
    Verifying,
    /// Atomically swapping the current executable with the verified update.
    Applying,
    /// Spawning the updated executable and preparing to exit.
    Restarting,
    /// Update was cancelled by the user.
    Cancelled,
    /// Update failed due to network, I/O, or verification error.
    Failed,
}

/// Live progress payload emitted to the frontend modal during self-update execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    /// Current self-update lifecycle stage.
    pub stage: UpdateProgressStage,
    /// Number of bytes written to disk so far.
    pub downloaded_bytes: u64,
    /// Total expected bytes when reported by `Content-Length` or after completion.
    pub total_bytes: Option<u64>,
    /// Integer completion percentage (`0..=100`) when total length is known.
    pub percent: Option<u8>,
    /// Estimated transfer throughput in bytes per second.
    pub speed_bps: u64,
    /// Localized Japanese status message displayed in the modal.
    pub message: String,
}

/// Callback invoked with live update progress snapshots.
pub type UpdateProgressCallback = Arc<dyn Fn(UpdateProgressEvent) + Send + Sync>;

/// Parsed components of a strict `https://` URL for `WinHTTP`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHttpsUrl {
    /// Validated ASCII hostname.
    pub host: String,
    /// Non-zero TCP port number (defaults to `443`).
    pub port: u16,
    /// Normalized path and optional query string starting with `'/'`.
    pub path_and_query: String,
}

/// Outcome of streaming a release asset to a temporary file with incremental SHA-256 hashing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedUpdateAsset {
    /// Temporary staging path holding the downloaded executable.
    pub temp_path: PathBuf,
    /// Total bytes written to `temp_path`.
    pub bytes_written: u64,
    /// Computed lowercase 64-character SHA-256 hex digest.
    pub sha256_hex: String,
}

/// RAII wrapper around an owned `WinHTTP` `HINTERNET` handle closed automatically on drop.
#[cfg(windows)]
pub struct OwnedWinHttpHandle {
    /// Raw non-null `WinHTTP` `HINTERNET` pointer (`null` after drop).
    pub(crate) raw: *mut c_void,
}

/// RAII guard for temporary update staging files; removes the file on drop unless disarmed.
pub struct TempFileGuard {
    /// Guarded staging file path (`None` once disarmed).
    pub(crate) path: Option<PathBuf>,
}

/// Timeout configuration passed to `WinHTTP` session initialization.
#[cfg(windows)]
#[derive(Debug, Clone, Copy)]
pub struct WinHttpTimeouts {
    /// DNS resolution timeout in milliseconds.
    pub resolve_ms: i32,
    /// TCP/TLS connection timeout in milliseconds.
    pub connect_ms: i32,
    /// HTTP request send timeout in milliseconds.
    pub send_ms: i32,
    /// HTTP response receive timeout in milliseconds.
    pub receive_ms: i32,
}
