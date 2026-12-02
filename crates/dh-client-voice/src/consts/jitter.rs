/// Duration of one Opus voice frame in milliseconds (`20 ms` = `960` samples @ `48 kHz`).
pub const JITTER_FRAME_DURATION_MS: u32 = 20;

/// Duration of one Opus voice frame in microseconds (`20_000 µs` = `20 ms`).
pub const JITTER_FRAME_DURATION_US: u64 = 20_000;

/// Minimum adaptive jitter buffer target depth in frames (`3` frames = `60 ms`, absorbs 30 Hz
/// dedicated server tick quantization plus UE4 audio-thread pre-roll).
pub const JITTER_MIN_TARGET_FRAMES: usize = 3;

/// Initial adaptive jitter buffer target depth in frames (`4` frames = `80 ms`: `2` frames
/// primed into `USoundWaveProcedural` + `2` frames retained in the reorder/FEC queue).
pub const JITTER_INITIAL_TARGET_FRAMES: usize = 4;

/// Maximum adaptive jitter buffer target depth in frames (`8` frames = `160 ms`).
pub const JITTER_MAX_TARGET_FRAMES: usize = 8;

/// Number of `20 ms` frames primed into `USoundWaveProcedural` on talkspurt start (`2` = `40 ms`)
/// so UE4's asynchronous audio render thread never hits `0` bytes between `FEngineLoop::Tick` frames.
pub const JITTER_TALKSPURT_PRIME_FRAMES: usize = 2;

/// Hard maximum number of buffered frames per speaker (`16` frames = `320 ms`) before dropping
/// oldest packets to prevent unbounded latency buildup.
pub const JITTER_MAX_BUFFERED_FRAMES: usize = 16;

/// Maximum consecutive Opus PLC frames synthesized before cleanly ending the talkspurt (`100 ms`).
pub const JITTER_MAX_PLC_FRAMES: u32 = 5;

/// Per-frame PLC attenuation factors (`[1.0, 0.85, 0.65, 0.40, 0.20]`) for smooth fade-out on burst loss.
pub const JITTER_PLC_FADE_GAINS: [f32; 5] = [1.0, 0.85, 0.65, 0.40, 0.20];

/// Maximum number of `20 ms` playout frames delivered for one speaker in a single game-thread tick
/// (`5` frames = `100 ms` playout burst cap after frame hitches).
pub const JITTER_MAX_PLAYOUT_FRAMES_PER_TICK: usize = 5;

/// Maximum elapsed tick delta (milliseconds) credited to the playout accumulator per frame (`100 ms`).
pub const JITTER_MAX_TICK_DELTA_MS: u64 = 100;

/// Maximum elapsed tick delta (microseconds) credited to the playout accumulator per frame (`100 ms`).
pub const JITTER_MAX_TICK_DELTA_US: u64 = 100_000;

/// Number of consecutive clean hits (`75` = `1.5 s`) before the adaptive jitter target is allowed
/// to shrink by 1 frame.
pub const JITTER_SHRINK_STABLE_FRAMES: u32 = 75;

/// Maximum sequence jump (in frames) treated as forward/reordered rather than a reset (`250` = `5 s`).
pub const JITTER_MAX_REORDER_WINDOW: i16 = 250;

/// Maximum simultaneous remote speaker jitter buffers retained in memory.
pub const JITTER_MAX_SPEAKERS: usize = 64;
