use std::mem::{offset_of, size_of};

use client_console::consts::patch::{
    DETOUR_APLAYERCONTROLLER_BEGINPLAY, DETOUR_UGAMEENGINE_INIT,
    PATCH_APLAYERCONTROLLER_ENABLECHEATS,
};
use client_console::{
    align_down, align_up, encode_abs_jmp_stub, encode_jmp_rel32, encode_original_trampoline,
    is_plausible_user_addr, is_target_process_path, parse_pe_size_of_image,
    FStaticConstructObjectParameters, TrampolineError, UeFKey, UeTArray,
};

#[test]
fn ue4_struct_layouts_match_disassembled_client_abi() {
    assert_eq!(size_of::<FStaticConstructObjectParameters>(), 0x40);
    assert_eq!(offset_of!(FStaticConstructObjectParameters, class), 0x00);
    assert_eq!(offset_of!(FStaticConstructObjectParameters, outer), 0x08);
    assert_eq!(offset_of!(FStaticConstructObjectParameters, name), 0x10);
    assert_eq!(
        offset_of!(FStaticConstructObjectParameters, set_flags),
        0x18
    );
    assert_eq!(
        offset_of!(FStaticConstructObjectParameters, internal_set_flags),
        0x1C
    );
    assert_eq!(
        offset_of!(
            FStaticConstructObjectParameters,
            b_copy_transients_from_class_defaults
        ),
        0x20
    );
    assert_eq!(
        offset_of!(
            FStaticConstructObjectParameters,
            b_assume_template_is_archetype
        ),
        0x21
    );
    assert_eq!(offset_of!(FStaticConstructObjectParameters, template), 0x28);
    assert_eq!(
        offset_of!(FStaticConstructObjectParameters, instance_graph),
        0x30
    );
    assert_eq!(
        offset_of!(FStaticConstructObjectParameters, external_package),
        0x38
    );

    assert_eq!(size_of::<UeTArray>(), 0x10);
    assert_eq!(offset_of!(UeTArray, data), 0x00);
    assert_eq!(offset_of!(UeTArray, num), 0x08);
    assert_eq!(offset_of!(UeTArray, max), 0x0C);

    assert_eq!(size_of::<UeFKey>(), 0x18);
    assert_eq!(offset_of!(UeFKey, key_name), 0x00);
    assert_eq!(offset_of!(UeFKey, key_details_ptr), 0x08);
    assert_eq!(offset_of!(UeFKey, key_details_ref), 0x10);
}

#[test]
fn target_process_basename_matching_is_case_insensitive_and_strict() {
    assert!(is_target_process_path(
        r"D:\Games\DreadHunger\Binaries\Win64\DreadHunger-Win64-Shipping.exe"
    ));
    assert!(is_target_process_path("dreadhunger-win64-shipping.exe"));
    assert!(!is_target_process_path(
        r"D:\Server\DreadHungerServer-Win64-Shipping.exe"
    ));
    assert!(!is_target_process_path("notepad.exe"));
}

#[test]
fn x64_trampoline_encoding_and_alignment_helpers_are_exact() {
    let jmp: [u8; 5] = encode_jmp_rel32(0x1_4000_1000, 0x1_4000_2005).expect("encode forward jmp");
    assert_eq!(jmp[0], 0xE9);
    assert_eq!(i32::from_le_bytes([jmp[1], jmp[2], jmp[3], jmp[4]]), 0x1000);

    let oob: Result<[u8; 5], TrampolineError> = encode_jmp_rel32(0x1_0000_0000, 0x3_0000_0000);
    assert_eq!(oob, Err(TrampolineError::DisplacementOutOfRange));

    let abs: [u8; 14] = encode_abs_jmp_stub(0x0000_7FF7_1234_5678).expect("encode abs jmp");
    assert_eq!(&abs[..6], &[0xFF, 0x25, 0, 0, 0, 0]);
    assert_eq!(
        u64::from_le_bytes(abs[6..14].try_into().expect("8-byte addr")),
        0x0000_7FF7_1234_5678
    );

    let orig: Vec<u8> = encode_original_trampoline(&[0x48, 0x89, 0x5C, 0x24, 0x10], 0x1_4000_1005)
        .expect("encode original trampoline");
    assert_eq!(orig.len(), 19);
    assert_eq!(&orig[..5], &[0x48, 0x89, 0x5C, 0x24, 0x10]);

    assert_eq!(align_up(0x1001, 16), Some(0x1010));
    assert_eq!(align_up(0x1010, 16), Some(0x1010));
    assert_eq!(align_down(0x101F, 16), Some(0x1010));
    assert_eq!(align_up(1, 0), None);
    assert_eq!(align_down(1, 0), None);
}

#[test]
fn pe_header_parser_and_user_addr_guard_reject_invalid_inputs() {
    assert!(!is_plausible_user_addr(0));
    assert!(!is_plausible_user_addr(0xFFFF));
    assert!(is_plausible_user_addr(0x0000_7FF7_0000_0000));
    assert!(!is_plausible_user_addr(0xFFFF_8000_0000_0000));

    let mut fake_pe: Vec<u8> = vec![0u8; 0x200];
    fake_pe[0..2].copy_from_slice(&0x5A4Du16.to_le_bytes());
    fake_pe[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    fake_pe[0x80..0x84].copy_from_slice(&0x0000_4550u32.to_le_bytes());
    fake_pe[0x98..0x9A].copy_from_slice(&0x020Bu16.to_le_bytes());
    fake_pe[0x98 + 0x38..0x98 + 0x3C].copy_from_slice(&0x0500_0000u32.to_le_bytes());

    assert_eq!(parse_pe_size_of_image(&fake_pe), Some(0x0500_0000));
    assert_eq!(parse_pe_size_of_image(&fake_pe[..0x20]), None);
}

#[test]
fn detour_and_enable_cheats_patch_specs_are_consistent() {
    assert!(DETOUR_UGAMEENGINE_INIT.expected_prologue.len() >= 5);
    assert!(DETOUR_APLAYERCONTROLLER_BEGINPLAY.expected_prologue.len() >= 5);
    assert_eq!(
        PATCH_APLAYERCONTROLLER_ENABLECHEATS.expected.len(),
        PATCH_APLAYERCONTROLLER_ENABLECHEATS.replacement.len()
    );
    assert_eq!(
        &PATCH_APLAYERCONTROLLER_ENABLECHEATS.expected[3..5],
        &[0x33, 0xD2]
    );
    assert_eq!(
        &PATCH_APLAYERCONTROLLER_ENABLECHEATS.replacement[3..5],
        &[0xB2, 0x01]
    );
}
