/// Minimum plausible canonical x64 user-mode virtual address (`64 KiB`).
pub const MIN_PLAUSIBLE_USER_ADDR: usize = 0x0001_0000;
/// Maximum plausible canonical x64 user-mode virtual address (`128 TiB`).
pub const MAX_PLAUSIBLE_USER_ADDR: usize = 0x0000_7FFF_FFFF_FFFF;

/// `ADH_HumanCharacter::IsThrall()` client RVA (`0xDD7560`).
///
/// Reads `DHPlayerState (+0xC40)->bIsThrall (+0x572)` with fallback to `PlayerState (+0x240)`,
/// which `ADH_PlayerState::OnRep_OtherThralls` (`0xEBBD40`) sets to `1` on all Thrall teammates
/// for the local Thrall client while leaving Explorers at `0`.
pub const RVA_HUMAN_CHARACTER_IS_THRALL: usize = 0x00DD_7560;

/// Leading 11-byte machine-code signature of `ADH_HumanCharacter::IsThrall` (`0xDD7560`):
/// `sub rsp, 28h; mov rax, qword ptr [rcx + 0C40h]`.
pub const SIG_HUMAN_CHARACTER_IS_THRALL: &[u8] = &[
    0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
    0x48, 0x8B, 0x81, 0x40, 0x0C, 0x00, 0x00, // mov rax, qword ptr [rcx+0C40h]
];

/// Offset of `UDH_TotemSpell::OnlineCode` (`FString`, 16 bytes) inside `UDH_TotemSpell`.
pub const OFFSET_TOTEM_SPELL_ONLINE_CODE: usize = 0x58;
/// Offset of `UDH_TotemSpell::Caster` (`AActor*`, 8 bytes) inside `UDH_TotemSpell`.
pub const OFFSET_TOTEM_SPELL_CASTER: usize = 0x118;

/// Maximum bounded `FString::ArrayNum` accepted when reading `UDH_TotemSpell::OnlineCode`.
pub const MAX_ONLINE_CODE_UNITS: usize = 64;

/// Exact UTF-16LE `OnlineCode` value of `TS_Transfer_C` (`エネルギー譲渡`) without trailing NUL.
pub const TRANSFER_ONLINE_CODE_UTF16: [u16; 8] = [
    b'T' as u16,
    b'r' as u16,
    b'a' as u16,
    b'n' as u16,
    b's' as u16,
    b'f' as u16,
    b'e' as u16,
    b'r' as u16,
];
