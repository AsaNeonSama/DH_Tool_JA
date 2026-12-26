//! Cohesive, time-of-day-independent Blood-Eclipse world lighting matched 1:1 to
//! `T_HellSky_Panorama` v1 across Day, Night, and all 3 Dread Hunger maps.
//!
//! Coordinates pre- and post-`ADH_GameStateBase::UpdateTimeOfDayEffects` (`0xE26180`) passes:
//! - Pre-hook restores vanilla `DirectionalLight::Intensity` & `SkyLight::Intensity` prior to
//!   native `FMath::FInterpTo` so live Day/Night transitions track accurately without collapse.
//! - Post-hook smoothly interpolates from live post-TOD vanilla values to absolute Blood-Eclipse
//!   targets (`DirectionalLight` intensity/color/Black-Sun rotation, `SkyLight` intensity/color
//!   without touching `LowerHemisphereColor`, `HeightFog` `FogInscatteringColor` &
//!   `DirectionalInscatteringColor` while keeping `FogDensity` 100% untouched, and
//!   `MPC_TOD.LightColor` RGBA including `.a`), flushing exact vanilla baselines once
//!   `eased_alpha <= HELL_VISUAL_EPSILON`.

use crate::consts::hell_manifest::{
    HELL_DIR_LIGHT_TARGET_INTENSITY, HELL_DIR_LIGHT_TARGET_PITCH_DEG, HELL_DIR_LIGHT_TARGET_RGBA,
    HELL_DIR_LIGHT_TARGET_ROLL_DEG, HELL_DIR_LIGHT_YAW_OFFSET_FROM_SKY_DEG,
    HELL_FOG_DIR_INSCATTER_TARGET_RGBA, HELL_FOG_INSCATTER_TARGET_RGBA,
    HELL_MPC_LIGHT_COLOR_TARGET_RGBA, HELL_SKY_LIGHT_TARGET_INTENSITY, HELL_SKY_LIGHT_TARGET_RGBA,
};
use crate::hell_manifest::sky_dome::normalize_quat;
use crate::hell_manifest::{lerp_f32, lerp_linear_color};
use crate::structs::hell_manifest::{
    BloodEclipseLightFrame, InterpFloatOverride, VanillaLightingSnapshot,
};

#[cfg(windows)]
use crate::consts::hell_manifest::{
    HELL_VISUAL_EPSILON, OFFSET_FOG_COMP_DIR_INSCATTERING_COLOR, OFFSET_GS_CURRENT_DIR_LIGHT_COLOR,
    OFFSET_GS_CURRENT_SKY_LIGHT_COLOR, OFFSET_GS_DEFAULT_LIGHT_ROTATION, OFFSET_GS_TOD_MPC,
    OFFSET_LIGHT_COMP_COLOR, OFFSET_LIGHT_COMP_INTENSITY, OFFSET_SIMPLE_ACTOR_COMPONENT,
    OFFSET_WS_DIRECTIONAL_LIGHT, OFFSET_WS_HEIGHT_FOG, OFFSET_WS_SKY_LIGHT, PARAM_MPC_LIGHT_COLOR,
    RVA_ACTOR_SET_ACTOR_ROTATION, RVA_FOG_COMP_SET_DIR_INSCATTERING_COLOR,
    RVA_FOG_COMP_SET_INSCATTERING_COLOR, RVA_GET_DH_WORLD_SETTINGS,
    RVA_KISMET_MAT_SET_VECTOR_PARAM, RVA_LIGHT_COMP_SET_COLOR, RVA_LIGHT_COMP_SET_INTENSITY,
    RVA_SKY_LIGHT_COMP_SET_COLOR, RVA_SKY_LIGHT_COMP_SET_INTENSITY, UE_TELEPORT_NONE,
};
#[cfg(windows)]
use crate::consts::ue4::{OFFSET_SCENE_COMPONENT_QUAT, RVA_WEAK_OBJECT_PTR_GET};
#[cfg(windows)]
use crate::hell_manifest::{
    fcolor_bgra_to_linear, make_fname_from_ansi, resolve_tracked_uobject, track_live_uobject,
};
#[cfg(windows)]
use crate::spells::is_uobject_alive;
#[cfg(windows)]
use crate::structs::hell_manifest::{
    CachedHellAssets, HellAtmosphereState, HellLightingState, TrackedUObject,
};
#[cfg(windows)]
use crate::structs::ue4::UeFWeakObjectPtr;

// ---------------------------------------------------------------------------
// Pure deterministic Blood-Eclipse lighting math (unit-tested on all platforms)
// ---------------------------------------------------------------------------

/// Returns `true` when all 4 channels of an `FLinearColor` (`[r, g, b, a]`) are finite.
#[must_use]
pub fn is_valid_linear_color(color: [f32; 4]) -> bool {
    color[0].is_finite() && color[1].is_finite() && color[2].is_finite() && color[3].is_finite()
}

/// Returns `true` when all 3 Euler angles of an `FRotator` (`[pitch, yaw, roll]`) are finite.
#[must_use]
pub fn is_valid_rotator(rot: [f32; 3]) -> bool {
    rot[0].is_finite() && rot[1].is_finite() && rot[2].is_finite()
}

/// Wraps an angle in degrees into `(-180.0, 180.0]` (canonical shortest-arc axis range).
/// Returns `0.0` for non-finite inputs.
#[must_use]
pub fn normalize_angle_deg(angle_deg: f32) -> f32 {
    if !angle_deg.is_finite() {
        return 0.0;
    }
    let mut wrapped: f32 = angle_deg % 360.0;
    if wrapped <= -180.0 {
        wrapped += 360.0;
    } else if wrapped > 180.0 {
        wrapped -= 360.0;
    }
    if wrapped == 0.0 {
        0.0
    } else {
        wrapped
    }
}

/// Extracts the world yaw angle in degrees `(-180.0, 180.0]` from a UE4 `FQuat` (`[x, y, z, w]`),
/// matching `FQuat::Rotator()` (`0x114CC40`: `atan2(2*(w*z + x*y), 1 - 2*(y*y + z*z))`).
/// Returns `None` when the quaternion is non-finite or near-zero.
#[must_use]
pub fn extract_yaw_deg_from_quat(quat: [f32; 4]) -> Option<f32> {
    let [x, y, z, w]: [f32; 4] = normalize_quat(quat)?;
    let yaw_y: f32 = 2.0 * (w * z + x * y);
    let yaw_x: f32 = 1.0 - 2.0 * (y * y + z * z);
    let yaw_deg: f32 = yaw_y.atan2(yaw_x).to_degrees();
    yaw_deg.is_finite().then(|| normalize_angle_deg(yaw_deg))
}

/// Computes the map-aligned Black Sun `DirectionalLight` `FRotator` `(-34.65°, sky_yaw - 90.0°, 0.0°)`
/// from `BP_SkyDome_C`'s cached world yaw, falling back gracefully to `default_rot`'s yaw when
/// `BP_SkyDome_C` is not yet cached or `sky_yaw_deg` is non-finite.
#[must_use]
pub fn compute_black_sun_rotation(sky_yaw_deg: Option<f32>, default_rot: [f32; 3]) -> [f32; 3] {
    let target_yaw: f32 = match sky_yaw_deg {
        Some(yaw) if yaw.is_finite() => {
            normalize_angle_deg(yaw + HELL_DIR_LIGHT_YAW_OFFSET_FROM_SKY_DEG)
        }
        _ => normalize_angle_deg(default_rot[1]),
    };
    [
        HELL_DIR_LIGHT_TARGET_PITCH_DEG,
        target_yaw,
        HELL_DIR_LIGHT_TARGET_ROLL_DEG,
    ]
}

/// Interpolates two UE4 `FRotator` values (`[pitch, yaw, roll]` in degrees) along the shortest
/// angular path on each axis (wrapping deltas into `(-180°, 180°]` across the `±180°` seam).
///
/// Preserves exact `from` at `t <= 0.0` and canonical normalized `to` at `t >= 1.0`.
#[must_use]
pub fn lerp_rotator_shortest(from: [f32; 3], to: [f32; 3], t: f32) -> [f32; 3] {
    if !is_valid_rotator(from) {
        return if is_valid_rotator(to) {
            [
                normalize_angle_deg(to[0]),
                normalize_angle_deg(to[1]),
                normalize_angle_deg(to[2]),
            ]
        } else {
            [0.0; 3]
        };
    }
    if !is_valid_rotator(to) || !t.is_finite() {
        return from;
    }
    let clamped: f32 = t.clamp(0.0, 1.0);
    if clamped <= 0.0 {
        return from;
    }
    if clamped >= 1.0 {
        return [
            normalize_angle_deg(to[0]),
            normalize_angle_deg(to[1]),
            normalize_angle_deg(to[2]),
        ];
    }
    let delta_pitch: f32 = normalize_angle_deg(to[0] - from[0]);
    let delta_yaw: f32 = normalize_angle_deg(to[1] - from[1]);
    let delta_roll: f32 = normalize_angle_deg(to[2] - from[2]);
    [
        normalize_angle_deg(from[0] + delta_pitch * clamped),
        normalize_angle_deg(from[1] + delta_yaw * clamped),
        normalize_angle_deg(from[2] + delta_roll * clamped),
    ]
}

/// Validates `slot` prior to writing `slot.last_vanilla` back into `*(comp + field_offset)`
/// before `orig_UpdateTimeOfDayEffects`. Returns `None` when inactive or `last_vanilla` is non-finite.
#[must_use]
pub fn plan_pre_tod_restore_float(slot: &InterpFloatOverride) -> Option<f32> {
    (slot.active && slot.last_vanilla.is_finite()).then_some(slot.last_vanilla)
}

/// Validates that `vanilla_intensity`, `target_intensity`, and `eased_alpha` are all finite
/// before interpolating the Blood-Eclipse target intensity. Returns `None` if any input or the
/// interpolated result is non-finite so callers skip mutating that light cleanly.
#[must_use]
pub fn try_compute_finite_light_intensity(
    vanilla_intensity: f32,
    target_intensity: f32,
    eased_alpha: f32,
) -> Option<f32> {
    if !vanilla_intensity.is_finite() || !target_intensity.is_finite() || !eased_alpha.is_finite() {
        return None;
    }
    let result: f32 = lerp_f32(vanilla_intensity, target_intensity, eased_alpha);
    result.is_finite().then_some(result)
}

/// Validates `(fresh_vanilla, last_applied)` before priming `*(comp + 0x20C)` and flushing
/// vanilla intensity back to UE4's render proxy on the `alpha == 0.0` restore edge.
///
/// - When both are finite, returns `Some((Some(last_applied), fresh_vanilla))` (prime + flush).
/// - When only `fresh_vanilla` is finite, returns `Some((None, fresh_vanilla))` (skip priming
///   corrupted `last_applied`, still flush finite `fresh_vanilla`).
/// - When `fresh_vanilla` is non-finite, returns `None` (skip both prime and setter call).
#[must_use]
pub fn plan_flush_restore_intensity(
    fresh_vanilla: f32,
    last_applied: f32,
) -> Option<(Option<f32>, f32)> {
    if !fresh_vanilla.is_finite() {
        return None;
    }
    let prime: Option<f32> = last_applied.is_finite().then_some(last_applied);
    Some((prime, fresh_vanilla))
}

/// Linearly interpolates from live post-TOD `vanilla_intensity` to an absolute Blood-Eclipse
/// `target_intensity` by clamped `eased_alpha` (`0.0..=1.0`), ensuring Day and Night converge
/// to the exact same intensity at `eased_alpha == 1.0`.
#[must_use]
pub fn compute_absolute_light_intensity(
    vanilla_intensity: f32,
    target_intensity: f32,
    eased_alpha: f32,
) -> f32 {
    let base: f32 = if vanilla_intensity.is_finite() {
        vanilla_intensity
    } else {
        0.0
    };
    let target: f32 = if target_intensity.is_finite() {
        target_intensity
    } else {
        base
    };
    lerp_f32(base, target, eased_alpha)
}

/// Evaluates all 8 Blood-Eclipse lighting targets for one tick from a live post-TOD
/// [`VanillaLightingSnapshot`] at cubic-eased blend factor `eased_alpha`.
#[must_use]
pub fn compute_blood_eclipse_light_frame(
    vanilla: VanillaLightingSnapshot,
    eased_alpha: f32,
) -> BloodEclipseLightFrame {
    let dir_intensity: f32 = compute_absolute_light_intensity(
        vanilla.dir_intensity,
        HELL_DIR_LIGHT_TARGET_INTENSITY,
        eased_alpha,
    );
    let dir_color: [f32; 4] =
        lerp_linear_color(vanilla.dir_color, HELL_DIR_LIGHT_TARGET_RGBA, eased_alpha);
    let eclipse_rot: [f32; 3] =
        compute_black_sun_rotation(vanilla.sky_yaw_deg, vanilla.default_dir_rotation);
    let dir_rotation: [f32; 3] =
        lerp_rotator_shortest(vanilla.default_dir_rotation, eclipse_rot, eased_alpha);

    let sky_intensity: f32 = compute_absolute_light_intensity(
        vanilla.sky_intensity,
        HELL_SKY_LIGHT_TARGET_INTENSITY,
        eased_alpha,
    );
    let sky_color: [f32; 4] =
        lerp_linear_color(vanilla.sky_color, HELL_SKY_LIGHT_TARGET_RGBA, eased_alpha);

    let fog_inscatter_color: [f32; 4] = lerp_linear_color(
        vanilla.dir_color,
        HELL_FOG_INSCATTER_TARGET_RGBA,
        eased_alpha,
    );
    let fog_dir_inscatter_color: Option<[f32; 4]> = vanilla
        .saved_dir_inscatter
        .filter(|saved: &[f32; 4]| is_valid_linear_color(*saved))
        .map(|saved: [f32; 4]| {
            lerp_linear_color(saved, HELL_FOG_DIR_INSCATTER_TARGET_RGBA, eased_alpha)
        });

    let mpc_light_color: [f32; 4] = lerp_linear_color(
        vanilla.dir_color,
        HELL_MPC_LIGHT_COLOR_TARGET_RGBA,
        eased_alpha,
    );

    BloodEclipseLightFrame {
        dir_intensity,
        dir_color,
        dir_rotation,
        sky_intensity,
        sky_color,
        fog_inscatter_color,
        fog_dir_inscatter_color,
        mpc_light_color,
    }
}

// ---------------------------------------------------------------------------
// Game-thread UE4 lighting hooks & setters (`UpdateTimeOfDayEffects` pre/post)
// ---------------------------------------------------------------------------

/// Restores saved vanilla `DirectionalLight::Intensity` and `SkyLight::Intensity` floats into
/// each live component immediately BEFORE `orig_UpdateTimeOfDayEffects` so UE4's `FInterpTo`
/// tracks live Day/Night transitions accurately without intensity collapse.
#[cfg(windows)]
pub(super) fn restore_intensities_before_tod(module_base: usize, lighting: &mut HellLightingState) {
    restore_interp_float_before_tod(
        module_base,
        &mut lighting.dir_intensity,
        OFFSET_LIGHT_COMP_INTENSITY,
    );
    restore_interp_float_before_tod(
        module_base,
        &mut lighting.sky_intensity,
        OFFSET_LIGHT_COMP_INTENSITY,
    );
}

/// Writes finite `slot.last_vanilla` back to `*(comp + field_offset)` prior to `orig_UpdateTimeOfDayEffects`.
#[cfg(windows)]
fn restore_interp_float_before_tod(
    module_base: usize,
    slot: &mut InterpFloatOverride,
    field_offset: usize,
) {
    if !slot.active {
        return;
    }
    let Some(restore_val): Option<f32> = plan_pre_tod_restore_float(slot) else {
        slot.active = false;
        return;
    };
    let Some(comp): Option<usize> = resolve_tracked_uobject(module_base, slot.comp) else {
        slot.active = false;
        slot.comp = TrackedUObject::EMPTY;
        return;
    };
    // SAFETY: `comp` was just validated live via `FWeakObjectPtr::Get` (`GUObjectArray` serial
    // match, zero prior dereference); `field_offset` is signature-locked
    // `ULightComponentBase::Intensity (+0x20C)` owned by the game thread, and `restore_val` is finite.
    unsafe {
        *((comp + field_offset) as *mut f32) = restore_val;
    }
}

/// Applies cohesive Blood-Eclipse overrides across `DirectionalLight`, `SkyLight`, `HeightFog`
/// inscattering colors (`FogDensity` strictly untouched), and `MPC_TOD.LightColor` at `eased_alpha`,
/// or flushes exact live vanilla baselines once `eased_alpha <= HELL_VISUAL_EPSILON`.
#[cfg(windows)]
pub(super) fn apply_or_restore_blood_eclipse_lighting(
    module_base: usize,
    gs: usize,
    state: &mut HellAtmosphereState,
    eased_alpha: f32,
) {
    if !eased_alpha.is_finite() {
        return;
    }
    let world_settings: usize = query_dh_world_settings(module_base, gs);
    let ws_live: bool = is_uobject_alive(module_base, world_settings);

    if eased_alpha <= HELL_VISUAL_EPSILON {
        flush_restore_blood_eclipse_lighting(module_base, gs, world_settings, ws_live, state);
        return;
    }
    if !ws_live {
        return;
    }

    refresh_cached_sky_yaw(module_base, state);

    let gs_dir_color: Option<[f32; 4]> =
        read_gs_linear_color(gs, OFFSET_GS_CURRENT_DIR_LIGHT_COLOR);
    let gs_sky_color: Option<[f32; 4]> =
        read_gs_linear_color(gs, OFFSET_GS_CURRENT_SKY_LIGHT_COLOR);
    let default_rot: Option<[f32; 3]> = read_gs_rotator(gs, OFFSET_GS_DEFAULT_LIGHT_ROTATION);

    // 1. DirectionalLight: absolute intensity (`2.60`), crimson color, and Black Sun rotation.
    if let Some((dir_actor, dir_comp)) =
        resolve_soft_actor_and_component(module_base, world_settings, OFFSET_WS_DIRECTIONAL_LIGHT)
    {
        // SAFETY: `dir_comp` is a live `ULightComponent*`; `+0x20C` is fresh post-TOD vanilla
        // `Intensity`, `+0x210` is fresh `LightColor` fallback.
        let vanilla_dir_int: f32 =
            unsafe { *((dir_comp + OFFSET_LIGHT_COMP_INTENSITY) as *const f32) };
        if let Some(target_dir_int) = try_compute_finite_light_intensity(
            vanilla_dir_int,
            HELL_DIR_LIGHT_TARGET_INTENSITY,
            eased_alpha,
        ) {
            let dir_tracked: TrackedUObject = track_live_uobject(module_base, dir_comp);
            let vanilla_dir_col: [f32; 4] = gs_dir_color.unwrap_or_else(|| {
                // SAFETY: Same live `ULightComponent*`.
                let packed: u32 = unsafe { *((dir_comp + OFFSET_LIGHT_COMP_COLOR) as *const u32) };
                fcolor_bgra_to_linear(packed)
            });
            let target_dir_col: [f32; 4] =
                lerp_linear_color(vanilla_dir_col, HELL_DIR_LIGHT_TARGET_RGBA, eased_alpha);

            // ALWAYS call `SetIntensity` BEFORE `SetLightColor` so UE4's render proxy receives the
            // updated intensity alongside the new color without an un-dimmed intermediate frame.
            set_light_intensity(module_base, dir_comp, target_dir_int);
            set_light_color(module_base, dir_comp, target_dir_col, 1);

            if let Some(def_rot) = default_rot {
                let eclipse_rot: [f32; 3] =
                    compute_black_sun_rotation(state.lighting.cached_sky_yaw_deg, def_rot);
                let target_rot: [f32; 3] = lerp_rotator_shortest(def_rot, eclipse_rot, eased_alpha);
                set_actor_rotation(module_base, dir_actor, target_rot);
                state.lighting.dir_actor = track_live_uobject(module_base, dir_actor);
            }

            state.lighting.dir_intensity = InterpFloatOverride {
                comp: dir_tracked,
                last_vanilla: vanilla_dir_int,
                last_applied: target_dir_int,
                active: dir_tracked.is_set(),
            };
            state.lighting.override_active = true;
        }
    }

    // 2. SkyLight: absolute intensity (`0.55`) and dusky crimson color (`LowerHemisphereColor` untouched).
    if let Some((_sky_actor, sky_comp)) =
        resolve_soft_actor_and_component(module_base, world_settings, OFFSET_WS_SKY_LIGHT)
    {
        // SAFETY: `sky_comp` is a live `USkyLightComponent*`; `+0x20C` is fresh post-TOD vanilla
        // `Intensity`, `+0x210` is fresh `LightColor` fallback.
        let vanilla_sky_int: f32 =
            unsafe { *((sky_comp + OFFSET_LIGHT_COMP_INTENSITY) as *const f32) };
        if let Some(target_sky_int) = try_compute_finite_light_intensity(
            vanilla_sky_int,
            HELL_SKY_LIGHT_TARGET_INTENSITY,
            eased_alpha,
        ) {
            let sky_tracked: TrackedUObject = track_live_uobject(module_base, sky_comp);
            let vanilla_sky_col: [f32; 4] = gs_sky_color.unwrap_or_else(|| {
                // SAFETY: Same live `USkyLightComponent*`.
                let packed: u32 = unsafe { *((sky_comp + OFFSET_LIGHT_COMP_COLOR) as *const u32) };
                fcolor_bgra_to_linear(packed)
            });
            let target_sky_col: [f32; 4] =
                lerp_linear_color(vanilla_sky_col, HELL_SKY_LIGHT_TARGET_RGBA, eased_alpha);

            // Call `SetIntensity` BEFORE `SetLightColor` so `UpdateLimitedRenderingStateFast` reads
            // the updated `[rcx+0x20C]` intensity onto the GPU proxy.
            set_sky_light_intensity(module_base, sky_comp, target_sky_int);
            set_sky_light_color(module_base, sky_comp, target_sky_col);

            state.lighting.sky_intensity = InterpFloatOverride {
                comp: sky_tracked,
                last_vanilla: vanilla_sky_int,
                last_applied: target_sky_int,
                active: sky_tracked.is_set(),
            };
            state.lighting.override_active = true;
        }
    }

    // 3. HeightFog: inscattering & directional inscattering colors ONLY (`FogDensity` 100% UNTOUCHED).
    if let Some((_fog_actor, fog_comp)) =
        resolve_soft_actor_and_component(module_base, world_settings, OFFSET_WS_HEIGHT_FOG)
    {
        state.lighting.fog_comp = track_live_uobject(module_base, fog_comp);

        if state.lighting.saved_dir_inscatter.is_none() {
            // SAFETY: `fog_comp` is a live `UExponentialHeightFogComponent*`; `+0x24C` is
            // signature-locked `DirectionalInscatteringColor` (`FLinearColor`).
            let raw_dir_inscatter: [f32; 4] = unsafe {
                *((fog_comp + OFFSET_FOG_COMP_DIR_INSCATTERING_COLOR) as *const [f32; 4])
            };
            if is_valid_linear_color(raw_dir_inscatter) {
                state.lighting.saved_dir_inscatter = Some(raw_dir_inscatter);
            }
        }

        if let Some(vanilla_dir_col) = gs_dir_color {
            let target_fog_col: [f32; 4] =
                lerp_linear_color(vanilla_dir_col, HELL_FOG_INSCATTER_TARGET_RGBA, eased_alpha);
            set_fog_inscattering_color(module_base, fog_comp, target_fog_col);
        }

        if let Some(saved_dir_inscatter) = state.lighting.saved_dir_inscatter {
            let target_dir_inscatter: [f32; 4] = lerp_linear_color(
                saved_dir_inscatter,
                HELL_FOG_DIR_INSCATTER_TARGET_RGBA,
                eased_alpha,
            );
            set_fog_directional_inscattering_color(module_base, fog_comp, target_dir_inscatter);
        }

        state.lighting.override_active = true;
    }

    // 4. `MPC_TOD.LightColor` (RGBA incl. `.a = 0.22`) for snowflakes, mist, and TOD light functions.
    if let Some(vanilla_dir_col) = gs_dir_color {
        // SAFETY: `gs` is a live `ADH_GameStateBase*`; `+0x318` is signature-locked
        // `TODMaterialParamCollection` (`UMaterialParameterCollection*`).
        let mpc_ptr: usize = unsafe { *((gs + OFFSET_GS_TOD_MPC) as *const usize) };
        if is_uobject_alive(module_base, mpc_ptr) {
            let light_color_fname: u64 = resolve_light_color_fname(module_base, &mut state.assets);
            let target_mpc_col: [f32; 4] = lerp_linear_color(
                vanilla_dir_col,
                HELL_MPC_LIGHT_COLOR_TARGET_RGBA,
                eased_alpha,
            );
            set_mpc_vector_param(module_base, gs, mpc_ptr, light_color_fname, target_mpc_col);
            state.lighting.override_active = true;
        }
    }
}

/// Restores exact live vanilla `DirectionalLight` (intensity, color, `DefaultLightRotation`),
/// `SkyLight` (intensity, color), `HeightFog` (`FogInscatteringColor`, saved
/// `DirectionalInscatteringColor`), and `MPC_TOD.LightColor` once fade-out completes, clearing
/// all active override latches so zero residual crimson tint persists.
#[cfg(windows)]
fn flush_restore_blood_eclipse_lighting(
    module_base: usize,
    gs: usize,
    world_settings: usize,
    ws_live: bool,
    state: &mut HellAtmosphereState,
) {
    let gs_dir_color: Option<[f32; 4]> =
        read_gs_linear_color(gs, OFFSET_GS_CURRENT_DIR_LIGHT_COLOR);
    let gs_sky_color: Option<[f32; 4]> =
        read_gs_linear_color(gs, OFFSET_GS_CURRENT_SKY_LIGHT_COLOR);
    let default_rot: Option<[f32; 3]> = read_gs_rotator(gs, OFFSET_GS_DEFAULT_LIGHT_ROTATION);

    if state.lighting.dir_intensity.active {
        if let Some(dir_comp) =
            resolve_tracked_uobject(module_base, state.lighting.dir_intensity.comp)
        {
            // SAFETY: `dir_comp` is a live `ULightComponent*`; flush fresh vanilla intensity to GPU.
            let fresh_vanilla: f32 =
                unsafe { *((dir_comp + OFFSET_LIGHT_COMP_INTENSITY) as *const f32) };
            if let Some((prime_opt, restore_intensity)) = plan_flush_restore_intensity(
                fresh_vanilla,
                state.lighting.dir_intensity.last_applied,
            ) {
                if let Some(prime_val) = prime_opt {
                    // SAFETY: Same live component owned by the game thread; `prime_val` is finite.
                    unsafe {
                        *((dir_comp + OFFSET_LIGHT_COMP_INTENSITY) as *mut f32) = prime_val;
                    }
                }
                set_light_intensity(module_base, dir_comp, restore_intensity);
            }
            if let Some(dir_col) = gs_dir_color {
                set_light_color(module_base, dir_comp, dir_col, 1);
            }
        }
        state.lighting.dir_intensity.active = false;
    }

    if state.lighting.override_active {
        let dir_actor_opt: Option<usize> =
            resolve_tracked_uobject(module_base, state.lighting.dir_actor).or_else(|| {
                ws_live
                    .then(|| {
                        resolve_soft_actor_and_component(
                            module_base,
                            world_settings,
                            OFFSET_WS_DIRECTIONAL_LIGHT,
                        )
                        .map(|(actor, _comp): (usize, usize)| actor)
                    })
                    .flatten()
            });
        if let (Some(dir_actor), Some(def_rot)) = (dir_actor_opt, default_rot) {
            set_actor_rotation(module_base, dir_actor, def_rot);
        }
        state.lighting.dir_actor = TrackedUObject::EMPTY;
    }

    if state.lighting.sky_intensity.active {
        if let Some(sky_comp) =
            resolve_tracked_uobject(module_base, state.lighting.sky_intensity.comp)
        {
            // SAFETY: `sky_comp` is a live `USkyLightComponent*`; flush fresh vanilla intensity to GPU.
            let fresh_vanilla: f32 =
                unsafe { *((sky_comp + OFFSET_LIGHT_COMP_INTENSITY) as *const f32) };
            if let Some((prime_opt, restore_intensity)) = plan_flush_restore_intensity(
                fresh_vanilla,
                state.lighting.sky_intensity.last_applied,
            ) {
                if let Some(prime_val) = prime_opt {
                    // SAFETY: Same live component owned by the game thread; `prime_val` is finite.
                    unsafe {
                        *((sky_comp + OFFSET_LIGHT_COMP_INTENSITY) as *mut f32) = prime_val;
                    }
                }
                set_sky_light_intensity(module_base, sky_comp, restore_intensity);
            }
            if let Some(sky_col) = gs_sky_color {
                set_sky_light_color(module_base, sky_comp, sky_col);
            }
        }
        state.lighting.sky_intensity.active = false;
    }

    if state.lighting.override_active || state.lighting.saved_dir_inscatter.is_some() {
        let fog_comp_opt: Option<usize> =
            resolve_tracked_uobject(module_base, state.lighting.fog_comp).or_else(|| {
                ws_live
                    .then(|| {
                        resolve_soft_actor_and_component(
                            module_base,
                            world_settings,
                            OFFSET_WS_HEIGHT_FOG,
                        )
                        .map(|(_actor, comp): (usize, usize)| comp)
                    })
                    .flatten()
            });
        if let Some(fog_comp) = fog_comp_opt {
            if let Some(dir_col) = gs_dir_color {
                set_fog_inscattering_color(module_base, fog_comp, dir_col);
            }
            if let Some(saved_dir_inscatter) = state.lighting.saved_dir_inscatter {
                if is_valid_linear_color(saved_dir_inscatter) {
                    set_fog_directional_inscattering_color(
                        module_base,
                        fog_comp,
                        saved_dir_inscatter,
                    );
                }
            }
        }
        state.lighting.fog_comp = TrackedUObject::EMPTY;
        state.lighting.saved_dir_inscatter = None;
    }

    if state.lighting.override_active {
        if let Some(dir_col) = gs_dir_color {
            // SAFETY: `gs` is a live `ADH_GameStateBase*`; `+0x318` is signature-locked
            // `TODMaterialParamCollection`.
            let mpc_ptr: usize = unsafe { *((gs + OFFSET_GS_TOD_MPC) as *const usize) };
            if is_uobject_alive(module_base, mpc_ptr) {
                let light_color_fname: u64 =
                    resolve_light_color_fname(module_base, &mut state.assets);
                set_mpc_vector_param(module_base, gs, mpc_ptr, light_color_fname, dir_col);
            }
        }
        state.lighting.override_active = false;
    }
}

/// Extracts and caches `BP_SkyDome_C`'s world yaw (degrees) from its `ComponentToWorld` `FQuat`
/// (`+0x1C0`) once per world.
#[cfg(windows)]
pub(super) fn refresh_cached_sky_yaw(module_base: usize, state: &mut HellAtmosphereState) {
    if state.lighting.cached_sky_yaw_deg.is_some() {
        return;
    }
    let Some(sky_mesh): Option<usize> =
        resolve_tracked_uobject(module_base, state.sky_dome.mesh_comp)
    else {
        return;
    };
    // SAFETY: `sky_mesh` was validated live via `FWeakObjectPtr::Get`; `+0x1C0` is
    // signature-locked `USceneComponent::ComponentToWorld.Rotation` (`FQuat [x, y, z, w]`).
    let raw_quat: [f32; 4] =
        unsafe { *((sky_mesh + OFFSET_SCENE_COMPONENT_QUAT) as *const [f32; 4]) };
    if let Some(yaw_deg) = extract_yaw_deg_from_quat(raw_quat) {
        state.lighting.cached_sky_yaw_deg = Some(yaw_deg);
    }
}

/// Reads a finite `FLinearColor` (`[f32; 4]`) from a live `ADH_GameStateBase*` at `offset`.
#[cfg(windows)]
fn read_gs_linear_color(gs: usize, offset: usize) -> Option<[f32; 4]> {
    // SAFETY: `gs` is a verified live `ADH_GameStateBase*`; `offset` is signature-locked
    // `+0x378` (`CurrentDirectionalLightColor`) or `+0x388` (`CurrentSkyLightColor`).
    let color: [f32; 4] = unsafe { *((gs + offset) as *const [f32; 4]) };
    is_valid_linear_color(color).then_some(color)
}

/// Reads a finite `FRotator` (`[f32; 3]`) from a live `ADH_GameStateBase*` at `offset`.
#[cfg(windows)]
fn read_gs_rotator(gs: usize, offset: usize) -> Option<[f32; 3]> {
    // SAFETY: `gs` is a verified live `ADH_GameStateBase*`; `offset` is signature-locked
    // `+0x364` (`DefaultLightRotation`).
    let rot: [f32; 3] = unsafe { *((gs + offset) as *const [f32; 3]) };
    is_valid_rotator(rot).then_some(rot)
}

/// Calls `UDH_GameplayStatics::GetDHWorldSettings(gs)` (`0xF06DB0`).
#[cfg(windows)]
fn query_dh_world_settings(module_base: usize, gs: usize) -> usize {
    let addr: usize = module_base + RVA_GET_DH_WORLD_SETTINGS;
    // SAFETY: `addr` is signature-verified `UDH_GameplayStatics::GetDHWorldSettings` (`0xF06DB0`).
    let func: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(addr) };
    func(gs)
}

/// Resolves a `TSoftObjectPtr<AActor>` on `ADH_WorldSettings` via its leading `FWeakObjectPtr`
/// (`FWeakObjectPtr::Get` `0x13E6CF0`) and returns `(actor, primary_component)` at `+0x220`.
#[cfg(windows)]
fn resolve_soft_actor_and_component(
    module_base: usize,
    world_settings: usize,
    soft_ptr_offset: usize,
) -> Option<(usize, usize)> {
    let weak_get_addr: usize = module_base + RVA_WEAK_OBJECT_PTR_GET;
    // SAFETY: `weak_get_addr` is verified `FWeakObjectPtr::Get()` (`0x13E6CF0`), matching UE4's
    // exact `TSoftObjectPtr` dereference at `0xE26230` (`HeightFog +0x440`), `0xE26981`
    // (`DirectionalLight +0x468`), and `0xE26DDE` (`SkyLight +0x490`).
    let weak_get_fn: extern "system" fn(*const UeFWeakObjectPtr) -> usize =
        unsafe { std::mem::transmute(weak_get_addr) };
    let actor: usize = weak_get_fn((world_settings + soft_ptr_offset) as *const UeFWeakObjectPtr);
    if !is_uobject_alive(module_base, actor) {
        return None;
    }
    // SAFETY: `actor` is a live `ADirectionalLight`/`ASkyLight`/`AExponentialHeightFog`;
    // `+0x220` holds its primary scene component pointer (`LightComponent` / `Component`).
    let comp: usize = unsafe { *((actor + OFFSET_SIMPLE_ACTOR_COMPONENT) as *const usize) };
    is_uobject_alive(module_base, comp).then_some((actor, comp))
}

/// Resolves and caches process-lifetime `FName("LightColor")` (`u64`) for `MPC_TOD`.
#[cfg(windows)]
fn resolve_light_color_fname(module_base: usize, assets: &mut CachedHellAssets) -> u64 {
    if assets.light_color_fname == 0 {
        assets.light_color_fname = make_fname_from_ansi(module_base, PARAM_MPC_LIGHT_COLOR);
    }
    assets.light_color_fname
}

/// Calls `ULightComponent::SetIntensity(comp, intensity)` (`0x27EFC70`).
#[cfg(windows)]
fn set_light_intensity(module_base: usize, comp: usize, intensity: f32) {
    let addr: usize = module_base + RVA_LIGHT_COMP_SET_INTENSITY;
    // SAFETY: `addr` is signature-verified `ULightComponent::SetIntensity` (`0x27EFC70`).
    let func: extern "system" fn(usize, f32) = unsafe { std::mem::transmute(addr) };
    func(comp, intensity);
}

/// Calls `ULightComponent::SetLightColor(comp, &color, b_srgb)` (`0x27F0010`).
#[cfg(windows)]
fn set_light_color(module_base: usize, comp: usize, color: [f32; 4], b_srgb: u8) {
    let addr: usize = module_base + RVA_LIGHT_COMP_SET_COLOR;
    // SAFETY: `addr` is signature-verified `ULightComponent::SetLightColor` (`0x27F0010`).
    let func: extern "system" fn(usize, *const [f32; 4], u8) = unsafe { std::mem::transmute(addr) };
    func(comp, &raw const color, b_srgb);
}

/// Calls `AActor::SetActorRotation(actor, &rot, ETeleportType::None)` (`0x266FE90`).
#[cfg(windows)]
fn set_actor_rotation(module_base: usize, actor: usize, rot: [f32; 3]) {
    let addr: usize = module_base + RVA_ACTOR_SET_ACTOR_ROTATION;
    // SAFETY: `addr` is signature-verified `AActor::SetActorRotation(const FRotator&,
    // ETeleportType)` (`0x266FE90`), matching `UpdateTimeOfDayEffects` (`0xE2732D`:
    // `rcx=actor`, `rdx=*const [f32; 3]`, `r8b=0`).
    let func: extern "system" fn(usize, *const [f32; 3], u8) -> u8 =
        unsafe { std::mem::transmute(addr) };
    let _moved: u8 = func(actor, &raw const rot, UE_TELEPORT_NONE);
}

/// Calls `USkyLightComponent::SetIntensity(comp, intensity)` (`0x283F680`).
#[cfg(windows)]
fn set_sky_light_intensity(module_base: usize, comp: usize, intensity: f32) {
    let addr: usize = module_base + RVA_SKY_LIGHT_COMP_SET_INTENSITY;
    // SAFETY: `addr` is signature-verified `USkyLightComponent::SetIntensity` (`0x283F680`).
    let func: extern "system" fn(usize, f32) = unsafe { std::mem::transmute(addr) };
    func(comp, intensity);
}

/// Calls `USkyLightComponent::SetLightColor(comp, &color)` (`0x283F6D0`).
#[cfg(windows)]
fn set_sky_light_color(module_base: usize, comp: usize, color: [f32; 4]) {
    let addr: usize = module_base + RVA_SKY_LIGHT_COMP_SET_COLOR;
    // SAFETY: `addr` is signature-verified `USkyLightComponent::SetLightColor` (`0x283F6D0`).
    let func: extern "system" fn(usize, *const [f32; 4]) = unsafe { std::mem::transmute(addr) };
    func(comp, &raw const color);
}

/// Calls `UExponentialHeightFogComponent::SetFogInscatteringColor(comp, &color)` (`0x27EF910`).
#[cfg(windows)]
fn set_fog_inscattering_color(module_base: usize, comp: usize, color: [f32; 4]) {
    let addr: usize = module_base + RVA_FOG_COMP_SET_INSCATTERING_COLOR;
    // SAFETY: `addr` is signature-verified `UExponentialHeightFogComponent::SetFogInscatteringColor`
    // (`0x27EF910`: `rcx=comp`, `rdx=*const FLinearColor`), writing `+0x20C..+0x218` + dirty flag.
    let func: extern "system" fn(usize, *const [f32; 4]) = unsafe { std::mem::transmute(addr) };
    func(comp, &raw const color);
}

/// Calls `UExponentialHeightFogComponent::SetDirectionalInscatteringColor(comp, &color)` (`0x27EF580`).
#[cfg(windows)]
fn set_fog_directional_inscattering_color(module_base: usize, comp: usize, color: [f32; 4]) {
    let addr: usize = module_base + RVA_FOG_COMP_SET_DIR_INSCATTERING_COLOR;
    // SAFETY: `addr` is signature-verified
    // `UExponentialHeightFogComponent::SetDirectionalInscatteringColor` (`0x27EF580`: `rcx=comp`,
    // `rdx=*const FLinearColor`), writing `+0x24C..+0x258` + dirty flag.
    let func: extern "system" fn(usize, *const [f32; 4]) = unsafe { std::mem::transmute(addr) };
    func(comp, &raw const color);
}

/// Calls `UKismetMaterialLibrary::SetVectorParameterValue(gs, mpc, param_name, &color)` (`0x29B9FC0`).
#[cfg(windows)]
fn set_mpc_vector_param(
    module_base: usize,
    world_ctx: usize,
    mpc: usize,
    param_name: u64,
    color: [f32; 4],
) {
    let addr: usize = module_base + RVA_KISMET_MAT_SET_VECTOR_PARAM;
    // SAFETY: `addr` is signature-verified `UKismetMaterialLibrary::SetVectorParameterValue`
    // (`0x29B9FC0`), matching `UpdateTimeOfDayEffects` (`0xE26C29`: `rcx=gs`, `rdx=mpc`,
    // `r8=FName` by value, `r9=*const FLinearColor`).
    let func: extern "system" fn(usize, usize, u64, *const [f32; 4]) =
        unsafe { std::mem::transmute(addr) };
    func(world_ctx, mpc, param_name, &raw const color);
}
