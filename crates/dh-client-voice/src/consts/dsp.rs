/// Voice engine internal sample rate in Hz (`48 kHz` matching UE4 `USoundWaveProcedural`,
/// `libopus` fullband, WebRTC `aec3`, and `nnnoiseless` `RNNoise`).
pub const VOICE_SAMPLE_RATE_HZ: u32 = 48_000;

/// Sample count for a single `10 ms` DSP processing frame at `48 kHz` mono (`480` samples).
pub const DSP_FRAME_SAMPLES_10MS: usize = 480;

/// Sample count for a single `20 ms` Opus packet frame at `48 kHz` mono (`960` samples).
pub const OPUS_FRAME_SAMPLES_20MS: usize = 960;

/// Full-scale signed 16-bit PCM amplitude used to convert between normalized `[-1.0, 1.0]`
/// float PCM and WebRTC/RNNoise `[-32768.0, 32767.0]` float PCM.
pub const PCM_S16_SCALE: f32 = 32_768.0;

/// Inverse of [`PCM_S16_SCALE`] (`1.0 / 32768.0`).
pub const PCM_S16_INV_SCALE: f32 = 1.0 / PCM_S16_SCALE;

/// Stage-1 (`Q = 0.5412`) feedforward coefficient `b0` of the 4th-order `85 Hz` Butterworth HPF
/// (`Fs = 48 kHz`, `24 dB/oct`: `-18.5 dB` @ `50 Hz`, `-12.4 dB` @ `60 Hz`, `-3.0 dB` @ `85 Hz`,
/// gentle `-2.1..-1.05 dB` across `90..100 Hz`, flat `0.00 dB` from `150 Hz` upward).
pub const HPF_85HZ_S1_B0: f64 = 0.989_794_645_229_837;
/// Stage-1 feedforward coefficient `b1` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S1_B1: f64 = -1.979_589_290_459_675;
/// Stage-1 feedforward coefficient `b2` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S1_B2: f64 = 0.989_794_645_229_837;
/// Stage-1 feedback coefficient `a1` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S1_A1: f64 = -1.979_528_021_687_3;
/// Stage-1 feedback coefficient `a2` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S1_A2: f64 = 0.979_650_559_232_049;

/// Stage-2 (`Q = 1.3066`) feedforward coefficient `b0` of the 4th-order `85 Hz` Butterworth HPF.
pub const HPF_85HZ_S2_B0: f64 = 0.995_729_404_779_378;
/// Stage-2 feedforward coefficient `b1` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S2_B1: f64 = -1.991_458_809_558_756;
/// Stage-2 feedforward coefficient `b2` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S2_B2: f64 = 0.995_729_404_779_378;
/// Stage-2 feedback coefficient `a1` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S2_A1: f64 = -1.991_397_173_421_864;
/// Stage-2 feedback coefficient `a2` of the 4th-order `85 Hz` Butterworth HPF (`Fs = 48 kHz`).
pub const HPF_85HZ_S2_A2: f64 = 0.991_520_445_695_647;

/// Initial AEC3 audio buffer delay estimate in milliseconds (Windows WASAPI shared-mode typical).
pub const AEC3_INITIAL_DELAY_MS: i32 = 40;

/// Minimum `AEC3` comfort-noise floor in dBFS (`-200 dBFS` prevents synthetic noise injection when
/// the microphone is clean or headset isolation produces zero real echo).
pub const AEC3_COMFORT_NOISE_FLOOR_DBFS: f32 = -200.0;

/// Minimum `RNNoise` speech probability (`0.0..=1.0`) required alongside [`VAD_MIN_RMS_THRESHOLD`]
/// to open the VAD noise gate on soft/normal speech.
pub const VAD_OPEN_PROB_THRESHOLD: f32 = 0.30;

/// Minimum post-RNNoise normalized RMS required alongside VAD probability to avoid opening on
/// digital zero/near-zero floor noise (`~ -55 dBFS`).
pub const VAD_MIN_RMS_THRESHOLD: f32 = 0.0018;

/// Base post-RNNoise normalized RMS energy bypass threshold (`~ -42 dBFS`).
///
/// Combined dynamically with `noise_floor_rms * VAD_ENERGY_BYPASS_SNR_RATIO` so stationary mic
/// hiss never falsely opens the gate, while loud whispered or non-English speech well above the
/// room's noise floor still opens cleanly even if `RNNoise` under-scores VAD probability.
pub const VAD_ENERGY_BYPASS_RMS_THRESHOLD: f32 = 0.008;

/// Minimum SNR ratio above the tracked ambient noise floor (`+10.9 dB`) required for the low-VAD
/// energy bypass to open the gate.
pub const VAD_ENERGY_BYPASS_SNR_RATIO: f32 = 3.5;

/// Number of `10 ms` frames the VAD gate remains open after speech ends (`180 ms` holdover —
/// preserves natural word endings without leaving a long open-hiss tail between sentences).
pub const VAD_HOLDOVER_FRAMES: u32 = 18;

/// Per-frame (`10 ms`) exponential attack coefficient when opening the VAD gate (fast, ~15 ms).
pub const VAD_GATE_ATTACK_ALPHA: f32 = 0.65;

/// Per-frame (`10 ms`) exponential release coefficient when closing the VAD gate (smooth, ~60 ms).
pub const VAD_GATE_RELEASE_ALPHA: f32 = 0.22;

/// Residual gate gain below which the frame is treated as completely gated/silent.
pub const VAD_GATE_SILENCE_EPSILON: f32 = 0.005;

/// Initial ambient post-RNNoise RMS floor estimate prior to room convergence (`~ -56 dBFS`).
pub const NOISE_FLOOR_INIT_RMS: f32 = 0.0015;

/// Lower clamp on the tracked ambient noise floor (`~ -68 dBFS`).
pub const NOISE_FLOOR_MIN_RMS: f32 = 0.0004;

/// Upper clamp on the tracked ambient noise floor (`~ -36.5 dBFS`) so extreme environments never
/// lock out normal conversational speech.
pub const NOISE_FLOOR_MAX_RMS: f32 = 0.015;

/// Fast downward adaptation coefficient (`10 ms` frame) when the room becomes quieter.
pub const NOISE_FLOOR_DECAY_ALPHA: f32 = 0.12;

/// Slow upward adaptation coefficient (`10 ms` frame) applied ONLY on low-VAD non-speech frames.
pub const NOISE_FLOOR_RISE_ALPHA: f32 = 0.015;

/// Maximum `RNNoise` VAD probability permitted to raise the ambient noise-floor tracker.
pub const NOISE_FLOOR_TRACK_MAX_VAD: f32 = 0.15;

/// Floor linear gain of the smooth downward expander during quiet inter-word pauses (`-18.4 dB`).
pub const EXPANDER_MIN_GAIN: f32 = 0.12;

/// `RNNoise` speech probability at or above which the downward expander opens transparently to `1.0`.
pub const EXPANDER_OPEN_VAD_THRESHOLD: f32 = 0.35;

/// SNR ratio above the tracked noise floor (`+9.5 dB`) at which the expander opens fully to `1.0`.
pub const EXPANDER_SNR_FULL_OPEN: f32 = 3.0;

/// SNR ratio at or below which low-VAD frames attenuate down toward [`EXPANDER_MIN_GAIN`].
pub const EXPANDER_SNR_FLOOR_RATIO: f32 = 1.2;

/// Fast per-frame (`10 ms`) opening coefficient for the downward expander (crisp consonant onsets).
pub const EXPANDER_ATTACK_ALPHA: f32 = 0.70;

/// Smooth per-frame (`10 ms`) closing coefficient for the downward expander (gentle hiss tuck-down).
pub const EXPANDER_RELEASE_ALPHA: f32 = 0.20;

/// Initial pre-`RNNoise` ambient room noise-floor RMS estimate (`~ -54 dBFS`).
pub const VOCAL_RESCUE_INIT_DRY_FLOOR_RMS: f32 = 0.002;

/// Lower clamp on the tracked pre-`RNNoise` ambient noise floor (`~ -66 dBFS`).
pub const VOCAL_RESCUE_MIN_DRY_FLOOR_RMS: f32 = 0.0005;

/// Upper clamp on the tracked pre-`RNNoise` ambient noise floor (`~ -32 dBFS`).
pub const VOCAL_RESCUE_MAX_DRY_FLOOR_RMS: f32 = 0.025;

/// Downward tracking rate (`10 ms` frame) for the pre-`RNNoise` ambient floor.
pub const VOCAL_RESCUE_FLOOR_DECAY_ALPHA: f32 = 0.12;

/// Slow upward tracking rate (`10 ms` frame) for stationary pre-`RNNoise` ambient noise.
pub const VOCAL_RESCUE_FLOOR_RISE_ALPHA: f32 = 0.015;

/// Maximum ratio above `dry_noise_floor_rms` treated as stationary ambient noise (`2.5x`) so a
/// misclassified loud scream (`vad_prob ≈ 0`) can never inflate the dry noise floor.
pub const VOCAL_RESCUE_FLOOR_MAX_STATIONARY_RATIO: f32 = 2.5;

/// Minimum pre-`RNNoise` RMS (`~ -32 dBFS`) required before vocal rescue can engage.
pub const VOCAL_RESCUE_MIN_DRY_RMS: f32 = 0.025;

/// Minimum SNR ratio above pre-`RNNoise` ambient noise (`5.0x` = `+14 dB`) required for vocal
/// rescue, ensuring ambient room/fan noise never leaks through.
pub const VOCAL_RESCUE_MIN_SNR: f32 = 5.0;

/// Wet/dry RMS ratio (`0.72`, i.e., `RNNoise` attenuating a loud vocal by `> 2.8 dB`) below which
/// phase-aligned dry vocal rescue engages to preserve high-pitched screams, falsetto, and laughs.
pub const VOCAL_RESCUE_SUPPRESSION_RATIO: f32 = 0.72;

/// Consecutive qualifying frames (`20 ms`) required to trigger vocal rescue from silence, rejecting
/// isolated `10 ms` mechanical keyboard/mouse clicks while opening instantly during active speech.
pub const VOCAL_RESCUE_CONFIRM_FRAMES: u32 = 2;

/// Maximum phase-aligned dry (`HPF + AEC3`) blend weight (`85%`) when `RNNoise` completely crushes
/// a sustained high-pitched scream or falsetto tone.
pub const VOCAL_RESCUE_MAX_DRY_BLEND: f32 = 0.85;

/// Fast per-frame (`10 ms`) engagement alpha for vocal rescue (~15 ms smooth blend-in).
pub const VOCAL_RESCUE_ATTACK_ALPHA: f32 = 0.60;

/// Smooth per-frame (`10 ms`) release alpha returning cleanly to 100% `RNNoise` (~60 ms).
pub const VOCAL_RESCUE_RELEASE_ALPHA: f32 = 0.18;

/// Dry-blend threshold above which downstream VAD/expander treat the frame as confirmed voice.
pub const VOCAL_RESCUE_ACTIVE_BLEND_THRESHOLD: f32 = 0.12;

/// Residual vocal-rescue dry blend below which the weight flushes cleanly to `0.0`.
pub const VOCAL_RESCUE_BLEND_SILENCE_EPSILON: f32 = 0.005;

/// Effective VAD probability floor supplied to the VAD gate and expander while vocal rescue is active.
pub const VOCAL_RESCUE_FLOOR_VAD_PROB: f32 = 0.65;

/// Target normalized speech RMS level for smooth AGC (`~ -20.5 dBFS`, natural punch for both
/// conversational voice and expressive high-pitched yells without lifting background hiss).
pub const AGC_TARGET_RMS: f32 = 0.095;

/// Minimum AGC gain multiplier (`-10.5 dB`, tames extreme shouting cleanly without squashing dynamics).
pub const AGC_MIN_GAIN: f32 = 0.30;

/// Maximum AGC gain multiplier (`+5.1 dB`, gently lifts quiet mics for in-game audibility without
/// amplifying speech-correlated hiss/sibilance underneath active vocals).
pub const AGC_MAX_GAIN: f32 = 1.8;

/// Minimum RMS above which AGC adapts gain (`~ -36.5 dBFS`, allows quiet mics to engage gently
/// while still ignoring breaths and noise tails).
pub const AGC_ADAPT_MIN_RMS: f32 = 0.015;

/// Minimum `RNNoise` speech probability required before AGC is allowed to *increase* gain
/// (loud shouting attenuation still triggers unconditionally).
pub const AGC_BOOST_MIN_VAD_PROB: f32 = 0.45;

/// Smooth AGC gain decrease coefficient (`10 ms` frame, responsive shout control without harsh pumping).
pub const AGC_ATTACK_ALPHA: f32 = 0.25;

/// Smooth AGC gain increase coefficient (`10 ms` frame, gentle leveling without noise pumping).
pub const AGC_RELEASE_ALPHA: f32 = 0.025;

/// Soft-knee limiter onset threshold (normalized amplitude `~ -1.4 dBFS`).
pub const LIMITER_KNEE_THRESHOLD: f32 = 0.85;

/// Soft-knee limiter hard ceiling (normalized amplitude `~ -0.18 dBFS`).
pub const LIMITER_CEILING: f32 = 0.98;

/// Lower dBFS floor mapped to `0.0` on Dread Hunger's HUD microphone volume meter.
pub const ENERGY_FLOOR_DBFS: f32 = -52.0;

/// Upper dBFS ceiling mapped to `1.0` on Dread Hunger's HUD microphone volume meter.
pub const ENERGY_CEIL_DBFS: f32 = -8.0;

/// Minimum linear RMS considered above digital silence before taking `20 * log10(rms)`.
pub const ENERGY_RMS_EPSILON: f32 = 1.0e-5;

/// Residual meter energy threshold flushed cleanly to `0.0`.
pub const ENERGY_SILENCE_EPSILON: f32 = 0.002;

/// Fast attack smoothing factor (`10 ms` frame) for the local microphone HUD volume meter.
pub const LOCAL_ENERGY_ATTACK_ALPHA: f32 = 0.65;

/// Smooth release decay factor (`10 ms` frame) for the local microphone HUD volume meter.
pub const LOCAL_ENERGY_RELEASE_ALPHA: f32 = 0.14;

/// Maximum staleness window in milliseconds over which local microphone meter energy decays to `0.0`.
pub const LOCAL_ENERGY_STALE_WINDOW_MS: u64 = 250;

/// Fast attack smoothing factor (`20 ms` frame) for remote speaker HUD volume meters.
pub const REMOTE_ENERGY_ATTACK_ALPHA: f32 = 0.70;

/// Smooth release decay factor (`20 ms` frame) for remote speaker HUD volume meters.
pub const REMOTE_ENERGY_RELEASE_ALPHA: f32 = 0.25;
