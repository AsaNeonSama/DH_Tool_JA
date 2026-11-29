use std::fmt::Write as _;

use crate::consts::pak_mods::{GDRIVE_DOWNLOAD_BASE_URL, MAX_GDRIVE_ID_LEN, MIN_GDRIVE_ID_LEN};
use crate::structs::pak_mods::ParsedHttpsUrl;

/// Returns `true` if `candidate` matches Google Drive's file ID character set and length bounds.
#[must_use]
pub fn is_valid_gdrive_id(candidate: &str) -> bool {
    let len: usize = candidate.len();
    if !(MIN_GDRIVE_ID_LEN..=MAX_GDRIVE_ID_LEN).contains(&len) {
        return false;
    }
    candidate
        .bytes()
        .all(|b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Extracts a specific query parameter value from a URL's query string (`k1=v1&k2=v2`).
fn extract_query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        if k.eq_ignore_ascii_case(key) && !v.is_empty() {
            return Some(v);
        }
    }
    None
}

/// Extracts a Google Drive file identifier from any supported share URL or bare file ID:
/// - `https://drive.google.com/file/d/<ID>/view...`
/// - `https://drive.google.com/open?id=<ID>`
/// - `https://drive.google.com/uc?id=<ID>&...`
/// - `https://drive.usercontent.google.com/download?id=<ID>&...`
/// - Bare `<ID>`
pub fn extract_gdrive_file_id(input: &str) -> Result<String, String> {
    let trimmed: &str = input.trim();
    if trimmed.is_empty() {
        return Err("Google Drive の配布リンクが未設定です。".to_string());
    }

    if !trimmed.contains("://") && !trimmed.contains('/') && !trimmed.contains('?') {
        if is_valid_gdrive_id(trimmed) {
            return Ok(trimmed.to_string());
        }
        return Err(format!("不正な Google Drive ファイル ID です: {trimmed}"));
    }

    let after_scheme: &str = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| format!("対応していない URL スキームです: {trimmed}"))?;

    let without_fragment: &str = after_scheme
        .split_once('#')
        .map_or(after_scheme, |(before, _): (&str, &str)| before);

    let (authority, path_and_query): (&str, &str) = match without_fragment.find(['/', '?']) {
        Some(idx) => (&without_fragment[..idx], &without_fragment[idx..]),
        None => (without_fragment, ""),
    };
    let host: String = authority
        .split_once(':')
        .map_or(authority, |(h, _): (&str, &str)| h)
        .to_ascii_lowercase();

    let is_gdrive_host: bool = host == "drive.google.com"
        || host == "drive.usercontent.google.com"
        || host == "docs.google.com"
        || host.ends_with(".googleusercontent.com");
    if !is_gdrive_host {
        return Err(format!("Google Drive 以外の URL は指定できません: {host}"));
    }

    let (path, query): (&str, &str) = path_and_query
        .split_once('?')
        .unwrap_or((path_and_query, ""));

    // Pattern 1: `/file/d/<ID>/...` or `/d/<ID>/...`
    let mut segments: std::str::Split<'_, char> = path.split('/');
    while let Some(seg) = segments.next() {
        if seg.eq_ignore_ascii_case("d") {
            if let Some(id_candidate) = segments.next() {
                if is_valid_gdrive_id(id_candidate) {
                    return Ok(id_candidate.to_string());
                }
            }
        }
    }

    // Pattern 2: query `?id=<ID>` (`/open?id=`, `/uc?id=`, `/download?id=`)
    if let Some(id_candidate) = extract_query_param(query, "id") {
        if is_valid_gdrive_id(id_candidate) {
            return Ok(id_candidate.to_string());
        }
    }

    Err("Google Drive URL からファイル ID を抽出できませんでした。".to_string())
}

/// Converts any supported Google Drive URL or file ID into the canonical direct-download URL.
pub fn build_gdrive_download_url(input: &str) -> Result<String, String> {
    let file_id: String = extract_gdrive_file_id(input)?;
    Ok(format!(
        "{GDRIVE_DOWNLOAD_BASE_URL}?id={file_id}&export=download&confirm=t"
    ))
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

/// Decodes minimal HTML character references appearing inside Google Drive form attributes.
fn decode_html_attr(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Percent-encodes a query parameter key or value per RFC 3986 unreserved characters.
fn percent_encode_component(raw: &str) -> String {
    let mut out: String = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let unreserved: bool =
            byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(char::from(*byte));
        } else {
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

/// Extracts an HTML attribute value (case-insensitive name, single/double/unquoted) from a tag body.
fn extract_html_attr(tag: &str, attr_name: &str) -> Option<String> {
    let bytes: &[u8] = tag.as_bytes();
    let len: usize = bytes.len();
    let mut i: usize = 0;

    // Skip opening `<tagname`
    while i < len && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }

    while i < len {
        while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= len || bytes[i] == b'>' {
            break;
        }

        let name_start: usize = i;
        while i < len
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name: &str = tag.get(name_start..i)?;

        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }

        let value: &str = if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len {
                ""
            } else if bytes[i] == b'"' || bytes[i] == b'\'' {
                let quote: u8 = bytes[i];
                i += 1;
                let val_start: usize = i;
                while i < len && bytes[i] != quote {
                    i += 1;
                }
                let extracted: &str = tag.get(val_start..i).unwrap_or("");
                if i < len {
                    i += 1;
                }
                extracted
            } else {
                let val_start: usize = i;
                while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                tag.get(val_start..i).unwrap_or("")
            }
        } else {
            ""
        };

        if name.eq_ignore_ascii_case(attr_name) {
            return Some(decode_html_attr(value));
        }
    }

    None
}

/// Locates the Google Drive virus-scan confirmation `<form id="download-form" ...>` inside `html`
/// and builds the follow-up HTTPS download URL containing its hidden inputs (`id`, `export`,
/// `confirm`, `uuid`, `at`, etc.).
///
/// Rejects non-file HTML error pages (quota exceeded, login wall, 404) cleanly.
pub fn parse_gdrive_interstitial_form(html: &str) -> Result<String, String> {
    let lower: String = html.to_ascii_lowercase();
    let mut search_pos: usize = 0;
    let mut found_form: Option<(String, &str)> = None;

    while let Some(rel_start) = lower.get(search_pos..).and_then(|s: &str| s.find("<form")) {
        let form_start: usize = search_pos + rel_start;
        let Some(rel_tag_end) = lower.get(form_start..).and_then(|s: &str| s.find('>')) else {
            break;
        };
        let tag_end: usize = form_start + rel_tag_end + 1;
        let open_tag: &str = html.get(form_start..tag_end).unwrap_or("");

        let is_download_form: bool = extract_html_attr(open_tag, "id")
            .is_some_and(|id_val: String| id_val.eq_ignore_ascii_case("download-form"));

        if is_download_form {
            let action: String = extract_html_attr(open_tag, "action")
                .filter(|a: &String| !a.trim().is_empty())
                .unwrap_or_else(|| GDRIVE_DOWNLOAD_BASE_URL.to_string());
            let close_pos: usize = lower
                .get(tag_end..)
                .and_then(|s: &str| s.find("</form"))
                .map_or(html.len(), |rel: usize| tag_end + rel);
            let form_inner: &str = html.get(tag_end..close_pos).unwrap_or("");
            found_form = Some((action, form_inner));
            break;
        }
        search_pos = tag_end;
    }

    let Some((action_url, form_inner)) = found_form else {
        if lower.contains("quota") || lower.contains("too many users") {
            return Err(
                "Google Drive のダウンロード回数上限に達しています。しばらく時間を置いて再試行してください。"
                    .to_string(),
            );
        }
        if lower.contains("servicelogin") || lower.contains("accounts.google.com") {
            return Err(
                "Google Drive ファイルが一般公開されていません (アクセス権限が必要です)。"
                    .to_string(),
            );
        }
        return Err(
            "Google Drive からファイル本体を取得できませんでした (HTML エラーページを受信しました)。"
                .to_string(),
        );
    };

    let _validated_action: ParsedHttpsUrl = parse_https_url(&action_url)?;

    let inner_lower: String = form_inner.to_ascii_lowercase();
    let mut params: Vec<(String, String)> = Vec::new();
    let mut pos: usize = 0;

    while let Some(rel_in) = inner_lower.get(pos..).and_then(|s: &str| s.find("<input")) {
        let in_start: usize = pos + rel_in;
        let Some(rel_end) = inner_lower.get(in_start..).and_then(|s: &str| s.find('>')) else {
            break;
        };
        let in_end: usize = in_start + rel_end + 1;
        let input_tag: &str = form_inner.get(in_start..in_end).unwrap_or("");
        pos = in_end;

        let input_type: String = extract_html_attr(input_tag, "type").unwrap_or_default();
        if !input_type.eq_ignore_ascii_case("hidden") {
            continue;
        }
        if let Some(name) = extract_html_attr(input_tag, "name") {
            if !name.is_empty() {
                let value: String = extract_html_attr(input_tag, "value").unwrap_or_default();
                params.push((name, value));
            }
        }
    }

    if params.is_empty() {
        return Err(
            "Google Drive の確認フォームからダウンロードパラメータを抽出できませんでした。"
                .to_string(),
        );
    }

    let mut out_url: String = action_url;
    let mut sep: char = if out_url.contains('?') { '&' } else { '?' };
    for (k, v) in params {
        out_url.push(sep);
        out_url.push_str(&percent_encode_component(&k));
        out_url.push('=');
        out_url.push_str(&percent_encode_component(&v));
        sep = '&';
    }

    let _validated_final: ParsedHttpsUrl = parse_https_url(&out_url)?;
    Ok(out_url)
}

/// Extracts the `name=value` pair from a single `Set-Cookie` HTTP response header line.
#[must_use]
pub fn extract_cookie_pair(set_cookie_header: &str) -> Option<(String, String)> {
    let first_segment: &str = set_cookie_header.split(';').next()?.trim();
    let (name, value): (&str, &str) = first_segment.split_once('=')?;
    let name_trimmed: &str = name.trim();
    if name_trimmed.is_empty() {
        return None;
    }
    Some((name_trimmed.to_string(), value.trim().to_string()))
}
