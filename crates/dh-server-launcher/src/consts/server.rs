use crate::structs::languages::ServerMsgCode;
use crate::structs::server::MapOption;

/// Filename prefix for managed per-match patch runtime logs.
pub const PATCH_RUNTIME_LOG_PREFIX: &str = "patch_runtime_";
/// Filename extension for managed per-match patch runtime logs.
pub const PATCH_RUNTIME_LOG_EXTENSION: &str = ".log";
/// Maximum number of recent match patch runtime logs retained on disk.
pub const MAX_PATCH_RUNTIME_LOG_FILES: usize = 3;
/// Maximum Unicode characters written per runtime patch log line.
pub const MAX_PATCH_LOG_LINE_CHARS: usize = 4_096;
/// Hard byte cap per patch runtime log file (16 MiB).
pub const MAX_PATCH_RUNTIME_LOG_BYTES: u64 = 16 * 1024 * 1024;
/// Unreal Engine project argument passed first to the dedicated server binary.
pub const UE_PROJECT_NAME: &str = "DreadHunger";
/// Legacy Frida gadget DLL filename detected alongside the server binary to warn users.
pub const LEGACY_GADGET_DLL_FILENAME: &str = "frida.dll";
/// Watchdog polling interval (ms) for process aliveness and UDP socket inspection.
pub const SERVER_CHECK_INTERVAL_MS: u64 = 1_000;
/// Delay (ms) before retrying server startup after an injection failure when watchdog is ON.
pub const STARTUP_RETRY_DELAY_MS: u64 = 5_000;
/// Consecutive missing-UDP watchdog polls required before restarting a wedged server.
pub const UDP_MISSING_STREAK_LIMIT: u32 = 3;
/// Timeout (seconds) waiting for Frida Gadget / OEP initialization per match launch.
pub const INJECTION_INIT_TIMEOUT_SECS: u64 = 30;
/// Grace period (ms) allowing the server process to exit cleanly before forced cleanup.
pub const DETACH_EXIT_GRACE_MS: u64 = 500;

/// Vanilla default player limit (`maxplayers`).
pub const DEFAULT_MAX_PLAYERS: u32 = 8;
/// Vanilla default days before blizzard starts (`daysbeforeblizzard`).
pub const DEFAULT_DAYS_BEFORE_BLIZZARD: u32 = 3;
/// Vanilla default day length in minutes (`dayminutes`).
pub const DEFAULT_DAY_MINUTES: u32 = 9;
/// Vanilla default predator damage multiplier (`predatordamage`).
pub const DEFAULT_PREDATOR_DAMAGE: f64 = 1.0;
/// Vanilla default cold intensity multiplier (`coldintensity`).
pub const DEFAULT_COLD_INTENSITY: f64 = 1.0;
/// Vanilla default hunger drain multiplier (`hungerrate`).
pub const DEFAULT_HUNGER_RATE: f64 = 1.0;
/// Vanilla default boiler coal burn rate multiplier (`coalburnrate`).
pub const DEFAULT_COAL_BURN_RATE: f64 = 1.0;
/// Vanilla default Thrall count (`thralls`).
pub const DEFAULT_THRALLS: u32 = 2;

/// Official Dread Hunger dedicated server maps selectable in the launcher.
pub const MAP_OPTIONS: [MapOption; 3] = [
    MapOption {
        key: "1",
        id: "Departure_Persistent",
        label_code: ServerMsgCode::MapLabel1,
    },
    MapOption {
        key: "2",
        id: "Expanse_Persistent",
        label_code: ServerMsgCode::MapLabel2,
    },
    MapOption {
        key: "3",
        id: "Approach_Persistent",
        label_code: ServerMsgCode::MapLabel3,
    },
];
