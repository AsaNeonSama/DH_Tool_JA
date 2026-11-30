//! Early pre-OEP single- and multi-DLL bootstrap injection via separated `RW`/`RX` remote pages.

mod remote_io;
mod stub_asm;

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use dh_win32::{read_remote_peb_and_oep, RemotePeEntry, SpawnedProcess};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Memory::{
    PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS,
};

pub use crate::consts::oep_inject::{
    MAX_DLL_PATH_UTF16_LEN, MAX_GADGET_PATH_UTF16_LEN, MAX_INJECT_DLLS, OEP_PATCH_LEN,
};
use crate::consts::oep_inject::{
    MULTI_STUB_HEADER_SIZE, OFFSET_MULTI_COMPLETED_COUNT, OFFSET_MULTI_LOADED_HANDLES,
    OFFSET_MULTI_STUB_FINISHED, REMOTE_PAGE_SIZE,
};
use crate::error::{InjectorError, Result};
use crate::structs::oep_inject::RemoteAllocation;
pub use crate::structs::oep_inject::{
    InjectedStubInfo, MultiDllStubHeader, MultiDllStubPayload, OepStubInjector, RemoteStubData,
    StubProgress,
};
use remote_io::{flush_remote_icache, protect_remote, read_remote_exact, write_remote_exact};
pub use remote_io::{parse_stub_progress_header, resolve_kernel32_apis};
pub use stub_asm::{
    assemble_multi_dll_oep_stub, assemble_oep_stub, build_multi_stub_data, build_stub_data,
    encode_abs_jmp_14,
};

impl InjectedStubInfo {
    /// Returns a zeroed placeholder `InjectedStubInfo` used for plain (non-injected) launches.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            pe_entry: RemotePeEntry {
                peb_address: 0,
                image_base: 0,
                entry_point_rva: 0,
                oep: 0,
            },
            oep: 0,
            data_page_addr: 0,
            data_page_size: 0,
            code_page_addr: 0,
            loaded_module_handle_addr: 0,
            loaded_handles_addr: 0,
            completed_count_addr: 0,
            stub_finished_addr: 0,
            dll_count: 0,
            original_oep_bytes: [0u8; OEP_PATCH_LEN],
        }
    }
}

/// Strategy trait for attaching one or more DLLs into a suspended x64 target process before `ResumeThread`.
pub trait ProcessInjector {
    /// Injects a single `gadget_dll_path` into the suspended `process` so it loads at process startup
    /// prior to UE4 `WinMain` execution.
    fn inject_suspended(
        &self,
        process: &SpawnedProcess,
        gadget_dll_path: &Path,
    ) -> Result<InjectedStubInfo>;

    /// Injects an ordered slice of DLL paths (`1..=MAX_INJECT_DLLS`) into the suspended `process`
    /// in one atomic pre-OEP bootstrap stub.
    fn inject_dlls_suspended(
        &self,
        process: &SpawnedProcess,
        dll_paths: &[PathBuf],
    ) -> Result<InjectedStubInfo> {
        match dll_paths {
            [single] => self.inject_suspended(process, single),
            [] => Err(InjectorError::Inject(
                "at least one DLL path is required for OEP injection".to_string(),
            )),
            _ => Err(InjectorError::Inject(
                "multi-DLL OEP injection is not supported by this ProcessInjector".to_string(),
            )),
        }
    }

    /// Reads the `HMODULE` returned by `LoadLibraryW` for the primary/last DLL slot (which is
    /// `gadget.dll` whenever Frida Gadget is active) from remote memory for diagnostics.
    fn read_loaded_module_handle(
        &self,
        process: &SpawnedProcess,
        info: &InjectedStubInfo,
    ) -> Option<u64>;

    /// Reads live multi-DLL OEP bootstrap progress (`completed_count`, `stub_finished`,
    /// and all `HMODULE` slots `0..info.dll_count`) from remote memory.
    fn read_stub_progress(
        &self,
        process: &SpawnedProcess,
        info: &InjectedStubInfo,
    ) -> Option<StubProgress> {
        let handle: u64 = self.read_loaded_module_handle(process, info)?;
        let done: bool = handle != 0;
        Some(StubProgress {
            completed_count: u32::from(done),
            stub_finished: done,
            loaded_handles: vec![handle],
        })
    }
}

/// Converts a raw `isize` process handle to a validated non-invalid Win32 `HANDLE`.
fn handle_from_raw(raw: isize) -> Option<HANDLE> {
    let handle: HANDLE = HANDLE(raw as *mut c_void);
    (!handle.is_invalid()).then_some(handle)
}

/// Best-effort rollback of `oep` back to `original_oep_bytes` when post-patch protection/flush fails.
fn best_effort_restore_oep(
    handle: HANDLE,
    oep: u64,
    original_oep_bytes: &[u8; OEP_PATCH_LEN],
    old_oep_prot: PAGE_PROTECTION_FLAGS,
) {
    if protect_remote(handle, oep, OEP_PATCH_LEN, PAGE_EXECUTE_READWRITE).is_ok() {
        let _ = write_remote_exact(handle, oep, original_oep_bytes);
        let _ = protect_remote(handle, oep, OEP_PATCH_LEN, old_oep_prot);
        let _ = flush_remote_icache(handle, oep, OEP_PATCH_LEN, "OEP rollback");
    }
}

impl ProcessInjector for OepStubInjector {
    /// Delegates single-DLL OEP injection to the multi-DLL bootstrap implementation.
    fn inject_suspended(
        &self,
        process: &SpawnedProcess,
        gadget_dll_path: &Path,
    ) -> Result<InjectedStubInfo> {
        let single: [PathBuf; 1] = [gadget_dll_path.to_path_buf()];
        self.inject_dlls_suspended(process, &single)
    }

    /// Installs the separated RW/RX multi-DLL OEP bootstrap stub into a suspended x64 target process.
    fn inject_dlls_suspended(
        &self,
        process: &SpawnedProcess,
        dll_paths: &[PathBuf],
    ) -> Result<InjectedStubInfo> {
        let raw_handle: isize = process.process_handle_raw();
        let handle: HANDLE = handle_from_raw(raw_handle)
            .ok_or_else(|| InjectorError::Inject("invalid process handle".to_string()))?;

        // 1. Locate remote OEP and back up original 14 bytes.
        let pe_entry: RemotePeEntry = read_remote_peb_and_oep(raw_handle)?;
        let oep: u64 = pe_entry.oep;
        let mut original_oep_bytes: [u8; OEP_PATCH_LEN] = [0u8; OEP_PATCH_LEN];
        read_remote_exact(handle, oep, &mut original_oep_bytes)?;

        // 2. Resolve kernel32!LoadLibraryW and kernel32!VirtualProtect (identical base across 64-bit processes).
        let (load_library_w, virtual_protect): (u64, u64) = resolve_kernel32_apis()?;

        // 3. Build remote multi-DLL data payload (validates count & UTF-16 path lengths before allocating).
        let payload: MultiDllStubPayload = build_multi_stub_data(
            oep,
            load_library_w,
            virtual_protect,
            original_oep_bytes,
            dll_paths,
        )?;

        // 4. Allocate separate RW data page(s) and RW->RX code page with RAII `VirtualFreeEx` cleanup.
        let data_alloc: RemoteAllocation =
            RemoteAllocation::alloc_rw_pages(handle, payload.alloc_size)?;
        let code_alloc: RemoteAllocation =
            RemoteAllocation::alloc_rw_pages(handle, REMOTE_PAGE_SIZE)?;

        let data_page_addr: u64 = data_alloc.addr();
        let code_page_addr: u64 = code_alloc.addr();

        // Single upper-bound check proves all field offsets within `MultiDllStubHeader` cannot wrap.
        let _: u64 = data_page_addr
            .checked_add(MULTI_STUB_HEADER_SIZE as u64)
            .ok_or_else(|| {
                InjectorError::Inject("remote stub header address overflow".to_string())
            })?;
        let loaded_handles_addr: u64 = data_page_addr + OFFSET_MULTI_LOADED_HANDLES as u64;
        let last_slot_offset: u64 = u64::from(payload.dll_count.saturating_sub(1)) * 8;
        let loaded_module_handle_addr: u64 = loaded_handles_addr + last_slot_offset;
        let completed_count_addr: u64 = data_page_addr + OFFSET_MULTI_COMPLETED_COUNT as u64;
        let stub_finished_addr: u64 = data_page_addr + OFFSET_MULTI_STUB_FINISHED as u64;

        // 5. Write MultiDllStubHeader + packed UTF-16LE paths into the RW data allocation.
        write_remote_exact(handle, data_page_addr, &payload.bytes)?;

        // 6. Assemble and write x64 bootstrap code into the code page, flip RW -> RX, flush icache.
        let stub_code: Vec<u8> = assemble_multi_dll_oep_stub(data_page_addr, oep)?;
        write_remote_exact(handle, code_page_addr, &stub_code)?;
        let _: PAGE_PROTECTION_FLAGS =
            protect_remote(handle, code_page_addr, REMOTE_PAGE_SIZE, PAGE_EXECUTE_READ)?;
        flush_remote_icache(handle, code_page_addr, stub_code.len(), "stub code page")?;

        // 7. Patch OEP with 14-byte indirect jump to code_page_addr, restore protection, flush icache.
        let oep_jump: [u8; OEP_PATCH_LEN] = encode_abs_jmp_14(code_page_addr);
        let old_oep_prot: PAGE_PROTECTION_FLAGS =
            protect_remote(handle, oep, OEP_PATCH_LEN, PAGE_EXECUTE_READWRITE)?;
        let write_res: Result<()> = write_remote_exact(handle, oep, &oep_jump);
        let restore_res: Result<PAGE_PROTECTION_FLAGS> =
            protect_remote(handle, oep, OEP_PATCH_LEN, old_oep_prot);

        if let Err(err) = write_res {
            let _ = restore_res;
            return Err(err);
        }
        if let Err(err) = restore_res {
            best_effort_restore_oep(handle, oep, &original_oep_bytes, old_oep_prot);
            return Err(err);
        }
        if let Err(err) = flush_remote_icache(handle, oep, OEP_PATCH_LEN, "OEP") {
            best_effort_restore_oep(handle, oep, &original_oep_bytes, old_oep_prot);
            return Err(err);
        }

        // Commit both remote allocations so Drop does not free pages now referenced by OEP.
        let committed_data_addr: u64 = data_alloc.into_raw();
        let committed_code_addr: u64 = code_alloc.into_raw();

        Ok(InjectedStubInfo {
            pe_entry,
            oep,
            data_page_addr: committed_data_addr,
            data_page_size: payload.alloc_size,
            code_page_addr: committed_code_addr,
            loaded_module_handle_addr,
            loaded_handles_addr,
            completed_count_addr,
            stub_finished_addr,
            dll_count: payload.dll_count,
            original_oep_bytes,
        })
    }

    /// Reads the final DLL slot's `HMODULE` written by the OEP stub in the target process.
    fn read_loaded_module_handle(
        &self,
        process: &SpawnedProcess,
        info: &InjectedStubInfo,
    ) -> Option<u64> {
        if info.loaded_module_handle_addr == 0 {
            return None;
        }
        let handle: HANDLE = handle_from_raw(process.process_handle_raw())?;
        let mut buf: [u8; 8] = [0u8; 8];
        read_remote_exact(handle, info.loaded_module_handle_addr, &mut buf).ok()?;
        Some(u64::from_le_bytes(buf))
    }

    /// Reads the full `MultiDllStubHeader` from remote memory and decodes live DLL load progress.
    fn read_stub_progress(
        &self,
        process: &SpawnedProcess,
        info: &InjectedStubInfo,
    ) -> Option<StubProgress> {
        let count_usize: usize = usize::try_from(info.dll_count).ok()?;
        if info.data_page_addr == 0 || count_usize == 0 || count_usize > MAX_INJECT_DLLS {
            return None;
        }
        let handle: HANDLE = handle_from_raw(process.process_handle_raw())?;
        let mut header_buf: [u8; MULTI_STUB_HEADER_SIZE] = [0u8; MULTI_STUB_HEADER_SIZE];
        read_remote_exact(handle, info.data_page_addr, &mut header_buf).ok()?;
        parse_stub_progress_header(&header_buf, info.dll_count)
    }
}
