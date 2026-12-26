use std::fs;
use std::path::PathBuf;

use dh_client_totem_spells::consts::hell_manifest::{
    DETOUR_GS_UPDATE_TOD_EFFECTS, DETOUR_HUMAN_GET_CURRENT_NAME, DETOUR_HUMAN_INIT_APPEARANCE,
    HELL_CURTAIN_VEIL_BASE_OPACITY_MULT, HELL_CURTAIN_VEIL_MATERIAL_SLOT,
    HELL_CURTAIN_WALL_BASE_OPACITY_MULT, HELL_CURTAIN_WALL_MATERIAL_SLOT,
    HELL_DIR_LIGHT_TARGET_INTENSITY, HELL_FOG_VEIL_MATERIAL_PATH, HELL_FOG_WALL_MATERIAL_PATH,
    HELL_MANIFEST_DETOUR_SPECS, HELL_MANIFEST_EXPIRY_GRACE_SEC, HELL_MANIFEST_HELPER_SIGNATURES,
    HELL_MANIFEST_VFX_CLASS_PATH, HELL_PARTICLES_DRAIN_HIDE_SEC, HELL_POST_PROCESS_MAX_WEIGHT,
    HELL_SKY_FADE_MATERIAL_PATH, HELL_SKY_LIGHT_TARGET_INTENSITY, HELL_SKY_MATERIAL_PATH,
    HELL_SKY_SPHERE_MESH_PATH, HELL_SKY_SWAP_OFF_ALPHA, HELL_SKY_SWAP_ON_ALPHA,
    HELL_SKY_TEXTURE_PATH, HELL_SNOW_PARTICLE_SYSTEM_PATH, HELL_SNOW_VANILLA_MATERIAL_PATHS,
    HELL_VFX_RESCAN_INTERVAL_SEC, HELL_VISUAL_EPSILON, HELL_VISUAL_FADE_IN_SPEED,
    HELL_VISUAL_FADE_OUT_SPEED, HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH,
    MAX_APPEARANCE_UPDATES_PER_FRAME, OFFSET_ACTOR_ROLE, OFFSET_FOG_COMP_DIR_INSCATTERING_COLOR,
    OFFSET_FOG_COMP_INSCATTERING_COLOR, OFFSET_GAME_INSTANCE_PLAYER_ROLE_LIST,
    OFFSET_GS_ACTIVE_SPELLS, OFFSET_GS_CURRENT_DIR_LIGHT_COLOR, OFFSET_GS_CURRENT_SKY_LIGHT_COLOR,
    OFFSET_GS_DEFAULT_LIGHT_ROTATION, OFFSET_GS_SERVER_WORLD_TIME_DELTA, OFFSET_GS_TOD_MPC,
    OFFSET_HUMAN_AVATAR_OVERRIDE, OFFSET_HUMAN_CURRENT_HEALTH, OFFSET_HUMAN_CURRENT_HUNGER,
    OFFSET_HUMAN_CURRENT_SANITY, OFFSET_HUMAN_CURRENT_WARMTH, OFFSET_HUMAN_FAKE_CURRENT_HEALTH,
    OFFSET_HUMAN_FAKE_CURRENT_HUNGER, OFFSET_HUMAN_FAKE_CURRENT_WARMTH,
    OFFSET_HUMAN_IN_MAIN_SHIP_VOLUME, OFFSET_HUMAN_LAST_PLAYER_STATE, OFFSET_HUMAN_MESH,
    OFFSET_HUMAN_REAL_CURRENT_HEALTH, OFFSET_HUMAN_REAL_CURRENT_HUNGER,
    OFFSET_HUMAN_REAL_CURRENT_WARMTH, OFFSET_MATERIAL_INSTANCE_PARENT,
    OFFSET_POST_PROCESS_BLEND_WEIGHT, OFFSET_SIMPLE_ACTOR_COMPONENT, OFFSET_UOBJECT_CLASS_PRIVATE,
    OFFSET_UWORLD_TIME_SECONDS, OFFSET_WS_HEIGHT_FOG, PARAM_CURTAIN_OPACITY_MULT,
    PARAM_MPC_LIGHT_COLOR, PROLOGUE_GS_UPDATE_TOD_EFFECTS, PROLOGUE_HUMAN_GET_CURRENT_NAME,
    PROLOGUE_HUMAN_INIT_APPEARANCE_ENTRY, ROLE_AUTHORITY, RVA_ACTOR_COMP_MARK_RENDER_STATE_DIRTY,
    RVA_ACTOR_SET_ACTOR_ROTATION, RVA_ACTOR_SET_TICK_ENABLED, RVA_FNAME_FROM_ANSI,
    RVA_FOG_COMP_SET_DIR_INSCATTERING_COLOR, RVA_FOG_COMP_SET_INSCATTERING_COLOR,
    RVA_GS_GET_SERVER_WORLD_TIME_SECONDS, RVA_HUMAN_SET_CURRENT_HEALTH,
    RVA_HUMAN_SET_CURRENT_HUNGER, RVA_HUMAN_SET_CURRENT_WARMTH, RVA_KISMET_MAT_SET_VECTOR_PARAM,
    RVA_MATERIAL_INSTANCE_GET_MATERIAL, RVA_MESH_COMP_SET_MATERIAL, RVA_MID_SET_SCALAR_PARAM,
    RVA_MID_SET_SCALAR_PARAM_INTERNAL, RVA_MID_SET_VECTOR_PARAM, RVA_MID_SET_VECTOR_PARAM_INTERNAL,
    RVA_MID_STATIC_CLASS, RVA_PRIMITIVE_COMP_CREATE_MID, RVA_PROBE_ACTIVE_SPELLS,
    RVA_PROBE_AVATAR_OVERRIDE, RVA_PROBE_CABIN_CLEAR, RVA_PROBE_CABIN_SET,
    RVA_PROBE_CREATE_MID_CLASS_CHECK, RVA_PROBE_EXEC_ACTIVATE_SLOT, RVA_PROBE_EXEC_CREATE_MID_SLOT,
    RVA_PROBE_EXEC_SET_ACTOR_TICK_ENABLED, RVA_PROBE_EXEC_SET_SCALAR_PARAM_CALL,
    RVA_PROBE_EXEC_SET_VECTOR_PARAM_CALL, RVA_PROBE_EXEC_SET_VISIBILITY,
    RVA_PROBE_EXEC_SET_WORLD_SCALE_3D, RVA_PROBE_HUMAN_MESH, RVA_PROBE_HUMAN_TICK_ACTOR_ROLE,
    RVA_PROBE_K2_SET_WORLD_LOCATION_CALL, RVA_PROBE_LAST_PLAYER_STATE,
    RVA_PROBE_ONREP_CURRENT_HEALTH, RVA_PROBE_ONREP_CURRENT_HUNGER, RVA_PROBE_ONREP_CURRENT_WARMTH,
    RVA_PROBE_PLAYER_ROLE_LIST, RVA_PROBE_POST_PROCESS_WEIGHT, RVA_PROBE_PSC_ACTIVATE_TEMPLATE,
    RVA_PROBE_PSC_DEACTIVATE_CALL, RVA_PROBE_SET_WORLD_ROT_QUAT_CALL_REL,
    RVA_PROBE_TOD_CURRENT_DIR_COLOR, RVA_PROBE_TOD_CURRENT_SKY_COLOR,
    RVA_PROBE_TOD_DEFAULT_LIGHT_ROT, RVA_PROBE_TOD_FOG_INSCATTERING_CALL,
    RVA_PROBE_TOD_HEIGHT_FOG_SOFT_PTR, RVA_PROBE_TOD_MPC_SET_VECTOR_CALL,
    RVA_PROBE_TOD_SET_ACTOR_ROTATION, RVA_PSC_ACTIVATE, RVA_PSC_DEACTIVATE,
    RVA_PSC_DEACTIVATE_SYSTEM, RVA_PSC_GET_MATERIAL, RVA_PSC_KILL_PARTICLES_FORCED,
    RVA_PSC_SET_MATERIAL, RVA_SCENE_COMP_GET_REL_ROT_FROM_WORLD, RVA_SCENE_COMP_MOVE_COMPONENT,
    RVA_SCENE_COMP_SET_REL_LOC_AND_ROT, RVA_SCENE_COMP_SET_VISIBILITY,
    RVA_SCENE_COMP_SET_WORLD_LOCATION, RVA_SCENE_COMP_SET_WORLD_ROTATION_QUAT,
    RVA_SCENE_COMP_SET_WORLD_SCALE_3D, RVA_STATIC_MESH_COMP_GET_MATERIAL,
    RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS, RVA_USTATIC_MESH_COMP_STATIC_CLASS,
    RVA_WEAK_OBJECT_PTR_ASSIGN, SCENE_COMP_VISIBILITY_PROPAGATE, SKY_DOME_CLASS_PATH,
    UE_TELEPORT_NONE,
};
use dh_client_totem_spells::consts::preload::{
    MAX_PRELOAD_ROLE_MESHES, MAX_ROOTED_PRELOAD_OBJECTS,
};
use dh_client_totem_spells::consts::ue4::{
    CORE_UE4_HELPER_SIGNATURES, OFFSET_ACTOR_ROOT_COMPONENT, OFFSET_PSC_TEMPLATE,
    OFFSET_SCENE_COMPONENT_QUAT, OFFSET_SCENE_COMPONENT_SCALE_3D,
    OFFSET_SCENE_COMPONENT_TRANSLATION, RVA_SCENE_COMPONENT_GET_COMPONENT_TO_WORLD,
    RVA_WEAK_OBJECT_PTR_GET,
};
use dh_client_totem_spells::{
    classify_curtain_mid_slot_action, compute_hell_curtain_opacity_mult,
    encode_original_trampoline, encode_utf16_nul, fcolor_bgra_to_linear,
    hell_manifest_tier_duration_sec, is_hell_spell_expired_by_time, is_tracked_uobject_match,
    is_valid_world_position, lerp_f32, lerp_fcolor_bgra, lerp_linear_color,
    match_hell_manifest_class_name, match_hell_manifest_class_name_wide, match_hell_vfx_class_name,
    match_hell_vfx_class_name_wide, match_sky_dome_class_name, match_sky_dome_class_name_wide,
    select_live_hell_spell, should_apply_hell_atmosphere, should_apply_hell_hallucination,
    should_restore_sanity_clobbered_stat, should_suppress_sanity_hud_stat,
    should_sync_sanity_hud_for_role, smoothstep_01, step_hell_particles_action,
    step_hell_sky_swapped, step_hell_vfx_handoff_scan, step_visual_alpha, ActiveHellSpell,
    CurtainMidSlotAction, HellParticlesAction, HellParticlesPhase, HellVfxScanDecision,
    LocalFaction, TrackedUObject,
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
fn atmosphere_and_hallucination_faction_cabin_truth_tables() {
    // Atmosphere applies to BOTH Explorers and Thralls whenever spell is active and NOT in cabin.
    for spell_active in [false, true] {
        for in_ship_cabin in [false, true] {
            assert_eq!(
                should_apply_hell_atmosphere(spell_active, in_ship_cabin),
                spell_active && !in_ship_cabin
            );
        }
    }

    // Hallucination model + name scramble applies to LIVING EXPLORERS ONLY off-cabin.
    for spell_active in [false, true] {
        for local_is_alive in [false, true] {
            for local_is_thrall in [false, true] {
                for in_ship_cabin in [false, true] {
                    assert_eq!(
                        should_apply_hell_hallucination(
                            spell_active,
                            local_is_alive,
                            LocalFaction::from_is_thrall(local_is_thrall),
                            in_ship_cabin,
                        ),
                        spell_active && local_is_alive && !local_is_thrall && !in_ship_cabin
                    );
                }
            }
        }
    }
}

#[test]
fn tracked_uobject_weak_identity_rejects_stale_and_aba_pointers() {
    assert!(!TrackedUObject::EMPTY.is_set());
    assert!(!is_tracked_uobject_match(0, 0, 0, 1));
    assert!(!is_tracked_uobject_match(0x2000_0100, 0, 10, 5));
    assert!(!is_tracked_uobject_match(0x2000_0100, 0x2000_0100, -1, 5));
    assert!(!is_tracked_uobject_match(0x2000_0100, 0x2000_0100, 10, 0));
    // ABA mismatch: slot resolved to a different UObject address.
    assert!(!is_tracked_uobject_match(0x2000_0100, 0x2000_0200, 10, 5));
    // Exact match with valid object index and positive serial number.
    assert!(is_tracked_uobject_match(0x2000_0100, 0x2000_0100, 10, 5));
}

#[test]
fn class_name_matchers_handle_ascii_and_wide_strictly() {
    assert!(match_hell_manifest_class_name(b"TS_HellManifest_C"));
    assert!(!match_hell_manifest_class_name(b"TS_HellManifest"));
    assert!(!match_hell_manifest_class_name(b"ts_hellmanifest_c"));
    assert!(!match_hell_manifest_class_name(b"TS_BoneRain_C"));

    let wide_spell: Vec<u16> = "TS_HellManifest_C".encode_utf16().collect();
    assert!(match_hell_manifest_class_name_wide(&wide_spell));
    assert!(!match_hell_manifest_class_name_wide(&wide_spell[..16]));

    assert!(match_hell_vfx_class_name(b"BP_HellManifestVFX_C"));
    assert!(!match_hell_vfx_class_name(b"BP_HellManifestVFX_T1_C"));
    let wide_vfx: Vec<u16> = "BP_HellManifestVFX_C".encode_utf16().collect();
    assert!(match_hell_vfx_class_name_wide(&wide_vfx));

    assert!(match_sky_dome_class_name(b"BP_SkyDome_C"));
    assert!(!match_sky_dome_class_name(b"BP_SkyDome"));
    let wide_sky: Vec<u16> = "BP_SkyDome_C".encode_utf16().collect();
    assert!(match_sky_dome_class_name_wide(&wide_sky));

    for path in [
        HELL_MANIFEST_VFX_CLASS_PATH,
        HELL_SNOW_PARTICLE_SYSTEM_PATH,
        HELL_SKY_MATERIAL_PATH,
        HELL_SKY_TEXTURE_PATH,
        HELL_FOG_VEIL_MATERIAL_PATH,
        HELL_FOG_WALL_MATERIAL_PATH,
        SKY_DOME_CLASS_PATH,
        HELL_SKY_SPHERE_MESH_PATH,
        HELL_SKY_FADE_MATERIAL_PATH,
    ]
    .iter()
    .chain(HELL_SNOW_VANILLA_MATERIAL_PATHS.iter())
    {
        let encoded: Vec<u16> = encode_utf16_nul(path);
        assert_eq!(encoded.last().copied(), Some(0));
        assert!(path.starts_with("/Game/"));
    }
    let w3d_encoded: Vec<u16> = encode_utf16_nul(HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH);
    assert_eq!(w3d_encoded.last().copied(), Some(0));
    assert!(HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH.starts_with("/Engine/"));

    // Preload root-set capacity covers HellManifest (14) + up to 16 role meshes = 30.
    let total_needed: usize =
        8 + HELL_SNOW_VANILLA_MATERIAL_PATHS.len() + 2 + 1 + MAX_PRELOAD_ROLE_MESHES;
    assert_eq!(total_needed, 30);
    assert_eq!(MAX_ROOTED_PRELOAD_OBJECTS, 64);
    assert!(MAX_ROOTED_PRELOAD_OBJECTS >= total_needed);
}

#[test]
fn visual_alpha_ramps_smoothly_and_clamps_on_bad_delta() {
    let mut progress: f32 = 0.0;
    for _ in 0..25 {
        progress = step_visual_alpha(progress, true, 0.1);
    }
    assert!((progress - 1.0).abs() < 1e-6);

    // Non-finite or negative delta preserves current value cleanly.
    assert!((step_visual_alpha(0.5, true, f32::NAN) - 0.5).abs() < 1e-6);
    assert!((step_visual_alpha(0.5, false, -0.2) - 0.5).abs() < 1e-6);
    assert!((step_visual_alpha(f32::NAN, false, 0.1) - 0.0).abs() < 1e-6);

    // Fade back down to exact 0.0 over ~1.82s when entering cabin / spell ending.
    for _ in 0..25 {
        progress = step_visual_alpha(progress, false, 0.1);
    }
    assert_eq!(progress, 0.0);

    // Cubic Hermite `smoothstep_01` has zero end-slopes and exact boundary values.
    assert_eq!(smoothstep_01(0.0), 0.0);
    assert!((smoothstep_01(0.5) - 0.5).abs() < 1e-6);
    assert_eq!(smoothstep_01(1.0), 1.0);
    assert_eq!(smoothstep_01(f32::NAN), 0.0);
    assert!(smoothstep_01(0.1) < 0.05);
    assert!(smoothstep_01(0.9) > 0.95);

    const {
        assert!(HELL_VISUAL_FADE_IN_SPEED >= 0.45 && HELL_VISUAL_FADE_IN_SPEED <= 0.65);
        assert!(HELL_VISUAL_FADE_OUT_SPEED >= 0.45 && HELL_VISUAL_FADE_OUT_SPEED <= 0.65);
    }
}

#[test]
fn color_and_fcolor_interpolators_behave_accurately() {
    assert!((lerp_f32(2.0, 6.0, 0.5) - 4.0).abs() < 1e-6);
    assert!((lerp_f32(2.0, 6.0, f32::NAN) - 2.0).abs() < 1e-6);

    let c: [f32; 4] = lerp_linear_color([0.0, 1.0, 0.5, 1.0], [1.0, 0.0, 0.5, 1.0], 0.25);
    assert!((c[0] - 0.25).abs() < 1e-6);
    assert!((c[1] - 0.75).abs() < 1e-6);
    assert!((c[2] - 0.5).abs() < 1e-6);
    assert!((c[3] - 1.0).abs() < 1e-6);

    assert_eq!(lerp_fcolor_bgra(0xFF00_0000, 0xFFFF_FFFF, 0.0), 0xFF00_0000);
    assert_eq!(lerp_fcolor_bgra(0xFF00_0000, 0xFFFF_FFFF, 1.0), 0xFFFF_FFFF);

    let lin_red: [f32; 4] = fcolor_bgra_to_linear(0xFFFF_0000);
    assert!((lin_red[0] - 1.0).abs() < 1e-6);
    assert!((lin_red[1] - 0.0).abs() < 1e-6);
    assert!((lin_red[2] - 0.0).abs() < 1e-6);
    assert!((lin_red[3] - 1.0).abs() < 1e-6);
}

#[test]
fn hell_manifest_trampolines_encode_cleanly() {
    for spec in HELL_MANIFEST_DETOUR_SPECS {
        assert!(
            spec.expected_prologue.len() >= 14,
            "detour '{}' prologue must be >= 14 bytes",
            spec.name
        );
        let tramp: Vec<u8> = encode_original_trampoline(
            spec.expected_prologue,
            0x1_4000_0000 + spec.rva + spec.expected_prologue.len(),
        )
        .expect("trampoline encodes");
        assert_eq!(tramp.len(), spec.expected_prologue.len() + 14);
        assert_eq!(
            &tramp[..spec.expected_prologue.len()],
            spec.expected_prologue
        );
    }

    assert_eq!(
        DETOUR_HUMAN_INIT_APPEARANCE.expected_prologue,
        PROLOGUE_HUMAN_INIT_APPEARANCE_ENTRY
    );
    assert_eq!(
        DETOUR_HUMAN_GET_CURRENT_NAME.expected_prologue,
        PROLOGUE_HUMAN_GET_CURRENT_NAME
    );
    assert_eq!(
        DETOUR_GS_UPDATE_TOD_EFFECTS.expected_prologue,
        PROLOGUE_GS_UPDATE_TOD_EFFECTS
    );
    assert_eq!(HELL_MANIFEST_DETOUR_SPECS.len(), 3);
}

#[test]
fn hell_manifest_signatures_and_offsets_match_client_binary_when_present() {
    let client_exe: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../references/WindowsClient/DreadHunger-Win64-Shipping.exe");
    let Ok(pe): Result<Vec<u8>, std::io::Error> = fs::read(&client_exe) else {
        return;
    };

    for spec in HELL_MANIFEST_DETOUR_SPECS {
        let off: usize = rva_to_file_offset(&pe, spec.rva)
            .unwrap_or_else(|| panic!("detour '{}' RVA 0x{:X} missing", spec.name, spec.rva));
        assert_eq!(
            &pe[off..off + spec.expected_prologue.len()],
            spec.expected_prologue,
            "detour '{}' (0x{:X}) prologue mismatch",
            spec.name,
            spec.rva
        );
    }

    for helper in HELL_MANIFEST_HELPER_SIGNATURES {
        let off: usize = rva_to_file_offset(&pe, helper.rva)
            .unwrap_or_else(|| panic!("helper '{}' RVA 0x{:X} missing", helper.name, helper.rva));
        assert_eq!(
            &pe[off..off + helper.expected.len()],
            helper.expected,
            "helper '{}' (0x{:X}) signature mismatch",
            helper.name,
            helper.rva
        );
    }

    // Cross-check embedded struct offsets locked inside the verified machine-code probes.
    let read_u32 = |sig: &[u8], start: usize| -> usize {
        u32::from_le_bytes(sig[start..start + 4].try_into().expect("4-byte disp")) as usize
    };
    let find_sig = |rva: usize| {
        HELL_MANIFEST_HELPER_SIGNATURES
            .iter()
            .find(|spec| spec.rva == rva)
            .unwrap_or_else(|| panic!("missing helper signature for RVA 0x{rva:X}"))
    };
    let decode_rel32_call = |call_instr_rva: usize, sig: &[u8], call_off: usize| -> usize {
        assert_eq!(sig[call_off], 0xE8, "expected x64 near CALL opcode 0xE8");
        let rel: i32 = i32::from_le_bytes(
            sig[call_off + 1..call_off + 5]
                .try_into()
                .expect("4-byte rel32"),
        );
        let next_ip: i64 = i64::try_from(call_instr_rva + 5).expect("rva fits i64");
        usize::try_from(next_ip + i64::from(rel)).expect("decoded target rva >= 0")
    };

    assert_eq!(
        read_u32(find_sig(RVA_PROBE_HUMAN_MESH).expected, 3),
        OFFSET_HUMAN_MESH
    );
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_CABIN_CLEAR).expected, 3),
        OFFSET_HUMAN_IN_MAIN_SHIP_VOLUME
    );
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_CABIN_SET).expected, 2),
        OFFSET_HUMAN_IN_MAIN_SHIP_VOLUME
    );
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_AVATAR_OVERRIDE).expected, 3),
        OFFSET_HUMAN_AVATAR_OVERRIDE
    );
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_LAST_PLAYER_STATE).expected, 3),
        OFFSET_HUMAN_LAST_PLAYER_STATE
    );
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_ACTIVE_SPELLS).expected, 3),
        OFFSET_GS_ACTIVE_SPELLS
    );
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_PLAYER_ROLE_LIST).expected, 10),
        OFFSET_GAME_INSTANCE_PLAYER_ROLE_LIST
    );
    // `UPostProcessComponent::GetProperties` reads `IInterface_PostProcessVolume (+0x1F8) + 0x560 == 0x758`.
    let pp_iface_blend_weight_disp: usize =
        read_u32(find_sig(RVA_PROBE_POST_PROCESS_WEIGHT).expected, 11);
    assert_eq!(
        0x1F8 + pp_iface_blend_weight_disp,
        OFFSET_POST_PROCESS_BLEND_WEIGHT
    );

    // Confirm `FogDensity` is NEVER hooked/touched while `FogInscatteringColor` &
    // `DirectionalInscatteringColor` are signature-locked.
    assert!(HELL_MANIFEST_HELPER_SIGNATURES
        .iter()
        .all(|spec| !spec.name.contains("FogDensity")));

    // New Blood-Eclipse lighting RVAs, ABIs, and `UpdateTimeOfDayEffects` offset anchors.
    let decode_rel32_jmp = |jmp_instr_rva: usize, sig: &[u8], jmp_off: usize| -> usize {
        assert_eq!(sig[jmp_off], 0xE9, "expected x64 near JMP opcode 0xE9");
        let rel: i32 = i32::from_le_bytes(
            sig[jmp_off + 1..jmp_off + 5]
                .try_into()
                .expect("4-byte rel32"),
        );
        let next_ip: i64 = i64::try_from(jmp_instr_rva + 5).expect("rva fits i64");
        usize::try_from(next_ip + i64::from(rel)).expect("decoded target rva >= 0")
    };

    // `AActor::SetActorRotation` (`0x266FE90`) & `UpdateTimeOfDayEffects` callsite (`0xE2732D`):
    // locks `RootComponent (+0x130)`, `r8b = ETeleportType::None (0)`, and `MoveComponent (0x280E170)`.
    let set_actor_rot_sig = find_sig(RVA_ACTOR_SET_ACTOR_ROTATION);
    assert_eq!(
        read_u32(set_actor_rot_sig.expected, 7),
        OFFSET_ACTOR_ROOT_COMPONENT
    );
    assert_eq!(
        &set_actor_rot_sig.expected[16..21],
        &[0x44, 0x88, 0x44, 0x24, 0x30]
    );
    assert_eq!(
        decode_rel32_call(
            RVA_ACTOR_SET_ACTOR_ROTATION + 45,
            set_actor_rot_sig.expected,
            45
        ),
        RVA_SCENE_COMP_MOVE_COMPONENT
    );
    let tod_rot_call_sig = find_sig(RVA_PROBE_TOD_SET_ACTOR_ROTATION);
    assert_eq!(&tod_rot_call_sig.expected[0..3], &[0x45, 0x33, 0xC0]);
    assert_eq!(UE_TELEPORT_NONE, 0);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_TOD_SET_ACTOR_ROTATION + 10,
            tod_rot_call_sig.expected,
            10
        ),
        RVA_ACTOR_SET_ACTOR_ROTATION
    );

    // `UExponentialHeightFogComponent::SetFogInscatteringColor` (`0x27EF910`, `+0x20C`) and
    // `SetDirectionalInscatteringColor` (`0x27EF580`, `+0x24C`) both tail-jump to `MarkRenderStateDirty`.
    let set_fog_col_sig = find_sig(RVA_FOG_COMP_SET_INSCATTERING_COLOR);
    assert_eq!(
        read_u32(set_fog_col_sig.expected, 7),
        OFFSET_FOG_COMP_INSCATTERING_COLOR
    );
    assert_eq!(
        read_u32(set_fog_col_sig.expected, 61),
        OFFSET_FOG_COMP_INSCATTERING_COLOR
    );
    assert_eq!(
        decode_rel32_jmp(
            RVA_FOG_COMP_SET_INSCATTERING_COLOR + 65,
            set_fog_col_sig.expected,
            65
        ),
        RVA_ACTOR_COMP_MARK_RENDER_STATE_DIRTY
    );

    let set_dir_inscatter_sig = find_sig(RVA_FOG_COMP_SET_DIR_INSCATTERING_COLOR);
    assert_eq!(
        read_u32(set_dir_inscatter_sig.expected, 7),
        OFFSET_FOG_COMP_DIR_INSCATTERING_COLOR
    );
    assert_eq!(
        read_u32(set_dir_inscatter_sig.expected, 61),
        OFFSET_FOG_COMP_DIR_INSCATTERING_COLOR
    );
    assert_eq!(
        decode_rel32_jmp(
            RVA_FOG_COMP_SET_DIR_INSCATTERING_COLOR + 65,
            set_dir_inscatter_sig.expected,
            65
        ),
        RVA_ACTOR_COMP_MARK_RENDER_STATE_DIRTY
    );

    // `ADH_WorldSettings::HeightFog (+0x440)` `TSoftObjectPtr` dereference via `FWeakObjectPtr::Get`
    // (`0x13E6CF0`) at `0xE26230`, plus `AExponentialHeightFog::Component (+0x220)` at `0xE26B53`.
    let fog_soft_sig = find_sig(RVA_PROBE_TOD_HEIGHT_FOG_SOFT_PTR);
    assert_eq!(read_u32(fog_soft_sig.expected, 3), OFFSET_WS_HEIGHT_FOG);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_TOD_HEIGHT_FOG_SOFT_PTR + 19,
            fog_soft_sig.expected,
            19
        ),
        RVA_WEAK_OBJECT_PTR_GET
    );
    let tod_fog_call_sig = find_sig(RVA_PROBE_TOD_FOG_INSCATTERING_CALL);
    assert_eq!(
        read_u32(tod_fog_call_sig.expected, 3),
        OFFSET_SIMPLE_ACTOR_COMPONENT
    );
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_TOD_FOG_INSCATTERING_CALL + 11,
            tod_fog_call_sig.expected,
            11
        ),
        RVA_FOG_COMP_SET_INSCATTERING_COLOR
    );

    // `UKismetMaterialLibrary::SetVectorParameterValue` (`0x29B9FC0`) + `MPC_TOD (+0x318)` + `"LightColor\0"`.
    let _mpc_fn_sig = find_sig(RVA_KISMET_MAT_SET_VECTOR_PARAM);
    let tod_mpc_sig = find_sig(RVA_PROBE_TOD_MPC_SET_VECTOR_CALL);
    assert_eq!(read_u32(tod_mpc_sig.expected, 3), OFFSET_GS_TOD_MPC);
    assert_eq!(read_u32(tod_mpc_sig.expected, 35), OFFSET_GS_TOD_MPC);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_TOD_MPC_SET_VECTOR_CALL + 27,
            tod_mpc_sig.expected,
            27
        ),
        RVA_FNAME_FROM_ANSI
    );
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_TOD_MPC_SET_VECTOR_CALL + 49,
            tod_mpc_sig.expected,
            49
        ),
        RVA_KISMET_MAT_SET_VECTOR_PARAM
    );
    let light_color_disp: i32 = i32::from_le_bytes(
        tod_mpc_sig.expected[19..23]
            .try_into()
            .expect("4-byte RIP disp"),
    );
    let light_color_rva: usize = usize::try_from(
        i64::try_from(RVA_PROBE_TOD_MPC_SET_VECTOR_CALL + 23).expect("rva fits i64")
            + i64::from(light_color_disp),
    )
    .expect("valid string rva");
    let light_color_off: usize =
        rva_to_file_offset(&pe, light_color_rva).expect("LightColor string RVA");
    assert_eq!(
        &pe[light_color_off..light_color_off + PARAM_MPC_LIGHT_COLOR.len()],
        PARAM_MPC_LIGHT_COLOR
    );

    // `ADH_GameStateBase` offsets: `CurrentDirectionalLightColor (+0x378)`, `CurrentSkyLightColor (+0x388)`,
    // and immutable `DefaultLightRotation (+0x364..+0x36C)`.
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_TOD_CURRENT_DIR_COLOR).expected, 4),
        OFFSET_GS_CURRENT_DIR_LIGHT_COLOR
    );
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_TOD_CURRENT_SKY_COLOR).expected, 3),
        OFFSET_GS_CURRENT_SKY_LIGHT_COLOR
    );
    let default_rot_sig = find_sig(RVA_PROBE_TOD_DEFAULT_LIGHT_ROT);
    assert_eq!(
        read_u32(default_rot_sig.expected, 5),
        OFFSET_GS_DEFAULT_LIGHT_ROTATION
    );
    assert_eq!(
        read_u32(default_rot_sig.expected, 25),
        OFFSET_GS_DEFAULT_LIGHT_ROTATION + 8
    );

    // `UPrimitiveComponent::CreateDynamicMaterialInstance` (`0x27D61E0`) locks vtable dispatches
    // to `SetMaterial (+0x568)` & `GetMaterial (+0x560)`, `UMaterialInstanceDynamic::GetPrivateStaticClass`
    // (`0x2E7F850`), and `UObject::ClassPrivate (+0x10)`.
    let create_mid_sig = find_sig(RVA_PRIMITIVE_COMP_CREATE_MID);
    assert_eq!(read_u32(create_mid_sig.expected, 38), 0x568);
    assert_eq!(read_u32(create_mid_sig.expected, 52), 0x560);
    let create_mid_cls_sig = find_sig(RVA_PROBE_CREATE_MID_CLASS_CHECK);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_CREATE_MID_CLASS_CHECK,
            create_mid_cls_sig.expected,
            0
        ),
        RVA_MID_STATIC_CLASS
    );
    assert_eq!(
        usize::from(create_mid_cls_sig.expected[8]),
        OFFSET_UOBJECT_CLASS_PRIVATE
    );
    let _mid_cls_sig = find_sig(RVA_MID_STATIC_CLASS);
    let exec_create_mid_sig = find_sig(RVA_PROBE_EXEC_CREATE_MID_SLOT);
    let create_mid_vtable_slot: usize = read_u32(exec_create_mid_sig.expected, 5);
    assert_eq!(create_mid_vtable_slot, 0x588);

    // Cross-check `UParticleSystemComponent` vtable (`0x3F84D70`) slots `+0x560` (`GetMaterial`),
    // `+0x568` (`SetMaterial`), and `+0x588` (`CreateDynamicMaterialInstance`).
    let read_psc_vtable_rva = |slot_offset: usize| -> usize {
        let vt_off: usize =
            rva_to_file_offset(&pe, 0x03F8_4D70 + slot_offset).expect("PSC vtable slot present");
        let target_va: u64 = u64::from_le_bytes(
            pe[vt_off..vt_off + 8]
                .try_into()
                .expect("8-byte vtable ptr"),
        );
        usize::try_from(target_va - 0x1_4000_0000).expect("valid RVA")
    };
    assert_eq!(read_psc_vtable_rva(0x560), RVA_PSC_GET_MATERIAL);
    assert_eq!(read_psc_vtable_rva(0x568), RVA_PSC_SET_MATERIAL);
    assert_eq!(
        read_psc_vtable_rva(create_mid_vtable_slot),
        RVA_PRIMITIVE_COMP_CREATE_MID
    );

    // `UMaterialInstanceDynamic::SetScalarParameterValue` (`0x2A1E420`) delegates to
    // `SetScalarParameterValueInternal` (`0x2A1E460`) and matches `execSetScalarParameterValue`
    // (`0x2E826B0`: `xmm2` = float value, `rdx` = `FName`, direct call to `0x2A1E420`).
    let set_scalar_sig = find_sig(RVA_MID_SET_SCALAR_PARAM);
    assert_eq!(
        decode_rel32_call(RVA_MID_SET_SCALAR_PARAM + 27, set_scalar_sig.expected, 27),
        RVA_MID_SET_SCALAR_PARAM_INTERNAL
    );
    let exec_set_scalar_sig = find_sig(RVA_PROBE_EXEC_SET_SCALAR_PARAM_CALL);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_EXEC_SET_SCALAR_PARAM_CALL + 25,
            exec_set_scalar_sig.expected,
            25
        ),
        RVA_MID_SET_SCALAR_PARAM
    );

    // `UMaterialInstance::GetMaterial` (`0x2A115A0`) locks `UMaterialInstance::Parent (+0xD0)`.
    let mat_inst_get_sig = find_sig(RVA_MATERIAL_INSTANCE_GET_MATERIAL);
    assert_eq!(
        read_u32(mat_inst_get_sig.expected, 3),
        OFFSET_MATERIAL_INSTANCE_PARENT
    );

    // `FWeakObjectPtr::operator=(const UObject*)` reads `UObject::InternalIndex` at `[rdx+0x0C]`.
    assert_eq!(find_sig(RVA_WEAK_OBJECT_PTR_ASSIGN).expected[16], 0x0C);

    // `AActor::SetActorTickEnabled` tests `PrimaryActorTick.bCanEverTick` (`[rcx+0x32] & 0x02`).
    let set_tick_sig = find_sig(RVA_ACTOR_SET_TICK_ENABLED);
    assert_eq!(&set_tick_sig.expected[10..14], &[0xF6, 0x41, 0x32, 0x02]);
    // `AActor::execSetActorTickEnabled` calls `AActor::SetActorTickEnabled` (`0x266FF00`).
    let exec_tick_sig = find_sig(RVA_PROBE_EXEC_SET_ACTOR_TICK_ENABLED);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_EXEC_SET_ACTOR_TICK_ENABLED + 3,
            exec_tick_sig.expected,
            3
        ),
        RVA_ACTOR_SET_TICK_ENABLED
    );

    // `UParticleSystemComponent` lifecycle helpers (`GetPrivateStaticClass`, `Activate`, `Deactivate`,
    // `DeactivateSystem`, `KillParticlesForced`).
    let _psc_cls_sig = find_sig(RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS);
    let psc_deact_sig = find_sig(RVA_PSC_DEACTIVATE);
    assert_eq!(read_u32(psc_deact_sig.expected, 14), 0x2C0);
    let psc_deact_call_sig = find_sig(RVA_PROBE_PSC_DEACTIVATE_CALL);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_PSC_DEACTIVATE_CALL + 3,
            psc_deact_call_sig.expected,
            3
        ),
        RVA_PSC_DEACTIVATE_SYSTEM
    );
    let _psc_deact_sys_sig = find_sig(RVA_PSC_DEACTIVATE_SYSTEM);
    let _psc_kill_sig = find_sig(RVA_PSC_KILL_PARTICLES_FORCED);
    let _psc_act_sig = find_sig(RVA_PSC_ACTIVATE);
    assert_eq!(
        read_u32(find_sig(RVA_PROBE_PSC_ACTIVATE_TEMPLATE).expected, 3),
        OFFSET_PSC_TEMPLATE
    );
    // `UActorComponent::execActivate` dispatches through vtable slot `+0x270`, and
    // `UParticleSystemComponent` vtable (`0x3F84D70 + 0x270`) points to `RVA_PSC_ACTIVATE`.
    let exec_act_sig = find_sig(RVA_PROBE_EXEC_ACTIVATE_SLOT);
    let act_vtable_slot: usize = read_u32(exec_act_sig.expected, 8);
    assert_eq!(act_vtable_slot, 0x270);
    let psc_vt_off: usize =
        rva_to_file_offset(&pe, 0x03F8_4D70 + act_vtable_slot).expect("PSC vtable slot present");
    let psc_act_va: u64 = u64::from_le_bytes(
        pe[psc_vt_off..psc_vt_off + 8]
            .try_into()
            .expect("8-byte vtable ptr"),
    );
    assert_eq!(
        usize::try_from(psc_act_va - 0x1_4000_0000).expect("valid RVA"),
        RVA_PSC_ACTIVATE
    );

    // `USceneComponent::execSetVisibility` encodes `EVisibilityPropagation` via `setne r8b; inc r8b`
    // (`1` = `DirtyOnly`, `2` = `Propagate`) and calls `USceneComponent::SetVisibility` (`0x28167D0`).
    let _set_vis_sig = find_sig(RVA_SCENE_COMP_SET_VISIBILITY);
    let exec_vis_sig = find_sig(RVA_PROBE_EXEC_SET_VISIBILITY);
    assert_eq!(
        &exec_vis_sig.expected[0..7],
        &[0x41, 0x0F, 0x95, 0xC0, 0x41, 0xFE, 0xC0]
    );
    assert_eq!(SCENE_COMP_VISIBILITY_PROPAGATE, 2);
    assert_eq!(
        decode_rel32_call(RVA_PROBE_EXEC_SET_VISIBILITY + 7, exec_vis_sig.expected, 7),
        RVA_SCENE_COMP_SET_VISIBILITY
    );

    // `USceneComponent::K2_SetWorldLocation` calls `USceneComponent::SetWorldLocation` (`0x28169C0`).
    let _set_loc_sig = find_sig(RVA_SCENE_COMP_SET_WORLD_LOCATION);
    let k2_set_loc_sig = find_sig(RVA_PROBE_K2_SET_WORLD_LOCATION_CALL);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_K2_SET_WORLD_LOCATION_CALL,
            k2_set_loc_sig.expected,
            0
        ),
        RVA_SCENE_COMP_SET_WORLD_LOCATION
    );

    // `AGameStateBase::GetServerWorldTimeSeconds` (`0x2906C70`) locks `UWorld::TimeSeconds (+0x598)`
    // and `AGameStateBase::ServerWorldTimeSecondsDelta (+0x250)`.
    let srv_time_sig = find_sig(RVA_GS_GET_SERVER_WORLD_TIME_SECONDS);
    assert_eq!(
        read_u32(srv_time_sig.expected, 27),
        OFFSET_UWORLD_TIME_SECONDS
    );
    assert_eq!(
        read_u32(srv_time_sig.expected, 35),
        OFFSET_GS_SERVER_WORLD_TIME_DELTA
    );

    // Sanity-clobbered HUD stat recovery setters & `OnRep_Current{Health,Hunger,Warmth}` probes.
    let set_hp_sig = find_sig(RVA_HUMAN_SET_CURRENT_HEALTH);
    assert_eq!(
        read_u32(set_hp_sig.expected, 38),
        OFFSET_HUMAN_CURRENT_HEALTH
    );
    let set_hunger_sig = find_sig(RVA_HUMAN_SET_CURRENT_HUNGER);
    assert_eq!(
        read_u32(set_hunger_sig.expected, 3),
        OFFSET_HUMAN_CURRENT_HUNGER
    );
    let set_warmth_sig = find_sig(RVA_HUMAN_SET_CURRENT_WARMTH);
    assert_eq!(
        read_u32(set_warmth_sig.expected, 3),
        OFFSET_HUMAN_CURRENT_WARMTH
    );

    let onrep_hp_sig = find_sig(RVA_PROBE_ONREP_CURRENT_HEALTH);
    assert_eq!(
        read_u32(onrep_hp_sig.expected, 3),
        OFFSET_HUMAN_CURRENT_SANITY
    );
    assert_eq!(
        read_u32(onrep_hp_sig.expected, 9),
        OFFSET_HUMAN_CURRENT_HEALTH
    );
    assert_eq!(
        read_u32(onrep_hp_sig.expected, 15),
        OFFSET_HUMAN_REAL_CURRENT_HEALTH
    );
    assert_eq!(
        read_u32(onrep_hp_sig.expected, 31),
        OFFSET_HUMAN_FAKE_CURRENT_HEALTH
    );

    let onrep_hunger_sig = find_sig(RVA_PROBE_ONREP_CURRENT_HUNGER);
    assert_eq!(
        read_u32(onrep_hunger_sig.expected, 3),
        OFFSET_HUMAN_CURRENT_SANITY
    );
    assert_eq!(
        read_u32(onrep_hunger_sig.expected, 11),
        OFFSET_HUMAN_CURRENT_HUNGER
    );
    assert_eq!(
        read_u32(onrep_hunger_sig.expected, 19),
        OFFSET_HUMAN_REAL_CURRENT_HUNGER
    );
    assert_eq!(
        read_u32(onrep_hunger_sig.expected, 29),
        OFFSET_HUMAN_FAKE_CURRENT_HUNGER
    );

    let onrep_warmth_sig = find_sig(RVA_PROBE_ONREP_CURRENT_WARMTH);
    assert_eq!(
        read_u32(onrep_warmth_sig.expected, 3),
        OFFSET_HUMAN_CURRENT_SANITY
    );
    assert_eq!(
        read_u32(onrep_warmth_sig.expected, 11),
        OFFSET_HUMAN_CURRENT_WARMTH
    );
    assert_eq!(
        read_u32(onrep_warmth_sig.expected, 19),
        OFFSET_HUMAN_REAL_CURRENT_WARMTH
    );
    assert_eq!(
        read_u32(onrep_warmth_sig.expected, 29),
        OFFSET_HUMAN_FAKE_CURRENT_WARMTH
    );

    // `ADH_HumanCharacter::Tick` (`0xDEED52`) locks `AActor::Role (+0xF0) == ROLE_Authority (3)`
    // (`80 BF F0 00 00 00 03`), gating Listen Server / Standalone host pawn safety.
    let actor_role_sig = find_sig(RVA_PROBE_HUMAN_TICK_ACTOR_ROLE);
    assert_eq!(
        actor_role_sig.expected,
        &[0x80, 0xBF, 0xF0, 0x00, 0x00, 0x00, 0x03]
    );
    assert_eq!(read_u32(actor_role_sig.expected, 2), OFFSET_ACTOR_ROLE);
    assert_eq!(actor_role_sig.expected[6], ROLE_AUTHORITY);

    // `UStaticMeshComponent` helpers (`GetPrivateStaticClass` `0x2EF0E70`, `GetMaterial` `0x2831FC0`)
    // and vtable (`0x386D070`) slots `+0x560` (`GetMaterial`), `+0x568` (`SetMaterial`), `+0x588`
    // (`CreateDynamicMaterialInstance`).
    let _smc_cls_sig = find_sig(RVA_USTATIC_MESH_COMP_STATIC_CLASS);
    let _smc_get_mat_sig = find_sig(RVA_STATIC_MESH_COMP_GET_MATERIAL);
    let read_smc_vtable_rva = |slot_offset: usize| -> usize {
        let vt_off: usize =
            rva_to_file_offset(&pe, 0x0386_D070 + slot_offset).expect("SMC vtable slot present");
        let target_va: u64 = u64::from_le_bytes(
            pe[vt_off..vt_off + 8]
                .try_into()
                .expect("8-byte vtable ptr"),
        );
        usize::try_from(target_va - 0x1_4000_0000).expect("valid RVA")
    };
    assert_eq!(
        read_smc_vtable_rva(0x560),
        RVA_STATIC_MESH_COMP_GET_MATERIAL
    );
    assert_eq!(read_smc_vtable_rva(0x568), RVA_MESH_COMP_SET_MATERIAL);
    assert_eq!(read_smc_vtable_rva(0x588), RVA_PRIMITIVE_COMP_CREATE_MID);

    // `USceneComponent::SetWorldRotation(const FQuat&, bool, FHitResult*, ETeleportType)` (`0x2817000`):
    // forwards `rdx (&FQuat)` -> `GetRelativeRotationFromWorld (0x2809160)` and 5th arg `Teleport`
    // (`[rsp+80h]`) -> `SetRelativeLocationAndRotation (0x2814F40)`.
    let set_rot_sig = find_sig(RVA_SCENE_COMP_SET_WORLD_ROTATION_QUAT);
    assert_eq!(
        decode_rel32_call(
            RVA_SCENE_COMP_SET_WORLD_ROTATION_QUAT + 33,
            set_rot_sig.expected,
            33
        ),
        RVA_SCENE_COMP_GET_REL_ROT_FROM_WORLD
    );
    let set_rot_rel_sig = find_sig(RVA_PROBE_SET_WORLD_ROT_QUAT_CALL_REL);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_SET_WORLD_ROT_QUAT_CALL_REL + 26,
            set_rot_rel_sig.expected,
            26
        ),
        RVA_SCENE_COMP_SET_REL_LOC_AND_ROT
    );

    // `USceneComponent::SetWorldScale3D(FVector)` (`0x2817260`) and `execSetWorldScale3D` (`0x2EC971F`):
    // locks Win64 ABI passing 12-byte `FVector` by hidden pointer in `rdx`.
    let _set_scale_sig = find_sig(RVA_SCENE_COMP_SET_WORLD_SCALE_3D);
    let exec_scale_sig = find_sig(RVA_PROBE_EXEC_SET_WORLD_SCALE_3D);
    assert_eq!(
        &exec_scale_sig.expected[0..5],
        &[0x48, 0x8D, 0x54, 0x24, 0x30]
    );
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_EXEC_SET_WORLD_SCALE_3D + 43,
            exec_scale_sig.expected,
            43
        ),
        RVA_SCENE_COMP_SET_WORLD_SCALE_3D
    );

    // `UMaterialInstanceDynamic::SetVectorParameterValue(FName, FLinearColor)` (`0x2A1E9D0`) and
    // `execSetVectorParameterValue` (`0x2E82A24`): locks `rdx=FName`, `r8=*const FLinearColor`,
    // and delegation to `SetVectorParameterValueInternal` (`0x2A1EA30`).
    let set_vec_sig = find_sig(RVA_MID_SET_VECTOR_PARAM);
    assert_eq!(
        decode_rel32_call(RVA_MID_SET_VECTOR_PARAM + 41, set_vec_sig.expected, 41),
        RVA_MID_SET_VECTOR_PARAM_INTERNAL
    );
    let exec_set_vec_sig = find_sig(RVA_PROBE_EXEC_SET_VECTOR_PARAM_CALL);
    assert_eq!(
        decode_rel32_call(
            RVA_PROBE_EXEC_SET_VECTOR_PARAM_CALL + 38,
            exec_set_vec_sig.expected,
            38
        ),
        RVA_MID_SET_VECTOR_PARAM
    );

    // `USceneComponent::K2_GetComponentToWorld` (`0x280D750`) locks `ComponentToWorld` offsets
    // `Rotation (+0x1C0)`, `Translation (+0x1D0)`, and `Scale3D (+0x1E0)`.
    let c2w_sig = CORE_UE4_HELPER_SIGNATURES
        .iter()
        .find(|spec| spec.rva == RVA_SCENE_COMPONENT_GET_COMPONENT_TO_WORLD)
        .expect("K2_GetComponentToWorld probe present");
    let c2w_off: usize = rva_to_file_offset(&pe, c2w_sig.rva).expect("K2_GetComponentToWorld RVA");
    assert_eq!(
        &pe[c2w_off..c2w_off + c2w_sig.expected.len()],
        c2w_sig.expected
    );
    assert_eq!(read_u32(c2w_sig.expected, 3), OFFSET_SCENE_COMPONENT_QUAT);
    assert_eq!(
        read_u32(c2w_sig.expected, 13),
        OFFSET_SCENE_COMPONENT_TRANSLATION
    );
    assert_eq!(
        read_u32(c2w_sig.expected, 23),
        OFFSET_SCENE_COMPONENT_SCALE_3D
    );
}

#[test]
fn vfx_handoff_takes_over_on_frame_one_even_in_ship_cabin_and_once_per_actor() {
    let mut cooldown: f32 = 0.0;
    let mut alpha: f32 = 0.0;
    let mut vfx_actor_live: bool = false;
    let mut cached_cast_bits: Option<u32> = None;

    // Spell is cast while the local player is INSIDE the ship cabin (`alpha == 0.0`).
    let in_ship_cabin: bool = true;
    let cast1_bits: Option<u32> = Some(100.0_f32.to_bits());
    let want_atmosphere: bool = should_apply_hell_atmosphere(cast1_bits.is_some(), in_ship_cabin);
    assert!(!want_atmosphere);
    alpha = step_visual_alpha(alpha, want_atmosphere, 1.0 / 60.0);
    assert_eq!(alpha, 0.0);

    // Frame 1 MUST immediately scan and take over `BP_HellManifestVFX_C` even while `alpha == 0.0`!
    let cast_changed: bool = cast1_bits.is_some() && cached_cast_bits != cast1_bits;
    let frame1: HellVfxScanDecision = step_hell_vfx_handoff_scan(
        cast1_bits.is_some(),
        vfx_actor_live,
        cast_changed,
        &mut cooldown,
        1.0 / 60.0,
    );
    assert_eq!(frame1, HellVfxScanDecision::ScanAndTakeOver);

    // Simulate finding & weak-tracking the unique VFX actor on frame 1 (tick disabled, snow hidden).
    vfx_actor_live = true;
    cached_cast_bits = cast1_bits;

    // Stay inside ship cabin for 10 seconds (600 frames at 60 FPS): zero redundant scans/takeovers!
    for _ in 0..600 {
        alpha = step_visual_alpha(alpha, false, 1.0 / 60.0);
        assert_eq!(alpha, 0.0);
        let changed: bool = cast1_bits.is_some() && cached_cast_bits != cast1_bits;
        let dec: HellVfxScanDecision = step_hell_vfx_handoff_scan(
            cast1_bits.is_some(),
            vfx_actor_live,
            changed,
            &mut cooldown,
            1.0 / 60.0,
        );
        assert_eq!(dec, HellVfxScanDecision::Skip);
        assert_eq!(cooldown, 0.0);
    }

    // Player steps out onto open deck 10 seconds later: atmosphere ramps cleanly, actor stays taken over.
    for _ in 0..40 {
        alpha = step_visual_alpha(alpha, true, 1.0 / 60.0);
        let changed: bool = cast1_bits.is_some() && cached_cast_bits != cast1_bits;
        assert_eq!(
            step_hell_vfx_handoff_scan(
                cast1_bits.is_some(),
                vfx_actor_live,
                changed,
                &mut cooldown,
                1.0 / 60.0,
            ),
            HellVfxScanDecision::Skip
        );
    }
    assert!(alpha > 0.3);

    // Overlapping recast (`cast2` arrives before old VFX actor finishes destroying) triggers immediate
    // scan on frame 1 so the newly spawned `BP_HellManifestVFX_C` is taken over before 0.1s too.
    let cast2_bits: Option<u32> = Some(250.0_f32.to_bits());
    let changed_cast2: bool = cast2_bits.is_some() && cached_cast_bits != cast2_bits;
    assert!(changed_cast2);
    assert_eq!(
        step_hell_vfx_handoff_scan(
            cast2_bits.is_some(),
            vfx_actor_live,
            changed_cast2,
            &mut cooldown,
            1.0 / 60.0,
        ),
        HellVfxScanDecision::ScanAndTakeOver
    );
    cached_cast_bits = cast2_bits;
    assert_eq!(
        step_hell_vfx_handoff_scan(
            cast2_bits.is_some(),
            vfx_actor_live,
            cached_cast_bits != cast2_bits,
            &mut cooldown,
            1.0 / 60.0,
        ),
        HellVfxScanDecision::Skip
    );

    // Spell expires and VFX actor is destroyed -> skips and resets cooldown cleanly for next cast.
    vfx_actor_live = false;
    cached_cast_bits = None;
    assert_eq!(
        step_hell_vfx_handoff_scan(false, vfx_actor_live, false, &mut cooldown, 1.0 / 60.0),
        HellVfxScanDecision::Skip
    );
    assert_eq!(cooldown, 0.0);

    // Next fresh cast (`cast3`, even with `CastTime == 0.0`) scans immediately on frame 1.
    let cast3_bits: Option<u32> = Some(0.0_f32.to_bits());
    assert_eq!(
        step_hell_vfx_handoff_scan(
            cast3_bits.is_some(),
            false,
            cached_cast_bits != cast3_bits,
            &mut cooldown,
            1.0 / 60.0,
        ),
        HellVfxScanDecision::ScanAndTakeOver
    );
}

#[test]
fn vfx_handoff_replication_delay_retries_before_pure_pak_window() {
    // Rescan interval MUST stay strictly below Dual-Mode Pure-PAK's 0.1s deferral window so a
    // network-delayed `BP_HellManifestVFX_C` actor is always caught before Pure-PAK activates.
    const {
        assert!(HELL_VFX_RESCAN_INTERVAL_SEC > 0.0 && HELL_VFX_RESCAN_INTERVAL_SEC <= 0.03);
    }

    // Simulate `ActiveSpells` arriving at t=0.0 while `BP_HellManifestVFX_C` replicates 1 frame
    // later at 60 FPS (16.67ms): DLL must catch it well before Pure-PAK's 100ms window expires.
    let mut cooldown: f32 = 0.0;
    let dt_60fps: f32 = 1.0 / 60.0;
    let mut scan_times: Vec<f32> = Vec::new();
    for frame in 0..6 {
        let dec: HellVfxScanDecision =
            step_hell_vfx_handoff_scan(true, false, true, &mut cooldown, dt_60fps);
        if dec == HellVfxScanDecision::ScanAndTakeOver {
            scan_times.push(f32::from(u16::try_from(frame).expect("small frame")) * dt_60fps);
        }
    }
    // Frame 0 scans at t=0.0, and at least 2 retries fire strictly before t=0.1s.
    assert_eq!(scan_times.first().copied(), Some(0.0));
    assert!(
        scan_times.iter().filter(|&&t| t > 0.0 && t < 0.1).count() >= 2,
        "expected >= 2 retries before 0.1s, got {scan_times:?}"
    );

    // Non-finite cooldown or negative/NaN delta recovers cleanly without stalling.
    let mut bad_cooldown: f32 = f32::NAN;
    assert_eq!(
        step_hell_vfx_handoff_scan(true, false, true, &mut bad_cooldown, f32::NAN),
        HellVfxScanDecision::ScanAndTakeOver
    );
    assert!(bad_cooldown.is_finite() && bad_cooldown > 0.0);
}

#[test]
fn blood_eclipse_curtain_constants_and_mid_opacity_smoothstep_scaling() {
    // Absolute Blood-Eclipse lighting targets + `1.00` PostProcess + skybox hysteresis + `PS_HellSnow`
    // v2 slot 1 (`MI_HellFogVeil_Inner`, inner `~15 m` mist ring, `1.0`) & slot 2
    // (`MI_HellFogWall_Outer`, outer `~21.5 m` mist ring, `1.45`).
    const {
        assert!(HELL_DIR_LIGHT_TARGET_INTENSITY >= 2.5 && HELL_DIR_LIGHT_TARGET_INTENSITY <= 2.7);
        assert!(HELL_SKY_LIGHT_TARGET_INTENSITY >= 0.50 && HELL_SKY_LIGHT_TARGET_INTENSITY <= 0.60);
        assert!(HELL_POST_PROCESS_MAX_WEIGHT >= 0.99 && HELL_POST_PROCESS_MAX_WEIGHT <= 1.01);
        assert!(HELL_SKY_SWAP_OFF_ALPHA < HELL_SKY_SWAP_ON_ALPHA);
        assert!(HELL_PARTICLES_DRAIN_HIDE_SEC >= 2.0 && HELL_PARTICLES_DRAIN_HIDE_SEC <= 3.0);
        assert!(MAX_APPEARANCE_UPDATES_PER_FRAME == 1);
        assert!(HELL_CURTAIN_VEIL_MATERIAL_SLOT == 1);
        assert!(HELL_CURTAIN_WALL_MATERIAL_SLOT == 2);
    }
    assert!((HELL_POST_PROCESS_MAX_WEIGHT - 1.0).abs() < 1e-6);
    assert!((HELL_CURTAIN_VEIL_BASE_OPACITY_MULT - 1.0).abs() < 1e-6);
    assert!((HELL_CURTAIN_WALL_BASE_OPACITY_MULT - 1.45).abs() < 1e-6);
    assert_eq!(PARAM_CURTAIN_OPACITY_MULT, b"OpacityMult\0");

    // Smoothstep `OpacityMult` scaling is strictly monotonic across `0.0..=1.0`, hits exact peak
    // values at `alpha == 1.0`, and snaps cleanly to `0.0` at/below `HELL_VISUAL_EPSILON`.
    assert_eq!(
        compute_hell_curtain_opacity_mult(HELL_CURTAIN_VEIL_BASE_OPACITY_MULT, 0.0),
        0.0
    );
    assert_eq!(
        compute_hell_curtain_opacity_mult(HELL_CURTAIN_WALL_BASE_OPACITY_MULT, HELL_VISUAL_EPSILON),
        0.0
    );
    assert!(
        (compute_hell_curtain_opacity_mult(HELL_CURTAIN_VEIL_BASE_OPACITY_MULT, 1.0) - 1.0).abs()
            < 1e-6
    );
    assert!(
        (compute_hell_curtain_opacity_mult(HELL_CURTAIN_WALL_BASE_OPACITY_MULT, 1.0) - 1.45).abs()
            < 1e-6
    );
    assert_eq!(compute_hell_curtain_opacity_mult(1.0, f32::NAN), 0.0);
    assert_eq!(compute_hell_curtain_opacity_mult(f32::NAN, 1.0), 0.0);
    assert_eq!(compute_hell_curtain_opacity_mult(-1.0, 1.0), 0.0);

    // Simulate rapid cabin exit (`0 -> 1`) followed by rapid cabin entry (`1 -> 0`) via `smoothstep`:
    // both inner (`~15 m`, `1.0`) and outer (`~21.5 m`, `1.45`) unlit crimson mist layers fade
    // smoothly with zero pop and hit exact 0.
    let mut progress: f32 = 0.0;
    let mut prev_veil: f32 = -1.0;
    let mut prev_wall: f32 = -1.0;
    for _ in 0..25 {
        progress = step_visual_alpha(progress, true, 0.1);
        let eased: f32 = smoothstep_01(progress);
        let veil: f32 =
            compute_hell_curtain_opacity_mult(HELL_CURTAIN_VEIL_BASE_OPACITY_MULT, eased);
        let wall: f32 =
            compute_hell_curtain_opacity_mult(HELL_CURTAIN_WALL_BASE_OPACITY_MULT, eased);
        assert!(veil >= prev_veil - 1e-6);
        assert!(wall >= prev_wall - 1e-6);
        assert!((wall - veil * 1.45).abs() < 1e-5);
        prev_veil = veil;
        prev_wall = wall;
    }
    assert!((prev_veil - 1.0).abs() < 1e-6);
    assert!((prev_wall - 1.45).abs() < 1e-6);

    for _ in 0..25 {
        progress = step_visual_alpha(progress, false, 0.1);
        let eased: f32 = if progress <= HELL_VISUAL_EPSILON {
            0.0
        } else {
            smoothstep_01(progress)
        };
        let veil: f32 =
            compute_hell_curtain_opacity_mult(HELL_CURTAIN_VEIL_BASE_OPACITY_MULT, eased);
        let wall: f32 =
            compute_hell_curtain_opacity_mult(HELL_CURTAIN_WALL_BASE_OPACITY_MULT, eased);
        assert!(veil <= prev_veil + 1e-6);
        assert!(wall <= prev_wall + 1e-6);
        prev_veil = veil;
        prev_wall = wall;
    }
    assert_eq!(prev_veil, 0.0);
    assert_eq!(prev_wall, 0.0);

    // Slot eligibility guard prevents clobbering legacy `PS_HellSnow` slots while allowing exact
    // `MI_HellFog*` creation or reusing an existing `MID` whose parent is `MI_HellFog*`.
    let veil_asset_ptr: usize = 0x2000_1000;
    let veil_dynamic_inst: usize = 0x2000_2000;
    let legacy_snowflake: usize = 0x2000_3000;
    assert_eq!(
        classify_curtain_mid_slot_action(0, veil_asset_ptr, false),
        CurtainMidSlotAction::Skip
    );
    assert_eq!(
        classify_curtain_mid_slot_action(veil_asset_ptr, 0, false),
        CurtainMidSlotAction::Skip
    );
    assert_eq!(
        classify_curtain_mid_slot_action(legacy_snowflake, veil_asset_ptr, false),
        CurtainMidSlotAction::Skip
    );
    assert_eq!(
        classify_curtain_mid_slot_action(veil_asset_ptr, veil_asset_ptr, false),
        CurtainMidSlotAction::CreateDynamicMid
    );
    assert_eq!(
        classify_curtain_mid_slot_action(veil_dynamic_inst, veil_asset_ptr, true),
        CurtainMidSlotAction::ReuseExistingMid
    );
}

#[test]
fn zombie_active_spells_expire_by_tier_duration_and_vfx_destruction() {
    // Exact tier durations: T1(2)=30s, T2(3)=60s, T3(4)=90s, unknown fallback=90s.
    assert_eq!(hell_manifest_tier_duration_sec(2), 30.0);
    assert_eq!(hell_manifest_tier_duration_sec(3), 60.0);
    assert_eq!(hell_manifest_tier_duration_sec(4), 90.0);
    assert_eq!(hell_manifest_tier_duration_sec(0), 90.0);

    let t1: ActiveHellSpell = ActiveHellSpell {
        cast_tier: 2,
        cast_time: 100.0,
    };
    let t2: ActiveHellSpell = ActiveHellSpell {
        cast_tier: 3,
        cast_time: 100.0,
    };
    let t3: ActiveHellSpell = ActiveHellSpell {
        cast_tier: 4,
        cast_time: 100.0,
    };

    // Inside duration + grace: still live.
    assert!(!is_hell_spell_expired_by_time(
        t1,
        100.0 + 30.0 + HELL_MANIFEST_EXPIRY_GRACE_SEC
    ));
    assert!(!is_hell_spell_expired_by_time(t2, 161.4));
    assert!(!is_hell_spell_expired_by_time(t3, 191.4));

    // Past duration + 1.5 s grace: expired even if zombie lingers in `ActiveSpells` (`SetIsThrall 0`).
    assert!(is_hell_spell_expired_by_time(t1, 131.6));
    assert!(is_hell_spell_expired_by_time(t2, 161.6));
    assert!(is_hell_spell_expired_by_time(t3, 191.6));

    // Uninitialized/non-finite clock fails safe (never kills a live cast prematurely).
    assert!(!is_hell_spell_expired_by_time(t1, 0.0));
    assert!(!is_hell_spell_expired_by_time(t1, -5.0));
    assert!(!is_hell_spell_expired_by_time(t1, f32::NAN));

    // Large backward server-clock jump (> 30 s) invalidates stale cast.
    assert!(is_hell_spell_expired_by_time(t3, 69.0));
    assert!(!is_hell_spell_expired_by_time(t3, 99.5));

    // `select_live_hell_spell` skips expired zombies and selects a newer live recast.
    let newer_t1: ActiveHellSpell = ActiveHellSpell {
        cast_tier: 2,
        cast_time: 150.0,
    };
    assert_eq!(
        select_live_hell_spell(&[t1, newer_t1], 155.0, None),
        Some(newer_t1)
    );
    assert_eq!(select_live_hell_spell(&[t1], 135.0, None), None);

    // VFX-destroyed cutoff immediately suppresses the ended cast AND any older lingering zombie,
    // while still permitting a strictly newer recast (`cast_time > cutoff`).
    assert_eq!(select_live_hell_spell(&[t3], 130.0, Some(100.0)), None);
    assert_eq!(
        select_live_hell_spell(&[t3, newer_t1], 155.0, Some(100.0)),
        Some(newer_t1)
    );
    assert_eq!(
        select_live_hell_spell(&[t3, newer_t1], 160.0, Some(150.0)),
        None
    );
}

#[test]
fn thrall_to_explorer_mid_spell_flip_and_expiry_restores_cleanly() {
    // Reproduces the exact bug scenario: Thrall casts T1 `錯乱` (30s) at t=200.0, runs console
    // `SetIsThrall 0` mid-spell (leaving a zombie entry in `ActiveSpells`), and then server
    // destroys `BP_HellManifestVFX_C` / duration elapses.
    let cast: ActiveHellSpell = ActiveHellSpell {
        cast_tier: 2,
        cast_time: 200.0,
    };
    let mut progress: f32 = 0.0;
    let mut particles_phase: HellParticlesPhase = HellParticlesPhase::Hidden;
    let mut drain_elapsed: f32 = 0.0;
    let mut ended_vfx_cutoff: Option<f32> = None;

    // Phase 1 (t=200..203): Casting as Thrall off-cabin -> atmosphere & particles ON, scramble OFF.
    for tick in 0..30 {
        let now: f32 = 200.0 + f32::from(u16::try_from(tick).expect("small")) * 0.1;
        let live: Option<ActiveHellSpell> = select_live_hell_spell(&[cast], now, ended_vfx_cutoff);
        assert_eq!(live, Some(cast));
        let want_atmo: bool = should_apply_hell_atmosphere(live.is_some(), false);
        let want_scramble: bool =
            should_apply_hell_hallucination(live.is_some(), true, LocalFaction::Thrall, false);
        assert!(want_atmo);
        assert!(!want_scramble);
        progress = step_visual_alpha(progress, want_atmo, 0.1);
        let eased: f32 = smoothstep_01(progress);
        let action: HellParticlesAction = step_hell_particles_action(
            want_atmo && eased > 0.001,
            particles_phase,
            eased,
            &mut drain_elapsed,
            0.1,
        );
        if tick == 0 {
            assert_eq!(action, HellParticlesAction::ActivateAndFollow);
            particles_phase = HellParticlesPhase::Active;
        } else {
            assert_eq!(action, HellParticlesAction::FollowOnly);
        }
    }
    assert!((progress - 1.0).abs() < 1e-6);

    // Phase 2 (t=205): Console `SetIsThrall 0` -> becomes Explorer mid-spell -> scramble turns ON!
    let live_mid: Option<ActiveHellSpell> =
        select_live_hell_spell(&[cast], 205.0, ended_vfx_cutoff);
    assert_eq!(live_mid, Some(cast));
    assert!(should_apply_hell_atmosphere(live_mid.is_some(), false));
    assert!(should_apply_hell_hallucination(
        live_mid.is_some(),
        true,
        LocalFaction::Explorer,
        false
    ));

    // Phase 3 (t=230.0): Server `cleanupHellCast` destroys `BP_HellManifestVFX_C` while zombie
    // `cast` remains in `ActiveSpells` -> VFX cutoff fires IMMEDIATELY on frame 1!
    ended_vfx_cutoff = Some(cast.cast_time);
    let live_after_vfx: Option<ActiveHellSpell> =
        select_live_hell_spell(&[cast], 230.0, ended_vfx_cutoff);
    assert_eq!(live_after_vfx, None);
    let want_atmo_after: bool = should_apply_hell_atmosphere(live_after_vfx.is_some(), false);
    let want_scramble_after: bool = should_apply_hell_hallucination(
        live_after_vfx.is_some(),
        true,
        LocalFaction::Explorer,
        false,
    );
    assert!(!want_atmo_after);
    assert!(!want_scramble_after);

    // Particles gently deactivate (`Deactivate()` only, no 1-frame pop!), stay visible while
    // draining, and hide only after `eased == 0.0` AND `>= 2.5 s` elapsed.
    assert_eq!(
        step_hell_particles_action(
            false,
            particles_phase,
            smoothstep_01(progress),
            &mut drain_elapsed,
            0.1,
        ),
        HellParticlesAction::DeactivateGentle
    );
    particles_phase = HellParticlesPhase::Draining;

    let mut hid_at_step: Option<usize> = None;
    for step in 0..30 {
        progress = step_visual_alpha(progress, want_atmo_after, 0.1);
        let eased: f32 = if progress <= 0.001 {
            0.0
        } else {
            smoothstep_01(progress)
        };
        let act: HellParticlesAction =
            step_hell_particles_action(false, particles_phase, eased, &mut drain_elapsed, 0.1);
        if act == HellParticlesAction::HideAfterDrain {
            particles_phase = HellParticlesPhase::Hidden;
            hid_at_step = Some(step);
        }
    }
    assert_eq!(progress, 0.0);
    assert_eq!(particles_phase, HellParticlesPhase::Hidden);
    assert!(
        hid_at_step.is_some_and(|s| s >= 24),
        "particles hid too early before 2.5s drain: {hid_at_step:?}"
    );
    assert_eq!(
        step_hell_particles_action(false, particles_phase, 0.0, &mut drain_elapsed, 0.1),
        HellParticlesAction::Idle
    );

    // Backup guard: even if VFX destruction were never observed (`ended_vfx_cutoff == None`),
    // timeout past `200.0 + 30.0 + 1.5` STILL ends the zombie cast cleanly (while `229.0` is live).
    assert_eq!(select_live_hell_spell(&[cast], 229.0, None), Some(cast));
    assert_eq!(select_live_hell_spell(&[cast], 231.6, None), None);
}

#[test]
fn particle_action_gentle_drain_sky_hysteresis_and_world_pos_validation() {
    let mut drain: f32 = 0.0;
    assert_eq!(
        step_hell_particles_action(false, HellParticlesPhase::Hidden, 0.0, &mut drain, 0.1),
        HellParticlesAction::Idle
    );
    assert_eq!(
        step_hell_particles_action(true, HellParticlesPhase::Hidden, 0.1, &mut drain, 0.1),
        HellParticlesAction::ActivateAndFollow
    );
    assert_eq!(
        step_hell_particles_action(true, HellParticlesPhase::Active, 0.5, &mut drain, 0.1),
        HellParticlesAction::FollowOnly
    );
    assert_eq!(
        step_hell_particles_action(false, HellParticlesPhase::Active, 0.8, &mut drain, 0.1),
        HellParticlesAction::DeactivateGentle
    );
    // While fading out (`< 2.5s`), stay visible and draining; re-entering off-cabin resumes cleanly.
    assert_eq!(
        step_hell_particles_action(false, HellParticlesPhase::Draining, 0.0, &mut drain, 0.2),
        HellParticlesAction::Draining
    );
    assert_eq!(
        step_hell_particles_action(true, HellParticlesPhase::Draining, 0.2, &mut drain, 0.1),
        HellParticlesAction::ActivateAndFollow
    );
    assert_eq!(drain, 0.0);

    // Fog-veiled skybox hysteresis (`>= 0.45` on, `<= 0.35` off, hold inside `0.35..0.45`).
    assert!(!step_hell_sky_swapped(false, 0.0));
    assert!(!step_hell_sky_swapped(false, 0.449));
    assert!(step_hell_sky_swapped(false, 0.45));
    assert!(step_hell_sky_swapped(true, 0.45));
    assert!(step_hell_sky_swapped(true, 0.40));
    assert!(step_hell_sky_swapped(true, 0.351));
    assert!(!step_hell_sky_swapped(true, 0.35));
    assert!(!step_hell_sky_swapped(true, 0.0));
    assert!(!step_hell_sky_swapped(true, f32::NAN));

    assert!(!is_valid_world_position([0.0, 0.0, 0.0]));
    assert!(!is_valid_world_position([0.1, 0.1, 0.1]));
    assert!(!is_valid_world_position([f32::NAN, 100.0, 200.0]));
    assert!(!is_valid_world_position([f32::INFINITY, 0.0, 0.0]));
    assert!(is_valid_world_position([1250.0, -4800.0, 320.0]));
}

#[test]
fn sanity_clobbered_hud_stat_recovery_restores_only_after_full_sanity() {
    // Authority guard blocks Listen Server / Standalone host pawns (`ROLE_Authority = 3`).
    assert!(!should_sync_sanity_hud_for_role(ROLE_AUTHORITY));
    assert!(should_sync_sanity_hud_for_role(2));

    // While insane (`CurrentSanity < 0.999`), never trigger restore; suppress real non-fake stats.
    assert!(!should_restore_sanity_clobbered_stat(0.0, 0.0, 100.0, 0.0));
    assert!(!should_restore_sanity_clobbered_stat(0.5, 0.0, 100.0, 0.0));
    assert!(!should_restore_sanity_clobbered_stat(0.99, 0.0, 100.0, 0.0));
    assert!(should_suppress_sanity_hud_stat(0.0, 100.0, 0.0));
    assert!(!should_suppress_sanity_hud_stat(0.0, 0.0, 0.0));
    assert!(!should_suppress_sanity_hud_stat(1.0, 100.0, 0.0));

    // Once sanity recovers to `1.0`, restore clobbered HP (100), Hunger (1.5), and small Warmth (0.05).
    assert!(should_restore_sanity_clobbered_stat(1.0, 0.0, 100.0, 0.0));
    assert!(should_restore_sanity_clobbered_stat(1.0, 0.0, 1.5, 0.0));
    assert!(should_restore_sanity_clobbered_stat(1.0, 0.0, 0.05, 0.0));

    // Already synchronized, listen-server real damage (`cur=60, real=100`), or truly 0 HP -> no-op.
    assert!(!should_restore_sanity_clobbered_stat(
        1.0, 100.0, 100.0, 0.0
    ));
    assert!(!should_restore_sanity_clobbered_stat(1.0, 60.0, 100.0, 0.0));
    assert!(!should_restore_sanity_clobbered_stat(1.0, 0.0, 0.0, 0.0));
    assert!(!should_restore_sanity_clobbered_stat(
        f32::NAN,
        0.0,
        100.0,
        0.0
    ));
    assert!(!should_restore_sanity_clobbered_stat(
        1.0,
        0.0,
        f32::INFINITY,
        0.0
    ));
}
