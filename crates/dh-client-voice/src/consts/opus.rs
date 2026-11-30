/// Verified client RVA of `opus_encoder_get_size` (`libopus 1.1-beta`, Win64 `extern "C"`).
pub const RVA_OPUS_ENCODER_GET_SIZE: usize = 0x0055_4F70;
/// Verified client RVA of `opus_encoder_init`.
pub const RVA_OPUS_ENCODER_INIT: usize = 0x0055_4FC0;
/// Verified client RVA of `opus_encoder_ctl`.
pub const RVA_OPUS_ENCODER_CTL: usize = 0x0055_48A0;
/// Verified client RVA of `opus_encode`.
pub const RVA_OPUS_ENCODE: usize = 0x0055_2230;
/// Verified client RVA of `opus_decoder_get_size`.
pub const RVA_OPUS_DECODER_GET_SIZE: usize = 0x0055_8310;
/// Verified client RVA of `opus_decoder_init`.
pub const RVA_OPUS_DECODER_INIT: usize = 0x0055_8360;
/// Verified client RVA of `opus_decoder_ctl`.
pub const RVA_OPUS_DECODER_CTL: usize = 0x0055_8100;
/// Verified client RVA of `opus_decode`.
pub const RVA_OPUS_DECODE: usize = 0x0055_6EB0;
/// Verified client RVA of `opus_get_version_string`.
pub const RVA_OPUS_GET_VERSION_STRING: usize = 0x0055_0510;

/// Expected leading 8 bytes of `opus_encoder_get_size` for runtime signature verification.
pub const SIG_OPUS_ENCODER_GET_SIZE: [u8; 8] = [0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x8D, 0x41];
/// Expected leading 8 bytes of `opus_encoder_init`.
pub const SIG_OPUS_ENCODER_INIT: [u8; 8] = [0x40, 0x53, 0x56, 0x57, 0x41, 0x56, 0x48, 0x83];
/// Expected leading 8 bytes of `opus_encoder_ctl`.
pub const SIG_OPUS_ENCODER_CTL: [u8; 8] = [0x89, 0x54, 0x24, 0x10, 0x4C, 0x89, 0x44, 0x24];
/// Expected leading 8 bytes of `opus_encode`.
pub const SIG_OPUS_ENCODE: [u8; 8] = [0x40, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x83];
/// Expected leading 8 bytes of `opus_decoder_get_size`.
pub const SIG_OPUS_DECODER_GET_SIZE: [u8; 8] = [0x40, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x8D, 0x41];
/// Expected leading 8 bytes of `opus_decoder_init`.
pub const SIG_OPUS_DECODER_INIT: [u8; 8] = [0x40, 0x53, 0x56, 0x57, 0x48, 0x83, 0xEC, 0x20];
/// Expected leading 8 bytes of `opus_decoder_ctl`.
pub const SIG_OPUS_DECODER_CTL: [u8; 8] = [0x89, 0x54, 0x24, 0x10, 0x4C, 0x89, 0x44, 0x24];
/// Expected leading 8 bytes of `opus_decode`.
pub const SIG_OPUS_DECODE: [u8; 8] = [0x40, 0x55, 0x48, 0x83, 0xEC, 0x60, 0x48, 0x8D];
/// Expected leading 8 bytes of `opus_get_version_string`.
pub const SIG_OPUS_GET_VERSION_STRING: [u8; 8] = [0x48, 0x8D, 0x05, 0xC1, 0xB3, 0xF6, 0x03, 0xC3];

/// Standard `libopus` return code indicating success (`OPUS_OK`).
pub const OPUS_OK: i32 = 0;

/// Opus VOIP application mode (`OPUS_APPLICATION_VOIP`).
pub const OPUS_APPLICATION_VOIP: i32 = 2048;

/// Opus CTL request ID setting target encoder bitrate (`OPUS_SET_BITRATE_REQUEST`).
pub const OPUS_SET_BITRATE_REQUEST: i32 = 4002;
/// Opus CTL request ID setting encoder computational complexity (`OPUS_SET_COMPLEXITY_REQUEST`).
pub const OPUS_SET_COMPLEXITY_REQUEST: i32 = 4010;
/// Opus CTL request ID enabling In-Band FEC (`OPUS_SET_INBAND_FEC_REQUEST`).
pub const OPUS_SET_INBAND_FEC_REQUEST: i32 = 4012;
/// Opus CTL request ID configuring expected packet loss percentage (`OPUS_SET_PACKET_LOSS_PERC_REQUEST`).
pub const OPUS_SET_PACKET_LOSS_PERC_REQUEST: i32 = 4014;
/// Opus CTL request ID enabling discontinuous transmission (`OPUS_SET_DTX_REQUEST`).
pub const OPUS_SET_DTX_REQUEST: i32 = 4016;
/// Opus CTL request ID setting speech/music signal hint (`OPUS_SET_SIGNAL_REQUEST`).
pub const OPUS_SET_SIGNAL_REQUEST: i32 = 4024;
/// Opus CTL request ID resetting encoder/decoder internal state (`OPUS_RESET_STATE`).
pub const OPUS_RESET_STATE_REQUEST: i32 = 4028;

/// Opus voice signal hint (`OPUS_SIGNAL_VOICE`).
pub const OPUS_SIGNAL_VOICE: i32 = 3001;

/// Voice Opus encoder/decoder sample rate (`48 kHz` fullband).
pub const OPUS_VOICE_SAMPLE_RATE: i32 = 48_000;
/// Voice Opus channel count (`1` = mono).
pub const OPUS_VOICE_CHANNELS: i32 = 1;
/// Voice Opus target bitrate (`32 kbps`).
pub const OPUS_VOICE_BITRATE_BPS: i32 = 32_000;
/// Voice Opus encoder computational complexity (`5`, balanced quality/CPU).
pub const OPUS_VOICE_COMPLEXITY: i32 = 5;
/// Expected packet loss percentage (`15%`) configured for Opus In-Band FEC tuning.
pub const OPUS_VOICE_EXPECTED_LOSS_PERC: i32 = 15;

/// Maximum encoded Opus packet byte length matching `dh-voice-proto` (`MAX_OPUS_PAYLOAD`).
pub const OPUS_MAX_PAYLOAD_BYTES: usize = 512;

/// Opus DTX comfort/silence frames are `<= 2` bytes; suppress TX on pure DTX silence frames.
pub const OPUS_DTX_SILENCE_MAX_BYTES: usize = 2;

/// Sanity cap on `opus_{encoder,decoder}_get_size` (`256 KiB`).
pub const OPUS_MAX_STATE_BYTES: usize = 262_144;
