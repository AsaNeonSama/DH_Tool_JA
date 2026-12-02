use std::collections::VecDeque;

/// Single received Opus voice frame queued inside a per-speaker adaptive jitter buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferedVoicePacket {
    /// Wrapping 16-bit sequence number from `DHV2` header.
    pub seq: u16,
    /// `DHV2` flags byte (`bit0 = END_OF_TALKSPURT`, `bit1 = HAS_FEC`).
    pub flags: u8,
    /// Raw Opus encoded bytes (`<= 512` bytes).
    pub payload: Vec<u8>,
}

/// Playout instruction emitted by [`SpeakerJitterBuffer::pop_playout_action`] every `20 ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayoutAction {
    /// Decode the next in-order Opus frame normally (`decode_fec = false`).
    DecodeFrame { payload: Vec<u8> },
    /// Recover a single lost packet via In-Band FEC from the immediately following packet (`decode_fec = true`).
    DecodeFec { next_payload: Vec<u8> },
    /// Synthesize Packet Loss Concealment (`packet = None`) with fade-out index `1..=3`.
    Plc { loss_streak: u32 },
    /// No active audio for this speaker right now (stay silent).
    Silence,
}

/// Diagnostic counters for a speaker's adaptive jitter buffer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JitterStats {
    /// Total voice packets received for this speaker.
    pub received_packets: u64,
    /// Total in-order voice frames played out normally.
    pub played_frames: u64,
    /// Total missing frames recovered via Opus 1-packet In-Band FEC.
    pub fec_recoveries: u64,
    /// Total missing frames synthesized via bounded Opus PLC.
    pub plc_frames: u64,
    /// Total packets dropped for arriving behind `next_seq` or duplicating a queued `seq`.
    pub late_or_duplicate_drops: u64,
    /// Total oldest packets dropped to enforce `JITTER_MAX_BUFFERED_FRAMES`.
    pub overflow_drops: u64,
}

/// Per-speaker adaptive jitter buffer (`60 ms..=160 ms`) with sequence-wrap handling,
/// 1-packet Opus In-Band FEC lookahead, mid-talkspurt expand, and bounded `<= 5`-frame PLC fade-out.
#[derive(Debug, Clone)]
pub struct SpeakerJitterBuffer {
    /// Reorder queue sorted by ascending wrapping 16-bit sequence number.
    pub(crate) packets: VecDeque<BufferedVoicePacket>,
    /// Whether this speaker is currently playing out an active talkspurt.
    pub(crate) in_talkspurt: bool,
    /// Next expected 16-bit sequence number to emit during an active talkspurt.
    pub(crate) next_seq: u16,
    /// Current adaptive pre-roll target depth in `20 ms` frames (`3..=8`).
    pub(crate) target_frames: usize,
    /// Consecutive missing frames handled by FEC/PLC within the current gap.
    pub(crate) consecutive_loss: u32,
    /// Whether an empty-queue PLC frame already held `next_seq` once during this gap to widen the buffer.
    pub(crate) expanded_this_gap: bool,
    /// Consecutive clean in-order hits accumulated toward shrinking `target_frames`.
    pub(crate) stable_hits: u32,
    /// Exponentially weighted moving average of transit-time jitter in milliseconds.
    pub(crate) jitter_ms_ewma: f32,
    /// Monotonic arrival timestamp (ms) of the most recent packet used for jitter estimation.
    pub(crate) last_arrival_ms: Option<u64>,
    /// Sequence number of the most recent packet used for jitter estimation.
    pub(crate) last_arrival_seq: Option<u16>,
    /// Cumulative diagnostic counters for this jitter buffer.
    pub(crate) stats: JitterStats,
}
