use crate::structs::patch::DetourSpec;

/// Target Dread Hunger Windows client executable name verified before patching.
pub const TARGET_CLIENT_EXE_NAME: &str = "DreadHunger-Win64-Shipping.exe";

/// PE DOS header signature (`MZ`).
pub const PE_DOS_SIGNATURE: u16 = 0x5A4D;
/// Minimum DOS header byte length required to read `e_lfanew`.
pub const PE_DOS_HEADER_MIN_LEN: usize = 0x40;
/// Offset of `e_lfanew` inside `IMAGE_DOS_HEADER`.
pub const PE_DOS_LFANEW_OFFSET: usize = 0x3C;
/// PE NT header signature (`PE\0\0`).
pub const PE_NT_SIGNATURE: u32 = 0x0000_4550;
/// Offset of `IMAGE_OPTIONAL_HEADER64` relative to `IMAGE_NT_HEADERS64`.
pub const PE_OPTIONAL_HEADER_OFFSET: usize = 0x18;
/// Minimum optional header length required to read `SizeOfImage`.
pub const PE_OPTIONAL_HEADER_MIN_LEN: usize = 0x3C;
/// Magic value for PE32+ (`IMAGE_NT_OPTIONAL_HDR64_MAGIC`).
pub const PE_OPTIONAL_HDR64_MAGIC: u16 = 0x020B;
/// Offset of `SizeOfImage` inside `IMAGE_OPTIONAL_HEADER64`.
pub const PE_OPT_SIZE_OF_IMAGE_OFFSET: usize = 0x38;
/// Leading PE header span read when validating `SizeOfImage`.
pub const PE_HEADER_PROBE_LEN: usize = 0x1000;

/// Single private trampoline page allocation size (`4 KiB`).
pub const TRAMPOLINE_ALLOC_SIZE: usize = 0x1000;
/// Alignment between generated trampoline stubs.
pub const TRAMPOLINE_SLOT_ALIGN: usize = 16;
/// Maximum search distance from `module_base` so `jmp rel32` always stays in range.
pub const TRAMPOLINE_MAX_DISTANCE: usize = 0x7000_0000;
/// Fallback Windows virtual allocation granularity (`64 KiB`).
pub const DEFAULT_ALLOC_GRANULARITY: usize = 0x10000;

/// x86-64 `jmp rel32` opcode (`E9`).
pub const X64_JMP_REL32_OPCODE: u8 = 0xE9;
/// Byte length of x86-64 `jmp rel32`.
pub const X64_JMP_REL32_LEN: usize = 5;
/// Register-preserving 6-byte `jmp qword ptr [rip + 0]` prefix.
pub const X64_JMP_ABS_RIP0_PREFIX: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
/// Byte length of `jmp qword ptr [rip + 0]; dq target_addr`.
pub const X64_ABS_JMP_LEN: usize = 14;
/// x86-64 `nop` byte used to pad stolen prologue bytes past `jmp rel32`.
pub const X64_NOP_BYTE: u8 = 0x90;
/// x86-64 `int 3` filler byte for unused trampoline page space.
pub const X64_INT3_BYTE: u8 = 0xCC;

/// `UDH_TotemSpell::IsValidCastingTarget(const AActor* Target)` RVA (`0xEED5C0`, `vtable + 0x278`).
pub const RVA_TOTEM_SPELL_IS_VALID_CASTING_TARGET: usize = 0x00EE_D5C0;

/// Leading 15-byte RIP-independent prologue of `UDH_TotemSpell::IsValidCastingTarget`:
/// `mov [rsp+8], rbx; mov [rsp+10h], rbp; mov [rsp+18h], rsi`.
pub const PROLOGUE_TOTEM_SPELL_IS_VALID_CASTING_TARGET: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x48, 0x89, 0x6C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbp
    0x48, 0x89, 0x74, 0x24, 0x18, // mov qword ptr [rsp+18h], rsi
];

/// Detour specification for `UDH_TotemSpell::IsValidCastingTarget` (`0xEED5C0`).
pub const DETOUR_TOTEM_SPELL_IS_VALID_CASTING_TARGET: DetourSpec = DetourSpec {
    name: "UDH_TotemSpell::IsValidCastingTarget",
    rva: RVA_TOTEM_SPELL_IS_VALID_CASTING_TARGET,
    expected_prologue: PROLOGUE_TOTEM_SPELL_IS_VALID_CASTING_TARGET,
};
