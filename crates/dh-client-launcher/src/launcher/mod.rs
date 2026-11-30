mod lifecycle;
mod logging;
mod spawn;

pub use lifecycle::{
    format_already_running_error, reconcile_running_game_state, sync_running_game_state,
    terminate_client_process, try_begin_launch_slot,
};
pub use logging::{
    clear_buffered_logs, emit_log, emit_status, format_log_timestamp, make_log_event,
    push_buffered_log, record_and_emit_log, snapshot_buffered_logs,
};
pub use spawn::{
    count_enabled_builtins, launch_client_process, prepare_launch_inputs,
    steam_launch_env_overrides,
};

pub(crate) use logging::lock_mutex_recover;
