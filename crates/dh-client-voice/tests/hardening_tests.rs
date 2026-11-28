use std::ffi::c_void;
use std::sync::Arc;

use dh_voice_client::consts::dsp::DSP_FRAME_SAMPLES_10MS;
use dh_voice_client::consts::ue4::{USER_SPACE_MAX_ADDR, USER_SPACE_MIN_ADDR};
use dh_voice_client::hooks::ptr_guard::checked_member_addr;
use dh_voice_client::hooks::ue4_bridge::fstring_to_utf16_vec;
use dh_voice_client::{
    decode_interleaved_to_mono_f32, is_plausible_user_addr, is_plausible_user_ptr,
    parse_pe_size_of_image, FString, LinearResampler, OpusApiTable, OpusError, RenderReferenceRing,
    WasapiSampleFormat, WasapiStreamFormat,
};

#[test]
fn user_space_pointer_guards_reject_null_kernel_unaligned_and_overflow() {
    // Null and low guard-page addresses (< 64 KiB)
    assert!(!is_plausible_user_addr(0, 1));
    assert!(!is_plausible_user_addr(0x0000_FFFF, 1));
    assert!(!is_plausible_user_ptr(std::ptr::null::<u8>(), 1));

    // Canonical user-space bounds and alignment
    assert!(is_plausible_user_addr(USER_SPACE_MIN_ADDR, 8));
    assert!(!is_plausible_user_addr(USER_SPACE_MIN_ADDR + 1, 8));
    assert!(is_plausible_user_addr(USER_SPACE_MIN_ADDR + 1, 1));
    assert!(is_plausible_user_addr(USER_SPACE_MAX_ADDR, 1));
    assert!(!is_plausible_user_addr(USER_SPACE_MAX_ADDR, 8));

    // Kernel-space / non-canonical addresses
    assert!(!is_plausible_user_addr(USER_SPACE_MAX_ADDR + 1, 1));
    assert!(!is_plausible_user_addr(usize::MAX, 1));

    // Non-power-of-two alignment rejected
    assert!(!is_plausible_user_addr(USER_SPACE_MIN_ADDR, 3));

    // Overflowing member offset rejected
    let near_top: *const c_void = (USER_SPACE_MAX_ADDR - 4) as *const c_void;
    assert_eq!(checked_member_addr(near_top, 16, 1), None);
    assert_eq!(
        checked_member_addr(USER_SPACE_MIN_ADDR as *const c_void, 0x20, 8),
        Some(USER_SPACE_MIN_ADDR + 0x20)
    );
}

#[test]
fn fstring_guard_rejects_corrupt_pointers_and_bounds() {
    let mut valid_buf: [u16; 4] = [u16::from(b'A'), u16::from(b'B'), u16::from(b'C'), 0];

    let valid: FString = FString {
        data: valid_buf.as_mut_ptr(),
        num: 4,
        max: 4,
    };
    // SAFETY: `valid_buf` is a live NUL-terminated UTF-16 stack slice of 4 code units.
    let valid_res: Option<Vec<u16>> = unsafe { fstring_to_utf16_vec(&valid) };
    assert_eq!(
        valid_res,
        Some(vec![u16::from(b'A'), u16::from(b'B'), u16::from(b'C')])
    );

    // Null pointer
    let null_str: FString = FString {
        data: std::ptr::null_mut(),
        num: 4,
        max: 4,
    };
    // SAFETY: Null pointer is rejected before dereference.
    assert_eq!(unsafe { fstring_to_utf16_vec(&null_str) }, None);

    // `max < num` corruption
    let bad_cap: FString = FString {
        data: valid_buf.as_mut_ptr(),
        num: 4,
        max: 2,
    };
    // SAFETY: Corrupt `max < num` is rejected before dereference.
    assert_eq!(unsafe { fstring_to_utf16_vec(&bad_cap) }, None);

    // Empty / NUL-only (`num <= 1`)
    let empty_str: FString = FString {
        data: valid_buf.as_mut_ptr(),
        num: 1,
        max: 4,
    };
    // SAFETY: `num <= 1` is rejected before dereference.
    assert_eq!(unsafe { fstring_to_utf16_vec(&empty_str) }, None);

    // Oversized length (> MAX_UE4_UID_UTF16_LEN)
    let huge_str: FString = FString {
        data: valid_buf.as_mut_ptr(),
        num: 1024,
        max: 1024,
    };
    // SAFETY: Oversized length is rejected before dereference.
    assert_eq!(unsafe { fstring_to_utf16_vec(&huge_str) }, None);

    // Unaligned pointer
    let unaligned: FString = FString {
        data: (USER_SPACE_MIN_ADDR + 1) as *mut u16,
        num: 4,
        max: 4,
    };
    // SAFETY: Unaligned pointer is rejected before dereference.
    assert_eq!(unsafe { fstring_to_utf16_vec(&unaligned) }, None);
}

#[test]
fn wasapi_decoders_and_resampler_handle_corrupt_inputs_without_panicking() {
    // Zero sample rate / zero channels / zero block_align / truncated buffer / invalid Int24
    let mut out: Vec<f32> = Vec::new();
    let corrupt_formats: [WasapiStreamFormat; 4] = [
        WasapiStreamFormat {
            sample_rate: 0,
            channels: 2,
            block_align: 4,
            sample_format: WasapiSampleFormat::Int16,
        },
        WasapiStreamFormat {
            sample_rate: 48_000,
            channels: 0,
            block_align: 4,
            sample_format: WasapiSampleFormat::Int16,
        },
        WasapiStreamFormat {
            sample_rate: 48_000,
            channels: 2,
            block_align: 0,
            sample_format: WasapiSampleFormat::Int16,
        },
        WasapiStreamFormat {
            sample_rate: 48_000,
            channels: 1,
            block_align: 8,
            sample_format: WasapiSampleFormat::Int24 { container_bytes: 5 },
        },
    ];
    for fmt in corrupt_formats {
        decode_interleaved_to_mono_f32(&[0u8; 64], 8, fmt, &mut out);
        assert_eq!(out, Vec::<f32>::new());
    }

    // Truncated byte slice with inflated frame_count must not panic or read out of bounds
    decode_interleaved_to_mono_f32(
        &[0u8; 3],
        100,
        WasapiStreamFormat {
            sample_rate: 48_000,
            channels: 2,
            block_align: 4,
            sample_format: WasapiSampleFormat::Int16,
        },
        &mut out,
    );
    assert_eq!(out, Vec::<f32>::new());

    // Zero sample rates in LinearResampler must not divide by zero
    let mut resampler: LinearResampler = LinearResampler::new(0, 0);
    resampler.process(&[0.5, -0.5], &mut out);
    assert_eq!(out, vec![0.5, -0.5]);
}

#[test]
fn opus_and_pe_parsers_reject_invalid_bases_and_truncated_headers() {
    // Null / unaligned / zero-size image bases rejected cleanly without dereferencing
    // SAFETY: Invalid module bases are rejected by `is_plausible_user_addr` before any read.
    let null_res: Result<OpusApiTable, OpusError> =
        unsafe { OpusApiTable::resolve_from_client_image(0, 0x1000_0000) };
    assert!(matches!(null_res, Err(OpusError::SignatureMismatch)));
    // SAFETY: Unaligned module base is rejected before any read.
    let unaligned_res: Result<OpusApiTable, OpusError> =
        unsafe { OpusApiTable::resolve_from_client_image(USER_SPACE_MIN_ADDR + 1, 0x1000_0000) };
    assert!(matches!(unaligned_res, Err(OpusError::SignatureMismatch)));
    // SAFETY: Zero image size is rejected before any read.
    let zero_size_res: Result<OpusApiTable, OpusError> =
        unsafe { OpusApiTable::resolve_from_client_image(USER_SPACE_MIN_ADDR, 0) };
    assert!(matches!(zero_size_res, Err(OpusError::SignatureMismatch)));

    // Truncated / non-MZ / invalid e_lfanew PE headers return None cleanly
    assert_eq!(parse_pe_size_of_image(&[]), None);
    assert_eq!(parse_pe_size_of_image(&[0u8; 64]), None);
    let mut bad_lfanew: [u8; 128] = [0u8; 128];
    bad_lfanew[0] = b'M';
    bad_lfanew[1] = b'Z';
    bad_lfanew[0x3C..0x40].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    assert_eq!(parse_pe_size_of_image(&bad_lfanew), None);
}

#[test]
fn render_reference_ring_remains_usable_across_threads() {
    let ring: Arc<RenderReferenceRing> = Arc::new(RenderReferenceRing::new(4));
    let worker_ring: Arc<RenderReferenceRing> = Arc::clone(&ring);
    let handle: std::thread::JoinHandle<()> = std::thread::spawn(move || {
        worker_ring.push_frame([0.25; DSP_FRAME_SAMPLES_10MS]);
    });
    handle.join().expect("worker push succeeds");
    assert_eq!(ring.pop_frame().expect("frame queued")[0], 0.25);
}
