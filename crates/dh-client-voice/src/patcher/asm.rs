use crate::consts::patch::{
    EOS_RECV_GUARD_CHECK, EOS_RECV_GUARD_STUB_LEN, X64_ABS_JMP_LEN, X64_INT3_BYTE,
    X64_JMP_ABS_RIP0_PREFIX, X64_JMP_REL32_LEN, X64_JMP_REL32_OPCODE, X64_MOV_RAX_IMM64_PREFIX,
};
use crate::structs::patch::TrampolineError;

/// Computes an x86-64 `jmp rel32` instruction (`E9 <rel32>`) from `jmp_addr` to `target_addr`.
pub fn encode_jmp_rel32(
    jmp_addr: usize,
    target_addr: usize,
) -> Result<[u8; X64_JMP_REL32_LEN], TrampolineError> {
    let next_rip: usize = jmp_addr
        .checked_add(X64_JMP_REL32_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;
    let delta: i128 = i128::try_from(target_addr)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::AddressOverflow)?
        - i128::try_from(next_rip)
            .map_err(|_err: std::num::TryFromIntError| TrampolineError::AddressOverflow)?;
    let rel32: i32 = i32::try_from(delta)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::DisplacementOutOfRange)?;
    let rel_bytes: [u8; 4] = rel32.to_le_bytes();
    Ok([
        X64_JMP_REL32_OPCODE,
        rel_bytes[0],
        rel_bytes[1],
        rel_bytes[2],
        rel_bytes[3],
    ])
}

/// Encodes a register-preserving 14-byte absolute jump (`jmp qword ptr [rip + 0]; dq target_addr`).
pub fn encode_abs_jmp_stub(target_addr: usize) -> Result<[u8; X64_ABS_JMP_LEN], TrampolineError> {
    let target_u64: u64 = u64::try_from(target_addr)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::AddressOverflow)?;
    let mut stub: [u8; X64_ABS_JMP_LEN] = [0u8; X64_ABS_JMP_LEN];
    stub[..6].copy_from_slice(&X64_JMP_ABS_RIP0_PREFIX);
    stub[6..].copy_from_slice(&target_u64.to_le_bytes());
    Ok(stub)
}

/// Encodes an original-call trampoline (`stolen_prologue` + 14-byte absolute jump to `resume_addr`).
pub fn encode_original_trampoline(
    stolen_prologue: &[u8],
    resume_addr: usize,
) -> Result<Vec<u8>, TrampolineError> {
    let abs_jmp: [u8; X64_ABS_JMP_LEN] = encode_abs_jmp_stub(resume_addr)?;
    let total_len: usize = stolen_prologue
        .len()
        .checked_add(X64_ABS_JMP_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;
    let mut bytes: Vec<u8> = Vec::with_capacity(total_len);
    bytes.extend_from_slice(stolen_prologue);
    bytes.extend_from_slice(&abs_jmp);
    Ok(bytes)
}

/// Encodes the 40-byte zero-overhead guard stub for
/// `FEOSPlusVoiceChatUser::OnVoiceChatBeforeRecvAudioRendered` (`0xA2DC70`):
/// returns immediately when `*(flag_addr as *const u8) != 0`; otherwise executes the stolen
/// 10-byte prologue and jumps directly back to `resume_addr` (`0xA2DC7A`) without touching any
/// arguments or stack slots.
pub fn encode_eos_recv_guard_stub(
    flag_addr: usize,
    expected_prologue: &[u8; 10],
    resume_addr: usize,
) -> Result<[u8; EOS_RECV_GUARD_STUB_LEN], TrampolineError> {
    let flag_u64: u64 = u64::try_from(flag_addr)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::AddressOverflow)?;
    let abs_resume: [u8; X64_ABS_JMP_LEN] = encode_abs_jmp_stub(resume_addr)?;

    let mut stub: [u8; EOS_RECV_GUARD_STUB_LEN] = [X64_INT3_BYTE; EOS_RECV_GUARD_STUB_LEN];
    stub[0..2].copy_from_slice(&X64_MOV_RAX_IMM64_PREFIX);
    stub[2..10].copy_from_slice(&flag_u64.to_le_bytes());
    stub[10..16].copy_from_slice(&EOS_RECV_GUARD_CHECK);
    stub[16..26].copy_from_slice(expected_prologue);
    stub[26..40].copy_from_slice(&abs_resume);
    Ok(stub)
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
