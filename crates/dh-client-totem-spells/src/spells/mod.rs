#[cfg(windows)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};

#[cfg(windows)]
use crate::consts::patch::{DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET, PE_HEADER_PROBE_LEN};
#[cfg(windows)]
use crate::consts::ue4::{
    MAX_ONLINE_CODE_UNITS, OFFSET_TOTEM_SPELL_CASTER, OFFSET_TOTEM_SPELL_ONLINE_CODE,
    RVA_HUMAN_CHARACTER_IS_THRALL, SIG_HUMAN_CHARACTER_IS_THRALL,
};
use crate::consts::ue4::{
    MAX_PLAUSIBLE_USER_ADDR, MIN_PLAUSIBLE_USER_ADDR, TRANSFER_ONLINE_CODE_UTF16,
};
#[cfg(windows)]
use crate::consts::win32::{INITIAL_MODULE_PATH_UTF16, MAX_MODULE_PATH_UTF16};
#[cfg(windows)]
use crate::grimoire::prepare_grimoire_detour_bindings;
#[cfg(windows)]
use crate::grimoire::ue4_ui::is_plausible_aligned_ptr;
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::{
    install_spell_detours, is_target_process_path, parse_pe_size_of_image, verify_image_signature,
};
#[cfg(windows)]
use crate::structs::patch::DetourBinding;
use crate::structs::patch::PatchReport;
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

/// Returns `true` when `units` (UTF-16LE `FString` slice, with or without trailing NUL)
/// equals `"Transfer"`, the exact `OnlineCode` of custom spell `TS_Transfer_C` (`エネルギー譲渡`).
#[must_use]
pub fn is_transfer_online_code(units: &[u16]) -> bool {
    let trimmed: &[u16] = match units.last() {
        Some(&0) => &units[..units.len().saturating_sub(1)],
        _ => units,
    };
    trimmed == TRANSFER_ONLINE_CODE_UTF16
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

    let mut bindings: Vec<DetourBinding> = Vec::with_capacity(7);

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
            "signature mismatch for ADH_HumanCharacter::IsThrall (0xDD7560); skipping custom spell target filter",
        );
        report.skipped += 1;
    }

    if let Some(grimoire_bindings) = prepare_grimoire_detour_bindings(module_base, image_size) {
        bindings.extend_from_slice(&grimoire_bindings);
    } else {
        report.skipped += 6;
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
/// `ValidCastingTargets`, corpse/doppelganger/brig flags) remain authoritative. When the spell
/// is `TS_Transfer_C` (`OnlineCode == "Transfer"`), additionally restricts targeting strictly to
/// Thrall teammates (`ADH_HumanCharacter::IsThrall` `0xDD7560`, populated on the Thrall client by
/// `ADH_PlayerState::OnRep_OtherThralls` `0xEBBD40`) and excludes the caster itself.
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

/// Applies the `TS_Transfer` client targeting filter on top of a vanilla-valid candidate target.
#[cfg(windows)]
fn filter_custom_spell_target(spell: usize, target: usize, vanilla_valid: u8) -> u8 {
    if !is_plausible_aligned_ptr(spell) || !is_plausible_aligned_ptr(target) {
        return vanilla_valid;
    }
    if !spell_has_transfer_online_code(spell) {
        return vanilla_valid;
    }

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

    // Because `TS_Transfer`'s `ValidCastingTargets` is `[ADH_HumanCharacter]` and `vanilla_valid != 0`,
    // `target` is guaranteed to be a live `ADH_HumanCharacter*`.
    let is_thrall_addr: usize = module_base + RVA_HUMAN_CHARACTER_IS_THRALL;
    // SAFETY: `is_thrall_addr` is signature-verified `ADH_HumanCharacter::IsThrall()` (`0xDD7560`).
    let is_thrall_fn: extern "system" fn(usize) -> u8 =
        unsafe { std::mem::transmute(is_thrall_addr) };
    u8::from(is_thrall_fn(target) != 0)
}

/// Returns `true` if `spell`'s `UDH_TotemSpell::OnlineCode` (`+0x58`) equals `"Transfer"`.
#[cfg(windows)]
fn spell_has_transfer_online_code(spell: usize) -> bool {
    // SAFETY: `spell` is an 8-byte-aligned live `UDH_TotemSpell*`; `+0x58` is verified `FString OnlineCode`.
    let online_code: UeFString =
        unsafe { *((spell + OFFSET_TOTEM_SPELL_ONLINE_CODE) as *const UeFString) };
    if !is_plausible_user_addr(online_code.data)
        || (online_code.data & 1) != 0
        || online_code.max < online_code.num
    {
        return false;
    }
    let Ok(unit_count): Result<usize, std::num::TryFromIntError> = usize::try_from(online_code.num)
    else {
        return false;
    };
    if unit_count == 0 || unit_count > MAX_ONLINE_CODE_UNITS {
        return false;
    }
    let Some(byte_len): Option<usize> = unit_count.checked_mul(std::mem::size_of::<u16>()) else {
        return false;
    };
    let Some(last_byte): Option<usize> = online_code.data.checked_add(byte_len - 1) else {
        return false;
    };
    if !is_plausible_user_addr(last_byte) {
        return false;
    }

    // SAFETY: `online_code.data` points to `unit_count` aligned UTF-16LE units inside canonical
    // user space owned by a live `FString`.
    let units: &[u16] =
        unsafe { std::slice::from_raw_parts(online_code.data as *const u16, unit_count) };
    is_transfer_online_code(units)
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
