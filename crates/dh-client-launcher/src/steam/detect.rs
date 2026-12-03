use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use dh_win32::{
    find_processes_by_name, is_process_alive_or_denied, read_reg_dword, read_reg_sz, ProcessInfo,
    RegRoot,
};

use crate::consts::steam::{
    MAX_STEAM_ANCESTOR_DEPTH, REG_SUBKEY_STEAM_ACTIVE_PROCESS, REG_SUBKEY_STEAM_HKCU,
    REG_SUBKEY_STEAM_HKLM_NATIVE, REG_SUBKEY_STEAM_HKLM_WOW64, REG_VAL_ACTIVE_PID,
    REG_VAL_ACTIVE_USER, REG_VAL_INSTALL_PATH, REG_VAL_STEAM_CLIENT_DLL64, REG_VAL_STEAM_EXE,
    REG_VAL_STEAM_PATH, STEAM_DEFAULT_DIR_NAME, STEAM_EXE_NAME, STEAM_OPEN_MAIN_URI,
};
use crate::structs::steam::{
    SteamActiveProcessReg, SteamInstallHints, SteamLaunchTarget, SteamReadiness,
};

/// Normalizes a raw Windows Registry path value (trimming whitespace/quotes and converting
/// forward slashes stored by Valve in `HKCU\Software\Valve\Steam` to backslashes).
#[must_use]
pub fn normalize_steam_reg_path(raw: &str) -> Option<PathBuf> {
    let trimmed: &str = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let normalized: String = trimmed.replace('/', "\\");
    Some(PathBuf::from(normalized))
}

/// Returns `true` when `path` ends with `steam.exe` (ASCII case-insensitive).
#[must_use]
fn is_steam_exe_filename(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name: &str| name.eq_ignore_ascii_case(STEAM_EXE_NAME))
}

/// Classifies local Steam readiness from `HKCU\Software\Valve\Steam\ActiveProcess` values and
/// a running-process list, ignoring stale registry PIDs left behind by crashed Steam sessions.
///
/// Requires `SteamClientDll64` to be non-empty for [`SteamReadiness::Ready`] and
/// [`SteamReadiness::WaitingForLogin`]; when `ActiveProcess\pid` matches a live `steam.exe`
/// (even with `ActiveUser != 0`) while `SteamClientDll64` is still empty, classifies as
/// [`SteamReadiness::Starting`].
#[must_use]
pub fn classify_steam_readiness<F>(
    reg: &SteamActiveProcessReg,
    processes: &[ProcessInfo],
    mut is_alive: F,
) -> SteamReadiness
where
    F: FnMut(u32) -> bool,
{
    let mut live_steam_pids: HashSet<u32> = HashSet::new();
    let mut first_live_pid: Option<u32> = None;

    for proc_info in processes {
        if proc_info.pid == 0 || !proc_info.name.eq_ignore_ascii_case(STEAM_EXE_NAME) {
            continue;
        }
        if is_alive(proc_info.pid) {
            if first_live_pid.is_none() {
                first_live_pid = Some(proc_info.pid);
            }
            let _: bool = live_steam_pids.insert(proc_info.pid);
        }
    }

    let Some(fallback_pid): Option<u32> = first_live_pid else {
        return SteamReadiness::NotRunning;
    };

    if let Some(reg_pid) = reg.pid {
        if reg_pid != 0 && live_steam_pids.contains(&reg_pid) {
            let has_client_dll64: bool = reg
                .steam_client_dll64
                .as_deref()
                .is_some_and(|val: &str| !val.trim().is_empty());
            if !has_client_dll64 {
                return SteamReadiness::Starting { pid: reg_pid };
            }
            let active_user: u32 = reg.active_user.unwrap_or(0);
            if active_user != 0 {
                return SteamReadiness::Ready {
                    pid: reg_pid,
                    active_user,
                };
            }
            return SteamReadiness::WaitingForLogin { pid: reg_pid };
        }
    }

    SteamReadiness::Starting { pid: fallback_pid }
}

/// Resolves the best launch strategy for Steam using registry paths, game-executable ancestors,
/// standard Program Files environment folders, and finally the `steam://open/main` URI fallback.
#[must_use]
pub fn resolve_steam_launch_target<F>(
    hints: &SteamInstallHints,
    game_exe_path: &Path,
    mut file_exists: F,
) -> SteamLaunchTarget
where
    F: FnMut(&Path) -> bool,
{
    if let Some(raw_exe) = hints.hkcu_steam_exe.as_deref() {
        if let Some(candidate) = normalize_steam_reg_path(raw_exe) {
            if is_steam_exe_filename(&candidate) && file_exists(&candidate) {
                return SteamLaunchTarget::Executable(candidate);
            }
        }
    }

    if let Some(raw_dir) = hints.hkcu_steam_path.as_deref() {
        if let Some(dir) = normalize_steam_reg_path(raw_dir) {
            let candidate: PathBuf = dir.join(STEAM_EXE_NAME);
            if file_exists(&candidate) {
                return SteamLaunchTarget::Executable(candidate);
            }
        }
    }

    if let Some(raw_dll) = hints.active_client_dll64.as_deref() {
        if let Some(dll_path) = normalize_steam_reg_path(raw_dll) {
            if let Some(parent_dir) = dll_path
                .parent()
                .filter(|p: &&Path| !p.as_os_str().is_empty())
            {
                let candidate: PathBuf = parent_dir.join(STEAM_EXE_NAME);
                if file_exists(&candidate) {
                    return SteamLaunchTarget::Executable(candidate);
                }
            }
        }
    }

    for raw_install_dir in [
        hints.hklm_wow64_install_path.as_deref(),
        hints.hklm_install_path.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(dir) = normalize_steam_reg_path(raw_install_dir) {
            let candidate: PathBuf = dir.join(STEAM_EXE_NAME);
            if file_exists(&candidate) {
                return SteamLaunchTarget::Executable(candidate);
            }
        }
    }

    if let Some(exe_dir) = game_exe_path
        .parent()
        .filter(|p: &&Path| !p.as_os_str().is_empty())
    {
        for ancestor in exe_dir.ancestors().take(MAX_STEAM_ANCESTOR_DEPTH) {
            if ancestor.as_os_str().is_empty() {
                continue;
            }
            let candidate: PathBuf = ancestor.join(STEAM_EXE_NAME);
            if file_exists(&candidate) {
                return SteamLaunchTarget::Executable(candidate);
            }
        }
    }

    for env_root in [
        hints.program_files_x86.as_deref(),
        hints.program_files.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let candidate: PathBuf = env_root.join(STEAM_DEFAULT_DIR_NAME).join(STEAM_EXE_NAME);
        if file_exists(&candidate) {
            return SteamLaunchTarget::Executable(candidate);
        }
    }

    SteamLaunchTarget::ProtocolUri(STEAM_OPEN_MAIN_URI)
}

/// Reads `HKCU\Software\Valve\Steam\ActiveProcess` from the local Windows Registry.
#[must_use]
pub fn read_steam_active_process() -> SteamActiveProcessReg {
    SteamActiveProcessReg {
        pid: read_reg_dword(
            RegRoot::CurrentUser,
            REG_SUBKEY_STEAM_ACTIVE_PROCESS,
            REG_VAL_ACTIVE_PID,
        ),
        active_user: read_reg_dword(
            RegRoot::CurrentUser,
            REG_SUBKEY_STEAM_ACTIVE_PROCESS,
            REG_VAL_ACTIVE_USER,
        ),
        steam_client_dll64: read_reg_sz(
            RegRoot::CurrentUser,
            REG_SUBKEY_STEAM_ACTIVE_PROCESS,
            REG_VAL_STEAM_CLIENT_DLL64,
        ),
    }
}

/// Collects local Windows Registry and Program Files environment hints for locating `steam.exe`.
#[must_use]
pub fn read_steam_install_hints() -> SteamInstallHints {
    SteamInstallHints {
        hkcu_steam_exe: read_reg_sz(
            RegRoot::CurrentUser,
            REG_SUBKEY_STEAM_HKCU,
            REG_VAL_STEAM_EXE,
        ),
        hkcu_steam_path: read_reg_sz(
            RegRoot::CurrentUser,
            REG_SUBKEY_STEAM_HKCU,
            REG_VAL_STEAM_PATH,
        ),
        active_client_dll64: read_reg_sz(
            RegRoot::CurrentUser,
            REG_SUBKEY_STEAM_ACTIVE_PROCESS,
            REG_VAL_STEAM_CLIENT_DLL64,
        ),
        hklm_wow64_install_path: read_reg_sz(
            RegRoot::LocalMachine,
            REG_SUBKEY_STEAM_HKLM_WOW64,
            REG_VAL_INSTALL_PATH,
        ),
        hklm_install_path: read_reg_sz(
            RegRoot::LocalMachine,
            REG_SUBKEY_STEAM_HKLM_NATIVE,
            REG_VAL_INSTALL_PATH,
        ),
        program_files_x86: std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
        program_files: std::env::var_os("ProgramFiles").map(PathBuf::from),
    }
}

/// Probes live Windows Steam readiness via Toolhelp32 + Registry + access-denied-aware PID check.
///
/// Snapshots `steam.exe` processes before reading `HKCU\Software\Valve\Steam\ActiveProcess` and
/// double-verifies both process liveness and registry state when `Ready` is observed, eliminating
/// stale-ready false positives during Steam's shutdown window.
#[must_use]
pub fn probe_steam_readiness() -> SteamReadiness {
    let steam_procs: Vec<ProcessInfo> = find_processes_by_name(STEAM_EXE_NAME);
    let reg: SteamActiveProcessReg = read_steam_active_process();
    let initial: SteamReadiness =
        classify_steam_readiness(&reg, &steam_procs, is_process_alive_or_denied);
    if let SteamReadiness::Ready { pid, .. } = initial {
        let confirm_reg: SteamActiveProcessReg = read_steam_active_process();
        if !is_process_alive_or_denied(pid)
            || confirm_reg.pid != Some(pid)
            || confirm_reg.active_user.unwrap_or(0) == 0
        {
            let refreshed_procs: Vec<ProcessInfo> = find_processes_by_name(STEAM_EXE_NAME);
            return classify_steam_readiness(
                &confirm_reg,
                &refreshed_procs,
                is_process_alive_or_denied,
            );
        }
    }
    initial
}
