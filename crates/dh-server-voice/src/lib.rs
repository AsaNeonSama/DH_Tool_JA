//! Dread Hunger Dedicated Server zero-extra-port `DHV3` encrypted UDP voice relay DLL (`dh_voice_server.dll`).

pub mod consts;
pub mod dll_main;
pub mod hooks;
pub mod logger;
pub mod patcher;
pub mod relay;
pub mod structs;

#[cfg(windows)]
pub use dll_main::DllMain;
pub use hooks::{install_server_hooks_if_target, last_install_report};
pub use patcher::{
    align_down, align_up, encode_detour_site_patch, encode_jmp_abs_indirect, encode_jmp_rel32,
    encode_original_trampoline, is_plausible_user_ptr, is_target_process_path,
    is_valid_image_rva_range, parse_pe_size_of_image,
};
pub use relay::is_valid_server_uid;
pub use structs::patch::{DetourError, HookInstallReport};
pub use structs::relay::{
    AlignedSockAddr, OutboundControlPacket, PeerEndpoint, PeerKey, PendingVoiceSession,
    RelayDispatch, RelayEngine, SocketRelayState, TokenBucket, VoicePeerEntry,
};
