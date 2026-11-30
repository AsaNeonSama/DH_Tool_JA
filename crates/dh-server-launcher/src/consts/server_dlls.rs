use std::sync::atomic::AtomicU64;

include!(concat!(env!("OUT_DIR"), "/builtin_server_dlls.rs"));

/// Monotonic sequence counter for unique temporary probe and extraction filenames.
pub(crate) static WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Embedded zstd-compressed payload for the server proximity voice relay DLL (`dh_voice_server.dll`).
pub const EMBEDDED_VOICE_SERVER_DLL_ZST: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/dh_voice_server.dll.zst"));

/// Authentic extracted DLL filename for the server proximity voice relay.
pub const VOICE_SERVER_DLL_FILE_NAME: &str = "dh_voice_server.dll";
/// Cache subdirectory prefix isolating versioned voice server DLL extractions.
pub const VOICE_SERVER_DLL_SUBDIR_PREFIX: &str = "voice_server_";
/// Top-level application directory name under `%LOCALAPPDATA%` / `%TEMP%` for extracted server DLLs.
pub const SERVER_DLL_CACHE_APP_DIR: &str = "DH_Tool_JA";
/// Subdirectory storing extracted server OEP DLLs.
pub const SERVER_DLL_CACHE_SUBDIR: &str = "server_dlls";
/// Fallback cache directory relative to the server launcher working directory.
pub const SERVER_DLL_CACHE_FALLBACK_DIR: &str = ".dh_cache";
/// Streaming read buffer size (bytes) used when computing file SHA-256 digests.
pub const SHA256_READ_BUFFER_SIZE: usize = 8192;
