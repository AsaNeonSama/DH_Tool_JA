use dh_client_totem_spells::consts::hell_manifest::{
    HELL_DIR_LIGHT_TARGET_INTENSITY, HELL_DIR_LIGHT_TARGET_PITCH_DEG, HELL_DIR_LIGHT_TARGET_RGBA,
    HELL_DIR_LIGHT_TARGET_ROLL_DEG, HELL_FOG_DIR_INSCATTER_TARGET_RGBA,
    HELL_FOG_INSCATTER_TARGET_RGBA, HELL_MPC_LIGHT_COLOR_TARGET_RGBA, HELL_POST_PROCESS_MAX_WEIGHT,
    HELL_SKY_LIGHT_TARGET_INTENSITY, HELL_SKY_LIGHT_TARGET_RGBA, HELL_VISUAL_EPSILON,
};
use dh_client_totem_spells::{
    compute_absolute_light_intensity, compute_black_sun_rotation,
    compute_blood_eclipse_light_frame, compute_post_process_blend_weight,
    extract_yaw_deg_from_quat, is_valid_linear_color, is_valid_rotator, lerp_linear_color,
    lerp_rotator_shortest, normalize_angle_deg, plan_flush_restore_intensity,
    plan_pre_tod_restore_float, smoothstep_01, step_visual_alpha,
    try_compute_finite_light_intensity, BloodEclipseLightFrame, HellLightingState,
    InterpFloatOverride, TrackedUObject, UeFWeakObjectPtr, VanillaLightingSnapshot,
};

fn assert_approx_f32(actual: f32, expected: f32, tol: f32) {
    assert!(
        (actual - expected).abs() <= tol,
        "expected {expected} ± {tol}, got {actual}"
    );
}

fn assert_approx_rgba(actual: [f32; 4], expected: [f32; 4], tol: f32) {
    for idx in 0..4 {
        assert!(
            (actual[idx] - expected[idx]).abs() <= tol,
            "channel {idx}: expected {} ± {tol}, got {}",
            expected[idx],
            actual[idx]
        );
    }
}

fn assert_approx_rot(actual: [f32; 3], expected: [f32; 3], tol: f32) {
    for idx in 0..3 {
        let diff: f32 = normalize_angle_deg(actual[idx] - expected[idx]).abs();
        assert!(
            diff <= tol,
            "axis {idx}: expected {} ± {tol}, got {} (shortest diff {diff})",
            expected[idx],
            actual[idx]
        );
    }
}

fn pure_z_yaw_quat(yaw_deg: f32) -> [f32; 4] {
    let half_rad: f32 = yaw_deg.to_radians() * 0.5;
    [0.0, 0.0, half_rad.sin(), half_rad.cos()]
}

#[test]
fn day_and_night_absolute_intensity_and_color_lerps_converge_identically() {
    assert_approx_f32(HELL_POST_PROCESS_MAX_WEIGHT, 1.0, 1e-6);

    // Day (`8.0 -> 2.60`) and Night (`0.0 -> 2.60`) DirectionalLight intensity ramps.
    assert_approx_f32(
        compute_absolute_light_intensity(8.0, HELL_DIR_LIGHT_TARGET_INTENSITY, 0.0),
        8.0,
        1e-6,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(8.0, HELL_DIR_LIGHT_TARGET_INTENSITY, 0.5),
        5.30,
        1e-5,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(8.0, HELL_DIR_LIGHT_TARGET_INTENSITY, 1.0),
        2.60,
        1e-6,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(0.0, HELL_DIR_LIGHT_TARGET_INTENSITY, 0.0),
        0.0,
        1e-6,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(0.0, HELL_DIR_LIGHT_TARGET_INTENSITY, 0.5),
        1.30,
        1e-5,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(0.0, HELL_DIR_LIGHT_TARGET_INTENSITY, 1.0),
        2.60,
        1e-6,
    );

    // SkyLight intensity ramp (`1.0 -> 0.55`).
    assert_approx_f32(
        compute_absolute_light_intensity(1.0, HELL_SKY_LIGHT_TARGET_INTENSITY, 0.0),
        1.0,
        1e-6,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(1.0, HELL_SKY_LIGHT_TARGET_INTENSITY, 0.5),
        0.775,
        1e-5,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(1.0, HELL_SKY_LIGHT_TARGET_INTENSITY, 1.0),
        0.55,
        1e-6,
    );

    // Non-finite guards fail safe cleanly.
    assert_approx_f32(
        compute_absolute_light_intensity(f32::NAN, 2.60, 1.0),
        2.60,
        1e-6,
    );
    assert_approx_f32(
        compute_absolute_light_intensity(8.0, f32::INFINITY, 1.0),
        8.0,
        1e-6,
    );

    // Full Blood-Eclipse frame evaluation across Day vs Night (all 8 lighting outputs).
    let vanilla_dir_inscatter: [f32; 4] = [0.25, 0.25, 0.125, 1.0];
    let day_vanilla: VanillaLightingSnapshot = VanillaLightingSnapshot {
        dir_intensity: 8.0,
        dir_color: [1.0, 0.98, 0.94, 1.0],
        default_dir_rotation: [-46.0, -170.0, 0.0],
        sky_intensity: 1.0,
        sky_color: [0.75, 0.75, 0.75, 1.0],
        saved_dir_inscatter: Some(vanilla_dir_inscatter),
        sky_yaw_deg: Some(-45.0),
    };
    let night_vanilla: VanillaLightingSnapshot = VanillaLightingSnapshot {
        dir_intensity: 0.0,
        dir_color: [0.02, 0.02, 0.02, 0.0],
        default_dir_rotation: [-46.0, -170.0, 0.0],
        sky_intensity: 1.0,
        sky_color: [0.085, 0.085, 0.085, 1.0],
        saved_dir_inscatter: Some(vanilla_dir_inscatter),
        sky_yaw_deg: Some(-45.0),
    };

    // At `alpha == 0.0`, outputs equal live vanilla verbatim (including Night `.a == 0.0`).
    let day_0: BloodEclipseLightFrame = compute_blood_eclipse_light_frame(day_vanilla, 0.0);
    let night_0: BloodEclipseLightFrame = compute_blood_eclipse_light_frame(night_vanilla, 0.0);
    assert_approx_f32(day_0.dir_intensity, 8.0, 1e-6);
    assert_approx_f32(night_0.dir_intensity, 0.0, 1e-6);
    assert_approx_rgba(day_0.dir_color, [1.0, 0.98, 0.94, 1.0], 1e-6);
    assert_approx_rgba(night_0.dir_color, [0.02, 0.02, 0.02, 0.0], 1e-6);
    assert_approx_rgba(day_0.mpc_light_color, [1.0, 0.98, 0.94, 1.0], 1e-6);
    assert_approx_rgba(night_0.mpc_light_color, [0.02, 0.02, 0.02, 0.0], 1e-6);
    assert_approx_rgba(
        day_0.fog_dir_inscatter_color.expect("saved dir inscatter"),
        vanilla_dir_inscatter,
        1e-6,
    );

    // At `alpha == 0.5`, check exact midpoints including `MPC_TOD.LightColor.a` (`1.0 -> 0.22` & `0.0 -> 0.22`).
    let day_mid: BloodEclipseLightFrame = compute_blood_eclipse_light_frame(day_vanilla, 0.5);
    let night_mid: BloodEclipseLightFrame = compute_blood_eclipse_light_frame(night_vanilla, 0.5);
    assert_approx_rgba(day_mid.dir_color, [0.98, 0.64, 0.59, 1.0], 1e-5);
    assert_approx_rgba(day_mid.sky_color, [0.665, 0.475, 0.48, 1.0], 1e-5);
    assert_approx_rgba(
        day_mid.fog_inscatter_color,
        [0.529, 0.497, 0.477, 1.0],
        1e-5,
    );
    assert_approx_rgba(
        day_mid
            .fog_dir_inscatter_color
            .expect("saved dir inscatter"),
        [0.185, 0.136, 0.0715, 1.0],
        1e-5,
    );
    assert_approx_rgba(day_mid.mpc_light_color, [0.76, 0.56, 0.535, 0.61], 1e-5);
    assert_approx_rgba(night_mid.mpc_light_color, [0.27, 0.08, 0.075, 0.11], 1e-5);

    // At `alpha == 1.0`, Day and Night converge to IDENTICAL Blood-Eclipse targets!
    let day_1: BloodEclipseLightFrame = compute_blood_eclipse_light_frame(day_vanilla, 1.0);
    let night_1: BloodEclipseLightFrame = compute_blood_eclipse_light_frame(night_vanilla, 1.0);
    assert_eq!(day_1, night_1);
    assert_approx_f32(day_1.dir_intensity, 2.60, 1e-6);
    assert_approx_rgba(day_1.dir_color, HELL_DIR_LIGHT_TARGET_RGBA, 1e-6);
    assert_approx_f32(day_1.sky_intensity, 0.55, 1e-6);
    assert_approx_rgba(day_1.sky_color, HELL_SKY_LIGHT_TARGET_RGBA, 1e-6);
    assert_approx_rgba(
        day_1.fog_inscatter_color,
        HELL_FOG_INSCATTER_TARGET_RGBA,
        1e-6,
    );
    assert_approx_rgba(
        day_1.fog_dir_inscatter_color.expect("saved dir inscatter"),
        HELL_FOG_DIR_INSCATTER_TARGET_RGBA,
        1e-6,
    );
    assert_approx_rgba(
        day_1.mpc_light_color,
        HELL_MPC_LIGHT_COLOR_TARGET_RGBA,
        1e-6,
    );
    assert_approx_f32(day_1.mpc_light_color[3], 0.22, 1e-6);

    // Non-finite `saved_dir_inscatter` is filtered out safely (`None`).
    let bad_inscatter: VanillaLightingSnapshot = VanillaLightingSnapshot {
        saved_dir_inscatter: Some([f32::NAN, 0.25, 0.125, 1.0]),
        ..day_vanilla
    };
    assert_eq!(
        compute_blood_eclipse_light_frame(bad_inscatter, 1.0).fog_dir_inscatter_color,
        None
    );
    assert!(is_valid_linear_color(HELL_DIR_LIGHT_TARGET_RGBA));
    assert!(!is_valid_linear_color([0.1, f32::INFINITY, 0.1, 1.0]));
    assert!(is_valid_rotator([-34.65, -135.0, 0.0]));
    assert!(!is_valid_rotator([-34.65, f32::NAN, 0.0]));
}

#[test]
fn quat_yaw_extraction_matches_ue4_rotator_convention() {
    // Identity -> 0 deg.
    assert_approx_f32(
        extract_yaw_deg_from_quat([0.0, 0.0, 0.0, 1.0]).expect("identity"),
        0.0,
        1e-5,
    );
    // Approach (`-45.0°`) & Departure / Expanse (`-80.43°`), including non-unit scale invariance.
    assert_approx_f32(
        extract_yaw_deg_from_quat(pure_z_yaw_quat(-45.0)).expect("approach"),
        -45.0,
        1e-4,
    );
    let dep_q: [f32; 4] = pure_z_yaw_quat(-80.43);
    assert_approx_f32(
        extract_yaw_deg_from_quat(dep_q).expect("departure"),
        -80.43,
        1e-4,
    );
    assert_approx_f32(
        extract_yaw_deg_from_quat([
            dep_q[0] * 3.5,
            dep_q[1] * 3.5,
            dep_q[2] * 3.5,
            dep_q[3] * 3.5,
        ])
        .expect("scaled quat"),
        -80.43,
        1e-4,
    );
    // Cardinal & ±180° boundary angles.
    assert_approx_f32(
        extract_yaw_deg_from_quat(pure_z_yaw_quat(90.0)).expect("+90"),
        90.0,
        1e-4,
    );
    assert_approx_f32(
        extract_yaw_deg_from_quat(pure_z_yaw_quat(-90.0)).expect("-90"),
        -90.0,
        1e-4,
    );
    assert_approx_f32(
        extract_yaw_deg_from_quat(pure_z_yaw_quat(180.0)).expect("180"),
        180.0,
        1e-4,
    );
    // Rejects zero / non-finite quaternions.
    assert_eq!(extract_yaw_deg_from_quat([0.0, 0.0, 0.0, 0.0]), None);
    assert_eq!(extract_yaw_deg_from_quat([f32::NAN, 0.0, 0.0, 1.0]), None);
    assert_eq!(
        extract_yaw_deg_from_quat([0.0, 0.0, f32::INFINITY, 1.0]),
        None
    );
}

#[test]
fn shortest_arc_rotator_interpolation_across_all_three_maps_and_180_seam() {
    // Angle normalization covers `(-180, 180]` including exact boundaries & multi-turn inputs.
    assert_approx_f32(normalize_angle_deg(-180.0), 180.0, 1e-6);
    assert_approx_f32(normalize_angle_deg(180.0), 180.0, 1e-6);
    assert_approx_f32(normalize_angle_deg(-194.06), 165.94, 1e-4);
    assert_approx_f32(normalize_angle_deg(360.0), 0.0, 1e-6);
    assert_approx_f32(normalize_angle_deg(-540.0), 180.0, 1e-6);
    assert_approx_f32(normalize_angle_deg(f32::NAN), 0.0, 1e-6);

    // 1. Approach: `sky_yaw = -45.0°` -> target `(-34.65°, -135.00°, 0.0°)` from `(-46.00°, -170.00°, 0.0°)`.
    let approach_def: [f32; 3] = [-46.0, -170.0, 0.0];
    let approach_target: [f32; 3] = compute_black_sun_rotation(Some(-45.0), approach_def);
    assert_approx_rot(approach_target, [-34.65, -135.0, 0.0], 1e-4);
    let approach_mid: [f32; 3] = lerp_rotator_shortest(approach_def, approach_target, 0.5);
    assert_approx_rot(approach_mid, [-40.325, -152.5, 0.0], 1e-4);

    // 2. Departure: `sky_yaw = -80.43°` -> target `(-34.65°, -170.43°, 0.0°)`.
    //    Test BOTH raw `-194.06°` and wrapped `+165.94°` vanilla yaw across the `±180°` seam!
    let departure_def_raw: [f32; 3] = [-66.54, -194.06, 66.68];
    let departure_def_wrapped: [f32; 3] = [-66.54, 165.94, 66.68];
    let departure_target: [f32; 3] = compute_black_sun_rotation(Some(-80.43), departure_def_raw);
    assert_approx_rot(departure_target, [-34.65, -170.43, 0.0], 1e-4);

    let dep_mid_raw: [f32; 3] = lerp_rotator_shortest(departure_def_raw, departure_target, 0.5);
    let dep_mid_wrap: [f32; 3] =
        lerp_rotator_shortest(departure_def_wrapped, departure_target, 0.5);
    // Shortest yaw arc is `+23.63°` (`+165.94° + 11.815° = +177.755°`), NOT `-336.37°`!
    assert_approx_rot(dep_mid_raw, [-50.595, 177.755, 33.34], 1e-3);
    assert_approx_rot(dep_mid_wrap, dep_mid_raw, 1e-4);
    // At `t = 0.75`, yaw crosses `+180° -> -176.3375°` smoothly.
    let dep_q3: [f32; 3] = lerp_rotator_shortest(departure_def_wrapped, departure_target, 0.75);
    assert_approx_rot(dep_q3, [-42.6225, -176.3375, 16.67], 1e-3);
    assert_approx_rot(
        lerp_rotator_shortest(departure_def_raw, departure_target, 1.0),
        departure_target,
        1e-4,
    );
    // Exact `from` preserved verbatim at `t == 0.0`.
    assert_eq!(
        lerp_rotator_shortest(departure_def_raw, departure_target, 0.0),
        departure_def_raw
    );

    // 3. Expanse: `sky_yaw = -80.43°` -> target `(-34.65°, -170.43°, 0.0°)` from `(-29.38°, -152.44°, 0.0°)`.
    let expanse_def: [f32; 3] = [-29.38, -152.44, 0.0];
    let expanse_target: [f32; 3] = compute_black_sun_rotation(Some(-80.43), expanse_def);
    assert_approx_rot(expanse_target, [-34.65, -170.43, 0.0], 1e-4);
    let expanse_mid: [f32; 3] = lerp_rotator_shortest(expanse_def, expanse_target, 0.5);
    assert_approx_rot(expanse_mid, [-32.015, -161.435, 0.0], 1e-4);

    // Direct `±180°` wrap symmetry (`+170° -> -170°` crosses `+180°`, `-170° -> +170°` crosses `180°`).
    let seam_fwd: [f32; 3] = lerp_rotator_shortest([0.0, 170.0, 0.0], [0.0, -170.0, 0.0], 0.5);
    let seam_rev: [f32; 3] = lerp_rotator_shortest([0.0, -170.0, 0.0], [0.0, 170.0, 0.0], 0.5);
    assert_approx_rot(seam_fwd, [0.0, 180.0, 0.0], 1e-4);
    assert_approx_rot(seam_rev, [0.0, 180.0, 0.0], 1e-4);

    // Graceful fallback when `BP_SkyDome_C` is not yet cached (`None` keeps `default_rot.yaw`).
    let fallback_rot: [f32; 3] = compute_black_sun_rotation(None, approach_def);
    assert_approx_rot(
        fallback_rot,
        [
            HELL_DIR_LIGHT_TARGET_PITCH_DEG,
            approach_def[1],
            HELL_DIR_LIGHT_TARGET_ROLL_DEG,
        ],
        1e-4,
    );
}

#[test]
fn pre_restore_and_fade_out_edges_track_day_to_night_and_leave_zero_residual_tint() {
    // Full end-to-end simulation of `on_update_tod_pre` + `orig_UpdateTimeOfDayEffects`
    // (`FInterpTo`) + `on_update_tod_post` + GPU render-proxy latching across:
    //   Phase 1: Day fade-in (`DirInt 8.0 -> 2.60`, `SkyInt 1.0 -> 0.55`)
    //   Phase 2: Live Day -> Night transition WHILE active (`alpha == 1.0` stays locked at `2.60`/`0.55`)
    //   Phase 3: Fade-out (`1.0 -> 0.0`) verifying exact live Night (`0.0`/`1.0`), exact
    //            `DefaultLightRotation`, exact `saved_dir_inscatter`, and zero dirty flags!
    let finterp_to = |current: f32, target: f32, dt: f32, speed: f32| -> f32 {
        current + (target - current) * (dt * speed).min(1.0)
    };
    let set_float_with_ucomiss = |cpu: &mut f32, gpu: &mut f32, new_val: f32| {
        if (*cpu - new_val).abs() > f32::EPSILON {
            *cpu = new_val;
            *gpu = new_val;
        }
    };

    let default_rot: [f32; 3] = [-66.54, -194.06, 66.68];
    let vanilla_dir_inscatter: [f32; 4] = [0.25, 0.25, 0.125, 1.0];
    let dummy_tracked: TrackedUObject = TrackedUObject {
        ptr: 0x2000_0100,
        weak: UeFWeakObjectPtr {
            object_index: 7,
            object_serial_number: 3,
        },
    };

    let mut lighting: HellLightingState = HellLightingState::default();
    assert!(!lighting.is_dirty());

    let mut cpu_dir: f32 = 8.0;
    let mut gpu_dir: f32 = 8.0;
    let mut cpu_sky: f32 = 1.0;
    let mut gpu_sky: f32 = 1.0;
    let mut gpu_dir_col: [f32; 4] = [1.0, 0.98, 0.94, 1.0];
    let mut gpu_sky_col: [f32; 4] = [0.75, 0.75, 0.75, 1.0];
    let mut gpu_dir_rot: [f32; 3] = default_rot;
    let mut gpu_fog_inscatter: [f32; 4] = [1.0, 0.98, 0.94, 1.0];
    let mut gpu_fog_dir_inscatter: [f32; 4] = vanilla_dir_inscatter;
    let mut gpu_mpc_col: [f32; 4] = [1.0, 0.98, 0.94, 1.0];

    let mut progress: f32 = 0.0;
    let dt: f32 = 1.0 / 30.0;

    // 90 Day ticks (active) + 120 Night ticks (live TOD shift while active) + 90 fade-out ticks.
    for tick in 0..300 {
        let want_active: bool = tick < 210;
        let is_night: bool = tick >= 90;
        let tod_dir_target: f32 = if is_night { 0.0 } else { 8.0 };
        let tod_sky_target: f32 = 1.0;
        let tod_dir_col: [f32; 4] = if is_night {
            [0.02, 0.02, 0.02, 0.0]
        } else {
            [1.0, 0.98, 0.94, 1.0]
        };
        let tod_sky_col: [f32; 4] = if is_night {
            [0.085, 0.085, 0.085, 1.0]
        } else {
            [0.75, 0.75, 0.75, 1.0]
        };

        // Pre-hook restores vanilla `FInterpTo` intensities before `orig_UpdateTimeOfDayEffects`.
        if lighting.dir_intensity.active {
            cpu_dir = lighting.dir_intensity.last_vanilla;
        }
        if lighting.sky_intensity.active {
            cpu_sky = lighting.sky_intensity.last_vanilla;
        }

        // Native `UpdateTimeOfDayEffects`.
        let next_dir: f32 = finterp_to(cpu_dir, tod_dir_target, dt, 2.0);
        set_float_with_ucomiss(&mut cpu_dir, &mut gpu_dir, next_dir);
        gpu_dir_col = tod_dir_col;
        let next_sky: f32 = finterp_to(cpu_sky, tod_sky_target, dt, 2.0);
        set_float_with_ucomiss(&mut cpu_sky, &mut gpu_sky, next_sky);
        gpu_sky_col = tod_sky_col;
        gpu_fog_inscatter = tod_dir_col;
        gpu_mpc_col = tod_dir_col;

        // Post-hook steps cubic-eased alpha.
        progress = step_visual_alpha(progress, want_active, dt);
        let alpha: f32 = if !want_active && progress <= HELL_VISUAL_EPSILON {
            0.0
        } else {
            smoothstep_01(progress)
        };

        if alpha > HELL_VISUAL_EPSILON {
            if lighting.saved_dir_inscatter.is_none() {
                lighting.saved_dir_inscatter = Some(gpu_fog_dir_inscatter);
            }
            let frame: BloodEclipseLightFrame = compute_blood_eclipse_light_frame(
                VanillaLightingSnapshot {
                    dir_intensity: cpu_dir,
                    dir_color: tod_dir_col,
                    default_dir_rotation: default_rot,
                    sky_intensity: cpu_sky,
                    sky_color: tod_sky_col,
                    saved_dir_inscatter: lighting.saved_dir_inscatter,
                    sky_yaw_deg: Some(-80.43),
                },
                alpha,
            );
            let vanilla_dir_int: f32 = cpu_dir;
            let vanilla_sky_int: f32 = cpu_sky;
            set_float_with_ucomiss(&mut cpu_dir, &mut gpu_dir, frame.dir_intensity);
            gpu_dir_col = frame.dir_color;
            gpu_dir_rot = frame.dir_rotation;
            set_float_with_ucomiss(&mut cpu_sky, &mut gpu_sky, frame.sky_intensity);
            gpu_sky_col = frame.sky_color;
            gpu_fog_inscatter = frame.fog_inscatter_color;
            if let Some(dir_inscatter) = frame.fog_dir_inscatter_color {
                gpu_fog_dir_inscatter = dir_inscatter;
            }
            gpu_mpc_col = frame.mpc_light_color;

            lighting.dir_intensity = InterpFloatOverride {
                comp: dummy_tracked,
                last_vanilla: vanilla_dir_int,
                last_applied: frame.dir_intensity,
                active: true,
            };
            lighting.sky_intensity = InterpFloatOverride {
                comp: dummy_tracked,
                last_vanilla: vanilla_sky_int,
                last_applied: frame.sky_intensity,
                active: true,
            };
            lighting.override_active = true;
        } else if lighting.is_dirty() {
            // Exact restore edge transition (`alpha <= 0.001`).
            if lighting.dir_intensity.active {
                let fresh_dir: f32 = cpu_dir;
                cpu_dir = lighting.dir_intensity.last_applied;
                set_float_with_ucomiss(&mut cpu_dir, &mut gpu_dir, fresh_dir);
                gpu_dir_col = tod_dir_col;
                lighting.dir_intensity.active = false;
            }
            if lighting.sky_intensity.active {
                let fresh_sky: f32 = cpu_sky;
                cpu_sky = lighting.sky_intensity.last_applied;
                set_float_with_ucomiss(&mut cpu_sky, &mut gpu_sky, fresh_sky);
                gpu_sky_col = tod_sky_col;
                lighting.sky_intensity.active = false;
            }
            if lighting.override_active {
                gpu_dir_rot = default_rot;
                gpu_fog_inscatter = tod_dir_col;
                gpu_mpc_col = tod_dir_col;
                lighting.override_active = false;
            }
            if let Some(saved) = lighting.saved_dir_inscatter.take() {
                gpu_fog_dir_inscatter = saved;
            }
        }

        // Verify Day steady state (tick 89) and Night steady state (tick 209) are IDENTICAL!
        if tick == 89 || tick == 209 {
            assert_approx_f32(gpu_dir, 2.60, 1e-5);
            assert_approx_f32(gpu_sky, 0.55, 1e-5);
            assert_approx_rgba(gpu_dir_col, HELL_DIR_LIGHT_TARGET_RGBA, 1e-5);
            assert_approx_rgba(gpu_sky_col, HELL_SKY_LIGHT_TARGET_RGBA, 1e-5);
            assert_approx_rot(gpu_dir_rot, [-34.65, -170.43, 0.0], 1e-3);
            assert_approx_rgba(gpu_fog_inscatter, HELL_FOG_INSCATTER_TARGET_RGBA, 1e-5);
            assert_approx_rgba(
                gpu_fog_dir_inscatter,
                HELL_FOG_DIR_INSCATTER_TARGET_RGBA,
                1e-5,
            );
            assert_approx_rgba(gpu_mpc_col, HELL_MPC_LIGHT_COLOR_TARGET_RGBA, 1e-5);
            assert!(lighting.is_dirty());
        }
    }

    // After fade-out completes, EVERY channel matches exact live Night vanilla with zero dirty state!
    assert_eq!(progress, 0.0);
    assert!(!lighting.is_dirty());
    assert!(lighting.saved_dir_inscatter.is_none());
    assert_approx_f32(cpu_dir, 0.0, 1e-3);
    assert_approx_f32(gpu_dir, 0.0, 1e-3);
    assert_approx_f32(cpu_sky, 1.0, 1e-5);
    assert_approx_f32(gpu_sky, 1.0, 1e-5);
    assert_approx_rgba(gpu_dir_col, [0.02, 0.02, 0.02, 0.0], 1e-6);
    assert_approx_rgba(gpu_sky_col, [0.085, 0.085, 0.085, 1.0], 1e-6);
    assert_eq!(gpu_dir_rot, default_rot);
    assert_approx_rgba(gpu_fog_inscatter, [0.02, 0.02, 0.02, 0.0], 1e-6);
    assert_approx_rgba(gpu_fog_dir_inscatter, vanilla_dir_inscatter, 1e-6);
    assert_approx_rgba(gpu_mpc_col, [0.02, 0.02, 0.02, 0.0], 1e-6);

    // And note `lerp_linear_color` directly handles RGBA fade-out to exact endpoints.
    assert_approx_rgba(
        lerp_linear_color(
            [0.02, 0.02, 0.02, 0.0],
            HELL_MPC_LIGHT_COLOR_TARGET_RGBA,
            0.0,
        ),
        [0.02, 0.02, 0.02, 0.0],
        1e-6,
    );
}

#[test]
fn non_finite_lighting_and_post_process_float_guards_reject_nan_and_infinity() {
    let dummy_comp: TrackedUObject = TrackedUObject {
        ptr: 0x2000_0500,
        weak: UeFWeakObjectPtr {
            object_index: 5,
            object_serial_number: 2,
        },
    };

    // 1. `plan_pre_tod_restore_float` (`restore_interp_float_before_tod`):
    let active_valid: InterpFloatOverride = InterpFloatOverride {
        comp: dummy_comp,
        last_vanilla: 8.0,
        last_applied: 2.6,
        active: true,
    };
    assert_eq!(plan_pre_tod_restore_float(&active_valid), Some(8.0));
    let inactive_valid: InterpFloatOverride = InterpFloatOverride {
        active: false,
        ..active_valid
    };
    assert_eq!(plan_pre_tod_restore_float(&inactive_valid), None);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let poisoned: InterpFloatOverride = InterpFloatOverride {
            last_vanilla: bad,
            ..active_valid
        };
        assert_eq!(plan_pre_tod_restore_float(&poisoned), None);
    }

    // 2. `try_compute_finite_light_intensity` (`apply_or_restore_blood_eclipse_lighting`):
    assert_approx_f32(
        try_compute_finite_light_intensity(8.0, HELL_DIR_LIGHT_TARGET_INTENSITY, 0.5)
            .expect("finite midpoint"),
        5.30,
        1e-5,
    );
    assert_approx_f32(
        try_compute_finite_light_intensity(1.0, HELL_SKY_LIGHT_TARGET_INTENSITY, 1.0)
            .expect("finite target"),
        0.55,
        1e-6,
    );
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(
            try_compute_finite_light_intensity(bad, HELL_DIR_LIGHT_TARGET_INTENSITY, 0.5),
            None
        );
        assert_eq!(try_compute_finite_light_intensity(8.0, bad, 0.5), None);
        assert_eq!(
            try_compute_finite_light_intensity(8.0, HELL_DIR_LIGHT_TARGET_INTENSITY, bad),
            None
        );
    }
    // Intermediate subtraction overflow (`f32::MAX - (-f32::MAX) = +Inf`) is also rejected.
    assert_eq!(
        try_compute_finite_light_intensity(-f32::MAX, f32::MAX, 0.5),
        None
    );

    // 3. `plan_flush_restore_intensity` (`flush_restore_blood_eclipse_lighting`):
    assert_eq!(
        plan_flush_restore_intensity(8.0, 2.6),
        Some((Some(2.6), 8.0))
    );
    assert_eq!(
        plan_flush_restore_intensity(0.0, 2.6),
        Some((Some(2.6), 0.0))
    );
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        // Non-finite `last_applied` skips priming poisoned float while still flushing finite vanilla.
        assert_eq!(plan_flush_restore_intensity(8.0, bad), Some((None, 8.0)));
        // Non-finite `fresh_vanilla` skips both priming and setter call cleanly.
        assert_eq!(plan_flush_restore_intensity(bad, 2.6), None);
        assert_eq!(plan_flush_restore_intensity(bad, bad), None);
    }

    // 4. `compute_post_process_blend_weight` (`write_post_process_weight`):
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(compute_post_process_blend_weight(bad), None);
    }
    assert_eq!(compute_post_process_blend_weight(0.0), Some((0.0, false)));
    assert_eq!(compute_post_process_blend_weight(-0.5), Some((0.0, false)));
    assert_eq!(
        compute_post_process_blend_weight(HELL_VISUAL_EPSILON),
        Some((0.0, false))
    );
    let (mid_weight, mid_enabled): (f32, bool) =
        compute_post_process_blend_weight(0.5).expect("finite 0.5");
    assert!(mid_enabled);
    assert_approx_f32(mid_weight, 0.5 * HELL_POST_PROCESS_MAX_WEIGHT, 1e-6);
    let (max_weight, max_enabled): (f32, bool) =
        compute_post_process_blend_weight(2.0).expect("clamped > 1.0");
    assert!(max_enabled);
    assert_approx_f32(max_weight, HELL_POST_PROCESS_MAX_WEIGHT, 1e-6);
}
