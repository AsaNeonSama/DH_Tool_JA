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

/// Parsed semantic version (`MAJOR.MINOR.PATCH`) with optional prerelease identifier.
///
/// Precedence follows `SemVer` 2.0.0: core `(major, minor, patch)` is compared first; for equal
/// core versions, an official stable Release (`prerelease == None`) strictly outranks any
/// Pre-Release (`prerelease == Some(_)`).
#[derive(Debug, Clone)]
pub struct ParsedVersion {
    /// Major version component.
    pub major: u64,
    /// Minor version component.
    pub minor: u64,
    /// Patch version component.
    pub patch: u64,
    /// Optional prerelease suffix after `'-'` (`None` denotes an official stable release).
    pub prerelease: Option<String>,
}

/// Target GitHub Release channel selectable by the user when applying a launcher update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    /// Official stable GitHub Release (`prerelease == false` and stable `X.Y.Z` tag).
    Release,
    /// GitHub Pre-Release (`prerelease == true` or `SemVer` prerelease tag).
    Prerelease,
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

/// Verified metadata for a GitHub Release or Pre-Release candidate carrying the target launcher asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCandidateInfo {
    /// Release channel (`"release"` or `"prerelease"`).
    pub channel: UpdateChannel,
    /// `true` when this candidate is a pre-release build.
    pub is_prerelease: bool,
    /// Original GitHub release tag name (e.g. `"v2.1.1"` or `"v2.1.2-pre.<uuidv7>"`).
    pub tag_name: String,
    /// Normalized semantic version string without leading `'v'`/`'V'`.
    pub version: String,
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
    /// Optional expected lowercase 64-character SHA-256 hex digest reported by GitHub.
    pub sha256: Option<String>,
    /// `true` when this candidate strictly outranks the currently running version.
    pub is_newer_than_current: bool,
    /// `true` when this candidate has the exact same version precedence as the currently running version.
    pub is_same_as_current: bool,
}

/// Result returned to the launcher UI after checking GitHub Releases for both official and pre-release channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    /// Normalized currently running launcher version string.
    pub current_version: String,
    /// `true` when the currently running launcher build is a pre-release version.
    pub current_is_prerelease: bool,
    /// `true` when no strictly higher official stable Release exists (and if none exists on GitHub, current is not a pre-release).
    pub is_current_latest_release: bool,
    /// `true` ONLY when an official stable Release strictly higher than the current version exists.
    /// Pre-releases never trigger automatic startup prompts by themselves.
    pub should_auto_prompt_release: bool,
    /// Highest valid official stable GitHub Release carrying the target executable asset, if any.
    pub latest_release: Option<UpdateCandidateInfo>,
    /// Highest valid GitHub Pre-Release carrying the target executable asset, if any.
    pub latest_prerelease: Option<UpdateCandidateInfo>,
}

/// Internal ranked candidate pairing effective version precedence with its UI metadata during selection.
#[derive(Debug, Clone)]
pub(crate) struct RankedReleaseCandidate {
    /// Effective semantic version used for precedence ordering.
    pub(crate) sort_version: ParsedVersion,
    /// Publication timestamp used as a deterministic tie-breaker when versions match.
    pub(crate) published_at: String,
    /// Candidate metadata DTO surfaced to the frontend when selected.
    pub(crate) info: UpdateCandidateInfo,
}

/// Incremental aggregator tracking the highest official Release and Pre-Release across paginated responses.
#[derive(Debug, Clone)]
pub(crate) struct ReleaseCandidateTracker {
    /// Normalized display string for the currently running launcher version.
    pub(crate) current_version_display: String,
    /// Parsed `SemVer` representation of the currently running launcher version, if valid.
    pub(crate) current_parsed: Option<ParsedVersion>,
    /// `true` when the currently running launcher build is a pre-release version.
    pub(crate) current_is_prerelease: bool,
    /// Best official stable Release candidate discovered so far.
    pub(crate) best_release: Option<RankedReleaseCandidate>,
    /// Best Pre-Release candidate discovered so far.
    pub(crate) best_prerelease: Option<RankedReleaseCandidate>,
}

/// Raw JSON body and optional validated `rel="next"` pagination link returned for a single releases API page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasePageResponse {
    /// Raw JSON array payload for this page (or `"[]"` when no releases exist).
    pub json_body: String,
    /// Validated HTTPS GitHub URL for the next page from the HTTP `Link` header, if any.
    pub next_page_url: Option<String>,
}

/// Classified error returned when fetching a single GitHub Releases API page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleasePageFetchError {
    /// Transient transport or HTTP `5xx` error eligible for same-page retry without consuming page turns.
    Retryable(String),
    /// Non-retryable client, security, rate-limit, or protocol error that aborts pagination immediately.
    Fatal(String),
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

/// RAII wrapper around an owned Win32 process `HANDLE` closed automatically on drop.
#[cfg(windows)]
pub struct OwnedProcessHandle {
    /// Owned process handle opened with `PROCESS_SYNCHRONIZE`.
    pub(crate) raw: windows::Win32::Foundation::HANDLE,
}

/// Result of waiting for a previously running executable process to terminate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessWaitOutcome {
    /// Target process exited (or had already terminated before opening the handle).
    Exited,
    /// Target process did not exit within the configured timeout.
    TimedOut,
    /// Waiting failed due to an OS error or invalid access; caller must not retry.
    Failed,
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
