use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, MutexGuard};

use dh_updater::consts::SERVER_LAUNCHER_ASSET_NAME;
use dh_updater::{
    check_available_releases, download_and_verify_update, replace_executable_and_spawn,
    resolve_selected_update_candidate, DownloadedUpdateAsset, UpdateCandidateInfo, UpdateChannel,
    UpdateCheckResult, UpdateProgressCallback, UpdateProgressEvent, UpdateProgressStage,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{mpsc, oneshot, MutexGuard as AsyncMutexGuard};
use tokio::task::{AbortHandle, JoinHandle};
use tokio_util::sync::CancellationToken;

use crate::config::{save_config as persist_config_file, validate_app_config, AppConfig};
use crate::consts::gui::{
    APP_WIKI_URL, EMBEDDED_LICENSE_TEXT, EVENT_APP_UPDATE_PROGRESS, EVENT_CONSOLE_LOG,
    EVENT_SERVER_STATE, GUI_APP_VERSION, MAIN_WINDOW_LABEL, SUPERVISOR_EXIT_TIMEOUT_SECS,
    SUPERVISOR_STOP_TIMEOUT_SECS,
};
use crate::gui::console::dispatch_admin_console_action;
use crate::gui::state::{
    build_validated_match_config, check_server_exe_status, idle_server_monitor_state,
    normalize_picked_exe_path,
};
use crate::gui::supervisor::run_gui_server_supervisor;
use crate::languages;
use crate::mods::{
    prepare_injection_plan, prepare_server_dll_plan, ExtractedServerDll, ResolvedPatchScript,
};
use crate::structs::console::{ConsoleBridge, ConsoleLogRecord, ConsoleLogSink};
use crate::structs::gui::{
    ActiveServerUpdateSlotGuard, ActiveSupervisorHandle, AdminConsoleActionRequestDto,
    AdminConsoleActionResultDto, ConfigSaveResultDto, ConsoleLogEntryDto, GuiAppState,
    GuiSharedData, GuiSnapshot, GuiSupervisorBootstrap, LaunchServerRequestDto, MatchDraftDto,
    PickedFileDto, ServerControlCommand, ServerMonitorStateDto, ServerPhase, UiSessionDraftDto,
};
use crate::structs::languages::{GuiMsg, GuiMsgCode};
use crate::structs::server::{LaunchPlan, MatchConfig};

impl Drop for ActiveServerUpdateSlotGuard {
    /// Clears the active self-update cancellation handle when the update command exits.
    fn drop(&mut self) {
        let mut guard: MutexGuard<'_, Option<Arc<AtomicBool>>> = self
            .slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = None;
    }
}

/// Creates a console log sink that persists records in shared state and emits `dh://console-log` events.
fn build_gui_console_log_sink(app: AppHandle, state: GuiAppState) -> ConsoleLogSink {
    Arc::new(move |record: ConsoleLogRecord| {
        let entry: ConsoleLogEntryDto = state.push_console_log(record);
        let _: Result<(), tauri::Error> = app.emit(EVENT_CONSOLE_LOG, entry);
    })
}

/// Validates a launch request against the active `AppConfig` and constructs a `LaunchPlan`.
fn build_launch_plan_from_state(
    state: &GuiAppState,
    request: &LaunchServerRequestDto,
) -> Result<(AppConfig, LaunchPlan), String> {
    let match_cfg: MatchConfig = build_validated_match_config(request)?;
    let config: AppConfig = state.lock_shared().config.clone();
    validate_app_config(&config)?;

    let server_ports: [u16; 2] = if config.switch_port_on_restart {
        config.server_ports
    } else {
        [config.server_ports[0], config.server_ports[0]]
    };

    let plan: LaunchPlan = LaunchPlan::from_parts(
        config.console_patch_port,
        server_ports,
        config.switch_port_on_restart,
        match_cfg,
    );
    Ok((config, plan))
}

/// Returns the complete initial GUI state snapshot for hydrating the frontend on startup.
#[tauri::command]
pub async fn get_initial_state(state: State<'_, GuiAppState>) -> Result<GuiSnapshot, String> {
    Ok(state.build_snapshot())
}

/// Persists the in-memory UI form draft received from the frontend.
#[tauri::command]
pub async fn sync_ui_draft(
    draft: UiSessionDraftDto,
    state: State<'_, GuiAppState>,
) -> Result<(), String> {
    let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
    guard.ui_draft = draft;
    Ok(())
}

/// Validates and saves `config` to `./launcher_config.json`, returning updated executable status.
#[tauri::command]
pub async fn save_config(
    config: AppConfig,
    auto_restart_watchdog: bool,
    state: State<'_, GuiAppState>,
) -> Result<ConfigSaveResultDto, String> {
    let saved: AppConfig = persist_config_file(&config)?;
    let (server_exe_exists, legacy_frida_dll_detected): (bool, bool) =
        check_server_exe_status(&saved.shipping_executable);

    {
        let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
        guard.config = saved.clone();
        guard.ui_draft.config_draft = saved.clone();
        guard.ui_draft.auto_restart_watchdog = auto_restart_watchdog;
        guard.ui_draft.console_draft.auto_broadcast = saved.auto_broadcast_default;
        guard.server_status.switch_port_on_restart = saved.switch_port_on_restart;
        guard.server_status.server_ports = saved.server_ports;
    }

    Ok(ConfigSaveResultDto {
        config: saved,
        auto_restart_watchdog,
        server_exe_exists,
        legacy_frida_dll_detected,
    })
}

/// Returns default `AppConfig` values without overwriting `./launcher_config.json`.
#[tauri::command]
pub async fn reset_default_config() -> Result<AppConfig, String> {
    Ok(AppConfig::default())
}

/// Opens a native Windows file picker for selecting the dedicated server `.exe`.
#[tauri::command]
pub async fn pick_server_executable(app: AppHandle) -> Result<Option<PickedFileDto>, String> {
    let (tx, rx): (
        oneshot::Sender<Option<FilePath>>,
        oneshot::Receiver<Option<FilePath>>,
    ) = oneshot::channel();
    app.dialog()
        .file()
        .add_filter("Windows Executable", &["exe"])
        .pick_file(move |picked: Option<FilePath>| {
            let _: Result<(), Option<FilePath>> = tx.send(picked);
        });

    let Ok(Some(file_path)): Result<Option<FilePath>, oneshot::error::RecvError> = rx.await else {
        return Ok(None);
    };
    let path_buf: PathBuf = match file_path {
        FilePath::Path(pb) => pb,
        FilePath::Url(url) => url
            .to_file_path()
            .map_err(|()| "選択されたURLをローカルパスに変換できませんでした。".to_string())?,
    };
    let cwd: Option<PathBuf> = std::env::current_dir().ok();
    let normalized: String = normalize_picked_exe_path(&path_buf, cwd.as_deref());
    let process_name: String = path_buf
        .file_name()
        .map_or_default(|s: &std::ffi::OsStr| s.to_string_lossy().to_string());
    let exists: bool = path_buf.is_file();

    Ok(Some(PickedFileDto {
        path: normalized,
        process_name,
        exists,
    }))
}

/// Executes an in-app Admin Console action over the loopback TCP bridge and emits its log entry.
#[tauri::command]
pub async fn execute_admin_console_action(
    request: AdminConsoleActionRequestDto,
    app: AppHandle,
    state: State<'_, GuiAppState>,
) -> Result<AdminConsoleActionResultDto, String> {
    let console_patch_port: u16 = state.lock_shared().config.console_patch_port;
    let bridge: ConsoleBridge = ConsoleBridge::new(console_patch_port);
    let sink: ConsoleLogSink = build_gui_console_log_sink(app, state.inner().clone());
    Ok(dispatch_admin_console_action(&bridge, &sink, &request).await)
}

/// Opens the current working directory containing runtime patch logs in the OS file explorer.
#[tauri::command]
pub async fn open_logs_folder(app: AppHandle) -> Result<(), String> {
    let cwd: PathBuf = std::env::current_dir().map_err(|_: std::io::Error| {
        languages::gui_text(GuiMsgCode::LogDirResolveFailed).to_string()
    })?;
    let cwd_str: String = cwd.to_string_lossy().to_string();
    app.opener()
        .open_path(cwd_str, None::<&str>)
        .map_err(|err: tauri_plugin_opener::Error| {
            let err_s: String = err.to_string();
            languages::render_gui(&GuiMsg::OpenFolderFailed { error_text: &err_s })
        })
}

/// Clears all buffered in-app Admin Console log records.
#[tauri::command]
pub async fn clear_console_logs(state: State<'_, GuiAppState>) -> Result<(), String> {
    state.lock_shared().console_logs.clear();
    Ok(())
}

/// Clears all buffered server supervisor log records.
#[tauri::command]
pub async fn clear_server_logs(state: State<'_, GuiAppState>) -> Result<(), String> {
    state.lock_shared().server_logs.clear();
    Ok(())
}

/// Validates match settings, prepares JS/DLL injection plans, and spawns the server supervisor task.
#[tauri::command]
pub async fn launch_server(
    request: LaunchServerRequestDto,
    app: AppHandle,
    state: State<'_, GuiAppState>,
) -> Result<ServerMonitorStateDto, String> {
    let mut sup_slot: AsyncMutexGuard<'_, Option<ActiveSupervisorHandle>> =
        state.supervisor_handle.lock().await;
    if let Some(existing) = sup_slot.as_ref() {
        if !existing.task.is_finished() {
            return Err(languages::gui_text(GuiMsgCode::ServerAlreadyRunning).to_string());
        }
    }
    let _: Option<ActiveSupervisorHandle> = sup_slot.take();

    let (config, plan): (AppConfig, LaunchPlan) = build_launch_plan_from_state(&state, &request)?;
    if !Path::new(&config.shipping_executable).is_file() {
        return Err(languages::render_gui(&GuiMsg::ServerExeNotFound {
            path: &config.shipping_executable,
        }));
    }

    let patches: Vec<ResolvedPatchScript> = prepare_injection_plan(
        &plan.selected_content_option_numbers,
        &plan.selected_option_numbers,
        plan.console_patch_port,
        None,
    )?;
    let dlls: Vec<ExtractedServerDll> =
        prepare_server_dll_plan(&plan.selected_content_option_numbers, None)?;

    {
        let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
        guard.ui_draft.auto_restart_watchdog = request.auto_restart_watchdog;
        guard.ui_draft.match_draft = MatchDraftDto {
            map_id: request.map_id,
            settings: request.settings,
            selected_content_numbers: plan.selected_content_option_numbers.clone(),
            selected_option_numbers: plan.selected_option_numbers.clone(),
        };
        guard.server_status.phase = ServerPhase::Launching;
        guard.server_status.active_port = Some(plan.server_ports[0]);
        guard.server_status.server_ports = plan.server_ports;
        guard.server_status.switch_port_on_restart = plan.switch_port_on_restart;
        guard.server_status.map_id = Some(plan.map_id.to_string());
        guard.server_status.map_label =
            Some(languages::server_text(plan.map_label_code).to_string());
    }

    let cancel: CancellationToken = CancellationToken::new();
    let (cmd_tx, cmd_rx): (
        mpsc::UnboundedSender<ServerControlCommand>,
        mpsc::UnboundedReceiver<ServerControlCommand>,
    ) = mpsc::unbounded_channel();

    let app_clone: AppHandle = app.clone();
    let state_clone: GuiAppState = state.inner().clone();
    let cancel_clone: CancellationToken = cancel.clone();
    let bootstrap: GuiSupervisorBootstrap = GuiSupervisorBootstrap {
        initial_plan: plan,
        initial_patches: patches,
        initial_dlls: dlls,
        config,
    };
    let task: JoinHandle<()> = tokio::spawn(async move {
        run_gui_server_supervisor(app_clone, state_clone, bootstrap, cancel_clone, cmd_rx).await;
    });

    *sup_slot = Some(ActiveSupervisorHandle {
        cancel,
        cmd_tx,
        task,
    });
    drop(sup_slot);

    let snapshot: ServerMonitorStateDto = state.lock_shared().server_status.clone();
    let _: Result<(), tauri::Error> = app.emit(EVENT_SERVER_STATE, &snapshot);
    Ok(snapshot)
}

/// Queues updated map, rule, and MOD selections for the active supervisor's next round.
#[tauri::command]
pub async fn update_next_round_plan(
    request: LaunchServerRequestDto,
    state: State<'_, GuiAppState>,
) -> Result<String, String> {
    let (_, plan): (AppConfig, LaunchPlan) = build_launch_plan_from_state(&state, &request)?;
    {
        let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
        guard.ui_draft.auto_restart_watchdog = request.auto_restart_watchdog;
        guard.ui_draft.match_draft = MatchDraftDto {
            map_id: request.map_id,
            settings: request.settings,
            selected_content_numbers: plan.selected_content_option_numbers.clone(),
            selected_option_numbers: plan.selected_option_numbers.clone(),
        };
    }

    let sup_slot: AsyncMutexGuard<'_, Option<ActiveSupervisorHandle>> =
        state.supervisor_handle.lock().await;
    let Some(active): Option<&ActiveSupervisorHandle> = sup_slot.as_ref() else {
        return Err(languages::gui_text(GuiMsgCode::ServerNotRunning).to_string());
    };
    active
        .cmd_tx
        .send(ServerControlCommand::UpdateNextPlan(plan))
        .map_err(|_: mpsc::error::SendError<ServerControlCommand>| {
            languages::gui_text(GuiMsgCode::ServerNotRunning).to_string()
        })?;
    Ok(languages::gui_text(GuiMsgCode::NextRoundPlanUpdated).to_string())
}

/// Signals the active supervisor to restart the dedicated server immediately.
#[tauri::command]
pub async fn restart_server_now(state: State<'_, GuiAppState>) -> Result<(), String> {
    let sup_slot: AsyncMutexGuard<'_, Option<ActiveSupervisorHandle>> =
        state.supervisor_handle.lock().await;
    let Some(active): Option<&ActiveSupervisorHandle> = sup_slot.as_ref() else {
        return Err(languages::gui_text(GuiMsgCode::ServerNotRunning).to_string());
    };
    active
        .cmd_tx
        .send(ServerControlCommand::RestartNow)
        .map_err(|_: mpsc::error::SendError<ServerControlCommand>| {
            languages::gui_text(GuiMsgCode::ServerNotRunning).to_string()
        })
}

/// Cancels the post-match auto-restart countdown so the user can edit setup options.
#[tauri::command]
pub async fn cancel_countdown_for_reconfigure(state: State<'_, GuiAppState>) -> Result<(), String> {
    let sup_slot: AsyncMutexGuard<'_, Option<ActiveSupervisorHandle>> =
        state.supervisor_handle.lock().await;
    let Some(active): Option<&ActiveSupervisorHandle> = sup_slot.as_ref() else {
        return Err(languages::gui_text(GuiMsgCode::ServerNotRunning).to_string());
    };
    active
        .cmd_tx
        .send(ServerControlCommand::CancelCountdownForReconfigure)
        .map_err(|_: mpsc::error::SendError<ServerControlCommand>| {
            languages::gui_text(GuiMsgCode::ServerNotRunning).to_string()
        })
}

/// Stops the active server supervisor gracefully, aborting on timeout to prevent leaked tasks.
#[tauri::command]
pub async fn stop_server(app: AppHandle, state: State<'_, GuiAppState>) -> Result<(), String> {
    let existing: Option<ActiveSupervisorHandle> = {
        let mut sup_slot: AsyncMutexGuard<'_, Option<ActiveSupervisorHandle>> =
            state.supervisor_handle.lock().await;
        sup_slot.take()
    };
    let Some(handle): Option<ActiveSupervisorHandle> = existing else {
        return Ok(());
    };

    {
        let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
        guard.server_status.phase = ServerPhase::Stopping;
    }
    let snapshot: ServerMonitorStateDto = state.lock_shared().server_status.clone();
    let _: Result<(), tauri::Error> = app.emit(EVENT_SERVER_STATE, &snapshot);

    handle.cancel.cancel();
    let abort_handle: AbortHandle = handle.task.abort_handle();
    let wait_res: Result<Result<(), tokio::task::JoinError>, tokio::time::error::Elapsed> =
        tokio::time::timeout(
            std::time::Duration::from_secs(SUPERVISOR_STOP_TIMEOUT_SECS),
            handle.task,
        )
        .await;
    if wait_res.is_err() {
        abort_handle.abort();
        let stopped_snapshot: ServerMonitorStateDto = {
            let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
            let last_log_file: Option<String> = guard.server_status.current_patch_log_file.clone();
            let mut stopped: ServerMonitorStateDto = idle_server_monitor_state(&guard.config);
            stopped.current_patch_log_file = last_log_file;
            guard.server_status = stopped.clone();
            stopped
        };
        let _: Result<(), tauri::Error> = app.emit(EVENT_SERVER_STATE, &stopped_snapshot);
    }
    Ok(())
}

/// Returns the compile-time embedded repository `LICENSE` text for the offline modal.
#[tauri::command]
pub async fn get_license_text() -> Result<String, String> {
    Ok(EMBEDDED_LICENSE_TEXT.to_string())
}

/// Opens the compile-time bundled official Japanese Wiki URL in the default browser.
#[tauri::command]
pub async fn open_wiki_url() -> Result<(), String> {
    tokio::task::spawn_blocking(|| dh_win32::shell_open_https_url(APP_WIKI_URL))
        .await
        .map_err(|err: tokio::task::JoinError| format!("Wiki 起動タスクが中断されました: {err}"))?
        .map_err(|err: dh_win32::Win32Error| {
            format!("公式 Wiki をブラウザで開けませんでした: {err}")
        })
}

/// Queries GitHub for the latest official Release and Pre-Release of `DH_ServerLauncher.exe`.
#[tauri::command]
pub async fn check_launcher_update(
    state: State<'_, GuiAppState>,
) -> Result<UpdateCheckResult, String> {
    let result: UpdateCheckResult = tokio::task::spawn_blocking(|| {
        check_available_releases(GUI_APP_VERSION, SERVER_LAUNCHER_ASSET_NAME)
    })
    .await
    .map_err(|err: tokio::task::JoinError| format!("更新確認タスクが中断されました: {err}"))??;

    {
        let mut pending: MutexGuard<'_, Option<UpdateCheckResult>> = state
            .pending_update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *pending = Some(result.clone());
    }
    Ok(result)
}

/// Downloads, verifies (SHA-256 + x64 PE), atomically replaces, and relaunches `DH_ServerLauncher.exe`
/// from the user-selected channel of the previously checked GitHub Releases.
#[tauri::command]
pub async fn apply_launcher_update(
    app: AppHandle,
    state: State<'_, GuiAppState>,
    channel: UpdateChannel,
    target_tag: Option<String>,
) -> Result<(), String> {
    let server_busy: bool = {
        let mut sup_slot: AsyncMutexGuard<'_, Option<ActiveSupervisorHandle>> =
            state.supervisor_handle.lock().await;
        if sup_slot
            .as_ref()
            .is_some_and(|handle: &ActiveSupervisorHandle| handle.task.is_finished())
        {
            let _: Option<ActiveSupervisorHandle> = sup_slot.take();
        }
        sup_slot.is_some()
    };
    if server_busy || state.lock_shared().server_status.phase != ServerPhase::Stopped {
        return Err(
            "サーバー稼働中またはカウントダウン中は自動更新を実行できません。先にサーバーを停止してください。"
                .to_string(),
        );
    }

    let update_info: UpdateCandidateInfo = {
        let cached_guard: MutexGuard<'_, Option<UpdateCheckResult>> = state
            .pending_update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cached: &UpdateCheckResult = cached_guard.as_ref().ok_or_else(|| {
            "更新情報が見つかりません。先に更新確認を実行してください。".to_string()
        })?;
        resolve_selected_update_candidate(cached, channel, target_tag.as_deref())?.clone()
    };

    let cancel_flag: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    {
        let mut slot: MutexGuard<'_, Option<Arc<AtomicBool>>> = state
            .update_cancel
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            return Err("自動更新は既に実行中です。".to_string());
        }
        *slot = Some(Arc::clone(&cancel_flag));
    }
    let _slot_guard: ActiveServerUpdateSlotGuard = ActiveServerUpdateSlotGuard {
        slot: Arc::clone(&state.update_cancel),
    };

    let current_exe: PathBuf = std::env::current_exe().map_err(|err: std::io::Error| {
        format!("現在の実行ファイルパスを取得できませんでした: {err}")
    })?;

    let emit_app: AppHandle = app.clone();
    let on_progress: UpdateProgressCallback = Arc::new(move |ev: UpdateProgressEvent| {
        let _: Result<(), tauri::Error> = emit_app.emit(EVENT_APP_UPDATE_PROGRESS, &ev);
    });

    let dl_exe: PathBuf = current_exe.clone();
    let dl_info: UpdateCandidateInfo = update_info.clone();
    let dl_cancel: Arc<AtomicBool> = Arc::clone(&cancel_flag);
    let dl_cb: UpdateProgressCallback = Arc::clone(&on_progress);

    let dl_res: Result<DownloadedUpdateAsset, String> = tokio::task::spawn_blocking(move || {
        download_and_verify_update(&dl_exe, &dl_info, &dl_cancel, &dl_cb)
    })
    .await
    .map_err(|err: tokio::task::JoinError| {
        format!("更新ダウンロードタスクが中断されました: {err}")
    })?;

    let downloaded: DownloadedUpdateAsset = match dl_res {
        Ok(asset) => asset,
        Err(err) => {
            let fail_stage: UpdateProgressStage = if cancel_flag.load(Ordering::Acquire) {
                UpdateProgressStage::Cancelled
            } else {
                UpdateProgressStage::Failed
            };
            let _: Result<(), tauri::Error> = app.emit(
                EVENT_APP_UPDATE_PROGRESS,
                &UpdateProgressEvent {
                    stage: fail_stage,
                    downloaded_bytes: 0,
                    total_bytes: None,
                    percent: None,
                    speed_bps: 0,
                    message: err.clone(),
                },
            );
            return Err(err);
        }
    };

    let _: Result<(), tauri::Error> = app.emit(
        EVENT_APP_UPDATE_PROGRESS,
        &UpdateProgressEvent {
            stage: UpdateProgressStage::Applying,
            downloaded_bytes: downloaded.bytes_written,
            total_bytes: Some(downloaded.bytes_written),
            percent: Some(100),
            speed_bps: 0,
            message: "新しいランチャーを適用しています...".to_string(),
        },
    );

    if let Err(err) = replace_executable_and_spawn(&current_exe, &downloaded.temp_path, true) {
        let _: Result<(), tauri::Error> = app.emit(
            EVENT_APP_UPDATE_PROGRESS,
            &UpdateProgressEvent {
                stage: UpdateProgressStage::Failed,
                downloaded_bytes: downloaded.bytes_written,
                total_bytes: Some(downloaded.bytes_written),
                percent: Some(100),
                speed_bps: 0,
                message: err.clone(),
            },
        );
        return Err(err);
    }

    let channel_label: &str = match update_info.channel {
        UpdateChannel::Release => "正式リリース",
        UpdateChannel::Prerelease => "プレリリース",
    };

    let _: Result<(), tauri::Error> = app.emit(
        EVENT_APP_UPDATE_PROGRESS,
        &UpdateProgressEvent {
            stage: UpdateProgressStage::Restarting,
            downloaded_bytes: downloaded.bytes_written,
            total_bytes: Some(downloaded.bytes_written),
            percent: Some(100),
            speed_bps: 0,
            message: format!(
                "{} ({channel_label}) への更新が完了しました。ランチャーを再起動しています...",
                update_info.tag_name
            ),
        },
    );

    let shutdown_app: AppHandle = app.clone();
    let _exit_task: tauri::async_runtime::JoinHandle<()> =
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            shutdown_app.exit(0);
        });
    Ok(())
}

/// Signals cancellation for an in-flight self-update download.
#[tauri::command]
pub async fn cancel_launcher_update(state: State<'_, GuiAppState>) -> Result<bool, String> {
    let slot: MutexGuard<'_, Option<Arc<AtomicBool>>> = state
        .update_cancel
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(flag) = slot.as_ref() {
        flag.store(true, Ordering::Release);
        return Ok(true);
    }
    Ok(false)
}

/// Minimizes the frameless main Tauri window.
#[tauri::command]
pub async fn window_minimize(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _: tauri::Result<()> = window.minimize();
    }
    Ok(())
}

/// Shuts down active supervisor tasks and closes the frameless main window.
#[tauri::command]
pub async fn window_close(app: AppHandle, state: State<'_, GuiAppState>) -> Result<(), String> {
    shutdown_all_services(state.inner()).await;
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _: tauri::Result<()> = window.close();
    }
    Ok(())
}

/// Gracefully shuts down any active game server supervisor on app exit, aborting if timed out so
/// zero background tasks leak past process exit.
pub async fn shutdown_all_services(state: &GuiAppState) {
    let existing_sup: Option<ActiveSupervisorHandle> = {
        let mut sup_slot: AsyncMutexGuard<'_, Option<ActiveSupervisorHandle>> =
            state.supervisor_handle.lock().await;
        sup_slot.take()
    };
    if let Some(handle) = existing_sup {
        handle.cancel.cancel();
        let abort_handle: AbortHandle = handle.task.abort_handle();
        let wait_res: Result<Result<(), tokio::task::JoinError>, tokio::time::error::Elapsed> =
            tokio::time::timeout(
                std::time::Duration::from_secs(SUPERVISOR_EXIT_TIMEOUT_SECS),
                handle.task,
            )
            .await;
        if wait_res.is_err() {
            abort_handle.abort();
        }
    }
}
