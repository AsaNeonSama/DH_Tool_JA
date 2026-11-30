//! Asynchronous remote OEP progress polling and Frida Gadget `INIT_OK`/`INIT_ERR` handshake waiters.

use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

use dh_win32::SpawnedProcess;
use tokio::sync::oneshot;
use tokio::time::{Interval, Sleep};

use crate::consts::log_channel::{DLL_POLL_INTERVAL_MS, HANDSHAKE_POLL_INTERVAL_MS};
use crate::error::{InjectorError, Result};
use crate::log_channel::InitHandshakeOutcome;
use crate::oep_inject::ProcessInjector;
use crate::structs::oep_inject::{InjectedStubInfo, StubProgress};
use crate::structs::session::{DllEventCallback, DllInjectionEvent, DllLoadResult, DllWaitConfig};

/// Emits newly completed per-DLL load callbacks and records observed remote `HMODULE` handles.
fn emit_new_dll_events(
    progress: &StubProgress,
    user_dlls: &[PathBuf],
    emitted_count: &mut usize,
    observed_handles: &mut [Option<u64>],
    on_dll_event: Option<&DllEventCallback>,
) {
    let target_done: usize = (progress.completed_count as usize).min(user_dlls.len());
    let total: usize = user_dlls.len();

    while *emitted_count < target_done {
        let idx: usize = *emitted_count;
        let Some(path_ref): Option<&PathBuf> = user_dlls.get(idx) else {
            break;
        };
        let raw_handle: u64 = progress.loaded_handles.get(idx).copied().unwrap_or(0);
        let handle_opt: Option<u64> = (raw_handle != 0).then_some(raw_handle);
        if let Some(slot) = observed_handles.get_mut(idx) {
            *slot = handle_opt;
        }
        if let Some(cb) = on_dll_event {
            let path: PathBuf = path_ref.clone();
            match handle_opt {
                Some(module_handle) => cb(DllInjectionEvent::Loaded {
                    index: idx,
                    total,
                    path,
                    module_handle,
                }),
                None => cb(DllInjectionEvent::Failed {
                    index: idx,
                    total,
                    path,
                }),
            }
        }
        *emitted_count = idx.saturating_add(1);
    }
}

/// Converts observed remote DLL handles into [`DllLoadResult`] entries, optionally failing on NULL.
fn build_dll_results(
    user_dlls: &[PathBuf],
    observed_handles: &[Option<u64>],
    fail_on_dll_load_error: bool,
) -> Result<Vec<DllLoadResult>> {
    let mut results: Vec<DllLoadResult> = Vec::with_capacity(user_dlls.len());
    for (idx, path) in user_dlls.iter().enumerate() {
        let module_handle: Option<u64> = observed_handles.get(idx).copied().flatten();
        if fail_on_dll_load_error && module_handle.is_none() {
            return Err(InjectorError::DllLoadFailed { path: path.clone() });
        }
        results.push(DllLoadResult {
            path: path.clone(),
            module_handle,
        });
    }
    Ok(results)
}

/// Polls remote OEP stub progress until all configured DLLs finish loading (DLL-only mode).
pub(crate) async fn wait_for_dll_only_completion<I, F>(
    injector: &I,
    process: &SpawnedProcess,
    stub_info: &InjectedStubInfo,
    cfg: &DllWaitConfig<'_>,
    cancel: F,
) -> Result<Vec<DllLoadResult>>
where
    I: ProcessInjector,
    F: Future<Output = ()>,
{
    let deadline: Sleep = tokio::time::sleep(cfg.init_timeout);
    tokio::pin!(deadline);
    tokio::pin!(cancel);

    let mut poll: Interval = tokio::time::interval(Duration::from_millis(DLL_POLL_INTERVAL_MS));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let mut emitted_count: usize = 0;
    let mut observed_handles: Vec<Option<u64>> = vec![None; cfg.user_dlls.len()];

    loop {
        tokio::select! {
            () = &mut cancel => {
                return Err(InjectorError::Cancelled);
            }
            () = &mut deadline => {
                let detail: String = format!(
                    "OEP DLL bootstrap did not finish ({emitted_count}/{} DLLs completed)",
                    cfg.user_dlls.len()
                );
                return Err(InjectorError::InitTimeout {
                    timeout_secs: cfg.init_timeout.as_secs(),
                    detail,
                });
            }
            _ = poll.tick() => {
                if let Some(progress) = injector.read_stub_progress(process, stub_info) {
                    emit_new_dll_events(
                        &progress,
                        cfg.user_dlls,
                        &mut emitted_count,
                        &mut observed_handles,
                        cfg.on_dll_event,
                    );
                    if progress.stub_finished {
                        return build_dll_results(
                            cfg.user_dlls,
                            &observed_handles,
                            cfg.fail_on_dll_load_error,
                        );
                    }
                }
                if !process.is_alive() {
                    let exit_code: Option<u32> = process.wait_exit(0).ok().flatten();
                    return Err(InjectorError::PrematureExit {
                        pid: process.pid(),
                        exit_code,
                    });
                }
            }
        }
    }
}

/// Waits for both per-DLL OEP load progress and the Frida Gadget `INIT_OK` / `INIT_ERR` handshake.
pub(crate) async fn wait_for_js_and_dll_handshake<I, F>(
    injector: &I,
    process: &SpawnedProcess,
    stub_info: &InjectedStubInfo,
    cfg: &DllWaitConfig<'_>,
    mut init_rx: oneshot::Receiver<InitHandshakeOutcome>,
    cancel: F,
) -> Result<Vec<DllLoadResult>>
where
    I: ProcessInjector,
    F: Future<Output = ()>,
{
    let deadline: Sleep = tokio::time::sleep(cfg.init_timeout);
    tokio::pin!(deadline);
    tokio::pin!(cancel);

    let mut poll: Interval =
        tokio::time::interval(Duration::from_millis(HANDSHAKE_POLL_INTERVAL_MS));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let mut emitted_count: usize = 0;
    let mut observed_handles: Vec<Option<u64>> = vec![None; cfg.user_dlls.len()];

    loop {
        tokio::select! {
            () = &mut cancel => {
                return Err(InjectorError::Cancelled);
            }
            () = &mut deadline => {
                let module_handle: Option<u64> = injector.read_loaded_module_handle(process, stub_info);
                let detail: String = match module_handle {
                    Some(0) => "LoadLibraryW returned NULL or has not completed".to_string(),
                    Some(h) => format!("frida-gadget loaded at {h:#x}, but INIT_OK was not received"),
                    None => "unable to inspect remote bootstrap state".to_string(),
                };
                return Err(InjectorError::InitTimeout {
                    timeout_secs: cfg.init_timeout.as_secs(),
                    detail,
                });
            }
            res = &mut init_rx => {
                if !cfg.user_dlls.is_empty() {
                    if let Some(progress) = injector.read_stub_progress(process, stub_info) {
                        emit_new_dll_events(
                            &progress,
                            cfg.user_dlls,
                            &mut emitted_count,
                            &mut observed_handles,
                            cfg.on_dll_event,
                        );
                    }
                }
                match res {
                    Ok(InitHandshakeOutcome::Ok) => {
                        return build_dll_results(
                            cfg.user_dlls,
                            &observed_handles,
                            cfg.fail_on_dll_load_error,
                        );
                    }
                    Ok(InitHandshakeOutcome::Error { file_name, message }) => {
                        return Err(InjectorError::ModInit { file_name, message });
                    }
                    Err(_) => {
                        return Err(InjectorError::Inject(
                            "loopback log server closed before INIT_OK".to_string(),
                        ));
                    }
                }
            }
            _ = poll.tick() => {
                if let Some(progress) = injector.read_stub_progress(process, stub_info) {
                    if !cfg.user_dlls.is_empty() {
                        emit_new_dll_events(
                            &progress,
                            cfg.user_dlls,
                            &mut emitted_count,
                            &mut observed_handles,
                            cfg.on_dll_event,
                        );
                    }
                    // Fast-fail if the OEP stub already finished and `gadget.dll` (last slot) returned NULL.
                    if progress.stub_finished {
                        let gadget_handle: u64 = progress.loaded_handles.last().copied().unwrap_or(0);
                        if gadget_handle == 0 {
                            return Err(InjectorError::Inject(
                                "LoadLibraryW(gadget.dll) returned NULL".to_string(),
                            ));
                        }
                    }
                }
                if !process.is_alive() {
                    let exit_code: Option<u32> = process.wait_exit(0).ok().flatten();
                    return Err(InjectorError::PrematureExit {
                        pid: process.pid(),
                        exit_code,
                    });
                }
            }
        }
    }
}
