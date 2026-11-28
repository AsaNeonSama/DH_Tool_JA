use crate::console::bridge::build_console_broadcast_message;
use crate::console::dispatch::format::{
    emit_console_log_event, format_js_number, normalize_chat_message, parse_js_int_base10,
};
use crate::consts::console::{status_code, BONE_DAGGER_ITEM, HIGH_STAT_WARNING_THRESHOLD};
use crate::languages;
use crate::structs::console::{ConsoleActionPayload, ConsoleDispatchContext};
use crate::structs::languages::{ApiCode, BroadcastEvent, ConsoleLogEvent, LogCategoryCode};

/// Constructs a `ConsoleActionPayload` from an HTTP-like status code and `ApiCode`.
#[must_use]
fn action_result(status: u16, code: ApiCode) -> ConsoleActionPayload {
    ConsoleActionPayload { status, code }
}

/// Validates and executes a UE4 console command, adding Bone Dagger on Thrall toggle and optional broadcast.
pub async fn handle_console_command(
    ctx: &ConsoleDispatchContext<'_>,
    player_name: &str,
    command: &str,
) -> ConsoleActionPayload {
    let target_role: &str = player_name.trim();
    let trimmed_command: &str = command.trim();
    if target_role.is_empty() || trimmed_command.is_empty() {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::InvalidParams {
                category: LogCategoryCode::Command,
            },
        );
        return action_result(status_code::BAD_REQUEST, ApiCode::NetworkParamError);
    }

    let (raw_command_name, command_arg): (&str, &str) = match trimmed_command.split_once(' ') {
        Some((name, rest)) => (name, rest.trim()),
        None => (trimmed_command, ""),
    };
    let command_name: String = raw_command_name.to_ascii_lowercase();
    let normalized_command: String = if command_arg.is_empty() {
        command_name.clone()
    } else {
        format!("{command_name} {command_arg}")
    };

    if let Err(err) = ctx
        .bridge
        .execute_console_command(target_role, &normalized_command)
        .await
    {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::CommandResult {
                role_key: target_role,
                command: &normalized_command,
                added_bone_dagger: false,
                status: status_code::SERVER_ERROR,
                err_detail: Some(&err),
            },
        );
        return action_result(status_code::SERVER_ERROR, ApiCode::ServerExecutionError);
    }

    let mut added_bone_dagger: bool = false;
    if command_name == "setisthrall" && command_arg != "0" {
        added_bone_dagger = true;
        if ctx
            .bridge
            .add_inventory_item(target_role, BONE_DAGGER_ITEM, 1)
            .await
            .is_err()
        {
            emit_console_log_event(
                ctx.log_sink,
                &ConsoleLogEvent::CommandResult {
                    role_key: target_role,
                    command: &normalized_command,
                    added_bone_dagger,
                    status: status_code::PARTIAL_SUCCESS,
                    err_detail: None,
                },
            );
            return action_result(status_code::PARTIAL_SUCCESS, ApiCode::BroadcastPartialError);
        }
    }

    if ctx.auto_broadcast {
        if let Some(notice) =
            build_console_broadcast_message(target_role, &command_name, command_arg)
        {
            if ctx
                .bridge
                .broadcast_message_except(target_role, &notice)
                .await
                .is_err()
            {
                emit_console_log_event(
                    ctx.log_sink,
                    &ConsoleLogEvent::CommandResult {
                        role_key: target_role,
                        command: &normalized_command,
                        added_bone_dagger,
                        status: status_code::PARTIAL_SUCCESS,
                        err_detail: None,
                    },
                );
                return action_result(status_code::PARTIAL_SUCCESS, ApiCode::BroadcastPartialError);
            }
        }
    }

    emit_console_log_event(
        ctx.log_sink,
        &ConsoleLogEvent::CommandResult {
            role_key: target_role,
            command: &normalized_command,
            added_bone_dagger,
            status: status_code::SUCCESS,
            err_detail: None,
        },
    );
    action_result(status_code::SUCCESS, ApiCode::Success)
}

/// Validates and applies a numeric or boolean human character property update with optional broadcast.
pub async fn handle_set_human(
    ctx: &ConsoleDispatchContext<'_>,
    player_name: &str,
    prop_name: &str,
    raw_value: &str,
) -> ConsoleActionPayload {
    let target_role: &str = player_name.trim();
    let property_name: &str = prop_name.trim();
    let trimmed_value: &str = raw_value.trim();

    if target_role.is_empty() || property_name.is_empty() || trimmed_value.is_empty() {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::InvalidParams {
                category: LogCategoryCode::Status,
            },
        );
        return action_result(status_code::BAD_REQUEST, ApiCode::NetworkParamError);
    }

    let Some(property_value): Option<f64> = trimmed_value
        .parse::<f64>()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v >= 0.0)
    else {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::StatusInvalidValue {
                role_key: target_role,
                prop_name: property_name,
                raw_value: trimmed_value,
            },
        );
        return action_result(status_code::INVALID_VALUE, ApiCode::InvalidValueError);
    };

    let value_str: String = format_js_number(property_value);
    if let Err(err) = ctx
        .bridge
        .set_human_property(target_role, property_name, property_value)
        .await
    {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::StatusResult {
                role_key: target_role,
                prop_name: property_name,
                value_text: &value_str,
                status: status_code::SERVER_ERROR,
                err_detail: Some(&err),
            },
        );
        return action_result(status_code::SERVER_ERROR, ApiCode::ServerExecutionError);
    }

    if ctx.auto_broadcast {
        let notice: String = languages::render_broadcast(&BroadcastEvent::ModifiedStats {
            role_key: target_role,
        });
        if ctx
            .bridge
            .broadcast_message_except(target_role, &notice)
            .await
            .is_err()
        {
            emit_console_log_event(
                ctx.log_sink,
                &ConsoleLogEvent::StatusResult {
                    role_key: target_role,
                    prop_name: property_name,
                    value_text: &value_str,
                    status: status_code::PARTIAL_SUCCESS,
                    err_detail: None,
                },
            );
            return action_result(status_code::PARTIAL_SUCCESS, ApiCode::BroadcastPartialError);
        }
    }

    emit_console_log_event(
        ctx.log_sink,
        &ConsoleLogEvent::StatusResult {
            role_key: target_role,
            prop_name: property_name,
            value_text: &value_str,
            status: status_code::SUCCESS,
            err_detail: None,
        },
    );
    if property_value > HIGH_STAT_WARNING_THRESHOLD {
        return action_result(status_code::SUCCESS, ApiCode::HighValueWarning);
    }
    action_result(status_code::SUCCESS, ApiCode::Success)
}

/// Validates item count and grants an inventory item to the target player with optional broadcast.
pub async fn handle_add_item(
    ctx: &ConsoleDispatchContext<'_>,
    player_name: &str,
    item_name: &str,
    raw_count: &str,
) -> ConsoleActionPayload {
    let target_role: &str = player_name.trim();
    let item_blueprint_path: &str = item_name.trim();
    let count_str: &str = raw_count.trim();

    if target_role.is_empty() || item_blueprint_path.is_empty() || count_str.is_empty() {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::InvalidParams {
                category: LogCategoryCode::Item,
            },
        );
        return action_result(status_code::BAD_REQUEST, ApiCode::NetworkParamError);
    }

    let Some(item_count): Option<i64> = parse_js_int_base10(count_str).filter(|c: &i64| *c > 0)
    else {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::ItemInvalidCount {
                role_key: target_role,
                item_key: item_blueprint_path,
                raw_count: count_str,
            },
        );
        return action_result(status_code::INVALID_VALUE, ApiCode::InvalidValueError);
    };

    if let Err(err) = ctx
        .bridge
        .add_inventory_item(target_role, item_blueprint_path, item_count)
        .await
    {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::ItemResult {
                role_key: target_role,
                item_key: item_blueprint_path,
                count: item_count,
                status: status_code::SERVER_ERROR,
                err_detail: Some(&err),
            },
        );
        return action_result(status_code::SERVER_ERROR, ApiCode::ServerExecutionError);
    }

    if ctx.auto_broadcast {
        let notice: String = languages::render_broadcast(&BroadcastEvent::AcquiredItem {
            role_key: target_role,
            item_key: item_blueprint_path,
            count: item_count,
        });
        if ctx
            .bridge
            .broadcast_message_except(target_role, &notice)
            .await
            .is_err()
        {
            emit_console_log_event(
                ctx.log_sink,
                &ConsoleLogEvent::ItemResult {
                    role_key: target_role,
                    item_key: item_blueprint_path,
                    count: item_count,
                    status: status_code::PARTIAL_SUCCESS,
                    err_detail: None,
                },
            );
            return action_result(status_code::PARTIAL_SUCCESS, ApiCode::BroadcastPartialError);
        }
    }

    emit_console_log_event(
        ctx.log_sink,
        &ConsoleLogEvent::ItemResult {
            role_key: target_role,
            item_key: item_blueprint_path,
            count: item_count,
            status: status_code::SUCCESS,
            err_detail: None,
        },
    );
    action_result(status_code::SUCCESS, ApiCode::Success)
}

/// Validates capacity and updates a player's storage slot limit with optional broadcast.
pub async fn handle_set_storage(
    ctx: &ConsoleDispatchContext<'_>,
    player_name: &str,
    raw_limit: &str,
) -> ConsoleActionPayload {
    let target_role: &str = player_name.trim();
    let limit_str: &str = raw_limit.trim();

    if target_role.is_empty() || limit_str.is_empty() {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::InvalidParams {
                category: LogCategoryCode::Storage,
            },
        );
        return action_result(status_code::BAD_REQUEST, ApiCode::NetworkParamError);
    }

    let Some(storage_limit): Option<i64> = parse_js_int_base10(limit_str).filter(|l: &i64| *l > 0)
    else {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::StorageInvalidValue {
                role_key: target_role,
                raw_limit: limit_str,
            },
        );
        return action_result(status_code::INVALID_VALUE, ApiCode::InvalidValueError);
    };

    if let Err(err) = ctx
        .bridge
        .set_player_storage_limit(target_role, storage_limit)
        .await
    {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::StorageResult {
                role_key: target_role,
                limit: storage_limit,
                status: status_code::SERVER_ERROR,
                err_detail: Some(&err),
            },
        );
        return action_result(status_code::SERVER_ERROR, ApiCode::ServerExecutionError);
    }

    if ctx.auto_broadcast {
        let notice: String = languages::render_broadcast(&BroadcastEvent::StorageLimitChanged {
            role_key: target_role,
            limit: storage_limit,
        });
        if ctx
            .bridge
            .broadcast_message_except(target_role, &notice)
            .await
            .is_err()
        {
            emit_console_log_event(
                ctx.log_sink,
                &ConsoleLogEvent::StorageResult {
                    role_key: target_role,
                    limit: storage_limit,
                    status: status_code::PARTIAL_SUCCESS,
                    err_detail: None,
                },
            );
            return action_result(status_code::PARTIAL_SUCCESS, ApiCode::BroadcastPartialError);
        }
    }

    emit_console_log_event(
        ctx.log_sink,
        &ConsoleLogEvent::StorageResult {
            role_key: target_role,
            limit: storage_limit,
            status: status_code::SUCCESS,
            err_detail: None,
        },
    );
    action_result(status_code::SUCCESS, ApiCode::Success)
}

/// Normalizes and sends a direct in-game notification message to a single target player.
pub async fn handle_send_thrall_msg(
    ctx: &ConsoleDispatchContext<'_>,
    player_name: &str,
    raw_message: &str,
) -> ConsoleActionPayload {
    let target_role: &str = player_name.trim();
    let normalized_msg: String = normalize_chat_message(raw_message);
    let message: &str = normalized_msg.as_str();

    if target_role.is_empty() || message.is_empty() {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::InvalidParams {
                category: LogCategoryCode::Notice,
            },
        );
        return action_result(status_code::BAD_REQUEST, ApiCode::NetworkParamError);
    }

    if let Err(err) = ctx.bridge.send_player_message(target_role, message).await {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::NoticeResult {
                role_key: target_role,
                message,
                status: status_code::SERVER_ERROR,
                err_detail: Some(&err),
            },
        );
        return action_result(status_code::SERVER_ERROR, ApiCode::ServerExecutionError);
    }

    emit_console_log_event(
        ctx.log_sink,
        &ConsoleLogEvent::NoticeResult {
            role_key: target_role,
            message,
            status: status_code::SUCCESS,
            err_detail: None,
        },
    );
    action_result(status_code::SUCCESS, ApiCode::Success)
}

/// Normalizes and broadcasts an in-game notification message to all player roles.
pub async fn handle_broadcast(
    ctx: &ConsoleDispatchContext<'_>,
    raw_message: &str,
) -> ConsoleActionPayload {
    let normalized_msg: String = normalize_chat_message(raw_message);
    let message: &str = normalized_msg.as_str();
    if message.is_empty() {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::InvalidParams {
                category: LogCategoryCode::Broadcast,
            },
        );
        return action_result(status_code::BAD_REQUEST, ApiCode::NetworkParamError);
    }

    if let Err(err) = ctx.bridge.broadcast_message_to_all(message).await {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::BroadcastResult {
                message,
                status: status_code::SERVER_ERROR,
                err_detail: Some(&err),
            },
        );
        return action_result(status_code::SERVER_ERROR, ApiCode::ServerExecutionError);
    }

    emit_console_log_event(
        ctx.log_sink,
        &ConsoleLogEvent::BroadcastResult {
            message,
            status: status_code::SUCCESS,
            err_detail: None,
        },
    );
    action_result(status_code::SUCCESS, ApiCode::Success)
}

/// Validates the target role and requests the server to kick the player with optional broadcast.
pub async fn handle_kick_player(
    ctx: &ConsoleDispatchContext<'_>,
    player_name: &str,
) -> ConsoleActionPayload {
    let target_role: &str = player_name.trim();
    if target_role.is_empty() {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::InvalidParams {
                category: LogCategoryCode::Kick,
            },
        );
        return action_result(status_code::BAD_REQUEST, ApiCode::NetworkParamError);
    }

    if let Err(err) = ctx.bridge.kick_target_player(target_role).await {
        emit_console_log_event(
            ctx.log_sink,
            &ConsoleLogEvent::KickResult {
                role_key: target_role,
                status: status_code::SERVER_ERROR,
                err_detail: Some(&err),
            },
        );
        return action_result(status_code::SERVER_ERROR, ApiCode::ServerExecutionError);
    }

    if ctx.auto_broadcast {
        let notice: String = languages::render_broadcast(&BroadcastEvent::Kicked {
            role_key: target_role,
        });
        if ctx
            .bridge
            .broadcast_message_except(target_role, &notice)
            .await
            .is_err()
        {
            emit_console_log_event(
                ctx.log_sink,
                &ConsoleLogEvent::KickResult {
                    role_key: target_role,
                    status: status_code::PARTIAL_SUCCESS,
                    err_detail: None,
                },
            );
            return action_result(status_code::PARTIAL_SUCCESS, ApiCode::BroadcastPartialError);
        }
    }

    emit_console_log_event(
        ctx.log_sink,
        &ConsoleLogEvent::KickResult {
            role_key: target_role,
            status: status_code::SUCCESS,
            err_detail: None,
        },
    );
    action_result(status_code::SUCCESS, ApiCode::Success)
}
