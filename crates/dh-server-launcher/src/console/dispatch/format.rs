use std::iter::Peekable;
use std::str::Chars;
use std::sync::Arc;

use crate::consts::console::{status_code, MAX_LOG_TEXT_CHARS, MAX_SAFE_INT_F64};
use crate::format::{format_local_time, sanitize_log_text};
use crate::languages;
use crate::structs::console::{ConsoleLogRecord, ConsoleLogSink};
use crate::structs::languages::{
    ConsoleLogDetailCode, ConsoleLogEvent, LogCategoryCode, ResultBadgeCode,
};

/// Returns a no-op `ConsoleLogSink` that discards emitted records.
#[must_use]
pub fn noop_console_log_sink() -> ConsoleLogSink {
    Arc::new(|_: ConsoleLogRecord| {})
}

/// Formats a numeric value using JavaScript-compatible integer rendering when exact.
pub(super) fn format_js_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= MAX_SAFE_INT_F64 {
        let int_text: String = format!("{value:.0}");
        if let Ok(int_val) = int_text.parse::<i64>() {
            return int_val.to_string();
        }
    }
    value.to_string()
}

/// Mimics `JavaScript` `Number.parseInt(text, 10)`.
pub(super) fn parse_js_int_base10(text: &str) -> Option<i64> {
    let trimmed: &str = text.trim_start();
    let mut chars: Peekable<Chars<'_>> = trimmed.chars().peekable();
    let negative: bool = match chars.peek() {
        Some('-') => {
            let _: Option<char> = chars.next();
            true
        }
        Some('+') => {
            let _: Option<char> = chars.next();
            false
        }
        _ => false,
    };

    let mut saw_digit: bool = false;
    let mut digits: String = String::with_capacity(20);
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            saw_digit = true;
            let _: Option<char> = chars.next();
            if digits.is_empty() && ch == '0' {
                continue;
            }
            if digits.len() >= 20 {
                return None;
            }
            digits.push(ch);
        } else {
            break;
        }
    }
    if !saw_digit {
        return None;
    }
    if digits.is_empty() {
        return Some(0);
    }
    let mut signed: String = String::with_capacity(digits.len() + usize::from(negative));
    if negative {
        signed.push('-');
    }
    signed.push_str(&digits);
    signed.parse::<i64>().ok()
}

/// Strips embedded NUL bytes and normalizes CRLF/CR newlines to LF before trimming.
pub(super) fn normalize_chat_message(raw_message: &str) -> String {
    let without_nul: String = raw_message.replace('\0', "");
    let normalized_crlf: String = without_nul.replace("\r\n", "\n").replace('\r', "\n");
    normalized_crlf.trim().to_string()
}

/// Formats a localized status badge (and optional sanitized error detail) for console logs.
#[must_use]
pub fn format_result_badge(status: u16, err_detail: Option<&str>) -> String {
    if status == status_code::SUCCESS {
        return languages::render_result_badge(ResultBadgeCode::Sent, "");
    }
    if status == status_code::PARTIAL_SUCCESS {
        return languages::render_result_badge(ResultBadgeCode::PartialFailure, "");
    }
    let suffix: String = match err_detail {
        Some(detail) if !detail.is_empty() => format!(": {}", sanitize_log_text(detail, 36)),
        _ => String::new(),
    };
    if status == status_code::SERVER_ERROR {
        languages::render_result_badge(ResultBadgeCode::SendFailed, &suffix)
    } else {
        languages::render_result_badge(ResultBadgeCode::Invalid, &suffix)
    }
}

/// Builds a concise, human-readable preview of a console command for the execution log.
#[must_use]
pub fn format_console_command_preview(command: &str) -> String {
    let trimmed: &str = command.trim();
    let (raw_cmd_name, cmd_arg): (&str, &str) = match trimmed.split_once(' ') {
        Some((name, rest)) => (name, rest.trim()),
        None => (trimmed, ""),
    };
    let cmd_name: String = raw_cmd_name.to_ascii_lowercase();
    if cmd_name == "summon" && !cmd_arg.is_empty() {
        if let Some(known_name) = languages::actor_display_name(cmd_arg) {
            return format!("summon {known_name}");
        }
    }
    if cmd_name == "endmatch" {
        let side_code: ConsoleLogDetailCode =
            if cmd_arg == "0" || cmd_arg.eq_ignore_ascii_case("false") {
                ConsoleLogDetailCode::EndMatchThrallsWin
            } else {
                ConsoleLogDetailCode::EndMatchExplorersWin
            };
        return format!("endmatch {}", languages::console_detail_text(side_code));
    }
    let normalized: String = if cmd_arg.is_empty() {
        cmd_name
    } else {
        format!("{cmd_name} {cmd_arg}")
    };
    sanitize_log_text(&normalized, MAX_LOG_TEXT_CHARS)
}

/// Resolves and sanitizes a player role display label for console log entries.
fn sanitize_role_label(role_key: &str) -> String {
    let display: &str = languages::player_role_name(role_key).unwrap_or(role_key);
    sanitize_log_text(display, 24)
}

/// Resolves and sanitizes an inventory item display label for console log entries.
fn sanitize_item_label(item_key: &str) -> String {
    let display: &str = languages::actor_display_name(item_key).unwrap_or(item_key);
    sanitize_log_text(display, 40)
}

/// Selects the UI log badge tone string for the given category and result status code.
fn tone_for_status_and_category(category: LogCategoryCode, status: u16) -> &'static str {
    if status == status_code::SERVER_ERROR {
        return "error";
    }
    if status != status_code::SUCCESS {
        return "warn";
    }
    match category {
        LogCategoryCode::Item => "success",
        LogCategoryCode::Status => "blue",
        LogCategoryCode::Storage => "purple",
        LogCategoryCode::Notice | LogCategoryCode::Broadcast => "warn",
        LogCategoryCode::Kick => "error",
        LogCategoryCode::Command => "info",
    }
}

/// Renders a structured `ConsoleLogEvent` into an ANSI-free `ConsoleLogRecord`.
#[must_use]
pub fn render_console_log_record(event: &ConsoleLogEvent<'_>) -> ConsoleLogRecord {
    let (category, tone, detail): (LogCategoryCode, &'static str, String) = match event {
        ConsoleLogEvent::InvalidParams { category } => (
            *category,
            "warn",
            format!(
                "{} {}",
                languages::console_detail_text(ConsoleLogDetailCode::InvalidParams),
                format_result_badge(status_code::BAD_REQUEST, None)
            ),
        ),
        ConsoleLogEvent::CommandResult {
            role_key,
            command,
            added_bone_dagger,
            status,
            err_detail,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let cmd_preview: String = format_console_command_preview(command);
            let extra_note: &str = if *added_bone_dagger {
                languages::console_detail_text(ConsoleLogDetailCode::BoneDaggerAddedSuffix)
            } else {
                ""
            };
            (
                LogCategoryCode::Command,
                tone_for_status_and_category(LogCategoryCode::Command, *status),
                format!(
                    "{role_label} -> {cmd_preview}{extra_note} {}",
                    format_result_badge(*status, *err_detail)
                ),
            )
        }
        ConsoleLogEvent::StatusInvalidValue {
            role_key,
            prop_name,
            raw_value,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let safe_prop: String = sanitize_log_text(prop_name, 32);
            let safe_val: String = sanitize_log_text(raw_value, 16);
            let reason: &str =
                languages::console_detail_text(ConsoleLogDetailCode::InvalidNumberReason);
            (
                LogCategoryCode::Status,
                "warn",
                format!(
                    "{role_label} | {safe_prop} = {safe_val} {}",
                    format_result_badge(status_code::INVALID_VALUE, Some(reason))
                ),
            )
        }
        ConsoleLogEvent::StatusResult {
            role_key,
            prop_name,
            value_text,
            status,
            err_detail,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let safe_prop: String = sanitize_log_text(prop_name, 32);
            (
                LogCategoryCode::Status,
                tone_for_status_and_category(LogCategoryCode::Status, *status),
                format!(
                    "{role_label} | {safe_prop} = {value_text} {}",
                    format_result_badge(*status, *err_detail)
                ),
            )
        }
        ConsoleLogEvent::ItemInvalidCount {
            role_key,
            item_key,
            raw_count,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let item_label: String = sanitize_item_label(item_key);
            let safe_count: String = sanitize_log_text(raw_count, 12);
            let reason: &str =
                languages::console_detail_text(ConsoleLogDetailCode::InvalidCountReason);
            (
                LogCategoryCode::Item,
                "warn",
                format!(
                    "{role_label} | {item_label} x{safe_count} {}",
                    format_result_badge(status_code::INVALID_VALUE, Some(reason))
                ),
            )
        }
        ConsoleLogEvent::ItemResult {
            role_key,
            item_key,
            count,
            status,
            err_detail,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let item_label: String = sanitize_item_label(item_key);
            (
                LogCategoryCode::Item,
                tone_for_status_and_category(LogCategoryCode::Item, *status),
                format!(
                    "{role_label} | {item_label} x{count} {}",
                    format_result_badge(*status, *err_detail)
                ),
            )
        }
        ConsoleLogEvent::StorageInvalidValue {
            role_key,
            raw_limit,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let cap_label: &str =
                languages::console_detail_text(ConsoleLogDetailCode::StorageCapacityLabel);
            let safe_limit: String = sanitize_log_text(raw_limit, 12);
            let reason: &str =
                languages::console_detail_text(ConsoleLogDetailCode::InvalidValueReason);
            (
                LogCategoryCode::Storage,
                "warn",
                format!(
                    "{role_label} | {cap_label} {safe_limit} {}",
                    format_result_badge(status_code::INVALID_VALUE, Some(reason))
                ),
            )
        }
        ConsoleLogEvent::StorageResult {
            role_key,
            limit,
            status,
            err_detail,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let cap_label: &str =
                languages::console_detail_text(ConsoleLogDetailCode::StorageCapacityLabel);
            (
                LogCategoryCode::Storage,
                tone_for_status_and_category(LogCategoryCode::Storage, *status),
                format!(
                    "{role_label} | {cap_label} {limit} {}",
                    format_result_badge(*status, *err_detail)
                ),
            )
        }
        ConsoleLogEvent::NoticeResult {
            role_key,
            message,
            status,
            err_detail,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let safe_msg: String = sanitize_log_text(message, 48);
            let quoted: String = languages::quote_message(&safe_msg);
            (
                LogCategoryCode::Notice,
                tone_for_status_and_category(LogCategoryCode::Notice, *status),
                format!(
                    "{role_label} -> {quoted} {}",
                    format_result_badge(*status, *err_detail)
                ),
            )
        }
        ConsoleLogEvent::BroadcastResult {
            message,
            status,
            err_detail,
        } => {
            let target_all: &str =
                languages::console_detail_text(ConsoleLogDetailCode::BroadcastAllTarget);
            let safe_msg: String = sanitize_log_text(message, 48);
            let quoted: String = languages::quote_message(&safe_msg);
            (
                LogCategoryCode::Broadcast,
                tone_for_status_and_category(LogCategoryCode::Broadcast, *status),
                format!(
                    "{target_all} -> {quoted} {}",
                    format_result_badge(*status, *err_detail)
                ),
            )
        }
        ConsoleLogEvent::KickResult {
            role_key,
            status,
            err_detail,
        } => {
            let role_label: String = sanitize_role_label(role_key);
            let kick_verb: &str = languages::console_detail_text(ConsoleLogDetailCode::KickVerb);
            (
                LogCategoryCode::Kick,
                tone_for_status_and_category(LogCategoryCode::Kick, *status),
                format!(
                    "{role_label} {kick_verb} {}",
                    format_result_badge(*status, *err_detail)
                ),
            )
        }
    };

    ConsoleLogRecord {
        time: format_local_time(),
        category: languages::log_category_text(category).to_string(),
        tone: tone.to_string(),
        detail,
    }
}

/// Renders `event` into a `ConsoleLogRecord` and forwards it to `sink`.
pub fn emit_console_log_event(sink: &ConsoleLogSink, event: &ConsoleLogEvent<'_>) {
    let record: ConsoleLogRecord = render_console_log_record(event);
    (sink)(record);
}
