//! Win64 ABI-compliant x64 OEP bootstrap stub assembly (`iced-x86`) and remote payload builders.

use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use iced_x86::code_asm::{
    ax, dword_ptr, eax, edi, edx, esi, ptr, qword_ptr, r10, r11, r8, r8d, r9, rax, rbp, rbx, rcx,
    rdi, rdx, rsi, rsp, word_ptr, CodeAssembler, CodeLabel,
};
use windows::Win32::System::Memory::PAGE_EXECUTE_READWRITE;

use crate::consts::oep_inject::{
    MAX_DLL_PATH_UTF16_LEN, MAX_GADGET_PATH_UTF16_LEN, MAX_INJECT_DLLS, MULTI_STUB_HEADER_SIZE,
    MULTI_STUB_SAVED_REGS_FRAME_OFFSET, OEP_PATCH_LEN, OEP_PATCH_LEN_U32,
    OFFSET_DLL_PATH_UTF16_I32, OFFSET_LOADED_MODULE_HANDLE_I32, OFFSET_LOAD_LIBRARY_W_I32,
    OFFSET_MULTI_COMPLETED_COUNT_I32, OFFSET_MULTI_DLL_COUNT_I32, OFFSET_MULTI_LOADED_HANDLES_I32,
    OFFSET_MULTI_LOAD_LIBRARY_W_I32, OFFSET_MULTI_OEP_I32, OFFSET_MULTI_OLD_PROTECT_I32,
    OFFSET_MULTI_ORIGINAL_OEP_BYTES_I32, OFFSET_MULTI_PATH_OFFSETS_I32,
    OFFSET_MULTI_STUB_FINISHED_I32, OFFSET_MULTI_TMP_PROTECT_I32, OFFSET_MULTI_VIRTUAL_PROTECT_I32,
    OFFSET_OEP_I32, OFFSET_OLD_PROTECT_I32, OFFSET_ORIGINAL_OEP_BYTES_I32, OFFSET_TMP_PROTECT_I32,
    OFFSET_VIRTUAL_PROTECT_I32, REMOTE_PAGE_SIZE, SINGLE_STUB_SAVED_REGS_FRAME_OFFSET,
    WIN64_SHADOW_SPACE_SIZE, X64_JMP_ABS_RIP0_PREFIX, X64_STACK_ALIGN_MASK,
};
use crate::error::{InjectorError, Result};
use crate::structs::oep_inject::{MultiDllStubHeader, MultiDllStubPayload, RemoteStubData};

/// Maps an `iced_x86` assembler error into an [`InjectorError::Inject`].
fn asm_res<T>(res: std::result::Result<T, iced_x86::IcedError>) -> Result<T> {
    res.map_err(|err: iced_x86::IcedError| {
        InjectorError::Inject(format!("failed to assemble x64 OEP stub: {err}"))
    })
}

/// Ensures target OEP and kernel32 API addresses are non-null before embedding in remote stub data.
fn validate_nonzero_stub_addrs(oep: u64, load_library_w: u64, virtual_protect: u64) -> Result<()> {
    if oep == 0 {
        return Err(InjectorError::Inject(
            "OEP address must not be null".to_string(),
        ));
    }
    if load_library_w == 0 {
        return Err(InjectorError::Inject(
            "LoadLibraryW address must not be null".to_string(),
        ));
    }
    if virtual_protect == 0 {
        return Err(InjectorError::Inject(
            "VirtualProtect address must not be null".to_string(),
        ));
    }
    Ok(())
}

/// Encodes `path` to NUL-terminated UTF-16LE, rejecting empty, interior-NUL, or overlong paths.
fn encode_validated_dll_path_utf16(
    path: &Path,
    max_utf16_len: usize,
    index: Option<usize>,
) -> Result<Vec<u16>> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0u16))
        .collect();

    let Some((_nul, content)): Option<(&u16, &[u16])> = wide.split_last() else {
        return Err(InjectorError::Inject(
            "DLL path encoding unexpectedly empty".to_string(),
        ));
    };

    if content.is_empty() {
        let msg: String = match index {
            Some(idx) => format!("DLL path at index {idx} must not be empty"),
            None => "gadget DLL path must not be empty".to_string(),
        };
        return Err(InjectorError::Inject(msg));
    }
    if content.contains(&0u16) {
        let msg: String = match index {
            Some(idx) => {
                format!("DLL path at index {idx} must not contain interior NUL characters")
            }
            None => "gadget DLL path must not contain interior NUL characters".to_string(),
        };
        return Err(InjectorError::Inject(msg));
    }
    if wide.len() > max_utf16_len {
        return Err(InjectorError::PathTooLong {
            path: path.to_path_buf(),
            len: wide.len(),
            max: max_utf16_len,
        });
    }
    Ok(wide)
}

/// Emits x64 instructions that unprotect OEP, restore its original 14 bytes, and restore protection.
fn emit_oep_restore_steps(
    a: &mut CodeAssembler,
    oep_off: i32,
    virtual_protect_off: i32,
    old_protect_off: i32,
    tmp_protect_off: i32,
    orig_oep_bytes_off: i32,
) -> Result<()> {
    // VirtualProtect((LPVOID)oep, 14, PAGE_EXECUTE_READWRITE, &data->old_protect);
    asm_res(a.mov(rcx, qword_ptr(rbx + oep_off)))?;
    asm_res(a.mov(edx, OEP_PATCH_LEN_U32))?;
    asm_res(a.mov(r8d, PAGE_EXECUTE_READWRITE.0))?;
    asm_res(a.lea(r9, ptr(rbx + old_protect_off)))?;
    asm_res(a.call(qword_ptr(rbx + virtual_protect_off)))?;

    // Restore original 14 bytes at OEP (8 + 4 + 2 bytes).
    asm_res(a.mov(rcx, qword_ptr(rbx + oep_off)))?;
    asm_res(a.mov(rax, qword_ptr(rbx + orig_oep_bytes_off)))?;
    asm_res(a.mov(qword_ptr(rcx), rax))?;
    asm_res(a.mov(eax, dword_ptr(rbx + (orig_oep_bytes_off + 8))))?;
    asm_res(a.mov(dword_ptr(rcx + 8), eax))?;
    asm_res(a.mov(ax, word_ptr(rbx + (orig_oep_bytes_off + 12))))?;
    asm_res(a.mov(word_ptr(rcx + 12), ax))?;

    // VirtualProtect((LPVOID)oep, 14, data->old_protect, &data->tmp_protect);
    asm_res(a.mov(rcx, qword_ptr(rbx + oep_off)))?;
    asm_res(a.mov(edx, OEP_PATCH_LEN_U32))?;
    asm_res(a.mov(r8d, dword_ptr(rbx + old_protect_off)))?;
    asm_res(a.lea(r9, ptr(rbx + tmp_protect_off)))?;
    asm_res(a.call(qword_ptr(rbx + virtual_protect_off)))?;
    Ok(())
}

/// Encodes a 14-byte x64 absolute indirect jump: `FF 25 00 00 00 00 <u64 target>`.
#[must_use]
pub fn encode_abs_jmp_14(target: u64) -> [u8; OEP_PATCH_LEN] {
    let mut bytes: [u8; OEP_PATCH_LEN] = [0u8; OEP_PATCH_LEN];
    bytes[..X64_JMP_ABS_RIP0_PREFIX.len()].copy_from_slice(&X64_JMP_ABS_RIP0_PREFIX);
    bytes[X64_JMP_ABS_RIP0_PREFIX.len()..].copy_from_slice(&target.to_le_bytes());
    bytes
}

/// Builds the remote `RemoteStubData` payload, validating that `gadget_dll_path` fits in
/// `MAX_GADGET_PATH_UTF16_LEN` UTF-16 code units (including NUL terminator).
pub fn build_stub_data(
    oep: u64,
    load_library_w: u64,
    virtual_protect: u64,
    original_oep_bytes: [u8; OEP_PATCH_LEN],
    gadget_dll_path: &Path,
) -> Result<RemoteStubData> {
    validate_nonzero_stub_addrs(oep, load_library_w, virtual_protect)?;
    let wide: Vec<u16> =
        encode_validated_dll_path_utf16(gadget_dll_path, MAX_GADGET_PATH_UTF16_LEN, None)?;

    let mut orig_padded: [u8; 16] = [0u8; 16];
    orig_padded[..OEP_PATCH_LEN].copy_from_slice(&original_oep_bytes);

    let mut path_buf: [u16; MAX_GADGET_PATH_UTF16_LEN] = [0u16; MAX_GADGET_PATH_UTF16_LEN];
    path_buf[..wide.len()].copy_from_slice(&wide);

    Ok(RemoteStubData {
        oep,
        load_library_w,
        virtual_protect,
        loaded_module_handle: 0,
        old_protect: 0,
        tmp_protect: 0,
        original_oep_bytes: orig_padded,
        _reserved: 0,
        dll_path_utf16: path_buf,
    })
}

/// Assembles the position-independent x64 OEP bootstrap stub obeying the Win64 ABI:
/// - Saves `rbp`, all volatile GP registers (`rax, rcx, rdx, r8, r9, r10, r11`), and `rbx`.
/// - Guarantees 16-byte stack alignment (`and rsp, -16`) + 32-byte Win64 shadow space (`sub rsp, 0x20`).
/// - Calls `LoadLibraryW(&data->dll_path_utf16)` and stores the returned `HMODULE` in
///   `data->loaded_module_handle`.
/// - Calls `VirtualProtect(oep, 14, PAGE_EXECUTE_READWRITE, &data->old_protect)`, restores the
///   original 14 bytes at `oep`, and calls `VirtualProtect(oep, 14, data->old_protect, &data->tmp_protect)`.
/// - Restores all saved registers and the original stack pointer, then transfers control to `oep`
///   via a register-free 14-byte `jmp qword ptr [rip+0]` (`FF 25 00 00 00 00 <oep>`).
pub fn assemble_oep_stub(data_page_addr: u64, oep_addr: u64) -> Result<Vec<u8>> {
    if data_page_addr == 0 || oep_addr == 0 {
        return Err(InjectorError::Inject(
            "stub data_page_addr and oep_addr must be non-null".to_string(),
        ));
    }
    let mut a: CodeAssembler = asm_res(CodeAssembler::new(64))?;

    // Prologue: establish frame pointer so dynamic stack alignment restores exact entry RSP.
    asm_res(a.push(rbp))?;
    asm_res(a.mov(rbp, rsp))?;
    asm_res(a.push(rax))?;
    asm_res(a.push(rcx))?;
    asm_res(a.push(rdx))?;
    asm_res(a.push(r8))?;
    asm_res(a.push(r9))?;
    asm_res(a.push(r10))?;
    asm_res(a.push(r11))?;
    asm_res(a.push(rbx))?;

    // Align RSP down to a 16-byte boundary and reserve 32-byte Win64 shadow space.
    asm_res(a.and(rsp, X64_STACK_ALIGN_MASK))?;
    asm_res(a.sub(rsp, WIN64_SHADOW_SPACE_SIZE))?;

    // rbx = remote RemoteStubData base (non-volatile across Win64 calls).
    asm_res(a.mov(rbx, data_page_addr))?;

    // 1) HMODULE h = LoadLibraryW(&data->dll_path_utf16[0]);
    asm_res(a.lea(rcx, ptr(rbx + OFFSET_DLL_PATH_UTF16_I32)))?;
    asm_res(a.call(qword_ptr(rbx + OFFSET_LOAD_LIBRARY_W_I32)))?;
    asm_res(a.mov(qword_ptr(rbx + OFFSET_LOADED_MODULE_HANDLE_I32), rax))?;

    // 2..4) Restore original 14 OEP bytes and page protection.
    emit_oep_restore_steps(
        &mut a,
        OFFSET_OEP_I32,
        OFFSET_VIRTUAL_PROTECT_I32,
        OFFSET_OLD_PROTECT_I32,
        OFFSET_TMP_PROTECT_I32,
        OFFSET_ORIGINAL_OEP_BYTES_I32,
    )?;

    // 5) Epilogue: restore stack pointer to saved rbx slot ([rbp - 8*8]) and pop all registers.
    asm_res(a.lea(rsp, ptr(rbp - SINGLE_STUB_SAVED_REGS_FRAME_OFFSET)))?;
    asm_res(a.pop(rbx))?;
    asm_res(a.pop(r11))?;
    asm_res(a.pop(r10))?;
    asm_res(a.pop(r9))?;
    asm_res(a.pop(r8))?;
    asm_res(a.pop(rdx))?;
    asm_res(a.pop(rcx))?;
    asm_res(a.pop(rax))?;
    asm_res(a.pop(rbp))?;

    let mut code: Vec<u8> = asm_res(a.assemble(0))?;

    // 6) Register-free 14-byte absolute indirect jump back to restored OEP.
    code.extend_from_slice(&encode_abs_jmp_14(oep_addr));

    if code.len() > REMOTE_PAGE_SIZE {
        return Err(InjectorError::Inject(format!(
            "assembled OEP stub ({} bytes) exceeds remote page size ({REMOTE_PAGE_SIZE})",
            code.len()
        )));
    }
    Ok(code)
}

/// Builds the serialized remote `RW` data payload for multi-DLL OEP injection:
/// `[MultiDllStubHeader][packed 4-byte-aligned NUL-terminated UTF-16LE DLL paths...]`.
///
/// Validates non-empty list, bounded DLL count (`1..=MAX_INJECT_DLLS`), non-empty paths,
/// no interior NULs, and UTF-16 length `<= MAX_DLL_PATH_UTF16_LEN` for every DLL.
pub fn build_multi_stub_data(
    oep: u64,
    load_library_w: u64,
    virtual_protect: u64,
    original_oep_bytes: [u8; OEP_PATCH_LEN],
    dll_paths: &[PathBuf],
) -> Result<MultiDllStubPayload> {
    validate_nonzero_stub_addrs(oep, load_library_w, virtual_protect)?;
    if dll_paths.is_empty() {
        return Err(InjectorError::Inject(
            "at least one DLL path is required for OEP injection".to_string(),
        ));
    }
    if dll_paths.len() > MAX_INJECT_DLLS {
        return Err(InjectorError::TooManyDlls {
            count: dll_paths.len(),
            max: MAX_INJECT_DLLS,
        });
    }

    let mut orig_padded: [u8; 16] = [0u8; 16];
    orig_padded[..OEP_PATCH_LEN].copy_from_slice(&original_oep_bytes);

    let dll_count_u32: u32 =
        u32::try_from(dll_paths.len()).map_err(|_: std::num::TryFromIntError| {
            InjectorError::TooManyDlls {
                count: dll_paths.len(),
                max: MAX_INJECT_DLLS,
            }
        })?;

    let mut path_offsets: [u32; MAX_INJECT_DLLS] = [0u32; MAX_INJECT_DLLS];
    let mut string_table: Vec<u8> = Vec::with_capacity(dll_paths.len().saturating_mul(256));

    for (idx, path) in dll_paths.iter().enumerate() {
        let wide: Vec<u16> =
            encode_validated_dll_path_utf16(path, MAX_DLL_PATH_UTF16_LEN, Some(idx))?;

        // Keep every UTF-16LE string entry 4-byte aligned.
        while !string_table.len().is_multiple_of(4) {
            string_table.push(0u8);
        }

        let offset_usize: usize = MULTI_STUB_HEADER_SIZE
            .checked_add(string_table.len())
            .ok_or_else(|| InjectorError::Inject("remote stub data size overflow".to_string()))?;
        let offset_u32: u32 =
            u32::try_from(offset_usize).map_err(|_: std::num::TryFromIntError| {
                InjectorError::Inject("remote stub path offset exceeds u32".to_string())
            })?;
        if let Some(slot) = path_offsets.get_mut(idx) {
            *slot = offset_u32;
        }

        for unit in wide {
            string_table.extend_from_slice(&unit.to_le_bytes());
        }
    }

    let header: MultiDllStubHeader = MultiDllStubHeader {
        oep,
        load_library_w,
        virtual_protect,
        dll_count: dll_count_u32,
        completed_count: 0,
        old_protect: 0,
        tmp_protect: 0,
        original_oep_bytes: orig_padded,
        stub_finished: 0,
        _reserved: 0,
        path_offsets,
        loaded_handles: [0u64; MAX_INJECT_DLLS],
    };

    let total_len: usize = MULTI_STUB_HEADER_SIZE
        .checked_add(string_table.len())
        .ok_or_else(|| InjectorError::Inject("remote stub payload length overflow".to_string()))?;
    let mut bytes: Vec<u8> = Vec::with_capacity(total_len);
    // SAFETY: `MultiDllStubHeader` is `#[repr(C)]`, fully initialized, and has zero padding bytes
    // (verified by compile-time layout assertions in `consts::oep_inject`).
    let header_bytes: &[u8] = unsafe {
        std::slice::from_raw_parts(
            (&raw const header).cast::<u8>(),
            size_of::<MultiDllStubHeader>(),
        )
    };
    bytes.extend_from_slice(header_bytes);
    bytes.extend_from_slice(&string_table);

    let pages: usize = bytes.len().div_ceil(REMOTE_PAGE_SIZE).max(1);
    let alloc_size: usize = pages
        .checked_mul(REMOTE_PAGE_SIZE)
        .ok_or_else(|| InjectorError::Inject("remote data allocation size overflow".to_string()))?;

    Ok(MultiDllStubPayload {
        bytes,
        alloc_size,
        dll_count: dll_count_u32,
    })
}

/// Assembles the position-independent x64 multi-DLL OEP bootstrap stub obeying the Win64 ABI:
/// - Saves `rbp`, all volatile GP registers (`rax, rcx, rdx, r8, r9, r10, r11`), and callee-saved
///   scratch registers (`rbx, rsi, rdi`).
/// - Guarantees 16-byte stack alignment (`and rsp, -16`) + 32-byte Win64 shadow space (`sub rsp, 0x20`).
/// - Loops `i = 0 .. header->dll_count`, calling `LoadLibraryW(data_page_addr + header->path_offsets[i])`,
///   storing each returned `HMODULE` into `header->loaded_handles[i]`, and incrementing
///   `header->completed_count`.
/// - Calls `VirtualProtect(oep, 14, PAGE_EXECUTE_READWRITE, &header->old_protect)`, restores the
///   original 14 OEP bytes, restores original protection, and sets `header->stub_finished = 1`.
/// - Restores all saved registers and entry `RSP`, then transfers control to `oep` via a register-free
///   14-byte `jmp qword ptr [rip+0]` (`FF 25 00 00 00 00 <oep>`).
pub fn assemble_multi_dll_oep_stub(data_page_addr: u64, oep_addr: u64) -> Result<Vec<u8>> {
    if data_page_addr == 0 || oep_addr == 0 {
        return Err(InjectorError::Inject(
            "multi-DLL stub data_page_addr and oep_addr must be non-null".to_string(),
        ));
    }
    let mut a: CodeAssembler = asm_res(CodeAssembler::new(64))?;

    // Prologue: save rbp + 10 GP registers (0x50 bytes below rbp).
    asm_res(a.push(rbp))?;
    asm_res(a.mov(rbp, rsp))?;
    asm_res(a.push(rax))?;
    asm_res(a.push(rcx))?;
    asm_res(a.push(rdx))?;
    asm_res(a.push(r8))?;
    asm_res(a.push(r9))?;
    asm_res(a.push(r10))?;
    asm_res(a.push(r11))?;
    asm_res(a.push(rbx))?;
    asm_res(a.push(rsi))?;
    asm_res(a.push(rdi))?;

    // Align RSP down to a 16-byte boundary and reserve 32-byte Win64 shadow space.
    asm_res(a.and(rsp, X64_STACK_ALIGN_MASK))?;
    asm_res(a.sub(rsp, WIN64_SHADOW_SPACE_SIZE))?;

    // Non-volatile state across LoadLibraryW calls:
    // rbx = data_page_addr, rsi = loop index i, rdi = dll_count.
    asm_res(a.mov(rbx, data_page_addr))?;
    asm_res(a.xor(esi, esi))?;
    asm_res(a.mov(edi, dword_ptr(rbx + OFFSET_MULTI_DLL_COUNT_I32)))?;

    let mut loop_start: CodeLabel = a.create_label();
    let mut loop_done: CodeLabel = a.create_label();

    // 1) For i in 0..dll_count: loaded_handles[i] = LoadLibraryW(data + path_offsets[i]);
    asm_res(a.set_label(&mut loop_start))?;
    asm_res(a.cmp(rsi, rdi))?;
    asm_res(a.jae(loop_done))?;

    asm_res(a.mov(
        eax,
        dword_ptr(rbx + rsi * 4 + OFFSET_MULTI_PATH_OFFSETS_I32),
    ))?;
    asm_res(a.lea(rcx, ptr(rbx + rax)))?;
    asm_res(a.call(qword_ptr(rbx + OFFSET_MULTI_LOAD_LIBRARY_W_I32)))?;
    asm_res(a.mov(
        qword_ptr(rbx + rsi * 8 + OFFSET_MULTI_LOADED_HANDLES_I32),
        rax,
    ))?;
    asm_res(a.inc(rsi))?;
    asm_res(a.mov(dword_ptr(rbx + OFFSET_MULTI_COMPLETED_COUNT_I32), esi))?;
    asm_res(a.jmp(loop_start))?;

    asm_res(a.set_label(&mut loop_done))?;

    // 2..4) Restore original 14 OEP bytes and page protection.
    emit_oep_restore_steps(
        &mut a,
        OFFSET_MULTI_OEP_I32,
        OFFSET_MULTI_VIRTUAL_PROTECT_I32,
        OFFSET_MULTI_OLD_PROTECT_I32,
        OFFSET_MULTI_TMP_PROTECT_I32,
        OFFSET_MULTI_ORIGINAL_OEP_BYTES_I32,
    )?;

    // 5) Signal bootstrap completion after OEP restoration.
    asm_res(a.mov(dword_ptr(rbx + OFFSET_MULTI_STUB_FINISHED_I32), 1u32))?;

    // 6) Epilogue: restore RSP to saved rdi slot ([rbp - 0x50]) and pop all registers.
    asm_res(a.lea(rsp, ptr(rbp - MULTI_STUB_SAVED_REGS_FRAME_OFFSET)))?;
    asm_res(a.pop(rdi))?;
    asm_res(a.pop(rsi))?;
    asm_res(a.pop(rbx))?;
    asm_res(a.pop(r11))?;
    asm_res(a.pop(r10))?;
    asm_res(a.pop(r9))?;
    asm_res(a.pop(r8))?;
    asm_res(a.pop(rdx))?;
    asm_res(a.pop(rcx))?;
    asm_res(a.pop(rax))?;
    asm_res(a.pop(rbp))?;

    let mut code: Vec<u8> = asm_res(a.assemble(0))?;

    // 7) Register-free 14-byte absolute indirect jump back to restored OEP.
    code.extend_from_slice(&encode_abs_jmp_14(oep_addr));

    if code.len() > REMOTE_PAGE_SIZE {
        return Err(InjectorError::Inject(format!(
            "assembled multi-DLL OEP stub ({} bytes) exceeds remote page size ({REMOTE_PAGE_SIZE})",
            code.len()
        )));
    }
    Ok(code)
}
