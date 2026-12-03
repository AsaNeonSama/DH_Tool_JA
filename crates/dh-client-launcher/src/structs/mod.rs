pub mod builtin_dlls;
pub mod config;
pub mod discovery;
pub mod launcher;
pub mod pak_companions;
pub mod pak_mods;
pub mod state;
pub mod steam;

pub use builtin_dlls::{BuiltinDllConfig, BuiltinDllId, BuiltinDllMeta, ExtractedBuiltinDll};
pub use config::{FileStatuses, LauncherConfig};
pub use discovery::AutoDetectResponse;
pub use launcher::{LauncherLogEvent, PreparedLaunchInputs, ProcessLifecycle, ProcessSnapshot};
pub use pak_companions::{
    ExtractedPakCompanionDll, PakCompanionDllSpec, PreLaunchPakVerifyOutcome,
};
pub use pak_mods::{
    ActiveDownloadGuard, DownloadedPartOutcome, PakDownloadProgressEvent, PakDownloadStage,
    PakManifestFile, PakModManifestEntry, PakModStatusItem, PakModStatusKind, PakModsOverview,
    PakProgressCallback, ParsedHttpsUrl, ResolvedPakPaths,
};
pub use state::{
    ActiveLaunchCancelGuard, ActivePakDownloads, AppState, LaunchOutcome, LauncherStateResponse,
    LogBuffer, TrackedProcess,
};
pub use steam::{
    SteamActiveProcessReg, SteamEnsureOutcome, SteamInstallHints, SteamLaunchTarget,
    SteamReadiness, SteamWaitConfig,
};
