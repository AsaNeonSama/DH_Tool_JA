#[cfg(windows)]
use std::collections::BTreeMap;

#[cfg(not(windows))]
use std::path::Path;
#[cfg(not(windows))]
use std::sync::atomic::AtomicBool;

#[cfg(not(windows))]
use crate::structs::pak_mods::{DownloadedPartOutcome, PakProgressCallback};

/// Converts a Rust UTF-8 string into a NUL-terminated UTF-16 vector for `WinHTTP` wide APIs.
#[cfg(windows)]
fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0u16)).collect()
}

/// Computes an integer download percentage (`0..=100`) when total byte length is known.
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

/// Formats `Cookie: k1=v1; k2=v2` request header lines as UTF-16 (without trailing NUL).
#[cfg(windows)]
fn format_cookie_header_utf16(cookies: &BTreeMap<String, String>) -> Option<Vec<u16>> {
    if cookies.is_empty() {
        return None;
    }
    let mut header: String = String::from("Cookie: ");
    for (idx, (k, v)) in cookies.iter().enumerate() {
        if idx > 0 {
            header.push_str("; ");
        }
        header.push_str(k);
        header.push('=');
        header.push_str(v);
    }
    header.push_str("\r\n");
    Some(header.encode_utf16().collect())
}

#[cfg(windows)]
mod win_impl {
    use std::collections::BTreeMap;
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use sha2::{Digest, Sha512};
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
        WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
        WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
        WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_CONTENT_TYPE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_SET_COOKIE,
        WINHTTP_QUERY_STATUS_CODE,
    };
    use windows_core::PCWSTR;

    use crate::consts::pak_mods::{
        MAX_HTML_INTERSTITIAL_BYTES, MAX_HTTP_REDIRECTS, MAX_INTERSTITIAL_HOPS,
        MAX_PAK_DOWNLOAD_BYTES, PAK_STREAM_BUFFER_SIZE, PROGRESS_EMIT_INTERVAL_MS,
        PROGRESS_EMIT_MIN_BYTES, WINHTTP_CONNECT_TIMEOUT_MS, WINHTTP_RECEIVE_TIMEOUT_MS,
        WINHTTP_RESOLVE_TIMEOUT_MS, WINHTTP_SEND_TIMEOUT_MS, WINHTTP_USER_AGENT,
    };
    use crate::pak_mods::gdrive::{
        extract_cookie_pair, is_html_content_type, parse_gdrive_interstitial_form, parse_https_url,
        resolve_redirect_url,
    };
    use crate::pak_mods::verify::digest_to_hex;
    use crate::pak_mods::winhttp::{compute_percent, format_cookie_header_utf16, to_wide_nul};
    use crate::structs::pak_mods::{
        DownloadedPartOutcome, OwnedWinHttpHandle, PakDownloadProgressEvent, PakDownloadStage,
        PakProgressCallback, ParsedHttpsUrl,
    };

    impl OwnedWinHttpHandle {
        /// Wraps a newly returned non-null `WinHTTP` `HINTERNET` handle.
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
        /// Releases the `WinHTTP` handle cleanly on drop.
        fn drop(&mut self) {
            if !self.raw.is_null() {
                // SAFETY: `self.raw` is an owned non-null `HINTERNET` handle obtained from
                // `WinHttpOpen`, `WinHttpConnect`, or `WinHttpOpenRequest` and closed exactly once.
                unsafe {
                    let _ = WinHttpCloseHandle(self.raw);
                }
                self.raw = std::ptr::null_mut();
            }
        }
    }

    /// Opens a `WinHTTP` session preferring system automatic proxy with clean fallbacks.
    fn open_winhttp_session() -> Result<OwnedWinHttpHandle, String> {
        let user_agent: Vec<u16> = to_wide_nul(WINHTTP_USER_AGENT);
        let access_modes: [WINHTTP_ACCESS_TYPE; 3] = [
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            WINHTTP_ACCESS_TYPE_NO_PROXY,
        ];

        let mut session: Option<OwnedWinHttpHandle> = None;
        for mode in access_modes {
            // SAFETY: `user_agent` is NUL-terminated UTF-16; null pointers indicate default proxy settings.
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

        let Some(handle) = session else {
            return Err("WinHTTP セッションの初期化に失敗しました。".to_string());
        };

        // SAFETY: `handle` is a valid WinHTTP session handle.
        unsafe {
            let _ = WinHttpSetTimeouts(
                handle.as_raw(),
                WINHTTP_RESOLVE_TIMEOUT_MS,
                WINHTTP_CONNECT_TIMEOUT_MS,
                WINHTTP_SEND_TIMEOUT_MS,
                WINHTTP_RECEIVE_TIMEOUT_MS,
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

    /// Queries the numeric HTTP status code from a completed `WinHTTP` response.
    fn query_status_code(request: &OwnedWinHttpHandle) -> Result<u32, String> {
        let mut status: u32 = 0;
        let mut size: u32 = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
        let mut index: u32 = 0;
        // SAFETY: `status` is a valid 4-byte output buffer matching `size`, and `request` is open.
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
        .map_err(|err: windows_core::Error| format!("HTTP ステータスコード取得失敗: {err}"))?;
        Ok(status)
    }

    /// Queries a single UTF-16 HTTP response header (at `header_index`) as a UTF-8 `String`.
    fn query_header_string(
        request: &OwnedWinHttpHandle,
        info_level: u32,
        header_index: &mut u32,
    ) -> Option<String> {
        let mut byte_len: u32 = 0;
        // SAFETY: Probe call with `None` buffer queries required byte length into `byte_len`.
        let _probe = unsafe {
            WinHttpQueryHeaders(
                request.as_raw(),
                info_level,
                PCWSTR::null(),
                None,
                &raw mut byte_len,
                header_index,
            )
        };
        if byte_len == 0 || byte_len > 65_536 {
            return None;
        }
        let u16_len: usize = usize::try_from(byte_len).ok()?.div_ceil(2);
        let mut buf: Vec<u16> = vec![0u16; u16_len];
        let mut actual_bytes: u32 = byte_len;
        // SAFETY: `buf` has at least `actual_bytes` bytes allocated for UTF-16 header text.
        let ok: windows_core::Result<()> = unsafe {
            WinHttpQueryHeaders(
                request.as_raw(),
                info_level,
                PCWSTR::null(),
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

    /// Collects all `Set-Cookie` response headers into `cookies` for redirect/interstitial hops.
    fn collect_response_cookies(
        request: &OwnedWinHttpHandle,
        cookies: &mut BTreeMap<String, String>,
    ) {
        let mut index: u32 = 0;
        for _ in 0..32 {
            let Some(raw_header) =
                query_header_string(request, WINHTTP_QUERY_SET_COOKIE, &mut index)
            else {
                break;
            };
            if let Some((name, value)) = extract_cookie_pair(&raw_header) {
                let _ = cookies.insert(name, value);
            }
        }
    }

    /// Reads an HTML response body up to [`MAX_HTML_INTERSTITIAL_BYTES`] for interstitial parsing.
    fn read_html_body(request: &OwnedWinHttpHandle, cancel: &AtomicBool) -> Result<String, String> {
        let mut bytes: Vec<u8> = Vec::new();
        let mut chunk: Vec<u8> = vec![0u8; 16_384];
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("ダウンロードがキャンセルされました。".to_string());
            }
            let mut read_len: u32 = 0;
            let to_read: u32 = u32::try_from(chunk.len()).unwrap_or(16_384);
            // SAFETY: `chunk` holds at least `to_read` writable bytes; `request` is open and received.
            unsafe {
                WinHttpReadData(
                    request.as_raw(),
                    chunk.as_mut_ptr().cast::<c_void>(),
                    to_read,
                    &raw mut read_len,
                )
            }
            .map_err(|err: windows_core::Error| format!("HTML 応答の読込に失敗しました: {err}"))?;
            if read_len == 0 {
                break;
            }
            let n: usize = usize::try_from(read_len).unwrap_or(0);
            if bytes.len().saturating_add(n) > MAX_HTML_INTERSTITIAL_BYTES {
                return Err(
                    "Google Drive から想定外の大きな HTML ページを受信しました。".to_string(),
                );
            }
            if let Some(slice) = chunk.get(..n) {
                bytes.extend_from_slice(slice);
            }
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Streams a Google Drive HTTPS file into `part_path`, computing SHA-512 incrementally,
    /// handling HTTPS redirects & virus-scan HTML confirmation interstitials, honoring `cancel`,
    /// and emitting throttled live progress updates via `on_progress`.
    pub fn download_gdrive_to_part(
        mod_id: &str,
        initial_url: &str,
        part_path: &Path,
        cancel: &AtomicBool,
        on_progress: &PakProgressCallback,
    ) -> Result<DownloadedPartOutcome, String> {
        let session: OwnedWinHttpHandle = open_winhttp_session()?;
        let mut current_url: String = initial_url.to_string();
        let mut cookies: BTreeMap<String, String> = BTreeMap::new();
        let mut redirects: usize = 0;
        let mut interstitials: usize = 0;
        let get_verb: Vec<u16> = to_wide_nul("GET");

        let (request, total_bytes): (OwnedWinHttpHandle, Option<u64>) = loop {
            if cancel.load(Ordering::Acquire) {
                return Err("ダウンロードがキャンセルされました。".to_string());
            }

            on_progress(PakDownloadProgressEvent {
                mod_id: mod_id.to_string(),
                stage: PakDownloadStage::Connecting,
                downloaded_bytes: 0,
                total_bytes: None,
                percent: None,
                speed_bps: 0,
                message: if interstitials > 0 {
                    "Google Drive 確認ページを通過して接続中...".to_string()
                } else {
                    "Google Drive へ接続中...".to_string()
                },
            });

            let parsed: ParsedHttpsUrl = parse_https_url(&current_url)?;
            let host_w: Vec<u16> = to_wide_nul(&parsed.host);
            let path_w: Vec<u16> = to_wide_nul(&parsed.path_and_query);

            // SAFETY: `session` is valid; `host_w` is NUL-terminated UTF-16.
            let conn_raw: *mut c_void = unsafe {
                WinHttpConnect(session.as_raw(), PCWSTR(host_w.as_ptr()), parsed.port, 0)
            };
            let Some(conn) = OwnedWinHttpHandle::from_raw(conn_raw) else {
                return Err(format!("接続先の初期化に失敗しました ({})", parsed.host));
            };

            // SAFETY: `conn` is valid; `get_verb` and `path_w` are NUL-terminated UTF-16.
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
            let Some(req) = OwnedWinHttpHandle::from_raw(req_raw) else {
                return Err("HTTPS リクエストの作成に失敗しました。".to_string());
            };

            // Handle redirects manually to enforce HTTPS-only, forward cookies, and check cancel.
            let no_redirect: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            // SAFETY: `req` is a valid request handle; `no_redirect` is a valid 4-byte option value.
            unsafe {
                let _ = WinHttpSetOption(
                    Some(req.as_raw().cast_const()),
                    WINHTTP_OPTION_REDIRECT_POLICY,
                    Some(&no_redirect.to_ne_bytes()),
                );
            }

            let cookie_hdr: Option<Vec<u16>> = format_cookie_header_utf16(&cookies);
            // SAFETY: `req` is valid; optional UTF-16 header slice stays alive across the call.
            unsafe { WinHttpSendRequest(req.as_raw(), cookie_hdr.as_deref(), None, 0, 0, 0) }
                .map_err(|err: windows_core::Error| {
                    format!("Google Drive への接続・送信に失敗しました: {err}")
                })?;

            if cancel.load(Ordering::Acquire) {
                return Err("ダウンロードがキャンセルされました。".to_string());
            }

            // SAFETY: `req` was successfully sent via `WinHttpSendRequest`.
            unsafe { WinHttpReceiveResponse(req.as_raw(), std::ptr::null_mut()) }.map_err(
                |err: windows_core::Error| {
                    format!("Google Drive からの応答待機に失敗しました: {err}")
                },
            )?;

            collect_response_cookies(&req, &mut cookies);
            let status: u32 = query_status_code(&req)?;

            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if redirects >= MAX_HTTP_REDIRECTS {
                    return Err("リダイレクト回数が上限を超えました。".to_string());
                }
                let mut loc_idx: u32 = 0;
                let Some(location) =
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
                    "Google Drive からエラー応答を受信しました (HTTP {status})。共有URLと公開設定を確認してください。"
                ));
            }

            let mut content_type_index: u32 = 0;
            let content_type: String =
                query_header_string(&req, WINHTTP_QUERY_CONTENT_TYPE, &mut content_type_index)
                    .unwrap_or_default();

            if is_html_content_type(&content_type) {
                if interstitials >= MAX_INTERSTITIAL_HOPS {
                    return Err(
                        "Google Drive の確認ページを通過できませんでした (HTML 応答が継続しています)。"
                            .to_string(),
                    );
                }
                let html: String = read_html_body(&req, cancel)?;
                current_url = parse_gdrive_interstitial_form(&html)?;
                interstitials += 1;
                drop(req);
                drop(conn);
                continue;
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
                if len > MAX_PAK_DOWNLOAD_BYTES {
                    return Err(format!(
                        "ファイルサイズが上限 ({MAX_PAK_DOWNLOAD_BYTES} B) を超えています ({len} B)。"
                    ));
                }
            }

            // Keep `conn` alive? In WinHTTP, request handles hold an internal reference to their
            // parent connection handle, so dropping `conn` after `req` creation is safe, and `session`
            // remains alive until `download_gdrive_to_part` returns.
            break (req, total);
        };

        let mut out_file: File = File::create(part_path).map_err(|err: std::io::Error| {
            format!("一時ダウンロードファイルの作成に失敗しました: {err}")
        })?;
        let mut hasher: Sha512 = Sha512::new();
        let mut buf: Vec<u8> = vec![0u8; PAK_STREAM_BUFFER_SIZE];
        let mut downloaded: u64 = 0;
        let started_at: Instant = Instant::now();
        let mut last_emit: Instant = Instant::now();
        let mut last_emit_bytes: u64 = 0;

        on_progress(PakDownloadProgressEvent {
            mod_id: mod_id.to_string(),
            stage: PakDownloadStage::Downloading,
            downloaded_bytes: 0,
            total_bytes,
            percent: compute_percent(0, total_bytes),
            speed_bps: 0,
            message: "ダウンロード中...".to_string(),
        });

        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("ダウンロードがキャンセルされました。".to_string());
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
                format!("ダウンロードデータの受信に失敗しました: {err}")
            })?;

            if bytes_read == 0 {
                break;
            }

            let n: usize = usize::try_from(bytes_read).unwrap_or(0);
            let n_u64: u64 = u64::from(bytes_read);
            downloaded = downloaded.saturating_add(n_u64);
            if downloaded > MAX_PAK_DOWNLOAD_BYTES {
                return Err("ダウンロードサイズが上限を超過しました。".to_string());
            }

            if let Some(slice) = buf.get(..n) {
                out_file.write_all(slice).map_err(|err: std::io::Error| {
                    format!("一時ファイルへの書込に失敗しました: {err}")
                })?;
                hasher.update(slice);
            }

            let elapsed_since_emit: Duration = last_emit.elapsed();
            let delta_bytes: u64 = downloaded.saturating_sub(last_emit_bytes);
            if elapsed_since_emit >= Duration::from_millis(PROGRESS_EMIT_INTERVAL_MS)
                || delta_bytes >= PROGRESS_EMIT_MIN_BYTES
            {
                let total_ms: u128 = started_at.elapsed().as_millis().max(1);
                let speed_u128: u128 = u128::from(downloaded)
                    .saturating_mul(1_000)
                    .checked_div(total_ms)
                    .unwrap_or(0);
                let speed_bps: u64 = u64::try_from(speed_u128).unwrap_or(u64::MAX);
                on_progress(PakDownloadProgressEvent {
                    mod_id: mod_id.to_string(),
                    stage: PakDownloadStage::Downloading,
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent: compute_percent(downloaded, total_bytes),
                    speed_bps,
                    message: "ダウンロード中...".to_string(),
                });
                last_emit = Instant::now();
                last_emit_bytes = downloaded;
            }
        }

        if downloaded == 0 {
            return Err("受信したファイルが空 (0 B) でした。".to_string());
        }

        out_file.sync_all().map_err(|err: std::io::Error| {
            format!("一時ファイルのディスク同期に失敗しました: {err}")
        })?;
        drop(out_file);

        let digest: [u8; 64] = hasher.finalize().into();
        Ok(DownloadedPartOutcome {
            bytes_written: downloaded,
            sha512_hex: digest_to_hex(digest),
        })
    }
}

#[cfg(windows)]
pub use win_impl::download_gdrive_to_part;

/// Non-Windows compile stub for [`download_gdrive_to_part`].
#[cfg(not(windows))]
pub fn download_gdrive_to_part(
    _mod_id: &str,
    _initial_url: &str,
    _part_path: &Path,
    _cancel: &AtomicBool,
    _on_progress: &PakProgressCallback,
) -> Result<DownloadedPartOutcome, String> {
    Err("WinHTTP ダウンローダーは Windows 環境でのみ利用可能です。".to_string())
}
