/// Upper byte bound when reading a Steam `libraryfolders.vdf` file (4 MiB).
pub const MAX_VDF_FILE_BYTES: u64 = 4_194_304;
/// Maximum number of deduplicated Steam library root directories inspected during auto-detection.
pub const MAX_STEAM_LIBRARY_ROOTS: usize = 256;

/// Relative dedicated server executable suffix inside each Steam library root folder.
pub const STEAM_SERVER_COMMON_SUFFIX: &str = r"steamapps\common\Dread Hunger\WindowsServer\DreadHunger\Binaries\Win64\DreadHungerServer-Win64-Shipping.exe";

/// Standard drive-relative paths to Steam's `libraryfolders.vdf` manifest.
pub const STEAM_LIBRARY_VDF_RELATIVE_PATHS: &[&str] = &[
    r"Program Files (x86)\Steam\steamapps\libraryfolders.vdf",
    r"Program Files\Steam\steamapps\libraryfolders.vdf",
    r"Steam\steamapps\libraryfolders.vdf",
];

/// Common drive-relative Steam installation and secondary library folder names.
pub const STEAM_ROOT_CANDIDATES: &[&str] = &[
    r"Program Files (x86)\Steam",
    r"Program Files\Steam",
    r"SteamLibrary",
    r"Steam",
    r"Games\SteamLibrary",
];
