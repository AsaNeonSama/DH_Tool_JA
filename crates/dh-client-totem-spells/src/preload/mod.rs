//! Startup game-thread preloader and `RootSet` guard for `TS_HellManifest` VFX & crew role meshes.
//!
//! Hooks `UDH_GameInstance::Init` (`0xE0F080`) once at startup to load Hell Manifest skybox,
//! crimson mist, and crewmate skeletal meshes while the splash screen is active, atomically sets
//! `EInternalObjectFlags::RootSet` (`0x4000_0000`) on objects we load (leaving engine-owned
//! `RootSet` bits alone), and cleanly clears our bits inside `UDH_GameInstance::Shutdown`
//! (`0xE1F360`).

#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
#[cfg(windows)]
use std::time::Instant;

#[cfg(windows)]
use crate::consts::grimoire::{OFFSET_UCLASS_CDO, RVA_STATIC_LOAD_OBJECT};
#[cfg(windows)]
use crate::consts::hell_manifest::{
    HELL_FOG_VEIL_MATERIAL_PATH, HELL_FOG_WALL_MATERIAL_PATH, HELL_MANIFEST_VFX_CLASS_PATH,
    HELL_SKY_FADE_MATERIAL_PATH, HELL_SKY_MATERIAL_PATH, HELL_SKY_SPHERE_MESH_PATH,
    HELL_SKY_TEXTURE_PATH, HELL_SNOW_PARTICLE_SYSTEM_PATH, HELL_SNOW_VANILLA_MATERIAL_PATHS,
    HELL_SUN_CORE_MATERIAL_PATH, HELL_SUN_CORE_TEXTURE_PATH, HELL_SUN_EMBER_MATERIAL_PATH,
    HELL_SUN_HALO_MATERIAL_PATH, HELL_SUN_HALO_TEXTURE_PATH, HELL_SUN_PARTICLE_SYSTEM_PATH,
    HELL_SUN_PLANE_MESH_PATH, HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH,
    OFFSET_GAME_INSTANCE_PLAYER_ROLE_LIST, RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
    SKY_DOME_CLASS_PATH,
};
#[cfg(windows)]
use crate::consts::preload::{
    DETOUR_DH_GAME_INSTANCE_INIT, DETOUR_DH_GAME_INSTANCE_SHUTDOWN, FUOBJECT_FLAG_ROOT_SET,
    MAX_PRELOAD_ROLE_MESHES, MAX_ROOTED_PRELOAD_OBJECTS, OFFSET_ROLE_DATA_MESH,
    PRELOAD_HELPER_SIGNATURES, PRELOAD_LOAD_FLAGS, RVA_UCLASS_STATIC_CLASS,
    RVA_UPARTICLE_SYSTEM_STATIC_CLASS, RVA_USTATIC_MESH_STATIC_CLASS, RVA_UTEXTURE2D_STATIC_CLASS,
};
#[cfg(windows)]
use crate::consts::ue4::{
    FUOBJECT_FLAG_INVALID_MASK, FUOBJECT_ITEM_STRIDE, OFFSET_FUOBJECT_ITEM_FLAGS,
    OFFSET_FUOBJECT_ITEM_OBJECT, OFFSET_UOBJECT_INTERNAL_INDEX, RVA_GUOBJECT_ARRAY_NUM_ELEMENTS,
    RVA_GUOBJECT_ARRAY_OBJECTS, UOBJECT_ARRAY_CHUNK_SHIFT, UOBJECT_ARRAY_SLOT_MASK,
};
#[cfg(windows)]
use crate::grimoire::ue4_ui::{is_plausible_aligned_ptr, query_static_class};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::verify_image_signature;
#[cfg(windows)]
use crate::spells::is_uobject_alive;
#[cfg(windows)]
use crate::structs::patch::DetourBinding;
#[cfg(windows)]
use crate::structs::preload::HellPreloadSummary;
#[cfg(windows)]
use crate::structs::ue4::UeTArrayUsize;

/// Cached image base of `DreadHunger-Win64-Shipping.exe` for preload hooks.
#[cfg(windows)]
static PRELOAD_MODULE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline address for `UDH_GameInstance::Init`.
#[cfg(windows)]
static ORIG_GAME_INSTANCE_INIT: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline address for `UDH_GameInstance::Shutdown`.
#[cfg(windows)]
static ORIG_GAME_INSTANCE_SHUTDOWN: AtomicUsize = AtomicUsize::new(0);

/// Ensures startup asset preloading executes at most once per client process.
#[cfg(windows)]
static PRELOAD_ATTEMPTED: AtomicBool = AtomicBool::new(false);

/// Number of populated entries in [`ROOTED_OBJECT_PTRS`] / [`ROOTED_OBJECT_INDICES`].
#[cfg(windows)]
static ROOTED_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Raw `UObject*` pointers whose `RootSet` bit was flipped `0 -> 1` by this preloader.
#[cfg(windows)]
static ROOTED_OBJECT_PTRS: [AtomicUsize; MAX_ROOTED_PRELOAD_OBJECTS] =
    [const { AtomicUsize::new(0) }; MAX_ROOTED_PRELOAD_OBJECTS];

/// Matching `UObject::InternalIndex` slots for [`ROOTED_OBJECT_PTRS`].
#[cfg(windows)]
static ROOTED_OBJECT_INDICES: [AtomicI32; MAX_ROOTED_PRELOAD_OBJECTS] =
    [const { AtomicI32::new(-1) }; MAX_ROOTED_PRELOAD_OBJECTS];

/// Preloaded `BP_HellManifestVFX_C` `UClass*` pointer cached at game startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_VFX_CLASS: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `MI_HellSky` `UMaterialInterface*` pointer cached at game startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_SKY_MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `BP_SkyDome_C` `UClass*` pointer cached at game startup (0 if absent).
#[cfg(windows)]
static CACHED_SKY_DOME_CLASS: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `MI_HellFogVeil_Inner` `UMaterialInterface*` pointer cached at startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_FOG_VEIL_MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `MI_HellFogWall_Outer` `UMaterialInterface*` pointer cached at startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_FOG_WALL_MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `MI_HellSkyFade` `UMaterialInterface*` pointer cached at startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_SKY_FADE_MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `MI_HellSunCore` `UMaterialInterface*` pointer cached at startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_SUN_CORE_MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `MI_HellSunHaloSwirl` `UMaterialInterface*` pointer cached at startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_SUN_HALO_MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Preloaded `MI_HellSunEmber` `UMaterialInterface*` pointer cached at startup (0 if absent).
#[cfg(windows)]
static CACHED_HELL_SUN_EMBER_MATERIAL: AtomicUsize = AtomicUsize::new(0);

/// Returns the startup-preloaded `BP_HellManifestVFX_C` `UClass*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_vfx_class() -> usize {
    CACHED_HELL_VFX_CLASS.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `MI_HellSky` `UMaterialInterface*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_sky_material() -> usize {
    CACHED_HELL_SKY_MATERIAL.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `BP_SkyDome_C` `UClass*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_sky_dome_class() -> usize {
    CACHED_SKY_DOME_CLASS.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `MI_HellFogVeil_Inner` `UMaterialInterface*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_fog_veil_material() -> usize {
    CACHED_HELL_FOG_VEIL_MATERIAL.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `MI_HellFogWall_Outer` `UMaterialInterface*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_fog_wall_material() -> usize {
    CACHED_HELL_FOG_WALL_MATERIAL.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `MI_HellSkyFade` `UMaterialInterface*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_sky_fade_material() -> usize {
    CACHED_HELL_SKY_FADE_MATERIAL.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `MI_HellSunCore` `UMaterialInterface*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_sun_core_material() -> usize {
    CACHED_HELL_SUN_CORE_MATERIAL.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `MI_HellSunHaloSwirl` `UMaterialInterface*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_sun_halo_material() -> usize {
    CACHED_HELL_SUN_HALO_MATERIAL.load(Ordering::Acquire)
}

/// Returns the startup-preloaded `MI_HellSunEmber` `UMaterialInterface*` pointer, or `0` if unavailable.
#[cfg(windows)]
#[must_use]
pub(crate) fn cached_hell_sun_ember_material() -> usize {
    CACHED_HELL_SUN_EMBER_MATERIAL.load(Ordering::Acquire)
}

/// Encodes a UE4 object path as a NUL-terminated UTF-16LE buffer (`const TCHAR*`).
#[must_use]
pub fn encode_utf16_nul(path: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = Vec::with_capacity(path.len().saturating_add(1));
    wide.extend(path.encode_utf16());
    wide.push(0);
    wide
}

/// Returns `true` when our atomic `fetch_or(root_set_mask)` transitioned `RootSet` from `0` to `1`
/// on a live object, meaning our shutdown hook owns clearing that bit.
#[must_use]
pub const fn should_record_newly_rooted(prev_flags: u32, root_set_mask: u32) -> bool {
    (prev_flags & root_set_mask) == 0
}

/// Returns `true` when a tracked `FUObjectItem` slot still points to `expected_obj`, is neither
/// `Unreachable` nor `PendingKill`, and currently carries `root_set_mask`.
#[must_use]
pub const fn can_clear_root_flag(
    item_obj: usize,
    expected_obj: usize,
    flags: u32,
    invalid_mask: u32,
    root_set_mask: u32,
) -> bool {
    expected_obj != 0
        && item_obj == expected_obj
        && (flags & invalid_mask) == 0
        && (flags & root_set_mask) != 0
}

/// Registers the executable trampoline for `UDH_GameInstance::Init`.
#[cfg(windows)]
fn set_orig_game_instance_init(addr: usize) {
    ORIG_GAME_INSTANCE_INIT.store(addr, Ordering::Release);
}

/// Registers the executable trampoline for `UDH_GameInstance::Shutdown`.
#[cfg(windows)]
fn set_orig_game_instance_shutdown(addr: usize) {
    ORIG_GAME_INSTANCE_SHUTDOWN.store(addr, Ordering::Release);
}

/// Verifies all preload helper signatures, `GUObjectArray` bounds, and both `GameInstance` detour
/// prologues, returning `[Init, Shutdown]` bindings only when every check passes.
#[cfg(windows)]
#[must_use]
pub(crate) fn prepare_preload_detour_bindings(
    module_base: usize,
    image_size: usize,
) -> Option<[DetourBinding; 2]> {
    let guobject_in_image: bool = RVA_GUOBJECT_ARRAY_OBJECTS
        .checked_add(std::mem::size_of::<usize>())
        .is_some_and(|end: usize| end <= image_size)
        && RVA_GUOBJECT_ARRAY_NUM_ELEMENTS
            .checked_add(std::mem::size_of::<i32>())
            .is_some_and(|end: usize| end <= image_size);
    if !guobject_in_image {
        log_line("preload: GUObjectArray globals out of image bounds; skipping preload hooks");
        return None;
    }

    for spec in PRELOAD_HELPER_SIGNATURES {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected) {
            log_line(&format!(
                "preload helper signature mismatch for '{}' (0x{:X}); skipping preload hooks",
                spec.name, spec.rva
            ));
            return None;
        }
    }

    for spec in [
        &DETOUR_DH_GAME_INSTANCE_INIT,
        &DETOUR_DH_GAME_INSTANCE_SHUTDOWN,
    ] {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected_prologue) {
            log_line(&format!(
                "preload detour prologue mismatch for '{}' (0x{:X}); skipping preload hooks",
                spec.name, spec.rva
            ));
            return None;
        }
    }

    PRELOAD_MODULE_BASE.store(module_base, Ordering::Release);
    Some([
        DetourBinding {
            spec: &DETOUR_DH_GAME_INSTANCE_INIT,
            handler_addr: detour_game_instance_init as *const () as usize,
            register_orig: set_orig_game_instance_init,
        },
        DetourBinding {
            spec: &DETOUR_DH_GAME_INSTANCE_SHUTDOWN,
            handler_addr: detour_game_instance_shutdown as *const () as usize,
            register_orig: set_orig_game_instance_shutdown,
        },
    ])
}

/// Game-thread detour around `UDH_GameInstance::Init()` (`0xE0F080`).
#[cfg(windows)]
extern "system" fn detour_game_instance_init(this_instance: usize) {
    let orig_addr: usize = ORIG_GAME_INSTANCE_INIT.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `UDH_GameInstance::Init`.
        let orig_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(this_instance);
    }

    if PRELOAD_ATTEMPTED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    let module_base: usize = PRELOAD_MODULE_BASE.load(Ordering::Acquire);
    if !is_plausible_aligned_ptr(module_base) {
        return;
    }

    let _guarded: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        let hell: HellPreloadSummary = preload_hell_manifest_assets(module_base, this_instance);
        log_line(&format!(
            "preload complete: hell_cls={}/2 hell_ps={}/2 hell_sky={} hell_curtain={}/2 hell_overlay_mat={}/5 hell_overlay_mesh={}/2 hell_tex={}/3 hell_mats={}/{} role_meshes={} newly_rooted={} elapsed_ms={}",
            hell.classes_loaded,
            hell.particle_systems_loaded,
            hell.sky_materials_loaded,
            hell.curtain_materials_loaded,
            hell.sky_overlay_materials_loaded,
            hell.sky_overlay_meshes_loaded,
            hell.sky_textures_loaded,
            hell.vanilla_materials_loaded,
            HELL_SNOW_VANILLA_MATERIAL_PATHS.len(),
            hell.role_meshes_rooted,
            hell.newly_rooted,
            hell.elapsed_ms,
        ));
    });
}

/// Game-thread detour around `UDH_GameInstance::Shutdown()` (`0xE1F360`).
#[cfg(windows)]
extern "system" fn detour_game_instance_shutdown(this_instance: usize) {
    let module_base: usize = PRELOAD_MODULE_BASE.load(Ordering::Acquire);
    if is_plausible_aligned_ptr(module_base) {
        let _guarded: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
            CACHED_HELL_VFX_CLASS.store(0, Ordering::Release);
            CACHED_HELL_SKY_MATERIAL.store(0, Ordering::Release);
            CACHED_SKY_DOME_CLASS.store(0, Ordering::Release);
            CACHED_HELL_FOG_VEIL_MATERIAL.store(0, Ordering::Release);
            CACHED_HELL_FOG_WALL_MATERIAL.store(0, Ordering::Release);
            CACHED_HELL_SKY_FADE_MATERIAL.store(0, Ordering::Release);
            CACHED_HELL_SUN_CORE_MATERIAL.store(0, Ordering::Release);
            CACHED_HELL_SUN_HALO_MATERIAL.store(0, Ordering::Release);
            CACHED_HELL_SUN_EMBER_MATERIAL.store(0, Ordering::Release);
            crate::hell_manifest::reset_state_on_shutdown();
            let released: usize = release_tracked_root_objects(module_base);
            if released > 0 {
                log_line(&format!(
                    "preload cleanup: cleared RootSet on {released} objects"
                ));
            }
        });
    }

    let orig_addr: usize = ORIG_GAME_INSTANCE_SHUTDOWN.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `UDH_GameInstance::Shutdown`.
        let orig_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(this_instance);
    }
}

/// Non-fatally preloads and roots all Hell Manifest VFX assets (`BP_HellManifestVFX_C` + CDO,
/// `PS_HellSnow`, `MI_HellSky`, `T_HellSky_Panorama`, `BP_SkyDome_C`, vanilla `PS_HellSnow` v2
/// materials `M_LanternGlow`/`M_smoke_subUV_unlit`/`M_SnowFlake`, and unlit crimson mist layer MICs
/// `MI_HellFogVeil_Inner` inner `~15 m` ring / `MI_HellFogWall_Outer` outer `~21.5 m` ring) plus
/// every crew role's `USkeletalMesh*` (`RoleData + 0xA8`) from `UDH_GameInstance::PlayerRoleList
/// (+0x3B8)` so neither spell start nor first-time hallucination crewmate swaps stall on
/// synchronous PAK streaming mid-match.
#[cfg(windows)]
fn preload_hell_manifest_assets(module_base: usize, game_instance: usize) -> HellPreloadSummary {
    let started: Instant = Instant::now();
    let mut summary: HellPreloadSummary = HellPreloadSummary::default();

    if let Some(uclass_static) = query_static_class(module_base, RVA_UCLASS_STATIC_CLASS) {
        if let Some(cls) =
            static_load_object(module_base, uclass_static, HELL_MANIFEST_VFX_CLASS_PATH)
        {
            summary.classes_loaded += 1;
            CACHED_HELL_VFX_CLASS.store(cls, Ordering::Release);
            if add_to_root_and_track(module_base, cls) {
                summary.newly_rooted += 1;
            }
            // SAFETY: `cls` is a live `UClass*` returned by `StaticLoadObject(UClass)`;
            // `+0x118` is verified `UClass::ClassDefaultObject`.
            let cdo: usize = unsafe { *((cls + OFFSET_UCLASS_CDO) as *const usize) };
            if is_plausible_aligned_ptr(cdo) && add_to_root_and_track(module_base, cdo) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(sky_cls) = static_load_object(module_base, uclass_static, SKY_DOME_CLASS_PATH) {
            summary.classes_loaded += 1;
            CACHED_SKY_DOME_CLASS.store(sky_cls, Ordering::Release);
            if add_to_root_and_track(module_base, sky_cls) {
                summary.newly_rooted += 1;
            }
        }
    }

    if let Some(mat_static) = query_static_class(module_base, RVA_UMATERIAL_INTERFACE_STATIC_CLASS)
    {
        if let Some(mat) = static_load_object(module_base, mat_static, HELL_SKY_MATERIAL_PATH) {
            summary.sky_materials_loaded += 1;
            CACHED_HELL_SKY_MATERIAL.store(mat, Ordering::Release);
            if add_to_root_and_track(module_base, mat) {
                summary.newly_rooted += 1;
            }
        }

        for mat_path in HELL_SNOW_VANILLA_MATERIAL_PATHS {
            if let Some(mat) = static_load_object(module_base, mat_static, mat_path) {
                summary.vanilla_materials_loaded += 1;
                if add_to_root_and_track(module_base, mat) {
                    summary.newly_rooted += 1;
                }
            }
        }

        if let Some(veil_mat) =
            static_load_object(module_base, mat_static, HELL_FOG_VEIL_MATERIAL_PATH)
        {
            summary.curtain_materials_loaded += 1;
            CACHED_HELL_FOG_VEIL_MATERIAL.store(veil_mat, Ordering::Release);
            if add_to_root_and_track(module_base, veil_mat) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(wall_mat) =
            static_load_object(module_base, mat_static, HELL_FOG_WALL_MATERIAL_PATH)
        {
            summary.curtain_materials_loaded += 1;
            CACHED_HELL_FOG_WALL_MATERIAL.store(wall_mat, Ordering::Release);
            if add_to_root_and_track(module_base, wall_mat) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(w3d_mat) = static_load_object(
            module_base,
            mat_static,
            HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH,
        ) {
            summary.sky_overlay_materials_loaded += 1;
            if add_to_root_and_track(module_base, w3d_mat) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(sky_fade_mat) =
            static_load_object(module_base, mat_static, HELL_SKY_FADE_MATERIAL_PATH)
        {
            summary.sky_overlay_materials_loaded += 1;
            CACHED_HELL_SKY_FADE_MATERIAL.store(sky_fade_mat, Ordering::Release);
            if add_to_root_and_track(module_base, sky_fade_mat) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(sun_core_mat) =
            static_load_object(module_base, mat_static, HELL_SUN_CORE_MATERIAL_PATH)
        {
            summary.sky_overlay_materials_loaded += 1;
            CACHED_HELL_SUN_CORE_MATERIAL.store(sun_core_mat, Ordering::Release);
            if add_to_root_and_track(module_base, sun_core_mat) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(sun_halo_mat) =
            static_load_object(module_base, mat_static, HELL_SUN_HALO_MATERIAL_PATH)
        {
            summary.sky_overlay_materials_loaded += 1;
            CACHED_HELL_SUN_HALO_MATERIAL.store(sun_halo_mat, Ordering::Release);
            if add_to_root_and_track(module_base, sun_halo_mat) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(sun_ember_mat) =
            static_load_object(module_base, mat_static, HELL_SUN_EMBER_MATERIAL_PATH)
        {
            summary.sky_overlay_materials_loaded += 1;
            CACHED_HELL_SUN_EMBER_MATERIAL.store(sun_ember_mat, Ordering::Release);
            if add_to_root_and_track(module_base, sun_ember_mat) {
                summary.newly_rooted += 1;
            }
        }
    }

    if let Some(mesh_static) = query_static_class(module_base, RVA_USTATIC_MESH_STATIC_CLASS) {
        if let Some(mesh) = static_load_object(module_base, mesh_static, HELL_SKY_SPHERE_MESH_PATH)
        {
            summary.sky_overlay_meshes_loaded += 1;
            if add_to_root_and_track(module_base, mesh) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(plane_mesh) =
            static_load_object(module_base, mesh_static, HELL_SUN_PLANE_MESH_PATH)
        {
            summary.sky_overlay_meshes_loaded += 1;
            if add_to_root_and_track(module_base, plane_mesh) {
                summary.newly_rooted += 1;
            }
        }
    }

    if let Some(ps_static) = query_static_class(module_base, RVA_UPARTICLE_SYSTEM_STATIC_CLASS) {
        if let Some(ps) = static_load_object(module_base, ps_static, HELL_SNOW_PARTICLE_SYSTEM_PATH)
        {
            summary.particle_systems_loaded += 1;
            if add_to_root_and_track(module_base, ps) {
                summary.newly_rooted += 1;
            }
        }

        if let Some(sun_ps) =
            static_load_object(module_base, ps_static, HELL_SUN_PARTICLE_SYSTEM_PATH)
        {
            summary.particle_systems_loaded += 1;
            if add_to_root_and_track(module_base, sun_ps) {
                summary.newly_rooted += 1;
            }
        }
    }

    if let Some(tex_static) = query_static_class(module_base, RVA_UTEXTURE2D_STATIC_CLASS) {
        for tex_path in [
            HELL_SKY_TEXTURE_PATH,
            HELL_SUN_CORE_TEXTURE_PATH,
            HELL_SUN_HALO_TEXTURE_PATH,
        ] {
            if let Some(tex) = static_load_object(module_base, tex_static, tex_path) {
                summary.sky_textures_loaded += 1;
                if add_to_root_and_track(module_base, tex) {
                    summary.newly_rooted += 1;
                }
            }
        }
    }

    preload_crew_role_meshes(module_base, game_instance, &mut summary);
    summary.elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    summary
}

/// Roots every live `USkeletalMesh*` (`RoleData + 0xA8`) referenced by
/// `UDH_GameInstance::PlayerRoleList (+0x3B8)` so first-time Explorer hallucination swaps never
/// hitch on synchronous skeletal-mesh PAK streaming.
#[cfg(windows)]
fn preload_crew_role_meshes(
    module_base: usize,
    game_instance: usize,
    summary: &mut HellPreloadSummary,
) {
    if !is_uobject_alive(module_base, game_instance) {
        return;
    }
    // SAFETY: `game_instance` is the live `UDH_GameInstance*` passed to `UDH_GameInstance::Init`;
    // `+0x3B8` is signature-locked `PlayerRoleList` (`TArray<UDH_PlayerRoleData*>`).
    let roles: UeTArrayUsize = unsafe {
        *((game_instance + OFFSET_GAME_INSTANCE_PLAYER_ROLE_LIST) as *const UeTArrayUsize)
    };
    if roles.num <= 0 || roles.max < roles.num || !is_plausible_aligned_ptr(roles.data) {
        return;
    }
    let count: usize = usize::try_from(roles.num)
        .unwrap_or(0)
        .min(MAX_PRELOAD_ROLE_MESHES);
    for idx in 0..count {
        let Some(slot_addr): Option<usize> = roles
            .data
            .checked_add(idx.saturating_mul(std::mem::size_of::<usize>()))
        else {
            break;
        };
        // SAFETY: `idx < roles.num` inside live `PlayerRoleList` buffer.
        let role_ptr: usize = unsafe { *(slot_addr as *const usize) };
        if !is_uobject_alive(module_base, role_ptr) {
            continue;
        }
        // SAFETY: `role_ptr` is a verified live `UDH_PlayerRoleData*`; `+0xA8` is signature-locked
        // `Mesh` (`USkeletalMesh*`) verified in `UDH_GameplayStatics::SetMeshToAvatar` (`0xF0EE02`).
        let mesh_ptr: usize = unsafe { *((role_ptr + OFFSET_ROLE_DATA_MESH) as *const usize) };
        if is_uobject_alive(module_base, mesh_ptr) {
            summary.role_meshes_rooted += 1;
            if add_to_root_and_track(module_base, mesh_ptr) {
                summary.newly_rooted += 1;
            }
        }
    }
}

/// Calls UE 4.26 8-argument `StaticLoadObject` (`0x13F4CC0`) on the game thread.
#[cfg(windows)]
pub(crate) fn static_load_object(
    module_base: usize,
    object_class: usize,
    path: &str,
) -> Option<usize> {
    let wide: Vec<u16> = encode_utf16_nul(path);
    let load_addr: usize = module_base + RVA_STATIC_LOAD_OBJECT;
    // SAFETY: `load_addr` is signature-verified 8-arg `StaticLoadObject` (`0x13F4CC0`),
    // `object_class` is a valid `UClass*`, and `wide` is NUL-terminated UTF-16LE.
    let load_fn: extern "system" fn(
        usize,
        usize,
        *const u16,
        *const u16,
        u32,
        usize,
        u8,
        usize,
    ) -> usize = unsafe { std::mem::transmute(load_addr) };
    let obj: usize = load_fn(
        object_class,
        0,
        wide.as_ptr(),
        std::ptr::null(),
        PRELOAD_LOAD_FLAGS,
        0,
        1,
        0,
    );
    is_plausible_aligned_ptr(obj).then_some(obj)
}

/// Resolves the `FUObjectItem` slab entry address for `internal_index` inside `GUObjectArray`.
#[cfg(windows)]
pub(crate) fn lookup_uobject_item(module_base: usize, internal_index: i32) -> Option<usize> {
    // SAFETY: `RVA_GUOBJECT_ARRAY_NUM_ELEMENTS` (`0x4B46B9C`) is image-bounds-checked and
    // signature-locked via `FWeakObjectPtr::Get` (`0x13E6CFF`).
    let num_elements: i32 =
        unsafe { *((module_base + RVA_GUOBJECT_ARRAY_NUM_ELEMENTS) as *const i32) };
    if internal_index < 0 || internal_index >= num_elements {
        return None;
    }
    let idx: usize = usize::try_from(internal_index).ok()?;

    // SAFETY: `RVA_GUOBJECT_ARRAY_OBJECTS` (`0x4B46B88`) is image-bounds-checked and verified.
    let objects_ptr: usize =
        unsafe { *((module_base + RVA_GUOBJECT_ARRAY_OBJECTS) as *const usize) };
    if !is_plausible_aligned_ptr(objects_ptr) {
        return None;
    }

    let chunk_idx: usize = idx >> UOBJECT_ARRAY_CHUNK_SHIFT;
    let slot_idx: usize = idx & UOBJECT_ARRAY_SLOT_MASK;
    let chunk_ptr_addr: usize =
        objects_ptr.checked_add(chunk_idx.checked_mul(std::mem::size_of::<usize>())?)?;
    if !is_plausible_aligned_ptr(chunk_ptr_addr) {
        return None;
    }
    // SAFETY: `idx < num_elements`, so `Objects[chunk_idx]` points to a live chunk slab.
    let chunk_ptr: usize = unsafe { *(chunk_ptr_addr as *const usize) };
    if !is_plausible_aligned_ptr(chunk_ptr) {
        return None;
    }

    let item_addr: usize = chunk_ptr.checked_add(slot_idx.checked_mul(FUOBJECT_ITEM_STRIDE)?)?;
    is_plausible_aligned_ptr(item_addr).then_some(item_addr)
}

/// Atomically sets `EInternalObjectFlags::RootSet` (`0x4000_0000`) on a live `UObject` and records
/// it for shutdown cleanup only if this call transitioned the bit from `0` to `1`.
#[cfg(windows)]
fn add_to_root_and_track(module_base: usize, obj: usize) -> bool {
    if !is_plausible_aligned_ptr(obj) {
        return false;
    }
    // SAFETY: `obj` is a live `UObject*` on the game thread; `+0x0C` is `InternalIndex` (`i32`).
    let internal_index: i32 = unsafe { *((obj + OFFSET_UOBJECT_INTERNAL_INDEX) as *const i32) };
    let Some(item_addr): Option<usize> = lookup_uobject_item(module_base, internal_index) else {
        return false;
    };

    // SAFETY: `item_addr` is a validated live 24-byte `FUObjectItem` (`Object` at `+0x00`).
    let item_obj: usize = unsafe { *((item_addr + OFFSET_FUOBJECT_ITEM_OBJECT) as *const usize) };
    if item_obj != obj {
        return false;
    }

    // SAFETY: `item_addr + 0x08` is 4-byte-aligned `FUObjectItem::Flags` (`int32`), mutated
    // atomically via `InterlockedOr` in UE 4.26 (`FUObjectItem::SetFlags`).
    let flags_atom: &AtomicU32 =
        unsafe { &*((item_addr + OFFSET_FUOBJECT_ITEM_FLAGS) as *const AtomicU32) };
    let cur_flags: u32 = flags_atom.load(Ordering::Acquire);
    if (cur_flags & FUOBJECT_FLAG_INVALID_MASK) != 0 {
        return false;
    }

    let prev_flags: u32 = flags_atom.fetch_or(FUOBJECT_FLAG_ROOT_SET, Ordering::AcqRel);
    if !should_record_newly_rooted(prev_flags, FUOBJECT_FLAG_ROOT_SET) {
        return false;
    }

    let slot: usize = ROOTED_COUNT.fetch_add(1, Ordering::AcqRel);
    if slot < MAX_ROOTED_PRELOAD_OBJECTS {
        ROOTED_OBJECT_PTRS[slot].store(obj, Ordering::Release);
        ROOTED_OBJECT_INDICES[slot].store(internal_index, Ordering::Release);
    }
    true
}

/// Clears `EInternalObjectFlags::RootSet` on every tracked object still live in `GUObjectArray`.
#[cfg(windows)]
fn release_tracked_root_objects(module_base: usize) -> usize {
    let raw_count: usize = ROOTED_COUNT.swap(0, Ordering::AcqRel);
    let count: usize = raw_count.min(MAX_ROOTED_PRELOAD_OBJECTS);
    let mut cleared: usize = 0;

    for slot in 0..count {
        let expected_obj: usize = ROOTED_OBJECT_PTRS[slot].swap(0, Ordering::AcqRel);
        let internal_index: i32 = ROOTED_OBJECT_INDICES[slot].swap(-1, Ordering::AcqRel);
        if expected_obj == 0 || internal_index < 0 {
            continue;
        }
        let Some(item_addr): Option<usize> = lookup_uobject_item(module_base, internal_index)
        else {
            continue;
        };
        // SAFETY: `item_addr` is a validated 24-byte `FUObjectItem` in `GUObjectArray`.
        let item_obj: usize =
            unsafe { *((item_addr + OFFSET_FUOBJECT_ITEM_OBJECT) as *const usize) };
        // SAFETY: `item_addr + 0x08` is 4-byte-aligned `FUObjectItem::Flags`.
        let flags_atom: &AtomicU32 =
            unsafe { &*((item_addr + OFFSET_FUOBJECT_ITEM_FLAGS) as *const AtomicU32) };
        let flags: u32 = flags_atom.load(Ordering::Acquire);
        if can_clear_root_flag(
            item_obj,
            expected_obj,
            flags,
            FUOBJECT_FLAG_INVALID_MASK,
            FUOBJECT_FLAG_ROOT_SET,
        ) {
            let _prev: u32 = flags_atom.fetch_and(!FUOBJECT_FLAG_ROOT_SET, Ordering::AcqRel);
            cleared += 1;
        }
    }

    cleared
}
