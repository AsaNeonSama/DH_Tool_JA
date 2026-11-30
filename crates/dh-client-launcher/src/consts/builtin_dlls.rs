use std::sync::atomic::AtomicU64;

include!(concat!(env!("OUT_DIR"), "/builtin_dlls_meta.rs"));

/// Monotonic sequence counter for collision-free temporary probe and staging filenames.
pub(crate) static WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Embedded zstd-compressed payload for the built-in EOS reconnect fix DLL (`eos_fix.dll`).
pub const EMBEDDED_EOS_FIX_ZST: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/eos_fix.dll.zst"));
/// Embedded zstd-compressed payload for the built-in UE debug console DLL (`client_console.dll`).
pub const EMBEDDED_CLIENT_CONSOLE_ZST: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/client_console.dll.zst"));
/// Embedded zstd-compressed payload for the built-in 3D voice client DLL (`dh_voice_client.dll`).
pub const EMBEDDED_VOICE_CLIENT_ZST: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/dh_voice_client.dll.zst"));

/// Top-level application directory name under `%LOCALAPPDATA%` / `%TEMP%` for extracted DLL caches.
pub const BUILTIN_CACHE_APP_DIR: &str = "DH_ClientLauncher";
/// Subdirectory storing extracted built-in client DLL slots.
pub const BUILTIN_CACHE_SUBDIR: &str = "builtin_dlls";
/// Fallback cache directory relative to the launcher working directory.
pub const BUILTIN_CACHE_FALLBACK_DIR: &str = ".dh_client_cache";

/// Authentic extracted DLL filename for the EOS reconnect fix.
pub const BUILTIN_EOS_FIX_FILE_NAME: &str = "eos_fix.dll";
/// Authentic extracted DLL filename for the UE debug console unlocker.
pub const BUILTIN_CLIENT_CONSOLE_FILE_NAME: &str = "client_console.dll";
/// Authentic extracted DLL filename for the Rust voice client.
pub const BUILTIN_VOICE_CLIENT_FILE_NAME: &str = "dh_voice_client.dll";

/// Cache subdirectory prefix for versioned EOS fix DLL extractions.
pub const BUILTIN_EOS_FIX_SUBDIR_PREFIX: &str = "eos_fix_";
/// Cache subdirectory prefix for versioned UE console DLL extractions.
pub const BUILTIN_CLIENT_CONSOLE_SUBDIR_PREFIX: &str = "client_console_";
/// Cache subdirectory prefix for versioned voice client DLL extractions.
pub const BUILTIN_VOICE_SUBDIR_PREFIX: &str = "voice_chat_";

/// Stable UI/config machine ID for the built-in EOS fix DLL.
pub const BUILTIN_EOS_FIX_ID: &str = "eos_fix";
/// Stable UI/config machine ID for the built-in UE debug console DLL.
pub const BUILTIN_CLIENT_CONSOLE_ID: &str = "client_console";
/// Stable UI/config machine ID for the built-in voice client DLL.
pub const BUILTIN_VOICE_ID: &str = "voice_chat";

/// Localized Japanese UI label for the built-in EOS fix DLL.
pub const BUILTIN_EOS_FIX_LABEL: &str = "EOS修復 (公式再接続の不具合修正)";
/// Localized Japanese UI label for the built-in UE debug console DLL.
pub const BUILTIN_CLIENT_CONSOLE_LABEL: &str = "UEデバッグコンソール (~/F10 で喚起)";
/// Localized Japanese UI label for the built-in voice client DLL.
pub const BUILTIN_VOICE_LABEL: &str = "自有音声クライアント (音声チャット)";
/// Streaming read buffer size (bytes) used when computing file SHA-256 digests.
pub const SHA256_READ_BUFFER_SIZE: usize = 8_192;
/// Number of leading characters kept when formatting short digest prefixes.
pub const SHA256_SHORT_PREFIX_LEN: usize = 12;
