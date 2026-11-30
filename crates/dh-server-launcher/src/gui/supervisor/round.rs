use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, MutexGuard};
use std::time::Duration;

use dh_gadget_injector::{
    spawn_and_inject_with_cancel, ActiveInjectionSession, DllEventCallback, DllInjectionEvent,
    EventCallback, InjectLaunchRequest, InjectorError, InjectorEvent, LogLevel, OepStubInjector,
    PatchMod,
};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::consts::server::{INJECTION_INIT_TIMEOUT_SECS, UE_PROJECT_NAME};
use crate::gui::state::build_patch_progress_list;
use crate::gui::supervisor::{emit_server_log, emit_server_state};
use crate::languages;
use crate::mods::ExtractedServerDll;
use crate::server::patch_logger::{
    append_patch_runtime_log_at, start_patch_runtime_log, PatchLogLevel,
};
use crate::server::supervisor::resolve_clean_path;
use crate::structs::gui::{
    GuiAppState, GuiRoundSpawnSpec, GuiSharedData, PatchProgressItemDto, PatchProgressStatus,
    ServerLogLevel,
};
use crate::structs::languages::ServerMsg;

/// Maps an injector event log level into a patch runtime log file severity level.
fn map_injector_log_level(level: LogLevel) -> PatchLogLevel {
    match level {
        LogLevel::Info => PatchLogLevel::Info,
        LogLevel::Warn => PatchLogLevel::Warn,
        LogLevel::Error => PatchLogLevel::Error,
    }
}

/// Spawns one dedicated server round suspended, injects JS scripts and OEP DLLs, and resumes execution.
pub(super) async fn spawn_and_inject_gui_round(
    app: &AppHandle,
    state: &GuiAppState,
    spec: &GuiRoundSpawnSpec<'_>,
    cancel: &CancellationToken,
) -> Result<ActiveInjectionSession, InjectorError> {
    if cancel.is_cancelled() {
        return Err(InjectorError::Cancelled);
    }

    let log_path: PathBuf = start_patch_runtime_log(spec.port, spec.patches);
    let log_file_name: String = log_path
        .file_name()
        .map_or_default(|n: &std::ffi::OsStr| n.to_string_lossy().to_string());

    let total_scripts: usize = spec.patches.len();
    let total_dlls: usize = spec.dlls.len();
    let total_items: usize = total_scripts.saturating_add(total_dlls);
    let patch_index_by_file: Arc<HashMap<String, usize>> = Arc::new(
        spec.patches
            .iter()
            .enumerate()
            .map(|(idx, patch): (usize, &crate::mods::ResolvedPatchScript)| {
                (patch.file_name.clone(), idx)
            })
            .collect(),
    );

    {
        let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
        guard.server_status.current_patch_log_file = Some(log_file_name);
        guard.server_status.patch_progress = build_patch_progress_list(spec.patches);
        guard.server_status.injected_count = 0;
        guard.server_status.total_patch_count = total_items;
        guard.server_status.active_mod_count = total_items;
    }
    emit_server_state(app, state);

    emit_server_log(
        app,
        state,
        ServerLogLevel::Info,
        languages::render_server(&ServerMsg::SpawningSuspended {
            executable: &spec.config.shipping_executable,
            port: spec.port,
        }),
    );

    let mut injector_mods: Vec<PatchMod> = Vec::with_capacity(total_scripts);
    for patch in spec.patches {
        injector_mods.push(PatchMod {
            id: patch.id.clone(),
            file_name: patch.file_name.clone(),
            label: patch.label.clone(),
            source: patch.source.clone(),
        });
    }

    let app_for_cb: AppHandle = app.clone();
    let state_for_cb: GuiAppState = state.clone();
    let log_path_for_cb: Arc<PathBuf> = Arc::new(log_path.clone());
    let index_for_cb: Arc<HashMap<String, usize>> = Arc::clone(&patch_index_by_file);

    let on_event: EventCallback = Arc::new(move |event: InjectorEvent| match event {
        InjectorEvent::ModLoaded { file_name } => {
            let mut matched_label: String = file_name.clone();
            let mut matched_index: usize = 0;
            {
                let mut guard: MutexGuard<'_, GuiSharedData> = state_for_cb.lock_shared();
                if let Some(&slot_idx) = index_for_cb.get(&file_name) {
                    if let Some(item) = guard.server_status.patch_progress.get_mut(slot_idx) {
                        if !matches!(item.status, PatchProgressStatus::Loaded) {
                            item.status = PatchProgressStatus::Loaded;
                            matched_label.clone_from(&item.label);
                            matched_index = item.index;
                        }
                    }
                }
                guard.server_status.injected_count = guard
                    .server_status
                    .injected_count
                    .saturating_add(1)
                    .min(total_items);
                if matched_index == 0 {
                    matched_index = guard
                        .server_status
                        .patch_progress
                        .iter()
                        .filter(|p: &&PatchProgressItemDto| {
                            matches!(p.status, PatchProgressStatus::Loaded)
                        })
                        .count();
                }
            }
            emit_server_state(&app_for_cb, &state_for_cb);
            let label_with_file: String = format!("{matched_label} ({file_name})");
            emit_server_log(
                &app_for_cb,
                &state_for_cb,
                ServerLogLevel::Success,
                languages::render_server(&ServerMsg::InjectedPatchDone {
                    index: matched_index,
                    total: total_scripts,
                    label: &label_with_file,
                }),
            );
        }
        InjectorEvent::Log {
            level,
            file_name,
            message,
        } => {
            append_patch_runtime_log_at(
                &log_path_for_cb,
                map_injector_log_level(level),
                &file_name,
                &message,
            );
        }
        InjectorEvent::InitError { file_name, message } => {
            append_patch_runtime_log_at(
                &log_path_for_cb,
                PatchLogLevel::Error,
                &file_name,
                &message,
            );
            {
                let mut guard: MutexGuard<'_, GuiSharedData> = state_for_cb.lock_shared();
                if let Some(&slot_idx) = index_for_cb.get(&file_name) {
                    if let Some(item) = guard.server_status.patch_progress.get_mut(slot_idx) {
                        item.status = PatchProgressStatus::Error;
                        item.error = Some(message.clone());
                    }
                }
            }
            emit_server_state(&app_for_cb, &state_for_cb);
            emit_server_log(
                &app_for_cb,
                &state_for_cb,
                ServerLogLevel::Error,
                languages::render_server(&ServerMsg::PatchInitError {
                    file_name: &file_name,
                    error_text: &message,
                }),
            );
        }
        InjectorEvent::InitOk | InjectorEvent::ChannelClosed => {}
    });

    let dll_meta: Arc<Vec<(String, String)>> = Arc::new(
        spec.dlls
            .iter()
            .map(|d: &ExtractedServerDll| (d.file_name.clone(), d.label.clone()))
            .collect(),
    );
    let app_for_dll: AppHandle = app.clone();
    let state_for_dll: GuiAppState = state.clone();
    let log_path_for_dll: Arc<PathBuf> = Arc::new(log_path.clone());
    let on_dll_event: DllEventCallback = Arc::new(move |event: DllInjectionEvent| match event {
        DllInjectionEvent::Loaded {
            index,
            total: dll_total,
            path,
            module_handle,
        } => {
            let fallback_name: String = path
                .file_name()
                .map_or_default(|n: &std::ffi::OsStr| n.to_string_lossy().to_string());
            let (file_name, label): (&str, &str) = dll_meta.get(index).map_or(
                (fallback_name.as_str(), fallback_name.as_str()),
                |(f, l): &(String, String)| (f.as_str(), l.as_str()),
            );
            {
                let mut guard: MutexGuard<'_, GuiSharedData> = state_for_dll.lock_shared();
                guard.server_status.injected_count = guard
                    .server_status
                    .injected_count
                    .saturating_add(1)
                    .min(total_items);
            }
            emit_server_state(&app_for_dll, &state_for_dll);
            let msg: String = languages::render_server(&ServerMsg::OepDllInjected {
                index: index.saturating_add(1),
                total: dll_total,
                label,
                file_name,
                module_handle,
            });
            append_patch_runtime_log_at(&log_path_for_dll, PatchLogLevel::Info, file_name, &msg);
            emit_server_log(&app_for_dll, &state_for_dll, ServerLogLevel::Success, msg);
        }
        DllInjectionEvent::Failed {
            index,
            total: dll_total,
            path,
        } => {
            let fallback_name: String = path
                .file_name()
                .map_or_default(|n: &std::ffi::OsStr| n.to_string_lossy().to_string());
            let (file_name, label): (&str, &str) = dll_meta.get(index).map_or(
                (fallback_name.as_str(), fallback_name.as_str()),
                |(f, l): &(String, String)| (f.as_str(), l.as_str()),
            );
            let msg: String = languages::render_server(&ServerMsg::OepDllInjectFailed {
                index: index.saturating_add(1),
                total: dll_total,
                label,
                file_name,
            });
            append_patch_runtime_log_at(&log_path_for_dll, PatchLogLevel::Error, file_name, &msg);
            emit_server_log(&app_for_dll, &state_for_dll, ServerLogLevel::Error, msg);
        }
    });

    let cwd: Option<PathBuf> = std::env::current_dir().ok();
    let exe_path: PathBuf = match cwd.as_deref() {
        Some(base) => resolve_clean_path(Path::new(&spec.config.shipping_executable), base),
        None => PathBuf::from(&spec.config.shipping_executable),
    };
    let args: Vec<String> = vec![
        UE_PROJECT_NAME.to_string(),
        spec.ue_map_argument.to_string(),
        "-log".to_string(),
        format!("-port={}", spec.port),
    ];

    let mut request: InjectLaunchRequest = InjectLaunchRequest::new(exe_path, args, injector_mods);
    request.cwd = cwd;
    request.dlls = spec
        .dlls
        .iter()
        .map(|d: &ExtractedServerDll| d.path.clone())
        .collect();
    request.fail_on_dll_load_error = !request.dlls.is_empty();
    request.patch_log_path = log_path;
    request.round = spec.round;
    request.init_timeout = Duration::from_secs(INJECTION_INIT_TIMEOUT_SECS);
    request.on_event = Some(on_event);
    if !request.dlls.is_empty() {
        request.on_dll_event = Some(on_dll_event);
    }

    let injector: OepStubInjector = OepStubInjector;
    let session: ActiveInjectionSession =
        spawn_and_inject_with_cancel(&injector, request, cancel.cancelled()).await?;

    emit_server_log(
        app,
        state,
        ServerLogLevel::Success,
        languages::render_server(&ServerMsg::AllPatchesInjectedResumed { count: total_items }),
    );

    Ok(session)
}
