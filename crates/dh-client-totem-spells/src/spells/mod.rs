#[cfg(windows)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};

#[cfg(windows)]
use crate::consts::patch::{DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET, PE_HEADER_PROBE_LEN};
use crate::consts::ue4::{
    FNAME_ENTRY_LEN_SHIFT, FNAME_ENTRY_WIDE_BIT, MAX_PLAUSIBLE_USER_ADDR, MIN_PLAUSIBLE_USER_ADDR,
    TRANSFER_ONLINE_CODE_UTF16,
};
#[cfg(windows)]
use crate::consts::ue4::{
    FUOBJECT_FLAG_INVALID_MASK, FUOBJECT_ITEM_STRIDE, MAX_ONLINE_CODE_UNITS,
    OFFSET_FUOBJECT_ITEM_FLAGS, OFFSET_FUOBJECT_ITEM_OBJECT, OFFSET_TOTEM_SPELL_CASTER,
    OFFSET_TOTEM_SPELL_ONLINE_CODE, OFFSET_UOBJECT_INTERNAL_INDEX, RVA_GUOBJECT_ARRAY_NUM_ELEMENTS,
    RVA_GUOBJECT_ARRAY_OBJECTS, RVA_HUMAN_CHARACTER_IS_THRALL, SIG_HUMAN_CHARACTER_IS_THRALL,
    UOBJECT_ARRAY_CHUNK_SHIFT, UOBJECT_ARRAY_SLOT_MASK,
};
#[cfg(windows)]
use crate::consts::win32::{INITIAL_MODULE_PATH_UTF16, MAX_MODULE_PATH_UTF16};
#[cfg(windows)]
use crate::grimoire::prepare_grimoire_detour_bindings;
#[cfg(windows)]
use crate::grimoire::ue4_ui::is_plausible_aligned_ptr;
#[cfg(windows)]
use crate::hell_manifest::prepare_hell_manifest_detour_bindings;
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::{
    install_spell_detours, is_target_process_path, parse_pe_size_of_image, verify_image_signature,
};
#[cfg(windows)]
use crate::preload::prepare_preload_detour_bindings;
#[cfg(windows)]
use crate::spirit_vision::prepare_spirit_vision_detour_bindings;
#[cfg(windows)]
use crate::structs::patch::DetourBinding;
use crate::structs::patch::PatchReport;
use crate::structs::ue4::CustomSpellTargetRule;
#[cfg(windows)]
use crate::structs::ue4::UeFString;

/// Cached report of the one-time installation performed on `DLL_PROCESS_ATTACH`.
static INSTALL_REPORT: OnceLock<PatchReport> = OnceLock::new();

/// Base address of `DreadHunger-Win64-Shipping.exe` recorded during install.
#[cfg(windows)]
static LOADED_MODULE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline address for `UDH_TotemSpell::IsValidCastingTarget`.
#[cfg(windows)]
static ORIG_IS_VALID_CASTING_TARGET: AtomicUsize = AtomicUsize::new(0);

/// Returns `true` if `addr` lies within canonical x64 user-mode virtual address bounds.
#[must_use]
pub const fn is_plausible_user_addr(addr: usize) -> bool {
    addr >= MIN_PLAUSIBLE_USER_ADDR && addr <= MAX_PLAUSIBLE_USER_ADDR
}

/// Decodes a UE 4.26 `FNameEntryHeader` (`u16`) into `(is_wide, char_len)`.
#[must_use]
pub const fn decode_fname_entry_header(header: u16) -> (bool, usize) {
    let is_wide: bool = (header & FNAME_ENTRY_WIDE_BIT) != 0;
    let char_len: usize = (header >> FNAME_ENTRY_LEN_SHIFT) as usize;
    (is_wide, char_len)
}

/// Trims a single optional trailing NUL unit from a UTF-16LE `FString` slice.
#[must_use]
fn trim_trailing_nul_utf16(units: &[u16]) -> &[u16] {
    match units.last() {
        Some(&0) => &units[..units.len().saturating_sub(1)],
        _ => units,
    }
}

/// Returns `true` when `units` (UTF-16LE `FString` slice, with or without trailing NUL)
/// equals `"Transfer"`, the exact `OnlineCode` of custom spell `TS_Transfer_C` (`エネルギー譲渡`).
#[must_use]
pub fn is_transfer_online_code(units: &[u16]) -> bool {
    trim_trailing_nul_utf16(units) == TRANSFER_ONLINE_CODE_UTF16
}

/// Classifies a UTF-16LE `UDH_TotemSpell::OnlineCode` into its client-side targeting filter rule.
#[must_use]
pub fn classify_custom_spell_online_code(units: &[u16]) -> Option<CustomSpellTargetRule> {
    if trim_trailing_nul_utf16(units) == TRANSFER_ONLINE_CODE_UTF16 {
        return Some(CustomSpellTargetRule::TransferThrallTeammate);
    }
    None
}

/// Evaluates whether a non-self, vanilla-valid `ADH_HumanCharacter` candidate passes `rule`.
#[must_use]
pub const fn target_matches_rule(rule: CustomSpellTargetRule, is_thrall: bool) -> bool {
    match rule {
        CustomSpellTargetRule::TransferThrallTeammate => is_thrall,
    }
}

/// Returns the cached [`PatchReport`] from the one-time companion DLL installation, if already run.
#[must_use]
pub fn last_install_report() -> Option<PatchReport> {
    INSTALL_REPORT.get().copied()
}

/// Installs the custom totem spell client hooks when hosted inside `DreadHunger-Win64-Shipping.exe`.
#[must_use]
pub fn install_totem_spells_companion_if_target() -> PatchReport {
    *INSTALL_REPORT.get_or_init(install_once_impl)
}

/// Registers the executable original-call trampoline address for `UDH_TotemSpell::IsValidCastingTarget`.
#[cfg(windows)]
fn set_orig_is_valid_casting_target(addr: usize) {
    ORIG_IS_VALID_CASTING_TARGET.store(addr, Ordering::Release);
}

/// Performs the one-time process check, helper signature check, and `RW -> RX` detour installation.
#[cfg(windows)]
fn install_once_impl() -> PatchReport {
    let mut report: PatchReport = PatchReport::default();

    let Some(exe_path): Option<String> = query_current_exe_path() else {
        log_line("failed to query current executable path; skipping");
        return report;
    };
    if !is_target_process_path(&exe_path) {
        return report;
    }

    // SAFETY: Passing `None` to `GetModuleHandleW` returns the main executable image base.
    let Ok(module_handle): Result<HMODULE, windows::core::Error> =
        (unsafe { GetModuleHandleW(None) })
    else {
        log_line("GetModuleHandleW(None) failed; skipping");
        return report;
    };
    let module_base: usize = module_handle.0 as usize;
    if !is_plausible_user_addr(module_base) {
        log_line("invalid module base address; skipping");
        return report;
    }

    // SAFETY: Leading `0x1000` bytes of the main PE module are always mapped readable headers.
    let pe_headers: &[u8] =
        unsafe { std::slice::from_raw_parts(module_base as *const u8, PE_HEADER_PROBE_LEN) };
    let Some(image_size): Option<usize> = parse_pe_size_of_image(pe_headers) else {
        log_line("failed to parse PE SizeOfImage; skipping");
        return report;
    };

    let mut bindings: Vec<DetourBinding> = Vec::with_capacity(16);

    let is_thrall_ok: bool = verify_image_signature(
        module_base,
        image_size,
        RVA_HUMAN_CHARACTER_IS_THRALL,
        SIG_HUMAN_CHARACTER_IS_THRALL,
    );
    if is_thrall_ok {
        LOADED_MODULE_BASE.store(module_base, Ordering::Release);
        bindings.push(DetourBinding {
            spec: &DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET,
            handler_addr: detour_is_valid_casting_target as *const () as usize,
            register_orig: set_orig_is_valid_casting_target,
        });
    } else {
        log_line(
            "signature mismatch for ADH_HumanCharacter::IsThrall (0xDD7560); skipping custom spell target filters",
        );
        report.skipped += 1;
    }

    if let Some(grimoire_bindings) = prepare_grimoire_detour_bindings(module_base, image_size) {
        bindings.extend_from_slice(&grimoire_bindings);
    } else {
        report.skipped += 6;
    }

    if let Some(preload_bindings) = prepare_preload_detour_bindings(module_base, image_size) {
        bindings.extend_from_slice(&preload_bindings);
    } else {
        report.skipped += 2;
    }

    if let Some(spirit_vision_bindings) =
        prepare_spirit_vision_detour_bindings(module_base, image_size)
    {
        bindings.extend_from_slice(&spirit_vision_bindings);
    } else {
        report.skipped += 2;
    }

    if let Some(hell_bindings) = prepare_hell_manifest_detour_bindings(module_base, image_size) {
        bindings.extend_from_slice(&hell_bindings);
    } else {
        report.skipped += 3;
    }

    install_spell_detours(module_base, image_size, &bindings, &mut report);

    log_line(&format!(
        "install complete: applied={} already_applied={} skipped={}",
        report.applied, report.already_applied, report.skipped
    ));
    report
}

/// Non-Windows stub returning an empty [`PatchReport`].
#[cfg(not(windows))]
fn install_once_impl() -> PatchReport {
    PatchReport::default()
}

/// Game-thread detour around `UDH_TotemSpell::IsValidCastingTarget(const AActor* Target)` (`0xEED5C0`).
///
/// Calls the vanilla implementation first so all standard validity checks (`PendingKill`,
/// `ValidCastingTargets`, corpse/doppelganger/brig flags) remain authoritative, then restricts
/// `TS_Transfer_C` (`OnlineCode == "Transfer"`) to living Thrall teammates (excluding caster) via
/// `ADH_HumanCharacter::IsThrall` (`0xDD7560`).
#[cfg(windows)]
extern "system" fn detour_is_valid_casting_target(spell: usize, target: usize) -> u8 {
    let orig_addr: usize = ORIG_IS_VALID_CASTING_TARGET.load(Ordering::Acquire);
    if orig_addr == 0 {
        return 0;
    }

    // SAFETY: `orig_addr` is our verified `RX` trampoline executing `UDH_TotemSpell::IsValidCastingTarget`.
    let orig_fn: extern "system" fn(usize, usize) -> u8 = unsafe { std::mem::transmute(orig_addr) };
    let vanilla_valid: u8 = orig_fn(spell, target);
    if vanilla_valid == 0 {
        return 0;
    }

    std::panic::catch_unwind(|| filter_custom_spell_target(spell, target, vanilla_valid))
        .unwrap_or(vanilla_valid)
}

/// Applies custom totem-spell client targeting filters on top of a vanilla-valid candidate target.
#[cfg(windows)]
fn filter_custom_spell_target(spell: usize, target: usize, vanilla_valid: u8) -> u8 {
    if !is_plausible_aligned_ptr(spell) || !is_plausible_aligned_ptr(target) {
        return vanilla_valid;
    }
    let Some(rule): Option<CustomSpellTargetRule> = read_spell_target_rule(spell) else {
        return vanilla_valid;
    };

    // Exclude caster itself when called on an active spell instance (`HasValidCastingTarget`).
    // SAFETY: `spell` is an 8-byte-aligned live `UDH_TotemSpell*` passed into `IsValidCastingTarget`;
    // `+0x118` is verified `UDH_TotemSpell::Caster` (`AActor*`, null on CDO).
    let caster: usize = unsafe { *((spell + OFFSET_TOTEM_SPELL_CASTER) as *const usize) };
    if caster != 0 && caster == target {
        return 0;
    }

    let module_base: usize = LOADED_MODULE_BASE.load(Ordering::Acquire);
    if !is_plausible_aligned_ptr(module_base) {
        return vanilla_valid;
    }

    match rule {
        CustomSpellTargetRule::TransferThrallTeammate => {
            // Because `TS_Transfer_C` restricts `ValidCastingTargets` to `[ADH_HumanCharacter]`
            // and `vanilla_valid != 0`, `target` is a live `ADH_HumanCharacter*`.
            let is_thrall: bool = is_human_thrall(module_base, target);
            u8::from(target_matches_rule(rule, is_thrall))
        }
    }
}

/// Calls signature-verified `ADH_HumanCharacter::IsThrall()` (`0xDD7560`).
#[cfg(windows)]
fn is_human_thrall(module_base: usize, target: usize) -> bool {
    let is_thrall_addr: usize = module_base + RVA_HUMAN_CHARACTER_IS_THRALL;
    // SAFETY: `is_thrall_addr` is signature-verified `ADH_HumanCharacter::IsThrall()` (`0xDD7560`),
    // and `target` is a live `ADH_HumanCharacter*`.
    let is_thrall_fn: extern "system" fn(usize) -> u8 =
        unsafe { std::mem::transmute(is_thrall_addr) };
    is_thrall_fn(target) != 0
}

/// Checks `GUObjectArray` liveness for `obj`, rejecting null/unaligned pointers, out-of-range
/// `InternalIndex`, stale recycled slots (`item.Object != obj`), and `PendingKill | Unreachable`
/// (`0x3000_0000`).
#[cfg(windows)]
pub(crate) fn is_uobject_alive(module_base: usize, obj: usize) -> bool {
    if !is_plausible_aligned_ptr(obj) {
        return false;
    }
    // SAFETY: `RVA_GUOBJECT_ARRAY_NUM_ELEMENTS` (`0x4B46B9C`) is image-bounds-checked and
    // signature-locked via `FWeakObjectPtr::Get` (`0x13E6CFF`).
    let num_elements: i32 =
        unsafe { *((module_base + RVA_GUOBJECT_ARRAY_NUM_ELEMENTS) as *const i32) };
    if num_elements <= 0 {
        return false;
    }
    // SAFETY: `obj` is a plausible 8-byte-aligned `UObject*` walked on the game thread;
    // `+0x0C` is verified `UObject::InternalIndex` (`i32`).
    let internal_index: i32 = unsafe { *((obj + OFFSET_UOBJECT_INTERNAL_INDEX) as *const i32) };
    if internal_index < 0 || internal_index >= num_elements {
        return false;
    }
    let Ok(idx): Result<usize, std::num::TryFromIntError> = usize::try_from(internal_index) else {
        return false;
    };

    // SAFETY: `RVA_GUOBJECT_ARRAY_OBJECTS` (`0x4B46B88`) is image-bounds-checked and
    // signature-locked via `FWeakObjectPtr::Get` (`0x13E6CFF`).
    let objects_ptr: usize =
        unsafe { *((module_base + RVA_GUOBJECT_ARRAY_OBJECTS) as *const usize) };
    if !is_plausible_aligned_ptr(objects_ptr) {
        return false;
    }

    let chunk_idx: usize = idx >> UOBJECT_ARRAY_CHUNK_SHIFT;
    let slot_idx: usize = idx & UOBJECT_ARRAY_SLOT_MASK;
    let Some(chunk_off): Option<usize> = chunk_idx.checked_mul(std::mem::size_of::<usize>()) else {
        return false;
    };
    let Some(chunk_ptr_addr): Option<usize> = objects_ptr.checked_add(chunk_off) else {
        return false;
    };
    if !is_plausible_aligned_ptr(chunk_ptr_addr) {
        return false;
    }
    // SAFETY: `idx < num_elements`, so `Objects[chunk_idx]` is within allocated chunk pointers.
    let chunk_ptr: usize = unsafe { *(chunk_ptr_addr as *const usize) };
    if !is_plausible_aligned_ptr(chunk_ptr) {
        return false;
    }

    let Some(item_off): Option<usize> = slot_idx.checked_mul(FUOBJECT_ITEM_STRIDE) else {
        return false;
    };
    let Some(item_addr): Option<usize> = chunk_ptr.checked_add(item_off) else {
        return false;
    };
    if !is_plausible_aligned_ptr(item_addr) {
        return false;
    }

    // SAFETY: `chunk_ptr` is a live `FUObjectItem[65536]` slab and `item_addr` is 8-byte-aligned
    // (`FUOBJECT_ITEM_STRIDE == 24`).
    let item_obj: usize = unsafe { *((item_addr + OFFSET_FUOBJECT_ITEM_OBJECT) as *const usize) };
    if item_obj != obj {
        return false;
    }
    // SAFETY: Same live `FUObjectItem`; `+0x08` is `EInternalObjectFlags` (`i32`/`u32`).
    let flags: u32 = unsafe { *((item_addr + OFFSET_FUOBJECT_ITEM_FLAGS) as *const u32) };
    (flags & FUOBJECT_FLAG_INVALID_MASK) == 0
}

/// Reads `spell`'s `UDH_TotemSpell::OnlineCode` (`+0x58`) and maps it to a [`CustomSpellTargetRule`].
#[cfg(windows)]
#[must_use]
pub(crate) fn read_spell_target_rule(spell: usize) -> Option<CustomSpellTargetRule> {
    // SAFETY: `spell` is an 8-byte-aligned live `UDH_TotemSpell*`; `+0x58` is verified `FString OnlineCode`.
    let online_code: UeFString =
        unsafe { *((spell + OFFSET_TOTEM_SPELL_ONLINE_CODE) as *const UeFString) };
    if !is_plausible_user_addr(online_code.data)
        || (online_code.data & 1) != 0
        || online_code.max < online_code.num
    {
        return None;
    }
    let Ok(unit_count): Result<usize, std::num::TryFromIntError> = usize::try_from(online_code.num)
    else {
        return None;
    };
    if unit_count == 0 || unit_count > MAX_ONLINE_CODE_UNITS {
        return None;
    }
    let byte_len: usize = unit_count.checked_mul(std::mem::size_of::<u16>())?;
    let last_byte: usize = online_code.data.checked_add(byte_len - 1)?;
    if !is_plausible_user_addr(last_byte) {
        return None;
    }

    // SAFETY: `online_code.data` points to `unit_count` aligned UTF-16LE units inside canonical
    // user space owned by a live `FString`.
    let units: &[u16] =
        unsafe { std::slice::from_raw_parts(online_code.data as *const u16, unit_count) };
    classify_custom_spell_online_code(units)
}

/// Queries the current process executable path via `GetModuleFileNameW`.
#[cfg(windows)]
fn query_current_exe_path() -> Option<String> {
    let mut cap: usize = INITIAL_MODULE_PATH_UTF16;
    while cap <= MAX_MODULE_PATH_UTF16 {
        let mut buf: Vec<u16> = vec![0u16; cap];
        // SAFETY: `GetModuleFileNameW` writes at most `buf.len()` UTF-16 code units.
        let written: usize = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
        if written == 0 {
            return None;
        }
        if written < buf.len() {
            return Some(String::from_utf16_lossy(&buf[..written]));
        }
        cap = cap.saturating_mul(2);
    }
    None
}
