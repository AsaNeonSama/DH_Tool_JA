use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use dh_gadget_injector::ActiveInjectionSession;
use dh_updater::UpdateCheckResult;
use serde::{Deserialize, Serialize};

use crate::structs::builtin_dlls::BuiltinDllMeta;
use crate::structs::config::{BaseDirResolution, FileStatuses, LauncherConfig};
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
    /// Updated process snapshot after reconciliation.
    pub snapshot: ProcessSnapshot,
    /// `(generation, external_pid)` requiring a newly spawned exit watcher, if any.
    pub watch_target: Option<(u64, u32)>,
    /// Whether the snapshot transitioned and should be emitted to the UI.
    pub changed: bool,
}

/// Internal outcome of terminating a tracked game process under the state mutex.
pub(crate) enum TerminatePreparation {
    /// Target process was terminated and state was advanced.
    Terminated {
        /// Terminated OS process ID.
        pid: u32,
        /// Owned injection session to detach asynchronously outside the mutex.
        session: Option<Box<ActiveInjectionSession>>,
        /// Updated exited process snapshot to emit to the UI.
        snapshot: ProcessSnapshot,
    },
    /// Termination could not proceed or failed.
    Failed {
        /// Optional reconciled snapshot when an external PID had already exited.
        updated_snapshot: Option<ProcessSnapshot>,
        /// Localized Japanese error description.
        error: String,
    },
}

/// RAII wrapper around an owned Win32 kernel `HANDLE` (`0` and `-1` treated as invalid/empty)
/// that calls `CloseHandle` exactly once on drop.
pub struct OwnedWin32Handle {
    /// Raw Win32 handle value (`0` or `-1` denotes invalid/closed).
    pub(crate) raw: isize,
}

/// RAII wrapper around an owned Win32 named mutex handle on its acquiring OS thread.
/// Calls `ReleaseMutex` when ownership was acquired before closing the handle on drop.
pub struct OwnedWin32Mutex {
    /// Owned Win32 mutex kernel handle.
    pub(crate) handle: OwnedWin32Handle,
    /// Whether this thread currently holds ownership and must call `ReleaseMutex`.
    pub(crate) owned: bool,
}

/// RAII guard for temporary files written during atomic staging/saving; removes the temporary
/// path on drop unless explicitly disarmed after a successful rename.
pub struct TempFileGuard {
    /// Guarded temporary path (`None` once disarmed).
    pub(crate) path: Option<PathBuf>,
}

/// State passed to the Win32 `EnumWindows` callback when locating an existing launcher window.
#[cfg(windows)]
pub struct WindowSearchState<'a> {
    /// Target UTF-16 window title slice to match verbatim.
    pub(crate) target_title: &'a [u16],
    /// Current process PID excluded from matches.
    pub(crate) self_pid: u32,
    /// First matching visible top-level `HWND` stored as `isize`.
    pub(crate) visible_match: isize,
    /// First matching hidden top-level `HWND` fallback stored as `isize`.
    pub(crate) fallback_match: isize,
}

/// RAII rollback guard for an in-flight game launch slot (`TrackedProcess::launching = true`).
/// If dropped while still armed (e.g. on early return or panic), resets `launching = false`
/// and restores `ProcessLifecycle::Idle` when the recorded generation still matches.
pub struct LaunchSlotGuard {
    /// Shared tracked process mutex.
    pub(crate) tracked: Arc<Mutex<TrackedProcess>>,
    /// Launch slot generation claimed by this guard.
    pub(crate) generation: u64,
    /// Mode label restored on rollback.
    pub(crate) mode_label: String,
    /// Whether rollback remains active on drop.
    pub(crate) armed: bool,
}

/// RAII owner of the OS-wide single-instance application mutex (`Local\DH_ClientLauncher_AppInstance`).
/// Kept alive for the entire lifetime of `run()` so a second launcher process exits immediately.
pub struct AppInstanceGuard {
    /// Held Win32 named mutex handle kept open until launcher shutdown or self-update handoff.
    pub(crate) _handle: OwnedWin32Handle,
}

/// RAII owner of a Windows named mutex acquired on a dedicated owning OS thread so the lock can
/// safely be held across Tokio `.await` points without violating Win32 mutex thread affinity.
pub struct NamedMutexGuard {
    /// Channel signaling the owning OS thread to release the Win32 mutex.
    pub(crate) release_tx: Option<SyncSender<()>>,
    /// Join handle of the dedicated owning OS thread.
    pub(crate) owner_thread: Option<JoinHandle<()>>,
}

/// Active process tracking guard owned by [`AppState`].
#[derive(Default)]
pub struct TrackedProcess {
    /// Monotonic generation counter invalidating stale watchers and rollback guards.
    pub generation: u64,
    /// `true` while a launch/injection sequence is actively in flight.
    pub launching: bool,
    /// Latest serializable process status snapshot.
    pub snapshot: ProcessSnapshot,
    /// Active launcher-owned OEP injection session, if running.
    pub session: Option<ActiveInjectionSession>,
    /// Observed PID of an externally launched Dread Hunger process, if any.
    pub external_pid: Option<u32>,
}

/// Shared Tauri application state for configuration, buffered logs, active downloads, self-updates, and game process tracking.
pub struct AppState {
    /// Resolved portable base directory for relative path resolution and config persistence.
    pub base_dir: PathBuf,
    /// Startup directory resolution inputs (`initial_cwd`, `current_exe`, `base_dir`) for diagnostics.
    pub base_resolution: BaseDirResolution,
    /// Mutable active launcher configuration synchronized with the UI.
    pub config: Mutex<LauncherConfig>,
    /// Active game process tracking and single-instance launch slot state.
    pub tracked: Arc<Mutex<TrackedProcess>>,
    /// Bounded reload-resilient structured log ring buffer.
    pub logs: LogBuffer,
    /// Registry of active Cloudflare R2 PAK MOD downloads and their cancel flags.
    pub pak_downloads: ActivePakDownloads,
    /// Held OS-wide single-instance mutex guard (released right before self-update restart).
    pub instance_guard: Mutex<Option<AppInstanceGuard>>,
    /// Most recently checked GitHub Releases (official + pre-release) ready for user-selected self-update.
    pub pending_update: Mutex<Option<UpdateCheckResult>>,
    /// Cancellation flag slot for an in-flight launcher self-update.
    pub update_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// Cancellation flag slot for an in-flight Steam startup/login wait prior to game spawn.
    pub launch_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

/// RAII guard clearing the active self-update cancellation slot upon completion or early exit.
pub struct ActiveUpdateSlotGuard {
    /// Shared self-update cancellation slot cleared on drop.
    pub(crate) slot: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

/// RAII guard clearing the active Steam-wait cancellation slot upon completion, cancel, or unwind.
pub struct ActiveLaunchCancelGuard {
    /// Shared Steam-wait cancellation slot cleared on drop.
    pub(crate) slot: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

/// Full launcher state payload sent to the frontend UI on startup, reload, or config update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherStateResponse {
    /// Current persisted/draft launcher configuration.
    pub config: LauncherConfig,
    /// Live existence check for the configured client executable.
    pub statuses: FileStatuses,
    /// Live reconciled game process status snapshot.
    pub process: ProcessSnapshot,
    /// Buffered structured launcher logs for UI hydration.
    pub logs: Vec<LauncherLogEvent>,
    /// Read-only metadata catalog of the 3 embedded built-in client DLLs.
    pub builtin_meta: Vec<BuiltinDllMeta>,
    /// Optional PAK MOD overview (populated asynchronously via `get_pak_mods_status`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pak_mods: Option<PakModsOverview>,
    /// Repository license URL.
    pub license_url: String,
    /// Official Japanese guide Wiki URL.
    pub wiki_url: String,
    /// Current launcher semantic version string.
    pub version: String,
}
