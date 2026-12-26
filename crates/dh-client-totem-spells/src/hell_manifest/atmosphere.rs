//! Game-thread Hell Manifest cohesive Blood-Eclipse lighting (`DirectionalLight`, `SkyLight`,
//! `HeightFog` inscattering colors with `FogDensity` untouched, `MPC_TOD.LightColor`),
//! unobstructed `BP_SkyDome_C` material swap, `BP_HellManifestVFX_C` Dual-Mode handoff
//! (camera-tracked `HellSnowParticles` 3-ring unlit crimson mist layers — inner `~15 m` and
//! outer `~21.5 m` rings progressively reducing distant visibility — with smooth `MID`
//! `OpacityMult` fading + unbound `HellPostProcess` `1.00 * eased_alpha` cabin gating), and
//! vanilla sanity-recovery HUD stat restoration.

use crate::consts::hell_manifest::{
    HELL_CURTAIN_VEIL_BASE_OPACITY_MULT, HELL_CURTAIN_VEIL_MATERIAL_SLOT,
    HELL_CURTAIN_WALL_BASE_OPACITY_MULT, HELL_CURTAIN_WALL_MATERIAL_SLOT,
    HELL_FOG_VEIL_MATERIAL_PATH, HELL_FOG_WALL_MATERIAL_PATH, HELL_MANIFEST_VFX_CLASS_PATH,
    HELL_SANITY_RECOVERED_THRESHOLD, HELL_SKY_FALLBACK_AURORA_RGBA, HELL_SKY_FALLBACK_STARS_RGBA,
    HELL_SKY_MATERIAL_PATH, HELL_SUN_PARTICLE_RIM_MATERIAL_SLOT, HELL_VISUAL_EPSILON,
    MAX_SCANNED_VFX_ACTORS, MAX_SCANNED_VFX_COMPONENTS, OFFSET_ACTOR_ROLE,
    OFFSET_HUMAN_CURRENT_HEALTH, OFFSET_HUMAN_CURRENT_HUNGER, OFFSET_HUMAN_CURRENT_SANITY,
    OFFSET_HUMAN_CURRENT_WARMTH, OFFSET_HUMAN_FAKE_CURRENT_HEALTH,
    OFFSET_HUMAN_FAKE_CURRENT_HUNGER, OFFSET_HUMAN_FAKE_CURRENT_WARMTH,
    OFFSET_HUMAN_REAL_CURRENT_HEALTH, OFFSET_HUMAN_REAL_CURRENT_HUNGER,
    OFFSET_HUMAN_REAL_CURRENT_WARMTH, OFFSET_MATERIAL_INSTANCE_PARENT,
    OFFSET_POST_PROCESS_BLEND_WEIGHT, OFFSET_POST_PROCESS_FLAGS, OFFSET_SIMPLE_ACTOR_COMPONENT,
    OFFSET_SKY_DOME_MID, OFFSET_SKY_DOME_SKY_MATERIAL, OFFSET_UOBJECT_CLASS_PRIVATE,
    PARAM_CURTAIN_OPACITY_MULT, PARAM_SKY_LARGE_STARS_TINT, PARAM_SKY_NORTHERN_LIGHTS_TINT,
    PARAM_SKY_SMALL_STARS_TINT, POST_PROCESS_FLAG_ENABLED, RVA_ACTOR_GET_COMPONENTS_BY_CLASS,
    RVA_ACTOR_SET_TICK_ENABLED, RVA_GET_LOCAL_VIEW_POSITION, RVA_HUMAN_SET_CURRENT_HEALTH,
    RVA_HUMAN_SET_CURRENT_HUNGER, RVA_HUMAN_SET_CURRENT_WARMTH, RVA_MESH_COMP_SET_MATERIAL,
    RVA_MID_CLEAR_PARAM_VALUES, RVA_MID_SET_SCALAR_PARAM, RVA_MID_SET_VECTOR_PARAM,
    RVA_MID_STATIC_CLASS, RVA_PRIMITIVE_COMP_CREATE_MID, RVA_PSC_ACTIVATE, RVA_PSC_DEACTIVATE,
    RVA_PSC_GET_MATERIAL, RVA_PSC_KILL_PARTICLES_FORCED, RVA_SCENE_COMP_SET_VISIBILITY,
    RVA_SCENE_COMP_SET_WORLD_LOCATION, RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
    RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS, RVA_UPOST_PROCESS_COMP_STATIC_CLASS,
    SCENE_COMP_VISIBILITY_PROPAGATE, SKY_DOME_CLASS_PATH, UE_FNAME_NONE,
};
use crate::consts::preload::RVA_UCLASS_STATIC_CLASS;
use crate::consts::ue4::{
    OFFSET_ACTOR_ROOT_COMPONENT, OFFSET_PSC_TEMPLATE, OFFSET_SCENE_COMPONENT_TRANSLATION,
    RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS,
};
use crate::grimoire::ue4_ui::{is_plausible_aligned_ptr, query_static_class};
use crate::hell_manifest::hallucination::sync_hallucination_state;
use crate::hell_manifest::lighting::{
    apply_or_restore_blood_eclipse_lighting, restore_intensities_before_tod,
};
use crate::hell_manifest::sky_dome::{
    classify_vfx_particle_component, clear_sky_overlay_for_vfx_reset, discover_vfx_sky_overlay,
    hide_and_clear_sky_overlay, read_mid_parent_if_mid, resolve_hell_sun_ember_material,
    should_use_legacy_sky_dome_swap, update_hell_sky_overlay,
};
use crate::hell_manifest::{
    classify_curtain_mid_slot_action, collect_active_hell_spells,
    compute_hell_curtain_opacity_mult, compute_post_process_blend_weight, free_ue_tarray,
    is_human_alive_flag, is_human_in_ship_cabin, is_human_thrall_flag, is_valid_world_position,
    make_fname_from_ansi, query_local_human_character, query_server_world_time_seconds,
    resolve_actor_world, resolve_tracked_uobject, select_live_hell_spell,
    should_apply_hell_atmosphere, should_restore_sanity_clobbered_stat,
    should_suppress_sanity_hud_stat, should_sync_sanity_hud_for_role, smoothstep_01, state_mutex,
    step_hell_particles_action, step_hell_sky_swapped, step_hell_vfx_handoff_scan,
    step_visual_alpha, track_live_uobject, update_tod_reentrancy_flag,
};
use crate::preload::{
    cached_hell_fog_veil_material, cached_hell_fog_wall_material, cached_hell_sky_material,
    cached_hell_vfx_class, cached_sky_dome_class, static_load_object,
};
use crate::spells::is_uobject_alive;
use crate::structs::hell_manifest::{
    ActiveHellSpell, AtomicReentrancyGuard, CachedHellAssets, CachedSkyDome, CurtainMidSlotAction,
    HallucinationSyncContext, HellAtmosphereState, HellLightingState, HellParticlesAction,
    HellParticlesPhase, HellVfxParticleRole, HellVfxScanDecision, LazyTrackedAsset, TrackedUObject,
};
use crate::structs::ue4::UeTArrayUsize;

/// Pre-hook executed immediately BEFORE `ADH_GameStateBase::UpdateTimeOfDayEffects` (`0xE26180`).
///
/// Restores saved vanilla `DirectionalLight::Intensity` and `SkyLight::Intensity` floats into
/// each live component before UE4's `FMath::FInterpTo` reads them, preventing intensity drift
/// across Day/Night transitions and ensuring exact vanilla convergence on cabin entry or expiry.
///
/// Never holds `state_mutex()` across any UE4 call: snapshots `lighting` together with
/// `reset_epoch`, drops the lock before invoking `FWeakObjectPtr::Get`, and commits back only
/// when `reset_epoch` is unchanged.
pub(crate) fn on_update_tod_pre(module_base: usize) {
    let Some(_tod_guard): Option<AtomicReentrancyGuard<'_>> =
        AtomicReentrancyGuard::try_acquire(update_tod_reentrancy_flag())
    else {
        return;
    };

    let (epoch, mut lighting): (u64, HellLightingState) = {
        let Ok(mut guard) = state_mutex().lock() else {
            return;
        };
        if !guard.atmosphere.lighting.dir_intensity.active
            && !guard.atmosphere.lighting.sky_intensity.active
        {
            return;
        }
        guard.take_lighting()
    };

    restore_intensities_before_tod(module_base, &mut lighting);

    if let Ok(mut guard) = state_mutex().lock() {
        let _committed: bool = guard.commit_lighting(epoch, lighting);
    }
}

/// Post-hook executed right after `ADH_GameStateBase::UpdateTimeOfDayEffects` (`0xE26180`).
///
/// Takes only [`HellAtmosphereState`] out of `state_mutex()` under a brief lock (leaving
/// hallucination disguise tables live and unlocked for concurrent `InitAppearance`/`GetCurrentName`
/// callbacks), executes all UE4 calls completely unlocked under an RAII re-entrancy guard, and
/// commits `atmo` back only when `reset_epoch` is unchanged.
pub(crate) fn on_update_tod_post(module_base: usize, gs: usize, delta_seconds: f32) {
    let Some(_tod_guard): Option<AtomicReentrancyGuard<'_>> =
        AtomicReentrancyGuard::try_acquire(update_tod_reentrancy_flag())
    else {
        return;
    };

    let world: usize = resolve_actor_world(module_base, gs);
    if world == 0 {
        return;
    }

    let local_human: usize = query_local_human_character(module_base, gs);
    let local_is_alive: bool = local_human != 0 && is_human_alive_flag(module_base, local_human);
    let in_ship_cabin: bool = local_human != 0 && is_human_in_ship_cabin(local_human);
    let local_is_thrall: bool = local_human != 0 && is_human_thrall_flag(module_base, local_human);

    // Synchronize vanilla's sanity=0 HUD suppression & recovery (`CurrentHealth`, `CurrentHunger`,
    // `CurrentWarmth`) bidirectionally on non-authority clients (`Role != ROLE_Authority`).
    if local_human != 0 && local_is_alive {
        sync_sanity_hud_stats(module_base, local_human);
    }

    let server_world_time: f32 = query_server_world_time_seconds(module_base, gs);
    let spell_candidates: Vec<ActiveHellSpell> = collect_active_hell_spells(module_base, gs);

    // Briefly lock to handle world transitions and move ONLY `HellAtmosphereState` into a local
    // copy, releasing the lock completely BEFORE any UE4 call.
    let (epoch, mut atmo): (u64, HellAtmosphereState) = {
        let Ok(mut state_guard) = state_mutex().lock() else {
            return;
        };
        if state_guard.atmosphere.last_world != world {
            state_guard.reset_for_world(world);
        }
        state_guard.take_atmosphere()
    };

    // Detect `BP_HellManifestVFX_C` destruction BEFORE selecting the active spell so server cleanup
    // (`cleanupHellCast`) immediately tears down visuals & disguises even if a zombie `ActiveSpells`
    // entry lingers after console `SetIsThrall 0`.
    let prev_vfx_ptr: Option<usize> = resolve_tracked_uobject(module_base, atmo.vfx_actor);
    if prev_vfx_ptr.is_none() && atmo.vfx_actor.is_set() {
        if let Some(obs_time) = atmo.vfx_observed_alive_cast_time {
            let next_cutoff: f32 = match atmo.ended_vfx_cutoff_time {
                Some(prev) if prev.is_finite() => prev.max(obs_time),
                _ => obs_time,
            };
            atmo.ended_vfx_cutoff_time = Some(next_cutoff);
        }
        atmo.vfx_actor = TrackedUObject::EMPTY;
        atmo.vfx_post_process_comp = TrackedUObject::EMPTY;
        atmo.vfx_particle_comp = TrackedUObject::EMPTY;
        clear_vfx_curtain_mids(&mut atmo);
        clear_sky_overlay_for_vfx_reset(&mut atmo.sky_overlay, true);
        atmo.vfx_particles_phase = HellParticlesPhase::Hidden;
        atmo.vfx_particles_drain_elapsed = 0.0;
        atmo.vfx_cast_time_bits = None;
        atmo.vfx_observed_alive_cast_time = None;
    }

    if spell_candidates.is_empty() {
        atmo.ended_vfx_cutoff_time = None;
    }

    let active_spell: Option<ActiveHellSpell> = select_live_hell_spell(
        &spell_candidates,
        server_world_time,
        atmo.ended_vfx_cutoff_time,
    );
    let spell_active: bool = active_spell.is_some();
    let want_atmosphere: bool = should_apply_hell_atmosphere(spell_active, in_ship_cabin);

    // Step linear transition progress (`0.0..=1.0`, `~1.82 s`) and pass through cubic Hermite
    // `smoothstep(u) = u * u * (3 - 2 * u)` for buttery-smooth start/end/cabin transitions.
    let next_progress: f32 =
        step_visual_alpha(atmo.visual_progress, want_atmosphere, delta_seconds);
    let alpha: f32 = if !want_atmosphere && next_progress <= HELL_VISUAL_EPSILON {
        0.0
    } else {
        smoothstep_01(next_progress)
    };
    atmo.visual_progress = next_progress;
    atmo.visual_alpha = alpha;

    // Resolve local camera world position at most once per frame for `HellSnowParticles`,
    // `HellSunCore`/`HellSunHaloSwirl`, and `HellSunParticles` camera tracking while active or draining.
    let cam_pos: Option<[f32; 3]> = if alpha > HELL_VISUAL_EPSILON
        || want_atmosphere
        || matches!(
            atmo.vfx_particles_phase,
            HellParticlesPhase::Active | HellParticlesPhase::Draining
        )
        || matches!(
            atmo.sky_overlay.sun_particles.phase,
            HellParticlesPhase::Active | HellParticlesPhase::Draining
        ) {
        resolve_hell_camera_position(module_base, gs, local_human)
    } else {
        None
    };

    // Warm-cache `BP_SkyDome_C` once on spell start (even while inside cabin) so skybox swaps and
    // cabin transitions never trigger a mid-fade `GetAllActorsOfClass` hitch.
    if spell_active {
        ensure_sky_dome_cached(module_base, gs, world, &mut atmo.sky_dome, &mut atmo.assets);
    }

    let any_light_dirty: bool = atmo.lighting.is_dirty();

    // 1. Cohesive Blood-Eclipse `DirectionalLight` (intensity/color/Black-Sun rotation),
    //    `SkyLight` (intensity/color), `HeightFog` inscattering colors (`FogDensity` UNTOUCHED),
    //    and `MPC_TOD.LightColor` (matched 1:1 to `T_HellSky_Panorama` v1 across Day/Night/maps).
    if alpha > HELL_VISUAL_EPSILON || any_light_dirty {
        apply_or_restore_blood_eclipse_lighting(module_base, gs, &mut atmo, alpha);
    }

    // 2. `BP_HellManifestVFX_C` Dual-Mode Pure-PAK handoff (disables Pure-PAK fallback tick on
    //    frame 1 even inside the ship cabin), camera-tracked & gently-deactivated `HellSnowParticles`
    //    3-ring unlit crimson mist layers with per-frame `MID` `OpacityMult` fading, and smooth
    //    `HellPostProcess` (`1.00 * eased_alpha`) fade-out across the server's `3.0 s` post-expiry window.
    update_hell_vfx_handoff_particles_and_pp(
        module_base,
        gs,
        cam_pos,
        &mut atmo,
        active_spell,
        want_atmosphere,
        delta_seconds,
    );

    // 3. Smooth `Widget3DPassThrough` concentric Blood-Eclipse skybox (`HellSkyDome`) and circular
    //    Black-Hole Sun layers (`HellSunCore`, `HellSunHaloSwirl`, `HellSunParticles`).
    //    Whenever `HellSkyDome` is present (new PAK), NEVER swap `BP_SkyDome_C` slot `0`; keep
    //    legacy `BP_SkyDome_C` swap strictly as a fallback for older PAKs without `HellSkyDome`.
    let has_live_hell_sky: bool =
        update_hell_sky_overlay(module_base, &mut atmo, cam_pos, delta_seconds);
    let allow_legacy_sky_swap: bool =
        should_use_legacy_sky_dome_swap(has_live_hell_sky, atmo.sky_overlay.had_sky_dome_in_cast);
    let currently_swapped: bool = atmo.sky_dome.swapped_to_hell || atmo.sky_dome.tinted_fallback;
    let want_hell_sky: bool =
        allow_legacy_sky_swap && step_hell_sky_swapped(currently_swapped, alpha);
    if want_hell_sky || currently_swapped {
        update_sky_dome_override(module_base, gs, world, &mut atmo, want_hell_sky);
    }

    // Commit updated atmosphere state back ONLY if no `Shutdown` or world reset bumped `reset_epoch`.
    let committed: bool = if let Ok(mut state_guard) = state_mutex().lock() {
        state_guard.commit_atmosphere(epoch, atmo)
    } else {
        false
    };
    if !committed {
        return;
    }

    // 4. Explorer-only per-observer crewmate model + name scramble sync.
    sync_hallucination_state(HallucinationSyncContext {
        module_base,
        gs,
        world,
        local_human,
        local_is_alive,
        active_spell,
        in_ship_cabin,
        local_is_thrall,
        delta_seconds,
    });
}

/// Clears cached `PS_HellSnow` v2 curtain `MID` weak references and retry/dirty flags.
fn clear_vfx_curtain_mids(state: &mut HellAtmosphereState) {
    state.vfx_veil_mid = TrackedUObject::EMPTY;
    state.vfx_wall_mid = TrackedUObject::EMPTY;
    state.vfx_curtain_mids_attempted = false;
    state.vfx_curtain_opacity_dirty = false;
}

/// Bidirectionally synchronizes `CurrentHealth` (+ `HealthState`), `CurrentHunger`, and
/// `CurrentWarmth` with their `RealCurrent*` / `FakeCurrent*` shadow pairs across `CurrentSanity`
/// (`+0x1020`) transitions (`1.0 -> 0.0` AND `0.0 -> 1.0`).
///
/// Immediately returns early when `AActor::Role (+0xF0) == ROLE_Authority (3)` so a Listen Server
/// or Standalone host pawn is never killed by writing `CurrentHealth = 0.0f`.
///
/// Works around vanilla Dread Hunger's missing `RepNotify` on `CurrentSanity`:
/// - While `CurrentSanity < 0.999`: mirrors stationary non-fake stats into `RealCurrent*` FIRST,
///   then applies `SetCurrent*(local_human, FakeCurrent* = 0.0f)` (subsequent ticks see
///   `cur == fake` and become a no-op while live `OnRep_Current*` packets keep refreshing `Real*`).
/// - Once `CurrentSanity >= 0.999`: immediately restores `SetCurrent*(local_human, RealCurrent*)`
///   on cabin entry, spell expiry, or sanity recovery.
fn sync_sanity_hud_stats(module_base: usize, local_human: usize) {
    // SAFETY: `local_human` is a verified live `ADH_HumanCharacter*` on the game thread;
    // `+0xF0` (`AActor::Role`) is signature-locked in `ADH_HumanCharacter::Tick` (`0xDEED52`).
    let actor_role: u8 = unsafe { *((local_human + OFFSET_ACTOR_ROLE) as *const u8) };
    if !should_sync_sanity_hud_for_role(actor_role) {
        return;
    }

    // SAFETY: Same verified live `ADH_HumanCharacter*`; `+0x1020` (`CurrentSanity`) is
    // signature-locked in `OnRep_CurrentHealth/Hunger/Warmth`.
    let current_sanity: f32 =
        unsafe { *((local_human + OFFSET_HUMAN_CURRENT_SANITY) as *const f32) };
    if !current_sanity.is_finite() {
        return;
    }

    sync_single_sanity_hud_stat(
        module_base,
        local_human,
        current_sanity,
        (
            OFFSET_HUMAN_CURRENT_HEALTH,
            OFFSET_HUMAN_REAL_CURRENT_HEALTH,
            OFFSET_HUMAN_FAKE_CURRENT_HEALTH,
        ),
        RVA_HUMAN_SET_CURRENT_HEALTH,
    );
    sync_single_sanity_hud_stat(
        module_base,
        local_human,
        current_sanity,
        (
            OFFSET_HUMAN_CURRENT_HUNGER,
            OFFSET_HUMAN_REAL_CURRENT_HUNGER,
            OFFSET_HUMAN_FAKE_CURRENT_HUNGER,
        ),
        RVA_HUMAN_SET_CURRENT_HUNGER,
    );
    sync_single_sanity_hud_stat(
        module_base,
        local_human,
        current_sanity,
        (
            OFFSET_HUMAN_CURRENT_WARMTH,
            OFFSET_HUMAN_REAL_CURRENT_WARMTH,
            OFFSET_HUMAN_FAKE_CURRENT_WARMTH,
        ),
        RVA_HUMAN_SET_CURRENT_WARMTH,
    );
}

/// Applies bidirectional sanity HUD suppression or restoration for one `(Current, Real, Fake)`
/// stat triplet on a verified non-authority local `ADH_HumanCharacter*`.
fn sync_single_sanity_hud_stat(
    module_base: usize,
    local_human: usize,
    current_sanity: f32,
    offsets: (usize, usize, usize),
    setter_rva: usize,
) {
    let (cur_off, real_off, fake_off): (usize, usize, usize) = offsets;
    // SAFETY: `local_human` is a verified live non-authority `ADH_HumanCharacter*`; every
    // `(cur_off, real_off, fake_off)` triplet is signature-locked in `OnRep_Current*`.
    let (cur_val, real_val, fake_val): (f32, f32, f32) = unsafe {
        (
            *((local_human + cur_off) as *const f32),
            *((local_human + real_off) as *const f32),
            *((local_human + fake_off) as *const f32),
        )
    };

    if current_sanity < HELL_SANITY_RECOVERED_THRESHOLD {
        if should_suppress_sanity_hud_stat(current_sanity, cur_val, fake_val) {
            // Mirror real value into `RealCurrent*` BEFORE clobbering `Current*` to `FakeCurrent*`.
            // SAFETY: Same live non-authority `ADH_HumanCharacter*` owned by the game thread.
            unsafe {
                *((local_human + real_off) as *mut f32) = cur_val;
            }
            let setter_addr: usize = module_base + setter_rva;
            // SAFETY: `setter_addr` is signature-verified leaf `ADH_HumanCharacter::SetCurrent*`.
            let setter_fn: extern "system" fn(usize, f32) =
                unsafe { std::mem::transmute(setter_addr) };
            setter_fn(local_human, fake_val);
        }
    } else if should_restore_sanity_clobbered_stat(current_sanity, cur_val, real_val, fake_val) {
        let setter_addr: usize = module_base + setter_rva;
        // SAFETY: `setter_addr` is signature-verified leaf `ADH_HumanCharacter::SetCurrent*`.
        let setter_fn: extern "system" fn(usize, f32) = unsafe { std::mem::transmute(setter_addr) };
        setter_fn(local_human, real_val);
    }
}

/// Discovers `BP_HellManifestVFX_C` immediately on frame 1 whenever `TS_HellManifest_C` is active
/// (EVEN when the local player is inside the ship cabin with `alpha == 0.0`), takes over each
/// unique spawned VFX actor by disabling its tick (`AActor::SetActorTickEnabled(false)`),
/// actively camera-tracks & gently deactivates its primary `HellSnowParticles` component, and
/// smoothly fades its unbound `UPostProcessComponent` (`BlendWeight +0x758`, `bEnabled +0x75C`
/// bit 0) all the way down to `0.0` across the server's `3.0 s` post-expiry lifetime window.
fn update_hell_vfx_handoff_particles_and_pp(
    module_base: usize,
    gs: usize,
    cam_pos: Option<[f32; 3]>,
    state: &mut HellAtmosphereState,
    active_spell: Option<ActiveHellSpell>,
    want_atmosphere: bool,
    delta_seconds: f32,
) {
    let alpha: f32 = state.visual_alpha;
    let prev_vfx_ptr: Option<usize> = resolve_tracked_uobject(module_base, state.vfx_actor);

    let mut pp_comp: Option<usize> =
        resolve_tracked_uobject(module_base, state.vfx_post_process_comp);
    if pp_comp.is_none() && state.vfx_post_process_comp.is_set() {
        state.vfx_post_process_comp = TrackedUObject::EMPTY;
    }

    let active_cast_bits: Option<u32> =
        active_spell.map(|spell: ActiveHellSpell| spell.cast_time.to_bits());
    let spell_active: bool = active_spell.is_some();
    let cast_changed: bool = spell_active && state.vfx_cast_time_bits != active_cast_bits;
    let scan_decision: HellVfxScanDecision = step_hell_vfx_handoff_scan(
        spell_active,
        prev_vfx_ptr.is_some(),
        cast_changed,
        &mut state.vfx_scan_cooldown,
        delta_seconds,
    );

    if matches!(scan_decision, HellVfxScanDecision::ScanAndTakeOver) {
        pp_comp = find_or_cache_vfx_actor(module_base, gs, state, prev_vfx_ptr, active_spell);
    } else if !spell_active && alpha <= HELL_VISUAL_EPSILON {
        state.vfx_cast_time_bits = None;
        state.sky_overlay.had_sky_dome_in_cast = false;
    }

    // Drive `HellSnowParticles` smoothly (zero-warmup `Activate(false)` on entry; gentle
    // `Deactivate()` only on cabin entry / spell expiry with `2.5 s` natural dissolve before hide).
    let want_particles: bool = want_atmosphere && alpha > HELL_VISUAL_EPSILON;
    drive_hell_vfx_particles(
        module_base,
        cam_pos,
        state,
        want_particles,
        alpha,
        delta_seconds,
    );

    if let Some(comp_ptr) = pp_comp {
        write_post_process_weight(comp_ptr, alpha);
    }
}

/// Drives `BP_HellManifestVFX_C`'s primary `HellSnowParticles` (`UParticleSystemComponent`) to
/// follow the local camera while active or draining, gently deactivate/dissolve without 1-frame
/// particle pops, and smoothly fade `MI_HellFogVeil_Inner` (slot 1) & `MI_HellFogWall_Outer`
/// (slot 2) `OpacityMult` via `UMaterialInstanceDynamic` in lockstep with cubic `smoothstep`.
fn drive_hell_vfx_particles(
    module_base: usize,
    cam_pos: Option<[f32; 3]>,
    state: &mut HellAtmosphereState,
    want_particles: bool,
    eased_alpha: f32,
    delta_seconds: f32,
) {
    let Some(psc_ptr): Option<usize> =
        resolve_tracked_uobject(module_base, state.vfx_particle_comp)
    else {
        if state.vfx_particle_comp.is_set() {
            state.vfx_particle_comp = TrackedUObject::EMPTY;
        }
        clear_vfx_curtain_mids(state);
        state.vfx_particles_phase = HellParticlesPhase::Hidden;
        state.vfx_particles_drain_elapsed = 0.0;
        return;
    };

    if !state.vfx_curtain_mids_attempted {
        setup_hell_curtain_mids(module_base, psc_ptr, state, eased_alpha);
    }

    let action: HellParticlesAction = step_hell_particles_action(
        want_particles,
        state.vfx_particles_phase,
        eased_alpha,
        &mut state.vfx_particles_drain_elapsed,
        delta_seconds,
    );

    match action {
        HellParticlesAction::ActivateAndFollow => {
            let Some(pos): Option<[f32; 3]> = cam_pos else {
                update_hell_curtain_mids_opacity(module_base, state, eased_alpha);
                return;
            };
            // Teleport FIRST so newly born crimson mist sprites & snowflakes spawn around the camera.
            set_scene_component_world_location(module_base, psc_ptr, pos);
            if matches!(state.vfx_particles_phase, HellParticlesPhase::Hidden) {
                set_scene_component_visibility(module_base, psc_ptr, true);
            }
            activate_particle_system_component(module_base, psc_ptr, false);
            state.vfx_particles_phase = HellParticlesPhase::Active;
        }
        HellParticlesAction::FollowOnly | HellParticlesAction::Draining => {
            if let Some(pos) = cam_pos {
                set_scene_component_world_location(module_base, psc_ptr, pos);
            }
        }
        HellParticlesAction::DeactivateGentle => {
            // Call `Deactivate()` ONLY (zero `KillParticlesForced` / immediate hide) and keep
            // camera tracking while draining so bounds stay centered as `OpacityMult` fades to 0.
            if let Some(pos) = cam_pos {
                set_scene_component_world_location(module_base, psc_ptr, pos);
            }
            deactivate_particle_system_component(module_base, psc_ptr);
            state.vfx_particles_phase = HellParticlesPhase::Draining;
        }
        HellParticlesAction::HideAfterDrain => {
            set_scene_component_visibility(module_base, psc_ptr, false);
            state.vfx_particles_phase = HellParticlesPhase::Hidden;
        }
        HellParticlesAction::Idle => {}
    }

    update_hell_curtain_mids_opacity(module_base, state, eased_alpha);
}

/// Initializes and caches `TrackedUObject` `UMaterialInstanceDynamic` handles on `HellSnowParticles`
/// material slot `1` (`MI_HellFogVeil_Inner`, inner `~15 m` ring) and slot `2`
/// (`MI_HellFogWall_Outer`, outer `~21.5 m` ring) so the unlit crimson mist layers (progressively
/// reducing distant visibility rather than obscuring everything beyond 25 m) fade smoothly
/// (`OpacityMult = base_mult * eased_alpha`) without pops.
fn setup_hell_curtain_mids(
    module_base: usize,
    psc_ptr: usize,
    state: &mut HellAtmosphereState,
    eased_alpha: f32,
) {
    // Wait until `UParticleSystemComponent::Template (+0x450)` is populated before latching attempt.
    // SAFETY: `psc_ptr` was validated live via `FWeakObjectPtr::Get`; `+0x450` (`Template`) is
    // signature-locked in `UParticleSystemComponent::Activate` (`0x2A7FE6C`).
    let template_ptr: usize = unsafe { *((psc_ptr + OFFSET_PSC_TEMPLATE) as *const usize) };
    if !is_uobject_alive(module_base, template_ptr) {
        return;
    }
    state.vfx_curtain_mids_attempted = true;

    let veil_mi: Option<usize> = resolve_hell_fog_veil_material(module_base, &mut state.assets);
    let wall_mi: Option<usize> = resolve_hell_fog_wall_material(module_base, &mut state.assets);
    if veil_mi.is_none() && wall_mi.is_none() {
        return;
    }

    let opacity_fname: u64 = resolve_opacity_mult_fname(module_base, &mut state.assets);
    if let Some(expected_veil) = veil_mi {
        state.vfx_veil_mid = create_or_reuse_curtain_slot_mid(
            module_base,
            psc_ptr,
            HELL_CURTAIN_VEIL_MATERIAL_SLOT,
            expected_veil,
            opacity_fname,
            HELL_CURTAIN_VEIL_BASE_OPACITY_MULT,
            eased_alpha,
        );
    }
    if let Some(expected_wall) = wall_mi {
        state.vfx_wall_mid = create_or_reuse_curtain_slot_mid(
            module_base,
            psc_ptr,
            HELL_CURTAIN_WALL_MATERIAL_SLOT,
            expected_wall,
            opacity_fname,
            HELL_CURTAIN_WALL_BASE_OPACITY_MULT,
            eased_alpha,
        );
    }
    state.vfx_curtain_opacity_dirty = (state.vfx_veil_mid.is_set() || state.vfx_wall_mid.is_set())
        && eased_alpha > HELL_VISUAL_EPSILON;
}

/// Safely creates (or reuses) a `UMaterialInstanceDynamic` on `psc_ptr` material `slot` only when
/// `UParticleSystemComponent::GetMaterial(slot)` matches `expected_mi` (or is already an `MID`
/// derived from `expected_mi`), verifies `SetMaterial` took effect, and initializes `OpacityMult`.
pub(super) fn create_or_reuse_curtain_slot_mid(
    module_base: usize,
    psc_ptr: usize,
    slot: i32,
    expected_mi: usize,
    opacity_fname: u64,
    base_opacity_mult: f32,
    eased_alpha: f32,
) -> TrackedUObject {
    let current_mat: usize = psc_get_material(module_base, psc_ptr, slot);
    let is_mid_parent: bool = is_mid_with_parent(module_base, current_mat, expected_mi);
    let mid_ptr: usize =
        match classify_curtain_mid_slot_action(current_mat, expected_mi, is_mid_parent) {
            CurtainMidSlotAction::Skip => return TrackedUObject::EMPTY,
            CurtainMidSlotAction::ReuseExistingMid => current_mat,
            CurtainMidSlotAction::CreateDynamicMid => {
                let created: usize = primitive_create_dynamic_material_instance(
                    module_base,
                    psc_ptr,
                    slot,
                    expected_mi,
                );
                if !is_uobject_alive(module_base, created)
                    || psc_get_material(module_base, psc_ptr, slot) != created
                {
                    return TrackedUObject::EMPTY;
                }
                created
            }
        };

    let tracked: TrackedUObject = track_live_uobject(module_base, mid_ptr);
    if !tracked.is_set() {
        return TrackedUObject::EMPTY;
    }
    let init_val: f32 = compute_hell_curtain_opacity_mult(base_opacity_mult, eased_alpha);
    set_mid_scalar_param(module_base, mid_ptr, opacity_fname, init_val);
    tracked
}

/// Drives `OpacityMult` on cached `MI_HellFogVeil_Inner` and `MI_HellFogWall_Outer` `MID`s every
/// frame while active or fading out, flushing exact `0.0` once `eased_alpha` reaches `0.0`.
fn update_hell_curtain_mids_opacity(
    module_base: usize,
    state: &mut HellAtmosphereState,
    eased_alpha: f32,
) {
    if !state.vfx_veil_mid.is_set() && !state.vfx_wall_mid.is_set() {
        state.vfx_curtain_opacity_dirty = false;
        return;
    }
    if eased_alpha <= HELL_VISUAL_EPSILON
        && matches!(state.vfx_particles_phase, HellParticlesPhase::Hidden)
        && !state.vfx_curtain_opacity_dirty
    {
        return;
    }

    let opacity_fname: u64 = resolve_opacity_mult_fname(module_base, &mut state.assets);
    if let Some(veil_mid) = resolve_tracked_uobject(module_base, state.vfx_veil_mid) {
        let veil_val: f32 =
            compute_hell_curtain_opacity_mult(HELL_CURTAIN_VEIL_BASE_OPACITY_MULT, eased_alpha);
        set_mid_scalar_param(module_base, veil_mid, opacity_fname, veil_val);
    } else if state.vfx_veil_mid.is_set() {
        state.vfx_veil_mid = TrackedUObject::EMPTY;
    }

    if let Some(wall_mid) = resolve_tracked_uobject(module_base, state.vfx_wall_mid) {
        let wall_val: f32 =
            compute_hell_curtain_opacity_mult(HELL_CURTAIN_WALL_BASE_OPACITY_MULT, eased_alpha);
        set_mid_scalar_param(module_base, wall_mid, opacity_fname, wall_val);
    } else if state.vfx_wall_mid.is_set() {
        state.vfx_wall_mid = TrackedUObject::EMPTY;
    }

    state.vfx_curtain_opacity_dirty = (state.vfx_veil_mid.is_set() || state.vfx_wall_mid.is_set())
        && eased_alpha > HELL_VISUAL_EPSILON;
}

/// Calls `UParticleSystemComponent::GetMaterial(psc, element_index)` (`0x2A8D2E0`).
pub(super) fn psc_get_material(module_base: usize, psc: usize, element_index: i32) -> usize {
    let addr: usize = module_base + RVA_PSC_GET_MATERIAL;
    // SAFETY: `addr` is signature-verified `UParticleSystemComponent::GetMaterial` (`0x2A8D2E0`,
    // vtable slot `+0x560`), and `psc` was validated live via `FWeakObjectPtr::Get`.
    let func: extern "system" fn(usize, i32) -> usize = unsafe { std::mem::transmute(addr) };
    func(psc, element_index)
}

/// Calls `UPrimitiveComponent::CreateDynamicMaterialInstance(comp, slot, source_mat, NAME_None)`
/// (`0x27D61E0`, inherited at `UParticleSystemComponent` and `UStaticMeshComponent` vtable `+0x588`).
pub(super) fn primitive_create_dynamic_material_instance(
    module_base: usize,
    comp: usize,
    element_index: i32,
    source_material: usize,
) -> usize {
    let addr: usize = module_base + RVA_PRIMITIVE_COMP_CREATE_MID;
    // SAFETY: `addr` is signature-verified `UPrimitiveComponent::CreateDynamicMaterialInstance`
    // (`0x27D61E0`), `comp` and `source_material` are live game-thread `UObject`s, and
    // `UE_FNAME_NONE (0)` is exact UE4 `NAME_None`.
    let func: extern "system" fn(usize, i32, usize, u64) -> usize =
        unsafe { std::mem::transmute(addr) };
    func(comp, element_index, source_material, UE_FNAME_NONE)
}

/// Calls `UMaterialInstanceDynamic::SetScalarParameterValue(mid, param_name, value)` (`0x2A1E420`).
pub(super) fn set_mid_scalar_param(module_base: usize, mid: usize, param_name: u64, value: f32) {
    let addr: usize = module_base + RVA_MID_SET_SCALAR_PARAM;
    // SAFETY: `addr` is signature-verified `UMaterialInstanceDynamic::SetScalarParameterValue`
    // (`0x2A1E420`), `mid` was validated live via `FWeakObjectPtr::Get`, and ABI matches
    // `execSetScalarParameterValue` (`0x2E826B0`: `rcx=mid`, `rdx=FName`, `xmm2=float`).
    let func: extern "system" fn(usize, u64, f32) = unsafe { std::mem::transmute(addr) };
    func(mid, param_name, value);
}

/// Returns `true` when `mat_ptr` is a live `UMaterialInstanceDynamic` whose `Parent (+0xD0)`
/// equals `expected_parent`.
fn is_mid_with_parent(module_base: usize, mat_ptr: usize, expected_parent: usize) -> bool {
    if !is_uobject_alive(module_base, mat_ptr) || expected_parent == 0 {
        return false;
    }
    let Some(mid_cls): Option<usize> = query_static_class(module_base, RVA_MID_STATIC_CLASS) else {
        return false;
    };
    // SAFETY: `mat_ptr` is a verified live `UObject*`; `+0x10` (`ClassPrivate`) is signature-locked
    // in `UPrimitiveComponent::CreateDynamicMaterialInstance` (`0x27D6225`).
    let obj_cls: usize = unsafe { *((mat_ptr + OFFSET_UOBJECT_CLASS_PRIVATE) as *const usize) };
    if obj_cls != mid_cls {
        return false;
    }
    // SAFETY: `mat_ptr` was just confirmed to be a live `UMaterialInstanceDynamic*`; `+0xD0`
    // (`UMaterialInstance::Parent`) is signature-locked in `UMaterialInstance::GetMaterial` (`0x2A115A0`).
    let parent_ptr: usize =
        unsafe { *((mat_ptr + OFFSET_MATERIAL_INSTANCE_PARENT) as *const usize) };
    parent_ptr == expected_parent
}

/// Resolves and caches process-lifetime `FName("OpacityMult")` (`u64`).
pub(super) fn resolve_opacity_mult_fname(module_base: usize, assets: &mut CachedHellAssets) -> u64 {
    if assets.opacity_mult_fname == 0 {
        assets.opacity_mult_fname = make_fname_from_ansi(module_base, PARAM_CURTAIN_OPACITY_MULT);
    }
    assets.opacity_mult_fname
}

/// Resolves the local player's world camera position via `UDH_GameplayStatics::GetLocalViewPosition`
/// (`0xF07F40`, Win64 sret), falling back to `local_human`'s `RootComponent` translation (`+0x1D0`)
/// if the view cache is empty on the first frame.
fn resolve_hell_camera_position(
    module_base: usize,
    gs: usize,
    local_human: usize,
) -> Option<[f32; 3]> {
    let mut view_pos: [f32; 3] = [0.0; 3];
    let get_view_addr: usize = module_base + RVA_GET_LOCAL_VIEW_POSITION;
    // SAFETY: `get_view_addr` is signature-verified `UDH_GameplayStatics::GetLocalViewPosition`
    // (`0xF07F40`, Win64 sret `rcx = out_fvector`, `rdx = world_context`), and `gs` is a verified
    // live `ADH_GameStateBase*` attached to a live `UWorld*`.
    let get_view_fn: extern "system" fn(*mut [f32; 3], usize) -> *mut [f32; 3] =
        unsafe { std::mem::transmute(get_view_addr) };
    let _ret: *mut [f32; 3] = get_view_fn(&raw mut view_pos, gs);
    if is_valid_world_position(view_pos) {
        return Some(view_pos);
    }

    if local_human == 0 || !is_uobject_alive(module_base, local_human) {
        return None;
    }
    // SAFETY: `local_human` is a verified live `ADH_HumanCharacter*`; `+0x130` is locked
    // `AActor::RootComponent`.
    let root_comp: usize =
        unsafe { *((local_human + OFFSET_ACTOR_ROOT_COMPONENT) as *const usize) };
    if !is_uobject_alive(module_base, root_comp) {
        return None;
    }
    // SAFETY: `root_comp` is a live `USceneComponent*`; `+0x1D0` is locked
    // `ComponentToWorld.Translation` (`FVector [x, y, z]`).
    let root_pos: [f32; 3] =
        unsafe { *((root_comp + OFFSET_SCENE_COMPONENT_TRANSLATION) as *const [f32; 3]) };
    is_valid_world_position(root_pos).then_some(root_pos)
}

/// Calls `USceneComponent::SetWorldLocation(comp, &loc, false, nullptr, ETeleportType::None)`.
pub(super) fn set_scene_component_world_location(module_base: usize, comp: usize, loc: [f32; 3]) {
    let set_loc_addr: usize = module_base + RVA_SCENE_COMP_SET_WORLD_LOCATION;
    // SAFETY: `set_loc_addr` is signature-verified `USceneComponent::SetWorldLocation` (`0x28169C0`),
    // matching `K2_SetWorldLocation` (`0x280DBC0`) and `UpdateWeatherEffects` (`0xE275E0`).
    let set_loc_fn: extern "system" fn(usize, *const [f32; 3], u8, usize, u8) =
        unsafe { std::mem::transmute(set_loc_addr) };
    set_loc_fn(comp, &raw const loc, 0, 0, 0);
}

/// Calls `USceneComponent::SetVisibility(comp, visible, EVisibilityPropagation::Propagate)`.
pub(super) fn set_scene_component_visibility(module_base: usize, comp: usize, visible: bool) {
    let set_vis_addr: usize = module_base + RVA_SCENE_COMP_SET_VISIBILITY;
    // SAFETY: `set_vis_addr` is signature-verified `USceneComponent::SetVisibility` (`0x28167D0`).
    let set_vis_fn: extern "system" fn(usize, u8, u8) =
        unsafe { std::mem::transmute(set_vis_addr) };
    set_vis_fn(comp, u8::from(visible), SCENE_COMP_VISIBILITY_PROPAGATE);
}

/// Calls `UParticleSystemComponent::Activate(psc, bReset)` (`0x2A7FE10`).
pub(super) fn activate_particle_system_component(module_base: usize, psc: usize, reset: bool) {
    let act_addr: usize = module_base + RVA_PSC_ACTIVATE;
    // SAFETY: `act_addr` is signature-verified `UParticleSystemComponent::Activate` (`0x2A7FE10`,
    // vtable slot `+0x270`), and `psc` was validated live via `FWeakObjectPtr::Get`.
    let act_fn: extern "system" fn(usize, u8) = unsafe { std::mem::transmute(act_addr) };
    act_fn(psc, u8::from(reset));
}

/// Calls `UParticleSystemComponent::Deactivate(psc)` (`0x2A85A60`) without force-killing live
/// particles so existing snowflakes and crimson clouds dissolve smoothly over their remaining life.
pub(super) fn deactivate_particle_system_component(module_base: usize, psc: usize) {
    let deactivate_addr: usize = module_base + RVA_PSC_DEACTIVATE;
    // SAFETY: `deactivate_addr` is signature-verified `UParticleSystemComponent::Deactivate` (`0x2A85A60`).
    let deactivate_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(deactivate_addr) };
    deactivate_fn(psc);
}

/// Deactivates, force-kills live particles, and hides a single live `UParticleSystemComponent`.
/// Used ONLY on initial frame-1 actor handoff and overlapping-recast cleanup (never normal fade-out).
pub(super) fn deactivate_kill_and_hide_psc(module_base: usize, psc: usize) {
    deactivate_particle_system_component(module_base, psc);
    let kill_addr: usize = module_base + RVA_PSC_KILL_PARTICLES_FORCED;
    // SAFETY: `kill_addr` is signature-verified `UParticleSystemComponent::KillParticlesForced` (`0x2A8FF30`).
    let kill_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(kill_addr) };
    kill_fn(psc);
    set_scene_component_visibility(module_base, psc, false);
}

/// Writes `BlendWeight (+0x758)` and `bEnabled (+0x75C` bit 0) on a live `UPostProcessComponent*`.
fn write_post_process_weight(comp_ptr: usize, alpha: f32) {
    if !alpha.is_finite() {
        return;
    }
    let Some((target_weight, enabled)): Option<(f32, bool)> =
        compute_post_process_blend_weight(alpha)
    else {
        return;
    };
    // SAFETY: `comp_ptr` was validated live via `FWeakObjectPtr::Get`; `+0x758` (`BlendWeight`)
    // and `+0x75C` (`bEnabled` bit 0) are signature-locked via `UPostProcessComponent::GetProperties`
    // (`0x27DF9A7`), `target_weight` is finite, and the game thread owns component properties
    // before view construction.
    unsafe {
        *((comp_ptr + OFFSET_POST_PROCESS_BLEND_WEIGHT) as *mut f32) = target_weight;
        let flags_ptr: *mut u8 = (comp_ptr + OFFSET_POST_PROCESS_FLAGS) as *mut u8;
        let flags: u8 = *flags_ptr;
        *flags_ptr = if enabled {
            flags | POST_PROCESS_FLAG_ENABLED
        } else {
            flags & !POST_PROCESS_FLAG_ENABLED
        };
    }
}

/// Scans the world for live `BP_HellManifestVFX_C` actor(s), takes over every newly spawned actor
/// (`AActor::SetActorTickEnabled(false)` + initially deactivate/kill/hide its particle children),
/// and caches the active actor + its `UPostProcessComponent` + its primary `UParticleSystemComponent`
/// via weak handles so the DLL cleanly drives both `HellSnowParticles` and `HellPostProcess`.
fn find_or_cache_vfx_actor(
    module_base: usize,
    gs: usize,
    state: &mut HellAtmosphereState,
    prev_vfx_ptr: Option<usize>,
    active_spell: Option<ActiveHellSpell>,
) -> Option<usize> {
    let Some(vfx_cls): Option<usize> = resolve_hell_vfx_class(module_base, &mut state.assets)
    else {
        return resolve_tracked_uobject(module_base, state.vfx_post_process_comp);
    };

    let sun_ember_mi: usize = resolve_hell_sun_ember_material(module_base, &mut state.assets);

    let mut actors: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_all_addr: usize = module_base + RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS;
    // SAFETY: `get_all_addr` is verified `UGameplayStatics::GetAllActorsOfClass` (`0x2903B60`).
    let get_all_fn: extern "system" fn(usize, usize, *mut UeTArrayUsize) =
        unsafe { std::mem::transmute(get_all_addr) };
    get_all_fn(gs, vfx_cls, &raw mut actors);

    let mut new_primary_actor: Option<(usize, TrackedUObject, TrackedUObject, TrackedUObject)> =
        None;
    if actors.num > 0 && actors.max >= actors.num && is_plausible_aligned_ptr(actors.data) {
        let count: usize = usize::try_from(actors.num)
            .unwrap_or(0)
            .min(MAX_SCANNED_VFX_ACTORS);
        for idx in 0..count {
            let Some(slot_addr): Option<usize> = actors
                .data
                .checked_add(idx.saturating_mul(std::mem::size_of::<usize>()))
            else {
                break;
            };
            // SAFETY: `idx < actors.num` inside the UE4-allocated `TArray<AActor*>`.
            let vfx_actor: usize = unsafe { *(slot_addr as *const usize) };
            if !is_uobject_alive(module_base, vfx_actor) || prev_vfx_ptr == Some(vfx_actor) {
                continue;
            }

            // Take over this newly spawned VFX actor once before Pure-PAK's 0.1s fallback fires.
            let (snow_psc, sun_psc): (TrackedUObject, TrackedUObject) =
                take_over_hell_vfx_actor(module_base, vfx_actor, sun_ember_mi);

            if new_primary_actor.is_none() {
                let tracked_actor: TrackedUObject = track_live_uobject(module_base, vfx_actor);
                if tracked_actor.is_set() {
                    new_primary_actor = Some((vfx_actor, tracked_actor, snow_psc, sun_psc));
                }
            }
        }
    }
    free_ue_tarray(module_base, actors.data);

    if let Some((actor_ptr, tracked_actor, snow_psc, sun_psc)) = new_primary_actor {
        // If replacing a still-living prior cast's VFX actor on an overlapping recast, zero its
        // old `PostProcessComponent` and deactivate its old `HellSnowParticles` first so two VFX
        // actors never stack.
        if let Some(old_pp_ptr) = resolve_tracked_uobject(module_base, state.vfx_post_process_comp)
        {
            write_post_process_weight(old_pp_ptr, 0.0);
        }
        if let Some(old_psc_ptr) = resolve_tracked_uobject(module_base, state.vfx_particle_comp) {
            deactivate_kill_and_hide_psc(module_base, old_psc_ptr);
        }
        hide_and_clear_sky_overlay(module_base, &mut state.sky_overlay, &mut state.assets);
        state.vfx_actor = tracked_actor;
        state.vfx_cast_time_bits =
            active_spell.map(|spell: ActiveHellSpell| spell.cast_time.to_bits());
        state.vfx_observed_alive_cast_time =
            active_spell.map(|spell: ActiveHellSpell| spell.cast_time);
        state.vfx_post_process_comp = find_vfx_post_process_component(module_base, actor_ptr);
        state.vfx_particle_comp = snow_psc;
        clear_vfx_curtain_mids(state);
        state.vfx_particles_phase = HellParticlesPhase::Hidden;
        state.vfx_particles_drain_elapsed = 0.0;
        if let Some(psc_ptr) = resolve_tracked_uobject(module_base, state.vfx_particle_comp) {
            setup_hell_curtain_mids(module_base, psc_ptr, state, state.visual_alpha);
        }
        discover_vfx_sky_overlay(
            module_base,
            actor_ptr,
            &mut state.sky_overlay,
            &mut state.assets,
            state.visual_alpha,
            Some(sun_psc),
        );
    }

    resolve_tracked_uobject(module_base, state.vfx_post_process_comp)
}

/// Cancels Dual-Mode Pure-PAK fallback on a live `BP_HellManifestVFX_C` actor by disabling its
/// `PrimaryActorTick` (`AActor::SetActorTickEnabled(false)`), resets/hides all attached
/// `UParticleSystemComponent` children so zero particles flash at `(0, 0, 0)` or inside ship cabins,
/// and returns weak handles `(snow_psc, sun_psc)` disambiguated strictly via slot-0 `GetMaterial(0)`.
fn take_over_hell_vfx_actor(
    module_base: usize,
    vfx_actor: usize,
    sun_ember_mi: usize,
) -> (TrackedUObject, TrackedUObject) {
    let set_tick_addr: usize = module_base + RVA_ACTOR_SET_TICK_ENABLED;
    // SAFETY: `set_tick_addr` is signature-verified `AActor::SetActorTickEnabled(bool)` (`0x266FF00`),
    // and `vfx_actor` was verified live on the game thread via `is_uobject_alive`.
    let set_tick_fn: extern "system" fn(usize, u8) = unsafe { std::mem::transmute(set_tick_addr) };
    set_tick_fn(vfx_actor, 0);

    reset_and_capture_vfx_particle_components(module_base, vfx_actor, sun_ember_mi)
}

/// Deactivates, force-kills any emitted particles, and hides every `UParticleSystemComponent`
/// attached to `vfx_actor`, returning `(snow_psc, sun_psc)` disambiguated via
/// `UParticleSystemComponent::GetMaterial(0)` (`0x2A8D2E0`) matching `MI_HellSunEmber`.
fn reset_and_capture_vfx_particle_components(
    module_base: usize,
    vfx_actor: usize,
    sun_ember_mi: usize,
) -> (TrackedUObject, TrackedUObject) {
    let Some(psc_cls): Option<usize> =
        query_static_class(module_base, RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS)
    else {
        return (TrackedUObject::EMPTY, TrackedUObject::EMPTY);
    };

    let mut comps: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_comps_addr: usize = module_base + RVA_ACTOR_GET_COMPONENTS_BY_CLASS;
    // SAFETY: `get_comps_addr` is signature-verified `AActor::K2_GetComponentsByClass`
    // (`0x2667260`, Win64 sret `rdx = out_tarray`, `r8 = component_class`).
    let get_comps_fn: extern "system" fn(usize, *mut UeTArrayUsize, usize) -> usize =
        unsafe { std::mem::transmute(get_comps_addr) };
    let _out: usize = get_comps_fn(vfx_actor, &raw mut comps, psc_cls);

    let mut snow_psc: TrackedUObject = TrackedUObject::EMPTY;
    let mut sun_psc: TrackedUObject = TrackedUObject::EMPTY;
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
            // SAFETY: `idx < comps.num` inside the freshly allocated `TArray<UActorComponent*>`.
            let psc: usize = unsafe { *(slot_addr as *const usize) };
            if !is_uobject_alive(module_base, psc) {
                continue;
            }
            deactivate_kill_and_hide_psc(module_base, psc);
            let slot0_mat: usize =
                psc_get_material(module_base, psc, HELL_SUN_PARTICLE_RIM_MATERIAL_SLOT);
            let mid_parent: usize = read_mid_parent_if_mid(module_base, slot0_mat);
            match classify_vfx_particle_component(slot0_mat, mid_parent, sun_ember_mi) {
                HellVfxParticleRole::Sun => {
                    if !sun_psc.is_set() {
                        sun_psc = track_live_uobject(module_base, psc);
                    }
                }
                HellVfxParticleRole::Snow => {
                    if !snow_psc.is_set() {
                        snow_psc = track_live_uobject(module_base, psc);
                    }
                }
            }
        }
    }
    free_ue_tarray(module_base, comps.data);
    (snow_psc, sun_psc)
}

/// Locates the first live `UPostProcessComponent` attached to a live `BP_HellManifestVFX_C` actor.
fn find_vfx_post_process_component(module_base: usize, vfx_actor: usize) -> TrackedUObject {
    let Some(pp_cls): Option<usize> =
        query_static_class(module_base, RVA_UPOST_PROCESS_COMP_STATIC_CLASS)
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
    // (`0x2667260`, Win64 sret `rdx = out_tarray`, `r8 = component_class`).
    let get_comps_fn: extern "system" fn(usize, *mut UeTArrayUsize, usize) -> usize =
        unsafe { std::mem::transmute(get_comps_addr) };
    let _out: usize = get_comps_fn(vfx_actor, &raw mut comps, pp_cls);

    let mut found_pp: TrackedUObject = TrackedUObject::EMPTY;
    if comps.num > 0 && comps.max >= comps.num && is_plausible_aligned_ptr(comps.data) {
        // SAFETY: `comps.num >= 1` inside the freshly allocated `TArray<UActorComponent*>`.
        let first_comp: usize = unsafe { *(comps.data as *const usize) };
        found_pp = track_live_uobject(module_base, first_comp);
    }
    free_ue_tarray(module_base, comps.data);
    found_pp
}

/// Swaps `BP_SkyDome_C`'s `StaticMeshComponent` material slot `0` to `MI_HellSky` (only when a
/// valid restore material `Mid` or `SkyMaterial` is live) or applies crimson fallback tint to
/// `Mid` when `MI_HellSky` is absent, restoring cleanly on cabin entry or spell end.
fn update_sky_dome_override(
    module_base: usize,
    gs: usize,
    world: usize,
    state: &mut HellAtmosphereState,
    want_hell_sky: bool,
) {
    ensure_sky_dome_cached(
        module_base,
        gs,
        world,
        &mut state.sky_dome,
        &mut state.assets,
    );
    let Some(mesh_comp): Option<usize> =
        resolve_tracked_uobject(module_base, state.sky_dome.mesh_comp)
    else {
        state.sky_dome.swapped_to_hell = false;
        state.sky_dome.tinted_fallback = false;
        return;
    };

    let set_mat_addr: usize = module_base + RVA_MESH_COMP_SET_MATERIAL;
    // SAFETY: `set_mat_addr` is signature-verified `UMeshComponent::SetMaterial` (`0x27F0430`).
    let set_mat_fn: extern "system" fn(usize, i32, usize) =
        unsafe { std::mem::transmute(set_mat_addr) };

    if want_hell_sky {
        let hell_sky_mat: Option<usize> = resolve_hell_sky_material(module_base, &mut state.assets);
        let has_live_restore: bool =
            resolve_tracked_uobject(module_base, state.sky_dome.restore_mat).is_some();
        if let Some(mat_ptr) = hell_sky_mat {
            if !state.sky_dome.swapped_to_hell && has_live_restore {
                set_mat_fn(mesh_comp, 0, mat_ptr);
                state.sky_dome.swapped_to_hell = true;
            }
        } else if !state.sky_dome.tinted_fallback {
            if let Some(orig_mid) = resolve_tracked_uobject(module_base, state.sky_dome.orig_mid) {
                apply_sky_mid_crimson_fallback(module_base, orig_mid);
                state.sky_dome.tinted_fallback = true;
            }
        }
    } else {
        if state.sky_dome.swapped_to_hell {
            if let Some(restore_ptr) =
                resolve_tracked_uobject(module_base, state.sky_dome.restore_mat)
            {
                set_mat_fn(mesh_comp, 0, restore_ptr);
            }
            state.sky_dome.swapped_to_hell = false;
        }
        if state.sky_dome.tinted_fallback {
            if let Some(orig_mid) = resolve_tracked_uobject(module_base, state.sky_dome.orig_mid) {
                let clear_addr: usize = module_base + RVA_MID_CLEAR_PARAM_VALUES;
                // SAFETY: `clear_addr` is signature-verified `UMaterialInstanceDynamic::ClearParameterValues` (`0x2A0B800`).
                let clear_fn: extern "system" fn(usize) =
                    unsafe { std::mem::transmute(clear_addr) };
                clear_fn(orig_mid);
            }
            state.sky_dome.tinted_fallback = false;
        }
    }
}

/// Applies graceful dark-crimson tints to verified `M_DH_Sky` vector parameters when `MI_HellSky`
/// is unavailable (`NorthernLightsTint`, `LargeStarsTint`, `SmallStarsTint`).
fn apply_sky_mid_crimson_fallback(module_base: usize, mid: usize) {
    let set_vec_addr: usize = module_base + RVA_MID_SET_VECTOR_PARAM;
    // SAFETY: `set_vec_addr` is signature-verified `UMaterialInstanceDynamic::SetVectorParameterValue` (`0x2A1E9D0`).
    let set_vec_fn: extern "system" fn(usize, u64, *const [f32; 4]) =
        unsafe { std::mem::transmute(set_vec_addr) };

    let aurora_name: u64 = make_fname_from_ansi(module_base, PARAM_SKY_NORTHERN_LIGHTS_TINT);
    let large_stars_name: u64 = make_fname_from_ansi(module_base, PARAM_SKY_LARGE_STARS_TINT);
    let small_stars_name: u64 = make_fname_from_ansi(module_base, PARAM_SKY_SMALL_STARS_TINT);

    let aurora: [f32; 4] = HELL_SKY_FALLBACK_AURORA_RGBA;
    let stars: [f32; 4] = HELL_SKY_FALLBACK_STARS_RGBA;

    set_vec_fn(mid, aurora_name, &raw const aurora);
    set_vec_fn(mid, large_stars_name, &raw const aurora);
    set_vec_fn(mid, small_stars_name, &raw const stars);
}

/// Discovers and weak-tracks the map's `BP_SkyDome_C` (`StaticMeshComponent +0x220`, `Mid +0x238`,
/// and `SkyMaterial +0x248` restore fallback).
fn ensure_sky_dome_cached(
    module_base: usize,
    gs: usize,
    world: usize,
    dome: &mut CachedSkyDome,
    assets: &mut CachedHellAssets,
) {
    if dome.world == world && resolve_tracked_uobject(module_base, dome.actor).is_some() {
        return;
    }
    if dome.world == world && dome.lookup_attempted {
        return;
    }
    *dome = CachedSkyDome {
        world,
        lookup_attempted: true,
        ..CachedSkyDome::default()
    };

    let Some(sky_cls): Option<usize> = resolve_sky_dome_class(module_base, assets) else {
        return;
    };

    let mut actors: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_all_addr: usize = module_base + RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS;
    // SAFETY: `get_all_addr` is verified `UGameplayStatics::GetAllActorsOfClass` (`0x2903B60`).
    let get_all_fn: extern "system" fn(usize, usize, *mut UeTArrayUsize) =
        unsafe { std::mem::transmute(get_all_addr) };
    get_all_fn(gs, sky_cls, &raw mut actors);

    if actors.num > 0 && actors.max >= actors.num && is_plausible_aligned_ptr(actors.data) {
        // SAFETY: `actors.num >= 1` inside UE4-allocated `TArray<AActor*>`.
        let sky_actor: usize = unsafe { *(actors.data as *const usize) };
        if is_uobject_alive(module_base, sky_actor) {
            // SAFETY: `sky_actor` is a live `ABP_SkyDome_C*` (`AStaticMeshActor` subclass);
            // `+0x220` is `StaticMeshComponent`, `+0x238` is `Mid`, `+0x248` is `SkyMaterial`.
            let mesh_comp: usize =
                unsafe { *((sky_actor + OFFSET_SIMPLE_ACTOR_COMPONENT) as *const usize) };
            // SAFETY: Same live `ABP_SkyDome_C*`.
            let orig_mid: usize = unsafe { *((sky_actor + OFFSET_SKY_DOME_MID) as *const usize) };
            // SAFETY: Same live `ABP_SkyDome_C*`.
            let sky_mat: usize =
                unsafe { *((sky_actor + OFFSET_SKY_DOME_SKY_MATERIAL) as *const usize) };

            let tracked_mesh: TrackedUObject = track_live_uobject(module_base, mesh_comp);
            if tracked_mesh.is_set() {
                let tracked_mid: TrackedUObject = track_live_uobject(module_base, orig_mid);
                let tracked_restore: TrackedUObject = if tracked_mid.is_set() {
                    tracked_mid
                } else {
                    track_live_uobject(module_base, sky_mat)
                };
                dome.actor = track_live_uobject(module_base, sky_actor);
                dome.mesh_comp = tracked_mesh;
                dome.orig_mid = tracked_mid;
                dome.restore_mat = tracked_restore;
            }
        }
    }
    free_ue_tarray(module_base, actors.data);
}

/// Resolves a preloaded (or lazily loaded) UE4 asset handle stored inside a [`LazyTrackedAsset`],
/// validated exclusively through `FWeakObjectPtr::Get`.
pub(super) fn resolve_lazy_asset(
    module_base: usize,
    slot: &mut LazyTrackedAsset,
    preloaded_ptr: usize,
    static_class_rva: usize,
    asset_path: &str,
) -> Option<usize> {
    if let Some(obj) = resolve_tracked_uobject(module_base, slot.handle) {
        return Some(obj);
    }
    if preloaded_ptr != 0 {
        let tracked: TrackedUObject = track_live_uobject(module_base, preloaded_ptr);
        if tracked.is_set() {
            slot.handle = tracked;
            return resolve_tracked_uobject(module_base, tracked);
        }
    }
    if slot.tried {
        return None;
    }
    slot.tried = true;
    let obj_class: usize = query_static_class(module_base, static_class_rva)?;
    let loaded: usize = static_load_object(module_base, obj_class, asset_path)?;
    slot.handle = track_live_uobject(module_base, loaded);
    resolve_tracked_uobject(module_base, slot.handle)
}

/// Returns preloaded (or lazily loaded) `BP_SkyDome_C` `UClass*`, validated via weak ref.
fn resolve_sky_dome_class(module_base: usize, assets: &mut CachedHellAssets) -> Option<usize> {
    resolve_lazy_asset(
        module_base,
        &mut assets.sky_dome_class,
        cached_sky_dome_class(),
        RVA_UCLASS_STATIC_CLASS,
        SKY_DOME_CLASS_PATH,
    )
}

/// Returns preloaded (or lazily loaded) `BP_HellManifestVFX_C` `UClass*`, validated via weak ref.
fn resolve_hell_vfx_class(module_base: usize, assets: &mut CachedHellAssets) -> Option<usize> {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_vfx_class,
        cached_hell_vfx_class(),
        RVA_UCLASS_STATIC_CLASS,
        HELL_MANIFEST_VFX_CLASS_PATH,
    )
}

/// Returns preloaded (or lazily loaded) `MI_HellSky` `UMaterialInterface*`, validated via weak ref.
fn resolve_hell_sky_material(module_base: usize, assets: &mut CachedHellAssets) -> Option<usize> {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_sky_mat,
        cached_hell_sky_material(),
        RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        HELL_SKY_MATERIAL_PATH,
    )
}

/// Returns preloaded (or lazily loaded) `MI_HellFogVeil_Inner` `UMaterialInterface*`, validated via weak ref.
fn resolve_hell_fog_veil_material(
    module_base: usize,
    assets: &mut CachedHellAssets,
) -> Option<usize> {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_fog_veil_mat,
        cached_hell_fog_veil_material(),
        RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        HELL_FOG_VEIL_MATERIAL_PATH,
    )
}

/// Returns preloaded (or lazily loaded) `MI_HellFogWall_Outer` `UMaterialInterface*`, validated via weak ref.
fn resolve_hell_fog_wall_material(
    module_base: usize,
    assets: &mut CachedHellAssets,
) -> Option<usize> {
    resolve_lazy_asset(
        module_base,
        &mut assets.hell_fog_wall_mat,
        cached_hell_fog_wall_material(),
        RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        HELL_FOG_WALL_MATERIAL_PATH,
    )
}
