use std::ffi::{c_char, c_void};

/// Calling convention for `opus_encoder_get_size(int channels) -> int`.
pub type OpusEncoderGetSizeFn = unsafe extern "C" fn(channels: i32) -> i32;
/// Calling convention for `opus_encoder_init(OpusEncoder*, opus_int32 Fs, int channels, int application) -> int`.
pub type OpusEncoderInitFn =
    unsafe extern "C" fn(state: *mut c_void, fs: i32, channels: i32, application: i32) -> i32;
/// Win64 variadic CTL setter (`opus_encoder_ctl` spills `r8` to `[rsp+0x18]`, safe to invoke
/// with a single `i32` argument on x86-64).
pub type OpusEncoderCtlSetIntFn =
    unsafe extern "C" fn(state: *mut c_void, request: i32, value: i32) -> i32;
/// Calling convention for zero-argument `opus_encoder_ctl` requests (e.g., `OPUS_RESET_STATE`).
pub type OpusEncoderCtlVoidFn = unsafe extern "C" fn(state: *mut c_void, request: i32) -> i32;
/// Calling convention for `opus_encode(OpusEncoder*, const opus_int16* pcm, int frame_size, unsigned char* data, opus_int32 max_data_bytes) -> opus_int32`.
pub type OpusEncodeFn = unsafe extern "C" fn(
    state: *mut c_void,
    pcm: *const i16,
    frame_size: i32,
    data: *mut u8,
    max_data_bytes: i32,
) -> i32;

/// Calling convention for `opus_decoder_get_size(int channels) -> int`.
pub type OpusDecoderGetSizeFn = unsafe extern "C" fn(channels: i32) -> i32;
/// Calling convention for `opus_decoder_init(OpusDecoder*, opus_int32 Fs, int channels) -> int`.
pub type OpusDecoderInitFn =
    unsafe extern "C" fn(state: *mut c_void, fs: i32, channels: i32) -> i32;
/// Calling convention for zero-argument `opus_decoder_ctl` requests (e.g., `OPUS_RESET_STATE`).
pub type OpusDecoderCtlVoidFn = unsafe extern "C" fn(state: *mut c_void, request: i32) -> i32;
/// Calling convention for `opus_decode(OpusDecoder*, const unsigned char* data, opus_int32 len, opus_int16* pcm, int frame_size, int decode_fec) -> int`.
pub type OpusDecodeFn = unsafe extern "C" fn(
    state: *mut c_void,
    data: *const u8,
    len: i32,
    pcm: *mut i16,
    frame_size: i32,
    decode_fec: i32,
) -> i32;
/// Calling convention for `opus_get_version_string() -> const char*`.
pub type OpusGetVersionStringFn = unsafe extern "C" fn() -> *const c_char;

/// Resolved function table pointing to verified in-process `libopus` entry points.
#[derive(Clone, Copy)]
pub struct OpusApiTable {
    /// Entry point for `opus_encoder_get_size`.
    pub encoder_get_size: OpusEncoderGetSizeFn,
    /// Entry point for `opus_encoder_init`.
    pub encoder_init: OpusEncoderInitFn,
    /// Entry point for single-integer `opus_encoder_ctl` setters.
    pub encoder_ctl_set_int: OpusEncoderCtlSetIntFn,
    /// Entry point for zero-argument `opus_encoder_ctl` requests.
    pub encoder_ctl_void: OpusEncoderCtlVoidFn,
    /// Entry point for `opus_encode`.
    pub encode: OpusEncodeFn,
    /// Entry point for `opus_decoder_get_size`.
    pub decoder_get_size: OpusDecoderGetSizeFn,
    /// Entry point for `opus_decoder_init`.
    pub decoder_init: OpusDecoderInitFn,
    /// Entry point for zero-argument `opus_decoder_ctl` requests.
    pub decoder_ctl_void: OpusDecoderCtlVoidFn,
    /// Entry point for `opus_decode`.
    pub decode: OpusDecodeFn,
    /// Entry point for `opus_get_version_string`.
    pub get_version_string: OpusGetVersionStringFn,
}

/// Error returned by the safe in-process `libopus` wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpusError {
    /// Expected `libopus` prologue signature bytes did not match the loaded executable image.
    SignatureMismatch,
    /// `opus_{encoder,decoder}_get_size` returned an invalid or out-of-range size.
    InvalidStateSize(i32),
    /// A `libopus` API call returned a negative error code.
    LibOpusCode(i32),
    /// Output buffer was too small or invalid.
    BufferTooSmall,
}

/// Safe Rust wrapper around an in-process `libopus` encoder backed by Rust-owned 16-byte-aligned
/// storage (zero cross-allocator heap mismatch with UE4).
pub struct OpusEncoder {
    /// Resolved in-process `libopus` function pointers.
    pub(crate) api: OpusApiTable,
    /// Rust-owned 16-byte-aligned backing buffer holding the opaque `OpusEncoder` struct.
    pub(crate) storage: Vec<u128>,
}

/// Safe Rust wrapper around an in-process `libopus` decoder backed by Rust-owned 16-byte-aligned
/// storage (zero cross-allocator heap mismatch with UE4).
pub struct OpusDecoder {
    /// Resolved in-process `libopus` function pointers.
    pub(crate) api: OpusApiTable,
    /// Rust-owned 16-byte-aligned backing buffer holding the opaque `OpusDecoder` struct.
    pub(crate) storage: Vec<u128>,
}
