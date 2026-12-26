use crate::structs::grimoire::HelperSignatureSpec;
use crate::structs::patch::DetourSpec;

// ---------------------------------------------------------------------------
// Asset paths & UE4 class / parameter names for `TS_HellManifest`
// ---------------------------------------------------------------------------

/// Cooked `UClass` name of the Hell Manifest totem spell matched in `ADH_GameStateBase::ActiveSpells`.
pub const HELL_MANIFEST_SPELL_CLASS_NAME: &[u8] = b"TS_HellManifest_C";

/// Cooked `UClass` name of the single map-wide replicated Hell Manifest VFX actor.
pub const HELL_MANIFEST_VFX_CLASS_NAME: &[u8] = b"BP_HellManifestVFX_C";

/// Cooked `UClass` name of Dread Hunger's map skybox actor (`BP_SkyDome_C`).
pub const SKY_DOME_CLASS_NAME: &[u8] = b"BP_SkyDome_C";

/// UE4 asset path for the replicated map-wide Hell Manifest VFX Blueprint class.
pub const HELL_MANIFEST_VFX_CLASS_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/BP_HellManifestVFX.BP_HellManifestVFX_C";

/// UE4 asset path for the custom crimson hell skybox `UMaterialInstanceConstant`.
pub const HELL_SKY_MATERIAL_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/MI_HellSky.MI_HellSky";

/// UE4 asset path for the custom crimson hell skybox panorama `UTexture2D`.
pub const HELL_SKY_TEXTURE_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/T_HellSky_Panorama.T_HellSky_Panorama";

/// UE4 asset path for the custom crimson snow + 3-ring unlit crimson mist `UParticleSystem`
/// (inner `~15 m` and outer `~21.5 m` mist layers progressively reducing distant visibility).
pub const HELL_SNOW_PARTICLE_SYSTEM_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/PS_HellSnow.PS_HellSnow";

/// UE4 asset path for the inner `~15 m` ring unlit crimson mist `UMaterialInstanceConstant`
/// (`PS_HellSnow` slot 1), progressively reducing mid-range visibility without a hard cutoff.
pub const HELL_FOG_VEIL_MATERIAL_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/MI_HellFogVeil_Inner.MI_HellFogVeil_Inner";

/// UE4 asset path for the outer `~21.5 m` ring unlit crimson mist `UMaterialInstanceConstant`
/// (`PS_HellSnow` slot 2), progressively reducing distant visibility rather than obscuring everything beyond 25 m.
pub const HELL_FOG_WALL_MATERIAL_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/MI_HellFogWall_Outer.MI_HellFogWall_Outer";

/// Vanilla particle materials referenced by `PS_HellSnow` v2 (`M_LanternGlow` parent for `MI_HellFog*`,
/// `M_smoke_subUV_unlit` for `E0`, and `M_SnowFlake` for `E3`) preloaded and rooted at boot.
pub const HELL_SNOW_VANILLA_MATERIAL_PATHS: [&str; 3] = [
    "/Game/Blueprints/Inventory/Lantern/M_LanternGlow.M_LanternGlow",
    "/Game/StarterContent/Particles/Materials/M_smoke_subUV_unlit.M_smoke_subUV_unlit",
    "/Game/Marketplace/weathereffects/Materials/M_SnowFlake.M_SnowFlake",
];

/// Engine translucent unlit parent material used by `MI_HellSkyFade` (`TwoSided=false`).
pub const HELL_WIDGET_3D_PASSTHROUGH_MATERIAL_PATH: &str =
    "/Engine/EngineMaterials/Widget3DPassThrough.Widget3DPassThrough";
/// Inward-facing spherical mesh (`R=150 UU`) used by `HellSkyDome` for smooth Blood-Eclipse sky crossfade.
pub const HELL_SKY_SPHERE_MESH_PATH: &str =
    "/Game/Marketplace/Seaside_Town/Meshes/Fog/SM_Fog_Sphere1.SM_Fog_Sphere1";
/// Concentric Blood-Eclipse skybox `Widget3DPassThrough` child MIC (`MI_HellSkyFade`).
pub const HELL_SKY_FADE_MATERIAL_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/MI_HellSkyFade.MI_HellSkyFade";
/// Engine basic plane mesh (`100 x 100 UU`, local `+Z` normal) used by `HellSunCore` & `HellSunHaloSwirl`.
pub const HELL_SUN_PLANE_MESH_PATH: &str = "/Engine/BasicShapes/Plane.Plane";
/// Circular Black-Hole Sun core `Widget3DPassThrough` child MIC (`MI_HellSunCore`).
pub const HELL_SUN_CORE_MATERIAL_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/MI_HellSunCore.MI_HellSunCore";
/// Rotating Black-Hole Sun accretion-halo `Widget3DPassThrough` child MIC (`MI_HellSunHaloSwirl`).
pub const HELL_SUN_HALO_MATERIAL_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/MI_HellSunHaloSwirl.MI_HellSunHaloSwirl";
/// Unfogged `M_LanternGlow` child MIC (`MI_HellSunEmber`) driving `PS_HellSun` slots `0` & `1`.
pub const HELL_SUN_EMBER_MATERIAL_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/MI_HellSunEmber.MI_HellSunEmber";
/// Circular Black-Hole Sun core `UTexture2D` (`512x512 PF_DXT5`).
pub const HELL_SUN_CORE_TEXTURE_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/T_HellSun_Core.T_HellSun_Core";
/// Rotating Black-Hole Sun accretion-halo `UTexture2D` (`512x512 PF_DXT5`).
pub const HELL_SUN_HALO_TEXTURE_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/T_HellSun_HaloSwirl.T_HellSun_HaloSwirl";
/// Local-space Cascade `UParticleSystem` (`PS_HellSun`) for orbiting rim + scattered crimson embers.
pub const HELL_SUN_PARTICLE_SYSTEM_PATH: &str =
    "/Game/Mods/TotemSpells/HellManifest/PS_HellSun.PS_HellSun";

/// UE4 asset path for Dread Hunger's placed sky dome Blueprint class across all 3 maps.
pub const SKY_DOME_CLASS_PATH: &str = "/Game/Blueprints/Game/TimeOfDay/BP_SkyDome.BP_SkyDome_C";

/// NUL-terminated ASCII scalar parameter driving `M_LanternGlow` / `MI_HellFog*` crimson mist layer opacity.
pub const PARAM_CURTAIN_OPACITY_MULT: &[u8] = b"OpacityMult\0";
/// NUL-terminated ASCII vector parameter driving `Widget3DPassThrough` linear tint & opacity.
pub const PARAM_TINT_COLOR_AND_OPACITY: &[u8] = b"TintColorAndOpacity\0";
/// NUL-terminated ASCII fallback aurora tint parameter verified in `M_DH_Sky.uasset`.
pub const PARAM_SKY_NORTHERN_LIGHTS_TINT: &[u8] = b"NorthernLightsTint\0";
/// NUL-terminated ASCII fallback large-star tint parameter verified in `M_DH_Sky.uasset`.
pub const PARAM_SKY_LARGE_STARS_TINT: &[u8] = b"LargeStarsTint\0";
/// NUL-terminated ASCII fallback small-star tint parameter verified in `M_DH_Sky.uasset`.
pub const PARAM_SKY_SMALL_STARS_TINT: &[u8] = b"SmallStarsTint\0";

/// NUL-terminated ASCII vector parameter driving `MPC_TOD` (`TODMaterialParamCollection`) light color.
pub const PARAM_MPC_LIGHT_COLOR: &[u8] = b"LightColor\0";
/// `ETeleportType::None` (`0`) passed to `AActor::SetActorRotation` (`0x266FE90`), verified at `0xE2732D`.
pub const UE_TELEPORT_NONE: u8 = 0;

/// `EFindName::FNAME_Add` (`1`) passed to `FName::FName(const ANSICHAR*, EFindName)`.
pub const UE_FNAME_ADD: u32 = 1;
/// UE4 `NAME_None` (`ComparisonIndex = 0, Number = 0`) passed as `OptionalName` to `CreateDynamicMaterialInstance`.
pub const UE_FNAME_NONE: u64 = 0;

// ---------------------------------------------------------------------------
// Atmosphere, snow, skybox, and hallucination tuning constants
// ---------------------------------------------------------------------------

/// Linear fade-in rate (`1 / sec`, `~1.82 s` full ramp) passed through cubic `smoothstep`.
pub const HELL_VISUAL_FADE_IN_SPEED: f32 = 0.55;
/// Linear fade-out rate (`1 / sec`, `~1.82 s` full ramp) passed through cubic `smoothstep`.
pub const HELL_VISUAL_FADE_OUT_SPEED: f32 = 0.55;
/// Threshold below which visual blending is treated as fully restored (`0.0`).
pub const HELL_VISUAL_EPSILON: f32 = 0.001;
/// Eased visual alpha threshold at which `BP_SkyDome_C` swaps TO `MI_HellSky` (fog-veiled).
pub const HELL_SKY_SWAP_ON_ALPHA: f32 = 0.45;
/// Eased visual alpha threshold at which `BP_SkyDome_C` restores its original material (hysteresis).
pub const HELL_SKY_SWAP_OFF_ALPHA: f32 = 0.35;
/// Minimum seconds after `UParticleSystemComponent::Deactivate()` before calling `SetVisibility(false)`
/// so existing crimson clouds and snowflakes drift away smoothly instead of popping in 1 frame.
pub const HELL_PARTICLES_DRAIN_HIDE_SEC: f32 = 2.5;
/// Maximum crewmate `InitAppearance` swaps or restores executed per game-thread frame to eliminate
/// multi-character skeletal/physics/cosmetic rebuild frame drops on cabin enter/exit/start/end.
pub const MAX_APPEARANCE_UPDATES_PER_FRAME: usize = 1;

/// Material slot index for `E1 CrimsonVeil_InnerRing` (`MI_HellFogVeil_Inner`, inner `~15 m` mist ring) on `PS_HellSnow` v2.
pub const HELL_CURTAIN_VEIL_MATERIAL_SLOT: i32 = 1;
/// Material slot index for `E2 CrimsonWall_HorizonRing` (`MI_HellFogWall_Outer`, outer `~21.5 m` mist ring) on `PS_HellSnow` v2.
pub const HELL_CURTAIN_WALL_MATERIAL_SLOT: i32 = 2;
/// Peak `OpacityMult` scalar for `MI_HellFogVeil_Inner` (`1.0 * eased_alpha`) on `PS_HellSnow` v2.
pub const HELL_CURTAIN_VEIL_BASE_OPACITY_MULT: f32 = 1.0;
/// Peak `OpacityMult` scalar for `MI_HellFogWall_Outer` (`1.45 * eased_alpha`) on `PS_HellSnow` v2.
pub const HELL_CURTAIN_WALL_BASE_OPACITY_MULT: f32 = 1.45;

/// Absolute Blood-Eclipse `DirectionalLight::Intensity` target at full blend (`alpha == 1.0`),
/// unifying Day (`8.0`) and Night (`0.0`) to a `4.97:1` key-to-fill ratio matched to `T_HellSky_Panorama`.
pub const HELL_DIR_LIGHT_TARGET_INTENSITY: f32 = 2.60;
/// Target Blood-Eclipse `DirectionalLight::LightColor` (`FLinearColor` RGBA, `bSRGB = true`),
/// mirroring `T_HellSky_Panorama` v1 eclipse corona chroma.
pub const HELL_DIR_LIGHT_TARGET_RGBA: [f32; 4] = [0.96, 0.30, 0.24, 1.0];
/// Target Blood-Eclipse `DirectionalLight` pitch (degrees), matching Black Sun elevation (`+34.65°`).
pub const HELL_DIR_LIGHT_TARGET_PITCH_DEG: f32 = -34.65;
/// Yaw offset (degrees) added to `BP_SkyDome_C` world yaw so light rays emanate directly from the
/// Black Sun (`sky_yaw + 90°` sky position -> `sky_yaw - 90°` light direction).
pub const HELL_DIR_LIGHT_YAW_OFFSET_FROM_SKY_DEG: f32 = -90.0;
/// Target Blood-Eclipse `DirectionalLight` roll (degrees).
pub const HELL_DIR_LIGHT_TARGET_ROLL_DEG: f32 = 0.0;

/// Absolute Blood-Eclipse `SkyLight::Intensity` target at full blend (`alpha == 1.0`).
pub const HELL_SKY_LIGHT_TARGET_INTENSITY: f32 = 0.55;
/// Target Blood-Eclipse `SkyLight::LightColor` (`FLinearColor` RGBA) for dusky crimson shadow fill.
pub const HELL_SKY_LIGHT_TARGET_RGBA: [f32; 4] = [0.58, 0.20, 0.21, 1.0];

/// Target Blood-Eclipse `UExponentialHeightFogComponent::FogInscatteringColor` (`FLinearColor` RGBA),
/// matching `T_HellSky_Panorama` v1 measured linear horizon (`FogDensity` stays 100% untouched).
pub const HELL_FOG_INSCATTER_TARGET_RGBA: [f32; 4] = [0.058, 0.014, 0.014, 1.0];
/// Target Blood-Eclipse `UExponentialHeightFogComponent::DirectionalInscatteringColor` (`FLinearColor`
/// RGBA), replacing vanilla yellow sun glare with a crimson eclipse halo.
pub const HELL_FOG_DIR_INSCATTER_TARGET_RGBA: [f32; 4] = [0.12, 0.022, 0.018, 1.0];

/// Target Blood-Eclipse `MPC_TOD.LightColor` (`FLinearColor` RGBA incl. `.a = 0.22`), unifying
/// `M_SnowFlake`/`M_HangingMist` Day=Night and taming `MI_LF_TODSkyLight` `PointLights`.
pub const HELL_MPC_LIGHT_COLOR_TARGET_RGBA: [f32; 4] = [0.52, 0.14, 0.13, 0.22];

/// Fallback crimson star tint applied to `M_DH_Sky::SmallStarsTint` when `MI_HellSky` is absent.
pub const HELL_SKY_FALLBACK_STARS_RGBA: [f32; 4] = [0.40, 0.025, 0.028, 1.0];
/// Fallback crimson aurora / large-star tint for `M_DH_Sky::NorthernLightsTint` & `LargeStarsTint`.
pub const HELL_SKY_FALLBACK_AURORA_RGBA: [f32; 4] = [0.75, 0.04, 0.05, 1.0];

/// Scale ratio applied to `BP_SkyDome_C`'s world scale (`500k UU`) for inward-facing
/// `SM_Fog_Sphere1` (`R=150 * 3300 = 495,000 UU`, strictly outside all 3 maps' playable bounds).
pub const HELL_SKY_DOME_SCALE_RATIO: f32 = 0.330;
/// Slot index `0` used for `Widget3DPassThrough` `UStaticMeshComponent` MID binding.
pub const HELL_STATIC_MESH_MATERIAL_SLOT: i32 = 0;

/// Linear 1:1 `TintColorAndOpacity.rgb` multiplier for `HellSkyDome` (`MI_HellSkyFade`, exact v1
/// Blood-Eclipse brightness with `TintColorAndOpacity = (1.0, 1.0, 1.0, eased_alpha)`).
pub const HELL_SKY_FADE_TINT_RGB: [f32; 3] = [1.0, 1.0, 1.0];
/// Linear 1:1 `TintColorAndOpacity.rgb` multiplier for `HellSunCore` (`MI_HellSunCore`, preserving
/// the circular Black-Hole event-horizon disc at `(1.0, 1.0, 1.0, eased_alpha)`).
pub const HELL_SUN_CORE_TINT_RGB: [f32; 3] = [1.0, 1.0, 1.0];
/// HDR `TintColorAndOpacity.rgb` multiplier for `HellSunHaloSwirl` (`MI_HellSunHaloSwirl`) so the
/// rotating Black-Hole accretion rim glows brighter in sync with `BP_HellManifestVFX`.
pub const HELL_SUN_HALO_TINT_RGB: [f32; 3] = [1.85, 1.35, 1.25];

/// Black-Hole Sun elevation above the horizon in degrees (`cos = 0.822640, sin = 0.568562`),
/// matching `BP_HellManifestVFX` and `lighting.rs` `DirectionalLight` pitch (`-34.65°`).
pub const HELL_SUN_ELEVATION_DEG: f32 = 34.65;
/// Azimuth offset (degrees) added to `BP_SkyDome_C` world yaw (`SunAz = sky_yaw + 90.0°`).
pub const HELL_SUN_AZIMUTH_OFFSET_FROM_SKY_DEG: f32 = 90.0;
/// Camera-relative placement distance (UU) for `HellSunCore` (`2.25x` beyond terrain, `2.93x` inside sky dome).
pub const HELL_SUN_CORE_DISTANCE_UU: f32 = 80_000.0;
/// Camera-relative placement distance (UU) for `HellSunHaloSwirl` (strictly in front of `HellSunCore`).
pub const HELL_SUN_HALO_DISTANCE_UU: f32 = 79_800.0;
/// Camera-relative placement distance (UU) for `HellSunParticles` (strictly in front of `HellSunHaloSwirl`).
pub const HELL_SUN_PARTICLES_DISTANCE_UU: f32 = 79_600.0;
/// World `Scale3D` applied to `HellSunCore` (`/Engine/BasicShapes/Plane` -> `9.50°` circular event-horizon rim).
pub const HELL_SUN_CORE_SCALE: [f32; 3] = [380.0, 380.0, 1.0];
/// World `Scale3D` applied to `HellSunHaloSwirl` (`/Engine/BasicShapes/Plane` accretion halo).
pub const HELL_SUN_HALO_SCALE: [f32; 3] = [370.0, 370.0, 1.0];
/// World `Scale3D` applied to `HellSunParticles` (`PS_HellSun`, local-space `UParticleModuleOrbit` emitter).
pub const HELL_SUN_PARTICLES_SCALE: [f32; 3] = [1.0, 1.0, 1.0];
/// Angular spin velocity (degrees/sec) applied around local `+Z` on `HellSunHaloSwirl` (`80 s/rev`).
pub const HELL_SUN_HALO_SPIN_DEG_PER_SEC: f32 = 4.5;
/// Material slot `0` (`BlackHoleRimOrbit`, `MI_HellSunEmber`) on `PS_HellSun`.
pub const HELL_SUN_PARTICLE_RIM_MATERIAL_SLOT: i32 = 0;
/// Material slot `1` (`ScatteredSunEmbers`, `MI_HellSunEmber`) on `PS_HellSun`.
pub const HELL_SUN_PARTICLE_SCATTERED_MATERIAL_SLOT: i32 = 1;
/// Peak `OpacityMult` scalar for `MI_HellSunEmber` (`0.85 * eased_alpha`) on both `PS_HellSun` slots.
pub const HELL_SUN_PARTICLE_BASE_OPACITY_MULT: f32 = 0.85;

/// Peak `UPostProcessComponent::BlendWeight` applied to `BP_HellManifestVFX_C`'s unbound PP
/// (`1.00 * eased_alpha` for 100% override of `GlobalPostProcessVolume` Day GI & Expanse exposure).
pub const HELL_POST_PROCESS_MAX_WEIGHT: f32 = 1.0;

/// Expected server spell duration (seconds) for Tier 1 (`ETotemSpellTiers == 2`).
pub const HELL_MANIFEST_DURATION_T1_SEC: f32 = 30.0;
/// Expected server spell duration (seconds) for Tier 2 (`ETotemSpellTiers == 3`).
pub const HELL_MANIFEST_DURATION_T2_SEC: f32 = 60.0;
/// Expected server spell duration (seconds) for Tier 3 (`ETotemSpellTiers == 4`) and fallback.
pub const HELL_MANIFEST_DURATION_T3_SEC: f32 = 90.0;
/// Client-side expiration grace margin (seconds) past `cast_time + tier_duration` before treating
/// a lingering `ADH_GameStateBase::ActiveSpells` entry as an expired zombie (e.g. `SetIsThrall 0`).
pub const HELL_MANIFEST_EXPIRY_GRACE_SEC: f32 = 1.5;
/// Backward server-clock jump margin (seconds) indicating `cast_time` belongs to a stale session.
pub const HELL_MANIFEST_CLOCK_BACKWARD_RESET_SEC: f32 = 30.0;

/// Minimum `ADH_HumanCharacter::CurrentSanity (+0x1020)` considered recovered to full sanity.
pub const HELL_SANITY_RECOVERED_THRESHOLD: f32 = 0.999;
/// Float tolerance used when detecting stats clobbered to `FakeCurrent* (0.0)` while insane.
pub const HELL_SANITY_STAT_EPSILON: f32 = 0.001;
/// Minimum squared vector length (`1.0 UU^2`) required to treat a camera/pawn world location as
/// valid instead of UE4's uninitialized `FVector::ZeroVector`.
pub const HELL_VALID_WORLD_POS_MIN_LEN_SQ: f32 = 1.0;

/// Minimum interval (seconds) between `BP_HellManifestVFX_C` actor discovery retries while active.
///
/// Kept strictly below Dual-Mode `BP_HellManifestVFX`'s `0.1s` Pure-PAK deferral window (`25 ms`)
/// so even if `ActiveSpells` replicates ahead of `BP_HellManifestVFX_C`, the DLL locates and
/// disables the actor's tick before Pure-PAK fallback can ever activate.
pub const HELL_VFX_RESCAN_INTERVAL_SEC: f32 = 0.025;
/// Minimum interval (seconds) between live `ADH_HumanCharacter` scans while scrambling.
pub const HELL_HUMAN_RESCAN_INTERVAL_SEC: f32 = 0.50;

/// Defensive upper bound on `ADH_GameStateBase::ActiveSpells` entries scanned per frame.
pub const MAX_ACTIVE_SPELLS_SCAN: usize = 64;
/// Defensive upper bound on scanned `ADH_HumanCharacter` actors or `UDH_PlayerRoleData` entries.
pub const MAX_SCANNED_HUMANS: usize = 64;
/// Defensive upper bound on live `BP_HellManifestVFX_C` actors inspected during handoff discovery.
pub const MAX_SCANNED_VFX_ACTORS: usize = 16;
/// Defensive upper bound on `UParticleSystemComponent` children deactivated on `BP_HellManifestVFX_C`.
pub const MAX_SCANNED_VFX_COMPONENTS: usize = 32;
/// `USceneComponent::EVisibilityPropagation::Propagate` (`2`) passed to `USceneComponent::SetVisibility`
/// (`0x28167D0`), matching Blueprint `SetVisibility(bNewVisibility = false, bPropagateToChildren = true)`
/// verified via `USceneComponent::execSetVisibility` (`0x2EC96B6`: `setne r8b; inc r8b`).
pub const SCENE_COMP_VISIBILITY_PROPAGATE: u8 = 2;
/// Maximum Fisher-Yates resampling attempts before falling back to Sattolo's single-cycle derangement.
pub const DERANGEMENT_MAX_RETRIES: usize = 16;

// ---------------------------------------------------------------------------
// Verified UE 4.26 client struct offsets (`DreadHunger-Win64-Shipping.exe`)
// ---------------------------------------------------------------------------

/// `AActor::Role` (`ENetRole`, `u8`) offset verified in `ADH_HumanCharacter::Tick` (`0xDEED52`).
pub const OFFSET_ACTOR_ROLE: usize = 0xF0;
/// `ENetRole::ROLE_Authority` (`3`): gates authority-only `CurrentHealth <= 0 -> Die/Incap` logic.
pub const ROLE_AUTHORITY: u8 = 3;

/// `ADH_HumanCharacter::Mesh` (`USkeletalMeshComponent*`) offset verified at `InitAppearance+0x1E`.
pub const OFFSET_HUMAN_MESH: usize = 0x280;
/// `ADH_HumanCharacter::FirstPersonShadowMesh` (`USkeletalMeshComponent*`) offset (`InitAppearance+0x31`).
pub const OFFSET_HUMAN_FP_SHADOW_MESH: usize = 0xC90;
/// `ADH_HumanCharacter::LastDHPlayerState` (`ADH_PlayerState*`) offset (`OnRep_AvatarOverride+0x31`).
pub const OFFSET_HUMAN_LAST_PLAYER_STATE: usize = 0xC40;
/// `ADH_HumanCharacter::AvatarOverride` (`ADH_PlayerState*`) offset (`OnRep_AvatarOverride+0x06`).
pub const OFFSET_HUMAN_AVATAR_OVERRIDE: usize = 0xC50;
/// `ADH_HumanCharacter::bInMainShipVolume` (`u8`) offset verified in `OnPhysicsVolumeChanged`
/// (`0xDDBA95` clear, `0xDDBC61` set) — true ONLY inside enclosed ship cabins (open deck is `0`).
pub const OFFSET_HUMAN_IN_MAIN_SHIP_VOLUME: usize = 0xE44;
/// `ADH_Character::CurrentHealth` (`f32`) offset verified in `OnRep_CurrentHealth` (`0xDDCE92`)
/// and `ADH_HumanCharacter::SetCurrentHealth` (`0xDE83E2`).
pub const OFFSET_HUMAN_CURRENT_HEALTH: usize = 0x94C;
/// `ADH_HumanCharacter::RealCurrentHealth` (`f32`) offset verified in `OnRep_CurrentHealth` (`0xDDCE98`).
pub const OFFSET_HUMAN_REAL_CURRENT_HEALTH: usize = 0xDB0;
/// `ADH_HumanCharacter::FakeCurrentHealth` (`f32`) offset verified in `OnRep_CurrentHealth` (`0xDDCEA6`).
pub const OFFSET_HUMAN_FAKE_CURRENT_HEALTH: usize = 0xDB4;
/// `ADH_HumanCharacter::RealCurrentWarmth` (`f32`) offset verified in `OnRep_CurrentWarmth` (`0xDDCFAA`).
pub const OFFSET_HUMAN_REAL_CURRENT_WARMTH: usize = 0xDB8;
/// `ADH_HumanCharacter::FakeCurrentWarmth` (`f32`) offset verified in `OnRep_CurrentWarmth` (`0xDDCFB4`).
pub const OFFSET_HUMAN_FAKE_CURRENT_WARMTH: usize = 0xDBC;
/// `ADH_HumanCharacter::RealCurrentHunger` (`f32`) offset verified in `OnRep_CurrentHunger` (`0xDDCEEA`).
pub const OFFSET_HUMAN_REAL_CURRENT_HUNGER: usize = 0xDC0;
/// `ADH_HumanCharacter::FakeCurrentHunger` (`f32`) offset verified in `OnRep_CurrentHunger` (`0xDDCEF4`).
pub const OFFSET_HUMAN_FAKE_CURRENT_HUNGER: usize = 0xDC4;
/// `ADH_HumanCharacter::CurrentHunger` (`f32`) offset verified in `OnRep_CurrentHunger` (`0xDDCEE2`)
/// and `ADH_HumanCharacter::SetCurrentHunger` (`0xDE8440`).
pub const OFFSET_HUMAN_CURRENT_HUNGER: usize = 0x1008;
/// `ADH_HumanCharacter::CurrentWarmth` (`f32`) offset verified in `OnRep_CurrentWarmth` (`0xDDCFA2`)
/// and `ADH_HumanCharacter::SetCurrentWarmth` (`0xDE84A0`).
pub const OFFSET_HUMAN_CURRENT_WARMTH: usize = 0x1014;
/// `ADH_HumanCharacter::CurrentSanity` (`f32`) offset verified in `OnRep_CurrentHealth` (`0xDDCE8B`).
pub const OFFSET_HUMAN_CURRENT_SANITY: usize = 0x1020;

/// `ADH_PlayerState::SelectedRole` (`UDH_PlayerRoleData*`) offset verified in `InitPlayerAppearance`.
pub const OFFSET_PLAYER_STATE_SELECTED_ROLE: usize = 0x590;
/// `UDH_PlayerRoleData::RoleTitle` (`FText`) offset verified in `Script_DreadHunger_class.h`.
pub const OFFSET_ROLE_DATA_TITLE: usize = 0x30;
/// `UDH_GameInstance::PlayerRoleList` (`TArray<UDH_PlayerRoleData*>`) offset verified at `0xEA9DE7`.
pub const OFFSET_GAME_INSTANCE_PLAYER_ROLE_LIST: usize = 0x3B8;

/// `UWorld::TimeSeconds` (`f32`) offset verified in `AGameStateBase::GetServerWorldTimeSeconds` (`0x2906C87`).
pub const OFFSET_UWORLD_TIME_SECONDS: usize = 0x598;
/// `AGameStateBase::ServerWorldTimeSecondsDelta` (`f32`) offset verified in `GetServerWorldTimeSeconds` (`0x2906C8F`).
pub const OFFSET_GS_SERVER_WORLD_TIME_DELTA: usize = 0x250;
/// `ADH_GameStateBase::TODMaterialParamCollection` (`UMaterialParameterCollection*`) offset (`0xE26BF8`).
pub const OFFSET_GS_TOD_MPC: usize = 0x318;
/// `ADH_GameStateBase::ActiveSpells` (`TArray<FSpellInstance>`, stride `0x10`) offset (`0xE177F8`).
pub const OFFSET_GS_ACTIVE_SPELLS: usize = 0x338;
/// `ADH_GameStateBase::DefaultLightRotation` (`FRotator`, immutable after `BeginPlay`) offset (`0xE270EC`).
pub const OFFSET_GS_DEFAULT_LIGHT_ROTATION: usize = 0x364;
/// `ADH_GameStateBase::CurrentDirectionalLightColor` (`FLinearColor` incl. live `.a`) offset (`0xE26A27`).
pub const OFFSET_GS_CURRENT_DIR_LIGHT_COLOR: usize = 0x378;
/// `ADH_GameStateBase::CurrentSkyLightColor` (`FLinearColor`) offset (`0xE26EBB`).
pub const OFFSET_GS_CURRENT_SKY_LIGHT_COLOR: usize = 0x388;
/// Byte stride of `FSpellInstance` (`+0x00 UClass*`, `+0x08 u8 CastTier`, `+0x0C f32 CastTime`).
pub const FSPELL_INSTANCE_STRIDE: usize = 0x10;
/// `FSpellInstance::CastTier` (`u8`) offset.
pub const OFFSET_FSPELL_INSTANCE_CAST_TIER: usize = 0x08;
/// `FSpellInstance::CastTime` (`f32`) offset.
pub const OFFSET_FSPELL_INSTANCE_CAST_TIME: usize = 0x0C;

/// `ADH_WorldSettings::HeightFog` (`TSoftObjectPtr<AExponentialHeightFog>`) offset (`0xE26230`).
pub const OFFSET_WS_HEIGHT_FOG: usize = 0x440;
/// `ADH_WorldSettings::DirectionalLight` (`TSoftObjectPtr<ADirectionalLight>`) offset (`0xE26981`).
pub const OFFSET_WS_DIRECTIONAL_LIGHT: usize = 0x468;
/// `ADH_WorldSettings::SkyLight` (`TSoftObjectPtr<ASkyLight>`) offset (`0xE26DDE`).
pub const OFFSET_WS_SKY_LIGHT: usize = 0x490;

/// `ALight::LightComponent` / `ASkyLight::LightComponent` / `AExponentialHeightFog::Component` /
/// `AStaticMeshActor::StaticMeshComponent` offset (`+0x220`).
pub const OFFSET_SIMPLE_ACTOR_COMPONENT: usize = 0x220;

/// `UObject::ClassPrivate` (`UClass*`) offset verified in `UPrimitiveComponent::CreateDynamicMaterialInstance` (`0x27D6225`).
pub const OFFSET_UOBJECT_CLASS_PRIVATE: usize = 0x10;
/// `UMaterialInstance::Parent` (`UMaterialInterface*`) offset verified in `UMaterialInstance::GetMaterial` (`0x2A115A0`).
pub const OFFSET_MATERIAL_INSTANCE_PARENT: usize = 0xD0;

/// `ULightComponentBase::Intensity` (`f32`) offset (`0x27EFC9B` / `0x283F6AB`).
pub const OFFSET_LIGHT_COMP_INTENSITY: usize = 0x20C;
/// `ULightComponentBase::LightColor` (`u32` BGRA8) offset (`0x27F004A` / `0x283F70D`).
pub const OFFSET_LIGHT_COMP_COLOR: usize = 0x210;
/// `UExponentialHeightFogComponent::FogInscatteringColor` (`FLinearColor`) offset (`0x27EF914`).
pub const OFFSET_FOG_COMP_INSCATTERING_COLOR: usize = 0x20C;
/// `UExponentialHeightFogComponent::DirectionalInscatteringColor` (`FLinearColor`) offset (`0x27EF584`).
pub const OFFSET_FOG_COMP_DIR_INSCATTERING_COLOR: usize = 0x24C;

/// `ABP_SkyDome_C::Mid` (`UMaterialInstanceDynamic*`) offset (`BP_SkyDome_classes.h`).
pub const OFFSET_SKY_DOME_MID: usize = 0x238;
/// `ABP_SkyDome_C::SkyMaterial` (`UMaterialInterface*`) fallback restore material offset (`+0x248`).
pub const OFFSET_SKY_DOME_SKY_MATERIAL: usize = 0x248;

/// `UPostProcessComponent::BlendWeight` (`f32`) offset (`IInterface_PostProcessVolume +0x1F8`
/// + `0x560` verified in `UPostProcessComponent::GetProperties` `0x27DF9B0`).
pub const OFFSET_POST_PROCESS_BLEND_WEIGHT: usize = 0x758;
/// `UPostProcessComponent::bEnabled` / `bUnbound` bitfield byte offset (`0x1F8 + 0x564 = 0x75C`).
pub const OFFSET_POST_PROCESS_FLAGS: usize = 0x75C;
/// `UPostProcessComponent::bEnabled` bitmask (`bit 0`).
pub const POST_PROCESS_FLAG_ENABLED: u8 = 0x01;

// ---------------------------------------------------------------------------
// Verified detour target RVAs and RIP-independent prologues
// ---------------------------------------------------------------------------

/// `ADH_HumanCharacter::InitAppearance(ADH_PlayerState*, bool)` null-guard entry (`0xDD4E40`).
///
/// The first 9 bytes (`test rdx, rdx; je +0x15D`) early-return on null `PS`, so we probe those
/// bytes and install the detour immediately after at [`RVA_HUMAN_INIT_APPEARANCE_ENTRY`] (`0xDD4E49`),
/// where 15 pure RIP-independent bytes begin with identical register state (`rcx`, non-null `rdx`, `r8b`).
pub const RVA_HUMAN_INIT_APPEARANCE_GUARD: usize = 0x00DD_4E40;

/// `ADH_HumanCharacter::InitAppearance` post-null-check detour entry (`0xDD4E49`).
pub const RVA_HUMAN_INIT_APPEARANCE_ENTRY: usize = 0x00DD_4E49;

/// Leading 15-byte RIP-independent prologue at `ADH_HumanCharacter::InitAppearance + 0x09`.
pub const PROLOGUE_HUMAN_INIT_APPEARANCE_ENTRY: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x48, 0x89, 0x74, 0x24, 0x10, // mov qword ptr [rsp+10h], rsi
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x40, // sub rsp, 40h
];

/// Detour specification for `ADH_HumanCharacter::InitAppearance` (`0xDD4E49`).
pub const DETOUR_HUMAN_INIT_APPEARANCE: DetourSpec = DetourSpec {
    name: "ADH_HumanCharacter::InitAppearance+0x9",
    rva: RVA_HUMAN_INIT_APPEARANCE_ENTRY,
    expected_prologue: PROLOGUE_HUMAN_INIT_APPEARANCE_ENTRY,
};

/// `ADH_HumanCharacter::GetCurrentName(FString& OutName)` client RVA (`0xDD0720`).
pub const RVA_HUMAN_GET_CURRENT_NAME: usize = 0x00DD_0720;

/// Leading 16-byte RIP-independent prologue of `ADH_HumanCharacter::GetCurrentName` (`0xDD0720`).
pub const PROLOGUE_HUMAN_GET_CURRENT_NAME: &[u8] = &[
    0x40, 0x53, // push rbx
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x83, 0xB9, 0x68, 0x0C, 0x00, 0x00, 0x01, // cmp dword ptr [rcx+0C68h], 1
    0x48, 0x8B, 0xDA, // mov rbx, rdx
];

/// Detour specification for `ADH_HumanCharacter::GetCurrentName` (`0xDD0720`).
pub const DETOUR_HUMAN_GET_CURRENT_NAME: DetourSpec = DetourSpec {
    name: "ADH_HumanCharacter::GetCurrentName",
    rva: RVA_HUMAN_GET_CURRENT_NAME,
    expected_prologue: PROLOGUE_HUMAN_GET_CURRENT_NAME,
};

/// `ADH_GameStateBase::UpdateTimeOfDayEffects(float DeltaSeconds, bool bInterp)` client RVA (`0xE26180`).
pub const RVA_GS_UPDATE_TOD_EFFECTS: usize = 0x00E2_6180;

/// Leading 19-byte RIP-independent prologue of `ADH_GameStateBase::UpdateTimeOfDayEffects` (`0xE26180`).
pub const PROLOGUE_GS_UPDATE_TOD_EFFECTS: &[u8] = &[
    0x48, 0x8B, 0xC4, // mov rax, rsp
    0x44, 0x88, 0x40, 0x18, // mov byte ptr [rax+18h], r8b
    0x55, // push rbp
    0x41, 0x54, // push r12
    0x41, 0x57, // push r15
    0x48, 0x8D, 0xA8, 0xB8, 0xFE, 0xFF, 0xFF, // lea rbp, [rax-148h]
];

/// Detour specification for `ADH_GameStateBase::UpdateTimeOfDayEffects` (`0xE26180`).
pub const DETOUR_GS_UPDATE_TOD_EFFECTS: DetourSpec = DetourSpec {
    name: "ADH_GameStateBase::UpdateTimeOfDayEffects",
    rva: RVA_GS_UPDATE_TOD_EFFECTS,
    expected_prologue: PROLOGUE_GS_UPDATE_TOD_EFFECTS,
};

/// Complete list of Hell Manifest detour specifications verified in tests.
pub const HELL_MANIFEST_DETOUR_SPECS: &[&DetourSpec] = &[
    &DETOUR_HUMAN_INIT_APPEARANCE,
    &DETOUR_HUMAN_GET_CURRENT_NAME,
    &DETOUR_GS_UPDATE_TOD_EFFECTS,
];

// ---------------------------------------------------------------------------
// Verified UE 4.26 helper RVAs and offset-anchor probes
// ---------------------------------------------------------------------------

/// `FWeakObjectPtr::operator=(const UObject*)` client RVA (`0x13DD8B0`).
///
/// Extracts `UObject::InternalIndex (+0x0C)` and calls `FUObjectArray::AllocateSerialNumber`
/// (`0x13C6E30`) to populate a GC/ABA-safe native weak reference.
pub const RVA_WEAK_OBJECT_PTR_ASSIGN: usize = 0x013D_D8B0;

/// `UDH_GameplayStatics::GetDHPlayerCharacter(UObject*, int32)` client RVA (`0xF06A90`).
pub const RVA_GET_DH_PLAYER_CHARACTER: usize = 0x00F0_6A90;
/// `UDH_GameplayStatics::GetDHWorldSettings(UObject*)` client RVA (`0xF06DB0`).
pub const RVA_GET_DH_WORLD_SETTINGS: usize = 0x00F0_6DB0;
/// `UDH_GameInstance::Get(UObject*)` client RVA (`0xE08E20`).
pub const RVA_GET_DH_GAME_INSTANCE: usize = 0x00E0_8E20;
/// `UDH_GameplayStatics::SetMeshToAvatar(USkeletalMeshComponent*, UDH_PlayerRoleData*, const TArray&, bool)` (`0xF0EDD0`).
pub const RVA_SET_MESH_TO_AVATAR: usize = 0x00F0_EDD0;
/// `APlayerState::GetPlayerName(FString& Out)` client RVA (`0x2B9BC90`).
pub const RVA_PLAYER_STATE_GET_PLAYER_NAME: usize = 0x02B9_BC90;
/// `FString::FString(const FString&)` copy constructor client RVA (`0x750690`).
pub const RVA_FSTRING_COPY_CTOR: usize = 0x0075_0690;
/// `FText::ToString()` returning `const FString*` client RVA (`0x1126F30`).
pub const RVA_FTEXT_TO_STRING: usize = 0x0112_6F30;
/// `FName::FName(const ANSICHAR*, EFindName)` client RVA (`0x11D0730`).
pub const RVA_FNAME_FROM_ANSI: usize = 0x011D_0730;

/// `ULightComponent::SetLightColor(FLinearColor, bool)` (`0x27F0010`).
pub const RVA_LIGHT_COMP_SET_COLOR: usize = 0x027F_0010;
/// `ULightComponent::SetIntensity(float)` (`0x27EFC70`).
pub const RVA_LIGHT_COMP_SET_INTENSITY: usize = 0x027E_FC70;
/// `USkyLightComponent::SetLightColor(FLinearColor)` (`0x283F6D0`).
pub const RVA_SKY_LIGHT_COMP_SET_COLOR: usize = 0x0283_F6D0;
/// `USkyLightComponent::SetIntensity(float)` (`0x283F680`).
pub const RVA_SKY_LIGHT_COMP_SET_INTENSITY: usize = 0x0283_F680;
/// `AActor::SetActorRotation(const FRotator&, ETeleportType)` (`0x266FE90`).
pub const RVA_ACTOR_SET_ACTOR_ROTATION: usize = 0x0266_FE90;
/// `USceneComponent::MoveComponent` (`0x280E170`, called by `AActor::SetActorRotation`).
pub const RVA_SCENE_COMP_MOVE_COMPONENT: usize = 0x0280_E170;
/// `UExponentialHeightFogComponent::SetFogInscatteringColor(FLinearColor)` (`0x27EF910`).
pub const RVA_FOG_COMP_SET_INSCATTERING_COLOR: usize = 0x027E_F910;
/// `UExponentialHeightFogComponent::SetDirectionalInscatteringColor(FLinearColor)` (`0x27EF580`).
pub const RVA_FOG_COMP_SET_DIR_INSCATTERING_COLOR: usize = 0x027E_F580;
/// `UActorComponent::MarkRenderStateDirty()` (`0x2792E30`, tail-called by `HeightFog` color setters).
pub const RVA_ACTOR_COMP_MARK_RENDER_STATE_DIRTY: usize = 0x0279_2E30;
/// `UKismetMaterialLibrary::SetVectorParameterValue(UObject*, UMaterialParameterCollection*, FName, const FLinearColor&)` (`0x29B9FC0`).
pub const RVA_KISMET_MAT_SET_VECTOR_PARAM: usize = 0x029B_9FC0;

/// `AGameStateBase::GetServerWorldTimeSeconds()` client RVA (`0x2906C70`).
///
/// Computes `UWorld::TimeSeconds (+0x598) + ServerWorldTimeSecondsDelta (+0x250)` matching the
/// server clock recorded in `FSpellInstance::CastTime (+0x0C)`.
pub const RVA_GS_GET_SERVER_WORLD_TIME_SECONDS: usize = 0x0290_6C70;
/// `UDH_GameplayStatics::GetLocalViewPosition(FVector& Out, UObject* WorldContext)` (`0xF07F40`,
/// Win64 `sret`: `rcx = out_fvector`, `rdx = world_context`).
pub const RVA_GET_LOCAL_VIEW_POSITION: usize = 0x00F0_7F40;
/// `USceneComponent::SetWorldLocation(const FVector&, bool, FHitResult*, ETeleportType)` (`0x28169C0`).
pub const RVA_SCENE_COMP_SET_WORLD_LOCATION: usize = 0x0281_69C0;
/// `USceneComponent::SetWorldRotation(const FQuat&, bool, FHitResult*, ETeleportType)` (`0x2817000`).
pub const RVA_SCENE_COMP_SET_WORLD_ROTATION_QUAT: usize = 0x0281_7000;
/// `USceneComponent::GetRelativeRotationFromWorld(const FQuat&)` (`0x2809160`, called by `0x2817000`).
pub const RVA_SCENE_COMP_GET_REL_ROT_FROM_WORLD: usize = 0x0280_9160;
/// `USceneComponent::SetRelativeLocationAndRotation(FVector, FQuat, bool, FHitResult*, ETeleportType)` (`0x2814F40`).
pub const RVA_SCENE_COMP_SET_REL_LOC_AND_ROT: usize = 0x0281_4F40;
/// `USceneComponent::SetWorldScale3D(FVector)` (`0x2817260`, Win64 ABI passes `const FVector*` in `rdx`).
pub const RVA_SCENE_COMP_SET_WORLD_SCALE_3D: usize = 0x0281_7260;
/// `UStaticMeshComponent::GetPrivateStaticClass()` (`0x2EF0E70`, backing global `0x4C8EFA8`).
pub const RVA_USTATIC_MESH_COMP_STATIC_CLASS: usize = 0x02EF_0E70;
/// `UStaticMeshComponent::GetMaterial(int32)` (`0x2831FC0`, vtable slot `+0x560`).
pub const RVA_STATIC_MESH_COMP_GET_MATERIAL: usize = 0x0283_1FC0;
/// `UParticleSystemComponent::Activate(bool bReset)` client RVA (`0x2A7FE10`, vtable slot `+0x270`).
pub const RVA_PSC_ACTIVATE: usize = 0x02A7_FE10;
/// `ADH_HumanCharacter::SetCurrentHealth(float)` client RVA (`0xDE83C0`, leaf updater for
/// `CurrentHealth +0x94C` and `HealthState +0x949`).
pub const RVA_HUMAN_SET_CURRENT_HEALTH: usize = 0x00DE_83C0;
/// `ADH_HumanCharacter::SetCurrentHunger(float)` client RVA (`0xDE8440`, leaf updater for `+0x1008`).
pub const RVA_HUMAN_SET_CURRENT_HUNGER: usize = 0x00DE_8440;
/// `ADH_HumanCharacter::SetCurrentWarmth(float)` client RVA (`0xDE84A0`, leaf updater for `+0x1014`).
pub const RVA_HUMAN_SET_CURRENT_WARMTH: usize = 0x00DE_84A0;

/// `UMeshComponent::SetMaterial(int32, UMaterialInterface*)` (`0x27F0430`).
pub const RVA_MESH_COMP_SET_MATERIAL: usize = 0x027F_0430;
/// `UMaterialInterface::GetPrivateStaticClass()` (`0x2E80C70`).
pub const RVA_UMATERIAL_INTERFACE_STATIC_CLASS: usize = 0x02E8_0C70;
/// `UMaterialInstanceDynamic::GetPrivateStaticClass()` (`0x2E7F850`).
pub const RVA_MID_STATIC_CLASS: usize = 0x02E7_F850;
/// `UPrimitiveComponent::CreateDynamicMaterialInstance(int32, UMaterialInterface*, FName)` (`0x27D61E0`,
/// inherited verbatim at `UParticleSystemComponent` vtable slot `+0x588`).
pub const RVA_PRIMITIVE_COMP_CREATE_MID: usize = 0x027D_61E0;
/// `UParticleSystemComponent::GetMaterial(int32)` (`0x2A8D2E0`, vtable slot `+0x560`).
pub const RVA_PSC_GET_MATERIAL: usize = 0x02A8_D2E0;
/// `UParticleSystemComponent::SetMaterial(int32, UMaterialInterface*)` (`0x2A985C0`, vtable slot `+0x568`).
pub const RVA_PSC_SET_MATERIAL: usize = 0x02A9_85C0;
/// `UMaterialInstanceDynamic::SetScalarParameterValue(FName, float)` (`0x2A1E420`).
pub const RVA_MID_SET_SCALAR_PARAM: usize = 0x02A1_E420;
/// `UMaterialInstance::SetScalarParameterValueInternal(const FMaterialParameterInfo&, float)` (`0x2A1E460`).
pub const RVA_MID_SET_SCALAR_PARAM_INTERNAL: usize = 0x02A1_E460;
/// `UMaterialInstance::GetMaterial()` (`0x2A115A0`), locking `UMaterialInstance::Parent (+0xD0)`.
pub const RVA_MATERIAL_INSTANCE_GET_MATERIAL: usize = 0x02A1_15A0;
/// `UMaterialInstanceDynamic::SetVectorParameterValue(FName, FLinearColor)` (`0x2A1E9D0`).
pub const RVA_MID_SET_VECTOR_PARAM: usize = 0x02A1_E9D0;
/// `UMaterialInstance::SetVectorParameterValueInternal(const FMaterialParameterInfo&, FLinearColor)` (`0x2A1EA30`).
pub const RVA_MID_SET_VECTOR_PARAM_INTERNAL: usize = 0x02A1_EA30;
/// `UMaterialInstanceDynamic::ClearParameterValues()` (`0x2A0B800`).
pub const RVA_MID_CLEAR_PARAM_VALUES: usize = 0x02A0_B800;

/// `UPostProcessComponent::GetPrivateStaticClass()` (`0x2EAF2A0`).
pub const RVA_UPOST_PROCESS_COMP_STATIC_CLASS: usize = 0x02EA_F2A0;
/// `UParticleSystemComponent::GetPrivateStaticClass()` (`0x2E96C00`, backing global `0x4C8A7D0`).
pub const RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS: usize = 0x02E9_6C00;
/// `AActor::K2_GetComponentsByClass(TSubclassOf<UActorComponent>)` (`0x2667260`).
pub const RVA_ACTOR_GET_COMPONENTS_BY_CLASS: usize = 0x0266_7260;
/// `AActor::SetActorTickEnabled(bool bEnabled)` client RVA (`0x266FF00`).
///
/// Disables `BP_HellManifestVFX_C`'s `PrimaryActorTick` (`FTickFunction::SetTickFunctionEnable`
/// `0x2CF33B0`) on frame 1 so Dual-Mode Pure-PAK fallback never activates when this DLL is loaded.
pub const RVA_ACTOR_SET_TICK_ENABLED: usize = 0x0266_FF00;
/// `UParticleSystemComponent::Deactivate()` client RVA (`0x2A85A60`, vtable slot `+0x278`).
///
/// Early-returns if already inactive (`ShouldActivate() == true`); otherwise invokes
/// `UParticleSystemComponent::DeactivateSystem` (`0x2A85AE0`) and broadcasts deactivation.
pub const RVA_PSC_DEACTIVATE: usize = 0x02A8_5A60;
/// `UParticleSystemComponent::DeactivateSystem()` client RVA (`0x2A85AE0`, called by `Deactivate`).
pub const RVA_PSC_DEACTIVATE_SYSTEM: usize = 0x02A8_5AE0;
/// `UParticleSystemComponent::KillParticlesForced()` client RVA (`0x2A8FF30`).
///
/// Immediately clears any live emitter particles in case a severe frame hitch let `HellSnowParticles`
/// emit before handoff; safe no-op when `EmitterInstances.Num() <= 0`.
pub const RVA_PSC_KILL_PARTICLES_FORCED: usize = 0x02A8_FF30;
/// `USceneComponent::SetVisibility(bool bNewVisibility, EVisibilityPropagation)` client RVA (`0x28167D0`).
///
/// Third argument `r8b` is UE 4.26 `EVisibilityPropagation` (`0` = `NoPropagation`, `1` = `DirtyOnly`,
/// `2` = `Propagate`), verified via `USceneComponent::execSetVisibility` (`0x2EC96B6`).
pub const RVA_SCENE_COMP_SET_VISIBILITY: usize = 0x0281_67D0;

// Offset-anchor probe RVAs locked against `DreadHunger-Win64-Shipping.exe`
/// Probe locking `ADH_HumanCharacter::Mesh (+0x280)` inside `InitAppearance`.
pub const RVA_PROBE_HUMAN_MESH: usize = 0x00DD_4E5E;
/// Probe locking `bInMainShipVolume (+0xE44)` clear inside `OnPhysicsVolumeChanged`.
pub const RVA_PROBE_CABIN_CLEAR: usize = 0x00DD_BA95;
/// Probe locking `bInMainShipVolume (+0xE44)` set inside `OnPhysicsVolumeChanged`.
pub const RVA_PROBE_CABIN_SET: usize = 0x00DD_BC61;
/// Probe locking `AvatarOverride (+0xC50)` inside `OnRep_AvatarOverride`.
pub const RVA_PROBE_AVATAR_OVERRIDE: usize = 0x00DD_CCD6;
/// Probe locking `LastDHPlayerState (+0xC40)` inside `OnRep_AvatarOverride`.
pub const RVA_PROBE_LAST_PLAYER_STATE: usize = 0x00DD_CD01;
/// Probe locking `ADH_GameStateBase::ActiveSpells (+0x338)` inside `OnSpellCast`.
pub const RVA_PROBE_ACTIVE_SPELLS: usize = 0x00E1_77F8;
/// Probe locking `UDH_GameInstance::PlayerRoleList (+0x3B8)` inside `GetPlayerRoles`.
pub const RVA_PROBE_PLAYER_ROLE_LIST: usize = 0x00EA_9DE7;
/// Probe locking `UPostProcessComponent::BlendWeight` (`+0x560` relative to `IInterface_PostProcessVolume`).
pub const RVA_PROBE_POST_PROCESS_WEIGHT: usize = 0x027D_F9A7;
/// Probe locking `AActor::execSetActorTickEnabled` (`0x2D8729F`: `setne dl; call 0x14266FF00`).
pub const RVA_PROBE_EXEC_SET_ACTOR_TICK_ENABLED: usize = 0x02D8_729F;
/// Probe locking `UParticleSystemComponent::Deactivate` direct call to `DeactivateSystem` (`0x2A85A8C`).
pub const RVA_PROBE_PSC_DEACTIVATE_CALL: usize = 0x02A8_5A8C;
/// Probe locking `USceneComponent::execSetVisibility` (`0x2EC96B6`: `setne r8b; inc r8b; call 0x1428167D0`).
pub const RVA_PROBE_EXEC_SET_VISIBILITY: usize = 0x02EC_96B6;
/// Probe locking `UParticleSystemComponent::Activate` `Template (+0x450)` null-guard (`0x2A7FE6C`).
pub const RVA_PROBE_PSC_ACTIVATE_TEMPLATE: usize = 0x02A7_FE6C;
/// Probe locking `UActorComponent::execActivate` vtable call `[rax + 0x270]` (`0x249739F`).
pub const RVA_PROBE_EXEC_ACTIVATE_SLOT: usize = 0x0249_739F;
/// Probe locking `USceneComponent::K2_SetWorldLocation` direct call to `SetWorldLocation` (`0x280DBC0`).
pub const RVA_PROBE_K2_SET_WORLD_LOCATION_CALL: usize = 0x0280_DBC0;
/// Probe locking `UPrimitiveComponent::CreateDynamicMaterialInstance` call to
/// `UMaterialInstanceDynamic::GetPrivateStaticClass` (`0x2E7F850`) and `ClassPrivate (+0x10)`.
pub const RVA_PROBE_CREATE_MID_CLASS_CHECK: usize = 0x027D_6220;
/// Probe locking `UPrimitiveComponent::execCreateDynamicMaterialInstance` vtable call `[rax+0x588]` (`0x2EB5DA7`).
pub const RVA_PROBE_EXEC_CREATE_MID_SLOT: usize = 0x02EB_5DA7;
/// Probe locking `UMaterialInstanceDynamic::execSetScalarParameterValue` ABI (`xmm2` value, `rdx` `FName`, `call 0x2A1E420`).
pub const RVA_PROBE_EXEC_SET_SCALAR_PARAM_CALL: usize = 0x02E8_26B0;
/// Probe locking `CurrentSanity (+0x1020)`, `CurrentHealth (+0x94C)`, `RealCurrentHealth (+0xDB0)`,
/// and `FakeCurrentHealth (+0xDB4)` inside `ADH_HumanCharacter::OnRep_CurrentHealth` (`0xDDCE8B`).
pub const RVA_PROBE_ONREP_CURRENT_HEALTH: usize = 0x00DD_CE8B;
/// Probe locking `CurrentSanity (+0x1020)`, `CurrentHunger (+0x1008)`, `RealCurrentHunger (+0xDC0)`,
/// and `FakeCurrentHunger (+0xDC4)` inside `ADH_HumanCharacter::OnRep_CurrentHunger` (`0xDDCEDB`).
pub const RVA_PROBE_ONREP_CURRENT_HUNGER: usize = 0x00DD_CEDB;
/// Probe locking `CurrentSanity (+0x1020)`, `CurrentWarmth (+0x1014)`, `RealCurrentWarmth (+0xDB8)`,
/// and `FakeCurrentWarmth (+0xDBC)` inside `ADH_HumanCharacter::OnRep_CurrentWarmth` (`0xDDCF9B`).
pub const RVA_PROBE_ONREP_CURRENT_WARMTH: usize = 0x00DD_CF9B;
/// Probe locking `AActor::Role (+0xF0) == ROLE_Authority (3)` inside `ADH_HumanCharacter::Tick` (`0xDEED52`).
pub const RVA_PROBE_HUMAN_TICK_ACTOR_ROLE: usize = 0x00DE_ED52;
/// Probe locking `USceneComponent::SetWorldRotation(const FQuat&)` 5th-arg `Teleport` forwarding
/// (`[rsp+80h] -> [rsp+28h]`) and `call SetRelativeLocationAndRotation` (`0x2814F40`) at `0x2817046`.
pub const RVA_PROBE_SET_WORLD_ROT_QUAT_CALL_REL: usize = 0x0281_7046;
/// Probe locking `USceneComponent::execSetWorldScale3D` Win64 ABI (`lea rdx, [rsp+30h]` pointer to
/// 12-byte `FVector` and `call SetWorldScale3D 0x2817260`) at `0x2EC971F`.
pub const RVA_PROBE_EXEC_SET_WORLD_SCALE_3D: usize = 0x02EC_971F;
/// Probe locking `UMaterialInstanceDynamic::execSetVectorParameterValue` Win64 ABI
/// (`lea r8, [rsp+30h]` `*const FLinearColor`, `mov rdx, [rsp+58h]` `FName`, `call 0x2A1E9D0`) at `0x2E82A24`.
pub const RVA_PROBE_EXEC_SET_VECTOR_PARAM_CALL: usize = 0x02E8_2A24;
/// Probe locking `ADH_WorldSettings::HeightFog (+0x440)` `TSoftObjectPtr` dereference via
/// `FWeakObjectPtr::Get` (`0x13E6CF0`) inside `UpdateTimeOfDayEffects` (`0xE26230`).
pub const RVA_PROBE_TOD_HEIGHT_FOG_SOFT_PTR: usize = 0x00E2_6230;
/// Probe locking `ADH_GameStateBase::CurrentDirectionalLightColor (+0x378)` write inside
/// `UpdateTimeOfDayEffects` (`0xE26A27`).
pub const RVA_PROBE_TOD_CURRENT_DIR_COLOR: usize = 0x00E2_6A27;
/// Probe locking `AExponentialHeightFog::Component (+0x220)` and direct call to
/// `UExponentialHeightFogComponent::SetFogInscatteringColor` (`0x27EF910`) at `0xE26B53`.
pub const RVA_PROBE_TOD_FOG_INSCATTERING_CALL: usize = 0x00E2_6B53;
/// Probe locking `ADH_GameStateBase::TODMaterialParamCollection (+0x318)`, `"LightColor"` `FName`,
/// and Win64 ABI call to `UKismetMaterialLibrary::SetVectorParameterValue` (`0x29B9FC0`) at `0xE26BF8`.
pub const RVA_PROBE_TOD_MPC_SET_VECTOR_CALL: usize = 0x00E2_6BF8;
/// Probe locking `ADH_GameStateBase::CurrentSkyLightColor (+0x388)` inside `UpdateTimeOfDayEffects` (`0xE26EBB`).
pub const RVA_PROBE_TOD_CURRENT_SKY_COLOR: usize = 0x00E2_6EBB;
/// Probe locking `ADH_GameStateBase::DefaultLightRotation (+0x364..+0x36C)` inside `UpdateTimeOfDayEffects` (`0xE270EC`).
pub const RVA_PROBE_TOD_DEFAULT_LIGHT_ROT: usize = 0x00E2_70EC;
/// Probe locking `AActor::SetActorRotation` (`0x266FE90`) call with `r8b = ETeleportType::None (0)` at `0xE2732D`.
pub const RVA_PROBE_TOD_SET_ACTOR_ROTATION: usize = 0x00E2_732D;

/// Complete list of helper & offset-anchor signatures verified before installing Hell Manifest detours.
pub const HELL_MANIFEST_HELPER_SIGNATURES: &[HelperSignatureSpec] = &[
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::InitAppearance[NullGuard]",
        rva: RVA_HUMAN_INIT_APPEARANCE_GUARD,
        expected: &[0x48, 0x85, 0xD2, 0x0F, 0x84, 0x5D, 0x01, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::InitAppearance[Mesh+0x280]",
        rva: RVA_PROBE_HUMAN_MESH,
        expected: &[0x48, 0x8B, 0x91, 0x80, 0x02, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::OnPhysicsVolumeChanged[bInMainShipVolume=0]",
        rva: RVA_PROBE_CABIN_CLEAR,
        expected: &[0x44, 0x88, 0xBE, 0x44, 0x0E, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::OnPhysicsVolumeChanged[bInMainShipVolume=1]",
        rva: RVA_PROBE_CABIN_SET,
        expected: &[0xC6, 0x86, 0x44, 0x0E, 0x00, 0x00, 0x01],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::OnRep_AvatarOverride[+0xC50]",
        rva: RVA_PROBE_AVATAR_OVERRIDE,
        expected: &[0x48, 0x8B, 0x91, 0x50, 0x0C, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::OnRep_AvatarOverride[LastPS+0xC40]",
        rva: RVA_PROBE_LAST_PLAYER_STATE,
        expected: &[0x48, 0x8B, 0x91, 0x40, 0x0C, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "ADH_GameStateBase::OnSpellCast[ActiveSpells+0x338]",
        rva: RVA_PROBE_ACTIVE_SPELLS,
        expected: &[0x48, 0x8D, 0xB9, 0x38, 0x03, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UDH_GameInstance::GetPlayerRoles[PlayerRoleList+0x3B8]",
        rva: RVA_PROBE_PLAYER_ROLE_LIST,
        expected: &[
            0x48, 0x63, 0xB9, 0xC0, 0x03, 0x00, 0x00, 0x48, 0x8B, 0xB1, 0xB8, 0x03, 0x00, 0x00,
        ],
    },
    HelperSignatureSpec {
        name: "UPostProcessComponent::GetProperties[BlendWeight+0x758]",
        rva: RVA_PROBE_POST_PROCESS_WEIGHT,
        expected: &[
            0x8B, 0x83, 0x5C, 0x05, 0x00, 0x00, 0x89, 0x47, 0x0C, 0x8B, 0x83, 0x60, 0x05, 0x00,
            0x00, 0x89, 0x47, 0x10,
        ],
    },
    HelperSignatureSpec {
        name: "UDH_GameplayStatics::GetDHPlayerCharacter",
        rva: RVA_GET_DH_PLAYER_CHARACTER,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x85, 0xC9, 0x74, 0x36,
        ],
    },
    HelperSignatureSpec {
        name: "UDH_GameplayStatics::GetDHWorldSettings",
        rva: RVA_GET_DH_WORLD_SETTINGS,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xD9, 0x48, 0x85, 0xC9,
        ],
    },
    HelperSignatureSpec {
        name: "UDH_GameInstance::Get",
        rva: RVA_GET_DH_GAME_INSTANCE,
        expected: &[
            0x48, 0x83, 0xEC, 0x28, 0x48, 0x85, 0xC9, 0x74, 0x58, 0x48, 0x8B, 0x01, 0xFF,
        ],
    },
    HelperSignatureSpec {
        name: "UDH_GameplayStatics::SetMeshToAvatar",
        rva: RVA_SET_MESH_TO_AVATAR,
        expected: &[
            0x48, 0x8B, 0xC4, 0x4C, 0x89, 0x40, 0x18, 0x55, 0x53, 0x56, 0x57, 0x48, 0x8D, 0x68,
            0xA1, 0x48,
        ],
    },
    HelperSignatureSpec {
        name: "APlayerState::GetPlayerName",
        rva: RVA_PLAYER_STATE_GET_PLAYER_NAME,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x40, 0x48, 0x89, 0x6C, 0x24, 0x58, 0x48,
        ],
    },
    HelperSignatureSpec {
        name: "FString::FString(const FString&)",
        rva: RVA_FSTRING_COPY_CTOR,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, 0x48, 0x89, 0x74, 0x24, 0x10, 0x57, 0x48, 0x83, 0xEC,
            0x20, 0x33,
        ],
    },
    HelperSignatureSpec {
        name: "FText::ToString",
        rva: RVA_FTEXT_TO_STRING,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xD9, 0xE8, 0x72, 0x6A, 0xFF, 0xFF,
        ],
    },
    HelperSignatureSpec {
        name: "FName::FName(const ANSICHAR*, EFindName)",
        rva: RVA_FNAME_FROM_ANSI,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0x54, 0x24,
            0x20,
        ],
    },
    HelperSignatureSpec {
        name: "ULightComponent::SetLightColor",
        rva: RVA_LIGHT_COMP_SET_COLOR,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xC2, 0x48, 0x8B, 0xD9, 0x48, 0x8B,
            0xC8,
        ],
    },
    HelperSignatureSpec {
        name: "ULightComponent::SetIntensity",
        rva: RVA_LIGHT_COMP_SET_INTENSITY,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x0F, 0x29, 0x74, 0x24, 0x20, 0x48, 0x8B, 0xD9,
            0x0F,
        ],
    },
    HelperSignatureSpec {
        name: "USkyLightComponent::SetLightColor",
        rva: RVA_SKY_LIGHT_COMP_SET_COLOR,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8B, 0xC2, 0x48, 0x8B, 0xD9, 0x48, 0x8B,
            0xC8,
        ],
    },
    HelperSignatureSpec {
        name: "USkyLightComponent::SetIntensity",
        rva: RVA_SKY_LIGHT_COMP_SET_INTENSITY,
        expected: &[
            0x40, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x0F, 0x29, 0x74, 0x24, 0x20, 0x48, 0x8B, 0xD9,
            0x0F,
        ],
    },
    HelperSignatureSpec {
        name: "UMeshComponent::SetMaterial",
        rva: RVA_MESH_COMP_SET_MATERIAL,
        expected: &[
            0x85, 0xD2, 0x0F, 0x88, 0xF6, 0x00, 0x00, 0x00, 0x53, 0x55, 0x56, 0x48, 0x83, 0xEC,
            0x20,
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInterface::GetPrivateStaticClass",
        rva: RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UMaterialInstanceDynamic::GetPrivateStaticClass",
        rva: RVA_MID_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0x8F, 0x96, 0xE0, 0x01, // mov rax, [0x144C88EE8]
        ],
    },
    HelperSignatureSpec {
        name: "UPrimitiveComponent::CreateDynamicMaterialInstance",
        rva: RVA_PRIMITIVE_COMP_CREATE_MID,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, // mov [rsp+8], rbx
            0x48, 0x89, 0x6C, 0x24, 0x10, // mov [rsp+10h], rbp
            0x48, 0x89, 0x74, 0x24, 0x18, // mov [rsp+18h], rsi
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x49, 0x8B, 0xD9, // mov rbx, r9 (OptionalName)
            0x8B, 0xEA, // mov ebp, edx (ElementIndex)
            0x48, 0x8B, 0xF1, // mov rsi, rcx (this)
            0x4D, 0x85, 0xC0, // test r8, r8 (SourceMaterial)
            0x74, 0x09, // je +9
            0x48, 0x8B, 0x01, // mov rax, [rcx]
            0xFF, 0x90, 0x68, 0x05, 0x00, 0x00, // call [rax+568h] (SetMaterial)
            0x48, 0x8B, 0x06, // mov rax, [rsi]
            0x8B, 0xD5, // mov edx, ebp
            0x48, 0x8B, 0xCE, // mov rcx, rsi
            0xFF, 0x90, 0x60, 0x05, 0x00, 0x00, // call [rax+560h] (GetMaterial)
        ],
    },
    HelperSignatureSpec {
        name: "UPrimitiveComponent::CreateDynamicMaterialInstance[MIDClass+ClassPrivate]",
        rva: RVA_PROBE_CREATE_MID_CLASS_CHECK,
        expected: &[
            0xE8, 0x2B, 0x96, 0x6A,
            0x00, // call UMaterialInstanceDynamic::GetPrivateStaticClass (0x2E7F850)
            0x48, 0x8B, 0x57, 0x10, // mov rdx, [rdi+10h] (UObject::ClassPrivate)
        ],
    },
    HelperSignatureSpec {
        name: "UPrimitiveComponent::execCreateDynamicMaterialInstance[slot+0x588]",
        rva: RVA_PROBE_EXEC_CREATE_MID_SLOT,
        expected: &[
            0x48, 0x8B, 0x06, // mov rax, [rsi]
            0xFF, 0x90, 0x88, 0x05, 0x00, 0x00, // call [rax+588h]
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::GetMaterial",
        rva: RVA_PSC_GET_MATERIAL,
        expected: &[
            0x85, 0xD2, // test edx, edx
            0x78, 0x1B, // js +1Bh
            0x3B, 0x91, 0x60, 0x04, 0x00, 0x00, // cmp edx, [rcx+460h] (EmitterMaterials.Num)
            0x7D, 0x13, // jge +13h
            0x48, 0x8B, 0x81, 0x58, 0x04, 0x00,
            0x00, // mov rax, [rcx+458h] (EmitterMaterials.Data)
            0x4C, 0x63, 0xC2, // movsxd r8, edx
            0x4A, 0x8B, 0x04, 0xC0, // mov rax, [rax+r8*8]
            0x48, 0x85, 0xC0, // test rax, rax
            0x75, 0x47, // jne +47h
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::SetMaterial",
        rva: RVA_PSC_SET_MATERIAL,
        expected: &[
            0x40, 0x53, // push rbx
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
            0x48, 0x83, 0xB9, 0x90, 0x06, 0x00, 0x00, 0x00, // cmp qword ptr [rcx+690h], 0
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0x4C, 0x89, 0x7C, 0x24, 0x20, // mov [rsp+20h], r15
            0x4D, 0x8B, 0xF8, // mov r15, r8
            0x48, 0x63, 0xFA, // movsxd rdi, edx
            0x74, 0x0A, // je +0Ah
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInstanceDynamic::SetScalarParameterValue",
        rva: RVA_MID_SET_SCALAR_PARAM,
        expected: &[
            0x48, 0x83, 0xEC, 0x38, // sub rsp, 38h
            0x48, 0x89, 0x54, 0x24, 0x20, // mov [rsp+20h], rdx (FName)
            0x48, 0x8D, 0x54, 0x24, 0x20, // lea rdx, [rsp+20h]
            0xC6, 0x44, 0x24, 0x28, 0x02, // mov byte ptr [rsp+28h], 2 (GlobalParameter)
            0xC7, 0x44, 0x24, 0x2C, 0xFF, 0xFF, 0xFF, 0xFF, // mov dword ptr [rsp+2Ch], -1
            0xE8, 0x20, 0x00, 0x00, 0x00, // call SetScalarParameterValueInternal (0x2A1E460)
            0x48, 0x83, 0xC4, 0x38, // add rsp, 38h
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInstanceDynamic::execSetScalarParameterValue[ABI+call]",
        rva: RVA_PROBE_EXEC_SET_SCALAR_PARAM_CALL,
        expected: &[
            0xF3, 0x0F, 0x10, 0x54, 0x24, 0x38, // movss xmm2, [rsp+38h] (Value)
            0x48, 0x85, 0xC0, // test rax, rax
            0x48, 0x8B, 0x54, 0x24, 0x48, // mov rdx, [rsp+48h] (ParameterName)
            0x40, 0x0F, 0x95, 0xC7, // setne dil
            0x48, 0x03, 0xF8, // add rdi, rax
            0x48, 0x89, 0x7B, 0x20, // mov [rbx+20h], rdi
            0xE8, 0x52, 0xBD, 0xB9, 0xFF, // call SetScalarParameterValue (0x2A1E420)
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInstance::GetMaterial[Parent+0xD0]",
        rva: RVA_MATERIAL_INSTANCE_GET_MATERIAL,
        expected: &[
            0x48, 0x8B, 0x89, 0xD0, 0x00, 0x00, 0x00, // mov rcx, [rcx+0D0h] (Parent)
            0x48, 0x85, 0xC9, // test rcx, rcx
            0x74, 0x0A, // je +0Ah
            0x48, 0x8B, 0x01, // mov rax, [rcx]
            0x48, // rex.w ...
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInstanceDynamic::SetVectorParameterValue",
        rva: RVA_MID_SET_VECTOR_PARAM,
        expected: &[
            0x48, 0x83, 0xEC, 0x48, // sub rsp, 48h
            0x41, 0x0F, 0x10, 0x00, // movups xmm0, xmmword ptr [r8] (*const FLinearColor)
            0x48, 0x89, 0x54, 0x24, 0x20, // mov qword ptr [rsp+20h], rdx (FName)
            0x4C, 0x8D, 0x44, 0x24, 0x30, // lea r8, [rsp+30h]
            0x48, 0x8D, 0x54, 0x24, 0x20, // lea rdx, [rsp+20h]
            0xC6, 0x44, 0x24, 0x28, 0x02, // mov byte ptr [rsp+28h], 2 (GlobalParameter)
            0x0F, 0x29, 0x44, 0x24, 0x30, // movaps xmmword ptr [rsp+30h], xmm0
            0xC7, 0x44, 0x24, 0x2C, 0xFF, 0xFF, 0xFF, 0xFF, // mov dword ptr [rsp+2Ch], -1
            0xE8, 0x32, 0x00, 0x00, 0x00, // call SetVectorParameterValueInternal (0x2A1EA30)
            0x48, 0x83, 0xC4, 0x48, // add rsp, 48h
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInstanceDynamic::execSetVectorParameterValue[ABI+call]",
        rva: RVA_PROBE_EXEC_SET_VECTOR_PARAM_CALL,
        expected: &[
            0x4C, 0x8D, 0x44, 0x24, 0x30, // lea r8, [rsp+30h] (*const FLinearColor)
            0x0F, 0x10, 0x44, 0x24, 0x20, // movups xmm0, xmmword ptr [rsp+20h]
            0x48, 0x8B, 0x54, 0x24, 0x58, // mov rdx, qword ptr [rsp+58h] (FName)
            0x48, 0x85, 0xC0, // test rax, rax
            0x48, 0x8B, 0xCE, // mov rcx, rsi
            0x40, 0x0F, 0x95, 0xC7, // setne dil
            0x66, 0x0F, 0x7F, 0x44, 0x24, 0x30, // movdqa xmmword ptr [rsp+30h], xmm0
            0x48, 0x03, 0xF8, // add rdi, rax
            0x48, 0x89, 0x7B, 0x20, // mov qword ptr [rbx+20h], rdi
            0xE8, 0x81, 0xBF, 0xB9, 0xFF, // call SetVectorParameterValue (0x2A1E9D0)
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInstanceDynamic::ClearParameterValues",
        rva: RVA_MID_CLEAR_PARAM_VALUES,
        expected: &[0xB2, 0x01, 0xE9, 0x09, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UPostProcessComponent::GetPrivateStaticClass",
        rva: RVA_UPOST_PROCESS_COMP_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "FWeakObjectPtr::operator=(const UObject*)",
        rva: RVA_WEAK_OBJECT_PTR_ASSIGN,
        expected: &[
            0x40, 0x53, // push rbx
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0x48, 0x85, 0xD2, // test rdx, rdx
            0x74, 0x1A, // je +1Ah
            0x8B, 0x52, 0x0C, // mov edx, dword ptr [rdx+0Ch]
            0x89, 0x11, // mov dword ptr [rcx], edx
        ],
    },
    HelperSignatureSpec {
        name: "AActor::K2_GetComponentsByClass",
        rva: RVA_ACTOR_GET_COMPONENTS_BY_CLASS,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, 0x48, 0x89, 0x6C, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24,
            0x18, 0x57,
        ],
    },
    HelperSignatureSpec {
        name: "AActor::SetActorTickEnabled",
        rva: RVA_ACTOR_SET_TICK_ENABLED,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0xF6, 0x41, 0x32, 0x02, // test byte ptr [rcx+32h], 2
            0x0F, 0xB6, 0xFA, // movzx edi, dl
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0x74, 0x1B, // je +1Bh
        ],
    },
    HelperSignatureSpec {
        name: "AActor::execSetActorTickEnabled[call]",
        rva: RVA_PROBE_EXEC_SET_ACTOR_TICK_ENABLED,
        expected: &[
            0x0F, 0x95, 0xC2, // setne dl
            0xE8, 0x59, 0x8C, 0x8E, 0xFF, // call AActor::SetActorTickEnabled (0x266FF00)
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::GetPrivateStaticClass",
        rva: RVA_UPARTICLE_SYSTEM_COMP_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0xBF, 0x3B, 0xDF, 0x01, // mov rax, [0x144C8A7D0]
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::Deactivate",
        rva: RVA_PSC_DEACTIVATE,
        expected: &[
            0x40, 0x53, // push rbx
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x48, 0x8B, 0x01, // mov rax, qword ptr [rcx]
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0xFF, 0x90, 0xC0, 0x02, 0x00, 0x00, // call qword ptr [rax+2C0h] (ShouldActivate)
            0x84, 0xC0, // test al, al
            0x75, 0x3B, // jne +3Bh
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::Deactivate[call DeactivateSystem]",
        rva: RVA_PROBE_PSC_DEACTIVATE_CALL,
        expected: &[
            0x48, 0x8B, 0xCB, // mov rcx, rbx
            0xE8, 0x4C, 0x00, 0x00, 0x00, // call DeactivateSystem (0x2A85AE0)
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::DeactivateSystem",
        rva: RVA_PSC_DEACTIVATE_SYSTEM,
        expected: &[
            0x40, 0x53, // push rbx
            0x41, 0x54, // push r12
            0x41, 0x55, // push r13
            0x48, 0x83, 0xEC, 0x70, // sub rsp, 70h
            0x45, 0x33, 0xE4, // xor r12d, r12d
            0x48, 0x8B, 0xD9, // mov rbx, rcx
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::KillParticlesForced",
        rva: RVA_PSC_KILL_PARTICLES_FORCED,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
            0x56, // push rsi
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x48, 0x83, 0xB9, 0x90, 0x06, 0x00, 0x00, 0x00, // cmp qword ptr [rcx+690h], 0
            0x48, 0x8B, 0xF1, // mov rsi, rcx
            0x74, 0x0A, // je +0Ah
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::SetVisibility",
        rva: RVA_SCENE_COMP_SET_VISIBILITY,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x18, // mov qword ptr [rsp+18h], rbx
            0x48, 0x89, 0x74, 0x24, 0x20, // mov qword ptr [rsp+20h], rsi
            0x55, // push rbp
            0x57, // push rdi
            0x41, 0x56, // push r14
            0x48, 0x8D, 0x6C, 0x24, 0xB9, // lea rbp, [rsp-47h]
            0x48, 0x81, 0xEC, 0x00, 0x01, 0x00, 0x00, // sub rsp, 100h
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::execSetVisibility[EVisibilityPropagation+call]",
        rva: RVA_PROBE_EXEC_SET_VISIBILITY,
        expected: &[
            0x41, 0x0F, 0x95, 0xC0, // setne r8b
            0x41, 0xFE, 0xC0, // inc r8b (DirtyOnly=1 / Propagate=2)
            0xE8, 0x0E, 0xD1, 0x94, 0xFF, // call USceneComponent::SetVisibility (0x28167D0)
        ],
    },
    HelperSignatureSpec {
        name: "AGameStateBase::GetServerWorldTimeSeconds[+0x598,+0x250]",
        rva: RVA_GS_GET_SERVER_WORLD_TIME_SECONDS,
        expected: &[
            0x40, 0x53, // push rbx
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x48, 0x8B, 0x01, // mov rax, qword ptr [rcx]
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0xFF, 0x90, 0x58, 0x01, 0x00, 0x00, // call qword ptr [rax+158h] (GetWorld)
            0x48, 0x85, 0xC0, // test rax, rax
            0x74, 0x16, // je +16h
            0xF3, 0x0F, 0x10, 0x80, 0x98, 0x05, 0x00, 0x00, // movss xmm0, [rax+598h]
            0xF3, 0x0F, 0x58, 0x83, 0x50, 0x02, 0x00, 0x00, // addss xmm0, [rbx+250h]
            0x48, 0x83, 0xC4, 0x20, // add rsp, 20h
            0x5B, // pop rbx
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::Activate",
        rva: RVA_PSC_ACTIVATE,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x40, // sub rsp, 40h
            0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00, // mov rax, gs:[58h]
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::Activate[Template+0x450]",
        rva: RVA_PROBE_PSC_ACTIVATE_TEMPLATE,
        expected: &[
            0x48, 0x83, 0xBB, 0x50, 0x04, 0x00, 0x00, 0x00, // cmp qword ptr [rbx+450h], 0
            0x0F, 0x84, 0x90, 0x00, 0x00, 0x00, // je +90h
        ],
    },
    HelperSignatureSpec {
        name: "UActorComponent::execActivate[slot+0x270]",
        rva: RVA_PROBE_EXEC_ACTIVATE_SLOT,
        expected: &[
            0x48, 0x8B, 0x06, // mov rax, qword ptr [rsi]
            0x0F, 0x95, 0xC2, // setne dl
            0xFF, 0x90, 0x70, 0x02, 0x00, 0x00, // call qword ptr [rax+270h] (Activate)
        ],
    },
    HelperSignatureSpec {
        name: "UDH_GameplayStatics::GetLocalViewPosition",
        rva: RVA_GET_LOCAL_VIEW_POSITION,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x48, 0x8B, 0xFA, // mov rdi, rdx
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0x48, 0x85, 0xD2, // test rdx, rdx
            0x74, 0x31, // je +31h
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::SetWorldLocation",
        rva: RVA_SCENE_COMP_SET_WORLD_LOCATION,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x53, // push rbx
            0x55, // push rbp
            0x56, // push rsi
            0x48, 0x81, 0xEC, 0xF0, 0x00, 0x00, 0x00, // sub rsp, 0F0h
            0x41, 0x0F, 0x29, 0x73, 0xC8, // movaps xmmword ptr [r11-38h], xmm6
            0x41, 0x0F, 0x29, // movaps ...
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::K2_SetWorldLocation[call SetWorldLocation]",
        rva: RVA_PROBE_K2_SET_WORLD_LOCATION_CALL,
        expected: &[
            0xE8, 0xFB, 0x8D, 0x00,
            0x00, // call USceneComponent::SetWorldLocation (0x28169C0)
            0x48, 0x83, 0xC4, 0x48, // add rsp, 48h
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::SetCurrentHealth[+0xE10,+0x94C]",
        rva: RVA_HUMAN_SET_CURRENT_HEALTH,
        expected: &[
            0x80, 0xB9, 0x10, 0x0E, 0x00, 0x00, 0x00, // cmp byte ptr [rcx+0E10h], 0
            0x74, 0x0A, // je +0Ah
            0xF3, 0x0F, 0x10, 0x81, 0x04, 0x10, 0x00, 0x00, // movss xmm0, [rcx+1004h]
            0xEB, 0x08, // jmp +8
            0xF3, 0x0F, 0x10, 0x81, 0x00, 0x10, 0x00, 0x00, // movss xmm0, [rcx+1000h]
            0xF3, 0x0F, 0x5F, 0xC1, // maxss xmm0, xmm1
            0x0F, 0x57, 0xC9, // xorps xmm1, xmm1
            0xF3, 0x0F, 0x11, 0x81, 0x4C, 0x09, 0x00, 0x00, // movss [rcx+94Ch], xmm0
        ],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::SetCurrentHunger[+0x1008]",
        rva: RVA_HUMAN_SET_CURRENT_HUNGER,
        expected: &[
            0x0F, 0x2E, 0x89, 0x08, 0x10, 0x00, 0x00, // ucomiss xmm1, [rcx+1008h]
            0x74, 0x1C, // je +1Ch
            0x0F, 0x57, 0xC0, // xorps xmm0, xmm0
            0x0F, 0x2F, 0xC8, // comiss xmm1, xmm0
            0x72, 0x0C, // jb +0Ch
            0xF3, 0x0F, 0x10, 0x81, 0x10, 0x10, 0x00, 0x00, // movss xmm0, [rcx+1010h]
            0xF3, 0x0F, 0x5D, 0xC1, // minss xmm0, xmm1
            0xF3, 0x0F, 0x11, 0x81, 0x08, 0x10, 0x00, 0x00, // movss [rcx+1008h], xmm0
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::SetCurrentWarmth[+0x1014]",
        rva: RVA_HUMAN_SET_CURRENT_WARMTH,
        expected: &[
            0x0F, 0x2E, 0x89, 0x14, 0x10, 0x00, 0x00, // ucomiss xmm1, [rcx+1014h]
            0x74, 0x14, // je +14h
            0xF3, 0x0F, 0x10, 0x81, 0x18, 0x10, 0x00, 0x00, // movss xmm0, [rcx+1018h]
            0xF3, 0x0F, 0x5F, 0xC1, // maxss xmm0, xmm1
            0xF3, 0x0F, 0x11, 0x81, 0x14, 0x10, 0x00, 0x00, // movss [rcx+1014h], xmm0
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::OnRep_CurrentHealth[Sanity/Health/Real/Fake]",
        rva: RVA_PROBE_ONREP_CURRENT_HEALTH,
        expected: &[
            0x0F, 0x2F, 0x83, 0x20, 0x10, 0x00, 0x00, // comiss xmm0, [rbx+1020h]
            0x8B, 0x83, 0x4C, 0x09, 0x00, 0x00, // mov eax, [rbx+94Ch]
            0x89, 0x83, 0xB0, 0x0D, 0x00, 0x00, // mov [rbx+0DB0h], eax
            0x76, 0x1A, // jbe +1Ah
            0x48, 0x8B, 0x03, // mov rax, [rbx]
            0x48, 0x8B, 0xCB, // mov rcx, rbx
            0xF3, 0x0F, 0x10, 0x8B, 0xB4, 0x0D, 0x00, 0x00, // movss xmm1, [rbx+0DB4h]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::OnRep_CurrentHunger[Sanity/Hunger/Real/Fake]",
        rva: RVA_PROBE_ONREP_CURRENT_HUNGER,
        expected: &[
            0x0F, 0x2F, 0x83, 0x20, 0x10, 0x00, 0x00, // comiss xmm0, [rbx+1020h]
            0xF3, 0x0F, 0x10, 0x93, 0x08, 0x10, 0x00, 0x00, // movss xmm2, [rbx+1008h]
            0xF3, 0x0F, 0x11, 0x93, 0xC0, 0x0D, 0x00, 0x00, // movss [rbx+0DC0h], xmm2
            0x76, 0x29, // jbe +29h
            0xF3, 0x0F, 0x10, 0x8B, 0xC4, 0x0D, 0x00, 0x00, // movss xmm1, [rbx+0DC4h]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::OnRep_CurrentWarmth[Sanity/Warmth/Real/Fake]",
        rva: RVA_PROBE_ONREP_CURRENT_WARMTH,
        expected: &[
            0x0F, 0x2F, 0x83, 0x20, 0x10, 0x00, 0x00, // comiss xmm0, [rbx+1020h]
            0xF3, 0x0F, 0x10, 0x93, 0x14, 0x10, 0x00, 0x00, // movss xmm2, [rbx+1014h]
            0xF3, 0x0F, 0x11, 0x93, 0xB8, 0x0D, 0x00, 0x00, // movss [rbx+0DB8h], xmm2
            0x76, 0x21, // jbe +21h
            0xF3, 0x0F, 0x10, 0x8B, 0xBC, 0x0D, 0x00, 0x00, // movss xmm1, [rbx+0DBCh]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_HumanCharacter::Tick[Actor::Role+0xF0==ROLE_Authority]",
        rva: RVA_PROBE_HUMAN_TICK_ACTOR_ROLE,
        expected: &[
            0x80, 0xBF, 0xF0, 0x00, 0x00, 0x00, 0x03, // cmp byte ptr [rdi+0F0h], 3
        ],
    },
    HelperSignatureSpec {
        name: "UStaticMeshComponent::GetPrivateStaticClass",
        rva: RVA_USTATIC_MESH_COMP_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0x27, 0xE1, 0xD9, 0x01, // mov rax, [0x144C8EFA8]
            0x48, 0x85, 0xC0, // test rax, rax
        ],
    },
    HelperSignatureSpec {
        name: "UStaticMeshComponent::GetMaterial",
        rva: RVA_STATIC_MESH_COMP_GET_MATERIAL,
        expected: &[
            0x85, 0xD2, // test edx, edx
            0x78, 0x1B, // js +1Bh
            0x3B, 0x91, 0x58, 0x04, 0x00, 0x00, // cmp edx, [rcx+458h] (OverrideMaterials.Num)
            0x7D, 0x13, // jge +13h
            0x48, 0x8B, 0x81, 0x50, 0x04, 0x00,
            0x00, // mov rax, [rcx+450h] (OverrideMaterials.Data)
            0x4C, 0x63, 0xC2, // movsxd r8, edx
            0x4A, 0x8B, 0x04, 0xC0, // mov rax, [rax+r8*8]
            0x48, 0x85, 0xC0, // test rax, rax
            0x75, 0x12, // jne +12h
            0x48, 0x8B, 0x89, 0x88, 0x04, 0x00, 0x00, // mov rcx, [rcx+488h] (StaticMesh)
            0x48, 0x85, 0xC9, // test rcx, rcx
            0x0F, 0x85, 0x11, 0x17, 0x46, 0x00, // jne UStaticMesh::GetMaterial
            0x33, 0xC0, // xor eax, eax
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::SetWorldRotation(FQuat)",
        rva: RVA_SCENE_COMP_SET_WORLD_ROTATION_QUAT,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
            0x48, 0x89, 0x74, 0x24, 0x10, // mov qword ptr [rsp+10h], rsi
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x50, // sub rsp, 50h
            0x41, 0x0F, 0xB6, 0xF8, // movzx edi, r8b (bSweep)
            0x49, 0x8B, 0xD9, // mov rbx, r9 (OutSweepHitResult)
            0x4C, 0x8B, 0xC2, // mov r8, rdx (const FQuat* NewRotation)
            0x48, 0x8B, 0xF1, // mov rsi, rcx (this)
            0x48, 0x8D, 0x54, 0x24, 0x40, // lea rdx, [rsp+40h]
            0xE8, 0x3A, 0x21, 0xFF, 0xFF, // call GetRelativeRotationFromWorld (0x2809160)
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::SetWorldRotation(FQuat)[Teleport+RelCall]",
        rva: RVA_PROBE_SET_WORLD_ROT_QUAT_CALL_REL,
        expected: &[
            0x0F, 0xB6, 0x84, 0x24, 0x80, 0x00, 0x00,
            0x00, // movzx eax, byte ptr [rsp+80h] (Teleport)
            0x48, 0x8B, 0xCE, // mov rcx, rsi
            0x88, 0x44, 0x24, 0x28, // mov byte ptr [rsp+28h], al
            0x48, 0x89, 0x5C, 0x24, 0x20, // mov qword ptr [rsp+20h], rbx
            0xF2, 0x0F, 0x11, 0x44, 0x24, 0x30, // movsd mmword ptr [rsp+30h], xmm0
            0xE8, 0xDB, 0xDE, 0xFF, 0xFF, // call SetRelativeLocationAndRotation (0x2814F40)
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::SetWorldScale3D",
        rva: RVA_SCENE_COMP_SET_WORLD_SCALE_3D,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x18, // mov qword ptr [rsp+18h], rbx
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x70, // sub rsp, 70h
            0x48, 0x8B, 0x05, 0xC7, 0x96, 0x24, 0x02, // mov rax, [__security_cookie]
            0x48, 0x33, 0xC4, // xor rax, rsp
            0x48, 0x89, 0x44, 0x24, 0x60, // mov qword ptr [rsp+60h], rax
            0xF2, 0x0F, 0x10, 0x02, // movsd xmm0, mmword ptr [rdx] (NewScale.XY)
            0x48, 0x8B, 0xD9, // mov rbx, rcx (this)
            0x48, 0x8B, 0x89, 0xC0, 0x00, 0x00, 0x00, // mov rcx, [rcx+0C0h] (AttachParent)
            0x48, 0x8B, 0xFA, // mov rdi, rdx (const FVector* NewScale)
            0x8B, 0x42, 0x08, // mov eax, dword ptr [rdx+8] (NewScale.Z)
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::execSetWorldScale3D[ABI+call]",
        rva: RVA_PROBE_EXEC_SET_WORLD_SCALE_3D,
        expected: &[
            0x48, 0x8D, 0x54, 0x24, 0x30, // lea rdx, [rsp+30h] (*const FVector)
            0xF2, 0x0F, 0x10, 0x44, 0x24, 0x20, // movsd xmm0, mmword ptr [rsp+20h]
            0x33, 0xC9, // xor ecx, ecx
            0x48, 0x85, 0xC0, // test rax, rax
            0xF2, 0x0F, 0x11, 0x44, 0x24, 0x30, // movsd mmword ptr [rsp+30h], xmm0
            0x0F, 0x95, 0xC1, // setne cl
            0x48, 0x03, 0xC8, // add rcx, rax
            0x8B, 0x44, 0x24, 0x28, // mov eax, dword ptr [rsp+28h]
            0x48, 0x89, 0x4B, 0x20, // mov qword ptr [rbx+20h], rcx
            0x48, 0x8B, 0xCF, // mov rcx, rdi
            0x89, 0x44, 0x24, 0x38, // mov dword ptr [rsp+38h], eax
            0xE8, 0x11, 0xDB, 0x94, 0xFF, // call SetWorldScale3D (0x2817260)
        ],
    },
    HelperSignatureSpec {
        name: "AActor::SetActorRotation",
        rva: RVA_ACTOR_SET_ACTOR_ROTATION,
        expected: &[
            0x48, 0x83, 0xEC, 0x48, // sub rsp, 48h
            0x48, 0x8B, 0x89, 0x30, 0x01, 0x00, 0x00, // mov rcx, [rcx+130h] (RootComponent)
            0x48, 0x85, 0xC9, // test rcx, rcx
            0x74, 0x27, // je +27h
            0x44, 0x88, 0x44, 0x24, 0x30, // mov [rsp+30h], r8b (ETeleportType)
            0x33, 0xC0, // xor eax, eax
            0x4C, 0x8B, 0xC2, // mov r8, rdx (const FRotator*)
            0x89, 0x44, 0x24, 0x28, // mov [rsp+28h], eax
            0x48, 0x8D, 0x15, 0xBB, 0x31, 0x47, 0x02, // lea rdx, [FVector::ZeroVector]
            0x48, 0x89, 0x44, 0x24, 0x20, // mov [rsp+20h], rax
            0x41, 0xB1, 0x01, // mov r9b, 1
            0xE8, 0xAE, 0xE2, 0x19, 0x00, // call USceneComponent::MoveComponent (0x280E170)
        ],
    },
    HelperSignatureSpec {
        name: "UExponentialHeightFogComponent::SetFogInscatteringColor",
        rva: RVA_FOG_COMP_SET_INSCATTERING_COLOR,
        expected: &[
            0xF3, 0x0F, 0x10, 0x02, // movss xmm0, [rdx]
            0x0F, 0x2E, 0x81, 0x0C, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+20Ch]
            0x75, 0x2A, // jne +2Ah
            0xF3, 0x0F, 0x10, 0x42, 0x04, // movss xmm0, [rdx+4]
            0x0F, 0x2E, 0x81, 0x10, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+210h]
            0x75, 0x1C, // jne +1Ch
            0xF3, 0x0F, 0x10, 0x42, 0x08, // movss xmm0, [rdx+8]
            0x0F, 0x2E, 0x81, 0x14, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+214h]
            0x75, 0x0E, // jne +0Eh
            0xF3, 0x0F, 0x10, 0x42, 0x0C, // movss xmm0, [rdx+0Ch]
            0x0F, 0x2E, 0x81, 0x18, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+218h]
            0x74, 0x0F, // je +0Fh
            0x0F, 0x10, 0x02, // movups xmm0, [rdx]
            0x0F, 0x11, 0x81, 0x0C, 0x02, 0x00, 0x00, // movups [rcx+20Ch], xmm0
            0xE9, 0xDA, 0x34, 0xFA, 0xFF, // jmp MarkRenderStateDirty (0x2792E30)
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "UExponentialHeightFogComponent::SetDirectionalInscatteringColor",
        rva: RVA_FOG_COMP_SET_DIR_INSCATTERING_COLOR,
        expected: &[
            0xF3, 0x0F, 0x10, 0x02, // movss xmm0, [rdx]
            0x0F, 0x2E, 0x81, 0x4C, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+24Ch]
            0x75, 0x2A, // jne +2Ah
            0xF3, 0x0F, 0x10, 0x42, 0x04, // movss xmm0, [rdx+4]
            0x0F, 0x2E, 0x81, 0x50, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+250h]
            0x75, 0x1C, // jne +1Ch
            0xF3, 0x0F, 0x10, 0x42, 0x08, // movss xmm0, [rdx+8]
            0x0F, 0x2E, 0x81, 0x54, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+254h]
            0x75, 0x0E, // jne +0Eh
            0xF3, 0x0F, 0x10, 0x42, 0x0C, // movss xmm0, [rdx+0Ch]
            0x0F, 0x2E, 0x81, 0x58, 0x02, 0x00, 0x00, // ucomiss xmm0, [rcx+258h]
            0x74, 0x0F, // je +0Fh
            0x0F, 0x10, 0x02, // movups xmm0, [rdx]
            0x0F, 0x11, 0x81, 0x4C, 0x02, 0x00, 0x00, // movups [rcx+24Ch], xmm0
            0xE9, 0x6A, 0x38, 0xFA, 0xFF, // jmp MarkRenderStateDirty (0x2792E30)
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "UKismetMaterialLibrary::SetVectorParameterValue",
        rva: RVA_KISMET_MAT_SET_VECTOR_PARAM,
        expected: &[
            0x48, 0x85, 0xD2, // test rdx, rdx (Collection)
            0x0F, 0x84, 0x37, 0x08, 0x00, 0x00, // je +837h
            0x4C, 0x89, 0x44, 0x24, 0x18, // mov [rsp+18h], r8 (FName)
            0x55, // push rbp
            0x53, // push rbx
            0x57, // push rdi
            0x48, 0x8D, 0xAC, 0x24, 0x70, 0xFE, 0xFF, 0xFF, // lea rbp, [rsp-190h]
        ],
    },
    HelperSignatureSpec {
        name: "UpdateTimeOfDayEffects[WorldSettings::HeightFog+0x440->WeakGet]",
        rva: RVA_PROBE_TOD_HEIGHT_FOG_SOFT_PTR,
        expected: &[
            0x4D, 0x8D, 0xB5, 0x40, 0x04, 0x00, 0x00, // lea r14, [r13+440h]
            0x49, 0x8B, 0xCE, // mov rcx, r14
            0xF3, 0x44, 0x0F, 0x10, 0x90, 0x98, 0x05, 0x00, 0x00, // movss xmm10, [rax+598h]
            0xE8, 0xA8, 0x0A, 0x5C, 0x00, // call FWeakObjectPtr::Get (0x13E6CF0)
        ],
    },
    HelperSignatureSpec {
        name: "UpdateTimeOfDayEffects[CurrentDirectionalLightColor+0x378]",
        rva: RVA_PROBE_TOD_CURRENT_DIR_COLOR,
        expected: &[
            0x41, 0x0F, 0x11, 0x87, 0x78, 0x03, 0x00, 0x00, // movups [r15+378h], xmm0
        ],
    },
    HelperSignatureSpec {
        name: "UpdateTimeOfDayEffects[FogComp+0x220+SetFogInscatteringColor]",
        rva: RVA_PROBE_TOD_FOG_INSCATTERING_CALL,
        expected: &[
            0x48, 0x8B, 0x8B, 0x20, 0x02, 0x00, 0x00, // mov rcx, [rbx+220h]
            0x48, 0x8D, 0x55, 0x10, // lea rdx, [rbp+10h]
            0xE8, 0xAD, 0x8D, 0x9C, 0x01, // call SetFogInscatteringColor (0x27EF910)
        ],
    },
    HelperSignatureSpec {
        name: "UpdateTimeOfDayEffects[MPC_TOD+0x318+SetVectorParameterValue]",
        rva: RVA_PROBE_TOD_MPC_SET_VECTOR_CALL,
        expected: &[
            0x49, 0x83, 0xBF, 0x18, 0x03, 0x00, 0x00, 0x00, // cmp qword ptr [r15+318h], 0
            0x74, 0x2C, // je +2Ch
            0x41, 0xB8, 0x01, 0x00, 0x00, 0x00, // mov r8d, 1
            0x48, 0x8D, 0x15, 0xC1, 0xBF, 0xA3, 0x02, // lea rdx, ["LightColor"]
            0x48, 0x8D, 0x4D, 0xD0, // lea rcx, [rbp-30h]
            0xE8, 0x18, 0x9B, 0x3A, 0x00, // call FName::FName (0x11D0730)
            0x49, 0x8B, 0x97, 0x18, 0x03, 0x00, 0x00, // mov rdx, [r15+318h]
            0x4C, 0x8D, 0x4D, 0x90, // lea r9, [rbp-70h]
            0x49, 0x8B, 0xCF, // mov rcx, r15
            0x4C, 0x8B, 0x00, // mov r8, [rax]
            0xE8, 0x92, 0x33, 0xB9, 0x01, // call SetVectorParameterValue (0x29B9FC0)
        ],
    },
    HelperSignatureSpec {
        name: "UpdateTimeOfDayEffects[CurrentSkyLightColor+0x388]",
        rva: RVA_PROBE_TOD_CURRENT_SKY_COLOR,
        expected: &[
            0x4D, 0x8D, 0xA7, 0x88, 0x03, 0x00, 0x00, // lea r12, [r15+388h]
        ],
    },
    HelperSignatureSpec {
        name: "UpdateTimeOfDayEffects[DefaultLightRotation+0x364..+0x36C]",
        rva: RVA_PROBE_TOD_DEFAULT_LIGHT_ROT,
        expected: &[
            0xF2, 0x41, 0x0F, 0x10, 0x87, 0x64, 0x03, 0x00, 0x00, // movsd xmm0, [r15+364h]
            0x49, 0x8B, 0x87, 0x08, 0x03, 0x00, 0x00, // mov rax, [r15+308h]
            0xF2, 0x0F, 0x11, 0x44, 0x24, 0x30, // movsd [rsp+30h], xmm0
            0x41, 0x8B, 0x97, 0x6C, 0x03, 0x00, 0x00, // mov edx, [r15+36Ch]
        ],
    },
    HelperSignatureSpec {
        name: "UpdateTimeOfDayEffects[SetActorRotation+ETeleportNone]",
        rva: RVA_PROBE_TOD_SET_ACTOR_ROTATION,
        expected: &[
            0x45, 0x33, 0xC0, // xor r8d, r8d (ETeleportType::None = 0)
            0x48, 0x8D, 0x55, 0x80, // lea rdx, [rbp-80h]
            0x48, 0x8B, 0xCB, // mov rcx, rbx
            0xE8, 0x54, 0x8B, 0x84, 0x01, // call AActor::SetActorRotation (0x266FE90)
        ],
    },
];
