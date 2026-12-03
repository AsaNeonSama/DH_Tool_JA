//! Process enumeration, PEB/OEP metadata, spawn configuration, and RAII handle structs.

use std::ffi::c_void;

use windows::Win32::Foundation::HANDLE;

/// Process entry returned by Toolhelp32 process enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    /// OS process identifier (PID).
    pub pid: u32,
    /// Parent OS process identifier.
    pub parent_pid: u32,
    /// Executable filename (without directory path) from `PROCESSENTRY32W::szExeFile`.
    pub name: String,
}

/// Entry-point metadata resolved from a remote x64 process's PEB and PE headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemotePeEntry {
    /// Remote virtual address of the process's `PEB`.
    pub peb_address: u64,
    /// Loaded base address (`PEB.ImageBaseAddress`) of the main executable image.
    pub image_base: u64,
    /// Relative virtual address (`OptionalHeader.AddressOfEntryPoint`) of the entry point.
    pub entry_point_rva: u32,
    /// Absolute remote Original Entry Point address (`image_base + entry_point_rva`).
    pub oep: u64,
}

/// Options controlling Win32 process creation flags and child environment for
/// [`crate::process::spawn_suspended`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnOptions {
    /// When `true`, passes `CREATE_NEW_CONSOLE` so console executables (e.g. UE4 dedicated server
    /// with `-log`) receive a fresh detached console window.
    /// When `false`, spawns with `CREATE_SUSPENDED` only so GUI applications (e.g.
    /// `DreadHunger-Win64-Shipping.exe`) launch without popping up a blank console window.
    pub create_console: bool,
    /// Optional per-child environment variable overrides (`(key, value)`) merged case-insensitively
    /// over the inherited environment via `CREATE_UNICODE_ENVIRONMENT` without mutating the parent.
    pub env_overrides: Vec<(String, String)>,
}

/// Internal RAII owner for Win32 kernel handles closed via `CloseHandle`.
#[derive(Debug)]
pub(crate) struct OwnedHandle(pub(crate) HANDLE);

/// RAII handle owner for a child process spawned via `spawn_suspended`.
///
/// Field declaration order ensures `thread_handle` is closed before `process_handle` on drop.
#[derive(Debug)]
pub struct SpawnedProcess {
    /// Owned handle to the spawned process's suspended primary thread.
    pub(crate) thread_handle: OwnedHandle,
    /// Owned handle to the spawned child process.
    pub(crate) process_handle: OwnedHandle,
    /// OS process identifier (PID) of the spawned child process.
    pub(crate) pid: u32,
}

/// Native x64 `PROCESS_BASIC_INFORMATION` layout returned by `NtQueryInformationProcess`.
#[repr(C)]
#[derive(Default)]
pub struct ProcessBasicInformation {
    /// Process exit status (`NTSTATUS`, `STATUS_PENDING` while running).
    pub exit_status: i32,
    /// Explicit 4-byte alignment padding before `peb_base_address` on x64.
    pub(crate) _pad0: u32,
    /// Remote virtual address of the target process's `PEB`.
    pub peb_base_address: u64,
    /// Process processor affinity mask.
    pub affinity_mask: usize,
    /// Base scheduling priority (`KPRIORITY`).
    pub base_priority: i32,
    /// Explicit 4-byte alignment padding before `unique_process_id` on x64.
    pub(crate) _pad1: u32,
    /// Process identifier (`HANDLE`-sized `ULONG_PTR`).
    pub unique_process_id: usize,
    /// Parent process identifier (`HANDLE`-sized `ULONG_PTR`).
    pub inherited_from_unique_process_id: usize,
}

/// RAII guard balancing a thread-local `CoInitializeEx` call with `CoUninitialize` on drop.
pub(crate) struct ComApartmentGuard {
    /// `true` when `CoInitializeEx` succeeded (`S_OK` or `S_FALSE`) and must be balanced.
    pub(crate) initialized: bool,
}

/// Function pointer signature for `ntdll!NtQueryInformationProcess`.
pub(crate) type NtQueryInformationProcessFn = unsafe extern "system" fn(
    process_handle: HANDLE,
    process_information_class: u32,
    process_information: *mut c_void,
    process_information_length: u32,
    return_length: *mut u32,
) -> i32;
