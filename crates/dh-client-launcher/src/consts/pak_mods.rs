include!(concat!(env!("OUT_DIR"), "/pak_sig_meta.rs"));

/// Compile-time embedded official UE4 `.sig` payload (raw or zstd-compressed per [`OFFICIAL_SIG_IS_COMPRESSED`]).
pub const EMBEDDED_OFFICIAL_BASE_SIG_BYTES: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/official_base.sig.bin"));

/// Compile-time embedded JSON manifest describing managed client PAK MODs.
pub const EMBEDDED_PAK_MANIFEST_JSON: &str = include_str!("../../pak_manifest.json");

/// Verified SHA-512 digest of the official vanilla `DreadHunger-WindowsNoEditor.sig`.
pub const OFFICIAL_BASE_SIG_SHA512: &str = "5118022f304a23c1cb6d24d1be5703cdb32e9b843e9d997baf0ef722e71cb84b94004b380a65ef503797d732d9dc093575c05176f87f8b235b3fae8062665a3b";

/// Isolated subdirectory under `DreadHunger\Content\Paks\` owned exclusively by `DH_TOOL_JA_ClientLauncher`.
pub const MANAGED_PAK_MODS_DIR_NAME: &str = "~dh_tool_mods";

/// Relative directory segments from `<GameRoot>` to UE4's `Paks` directory.
pub const PAKS_RELATIVE_SUBPATH: [&str; 3] = ["DreadHunger", "Content", "Paks"];

/// Expected extension for UE4 client `.pak` archives.
pub const PAK_FILE_EXTENSION: &str = "pak";

/// Expected extension for UE4 `.sig` signature files.
pub const SIG_FILE_EXTENSION: &str = "sig";

/// Temporary suffix appended to `.pak` files while streaming downloads.
pub const PART_FILE_SUFFIX: &str = ".part";

/// Expected hexadecimal length of a SHA-512 digest.
pub const SHA512_HEX_LEN: usize = 128;

/// Streaming buffer size (64 KiB) used for disk SHA-512 hashing and HTTP downloads.
pub const PAK_STREAM_BUFFER_SIZE: usize = 65_536;

/// Canonical Google Drive direct-download endpoint base URL.
pub const GDRIVE_DOWNLOAD_BASE_URL: &str = "https://drive.usercontent.google.com/download";

/// User-Agent header reported by the `WinHTTP` client downloader.
pub const WINHTTP_USER_AGENT: &str = "DH_TOOL_JA_ClientLauncher/2.1";

/// Maximum HTTPS redirect hops followed during a single PAK download.
pub const MAX_HTTP_REDIRECTS: usize = 10;

/// Maximum Google Drive HTML virus-scan interstitial confirmations followed per download.
pub const MAX_INTERSTITIAL_HOPS: usize = 2;

/// Upper bound (512 KiB) for buffering a Google Drive HTML interstitial response body.
pub const MAX_HTML_INTERSTITIAL_BYTES: usize = 524_288;

/// Upper bound (4 GiB) for a single downloaded `.pak` file.
pub const MAX_PAK_DOWNLOAD_BYTES: u64 = 4_294_967_296;

/// Maximum ancestor levels inspected when resolving `<GameRoot>` from the configured `.exe`.
pub const MAX_GAME_ROOT_ANCESTOR_DEPTH: usize = 4;

/// Minimum length accepted for a Google Drive file identifier.
pub const MIN_GDRIVE_ID_LEN: usize = 10;

/// Maximum length accepted for a Google Drive file identifier.
pub const MAX_GDRIVE_ID_LEN: usize = 128;

/// `WinHTTP` DNS resolution timeout in milliseconds.
pub const WINHTTP_RESOLVE_TIMEOUT_MS: i32 = 15_000;

/// `WinHTTP` TCP/TLS connection timeout in milliseconds.
pub const WINHTTP_CONNECT_TIMEOUT_MS: i32 = 20_000;

/// `WinHTTP` request send timeout in milliseconds.
pub const WINHTTP_SEND_TIMEOUT_MS: i32 = 30_000;

/// `WinHTTP` response receive timeout in milliseconds.
pub const WINHTTP_RECEIVE_TIMEOUT_MS: i32 = 60_000;

/// Minimum interval (ms) between throttled download progress events emitted to the UI.
pub const PROGRESS_EMIT_INTERVAL_MS: u64 = 120;

/// Minimum transferred byte delta triggering an early progress event even within the throttle window.
pub const PROGRESS_EMIT_MIN_BYTES: u64 = 262_144;
