pub mod asm;
pub mod install;
pub mod memory;

pub use asm::{
    align_down, align_up, encode_abs_jmp_stub, encode_jmp_rel32, encode_original_trampoline,
};
#[cfg(windows)]
pub(crate) use install::{apply_byte_patch, install_console_detours};
pub use install::{is_target_process_path, parse_pe_size_of_image, verify_image_signature};
