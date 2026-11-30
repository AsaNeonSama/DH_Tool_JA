use std::path::Path;

use crate::consts::pak_mods::{
    ALLOWED_MOD_IMAGE_EXTENSIONS, DEFAULT_MOD_IMAGE_EXTENSION, R2_DEFAULT_BASE_URL,
};
use crate::pak_mods::paths::{validate_safe_pak_filename, validate_single_filename};
use crate::structs::pak_mods::ParsedHttpsUrl;

/// Serde default returning [`R2_DEFAULT_BASE_URL`] when `r2_base_url` is omitted in a manifest.
#[must_use]
pub(crate) fn default_r2_base_url() -> String {
    R2_DEFAULT_BASE_URL.to_string()
}

/// Parses a strict `https://` URL into host, port, and path-plus-query components for `WinHTTP`.
pub fn parse_https_url(url: &str) -> Result<ParsedHttpsUrl, String> {
    let trimmed: &str = url.trim();
    let rest: &str = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| format!("HTTPS 以外の URL は拒否されました: {trimmed}"))?;
    let without_fragment: &str = rest
        .split_once('#')
        .map_or(rest, |(before, _): (&str, &str)| before);

    let (authority, path_and_query): (&str, &str) = match without_fragment.find(['/', '?']) {
        Some(idx) => (&without_fragment[..idx], &without_fragment[idx..]),
        None => (without_fragment, "/"),
    };

    if authority.is_empty() || authority.contains('@') {
        return Err(format!("不正なホスト指定です: {trimmed}"));
    }

    let (host, port): (&str, u16) = if let Some((h, p_str)) = authority.split_once(':') {
        let parsed_port: u16 = p_str
            .parse::<u16>()
            .map_err(|_: std::num::ParseIntError| format!("不正なポート番号です: {p_str}"))?;
        if parsed_port == 0 {
            return Err("ポート番号 0 は使用できません。".to_string());
        }
        (h, parsed_port)
    } else {
        (authority, 443)
    };

    if host.is_empty()
        || host
            .bytes()
            .any(|b: u8| !(b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
    {
        return Err(format!("不正なホスト名です: {host}"));
    }

    let normalized_pq: String = if path_and_query.is_empty() {
        "/".to_string()
    } else if path_and_query.starts_with('?') {
        format!("/{path_and_query}")
    } else {
        path_and_query.to_string()
    };

    Ok(ParsedHttpsUrl {
        host: host.to_string(),
        port,
        path_and_query: normalized_pq,
    })
}

/// Validates and normalizes an R2 HTTPS base endpoint URL (stripping trailing slashes and
/// rejecting query strings, fragments, or non-HTTPS schemes).
pub fn normalize_r2_base_url(base_url: &str) -> Result<String, String> {
    let trimmed: &str = base_url.trim();
    if trimmed.is_empty() {
        return Err("R2 配布エンドポイント URL が未設定です。".to_string());
    }
    if trimmed.contains('?') || trimmed.contains('#') {
        return Err(format!(
            "R2 ベース URL にクエリまたはフラグメントは指定できません: {trimmed}"
        ));
    }

    let parsed: ParsedHttpsUrl = parse_https_url(trimmed)?;
    let trimmed_path: &str = parsed.path_and_query.trim_end_matches('/');
    let authority: String = if parsed.port == 443 {
        parsed.host
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    if trimmed_path.is_empty() {
        Ok(format!("https://{authority}"))
    } else {
        Ok(format!("https://{authority}{trimmed_path}"))
    }
}

/// Validates that a single filename is safe for both local paths and R2 HTTPS URL path segments.
fn validate_r2_object_filename(filename: &str) -> Result<&str, String> {
    let valid: &str = validate_single_filename(filename)?;
    if valid
        .bytes()
        .any(|b: u8| b.is_ascii_whitespace() || b == b'?' || b == b'#' || b == b'%')
    {
        return Err(format!(
            "R2 オブジェクト名に使用できない文字が含まれています: {valid}"
        ));
    }
    Ok(valid)
}

/// Validates a configured preview image filename or derives `<pak_stem>.png` when omitted.
pub fn resolve_mod_image_filename(
    pak_filename: &str,
    configured_image_filename: Option<&str>,
) -> Result<String, String> {
    if let Some(raw) = configured_image_filename {
        let trimmed: &str = raw.trim();
        if !trimmed.is_empty() {
            let valid: &str = validate_r2_object_filename(trimmed)?;
            let path: &Path = Path::new(valid);
            let ext_ok: bool = path
                .extension()
                .and_then(std::ffi::OsStr::to_str)
                .is_some_and(|ext: &str| {
                    ALLOWED_MOD_IMAGE_EXTENSIONS
                        .iter()
                        .any(|allowed: &&str| ext.eq_ignore_ascii_case(allowed))
                });
            let stem_ok: bool = path
                .file_stem()
                .and_then(std::ffi::OsStr::to_str)
                .is_some_and(|stem: &str| !stem.is_empty() && stem != "." && stem != "..");
            if !ext_ok || !stem_ok {
                return Err(format!(
                    "対応していないプレビュー画像ファイル名です: {valid}"
                ));
            }
            return Ok(valid.to_string());
        }
    }

    let valid_pak: &str = validate_safe_pak_filename(pak_filename)?;
    let Some(stem): Option<&str> = Path::new(valid_pak)
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
    else {
        return Err(format!(
            "PAK ファイル名から画像ベース名を取得できません: {valid_pak}"
        ));
    };
    let derived: String = format!("{stem}.{DEFAULT_MOD_IMAGE_EXTENSION}");
    let _checked: &str = validate_r2_object_filename(&derived)?;
    Ok(derived)
}

/// Builds the full R2 HTTPS download URL for a validated `.pak` archive (`<base>/<pak_filename>`).
pub fn build_r2_pak_download_url(base_url: &str, pak_filename: &str) -> Result<String, String> {
    let base: String = normalize_r2_base_url(base_url)?;
    let valid_pak: &str = validate_safe_pak_filename(pak_filename)?;
    let safe_obj: &str = validate_r2_object_filename(valid_pak)?;
    Ok(format!("{base}/{safe_obj}"))
}

/// Builds the paired R2 preview image filename and HTTPS URL (`<base>/<image_filename>`).
pub fn build_r2_mod_image_url(
    base_url: &str,
    pak_filename: &str,
    configured_image_filename: Option<&str>,
) -> Result<(String, String), String> {
    let base: String = normalize_r2_base_url(base_url)?;
    let image_filename: String =
        resolve_mod_image_filename(pak_filename, configured_image_filename)?;
    let url: String = format!("{base}/{image_filename}");
    Ok((image_filename, url))
}

/// Resolves an HTTP `Location` redirect header against `current`, enforcing HTTPS-only targets.
pub fn resolve_redirect_url(current: &ParsedHttpsUrl, location: &str) -> Result<String, String> {
    let trimmed: &str = location.trim();
    if trimmed.is_empty() {
        return Err("リダイレクト先の Location ヘッダが空です。".to_string());
    }
    if trimmed.starts_with("https://") {
        let _validated: ParsedHttpsUrl = parse_https_url(trimmed)?;
        return Ok(trimmed.to_string());
    }
    if trimmed.starts_with("http://") {
        return Err("暗号化されていない HTTP へのリダイレクトは許可されていません。".to_string());
    }
    if let Some(without_slashes) = trimmed.strip_prefix("//") {
        let candidate: String = format!("https://{without_slashes}");
        let _validated: ParsedHttpsUrl = parse_https_url(&candidate)?;
        return Ok(candidate);
    }

    let authority: String = if current.port == 443 {
        current.host.clone()
    } else {
        format!("{}:{}", current.host, current.port)
    };
    let candidate: String = if trimmed.starts_with('/') {
        format!("https://{authority}{trimmed}")
    } else {
        format!("https://{authority}/{trimmed}")
    };
    let _validated: ParsedHttpsUrl = parse_https_url(&candidate)?;
    Ok(candidate)
}

/// Returns `true` when an HTTP `Content-Type` header indicates an HTML document.
#[must_use]
pub fn is_html_content_type(content_type: &str) -> bool {
    let media_type: String = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    media_type == "text/html" || media_type == "application/xhtml+xml"
}
