//! Four-mode (plain, DLL-only, JS-only, DLL+JS) suspended spawn and early OEP injection orchestrator.

use std::future::Future;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use dh_win32::{spawn_suspended, JobObject, SpawnOptions, SpawnedProcess};
use tokio::sync::oneshot;

use crate::cache::{strip_verbatim_prefix, GadgetCache, RoundTempDir};
use crate::consts::oep_inject::{MAX_DLL_PATH_UTF16_LEN, MAX_INJECT_DLLS};
use crate::error::{InjectorError, Result};
use crate::log_channel::{start_log_server, InitHandshakeOutcome, LogServerHandle};
use crate::oep_inject::ProcessInjector;
use crate::prelude::build_bundle_js;
use crate::session::active::teardown_process_and_stage;
use crate::session::wait::{wait_for_dll_only_completion, wait_for_js_and_dll_handshake};
use crate::structs::oep_inject::{InjectedStubInfo, OepStubInjector};
use crate::structs::prelude::BundleBuildParams;
use crate::structs::session::{
    ActiveInjectionSession, DllLoadResult, DllWaitConfig, InjectLaunchRequest,
};

/// Tears down a failed or cancelled launch: kills the process, frees staging dir, stops log server.
async fn abort_spawned_launch(
    process: SpawnedProcess,
    job: Option<JobObject>,
    round_dir: Option<RoundTempDir>,
    log_server: Option<LogServerHandle>,
    wait_for_exit: bool,
) {
    teardown_process_and_stage(Some(process), job, round_dir, 1, wait_for_exit).await;
    if let Some(server) = log_server {
        server.shutdown().await;
    }
}

/// Spawns `exe_path` suspended and optionally assigns it to a fresh kill-on-close Win32 Job Object.
async fn spawn_with_optional_job(
    exe_path: &Path,
    args: &[String],
    cwd: Option<&Path>,
    spawn_options: &SpawnOptions,
    attach_job_object: bool,
) -> Result<(SpawnedProcess, Option<JobObject>)> {
    let job: Option<JobObject> = if attach_job_object {
        Some(JobObject::new_kill_on_close()?)
    } else {
        None
    };
    let process: SpawnedProcess = spawn_suspended(exe_path, args, cwd, spawn_options)?;
    if let Some(ref job_obj) = job {
        if let Err(err) = job_obj.assign_process(&process) {
            teardown_process_and_stage(Some(process), job, None, 1, false).await;
            return Err(err.into());
        }
    }
    Ok((process, job))
}

/// Resolves `.` / `..` components lexically and strips redundant `\\?\` verbatim prefixes.
fn normalize_clean_path(path: &Path) -> PathBuf {
    let mut normalized: PathBuf = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                let _: bool = normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    strip_verbatim_prefix(&normalized)
}

/// Resolves, verifies existence, and enforces count/UTF-16 length limits on user-configured DLLs.
fn resolve_and_validate_user_dlls(
    raw_dlls: &[PathBuf],
    req_cwd: Option<&Path>,
    has_js: bool,
) -> Result<Vec<PathBuf>> {
    let total_dll_count: usize = raw_dlls.len().saturating_add(usize::from(has_js));
    if total_dll_count > MAX_INJECT_DLLS {
        return Err(InjectorError::TooManyDlls {
            count: total_dll_count,
            max: MAX_INJECT_DLLS,
        });
    }
    if raw_dlls.is_empty() {
        return Ok(Vec::new());
    }

    let current_dir: PathBuf = std::env::current_dir()?;
    let mut resolved: Vec<PathBuf> = Vec::with_capacity(raw_dlls.len());

    for raw_path in raw_dlls {
        if raw_path.as_os_str().is_empty() {
            return Err(InjectorError::Inject(
                "DLL path must not be empty".to_string(),
            ));
        }
        let raw_wide: Vec<u16> = raw_path.as_os_str().encode_wide().collect();
        if raw_wide.contains(&0) {
            return Err(InjectorError::Inject(
                "DLL path must not contain interior NUL characters".to_string(),
            ));
        }

        let candidate: PathBuf = if raw_path.is_absolute() {
            normalize_clean_path(raw_path)
        } else {
            let from_launcher_cwd: PathBuf = normalize_clean_path(&current_dir.join(raw_path));
            if from_launcher_cwd.is_file() {
                from_launcher_cwd
            } else if let Some(target_cwd) = req_cwd {
                let abs_target_cwd: PathBuf = if target_cwd.is_absolute() {
                    target_cwd.to_path_buf()
                } else {
                    current_dir.join(target_cwd)
                };
                normalize_clean_path(&abs_target_cwd.join(raw_path))
            } else {
                from_launcher_cwd
            }
        };

        if !candidate.is_file() {
            return Err(InjectorError::DllNotFound {
                path: raw_path.clone(),
            });
        }

        let utf16_len_with_nul: usize = candidate
            .as_os_str()
            .encode_wide()
            .count()
            .saturating_add(1);
        if utf16_len_with_nul > MAX_DLL_PATH_UTF16_LEN {
            return Err(InjectorError::PathTooLong {
                path: candidate,
                len: utf16_len_with_nul,
                max: MAX_DLL_PATH_UTF16_LEN,
            });
        }

        resolved.push(candidate);
    }

    Ok(resolved)
}

/// Spawns the target process suspended, attaches any configured DLLs and/or Frida Gadget JS MODs
/// via [`OepStubInjector`], resumes the process, and waits for completion/handshake.
pub async fn spawn_and_inject(req: InjectLaunchRequest) -> Result<ActiveInjectionSession> {
    let injector: OepStubInjector = OepStubInjector;
    spawn_and_inject_with_cancel(&injector, req, std::future::pending()).await
}

/// Spawns the target process suspended using a custom [`ProcessInjector`], supporting all 4 modes:
/// 1. Plain launch (`dlls.is_empty() && mods.is_empty()`) — zero Gadget or OEP overhead.
/// 2. DLL-only (`!dlls.is_empty() && mods.is_empty()`) — zero Frida Gadget overhead; injects DLLs
///    at OEP, streams `DllInjectionEvent`, and waits for OEP stub completion.
/// 3. JS-only (`dlls.is_empty() && !mods.is_empty()`) — Frida Gadget early-injection (existing behavior).
/// 4. DLLs + JS (`!dlls.is_empty() && !mods.is_empty()`) — single atomic pre-OEP bootstrap loading
///    user DLLs in order followed by `gadget.dll`, streaming both `DllInjectionEvent` and `InjectorEvent`.
///
/// On cancellation, error, or timeout before session handoff, the spawned process is immediately
/// terminated and any temporary staging directory is cleaned up.
pub async fn spawn_and_inject_with_cancel<I, F>(
    injector: &I,
    req: InjectLaunchRequest,
    cancel: F,
) -> Result<ActiveInjectionSession>
where
    I: ProcessInjector,
    F: Future<Output = ()>,
{
    let has_js: bool = !req.mods.is_empty();
    let resolved_user_dlls: Vec<PathBuf> =
        resolve_and_validate_user_dlls(&req.dlls, req.cwd.as_deref(), has_js)?;
    let has_user_dlls: bool = !resolved_user_dlls.is_empty();
    let spawn_options: SpawnOptions = SpawnOptions {
        create_console: req.create_console,
        env_overrides: req.env_overrides,
    };

    // Mode 1: Plain launch (0 DLLs, 0 JS) — zero Frida Gadget cache, log server, or OEP stub overhead.
    if !has_user_dlls && !has_js {
        let (process, job): (SpawnedProcess, Option<JobObject>) = spawn_with_optional_job(
            &req.exe_path,
            &req.args,
            req.cwd.as_deref(),
            &spawn_options,
            req.attach_job_object,
        )
        .await?;
        let pid: u32 = process.pid();

        if let Err(err) = process.resume() {
            abort_spawned_launch(process, job, None, None, false).await;
            return Err(err.into());
        }

        return Ok(ActiveInjectionSession {
            pid,
            process: Some(process),
            log_server: None,
            job,
            round_dir: None,
            stub_info: InjectedStubInfo::empty(),
            dll_results: Vec::new(),
        });
    }

    // Mode 2: DLL-only OEP injection (N DLLs, 0 JS) — zero Frida Gadget overhead.
    if has_user_dlls && !has_js {
        let (process, job): (SpawnedProcess, Option<JobObject>) = spawn_with_optional_job(
            &req.exe_path,
            &req.args,
            req.cwd.as_deref(),
            &spawn_options,
            req.attach_job_object,
        )
        .await?;
        let pid: u32 = process.pid();

        let stub_info: InjectedStubInfo =
            match injector.inject_dlls_suspended(&process, &resolved_user_dlls) {
                Ok(info) => info,
                Err(err) => {
                    abort_spawned_launch(process, job, None, None, false).await;
                    return Err(err);
                }
            };

        if let Err(err) = process.resume() {
            abort_spawned_launch(process, job, None, None, false).await;
            return Err(err.into());
        }

        let wait_cfg: DllWaitConfig<'_> = DllWaitConfig {
            user_dlls: &resolved_user_dlls,
            init_timeout: req.init_timeout,
            fail_on_dll_load_error: req.fail_on_dll_load_error,
            on_dll_event: req.on_dll_event.as_ref(),
        };
        let wait_result: Result<Vec<DllLoadResult>> =
            wait_for_dll_only_completion(injector, &process, &stub_info, &wait_cfg, cancel).await;

        return match wait_result {
            Ok(dll_results) => Ok(ActiveInjectionSession {
                pid,
                process: Some(process),
                log_server: None,
                job,
                round_dir: None,
                stub_info,
                dll_results,
            }),
            Err(err) => {
                abort_spawned_launch(process, job, None, None, true).await;
                Err(err)
            }
        };
    }

    // Mode 3 & 4: JS-only OR DLLs + JS together in ONE atomic pre-OEP bootstrap.
    let cache: GadgetCache = GadgetCache::open(req.cache_dir_override.as_deref())?;
    let (log_server, init_rx): (LogServerHandle, oneshot::Receiver<InitHandshakeOutcome>) =
        start_log_server(req.on_event.clone()).await?;

    let patch_log_abs: PathBuf = if req.patch_log_path.is_absolute() {
        req.patch_log_path.clone()
    } else if let Some(ref cwd) = req.cwd {
        cwd.join(&req.patch_log_path)
    } else {
        std::env::current_dir()?.join(&req.patch_log_path)
    };

    let bundle_js: String = match build_bundle_js(&BundleBuildParams {
        mods: &req.mods,
        tokens: &req.tokens,
        log_port: log_server.port(),
        session_nonce: log_server.session_nonce(),
        patch_log_path: &patch_log_abs,
    }) {
        Ok(js) => js,
        Err(err) => {
            log_server.shutdown().await;
            return Err(err);
        }
    };

    // Declaration order ensures reverse drop order kills `job` before cleaning `round_dir`
    // if this future is externally dropped while awaiting.
    let round_dir: RoundTempDir = match cache.prepare_round_dir(req.round, &bundle_js) {
        Ok(dir) => dir,
        Err(err) => {
            log_server.shutdown().await;
            return Err(err);
        }
    };

    let mut all_dlls: Vec<PathBuf> = Vec::with_capacity(resolved_user_dlls.len().saturating_add(1));
    all_dlls.extend(resolved_user_dlls.iter().cloned());
    all_dlls.push(round_dir.gadget_dll_path().to_path_buf());

    let (process, job): (SpawnedProcess, Option<JobObject>) = match spawn_with_optional_job(
        &req.exe_path,
        &req.args,
        req.cwd.as_deref(),
        &spawn_options,
        req.attach_job_object,
    )
    .await
    {
        Ok(pair) => pair,
        Err(err) => {
            teardown_process_and_stage(None, None, Some(round_dir), 1, false).await;
            log_server.shutdown().await;
            return Err(err);
        }
    };
    let pid: u32 = process.pid();

    let stub_info: InjectedStubInfo = match injector.inject_dlls_suspended(&process, &all_dlls) {
        Ok(info) => info,
        Err(err) => {
            abort_spawned_launch(process, job, Some(round_dir), Some(log_server), false).await;
            return Err(err);
        }
    };

    if let Err(err) = process.resume() {
        abort_spawned_launch(process, job, Some(round_dir), Some(log_server), false).await;
        return Err(err.into());
    }

    let wait_cfg: DllWaitConfig<'_> = DllWaitConfig {
        user_dlls: &resolved_user_dlls,
        init_timeout: req.init_timeout,
        fail_on_dll_load_error: req.fail_on_dll_load_error,
        on_dll_event: req.on_dll_event.as_ref(),
    };
    let wait_result: Result<Vec<DllLoadResult>> =
        wait_for_js_and_dll_handshake(injector, &process, &stub_info, &wait_cfg, init_rx, cancel)
            .await;

    match wait_result {
        Ok(dll_results) => Ok(ActiveInjectionSession {
            pid,
            process: Some(process),
            log_server: Some(log_server),
            job,
            round_dir: Some(round_dir),
            stub_info,
            dll_results,
        }),
        Err(err) => {
            abort_spawned_launch(process, job, Some(round_dir), Some(log_server), true).await;
            Err(err)
        }
    }
}
