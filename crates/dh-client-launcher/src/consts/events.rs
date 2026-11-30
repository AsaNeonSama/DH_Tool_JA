/// Tauri event channel delivering structured log lines to the frontend.
pub const EVENT_LAUNCHER_LOG: &str = "launcher://log";
/// Tauri event channel delivering live game process status snapshots.
pub const EVENT_LAUNCHER_STATUS: &str = "launcher://status";
/// Tauri event channel delivering live Cloudflare R2 PAK MOD download progress.
pub const EVENT_PAK_MOD_PROGRESS: &str = "launcher://pak-mod-progress";
/// Tauri event channel delivering launcher self-update progress snapshots.
pub const EVENT_APP_UPDATE_PROGRESS: &str = "launcher://update-progress";

/// Informational log level badge.
pub const LEVEL_INFO: &str = "INFO";
/// Success log level badge.
pub const LEVEL_OK: &str = "OK";
/// Warning log level badge.
pub const LEVEL_WARN: &str = "WARN";
/// Error log level badge.
pub const LEVEL_ERR: &str = "ERR";

/// Log category tag for launcher system lifecycle events.
pub const CATEGORY_SYS: &str = "SYS";
/// Log category tag for OEP DLL extraction and injection events.
pub const CATEGORY_DLL: &str = "DLL";
/// Log category tag for Frida JS script injection events.
pub const CATEGORY_JS: &str = "JS";
/// Log category tag for managed PAK MOD and companion DLL events.
pub const CATEGORY_PAK: &str = "PAK";
/// Log category tag for tracked game process lifecycle events.
pub const CATEGORY_PROC: &str = "PROC";
