/// Canonical internal English player role keys supported by Dread Hunger.
pub const PLAYER_NAME_LIST: [&str; 8] = [
    "Captain",
    "Chaplain",
    "Cook",
    "Doctor",
    "Engineer",
    "Hunter",
    "Marine",
    "Navigator",
];

/// Default loopback TCP connect/write timeout (ms) when calling `コンソール連携.js`.
pub const DEFAULT_TCP_TIMEOUT_MS: u64 = 1500;
/// Maximum permitted UTF-16LE byte payload sent over the local console bridge (64 KiB).
pub const MAX_CONSOLE_PACKET_UTF16_BYTES: usize = 64 * 1024;
/// Blueprint class path granted automatically when promoting a player to Thrall.
pub const BONE_DAGGER_ITEM: &str =
    "/Game/Blueprints/Inventory/Totem/BP_BoneDagger_Inventory.BP_BoneDagger_Inventory_C";

/// Maximum Unicode characters retained in formatted console command previews.
pub const MAX_LOG_TEXT_CHARS: usize = 64;
/// Numeric stat threshold above which `ApiCode::HighValueWarning` is returned.
pub const HIGH_STAT_WARNING_THRESHOLD: f64 = 500.0;
/// Largest exact integer representable in IEEE-754 `f64` (`Number.MAX_SAFE_INTEGER`).
pub const MAX_SAFE_INT_F64: f64 = 9_007_199_254_740_991.0;

/// HTTP-like numeric status codes returned by local Admin Console command handlers.
pub mod status_code {
    /// Action completed and broadcast (if enabled) succeeded.
    pub const SUCCESS: u16 = 200;
    /// Missing or empty required input parameter.
    pub const BAD_REQUEST: u16 = 400;
    /// Local loopback bridge failed to deliver the command to the server.
    pub const SERVER_ERROR: u16 = 504;
    /// Numeric value or item count failed validation.
    pub const INVALID_VALUE: u16 = 416;
    /// Primary action succeeded, but a follow-up item grant or broadcast failed.
    pub const PARTIAL_SUCCESS: u16 = 207;
}
