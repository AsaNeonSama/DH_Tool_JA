use std::cmp::Ordering as CmpOrdering;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dh_updater::apply::sibling_suffixed_path;
use dh_updater::consts::{
    CLIENT_LAUNCHER_ASSET_NAME, GITHUB_RELEASES_LIST_URL, GITHUB_RELEASES_PER_PAGE,
    MAX_RELEASE_PAGE_NETWORK_RETRIES, MAX_RELEASE_PAGE_TURNS, PE_MACHINE_AMD64,
    SERVER_LAUNCHER_ASSET_NAME, UPDATE_BACKUP_SUFFIX, UPDATE_OLD_CLEANUP_TIMEOUT_MS,
    UPDATE_TEMP_SUFFIX, UPDATE_WAIT_PID_ARG_PREFIX,
};
use dh_updater::http::{is_allowed_github_host, is_allowed_github_https_url, is_html_content_type};
use dh_updater::structs::{
    ParsedHttpsUrl, ParsedVersion, ReleasePageFetchError, ReleasePageResponse, SemVer,
    UpdateCandidateInfo, UpdateChannel, UpdateCheckResult,
};
use dh_updater::{
    cleanup_previous_executable, collect_paginated_github_releases, compare_versions,
    evaluate_github_release_json, evaluate_github_releases_json, extract_sha256_digest,
    format_wait_pid_arg, is_newer_stable_version, is_newer_version, parse_https_url,
    parse_next_link_header, parse_semver, parse_stable_semver, parse_wait_pid_from_args,
    replace_executable_and_spawn, resolve_redirect_url, resolve_selected_update_candidate,
    validate_pe_x64_executable, wait_and_cleanup_previous_executable,
};

static NEXT_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq: u64 = NEXT_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dh_updater_test_{prefix}_{}_{}",
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(fs::create_dir_all(&dir).is_ok(), "create temp test dir");
        Self { path: dir }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn minimal_valid_pe_x64_bytes() -> Vec<u8> {
    let mut buf: Vec<u8> = vec![0u8; 0x100];
    buf[0] = b'M';
    buf[1] = b'Z';
    let pe_off: u32 = 0x80;
    buf[60..64].copy_from_slice(&pe_off.to_le_bytes());
    buf[0x80..0x84].copy_from_slice(b"PE\0\0");
    buf[0x84..0x86].copy_from_slice(&PE_MACHINE_AMD64.to_le_bytes());
    buf
}

fn sample_releases_list_json() -> &'static str {
    r#"[
        {
            "tag_name": "v9.9.9",
            "name": "Draft Future Release",
            "body": "draft notes",
            "draft": true,
            "prerelease": false,
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v9.9.9",
            "published_at": "2026-12-10T00:00:00Z",
            "assets": [
                {
                    "name": "DH_ClientLauncher.exe",
                    "size": 19999999,
                    "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v9.9.9/DH_ClientLauncher.exe"
                }
            ]
        },
        {
            "tag_name": "v3.0.0",
            "name": "Server-Only Release v3.0.0",
            "body": "server only",
            "draft": false,
            "prerelease": false,
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v3.0.0",
            "published_at": "2026-12-09T00:00:00Z",
            "assets": [
                {
                    "name": "DH_ServerLauncher.exe",
                    "size": 18500000,
                    "digest": "sha256:1111111111111111111111111111111111111111111111111111111111111111",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v3.0.0/DH_ServerLauncher.exe"
                }
            ]
        },
        {
            "tag_name": "v2.1.2-pre.01a228af-8bdb-7055-90c1-bb4c05038db9",
            "name": "Pre-release A",
            "body": "pre A notes",
            "draft": false,
            "prerelease": true,
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v2.1.2-pre.01a228af-8bdb-7055-90c1-bb4c05038db9",
            "published_at": "2026-12-02T01:00:00Z",
            "assets": [
                {
                    "name": "DH_ClientLauncher.exe",
                    "size": 19001000,
                    "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.1.2-pre.01a228af-8bdb-7055-90c1-bb4c05038db9/DH_ClientLauncher.exe"
                }
            ]
        },
        {
            "tag_name": "v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b",
            "name": "Pre-release B (Latest)",
            "body": "テスト版リリースノート",
            "draft": false,
            "prerelease": true,
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b",
            "published_at": "2026-12-02T03:00:00Z",
            "assets": [
                {
                    "name": "DH_ClientLauncher.exe",
                    "size": 19010000,
                    "digest": "sha256:BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b/DH_ClientLauncher.exe"
                },
                {
                    "name": "DH_ServerLauncher.exe",
                    "size": 18260000,
                    "digest": "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b/DH_ServerLauncher.exe"
                }
            ]
        },
        {
            "tag_name": "v2.1.1",
            "name": "DH_Tool_JA v2.1.1",
            "body": "正式版リリースノート",
            "draft": false,
            "prerelease": false,
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v2.1.1",
            "published_at": "2026-12-01T12:00:00Z",
            "assets": [
                {
                    "name": "DH_ClientLauncher.exe",
                    "size": 19002880,
                    "digest": "sha256:493534A3653351104F55F7EA9D794B561E5CBACD3D396CA291DE24206F7BB5A2",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.1.1/DH_ClientLauncher.exe"
                },
                {
                    "name": "DH_ServerLauncher.exe",
                    "size": 18250240,
                    "digest": "sha256:438096e446328698288ab0cd72dddf3c2560739eca1d93b05baebf5039a9777c",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.1.1/DH_ServerLauncher.exe"
                }
            ]
        },
        {
            "tag_name": "v2.1.1-pre.01a22ca8-dbad-707b-a846-3f86a71ed11d",
            "name": "Old v2.1.1 Pre-release",
            "body": "older pre",
            "draft": false,
            "prerelease": true,
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v2.1.1-pre.01a22ca8-dbad-707b-a846-3f86a71ed11d",
            "published_at": "2026-11-30T12:00:00Z",
            "assets": [
                {
                    "name": "DH_ClientLauncher.exe",
                    "size": 18990000,
                    "digest": "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.1.1-pre.01a22ca8-dbad-707b-a846-3f86a71ed11d/DH_ClientLauncher.exe"
                }
            ]
        },
        {
            "tag_name": "v2.1.0",
            "name": "DH_Tool_JA v2.1.0",
            "body": "v2.1.0 notes",
            "draft": false,
            "prerelease": false,
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v2.1.0",
            "published_at": "2026-11-29T00:00:00Z",
            "assets": [
                {
                    "name": "DH_ClientLauncher.exe",
                    "size": 18900000,
                    "digest": "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.1.0/DH_ClientLauncher.exe"
                }
            ]
        }
    ]"#
}

#[test]
fn semver_parser_and_strict_precedence_rules_handle_official_and_prereleases() {
    assert_eq!(
        parse_stable_semver("v2.1.0"),
        Some(SemVer {
            major: 2,
            minor: 1,
            patch: 0
        })
    );
    assert_eq!(
        parse_stable_semver("2.1.1"),
        Some(SemVer {
            major: 2,
            minor: 1,
            patch: 1
        })
    );
    assert_eq!(
        parse_stable_semver("v2.1.1-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"),
        None
    );
    assert_eq!(parse_stable_semver("v2.2.0-rc.1"), None);
    assert_eq!(parse_stable_semver("v2.2"), None);
    assert_eq!(parse_stable_semver("v2.2.0+meta"), None);

    let parsed_pre: ParsedVersion =
        parse_semver("v2.1.1-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b").expect("parse prerelease");
    assert!(parsed_pre.is_prerelease());
    assert_eq!(
        parsed_pre.normalized_string(),
        "2.1.1-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
    );

    let parsed_rel: ParsedVersion = parse_semver("v2.1.1").expect("parse stable release");
    assert!(!parsed_rel.is_prerelease());
    assert_eq!(parsed_rel.normalized_string(), "2.1.1");

    // Reject malformed tags.
    assert_eq!(parse_semver(""), None);
    assert_eq!(parse_semver("v2.1"), None);
    assert_eq!(parse_semver("v2.1.1-"), None);
    assert_eq!(parse_semver("v2.1.1-pre."), None);
    assert_eq!(parse_semver("v2.1.1-pre..1"), None);
    assert_eq!(parse_semver("v2.1.1+build.1"), None);

    // Core version ordering.
    assert!(is_newer_stable_version("2.0.0", "v2.1.0"));
    assert!(is_newer_stable_version("2.0.9", "2.1.0"));
    assert!(is_newer_stable_version("2.1.0", "v2.1.1"));
    assert!(is_newer_stable_version("2.1.0", "v2.2.0"));
    assert!(is_newer_stable_version("2.1.0", "v3.0.0"));
    assert!(!is_newer_stable_version("2.1.0", "v2.1.0"));
    assert!(!is_newer_stable_version("2.1.0", "v2.0.9"));

    // STRICT rule: for equal (major, minor, patch), official Release > Pre-Release.
    assert_eq!(
        compare_versions("2.1.1", "2.1.1-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"),
        Some(CmpOrdering::Greater)
    );
    assert_eq!(
        compare_versions("2.1.1-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b", "v2.1.1"),
        Some(CmpOrdering::Less)
    );
    assert!(is_newer_stable_version(
        "2.1.1-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b",
        "v2.1.1"
    ));
    assert!(is_newer_stable_version(
        "2.1.0-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b",
        "v2.1.1"
    ));
    // Official v2.1.1 does NOT outrank higher-core pre-release 2.1.2-pre.*.
    assert!(!is_newer_stable_version(
        "2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b",
        "v2.1.1"
    ));
    // A pre-release tag is never a stable official release.
    assert!(!is_newer_stable_version(
        "2.1.1",
        "v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
    ));
    // Yet 2.1.2-pre.* IS strictly newer than 2.1.1 as a selectable pre-release.
    assert!(is_newer_version(
        "2.1.1",
        "v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
    ));

    // Pre-release vs Pre-release comparison (UUIDv7 chronological, suffix length, numeric segments, case-insensitivity).
    assert_eq!(
        compare_versions("2.1.1-pre.A", "2.1.1-pre.B"),
        Some(CmpOrdering::Less)
    );
    assert_eq!(
        compare_versions("2.1.1-pre.a", "2.1.1-pre.A"),
        Some(CmpOrdering::Equal)
    );
    assert_eq!(
        compare_versions(
            "2.1.1-pre.01a228af-8bdb-7055-90c1-bb4c05038db9",
            "2.1.1-pre.01a22ca8-dbad-707b-a846-3f86a71ed11d"
        ),
        Some(CmpOrdering::Less)
    );
    assert_eq!(
        compare_versions(
            "2.1.1-pre.01a22ca8-dbad-707b-a846-3f86a71ed11d",
            "2.1.1-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
        ),
        Some(CmpOrdering::Less)
    );
    assert_eq!(
        compare_versions(
            "2.1.0-pre",
            "2.1.0-pre.01a228af-8bdb-7055-90c1-bb4c05038db9"
        ),
        Some(CmpOrdering::Less)
    );
    assert_eq!(
        compare_versions("2.1.1-rc.2", "2.1.1-rc.10"),
        Some(CmpOrdering::Less)
    );
}

#[test]
fn github_releases_evaluator_selects_highest_official_and_prerelease_across_all_scenarios() {
    let json: &str = sample_releases_list_json();

    // Scenario 1: Official 2.1.1 running; official v2.1.1 is latest, higher v2.1.2-pre.* exists.
    // MUST NOT auto-prompt (only pre-release is higher), MUST report isCurrentLatestRelease=true.
    let res_on_latest_rel: UpdateCheckResult =
        evaluate_github_releases_json(json, "2.1.1", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("evaluate official 2.1.1");
    assert_eq!(res_on_latest_rel.current_version, "2.1.1");
    assert!(!res_on_latest_rel.current_is_prerelease);
    assert!(res_on_latest_rel.is_current_latest_release);
    assert!(!res_on_latest_rel.should_auto_prompt_release);

    let rel: &UpdateCandidateInfo = res_on_latest_rel
        .latest_release
        .as_ref()
        .expect("latest official release");
    assert_eq!(rel.channel, UpdateChannel::Release);
    assert!(!rel.is_prerelease);
    assert_eq!(rel.tag_name, "v2.1.1");
    assert_eq!(rel.version, "2.1.1");
    assert_eq!(rel.asset_name, CLIENT_LAUNCHER_ASSET_NAME);
    assert_eq!(
        rel.sha256.as_deref(),
        Some("493534a3653351104f55f7ea9d794b561e5cbacd3d396ca291de24206f7bb5a2")
    );
    assert!(!rel.is_newer_than_current);
    assert!(rel.is_same_as_current);

    let pre: &UpdateCandidateInfo = res_on_latest_rel
        .latest_prerelease
        .as_ref()
        .expect("latest prerelease");
    assert_eq!(pre.channel, UpdateChannel::Prerelease);
    assert!(pre.is_prerelease);
    assert_eq!(
        pre.tag_name,
        "v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
    );
    assert_eq!(
        pre.sha256.as_deref(),
        Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
    );
    assert!(pre.is_newer_than_current);
    assert!(!pre.is_same_as_current);

    // Scenario 2: Same-version pre-release 2.1.1-pre.* running; official v2.1.1 exists.
    // MUST auto-prompt and report isCurrentLatestRelease=false because 2.1.1 > 2.1.1-pre.*.
    let res_on_same_ver_pre: UpdateCheckResult = evaluate_github_releases_json(
        json,
        "2.1.1-pre.01a22ca8-dbad-707b-a846-3f86a71ed11d",
        CLIENT_LAUNCHER_ASSET_NAME,
    )
    .expect("evaluate same-version prerelease");
    assert!(res_on_same_ver_pre.current_is_prerelease);
    assert!(!res_on_same_ver_pre.is_current_latest_release);
    assert!(res_on_same_ver_pre.should_auto_prompt_release);
    let rel_for_pre: &UpdateCandidateInfo = res_on_same_ver_pre
        .latest_release
        .as_ref()
        .expect("latest official release");
    assert!(rel_for_pre.is_newer_than_current);
    assert!(!rel_for_pre.is_same_as_current);

    // Scenario 3: Older official 2.1.0 running -> MUST auto-prompt for v2.1.1.
    let res_on_older_rel: UpdateCheckResult =
        evaluate_github_releases_json(json, "2.1.0", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("evaluate older official");
    assert!(!res_on_older_rel.current_is_prerelease);
    assert!(!res_on_older_rel.is_current_latest_release);
    assert!(res_on_older_rel.should_auto_prompt_release);

    // Scenario 4: Higher pre-release 2.1.2-pre.A running -> official v2.1.1 is LOWER than current,
    // newer pre-release 2.1.2-pre.B exists, so shouldAutoPromptRelease MUST be false!
    let res_on_newer_pre_a: UpdateCheckResult = evaluate_github_releases_json(
        json,
        "2.1.2-pre.01a228af-8bdb-7055-90c1-bb4c05038db9",
        CLIENT_LAUNCHER_ASSET_NAME,
    )
    .expect("evaluate higher prerelease A");
    assert!(res_on_newer_pre_a.current_is_prerelease);
    assert!(res_on_newer_pre_a.is_current_latest_release);
    assert!(!res_on_newer_pre_a.should_auto_prompt_release);
    let latest_pre_b: &UpdateCandidateInfo = res_on_newer_pre_a
        .latest_prerelease
        .as_ref()
        .expect("latest prerelease B");
    assert!(latest_pre_b.is_newer_than_current);
    assert!(!latest_pre_b.is_same_as_current);

    // Scenario 5: Running exact latest pre-release 2.1.2-pre.B -> isSameAsCurrent=true.
    let res_on_latest_pre_b: UpdateCheckResult = evaluate_github_releases_json(
        json,
        "2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b",
        CLIENT_LAUNCHER_ASSET_NAME,
    )
    .expect("evaluate exact latest prerelease B");
    let same_pre: &UpdateCandidateInfo = res_on_latest_pre_b
        .latest_prerelease
        .as_ref()
        .expect("exact same prerelease");
    assert!(!same_pre.is_newer_than_current);
    assert!(same_pre.is_same_as_current);

    // Scenario 6: Server launcher picks v3.0.0 (which only contains DH_ServerLauncher.exe).
    let srv_res: UpdateCheckResult =
        evaluate_github_releases_json(json, "2.1.1", SERVER_LAUNCHER_ASSET_NAME)
            .expect("evaluate server releases");
    assert!(srv_res.should_auto_prompt_release);
    assert_eq!(
        srv_res
            .latest_release
            .as_ref()
            .expect("server latest release")
            .tag_name,
        "v3.0.0"
    );
    assert_eq!(
        srv_res
            .latest_prerelease
            .as_ref()
            .expect("server latest prerelease")
            .tag_name,
        "v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
    );
}

#[test]
fn github_release_evaluator_classifies_prerelease_flags_and_rejects_untrusted_urls() {
    let stable_json: &str = r#"{
        "tag_name": "v2.2.0",
        "name": "DH_Tool_JA v2.2.0",
        "body": "正式版リリースノート",
        "draft": false,
        "prerelease": false,
        "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/v2.2.0",
        "published_at": "2026-12-01T00:00:00Z",
        "assets": [
            {
                "name": "DH_ClientLauncher.exe",
                "size": 19002880,
                "digest": "sha256:493534A3653351104F55F7EA9D794B561E5CBACD3D396CA291DE24206F7BB5A2",
                "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.2.0/DH_ClientLauncher.exe"
            }
        ]
    }"#;

    // Official release higher than current triggers auto-prompt.
    let official_res: UpdateCheckResult =
        evaluate_github_release_json(stable_json, "2.1.1", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("evaluate official release");
    assert!(official_res.should_auto_prompt_release);
    assert!(!official_res.is_current_latest_release);
    assert!(official_res.latest_release.is_some());
    assert!(official_res.latest_prerelease.is_none());

    // Prerelease flag MUST route to latestPrerelease even if tag looks stable, and NEVER auto-prompt.
    let flagged_pre_json: String =
        stable_json.replace("\"prerelease\": false", "\"prerelease\": true");
    let flagged_pre_res: UpdateCheckResult =
        evaluate_github_release_json(&flagged_pre_json, "2.1.1", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("evaluate prerelease flagged release");
    assert!(!flagged_pre_res.should_auto_prompt_release);
    assert!(flagged_pre_res.latest_release.is_none());
    let flagged_pre: &UpdateCandidateInfo = flagged_pre_res
        .latest_prerelease
        .as_ref()
        .expect("routed to prerelease");
    assert!(flagged_pre.is_prerelease);
    assert!(flagged_pre.is_newer_than_current);

    // Same-version official 2.2.0 MUST outrank a GitHub prerelease:true tagged v2.2.0.
    let same_ver_flagged_pre: UpdateCheckResult =
        evaluate_github_release_json(&flagged_pre_json, "2.2.0", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("official 2.2.0 vs prerelease-flagged v2.2.0");
    let pre_cmp: &UpdateCandidateInfo = same_ver_flagged_pre
        .latest_prerelease
        .as_ref()
        .expect("prerelease present");
    assert!(!pre_cmp.is_newer_than_current);
    assert!(!pre_cmp.is_same_as_current);

    // A prerelease tag (v2.2.0-pre.1) with prerelease:false MUST still never count as official Release.
    let misflagged_pre_tag: String = stable_json.replace("v2.2.0", "v2.2.0-pre.1");
    let misflagged_res: UpdateCheckResult =
        evaluate_github_release_json(&misflagged_pre_tag, "2.1.1", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("prerelease tag routed to prerelease");
    assert!(!misflagged_res.should_auto_prompt_release);
    assert!(misflagged_res.latest_release.is_none());
    assert!(misflagged_res.latest_prerelease.is_some());

    // Draft release MUST be ignored completely.
    let draft_json: String = stable_json.replace("\"draft\": false", "\"draft\": true");
    let draft_res: UpdateCheckResult =
        evaluate_github_release_json(&draft_json, "2.1.1", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("draft ignored");
    assert!(!draft_res.should_auto_prompt_release);
    assert!(draft_res.latest_release.is_none());
    assert!(draft_res.latest_prerelease.is_none());

    // Disallowed non-GitHub download URL MUST fail closed.
    let evil_url_json: String = stable_json.replace(
        "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.2.0/DH_ClientLauncher.exe",
        "https://evil.example/DH_ClientLauncher.exe",
    );
    assert!(
        evaluate_github_release_json(&evil_url_json, "2.1.1", CLIENT_LAUNCHER_ASSET_NAME).is_err()
    );

    // Empty releases list semantics.
    let empty_official: UpdateCheckResult =
        evaluate_github_releases_json("[]", "2.1.1", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("empty list official");
    assert!(!empty_official.current_is_prerelease);
    assert!(empty_official.is_current_latest_release);
    assert!(!empty_official.should_auto_prompt_release);

    let empty_prerelease: UpdateCheckResult =
        evaluate_github_releases_json("[]", "2.1.1-pre.abc", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("empty list prerelease");
    assert!(empty_prerelease.current_is_prerelease);
    assert!(!empty_prerelease.is_current_latest_release);
    assert!(!empty_prerelease.should_auto_prompt_release);

    assert_eq!(extract_sha256_digest(Some("sha256:short")), None);
    assert_eq!(extract_sha256_digest(Some("md5:abcdef")), None);
}

#[test]
fn resolve_selected_update_candidate_and_camel_case_ipc_contract_are_enforced() {
    let check: UpdateCheckResult = evaluate_github_releases_json(
        sample_releases_list_json(),
        "2.1.1",
        CLIENT_LAUNCHER_ASSET_NAME,
    )
    .expect("evaluate sample list");

    // Verify exact camelCase IPC JSON keys shared with updater-ui.
    let serialized: serde_json::Value =
        serde_json::to_value(&check).expect("serialize UpdateCheckResult");
    assert_eq!(serialized["currentVersion"], "2.1.1");
    assert_eq!(serialized["currentIsPrerelease"], false);
    assert_eq!(serialized["isCurrentLatestRelease"], true);
    assert_eq!(serialized["shouldAutoPromptRelease"], false);
    assert_eq!(serialized["latestRelease"]["channel"], "release");
    assert_eq!(serialized["latestRelease"]["isPrerelease"], false);
    assert_eq!(serialized["latestRelease"]["tagName"], "v2.1.1");
    assert_eq!(serialized["latestRelease"]["version"], "2.1.1");
    assert_eq!(serialized["latestRelease"]["isNewerThanCurrent"], false);
    assert_eq!(serialized["latestRelease"]["isSameAsCurrent"], true);
    assert_eq!(serialized["latestPrerelease"]["channel"], "prerelease");
    assert_eq!(serialized["latestPrerelease"]["isPrerelease"], true);
    assert_eq!(
        serialized["latestPrerelease"]["tagName"],
        "v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
    );
    assert_eq!(serialized["latestPrerelease"]["isNewerThanCurrent"], true);
    assert_eq!(serialized["latestPrerelease"]["isSameAsCurrent"], false);

    // Selecting exact same version (v2.1.1 while running 2.1.1) is rejected cleanly.
    assert!(resolve_selected_update_candidate(&check, UpdateChannel::Release, None).is_err());

    // Selecting prerelease with matching tag succeeds; mismatched tag is rejected (TOCTOU protection).
    let chosen_pre: &UpdateCandidateInfo = resolve_selected_update_candidate(
        &check,
        UpdateChannel::Prerelease,
        Some("v2.1.2-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"),
    )
    .expect("resolve prerelease with matching tag");
    assert_eq!(chosen_pre.channel, UpdateChannel::Prerelease);
    assert!(resolve_selected_update_candidate(
        &check,
        UpdateChannel::Prerelease,
        Some("v2.1.2-pre.OLD")
    )
    .is_err());

    // Running 2.1.1-pre.* allows selecting official v2.1.1 release.
    let pre_check: UpdateCheckResult = evaluate_github_releases_json(
        sample_releases_list_json(),
        "2.1.1-pre.01a22ca8-dbad-707b-a846-3f86a71ed11d",
        CLIENT_LAUNCHER_ASSET_NAME,
    )
    .expect("evaluate pre check");
    let chosen_rel: &UpdateCandidateInfo =
        resolve_selected_update_candidate(&pre_check, UpdateChannel::Release, Some("v2.1.1"))
            .expect("resolve official release from same-version prerelease");
    assert_eq!(chosen_rel.tag_name, "v2.1.1");

    // Defense-in-depth: tampered download_url is rejected even if cached struct was mutated.
    let mut tampered: UpdateCheckResult = check;
    if let Some(ref mut pre_info) = tampered.latest_prerelease {
        pre_info.download_url = "https://evil.example/payload.exe".to_string();
    }
    assert!(resolve_selected_update_candidate(&tampered, UpdateChannel::Prerelease, None).is_err());
}

#[test]
fn github_url_and_redirect_validation_enforces_https_and_host_allowlist() {
    assert!(is_allowed_github_host("api.github.com"));
    assert!(is_allowed_github_host("github.com"));
    assert!(is_allowed_github_host("objects.githubusercontent.com"));
    assert!(is_allowed_github_host(
        "release-assets.githubusercontent.com"
    ));
    assert!(!is_allowed_github_host(".githubusercontent.com"));
    assert!(!is_allowed_github_host("evilgithub.com"));
    assert!(!is_allowed_github_host("example.com"));

    assert!(is_allowed_github_https_url(
        "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.2.0/DH_ClientLauncher.exe"
    ));
    assert!(!is_allowed_github_https_url(
        "http://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.2.0/DH_ClientLauncher.exe"
    ));
    assert!(!is_allowed_github_https_url(
        "https://example.com/DH_ClientLauncher.exe"
    ));

    let base: ParsedHttpsUrl = parse_https_url(
        "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.2.0/DH_ClientLauncher.exe",
    )
    .expect("parse github url");
    assert_eq!(
        resolve_redirect_url(
            &base,
            "https://objects.githubusercontent.com/github-production-release-asset/foo"
        )
        .expect("allow githubusercontent redirect"),
        "https://objects.githubusercontent.com/github-production-release-asset/foo"
    );
    assert!(resolve_redirect_url(&base, "http://objects.githubusercontent.com/foo").is_err());
    assert!(resolve_redirect_url(&base, "https://evil.example/foo").is_err());
    assert!(is_html_content_type("text/html; charset=utf-8"));
    assert!(!is_html_content_type("application/octet-stream"));
}

#[test]
fn pe_x64_validator_and_atomic_executable_swap_and_cleanup_work() {
    let tmp: TempDirGuard = TempDirGuard::new("swap");
    let current_exe: PathBuf = tmp.path().join("DH_ClientLauncher.exe");
    let staged_exe: PathBuf = sibling_suffixed_path(&current_exe, UPDATE_TEMP_SUFFIX);
    let backup_exe: PathBuf = sibling_suffixed_path(&current_exe, UPDATE_BACKUP_SUFFIX);

    let old_pe: Vec<u8> = minimal_valid_pe_x64_bytes();
    let mut new_pe: Vec<u8> = minimal_valid_pe_x64_bytes();
    new_pe.extend_from_slice(b"UPDATED_PAYLOAD");

    fs::write(&current_exe, &old_pe).expect("write current exe");
    fs::write(&staged_exe, &new_pe).expect("write staged exe");

    assert!(validate_pe_x64_executable(&staged_exe).is_ok());

    let bad_file: PathBuf = tmp.path().join("not_pe.bin");
    fs::write(&bad_file, b"<html>not an exe</html>").expect("write bad file");
    assert!(validate_pe_x64_executable(&bad_file).is_err());

    // Replace without spawning dummy bytes.
    replace_executable_and_spawn(&current_exe, &staged_exe, false).expect("swap executables");
    assert_eq!(fs::read(&current_exe).expect("read new exe"), new_pe);
    assert_eq!(fs::read(&backup_exe).expect("read backup exe"), old_pe);
    assert!(!staged_exe.exists());

    // Next-launch cleanup removes `.old` (and any leftover `.update.tmp`).
    fs::write(&staged_exe, b"stale").expect("write stale tmp");
    cleanup_previous_executable(&current_exe);
    assert!(!backup_exe.exists());
    assert!(!staged_exe.exists());
    assert!(current_exe.is_file());
}

#[test]
fn wait_pid_cli_arg_round_trips_and_rejects_invalid_or_self_pids() {
    assert_eq!(UPDATE_OLD_CLEANUP_TIMEOUT_MS, 15_000);
    assert_eq!(
        format_wait_pid_arg(4242),
        format!("{UPDATE_WAIT_PID_ARG_PREFIX}4242")
    );

    let self_pid: u32 = std::process::id();
    let other_pid: u32 = if self_pid == u32::MAX {
        self_pid - 1
    } else {
        self_pid + 1
    };

    assert_eq!(
        parse_wait_pid_from_args([
            "DH_ClientLauncher.exe".to_string(),
            "--unrelated=1".to_string(),
            format_wait_pid_arg(other_pid),
        ]),
        Some(other_pid)
    );
    assert_eq!(parse_wait_pid_from_args([format_wait_pid_arg(0)]), None);
    assert_eq!(
        parse_wait_pid_from_args([format_wait_pid_arg(self_pid)]),
        None
    );
    assert_eq!(
        parse_wait_pid_from_args([format!("{UPDATE_WAIT_PID_ARG_PREFIX}-1")]),
        None
    );
    assert_eq!(
        parse_wait_pid_from_args([format!("{UPDATE_WAIT_PID_ARG_PREFIX}abc")]),
        None
    );
    assert_eq!(
        parse_wait_pid_from_args([format!("{UPDATE_WAIT_PID_ARG_PREFIX}999999999999")]),
        None
    );
    assert_eq!(parse_wait_pid_from_args(["DH_ClientLauncher.exe"]), None);
}

#[cfg(windows)]
#[test]
fn wait_and_cleanup_waits_for_exiting_process_then_deletes_old_executable() {
    use std::process::{Child, Command, Stdio};
    use std::thread;
    use std::time::Duration;

    let tmp: TempDirGuard = TempDirGuard::new("wait_exit");
    let current_exe: PathBuf = tmp.path().join("DH_ClientLauncher.exe");
    let backup_exe: PathBuf = sibling_suffixed_path(&current_exe, UPDATE_BACKUP_SUFFIX);
    fs::write(&current_exe, b"new").expect("write new exe");
    fs::write(&backup_exe, b"old").expect("write old exe");

    let mut child: Child = Command::new("findstr")
        .arg("^")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn dummy old process");
    let child_pid: u32 = child.id();
    let child_stdin = child.stdin.take().expect("take child stdin");

    let exe_for_thread: PathBuf = current_exe.clone();
    let handle = thread::spawn(move || {
        wait_and_cleanup_previous_executable(
            &exe_for_thread,
            child_pid,
            UPDATE_OLD_CLEANUP_TIMEOUT_MS,
        )
    });

    // While the previous process is alive, `.old` must not be deleted prematurely.
    thread::sleep(Duration::from_millis(120));
    assert!(
        backup_exe.exists(),
        ".old must remain while old PID is still running"
    );

    // Closing stdin causes the dummy child to exit cleanly; cleanup should complete immediately.
    drop(child_stdin);
    let _ = child.wait();

    let cleaned: bool = handle.join().expect("join cleanup thread");
    assert!(cleaned, "cleanup must succeed after old process exits");
    assert!(
        !backup_exe.exists(),
        ".old must be deleted after old process exits"
    );
    assert!(current_exe.is_file());
}

#[cfg(windows)]
#[test]
fn wait_and_cleanup_times_out_without_retrying_and_next_startup_cleans_old() {
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    let tmp: TempDirGuard = TempDirGuard::new("wait_timeout");
    let current_exe: PathBuf = tmp.path().join("DH_ServerLauncher.exe");
    let backup_exe: PathBuf = sibling_suffixed_path(&current_exe, UPDATE_BACKUP_SUFFIX);
    fs::write(&current_exe, b"new").expect("write new exe");
    fs::write(&backup_exe, b"old").expect("write old exe");

    let mut child: Child = Command::new("findstr")
        .arg("^")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn hanging dummy process");
    let child_pid: u32 = child.id();

    let started: Instant = Instant::now();
    let cleaned: bool = wait_and_cleanup_previous_executable(&current_exe, child_pid, 150);
    let elapsed_ms: u128 = started.elapsed().as_millis();

    assert!(!cleaned, "timeout must fail without retrying");
    assert!(
        (100..5_000).contains(&elapsed_ms),
        "unexpected elapsed_ms={elapsed_ms}"
    );
    assert!(
        backup_exe.exists(),
        ".old remains when old PID never exited within timeout"
    );

    let _ = child.kill();
    let _ = child.wait();

    // Subsequent startup cleanup removes the leftover `.old`.
    cleanup_previous_executable(&current_exe);
    assert!(
        !backup_exe.exists(),
        "next startup cleanup must remove leftover .old"
    );
}

fn make_release_json_item(tag: &str, prerelease: bool, published_at: &str) -> String {
    format!(
        r#"{{
            "tag_name": "{tag}",
            "name": "DH_Tool_JA {tag}",
            "body": "notes {tag}",
            "draft": false,
            "prerelease": {prerelease},
            "html_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/tag/{tag}",
            "published_at": "{published_at}",
            "assets": [
                {{
                    "name": "DH_ClientLauncher.exe",
                    "size": 19000000,
                    "digest": "sha256:493534a3653351104f55f7ea9d794b561e5cbacd3d396ca291de24206f7bb5a2",
                    "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/{tag}/DH_ClientLauncher.exe"
                }}
            ]
        }}"#
    )
}

#[test]
fn pagination_constants_and_link_header_parser_enforce_per_page_15_and_github_security() {
    const {
        assert!(GITHUB_RELEASES_PER_PAGE == 15);
        assert!(MAX_RELEASE_PAGE_TURNS == 3);
        assert!(MAX_RELEASE_PAGE_NETWORK_RETRIES >= 1);
    }
    assert!(
        GITHUB_RELEASES_LIST_URL.ends_with("?per_page=15"),
        "expected per_page=15 in {GITHUB_RELEASES_LIST_URL}"
    );

    let current: ParsedHttpsUrl =
        parse_https_url(GITHUB_RELEASES_LIST_URL).expect("parse initial releases url");

    // Standard GitHub Link header with next + last.
    let link_next_last: &str = r#"<https://api.github.com/repositories/123456/releases?per_page=15&page=2>; rel="next", <https://api.github.com/repositories/123456/releases?per_page=15&page=5>; rel="last""#;
    assert_eq!(
        parse_next_link_header(link_next_last, &current).expect("parse next link"),
        Some("https://api.github.com/repositories/123456/releases?per_page=15&page=2".to_string())
    );

    // Unquoted rel=next and multi-token rel="prev next".
    let link_unquoted: &str =
        "<https://api.github.com/repositories/123456/releases?per_page=15&page=3>; rel=next";
    assert_eq!(
        parse_next_link_header(link_unquoted, &current).expect("parse unquoted rel=next"),
        Some("https://api.github.com/repositories/123456/releases?per_page=15&page=3".to_string())
    );
    let link_multi_rel: &str = r#"<https://api.github.com/repositories/123456/releases?per_page=15&page=4>; rel="prev NEXT""#;
    assert_eq!(
        parse_next_link_header(link_multi_rel, &current).expect("parse multi-token rel"),
        Some("https://api.github.com/repositories/123456/releases?per_page=15&page=4".to_string())
    );

    // Final page with only prev + first returns Ok(None).
    let link_last_page: &str = r#"<https://api.github.com/repositories/123456/releases?per_page=15&page=2>; rel="prev", <https://api.github.com/repositories/123456/releases?per_page=15&page=1>; rel="first""#;
    assert_eq!(
        parse_next_link_header(link_last_page, &current).expect("parse last page"),
        None
    );

    // Malicious non-GitHub or plaintext HTTP rel="next" MUST fail closed.
    let evil_host: &str = r#"<https://evil.example.com/releases?per_page=15&page=2>; rel="next""#;
    assert!(parse_next_link_header(evil_host, &current).is_err());
    let plain_http: &str =
        r#"<http://api.github.com/repositories/123456/releases?per_page=15&page=2>; rel="next""#;
    assert!(parse_next_link_header(plain_http, &current).is_err());
}

#[test]
fn paginated_release_collector_stops_early_when_both_channels_found_on_page_1() {
    let page1_json: String = format!(
        "[{}, {}]",
        make_release_json_item("v2.1.2-pre.1", true, "2026-12-02T05:00:00Z"),
        make_release_json_item("v2.1.1", false, "2026-12-01T05:00:00Z"),
    );

    let mut fetched_urls: Vec<String> = Vec::new();
    let res: UpdateCheckResult = collect_paginated_github_releases(
        GITHUB_RELEASES_LIST_URL,
        "2.1.0",
        CLIENT_LAUNCHER_ASSET_NAME,
        MAX_RELEASE_PAGE_TURNS,
        MAX_RELEASE_PAGE_NETWORK_RETRIES,
        |url: &str, page_turns: usize| {
            fetched_urls.push(format!("{page_turns}:{url}"));
            Ok(ReleasePageResponse {
                json_body: page1_json.clone(),
                next_page_url: Some(
                    "https://api.github.com/repositories/1/releases?per_page=15&page=2".to_string(),
                ),
            })
        },
        |_retry: usize| panic!("no network retry expected"),
    )
    .expect("collect page 1");

    assert_eq!(fetched_urls.len(), 1, "must stop immediately on page 1");
    assert_eq!(
        res.latest_release.as_ref().expect("official").tag_name,
        "v2.1.1"
    );
    assert_eq!(
        res.latest_prerelease.as_ref().expect("prerelease").tag_name,
        "v2.1.2-pre.1"
    );
}

#[test]
fn paginated_release_collector_caps_at_3_page_turns_and_excludes_network_retries_from_turn_budget()
{
    let page1_url: &str = GITHUB_RELEASES_LIST_URL;
    let page2_url: &str = "https://api.github.com/repositories/1/releases?per_page=15&page=2";
    let page3_url: &str = "https://api.github.com/repositories/1/releases?per_page=15&page=3";
    let page4_url: &str = "https://api.github.com/repositories/1/releases?per_page=15&page=4";
    let page5_url: &str = "https://api.github.com/repositories/1/releases?per_page=15&page=5";

    let page1_body: String = format!(
        "[{}]",
        make_release_json_item("v2.2.0-pre.4", true, "2026-12-04T00:00:00Z")
    );
    let page2_body: String = format!(
        "[{}]",
        make_release_json_item("v2.2.0-pre.3", true, "2026-12-03T00:00:00Z")
    );
    let page3_body: String = format!(
        "[{}]",
        make_release_json_item("v2.2.0-pre.2", true, "2026-12-02T00:00:00Z")
    );
    let page4_body: String = format!(
        "[{}, {}]",
        make_release_json_item("v2.2.0-pre.1", true, "2026-12-01T00:00:00Z"),
        make_release_json_item("v2.1.1", false, "2026-11-30T00:00:00Z")
    );

    // Every page suffers transient retryable failures before succeeding:
    // Page 1 fails 2x, Page 2 fails 2x, Page 3 fails 1x, Page 4 fails 2x -> 7 retries total,
    // yet all 3 page turns (Pages 1 -> 2 -> 3 -> 4) MUST still complete!
    let mut attempts_per_turn: [usize; 4] = [0; 4];
    let mut observed_turns: Vec<usize> = Vec::new();
    let mut retry_log: Vec<usize> = Vec::new();

    let res: UpdateCheckResult = collect_paginated_github_releases(
        page1_url,
        "2.1.0",
        CLIENT_LAUNCHER_ASSET_NAME,
        MAX_RELEASE_PAGE_TURNS,
        MAX_RELEASE_PAGE_NETWORK_RETRIES,
        |url: &str, page_turns: usize| {
            assert!(page_turns <= 3, "page_turns exceeded 3: {page_turns}");
            attempts_per_turn[page_turns] += 1;
            let attempt: usize = attempts_per_turn[page_turns];
            let fail_budget: usize = match page_turns {
                0 | 1 | 3 => 2,
                2 => 1,
                _ => 0,
            };
            if attempt <= fail_budget {
                return Err(ReleasePageFetchError::Retryable(format!(
                    "transient timeout on turn {page_turns} attempt {attempt}"
                )));
            }
            observed_turns.push(page_turns);
            match (page_turns, url) {
                (0, u) if u == page1_url => Ok(ReleasePageResponse {
                    json_body: page1_body.clone(),
                    next_page_url: Some(page2_url.to_string()),
                }),
                (1, u) if u == page2_url => Ok(ReleasePageResponse {
                    json_body: page2_body.clone(),
                    next_page_url: Some(page3_url.to_string()),
                }),
                (2, u) if u == page3_url => Ok(ReleasePageResponse {
                    json_body: page3_body.clone(),
                    next_page_url: Some(page4_url.to_string()),
                }),
                (3, u) if u == page4_url => Ok(ReleasePageResponse {
                    json_body: page4_body.clone(),
                    next_page_url: Some(page5_url.to_string()),
                }),
                _ => panic!("unexpected page turn {page_turns} url {url}"),
            }
        },
        |retry_attempt: usize| retry_log.push(retry_attempt),
    )
    .expect("all 4 pages should succeed despite transient retries");

    assert_eq!(observed_turns, vec![0, 1, 2, 3]);
    assert_eq!(retry_log, vec![1, 2, 1, 2, 1, 1, 2]);
    assert_eq!(
        res.latest_prerelease.as_ref().expect("prerelease").tag_name,
        "v2.2.0-pre.4"
    );
    assert_eq!(
        res.latest_release.as_ref().expect("official").tag_name,
        "v2.1.1"
    );

    // Now verify hard cap: when pages 1..4 are ALL pre-releases and page 5 has official release,
    // pagination stops after 3 page turns (page 4) and NEVER requests page 5.
    let mut visited_urls: Vec<String> = Vec::new();
    let capped_res: UpdateCheckResult = collect_paginated_github_releases(
        page1_url,
        "2.1.0",
        CLIENT_LAUNCHER_ASSET_NAME,
        MAX_RELEASE_PAGE_TURNS,
        MAX_RELEASE_PAGE_NETWORK_RETRIES,
        |url: &str, page_turns: usize| {
            assert_ne!(url, page5_url, "page 5 must never be requested");
            visited_urls.push(url.to_string());
            let next: Option<String> = match page_turns {
                0 => Some(page2_url.to_string()),
                1 => Some(page3_url.to_string()),
                2 => Some(page4_url.to_string()),
                3 => Some(page5_url.to_string()),
                _ => None,
            };
            Ok(ReleasePageResponse {
                json_body: page1_body.clone(),
                next_page_url: next,
            })
        },
        |_retry: usize| {},
    )
    .expect("capped pagination succeeds");

    assert_eq!(
        visited_urls,
        vec![page1_url, page2_url, page3_url, page4_url]
    );
    assert!(capped_res.latest_release.is_none());
    assert_eq!(
        capped_res
            .latest_prerelease
            .as_ref()
            .expect("prerelease")
            .tag_name,
        "v2.2.0-pre.4"
    );
}

#[test]
fn paginated_release_collector_aborts_immediately_on_fatal_error_and_stops_on_retry_exhaustion_or_cycle(
) {
    // 1. Fatal error (e.g., HTTP 403 rate limit) must NOT trigger any retry.
    let mut fatal_calls: usize = 0;
    let fatal_err: String = collect_paginated_github_releases(
        GITHUB_RELEASES_LIST_URL,
        "2.1.0",
        CLIENT_LAUNCHER_ASSET_NAME,
        MAX_RELEASE_PAGE_TURNS,
        MAX_RELEASE_PAGE_NETWORK_RETRIES,
        |_url: &str, _turns: usize| {
            fatal_calls += 1;
            Err(ReleasePageFetchError::Fatal("HTTP 403".to_string()))
        },
        |_retry: usize| panic!("fatal error must not retry"),
    )
    .expect_err("fatal error must return Err");
    assert_eq!(fatal_calls, 1);
    assert!(fatal_err.contains("403"));

    // 2. Exceeding per-page retry limit aborts with the last retryable error.
    let mut retry_calls: usize = 0;
    let mut backoffs: Vec<usize> = Vec::new();
    let retry_err: String = collect_paginated_github_releases(
        GITHUB_RELEASES_LIST_URL,
        "2.1.0",
        CLIENT_LAUNCHER_ASSET_NAME,
        MAX_RELEASE_PAGE_TURNS,
        MAX_RELEASE_PAGE_NETWORK_RETRIES,
        |_url: &str, _turns: usize| {
            retry_calls += 1;
            Err(ReleasePageFetchError::Retryable("timeout".to_string()))
        },
        |attempt: usize| backoffs.push(attempt),
    )
    .expect_err("exhausted retries must return Err");
    assert_eq!(retry_calls, MAX_RELEASE_PAGE_NETWORK_RETRIES + 1);
    assert_eq!(backoffs, vec![1, 2]);
    assert!(retry_err.contains("timeout"));

    // 3. Cyclic rel="next" pointing back to page 1 stops safely after 1 request.
    let mut cycle_calls: usize = 0;
    let cycle_res: UpdateCheckResult = collect_paginated_github_releases(
        GITHUB_RELEASES_LIST_URL,
        "2.1.0",
        CLIENT_LAUNCHER_ASSET_NAME,
        MAX_RELEASE_PAGE_TURNS,
        MAX_RELEASE_PAGE_NETWORK_RETRIES,
        |_url: &str, _turns: usize| {
            cycle_calls += 1;
            Ok(ReleasePageResponse {
                json_body: format!(
                    "[{}]",
                    make_release_json_item("v2.1.1", false, "2026-12-01T00:00:00Z")
                ),
                next_page_url: Some(GITHUB_RELEASES_LIST_URL.to_string()),
            })
        },
        |_retry: usize| {},
    )
    .expect("cycle guard stops cleanly");
    assert_eq!(cycle_calls, 1);
    assert_eq!(
        cycle_res
            .latest_release
            .as_ref()
            .expect("official")
            .tag_name,
        "v2.1.1"
    );
}
