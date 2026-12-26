use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::config::{
    evaluate_file_statuses, load_or_create_config_in, normalize_display_path,
    read_bounded_utf8_file, resolve_entry_path, save_config_in,
};
use crate::consts::config::CONFIG_FILE_NAME;
use crate::consts::discovery::{
    MAX_STEAM_LIBRARY_ROOTS, MAX_VDF_FILE_BYTES, RELATIVE_EXE_CANDIDATES, STEAM_COMMON_SUFFIX,
    STEAM_LIBRARY_VDF_RELATIVE_PATHS, STEAM_ROOT_CANDIDATES,
};
use crate::structs::config::{LauncherConfig, StartupConfigInit};
use crate::structs::discovery::AutoDetectResponse;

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

/// Safely reads and parses a Steam `libraryfolders.vdf` file from disk while enforcing a strict
/// `max_bytes` upper bound before loading into memory. Returns `None` if the file is missing,
/// exceeds `max_bytes`, or is not valid UTF-8.
#[must_use]
pub fn read_steam_library_folders_vdf_file(path: &Path, max_bytes: u64) -> Option<Vec<PathBuf>> {
    let content: String = read_bounded_utf8_file(path, max_bytes).ok()?;
    Some(parse_steam_library_folders_vdf(&content))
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

/// Attempts to locate `DreadHunger-Win64-Shipping.exe` by checking relative paths first,
/// followed by standard Steam library paths and parsed `libraryfolders.vdf` entries across drives.
#[must_use]
pub fn auto_detect_client_exe(base_dir: &Path, include_steam_drives: bool) -> AutoDetectResponse {
    let mut checked: usize = 0;

    for rel in RELATIVE_EXE_CANDIDATES {
        checked = checked.saturating_add(1);
        let candidate: PathBuf = resolve_entry_path(base_dir, rel);
        if candidate.is_file() {
            return AutoDetectResponse {
                found: Some((*rel).to_string()),
                checked_count: checked,
            };
        }
    }

    if !include_steam_drives {
        return AutoDetectResponse {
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
        let exe_candidate: PathBuf = root.join(STEAM_COMMON_SUFFIX);
        if exe_candidate.is_file() {
            let display: String = normalize_display_path(base_dir, &exe_candidate);
            return AutoDetectResponse {
                found: Some(display),
                checked_count: checked,
            };
        }
    }

    AutoDetectResponse {
        found: None,
        checked_count: checked,
    }
}

/// Loads or creates `./launcher_config.json` inside `base_dir` and, whenever the configured
/// executable path does not exist on disk (e.g. first launch from a subfolder or stale path),
/// automatically runs [`auto_detect_client_exe`] once as a fallback and persists the result.
#[must_use]
pub fn init_startup_config_in(base_dir: &Path, include_steam_drives: bool) -> StartupConfigInit {
    let config_path: PathBuf = base_dir.join(CONFIG_FILE_NAME);
    let had_existing_config: bool = config_path.is_file();

    let mut config: LauncherConfig = if had_existing_config {
        load_or_create_config_in(base_dir).unwrap_or_else(|_: String| LauncherConfig::default())
    } else {
        LauncherConfig::default()
    };

    let mut auto_detected_path: Option<String> = None;
    if !evaluate_file_statuses(base_dir, &config).exe_exists {
        let detected: AutoDetectResponse = auto_detect_client_exe(base_dir, include_steam_drives);
        if let Some(found_path) = detected.found {
            config.exe_path.clone_from(&found_path);
            auto_detected_path = Some(found_path);
        }
    }

    if !had_existing_config || auto_detected_path.is_some() {
        let _: Result<(), String> = save_config_in(base_dir, &config);
    }

    StartupConfigInit {
        config,
        auto_detected_path,
        had_existing_config,
    }
}
