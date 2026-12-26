use std::sync::atomic::AtomicU64;

/// Monotonic sequence counter for collision-free temporary config filenames.
pub(crate) static CONFIG_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Persistent client launcher configuration filename stored in the working directory.
pub const CONFIG_FILE_NAME: &str = "launcher_config.json";
/// Default portable relative path to the Dread Hunger client shipping executable.
pub const DEFAULT_EXE_RELATIVE_PATH: &str =
    "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe";
/// Expected Windows executable extension used by the file picker filter.
pub const EXE_FILE_EXTENSION: &str = "exe";
/// Top-level game content subdirectory expected alongside `DH_ClientLauncher.exe`.
pub const GAME_CONTENT_ROOT_DIR: &str = "DreadHunger";
/// Maximum allowed byte length when reading `launcher_config.json` (1 MiB).
pub const MAX_CONFIG_FILE_BYTES: u64 = 1_048_576;
