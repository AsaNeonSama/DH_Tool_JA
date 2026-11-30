//! x64 OEP bootstrap stub ABI, page-sizing, and `#[repr(C)]` struct field offset constants.

use std::mem::size_of;

use crate::structs::oep_inject::{MultiDllStubHeader, RemoteStubData};

/// Size of the x64 absolute indirect jump (`FF 25 00 00 00 00 <u64 target>`) patched at OEP.
pub const OEP_PATCH_LEN: usize = 14;
/// `u32` representation of [`OEP_PATCH_LEN`] passed to `VirtualProtect` inside the x64 stub.
pub(crate) const OEP_PATCH_LEN_U32: u32 = 14;

/// x64 opcode prefix for `jmp qword ptr [rip + 0]` (`FF 25 00 00 00 00`), followed by a 64-bit target.
pub(crate) const X64_JMP_ABS_RIP0_PREFIX: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
/// Bitmask aligning RSP downward to a 16-byte boundary per Win64 ABI.
pub(crate) const X64_STACK_ALIGN_MASK: i32 = -16;
/// Mandatory 32-byte Win64 home/shadow space reserved before calling Win32 APIs.
pub(crate) const WIN64_SHADOW_SPACE_SIZE: i32 = 0x20;
/// Stack frame byte offset from RBP to the last saved register in the single-DLL OEP stub.
pub(crate) const SINGLE_STUB_SAVED_REGS_FRAME_OFFSET: i32 = 0x40;

/// Remote allocation granularity for separated Data (`RW`) and Code (`RX`) pages.
pub const REMOTE_PAGE_SIZE: usize = 4096;

/// Maximum UTF-16 code units (including NUL terminator) allowed for a single DLL path
/// inside the remote stub data region.
pub const MAX_GADGET_PATH_UTF16_LEN: usize = 1024;

/// Alias of [`MAX_GADGET_PATH_UTF16_LEN`] for multi-DLL OEP injection paths.
pub const MAX_DLL_PATH_UTF16_LEN: usize = MAX_GADGET_PATH_UTF16_LEN;

/// Maximum number of DLLs that can be loaded in one atomic pre-OEP bootstrap
/// (when JS MODs are active, `gadget.dll` occupies 1 slot -> up to 31 user DLLs).
pub const MAX_INJECT_DLLS: usize = 32;

/// Byte offset of `RemoteStubData::oep`.
pub const OFFSET_OEP: usize = std::mem::offset_of!(RemoteStubData, oep);
/// Byte offset of `RemoteStubData::load_library_w`.
pub const OFFSET_LOAD_LIBRARY_W: usize = std::mem::offset_of!(RemoteStubData, load_library_w);
/// Byte offset of `RemoteStubData::virtual_protect`.
pub const OFFSET_VIRTUAL_PROTECT: usize = std::mem::offset_of!(RemoteStubData, virtual_protect);
/// Byte offset of `RemoteStubData::loaded_module_handle`.
pub const OFFSET_LOADED_MODULE_HANDLE: usize =
    std::mem::offset_of!(RemoteStubData, loaded_module_handle);
/// Byte offset of `RemoteStubData::old_protect`.
pub const OFFSET_OLD_PROTECT: usize = std::mem::offset_of!(RemoteStubData, old_protect);
/// Byte offset of `RemoteStubData::tmp_protect`.
pub const OFFSET_TMP_PROTECT: usize = std::mem::offset_of!(RemoteStubData, tmp_protect);
/// Byte offset of `RemoteStubData::original_oep_bytes`.
pub const OFFSET_ORIGINAL_OEP_BYTES: usize =
    std::mem::offset_of!(RemoteStubData, original_oep_bytes);
/// Byte offset of `RemoteStubData::dll_path_utf16`.
pub const OFFSET_DLL_PATH_UTF16: usize = std::mem::offset_of!(RemoteStubData, dll_path_utf16);

/// Signed displacement for `RemoteStubData::oep` used by `iced_x86`.
pub(crate) const OFFSET_OEP_I32: i32 = 0x00;
/// Signed displacement for `RemoteStubData::load_library_w` used by `iced_x86`.
pub(crate) const OFFSET_LOAD_LIBRARY_W_I32: i32 = 0x08;
/// Signed displacement for `RemoteStubData::virtual_protect` used by `iced_x86`.
pub(crate) const OFFSET_VIRTUAL_PROTECT_I32: i32 = 0x10;
/// Signed displacement for `RemoteStubData::loaded_module_handle` used by `iced_x86`.
pub(crate) const OFFSET_LOADED_MODULE_HANDLE_I32: i32 = 0x18;
/// Signed displacement for `RemoteStubData::old_protect` used by `iced_x86`.
pub(crate) const OFFSET_OLD_PROTECT_I32: i32 = 0x20;
/// Signed displacement for `RemoteStubData::tmp_protect` used by `iced_x86`.
pub(crate) const OFFSET_TMP_PROTECT_I32: i32 = 0x24;
/// Signed displacement for `RemoteStubData::original_oep_bytes` used by `iced_x86`.
pub(crate) const OFFSET_ORIGINAL_OEP_BYTES_I32: i32 = 0x28;
/// Signed displacement for `RemoteStubData::dll_path_utf16` used by `iced_x86`.
pub(crate) const OFFSET_DLL_PATH_UTF16_I32: i32 = 0x40;

/// Byte offset of `MultiDllStubHeader::oep`.
pub const OFFSET_MULTI_OEP: usize = std::mem::offset_of!(MultiDllStubHeader, oep);
/// Byte offset of `MultiDllStubHeader::load_library_w`.
pub const OFFSET_MULTI_LOAD_LIBRARY_W: usize =
    std::mem::offset_of!(MultiDllStubHeader, load_library_w);
/// Byte offset of `MultiDllStubHeader::virtual_protect`.
pub const OFFSET_MULTI_VIRTUAL_PROTECT: usize =
    std::mem::offset_of!(MultiDllStubHeader, virtual_protect);
/// Byte offset of `MultiDllStubHeader::dll_count`.
pub const OFFSET_MULTI_DLL_COUNT: usize = std::mem::offset_of!(MultiDllStubHeader, dll_count);
/// Byte offset of `MultiDllStubHeader::completed_count`.
pub const OFFSET_MULTI_COMPLETED_COUNT: usize =
    std::mem::offset_of!(MultiDllStubHeader, completed_count);
/// Byte offset of `MultiDllStubHeader::old_protect`.
pub const OFFSET_MULTI_OLD_PROTECT: usize = std::mem::offset_of!(MultiDllStubHeader, old_protect);
/// Byte offset of `MultiDllStubHeader::tmp_protect`.
pub const OFFSET_MULTI_TMP_PROTECT: usize = std::mem::offset_of!(MultiDllStubHeader, tmp_protect);
/// Byte offset of `MultiDllStubHeader::original_oep_bytes`.
pub const OFFSET_MULTI_ORIGINAL_OEP_BYTES: usize =
    std::mem::offset_of!(MultiDllStubHeader, original_oep_bytes);
/// Byte offset of `MultiDllStubHeader::stub_finished`.
pub const OFFSET_MULTI_STUB_FINISHED: usize =
    std::mem::offset_of!(MultiDllStubHeader, stub_finished);
/// Byte offset of `MultiDllStubHeader::path_offsets`.
pub const OFFSET_MULTI_PATH_OFFSETS: usize = std::mem::offset_of!(MultiDllStubHeader, path_offsets);
/// Byte offset of `MultiDllStubHeader::loaded_handles`.
pub const OFFSET_MULTI_LOADED_HANDLES: usize =
    std::mem::offset_of!(MultiDllStubHeader, loaded_handles);
/// Exact fixed byte size of [`MultiDllStubHeader`] (`0x1C0`).
pub const MULTI_STUB_HEADER_SIZE: usize = size_of::<MultiDllStubHeader>();

/// Signed displacement for `MultiDllStubHeader::oep` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_OEP_I32: i32 = 0x00;
/// Signed displacement for `MultiDllStubHeader::load_library_w` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_LOAD_LIBRARY_W_I32: i32 = 0x08;
/// Signed displacement for `MultiDllStubHeader::virtual_protect` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_VIRTUAL_PROTECT_I32: i32 = 0x10;
/// Signed displacement for `MultiDllStubHeader::dll_count` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_DLL_COUNT_I32: i32 = 0x18;
/// Signed displacement for `MultiDllStubHeader::completed_count` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_COMPLETED_COUNT_I32: i32 = 0x1C;
/// Signed displacement for `MultiDllStubHeader::old_protect` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_OLD_PROTECT_I32: i32 = 0x20;
/// Signed displacement for `MultiDllStubHeader::tmp_protect` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_TMP_PROTECT_I32: i32 = 0x24;
/// Signed displacement for `MultiDllStubHeader::original_oep_bytes` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_ORIGINAL_OEP_BYTES_I32: i32 = 0x28;
/// Signed displacement for `MultiDllStubHeader::stub_finished` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_STUB_FINISHED_I32: i32 = 0x38;
/// Signed displacement for `MultiDllStubHeader::path_offsets` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_PATH_OFFSETS_I32: i32 = 0x40;
/// Signed displacement for `MultiDllStubHeader::loaded_handles` used by `iced_x86`.
pub(crate) const OFFSET_MULTI_LOADED_HANDLES_I32: i32 = 0xC0;
/// Stack frame byte offset from RBP to the last saved register in the multi-DLL OEP stub.
pub(crate) const MULTI_STUB_SAVED_REGS_FRAME_OFFSET: i32 = 0x50;

const _: () = assert!(OEP_PATCH_LEN == 14);
const _: () = assert!(X64_JMP_ABS_RIP0_PREFIX.len() + 8 == OEP_PATCH_LEN);
const _: () = assert!(OFFSET_OEP == 0x00);
const _: () = assert!(OFFSET_LOAD_LIBRARY_W == 0x08);
const _: () = assert!(OFFSET_VIRTUAL_PROTECT == 0x10);
const _: () = assert!(OFFSET_LOADED_MODULE_HANDLE == 0x18);
const _: () = assert!(OFFSET_OLD_PROTECT == 0x20);
const _: () = assert!(OFFSET_TMP_PROTECT == 0x24);
const _: () = assert!(OFFSET_ORIGINAL_OEP_BYTES == 0x28);
const _: () = assert!(OFFSET_DLL_PATH_UTF16 == 0x40);
const _: () = assert!(OFFSET_OEP_I32.cast_unsigned() as usize == OFFSET_OEP);
const _: () = assert!(OFFSET_LOAD_LIBRARY_W_I32.cast_unsigned() as usize == OFFSET_LOAD_LIBRARY_W);
const _: () =
    assert!(OFFSET_VIRTUAL_PROTECT_I32.cast_unsigned() as usize == OFFSET_VIRTUAL_PROTECT);
const _: () = assert!(
    OFFSET_LOADED_MODULE_HANDLE_I32.cast_unsigned() as usize == OFFSET_LOADED_MODULE_HANDLE
);
const _: () = assert!(OFFSET_OLD_PROTECT_I32.cast_unsigned() as usize == OFFSET_OLD_PROTECT);
const _: () = assert!(OFFSET_TMP_PROTECT_I32.cast_unsigned() as usize == OFFSET_TMP_PROTECT);
const _: () =
    assert!(OFFSET_ORIGINAL_OEP_BYTES_I32.cast_unsigned() as usize == OFFSET_ORIGINAL_OEP_BYTES);
const _: () = assert!(OFFSET_DLL_PATH_UTF16_I32.cast_unsigned() as usize == OFFSET_DLL_PATH_UTF16);
const _: () = assert!(size_of::<RemoteStubData>() == 0x40 + MAX_GADGET_PATH_UTF16_LEN * 2);
const _: () = assert!(size_of::<RemoteStubData>() <= REMOTE_PAGE_SIZE);

const _: () = assert!(OFFSET_MULTI_OEP == 0x00);
const _: () = assert!(OFFSET_MULTI_LOAD_LIBRARY_W == 0x08);
const _: () = assert!(OFFSET_MULTI_VIRTUAL_PROTECT == 0x10);
const _: () = assert!(OFFSET_MULTI_DLL_COUNT == 0x18);
const _: () = assert!(OFFSET_MULTI_COMPLETED_COUNT == 0x1C);
const _: () = assert!(OFFSET_MULTI_OLD_PROTECT == 0x20);
const _: () = assert!(OFFSET_MULTI_TMP_PROTECT == 0x24);
const _: () = assert!(OFFSET_MULTI_ORIGINAL_OEP_BYTES == 0x28);
const _: () = assert!(OFFSET_MULTI_STUB_FINISHED == 0x38);
const _: () = assert!(OFFSET_MULTI_PATH_OFFSETS == 0x40);
const _: () = assert!(OFFSET_MULTI_LOADED_HANDLES == 0xC0);
const _: () = assert!(MULTI_STUB_HEADER_SIZE == 0x1C0);
const _: () = assert!(OFFSET_MULTI_OEP_I32.cast_unsigned() as usize == OFFSET_MULTI_OEP);
const _: () = assert!(
    OFFSET_MULTI_LOAD_LIBRARY_W_I32.cast_unsigned() as usize == OFFSET_MULTI_LOAD_LIBRARY_W
);
const _: () = assert!(
    OFFSET_MULTI_VIRTUAL_PROTECT_I32.cast_unsigned() as usize == OFFSET_MULTI_VIRTUAL_PROTECT
);
const _: () =
    assert!(OFFSET_MULTI_DLL_COUNT_I32.cast_unsigned() as usize == OFFSET_MULTI_DLL_COUNT);
const _: () = assert!(
    OFFSET_MULTI_COMPLETED_COUNT_I32.cast_unsigned() as usize == OFFSET_MULTI_COMPLETED_COUNT
);
const _: () =
    assert!(OFFSET_MULTI_OLD_PROTECT_I32.cast_unsigned() as usize == OFFSET_MULTI_OLD_PROTECT);
const _: () =
    assert!(OFFSET_MULTI_TMP_PROTECT_I32.cast_unsigned() as usize == OFFSET_MULTI_TMP_PROTECT);
const _: () = assert!(
    OFFSET_MULTI_ORIGINAL_OEP_BYTES_I32.cast_unsigned() as usize == OFFSET_MULTI_ORIGINAL_OEP_BYTES
);
const _: () =
    assert!(OFFSET_MULTI_STUB_FINISHED_I32.cast_unsigned() as usize == OFFSET_MULTI_STUB_FINISHED);
const _: () =
    assert!(OFFSET_MULTI_PATH_OFFSETS_I32.cast_unsigned() as usize == OFFSET_MULTI_PATH_OFFSETS);
const _: () = assert!(
    OFFSET_MULTI_LOADED_HANDLES_I32.cast_unsigned() as usize == OFFSET_MULTI_LOADED_HANDLES
);
const _: () = assert!(MULTI_STUB_HEADER_SIZE < REMOTE_PAGE_SIZE);
const _: () = assert!(
    MULTI_STUB_HEADER_SIZE + MAX_INJECT_DLLS * (MAX_DLL_PATH_UTF16_LEN * 2 + 4)
        <= u32::MAX as usize
);
