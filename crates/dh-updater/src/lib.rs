pub mod apply;
pub mod consts;
pub mod http;
pub mod semver;
pub mod structs;

pub use apply::{
    cleanup_previous_executable, download_and_verify_update, replace_executable_and_spawn,
    validate_pe_x64_executable,
};
pub use http::{check_latest_official_release, parse_https_url, resolve_redirect_url};
pub use semver::{
    evaluate_github_release_json, extract_sha256_digest, is_newer_stable_version,
    parse_stable_semver,
};
pub use structs::{
    DownloadedUpdateAsset, UpdateAvailableInfo, UpdateCheckResult, UpdateProgressCallback,
    UpdateProgressEvent, UpdateProgressStage,
};
