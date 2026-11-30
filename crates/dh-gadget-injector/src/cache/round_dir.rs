//! Per-round staging directory lifecycle, SHA-256 helpers, path normalization, and write probes.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::consts::cache::{
    CLEANUP_RETRY_ATTEMPTS, CLEANUP_RETRY_DELAY_MS, PROBE_SEQ, SHA256_STREAM_BUF_SIZE,
    TMP_FILE_SUFFIX, WRITE_PROBE_PREFIX,
};
use crate::structs::cache::{RoundTempDir, TempFileGuard};

impl TempFileGuard {
    /// Creates an armed temporary-file guard that removes `path` on drop.
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    /// Returns the guarded temporary file path.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Disarms automatic deletion after the temporary file has been committed/renamed.
    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    /// Removes the temporary file if still armed.
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl RoundTempDir {
    /// Returns the path of this per-round staging directory.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Returns the staged `gadget.dll` path inside this round directory.
    #[must_use]
    pub fn gadget_dll_path(&self) -> &Path {
        &self.gadget_dll_path
    }

    /// Returns the staged `gadget.config` path inside this round directory.
    #[must_use]
    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// Returns the staged `bundle.js` path inside this round directory.
    #[must_use]
    pub fn bundle_js_path(&self) -> &Path {
        &self.bundle_js_path
    }

    /// Disarms automatic directory removal on `Drop` (used when detaching from a still-running
    /// child process that keeps `gadget.dll` mapped; `sweep_stale_run_dirs` reclaims it later).
    pub(crate) fn disarm_cleanup(&mut self) {
        self.cleaned = true;
    }

    /// Best-effort recursive removal with brief retries so Windows finishes unmapping
    /// `gadget.dll` immediately after process termination.
    pub fn cleanup(&mut self) {
        if self.cleaned {
            return;
        }
        self.cleaned = true;
        for attempt in 0u8..CLEANUP_RETRY_ATTEMPTS {
            if !self.dir.exists() || fs::remove_dir_all(&self.dir).is_ok() {
                return;
            }
            if attempt.saturating_add(1) < CLEANUP_RETRY_ATTEMPTS {
                std::thread::sleep(Duration::from_millis(CLEANUP_RETRY_DELAY_MS));
            }
        }
    }
}

impl Drop for RoundTempDir {
    /// Cleans up the per-round staging directory unless disarmed or already cleaned.
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// Formats a 32-byte SHA-256 digest as a 64-character lowercase hexadecimal string.
pub(crate) fn digest_to_hex(digest: [u8; 32]) -> String {
    let mut out: String = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Streams a file in fixed-size chunks and returns its lowercase hex SHA-256 digest.
pub(crate) fn sha256_file_hex(path: &Path) -> std::io::Result<String> {
    let mut file: File = File::open(path)?;
    let mut hasher: Sha256 = Sha256::new();
    let mut buf: [u8; SHA256_STREAM_BUF_SIZE] = [0u8; SHA256_STREAM_BUF_SIZE];
    loop {
        let read_len: usize = file.read(&mut buf)?;
        if read_len == 0 {
            break;
        }
        let chunk: &[u8] = buf.get(..read_len).unwrap_or(&[]);
        hasher.update(chunk);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    Ok(digest_to_hex(digest))
}

/// Computes the lowercase hex SHA-256 digest of an in-memory byte slice.
pub(crate) fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let mut hasher: Sha256 = Sha256::new();
    hasher.update(bytes);
    let digest: [u8; 32] = hasher.finalize().into();
    digest_to_hex(digest)
}

/// Strips Windows `\\?\` verbatim prefixes while preserving UNC paths (`\\?\UNC\host\share` -> `\\host\share`).
pub(crate) fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s: Cow<'_, str> = path.to_string_lossy();
    if let Some(unc_tail) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc_tail}"))
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

/// Converts `path` to an absolute non-verbatim path compatible with Frida Gadget config lookup.
pub(crate) fn to_normal_absolute_path(path: &Path) -> std::io::Result<PathBuf> {
    let abs: PathBuf = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    // Avoid `\\?\` extended-length prefixes where unnecessary so Frida Gadget's
    // internal DLL->config path resolution works uniformly.
    Ok(strip_verbatim_prefix(&abs))
}

/// Creates `dir` if missing and verifies write permissions via an ephemeral probe file.
pub(crate) fn ensure_writable_dir(dir: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let abs: PathBuf = to_normal_absolute_path(dir)?;
    let probe_seq: u64 = PROBE_SEQ.fetch_add(1, Ordering::Relaxed);
    let probe: PathBuf = abs.join(format!(
        "{WRITE_PROBE_PREFIX}{}_{probe_seq}{TMP_FILE_SUFFIX}",
        std::process::id()
    ));
    // Declare guard before creating file so handle closes before `TempFileGuard::drop` deletes it on Windows.
    let _probe_guard: TempFileGuard = TempFileGuard::new(probe.clone());
    let file: File = File::create(&probe)?;
    drop(file);
    Ok(abs)
}
