//! Client-side Spirit Vision / Thrall Vision hooks for friendly (blue) outline rendering of
//! Thrall-summoned `BP_Prey_Rat_C` actors (`TS_BombMice`).
//!
//! Vanilla `ADH_PlayerController::SetActorRevealed` (`0xEC4140`) only marks `ADH_CannibalCharacter`,
//! same-team `ADH_PlayerState` pawns, and `ADH_ThrallTotem` as friendly (`SetFriendly(true)`, blue
//! outline), so all other `ADH_AnimalCharacter` pawns render red (`SetEnemy(true)`).
//!
//! Together with the server-side `カスタムスペル_爆弾ネズミ.js` fix that populates the vanilla
//! replicated `ADH_AnimalCharacter::Summoner` (`+0x9D8`, `COND_None`) field with the casting
//! Thrall's `ADH_PlayerState*`, this module hooks:
//! - `ADH_PlayerController::SetActorRevealed` (`0xEC4140`): routes Thrall-summoned `BP_Prey_Rat_C`
//!   actors directly to `SetFriendly(true)` + `SetEnemy(false)` when viewed by a Thrall.
//! - `ADH_PlayerController::UpdateSpiritVision` (`0xECD280`): fast post-call sync for any currently
//!   revealed `BP_Prey_Rat_C` whose `Summoner` replicated after initial reveal.
//!
//! Wild rats (`Summoner == nullptr`), console-spawned rats, other animal classes, and non-Thrall
//! viewers retain exact vanilla rendering.

#[cfg(windows)]
use std::sync::atomic::{AtomicU32, AtomicU8, AtomicUsize, Ordering};

#[cfg(windows)]
use crate::consts::grimoire::{OFFSET_UOBJECT_CLASS_PRIVATE, RVA_FMEMORY_FREE};
#[cfg(windows)]
use crate::consts::spirit_vision::{
    DETOUR_PC_SET_ACTOR_REVEALED, DETOUR_PC_UPDATE_SPIRIT_VISION, MAX_COLOR_MASK_COMPONENTS,
    MAX_REVEALED_ACTORS_SCAN, OFFSET_ANIMAL_CHARACTER_SUMMONER,
    OFFSET_CHARACTER_COLOR_MASK_COMPONENT, OFFSET_COLOR_MASK_IS_ENEMY,
    OFFSET_COLOR_MASK_IS_FRIENDLY, OFFSET_FUOBJECT_ITEM_SERIAL_NUMBER, OFFSET_PC_DH_PLAYER_STATE,
    OFFSET_PC_REVEALED_ACTORS, OFFSET_PLAYER_STATE_IS_THRALL, RVA_COLOR_MASK_EXEC_GET_COMPONENTS,
    RVA_COLOR_MASK_SET_ENEMY, RVA_COLOR_MASK_SET_FRIENDLY, RVA_DH_ANIMAL_CHARACTER_STATIC_CLASS,
    RVA_DH_PLAYER_STATE_STATIC_CLASS, SPIRIT_VISION_HELPER_SIGNATURES,
};
use crate::consts::spirit_vision::{PREY_RAT_CLASS_NAME, PREY_RAT_CLASS_NAME_LEN};
#[cfg(windows)]
use crate::consts::ue4::{
    FNAME_ENTRY_HEADER_BYTES, FNAME_ENTRY_STRIDE, FNAME_POOL_BLOCK_BYTES, FNAME_POOL_MAX_BLOCKS,
    FUOBJECT_FLAG_INVALID_MASK, OFFSET_FNAME_POOL_BLOCKS, OFFSET_FUOBJECT_ITEM_FLAGS,
    OFFSET_FUOBJECT_ITEM_OBJECT, OFFSET_UOBJECT_INTERNAL_INDEX,
    OFFSET_UOBJECT_NAME_COMPARISON_INDEX, OFFSET_UOBJECT_NAME_NUMBER, RVA_GNAME_POOL,
    RVA_GUOBJECT_ARRAY_NUM_ELEMENTS, RVA_GUOBJECT_ARRAY_OBJECTS, RVA_NAME_POOL_INITIALIZED,
    RVA_WEAK_OBJECT_PTR_GET,
};
#[cfg(windows)]
use crate::grimoire::ue4_ui::{is_plausible_aligned_ptr, is_uobject_a, query_static_class};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::verify_image_signature;
#[cfg(windows)]
use crate::preload::lookup_uobject_item;
#[cfg(windows)]
use crate::spells::{decode_fname_entry_header, is_plausible_user_addr, is_uobject_alive};
#[cfg(windows)]
use crate::structs::patch::DetourBinding;
use crate::structs::spirit_vision::RatSummonOrigin;
#[cfg(windows)]
use crate::structs::spirit_vision::SummonedRatCache;
#[cfg(windows)]
use crate::structs::ue4::{UeFWeakObjectPtr, UeTArrayUsize};

/// Base address of `DreadHunger-Win64-Shipping.exe` recorded once Spirit Vision signatures pass.
#[cfg(windows)]
static SPIRIT_VISION_MODULE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline address for `ADH_PlayerController::SetActorRevealed`.
#[cfg(windows)]
static ORIG_SET_ACTOR_REVEALED: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline address for `ADH_PlayerController::UpdateSpiritVision`.
#[cfg(windows)]
static ORIG_UPDATE_SPIRIT_VISION: AtomicUsize = AtomicUsize::new(0);

/// Lock-free O(1) cache of the permanent `FName.ComparisonIndex` for `"BP_Prey_Rat_C"`.
#[cfg(windows)]
static CACHED_PREY_RAT_CLASS_NAME_INDEX: AtomicU32 = AtomicU32::new(0);

/// Ring buffer of verified Thrall-summoned `BP_Prey_Rat_C` `(InternalIndex, SerialNumber)` tokens.
#[cfg(windows)]
static VERIFIED_SUMMONED_RATS: SummonedRatCache = SummonedRatCache::new();

/// Packs a live `UObject` `internal_index` (`>= 0`) and allocated `serial_number` (`> 0`) into a
/// non-zero 64-bit identity token, returning `None` for negative indices or unallocated serials.
#[must_use]
pub fn pack_rat_identity(internal_index: i32, serial_number: i32) -> Option<u64> {
    if internal_index < 0 || serial_number <= 0 {
        return None;
    }
    let idx_bits: u32 = u32::try_from(internal_index).ok()?;
    let serial_bits: u32 = u32::try_from(serial_number).ok()?;
    Some((u64::from(serial_bits) << 32) | u64::from(idx_bits))
}

/// Returns `true` when an ANSI `FNameEntry` payload matches exact `"BP_Prey_Rat_C"`.
#[must_use]
pub fn match_prey_rat_class_name(name_bytes: &[u8]) -> bool {
    name_bytes.len() == PREY_RAT_CLASS_NAME_LEN && name_bytes == PREY_RAT_CLASS_NAME.as_slice()
}

/// Returns `true` when a UTF-16LE `FNameEntry` payload matches exact `"BP_Prey_Rat_C"`.
#[must_use]
pub fn match_prey_rat_class_name_wide(name_units: &[u16]) -> bool {
    if name_units.len() != PREY_RAT_CLASS_NAME_LEN {
        return false;
    }
    let mut ascii_buf: [u8; PREY_RAT_CLASS_NAME_LEN] = [0u8; PREY_RAT_CLASS_NAME_LEN];
    let mut idx: usize = 0;
    while idx < PREY_RAT_CLASS_NAME_LEN {
        let unit: u16 = name_units[idx];
        if unit > 0x7F {
            return false;
        }
        let Ok(byte): Result<u8, std::num::TryFromIntError> = u8::try_from(unit) else {
            return false;
        };
        ascii_buf[idx] = byte;
        idx += 1;
    }
    match_prey_rat_class_name(&ascii_buf)
}

/// Returns `true` strictly for the exact cooked Blueprint class name `"BP_Prey_Rat_C"`.
#[must_use]
pub fn is_prey_rat_class_name(name: &str) -> bool {
    match_prey_rat_class_name(name.as_bytes())
}

/// Evaluates whether a revealed actor should use the friendly blue Spirit Vision outline.
///
/// Mirrors `ADH_CannibalCharacter`'s `bFriendly = bLocalIsThrall` rule, restricted strictly to
/// `BP_Prey_Rat_C` actors whose [`RatSummonOrigin`] is backed by a live Thrall `Summoner` or a
/// verified [`SummonedRatCache`] entry.
#[must_use]
pub const fn should_render_summoned_rat_friendly(
    local_is_thrall: bool,
    is_prey_rat: bool,
    origin: RatSummonOrigin,
) -> bool {
    local_is_thrall
        && is_prey_rat
        && matches!(
            origin,
            RatSummonOrigin::LiveThrallSummoner | RatSummonOrigin::CachedThrallSummoner
        )
}

/// Returns `true` when a `UDH_ColorMaskComponent`'s flags are not yet `(bFriendly=true, bEnemy=false)`.
#[must_use]
pub const fn needs_friendly_mask_sync(is_friendly: bool, is_enemy: bool) -> bool {
    !is_friendly || is_enemy
}

// ---------------------------------------------------------------------------
// Live Windows UE 4.26 game-thread detours
// ---------------------------------------------------------------------------

/// Registers the executable trampoline for `ADH_PlayerController::SetActorRevealed`.
#[cfg(windows)]
fn set_orig_set_actor_revealed(addr: usize) {
    ORIG_SET_ACTOR_REVEALED.store(addr, Ordering::Release);
}

/// Registers the executable trampoline for `ADH_PlayerController::UpdateSpiritVision`.
#[cfg(windows)]
fn set_orig_update_spirit_vision(addr: usize) {
    ORIG_UPDATE_SPIRIT_VISION.store(addr, Ordering::Release);
}

/// Verifies all Spirit Vision helper signatures, global image bounds, and both detour prologues,
/// returning `[SetActorRevealed, UpdateSpiritVision]` bindings only when every check passes.
#[cfg(windows)]
#[must_use]
pub(crate) fn prepare_spirit_vision_detour_bindings(
    module_base: usize,
    image_size: usize,
) -> Option<[DetourBinding; 2]> {
    let globals_in_image: bool = RVA_GUOBJECT_ARRAY_OBJECTS
        .checked_add(std::mem::size_of::<usize>())
        .is_some_and(|end: usize| end <= image_size)
        && RVA_GUOBJECT_ARRAY_NUM_ELEMENTS
            .checked_add(std::mem::size_of::<i32>())
            .is_some_and(|end: usize| end <= image_size)
        && RVA_NAME_POOL_INITIALIZED
            .checked_add(std::mem::size_of::<u8>())
            .is_some_and(|end: usize| end <= image_size)
        && RVA_GNAME_POOL
            .checked_add(OFFSET_FNAME_POOL_BLOCKS)
            .is_some_and(|end: usize| end <= image_size);
    if !globals_in_image {
        log_line("spirit_vision: UE4 globals out of image bounds; skipping rat outline hooks");
        return None;
    }

    for spec in SPIRIT_VISION_HELPER_SIGNATURES {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected) {
            log_line(&format!(
                "spirit_vision helper signature mismatch for '{}' (0x{:X}); skipping rat outline hooks",
                spec.name, spec.rva
            ));
            return None;
        }
    }

    for spec in [
        &DETOUR_PC_SET_ACTOR_REVEALED,
        &DETOUR_PC_UPDATE_SPIRIT_VISION,
    ] {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected_prologue) {
            log_line(&format!(
                "spirit_vision detour prologue mismatch for '{}' (0x{:X}); skipping rat outline hooks",
                spec.name, spec.rva
            ));
            return None;
        }
    }

    SPIRIT_VISION_MODULE_BASE.store(module_base, Ordering::Release);
    Some([
        DetourBinding {
            spec: &DETOUR_PC_SET_ACTOR_REVEALED,
            handler_addr: detour_set_actor_revealed as *const () as usize,
            register_orig: set_orig_set_actor_revealed,
        },
        DetourBinding {
            spec: &DETOUR_PC_UPDATE_SPIRIT_VISION,
            handler_addr: detour_update_spirit_vision as *const () as usize,
            register_orig: set_orig_update_spirit_vision,
        },
    ])
}

/// Game-thread detour around `ADH_PlayerController::SetActorRevealed(AActor*, bool)` (`0xEC4140`).
///
/// Unreveals (`b_revealed == 0`) always forward to vanilla, which clears both `SetFriendly(false)`
/// and `SetEnemy(false)` unconditionally. Reveals (`b_revealed != 0`) for Thrall-summoned
/// `BP_Prey_Rat_C` actors viewed by a Thrall apply `SetFriendly(true)` + `SetEnemy(false)` directly
/// without triggering a red frame or enemy post-process stack churn.
#[cfg(windows)]
extern "system" fn detour_set_actor_revealed(this_pc: usize, actor: usize, b_revealed: u8) {
    let module_base: usize = SPIRIT_VISION_MODULE_BASE.load(Ordering::Acquire);
    if b_revealed != 0
        && is_plausible_aligned_ptr(module_base)
        && is_plausible_aligned_ptr(this_pc)
        && is_plausible_aligned_ptr(actor)
    {
        let handled: bool = std::panic::catch_unwind(|| {
            if is_local_viewer_thrall(module_base, this_pc)
                && is_thrall_summoned_rat(module_base, actor)
            {
                apply_friendly_color_mask(module_base, actor);
                return true;
            }
            false
        })
        .unwrap_or(false);
        if handled {
            return;
        }
    }

    let orig_addr: usize = ORIG_SET_ACTOR_REVEALED.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    // SAFETY: `orig_addr` is our verified `RX` trampoline executing vanilla
    // `ADH_PlayerController::SetActorRevealed(AActor* Actor, bool bRevealed)`.
    let orig_fn: extern "system" fn(usize, usize, u8) = unsafe { std::mem::transmute(orig_addr) };
    orig_fn(this_pc, actor, b_revealed);
}

/// Game-thread detour around `ADH_PlayerController::UpdateSpiritVision(float)` (`0xECD280`).
///
/// After vanilla Spirit Vision runs, promotes any already-revealed `BP_Prey_Rat_C` whose
/// `Summoner` replicated on a subsequent packet after initial reveal.
#[cfg(windows)]
extern "system" fn detour_update_spirit_vision(this_pc: usize, delta_seconds: f32) {
    let orig_addr: usize = ORIG_UPDATE_SPIRIT_VISION.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing vanilla
        // `ADH_PlayerController::UpdateSpiritVision(float DeltaSeconds)`.
        let orig_fn: extern "system" fn(usize, f32) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(this_pc, delta_seconds);
    }

    let module_base: usize = SPIRIT_VISION_MODULE_BASE.load(Ordering::Acquire);
    if !is_plausible_aligned_ptr(module_base) || !is_plausible_aligned_ptr(this_pc) {
        return;
    }

    let _guarded: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        sync_revealed_summoned_rats(module_base, this_pc);
    });
}

/// Ensures every currently revealed Thrall-summoned `BP_Prey_Rat_C` carries `(bFriendly=1, bEnemy=0)`.
#[cfg(windows)]
fn sync_revealed_summoned_rats(module_base: usize, this_pc: usize) {
    // SAFETY: `this_pc` is a live `ADH_PlayerController*` on the game thread; `+0x700` is
    // signature-verified `RevealedActors` (`TArray<TWeakObjectPtr<AActor>>`).
    let revealed: UeTArrayUsize =
        unsafe { *((this_pc + OFFSET_PC_REVEALED_ACTORS) as *const UeTArrayUsize) };
    if revealed.num <= 0 || revealed.max < revealed.num || !is_plausible_aligned_ptr(revealed.data)
    {
        return;
    }
    if !is_local_viewer_thrall(module_base, this_pc) {
        return;
    }

    let count: usize = usize::try_from(revealed.num)
        .unwrap_or(0)
        .min(MAX_REVEALED_ACTORS_SCAN);
    let weak_get_addr: usize = module_base + RVA_WEAK_OBJECT_PTR_GET;
    // SAFETY: `weak_get_addr` is signature-verified 1-arg `FWeakObjectPtr::Get()` (`0x13E6CF0`).
    let weak_get_fn: extern "system" fn(*const UeFWeakObjectPtr) -> usize =
        unsafe { std::mem::transmute(weak_get_addr) };

    for idx in 0..count {
        let Some(slot_addr): Option<usize> = revealed
            .data
            .checked_add(idx.saturating_mul(std::mem::size_of::<UeFWeakObjectPtr>()))
        else {
            break;
        };
        let actor: usize = weak_get_fn(slot_addr as *const UeFWeakObjectPtr);
        if !is_plausible_aligned_ptr(actor) || !is_thrall_summoned_rat(module_base, actor) {
            continue;
        }
        // SAFETY: `actor` is a live verified `ADH_AnimalCharacter*` (`ADH_Character` subclass);
        // `+0x4E0` is signature-verified `ColorMaskComponent`.
        let color_mask: usize =
            unsafe { *((actor + OFFSET_CHARACTER_COLOR_MASK_COMPONENT) as *const usize) };
        if !is_uobject_alive(module_base, color_mask) {
            continue;
        }
        // SAFETY: `color_mask` is a live `UDH_ColorMaskComponent*`; `+0x109` (`bFriendly`) and
        // `+0x10A` (`bEnemy`) are signature-verified via `SetFriendly` / `SetEnemy`.
        let is_friendly: bool =
            unsafe { *((color_mask + OFFSET_COLOR_MASK_IS_FRIENDLY) as *const u8) != 0 };
        // SAFETY: Same live `UDH_ColorMaskComponent*`.
        let is_enemy: bool =
            unsafe { *((color_mask + OFFSET_COLOR_MASK_IS_ENEMY) as *const u8) != 0 };
        if needs_friendly_mask_sync(is_friendly, is_enemy) {
            apply_friendly_color_mask(module_base, actor);
        }
    }
}

/// Returns `true` when `this_pc->DHPlayerState (+0x658)` is alive and has `bIsThrall (+0x572) != 0`.
#[cfg(windows)]
fn is_local_viewer_thrall(module_base: usize, this_pc: usize) -> bool {
    // SAFETY: `this_pc` is a live `ADH_PlayerController*`; `+0x658` is signature-verified `DHPlayerState`.
    let local_ps: usize = unsafe { *((this_pc + OFFSET_PC_DH_PLAYER_STATE) as *const usize) };
    if !is_uobject_alive(module_base, local_ps) {
        return false;
    }
    // SAFETY: `local_ps` is a live `ADH_PlayerState*`; `+0x572` is signature-verified `bIsThrall`.
    unsafe { *((local_ps + OFFSET_PLAYER_STATE_IS_THRALL) as *const u8) != 0 }
}

/// Returns `true` when `actor` is a live `BP_Prey_Rat_C` (`ADH_AnimalCharacter` subclass) summoned
/// by a Thrall `ADH_PlayerState`, recording/checking its unique `(InternalIndex, SerialNumber)`
/// token to survive summoner disconnect mid-swarm.
#[cfg(windows)]
fn is_thrall_summoned_rat(module_base: usize, actor: usize) -> bool {
    if !is_uobject_alive(module_base, actor) {
        return false;
    }
    let is_prey_rat: bool = is_prey_rat_actor(module_base, actor);
    if !is_prey_rat {
        return false;
    }

    let identity_token: Option<u64> = read_uobject_identity_token(module_base, actor);

    // SAFETY: `actor` is a live verified `ADH_AnimalCharacter*`; `+0x9D8` is signature-verified
    // replicated `ADH_PlayerState* Summoner`.
    let summoner: usize = unsafe { *((actor + OFFSET_ANIMAL_CHARACTER_SUMMONER) as *const usize) };
    let mut summoner_is_thrall: bool = false;
    if is_uobject_alive(module_base, summoner) {
        if let Some(ps_cls) = query_static_class(module_base, RVA_DH_PLAYER_STATE_STATIC_CLASS) {
            if is_uobject_a(summoner, ps_cls) {
                // SAFETY: `summoner` is a live verified `ADH_PlayerState*`; `+0x572` is `bIsThrall`.
                summoner_is_thrall =
                    unsafe { *((summoner + OFFSET_PLAYER_STATE_IS_THRALL) as *const u8) != 0 };
            }
        }
    }

    let origin: RatSummonOrigin = if summoner_is_thrall {
        if let Some(token) = identity_token {
            VERIFIED_SUMMONED_RATS.record(token);
        }
        RatSummonOrigin::LiveThrallSummoner
    } else if identity_token.is_some_and(|token: u64| VERIFIED_SUMMONED_RATS.contains(token)) {
        RatSummonOrigin::CachedThrallSummoner
    } else {
        RatSummonOrigin::WildOrUnknown
    };
    should_render_summoned_rat_friendly(true, true, origin)
}

/// Checks `actor->IsA(ADH_AnimalCharacter)` and exact `ClassPrivate` `FName == "BP_Prey_Rat_C"`.
#[cfg(windows)]
fn is_prey_rat_actor(module_base: usize, actor: usize) -> bool {
    let Some(animal_cls): Option<usize> =
        query_static_class(module_base, RVA_DH_ANIMAL_CHARACTER_STATIC_CLASS)
    else {
        return false;
    };
    if !is_uobject_a(actor, animal_cls) {
        return false;
    }

    // SAFETY: `actor` is a live `UObject*`; `+0x10` is `UObject::ClassPrivate`.
    let class_ptr: usize = unsafe { *((actor + OFFSET_UOBJECT_CLASS_PRIVATE) as *const usize) };
    if !is_plausible_aligned_ptr(class_ptr) {
        return false;
    }

    // SAFETY: `class_ptr` is a live `UClass*`; `+0x18`/`+0x1C` are `FName` fields.
    let comp_idx: u32 =
        unsafe { *((class_ptr + OFFSET_UOBJECT_NAME_COMPARISON_INDEX) as *const u32) };
    // SAFETY: Same live `UObject::NamePrivate`.
    let name_number: u32 = unsafe { *((class_ptr + OFFSET_UOBJECT_NAME_NUMBER) as *const u32) };
    if comp_idx == 0 || name_number != 0 {
        return false;
    }

    let cached: u32 = CACHED_PREY_RAT_CLASS_NAME_INDEX.load(Ordering::Relaxed);
    if cached != 0 {
        return comp_idx == cached;
    }

    if !is_prey_rat_name_in_pool(module_base, comp_idx) {
        return false;
    }
    CACHED_PREY_RAT_CLASS_NAME_INDEX.store(comp_idx, Ordering::Relaxed);
    true
}

/// Reads an immutable `FNameEntry` from UE 4.26's `GNamePool` and checks exact `"BP_Prey_Rat_C"`.
#[cfg(windows)]
fn is_prey_rat_name_in_pool(module_base: usize, comp_idx: u32) -> bool {
    let init_flag_addr: usize = module_base + RVA_NAME_POOL_INITIALIZED;
    // SAFETY: `init_flag_addr` is signature-verified `bool bNamePoolInitialized` (`0x4B1AB5C`).
    let initialized: u8 =
        unsafe { AtomicU8::from_ptr(init_flag_addr as *mut u8).load(Ordering::Acquire) };
    if initialized == 0 {
        return false;
    }

    let block_idx: usize = (comp_idx >> 16) as usize;
    if block_idx >= FNAME_POOL_MAX_BLOCKS {
        return false;
    }
    let Some(entry_offset): Option<usize> =
        ((comp_idx & 0xFFFF) as usize).checked_mul(FNAME_ENTRY_STRIDE)
    else {
        return false;
    };
    let Some(header_end): Option<usize> = entry_offset.checked_add(FNAME_ENTRY_HEADER_BYTES) else {
        return false;
    };
    if header_end > FNAME_POOL_BLOCK_BYTES {
        return false;
    }

    let Some(block_slot_addr): Option<usize> = module_base
        .checked_add(RVA_GNAME_POOL)
        .and_then(|addr: usize| addr.checked_add(OFFSET_FNAME_POOL_BLOCKS))
        .and_then(|addr: usize| {
            block_idx
                .checked_mul(std::mem::size_of::<usize>())
                .and_then(|off: usize| addr.checked_add(off))
        })
    else {
        return false;
    };
    // SAFETY: `block_idx < 8192` inside `FNamePool::Entries.Blocks[8192]`; block pointers are
    // write-once and permanent for the lifetime of the process.
    let block_ptr: usize =
        unsafe { AtomicUsize::from_ptr(block_slot_addr as *mut usize).load(Ordering::Acquire) };
    if !is_plausible_user_addr(block_ptr) || (block_ptr & 1) != 0 {
        return false;
    }

    let Some(entry_addr): Option<usize> = block_ptr.checked_add(entry_offset) else {
        return false;
    };
    // SAFETY: `entry_addr` lies bounds-checked inside the published 128 KiB `FNamePool` block.
    let header: u16 = unsafe { std::ptr::read_unaligned(entry_addr as *const u16) };
    let (is_wide, char_len): (bool, usize) = decode_fname_entry_header(header);
    if char_len != PREY_RAT_CLASS_NAME_LEN {
        return false;
    }

    let Some(payload_addr): Option<usize> = entry_addr.checked_add(FNAME_ENTRY_HEADER_BYTES) else {
        return false;
    };
    if is_wide {
        let payload_bytes: usize = char_len * std::mem::size_of::<u16>();
        if header_end
            .checked_add(payload_bytes)
            .is_none_or(|end: usize| end > FNAME_POOL_BLOCK_BYTES)
        {
            return false;
        }
        let mut units: [u16; PREY_RAT_CLASS_NAME_LEN] = [0u16; PREY_RAT_CLASS_NAME_LEN];
        // SAFETY: `payload_addr..payload_addr + 26` lies inside the live 128 KiB `FNamePool` block.
        unsafe {
            std::ptr::copy_nonoverlapping(
                payload_addr as *const u8,
                units.as_mut_ptr().cast::<u8>(),
                payload_bytes,
            );
        }
        match_prey_rat_class_name_wide(&units)
    } else {
        if header_end
            .checked_add(char_len)
            .is_none_or(|end: usize| end > FNAME_POOL_BLOCK_BYTES)
        {
            return false;
        }
        // SAFETY: `payload_addr..payload_addr + 13` lies inside the live 128 KiB `FNamePool` block.
        let bytes: &[u8] =
            unsafe { std::slice::from_raw_parts(payload_addr as *const u8, char_len) };
        match_prey_rat_class_name(bytes)
    }
}

/// Reads the unique `(InternalIndex, SerialNumber)` identity token of a live `UObject` from
/// `GUObjectArray`, returning `None` if the slot has no allocated weak-pointer `SerialNumber`.
#[cfg(windows)]
fn read_uobject_identity_token(module_base: usize, obj: usize) -> Option<u64> {
    // SAFETY: `obj` was just confirmed live via `is_uobject_alive`; `+0x0C` is `InternalIndex`.
    let internal_index: i32 = unsafe { *((obj + OFFSET_UOBJECT_INTERNAL_INDEX) as *const i32) };
    let item_addr: usize = lookup_uobject_item(module_base, internal_index)?;
    // SAFETY: `item_addr` is a validated 24-byte `FUObjectItem` slab entry.
    let item_obj: usize = unsafe { *((item_addr + OFFSET_FUOBJECT_ITEM_OBJECT) as *const usize) };
    if item_obj != obj {
        return None;
    }
    // SAFETY: Same live `FUObjectItem`; `+0x08` is `Flags` (`u32`).
    let flags: u32 = unsafe { *((item_addr + OFFSET_FUOBJECT_ITEM_FLAGS) as *const u32) };
    if (flags & FUOBJECT_FLAG_INVALID_MASK) != 0 {
        return None;
    }
    // SAFETY: Same live `FUObjectItem`; `+0x10` is `SerialNumber` (`i32`), verified via
    // `FWeakObjectPtr::Get`.
    let serial_number: i32 =
        unsafe { *((item_addr + OFFSET_FUOBJECT_ITEM_SERIAL_NUMBER) as *const i32) };
    pack_rat_identity(internal_index, serial_number)
}

/// Applies the exact vanilla friendly (blue) outline path from `SetActorRevealed`:
/// calls `IDH_ColorMaskInterface::Execute_GetColorMaskComponents`, invokes `SetFriendly(true)`
/// followed by `SetEnemy(false)` on every live component, and frees the returned `TArray`.
#[cfg(windows)]
fn apply_friendly_color_mask(module_base: usize, actor: usize) {
    let mut comps: UeTArrayUsize = UeTArrayUsize {
        data: 0,
        num: 0,
        max: 0,
    };
    let get_comps_addr: usize = module_base + RVA_COLOR_MASK_EXEC_GET_COMPONENTS;
    // SAFETY: `get_comps_addr` is signature-verified
    // `IDH_ColorMaskInterface::Execute_GetColorMaskComponents(TArray* Out, const UObject* Target)`
    // (`0xF1E3E0`), taking the hidden Win64 `sret` pointer in `rcx` and `actor` in `rdx`.
    let get_comps_fn: extern "system" fn(*mut UeTArrayUsize, usize) -> *mut UeTArrayUsize =
        unsafe { std::mem::transmute(get_comps_addr) };
    let _out: *mut UeTArrayUsize = get_comps_fn(&raw mut comps, actor);

    if is_plausible_aligned_ptr(comps.data) && comps.num > 0 && comps.max >= comps.num {
        let count: usize = usize::try_from(comps.num)
            .unwrap_or(0)
            .min(MAX_COLOR_MASK_COMPONENTS);
        let set_friendly_addr: usize = module_base + RVA_COLOR_MASK_SET_FRIENDLY;
        let set_enemy_addr: usize = module_base + RVA_COLOR_MASK_SET_ENEMY;
        // SAFETY: `set_friendly_addr` (`0xE1DA90`) is signature-verified
        // `UDH_ColorMaskComponent::SetFriendly(bool)`.
        let set_friendly_fn: extern "system" fn(usize, u8) =
            unsafe { std::mem::transmute(set_friendly_addr) };
        // SAFETY: `set_enemy_addr` (`0xE1D950`) is signature-verified
        // `UDH_ColorMaskComponent::SetEnemy(bool)`.
        let set_enemy_fn: extern "system" fn(usize, u8) =
            unsafe { std::mem::transmute(set_enemy_addr) };

        for idx in 0..count {
            let Some(slot_addr): Option<usize> = comps
                .data
                .checked_add(idx.saturating_mul(std::mem::size_of::<usize>()))
            else {
                break;
            };
            // SAFETY: `idx < comps.num <= comps.max` inside the freshly allocated `TArray`.
            let comp: usize = unsafe { *(slot_addr as *const usize) };
            if is_uobject_alive(module_base, comp) {
                set_friendly_fn(comp, 1);
                set_enemy_fn(comp, 0);
            }
        }
    }

    if is_plausible_aligned_ptr(comps.data) {
        let free_addr: usize = module_base + RVA_FMEMORY_FREE;
        // SAFETY: `free_addr` is signature-verified `FMemory::Free(void*)` (`0x10D50F0`), and
        // `comps.data` was allocated by `Execute_GetColorMaskComponents` via UE4's allocator.
        let free_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(free_addr) };
        free_fn(comps.data);
    }
}
