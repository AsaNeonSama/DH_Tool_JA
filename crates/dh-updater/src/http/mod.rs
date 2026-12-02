use std::collections::HashSet;
use std::fmt::Write as _;
#[cfg(not(windows))]
use std::path::Path;
#[cfg(not(windows))]
use std::sync::atomic::AtomicBool;

#[cfg(not(windows))]
use crate::structs::{DownloadedUpdateAsset, UpdateProgressCallback};
use crate::structs::{
    GitHubReleasePayload, ParsedHttpsUrl, ReleaseCandidateTracker, ReleasePageFetchError,
    ReleasePageResponse, UpdateCheckResult,
};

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

/// Returns `true` when `host` belongs to official GitHub API or Release asset CDN domains.
#[must_use]
pub fn is_allowed_github_host(host: &str) -> bool {
    let lower: String = host.to_ascii_lowercase();
    lower == "api.github.com"
        || lower == "github.com"
        || lower == "githubusercontent.com"
        || (lower.len() > ".githubusercontent.com".len()
            && lower.ends_with(".githubusercontent.com")
            && !lower.starts_with('.'))
}

/// Returns `true` when `url` is a valid `https://` URL targeting an allowed GitHub domain.
#[must_use]
pub fn is_allowed_github_https_url(url: &str) -> bool {
    parse_https_url(url).is_ok_and(|parsed: ParsedHttpsUrl| is_allowed_github_host(&parsed.host))
}

/// Resolves an HTTP `Location` redirect header against `current`, enforcing HTTPS-only targets
/// restricted to official GitHub / GitHub CDN domains.
pub fn resolve_redirect_url(current: &ParsedHttpsUrl, location: &str) -> Result<String, String> {
    let trimmed: &str = location.trim();
    if trimmed.is_empty() {
        return Err("リダイレクト先の Location ヘッダが空です。".to_string());
    }

    let candidate: String = if trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("http://") {
        return Err("暗号化されていない HTTP へのリダイレクトは許可されていません。".to_string());
    } else if let Some(without_slashes) = trimmed.strip_prefix("//") {
        format!("https://{without_slashes}")
    } else {
        let authority: String = if current.port == 443 {
            current.host.clone()
        } else {
            format!("{}:{}", current.host, current.port)
        };
        if trimmed.starts_with('/') {
            format!("https://{authority}{trimmed}")
        } else {
            format!("https://{authority}/{trimmed}")
        }
    };

    let parsed: ParsedHttpsUrl = parse_https_url(&candidate)?;
    if !is_allowed_github_host(&parsed.host) {
        return Err(format!(
            "許可されていない外部ホストへのリダイレクトは拒否されました: {}",
            parsed.host
        ));
    }
    Ok(candidate)
}

/// Splits an HTTP `Link` header value on top-level commas outside `<...>` and `"..."`.
fn split_link_header_entries(header_value: &str) -> Vec<&str> {
    let mut entries: Vec<&str> = Vec::new();
    let mut start: usize = 0;
    let mut in_angles: bool = false;
    let mut in_quotes: bool = false;
    let mut escaped: bool = false;

    for (idx, byte) in header_value.bytes().enumerate() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_quotes = false;
            }
            continue;
        }
        match byte {
            b'<' => in_angles = true,
            b'>' => in_angles = false,
            b'"' if !in_angles => in_quotes = true,
            b',' if !in_angles => {
                if let Some(slice) = header_value.get(start..idx) {
                    entries.push(slice);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }

    if let Some(tail) = header_value.get(start..) {
        entries.push(tail);
    }
    entries
}

/// Extracts and validates the GitHub HTTPS `rel="next"` pagination URL from an HTTP `Link` header.
/// Returns `Ok(None)` when no `rel="next"` entry is present, or `Err` if a `rel="next"` entry
/// points to an invalid, non-HTTPS, or disallowed host.
pub fn parse_next_link_header(
    header_value: &str,
    current: &ParsedHttpsUrl,
) -> Result<Option<String>, String> {
    for raw_entry in split_link_header_entries(header_value) {
        let entry: &str = raw_entry.trim();
        let Some(after_open): Option<&str> = entry.strip_prefix('<') else {
            continue;
        };
        let Some((raw_url, params)): Option<(&str, &str)> = after_open.split_once('>') else {
            continue;
        };

        let is_next: bool = params.split(';').skip(1).any(|raw_param: &str| {
            let Some((name, raw_val)): Option<(&str, &str)> = raw_param.split_once('=') else {
                return false;
            };
            if !name.trim().eq_ignore_ascii_case("rel") {
                return false;
            }
            let val: &str = raw_val.trim();
            let unquoted: &str = val
                .strip_prefix('"')
                .and_then(|s: &str| s.strip_suffix('"'))
                .unwrap_or(val);
            unquoted
                .split_ascii_whitespace()
                .any(|token: &str| token.eq_ignore_ascii_case("next"))
        });

        if is_next {
            let validated_url: String = resolve_redirect_url(current, raw_url)?;
            return Ok(Some(validated_url));
        }
    }

    Ok(None)
}

/// Walks paginated GitHub Releases responses starting at `initial_url`, stopping early once both
/// an official Release and a Pre-Release candidate are found, when no `rel="next"` page remains,
/// or after `max_page_turns` page advances.
///
/// Transient per-page [`ReleasePageFetchError::Retryable`] failures are retried up to
/// `max_network_retries_per_page` times without consuming the page-turn budget.
pub fn collect_paginated_github_releases<F, S>(
    initial_url: &str,
    current_version: &str,
    expected_asset_name: &str,
    max_page_turns: usize,
    max_network_retries_per_page: usize,
    mut fetch_page: F,
    mut on_retry_backoff: S,
) -> Result<UpdateCheckResult, String>
where
    F: FnMut(&str, usize) -> Result<ReleasePageResponse, ReleasePageFetchError>,
    S: FnMut(usize),
{
    let mut tracker: ReleaseCandidateTracker = ReleaseCandidateTracker::new(current_version);
    let mut seen_urls: HashSet<String> = HashSet::with_capacity(max_page_turns.saturating_add(1));
    let mut current_url: String = initial_url.to_string();
    let mut page_turns: usize = 0;

    loop {
        if !seen_urls.insert(current_url.clone()) {
            break;
        }

        let mut network_retries: usize = 0;
        let page: ReleasePageResponse = loop {
            match fetch_page(&current_url, page_turns) {
                Ok(resp) => break resp,
                Err(ReleasePageFetchError::Fatal(msg)) => return Err(msg),
                Err(ReleasePageFetchError::Retryable(msg)) => {
                    if network_retries >= max_network_retries_per_page {
                        return Err(msg);
                    }
                    network_retries += 1;
                    on_retry_backoff(network_retries);
                }
            }
        };

        let releases: Vec<GitHubReleasePayload> =
            serde_json::from_str(&page.json_body).map_err(|err: serde_json::Error| {
                format!("GitHub Releases JSON の解析に失敗しました: {err}")
            })?;
        let page_is_empty: bool = releases.is_empty();
        tracker.ingest_releases(&releases, expected_asset_name)?;

        if tracker.has_both_channels() || page_is_empty || page_turns >= max_page_turns {
            break;
        }

        let Some(next_url): Option<String> = page.next_page_url else {
            break;
        };
        page_turns += 1;
        current_url = next_url;
    }

    Ok(tracker.finish())
}

/// Returns `true` when an HTTP `Content-Type` header indicates an HTML page instead of binary data.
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

/// Encodes raw bytes as a lowercase hexadecimal string.
#[must_use]
pub fn bytes_to_hex_lower(bytes: &[u8]) -> String {
    let mut out: String = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Converts a UTF-8 string into a NUL-terminated UTF-16 buffer for `WinHTTP` wide APIs.
#[cfg(windows)]
fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0u16)).collect()
}

/// Computes an integer percentage (`0..=100`) when total byte length is known.
#[cfg(windows)]
fn compute_percent(downloaded: u64, total: Option<u64>) -> Option<u8> {
    let total_bytes: u64 = total?;
    if total_bytes == 0 {
        return None;
    }
    let scaled: u128 = u128::from(downloaded)
        .saturating_mul(100)
        .checked_div(u128::from(total_bytes))
        .unwrap_or(0)
        .min(100);
    u8::try_from(scaled).ok()
}

#[cfg(windows)]
mod win_impl {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use sha2::{Digest, Sha256};
    use windows::Win32::Networking::WinHttp::{
        WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
        WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE,
        WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
        WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_OPTION_SECURE_PROTOCOLS,
        WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_CONTENT_TYPE, WINHTTP_QUERY_CUSTOM,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
    };
    use windows_core::PCWSTR;

    use crate::consts::{
        CHECK_CONNECT_TIMEOUT_MS, CHECK_RECEIVE_TIMEOUT_MS, CHECK_RESOLVE_TIMEOUT_MS,
        CHECK_SEND_TIMEOUT_MS, DOWNLOAD_CONNECT_TIMEOUT_MS, DOWNLOAD_RECEIVE_TIMEOUT_MS,
        DOWNLOAD_RESOLVE_TIMEOUT_MS, DOWNLOAD_SEND_TIMEOUT_MS, GITHUB_API_EXTRA_HEADERS,
        GITHUB_RELEASES_LIST_URL, MAX_LINK_HEADERS_PER_RESPONSE, MAX_RELEASE_JSON_BYTES,
        MAX_RELEASE_PAGE_NETWORK_RETRIES, MAX_RELEASE_PAGE_TURNS, MAX_UPDATER_ASSET_BYTES,
        MAX_UPDATE_REDIRECTS, PROGRESS_EMIT_INTERVAL_MS, PROGRESS_EMIT_MIN_BYTES,
        RELEASE_PAGE_RETRY_BASE_DELAY_MS, UPDATER_STREAM_BUFFER_SIZE, UPDATER_USER_AGENT,
    };
    use crate::http::{
        bytes_to_hex_lower, collect_paginated_github_releases, compute_percent,
        is_allowed_github_host, is_allowed_github_https_url, is_html_content_type, parse_https_url,
        parse_next_link_header, resolve_redirect_url, to_wide_nul,
    };
    use crate::structs::{
        DownloadedUpdateAsset, OwnedWinHttpHandle, ParsedHttpsUrl, ReleasePageFetchError,
        ReleasePageResponse, UpdateCheckResult, UpdateProgressCallback, UpdateProgressEvent,
        UpdateProgressStage, WinHttpTimeouts,
    };

    impl OwnedWinHttpHandle {
        /// Wraps a newly created non-null `WinHTTP` `HINTERNET` handle.
        pub(crate) fn from_raw(raw: *mut c_void) -> Option<Self> {
            if raw.is_null() {
                None
            } else {
                Some(Self { raw })
            }
        }

        /// Returns the raw `HINTERNET` pointer for `WinHTTP` FFI calls.
        pub(crate) const fn as_raw(&self) -> *mut c_void {
            self.raw
        }
    }

    impl Drop for OwnedWinHttpHandle {
        /// Closes the owned `WinHTTP` handle cleanly on drop.
        fn drop(&mut self) {
            if !self.raw.is_null() {
                // SAFETY: `self.raw` is a valid owned `HINTERNET` obtained from `WinHttpOpen`,
                // `WinHttpConnect`, or `WinHttpOpenRequest` and closed exactly once.
                unsafe {
                    let _ = WinHttpCloseHandle(self.raw);
                }
                self.raw = std::ptr::null_mut();
            }
        }
    }

    /// Opens a `WinHTTP` session preferring automatic system proxy settings with TLS 1.2/1.3.
    fn open_winhttp_session(timeouts: WinHttpTimeouts) -> Result<OwnedWinHttpHandle, String> {
        let user_agent: Vec<u16> = to_wide_nul(UPDATER_USER_AGENT);
        let access_modes: [WINHTTP_ACCESS_TYPE; 3] = [
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            WINHTTP_ACCESS_TYPE_NO_PROXY,
        ];

        let mut session: Option<OwnedWinHttpHandle> = None;
        for mode in access_modes {
            // SAFETY: `user_agent` is NUL-terminated UTF-16; null proxy strings request default mode.
            let raw: *mut c_void = unsafe {
                WinHttpOpen(
                    PCWSTR(user_agent.as_ptr()),
                    mode,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    0,
                )
            };
            if let Some(handle) = OwnedWinHttpHandle::from_raw(raw) {
                session = Some(handle);
                break;
            }
        }

        let Some(handle): Option<OwnedWinHttpHandle> = session else {
            return Err("WinHTTP セッションの初期化に失敗しました。".to_string());
        };

        // SAFETY: `handle` is an active WinHTTP session handle.
        unsafe {
            let _ = WinHttpSetTimeouts(
                handle.as_raw(),
                timeouts.resolve_ms,
                timeouts.connect_ms,
                timeouts.send_ms,
                timeouts.receive_ms,
            );
            let tls_protocols: u32 =
                WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
            let _ = WinHttpSetOption(
                Some(handle.as_raw().cast_const()),
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                Some(&tls_protocols.to_ne_bytes()),
            );
        }

        Ok(handle)
    }

    /// Queries the numeric HTTP status code from a received `WinHTTP` response.
    fn query_status_code(request: &OwnedWinHttpHandle) -> Result<u32, String> {
        let mut status: u32 = 0;
        let mut size: u32 = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
        let mut index: u32 = 0;
        // SAFETY: `status` is a writable 4-byte output buffer matching `size`.
        unsafe {
            WinHttpQueryHeaders(
                request.as_raw(),
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(std::ptr::addr_of_mut!(status).cast::<c_void>()),
                &raw mut size,
                &raw mut index,
            )
        }
        .map_err(|err: windows_core::Error| format!("HTTP ステータス取得失敗: {err}"))?;
        Ok(status)
    }

    /// Queries a UTF-16 HTTP response header (built-in or custom) into a UTF-8 `String`,
    /// advancing `header_index` on success for multi-valued headers.
    fn query_header_string_named(
        request: &OwnedWinHttpHandle,
        info_level: u32,
        header_name: PCWSTR,
        header_index: &mut u32,
    ) -> Option<String> {
        let mut byte_len: u32 = 0;
        let mut probe_index: u32 = *header_index;
        // SAFETY: Probe call with `None` buffer retrieves required header size in bytes without advancing `*header_index`.
        let _probe: windows_core::Result<()> = unsafe {
            WinHttpQueryHeaders(
                request.as_raw(),
                info_level,
                header_name,
                None,
                &raw mut byte_len,
                &raw mut probe_index,
            )
        };
        if byte_len == 0 || byte_len > 65_536 {
            return None;
        }
        let u16_len: usize = usize::try_from(byte_len).ok()?.div_ceil(2);
        let mut buf: Vec<u16> = vec![0u16; u16_len];
        let mut actual_bytes: u32 = byte_len;
        // SAFETY: `buf` provides at least `actual_bytes` bytes for the UTF-16 header value.
        let ok: windows_core::Result<()> = unsafe {
            WinHttpQueryHeaders(
                request.as_raw(),
                info_level,
                header_name,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                &raw mut actual_bytes,
                header_index,
            )
        };
        if ok.is_err() {
            return None;
        }
        let written_u16: usize = usize::try_from(actual_bytes).ok()? / 2;
        let slice: &[u16] = buf.get(..written_u16).unwrap_or(&buf);
        let trimmed_len: usize = slice
            .iter()
            .position(|ch: &u16| *ch == 0)
            .unwrap_or(slice.len());
        Some(String::from_utf16_lossy(
            slice.get(..trimmed_len).unwrap_or(slice),
        ))
    }

    /// Queries a built-in UTF-16 HTTP response header into a UTF-8 `String`.
    fn query_header_string(
        request: &OwnedWinHttpHandle,
        info_level: u32,
        header_index: &mut u32,
    ) -> Option<String> {
        query_header_string_named(request, info_level, PCWSTR::null(), header_index)
    }

    /// Inspects all HTTP `Link` headers on `request` for a validated GitHub HTTPS `rel="next"` URL.
    fn query_next_link_from_response(
        request: &OwnedWinHttpHandle,
        current: &ParsedHttpsUrl,
    ) -> Result<Option<String>, String> {
        let link_name_w: Vec<u16> = to_wide_nul("Link");
        let mut header_index: u32 = 0;
        for _ in 0..MAX_LINK_HEADERS_PER_RESPONSE {
            let Some(header_value): Option<String> = query_header_string_named(
                request,
                WINHTTP_QUERY_CUSTOM,
                PCWSTR(link_name_w.as_ptr()),
                &mut header_index,
            ) else {
                break;
            };
            if let Some(next_url) = parse_next_link_header(&header_value, current)? {
                return Ok(Some(next_url));
            }
        }
        Ok(None)
    }

    /// Opens an HTTPS GET request with manual redirect policy and optional extra headers.
    fn send_https_get(
        session: &OwnedWinHttpHandle,
        parsed: &ParsedHttpsUrl,
        extra_headers: Option<&str>,
    ) -> Result<(OwnedWinHttpHandle, OwnedWinHttpHandle, u32), String> {
        let get_verb: Vec<u16> = to_wide_nul("GET");
        let host_w: Vec<u16> = to_wide_nul(&parsed.host);
        let path_w: Vec<u16> = to_wide_nul(&parsed.path_and_query);

        // SAFETY: `session` is valid and `host_w` is NUL-terminated UTF-16.
        let conn_raw: *mut c_void =
            unsafe { WinHttpConnect(session.as_raw(), PCWSTR(host_w.as_ptr()), parsed.port, 0) };
        let Some(conn): Option<OwnedWinHttpHandle> = OwnedWinHttpHandle::from_raw(conn_raw) else {
            return Err(format!("接続先の初期化に失敗しました ({})", parsed.host));
        };

        // SAFETY: `conn` is valid and `get_verb`/`path_w` are NUL-terminated UTF-16.
        let req_raw: *mut c_void = unsafe {
            WinHttpOpenRequest(
                conn.as_raw(),
                PCWSTR(get_verb.as_ptr()),
                PCWSTR(path_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        };
        let Some(req): Option<OwnedWinHttpHandle> = OwnedWinHttpHandle::from_raw(req_raw) else {
            return Err("HTTPS リクエストの作成に失敗しました。".to_string());
        };

        let no_redirect: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        // SAFETY: `req` is open and `no_redirect` is a valid 4-byte option value.
        unsafe {
            let _ = WinHttpSetOption(
                Some(req.as_raw().cast_const()),
                WINHTTP_OPTION_REDIRECT_POLICY,
                Some(&no_redirect.to_ne_bytes()),
            );
        }

        if let Some(headers) = extra_headers {
            let headers_w: Vec<u16> = headers.encode_utf16().collect();
            // SAFETY: `req` is open and `headers_w` is a valid UTF-16 header block.
            let _ = unsafe {
                WinHttpAddRequestHeaders(
                    req.as_raw(),
                    &headers_w,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                )
            };
        }

        // SAFETY: `req` is an initialized WinHTTP request handle.
        unsafe { WinHttpSendRequest(req.as_raw(), None, None, 0, 0, 0) }
            .map_err(|err: windows_core::Error| format!("GitHub への接続に失敗しました: {err}"))?;

        // SAFETY: `req` was successfully sent via `WinHttpSendRequest`.
        unsafe { WinHttpReceiveResponse(req.as_raw(), std::ptr::null_mut()) }.map_err(
            |err: windows_core::Error| format!("GitHub からの応答待機に失敗しました: {err}"),
        )?;

        let status: u32 = query_status_code(&req)?;
        Ok((conn, req, status))
    }

    /// Fetches a single GitHub Releases API page (following GitHub HTTPS redirects) and classifies
    /// transport/5xx errors as retryable vs client/security/protocol errors as fatal.
    fn fetch_single_releases_page(
        session: &OwnedWinHttpHandle,
        page_url: &str,
        is_initial_page: bool,
    ) -> Result<ReleasePageResponse, ReleasePageFetchError> {
        let mut current_url: String = page_url.to_string();
        let mut redirects: usize = 0;

        let (_conn, request, final_parsed): (
            OwnedWinHttpHandle,
            OwnedWinHttpHandle,
            ParsedHttpsUrl,
        ) = loop {
            let parsed: ParsedHttpsUrl =
                parse_https_url(&current_url).map_err(ReleasePageFetchError::Fatal)?;
            if !is_allowed_github_host(&parsed.host) {
                return Err(ReleasePageFetchError::Fatal(format!(
                    "許可されていない外部ホストへのリクエストは拒否されました: {}",
                    parsed.host
                )));
            }
            let (conn, req, status): (OwnedWinHttpHandle, OwnedWinHttpHandle, u32) =
                send_https_get(session, &parsed, Some(GITHUB_API_EXTRA_HEADERS))
                    .map_err(ReleasePageFetchError::Retryable)?;

            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if redirects >= MAX_UPDATE_REDIRECTS {
                    return Err(ReleasePageFetchError::Fatal(
                        "リダイレクト回数が上限を超えました。".to_string(),
                    ));
                }
                let mut loc_idx: u32 = 0;
                let Some(location): Option<String> =
                    query_header_string(&req, WINHTTP_QUERY_LOCATION, &mut loc_idx)
                else {
                    return Err(ReleasePageFetchError::Fatal(format!(
                        "HTTP {status} 応答に Location ヘッダがありません。"
                    )));
                };
                current_url = resolve_redirect_url(&parsed, &location)
                    .map_err(ReleasePageFetchError::Fatal)?;
                redirects += 1;
                drop(req);
                drop(conn);
                continue;
            }

            // HTTP 404 on the initial page means no GitHub Releases have been published yet.
            if status == 404 && is_initial_page {
                return Ok(ReleasePageResponse {
                    json_body: "[]".to_string(),
                    next_page_url: None,
                });
            }

            if matches!(status, 500 | 502 | 503 | 504) {
                return Err(ReleasePageFetchError::Retryable(format!(
                    "GitHub Release API から一時的なサーバーエラーを受信しました (HTTP {status})。"
                )));
            }

            if status != 200 {
                return Err(ReleasePageFetchError::Fatal(format!(
                    "GitHub Release API からエラー応答を受信しました (HTTP {status})。"
                )));
            }

            break (conn, req, parsed);
        };

        let next_page_url: Option<String> = query_next_link_from_response(&request, &final_parsed)
            .map_err(ReleasePageFetchError::Fatal)?;

        let mut body: Vec<u8> = Vec::with_capacity(16_384);
        let mut buf: [u8; 8_192] = [0u8; 8_192];
        loop {
            let mut bytes_read: u32 = 0;
            let chunk_cap: u32 = u32::try_from(buf.len()).unwrap_or(8_192);
            // SAFETY: `request` is open and received; `buf` holds `chunk_cap` writable bytes.
            unsafe {
                WinHttpReadData(
                    request.as_raw(),
                    buf.as_mut_ptr().cast::<c_void>(),
                    chunk_cap,
                    &raw mut bytes_read,
                )
            }
            .map_err(|err: windows_core::Error| {
                ReleasePageFetchError::Retryable(format!(
                    "GitHub Release API 応答の読み込みに失敗しました: {err}"
                ))
            })?;

            if bytes_read == 0 {
                break;
            }
            let read_len: usize = usize::try_from(bytes_read).unwrap_or(0);
            if body.len().saturating_add(read_len) > MAX_RELEASE_JSON_BYTES {
                return Err(ReleasePageFetchError::Fatal(
                    "GitHub Release API の応答サイズが上限を超えました。".to_string(),
                ));
            }
            if let Some(chunk) = buf.get(..read_len) {
                body.extend_from_slice(chunk);
            }
        }

        let json_body: String =
            String::from_utf8(body).map_err(|_: std::string::FromUtf8Error| {
                ReleasePageFetchError::Fatal(
                    "GitHub Release API の応答が有効な UTF-8 ではありません。".to_string(),
                )
            })?;
        Ok(ReleasePageResponse {
            json_body,
            next_page_url,
        })
    }

    /// Queries GitHub's `/releases?per_page=15` endpoint (following up to 3 `rel="next"` page turns
    /// when either official Release or Pre-Release is still missing, with transient per-page network
    /// retries excluded from the page-turn cap).
    pub fn check_available_releases(
        current_version: &str,
        expected_asset_name: &str,
    ) -> Result<UpdateCheckResult, String> {
        let session: OwnedWinHttpHandle = open_winhttp_session(WinHttpTimeouts {
            resolve_ms: CHECK_RESOLVE_TIMEOUT_MS,
            connect_ms: CHECK_CONNECT_TIMEOUT_MS,
            send_ms: CHECK_SEND_TIMEOUT_MS,
            receive_ms: CHECK_RECEIVE_TIMEOUT_MS,
        })?;

        collect_paginated_github_releases(
            GITHUB_RELEASES_LIST_URL,
            current_version,
            expected_asset_name,
            MAX_RELEASE_PAGE_TURNS,
            MAX_RELEASE_PAGE_NETWORK_RETRIES,
            |url: &str, page_turns: usize| {
                fetch_single_releases_page(&session, url, page_turns == 0)
            },
            |retry_attempt: usize| {
                let multiplier: u64 = u64::try_from(retry_attempt).unwrap_or(1);
                let delay_ms: u64 = RELEASE_PAGE_RETRY_BASE_DELAY_MS.saturating_mul(multiplier);
                std::thread::sleep(Duration::from_millis(delay_ms));
            },
        )
    }

    /// Streams an HTTPS GitHub Release executable asset into `temp_path`, enforcing GitHub-only
    /// HTTPS redirects, computing SHA-256 incrementally, and emitting live progress callbacks.
    pub fn download_asset_to_temp(
        initial_url: &str,
        temp_path: &Path,
        cancel: &AtomicBool,
        on_progress: &UpdateProgressCallback,
    ) -> Result<DownloadedUpdateAsset, String> {
        if !is_allowed_github_https_url(initial_url) {
            return Err(format!(
                "許可されていない更新ダウンロード URL です: {initial_url}"
            ));
        }

        let session: OwnedWinHttpHandle = open_winhttp_session(WinHttpTimeouts {
            resolve_ms: DOWNLOAD_RESOLVE_TIMEOUT_MS,
            connect_ms: DOWNLOAD_CONNECT_TIMEOUT_MS,
            send_ms: DOWNLOAD_SEND_TIMEOUT_MS,
            receive_ms: DOWNLOAD_RECEIVE_TIMEOUT_MS,
        })?;

        let mut current_url: String = initial_url.to_string();
        let mut redirects: usize = 0;

        let (_conn, request, total_bytes): (OwnedWinHttpHandle, OwnedWinHttpHandle, Option<u64>) = loop {
            if cancel.load(Ordering::Acquire) {
                return Err("更新のダウンロードがキャンセルされました。".to_string());
            }

            on_progress(UpdateProgressEvent {
                stage: UpdateProgressStage::Connecting,
                downloaded_bytes: 0,
                total_bytes: None,
                percent: None,
                speed_bps: 0,
                message: "GitHub 配布サーバーへ接続中...".to_string(),
            });

            let parsed: ParsedHttpsUrl = parse_https_url(&current_url)?;
            let (conn, req, status): (OwnedWinHttpHandle, OwnedWinHttpHandle, u32) =
                send_https_get(&session, &parsed, None)?;

            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if redirects >= MAX_UPDATE_REDIRECTS {
                    return Err("リダイレクト回数が上限を超えました。".to_string());
                }
                let mut loc_idx: u32 = 0;
                let Some(location): Option<String> =
                    query_header_string(&req, WINHTTP_QUERY_LOCATION, &mut loc_idx)
                else {
                    return Err(format!(
                        "HTTP {status} 応答に Location ヘッダがありません。"
                    ));
                };
                current_url = resolve_redirect_url(&parsed, &location)?;
                redirects += 1;
                drop(req);
                drop(conn);
                continue;
            }

            if status != 200 {
                return Err(format!(
                    "更新ファイルのダウンロードに失敗しました (HTTP {status})。"
                ));
            }

            let mut content_type_index: u32 = 0;
            let content_type: String =
                query_header_string(&req, WINHTTP_QUERY_CONTENT_TYPE, &mut content_type_index)
                    .unwrap_or_default();
            if is_html_content_type(&content_type) {
                return Err(
                    "想定外の HTML 応答を受信しました (実行ファイルではありません)。".to_string(),
                );
            }

            let mut content_length_index: u32 = 0;
            let total: Option<u64> = query_header_string(
                &req,
                WINHTTP_QUERY_CONTENT_LENGTH,
                &mut content_length_index,
            )
            .and_then(|raw: String| raw.trim().parse::<u64>().ok())
            .filter(|len: &u64| *len > 0);
            if let Some(len) = total {
                if len > MAX_UPDATER_ASSET_BYTES {
                    return Err(format!(
                            "更新ファイルサイズが上限 ({MAX_UPDATER_ASSET_BYTES} B) を超えています ({len} B)。"
                        ));
                }
            }

            break (conn, req, total);
        };

        let mut out_file: File = File::create(temp_path).map_err(|err: std::io::Error| {
            format!("一時更新ファイルの作成に失敗しました: {err}")
        })?;
        let mut hasher: Sha256 = Sha256::new();
        let mut buf: Vec<u8> = vec![0u8; UPDATER_STREAM_BUFFER_SIZE];
        let mut downloaded: u64 = 0;
        let started_at: Instant = Instant::now();
        let mut last_emit: Instant = Instant::now();
        let mut last_emit_bytes: u64 = 0;

        on_progress(UpdateProgressEvent {
            stage: UpdateProgressStage::Downloading,
            downloaded_bytes: 0,
            total_bytes,
            percent: compute_percent(0, total_bytes),
            speed_bps: 0,
            message: "最新ランチャーをダウンロード中...".to_string(),
        });

        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("更新のダウンロードがキャンセルされました。".to_string());
            }

            let mut bytes_read: u32 = 0;
            let chunk_cap: u32 = u32::try_from(buf.len()).unwrap_or(65_536);
            // SAFETY: `request` is open and received; `buf` holds `chunk_cap` writable bytes.
            unsafe {
                WinHttpReadData(
                    request.as_raw(),
                    buf.as_mut_ptr().cast::<c_void>(),
                    chunk_cap,
                    &raw mut bytes_read,
                )
            }
            .map_err(|err: windows_core::Error| {
                format!("更新データの受信中に通信が切断されました: {err}")
            })?;

            if bytes_read == 0 {
                break;
            }

            let read_len: usize = usize::try_from(bytes_read).unwrap_or(0);
            downloaded = downloaded.saturating_add(u64::from(bytes_read));
            if downloaded > MAX_UPDATER_ASSET_BYTES {
                return Err(format!(
                    "ダウンロードサイズが上限 ({MAX_UPDATER_ASSET_BYTES} B) を超えました。"
                ));
            }

            let chunk: &[u8] = buf.get(..read_len).unwrap_or(&[]);
            out_file
                .write_all(chunk)
                .map_err(|err: std::io::Error| format!("一時更新ファイル書き込みエラー: {err}"))?;
            hasher.update(chunk);

            let now: Instant = Instant::now();
            let since_last: Duration = now.saturating_duration_since(last_emit);
            let delta_bytes: u64 = downloaded.saturating_sub(last_emit_bytes);
            if since_last >= Duration::from_millis(PROGRESS_EMIT_INTERVAL_MS)
                || delta_bytes >= PROGRESS_EMIT_MIN_BYTES
            {
                let elapsed_ms: u128 = started_at.elapsed().as_millis().max(1);
                let speed_bps: u64 =
                    u64::try_from(u128::from(downloaded).saturating_mul(1_000) / elapsed_ms)
                        .unwrap_or(u64::MAX);
                on_progress(UpdateProgressEvent {
                    stage: UpdateProgressStage::Downloading,
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent: compute_percent(downloaded, total_bytes),
                    speed_bps,
                    message: "最新ランチャーをダウンロード中...".to_string(),
                });
                last_emit = now;
                last_emit_bytes = downloaded;
            }
        }

        out_file.sync_all().map_err(|err: std::io::Error| {
            format!("一時更新ファイルの同期に失敗しました: {err}")
        })?;

        if downloaded == 0 {
            return Err("ダウンロードされた更新ファイルが空です。".to_string());
        }

        let sha256_hex: String = bytes_to_hex_lower(&hasher.finalize());
        Ok(DownloadedUpdateAsset {
            temp_path: temp_path.to_path_buf(),
            bytes_written: downloaded,
            sha256_hex,
        })
    }
}

#[cfg(windows)]
pub use win_impl::{check_available_releases, download_asset_to_temp};

/// Non-Windows stub returning an unsupported error.
#[cfg(not(windows))]
pub fn check_available_releases(
    _current_version: &str,
    _expected_asset_name: &str,
) -> Result<UpdateCheckResult, String> {
    Err("自動更新機能は Windows 環境でのみ利用可能です。".to_string())
}

/// Non-Windows stub returning an unsupported error.
#[cfg(not(windows))]
pub fn download_asset_to_temp(
    _initial_url: &str,
    _temp_path: &Path,
    _cancel: &AtomicBool,
    _on_progress: &UpdateProgressCallback,
) -> Result<DownloadedUpdateAsset, String> {
    Err("自動更新機能は Windows 環境でのみ利用可能です。".to_string())
}
