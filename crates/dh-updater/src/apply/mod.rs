use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::consts::{
    MIN_PE_HEADER_BYTES, PE_DOS_MAGIC, PE_MACHINE_AMD64, PE_NT_SIGNATURE, UPDATE_BACKUP_SUFFIX,
    UPDATE_TEMP_SUFFIX,
};
use crate::http::download_asset_to_temp;
use crate::structs::{
    DownloadedUpdateAsset, TempFileGuard, UpdateAvailableInfo, UpdateProgressCallback,
    UpdateProgressEvent, UpdateProgressStage,
};

impl TempFileGuard {
    /// Creates an armed temporary file guard that deletes `path` on drop unless disarmed.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// Disarms cleanup after the staged file has been atomically moved into place.
    pub(crate) fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempFileGuard {
    /// Removes the temporary staging file when still armed.
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Derives a sibling path by appending `suffix` to `exe_path` (e.g. `Foo.exe` -> `Foo.exe.old`).
#[must_use]
pub fn sibling_suffixed_path(exe_path: &Path, suffix: &str) -> PathBuf {
    let mut os: OsString = exe_path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// Removes any leftover `.old` or `.update.tmp` sibling files from a previous self-update run.
pub fn cleanup_previous_executable(current_exe: &Path) {
    let backup_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_BACKUP_SUFFIX);
    if backup_path.is_file() {
        let _ = fs::remove_file(&backup_path);
    }
    let temp_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_TEMP_SUFFIX);
    if temp_path.is_file() {
        let _ = fs::remove_file(&temp_path);
    }
}

/// Validates that `path` begins with a genuine Windows x64 PE executable header (`MZ` + `PE\0\0` + `AMD64`).
pub fn validate_pe_x64_executable(path: &Path) -> Result<(), String> {
    let mut file: File = File::open(path).map_err(|err: std::io::Error| {
        format!("ダウンロード済み更新ファイルを開けません: {err}")
    })?;
    let file_len: u64 = file
        .metadata()
        .map_err(|err: std::io::Error| {
            format!("更新ファイルのメタデータ取得に失敗しました: {err}")
        })?
        .len();
    if file_len < u64::try_from(MIN_PE_HEADER_BYTES).unwrap_or(64) {
        return Err(
            "ダウンロードされたファイルが小さすぎます (有効な EXE ではありません)。".to_string(),
        );
    }

    let mut dos_header: [u8; MIN_PE_HEADER_BYTES] = [0u8; MIN_PE_HEADER_BYTES];
    file.read_exact(&mut dos_header)
        .map_err(|err: std::io::Error| format!("PE DOS ヘッダの読み込みに失敗しました: {err}"))?;
    if dos_header[0..2] != PE_DOS_MAGIC {
        return Err(
            "ダウンロードされたファイルは有効な Windows EXE (MZ) ではありません。".to_string(),
        );
    }

    let pe_offset: u32 = u32::from_le_bytes([
        dos_header[60],
        dos_header[61],
        dos_header[62],
        dos_header[63],
    ]);
    let pe_offset_u64: u64 = u64::from(pe_offset);
    let min_pe_offset: u32 = u32::try_from(MIN_PE_HEADER_BYTES).unwrap_or(64);
    if pe_offset < min_pe_offset || pe_offset_u64.saturating_add(6) > file_len {
        return Err("PE ヘッダオフセットが不正です。".to_string());
    }

    file.seek(SeekFrom::Start(pe_offset_u64))
        .map_err(|err: std::io::Error| format!("PE ヘッダへのシークに失敗しました: {err}"))?;
    let mut nt_prefix: [u8; 6] = [0u8; 6];
    file.read_exact(&mut nt_prefix)
        .map_err(|err: std::io::Error| {
            format!("PE NT シグネチャの読み込みに失敗しました: {err}")
        })?;
    if nt_prefix[0..4] != PE_NT_SIGNATURE {
        return Err("有効な PE シグネチャが見つかりません。".to_string());
    }

    let machine: u16 = u16::from_le_bytes([nt_prefix[4], nt_prefix[5]]);
    if machine != PE_MACHINE_AMD64 {
        return Err(format!(
            "64bit Windows 実行ファイルではありません (machine=0x{machine:04X})。"
        ));
    }

    Ok(())
}

/// Downloads `update` into a sibling `.update.tmp` file next to `current_exe`, verifies size,
/// SHA-256 digest (when reported by GitHub Releases API), and Windows x64 PE header, returning
/// the verified temporary file path ready for atomic replacement.
pub fn download_and_verify_update(
    current_exe: &Path,
    update: &UpdateAvailableInfo,
    cancel: &AtomicBool,
    on_progress: &UpdateProgressCallback,
) -> Result<DownloadedUpdateAsset, String> {
    let temp_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_TEMP_SUFFIX);
    if temp_path.exists() {
        let _ = fs::remove_file(&temp_path);
    }
    let mut temp_guard: TempFileGuard = TempFileGuard::new(temp_path.clone());

    let downloaded: DownloadedUpdateAsset =
        download_asset_to_temp(&update.download_url, &temp_path, cancel, on_progress)?;

    if cancel.load(Ordering::Acquire) {
        return Err("更新のダウンロードがキャンセルされました。".to_string());
    }

    on_progress(UpdateProgressEvent {
        stage: UpdateProgressStage::Verifying,
        downloaded_bytes: downloaded.bytes_written,
        total_bytes: Some(downloaded.bytes_written),
        percent: Some(100),
        speed_bps: 0,
        message: "SHA-256 と実行ファイル署名を検証中...".to_string(),
    });

    if update.asset_size > 0 && downloaded.bytes_written != update.asset_size {
        return Err(format!(
            "ダウンロードサイズが一致しません (期待: {} B / 実際: {} B)。",
            update.asset_size, downloaded.bytes_written
        ));
    }

    if let Some(expected_sha) = update.expected_sha256.as_deref() {
        if !downloaded.sha256_hex.eq_ignore_ascii_case(expected_sha) {
            return Err(format!(
                "SHA-256 検証が一致しません (期待: {expected_sha} / 実際: {})。",
                downloaded.sha256_hex
            ));
        }
    }

    validate_pe_x64_executable(&temp_path)?;

    // Keep the verified staged file on disk for the caller's atomic swap step.
    temp_guard.disarm();
    Ok(downloaded)
}

/// Atomically replaces `current_exe` with `staged_exe` via rename-swap (`current` -> `.old`,
/// `staged` -> `current`) with automatic rollback on failure, then optionally spawns the new binary.
pub fn replace_executable_and_spawn(
    current_exe: &Path,
    staged_exe: &Path,
    spawn_new_process: bool,
) -> Result<(), String> {
    let backup_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_BACKUP_SUFFIX);
    if backup_path.exists() {
        let _ = fs::remove_file(&backup_path);
    }

    fs::rename(current_exe, &backup_path).map_err(|err: std::io::Error| {
        let _ = fs::remove_file(staged_exe);
        format!("現在の実行ファイルの退避に失敗しました (権限またはファイルロック): {err}")
    })?;

    if let Err(err) = fs::rename(staged_exe, current_exe) {
        let _ = fs::rename(&backup_path, current_exe);
        let _ = fs::remove_file(staged_exe);
        return Err(format!(
            "新しい実行ファイルの配置に失敗したため元に戻しました: {err}"
        ));
    }

    if spawn_new_process {
        let mut cmd: Command = Command::new(current_exe);
        if let Some(parent_dir) = current_exe.parent() {
            let _ = cmd.current_dir(parent_dir);
        }
        cmd.spawn().map_err(|err: std::io::Error| {
            format!("更新後のランチャー再起動に失敗しました (手動で再起動してください): {err}")
        })?;
    }

    Ok(())
}
