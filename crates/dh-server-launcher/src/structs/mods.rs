use std::path::PathBuf;

use crate::structs::languages::ModLabelCode;

/// Logical category grouping embedded server JS patch scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModGroup {
    /// Always-on default server protection and console scripts.
    Default,
    /// Client-cooperation-required Content MOD scripts.
    ContentMod,
    /// Standalone server-only single-script MODs.
    Single,
    /// Multi-script Bone Dagger mode bundle.
    BoneDagger,
}

/// Presentation kind of a selectable MOD menu entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKind {
    /// Single standalone rule tweak or patch.
    Single,
    /// Multi-script game mode bundle.
    Mode,
}

/// Compile-time embedded server-side native DLLs injected at OEP alongside Frida JS scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServerBuiltinDllId {
    /// Native Rust proximity voice relay DLL (`dh_voice_server.dll`).
    VoiceServer,
}

/// Verified cached extraction of a server-side OEP DLL ready for `InjectLaunchRequest::dlls`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedServerDll {
    /// Embedded server DLL identifier.
    pub id: ServerBuiltinDllId,
    /// Authentic DLL filename on disk.
    pub file_name: String,
    /// Localized Japanese display label.
    pub label: String,
    /// Verified non-verbatim absolute path to the extracted DLL.
    pub path: PathBuf,
    /// Verified lowercase 64-character SHA-256 hex digest.
    pub sha256: String,
    /// Exact uncompressed DLL size in bytes.
    pub raw_bytes: usize,
    /// `true` when an already-verified cached DLL was reused.
    pub reused_cache: bool,
}

/// Static descriptor for an optional compressed server-side Content MOD asset archive.
#[derive(Debug, Clone, Copy)]
pub struct ContentModAssetBundle {
    /// Stable Content MOD identifier used as cache directory prefix.
    pub mod_id: &'static str,
    /// Zstd-compressed `DHCM` binary archive bytes.
    pub archive_zst: &'static [u8],
    /// Expected lowercase 64-character SHA-256 hex digest of the decompressed archive.
    pub archive_sha256: &'static str,
}

/// Static descriptor for a single embedded Frida JS patch script.
#[derive(Debug, Clone, Copy)]
pub struct PatchScript {
    /// Unique stable script identifier.
    pub id: &'static str,
    /// Japanese script filename reported in logs and progress views.
    pub file_name: &'static str,
    /// Localization label code for UI display.
    pub label_code: ModLabelCode,
    /// Logical MOD group classification.
    pub group: ModGroup,
    /// Raw embedded JavaScript source code.
    pub source: &'static str,
    /// Optional server-side asset bundle required by this script.
    pub asset_bundle: Option<&'static ContentModAssetBundle>,
}

/// Concrete injection-ready JS script with placeholder tokens substituted and localized label resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPatchScript {
    /// Unique stable script identifier.
    pub id: String,
    /// Script filename reported in runtime logs and progress lists.
    pub file_name: String,
    /// Resolved localized display label.
    pub label: String,
    /// Logical MOD group classification.
    pub group: ModGroup,
    /// Final JavaScript source code ready to hand to `dh-gadget-injector`.
    pub source: String,
}

/// Static catalog entry for a user-selectable MOD option in the launcher UI.
#[derive(Debug, Clone, Copy)]
pub struct ModMenuOption {
    /// Stable option identifier used in conflict declarations.
    pub id: &'static str,
    /// 1-based menu selection number within its section.
    pub number: u32,
    /// Localization code for display name and optional description.
    pub label_code: ModLabelCode,
    /// Single-script or multi-script mode classification.
    pub kind: ModKind,
    /// Ordered JS scripts injected when this option is selected.
    pub scripts: &'static [PatchScript],
    /// Ordered native server OEP DLLs injected when this option is selected.
    pub dlls: &'static [ServerBuiltinDllId],
    /// Option IDs mutually exclusive with this option.
    pub conflicts_with: &'static [&'static str],
}
