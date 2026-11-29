use std::borrow::Cow;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::builtin_dlls::{builtin_cache_candidates, short_sha256_prefix};
use crate::consts::pak_companions::PAK_COMPANION_REGISTRY;
use crate::pak_mods::verify::{sha512_bytes_hex, sha512_file_hex};
use crate::structs::pak_companions::{ExtractedPakCompanionDll, PakCompanionDllSpec};
use crate::structs::state::TempFileGuard;

/// Monotonic counter preventing temporary file collisions during companion DLL extraction.
static COMPANION_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Returns the static generic registry of all PAK-linked silent companion DLLs.
#[must_use]
pub const fn pak_companion_registry() -> &'static [PakCompanionDllSpec] {
    PAK_COMPANION_REGISTRY
}

/// Resolves all registered companion DLLs whose `pak_mod_id` appears in `verified_mod_ids`,
/// preserving canonical registry order without duplicates.
#[must_use]
pub fn resolve_active_pak_companions(
    verified_mod_ids: &[String],
) -> Vec<&'static PakCompanionDllSpec> {
    if verified_mod_ids.is_empty() {
        return Vec::new();
    }
    let mut matched: Vec<&'static PakCompanionDllSpec> = Vec::new();
    for spec in PAK_COMPANION_REGISTRY {
        let is_present: bool = verified_mod_ids
            .iter()
            .any(|mod_id: &String| mod_id == spec.pak_mod_id);
        if is_present {
            matched.push(spec);
        }
    }
    matched
}

/// Strips any Windows verbatim `\\?\` prefix so extracted paths remain compatible with `LoadLibraryW`.
fn strip_extended_prefix(path: &Path) -> PathBuf {
    let lossy: Cow<'_, str> = path.to_string_lossy();
    if let Some(stripped) = lossy.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// Verifies that `dir` exists and is writable via a short-lived probe file.
fn ensure_writable_dir(dir: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let abs: PathBuf = if dir.is_absolute() {
        strip_extended_prefix(dir)
    } else {
        strip_extended_prefix(&std::env::current_dir()?.join(dir))
    };
    let seq: u64 = COMPANION_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let probe: PathBuf = abs.join(format!(".companion_probe_{}_{seq}.tmp", std::process::id()));
    let _probe_guard: TempFileGuard = TempFileGuard::new(probe.clone());
    let file: File = File::create(&probe)?;
    drop(file);
    Ok(abs)
}

/// Returns `true` when `path` is a regular file matching both `expected_len` and `expected_sha512`.
fn is_valid_cached_file(path: &Path, expected_len: usize, expected_sha512: &str) -> bool {
    let Ok(meta): std::io::Result<fs::Metadata> = fs::metadata(path) else {
        return false;
    };
    let Ok(expected_u64): Result<u64, std::num::TryFromIntError> = u64::try_from(expected_len)
    else {
        return false;
    };
    if !meta.is_file() || meta.len() != expected_u64 {
        return false;
    }
    sha512_file_hex(path).is_ok_and(|actual: String| actual.eq_ignore_ascii_case(expected_sha512))
}

/// Extracts (or verifies a cached copy of) a single PAK companion DLL into `cache_root`
/// using strict SHA-512 integrity validation.
pub fn extract_pak_companion_dll_to(
    cache_root: &Path,
    spec: &'static PakCompanionDllSpec,
) -> Result<ExtractedPakCompanionDll, String> {
    let short_hash: &str = short_sha256_prefix(spec.expected_sha512);
    let slot_dir: PathBuf = cache_root.join(format!("{}{short_hash}", spec.subdir_prefix));
    fs::create_dir_all(&slot_dir).map_err(|err: std::io::Error| {
        format!(
            "PAK補助DLLキャッシュディレクトリ作成に失敗しました ({}): {err}",
            slot_dir.display()
        )
    })?;

    let target_path: PathBuf = strip_extended_prefix(&slot_dir.join(spec.file_name));
    if is_valid_cached_file(&target_path, spec.raw_len, spec.expected_sha512) {
        return Ok(ExtractedPakCompanionDll {
            id: spec.id,
            pak_mod_id: spec.pak_mod_id,
            label: spec.label,
            file_name: spec.file_name,
            path: target_path,
            sha512: spec.expected_sha512,
            cache_hit: true,
        });
    }

    let raw_bytes: Vec<u8> =
        zstd::stream::decode_all(spec.compressed_bytes).map_err(|err: std::io::Error| {
            format!("PAK補助DLL ({}) の展開に失敗しました: {err}", spec.label)
        })?;
    if raw_bytes.len() != spec.raw_len {
        return Err(format!(
            "PAK補助DLL ({}) のサイズ検証に失敗しました: 期待 {} B / 実際 {} B",
            spec.label,
            spec.raw_len,
            raw_bytes.len()
        ));
    }
    if raw_bytes.get(..2) != Some(b"MZ") {
        return Err(format!(
            "PAK補助DLL ({}) のPEヘッダ検証に失敗しました",
            spec.label
        ));
    }
    let actual_sha512: String = sha512_bytes_hex(&raw_bytes);
    if !actual_sha512.eq_ignore_ascii_case(spec.expected_sha512) {
        return Err(format!(
            "PAK補助DLL ({}) のSHA-512検証に失敗しました: 期待 {} / 実際 {actual_sha512}",
            spec.label, spec.expected_sha512
        ));
    }

    let seq: u64 = COMPANION_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path: PathBuf = slot_dir.join(format!(
        "{}.{}.{seq}.tmp",
        spec.file_name,
        std::process::id()
    ));
    let mut tmp_guard: TempFileGuard = TempFileGuard::new(tmp_path.clone());

    let write_res: std::io::Result<()> = (|| -> std::io::Result<()> {
        let mut file: File = File::create(&tmp_path)?;
        file.write_all(&raw_bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        return Err(format!(
            "PAK補助DLL ({}) の書込に失敗しました: {err}",
            spec.label
        ));
    }

    let _ = fs::remove_file(&target_path);
    match fs::rename(&tmp_path, &target_path) {
        Ok(()) => {
            tmp_guard.disarm();
        }
        Err(rename_err) => {
            if !is_valid_cached_file(&target_path, spec.raw_len, spec.expected_sha512) {
                return Err(format!(
                    "PAK補助DLL ({}) の配置に失敗しました: {rename_err}",
                    spec.label
                ));
            }
        }
    }

    if !is_valid_cached_file(&target_path, spec.raw_len, spec.expected_sha512) {
        return Err(format!(
            "PAK補助DLL ({}) の配置後SHA-512検証に失敗しました",
            spec.label
        ));
    }

    Ok(ExtractedPakCompanionDll {
        id: spec.id,
        pak_mod_id: spec.pak_mod_id,
        label: spec.label,
        file_name: spec.file_name,
        path: target_path,
        sha512: spec.expected_sha512,
        cache_hit: false,
    })
}

/// Extracts all companion DLLs matching `verified_mod_ids` into `cache_root`.
pub fn extract_active_pak_companions_in(
    cache_root: &Path,
    verified_mod_ids: &[String],
) -> Result<Vec<ExtractedPakCompanionDll>, String> {
    let specs: Vec<&'static PakCompanionDllSpec> = resolve_active_pak_companions(verified_mod_ids);
    if specs.is_empty() {
        return Ok(Vec::new());
    }
    let abs_root: PathBuf = ensure_writable_dir(cache_root).map_err(|err: std::io::Error| {
        format!(
            "PAK補助DLLキャッシュ先 ({}) に書き込めません: {err}",
            cache_root.display()
        )
    })?;
    let mut extracted: Vec<ExtractedPakCompanionDll> = Vec::with_capacity(specs.len());
    for spec in specs {
        extracted.push(extract_pak_companion_dll_to(&abs_root, spec)?);
    }
    Ok(extracted)
}

/// Extracts all companion DLLs matching `verified_mod_ids` using the launcher priority cache dirs.
pub fn extract_active_pak_companions(
    base_dir: &Path,
    verified_mod_ids: &[String],
) -> Result<Vec<ExtractedPakCompanionDll>, String> {
    let specs: Vec<&'static PakCompanionDllSpec> = resolve_active_pak_companions(verified_mod_ids);
    if specs.is_empty() {
        return Ok(Vec::new());
    }

    let mut chosen_root: Option<PathBuf> = None;
    for candidate in builtin_cache_candidates(base_dir) {
        if let Ok(abs) = ensure_writable_dir(&candidate) {
            chosen_root = Some(abs);
            break;
        }
    }
    let Some(root) = chosen_root else {
        return Err(
            "PAK補助DLLを展開できる書込可能なキャッシュディレクトリが見つかりませんでした。"
                .to_string(),
        );
    };

    let mut extracted: Vec<ExtractedPakCompanionDll> = Vec::with_capacity(specs.len());
    for spec in specs {
        extracted.push(extract_pak_companion_dll_to(&root, spec)?);
    }
    Ok(extracted)
}
