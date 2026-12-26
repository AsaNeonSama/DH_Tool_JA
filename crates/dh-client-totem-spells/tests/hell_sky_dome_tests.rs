use dh_client_totem_spells::consts::hell_manifest::{
    HELL_PARTICLES_DRAIN_HIDE_SEC, HELL_SKY_DOME_SCALE_RATIO, HELL_SKY_FADE_TINT_RGB,
    HELL_SUN_AZIMUTH_OFFSET_FROM_SKY_DEG, HELL_SUN_CORE_DISTANCE_UU, HELL_SUN_CORE_SCALE,
    HELL_SUN_CORE_TINT_RGB, HELL_SUN_ELEVATION_DEG, HELL_SUN_HALO_DISTANCE_UU, HELL_SUN_HALO_SCALE,
    HELL_SUN_HALO_SPIN_DEG_PER_SEC, HELL_SUN_HALO_TINT_RGB, HELL_SUN_PARTICLES_DISTANCE_UU,
    HELL_SUN_PARTICLES_SCALE, HELL_SUN_PARTICLE_BASE_OPACITY_MULT, HELL_VISUAL_EPSILON,
    PARAM_TINT_COLOR_AND_OPACITY, ROLE_AUTHORITY,
};
use dh_client_totem_spells::{
    classify_hell_sky_mesh_role, classify_vfx_particle_component, clear_sky_overlay_for_vfx_reset,
    compute_hell_sky_dome_scale, compute_hell_sky_layer_tint_color, compute_hell_sky_overlay_alpha,
    compute_hell_sky_tint_color, compute_hell_sun_particle_opacity_mult, compute_sun_base_quat,
    compute_sun_direction, compute_sun_world_position, hell_sky_mesh_tint_rgb,
    matches_hell_sky_fade_material, normalize_quat, quat_from_z_deg, quat_mul, quat_norm_sq,
    rotate_vec_by_quat, should_restore_sanity_clobbered_stat, should_show_sky_overlay_layer,
    should_suppress_sanity_hud_stat, should_sync_sanity_hud_for_role,
    should_use_legacy_sky_dome_swap, smoothstep_01, step_halo_spin_deg, step_hell_particles_action,
    step_visual_alpha, HellParticlesAction, HellParticlesPhase, HellSkyMeshRole,
    HellSkyOverlayLayer, HellSkyOverlayState, HellSunParticlesState, HellVfxParticleRole,
    TrackedUObject, UeFWeakObjectPtr,
};

#[test]
fn sky_dome_quat_normalization_and_scale_snap() {
    // `BP_SkyDome_C` world rotation quaternion normalization preserves unit norm and rejects invalid quats.
    let identity: [f32; 4] = normalize_quat([0.0, 0.0, 0.0, 1.0]).expect("identity quat");
    assert!((quat_norm_sq(identity) - 1.0).abs() < 1e-6);
    assert_eq!(identity, [0.0, 0.0, 0.0, 1.0]);

    let scaled: [f32; 4] = normalize_quat([0.0, 0.0, 0.0, 5.0]).expect("scaled quat");
    assert!((quat_norm_sq(scaled) - 1.0).abs() < 1e-6);
    assert!((scaled[3] - 1.0).abs() < 1e-6);

    let general: [f32; 4] = normalize_quat([1.0, -2.0, 3.0, -4.0]).expect("general quat");
    assert!((quat_norm_sq(general) - 1.0).abs() < 1e-6);

    assert_eq!(normalize_quat([0.0, 0.0, 0.0, 0.0]), None);
    assert_eq!(normalize_quat([f32::NAN, 0.0, 0.0, 1.0]), None);
    assert_eq!(normalize_quat([0.0, f32::INFINITY, 0.0, 1.0]), None);

    // `BP_SkyDome_C` scale `(10000, 10000, 10000)` * `0.330` -> `(3300, 3300, 3300)` (`R = 495k UU`).
    assert!((HELL_SKY_DOME_SCALE_RATIO - 0.330).abs() < 1e-6);
    let dome_scale: [f32; 3] =
        compute_hell_sky_dome_scale([10_000.0, 10_000.0, 10_000.0]).expect("valid scale");
    assert!((dome_scale[0] - 3300.0).abs() < 1e-3);
    assert!((dome_scale[1] - 3300.0).abs() < 1e-3);
    assert!((dome_scale[2] - 3300.0).abs() < 1e-3);
    assert_eq!(compute_hell_sky_dome_scale([0.0, 10_000.0, 10_000.0]), None);
    assert_eq!(
        compute_hell_sky_dome_scale([f32::NAN, 10_000.0, 10_000.0]),
        None
    );
    assert_eq!(PARAM_TINT_COLOR_AND_OPACITY, b"TintColorAndOpacity\0");
}

#[test]
fn hell_sky_dome_discovery_smooth_fade_and_legacy_fallback() {
    let sky_fade_mi: usize = 0x1000;
    // Direct `MI_HellSkyFade` match on slot 0.
    assert!(matches_hell_sky_fade_material(sky_fade_mi, 0, sky_fade_mi));
    // Already-created MID whose `UMaterialInstance::Parent (+0xD0)` matches `MI_HellSkyFade`.
    assert!(matches_hell_sky_fade_material(
        0x9999,
        sky_fade_mi,
        sky_fade_mi
    ));
    // Null target, null slot material, or unrelated materials are rejected.
    assert!(!matches_hell_sky_fade_material(0, sky_fade_mi, sky_fade_mi));
    assert!(!matches_hell_sky_fade_material(sky_fade_mi, 0, 0));
    assert!(!matches_hell_sky_fade_material(0x5555, 0x6666, sky_fade_mi));

    // Graceful legacy fallback: ONLY allowed when `HellSkyDome` is absent AND not seen in cast.
    assert!(should_use_legacy_sky_dome_swap(false, false));
    assert!(!should_use_legacy_sky_dome_swap(true, false));
    assert!(!should_use_legacy_sky_dome_swap(true, true));
    assert!(!should_use_legacy_sky_dome_swap(false, true));

    // Exact 1:1 original v1 Blood-Eclipse brightness `(1.0, 1.0, 1.0, eased_alpha)` & cleanup
    // for `HellSkyDome` & `HellSunCore`, plus dedicated HDR `[1.85, 1.35, 1.25, alpha]` for
    // `HellSunHaloSwirl` in sync with `BP_HellManifestVFX`.
    assert_eq!(HELL_SKY_FADE_TINT_RGB, [1.0, 1.0, 1.0]);
    assert_eq!(HELL_SUN_CORE_TINT_RGB, [1.0, 1.0, 1.0]);
    assert_eq!(HELL_SUN_HALO_TINT_RGB, [1.85, 1.35, 1.25]);
    assert_eq!(
        hell_sky_mesh_tint_rgb(HellSkyMeshRole::SkyDome),
        [1.0, 1.0, 1.0]
    );
    assert_eq!(
        hell_sky_mesh_tint_rgb(HellSkyMeshRole::SunCore),
        [1.0, 1.0, 1.0]
    );
    assert_eq!(
        hell_sky_mesh_tint_rgb(HellSkyMeshRole::SunHaloSwirl),
        [1.85, 1.35, 1.25]
    );
    assert_eq!(
        compute_hell_sky_tint_color(HELL_SKY_FADE_TINT_RGB, 1.0),
        [1.0, 1.0, 1.0, 1.0]
    );
    assert_eq!(
        compute_hell_sky_tint_color(HELL_SKY_FADE_TINT_RGB, 0.5),
        [1.0, 1.0, 1.0, 0.5]
    );
    assert_eq!(
        compute_hell_sky_tint_color(HELL_SKY_FADE_TINT_RGB, 0.0),
        [1.0, 1.0, 1.0, 0.0]
    );
    assert_eq!(
        compute_hell_sky_tint_color(HELL_SKY_FADE_TINT_RGB, HELL_VISUAL_EPSILON),
        [1.0, 1.0, 1.0, 0.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SkyDome, 0.75),
        [1.0, 1.0, 1.0, 0.75]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunCore, 0.75),
        [1.0, 1.0, 1.0, 0.75]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunHaloSwirl, 1.0),
        [1.85, 1.35, 1.25, 1.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunHaloSwirl, 0.75),
        [1.85, 1.35, 1.25, 0.75]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunHaloSwirl, 0.0),
        [1.85, 1.35, 1.25, 0.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunHaloSwirl, HELL_VISUAL_EPSILON),
        [1.85, 1.35, 1.25, 0.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunHaloSwirl, f32::NAN),
        [1.85, 1.35, 1.25, 0.0]
    );
    assert_eq!(compute_hell_sky_overlay_alpha(f32::NAN), 0.0);
    assert_eq!(compute_hell_sky_overlay_alpha(-0.5), 0.0);
    assert_eq!(compute_hell_sky_overlay_alpha(2.5), 1.0);

    // Visibility requires BOTH `eased_alpha > 0.001` AND a snapped `BP_SkyDome_C` transform.
    assert!(!should_show_sky_overlay_layer(0.0, true));
    assert!(!should_show_sky_overlay_layer(HELL_VISUAL_EPSILON, true));
    assert!(!should_show_sky_overlay_layer(0.5, false));
    assert!(should_show_sky_overlay_layer(0.01, true));
    assert!(should_show_sky_overlay_layer(1.0, true));

    // Simulate full fade-in (0 -> 1) and fade-out (1 -> 0) verifying exact RGB & `alpha == 0.0` cleanup
    // across `HellSkyDome`, `HellSunCore`, and HDR `HellSunHaloSwirl`.
    let mut progress: f32 = 0.0;
    for _ in 0..25 {
        progress = step_visual_alpha(progress, true, 0.1);
    }
    let peak_alpha: f32 = smoothstep_01(progress);
    assert!(should_show_sky_overlay_layer(peak_alpha, true));
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SkyDome, peak_alpha),
        [1.0, 1.0, 1.0, 1.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunCore, peak_alpha),
        [1.0, 1.0, 1.0, 1.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunHaloSwirl, peak_alpha),
        [1.85, 1.35, 1.25, 1.0]
    );

    for _ in 0..25 {
        progress = step_visual_alpha(progress, false, 0.1);
    }
    let end_alpha: f32 = smoothstep_01(progress);
    assert_eq!(compute_hell_sky_overlay_alpha(end_alpha), 0.0);
    assert!(!should_show_sky_overlay_layer(end_alpha, true));
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SkyDome, end_alpha),
        [1.0, 1.0, 1.0, 0.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunCore, end_alpha),
        [1.0, 1.0, 1.0, 0.0]
    );
    assert_eq!(
        compute_hell_sky_layer_tint_color(HellSkyMeshRole::SunHaloSwirl, end_alpha),
        [1.85, 1.35, 1.25, 0.0]
    );

    // Reset helper clears `HellSkyDome` handles and optionally preserves `had_sky_dome_in_cast`.
    let dummy_tracked: TrackedUObject = TrackedUObject {
        ptr: 0x2000_1230,
        weak: UeFWeakObjectPtr {
            object_index: 42,
            object_serial_number: 7,
        },
    };
    let mut overlay: HellSkyOverlayState = HellSkyOverlayState {
        sky_dome: HellSkyOverlayLayer {
            mesh_comp: dummy_tracked,
            mid: dummy_tracked,
            visible: Some(true),
        },
        sun_core: HellSkyOverlayLayer {
            mesh_comp: dummy_tracked,
            mid: dummy_tracked,
            visible: Some(true),
        },
        sun_halo: HellSkyOverlayLayer {
            mesh_comp: dummy_tracked,
            mid: dummy_tracked,
            visible: Some(true),
        },
        sun_particles: HellSunParticlesState {
            comp: dummy_tracked,
            mid_slot0: dummy_tracked,
            mid_slot1: dummy_tracked,
            mids_attempted: true,
            opacity_dirty: true,
            phase: HellParticlesPhase::Draining,
            drain_elapsed: 1.25,
        },
        halo_spin_deg: 123.5,
        discovered_for_vfx: 0x2000_0100,
        snapped_pair: (0x2000_0100, 0x2000_0200),
        overlay_dirty: true,
        sun_overlay_dirty: true,
        had_sky_dome_in_cast: true,
    };
    clear_sky_overlay_for_vfx_reset(&mut overlay, true);
    assert!(!overlay.sky_dome.mesh_comp.is_set());
    assert!(!overlay.sky_dome.mid.is_set());
    assert_eq!(overlay.sky_dome.visible, None);
    assert!(!overlay.sun_core.mesh_comp.is_set());
    assert!(!overlay.sun_halo.mesh_comp.is_set());
    assert!(!overlay.sun_particles.comp.is_set());
    assert!(!overlay.sun_particles.mid_slot0.is_set());
    assert!(!overlay.sun_particles.mid_slot1.is_set());
    assert!(!overlay.sun_particles.mids_attempted);
    assert!(!overlay.sun_particles.opacity_dirty);
    assert_eq!(overlay.sun_particles.phase, HellParticlesPhase::Hidden);
    assert_eq!(overlay.sun_particles.drain_elapsed, 0.0);
    assert_eq!(overlay.halo_spin_deg, 0.0);
    assert_eq!(overlay.discovered_for_vfx, 0);
    assert_eq!(overlay.snapped_pair, (0, 0));
    assert!(!overlay.overlay_dirty);
    assert!(!overlay.sun_overlay_dirty);
    assert!(overlay.had_sky_dome_in_cast);

    clear_sky_overlay_for_vfx_reset(&mut overlay, false);
    assert!(!overlay.had_sky_dome_in_cast);
}

#[test]
fn black_hole_sun_direction_and_base_quat_align_local_z_to_neg_sun_dir_for_all_maps_and_spins() {
    assert!((HELL_SUN_ELEVATION_DEG - 34.65).abs() < 1e-6);
    assert!((HELL_SUN_AZIMUTH_OFFSET_FROM_SKY_DEG - 90.0).abs() < 1e-6);
    assert!((HELL_SUN_CORE_DISTANCE_UU - 80_000.0).abs() < 1e-6);
    assert!((HELL_SUN_HALO_DISTANCE_UU - 79_800.0).abs() < 1e-6);
    assert!((HELL_SUN_PARTICLES_DISTANCE_UU - 79_600.0).abs() < 1e-6);
    assert_eq!(HELL_SUN_CORE_SCALE, [380.0, 380.0, 1.0]);
    assert_eq!(HELL_SUN_HALO_SCALE, [370.0, 370.0, 1.0]);
    assert_eq!(HELL_SUN_PARTICLES_SCALE, [1.0, 1.0, 1.0]);
    assert!((HELL_SUN_HALO_SPIN_DEG_PER_SEC - 4.5).abs() < 1e-6);

    // Approach (-45° -> +45°), Departure (-80.432° -> +9.568°), Expanse (-80.432° -> +9.568°),
    // fallback (0° -> +90°), plus extra angles covering every Shepperd matrix-to-quat branch.
    let map_yaws: [(f32, f32); 7] = [
        (-45.0, 45.0),
        (-80.432, 9.568),
        (-80.432, 9.568),
        (0.0, 90.0),
        (-180.0, -90.0),
        (-105.0, -15.0),
        (135.0, 225.0),
    ];
    let spins: [f32; 5] = [0.0, 45.0, 90.0, 180.0, 270.0];

    for (sky_yaw, expected_az_deg) in map_yaws {
        let sun_dir: [f32; 3] = compute_sun_direction(sky_yaw);
        let dir_norm_sq: f32 =
            sun_dir[0] * sun_dir[0] + sun_dir[1] * sun_dir[1] + sun_dir[2] * sun_dir[2];
        assert!(
            (dir_norm_sq - 1.0).abs() < 1e-5,
            "SunDir norm^2={dir_norm_sq} for sky_yaw={sky_yaw}"
        );

        let expected_elev: f32 = 34.65_f32.to_radians();
        let expected_az: f32 = expected_az_deg.to_radians();
        let expected_dir: [f32; 3] = [
            expected_elev.cos() * expected_az.cos(),
            expected_elev.cos() * expected_az.sin(),
            expected_elev.sin(),
        ];
        for axis in 0..3 {
            assert!(
                (sun_dir[axis] - expected_dir[axis]).abs() < 1e-5,
                "SunDir[{axis}] mismatch for sky_yaw={sky_yaw}"
            );
        }

        let q_base: [f32; 4] = compute_sun_base_quat(sky_yaw);
        assert!(
            (quat_norm_sq(q_base) - 1.0).abs() < 1e-5,
            "q_base not unit for sky_yaw={sky_yaw}"
        );

        let neg_sun: [f32; 3] = [-sun_dir[0], -sun_dir[1], -sun_dir[2]];
        for spin in spins {
            let q_spin: [f32; 4] = quat_mul(q_base, quat_from_z_deg(spin));
            assert!(
                (quat_norm_sq(q_spin) - 1.0).abs() < 1e-5,
                "q_spin not unit for sky_yaw={sky_yaw}, spin={spin}"
            );
            let local_z_world: [f32; 3] = rotate_vec_by_quat(q_spin, [0.0, 0.0, 1.0]);
            for axis in 0..3 {
                assert!(
                    (local_z_world[axis] - neg_sun[axis]).abs() < 1e-5,
                    "local +Z[{axis}]={:.6} != -SunDir[{axis}]={:.6} for sky_yaw={sky_yaw}, spin={spin}",
                    local_z_world[axis],
                    neg_sun[axis]
                );
            }
        }
    }

    // Non-finite `sky_yaw` falls back safely to `0.0°` (`SunAz = +90°`), unit-norm & finite.
    assert_eq!(compute_sun_direction(f32::NAN), compute_sun_direction(0.0));
    assert_eq!(
        compute_sun_direction(f32::INFINITY),
        compute_sun_direction(0.0)
    );
    assert_eq!(compute_sun_base_quat(f32::NAN), compute_sun_base_quat(0.0));
    assert_eq!(quat_from_z_deg(f32::NAN), [0.0, 0.0, 0.0, 1.0]);

    // Camera-relative world placement math & non-finite guards.
    let cam: [f32; 3] = [1000.0, -2500.0, 420.0];
    let dir: [f32; 3] = compute_sun_direction(-45.0);
    let core_pos: [f32; 3] =
        compute_sun_world_position(cam, dir, HELL_SUN_CORE_DISTANCE_UU).expect("valid core pos");
    let halo_pos: [f32; 3] =
        compute_sun_world_position(cam, dir, HELL_SUN_HALO_DISTANCE_UU).expect("valid halo pos");
    let part_pos: [f32; 3] = compute_sun_world_position(cam, dir, HELL_SUN_PARTICLES_DISTANCE_UU)
        .expect("valid particles pos");
    assert!((core_pos[0] - (cam[0] + dir[0] * 80_000.0)).abs() < 1e-2);
    assert!((halo_pos[1] - (cam[1] + dir[1] * 79_800.0)).abs() < 1e-2);
    assert!((part_pos[2] - (cam[2] + dir[2] * 79_600.0)).abs() < 1e-2);
    assert_eq!(
        compute_sun_world_position([f32::NAN, 0.0, 0.0], dir, 80_000.0),
        None
    );
    assert_eq!(compute_sun_world_position(cam, dir, f32::INFINITY), None);
    assert_eq!(compute_sun_world_position(cam, dir, 0.0), None);
}

#[test]
fn black_hole_sun_halo_spin_opacity_drain_lifecycle_and_particle_disambiguation() {
    // `halo_spin_deg` advances at +4.5 deg/sec, wraps modulo 360, and guards non-finite/negative dt.
    assert!((step_halo_spin_deg(0.0, 1.0) - 4.5).abs() < 1e-6);
    assert!((step_halo_spin_deg(355.0, 2.0) - 4.0).abs() < 1e-6);
    assert!((step_halo_spin_deg(90.0, 0.0) - 90.0).abs() < 1e-6);
    assert!((step_halo_spin_deg(90.0, -1.0) - 90.0).abs() < 1e-6);
    assert!((step_halo_spin_deg(90.0, f32::NAN) - 90.0).abs() < 1e-6);
    assert!((step_halo_spin_deg(90.0, f32::INFINITY) - 90.0).abs() < 1e-6);
    assert!((step_halo_spin_deg(90.0, f32::MAX) - 90.0).abs() < 1e-6);
    assert!((step_halo_spin_deg(f32::NAN, 1.0) - 4.5).abs() < 1e-6);
    assert_eq!(step_halo_spin_deg(f32::NAN, f32::NAN), 0.0);

    // `MI_HellSunEmber` `OpacityMult = 0.85 * alpha` with NaN/Inf/epsilon guards.
    assert!((HELL_SUN_PARTICLE_BASE_OPACITY_MULT - 0.85).abs() < 1e-6);
    assert!((compute_hell_sun_particle_opacity_mult(1.0) - 0.85).abs() < 1e-6);
    assert!((compute_hell_sun_particle_opacity_mult(0.5) - 0.425).abs() < 1e-6);
    assert!((compute_hell_sun_particle_opacity_mult(2.0) - 0.85).abs() < 1e-6);
    assert_eq!(compute_hell_sun_particle_opacity_mult(0.0), 0.0);
    assert_eq!(
        compute_hell_sun_particle_opacity_mult(HELL_VISUAL_EPSILON),
        0.0
    );
    assert_eq!(compute_hell_sun_particle_opacity_mult(-0.25), 0.0);
    assert_eq!(compute_hell_sun_particle_opacity_mult(f32::NAN), 0.0);
    assert_eq!(compute_hell_sun_particle_opacity_mult(f32::INFINITY), 0.0);
    assert_eq!(
        compute_hell_sun_particle_opacity_mult(f32::NEG_INFINITY),
        0.0
    );

    // `HellSunParticles` drain lifecycle: `Hidden -> Active -> DeactivateGentle -> Draining (2.5s) -> HideAfterDrain -> Hidden`.
    assert!((HELL_PARTICLES_DRAIN_HIDE_SEC - 2.5).abs() < 1e-6);
    let mut phase: HellParticlesPhase = HellParticlesPhase::Hidden;
    let mut drain: f32 = 0.0;
    assert_eq!(
        step_hell_particles_action(false, phase, 0.0, &mut drain, 0.016),
        HellParticlesAction::Idle
    );
    assert_eq!(
        step_hell_particles_action(true, phase, 0.05, &mut drain, 0.016),
        HellParticlesAction::ActivateAndFollow
    );
    phase = HellParticlesPhase::Active;
    assert_eq!(
        step_hell_particles_action(true, phase, 1.0, &mut drain, 0.016),
        HellParticlesAction::FollowOnly
    );
    // Transition active -> `alpha <= 0.001`: gentle `Deactivate()` + 2.5s drain tracking.
    assert_eq!(
        step_hell_particles_action(false, phase, 0.0, &mut drain, 0.016),
        HellParticlesAction::DeactivateGentle
    );
    phase = HellParticlesPhase::Draining;
    assert_eq!(drain, 0.0);
    for _ in 0..9 {
        assert_eq!(
            step_hell_particles_action(false, phase, 0.0, &mut drain, 0.25),
            HellParticlesAction::Draining
        );
    }
    assert!((drain - 2.25).abs() < 1e-5);
    assert_eq!(
        step_hell_particles_action(false, phase, 0.0, &mut drain, 0.25),
        HellParticlesAction::HideAfterDrain
    );
    phase = HellParticlesPhase::Hidden;
    assert_eq!(drain, 0.0);
    assert_eq!(
        step_hell_particles_action(false, phase, 0.0, &mut drain, 0.016),
        HellParticlesAction::Idle
    );

    // Mid-drain re-entry cleanly resets drain timer and reactivates without hiding first.
    let mut reentry_drain: f32 = 1.1;
    assert_eq!(
        step_hell_particles_action(
            true,
            HellParticlesPhase::Draining,
            0.25,
            &mut reentry_drain,
            0.016
        ),
        HellParticlesAction::ActivateAndFollow
    );
    assert_eq!(reentry_drain, 0.0);

    // `HellSkyDome` / `HellSunCore` / `HellSunHaloSwirl` static-mesh slot-0 classification.
    let sky_fade_mi: usize = 0x1000;
    let sun_core_mi: usize = 0x2000;
    let sun_halo_mi: usize = 0x3000;
    assert_eq!(
        classify_hell_sky_mesh_role(sky_fade_mi, 0, sky_fade_mi, sun_core_mi, sun_halo_mi),
        Some(HellSkyMeshRole::SkyDome)
    );
    assert_eq!(
        classify_hell_sky_mesh_role(sun_core_mi, 0, sky_fade_mi, sun_core_mi, sun_halo_mi),
        Some(HellSkyMeshRole::SunCore)
    );
    assert_eq!(
        classify_hell_sky_mesh_role(0x9001, sun_core_mi, sky_fade_mi, sun_core_mi, sun_halo_mi),
        Some(HellSkyMeshRole::SunCore)
    );
    assert_eq!(
        classify_hell_sky_mesh_role(sun_halo_mi, 0, sky_fade_mi, sun_core_mi, sun_halo_mi),
        Some(HellSkyMeshRole::SunHaloSwirl)
    );
    assert_eq!(
        classify_hell_sky_mesh_role(0x9002, sun_halo_mi, sky_fade_mi, sun_core_mi, sun_halo_mi),
        Some(HellSkyMeshRole::SunHaloSwirl)
    );
    assert_eq!(
        classify_hell_sky_mesh_role(0x7777, 0, sky_fade_mi, sun_core_mi, sun_halo_mi),
        None
    );

    // `HellSnowParticles` vs `HellSunParticles` slot-0 `MI_HellSunEmber` disambiguation.
    let sun_ember_mi: usize = 0x4000;
    let snow_smoke_mat: usize = 0x5000;
    assert_eq!(
        classify_vfx_particle_component(sun_ember_mi, 0, sun_ember_mi),
        HellVfxParticleRole::Sun
    );
    assert_eq!(
        classify_vfx_particle_component(0x9003, sun_ember_mi, sun_ember_mi),
        HellVfxParticleRole::Sun
    );
    assert_eq!(
        classify_vfx_particle_component(snow_smoke_mat, 0, sun_ember_mi),
        HellVfxParticleRole::Snow
    );
    assert_eq!(
        classify_vfx_particle_component(0, 0, sun_ember_mi),
        HellVfxParticleRole::Snow
    );
    // Legacy PAK fallback (`sun_ember_mi == 0`): never misclassifies `HellSnowParticles` as `Sun`.
    assert_eq!(
        classify_vfx_particle_component(snow_smoke_mat, 0, 0),
        HellVfxParticleRole::Snow
    );

    // Verify order-independent disambiguation even when `HellSunParticles` appears first in `TSet`.
    let psc_entries: [(usize, usize, usize); 2] =
        [(0xA001, sun_ember_mi, 0), (0xA002, snow_smoke_mat, 0)];
    let mut snow_picked: usize = 0;
    let mut sun_picked: usize = 0;
    for (psc_id, slot0_mat, mid_parent) in psc_entries {
        match classify_vfx_particle_component(slot0_mat, mid_parent, sun_ember_mi) {
            HellVfxParticleRole::Sun if sun_picked == 0 => sun_picked = psc_id,
            HellVfxParticleRole::Snow if snow_picked == 0 => snow_picked = psc_id,
            _ => {}
        }
    }
    assert_eq!(sun_picked, 0xA001);
    assert_eq!(snow_picked, 0xA002);
}

#[test]
fn bidirectional_sanity_hud_truth_table_and_listen_server_authority_guard() {
    // Listen Server / Standalone host pawn (`ROLE_Authority = 3`) MUST NEVER be modified!
    assert_eq!(ROLE_AUTHORITY, 3);
    assert!(!should_sync_sanity_hud_for_role(ROLE_AUTHORITY));
    assert!(should_sync_sanity_hud_for_role(0)); // ROLE_None
    assert!(should_sync_sanity_hud_for_role(1)); // ROLE_SimulatedProxy
    assert!(should_sync_sanity_hud_for_role(2)); // ROLE_AutonomousProxy (networked client)

    // Suppression (`CurrentSanity < 0.999`): triggers only when `|cur - fake| > 0.001`.
    assert!(should_suppress_sanity_hud_stat(0.0, 100.0, 0.0));
    assert!(should_suppress_sanity_hud_stat(0.0, 0.35, 0.0));
    assert!(should_suppress_sanity_hud_stat(0.5, 1.0, 0.0));
    assert!(!should_suppress_sanity_hud_stat(0.0, 0.0, 0.0));
    assert!(!should_suppress_sanity_hud_stat(0.0, 0.0005, 0.0));
    assert!(!should_suppress_sanity_hud_stat(0.999, 100.0, 0.0));
    assert!(!should_suppress_sanity_hud_stat(1.0, 100.0, 0.0));
    assert!(!should_suppress_sanity_hud_stat(f32::NAN, 100.0, 0.0));
    assert!(!should_suppress_sanity_hud_stat(0.0, f32::INFINITY, 0.0));
    assert!(!should_suppress_sanity_hud_stat(0.0, 100.0, f32::NAN));

    // Full playtest cycle reproduction (#178):
    // 1. Cast off-cabin with full stationary HP (100.0) -> immediate suppression stores `real=100.0`, `cur=0.0`.
    // 2. Subsequent insane tick -> no-op, so real server `OnRep_CurrentHealth` update (`real=85.0`) is preserved!
    // 3. Enter ship cabin (`sanity -> 1.0`) -> immediate restoration writes `cur=85.0`, heals to `100.0`.
    // 4. Exit cabin back into Hell Manifest (`sanity -> 0.0`) with stationary `100.0` HP ->
    //    bidirectional suppression IMMEDIATELY stores `real=100.0` and writes `cur=0.0` again!
    let mut cur_hp: f32 = 100.0;
    let mut real_hp: f32 = 100.0;
    let fake_hp: f32 = 0.0;

    let step_sync = |sanity: f32, cur: &mut f32, real: &mut f32| {
        if sanity < 0.999 {
            if should_suppress_sanity_hud_stat(sanity, *cur, fake_hp) {
                *real = *cur;
                *cur = fake_hp;
            }
        } else if should_restore_sanity_clobbered_stat(sanity, *cur, *real, fake_hp) {
            *cur = *real;
        }
    };

    // Step 1: initial cast off-cabin (`1.0 -> 0.0`)
    step_sync(0.0, &mut cur_hp, &mut real_hp);
    assert_eq!(cur_hp, 0.0);
    assert_eq!(real_hp, 100.0);

    // Step 2: real server damage arrives via `OnRep_CurrentHealth` while insane (`real=85.0, cur=0.0`)
    real_hp = 85.0;
    step_sync(0.0, &mut cur_hp, &mut real_hp);
    assert_eq!(cur_hp, 0.0);
    assert_eq!(real_hp, 85.0); // never clobbered by 0.0!

    // Step 3: enter ship cabin (`0.0 -> 1.0`), then heal to stationary `100.0`
    step_sync(1.0, &mut cur_hp, &mut real_hp);
    assert_eq!(cur_hp, 85.0);
    cur_hp = 100.0;
    real_hp = 100.0;
    step_sync(1.0, &mut cur_hp, &mut real_hp);
    assert_eq!(cur_hp, 100.0);

    // Step 4: exit cabin back into Hell Manifest (`1.0 -> 0.0`) with stationary `100.0` HP!
    step_sync(0.0, &mut cur_hp, &mut real_hp);
    assert_eq!(cur_hp, 0.0);
    assert_eq!(real_hp, 100.0);

    // Step 5: spell ends (`0.0 -> 1.0`) -> restores `100.0` cleanly.
    step_sync(1.0, &mut cur_hp, &mut real_hp);
    assert_eq!(cur_hp, 100.0);
}
