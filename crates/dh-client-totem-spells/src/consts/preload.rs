use crate::consts::grimoire::RVA_STATIC_LOAD_OBJECT;
use crate::consts::hell_manifest::{
    RVA_PROBE_PLAYER_ROLE_LIST, RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
};
use crate::consts::ue4::{RVA_WEAK_OBJECT_PTR_GET, RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE};
use crate::structs::grimoire::HelperSignatureSpec;
use crate::structs::patch::DetourSpec;

// ---------------------------------------------------------------------------
// Verified detour targets: `UDH_GameInstance::Init` & `UDH_GameInstance::Shutdown`
// ---------------------------------------------------------------------------

/// `UDH_GameInstance::Init()` client RVA (`0xE0F080`, size `0xF87`).
///
/// Called once on the game thread after PAK mounting, RHI (`D3D11`) creation, and
/// `BP_DreadGameInstance` construction (including `ThrallSpells`), making it the safest
/// startup-screen hook for one-time `TS_HellManifest` VFX and crew-role mesh preloading.
pub const RVA_DH_GAME_INSTANCE_INIT: usize = 0x00E0_F080;

/// Leading 15-byte RIP-independent prologue of `UDH_GameInstance::Init` (`0xE0F080`).
pub const PROLOGUE_DH_GAME_INSTANCE_INIT: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x10, // mov qword ptr [rsp+10h], rbx
    0x48, 0x89, 0x74, 0x24, 0x18, // mov qword ptr [rsp+18h], rsi
    0x48, 0x89, 0x7C, 0x24, 0x20, // mov qword ptr [rsp+20h], rdi
];

/// Detour specification for `UDH_GameInstance::Init`.
pub const DETOUR_DH_GAME_INSTANCE_INIT: DetourSpec = DetourSpec {
    name: "UDH_GameInstance::Init",
    rva: RVA_DH_GAME_INSTANCE_INIT,
    expected_prologue: PROLOGUE_DH_GAME_INSTANCE_INIT,
};

/// `UDH_GameInstance::Shutdown()` client RVA (`0xE1F360`, size `0x1D9`).
///
/// Releases only the `EInternalObjectFlags::RootSet` bits added by our preloader so UE4
/// exits cleanly without unexpected rooted objects.
pub const RVA_DH_GAME_INSTANCE_SHUTDOWN: usize = 0x00E1_F360;

/// Leading 20-byte RIP-independent prologue of `UDH_GameInstance::Shutdown` (`0xE1F360`).
pub const PROLOGUE_DH_GAME_INSTANCE_SHUTDOWN: &[u8] = &[
    0x48, 0x89, 0x5C, 0x24, 0x08, // mov qword ptr [rsp+8], rbx
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x20, // sub rsp, 20h
    0x48, 0x8B, 0xD9, // mov rbx, rcx
    0x48, 0x81, 0xC1, 0x80, 0x05, 0x00, 0x00, // add rcx, 580h
];

/// Detour specification for `UDH_GameInstance::Shutdown`.
pub const DETOUR_DH_GAME_INSTANCE_SHUTDOWN: DetourSpec = DetourSpec {
    name: "UDH_GameInstance::Shutdown",
    rva: RVA_DH_GAME_INSTANCE_SHUTDOWN,
    expected_prologue: PROLOGUE_DH_GAME_INSTANCE_SHUTDOWN,
};

// ---------------------------------------------------------------------------
// Verified helper RVAs & flags for `TS_HellManifest` + crew-role preload
// ---------------------------------------------------------------------------

/// `UClass::GetPrivateStaticClass()` client RVA (`0x1269CE0`, size `0x1BD`).
pub const RVA_UCLASS_STATIC_CLASS: usize = 0x0126_9CE0;

/// `UParticleSystem::GetPrivateStaticClass()` client RVA (`0x2E95510`, size `0xB2`).
pub const RVA_UPARTICLE_SYSTEM_STATIC_CLASS: usize = 0x02E9_5510;

/// `UTexture2D::GetPrivateStaticClass()` client RVA (`0x2EF40E0`, size `0xB2`).
pub const RVA_UTEXTURE2D_STATIC_CLASS: usize = 0x02EF_40E0;

/// `UStaticMesh::GetPrivateStaticClass()` client RVA (`0x2EEB710`, size `0xB2`).
pub const RVA_USTATIC_MESH_STATIC_CLASS: usize = 0x02EE_B710;

/// `UDH_PlayerRoleData::Mesh` (`USkeletalMesh*`) offset verified in `SetMeshToAvatar` (`0xF0EE02`).
pub const OFFSET_ROLE_DATA_MESH: usize = 0xA8;

/// Probe locking `UDH_PlayerRoleData::Mesh (+0xA8)` inside `UDH_GameplayStatics::SetMeshToAvatar`.
pub const RVA_PROBE_ROLE_DATA_MESH: usize = 0x00F0_EE02;

/// Defensive upper bound on crew role entries scanned from `UDH_GameInstance::PlayerRoleList (+0x3B8)`
/// during startup mesh preloading (`8` vanilla crew roles, padded to `16`).
pub const MAX_PRELOAD_ROLE_MESHES: usize = 16;

/// UE 4.26 `EInternalObjectFlags::RootSet` (`1 << 30 = 0x4000_0000`) inside `FUObjectItem::Flags`.
pub const FUOBJECT_FLAG_ROOT_SET: u32 = 0x4000_0000;

/// UE 4.26 `ELoadFlags::LOAD_NoWarn` (`0x0000_0002`).
pub const UE_LOAD_NO_WARN: u32 = 0x0000_0002;

/// UE 4.26 `ELoadFlags::LOAD_Quiet` (`0x0000_2000`).
pub const UE_LOAD_QUIET: u32 = 0x0000_2000;

/// Combined non-fatal load flags passed to `StaticLoadObject` during preload.
pub const PRELOAD_LOAD_FLAGS: u32 = UE_LOAD_NO_WARN | UE_LOAD_QUIET;

/// Fixed lock-free slot capacity for preloaded objects whose `RootSet` bit we flipped (`21`
/// `HellManifest` VFX/sky/sun/curtain/mesh/texture/vanilla assets + up to `16` crew role
/// `USkeletalMesh`es = `37`, padded to `64`).
pub const MAX_ROOTED_PRELOAD_OBJECTS: usize = 64;

/// Complete list of byte signatures verified before installing the preload detours.
pub const PRELOAD_HELPER_SIGNATURES: &[HelperSignatureSpec] = &[
    HelperSignatureSpec {
        name: "UClass::GetPrivateStaticClass",
        rva: RVA_UCLASS_STATIC_CLASS,
        expected: &[
            0x48, 0x83, 0xEC, 0x68, // sub rsp, 68h
            0x48, 0x8B, 0x05, 0xE5, 0xA3, 0x8D, 0x03, // mov rax, [0x144B440CC]
            0x48, 0x85, 0xC0, // test rax, rax
            0x0F, 0x85, 0xA4, 0x01, 0x00, 0x00, // jne +1A4h
        ],
    },
    HelperSignatureSpec {
        name: "UMaterialInterface::GetPrivateStaticClass",
        rva: RVA_UMATERIAL_INTERFACE_STATIC_CLASS,
        expected: &[0x4C, 0x8B, 0xDC, 0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UParticleSystem::GetPrivateStaticClass",
        rva: RVA_UPARTICLE_SYSTEM_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0x2F, 0x51, 0xDF, 0x01, // mov rax, [0x144C8A650]
            0x48, 0x85, 0xC0, // test rax, rax
        ],
    },
    HelperSignatureSpec {
        name: "UTexture2D::GetPrivateStaticClass",
        rva: RVA_UTEXTURE2D_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0xBF, 0xB3, 0xD9, 0x01, // mov rax, [0x144C8F4B0]
            0x48, 0x85, 0xC0, // test rax, rax
        ],
    },
    HelperSignatureSpec {
        name: "UStaticMesh::GetPrivateStaticClass",
        rva: RVA_USTATIC_MESH_STATIC_CLASS,
        expected: &[
            0x4C, 0x8B, 0xDC, // mov r11, rsp
            0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, // sub rsp, 88h
            0x48, 0x8B, 0x05, 0x4F, 0x37, 0xDA, 0x01, // mov rax, [0x144C8EE70]
            0x48, 0x85, 0xC0, // test rax, rax
        ],
    },
    HelperSignatureSpec {
        name: "UDH_GameplayStatics::SetMeshToAvatar[RoleData::Mesh+0xA8]",
        rva: RVA_PROBE_ROLE_DATA_MESH,
        expected: &[0x48, 0x8B, 0x92, 0xA8, 0x00, 0x00, 0x00],
    },
    HelperSignatureSpec {
        name: "UDH_GameInstance::GetPlayerRoles[PlayerRoleList+0x3B8]",
        rva: RVA_PROBE_PLAYER_ROLE_LIST,
        expected: &[
            0x48, 0x63, 0xB9, 0xC0, 0x03, 0x00, 0x00, 0x48, 0x8B, 0xB1, 0xB8, 0x03, 0x00, 0x00,
        ],
    },
    HelperSignatureSpec {
        name: "StaticLoadObject",
        rva: RVA_STATIC_LOAD_OBJECT,
        expected: &[
            0x40, 0x55, 0x53, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, 0x48,
            0x8D, 0xAC,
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
        name: "FWeakObjectPtr::Get[GUObjectArray]",
        rva: RVA_WEAK_OBJECT_PTR_GET_GUOBJECT_PROBE,
        expected: &[
            0x3B, 0x05, 0x97, 0xFE, 0x75, 0x03, // cmp eax, dword ptr [0x144B46B9C]
        ],
    },
];
