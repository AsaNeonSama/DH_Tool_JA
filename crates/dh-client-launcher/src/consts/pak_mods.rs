include!(concat!(env!("OUT_DIR"), "/pak_sig_meta.rs"));

/// Compile-time embedded official UE4 `.sig` payload (raw or zstd-compressed per [`OFFICIAL_SIG_IS_COMPRESSED`]).
pub const EMBEDDED_OFFICIAL_BASE_SIG_BYTES: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/official_base.sig.bin"));

/// Compile-time embedded JSON manifest describing managed client PAK MODs.
pub const EMBEDDED_PAK_MANIFEST_JSON: &str = include_str!("../../pak_manifest.json");

/// Verified SHA-512 digest of the official vanilla `DreadHunger-WindowsNoEditor.sig`.
pub const OFFICIAL_BASE_SIG_SHA512: &str = "5118022f304a23c1cb6d24d1be5703cdb32e9b843e9d997baf0ef722e71cb84b94004b380a65ef503797d732d9dc093575c05176f87f8b235b3fae8062665a3b";

/// Isolated subdirectory under `DreadHunger\Content\Paks\` owned exclusively by `DH_ClientLauncher`.
pub const MANAGED_PAK_MODS_DIR_NAME: &str = "~dh_tool_mods";

/// Relative directory segments from `<GameRoot>` to UE4's `Paks` directory.
pub const PAKS_RELATIVE_SUBPATH: [&str; 3] = ["DreadHunger", "Content", "Paks"];

/// Expected extension for UE4 client `.pak` archives.
pub const PAK_FILE_EXTENSION: &str = "pak";

/// Expected extension for UE4 `.sig` signature files.
pub const SIG_FILE_EXTENSION: &str = "sig";

/// Default file extension used when deriving a same-stem paired preview image for a `.pak`.
pub const DEFAULT_MOD_IMAGE_EXTENSION: &str = "png";

/// Allowed preview image file extensions served alongside `.pak` archives on R2.
pub const ALLOWED_MOD_IMAGE_EXTENSIONS: [&str; 5] = ["png", "webp", "jpg", "jpeg", "avif"];

/// Temporary suffix appended to `.pak` files while streaming downloads.
pub const PART_FILE_SUFFIX: &str = ".part";

/// Expected hexadecimal length of a SHA-512 digest.
pub const SHA512_HEX_LEN: usize = 128;

/// Streaming buffer size (64 KiB) used for disk SHA-512 hashing and HTTP downloads.
pub const PAK_STREAM_BUFFER_SIZE: usize = 65_536;

/// Default Cloudflare R2 public endpoint base URL hosting client PAK MODs and paired preview images.
pub const R2_DEFAULT_BASE_URL: &str = "https://dh.asashishi.jp";

/// User-Agent header reported by the `WinHTTP` client downloader.
pub const WINHTTP_USER_AGENT: &str = "DH_ClientLauncher/2.1";

/// Maximum HTTPS redirect hops followed during a single PAK download.
pub const MAX_HTTP_REDIRECTS: usize = 10;

/// Upper bound (4 GiB) for a single downloaded `.pak` file.
pub const MAX_PAK_DOWNLOAD_BYTES: u64 = 4_294_967_296;

/// Maximum ancestor levels inspected when resolving `<GameRoot>` from the configured `.exe`.
pub const MAX_GAME_ROOT_ANCESTOR_DEPTH: usize = 4;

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

/// Official vanilla UE4 base `.pak` filename skipped during recursive companion MOD scanning.
pub const VANILLA_BASE_PAK_FILENAME: &str = "DreadHunger-WindowsNoEditor.pak";

/// Maximum subdirectory nesting depth traversed under `DreadHunger\Content\Paks\`.
pub const MAX_PAK_SCAN_DEPTH: usize = 16;

/// Maximum number of filesystem entries visited during recursive `Content\Paks\` scanning.
pub const MAX_PAK_SCAN_FILES: usize = 4096;

/// Maximum `.pak` file size (512 MiB) hashed during recursive companion scanning.
pub const MAX_COMPANION_SCAN_PAK_BYTES: u64 = 512 * 1024 * 1024;

/// Windows `FILE_ATTRIBUTE_REPARSE_POINT` mask used to skip NTFS directory junctions and symlinks.
#[cfg(windows)]
pub const WINDOWS_FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
