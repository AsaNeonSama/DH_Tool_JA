use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha512};

use crate::consts::pak_mods::{
    EMBEDDED_OFFICIAL_BASE_SIG_BYTES, OFFICIAL_BASE_SIG_SHA512, OFFICIAL_SIG_IS_COMPRESSED,
    OFFICIAL_SIG_RAW_LEN, PAK_STREAM_BUFFER_SIZE, PART_FILE_SUFFIX, SHA512_HEX_LEN,
};
use crate::pak_mods::paths::{managed_file_path, sig_filename_for_pak, validate_safe_pak_filename};
use crate::structs::pak_companions::PreLaunchPakVerifyOutcome;
use crate::structs::pak_mods::{
    PakModManifestEntry, PakModStatusItem, PakModStatusKind, PakModsOverview, ResolvedPakPaths,
};
use crate::structs::state::TempFileGuard;

/// Formats a raw 64-byte SHA-512 digest as a 128-character lowercase hexadecimal string.
#[must_use]
pub fn digest_to_hex(digest: [u8; 64]) -> String {
    let mut out: String = String::with_capacity(SHA512_HEX_LEN);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Computes the lowercase SHA-512 hexadecimal digest of an in-memory byte slice.
#[must_use]
pub fn sha512_bytes_hex(bytes: &[u8]) -> String {
    let mut hasher: Sha512 = Sha512::new();
    hasher.update(bytes);
    let digest: [u8; 64] = hasher.finalize().into();
    digest_to_hex(digest)
}

/// Streams a file in 64 KiB chunks and returns its lowercase SHA-512 hexadecimal digest.
pub fn sha512_file_hex(path: &Path) -> io::Result<String> {
    let mut file: File = File::open(path)?;
    let mut hasher: Sha512 = Sha512::new();
    let mut buf: Vec<u8> = vec![0u8; PAK_STREAM_BUFFER_SIZE];
    loop {
        let n: usize = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if let Some(chunk) = buf.get(..n) {
            hasher.update(chunk);
        }
    }
    let digest: [u8; 64] = hasher.finalize().into();
    Ok(digest_to_hex(digest))
}

/// Returns `true` when `value` is a valid 128-character hexadecimal SHA-512 string.
#[must_use]
pub fn is_valid_sha512_hex(value: &str) -> bool {
    let trimmed: &str = value.trim();
    trimmed.len() == SHA512_HEX_LEN && trimmed.bytes().all(|b: u8| b.is_ascii_hexdigit())
}

/// Loads (decompressing if compressed) and SHA-512 verifies the official UE4 `.sig` bytes
/// embedded directly inside `DH_TOOL_JA_ClientLauncher.exe`.
pub fn load_embedded_official_sig_bytes() -> Result<Vec<u8>, String> {
    let raw_bytes: Vec<u8> = if OFFICIAL_SIG_IS_COMPRESSED {
        zstd::stream::decode_all(EMBEDDED_OFFICIAL_BASE_SIG_BYTES)
            .map_err(|err: io::Error| format!("内蔵公式署名データの展開に失敗しました: {err}"))?
    } else {
        EMBEDDED_OFFICIAL_BASE_SIG_BYTES.to_vec()
    };

    if raw_bytes.len() != OFFICIAL_SIG_RAW_LEN {
        return Err(format!(
            "内蔵公式署名データのサイズ検証に失敗しました: 期待 {OFFICIAL_SIG_RAW_LEN} B / 実際 {} B",
            raw_bytes.len()
        ));
    }

    let actual_sha: String = sha512_bytes_hex(&raw_bytes);
    if !actual_sha.eq_ignore_ascii_case(OFFICIAL_BASE_SIG_SHA512) {
        return Err("内蔵公式署名データの SHA-512 検証に失敗しました。".to_string());
    }
    Ok(raw_bytes)
}

/// Verifies that the compile-time embedded official `.sig` payload matches [`OFFICIAL_BASE_SIG_SHA512`].
pub fn verify_embedded_official_sig() -> Result<(), String> {
    let _verified: Vec<u8> = load_embedded_official_sig_bytes()?;
    Ok(())
}

/// Writes the embedded verified official `.sig` bytes atomically into
/// `~dh_tool_mods\<sig_filename>` (via `<sig_filename>.part` -> rename) and verifies the
/// destination file against [`OFFICIAL_BASE_SIG_SHA512`].
pub fn install_verified_sig_for_pak(
    paths: &ResolvedPakPaths,
    sig_filename: &str,
) -> Result<PathBuf, String> {
    let raw_bytes: Vec<u8> = load_embedded_official_sig_bytes()?;

    fs::create_dir_all(&paths.managed_dir).map_err(|err: io::Error| {
        format!(
            "MOD管理ディレクトリ ({}) の作成に失敗しました: {err}",
            paths.managed_dir.display()
        )
    })?;

    let target_sig: PathBuf = managed_file_path(&paths.managed_dir, sig_filename)?;
    let part_name: String = format!("{sig_filename}{PART_FILE_SUFFIX}");
    let part_path: PathBuf = managed_file_path(&paths.managed_dir, &part_name)?;
    let _ = fs::remove_file(&part_path);
    let mut part_guard: TempFileGuard = TempFileGuard::new(part_path.clone());

    let write_res: io::Result<()> = (|| -> io::Result<()> {
        let mut file: File = File::create(&part_path)?;
        file.write_all(&raw_bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        return Err(format!(
            "署名ファイル ({sig_filename}) の書込に失敗しました: {err}"
        ));
    }

    let _ = fs::remove_file(&target_sig);
    fs::rename(&part_path, &target_sig).map_err(|err: io::Error| {
        format!("署名ファイル ({sig_filename}) の配置に失敗しました: {err}")
    })?;
    part_guard.disarm();

    let installed_sha: String = sha512_file_hex(&target_sig).map_err(|err: io::Error| {
        format!("配置後の署名ファイル ({sig_filename}) の検証に失敗しました: {err}")
    })?;
    if !installed_sha.eq_ignore_ascii_case(OFFICIAL_BASE_SIG_SHA512) {
        let _ = fs::remove_file(&target_sig);
        return Err(format!(
            "配置後の署名ファイル ({sig_filename}) の SHA-512 検証に失敗しました。"
        ));
    }

    Ok(target_sig)
}

/// Verifies a single catalogued PAK MOD entry against `paths` (`~dh_tool_mods`).
#[must_use]
pub fn verify_manifest_entry(
    entry: &PakModManifestEntry,
    paths: Option<&ResolvedPakPaths>,
) -> PakModStatusItem {
    let download_configured: bool = !entry.google_drive_url.trim().is_empty();
    let expected_sha512: String = entry.sha512.trim().to_ascii_lowercase();
    let sig_filename: String = sig_filename_for_pak(&entry.pak_filename)
        .unwrap_or_else(|_: String| format!("{}.sig", entry.id));

    let Some(resolved) = paths else {
        return PakModStatusItem {
            id: entry.id.clone(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            pak_filename: entry.pak_filename.clone(),
            sig_filename,
            expected_sha512,
            actual_sha512: None,
            installed_bytes: None,
            status: PakModStatusKind::GamePathInvalid,
            status_detail: "ゲーム実行ファイルまたは Content\\Paks フォルダが見つかりません。"
                .to_string(),
            download_configured,
            installed: false,
            needs_attention: false,
        };
    };

    let Ok(valid_pak_name) = validate_safe_pak_filename(&entry.pak_filename) else {
        return PakModStatusItem {
            id: entry.id.clone(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            pak_filename: entry.pak_filename.clone(),
            sig_filename,
            expected_sha512,
            actual_sha512: None,
            installed_bytes: None,
            status: PakModStatusKind::HashMismatch,
            status_detail: "マニフェスト内の PAK ファイル名が不正です。".to_string(),
            download_configured,
            installed: false,
            needs_attention: true,
        };
    };

    let Ok(pak_path) = managed_file_path(&resolved.managed_dir, valid_pak_name) else {
        return PakModStatusItem {
            id: entry.id.clone(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            pak_filename: entry.pak_filename.clone(),
            sig_filename,
            expected_sha512,
            actual_sha512: None,
            installed_bytes: None,
            status: PakModStatusKind::GamePathInvalid,
            status_detail: "PAK 管理パスの解決に失敗しました。".to_string(),
            download_configured,
            installed: false,
            needs_attention: false,
        };
    };

    if !pak_path.is_file() {
        let (status, detail): (PakModStatusKind, String) = if download_configured {
            (
                PakModStatusKind::NotInstalled,
                "未導入です。「ダウンロード」から ~dh_tool_mods へ導入できます。".to_string(),
            )
        } else {
            (
                PakModStatusKind::UrlUnconfigured,
                "Google Drive 配布リンクが未設定です。".to_string(),
            )
        };
        return PakModStatusItem {
            id: entry.id.clone(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            pak_filename: entry.pak_filename.clone(),
            sig_filename,
            expected_sha512,
            actual_sha512: None,
            installed_bytes: None,
            status,
            status_detail: detail,
            download_configured,
            installed: false,
            needs_attention: false,
        };
    }

    let installed_bytes: Option<u64> = fs::metadata(&pak_path).ok().map(|m: fs::Metadata| m.len());
    let actual_pak_sha: Option<String> = sha512_file_hex(&pak_path).ok();
    let pak_matches: bool = actual_pak_sha.as_deref().is_some_and(|actual: &str| {
        is_valid_sha512_hex(&expected_sha512) && actual.eq_ignore_ascii_case(&expected_sha512)
    });

    if !pak_matches {
        return PakModStatusItem {
            id: entry.id.clone(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            pak_filename: entry.pak_filename.clone(),
            sig_filename,
            expected_sha512,
            actual_sha512: actual_pak_sha,
            installed_bytes,
            status: PakModStatusKind::HashMismatch,
            status_detail:
                "SHA-512 が一致しません（破損または旧バージョン）。更新または削除してください。"
                    .to_string(),
            download_configured,
            installed: true,
            needs_attention: true,
        };
    }

    let sig_valid: bool = managed_file_path(&resolved.managed_dir, &sig_filename)
        .ok()
        .filter(|p: &PathBuf| p.is_file())
        .and_then(|p: PathBuf| sha512_file_hex(&p).ok())
        .is_some_and(|actual: String| actual.eq_ignore_ascii_case(OFFICIAL_BASE_SIG_SHA512));

    if !sig_valid {
        return PakModStatusItem {
            id: entry.id.clone(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            pak_filename: entry.pak_filename.clone(),
            sig_filename,
            expected_sha512,
            actual_sha512: actual_pak_sha,
            installed_bytes,
            status: PakModStatusKind::SigMismatch,
            status_detail:
                "PAK 本体は正常ですが .sig 署名が未配置または不一致です。「署名修復」で復旧できます。"
                    .to_string(),
            download_configured,
            installed: true,
            needs_attention: true,
        };
    }

    PakModStatusItem {
        id: entry.id.clone(),
        name: entry.name.clone(),
        description: entry.description.clone(),
        pak_filename: entry.pak_filename.clone(),
        sig_filename,
        expected_sha512,
        actual_sha512: actual_pak_sha,
        installed_bytes,
        status: PakModStatusKind::Verified,
        status_detail: "SHA-512・公式署名ともに検証済みです。".to_string(),
        download_configured,
        installed: true,
        needs_attention: false,
    }
}

/// Evaluates verification status across all catalogued PAK MOD entries.
#[must_use]
pub fn verify_manifest_entries(
    entries: &[PakModManifestEntry],
    paths: Option<&ResolvedPakPaths>,
) -> PakModsOverview {
    let game_root_valid: bool = paths.is_some();
    let base_sig_valid: bool = verify_embedded_official_sig().is_ok();
    let managed_dir: Option<String> =
        paths.map(|p: &ResolvedPakPaths| p.managed_dir.display().to_string());

    let mods: Vec<PakModStatusItem> = entries
        .iter()
        .map(|entry: &PakModManifestEntry| verify_manifest_entry(entry, paths))
        .collect();
    let attention_count: usize = mods
        .iter()
        .filter(|item: &&PakModStatusItem| item.needs_attention)
        .count();

    PakModsOverview {
        game_root_valid,
        base_sig_valid,
        managed_dir,
        attention_count,
        mods,
    }
}

/// Pre-launch integrity gate for managed PAK MODs inside `~dh_tool_mods`, returning both
/// automatic `.sig` repair notices and the ordered list of verified installed PAK MOD IDs
/// used to activate any registered silent PAK companion DLLs.
///
/// - Never blocks launch when no managed PAKs are installed (vanilla play).
/// - Automatically repairs missing/mismatched `.sig` files directly from the verified embedded
///   official `.sig` payload when the installed `.pak` passes SHA-512 verification.
/// - Blocks launch with an actionable Japanese error if any installed managed `.pak` has a
///   SHA-512 mismatch (outdated or corrupted).
pub fn pre_launch_verify_entries_detailed(
    entries: &[PakModManifestEntry],
    paths: Option<&ResolvedPakPaths>,
) -> Result<PreLaunchPakVerifyOutcome, String> {
    let Some(resolved) = paths else {
        return Ok(PreLaunchPakVerifyOutcome::default());
    };
    if !resolved.managed_dir.is_dir() {
        return Ok(PreLaunchPakVerifyOutcome::default());
    }

    let mut outcome: PreLaunchPakVerifyOutcome = PreLaunchPakVerifyOutcome::default();
    for entry in entries {
        let valid_pak_name: &str = validate_safe_pak_filename(&entry.pak_filename)?;
        let pak_path: PathBuf = managed_file_path(&resolved.managed_dir, valid_pak_name)?;
        if !pak_path.is_file() {
            continue;
        }

        let expected_sha: &str = entry.sha512.trim();
        let actual_sha: String = sha512_file_hex(&pak_path).map_err(|err: io::Error| {
            format!(
                "PAK MOD「{}」({}) の検証読込に失敗しました: {err}",
                entry.name, entry.pak_filename
            )
        })?;
        if !is_valid_sha512_hex(expected_sha) || !actual_sha.eq_ignore_ascii_case(expected_sha) {
            return Err(format!(
                "PAK MOD「{}」({}) の SHA-512 が一致しません（破損または旧バージョン）。「MOD管理」タブから更新または削除してから起動してください。",
                entry.name, entry.pak_filename
            ));
        }

        let sig_filename: String = sig_filename_for_pak(valid_pak_name)?;
        let sig_path: PathBuf = managed_file_path(&resolved.managed_dir, &sig_filename)?;
        let sig_ok: bool = sig_path.is_file()
            && sha512_file_hex(&sig_path)
                .is_ok_and(|sha: String| sha.eq_ignore_ascii_case(OFFICIAL_BASE_SIG_SHA512));

        if !sig_ok {
            let _repaired_path: PathBuf = install_verified_sig_for_pak(resolved, &sig_filename)
                .map_err(|err: String| {
                    format!(
                        "PAK MOD「{}」の署名ファイル ({sig_filename}) 自動修復に失敗しました: {err}。「MOD管理」タブを確認してください。",
                        entry.name
                    )
                })?;
            outcome.repair_notices.push(format!(
                "PAK MOD「{}」の署名ファイル ({sig_filename}) を公式署名から自動修復しました。",
                entry.name
            ));
        }

        outcome.verified_mod_ids.push(entry.id.clone());
    }

    Ok(outcome)
}

/// Pre-launch integrity gate returning only `.sig` auto-repair notices.
pub fn pre_launch_verify_entries(
    entries: &[PakModManifestEntry],
    paths: Option<&ResolvedPakPaths>,
) -> Result<Vec<String>, String> {
    let outcome: PreLaunchPakVerifyOutcome = pre_launch_verify_entries_detailed(entries, paths)?;
    Ok(outcome.repair_notices)
}
