use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dh_gadget_injector::sweep_default_stale_run_dirs;
use tauri::Manager;

use crate::commands;
use crate::config::{
    evaluate_file_statuses, format_missing_exe_diagnostics, resolve_base_dir_detailed,
};
use crate::consts::app::{CLIENT_APP_INSTANCE_MUTEX_NAME, MAIN_WINDOW_LABEL, MAIN_WINDOW_TITLE};
use crate::consts::events::{CATEGORY_PAK, CATEGORY_SYS, LEVEL_INFO, LEVEL_OK, LEVEL_WARN};
use crate::discovery::init_startup_config_in;
use crate::instance_guard::{focus_existing_window, try_acquire_app_instance};
use crate::launcher::{make_log_event, push_buffered_log, sync_running_game_state};
use crate::pak_mods::evaluate_pak_mods_overview;
use crate::structs::config::{BaseDirResolution, FileStatuses, LauncherConfig, StartupConfigInit};
use crate::structs::pak_mods::PakModsOverview;
use crate::structs::state::{AppInstanceGuard, AppState, LogBuffer, TrackedProcess};

/// Enforces non-resizable, non-maximizable Win32 window style on the main `WebView` window.
#[cfg(windows)]
fn lock_fixed_window_style(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_MAXIMIZEBOX, WS_THICKFRAME,
    };

    let _ = window.set_resizable(false);
    let _ = window.set_maximizable(false);

    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd: HWND = HWND(raw_hwnd.0);
        if !hwnd.is_invalid() {
            // SAFETY: `hwnd` is the valid top-level Win32 window handle owned by `window`;
            // clearing `WS_THICKFRAME | WS_MAXIMIZEBOX` and committing with `SWP_FRAMECHANGED`
            // strictly enforces non-resizable, non-maximizable behavior at the OS window level.
            unsafe {
                let current_style: isize = GetWindowLongPtrW(hwnd, GWL_STYLE);
                if current_style != 0 {
                    let forbidden_mask: isize =
                        isize::try_from((WS_THICKFRAME | WS_MAXIMIZEBOX).0).unwrap_or(0);
                    let locked_style: isize = current_style & !forbidden_mask;
                    if locked_style != current_style {
                        let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, locked_style);
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOZORDER
                                | SWP_NOACTIVATE
                                | SWP_FRAMECHANGED,
                        );
                    }
                }
            }
        }
    }
}

/// Locks main window style and disables default `WebView2` context menus, `DevTools`, and shortcuts.
#[cfg(windows)]
fn configure_main_webview(app: &tauri::App) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2Controller, ICoreWebView2Settings, ICoreWebView2Settings3,
    };
    use windows_core::Interface;

    let Some(window): Option<tauri::WebviewWindow> = app.get_webview_window(MAIN_WINDOW_LABEL)
    else {
        return;
    };
    lock_fixed_window_style(&window);
    let _ = window.with_webview(|platform_webview: tauri::webview::PlatformWebview| {
        let controller: ICoreWebView2Controller = platform_webview.controller();
        // SAFETY: `controller` is a valid live `ICoreWebView2Controller` provided by Tauri on the
        // `WebView2` UI thread; querying `CoreWebView2`/`Settings` and disabling default context
        // menus, DevTools, and browser accelerator keys are standard COM calls on that thread.
        unsafe {
            if let Ok(core_webview) = controller.CoreWebView2() {
                let webview: ICoreWebView2 = core_webview;
                if let Ok(settings) = webview.Settings() {
                    let base_settings: ICoreWebView2Settings = settings;
                    let _ = base_settings.SetAreDefaultContextMenusEnabled(false);
                    let _ = base_settings.SetAreDevToolsEnabled(false);
                    if let Ok(settings3) = base_settings.cast::<ICoreWebView2Settings3>() {
                        let _ = settings3.SetAreBrowserAcceleratorKeysEnabled(false);
                    }
                }
            }
        }
    });
}

/// No-op `WebView` platform configuration stub for non-Windows targets.
#[cfg(not(windows))]
fn configure_main_webview(_app: &tauri::App) {}

/// Launches the Tauri v2 desktop client launcher window, enforcing a single launcher instance.
pub fn run() -> Result<(), String> {
    if let Ok(current_exe) = std::env::current_exe() {
        dh_updater::cleanup_previous_executable(&current_exe);
    }

    let Some(app_instance_guard): Option<AppInstanceGuard> =
        try_acquire_app_instance(CLIENT_APP_INSTANCE_MUTEX_NAME)?
    else {
        let _focused: bool = focus_existing_window(MAIN_WINDOW_TITLE);
        return Ok(());
    };

    sweep_default_stale_run_dirs();

    let base_resolution: BaseDirResolution = resolve_base_dir_detailed();
    let base_dir: PathBuf = base_resolution.base_dir.clone();
    let _: std::io::Result<()> = std::env::set_current_dir(&base_dir);
    let startup_cfg: StartupConfigInit = init_startup_config_in(&base_dir, true);
    let initial_config: LauncherConfig = startup_cfg.config;
    let initial_statuses: FileStatuses = evaluate_file_statuses(&base_dir, &initial_config);

    let logs: LogBuffer = Arc::new(Mutex::new(VecDeque::new()));
    push_buffered_log(
        &logs,
        make_log_event(
            LEVEL_INFO,
            CATEGORY_SYS,
            "launcher",
            "DH_ClientLauncher の初期化が完了しました。",
        ),
    );
    if let Some(ref detected_path) = startup_cfg.auto_detected_path {
        let notice: String = if startup_cfg.had_existing_config {
            format!("設定済みの実行ファイルが見つからなかったため自動検出で更新しました: {detected_path}")
        } else {
            format!("初回起動時に実行ファイルを自動検出しました: {detected_path}")
        };
        push_buffered_log(
            &logs,
            make_log_event(LEVEL_OK, CATEGORY_SYS, "auto-detect", notice),
        );
    } else if !initial_statuses.exe_exists {
        let (warn_line, info_line): (String, String) = format_missing_exe_diagnostics(
            &base_resolution,
            &initial_config.exe_path,
            startup_cfg.had_existing_config,
        );
        push_buffered_log(
            &logs,
            make_log_event(LEVEL_WARN, CATEGORY_SYS, "exe-diag", warn_line),
        );
        push_buffered_log(
            &logs,
            make_log_event(LEVEL_INFO, CATEGORY_SYS, "exe-diag", info_line),
        );
    }

    let initial_exe_path: String = initial_config.exe_path.clone();
    let startup_pak_overview: PakModsOverview =
        evaluate_pak_mods_overview(&base_dir, &initial_exe_path);
    if startup_pak_overview.attention_count > 0 {
        push_buffered_log(
            &logs,
            make_log_event(
                LEVEL_WARN,
                CATEGORY_PAK,
                "verify",
                format!(
                    "~dh_tool_mods 内に検証が一致しない PAK MOD が {} 件見つかりました。「MOD管理」タブを確認してください。",
                    startup_pak_overview.attention_count
                ),
            ),
        );
    }

    let app_state: AppState = AppState {
        base_dir,
        base_resolution,
        config: Mutex::new(initial_config),
        tracked: Arc::new(Mutex::new(TrackedProcess::default())),
        logs,
        pak_downloads: Arc::new(Mutex::new(HashMap::new())),
        instance_guard: Mutex::new(Some(app_instance_guard)),
        pending_update: Mutex::new(None),
        update_cancel: Arc::new(Mutex::new(None)),
        launch_cancel: Arc::new(Mutex::new(None)),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(move |app: &mut tauri::App| {
            configure_main_webview(app);
            let handle: tauri::AppHandle = app.handle().clone();
            let state: tauri::State<'_, AppState> = app.state::<AppState>();
            let _ = sync_running_game_state(
                Some(&handle),
                &state.tracked,
                &state.logs,
                &initial_exe_path,
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_initial_state,
            commands::sync_config_draft,
            commands::save_config,
            commands::clear_logs,
            commands::refresh_file_statuses,
            commands::auto_detect_exe,
            commands::pick_exe_file,
            commands::check_steam_status,
            commands::launch_game,
            commands::cancel_launch,
            commands::terminate_game,
            commands::get_process_status,
            commands::get_license_text,
            commands::open_wiki_url,
            commands::get_pak_mods_status,
            commands::verify_single_pak_mod,
            commands::download_pak_mod,
            commands::cancel_pak_mod_download,
            commands::repair_pak_mod_sig,
            commands::delete_pak_mod,
            commands::open_pak_mods_folder,
            commands::check_launcher_update,
            commands::apply_launcher_update,
            commands::cancel_launcher_update,
            commands::window_start_dragging,
            commands::window_minimize,
            commands::window_close,
        ])
        .run(tauri::generate_context!())
        .map_err(|err: tauri::Error| format!("DH_ClientLauncher の起動に失敗しました: {err}"))
}
