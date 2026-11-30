use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};

use dh_win32::{list_processes, ProcessInfo};

use crate::consts::app::KNOWN_GAME_EXE_NAMES;
#[cfg(windows)]
use crate::consts::app::MAX_WINDOW_TITLE_UTF16;
#[cfg(windows)]
use crate::structs::state::WindowSearchState;
use crate::structs::state::{
    AppInstanceGuard, MutexAcquireOutcome, NamedMutexGuard, OwnedWin32Handle, OwnedWin32Mutex,
};

impl OwnedWin32Handle {
    /// Wraps a raw Win32 `HANDLE` when valid, returning `None` for null or `INVALID_HANDLE_VALUE`.
    #[cfg(windows)]
    pub(crate) fn from_handle(handle: windows::Win32::Foundation::HANDLE) -> Option<Self> {
        if handle.is_invalid() {
            None
        } else {
            Some(Self {
                raw: handle.0 as isize,
            })
        }
    }

    /// Creates an empty non-owning handle sentinel for non-Windows targets.
    #[cfg(not(windows))]
    pub(crate) const fn empty() -> Self {
        Self { raw: 0 }
    }

    /// Returns `true` when this handle is neither null (`0`) nor `INVALID_HANDLE_VALUE` (`-1`).
    #[must_use]
    pub(crate) const fn is_valid(&self) -> bool {
        self.raw != 0 && self.raw != -1
    }

    /// Returns the raw Win32 `HANDLE` representation without transferring ownership.
    #[cfg(windows)]
    pub(crate) fn as_handle(&self) -> windows::Win32::Foundation::HANDLE {
        use std::ffi::c_void;
        windows::Win32::Foundation::HANDLE(self.raw as *mut c_void)
    }
}

impl Drop for OwnedWin32Handle {
    /// Closes the owned Win32 kernel handle exactly once when valid.
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.is_valid() {
            use windows::Win32::Foundation::{CloseHandle, HANDLE};

            let raw: HANDLE = self.as_handle();
            // SAFETY: `OwnedWin32Handle` uniquely owns this valid Win32 kernel handle and closes
            // it exactly once upon drop.
            unsafe {
                let _ = CloseHandle(raw);
            }
            self.raw = 0;
        }
    }
}

impl OwnedWin32Mutex {
    /// Creates an unowned mutex guard that will close `handle` on drop.
    #[cfg(windows)]
    pub(crate) const fn new(handle: OwnedWin32Handle) -> Self {
        Self {
            handle,
            owned: false,
        }
    }

    /// Records that the current OS thread acquired ownership of this kernel mutex.
    #[cfg(windows)]
    pub(crate) fn mark_owned(&mut self) {
        self.owned = true;
    }

    /// Returns the underlying raw Win32 mutex `HANDLE`.
    #[cfg(windows)]
    pub(crate) fn as_handle(&self) -> windows::Win32::Foundation::HANDLE {
        self.handle.as_handle()
    }
}

impl Drop for OwnedWin32Mutex {
    /// Releases kernel mutex ownership on the acquiring thread prior to handle closure.
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.owned && self.handle.is_valid() {
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::System::Threading::ReleaseMutex;

            let raw: HANDLE = self.handle.as_handle();
            // SAFETY: `self.owned` is set strictly after `WaitForSingleObject` returned
            // `WAIT_OBJECT_0` or `WAIT_ABANDONED` on this exact OS thread, and `self.handle`
            // remains valid until its field drop executes immediately after this `Drop` body.
            unsafe {
                let _ = ReleaseMutex(raw);
            }
            self.owned = false;
        }
    }
}

impl Drop for NamedMutexGuard {
    /// Signals the dedicated owning OS thread to release the Win32 mutex and waits for exit.
    fn drop(&mut self) {
        if let Some(tx) = self.release_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.owner_thread.take() {
            let _ = handle.join();
        }
    }
}

/// Builds a lowercase filename-to-priority rank map for `O(1)` case-insensitive lookups.
fn build_exe_priority_map(exe_names: &[String]) -> HashMap<String, usize> {
    let mut ranks: HashMap<String, usize> = HashMap::with_capacity(exe_names.len());
    for (rank, name) in exe_names.iter().enumerate() {
        let _ = ranks.entry(name.to_ascii_lowercase()).or_insert(rank);
    }
    ranks
}

/// Builds the ordered, case-insensitively deduplicated list of target game executable filenames
/// to monitor for single-instance enforcement (configured exe filename first, followed by known
/// Dread Hunger client executables).
#[must_use]
pub fn target_game_exe_names(configured_exe_path: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::with_capacity(KNOWN_GAME_EXE_NAMES.len() + 1);
    let trimmed: &str = configured_exe_path.trim();
    if !trimmed.is_empty() {
        if let Some(file_name) = Path::new(trimmed)
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
        {
            let clean: &str = file_name.trim();
            if !clean.is_empty() {
                names.push(clean.to_string());
            }
        }
    }
    for known in KNOWN_GAME_EXE_NAMES {
        if !names
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(known))
        {
            names.push((*known).to_string());
        }
    }
    names
}

/// Searches `processes` in `exe_names` priority order in a single `O(N + M)` pass,
/// skipping PID 0 and an optional `exclude_pid` (e.g. the launcher's own PID).
#[must_use]
pub fn find_matching_process_in(
    processes: &[ProcessInfo],
    exe_names: &[String],
    exclude_pid: Option<u32>,
) -> Option<ProcessInfo> {
    let priority: HashMap<String, usize> = build_exe_priority_map(exe_names);
    let mut best: Option<(usize, &ProcessInfo)> = None;

    for proc_info in processes {
        if proc_info.pid == 0 || Some(proc_info.pid) == exclude_pid {
            continue;
        }
        let key: String = proc_info.name.to_ascii_lowercase();
        let Some(&rank): Option<&usize> = priority.get(&key) else {
            continue;
        };
        let is_better: bool =
            best.is_none_or(|(best_rank, _): (usize, &ProcessInfo)| rank < best_rank);
        if is_better {
            best = Some((rank, proc_info));
            if rank == 0 {
                break;
            }
        }
    }

    best.map(|(_, info): (usize, &ProcessInfo)| info.clone())
}

/// Returns `true` if `pid` is currently running (`STILL_ACTIVE`) or exists with restricted access
/// (`ERROR_ACCESS_DENIED`, e.g. elevated process), while excluding exited/zombie handles.
#[cfg(windows)]
#[must_use]
pub fn is_pid_running(pid: u32) -> bool {
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HANDLE, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return false;
    }

    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is a read-only kernel query;
    // any returned handle is immediately wrapped in `OwnedWin32Handle` for guaranteed RAII close.
    let open_res: windows::core::Result<HANDLE> =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
    match open_res {
        Ok(raw_handle) => {
            let Some(owned): Option<OwnedWin32Handle> = OwnedWin32Handle::from_handle(raw_handle)
            else {
                return false;
            };
            let mut exit_code: u32 = 0;
            // SAFETY: `owned` holds a valid process handle and `&raw mut exit_code` points to
            // writable `u32` stack storage.
            let ok: bool =
                unsafe { GetExitCodeProcess(owned.as_handle(), &raw mut exit_code) }.is_ok();
            ok && exit_code == STILL_ACTIVE.0.cast_unsigned()
        }
        Err(err) => err.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

/// Returns `true` if `pid` is non-zero and alive on non-Windows targets.
#[cfg(not(windows))]
#[must_use]
pub fn is_pid_running(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    dh_win32::is_process_alive(pid)
}

/// Scans running OS processes via Toolhelp32 in `O(N + M)` time for an already-running
/// Dread Hunger game instance matching the configured or known client filenames.
#[must_use]
pub fn detect_running_game_process(configured_exe_path: &str) -> Option<ProcessInfo> {
    let exe_names: Vec<String> = target_game_exe_names(configured_exe_path);
    let priority: HashMap<String, usize> = build_exe_priority_map(&exe_names);
    let self_pid: u32 = std::process::id();
    let mut best: Option<(usize, ProcessInfo)> = None;

    for proc_info in list_processes() {
        if proc_info.pid == 0 || proc_info.pid == self_pid {
            continue;
        }
        let key: String = proc_info.name.to_ascii_lowercase();
        let Some(&rank): Option<&usize> = priority.get(&key) else {
            continue;
        };
        let is_better: bool = best
            .as_ref()
            .is_none_or(|(best_rank, _): &(usize, ProcessInfo)| rank < *best_rank);
        if is_better && is_pid_running(proc_info.pid) {
            best = Some((rank, proc_info));
            if rank == 0 {
                break;
            }
        }
    }

    best.map(|(_, info): (usize, ProcessInfo)| info)
}

/// Attempts to acquire an OS-wide Windows Named Mutex (`CreateMutexW` + `WaitForSingleObject`)
/// within `timeout_ms` milliseconds on a dedicated owning OS thread.
///
/// Returns `Ok(Some(guard))` when acquired, `Ok(None)` if another launcher process currently holds
/// the mutex past `timeout_ms`, or `Err(msg)` on unexpected Win32 failure.
#[cfg(windows)]
pub fn try_acquire_named_mutex(
    mutex_name: &str,
    timeout_ms: u32,
) -> Result<Option<NamedMutexGuard>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        HANDLE, WAIT_ABANDONED, WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};

    if mutex_name.is_empty() || mutex_name.contains('\0') {
        return Err("ミューテックス名が不正です".to_string());
    }

    let mut wide_name: Vec<u16> = mutex_name.encode_utf16().collect();
    wide_name.push(0);

    let (ready_tx, ready_rx): (
        SyncSender<MutexAcquireOutcome>,
        Receiver<MutexAcquireOutcome>,
    ) = mpsc::sync_channel(1);
    let (release_tx, release_rx): (SyncSender<()>, Receiver<()>) = mpsc::sync_channel(1);

    let owner_thread: JoinHandle<()> = thread::Builder::new()
        .name("dh-launch-mutex".to_string())
        .spawn(move || {
            // SAFETY: `wide_name` is a valid NUL-terminated UTF-16LE string owned by this thread;
            // `CreateMutexW` creates or opens the named kernel mutex without initial ownership.
            let create_res: windows::core::Result<HANDLE> =
                unsafe { CreateMutexW(None, false, PCWSTR::from_raw(wide_name.as_ptr())) };
            let owned_handle: OwnedWin32Handle = match create_res {
                Ok(raw) => {
                    let Some(valid): Option<OwnedWin32Handle> = OwnedWin32Handle::from_handle(raw)
                    else {
                        let _ = ready_tx
                            .send(Err("CreateMutexW が無効なハンドルを返しました".to_string()));
                        return;
                    };
                    valid
                }
                Err(err) => {
                    let _ = ready_tx.send(Err(format!("CreateMutexW に失敗しました: {err}")));
                    return;
                }
            };
            let mut mutex_guard: OwnedWin32Mutex = OwnedWin32Mutex::new(owned_handle);

            // SAFETY: `mutex_guard.as_handle()` is a valid Win32 mutex handle owned by this thread.
            let wait_res: WAIT_EVENT =
                unsafe { WaitForSingleObject(mutex_guard.as_handle(), timeout_ms) };
            if wait_res == WAIT_OBJECT_0 || wait_res == WAIT_ABANDONED {
                mutex_guard.mark_owned();
                let _ = ready_tx.send(Ok(true));
                let _ = release_rx.recv();
            } else if wait_res == WAIT_TIMEOUT {
                let _ = ready_tx.send(Ok(false));
            } else {
                let _ = ready_tx.send(Err(format!(
                    "WaitForSingleObject が失敗しました (code: {:#x})",
                    wait_res.0
                )));
            }
            // `mutex_guard` drops here on the owning OS thread, releasing (if owned) and closing.
        })
        .map_err(|err: std::io::Error| format!("起動ガードスレッドの作成に失敗しました: {err}"))?;

    let acquired: bool = match ready_rx.recv() {
        Ok(Ok(flag)) => flag,
        Ok(Err(err)) => {
            let _ = owner_thread.join();
            return Err(err);
        }
        Err(_) => {
            let _ = owner_thread.join();
            return Err("起動ガードスレッドが応答しませんでした".to_string());
        }
    };

    if acquired {
        Ok(Some(NamedMutexGuard {
            release_tx: Some(release_tx),
            owner_thread: Some(owner_thread),
        }))
    } else {
        drop(release_tx);
        let _ = owner_thread.join();
        Ok(None)
    }
}

/// Validates `mutex_name` and returns a no-op guard on non-Windows targets.
#[cfg(not(windows))]
pub fn try_acquire_named_mutex(
    mutex_name: &str,
    _timeout_ms: u32,
) -> Result<Option<NamedMutexGuard>, String> {
    if mutex_name.is_empty() || mutex_name.contains('\0') {
        return Err("ミューテックス名が不正です".to_string());
    }
    Ok(Some(NamedMutexGuard {
        release_tx: None,
        owner_thread: None,
    }))
}

/// Acquires an OS-wide Windows Named Mutex (`CreateMutexW`) for single-instance enforcement of
/// the launcher application itself.
///
/// Returns `Ok(Some(guard))` when this process is the sole active instance, `Ok(None)` when
/// `ERROR_ALREADY_EXISTS` indicates another launcher instance is already running, or `Err(msg)`
/// on unexpected Win32 failure.
#[cfg(windows)]
pub fn try_acquire_app_instance(mutex_name: &str) -> Result<Option<AppInstanceGuard>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WIN32_ERROR};
    use windows::Win32::System::Threading::CreateMutexW;

    if mutex_name.is_empty() || mutex_name.contains('\0') {
        return Err("アプリインスタンスミューテックス名が不正です".to_string());
    }

    let mut wide_name: Vec<u16> = mutex_name.encode_utf16().collect();
    wide_name.push(0);

    // SAFETY: `wide_name` is a valid NUL-terminated UTF-16LE string alive across `CreateMutexW`.
    // Immediately inspecting `GetLastError()` checks whether an existing instance already owns
    // this named kernel mutex; wrapping in `OwnedWin32Handle` guarantees closure on duplicate exit.
    let raw_handle: HANDLE =
        unsafe { CreateMutexW(None, false, PCWSTR::from_raw(wide_name.as_ptr())) }
            .map_err(|err: windows::core::Error| format!("CreateMutexW に失敗しました: {err}"))?;
    let Some(owned_handle): Option<OwnedWin32Handle> = OwnedWin32Handle::from_handle(raw_handle)
    else {
        return Err("CreateMutexW が無効なハンドルを返しました".to_string());
    };

    // SAFETY: `GetLastError` reads the calling thread's Win32 last-error code set by `CreateMutexW`.
    let last_err: WIN32_ERROR = unsafe { GetLastError() };
    if last_err == ERROR_ALREADY_EXISTS {
        drop(owned_handle);
        return Ok(None);
    }

    Ok(Some(AppInstanceGuard {
        _handle: owned_handle,
    }))
}

/// Validates `mutex_name` and returns an empty instance guard on non-Windows targets.
#[cfg(not(windows))]
pub fn try_acquire_app_instance(mutex_name: &str) -> Result<Option<AppInstanceGuard>, String> {
    if mutex_name.is_empty() || mutex_name.contains('\0') {
        return Err("アプリインスタンスミューテックス名が不正です".to_string());
    }
    Ok(Some(AppInstanceGuard {
        _handle: OwnedWin32Handle::empty(),
    }))
}

/// Panic-safe `EnumWindows` callback locating another process's top-level window by exact title.
#[cfg(windows)]
unsafe extern "system" fn enum_matching_window_proc(
    hwnd: windows::Win32::Foundation::HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    let outcome: std::thread::Result<BOOL> = catch_unwind(AssertUnwindSafe(|| -> BOOL {
        if hwnd.is_invalid() || lparam.0 == 0 {
            return BOOL(1);
        }
        let state_ptr: *mut WindowSearchState<'_> = lparam.0 as *mut WindowSearchState<'_>;
        // SAFETY: `lparam` was created from `&raw mut search_state` on the calling thread inside
        // `focus_existing_window` and remains valid and exclusively borrowed throughout the
        // synchronous `EnumWindows` invocation.
        let state: &mut WindowSearchState<'_> = unsafe { &mut *state_ptr };

        let mut window_pid: u32 = 0;
        // SAFETY: `hwnd` is a valid top-level window handle passed by `EnumWindows`, and
        // `&raw mut window_pid` points to writable `u32` stack storage.
        let _tid: u32 = unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut window_pid)) };
        if window_pid == 0 || window_pid == state.self_pid {
            return BOOL(1);
        }

        let mut title_buf: [u16; MAX_WINDOW_TITLE_UTF16] = [0u16; MAX_WINDOW_TITLE_UTF16];
        // SAFETY: `hwnd` is valid and `title_buf` is writable fixed-size UTF-16 stack storage.
        let copied: i32 = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
        let Ok(len): Result<usize, std::num::TryFromIntError> = usize::try_from(copied) else {
            return BOOL(1);
        };
        if len == 0 {
            return BOOL(1);
        }
        let Some(title_slice): Option<&[u16]> = title_buf.get(..len) else {
            return BOOL(1);
        };
        if title_slice != state.target_title {
            return BOOL(1);
        }

        let raw_hwnd: isize = hwnd.0 as isize;
        // SAFETY: `hwnd` is a valid top-level window handle passed by `EnumWindows`.
        let is_visible: bool = unsafe { IsWindowVisible(hwnd) }.as_bool();
        if is_visible {
            state.visible_match = raw_hwnd;
            return BOOL(0);
        }
        if state.fallback_match == 0 {
            state.fallback_match = raw_hwnd;
        }
        BOOL(1)
    }));

    outcome.unwrap_or(BOOL(0))
}

/// Finds an already-running launcher window owned by another process matching `window_title`
/// (preferring a visible top-level window over hidden `WebView2` helper windows), restores it
/// if minimized, and brings it to the foreground. Returns `true` if a matching window was found.
#[cfg(windows)]
#[must_use]
pub fn focus_existing_window(window_title: &str) -> bool {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    if window_title.is_empty() || window_title.contains('\0') {
        return false;
    }

    let wide_title: Vec<u16> = window_title.encode_utf16().collect();
    if wide_title.len() >= MAX_WINDOW_TITLE_UTF16 {
        return false;
    }

    let mut search_state: WindowSearchState<'_> = WindowSearchState {
        target_title: &wide_title,
        self_pid: std::process::id(),
        visible_match: 0,
        fallback_match: 0,
    };
    let state_ptr: *mut WindowSearchState<'_> = &raw mut search_state;
    let state_addr: isize = state_ptr as isize;

    // SAFETY: `enum_matching_window_proc` wraps its entire body in `catch_unwind` so no Rust
    // panic can cross the `extern "system"` boundary, and `search_state` lives on this stack
    // frame for the entire synchronous `EnumWindows` call.
    let _ = unsafe { EnumWindows(Some(enum_matching_window_proc), LPARAM(state_addr)) };

    let chosen_raw: isize = if search_state.visible_match != 0 {
        search_state.visible_match
    } else {
        search_state.fallback_match
    };
    let hwnd: HWND = HWND(chosen_raw as *mut c_void);
    if hwnd.is_invalid() {
        return false;
    }

    // SAFETY: `hwnd` is a valid non-null top-level window handle discovered by `EnumWindows`.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    true
}

/// No-op window focus fallback for non-Windows targets.
#[cfg(not(windows))]
#[must_use]
pub fn focus_existing_window(_window_title: &str) -> bool {
    false
}
