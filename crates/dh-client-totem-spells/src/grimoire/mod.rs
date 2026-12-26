pub mod artwork;
pub mod pagination;
#[cfg(windows)]
pub mod ue4_ui;

#[cfg(windows)]
use std::cell::Cell;
#[cfg(windows)]
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(windows)]
use std::sync::{Mutex, MutexGuard, OnceLock};

#[cfg(windows)]
use crate::consts::grimoire::{
    DETOUR_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT, DETOUR_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED,
    DETOUR_SPELL_LIST_NATIVE_DESTRUCT, DETOUR_SPELL_LIST_POPULATE_SPELLS,
    DETOUR_UBUTTON_SLATE_HANDLE_CLICKED, DETOUR_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL,
    GRIMOIRE_DETOUR_SPECS, GRIMOIRE_SPELLS_PER_PAGE, MAX_GRIMOIRE_SPELLS,
    OFFSET_FPOINTER_EVENT_WHEEL_DELTA, OFFSET_GRIMOIRE_SPELLS_PAGE_SPELL_LIST,
};
#[cfg(windows)]
use crate::grimoire::ue4_ui::{
    alloc_ue_spell_tarray, create_pager_bar_for_page, free_ue_ptr, is_plausible_aligned_ptr,
    is_spell_class_available, is_widget_visible, play_page_turn_sound, sync_pager_bar_ui,
    verify_grimoire_helpers,
};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::verify_image_signature;
#[cfg(windows)]
use crate::structs::grimoire::{GrimoirePagerRegistry, PageFlipPlan, PagerBarWidgets};
#[cfg(windows)]
use crate::structs::patch::DetourBinding;
#[cfg(windows)]
use crate::structs::ue4::UeTArrayUsize;

pub use artwork::{generate_weathered_arrow_bgra, unit_f32_to_u8};
pub use pagination::{
    format_page_label, format_page_parts, pack_fvector2d, page_slice_bounds, step_page, total_pages,
};

/// Cached base address of `DreadHunger-Win64-Shipping.exe` for Grimoire pagination callbacks.
#[cfg(windows)]
static GRIMOIRE_MODULE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Fast-path counter of currently live `UDH_GrimoireSpellsPage` instances (avoids mutex overhead
/// on unrelated global `UButton::SlateHandleClicked` and `UUserWidget::NativeOnMouseWheel` events).
#[cfg(windows)]
static ACTIVE_PAGER_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Original-call trampoline for `UDH_SpellListWidget::PopulateSpells`.
#[cfg(windows)]
static ORIG_POPULATE_SPELLS: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline for `UDH_SpellListWidget::NativeDestruct`.
#[cfg(windows)]
static ORIG_SPELL_LIST_DESTRUCT: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline for `UDH_GrimoireSpellsPage::NativeOnInitialized`.
#[cfg(windows)]
static ORIG_SPELLS_PAGE_ON_INITIALIZED: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline for `UDH_GrimoireSpellsPage::NativeDestruct`.
#[cfg(windows)]
static ORIG_SPELLS_PAGE_DESTRUCT: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline for `UButton::SlateHandleClicked`.
#[cfg(windows)]
static ORIG_BUTTON_SLATE_CLICKED: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline for `UUserWidget::NativeOnMouseWheel`.
#[cfg(windows)]
static ORIG_USER_WIDGET_MOUSE_WHEEL: AtomicUsize = AtomicUsize::new(0);

/// Mutex-protected registry of active Grimoire pages, cached spell lists, and pagination buttons.
#[cfg(windows)]
static PAGER_REGISTRY: OnceLock<Mutex<GrimoirePagerRegistry>> = OnceLock::new();

#[cfg(windows)]
thread_local! {
    /// Re-entrancy flag set while our own page-flip code invokes original `PopulateSpells`.
    static IN_INTERNAL_POPULATE: Cell<bool> = const { Cell::new(false) };
}

/// Returns the global [`GrimoirePagerRegistry`] mutex.
#[cfg(windows)]
fn pager_registry() -> &'static Mutex<GrimoirePagerRegistry> {
    PAGER_REGISTRY.get_or_init(|| Mutex::new(GrimoirePagerRegistry::default()))
}

/// Verifies all UE4 / UMG helper signatures and all 6 detour prologues atomically,
/// returning the 6 Grimoire pagination detour bindings only when every check passes.
#[cfg(windows)]
pub(crate) fn prepare_grimoire_detour_bindings(
    module_base: usize,
    image_size: usize,
) -> Option<[DetourBinding; 6]> {
    if !verify_grimoire_helpers(module_base, image_size) {
        return None;
    }
    for spec in GRIMOIRE_DETOUR_SPECS {
        if !verify_image_signature(module_base, image_size, spec.rva, spec.expected_prologue) {
            log_line(&format!(
                "grimoire detour prologue mismatch for '{}' (0x{:X}); disabling pagination",
                spec.name, spec.rva
            ));
            return None;
        }
    }
    GRIMOIRE_MODULE_BASE.store(module_base, Ordering::Release);
    Some([
        DetourBinding {
            spec: &DETOUR_SPELL_LIST_POPULATE_SPELLS,
            handler_addr: detour_populate_spells as *const () as usize,
            register_orig: set_orig_populate_spells,
        },
        DetourBinding {
            spec: &DETOUR_SPELL_LIST_NATIVE_DESTRUCT,
            handler_addr: detour_spell_list_destruct as *const () as usize,
            register_orig: set_orig_spell_list_destruct,
        },
        DetourBinding {
            spec: &DETOUR_GRIMOIRE_SPELLS_PAGE_ON_INITIALIZED,
            handler_addr: detour_spells_page_on_initialized as *const () as usize,
            register_orig: set_orig_spells_page_on_initialized,
        },
        DetourBinding {
            spec: &DETOUR_GRIMOIRE_SPELLS_PAGE_NATIVE_DESTRUCT,
            handler_addr: detour_spells_page_destruct as *const () as usize,
            register_orig: set_orig_spells_page_destruct,
        },
        DetourBinding {
            spec: &DETOUR_UBUTTON_SLATE_HANDLE_CLICKED,
            handler_addr: detour_button_slate_clicked as *const () as usize,
            register_orig: set_orig_button_slate_clicked,
        },
        DetourBinding {
            spec: &DETOUR_UUSERWIDGET_NATIVE_ON_MOUSE_WHEEL,
            handler_addr: detour_user_widget_mouse_wheel as *const () as usize,
            register_orig: set_orig_user_widget_mouse_wheel,
        },
    ])
}

#[cfg(windows)]
fn set_orig_populate_spells(addr: usize) {
    ORIG_POPULATE_SPELLS.store(addr, Ordering::Release);
}

#[cfg(windows)]
fn set_orig_spell_list_destruct(addr: usize) {
    ORIG_SPELL_LIST_DESTRUCT.store(addr, Ordering::Release);
}

#[cfg(windows)]
fn set_orig_spells_page_on_initialized(addr: usize) {
    ORIG_SPELLS_PAGE_ON_INITIALIZED.store(addr, Ordering::Release);
}

#[cfg(windows)]
fn set_orig_spells_page_destruct(addr: usize) {
    ORIG_SPELLS_PAGE_DESTRUCT.store(addr, Ordering::Release);
}

#[cfg(windows)]
fn set_orig_button_slate_clicked(addr: usize) {
    ORIG_BUTTON_SLATE_CLICKED.store(addr, Ordering::Release);
}

#[cfg(windows)]
fn set_orig_user_widget_mouse_wheel(addr: usize) {
    ORIG_USER_WIDGET_MOUSE_WHEEL.store(addr, Ordering::Release);
}

/// Game-thread detour around `UDH_SpellListWidget::PopulateSpells(TArray<TSubclassOf<UDH_TotemSpell>>)`.
///
/// Caches all available spells for `spell_list` and feeds only the active 5-spell page slice
/// into vanilla `PopulateSpells`, preserving `FMemory::Free` ownership semantics on `spells_tarray`.
#[cfg(windows)]
extern "system" fn detour_populate_spells(spell_list: usize, spells_tarray: *mut UeTArrayUsize) {
    let orig_addr: usize = ORIG_POPULATE_SPELLS.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    // SAFETY: `orig_addr` is our verified `RX` trampoline for `UDH_SpellListWidget::PopulateSpells`.
    let orig_fn: extern "system" fn(usize, *mut UeTArrayUsize) =
        unsafe { std::mem::transmute(orig_addr) };

    let is_internal: bool = IN_INTERNAL_POPULATE.with(Cell::get);
    if is_internal {
        orig_fn(spell_list, spells_tarray);
        return;
    }

    let sync_after: Option<(PagerBarWidgets, usize, usize)> =
        std::panic::catch_unwind(|| intercept_populate_spells(spell_list, spells_tarray))
            .unwrap_or(None);

    orig_fn(spell_list, spells_tarray);

    if let Some((bar, current_page, total_pages)) = sync_after {
        let module_base: usize = GRIMOIRE_MODULE_BASE.load(Ordering::Acquire);
        if is_plausible_aligned_ptr(module_base) {
            let _ = std::panic::catch_unwind(|| {
                sync_pager_bar_ui(module_base, bar, current_page, total_pages);
            });
        }
    }
}

/// Extracts and caches all available spells from `spells_tarray`, replacing its UE4 buffer
/// with the current 5-spell page slice whenever `all_spells.len() > GRIMOIRE_SPELLS_PER_PAGE`.
#[cfg(windows)]
fn intercept_populate_spells(
    spell_list: usize,
    spells_tarray: *mut UeTArrayUsize,
) -> Option<(PagerBarWidgets, usize, usize)> {
    let module_base: usize = GRIMOIRE_MODULE_BASE.load(Ordering::Acquire);
    if !is_plausible_aligned_ptr(module_base)
        || !is_plausible_aligned_ptr(spell_list)
        || !is_plausible_aligned_ptr(spells_tarray as usize)
    {
        return None;
    }

    // SAFETY: `spells_tarray` is a valid pointer to the caller's by-value `TArray<UClass*>` struct.
    let raw_tarray: UeTArrayUsize = unsafe { *spells_tarray };
    let Ok(raw_count): Result<usize, std::num::TryFromIntError> = usize::try_from(raw_tarray.num)
    else {
        return None;
    };
    if raw_count == 0
        || raw_count > MAX_GRIMOIRE_SPELLS
        || !is_plausible_aligned_ptr(raw_tarray.data)
    {
        return None;
    }

    // SAFETY: `raw_tarray.data` points to `raw_count` pointer-aligned `UClass*` elements.
    let raw_slice: &[usize] =
        unsafe { std::slice::from_raw_parts(raw_tarray.data as *const usize, raw_count) };
    let all_spells: Vec<usize> = raw_slice
        .iter()
        .copied()
        .filter(|cls: &usize| is_spell_class_available(*cls))
        .collect();
    let total_available: usize = all_spells.len();

    let (page_slice, current_page, pages, linked_bar): (
        Vec<usize>,
        usize,
        usize,
        Option<PagerBarWidgets>,
    ) = {
        let Ok(mut guard) = pager_registry().lock() else {
            return None;
        };
        guard.record_spell_list(spell_list, all_spells)
    };

    if total_available > GRIMOIRE_SPELLS_PER_PAGE {
        if let Some(replacement) = alloc_ue_spell_tarray(module_base, &page_slice) {
            // Free the original `TArray` buffer before overwriting `*spells_tarray`, because
            // vanilla `PopulateSpells` will free `replacement.data` at its tail.
            free_ue_ptr(module_base, raw_tarray.data);
            // SAFETY: `spells_tarray` is a valid caller-owned `TArray` passed by pointer in `rdx`.
            unsafe {
                *spells_tarray = replacement;
            }
            log_line(&format!(
                "grimoire pagination active: total_spells={total_available} pages={pages} showing={}",
                page_slice.len()
            ));
        }
    }

    linked_bar.map(|bar: PagerBarWidgets| (bar, current_page, pages))
}

/// Game-thread detour around `UDH_SpellListWidget::NativeDestruct()`.
#[cfg(windows)]
extern "system" fn detour_spell_list_destruct(spell_list: usize) {
    let _ = std::panic::catch_unwind(|| {
        if let Ok(mut guard) = pager_registry().lock() {
            guard.unregister_spell_list(spell_list);
            ACTIVE_PAGER_COUNT.store(guard.active_page_count(), Ordering::Release);
        }
    });

    let orig_addr: usize = ORIG_SPELL_LIST_DESTRUCT.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline for `UDH_SpellListWidget::NativeDestruct`.
        let orig_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(spell_list);
    }
}

/// Game-thread detour around `UDH_GrimoireSpellsPage::NativeOnInitialized()`.
///
/// Runs vanilla initialization first, then constructs and attaches the bottom-center
/// `[ < ]  1 / N  [ > ]` pagination bar and links it to `this->SpellList (+0x310)`.
#[cfg(windows)]
extern "system" fn detour_spells_page_on_initialized(spells_page: usize) {
    let orig_addr: usize = ORIG_SPELLS_PAGE_ON_INITIALIZED.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    // SAFETY: `orig_addr` is our verified `RX` trampoline for `UDH_GrimoireSpellsPage::NativeOnInitialized`.
    let orig_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(orig_addr) };
    orig_fn(spells_page);

    let _ = std::panic::catch_unwind(|| {
        attach_pager_bar_after_init(spells_page);
    });
}

/// Builds, registers, and synchronizes the pagination bar for a newly initialized `spells_page`.
#[cfg(windows)]
fn attach_pager_bar_after_init(spells_page: usize) {
    let module_base: usize = GRIMOIRE_MODULE_BASE.load(Ordering::Acquire);
    if !is_plausible_aligned_ptr(module_base) || !is_plausible_aligned_ptr(spells_page) {
        return;
    }

    // SAFETY: `spells_page` is a live `UDH_GrimoireSpellsPage*`; `+0x310` is `SpellList`.
    let spell_list: usize =
        unsafe { *((spells_page + OFFSET_GRIMOIRE_SPELLS_PAGE_SPELL_LIST) as *const usize) };
    if !is_plausible_aligned_ptr(spell_list) {
        log_line("grimoire spells page missing SpellList (+0x310); skipping pager bar");
        return;
    }

    let Some(bar): Option<PagerBarWidgets> =
        create_pager_bar_for_page(module_base, spells_page, spell_list)
    else {
        log_line("failed to construct or attach grimoire pagination bar");
        return;
    };

    let (current_page, pages): (usize, usize) = {
        let Ok(mut guard) = pager_registry().lock() else {
            return;
        };
        let state: (usize, usize) = guard.register_page_bar(bar);
        ACTIVE_PAGER_COUNT.store(guard.active_page_count(), Ordering::Release);
        state
    };

    sync_pager_bar_ui(module_base, bar, current_page, pages);
}

/// Game-thread detour around `UDH_GrimoireSpellsPage::NativeDestruct()`.
#[cfg(windows)]
extern "system" fn detour_spells_page_destruct(spells_page: usize) {
    let _ = std::panic::catch_unwind(|| {
        if let Ok(mut guard) = pager_registry().lock() {
            guard.unregister_spells_page(spells_page);
            ACTIVE_PAGER_COUNT.store(guard.active_page_count(), Ordering::Release);
        }
    });

    let orig_addr: usize = ORIG_SPELLS_PAGE_DESTRUCT.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline for `UDH_GrimoireSpellsPage::NativeDestruct`.
        let orig_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(spells_page);
    }
}

/// Game-thread detour around `UButton::SlateHandleClicked()`.
#[cfg(windows)]
extern "system" fn detour_button_slate_clicked(button: usize, out_reply: usize) -> usize {
    let orig_addr: usize = ORIG_BUTTON_SLATE_CLICKED.load(Ordering::Acquire);
    if orig_addr == 0 {
        return out_reply;
    }
    // SAFETY: `orig_addr` is our verified `RX` trampoline for `UButton::SlateHandleClicked`.
    let orig_fn: extern "system" fn(usize, usize) -> usize =
        unsafe { std::mem::transmute(orig_addr) };
    let reply: usize = orig_fn(button, out_reply);

    if ACTIVE_PAGER_COUNT.load(Ordering::Acquire) == 0 {
        return reply;
    }

    let _ = std::panic::catch_unwind(|| {
        let target: Option<(usize, i32)> = pager_registry()
            .lock()
            .ok()
            .and_then(|guard: MutexGuard<'_, GrimoirePagerRegistry>| guard.lookup_button(button));
        if let Some((spells_page, delta)) = target {
            execute_page_flip(spells_page, delta);
        }
    });

    reply
}

/// Game-thread detour around `UUserWidget::NativeOnMouseWheel(const FGeometry&, const FPointerEvent&)`.
#[cfg(windows)]
extern "system" fn detour_user_widget_mouse_wheel(
    widget: usize,
    out_reply: usize,
    geometry: usize,
    pointer_event: usize,
) -> usize {
    let orig_addr: usize = ORIG_USER_WIDGET_MOUSE_WHEEL.load(Ordering::Acquire);
    if orig_addr == 0 {
        return out_reply;
    }
    // SAFETY: `orig_addr` is our verified `RX` trampoline for `UUserWidget::NativeOnMouseWheel`.
    let orig_fn: extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(orig_addr) };
    let reply: usize = orig_fn(widget, out_reply, geometry, pointer_event);

    if ACTIVE_PAGER_COUNT.load(Ordering::Acquire) == 0 {
        return reply;
    }

    let _ = std::panic::catch_unwind(|| {
        handle_wheel_for_widget(widget, out_reply, pointer_event);
    });

    reply
}

/// Handles mouse-wheel page flipping over a visible Grimoire spells page or spell list widget.
#[cfg(windows)]
fn handle_wheel_for_widget(widget: usize, out_reply: usize, pointer_event: usize) {
    let module_base: usize = GRIMOIRE_MODULE_BASE.load(Ordering::Acquire);
    if !is_plausible_aligned_ptr(module_base)
        || !is_plausible_aligned_ptr(out_reply)
        || !is_plausible_aligned_ptr(pointer_event)
    {
        return;
    }
    // Do not override events already handled by Blueprint `OnMouseWheel`.
    // SAFETY: `out_reply` is an initialized `FReply*`; byte `+0x00` is `bIsHandled`.
    let already_handled: u8 = unsafe { *(out_reply as *const u8) };
    if already_handled != 0 {
        return;
    }

    let target: Option<(usize, bool)> = pager_registry()
        .lock()
        .ok()
        .and_then(|guard: MutexGuard<'_, GrimoirePagerRegistry>| guard.lookup_wheel_target(widget));
    let Some((spells_page, has_multiple_pages)): Option<(usize, bool)> = target else {
        return;
    };
    if !has_multiple_pages || !is_widget_visible(module_base, spells_page) {
        return;
    }

    // SAFETY: `pointer_event` is a live `const FPointerEvent*`; `+0x64` is `WheelDelta` (`f32`).
    let wheel_delta: f32 =
        unsafe { *((pointer_event + OFFSET_FPOINTER_EVENT_WHEEL_DELTA) as *const f32) };
    if !wheel_delta.is_finite() || wheel_delta == 0.0 {
        return;
    }

    let page_delta: i32 = if wheel_delta > 0.0 { -1 } else { 1 };
    let _flipped: bool = execute_page_flip(spells_page, page_delta);

    // Mark `FReply::bIsHandled = 1` so Slate stops bubbling from `SpellList` up to `SpellsPage`
    // (preventing double flips on a single wheel tick).
    // SAFETY: `out_reply` points to the caller's already-initialized `FReply` struct.
    unsafe {
        *(out_reply as *mut u8) = 1;
    }
}

/// Executes a page flip outside the registry lock: repopulates `SpellList`, updates the UI bar,
/// and plays a Grimoire page-turn UI sound.
#[cfg(windows)]
fn execute_page_flip(spells_page: usize, delta: i32) -> bool {
    let module_base: usize = GRIMOIRE_MODULE_BASE.load(Ordering::Acquire);
    let orig_populate_addr: usize = ORIG_POPULATE_SPELLS.load(Ordering::Acquire);
    if !is_plausible_aligned_ptr(module_base) || orig_populate_addr == 0 {
        return false;
    }

    let plan: Option<PageFlipPlan> = pager_registry().lock().ok().and_then(
        |mut guard: MutexGuard<'_, GrimoirePagerRegistry>| guard.plan_page_flip(spells_page, delta),
    );
    let Some(plan): Option<PageFlipPlan> = plan else {
        return false;
    };

    let Some(mut page_tarray): Option<UeTArrayUsize> =
        alloc_ue_spell_tarray(module_base, &plan.page_spells)
    else {
        return false;
    };

    // SAFETY: `orig_populate_addr` is our verified `RX` trampoline for `UDH_SpellListWidget::PopulateSpells`.
    let orig_populate_fn: extern "system" fn(usize, *mut UeTArrayUsize) =
        unsafe { std::mem::transmute(orig_populate_addr) };

    IN_INTERNAL_POPULATE.with(|flag: &Cell<bool>| flag.set(true));
    orig_populate_fn(plan.spell_list, &raw mut page_tarray);
    IN_INTERNAL_POPULATE.with(|flag: &Cell<bool>| flag.set(false));

    sync_pager_bar_ui(module_base, plan.bar, plan.current_page, plan.total_pages);
    play_page_turn_sound(module_base, plan.spells_page);
    true
}
