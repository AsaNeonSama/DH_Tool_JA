use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use dh_win32::{get_local_time, LocalTimeParts};
use tauri::{AppHandle, Emitter};

use crate::consts::app::MAX_BUFFERED_LOGS;
use crate::consts::events::{EVENT_LAUNCHER_LOG, EVENT_LAUNCHER_STATUS};
use crate::structs::launcher::{LauncherLogEvent, ProcessSnapshot};
use crate::structs::state::LogBuffer;

/// Acquires `mutex`, recovering the inner value if a previous holder panicked so UI commands,
/// process tracking, and log buffering never permanently wedge.
pub(crate) fn lock_mutex_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Formats the current local timestamp as `HH:MM:SS.mmm` for log entries.
#[must_use]
pub fn format_log_timestamp() -> String {
    let now: LocalTimeParts = get_local_time();
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        now.hour, now.minute, now.second, now.millisecond
    )
}

/// Constructs a structured [`LauncherLogEvent`] with the current local timestamp.
#[must_use]
pub fn make_log_event(
    level: &str,
    category: &str,
    source: &str,
    message: impl Into<String>,
) -> LauncherLogEvent {
    LauncherLogEvent {
        timestamp: format_log_timestamp(),
        level: level.to_string(),
        category: category.to_string(),
        source: source.to_string(),
        message: message.into(),
    }
}

/// Appends `event` to the bounded backend log ring buffer retained across `WebView` reloads,
/// recovering cleanly if the buffer mutex was previously poisoned.
pub fn push_buffered_log(logs: &LogBuffer, event: LauncherLogEvent) {
    let mut guard: MutexGuard<'_, VecDeque<LauncherLogEvent>> = lock_mutex_recover(logs);
    if guard.len() >= MAX_BUFFERED_LOGS {
        let _ = guard.pop_front();
    }
    guard.push_back(event);
}

/// Returns a cloned snapshot of all currently buffered backend log entries,
/// recovering cleanly if the buffer mutex was previously poisoned.
#[must_use]
pub fn snapshot_buffered_logs(logs: &LogBuffer) -> Vec<LauncherLogEvent> {
    let guard: MutexGuard<'_, VecDeque<LauncherLogEvent>> = lock_mutex_recover(logs);
    guard.iter().cloned().collect()
}

/// Clears all buffered backend log entries, recovering cleanly if the buffer mutex was poisoned.
pub fn clear_buffered_logs(logs: &LogBuffer) {
    let mut guard: MutexGuard<'_, VecDeque<LauncherLogEvent>> = lock_mutex_recover(logs);
    guard.clear();
}

/// Emits a structured log line to the `WebView`.
pub fn emit_log(app: &AppHandle, event: &LauncherLogEvent) {
    let _ = app.emit(EVENT_LAUNCHER_LOG, event);
}

/// Records `event` into the backend reload-resilient ring buffer and emits it to the `WebView`.
pub fn record_and_emit_log(app: &AppHandle, logs: &LogBuffer, event: LauncherLogEvent) {
    emit_log(app, &event);
    push_buffered_log(logs, event);
}

/// Emits a [`ProcessSnapshot`] update to the `WebView`.
pub fn emit_status(app: &AppHandle, snapshot: &ProcessSnapshot) {
    let _ = app.emit(EVENT_LAUNCHER_STATUS, snapshot);
}
