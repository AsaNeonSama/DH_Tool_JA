use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use dh_gadget_injector::ActiveInjectionSession;
use dh_win32::{terminate_process, ProcessInfo};
use tauri::AppHandle;
use tokio::time::Interval;

use crate::consts::app::PROCESS_POLL_INTERVAL_MS;
use crate::consts::events::{CATEGORY_PROC, CATEGORY_SYS, LEVEL_ERR, LEVEL_INFO, LEVEL_WARN};
use crate::consts::messages::{
    ERR_LAUNCH_IN_PROGRESS, ERR_NO_RUNNING_PROCESS, ERR_TERMINATE_FAILED, MODE_EXTERNAL_RUNNING,
    MODE_PLAIN,
};
use crate::instance_guard::{detect_running_game_process, is_pid_running};
use crate::launcher::logging::{
    emit_status, lock_mutex_recover, make_log_event, record_and_emit_log,
};
use crate::structs::launcher::{ProcessLifecycle, ProcessSnapshot};
use crate::structs::state::{
    ActiveLaunchCancelGuard, LaunchSlotGuard, LogBuffer, ReconcileOutcome, TerminatePreparation,
    TrackedProcess,
};

impl ActiveLaunchCancelGuard {
    /// Installs `flag` into `slot` and returns an RAII guard that clears `slot` on drop.
    #[must_use]
    pub fn acquire(slot: Arc<Mutex<Option<Arc<AtomicBool>>>>, flag: Arc<AtomicBool>) -> Self {
        {
            let mut guard: MutexGuard<'_, Option<Arc<AtomicBool>>> = lock_mutex_recover(&slot);
            *guard = Some(flag);
        }
        Self { slot }
    }
}

impl Drop for ActiveLaunchCancelGuard {
    /// Clears the active Steam-wait cancellation handle upon completion, cancellation, or unwind.
    fn drop(&mut self) {
        let mut guard: MutexGuard<'_, Option<Arc<AtomicBool>>> = lock_mutex_recover(&self.slot);
        *guard = None;
    }
}

impl Default for ProcessSnapshot {
    /// Returns an idle [`ProcessSnapshot`] with plain-launch mode text.
    fn default() -> Self {
        Self {
            status: ProcessLifecycle::Idle,
            pid: None,
            exit_code: None,
            mode_label: MODE_PLAIN.to_string(),
            status_detail: None,
        }
    }
}

impl LaunchSlotGuard {
    /// Creates an armed rollback guard bound to a claimed launch slot `generation`.
    #[must_use]
    pub fn new(
        tracked: Arc<Mutex<TrackedProcess>>,
        generation: u64,
        mode_label: impl Into<String>,
    ) -> Self {
        Self {
            tracked,
            generation,
            mode_label: mode_label.into(),
            armed: true,
        }
    }

    /// Disarms rollback after the launch slot has transitioned cleanly to running, external,
    /// or explicitly reset failure state.
    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for LaunchSlotGuard {
    /// Rolls back an armed launch slot to idle if dropped before explicit handoff or reset.
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&self.tracked);
        if guard.generation == self.generation && guard.launching {
            guard.launching = false;
            guard.external_pid = None;
            guard.snapshot = ProcessSnapshot {
                status: ProcessLifecycle::Idle,
                pid: None,
                exit_code: None,
                mode_label: self.mode_label.clone(),
                status_detail: None,
            };
        }
    }
}

/// Formats the user-facing error returned when launching is blocked because a game instance is
/// already running.
#[must_use]
pub fn format_already_running_error(pid: u32) -> String {
    format!("ゲームはすでに起動中です (PID: {pid}) — 多重起動は許可されていません")
}

/// Attempts to claim the in-process launch slot inside `tracked`.
///
/// Rejects immediately if another launch is already in-flight or if a tracked owned/external game
/// process is still alive (synchronizing state if an external PID was already recorded).
pub fn try_begin_launch_slot(
    tracked: &Arc<Mutex<TrackedProcess>>,
    mode_label: &str,
) -> Result<(u64, Option<ActiveInjectionSession>), String> {
    let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(tracked);

    if guard.launching {
        return Err(ERR_LAUNCH_IN_PROGRESS.to_string());
    }

    if let Some(ref active_session) = guard.session {
        if active_session.is_alive() {
            let active_pid: u32 = active_session.pid();
            guard.snapshot.status = ProcessLifecycle::Running;
            guard.snapshot.pid = Some(active_pid);
            guard.snapshot.exit_code = None;
            guard.snapshot.status_detail = None;
            return Err(format_already_running_error(active_pid));
        }
    }

    if let Some(ext_pid) = guard.external_pid {
        if is_pid_running(ext_pid) {
            guard.snapshot.status = ProcessLifecycle::Running;
            guard.snapshot.pid = Some(ext_pid);
            guard.snapshot.exit_code = None;
            guard.snapshot.status_detail = None;
            return Err(format_already_running_error(ext_pid));
        }
        guard.external_pid = None;
    }

    guard.launching = true;
    guard.generation = guard.generation.saturating_add(1);
    let next_gen: u64 = guard.generation;
    guard.snapshot = ProcessSnapshot {
        status: ProcessLifecycle::Injecting,
        pid: None,
        exit_code: None,
        mode_label: mode_label.to_string(),
        status_detail: None,
    };
    let prev: Option<ActiveInjectionSession> = guard.session.take();
    Ok((next_gen, prev))
}

/// Pure state-reconciliation helper that updates `tracked` against an observed OS-wide running
/// game process (without touching Tauri runtime handles).
pub fn reconcile_running_game_state(
    tracked: &Arc<Mutex<TrackedProcess>>,
    detected: Option<&ProcessInfo>,
) -> Result<ReconcileOutcome, String> {
    let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(tracked);

    if guard.launching {
        return Ok(ReconcileOutcome {
            snapshot: guard.snapshot.clone(),
            watch_target: None,
            changed: false,
        });
    }
    if let Some(ref session) = guard.session {
        if session.is_alive() {
            return Ok(ReconcileOutcome {
                snapshot: guard.snapshot.clone(),
                watch_target: None,
                changed: false,
            });
        }
    }

    if let Some(proc_info) = detected {
        let already_tracking: bool = guard.snapshot.status == ProcessLifecycle::Running
            && guard.snapshot.pid == Some(proc_info.pid)
            && guard.external_pid == Some(proc_info.pid);
        if already_tracking {
            Ok(ReconcileOutcome {
                snapshot: guard.snapshot.clone(),
                watch_target: None,
                changed: false,
            })
        } else {
            guard.generation = guard.generation.saturating_add(1);
            let next_gen: u64 = guard.generation;
            guard.external_pid = Some(proc_info.pid);
            guard.snapshot = ProcessSnapshot {
                status: ProcessLifecycle::Running,
                pid: Some(proc_info.pid),
                exit_code: None,
                mode_label: MODE_EXTERNAL_RUNNING.to_string(),
                status_detail: None,
            };
            Ok(ReconcileOutcome {
                snapshot: guard.snapshot.clone(),
                watch_target: Some((next_gen, proc_info.pid)),
                changed: true,
            })
        }
    } else if guard.external_pid.is_some() || guard.snapshot.status == ProcessLifecycle::Running {
        guard.external_pid = None;
        guard.snapshot.status = ProcessLifecycle::Idle;
        guard.snapshot.pid = None;
        guard.snapshot.exit_code = None;
        guard.snapshot.status_detail = None;
        Ok(ReconcileOutcome {
            snapshot: guard.snapshot.clone(),
            watch_target: None,
            changed: true,
        })
    } else {
        Ok(ReconcileOutcome {
            snapshot: guard.snapshot.clone(),
            watch_target: None,
            changed: false,
        })
    }
}

/// Synchronizes `tracked` with any already-running OS-wide Dread Hunger game process (e.g.
/// detached from a previous launcher run or launched externally via Steam) so startup, reload,
/// and status refresh always reflect true single-instance state.
pub fn sync_running_game_state(
    app: Option<&AppHandle>,
    tracked: &Arc<Mutex<TrackedProcess>>,
    logs: &LogBuffer,
    configured_exe_path: &str,
) -> Result<ProcessSnapshot, String> {
    {
        let guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(tracked);
        if guard.launching {
            return Ok(guard.snapshot.clone());
        }
        if let Some(ref session) = guard.session {
            if session.is_alive() {
                return Ok(guard.snapshot.clone());
            }
        }
    }

    let detected: Option<ProcessInfo> = detect_running_game_process(configured_exe_path);
    let ReconcileOutcome {
        snapshot,
        watch_target: newly_watched_pid,
        changed: should_emit,
    } = reconcile_running_game_state(tracked, detected.as_ref())?;

    if let Some(handle) = app {
        if should_emit {
            emit_status(handle, &snapshot);
        }
        if let Some((gen_id, ext_pid)) = newly_watched_pid {
            record_and_emit_log(
                handle,
                logs,
                make_log_event(
                    LEVEL_INFO,
                    CATEGORY_PROC,
                    "tracker",
                    format!(
                        "起動中のゲームプロセスを検出しました (PID: {ext_pid}) — 多重起動をロックしました"
                    ),
                ),
            );
            spawn_external_exit_watcher(
                handle.clone(),
                Arc::clone(tracked),
                Arc::clone(logs),
                gen_id,
                ext_pid,
            );
        }
    }

    Ok(snapshot)
}

/// Resets tracked process state to idle after a launch failure or cancellation and emits a log.
pub(crate) fn reset_aborted_launch(
    app: &AppHandle,
    tracked: &Arc<Mutex<TrackedProcess>>,
    logs: &LogBuffer,
    generation: u64,
    mode_label: String,
    level: &str,
    log_msg: String,
) {
    let updated_snapshot: Option<ProcessSnapshot> = {
        let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(tracked);
        if guard.generation == generation {
            guard.launching = false;
            guard.external_pid = None;
            guard.snapshot = ProcessSnapshot {
                status: ProcessLifecycle::Idle,
                pid: None,
                exit_code: None,
                mode_label,
                status_detail: None,
            };
            Some(guard.snapshot.clone())
        } else {
            None
        }
    };
    if let Some(snapshot) = updated_snapshot {
        emit_status(app, &snapshot);
    }
    record_and_emit_log(
        app,
        logs,
        make_log_event(level, CATEGORY_SYS, "launch", log_msg),
    );
}

/// Resets tracked process state to idle after a launch failure and records the error log.
pub(crate) fn reset_failed_launch(
    app: &AppHandle,
    tracked: &Arc<Mutex<TrackedProcess>>,
    logs: &LogBuffer,
    generation: u64,
    mode_label: String,
    err_msg: &str,
) {
    reset_aborted_launch(
        app,
        tracked,
        logs,
        generation,
        mode_label,
        LEVEL_ERR,
        format!("起動エラー: {err_msg}"),
    );
}

/// Spawns a background poll task that detects exit of a launcher-owned injection session.
pub(crate) fn spawn_exit_watcher(
    app: AppHandle,
    tracked: Arc<Mutex<TrackedProcess>>,
    logs: LogBuffer,
    generation: u64,
    pid: u32,
) {
    let _task: tauri::async_runtime::JoinHandle<()> = tauri::async_runtime::spawn(async move {
        let mut poll: Interval =
            tokio::time::interval(Duration::from_millis(PROCESS_POLL_INTERVAL_MS));
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            poll.tick().await;
            let exit_outcome: Option<Option<u32>> = {
                let guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&tracked);
                if guard.generation != generation {
                    break;
                }
                let Some(session): Option<&ActiveInjectionSession> = guard.session.as_ref() else {
                    break;
                };

                match session.try_exit_code() {
                    Ok(Some(code)) => Some(Some(code)),
                    Ok(None) | Err(_) => {
                        if session.is_alive() {
                            None
                        } else {
                            Some(None)
                        }
                    }
                }
            };

            if let Some(exit_code) = exit_outcome {
                let transition: Option<(ProcessSnapshot, Option<ActiveInjectionSession>)> = {
                    let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&tracked);
                    if guard.generation == generation {
                        guard.snapshot.status = ProcessLifecycle::Exited;
                        guard.snapshot.exit_code = exit_code;
                        guard.snapshot.status_detail = None;
                        let snap: ProcessSnapshot = guard.snapshot.clone();
                        let sess: Option<ActiveInjectionSession> = guard.session.take();
                        Some((snap, sess))
                    } else {
                        None
                    }
                };
                let Some((snap, finished_session)): Option<(
                    ProcessSnapshot,
                    Option<ActiveInjectionSession>,
                )> = transition
                else {
                    break;
                };

                emit_status(&app, &snap);
                if let Some(sess) = finished_session {
                    sess.detach().await;
                }

                let code_desc: String =
                    exit_code.map_or_else(|| "不明".to_string(), |code: u32| code.to_string());
                record_and_emit_log(
                    &app,
                    &logs,
                    make_log_event(
                        LEVEL_INFO,
                        CATEGORY_PROC,
                        "process",
                        format!(
                            "ゲームプロセスが終了しました (PID: {pid} / 終了コード: {code_desc})"
                        ),
                    ),
                );
                break;
            }
        }
    });
}

/// Spawns a background poll task that detects exit of an externally launched game process.
pub(crate) fn spawn_external_exit_watcher(
    app: AppHandle,
    tracked: Arc<Mutex<TrackedProcess>>,
    logs: LogBuffer,
    generation: u64,
    pid: u32,
) {
    let _task: tauri::async_runtime::JoinHandle<()> = tauri::async_runtime::spawn(async move {
        let mut poll: Interval =
            tokio::time::interval(Duration::from_millis(PROCESS_POLL_INTERVAL_MS));
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            poll.tick().await;
            let still_tracked: bool = {
                let guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&tracked);
                guard.generation == generation && guard.external_pid == Some(pid)
            };
            if !still_tracked {
                break;
            }

            if !is_pid_running(pid) {
                let updated_snapshot: Option<ProcessSnapshot> = {
                    let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&tracked);
                    if guard.generation != generation || guard.external_pid != Some(pid) {
                        None
                    } else {
                        guard.external_pid = None;
                        guard.snapshot.status = ProcessLifecycle::Exited;
                        guard.snapshot.exit_code = None;
                        guard.snapshot.status_detail = None;
                        Some(guard.snapshot.clone())
                    }
                };
                if let Some(snap) = updated_snapshot {
                    emit_status(&app, &snap);
                    record_and_emit_log(
                        &app,
                        &logs,
                        make_log_event(
                            LEVEL_INFO,
                            CATEGORY_PROC,
                            "process",
                            format!(
                                "既存ゲームプロセスが終了しました (PID: {pid}) — 再起動可能です"
                            ),
                        ),
                    );
                }
                break;
            }
        }
    });
}

/// Terminates the currently tracked game process (owned session or detected external instance)
/// on explicit user request.
pub async fn terminate_client_process(
    app: AppHandle,
    tracked: Arc<Mutex<TrackedProcess>>,
    logs: LogBuffer,
) -> Result<ProcessSnapshot, String> {
    let prep: TerminatePreparation = {
        let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&tracked);
        if let Some(ref session) = guard.session {
            if session.is_alive() {
                let target_pid: u32 = session.pid();
                match session.terminate(1) {
                    Ok(()) => {
                        guard.generation = guard.generation.saturating_add(1);
                        guard.external_pid = None;
                        guard.snapshot.status = ProcessLifecycle::Exited;
                        guard.snapshot.exit_code = Some(1);
                        guard.snapshot.status_detail = None;
                        let snap: ProcessSnapshot = guard.snapshot.clone();
                        let sess: Option<Box<ActiveInjectionSession>> =
                            guard.session.take().map(Box::new);
                        TerminatePreparation::Terminated {
                            pid: target_pid,
                            session: sess,
                            snapshot: snap,
                        }
                    }
                    Err(err) => TerminatePreparation::Failed {
                        updated_snapshot: None,
                        error: format!("{ERR_TERMINATE_FAILED} ({err})"),
                    },
                }
            } else {
                TerminatePreparation::Failed {
                    updated_snapshot: None,
                    error: ERR_NO_RUNNING_PROCESS.to_string(),
                }
            }
        } else if let Some(ext_pid) = guard.external_pid {
            if !is_pid_running(ext_pid) {
                guard.external_pid = None;
                guard.snapshot.status = ProcessLifecycle::Idle;
                guard.snapshot.pid = None;
                guard.snapshot.exit_code = None;
                guard.snapshot.status_detail = None;
                let snap: ProcessSnapshot = guard.snapshot.clone();
                TerminatePreparation::Failed {
                    updated_snapshot: Some(snap),
                    error: ERR_NO_RUNNING_PROCESS.to_string(),
                }
            } else if !terminate_process(ext_pid) {
                TerminatePreparation::Failed {
                    updated_snapshot: None,
                    error: ERR_TERMINATE_FAILED.to_string(),
                }
            } else {
                guard.generation = guard.generation.saturating_add(1);
                guard.external_pid = None;
                guard.snapshot.status = ProcessLifecycle::Exited;
                guard.snapshot.exit_code = Some(1);
                guard.snapshot.status_detail = None;
                let snap: ProcessSnapshot = guard.snapshot.clone();
                TerminatePreparation::Terminated {
                    pid: ext_pid,
                    session: None,
                    snapshot: snap,
                }
            }
        } else {
            TerminatePreparation::Failed {
                updated_snapshot: None,
                error: ERR_NO_RUNNING_PROCESS.to_string(),
            }
        }
    };

    let (pid, session_to_detach, snapshot): (
        u32,
        Option<Box<ActiveInjectionSession>>,
        ProcessSnapshot,
    ) = match prep {
        TerminatePreparation::Terminated {
            pid,
            session,
            snapshot,
        } => (pid, session, snapshot),
        TerminatePreparation::Failed {
            updated_snapshot,
            error,
        } => {
            if let Some(snap) = updated_snapshot {
                emit_status(&app, &snap);
            }
            return Err(error);
        }
    };

    emit_status(&app, &snapshot);
    if let Some(sess) = session_to_detach {
        (*sess).detach().await;
    }

    record_and_emit_log(
        &app,
        &logs,
        make_log_event(
            LEVEL_WARN,
            CATEGORY_PROC,
            "process",
            format!("ゲームプロセスを強制終了しました (PID: {pid})"),
        ),
    );
    Ok(snapshot)
}
