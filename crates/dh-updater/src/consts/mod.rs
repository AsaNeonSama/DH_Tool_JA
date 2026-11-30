/// GitHub API endpoint returning the latest official (non-draft, non-prerelease) release.
pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/AsaNeonSama/DH_Tool_JA/releases/latest";

/// Asset filename published in GitHub Releases for the client launcher.
pub const CLIENT_LAUNCHER_ASSET_NAME: &str = "DH_ClientLauncher.exe";

/// Asset filename published in GitHub Releases for the server launcher.
pub const SERVER_LAUNCHER_ASSET_NAME: &str = "DH_ServerLauncher.exe";

/// HTTP `User-Agent` header sent to GitHub API and asset download endpoints.
pub const UPDATER_USER_AGENT: &str = "DH_Tool_JA-Updater/2.1";

/// Additional headers sent when querying the GitHub Releases REST API.
pub const GITHUB_API_EXTRA_HEADERS: &str =
    "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";

/// Maximum allowed HTTPS redirects when downloading a GitHub Release asset.
pub const MAX_UPDATE_REDIRECTS: usize = 8;

/// Maximum JSON response body size accepted from GitHub Releases API (2 MiB).
pub const MAX_RELEASE_JSON_BYTES: usize = 2 * 1024 * 1024;

/// Maximum binary `.exe` asset size accepted during launcher self-update (128 MiB).
pub const MAX_UPDATER_ASSET_BYTES: u64 = 128 * 1024 * 1024;

/// Maximum characters kept for release notes displayed inside the update dialog.
pub const MAX_RELEASE_NOTES_CHARS: usize = 4_096;

/// Streaming read chunk size for `WinHTTP` downloads (64 KiB).
pub const UPDATER_STREAM_BUFFER_SIZE: usize = 64 * 1024;

/// Minimum elapsed time between emitted download progress callbacks (ms).
pub const PROGRESS_EMIT_INTERVAL_MS: u64 = 120;

/// Minimum transferred bytes required to force a progress callback emit (256 KiB).
pub const PROGRESS_EMIT_MIN_BYTES: u64 = 256 * 1024;

/// `WinHTTP` DNS resolve timeout for quick non-blocking update check (ms).
pub const CHECK_RESOLVE_TIMEOUT_MS: i32 = 5_000;

/// `WinHTTP` connect timeout for update check (ms).
pub const CHECK_CONNECT_TIMEOUT_MS: i32 = 6_000;

/// `WinHTTP` send timeout for update check (ms).
pub const CHECK_SEND_TIMEOUT_MS: i32 = 6_000;

/// `WinHTTP` receive timeout for update check (ms).
pub const CHECK_RECEIVE_TIMEOUT_MS: i32 = 8_000;

/// `WinHTTP` DNS resolve timeout for binary download (ms).
pub const DOWNLOAD_RESOLVE_TIMEOUT_MS: i32 = 15_000;

/// `WinHTTP` connect timeout for binary download (ms).
pub const DOWNLOAD_CONNECT_TIMEOUT_MS: i32 = 15_000;

/// `WinHTTP` send timeout for binary download (ms).
pub const DOWNLOAD_SEND_TIMEOUT_MS: i32 = 30_000;

/// `WinHTTP` receive timeout for binary download (ms).
pub const DOWNLOAD_RECEIVE_TIMEOUT_MS: i32 = 60_000;

/// Suffix appended to the current executable path when staging a downloaded update.
pub const UPDATE_TEMP_SUFFIX: &str = ".update.tmp";

/// Suffix appended to the replaced executable path before cleanup on the next launch.
pub const UPDATE_BACKUP_SUFFIX: &str = ".old";

/// DOS MZ magic bytes required at offset 0 of a Windows PE executable.
pub const PE_DOS_MAGIC: [u8; 2] = *b"MZ";

/// PE signature bytes required at `e_lfanew`.
pub const PE_NT_SIGNATURE: [u8; 4] = *b"PE\0\0";

/// `IMAGE_FILE_MACHINE_AMD64` value verifying a 64-bit Windows executable.
pub const PE_MACHINE_AMD64: u16 = 0x8664;

/// Minimum bytes required to inspect a Windows PE DOS + COFF header.
pub const MIN_PE_HEADER_BYTES: usize = 64;

/// Expected SHA-256 hex digest length in ASCII characters.
pub const SHA256_HEX_LEN: usize = 64;
