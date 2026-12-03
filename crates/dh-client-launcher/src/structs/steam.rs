use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

/// Snapshot of `HKCU\Software\Valve\Steam\ActiveProcess` registry values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamActiveProcessReg {
    /// Active Steam client PID recorded in `ActiveProcess\pid`.
    pub pid: Option<u32>,
    /// Active 32-bit Steam `AccountID` recorded in `ActiveProcess\ActiveUser` (`0` = not logged in).
    pub active_user: Option<u32>,
    /// Path to 64-bit `steamclient64.dll` recorded in `ActiveProcess\SteamClientDll64`.
    pub steam_client_dll64: Option<String>,
}

/// Collected registry and environment hints used to locate `steam.exe`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamInstallHints {
    /// Raw `HKCU\Software\Valve\Steam\SteamExe` value (often forward-slashed).
    pub hkcu_steam_exe: Option<String>,
    /// Raw `HKCU\Software\Valve\Steam\SteamPath` value (often forward-slashed).
    pub hkcu_steam_path: Option<String>,
    /// Raw `HKCU\Software\Valve\Steam\ActiveProcess\SteamClientDll64` value.
    pub active_client_dll64: Option<String>,
    /// Raw `HKLM\SOFTWARE\WOW6432Node\Valve\Steam\InstallPath` value.
    pub hklm_wow64_install_path: Option<String>,
    /// Raw `HKLM\SOFTWARE\Valve\Steam\InstallPath` value.
    pub hklm_install_path: Option<String>,
    /// Value of `%ProgramFiles(x86)%`, if present.
    pub program_files_x86: Option<PathBuf>,
    /// Value of `%ProgramFiles%`, if present.
    pub program_files: Option<PathBuf>,
}

/// Classified readiness state of the local Windows Steam client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamReadiness {
    /// Live `steam.exe` matches `ActiveProcess\pid`, `SteamClientDll64` is non-empty, and `ActiveUser != 0`.
    Ready {
        /// Verified live `steam.exe` process ID.
        pid: u32,
        /// Logged-in 32-bit Steam `AccountID`.
        active_user: u32,
    },
    /// Live `steam.exe` matches `ActiveProcess\pid` with `SteamClientDll64` set, but `ActiveUser == 0`.
    WaitingForLogin {
        /// Verified live `steam.exe` process ID.
        pid: u32,
    },
    /// `steam.exe` is running, but IPC registry values (`pid` / `SteamClientDll64`) are not ready yet.
    Starting {
        /// Observed live `steam.exe` process ID.
        pid: u32,
    },
    /// No live `steam.exe` process is running (any stale registry values are ignored).
    NotRunning,
}

/// Resolved launch strategy for starting the Steam client when not running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SteamLaunchTarget {
    /// Direct path to an existing `steam.exe` binary.
    Executable(PathBuf),
    /// Protocol URI fallback (`steam://open/main`) invoked via `ShellExecuteW`.
    ProtocolUri(&'static str),
}

/// Outcome of ensuring Steam is running and signed in before spawning Dread Hunger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamEnsureOutcome {
    /// Steam was already running and signed in prior to launch (zero wait applied).
    AlreadyReady {
        /// Verified live `steam.exe` process ID.
        pid: u32,
        /// Logged-in 32-bit Steam `AccountID`.
        active_user: u32,
    },
    /// Steam finished starting/signing in and passed the cold-start stabilization check.
    StartedAndReady {
        /// Verified live `steam.exe` process ID.
        pid: u32,
        /// Logged-in 32-bit Steam `AccountID`.
        active_user: u32,
        /// `true` if the launcher itself triggered Steam auto-launch.
        launched_steam: bool,
    },
}

/// Timing parameters controlling Steam readiness polling, timeouts, and cold-start stabilization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SteamWaitConfig {
    /// Delay between readiness polls.
    pub poll_interval: Duration,
    /// Timeout waiting for `steam.exe` to first appear after auto-launch.
    pub process_appear_timeout: Duration,
    /// Maximum total duration waiting for Steam to reach `Ready`.
    pub ready_timeout: Duration,
    /// Post-login stabilization delay applied only on cold-start transitions to `Ready`.
    pub post_login_settle: Duration,
    /// Cancellation polling slice during the post-login stabilization window.
    pub settle_slice: Duration,
    /// Continuous absence grace after `WaitingForLogin` before aborting as user-closed Steam.
    pub early_exit_grace: Duration,
}

/// Serializable Steam readiness classification returned to the `WebView` before launching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SteamStatusKind {
    /// Steam is running and signed in.
    Ready,
    /// Steam is running and IPC is up, but no user is signed in yet.
    WaitingForLogin,
    /// `steam.exe` is starting up or updating and IPC is not yet ready.
    Starting,
    /// No live `steam.exe` process was detected.
    NotRunning,
}

impl SteamStatusKind {
    /// Returns the canonical `snake_case` status identifier matching JSON serialization.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::WaitingForLogin => "waiting_for_login",
            Self::Starting => "starting",
            Self::NotRunning => "not_running",
        }
    }
}

/// IPC payload returned by `check_steam_status` so the `WebView` can prompt before launching Steam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamStatusSnapshot {
    /// Classified Steam readiness state.
    pub status: SteamStatusKind,
    /// Observed live `steam.exe` PID when Steam is running.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

impl From<SteamReadiness> for SteamStatusSnapshot {
    fn from(readiness: SteamReadiness) -> Self {
        match readiness {
            SteamReadiness::Ready { pid, .. } => Self {
                status: SteamStatusKind::Ready,
                pid: Some(pid),
            },
            SteamReadiness::WaitingForLogin { pid } => Self {
                status: SteamStatusKind::WaitingForLogin,
                pid: Some(pid),
            },
            SteamReadiness::Starting { pid } => Self {
                status: SteamStatusKind::Starting,
                pid: Some(pid),
            },
            SteamReadiness::NotRunning => Self {
                status: SteamStatusKind::NotRunning,
                pid: None,
            },
        }
    }
}

/// Request parameters for [`crate::steam::ensure_steam_ready`].
#[derive(Debug, Clone, Copy)]
pub struct SteamEnsureRequest<'a> {
    /// Current launch generation token in `TrackedProcess`.
    pub generation: u64,
    /// Active launcher mode label echoed in `ProcessSnapshot`.
    pub mode_label: &'a str,
    /// Configured `DreadHunger-Win64-Shipping.exe` path used as fallback Steam directory hint.
    pub game_exe_path: &'a Path,
    /// Whether the user explicitly confirmed launching or waiting for Steam.
    pub allow_steam_launch: bool,
}

/// Internal UI phase tracker deduplicating status & log updates during Steam waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SteamWaitPhase {
    /// Launching or waiting for Steam bootstrapper / IPC initialization.
    Booting,
    /// Steam IPC is ready and awaiting user sign-in or Steam Guard approval.
    WaitingForLogin,
    /// Steam sign-in detected; waiting through cold-start stabilization grace.
    Settling,
}
