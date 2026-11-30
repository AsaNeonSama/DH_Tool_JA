use std::path::{Component, Path, PathBuf};

use crate::config::resolve_entry_path;
use crate::consts::pak_mods::{
    MANAGED_PAK_MODS_DIR_NAME, MAX_GAME_ROOT_ANCESTOR_DEPTH, PAKS_RELATIVE_SUBPATH,
    PAK_FILE_EXTENSION, SIG_FILE_EXTENSION,
};
use crate::structs::pak_mods::ResolvedPakPaths;

/// Joins `PAKS_RELATIVE_SUBPATH` (`DreadHunger/Content/Paks`) onto `root`.
fn paks_dir_under(root: &Path) -> PathBuf {
    let mut dir: PathBuf = root.to_path_buf();
    for segment in PAKS_RELATIVE_SUBPATH {
        dir.push(segment);
    }
    dir
}

/// Resolves `<GameRoot>`, `DreadHunger\Content\Paks`, and the isolated `~dh_tool_mods`
/// directory from the configured client executable path.
///
/// Supports both `<GameRoot>\DreadHunger\Binaries\Win64\DreadHunger-Win64-Shipping.exe`
/// and `<GameRoot>\DreadHunger.exe`.
pub fn resolve_pak_paths(
    base_dir: &Path,
    configured_exe_path: &str,
) -> Result<ResolvedPakPaths, String> {
    let trimmed: &str = configured_exe_path.trim();
    if trimmed.is_empty() {
        return Err("実行ファイルパスが未設定です。".to_string());
    }

    let exe_path: PathBuf = resolve_entry_path(base_dir, trimmed);
    if !exe_path.is_file() {
        return Err(format!(
            "実行ファイルが見つかりません: {}",
            exe_path.display()
        ));
    }

    let Some(exe_dir): Option<&Path> = exe_path.parent() else {
        return Err("実行ファイルの親ディレクトリを解決できませんでした。".to_string());
    };

    for ancestor in exe_dir.ancestors().take(MAX_GAME_ROOT_ANCESTOR_DEPTH) {
        let paks_dir: PathBuf = paks_dir_under(ancestor);
        if paks_dir.is_dir() {
            let managed_dir: PathBuf = paks_dir.join(MANAGED_PAK_MODS_DIR_NAME);
            return Ok(ResolvedPakPaths {
                game_root: ancestor.to_path_buf(),
                paks_dir,
                managed_dir,
            });
        }
    }

    Err(format!(
        "DreadHunger\\Content\\Paks ディレクトリが見つかりません (対象: {})",
        exe_path.display()
    ))
}

/// Validates that `name` is a single safe filename component with no path separators or traversal.
pub fn validate_single_filename(name: &str) -> Result<&str, String> {
    let trimmed: &str = name.trim();
    if trimmed.is_empty() {
        return Err("ファイル名が空です。".to_string());
    }
    if trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('\0')
    {
        return Err(format!("不正なパス文字を含むファイル名です: {trimmed}"));
    }

    let mut components: std::path::Components<'_> = Path::new(trimmed).components();
    let first: Option<Component<'_>> = components.next();
    let second: Option<Component<'_>> = components.next();
    match (first, second) {
        (Some(Component::Normal(_)), None) => Ok(trimmed),
        _ => Err(format!("不正なファイル名です: {trimmed}")),
    }
}

/// Validates that `pak_filename` is a safe single-component `.pak` filename.
pub fn validate_safe_pak_filename(pak_filename: &str) -> Result<&str, String> {
    let valid: &str = validate_single_filename(pak_filename)?;
    let path: &Path = Path::new(valid);
    let has_pak_ext: bool = path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext: &str| ext.eq_ignore_ascii_case(PAK_FILE_EXTENSION));
    let has_stem: bool = path
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|stem: &str| !stem.is_empty() && stem != "." && stem != "..");
    if !has_pak_ext || !has_stem {
        return Err(format!("有効な .pak ファイル名ではありません: {valid}"));
    }
    Ok(valid)
}

/// Derives the paired `<stem>.sig` filename for a validated `.pak` filename.
pub fn sig_filename_for_pak(pak_filename: &str) -> Result<String, String> {
    let valid: &str = validate_safe_pak_filename(pak_filename)?;
    let Some(stem): Option<&str> = Path::new(valid)
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
    else {
        return Err(format!(
            "PAK ファイル名からベース名を取得できません: {valid}"
        ));
    };
    Ok(format!("{stem}.{SIG_FILE_EXTENSION}"))
}

/// Resolves a file path strictly inside `managed_dir` (`~dh_tool_mods`), rejecting any traversal.
pub fn managed_file_path(managed_dir: &Path, filename: &str) -> Result<PathBuf, String> {
    let valid: &str = validate_single_filename(filename)?;
    Ok(managed_dir.join(valid))
}
