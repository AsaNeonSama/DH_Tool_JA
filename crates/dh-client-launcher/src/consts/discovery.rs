/// Upper byte bound when reading a Steam `libraryfolders.vdf` file (4 MiB).
pub const MAX_VDF_FILE_BYTES: u64 = 4_194_304;
/// Maximum number of deduplicated Steam library root directories inspected during auto-detection.
pub const MAX_STEAM_LIBRARY_ROOTS: usize = 256;

/// Relative client executable paths checked first before scanning Steam drives.
pub const RELATIVE_EXE_CANDIDATES: &[&str] = &[
    "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
    "./DreadHunger-Win64-Shipping.exe",
    "../DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
    "../DreadHunger-Win64-Shipping.exe",
];

/// Relative executable suffix inside each Steam library root folder.
pub const STEAM_COMMON_SUFFIX: &str =
    r"steamapps\common\Dread Hunger\DreadHunger\Binaries\Win64\DreadHunger-Win64-Shipping.exe";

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

/// Localized Japanese description shown for the built-in EOS fix toggle.
pub const EOS_FIX_DESCRIPTION: &str = "切断後の再接続回復・同ポート再起動修正";
/// Localized Japanese description shown for the built-in UE debug console toggle.
pub const CLIENT_CONSOLE_DESCRIPTION: &str =
    "UE4デバッグコンソール有効化 (~ / F10 で開閉・開発コマンド対応)";
/// Localized Japanese description shown for the built-in voice client toggle.
pub const VOICE_CLIENT_DESCRIPTION: &str =
    "自有音声クライアント (追加ポート不要・同一UDPポート3D音声 / ロビーEOS自動切替)";
