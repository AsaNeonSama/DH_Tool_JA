#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(windows)]
use windows::core::{GUID, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{
    CloseHandle, E_FAIL, HANDLE, PROPERTYKEY, WAIT_EVENT, WAIT_OBJECT_0,
};
#[cfg(windows)]
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceCollection, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, DEVICE_STATE_ACTIVE,
    WAVEFORMATEX,
};
#[cfg(windows)]
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, SetThreadPriority, WaitForMultipleObjects, WaitForSingleObject,
    THREAD_PRIORITY_HIGHEST,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

#[cfg(windows)]
use crate::consts::dsp::{DSP_FRAME_SAMPLES_10MS, VOICE_SAMPLE_RATE_HZ};
#[cfg(windows)]
use crate::consts::wasapi::{
    HRESULT_COM_S_FALSE, HRESULT_COM_S_OK, PKEY_DEVICE_FRIENDLY_NAME_D1,
    PKEY_DEVICE_FRIENDLY_NAME_D2, PKEY_DEVICE_FRIENDLY_NAME_D3, PKEY_DEVICE_FRIENDLY_NAME_D4,
    PKEY_DEVICE_FRIENDLY_NAME_PID, WASAPI_BUFFER_DURATION_HNS, WASAPI_CAPTURE_POLL_MS,
    WASAPI_CAPTURE_WAIT_MS, WASAPI_LOOPBACK_IDLE_POLLS_BEFORE_SILENCE, WASAPI_LOOPBACK_POLL_MS,
    WASAPI_MAX_ACCUMULATOR_SAMPLES, WASAPI_MAX_RENDER_DRAIN_PER_CAPTURE,
    WASAPI_RECONNECT_BACKOFF_MS,
};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::structs::wasapi::{
    CaptureFrameFactory, CaptureFrameHandler, CaptureInitMode, CoTaskMemWaveFormatGuard,
    ComInitGuard, LinearResampler, OwnedEventHandle, PreferredCaptureDevice, RenderReferenceRing,
    SelectedCaptureDevice, WasapiStreamFormat,
};
#[cfg(windows)]
use crate::wasapi::format::{decode_interleaved_to_mono_f32, parse_wave_format};
#[cfg(windows)]
use crate::wasapi::{
    capture_device_name_matches, is_recoverable_device_error, normalize_device_pref_value,
    preferred_capture_device_generation, snapshot_preferred_capture_device,
};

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

/// Reads `PKEY_Device_FriendlyName` from an `IMMDevice` property store (empty string on failure).
#[cfg(windows)]
fn read_device_friendly_name(device: &IMMDevice) -> String {
    // SAFETY: Opening read-only COM property store on a live `IMMDevice`.
    let Ok(store): Result<IPropertyStore, windows::core::Error> =
        (unsafe { device.OpenPropertyStore(STGM_READ) })
    else {
        return String::new();
    };
    let pkey: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_values(
            PKEY_DEVICE_FRIENDLY_NAME_D1,
            PKEY_DEVICE_FRIENDLY_NAME_D2,
            PKEY_DEVICE_FRIENDLY_NAME_D3,
            PKEY_DEVICE_FRIENDLY_NAME_D4,
        ),
        pid: PKEY_DEVICE_FRIENDLY_NAME_PID,
    };
    // SAFETY: Querying `PKEY_Device_FriendlyName` returns an owned `PROPVARIANT` freed on Drop.
    let Ok(prop): Result<PROPVARIANT, windows::core::Error> =
        (unsafe { store.GetValue(&raw const pkey) })
    else {
        return String::new();
    };
    prop.to_string().trim().to_owned()
}

/// Opens the default Windows render endpoint for AEC3 loopback reference.
#[cfg(windows)]
fn open_default_render_device(
    enumerator: &IMMDeviceEnumerator,
) -> Result<IMMDevice, windows::core::Error> {
    // SAFETY: Querying default Windows render endpoint for AEC3 loopback reference.
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
}

/// Opens the best available capture microphone in strict priority order:
/// 1. Dread Hunger's in-game selected `MMDevice` ID (`FVoiceChatDeviceInfo::Id`) if active.
/// 2. Active capture endpoint matching Dread Hunger's in-game `DisplayName` (exact, then partial).
/// 3. Windows default Console recording device (`eConsole`).
/// 4. Windows default Communications recording device (`eCommunications`).
#[cfg(windows)]
fn open_capture_device(
    enumerator: &IMMDeviceEnumerator,
    pref: &PreferredCaptureDevice,
) -> Result<SelectedCaptureDevice, windows::core::Error> {
    let norm_id: String = normalize_device_pref_value(&pref.device_id);
    if !norm_id.is_empty() {
        let mut id_utf16: Vec<u16> = norm_id.encode_utf16().collect();
        id_utf16.push(0);
        let id_pcwstr: PCWSTR = PCWSTR::from_raw(id_utf16.as_ptr());
        // SAFETY: `id_pcwstr` points to a NUL-terminated UTF-16 buffer valid for the call.
        if let Ok(device) = unsafe { enumerator.GetDevice(id_pcwstr) } {
            // SAFETY: Checking endpoint state before attempting activation.
            let is_active: bool = unsafe { device.GetState() }.is_ok_and(
                |state: windows::Win32::Media::Audio::DEVICE_STATE| state == DEVICE_STATE_ACTIVE,
            );
            if is_active {
                let friendly_name: String = read_device_friendly_name(&device);
                return Ok(SelectedCaptureDevice {
                    device,
                    source: "in-game-id",
                    friendly_name,
                });
            }
        }
    }

    let norm_name: String = normalize_device_pref_value(&pref.display_name);
    if !norm_name.is_empty() {
        // SAFETY: Enumerating active Windows capture endpoints to match in-game display name.
        let enum_res: Result<IMMDeviceCollection, windows::core::Error> =
            unsafe { enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) };
        if let Ok(col) = enum_res {
            // SAFETY: Querying active capture endpoint count.
            let count: u32 = unsafe { col.GetCount() }.unwrap_or(0);
            let mut partial_match: Option<(IMMDevice, String)> = None;
            for idx in 0..count {
                // SAFETY: `idx < count` on live `IMMDeviceCollection`.
                let Ok(device): Result<IMMDevice, windows::core::Error> =
                    (unsafe { col.Item(idx) })
                else {
                    continue;
                };
                let friendly_name: String = read_device_friendly_name(&device);
                if friendly_name.trim().eq_ignore_ascii_case(&norm_name) {
                    return Ok(SelectedCaptureDevice {
                        device,
                        source: "in-game-name-exact",
                        friendly_name,
                    });
                }
                if partial_match.is_none()
                    && capture_device_name_matches(&norm_name, &friendly_name)
                {
                    partial_match = Some((device, friendly_name));
                }
            }
            if let Some((device, friendly_name)) = partial_match {
                return Ok(SelectedCaptureDevice {
                    device,
                    source: "in-game-name-partial",
                    friendly_name,
                });
            }
        }
    }

    // Prefer primary Windows Default Console recording device first, falling back to Communications
    // (on Windows gaming PCs, Communications often points to disconnected/virtual/headset-HFP mics).
    // SAFETY: Querying default Windows capture endpoint (`eConsole`).
    if let Ok(device) = unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) } {
        let friendly_name: String = read_device_friendly_name(&device);
        return Ok(SelectedCaptureDevice {
            device,
            source: "default-console",
            friendly_name,
        });
    }

    // SAFETY: Fallback to Windows default Communications capture endpoint.
    let device: IMMDevice =
        unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }?;
    let friendly_name: String = read_device_friendly_name(&device);
    Ok(SelectedCaptureDevice {
        device,
        source: "default-communications",
        friendly_name,
    })
}

/// Activates a fresh `IAudioClient` on `device`, parses its shared-mode mix format, initializes it,
/// and optionally binds an event handle.
#[cfg(windows)]
fn try_init_audio_client_once(
    device: &IMMDevice,
    stream_flags: u32,
    buffer_duration_hns: i64,
    event_handle: Option<HANDLE>,
) -> Result<(IAudioClient, WasapiStreamFormat), windows::core::Error> {
    // SAFETY: Activating a fresh `IAudioClient` COM interface on `device`.
    let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }?;
    // SAFETY: Retrieving shared-mode mix format owned by `CoTaskMemWaveFormatGuard`.
    let mix_ptr: *mut WAVEFORMATEX = unsafe { audio_client.GetMixFormat() }?;
    let _fmt_guard: CoTaskMemWaveFormatGuard = CoTaskMemWaveFormatGuard { ptr: mix_ptr };
    // SAFETY: `mix_ptr` is non-null from successful `GetMixFormat`.
    let Some(stream_fmt): Option<WasapiStreamFormat> = (unsafe { parse_wave_format(mix_ptr) })
    else {
        return Err(windows::core::Error::from(E_FAIL));
    };
    // SAFETY: Initializing shared-mode WASAPI stream with caller-selected flags and duration.
    unsafe {
        audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            stream_flags,
            buffer_duration_hns,
            0,
            mix_ptr,
            None,
        )?;
        if let Some(ev) = event_handle {
            audio_client.SetEventHandle(ev)?;
        }
    }
    Ok((audio_client, stream_fmt))
}

/// Initializes a WASAPI capture client with resilient fallbacks for strict USB/BT/Realtek drivers:
/// 1. `EVENTCALLBACK` with explicit `100 ms` shared-mode buffer (still wakes at native `10 ms`
///    device period while giving generous overrun headroom against OS scheduling spikes).
/// 2. `EVENTCALLBACK` with `hnsBufferDuration = 0` (native driver-aligned shared-mode period).
/// 3. Shared-mode timer polling (`flags = 0`, `100 ms` buffer) when `EVENTCALLBACK` is rejected.
#[cfg(windows)]
fn activate_and_init_capture(
    device: &IMMDevice,
    cap_event: HANDLE,
) -> Result<(IAudioClient, WasapiStreamFormat, CaptureInitMode), windows::core::Error> {
    match try_init_audio_client_once(
        device,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        WASAPI_BUFFER_DURATION_HNS,
        Some(cap_event),
    ) {
        Ok((client, fmt)) => Ok((client, fmt, CaptureInitMode::EventDrivenExplicitBuffer)),
        Err(first_err) => {
            log_line(&format!(
                "wasapi capture: EVENTCALLBACK(dur=100ms) failed (0x{:08X}), trying native period buffer",
                first_err.code().0.cast_unsigned()
            ));
            match try_init_audio_client_once(
                device,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                0,
                Some(cap_event),
            ) {
                Ok((client, fmt)) => Ok((client, fmt, CaptureInitMode::EventDrivenDefaultBuffer)),
                Err(second_err) => {
                    log_line(&format!(
                        "wasapi capture: EVENTCALLBACK(dur=0) failed (0x{:08X}), falling back to shared-mode polling",
                        second_err.code().0.cast_unsigned()
                    ));
                    let (client, fmt): (IAudioClient, WasapiStreamFormat) =
                        try_init_audio_client_once(device, 0, WASAPI_BUFFER_DURATION_HNS, None)?;
                    Ok((client, fmt, CaptureInitMode::PollingFallback))
                }
            }
        }
    }
}

/// Initializes a WASAPI loopback render-reference client (trying `100 ms` buffer then native `dur=0`).
#[cfg(windows)]
fn activate_and_init_loopback(
    device: &IMMDevice,
) -> Result<(IAudioClient, WasapiStreamFormat), windows::core::Error> {
    try_init_audio_client_once(
        device,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
        WASAPI_BUFFER_DURATION_HNS,
        None,
    )
    .or_else(|_: windows::core::Error| {
        try_init_audio_client_once(device, AUDCLNT_STREAMFLAGS_LOOPBACK, 0, None)
    })
}

/// Elevates the current WASAPI audio worker thread priority so heavy game frame loads cannot
/// preempt microphone capture or loopback collection and cause buffer discontinuities.
#[cfg(windows)]
fn boost_audio_worker_thread_priority() {
    // SAFETY: `GetCurrentThread` returns a valid pseudo-handle for the calling worker thread,
    // and `SetThreadPriority(THREAD_PRIORITY_HIGHEST)` is a benign Win32 scheduling hint.
    let _boosted: Result<(), windows::core::Error> =
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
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
    boost_audio_worker_thread_priority();
    let stop_event: HANDLE = HANDLE(stop_event_raw as *mut c_void);

    while !stop_flag.load(Ordering::Acquire) {
        let loop_res: Result<(), windows::core::Error> =
            (|| -> Result<(), windows::core::Error> {
                // SAFETY: Creating standard Windows `MMDeviceEnumerator` COM object on MTA thread.
                let enumerator: IMMDeviceEnumerator =
                    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
                let device: IMMDevice = open_default_render_device(&enumerator)?;
                let (audio_client, stream_fmt): (IAudioClient, WasapiStreamFormat) =
                    activate_and_init_loopback(&device)?;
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
                let mut idle_polls: u32 = 0;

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
                            idle_polls = 0;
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

                    // Only feed a silence frame once output has been genuinely idle for >= 30 ms
                    // AND the ring is empty — never inject fake zero cutouts mid-playback or pile
                    // up stale delay in `render_ring`.
                    if !got_audio {
                        idle_polls = idle_polls.saturating_add(1);
                        if idle_polls >= WASAPI_LOOPBACK_IDLE_POLLS_BEFORE_SILENCE {
                            render_ring.push_silence_if_empty();
                        }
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
    boost_audio_worker_thread_priority();
    let stop_event: HANDLE = HANDLE(stop_event_raw as *mut c_void);
    let mut on_frame: CaptureFrameHandler = make_handler();
    let mut render_batch: Vec<[f32; DSP_FRAME_SAMPLES_10MS]> =
        Vec::with_capacity(WASAPI_MAX_RENDER_DRAIN_PER_CAPTURE);
    let mut logged_discontinuity: bool = false;

    while !stop_flag.load(Ordering::Acquire) {
        let loop_res: Result<bool, windows::core::Error> =
            (|| -> Result<bool, windows::core::Error> {
                let (opened_gen, pref): (u64, PreferredCaptureDevice) =
                    snapshot_preferred_capture_device();
                // SAFETY: Creating standard Windows `MMDeviceEnumerator` COM object on MTA thread.
                let enumerator: IMMDeviceEnumerator =
                    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
                let selected: SelectedCaptureDevice = open_capture_device(&enumerator, &pref)?;

                // SAFETY: Creating auto-reset Win32 event for event-driven WASAPI capture callbacks.
                let cap_event_raw: HANDLE = unsafe { CreateEventW(None, false, false, None) }?;
                let cap_event: OwnedEventHandle = OwnedEventHandle(cap_event_raw);

                let (audio_client, stream_fmt, init_mode): (
                    IAudioClient,
                    WasapiStreamFormat,
                    CaptureInitMode,
                ) = activate_and_init_capture(&selected.device, cap_event.0)?;

                // SAFETY: Retrieving `IAudioCaptureClient` service on initialized `IAudioClient`.
                let capture_client: IAudioCaptureClient = unsafe { audio_client.GetService() }?;
                // SAFETY: Starting microphone capture stream.
                unsafe {
                    audio_client.Start()?;
                }

                log_line(&format!(
                    "wasapi capture started (source={}, mode={:?}, device='{}', {} Hz, {} ch, {:?})",
                    selected.source,
                    init_mode,
                    selected.friendly_name,
                    stream_fmt.sample_rate,
                    stream_fmt.channels,
                    stream_fmt.sample_format
                ));

                let mut resampler: LinearResampler =
                    LinearResampler::new(stream_fmt.sample_rate, VOICE_SAMPLE_RATE_HZ);
                let mut mono_raw: Vec<f32> = Vec::with_capacity(2048);
                let mut accum_48k: Vec<f32> = Vec::with_capacity(2048);
                let mut drain_cursor: usize = 0;
                let wait_handles: [HANDLE; 2] = [stop_event, cap_event.0];
                let mut reopen_immediately: bool = false;

                while !stop_flag.load(Ordering::Acquire) {
                    if preferred_capture_device_generation() != opened_gen {
                        log_line(
                            "wasapi capture: preferred microphone changed, reopening immediately",
                        );
                        reopen_immediately = true;
                        break;
                    }

                    let wait_res: WAIT_EVENT = match init_mode {
                        CaptureInitMode::EventDrivenDefaultBuffer
                        | CaptureInitMode::EventDrivenExplicitBuffer => {
                            // SAFETY: Waiting on `[stop_event, cap_event]` with bounded `50 ms` timeout.
                            unsafe {
                                WaitForMultipleObjects(&wait_handles, false, WASAPI_CAPTURE_WAIT_MS)
                            }
                        }
                        CaptureInitMode::PollingFallback => {
                            // SAFETY: Interruptible `10 ms` poll when driver rejected `EVENTCALLBACK`.
                            unsafe { WaitForSingleObject(stop_event, WASAPI_CAPTURE_POLL_MS) }
                        }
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
                        let disc_mask: u32 =
                            u32::try_from(AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0).unwrap_or(1);
                        if (flags & disc_mask) != 0 && !logged_discontinuity {
                            logged_discontinuity = true;
                            log_line(
                                "wasapi capture: observed AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY",
                            );
                        }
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
                                render_ring.drain_latest(
                                    WASAPI_MAX_RENDER_DRAIN_PER_CAPTURE,
                                    &mut render_batch,
                                );
                                on_frame(&cap_frame, &render_batch);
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
                Ok(reopen_immediately)
            })();

        if stop_flag.load(Ordering::Acquire) {
            break;
        }
        match loop_res {
            Ok(true) => continue,
            Ok(false) => {}
            Err(err) => {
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
        }
        // SAFETY: Interruptible backoff wait before re-opening microphone.
        let _w: WAIT_EVENT =
            unsafe { WaitForSingleObject(stop_event, WASAPI_RECONNECT_BACKOFF_MS) };
    }
}
