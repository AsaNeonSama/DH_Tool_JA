use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

use dh_client_totem_spells::consts::hell_manifest::MAX_APPEARANCE_UPDATES_PER_FRAME;
use dh_client_totem_spells::{
    build_derangement_indices, cancel_redundant_pending_restores, enqueue_unique_pending_restores,
    mark_disguise_applied_and_clear_pending_restore, mix_cast_seed, pick_fallback_role_index,
    take_staggered_applies, take_staggered_restores, AtomicReentrancyGuard, DisguiseTarget,
    DisguisedHumanEntry, HellAtmosphereState, HellLightingState, HellManifestState,
    InterpFloatOverride, LazyTrackedAsset, TrackedUObject, UeFWeakObjectPtr,
};

#[test]
fn derangement_has_zero_fixed_points_and_varies_per_observer() {
    assert_eq!(build_derangement_indices(0, 123), Vec::<usize>::new());
    assert_eq!(build_derangement_indices(1, 123), vec![0]);

    for count in 2..=8 {
        let mut distinct_perms: HashSet<Vec<usize>> = HashSet::new();
        for seed in 0..100u64 {
            let perm: Vec<usize> = build_derangement_indices(count, seed.wrapping_mul(0x9E37_79B9));
            assert_eq!(perm.len(), count);

            // Must be a true derangement (zero fixed points).
            for (slot, &mapped) in perm.iter().enumerate() {
                assert_ne!(
                    slot, mapped,
                    "fixed point at slot {slot} for count={count}, seed={seed}"
                );
            }

            // Must be a bijection over `0..count`.
            let mut sorted: Vec<usize> = perm.clone();
            sorted.sort_unstable();
            let expected: Vec<usize> = (0..count).collect();
            assert_eq!(sorted, expected);

            distinct_perms.insert(perm);
        }

        // For count >= 3, multiple distinct derangements must be produced across seeds.
        if count >= 3 {
            assert!(
                distinct_perms.len() >= 2,
                "expected varied derangements for count={count}"
            );
        }
    }

    // Two different clients (different salts) observing the same cast get different seeds.
    let cast_bits: u32 = 123.456_f32.to_bits();
    let seed_a: u64 = mix_cast_seed(0x1111_2222_3333_4444, 0x2000_0000, 0x3000_1000, cast_bits);
    let seed_b: u64 = mix_cast_seed(0x5555_6666_7777_8888, 0x2000_0000, 0x3000_2000, cast_bits);
    assert_ne!(seed_a, seed_b);
}

#[test]
fn fallback_role_picker_avoids_current_role() {
    assert_eq!(pick_fallback_role_index(0, None, 42), None);
    assert_eq!(pick_fallback_role_index(1, Some(0), 42), Some(0));

    for role_count in [2usize, 3, 8] {
        for cur in 0..role_count {
            for seed in 0..50u64 {
                let picked: usize =
                    pick_fallback_role_index(role_count, Some(cur), seed).expect("role index");
                assert!(picked < role_count);
                assert_ne!(picked, cur);
            }
        }
    }
}

#[test]
fn staggered_appearance_updates_cap_at_one_per_frame_and_cancel_rapid_cabin_reentry() {
    let make_tracked = |id: usize| -> TrackedUObject {
        TrackedUObject {
            ptr: 0x2000_0000 + id * 0x100,
            weak: UeFWeakObjectPtr {
                object_index: i32::try_from(id).expect("small id"),
                object_serial_number: i32::try_from(id + 100).expect("small serial"),
            },
        }
    };
    let mut disguised: Vec<DisguisedHumanEntry> = (1..=7)
        .map(|id: usize| DisguisedHumanEntry {
            human: make_tracked(id),
            disguise: DisguiseTarget::PlayerState(make_tracked(id + 10)),
            mesh_applied: false,
        })
        .collect();
    let mut pending_restores: Vec<DisguisedHumanEntry> = Vec::new();

    // Applying 7 crewmates executes strictly 1 per frame (takes 7 frames, eliminating 7x hitch).
    for frame in 0..7 {
        let batch: Vec<DisguisedHumanEntry> = take_staggered_applies(
            &mut disguised,
            &mut pending_restores,
            MAX_APPEARANCE_UPDATES_PER_FRAME,
            |_| true,
        );
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].human.ptr, make_tracked(frame + 1).ptr);
    }
    assert!(disguised.iter().all(|e| e.mesh_applied));
    assert_eq!(
        take_staggered_applies(
            &mut disguised,
            &mut pending_restores,
            MAX_APPEARANCE_UPDATES_PER_FRAME,
            |_| true,
        ),
        Vec::new()
    );

    // Entering ship cabin queues all 7 into `pending_restores` (deduplicated) and restores 1/frame.
    enqueue_unique_pending_restores(&mut pending_restores, &mut disguised);
    assert_eq!(pending_restores.len(), 7);
    assert!(disguised.iter().all(|e| !e.mesh_applied));

    // Drain 2 frames of restores (crewmates 1 and 2 restored); 5 remain queued.
    let r1: Vec<DisguisedHumanEntry> = take_staggered_restores(
        &mut pending_restores,
        MAX_APPEARANCE_UPDATES_PER_FRAME,
        |_| true,
        |_| true,
    );
    let r2: Vec<DisguisedHumanEntry> = take_staggered_restores(
        &mut pending_restores,
        MAX_APPEARANCE_UPDATES_PER_FRAME,
        |_| true,
        |_| true,
    );
    assert_eq!(r1.len(), 1);
    assert_eq!(r2.len(), 1);
    assert_eq!(pending_restores.len(), 5);

    // Rapidly stepping back out of cabin during the same cast cancels the 5 still-queued restores
    // (marking them `mesh_applied = true` again) so only crewmates 1 and 2 need re-applying!
    cancel_redundant_pending_restores(&mut pending_restores, &mut disguised);
    assert_eq!(pending_restores, Vec::new());
    assert_eq!(disguised.iter().filter(|e| e.mesh_applied).count(), 5);
    assert_eq!(disguised.iter().filter(|e| !e.mesh_applied).count(), 2);

    // Dead entries in `pending_restores` are skipped without wasting a frame's appearance budget.
    pending_restores.push(disguised[0]);
    pending_restores.push(disguised[1]);
    let dead_ptr: usize = disguised[0].human.ptr;
    let live_batch: Vec<DisguisedHumanEntry> = take_staggered_restores(
        &mut pending_restores,
        MAX_APPEARANCE_UPDATES_PER_FRAME,
        |entry: DisguisedHumanEntry| entry.human.ptr != dead_ptr,
        |_| true,
    );
    assert_eq!(live_batch.len(), 1);
    assert_eq!(live_batch[0].human.ptr, disguised[1].human.ptr);
    assert_eq!(pending_restores, Vec::new());

    // Quick recast regression (#149): Cast 1 queued crewmates 1..=3 into `pending_restores`, then
    // Cast 2 enrolls living crewmates 1 & 2 (`mesh_applied = false`) while crewmate 3 died/left.
    let mut cast1_disguised: Vec<DisguisedHumanEntry> = (1..=3)
        .map(|id: usize| DisguisedHumanEntry {
            human: make_tracked(id),
            disguise: DisguiseTarget::PlayerState(make_tracked(id + 20)),
            mesh_applied: true,
        })
        .collect();
    let mut recast_pending: Vec<DisguisedHumanEntry> = Vec::new();
    enqueue_unique_pending_restores(&mut recast_pending, &mut cast1_disguised);
    assert_eq!(recast_pending.len(), 3);

    let mut cast2_disguised: Vec<DisguisedHumanEntry> = (1..=2)
        .map(|id: usize| DisguisedHumanEntry {
            human: make_tracked(id),
            disguise: DisguiseTarget::PlayerState(make_tracked(id + 30)),
            mesh_applied: false,
        })
        .collect();

    // 1. If `intercept_init_appearance` applies Cast 2 disguise on crewmate 1 early, it flips
    //    `mesh_applied = true` AND removes crewmate 1 from `pending_restores` so no stale Cast 1
    //    restore can ever revert crewmate 1 back to real mesh while `mesh_applied == true`.
    mark_disguise_applied_and_clear_pending_restore(
        &mut cast2_disguised,
        &mut recast_pending,
        make_tracked(1).ptr,
    );
    assert!(cast2_disguised[0].mesh_applied);
    assert!(recast_pending
        .iter()
        .all(|e| e.human.ptr != make_tracked(1).ptr));

    // 2. Orphan Cast 1 crewmate 3 (NOT in `cast2_disguised`) is restored first, while crewmate 2
    //    stays safely in `recast_pending` until either overwritten directly or restored on cabin entry.
    let orphan_restore: Vec<DisguisedHumanEntry> = take_staggered_restores(
        &mut recast_pending,
        MAX_APPEARANCE_UPDATES_PER_FRAME,
        |_| true,
        |entry: DisguisedHumanEntry| {
            !cast2_disguised
                .iter()
                .any(|cur| cur.human.ptr == entry.human.ptr)
        },
    );
    assert_eq!(orphan_restore.len(), 1);
    assert_eq!(orphan_restore[0].human.ptr, make_tracked(3).ptr);
    assert_eq!(recast_pending.len(), 1);
    assert_eq!(recast_pending[0].human.ptr, make_tracked(2).ptr);

    // 2b. Stepping into and out of a cabin mid-recast must NOT cancel crewmate 2's stale Cast 1
    //     `pending_restores` entry as if Cast 2 were already applied (disguise targets differ!).
    cancel_redundant_pending_restores(&mut recast_pending, &mut cast2_disguised);
    assert_eq!(recast_pending.len(), 1);
    assert_eq!(recast_pending[0].human.ptr, make_tracked(2).ptr);
    assert!(!cast2_disguised[1].mesh_applied);

    // 3. Staggered apply for crewmate 2 overwrites directly AND clears crewmate 2 from `recast_pending`.
    let cast2_apply: Vec<DisguisedHumanEntry> = take_staggered_applies(
        &mut cast2_disguised,
        &mut recast_pending,
        MAX_APPEARANCE_UPDATES_PER_FRAME,
        |_| true,
    );
    assert_eq!(cast2_apply.len(), 1);
    assert_eq!(cast2_apply[0].human.ptr, make_tracked(2).ptr);
    assert!(cast2_disguised[1].mesh_applied);
    assert_eq!(recast_pending, Vec::new());
}

#[test]
fn atomic_reentrancy_guard_blocks_recursion_and_clears_on_drop_and_unwind() {
    let busy: AtomicBool = AtomicBool::new(false);

    // Outer acquisition succeeds; recursive re-entry short-circuits with `None`.
    {
        let outer: AtomicReentrancyGuard<'_> =
            AtomicReentrancyGuard::try_acquire(&busy).expect("outer guard acquires");
        assert!(busy.load(Ordering::Acquire));
        assert!(AtomicReentrancyGuard::try_acquire(&busy).is_none());
        drop(outer);
    }
    assert!(!busy.load(Ordering::Acquire));

    // Subsequent acquisition succeeds cleanly after drop.
    let second: AtomicReentrancyGuard<'_> =
        AtomicReentrancyGuard::try_acquire(&busy).expect("re-acquires after drop");
    assert!(busy.load(Ordering::Acquire));
    drop(second);
    assert!(!busy.load(Ordering::Acquire));

    // Panic unwind still drops the RAII guard and clears the busy flag.
    let panic_res: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        let _guarded: AtomicReentrancyGuard<'_> =
            AtomicReentrancyGuard::try_acquire(&busy).expect("acquires before panic");
        assert!(busy.load(Ordering::Acquire));
        panic!("simulated re-entrant panic");
    });
    assert!(panic_res.is_err());
    assert!(!busy.load(Ordering::Acquire));
    assert!(AtomicReentrancyGuard::try_acquire(&busy).is_some());
}

#[test]
fn reset_epoch_discards_stale_commits_and_preserves_live_hallucination_tables() {
    let tracked_human: TrackedUObject = TrackedUObject {
        ptr: 0x2000_0100,
        weak: UeFWeakObjectPtr {
            object_index: 11,
            object_serial_number: 5,
        },
    };
    let tracked_ps: TrackedUObject = TrackedUObject {
        ptr: 0x2000_0200,
        weak: UeFWeakObjectPtr {
            object_index: 12,
            object_serial_number: 6,
        },
    };
    let tracked_asset: TrackedUObject = TrackedUObject {
        ptr: 0x3000_0400,
        weak: UeFWeakObjectPtr {
            object_index: 99,
            object_serial_number: 7,
        },
    };

    let mut state: HellManifestState = HellManifestState::default();
    state.atmosphere.last_world = 0x1000_0000;
    state.atmosphere.visual_alpha = 0.75;
    state.atmosphere.assets.hell_sky_mat = LazyTrackedAsset {
        handle: tracked_asset,
        tried: true,
    };
    state.atmosphere.lighting.dir_intensity = InterpFloatOverride {
        comp: tracked_asset,
        last_vanilla: 8.0,
        last_applied: 2.6,
        active: true,
    };
    state.atmosphere.lighting.override_active = true;
    state.disguise_active = true;
    state.disguised.push(DisguisedHumanEntry {
        human: tracked_human,
        disguise: DisguiseTarget::PlayerState(tracked_ps),
        mesh_applied: true,
    });

    // 1. Taking atmosphere out leaves hallucination state live and untouched in the mutex.
    let (epoch0, mut taken_atmo): (u64, HellAtmosphereState) = state.take_atmosphere();
    assert_eq!(epoch0, 0);
    assert_eq!(taken_atmo.last_world, 0x1000_0000);
    assert!((taken_atmo.visual_alpha - 0.75).abs() < 1e-6);
    assert!(state.disguise_active);
    assert_eq!(state.disguised.len(), 1);
    assert_eq!(state.disguised[0].human, tracked_human);

    // Normal commit succeeds when `reset_epoch` is unchanged.
    taken_atmo.visual_alpha = 0.90;
    assert!(state.commit_atmosphere(epoch0, taken_atmo));
    assert!((state.atmosphere.visual_alpha - 0.90).abs() < 1e-6);

    // 2. Normal `take_lighting` / `commit_lighting` preserves sibling atmosphere fields.
    let (light_epoch, mut taken_light): (u64, HellLightingState) = state.take_lighting();
    assert_eq!(light_epoch, epoch0);
    assert!((state.atmosphere.visual_alpha - 0.90).abs() < 1e-6);
    taken_light.dir_intensity.last_vanilla = 6.5;
    assert!(state.commit_lighting(light_epoch, taken_light));
    assert!((state.atmosphere.lighting.dir_intensity.last_vanilla - 6.5).abs() < 1e-6);

    // 3. Intervening `reset_for_world` advances `reset_epoch`, preserves asset handle with
    //    `tried = false`, clears hallucination entries, and rejects stale `commit_lighting`.
    let (stale_light_epoch, stale_light): (u64, HellLightingState) = state.take_lighting();
    state.reset_for_world(0x2000_0000);
    assert_eq!(state.reset_epoch, stale_light_epoch + 1);
    assert_eq!(state.atmosphere.last_world, 0x2000_0000);
    assert_eq!(state.atmosphere.assets.hell_sky_mat.handle, tracked_asset);
    assert!(!state.atmosphere.assets.hell_sky_mat.tried);
    assert!(!state.disguise_active);
    assert_eq!(state.disguised, Vec::new());
    assert!(!state.commit_lighting(stale_light_epoch, stale_light));
    assert!(!state.atmosphere.lighting.dir_intensity.active);
    assert!(!state.atmosphere.lighting.override_active);

    // 4. Intervening `reset_for_shutdown` advances `reset_epoch` monotonically (never wraps back
    //    to `0`), clears all state including assets, and discards stale `commit_atmosphere`.
    state.atmosphere.visual_alpha = 0.60;
    let (stale_atmo_epoch, mut stale_atmo): (u64, HellAtmosphereState) = state.take_atmosphere();
    stale_atmo.visual_alpha = 1.0;
    state.reset_for_shutdown();
    assert_eq!(state.reset_epoch, stale_atmo_epoch + 1);
    assert_eq!(state.atmosphere, HellAtmosphereState::default());
    assert!(!state.commit_atmosphere(stale_atmo_epoch, stale_atmo));
    assert_eq!(state.atmosphere, HellAtmosphereState::default());

    // Repeated shutdown keeps `reset_epoch` strictly increasing.
    let epoch_after_first_shutdown: u64 = state.reset_epoch;
    state.reset_for_shutdown();
    assert_eq!(state.reset_epoch, epoch_after_first_shutdown + 1);
}
