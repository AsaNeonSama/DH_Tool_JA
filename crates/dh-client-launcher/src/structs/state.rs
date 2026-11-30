use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use dh_gadget_injector::ActiveInjectionSession;
use serde::{Deserialize, Serialize};

use crate::structs::builtin_dlls::BuiltinDllMeta;
use crate::structs::config::{FileStatuses, LauncherConfig};
use crate::structs::launcher::{LauncherLogEvent, ProcessSnapshot};
use crate::structs::pak_mods::PakModsOverview;

/// Result sent back from the detached client launch Tokio task.
pub type LaunchOutcome = Result<ProcessSnapshot, String>;

/// Thread-safe bounded ring buffer of structured launcher logs retained across `WebView` reloads.
pub type LogBuffer = Arc<Mutex<VecDeque<LauncherLogEvent>>>;

/// Thread-safe registry of currently active PAK MOD downloads keyed by `mod_id` to their cancel flag.
pub type ActivePakDownloads = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

/// Outcome reported from the dedicated named-mutex acquisition thread.
pub type MutexAcquireOutcome = Result<bool, String>;

/// Result of reconciling tracked launcher state against an observed OS-wide game process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileOutcome {
    pub snapshot: ProcessSnapshot,
    pub watch_target: Option<(u64, u32)>,
    pub changed: bool,
}

/// Internal outcome of terminating a tracked game process under the state mutex.
pub(crate) enum TerminatePreparation {
    Terminated {
        pid: u32,
        session: Option<Box<ActiveInjectionSession>>,
        snapshot: ProcessSnapshot,
    },
    Failed {
        updated_snapshot: Option<ProcessSnapshot>,
        error: String,
    },
}

/// RAII wrapper around an owned Win32 kernel `HANDLE` (`0` and `-1` treated as invalid/empty)
/// that calls `CloseHandle` exactly once on drop.
pub struct OwnedWin32Handle {
    pub(crate) raw: isize,
}

/// RAII wrapper around an owned Win32 named mutex handle on its acquiring OS thread.
/// Calls `ReleaseMutex` when ownership was acquired before closing the handle on drop.
pub struct OwnedWin32Mutex {
    pub(crate) handle: OwnedWin32Handle,
    pub(crate) owned: bool,
}

/// RAII guard for temporary files written during atomic staging/saving; removes the temporary
/// path on drop unless explicitly disarmed after a successful rename.
pub struct TempFileGuard {
    pub(crate) path: Option<PathBuf>,
}

/// State passed to the Win32 `EnumWindows` callback when locating an existing launcher window.
#[cfg(windows)]
pub struct WindowSearchState<'a> {
    pub(crate) target_title: &'a [u16],
    pub(crate) self_pid: u32,
    pub(crate) visible_match: isize,
    pub(crate) fallback_match: isize,
}

/// RAII rollback guard for an in-flight game launch slot (`TrackedProcess::launching = true`).
/// If dropped while still armed (e.g. on early return or panic), resets `launching = false`
/// and restores `ProcessLifecycle::Idle` when the recorded generation still matches.
pub struct LaunchSlotGuard {
    pub(crate) tracked: Arc<Mutex<TrackedProcess>>,
    pub(crate) generation: u64,
    pub(crate) mode_label: String,
    pub(crate) armed: bool,
}

/// RAII owner of the OS-wide single-instance application mutex (`Local\DH_ClientLauncher_AppInstance`).
/// Kept alive for the entire lifetime of `run()` so a second launcher process exits immediately.
pub struct AppInstanceGuard {
    pub(crate) _handle: OwnedWin32Handle,
}

/// RAII owner of a Windows named mutex acquired on a dedicated owning OS thread so the lock can
/// safely be held across Tokio `.await` points without violating Win32 mutex thread affinity.
pub struct NamedMutexGuard {
    pub(crate) release_tx: Option<SyncSender<()>>,
    pub(crate) owner_thread: Option<JoinHandle<()>>,
}

/// Active process tracking guard owned by [`AppState`].
#[derive(Default)]
pub struct TrackedProcess {
    pub generation: u64,
    pub launching: bool,
    pub snapshot: ProcessSnapshot,
    pub session: Option<ActiveInjectionSession>,
    pub external_pid: Option<u32>,
}

/// Shared Tauri application state for configuration, buffered logs, active downloads, and game process tracking.
pub struct AppState {
    pub base_dir: PathBuf,
    pub config: Mutex<LauncherConfig>,
    pub tracked: Arc<Mutex<TrackedProcess>>,
    pub logs: LogBuffer,
    pub pak_downloads: ActivePakDownloads,
}

/// Full launcher state payload sent to the frontend UI on startup, reload, or config update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherStateResponse {
    pub config: LauncherConfig,
    pub statuses: FileStatuses,
    pub process: ProcessSnapshot,
    pub logs: Vec<LauncherLogEvent>,
    pub builtin_meta: Vec<BuiltinDllMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pak_mods: Option<PakModsOverview>,
    pub license_url: String,
    pub version: String,
}
