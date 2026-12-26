use std::fs;
use std::path::PathBuf;

use dh_client_totem_spells::consts::hell_manifest::{
    HELL_FOG_VEIL_MATERIAL_PATH, HELL_FOG_WALL_MATERIAL_PATH, HELL_MANIFEST_VFX_CLASS_PATH,
    HELL_SKY_FADE_MATERIAL_PATH, HELL_SKY_MATERIAL_PATH, HELL_SKY_SPHERE_MESH_PATH,
    HELL_SKY_TEXTURE_PATH, HELL_SNOW_PARTICLE_SYSTEM_PATH, HELL_SNOW_VANILLA_MATERIAL_PATHS,
    HELL_SUN_CORE_MATERIAL_PATH, HELL_SUN_CORE_TEXTURE_PATH, HELL_SUN_EMBER_MATERIAL_PATH,
    HELL_SUN_HALO_MATERIAL_PATH, HELL_SUN_HALO_TEXTURE_PATH, HELL_SUN_PARTICLE_SYSTEM_PATH,
    HELL_SUN_PLANE_MESH_PATH, HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH, SKY_DOME_CLASS_PATH,
};
use dh_client_totem_spells::consts::preload::{
    DETOUR_DH_GAME_INSTANCE_INIT, DETOUR_DH_GAME_INSTANCE_SHUTDOWN, FUOBJECT_FLAG_ROOT_SET,
    MAX_PRELOAD_ROLE_MESHES, MAX_ROOTED_PRELOAD_OBJECTS, OFFSET_ROLE_DATA_MESH,
    PRELOAD_HELPER_SIGNATURES, PRELOAD_LOAD_FLAGS, PROLOGUE_DH_GAME_INSTANCE_INIT,
    PROLOGUE_DH_GAME_INSTANCE_SHUTDOWN, RVA_PROBE_ROLE_DATA_MESH, UE_LOAD_NO_WARN, UE_LOAD_QUIET,
};
use dh_client_totem_spells::consts::ue4::FUOBJECT_FLAG_INVALID_MASK;
use dh_client_totem_spells::{
    can_clear_root_flag, encode_original_trampoline, encode_utf16_nul, should_record_newly_rooted,
    HellPreloadSummary,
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
fn preload_capacity_covers_all_hell_assets_and_role_meshes() {
    // Hell Manifest: VFX class + CDO + PS_HellSnow + PS_HellSun + MI_HellSky + T_HellSky_Panorama +
    // T_HellSun_Core + T_HellSun_HaloSwirl + BP_SkyDome_C + 2 unlit crimson mist MICs + 3 vanilla
    // particle materials + 5 sky/sun overlay materials (`Widget3DPassThrough`, `MI_HellSkyFade`,
    // `MI_HellSunCore`, `MI_HellSunHaloSwirl`, `MI_HellSunEmber`) + 2 overlay meshes
    // (`SM_Fog_Sphere1`, `/Engine/BasicShapes/Plane`) + up to 16 role meshes = 37.
    let hell_required: usize =
        9 + 2 + HELL_SNOW_VANILLA_MATERIAL_PATHS.len() + 5 + 2 + MAX_PRELOAD_ROLE_MESHES;
    assert_eq!(hell_required, 37);
    assert!(MAX_ROOTED_PRELOAD_OBJECTS >= hell_required);
    const {
        assert!(MAX_ROOTED_PRELOAD_OBJECTS == 64);
    }
    assert_eq!(FUOBJECT_FLAG_ROOT_SET, 1 << 30);
    assert_eq!(FUOBJECT_FLAG_ROOT_SET & FUOBJECT_FLAG_INVALID_MASK, 0);
    assert_eq!(PRELOAD_LOAD_FLAGS, UE_LOAD_NO_WARN | UE_LOAD_QUIET);
    assert_eq!(HellPreloadSummary::default().newly_rooted, 0);
    assert_eq!(HellPreloadSummary::default().curtain_materials_loaded, 0);
    assert_eq!(
        HellPreloadSummary::default().sky_overlay_materials_loaded,
        0
    );
    assert_eq!(HellPreloadSummary::default().sky_overlay_meshes_loaded, 0);
    assert_eq!(HellPreloadSummary::default().role_meshes_rooted, 0);
}

#[test]
fn encode_utf16_nul_terminates_ue4_asset_paths() {
    let hell_game_paths: [&str; 15] = [
        HELL_MANIFEST_VFX_CLASS_PATH,
        HELL_SNOW_PARTICLE_SYSTEM_PATH,
        HELL_SUN_PARTICLE_SYSTEM_PATH,
        HELL_SKY_MATERIAL_PATH,
        HELL_SKY_TEXTURE_PATH,
        HELL_SUN_CORE_TEXTURE_PATH,
        HELL_SUN_HALO_TEXTURE_PATH,
        HELL_FOG_VEIL_MATERIAL_PATH,
        HELL_FOG_WALL_MATERIAL_PATH,
        SKY_DOME_CLASS_PATH,
        HELL_SKY_SPHERE_MESH_PATH,
        HELL_SKY_FADE_MATERIAL_PATH,
        HELL_SUN_CORE_MATERIAL_PATH,
        HELL_SUN_HALO_MATERIAL_PATH,
        HELL_SUN_EMBER_MATERIAL_PATH,
    ];
    for path in hell_game_paths
        .iter()
        .chain(HELL_SNOW_VANILLA_MATERIAL_PATHS.iter())
    {
        let encoded: Vec<u16> = encode_utf16_nul(path);
        assert_eq!(encoded.last().copied(), Some(0));
        assert_eq!(encoded.len(), path.len() + 1);
        assert!(path.starts_with("/Game/"));
        assert!(path.contains('.'));
    }

    for engine_path in [
        HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH,
        HELL_SUN_PLANE_MESH_PATH,
    ] {
        let encoded: Vec<u16> = encode_utf16_nul(engine_path);
        assert_eq!(encoded.last().copied(), Some(0));
        assert_eq!(encoded.len(), engine_path.len() + 1);
        assert!(engine_path.starts_with("/Engine/"));
        assert!(engine_path.contains('.'));
    }

    // Verify PS_HellSnow v2 unlit crimson mist materials are preloaded and legacy lit/radial ones dropped.
    assert!(HELL_SNOW_VANILLA_MATERIAL_PATHS
        .iter()
        .any(|p| p.ends_with("M_LanternGlow.M_LanternGlow")));
    assert!(HELL_SNOW_VANILLA_MATERIAL_PATHS
        .iter()
        .any(|p| p.ends_with("M_smoke_subUV_unlit.M_smoke_subUV_unlit")));
    assert!(HELL_SNOW_VANILLA_MATERIAL_PATHS
        .iter()
        .any(|p| p.ends_with("M_SnowFlake.M_SnowFlake")));
    assert!(!HELL_SNOW_VANILLA_MATERIAL_PATHS
        .iter()
        .any(|p| p.ends_with("M_smoke_subUV.M_smoke_subUV") || p.contains("M_Radial_Gradient")));
}

#[test]
fn root_set_ownership_and_cleanup_guards() {
    // Only record when our fetch_or actually flipped RootSet from 0 -> 1.
    assert!(should_record_newly_rooted(0, FUOBJECT_FLAG_ROOT_SET));
    assert!(should_record_newly_rooted(
        0x0000_0001,
        FUOBJECT_FLAG_ROOT_SET
    ));
    assert!(!should_record_newly_rooted(
        FUOBJECT_FLAG_ROOT_SET,
        FUOBJECT_FLAG_ROOT_SET
    ));

    // Only clear when slot still holds exact object, is live, and still has RootSet.
    let obj: usize = 0x0000_0200_1234_5670;
    assert!(can_clear_root_flag(
        obj,
        obj,
        FUOBJECT_FLAG_ROOT_SET,
        FUOBJECT_FLAG_INVALID_MASK,
        FUOBJECT_FLAG_ROOT_SET
    ));
    assert!(!can_clear_root_flag(
        0,
        0,
        FUOBJECT_FLAG_ROOT_SET,
        FUOBJECT_FLAG_INVALID_MASK,
        FUOBJECT_FLAG_ROOT_SET
    ));
    assert!(!can_clear_root_flag(
        obj + 0x10,
        obj,
        FUOBJECT_FLAG_ROOT_SET,
        FUOBJECT_FLAG_INVALID_MASK,
        FUOBJECT_FLAG_ROOT_SET
    ));
    assert!(!can_clear_root_flag(
        obj,
        obj,
        FUOBJECT_FLAG_ROOT_SET | 0x2000_0000, // PendingKill
        FUOBJECT_FLAG_INVALID_MASK,
        FUOBJECT_FLAG_ROOT_SET
    ));
    assert!(!can_clear_root_flag(
        obj,
        obj,
        FUOBJECT_FLAG_ROOT_SET | 0x1000_0000, // Unreachable
        FUOBJECT_FLAG_INVALID_MASK,
        FUOBJECT_FLAG_ROOT_SET
    ));
    assert!(!can_clear_root_flag(
        obj,
        obj,
        0,
        FUOBJECT_FLAG_INVALID_MASK,
        FUOBJECT_FLAG_ROOT_SET
    ));
}

#[test]
fn preload_trampolines_encode_cleanly() {
    assert!(PROLOGUE_DH_GAME_INSTANCE_INIT.len() >= 14);
    assert!(PROLOGUE_DH_GAME_INSTANCE_SHUTDOWN.len() >= 14);
    let t_init: Vec<u8> = encode_original_trampoline(
        PROLOGUE_DH_GAME_INSTANCE_INIT,
        0x1_40E0_F080 + PROLOGUE_DH_GAME_INSTANCE_INIT.len(),
    )
    .expect("Init trampoline should encode");
    assert_eq!(t_init.len(), PROLOGUE_DH_GAME_INSTANCE_INIT.len() + 14);

    let t_shutdown: Vec<u8> = encode_original_trampoline(
        PROLOGUE_DH_GAME_INSTANCE_SHUTDOWN,
        0x1_40E1_F360 + PROLOGUE_DH_GAME_INSTANCE_SHUTDOWN.len(),
    )
    .expect("Shutdown trampoline should encode");
    assert_eq!(
        t_shutdown.len(),
        PROLOGUE_DH_GAME_INSTANCE_SHUTDOWN.len() + 14
    );
}

#[test]
fn preload_signatures_match_vanilla_client_executable_when_present() {
    let client_exe: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../references/WindowsClient/DreadHunger-Win64-Shipping.exe");
    let Ok(pe): Result<Vec<u8>, std::io::Error> = fs::read(&client_exe) else {
        return;
    };

    for spec in PRELOAD_HELPER_SIGNATURES {
        let off: usize = rva_to_file_offset(&pe, spec.rva)
            .unwrap_or_else(|| panic!("RVA 0x{:X} missing for {}", spec.rva, spec.name));
        let actual: &[u8] = &pe[off..off + spec.expected.len()];
        assert_eq!(
            actual, spec.expected,
            "preload helper '{}' signature mismatch at 0x{:X}",
            spec.name, spec.rva
        );
    }

    for spec in [
        &DETOUR_DH_GAME_INSTANCE_INIT,
        &DETOUR_DH_GAME_INSTANCE_SHUTDOWN,
    ] {
        let off: usize = rva_to_file_offset(&pe, spec.rva)
            .unwrap_or_else(|| panic!("RVA 0x{:X} missing for {}", spec.rva, spec.name));
        let actual: &[u8] = &pe[off..off + spec.expected_prologue.len()];
        assert_eq!(
            actual, spec.expected_prologue,
            "preload detour '{}' prologue mismatch at 0x{:X}",
            spec.name, spec.rva
        );
    }

    let role_mesh_probe = PRELOAD_HELPER_SIGNATURES
        .iter()
        .find(|spec| spec.rva == RVA_PROBE_ROLE_DATA_MESH)
        .expect("RoleData::Mesh probe present");
    let role_mesh_disp: usize = u32::from_le_bytes(
        role_mesh_probe.expected[3..7]
            .try_into()
            .expect("4-byte disp"),
    ) as usize;
    assert_eq!(role_mesh_disp, OFFSET_ROLE_DATA_MESH);
}
