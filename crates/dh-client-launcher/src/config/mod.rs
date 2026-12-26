use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;

use crate::consts::config::{
    CONFIG_FILE_NAME, CONFIG_WRITE_SEQ, DEFAULT_EXE_RELATIVE_PATH, GAME_CONTENT_ROOT_DIR,
    MAX_CONFIG_FILE_BYTES,
};
use crate::consts::discovery::RELATIVE_EXE_CANDIDATES;
use crate::consts::messages::MODE_PLAIN;
use crate::structs::builtin_dlls::BuiltinDllConfig;
use crate::structs::config::{BaseDirResolution, FileStatuses, LauncherConfig};
use crate::structs::state::TempFileGuard;

impl TempFileGuard {
    /// Creates an armed temporary-file guard that deletes `path` on drop unless disarmed.
    #[must_use]
    pub(crate) const fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// Disarms automatic deletion after the temporary file has been atomically renamed.
    pub(crate) fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempFileGuard {
    /// Removes the guarded temporary file if still armed.
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

impl Default for LauncherConfig {
    /// Returns default relative executable path and default built-in DLL toggles.
    fn default() -> Self {
        Self {
            exe_path: DEFAULT_EXE_RELATIVE_PATH.to_string(),
            builtin: BuiltinDllConfig::default(),
        }
    }
}

/// Reads a UTF-8 text file enforcing a strict upper bound of `max_bytes` both before allocation
/// (metadata check) and during streaming read (`Read::take` TOCTOU defense), stripping an optional
/// leading UTF-8 BOM.
pub fn read_bounded_utf8_file(path: &Path, max_bytes: u64) -> io::Result<String> {
    let meta: fs::Metadata = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "対象パスは通常のファイルではありません",
        ));
    }
    if meta.len() > max_bytes {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!(
                "ファイルサイズが上限 ({max_bytes} B) を超えています ({} B)",
                meta.len()
            ),
        ));
    }

    let file: File = File::open(path)?;
    let max_usize: usize = usize::try_from(max_bytes).unwrap_or(usize::MAX);
    let reserve: usize = usize::try_from(meta.len()).unwrap_or(0).min(max_usize);
    let mut bytes: Vec<u8> = Vec::with_capacity(reserve);
    let mut limited: io::Take<File> = file.take(max_bytes.saturating_add(1));
    let _read_count: usize = limited.read_to_end(&mut bytes)?;
    if bytes.len() > max_usize {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("ファイルサイズが上限 ({max_bytes} B) を超えています"),
        ));
    }

    let text: String = String::from_utf8(bytes).map_err(|err: std::string::FromUtf8Error| {
        io::Error::new(ErrorKind::InvalidData, format!("UTF-8変換エラー: {err}"))
    })?;
    if let Some(stripped) = text.strip_prefix('\u{FEFF}') {
        Ok(stripped.to_string())
    } else {
        Ok(text)
    }
}

/// Returns `true` when `dir` contains any known relative Dread Hunger client executable layout.
#[must_use]
fn dir_has_client_layout(dir: &Path) -> bool {
    RELATIVE_EXE_CANDIDATES
        .iter()
        .any(|rel: &&str| resolve_entry_path(dir, rel).is_file())
}

/// Selects the launcher base directory given an optional process working directory (`cwd`) and
/// optional executable parent directory (`exe_dir`).
///
/// Priority:
/// 1. `cwd` if it contains a valid client executable layout (normal double-click or explicit cwd).
/// 2. `exe_dir` if it contains a valid client executable layout (fixes browser download "Open",
///    UAC "Run as Administrator" `System32` cwd, shortcuts with missing Start-in, etc.).
/// 3. `exe_dir` if it already holds `launcher_config.json`.
/// 4. `cwd` if it already holds `launcher_config.json`.
/// 5. `exe_dir` when available, otherwise `cwd`, otherwise `.`.
#[must_use]
pub fn resolve_base_dir_from(cwd: Option<&Path>, exe_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = cwd {
        if dir_has_client_layout(dir) {
            return dir.to_path_buf();
        }
    }
    if let Some(dir) = exe_dir {
        if dir_has_client_layout(dir) {
            return dir.to_path_buf();
        }
    }
    if let Some(dir) = exe_dir {
        if dir.join(CONFIG_FILE_NAME).is_file() {
            return dir.to_path_buf();
        }
    }
    if let Some(dir) = cwd {
        if dir.join(CONFIG_FILE_NAME).is_file() {
            return dir.to_path_buf();
        }
    }
    if let Some(dir) = exe_dir {
        return dir.to_path_buf();
    }
    if let Some(dir) = cwd {
        return dir.to_path_buf();
    }
    PathBuf::from(".")
}

/// Resolves the launcher base directory together with the raw startup `cwd` and `current_exe`
/// inputs so missing-executable diagnostics can expose sandbox/temp/working-directory redirections.
#[must_use]
pub fn resolve_base_dir_detailed() -> BaseDirResolution {
    let initial_cwd: Option<PathBuf> = std::env::current_dir().ok();
    let current_exe: Option<PathBuf> = std::env::current_exe().ok();
    let exe_dir: Option<&Path> = current_exe.as_deref().and_then(Path::parent);
    let base_dir: PathBuf = resolve_base_dir_from(initial_cwd.as_deref(), exe_dir);
    BaseDirResolution {
        initial_cwd,
        current_exe,
        base_dir,
    }
}

/// Resolves the launcher base directory, checking both the current working directory and the
/// parent directory of `current_exe()` so browser, shortcut, and elevated launches still locate
/// the game directory and persist `launcher_config.json` next to `DH_ClientLauncher.exe`.
#[must_use]
pub fn resolve_base_dir() -> PathBuf {
    resolve_base_dir_detailed().base_dir
}

/// Lexically collapses `.` and safe `..` segments without requiring filesystem access.
fn clean_path_components(path: &Path) -> PathBuf {
    let mut cleaned: PathBuf = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let can_pop: bool =
                    matches!(cleaned.components().next_back(), Some(Component::Normal(_)));
                if can_pop {
                    let _ = cleaned.pop();
                } else {
                    cleaned.push(component.as_os_str());
                }
            }
            other => cleaned.push(other.as_os_str()),
        }
    }
    if cleaned.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        cleaned
    }
}

/// Resolves a configured relative or absolute path against `base_dir`,
/// stripping redundant `.` segments and normalizing path separators.
#[must_use]
pub fn resolve_entry_path(base_dir: &Path, raw: &str) -> PathBuf {
    let trimmed: &str = raw.trim();
    let candidate: PathBuf = PathBuf::from(trimmed);
    let combined: PathBuf = if candidate.is_absolute() {
        candidate
    } else {
        base_dir.join(candidate)
    };
    clean_path_components(&combined)
}

/// Formats `path` relative to `base_dir` (`./...` with forward slashes) when inside `base_dir`,
/// keeping external selections portable without hardcoding workspace paths.
#[must_use]
pub fn normalize_display_path(base_dir: &Path, path: &Path) -> String {
    let canonical_base: PathBuf =
        fs::canonicalize(base_dir).unwrap_or_else(|_: io::Error| base_dir.to_path_buf());
    let canonical_path: PathBuf =
        fs::canonicalize(path).unwrap_or_else(|_: io::Error| path.to_path_buf());

    if let Ok(rel) = canonical_path.strip_prefix(&canonical_base) {
        let rel_str: String = rel.to_string_lossy().replace('\\', "/");
        if rel_str.is_empty() {
            return ".".to_string();
        }
        return format!("./{rel_str}");
    }

    if let Ok(rel) = path.strip_prefix(base_dir) {
        let rel_str: String = rel.to_string_lossy().replace('\\', "/");
        if !rel_str.is_empty() {
            return format!("./{rel_str}");
        }
    }

    path.to_string_lossy().to_string()
}

/// Loads `./launcher_config.json` from `base_dir`, or creates it with relative defaults
/// and built-in client MOD toggles enabled on first run.
pub fn load_or_create_config_in(base_dir: &Path) -> Result<LauncherConfig, String> {
    let config_path: PathBuf = base_dir.join(CONFIG_FILE_NAME);
    if config_path.is_file() {
        let raw: String = read_bounded_utf8_file(&config_path, MAX_CONFIG_FILE_BYTES)
            .map_err(|err: io::Error| format!("設定ファイルの読込に失敗しました: {err}"))?;
        let mut parsed: LauncherConfig =
            serde_json::from_str(&raw).map_err(|err: serde_json::Error| {
                format!("設定ファイルのJSON解析に失敗しました: {err}")
            })?;
        if parsed.exe_path.trim().is_empty() {
            parsed.exe_path = DEFAULT_EXE_RELATIVE_PATH.to_string();
        }
        return Ok(parsed);
    }

    let config: LauncherConfig = LauncherConfig::default();
    save_config_in(base_dir, &config)?;
    Ok(config)
}

/// Persists `config` to `<base_dir>/launcher_config.json` with pretty UTF-8 JSON using an atomic
/// temporary-file write and rename with clean fallback.
pub fn save_config_in(base_dir: &Path, config: &LauncherConfig) -> Result<(), String> {
    let config_path: PathBuf = base_dir.join(CONFIG_FILE_NAME);
    let json: String = serde_json::to_string_pretty(config)
        .map_err(|err: serde_json::Error| format!("設定JSONの生成に失敗しました: {err}"))?;
    let payload: String = format!("{json}\n");

    let seq: u64 = CONFIG_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path: PathBuf = base_dir.join(format!(
        ".{CONFIG_FILE_NAME}.{}.{seq}.tmp",
        std::process::id()
    ));
    let mut tmp_cleanup: TempFileGuard = TempFileGuard::new(tmp_path.clone());

    let write_res: io::Result<()> = (|| -> io::Result<()> {
        let mut file: File = File::create(&tmp_path)?;
        file.write_all(payload.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if write_res.is_ok() && fs::rename(&tmp_path, &config_path).is_ok() {
        tmp_cleanup.disarm();
        return Ok(());
    }

    fs::write(&config_path, payload.as_bytes())
        .map_err(|err: io::Error| format!("設定ファイルの保存に失敗しました: {err}"))?;
    Ok(())
}

/// Evaluates whether the configured target executable currently exists on disk.
#[must_use]
pub fn evaluate_file_statuses(base_dir: &Path, config: &LauncherConfig) -> FileStatuses {
    let exe_trimmed: &str = config.exe_path.trim();
    let exe_exists: bool =
        !exe_trimmed.is_empty() && resolve_entry_path(base_dir, exe_trimmed).is_file();
    FileStatuses { exe_exists }
}

/// Formats an `io::Error` from `fs::metadata` into a concise Japanese diagnostic reason including
/// the raw OS error code (distinguishing e.g. `os error 5` access/AV blocks from `os error 2/3`).
fn format_metadata_error_reason(err: &io::Error) -> String {
    let summary: &str = match err.kind() {
        ErrorKind::NotFound => "ファイルまたは親フォルダが存在しません",
        ErrorKind::PermissionDenied => {
            "アクセスが拒否されました（セキュリティソフト・サンドボックス・権限設定の可能性）"
        }
        _ => "ファイル情報の取得に失敗しました",
    };
    if let Some(code) = err.raw_os_error() {
        format!("{summary} (os error {code}: {err})")
    } else {
        format!("{summary} ({err})")
    }
}

/// Probes `path` via `fs::metadata` and returns `None` when it is an accessible regular file, or
/// a Japanese diagnostic explanation with exact OS error code when missing/inaccessible.
#[must_use]
pub fn diagnose_missing_exe_file(path: &Path) -> Option<String> {
    match fs::metadata(path) {
        Ok(meta) if meta.is_file() => None,
        Ok(meta) if meta.is_dir() => Some("対象パスはファイルではなくディレクトリです".to_string()),
        Ok(_meta) => Some("対象パスは通常のファイルではありません".to_string()),
        Err(err) => Some(format_metadata_error_reason(&err)),
    }
}

/// Probes a directory path via `fs::metadata` and returns a compact Japanese status token for logs.
fn diagnose_dir_probe(dir: &Path) -> String {
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => "存在".to_string(),
        Ok(_meta) => "ファイル(非フォルダ)".to_string(),
        Err(err) => {
            let label: &str = match err.kind() {
                ErrorKind::NotFound => "不在",
                ErrorKind::PermissionDenied => "アクセス拒否",
                _ => "取得失敗",
            };
            if let Some(code) = err.raw_os_error() {
                format!("{label}(os error {code})")
            } else {
                format!("{label}({:?})", err.kind())
            }
        }
    }
}

/// Formats a two-line Japanese diagnostic report `(warn_line, info_line)` when the configured
/// client executable cannot be accessed, exposing the resolved target path, exact `fs::metadata`
/// OS error code, `current_exe`, initial `cwd`, `base_dir`, and `DreadHunger` subfolder status.
#[must_use]
pub fn format_missing_exe_diagnostics(
    resolution: &BaseDirResolution,
    configured_exe_path: &str,
    had_existing_config: bool,
) -> (String, String) {
    let trimmed: &str = configured_exe_path.trim();
    let (resolved_display, reason): (String, String) = if trimmed.is_empty() {
        (
            "(未設定)".to_string(),
            "設定された実行ファイルパスが空です".to_string(),
        )
    } else {
        let resolved: PathBuf = resolve_entry_path(&resolution.base_dir, trimmed);
        let detail: String = diagnose_missing_exe_file(&resolved)
            .unwrap_or_else(|| "一時的な状態不一致（再確認時は存在）".to_string());
        (resolved.display().to_string(), detail)
    };

    let exe_display: String = resolution.current_exe.as_deref().map_or_else(
        || "(取得不可)".to_string(),
        |p: &Path| p.display().to_string(),
    );
    let cwd_display: String = resolution.initial_cwd.as_deref().map_or_else(
        || "(取得不可)".to_string(),
        |p: &Path| p.display().to_string(),
    );
    let base_display: String = resolution.base_dir.display().to_string();
    let game_dir_status: String =
        diagnose_dir_probe(&resolution.base_dir.join(GAME_CONTENT_ROOT_DIR));
    let existing_label: &str = if had_existing_config {
        "あり"
    } else {
        "なし"
    };

    let warn_line: String = format!(
        "ゲーム実行ファイルが見つかりませんでした。確認先: {resolved_display} / 原因: {reason}"
    );
    let info_line: String = format!(
        "診断パス情報: exe={exe_display} | 起動時cwd={cwd_display} | base_dir={base_display} | {GAME_CONTENT_ROOT_DIR}フォルダ={game_dir_status} | 設定exePath={trimmed} | 既存設定={existing_label}"
    );

    (warn_line, info_line)
}

/// Formats a human-readable Japanese launch mode summary for active built-in DLL
/// and built-in Frida JS counts.
#[must_use]
pub fn describe_launch_mode(builtin_dlls: usize, builtin_scripts: usize) -> String {
    match (builtin_dlls, builtin_scripts) {
        (0, 0) => MODE_PLAIN.to_string(),
        (d, 0) => format!("内蔵DLL ({d}件 / Frida未使用)"),
        (0, s) => format!("内蔵JS ({s}件)"),
        (d, s) => format!("内蔵DLL ({d}件) + 内蔵JS ({s}件)"),
    }
}
