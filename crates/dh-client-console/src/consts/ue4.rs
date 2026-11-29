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

/// Client RVA of `UDH_GameplayStatics::IsLobbyMap(const UObject* WorldContextObject) -> bool`.
pub const RVA_IS_LOBBY_MAP: usize = 0x00F0_AF50;
/// Client RVA of `UDH_OnlineSession::GetInstance(const UObject* WorldContextObject) -> UDH_OnlineSession*`.
pub const RVA_ONLINE_SESSION_GET_INSTANCE: usize = 0x00E7_6F80;
/// Client RVA of `UDH_OnlineSession::HasSession() -> bool`.
pub const RVA_ONLINE_SESSION_HAS_SESSION: usize = 0x00E7_9D50;
/// Client RVA of `UDH_OnlineSession::IsSessionOwner() -> bool`.
pub const RVA_ONLINE_SESSION_IS_SESSION_OWNER: usize = 0x00E7_B3D0;
/// Client RVA of `UDH_OnlineSession::OnConductorStartGameComplete(const FString& Host, int32 Port)`
/// (Dread Hunger's `SetURI` lobby-travel entry point called by `UDH_ConnectToIPWidget::StartGame` at `0x102F2DB`).
pub const RVA_ONLINE_SESSION_SET_URI: usize = 0x00E7_E2F0;
/// Client RVA of `UDH_GameInstance::GetInstance(const UObject* WorldContextObject) -> UDH_GameInstance*`.
pub const RVA_GAME_INSTANCE_GET_INSTANCE: usize = 0x00E0_8E20;
/// Client RVA of `UDH_GameInstance::ResetURI()`.
pub const RVA_GAME_INSTANCE_RESET_URI: usize = 0x00E1_CBD0;
/// Client RVA of `FOutputDevice::Log(const TCHAR* S)`.
pub const RVA_FOUTPUTDEVICE_LOG: usize = 0x0118_9A10;

/// Expected leading bytes of `UDH_GameplayStatics::IsLobbyMap` (`0x00F0_AF50`).
pub const SIG_IS_LOBBY_MAP: &[u8] = &[
    0x40, 0x53, // push rbx
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x48, 0x8B, 0xD9, // mov rbx, rcx
    0x48, 0x85, 0xC9, // test rcx, rcx
];
/// Expected leading bytes of `UDH_OnlineSession::GetInstance` (`0x00E7_6F80`).
pub const SIG_ONLINE_SESSION_GET_INSTANCE: &[u8] = &[
    0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
    0xE8, 0xA7, 0x9B, 0xFC, 0xFF, // call UDH_Online::GetInstance (0xE40B30)
    0x48, 0x85, 0xC0, // test rax, rax
];
/// Expected leading bytes of `UDH_OnlineSession::HasSession` (`0x00E7_9D50`).
pub const SIG_ONLINE_SESSION_HAS_SESSION: &[u8] = &[
    0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
    0xE8, 0xA7, 0xF2, 0xFF, 0xFF, // call UDH_OnlineSession::GetSession (0xE79000)
    0x48, 0x85, 0xC0, // test rax, rax
];
/// Expected leading bytes of `UDH_OnlineSession::IsSessionOwner` (`0x00E7_B3D0`).
pub const SIG_ONLINE_SESSION_IS_SESSION_OWNER: &[u8] = &[
    0x48, 0x8B, 0xC4, // mov rax, rsp
    0x55, // push rbp
    0x56, // push rsi
    0x57, // push rdi
    0x48, 0x81, 0xEC, 0xA0, 0x00, 0x00, 0x00, // sub rsp, 0A0h
];
/// Expected leading bytes of `UDH_OnlineSession::OnConductorStartGameComplete` (`0x00E7_E2F0`).
pub const SIG_ONLINE_SESSION_SET_URI: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x48, 0x89, 0x74, 0x24, 0x10, // mov qword ptr [rsp+10h], rsi
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x30, // sub rsp, 30h
];
/// Expected leading bytes of `UDH_GameInstance::GetInstance` (`0x00E0_8E20`).
pub const SIG_GAME_INSTANCE_GET_INSTANCE: &[u8] = &[
    0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
    0x48, 0x85, 0xC9, // test rcx, rcx
    0x74, 0x58, // je +58h
    0x48, 0x8B, 0x01, // mov rax, qword ptr [rcx]
];
/// Expected leading bytes of `UDH_GameInstance::ResetURI` (`0x00E1_CBD0`).
pub const SIG_GAME_INSTANCE_RESET_URI: &[u8] = &[
    0x48, 0x81, 0xC1, 0x70, 0x05, 0x00, 0x00, // add rcx, 570h
    0x83, 0x79, 0x0C, 0x00, // cmp dword ptr [rcx+0Ch], 0
];
/// Expected leading bytes of `FOutputDevice::Log` (`0x0118_9A10`).
pub const SIG_FOUTPUTDEVICE_LOG: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x48, 0x8B, 0xDA, // mov rbx, rdx
];

/// `UDH_OnlineSession::bIsDestroying` byte offset (`+0x3A`, verified at `0xE72AA5` & `0xE95792`).
pub const OFFSET_ONLINE_SESSION_IS_DESTROYING: usize = 0x003A;
/// `UDH_OnlineSession::bIsTravelingToSession` byte offset (`+0x3B`, verified at `0xE943EE` & `0xE88792`).
pub const OFFSET_ONLINE_SESSION_IS_TRAVELING_TO_SESSION: usize = 0x003B;

/// Maximum UTF-16 code units read from `UEngine::HandleOpenCommand`'s `Cmd` parameter.
pub const MAX_OPEN_CMD_WIDE_LEN: usize = 1024;
/// Maximum RFC 1035 DNS hostname length in ASCII bytes.
pub const MAX_DNS_HOSTNAME_LEN: usize = 253;
/// Maximum RFC 1035 single DNS label length in ASCII bytes.
pub const MAX_DNS_LABEL_LEN: usize = 63;
/// Lowercase ASCII `localhost` alias normalized to `127.0.0.1` for `ConnectToURI` `.` compatibility.
pub const LOCALHOST_NAME: &str = "localhost";
/// Loopback IPv4 literal substituted when a host runs `open localhost:<port>` in Lobby.
pub const LOCALHOST_IPV4: &str = "127.0.0.1";
/// Optional Unreal Engine URL scheme prefix stripped prior to `host:port` parsing.
pub const UNREAL_URL_SCHEME_PREFIX: &str = "unreal://";
