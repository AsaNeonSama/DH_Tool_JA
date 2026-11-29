use crate::structs::patch::{BytePatchSpec, DetourSpec};

/// Target Dread Hunger Windows client executable basename (ASCII case-insensitive match).
pub const TARGET_CLIENT_EXE_NAME: &str = "DreadHunger-Win64-Shipping.exe";

/// DOS MZ magic signature (`"MZ"` in little-endian).
pub const PE_DOS_SIGNATURE: u16 = 0x5A4D;
/// PE NT headers signature (`"PE\0\0"` in little-endian).
pub const PE_NT_SIGNATURE: u32 = 0x0000_4550;
/// PE32+ (x86-64) optional header magic.
pub const PE_OPTIONAL_HDR64_MAGIC: u16 = 0x020B;
/// Byte offset of `e_lfanew` inside `IMAGE_DOS_HEADER`.
pub const PE_DOS_LFANEW_OFFSET: usize = 0x3C;
/// Minimum byte size of `IMAGE_DOS_HEADER`.
pub const PE_DOS_HEADER_MIN_LEN: usize = 0x40;
/// Offset of `OptionalHeader` relative to the PE signature.
pub const PE_OPTIONAL_HEADER_OFFSET: usize = 0x18;
/// Offset of `SizeOfImage` relative to `OptionalHeader`.
pub const PE_OPT_SIZE_OF_IMAGE_OFFSET: usize = 0x38;
/// Minimum required bytes in `OptionalHeader` to read `SizeOfImage`.
pub const PE_OPTIONAL_HEADER_MIN_LEN: usize = 0x40;

/// Maximum byte distance (`1.5 GiB`) when searching for a nearby `rel32` trampoline page.
pub const TRAMPOLINE_MAX_DISTANCE: usize = 0x6000_0000;
/// Fallback Windows virtual allocation granularity (`64 KiB`).
pub const DEFAULT_ALLOC_GRANULARITY: usize = 0x1_0000;
/// Committed private trampoline page size (`4 KiB`).
pub const TRAMPOLINE_ALLOC_SIZE: usize = 0x1000;
/// Alignment in bytes for each code stub placed inside the trampoline page.
pub const TRAMPOLINE_SLOT_ALIGN: usize = 16;

/// x86-64 near relative jump opcode (`jmp rel32`).
pub const X64_JMP_REL32_OPCODE: u8 = 0xE9;
/// Byte length of an x86-64 `jmp rel32` instruction.
pub const X64_JMP_REL32_LEN: usize = 5;
/// Prefix bytes for an x86-64 RIP-relative indirect absolute jump (`jmp qword ptr [rip + 0]`).
pub const X64_JMP_ABS_RIP0_PREFIX: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
/// Byte length of an x86-64 `jmp qword ptr [rip + 0]; dq imm64` absolute jump stub.
pub const X64_ABS_JMP_LEN: usize = 14;
/// x86-64 single-byte `nop` padding opcode.
pub const X64_NOP_BYTE: u8 = 0x90;
/// x86-64 `int3` filler byte for unused trampoline page space.
pub const X64_INT3_BYTE: u8 = 0xCC;

/// Client RVA of `UGameEngine::Init(IEngineLoop* InEngineLoop)`.
pub const RVA_UGAMEENGINE_INIT: usize = 0x028E_1AA0;

/// Expected RIP-independent 10-byte entry prologue of `UGameEngine::Init` (`0x028E_1AA0`):
/// `mov [rsp+10h], rbx` (`48 89 5C 24 10`) + `mov [rsp+18h], rsi` (`48 89 74 24 18`).
pub const PROLOGUE_UGAMEENGINE_INIT: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
    0x48, 0x89, 0x74, 0x24, 0x18, // mov qword ptr [rsp+18h], rsi
];

/// Detour specification for `UGameEngine::Init`.
pub const DETOUR_UGAMEENGINE_INIT: DetourSpec = DetourSpec {
    name: "UGameEngine::Init",
    rva: RVA_UGAMEENGINE_INIT,
    expected_prologue: PROLOGUE_UGAMEENGINE_INIT,
};

/// Client RVA of `APlayerController::BeginPlay()`.
pub const RVA_APLAYERCONTROLLER_BEGINPLAY: usize = 0x02B5_EC40;

/// Expected RIP-independent 14-byte entry prologue of `APlayerController::BeginPlay` (`0x02B5_EC40`):
/// `push rdi; sub rsp, 60h; mov [rsp+78h], rsi; mov rdi, rcx`.
pub const PROLOGUE_APLAYERCONTROLLER_BEGINPLAY: &[u8] = &[
    0x40, 0x57, // push rdi
    0x48, 0x83, 0xEC, 0x60, // sub rsp, 60h
    0x48, 0x89, 0x74, 0x24, 0x78, // mov qword ptr [rsp+78h], rsi
    0x48, 0x8B, 0xF9, // mov rdi, rcx
];

/// Detour specification for `APlayerController::BeginPlay`.
pub const DETOUR_APLAYERCONTROLLER_BEGINPLAY: DetourSpec = DetourSpec {
    name: "APlayerController::BeginPlay",
    rva: RVA_APLAYERCONTROLLER_BEGINPLAY,
    expected_prologue: PROLOGUE_APLAYERCONTROLLER_BEGINPLAY,
};

/// Client RVA of `APlayerController::EnableCheats()`.
pub const RVA_APLAYERCONTROLLER_ENABLECHEATS: usize = 0x02B6_6610;

/// Expected vanilla 12-byte body of `APlayerController::EnableCheats` (`0x02B6_6610`):
/// `mov rax, [rcx]; xor edx, edx; jmp qword ptr [rax+0CC0h]` (`AddCheats(false)`).
pub const EXPECTED_APLAYERCONTROLLER_ENABLECHEATS: &[u8] = &[
    0x48, 0x8B, 0x01, // mov rax, qword ptr [rcx]
    0x33, 0xD2, // xor edx, edx (bForce = false)
    0x48, 0xFF, 0xA0, 0xC0, 0x0C, 0x00, 0x00, // jmp qword ptr [rax+0CC0h]
];

/// Patched 12-byte body of `APlayerController::EnableCheats` forcing `bForce = true` (`mov dl, 1`).
pub const PATCHED_APLAYERCONTROLLER_ENABLECHEATS: &[u8] = &[
    0x48, 0x8B, 0x01, // mov rax, qword ptr [rcx]
    0xB2, 0x01, // mov dl, 1 (bForce = true)
    0x48, 0xFF, 0xA0, 0xC0, 0x0C, 0x00, 0x00, // jmp qword ptr [rax+0CC0h]
];

/// Verified in-place patch forcing `APlayerController::EnableCheats` to pass `bForce = true`.
pub const PATCH_APLAYERCONTROLLER_ENABLECHEATS: BytePatchSpec = BytePatchSpec {
    name: "APlayerController::EnableCheats(bForce=true)",
    rva: RVA_APLAYERCONTROLLER_ENABLECHEATS,
    expected: EXPECTED_APLAYERCONTROLLER_ENABLECHEATS,
    replacement: PATCHED_APLAYERCONTROLLER_ENABLECHEATS,
};

/// Client RVA of `UEngine::HandleOpenCommand(const TCHAR* Cmd, FOutputDevice& Ar, UWorld* InWorld)`.
pub const RVA_UENGINE_HANDLE_OPEN_COMMAND: usize = 0x02D0_B1A0;

/// Expected RIP-independent 10-byte entry prologue of `UEngine::HandleOpenCommand` (`0x02D0_B1A0`):
/// `mov [rsp+8], rbx` (`48 89 5C 24 08`) + `mov [rsp+10h], rbp` (`48 89 6C 24 10`).
pub const PROLOGUE_UENGINE_HANDLE_OPEN_COMMAND: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x48, 0x89, 0x6C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbp
];

/// Detour specification for `UEngine::HandleOpenCommand`.
pub const DETOUR_UENGINE_HANDLE_OPEN_COMMAND: DetourSpec = DetourSpec {
    name: "UEngine::HandleOpenCommand",
    rva: RVA_UENGINE_HANDLE_OPEN_COMMAND,
    expected_prologue: PROLOGUE_UENGINE_HANDLE_OPEN_COMMAND,
};

/// Client RVA of `UEngine::HandleTravelCommand(const TCHAR* Cmd, FOutputDevice& Ar, UWorld* InWorld)`.
pub const RVA_UENGINE_HANDLE_TRAVEL_COMMAND: usize = 0x02D0_BC40;

/// Expected RIP-independent 10-byte entry prologue of `UEngine::HandleTravelCommand` (`0x02D0_BC40`):
/// `mov [rsp+8], rbx` (`48 89 5C 24 08`) + `mov [rsp+10h], rbp` (`48 89 6C 24 10`).
pub const PROLOGUE_UENGINE_HANDLE_TRAVEL_COMMAND: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x48, 0x89, 0x6C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbp
];

/// Detour specification for `UEngine::HandleTravelCommand`.
pub const DETOUR_UENGINE_HANDLE_TRAVEL_COMMAND: DetourSpec = DetourSpec {
    name: "UEngine::HandleTravelCommand",
    rva: RVA_UENGINE_HANDLE_TRAVEL_COMMAND,
    expected_prologue: PROLOGUE_UENGINE_HANDLE_TRAVEL_COMMAND,
};
