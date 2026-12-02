use std::cmp::Ordering;

use crate::consts::{MAX_RELEASE_NOTES_CHARS, SHA256_HEX_LEN};
use crate::http::is_allowed_github_https_url;
use crate::structs::{
    GitHubReleaseAsset, GitHubReleasePayload, ParsedVersion, RankedReleaseCandidate,
    ReleaseCandidateTracker, SemVer, UpdateCandidateInfo, UpdateChannel, UpdateCheckResult,
};

impl ParsedVersion {
    /// Returns `true` when this semantic version represents a pre-release build.
    #[must_use]
    pub const fn is_prerelease(&self) -> bool {
        self.prerelease.is_some()
    }

    /// Formats the normalized semantic version string without a leading `'v'` prefix.
    #[must_use]
    pub fn normalized_string(&self) -> String {
        match self.prerelease.as_deref() {
            Some(pre) if !pre.is_empty() => {
                format!("{}.{}.{}-{pre}", self.major, self.minor, self.patch)
            }
            _ => format!("{}.{}.{}", self.major, self.minor, self.patch),
        }
    }
}

/// Compares two ASCII strings case-insensitively without heap allocation.
fn compare_ascii_case_insensitive(a: &str, b: &str) -> Ordering {
    let mut a_bytes: std::str::Bytes<'_> = a.bytes();
    let mut b_bytes: std::str::Bytes<'_> = b.bytes();
    loop {
        match (a_bytes.next(), b_bytes.next()) {
            (Some(ab), Some(bb)) => {
                let cmp: Ordering = ab.to_ascii_lowercase().cmp(&bb.to_ascii_lowercase());
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

/// Compares two non-empty dot-separated `SemVer` 2.0.0 prerelease segments.
/// Numeric segments compare numerically without integer overflow, numeric segments sort below
/// alphanumeric segments, and alphanumeric segments (including `UUIDv7` hex strings) compare
/// lexicographically in ASCII case-insensitive order.
fn compare_prerelease_segment(a: &str, b: &str) -> Ordering {
    let a_numeric: bool = !a.is_empty() && a.bytes().all(|byte: u8| byte.is_ascii_digit());
    let b_numeric: bool = !b.is_empty() && b.bytes().all(|byte: u8| byte.is_ascii_digit());
    match (a_numeric, b_numeric) {
        (true, true) => {
            let a_trimmed: &str = a.trim_start_matches('0');
            let b_trimmed: &str = b.trim_start_matches('0');
            a_trimmed
                .len()
                .cmp(&b_trimmed.len())
                .then_with(|| a_trimmed.cmp(b_trimmed))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => compare_ascii_case_insensitive(a, b),
    }
}

/// Compares two `SemVer` 2.0.0 prerelease suffixes (supporting empty synthetic markers).
fn compare_prerelease_identifiers(a: &str, b: &str) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => {
            let mut a_parts: std::str::Split<'_, char> = a.split('.');
            let mut b_parts: std::str::Split<'_, char> = b.split('.');
            loop {
                match (a_parts.next(), b_parts.next()) {
                    (Some(seg_a), Some(seg_b)) => {
                        let cmp: Ordering = compare_prerelease_segment(seg_a, seg_b);
                        if cmp != Ordering::Equal {
                            return cmp;
                        }
                    }
                    (Some(_), None) => return Ordering::Greater,
                    (None, Some(_)) => return Ordering::Less,
                    (None, None) => return Ordering::Equal,
                }
            }
        }
    }
}

impl Ord for ParsedVersion {
    /// Compares two semantic versions: `(major, minor, patch)` first, then official Release (`None`)
    /// strictly greater than any Pre-Release (`Some(_)`), then `SemVer` prerelease precedence.
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease_identifiers(a, b),
            })
    }
}

impl PartialOrd for ParsedVersion {
    /// Delegates partial ordering to [`Ord::cmp`].
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for ParsedVersion {
    /// Compares semantic version equality consistently with [`Ord::cmp`].
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ParsedVersion {}

/// Trims whitespace and strips an optional leading `'v'` or `'V'` prefix from a version/tag string.
#[must_use]
pub fn normalize_version_str(raw: &str) -> &str {
    let trimmed: &str = raw.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
}

/// Parses strictly three dot-separated ASCII decimal components (`MAJOR.MINOR.PATCH`).
fn parse_core_semver(core: &str) -> Option<(u64, u64, u64)> {
    let mut parts: std::str::Split<'_, char> = core.split('.');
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
    Some((major, minor, patch))
}

/// Validates a single dot-separated `SemVer` 2.0.0 prerelease identifier segment (`[0-9A-Za-z-]+`).
fn is_valid_prerelease_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte: u8| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Parses an official or pre-release semantic version (`X.Y.Z`, `vX.Y.Z`, `X.Y.Z-pre.<uuidv7>`, etc.).
/// Build metadata (`+...`) and malformed prerelease segments are rejected.
#[must_use]
pub fn parse_semver(raw: &str) -> Option<ParsedVersion> {
    let stripped: &str = normalize_version_str(raw);
    if stripped.is_empty() || stripped.contains('+') {
        return None;
    }

    if let Some((core, pre)) = stripped.split_once('-') {
        let (major, minor, patch): (u64, u64, u64) = parse_core_semver(core)?;
        if pre.is_empty() || !pre.split('.').all(is_valid_prerelease_segment) {
            return None;
        }
        Some(ParsedVersion {
            major,
            minor,
            patch,
            prerelease: Some(pre.to_string()),
        })
    } else {
        let (major, minor, patch): (u64, u64, u64) = parse_core_semver(stripped)?;
        Some(ParsedVersion {
            major,
            minor,
            patch,
            prerelease: None,
        })
    }
}

/// Parses a strictly stable semantic version string (`X.Y.Z` or `vX.Y.Z`).
/// Any prerelease suffix (e.g. `-pre.*`, `-rc.1`), build metadata (`+...`), or non-numeric
/// segment is rejected so prerelease tags can never be classified as official releases.
#[must_use]
pub fn parse_stable_semver(raw: &str) -> Option<SemVer> {
    let parsed: ParsedVersion = parse_semver(raw)?;
    if parsed.is_prerelease() {
        return None;
    }
    Some(SemVer {
        major: parsed.major,
        minor: parsed.minor,
        patch: parsed.patch,
    })
}

/// Compares two semantic version strings (official or pre-release) under strict precedence rules.
#[must_use]
pub fn compare_versions(left: &str, right: &str) -> Option<Ordering> {
    let left_ver: ParsedVersion = parse_semver(left)?;
    let right_ver: ParsedVersion = parse_semver(right)?;
    Some(left_ver.cmp(&right_ver))
}

/// Returns `true` when `remote_tag` strictly outranks `current_version` (supporting both official and pre-release versions).
#[must_use]
pub fn is_newer_version(current_version: &str, remote_tag: &str) -> bool {
    compare_versions(remote_tag, current_version) == Some(Ordering::Greater)
}

/// Returns `true` when `remote_tag` is a strictly stable official `X.Y.Z` version strictly greater
/// than `current_version` (where `current_version` may be either an official release or a pre-release,
/// so e.g. official `v2.1.1` outranks pre-release `2.1.1-pre.<uuidv7>`).
#[must_use]
pub fn is_newer_stable_version(current_version: &str, remote_tag: &str) -> bool {
    let Some(current): Option<ParsedVersion> = parse_semver(current_version) else {
        return false;
    };
    let Some(remote): Option<ParsedVersion> = parse_semver(remote_tag) else {
        return false;
    };
    !remote.is_prerelease() && remote > current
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

/// Returns `true` when `candidate` outranks `incumbent` by `(sort_version, published_at, tag_name)`.
fn is_higher_ranked(
    candidate: &RankedReleaseCandidate,
    incumbent: &RankedReleaseCandidate,
) -> bool {
    candidate
        .sort_version
        .cmp(&incumbent.sort_version)
        .then_with(|| candidate.published_at.cmp(&incumbent.published_at))
        .then_with(|| candidate.info.tag_name.cmp(&incumbent.info.tag_name))
        == Ordering::Greater
}

impl ReleaseCandidateTracker {
    /// Creates an incremental GitHub Release evaluator bound to `current_version`.
    #[must_use]
    pub(crate) fn new(current_version: &str) -> Self {
        let normalized_current: &str = normalize_version_str(current_version);
        let current_parsed: Option<ParsedVersion> = parse_semver(current_version);
        let current_version_display: String = current_parsed.as_ref().map_or_else(
            || normalized_current.to_string(),
            ParsedVersion::normalized_string,
        );
        let current_is_prerelease: bool = current_parsed.as_ref().map_or_else(
            || normalized_current.contains('-'),
            ParsedVersion::is_prerelease,
        );
        Self {
            current_version_display,
            current_parsed,
            current_is_prerelease,
            best_release: None,
            best_prerelease: None,
        }
    }

    /// Returns `true` once both an official Release candidate and a Pre-Release candidate have been found.
    #[must_use]
    pub(crate) const fn has_both_channels(&self) -> bool {
        self.best_release.is_some() && self.best_prerelease.is_some()
    }

    /// Ingests one page of GitHub Releases, updating the highest valid official Release and Pre-Release.
    pub(crate) fn ingest_releases(
        &mut self,
        releases: &[GitHubReleasePayload],
        expected_asset_name: &str,
    ) -> Result<(), String> {
        for release in releases {
            if release.draft {
                continue;
            }

            let Some(asset): Option<&GitHubReleaseAsset> =
                release.assets.iter().find(|item: &&GitHubReleaseAsset| {
                    item.name.eq_ignore_ascii_case(expected_asset_name)
                })
            else {
                continue;
            };

            if !is_allowed_github_https_url(&asset.browser_download_url) {
                return Err(format!(
                    "配布アセット URL が許可された GitHub HTTPS ドメインではありません: {}",
                    asset.browser_download_url
                ));
            }

            let Some(parsed_tag): Option<ParsedVersion> = parse_semver(&release.tag_name) else {
                continue;
            };

            let is_prerelease: bool = release.prerelease || parsed_tag.is_prerelease();
            let channel: UpdateChannel = if is_prerelease {
                UpdateChannel::Prerelease
            } else {
                UpdateChannel::Release
            };

            let sort_version: ParsedVersion = if is_prerelease && !parsed_tag.is_prerelease() {
                ParsedVersion {
                    major: parsed_tag.major,
                    minor: parsed_tag.minor,
                    patch: parsed_tag.patch,
                    prerelease: Some(String::new()),
                }
            } else {
                parsed_tag.clone()
            };

            let (is_newer_than_current, is_same_as_current): (bool, bool) =
                if let Some(ref cur) = self.current_parsed {
                    match sort_version.cmp(cur) {
                        Ordering::Greater => (true, false),
                        Ordering::Equal => (false, true),
                        Ordering::Less => (false, false),
                    }
                } else {
                    (false, false)
                };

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
            let sha256: Option<String> = extract_sha256_digest(asset.digest.as_deref());

            let ranked: RankedReleaseCandidate = RankedReleaseCandidate {
                sort_version,
                published_at: published_at.clone(),
                info: UpdateCandidateInfo {
                    channel,
                    is_prerelease,
                    tag_name: release.tag_name.clone(),
                    version: parsed_tag.normalized_string(),
                    release_name,
                    release_notes,
                    release_url: release.html_url.trim().to_string(),
                    published_at,
                    asset_name: asset.name.clone(),
                    asset_size: asset.size,
                    download_url: asset.browser_download_url.clone(),
                    sha256,
                    is_newer_than_current,
                    is_same_as_current,
                },
            };

            let target_slot: &mut Option<RankedReleaseCandidate> = match channel {
                UpdateChannel::Release => &mut self.best_release,
                UpdateChannel::Prerelease => &mut self.best_prerelease,
            };
            let should_replace: bool =
                target_slot
                    .as_ref()
                    .is_none_or(|incumbent: &RankedReleaseCandidate| {
                        is_higher_ranked(&ranked, incumbent)
                    });
            if should_replace {
                *target_slot = Some(ranked);
            }
        }
        Ok(())
    }

    /// Finalizes accumulated candidates into an [`UpdateCheckResult`].
    #[must_use]
    pub(crate) fn finish(self) -> UpdateCheckResult {
        let latest_release: Option<UpdateCandidateInfo> = self
            .best_release
            .map(|candidate: RankedReleaseCandidate| candidate.info);
        let latest_prerelease: Option<UpdateCandidateInfo> = self
            .best_prerelease
            .map(|candidate: RankedReleaseCandidate| candidate.info);

        let should_auto_prompt_release: bool = latest_release
            .as_ref()
            .is_some_and(|rel: &UpdateCandidateInfo| rel.is_newer_than_current);
        let is_current_latest_release: bool = if self.current_parsed.is_none() {
            false
        } else if let Some(ref rel) = latest_release {
            !rel.is_newer_than_current
        } else {
            !self.current_is_prerelease
        };

        UpdateCheckResult {
            current_version: self.current_version_display,
            current_is_prerelease: self.current_is_prerelease,
            is_current_latest_release,
            should_auto_prompt_release,
            latest_release,
            latest_prerelease,
        }
    }
}

/// Evaluates a slice of GitHub Releases against `current_version` and `expected_asset_name`,
/// selecting the highest valid official Release and highest valid Pre-Release carrying the target
/// launcher executable asset.
pub fn evaluate_github_releases(
    releases: &[GitHubReleasePayload],
    current_version: &str,
    expected_asset_name: &str,
) -> Result<UpdateCheckResult, String> {
    let mut tracker: ReleaseCandidateTracker = ReleaseCandidateTracker::new(current_version);
    tracker.ingest_releases(releases, expected_asset_name)?;
    Ok(tracker.finish())
}

/// Evaluates a GitHub Releases list REST API JSON array against `current_version` and
/// `expected_asset_name`.
pub fn evaluate_github_releases_json(
    json_body: &str,
    current_version: &str,
    expected_asset_name: &str,
) -> Result<UpdateCheckResult, String> {
    let releases: Vec<GitHubReleasePayload> =
        serde_json::from_str(json_body).map_err(|err: serde_json::Error| {
            format!("GitHub Releases JSON の解析に失敗しました: {err}")
        })?;
    evaluate_github_releases(&releases, current_version, expected_asset_name)
}

/// Evaluates a single GitHub Release REST API JSON object against `current_version` and
/// `expected_asset_name`.
pub fn evaluate_github_release_json(
    json_body: &str,
    current_version: &str,
    expected_asset_name: &str,
) -> Result<UpdateCheckResult, String> {
    let release: GitHubReleasePayload =
        serde_json::from_str(json_body).map_err(|err: serde_json::Error| {
            format!("GitHub Release JSON の解析に失敗しました: {err}")
        })?;
    evaluate_github_releases(&[release], current_version, expected_asset_name)
}

/// Resolves and validates the user-selected update candidate from a cached [`UpdateCheckResult`],
/// preventing untrusted URL injection, stale-tag mismatches, and redundant same-version updates.
pub fn resolve_selected_update_candidate<'a>(
    check_result: &'a UpdateCheckResult,
    channel: UpdateChannel,
    expected_tag: Option<&str>,
) -> Result<&'a UpdateCandidateInfo, String> {
    let candidate: &UpdateCandidateInfo = match channel {
        UpdateChannel::Release => check_result.latest_release.as_ref().ok_or_else(|| {
            "更新可能な正式リリース情報が見つかりません。先に更新確認を実行してください。"
                .to_string()
        })?,
        UpdateChannel::Prerelease => check_result.latest_prerelease.as_ref().ok_or_else(|| {
            "更新可能なプレリリース情報が見つかりません。先に更新確認を実行してください。"
                .to_string()
        })?,
    };

    if let Some(tag) = expected_tag
        .map(str::trim)
        .filter(|value: &&str| !value.is_empty())
    {
        if candidate.tag_name != tag {
            return Err(
                "選択されたバージョンと最新の確認結果が一致しません。再度更新確認を実行してください。"
                    .to_string(),
            );
        }
    }

    if candidate.is_same_as_current {
        return Err("既に同じバージョンを実行しています。".to_string());
    }

    if !is_allowed_github_https_url(&candidate.download_url) {
        return Err(format!(
            "許可されていない更新ダウンロード URL です: {}",
            candidate.download_url
        ));
    }

    Ok(candidate)
}
