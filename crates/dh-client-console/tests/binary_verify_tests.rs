use std::fs;
use std::path::PathBuf;

use client_console::consts::patch::{
    EXPECTED_APLAYERCONTROLLER_ENABLECHEATS, PROLOGUE_APLAYERCONTROLLER_BEGINPLAY,
    PROLOGUE_UENGINE_HANDLE_OPEN_COMMAND, PROLOGUE_UENGINE_HANDLE_TRAVEL_COMMAND,
    PROLOGUE_UGAMEENGINE_INIT, RVA_APLAYERCONTROLLER_BEGINPLAY, RVA_APLAYERCONTROLLER_ENABLECHEATS,
    RVA_UENGINE_HANDLE_OPEN_COMMAND, RVA_UENGINE_HANDLE_TRAVEL_COMMAND, RVA_UGAMEENGINE_INIT,
};
use client_console::consts::ue4::{
    OFFSET_ONLINE_SESSION_IS_DESTROYING, OFFSET_ONLINE_SESSION_IS_TRAVELING_TO_SESSION,
    RVA_FNAME_CTOR_WIDE, RVA_FOUTPUTDEVICE_LOG, RVA_GAME_INSTANCE_GET_INSTANCE,
    RVA_GAME_INSTANCE_RESET_URI, RVA_IS_LOBBY_MAP, RVA_ONLINE_SESSION_GET_INSTANCE,
    RVA_ONLINE_SESSION_HAS_SESSION, RVA_ONLINE_SESSION_IS_SESSION_OWNER,
    RVA_ONLINE_SESSION_SET_URI, RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL,
    RVA_STATIC_CONSTRUCT_PARAMS_CTOR, RVA_TARRAY_FKEY_RESIZE_GROW, RVA_UCONSOLE_STATIC_CLASS,
    RVA_UINPUTSETTINGS_STATIC_CLASS, SIG_FNAME_CTOR_WIDE, SIG_FOUTPUTDEVICE_LOG,
    SIG_GAME_INSTANCE_GET_INSTANCE, SIG_GAME_INSTANCE_RESET_URI, SIG_IS_LOBBY_MAP,
    SIG_ONLINE_SESSION_GET_INSTANCE, SIG_ONLINE_SESSION_HAS_SESSION,
    SIG_ONLINE_SESSION_IS_SESSION_OWNER, SIG_ONLINE_SESSION_SET_URI,
    SIG_STATIC_CONSTRUCT_OBJECT_INTERNAL, SIG_STATIC_CONSTRUCT_PARAMS_CTOR,
    SIG_TARRAY_FKEY_RESIZE_GROW, SIG_UCONSOLE_STATIC_CLASS, SIG_UINPUTSETTINGS_STATIC_CLASS,
};
use client_console::parse_pe_size_of_image;

fn rva_to_file_offset(pe: &[u8], rva: usize) -> Option<usize> {
    let pe_off: usize =
        usize::try_from(u32::from_le_bytes(pe[0x3C..0x40].try_into().ok()?)).ok()?;
    let num_sections: usize = usize::from(u16::from_le_bytes(
        pe[pe_off + 6..pe_off + 8].try_into().ok()?,
    ));
    let opt_size: usize = usize::from(u16::from_le_bytes(
        pe[pe_off + 20..pe_off + 22].try_into().ok()?,
    ));
    let sec_table: usize = pe_off + 24 + opt_size;
    for idx in 0..num_sections {
        let off: usize = sec_table + idx * 40;
        let virt_size: usize =
            usize::try_from(u32::from_le_bytes(pe[off + 8..off + 12].try_into().ok()?)).ok()?;
        let virt_addr: usize =
            usize::try_from(u32::from_le_bytes(pe[off + 12..off + 16].try_into().ok()?)).ok()?;
        let raw_size: usize =
            usize::try_from(u32::from_le_bytes(pe[off + 16..off + 20].try_into().ok()?)).ok()?;
        let raw_ptr: usize =
            usize::try_from(u32::from_le_bytes(pe[off + 20..off + 24].try_into().ok()?)).ok()?;
        let span: usize = virt_size.max(raw_size);
        if rva >= virt_addr && rva < virt_addr + span {
            return Some(raw_ptr + (rva - virt_addr));
        }
    }
    None
}

#[test]
fn vanilla_client_binary_matches_all_console_rvas_and_signatures() {
    let manifest_dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let client_exe: PathBuf = manifest_dir
        .join("..")
        .join("..")
        .join("..")
        .join("references")
        .join("WindowsClient")
        .join("DreadHunger-Win64-Shipping.exe");
    if !client_exe.is_file() {
        return;
    }

    let bytes: Vec<u8> = fs::read(&client_exe).expect("read vanilla client exe");
    let image_size: usize = parse_pe_size_of_image(&bytes).expect("parse client PE SizeOfImage");
    assert!(image_size > 0x0400_0000);

    let checks: [(&str, usize, &[u8]); 19] = [
        (
            "UGameEngine::Init",
            RVA_UGAMEENGINE_INIT,
            PROLOGUE_UGAMEENGINE_INIT,
        ),
        (
            "APlayerController::BeginPlay",
            RVA_APLAYERCONTROLLER_BEGINPLAY,
            PROLOGUE_APLAYERCONTROLLER_BEGINPLAY,
        ),
        (
            "APlayerController::EnableCheats",
            RVA_APLAYERCONTROLLER_ENABLECHEATS,
            EXPECTED_APLAYERCONTROLLER_ENABLECHEATS,
        ),
        (
            "UEngine::HandleOpenCommand",
            RVA_UENGINE_HANDLE_OPEN_COMMAND,
            PROLOGUE_UENGINE_HANDLE_OPEN_COMMAND,
        ),
        (
            "UEngine::HandleTravelCommand",
            RVA_UENGINE_HANDLE_TRAVEL_COMMAND,
            PROLOGUE_UENGINE_HANDLE_TRAVEL_COMMAND,
        ),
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
        (
            "UDH_GameplayStatics::IsLobbyMap",
            RVA_IS_LOBBY_MAP,
            SIG_IS_LOBBY_MAP,
        ),
        (
            "UDH_OnlineSession::GetInstance",
            RVA_ONLINE_SESSION_GET_INSTANCE,
            SIG_ONLINE_SESSION_GET_INSTANCE,
        ),
        (
            "UDH_OnlineSession::HasSession",
            RVA_ONLINE_SESSION_HAS_SESSION,
            SIG_ONLINE_SESSION_HAS_SESSION,
        ),
        (
            "UDH_OnlineSession::IsSessionOwner",
            RVA_ONLINE_SESSION_IS_SESSION_OWNER,
            SIG_ONLINE_SESSION_IS_SESSION_OWNER,
        ),
        (
            "UDH_OnlineSession::OnConductorStartGameComplete",
            RVA_ONLINE_SESSION_SET_URI,
            SIG_ONLINE_SESSION_SET_URI,
        ),
        (
            "UDH_GameInstance::GetInstance",
            RVA_GAME_INSTANCE_GET_INSTANCE,
            SIG_GAME_INSTANCE_GET_INSTANCE,
        ),
        (
            "UDH_GameInstance::ResetURI",
            RVA_GAME_INSTANCE_RESET_URI,
            SIG_GAME_INSTANCE_RESET_URI,
        ),
        (
            "FOutputDevice::Log",
            RVA_FOUTPUTDEVICE_LOG,
            SIG_FOUTPUTDEVICE_LOG,
        ),
    ];

    for (name, rva, expected) in checks {
        let file_off: usize = rva_to_file_offset(&bytes, rva)
            .unwrap_or_else(|| panic!("map RVA 0x{rva:x} for {name}"));
        let actual: &[u8] = &bytes[file_off..file_off + expected.len()];
        assert_eq!(
            actual, expected,
            "signature mismatch for {name} @ 0x{rva:x}"
        );
    }

    // Cross-verify `UDH_ConnectToIPWidget::StartGame` (0x102F2DB) calls `RVA_ONLINE_SESSION_SET_URI`.
    let start_game_call_rva: usize = 0x0102_F2DB;
    let start_game_call_off: usize =
        rva_to_file_offset(&bytes, start_game_call_rva).expect("map ConnectToIP call site");
    assert_eq!(bytes[start_game_call_off], 0xE8);
    let start_game_rel: i32 = i32::from_le_bytes(
        bytes[start_game_call_off + 1..start_game_call_off + 5]
            .try_into()
            .expect("rel32"),
    );
    let resolved_set_uri: usize = start_game_call_rva
        .wrapping_add(5)
        .wrapping_add_signed(isize::try_from(start_game_rel).expect("isize"));
    assert_eq!(resolved_set_uri, RVA_ONLINE_SESSION_SET_URI);

    // Cross-verify `SetURI` (`0xE7E2F0`) checks `IsSessionOwner` (`0xE7B3D0`) at `0xE7E308`
    // and calls `UDH_OnlineSession::Update` (`0xE95760`) at `0xE7E386` (where `dh-client-eos-fix`
    // attaches its `StartUTCDateTime` trampoline).
    let set_uri_owner_call_rva: usize = 0x00E7_E308;
    let set_uri_owner_off: usize =
        rva_to_file_offset(&bytes, set_uri_owner_call_rva).expect("map SetURI owner call");
    assert_eq!(bytes[set_uri_owner_off], 0xE8);
    let owner_rel: i32 = i32::from_le_bytes(
        bytes[set_uri_owner_off + 1..set_uri_owner_off + 5]
            .try_into()
            .expect("owner rel32"),
    );
    assert_eq!(
        set_uri_owner_call_rva
            .wrapping_add(5)
            .wrapping_add_signed(isize::try_from(owner_rel).expect("isize")),
        RVA_ONLINE_SESSION_IS_SESSION_OWNER
    );

    let set_uri_update_call_rva: usize = 0x00E7_E386;
    let set_uri_update_off: usize =
        rva_to_file_offset(&bytes, set_uri_update_call_rva).expect("map SetURI update call");
    assert_eq!(bytes[set_uri_update_off], 0xE8);
    let update_rel: i32 = i32::from_le_bytes(
        bytes[set_uri_update_off + 1..set_uri_update_off + 5]
            .try_into()
            .expect("update rel32"),
    );
    assert_eq!(
        set_uri_update_call_rva
            .wrapping_add(5)
            .wrapping_add_signed(isize::try_from(update_rel).expect("isize")),
        0x00E9_5760
    );

    // Cross-verify `UGameEngine` vtable (`0x3F27288`) inherits `UEngine::HandleOpenCommand` (+0x418)
    // and `UEngine::HandleTravelCommand` (+0x420).
    let image_base: u64 = 0x0000_0001_4000_0000;
    let open_slot_off: usize =
        rva_to_file_offset(&bytes, 0x03F2_7288 + 0x418).expect("map UGameEngine open vtable slot");
    let open_slot_va: u64 = u64::from_le_bytes(
        bytes[open_slot_off..open_slot_off + 8]
            .try_into()
            .expect("va"),
    );
    assert_eq!(
        open_slot_va,
        image_base + u64::try_from(RVA_UENGINE_HANDLE_OPEN_COMMAND).expect("u64")
    );

    let travel_slot_off: usize = rva_to_file_offset(&bytes, 0x03F2_7288 + 0x420)
        .expect("map UGameEngine travel vtable slot");
    let travel_slot_va: u64 = u64::from_le_bytes(
        bytes[travel_slot_off..travel_slot_off + 8]
            .try_into()
            .expect("va"),
    );
    assert_eq!(
        travel_slot_va,
        image_base + u64::try_from(RVA_UENGINE_HANDLE_TRAVEL_COMMAND).expect("u64")
    );

    // Cross-verify `UDH_OnlineSession` tearing-down flag offsets (`+0x3A`, `+0x3B`).
    let destroy_flag_off: usize =
        rva_to_file_offset(&bytes, 0x00E7_2AA5).expect("map Destroy bIsDestroying write");
    assert_eq!(
        &bytes[destroy_flag_off..destroy_flag_off + 5],
        &[
            0x41,
            0xC6,
            0x45,
            u8::try_from(OFFSET_ONLINE_SESSION_IS_DESTROYING).expect("u8"),
            0x01,
        ]
    );
    let travel_flag_off: usize = rva_to_file_offset(&bytes, 0x00E9_43EE)
        .expect("map TravelToSession bIsTravelingToSession write");
    assert_eq!(
        &bytes[travel_flag_off..travel_flag_off + 5],
        &[
            0x41,
            0xC6,
            0x45,
            u8::try_from(OFFSET_ONLINE_SESSION_IS_TRAVELING_TO_SESSION).expect("u8"),
            0x01,
        ]
    );
}
