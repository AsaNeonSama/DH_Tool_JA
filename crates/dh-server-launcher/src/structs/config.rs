use serde::{Deserialize, Serialize};

/// Persistent server launcher configuration saved to `./launcher_config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// Two-port UDP pair `[primary, secondary]` used for dedicated server rounds.
    pub server_ports: [u16; 2],
    /// Whether the supervisor alternates between `server_ports[0]` and `server_ports[1]` on restart.
    pub switch_port_on_restart: bool,
    /// Loopback TCP port (`127.0.0.1`) bound by `default/コンソール連携.js`.
    pub console_patch_port: u16,
    /// Countdown delay in seconds before auto-restarting after a match ends.
    pub restart_wait_seconds: u64,
    /// Default enabled state of the Admin Console auto-broadcast checkbox.
    pub auto_broadcast_default: bool,
    /// Relative or absolute path to the bootstrap server executable.
    pub server_executable: String,
    /// Relative or absolute path to `DreadHungerServer-Win64-Shipping.exe`.
    pub shipping_executable: String,
    /// OS process image name monitored for the dedicated server.
    pub shipping_process_name: String,
}

/// Outcome of loading or creating `./launcher_config.json` on startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLoadOutcome {
    /// Existing configuration file was loaded and parsed successfully.
    Loaded,
    /// No file existed, so a default configuration file was created.
    CreatedDefault,
    /// Creating a default configuration file failed; in-memory defaults are used.
    CreateFailed,
    /// Reading or parsing an existing configuration file failed; defaults are used.
    LoadFailed(String),
}

/// Pair of the resolved [`AppConfig`] and its startup [`ConfigLoadOutcome`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedConfig {
    /// Effective launcher configuration.
    pub config: AppConfig,
    /// Status describing how `config` was obtained.
    pub outcome: ConfigLoadOutcome,
}

/// Result of attempting to locate `DreadHungerServer-Win64-Shipping.exe` automatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoDetectServerResponse {
    /// Detected relative or portable display path when found.
    pub found: Option<String>,
    /// Total number of candidate paths inspected during detection.
    pub checked_count: usize,
}

/// Outcome of loading or creating startup server configuration with automatic executable fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupServerConfigInit {
    /// Loaded or newly created server configuration and outcome status.
    pub loaded: LoadedConfig,
    /// Relative or display executable path discovered by the startup auto-detect fallback, if any.
    pub auto_detected_path: Option<String>,
    /// Whether `launcher_config.json` already existed before startup initialization.
    pub had_existing_config: bool,
}
