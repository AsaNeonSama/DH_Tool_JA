/// Win32 `DllMain` notification reason when the DLL is attached to a process.
pub const DLL_PROCESS_ATTACH: u32 = 1;
/// Maximum UTF-16 character buffer length for `GetModuleFileNameW`.
pub const MODULE_PATH_BUFFER_LEN: usize = 1024;
/// Prefix emitted ahead of every `OutputDebugStringW` diagnostic message.
pub const LOG_PREFIX: &str = "[dh-client-console] ";
