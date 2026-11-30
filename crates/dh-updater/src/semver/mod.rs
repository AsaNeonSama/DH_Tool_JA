use crate::consts::{MAX_RELEASE_NOTES_CHARS, SHA256_HEX_LEN};
use crate::http::is_allowed_github_https_url;
use crate::structs::{
    GitHubReleaseAsset, GitHubReleasePayload, SemVer, UpdateAvailableInfo, UpdateCheckResult,
};

/// Parses a strictly stable semantic version string (`X.Y.Z` or `vX.Y.Z`).
/// Any prerelease suffix (e.g. `-pre.*`, `-rc.1`), build metadata (`+...`), or non-numeric
/// segment is rejected so prerelease tags can never trigger official auto-updates.
#[must_use]
pub fn parse_stable_semver(raw: &str) -> Option<SemVer> {
    let trimmed: &str = raw.trim();
    let stripped: &str = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    if stripped.is_empty() || stripped.contains('-') || stripped.contains('+') {
        return None;
    }

    let mut parts: std::str::Split<'_, char> = stripped.split('.');
    let major_str: &str = parts.next()?;
    let minor_str: &str = parts.next()?;
    let patch_str: &str = parts.next()?;
    if parts.next().is_some() {
        return None;
    }

    if major_str.is_empty()
        || minor_str.is_empty()
        || patch_str.is_empty()
        || !major_str.bytes().all(|b: u8| b.is_ascii_digit())
        || !minor_str.bytes().all(|b: u8| b.is_ascii_digit())
        || !patch_str.bytes().all(|b: u8| b.is_ascii_digit())
    {
        return None;
    }

    let major: u64 = major_str.parse::<u64>().ok()?;
    let minor: u64 = minor_str.parse::<u64>().ok()?;
    let patch: u64 = patch_str.parse::<u64>().ok()?;

    Some(SemVer {
        major,
        minor,
        patch,
    })
}

/// Returns `true` when `remote_tag` parses as a stable `X.Y.Z` version strictly greater than `current_version`.
#[must_use]
pub fn is_newer_stable_version(current_version: &str, remote_tag: &str) -> bool {
    let Some(current): Option<SemVer> = parse_stable_semver(current_version) else {
        return false;
    };
    let Some(remote): Option<SemVer> = parse_stable_semver(remote_tag) else {
        return false;
    };
    remote > current
}

/// Extracts and validates a 64-character lowercase SHA-256 hex digest from GitHub's `asset.digest`
/// field (expected format: `"sha256:<64 hex chars>"`).
#[must_use]
pub fn extract_sha256_digest(raw_digest: Option<&str>) -> Option<String> {
    let trimmed: &str = raw_digest?.trim();
    let hex_part: &str = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("SHA256:"))?
        .trim();
    if hex_part.len() != SHA256_HEX_LEN || !hex_part.bytes().all(|b: u8| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex_part.to_ascii_lowercase())
}

/// Truncates release notes safely on UTF-8 character boundaries for UI display.
fn truncate_release_notes(raw: &str) -> String {
    let normalized: String = raw.replace("\r\n", "\n").trim().to_string();
    if normalized.chars().count() <= MAX_RELEASE_NOTES_CHARS {
        return normalized;
    }
    let truncated: String = normalized.chars().take(MAX_RELEASE_NOTES_CHARS).collect();
    format!("{truncated}\n...")
}

/// Evaluates a GitHub Releases REST API JSON body against `current_version` and `expected_asset_name`.
/// Only non-draft, non-prerelease releases with a strictly newer stable `X.Y.Z` tag and a matching
/// HTTPS asset are reported as update candidates.
pub fn evaluate_github_release_json(
    json_body: &str,
    current_version: &str,
    expected_asset_name: &str,
) -> Result<UpdateCheckResult, String> {
    let release: GitHubReleasePayload =
        serde_json::from_str(json_body).map_err(|err: serde_json::Error| {
            format!("GitHub Release JSON の解析に失敗しました: {err}")
        })?;

    let no_update: UpdateCheckResult = UpdateCheckResult {
        current_version: current_version.to_string(),
        update_available: false,
        update: None,
    };

    if release.draft || release.prerelease {
        return Ok(no_update);
    }

    let Some(remote_ver): Option<SemVer> = parse_stable_semver(&release.tag_name) else {
        return Ok(no_update);
    };
    if !is_newer_stable_version(current_version, &release.tag_name) {
        return Ok(no_update);
    }

    let Some(asset): Option<&GitHubReleaseAsset> = release
        .assets
        .iter()
        .find(|item: &&GitHubReleaseAsset| item.name.eq_ignore_ascii_case(expected_asset_name))
    else {
        return Ok(no_update);
    };

    if !is_allowed_github_https_url(&asset.browser_download_url) {
        return Err(format!(
            "配布アセット URL が許可された GitHub HTTPS ドメインではありません: {}",
            asset.browser_download_url
        ));
    }

    let latest_version: String = format!(
        "{}.{}.{}",
        remote_ver.major, remote_ver.minor, remote_ver.patch
    );
    let release_name: String = release
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s: &&str| !s.is_empty())
        .map_or_else(|| release.tag_name.clone(), str::to_string);
    let release_notes: String = release
        .body
        .as_deref()
        .map_or_default(truncate_release_notes);
    let published_at: String = release
        .published_at
        .as_deref()
        .map_or("", str::trim)
        .to_string();
    let expected_sha256: Option<String> = extract_sha256_digest(asset.digest.as_deref());

    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        update_available: true,
        update: Some(UpdateAvailableInfo {
            current_version: current_version.to_string(),
            latest_version,
            tag_name: release.tag_name,
            release_name,
            release_notes,
            release_url: release.html_url,
            published_at,
            asset_name: asset.name.clone(),
            asset_size: asset.size,
            download_url: asset.browser_download_url.clone(),
            expected_sha256,
        }),
    })
}
