/// WASAPI shared-mode buffer duration in 100-nanosecond `REFERENCE_TIME` units (`40 ms`).
pub const WASAPI_BUFFER_DURATION_HNS: i64 = 400_000;

/// Event wait timeout in milliseconds on the WASAPI capture thread.
pub const WASAPI_CAPTURE_WAIT_MS: u32 = 50;

/// Polling cadence in milliseconds when WASAPI capture falls back to shared-mode polling (`10 ms`).
pub const WASAPI_CAPTURE_POLL_MS: u32 = 10;

/// Polling cadence in milliseconds on the WASAPI loopback render-reference thread (`10 ms`).
pub const WASAPI_LOOPBACK_POLL_MS: u32 = 10;

/// Sleep duration in milliseconds before reopening a WASAPI endpoint after hot-plug invalidation.
pub const WASAPI_RECONNECT_BACKOFF_MS: u32 = 250;

/// Capacity (in `10 ms` frames of `480` samples) of the loopback render-reference ring buffer
/// (`16` frames = `160 ms` headroom between loopback and capture threads).
pub const WASAPI_RENDER_RING_CAPACITY_FRAMES: usize = 16;

/// Maximum mono samples buffered inside one WASAPI capture accumulator before flushing (`4800` = `100 ms`).
pub const WASAPI_MAX_ACCUMULATOR_SAMPLES: usize = 4_800;

/// Standard `WAVEFORMATEX::wFormatTag` values.
pub const WAVE_FORMAT_PCM_TAG: u16 = 0x0001;
pub const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 0x0003;
pub const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;

/// `KSDATAFORMAT_SUBTYPE_PCM` GUID (`00000001-0000-0010-8000-00aa00389b71`).
pub const SUBTYPE_PCM_DATA1: u32 = 0x0000_0001;
/// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` GUID (`00000003-0000-0010-8000-00aa00389b71`).
pub const SUBTYPE_IEEE_FLOAT_DATA1: u32 = 0x0000_0003;

/// WASAPI hot-plug / service-restart HRESULT values that trigger automatic endpoint recovery.
pub const HRESULT_AUDCLNT_E_DEVICE_INVALIDATED: i32 = 0x8889_0004_u32.cast_signed();
pub const HRESULT_AUDCLNT_E_SERVICE_NOT_RUNNING: i32 = 0x8889_0010_u32.cast_signed();
pub const HRESULT_AUDCLNT_E_RESOURCES_INVALIDATED: i32 = 0x8889_0026_u32.cast_signed();

/// Minimum supported WASAPI endpoint sample rate (`8 kHz`, guards division-by-zero & corrupt headers).
pub const WASAPI_MIN_SAMPLE_RATE_HZ: u32 = 8_000;
/// Maximum supported WASAPI endpoint sample rate (`384 kHz`).
pub const WASAPI_MAX_SAMPLE_RATE_HZ: u32 = 384_000;
/// Maximum supported WASAPI endpoint channel count (`16` channels).
pub const WASAPI_MAX_CHANNELS: u16 = 16;

/// COM `S_OK` (`0`) and `S_FALSE` (`1`) — the ONLY `CoInitializeEx` HRESULTs that MUST be
/// balanced by `CoUninitialize` (explicitly excluding `RPC_E_CHANGED_MODE`).
pub const HRESULT_COM_S_OK: i32 = 0;
pub const HRESULT_COM_S_FALSE: i32 = 1;

/// `PKEY_Device_FriendlyName` GUID (`{a45c254e-df1c-4efd-8020-67d146a850e0}`, `pid = 14`).
pub const PKEY_DEVICE_FRIENDLY_NAME_D1: u32 = 0xA45C_254E;
pub const PKEY_DEVICE_FRIENDLY_NAME_D2: u16 = 0xDF1C;
pub const PKEY_DEVICE_FRIENDLY_NAME_D3: u16 = 0x4EFD;
pub const PKEY_DEVICE_FRIENDLY_NAME_D4: [u8; 8] = [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0];
pub const PKEY_DEVICE_FRIENDLY_NAME_PID: u32 = 14;
