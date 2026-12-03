/// Windows Registry subkey under `HKCU` holding Steam user configuration (`SteamExe`, `SteamPath`).
pub const REG_SUBKEY_STEAM_HKCU: &str = r"Software\Valve\Steam";
/// Windows Registry subkey under `HKCU` holding live Steam IPC process info (`pid`, `ActiveUser`, `SteamClientDll64`).
pub const REG_SUBKEY_STEAM_ACTIVE_PROCESS: &str = r"Software\Valve\Steam\ActiveProcess";
/// Windows Registry subkey under `HKLM` (32-bit WOW64 view) holding `InstallPath`.
pub const REG_SUBKEY_STEAM_HKLM_WOW64: &str = r"SOFTWARE\WOW6432Node\Valve\Steam";
/// Windows Registry subkey under `HKLM` (native 64-bit view) holding `InstallPath`.
pub const REG_SUBKEY_STEAM_HKLM_NATIVE: &str = r"SOFTWARE\Valve\Steam";

/// Registry value name storing the full path to `steam.exe` under `HKCU\Software\Valve\Steam`.
pub const REG_VAL_STEAM_EXE: &str = "SteamExe";
/// Registry value name storing the Steam root folder under `HKCU\Software\Valve\Steam`.
pub const REG_VAL_STEAM_PATH: &str = "SteamPath";
/// Registry value name storing the Steam install folder under `HKLM`.
pub const REG_VAL_INSTALL_PATH: &str = "InstallPath";
/// Registry DWORD value name storing the active Steam client PID.
pub const REG_VAL_ACTIVE_PID: &str = "pid";
/// Registry DWORD value name storing the signed-in 32-bit Steam `AccountID` (`0` when logged out).
pub const REG_VAL_ACTIVE_USER: &str = "ActiveUser";
/// Registry string value name storing the 64-bit `steamclient64.dll` path.
pub const REG_VAL_STEAM_CLIENT_DLL64: &str = "SteamClientDll64";

/// Expected executable filename for the Windows Steam client process.
pub const STEAM_EXE_NAME: &str = "steam.exe";
/// Default subfolder name under `%ProgramFiles(x86)%` / `%ProgramFiles%` for Steam installation.
pub const STEAM_DEFAULT_DIR_NAME: &str = "Steam";
/// Protocol URI fallback used via `ShellExecuteW` when `steam.exe` cannot be located directly.
pub const STEAM_OPEN_MAIN_URI: &str = "steam://open/main";
/// Maximum parent directory depth walked from the configured game EXE when searching for `steam.exe`.
pub const MAX_STEAM_ANCESTOR_DEPTH: usize = 8;

/// Environment variable names stripped when spawning `steam.exe` so game-child variables never leak.
pub const STEAM_STRIP_ENV_KEYS: &[&str] = &[
    "SteamAppId",
    "SteamGameId",
    "SteamOverlayGameId",
    "SteamClientLaunch",
];

/// Polling interval (ms) while waiting for Steam startup and user login.
pub const STEAM_POLL_INTERVAL_MS: u64 = 500;
/// Maximum seconds to wait for `steam.exe` to appear after triggering auto-launch.
pub const STEAM_PROCESS_APPEAR_TIMEOUT_SECS: u64 = 15;
/// Maximum total seconds to wait for Steam to become logged-in and IPC-ready.
pub const STEAM_READY_TIMEOUT_SECS: u64 = 90;
/// Cold-start stabilization delay (ms) after Steam transitions into `Ready` so `BLoggedOn()`/`BIsSubscribed()` complete.
pub const STEAM_POST_LOGIN_SETTLE_MS: u64 = 2500;
/// Cancellation check granularity (ms) during the post-login stabilization window.
pub const STEAM_SETTLE_SLICE_MS: u64 = 250;
/// Continuous disappearance grace (ms) after reaching `WaitingForLogin` before treating Steam as user-closed.
pub const STEAM_EARLY_EXIT_GRACE_MS: u64 = 5000;

/// Localized UI status detail while launching or initializing Steam.
pub const STEAM_DETAIL_STARTING: &str = "Steam を起動しています...";
/// Localized UI status detail while Steam is running and awaiting user login / Steam Guard.
pub const STEAM_DETAIL_WAITING_LOGIN: &str = "Steam のログイン完了を待機中...";
/// Localized UI status detail during cold-start post-login stabilization.
pub const STEAM_DETAIL_SETTLING: &str = "Steam の接続確立を待機中...";

/// Machine-readable error prefix returned when Steam is not ready and the caller has not opted in,
/// instructing the `WebView` to seamlessly open the Steam confirmation modal instead of an error toast.
pub const STEAM_CONFIRM_REQUIRED_PREFIX: &str = "STEAM_CONFIRM_REQUIRED:";
/// Localized error returned when the user cancels while waiting for Steam.
pub const ERR_STEAM_WAIT_CANCELLED: &str = "Steam 起動待機をキャンセルしました。";
/// Localized error returned when `steam.exe` does not appear within `STEAM_PROCESS_APPEAR_TIMEOUT_SECS`.
pub const ERR_STEAM_PROCESS_NOT_FOUND: &str =
    "Steam プロセスの起動を確認できませんでした。Steam が正しくインストールされているか確認してから再試行してください。";
/// Localized error returned when Steam closes while waiting for the user to log in.
pub const ERR_STEAM_EXITED_BEFORE_LOGIN: &str =
    "Steam が終了したため起動を中止しました。Steam にログインしてから再試行してください。";
/// Localized error returned when Steam login does not finish within `STEAM_READY_TIMEOUT_SECS`.
pub const ERR_STEAM_LOGIN_TIMEOUT: &str =
    "Steam へのログイン完了がタイムアウトしました (90秒)。Steam にログインしてから再度起動してください。";
/// Localized error returned when Steam startup/IPC initialization times out.
pub const ERR_STEAM_START_TIMEOUT: &str =
    "Steam の起動完了がタイムアウトしました (90秒)。Steam が正常に起動・ログインできているか確認してから再試行してください。";
