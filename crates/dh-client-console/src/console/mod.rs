pub mod lobby_travel;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};

pub use crate::console::lobby_travel::parse_open_network_target;
#[cfg(windows)]
use crate::console::lobby_travel::{
    detour_uengine_handle_open_command, detour_uengine_handle_travel_command,
    set_orig_uengine_handle_open_command, set_orig_uengine_handle_travel_command,
    verify_lobby_travel_helper_signatures,
};
#[cfg(windows)]
use crate::consts::patch::{
    DETOUR_APLAYERCONTROLLER_BEGINPLAY, DETOUR_UENGINE_HANDLE_OPEN_COMMAND,
    DETOUR_UENGINE_HANDLE_TRAVEL_COMMAND, DETOUR_UGAMEENGINE_INIT,
    PATCH_APLAYERCONTROLLER_ENABLECHEATS, TRAMPOLINE_ALLOC_SIZE,
};
#[cfg(windows)]
use crate::consts::ue4::{
    FNAME_FIND, MAX_CONSOLE_KEYS_SANITY, OFFSET_INPUTSETTINGS_CONSOLE_KEYS,
    OFFSET_PLAYERCONTROLLER_CHEAT_MANAGER, OFFSET_UCLASS_CDO, OFFSET_UENGINE_CONSOLE_CLASS,
    OFFSET_UENGINE_GAME_VIEWPORT, OFFSET_VIEWPORT_CONSOLE, REQUIRED_CONSOLE_KEY_NAMES,
    RVA_FNAME_CTOR_WIDE, RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL, RVA_STATIC_CONSTRUCT_PARAMS_CTOR,
    RVA_TARRAY_FKEY_RESIZE_GROW, RVA_UCONSOLE_STATIC_CLASS, RVA_UINPUTSETTINGS_STATIC_CLASS,
    SIG_FNAME_CTOR_WIDE, SIG_STATIC_CONSTRUCT_OBJECT_INTERNAL, SIG_STATIC_CONSTRUCT_PARAMS_CTOR,
    SIG_TARRAY_FKEY_RESIZE_GROW, SIG_UCONSOLE_STATIC_CLASS, SIG_UINPUTSETTINGS_STATIC_CLASS,
    VTABLE_OFFSET_PC_ADD_CHEATS, VTABLE_OFFSET_PC_IS_LOCAL_CONTROLLER,
    VTABLE_OFFSET_UCLASS_GET_CDO,
};
use crate::consts::ue4::{USER_ADDR_MAX, USER_ADDR_MIN};
#[cfg(windows)]
use crate::consts::win32::MODULE_PATH_BUFFER_LEN;
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::{
    apply_byte_patch, install_console_detours, is_target_process_path, parse_pe_size_of_image,
    verify_image_signature,
};
#[cfg(windows)]
use crate::structs::patch::DetourBinding;
use crate::structs::patch::PatchReport;
#[cfg(windows)]
use crate::structs::ue4::{FStaticConstructObjectParameters, UeFKey, UeTArray};

/// Loaded base virtual address of `DreadHunger-Win64-Shipping.exe`.
static MODULE_BASE: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `UGameEngine::Init`.
static ORIG_UGAMEENGINE_INIT: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `APlayerController::BeginPlay`.
static ORIG_APLAYERCONTROLLER_BEGINPLAY: AtomicUsize = AtomicUsize::new(0);
/// Cached one-time hook installation report.
static INSTALL_REPORT: OnceLock<PatchReport> = OnceLock::new();

/// Returns the loaded base virtual address of `DreadHunger-Win64-Shipping.exe`, or `0` if unset.
#[cfg(windows)]
pub(crate) fn loaded_module_base() -> usize {
    MODULE_BASE.load(Ordering::Acquire)
}

/// Returns true when `addr` falls within canonical Windows x64 user-mode virtual address space.
#[must_use]
pub const fn is_plausible_user_addr(addr: usize) -> bool {
    addr >= USER_ADDR_MIN && addr <= USER_ADDR_MAX
}

/// Returns the cached hook installation report from the first attach attempt, if any.
#[must_use]
pub fn last_install_report() -> Option<PatchReport> {
    INSTALL_REPORT.get().copied()
}

/// Registers the original-call trampoline address for `UGameEngine::Init`.
#[cfg(windows)]
fn set_orig_ugameengine_init(addr: usize) {
    ORIG_UGAMEENGINE_INIT.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `APlayerController::BeginPlay`.
#[cfg(windows)]
fn set_orig_aplayercontroller_beginplay(addr: usize) {
    ORIG_APLAYERCONTROLLER_BEGINPLAY.store(addr, Ordering::Release);
}

/// Verifies the host process and installs the `UGameEngine::Init` console unlock detour once.
pub fn install_client_console_if_target() -> PatchReport {
    *INSTALL_REPORT.get_or_init(install_once)
}

/// Performs one-time target binary validation and detour installation on Windows.
#[cfg(windows)]
fn install_once() -> PatchReport {
    let mut report: PatchReport = PatchReport::default();

    let Some(exe_path): Option<String> = current_process_exe_path() else {
        log_line("failed to query current process executable path");
        return report;
    };
    if !is_target_process_path(&exe_path) {
        return report;
    }
    report.target_matched = true;

    // SAFETY: `GetModuleHandleW(None)` returns the base handle of the host `.exe` image.
    let Ok(main_module): Result<HMODULE, windows::core::Error> =
        (unsafe { GetModuleHandleW(None) })
    else {
        log_line("GetModuleHandleW(None) failed");
        report.skipped += 1;
        return report;
    };
    let module_base: usize = main_module.0 as usize;
    if !is_plausible_user_addr(module_base) {
        log_line("main module base address is outside plausible user-mode range");
        report.skipped += 1;
        return report;
    }

    // SAFETY: The first `TRAMPOLINE_ALLOC_SIZE` (`0x1000`) bytes of a loaded PE module are always mapped readable PE headers.
    let headers: &[u8] =
        unsafe { std::slice::from_raw_parts(module_base as *const u8, TRAMPOLINE_ALLOC_SIZE) };
    let Some(image_size): Option<usize> = parse_pe_size_of_image(headers) else {
        log_line("failed to parse PE SizeOfImage from host executable");
        report.skipped += 1;
        return report;
    };

    if !verify_all_helper_signatures(module_base, image_size) {
        log_line("helper signature verification failed; skipping console detour");
        report.skipped += 1;
        return report;
    }

    MODULE_BASE.store(module_base, Ordering::Release);
    let mut bindings: Vec<DetourBinding> = vec![
        DetourBinding {
            spec: &DETOUR_UGAMEENGINE_INIT,
            handler_addr: detour_ugameengine_init as *const () as usize,
            register_orig: set_orig_ugameengine_init,
        },
        DetourBinding {
            spec: &DETOUR_APLAYERCONTROLLER_BEGINPLAY,
            handler_addr: detour_aplayercontroller_beginplay as *const () as usize,
            register_orig: set_orig_aplayercontroller_beginplay,
        },
    ];
    if verify_lobby_travel_helper_signatures(module_base, image_size) {
        bindings.push(DetourBinding {
            spec: &DETOUR_UENGINE_HANDLE_OPEN_COMMAND,
            handler_addr: detour_uengine_handle_open_command as *const () as usize,
            register_orig: set_orig_uengine_handle_open_command,
        });
        bindings.push(DetourBinding {
            spec: &DETOUR_UENGINE_HANDLE_TRAVEL_COMMAND,
            handler_addr: detour_uengine_handle_travel_command as *const () as usize,
            register_orig: set_orig_uengine_handle_travel_command,
        });
    } else {
        log_line(
            "lobby travel helper signature verification failed; skipping open/travel EOS routing",
        );
        report.skipped += 2;
    }
    install_console_detours(module_base, image_size, &bindings, &mut report);
    apply_byte_patch(
        module_base,
        image_size,
        &PATCH_APLAYERCONTROLLER_ENABLECHEATS,
        &mut report,
    );
    log_line(&format!(
        "install complete: applied={}, already_applied={}, skipped={}",
        report.applied, report.already_applied, report.skipped
    ));
    report
}

/// No-op installation stub for non-Windows hosts.
#[cfg(not(windows))]
fn install_once() -> PatchReport {
    PatchReport::default()
}

/// Queries the full UTF-16 executable path of the current process.
#[cfg(windows)]
fn current_process_exe_path() -> Option<String> {
    let mut buf: Vec<u16> = vec![0u16; MODULE_PATH_BUFFER_LEN];
    // SAFETY: `buf` is a writable UTF-16 buffer of `MODULE_PATH_BUFFER_LEN` elements.
    let written: u32 = unsafe { GetModuleFileNameW(None, &mut buf) };
    let len: usize = usize::try_from(written).ok()?;
    if len == 0 || len >= buf.len() {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// Validates leading machine-code bytes of every UE4 helper called from the game-thread detour.
#[cfg(windows)]
fn verify_all_helper_signatures(module_base: usize, image_size: usize) -> bool {
    let checks: [(&str, usize, &[u8]); 6] = [
        (
            "UConsole::GetPrivateStaticClass",
            RVA_UCONSOLE_STATIC_CLASS,
            SIG_UCONSOLE_STATIC_CLASS,
        ),
        (
            "UInputSettings::GetPrivateStaticClass",
            RVA_UINPUTSETTINGS_STATIC_CLASS,
            SIG_UINPUTSETTINGS_STATIC_CLASS,
        ),
        (
            "FStaticConstructObjectParameters::ctor",
            RVA_STATIC_CONSTRUCT_PARAMS_CTOR,
            SIG_STATIC_CONSTRUCT_PARAMS_CTOR,
        ),
        (
            "StaticConstructObject_Internal",
            RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL,
            SIG_STATIC_CONSTRUCT_OBJECT_INTERNAL,
        ),
        (
            "FName::FName(wchar_t*, EFindName)",
            RVA_FNAME_CTOR_WIDE,
            SIG_FNAME_CTOR_WIDE,
        ),
        (
            "TArray<FKey>::ResizeGrow",
            RVA_TARRAY_FKEY_RESIZE_GROW,
            SIG_TARRAY_FKEY_RESIZE_GROW,
        ),
    ];

    for (name, rva, sig) in checks {
        if !verify_image_signature(module_base, image_size, rva, sig) {
            log_line(&format!("signature mismatch for {name} at RVA 0x{rva:x}"));
            return false;
        }
    }
    true
}

/// Game-thread detour around `UGameEngine::Init(IEngineLoop*)` that instantiates `UConsole`
/// into `UGameViewportClient::ViewportConsole` (`+0x40`) and guarantees console toggle keybinds.
#[cfg(windows)]
extern "system" fn detour_ugameengine_init(engine: usize, engine_loop: usize) {
    let orig_addr: usize = ORIG_UGAMEENGINE_INIT.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `UGameEngine::Init`.
        let orig_fn: extern "system" fn(usize, usize) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(engine, engine_loop);
    }

    let _guarded: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        enable_ue4_debug_console(engine);
    });
}

/// Game-thread detour around `APlayerController::BeginPlay()` that ensures local controllers
/// instantiate `UDH_CheatManager` so game-specific lobby/solo console commands work immediately.
#[cfg(windows)]
extern "system" fn detour_aplayercontroller_beginplay(player_controller: usize) {
    let orig_addr: usize = ORIG_APLAYERCONTROLLER_BEGINPLAY.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `APlayerController::BeginPlay`.
        let orig_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(orig_addr) };
        orig_fn(player_controller);
    }

    let _guarded: Result<(), Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| {
        ensure_local_cheat_manager(player_controller);
    });
}

/// Calls `APlayerController::AddCheats(true)` on a local `APlayerController` when `CheatManager`
/// (`+0x338`) is still null, enabling `UDH_CheatManager` and `UCheatManager` console commands.
#[cfg(windows)]
fn ensure_local_cheat_manager(player_controller: usize) {
    if !is_plausible_user_addr(player_controller) {
        return;
    }

    // SAFETY: `player_controller` is the live `APlayerController*` on the UE4 game thread.
    let vtable: usize = unsafe { *(player_controller as *const usize) };
    if !is_plausible_user_addr(vtable) {
        return;
    }

    // SAFETY: Vtable slot `+0x6C8` is `APlayerController::IsLocalController() -> bool`.
    let is_local_addr: usize =
        unsafe { *((vtable + VTABLE_OFFSET_PC_IS_LOCAL_CONTROLLER) as *const usize) };
    if !is_plausible_user_addr(is_local_addr) {
        return;
    }
    // SAFETY: Invoking virtual `IsLocalController(player_controller)` on the game thread.
    let is_local_fn: extern "system" fn(usize) -> u8 =
        unsafe { std::mem::transmute(is_local_addr) };
    if is_local_fn(player_controller) == 0 {
        return;
    }

    // SAFETY: `+0x338` is `APlayerController::CheatManager`.
    let existing_cheat_mgr: usize =
        unsafe { *((player_controller + OFFSET_PLAYERCONTROLLER_CHEAT_MANAGER) as *const usize) };
    if is_plausible_user_addr(existing_cheat_mgr) {
        return;
    }

    // SAFETY: Vtable slot `+0xCC0` is `APlayerController::AddCheats(bool bForce)`.
    let add_cheats_addr: usize =
        unsafe { *((vtable + VTABLE_OFFSET_PC_ADD_CHEATS) as *const usize) };
    if !is_plausible_user_addr(add_cheats_addr) {
        return;
    }
    // SAFETY: Calling virtual `AddCheats(player_controller, true)` on the game thread.
    let add_cheats_fn: extern "system" fn(usize, u8) =
        unsafe { std::mem::transmute(add_cheats_addr) };
    add_cheats_fn(player_controller, 1);

    // SAFETY: Re-reading `APlayerController::CheatManager` (`+0x338`) after `AddCheats(true)`.
    let new_cheat_mgr: usize =
        unsafe { *((player_controller + OFFSET_PLAYERCONTROLLER_CHEAT_MANAGER) as *const usize) };
    if is_plausible_user_addr(new_cheat_mgr) {
        log_line(&format!(
            "CheatManager enabled (pc=0x{player_controller:x}, cheat_mgr=0x{new_cheat_mgr:x})"
        ));
    }
}

/// Instantiates `UConsole` on `engine->GameViewport` and ensures `Tilde` + `F10` console bindings.
#[cfg(windows)]
fn enable_ue4_debug_console(engine: usize) {
    let module_base: usize = MODULE_BASE.load(Ordering::Acquire);
    if !is_plausible_user_addr(module_base) || !is_plausible_user_addr(engine) {
        return;
    }

    // SAFETY: `engine` is the live `UGameEngine*` returned from `UGameEngine::Init`.
    let viewport: usize = unsafe { *((engine + OFFSET_UENGINE_GAME_VIEWPORT) as *const usize) };
    if !is_plausible_user_addr(viewport) {
        log_line("UGameEngine::GameViewport is null; skipping UConsole creation");
        return;
    }

    // SAFETY: `viewport` is the live `UGameViewportClient*`; `+0x40` is `ViewportConsole`.
    let existing_console: usize =
        unsafe { *((viewport + OFFSET_VIEWPORT_CONSOLE) as *const usize) };
    if is_plausible_user_addr(existing_console) {
        log_line("ViewportConsole already initialized; ensuring console keybinds");
        ensure_console_keys(module_base);
        return;
    }

    let console_class: usize = resolve_console_class(module_base, engine);
    if !is_plausible_user_addr(console_class) {
        log_line("failed to resolve UConsole UClass*");
        return;
    }

    let console_obj: usize = construct_uconsole(module_base, console_class, viewport);
    if !is_plausible_user_addr(console_obj) {
        log_line("StaticConstructObject_Internal returned null for UConsole");
        return;
    }

    // SAFETY: `ViewportConsole` (`+0x40`) is a `UPROPERTY` `UConsole*` on `UGameViewportClient`.
    unsafe {
        *((viewport + OFFSET_VIEWPORT_CONSOLE) as *mut usize) = console_obj;
    }
    log_line(&format!(
        "ViewportConsole unlocked (viewport=0x{viewport:x}, console=0x{console_obj:x})"
    ));

    ensure_console_keys(module_base);
}

/// Reads `UEngine::ConsoleClass` (`+0xF0`) or falls back to `UConsole::GetPrivateStaticClass()`.
#[cfg(windows)]
fn resolve_console_class(module_base: usize, engine: usize) -> usize {
    // SAFETY: `engine` is a validated `UGameEngine*`; `+0xF0` is `UEngine::ConsoleClass`.
    let configured_class: usize =
        unsafe { *((engine + OFFSET_UENGINE_CONSOLE_CLASS) as *const usize) };
    if is_plausible_user_addr(configured_class) {
        return configured_class;
    }
    let fn_addr: usize = module_base + RVA_UCONSOLE_STATIC_CLASS;
    // SAFETY: `fn_addr` is signature-verified `UConsole::GetPrivateStaticClass()`.
    let get_static_class: extern "system" fn() -> usize = unsafe { std::mem::transmute(fn_addr) };
    get_static_class()
}

/// Calls UE4's `FStaticConstructObjectParameters::ctor` and `StaticConstructObject_Internal`
/// on the game thread to construct a GC-tracked `UConsole` owned by `viewport`.
#[cfg(windows)]
fn construct_uconsole(module_base: usize, console_class: usize, viewport: usize) -> usize {
    let mut params: FStaticConstructObjectParameters = FStaticConstructObjectParameters::default();
    let ctor_addr: usize = module_base + RVA_STATIC_CONSTRUCT_PARAMS_CTOR;
    let construct_addr: usize = module_base + RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL;

    // SAFETY: `ctor_addr` and `construct_addr` are signature-verified UE4 object construction APIs
    // called on the UE4 game thread with matching `#[repr(C)]` 64-byte parameter struct layout.
    unsafe {
        let params_ctor: extern "system" fn(*mut FStaticConstructObjectParameters, usize) -> usize =
            std::mem::transmute(ctor_addr);
        let _self_ptr: usize = params_ctor(&raw mut params, console_class);

        params.outer = viewport;
        params.name = 0;
        params.set_flags = 0;
        params.internal_set_flags = 0;
        params.b_copy_transients_from_class_defaults = 0;
        params.b_assume_template_is_archetype = 0;
        params.template = 0;
        params.instance_graph = 0;
        params.external_package = 0;

        let static_construct: extern "system" fn(*const FStaticConstructObjectParameters) -> usize =
            std::mem::transmute(construct_addr);
        static_construct(&raw const params)
    }
}

/// Ensures `UInputSettings` CDO `ConsoleKeys` (`+0x130`) contains `Tilde` and `F10` so both
/// US/CN and Japanese JIS keyboard layouts can toggle the UE console reliably.
#[cfg(windows)]
fn ensure_console_keys(module_base: usize) {
    let class_fn_addr: usize = module_base + RVA_UINPUTSETTINGS_STATIC_CLASS;
    // SAFETY: `class_fn_addr` is signature-verified `UInputSettings::GetPrivateStaticClass()`.
    let get_input_settings_class: extern "system" fn() -> usize =
        unsafe { std::mem::transmute(class_fn_addr) };
    let input_class: usize = get_input_settings_class();
    if !is_plausible_user_addr(input_class) {
        return;
    }

    // SAFETY: `input_class + 0x118` is `UClass::ClassDefaultObject`; vtable `+0x398` is `GetDefaultObject`.
    let mut cdo: usize = unsafe { *((input_class + OFFSET_UCLASS_CDO) as *const usize) };
    if !is_plausible_user_addr(cdo) {
        // SAFETY: `input_class` is a valid `UClass*` whose vtable `+0x398` initializes its CDO.
        let vtable: usize = unsafe { *(input_class as *const usize) };
        if !is_plausible_user_addr(vtable) {
            return;
        }
        // SAFETY: `vtable + 0x398` holds `UClass::GetDefaultObject(bool bCreateIfNeeded)`.
        let get_cdo_addr: usize =
            unsafe { *((vtable + VTABLE_OFFSET_UCLASS_GET_CDO) as *const usize) };
        if !is_plausible_user_addr(get_cdo_addr) {
            return;
        }
        // SAFETY: Calling `UClass::GetDefaultObject(input_class, true)` on the game thread.
        let get_cdo: extern "system" fn(usize, u8) -> usize =
            unsafe { std::mem::transmute(get_cdo_addr) };
        cdo = get_cdo(input_class, 1);
    }
    if !is_plausible_user_addr(cdo) {
        return;
    }

    let keys_array_ptr: *mut UeTArray = (cdo + OFFSET_INPUTSETTINGS_CONSOLE_KEYS) as *mut UeTArray;
    let mut added: usize = 0;
    for key_wide in REQUIRED_CONSOLE_KEY_NAMES {
        let key_fname: u64 = find_existing_fname(module_base, key_wide);
        if key_fname == 0 {
            continue;
        }
        if append_console_key_if_missing(module_base, keys_array_ptr, key_fname) {
            added += 1;
        }
    }
    if added > 0 {
        log_line(&format!(
            "added {added} keybind(s) to UInputSettings::ConsoleKeys"
        ));
    }
}

/// Resolves an already-registered `FName` using `EFindName::FNAME_Find` (`0`) without mutating `GNamePool`.
#[cfg(windows)]
fn find_existing_fname(module_base: usize, wide_nul: &[u16]) -> u64 {
    let mut out_name: u64 = 0;
    let fn_addr: usize = module_base + RVA_FNAME_CTOR_WIDE;
    // SAFETY: `fn_addr` is signature-verified `FName::FName(const WIDECHAR*, EFindName)`.
    unsafe {
        let fname_ctor: extern "system" fn(*mut u64, *const u16, u32) -> *mut u64 =
            std::mem::transmute(fn_addr);
        let _ptr: *mut u64 = fname_ctor(&raw mut out_name, wide_nul.as_ptr(), FNAME_FIND);
    }
    out_name
}

/// Appends `key_fname` to `UInputSettings::ConsoleKeys` if not already present, growing storage
/// through UE4's own `TArray<FKey>::ResizeGrow` (`0x75ED10`) so `FMemory` ownership stays intact.
#[cfg(windows)]
fn append_console_key_if_missing(
    module_base: usize,
    keys_array_ptr: *mut UeTArray,
    key_fname: u64,
) -> bool {
    let (old_num, new_num, needs_grow): (i32, i32, bool) = {
        // SAFETY: `keys_array_ptr` points to `UInputSettings::ConsoleKeys` on the live CDO;
        // the mutable reference is scoped strictly before calling `TArray<FKey>::ResizeGrow`.
        let array: &mut UeTArray = unsafe { &mut *keys_array_ptr };
        if array.num < 0 || array.max < array.num || array.num >= MAX_CONSOLE_KEYS_SANITY {
            return false;
        }

        let current_len: usize = usize::try_from(array.num).unwrap_or(0);
        if current_len > 0 {
            if !is_plausible_user_addr(array.data)
                || (array.data & (std::mem::align_of::<UeFKey>() - 1)) != 0
            {
                return false;
            }
            // SAFETY: `array.data` holds `current_len` aligned, initialized `UeFKey` items managed by UE4.
            let existing: &[UeFKey] =
                unsafe { std::slice::from_raw_parts(array.data as *const UeFKey, current_len) };
            if existing
                .iter()
                .any(|entry: &UeFKey| entry.key_name == key_fname)
            {
                return false;
            }
        }

        let prev_num: i32 = array.num;
        let Some(next_num): Option<i32> = prev_num.checked_add(1) else {
            return false;
        };
        array.num = next_num;
        (prev_num, next_num, next_num > array.max)
    };

    if needs_grow {
        let grow_addr: usize = module_base + RVA_TARRAY_FKEY_RESIZE_GROW;
        // SAFETY: No Rust `&mut UeTArray` reference is live across this call; `grow_addr` is
        // signature-verified `TArray<FKey>::ResizeGrow(OldNum)` reallocating via `FMemory::Realloc`.
        let resize_grow: extern "system" fn(*mut UeTArray, i32) =
            unsafe { std::mem::transmute(grow_addr) };
        resize_grow(keys_array_ptr, old_num);
    }

    // SAFETY: `resize_grow` (if called) has returned; re-borrowing `keys_array_ptr` exclusively
    // reads the updated `data`/`max` fields without aliasing across FFI.
    let array_after: &mut UeTArray = unsafe { &mut *keys_array_ptr };
    if !is_plausible_user_addr(array_after.data)
        || (array_after.data & (std::mem::align_of::<UeFKey>() - 1)) != 0
        || array_after.max < new_num
    {
        array_after.num = old_num;
        return false;
    }

    let slot_index: usize = usize::try_from(old_num).unwrap_or(0);
    let new_key: UeFKey = UeFKey {
        key_name: key_fname,
        key_details_ptr: 0,
        key_details_ref: 0,
    };
    // SAFETY: `slot_index < array_after.max` and `array_after.data` points to aligned `FMemory`-allocated `UeFKey` storage.
    unsafe {
        std::ptr::write((array_after.data as *mut UeFKey).add(slot_index), new_key);
    }
    true
}
