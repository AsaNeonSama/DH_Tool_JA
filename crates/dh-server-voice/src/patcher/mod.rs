//! Safe x86-64 nearby `RX` trampoline allocation, pointer guards, and 5-byte `jmp rel32` detours.

pub mod asm;
#[cfg(windows)]
pub mod memory;

pub use asm::{
    align_down, align_up, encode_detour_site_patch, encode_jmp_abs_indirect, encode_jmp_rel32,
    encode_original_trampoline, is_plausible_user_ptr, is_target_process_path,
    is_valid_image_rva_range, parse_pe_size_of_image,
};
#[cfg(windows)]
pub use memory::{
    allocate_nearby_rw_page, read_live_image_size, seal_trampoline_page_rx, write_protected_code,
};
