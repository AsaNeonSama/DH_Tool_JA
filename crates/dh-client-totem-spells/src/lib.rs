//! Dread Hunger client custom totem spells companion DLL (`dh_client_totem_spells.dll`).
//!
//! Silently auto-injected by `DH_ClientLauncher.exe` when the `totem_spells` client PAK
//! is installed and verified, providing:
//! - Client-side `TS_Transfer` (`エネルギー譲渡`) targeting restricted to living Thrall teammates.
//! - Lobby Grimoire spell selection pagination (`5` spells per page with weathered `<` / `>`
//!   buttons, in-game Grimoire font indicator, and mouse-wheel flipping).
//! - Startup `TS_HellManifest` VFX & crew-role skeletal mesh preloader with `RootSet` cleanup on
//!   shutdown.
//! - Spirit Vision / Thrall Vision friendly (blue) outline hooks (`SetActorRevealed` `0xEC4140`
//!   and `UpdateSpiritVision` `0xECD280`) for Thrall-summoned `BP_Prey_Rat_C` (`TS_BombMice`).
//! - Hell Manifest (`TS_HellManifest_C`) cohesive Blood-Eclipse lighting (`DirectionalLight`,
//!   `SkyLight`, `HeightFog` inscattering colors with `FogDensity` untouched, `MPC_TOD.LightColor`),
//!   concentric `HellSkyDome` smooth crossfade (with `BP_SkyDome_C` legacy fallback),
//!   `BP_HellManifestVFX_C` camera-tracked 3-ring unlit crimson mist layers (inner `~15 m` and
//!   outer `~21.5 m` rings progressively reducing distant visibility) + snowflakes
//!   (`HellSnowParticles` with per-frame `MID` `OpacityMult` fade) & unbound post-process
//!   (`1.00 * eased_alpha`) ship-cabin gating, bulletproof `30s/60s/90s` spell-expiration guards,
//!   sanity-recovery HUD stat restoration, and Explorer-only per-observer randomized crewmate
//!   model + nameplate/spyglass hallucination (`InitAppearance` `0xDD4E49`, `GetCurrentName`
//!   `0xDD0720`, `UpdateTimeOfDayEffects` `0xE26180`).

pub mod consts;
pub mod dll_main;
pub mod grimoire;
pub mod hell_manifest;
pub mod logger;
pub mod patcher;
pub mod preload;
pub mod spells;
pub mod spirit_vision;
pub mod structs;

#[cfg(windows)]
pub use dll_main::DllMain;
pub use grimoire::{
    format_page_label, format_page_parts, generate_weathered_arrow_bgra, pack_fvector2d,
    page_slice_bounds, step_page, total_pages, unit_f32_to_u8,
};
pub use hell_manifest::{
    build_derangement_indices, cancel_redundant_pending_restores, classify_curtain_mid_slot_action,
    classify_hell_sky_mesh_role, classify_vfx_particle_component, clear_sky_overlay_for_vfx_reset,
    compute_absolute_light_intensity, compute_black_sun_rotation,
    compute_blood_eclipse_light_frame, compute_hell_curtain_opacity_mult,
    compute_hell_sky_dome_scale, compute_hell_sky_layer_tint_color, compute_hell_sky_overlay_alpha,
    compute_hell_sky_tint_color, compute_hell_sun_particle_opacity_mult,
    compute_post_process_blend_weight, compute_sun_base_quat, compute_sun_direction,
    compute_sun_world_position, enqueue_unique_pending_restores, extract_yaw_deg_from_quat,
    fcolor_bgra_to_linear, hell_manifest_tier_duration_sec, hell_sky_mesh_tint_rgb,
    is_hell_spell_expired_by_time, is_tracked_uobject_match, is_valid_linear_color,
    is_valid_rotator, is_valid_world_position, lerp_f32, lerp_fcolor_bgra, lerp_linear_color,
    lerp_rotator_shortest, mark_disguise_applied_and_clear_pending_restore,
    match_hell_manifest_class_name, match_hell_manifest_class_name_wide, match_hell_vfx_class_name,
    match_hell_vfx_class_name_wide, match_sky_dome_class_name, match_sky_dome_class_name_wide,
    matches_hell_sky_fade_material, mix_cast_seed, normalize_angle_deg, normalize_quat,
    pick_fallback_role_index, plan_flush_restore_intensity, plan_pre_tod_restore_float,
    quat_from_z_deg, quat_mul, quat_norm_sq, rotate_vec_by_quat, select_live_hell_spell,
    should_apply_hell_atmosphere, should_apply_hell_hallucination,
    should_restore_sanity_clobbered_stat, should_show_sky_overlay_layer,
    should_suppress_sanity_hud_stat, should_sync_sanity_hud_for_role,
    should_use_legacy_sky_dome_swap, smoothstep_01, splitmix64_next, step_halo_spin_deg,
    step_hell_particles_action, step_hell_sky_swapped, step_hell_vfx_handoff_scan,
    step_visual_alpha, take_staggered_applies, take_staggered_restores,
    try_compute_finite_light_intensity,
};
pub use patcher::{
    align_down, align_up, encode_abs_jmp_stub, encode_jmp_rel32, encode_original_trampoline,
    is_target_process_path, parse_pe_size_of_image,
};
pub use preload::{can_clear_root_flag, encode_utf16_nul, should_record_newly_rooted};
pub use spells::{
    classify_custom_spell_online_code, decode_fname_entry_header,
    install_totem_spells_companion_if_target, is_plausible_user_addr, is_transfer_online_code,
    last_install_report, target_matches_rule,
};
pub use spirit_vision::{
    is_prey_rat_class_name, match_prey_rat_class_name, match_prey_rat_class_name_wide,
    needs_friendly_mask_sync, pack_rat_identity, should_render_summoned_rat_friendly,
};
pub use structs::grimoire::{
    BgraImage, GrimoirePagerRegistry, HelperSignatureSpec, PageFlipPlan, PagerBarWidgets,
    PagerButtonAction, PagerButtonTheme, PagerHostKind, SpellListPageState, WeatheredArrowKind,
};
pub use structs::hell_manifest::{
    ActiveHellSpell, AtomicReentrancyGuard, BloodEclipseLightFrame, CachedHellAssets,
    CachedSkyDome, CurtainMidSlotAction, DisguiseTarget, DisguisedHumanEntry,
    HallucinationSyncContext, HellAtmosphereState, HellLightingState, HellManifestState,
    HellParticlesAction, HellParticlesPhase, HellSkyMeshRole, HellSkyOverlayLayer,
    HellSkyOverlayState, HellSunParticlesState, HellVfxParticleRole, HellVfxScanDecision,
    InterpFloatOverride, LazyTrackedAsset, LocalFaction, TrackedUObject, VanillaLightingSnapshot,
};
pub use structs::patch::{DetourSpec, PatchOutcome, PatchReport, TrampolineError};
pub use structs::preload::HellPreloadSummary;
pub use structs::spirit_vision::{RatSummonOrigin, SummonedRatCache};
pub use structs::ue4::{
    CustomSpellTargetRule, UeAnchors, UeBox2D, UeButtonStyle, UeConstructObjectParams, UeFString,
    UeFText, UeFWeakObjectPtr, UeFontOutlineSettings, UeLinearColor, UeMargin, UeSlateBrush,
    UeSlateColor, UeSlateFontInfo, UeSlateSound, UeTArrayUsize,
};
