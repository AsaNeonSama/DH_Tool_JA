//! Remote OEP bootstrap stub data layouts, progress snapshots, and RAII allocation structs.

use dh_win32::RemotePeEntry;
use windows::Win32::Foundation::HANDLE;

use crate::consts::oep_inject::{MAX_GADGET_PATH_UTF16_LEN, MAX_INJECT_DLLS, OEP_PATCH_LEN};

/// Legacy single-DLL remote data page layout (`PAGE_READWRITE`) kept for backwards compatibility.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct RemoteStubData {
    /// Target executable's Original Entry Point virtual address.
    pub oep: u64,
    /// Remote address of `kernel32!LoadLibraryW`.
    pub load_library_w: u64,
    /// Remote address of `kernel32!VirtualProtect`.
    pub virtual_protect: u64,
    /// `HMODULE` written by the stub after calling `LoadLibraryW` (`0` if failed or pending).
    pub loaded_module_handle: u64,
    /// Scratch slot storing previous OEP page protection from the first `VirtualProtect`.
    pub old_protect: u32,
    /// Scratch slot storing temporary page protection from the second `VirtualProtect`.
    pub tmp_protect: u32,
    /// Backup of the original 14 OEP bytes (zero-padded to 16 bytes for alignment).
    pub original_oep_bytes: [u8; 16],
    /// Reserved alignment padding keeping `dll_path_utf16` at offset `0x40`.
    pub(crate) _reserved: u64,
    /// NUL-terminated UTF-16LE DLL path passed to `LoadLibraryW`.
    pub dll_path_utf16: [u16; MAX_GADGET_PATH_UTF16_LEN],
}

/// Multi-DLL remote data header (`PAGE_READWRITE`) read and updated by the OEP bootstrap stub.
/// Packed NUL-terminated UTF-16LE DLL paths follow immediately after this header in remote memory
/// at the byte offsets recorded in `path_offsets[0..dll_count]`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MultiDllStubHeader {
    /// Target executable's Original Entry Point virtual address.
    pub oep: u64,
    /// Remote address of `kernel32!LoadLibraryW`.
    pub load_library_w: u64,
    /// Remote address of `kernel32!VirtualProtect`.
    pub virtual_protect: u64,
    /// Total number of DLL entries to load (`1..=MAX_INJECT_DLLS`).
    pub dll_count: u32,
    /// Number of `LoadLibraryW` calls completed so far by the stub.
    pub completed_count: u32,
    /// Scratch slot storing previous OEP page protection from the first `VirtualProtect`.
    pub old_protect: u32,
    /// Scratch slot storing temporary page protection from the second `VirtualProtect`.
    pub tmp_protect: u32,
    /// Backup of the original 14 OEP bytes (zero-padded to 16 bytes for alignment).
    pub original_oep_bytes: [u8; 16],
    /// Non-zero once all DLLs have loaded and the original 14 OEP bytes have been restored.
    pub stub_finished: u32,
    /// Explicit 4-byte padding keeping `path_offsets` at offset `0x40` with zero implicit padding.
    pub(crate) _reserved: u32,
    /// Byte offsets from the start of the remote data allocation to each packed UTF-16LE DLL path.
    pub path_offsets: [u32; MAX_INJECT_DLLS],
    /// Remote `HMODULE` handles returned by `LoadLibraryW` for each slot `0..dll_count`.
    pub loaded_handles: [u64; MAX_INJECT_DLLS],
}

/// Serialized remote `RW` data payload for multi-DLL OEP injection:
/// `[MultiDllStubHeader][packed UTF-16LE DLL paths...]`, with `alloc_size` rounded up to pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiDllStubPayload {
    /// Complete byte image copied to the remote `PAGE_READWRITE` allocation.
    pub bytes: Vec<u8>,
    /// Page-aligned byte size to pass to `VirtualAllocEx`.
    pub alloc_size: usize,
    /// Number of packed DLL paths (`1..=MAX_INJECT_DLLS`).
    pub dll_count: u32,
}

/// Snapshot of live multi-DLL OEP bootstrap progress inspected from remote memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubProgress {
    /// Number of `LoadLibraryW` calls completed by the stub so far.
    pub completed_count: u32,
    /// `true` once OEP bytes have been restored and the stub is jumping back to OEP.
    pub stub_finished: bool,
    /// Observed remote `HMODULE` values for slots `0..dll_count` (`0` = pending or failed).
    pub loaded_handles: Vec<u64>,
}

/// Metadata describing the remote OEP bootstrap pages installed into a suspended process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InjectedStubInfo {
    /// Parsed remote PEB and PE32+ entry metadata.
    pub pe_entry: RemotePeEntry,
    /// Target executable Original Entry Point virtual address.
    pub oep: u64,
    /// Remote base address of the `PAGE_READWRITE` stub data allocation.
    pub data_page_addr: u64,
    /// Byte size of the remote `PAGE_READWRITE` allocation.
    pub data_page_size: usize,
    /// Remote base address of the `PAGE_EXECUTE_READ` stub machine-code page.
    pub code_page_addr: u64,
    /// Remote address of the last DLL slot's `HMODULE` (`gadget.dll` when JS MODs are active).
    pub loaded_module_handle_addr: u64,
    /// Remote base address of `MultiDllStubHeader::loaded_handles`.
    pub loaded_handles_addr: u64,
    /// Remote address of `MultiDllStubHeader::completed_count`.
    pub completed_count_addr: u64,
    /// Remote address of `MultiDllStubHeader::stub_finished`.
    pub stub_finished_addr: u64,
    /// Total number of DLLs scheduled in the remote bootstrap stub.
    pub dll_count: u32,
    /// Exact original 14 machine-code bytes overwritten at `oep`.
    pub original_oep_bytes: [u8; OEP_PATCH_LEN],
}

/// RAII guard for a remote `VirtualAllocEx` region that releases via `VirtualFreeEx` on drop
/// unless explicitly committed via [`RemoteAllocation::into_raw`].
pub(crate) struct RemoteAllocation {
    /// Non-owning remote process handle valid for the lifetime of the injection call.
    pub(crate) handle: HANDLE,
    /// Remote base address (`0` once disarmed/released).
    pub(crate) addr: u64,
}

/// Default pure-Rust OEP bootstrap stub injector:
/// - Reads remote PEB + PE32+ headers to locate `OEP` and backs up its first 14 bytes.
/// - Allocates separate `PAGE_READWRITE` data and `PAGE_EXECUTE_READ` code pages (no persistent `RWX`).
/// - Patches `OEP` with a 14-byte indirect jump to the stub, which calls `LoadLibraryW` in order for
///   each configured DLL (and optional `gadget.dll`) after Loader Lock release, records every returned
///   `HMODULE`, restores the original 14 OEP bytes and page protection, and jumps seamlessly back to `OEP`.
#[derive(Debug, Default, Clone, Copy)]
pub struct OepStubInjector;
