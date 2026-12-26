/// Current launcher version embedded at compile time (supports `DH_BUILD_VERSION` override for pre-release builds, defaulting to `CARGO_PKG_VERSION`).
pub const APP_VERSION: &str = env!("DH_APP_VERSION");
/// Public GitHub URL of the repository license file.
pub const APP_LICENSE_URL: &str = "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/LICENSE";
/// Public URL of the official Japanese Dread Hunger guide Wiki.
pub const APP_WIKI_URL: &str = "https://dh.asashishi.com/";
/// Full repository license text embedded at compile time for the offline modal.
pub const APP_LICENSE_TEXT: &str = include_str!("../../../../LICENSE");
/// Tauri window label for the main client launcher window.
pub const MAIN_WINDOW_LABEL: &str = "main";
/// Main window title used both in the UI and when focusing an existing launcher instance.
pub const MAIN_WINDOW_TITLE: &str = "DH_ClientLauncher — クライアントランチャー";
/// Maximum structured log events retained in the reload-resilient backend ring buffer.
pub const MAX_BUFFERED_LOGS: usize = 600;
/// Polling interval (ms) for checking whether a tracked game process has exited.
pub const PROCESS_POLL_INTERVAL_MS: u64 = 600;
/// Relative log path passed to the injector for client runtime patch output.
pub const CLIENT_PATCH_LOG_RELATIVE_PATH: &str = "./client_patch_runtime.log";
/// Timeout (seconds) waiting for OEP injection initialization before aborting launch.
pub const CLIENT_INIT_TIMEOUT_SECS: u64 = 30;

/// Steam `AppID` for Dread Hunger (`1418630`) passed to the child process environment.
pub const DREAD_HUNGER_STEAM_APP_ID: &str = "1418630";
/// Environment variable name read by `steam_api64.dll` for the Steam application ID.
pub const ENV_STEAM_APP_ID: &str = "SteamAppId";
/// Environment variable name read by `steam_api64.dll` for the Steam game ID.
pub const ENV_STEAM_GAME_ID: &str = "SteamGameId";

/// Win32 named mutex enforcing a single active `DH_ClientLauncher` process.
pub const CLIENT_APP_INSTANCE_MUTEX_NAME: &str = r"Local\DH_ClientLauncher_AppInstance";
/// Win32 named mutex serializing concurrent game launch attempts across processes.
pub const CLIENT_LAUNCH_MUTEX_NAME: &str = r"Local\DH_ClientLauncher_LaunchGuard";
/// Maximum wait duration (ms) when attempting to acquire the launch guard mutex.
pub const LAUNCH_MUTEX_WAIT_MS: u32 = 250;
/// Maximum UTF-16 code units buffered when reading top-level window titles via Win32.
pub const MAX_WINDOW_TITLE_UTF16: usize = 512;
/// Known Dread Hunger client executable filenames checked during single-instance detection.
pub const KNOWN_GAME_EXE_NAMES: &[&str] = &["DreadHunger-Win64-Shipping.exe", "DreadHunger.exe"];
