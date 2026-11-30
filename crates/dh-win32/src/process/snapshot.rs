//! Toolhelp32 running-process snapshot enumeration helpers.

use std::mem::{size_of, zeroed};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

use crate::consts::process::MAX_SNAPSHOT_PROCESSES;
use crate::error::decode_utf16_until_nul;
use crate::structs::process::{OwnedHandle, ProcessInfo};

/// Enumerates all running processes via `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)`.
#[must_use]
pub fn list_processes() -> Vec<ProcessInfo> {
    let mut results: Vec<ProcessInfo> = Vec::new();
    // SAFETY: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` takes a system process snapshot managed by `OwnedHandle`.
    let Ok(raw_snap): std::result::Result<HANDLE, windows::core::Error> =
        (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })
    else {
        return results;
    };
    let snap: OwnedHandle = OwnedHandle(raw_snap);
    if !snap.is_valid() {
        return results;
    }

    let Ok(entry_size): std::result::Result<u32, std::num::TryFromIntError> =
        u32::try_from(size_of::<PROCESSENTRY32W>())
    else {
        return results;
    };

    // SAFETY: `PROCESSENTRY32W` is a plain-old-data Win32 struct valid when zero-initialized with `dwSize` set.
    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = entry_size;

    // SAFETY: `snap.raw()` is a valid Toolhelp32 snapshot handle and `&raw mut entry` points to a properly sized `PROCESSENTRY32W`.
    if unsafe { Process32FirstW(snap.raw(), &raw mut entry) }.is_ok() {
        for _ in 0..MAX_SNAPSHOT_PROCESSES {
            let name: String = decode_utf16_until_nul(&entry.szExeFile);
            results.push(ProcessInfo {
                pid: entry.th32ProcessID,
                parent_pid: entry.th32ParentProcessID,
                name,
            });

            entry.dwSize = entry_size;
            // SAFETY: `snap.raw()` is valid and `&raw mut entry` points to a properly sized `PROCESSENTRY32W`.
            if unsafe { Process32NextW(snap.raw(), &raw mut entry) }.is_err() {
                break;
            }
        }
    }

    results
}

/// Finds running processes whose executable filename matches `exe_name` case-insensitively.
#[must_use]
pub fn find_processes_by_name(exe_name: &str) -> Vec<ProcessInfo> {
    list_processes()
        .into_iter()
        .filter(|p: &ProcessInfo| p.name.eq_ignore_ascii_case(exe_name))
        .collect()
}
