use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use dh_win32::{shell_open_uri, spawn_detached_gui};
use tauri::AppHandle;

use crate::consts::events::{CATEGORY_SYS, LEVEL_INFO, LEVEL_OK, LEVEL_WARN};
use crate::consts::steam::{
    ERR_STEAM_EXITED_BEFORE_LOGIN, ERR_STEAM_LOGIN_TIMEOUT, ERR_STEAM_PROCESS_NOT_FOUND,
    ERR_STEAM_START_TIMEOUT, ERR_STEAM_WAIT_CANCELLED, STEAM_CONFIRM_REQUIRED_PREFIX,
    STEAM_DETAIL_SETTLING, STEAM_DETAIL_STARTING, STEAM_DETAIL_WAITING_LOGIN,
    STEAM_EARLY_EXIT_GRACE_MS, STEAM_OPEN_MAIN_URI, STEAM_POLL_INTERVAL_MS,
    STEAM_POST_LOGIN_SETTLE_MS, STEAM_PROCESS_APPEAR_TIMEOUT_SECS, STEAM_READY_TIMEOUT_SECS,
    STEAM_SETTLE_SLICE_MS, STEAM_STRIP_ENV_KEYS,
};
use crate::launcher::{emit_status, lock_mutex_recover, make_log_event, record_and_emit_log};
use crate::steam::detect::{
    probe_steam_readiness, read_steam_install_hints, resolve_steam_launch_target,
};
use crate::structs::launcher::{ProcessLifecycle, ProcessSnapshot};
use crate::structs::state::{LogBuffer, TrackedProcess};
use crate::structs::steam::{
    SteamEnsureOutcome, SteamEnsureRequest, SteamInstallHints, SteamLaunchTarget, SteamReadiness,
    SteamStatusSnapshot, SteamWaitConfig, SteamWaitPhase,
};

/// Formats the structured `STEAM_CONFIRM_REQUIRED:<status>` error returned when Steam is not ready
/// and the caller has not explicitly approved launching or waiting for Steam.
#[must_use]
pub fn format_steam_confirm_required_error(readiness: SteamReadiness) -> String {
    let status_code: &'static str = SteamStatusSnapshot::from(readiness).status.as_str();
    format!("{STEAM_CONFIRM_REQUIRED_PREFIX}{status_code}")
}

impl SteamWaitConfig {
    /// Returns the production Steam startup/login wait timing configuration.
    #[must_use]
    pub const fn production() -> Self {
        Self {
            poll_interval: Duration::from_millis(STEAM_POLL_INTERVAL_MS),
            process_appear_timeout: Duration::from_secs(STEAM_PROCESS_APPEAR_TIMEOUT_SECS),
            ready_timeout: Duration::from_secs(STEAM_READY_TIMEOUT_SECS),
            post_login_settle: Duration::from_millis(STEAM_POST_LOGIN_SETTLE_MS),
            settle_slice: Duration::from_millis(STEAM_SETTLE_SLICE_MS),
            early_exit_grace: Duration::from_millis(STEAM_EARLY_EXIT_GRACE_MS),
        }
    }
}

/// Sleeps for `total` in short `slice` increments, returning `true` immediately if `cancel_flag`
/// is signaled during the sleep window.
async fn sleep_cancellable(total: Duration, slice: Duration, cancel_flag: &AtomicBool) -> bool {
    if cancel_flag.load(Ordering::Acquire) {
        return true;
    }
    if total.is_zero() {
        return false;
    }
    let step_unit: Duration = if slice.is_zero() { total } else { slice };
    let mut remaining: Duration = total;
    while !remaining.is_zero() {
        let step: Duration = remaining.min(step_unit);
        tokio::time::sleep(step).await;
        if cancel_flag.load(Ordering::Acquire) {
            return true;
        }
        remaining = remaining.saturating_sub(step);
    }
    false
}

/// Launches the Steam client detached from any Job Object and without inheriting game-child
/// environment variables, falling back once to `steam://open/main` if direct `steam.exe` launch
/// fails. Returns a localized Japanese log description of the launch attempt.
pub fn spawn_steam_client(target: &SteamLaunchTarget) -> Result<String, String> {
    match target {
        SteamLaunchTarget::Executable(exe_path) => {
            let work_dir: Option<&Path> = exe_path
                .parent()
                .filter(|p: &&Path| !p.as_os_str().is_empty());
            match spawn_detached_gui(exe_path, &[], work_dir, STEAM_STRIP_ENV_KEYS) {
                Ok(_pid) => Ok(format!(
                    "ユーザー確認により Steam を起動します: {}",
                    exe_path.display()
                )),
                Err(spawn_err) => match shell_open_uri(STEAM_OPEN_MAIN_URI) {
                    Ok(()) => Ok(format!(
                        "Steam の直接起動に失敗したためプロトコル起動へフォールバックしました ({STEAM_OPEN_MAIN_URI}): {spawn_err}"
                    )),
                    Err(uri_err) => Err(format!(
                        "Steam の起動に失敗しました ({spawn_err} / フォールバック失敗: {uri_err})。Steam を手動で起動してから再試行してください。"
                    )),
                },
            }
        }
        SteamLaunchTarget::ProtocolUri(uri) => {
            shell_open_uri(uri).map_err(|err: dh_win32::Win32Error| {
                format!(
                    "Steam のプロトコル起動 ({uri}) に失敗しました ({err})。Steam を手動で起動してから再試行してください。"
                )
            })?;
            Ok(format!(
                "Steam のインストール先を特定できなかったためプロトコル経由で Steam を起動します ({uri})"
            ))
        }
    }
}

/// Core async Steam readiness state machine parameterized over probe, spawn, status, and log
/// callbacks so all edge cases (hot path, consent refusal, cold launch, login wait, early exit,
/// cancellation, timeouts, and post-login stabilization) can be deterministically unit-tested
/// offline.
pub async fn ensure_steam_ready_with_ops<P, PFut, S, SFut, U, L>(
    mut probe: P,
    mut launch_steam: S,
    mut on_status: U,
    mut on_log: L,
    config: SteamWaitConfig,
    allow_steam_launch: bool,
    cancel_flag: &AtomicBool,
) -> Result<SteamEnsureOutcome, String>
where
    P: FnMut() -> PFut,
    PFut: Future<Output = Result<SteamReadiness, String>>,
    S: FnMut() -> SFut,
    SFut: Future<Output = Result<String, String>>,
    U: FnMut(&'static str),
    L: FnMut(&'static str, String),
{
    if cancel_flag.load(Ordering::Acquire) {
        return Err(ERR_STEAM_WAIT_CANCELLED.to_string());
    }

    let initial: SteamReadiness = probe().await?;
    if cancel_flag.load(Ordering::Acquire) {
        return Err(ERR_STEAM_WAIT_CANCELLED.to_string());
    }
    if let SteamReadiness::Ready { pid, active_user } = initial {
        on_log(
            LEVEL_INFO,
            format!("Steam の稼働・ログイン状態を確認しました (PID: {pid})"),
        );
        return Ok(SteamEnsureOutcome::AlreadyReady { pid, active_user });
    }

    if !allow_steam_launch {
        return Err(format_steam_confirm_required_error(initial));
    }

    let mut launched_steam: bool = false;
    let mut seen_process: bool = false;
    let mut seen_waiting_login: bool = false;
    let mut last_phase: SteamWaitPhase;

    match initial {
        SteamReadiness::NotRunning => {
            on_status(STEAM_DETAIL_STARTING);
            last_phase = SteamWaitPhase::Booting;
            let launch_msg: String = launch_steam().await?;
            on_log(LEVEL_INFO, launch_msg);
            launched_steam = true;
            if cancel_flag.load(Ordering::Acquire) {
                return Err(ERR_STEAM_WAIT_CANCELLED.to_string());
            }
        }
        SteamReadiness::Starting { pid } => {
            on_status(STEAM_DETAIL_STARTING);
            last_phase = SteamWaitPhase::Booting;
            seen_process = true;
            on_log(
                LEVEL_INFO,
                format!("Steam の起動処理を検出しました (PID: {pid})。準備完了を待機しています..."),
            );
        }
        SteamReadiness::WaitingForLogin { pid } => {
            on_status(STEAM_DETAIL_WAITING_LOGIN);
            last_phase = SteamWaitPhase::WaitingForLogin;
            seen_process = true;
            seen_waiting_login = true;
            on_log(
                LEVEL_WARN,
                format!(
                    "Steam は起動していますが未ログイン状態です (PID: {pid})。Steam へのログインを待機しています..."
                ),
            );
        }
        SteamReadiness::Ready { pid, active_user } => {
            return Ok(SteamEnsureOutcome::AlreadyReady { pid, active_user });
        }
    }

    let wait_start: Instant = Instant::now();
    let mut missing_since: Option<Instant> = None;

    loop {
        if sleep_cancellable(config.poll_interval, config.settle_slice, cancel_flag).await {
            return Err(ERR_STEAM_WAIT_CANCELLED.to_string());
        }

        let current: SteamReadiness = probe().await?;
        if cancel_flag.load(Ordering::Acquire) {
            return Err(ERR_STEAM_WAIT_CANCELLED.to_string());
        }
        match current {
            SteamReadiness::Ready { pid, .. } => {
                seen_process = true;
                missing_since = None;
                if last_phase != SteamWaitPhase::Settling {
                    last_phase = SteamWaitPhase::Settling;
                    on_status(STEAM_DETAIL_SETTLING);
                    on_log(
                        LEVEL_INFO,
                        format!(
                            "Steam のログインを検出しました (PID: {pid})。接続安定化を待機しています..."
                        ),
                    );
                }

                if sleep_cancellable(config.post_login_settle, config.settle_slice, cancel_flag)
                    .await
                {
                    return Err(ERR_STEAM_WAIT_CANCELLED.to_string());
                }

                let settled: SteamReadiness = probe().await?;
                if cancel_flag.load(Ordering::Acquire) {
                    return Err(ERR_STEAM_WAIT_CANCELLED.to_string());
                }
                if let SteamReadiness::Ready {
                    pid: settled_pid,
                    active_user: settled_user,
                } = settled
                {
                    on_log(
                        LEVEL_OK,
                        format!("Steam の準備が完了しました (PID: {settled_pid})"),
                    );
                    return Ok(SteamEnsureOutcome::StartedAndReady {
                        pid: settled_pid,
                        active_user: settled_user,
                        launched_steam,
                    });
                }
            }
            SteamReadiness::WaitingForLogin { pid } => {
                seen_process = true;
                seen_waiting_login = true;
                missing_since = None;
                if last_phase != SteamWaitPhase::WaitingForLogin {
                    last_phase = SteamWaitPhase::WaitingForLogin;
                    on_status(STEAM_DETAIL_WAITING_LOGIN);
                    on_log(
                        LEVEL_WARN,
                        format!(
                            "Steam は起動していますが未ログイン状態です (PID: {pid})。Steam へのログインを待機しています..."
                        ),
                    );
                }
            }
            SteamReadiness::Starting { pid } => {
                seen_process = true;
                missing_since = None;
                if last_phase != SteamWaitPhase::Booting {
                    last_phase = SteamWaitPhase::Booting;
                    on_status(STEAM_DETAIL_STARTING);
                    on_log(
                        LEVEL_INFO,
                        format!("Steam の初期化完了を待機しています (PID: {pid})..."),
                    );
                }
            }
            SteamReadiness::NotRunning => {
                if launched_steam
                    && !seen_process
                    && wait_start.elapsed() >= config.process_appear_timeout
                {
                    return Err(ERR_STEAM_PROCESS_NOT_FOUND.to_string());
                }
                if seen_process {
                    let absent_since: Instant = *missing_since.get_or_insert_with(Instant::now);
                    if absent_since.elapsed() >= config.early_exit_grace {
                        return Err(ERR_STEAM_EXITED_BEFORE_LOGIN.to_string());
                    }
                }
            }
        }

        if wait_start.elapsed() >= config.ready_timeout {
            if seen_waiting_login {
                return Err(ERR_STEAM_LOGIN_TIMEOUT.to_string());
            }
            return Err(ERR_STEAM_START_TIMEOUT.to_string());
        }
    }
}

/// Updates the shared `TrackedProcess` snapshot to [`ProcessLifecycle::StartingSteam`] with
/// `detail` when `generation` still matches, and emits the updated status to the `WebView`.
fn update_starting_steam_status(
    app: &AppHandle,
    tracked: &Arc<Mutex<TrackedProcess>>,
    generation: u64,
    mode_label: &str,
    detail: &'static str,
) {
    let updated_snapshot: Option<ProcessSnapshot> = {
        let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(tracked);
        if guard.generation == generation && guard.launching {
            guard.snapshot = ProcessSnapshot {
                status: ProcessLifecycle::StartingSteam,
                pid: None,
                exit_code: None,
                mode_label: mode_label.to_string(),
                status_detail: Some(detail.to_string()),
            };
            Some(guard.snapshot.clone())
        } else {
            None
        }
    };
    if let Some(snapshot) = updated_snapshot {
        emit_status(app, &snapshot);
    }
}

/// Ensures Steam is running and logged in before spawning `DreadHunger-Win64-Shipping.exe`,
/// launching Steam detached or waiting for sign-in only when `request.allow_steam_launch` is
/// explicitly approved by the user, and streaming non-blocking status/log updates to the `WebView`.
pub async fn ensure_steam_ready(
    app: &AppHandle,
    tracked: &Arc<Mutex<TrackedProcess>>,
    logs: &LogBuffer,
    request: SteamEnsureRequest<'_>,
    cancel_flag: &AtomicBool,
) -> Result<SteamEnsureOutcome, String> {
    let exe_for_launch: PathBuf = request.game_exe_path.to_path_buf();
    ensure_steam_ready_with_ops(
        || async {
            tokio::task::spawn_blocking(probe_steam_readiness)
                .await
                .map_err(|err: tokio::task::JoinError| {
                    format!("Steam 状態確認タスクが中断されました: {err}")
                })
        },
        || {
            let exe_clone: PathBuf = exe_for_launch.clone();
            async move {
                tokio::task::spawn_blocking(move || {
                    let hints: SteamInstallHints = read_steam_install_hints();
                    let target: SteamLaunchTarget =
                        resolve_steam_launch_target(&hints, &exe_clone, Path::is_file);
                    spawn_steam_client(&target)
                })
                .await
                .map_err(|err: tokio::task::JoinError| {
                    format!("Steam 起動タスクが中断されました: {err}")
                })?
            }
        },
        |detail: &'static str| {
            update_starting_steam_status(
                app,
                tracked,
                request.generation,
                request.mode_label,
                detail,
            );
        },
        |level: &'static str, msg: String| {
            record_and_emit_log(app, logs, make_log_event(level, CATEGORY_SYS, "steam", msg));
        },
        SteamWaitConfig::production(),
        request.allow_steam_launch,
        cancel_flag,
    )
    .await
}
