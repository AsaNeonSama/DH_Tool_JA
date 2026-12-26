//! Client-side Hell Manifest (`TS_HellManifest_C`) atmosphere, skybox, zero-HeightFog pure-unlit
//! 3-ring crimson mist layers (`PS_HellSnow` v2 inner `~15 m` / outer `~21.5 m` rings progressively
//! reducing distant visibility with `MID` `OpacityMult` fading), Explorer-only crewmate
//! hallucination model/name scramble, and sanity-recovery HUD restoration.
//!
//! Signals active spell state directly from replicated `ADH_GameStateBase::ActiveSpells (+0x338)`
//! (`COND_None`, replicated to all clients regardless of faction), enforcing:
//! - Cabin-only safe zone via `ADH_HumanCharacter::bInMainShipVolume (+0xE44)` (open ship deck is
//!   NOT safe).
//! - **Cohesive Blood-Eclipse world lighting** matched 1:1 to `T_HellSky_Panorama` v1 across Day,
//!   Night, and all 3 maps: absolute `DirectionalLight` (`2.60`, `(0.96, 0.30, 0.24, 1.0)`, Black
//!   Sun rotation `(-34.65°, sky_yaw - 90°, 0°)`), `SkyLight` (`0.55`, `(0.58, 0.20, 0.21, 1.0)`),
//!   `HeightFog` `FogInscatteringColor` (`(0.058, 0.014, 0.014, 1.0)`) &
//!   `DirectionalInscatteringColor` (`(0.12, 0.022, 0.018, 1.0)`) while leaving `FogDensity` 100%
//!   untouched, `MPC_TOD.LightColor` (`(0.52, 0.14, 0.13, 0.22)`), concentric `HellSkyDome`
//!   smooth crossfade (with legacy `BP_SkyDome_C` fallback), and DLL-owned camera-tracked
//!   `BP_HellManifestVFX_C` `HellSnowParticles` (inner `~15 m` and outer `~21.5 m` unlit crimson
//!   mist layers progressively reducing distant visibility rather than completely obscuring beyond
//!   25 m, with per-frame `MID` `OpacityMult` fade + snowflakes) & `HellPostProcess` (`BlendWeight = 1.00 *
//!   eased_alpha`) for ALL players (Explorers and Thralls) off-cabin while keeping
//!   `PrimaryActorTick` disabled so Pure-PAK `EventGraph` never double-runs.
//! - Bulletproof client-side spell expiration (`server_world_time > cast_time + tier_duration + 1.5`
//!   for `30s / 60s / 90s` tiers and immediate teardown when `BP_HellManifestVFX_C` is destroyed)
//!   so zombie `ActiveSpells` entries (e.g. after console `SetIsThrall 0`) never lock effects on
//!   permanently.
//! - Vanilla sanity-clobbered HUD stat recovery (`CurrentHealth` + `HealthState`, `CurrentHunger`,
//!   `CurrentWarmth` restored from `RealCurrent*` once `CurrentSanity >= 0.999`).
//! - Per-observer randomized crewmate model + nameplate/spyglass scramble for **Explorers only**
//!   (`!IsThrall`) off-cabin via `ADH_HumanCharacter::InitAppearance (+0xDD4E49)` and
//!   `ADH_HumanCharacter::GetCurrentName (0xDD0720)`, with staggered `1 / frame` restore on entering
//!   a ship cabin, re-application on stepping back out, and full restoration when the spell ends.

#[cfg(windows)]
mod atmosphere;
#[cfg(windows)]
mod hallucination;
mod lighting;
mod sky_dome;

pub use lighting::{
    compute_absolute_light_intensity, compute_black_sun_rotation,
    compute_blood_eclipse_light_frame, extract_yaw_deg_from_quat, is_valid_linear_color,
    is_valid_rotator, lerp_rotator_shortest, normalize_angle_deg, plan_flush_restore_intensity,
    plan_pre_tod_restore_float, try_compute_finite_light_intensity,
};
pub use sky_dome::{
    classify_hell_sky_mesh_role, classify_vfx_particle_component, clear_sky_overlay_for_vfx_reset,
    compute_hell_sky_dome_scale, compute_hell_sky_layer_tint_color, compute_hell_sky_overlay_alpha,
    compute_hell_sky_tint_color, compute_hell_sun_particle_opacity_mult, compute_sun_base_quat,
    compute_sun_direction, compute_sun_world_position, hell_sky_mesh_tint_rgb,
    matches_hell_sky_fade_material, normalize_quat, quat_from_z_deg, quat_mul, quat_norm_sq,
    rotate_vec_by_quat, should_show_sky_overlay_layer, should_use_legacy_sky_dome_swap,
    step_halo_spin_deg,
};

#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
use crate::consts::grimoire::{
    OFFSET_UOBJECT_OUTER_PRIVATE, RVA_FMEMORY_FREE, RVA_STATIC_LOAD_OBJECT,
};
use crate::consts::hell_manifest::{
    DERANGEMENT_MAX_RETRIES, HELL_MANIFEST_CLOCK_BACKWARD_RESET_SEC, HELL_MANIFEST_DURATION_T1_SEC,
    HELL_MANIFEST_DURATION_T2_SEC, HELL_MANIFEST_DURATION_T3_SEC, HELL_MANIFEST_EXPIRY_GRACE_SEC,
    HELL_MANIFEST_SPELL_CLASS_NAME, HELL_MANIFEST_VFX_CLASS_NAME, HELL_PARTICLES_DRAIN_HIDE_SEC,
    HELL_POST_PROCESS_MAX_WEIGHT, HELL_SANITY_RECOVERED_THRESHOLD, HELL_SANITY_STAT_EPSILON,
    HELL_SKY_SWAP_OFF_ALPHA, HELL_SKY_SWAP_ON_ALPHA, HELL_VALID_WORLD_POS_MIN_LEN_SQ,
    HELL_VFX_RESCAN_INTERVAL_SEC, HELL_VISUAL_EPSILON, HELL_VISUAL_FADE_IN_SPEED,
    HELL_VISUAL_FADE_OUT_SPEED, ROLE_AUTHORITY, SKY_DOME_CLASS_NAME,
};
#[cfg(windows)]
use crate::consts::hell_manifest::{
    DETOUR_GS_UPDATE_TOD_EFFECTS, DETOUR_HUMAN_GET_CURRENT_NAME, DETOUR_HUMAN_INIT_APPEARANCE,
    FSPELL_INSTANCE_STRIDE, HELL_MANIFEST_DETOUR_SPECS, HELL_MANIFEST_HELPER_SIGNATURES,
    MAX_ACTIVE_SPELLS_SCAN, OFFSET_FSPELL_INSTANCE_CAST_TIER, OFFSET_FSPELL_INSTANCE_CAST_TIME,
    OFFSET_GS_ACTIVE_SPELLS, OFFSET_HUMAN_IN_MAIN_SHIP_VOLUME, RVA_FNAME_FROM_ANSI,
    RVA_GET_DH_PLAYER_CHARACTER, RVA_GS_GET_SERVER_WORLD_TIME_SECONDS, RVA_WEAK_OBJECT_PTR_ASSIGN,
    UE_FNAME_ADD,
};
#[cfg(windows)]
use crate::consts::preload::RVA_UCLASS_STATIC_CLASS;
#[cfg(windows)]
use crate::consts::ue4::{
    CORE_UE4_HELPER_SIGNATURES, FNAME_ENTRY_HEADER_BYTES, FNAME_ENTRY_STRIDE,
    FNAME_POOL_BLOCK_BYTES, FNAME_POOL_MAX_BLOCKS, OFFSET_FNAME_POOL_BLOCKS,
    OFFSET_ULEVEL_OWNING_WORLD, OFFSET_UOBJECT_NAME_COMPARISON_INDEX,
    RVA_ACTOR_EXEC_GET_LOCATION_ROOT_PROBE, RVA_CHARACTER_IS_ALIVE, RVA_FNAME_ENTRY_HEADER_PROBE,
    RVA_FNAME_GET_PLAIN_NAME_STRING, RVA_FNAME_POOL_BLOCK_STRIDE_PROBE,
    RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS, RVA_GNAME_POOL, RVA_GUOBJECT_ARRAY_NUM_ELEMENTS,
    RVA_GUOBJECT_ARRAY_OBJECTS, RVA_HUMAN_CHARACTER_IS_THRALL, RVA_HUMAN_CHARACTER_STATIC_CLASS,
    RVA_NAME_POOL_INITIALIZED, RVA_SCENE_COMPONENT_GET_COMPONENT_TO_WORLD, RVA_WEAK_OBJECT_PTR_GET,
    SIG_HUMAN_CHARACTER_IS_THRALL, SIG_HUMAN_CHARACTER_STATIC_CLASS,
};
#[cfg(windows)]
use crate::grimoire::ue4_ui::is_plausible_aligned_ptr;
use crate::grimoire::unit_f32_to_u8;
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::verify_image_signature;
#[cfg(windows)]
use crate::spells::{decode_fname_entry_header, is_uobject_alive};
#[cfg(windows)]
use crate::structs::grimoire::HelperSignatureSpec;
use crate::structs::hell_manifest::{
    ActiveHellSpell, CurtainMidSlotAction, DisguisedHumanEntry, HellParticlesAction,
    HellParticlesPhase, HellVfxScanDecision, LocalFaction,
};
#[cfg(windows)]
use crate::structs::hell_manifest::{HellManifestState, TrackedUObject};
#[cfg(windows)]
use crate::structs::patch::DetourBinding;
#[cfg(windows)]
use crate::structs::ue4::{UeFWeakObjectPtr, UeTArrayUsize};

/// Cached image base of `DreadHunger-Win64-Shipping.exe` for Hell Manifest hooks.
#[cfg(windows)]
static HELL_MODULE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline for `ADH_HumanCharacter::InitAppearance + 0x9` (`0xDD4E49`).
#[cfg(windows)]
static ORIG_INIT_APPEARANCE_ENTRY: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline for `ADH_HumanCharacter::GetCurrentName` (`0xDD0720`).
#[cfg(windows)]
static ORIG_GET_CURRENT_NAME: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline for `ADH_GameStateBase::UpdateTimeOfDayEffects` (`0xE26180`).
#[cfg(windows)]
static ORIG_UPDATE_TOD_EFFECTS: AtomicUsize = AtomicUsize::new(0);

/// Game-thread runtime state protected by a lightweight `Mutex` (no `static mut`).
#[cfg(windows)]
static HELL_STATE: OnceLock<Mutex<HellManifestState>> = OnceLock::new();

/// Re-entrancy guard flag preventing recursive `UpdateTimeOfDayEffects` pre/post hook execution.
#[cfg(windows)]
static IN_UPDATE_TOD_HOOK: AtomicBool = AtomicBool::new(false);

/// Per-process entropy salt ensuring every client rolls a distinct crewmate derangement.
#[cfg(windows)]
static CLIENT_RANDOM_SALT: OnceLock<u64> = OnceLock::new();

// ---------------------------------------------------------------------------
// Pure deterministic helpers (unit-tested on all platforms)
// ---------------------------------------------------------------------------

/// Returns `true` when an ASCII `FName` plain string matches `"TS_HellManifest_C"`.
#[must_use]
pub fn match_hell_manifest_class_name(bytes: &[u8]) -> bool {
    bytes == HELL_MANIFEST_SPELL_CLASS_NAME
}

/// Returns `true` when a UTF-16LE `FName` plain string matches `"TS_HellManifest_C"`.
#[must_use]
pub fn match_hell_manifest_class_name_wide(units: &[u16]) -> bool {
    units.len() == HELL_MANIFEST_SPELL_CLASS_NAME.len()
        && units
            .iter()
            .zip(HELL_MANIFEST_SPELL_CLASS_NAME.iter())
            .all(|(u, b): (&u16, &u8)| *u == u16::from(*b))
}

/// Returns `true` when an ASCII `FName` plain string matches `"BP_HellManifestVFX_C"`.
#[must_use]
pub fn match_hell_vfx_class_name(bytes: &[u8]) -> bool {
    bytes == HELL_MANIFEST_VFX_CLASS_NAME
}

/// Returns `true` when a UTF-16LE `FName` plain string matches `"BP_HellManifestVFX_C"`.
#[must_use]
pub fn match_hell_vfx_class_name_wide(units: &[u16]) -> bool {
    units.len() == HELL_MANIFEST_VFX_CLASS_NAME.len()
        && units
            .iter()
            .zip(HELL_MANIFEST_VFX_CLASS_NAME.iter())
            .all(|(u, b): (&u16, &u8)| *u == u16::from(*b))
}

/// Returns `true` when an ASCII `FName` plain string matches `"BP_SkyDome_C"`.
#[must_use]
pub fn match_sky_dome_class_name(bytes: &[u8]) -> bool {
    bytes == SKY_DOME_CLASS_NAME
}

/// Returns `true` when a UTF-16LE `FName` plain string matches `"BP_SkyDome_C"`.
#[must_use]
pub fn match_sky_dome_class_name_wide(units: &[u16]) -> bool {
    units.len() == SKY_DOME_CLASS_NAME.len()
        && units
            .iter()
            .zip(SKY_DOME_CLASS_NAME.iter())
            .all(|(u, b): (&u16, &u8)| *u == u16::from(*b))
}

/// Returns the expected server spell duration in seconds for a `TS_HellManifest_C` tier byte
/// (`ETotemSpellTiers`: `2` = T1 `30 s`, `3` = T2 `60 s`, `4` = T3 `90 s`, fallback `90 s`).
#[must_use]
pub const fn hell_manifest_tier_duration_sec(cast_tier: u8) -> f32 {
    match cast_tier {
        2 => HELL_MANIFEST_DURATION_T1_SEC,
        3 => HELL_MANIFEST_DURATION_T2_SEC,
        _ => HELL_MANIFEST_DURATION_T3_SEC,
    }
}

/// Returns `true` when `spell` has exceeded `cast_time + tier_duration + 1.5 s` according to
/// `AGameStateBase::GetServerWorldTimeSeconds` (or the server clock jumped backward by more than
/// `30 s`), guarding against zombie `ActiveSpells` entries left behind by console `SetIsThrall 0`.
///
/// Fails safe (`false`) on non-finite or non-positive clock readings so an uninitialized clock
/// never cuts short a valid spell.
#[must_use]
pub fn is_hell_spell_expired_by_time(spell: ActiveHellSpell, server_world_time: f32) -> bool {
    if !server_world_time.is_finite() || server_world_time <= 0.0 || !spell.cast_time.is_finite() {
        return false;
    }
    let deadline: f32 = spell.cast_time
        + hell_manifest_tier_duration_sec(spell.cast_tier)
        + HELL_MANIFEST_EXPIRY_GRACE_SEC;
    server_world_time > deadline
        || server_world_time + HELL_MANIFEST_CLOCK_BACKWARD_RESET_SEC < spell.cast_time
}

/// Filters all replicated `TS_HellManifest_C` entries in `ActiveSpells` against both the server
/// world clock timeout and `ended_vfx_cutoff_time` (highest `CastTime` whose observed
/// `BP_HellManifestVFX_C` actor was already destroyed), returning the newest still-live cast.
#[must_use]
pub fn select_live_hell_spell(
    candidates: &[ActiveHellSpell],
    server_world_time: f32,
    ended_vfx_cutoff_time: Option<f32>,
) -> Option<ActiveHellSpell> {
    let valid_cutoff: Option<f32> = ended_vfx_cutoff_time.filter(|t: &f32| t.is_finite());
    let mut best: Option<ActiveHellSpell> = None;
    for &entry in candidates {
        if !entry.cast_time.is_finite() {
            continue;
        }
        if let Some(cutoff) = valid_cutoff {
            if entry.cast_time <= cutoff {
                continue;
            }
        }
        if is_hell_spell_expired_by_time(entry, server_world_time) {
            continue;
        }
        let take_entry: bool = match best {
            None => true,
            Some(prev) => entry.cast_time >= prev.cast_time,
        };
        if take_entry {
            best = Some(entry);
        }
    }
    best
}

/// Determines the per-tick camera-tracking, gentle deactivation, and post-drain visibility action
/// for `BP_HellManifestVFX_C`'s primary `HellSnowParticles` component (`E0..E2`).
///
/// Never triggers an abrupt 1-frame `KillParticlesForced()` pop on cabin entry or spell expiry:
/// calls `Deactivate()` only so existing crimson clouds and snowflakes drift away naturally, then
/// hides the component only once `eased_alpha <= HELL_VISUAL_EPSILON` AND at least
/// [`HELL_PARTICLES_DRAIN_HIDE_SEC`] (`2.5 s`) have elapsed since deactivation.
#[must_use]
pub fn step_hell_particles_action(
    want_particles: bool,
    phase: HellParticlesPhase,
    eased_alpha: f32,
    drain_elapsed: &mut f32,
    delta_seconds: f32,
) -> HellParticlesAction {
    if want_particles {
        *drain_elapsed = 0.0;
        return match phase {
            HellParticlesPhase::Active => HellParticlesAction::FollowOnly,
            HellParticlesPhase::Hidden | HellParticlesPhase::Draining => {
                HellParticlesAction::ActivateAndFollow
            }
        };
    }

    match phase {
        HellParticlesPhase::Active => {
            *drain_elapsed = 0.0;
            HellParticlesAction::DeactivateGentle
        }
        HellParticlesPhase::Hidden => {
            *drain_elapsed = 0.0;
            HellParticlesAction::Idle
        }
        HellParticlesPhase::Draining => {
            let dt: f32 = if delta_seconds.is_finite() && delta_seconds > 0.0 {
                delta_seconds.min(0.25)
            } else {
                0.0
            };
            let next_elapsed: f32 = if drain_elapsed.is_finite() && *drain_elapsed >= 0.0 {
                *drain_elapsed + dt
            } else {
                dt
            };
            *drain_elapsed = next_elapsed;

            let alpha_settled: bool =
                !eased_alpha.is_finite() || eased_alpha <= HELL_VISUAL_EPSILON;
            if alpha_settled && next_elapsed >= HELL_PARTICLES_DRAIN_HIDE_SEC {
                *drain_elapsed = 0.0;
                HellParticlesAction::HideAfterDrain
            } else {
                HellParticlesAction::Draining
            }
        }
    }
}

/// Evaluates fog-veiled hysteresis for swapping `BP_SkyDome_C` to/from `MI_HellSky`.
///
/// Swaps to `MI_HellSky` once `eased_alpha >= 0.45` (heavily veiled behind crimson sky fog) and
/// restores the original sky material once `eased_alpha <= 0.35`, eliminating clear-sky 1-frame
/// pops and cabin-doorway flicker.
#[must_use]
pub fn step_hell_sky_swapped(currently_swapped: bool, eased_alpha: f32) -> bool {
    if !eased_alpha.is_finite() {
        return false;
    }
    if currently_swapped {
        eased_alpha > HELL_SKY_SWAP_OFF_ALPHA
    } else {
        eased_alpha >= HELL_SKY_SWAP_ON_ALPHA
    }
}

/// Evaluates cubic Hermite `smoothstep(u) = u * u * (3 - 2 * u)` on `u` clamped to `[0.0, 1.0]`.
/// Returns `0.0` for non-finite inputs.
#[must_use]
pub fn smoothstep_01(u: f32) -> f32 {
    if !u.is_finite() {
        return 0.0;
    }
    let x: f32 = u.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Computes `(blend_weight, enabled)` for `HellPostProcess` (`UPostProcessComponent`) from
/// `alpha`, returning `None` when `alpha` is non-finite so callers never write `NaN`/`Inf` into
/// `BlendWeight (+0x758)`.
#[must_use]
pub fn compute_post_process_blend_weight(alpha: f32) -> Option<(f32, bool)> {
    if !alpha.is_finite() {
        return None;
    }
    let clamped: f32 = alpha.clamp(0.0, 1.0);
    let enabled: bool = clamped > HELL_VISUAL_EPSILON;
    let weight: f32 = if enabled {
        HELL_POST_PROCESS_MAX_WEIGHT * clamped
    } else {
        0.0
    };
    weight.is_finite().then_some((weight, enabled))
}

/// Computes the `MID` `OpacityMult` scalar for a `PS_HellSnow` v2 unlit crimson mist ring
/// (`MI_HellFogVeil_Inner` inner `~15 m` ring base `1.0` or `MI_HellFogWall_Outer` outer `~21.5 m`
/// ring base `1.45`) scaled smoothly by cubic-eased `eased_alpha` (`0.0..=1.0`).
///
/// Snaps cleanly to exact `0.0` for non-finite inputs or `eased_alpha <= HELL_VISUAL_EPSILON` so
/// rapid cabin entry leaves zero residual crimson mist inside the ship cabin.
#[must_use]
pub fn compute_hell_curtain_opacity_mult(base_opacity_mult: f32, eased_alpha: f32) -> f32 {
    if !base_opacity_mult.is_finite() || !eased_alpha.is_finite() || base_opacity_mult <= 0.0 {
        return 0.0;
    }
    let alpha: f32 = eased_alpha.clamp(0.0, 1.0);
    if alpha <= HELL_VISUAL_EPSILON {
        0.0
    } else {
        base_opacity_mult * alpha
    }
}

/// Decides whether a `PS_HellSnow` v2 material slot (`1` or `2`) should create a new
/// `UMaterialInstanceDynamic`, reuse an existing `MID` derived from `expected_mi`, or be skipped
/// (preventing accidental material overwrites on legacy/mismatched PAKs).
#[must_use]
pub const fn classify_curtain_mid_slot_action(
    current_mat: usize,
    expected_mi: usize,
    is_mid_with_expected_parent: bool,
) -> CurtainMidSlotAction {
    if current_mat == 0 || expected_mi == 0 {
        return CurtainMidSlotAction::Skip;
    }
    if is_mid_with_expected_parent {
        CurtainMidSlotAction::ReuseExistingMid
    } else if current_mat == expected_mi {
        CurtainMidSlotAction::CreateDynamicMid
    } else {
        CurtainMidSlotAction::Skip
    }
}

/// Returns `true` when `pos` is a finite non-zero UE4 world location (rejecting `NaN`/`Inf` and
/// UE4's uninitialized `FVector::ZeroVector` so particles never spawn at world origin).
#[must_use]
pub fn is_valid_world_position(pos: [f32; 3]) -> bool {
    if !(pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite()) {
        return false;
    }
    let len_sq: f32 = pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2];
    len_sq.is_finite() && len_sq >= HELL_VALID_WORLD_POS_MIN_LEN_SQ
}

/// Returns `true` when client-side bidirectional sanity HUD synchronization is safe for the
/// given `AActor::Role (+0xF0)` (`ENetRole`): skips `ROLE_Authority (3)` so Listen Server or
/// Standalone host pawns are never killed by writing `CurrentHealth = 0.0f`.
#[must_use]
pub const fn should_sync_sanity_hud_for_role(actor_role: u8) -> bool {
    actor_role != ROLE_AUTHORITY
}

/// Returns `true` when a replicated human HUD stat (`CurrentHealth`, `CurrentHunger`, or
/// `CurrentWarmth`) still holds a real non-fake value while `CurrentSanity (+0x1020) < 0.999`
/// (e.g. exiting a warm ship cabin with stationary `100.0` HP where `OnRep_CurrentHealth` does
/// not re-fire) and must be mirrored into `RealCurrent*` then suppressed to `FakeCurrent* (0.0)`.
#[must_use]
pub fn should_suppress_sanity_hud_stat(
    current_sanity: f32,
    current_val: f32,
    fake_val: f32,
) -> bool {
    current_sanity.is_finite()
        && current_val.is_finite()
        && fake_val.is_finite()
        && current_sanity < HELL_SANITY_RECOVERED_THRESHOLD
        && (current_val - fake_val).abs() > HELL_SANITY_STAT_EPSILON
}

/// Returns `true` when a replicated human HUD stat (`CurrentHealth`, `CurrentHunger`, or
/// `CurrentWarmth`) is still stuck at vanilla's uninitialized `FakeCurrent* (0.0)` value after
/// `CurrentSanity (+0x1020)` recovered to `>= 0.999` while `RealCurrent*` holds a positive value.
#[must_use]
pub fn should_restore_sanity_clobbered_stat(
    current_sanity: f32,
    current_val: f32,
    real_val: f32,
    fake_val: f32,
) -> bool {
    current_sanity.is_finite()
        && current_val.is_finite()
        && real_val.is_finite()
        && fake_val.is_finite()
        && current_sanity >= HELL_SANITY_RECOVERED_THRESHOLD
        && (current_val - fake_val).abs() <= HELL_SANITY_STAT_EPSILON
        && (real_val - fake_val).abs() > HELL_SANITY_STAT_EPSILON
        && real_val > 0.0
}

/// Returns `true` when dark crimson atmosphere (lights, skybox, 3-ring unlit crimson mist particles,
/// post-process) should be active for the local player: applies to BOTH Explorers and Thralls
/// whenever `TS_HellManifest_C` is active and the local player is NOT inside an enclosed ship cabin.
#[must_use]
pub const fn should_apply_hell_atmosphere(spell_active: bool, in_ship_cabin: bool) -> bool {
    spell_active && !in_ship_cabin
}

/// Returns `true` when per-observer crewmate model + name scrambling should be active for the
/// local player: applies to **living Explorers ONLY** (`local_is_alive && LocalFaction::Explorer`)
/// when `TS_HellManifest_C` is active and the local player is NOT inside an enclosed ship cabin.
#[must_use]
pub const fn should_apply_hell_hallucination(
    spell_active: bool,
    local_is_alive: bool,
    faction: LocalFaction,
    in_ship_cabin: bool,
) -> bool {
    spell_active && local_is_alive && matches!(faction, LocalFaction::Explorer) && !in_ship_cabin
}

/// Returns `true` when `FWeakObjectPtr::Get` returned the exact live pointer captured in a
/// [`TrackedUObject`] with a valid positive `SerialNumber`.
#[must_use]
pub const fn is_tracked_uobject_match(
    tracked_ptr: usize,
    resolved_ptr: usize,
    object_index: i32,
    serial_number: i32,
) -> bool {
    tracked_ptr != 0 && object_index >= 0 && serial_number > 0 && resolved_ptr == tracked_ptr
}

/// Evaluates whether the DLL must scan for `BP_HellManifestVFX_C` and perform Dual-Mode Pure-PAK
/// handoff (`AActor::SetActorTickEnabled(false)` + deactivate/hide particle children) on this tick,
/// updating `scan_cooldown` in place.
///
/// Intentionally independent of `in_ship_cabin` and `visual_alpha`: even when the local player is
/// inside the ship cabin (`alpha == 0.0`), the DLL must take over `BP_HellManifestVFX_C` on frame 1
/// before Pure-PAK's `0.1s` deferral window expires so Pure-PAK never activates in the background.
#[must_use]
pub fn step_hell_vfx_handoff_scan(
    spell_active: bool,
    vfx_actor_live: bool,
    cast_changed: bool,
    scan_cooldown: &mut f32,
    delta_seconds: f32,
) -> HellVfxScanDecision {
    if !spell_active || (vfx_actor_live && !cast_changed) {
        *scan_cooldown = 0.0;
        return HellVfxScanDecision::Skip;
    }

    let dt: f32 = if delta_seconds.is_finite() && delta_seconds > 0.0 {
        delta_seconds
    } else {
        0.0
    };
    let remaining: f32 = if scan_cooldown.is_finite() {
        *scan_cooldown - dt
    } else {
        0.0
    };
    if remaining <= 0.0 {
        *scan_cooldown = HELL_VFX_RESCAN_INTERVAL_SEC;
        HellVfxScanDecision::ScanAndTakeOver
    } else {
        *scan_cooldown = remaining;
        HellVfxScanDecision::Skip
    }
}

/// Advances the smoothed crimson atmosphere blend factor (`0.0..=1.0`) by `delta_seconds`.
/// Non-finite or negative `delta_seconds` values leave `current` clamped in `[0.0, 1.0]`.
#[must_use]
pub fn step_visual_alpha(current: f32, target_active: bool, delta_seconds: f32) -> f32 {
    let clamped_cur: f32 = if current.is_finite() {
        current.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
        return clamped_cur;
    }
    let dt: f32 = delta_seconds.min(0.25);
    let next: f32 = if target_active {
        (clamped_cur + dt * HELL_VISUAL_FADE_IN_SPEED).min(1.0)
    } else {
        (clamped_cur - dt * HELL_VISUAL_FADE_OUT_SPEED).max(0.0)
    };
    if !target_active && next <= HELL_VISUAL_EPSILON {
        0.0
    } else {
        next
    }
}

/// Linearly interpolates between `a` and `b` by clamped factor `t` (`0.0..=1.0`), returning exact
/// endpoint `a` at `t <= 0.0` and exact endpoint `b` at `t >= 1.0` without IEEE-754 1-ULP drift.
#[must_use]
pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    let clamped: f32 = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if clamped <= 0.0 {
        a
    } else if clamped >= 1.0 {
        b
    } else {
        a + (b - a) * clamped
    }
}

/// Linearly interpolates two `FLinearColor` `[r, g, b, a]` values by `t`.
#[must_use]
pub fn lerp_linear_color(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        lerp_f32(a[0], b[0], t),
        lerp_f32(a[1], b[1], t),
        lerp_f32(a[2], b[2], t),
        lerp_f32(a[3], b[3], t),
    ]
}

/// Linearly interpolates two UE4 packed `FColor` (`0xAARRGGBB`, little-endian BGRA bytes) values.
#[must_use]
pub fn lerp_fcolor_bgra(a: u32, b: u32, t: f32) -> u32 {
    let a_bytes: [u8; 4] = a.to_le_bytes();
    let b_bytes: [u8; 4] = b.to_le_bytes();
    let mut out: [u8; 4] = [0u8; 4];
    for idx in 0..4 {
        let fa: f32 = f32::from(a_bytes[idx]) / 255.0;
        let fb: f32 = f32::from(b_bytes[idx]) / 255.0;
        out[idx] = unit_f32_to_u8(lerp_f32(fa, fb, t));
    }
    u32::from_le_bytes(out)
}

/// Converts a UE4 packed `FColor` (`0xAARRGGBB`) into an approximate `FLinearColor` `[r, g, b, a]`.
#[must_use]
pub fn fcolor_bgra_to_linear(color: u32) -> [f32; 4] {
    let bytes: [u8; 4] = color.to_le_bytes();
    let b: f32 = f32::from(bytes[0]) / 255.0;
    let g: f32 = f32::from(bytes[1]) / 255.0;
    let r: f32 = f32::from(bytes[2]) / 255.0;
    let a: f32 = f32::from(bytes[3]) / 255.0;
    [r * r, g * g, b * b, a]
}

/// Advances a deterministic `SplitMix64` state and returns the mixed 64-bit output.
#[must_use]
pub fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z: u64 = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Mixes client-local salt, session pointers, and `CastTime` bits into a per-cast PRNG seed.
#[must_use]
pub fn mix_cast_seed(
    client_salt: u64,
    world_ptr: usize,
    local_human: usize,
    cast_bits: u32,
) -> u64 {
    let mut state: u64 = client_salt
        ^ (world_ptr as u64).rotate_left(13)
        ^ (local_human as u64).rotate_left(29)
        ^ u64::from(cast_bits).wrapping_mul(0x517C_C1B7_2722_0A95);
    let first: u64 = splitmix64_next(&mut state);
    first ^ splitmix64_next(&mut state)
}

/// Builds a deterministic pseudo-random **derangement** of `0..count` (`perm[i] != i` for all `i`)
/// whenever `count >= 2`. Returns `vec![0]` for `count == 1` and an empty `Vec` for `count == 0`.
///
/// Uses Fisher-Yates rejection sampling (up to [`DERANGEMENT_MAX_RETRIES`] attempts) so all
/// derangement cycle structures (including 2-cycles `A <-> B`) occur with uniform probability,
/// falling back to Sattolo's single-cycle derangement algorithm for guaranteed O(n) termination.
#[must_use]
pub fn build_derangement_indices(count: usize, seed: u64) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![0];
    }

    let mut rng: u64 = seed;
    let mut perm: Vec<usize> = Vec::with_capacity(count);

    for _attempt in 0..DERANGEMENT_MAX_RETRIES {
        perm.clear();
        perm.extend(0..count);
        for idx in (1..count).rev() {
            let span: u64 = u64::try_from(idx + 1).unwrap_or(1);
            let pick: usize = usize::try_from(splitmix64_next(&mut rng) % span).unwrap_or(0);
            perm.swap(idx, pick);
        }
        let has_fixed_point: bool = perm
            .iter()
            .enumerate()
            .any(|(slot, &mapped): (usize, &usize)| slot == mapped);
        if !has_fixed_point {
            return perm;
        }
    }

    // Guaranteed single-cycle derangement (Sattolo's algorithm): `pick in 0..idx` strictly.
    perm.clear();
    perm.extend(0..count);
    for idx in (1..count).rev() {
        let span: u64 = u64::try_from(idx).unwrap_or(1);
        let pick: usize = usize::try_from(splitmix64_next(&mut rng) % span).unwrap_or(0);
        perm.swap(idx, pick);
    }
    perm
}

/// Moves every currently-applied disguise (`mesh_applied == true`) into `pending_restores`
/// (deduplicated by `human.ptr`) and resets `mesh_applied = false` for staggered `1 / frame`
/// `InitAppearance` restoration.
pub fn enqueue_unique_pending_restores(
    pending_restores: &mut Vec<DisguisedHumanEntry>,
    disguised: &mut [DisguisedHumanEntry],
) {
    for entry in disguised {
        if !entry.mesh_applied {
            continue;
        }
        entry.mesh_applied = false;
        let already_queued: bool = pending_restores
            .iter()
            .any(|queued: &DisguisedHumanEntry| queued.human.ptr == entry.human.ptr);
        if !already_queued {
            pending_restores.push(*entry);
        }
    }
}

/// Cancels any queued restores for humans that still carry the exact same disguise target in the
/// active cast's `disguised` table (e.g. player briefly stepped into a ship cabin and back out
/// before their restore ran), restoring `mesh_applied = true` to eliminate redundant `InitAppearance`
/// swaps. Stale prior-cast entries (different `disguise`) remain in `pending_restores` until the
/// new cast's disguise overwrites them directly.
pub fn cancel_redundant_pending_restores(
    pending_restores: &mut Vec<DisguisedHumanEntry>,
    disguised: &mut [DisguisedHumanEntry],
) {
    pending_restores.retain(|queued: &DisguisedHumanEntry| {
        if let Some(entry) = disguised
            .iter_mut()
            .find(|e: &&mut DisguisedHumanEntry| e.human.ptr == queued.human.ptr)
        {
            if entry.disguise == queued.disguise {
                entry.mesh_applied = true;
                return false;
            }
        }
        true
    });
}

/// Records that `human_ptr` has actually received its active disguise mesh (only AFTER weak-ref
/// validation and `InitAppearance` / `SetMeshToAvatar` succeeded), flipping `mesh_applied = true`
/// and removing any superseded entry for `human_ptr` from `pending_restores` so a stale prior-cast
/// restore can never clobber the fresh disguise.
pub fn mark_disguise_applied_and_clear_pending_restore(
    disguised: &mut [DisguisedHumanEntry],
    pending_restores: &mut Vec<DisguisedHumanEntry>,
    human_ptr: usize,
) {
    if let Some(entry) = disguised
        .iter_mut()
        .find(|e: &&mut DisguisedHumanEntry| e.human.ptr == human_ptr)
    {
        entry.mesh_applied = true;
    }
    pending_restores.retain(|queued: &DisguisedHumanEntry| queued.human.ptr != human_ptr);
}

/// Pops up to `max_per_frame` live entries from `pending_restores` that match `should_restore`
/// (e.g. skipping dead weak refs — which are dropped — and deferring humans currently enrolled in
/// a recast's `disguised` table so they keep their restore safety net until overwritten directly).
pub fn take_staggered_restores<L, E>(
    pending_restores: &mut Vec<DisguisedHumanEntry>,
    max_per_frame: usize,
    mut is_live: L,
    mut is_eligible: E,
) -> Vec<DisguisedHumanEntry>
where
    L: FnMut(DisguisedHumanEntry) -> bool,
    E: FnMut(DisguisedHumanEntry) -> bool,
{
    let mut batch: Vec<DisguisedHumanEntry> = Vec::with_capacity(max_per_frame);
    let mut idx: usize = 0;
    while batch.len() < max_per_frame && idx < pending_restores.len() {
        let candidate: DisguisedHumanEntry = pending_restores[idx];
        if !is_live(candidate) {
            pending_restores.remove(idx);
            continue;
        }
        if is_eligible(candidate) {
            pending_restores.remove(idx);
            batch.push(candidate);
        } else {
            idx += 1;
        }
    }
    batch
}

/// Marks and returns up to `max_per_frame` live unapplied entries (`!mesh_applied`) from
/// `disguised` for staggered `InitAppearance` application, removing each selected human from
/// `pending_restores` atomically once its fresh disguise takes over.
pub fn take_staggered_applies<F>(
    disguised: &mut [DisguisedHumanEntry],
    pending_restores: &mut Vec<DisguisedHumanEntry>,
    max_per_frame: usize,
    mut is_live: F,
) -> Vec<DisguisedHumanEntry>
where
    F: FnMut(DisguisedHumanEntry) -> bool,
{
    let mut batch: Vec<DisguisedHumanEntry> = Vec::with_capacity(max_per_frame);
    for entry in disguised {
        if batch.len() >= max_per_frame {
            break;
        }
        if !entry.mesh_applied && is_live(*entry) {
            entry.mesh_applied = true;
            let human_ptr: usize = entry.human.ptr;
            pending_restores.retain(|queued: &DisguisedHumanEntry| queued.human.ptr != human_ptr);
            batch.push(*entry);
        }
    }
    batch
}

/// Selects a fallback role index in `0..role_count` guaranteed to differ from `current_role_idx`
/// whenever `role_count >= 2` (used for solo/1v1/console-dummy hallucination testing).
#[must_use]
pub fn pick_fallback_role_index(
    role_count: usize,
    current_role_idx: Option<usize>,
    seed: u64,
) -> Option<usize> {
    if role_count == 0 {
        return None;
    }
    if role_count == 1 {
        return Some(0);
    }
    let mut rng: u64 = seed;
    let raw: u64 = splitmix64_next(&mut rng);
    match current_role_idx {
        Some(cur) if cur < role_count => {
            let span: u64 = u64::try_from(role_count - 1).unwrap_or(1);
            let offset: usize = usize::try_from(raw % span).unwrap_or(0);
            Some(if offset >= cur { offset + 1 } else { offset })
        }
        _ => {
            let span: u64 = u64::try_from(role_count).unwrap_or(1);
            Some(usize::try_from(raw % span).unwrap_or(0))
        }
    }
}

// ---------------------------------------------------------------------------
// Detour binding preparation & registration
// ---------------------------------------------------------------------------

/// Registers the original-call trampoline for `ADH_HumanCharacter::InitAppearance + 0x9`.
#[cfg(windows)]
fn set_orig_init_appearance(addr: usize) {
    ORIG_INIT_APPEARANCE_ENTRY.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline for `ADH_HumanCharacter::GetCurrentName`.
#[cfg(windows)]
fn set_orig_get_current_name(addr: usize) {
    ORIG_GET_CURRENT_NAME.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline for `ADH_GameStateBase::UpdateTimeOfDayEffects`.
#[cfg(windows)]
fn set_orig_update_tod_effects(addr: usize) {
    ORIG_UPDATE_TOD_EFFECTS.store(addr, Ordering::Release);
}

/// Verifies every Hell Manifest helper signature, shared engine dependency, and all 3 detour
/// prologues before returning `[InitAppearance, GetCurrentName, UpdateTOD]`.
#[cfg(windows)]
#[must_use]
pub(crate) fn prepare_hell_manifest_detour_bindings(
    module_base: usize,
    image_size: usize,
) -> Option<[DetourBinding; 3]> {
    let globals_in_image: bool = RVA_GUOBJECT_ARRAY_OBJECTS
        .checked_add(std::mem::size_of::<usize>())
        .is_some_and(|end: usize| end <= image_size)
        && RVA_GUOBJECT_ARRAY_NUM_ELEMENTS
            .checked_add(std::mem::size_of::<i32>())
            .is_some_and(|end: usize| end <= image_size)
        && RVA_NAME_POOL_INITIALIZED
            .checked_add(1)
            .is_some_and(|end: usize| end <= image_size)
        && RVA_GNAME_POOL
            .checked_add(OFFSET_FNAME_POOL_BLOCKS + std::mem::size_of::<usize>())
            .is_some_and(|end: usize| end <= image_size);
    if !globals_in_image {
        log_line("hell_manifest: core globals out of image bounds; skipping hooks");
        return None;
    }

    let root_transform_probes_ok: bool = CORE_UE4_HELPER_SIGNATURES
        .iter()
        .filter(|spec: &&HelperSignatureSpec| {
            spec.rva == RVA_ACTOR_EXEC_GET_LOCATION_ROOT_PROBE
                || spec.rva == RVA_SCENE_COMPONENT_GET_COMPONENT_TO_WORLD
        })
        .all(|spec: &HelperSignatureSpec| {
            verify_image_signature(module_base, image_size, spec.rva, spec.expected)
        });

    let shared_ok: bool = root_transform_probes_ok
        && verify_image_signature(
            module_base,
            image_size,
            RVA_HUMAN_CHARACTER_IS_THRALL,
            SIG_HUMAN_CHARACTER_IS_THRALL,
        )
        && verify_image_signature(
            module_base,
            image_size,
            RVA_HUMAN_CHARACTER_STATIC_CLASS,
            SIG_HUMAN_CHARACTER_STATIC_CLASS,
        )
        && RVA_WEAK_OBJECT_PTR_GET < image_size
        && RVA_FMEMORY_FREE < image_size
        && RVA_STATIC_LOAD_OBJECT < image_size
        && RVA_UCLASS_STATIC_CLASS < image_size
        && RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS < image_size
        && RVA_CHARACTER_IS_ALIVE < image_size
        && RVA_FNAME_GET_PLAIN_NAME_STRING < image_size
        && RVA_FNAME_POOL_BLOCK_STRIDE_PROBE < image_size
        && RVA_FNAME_ENTRY_HEADER_PROBE < image_size;
    if !shared_ok {
        log_line("hell_manifest: shared UE4 helper verification failed; skipping hooks");
        return None;
    }

    for spec in HELL_MANIFEST_HELPER_SIGNATURES {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected) {
            log_line(&format!(
                "hell_manifest helper signature mismatch for '{}' (0x{:X}); skipping hooks",
                spec.name, spec.rva
            ));
            return None;
        }
    }

    for spec in HELL_MANIFEST_DETOUR_SPECS {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected_prologue) {
            log_line(&format!(
                "hell_manifest detour prologue mismatch for '{}' (0x{:X}); skipping hooks",
                spec.name, spec.rva
            ));
            return None;
        }
    }

    HELL_MODULE_BASE.store(module_base, Ordering::Release);
    Some([
        DetourBinding {
            spec: &DETOUR_HUMAN_INIT_APPEARANCE,
            handler_addr: detour_human_init_appearance as *const () as usize,
            register_orig: set_orig_init_appearance,
        },
        DetourBinding {
            spec: &DETOUR_HUMAN_GET_CURRENT_NAME,
            handler_addr: detour_human_get_current_name as *const () as usize,
            register_orig: set_orig_get_current_name,
        },
        DetourBinding {
            spec: &DETOUR_GS_UPDATE_TOD_EFFECTS,
            handler_addr: detour_update_tod_effects as *const () as usize,
            register_orig: set_orig_update_tod_effects,
        },
    ])
}

// ---------------------------------------------------------------------------
// Game-thread detour entrypoints
// ---------------------------------------------------------------------------

/// Game-thread detour at `ADH_HumanCharacter::InitAppearance + 0x9` (`0xDD4E49`).
///
/// Reaches this entry only when `player_state != nullptr` (after the vanilla null-guard at
/// `0xDD4E40`). Intercepts all 9 client appearance rebuild paths so incoming cosmetic or
/// Doppelganger replication never overwrites an active Hell Manifest hallucination disguise.
#[cfg(windows)]
extern "system" fn detour_human_init_appearance(
    this_human: usize,
    player_state: usize,
    b_reinit_pose: u8,
) {
    let orig_addr: usize = ORIG_INIT_APPEARANCE_ENTRY.load(Ordering::Acquire);
    if orig_addr == 0 || player_state == 0 {
        return;
    }
    let module_base: usize = HELL_MODULE_BASE.load(Ordering::Acquire);
    let handled: bool = is_plausible_aligned_ptr(module_base)
        && std::panic::catch_unwind(|| {
            hallucination::intercept_init_appearance(
                module_base,
                orig_addr,
                this_human,
                player_state,
                b_reinit_pose,
            )
        })
        .unwrap_or(false);
    if !handled {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `InitAppearance + 0x9`
        // with non-null `player_state`.
        let orig_fn: extern "system" fn(usize, usize, u8) =
            unsafe { std::mem::transmute(orig_addr) };
        orig_fn(this_human, player_state, b_reinit_pose);
    }
}

/// Game-thread detour around `ADH_HumanCharacter::GetCurrentName(FString& OutName)` (`0xDD0720`).
///
/// Serves the disguised crewmate's player name (or fallback localized role title) to
/// `UDH_NamePlateWidget::OnPawnHit` and `UDH_SpiedActorInfoWidget::OnSpiedTargetChanged` while
/// Explorer hallucination is active off-cabin.
#[cfg(windows)]
extern "system" fn detour_human_get_current_name(this_human: usize, out_fstring: usize) -> usize {
    let orig_addr: usize = ORIG_GET_CURRENT_NAME.load(Ordering::Acquire);
    let module_base: usize = HELL_MODULE_BASE.load(Ordering::Acquire);
    if is_plausible_aligned_ptr(module_base) && is_plausible_aligned_ptr(out_fstring) {
        let spoofed: bool = std::panic::catch_unwind(|| {
            hallucination::try_spoof_current_name(module_base, this_human, out_fstring)
        })
        .unwrap_or(false);
        if spoofed {
            return out_fstring;
        }
    }
    if orig_addr == 0 {
        return out_fstring;
    }
    // SAFETY: `orig_addr` is our verified `RX` trampoline executing `GetCurrentName`.
    let orig_fn: extern "system" fn(usize, usize) -> usize =
        unsafe { std::mem::transmute(orig_addr) };
    orig_fn(this_human, out_fstring)
}

/// Game-thread detour around `ADH_GameStateBase::UpdateTimeOfDayEffects` (`0xE26180`).
///
/// Restores vanilla `FInterpTo` light baselines (`DirectionalLight::Intensity`,
/// `SkyLight::Intensity`) right before invoking the original function so UE4's frame-to-frame
/// interpolation tracks Day/Night accurately without drift, then applies cohesive Blood-Eclipse
/// lighting (`DirectionalLight`, `SkyLight`, `HeightFog` inscattering colors with `FogDensity`
/// untouched, `MPC_TOD.LightColor`), `HellSkyDome` crossfade, `PS_HellSnow` v2 `MID` `OpacityMult`
/// crimson mist fading, and `HellPostProcess` (`1.00 * eased_alpha`) weight in the post-hook.
#[cfg(windows)]
extern "system" fn detour_update_tod_effects(this_gs: usize, delta_seconds: f32, b_interp: u8) {
    let module_base: usize = HELL_MODULE_BASE.load(Ordering::Acquire);
    let gs_live: bool =
        is_plausible_aligned_ptr(module_base) && is_uobject_alive(module_base, this_gs);
    if gs_live {
        let _pre_guarded: Result<(), Box<dyn std::any::Any + Send>> =
            std::panic::catch_unwind(|| {
                atmosphere::on_update_tod_pre(module_base);
            });
    }

    let orig_addr: usize = ORIG_UPDATE_TOD_EFFECTS.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `UpdateTimeOfDayEffects`.
        let orig_fn: extern "system" fn(usize, f32, u8) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(this_gs, delta_seconds, b_interp);
    }

    if !gs_live {
        return;
    }
    let _guarded: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        atmosphere::on_update_tod_post(module_base, this_gs, delta_seconds);
    });
}

// ---------------------------------------------------------------------------
// Shared internal UE4 runtime helpers used by `atmosphere` and `hallucination`
// ---------------------------------------------------------------------------

/// Returns the shared [`HellManifestState`] mutex.
#[cfg(windows)]
pub(crate) fn state_mutex() -> &'static Mutex<HellManifestState> {
    HELL_STATE.get_or_init(|| Mutex::new(HellManifestState::default()))
}

/// Returns the shared `UpdateTimeOfDayEffects` re-entrancy guard flag.
#[cfg(windows)]
pub(crate) fn update_tod_reentrancy_flag() -> &'static AtomicBool {
    &IN_UPDATE_TOD_HOOK
}

/// Resets all cached Hell Manifest runtime state (including `sky_overlay`, `sky_dome`, and
/// `LazyTrackedAsset` weak refs) cleanly during `UDH_GameInstance::Shutdown`, advancing
/// `reset_epoch` monotonically so any unlocked in-flight snapshot is discarded on commit.
#[cfg(windows)]
pub(crate) fn reset_state_on_shutdown() {
    if let Some(mutex) = HELL_STATE.get() {
        if let Ok(mut guard) = mutex.lock() {
            guard.reset_for_shutdown();
        }
    }
}

/// Returns the cached `InitAppearance + 0x9` original trampoline address.
#[cfg(windows)]
pub(crate) fn orig_init_appearance_addr() -> usize {
    ORIG_INIT_APPEARANCE_ENTRY.load(Ordering::Acquire)
}

/// Returns a per-process 64-bit random salt so each participant sees a different disguise map.
#[cfg(windows)]
pub(crate) fn client_random_salt() -> u64 {
    *CLIENT_RANDOM_SALT.get_or_init(|| {
        use windows::Win32::System::SystemInformation::GetTickCount64;
        use windows::Win32::System::Threading::GetCurrentProcessId;

        let local_var: u8 = 0;
        let stack_addr: usize = (&raw const local_var) as usize;
        // SAFETY: `GetTickCount64` and `GetCurrentProcessId` are infallible Win32 queries.
        let ticks: u64 = unsafe { GetTickCount64() };
        // SAFETY: `GetCurrentProcessId` takes no pointers and always returns the process ID.
        let pid: u64 = u64::from(unsafe { GetCurrentProcessId() });
        let mut seed: u64 =
            ticks ^ pid.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (stack_addr as u64).rotate_left(17);
        splitmix64_next(&mut seed)
    })
}

/// Resolves `UWorld*` from a live `AActor*` via `OuterPrivate (ULevel) -> OwningWorld (+0xB8)`.
#[cfg(windows)]
pub(crate) fn resolve_actor_world(module_base: usize, actor: usize) -> usize {
    if !is_uobject_alive(module_base, actor) {
        return 0;
    }
    // SAFETY: `actor` is a live `AActor*`; `+0x20` is verified `UObject::OuterPrivate` (`ULevel*`).
    let level: usize = unsafe { *((actor + OFFSET_UOBJECT_OUTER_PRIVATE) as *const usize) };
    if !is_uobject_alive(module_base, level) {
        return 0;
    }
    // SAFETY: `level` is a live `ULevel*`; `+0xB8` is verified `ULevel::OwningWorld`.
    let world: usize = unsafe { *((level + OFFSET_ULEVEL_OWNING_WORLD) as *const usize) };
    if is_uobject_alive(module_base, world) {
        world
    } else {
        0
    }
}

/// Queries the local player's live `ADH_HumanCharacter*` via `UDH_GameplayStatics::GetDHPlayerCharacter(gs, 0)`.
#[cfg(windows)]
pub(crate) fn query_local_human_character(module_base: usize, world_context: usize) -> usize {
    let addr: usize = module_base + RVA_GET_DH_PLAYER_CHARACTER;
    // SAFETY: `addr` is signature-verified `UDH_GameplayStatics::GetDHPlayerCharacter(UObject*, int32)` (`0xF06A90`).
    let func: extern "system" fn(usize, i32) -> usize = unsafe { std::mem::transmute(addr) };
    let human: usize = func(world_context, 0);
    if is_uobject_alive(module_base, human) {
        human
    } else {
        0
    }
}

/// Reads signature-verified `ADH_HumanCharacter::bInMainShipVolume (+0xE44)`.
/// True ONLY inside enclosed ship cabins (open deck returns `false`).
#[cfg(windows)]
pub(crate) fn is_human_in_ship_cabin(human: usize) -> bool {
    if !is_plausible_aligned_ptr(human) {
        return false;
    }
    // SAFETY: `human` is a live verified `ADH_HumanCharacter*`; `+0xE44` is signature-locked
    // in `OnPhysicsVolumeChanged` (`0xDDBA95` clear, `0xDDBC61` set).
    unsafe { *((human + OFFSET_HUMAN_IN_MAIN_SHIP_VOLUME) as *const u8) != 0 }
}

/// Captures a live `UObject*` into a GC- and ABA-safe [`TrackedUObject`] by calling UE4's
/// `FWeakObjectPtr::operator=(const UObject*)` (`0x13DD8B0`), allocating a unique `SerialNumber`.
#[cfg(windows)]
pub(crate) fn track_live_uobject(module_base: usize, obj: usize) -> TrackedUObject {
    if !is_uobject_alive(module_base, obj) {
        return TrackedUObject::EMPTY;
    }
    let mut weak: UeFWeakObjectPtr = UeFWeakObjectPtr {
        object_index: -1,
        object_serial_number: 0,
    };
    let assign_addr: usize = module_base + RVA_WEAK_OBJECT_PTR_ASSIGN;
    // SAFETY: `assign_addr` is signature-verified `FWeakObjectPtr::operator=(const UObject*)`
    // (`0x13DD8B0`), and `obj` was just confirmed live in `GUObjectArray` on the game thread.
    let assign_fn: extern "system" fn(*mut UeFWeakObjectPtr, usize) =
        unsafe { std::mem::transmute(assign_addr) };
    assign_fn(&raw mut weak, obj);
    if weak.object_index >= 0 && weak.object_serial_number > 0 {
        TrackedUObject { ptr: obj, weak }
    } else {
        TrackedUObject::EMPTY
    }
}

/// Validates a cached [`TrackedUObject`] strictly through `FWeakObjectPtr::Get` (`0x13E6CF0`)
/// without dereferencing `tracked.ptr`, rejecting GC-freed, `PendingKill`, `Unreachable`, or
/// ABA-recycled pointers.
#[cfg(windows)]
pub(crate) fn resolve_tracked_uobject(
    module_base: usize,
    tracked: TrackedUObject,
) -> Option<usize> {
    if !tracked.is_set() {
        return None;
    }
    let weak_get_addr: usize = module_base + RVA_WEAK_OBJECT_PTR_GET;
    // SAFETY: `weak_get_addr` is verified `FWeakObjectPtr::Get()` (`0x13E6CF0`), which only reads
    // `GUObjectArray` and never dereferences `tracked.ptr`.
    let weak_get_fn: extern "system" fn(*const UeFWeakObjectPtr) -> usize =
        unsafe { std::mem::transmute(weak_get_addr) };
    let resolved: usize = weak_get_fn(&raw const tracked.weak);
    if is_tracked_uobject_match(
        tracked.ptr,
        resolved,
        tracked.weak.object_index,
        tracked.weak.object_serial_number,
    ) && is_plausible_aligned_ptr(resolved)
    {
        Some(resolved)
    } else {
        None
    }
}

/// Calls signature-verified `ADH_Character::IsAlive()` (`0xDD6B30`).
#[cfg(windows)]
pub(crate) fn is_human_alive_flag(module_base: usize, human: usize) -> bool {
    if !is_plausible_aligned_ptr(human) {
        return false;
    }
    let addr: usize = module_base + RVA_CHARACTER_IS_ALIVE;
    // SAFETY: `addr` is verified `ADH_Character::IsAlive()` (`0xDD6B30`).
    let func: extern "system" fn(usize) -> u8 = unsafe { std::mem::transmute(addr) };
    func(human) != 0
}

/// Calls signature-verified `ADH_HumanCharacter::IsThrall()` (`0xDD7560`).
#[cfg(windows)]
pub(crate) fn is_human_thrall_flag(module_base: usize, human: usize) -> bool {
    if !is_plausible_aligned_ptr(human) {
        return false;
    }
    let addr: usize = module_base + RVA_HUMAN_CHARACTER_IS_THRALL;
    // SAFETY: `addr` is signature-verified `ADH_HumanCharacter::IsThrall()` (`0xDD7560`).
    let func: extern "system" fn(usize) -> u8 = unsafe { std::mem::transmute(addr) };
    func(human) != 0
}

/// Calls signature-verified `AGameStateBase::GetServerWorldTimeSeconds()` (`0x2906C70`),
/// returning `UWorld::TimeSeconds (+0x598) + ServerWorldTimeSecondsDelta (+0x250)` matching the
/// server clock stored in `FSpellInstance::CastTime`.
#[cfg(windows)]
pub(crate) fn query_server_world_time_seconds(module_base: usize, gs: usize) -> f32 {
    if !is_plausible_aligned_ptr(gs) {
        return 0.0;
    }
    let addr: usize = module_base + RVA_GS_GET_SERVER_WORLD_TIME_SECONDS;
    // SAFETY: `addr` is signature-verified `AGameStateBase::GetServerWorldTimeSeconds` (`0x2906C70`),
    // and `gs` was validated live in `GUObjectArray` on the game thread.
    let func: extern "system" fn(usize) -> f32 = unsafe { std::mem::transmute(addr) };
    func(gs)
}

/// Collects all `"TS_HellManifest_C"` entries present in `ADH_GameStateBase::ActiveSpells (+0x338)`.
///
/// Scans the full array (up to [`MAX_ACTIVE_SPELLS_SCAN`]) without stopping on the first match so
/// [`select_live_hell_spell`] can discard expired/VFX-ended zombie entries and select a newer cast.
#[cfg(windows)]
pub(crate) fn collect_active_hell_spells(module_base: usize, gs: usize) -> Vec<ActiveHellSpell> {
    let mut found: Vec<ActiveHellSpell> = Vec::new();
    // SAFETY: `gs` is a live `ADH_GameStateBase*`; `+0x338` is verified `ActiveSpells` (`TArray<FSpellInstance>`).
    let spells: UeTArrayUsize =
        unsafe { *((gs + OFFSET_GS_ACTIVE_SPELLS) as *const UeTArrayUsize) };
    if spells.num <= 0 || spells.max < spells.num || !is_plausible_aligned_ptr(spells.data) {
        return found;
    }
    let count: usize = usize::try_from(spells.num)
        .unwrap_or(0)
        .min(MAX_ACTIVE_SPELLS_SCAN);
    for idx in 0..count {
        let Some(entry_addr): Option<usize> = spells
            .data
            .checked_add(idx.saturating_mul(FSPELL_INSTANCE_STRIDE))
        else {
            break;
        };
        // SAFETY: `idx < spells.num` inside live `ActiveSpells` buffer; `+0x00` is `UClass* SpellClass`.
        let spell_class: usize = unsafe { *(entry_addr as *const usize) };
        if !is_uobject_alive(module_base, spell_class) {
            continue;
        }
        if uobject_name_equals_ascii(module_base, spell_class, HELL_MANIFEST_SPELL_CLASS_NAME) {
            // SAFETY: Same live 16-byte `FSpellInstance`; `+0x08` is `CastTier`, `+0x0C` is `CastTime`.
            let cast_tier: u8 =
                unsafe { *((entry_addr + OFFSET_FSPELL_INSTANCE_CAST_TIER) as *const u8) };
            // SAFETY: Same live `FSpellInstance` entry.
            let cast_time: f32 =
                unsafe { *((entry_addr + OFFSET_FSPELL_INSTANCE_CAST_TIME) as *const f32) };
            found.push(ActiveHellSpell {
                cast_tier,
                cast_time,
            });
        }
    }
    found
}

/// Constructs an 8-byte UE4 `FName` from a NUL-terminated ASCII byte slice via `0x11D0730`.
#[cfg(windows)]
pub(crate) fn make_fname_from_ansi(module_base: usize, ascii_nul: &[u8]) -> u64 {
    let mut fname: u64 = 0;
    let ctor_addr: usize = module_base + RVA_FNAME_FROM_ANSI;
    // SAFETY: `ctor_addr` is signature-verified `FName::FName(const ANSICHAR*, EFindName)` (`0x11D0730`),
    // and `ascii_nul` is a static NUL-terminated ASCII string.
    let ctor_fn: extern "system" fn(*mut u64, *const u8, u32) -> *mut u64 =
        unsafe { std::mem::transmute(ctor_addr) };
    let _ret: *mut u64 = ctor_fn(&raw mut fname, ascii_nul.as_ptr(), UE_FNAME_ADD);
    fname
}

/// Frees a `TArray` heap allocation returned by UE4 helpers (`GetAllActorsOfClass`, `K2_GetComponentsByClass`).
#[cfg(windows)]
pub(crate) fn free_ue_tarray(module_base: usize, data_ptr: usize) {
    if !is_plausible_aligned_ptr(data_ptr) {
        return;
    }
    let free_addr: usize = module_base + RVA_FMEMORY_FREE;
    // SAFETY: `free_addr` is verified `FMemory::Free(void*)` (`0x10D50F0`), and `data_ptr` was
    // allocated by UE4's `GMalloc`.
    let free_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(free_addr) };
    free_fn(data_ptr);
}

/// Returns `true` when `obj`'s own `FName` plain string matches `expected` (ASCII) via `GNamePool`.
#[cfg(windows)]
pub(crate) fn uobject_name_equals_ascii(module_base: usize, obj: usize, expected: &[u8]) -> bool {
    if !is_plausible_aligned_ptr(obj) || expected.is_empty() || expected.len() > 64 {
        return false;
    }
    // SAFETY: `RVA_NAME_POOL_INITIALIZED` (`0x4B1AB5C`) is bounds-checked inside the client image.
    let initialized: u8 = unsafe { *((module_base + RVA_NAME_POOL_INITIALIZED) as *const u8) };
    if initialized == 0 {
        return false;
    }
    // SAFETY: `obj` is a live `UObject*`; `+0x18` is verified `NamePrivate.ComparisonIndex`.
    let comp_index: u32 = unsafe { *((obj + OFFSET_UOBJECT_NAME_COMPARISON_INDEX) as *const u32) };
    let block_idx: usize = usize::try_from(comp_index >> 16).unwrap_or(FNAME_POOL_MAX_BLOCKS);
    let offset_in_block_units: usize = usize::try_from(comp_index & 0xFFFF).unwrap_or(0);
    if block_idx >= FNAME_POOL_MAX_BLOCKS {
        return false;
    }
    let blocks_base: usize = module_base + RVA_GNAME_POOL + OFFSET_FNAME_POOL_BLOCKS;
    let Some(block_slot_addr): Option<usize> =
        blocks_base.checked_add(block_idx.saturating_mul(std::mem::size_of::<usize>()))
    else {
        return false;
    };
    // SAFETY: `block_idx < FNAME_POOL_MAX_BLOCKS` inside initialized `GNamePool`.
    let block_ptr: usize = unsafe { *(block_slot_addr as *const usize) };
    if !is_plausible_aligned_ptr(block_ptr) {
        return false;
    }
    let entry_byte_off: usize = offset_in_block_units.saturating_mul(FNAME_ENTRY_STRIDE);
    let Some(header_end): Option<usize> = entry_byte_off.checked_add(FNAME_ENTRY_HEADER_BYTES)
    else {
        return false;
    };
    if header_end > FNAME_POOL_BLOCK_BYTES {
        return false;
    }
    let Some(entry_addr): Option<usize> = block_ptr.checked_add(entry_byte_off) else {
        return false;
    };
    // SAFETY: `entry_addr..entry_addr + 2` is bounds-checked inside the live `FNamePool` block.
    let header: u16 = unsafe { *(entry_addr as *const u16) };
    let (is_wide, char_len): (bool, usize) = decode_fname_entry_header(header);
    if char_len != expected.len() {
        return false;
    }
    let Some(payload_addr): Option<usize> = entry_addr.checked_add(FNAME_ENTRY_HEADER_BYTES) else {
        return false;
    };
    if is_wide {
        let payload_bytes: usize = char_len.saturating_mul(std::mem::size_of::<u16>());
        if header_end
            .checked_add(payload_bytes)
            .is_none_or(|end: usize| end > FNAME_POOL_BLOCK_BYTES)
        {
            return false;
        }
        let mut wide_buf: [u16; 64] = [0u16; 64];
        // SAFETY: `payload_addr..payload_addr + payload_bytes` lies inside the live `FNamePool` block.
        unsafe {
            std::ptr::copy_nonoverlapping(
                payload_addr as *const u8,
                wide_buf.as_mut_ptr().cast::<u8>(),
                payload_bytes,
            );
        }
        wide_buf[..char_len]
            .iter()
            .zip(expected.iter())
            .all(|(u, b): (&u16, &u8)| *u == u16::from(*b))
    } else {
        if header_end
            .checked_add(char_len)
            .is_none_or(|end: usize| end > FNAME_POOL_BLOCK_BYTES)
        {
            return false;
        }
        // SAFETY: `payload_addr..payload_addr + char_len` lies inside the live `FNamePool` block.
        let bytes: &[u8] =
            unsafe { std::slice::from_raw_parts(payload_addr as *const u8, char_len) };
        bytes == expected
    }
}
