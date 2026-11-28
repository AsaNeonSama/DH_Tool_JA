pub mod ptr_guard;
pub mod socket_detours;
pub mod speaker_ui;
pub mod ue4_bridge;
pub mod voice_detours;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::OnceLock;

use crate::structs::opus::OpusApiTable;

pub use ptr_guard::{is_plausible_user_addr, is_plausible_user_ptr};
pub use socket_detours::{detour_socket_close, detour_socket_recv_from, detour_socket_send_to};
pub use speaker_ui::collect_speaker_ui_notifications;
pub use voice_detours::{
    detour_engine_loop_tick, detour_get_participant_audio_energy, detour_get_wants_to_talk,
    detour_is_participant_speaking, detour_is_player_in_voice_chat, detour_set_wants_to_talk,
};

/// Loaded base virtual address of `DreadHunger-Win64-Shipping.exe`.
pub(crate) static MODULE_BASE: AtomicUsize = AtomicUsize::new(0);
/// Parsed PE `SizeOfImage` byte length of `DreadHunger-Win64-Shipping.exe`.
pub(crate) static MODULE_IMAGE_SIZE: AtomicUsize = AtomicUsize::new(0);

/// Single-byte flag read directly by the naked `FEOSPlusVoiceChatUser::OnVoiceChatBeforeRecvAudioRendered`
/// guard stub (`1` while connected to a Dedicated Server match, `0` in Main Menu or Lobby).
pub static IN_DEDICATED_MATCH: AtomicBool = AtomicBool::new(false);

/// Frame counter driving periodic EOS mute re-assertion and speaker pruning during matches.
pub(crate) static MATCH_TICK_COUNTER: AtomicU32 = AtomicU32::new(0);

/// Original-call trampoline address for `FSocketBSD::RecvFrom`.
pub(crate) static ORIG_SOCKET_RECV_FROM: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `FSocketBSD::SendTo`.
pub(crate) static ORIG_SOCKET_SEND_TO: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `FSocketBSD::Close`.
pub(crate) static ORIG_SOCKET_CLOSE: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `FEngineLoop::Tick`.
pub(crate) static ORIG_ENGINE_LOOP_TICK: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `UDH_OnlineVoice::SetWantsToTalk`.
pub(crate) static ORIG_SET_WANTS_TO_TALK: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `UDH_OnlineVoice::GetWantsToTalk`.
pub(crate) static ORIG_GET_WANTS_TO_TALK: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `UDH_OnlineVoice::IsParticipantSpeaking`.
pub(crate) static ORIG_IS_PARTICIPANT_SPEAKING: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `UDH_OnlineVoice::IsPlayerInVoiceChat`.
pub(crate) static ORIG_IS_PLAYER_IN_VOICE_CHAT: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `UDH_GameplayStatics::GetParticipantPositionalAudioEnergy`.
pub(crate) static ORIG_GET_PARTICIPANT_AUDIO_ENERGY: AtomicUsize = AtomicUsize::new(0);

/// Lazily resolved and signature-verified in-process `libopus 1.1-beta` function table.
pub(crate) static RESOLVED_OPUS_API: OnceLock<OpusApiTable> = OnceLock::new();

/// Stores the verified `DreadHunger-Win64-Shipping.exe` base address and PE `SizeOfImage`
/// before installing detours.
pub fn set_module_image(module_base: usize, image_size: usize) {
    MODULE_BASE.store(module_base, Ordering::Release);
    MODULE_IMAGE_SIZE.store(image_size, Ordering::Release);
}

/// Registers the original-call trampoline address for `FSocketBSD::RecvFrom`.
pub fn set_orig_socket_recv_from(addr: usize) {
    ORIG_SOCKET_RECV_FROM.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `FSocketBSD::SendTo`.
pub fn set_orig_socket_send_to(addr: usize) {
    ORIG_SOCKET_SEND_TO.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `FSocketBSD::Close`.
pub fn set_orig_socket_close(addr: usize) {
    ORIG_SOCKET_CLOSE.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `FEngineLoop::Tick`.
pub fn set_orig_engine_loop_tick(addr: usize) {
    ORIG_ENGINE_LOOP_TICK.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `UDH_OnlineVoice::SetWantsToTalk`.
pub fn set_orig_set_wants_to_talk(addr: usize) {
    ORIG_SET_WANTS_TO_TALK.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `UDH_OnlineVoice::GetWantsToTalk`.
pub fn set_orig_get_wants_to_talk(addr: usize) {
    ORIG_GET_WANTS_TO_TALK.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `UDH_OnlineVoice::IsParticipantSpeaking`.
pub fn set_orig_is_participant_speaking(addr: usize) {
    ORIG_IS_PARTICIPANT_SPEAKING.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `UDH_OnlineVoice::IsPlayerInVoiceChat`.
pub fn set_orig_is_player_in_voice_chat(addr: usize) {
    ORIG_IS_PLAYER_IN_VOICE_CHAT.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for
/// `UDH_GameplayStatics::GetParticipantPositionalAudioEnergy`.
pub fn set_orig_get_participant_audio_energy(addr: usize) {
    ORIG_GET_PARTICIPANT_AUDIO_ENERGY.store(addr, Ordering::Release);
}
