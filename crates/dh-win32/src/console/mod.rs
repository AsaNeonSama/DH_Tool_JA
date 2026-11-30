//! Windows console code-page, title, Virtual Terminal mode, and clipboard helpers.

mod clipboard;

use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Console::{
    GetConsoleMode, GetStdHandle, SetConsoleCP, SetConsoleMode, SetConsoleOutputCP,
    SetConsoleTitleW, CONSOLE_MODE, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_INPUT_HANDLE,
    STD_OUTPUT_HANDLE,
};

pub use clipboard::{get_clipboard_text, set_clipboard_text};

use crate::consts::console::CP_UTF8;
use crate::error::{encode_wide_null, from_windows_err, Result, Win32Error};

/// Sets console input/output code pages to UTF-8 (65001), updates the window title,
/// and enables ANSI Virtual Terminal processing on `STD_OUTPUT_HANDLE`.
///
/// Failures are ignored because stdout/stdin may be redirected in non-TTY environments.
pub fn init_console(title: &str) {
    // SAFETY: Setting console code pages to UTF-8 (65001) is a safe Win32 call with no pointer arguments.
    unsafe {
        let _ = SetConsoleOutputCP(CP_UTF8);
        let _ = SetConsoleCP(CP_UTF8);
    }
    let _ = set_console_title(title);
    let _ = enable_virtual_terminal_output();
}

/// Sets the Windows console title using UTF-16LE (`SetConsoleTitleW`).
pub fn set_console_title(title: &str) -> Result<()> {
    let wide: Vec<u16> = encode_wide_null(title);
    // SAFETY: `wide` is NUL-terminated UTF-16LE and remains valid for the duration of `SetConsoleTitleW`.
    unsafe { SetConsoleTitleW(PCWSTR::from_raw(wide.as_ptr())) }
        .map_err(|e: windows::core::Error| from_windows_err("SetConsoleTitleW", &e))
}

/// Enables `ENABLE_VIRTUAL_TERMINAL_PROCESSING` on `STD_OUTPUT_HANDLE`.
pub fn enable_virtual_terminal_output() -> Result<()> {
    // SAFETY: `GetStdHandle` queries a standard handle identifier and does not transfer handle ownership.
    let h_out: HANDLE =
        unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.map_err(|e: windows::core::Error| {
            from_windows_err("GetStdHandle(STD_OUTPUT_HANDLE)", &e)
        })?;
    if h_out.is_invalid() {
        return Err(Win32Error::InvalidArgument(
            "STD_OUTPUT_HANDLE is invalid".to_string(),
        ));
    }
    let mut mode: CONSOLE_MODE = CONSOLE_MODE::default();
    // SAFETY: `h_out` is a valid console handle and `&raw mut mode` points to writable `CONSOLE_MODE` storage.
    unsafe { GetConsoleMode(h_out, &raw mut mode) }
        .map_err(|e: windows::core::Error| from_windows_err("GetConsoleMode", &e))?;
    let next: CONSOLE_MODE = CONSOLE_MODE(mode.0 | ENABLE_VIRTUAL_TERMINAL_PROCESSING.0);
    // SAFETY: `h_out` is a valid console handle and `next` contains valid `CONSOLE_MODE` flags.
    unsafe { SetConsoleMode(h_out, next) }
        .map_err(|e: windows::core::Error| from_windows_err("SetConsoleMode", &e))
}

/// Returns the current `STD_INPUT_HANDLE` console mode bits, or `None` if stdin is not a console.
#[must_use]
pub fn get_input_mode() -> Option<u32> {
    // SAFETY: `GetStdHandle` queries `STD_INPUT_HANDLE` without transferring ownership.
    let h_in: HANDLE = unsafe { GetStdHandle(STD_INPUT_HANDLE) }.ok()?;
    if h_in.is_invalid() {
        return None;
    }
    let mut mode: CONSOLE_MODE = CONSOLE_MODE::default();
    // SAFETY: `h_in` is non-invalid and `&raw mut mode` points to initialized writable storage.
    unsafe { GetConsoleMode(h_in, &raw mut mode) }.ok()?;
    Some(mode.0)
}

/// Restores a previously saved `STD_INPUT_HANDLE` console mode.
#[must_use]
pub fn set_input_mode(mode: u32) -> bool {
    // SAFETY: `GetStdHandle` queries `STD_INPUT_HANDLE` without transferring ownership.
    let Ok(h_in): std::result::Result<HANDLE, windows::core::Error> =
        (unsafe { GetStdHandle(STD_INPUT_HANDLE) })
    else {
        return false;
    };
    if h_in.is_invalid() {
        return false;
    }
    // SAFETY: `h_in` is non-invalid and `CONSOLE_MODE(mode)` passes caller-provided console flags.
    unsafe { SetConsoleMode(h_in, CONSOLE_MODE(mode)) }.is_ok()
}
