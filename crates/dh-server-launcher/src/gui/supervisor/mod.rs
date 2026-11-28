mod countdown;
mod round;

use std::sync::MutexGuard;
use std::time::Duration;

use dh_gadget_injector::{ActiveInjectionSession, InjectorError};
use dh_win32::{find_udp_listener_pid, is_process_alive, terminate_process, UdpLookupResult};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::config::AppConfig;
use crate::consts::config::{MAX_RESTART_WAIT_SECONDS, MIN_RESTART_WAIT_SECONDS};
use crate::consts::gui::{EVENT_SERVER_LOG, EVENT_SERVER_STATE};
use crate::consts::server::{
    DETACH_EXIT_GRACE_MS, SERVER_CHECK_INTERVAL_MS, STARTUP_RETRY_DELAY_MS,
    UDP_MISSING_STREAK_LIMIT,
};
use crate::format::format_seconds;
use crate::gui::state::idle_server_monitor_state;
use crate::gui::supervisor::countdown::run_restart_countdown;
use crate::gui::supervisor::round::spawn_and_inject_gui_round;
use crate::languages;
use crate::mods::{
    prepare_injection_plan, prepare_server_dll_plan, ExtractedServerDll, ResolvedPatchScript,
};
use crate::server::supervisor::next_server_port;
use crate::structs::gui::{
    GuiAppState, GuiCountdownSpec, GuiRoundSpawnSpec, GuiSharedData, GuiSupervisorBootstrap,
    GuiSupervisorPlanState, ServerControlCommand, ServerLogEntryDto, ServerLogLevel,
    ServerMonitorStateDto, ServerPhase,
};
use crate::structs::languages::{GuiMsgCode, ServerMsg};
use crate::structs::server::LaunchPlan;

/// Records a server log entry in shared state and emits a `dh://server-log` Tauri event.
pub(super) fn emit_server_log(
    app: &AppHandle,
    state: &GuiAppState,
    level: ServerLogLevel,
    message: String,
) {
    let entry: ServerLogEntryDto = state.push_server_log(level, message);
    let _: Result<(), tauri::Error> = app.emit(EVENT_SERVER_LOG, entry);
}

/// Emits the current `ServerMonitorStateDto` snapshot via a `dh://server-state` Tauri event.
pub(super) fn emit_server_state(app: &AppHandle, state: &GuiAppState) {
    let snapshot: ServerMonitorStateDto = state.lock_shared().server_status.clone();
    let _: Result<(), tauri::Error> = app.emit(EVENT_SERVER_STATE, snapshot);
}

/// Prepares JS and OEP DLL plans for `new_plan` and swaps them into `plan_state` for the next round.
pub(super) fn apply_next_round_plan(
    app: &AppHandle,
    state: &GuiAppState,
    new_plan: LaunchPlan,
    plan_state: &mut GuiSupervisorPlanState,
) {
    let next_prepared: Result<(Vec<ResolvedPatchScript>, Vec<ExtractedServerDll>), String> =
        prepare_injection_plan(
            &new_plan.selected_content_option_numbers,
            &new_plan.selected_option_numbers,
            new_plan.console_patch_port,
            None,
        )
        .and_then(|next_patches: Vec<ResolvedPatchScript>| {
            let next_dlls: Vec<ExtractedServerDll> =
                prepare_server_dll_plan(&new_plan.selected_content_option_numbers, None)?;
            Ok((next_patches, next_dlls))
        });

    match next_prepared {
        Ok((next_patches, next_dlls)) => {
            plan_state.active_plan = new_plan;
            plan_state.patches = next_patches;
            plan_state.dlls = next_dlls;
            emit_server_log(
                app,
                state,
                ServerLogLevel::Info,
                languages::gui_text(GuiMsgCode::NextRoundPlanUpdated).to_string(),
            );
        }
        Err(err) => {
            emit_server_log(
                app,
                state,
                ServerLogLevel::Error,
                languages::render_server(&ServerMsg::ContentModAssetPrepareError {
                    error_text: &err,
                }),
            );
        }
    }
}

/// Sleeps for `duration` unless `cancel` triggers first, returning `true` if the full delay elapsed.
async fn sleep_abortable(duration: Duration, cancel: &CancellationToken) -> bool {
    if cancel.is_cancelled() {
        return false;
    }
    tokio::select! {
        () = cancel.cancelled() => false,
        () = tokio::time::sleep(duration) => true,
    }
}

/// Runs the GUI-controlled dedicated server supervisor loop with real-time Tauri state & log events.
pub async fn run_gui_server_supervisor(
    app: AppHandle,
    state: GuiAppState,
    bootstrap: GuiSupervisorBootstrap,
    cancel: CancellationToken,
    mut cmd_rx: mpsc::UnboundedReceiver<ServerControlCommand>,
) {
    let mut plan_state: GuiSupervisorPlanState = GuiSupervisorPlanState {
        active_plan: bootstrap.initial_plan,
        patches: bootstrap.initial_patches,
        dlls: bootstrap.initial_dlls,
    };
    let config: AppConfig = bootstrap.config;
    let mut current_port: u16 = plan_state.active_plan.server_ports[0];
    let mut round: u32 = 0;
    let mut cmd_channel_open: bool = true;

    while !cancel.is_cancelled() {
        round = round.saturating_add(1);
        let map_label: String =
            languages::server_text(plan_state.active_plan.map_label_code).to_string();

        {
            let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
            guard.server_status.phase = if round == 1 {
                ServerPhase::Launching
            } else {
                ServerPhase::Restarting
            };
            guard.server_status.pid = None;
            guard.server_status.active_port = Some(current_port);
            guard.server_status.next_port = None;
            guard.server_status.switch_port_on_restart =
                plan_state.active_plan.switch_port_on_restart;
            guard.server_status.server_ports = plan_state.active_plan.server_ports;
            guard.server_status.udp_confirmed = false;
            guard.server_status.round = round;
            guard.server_status.map_id = Some(plan_state.active_plan.map_id.to_string());
            guard.server_status.map_label = Some(map_label);
            guard.server_status.countdown_seconds = None;
            guard.server_status.last_error = None;
        }
        emit_server_state(&app, &state);
        emit_server_log(
            &app,
            &state,
            ServerLogLevel::Info,
            languages::render_server(&ServerMsg::RoundLaunchHeader {
                round,
                port: current_port,
            }),
        );

        let spawn_spec: GuiRoundSpawnSpec<'_> = GuiRoundSpawnSpec {
            config: &config,
            ue_map_argument: &plan_state.active_plan.ue_map_argument,
            port: current_port,
            round: u64::from(round),
            patches: &plan_state.patches,
            dlls: &plan_state.dlls,
        };
        let session: ActiveInjectionSession =
            match spawn_and_inject_gui_round(&app, &state, &spawn_spec, &cancel).await {
                Ok(session) => session,
                Err(InjectorError::Cancelled) => break,
                Err(err) => {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let msg: String = err.to_string();
                    {
                        let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
                        guard.server_status.last_error = Some(msg.clone());
                    }
                    emit_server_state(&app, &state);
                    emit_server_log(
                        &app,
                        &state,
                        ServerLogLevel::Error,
                        languages::render_server(&ServerMsg::StartupInjectError {
                            error_text: &msg,
                        }),
                    );

                    let watchdog_on: bool = state.lock_shared().ui_draft.auto_restart_watchdog;
                    if !watchdog_on {
                        emit_server_log(
                            &app,
                            &state,
                            ServerLogLevel::Warn,
                            languages::gui_text(GuiMsgCode::WatchdogOffStopped).to_string(),
                        );
                        break;
                    }

                    let delay_text: String = format_seconds(STARTUP_RETRY_DELAY_MS);
                    emit_server_log(
                        &app,
                        &state,
                        ServerLogLevel::Warn,
                        languages::render_server(&ServerMsg::StartupRetryAfter {
                            delay_text: &delay_text,
                            switch_port_on_restart: plan_state.active_plan.switch_port_on_restart,
                        }),
                    );
                    current_port = next_server_port(
                        plan_state.active_plan.server_ports,
                        current_port,
                        plan_state.active_plan.switch_port_on_restart,
                    );
                    let _ = sleep_abortable(Duration::from_millis(STARTUP_RETRY_DELAY_MS), &cancel)
                        .await;
                    continue;
                }
            };

        let shipping_pid: u32 = session.pid();
        {
            let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
            guard.server_status.phase = ServerPhase::Running;
            guard.server_status.pid = Some(shipping_pid);
            guard.server_status.active_port = Some(current_port);
        }
        emit_server_state(&app, &state);

        let interval_text: String = format_seconds(SERVER_CHECK_INTERVAL_MS);
        emit_server_log(
            &app,
            &state,
            ServerLogLevel::Info,
            languages::render_server(&ServerMsg::MonitoringServer {
                interval_text: &interval_text,
                switch_port_on_restart: plan_state.active_plan.switch_port_on_restart,
            }),
        );

        let mut udp_ever_observed: bool = false;
        let mut udp_missing_streak: u32 = 0;
        let mut immediate_restart: bool = false;

        while !cancel.is_cancelled() {
            tokio::select! {
                () = cancel.cancelled() => {
                    break;
                }
                maybe_cmd = cmd_rx.recv(), if cmd_channel_open => {
                    match maybe_cmd {
                        Some(ServerControlCommand::RestartNow) => {
                            emit_server_log(
                                &app,
                                &state,
                                ServerLogLevel::Warn,
                                languages::gui_text(GuiMsgCode::ImmediateRestartRequested).to_string(),
                            );
                            immediate_restart = true;
                            let _ = terminate_process(shipping_pid);
                            break;
                        }
                        Some(ServerControlCommand::UpdateNextPlan(new_plan)) => {
                            apply_next_round_plan(&app, &state, new_plan, &mut plan_state);
                        }
                        Some(ServerControlCommand::CancelCountdownForReconfigure) => {}
                        None => {
                            cmd_channel_open = false;
                        }
                    }
                }
                () = tokio::time::sleep(Duration::from_millis(SERVER_CHECK_INTERVAL_MS)) => {
                    if !session.is_alive() || !is_process_alive(shipping_pid) {
                        break;
                    }
                    let udp: UdpLookupResult = find_udp_listener_pid(current_port, Some(shipping_pid));
                    if udp.available {
                        if udp.pid == Some(shipping_pid) {
                            if !udp_ever_observed {
                                udp_ever_observed = true;
                                {
                                    let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
                                    guard.server_status.udp_confirmed = true;
                                }
                                emit_server_state(&app, &state);
                                emit_server_log(
                                    &app,
                                    &state,
                                    ServerLogLevel::Success,
                                    languages::render_server(&ServerMsg::UdpReadyConfirmed {
                                        pid: shipping_pid,
                                        port: current_port,
                                    }),
                                );
                            }
                            udp_missing_streak = 0;
                        } else if udp_ever_observed {
                            let watchdog_on: bool = state.lock_shared().ui_draft.auto_restart_watchdog;
                            if watchdog_on {
                                udp_missing_streak = udp_missing_streak.saturating_add(1);
                                if udp_missing_streak >= UDP_MISSING_STREAK_LIMIT {
                                    emit_server_log(
                                        &app,
                                        &state,
                                        ServerLogLevel::Warn,
                                        languages::render_server(&ServerMsg::UdpStoppedRestarting {
                                            port: current_port,
                                        }),
                                    );
                                    let _ = terminate_process(shipping_pid);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if !cancel.is_cancelled() && is_process_alive(shipping_pid) {
            let _ = sleep_abortable(Duration::from_millis(DETACH_EXIT_GRACE_MS), &cancel).await;
        }
        session.cleanup().await;
        if is_process_alive(shipping_pid) {
            let _ = terminate_process(shipping_pid);
        }

        if cancel.is_cancelled() {
            break;
        }

        let prev_port: u16 = current_port;
        current_port = next_server_port(
            plan_state.active_plan.server_ports,
            current_port,
            plan_state.active_plan.switch_port_on_restart,
        );

        if immediate_restart {
            continue;
        }

        let watchdog_on: bool = state.lock_shared().ui_draft.auto_restart_watchdog;
        if !watchdog_on {
            emit_server_log(
                &app,
                &state,
                ServerLogLevel::Info,
                languages::gui_text(GuiMsgCode::WatchdogOffStopped).to_string(),
            );
            break;
        }

        emit_server_log(
            &app,
            &state,
            ServerLogLevel::Warn,
            languages::render_server(&ServerMsg::ServerExitDetected {
                prev_port,
                next_port: current_port,
                switch_port_on_restart: plan_state.active_plan.switch_port_on_restart,
            }),
        );

        let countdown_spec: GuiCountdownSpec = GuiCountdownSpec {
            wait_secs: config
                .restart_wait_seconds
                .clamp(MIN_RESTART_WAIT_SECONDS, MAX_RESTART_WAIT_SECONDS),
            next_port: current_port,
        };
        let should_continue: bool = run_restart_countdown(
            &app,
            &state,
            countdown_spec,
            &cancel,
            &mut cmd_rx,
            &mut cmd_channel_open,
            &mut plan_state,
        )
        .await;
        if !should_continue {
            break;
        }
    }

    {
        let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
        let last_log_file: Option<String> = guard.server_status.current_patch_log_file.clone();
        let mut stopped: ServerMonitorStateDto = idle_server_monitor_state(&guard.config);
        stopped.current_patch_log_file = last_log_file;
        guard.server_status = stopped;
    }
    emit_server_state(&app, &state);
    emit_server_log(
        &app,
        &state,
        ServerLogLevel::Info,
        languages::gui_text(GuiMsgCode::ServerStoppedCleanly).to_string(),
    );
}
