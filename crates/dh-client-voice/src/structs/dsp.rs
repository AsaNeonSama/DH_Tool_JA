use aec3::audio_processing::aec3::echo_canceller3::EchoCanceller3;
use aec3::audio_processing::audio_buffer::AudioBuffer;
use aec3::audio_processing::stream_config::StreamConfig;
use nnnoiseless::DenoiseState;

use crate::consts::dsp::DSP_FRAME_SAMPLES_10MS;

/// Cascaded Direct Form II Transposed state for the 4th-order (`24 dB/oct`) `85 Hz` Butterworth
/// high-pass filter (steeply cuts `< 85 Hz` rumble/mains hum while gently tapering `85..100 Hz`).
#[derive(Debug, Clone, Copy, Default)]
pub struct BiquadHpfState {
    /// Stage-1 (`Q = 0.5412`) first biquad delay register (`z^-1`).
    pub z1: f64,
    /// Stage-1 (`Q = 0.5412`) second biquad delay register (`z^-2`).
    pub z2: f64,
    /// Stage-2 (`Q = 1.3066`) first biquad delay register (`z^-1`).
    pub s2_z1: f64,
    /// Stage-2 (`Q = 1.3066`) second biquad delay register (`z^-2`).
    pub s2_z2: f64,
}

/// Phase-aligned high-pitch vocal / scream rescue state preventing `RNNoise` from misclassifying
/// sustained loud screams, falsetto, or laughter as sirens/howling while keeping ambient noise gated.
#[derive(Debug, Clone, Copy)]
pub struct VocalRescueState {
    /// Tracked stationary pre-`RNNoise` (`HPF + AEC3`) ambient room noise RMS.
    pub dry_noise_floor_rms: f32,
    /// Current smoothed phase-aligned dry-signal blend weight (`0.0..=VOCAL_RESCUE_MAX_DRY_BLEND`).
    pub dry_blend: f32,
    /// Consecutive frames meeting rescue SNR/suppression criteria (rejects single-frame clicks).
    pub confirm_frames: u32,
}

/// VAD noise gate state with `180 ms` holdover and smooth attack/release envelope.
#[derive(Debug, Clone, Copy)]
pub struct VadGateState {
    /// Remaining `10 ms` holdover frames after the last detected speech frame.
    pub holdover_remaining: u32,
    /// Current smoothed gate envelope gain (`0.0..=1.0`).
    pub envelope_gain: f32,
    /// Whether the gate is currently considered open (transmitting speech or holdover tail).
    pub is_open: bool,
}

/// Adaptive ambient noise-floor tracker and smooth downward expander reducing residual
/// post-`RNNoise` background hiss during quiet pauses and holdover tails without clipping speech.
#[derive(Debug, Clone, Copy)]
pub struct NoiseFloorExpanderState {
    /// Smoothed estimate of stationary post-`RNNoise` ambient noise RMS.
    pub noise_floor_rms: f32,
    /// Current smoothed downward-expander linear gain (`EXPANDER_MIN_GAIN..=1.0`).
    pub current_gain: f32,
}

/// Smooth Automatic Gain Control + soft-knee limiter state.
#[derive(Debug, Clone, Copy)]
pub struct AgcLimiterState {
    /// Current smoothed linear gain multiplier (`AGC_MIN_GAIN..=AGC_MAX_GAIN`).
    pub current_gain: f32,
}

/// Output of processing a single `10 ms` (`480`-sample @ `48 kHz`) microphone frame through
/// the pure-Rust DSP pipeline.
#[derive(Debug, Clone, Copy)]
pub struct DspFrameResult {
    /// Processed `10 ms` `i16` PCM samples ready to assemble into a `20 ms` Opus frame.
    pub pcm_i16: [i16; DSP_FRAME_SAMPLES_10MS],
    /// Raw `RNNoise` speech probability (`0.0..=1.0`) for diagnostics.
    pub vad_probability: f32,
    /// `true` when the VAD noise gate (including `180 ms` holdover) is open.
    pub speech_active: bool,
}

/// Complete pure-Rust `48 kHz` mono voice capture DSP chain:
/// `85 Hz 4th-order Butterworth HPF -> WebRTC AEC3 -> RNNoise (+ phase-aligned High-Pitch Vocal Rescue) -> Adaptive Downward Expander + VAD Gate -> Gentle AGC + Soft-Knee Limiter`.
pub struct DspPipeline {
    /// 4th-order (`24 dB/oct`) `85 Hz` Butterworth high-pass filter cutting `< 85 Hz` rumble & mains hum.
    pub(crate) hpf: BiquadHpfState,
    /// WebRTC `EchoCanceller3` instance cancelling speaker loopback echo.
    pub(crate) aec: EchoCanceller3,
    /// Reusable `48 kHz` mono render-reference buffer passed to `EchoCanceller3`.
    pub(crate) render_buf: AudioBuffer,
    /// Reusable `48 kHz` mono capture buffer processed in place by `EchoCanceller3`.
    pub(crate) capture_buf: AudioBuffer,
    /// Single-channel `48 kHz` WebRTC stream descriptor shared by `render_buf` and `capture_buf`.
    pub(crate) stream_cfg: StreamConfig,
    /// Heap-allocated `RNNoise` neural denoiser state (`nnnoiseless`), kept continuously warm so
    /// its recurrent noise profile stays converged across PTT presses.
    pub(crate) denoiser: Box<DenoiseState<'static>>,
    /// Phase-aligned high-pitch vocal / scream rescue controller guarding against `RNNoise` siren false positives.
    pub(crate) vocal_rescue: VocalRescueState,
    /// Adaptive ambient noise-floor tracker and smooth downward expander (`-18.4 dB` floor).
    pub(crate) expander: NoiseFloorExpanderState,
    /// Smoothed VAD noise gate with adaptive noise-floor bypass and `180 ms` holdover.
    pub(crate) vad: VadGateState,
    /// Smooth Automatic Gain Control state paired with the soft-knee limiter.
    pub(crate) agc: AgcLimiterState,
    /// Reusable `10 ms` scratch buffer for high-pass filter output.
    pub(crate) hpf_scratch: [f32; DSP_FRAME_SAMPLES_10MS],
    /// 1-frame (`480`-sample) delay line holding the previous `AEC3` output (`[-32768, 32767]`),
    /// exact sample-aligned with `RNNoise`'s `480`-sample overlap-add synthesis output.
    pub(crate) prev_aec_s16: [f32; DSP_FRAME_SAMPLES_10MS],
    /// Reusable `10 ms` scratch buffer for `RNNoise` output samples (`[-32768, 32767]` scale).
    pub(crate) rnnoise_scratch: [f32; DSP_FRAME_SAMPLES_10MS],
}
