use std::sync::atomic::AtomicU64;

/// Monotonic counter used to generate unique temporary filenames during atomic config saves.
pub(crate) static CONFIG_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Default relative path to the persistent server launcher configuration file.
pub const CONFIG_RELATIVE_PATH: &str = "./launcher_config.json";
/// Upper byte limit enforced when reading `launcher_config.json` (1 MiB).
pub const MAX_CONFIG_FILE_BYTES: u64 = 1024 * 1024;
/// Minimum allowed unprivileged TCP/UDP port number.
pub const MIN_VALID_PORT: u16 = 1024;
/// Maximum allowed TCP/UDP port number.
pub const MAX_VALID_PORT: u16 = 65535;
/// Minimum allowed post-match auto-restart countdown duration in seconds.
pub const MIN_RESTART_WAIT_SECONDS: u64 = 1;
/// Maximum allowed post-match auto-restart countdown duration in seconds.
pub const MAX_RESTART_WAIT_SECONDS: u64 = 300;
/// Largest exact integer representable in IEEE-754 `f64` (`Number.MAX_SAFE_INTEGER`).
pub const MAX_SAFE_INT_F64: f64 = 9_007_199_254_740_991.0;

/// Default alternating UDP game server port pair.
pub const DEFAULT_SERVER_PORTS: [u16; 2] = [7895, 7897];
/// Default toggle enabling UDP port alternation between consecutive matches.
pub const DEFAULT_SWITCH_PORT_ON_RESTART: bool = true;
/// Default loopback TCP port used by `コンソール連携.js`.
pub const DEFAULT_CONSOLE_PATCH_PORT: u16 = 7893;
/// Default post-match restart countdown duration in seconds.
pub const DEFAULT_RESTART_WAIT_SECONDS: u64 = 10;
/// Default auto-broadcast toggle for Admin Console commands.
pub const DEFAULT_AUTO_BROADCAST: bool = true;
/// Default relative path to the bootstrap dedicated server executable.
pub const DEFAULT_SERVER_EXECUTABLE: &str = "./DreadHungerServer.exe";
/// Default relative path to the Win64 Shipping dedicated server binary.
pub const DEFAULT_SHIPPING_EXECUTABLE: &str =
    "./DreadHunger/Binaries/Win64/DreadHungerServer-Win64-Shipping.exe";
/// Default OS process image name monitored by the supervisor.
pub const DEFAULT_SHIPPING_PROCESS_NAME: &str = "DreadHungerServer-Win64-Shipping.exe";
