use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::consts::{
    MIN_PE_HEADER_BYTES, PE_DOS_MAGIC, PE_MACHINE_AMD64, PE_NT_SIGNATURE, UPDATE_BACKUP_SUFFIX,
    UPDATE_CLEANUP_THREAD_NAME, UPDATE_OLD_CLEANUP_TIMEOUT_MS, UPDATE_POST_EXIT_SETTLE_INTERVAL_MS,
    UPDATE_POST_EXIT_SETTLE_MAX_ATTEMPTS, UPDATE_TEMP_SUFFIX, UPDATE_WAIT_PID_ARG_PREFIX,
};
use crate::http::download_asset_to_temp;
#[cfg(windows)]
use crate::structs::OwnedProcessHandle;
use crate::structs::{
    DownloadedUpdateAsset, ProcessWaitOutcome, TempFileGuard, UpdateCandidateInfo,
    UpdateProgressCallback, UpdateProgressEvent, UpdateProgressStage,
};

#[cfg(windows)]
impl Drop for OwnedProcessHandle {
    /// Closes the owned Win32 process handle when valid.
    fn drop(&mut self) {
        if !self.raw.is_invalid() {
            // SAFETY: `self.raw` is a valid owned handle returned by `OpenProcess` and is closed
            // exactly once on drop.
            unsafe {
                let _: windows::core::Result<()> =
                    windows::Win32::Foundation::CloseHandle(self.raw);
            }
        }
    }
}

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

/// Formats the CLI argument carrying the exiting updater process ID to the relaunched binary.
#[must_use]
pub fn format_wait_pid_arg(pid: u32) -> String {
    format!("{UPDATE_WAIT_PID_ARG_PREFIX}{pid}")
}

/// Extracts a valid non-zero, non-self exiting updater PID from command-line arguments.
#[must_use]
pub fn parse_wait_pid_from_args<I, S>(args: I) -> Option<u32>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let self_pid: u32 = std::process::id();
    for raw_arg in args {
        let Some(text): Option<&str> = raw_arg.as_ref().to_str() else {
            continue;
        };
        let Some(pid_text): Option<&str> = text.strip_prefix(UPDATE_WAIT_PID_ARG_PREFIX) else {
            continue;
        };
        if pid_text.is_empty() || !pid_text.bytes().all(|byte: u8| byte.is_ascii_digit()) {
            continue;
        }
        if let Ok(pid) = pid_text.parse::<u32>() {
            if pid != 0 && pid != self_pid {
                return Some(pid);
            }
        }
    }
    None
}

/// Attempts to delete a sibling file if it exists, treating `NotFound` as success.
fn try_remove_sibling_file(path: &Path) -> Result<(), std::io::Error> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// Waits up to `timeout_ms` for `pid` to exit using least-privilege `OpenProcess(SYNCHRONIZE)`.
#[cfg(windows)]
fn wait_for_process_exit(pid: u32, timeout_ms: u32) -> ProcessWaitOutcome {
    use windows::Win32::Foundation::{
        ERROR_INVALID_PARAMETER, HANDLE, WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    if pid == 0 || pid == std::process::id() {
        return ProcessWaitOutcome::Failed;
    }

    // SAFETY: `OpenProcess` with `PROCESS_SYNCHRONIZE` requests wait-only access to `pid` and does
    // not mutate target process state; any valid handle is wrapped immediately in
    // `OwnedProcessHandle` to guarantee `CloseHandle` on every exit path.
    let open_result: windows::core::Result<HANDLE> =
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) };

    let handle: OwnedProcessHandle = match open_result {
        Ok(raw) if !raw.is_invalid() => OwnedProcessHandle { raw },
        Ok(_) => return ProcessWaitOutcome::Failed,
        Err(err) => {
            if err.code() == ERROR_INVALID_PARAMETER.to_hresult() {
                return ProcessWaitOutcome::Exited;
            }
            return ProcessWaitOutcome::Failed;
        }
    };

    // SAFETY: `handle.raw` is a valid `PROCESS_SYNCHRONIZE` handle owned for the full duration of
    // this blocking wait call.
    let wait_status: WAIT_EVENT = unsafe { WaitForSingleObject(handle.raw, timeout_ms) };
    if wait_status == WAIT_OBJECT_0 {
        ProcessWaitOutcome::Exited
    } else if wait_status == WAIT_TIMEOUT {
        ProcessWaitOutcome::TimedOut
    } else {
        ProcessWaitOutcome::Failed
    }
}

/// Non-Windows fallback stub returning `Failed` without blocking.
#[cfg(not(windows))]
fn wait_for_process_exit(_pid: u32, _timeout_ms: u32) -> ProcessWaitOutcome {
    ProcessWaitOutcome::Failed
}

/// Removes `.old` (and `.update.tmp`) after the previous process has exited, tolerating brief
/// post-exit NTFS/AV image-unmap locks within `deadline`.
fn remove_backup_after_exit(backup_path: &Path, temp_path: &Path, deadline: Instant) -> bool {
    let settle_interval: Duration = Duration::from_millis(UPDATE_POST_EXIT_SETTLE_INTERVAL_MS);
    for attempt in 0..UPDATE_POST_EXIT_SETTLE_MAX_ATTEMPTS {
        if try_remove_sibling_file(backup_path).is_ok() {
            let _ = try_remove_sibling_file(temp_path);
            return true;
        }
        let is_last_attempt: bool = attempt + 1 >= UPDATE_POST_EXIT_SETTLE_MAX_ATTEMPTS;
        if is_last_attempt {
            break;
        }
        let Some(remaining): Option<Duration> = deadline.checked_duration_since(Instant::now())
        else {
            break;
        };
        if remaining.is_zero() {
            break;
        }
        thread::sleep(remaining.min(settle_interval));
    }
    false
}

/// Waits up to `timeout_ms` for `old_pid` to terminate, then deletes `.old` (and `.update.tmp`).
/// Returns `true` when `.old` was removed (or already absent); never retries after a wait timeout
/// or failure.
#[must_use]
pub fn wait_and_cleanup_previous_executable(
    current_exe: &Path,
    old_pid: u32,
    timeout_ms: u32,
) -> bool {
    let backup_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_BACKUP_SUFFIX);
    let temp_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_TEMP_SUFFIX);
    let deadline: Instant = Instant::now() + Duration::from_millis(u64::from(timeout_ms));

    match wait_for_process_exit(old_pid, timeout_ms) {
        ProcessWaitOutcome::Exited => remove_backup_after_exit(&backup_path, &temp_path, deadline),
        ProcessWaitOutcome::TimedOut | ProcessWaitOutcome::Failed => false,
    }
}

/// Removes any leftover `.old` or `.update.tmp` sibling files from a previous self-update run.
/// When launched immediately after self-update with `--dh-wait-pid=<pid>` and `.old` is still
/// locked by the exiting process, spawns a detached background thread that waits up to 15 seconds
/// via `OpenProcess(SYNCHRONIZE)` + `WaitForSingleObject` before deleting `.old` (no retry on
/// failure/timeout; subsequent normal launches also sweep any remaining `.old`).
pub fn cleanup_previous_executable(current_exe: &Path) {
    let backup_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_BACKUP_SUFFIX);
    let backup_removed: bool = try_remove_sibling_file(&backup_path).is_ok();

    let temp_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_TEMP_SUFFIX);
    let _ = try_remove_sibling_file(&temp_path);

    if backup_removed {
        return;
    }

    let Some(old_pid): Option<u32> = parse_wait_pid_from_args(std::env::args_os()) else {
        return;
    };

    let exe_owned: PathBuf = current_exe.to_path_buf();
    let _ = thread::Builder::new()
        .name(UPDATE_CLEANUP_THREAD_NAME.to_string())
        .spawn(move || {
            let _: bool = wait_and_cleanup_previous_executable(
                &exe_owned,
                old_pid,
                UPDATE_OLD_CLEANUP_TIMEOUT_MS,
            );
        });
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

/// Downloads `candidate` into a sibling `.update.tmp` file next to `current_exe`, verifies size,
/// SHA-256 digest (when reported by GitHub Releases API), and Windows x64 PE header, returning
/// the verified temporary file path ready for atomic replacement.
pub fn download_and_verify_update(
    current_exe: &Path,
    candidate: &UpdateCandidateInfo,
    cancel: &AtomicBool,
    on_progress: &UpdateProgressCallback,
) -> Result<DownloadedUpdateAsset, String> {
    let temp_path: PathBuf = sibling_suffixed_path(current_exe, UPDATE_TEMP_SUFFIX);
    if temp_path.exists() {
        let _ = fs::remove_file(&temp_path);
    }
    let mut temp_guard: TempFileGuard = TempFileGuard::new(temp_path.clone());

    let downloaded: DownloadedUpdateAsset =
        download_asset_to_temp(&candidate.download_url, &temp_path, cancel, on_progress)?;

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

    if candidate.asset_size > 0 && downloaded.bytes_written != candidate.asset_size {
        return Err(format!(
            "ダウンロードサイズが一致しません (期待: {} B / 実際: {} B)。",
            candidate.asset_size, downloaded.bytes_written
        ));
    }

    if let Some(expected_sha) = candidate.sha256.as_deref() {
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
        cmd.arg(format_wait_pid_arg(std::process::id()));
        if let Some(parent_dir) = current_exe.parent() {
            let _ = cmd.current_dir(parent_dir);
        }
        cmd.spawn().map_err(|err: std::io::Error| {
            format!("更新後のランチャー再起動に失敗しました (手動で再起動してください): {err}")
        })?;
    }

    Ok(())
}
