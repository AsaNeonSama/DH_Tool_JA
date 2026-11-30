//! Dread Hunger client UE4 debug console unlocker DLL (`client_console.dll`).

pub mod console;
pub mod consts;
pub mod dll_main;
pub mod logger;
pub mod patcher;
pub mod structs;

pub use console::{
    install_client_console_if_target, is_plausible_user_addr, last_install_report,
    parse_open_network_target,
};
#[cfg(windows)]
pub use dll_main::DllMain;
pub use patcher::{
    align_down, align_up, encode_abs_jmp_stub, encode_jmp_rel32, encode_original_trampoline,
    is_target_process_path, parse_pe_size_of_image,
};
pub use structs::patch::{BytePatchSpec, DetourSpec, PatchOutcome, PatchReport, TrampolineError};
pub use structs::ue4::{
    FStaticConstructObjectParameters, OpenNetworkTarget, UeFKey, UeFString, UeTArray,
};
