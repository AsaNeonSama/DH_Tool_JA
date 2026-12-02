use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[cfg(windows)]
use windows::Win32::Foundation::HANDLE;
#[cfg(windows)]
use windows::Win32::Media::Audio::{IMMDevice, WAVEFORMATEX};

use crate::consts::dsp::DSP_FRAME_SAMPLES_10MS;

/// Sample representation parsed from a Windows WASAPI `WAVEFORMATEX` / `WAVEFORMATEXTENSIBLE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WasapiSampleFormat {
    /// 32-bit IEEE floating-point samples in `[-1.0, 1.0]`.
    Float32,
    /// 16-bit signed little-endian PCM.
    Int16,
    /// 24-bit signed little-endian PCM (packed 3 bytes or 4-byte container).
    Int24 { container_bytes: usize },
    /// 32-bit signed little-endian PCM.
    Int32,
}

/// Parsed audio stream format negotiated with a WASAPI `IAudioClient`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WasapiStreamFormat {
    /// Negotiated stream sample rate in Hz (`8_000..=384_000`).
    pub sample_rate: u32,
    /// Number of interleaved audio channels (`1..=16`).
    pub channels: u16,
    /// Byte stride per interleaved multi-channel audio frame.
    pub block_align: u16,
    /// Decoded per-channel sample encoding.
    pub sample_format: WasapiSampleFormat,
}

/// Sample-rate converter for non-48 kHz WASAPI endpoints (zero-copy bypass at 48 kHz;
/// 4-point Catmull-Rom cubic interpolation with 2nd-order Butterworth anti-aliasing low-pass
/// pre-filtering when downsampling).
#[derive(Debug, Clone)]
pub struct LinearResampler {
    /// Input stream sample rate in Hz.
    pub(crate) src_rate: u32,
    /// Target output sample rate in Hz (`48_000`).
    pub(crate) dst_rate: u32,
    /// Current fractional sample phase inside `[0.0, 1.0)`.
    pub(crate) frac_pos: f64,
    /// Four-point sliding history `[s0, s1, s2, s3]` for Catmull-Rom cubic interpolation (`s1..s2`).
    pub(crate) history: [f32; 4],
    /// Whether `history` has been primed from at least one input sample.
    pub(crate) has_prev: bool,
    /// Whether the downsampling anti-aliasing Butterworth low-pass filter is active (`src_rate > dst_rate`).
    pub(crate) use_lpf: bool,
    /// Biquad low-pass feedforward coefficients `(b0, b1, b2)`.
    pub(crate) lpf_b: [f64; 3],
    /// Biquad low-pass feedback coefficients `(a1, a2)`.
    pub(crate) lpf_a: [f64; 2],
    /// Biquad low-pass Direct Form II Transposed delay registers `(z1, z2)`.
    pub(crate) lpf_z: [f64; 2],
}

/// Bounded ring buffer transferring `10 ms` (`480`-sample @ `48 kHz` mono) render-reference
/// frames from the WASAPI loopback thread to the capture/DSP thread.
#[derive(Debug)]
pub struct RenderReferenceRing {
    /// Synchronized FIFO queue of `10 ms` loopback render reference frames.
    pub(crate) frames: Mutex<VecDeque<[f32; DSP_FRAME_SAMPLES_10MS]>>,
    /// Maximum number of buffered `10 ms` frames before dropping the oldest entry.
    pub(crate) capacity: usize,
}

/// Per-frame mutable callback executing exclusively on the WASAPI capture thread (requires neither
/// `Send` nor `Sync` so non-`Send` DSP objects like `EchoCanceller3` stay thread-local with zero locking).
pub type CaptureFrameHandler =
    Box<dyn FnMut(&[f32; DSP_FRAME_SAMPLES_10MS], &[[f32; DSP_FRAME_SAMPLES_10MS]])>;

/// `Send` factory moved once into the WASAPI capture thread to construct the thread-local
/// [`CaptureFrameHandler`] (e.g., `DspPipeline` + `OpusEncoder`).
pub type CaptureFrameFactory = Box<dyn FnOnce() -> CaptureFrameHandler + Send>;

/// Running handle owning the WASAPI capture and loopback background threads.
///
/// Calling [`WasapiSession::stop`] (or dropping) signals both threads to exit and releases
/// both WASAPI audio devices cleanly so Lobby EOS voice has zero contention.
pub struct WasapiSession {
    /// Shared cooperative stop flag polled by both WASAPI worker threads.
    pub(crate) stop_flag: Arc<AtomicBool>,
    /// Raw Win32 manual-reset event handle waking blocked worker waits on shutdown.
    #[cfg(windows)]
    pub(crate) stop_event_raw: usize,
    /// Join handle for the event-driven microphone capture worker thread.
    pub(crate) capture_thread: Option<JoinHandle<()>>,
    /// Join handle for the loopback render-reference worker thread.
    pub(crate) loopback_thread: Option<JoinHandle<()>>,
}

/// RAII guard balancing `CoInitializeEx(COINIT_MULTITHREADED)` on a WASAPI worker thread.
#[cfg(windows)]
pub(crate) struct ComInitGuard {
    /// Whether `CoUninitialize` must be called on drop (`S_OK` / `S_FALSE` only).
    pub(crate) should_uninit: bool,
}

/// RAII guard freeing a `WAVEFORMATEX*` allocated by `IAudioClient::GetMixFormat`.
#[cfg(windows)]
pub(crate) struct CoTaskMemWaveFormatGuard {
    /// COM task-memory pointer freed via `CoTaskMemFree` on drop.
    pub(crate) ptr: *mut WAVEFORMATEX,
}

/// In-game selected capture microphone preference queried from Dread Hunger's `IVoiceChatUser`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreferredCaptureDevice {
    /// Platform `MMDevice` endpoint ID (`FVoiceChatDeviceInfo::Id`), if configured.
    pub device_id: String,
    /// Human-readable friendly device name (`FVoiceChatDeviceInfo::DisplayName`), if configured.
    pub display_name: String,
}

/// Active WASAPI capture initialization mode negotiated with the audio driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureInitMode {
    /// Shared-mode `EVENTCALLBACK` with `hnsBufferDuration = 0` (native driver-aligned period).
    EventDrivenDefaultBuffer,
    /// Shared-mode `EVENTCALLBACK` with explicit `40 ms` buffer duration.
    EventDrivenExplicitBuffer,
    /// Shared-mode timer-polled fallback (`flags = 0`, `10 ms` poll) for drivers rejecting `EVENTCALLBACK`.
    PollingFallback,
}

/// Resolved Windows capture endpoint together with selection provenance for diagnostics.
#[cfg(windows)]
pub(crate) struct SelectedCaptureDevice {
    /// Activated `IMMDevice` handle for the chosen microphone.
    pub(crate) device: IMMDevice,
    /// Selection tier (`in-game-id`, `in-game-name-exact`, `in-game-name-partial`, `default-console`, `default-communications`).
    pub(crate) source: &'static str,
    /// Windows `PKEY_Device_FriendlyName` (if readable).
    pub(crate) friendly_name: String,
}

/// RAII guard owning a Win32 event `HANDLE` created via `CreateEventW`.
#[cfg(windows)]
pub(crate) struct OwnedEventHandle(pub(crate) HANDLE);
