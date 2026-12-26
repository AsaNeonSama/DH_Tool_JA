use std::collections::BTreeMap;
use std::path::PathBuf;

/// Static registry entry binding a managed client PAK MOD (`pak_manifest.json` `id`)
/// to an embedded silent companion DLL auto-injected when that PAK is installed and verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PakCompanionDllSpec {
    /// Stable internal identifier for this companion DLL.
    pub id: &'static str,
    /// Managed PAK MOD `id` inside `pak_manifest.json` whose verified presence activates this DLL.
    pub pak_mod_id: &'static str,
    /// Concise Japanese label emitted to the launcher execution log on auto-load.
    pub label: &'static str,
    /// Authentic DLL filename written to cache and loaded into the game client.
    pub file_name: &'static str,
    /// Cache subdirectory prefix isolating this companion DLL version on disk.
    pub subdir_prefix: &'static str,
    /// Compile-time verified lowercase SHA-512 hex digest of the uncompressed DLL.
    pub expected_sha512: &'static str,
    /// Exact uncompressed byte size expected after zstd decoding.
    pub raw_len: usize,
    /// Embedded zstd-compressed PE payload.
    pub compressed_bytes: &'static [u8],
}

/// Verified on-disk cache path for an auto-activated PAK companion DLL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedPakCompanionDll {
    /// Stable companion DLL identifier.
    pub id: &'static str,
    /// Matched managed PAK MOD `id` from `pak_manifest.json`.
    pub pak_mod_id: &'static str,
    /// Japanese display label for launcher logging.
    pub label: &'static str,
    /// Extracted DLL filename.
    pub file_name: &'static str,
    /// Absolute non-verbatim path passed to the OEP DLL injector.
    pub path: PathBuf,
    /// Verified lowercase SHA-512 hex digest.
    pub sha512: &'static str,
    /// `true` when an already-verified cached file was reused without re-extracting.
    pub cache_hit: bool,
}

/// Detailed result of running the pre-launch `Content\Paks` verification gate.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PreLaunchPakVerifyOutcome {
    /// Human-readable Japanese notices for any `.sig` files automatically repaired inside `~dh_tool_mods`.
    pub repair_notices: Vec<String>,
    /// Verified PAK MOD IDs (deduplicated, in canonical manifest order) matched in `~dh_tool_mods`
    /// or recursively anywhere under `DreadHunger\Content\Paks\`.
    pub verified_mod_ids: Vec<String>,
    /// Relative path under `DreadHunger\Content\Paks\` where each verified PAK MOD was matched,
    /// keyed by `mod_id` (e.g. `~dh_tool_mods\DH_TotemSpells_Client_p.pak` or `~mods\DH_TotemSpells_Client_p.pak`).
    pub matched_pak_paths: BTreeMap<String, PathBuf>,
}
