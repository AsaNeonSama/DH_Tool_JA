use std::fs;
use std::path::PathBuf;

use dh_client_totem_spells::consts::spirit_vision::{
    DETOUR_PC_SET_ACTOR_REVEALED, DETOUR_PC_UPDATE_SPIRIT_VISION, OFFSET_ANIMAL_CHARACTER_SUMMONER,
    OFFSET_CHARACTER_COLOR_MASK_COMPONENT, OFFSET_COLOR_MASK_IS_ENEMY,
    OFFSET_COLOR_MASK_IS_FRIENDLY, OFFSET_PC_DH_PLAYER_STATE, OFFSET_PC_REVEALED_ACTORS,
    OFFSET_PLAYER_STATE_IS_THRALL, PREY_RAT_CLASS_NAME, PREY_RAT_CLASS_NAME_LEN,
    PROLOGUE_PC_SET_ACTOR_REVEALED, PROLOGUE_PC_UPDATE_SPIRIT_VISION, RVA_COLOR_MASK_SET_ENEMY,
    RVA_COLOR_MASK_SET_FRIENDLY, RVA_PC_SET_ACTOR_REVEALED, RVA_PC_UPDATE_SPIRIT_VISION,
    RVA_SET_ACTOR_REVEALED_CALLS_PROBE, SPIRIT_VISION_HELPER_SIGNATURES, SUMMONED_RAT_CACHE_CAP,
};
use dh_client_totem_spells::{
    encode_original_trampoline, is_prey_rat_class_name, match_prey_rat_class_name,
    match_prey_rat_class_name_wide, needs_friendly_mask_sync, pack_rat_identity,
    should_render_summoned_rat_friendly, RatSummonOrigin, SummonedRatCache,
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
fn matches_only_exact_prey_rat_class_name_ansi_and_wide() {
    assert_eq!(PREY_RAT_CLASS_NAME.len(), PREY_RAT_CLASS_NAME_LEN);
    assert!(is_prey_rat_class_name("BP_Prey_Rat_C"));
    assert!(match_prey_rat_class_name(b"BP_Prey_Rat_C"));

    let wide_exact: Vec<u16> = "BP_Prey_Rat_C".encode_utf16().collect();
    assert!(match_prey_rat_class_name_wide(&wide_exact));

    for rejected in [
        "",
        "BP_Prey_Rat",
        "bp_prey_rat_c",
        "BP_Prey_Rat_C2",
        "BP_Prey_Rat_C ",
        " BP_Prey_Rat_C",
        "BP_Prey_Rabbit_C",
        "BP_Prey_Seal_C",
        "BP_Prey_Seagull_C",
        "BP_Cannibal_C",
        "BP_Wolf_C",
        "BP_Bear_C",
    ] {
        assert!(
            !is_prey_rat_class_name(rejected),
            "must not match ANSI class name '{rejected}'"
        );
        let wide: Vec<u16> = rejected.encode_utf16().collect();
        assert!(
            !match_prey_rat_class_name_wide(&wide),
            "must not match wide class name '{rejected}'"
        );
    }

    let mut non_ascii: Vec<u16> = "BP_Prey_Rat_C".encode_utf16().collect();
    non_ascii[0] = 0x3042;
    assert!(!match_prey_rat_class_name_wide(&non_ascii));
}

#[test]
fn evaluates_summoned_rat_friendly_outline_truth_table() {
    let origins: [(RatSummonOrigin, bool); 3] = [
        (RatSummonOrigin::WildOrUnknown, false),
        (RatSummonOrigin::LiveThrallSummoner, true),
        (RatSummonOrigin::CachedThrallSummoner, true),
    ];
    for local_is_thrall in [false, true] {
        for is_prey_rat in [false, true] {
            for (origin, origin_ok) in origins {
                let expected: bool = local_is_thrall && is_prey_rat && origin_ok;
                assert_eq!(
                    should_render_summoned_rat_friendly(local_is_thrall, is_prey_rat, origin),
                    expected,
                    "mismatch for ({local_is_thrall}, {is_prey_rat}, {origin:?})"
                );
            }
        }
    }

    // Wild rat for a Thrall stays red (false).
    assert!(!should_render_summoned_rat_friendly(
        true,
        true,
        RatSummonOrigin::WildOrUnknown,
    ));
    // Thrall-summoned rat for an Explorer stays non-friendly (false).
    assert!(!should_render_summoned_rat_friendly(
        false,
        true,
        RatSummonOrigin::LiveThrallSummoner,
    ));
    // Thrall-summoned rat whose summoner disconnected remains blue via cache (true).
    assert!(should_render_summoned_rat_friendly(
        true,
        true,
        RatSummonOrigin::CachedThrallSummoner,
    ));

    assert!(needs_friendly_mask_sync(false, false));
    assert!(needs_friendly_mask_sync(false, true));
    assert!(needs_friendly_mask_sync(true, true));
    assert!(!needs_friendly_mask_sync(true, false));
}

#[test]
fn identity_packing_and_ring_cache_reject_invalid_and_evict_fifo() {
    const {
        assert!(SUMMONED_RAT_CACHE_CAP.is_power_of_two());
        assert!(SUMMONED_RAT_CACHE_CAP >= 64);
    }
    assert_eq!(pack_rat_identity(-1, 10), None);
    assert_eq!(pack_rat_identity(0, 0), None);
    assert_eq!(pack_rat_identity(42, -3), None);

    let tok_a: u64 = pack_rat_identity(0, 1).expect("index 0 with serial 1 is valid");
    let tok_b: u64 = pack_rat_identity(0, 2).expect("recycled slot gets distinct serial");
    assert_ne!(tok_a, 0);
    assert_ne!(tok_a, tok_b);

    let cache: SummonedRatCache = SummonedRatCache::new();
    cache.record(0);
    assert!(!cache.contains(0));

    cache.record(tok_a);
    // Recording duplicates must not consume extra ring slots.
    for _ in 0..SUMMONED_RAT_CACHE_CAP {
        cache.record(tok_a);
    }
    assert!(cache.contains(tok_a));
    assert!(!cache.contains(tok_b));

    for i in 1..SUMMONED_RAT_CACHE_CAP {
        let idx: i32 = i32::try_from(i).expect("fits i32");
        let tok: u64 = pack_rat_identity(idx, idx + 100).expect("valid token");
        cache.record(tok);
    }
    assert!(cache.contains(tok_a));

    // One more unique token overwrites slot 0 (`tok_a`).
    let overflow: u64 = pack_rat_identity(999, 9999).expect("valid overflow token");
    cache.record(overflow);
    assert!(!cache.contains(tok_a));
    assert!(cache.contains(overflow));

    cache.clear();
    assert!(!cache.contains(overflow));
}

#[test]
fn spirit_vision_trampolines_encode_cleanly() {
    assert!(PROLOGUE_PC_SET_ACTOR_REVEALED.len() >= 14);
    assert!(PROLOGUE_PC_UPDATE_SPIRIT_VISION.len() >= 14);

    let t_reveal: Vec<u8> = encode_original_trampoline(
        PROLOGUE_PC_SET_ACTOR_REVEALED,
        0x1_4000_0000 + RVA_PC_SET_ACTOR_REVEALED + PROLOGUE_PC_SET_ACTOR_REVEALED.len(),
    )
    .expect("SetActorRevealed trampoline should encode");
    assert_eq!(t_reveal.len(), PROLOGUE_PC_SET_ACTOR_REVEALED.len() + 14);

    let t_update: Vec<u8> = encode_original_trampoline(
        PROLOGUE_PC_UPDATE_SPIRIT_VISION,
        0x1_4000_0000 + RVA_PC_UPDATE_SPIRIT_VISION + PROLOGUE_PC_UPDATE_SPIRIT_VISION.len(),
    )
    .expect("UpdateSpiritVision trampoline should encode");
    assert_eq!(t_update.len(), PROLOGUE_PC_UPDATE_SPIRIT_VISION.len() + 14);
}

#[test]
fn spirit_vision_signatures_and_displacements_match_client_exe_when_present() {
    let client_exe: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../references/WindowsClient/DreadHunger-Win64-Shipping.exe");
    let Ok(pe): Result<Vec<u8>, std::io::Error> = fs::read(&client_exe) else {
        return;
    };

    for spec in [
        &DETOUR_PC_SET_ACTOR_REVEALED,
        &DETOUR_PC_UPDATE_SPIRIT_VISION,
    ] {
        let off: usize = rva_to_file_offset(&pe, spec.rva)
            .unwrap_or_else(|| panic!("detour '{}' RVA 0x{:X} missing", spec.name, spec.rva));
        assert_eq!(
            &pe[off..off + spec.expected_prologue.len()],
            spec.expected_prologue,
            "detour '{}' prologue mismatch at 0x{:X}",
            spec.name,
            spec.rva
        );
    }

    for spec in SPIRIT_VISION_HELPER_SIGNATURES {
        let off: usize = rva_to_file_offset(&pe, spec.rva)
            .unwrap_or_else(|| panic!("helper '{}' RVA 0x{:X} missing", spec.name, spec.rva));
        assert_eq!(
            &pe[off..off + spec.expected.len()],
            spec.expected,
            "helper '{}' signature mismatch at 0x{:X}",
            spec.name,
            spec.rva
        );
    }

    // Cross-check embedded field displacements and relative call targets.
    assert_eq!(
        u32::from_le_bytes(
            SPIRIT_VISION_HELPER_SIGNATURES[0].expected[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_PC_DH_PLAYER_STATE
    );
    assert_eq!(
        u32::from_le_bytes(
            SPIRIT_VISION_HELPER_SIGNATURES[1].expected[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_PLAYER_STATE_IS_THRALL
    );

    let calls_sig: &[u8] = SPIRIT_VISION_HELPER_SIGNATURES[2].expected;
    let friendly_rel: i32 = i32::from_le_bytes(calls_sig[6..10].try_into().expect("4B"));
    assert_eq!(
        RVA_SET_ACTOR_REVEALED_CALLS_PROBE
            .checked_add_signed(10 + friendly_rel as isize)
            .expect("SetFriendly RVA"),
        RVA_COLOR_MASK_SET_FRIENDLY
    );
    let enemy_rel: i32 = i32::from_le_bytes(calls_sig[16..20].try_into().expect("4B"));
    assert_eq!(
        RVA_SET_ACTOR_REVEALED_CALLS_PROBE
            .checked_add_signed(20 + enemy_rel as isize)
            .expect("SetEnemy RVA"),
        RVA_COLOR_MASK_SET_ENEMY
    );

    let find_sig = |name: &str| -> &[u8] {
        SPIRIT_VISION_HELPER_SIGNATURES
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("missing signature '{name}'"))
            .expected
    };

    assert_eq!(
        u32::from_le_bytes(
            find_sig("ADH_PlayerController::UpdateSpiritVision[RevealedActors+0x700]")[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_PC_REVEALED_ACTORS
    );
    assert_eq!(
        u32::from_le_bytes(
            find_sig("ADH_AnimalCharacter::ctor[Summoner+0x9D8]")[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_ANIMAL_CHARACTER_SUMMONER
    );
    assert_eq!(
        u32::from_le_bytes(
            find_sig("UDH_TotemSpell_Summoning::SpawnAI[Summoner+0x9D8]")[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_ANIMAL_CHARACTER_SUMMONER
    );
    assert_eq!(
        u32::from_le_bytes(
            find_sig("ADH_Character::ctor[ColorMaskComponent+0x4E0]")[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_CHARACTER_COLOR_MASK_COMPONENT
    );
    assert_eq!(
        u32::from_le_bytes(
            find_sig("UDH_ColorMaskComponent::SetFriendly[bFriendly+0x109]")[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_COLOR_MASK_IS_FRIENDLY
    );
    assert_eq!(
        u32::from_le_bytes(
            find_sig("UDH_ColorMaskComponent::SetEnemy[bEnemy+0x10A]")[3..7]
                .try_into()
                .expect("4B")
        ) as usize,
        OFFSET_COLOR_MASK_IS_ENEMY
    );
}
