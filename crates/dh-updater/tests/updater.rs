use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dh_updater::apply::sibling_suffixed_path;
use dh_updater::consts::{
    CLIENT_LAUNCHER_ASSET_NAME, PE_MACHINE_AMD64, SERVER_LAUNCHER_ASSET_NAME, UPDATE_BACKUP_SUFFIX,
    UPDATE_TEMP_SUFFIX,
};
use dh_updater::http::{is_allowed_github_host, is_allowed_github_https_url, is_html_content_type};
use dh_updater::structs::{ParsedHttpsUrl, SemVer, UpdateCheckResult};
use dh_updater::{
    cleanup_previous_executable, evaluate_github_release_json, extract_sha256_digest,
    is_newer_stable_version, parse_https_url, parse_stable_semver, replace_executable_and_spawn,
    resolve_redirect_url, validate_pe_x64_executable,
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

#[test]
fn stable_semver_parser_accepts_official_versions_and_rejects_prereleases() {
    assert_eq!(
        parse_stable_semver("v2.1.0"),
        Some(SemVer {
            major: 2,
            minor: 1,
            patch: 0
        })
    );
    assert_eq!(
        parse_stable_semver("v2.2.0"),
        Some(SemVer {
            major: 2,
            minor: 2,
            patch: 0
        })
    );
    assert_eq!(
        parse_stable_semver("2.1.0"),
        Some(SemVer {
            major: 2,
            minor: 1,
            patch: 0
        })
    );
    assert_eq!(
        parse_stable_semver("v2.1.0-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"),
        None
    );
    assert_eq!(parse_stable_semver("v2.2.0-rc.1"), None);
    assert_eq!(parse_stable_semver("v2.2"), None);
    assert_eq!(parse_stable_semver("v2.2.0+meta"), None);

    assert!(is_newer_stable_version("2.0.0", "v2.1.0"));
    assert!(is_newer_stable_version("2.0.9", "2.1.0"));
    assert!(is_newer_stable_version("2.1.0", "v2.1.1"));
    assert!(is_newer_stable_version("2.1.0", "v2.2.0"));
    assert!(is_newer_stable_version("2.1.0", "v3.0.0"));
    assert!(!is_newer_stable_version("2.1.0", "v2.1.0"));
    assert!(!is_newer_stable_version("2.1.0", "v2.0.9"));
    assert!(!is_newer_stable_version(
        "2.1.0",
        "v2.2.0-pre.01a22d29-df05-7608-a6eb-a5fb16fd070b"
    ));
}

#[test]
fn github_release_evaluator_selects_matching_asset_and_filters_prerelease_or_draft() {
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
            },
            {
                "name": "DH_ServerLauncher.exe",
                "size": 18250240,
                "digest": "sha256:438096e446328698288ab0cd72dddf3c2560739eca1d93b05baebf5039a9777c",
                "browser_download_url": "https://github.com/AsaNeonSama/DH_Tool_JA/releases/download/v2.2.0/DH_ServerLauncher.exe"
            }
        ]
    }"#;

    let client_res: UpdateCheckResult =
        evaluate_github_release_json(stable_json, "2.1.0", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("evaluate stable client release");
    assert!(client_res.update_available);
    let client_info = client_res.update.expect("client update info");
    assert_eq!(client_info.latest_version, "2.2.0");
    assert_eq!(client_info.asset_name, CLIENT_LAUNCHER_ASSET_NAME);
    assert_eq!(
        client_info.expected_sha256.as_deref(),
        Some("493534a3653351104f55f7ea9d794b561e5cbacd3d396ca291de24206f7bb5a2")
    );

    let server_res: UpdateCheckResult =
        evaluate_github_release_json(stable_json, "2.1.0", SERVER_LAUNCHER_ASSET_NAME)
            .expect("evaluate stable server release");
    assert!(server_res.update_available);
    assert_eq!(
        server_res.update.expect("server update info").asset_name,
        SERVER_LAUNCHER_ASSET_NAME
    );

    // Same version must not offer an update.
    let same_ver: UpdateCheckResult =
        evaluate_github_release_json(stable_json, "2.2.0", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("same version");
    assert!(!same_ver.update_available);
    assert!(same_ver.update.is_none());

    // Prerelease flag must be ignored even if tag looks stable.
    let prerelease_json: String =
        stable_json.replace("\"prerelease\": false", "\"prerelease\": true");
    let pre_res: UpdateCheckResult =
        evaluate_github_release_json(&prerelease_json, "2.1.0", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("prerelease ignored");
    assert!(!pre_res.update_available);

    // Draft flag must be ignored.
    let draft_json: String = stable_json.replace("\"draft\": false", "\"draft\": true");
    let draft_res: UpdateCheckResult =
        evaluate_github_release_json(&draft_json, "2.1.0", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("draft ignored");
    assert!(!draft_res.update_available);

    // Official v2.1.0 release tag is accepted as stable non-prerelease version "2.1.0".
    let v210_json: String = stable_json.replace("v2.2.0", "v2.1.0");
    let v210_res: UpdateCheckResult =
        evaluate_github_release_json(&v210_json, "2.0.0", CLIENT_LAUNCHER_ASSET_NAME)
            .expect("evaluate official v2.1.0 release");
    assert!(v210_res.update_available);
    assert_eq!(
        v210_res.update.expect("v2.1.0 update info").latest_version,
        "2.1.0"
    );

    assert_eq!(extract_sha256_digest(Some("sha256:short")), None);
    assert_eq!(extract_sha256_digest(Some("md5:abcdef")), None);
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
