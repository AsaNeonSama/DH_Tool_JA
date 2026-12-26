//! Suspended Win32 process creation, Windows command-line quoting, and Unicode environment block construction.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::ffi::{c_void, OsString};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, HINSTANCE, RPC_E_CHANGED_MODE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::Threading::{
    CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, CREATE_DEFAULT_ERROR_MODE, CREATE_NEW_CONSOLE,
    CREATE_NEW_PROCESS_GROUP, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::consts::registry::{
    ALLOWED_HTTPS_URL_SCHEME, ALLOWED_SHELL_URI_SCHEME, MAX_SHELL_HTTPS_URL_LEN,
    SHELL_EXECUTE_SUCCESS_THRESHOLD,
};
use crate::error::{
    encode_os_wide_null_no_interior_nul, encode_wide_null, encode_wide_null_no_interior_nul,
    from_windows_err, Result, Win32Error,
};
use crate::structs::process::{ComApartmentGuard, OwnedHandle, SpawnOptions, SpawnedProcess};

impl Default for SpawnOptions {
    /// Returns the default console-process spawn options (`SpawnOptions::console`).
    fn default() -> Self {
        Self::console()
    }
}

impl SpawnOptions {
    /// Spawns with `CREATE_SUSPENDED | CREATE_NEW_CONSOLE` (default for console/dedicated server).
    #[must_use]
    pub const fn console() -> Self {
        Self {
            create_console: true,
            env_overrides: Vec::new(),
        }
    }

    /// Spawns with `CREATE_SUSPENDED` only (no blank console window for GUI applications).
    #[must_use]
    pub const fn gui() -> Self {
        Self {
            create_console: false,
            env_overrides: Vec::new(),
        }
    }
}

/// Escapes a single argument according to Windows `CommandLineToArgvW` quoting rules.
fn quote_windows_arg(arg: &str, force_quote: bool) -> String {
    let needs_quote: bool =
        force_quote || arg.is_empty() || arg.contains([' ', '\t', '"', '\n', '\r']);
    if !needs_quote {
        return arg.to_string();
    }

    let mut out: String = String::with_capacity(arg.len().saturating_add(2));
    out.push('"');
    let mut backslashes: usize = 0;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes = backslashes.saturating_add(1);
        } else if ch == '"' {
            for _ in 0..=backslashes.saturating_mul(2) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..backslashes.saturating_mul(2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Builds a properly escaped Windows command line string for `CreateProcessW`.
#[must_use]
pub fn build_command_line(exe_path: &Path, args: &[String]) -> String {
    let exe_str: Cow<'_, str> = exe_path.to_string_lossy();
    let mut cmd: String = quote_windows_arg(&exe_str, true);
    for arg in args {
        cmd.push(' ');
        cmd.push_str(&quote_windows_arg(arg, false));
    }
    cmd
}

/// Uppercase-folds a UTF-16LE environment key for case-insensitive Win32 sorting.
fn fold_wide_key_uppercase(wide: &[u16]) -> Vec<u16> {
    let mut folded: Vec<u16> = Vec::with_capacity(wide.len());
    for item in char::decode_utf16(wide.iter().copied()) {
        match item {
            Ok(ch) => {
                for up in ch.to_uppercase() {
                    let mut buf: [u16; 2] = [0u16; 2];
                    let encoded: &[u16] = up.encode_utf16(&mut buf);
                    folded.extend_from_slice(encoded);
                }
            }
            Err(unpaired) => folded.push(unpaired.unpaired_surrogate()),
        }
    }
    folded
}

/// Builds a Win32 `CREATE_UNICODE_ENVIRONMENT` block by stripping `strip_keys` (case-insensitively)
/// from `base_vars`, merging `overrides` case-insensitively on top, sorting keys in
/// case-insensitive Unicode order per Win32 `CreateProcessW` requirements, and encoding as
/// `KEY=VALUE\0...\0\0` UTF-16LE code units.
pub fn build_unicode_environment_block_filtered<I>(
    base_vars: I,
    overrides: &[(String, String)],
    strip_keys: &[&str],
) -> Result<Vec<u16>>
where
    I: IntoIterator<Item = (OsString, OsString)>,
{
    let mut stripped: HashSet<Vec<u16>> = HashSet::with_capacity(strip_keys.len());
    for key in strip_keys {
        if key.is_empty() {
            return Err(Win32Error::InvalidArgument(
                "strip_keys entry must not be empty".to_string(),
            ));
        }
        if key.contains('=') {
            return Err(Win32Error::InvalidArgument(format!(
                "strip_keys entry '{key}' must not contain '='"
            )));
        }
        if key.contains('\0') {
            return Err(Win32Error::InvalidArgument(
                "strip_keys entry must not contain interior NUL characters".to_string(),
            ));
        }
        let key_wide: Vec<u16> = key.encode_utf16().collect();
        let _: bool = stripped.insert(fold_wide_key_uppercase(&key_wide));
    }

    let mut merged: BTreeMap<Vec<u16>, (Vec<u16>, Vec<u16>)> = BTreeMap::new();

    for (raw_key, raw_val) in base_vars {
        let key_wide: Vec<u16> = raw_key.encode_wide().collect();
        let val_wide: Vec<u16> = raw_val.encode_wide().collect();
        if key_wide.is_empty() || key_wide.contains(&0) || val_wide.contains(&0) {
            continue;
        }
        let sort_key: Vec<u16> = fold_wide_key_uppercase(&key_wide);
        if stripped.contains(&sort_key) {
            continue;
        }
        let _: Option<(Vec<u16>, Vec<u16>)> = merged.insert(sort_key, (key_wide, val_wide));
    }

    for (key, value) in overrides {
        if key.is_empty() {
            return Err(Win32Error::InvalidArgument(
                "env_overrides key must not be empty".to_string(),
            ));
        }
        if key.contains('=') {
            return Err(Win32Error::InvalidArgument(format!(
                "env_overrides key '{key}' must not contain '='"
            )));
        }
        if key.contains('\0') {
            return Err(Win32Error::InvalidArgument(
                "env_overrides key must not contain interior NUL characters".to_string(),
            ));
        }
        if value.contains('\0') {
            return Err(Win32Error::InvalidArgument(format!(
                "env_overrides value for '{key}' must not contain interior NUL characters"
            )));
        }
        let key_wide: Vec<u16> = key.encode_utf16().collect();
        let val_wide: Vec<u16> = value.encode_utf16().collect();
        let sort_key: Vec<u16> = fold_wide_key_uppercase(&key_wide);
        let _: Option<(Vec<u16>, Vec<u16>)> = merged.insert(sort_key, (key_wide, val_wide));
    }

    let mut block: Vec<u16> = Vec::with_capacity(merged.len().saturating_mul(64).saturating_add(2));
    for (_sort_key, (key_wide, val_wide)) in merged {
        block.extend_from_slice(&key_wide);
        block.push(u16::from(b'='));
        block.extend_from_slice(&val_wide);
        block.push(0u16);
    }
    if block.is_empty() {
        block.push(0u16);
    }
    block.push(0u16);
    Ok(block)
}

/// Builds a Win32 `CREATE_UNICODE_ENVIRONMENT` block by merging `overrides` case-insensitively
/// over `base_vars`, sorting keys in case-insensitive Unicode order per Win32 `CreateProcessW`
/// requirements, and encoding as `KEY=VALUE\0...\0\0` UTF-16LE code units.
pub fn build_unicode_environment_block<I>(
    base_vars: I,
    overrides: &[(String, String)],
) -> Result<Vec<u16>>
where
    I: IntoIterator<Item = (OsString, OsString)>,
{
    build_unicode_environment_block_filtered(base_vars, overrides, &[])
}

/// Spawns `exe_path` in suspended state according to `options` (`bInheritHandles = FALSE`,
/// no `STARTF_USESTDHANDLES`).
///
/// - `options.create_console == true`: passes `CREATE_SUSPENDED | CREATE_NEW_CONSOLE` so
///   console applications (e.g. UE4 dedicated server with `-log`) get a detached console window.
/// - `options.create_console == false`: passes `CREATE_SUSPENDED` only so GUI applications
///   (e.g. `DreadHunger-Win64-Shipping.exe`) launch without creating a blank console window.
/// - When `options.env_overrides` is non-empty, merges overrides case-insensitively over the
///   inherited environment and passes `CREATE_UNICODE_ENVIRONMENT` without mutating the parent.
pub fn spawn_suspended(
    exe_path: &Path,
    args: &[String],
    cwd: Option<&Path>,
    options: &SpawnOptions,
) -> Result<SpawnedProcess> {
    let app_wide: Vec<u16> = encode_os_wide_null_no_interior_nul(exe_path.as_os_str(), "exe_path")?;
    for arg in args {
        if arg.contains('\0') {
            return Err(Win32Error::InvalidArgument(
                "args must not contain interior NUL characters".to_string(),
            ));
        }
    }
    let mut cmd_wide: Vec<u16> =
        encode_wide_null_no_interior_nul(&build_command_line(exe_path, args), "command_line")?;
    let work_dir_wide: Option<Vec<u16>> = match cwd {
        Some(p) => Some(encode_os_wide_null_no_interior_nul(p.as_os_str(), "cwd")?),
        None => None,
    };

    let env_block: Option<Vec<u16>> = if options.env_overrides.is_empty() {
        None
    } else {
        Some(build_unicode_environment_block(
            std::env::vars_os(),
            &options.env_overrides,
        )?)
    };

    // SAFETY: `STARTUPINFOW` is a plain-old-data Win32 C struct valid when zero-initialized with `cb` set.
    let mut si: STARTUPINFOW = unsafe { zeroed() };
    si.cb = u32::try_from(size_of::<STARTUPINFOW>()).map_err(|_: std::num::TryFromIntError| {
        Win32Error::InvalidArgument("STARTUPINFOW size exceeds u32".to_string())
    })?;
    // Explicitly leave si.dwFlags == 0 (no STARTF_USESTDHANDLES).

    // SAFETY: `PROCESS_INFORMATION` is a plain-old-data Win32 output struct valid when zero-initialized.
    let mut pi: PROCESS_INFORMATION = unsafe { zeroed() };

    let mut creation_flags: PROCESS_CREATION_FLAGS = if options.create_console {
        CREATE_SUSPENDED | CREATE_NEW_CONSOLE
    } else {
        CREATE_SUSPENDED
    };
    if env_block.is_some() {
        creation_flags |= CREATE_UNICODE_ENVIRONMENT;
    }

    let env_ptr: Option<*const c_void> = env_block
        .as_ref()
        .map(|buf: &Vec<u16>| buf.as_ptr().cast::<c_void>());

    // SAFETY: `app_wide`, `cmd_wide`, optional `work_dir_wide`, and optional double-NUL-terminated
    // UTF-16LE `env_block` all live across `CreateProcessW`; `&raw const si` and `&raw mut pi`
    // point to valid initialized structs.
    unsafe {
        CreateProcessW(
            PCWSTR::from_raw(app_wide.as_ptr()),
            Some(PWSTR::from_raw(cmd_wide.as_mut_ptr())),
            None,
            None,
            false,
            creation_flags,
            env_ptr,
            work_dir_wide
                .as_ref()
                .map_or(PCWSTR::null(), |buf: &Vec<u16>| {
                    PCWSTR::from_raw(buf.as_ptr())
                }),
            &raw const si,
            &raw mut pi,
        )
    }
    .map_err(|e: windows::core::Error| from_windows_err("CreateProcessW", &e))?;

    // Wrap both returned handles in RAII owners immediately so no handle can leak on error paths.
    let thread_handle: OwnedHandle = OwnedHandle(pi.hThread);
    let process_handle: OwnedHandle = OwnedHandle(pi.hProcess);
    if !process_handle.is_valid() || !thread_handle.is_valid() {
        return Err(Win32Error::InvalidArgument(
            "CreateProcessW returned an invalid process or thread handle".to_string(),
        ));
    }

    Ok(SpawnedProcess {
        thread_handle,
        process_handle,
        pid: pi.dwProcessId,
    })
}

/// Spawns `exe_path` in suspended state with a fresh detached console window
/// (`CREATE_SUSPENDED | CREATE_NEW_CONSOLE`, `bInheritHandles = FALSE`, and no
/// `STARTF_USESTDHANDLES` so UE4 `-log` binds its own console output cleanly).
pub fn spawn_suspended_console(
    exe_path: &Path,
    args: &[String],
    cwd: Option<&Path>,
) -> Result<SpawnedProcess> {
    spawn_suspended(exe_path, args, cwd, &SpawnOptions::console())
}

/// Spawns `exe_path` in suspended state without allocating a new console window
/// (`CREATE_SUSPENDED` only, suitable for GUI applications like `DreadHunger-Win64-Shipping.exe`).
pub fn spawn_suspended_gui(
    exe_path: &Path,
    args: &[String],
    cwd: Option<&Path>,
) -> Result<SpawnedProcess> {
    spawn_suspended(exe_path, args, cwd, &SpawnOptions::gui())
}

/// Spawns a detached GUI application (non-suspended, `bInheritHandles = FALSE`, no Job Object
/// attachment), stripping any environment variable names listed in `strip_env_keys`.
///
/// Attempts `CREATE_BREAKAWAY_FROM_JOB` first so the spawned process survives even if the current
/// process runs inside an external kill-on-close Job Object, automatically retrying without
/// breakaway when the parent Job denies breakaway (`ERROR_ACCESS_DENIED`). Both returned handles
/// are closed immediately upon return, leaving the child independent with its PID returned.
pub fn spawn_detached_gui(
    exe_path: &Path,
    args: &[String],
    cwd: Option<&Path>,
    strip_env_keys: &[&str],
) -> Result<u32> {
    let app_wide: Vec<u16> = encode_os_wide_null_no_interior_nul(exe_path.as_os_str(), "exe_path")?;
    for arg in args {
        if arg.contains('\0') {
            return Err(Win32Error::InvalidArgument(
                "args must not contain interior NUL characters".to_string(),
            ));
        }
    }
    let cmd_wide_template: Vec<u16> =
        encode_wide_null_no_interior_nul(&build_command_line(exe_path, args), "command_line")?;
    let work_dir_wide: Option<Vec<u16>> = match cwd {
        Some(p) => Some(encode_os_wide_null_no_interior_nul(p.as_os_str(), "cwd")?),
        None => None,
    };

    let env_block: Option<Vec<u16>> = if strip_env_keys.is_empty() {
        None
    } else {
        Some(build_unicode_environment_block_filtered(
            std::env::vars_os(),
            &[],
            strip_env_keys,
        )?)
    };

    // SAFETY: `STARTUPINFOW` is a plain-old-data Win32 C struct valid when zero-initialized with `cb` set.
    let mut si: STARTUPINFOW = unsafe { zeroed() };
    si.cb = u32::try_from(size_of::<STARTUPINFOW>()).map_err(|_: std::num::TryFromIntError| {
        Win32Error::InvalidArgument("STARTUPINFOW size exceeds u32".to_string())
    })?;

    let mut base_flags: PROCESS_CREATION_FLAGS =
        CREATE_NEW_PROCESS_GROUP | CREATE_DEFAULT_ERROR_MODE;
    if env_block.is_some() {
        base_flags |= CREATE_UNICODE_ENVIRONMENT;
    }
    let env_ptr: Option<*const c_void> = env_block
        .as_ref()
        .map(|buf: &Vec<u16>| buf.as_ptr().cast::<c_void>());
    let cwd_pcwstr: PCWSTR = work_dir_wide
        .as_ref()
        .map_or(PCWSTR::null(), |buf: &Vec<u16>| {
            PCWSTR::from_raw(buf.as_ptr())
        });

    let try_create = |flags: PROCESS_CREATION_FLAGS| -> std::result::Result<PROCESS_INFORMATION, windows::core::Error> {
        let mut cmd_wide: Vec<u16> = cmd_wide_template.clone();
        // SAFETY: `PROCESS_INFORMATION` is a plain-old-data Win32 output struct valid when zero-initialized.
        let mut pi: PROCESS_INFORMATION = unsafe { zeroed() };
        // SAFETY: `app_wide`, mutable `cmd_wide`, optional `work_dir_wide`, and optional
        // double-NUL-terminated UTF-16LE `env_block` all live across `CreateProcessW`; `&raw const si`
        // and `&raw mut pi` point to valid initialized structs.
        unsafe {
            CreateProcessW(
                PCWSTR::from_raw(app_wide.as_ptr()),
                Some(PWSTR::from_raw(cmd_wide.as_mut_ptr())),
                None,
                None,
                false,
                flags,
                env_ptr,
                cwd_pcwstr,
                &raw const si,
                &raw mut pi,
            )
        }?;
        Ok(pi)
    };

    let pi: PROCESS_INFORMATION = match try_create(base_flags | CREATE_BREAKAWAY_FROM_JOB) {
        Ok(info) => info,
        Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => try_create(base_flags)
            .map_err(|retry_err: windows::core::Error| {
                from_windows_err("CreateProcessW", &retry_err)
            })?,
        Err(err) => return Err(from_windows_err("CreateProcessW", &err)),
    };

    let thread_handle: OwnedHandle = OwnedHandle(pi.hThread);
    let process_handle: OwnedHandle = OwnedHandle(pi.hProcess);
    if !process_handle.is_valid() || !thread_handle.is_valid() {
        return Err(Win32Error::InvalidArgument(
            "CreateProcessW returned an invalid process or thread handle".to_string(),
        ));
    }
    let pid: u32 = pi.dwProcessId;
    drop(thread_handle);
    drop(process_handle);
    Ok(pid)
}

impl Drop for ComApartmentGuard {
    /// Balances a thread-local `CoInitializeEx` call via `CoUninitialize` when initialized.
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: `self.initialized` is set strictly after `CoInitializeEx` returned `S_OK`
            // or `S_FALSE` on the current thread, requiring one matching `CoUninitialize`.
            unsafe {
                CoUninitialize();
            }
            self.initialized = false;
        }
    }
}

/// Executes `ShellExecuteW` with the `"open"` verb and `SW_SHOWNORMAL` inside a thread-local
/// STA COM apartment guarded by [`ComApartmentGuard`].
///
/// Callers must strictly validate `target` before invoking this helper.
fn shell_execute_open(target: &str) -> Result<()> {
    let verb_wide: Vec<u16> = encode_wide_null("open");
    let target_wide: Vec<u16> = encode_wide_null_no_interior_nul(target, "target")?;

    // SAFETY: Per Microsoft docs, `ShellExecuteW` should run in an STA COM apartment when
    // available; `ComApartmentGuard` balances `S_OK`/`S_FALSE` with `CoUninitialize` on drop,
    // tolerates `RPC_E_CHANGED_MODE` (thread already MTA), and aborts on any other failure HRESULT.
    let hr: HRESULT =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let com_initialized: bool = match hr {
        S_OK | S_FALSE => true,
        RPC_E_CHANGED_MODE => false,
        err_hr => {
            let win_err: windows::core::Error = windows::core::Error::from(err_hr);
            return Err(from_windows_err("CoInitializeEx", &win_err));
        }
    };
    let _com_guard: ComApartmentGuard = ComApartmentGuard {
        initialized: com_initialized,
    };

    // SAFETY: `verb_wide` and `target_wide` are valid NUL-terminated UTF-16LE strings alive across
    // the synchronous `ShellExecuteW` call.
    let result: HINSTANCE = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::from_raw(verb_wide.as_ptr()),
            PCWSTR::from_raw(target_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let raw_code: isize = result.0 as isize;
    if raw_code > SHELL_EXECUTE_SUCCESS_THRESHOLD {
        Ok(())
    } else {
        let code: u32 = u32::try_from(raw_code).unwrap_or(0);
        Err(Win32Error::Api {
            api: "ShellExecuteW",
            code,
            message: format!("ShellExecuteW failed to open target '{target}' (code {raw_code})"),
        })
    }
}

/// Returns `true` when `ch` is a shell-dangerous or disallowed character inside an HTTPS URL.
fn is_forbidden_https_url_char(ch: char) -> bool {
    !ch.is_ascii()
        || ch.is_control()
        || ch.is_whitespace()
        || matches!(
            ch,
            '"' | '\'' | '<' | '>' | '`' | '\\' | '|' | '^' | '{' | '}'
        )
}

/// Validates that `host` is a well-formed multi-label ASCII DNS hostname (`a.b`, alphanumeric/hyphen labels).
fn is_valid_https_host(host: &str) -> bool {
    if host.is_empty() || !host.contains('.') {
        return false;
    }
    host.split('.').all(|label: &str| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|ch: char| ch.is_ascii_alphanumeric() || ch == '-')
    })
}

/// Strictly validates that `url` is a safe `https://` web URL suitable for passing to `ShellExecuteW`.
///
/// Rejects empty or oversized inputs, non-`https` schemes, control/whitespace/non-ASCII/shell-meta
/// characters, embedded userinfo (`@`), empty or malformed hosts, and invalid TCP ports.
pub fn validate_https_url(url: &str) -> Result<()> {
    if url.is_empty() || url.len() > MAX_SHELL_HTTPS_URL_LEN {
        return Err(Win32Error::InvalidArgument(
            "HTTPS URL must be non-empty and within length limit".to_string(),
        ));
    }
    if url.chars().any(is_forbidden_https_url_char) {
        return Err(Win32Error::InvalidArgument(format!(
            "HTTPS URL contains forbidden characters: '{url}'"
        )));
    }
    let Some((scheme, rest)): Option<(&str, &str)> = url.split_once("://") else {
        return Err(Win32Error::InvalidArgument(format!(
            "HTTPS URL missing scheme separator: '{url}'"
        )));
    };
    if !scheme.eq_ignore_ascii_case(ALLOWED_HTTPS_URL_SCHEME) || rest.is_empty() {
        return Err(Win32Error::InvalidArgument(format!(
            "unsupported or empty HTTPS URL scheme: '{url}'"
        )));
    }

    let authority_end: usize = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority: &str = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return Err(Win32Error::InvalidArgument(format!(
            "HTTPS URL has empty or disallowed authority: '{url}'"
        )));
    }

    let host: &str = if let Some((host_part, port_part)) = authority.split_once(':') {
        if port_part.is_empty()
            || !port_part.chars().all(|ch: char| ch.is_ascii_digit())
            || !matches!(port_part.parse::<u16>(), Ok(1..=u16::MAX))
        {
            return Err(Win32Error::InvalidArgument(format!(
                "HTTPS URL has invalid port in authority: '{url}'"
            )));
        }
        host_part
    } else {
        authority
    };

    if !is_valid_https_host(host) {
        return Err(Win32Error::InvalidArgument(format!(
            "HTTPS URL has invalid host: '{url}'"
        )));
    }

    Ok(())
}

/// Opens a validated `steam://` URI protocol (such as `steam://open/main`) via `ShellExecuteW`
/// (`"open"` verb, `SW_SHOWNORMAL`), initializing a thread-local STA COM apartment via an RAII
/// guard and returning an error if `CoInitializeEx` fails with an unexpected `HRESULT`.
pub fn shell_open_uri(uri: &str) -> Result<()> {
    if uri.is_empty()
        || uri
            .chars()
            .any(|ch: char| ch.is_control() || ch.is_whitespace())
    {
        return Err(Win32Error::InvalidArgument(format!(
            "invalid URI for ShellExecuteW: '{uri}'"
        )));
    }
    let Some((scheme, rest)): Option<(&str, &str)> = uri.split_once("://") else {
        return Err(Win32Error::InvalidArgument(format!(
            "URI missing scheme separator for ShellExecuteW: '{uri}'"
        )));
    };
    if !scheme.eq_ignore_ascii_case(ALLOWED_SHELL_URI_SCHEME) || rest.is_empty() {
        return Err(Win32Error::InvalidArgument(format!(
            "unsupported or empty URI for ShellExecuteW: '{uri}'"
        )));
    }

    shell_execute_open(uri)
}

/// Opens a strictly validated `https://` URL in the user's default OS browser via `ShellExecuteW`
/// (`"open"` verb, `SW_SHOWNORMAL`).
pub fn shell_open_https_url(url: &str) -> Result<()> {
    validate_https_url(url)?;
    shell_execute_open(url)
}
