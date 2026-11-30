/// File picker dialog title for selecting the Dread Hunger client executable.
pub const DIALOG_TITLE_EXE: &str = "DreadHunger-Win64-Shipping.exe を選択";
/// File picker extension filter label for Windows executables.
pub const DIALOG_FILTER_EXE: &str = "実行ファイル (*.exe)";

/// Mode label displayed when launching the game with all built-in MOD DLLs disabled.
pub const MODE_PLAIN: &str = "通常起動 (内蔵MOD無効)";
/// Mode label displayed when tracking an externally launched Dread Hunger process.
pub const MODE_EXTERNAL_RUNNING: &str = "既存プロセス稼働中";

/// Error returned when a second launch attempt occurs while launch/injection is in flight.
pub const ERR_LAUNCH_IN_PROGRESS: &str =
    "現在ゲームの起動処理を実行中です。完了までお待ちください。";
/// Error returned when the configured executable path is blank.
pub const ERR_EXE_PATH_EMPTY: &str = "実行ファイルパスが空です。対象EXEを指定してください。";
/// Error returned when termination is requested with no running tracked game process.
pub const ERR_NO_RUNNING_PROCESS: &str = "現在稼働中のゲームプロセスはありません。";
/// Error returned when Win32 process termination fails.
pub const ERR_TERMINATE_FAILED: &str = "ゲームプロセスの強制終了に失敗しました。";
