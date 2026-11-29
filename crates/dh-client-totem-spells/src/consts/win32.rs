/// `DllMain` process attach reason constant.
pub const DLL_PROCESS_ATTACH: u32 = 1;
/// Prefix attached to `OutputDebugStringW` diagnostic messages.
pub const LOG_PREFIX: &str = "[dh-client-totem-spells] ";
/// Maximum Windows executable path buffer length used when querying `GetModuleFileNameW`.
pub const MAX_MODULE_PATH_UTF16: usize = 32_768;
