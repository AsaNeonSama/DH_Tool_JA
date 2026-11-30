use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::structs::languages::ApiCode;

/// Structured log event payload delivered from local Admin Console dispatch to the GUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLogRecord {
    /// Local timestamp formatted as `HH:MM:SS`.
    pub time: String,
    /// Localized category badge label.
    pub category: String,
    /// UI badge tone string (`info`, `success`, `warn`, `error`, `blue`, `purple`).
    pub tone: String,
    /// ANSI-free localized action summary detail.
    pub detail: String,
}

/// Callback sink for structured in-app Admin Console log records.
pub type ConsoleLogSink = Arc<dyn Fn(ConsoleLogRecord) + Send + Sync>;

/// Result returned by local Admin Console command dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleActionPayload {
    /// HTTP-like numeric status code from `crate::consts::console::status_code`.
    pub status: u16,
    /// Wire `ApiCode` describing the localized toast notification.
    pub code: ApiCode,
}

/// JSON request payload sent over loopback UTF-16LE TCP to `default/コンソール連携.js`.
#[derive(Debug, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(crate) enum ConsoleBridgePayload<'a> {
    /// Executes a normalized UE4 console command for `target_role`.
    ExecuteConsoleCommand {
        /// Target player role key or identifier.
        #[serde(rename = "targetRole")]
        target_role: &'a str,
        /// Normalized command text.
        command: &'a str,
    },
    /// Updates a numeric or boolean property on the target human character.
    SetHumanProperty {
        /// Target player role key or identifier.
        #[serde(rename = "targetRole")]
        target_role: &'a str,
        /// UE4 property name on `ADH_HumanCharacter`.
        #[serde(rename = "propertyName")]
        property_name: &'a str,
        /// JSON numeric value applied to the property.
        #[serde(rename = "propertyValue")]
        property_value: serde_json::Number,
    },
    /// Grants one or more inventory items to `target_role`.
    AddInventoryItem {
        /// Target player role key or identifier.
        #[serde(rename = "targetRole")]
        target_role: &'a str,
        /// UE4 Blueprint class path of the inventory item.
        #[serde(rename = "itemBlueprintPath")]
        item_blueprint_path: &'a str,
        /// Positive item quantity to grant.
        #[serde(rename = "itemCount")]
        item_count: i64,
    },
    /// Sets the inventory slot capacity of `target_role`.
    SetStorageLimit {
        /// Target player role key or identifier.
        #[serde(rename = "targetRole")]
        target_role: &'a str,
        /// New positive inventory slot limit.
        #[serde(rename = "storageLimit")]
        storage_limit: i64,
    },
    /// Delivers a localized in-game notification message to `target_role`.
    SendThrallMessage {
        /// Target player role key or identifier.
        #[serde(rename = "targetRole")]
        target_role: &'a str,
        /// Normalized notification message body.
        message: &'a str,
    },
    /// Kicks `target_role` from the active match.
    KickPlayer {
        /// Target player role key or identifier.
        #[serde(rename = "targetRole")]
        target_role: &'a str,
    },
}

/// Loopback TCP client communicating with the injected `default/コンソール連携.js` patch.
#[derive(Debug, Clone)]
pub struct ConsoleBridge {
    /// Loopback TCP port (`127.0.0.1:port`) bound by the console patch.
    pub(crate) port: u16,
    /// Connect/write/shutdown timeout per packet.
    pub(crate) timeout: Duration,
}

/// Borrowed execution context passed to Admin Console dispatch handlers.
pub struct ConsoleDispatchContext<'a> {
    /// Loopback bridge used to deliver commands to the live game server.
    pub bridge: &'a ConsoleBridge,
    /// Whether successful actions should broadcast an in-game notice to other players.
    pub auto_broadcast: bool,
    /// Structured log sink receiving ANSI-free action records.
    pub log_sink: &'a ConsoleLogSink,
}
