//! Cross-platform PE header validation, user-space pointer guards, and x86-64 branch encoders.

use crate::consts::patch::{
    MAX_USER_SPACE_ADDR, MIN_USER_SPACE_ADDR, PE_DOS_MAGIC, PE_LFANEW_OFFSET, PE_MIN_DOS_BYTES,
    PE_MIN_NT_BYTES, PE_NT_SIGNATURE, PE_OPTIONAL_HEADER_OFFSET, PE_OPT_MAGIC_PE32_PLUS,
    PE_SIZE_OF_IMAGE_OFFSET, TARGET_PROCESS_NAME, X64_JMP_ABS_INDIRECT_LEN,
    X64_JMP_ABS_INDIRECT_PREFIX, X64_JMP_REL32_LEN, X64_JMP_REL32_OPCODE, X64_NOP_BYTE,
};
use crate::structs::patch::DetourError;

/// Checks whether a full executable path or filename matches `DreadHungerServer-Win64-Shipping.exe`
/// case-insensitively.
#[must_use]
pub fn is_target_process_path(path: &str) -> bool {
    let trimmed: &str = path.trim_end_matches('\0');
    let basename: &str = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    basename.eq_ignore_ascii_case(TARGET_PROCESS_NAME)
}

/// Validates that `[addr, addr + span)` lies inside the canonical Windows x64 user-mode address
/// space (`[0x1_0000, 0x0000_7FFF_FFFF_FFFF]`) and satisfies power-of-two `align`.
#[must_use]
pub const fn is_plausible_user_ptr(addr: usize, align: usize, span: usize) -> bool {
    if addr < MIN_USER_SPACE_ADDR || addr > MAX_USER_SPACE_ADDR {
        return false;
    }
    if align == 0 || !align.is_power_of_two() || (addr & (align - 1)) != 0 {
        return false;
    }
    if span == 0 {
        return false;
    }
    let Some(last_byte): Option<usize> = addr.checked_add(span - 1) else {
        return false;
    };
    last_byte <= MAX_USER_SPACE_ADDR
}

/// Checks that `[rva, rva + len)` does not overflow and fits inside `[0, image_size)`.
#[must_use]
pub const fn is_valid_image_rva_range(rva: usize, len: usize, image_size: usize) -> bool {
    if len == 0 {
        return false;
    }
    let Some(end): Option<usize> = rva.checked_add(len) else {
        return false;
    };
    end <= image_size
}

/// Reads a little-endian `u16` from `bytes` at `offset` using checked bounds.
fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let end: usize = offset.checked_add(2)?;
    let slice: &[u8] = bytes.get(offset..end)?;
    let arr: [u8; 2] = slice.try_into().ok()?;
    Some(u16::from_le_bytes(arr))
}

/// Reads a little-endian `u32` from `bytes` at `offset` using checked bounds.
fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end: usize = offset.checked_add(4)?;
    let slice: &[u8] = bytes.get(offset..end)?;
    let arr: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

/// Parses `SizeOfImage` from an in-memory PE32+ header slice using checked indexing only.
#[must_use]
pub fn parse_pe_size_of_image(header_bytes: &[u8]) -> Option<usize> {
    if header_bytes.len() < PE_MIN_DOS_BYTES {
        return None;
    }
    if read_u16_le(header_bytes, 0)? != PE_DOS_MAGIC {
        return None;
    }

    let lfanew_u32: u32 = read_u32_le(header_bytes, PE_LFANEW_OFFSET)?;
    let lfanew: usize = usize::try_from(lfanew_u32).ok()?;
    let nt_end: usize = lfanew.checked_add(PE_MIN_NT_BYTES)?;
    if header_bytes.len() < nt_end {
        return None;
    }

    if read_u32_le(header_bytes, lfanew)? != PE_NT_SIGNATURE {
        return None;
    }

    let opt_base: usize = lfanew.checked_add(PE_OPTIONAL_HEADER_OFFSET)?;
    if read_u16_le(header_bytes, opt_base)? != PE_OPT_MAGIC_PE32_PLUS {
        return None;
    }

    let size_off: usize = opt_base.checked_add(PE_SIZE_OF_IMAGE_OFFSET)?;
    let size_of_image: u32 = read_u32_le(header_bytes, size_off)?;
    usize::try_from(size_of_image).ok()
}

/// Aligns `value` upward to the next multiple of `alignment`.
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

/// Encodes a 5-byte x86-64 `jmp rel32` instruction (`E9 <rel32>`) from `jmp_addr` to `target_addr`.
pub fn encode_jmp_rel32(
    jmp_addr: usize,
    target_addr: usize,
) -> Result<[u8; X64_JMP_REL32_LEN], DetourError> {
    let next_rip: usize = jmp_addr
        .checked_add(X64_JMP_REL32_LEN)
        .ok_or(DetourError::AddressOverflow)?;
    let delta: i128 = i128::try_from(target_addr)
        .map_err(|_err: core::num::TryFromIntError| DetourError::AddressOverflow)?
        - i128::try_from(next_rip)
            .map_err(|_err: core::num::TryFromIntError| DetourError::AddressOverflow)?;
    let rel32: i32 = i32::try_from(delta)
        .map_err(|_err: core::num::TryFromIntError| DetourError::DisplacementOutOfRange)?;
    let rel_bytes: [u8; 4] = rel32.to_le_bytes();
    Ok([
        X64_JMP_REL32_OPCODE,
        rel_bytes[0],
        rel_bytes[1],
        rel_bytes[2],
        rel_bytes[3],
    ])
}

/// Encodes a 14-byte x86-64 absolute indirect jump `jmp qword ptr [rip + 0]; dq target_addr`.
///
/// Works across the entire 64-bit address space without clobbering any register or stack slot.
pub fn encode_jmp_abs_indirect(
    target_addr: usize,
) -> Result<[u8; X64_JMP_ABS_INDIRECT_LEN], DetourError> {
    let target_u64: u64 = u64::try_from(target_addr)
        .map_err(|_err: core::num::TryFromIntError| DetourError::AddressOverflow)?;
    let mut bytes: [u8; X64_JMP_ABS_INDIRECT_LEN] = [0u8; X64_JMP_ABS_INDIRECT_LEN];
    bytes[..X64_JMP_ABS_INDIRECT_PREFIX.len()].copy_from_slice(&X64_JMP_ABS_INDIRECT_PREFIX);
    bytes[X64_JMP_ABS_INDIRECT_PREFIX.len()..].copy_from_slice(&target_u64.to_le_bytes());
    Ok(bytes)
}

/// Encodes a site patch buffer consisting of `jmp rel32` followed by `NOP` padding up to `site_len`.
pub fn encode_detour_site_patch(
    site_addr: usize,
    bridge_addr: usize,
    site_len: usize,
) -> Result<Vec<u8>, DetourError> {
    if site_len < X64_JMP_REL32_LEN {
        return Err(DetourError::OutOfBounds);
    }
    let jmp: [u8; X64_JMP_REL32_LEN] = encode_jmp_rel32(site_addr, bridge_addr)?;
    let mut patch: Vec<u8> = vec![X64_NOP_BYTE; site_len];
    if let Some(dst) = patch.get_mut(..X64_JMP_REL32_LEN) {
        dst.copy_from_slice(&jmp);
    }
    Ok(patch)
}

/// Builds an original-function trampoline consisting of the copied RIP-independent prologue bytes
/// followed by a 14-byte absolute jump back to `target_addr + stolen_prologue.len()`.
pub fn encode_original_trampoline(
    stolen_prologue: &[u8],
    resume_addr: usize,
) -> Result<Vec<u8>, DetourError> {
    if stolen_prologue.is_empty() {
        return Err(DetourError::OutOfBounds);
    }
    let back_jmp: [u8; X64_JMP_ABS_INDIRECT_LEN] = encode_jmp_abs_indirect(resume_addr)?;
    let total_len: usize = stolen_prologue
        .len()
        .checked_add(back_jmp.len())
        .ok_or(DetourError::AddressOverflow)?;
    let mut out: Vec<u8> = Vec::with_capacity(total_len);
    out.extend_from_slice(stolen_prologue);
    out.extend_from_slice(&back_jmp);
    Ok(out)
}
