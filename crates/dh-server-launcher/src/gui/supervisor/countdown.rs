use std::sync::MutexGuard;
use std::time::Duration;

use tauri::AppHandle;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::gui::supervisor::{apply_next_round_plan, emit_server_log, emit_server_state};
use crate::languages;
use crate::structs::gui::{
    GuiAppState, GuiCountdownSpec, GuiSharedData, GuiSupervisorPlanState, ServerControlCommand,
    ServerLogLevel, ServerPhase,
};
use crate::structs::languages::GuiMsgCode;

/// Runs the post-match restart countdown, handling live plan updates, immediate restart,
/// reconfigure cancellation, and graceful shutdown without spinning when `cmd_rx` closes.
///
/// Returns `true` if the supervisor should proceed to launch the next round, or `false` if it
/// should exit cleanly into the stopped state.
pub(super) async fn run_restart_countdown(
    app: &AppHandle,
    state: &GuiAppState,
    spec: GuiCountdownSpec,
    cancel: &CancellationToken,
    cmd_rx: &mut mpsc::UnboundedReceiver<ServerControlCommand>,
    cmd_channel_open: &mut bool,
    plan_state: &mut GuiSupervisorPlanState,
) -> bool {
    let mut abort_after_countdown: bool = false;

    for remaining in (1..=spec.wait_secs).rev() {
        {
            let mut guard: MutexGuard<'_, GuiSharedData> = state.lock_shared();
            guard.server_status.phase = ServerPhase::Countdown;
            guard.server_status.pid = None;
            guard.server_status.udp_confirmed = false;
            guard.server_status.next_port = Some(spec.next_port);
            guard.server_status.countdown_seconds = Some(remaining);
        }
        emit_server_state(app, state);

        let mut break_countdown_now: bool = false;
        let tick_deadline: tokio::time::Instant =
            tokio::time::Instant::now() + Duration::from_secs(1);

        loop {
            tokio::select! {
                () = cancel.cancelled() => {
                    abort_after_countdown = true;
                    break_countdown_now = true;
                    break;
                }
                maybe_cmd = cmd_rx.recv(), if *cmd_channel_open => {
                    match maybe_cmd {
                        Some(ServerControlCommand::RestartNow) => {
                            emit_server_log(
                                app,
                                state,
                                ServerLogLevel::Info,
                                languages::gui_text(GuiMsgCode::ImmediateRestartRequested).to_string(),
                            );
                            break_countdown_now = true;
                            break;
                        }
                        Some(ServerControlCommand::CancelCountdownForReconfigure) => {
                            emit_server_log(
                                app,
                                state,
                                ServerLogLevel::Info,
                                languages::gui_text(GuiMsgCode::CountdownCancelledForSetup).to_string(),
                            );
                            abort_after_countdown = true;
                            break_countdown_now = true;
                            break;
                        }
                        Some(ServerControlCommand::UpdateNextPlan(new_plan)) => {
                            apply_next_round_plan(app, state, new_plan, plan_state);
                        }
                        None => {
                            *cmd_channel_open = false;
                        }
                    }
                }
                () = tokio::time::sleep_until(tick_deadline) => {
                    break;
                }
            }
        }

        if break_countdown_now {
            break;
        }
    }

    !abort_after_countdown && !cancel.is_cancelled()
}
