use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::config::{
    load_or_create_config_at, resolve_entry_path, save_config_at, AppConfig, ConfigLoadOutcome,
    LoadedConfig, CONFIG_RELATIVE_PATH,
};
use crate::consts::config::DEFAULT_SHIPPING_EXECUTABLE;
use crate::consts::discovery::{
    MAX_STEAM_LIBRARY_ROOTS, MAX_VDF_FILE_BYTES, STEAM_LIBRARY_VDF_RELATIVE_PATHS,
    STEAM_ROOT_CANDIDATES, STEAM_SERVER_COMMON_SUFFIX,
};
use crate::structs::config::{AutoDetectServerResponse, StartupServerConfigInit};

/// Reads a UTF-8 text file enforcing a strict `max_bytes` upper bound, stripping an optional UTF-8 BOM.
fn read_bounded_utf8_file(path: &Path, max_bytes: u64) -> io::Result<String> {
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
            format!("ファイルサイズが上限 ({max_bytes} B) を超えています"),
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
    let text: String = String::from_utf8(bytes)
        .map_err(|err: std::string::FromUtf8Error| io::Error::new(ErrorKind::InvalidData, err))?;
    if let Some(stripped) = text.strip_prefix('\u{FEFF}') {
        Ok(stripped.to_string())
    } else {
        Ok(text)
    }
}

/// Extracts double-quoted VDF key/value tokens from a single line using UTF-8 char scanning.
fn extract_quoted_vdf_tokens(line: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current: String = String::new();
    let mut in_quotes: bool = false;

    for ch in line.chars() {
        if ch == '"' {
            if in_quotes {
                tokens.push(std::mem::take(&mut current));
                in_quotes = false;
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            current.push(ch);
        }
    }

    tokens
}

/// Parses Steam `libraryfolders.vdf` contents and extracts up to [`MAX_STEAM_LIBRARY_ROOTS`]
/// deduplicated library root paths using UTF-8 char-safe scanning.
#[must_use]
pub fn parse_steam_library_folders_vdf(content: &str) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for line in content.lines() {
        if roots.len() >= MAX_STEAM_LIBRARY_ROOTS {
            break;
        }
        let tokens: Vec<String> = extract_quoted_vdf_tokens(line);
        if let (Some(key), Some(raw_path)) = (tokens.first(), tokens.get(1)) {
            if key.eq_ignore_ascii_case("path") {
                let unescaped: String = raw_path.replace("\\\\", "\\");
                let trimmed: &str = unescaped.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let dedup: String = trimmed.to_ascii_lowercase();
                if seen.insert(dedup) {
                    roots.push(PathBuf::from(trimmed));
                }
            }
        }
    }

    roots
}

/// Safely reads and parses a Steam `libraryfolders.vdf` file from disk within `max_bytes`.
#[must_use]
pub fn read_steam_library_folders_vdf_file(path: &Path, max_bytes: u64) -> Option<Vec<PathBuf>> {
    let content: String = read_bounded_utf8_file(path, max_bytes).ok()?;
    Some(parse_steam_library_folders_vdf(&content))
}

/// Formats `path` relative to `base_dir` (`./...` with forward slashes) when inside `base_dir`,
/// or as a forward-slash path when located outside `base_dir`.
#[must_use]
fn normalize_detected_path(base_dir: &Path, path: &Path) -> String {
    let canonical_base: PathBuf =
        fs::canonicalize(base_dir).unwrap_or_else(|_: io::Error| base_dir.to_path_buf());
    let canonical_path: PathBuf =
        fs::canonicalize(path).unwrap_or_else(|_: io::Error| path.to_path_buf());

    if let Ok(rel) = canonical_path.strip_prefix(&canonical_base) {
        let rel_str: String = rel.to_string_lossy().replace('\\', "/");
        if !rel_str.is_empty() {
            return format!("./{rel_str}");
        }
    }

    if let Ok(rel) = path.strip_prefix(base_dir) {
        let rel_str: String = rel.to_string_lossy().replace('\\', "/");
        if !rel_str.is_empty() {
            return format!("./{rel_str}");
        }
    }

    path.to_string_lossy().replace('\\', "/")
}

/// Attempts to locate `DreadHungerServer-Win64-Shipping.exe` by checking the canonical relative
/// path first, followed by Steam `libraryfolders.vdf` and standard Steam library roots across drives.
#[must_use]
pub fn auto_detect_server_exe(
    base_dir: &Path,
    include_steam_drives: bool,
) -> AutoDetectServerResponse {
    let mut checked: usize = 1;
    let canonical_candidate: PathBuf = resolve_entry_path(base_dir, DEFAULT_SHIPPING_EXECUTABLE);
    if canonical_candidate.is_file() {
        return AutoDetectServerResponse {
            found: Some(DEFAULT_SHIPPING_EXECUTABLE.to_string()),
            checked_count: checked,
        };
    }

    if !include_steam_drives {
        return AutoDetectServerResponse {
            found: None,
            checked_count: checked,
        };
    }

    let mut steam_roots: Vec<PathBuf> = Vec::new();
    let mut seen_roots: HashSet<String> = HashSet::new();

    for drive_byte in b'C'..=b'Z' {
        if steam_roots.len() >= MAX_STEAM_LIBRARY_ROOTS {
            break;
        }
        let drive_letter: char = char::from(drive_byte);
        let drive_root: String = format!("{drive_letter}:\\");
        if !Path::new(&drive_root).exists() {
            continue;
        }

        for vdf_rel in STEAM_LIBRARY_VDF_RELATIVE_PATHS {
            let vdf_path: PathBuf = PathBuf::from(&drive_root).join(vdf_rel);
            if let Some(parsed_roots) =
                read_steam_library_folders_vdf_file(&vdf_path, MAX_VDF_FILE_BYTES)
            {
                for parsed_root in parsed_roots {
                    if steam_roots.len() >= MAX_STEAM_LIBRARY_ROOTS {
                        break;
                    }
                    let key: String = parsed_root.to_string_lossy().to_ascii_lowercase();
                    if seen_roots.insert(key) {
                        steam_roots.push(parsed_root);
                    }
                }
            }
        }

        for root_rel in STEAM_ROOT_CANDIDATES {
            if steam_roots.len() >= MAX_STEAM_LIBRARY_ROOTS {
                break;
            }
            let candidate_root: PathBuf = PathBuf::from(&drive_root).join(root_rel);
            let key: String = candidate_root.to_string_lossy().to_ascii_lowercase();
            if seen_roots.insert(key) {
                steam_roots.push(candidate_root);
            }
        }
    }

    for root in steam_roots {
        checked = checked.saturating_add(1);
        let exe_candidate: PathBuf = root.join(STEAM_SERVER_COMMON_SUFFIX);
        if exe_candidate.is_file() {
            let display: String = normalize_detected_path(base_dir, &exe_candidate);
            return AutoDetectServerResponse {
                found: Some(display),
                checked_count: checked,
            };
        }
    }

    AutoDetectServerResponse {
        found: None,
        checked_count: checked,
    }
}

/// Loads or creates `./launcher_config.json` inside `base_dir` and, whenever the configured
/// `shipping_executable` does not exist on disk (first launch or stale config), automatically runs
/// [`auto_detect_server_exe`] once as a fallback and persists the updated configuration.
#[must_use]
pub fn init_startup_config_in(
    base_dir: &Path,
    include_steam_drives: bool,
) -> StartupServerConfigInit {
    let config_path: PathBuf = base_dir.join(CONFIG_RELATIVE_PATH);
    let had_existing_config: bool = config_path.is_file();

    let mut loaded: LoadedConfig = if had_existing_config {
        load_or_create_config_at(&config_path)
    } else {
        LoadedConfig {
            config: AppConfig::default(),
            outcome: ConfigLoadOutcome::CreatedDefault,
        }
    };

    let mut auto_detected_path: Option<String> = None;
    let configured_exists: bool =
        resolve_entry_path(base_dir, &loaded.config.shipping_executable).is_file();
    if !configured_exists {
        let detected: AutoDetectServerResponse =
            auto_detect_server_exe(base_dir, include_steam_drives);
        if let Some(found_path) = detected.found {
            loaded.config.shipping_executable.clone_from(&found_path);
            auto_detected_path = Some(found_path);
        }
    }

    if !had_existing_config {
        match save_config_at(&config_path, &loaded.config) {
            Ok(saved) => {
                loaded.config = saved;
                loaded.outcome = ConfigLoadOutcome::CreatedDefault;
            }
            Err(_) => {
                loaded.outcome = ConfigLoadOutcome::CreateFailed;
            }
        }
    } else if auto_detected_path.is_some() {
        if let Ok(saved) = save_config_at(&config_path, &loaded.config) {
            loaded.config = saved;
        }
    }

    StartupServerConfigInit {
        loaded,
        auto_detected_path,
        had_existing_config,
    }
}
