use crate::consts::grimoire::RVA_FMEMORY_FREE;
use crate::consts::ue4::{
    RVA_FNAME_ENTRY_HEADER_PROBE, RVA_FNAME_GET_PLAIN_NAME_STRING,
    RVA_FNAME_POOL_BLOCK_STRIDE_PROBE, RVA_WEAK_OBJECT_PTR_GET,
    RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE,
};
use crate::structs::grimoire::HelperSignatureSpec;
use crate::structs::patch::DetourSpec;

// ---------------------------------------------------------------------------
// Verified detour targets: `SetActorRevealed` & `UpdateSpiritVision`
// ---------------------------------------------------------------------------

/// `ADH_PlayerController::SetActorRevealed(AActor* Actor, bool bRevealed) const` client RVA
/// (`0xEC4140`, size `0x1F2`).
///
/// Only called by `ADH_PlayerController::UpdateSpiritVision` (`0xECDA1D` unreveal, `0xECDA9D`
/// reveal). Routes Thrall-summoned `BP_Prey_Rat_C` actors directly to `SetFriendly(true)` +
/// `SetEnemy(false)` (blue outline) for Thrall viewers while leaving wild rats untouched.
pub const RVA_PC_SET_ACTOR_REVEALED: usize = 0x00EC_4140;

/// Leading 16-byte RIP-independent prologue of `ADH_PlayerController::SetActorRevealed`
/// (`0x140EC4140..0x140EC4150`).
pub const PROLOGUE_PC_SET_ACTOR_REVEALED: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x18, // mov qword ptr [rsp+18h], rbx
    0x48, 0x89, 0x6C, 0x24, 0x20, // mov qword ptr [rsp+20h], rbp
    0x41, 0x56, // push r14
    0x48, 0x83, 0xEC, 0x30, // sub rsp, 30h
];

/// Detour specification for `ADH_PlayerController::SetActorRevealed`.
pub const DETOUR_PC_SET_ACTOR_REVEALED: DetourSpec = DetourSpec {
    name: "ADH_PlayerController::SetActorRevealed",
    rva: RVA_PC_SET_ACTOR_REVEALED,
    expected_prologue: PROLOGUE_PC_SET_ACTOR_REVEALED,
};

/// `ADH_PlayerController::UpdateSpiritVision(float DeltaSeconds)` client RVA
/// (`0xECD280`, size `0xB7C`).
///
/// Post-call hook promotes any already-revealed `BP_Prey_Rat_C` inside `RevealedActors (+0x700)`
/// whose `Summoner (+0x9D8)` replicated after initial reveal.
pub const RVA_PC_UPDATE_SPIRIT_VISION: usize = 0x00EC_D280;

/// Leading 15-byte RIP-independent prologue of `ADH_PlayerController::UpdateSpiritVision`
/// (`0x140ECD280..0x140ECD28F`, immediately before the RIP-relative security cookie load).
pub const PROLOGUE_PC_UPDATE_SPIRIT_VISION: &[u8] = &[
    0x40, 0x55, // push rbp
    0x56, // push rsi
    0x48, 0x8D, 0x6C, 0x24, 0x88, // lea rbp, [rsp-78h]
    0x48, 0x81, 0xEC, 0x78, 0x01, 0x00, 0x00, // sub rsp, 178h
];

/// Detour specification for `ADH_PlayerController::UpdateSpiritVision` (`0xECD280`).
pub const DETOUR_PC_UPDATE_SPIRIT_VISION: DetourSpec = DetourSpec {
    name: "ADH_PlayerController::UpdateSpiritVision",
    rva: RVA_PC_UPDATE_SPIRIT_VISION,
    expected_prologue: PROLOGUE_PC_UPDATE_SPIRIT_VISION,
};

// ---------------------------------------------------------------------------
// Verified client helper RVAs & probe anchors
// ---------------------------------------------------------------------------

/// `ADH_AnimalCharacter::GetPrivateStaticClass()` client RVA (`0xF10DE0`, size `0xB2`).
pub const RVA_DH_ANIMAL_CHARACTER_STATIC_CLASS: usize = 0x00F1_0DE0;

/// `ADH_PlayerState::GetPrivateStaticClass()` client RVA (`0xF651F0`, size `0xB2`).
pub const RVA_DH_PLAYER_STATE_STATIC_CLASS: usize = 0x00F6_51F0;

/// `IDH_ColorMaskInterface::Execute_GetColorMaskComponents(TArray* Out, const UObject* Target)`
/// client RVA (`0xF1E3E0`, size `0x11F`, hidden Win64 `sret` in `rcx`).
pub const RVA_COLOR_MASK_EXEC_GET_COMPONENTS: usize = 0x00F1_E3E0;

/// `UDH_ColorMaskComponent::SetFriendly(bool bInFriendly)` client RVA (`0xE1DA90`).
pub const RVA_COLOR_MASK_SET_FRIENDLY: usize = 0x00E1_DA90;

/// `UDH_ColorMaskComponent::SetEnemy(bool bInEnemy)` client RVA (`0xE1D950`).
pub const RVA_COLOR_MASK_SET_ENEMY: usize = 0x00E1_D950;

/// Probe RVA inside `ADH_PlayerController::SetActorRevealed` locking `DHPlayerState (+0x658)`.
pub const RVA_SET_ACTOR_REVEALED_LOCAL_PS_PROBE: usize = 0x00EC_4150;

/// Probe RVA inside `ADH_PlayerController::SetActorRevealed` locking `ADH_PlayerState::bIsThrall (+0x572)`.
pub const RVA_SET_ACTOR_REVEALED_THRALL_PROBE: usize = 0x00EC_4180;

/// Probe RVA inside `ADH_PlayerController::SetActorRevealed` locking the friendly/enemy setter calls.
pub const RVA_SET_ACTOR_REVEALED_CALLS_PROBE: usize = 0x00EC_42D0;

/// Probe RVA inside `ADH_PlayerController::UpdateSpiritVision` locking `RevealedActors (+0x700)`.
pub const RVA_UPDATE_SPIRIT_VISION_REVEALED_PROBE: usize = 0x00EC_D9AF;

/// Probe RVA inside `ADH_AnimalCharacter::ADH_AnimalCharacter` locking `Summoner (+0x9D8)`.
pub const RVA_ANIMAL_CTOR_SUMMONER_PROBE: usize = 0x00DB_CEC4;

/// Probe RVA inside `UDH_TotemSpell_Summoning::SpawnAI` locking `Summoner (+0x9D8)`.
pub const RVA_SPAWN_AI_SUMMONER_PROBE: usize = 0x00EF_C495;

/// Probe RVA inside `ADH_Character::ADH_Character` locking `ColorMaskComponent (+0x4E0)`.
pub const RVA_CHARACTER_CTOR_COLOR_MASK_PROBE: usize = 0x00DB_D9D7;

/// Probe RVA inside `UDH_ColorMaskComponent::SetFriendly` locking `bFriendly (+0x109)`.
pub const RVA_COLOR_MASK_SET_FRIENDLY_FLAG_PROBE: usize = 0x00E1_DAAE;

/// Probe RVA inside `UDH_ColorMaskComponent::SetEnemy` locking `bEnemy (+0x10A)`.
pub const RVA_COLOR_MASK_SET_ENEMY_FLAG_PROBE: usize = 0x00E1_D96E;

// ---------------------------------------------------------------------------
// Verified UE 4.26 struct offsets & bounded runtime caps
// ---------------------------------------------------------------------------

/// `ADH_PlayerController::DHPlayerState` (`ADH_PlayerState*`) field offset (`+0x658`).
pub const OFFSET_PC_DH_PLAYER_STATE: usize = 0x0658;

/// `ADH_PlayerController::RevealedActors` (`TArray<TWeakObjectPtr<AActor>>`) offset (`+0x700`).
pub const OFFSET_PC_REVEALED_ACTORS: usize = 0x0700;

/// `ADH_PlayerState::bIsThrall` (`bool` / `u8`) offset (`+0x572`).
pub const OFFSET_PLAYER_STATE_IS_THRALL: usize = 0x0572;

/// `ADH_Character::ColorMaskComponent` (`UDH_ColorMaskComponent*`) offset (`+0x4E0`).
pub const OFFSET_CHARACTER_COLOR_MASK_COMPONENT: usize = 0x04E0;

/// `ADH_AnimalCharacter::Summoner` (`ADH_PlayerState*`, replicated `COND_None`) offset (`+0x9D8`).
pub const OFFSET_ANIMAL_CHARACTER_SUMMONER: usize = 0x09D8;

/// `UDH_ColorMaskComponent::bFriendly` (`bool` / `u8`, blue outline flag) offset (`+0x109`).
pub const OFFSET_COLOR_MASK_IS_FRIENDLY: usize = 0x0109;

/// `UDH_ColorMaskComponent::bEnemy` (`bool` / `u8`, red outline flag) offset (`+0x10A`).
pub const OFFSET_COLOR_MASK_IS_ENEMY: usize = 0x010A;

/// `FUObjectItem::SerialNumber` (`i32`) offset inside `FUObjectItem` (`+0x10`).
pub const OFFSET_FUOBJECT_ITEM_SERIAL_NUMBER: usize = 0x10;

/// Exact cooked Blueprint class name of `BP_Prey_Rat` (`13` ASCII bytes).
pub const PREY_RAT_CLASS_NAME: &[u8; 13] = b"BP_Prey_Rat_C";

/// Byte/character length of [`PREY_RAT_CLASS_NAME`].
pub const PREY_RAT_CLASS_NAME_LEN: usize = 13;

/// Fixed power-of-two capacity of the verified Thrall-summoned rat identity ring buffer.
///
/// Retains `(InternalIndex, SerialNumber)` tokens so active rats remain blue even if their
/// summoning Thrall disconnects mid-swarm and UE4 clears `Summoner (+0x9D8)`.
pub const SUMMONED_RAT_CACHE_CAP: usize = 64;

/// Defensive cap on `ADH_PlayerController::RevealedActors` scanned per frame.
pub const MAX_REVEALED_ACTORS_SCAN: usize = 256;

/// Defensive cap on `UDH_ColorMaskComponent*` elements returned for a single rat actor.
pub const MAX_COLOR_MASK_COMPONENTS: usize = 32;

/// Complete list of helper and offset-anchor byte signatures verified before installing the
/// Spirit Vision summoned-rat outline detours.
pub const SPIRIT_VISION_HELPER_SIGNATURES: &[HelperSignatureSpec] = &[
    HelperSignatureSpec {
        name: "ADH_PlayerController::SetActorRevealed[DHPlayerState+0x658]",
        rva: RVA_SET_ACTOR_REVEALED_LOCAL_PS_PROBE,
        expected: &[
            0x48, 0x8B, 0x81, 0x58, 0x06, 0x00, 0x00, // mov rax, qword ptr [rcx+658h]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_PlayerController::SetActorRevealed[bIsThrall+0x572]",
        rva: RVA_SET_ACTOR_REVEALED_THRALL_PROBE,
        expected: &[
            0x0F, 0xB6, 0xB8, 0x72, 0x05, 0x00, 0x00, // movzx edi, byte ptr [rax+572h]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_PlayerController::SetActorRevealed[SetFriendly/SetEnemy calls]",
        rva: RVA_SET_ACTOR_REVEALED_CALLS_PROBE,
        expected: &[
            0xB2, 0x01, // mov dl, 1
            0x48, 0x8B, 0xCF, // mov rcx, rdi
            0xE8, 0xB6, 0x97, 0xF5, 0xFF, // call 0x140E1DA90 (SetFriendly)
            0x33, 0xD2, // xor edx, edx
            0x48, 0x8B, 0xCF, // mov rcx, rdi
            0xE8, 0x6C, 0x96, 0xF5, 0xFF, // call 0x140E1D950 (SetEnemy)
        ],
    },
    HelperSignatureSpec {
        name: "ADH_PlayerController::UpdateSpiritVision[RevealedActors+0x700]",
        rva: RVA_UPDATE_SPIRIT_VISION_REVEALED_PROBE,
        expected: &[
            0x4C, 0x8D, 0xBE, 0x00, 0x07, 0x00, 0x00, // lea r15, [rsi+700h]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_AnimalCharacter::GetPrivateStaticClass",
        rva: RVA_DH_ANIMAL_CHARACTER_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0xDF, 0x87, 0xB7, 0x03, // mov rax, [PrivateStaticClass]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_PlayerState::GetPrivateStaticClass",
        rva: RVA_DH_PLAYER_STATE_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0x8F, 0x94, 0xB2, 0x03, // mov rax, [PrivateStaticClass]
        ],
    },
    HelperSignatureSpec {
        name: "ADH_AnimalCharacter::ctor[Summoner+0x9D8]",
        rva: RVA_ANIMAL_CTOR_SUMMONER_PROBE,
        expected: &[
            0x48, 0x89, 0xB7, 0xD8, 0x09, 0x00, 0x00, // mov qword ptr [rdi+9D8h], rsi
        ],
    },
    HelperSignatureSpec {
        name: "UDH_TotemSpell_Summoning::SpawnAI[Summoner+0x9D8]",
        rva: RVA_SPAWN_AI_SUMMONER_PROBE,
        expected: &[
            0x4C, 0x89, 0xBE, 0xD8, 0x09, 0x00, 0x00, // mov qword ptr [rsi+9D8h], r15
        ],
    },
    HelperSignatureSpec {
        name: "ADH_Character::ctor[ColorMaskComponent+0x4E0]",
        rva: RVA_CHARACTER_CTOR_COLOR_MASK_PROBE,
        expected: &[
            0x49, 0x89, 0x86, 0xE0, 0x04, 0x00, 0x00, // mov qword ptr [r14+4E0h], rax
        ],
    },
    HelperSignatureSpec {
        name: "IDH_ColorMaskInterface::Execute_GetColorMaskComponents",
        rva: RVA_COLOR_MASK_EXEC_GET_COMPONENTS,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
            0x48, 0x89, 0x6C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbp
            0x48, 0x89, 0x74, 0x24, 0x18, // mov qword ptr [rsp+18h], rsi
            0x57, // push rdi
        ],
    },
    HelperSignatureSpec {
        name: "UDH_ColorMaskComponent::SetFriendly",
        rva: RVA_COLOR_MASK_SET_FRIENDLY,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
            0x56, // push rsi
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x0F, 0xB6, 0xF2, // movzx esi, dl
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0xE8, 0xBB, 0x32, 0x97, 0x01, // call InternalGetNetMode
        ],
    },
    HelperSignatureSpec {
        name: "UDH_ColorMaskComponent::SetFriendly[bFriendly+0x109]",
        rva: RVA_COLOR_MASK_SET_FRIENDLY_FLAG_PROBE,
        expected: &[
            0x40, 0x38, 0xB3, 0x09, 0x01, 0x00, 0x00, // cmp byte ptr [rbx+109h], sil
        ],
    },
    HelperSignatureSpec {
        name: "UDH_ColorMaskComponent::SetEnemy",
        rva: RVA_COLOR_MASK_SET_ENEMY,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
            0x56, // push rsi
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x0F, 0xB6, 0xF2, // movzx esi, dl
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0xE8, 0xFB, 0x33, 0x97, 0x01, // call InternalGetNetMode
        ],
    },
    HelperSignatureSpec {
        name: "UDH_ColorMaskComponent::SetEnemy[bEnemy+0x10A]",
        rva: RVA_COLOR_MASK_SET_ENEMY_FLAG_PROBE,
        expected: &[
            0x40, 0x38, 0xB3, 0x0A, 0x01, 0x00, 0x00, // cmp byte ptr [rbx+10Ah], sil
        ],
    },
    HelperSignatureSpec {
        name: "FMemory::Free",
        rva: RVA_FMEMORY_FREE,
        expected: &[
            0x48, 0x85, 0xC9, // test rcx, rcx
            0x74, 0x2E, // je +2Eh
            0x53, // push rbx
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x48, 0x8B, 0xD9, // mov rbx, rcx
            0x48, 0x8B, 0x0D, // mov rcx, [GMalloc]
        ],
    },
    HelperSignatureSpec {
        name: "FWeakObjectPtr::Get",
        rva: RVA_WEAK_OBJECT_PTR_GET,
        expected: &[
            0x44, 0x8B, 0x41, 0x04, // mov r8d, dword ptr [rcx+4]
            0x45, 0x85, 0xC0, // test r8d, r8d
            0x74, 0x4E, // je +4Eh
            0x8B, 0x01, // mov eax, dword ptr [rcx]
            0x85, 0xC0, // test eax, eax
        ],
    },
    HelperSignatureSpec {
        name: "FWeakObjectPtr::Get[GUObjectArray+SerialNumber+0x10]",
        rva: RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE,
        expected: &[
            0x3B, 0x05, 0x97, 0xFE, 0x75, 0x03, // cmp eax, dword ptr [0x144B46B9C]
        ],
    },
    HelperSignatureSpec {
        name: "FName::GetPlainNameString[GNamePool]",
        rva: RVA_FNAME_GET_PLAIN_NAME_STRING,
        expected: &[
            0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
            0x57, // push rdi
            0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
            0x8B, 0x01, // mov eax, dword ptr [rcx]
            0x48, 0x8B, 0xFA, // mov rdi, rdx
            0x8B, 0xD8, // mov ebx, eax
            0x0F, 0xB7, 0xC8, // movzx ecx, ax
            0xC1, 0xEB, 0x10, // shr ebx, 10h
            0x80, 0x3D, 0x0E, 0x33, 0x94, 0x03, 0x00, // cmp byte ptr [0x144B1AB5C], 0
            0x89, 0x5C, 0x24, 0x30, // mov dword ptr [rsp+30h], ebx
            0x89, 0x4C, 0x24, 0x34, // mov dword ptr [rsp+34h], ecx
            0x74, 0x09, // je +9
            0x4C, 0x8D, 0x05, 0x21, 0x6B, 0x95, 0x03, // lea r8, [0x144B2E380]
        ],
    },
    HelperSignatureSpec {
        name: "FName::GetPlainNameString[BlockStride]",
        rva: RVA_FNAME_POOL_BLOCK_STRIDE_PROBE,
        expected: &[
            0x8D, 0x0C, 0x00, // lea ecx, [rax+rax]
            0x49, 0x03, 0x4C, 0xD8, 0x10, // add rcx, qword ptr [r8+rbx*8+10h]
        ],
    },
    HelperSignatureSpec {
        name: "FNameEntry::GetPlainNameString[Header]",
        rva: RVA_FNAME_ENTRY_HEADER_PROBE,
        expected: &[
            0x0F, 0xB7, 0x39, // movzx edi, word ptr [rcx]
            0x48, 0x8D, 0x71, 0x02, // lea rsi, [rcx+2]
            0x33, 0xED, // xor ebp, ebp
            0x0F, 0xB7, 0xC7, // movzx eax, di
            0xC1, 0xEF, 0x06, // shr edi, 6 (10-bit length)
        ],
    },
];
