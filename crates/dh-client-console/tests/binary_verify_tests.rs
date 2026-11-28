use std::fs;
use std::path::PathBuf;

use client_console::consts::patch::{
    EXPECTED_APLAYERCONTROLLER_ENABLECHEATS, PROLOGUE_APLAYERCONTROLLER_BEGINPLAY,
    PROLOGUE_UGAMEENGINE_INIT, RVA_APLAYERCONTROLLER_BEGINPLAY, RVA_APLAYERCONTROLLER_ENABLECHEATS,
    RVA_UGAMEENGINE_INIT,
};
use client_console::consts::ue4::{
    RVA_FNAME_CTOR_WIDE, RVA_STATIC_CONSTRUCT_OBJECT_INTERNAL, RVA_STATIC_CONSTRUCT_PARAMS_CTOR,
    RVA_TARRAY_FKEY_RESIZE_GROW, RVA_UCONSOLE_STATIC_CLASS, RVA_UINPUTSETTINGS_STATIC_CLASS,
    SIG_FNAME_CTOR_WIDE, SIG_STATIC_CONSTRUCT_OBJECT_INTERNAL, SIG_STATIC_CONSTRUCT_PARAMS_CTOR,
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

    let checks: [(&str, usize, &[u8]); 9] = [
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

    for (name, rva, expected) in checks {
        let file_off: usize = rva_to_file_offset(&bytes, rva)
            .unwrap_or_else(|| panic!("map RVA 0x{rva:x} for {name}"));
        let actual: &[u8] = &bytes[file_off..file_off + expected.len()];
        assert_eq!(
            actual, expected,
            "signature mismatch for {name} @ 0x{rva:x}"
        );
    }
}
