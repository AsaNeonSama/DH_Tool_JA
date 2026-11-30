/// `DllMain` process attach reason constant.
pub const DLL_PROCESS_ATTACH: u32 = 1;
/// Prefix attached to `OutputDebugStringW` diagnostic messages.
pub const LOG_PREFIX: &str = "[dh-client-totem-spells] ";
/// Initial UTF-16 buffer capacity used when querying `GetModuleFileNameW`.
pub const INITIAL_MODULE_PATH_UTF16: usize = 512;
/// Maximum Windows executable path buffer length used when querying `GetModuleFileNameW`.
pub const MAX_MODULE_PATH_UTF16: usize = 32_768;
