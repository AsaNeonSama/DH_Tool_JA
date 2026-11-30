pub mod companions;
pub mod paths;
pub mod r2;
pub mod verify;
pub mod winhttp;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, MutexGuard};

use crate::consts::pak_mods::{EMBEDDED_PAK_MANIFEST_JSON, PART_FILE_SUFFIX, R2_DEFAULT_BASE_URL};
use crate::launcher::lock_mutex_recover;
use crate::pak_mods::paths::{
    managed_file_path, resolve_pak_paths, sig_filename_for_pak, validate_safe_pak_filename,
};
use crate::pak_mods::r2::build_r2_pak_download_url;
use crate::pak_mods::verify::{
    install_verified_sig_for_pak, is_valid_sha512_hex, pre_launch_verify_entries,
    pre_launch_verify_entries_detailed, verify_manifest_entries, verify_manifest_entry,
};
use crate::structs::pak_companions::PreLaunchPakVerifyOutcome;
use crate::structs::pak_mods::{
    ActiveDownloadGuard, DownloadedPartOutcome, PakDownloadProgressEvent, PakDownloadStage,
    PakManifestFile, PakModManifestEntry, PakModStatusItem, PakModsOverview, PakProgressCallback,
    ResolvedPakPaths,
};
use crate::structs::state::{ActivePakDownloads, TempFileGuard};

pub use companions::{
    extract_active_pak_companions, extract_active_pak_companions_in, extract_pak_companion_dll_to,
    pak_companion_registry, resolve_active_pak_companions,
};
pub use paths::{
    managed_file_path as resolve_managed_file_path, resolve_pak_paths as resolve_client_pak_paths,
    sig_filename_for_pak as derive_sig_filename, validate_safe_pak_filename as check_pak_filename,
};
pub use r2::{
    build_r2_mod_image_url, build_r2_pak_download_url as parse_r2_pak_download_url,
    normalize_r2_base_url, parse_https_url, resolve_mod_image_filename, resolve_redirect_url,
};
pub use verify::{
    install_verified_sig_for_pak as install_official_sig_for_pak,
    is_valid_sha512_hex as valid_sha512, load_embedded_official_sig_bytes,
    pre_launch_verify_entries as verify_pak_mods_for_launch,
    pre_launch_verify_entries_detailed as verify_pak_mods_for_launch_detailed, sha512_bytes_hex,
    sha512_file_hex, verify_embedded_official_sig,
    verify_manifest_entries as evaluate_pak_manifest_entries,
};

impl Drop for ActiveDownloadGuard {
    /// Removes the tracked download entry from [`ActivePakDownloads`] on completion, error, or unwind.
    fn drop(&mut self) {
        let mut guard: MutexGuard<'_, std::collections::HashMap<String, Arc<AtomicBool>>> =
            lock_mutex_recover(&self.downloads);
        let _ = guard.remove(&self.mod_id);
    }
}

/// Parses the complete compile-time embedded `pak_manifest.json` catalog (including `r2_base_url`).
pub fn load_embedded_manifest_file() -> Result<PakManifestFile, String> {
    serde_json::from_str(EMBEDDED_PAK_MANIFEST_JSON).map_err(|err: serde_json::Error| {
        format!("内蔵 PAK マニフェストの解析に失敗しました: {err}")
    })
}

/// Parses the compile-time embedded `pak_manifest.json` catalog entries.
pub fn load_embedded_manifest() -> Result<Vec<PakModManifestEntry>, String> {
    Ok(load_embedded_manifest_file()?.mods)
}

/// Looks up the R2 endpoint base URL and a single manifest entry by `mod_id`.
pub fn find_manifest_entry_with_base(
    mod_id: &str,
) -> Result<(String, PakModManifestEntry), String> {
    let manifest: PakManifestFile = load_embedded_manifest_file()?;
    let entry: PakModManifestEntry = manifest
        .mods
        .into_iter()
        .find(|item: &PakModManifestEntry| item.id == mod_id)
        .ok_or_else(|| format!("指定された PAK MOD ({mod_id}) はマニフェストに存在しません。"))?;
    Ok((manifest.r2_base_url, entry))
}

/// Looks up a single manifest entry by `mod_id`.
pub fn find_manifest_entry(mod_id: &str) -> Result<PakModManifestEntry, String> {
    let (_base_url, entry): (String, PakModManifestEntry) = find_manifest_entry_with_base(mod_id)?;
    Ok(entry)
}

/// Evaluates SHA-512 & `.sig` integrity for all catalogued client PAK MODs under `~dh_tool_mods`.
#[must_use]
pub fn evaluate_pak_mods_overview(base_dir: &Path, configured_exe_path: &str) -> PakModsOverview {
    let manifest: PakManifestFile = load_embedded_manifest_file().unwrap_or(PakManifestFile {
        r2_base_url: R2_DEFAULT_BASE_URL.to_string(),
        mods: Vec::new(),
    });
    let paths: Option<ResolvedPakPaths> = resolve_pak_paths(base_dir, configured_exe_path).ok();
    verify_manifest_entries(&manifest.r2_base_url, &manifest.mods, paths.as_ref())
}

/// Evaluates SHA-512 & `.sig` integrity for a single catalogued client PAK MOD without touching
/// or re-hashing any sibling PAK files.
pub fn evaluate_single_pak_mod_status(
    base_dir: &Path,
    configured_exe_path: &str,
    mod_id: &str,
) -> Result<PakModStatusItem, String> {
    let (r2_base_url, entry): (String, PakModManifestEntry) =
        find_manifest_entry_with_base(mod_id)?;
    let paths: Option<ResolvedPakPaths> = resolve_pak_paths(base_dir, configured_exe_path).ok();
    Ok(verify_manifest_entry(&r2_base_url, &entry, paths.as_ref()))
}

/// Runs the pre-launch PAK MOD verification gate for `configured_exe_path`, returning both
/// automatic `.sig` repair notices and the list of verified installed PAK MOD IDs.
pub fn pre_launch_verify_pak_mods_detailed(
    base_dir: &Path,
    configured_exe_path: &str,
) -> Result<PreLaunchPakVerifyOutcome, String> {
    let entries: Vec<PakModManifestEntry> = load_embedded_manifest()?;
    let paths: Option<ResolvedPakPaths> = resolve_pak_paths(base_dir, configured_exe_path).ok();
    pre_launch_verify_entries_detailed(&entries, paths.as_ref())
}

/// Runs the pre-launch PAK MOD verification gate for `configured_exe_path`.
pub fn pre_launch_verify_pak_mods(
    base_dir: &Path,
    configured_exe_path: &str,
) -> Result<Vec<String>, String> {
    let entries: Vec<PakModManifestEntry> = load_embedded_manifest()?;
    let paths: Option<ResolvedPakPaths> = resolve_pak_paths(base_dir, configured_exe_path).ok();
    pre_launch_verify_entries(&entries, paths.as_ref())
}

/// Registers an active download cancellation slot for `mod_id`, rejecting duplicate concurrent
/// downloads for the same MOD.
pub fn begin_pak_download_slot(
    downloads: &ActivePakDownloads,
    mod_id: &str,
) -> Result<(Arc<AtomicBool>, ActiveDownloadGuard), String> {
    let mut guard: MutexGuard<'_, std::collections::HashMap<String, Arc<AtomicBool>>> =
        lock_mutex_recover(downloads);
    if guard.contains_key(mod_id) {
        return Err(format!(
            "PAK MOD ({mod_id}) はすでにダウンロード実行中です。"
        ));
    }
    let cancel_flag: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let _ = guard.insert(mod_id.to_string(), Arc::clone(&cancel_flag));
    Ok((
        cancel_flag,
        ActiveDownloadGuard {
            downloads: Arc::clone(downloads),
            mod_id: mod_id.to_string(),
        },
    ))
}

/// Signals cancellation for an in-flight download matching `mod_id`.
#[must_use]
pub fn signal_cancel_pak_download(downloads: &ActivePakDownloads, mod_id: &str) -> bool {
    let guard: MutexGuard<'_, std::collections::HashMap<String, Arc<AtomicBool>>> =
        lock_mutex_recover(downloads);
    if let Some(flag) = guard.get(mod_id) {
        flag.store(true, Ordering::Release);
        true
    } else {
        false
    }
}

/// Returns `true` if `mod_id` currently has an active download in progress.
#[must_use]
pub fn is_pak_download_active(downloads: &ActivePakDownloads, mod_id: &str) -> bool {
    let guard: MutexGuard<'_, std::collections::HashMap<String, Arc<AtomicBool>>> =
        lock_mutex_recover(downloads);
    guard.contains_key(mod_id)
}

/// Downloads a catalogued PAK MOD from the configured Cloudflare R2 endpoint into
/// `~dh_tool_mods\<pak>.part`, verifies streaming SHA-512 against the embedded manifest,
/// atomically promotes `.part` -> `.pak`, and installs/verifies the paired `.sig` strictly from
/// the embedded official `DreadHunger-WindowsNoEditor.sig`.
#[cfg(windows)]
pub fn download_and_install_pak_mod(
    base_dir: &Path,
    configured_exe_path: &str,
    r2_base_url: &str,
    entry: &PakModManifestEntry,
    cancel: &AtomicBool,
    on_progress: &PakProgressCallback,
) -> Result<u64, String> {
    let valid_pak_name: &str = validate_safe_pak_filename(&entry.pak_filename)?;
    let sig_filename: String = sig_filename_for_pak(valid_pak_name)?;
    let expected_sha: &str = entry.sha512.trim();
    if !is_valid_sha512_hex(expected_sha) {
        return Err(format!(
            "マニフェスト内の SHA-512 定義が不正です ({})。",
            entry.id
        ));
    }

    let download_url: String = build_r2_pak_download_url(r2_base_url, valid_pak_name)?;
    let paths: ResolvedPakPaths = resolve_pak_paths(base_dir, configured_exe_path)?;
    // Verify the compile-time embedded official `.sig` before starting network transfer.
    verify_embedded_official_sig()?;

    fs::create_dir_all(&paths.managed_dir).map_err(|err: std::io::Error| {
        format!(
            "MOD管理ディレクトリ ({}) の作成に失敗しました: {err}",
            paths.managed_dir.display()
        )
    })?;

    let part_filename: String = format!("{valid_pak_name}{PART_FILE_SUFFIX}");
    let part_path: PathBuf = managed_file_path(&paths.managed_dir, &part_filename)?;
    let final_pak_path: PathBuf = managed_file_path(&paths.managed_dir, valid_pak_name)?;
    let _ = fs::remove_file(&part_path);
    let mut part_guard: TempFileGuard = TempFileGuard::new(part_path.clone());

    let downloaded: DownloadedPartOutcome = match winhttp::download_https_to_part(
        &entry.id,
        &download_url,
        &part_path,
        cancel,
        on_progress,
    ) {
        Ok(res) => res,
        Err(err) => {
            let stage: PakDownloadStage = if cancel.load(Ordering::Acquire) {
                PakDownloadStage::Cancelled
            } else {
                PakDownloadStage::Failed
            };
            on_progress(PakDownloadProgressEvent {
                mod_id: entry.id.clone(),
                stage,
                downloaded_bytes: 0,
                total_bytes: None,
                percent: None,
                speed_bps: 0,
                message: err.clone(),
            });
            return Err(err);
        }
    };

    on_progress(PakDownloadProgressEvent {
        mod_id: entry.id.clone(),
        stage: PakDownloadStage::Verifying,
        downloaded_bytes: downloaded.bytes_written,
        total_bytes: Some(downloaded.bytes_written),
        percent: Some(100),
        speed_bps: 0,
        message: "SHA-512 整合性を検証中...".to_string(),
    });

    if !downloaded.sha512_hex.eq_ignore_ascii_case(expected_sha) {
        let msg: String = format!(
            "ダウンロードした {} の SHA-512 がマニフェストと一致しません。破損ファイルを破棄しました。",
            entry.pak_filename
        );
        on_progress(PakDownloadProgressEvent {
            mod_id: entry.id.clone(),
            stage: PakDownloadStage::Failed,
            downloaded_bytes: downloaded.bytes_written,
            total_bytes: Some(downloaded.bytes_written),
            percent: Some(100),
            speed_bps: 0,
            message: msg.clone(),
        });
        return Err(msg);
    }

    if final_pak_path.is_file() {
        if let Err(err) = fs::remove_file(&final_pak_path) {
            let msg: String = format!(
                "既存の {} を置換できませんでした (ゲーム起動中でないか確認してください): {err}",
                entry.pak_filename
            );
            on_progress(PakDownloadProgressEvent {
                mod_id: entry.id.clone(),
                stage: PakDownloadStage::Failed,
                downloaded_bytes: downloaded.bytes_written,
                total_bytes: Some(downloaded.bytes_written),
                percent: Some(100),
                speed_bps: 0,
                message: msg.clone(),
            });
            return Err(msg);
        }
    }
    if let Err(err) = fs::rename(&part_path, &final_pak_path) {
        let msg: String = format!(
            "ダウンロード済み {} の配置に失敗しました: {err}",
            entry.pak_filename
        );
        on_progress(PakDownloadProgressEvent {
            mod_id: entry.id.clone(),
            stage: PakDownloadStage::Failed,
            downloaded_bytes: downloaded.bytes_written,
            total_bytes: Some(downloaded.bytes_written),
            percent: Some(100),
            speed_bps: 0,
            message: msg.clone(),
        });
        return Err(msg);
    }
    part_guard.disarm();

    on_progress(PakDownloadProgressEvent {
        mod_id: entry.id.clone(),
        stage: PakDownloadStage::InstallingSig,
        downloaded_bytes: downloaded.bytes_written,
        total_bytes: Some(downloaded.bytes_written),
        percent: Some(100),
        speed_bps: 0,
        message: format!("公式署名から {sig_filename} を生成・検証中..."),
    });

    if let Err(err) = install_verified_sig_for_pak(&paths, &sig_filename) {
        on_progress(PakDownloadProgressEvent {
            mod_id: entry.id.clone(),
            stage: PakDownloadStage::Failed,
            downloaded_bytes: downloaded.bytes_written,
            total_bytes: Some(downloaded.bytes_written),
            percent: Some(100),
            speed_bps: 0,
            message: err.clone(),
        });
        return Err(err);
    }

    on_progress(PakDownloadProgressEvent {
        mod_id: entry.id.clone(),
        stage: PakDownloadStage::Completed,
        downloaded_bytes: downloaded.bytes_written,
        total_bytes: Some(downloaded.bytes_written),
        percent: Some(100),
        speed_bps: 0,
        message: "ダウンロード・SHA-512・公式署名の検証が完了しました。".to_string(),
    });

    Ok(downloaded.bytes_written)
}

/// Non-Windows compile stub for [`download_and_install_pak_mod`].
#[cfg(not(windows))]
pub fn download_and_install_pak_mod(
    _base_dir: &Path,
    _configured_exe_path: &str,
    r2_base_url: &str,
    entry: &PakModManifestEntry,
    cancel: &AtomicBool,
    on_progress: &PakProgressCallback,
) -> Result<u64, String> {
    let _ = (
        build_r2_pak_download_url(r2_base_url, &entry.pak_filename),
        validate_safe_pak_filename(&entry.pak_filename),
        sig_filename_for_pak(&entry.pak_filename),
        is_valid_sha512_hex(&entry.sha512),
        PART_FILE_SUFFIX,
        TempFileGuard::new(PathBuf::new()),
        PakDownloadStage::Failed,
        PakDownloadProgressEvent {
            mod_id: entry.id.clone(),
            stage: PakDownloadStage::Failed,
            downloaded_bytes: 0,
            total_bytes: None,
            percent: None,
            speed_bps: 0,
            message: String::new(),
        },
        winhttp::download_https_to_part(&entry.id, "", Path::new(""), cancel, on_progress),
    );
    Err("クライアント PAK MOD ダウンロードは Windows 環境でのみ利用可能です。".to_string())
}

/// Repairs or regenerates `<stem>.sig` for a verified installed PAK MOD from official base `.sig`.
pub fn repair_pak_mod_signature(
    base_dir: &Path,
    configured_exe_path: &str,
    entry: &PakModManifestEntry,
) -> Result<PathBuf, String> {
    let valid_pak_name: &str = validate_safe_pak_filename(&entry.pak_filename)?;
    let sig_filename: String = sig_filename_for_pak(valid_pak_name)?;
    let paths: ResolvedPakPaths = resolve_pak_paths(base_dir, configured_exe_path)?;
    let pak_path: PathBuf = managed_file_path(&paths.managed_dir, valid_pak_name)?;
    if !pak_path.is_file() {
        return Err(format!(
            "対象 PAK ファイル ({}) が ~dh_tool_mods 内に存在しません。",
            entry.pak_filename
        ));
    }
    let actual_sha: String = sha512_file_hex(&pak_path)
        .map_err(|err: std::io::Error| format!("PAK の SHA-512 検証に失敗しました: {err}"))?;
    if !actual_sha.eq_ignore_ascii_case(entry.sha512.trim()) {
        return Err(format!(
            "{} の SHA-512 が一致しないため署名のみ修復できません。再ダウンロードしてください。",
            entry.pak_filename
        ));
    }
    install_verified_sig_for_pak(&paths, &sig_filename)
}

/// Deletes ONLY the managed `.pak`, `.sig`, and any `.part` files belonging to `entry`
/// strictly inside `~dh_tool_mods`, leaving all other player files untouched.
pub fn delete_managed_pak_mod(
    base_dir: &Path,
    configured_exe_path: &str,
    entry: &PakModManifestEntry,
) -> Result<usize, String> {
    let valid_pak_name: &str = validate_safe_pak_filename(&entry.pak_filename)?;
    let sig_filename: String = sig_filename_for_pak(valid_pak_name)?;
    let pak_part_filename: String = format!("{valid_pak_name}{PART_FILE_SUFFIX}");
    let sig_part_filename: String = format!("{sig_filename}{PART_FILE_SUFFIX}");
    let paths: ResolvedPakPaths = resolve_pak_paths(base_dir, configured_exe_path)?;

    if !paths.managed_dir.is_dir() {
        return Ok(0);
    }

    let targets: [PathBuf; 4] = [
        managed_file_path(&paths.managed_dir, valid_pak_name)?,
        managed_file_path(&paths.managed_dir, &sig_filename)?,
        managed_file_path(&paths.managed_dir, &pak_part_filename)?,
        managed_file_path(&paths.managed_dir, &sig_part_filename)?,
    ];

    let mut removed_count: usize = 0;
    for path in targets {
        if path.is_file() {
            fs::remove_file(&path).map_err(|err: std::io::Error| {
                format!(
                    "ファイル ({}) の削除に失敗しました (ゲーム起動中でないか確認してください): {err}",
                    path.display()
                )
            })?;
            removed_count += 1;
        }
    }
    Ok(removed_count)
}

/// Ensures `~dh_tool_mods` exists and opens it in Windows Explorer.
pub fn open_managed_pak_folder(
    base_dir: &Path,
    configured_exe_path: &str,
) -> Result<PathBuf, String> {
    let paths: ResolvedPakPaths = resolve_pak_paths(base_dir, configured_exe_path)?;
    fs::create_dir_all(&paths.managed_dir).map_err(|err: std::io::Error| {
        format!(
            "MOD管理フォルダ ({}) の作成に失敗しました: {err}",
            paths.managed_dir.display()
        )
    })?;

    #[cfg(windows)]
    {
        let _child: std::process::Child = std::process::Command::new("explorer.exe")
            .arg(&paths.managed_dir)
            .spawn()
            .map_err(|err: std::io::Error| {
                format!("エクスプローラーの起動に失敗しました: {err}")
            })?;
    }

    Ok(paths.managed_dir)
}
