use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use dh_gadget_injector::{
    spawn_and_inject_with_cancel, ActiveInjectionSession, DllEventCallback, DllInjectionEvent,
    DllLoadResult, EventCallback, InjectLaunchRequest, InjectorEvent, LogLevel, OepStubInjector,
    PatchMod, MAX_INJECT_DLLS,
};
use tauri::AppHandle;

use crate::builtin_dlls::{
    extract_enabled_builtin_dlls, selected_builtin_ids, short_sha256_prefix,
};
use crate::config::{describe_launch_mode, resolve_entry_path};
use crate::consts::app::{
    CLIENT_INIT_TIMEOUT_SECS, CLIENT_LAUNCH_MUTEX_NAME, CLIENT_PATCH_LOG_RELATIVE_PATH,
    DREAD_HUNGER_STEAM_APP_ID, ENV_STEAM_APP_ID, ENV_STEAM_GAME_ID, LAUNCH_MUTEX_WAIT_MS,
};
use crate::consts::events::{
    CATEGORY_DLL, CATEGORY_JS, CATEGORY_PAK, CATEGORY_PROC, CATEGORY_SYS, LEVEL_ERR, LEVEL_INFO,
    LEVEL_OK, LEVEL_WARN,
};
use crate::consts::messages::{ERR_EXE_PATH_EMPTY, ERR_LAUNCH_IN_PROGRESS, MODE_EXTERNAL_RUNNING};
use crate::consts::steam::{ERR_STEAM_WAIT_CANCELLED, STEAM_CONFIRM_REQUIRED_PREFIX};
use crate::instance_guard::{detect_running_game_process, try_acquire_named_mutex};
use crate::launcher::lifecycle::{
    format_already_running_error, reset_aborted_launch, reset_failed_launch, spawn_exit_watcher,
    spawn_external_exit_watcher, try_begin_launch_slot,
};
use crate::launcher::logging::{
    emit_status, lock_mutex_recover, make_log_event, record_and_emit_log,
};
use crate::pak_mods::{extract_active_pak_companions, pre_launch_verify_pak_mods_detailed};
use crate::steam::ensure_steam_ready;
use crate::structs::builtin_dlls::{BuiltinDllId, ExtractedBuiltinDll};
use crate::structs::config::LauncherConfig;
use crate::structs::launcher::{PreparedLaunchInputs, ProcessLifecycle, ProcessSnapshot};
use crate::structs::pak_companions::{ExtractedPakCompanionDll, PreLaunchPakVerifyOutcome};
use crate::structs::state::{
    ActiveLaunchCancelGuard, LaunchSlotGuard, LogBuffer, NamedMutexGuard, TrackedProcess,
};
use crate::structs::steam::{SteamEnsureOutcome, SteamEnsureRequest};

/// Returns the child-process environment variable overrides required for `steam_api64.dll`
/// (`SteamAPI_Init`) to authenticate Dread Hunger (`AppID 1418630`) with the running Steam client
/// when launching `DreadHunger-Win64-Shipping.exe` directly without touching any game files.
#[must_use]
pub fn steam_launch_env_overrides() -> Vec<(String, String)> {
    vec![
        (
            ENV_STEAM_APP_ID.to_string(),
            DREAD_HUNGER_STEAM_APP_ID.to_string(),
        ),
        (
            ENV_STEAM_GAME_ID.to_string(),
            DREAD_HUNGER_STEAM_APP_ID.to_string(),
        ),
    ]
}

/// Validates the configured target executable and prepares resolved inputs (including
/// built-in DLL selections, future built-in JS mods slot, and Steam `AppID` env overrides)
/// required for [`InjectLaunchRequest::for_gui_client`].
pub fn prepare_launch_inputs(
    base_dir: &Path,
    config: &LauncherConfig,
) -> Result<PreparedLaunchInputs, String> {
    let exe_trimmed: &str = config.exe_path.trim();
    if exe_trimmed.is_empty() {
        return Err(ERR_EXE_PATH_EMPTY.to_string());
    }
    let exe_path: PathBuf = resolve_entry_path(base_dir, exe_trimmed);
    if !exe_path.is_file() {
        return Err(format!(
            "実行ファイルが見つかりません: {}",
            exe_path.display()
        ));
    }

    let builtin_ids: Vec<BuiltinDllId> = selected_builtin_ids(&config.builtin);
    // Reserved for future curated built-in JS MODs; empty today so zero Frida Gadget overhead.
    let mods: Vec<PatchMod> = Vec::new();

    let max_dlls: usize = if mods.is_empty() {
        MAX_INJECT_DLLS
    } else {
        MAX_INJECT_DLLS.saturating_sub(1)
    };
    if builtin_ids.len() > max_dlls {
        return Err(format!(
            "有効な内蔵 DLL 数 ({}) が上限 ({max_dlls}) を超えています。",
            builtin_ids.len()
        ));
    }

    // Always launch the game client with default empty command-line arguments.
    let args: Vec<String> = Vec::new();
    let env_overrides: Vec<(String, String)> = steam_launch_env_overrides();
    let mode_label: String = describe_launch_mode(builtin_ids.len(), mods.len());
    Ok(PreparedLaunchInputs {
        exe_path,
        args,
        builtin_ids,
        mods,
        env_overrides,
        mode_label,
    })
}

/// Extracts a short display filename from `path`, falling back to the full display string.
fn file_display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n: &std::ffi::OsStr| n.to_string_lossy().to_string(),
    )
}

/// Builds the callback streaming OEP DLL load success/failure events to the `WebView` log buffer.
fn build_dll_event_callback(app: AppHandle, logs: LogBuffer) -> DllEventCallback {
    Arc::new(move |event: DllInjectionEvent| match event {
        DllInjectionEvent::Loaded {
            index,
            total,
            path,
            module_handle,
        } => {
            let src: String = file_display_name(&path);
            let msg: String = format!(
                "[{}/{total}] OEP DLL 注入成功 (HMODULE: {module_handle:#x})",
                index.saturating_add(1)
            );
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(LEVEL_OK, CATEGORY_DLL, &src, msg),
            );
        }
        DllInjectionEvent::Failed { index, total, path } => {
            let src: String = file_display_name(&path);
            let msg: String = format!(
                "[{}/{total}] OEP DLL 注入失敗 (LoadLibraryW が NULL を返しました)",
                index.saturating_add(1)
            );
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(LEVEL_ERR, CATEGORY_DLL, &src, msg),
            );
        }
    })
}

/// Builds the callback streaming Frida Gadget lifecycle and script log events to the `WebView`.
fn build_js_event_callback(app: AppHandle, logs: LogBuffer) -> EventCallback {
    Arc::new(move |event: InjectorEvent| match event {
        InjectorEvent::ModLoaded { file_name } => {
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(
                    LEVEL_OK,
                    CATEGORY_JS,
                    &file_name,
                    "Frida JS 注入完了 (MOD_OK)",
                ),
            );
        }
        InjectorEvent::Log {
            level,
            file_name,
            message,
        } => {
            let level_str: &str = match level {
                LogLevel::Info => LEVEL_INFO,
                LogLevel::Warn => LEVEL_WARN,
                LogLevel::Error => LEVEL_ERR,
            };
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(level_str, CATEGORY_JS, &file_name, message),
            );
        }
        InjectorEvent::InitOk => {
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(
                    LEVEL_OK,
                    CATEGORY_JS,
                    "frida-gadget",
                    "全 JS スクリプト初期化完了 (INIT_OK)",
                ),
            );
        }
        InjectorEvent::InitError { file_name, message } => {
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(
                    LEVEL_ERR,
                    CATEGORY_JS,
                    &file_name,
                    format!("JS 初期化エラー (INIT_ERR): {message}"),
                ),
            );
        }
        InjectorEvent::ChannelClosed => {
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(
                    LEVEL_INFO,
                    CATEGORY_JS,
                    "frida-gadget",
                    "Frida ログチャネルがクローズされました",
                ),
            );
        }
    })
}

/// Records an already-running external game process into `tracked`, disarms `slot_guard`,
/// detaches any stale previous session, emits status/warning logs, spawns an exit watcher,
/// and returns the localized single-instance error string.
async fn adopt_existing_game_process(
    app: AppHandle,
    tracked: &Arc<Mutex<TrackedProcess>>,
    logs: LogBuffer,
    slot_guard: &mut LaunchSlotGuard,
    previous_session: Option<ActiveInjectionSession>,
    existing_pid: u32,
) -> String {
    let warn_msg: String = format_already_running_error(existing_pid);
    let snap: ProcessSnapshot = ProcessSnapshot {
        status: ProcessLifecycle::Running,
        pid: Some(existing_pid),
        exit_code: None,
        mode_label: MODE_EXTERNAL_RUNNING.to_string(),
        status_detail: None,
    };
    let next_gen: u64 = {
        let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(tracked);
        guard.launching = false;
        guard.generation = guard.generation.saturating_add(1);
        guard.external_pid = Some(existing_pid);
        guard.snapshot = snap.clone();
        guard.generation
    };
    slot_guard.disarm();
    emit_status(&app, &snap);
    if let Some(dead_prev) = previous_session {
        dead_prev.detach().await;
    }
    record_and_emit_log(
        &app,
        &logs,
        make_log_event(LEVEL_WARN, CATEGORY_PROC, "guard", warn_msg.clone()),
    );
    spawn_external_exit_watcher(app, Arc::clone(tracked), logs, next_gen, existing_pid);
    warn_msg
}

/// Spawns `DreadHunger-Win64-Shipping.exe` with enabled built-in embedded DLLs (EOS Fix, Voice Chat)
/// and Steam `AppID 1418630` child environment overrides after ensuring Steam is running and signed
/// in, enforcing strict OS-wide single-instance protection via a named Windows mutex + Toolhelp32
/// process check, streaming live events to the `WebView` without attaching a kill-on-close job.
pub async fn launch_client_process(
    app: AppHandle,
    base_dir: PathBuf,
    config: LauncherConfig,
    tracked: Arc<Mutex<TrackedProcess>>,
    logs: LogBuffer,
    launch_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    allow_steam_launch: bool,
) -> Result<ProcessSnapshot, String> {
    let prepared: PreparedLaunchInputs = prepare_launch_inputs(&base_dir, &config)?;
    let PreparedLaunchInputs {
        exe_path,
        args,
        builtin_ids: _,
        mods,
        env_overrides,
        mode_label,
    } = prepared;

    // 1. Acquire in-process launch guard immediately to prevent double-click races.
    let (generation, previous_session): (u64, Option<ActiveInjectionSession>) =
        match try_begin_launch_slot(&tracked, &mode_label) {
            Ok(slot) => slot,
            Err(err_msg) => {
                let current_snap: ProcessSnapshot = lock_mutex_recover(&tracked).snapshot.clone();
                emit_status(&app, &current_snap);
                record_and_emit_log(
                    &app,
                    &logs,
                    make_log_event(LEVEL_WARN, CATEGORY_PROC, "guard", err_msg.clone()),
                );
                return Err(err_msg);
            }
        };

    // Armed RAII rollback ensures `launching` can never remain permanently stuck on panic/unwind.
    let mut slot_guard: LaunchSlotGuard =
        LaunchSlotGuard::new(Arc::clone(&tracked), generation, mode_label.clone());

    // 2. Acquire OS-wide Windows Named Mutex so two separate launcher windows cannot race.
    let _os_launch_guard: NamedMutexGuard =
        match try_acquire_named_mutex(CLIENT_LAUNCH_MUTEX_NAME, LAUNCH_MUTEX_WAIT_MS) {
            Ok(Some(guard)) => guard,
            Ok(None) => {
                reset_failed_launch(
                    &app,
                    &tracked,
                    &logs,
                    generation,
                    mode_label,
                    ERR_LAUNCH_IN_PROGRESS,
                );
                slot_guard.disarm();
                return Err(ERR_LAUNCH_IN_PROGRESS.to_string());
            }
            Err(err_msg) => {
                reset_failed_launch(&app, &tracked, &logs, generation, mode_label, &err_msg);
                slot_guard.disarm();
                return Err(err_msg);
            }
        };

    // 3. Probe OS-wide for any already-running Dread Hunger instance (detached, reopened launcher,
    //    or external Steam launch) while holding the OS-wide launch mutex.
    if let Some(existing_proc) = detect_running_game_process(&config.exe_path) {
        let warn_msg: String = adopt_existing_game_process(
            app,
            &tracked,
            logs,
            &mut slot_guard,
            previous_session,
            existing_proc.pid,
        )
        .await;
        return Err(warn_msg);
    }

    let injecting_snap: ProcessSnapshot = lock_mutex_recover(&tracked).snapshot.clone();
    emit_status(&app, &injecting_snap);

    if let Some(dead_prev) = previous_session {
        dead_prev.detach().await;
    }

    // 4. Verify installed PAK MODs off the async executor: auto-repair missing/bad `.sig` strictly
    //    inside `~dh_tool_mods`, and recursively match verified PAKs anywhere under `Content\Paks\`
    //    to silently activate registered companion DLLs without blocking launch on SHA-512 mismatch.
    let verify_base_dir: PathBuf = base_dir.clone();
    let verify_exe_path: String = config.exe_path.clone();
    let pak_verify_res: Result<PreLaunchPakVerifyOutcome, String> =
        tokio::task::spawn_blocking(move || {
            pre_launch_verify_pak_mods_detailed(&verify_base_dir, &verify_exe_path)
        })
        .await
        .map_err(|err: tokio::task::JoinError| {
            format!("PAK MOD 起動前検証タスクが中断されました: {err}")
        })
        .and_then(|inner: Result<PreLaunchPakVerifyOutcome, String>| inner);
    let pak_verify_outcome: PreLaunchPakVerifyOutcome = match pak_verify_res {
        Ok(outcome) => {
            for notice in &outcome.repair_notices {
                record_and_emit_log(
                    &app,
                    &logs,
                    make_log_event(LEVEL_OK, CATEGORY_PAK, "verify", notice.clone()),
                );
            }
            outcome
        }
        Err(err_msg) => {
            record_and_emit_log(
                &app,
                &logs,
                make_log_event(LEVEL_ERR, CATEGORY_PAK, "verify", err_msg.clone()),
            );
            reset_failed_launch(&app, &tracked, &logs, generation, mode_label, &err_msg);
            slot_guard.disarm();
            return Err(err_msg);
        }
    };

    let extracted_builtins: Vec<ExtractedBuiltinDll> =
        match extract_enabled_builtin_dlls(&base_dir, &config.builtin) {
            Ok(list) => list,
            Err(err_msg) => {
                reset_failed_launch(&app, &tracked, &logs, generation, mode_label, &err_msg);
                slot_guard.disarm();
                return Err(err_msg);
            }
        };

    let extracted_companions: Vec<ExtractedPakCompanionDll> =
        match extract_active_pak_companions(&base_dir, &pak_verify_outcome.verified_mod_ids) {
            Ok(list) => list,
            Err(err_msg) => {
                record_and_emit_log(
                    &app,
                    &logs,
                    make_log_event(LEVEL_ERR, CATEGORY_PAK, "companion", err_msg.clone()),
                );
                reset_failed_launch(&app, &tracked, &logs, generation, mode_label, &err_msg);
                slot_guard.disarm();
                return Err(err_msg);
            }
        };

    let max_dlls: usize = if mods.is_empty() {
        MAX_INJECT_DLLS
    } else {
        MAX_INJECT_DLLS.saturating_sub(1)
    };
    let total_dll_count: usize = extracted_builtins
        .len()
        .saturating_add(extracted_companions.len());
    if total_dll_count > max_dlls {
        let err_msg: String =
            format!("注入対象 DLL 総数 ({total_dll_count}) が上限 ({max_dlls}) を超えています。");
        reset_failed_launch(&app, &tracked, &logs, generation, mode_label, &err_msg);
        slot_guard.disarm();
        return Err(err_msg);
    }

    let mut ordered_dll_paths: Vec<PathBuf> = Vec::with_capacity(total_dll_count);
    for item in &extracted_builtins {
        let short_sha: &str = short_sha256_prefix(item.sha256);
        let state_label: &str = if item.cache_hit {
            "SHA-256確認済キャッシュ"
        } else {
            "内蔵DLLを展開・SHA-256検証完了"
        };
        record_and_emit_log(
            &app,
            &logs,
            make_log_event(
                LEVEL_INFO,
                CATEGORY_DLL,
                "builtin",
                format!("{} — {state_label} ({short_sha})", item.label),
            ),
        );
        ordered_dll_paths.push(item.path.clone());
    }

    for companion in &extracted_companions {
        let short_sha: &str = short_sha256_prefix(companion.sha512);
        let state_label: &str = if companion.cache_hit {
            "SHA-512確認済キャッシュ"
        } else {
            "展開・SHA-512検証完了"
        };
        let matched_suffix: String = pak_verify_outcome
            .matched_pak_paths
            .get(companion.pak_mod_id)
            .map_or_else(String::new, |rel: &PathBuf| format!(" ({})", rel.display()));
        record_and_emit_log(
            &app,
            &logs,
            make_log_event(
                LEVEL_INFO,
                CATEGORY_PAK,
                "companion",
                format!(
                    "PAK「{}」導入検出{matched_suffix} → 補助DLL自動適用: {} [{} / {state_label} ({short_sha})]",
                    companion.pak_mod_id, companion.label, companion.file_name
                ),
            ),
        );
        ordered_dll_paths.push(companion.path.clone());
    }

    // 5. Ensure Steam is running and logged in before spawning Dread Hunger so `SteamAPI_Init()`
    //    / `BIsSubscribed()` / `BLoggedOn()` succeed. Steam is only launched or waited on when the
    //    user explicitly confirmed via the in-app prompt (`allow_steam_launch == true`).
    let steam_cancel_flag: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let steam_cancel_guard: ActiveLaunchCancelGuard = ActiveLaunchCancelGuard::acquire(
        Arc::clone(&launch_cancel),
        Arc::clone(&steam_cancel_flag),
    );
    let steam_request: SteamEnsureRequest<'_> = SteamEnsureRequest {
        generation,
        mode_label: &mode_label,
        game_exe_path: &exe_path,
        allow_steam_launch,
    };
    let steam_res: Result<SteamEnsureOutcome, String> =
        ensure_steam_ready(&app, &tracked, &logs, steam_request, &steam_cancel_flag).await;
    drop(steam_cancel_guard);

    match steam_res {
        Ok(outcome) => {
            // On the cold path (after waiting for Steam startup/login), re-check OS-wide for an
            // externally launched Dread Hunger process in case the user started it directly from
            // the visible Steam window during the wait.
            if matches!(outcome, SteamEnsureOutcome::StartedAndReady { .. }) {
                if let Some(existing_proc) = detect_running_game_process(&config.exe_path) {
                    let warn_msg: String = adopt_existing_game_process(
                        app,
                        &tracked,
                        logs,
                        &mut slot_guard,
                        None,
                        existing_proc.pid,
                    )
                    .await;
                    return Err(warn_msg);
                }
            }

            let resuming_inject_snap: Option<ProcessSnapshot> = {
                let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&tracked);
                if guard.generation == generation
                    && guard.launching
                    && guard.snapshot.status == ProcessLifecycle::StartingSteam
                {
                    guard.snapshot = ProcessSnapshot {
                        status: ProcessLifecycle::Injecting,
                        pid: None,
                        exit_code: None,
                        mode_label: mode_label.clone(),
                        status_detail: None,
                    };
                    Some(guard.snapshot.clone())
                } else {
                    None
                }
            };
            if let Some(snap) = resuming_inject_snap {
                emit_status(&app, &snap);
            }
        }
        Err(err_msg) => {
            if err_msg.starts_with(STEAM_CONFIRM_REQUIRED_PREFIX) {
                reset_aborted_launch(
                    &app,
                    &tracked,
                    &logs,
                    generation,
                    mode_label,
                    LEVEL_INFO,
                    "Steam が未起動または未ログインのため、起動確認ダイアログを表示します。"
                        .to_string(),
                );
            } else if err_msg == ERR_STEAM_WAIT_CANCELLED {
                reset_aborted_launch(
                    &app,
                    &tracked,
                    &logs,
                    generation,
                    mode_label,
                    LEVEL_WARN,
                    err_msg.clone(),
                );
            } else {
                reset_failed_launch(&app, &tracked, &logs, generation, mode_label, &err_msg);
            }
            slot_guard.disarm();
            return Err(err_msg);
        }
    }

    record_and_emit_log(
        &app,
        &logs,
        make_log_event(
            LEVEL_INFO,
            CATEGORY_SYS,
            "steam",
            format!(
                "Steam 連携環境変数を設定 ({ENV_STEAM_APP_ID}={DREAD_HUNGER_STEAM_APP_ID}, {ENV_STEAM_GAME_ID}={DREAD_HUNGER_STEAM_APP_ID})"
            ),
        ),
    );

    record_and_emit_log(
        &app,
        &logs,
        make_log_event(
            LEVEL_INFO,
            CATEGORY_SYS,
            "launch",
            format!("起動開始: {} [{}]", exe_path.display(), mode_label),
        ),
    );

    let dll_count: usize = ordered_dll_paths.len();
    let js_count: usize = mods.len();

    let mut req: InjectLaunchRequest =
        InjectLaunchRequest::for_gui_client(exe_path.clone(), args, ordered_dll_paths, mods);
    req.cwd = exe_path.parent().map(Path::to_path_buf);
    req.env_overrides = env_overrides;
    req.patch_log_path = resolve_entry_path(&base_dir, CLIENT_PATCH_LOG_RELATIVE_PATH);
    req.round = generation;
    req.init_timeout = Duration::from_secs(CLIENT_INIT_TIMEOUT_SECS);
    req.on_dll_event = Some(build_dll_event_callback(app.clone(), Arc::clone(&logs)));
    req.on_event = Some(build_js_event_callback(app.clone(), Arc::clone(&logs)));

    let injector: OepStubInjector = OepStubInjector;
    let session: ActiveInjectionSession =
        match spawn_and_inject_with_cancel(&injector, req, std::future::pending()).await {
            Ok(sess) => sess,
            Err(err) => {
                let err_msg: String = format!("{err}");
                reset_failed_launch(&app, &tracked, &logs, generation, mode_label, &err_msg);
                slot_guard.disarm();
                return Err(err_msg);
            }
        };

    let pid: u32 = session.pid();
    let results: &[DllLoadResult] = session.dll_results();
    let loaded_dlls: usize = results
        .iter()
        .filter(|r: &&DllLoadResult| r.is_loaded())
        .count();

    if dll_count > 0 {
        let summary_level: &str = if loaded_dlls == dll_count {
            LEVEL_OK
        } else {
            LEVEL_WARN
        };
        record_and_emit_log(
            &app,
            &logs,
            make_log_event(
                summary_level,
                CATEGORY_DLL,
                "summary",
                format!("内蔵 DLL 注入集計: 成功 {loaded_dlls} / {dll_count} 件"),
            ),
        );
    }

    record_and_emit_log(
        &app,
        &logs,
        make_log_event(
            LEVEL_OK,
            CATEGORY_PROC,
            "process",
            format!("ゲーム起動完了 (PID: {pid} / 内蔵DLL: {dll_count}件 / 内蔵JS: {js_count}件)"),
        ),
    );

    let snapshot: ProcessSnapshot = ProcessSnapshot {
        status: ProcessLifecycle::Running,
        pid: Some(pid),
        exit_code: None,
        mode_label,
        status_detail: None,
    };

    {
        let mut guard: MutexGuard<'_, TrackedProcess> = lock_mutex_recover(&tracked);
        guard.launching = false;
        guard.external_pid = None;
        guard.snapshot = snapshot.clone();
        guard.session = Some(session);
    }
    slot_guard.disarm();
    emit_status(&app, &snapshot);

    spawn_exit_watcher(app, Arc::clone(&tracked), logs, generation, pid);
    Ok(snapshot)
}

/// Counts enabled built-in DLLs in `config`.
#[must_use]
pub fn count_enabled_builtins(config: &LauncherConfig) -> usize {
    selected_builtin_ids(&config.builtin).len()
}
