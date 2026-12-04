//! Dread Hunger client custom totem spells companion DLL (`dh_client_totem_spells.dll`).
//!
//! Silently auto-injected by `DH_ClientLauncher.exe` when the `totem_spells` client PAK
//! is installed and verified, providing:
//! - Client-side `TS_Transfer` (`エネルギー譲渡`) targeting restricted to living Thrall teammates.
//! - Lobby Grimoire spell selection pagination (`5` spells per page with weathered `<` / `>`
//!   buttons, in-game Grimoire font indicator, and mouse-wheel flipping).

pub mod consts;
pub mod dll_main;
pub mod grimoire;
pub mod logger;
pub mod patcher;
pub mod spells;
pub mod structs;

#[cfg(windows)]
pub use dll_main::DllMain;
pub use grimoire::{
    format_page_label, generate_weathered_arrow_bgra, pack_fvector2d, page_slice_bounds, step_page,
    total_pages, unit_f32_to_u8,
};
pub use patcher::{
    align_down, align_up, encode_abs_jmp_stub, encode_jmp_rel32, encode_original_trampoline,
    is_target_process_path, parse_pe_size_of_image,
};
pub use spells::{
    install_totem_spells_companion_if_target, is_plausible_user_addr, is_transfer_online_code,
    last_install_report,
};
pub use structs::grimoire::{
    BgraImage, GrimoirePagerRegistry, HelperSignatureSpec, PageFlipPlan, PagerBarWidgets,
    PagerButtonAction, PagerButtonTheme, PagerHostKind, SpellListPageState, WeatheredArrowKind,
};
pub use structs::patch::{DetourSpec, PatchOutcome, PatchReport, TrampolineError};
pub use structs::ue4::{
    UeAnchors, UeBox2D, UeButtonStyle, UeConstructObjectParams, UeFString, UeFText,
    UeFontOutlineSettings, UeLinearColor, UeMargin, UeSlateBrush, UeSlateColor, UeSlateFontInfo,
    UeSlateSound, UeTArrayUsize,
};
