use crate::structs::grimoire::HelperSignatureSpec;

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

/// `ADH_HumanCharacter::GetPrivateStaticClass()` client RVA (`0xF3B620`).
pub const RVA_HUMAN_CHARACTER_STATIC_CLASS: usize = 0x00F3_B620;

/// Leading 10-byte signature of `ADH_HumanCharacter::GetPrivateStaticClass` (`0xF3B620`).
pub const SIG_HUMAN_CHARACTER_STATIC_CLASS: &[u8] = &[
    0x4C, 0x8B, 0xDC, // mov r11, rsp
    0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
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

// ---------------------------------------------------------------------------
// Shared verified client RVAs, `GUObjectArray`, `GNamePool`, and core offsets
// ---------------------------------------------------------------------------

/// `ADH_Character::IsAlive()` client RVA (`0xDD6B30`, locks `DeathState +0x818`).
pub const RVA_CHARACTER_IS_ALIVE: usize = 0x00DD_6B30;
/// `ADH_Character::HallucinationExpired()` client RVA (`0xDD4B40`).
pub const RVA_CHARACTER_HALLUCINATION_EXPIRED: usize = 0x00DD_4B40;
/// Probe RVA inside `ADH_Character::Died` (`0xDCA6AF`), locking `bIsHallucination (+0x700)`.
pub const RVA_CHARACTER_DIED_HALLUCINATION_PROBE: usize = 0x00DC_A6AF;
/// `UGameplayStatics::GetAllActorsOfClass` client RVA (`0x2903B60`).
pub const RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS: usize = 0x0290_3B60;

/// `USceneComponent::K2_GetComponentToWorld` client RVA (`0x280D750`, size `0x35`).
pub const RVA_SCENE_COMPONENT_GET_COMPONENT_TO_WORLD: usize = 0x0280_D750;
/// `AActor::execK2_GetActorLocation` body probe RVA (`0x2D85BD9`) locking `RootComponent (+0x130)`.
pub const RVA_ACTOR_EXEC_GET_LOCATION_ROOT_PROBE: usize = 0x02D8_5BD9;
/// `AActor::GetWorld` (`0x2664060`) probe RVA at `+0x7C` (`0x26640DC`), locking
/// `ULevel::OwningWorld (+0xB8)`.
pub const RVA_ACTOR_GET_WORLD_OWNING_PROBE: usize = 0x0266_40DC;

/// `FWeakObjectPtr::Get()` (1-arg overload returning null when `PendingKill`/`Unreachable`) RVA.
pub const RVA_WEAK_OBJECT_PTR_GET: usize = 0x013E_6CF0;
/// `FWeakObjectPtr::Get` (`0x13E6CF0`) probe RVA at `+0x0F` (`0x13E6CFF`), locking
/// `GUObjectArray` `Objects`/`NumElements`, chunking (`>> 16` / `& 0xFFFF`), `FUObjectItem` stride
/// `24`, `Flags (+0x08)`, and `PendingKill | Unreachable (0x3000_0000)`.
pub const RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE: usize = 0x013E_6CFF;

/// `FName::GetPlainNameString(FString&)` client RVA (`0x11D7830`), locking `bNamePoolInitialized`
/// (`0x4B1AB5C`) and `GNamePool` (`0x4B2E380`) RIP-relative addresses.
pub const RVA_FNAME_GET_PLAIN_NAME_STRING: usize = 0x011D_7830;
/// `FName::GetPlainNameString` block-stride probe RVA (`0x11D7883`), locking `stride = 2`
/// and `FNameEntryAllocator::Blocks` at `+0x10`.
pub const RVA_FNAME_POOL_BLOCK_STRIDE_PROBE: usize = 0x011D_7883;
/// `FNameEntry::GetPlainNameString` header-decode probe RVA (`0x11D7944`), locking `u16` header
/// at `+0x00`, payload at `+0x02`, and `Len = header >> 6`.
pub const RVA_FNAME_ENTRY_HEADER_PROBE: usize = 0x011D_7944;
/// Global `bool bNamePoolInitialized` byte client RVA (`0x4B1AB5C`).
pub const RVA_NAME_POOL_INITIALIZED: usize = 0x04B1_AB5C;
/// Global `FNamePool GNamePool` client RVA (`0x4B2E380`).
pub const RVA_GNAME_POOL: usize = 0x04B2_E380;

/// `UParticleSystemComponent::SetTemplate` field-read probe RVA (`0x2A98A0C`),
/// locking `UParticleSystemComponent::Template (+0x450)`.
pub const RVA_PSC_SET_TEMPLATE_FIELD_PROBE: usize = 0x02A9_8A0C;

/// Global `GUObjectArray.ObjObjects.Objects` (`FUObjectItem**`) client RVA (`0x4B46B88`).
pub const RVA_GUOBJECT_ARRAY_OBJECTS: usize = 0x04B4_6B88;
/// Global `GUObjectArray.ObjObjects.NumElements` (`i32`) client RVA (`0x4B46B9C`).
pub const RVA_GUOBJECT_ARRAY_NUM_ELEMENTS: usize = 0x04B4_6B9C;

/// `UObject::InternalIndex` (`i32`) offset inside `UObject`.
pub const OFFSET_UOBJECT_INTERNAL_INDEX: usize = 0x0C;
/// `UObject::NamePrivate.ComparisonIndex` (`u32`) offset inside `UObject`.
pub const OFFSET_UOBJECT_NAME_COMPARISON_INDEX: usize = 0x18;
/// `UObject::NamePrivate.Number` (`u32`) offset inside `UObject`.
pub const OFFSET_UOBJECT_NAME_NUMBER: usize = 0x1C;
/// Right-shift applied to `UObject::InternalIndex` to index `FChunkedFixedUObjectArray::Objects`.
pub const UOBJECT_ARRAY_CHUNK_SHIFT: usize = 16;
/// Bitmask applied to `UObject::InternalIndex` to index an `FUObjectItem` inside a chunk (`65536` slots).
pub const UOBJECT_ARRAY_SLOT_MASK: usize = 0xFFFF;
/// Byte stride of each `FUObjectItem` element (`24` bytes on Windows x64).
pub const FUOBJECT_ITEM_STRIDE: usize = 24;
/// Offset of `FUObjectItem::Object` (`UObjectBase*`) inside `FUObjectItem`.
pub const OFFSET_FUOBJECT_ITEM_OBJECT: usize = 0x00;
/// Offset of `FUObjectItem::Flags` (`i32`/`u32`) inside `FUObjectItem`.
pub const OFFSET_FUOBJECT_ITEM_FLAGS: usize = 0x08;
/// `EInternalObjectFlags::Unreachable (0x1000_0000) | PendingKill (0x2000_0000)` invalid mask.
pub const FUOBJECT_FLAG_INVALID_MASK: u32 = 0x3000_0000;

/// `FNameEntryAllocator::Blocks` array offset inside `FNamePool` (`0x10`).
pub const OFFSET_FNAME_POOL_BLOCKS: usize = 0x10;
/// Maximum number of `FNamePool` block pointers (`0x10000 / 8 = 8192`, verified at `0x11D0B21`).
pub const FNAME_POOL_MAX_BLOCKS: usize = 8192;
/// Fixed size in bytes of each `FNamePool` block (`65536 * 2 = 0x20000`, verified at `0x11D0B2F`).
pub const FNAME_POOL_BLOCK_BYTES: usize = 0x0002_0000;
/// `FNameEntry` alignment stride in bytes (`2`, verified at `0x11D7883`).
pub const FNAME_ENTRY_STRIDE: usize = 2;
/// Size in bytes of the `FNameEntryHeader` (`u16`).
pub const FNAME_ENTRY_HEADER_BYTES: usize = 2;
/// Bit 0 of `FNameEntryHeader`: `1` for UTF-16LE wide payload, `0` for ANSI payload.
pub const FNAME_ENTRY_WIDE_BIT: u16 = 0x0001;
/// Right-shift applied to `FNameEntryHeader` to extract entry character length (`Len = header >> 6`).
pub const FNAME_ENTRY_LEN_SHIFT: u32 = 6;

/// `ULevel::OwningWorld` (`UWorld*`) offset verified in `AActor::GetWorld` (`0x26640DC`).
pub const OFFSET_ULEVEL_OWNING_WORLD: usize = 0xB8;
/// `AActor::RootComponent` (`USceneComponent*`) offset verified in `execK2_GetActorLocation` (`0x2D85BD9`).
pub const OFFSET_ACTOR_ROOT_COMPONENT: usize = 0x130;
/// `UParticleSystemComponent::Template` (`UParticleSystem*`) offset verified in `SetTemplate` (`0x2A98A0C`).
pub const OFFSET_PSC_TEMPLATE: usize = 0x450;
/// Offset of `ADH_Character::bIsHallucination` (`bool` / `u8`, `+0x700`), verified via
/// `ADH_Character::Died` (`0xDCA6AF`).
pub const OFFSET_CHARACTER_IS_HALLUCINATION: usize = 0x0700;

/// `USceneComponent::ComponentToWorld.Rotation` (`FQuat [x, y, z, w]`) offset verified in `K2_GetComponentToWorld`.
pub const OFFSET_SCENE_COMPONENT_QUAT: usize = 0x01C0;
/// `USceneComponent::ComponentToWorld.Translation` (`FVector [x, y, z]`) offset verified in `K2_GetComponentToWorld`.
pub const OFFSET_SCENE_COMPONENT_TRANSLATION: usize = 0x01D0;
/// `USceneComponent::ComponentToWorld.Scale3D` (`FVector [x, y, z]`) offset verified in `K2_GetComponentToWorld`.
pub const OFFSET_SCENE_COMPONENT_SCALE_3D: usize = 0x01E0;

/// Shared core UE 4.26 helper signatures locking `GUObjectArray`, `ULevel::OwningWorld`,
/// `RootComponent`, `ComponentToWorld`, `IsAlive`, `GetAllActorsOfClass`, `bIsHallucination`,
/// and `UParticleSystemComponent::Template`.
pub const CORE_UE4_HELPER_SIGNATURES: &[HelperSignatureSpec] = &[
    HelperSignatureSpec {
        name: "AActor::GetWorld[OwningWorld+0xB8]",
        rva: RVA_ACTOR_GET_WORLD_OWNING_PROBE,
        expected: &[
            0x48, 0x8B, 0x80, 0xB8, 0x00, 0x00, 0x00, // mov rax, qword ptr [rax+0B8h]
            0x48, 0x83, 0xC4, 0x20, // add rsp, 20h
            0x5B, // pop rbx
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "FWeakObjectPtr::Get[GUObjectArray]",
        rva: RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE,
        expected: &[
            0x3B, 0x05, 0x97, 0xFE, 0x75, 0x03, // cmp eax, dword ptr [0x144B46B9C]
            0x7D, 0x40, // jge +40h
            0x99, // cdq
            0x0F, 0xB7, 0xD2, // movzx edx, dx
            0x03, 0xC2, // add eax, edx
            0x8B, 0xC8, // mov ecx, eax
            0x0F, 0xB7, 0xC0, // movzx eax, ax
            0x2B, 0xC2, // sub eax, edx
            0xC1, 0xF9, 0x10, // sar ecx, 10h
            0x48, 0x98, // cdqe
            0x48, 0x63, 0xC9, // movsxd rcx, ecx
            0x48, 0x8D, 0x14, 0x40, // lea rdx, [rax+rax*2]
            0x48, 0x8B, 0x05, 0x61, 0xFE, 0x75, 0x03, // mov rax, qword ptr [0x144B46B88]
            0x48, 0x8B, 0x0C, 0xC8, // mov rcx, qword ptr [rax+rcx*8]
            0x48, 0x8D, 0x04, 0xD1, // lea rax, [rcx+rdx*8]
            0x48, 0x85, 0xC0, // test rax, rax
            0x74, 0x13, // je +13h
            0x44, 0x39, 0x40, 0x10, // cmp dword ptr [rax+10h], r8d
            0x75, 0x0D, // jne +0Dh
            0xF7, 0x40, 0x08, 0x00, 0x00, 0x00, 0x30, // test dword ptr [rax+8], 30000000h
            0x75, 0x04, // jne +4
            0x48, 0x8B, 0x00, // mov rax, qword ptr [rax]
        ],
    },
    HelperSignatureSpec {
        name: "AActor::execK2_GetActorLocation[RootComponent+0x130]",
        rva: RVA_ACTOR_EXEC_GET_LOCATION_ROOT_PROBE,
        expected: &[
            0x48, 0x8B, 0x81, 0x30, 0x01, 0x00, 0x00, // mov rax, qword ptr [rcx+130h]
            0x48, 0x85, 0xC0, // test rax, rax
            0x74, 0x25, // je +25h
        ],
    },
    HelperSignatureSpec {
        name: "USceneComponent::K2_GetComponentToWorld[Quat/Trans/Scale3D]",
        rva: RVA_SCENE_COMPONENT_GET_COMPONENT_TO_WORLD,
        expected: &[
            0x0F, 0x28, 0x81, 0xC0, 0x01, 0x00, 0x00, // movaps xmm0, xmmword ptr [rcx+1C0h]
            0x48, 0x8B, 0xC2, // mov rax, rdx
            0x0F, 0x28, 0x89, 0xD0, 0x01, 0x00, 0x00, // movaps xmm1, xmmword ptr [rcx+1D0h]
            0x0F, 0x29, 0x02, // movaps xmmword ptr [rdx], xmm0
            0x0F, 0x28, 0x81, 0xE0, 0x01, 0x00, 0x00, // movaps xmm0, xmmword ptr [rcx+1E0h]
            0x0F, 0x29, 0x4A, 0x10, // movaps xmmword ptr [rdx+10h], xmm1
            0x0F, 0x29, 0x42, 0x20, // movaps xmmword ptr [rdx+20h], xmm0
            0xC3, // ret
        ],
    },
    HelperSignatureSpec {
        name: "ADH_Character::IsAlive[DeathState+0x818]",
        rva: RVA_CHARACTER_IS_ALIVE,
        expected: &[
            0x80, 0xB9, 0x18, 0x08, 0x00, 0x00, 0x00, // cmp byte ptr [rcx+818h], 0
            0x75, 0x4A, // jne +4Ah
            0xF6, 0x41, 0x5C, 0x08, // test byte ptr [rcx+5Ch], 8
            0x75, 0x44, // jne +44h
        ],
    },
    HelperSignatureSpec {
        name: "UGameplayStatics::GetAllActorsOfClass",
        rva: RVA_GAMEPLAY_STATICS_GET_ALL_ACTORS_OF_CLASS,
        expected: &[
            0x40, 0x55, // push rbp
            0x53, // push rbx
            0x56, // push rsi
            0x57, // push rdi
            0x48, 0x8D, 0x6C, 0x24, 0xC1, // lea rbp, [rsp-3Fh]
            0x48, 0x81, 0xEC, 0xA8, 0x00, 0x00, 0x00, // sub rsp, 0A8h
        ],
    },
    HelperSignatureSpec {
        name: "ADH_Character::Died[bIsHallucination+0x700]",
        rva: RVA_CHARACTER_DIED_HALLUCINATION_PROBE,
        expected: &[
            0x44, 0x38, 0xA1, 0x00, 0x07, 0x00, 0x00, // cmp byte ptr [rcx+700h], r12b
            0x74, 0x0A, // je +0Ah
            0xE8, 0x83, 0xA4, 0x00, 0x00, // call 0x140DD4B40 (HallucinationExpired)
        ],
    },
    HelperSignatureSpec {
        name: "UParticleSystemComponent::SetTemplate[Template+0x450]",
        rva: RVA_PSC_SET_TEMPLATE_FIELD_PROBE,
        expected: &[
            0x48, 0x8B, 0x8B, 0x50, 0x04, 0x00, 0x00, // mov rcx, qword ptr [rbx+450h]
        ],
    },
];
