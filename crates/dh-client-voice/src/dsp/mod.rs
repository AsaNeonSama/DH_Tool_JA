use aec3::api::config::EchoCanceller3Config;
use aec3::api::control::EchoControl;
use aec3::audio_processing::aec3::echo_canceller3::EchoCanceller3;
use aec3::audio_processing::audio_buffer::AudioBuffer;
use aec3::audio_processing::stream_config::StreamConfig;
use nnnoiseless::DenoiseState;

use crate::consts::dsp::{
    AEC3_COMFORT_NOISE_FLOOR_DBFS, AEC3_INITIAL_DELAY_MS, AGC_ADAPT_MIN_RMS, AGC_ATTACK_ALPHA,
    AGC_BOOST_MIN_VAD_PROB, AGC_MAX_GAIN, AGC_MIN_GAIN, AGC_RELEASE_ALPHA, AGC_TARGET_RMS,
    DSP_FRAME_SAMPLES_10MS, ENERGY_CEIL_DBFS, ENERGY_FLOOR_DBFS, ENERGY_RMS_EPSILON,
    ENERGY_SILENCE_EPSILON, EXPANDER_ATTACK_ALPHA, EXPANDER_MIN_GAIN, EXPANDER_OPEN_VAD_THRESHOLD,
    EXPANDER_RELEASE_ALPHA, EXPANDER_SNR_FLOOR_RATIO, EXPANDER_SNR_FULL_OPEN, HPF_85HZ_S1_A1,
    HPF_85HZ_S1_A2, HPF_85HZ_S1_B0, HPF_85HZ_S1_B1, HPF_85HZ_S1_B2, HPF_85HZ_S2_A1, HPF_85HZ_S2_A2,
    HPF_85HZ_S2_B0, HPF_85HZ_S2_B1, HPF_85HZ_S2_B2, LIMITER_CEILING, LIMITER_KNEE_THRESHOLD,
    NOISE_FLOOR_DECAY_ALPHA, NOISE_FLOOR_INIT_RMS, NOISE_FLOOR_MAX_RMS, NOISE_FLOOR_MIN_RMS,
    NOISE_FLOOR_RISE_ALPHA, NOISE_FLOOR_TRACK_MAX_VAD, PCM_S16_INV_SCALE,
    VAD_ENERGY_BYPASS_RMS_THRESHOLD, VAD_ENERGY_BYPASS_SNR_RATIO, VAD_GATE_ATTACK_ALPHA,
    VAD_GATE_RELEASE_ALPHA, VAD_GATE_SILENCE_EPSILON, VAD_HOLDOVER_FRAMES, VAD_MIN_RMS_THRESHOLD,
    VAD_OPEN_PROB_THRESHOLD, VOCAL_RESCUE_ACTIVE_BLEND_THRESHOLD, VOCAL_RESCUE_ATTACK_ALPHA,
    VOCAL_RESCUE_BLEND_SILENCE_EPSILON, VOCAL_RESCUE_CONFIRM_FRAMES,
    VOCAL_RESCUE_FLOOR_DECAY_ALPHA, VOCAL_RESCUE_FLOOR_MAX_STATIONARY_RATIO,
    VOCAL_RESCUE_FLOOR_RISE_ALPHA, VOCAL_RESCUE_FLOOR_VAD_PROB, VOCAL_RESCUE_INIT_DRY_FLOOR_RMS,
    VOCAL_RESCUE_MAX_DRY_BLEND, VOCAL_RESCUE_MAX_DRY_FLOOR_RMS, VOCAL_RESCUE_MIN_DRY_FLOOR_RMS,
    VOCAL_RESCUE_MIN_DRY_RMS, VOCAL_RESCUE_MIN_SNR, VOCAL_RESCUE_RELEASE_ALPHA,
    VOCAL_RESCUE_SUPPRESSION_RATIO, VOICE_SAMPLE_RATE_HZ,
};
pub use crate::structs::dsp::{
    AgcLimiterState, BiquadHpfState, DspFrameResult, DspPipeline, NoiseFloorExpanderState,
    VadGateState, VocalRescueState,
};

/// Converts a finite normalized float sample (`[-1.0, 1.0]`) to signed 16-bit PCM using
/// exact IEEE-754 round-to-nearest-even without lossy truncation casts.
#[must_use]
pub fn normalized_f32_to_i16(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    let clamped: f32 = sample.clamp(-1.0, 1.0);
    let scaled: f32 = (clamped * 32_767.0).clamp(-32_768.0, 32_767.0);
    // Adding `1.5 * 2^23` (`12_582_912.0`, exponent `23`) places the IEEE-754 rounded integer
    // offset by `0x0040_0000` directly into the low 23 mantissa bits.
    let biased_bits: u32 = (scaled + 12_582_912.0_f32).to_bits();
    let mantissa: i32 = (biased_bits & 0x007F_FFFF).cast_signed();
    let rounded: i32 = mantissa - 0x0040_0000;
    i16::try_from(rounded).unwrap_or(if rounded < 0 { i16::MIN } else { i16::MAX })
}

/// Applies a smooth soft-knee amplitude limiter with knee at [`LIMITER_KNEE_THRESHOLD`] and
/// asymptotic ceiling below [`LIMITER_CEILING`] (zero harsh clipping).
#[must_use]
pub fn soft_knee_limit(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    let abs_val: f32 = sample.abs();
    if abs_val <= LIMITER_KNEE_THRESHOLD {
        return sample;
    }
    let headroom: f32 = LIMITER_CEILING - LIMITER_KNEE_THRESHOLD;
    let excess: f32 = abs_val - LIMITER_KNEE_THRESHOLD;
    let compressed: f32 = LIMITER_KNEE_THRESHOLD + headroom * (excess / (excess + headroom));
    compressed.copysign(sample)
}

/// Maps a linear normalized RMS value (`0.0..=1.0`) onto Dread Hunger's HUD microphone volume
/// meter range (`0.0..=1.0`) using a perceptual dBFS curve (`-52 dBFS -> 0.0`, `-8 dBFS -> 1.0`).
#[must_use]
pub fn rms_to_meter_energy(rms: f32) -> f32 {
    if !rms.is_finite() || rms <= ENERGY_RMS_EPSILON {
        return 0.0;
    }
    let dbfs: f32 = 20.0 * rms.log10();
    let span: f32 = ENERGY_CEIL_DBFS - ENERGY_FLOOR_DBFS;
    if span <= 0.0 {
        return 0.0;
    }
    ((dbfs - ENERGY_FLOOR_DBFS) / span).clamp(0.0, 1.0)
}

/// Computes perceptual HUD microphone volume meter energy (`0.0..=1.0`) from a slice of
/// signed 16-bit PCM samples.
#[must_use]
pub fn pcm_i16_rms_energy(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let Ok(count_u32): Result<u32, std::num::TryFromIntError> = u32::try_from(samples.len()) else {
        return 0.0;
    };
    let inv_scale: f64 = f64::from(PCM_S16_INV_SCALE);
    let mut sum_sq: f64 = 0.0;
    for sample in samples {
        let norm: f64 = f64::from(*sample) * inv_scale;
        sum_sq += norm * norm;
    }
    let rms_f64: f64 = (sum_sq / f64::from(count_u32)).sqrt();
    let rms: f32 = f64_to_f32_clamped(rms_f64).max(0.0);
    rms_to_meter_energy(rms)
}

/// Smooths a microphone meter value with fast attack (`target >= prev`) and gentle exponential
/// release (`target < prev`), flushing tiny sub-threshold residuals cleanly to `0.0`.
#[must_use]
pub fn smooth_meter_energy(prev: f32, target: f32, attack_alpha: f32, release_alpha: f32) -> f32 {
    let safe_prev: f32 = if prev.is_finite() {
        prev.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let safe_target: f32 = if target.is_finite() {
        target.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let alpha: f32 = if safe_target >= safe_prev {
        attack_alpha.clamp(0.0, 1.0)
    } else {
        release_alpha.clamp(0.0, 1.0)
    };
    let next: f32 = (safe_prev + alpha * (safe_target - safe_prev)).clamp(0.0, 1.0);
    if next < ENERGY_SILENCE_EPSILON {
        0.0
    } else {
        next
    }
}

/// Smoothly decays a stored meter energy value linearly to `0.0` over `window_ms` milliseconds
/// after the last audio update so the HUD bar glides down instead of snapping to zero.
#[must_use]
pub fn decay_meter_energy(energy: f32, elapsed_ms: u64, window_ms: u64) -> f32 {
    if !energy.is_finite() || energy <= ENERGY_SILENCE_EPSILON || window_ms == 0 {
        return 0.0;
    }
    if elapsed_ms >= window_ms {
        return 0.0;
    }
    let remaining_ms: u64 = window_ms - elapsed_ms;
    let Ok(rem_u32): Result<u32, std::num::TryFromIntError> = u32::try_from(remaining_ms) else {
        return 0.0;
    };
    let Ok(win_u32): Result<u32, std::num::TryFromIntError> = u32::try_from(window_ms) else {
        return 0.0;
    };
    let ratio: f32 = f64_to_f32_clamped(f64::from(rem_u32) / f64::from(win_u32)).clamp(0.0, 1.0);
    let decayed: f32 = (energy.clamp(0.0, 1.0) * ratio).clamp(0.0, 1.0);
    if decayed < ENERGY_SILENCE_EPSILON {
        0.0
    } else {
        decayed
    }
}

impl BiquadHpfState {
    /// Resets both cascaded biquad delay lines to zero.
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
        self.s2_z1 = 0.0;
        self.s2_z2 = 0.0;
    }

    /// Filters a single sample through the 4th-order (`24 dB/oct`) `85 Hz` Butterworth HPF
    /// (two cascaded Direct Form II Transposed biquads: `Q = 0.5412` followed by `Q = 1.3066`).
    #[must_use]
    pub fn process_sample(&mut self, input: f32) -> f32 {
        let x: f64 = if input.is_finite() {
            f64::from(input)
        } else {
            0.0
        };
        let y1: f64 = HPF_85HZ_S1_B0 * x + self.z1;
        self.z1 = HPF_85HZ_S1_B1 * x - HPF_85HZ_S1_A1 * y1 + self.z2;
        self.z2 = HPF_85HZ_S1_B2 * x - HPF_85HZ_S1_A2 * y1;
        if !self.z1.is_finite() || self.z1.abs() < 1.0e-30 {
            self.z1 = 0.0;
        }
        if !self.z2.is_finite() || self.z2.abs() < 1.0e-30 {
            self.z2 = 0.0;
        }

        let y2: f64 = HPF_85HZ_S2_B0 * y1 + self.s2_z1;
        self.s2_z1 = HPF_85HZ_S2_B1 * y1 - HPF_85HZ_S2_A1 * y2 + self.s2_z2;
        self.s2_z2 = HPF_85HZ_S2_B2 * y1 - HPF_85HZ_S2_A2 * y2;
        if !self.s2_z1.is_finite() || self.s2_z1.abs() < 1.0e-30 {
            self.s2_z1 = 0.0;
        }
        if !self.s2_z2.is_finite() || self.s2_z2.abs() < 1.0e-30 {
            self.s2_z2 = 0.0;
        }

        let out_f32: f32 = f64_to_f32_clamped(y2);
        if out_f32.is_finite() {
            out_f32
        } else {
            0.0
        }
    }

    /// Processes a `10 ms` (`480`-sample) frame in place into `output`.
    pub fn process_frame(
        &mut self,
        input: &[f32; DSP_FRAME_SAMPLES_10MS],
        output: &mut [f32; DSP_FRAME_SAMPLES_10MS],
    ) {
        for (dst, &src) in output.iter_mut().zip(input.iter()) {
            *dst = self.process_sample(src);
        }
    }
}

impl Default for VadGateState {
    /// Creates a closed VAD noise gate with zero holdover and zero envelope gain.
    fn default() -> Self {
        Self {
            holdover_remaining: 0,
            envelope_gain: 0.0,
            is_open: false,
        }
    }
}

impl VadGateState {
    /// Resets the noise gate immediately to closed.
    pub fn reset(&mut self) {
        self.holdover_remaining = 0;
        self.envelope_gain = 0.0;
        self.is_open = false;
    }

    /// Updates the VAD gate using the default initial ambient noise-floor estimate.
    pub fn update(&mut self, vad_prob: f32, frame_rms: f32) -> (f32, f32, bool) {
        self.update_with_noise_floor(vad_prob, frame_rms, NOISE_FLOOR_INIT_RMS)
    }

    /// Updates the VAD gate for one `10 ms` frame against the live tracked `noise_floor_rms`,
    /// returning `(prev_gain, next_gain, speech_active)`.
    pub fn update_with_noise_floor(
        &mut self,
        vad_prob: f32,
        frame_rms: f32,
        noise_floor_rms: f32,
    ) -> (f32, f32, bool) {
        let safe_prob: f32 = if vad_prob.is_finite() { vad_prob } else { 0.0 };
        let safe_rms: f32 = if frame_rms.is_finite() {
            frame_rms
        } else {
            0.0
        };
        let safe_floor: f32 = if noise_floor_rms.is_finite() {
            noise_floor_rms.clamp(NOISE_FLOOR_MIN_RMS, NOISE_FLOOR_MAX_RMS)
        } else {
            NOISE_FLOOR_INIT_RMS
        };
        let dynamic_bypass_rms: f32 =
            VAD_ENERGY_BYPASS_RMS_THRESHOLD.max(safe_floor * VAD_ENERGY_BYPASS_SNR_RATIO);
        let speech_detected: bool = (safe_prob >= VAD_OPEN_PROB_THRESHOLD
            && safe_rms >= VAD_MIN_RMS_THRESHOLD)
            || safe_rms >= dynamic_bypass_rms;
        if speech_detected {
            self.holdover_remaining = VAD_HOLDOVER_FRAMES;
        } else if self.holdover_remaining > 0 {
            self.holdover_remaining -= 1;
        }

        let target_open: bool = speech_detected || self.holdover_remaining > 0;
        let prev_gain: f32 = self.envelope_gain;
        let next_gain: f32 = if target_open {
            prev_gain + VAD_GATE_ATTACK_ALPHA * (1.0 - prev_gain)
        } else {
            let decayed: f32 = prev_gain * (1.0 - VAD_GATE_RELEASE_ALPHA);
            if decayed < VAD_GATE_SILENCE_EPSILON {
                0.0
            } else {
                decayed
            }
        };
        self.envelope_gain = next_gain;
        self.is_open = target_open || next_gain > VAD_GATE_SILENCE_EPSILON;
        (prev_gain, next_gain, self.is_open)
    }
}

impl Default for VocalRescueState {
    /// Creates a [`VocalRescueState`] initialized to a quiet room baseline with zero dry blend.
    fn default() -> Self {
        Self {
            dry_noise_floor_rms: VOCAL_RESCUE_INIT_DRY_FLOOR_RMS,
            dry_blend: 0.0,
            confirm_frames: 0,
        }
    }
}

impl VocalRescueState {
    /// Resets dry floor tracking and blend state cleanly between match sessions.
    pub fn reset(&mut self) {
        self.dry_noise_floor_rms = VOCAL_RESCUE_INIT_DRY_FLOOR_RMS;
        self.dry_blend = 0.0;
        self.confirm_frames = 0;
    }

    /// Updates only the stationary pre-`RNNoise` ambient floor tracker while PTT is released.
    pub fn observe_ambient(&mut self, vad_prob: f32, dry_rms: f32) {
        self.update_dry_floor(vad_prob, dry_rms);
        self.dry_blend = 0.0;
        self.confirm_frames = 0;
    }

    /// Computes the smooth per-frame `(prev_blend, next_blend)` dry-vocal rescue weight for the
    /// phase-aligned `HPF + AEC3` frame whenever `RNNoise` aggressively over-suppresses a loud
    /// high-pitched vocal (`+14 dB` above ambient room floor).
    pub fn update(
        &mut self,
        vad_prob: f32,
        dry_rms: f32,
        wet_rms: f32,
        was_speech_active: bool,
    ) -> (f32, f32) {
        let safe_dry: f32 = if dry_rms.is_finite() {
            dry_rms.max(0.0)
        } else {
            0.0
        };
        let safe_wet: f32 = if wet_rms.is_finite() {
            wet_rms.max(0.0)
        } else {
            0.0
        };

        self.update_dry_floor(vad_prob, safe_dry);

        let floor: f32 = self.dry_noise_floor_rms.max(VOCAL_RESCUE_MIN_DRY_FLOOR_RMS);
        let loud_above_room: bool =
            safe_dry >= VOCAL_RESCUE_MIN_DRY_RMS && safe_dry >= floor * VOCAL_RESCUE_MIN_SNR;
        let rnnoise_crushing: bool =
            loud_above_room && safe_wet < safe_dry * VOCAL_RESCUE_SUPPRESSION_RATIO;

        if rnnoise_crushing {
            self.confirm_frames = self.confirm_frames.saturating_add(1);
        } else {
            self.confirm_frames = 0;
        }

        let confirmed: bool = rnnoise_crushing
            && (was_speech_active || self.confirm_frames >= VOCAL_RESCUE_CONFIRM_FRAMES);
        let target_blend: f32 = if confirmed && safe_dry > 1.0e-6 {
            let crush: f32 = (1.0 - (safe_wet / safe_dry)).clamp(0.0, 1.0);
            (crush * VOCAL_RESCUE_MAX_DRY_BLEND).clamp(0.0, VOCAL_RESCUE_MAX_DRY_BLEND)
        } else {
            0.0
        };

        let prev_blend: f32 = self.dry_blend;
        let alpha: f32 = if target_blend >= prev_blend {
            VOCAL_RESCUE_ATTACK_ALPHA
        } else {
            VOCAL_RESCUE_RELEASE_ALPHA
        };
        let mut next_blend: f32 = (prev_blend + alpha * (target_blend - prev_blend))
            .clamp(0.0, VOCAL_RESCUE_MAX_DRY_BLEND);
        if next_blend < VOCAL_RESCUE_BLEND_SILENCE_EPSILON {
            next_blend = 0.0;
        }
        self.dry_blend = next_blend;
        (prev_blend, next_blend)
    }

    /// Asymmetrically tracks stationary pre-`RNNoise` room noise without allowing loud screams
    /// (even when `RNNoise` mis-scores `vad_prob ≈ 0`) to pull the floor upward.
    fn update_dry_floor(&mut self, vad_prob: f32, dry_rms: f32) {
        let safe_prob: f32 = if vad_prob.is_finite() {
            vad_prob.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let safe_rms: f32 = if dry_rms.is_finite() {
            dry_rms.max(0.0)
        } else {
            0.0
        };
        if safe_rms < self.dry_noise_floor_rms {
            self.dry_noise_floor_rms = (self.dry_noise_floor_rms
                + VOCAL_RESCUE_FLOOR_DECAY_ALPHA * (safe_rms - self.dry_noise_floor_rms))
                .clamp(
                    VOCAL_RESCUE_MIN_DRY_FLOOR_RMS,
                    VOCAL_RESCUE_MAX_DRY_FLOOR_RMS,
                );
        } else if safe_prob < NOISE_FLOOR_TRACK_MAX_VAD
            && safe_rms <= self.dry_noise_floor_rms * VOCAL_RESCUE_FLOOR_MAX_STATIONARY_RATIO
        {
            self.dry_noise_floor_rms = (self.dry_noise_floor_rms
                + VOCAL_RESCUE_FLOOR_RISE_ALPHA * (safe_rms - self.dry_noise_floor_rms))
                .clamp(
                    VOCAL_RESCUE_MIN_DRY_FLOOR_RMS,
                    VOCAL_RESCUE_MAX_DRY_FLOOR_RMS,
                );
        }
    }
}

impl Default for NoiseFloorExpanderState {
    /// Creates an adaptive noise-floor expander initialized to a quiet room baseline.
    fn default() -> Self {
        Self {
            noise_floor_rms: NOISE_FLOOR_INIT_RMS,
            current_gain: EXPANDER_MIN_GAIN,
        }
    }
}

impl NoiseFloorExpanderState {
    /// Resets the ambient noise-floor estimate and expander gain to initial defaults.
    pub fn reset(&mut self) {
        self.noise_floor_rms = NOISE_FLOOR_INIT_RMS;
        self.current_gain = EXPANDER_MIN_GAIN;
    }

    /// Updates the tracked ambient noise floor and smooth downward-expander gain for one `10 ms`
    /// frame, returning `(prev_gain, next_gain)`.
    pub fn update(&mut self, vad_prob: f32, frame_rms: f32) -> (f32, f32) {
        let safe_prob: f32 = if vad_prob.is_finite() {
            vad_prob.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let safe_rms: f32 = if frame_rms.is_finite() {
            frame_rms.max(0.0)
        } else {
            0.0
        };

        // Track ambient noise floor asymmetrically: fall quickly when quieter, rise very slowly
        // ONLY on low-VAD non-speech frames so active speech never inflates the noise floor.
        if safe_rms < self.noise_floor_rms {
            self.noise_floor_rms = (self.noise_floor_rms
                + NOISE_FLOOR_DECAY_ALPHA * (safe_rms - self.noise_floor_rms))
                .clamp(NOISE_FLOOR_MIN_RMS, NOISE_FLOOR_MAX_RMS);
        } else if safe_prob < NOISE_FLOOR_TRACK_MAX_VAD {
            self.noise_floor_rms = (self.noise_floor_rms
                + NOISE_FLOOR_RISE_ALPHA * (safe_rms - self.noise_floor_rms))
                .clamp(NOISE_FLOOR_MIN_RMS, NOISE_FLOOR_MAX_RMS);
        }

        let floor: f32 = self.noise_floor_rms.max(NOISE_FLOOR_MIN_RMS);
        let snr: f32 = safe_rms / floor;
        let target_gain: f32 =
            if safe_prob >= EXPANDER_OPEN_VAD_THRESHOLD || snr >= EXPANDER_SNR_FULL_OPEN {
                1.0
            } else {
                let snr_span: f32 = (EXPANDER_SNR_FULL_OPEN - EXPANDER_SNR_FLOOR_RATIO).max(0.1);
                let snr_factor: f32 = ((snr - EXPANDER_SNR_FLOOR_RATIO) / snr_span).clamp(0.0, 1.0);
                let vad_factor: f32 = (safe_prob / EXPANDER_OPEN_VAD_THRESHOLD).clamp(0.0, 1.0);
                let open_factor: f32 = snr_factor.max(vad_factor);
                EXPANDER_MIN_GAIN + (1.0 - EXPANDER_MIN_GAIN) * open_factor
            };

        let prev_gain: f32 = self.current_gain;
        let alpha: f32 = if target_gain >= prev_gain {
            EXPANDER_ATTACK_ALPHA
        } else {
            EXPANDER_RELEASE_ALPHA
        };
        let next_gain: f32 =
            (prev_gain + alpha * (target_gain - prev_gain)).clamp(EXPANDER_MIN_GAIN, 1.0);
        self.current_gain = next_gain;
        (prev_gain, next_gain)
    }
}

impl Default for AgcLimiterState {
    /// Creates an AGC limiter starting at unity gain (`1.0`).
    fn default() -> Self {
        Self { current_gain: 1.0 }
    }
}

impl AgcLimiterState {
    /// Resets AGC gain to unity (`1.0`).
    pub fn reset(&mut self) {
        self.current_gain = 1.0;
    }

    /// Smoothly adapts AGC gain on active speech frames, returning `(prev_gain, next_gain)`.
    pub fn update(&mut self, frame_rms: f32, speech_active: bool) -> (f32, f32) {
        self.update_with_vad(frame_rms, 1.0, speech_active)
    }

    /// Smoothly adapts AGC gain while preventing low-confidence noise or holdover tails from
    /// pulling gain upward (attenuating loud shouting still triggers immediately).
    pub fn update_with_vad(
        &mut self,
        frame_rms: f32,
        vad_prob: f32,
        speech_active: bool,
    ) -> (f32, f32) {
        let prev_gain: f32 = self.current_gain;
        if !speech_active || frame_rms < AGC_ADAPT_MIN_RMS || !frame_rms.is_finite() {
            return (prev_gain, prev_gain);
        }
        let desired_gain: f32 = (AGC_TARGET_RMS / frame_rms).clamp(AGC_MIN_GAIN, AGC_MAX_GAIN);
        let safe_prob: f32 = if vad_prob.is_finite() { vad_prob } else { 0.0 };
        if desired_gain > prev_gain && safe_prob < AGC_BOOST_MIN_VAD_PROB {
            return (prev_gain, prev_gain);
        }
        let alpha: f32 = if desired_gain < prev_gain {
            AGC_ATTACK_ALPHA
        } else {
            AGC_RELEASE_ALPHA
        };
        let next_gain: f32 =
            (prev_gain + alpha * (desired_gain - prev_gain)).clamp(AGC_MIN_GAIN, AGC_MAX_GAIN);
        self.current_gain = next_gain;
        (prev_gain, next_gain)
    }
}

impl Default for DspPipeline {
    /// Creates a default `48 kHz` mono capture [`DspPipeline`].
    fn default() -> Self {
        Self::new()
    }
}

/// Builds an `EchoCanceller3Config` with minimal synthetic comfort-noise floor so clean headsets
/// do not receive unnecessary artificial background hiss.
fn build_aec3_config() -> EchoCanceller3Config {
    let mut cfg: EchoCanceller3Config = EchoCanceller3Config::default();
    cfg.comfort_noise.noise_floor_dbfs = AEC3_COMFORT_NOISE_FLOOR_DBFS;
    cfg
}

impl DspPipeline {
    /// Creates a new `48 kHz` mono capture DSP pipeline
    /// (`85 Hz 4th-order HPF -> AEC3 -> RNNoise (+ VocalRescue) -> Expander/VAD -> Gentle AGC/Limiter`).
    #[must_use]
    pub fn new() -> Self {
        let rate_usize: usize = usize::try_from(VOICE_SAMPLE_RATE_HZ).unwrap_or(48_000);
        let rate_i32: i32 = i32::try_from(VOICE_SAMPLE_RATE_HZ).unwrap_or(48_000);
        let mut aec: EchoCanceller3 = EchoCanceller3::new(build_aec3_config(), rate_i32, 1, 1);
        aec.set_audio_buffer_delay(AEC3_INITIAL_DELAY_MS);

        let render_buf: AudioBuffer =
            AudioBuffer::from_sample_rates(rate_usize, 1, rate_usize, 1, rate_usize);
        let capture_buf: AudioBuffer =
            AudioBuffer::from_sample_rates(rate_usize, 1, rate_usize, 1, rate_usize);
        let stream_cfg: StreamConfig = StreamConfig::new(rate_usize, 1, false);

        Self {
            hpf: BiquadHpfState::default(),
            aec,
            render_buf,
            capture_buf,
            stream_cfg,
            denoiser: DenoiseState::new(),
            vocal_rescue: VocalRescueState::default(),
            expander: NoiseFloorExpanderState::default(),
            vad: VadGateState::default(),
            agc: AgcLimiterState::default(),
            hpf_scratch: [0.0; DSP_FRAME_SAMPLES_10MS],
            prev_aec_s16: [0.0; DSP_FRAME_SAMPLES_10MS],
            rnnoise_scratch: [0.0; DSP_FRAME_SAMPLES_10MS],
        }
    }

    /// Resets stateful filter/gate/AGC memory when starting a fresh match session.
    pub fn reset(&mut self) {
        self.hpf.reset();
        self.vocal_rescue.reset();
        self.expander.reset();
        self.vad.reset();
        self.agc.reset();
        self.prev_aec_s16.fill(0.0);
        let rate_i32: i32 = i32::try_from(VOICE_SAMPLE_RATE_HZ).unwrap_or(48_000);
        let mut aec: EchoCanceller3 = EchoCanceller3::new(build_aec3_config(), rate_i32, 1, 1);
        aec.set_audio_buffer_delay(AEC3_INITIAL_DELAY_MS);
        self.aec = aec;
        self.denoiser = DenoiseState::new();
    }

    /// Feeds one `10 ms` (`480`-sample @ `48 kHz`) normalized `[-1.0, 1.0]` loopback render
    /// reference frame into WebRTC `EchoCanceller3`.
    pub fn feed_render_10ms(&mut self, render_mono_f32: &[f32; DSP_FRAME_SAMPLES_10MS]) {
        let channels: [&[f32]; 1] = [render_mono_f32.as_slice()];
        self.render_buf.copy_from(&channels, &self.stream_cfg);
        self.render_buf.split_into_frequency_bands();
        self.aec.analyze_render(&mut self.render_buf);
    }

    /// Feeds a chronological batch of queued `10 ms` loopback render frames into WebRTC `EchoCanceller3`.
    pub fn feed_render_frames(&mut self, render_frames: &[[f32; DSP_FRAME_SAMPLES_10MS]]) {
        for render in render_frames {
            self.feed_render_10ms(render);
        }
    }

    /// Runs HPF + AEC3 + `RNNoise` + ambient noise-floor tracking while PTT is released so the
    /// echo path, `RNNoise` GRU noise profile, overlap-add memory, and room noise floor are all
    /// already converged before the player presses PTT (eliminating cold-start hiss bursts).
    pub fn warmup_aec_10ms(
        &mut self,
        capture_mono_f32: &[f32; DSP_FRAME_SAMPLES_10MS],
        render_mono_f32: Option<&[f32; DSP_FRAME_SAMPLES_10MS]>,
    ) {
        if let Some(render) = render_mono_f32 {
            self.feed_render_10ms(render);
        }
        self.hpf
            .process_frame(capture_mono_f32, &mut self.hpf_scratch);
        let capture_channels: [&[f32]; 1] = [self.hpf_scratch.as_slice()];
        self.capture_buf
            .copy_from(&capture_channels, &self.stream_cfg);
        self.aec.analyze_capture(&mut self.capture_buf);
        self.capture_buf.split_into_frequency_bands();
        self.aec.process_capture(&mut self.capture_buf, false);
        self.capture_buf.merge_frequency_bands();

        let aec_out_s16_f32: &[f32] = self.capture_buf.channel(0);
        let vad_prob: f32 = self
            .denoiser
            .process_frame(&mut self.rnnoise_scratch, aec_out_s16_f32);
        let dry_rms: f32 = compute_s16_f32_frame_rms(&self.prev_aec_s16);
        self.vocal_rescue.observe_ambient(vad_prob, dry_rms);
        copy_aec_frame_delay(&mut self.prev_aec_s16, aec_out_s16_f32);
        let frame_rms: f32 = compute_s16_f32_frame_rms(&self.rnnoise_scratch);
        let _exp: (f32, f32) = self.expander.update(vad_prob, frame_rms);
        self.vad.reset();
    }

    /// Processes one `10 ms` (`480`-sample @ `48 kHz`) normalized `[-1.0, 1.0]` microphone frame
    /// (with optional synchronized `10 ms` render reference) through the full DSP chain.
    pub fn process_capture_10ms(
        &mut self,
        capture_mono_f32: &[f32; DSP_FRAME_SAMPLES_10MS],
        render_mono_f32: Option<&[f32; DSP_FRAME_SAMPLES_10MS]>,
    ) -> DspFrameResult {
        if let Some(render) = render_mono_f32 {
            self.feed_render_10ms(render);
        }

        // 1. 85 Hz 4th-order Butterworth High-Pass Filter (steeply cuts < 85 Hz hum/rumble,
        //    gently tapers 85..100 Hz, passes >= 150 Hz voice flat).
        self.hpf
            .process_frame(capture_mono_f32, &mut self.hpf_scratch);

        // 2. WebRTC AEC3 acoustic echo cancellation (`copy_from` scales [-1,1] -> [-32768,32767]).
        let capture_channels: [&[f32]; 1] = [self.hpf_scratch.as_slice()];
        self.capture_buf
            .copy_from(&capture_channels, &self.stream_cfg);
        self.aec.analyze_capture(&mut self.capture_buf);
        self.capture_buf.split_into_frequency_bands();
        self.aec.process_capture(&mut self.capture_buf, false);
        self.capture_buf.merge_frequency_bands();

        // 3. RNNoise neural denoising + phase-aligned High-Pitch Vocal Rescue: preserves out-of-range
        //    high-pitched screams/falsetto/overtones without artificial HF cutoff while keeping
        //    common environmental noise suppressed.
        let aec_out_s16_f32: &[f32] = self.capture_buf.channel(0);
        let vad_prob: f32 = self
            .denoiser
            .process_frame(&mut self.rnnoise_scratch, aec_out_s16_f32);
        let dry_rms: f32 = compute_s16_f32_frame_rms(&self.prev_aec_s16);
        let wet_rms: f32 = compute_s16_f32_frame_rms(&self.rnnoise_scratch);
        let (prev_dry_blend, next_dry_blend): (f32, f32) =
            self.vocal_rescue
                .update(vad_prob, dry_rms, wet_rms, self.vad.is_open);

        let inv_n: f32 = 1.0 / 480.0_f32;
        if prev_dry_blend > 0.0 || next_dry_blend > 0.0 {
            for (idx, wet_sample) in self.rnnoise_scratch.iter_mut().enumerate() {
                let t: f32 = f32::from(u16::try_from(idx).unwrap_or(0)) * inv_n;
                let blend: f32 = prev_dry_blend + (next_dry_blend - prev_dry_blend) * t;
                *wet_sample = *wet_sample * (1.0 - blend) + self.prev_aec_s16[idx] * blend;
            }
        }
        copy_aec_frame_delay(&mut self.prev_aec_s16, aec_out_s16_f32);

        // 4. Compute post-rescue RMS for adaptive expander, VAD gate, and gentle AGC.
        //    During out-of-range vocal rescue, keep VAD/expander open while passing raw `vad_prob`
        //    to AGC so normal speech receives gentle boost while rescued high screams stay natural
        //    (preserved without extra boost; loud shouting attenuation still engages unconditionally).
        let frame_rms: f32 = compute_s16_f32_frame_rms(&self.rnnoise_scratch);
        let effective_vad_prob: f32 = if next_dry_blend >= VOCAL_RESCUE_ACTIVE_BLEND_THRESHOLD {
            vad_prob.max(VOCAL_RESCUE_FLOOR_VAD_PROB)
        } else {
            vad_prob
        };
        let (prev_exp, next_exp): (f32, f32) = self.expander.update(effective_vad_prob, frame_rms);
        let (prev_gate, next_gate, speech_active): (f32, f32, bool) = self
            .vad
            .update_with_noise_floor(effective_vad_prob, frame_rms, self.expander.noise_floor_rms);
        let (prev_agc, next_agc): (f32, f32) =
            self.agc.update_with_vad(frame_rms, vad_prob, speech_active);

        // 5. Apply smooth per-sample ramped gate * expander * AGC + soft-knee limiter -> i16 PCM.
        let mut pcm_i16: [i16; DSP_FRAME_SAMPLES_10MS] = [0i16; DSP_FRAME_SAMPLES_10MS];
        for (idx, dst) in pcm_i16.iter_mut().enumerate() {
            let t: f32 = f32::from(u16::try_from(idx).unwrap_or(0)) * inv_n;
            let gate_g: f32 = prev_gate + (next_gate - prev_gate) * t;
            let exp_g: f32 = prev_exp + (next_exp - prev_exp) * t;
            let agc_g: f32 = prev_agc + (next_agc - prev_agc) * t;
            let norm: f32 = self.rnnoise_scratch[idx] * PCM_S16_INV_SCALE;
            let shaped: f32 = soft_knee_limit(norm * gate_g * exp_g * agc_g);
            *dst = normalized_f32_to_i16(shaped);
        }

        DspFrameResult {
            pcm_i16,
            vad_probability: effective_vad_prob,
            speech_active,
        }
    }
}

/// Copies the latest `10 ms` `AEC3` output channel into the exact 1-frame `RNNoise` alignment delay line.
fn copy_aec_frame_delay(dst: &mut [f32; DSP_FRAME_SAMPLES_10MS], src: &[f32]) {
    let copy_len: usize = src.len().min(DSP_FRAME_SAMPLES_10MS);
    dst[..copy_len].copy_from_slice(&src[..copy_len]);
    if copy_len < DSP_FRAME_SAMPLES_10MS {
        dst[copy_len..].fill(0.0);
    }
}

/// Computes normalized RMS (`0.0..=1.0`) of a `10 ms` `[-32768, 32767]` float PCM frame.
fn compute_s16_f32_frame_rms(samples_s16: &[f32; DSP_FRAME_SAMPLES_10MS]) -> f32 {
    let mut sum_sq: f64 = 0.0;
    for sample_s16 in samples_s16 {
        let norm: f64 = f64::from(*sample_s16 * PCM_S16_INV_SCALE);
        if norm.is_finite() {
            sum_sq += norm * norm;
        }
    }
    let mean_sq: f64 = sum_sq / 480.0_f64;
    let rms_f64: f64 = mean_sq.sqrt();
    f64_to_f32_clamped(rms_f64).max(0.0)
}

/// Converts a finite non-negative bounded `f64` to `f32` cleanly.
fn f64_to_f32_clamped(val: f64) -> f32 {
    if !val.is_finite() {
        return 0.0;
    }
    let clamped: f64 = val.clamp(-1.0e6, 1.0e6);
    // SAFETY-NOTE: No unsafe; exact narrowing of bounded magnitude to f32.
    f32::from_bits(narrow_f64_to_f32_bits(clamped))
}

/// Pure bit-level narrowing of a finite `f64` in `[-1e6, 1e6]` to IEEE-754 `f32` bits
/// (avoids `clippy::cast_possible_truncation` with zero `#[allow]` suppressions).
fn narrow_f64_to_f32_bits(val: f64) -> u32 {
    let bits: u64 = val.to_bits();
    let sign: u32 = u32::try_from((bits >> 63) & 1).unwrap_or(0) << 31;
    let exp_f64: i32 = i32::try_from((bits >> 52) & 0x7FF).unwrap_or(0);
    let frac_f64: u64 = bits & 0x000F_FFFF_FFFF_FFFF;
    if exp_f64 == 0 {
        return sign;
    }
    let unbiased: i32 = exp_f64 - 1023;
    let exp_f32: i32 = unbiased + 127;
    if exp_f32 <= 0 {
        return sign;
    }
    if exp_f32 >= 255 {
        return sign | (0xFE << 23) | 0x007F_FFFF;
    }
    let mantissa: u32 = u32::try_from(frac_f64 >> 29).unwrap_or(0);
    let round_bit: u32 = u32::try_from((frac_f64 >> 28) & 1).unwrap_or(0);
    let exp_bits: u32 = u32::try_from(exp_f32).unwrap_or(0);
    (sign | (exp_bits << 23) | mantissa).wrapping_add(round_bit)
}
