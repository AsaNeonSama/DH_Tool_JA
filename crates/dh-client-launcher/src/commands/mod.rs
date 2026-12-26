use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dh_updater::consts::CLIENT_LAUNCHER_ASSET_NAME;
use dh_updater::{
    check_available_releases, download_and_verify_update, replace_executable_and_spawn,
    resolve_selected_update_candidate, DownloadedUpdateAsset, UpdateCandidateInfo, UpdateChannel,
    UpdateCheckResult, UpdateProgressCallback, UpdateProgressEvent, UpdateProgressStage,
};
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::oneshot;

use crate::builtin_dlls::builtin_dll_catalog;
use crate::config::{
    evaluate_file_statuses, format_missing_exe_diagnostics, normalize_display_path, save_config_in,
};
use crate::consts::app::{
    APP_LICENSE_TEXT, APP_LICENSE_URL, APP_VERSION, APP_WIKI_URL, CLIENT_APP_INSTANCE_MUTEX_NAME,
};
use crate::consts::config::{CONFIG_FILE_NAME, EXE_FILE_EXTENSION};
use crate::consts::events::{
    CATEGORY_PAK, CATEGORY_SYS, EVENT_APP_UPDATE_PROGRESS, EVENT_PAK_MOD_PROGRESS, LEVEL_ERR,
    LEVEL_INFO, LEVEL_OK, LEVEL_WARN,
};
use crate::consts::messages::{DIALOG_FILTER_EXE, DIALOG_TITLE_EXE};
use crate::discovery::auto_detect_client_exe;
use crate::instance_guard::try_acquire_app_instance;
use crate::launcher::{
    clear_buffered_logs, launch_client_process, lock_mutex_recover, make_log_event,
    record_and_emit_log, snapshot_buffered_logs, sync_running_game_state, terminate_client_process,
};
use crate::pak_mods::{
    begin_pak_download_slot, delete_managed_pak_mod, download_and_install_pak_mod,
    evaluate_pak_mods_overview, evaluate_single_pak_mod_status, find_manifest_entry,
    find_manifest_entry_with_base, is_pak_download_active, open_managed_pak_folder,
    repair_pak_mod_signature, signal_cancel_pak_download,
};
use crate::steam::probe_steam_readiness;
use crate::structs::builtin_dlls::BuiltinDllMeta;
use crate::structs::config::{FileStatuses, LauncherConfig};
use crate::structs::discovery::AutoDetectResponse;
use crate::structs::launcher::{LauncherLogEvent, ProcessSnapshot};
use crate::structs::pak_mods::{
    ActiveDownloadGuard, PakDownloadProgressEvent, PakModManifestEntry, PakModStatusItem,
    PakModsOverview, PakProgressCallback,
};
use crate::structs::state::{
    ActiveUpdateSlotGuard, AppInstanceGuard, AppState, LaunchOutcome, LauncherStateResponse,
    LogBuffer, TrackedProcess,
};
use crate::structs::steam::{SteamReadiness, SteamStatusSnapshot};

impl Drop for ActiveUpdateSlotGuard {
    /// Clears the active self-update cancellation handle when the update command exits.
    fn drop(&mut self) {
        let mut guard: std::sync::MutexGuard<'_, Option<Arc<AtomicBool>>> =
            lock_mutex_recover(&self.slot);
        *guard = None;
    }
}

/// Collects the immediate UI state snapshot (config, file status, live process, logs, built-ins)
/// without blocking on heavy PAK SHA-512 hashing (evaluated asynchronously via `get_pak_mods_status`).
fn snapshot_state(
    app: Option<&AppHandle>,
    state: &AppState,
) -> Result<LauncherStateResponse, String> {
    let config: LauncherConfig = lock_mutex_recover(&state.config).clone();
    let statuses: FileStatuses = evaluate_file_statuses(&state.base_dir, &config);
    let process: ProcessSnapshot =
        sync_running_game_state(app, &state.tracked, &state.logs, &config.exe_path)?;
    let logs: Vec<LauncherLogEvent> = snapshot_buffered_logs(&state.logs);
    let builtin_meta: Vec<BuiltinDllMeta> = builtin_dll_catalog();

    Ok(LauncherStateResponse {
        config,
        statuses,
        process,
        logs,
        builtin_meta,
        pak_mods: None,
        license_url: APP_LICENSE_URL.to_string(),
        wiki_url: APP_WIKI_URL.to_string(),
        version: APP_VERSION.to_string(),
    })
}

/// Tauri command returning initial launcher state, buffered logs, and embedded DLL metadata.
#[tauri::command]
pub async fn get_initial_state(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LauncherStateResponse, String> {
    snapshot_state(Some(&app), state.inner())
}

/// Tauri command synchronizing in-memory draft configuration and re-checking executable existence.
#[tauri::command]
pub async fn sync_config_draft(
    state: State<'_, AppState>,
    config: LauncherConfig,
) -> Result<FileStatuses, String> {
    let inner: &AppState = state.inner();
    let statuses: FileStatuses = evaluate_file_statuses(&inner.base_dir, &config);
    {
        let mut guard: std::sync::MutexGuard<'_, LauncherConfig> =
            lock_mutex_recover(&inner.config);
        *guard = config;
    }
    Ok(statuses)
}

/// Tauri command persisting configuration to disk and returning the refreshed launcher state.
#[tauri::command]
pub async fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: LauncherConfig,
) -> Result<LauncherStateResponse, String> {
    let inner: &AppState = state.inner();
    save_config_in(&inner.base_dir, &config)?;
    {
        let mut guard: std::sync::MutexGuard<'_, LauncherConfig> =
            lock_mutex_recover(&inner.config);
        *guard = config;
    }
    snapshot_state(Some(&app), inner)
}

/// Tauri command clearing the backend reload-resilient log buffer.
#[tauri::command]
pub async fn clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    clear_buffered_logs(&state.inner().logs);
    Ok(())
}

/// Tauri command refreshing executable file status and live process tracking state.
#[tauri::command]
pub async fn refresh_file_statuses(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LauncherStateResponse, String> {
    snapshot_state(Some(&app), state.inner())
}

/// Tauri command auto-detecting `DreadHunger-Win64-Shipping.exe` across relative and Steam paths.
#[tauri::command]
pub async fn auto_detect_exe(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AutoDetectResponse, String> {
    let inner: &AppState = state.inner();
    let res: AutoDetectResponse = auto_detect_client_exe(&inner.base_dir, true);
    if let Some(ref found_path) = res.found {
        record_and_emit_log(
            &app,
            &inner.logs,
            make_log_event(
                LEVEL_OK,
                CATEGORY_SYS,
                "auto-detect",
                format!("実行ファイルを検出: {found_path}"),
            ),
        );
    } else {
        let configured_exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
        let has_config: bool = inner.base_dir.join(CONFIG_FILE_NAME).is_file();
        let (warn_line, info_line): (String, String) = format_missing_exe_diagnostics(
            &inner.base_resolution,
            &configured_exe_path,
            has_config,
        );
        record_and_emit_log(
            &app,
            &inner.logs,
            make_log_event(LEVEL_WARN, CATEGORY_SYS, "exe-diag", warn_line),
        );
        record_and_emit_log(
            &app,
            &inner.logs,
            make_log_event(LEVEL_INFO, CATEGORY_SYS, "exe-diag", info_line),
        );
    }
    Ok(res)
}

/// Tauri command opening a native file dialog to select the target client `.exe`.
#[tauri::command]
pub async fn pick_exe_file(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let base_dir: PathBuf = state.inner().base_dir.clone();
    let (tx, rx): (
        oneshot::Sender<Option<FilePath>>,
        oneshot::Receiver<Option<FilePath>>,
    ) = oneshot::channel();

    app.dialog()
        .file()
        .set_title(DIALOG_TITLE_EXE)
        .add_filter(DIALOG_FILTER_EXE, &[EXE_FILE_EXTENSION])
        .pick_file(move |picked: Option<FilePath>| {
            let _ = tx.send(picked);
        });

    let picked: Option<FilePath> = rx.await.map_err(|_: oneshot::error::RecvError| {
        "ファイル選択ダイアログが中断されました".to_string()
    })?;

    let Some(file_path): Option<FilePath> = picked else {
        return Ok(None);
    };
    let path_buf: PathBuf = match file_path.into_path() {
        Ok(path) => path,
        Err(err) => return Err(format!("選択パスの解決に失敗しました: {err}")),
    };
    Ok(Some(normalize_display_path(&base_dir, &path_buf)))
}

/// Read-only Tauri command probing whether the local Steam client is running and signed in so the
/// UI can ask the user for explicit consent before launching or waiting for Steam.
#[tauri::command]
pub async fn check_steam_status() -> Result<SteamStatusSnapshot, String> {
    let readiness: SteamReadiness = tokio::task::spawn_blocking(probe_steam_readiness)
        .await
        .map_err(|err: tokio::task::JoinError| {
            format!("Steam 状態確認タスクが中断されました: {err}")
        })?;
    Ok(SteamStatusSnapshot::from(readiness))
}

/// Tauri command spawning and injecting the configured game client on an independent async task.
/// Never auto-starts Steam unless `allow_steam_launch` is explicitly `Some(true)`.
#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    allow_steam_launch: Option<bool>,
) -> Result<ProcessSnapshot, String> {
    let inner: &AppState = state.inner();
    let base_dir: PathBuf = inner.base_dir.clone();
    let config: LauncherConfig = lock_mutex_recover(&inner.config).clone();
    let tracked: Arc<std::sync::Mutex<TrackedProcess>> = Arc::clone(&inner.tracked);
    let logs: LogBuffer = Arc::clone(&inner.logs);
    let launch_cancel: Arc<std::sync::Mutex<Option<Arc<AtomicBool>>>> =
        Arc::clone(&inner.launch_cancel);
    let allow_steam: bool = allow_steam_launch.unwrap_or(false);

    // Run injection on an independent async task so reloading the WebView mid-injection
    // never cancels or interrupts the launch/injection lifecycle.
    let (tx, rx): (
        oneshot::Sender<LaunchOutcome>,
        oneshot::Receiver<LaunchOutcome>,
    ) = oneshot::channel();
    let _task: tauri::async_runtime::JoinHandle<()> = tauri::async_runtime::spawn(async move {
        let outcome: LaunchOutcome = launch_client_process(
            app,
            base_dir,
            config,
            tracked,
            logs,
            launch_cancel,
            allow_steam,
        )
        .await;
        let _ = tx.send(outcome);
    });

    rx.await
        .map_err(|_: oneshot::error::RecvError| "起動タスクが中断されました".to_string())?
}

/// Tauri command signaling cancellation for an in-flight Steam startup/login wait without killing Steam.
#[tauri::command]
pub async fn cancel_launch(state: State<'_, AppState>) -> Result<bool, String> {
    let slot: std::sync::MutexGuard<'_, Option<Arc<AtomicBool>>> =
        lock_mutex_recover(&state.inner().launch_cancel);
    if let Some(flag) = slot.as_ref() {
        flag.store(true, Ordering::Release);
        return Ok(true);
    }
    Ok(false)
}

/// Tauri command forcefully terminating the currently tracked game client process.
#[tauri::command]
pub async fn terminate_game(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ProcessSnapshot, String> {
    let inner: &AppState = state.inner();
    let tracked: Arc<std::sync::Mutex<TrackedProcess>> = Arc::clone(&inner.tracked);
    let logs: LogBuffer = Arc::clone(&inner.logs);
    terminate_client_process(app, tracked, logs).await
}

/// Tauri command querying and reconciling the current OS-wide game process status.
#[tauri::command]
pub async fn get_process_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ProcessSnapshot, String> {
    let inner: &AppState = state.inner();
    let exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
    sync_running_game_state(Some(&app), &inner.tracked, &inner.logs, &exe_path)
}

/// Tauri command returning the compile-time embedded `DH_Tool_JA` license text.
#[tauri::command]
pub async fn get_license_text() -> Result<String, String> {
    Ok(APP_LICENSE_TEXT.to_string())
}

/// Tauri command opening the compile-time bundled official Japanese Wiki URL in the default browser.
#[tauri::command]
pub async fn open_wiki_url() -> Result<(), String> {
    tokio::task::spawn_blocking(|| dh_win32::shell_open_https_url(APP_WIKI_URL))
        .await
        .map_err(|err: tokio::task::JoinError| format!("Wiki 起動タスクが中断されました: {err}"))?
        .map_err(|err: dh_win32::Win32Error| {
            format!("公式 Wiki をブラウザで開けませんでした: {err}")
        })
}

/// Tauri command re-verifying all catalogued client PAK MODs under `~dh_tool_mods`.
#[tauri::command]
pub async fn get_pak_mods_status(state: State<'_, AppState>) -> Result<PakModsOverview, String> {
    let inner: &AppState = state.inner();
    let base_dir: PathBuf = inner.base_dir.clone();
    let exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
    tokio::task::spawn_blocking(move || evaluate_pak_mods_overview(&base_dir, &exe_path))
        .await
        .map_err(|err: tokio::task::JoinError| format!("PAK MOD 検証タスクが中断されました: {err}"))
}

/// Tauri command re-verifying a single catalogued client PAK MOD without touching sibling MODs.
#[tauri::command]
pub async fn verify_single_pak_mod(
    state: State<'_, AppState>,
    mod_id: String,
) -> Result<PakModStatusItem, String> {
    let inner: &AppState = state.inner();
    if is_pak_download_active(&inner.pak_downloads, &mod_id) {
        return Err("ダウンロード実行中のため再検証できません。".to_string());
    }
    let base_dir: PathBuf = inner.base_dir.clone();
    let exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
    tokio::task::spawn_blocking(move || {
        evaluate_single_pak_mod_status(&base_dir, &exe_path, &mod_id)
    })
    .await
    .map_err(|err: tokio::task::JoinError| format!("PAK MOD 検証タスクが中断されました: {err}"))?
}

/// Tauri command downloading, SHA-512 verifying, and installing a catalogued PAK MOD from Cloudflare R2.
#[tauri::command]
pub async fn download_pak_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    mod_id: String,
) -> Result<PakModsOverview, String> {
    let inner: &AppState = state.inner();
    let (r2_base_url, entry): (String, PakModManifestEntry) =
        find_manifest_entry_with_base(&mod_id)?;
    let (cancel_flag, download_guard): (Arc<AtomicBool>, ActiveDownloadGuard) =
        begin_pak_download_slot(&inner.pak_downloads, &entry.id)?;

    let base_dir: PathBuf = inner.base_dir.clone();
    let exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
    let logs: LogBuffer = Arc::clone(&inner.logs);

    record_and_emit_log(
        &app,
        &logs,
        make_log_event(
            LEVEL_INFO,
            CATEGORY_PAK,
            &entry.id,
            format!(
                "PAK MOD「{}」({}) のダウンロードを開始します...",
                entry.name, entry.pak_filename
            ),
        ),
    );

    let emit_app: AppHandle = app.clone();
    let on_progress: PakProgressCallback = Arc::new(move |ev: PakDownloadProgressEvent| {
        let _ = emit_app.emit(EVENT_PAK_MOD_PROGRESS, ev);
    });

    let task_entry: PakModManifestEntry = entry.clone();
    let task_base: PathBuf = base_dir.clone();
    let task_exe: String = exe_path.clone();
    let download_result: Result<u64, String> = tokio::task::spawn_blocking(move || {
        let _guard: ActiveDownloadGuard = download_guard;
        download_and_install_pak_mod(
            &task_base,
            &task_exe,
            &r2_base_url,
            &task_entry,
            &cancel_flag,
            &on_progress,
        )
    })
    .await
    .map_err(|err: tokio::task::JoinError| {
        format!("PAK MOD ダウンロードタスクが中断されました: {err}")
    })?;

    match download_result {
        Ok(bytes) => {
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(
                    LEVEL_OK,
                    CATEGORY_PAK,
                    &entry.id,
                    format!(
                        "PAK MOD「{}」({}) の導入・SHA-512・公式署名検証が完了しました ({bytes} B)",
                        entry.name, entry.pak_filename
                    ),
                ),
            );
            let overview: PakModsOverview = tokio::task::spawn_blocking(move || {
                evaluate_pak_mods_overview(&base_dir, &exe_path)
            })
            .await
            .map_err(|err: tokio::task::JoinError| {
                format!("PAK MOD 再検証タスクが中断されました: {err}")
            })?;
            Ok(overview)
        }
        Err(err_msg) => {
            let level: &str = if err_msg.contains("キャンセル") {
                LEVEL_WARN
            } else {
                LEVEL_ERR
            };
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(level, CATEGORY_PAK, &entry.id, err_msg.clone()),
            );
            Err(err_msg)
        }
    }
}

/// Tauri command signaling cancellation of an active PAK MOD download.
#[tauri::command]
pub async fn cancel_pak_mod_download(
    state: State<'_, AppState>,
    mod_id: String,
) -> Result<bool, String> {
    Ok(signal_cancel_pak_download(
        &state.inner().pak_downloads,
        &mod_id,
    ))
}

/// Tauri command locally repairing a verified PAK MOD's `.sig` file from official `DreadHunger-WindowsNoEditor.sig`.
#[tauri::command]
pub async fn repair_pak_mod_sig(
    app: AppHandle,
    state: State<'_, AppState>,
    mod_id: String,
) -> Result<PakModsOverview, String> {
    let inner: &AppState = state.inner();
    if is_pak_download_active(&inner.pak_downloads, &mod_id) {
        return Err("ダウンロード実行中のため署名修復できません。".to_string());
    }
    let entry: PakModManifestEntry = find_manifest_entry(&mod_id)?;
    let base_dir: PathBuf = inner.base_dir.clone();
    let exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
    let logs: LogBuffer = Arc::clone(&inner.logs);

    let repair_base: PathBuf = base_dir.clone();
    let repair_exe: String = exe_path.clone();
    let repair_entry: PakModManifestEntry = entry.clone();
    let sig_path: PathBuf = tokio::task::spawn_blocking(move || {
        repair_pak_mod_signature(&repair_base, &repair_exe, &repair_entry)
    })
    .await
    .map_err(|err: tokio::task::JoinError| format!("署名修復タスクが中断されました: {err}"))??;

    record_and_emit_log(
        &app,
        &logs,
        make_log_event(
            LEVEL_OK,
            CATEGORY_PAK,
            &entry.id,
            format!(
                "PAK MOD「{}」の公式署名ファイルを修復しました ({})",
                entry.name,
                sig_path.display()
            ),
        ),
    );

    tokio::task::spawn_blocking(move || evaluate_pak_mods_overview(&base_dir, &exe_path))
        .await
        .map_err(|err: tokio::task::JoinError| {
            format!("PAK MOD 再検証タスクが中断されました: {err}")
        })
}

/// Tauri command deleting a managed PAK MOD (`.pak` / `.sig` / `.part`) strictly inside `~dh_tool_mods`.
#[tauri::command]
pub async fn delete_pak_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    mod_id: String,
) -> Result<PakModsOverview, String> {
    let inner: &AppState = state.inner();
    if is_pak_download_active(&inner.pak_downloads, &mod_id) {
        return Err(
            "ダウンロード実行中のため削除できません。先にキャンセルしてください。".to_string(),
        );
    }
    let entry: PakModManifestEntry = find_manifest_entry(&mod_id)?;
    let base_dir: PathBuf = inner.base_dir.clone();
    let exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
    let logs: LogBuffer = Arc::clone(&inner.logs);

    let del_base: PathBuf = base_dir.clone();
    let del_exe: String = exe_path.clone();
    let del_entry: PakModManifestEntry = entry.clone();
    let removed: usize = tokio::task::spawn_blocking(move || {
        delete_managed_pak_mod(&del_base, &del_exe, &del_entry)
    })
    .await
    .map_err(|err: tokio::task::JoinError| {
        format!("PAK MOD 削除タスクが中断されました: {err}")
    })??;

    record_and_emit_log(
        &app,
        &logs,
        make_log_event(
            LEVEL_WARN,
            CATEGORY_PAK,
            &entry.id,
            format!(
                "PAK MOD「{}」を削除しました ({removed} ファイル)",
                entry.name
            ),
        ),
    );

    tokio::task::spawn_blocking(move || evaluate_pak_mods_overview(&base_dir, &exe_path))
        .await
        .map_err(|err: tokio::task::JoinError| {
            format!("PAK MOD 再検証タスクが中断されました: {err}")
        })
}

/// Tauri command opening the isolated `~dh_tool_mods` directory in Windows Explorer.
#[tauri::command]
pub async fn open_pak_mods_folder(state: State<'_, AppState>) -> Result<String, String> {
    let inner: &AppState = state.inner();
    let base_dir: PathBuf = inner.base_dir.clone();
    let exe_path: String = lock_mutex_recover(&inner.config).exe_path.clone();
    let opened: PathBuf =
        tokio::task::spawn_blocking(move || open_managed_pak_folder(&base_dir, &exe_path))
            .await
            .map_err(|err: tokio::task::JoinError| {
                format!("フォルダ起動タスクが中断されました: {err}")
            })??;
    Ok(opened.display().to_string())
}

/// Tauri command querying GitHub for the latest official Release and Pre-Release of `DH_ClientLauncher.exe`.
#[tauri::command]
pub async fn check_launcher_update(
    state: State<'_, AppState>,
) -> Result<UpdateCheckResult, String> {
    let result: UpdateCheckResult = tokio::task::spawn_blocking(|| {
        check_available_releases(APP_VERSION, CLIENT_LAUNCHER_ASSET_NAME)
    })
    .await
    .map_err(|err: tokio::task::JoinError| format!("更新確認タスクが中断されました: {err}"))??;

    {
        let mut pending: std::sync::MutexGuard<'_, Option<UpdateCheckResult>> =
            lock_mutex_recover(&state.inner().pending_update);
        *pending = Some(result.clone());
    }
    Ok(result)
}

/// Tauri command downloading, verifying (SHA-256 + x64 PE), atomically replacing, and relaunching
/// `DH_ClientLauncher.exe` from the user-selected channel of the previously checked GitHub Releases.
#[tauri::command]
pub async fn apply_launcher_update(
    app: AppHandle,
    state: State<'_, AppState>,
    channel: UpdateChannel,
    target_tag: Option<String>,
) -> Result<(), String> {
    let inner: &AppState = state.inner();
    if lock_mutex_recover(&inner.tracked).launching {
        return Err("ゲーム起動・注入処理中は自動更新を実行できません。".to_string());
    }
    if !lock_mutex_recover(&inner.pak_downloads).is_empty() {
        return Err(
            "PAK MOD のダウンロード中は自動更新を実行できません。完了またはキャンセル後に再試行してください。"
                .to_string(),
        );
    }

    let update_info: UpdateCandidateInfo = {
        let cached_guard: std::sync::MutexGuard<'_, Option<UpdateCheckResult>> =
            lock_mutex_recover(&inner.pending_update);
        let cached: &UpdateCheckResult = cached_guard.as_ref().ok_or_else(|| {
            "更新情報が見つかりません。先に更新確認を実行してください。".to_string()
        })?;
        resolve_selected_update_candidate(cached, channel, target_tag.as_deref())?.clone()
    };

    let cancel_flag: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    {
        let mut slot: std::sync::MutexGuard<'_, Option<Arc<AtomicBool>>> =
            lock_mutex_recover(&inner.update_cancel);
        if slot.is_some() {
            return Err("自動更新は既に実行中です。".to_string());
        }
        *slot = Some(Arc::clone(&cancel_flag));
    }
    let _slot_guard: ActiveUpdateSlotGuard = ActiveUpdateSlotGuard {
        slot: Arc::clone(&inner.update_cancel),
    };

    let current_exe: PathBuf = std::env::current_exe().map_err(|err: std::io::Error| {
        format!("現在の実行ファイルパスを取得できませんでした: {err}")
    })?;

    let emit_app: AppHandle = app.clone();
    let on_progress: UpdateProgressCallback = Arc::new(move |ev: UpdateProgressEvent| {
        let _ = emit_app.emit(EVENT_APP_UPDATE_PROGRESS, &ev);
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
            let _ = app.emit(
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

    let _ = app.emit(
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

    // Release the single-instance mutex right before spawning the updated executable so the new
    // process acquires ownership immediately instead of treating this exiting process as active.
    {
        let mut guard: std::sync::MutexGuard<'_, Option<AppInstanceGuard>> =
            lock_mutex_recover(&inner.instance_guard);
        let _: Option<AppInstanceGuard> = guard.take();
    }

    if let Err(err) = replace_executable_and_spawn(&current_exe, &downloaded.temp_path, true) {
        if let Ok(Some(reacquired)) = try_acquire_app_instance(CLIENT_APP_INSTANCE_MUTEX_NAME) {
            let mut guard: std::sync::MutexGuard<'_, Option<AppInstanceGuard>> =
                lock_mutex_recover(&inner.instance_guard);
            *guard = Some(reacquired);
        }
        let _ = app.emit(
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

    record_and_emit_log(
        &app,
        &inner.logs,
        make_log_event(
            LEVEL_OK,
            CATEGORY_SYS,
            "updater",
            format!(
                "DH_ClientLauncher を {channel_label} ({}) へ更新しました。再起動します...",
                update_info.tag_name
            ),
        ),
    );
    let _ = app.emit(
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

/// Tauri command signaling cancellation for an in-flight self-update download.
#[tauri::command]
pub async fn cancel_launcher_update(state: State<'_, AppState>) -> Result<bool, String> {
    let slot: std::sync::MutexGuard<'_, Option<Arc<AtomicBool>>> =
        lock_mutex_recover(&state.inner().update_cancel);
    if let Some(flag) = slot.as_ref() {
        flag.store(true, Ordering::Release);
        return Ok(true);
    }
    Ok(false)
}

/// Tauri command initiating frameless window dragging on single primary pointer press.
#[tauri::command]
pub async fn window_start_dragging(window: WebviewWindow) -> Result<(), String> {
    window
        .start_dragging()
        .map_err(|err: tauri::Error| format!("ウィンドウのドラッグ開始に失敗しました: {err}"))
}

/// Tauri command minimizing the main launcher window.
#[tauri::command]
pub async fn window_minimize(window: WebviewWindow) -> Result<(), String> {
    window
        .minimize()
        .map_err(|err: tauri::Error| format!("ウィンドウの最小化に失敗しました: {err}"))
}

/// Tauri command closing the main launcher window without terminating any running game process.
#[tauri::command]
pub async fn window_close(window: WebviewWindow) -> Result<(), String> {
    window
        .close()
        .map_err(|err: tauri::Error| format!("ウィンドウの終了に失敗しました: {err}"))
}
