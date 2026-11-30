//! Win32 console code-page and clipboard constants.

/// Windows UTF-8 console code page identifier (`CP_UTF8`).
pub const CP_UTF8: u32 = 65001;
/// Windows clipboard format identifier for UTF-16LE text (`CF_UNICODETEXT`).
pub const CF_UNICODETEXT: u32 = 13;
/// Maximum retry attempts when `OpenClipboard` fails due to transient contention.
pub const CLIPBOARD_RETRY_ATTEMPTS: u8 = 6;
/// Delay in milliseconds between `OpenClipboard` retry attempts.
pub const CLIPBOARD_RETRY_DELAY_MS: u64 = 15;
/// Initial UTF-16 unit capacity cap for the unaligned clipboard decode fallback path.
pub const MAX_CLIPBOARD_INIT_CAPACITY_UNITS: usize = 4096;
