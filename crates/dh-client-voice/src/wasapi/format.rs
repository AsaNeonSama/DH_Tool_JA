use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(windows)]
use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVEFORMATEXTENSIBLE};

use crate::consts::dsp::DSP_FRAME_SAMPLES_10MS;
#[cfg(windows)]
use crate::consts::wasapi::{
    SUBTYPE_IEEE_FLOAT_DATA1, SUBTYPE_PCM_DATA1, WASAPI_MAX_CHANNELS, WASAPI_MAX_SAMPLE_RATE_HZ,
    WASAPI_MIN_SAMPLE_RATE_HZ, WAVE_FORMAT_EXTENSIBLE_TAG, WAVE_FORMAT_IEEE_FLOAT_TAG,
    WAVE_FORMAT_PCM_TAG,
};
#[cfg(windows)]
use crate::hooks::ptr_guard::is_plausible_user_ptr;
use crate::structs::wasapi::{
    LinearResampler, RenderReferenceRing, WasapiSampleFormat, WasapiStreamFormat,
};

impl LinearResampler {
    /// Creates a linear resampler converting mono `f32` samples from `src_rate` to `dst_rate`.
    #[must_use]
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        Self {
            src_rate: src_rate.max(1),
            dst_rate: dst_rate.max(1),
            frac_pos: 0.0,
            prev_sample: 0.0,
            has_prev: false,
        }
    }

    /// Resamples `input` mono samples and appends the resulting `dst_rate` samples to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        if self.src_rate == self.dst_rate {
            out.extend_from_slice(input);
            return;
        }

        let step: f64 = f64::from(self.src_rate.max(1)) / f64::from(self.dst_rate.max(1));
        if !step.is_finite() || step <= 0.0 {
            return;
        }
        let mut prev: f32 = if self.has_prev {
            self.prev_sample
        } else {
            self.has_prev = true;
            input[0]
        };

        for &curr in input {
            while self.frac_pos < 1.0 {
                let frac_f32: f32 = frac_f64_unit_to_f32(self.frac_pos);
                let interp: f32 = prev + (curr - prev) * frac_f32;
                out.push(if interp.is_finite() { interp } else { 0.0 });
                self.frac_pos += step;
            }
            self.frac_pos -= 1.0;
            prev = curr;
        }
        self.prev_sample = prev;
    }
}

/// Converts a unit-interval `f64` in `[0.0, 1.0]` to `f32` cleanly without truncation lints.
fn frac_f64_unit_to_f32(val: f64) -> f32 {
    let clamped: f64 = val.clamp(0.0, 1.0);
    let bits: u64 = clamped.to_bits();
    let exp_f64: i32 = i32::try_from((bits >> 52) & 0x7FF).unwrap_or(0);
    let frac_f64: u64 = bits & 0x000F_FFFF_FFFF_FFFF;
    if exp_f64 == 0 {
        return 0.0;
    }
    let exp_f32: i32 = (exp_f64 - 1023) + 127;
    if exp_f32 <= 0 {
        return 0.0;
    }
    if exp_f32 >= 127 {
        return 1.0;
    }
    let mantissa: u32 = u32::try_from(frac_f64 >> 29).unwrap_or(0);
    let exp_bits: u32 = u32::try_from(exp_f32).unwrap_or(0);
    f32::from_bits((exp_bits << 23) | mantissa)
}

impl RenderReferenceRing {
    /// Creates a bounded loopback render-reference ring holding up to `capacity` `10 ms` frames.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let cap: usize = capacity.max(2);
        Self {
            frames: Mutex::new(VecDeque::with_capacity(cap)),
            capacity: cap,
        }
    }

    /// Pushes one `10 ms` render reference frame, dropping the oldest frame if full.
    pub fn push_frame(&self, frame: [f32; DSP_FRAME_SAMPLES_10MS]) {
        let mut guard: MutexGuard<'_, VecDeque<[f32; DSP_FRAME_SAMPLES_10MS]>> =
            self.frames.lock().unwrap_or_else(PoisonError::into_inner);
        while guard.len() >= self.capacity {
            let _old: Option<[f32; DSP_FRAME_SAMPLES_10MS]> = guard.pop_front();
        }
        guard.push_back(frame);
    }

    /// Pops the oldest queued `10 ms` render reference frame for AEC3 analysis.
    #[must_use]
    pub fn pop_frame(&self) -> Option<[f32; DSP_FRAME_SAMPLES_10MS]> {
        let mut guard: MutexGuard<'_, VecDeque<[f32; DSP_FRAME_SAMPLES_10MS]>> =
            self.frames.lock().unwrap_or_else(PoisonError::into_inner);
        guard.pop_front()
    }

    /// Clears all queued render reference frames.
    pub fn clear(&self) {
        let mut guard: MutexGuard<'_, VecDeque<[f32; DSP_FRAME_SAMPLES_10MS]>> =
            self.frames.lock().unwrap_or_else(PoisonError::into_inner);
        guard.clear();
    }
}

/// Decodes interleaved WASAPI raw PCM bytes according to `fmt` and downmixes all channels to
/// normalized mono `f32` samples in `[-1.0, 1.0]`.
pub fn decode_interleaved_to_mono_f32(
    raw: &[u8],
    frame_count: usize,
    fmt: WasapiStreamFormat,
    out_mono: &mut Vec<f32>,
) {
    let channels: usize = usize::from(fmt.channels);
    let block_align: usize = usize::from(fmt.block_align);
    if fmt.sample_rate == 0 || channels == 0 || block_align == 0 || frame_count == 0 {
        return;
    }
    let inv_channels: f32 = 1.0 / f32::from(fmt.channels);
    let sample_stride: usize = match fmt.sample_format {
        WasapiSampleFormat::Float32 | WasapiSampleFormat::Int32 => 4,
        WasapiSampleFormat::Int16 => 2,
        WasapiSampleFormat::Int24 { container_bytes }
            if container_bytes == 3 || container_bytes == 4 =>
        {
            container_bytes
        }
        WasapiSampleFormat::Int24 { .. } => return,
    };
    let Some(min_block): Option<usize> = channels.checked_mul(sample_stride) else {
        return;
    };
    if min_block > block_align {
        return;
    }

    let available_frames: usize = (raw.len() / block_align).min(frame_count);
    out_mono.reserve(available_frames);

    for frame_idx in 0..available_frames {
        let Some(frame_off): Option<usize> = frame_idx.checked_mul(block_align) else {
            break;
        };
        let Some(frame_end): Option<usize> = frame_off.checked_add(block_align) else {
            break;
        };
        let Some(frame_bytes): Option<&[u8]> = raw.get(frame_off..frame_end) else {
            break;
        };

        let mut acc: f32 = 0.0;
        for ch in 0..channels {
            let Some(off): Option<usize> = ch.checked_mul(sample_stride) else {
                break;
            };
            let Some(sample_end): Option<usize> = off.checked_add(sample_stride) else {
                break;
            };
            let Some(bytes): Option<&[u8]> = frame_bytes.get(off..sample_end) else {
                break;
            };
            let val: f32 = decode_channel_sample(bytes, fmt.sample_format);
            acc += val;
        }
        out_mono.push((acc * inv_channels).clamp(-1.0, 1.0));
    }
}

/// Decodes one interleaved channel sample from `bytes` into a normalized `f32` in `[-1.0, 1.0]`.
fn decode_channel_sample(bytes: &[u8], sample_format: WasapiSampleFormat) -> f32 {
    match sample_format {
        WasapiSampleFormat::Float32 => {
            if let Some([b0, b1, b2, b3]) = bytes
                .get(0..4)
                .and_then(|s: &[u8]| <[u8; 4]>::try_from(s).ok())
            {
                let s: f32 = f32::from_le_bytes([b0, b1, b2, b3]);
                if s.is_finite() {
                    s.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            } else {
                0.0
            }
        }
        WasapiSampleFormat::Int16 => {
            if let Some([b0, b1]) = bytes
                .get(0..2)
                .and_then(|s: &[u8]| <[u8; 2]>::try_from(s).ok())
            {
                f32::from(i16::from_le_bytes([b0, b1])) / 32_768.0_f32
            } else {
                0.0
            }
        }
        WasapiSampleFormat::Int24 { container_bytes } => {
            let packed: Option<[u8; 4]> = if container_bytes == 4 {
                bytes
                    .get(0..4)
                    .and_then(|s: &[u8]| <[u8; 4]>::try_from(s).ok())
            } else {
                bytes.get(0..3).map(|s: &[u8]| [0, s[0], s[1], s[2]])
            };
            if let Some(b) = packed {
                let shifted: i32 = i32::from_le_bytes(b) >> 8;
                f32::from(i16::try_from(shifted >> 8).unwrap_or(0)) / 32_768.0_f32
            } else {
                0.0
            }
        }
        WasapiSampleFormat::Int32 => {
            if let Some([b0, b1, b2, b3]) = bytes
                .get(0..4)
                .and_then(|s: &[u8]| <[u8; 4]>::try_from(s).ok())
            {
                let s: i32 = i32::from_le_bytes([b0, b1, b2, b3]);
                f32::from(i16::try_from(s >> 16).unwrap_or(0)) / 32_768.0_f32
            } else {
                0.0
            }
        }
    }
}

/// Validates and parses a Windows COM `WAVEFORMATEX` / `WAVEFORMATEXTENSIBLE` pointer returned by
/// `IAudioClient::GetMixFormat`, rejecting zero/out-of-range sample rates, channels, or block align.
///
/// # Safety
/// `fmt_ptr` must be null or point to a valid `WAVEFORMATEX` buffer returned by WASAPI.
#[cfg(windows)]
pub(crate) unsafe fn parse_wave_format(fmt_ptr: *const WAVEFORMATEX) -> Option<WasapiStreamFormat> {
    if !is_plausible_user_ptr(fmt_ptr, 1) {
        return None;
    }
    // SAFETY: `fmt_ptr` is a verified user-space `WAVEFORMATEX` returned by `IAudioClient::GetMixFormat`.
    let base: WAVEFORMATEX = unsafe { std::ptr::read_unaligned(fmt_ptr) };
    let sample_rate: u32 = base.nSamplesPerSec;
    let channels: u16 = base.nChannels;
    let block_align: u16 = base.nBlockAlign;
    let bits: u16 = base.wBitsPerSample;
    let tag: u16 = base.wFormatTag;

    if !(WASAPI_MIN_SAMPLE_RATE_HZ..=WASAPI_MAX_SAMPLE_RATE_HZ).contains(&sample_rate)
        || channels == 0
        || channels > WASAPI_MAX_CHANNELS
        || block_align == 0
    {
        return None;
    }

    let sample_format: WasapiSampleFormat = match tag {
        WAVE_FORMAT_IEEE_FLOAT_TAG if bits == 32 => WasapiSampleFormat::Float32,
        WAVE_FORMAT_PCM_TAG if bits == 16 => WasapiSampleFormat::Int16,
        WAVE_FORMAT_PCM_TAG if bits == 24 => WasapiSampleFormat::Int24 { container_bytes: 3 },
        WAVE_FORMAT_PCM_TAG if bits == 32 => WasapiSampleFormat::Int32,
        WAVE_FORMAT_EXTENSIBLE_TAG => {
            if usize::from(base.cbSize) < 22 {
                return None;
            }
            // SAFETY: `WAVE_FORMAT_EXTENSIBLE` begins with `WAVEFORMATEX` and `cbSize >= 22`.
            let ext: WAVEFORMATEXTENSIBLE =
                unsafe { std::ptr::read_unaligned(fmt_ptr.cast::<WAVEFORMATEXTENSIBLE>()) };
            let sub_data1: u32 = ext.SubFormat.data1;
            // SAFETY: `Samples` union holds `wValidBitsPerSample` for PCM/float extensible formats.
            let valid_bits: u16 = unsafe { ext.Samples.wValidBitsPerSample };
            if sub_data1 == SUBTYPE_IEEE_FLOAT_DATA1 && bits == 32 {
                WasapiSampleFormat::Float32
            } else if sub_data1 == SUBTYPE_PCM_DATA1 {
                match (bits, valid_bits) {
                    (16, _) => WasapiSampleFormat::Int16,
                    (24, _) => WasapiSampleFormat::Int24 { container_bytes: 3 },
                    (32, 24) => WasapiSampleFormat::Int24 { container_bytes: 4 },
                    (32, _) => WasapiSampleFormat::Int32,
                    _ => return None,
                }
            } else {
                return None;
            }
        }
        _ => return None,
    };

    let sample_stride: usize = match sample_format {
        WasapiSampleFormat::Float32 | WasapiSampleFormat::Int32 => 4,
        WasapiSampleFormat::Int16 => 2,
        WasapiSampleFormat::Int24 { container_bytes } => container_bytes,
    };
    let min_block_align: usize = usize::from(channels).checked_mul(sample_stride)?;
    if usize::from(block_align) < min_block_align {
        return None;
    }

    Some(WasapiStreamFormat {
        sample_rate,
        channels,
        block_align,
        sample_format,
    })
}
