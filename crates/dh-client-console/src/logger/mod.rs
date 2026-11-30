#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;

#[cfg(windows)]
use crate::consts::win32::LOG_PREFIX;

/// Emits a prefixed diagnostic message via `OutputDebugStringW` without creating disk files.
#[cfg(windows)]
pub fn log_line(message: &str) {
    let mut wide: Vec<u16> = Vec::with_capacity(LOG_PREFIX.len() + message.len() + 2);
    wide.extend(LOG_PREFIX.encode_utf16());
    wide.extend(message.encode_utf16());
    wide.push(u16::from(b'\n'));
    wide.push(0);
    // SAFETY: `wide` is a valid null-terminated UTF-16LE buffer for the duration of the call.
    unsafe {
        OutputDebugStringW(PCWSTR(wide.as_ptr()));
    }
}

/// No-op diagnostic logger stub on non-Windows targets.
#[cfg(not(windows))]
pub fn log_line(_message: &str) {}
