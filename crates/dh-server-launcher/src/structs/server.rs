use crate::structs::languages::ServerMsgCode;

/// Severity level tag written to per-match `./patch_runtime_YYYYMMDD_HHMMSS.log` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchLogLevel {
    /// Informational runtime log entry.
    Info,
    /// Warning runtime log entry.
    Warn,
    /// Error runtime log entry.
    Error,
}

/// Static descriptor for a selectable Dread Hunger dedicated server map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapOption {
    /// Numeric selection key (`"1"`, `"2"`, `"3"`).
    pub key: &'static str,
    /// UE4 persistent level name (e.g. `"Departure_Persistent"`).
    pub id: &'static str,
    /// Localization code for the Japanese map label.
    pub label_code: ServerMsgCode,
}

/// Validated Dread Hunger dedicated server match rule parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerSettings {
    /// Maximum players allowed in the match (`1..=8`).
    pub max_players: u32,
    /// Number of in-game days before the blizzard starts (`2..=7`).
    pub days_before_blizzard: u32,
    /// Real-time duration of one in-game day in minutes (`5..=16`).
    pub day_minutes: u32,
    /// Wildlife damage multiplier (`0.25..=3.0`).
    pub predator_damage: f64,
    /// Cold exposure intensity multiplier (`0.25..=3.0`).
    pub cold_intensity: f64,
    /// Hunger drain rate multiplier (`0.25..=3.0`).
    pub hunger_rate: f64,
    /// Ship boiler coal consumption multiplier (`0.1..=2.0`).
    pub coal_burn_rate: f64,
    /// Number of Thrall players in the match (`0..=8`).
    pub thralls: u32,
}

/// Validated match map, rules, MOD selections, and rendered UE4 map query string.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchConfig {
    /// Selected UE4 persistent level identifier.
    pub map_id: &'static str,
    /// Localization code for the selected map label.
    pub map_label_code: ServerMsgCode,
    /// Validated match rule parameters.
    pub settings: ServerSettings,
    /// Deduplicated 1-based selected client-required Content MOD numbers.
    pub selected_content_option_numbers: Vec<u32>,
    /// Localized labels corresponding to `selected_content_option_numbers`.
    pub selected_content_option_labels: Vec<String>,
    /// Deduplicated 1-based selected server-only MOD numbers.
    pub selected_option_numbers: Vec<u32>,
    /// Localized labels corresponding to `selected_option_numbers`.
    pub selected_option_labels: Vec<String>,
    /// Pre-formatted UE4 `<MapId>?maxplayers=...` command-line argument.
    pub ue_map_argument: String,
}

/// Complete immutable server round launch plan combining port policy with [`MatchConfig`].
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchPlan {
    /// Loopback TCP port bound by `default/コンソール連携.js`.
    pub console_patch_port: u16,
    /// Two-port UDP pair `[primary, secondary]` for server rounds.
    pub server_ports: [u16; 2],
    /// Whether the supervisor alternates UDP ports between consecutive rounds.
    pub switch_port_on_restart: bool,
    /// Selected UE4 persistent level identifier.
    pub map_id: &'static str,
    /// Localization code for the selected map label.
    pub map_label_code: ServerMsgCode,
    /// Validated match rule parameters.
    pub settings: ServerSettings,
    /// Selected client-required Content MOD option numbers.
    pub selected_content_option_numbers: Vec<u32>,
    /// Localized labels for selected client-required Content MODs.
    pub selected_content_option_labels: Vec<String>,
    /// Selected server-only MOD option numbers.
    pub selected_option_numbers: Vec<u32>,
    /// Localized labels for selected server-only MODs.
    pub selected_option_labels: Vec<String>,
    /// Pre-formatted UE4 map-plus-query launch argument.
    pub ue_map_argument: String,
}
