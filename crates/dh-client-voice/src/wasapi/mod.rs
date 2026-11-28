pub mod format;
pub mod workers;

use std::sync::atomic::Ordering;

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
pub use crate::structs::wasapi::{
    CaptureFrameFactory, CaptureFrameHandler, LinearResampler, RenderReferenceRing,
    WasapiSampleFormat, WasapiSession, WasapiStreamFormat,
};
pub use format::decode_interleaved_to_mono_f32;
#[cfg(windows)]
use workers::{run_capture_worker, run_loopback_worker};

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
