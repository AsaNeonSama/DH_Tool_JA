use std::sync::atomic::{AtomicBool, Ordering};

use crate::structs::ue4::UeFWeakObjectPtr;

/// RAII drop guard backed by an [`AtomicBool`] that prevents recursive re-entry into a detour
/// callback and unconditionally clears the busy flag on scope exit (including panic unwind).
#[derive(Debug)]
pub struct AtomicReentrancyGuard<'a> {
    /// Reference to the shared busy flag acquired by [`Self::try_acquire`].
    flag: &'a AtomicBool,
}

impl<'a> AtomicReentrancyGuard<'a> {
    /// Attempts to transition `flag` from `false` to `true`, returning an RAII guard on success
    /// or `None` if an outer frame on the call stack already holds it.
    #[must_use]
    pub fn try_acquire(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_prev: bool| Self { flag })
    }
}

impl Drop for AtomicReentrancyGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
    }
}

/// GC- and ABA-safe tracked `UObject` reference validated exclusively through UE4's
/// `FWeakObjectPtr::Get` (`GUObjectArray` lookup with allocated `SerialNumber`, zero dereference
/// of `ptr` prior to validation).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TrackedUObject {
    /// Captured raw `UObject*` identity (compared against `FWeakObjectPtr::Get` result; never
    /// dereferenced until validated).
    pub ptr: usize,
    /// Native UE4 weak pointer (`ObjectIndex`, `ObjectSerialNumber`) allocated via
    /// `FWeakObjectPtr::operator=(const UObject*)` (`0x13DD8B0`).
    pub weak: UeFWeakObjectPtr,
}

impl TrackedUObject {
    /// Empty null handle.
    pub const EMPTY: Self = Self {
        ptr: 0,
        weak: UeFWeakObjectPtr {
            object_index: -1,
            object_serial_number: 0,
        },
    };

    /// Returns `true` when this handle carries a non-null pointer and valid allocated serial.
    #[must_use]
    pub const fn is_set(self) -> bool {
        self.ptr != 0 && self.weak.object_index >= 0 && self.weak.object_serial_number > 0
    }
}

/// Faction of the local player character governing hallucination eligibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalFaction {
    /// Human crewmate (Explorer) — subject to Hell Manifest model & name hallucination off-cabin.
    Explorer,
    /// Thrall — immune to Hell Manifest model & name hallucination (still sees crimson fog & sky).
    Thrall,
}

impl LocalFaction {
    /// Converts `ADH_HumanCharacter::IsThrall()` boolean output into a strongly typed faction.
    #[must_use]
    pub const fn from_is_thrall(is_thrall: bool) -> Self {
        if is_thrall {
            Self::Thrall
        } else {
            Self::Explorer
        }
    }
}

/// Snapshot of an active `TS_HellManifest_C` entry found in `ADH_GameStateBase::ActiveSpells`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveHellSpell {
    /// Spell tier byte (`ETotemSpellTiers`: `2` = T1, `3` = T2, `4` = T3).
    pub cast_tier: u8,
    /// Server `UWorld::TimeSeconds` recorded when this spell instance was cast.
    pub cast_time: f32,
}

/// Pre/post `UpdateTimeOfDayEffects` state for an `FInterpTo`-driven light intensity float
/// (`DirectionalLight::Intensity` or `SkyLight::Intensity`).
///
/// Restoring `last_vanilla` before `orig_UpdateTimeOfDayEffects` prevents feedback-loop exponential
/// collapse; on active frames, `orig_fn` leaves fresh vanilla in the field so UE4's `ucomiss` check
/// commits `target` (`SetIntensity` before `SetLightColor`), while on the `alpha == 0.0` restore
/// frame priming `last_applied` guarantees GPU dirty-flag flush back to exact vanilla.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct InterpFloatOverride {
    /// Weak-tracked component (`ULightComponent` or `USkyLightComponent`).
    pub comp: TrackedUObject,
    /// Most recent vanilla value produced by `UpdateTimeOfDayEffects` prior to our override.
    pub last_vanilla: f32,
    /// Most recent overridden value committed to the component & render thread.
    pub last_applied: f32,
    /// `true` while the component currently holds `last_applied` rather than `last_vanilla`.
    pub active: bool,
}

/// Game-thread runtime state for cohesive Blood-Eclipse world lighting overrides
/// (`DirectionalLight` intensity/color/rotation, `SkyLight` intensity/color, `HeightFog`
/// inscattering colors with `FogDensity` untouched, and `MPC_TOD.LightColor`).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct HellLightingState {
    /// Pre/post `FInterpTo` state for `DirectionalLight::Intensity (+0x20C)`.
    pub dir_intensity: InterpFloatOverride,
    /// Pre/post `FInterpTo` state for `SkyLight::Intensity (+0x20C)`.
    pub sky_intensity: InterpFloatOverride,
    /// Weak-tracked `ADirectionalLight*` actor for Black Sun rotation override & restore.
    pub dir_actor: TrackedUObject,
    /// Weak-tracked `UExponentialHeightFogComponent*` for inscattering color override & restore.
    pub fog_comp: TrackedUObject,
    /// Vanilla `UExponentialHeightFogComponent::DirectionalInscatteringColor (+0x24C)` captured
    /// once on the first active frame and restored verbatim once `eased_alpha <= 0.001`.
    pub saved_dir_inscatter: Option<[f32; 4]>,
    /// Cached `BP_SkyDome_C` world yaw (degrees) for consistent Black Sun azimuth during fades.
    pub cached_sky_yaw_deg: Option<f32>,
    /// `true` while any Blood-Eclipse lighting property (rotation, fog colors, MPC, or light
    /// tint/intensity) has been overridden and requires a clean vanilla restore at `alpha == 0`.
    pub override_active: bool,
}

impl HellLightingState {
    /// Returns `true` when any lighting channel currently holds an active override requiring
    /// restoration once `eased_alpha <= HELL_VISUAL_EPSILON`.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.override_active
            || self.dir_intensity.active
            || self.sky_intensity.active
            || self.saved_dir_inscatter.is_some()
    }
}

/// Live post-TOD vanilla lighting snapshot read from `ADH_GameStateBase` and world light actors
/// immediately after `orig_UpdateTimeOfDayEffects`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VanillaLightingSnapshot {
    /// Live `DirectionalLight::Intensity (+0x20C)` after native `FInterpTo`.
    pub dir_intensity: f32,
    /// Live `ADH_GameStateBase::CurrentDirectionalLightColor (+0x378)` (full RGBA incl. `.a`).
    pub dir_color: [f32; 4],
    /// Immutable `ADH_GameStateBase::DefaultLightRotation (+0x364)` `[Pitch, Yaw, Roll]`.
    pub default_dir_rotation: [f32; 3],
    /// Live `SkyLight::Intensity (+0x20C)` after native `FInterpTo`.
    pub sky_intensity: f32,
    /// Live `ADH_GameStateBase::CurrentSkyLightColor (+0x388)` (full RGBA).
    pub sky_color: [f32; 4],
    /// Captured baseline `UExponentialHeightFogComponent::DirectionalInscatteringColor (+0x24C)`.
    pub saved_dir_inscatter: Option<[f32; 4]>,
    /// Optional `BP_SkyDome_C` world yaw (degrees) for Black Sun azimuth alignment.
    pub sky_yaw_deg: Option<f32>,
}

/// Computed per-frame Blood-Eclipse lighting targets interpolated from live post-TOD vanilla
/// values at cubic-eased blend factor `eased_alpha`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BloodEclipseLightFrame {
    /// Blended `DirectionalLight::Intensity` (`lerp(vanilla_dir_int, 2.60, alpha)`).
    pub dir_intensity: f32,
    /// Blended `DirectionalLight::LightColor` (`lerp(vanilla_dir_color, [0.96, 0.30, 0.24, 1.0], alpha)`).
    pub dir_color: [f32; 4],
    /// Blended `DirectionalLight` actor `FRotator` `[Pitch, Yaw, Roll]` (shortest-path to Black Sun).
    pub dir_rotation: [f32; 3],
    /// Blended `SkyLight::Intensity` (`lerp(vanilla_sky_int, 0.55, alpha)`).
    pub sky_intensity: f32,
    /// Blended `SkyLight::LightColor` (`lerp(vanilla_sky_color, [0.58, 0.20, 0.21, 1.0], alpha)`).
    pub sky_color: [f32; 4],
    /// Blended `HeightFog::FogInscatteringColor` (`lerp(vanilla_dir_color, [0.058, 0.014, 0.014, 1.0], alpha)`).
    pub fog_inscatter_color: [f32; 4],
    /// Optional blended `HeightFog::DirectionalInscatteringColor` (`lerp(saved, [0.12, 0.022, 0.018, 1.0], alpha)`).
    pub fog_dir_inscatter_color: Option<[f32; 4]>,
    /// Blended `MPC_TOD.LightColor` (`lerp(vanilla_dir_color, [0.52, 0.14, 0.13, 0.22], alpha)`).
    pub mpc_light_color: [f32; 4],
}

/// Cached reference to the current map's placed `BP_SkyDome_C` actor and swap state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CachedSkyDome {
    /// `UWorld*` identity in which this sky dome actor was discovered.
    pub world: usize,
    /// Weak-tracked `ABP_SkyDome_C*` actor.
    pub actor: TrackedUObject,
    /// Weak-tracked `AStaticMeshActor::StaticMeshComponent` (`+0x220`).
    pub mesh_comp: TrackedUObject,
    /// Weak-tracked original `ABP_SkyDome_C::Mid` (`+0x238`, used for fallback crimson tinting).
    pub orig_mid: TrackedUObject,
    /// Weak-tracked guaranteed restore material (`Mid +0x238`, falling back to `SkyMaterial +0x248`).
    pub restore_mat: TrackedUObject,
    /// `true` while `mesh_comp` slot `0` currently points to `MI_HellSky`.
    pub swapped_to_hell: bool,
    /// `true` while fallback crimson vector parameters were written to `orig_mid`.
    pub tinted_fallback: bool,
    /// Prevents repeating `GetAllActorsOfClass` when a map has no `BP_SkyDome_C`.
    pub lookup_attempted: bool,
}

/// Lazy-loaded process-lifetime UE4 asset handle (`UClass*` or `UMaterialInterface*`) validated
/// exclusively through [`TrackedUObject`], with a per-world retry latch.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LazyTrackedAsset {
    /// Weak-tracked `UObject*` reference.
    pub handle: TrackedUObject,
    /// Prevents repeating failed `StaticLoadObject` calls until the next world transition.
    pub tried: bool,
}

/// Process-lifetime lazy `UClass`/`UMaterialInterface` handles stored safely as weak references.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CachedHellAssets {
    /// Weak-tracked `BP_SkyDome_C` `UClass*`.
    pub sky_dome_class: LazyTrackedAsset,
    /// Weak-tracked `BP_HellManifestVFX_C` `UClass*`.
    pub hell_vfx_class: LazyTrackedAsset,
    /// Weak-tracked `MI_HellSky` `UMaterialInterface*`.
    pub hell_sky_mat: LazyTrackedAsset,
    /// Weak-tracked `MI_HellFogVeil_Inner` `UMaterialInterface*` (`PS_HellSnow` v2 slot 1, inner `~15 m` mist ring).
    pub hell_fog_veil_mat: LazyTrackedAsset,
    /// Weak-tracked `MI_HellFogWall_Outer` `UMaterialInterface*` (`PS_HellSnow` v2 slot 2, outer `~21.5 m` mist ring).
    pub hell_fog_wall_mat: LazyTrackedAsset,
    /// Weak-tracked `MI_HellSkyFade` `UMaterialInterface*` (concentric Blood-Eclipse sky dome).
    pub hell_sky_fade_mat: LazyTrackedAsset,
    /// Weak-tracked `MI_HellSunCore` `UMaterialInterface*` (circular Black-Hole Sun core).
    pub hell_sun_core_mat: LazyTrackedAsset,
    /// Weak-tracked `MI_HellSunHaloSwirl` `UMaterialInterface*` (rotating Black-Hole Sun halo).
    pub hell_sun_halo_mat: LazyTrackedAsset,
    /// Weak-tracked `MI_HellSunEmber` `UMaterialInterface*` (`PS_HellSun` slots `0` & `1`).
    pub hell_sun_ember_mat: LazyTrackedAsset,
    /// Cached process-lifetime `FName("OpacityMult")` (`u64`) for zero-overhead per-frame MID updates.
    pub opacity_mult_fname: u64,
    /// Cached process-lifetime `FName("TintColorAndOpacity")` (`u64`) for `Widget3DPassThrough` MIDs.
    pub tint_color_and_opacity_fname: u64,
    /// Cached process-lifetime `FName("LightColor")` (`u64`) for `MPC_TOD` vector updates.
    pub light_color_fname: u64,
}

/// Role classification for `UStaticMeshComponent` layers discovered on `BP_HellManifestVFX_C`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HellSkyMeshRole {
    /// Concentric Blood-Eclipse sky dome (`SM_Fog_Sphere1`, `MI_HellSkyFade`).
    SkyDome,
    /// Mathematically circular Black-Hole Sun core plane (`/Engine/BasicShapes/Plane`, `MI_HellSunCore`).
    SunCore,
    /// Slowly rotating Black-Hole Sun accretion-halo plane (`/Engine/BasicShapes/Plane`, `MI_HellSunHaloSwirl`).
    SunHaloSwirl,
}

/// Role classification for `UParticleSystemComponent` children discovered on `BP_HellManifestVFX_C`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HellVfxParticleRole {
    /// Primary `HellSnowParticles` (`PS_HellSnow`) 3-ring crimson mist + snow component.
    Snow,
    /// Black-Hole Sun `HellSunParticles` (`PS_HellSun`, slot-0 `MI_HellSunEmber`) orbiting ember component.
    Sun,
}

/// Weak-tracked `UStaticMeshComponent` and slot-0 `UMaterialInstanceDynamic` for a
/// `Widget3DPassThrough` sky/sun layer (`HellSkyDome`, `HellSunCore`, `HellSunHaloSwirl`) on
/// `BP_HellManifestVFX_C`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HellSkyOverlayLayer {
    /// Weak-tracked `UStaticMeshComponent*` discovered on `BP_HellManifestVFX_C`.
    pub mesh_comp: TrackedUObject,
    /// Weak-tracked slot-0 `UMaterialInstanceDynamic*` driving `TintColorAndOpacity`.
    pub mid: TrackedUObject,
    /// Last visibility state pushed to `mesh_comp` (`None` before first sync).
    pub visible: Option<bool>,
}

/// Runtime state for `BP_HellManifestVFX_C`'s `HellSunParticles` (`PS_HellSun`, `MI_HellSunEmber`)
/// orbiting rim + scattered crimson ember particle component driven at `D = 79,600 UU`.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct HellSunParticlesState {
    /// Weak-tracked `UParticleSystemComponent*` whose slot-0 material matches `MI_HellSunEmber`.
    pub comp: TrackedUObject,
    /// Weak-tracked slot-0 `UMaterialInstanceDynamic*` (`BlackHoleRimOrbit`, `OpacityMult = 0.85 * alpha`).
    pub mid_slot0: TrackedUObject,
    /// Weak-tracked slot-1 `UMaterialInstanceDynamic*` (`ScatteredSunEmbers`, `OpacityMult = 0.85 * alpha`).
    pub mid_slot1: TrackedUObject,
    /// Prevents repeating `CreateDynamicMaterialInstance` every tick if slot setup fails.
    pub mids_attempted: bool,
    /// `true` while a non-zero `OpacityMult` was last written to `mid_slot0`/`mid_slot1`.
    pub opacity_dirty: bool,
    /// Current lifecycle phase (`Hidden` / `Active` / `Draining`) of `HellSunParticles`.
    pub phase: HellParticlesPhase,
    /// Elapsed seconds since gentle `Deactivate()` while `phase == Draining`.
    pub drain_elapsed: f32,
}

/// Runtime state for the concentric `Widget3DPassThrough` Blood-Eclipse skybox (`HellSkyDome`)
/// and circular Black-Hole Sun layers (`HellSunCore`, `HellSunHaloSwirl`, `HellSunParticles`)
/// discovered on `BP_HellManifestVFX_C`.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct HellSkyOverlayState {
    /// Concentric Blood-Eclipse sky dome (`SM_Fog_Sphere1`, `MI_HellSkyFade`).
    pub sky_dome: HellSkyOverlayLayer,
    /// Circular Black-Hole Sun core plane (`BasicShapes/Plane`, `MI_HellSunCore`, `D = 80,000 UU`).
    pub sun_core: HellSkyOverlayLayer,
    /// Slowly rotating Black-Hole Sun accretion-halo plane (`BasicShapes/Plane`, `MI_HellSunHaloSwirl`, `D = 79,800 UU`).
    pub sun_halo: HellSkyOverlayLayer,
    /// Orbiting rim + scattered dark-crimson ember particles (`PS_HellSun`, `MI_HellSunEmber`, `D = 79,600 UU`).
    pub sun_particles: HellSunParticlesState,
    /// Accumulated local `+Z` spin angle (degrees in `[0.0, 360.0)`) for `HellSunHaloSwirl`.
    pub halo_spin_deg: f32,
    /// `BP_HellManifestVFX_C` actor pointer for which component discovery was last executed.
    pub discovered_for_vfx: usize,
    /// `(vfx_actor_ptr, sky_dome_actor_ptr)` pair for which `HellSkyDome` was snapped to
    /// `BP_SkyDome_C`'s world location, rotation (`FQuat`), and `world_scale * 0.330`.
    pub snapped_pair: (usize, usize),
    /// `true` while a non-zero alpha was last written to `HellSkyDome`'s MID (ensures exact `0.0`
    /// alpha & visibility-off flush once `eased_alpha` settles to `0.0`).
    pub overlay_dirty: bool,
    /// `true` while a non-zero alpha was last written to `HellSunCore` or `HellSunHaloSwirl`'s MIDs.
    pub sun_overlay_dirty: bool,
    /// Latched `true` once `HellSkyDome` was discovered during the active cast so early VFX
    /// teardown mid-fade never triggers a jarring legacy `BP_SkyDome_C` slot-0 swap.
    pub had_sky_dome_in_cast: bool,
}

/// Decision for initializing or reusing a `UMaterialInstanceDynamic` on a `PS_HellSnow` curtain slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurtainMidSlotAction {
    /// Slot material is null or belongs to an incompatible/legacy particle template: do not touch.
    Skip,
    /// Slot material is already a `UMaterialInstanceDynamic` derived from the expected `MI_HellFog*`.
    ReuseExistingMid,
    /// Slot material matches the expected `MI_HellFog*`: call `CreateDynamicMaterialInstance`.
    CreateDynamicMid,
}

/// Visual & name disguise source assigned to another crewmate during Hell Manifest hallucination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisguiseTarget {
    /// Full crewmate swap using another live player's `ADH_PlayerState*` (mesh + cosmetics + name).
    PlayerState(TrackedUObject),
    /// Role-only fallback using a different `UDH_PlayerRoleData*` (when `< 2` other players exist).
    RoleFallback {
        /// Weak-tracked fake `UDH_PlayerRoleData*` applied via `SetMeshToAvatar`.
        fake_role: TrackedUObject,
        /// Optional weak-tracked baseline `UDH_PlayerRoleData*` for restoring controller-less dummies.
        orig_role: TrackedUObject,
    },
}

/// Per-target hallucination disguise entry tracked for clean restore and `InitAppearance`/`GetCurrentName` hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisguisedHumanEntry {
    /// Weak-tracked target non-local `ADH_HumanCharacter*`.
    pub human: TrackedUObject,
    /// Assigned fake visual/name target.
    pub disguise: DisguiseTarget,
    /// `true` once the disguised mesh has been pushed during the current off-cabin streak.
    pub mesh_applied: bool,
}

/// Outcome of evaluating whether the DLL should scan the world for `BP_HellManifestVFX_C` and
/// perform Dual-Mode Pure-PAK handoff (`SetActorTickEnabled(false)` + deactivate/hide snow) now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HellVfxScanDecision {
    /// No scan required this tick (spell inactive, active VFX actor already taken over for this
    /// cast, or rescan cooldown still ticking).
    Skip,
    /// Scan for `BP_HellManifestVFX_C` immediately and take over any newly spawned VFX actor
    /// regardless of whether the local player is currently inside the ship cabin (`alpha == 0.0`).
    ScanAndTakeOver,
}

/// Lifecycle phase of `BP_HellManifestVFX_C`'s primary `HellSnowParticles` component.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum HellParticlesPhase {
    /// Inactive and hidden (`SetVisibility(false)`).
    #[default]
    Hidden,
    /// Visible and actively emitting around the local camera off-cabin.
    Active,
    /// `Deactivate()` called without `KillParticlesForced()`; still visible while existing clouds
    /// and snowflakes drift away naturally over `~2.5 s`.
    Draining,
}

/// Action determined per tick for driving `BP_HellManifestVFX_C`'s primary `HellSnowParticles`
/// (`UParticleSystemComponent`, carrying crimson volumetric fog clouds, haze, and snowflakes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HellParticlesAction {
    /// Transitioning from inactive to active off-cabin: teleport component to the local camera
    /// FIRST, make visible, and call `UParticleSystemComponent::Activate(false)` (`WarmupTime = 0`
    /// gives hitch-free smooth particle birth fade-in).
    ActivateAndFollow,
    /// Already active off-cabin: update world location to follow the local camera without calling
    /// `Activate` again.
    FollowOnly,
    /// Transitioning from active to inactive (ship cabin entry or spell expiry): call
    /// `UParticleSystemComponent::Deactivate()` ONLY (no `KillParticlesForced` / immediate hide!)
    /// so existing world-space snowflakes and crimson clouds drift away smoothly over `~2.5 s`.
    DeactivateGentle,
    /// Deactivated and still waiting for existing particles to finish dissolving while visible.
    Draining,
    /// Fade-out complete (`eased_alpha <= EPSILON`) AND `>= 2.5 s` elapsed since `Deactivate()`:
    /// now call `USceneComponent::SetVisibility(false, Propagate)` cleanly.
    HideAfterDrain,
    /// Already inactive and hidden: zero UE4 component calls required this tick.
    Idle,
}

/// Atmosphere, Blood-Eclipse lighting, skybox, VFX handoff, and process-lifetime asset cache
/// fields taken out of [`HellManifestState`] during `UpdateTimeOfDayEffects` pre/post hooks so
/// zero `MutexGuard` is ever held across a UE4 call while hallucination disguise tables stay
/// live and unlocked inside the shared mutex.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct HellAtmosphereState {
    /// Last observed `UWorld*` identity so map transitions reset all world-bound caches cleanly.
    pub last_world: usize,
    /// Linear transition progress (`0.0..=1.0`) stepped at `0.55 / sec`; mapped through cubic
    /// `smoothstep(u) = u * u * (3 - 2 * u)` into [`Self::visual_alpha`].
    pub visual_progress: f32,
    /// Cubic-Hermite-smoothed crimson atmosphere blend factor (`0.0..=1.0`).
    pub visual_alpha: f32,
    /// Cohesive Blood-Eclipse world lighting override & restore state.
    pub lighting: HellLightingState,
    /// Cached `BP_SkyDome_C` handle for the current world.
    pub sky_dome: CachedSkyDome,
    /// Concentric `Widget3DPassThrough` Blood-Eclipse skybox (`HellSkyDome`) crossfade state.
    pub sky_overlay: HellSkyOverlayState,
    /// Process-lifetime lazy asset handles (preserved across world transitions).
    pub assets: CachedHellAssets,
    /// Weak-tracked `BP_HellManifestVFX_C` actor already taken over by this DLL (tick disabled;
    /// primary `HellSnowParticles` and `HellPostProcess` driven by the DLL). Validated strictly
    /// via zero-deref weak ref.
    pub vfx_actor: TrackedUObject,
    /// Weak-tracked `UPostProcessComponent*` discovered on `BP_HellManifestVFX_C`.
    pub vfx_post_process_comp: TrackedUObject,
    /// Weak-tracked primary `UParticleSystemComponent*` (`HellSnowParticles`) discovered on
    /// `BP_HellManifestVFX_C` and camera-tracked / cabin-gated by this DLL.
    pub vfx_particle_comp: TrackedUObject,
    /// Weak-tracked `UMaterialInstanceDynamic*` created on `HellSnowParticles` slot `1`
    /// (`MI_HellFogVeil_Inner`, inner `~15 m` mist ring, `OpacityMult = 1.0 * eased_alpha`).
    pub vfx_veil_mid: TrackedUObject,
    /// Weak-tracked `UMaterialInstanceDynamic*` created on `HellSnowParticles` slot `2`
    /// (`MI_HellFogWall_Outer`, outer `~21.5 m` mist ring, `OpacityMult = 1.45 * eased_alpha`).
    pub vfx_wall_mid: TrackedUObject,
    /// Prevents retrying `CreateDynamicMaterialInstance` every tick on legacy/incompatible PAKs.
    pub vfx_curtain_mids_attempted: bool,
    /// `true` while a non-zero `OpacityMult` was last written to `vfx_veil_mid`/`vfx_wall_mid`
    /// (ensures an exact `0.0` flush once `eased_alpha` settles to `0.0`).
    pub vfx_curtain_opacity_dirty: bool,
    /// Current lifecycle phase (`Hidden` / `Active` / `Draining`) of `vfx_particle_comp`.
    pub vfx_particles_phase: HellParticlesPhase,
    /// Elapsed seconds since `Deactivate()` was called while `vfx_particles_phase == Draining`.
    pub vfx_particles_drain_elapsed: f32,
    /// `CastTime` bit pattern (`f32::to_bits`) for which `vfx_actor` was last taken over.
    pub vfx_cast_time_bits: Option<u32>,
    /// `CastTime` recorded once a live `BP_HellManifestVFX_C` actor was observed for the current
    /// cast; if that actor is later destroyed, we mark `ended_vfx_cutoff_time` immediately.
    pub vfx_observed_alive_cast_time: Option<f32>,
    /// Highest `CastTime` whose `BP_HellManifestVFX_C` actor was observed alive and subsequently
    /// destroyed by the server; suppresses any zombie `ActiveSpells` entry with `cast_time <= cutoff`.
    pub ended_vfx_cutoff_time: Option<f32>,
    /// Remaining cooldown (sec) before the next `BP_HellManifestVFX_C` discovery retry.
    pub vfx_scan_cooldown: f32,
}

/// Game-thread runtime state for Hell Manifest crimson lighting, skybox, 3-ring unlit crimson mist
/// particles (`MID` `OpacityMult`, inner `~15 m` / outer `~21.5 m` rings progressively reducing
/// distant visibility), post-process, and Explorer crewmate model scramble.
#[derive(Debug, Default)]
pub struct HellManifestState {
    /// Monotonic counter incremented on `UDH_GameInstance::Shutdown` and `UWorld` transitions so
    /// unlocked in-flight snapshots with a stale epoch are discarded instead of clobbering fresh
    /// post-reset state.
    pub reset_epoch: u64,
    /// Atmosphere, lighting, skybox, VFX handoff, and asset cache sub-state taken out across UE4 calls.
    pub atmosphere: HellAtmosphereState,
    /// `CastTime` bit pattern (`f32::to_bits`) of the currently seeded hallucination cast.
    pub active_cast_time_bits: u32,
    /// `true` while `InitAppearance` and `GetCurrentName` should serve disguised targets.
    pub disguise_active: bool,
    /// Per-cast randomized PRNG seed derived from local client entropy and `CastTime`.
    pub cast_seed: u64,
    /// Accumulated time (sec) since last live `ADH_HumanCharacter` scan while scrambling.
    pub human_scan_cooldown: f32,
    /// Active per-crewmate disguise table for the current cast.
    pub disguised: Vec<DisguisedHumanEntry>,
    /// Staggered FIFO queue of disguised crewmates awaiting `InitAppearance` restore (`1` per frame).
    pub pending_restores: Vec<DisguisedHumanEntry>,
}

impl HellManifestState {
    /// Resets all world-bound atmosphere and hallucination caches for `world` while preserving
    /// live weak asset handles (clearing `tried` latches for retry) and advancing `reset_epoch`.
    pub fn reset_for_world(&mut self, world: usize) {
        let mut preserved_assets: CachedHellAssets = self.atmosphere.assets;
        preserved_assets.sky_dome_class.tried = false;
        preserved_assets.hell_vfx_class.tried = false;
        preserved_assets.hell_sky_mat.tried = false;
        preserved_assets.hell_fog_veil_mat.tried = false;
        preserved_assets.hell_fog_wall_mat.tried = false;
        preserved_assets.hell_sky_fade_mat.tried = false;
        preserved_assets.hell_sun_core_mat.tried = false;
        preserved_assets.hell_sun_halo_mat.tried = false;
        preserved_assets.hell_sun_ember_mat.tried = false;

        self.reset_epoch = self.reset_epoch.wrapping_add(1);
        self.atmosphere = HellAtmosphereState {
            last_world: world,
            assets: preserved_assets,
            ..HellAtmosphereState::default()
        };
        self.active_cast_time_bits = 0;
        self.disguise_active = false;
        self.cast_seed = 0;
        self.human_scan_cooldown = 0.0;
        self.disguised.clear();
        self.pending_restores.clear();
    }

    /// Resets all cached runtime state during `UDH_GameInstance::Shutdown` while monotonically
    /// advancing `reset_epoch` so any unlocked in-flight snapshot is discarded on commit.
    pub fn reset_for_shutdown(&mut self) {
        let next_epoch: u64 = self.reset_epoch.wrapping_add(1);
        *self = Self {
            reset_epoch: next_epoch,
            ..Self::default()
        };
    }

    /// Takes [`Self::atmosphere`] out of the mutex-protected state together with the current
    /// `reset_epoch`, leaving hallucination tables live and untouched for re-entrant callbacks.
    #[must_use]
    pub fn take_atmosphere(&mut self) -> (u64, HellAtmosphereState) {
        let epoch: u64 = self.reset_epoch;
        let taken: HellAtmosphereState = std::mem::take(&mut self.atmosphere);
        (epoch, taken)
    }

    /// Commits `next` back into [`Self::atmosphere`] ONLY when `reset_epoch` still equals
    /// `expected_epoch`. Returns `false` and discards `next` if a shutdown or world reset occurred.
    pub fn commit_atmosphere(&mut self, expected_epoch: u64, next: HellAtmosphereState) -> bool {
        if self.reset_epoch != expected_epoch {
            return false;
        }
        self.atmosphere = next;
        true
    }

    /// Takes [`HellAtmosphereState::lighting`] out of the mutex-protected state together with the
    /// current `reset_epoch` for unlocked pre-TOD intensity restoration.
    #[must_use]
    pub fn take_lighting(&mut self) -> (u64, HellLightingState) {
        let epoch: u64 = self.reset_epoch;
        let taken: HellLightingState = std::mem::take(&mut self.atmosphere.lighting);
        (epoch, taken)
    }

    /// Commits `next` back into [`HellAtmosphereState::lighting`] ONLY when `reset_epoch` still
    /// equals `expected_epoch`. Returns `false` and discards `next` if a reset occurred mid-call.
    pub fn commit_lighting(&mut self, expected_epoch: u64, next: HellLightingState) -> bool {
        if self.reset_epoch != expected_epoch {
            return false;
        }
        self.atmosphere.lighting = next;
        true
    }
}

/// Per-tick inputs passed from `UpdateTimeOfDayEffects` to the Explorer hallucination sync pass.
#[derive(Debug, Clone, Copy)]
pub struct HallucinationSyncContext {
    /// Image base of `DreadHunger-Win64-Shipping.exe`.
    pub module_base: usize,
    /// Live `ADH_GameStateBase*` actor pointer.
    pub gs: usize,
    /// Live `UWorld*` pointer owning `gs`.
    pub world: usize,
    /// Local player's live `ADH_HumanCharacter*` pointer (`0` if spectating/null).
    pub local_human: usize,
    /// `true` when `local_human` is alive (`ADH_Character::IsAlive() != 0`).
    pub local_is_alive: bool,
    /// Active `TS_HellManifest_C` spell metadata when present in `ActiveSpells`.
    pub active_spell: Option<ActiveHellSpell>,
    /// `true` when `local_human` is inside an enclosed ship cabin (`bInMainShipVolume != 0`).
    pub in_ship_cabin: bool,
    /// `true` when `local_human` is a Thrall (`IsThrall() != 0`).
    pub local_is_thrall: bool,
    /// Frame delta time in seconds.
    pub delta_seconds: f32,
}
