mod format;
mod handlers;

pub use crate::consts::console::{status_code, HIGH_STAT_WARNING_THRESHOLD, MAX_LOG_TEXT_CHARS};
pub use crate::structs::console::{
    ConsoleActionPayload, ConsoleDispatchContext, ConsoleLogRecord, ConsoleLogSink,
};
pub use format::{
    emit_console_log_event, format_console_command_preview, format_result_badge,
    noop_console_log_sink, render_console_log_record,
};
pub use handlers::{
    handle_add_item, handle_broadcast, handle_console_command, handle_kick_player,
    handle_send_thrall_msg, handle_set_human, handle_set_storage,
};
