pub mod apply;
pub mod consts;
pub mod http;
pub mod semver;
pub mod structs;

pub use apply::{
    cleanup_previous_executable, download_and_verify_update, format_wait_pid_arg,
    parse_wait_pid_from_args, replace_executable_and_spawn, validate_pe_x64_executable,
    wait_and_cleanup_previous_executable,
};
pub use http::{
    check_available_releases, collect_paginated_github_releases, parse_https_url,
    parse_next_link_header, resolve_redirect_url,
};
pub use semver::{
    compare_versions, evaluate_github_release_json, evaluate_github_releases,
    evaluate_github_releases_json, extract_sha256_digest, is_newer_stable_version,
    is_newer_version, normalize_version_str, parse_semver, parse_stable_semver,
    resolve_selected_update_candidate,
};
pub use structs::{
    DownloadedUpdateAsset, ParsedVersion, ReleasePageFetchError, ReleasePageResponse, SemVer,
    UpdateCandidateInfo, UpdateChannel, UpdateCheckResult, UpdateProgressCallback,
    UpdateProgressEvent, UpdateProgressStage,
};
