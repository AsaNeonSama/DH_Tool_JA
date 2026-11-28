use crate::consts::patch::{
    ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_CHECK, ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE_LEN,
    ON_DESTROY_CLEAR_STARTED_PREFIX, ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN,
    ON_JOIN_RESET_URI_PROLOGUE, ON_JOIN_RESET_URI_RESTORE, ON_JOIN_RESET_URI_TRAMPOLINE_LEN,
    ON_PARTICIPANTS_KEEP_MEMBERS_CHECK, ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN,
    OWNER_RESET_CHECK_OWNER, OWNER_RESET_EPILOGUE, OWNER_RESET_PROLOGUE,
    OWNER_RESET_TRAMPOLINE_LEN, POST_UPDATE_CHECK_EMPTY, POST_UPDATE_EPILOGUE,
    POST_UPDATE_PREP_GET_GI, POST_UPDATE_PROLOGUE, POST_UPDATE_TRAMPOLINE_LEN,
    SET_LOBBY_ATTR_MAX_LEN_BODY, SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN,
    SET_URI_START_TIME_CONVERT_AND_STORE, SET_URI_START_TIME_EPILOGUE, SET_URI_START_TIME_PROLOGUE,
    SET_URI_START_TIME_TRAMPOLINE_LEN, TRAMPOLINE_CHECK_GI_NONNULL, X64_CALL_MEM_REL32_LEN,
    X64_CALL_REL32_LEN, X64_CALL_REL32_OPCODE, X64_INT3_BYTE, X64_JMP_MEM_REL32_OPCODES,
    X64_JMP_REL32_LEN, X64_JMP_REL32_OPCODE, X64_MOV_RCX_IMM64_PREFIX,
};
use crate::structs::patch::TrampolineError;

/// Computes a checked signed 32-bit RIP-relative displacement from an instruction at
/// `instr_addr` of length `instr_len` bytes to `target_addr`.
pub fn compute_rip_rel32(
    instr_addr: usize,
    instr_len: usize,
    target_addr: usize,
) -> Result<i32, TrampolineError> {
    let next_rip: usize = instr_addr
        .checked_add(instr_len)
        .ok_or(TrampolineError::AddressOverflow)?;
    let target_i128: i128 = i128::try_from(target_addr)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::AddressOverflow)?;
    let next_rip_i128: i128 = i128::try_from(next_rip)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::AddressOverflow)?;
    let delta: i128 = target_i128 - next_rip_i128;
    i32::try_from(delta)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::DisplacementOutOfRange)
}

/// Computes an x86-64 `call rel32` instruction (`E8 <rel32>`) from `call_addr` to `target_addr`.
pub fn encode_call_rel32(
    call_addr: usize,
    target_addr: usize,
) -> Result<[u8; X64_CALL_REL32_LEN], TrampolineError> {
    encode_branch_rel32(X64_CALL_REL32_OPCODE, call_addr, target_addr)
}

/// Computes an x86-64 `jmp rel32` instruction (`E9 <rel32>`) from `jmp_addr` to `target_addr`.
pub fn encode_jmp_rel32(
    jmp_addr: usize,
    target_addr: usize,
) -> Result<[u8; X64_JMP_REL32_LEN], TrampolineError> {
    encode_branch_rel32(X64_JMP_REL32_OPCODE, jmp_addr, target_addr)
}

/// Encodes a 5-byte relative `call`/`jmp` instruction with the specified `opcode`.
fn encode_branch_rel32(
    opcode: u8,
    branch_addr: usize,
    target_addr: usize,
) -> Result<[u8; X64_CALL_REL32_LEN], TrampolineError> {
    let rel32: i32 = compute_rip_rel32(branch_addr, X64_CALL_REL32_LEN, target_addr)?;
    let rel_bytes: [u8; 4] = rel32.to_le_bytes();
    Ok([
        opcode,
        rel_bytes[0],
        rel_bytes[1],
        rel_bytes[2],
        rel_bytes[3],
    ])
}

/// Computes an x86-64 RIP-relative indirect tail jump (`FF 25 <rel32>`,
/// `jmp qword ptr [rip + rel32]`) from `jmp_addr` through `iat_slot_addr`.
pub fn encode_jmp_indirect_rel32(
    jmp_addr: usize,
    iat_slot_addr: usize,
) -> Result<[u8; X64_CALL_MEM_REL32_LEN], TrampolineError> {
    let rel32: i32 = compute_rip_rel32(jmp_addr, X64_CALL_MEM_REL32_LEN, iat_slot_addr)?;
    let rel_bytes: [u8; 4] = rel32.to_le_bytes();
    Ok([
        X64_JMP_MEM_REL32_OPCODES[0],
        X64_JMP_MEM_REL32_OPCODES[1],
        rel_bytes[0],
        rel_bytes[1],
        rel_bytes[2],
        rel_bytes[3],
    ])
}

/// Encodes the 61-byte `RX` trampoline executed from `UDH_OnlineSession::PostUpdate` (`0xE8894B`):
///
/// Calls `FOnlineSessionSettings::Get<FString>` for `SessionSettingURIName`; if the attribute is
/// absent (`al == 0`) or empty (`SessionURI.ArrayNum <= 1`), calls `UDH_GameInstance::ResetURI`
/// on `UDH_GameInstance::GetInstance(rsi)` while preserving the exact boolean return value `al`.
/// When a non-empty server URI is present (during initial join or active play), leaves `+0x570`
/// untouched so deduplication prevents reconnect loops.
pub fn encode_post_update_empty_uri_trampoline(
    trampoline_addr: usize,
    original_get_addr: usize,
    get_game_instance_addr: usize,
    reset_uri_addr: usize,
) -> Result<[u8; POST_UPDATE_TRAMPOLINE_LEN], TrampolineError> {
    let _end: usize = trampoline_addr
        .checked_add(POST_UPDATE_TRAMPOLINE_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;

    let call_get: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x06, original_get_addr)?;
    let call_gi: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x21, get_game_instance_addr)?;
    let call_reset: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x2E, reset_uri_addr)?;

    let mut stub: [u8; POST_UPDATE_TRAMPOLINE_LEN] = [X64_INT3_BYTE; POST_UPDATE_TRAMPOLINE_LEN];
    stub[0x00..0x06].copy_from_slice(&POST_UPDATE_PROLOGUE);
    stub[0x06..0x0B].copy_from_slice(&call_get);
    stub[0x0B..0x1A].copy_from_slice(&POST_UPDATE_CHECK_EMPTY);
    stub[0x1A..0x21].copy_from_slice(&POST_UPDATE_PREP_GET_GI);
    stub[0x21..0x26].copy_from_slice(&call_gi);
    stub[0x26..0x2E].copy_from_slice(&TRAMPOLINE_CHECK_GI_NONNULL);
    stub[0x2E..0x33].copy_from_slice(&call_reset);
    stub[0x33..0x3D].copy_from_slice(&POST_UPDATE_EPILOGUE);
    Ok(stub)
}

/// Encodes the 53-byte `RX` trampoline executed from `UDH_OnlineSession::OnMatchEnded` (`0xE81B59`)
/// and `UDH_OnlineSession::ResetCurrentData` (`0xE8B3A3`):
///
/// Clears `UDH_OnlineSession::bHasGameStarted` (`[rdi + 0x16E] = 0`) for both host and non-host
/// when `rdi != NULL`, then calls `UDH_OnlineSession::IsSessionOwner()`; when returning `true`
/// (host resetting the lobby), calls `UDH_GameInstance::ResetURI` on
/// `UDH_GameInstance::GetInstance(rdi)` and returns `true`. For non-host clients (`false`),
/// returns `false` without prematurely clearing `+0x570` before the host's EOS update clears
/// `SessionSettingURIName`.
pub fn encode_owner_reset_trampoline(
    trampoline_addr: usize,
    is_session_owner_addr: usize,
    get_game_instance_addr: usize,
    reset_uri_addr: usize,
) -> Result<[u8; OWNER_RESET_TRAMPOLINE_LEN], TrampolineError> {
    let _end: usize = trampoline_addr
        .checked_add(OWNER_RESET_TRAMPOLINE_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;

    let call_owner: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x10, is_session_owner_addr)?;
    let call_gi: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x1C, get_game_instance_addr)?;
    let call_reset: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x29, reset_uri_addr)?;

    let mut stub: [u8; OWNER_RESET_TRAMPOLINE_LEN] = [X64_INT3_BYTE; OWNER_RESET_TRAMPOLINE_LEN];
    stub[0x00..0x10].copy_from_slice(&OWNER_RESET_PROLOGUE);
    stub[0x10..0x15].copy_from_slice(&call_owner);
    stub[0x15..0x1C].copy_from_slice(&OWNER_RESET_CHECK_OWNER);
    stub[0x1C..0x21].copy_from_slice(&call_gi);
    stub[0x21..0x29].copy_from_slice(&TRAMPOLINE_CHECK_GI_NONNULL);
    stub[0x29..0x2E].copy_from_slice(&call_reset);
    stub[0x2E..0x35].copy_from_slice(&OWNER_RESET_EPILOGUE);
    Ok(stub)
}

/// Encodes the 91-byte `RX` trampoline executed from `UDH_OnlineSession::SetURI` (`0xE7E386`):
///
/// Calls `FDateTime::UtcNow` (`0x1193830`), converts `FDateTime::Ticks` to Unix UTC seconds
/// `(ticks - 621_355_968_000_000_000) / 10_000_000` (clamped `>= 1` so `STARTUTCDATETIME` is
/// always strictly positive even on skewed system clocks), stores the value into
/// `UDH_OnlineSession::StartUTCDateTime` (`[this + 0x48]`), and invokes
/// `UDH_OnlineSession::Update(this)` (`0xE95760`) so `URI` and `STARTUTCDATETIME` are published
/// atomically in one EOS `UpdateLobby` call.
pub fn encode_set_uri_start_time_trampoline(
    trampoline_addr: usize,
    utc_now_addr: usize,
    update_session_addr: usize,
) -> Result<[u8; SET_URI_START_TIME_TRAMPOLINE_LEN], TrampolineError> {
    let _end: usize = trampoline_addr
        .checked_add(SET_URI_START_TIME_TRAMPOLINE_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;

    let call_utc_now: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x17, utc_now_addr)?;
    let call_update: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x51, update_session_addr)?;

    let mut stub: [u8; SET_URI_START_TIME_TRAMPOLINE_LEN] =
        [X64_INT3_BYTE; SET_URI_START_TIME_TRAMPOLINE_LEN];
    stub[0x00..0x17].copy_from_slice(&SET_URI_START_TIME_PROLOGUE);
    stub[0x17..0x1C].copy_from_slice(&call_utc_now);
    stub[0x1C..0x51].copy_from_slice(&SET_URI_START_TIME_CONVERT_AND_STORE);
    stub[0x51..0x56].copy_from_slice(&call_update);
    stub[0x56..0x5B].copy_from_slice(&SET_URI_START_TIME_EPILOGUE);
    Ok(stub)
}

/// Encodes the 75-byte `RX` trampoline executed from `FOnlineSessionEOS::AddLobbyAttribute`
/// (`0x9CA894`) in Plan B (`feature = "private-uri"`):
///
/// Checks `Options->Attribute->Key` byte-by-byte against ASCII `"URI"` (case-insensitive, exact
/// 3-char match terminated by `'\0'`). On match, sets `Options->Visibility = 1`
/// (`EOS_LAT_PRIVATE`) at `[rdx + 0x10]` so non-members querying EOS cannot see the dedicated
/// server IP before joining the lobby. All other keys keep `0` (`EOS_LAT_PUBLIC`). Preserves
/// `rcx`, `rdx`, stack alignment, and all callee-saved registers, then tail-jumps to the original
/// `EOS_LobbyModification_AddAttribute` IAT slot (`FF 25 <rel32>`).
pub fn encode_add_lobby_attribute_private_uri_trampoline(
    trampoline_addr: usize,
    iat_slot_addr: usize,
) -> Result<[u8; ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE_LEN], TrampolineError> {
    let _end: usize = trampoline_addr
        .checked_add(ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;

    let tail_jmp: [u8; X64_CALL_MEM_REL32_LEN] =
        encode_jmp_indirect_rel32(trampoline_addr + 0x45, iat_slot_addr)?;

    let mut stub: [u8; ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE_LEN] =
        [X64_INT3_BYTE; ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_TRAMPOLINE_LEN];
    stub[0x00..0x45].copy_from_slice(&ADD_LOBBY_ATTRIBUTE_PRIVATE_URI_CHECK);
    stub[0x45..0x4B].copy_from_slice(&tail_jmp);
    Ok(stub)
}

/// Encodes the 98-byte `RX` trampoline replacing the 26-byte `strncpy(..., 0x101)` site inside
/// `FOnlineSessionEOS::SetLobbyAttributes` (`0xA03820..0xA0383A`):
///
/// Loads `buffer_addr` (a separately allocated `PAGE_READWRITE` page) into `rcx`, updates
/// `EOS_Lobby_AttributeData::Value.AsUtf8` at `[rbp + 0x80]`, copies up to `1000` UTF-8 bytes
/// from `[rax + 0x88]` (`FTCHARToUTF8::Get()`) without splitting any multi-byte UTF-8 sequence,
/// NUL-terminates the result, returns `buffer_addr` in `rax`, and returns to `0xA0383A`.
pub fn encode_set_lobby_attributes_max_len_trampoline(
    buffer_addr: usize,
) -> Result<[u8; SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN], TrampolineError> {
    if buffer_addr == 0 {
        return Err(TrampolineError::AddressOverflow);
    }
    let buf_u64: u64 = u64::try_from(buffer_addr)
        .map_err(|_err: std::num::TryFromIntError| TrampolineError::AddressOverflow)?;
    let buf_bytes: [u8; 8] = buf_u64.to_le_bytes();

    let mut stub: [u8; SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN] =
        [X64_INT3_BYTE; SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN];
    stub[0x00..0x02].copy_from_slice(&X64_MOV_RCX_IMM64_PREFIX);
    stub[0x02..0x0A].copy_from_slice(&buf_bytes);
    stub[0x0A..0x62].copy_from_slice(&SET_LOBBY_ATTR_MAX_LEN_BODY);
    Ok(stub)
}

/// Encodes the 17-byte `RX` trampoline executed from `UDH_OnlineSession::OnDestroySessionComplete`
/// (`0xE7EDC9`):
///
/// Clears `UDH_OnlineSession::bHasGameStarted` (`[rcx + 0x16E] = 0`) when `rcx != NULL`, then
/// tail-jumps directly to `original_callee_addr` (`0xF072B0`).
pub fn encode_on_destroy_clear_started_trampoline(
    trampoline_addr: usize,
    original_callee_addr: usize,
) -> Result<[u8; ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN], TrampolineError> {
    let _end: usize = trampoline_addr
        .checked_add(ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;

    let tail_jmp: [u8; X64_JMP_REL32_LEN] =
        encode_jmp_rel32(trampoline_addr + 0x0C, original_callee_addr)?;

    let mut stub: [u8; ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN] =
        [X64_INT3_BYTE; ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN];
    stub[0x00..0x0C].copy_from_slice(&ON_DESTROY_CLEAR_STARTED_PREFIX);
    stub[0x0C..0x11].copy_from_slice(&tail_jmp);
    Ok(stub)
}

/// Encodes the 41-byte `RX` trampoline executed from `UDH_OnlineSession::OnJoinSessionComplete`
/// (`0xE815D7`):
///
/// Preserves `UDH_OnlineSession* this` (`rcx`), calls `UDH_GameInstance::GetInstance(this)` and
/// `UDH_GameInstance::ResetURI(gi)` when non-null to clear stale `LastServerURI` (`+0x570`) once
/// per successful join, restores `rcx` and stack alignment, and tail-jumps to
/// `UDH_OnlineSession::Update(this)` (`0xE95760`).
pub fn encode_on_join_reset_uri_trampoline(
    trampoline_addr: usize,
    get_game_instance_addr: usize,
    reset_uri_addr: usize,
    update_session_addr: usize,
) -> Result<[u8; ON_JOIN_RESET_URI_TRAMPOLINE_LEN], TrampolineError> {
    let _end: usize = trampoline_addr
        .checked_add(ON_JOIN_RESET_URI_TRAMPOLINE_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;

    let call_gi: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x09, get_game_instance_addr)?;
    let call_reset: [u8; X64_CALL_REL32_LEN] =
        encode_call_rel32(trampoline_addr + 0x16, reset_uri_addr)?;
    let tail_jmp: [u8; X64_JMP_REL32_LEN] =
        encode_jmp_rel32(trampoline_addr + 0x24, update_session_addr)?;

    let mut stub: [u8; ON_JOIN_RESET_URI_TRAMPOLINE_LEN] =
        [X64_INT3_BYTE; ON_JOIN_RESET_URI_TRAMPOLINE_LEN];
    stub[0x00..0x09].copy_from_slice(&ON_JOIN_RESET_URI_PROLOGUE);
    stub[0x09..0x0E].copy_from_slice(&call_gi);
    stub[0x0E..0x16].copy_from_slice(&TRAMPOLINE_CHECK_GI_NONNULL);
    stub[0x16..0x1B].copy_from_slice(&call_reset);
    stub[0x1B..0x24].copy_from_slice(&ON_JOIN_RESET_URI_RESTORE);
    stub[0x24..0x29].copy_from_slice(&tail_jmp);
    Ok(stub)
}

/// Encodes the 20-byte `RX` trampoline executed from
/// `UDH_OnlineSession::OnSessionParticipantsChange` (`0xE85B28`):
///
/// Inspects `UDH_OnlineSession::StartUTCDateTime` (`[rcx + 0x48]`). If non-zero (match already
/// started), returns `false` (`al = 0`) so leaving players are NOT erased from EOS `MEMBERS`;
/// otherwise tail-jumps to `IsLobbyMap(this)` (`0xF0AF50`).
pub fn encode_on_participants_keep_members_trampoline(
    trampoline_addr: usize,
    is_lobby_map_addr: usize,
) -> Result<[u8; ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN], TrampolineError> {
    let _end: usize = trampoline_addr
        .checked_add(ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN)
        .ok_or(TrampolineError::AddressOverflow)?;

    let tail_jmp: [u8; X64_JMP_REL32_LEN] =
        encode_jmp_rel32(trampoline_addr + 0x0F, is_lobby_map_addr)?;

    let mut stub: [u8; ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN] =
        [X64_INT3_BYTE; ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN];
    stub[0x00..0x0F].copy_from_slice(&ON_PARTICIPANTS_KEEP_MEMBERS_CHECK);
    stub[0x0F..0x14].copy_from_slice(&tail_jmp);
    Ok(stub)
}
