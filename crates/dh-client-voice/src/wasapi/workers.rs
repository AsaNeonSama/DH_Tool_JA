#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_EVENT, WAIT_OBJECT_0};
#[cfg(windows)]
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
};
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    CreateEventW, WaitForMultipleObjects, WaitForSingleObject,
};

#[cfg(windows)]
use crate::consts::dsp::{DSP_FRAME_SAMPLES_10MS, VOICE_SAMPLE_RATE_HZ};
#[cfg(windows)]
use crate::consts::wasapi::{
    HRESULT_COM_S_FALSE, HRESULT_COM_S_OK, WASAPI_BUFFER_DURATION_HNS, WASAPI_CAPTURE_WAIT_MS,
    WASAPI_LOOPBACK_POLL_MS, WASAPI_MAX_ACCUMULATOR_SAMPLES, WASAPI_RECONNECT_BACKOFF_MS,
};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::structs::wasapi::{
    CaptureFrameFactory, CaptureFrameHandler, CoTaskMemWaveFormatGuard, ComInitGuard,
    LinearResampler, OwnedEventHandle, RenderReferenceRing, WasapiStreamFormat,
};
#[cfg(windows)]
use crate::wasapi::format::{decode_interleaved_to_mono_f32, parse_wave_format};
#[cfg(windows)]
use crate::wasapi::is_recoverable_device_error;

#[cfg(windows)]
impl ComInitGuard {
    /// Initializes COM MTA on the current worker thread and records `should_uninit = true` ONLY
    /// when `CoInitializeEx` returns `S_OK` (`0`) or `S_FALSE` (`1`) — explicitly NOT on
    /// `RPC_E_CHANGED_MODE` or failure HRESULTs.
    pub(crate) fn init_mta() -> Self {
        // SAFETY: Initializes COM in multithreaded apartment mode on this dedicated worker thread.
        let hr: windows::core::HRESULT = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let code: i32 = hr.0;
        Self {
            should_uninit: code == HRESULT_COM_S_OK || code == HRESULT_COM_S_FALSE,
        }
    }
}

#[cfg(windows)]
impl Drop for ComInitGuard {
    /// Calls `CoUninitialize` only when [`ComInitGuard::init_mta`] succeeded with `S_OK` or `S_FALSE`.
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Balances the verified `S_OK`/`S_FALSE` `CoInitializeEx` on this worker thread.
            unsafe {
                CoUninitialize();
            }
            self.should_uninit = false;
        }
    }
}

#[cfg(windows)]
impl Drop for CoTaskMemWaveFormatGuard {
    /// Frees the COM-allocated `WAVEFORMATEX` buffer via `CoTaskMemFree`.
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: `self.ptr` was allocated by COM `IAudioClient::GetMixFormat`.
            unsafe {
                CoTaskMemFree(Some(self.ptr.cast::<c_void>()));
            }
            self.ptr = std::ptr::null_mut();
        }
    }
}

#[cfg(windows)]
impl Drop for OwnedEventHandle {
    /// Closes the owned `Win32` event handle via `CloseHandle`.
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an owned Win32 event handle created by `CreateEventW`.
            unsafe {
                let _closed: Result<(), windows::core::Error> = CloseHandle(self.0);
            }
            self.0 = HANDLE::default();
        }
    }
}

/// Opens the default Windows render endpoint (loopback) or communications/console microphone.
#[cfg(windows)]
fn open_default_device(
    enumerator: &IMMDeviceEnumerator,
    is_loopback: bool,
) -> Result<IMMDevice, windows::core::Error> {
    if is_loopback {
        // SAFETY: Querying default Windows render endpoint for AEC3 loopback reference.
        unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
    } else {
        // Prefer Communications microphone; fall back to default Console microphone.
        // SAFETY: Querying default Windows capture endpoint.
        unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }.or_else(
            |_: windows::core::Error| unsafe {
                enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)
            },
        )
    }
}

/// Panic-isolated entry point for the WASAPI loopback render-reference worker thread.
#[cfg(windows)]
pub(crate) fn run_loopback_worker(
    stop_flag: &AtomicBool,
    stop_event_raw: usize,
    render_ring: &RenderReferenceRing,
) {
    let _res: Result<(), Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_loopback_worker_inner(stop_flag, stop_event_raw, render_ring);
        }));
}

/// Captures `48 kHz` loopback render audio into `render_ring` with automatic endpoint hot-plug recovery.
#[cfg(windows)]
fn run_loopback_worker_inner(
    stop_flag: &AtomicBool,
    stop_event_raw: usize,
    render_ring: &RenderReferenceRing,
) {
    let _com: ComInitGuard = ComInitGuard::init_mta();
    let stop_event: HANDLE = HANDLE(stop_event_raw as *mut c_void);

    while !stop_flag.load(Ordering::Acquire) {
        let loop_res: Result<(), windows::core::Error> =
            (|| -> Result<(), windows::core::Error> {
                // SAFETY: Creating standard Windows `MMDeviceEnumerator` COM object on MTA thread.
                let enumerator: IMMDeviceEnumerator =
                    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
                let device: IMMDevice = open_default_device(&enumerator, true)?;
                // SAFETY: Activating `IAudioClient` on default render endpoint.
                let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }?;
                // SAFETY: Retrieving shared-mode mix format owned by `CoTaskMemWaveFormatGuard`.
                let mix_ptr: *mut WAVEFORMATEX = unsafe { audio_client.GetMixFormat() }?;
                let _fmt_guard: CoTaskMemWaveFormatGuard =
                    CoTaskMemWaveFormatGuard { ptr: mix_ptr };
                // SAFETY: `mix_ptr` is non-null from successful `GetMixFormat`.
                let Some(stream_fmt): Option<WasapiStreamFormat> =
                    (unsafe { parse_wave_format(mix_ptr) })
                else {
                    log_line("wasapi loopback: unsupported or invalid mix format");
                    return Ok(());
                };

                // SAFETY: Shared-mode loopback capture requires `AUDCLNT_STREAMFLAGS_LOOPBACK`.
                unsafe {
                    audio_client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_LOOPBACK,
                        WASAPI_BUFFER_DURATION_HNS,
                        0,
                        mix_ptr,
                        None,
                    )?;
                }
                // SAFETY: Retrieving `IAudioCaptureClient` service on initialized `IAudioClient`.
                let capture_client: IAudioCaptureClient = unsafe { audio_client.GetService() }?;
                // SAFETY: Starting loopback stream.
                unsafe {
                    audio_client.Start()?;
                }

                let mut resampler: LinearResampler =
                    LinearResampler::new(stream_fmt.sample_rate, VOICE_SAMPLE_RATE_HZ);
                let mut mono_raw: Vec<f32> = Vec::with_capacity(2048);
                let mut accum_48k: Vec<f32> = Vec::with_capacity(2048);
                let mut drain_cursor: usize = 0;

                while !stop_flag.load(Ordering::Acquire) {
                    // SAFETY: Interruptible 10 ms timer poll (loopback endpoints do not fire events on silence).
                    let wait_res: WAIT_EVENT =
                        unsafe { WaitForSingleObject(stop_event, WASAPI_LOOPBACK_POLL_MS) };
                    if wait_res == WAIT_OBJECT_0 || stop_flag.load(Ordering::Acquire) {
                        break;
                    }

                    let mut got_audio: bool = false;
                    loop {
                        // SAFETY: Querying pending frame count in loopback buffer.
                        let packet_frames: u32 = unsafe { capture_client.GetNextPacketSize() }?;
                        if packet_frames == 0 {
                            break;
                        }
                        let mut data_ptr: *mut u8 = std::ptr::null_mut();
                        let mut num_frames: u32 = 0;
                        let mut flags: u32 = 0;
                        // SAFETY: Acquiring readable loopback audio packet slice.
                        unsafe {
                            capture_client.GetBuffer(
                                &raw mut data_ptr,
                                &raw mut num_frames,
                                &raw mut flags,
                                None,
                                None,
                            )?;
                        }

                        let frames_usize: usize = usize::try_from(num_frames).unwrap_or(0);
                        mono_raw.clear();
                        let silent_mask: u32 =
                            u32::try_from(AUDCLNT_BUFFERFLAGS_SILENT.0).unwrap_or(2);
                        let is_silent: bool = (flags & silent_mask) != 0;
                        if is_silent || data_ptr.is_null() {
                            mono_raw.resize(frames_usize, 0.0);
                        } else if let Some(byte_len) =
                            frames_usize.checked_mul(usize::from(stream_fmt.block_align))
                        {
                            // SAFETY: `data_ptr` is valid for `byte_len` bytes until `ReleaseBuffer`.
                            let raw_slice: &[u8] =
                                unsafe { std::slice::from_raw_parts(data_ptr, byte_len) };
                            decode_interleaved_to_mono_f32(
                                raw_slice,
                                frames_usize,
                                stream_fmt,
                                &mut mono_raw,
                            );
                        }

                        // SAFETY: Always release acquired WASAPI buffer even if empty.
                        unsafe {
                            capture_client.ReleaseBuffer(num_frames)?;
                        }

                        if !mono_raw.is_empty() {
                            got_audio = true;
                            resampler.process(&mono_raw, &mut accum_48k);
                            while accum_48k.len().saturating_sub(drain_cursor)
                                >= DSP_FRAME_SAMPLES_10MS
                            {
                                let mut frame: [f32; DSP_FRAME_SAMPLES_10MS] =
                                    [0.0; DSP_FRAME_SAMPLES_10MS];
                                frame.copy_from_slice(
                                    &accum_48k[drain_cursor..drain_cursor + DSP_FRAME_SAMPLES_10MS],
                                );
                                render_ring.push_frame(frame);
                                drain_cursor += DSP_FRAME_SAMPLES_10MS;
                            }
                            if drain_cursor > 0 {
                                let _: std::vec::Drain<'_, f32> = accum_48k.drain(..drain_cursor);
                                drain_cursor = 0;
                            }
                            if accum_48k.len() > WASAPI_MAX_ACCUMULATOR_SAMPLES {
                                accum_48k.clear();
                            }
                        }
                    }

                    // Feed silence frame when game audio output is completely idle so AEC3 tracks silence cleanly.
                    if !got_audio {
                        render_ring.push_frame([0.0; DSP_FRAME_SAMPLES_10MS]);
                    }
                }

                // SAFETY: Stop loopback stream cleanly before dropping COM interfaces.
                let _stopped: Result<(), windows::core::Error> = unsafe { audio_client.Stop() };
                Ok(())
            })();

        if stop_flag.load(Ordering::Acquire) {
            break;
        }
        if let Err(err) = loop_res {
            let hr: i32 = err.code().0;
            if is_recoverable_device_error(hr) {
                log_line(&format!(
                    "wasapi loopback: endpoint invalidated (0x{:08X}), re-enumerating",
                    hr.cast_unsigned()
                ));
            } else {
                log_line(&format!(
                    "wasapi loopback: error 0x{:08X}, retrying",
                    hr.cast_unsigned()
                ));
            }
        }
        render_ring.clear();
        // SAFETY: Interruptible backoff wait before re-opening default render endpoint.
        let _w: WAIT_EVENT =
            unsafe { WaitForSingleObject(stop_event, WASAPI_RECONNECT_BACKOFF_MS) };
    }
}

/// Panic-isolated entry point for the event-driven WASAPI microphone capture worker thread.
#[cfg(windows)]
pub(crate) fn run_capture_worker(
    stop_flag: &AtomicBool,
    stop_event_raw: usize,
    render_ring: &RenderReferenceRing,
    make_handler: CaptureFrameFactory,
) {
    let _res: Result<(), Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_capture_worker_inner(stop_flag, stop_event_raw, render_ring, make_handler);
        }));
}

/// Captures `10 ms` `48 kHz` microphone frames, pairs them with loopback audio, and invokes `make_handler`.
#[cfg(windows)]
fn run_capture_worker_inner(
    stop_flag: &AtomicBool,
    stop_event_raw: usize,
    render_ring: &RenderReferenceRing,
    make_handler: CaptureFrameFactory,
) {
    let _com: ComInitGuard = ComInitGuard::init_mta();
    let stop_event: HANDLE = HANDLE(stop_event_raw as *mut c_void);
    let mut on_frame: CaptureFrameHandler = make_handler();

    while !stop_flag.load(Ordering::Acquire) {
        let loop_res: Result<(), windows::core::Error> =
            (|| -> Result<(), windows::core::Error> {
                // SAFETY: Creating standard Windows `MMDeviceEnumerator` COM object on MTA thread.
                let enumerator: IMMDeviceEnumerator =
                    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
                let device: IMMDevice = open_default_device(&enumerator, false)?;
                // SAFETY: Activating `IAudioClient` on default capture microphone.
                let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }?;
                // SAFETY: Retrieving shared-mode mix format owned by `CoTaskMemWaveFormatGuard`.
                let mix_ptr: *mut WAVEFORMATEX = unsafe { audio_client.GetMixFormat() }?;
                let _fmt_guard: CoTaskMemWaveFormatGuard =
                    CoTaskMemWaveFormatGuard { ptr: mix_ptr };
                // SAFETY: `mix_ptr` is non-null from successful `GetMixFormat`.
                let Some(stream_fmt): Option<WasapiStreamFormat> =
                    (unsafe { parse_wave_format(mix_ptr) })
                else {
                    log_line("wasapi capture: unsupported or invalid mix format");
                    return Ok(());
                };

                // SAFETY: Creating auto-reset Win32 event for event-driven WASAPI capture callbacks.
                let cap_event_raw: HANDLE = unsafe { CreateEventW(None, false, false, None) }?;
                let cap_event: OwnedEventHandle = OwnedEventHandle(cap_event_raw);

                // SAFETY: Shared-mode event-driven capture on default microphone.
                unsafe {
                    audio_client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                        WASAPI_BUFFER_DURATION_HNS,
                        0,
                        mix_ptr,
                        None,
                    )?;
                    audio_client.SetEventHandle(cap_event.0)?;
                }
                // SAFETY: Retrieving `IAudioCaptureClient` service on initialized `IAudioClient`.
                let capture_client: IAudioCaptureClient = unsafe { audio_client.GetService() }?;
                // SAFETY: Starting microphone capture stream.
                unsafe {
                    audio_client.Start()?;
                }

                log_line(&format!(
                    "wasapi capture started ({} Hz, {} ch, {:?})",
                    stream_fmt.sample_rate, stream_fmt.channels, stream_fmt.sample_format
                ));

                let mut resampler: LinearResampler =
                    LinearResampler::new(stream_fmt.sample_rate, VOICE_SAMPLE_RATE_HZ);
                let mut mono_raw: Vec<f32> = Vec::with_capacity(2048);
                let mut accum_48k: Vec<f32> = Vec::with_capacity(2048);
                let mut drain_cursor: usize = 0;
                let wait_handles: [HANDLE; 2] = [stop_event, cap_event.0];

                while !stop_flag.load(Ordering::Acquire) {
                    // SAFETY: Waiting on `[stop_event, cap_event]` with bounded `50 ms` timeout.
                    let wait_res: WAIT_EVENT = unsafe {
                        WaitForMultipleObjects(&wait_handles, false, WASAPI_CAPTURE_WAIT_MS)
                    };
                    if wait_res == WAIT_OBJECT_0 || stop_flag.load(Ordering::Acquire) {
                        break;
                    }

                    loop {
                        // SAFETY: Querying pending captured frame count.
                        let packet_frames: u32 = unsafe { capture_client.GetNextPacketSize() }?;
                        if packet_frames == 0 {
                            break;
                        }
                        let mut data_ptr: *mut u8 = std::ptr::null_mut();
                        let mut num_frames: u32 = 0;
                        let mut flags: u32 = 0;
                        // SAFETY: Acquiring readable microphone capture packet slice.
                        unsafe {
                            capture_client.GetBuffer(
                                &raw mut data_ptr,
                                &raw mut num_frames,
                                &raw mut flags,
                                None,
                                None,
                            )?;
                        }

                        let frames_usize: usize = usize::try_from(num_frames).unwrap_or(0);
                        mono_raw.clear();
                        let silent_mask: u32 =
                            u32::try_from(AUDCLNT_BUFFERFLAGS_SILENT.0).unwrap_or(2);
                        let is_silent: bool = (flags & silent_mask) != 0;
                        if is_silent || data_ptr.is_null() {
                            mono_raw.resize(frames_usize, 0.0);
                        } else if let Some(byte_len) =
                            frames_usize.checked_mul(usize::from(stream_fmt.block_align))
                        {
                            // SAFETY: `data_ptr` is valid for `byte_len` bytes until `ReleaseBuffer`.
                            let raw_slice: &[u8] =
                                unsafe { std::slice::from_raw_parts(data_ptr, byte_len) };
                            decode_interleaved_to_mono_f32(
                                raw_slice,
                                frames_usize,
                                stream_fmt,
                                &mut mono_raw,
                            );
                        }

                        // SAFETY: Always release acquired WASAPI buffer.
                        unsafe {
                            capture_client.ReleaseBuffer(num_frames)?;
                        }

                        if !mono_raw.is_empty() {
                            resampler.process(&mono_raw, &mut accum_48k);
                            while accum_48k.len().saturating_sub(drain_cursor)
                                >= DSP_FRAME_SAMPLES_10MS
                            {
                                let mut cap_frame: [f32; DSP_FRAME_SAMPLES_10MS] =
                                    [0.0; DSP_FRAME_SAMPLES_10MS];
                                cap_frame.copy_from_slice(
                                    &accum_48k[drain_cursor..drain_cursor + DSP_FRAME_SAMPLES_10MS],
                                );
                                let render_opt: Option<[f32; DSP_FRAME_SAMPLES_10MS]> =
                                    render_ring.pop_frame();
                                on_frame(&cap_frame, render_opt.as_ref());
                                drain_cursor += DSP_FRAME_SAMPLES_10MS;
                            }
                            if drain_cursor > 0 {
                                let _: std::vec::Drain<'_, f32> = accum_48k.drain(..drain_cursor);
                                drain_cursor = 0;
                            }
                            if accum_48k.len() > WASAPI_MAX_ACCUMULATOR_SAMPLES {
                                accum_48k.clear();
                            }
                        }
                    }
                }

                // SAFETY: Stop capture stream cleanly before dropping COM interfaces.
                let _stopped: Result<(), windows::core::Error> = unsafe { audio_client.Stop() };
                Ok(())
            })();

        if stop_flag.load(Ordering::Acquire) {
            break;
        }
        if let Err(err) = loop_res {
            let hr: i32 = err.code().0;
            if is_recoverable_device_error(hr) {
                log_line(&format!(
                    "wasapi capture: microphone invalidated (0x{:08X}), hot-plug re-enumerating",
                    hr.cast_unsigned()
                ));
            } else {
                log_line(&format!(
                    "wasapi capture: error 0x{:08X}, retrying",
                    hr.cast_unsigned()
                ));
            }
        }
        // SAFETY: Interruptible backoff wait before re-opening microphone.
        let _w: WAIT_EVENT =
            unsafe { WaitForSingleObject(stop_event, WASAPI_RECONNECT_BACKOFF_MS) };
    }
}
