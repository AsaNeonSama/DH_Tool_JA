pub mod format;
pub mod workers;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::Arc;
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows::Win32::System::Threading::{CreateEventW, SetEvent};

#[cfg(windows)]
use crate::consts::wasapi::WASAPI_RENDER_RING_CAPACITY_FRAMES;
use crate::consts::wasapi::{
    HRESULT_AUDCLNT_E_DEVICE_INVALIDATED, HRESULT_AUDCLNT_E_RESOURCES_INVALIDATED,
    HRESULT_AUDCLNT_E_SERVICE_NOT_RUNNING,
};
use crate::logger::log_line;
pub use crate::structs::wasapi::{
    CaptureFrameFactory, CaptureFrameHandler, CaptureInitMode, LinearResampler,
    PreferredCaptureDevice, RenderReferenceRing, WasapiSampleFormat, WasapiSession,
    WasapiStreamFormat,
};
pub use format::decode_interleaved_to_mono_f32;
#[cfg(windows)]
use workers::{run_capture_worker, run_loopback_worker};

/// Shared in-game preferred capture microphone queried from UE4 on the Game Thread.
static PREFERRED_CAPTURE_DEVICE: OnceLock<Mutex<PreferredCaptureDevice>> = OnceLock::new();
/// Monotonic generation bumped whenever [`PREFERRED_CAPTURE_DEVICE`] changes so the WASAPI
/// capture worker switches microphones immediately without waiting for hot-plug invalidation.
static PREFERRED_CAPTURE_DEVICE_GEN: AtomicU64 = AtomicU64::new(0);

/// Returns the mutex storing Dread Hunger's in-game preferred microphone.
fn preferred_capture_device_lock() -> &'static Mutex<PreferredCaptureDevice> {
    PREFERRED_CAPTURE_DEVICE.get_or_init(|| Mutex::new(PreferredCaptureDevice::default()))
}

/// Normalizes a raw device preference string, trimming whitespace and clearing `"Default"` placeholders.
#[must_use]
pub fn normalize_device_pref_value(raw: &str) -> String {
    let trimmed: &str = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        String::new()
    } else {
        trimmed.to_owned()
    }
}

/// Returns `true` when `candidate_name` matches `preferred_name` (case-insensitive exact or
/// substring match for truncated EOS device labels, rejecting empty/placeholder values).
#[must_use]
pub fn capture_device_name_matches(preferred_name: &str, candidate_name: &str) -> bool {
    let pref: String = normalize_device_pref_value(preferred_name);
    let cand: &str = candidate_name.trim();
    if pref.is_empty() || cand.is_empty() {
        return false;
    }
    let pref_lower: String = pref.to_ascii_lowercase();
    let cand_lower: String = cand.to_ascii_lowercase();
    cand_lower == pref_lower || cand_lower.contains(&pref_lower) || pref_lower.contains(&cand_lower)
}

/// Updates the in-game preferred microphone and bumps the worker generation when changed.
pub fn set_preferred_capture_device(pref: Option<PreferredCaptureDevice>) {
    let normalized: PreferredCaptureDevice = match pref {
        Some(raw) => PreferredCaptureDevice {
            device_id: normalize_device_pref_value(&raw.device_id),
            display_name: normalize_device_pref_value(&raw.display_name),
        },
        None => PreferredCaptureDevice::default(),
    };
    let mut guard: MutexGuard<'_, PreferredCaptureDevice> = preferred_capture_device_lock()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if *guard != normalized {
        let has_id: bool = !normalized.device_id.is_empty();
        let has_name: bool = !normalized.display_name.is_empty();
        *guard = normalized;
        let gen: u64 = PREFERRED_CAPTURE_DEVICE_GEN
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        log_line(&format!(
            "in-game preferred capture device updated (gen={gen}, has_id={has_id}, has_name={has_name})"
        ));
    }
}

/// Returns the current generation counter of [`PREFERRED_CAPTURE_DEVICE`].
#[must_use]
pub fn preferred_capture_device_generation() -> u64 {
    PREFERRED_CAPTURE_DEVICE_GEN.load(Ordering::Acquire)
}

/// Snapshots `(generation, PreferredCaptureDevice)` atomically for the WASAPI capture worker.
#[must_use]
pub fn snapshot_preferred_capture_device() -> (u64, PreferredCaptureDevice) {
    let guard: MutexGuard<'_, PreferredCaptureDevice> = preferred_capture_device_lock()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let gen: u64 = PREFERRED_CAPTURE_DEVICE_GEN.load(Ordering::Acquire);
    (gen, guard.clone())
}

/// Returns `true` if `hresult` indicates a WASAPI endpoint hot-plug / audio service reset
/// that should trigger automatic device re-enumeration.
#[must_use]
pub fn is_recoverable_device_error(hresult: i32) -> bool {
    hresult == HRESULT_AUDCLNT_E_DEVICE_INVALIDATED
        || hresult == HRESULT_AUDCLNT_E_SERVICE_NOT_RUNNING
        || hresult == HRESULT_AUDCLNT_E_RESOURCES_INVALIDATED
}

impl WasapiSession {
    /// Starts both the WASAPI loopback render-reference thread and the event-driven WASAPI
    /// microphone capture thread, invoking the thread-local handler built by `make_handler`
    /// for every `10 ms` (`480`-sample @ `48 kHz`) captured frame.
    #[cfg(windows)]
    #[must_use]
    pub fn start(make_handler: CaptureFrameFactory) -> Option<Self> {
        // SAFETY: Creating manual-reset Win32 stop event shared across both worker threads.
        let stop_event: HANDLE = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        let stop_event_raw: usize = stop_event.0 as usize;
        let stop_flag: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
        let render_ring: Arc<RenderReferenceRing> =
            Arc::new(RenderReferenceRing::new(WASAPI_RENDER_RING_CAPACITY_FRAMES));

        let lb_flag: Arc<AtomicBool> = Arc::clone(&stop_flag);
        let lb_ring: Arc<RenderReferenceRing> = Arc::clone(&render_ring);
        let loopback_thread: Option<thread::JoinHandle<()>> = thread::Builder::new()
            .name("dh-wasapi-loopback".to_string())
            .spawn(move || run_loopback_worker(&lb_flag, stop_event_raw, &lb_ring))
            .ok();

        let cap_flag: Arc<AtomicBool> = Arc::clone(&stop_flag);
        let capture_thread: Option<thread::JoinHandle<()>> = thread::Builder::new()
            .name("dh-wasapi-capture".to_string())
            .spawn(move || {
                run_capture_worker(&cap_flag, stop_event_raw, &render_ring, make_handler);
            })
            .ok();

        Some(Self {
            stop_flag,
            stop_event_raw,
            capture_thread,
            loopback_thread,
        })
    }

    /// Non-Windows stub.
    #[cfg(not(windows))]
    #[must_use]
    pub fn start(_make_handler: CaptureFrameFactory) -> Option<Self> {
        None
    }

    /// Signals worker threads to exit WITHOUT blocking on `JoinHandle::join()`, safe to call
    /// inside `DllMain(DLL_PROCESS_DETACH)` when the OS process is terminating under Loader Lock.
    pub fn signal_stop_nonblocking(&self) {
        self.stop_flag.store(true, Ordering::Release);
        #[cfg(windows)]
        if self.stop_event_raw != 0 {
            let stop_event: HANDLE = HANDLE(self.stop_event_raw as *mut c_void);
            // SAFETY: Signaling manual-reset event wakes both worker threads immediately.
            let _signaled: Result<(), windows::core::Error> = unsafe { SetEvent(stop_event) };
        }
    }

    /// Signals both WASAPI worker threads to stop and joins them cleanly, releasing all
    /// microphone and loopback COM handles.
    pub fn stop(&mut self) {
        self.signal_stop_nonblocking();
        if let Some(handle) = self.capture_thread.take() {
            let _joined: std::thread::Result<()> = handle.join();
        }
        if let Some(handle) = self.loopback_thread.take() {
            let _joined: std::thread::Result<()> = handle.join();
        }
        #[cfg(windows)]
        if self.stop_event_raw != 0 {
            let stop_event: HANDLE = HANDLE(self.stop_event_raw as *mut c_void);
            self.stop_event_raw = 0;
            // SAFETY: Both worker threads have exited; safe to close the stop event handle.
            let _closed: Result<(), windows::core::Error> = unsafe { CloseHandle(stop_event) };
        }
    }
}

impl Drop for WasapiSession {
    /// Stops and joins both WASAPI worker threads when the session is dropped.
    fn drop(&mut self) {
        self.stop();
    }
}
