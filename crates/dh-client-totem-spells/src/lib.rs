//! Dread Hunger client custom totem spells companion DLL (`dh_client_totem_spells.dll`).
//!
//! Silently auto-injected by `DH_TOOL_JA_ClientLauncher.exe` when the `totem_spells` client PAK
//! is installed and verified, restricting client-side `TS_Transfer` (`エネルギー譲渡`) targeting
//! exclusively to living Thrall teammates.

pub mod consts;
pub mod dll_main;
pub mod logger;
pub mod patcher;
pub mod spells;
pub mod structs;

#[cfg(windows)]
pub use dll_main::DllMain;
pub use patcher::{
    align_down, align_up, encode_abs_jmp_stub, encode_jmp_rel32, encode_original_trampoline,
    is_target_process_path, parse_pe_size_of_image,
};
pub use spells::{
    install_totem_spells_companion_if_target, is_plausible_user_addr, is_transfer_online_code,
    last_install_report,
};
pub use structs::patch::{DetourSpec, PatchOutcome, PatchReport, TrampolineError};
pub use structs::ue4::UeFString;
