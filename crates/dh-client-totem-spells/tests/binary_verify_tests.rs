use std::fs;
use std::path::PathBuf;

use dh_client_totem_spells::consts::grimoire::{GRIMOIRE_DETOUR_SPECS, GRIMOIRE_HELPER_SIGNATURES};
use dh_client_totem_spells::consts::patch::{
    DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET, PE_OPT_SIZE_OF_IMAGE_OFFSET,
    PROLOGUE_TOTEM_SPELL_IS_VALID_CASTING_TARGET, RVA_TOTEM_SPELL_IS_VALID_CASTING_TARGET,
};
use dh_client_totem_spells::consts::ue4::{
    CORE_UE4_HELPER_SIGNATURES, FUOBJECT_FLAG_INVALID_MASK, OFFSET_CHARACTER_IS_HALLUCINATION,
    OFFSET_FUOBJECT_ITEM_FLAGS, OFFSET_SCENE_COMPONENT_QUAT, OFFSET_SCENE_COMPONENT_SCALE_3D,
    OFFSET_SCENE_COMPONENT_TRANSLATION, OFFSET_ULEVEL_OWNING_WORLD,
    RVA_CHARACTER_DIED_HALLUCINATION_PROBE, RVA_CHARACTER_HALLUCINATION_EXPIRED,
    RVA_GUOBJECT_ARRAY_NUM_ELEMENTS, RVA_GUOBJECT_ARRAY_OBJECTS, RVA_HUMAN_CHARACTER_IS_THRALL,
    RVA_HUMAN_CHARACTER_STATIC_CLASS, RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE,
    SIG_HUMAN_CHARACTER_IS_THRALL, SIG_HUMAN_CHARACTER_STATIC_CLASS, TRANSFER_ONLINE_CODE_UTF16,
    UOBJECT_ARRAY_CHUNK_SHIFT,
};
use dh_client_totem_spells::{
    classify_custom_spell_online_code, decode_fname_entry_header, encode_abs_jmp_stub,
    encode_jmp_rel32, encode_original_trampoline, is_target_process_path, is_transfer_online_code,
    parse_pe_size_of_image, target_matches_rule, CustomSpellTargetRule, TrampolineError,
};

fn rva_to_file_offset(pe: &[u8], rva: usize) -> Option<usize> {
    let lfanew: usize = u32::from_le_bytes(pe.get(0x3C..0x40)?.try_into().ok()?) as usize;
    let num_sections: usize =
        u16::from_le_bytes(pe.get(lfanew + 6..lfanew + 8)?.try_into().ok()?) as usize;
    let opt_size: usize =
        u16::from_le_bytes(pe.get(lfanew + 20..lfanew + 22)?.try_into().ok()?) as usize;
    let sec_start: usize = lfanew + 24 + opt_size;

    for idx in 0..num_sections {
        let off: usize = sec_start + idx * 40;
        let virt_size: usize =
            u32::from_le_bytes(pe.get(off + 8..off + 12)?.try_into().ok()?) as usize;
        let virt_addr: usize =
            u32::from_le_bytes(pe.get(off + 12..off + 16)?.try_into().ok()?) as usize;
        let raw_size: usize =
            u32::from_le_bytes(pe.get(off + 16..off + 20)?.try_into().ok()?) as usize;
        let raw_ptr: usize =
            u32::from_le_bytes(pe.get(off + 20..off + 24)?.try_into().ok()?) as usize;
        let span: usize = virt_size.max(raw_size);
        if rva >= virt_addr && rva < virt_addr + span {
            let delta: usize = rva - virt_addr;
            if delta < raw_size {
                return Some(raw_ptr + delta);
            }
        }
    }
    None
}

#[test]
fn matches_only_shipping_client_executable_name() {
    assert!(is_target_process_path(
        r"C:\Games\Dread Hunger\DreadHunger\Binaries\Win64\DreadHunger-Win64-Shipping.exe"
    ));
    assert!(is_target_process_path("dreadhunger-win64-shipping.exe"));
    assert!(!is_target_process_path(
        "DreadHungerServer-Win64-Shipping.exe"
    ));
    assert!(!is_target_process_path("DH_ClientLauncher.exe"));
    assert!(!is_target_process_path("DH_ServerLauncher.exe"));
}

#[test]
fn matches_only_exact_transfer_online_code() {
    let mut with_nul: Vec<u16> = "Transfer".encode_utf16().collect();
    with_nul.push(0);
    assert!(is_transfer_online_code(&with_nul));
    assert_eq!(
        classify_custom_spell_online_code(&with_nul),
        Some(CustomSpellTargetRule::TransferThrallTeammate)
    );

    let without_nul: Vec<u16> = "Transfer".encode_utf16().collect();
    assert!(is_transfer_online_code(&without_nul));
    assert_eq!(
        without_nul.as_slice(),
        TRANSFER_ONLINE_CODE_UTF16.as_slice()
    );
    assert_eq!(
        classify_custom_spell_online_code(&without_nul),
        Some(CustomSpellTargetRule::TransferThrallTeammate)
    );

    let mut double_nul: Vec<u16> = "Transfer".encode_utf16().collect();
    double_nul.extend_from_slice(&[0, 0]);
    assert!(!is_transfer_online_code(&double_nul));
    assert_eq!(classify_custom_spell_online_code(&double_nul), None);

    assert!(!is_transfer_online_code(&[]));
    assert_eq!(classify_custom_spell_online_code(&[]), None);

    for other in [
        "",
        "transfer",
        "Transfer2",
        "Transfe",
        "Cannibals",
        "Whiteout",
        "Gale",
        "SpiritWalk",
        "Doppelganger",
        "Hush",
        "BoomShip",
        "Teleport",
        "HellManifest",
    ] {
        let mut units: Vec<u16> = other.encode_utf16().collect();
        units.push(0);
        assert!(
            !is_transfer_online_code(&units),
            "must not match OnlineCode '{other}'"
        );
        assert_eq!(
            classify_custom_spell_online_code(&units),
            None,
            "must not classify OnlineCode '{other}'"
        );
    }
}

#[test]
fn evaluates_custom_spell_target_rules_and_fname_header_decode() {
    assert!(!target_matches_rule(
        CustomSpellTargetRule::TransferThrallTeammate,
        false
    ));
    assert!(target_matches_rule(
        CustomSpellTargetRule::TransferThrallTeammate,
        true
    ));

    assert_eq!(decode_fname_entry_header(13u16 << 6), (false, 13));
    assert_eq!(decode_fname_entry_header((13u16 << 6) | 1), (true, 13));
    assert_eq!(decode_fname_entry_header(0), (false, 0));
}

#[test]
fn encodes_trampoline_and_rel32_jumps_accurately() {
    let jmp: [u8; 5] = encode_jmp_rel32(0x140E_ED5C0, 0x140E_ED600).expect("rel32 jump");
    assert_eq!(jmp[0], 0xE9);
    assert_eq!(i32::from_le_bytes([jmp[1], jmp[2], jmp[3], jmp[4]]), 0x3B);

    let oob = encode_jmp_rel32(0x1_0000_0000, 0x3_0000_0000);
    assert_eq!(oob, Err(TrampolineError::DisplacementOutOfRange));

    let abs_stub: [u8; 14] = encode_abs_jmp_stub(0x7FF6_1234_5678).expect("abs stub");
    assert_eq!(&abs_stub[..6], &[0xFF, 0x25, 0x00, 0x00, 0x00, 0x00]);
    assert_eq!(
        u64::from_le_bytes(abs_stub[6..14].try_into().expect("8 bytes")),
        0x7FF6_1234_5678
    );

    let orig_tramp: Vec<u8> =
        encode_original_trampoline(PROLOGUE_TOTEM_SPELL_IS_VALID_CASTING_TARGET, 0x140E_ED5CF)
            .expect("orig trampoline");
    assert_eq!(
        orig_tramp.len(),
        PROLOGUE_TOTEM_SPELL_IS_VALID_CASTING_TARGET.len() + 14
    );
    assert_eq!(
        &orig_tramp[..PROLOGUE_TOTEM_SPELL_IS_VALID_CASTING_TARGET.len()],
        PROLOGUE_TOTEM_SPELL_IS_VALID_CASTING_TARGET
    );
}

#[test]
fn verifies_client_binary_rvas_and_prologues_when_reference_present() {
    let manifest_dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let client_exe: PathBuf = manifest_dir
        .join("..")
        .join("..")
        .join("..")
        .join("references")
        .join("WindowsClient")
        .join("DreadHunger-Win64-Shipping.exe");
    if !client_exe.is_file() {
        return;
    }

    let bytes: Vec<u8> = fs::read(&client_exe).expect("read reference client exe");
    let image_size: usize = parse_pe_size_of_image(&bytes[..0x1000]).expect("valid PE SizeOfImage");
    assert!(image_size > PE_OPT_SIZE_OF_IMAGE_OFFSET);

    let detour_off: usize =
        rva_to_file_offset(&bytes, DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET.rva)
            .expect("IsValidCastingTarget RVA missing");
    assert_eq!(
        &bytes[detour_off
            ..detour_off
                + DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET
                    .expected_prologue
                    .len()],
        DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET.expected_prologue,
        "detour IsValidCastingTarget (0x{RVA_TOTEM_SPELL_IS_VALID_CASTING_TARGET:X}) prologue mismatch"
    );
    assert_eq!(
        DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET.rva,
        RVA_TOTEM_SPELL_IS_VALID_CASTING_TARGET
    );

    let thrall_off: usize =
        rva_to_file_offset(&bytes, RVA_HUMAN_CHARACTER_IS_THRALL).expect("IsThrall offset");
    assert_eq!(
        &bytes[thrall_off..thrall_off + SIG_HUMAN_CHARACTER_IS_THRALL.len()],
        SIG_HUMAN_CHARACTER_IS_THRALL,
        "ADH_HumanCharacter::IsThrall (0xDD7560) signature mismatch"
    );

    let human_cls_off: usize = rva_to_file_offset(&bytes, RVA_HUMAN_CHARACTER_STATIC_CLASS)
        .expect("ADH_HumanCharacter::GetPrivateStaticClass offset");
    assert_eq!(
        &bytes[human_cls_off..human_cls_off + SIG_HUMAN_CHARACTER_STATIC_CLASS.len()],
        SIG_HUMAN_CHARACTER_STATIC_CLASS,
        "ADH_HumanCharacter::GetPrivateStaticClass (0xF3B620) signature mismatch"
    );

    assert!(RVA_GUOBJECT_ARRAY_OBJECTS + std::mem::size_of::<usize>() <= image_size);
    assert!(RVA_GUOBJECT_ARRAY_NUM_ELEMENTS + std::mem::size_of::<i32>() <= image_size);
    for helper in CORE_UE4_HELPER_SIGNATURES {
        let off: usize = rva_to_file_offset(&bytes, helper.rva).unwrap_or_else(|| {
            panic!(
                "core helper '{}' RVA 0x{:X} not in file",
                helper.name, helper.rva
            )
        });
        assert_eq!(
            &bytes[off..off + helper.expected.len()],
            helper.expected,
            "core helper '{}' (0x{:X}) signature mismatch",
            helper.name,
            helper.rva
        );
    }

    let owning_world_disp: u32 = u32::from_le_bytes(
        CORE_UE4_HELPER_SIGNATURES[0].expected[3..7]
            .try_into()
            .expect("4-byte OwningWorld disp"),
    );
    assert_eq!(owning_world_disp as usize, OFFSET_ULEVEL_OWNING_WORLD);

    let weak_sig: &[u8] = CORE_UE4_HELPER_SIGNATURES[1].expected;
    let weak_num_disp: i32 = i32::from_le_bytes(weak_sig[2..6].try_into().expect("NumElements"));
    assert_eq!(
        RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE
            .checked_add_signed(6 + weak_num_disp as isize)
            .expect("weak NumElements RVA"),
        RVA_GUOBJECT_ARRAY_NUM_ELEMENTS
    );
    assert_eq!(usize::from(weak_sig[23]), UOBJECT_ARRAY_CHUNK_SHIFT);
    let weak_objs_disp: i32 = i32::from_le_bytes(weak_sig[36..40].try_into().expect("Objects"));
    assert_eq!(
        RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE
            .checked_add_signed(40 + weak_objs_disp as isize)
            .expect("weak Objects RVA"),
        RVA_GUOBJECT_ARRAY_OBJECTS
    );
    assert_eq!(usize::from(weak_sig[61]), OFFSET_FUOBJECT_ITEM_FLAGS);
    let invalid_mask: u32 = u32::from_le_bytes(weak_sig[62..66].try_into().expect("invalid mask"));
    assert_eq!(invalid_mask, FUOBJECT_FLAG_INVALID_MASK);

    let c2w_sig: &[u8] = CORE_UE4_HELPER_SIGNATURES[3].expected;
    assert_eq!(
        u32::from_le_bytes(c2w_sig[3..7].try_into().expect("quat disp")) as usize,
        OFFSET_SCENE_COMPONENT_QUAT
    );
    assert_eq!(
        u32::from_le_bytes(c2w_sig[13..17].try_into().expect("trans disp")) as usize,
        OFFSET_SCENE_COMPONENT_TRANSLATION
    );
    assert_eq!(
        u32::from_le_bytes(c2w_sig[23..27].try_into().expect("scale disp")) as usize,
        OFFSET_SCENE_COMPONENT_SCALE_3D
    );

    let died_sig: &[u8] = CORE_UE4_HELPER_SIGNATURES[6].expected;
    assert_eq!(
        u32::from_le_bytes(died_sig[3..7].try_into().expect("4B hallucination disp")) as usize,
        OFFSET_CHARACTER_IS_HALLUCINATION
    );
    let hallucination_rel: i32 = i32::from_le_bytes(
        died_sig[10..14]
            .try_into()
            .expect("4B HallucinationExpired rel32"),
    );
    assert_eq!(
        RVA_CHARACTER_DIED_HALLUCINATION_PROBE
            .checked_add_signed(14 + hallucination_rel as isize)
            .expect("HallucinationExpired RVA"),
        RVA_CHARACTER_HALLUCINATION_EXPIRED
    );

    for spec in GRIMOIRE_DETOUR_SPECS {
        let off: usize = rva_to_file_offset(&bytes, spec.rva)
            .unwrap_or_else(|| panic!("detour '{}' RVA 0x{:X} not in file", spec.name, spec.rva));
        assert_eq!(
            &bytes[off..off + spec.expected_prologue.len()],
            spec.expected_prologue,
            "Grimoire detour '{}' (0x{:X}) prologue mismatch",
            spec.name,
            spec.rva
        );
    }

    for helper in GRIMOIRE_HELPER_SIGNATURES {
        let off: usize = rva_to_file_offset(&bytes, helper.rva).unwrap_or_else(|| {
            panic!(
                "helper '{}' RVA 0x{:X} not in file",
                helper.name, helper.rva
            )
        });
        assert_eq!(
            &bytes[off..off + helper.expected.len()],
            helper.expected,
            "Grimoire helper '{}' (0x{:X}) signature mismatch",
            helper.name,
            helper.rva
        );
    }
}
