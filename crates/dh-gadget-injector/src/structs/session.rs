//! Launch request, runtime event, callback, and active injection session structs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use dh_win32::{JobObject, SpawnedProcess};

use crate::structs::cache::RoundTempDir;
use crate::structs::log_channel::LogServerHandle;
use crate::structs::oep_inject::InjectedStubInfo;

/// Single MOD script entry to be aggregated into the per-round Gadget bundle.
#[derive(Debug, Clone)]
pub struct PatchMod {
    /// Stable internal identifier for the MOD script.
    pub id: String,
    /// Script filename reported in logs and handshake events.
    pub file_name: String,
    /// Human-readable display label for launcher UIs.
    pub label: String,
    /// Raw UTF-8 JavaScript source code of the MOD.
    pub source: String,
}

/// Severity level for runtime JS logs emitted by injected MOD scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    /// Informational message (`console.log`, `console.info`, `console.debug`, `send`).
    Info,
    /// Warning message (`console.warn`).
    Warn,
    /// Error message (`console.error` or uncaught MOD initialization stack trace).
    Error,
}

/// Real-time lifecycle and log events streamed from Frida Gadget over the loopback NDJSON channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InjectorEvent {
    /// A single MOD script finished top-level execution without throwing.
    ModLoaded {
        /// Filename of the loaded MOD script.
        file_name: String,
    },
    /// Runtime log emitted by an injected script.
    Log {
        /// Parsed severity level.
        level: LogLevel,
        /// Source script filename (or `"bundle"`).
        file_name: String,
        /// Formatted log text.
        message: String,
    },
    /// All MOD scripts initialized cleanly.
    InitOk,
    /// A MOD script threw an exception during startup.
    InitError {
        /// Filename of the failing MOD script.
        file_name: String,
        /// Exception message captured by `QuickJS`.
        message: String,
    },
    /// Authenticated loopback log stream closed by the remote process.
    ChannelClosed,
}

/// Callback invoked asynchronously whenever the Gadget bundle streams a status or log event.
pub type EventCallback = Arc<dyn Fn(InjectorEvent) + Send + Sync>;

/// Result of early-injecting a single DLL via `LoadLibraryW` inside the OEP bootstrap stub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DllLoadResult {
    /// Normalized absolute path of the injected DLL.
    pub path: PathBuf,
    /// Non-zero remote `HMODULE` returned by `LoadLibraryW`, or `None` if `LoadLibraryW` returned `NULL`.
    pub module_handle: Option<u64>,
}

/// Real-time per-DLL early-injection event emitted as the OEP stub completes each `LoadLibraryW`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DllInjectionEvent {
    /// `LoadLibraryW` succeeded and returned a non-null `HMODULE`.
    Loaded {
        /// Zero-based index within `InjectLaunchRequest::dlls`.
        index: usize,
        /// Total number of user DLLs scheduled.
        total: usize,
        /// Normalized absolute path of the loaded DLL.
        path: PathBuf,
        /// Non-zero remote `HMODULE` handle.
        module_handle: u64,
    },
    /// `LoadLibraryW` returned `NULL` for this DLL.
    Failed {
        /// Zero-based index within `InjectLaunchRequest::dlls`.
        index: usize,
        /// Total number of user DLLs scheduled.
        total: usize,
        /// Normalized absolute path of the DLL that failed to load.
        path: PathBuf,
    },
}

/// Callback invoked as each user-configured DLL finishes loading in the target process at OEP.
pub type DllEventCallback = Arc<dyn Fn(DllInjectionEvent) + Send + Sync>;

/// Parameters for spawning a target executable in suspended state, optionally early-injecting
/// an ordered list of DLLs and/or Frida Gadget JS MODs at OEP, and tracking the active session.
#[derive(Clone)]
pub struct InjectLaunchRequest {
    /// Path to the target x64 Windows executable to spawn.
    pub exe_path: PathBuf,
    /// Command-line arguments passed to the target process.
    pub args: Vec<String>,
    /// Optional working directory for the target process.
    pub cwd: Option<PathBuf>,
    /// Optional per-child environment variable overrides (`(key, value)`).
    pub env_overrides: Vec<(String, String)>,
    /// Ordered list of native DLLs to load at OEP before optional `gadget.dll`.
    pub dlls: Vec<PathBuf>,
    /// Ordered list of Frida JS MOD scripts to bundle and run inside Frida Gadget.
    pub mods: Vec<PatchMod>,
    /// Placeholder token substitutions applied to each MOD script source.
    pub tokens: HashMap<String, String>,
    /// Fallback log path embedded in `bundle.js` when loopback TCP is unreachable.
    pub patch_log_path: PathBuf,
    /// Logical match round identifier used to name the per-round staging directory.
    pub round: u64,
    /// Maximum duration to wait for OEP DLL loading and/or `INIT_OK` handshake.
    pub init_timeout: Duration,
    /// Optional override for the Frida Gadget cache root directory.
    pub cache_dir_override: Option<PathBuf>,
    /// When `true`, spawns with `CREATE_NEW_CONSOLE`; when `false`, spawns GUI-style without console.
    pub create_console: bool,
    /// When `true`, assigns the child to a kill-on-close Win32 Job Object.
    pub attach_job_object: bool,
    /// When `true`, treats any `LoadLibraryW == NULL` user DLL result as a fatal launch error.
    pub fail_on_dll_load_error: bool,
    /// Optional callback receiving real-time Frida Gadget log and handshake events.
    pub on_event: Option<EventCallback>,
    /// Optional callback receiving per-DLL OEP load progress events.
    pub on_dll_event: Option<DllEventCallback>,
}

/// Internal grouped parameters for OEP DLL/JS completion waiters.
pub(crate) struct DllWaitConfig<'a> {
    /// Normalized absolute user DLL paths corresponding to slots `0..user_dlls.len()`.
    pub(crate) user_dlls: &'a [PathBuf],
    /// Maximum wait duration before returning `InjectorError::InitTimeout`.
    pub(crate) init_timeout: Duration,
    /// Whether any failed (`NULL`) user DLL aborts the launch with `InjectorError::DllLoadFailed`.
    pub(crate) fail_on_dll_load_error: bool,
    /// Optional per-DLL progress callback.
    pub(crate) on_dll_event: Option<&'a DllEventCallback>,
}

/// Owns the spawned target process handle, optional kill-on-close Job Object, optional loopback
/// NDJSON log server, optional per-round Gadget staging directory, and DLL load results.
///
/// When `attach_job_object` was `true` (server default), dropping this session closes the
/// Job Object (immediately terminating the child process if still running) and removes the
/// per-round staging directory.
/// When `attach_job_object` was `false` (GUI client default), dropping or detaching this session
/// leaves the running process alive.
#[derive(Debug)]
pub struct ActiveInjectionSession {
    /// OS process identifier (PID) of the launched target process.
    pub(crate) pid: u32,
    /// Owned process and primary thread handles (`None` after cleanup/detach).
    pub(crate) process: Option<SpawnedProcess>,
    // Field order matters for Rust Drop: drop JobObject BEFORE RoundTempDir so Windows
    // terminates the child and releases the file lock on gadget.dll before dir removal.
    /// Active loopback NDJSON log server handle, if JS injection was enabled.
    pub(crate) log_server: Option<LogServerHandle>,
    /// Optional kill-on-close Job Object managing the child process lifetime.
    pub(crate) job: Option<JobObject>,
    /// Optional per-round Frida Gadget staging directory removed on drop unless disarmed.
    pub(crate) round_dir: Option<RoundTempDir>,
    /// Remote OEP stub address and backup metadata (zeroed for plain launches).
    pub(crate) stub_info: InjectedStubInfo,
    /// Ordered `LoadLibraryW` outcomes for all user-configured DLLs.
    pub(crate) dll_results: Vec<DllLoadResult>,
}
