//! Concentric `Widget3DPassThrough` Blood-Eclipse skybox (`HellSkyDome`) and mathematically
//! circular Black-Hole Sun (`HellSunCore`, rotating `HellSunHaloSwirl`, and live local-space
//! Cascade `HellSunParticles`) discovered on `BP_HellManifestVFX_C`.
//!
//! All `UStaticMeshComponent`, `UParticleSystemComponent`, and `UMaterialInstanceDynamic`
//! references are tracked strictly through zero-deref [`TrackedUObject`] (`FWeakObjectPtr`)
//! handles. When `HellSkyDome` is present on the active PAK, `BP_SkyDome_C` slot `0` is never
//! swapped; older PAKs without `HellSkyDome` or the Black-Hole Sun layers gracefully fall back
//! with zero errors.

use crate::consts::hell_manifest::{
    HELL_SKY_DOME_SCALE_RATIO, HELL_SKY_FADE_TINT_RGB, HELL_SUN_AZIMUTH_OFFSET_FROM_SKY_DEG,
    HELL_SUN_CORE_TINT_RGB, HELL_SUN_ELEVATION_DEG, HELL_SUN_HALO_SPIN_DEG_PER_SEC,
    HELL_SUN_HALO_TINT_RGB, HELL_SUN_PARTICLE_BASE_OPACITY_MULT, HELL_VISUAL_EPSILON,
};
use crate::hell_manifest::compute_hell_curtain_opacity_mult;
use crate::structs::hell_manifest::{
    HellSkyMeshRole, HellSkyOverlayLayer, HellSkyOverlayState, HellSunParticlesState,
    HellVfxParticleRole,
};

#[cfg(windows)]
use crate::consts::hell_manifest::{
    HELL_SKY_FADE_MATERIAL_PATH, HELL_STATIC_MESH_MATERIAL_SLOT, HELL_SUN_CORE_DISTANCE_UU,
    HELL_SUN_CORE_MATERIAL_PATH, HELL_SUN_CORE_SCALE, HELL_SUN_EMBER_MATERIAL_PATH,
    HELL_SUN_HALO_DISTANCE_UU, HELL_SUN_HALO_MATERIAL_PATH, HELL_SUN_HALO_SCALE,
    HELL_SUN_PARTICLES_DISTANCE_UU, HELL_SUN_PARTICLES_SCALE, HELL_SUN_PARTICLE_RIM_MATERIAL_SLOT,
    HELL_SUN_PARTICLE_SCATTERED_MATERIAL_SLOT, MAX_SCANNED_VFX_COMPONENTS,
    OFFSET_MATERIAL_INSTANCE_PARENT, OFFSET_UOBJECT_CLASS_PRIVATE, PARAM_TINT_COLOR_AND_OPACITY,
    RVA_ACTOR_GET_COMPONENTS_BY_CLASS, RVA_MID_SET_VECTOR_PARAM, RVA_MID_STATIC_CLASS,
    RVA_SCENE_COMP_SET_WORLD_ROTATION_QUAT, RVA_SCENE_COMP_SET_WORLD_SCALE_3D,
    RVA_STATIC_MESH_COMP_GET_MATERIAL, RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
    RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS, RVA_USTATIC_MESH_COMP_STATIC_CLASS,
};
#[cfg(windows)]
use crate::consts::ue4::{
    OFFSET_SCENE_COMPONENT_QUAT, OFFSET_SCENE_COMPONENT_SCALE_3D,
    OFFSET_SCENE_COMPONENT_TRANSLATION,
};
#[cfg(windows)]
use crate::grimoire::ue4_ui::{is_plausible_aligned_ptr, query_static_class};
#[cfg(windows)]
use crate::hell_manifest::atmosphere::{
    activate_particle_system_component, create_or_reuse_curtain_slot_mid,
    deactivate_kill_and_hide_psc, deactivate_particle_system_component,
    primitive_create_dynamic_material_instance, psc_get_material, resolve_lazy_asset,
    resolve_opacity_mult_fname, set_mid_scalar_param, set_scene_component_visibility,
    set_scene_component_world_location,
};
#[cfg(windows)]
use crate::hell_manifest::lighting::refresh_cached_sky_yaw;
#[cfg(windows)]
use crate::hell_manifest::{
    free_ue_tarray, make_fname_from_ansi, resolve_tracked_uobject, step_hell_particles_action,
    track_live_uobject,
};
#[cfg(windows)]
use crate::preload::{
    cached_hell_sky_fade_material, cached_hell_sun_core_material, cached_hell_sun_ember_material,
    cached_hell_sun_halo_material,
};
#[cfg(windows)]
use crate::spells::is_uobject_alive;
#[cfg(windows)]
use crate::structs::hell_manifest::{
    CachedHellAssets, HellAtmosphereState, HellParticlesAction, HellParticlesPhase, TrackedUObject,
};
#[cfg(windows)]
use crate::structs::ue4::UeTArrayUsize;

/// Minimum squared quaternion or vector norm accepted before treating it as degenerate.
const QUAT_MIN_NORM_SQ: f32 = 1e-8;

/// Identity UE4 `FQuat` (`[x, y, z, w]`).
const IDENTITY_QUAT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

// ---------------------------------------------------------------------------
// Pure skybox & Black-Hole Sun math, alpha & discovery helpers (unit-tested on all platforms)
// ---------------------------------------------------------------------------

/// Computes the squared Euclidean norm `x^2 + y^2 + z^2 + w^2` of quaternion `q`.
#[must_use]
pub fn quat_norm_sq(q: [f32; 4]) -> f32 {
    q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]
}

/// Normalizes quaternion `q = [x, y, z, w]`, returning `None` if non-finite or near-zero.
#[must_use]
pub fn normalize_quat(q: [f32; 4]) -> Option<[f32; 4]> {
    if !(q[0].is_finite() && q[1].is_finite() && q[2].is_finite() && q[3].is_finite()) {
        return None;
    }
    let norm_sq: f32 = quat_norm_sq(q);
    if !norm_sq.is_finite() || norm_sq < QUAT_MIN_NORM_SQ {
        return None;
    }
    let inv_len: f32 = norm_sq.sqrt().recip();
    Some([
        q[0] * inv_len,
        q[1] * inv_len,
        q[2] * inv_len,
        q[3] * inv_len,
    ])
}

/// Computes the 3D cross product `a x b`.
#[must_use]
fn cross_vec3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Normalizes a 3D vector, returning `None` if non-finite or near-zero.
#[must_use]
fn normalize_vec3(v: [f32; 3]) -> Option<[f32; 3]> {
    if !(v[0].is_finite() && v[1].is_finite() && v[2].is_finite()) {
        return None;
    }
    let norm_sq: f32 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !norm_sq.is_finite() || norm_sq < QUAT_MIN_NORM_SQ {
        return None;
    }
    let inv_len: f32 = norm_sq.sqrt().recip();
    Some([v[0] * inv_len, v[1] * inv_len, v[2] * inv_len])
}

/// Converts a right-handed orthonormal basis whose columns are `(x, y, z)` (local `+X`, `+Y`, `+Z`
/// expressed in world space) into a unit UE4 `FQuat` (`[qx, qy, qz, qw]`) via Shepperd's method.
#[must_use]
fn mat_to_quat(x: [f32; 3], y: [f32; 3], z: [f32; 3]) -> [f32; 4] {
    let m00: f32 = x[0];
    let m10: f32 = x[1];
    let m20: f32 = x[2];
    let m01: f32 = y[0];
    let m11: f32 = y[1];
    let m21: f32 = y[2];
    let m02: f32 = z[0];
    let m12: f32 = z[1];
    let m22: f32 = z[2];

    let trace: f32 = m00 + m11 + m22;
    let raw: [f32; 4] = if trace > 0.0 {
        let s: f32 = 2.0 * (trace + 1.0).sqrt();
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s: f32 = 2.0 * (1.0 + m00 - m11 - m22).sqrt();
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s: f32 = 2.0 * (1.0 + m11 - m00 - m22).sqrt();
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s: f32 = 2.0 * (1.0 + m22 - m00 - m11).sqrt();
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };

    normalize_quat(raw).unwrap_or(IDENTITY_QUAT)
}

/// Computes the unit world-space direction vector `SunDir` from the local camera toward the
/// Black-Hole Sun at elevation `+34.65°` and azimuth `SunAz = sky_yaw_deg + 90.0°`
/// (Approach `-45.0° -> +45.0°`, Departure/Expanse `-80.432° -> +9.568°`, fallback `0.0° -> +90.0°`).
///
/// Non-finite `sky_yaw_deg` falls back safely to `0.0°`.
#[must_use]
pub fn compute_sun_direction(sky_yaw_deg: f32) -> [f32; 3] {
    let safe_yaw: f32 = if sky_yaw_deg.is_finite() {
        sky_yaw_deg
    } else {
        0.0
    };
    let az_rad: f32 = (safe_yaw + HELL_SUN_AZIMUTH_OFFSET_FROM_SKY_DEG).to_radians();
    let elev_rad: f32 = HELL_SUN_ELEVATION_DEG.to_radians();
    let (sin_elev, cos_elev): (f32, f32) = elev_rad.sin_cos();
    let (sin_az, cos_az): (f32, f32) = az_rad.sin_cos();
    [cos_elev * cos_az, cos_elev * sin_az, sin_elev]
}

/// Computes the unit base quaternion `q_base` aligning local `+Z` directly toward the camera
/// (`Z = -SunDir`, `X = normalize(cross((0, 0, 1), Z))`, `Y = cross(Z, X)`) for `HellSunCore`,
/// `HellSunHaloSwirl`, and `HellSunParticles`.
#[must_use]
pub fn compute_sun_base_quat(sky_yaw_deg: f32) -> [f32; 4] {
    let sun_dir: [f32; 3] = compute_sun_direction(sky_yaw_deg);
    let z_axis: [f32; 3] = [-sun_dir[0], -sun_dir[1], -sun_dir[2]];
    let x_axis: [f32; 3] =
        normalize_vec3(cross_vec3([0.0, 0.0, 1.0], z_axis)).unwrap_or([1.0, 0.0, 0.0]);
    let y_axis: [f32; 3] = normalize_vec3(cross_vec3(z_axis, x_axis)).unwrap_or([0.0, 1.0, 0.0]);
    mat_to_quat(x_axis, y_axis, z_axis)
}

/// Constructs a unit UE4 `FQuat` (`[x, y, z, w]`) representing a rotation by `deg` degrees around
/// local `+Z`. Returns identity on non-finite input.
#[must_use]
pub fn quat_from_z_deg(deg: f32) -> [f32; 4] {
    if !deg.is_finite() {
        return IDENTITY_QUAT;
    }
    let half_rad: f32 = (deg * 0.5).to_radians();
    let (s, c): (f32, f32) = half_rad.sin_cos();
    [0.0, 0.0, s, c]
}

/// Computes the normalized Hamilton quaternion product `a * b` matching UE4's `FQuat::operator*`
/// (`(a * b).RotateVector(v) == a.RotateVector(b.RotateVector(v))`).
#[must_use]
pub fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let raw: [f32; 4] = [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ];
    normalize_quat(raw).unwrap_or(IDENTITY_QUAT)
}

/// Rotates 3D vector `v` by unit UE4 `FQuat` `q = [x, y, z, w]`, matching `FQuat::RotateVector`.
#[must_use]
pub fn rotate_vec_by_quat(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let q_xyz: [f32; 3] = [q[0], q[1], q[2]];
    let first_cross: [f32; 3] = cross_vec3(q_xyz, v);
    let doubled: [f32; 3] = [
        2.0 * first_cross[0],
        2.0 * first_cross[1],
        2.0 * first_cross[2],
    ];
    let second_cross: [f32; 3] = cross_vec3(q_xyz, doubled);
    [
        v[0] + q[3] * doubled[0] + second_cross[0],
        v[1] + q[3] * doubled[1] + second_cross[1],
        v[2] + q[3] * doubled[2] + second_cross[2],
    ]
}

/// Computes `cam_pos + sun_dir * distance_uu`, returning `None` if any input or result is
/// non-finite or `distance_uu <= 0.0`.
#[must_use]
pub fn compute_sun_world_position(
    cam_pos: [f32; 3],
    sun_dir: [f32; 3],
    distance_uu: f32,
) -> Option<[f32; 3]> {
    if !(cam_pos[0].is_finite()
        && cam_pos[1].is_finite()
        && cam_pos[2].is_finite()
        && sun_dir[0].is_finite()
        && sun_dir[1].is_finite()
        && sun_dir[2].is_finite()
        && distance_uu.is_finite()
        && distance_uu > 0.0)
    {
        return None;
    }
    let pos: [f32; 3] = [
        cam_pos[0] + sun_dir[0] * distance_uu,
        cam_pos[1] + sun_dir[1] * distance_uu,
        cam_pos[2] + sun_dir[2] * distance_uu,
    ];
    (pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite()).then_some(pos)
}

/// Advances `HellSunHaloSwirl`'s local `+Z` spin angle (`+4.5°/sec`) modulo `360.0°`, guarding
/// non-finite or non-positive `delta_seconds` and non-finite `current_deg`.
#[must_use]
pub fn step_halo_spin_deg(current_deg: f32, delta_seconds: f32) -> f32 {
    let base: f32 = if current_deg.is_finite() {
        current_deg.rem_euclid(360.0)
    } else {
        0.0
    };
    if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
        return base;
    }
    let next: f32 = base + HELL_SUN_HALO_SPIN_DEG_PER_SEC * delta_seconds;
    if next.is_finite() {
        next.rem_euclid(360.0)
    } else {
        base
    }
}

/// Computes `MI_HellSunEmber`'s `OpacityMult` (`0.85 * eased_alpha`) for both `PS_HellSun` slots,
/// snapping non-finite inputs and `eased_alpha <= HELL_VISUAL_EPSILON` cleanly to exact `0.0`.
#[must_use]
pub fn compute_hell_sun_particle_opacity_mult(eased_alpha: f32) -> f32 {
    compute_hell_curtain_opacity_mult(HELL_SUN_PARTICLE_BASE_OPACITY_MULT, eased_alpha)
}

/// Scales `BP_SkyDome_C`'s world `Scale3D` by [`HELL_SKY_DOME_SCALE_RATIO`] (`0.330`, turning
/// `SM_Fog_Sphere1` `R=150` into `R=495,000 UU` concentric inside `BP_SkyDome_C`'s `500,000 UU`).
/// Returns `None` if any axis is non-finite or zero.
#[must_use]
pub fn compute_hell_sky_dome_scale(sky_dome_scale: [f32; 3]) -> Option<[f32; 3]> {
    if !(sky_dome_scale[0].is_finite()
        && sky_dome_scale[1].is_finite()
        && sky_dome_scale[2].is_finite())
    {
        return None;
    }
    let sx: f32 = sky_dome_scale[0] * HELL_SKY_DOME_SCALE_RATIO;
    let sy: f32 = sky_dome_scale[1] * HELL_SKY_DOME_SCALE_RATIO;
    let sz: f32 = sky_dome_scale[2] * HELL_SKY_DOME_SCALE_RATIO;
    if sx.abs() < 1e-3 || sy.abs() < 1e-3 || sz.abs() < 1e-3 {
        return None;
    }
    Some([sx, sy, sz])
}

/// Clamps `eased_alpha` to `[0.0, 1.0]`, snapping non-finite values and values `<= HELL_VISUAL_EPSILON`
/// cleanly to exact `0.0`.
#[must_use]
pub fn compute_hell_sky_overlay_alpha(eased_alpha: f32) -> f32 {
    if !eased_alpha.is_finite() {
        return 0.0;
    }
    let clamped: f32 = eased_alpha.clamp(0.0, 1.0);
    if clamped <= HELL_VISUAL_EPSILON {
        0.0
    } else {
        clamped
    }
}

/// Returns the `TintColorAndOpacity.rgb` multiplier assigned to each `Widget3DPassThrough`
/// sky/sun overlay layer (`HellSunHaloSwirl` uses HDR `[1.85, 1.35, 1.25]` in sync with
/// `BP_HellManifestVFX`; `HellSkyDome` and `HellSunCore` stay `[1.0, 1.0, 1.0]`).
#[must_use]
pub const fn hell_sky_mesh_tint_rgb(role: HellSkyMeshRole) -> [f32; 3] {
    match role {
        HellSkyMeshRole::SkyDome => HELL_SKY_FADE_TINT_RGB,
        HellSkyMeshRole::SunCore => HELL_SUN_CORE_TINT_RGB,
        HellSkyMeshRole::SunHaloSwirl => HELL_SUN_HALO_TINT_RGB,
    }
}

/// Builds the `FLinearColor` (`[r, g, b, a]`) passed to `Widget3DPassThrough::TintColorAndOpacity`.
#[must_use]
pub fn compute_hell_sky_tint_color(rgb: [f32; 3], eased_alpha: f32) -> [f32; 4] {
    [
        rgb[0],
        rgb[1],
        rgb[2],
        compute_hell_sky_overlay_alpha(eased_alpha),
    ]
}

/// Builds the role-specific `FLinearColor` (`[r, g, b, a]`) passed to
/// `Widget3DPassThrough::TintColorAndOpacity` (`SkyDome` & `SunCore` `[1.0, 1.0, 1.0, alpha]`,
/// `SunHaloSwirl` HDR `[1.85, 1.35, 1.25, alpha]`), snapping alpha cleanly to `0.0` on fade-out.
#[must_use]
pub fn compute_hell_sky_layer_tint_color(role: HellSkyMeshRole, eased_alpha: f32) -> [f32; 4] {
    compute_hell_sky_tint_color(hell_sky_mesh_tint_rgb(role), eased_alpha)
}

/// Returns `true` when an overlay layer (`HellSkyDome`, `HellSunCore`, or `HellSunHaloSwirl`)
/// should be visible (`eased_alpha > 0.001` and its required world transform / camera position is ready).
#[must_use]
pub fn should_show_sky_overlay_layer(eased_alpha: f32, transform_ready: bool) -> bool {
    transform_ready && compute_hell_sky_overlay_alpha(eased_alpha) > HELL_VISUAL_EPSILON
}

/// Returns `true` when a component's slot-0 material matches `target_mi` directly or is an
/// existing `UMaterialInstanceDynamic` whose `Parent (+0xD0)` equals `target_mi`.
#[must_use]
pub const fn matches_hell_sky_fade_material(
    slot0_mat: usize,
    mid_parent: usize,
    target_mi: usize,
) -> bool {
    slot0_mat != 0 && target_mi != 0 && (slot0_mat == target_mi || mid_parent == target_mi)
}

/// Classifies a `UStaticMeshComponent` on `BP_HellManifestVFX_C` into `SkyDome`, `SunCore`, or
/// `SunHaloSwirl` by matching slot-0 `GetMaterial(0)` (or its MID `Parent (+0xD0)`) against the
/// preloaded `MI_HellSkyFade`, `MI_HellSunCore`, and `MI_HellSunHaloSwirl` materials.
#[must_use]
pub const fn classify_hell_sky_mesh_role(
    slot0_mat: usize,
    mid_parent: usize,
    sky_fade_mi: usize,
    sun_core_mi: usize,
    sun_halo_mi: usize,
) -> Option<HellSkyMeshRole> {
    if matches_hell_sky_fade_material(slot0_mat, mid_parent, sky_fade_mi) {
        Some(HellSkyMeshRole::SkyDome)
    } else if matches_hell_sky_fade_material(slot0_mat, mid_parent, sun_core_mi) {
        Some(HellSkyMeshRole::SunCore)
    } else if matches_hell_sky_fade_material(slot0_mat, mid_parent, sun_halo_mi) {
        Some(HellSkyMeshRole::SunHaloSwirl)
    } else {
        None
    }
}

/// Disambiguates `UParticleSystemComponent` children on `BP_HellManifestVFX_C` strictly via
/// `UParticleSystemComponent::GetMaterial(0)` (`0x2A8D2E0`) matching `MI_HellSunEmber` (or an
/// existing MID whose `Parent (+0xD0)` is `MI_HellSunEmber`), ensuring `HellSnowParticles` and
/// `HellSunParticles` can never be confused regardless of `TSet` iteration order.
#[must_use]
pub const fn classify_vfx_particle_component(
    slot0_mat: usize,
    mid_parent: usize,
    sun_ember_mi: usize,
) -> HellVfxParticleRole {
    if matches_hell_sky_fade_material(slot0_mat, mid_parent, sun_ember_mi) {
        HellVfxParticleRole::Sun
    } else {
        HellVfxParticleRole::Snow
    }
}

/// Returns `true` ONLY when legacy `BP_SkyDome_C` slot-0 material swapping is allowed:
/// whenever `HellSkyDome` is currently live (or was active during this cast on a new PAK),
/// `BP_SkyDome_C` slot `0` must NEVER be swapped.
#[must_use]
pub const fn should_use_legacy_sky_dome_swap(
    has_live_sky_overlay: bool,
    had_sky_dome_in_cast: bool,
) -> bool {
    !has_live_sky_overlay && !had_sky_dome_in_cast
}

/// Clears tracked `HellSkyDome`, `HellSunCore`, `HellSunHaloSwirl`, and `HellSunParticles`
/// handles and transform/spin caches when `BP_HellManifestVFX_C` is destroyed or replaced,
/// optionally preserving `had_sky_dome_in_cast` through fade-out.
pub fn clear_sky_overlay_for_vfx_reset(
    overlay: &mut HellSkyOverlayState,
    preserve_cast_latch: bool,
) {
    let keep_latch: bool = preserve_cast_latch && overlay.had_sky_dome_in_cast;
    overlay.sky_dome = HellSkyOverlayLayer::default();
    overlay.sun_core = HellSkyOverlayLayer::default();
    overlay.sun_halo = HellSkyOverlayLayer::default();
    overlay.sun_particles = HellSunParticlesState::default();
    overlay.halo_spin_deg = 0.0;
    overlay.discovered_for_vfx = 0;
    overlay.snapped_pair = (0, 0);
    overlay.overlay_dirty = false;
    overlay.sun_overlay_dirty = false;
    overlay.had_sky_dome_in_cast = keep_latch;
}

// ---------------------------------------------------------------------------
// Game-thread UE4 runtime discovery, MID fading, Black-Hole Sun & particle sync
// ---------------------------------------------------------------------------

/// Discovers `HellSkyDome` (`MI_HellSkyFade`), `HellSunCore` (`MI_HellSunCore`),
/// `HellSunHaloSwirl` (`MI_HellSunHaloSwirl`), and `HellSunParticles` (`MI_HellSunEmber`) on a
/// live `BP_HellManifestVFX_C` actor using existing signature-locked `K2_GetComponentsByClass`
/// and `GetMaterial(0)` helpers.
#[cfg(windows)]
pub(crate) fn discover_vfx_sky_overlay(
    module_base: usize,
    vfx_actor: usize,
    overlay: &mut HellSkyOverlayState,
    assets: &mut CachedHellAssets,
    eased_alpha: f32,
    pre_discovered_sun_psc: Option<TrackedUObject>,
) {
    overlay.sky_dome = HellSkyOverlayLayer::default();
    overlay.sun_core = HellSkyOverlayLayer::default();
    overlay.sun_halo = HellSkyOverlayLayer::default();
    overlay.sun_particles = HellSunParticlesState::default();
    overlay.halo_spin_deg = 0.0;
    overlay.discovered_for_vfx = vfx_actor;
    overlay.snapped_pair = (0, 0);
    overlay.overlay_dirty = false;
    overlay.sun_overlay_dirty = false;

    let sky_fade_mi: usize = resolve_hell_sky_fade_material(module_base, assets);
    let sun_core_mi: usize = resolve_hell_sun_core_material(module_base, assets);
    let sun_halo_mi: usize = resolve_hell_sun_halo_material(module_base, assets);
    let sun_ember_mi: usize = resolve_hell_sun_ember_material(module_base, assets);
    let hide_immediately: bool = compute_hell_sky_overlay_alpha(eased_alpha) <= HELL_VISUAL_EPSILON;

    if sky_fade_mi != 0 || sun_core_mi != 0 || sun_halo_mi != 0 {
        if let Some(smc_cls) = query_static_class(module_base, RVA_USTATIC_MESH_COMP_STATIC_CLASS) {
            discover_vfx_static_mesh_layers(
                module_base,
                vfx_actor,
                smc_cls,
                overlay,
                (sky_fade_mi, sun_core_mi, sun_halo_mi),
                hide_immediately,
            );
        }
    }

    let sun_psc_tracked: TrackedUObject = match pre_discovered_sun_psc {
        Some(tracked) => tracked,
        None if sun_ember_mi != 0 => {
            discover_vfx_sun_particle_component(module_base, vfx_actor, sun_ember_mi)
        }
        None => TrackedUObject::EMPTY,
    };
    if let Some(sun_psc_ptr) = resolve_tracked_uobject(module_base, sun_psc_tracked) {
        overlay.sun_particles.comp = sun_psc_tracked;
        if hide_immediately {
            zero_existing_sun_particle_mids(
                module_base,
                sun_psc_ptr,
                sun_ember_mi,
                &mut overlay.sun_particles,
                assets,
            );
            set_scene_component_visibility(module_base, sun_psc_ptr, false);
        }
    }
}

/// Scans `UStaticMeshComponent` children on `vfx_actor` and populates `sky_dome`, `sun_core`,
/// and `sun_halo` handles via `UStaticMeshComponent::GetMaterial(0)` (`0x2831FC0`).
#[cfg(windows)]
fn discover_vfx_static_mesh_layers(
    module_base: usize,
    vfx_actor: usize,
    smc_cls: usize,
    overlay: &mut HellSkyOverlayState,
    target_mis: (usize, usize, usize),
    hide_immediately: bool,
) {
    let (sky_fade_mi, sun_core_mi, sun_halo_mi): (usize, usize, usize) = target_mis;
    let mut comps: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_comps_addr: usize = module_base + RVA_ACTOR_GET_COMPONENTS_BY_CLASS;
    // SAFETY: `get_comps_addr` is signature-verified `AActor::K2_GetComponentsByClass`
    // (`0x2667260`, Win64 sret `rdx = out_tarray`, `r8 = component_class`), and `vfx_actor` is live.
    let get_comps_fn: extern "system" fn(usize, *mut UeTArrayUsize, usize) -> usize =
        unsafe { std::mem::transmute(get_comps_addr) };
    let _out: usize = get_comps_fn(vfx_actor, &raw mut comps, smc_cls);

    if comps.num > 0 && comps.max >= comps.num && is_plausible_aligned_ptr(comps.data) {
        let count: usize = usize::try_from(comps.num)
            .unwrap_or(0)
            .min(MAX_SCANNED_VFX_COMPONENTS);
        for idx in 0..count {
            let Some(slot_addr): Option<usize> = comps
                .data
                .checked_add(idx.saturating_mul(std::mem::size_of::<usize>()))
            else {
                break;
            };
            // SAFETY: `idx < comps.num` inside freshly allocated `TArray<UActorComponent*>`.
            let smc: usize = unsafe { *(slot_addr as *const usize) };
            if !is_uobject_alive(module_base, smc) {
                continue;
            }
            let slot0_mat: usize =
                smc_get_material(module_base, smc, HELL_STATIC_MESH_MATERIAL_SLOT);
            let mid_parent: usize = read_mid_parent_if_mid(module_base, slot0_mat);
            let Some(role): Option<HellSkyMeshRole> = classify_hell_sky_mesh_role(
                slot0_mat,
                mid_parent,
                sky_fade_mi,
                sun_core_mi,
                sun_halo_mi,
            ) else {
                continue;
            };

            let target_layer: &mut HellSkyOverlayLayer = match role {
                HellSkyMeshRole::SkyDome => &mut overlay.sky_dome,
                HellSkyMeshRole::SunCore => &mut overlay.sun_core,
                HellSkyMeshRole::SunHaloSwirl => &mut overlay.sun_halo,
            };
            if target_layer.mesh_comp.is_set() {
                continue;
            }
            let tracked_comp: TrackedUObject = track_live_uobject(module_base, smc);
            if !tracked_comp.is_set() {
                continue;
            }
            target_layer.mesh_comp = tracked_comp;
            target_layer.mid = if mid_parent != 0 {
                track_live_uobject(module_base, slot0_mat)
            } else {
                TrackedUObject::EMPTY
            };
            if hide_immediately {
                set_scene_component_visibility(module_base, smc, false);
                target_layer.visible = Some(false);
            } else {
                target_layer.visible = None;
            }
            if matches!(role, HellSkyMeshRole::SkyDome) {
                overlay.had_sky_dome_in_cast = true;
            }

            if overlay.sky_dome.mesh_comp.is_set()
                && overlay.sun_core.mesh_comp.is_set()
                && overlay.sun_halo.mesh_comp.is_set()
            {
                break;
            }
        }
    }

    free_ue_tarray(module_base, comps.data);
}

/// Fallback scan locating `HellSunParticles` (`UParticleSystemComponent` whose slot-0 material
/// matches `MI_HellSunEmber` or a MID derived from it) on `vfx_actor`.
#[cfg(windows)]
fn discover_vfx_sun_particle_component(
    module_base: usize,
    vfx_actor: usize,
    sun_ember_mi: usize,
) -> TrackedUObject {
    let Some(psc_cls): Option<usize> =
        query_static_class(module_base, RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS)
    else {
        return TrackedUObject::EMPTY;
    };

    let mut comps: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_comps_addr: usize = module_base + RVA_ACTOR_GET_COMPONENTS_BY_CLASS;
    // SAFETY: `get_comps_addr` is signature-verified `AActor::K2_GetComponentsByClass`
    // (`0x2667260`, Win64 sret `rdx = out_tarray`, `r8 = component_class`), and `vfx_actor` is live.
    let get_comps_fn: extern "system" fn(usize, *mut UeTArrayUsize, usize) -> usize =
        unsafe { std::mem::transmute(get_comps_addr) };
    let _out: usize = get_comps_fn(vfx_actor, &raw mut comps, psc_cls);

    let mut found: TrackedUObject = TrackedUObject::EMPTY;
    if comps.num > 0 && comps.max >= comps.num && is_plausible_aligned_ptr(comps.data) {
        let count: usize = usize::try_from(comps.num)
            .unwrap_or(0)
            .min(MAX_SCANNED_VFX_COMPONENTS);
        for idx in 0..count {
            let Some(slot_addr): Option<usize> = comps
                .data
                .checked_add(idx.saturating_mul(std::mem::size_of::<usize>()))
            else {
                break;
            };
            // SAFETY: `idx < comps.num` inside freshly allocated `TArray<UActorComponent*>`.
            let psc: usize = unsafe { *(slot_addr as *const usize) };
            if !is_uobject_alive(module_base, psc) {
                continue;
            }
            let slot0_mat: usize =
                psc_get_material(module_base, psc, HELL_SUN_PARTICLE_RIM_MATERIAL_SLOT);
            let mid_parent: usize = read_mid_parent_if_mid(module_base, slot0_mat);
            if matches!(
                classify_vfx_particle_component(slot0_mat, mid_parent, sun_ember_mi),
                HellVfxParticleRole::Sun
            ) {
                found = track_live_uobject(module_base, psc);
                if found.is_set() {
                    break;
                }
            }
        }
    }

    free_ue_tarray(module_base, comps.data);
    found
}

/// If `HellSunParticles` already carries `MI_HellSunEmber`-derived MIDs on slot `0` or `1` (e.g.
/// created before DLL handoff), captures them and zeroes `OpacityMult = 0.0` without creating new MIDs.
#[cfg(windows)]
fn zero_existing_sun_particle_mids(
    module_base: usize,
    psc_ptr: usize,
    sun_ember_mi: usize,
    sun_particles: &mut HellSunParticlesState,
    assets: &mut CachedHellAssets,
) {
    if sun_ember_mi == 0 {
        return;
    }
    let opacity_fname: u64 = resolve_opacity_mult_fname(module_base, assets);
    for (slot, dest) in [
        (
            HELL_SUN_PARTICLE_RIM_MATERIAL_SLOT,
            &mut sun_particles.mid_slot0,
        ),
        (
            HELL_SUN_PARTICLE_SCATTERED_MATERIAL_SLOT,
            &mut sun_particles.mid_slot1,
        ),
    ] {
        let mat_ptr: usize = psc_get_material(module_base, psc_ptr, slot);
        if read_mid_parent_if_mid(module_base, mat_ptr) == sun_ember_mi {
            set_mid_scalar_param(module_base, mat_ptr, opacity_fname, 0.0);
            *dest = track_live_uobject(module_base, mat_ptr);
        }
    }
    sun_particles.opacity_dirty = false;
}

/// Zeros `TintColorAndOpacity.a` / `OpacityMult` and hides `HellSkyDome`, `HellSunCore`,
/// `HellSunHaloSwirl`, and `HellSunParticles` on an outgoing `BP_HellManifestVFX_C` actor before
/// clearing `overlay` (prevents stacking on overlapping recast).
#[cfg(windows)]
pub(crate) fn hide_and_clear_sky_overlay(
    module_base: usize,
    overlay: &mut HellSkyOverlayState,
    assets: &mut CachedHellAssets,
) {
    let tint_fname: u64 = resolve_tint_color_fname(module_base, assets);
    for (role, layer) in [
        (HellSkyMeshRole::SkyDome, overlay.sky_dome),
        (HellSkyMeshRole::SunCore, overlay.sun_core),
        (HellSkyMeshRole::SunHaloSwirl, overlay.sun_halo),
    ] {
        if let Some(mid_ptr) = resolve_tracked_uobject(module_base, layer.mid) {
            let zero_tint: [f32; 4] = compute_hell_sky_layer_tint_color(role, 0.0);
            set_mid_vector_param(module_base, mid_ptr, tint_fname, zero_tint);
        }
        if let Some(comp_ptr) = resolve_tracked_uobject(module_base, layer.mesh_comp) {
            set_scene_component_visibility(module_base, comp_ptr, false);
        }
    }

    if overlay.sun_particles.mid_slot0.is_set() || overlay.sun_particles.mid_slot1.is_set() {
        let opacity_fname: u64 = resolve_opacity_mult_fname(module_base, assets);
        if let Some(mid0) = resolve_tracked_uobject(module_base, overlay.sun_particles.mid_slot0) {
            set_mid_scalar_param(module_base, mid0, opacity_fname, 0.0);
        }
        if let Some(mid1) = resolve_tracked_uobject(module_base, overlay.sun_particles.mid_slot1) {
            set_mid_scalar_param(module_base, mid1, opacity_fname, 0.0);
        }
    }
    if let Some(psc_ptr) = resolve_tracked_uobject(module_base, overlay.sun_particles.comp) {
        deactivate_kill_and_hide_psc(module_base, psc_ptr);
    }

    clear_sky_overlay_for_vfx_reset(overlay, false);
}

/// Drives the concentric `HellSkyDome` smooth crossfade and the 3-layer circular Black-Hole Sun
/// (`HellSunCore`, rotating `HellSunHaloSwirl`, and `HellSunParticles`) each tick.
///
/// Returns `true` when `HellSkyDome` is currently live on `BP_HellManifestVFX_C` (caller must
/// NEVER swap `BP_SkyDome_C` slot `0`).
#[cfg(windows)]
pub(crate) fn update_hell_sky_overlay(
    module_base: usize,
    state: &mut HellAtmosphereState,
    cam_pos: Option<[f32; 3]>,
    delta_seconds: f32,
) -> bool {
    let eased_alpha: f32 = state.visual_alpha;
    let vfx_actor_opt: Option<usize> = resolve_tracked_uobject(module_base, state.vfx_actor);
    if let Some(vfx_actor) = vfx_actor_opt {
        if state.sky_overlay.discovered_for_vfx != vfx_actor {
            discover_vfx_sky_overlay(
                module_base,
                vfx_actor,
                &mut state.sky_overlay,
                &mut state.assets,
                eased_alpha,
                None,
            );
        }
    }

    let sky_dome_live: bool =
        resolve_tracked_uobject(module_base, state.sky_overlay.sky_dome.mesh_comp).is_some();
    if sky_dome_live {
        state.sky_overlay.had_sky_dome_in_cast = true;
    }

    let has_sun_meshes: bool = state.sky_overlay.sun_core.mesh_comp.is_set()
        || state.sky_overlay.sun_halo.mesh_comp.is_set();
    let has_sun_particles: bool = state.sky_overlay.sun_particles.comp.is_set();
    if !state.sky_overlay.sky_dome.mesh_comp.is_set() && !has_sun_meshes && !has_sun_particles {
        state.sky_overlay.overlay_dirty = false;
        state.sky_overlay.sun_overlay_dirty = false;
        return sky_dome_live;
    }

    refresh_cached_sky_yaw(module_base, state);

    let clamped_alpha: f32 = compute_hell_sky_overlay_alpha(eased_alpha);
    let active_visible: bool = clamped_alpha > HELL_VISUAL_EPSILON;

    // 1. Concentric Blood-Eclipse sky dome (`HellSkyDome`).
    if state.sky_overlay.sky_dome.mesh_comp.is_set() {
        let mut dome_snapped: bool = false;
        if let (Some(vfx_actor), Some(sky_actor)) = (
            vfx_actor_opt,
            resolve_tracked_uobject(module_base, state.sky_dome.actor),
        ) {
            let pair: (usize, usize) = (vfx_actor, sky_actor);
            dome_snapped = state.sky_overlay.snapped_pair == pair
                || snap_hell_sky_dome_to_vanilla(module_base, state, pair);
        }

        if active_visible || state.sky_overlay.overlay_dirty {
            let sky_fade_mi: usize = resolve_hell_sky_fade_material(module_base, &mut state.assets);
            let tint_fname: u64 = resolve_tint_color_fname(module_base, &mut state.assets);
            sync_sky_dome_layer(
                module_base,
                HellSkyMeshRole::SkyDome,
                &mut state.sky_overlay.sky_dome,
                sky_fade_mi,
                tint_fname,
                clamped_alpha,
                should_show_sky_overlay_layer(clamped_alpha, dome_snapped),
            );
            state.sky_overlay.overlay_dirty = active_visible;
        } else {
            ensure_overlay_layer_hidden(module_base, &mut state.sky_overlay.sky_dome);
        }
    } else {
        state.sky_overlay.overlay_dirty = false;
    }

    // 2. Circular Black-Hole Sun (`HellSunCore`, `HellSunHaloSwirl`, `HellSunParticles`).
    if has_sun_meshes || has_sun_particles {
        let sky_yaw_deg: f32 = state
            .lighting
            .cached_sky_yaw_deg
            .filter(|yaw: &f32| yaw.is_finite())
            .unwrap_or(0.0);
        let sun_dir: [f32; 3] = compute_sun_direction(sky_yaw_deg);
        let q_base: [f32; 4] = compute_sun_base_quat(sky_yaw_deg);

        if has_sun_meshes {
            drive_hell_sun_mesh_layers(
                module_base,
                state,
                cam_pos,
                sun_dir,
                q_base,
                clamped_alpha,
                delta_seconds,
            );
        } else {
            state.sky_overlay.sun_overlay_dirty = false;
        }

        if has_sun_particles {
            drive_hell_sun_particles(
                module_base,
                state,
                cam_pos,
                (sun_dir, q_base),
                (eased_alpha, clamped_alpha),
                delta_seconds,
            );
        }
    }

    sky_dome_live
}

/// Drives `HellSunCore` (`D = 80,000 UU`, `Scale = [380, 380, 1]`) and rotating `HellSunHaloSwirl`
/// (`D = 79,800 UU`, `Scale = [370, 370, 1]`, `+4.5°/sec` local `+Z` spin), strictly gated on
/// valid finite `cam_pos`.
#[cfg(windows)]
fn drive_hell_sun_mesh_layers(
    module_base: usize,
    state: &mut HellAtmosphereState,
    cam_pos: Option<[f32; 3]>,
    sun_dir: [f32; 3],
    q_base: [f32; 4],
    clamped_alpha: f32,
    delta_seconds: f32,
) {
    let active_visible: bool = clamped_alpha > HELL_VISUAL_EPSILON;
    if active_visible {
        state.sky_overlay.halo_spin_deg =
            step_halo_spin_deg(state.sky_overlay.halo_spin_deg, delta_seconds);
    }

    if !active_visible && !state.sky_overlay.sun_overlay_dirty {
        ensure_overlay_layer_hidden(module_base, &mut state.sky_overlay.sun_core);
        ensure_overlay_layer_hidden(module_base, &mut state.sky_overlay.sun_halo);
        return;
    }

    let tint_fname: u64 = resolve_tint_color_fname(module_base, &mut state.assets);
    let sun_core_mi: usize = resolve_hell_sun_core_material(module_base, &mut state.assets);
    let sun_halo_mi: usize = resolve_hell_sun_halo_material(module_base, &mut state.assets);

    let core_pos: Option<[f32; 3]> = cam_pos.and_then(|pos: [f32; 3]| {
        compute_sun_world_position(pos, sun_dir, HELL_SUN_CORE_DISTANCE_UU)
    });
    let show_core: bool = should_show_sky_overlay_layer(clamped_alpha, core_pos.is_some());
    if show_core {
        if let (Some(pos), Some(comp_ptr)) = (
            core_pos,
            resolve_tracked_uobject(module_base, state.sky_overlay.sun_core.mesh_comp),
        ) {
            set_scene_component_world_location(module_base, comp_ptr, pos);
            set_scene_component_world_rotation_quat(module_base, comp_ptr, q_base);
            set_scene_component_world_scale_3d(module_base, comp_ptr, HELL_SUN_CORE_SCALE);
        }
    }
    sync_sky_dome_layer(
        module_base,
        HellSkyMeshRole::SunCore,
        &mut state.sky_overlay.sun_core,
        sun_core_mi,
        tint_fname,
        if show_core { clamped_alpha } else { 0.0 },
        show_core,
    );

    let halo_pos: Option<[f32; 3]> = cam_pos.and_then(|pos: [f32; 3]| {
        compute_sun_world_position(pos, sun_dir, HELL_SUN_HALO_DISTANCE_UU)
    });
    let show_halo: bool = should_show_sky_overlay_layer(clamped_alpha, halo_pos.is_some());
    if show_halo {
        if let (Some(pos), Some(comp_ptr)) = (
            halo_pos,
            resolve_tracked_uobject(module_base, state.sky_overlay.sun_halo.mesh_comp),
        ) {
            let halo_rot: [f32; 4] =
                quat_mul(q_base, quat_from_z_deg(state.sky_overlay.halo_spin_deg));
            set_scene_component_world_location(module_base, comp_ptr, pos);
            set_scene_component_world_rotation_quat(module_base, comp_ptr, halo_rot);
            set_scene_component_world_scale_3d(module_base, comp_ptr, HELL_SUN_HALO_SCALE);
        }
    }
    sync_sky_dome_layer(
        module_base,
        HellSkyMeshRole::SunHaloSwirl,
        &mut state.sky_overlay.sun_halo,
        sun_halo_mi,
        tint_fname,
        if show_halo { clamped_alpha } else { 0.0 },
        show_halo,
    );

    state.sky_overlay.sun_overlay_dirty = show_core || show_halo;
}

/// Drives `HellSunParticles` (`PS_HellSun`, `MI_HellSunEmber`, `D = 79,600 UU`, `Scale = [1, 1, 1]`):
/// - Lazily binds slot-0 & slot-1 MIDs (`OpacityMult = 0.85 * alpha`).
/// - Teleports `Location` / `Rotation` / `Scale` BEFORE `SetVisibility(true)` + `Activate(false)`
///   on `Hidden/Draining -> Active`, tracking every frame while active.
/// - On `Active -> alpha <= 0.001`: zeroes `OpacityMult = 0.0`, calls gentle `Deactivate()`, keeps
///   tracking `cam_pos + SunDir * 79600.0` & `q_base` during the `2.5 s` drain, and hides once done.
#[cfg(windows)]
fn drive_hell_sun_particles(
    module_base: usize,
    state: &mut HellAtmosphereState,
    cam_pos: Option<[f32; 3]>,
    sun_frame: ([f32; 3], [f32; 4]),
    alphas: (f32, f32),
    delta_seconds: f32,
) {
    let (sun_dir, q_base): ([f32; 3], [f32; 4]) = sun_frame;
    let (raw_alpha, clamped_alpha): (f32, f32) = alphas;
    let Some(psc_ptr): Option<usize> =
        resolve_tracked_uobject(module_base, state.sky_overlay.sun_particles.comp)
    else {
        if state.sky_overlay.sun_particles.comp.is_set() {
            state.sky_overlay.sun_particles = HellSunParticlesState::default();
        }
        return;
    };

    let sun_pos: Option<[f32; 3]> = cam_pos.and_then(|pos: [f32; 3]| {
        compute_sun_world_position(pos, sun_dir, HELL_SUN_PARTICLES_DISTANCE_UU)
    });
    let want_sun_particles: bool = clamped_alpha > HELL_VISUAL_EPSILON;
    let action: HellParticlesAction = step_hell_particles_action(
        want_sun_particles,
        state.sky_overlay.sun_particles.phase,
        clamped_alpha,
        &mut state.sky_overlay.sun_particles.drain_elapsed,
        delta_seconds,
    );

    match action {
        HellParticlesAction::ActivateAndFollow => {
            let Some(pos): Option<[f32; 3]> = sun_pos else {
                if raw_alpha.is_finite() {
                    update_hell_sun_particle_mids_opacity(module_base, state, clamped_alpha);
                }
                return;
            };
            if !state.sky_overlay.sun_particles.mids_attempted {
                setup_hell_sun_particle_mids(module_base, psc_ptr, state, clamped_alpha);
            } else if raw_alpha.is_finite() {
                update_hell_sun_particle_mids_opacity(module_base, state, clamped_alpha);
            }
            // Teleport BEFORE showing/activating so particles spawn at the Black Sun rim, never `(0,0,0)`.
            set_scene_component_world_location(module_base, psc_ptr, pos);
            set_scene_component_world_rotation_quat(module_base, psc_ptr, q_base);
            set_scene_component_world_scale_3d(module_base, psc_ptr, HELL_SUN_PARTICLES_SCALE);
            if matches!(
                state.sky_overlay.sun_particles.phase,
                HellParticlesPhase::Hidden
            ) {
                set_scene_component_visibility(module_base, psc_ptr, true);
            }
            activate_particle_system_component(module_base, psc_ptr, false);
            state.sky_overlay.sun_particles.phase = HellParticlesPhase::Active;
        }
        HellParticlesAction::FollowOnly => {
            if let Some(pos) = sun_pos {
                set_scene_component_world_location(module_base, psc_ptr, pos);
                set_scene_component_world_rotation_quat(module_base, psc_ptr, q_base);
                set_scene_component_world_scale_3d(module_base, psc_ptr, HELL_SUN_PARTICLES_SCALE);
            }
            if !state.sky_overlay.sun_particles.mids_attempted {
                setup_hell_sun_particle_mids(module_base, psc_ptr, state, clamped_alpha);
            } else if raw_alpha.is_finite() {
                update_hell_sun_particle_mids_opacity(module_base, state, clamped_alpha);
            }
        }
        HellParticlesAction::DeactivateGentle => {
            update_hell_sun_particle_mids_opacity(module_base, state, 0.0);
            if let Some(pos) = sun_pos {
                set_scene_component_world_location(module_base, psc_ptr, pos);
                set_scene_component_world_rotation_quat(module_base, psc_ptr, q_base);
            }
            deactivate_particle_system_component(module_base, psc_ptr);
            state.sky_overlay.sun_particles.phase = HellParticlesPhase::Draining;
        }
        HellParticlesAction::Draining => {
            if let Some(pos) = sun_pos {
                set_scene_component_world_location(module_base, psc_ptr, pos);
                set_scene_component_world_rotation_quat(module_base, psc_ptr, q_base);
            }
            if state.sky_overlay.sun_particles.opacity_dirty {
                update_hell_sun_particle_mids_opacity(module_base, state, 0.0);
            }
        }
        HellParticlesAction::HideAfterDrain => {
            if state.sky_overlay.sun_particles.opacity_dirty {
                update_hell_sun_particle_mids_opacity(module_base, state, 0.0);
            }
            set_scene_component_visibility(module_base, psc_ptr, false);
            state.sky_overlay.sun_particles.phase = HellParticlesPhase::Hidden;
        }
        HellParticlesAction::Idle => {
            if state.sky_overlay.sun_particles.opacity_dirty {
                update_hell_sun_particle_mids_opacity(module_base, state, 0.0);
            }
        }
    }
}

/// Lazily creates or reuses slot-0 (`BlackHoleRimOrbit`) and slot-1 (`ScatteredSunEmbers`)
/// `UMaterialInstanceDynamic` handles derived from `MI_HellSunEmber` on `HellSunParticles`.
#[cfg(windows)]
fn setup_hell_sun_particle_mids(
    module_base: usize,
    psc_ptr: usize,
    state: &mut HellAtmosphereState,
    clamped_alpha: f32,
) {
    let ember_mi: usize = resolve_hell_sun_ember_material(module_base, &mut state.assets);
    if ember_mi == 0 {
        return;
    }
    state.sky_overlay.sun_particles.mids_attempted = true;
    let opacity_fname: u64 = resolve_opacity_mult_fname(module_base, &mut state.assets);

    state.sky_overlay.sun_particles.mid_slot0 = create_or_reuse_curtain_slot_mid(
        module_base,
        psc_ptr,
        HELL_SUN_PARTICLE_RIM_MATERIAL_SLOT,
        ember_mi,
        opacity_fname,
        HELL_SUN_PARTICLE_BASE_OPACITY_MULT,
        clamped_alpha,
    );
    state.sky_overlay.sun_particles.mid_slot1 = create_or_reuse_curtain_slot_mid(
        module_base,
        psc_ptr,
        HELL_SUN_PARTICLE_SCATTERED_MATERIAL_SLOT,
        ember_mi,
        opacity_fname,
        HELL_SUN_PARTICLE_BASE_OPACITY_MULT,
        clamped_alpha,
    );
    state.sky_overlay.sun_particles.opacity_dirty =
        (state.sky_overlay.sun_particles.mid_slot0.is_set()
            || state.sky_overlay.sun_particles.mid_slot1.is_set())
            && clamped_alpha > HELL_VISUAL_EPSILON;
}

/// Updates `OpacityMult = 0.85 * alpha` on both `HellSunParticles` slot MIDs when finite.
#[cfg(windows)]
fn update_hell_sun_particle_mids_opacity(
    module_base: usize,
    state: &mut HellAtmosphereState,
    alpha: f32,
) {
    if !alpha.is_finite() {
        return;
    }
    let has_any_mid: bool = state.sky_overlay.sun_particles.mid_slot0.is_set()
        || state.sky_overlay.sun_particles.mid_slot1.is_set();
    if !has_any_mid {
        state.sky_overlay.sun_particles.opacity_dirty = false;
        return;
    }

    let opacity_fname: u64 = resolve_opacity_mult_fname(module_base, &mut state.assets);
    let opacity_val: f32 = compute_hell_sun_particle_opacity_mult(alpha);
    if !opacity_val.is_finite() {
        return;
    }

    if let Some(mid0) =
        resolve_tracked_uobject(module_base, state.sky_overlay.sun_particles.mid_slot0)
    {
        set_mid_scalar_param(module_base, mid0, opacity_fname, opacity_val);
    } else if state.sky_overlay.sun_particles.mid_slot0.is_set() {
        state.sky_overlay.sun_particles.mid_slot0 = TrackedUObject::EMPTY;
    }

    if let Some(mid1) =
        resolve_tracked_uobject(module_base, state.sky_overlay.sun_particles.mid_slot1)
    {
        set_mid_scalar_param(module_base, mid1, opacity_fname, opacity_val);
    } else if state.sky_overlay.sun_particles.mid_slot1.is_set() {
        state.sky_overlay.sun_particles.mid_slot1 = TrackedUObject::EMPTY;
    }

    state.sky_overlay.sun_particles.opacity_dirty =
        (state.sky_overlay.sun_particles.mid_slot0.is_set()
            || state.sky_overlay.sun_particles.mid_slot1.is_set())
            && opacity_val > 0.0;
}

/// Snaps `HellSkyDome` once per `(vfx, sky_dome)` pair to `BP_SkyDome_C`'s `ComponentToWorld`
/// location, world rotation (`FQuat`), and `world_scale * 0.330` (`R = 495k UU`).
#[cfg(windows)]
fn snap_hell_sky_dome_to_vanilla(
    module_base: usize,
    state: &mut HellAtmosphereState,
    pair: (usize, usize),
) -> bool {
    let Some(hell_comp): Option<usize> =
        resolve_tracked_uobject(module_base, state.sky_overlay.sky_dome.mesh_comp)
    else {
        return false;
    };
    let Some(vanilla_comp): Option<usize> =
        resolve_tracked_uobject(module_base, state.sky_dome.mesh_comp)
    else {
        return false;
    };

    // SAFETY: `vanilla_comp` was validated live via `FWeakObjectPtr::Get`; `+0x1C0`, `+0x1D0`,
    // and `+0x1E0` are signature-locked `USceneComponent::ComponentToWorld` fields verified in
    // `USceneComponent::K2_GetComponentToWorld` (`0x280D750`).
    let (raw_rot, raw_loc, raw_scale): ([f32; 4], [f32; 3], [f32; 3]) = unsafe {
        (
            *((vanilla_comp + OFFSET_SCENE_COMPONENT_QUAT) as *const [f32; 4]),
            *((vanilla_comp + OFFSET_SCENE_COMPONENT_TRANSLATION) as *const [f32; 3]),
            *((vanilla_comp + OFFSET_SCENE_COMPONENT_SCALE_3D) as *const [f32; 3]),
        )
    };
    if !(raw_loc[0].is_finite() && raw_loc[1].is_finite() && raw_loc[2].is_finite()) {
        return false;
    }
    let Some(norm_rot): Option<[f32; 4]> = normalize_quat(raw_rot) else {
        return false;
    };
    let Some(target_scale): Option<[f32; 3]> = compute_hell_sky_dome_scale(raw_scale) else {
        return false;
    };

    set_scene_component_world_location(module_base, hell_comp, raw_loc);
    set_scene_component_world_rotation_quat(module_base, hell_comp, norm_rot);
    set_scene_component_world_scale_3d(module_base, hell_comp, target_scale);
    state.sky_overlay.snapped_pair = pair;
    true
}

/// Lazily creates or reuses a slot-0 `UMaterialInstanceDynamic` on a `Widget3DPassThrough` mesh
/// layer (`HellSkyDome`, `HellSunCore`, or `HellSunHaloSwirl`), writes
/// `TintColorAndOpacity` using the role's RGB tint (`HellSunHaloSwirl` uses HDR
/// `[1.85, 1.35, 1.25]`; `HellSkyDome` & `HellSunCore` use `[1.0, 1.0, 1.0]`), and updates
/// `SetVisibility(visible)` on transitions.
#[cfg(windows)]
fn sync_sky_dome_layer(
    module_base: usize,
    role: HellSkyMeshRole,
    layer: &mut HellSkyOverlayLayer,
    expected_mi: usize,
    tint_fname: u64,
    clamped_alpha: f32,
    visible: bool,
) {
    let Some(comp_ptr): Option<usize> = resolve_tracked_uobject(module_base, layer.mesh_comp)
    else {
        if layer.mesh_comp.is_set() {
            *layer = HellSkyOverlayLayer::default();
        }
        return;
    };

    let mut mid_opt: Option<usize> = resolve_tracked_uobject(module_base, layer.mid);
    if mid_opt.is_none() {
        if layer.mid.is_set() {
            layer.mid = TrackedUObject::EMPTY;
        }
        if expected_mi != 0 {
            let slot0_mat: usize =
                smc_get_material(module_base, comp_ptr, HELL_STATIC_MESH_MATERIAL_SLOT);
            let mid_parent: usize = read_mid_parent_if_mid(module_base, slot0_mat);
            if mid_parent == expected_mi {
                layer.mid = track_live_uobject(module_base, slot0_mat);
                mid_opt = resolve_tracked_uobject(module_base, layer.mid);
            } else if visible && slot0_mat == expected_mi {
                let created: usize = primitive_create_dynamic_material_instance(
                    module_base,
                    comp_ptr,
                    HELL_STATIC_MESH_MATERIAL_SLOT,
                    expected_mi,
                );
                if is_uobject_alive(module_base, created)
                    && smc_get_material(module_base, comp_ptr, HELL_STATIC_MESH_MATERIAL_SLOT)
                        == created
                {
                    layer.mid = track_live_uobject(module_base, created);
                    mid_opt = resolve_tracked_uobject(module_base, layer.mid);
                }
            }
        }
    }

    if let Some(mid_ptr) = mid_opt {
        let tint: [f32; 4] = compute_hell_sky_layer_tint_color(role, clamped_alpha);
        set_mid_vector_param(module_base, mid_ptr, tint_fname, tint);
    }

    if layer.visible != Some(visible) {
        set_scene_component_visibility(module_base, comp_ptr, visible);
        layer.visible = Some(visible);
    }
}

/// Ensures a `Widget3DPassThrough` overlay layer has `SetVisibility(false)` applied while idle.
#[cfg(windows)]
fn ensure_overlay_layer_hidden(module_base: usize, layer: &mut HellSkyOverlayLayer) {
    let Some(comp_ptr): Option<usize> = resolve_tracked_uobject(module_base, layer.mesh_comp)
    else {
        if layer.mesh_comp.is_set() {
            *layer = HellSkyOverlayLayer::default();
        }
        return;
    };
    if layer.visible != Some(false) {
        set_scene_component_visibility(module_base, comp_ptr, false);
        layer.visible = Some(false);
    }
}

/// Resolves `MI_HellSkyFade` via its startup-preloaded atomic or lazy `StaticLoadObject`.
#[cfg(windows)]
fn resolve_hell_sky_fade_material(module_base: usize, assets: &mut CachedHellAssets) -> usize {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_sky_fade_mat,
        cached_hell_sky_fade_material(),
        RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        HELL_SKY_FADE_MATERIAL_PATH,
    )
    .unwrap_or(0)
}

/// Resolves `MI_HellSunCore` via its startup-preloaded atomic or lazy `StaticLoadObject`.
#[cfg(windows)]
fn resolve_hell_sun_core_material(module_base: usize, assets: &mut CachedHellAssets) -> usize {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_sun_core_mat,
        cached_hell_sun_core_material(),
        RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        HELL_SUN_CORE_MATERIAL_PATH,
    )
    .unwrap_or(0)
}

/// Resolves `MI_HellSunHaloSwirl` via its startup-preloaded atomic or lazy `StaticLoadObject`.
#[cfg(windows)]
fn resolve_hell_sun_halo_material(module_base: usize, assets: &mut CachedHellAssets) -> usize {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_sun_halo_mat,
        cached_hell_sun_halo_material(),
        RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        HELL_SUN_HALO_MATERIAL_PATH,
    )
    .unwrap_or(0)
}

/// Resolves `MI_HellSunEmber` via its startup-preloaded atomic or lazy `StaticLoadObject`.
#[cfg(windows)]
pub(crate) fn resolve_hell_sun_ember_material(
    module_base: usize,
    assets: &mut CachedHellAssets,
) -> usize {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_sun_ember_mat,
        cached_hell_sun_ember_material(),
        RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        HELL_SUN_EMBER_MATERIAL_PATH,
    )
    .unwrap_or(0)
}

/// Resolves and caches process-lifetime `FName("TintColorAndOpacity")` (`u64`).
#[cfg(windows)]
fn resolve_tint_color_fname(module_base: usize, assets: &mut CachedHellAssets) -> u64 {
    if assets.tint_color_and_opacity_fname == 0 {
        assets.tint_color_and_opacity_fname =
            make_fname_from_ansi(module_base, PARAM_TINT_COLOR_AND_OPACITY);
    }
    assets.tint_color_and_opacity_fname
}

/// Returns `UMaterialInstance::Parent (+0xD0)` when `mat_ptr` is a live `UMaterialInstanceDynamic`,
/// or `0` otherwise.
#[cfg(windows)]
pub(crate) fn read_mid_parent_if_mid(module_base: usize, mat_ptr: usize) -> usize {
    if !is_uobject_alive(module_base, mat_ptr) {
        return 0;
    }
    let Some(mid_cls): Option<usize> = query_static_class(module_base, RVA_MID_STATIC_CLASS) else {
        return 0;
    };
    // SAFETY: `mat_ptr` is a verified live `UObject*`; `+0x10` (`ClassPrivate`) is signature-locked
    // in `UPrimitiveComponent::CreateDynamicMaterialInstance` (`0x27D6225`).
    let obj_cls: usize = unsafe { *((mat_ptr + OFFSET_UOBJECT_CLASS_PRIVATE) as *const usize) };
    if obj_cls != mid_cls {
        return 0;
    }
    // SAFETY: `mat_ptr` was just confirmed to be a live `UMaterialInstanceDynamic*`; `+0xD0`
    // (`UMaterialInstance::Parent`) is signature-locked in `UMaterialInstance::GetMaterial` (`0x2A115A0`).
    unsafe { *((mat_ptr + OFFSET_MATERIAL_INSTANCE_PARENT) as *const usize) }
}

/// Calls `UStaticMeshComponent::GetMaterial(smc, element_index)` (`0x2831FC0`, vtable `+0x560`).
#[cfg(windows)]
fn smc_get_material(module_base: usize, smc: usize, element_index: i32) -> usize {
    let addr: usize = module_base + RVA_STATIC_MESH_COMP_GET_MATERIAL;
    // SAFETY: `addr` is signature-verified `UStaticMeshComponent::GetMaterial` (`0x2831FC0`),
    // and `smc` was validated live on the game thread.
    let func: extern "system" fn(usize, i32) -> usize = unsafe { std::mem::transmute(addr) };
    func(smc, element_index)
}

/// Calls `USceneComponent::SetWorldRotation(comp, &quat, false, nullptr, ETeleportType::None)` (`0x2817000`).
#[cfg(windows)]
fn set_scene_component_world_rotation_quat(module_base: usize, comp: usize, quat: [f32; 4]) {
    let addr: usize = module_base + RVA_SCENE_COMP_SET_WORLD_ROTATION_QUAT;
    // SAFETY: `addr` is signature-verified `USceneComponent::SetWorldRotation(const FQuat&, bool,
    // FHitResult*, ETeleportType)` (`0x2817000`); Win64 ABI passes `rcx=this`, `rdx=&FQuat` (loaded
    // via unaligned `movups` in `0x2809160`), `r8b=bSweep`, `r9=OutSweepHitResult`, `[rsp+28h]=Teleport`.
    let func: extern "system" fn(usize, *const [f32; 4], u8, usize, u8) =
        unsafe { std::mem::transmute(addr) };
    func(comp, &raw const quat, 0, 0, 0);
}

/// Calls `USceneComponent::SetWorldScale3D(comp, &scale)` (`0x2817260`).
#[cfg(windows)]
fn set_scene_component_world_scale_3d(module_base: usize, comp: usize, scale: [f32; 3]) {
    let addr: usize = module_base + RVA_SCENE_COMP_SET_WORLD_SCALE_3D;
    // SAFETY: `addr` is signature-verified `USceneComponent::SetWorldScale3D(FVector)` (`0x2817260`);
    // Win64 ABI passes 12-byte `FVector` by hidden pointer in `rdx`, verified via `execSetWorldScale3D`
    // (`0x2EC971F`: `lea rdx, [rsp+30h]`).
    let func: extern "system" fn(usize, *const [f32; 3]) = unsafe { std::mem::transmute(addr) };
    func(comp, &raw const scale);
}

/// Calls `UMaterialInstanceDynamic::SetVectorParameterValue(mid, param_name, &color)` (`0x2A1E9D0`).
#[cfg(windows)]
fn set_mid_vector_param(module_base: usize, mid: usize, param_name: u64, color: [f32; 4]) {
    let addr: usize = module_base + RVA_MID_SET_VECTOR_PARAM;
    // SAFETY: `addr` is signature-verified `UMaterialInstanceDynamic::SetVectorParameterValue`
    // (`0x2A1E9D0`); Win64 ABI passes `rcx=this`, `rdx=FName`, `r8=*const FLinearColor` (loaded via
    // `movups`), verified via `execSetVectorParameterValue` (`0x2E82A24`).
    let func: extern "system" fn(usize, u64, *const [f32; 4]) =
        unsafe { std::mem::transmute(addr) };
    func(mid, param_name, &raw const color);
}
