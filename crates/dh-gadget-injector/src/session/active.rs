//! Launch request constructors, process/stage teardown helpers, and `ActiveInjectionSession` methods.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use dh_win32::{JobObject, SpawnedProcess};

use crate::consts::log_channel::{
    DEFAULT_INIT_TIMEOUT_SECS, DEFAULT_PATCH_LOG_PATH, PROCESS_EXIT_WAIT_MS,
};
use crate::error::Result;
use crate::oep_inject::ProcessInjector;
use crate::structs::cache::RoundTempDir;
use crate::structs::log_channel::LogServerHandle;
use crate::structs::oep_inject::InjectedStubInfo;
use crate::structs::session::{
    ActiveInjectionSession, DllLoadResult, InjectLaunchRequest, LogLevel, PatchMod,
};
use crate::OepStubInjector;

impl LogLevel {
    /// Returns the uppercase ASCII tag (`INFO`, `WARN`, `ERROR`) for this log level.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

impl DllLoadResult {
    /// Returns `true` if `LoadLibraryW` returned a non-null `HMODULE` in the target process.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.module_handle.is_some()
    }
}

impl InjectLaunchRequest {
    /// Creates a request with dedicated-server defaults:
    /// `create_console = true`, `attach_job_object = true`, `init_timeout = 30s`, no extra DLLs.
    #[must_use]
    pub fn new(exe_path: PathBuf, args: Vec<String>, mods: Vec<PatchMod>) -> Self {
        Self {
            exe_path,
            args,
            cwd: None,
            env_overrides: Vec::new(),
            dlls: Vec::new(),
            mods,
            tokens: HashMap::new(),
            patch_log_path: PathBuf::from(DEFAULT_PATCH_LOG_PATH),
            round: 1,
            init_timeout: Duration::from_secs(DEFAULT_INIT_TIMEOUT_SECS),
            cache_dir_override: None,
            create_console: true,
            attach_job_object: true,
            fail_on_dll_load_error: false,
            on_event: None,
            on_dll_event: None,
        }
    }

    /// Creates a request with GUI game-client defaults:
    /// `create_console = false` (no blank black console window),
    /// `attach_job_object = false` (closing the launcher does not kill a running game),
    /// optional ordered `dlls`, optional Frida Gadget `mods`, and `init_timeout = 30s`.
    #[must_use]
    pub fn for_gui_client(
        exe_path: PathBuf,
        args: Vec<String>,
        dlls: Vec<PathBuf>,
        mods: Vec<PatchMod>,
    ) -> Self {
        Self {
            exe_path,
            args,
            cwd: None,
            env_overrides: Vec::new(),
            dlls,
            mods,
            tokens: HashMap::new(),
            patch_log_path: PathBuf::from(DEFAULT_PATCH_LOG_PATH),
            round: 1,
            init_timeout: Duration::from_secs(DEFAULT_INIT_TIMEOUT_SECS),
            cache_dir_override: None,
            create_console: false,
            attach_job_object: false,
            fail_on_dll_load_error: false,
            on_event: None,
            on_dll_event: None,
        }
    }
}

/// Terminates the process (if alive), drops its Job Object, and removes its round dir on a blocking thread.
pub(crate) async fn teardown_process_and_stage(
    process: Option<SpawnedProcess>,
    job: Option<JobObject>,
    round_dir: Option<RoundTempDir>,
    exit_code: u32,
    wait_for_exit: bool,
) {
    let _ = tokio::task::spawn_blocking(move || {
        if let Some(proc_handle) = process {
            if proc_handle.is_alive() {
                let _ = proc_handle.terminate(exit_code);
                if wait_for_exit {
                    let _ = proc_handle.wait_exit(PROCESS_EXIT_WAIT_MS);
                }
            }
            drop(proc_handle);
        }
        // Explicitly drop JobObject before cleaning the staging directory so Windows
        // finishes unmapping `gadget.dll` prior to directory removal.
        drop(job);
        if let Some(mut dir) = round_dir {
            dir.cleanup();
        }
    })
    .await;
}

impl ActiveInjectionSession {
    /// Returns the OS process identifier (PID) of the launched target process.
    #[must_use]
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Returns `true` if the launched target process is still running (`STILL_ACTIVE`).
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.process.as_ref().is_some_and(SpawnedProcess::is_alive)
    }

    /// Returns the per-round Frida Gadget staging directory path, if JS injection was active.
    #[must_use]
    pub fn round_dir(&self) -> Option<&Path> {
        self.round_dir.as_ref().map(RoundTempDir::dir)
    }

    /// Returns metadata describing the remote OEP stub pages (or zeroed placeholder for plain launches).
    #[must_use]
    pub fn stub_info(&self) -> &InjectedStubInfo {
        &self.stub_info
    }

    /// Returns `true` if an OEP bootstrap stub was installed (DLL and/or JS injection),
    /// or `false` for a plain launch.
    #[must_use]
    pub fn has_injected_stub(&self) -> bool {
        self.stub_info.code_page_addr != 0
    }

    /// Ordered `LoadLibraryW` results for all user-configured DLLs (`req.dlls`).
    #[must_use]
    pub fn dll_results(&self) -> &[DllLoadResult] {
        &self.dll_results
    }

    /// Non-blocking check for the target process exit code (`Ok(None)` if still running).
    pub fn try_exit_code(&self) -> Result<Option<u32>> {
        match self.process {
            Some(ref proc_handle) => Ok(proc_handle.wait_exit(0)?),
            None => Ok(None),
        }
    }

    /// Force-terminates the spawned process on demand (e.g., launcher stop button).
    pub fn terminate(&self, exit_code: u32) -> Result<()> {
        match self.process {
            Some(ref proc_handle) => Ok(proc_handle.terminate(exit_code)?),
            None => Ok(()),
        }
    }

    /// Reads the `HMODULE` returned by `LoadLibraryW` for the last injected DLL slot
    /// (`gadget.dll` when JS MODs are active, or the sole DLL for 1-DLL injection).
    #[must_use]
    pub fn loaded_module_handle(&self) -> Option<u64> {
        let proc_handle: &SpawnedProcess = self.process.as_ref()?;
        OepStubInjector.read_loaded_module_handle(proc_handle, &self.stub_info)
    }

    /// Gracefully shuts down the log server, terminates the process if still alive,
    /// releases the Job Object, and removes the per-round temporary directory.
    pub async fn cleanup(mut self) {
        let log_server: Option<LogServerHandle> = self.log_server.take();
        let process: Option<SpawnedProcess> = self.process.take();
        let job: Option<JobObject> = self.job.take();
        let round_dir: Option<RoundTempDir> = self.round_dir.take();
        if let Some(server) = log_server {
            server.shutdown().await;
        }
        teardown_process_and_stage(process, job, round_dir, 0, true).await;
    }

    /// Shuts down the launcher-side log server and closes process handles WITHOUT
    /// terminating the running process (intended for `attach_job_object == false` GUI clients).
    ///
    /// If the process is still running with `gadget.dll` mapped, per-round temp dir removal
    /// is deferred to `sweep_stale_run_dirs` on a future startup instead of stalling on file locks.
    pub async fn detach(mut self) {
        let log_server: Option<LogServerHandle> = self.log_server.take();
        let process: Option<SpawnedProcess> = self.process.take();
        let job: Option<JobObject> = self.job.take();
        let mut round_dir: Option<RoundTempDir> = self.round_dir.take();

        if let Some(server) = log_server {
            server.shutdown().await;
        }

        let keep_alive_detached: bool =
            job.is_none() && process.as_ref().is_some_and(SpawnedProcess::is_alive);
        if keep_alive_detached {
            if let Some(ref mut dir) = round_dir {
                dir.disarm_cleanup();
            }
            drop(process);
            drop(job);
            drop(round_dir);
        } else {
            let _ = tokio::task::spawn_blocking(move || {
                drop(process);
                drop(job);
                if let Some(mut dir) = round_dir {
                    dir.cleanup();
                }
            })
            .await;
        }
    }
}

impl Drop for ActiveInjectionSession {
    /// Disarms blocking temp-dir cleanup if dropping a detached session whose child is still running.
    fn drop(&mut self) {
        // When launched detached (`attach_job_object == false`) and the game is still running,
        // avoid blocking Drop with retries against a locked `gadget.dll`; `sweep_stale_run_dirs`
        // reclaims the directory automatically on a subsequent launcher run.
        if self.job.is_none() && self.process.as_ref().is_some_and(SpawnedProcess::is_alive) {
            if let Some(ref mut dir) = self.round_dir {
                dir.disarm_cleanup();
            }
        }
    }
}
