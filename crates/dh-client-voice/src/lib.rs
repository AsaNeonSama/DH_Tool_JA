//! Dread Hunger client dual-mode 3D voice DLL (`dh_voice_client.dll` / `X3DAudio1_7.dll` proxy)
//! running vanilla EOS voice in Lobby and zero-extra-port `DHV3` encrypted pure-Rust voice on Dedicated Servers.

pub mod consts;
pub mod dsp;
pub mod engine;
pub mod hooks;
pub mod jitter;
pub mod logger;
pub mod opus_ffi;
pub mod patcher;
pub mod proxy;
pub mod structs;
pub mod wasapi;

pub use dsp::{
    decay_meter_energy, normalized_f32_to_i16, pcm_i16_rms_energy, rms_to_meter_energy,
    smooth_meter_energy, soft_knee_limit,
};
pub use engine::{
    apply_plc_fade_in_place, cached_game_endpoint, configure_pinned_identity_for_test,
    embedded_pinned_identity, encode_uid_utf16_nul, endpoint_fingerprint, parse_sockaddr_storage,
    process_incoming_dhv3_packet, read_local_mic_energy,
};
pub use hooks::{collect_speaker_ui_notifications, is_plausible_user_addr, is_plausible_user_ptr};
pub use jitter::{
    advance_playout_accumulator, advance_playout_accumulator_us, plc_fade_gain, seq_diff,
};
pub use patcher::{
    align_down, align_up, apply_client_patches_if_target, encode_abs_jmp_stub,
    encode_eos_recv_guard_stub, encode_jmp_rel32, encode_original_trampoline,
    is_target_process_path, parse_pe_size_of_image,
};
pub use proxy::last_patch_report;
pub use structs::{
    AgcLimiterState, BiquadHpfState, BufferedVoicePacket, CaptureInitMode, ClientCryptoRxOutcome,
    ClientCryptoState, DecodedPlayoutFrame, DetourSpec, DspFrameResult, DspPipeline,
    EosRecvGuardSpec, FString, FVoiceChatDeviceInfo, GameSocketEndpoint, JitterStats,
    LinearResampler, MatchContext, NoiseFloorExpanderState, OpusApiTable, OpusDecoder, OpusEncoder,
    OpusError, PatchOutcome, PatchReport, PendingClientHandshake, PlayoutAction,
    PreferredCaptureDevice, ProxyExportSpec, RenderReferenceRing, SpeakerEntry,
    SpeakerJitterBuffer, TArrayViewI16, TrampolineError, VadGateState, VocalRescueState,
    VoiceRxState, WasapiSampleFormat, WasapiSession, WasapiStreamFormat,
};
pub use wasapi::{
    capture_device_name_matches, decode_interleaved_to_mono_f32, is_recoverable_device_error,
    normalize_device_pref_value, preferred_capture_device_generation, set_preferred_capture_device,
    snapshot_preferred_capture_device,
};
