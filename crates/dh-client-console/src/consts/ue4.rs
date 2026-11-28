/// Lowest plausible Windows x64 user-mode virtual address (`64 KiB`).
pub const USER_ADDR_MIN: usize = 0x0001_0000;
/// Highest canonical Windows x64 user-mode virtual address (`0x0000_7FFF_FFFF_FFFF`).
pub const USER_ADDR_MAX: usize = 0x0000_7FFF_FFFF_FFFF;

/// Client RVA of `UConsole::GetPrivateStaticClass() -> UClass*`.
pub const RVA_UCONSOLE_STATIC_CLASS: usize = 0x02DC_4A40;
/// Client RVA of `UInputSettings::GetPrivateStaticClass() -> UClass*`.
pub const RVA_UINPUTSETTINGS_STATIC_CLASS: usize = 0x02DF_D270;
/// Client RVA of `FStaticConstructObjectParameters::FStaticConstructObjectParameters(const UClass*)`.
pub const RVA_STATIC_CONSTRUCT_PARAMS_CTOR: usize = 0x013D_D200;
/// Client RVA of `StaticConstructObject_Internal(const FStaticConstructObjectParameters&) -> UObject*`.
pub const RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL: usize = 0x013F_26F0;
/// Client RVA of `FName::FName(const WIDECHAR* Name, EFindName FindType)`.
pub const RVA_FNAME_CTOR_WIDE: usize = 0x011D_0850;
/// Client RVA of `TArray<FKey>::ResizeGrow(int32 OldNum)` (`sizeof(FKey) == 0x18`).
pub const RVA_TARRAY_FKEY_RESIZE_GROW: usize = 0x0075_ED10;

/// Expected leading bytes of `UConsole::GetPrivateStaticClass` (`0x02DC_4A40`).
pub const SIG_UCONSOLE_STATIC_CLASS: &[u8] = &[
    0x4C, 0x8B, 0xDC, // mov r11, rsp
    0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
];
/// Expected leading bytes of `UInputSettings::GetPrivateStaticClass` (`0x02DF_D270`).
pub const SIG_UINPUTSETTINGS_STATIC_CLASS: &[u8] = &[
    0x4C, 0x8B, 0xDC, // mov r11, rsp
    0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
];
/// Expected leading bytes of `FStaticConstructObjectParameters::ctor` (`0x013D_D200`).
pub const SIG_STATIC_CONSTRUCT_PARAMS_CTOR: &[u8] = &[
    0x40, 0x53, // push rbx
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x48, 0x8B, 0xD9, // mov rbx, rcx
    0x48, 0x89, 0x11, // mov qword ptr [rcx], rdx
];
/// Expected leading bytes of `StaticConstructObject_Internal` (`0x013F_26F0`).
pub const SIG_STATIC_CONSTRUCT_OBJECT_INTERNAL: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
    0x48, 0x89, 0x74, 0x24, 0x18, // mov qword ptr [rsp+18h], rsi
];
/// Expected leading bytes of `FName::FName(const WIDECHAR*, EFindName)` (`0x011D_0850`).
pub const SIG_FNAME_CTOR_WIDE: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x30, // sub rsp, 30h
];
/// Expected leading bytes of `TArray<FKey>::ResizeGrow` (`0x0075_ED10`).
pub const SIG_TARRAY_FKEY_RESIZE_GROW: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
];

/// `UEngine::ConsoleClass` field offset (`TSubclassOf<UConsole>`).
pub const OFFSET_UENGINE_CONSOLE_CLASS: usize = 0x00F0;
/// `UEngine::GameViewport` field offset (`UGameViewportClient*`, verified at `0x28E1D68` & `0x2B6221A`).
pub const OFFSET_UENGINE_GAME_VIEWPORT: usize = 0x0780;
/// `UGameViewportClient::ViewportConsole` field offset (`UConsole*`, verified at `0x2B62226` & `0x290020B`).
pub const OFFSET_VIEWPORT_CONSOLE: usize = 0x0040;
/// `UClass::ClassDefaultObject` field offset (`UObject*`, verified at `0x2D3DC33`).
pub const OFFSET_UCLASS_CDO: usize = 0x0118;
/// `UClass::GetDefaultObject` vtable byte offset (`0x398`, verified at `0x2D3DC43`).
pub const VTABLE_OFFSET_UCLASS_GET_CDO: usize = 0x0398;
/// `UInputSettings::ConsoleKeys` field offset (`TArray<FKey>`, verified at `0x2D3DC59`).
pub const OFFSET_INPUTSETTINGS_CONSOLE_KEYS: usize = 0x0130;
/// `APlayerController::CheatManager` field offset (`UCheatManager*`, verified at `0xEA0B02` & `0x2B5B5AE`).
pub const OFFSET_PLAYERCONTROLLER_CHEAT_MANAGER: usize = 0x0338;
/// `APlayerController::IsLocalController` vtable byte offset (`0x6C8`, slot `[217]`, verified at `0xEA2D47`).
pub const VTABLE_OFFSET_PC_IS_LOCAL_CONTROLLER: usize = 0x06C8;
/// `APlayerController::AddCheats(bool bForce)` vtable byte offset (`0xCC0`, slot `[408]`, verified at `0x2B66615`).
pub const VTABLE_OFFSET_PC_ADD_CHEATS: usize = 0x0CC0;

/// `EFindName::FNAME_Find` (`0`): look up existing `FName` without mutating `GNamePool`.
pub const FNAME_FIND: u32 = 0;
/// Maximum plausible `ConsoleKeys` array length sanity guard.
pub const MAX_CONSOLE_KEYS_SANITY: i32 = 32;

/// Null-terminated UTF-16LE `FKey` name for US/standard console toggle key (`Tilde`).
pub const CONSOLE_KEY_TILDE_WIDE: &[u16] = &[
    b'T' as u16,
    b'i' as u16,
    b'l' as u16,
    b'd' as u16,
    b'e' as u16,
    0,
];

/// Null-terminated UTF-16LE `FKey` name for JIS/IME-safe fallback console toggle key (`F10`).
pub const CONSOLE_KEY_F10_WIDE: &[u16] = &[b'F' as u16, b'1' as u16, b'0' as u16, 0];

/// Ordered console toggle key names guaranteed to exist in `UInputSettings::ConsoleKeys`.
pub const REQUIRED_CONSOLE_KEY_NAMES: &[&[u16]] = &[CONSOLE_KEY_TILDE_WIDE, CONSOLE_KEY_F10_WIDE];
