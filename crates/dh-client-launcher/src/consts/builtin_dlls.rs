include!(concat!(env!("OUT_DIR"), "/builtin_dlls_meta.rs"));

pub const EMBEDDED_EOS_FIX_ZST: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/eos_fix.dll.zst"));
pub const EMBEDDED_CLIENT_CONSOLE_ZST: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/client_console.dll.zst"));
pub const EMBEDDED_VOICE_CLIENT_ZST: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/dh_voice_client.dll.zst"));

pub const BUILTIN_CACHE_APP_DIR: &str = "DH_TOOL_JA_ClientLauncher";
pub const BUILTIN_CACHE_SUBDIR: &str = "builtin_dlls";
pub const BUILTIN_CACHE_FALLBACK_DIR: &str = ".dh_client_cache";

pub const BUILTIN_EOS_FIX_FILE_NAME: &str = "eos_fix.dll";
pub const BUILTIN_CLIENT_CONSOLE_FILE_NAME: &str = "client_console.dll";
pub const BUILTIN_VOICE_CLIENT_FILE_NAME: &str = "dh_voice_client.dll";

pub const BUILTIN_EOS_FIX_SUBDIR_PREFIX: &str = "eos_fix_";
pub const BUILTIN_CLIENT_CONSOLE_SUBDIR_PREFIX: &str = "client_console_";
pub const BUILTIN_VOICE_SUBDIR_PREFIX: &str = "voice_chat_";

pub const BUILTIN_EOS_FIX_ID: &str = "eos_fix";
pub const BUILTIN_CLIENT_CONSOLE_ID: &str = "client_console";
pub const BUILTIN_VOICE_ID: &str = "voice_chat";

pub const BUILTIN_EOS_FIX_LABEL: &str = "EOS修復 (公式再接続の不具合修正)";
pub const BUILTIN_CLIENT_CONSOLE_LABEL: &str = "UEデバッグコンソール (~/F10 で喚起)";
pub const BUILTIN_VOICE_LABEL: &str = "自有音声クライアント (音声チャット)";
pub const SHA256_READ_BUFFER_SIZE: usize = 8_192;
pub const SHA256_SHORT_PREFIX_LEN: usize = 12;
