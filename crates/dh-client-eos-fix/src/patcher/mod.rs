pub mod apply;
pub mod asm;
pub mod verify;

pub use apply::apply_client_patches_if_target;
pub use asm::{
    compute_rip_rel32, encode_add_lobby_attribute_private_uri_trampoline, encode_call_rel32,
    encode_jmp_indirect_rel32, encode_jmp_rel32, encode_on_destroy_clear_started_trampoline,
    encode_on_join_reset_uri_trampoline, encode_on_participants_keep_members_trampoline,
    encode_owner_reset_trampoline, encode_post_update_empty_uri_trampoline,
    encode_set_lobby_attributes_max_len_trampoline, encode_set_uri_start_time_trampoline,
};
pub use verify::{
    align_down, align_up, apply_direct_patch_in_buffer, is_target_process_path,
    parse_pe_size_of_image, resolve_checked_image_range, resolve_checked_image_rva,
};
