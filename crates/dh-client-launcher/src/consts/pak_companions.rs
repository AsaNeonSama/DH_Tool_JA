use std::sync::atomic::AtomicU64;

use crate::structs::pak_companions::PakCompanionDllSpec;

include!(concat!(env!("OUT_DIR"), "/pak_companions_meta.rs"));

/// Monotonic counter preventing temporary file collisions during companion DLL extraction.
pub(crate) static COMPANION_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Zstd-compressed payload for the `totem_spells` silent companion DLL (`dh_client_totem_spells.dll`).
pub const EMBEDDED_PAK_COMPANION_TOTEM_SPELLS_ZST: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/pak_companion_totem_spells.dll.zst"
));

/// Generic registry mapping verified managed client PAK MOD IDs (`pak_manifest.json`) to
/// silent companion DLLs embedded inside `DH_ClientLauncher.exe`.
///
/// Register future PAK-linked companion DLLs here (and stage them under
/// `tools/assets/advanced_content/client/dll/<mod_id>/`) so the launcher automatically loads
/// and logs them whenever the corresponding PAK is present and SHA-512 verified under `~dh_tool_mods`.
pub const PAK_COMPANION_REGISTRY: &[PakCompanionDllSpec] = &[PakCompanionDllSpec {
    id: "totem_spells_companion",
    pak_mod_id: "totem_spells",
    label: "カスタムスペル補助 (エネルギー譲渡: 仲間傀儡ターゲット限定)",
    file_name: "dh_client_totem_spells.dll",
    subdir_prefix: "pak_companion_totem_spells_",
    expected_sha512: PAK_COMPANION_TOTEM_SPELLS_SHA512,
    raw_len: PAK_COMPANION_TOTEM_SPELLS_RAW_LEN,
    compressed_bytes: EMBEDDED_PAK_COMPANION_TOTEM_SPELLS_ZST,
}];
