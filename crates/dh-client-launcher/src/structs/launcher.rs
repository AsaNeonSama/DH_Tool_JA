use std::path::PathBuf;

use dh_gadget_injector::PatchMod;
use serde::{Deserialize, Serialize};

use crate::structs::builtin_dlls::BuiltinDllId;

/// Lifecycle state of the game process tracked by the launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProcessLifecycle {
    /// No Dread Hunger client process is currently tracked.
    #[default]
    Idle,
    /// Steam auto-launch or user sign-in readiness check is in progress before spawning the game.
    StartingSteam,
    /// Client process launch and OEP DLL injection are in progress.
    Injecting,
    /// A launched or externally detected game process is running.
    Running,
    /// The previously tracked game process has exited.
    Exited,
}

/// Serializable snapshot of the tracked game process streamed to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSnapshot {
    /// Current process lifecycle state.
    pub status: ProcessLifecycle,
    /// Active or last-tracked OS process ID, if any.
    pub pid: Option<u32>,
    /// Reported OS exit code once the tracked process terminates.
    pub exit_code: Option<u32>,
    /// Localized Japanese launch mode description.
    pub mode_label: String,
    /// Optional localized sub-stage message shown during multi-phase startup (e.g. Steam wait).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_detail: Option<String>,
}

/// Structured real-time log event emitted to the `WebView` over `launcher://log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherLogEvent {
    /// Local wall-clock timestamp formatted as `HH:MM:SS.mmm`.
    pub timestamp: String,
    /// Severity level badge (`INFO`, `OK`, `WARN`, `ERR`).
    pub level: String,
    /// Subsystem category badge (`SYS`, `DLL`, `JS`, `PAK`, `PROC`).
    pub category: String,
    /// Short origin identifier (module or filename).
    pub source: String,
    /// Localized Japanese log message text.
    pub message: String,
}

/// Validated and resolved launch inputs prepared prior to spawning the client process.
#[derive(Debug, Clone)]
pub struct PreparedLaunchInputs {
    /// Resolved path to the verified client executable.
    pub exe_path: PathBuf,
    /// Command-line arguments forwarded to the client executable.
    pub args: Vec<String>,
    /// Ordered enabled built-in DLL identifiers to extract and inject.
    pub builtin_ids: Vec<BuiltinDllId>,
    /// Ordered built-in Frida JS mods (empty when unused).
    pub mods: Vec<PatchMod>,
    /// Child-process environment variable overrides (Steam `AppID` handoff).
    pub env_overrides: Vec<(String, String)>,
    /// Human-readable Japanese launch mode summary.
    pub mode_label: String,
}
