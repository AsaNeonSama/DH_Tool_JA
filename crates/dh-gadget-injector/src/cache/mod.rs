mod round_dir;

use std::ffi::OsStr;
use std::fs::{self, File, ReadDir};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rand::rngs::{SysError, SysRng};
use rand::TryRng;

use crate::consts::cache::{
    BUNDLE_JS_FILE_NAME, CACHE_APP_DIR_NAME, FALLBACK_LOCAL_CACHE_DIR, GADGET_CONFIG_FILE_NAME,
    GADGET_DLL_FILE_NAME, MAX_ROUND_DIR_COLLISION_RETRIES, RUN_DIR_PREFIX, TMP_FILE_SUFFIX,
    WRITE_PROBE_PREFIX,
};
pub use crate::consts::cache::{EMBEDDED_GADGET_ZST, FRIDA_GADGET_SHA256, FRIDA_GADGET_VERSION};
use crate::error::{InjectorError, Result};
use crate::structs::cache::TempFileGuard;
pub use crate::structs::cache::{GadgetCache, RoundTempDir};
pub(crate) use round_dir::strip_verbatim_prefix;
use round_dir::{ensure_writable_dir, sha256_bytes_hex, sha256_file_hex};

/// Monotonic counter disambiguating concurrent per-round staging directories within one PID.
static ROUND_SEQ: AtomicU64 = AtomicU64::new(1);

/// Returns the default candidate cache directories in priority order:
/// 1. `%LOCALAPPDATA%\DH_Tool_JA`
/// 2. `%TEMP%\DH_Tool_JA`
/// 3. `./.dh_cache`
#[must_use]
pub fn default_cache_candidates() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::with_capacity(3);
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            candidates.push(PathBuf::from(local_app_data).join(CACHE_APP_DIR_NAME));
        }
    }
    candidates.push(std::env::temp_dir().join(CACHE_APP_DIR_NAME));
    candidates.push(PathBuf::from(FALLBACK_LOCAL_CACHE_DIR));
    candidates
}

/// Returns `true` when `name` starts with `prefix` followed by a PID of a dead external process.
fn parse_dead_owner_pid(name: &str, prefix: &str, my_pid: u32) -> bool {
    let Some(rest): Option<&str> = name.strip_prefix(prefix) else {
        return false;
    };
    let Some(pid_str): Option<&str> = rest.split('_').next() else {
        return false;
    };
    let Ok(owner_pid): std::result::Result<u32, std::num::ParseIntError> = pid_str.parse::<u32>()
    else {
        return false;
    };
    owner_pid != my_pid && !dh_win32::is_process_alive(owner_pid)
}

/// Removes stale `run_<pid>_*` temporary round directories and leftover `.write_probe_<pid>_*.tmp`
/// files left behind by crashed launcher processes whose PID is no longer alive.
pub fn sweep_stale_run_dirs(cache_root: &Path) {
    let Ok(entries): std::io::Result<ReadDir> = fs::read_dir(cache_root) else {
        return;
    };
    let my_pid: u32 = std::process::id();
    for entry in entries.flatten() {
        let path: PathBuf = entry.path();
        let Some(name): Option<&str> = path.file_name().and_then(OsStr::to_str) else {
            continue;
        };
        if path.is_dir() && parse_dead_owner_pid(name, RUN_DIR_PREFIX, my_pid) {
            let _ = fs::remove_dir_all(&path);
        } else if path.is_file()
            && name.ends_with(TMP_FILE_SUFFIX)
            && parse_dead_owner_pid(name, WRITE_PROBE_PREFIX, my_pid)
        {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Sweeps stale `run_*` directories across the default cache locations.
pub fn sweep_default_stale_run_dirs() {
    for candidate in default_cache_candidates() {
        if candidate.is_dir() {
            sweep_stale_run_dirs(&candidate);
        }
    }
}

/// Checks that `path` exists as a file and matches the expected Frida Gadget SHA-256 digest.
fn is_valid_cached_dll(path: &Path) -> bool {
    path.is_file() && sha256_file_hex(path).is_ok_and(|h: String| h == FRIDA_GADGET_SHA256)
}

/// Atomically creates a fresh `run_<pid>_<round>[_<seq>]` directory without colliding with existing dirs.
fn allocate_unique_round_dir(root_dir: &Path, round: u64) -> std::io::Result<PathBuf> {
    let pid: u32 = std::process::id();
    for _ in 0u8..MAX_ROUND_DIR_COLLISION_RETRIES {
        let seq: u64 = ROUND_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir_name: String = if seq == 1 {
            format!("{RUN_DIR_PREFIX}{pid}_{round}")
        } else {
            format!("{RUN_DIR_PREFIX}{pid}_{round}_{seq}")
        };
        let dir: PathBuf = root_dir.join(dir_name);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    }
    Err(std::io::Error::new(
        ErrorKind::AlreadyExists,
        "exhausted retries allocating unique per-round staging directory",
    ))
}

impl GadgetCache {
    /// Opens (or initializes) the Gadget DLL cache, optionally overriding the root directory.
    /// Also sweeps stale `run_*` directories from crashed previous launcher instances.
    pub fn open(override_root: Option<&Path>) -> Result<Self> {
        let root_dir: PathBuf = if let Some(custom) = override_root {
            ensure_writable_dir(custom)?
        } else {
            let mut chosen: Option<PathBuf> = None;
            for candidate in default_cache_candidates() {
                if let Ok(abs) = ensure_writable_dir(&candidate) {
                    chosen = Some(abs);
                    break;
                }
            }
            chosen.ok_or(InjectorError::NoWritableCacheDir)?
        };

        sweep_stale_run_dirs(&root_dir);

        let short_hash: &str = FRIDA_GADGET_SHA256.get(..12).unwrap_or(FRIDA_GADGET_SHA256);
        let dll_name: String = format!("frida_gadget_{FRIDA_GADGET_VERSION}_{short_hash}.dll");
        let cached_dll_path: PathBuf = root_dir.join(dll_name);

        if !is_valid_cached_dll(&cached_dll_path) {
            let dll_bytes: Vec<u8> = zstd::stream::decode_all(EMBEDDED_GADGET_ZST)
                .map_err(|e: std::io::Error| InjectorError::Decompress(e.to_string()))?;
            let actual_hash: String = sha256_bytes_hex(&dll_bytes);
            if actual_hash != FRIDA_GADGET_SHA256 {
                return Err(InjectorError::Decompress(format!(
                    "decompressed DLL SHA-256 mismatch: expected {FRIDA_GADGET_SHA256}, got {actual_hash}"
                )));
            }

            // Random suffix avoids temp-file name collisions across concurrent launcher instances.
            let mut suffix: [u8; 4] = [0u8; 4];
            SysRng
                .try_fill_bytes(&mut suffix)
                .map_err(|e: SysError| InjectorError::Io(std::io::Error::other(e.to_string())))?;
            let tmp_name: String = format!(
                "frida_gadget_{FRIDA_GADGET_VERSION}_{short_hash}.{}.{:02x}{:02x}{:02x}{:02x}{TMP_FILE_SUFFIX}",
                std::process::id(),
                suffix[0],
                suffix[1],
                suffix[2],
                suffix[3]
            );
            let mut tmp_guard: TempFileGuard = TempFileGuard::new(root_dir.join(tmp_name));

            {
                let mut f: File = File::create(tmp_guard.path())?;
                f.write_all(&dll_bytes)?;
                f.sync_all()?;
            }

            match fs::rename(tmp_guard.path(), &cached_dll_path) {
                Ok(()) => tmp_guard.disarm(),
                Err(rename_err) => {
                    // Another instance may have raced and placed the identical verified DLL.
                    if !is_valid_cached_dll(&cached_dll_path) {
                        // Best-effort remove corrupt file and retry rename once.
                        let _ = fs::remove_file(&cached_dll_path);
                        match fs::rename(tmp_guard.path(), &cached_dll_path) {
                            Ok(()) => tmp_guard.disarm(),
                            Err(_) => {
                                if !is_valid_cached_dll(&cached_dll_path) {
                                    return Err(InjectorError::Io(rename_err));
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(Self {
            root_dir,
            cached_dll_path,
        })
    }

    /// Returns the absolute root directory storing the cached Frida Gadget DLL and round dirs.
    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// Returns the absolute path to the SHA-256 verified cached Frida Gadget DLL.
    #[must_use]
    pub fn cached_dll_path(&self) -> &Path {
        &self.cached_dll_path
    }

    /// Creates an isolated per-round temp directory `run_<pid>_<round>/` containing:
    /// - `gadget.dll` (NTFS hard-linked to the cached DLL, falling back to file copy)
    /// - `gadget.config` (`runtime: "qjs"`, `type: "script"`, `path: "bundle.js"`, `on_load: "resume"`)
    /// - `bundle.js` (UTF-8 aggregated script)
    pub fn prepare_round_dir(&self, round: u64, bundle_js: &str) -> Result<RoundTempDir> {
        let dir: PathBuf = allocate_unique_round_dir(&self.root_dir, round)?;

        let gadget_dll_path: PathBuf = dir.join(GADGET_DLL_FILE_NAME);
        let config_path: PathBuf = dir.join(GADGET_CONFIG_FILE_NAME);
        let bundle_js_path: PathBuf = dir.join(BUNDLE_JS_FILE_NAME);

        // Wrap immediately so any error below cleans up the partially populated directory on Drop.
        let round_dir: RoundTempDir = RoundTempDir {
            dir,
            gadget_dll_path,
            config_path,
            bundle_js_path,
            cleaned: false,
        };

        if fs::hard_link(&self.cached_dll_path, &round_dir.gadget_dll_path).is_err() {
            let _: u64 = fs::copy(&self.cached_dll_path, &round_dir.gadget_dll_path)?;
        }

        let config_json: serde_json::Value = serde_json::json!({
            "runtime": "qjs",
            "interaction": {
                "type": "script",
                "path": BUNDLE_JS_FILE_NAME,
                "on_load": "resume"
            }
        });
        fs::write(
            &round_dir.config_path,
            serde_json::to_string_pretty(&config_json)?,
        )?;
        fs::write(&round_dir.bundle_js_path, bundle_js.as_bytes())?;

        Ok(round_dir)
    }
}
