//! Explorer-only per-observer randomized crewmate model and nameplate/spyglass hallucination.
//!
//! Uses vanilla `ADH_HumanCharacter::InitAppearance(fake_ps, false)` (`bReinitPose = false`) so
//! skeletal meshes and cosmetics swap atomically with zero T-pose/animation reset and zero
//! mutation of replicated `AvatarOverride (+0xC50)` or `NameOverride (+0xC60)`. Every cached
//! actor/player-state/role handle is validated exclusively through [`TrackedUObject`] (`FWeakObjectPtr`)
//! without dereferencing potentially GC-freed raw pointers.

use std::cell::Cell;

use crate::consts::hell_manifest::{
    HELL_HUMAN_RESCAN_INTERVAL_SEC, MAX_APPEARANCE_UPDATES_PER_FRAME, MAX_SCANNED_HUMANS,
    OFFSET_GAME_INSTANCE_PLAYER_ROLE_LIST, OFFSET_HUMAN_AVATAR_OVERRIDE,
    OFFSET_HUMAN_FP_SHADOW_MESH, OFFSET_HUMAN_LAST_PLAYER_STATE, OFFSET_HUMAN_MESH,
    OFFSET_PLAYER_STATE_SELECTED_ROLE, OFFSET_ROLE_DATA_TITLE, RVA_FSTRING_COPY_CTOR,
    RVA_FTEXT_TO_STRING, RVA_GET_DH_GAME_INSTANCE, RVA_PLAYER_STATE_GET_PLAYER_NAME,
    RVA_SET_MESH_TO_AVATAR,
};
use crate::consts::ue4::{
    OFFSET_CHARACTER_IS_HALLUCINATION, RVA_CHARACTER_IS_ALIVE,
    RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS, RVA_HUMAN_CHARACTER_STATIC_CLASS,
};
use crate::grimoire::ue4_ui::{is_plausible_aligned_ptr, query_static_class};
use crate::hell_manifest::{
    build_derangement_indices, cancel_redundant_pending_restores, client_random_salt,
    enqueue_unique_pending_restores, free_ue_tarray,
    mark_disguise_applied_and_clear_pending_restore, mix_cast_seed, orig_init_appearance_addr,
    pick_fallback_role_index, resolve_tracked_uobject, should_apply_hell_hallucination,
    state_mutex, take_staggered_applies, take_staggered_restores, track_live_uobject,
};
use crate::spells::is_uobject_alive;
use crate::structs::hell_manifest::{
    ActiveHellSpell, DisguiseTarget, DisguisedHumanEntry, HallucinationSyncContext,
    HellManifestState, LocalFaction, TrackedUObject,
};
use crate::structs::ue4::UeTArrayUsize;

thread_local! {
    /// Re-entrancy guard preventing our own apply/restore `InitAppearance` calls from being
    /// re-intercepted by `detour_human_init_appearance`.
    static IN_INTERNAL_INIT_APPEARANCE: Cell<bool> = const { Cell::new(false) };
}

/// Synchronizes Explorer-only crewmate hallucination state on each game-thread tick.
pub(crate) fn sync_hallucination_state(ctx: HallucinationSyncContext) {
    let HallucinationSyncContext {
        module_base,
        gs,
        world,
        local_human,
        local_is_alive,
        active_spell,
        in_ship_cabin,
        local_is_thrall,
        delta_seconds,
    } = ctx;

    let want_scramble: bool = local_human != 0
        && should_apply_hell_hallucination(
            active_spell.is_some(),
            local_is_alive,
            LocalFaction::from_is_thrall(local_is_thrall),
            in_ship_cabin,
        );

    if !want_scramble {
        // Stagger restores (`1` crewmate per frame) when entering a ship cabin, when the spell
        // ends, or when the local Explorer dies so skeletal/physics/cosmetic rebuilds never hitch.
        // Snapshot `pending_restores` under a brief lock, resolve UE4 weak refs completely outside
        // the mutex, then re-lock to dequeue only if `reset_epoch` is unchanged.
        let pending_snap: Option<(u64, Vec<DisguisedHumanEntry>)> = {
            let Ok(mut guard) = state_mutex().lock() else {
                return;
            };
            let clear_mapping: bool = active_spell.is_none();
            if guard.disguise_active || (clear_mapping && !guard.disguised.is_empty()) {
                guard.disguise_active = false;
                guard.human_scan_cooldown = 0.0;
                let HellManifestState {
                    ref mut pending_restores,
                    ref mut disguised,
                    ..
                } = *guard;
                enqueue_unique_pending_restores(pending_restores, disguised);
                if clear_mapping {
                    guard.active_cast_time_bits = 0;
                    guard.disguised.clear();
                }
            }
            if guard.pending_restores.is_empty() {
                None
            } else {
                Some((guard.reset_epoch, guard.pending_restores.clone()))
            }
        };
        let Some((epoch, snapshot_entries)): Option<(u64, Vec<DisguisedHumanEntry>)> = pending_snap
        else {
            return;
        };
        let live_ptrs: Vec<usize> = collect_live_human_ptrs(module_base, &snapshot_entries);
        let restore_batch: Vec<DisguisedHumanEntry> = {
            let Ok(mut guard) = state_mutex().lock() else {
                return;
            };
            if guard.reset_epoch != epoch || guard.pending_restores.is_empty() {
                return;
            }
            take_staggered_restores(
                &mut guard.pending_restores,
                MAX_APPEARANCE_UPDATES_PER_FRAME,
                |entry: DisguisedHumanEntry| live_ptrs.contains(&entry.human.ptr),
                |_entry: DisguisedHumanEntry| true,
            )
        };
        if !restore_batch.is_empty() {
            restore_disguised_humans(module_base, &restore_batch);
        }
        return;
    }

    let Some(spell): Option<ActiveHellSpell> = active_spell else {
        return;
    };
    let cast_bits: u32 = spell.cast_time.to_bits();
    let salt: u64 = client_random_salt();

    // Check if this is a brand-new cast (requires fresh seed & queueing stale prior restores)
    // or a cabin-exit / periodic scan.
    let (need_scan, cast_seed): (bool, u64) = {
        let Ok(mut guard) = state_mutex().lock() else {
            return;
        };
        if guard.active_cast_time_bits != cast_bits {
            guard.disguise_active = false;
            let HellManifestState {
                ref mut pending_restores,
                ref mut disguised,
                ..
            } = *guard;
            enqueue_unique_pending_restores(pending_restores, disguised);
            guard.disguised.clear();
            guard.active_cast_time_bits = cast_bits;
            guard.cast_seed = mix_cast_seed(salt, world, local_human, cast_bits);
            guard.human_scan_cooldown = 0.0;
        } else if !guard.disguise_active && !guard.pending_restores.is_empty() {
            // Re-entered off-cabin during the same cast before every queued restore drained:
            // keep any still-disguised crewmates in place without redundant `InitAppearance` calls.
            let HellManifestState {
                ref mut pending_restores,
                ref mut disguised,
                ..
            } = *guard;
            cancel_redundant_pending_restores(pending_restores, disguised);
        }

        let dt: f32 = if delta_seconds.is_finite() && delta_seconds > 0.0 {
            delta_seconds
        } else {
            0.0
        };
        let entering_scramble: bool = !guard.disguise_active;
        guard.disguise_active = true;
        guard.human_scan_cooldown -= dt;
        let scan_now: bool = entering_scramble || guard.human_scan_cooldown <= 0.0;
        if scan_now {
            guard.human_scan_cooldown = HELL_HUMAN_RESCAN_INTERVAL_SEC;
        }
        (scan_now, guard.cast_seed)
    };

    if need_scan {
        // Collect all other living non-hallucination `ADH_HumanCharacter` actors in the world.
        let others: Vec<(TrackedUObject, TrackedUObject)> =
            collect_other_living_humans(module_base, gs, local_human);
        let fallback_roles: Vec<TrackedUObject> = collect_player_role_list(module_base, gs);

        let scan_snapshot: Option<(u64, Vec<DisguisedHumanEntry>)> = {
            let Ok(guard) = state_mutex().lock() else {
                return;
            };
            if guard.disguise_active && guard.active_cast_time_bits == cast_bits {
                Some((guard.reset_epoch, guard.disguised.clone()))
            } else {
                None
            }
        };

        if let Some((epoch, prev_disguised)) = scan_snapshot {
            // Zero-deref prune and disguise planning completely OUTSIDE the mutex.
            let mut next_disguised: Vec<DisguisedHumanEntry> =
                Vec::with_capacity(prev_disguised.len().max(others.len()));
            let mut pruned_live_humans: Vec<DisguisedHumanEntry> = Vec::new();
            for entry in prev_disguised {
                if resolve_tracked_uobject(module_base, entry.human).is_none() {
                    continue;
                }
                if is_disguise_target_live(module_base, entry.disguise) {
                    next_disguised.push(entry);
                } else {
                    pruned_live_humans.push(entry);
                }
            }

            // Build or extend disguises for any currently unmapped living crewmates.
            let unmapped: Vec<(TrackedUObject, TrackedUObject)> = others
                .iter()
                .copied()
                .filter(|&(human, _ps): &(TrackedUObject, TrackedUObject)| {
                    !next_disguised
                        .iter()
                        .any(|e: &DisguisedHumanEntry| e.human.ptr == human.ptr)
                })
                .collect();

            if !unmapped.is_empty() {
                assign_disguises_for_humans(
                    module_base,
                    &mut next_disguised,
                    &others,
                    &unmapped,
                    &fallback_roles,
                    cast_seed,
                );
            }

            if let Ok(mut guard) = state_mutex().lock() {
                if guard.reset_epoch == epoch
                    && guard.disguise_active
                    && guard.active_cast_time_bits == cast_bits
                {
                    // Preserve any concurrent `mesh_applied = true` transitions recorded by
                    // `intercept_init_appearance` while the lock was released.
                    for next_entry in &mut next_disguised {
                        if let Some(prev) =
                            guard.disguised.iter().find(|e: &&DisguisedHumanEntry| {
                                e.human.ptr == next_entry.human.ptr
                                    && e.disguise == next_entry.disguise
                            })
                        {
                            next_entry.mesh_applied |= prev.mesh_applied;
                        }
                    }
                    for pruned in pruned_live_humans {
                        let was_applied: bool = pruned.mesh_applied
                            || guard.disguised.iter().any(|e: &DisguisedHumanEntry| {
                                e.human.ptr == pruned.human.ptr && e.mesh_applied
                            });
                        if was_applied
                            && !guard
                                .pending_restores
                                .iter()
                                .any(|q: &DisguisedHumanEntry| q.human.ptr == pruned.human.ptr)
                        {
                            guard.pending_restores.push(pruned);
                        }
                    }
                    guard.disguised = next_disguised;
                }
            }
        }
    }

    // Drain at most `MAX_APPEARANCE_UPDATES_PER_FRAME` (`1`) appearance change per tick across
    // both stale restores and newly queued disguise swaps to keep frame times flat.
    // Snapshot candidates under a brief lock and resolve UE4 weak refs outside the mutex.
    let drain_snapshot: Option<(u64, Vec<DisguisedHumanEntry>, Vec<DisguisedHumanEntry>)> = {
        let Ok(guard) = state_mutex().lock() else {
            return;
        };
        if !guard.disguise_active || guard.active_cast_time_bits != cast_bits {
            return;
        }
        if guard.pending_restores.is_empty()
            && guard
                .disguised
                .iter()
                .all(|e: &DisguisedHumanEntry| e.mesh_applied)
        {
            None
        } else {
            Some((
                guard.reset_epoch,
                guard.pending_restores.clone(),
                guard.disguised.clone(),
            ))
        }
    };
    let Some((epoch, pending_snap, disguised_snap)): Option<(
        u64,
        Vec<DisguisedHumanEntry>,
        Vec<DisguisedHumanEntry>,
    )> = drain_snapshot
    else {
        return;
    };
    let mut live_ptrs: Vec<usize> = collect_live_human_ptrs(module_base, &pending_snap);
    for entry in &disguised_snap {
        if !entry.mesh_applied
            && !live_ptrs.contains(&entry.human.ptr)
            && resolve_tracked_uobject(module_base, entry.human).is_some()
        {
            live_ptrs.push(entry.human.ptr);
        }
    }

    let (stale_restore_batch, apply_batch): (Vec<DisguisedHumanEntry>, Vec<DisguisedHumanEntry>) = {
        let Ok(mut guard) = state_mutex().lock() else {
            return;
        };
        if guard.reset_epoch != epoch
            || !guard.disguise_active
            || guard.active_cast_time_bits != cast_bits
        {
            return;
        }
        // Drain orphan prior-cast restores (humans NOT enrolled in the current cast's `disguised`
        // table), while humans enrolled in the current cast keep their `pending_restores` safety
        // entry until overwritten directly by `take_staggered_applies` or `intercept_init_appearance`.
        let HellManifestState {
            ref mut pending_restores,
            ref mut disguised,
            ..
        } = *guard;
        let restores: Vec<DisguisedHumanEntry> = take_staggered_restores(
            pending_restores,
            MAX_APPEARANCE_UPDATES_PER_FRAME,
            |entry: DisguisedHumanEntry| live_ptrs.contains(&entry.human.ptr),
            |entry: DisguisedHumanEntry| {
                !disguised
                    .iter()
                    .any(|cur: &DisguisedHumanEntry| cur.human.ptr == entry.human.ptr)
            },
        );
        let remaining_budget: usize =
            MAX_APPEARANCE_UPDATES_PER_FRAME.saturating_sub(restores.len());
        let applies: Vec<DisguisedHumanEntry> = if remaining_budget > 0 {
            take_staggered_applies(
                disguised,
                pending_restores,
                remaining_budget,
                |entry: DisguisedHumanEntry| live_ptrs.contains(&entry.human.ptr),
            )
        } else {
            Vec::new()
        };
        (restores, applies)
    };

    if !stale_restore_batch.is_empty() {
        restore_disguised_humans(module_base, &stale_restore_batch);
    }
    for entry in apply_batch {
        apply_disguise_to_human(module_base, entry.human, entry.disguise);
    }
}

/// Resolves which `DisguisedHumanEntry::human` weak handles are still live in `GUObjectArray`
/// completely outside the state mutex (zero UE4 calls while locked).
fn collect_live_human_ptrs(module_base: usize, entries: &[DisguisedHumanEntry]) -> Vec<usize> {
    let mut live: Vec<usize> = Vec::with_capacity(entries.len());
    for entry in entries {
        if !live.contains(&entry.human.ptr)
            && resolve_tracked_uobject(module_base, entry.human).is_some()
        {
            live.push(entry.human.ptr);
        }
    }
    live
}

/// Returns `true` when the underlying `UObject` of `target` is still live in `GUObjectArray`
/// (validated via zero-deref `FWeakObjectPtr::Get`).
fn is_disguise_target_live(module_base: usize, target: DisguiseTarget) -> bool {
    match target {
        DisguiseTarget::PlayerState(fake_ps) => {
            resolve_tracked_uobject(module_base, fake_ps).is_some()
        }
        DisguiseTarget::RoleFallback { fake_role, .. } => {
            resolve_tracked_uobject(module_base, fake_role).is_some()
        }
    }
}

/// Intercepts `ADH_HumanCharacter::InitAppearance + 0x9` (`0xDD4E49`) so replication/respawn
/// appearance rebuilds keep the active hallucination disguise instead of flickering back.
/// Returns `true` when this hook already invoked `orig_addr`.
pub(crate) fn intercept_init_appearance(
    module_base: usize,
    orig_addr: usize,
    this_human: usize,
    player_state: usize,
    b_reinit_pose: u8,
) -> bool {
    let internal: bool = IN_INTERNAL_INIT_APPEARANCE.with(Cell::get);
    if internal {
        return false;
    }

    let matched: Option<(TrackedUObject, DisguiseTarget)> = {
        let Ok(guard) = state_mutex().lock() else {
            return false;
        };
        if !guard.disguise_active {
            return false;
        }
        guard
            .disguised
            .iter()
            .find(|e: &&DisguisedHumanEntry| e.human.ptr == this_human)
            .map(|e: &DisguisedHumanEntry| (e.human, e.disguise))
    };

    let Some((tracked_human, target)): Option<(TrackedUObject, DisguiseTarget)> = matched else {
        return false;
    };
    if resolve_tracked_uobject(module_base, tracked_human) != Some(this_human) {
        return false;
    }

    let applied: bool = match target {
        DisguiseTarget::PlayerState(fake_ps) => {
            let Some(fake_ps_ptr): Option<usize> = resolve_tracked_uobject(module_base, fake_ps)
            else {
                return false;
            };
            call_orig_init_appearance_guarded(orig_addr, this_human, fake_ps_ptr, 0);
            true
        }
        DisguiseTarget::RoleFallback { fake_role, .. } => {
            let Some(fake_role_ptr): Option<usize> =
                resolve_tracked_uobject(module_base, fake_role)
            else {
                return false;
            };
            // Let vanilla update AnimInstance/body-part bookkeeping first, then re-overlay fake role mesh.
            call_orig_init_appearance_guarded(orig_addr, this_human, player_state, b_reinit_pose);
            apply_role_fallback_mesh(module_base, this_human, fake_role_ptr);
            true
        }
    };

    if applied {
        if let Ok(mut guard) = state_mutex().lock() {
            if guard.disguise_active {
                let HellManifestState {
                    ref mut disguised,
                    ref mut pending_restores,
                    ..
                } = *guard;
                mark_disguise_applied_and_clear_pending_restore(
                    disguised,
                    pending_restores,
                    this_human,
                );
            }
        }
    }
    applied
}

/// Attempts to populate `out_fstring` with the disguised crewmate's name (or fallback role title)
/// inside `ADH_HumanCharacter::GetCurrentName` (`0xDD0720`), synchronized per-character as each
/// staggered `InitAppearance` swap completes (`entry.mesh_applied == true`).
pub(crate) fn try_spoof_current_name(
    module_base: usize,
    this_human: usize,
    out_fstring: usize,
) -> bool {
    let matched: Option<(TrackedUObject, DisguiseTarget)> = {
        let Ok(guard) = state_mutex().lock() else {
            return false;
        };
        if !guard.disguise_active {
            return false;
        }
        guard
            .disguised
            .iter()
            .find(|e: &&DisguisedHumanEntry| e.human.ptr == this_human && e.mesh_applied)
            .map(|e: &DisguisedHumanEntry| (e.human, e.disguise))
    };

    let Some((tracked_human, target)): Option<(TrackedUObject, DisguiseTarget)> = matched else {
        return false;
    };
    if resolve_tracked_uobject(module_base, tracked_human) != Some(this_human) {
        return false;
    }

    match target {
        DisguiseTarget::PlayerState(fake_ps) => {
            let Some(fake_ps_ptr): Option<usize> = resolve_tracked_uobject(module_base, fake_ps)
            else {
                return false;
            };
            let get_name_addr: usize = module_base + RVA_PLAYER_STATE_GET_PLAYER_NAME;
            // SAFETY: `get_name_addr` is signature-verified `APlayerState::GetPlayerName`
            // (`0x2B9BC90`, Win64 sret `rdx = out_fstring`), and `fake_ps_ptr` is weak-validated live.
            let get_name_fn: extern "system" fn(usize, usize) -> usize =
                unsafe { std::mem::transmute(get_name_addr) };
            let _ret: usize = get_name_fn(fake_ps_ptr, out_fstring);
            true
        }
        DisguiseTarget::RoleFallback { fake_role, .. } => {
            let Some(fake_role_ptr): Option<usize> =
                resolve_tracked_uobject(module_base, fake_role)
            else {
                return false;
            };
            let title_ftext_addr: usize = fake_role_ptr + OFFSET_ROLE_DATA_TITLE;
            // Guard `FText::TextData` (`TSharedRef<ITextData>` at `+0x00`) non-null before `FText::ToString`.
            // SAFETY: `fake_role_ptr` is a weak-validated live `UDH_PlayerRoleData*`; `+0x30` is `RoleTitle`.
            let text_data_ptr: usize = unsafe { *(title_ftext_addr as *const usize) };
            if !is_plausible_aligned_ptr(text_data_ptr) {
                return false;
            }
            let to_str_addr: usize = module_base + RVA_FTEXT_TO_STRING;
            // SAFETY: `to_str_addr` is signature-verified `FText::ToString` (`0x1126F30`), and
            // `title_ftext_addr` holds a valid non-null `FText::TextData` pointer.
            let to_str_fn: extern "system" fn(usize) -> usize =
                unsafe { std::mem::transmute(to_str_addr) };
            let fstr_ptr: usize = to_str_fn(title_ftext_addr);
            if !is_plausible_aligned_ptr(fstr_ptr) {
                return false;
            }
            let copy_ctor_addr: usize = module_base + RVA_FSTRING_COPY_CTOR;
            // SAFETY: `copy_ctor_addr` is signature-verified `FString::FString(const FString&)`
            // (`0x750690`), constructing `out_fstring` directly from the live `FString` reference.
            let copy_ctor_fn: extern "system" fn(usize, usize) -> usize =
                unsafe { std::mem::transmute(copy_ctor_addr) };
            let _ret: usize = copy_ctor_fn(out_fstring, fstr_ptr);
            true
        }
    }
}

/// Assigns randomized crewmate disguises for `unmapped` humans into `disguised` (called unlocked).
fn assign_disguises_for_humans(
    module_base: usize,
    disguised: &mut Vec<DisguisedHumanEntry>,
    all_others: &[(TrackedUObject, TrackedUObject)],
    unmapped: &[(TrackedUObject, TrackedUObject)],
    fallback_roles: &[TrackedUObject],
    cast_seed: u64,
) {
    let ps_candidates: Vec<(TrackedUObject, TrackedUObject)> = all_others
        .iter()
        .copied()
        .filter(|&(_h, ps): &(TrackedUObject, TrackedUObject)| {
            resolve_tracked_uobject(module_base, ps).is_some()
        })
        .collect();

    if disguised.is_empty() && ps_candidates.len() >= 2 && unmapped.len() == all_others.len() {
        let perm: Vec<usize> = build_derangement_indices(ps_candidates.len(), cast_seed);
        for (slot, &(human, real_ps)) in ps_candidates.iter().enumerate() {
            let mapped_idx: usize = perm[slot];
            let fake_ps: TrackedUObject = ps_candidates[mapped_idx].1;
            if fake_ps.ptr != real_ps.ptr {
                disguised.push(DisguisedHumanEntry {
                    human,
                    disguise: DisguiseTarget::PlayerState(fake_ps),
                    mesh_applied: false,
                });
            } else if let Some(target) = build_role_fallback_target(
                module_base,
                real_ps,
                fallback_roles,
                cast_seed ^ (slot as u64),
            ) {
                disguised.push(DisguisedHumanEntry {
                    human,
                    disguise: target,
                    mesh_applied: false,
                });
            }
        }
        // Handle any controller-less dummy humans without a PlayerState via role fallback.
        for (idx, &(human, ps)) in all_others.iter().enumerate() {
            if !ps.is_set() {
                if let Some(target) = build_role_fallback_target(
                    module_base,
                    TrackedUObject::EMPTY,
                    fallback_roles,
                    cast_seed ^ (idx as u64),
                ) {
                    disguised.push(DisguisedHumanEntry {
                        human,
                        disguise: target,
                        mesh_applied: false,
                    });
                }
            }
        }
        return;
    }

    // Incremental addition (e.g. mid-spell respawn, disconnected fake_ps re-roll, or < 2 other players):
    for (idx, &(human, real_ps)) in unmapped.iter().enumerate() {
        let item_seed: u64 = cast_seed ^ (human.ptr as u64).rotate_left(11) ^ (idx as u64);
        let distinct_ps: Vec<TrackedUObject> = ps_candidates
            .iter()
            .map(|&(_h, ps): &(TrackedUObject, TrackedUObject)| ps)
            .filter(|ps: &TrackedUObject| ps.ptr != real_ps.ptr)
            .collect();
        if !distinct_ps.is_empty() {
            let pick_idx: usize =
                pick_fallback_role_index(distinct_ps.len(), None, item_seed).unwrap_or(0);
            disguised.push(DisguisedHumanEntry {
                human,
                disguise: DisguiseTarget::PlayerState(distinct_ps[pick_idx]),
                mesh_applied: false,
            });
        } else if let Some(target) =
            build_role_fallback_target(module_base, real_ps, fallback_roles, item_seed)
        {
            disguised.push(DisguisedHumanEntry {
                human,
                disguise: target,
                mesh_applied: false,
            });
        }
    }
}

/// Builds a `DisguiseTarget::RoleFallback` guaranteed to differ from `real_ps->SelectedRole`.
fn build_role_fallback_target(
    module_base: usize,
    real_ps: TrackedUObject,
    fallback_roles: &[TrackedUObject],
    seed: u64,
) -> Option<DisguiseTarget> {
    if fallback_roles.is_empty() {
        return None;
    }
    let orig_role: TrackedUObject =
        if let Some(ps_ptr) = resolve_tracked_uobject(module_base, real_ps) {
            // SAFETY: `ps_ptr` is a weak-validated live `ADH_PlayerState*`; `+0x590` is `SelectedRole`.
            let role: usize =
                unsafe { *((ps_ptr + OFFSET_PLAYER_STATE_SELECTED_ROLE) as *const usize) };
            track_live_uobject(module_base, role)
        } else {
            TrackedUObject::EMPTY
        };
    let current_idx: Option<usize> = if orig_role.is_set() {
        fallback_roles
            .iter()
            .position(|role: &TrackedUObject| role.ptr == orig_role.ptr)
    } else {
        None
    };
    let chosen_idx: usize = pick_fallback_role_index(fallback_roles.len(), current_idx, seed)?;
    let fake_role: TrackedUObject = fallback_roles[chosen_idx];
    resolve_tracked_uobject(module_base, fake_role).map(|_ptr: usize| {
        DisguiseTarget::RoleFallback {
            fake_role,
            orig_role,
        }
    })
}

/// Applies `disguise` to `human` on the game thread without resetting animations (`bReinitPose = 0`).
fn apply_disguise_to_human(module_base: usize, human: TrackedUObject, disguise: DisguiseTarget) {
    let Some(human_ptr): Option<usize> = resolve_tracked_uobject(module_base, human) else {
        return;
    };
    match disguise {
        DisguiseTarget::PlayerState(fake_ps) => {
            let orig_addr: usize = orig_init_appearance_addr();
            if orig_addr != 0 {
                if let Some(fake_ps_ptr) = resolve_tracked_uobject(module_base, fake_ps) {
                    call_orig_init_appearance_guarded(orig_addr, human_ptr, fake_ps_ptr, 0);
                }
            }
        }
        DisguiseTarget::RoleFallback { fake_role, .. } => {
            if let Some(fake_role_ptr) = resolve_tracked_uobject(module_base, fake_role) {
                apply_role_fallback_mesh(module_base, human_ptr, fake_role_ptr);
            }
        }
    }
}

/// Restores all listed humans back to their real `AvatarOverride ? AvatarOverride : LastDHPlayerState`.
fn restore_disguised_humans(module_base: usize, entries: &[DisguisedHumanEntry]) {
    let orig_addr: usize = orig_init_appearance_addr();
    if orig_addr == 0 {
        return;
    }
    for entry in entries {
        let Some(human_ptr): Option<usize> = resolve_tracked_uobject(module_base, entry.human)
        else {
            continue;
        };
        let real_ps: usize = resolve_human_real_player_state(module_base, human_ptr);
        if real_ps != 0 {
            call_orig_init_appearance_guarded(orig_addr, human_ptr, real_ps, 0);
        } else if let DisguiseTarget::RoleFallback { orig_role, .. } = entry.disguise {
            if let Some(orig_role_ptr) = resolve_tracked_uobject(module_base, orig_role) {
                apply_role_fallback_mesh(module_base, human_ptr, orig_role_ptr);
            }
        }
    }
}

/// Applies a role mesh directly via `UDH_GameplayStatics::SetMeshToAvatar(Mesh, Role, empty, false)`.
fn apply_role_fallback_mesh(module_base: usize, human: usize, role_data: usize) {
    let empty_cosmetics: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let set_avatar_addr: usize = module_base + RVA_SET_MESH_TO_AVATAR;
    // SAFETY: `set_avatar_addr` is signature-verified `UDH_GameplayStatics::SetMeshToAvatar` (`0xF0EDD0`).
    let set_avatar_fn: extern "system" fn(usize, usize, *const UeTArrayUsize, u8) =
        unsafe { std::mem::transmute(set_avatar_addr) };

    // SAFETY: `human` is a live `ADH_HumanCharacter*`; `+0x280` is verified `Mesh`.
    let mesh: usize = unsafe { *((human + OFFSET_HUMAN_MESH) as *const usize) };
    if is_uobject_alive(module_base, mesh) {
        set_avatar_fn(mesh, role_data, &raw const empty_cosmetics, 0);
    }
    // SAFETY: Same live `ADH_HumanCharacter*`; `+0xC90` is `FirstPersonShadowMesh`.
    let shadow_mesh: usize = unsafe { *((human + OFFSET_HUMAN_FP_SHADOW_MESH) as *const usize) };
    if is_uobject_alive(module_base, shadow_mesh) {
        set_avatar_fn(shadow_mesh, role_data, &raw const empty_cosmetics, 0);
    }
}

/// Invokes the original `ADH_HumanCharacter::InitAppearance + 0x9` trampoline under re-entrancy guard.
fn call_orig_init_appearance_guarded(
    orig_addr: usize,
    human: usize,
    player_state: usize,
    b_reinit_pose: u8,
) {
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            IN_INTERNAL_INIT_APPEARANCE.with(|flag: &Cell<bool>| flag.set(false));
        }
    }
    if orig_addr == 0 || player_state == 0 {
        return;
    }
    IN_INTERNAL_INIT_APPEARANCE.with(|flag: &Cell<bool>| flag.set(true));
    let _guard: Guard = Guard;
    // SAFETY: `orig_addr` is our verified `RX` trampoline executing `InitAppearance + 0x9`
    // with non-null `player_state`.
    let orig_fn: extern "system" fn(usize, usize, u8) = unsafe { std::mem::transmute(orig_addr) };
    orig_fn(human, player_state, b_reinit_pose);
}

/// Returns `AvatarOverride (+0xC50)` if live, otherwise `LastDHPlayerState (+0xC40)` if live, else `0`.
fn resolve_human_real_player_state(module_base: usize, human: usize) -> usize {
    // SAFETY: `human` is a verified live `ADH_HumanCharacter*`; `+0xC50` is `AvatarOverride`.
    let avatar_override: usize =
        unsafe { *((human + OFFSET_HUMAN_AVATAR_OVERRIDE) as *const usize) };
    if is_uobject_alive(module_base, avatar_override) {
        return avatar_override;
    }
    // SAFETY: Same live `ADH_HumanCharacter*`; `+0xC40` is `LastDHPlayerState`.
    let last_ps: usize = unsafe { *((human + OFFSET_HUMAN_LAST_PLAYER_STATE) as *const usize) };
    if is_uobject_alive(module_base, last_ps) {
        last_ps
    } else {
        0
    }
}

/// Scans the world for all other living, non-hallucination `ADH_HumanCharacter` actors paired with
/// their weak-tracked real `ADH_PlayerState*` (`TrackedUObject::EMPTY` for controller-less dummies).
fn collect_other_living_humans(
    module_base: usize,
    gs: usize,
    local_human: usize,
) -> Vec<(TrackedUObject, TrackedUObject)> {
    let Some(human_cls): Option<usize> =
        query_static_class(module_base, RVA_HUMAN_CHARACTER_STATIC_CLASS)
    else {
        return Vec::new();
    };

    let mut out_actors: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_all_addr: usize = module_base + RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS;
    // SAFETY: `get_all_addr` is verified `UGameplayStatics::GetAllActorsOfClass` (`0x2903B60`).
    let get_all_fn: extern "system" fn(usize, usize, *mut UeTArrayUsize) =
        unsafe { std::mem::transmute(get_all_addr) };
    get_all_fn(gs, human_cls, &raw mut out_actors);

    let mut results: Vec<(TrackedUObject, TrackedUObject)> = Vec::new();
    if out_actors.num > 0
        && out_actors.max >= out_actors.num
        && is_plausible_aligned_ptr(out_actors.data)
    {
        let count: usize = usize::try_from(out_actors.num)
            .unwrap_or(0)
            .min(MAX_SCANNED_HUMANS);
        let is_alive_addr: usize = module_base + RVA_CHARACTER_IS_ALIVE;
        // SAFETY: `is_alive_addr` is verified `ADH_Character::IsAlive()` (`0xDD6B30`).
        let is_alive_fn: extern "system" fn(usize) -> u8 =
            unsafe { std::mem::transmute(is_alive_addr) };

        for idx in 0..count {
            let Some(slot_addr): Option<usize> = out_actors
                .data
                .checked_add(idx.saturating_mul(std::mem::size_of::<usize>()))
            else {
                break;
            };
            // SAFETY: `idx < out_actors.num` inside UE4-allocated `TArray<AActor*>`.
            let human: usize = unsafe { *(slot_addr as *const usize) };
            if human == local_human || !is_uobject_alive(module_base, human) {
                continue;
            }
            if is_alive_fn(human) == 0 {
                continue;
            }
            // SAFETY: `human` is a live `ADH_HumanCharacter*`; `+0x700` is `bIsHallucination`.
            let is_halluc: bool =
                unsafe { *((human + OFFSET_CHARACTER_IS_HALLUCINATION) as *const u8) != 0 };
            if is_halluc {
                continue;
            }
            let tracked_human: TrackedUObject = track_live_uobject(module_base, human);
            if !tracked_human.is_set() {
                continue;
            }
            let real_ps_ptr: usize = resolve_human_real_player_state(module_base, human);
            let tracked_ps: TrackedUObject = track_live_uobject(module_base, real_ps_ptr);
            results.push((tracked_human, tracked_ps));
        }
    }

    free_ue_tarray(module_base, out_actors.data);
    results
}

/// Reads all live `UDH_PlayerRoleData*` entries from `UDH_GameInstance::PlayerRoleList (+0x3B8)`.
fn collect_player_role_list(module_base: usize, gs: usize) -> Vec<TrackedUObject> {
    let get_gi_addr: usize = module_base + RVA_GET_DH_GAME_INSTANCE;
    // SAFETY: `get_gi_addr` is signature-verified `UDH_GameInstance::Get` (`0xE08E20`).
    let get_gi_fn: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(get_gi_addr) };
    let gi: usize = get_gi_fn(gs);
    if !is_uobject_alive(module_base, gi) {
        return Vec::new();
    }
    // SAFETY: `gi` is a live `UDH_GameInstance*`; `+0x3B8` is signature-locked `PlayerRoleList`.
    let roles: UeTArrayUsize =
        unsafe { *((gi + OFFSET_GAME_INSTANCE_PLAYER_ROLE_LIST) as *const UeTArrayUsize) };
    if roles.num <= 0 || roles.max < roles.num || !is_plausible_aligned_ptr(roles.data) {
        return Vec::new();
    }
    let count: usize = usize::try_from(roles.num)
        .unwrap_or(0)
        .min(MAX_SCANNED_HUMANS);
    let mut out: Vec<TrackedUObject> = Vec::with_capacity(count);
    for idx in 0..count {
        let Some(slot_addr): Option<usize> = roles
            .data
            .checked_add(idx.saturating_mul(std::mem::size_of::<usize>()))
        else {
            break;
        };
        // SAFETY: `idx < roles.num` inside live `PlayerRoleList` buffer.
        let role: usize = unsafe { *(slot_addr as *const usize) };
        let tracked: TrackedUObject = track_live_uobject(module_base, role);
        if tracked.is_set() {
            out.push(tracked);
        }
    }
    out
}
