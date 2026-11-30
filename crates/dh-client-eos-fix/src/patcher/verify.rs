use crate::consts::patch::{
    PE_DOS_MAGIC, PE_LFANEW_OFFSET, PE_MIN_DOS_BYTES, PE_MIN_NT_BYTES, PE_NT_SIGNATURE,
    PE_OPTIONAL_HEADER_OFFSET, PE_OPT_MAGIC_PE32_PLUS, PE_SIZE_OF_IMAGE_OFFSET,
    TARGET_PROCESS_NAME,
};
#[cfg(windows)]
use crate::structs::patch::PatchReport;
use crate::structs::patch::{BytePatch, PatchOutcome};

/// Checks whether a full executable path or filename matches `DreadHunger-Win64-Shipping.exe`
/// case-insensitively.
#[must_use]
pub fn is_target_process_path(path: &str) -> bool {
    let trimmed: &str = path.trim_end_matches('\0');
    let basename: &str = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    basename.eq_ignore_ascii_case(TARGET_PROCESS_NAME)
}

/// Parses `SizeOfImage` from an in-memory PE32+ image header slice.
///
/// Rejects truncated, malformed, non-PE32+, or impossibly small (`size_of_image < nt_end`)
/// headers.
#[must_use]
pub fn parse_pe_size_of_image(header_bytes: &[u8]) -> Option<usize> {
    if header_bytes.len() < PE_MIN_DOS_BYTES {
        return None;
    }
    let dos_magic: u16 = read_u16_le(header_bytes, 0)?;
    if dos_magic != PE_DOS_MAGIC {
        return None;
    }

    let lfanew_u32: u32 = read_u32_le(header_bytes, PE_LFANEW_OFFSET)?;
    let lfanew: usize = usize::try_from(lfanew_u32).ok()?;
    let nt_end: usize = lfanew.checked_add(PE_MIN_NT_BYTES)?;
    if header_bytes.len() < nt_end {
        return None;
    }

    let nt_sig: u32 = read_u32_le(header_bytes, lfanew)?;
    if nt_sig != PE_NT_SIGNATURE {
        return None;
    }

    let opt_base: usize = lfanew.checked_add(PE_OPTIONAL_HEADER_OFFSET)?;
    let opt_magic: u16 = read_u16_le(header_bytes, opt_base)?;
    if opt_magic != PE_OPT_MAGIC_PE32_PLUS {
        return None;
    }

    let size_off: usize = opt_base.checked_add(PE_SIZE_OF_IMAGE_OFFSET)?;
    let size_of_image_u32: u32 = read_u32_le(header_bytes, size_off)?;
    let size_of_image: usize = usize::try_from(size_of_image_u32).ok()?;
    if size_of_image < nt_end {
        return None;
    }
    Some(size_of_image)
}

/// Reads a little-endian `u16` at `offset` with bounds checking.
fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let end: usize = offset.checked_add(2)?;
    let slice: &[u8] = bytes.get(offset..end)?;
    let arr: [u8; 2] = [slice[0], slice[1]];
    Some(u16::from_le_bytes(arr))
}

/// Reads a little-endian `u32` at `offset` with bounds checking.
fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end: usize = offset.checked_add(4)?;
    let slice: &[u8] = bytes.get(offset..end)?;
    let arr: [u8; 4] = [slice[0], slice[1], slice[2], slice[3]];
    Some(u32::from_le_bytes(arr))
}

/// Resolves `module_base + rva` after verifying that `[rva, rva + len)` lies strictly within
/// `0..=image_size`, `len > 0`, `module_base != 0`, and `module_base + rva + len` does not
/// overflow `usize`.
#[must_use]
pub fn resolve_checked_image_range(
    module_base: usize,
    image_size: usize,
    rva: usize,
    len: usize,
) -> Option<usize> {
    if module_base == 0 || image_size == 0 || len == 0 {
        return None;
    }
    let end_rva: usize = rva.checked_add(len)?;
    if end_rva > image_size {
        return None;
    }
    let start_addr: usize = module_base.checked_add(rva)?;
    let _end_addr: usize = start_addr.checked_add(len)?;
    Some(start_addr)
}

/// Resolves a single target RVA (`rva < image_size`) inside a mapped PE image.
#[must_use]
pub fn resolve_checked_image_rva(
    module_base: usize,
    image_size: usize,
    rva: usize,
) -> Option<usize> {
    resolve_checked_image_range(module_base, image_size, rva, 1)
}

/// Aligns `value` upward to the next multiple of `alignment` (power of two or positive integer).
#[must_use]
pub fn align_up(value: usize, alignment: usize) -> Option<usize> {
    if alignment == 0 {
        return None;
    }
    let rem: usize = value % alignment;
    if rem == 0 {
        Some(value)
    } else {
        value.checked_add(alignment - rem)
    }
}

/// Aligns `value` downward to a multiple of `alignment`.
#[must_use]
pub fn align_down(value: usize, alignment: usize) -> Option<usize> {
    if alignment == 0 {
        return None;
    }
    Some(value - (value % alignment))
}

/// Verifies and applies a single direct byte patch against a mutable memory buffer.
///
/// This pure helper is used by tests to validate exact byte-matching and idempotency logic.
#[must_use]
pub fn apply_direct_patch_in_buffer(buffer: &mut [u8], patch: &BytePatch) -> PatchOutcome {
    if patch.expected.is_empty() || patch.expected.len() != patch.replacement.len() {
        return PatchOutcome::SignatureMismatch;
    }
    let Some(end): Option<usize> = patch.rva.checked_add(patch.expected.len()) else {
        return PatchOutcome::OutOfBounds;
    };
    let Some(slice): Option<&mut [u8]> = buffer.get_mut(patch.rva..end) else {
        return PatchOutcome::OutOfBounds;
    };
    if slice == patch.replacement {
        return PatchOutcome::AlreadyApplied;
    }
    if slice != patch.expected {
        return PatchOutcome::SignatureMismatch;
    }
    slice.copy_from_slice(patch.replacement);
    PatchOutcome::Applied
}

/// Updates the aggregate `PatchReport` counters for a single patch outcome.
#[cfg(windows)]
pub(crate) fn record_outcome(report: &mut PatchReport, outcome: PatchOutcome) {
    match outcome {
        PatchOutcome::Applied => {
            report.applied += 1;
        }
        PatchOutcome::AlreadyApplied => {
            report.already_applied += 1;
        }
        PatchOutcome::OutOfBounds | PatchOutcome::SignatureMismatch | PatchOutcome::MemoryError => {
            report.skipped += 1;
        }
    }
}
