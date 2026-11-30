//! Bounded NDJSON stream reader, constant-time nonce validation, and per-client event dispatch.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufRead, AsyncBufReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{oneshot, Mutex, OwnedSemaphorePermit};
use tokio::time::Instant;

use crate::consts::log_channel::{
    MAX_NDJSON_DISCARD_BYTES, MAX_NDJSON_LINE_BYTES, PACKET_TYPE_INIT_ERR, PACKET_TYPE_INIT_OK,
    PACKET_TYPE_LOG, PACKET_TYPE_MOD_OK, UNAUTH_FIRST_LINE_TIMEOUT_SECS,
};
use crate::structs::log_channel::{BoundedLine, InitHandshakeOutcome, NdjsonPacket};
use crate::{EventCallback, InjectorEvent, LogLevel};

/// Compares two byte slices in constant time to avoid timing leaks on session nonce verification.
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Parses an optional packet log-level string case-insensitively, defaulting to `LogLevel::Info`.
pub(crate) fn parse_log_level(raw: Option<&str>) -> LogLevel {
    let level: &str = raw.unwrap_or("INFO");
    if level.eq_ignore_ascii_case("error") {
        LogLevel::Error
    } else if level.eq_ignore_ascii_case("warn") || level.eq_ignore_ascii_case("warning") {
        LogLevel::Warn
    } else {
        LogLevel::Info
    }
}

/// Reads a single `\n`-delimited line capped at `max_bytes`, discarding bounded excess bytes safely.
pub(crate) async fn read_bounded_line<R>(
    reader: &mut R,
    max_bytes: usize,
    max_discard: usize,
    fail_fast_on_overflow: bool,
) -> std::io::Result<BoundedLine>
where
    R: AsyncBufRead + Unpin,
{
    let mut buf: Vec<u8> = Vec::new();
    // Tracks whether the current line already exceeded `max_bytes` and is draining toward `\n`.
    let mut overflowed: bool = false;
    let mut discarded: usize = 0;

    loop {
        let available: &[u8] = reader.fill_buf().await?;
        if available.is_empty() {
            if overflowed {
                return Ok(BoundedLine::Aborted);
            }
            if buf.is_empty() {
                return Ok(BoundedLine::Eof);
            }
            if buf.last() == Some(&b'\r') {
                let _: Option<u8> = buf.pop();
            }
            return Ok(BoundedLine::Line(buf));
        }

        if let Some(nl_pos) = available.iter().position(|&b: &u8| b == b'\n') {
            if !overflowed && buf.len().saturating_add(nl_pos) <= max_bytes {
                if let Some(prefix) = available.get(..nl_pos) {
                    buf.extend_from_slice(prefix);
                }
                reader.consume(nl_pos.saturating_add(1));
                if buf.last() == Some(&b'\r') {
                    let _: Option<u8> = buf.pop();
                }
                return Ok(BoundedLine::Line(buf));
            }
            buf.clear();
            reader.consume(nl_pos.saturating_add(1));
            return Ok(BoundedLine::TooLong);
        }

        let chunk_len: usize = available.len();
        if overflowed {
            discarded = discarded.saturating_add(chunk_len);
        } else if buf.len().saturating_add(chunk_len) <= max_bytes {
            buf.extend_from_slice(available);
        } else {
            overflowed = true;
            buf.clear();
            discarded = discarded.saturating_add(chunk_len);
        }
        reader.consume(chunk_len);

        if overflowed && (fail_fast_on_overflow || discarded >= max_discard) {
            return Ok(BoundedLine::Aborted);
        }
    }
}

/// Processes a single loopback NDJSON client connection, enforcing nonce auth and line caps.
pub(crate) async fn handle_log_client(
    stream: TcpStream,
    nonce: String,
    cb: Option<EventCallback>,
    init_tx_slot: Arc<Mutex<Option<oneshot::Sender<InitHandshakeOutcome>>>>,
    _permit: OwnedSemaphorePermit,
) {
    let mut reader: BufReader<TcpStream> = BufReader::new(stream);
    let mut authenticated: bool = false;
    // Overall deadline for unauthenticated clients so blank-line floods cannot extend timeout.
    let auth_deadline: Instant =
        Instant::now() + Duration::from_secs(UNAUTH_FIRST_LINE_TIMEOUT_SECS);

    loop {
        let line_outcome: std::io::Result<BoundedLine> = if authenticated {
            read_bounded_line(
                &mut reader,
                MAX_NDJSON_LINE_BYTES,
                MAX_NDJSON_DISCARD_BYTES,
                false,
            )
            .await
        } else {
            match tokio::time::timeout_at(
                auth_deadline,
                read_bounded_line(
                    &mut reader,
                    MAX_NDJSON_LINE_BYTES,
                    MAX_NDJSON_DISCARD_BYTES,
                    true,
                ),
            )
            .await
            {
                Ok(res) => res,
                Err(_) => break,
            }
        };

        let raw_line: Vec<u8> = match line_outcome {
            Ok(BoundedLine::Line(bytes)) => bytes,
            Ok(BoundedLine::TooLong) => {
                if !authenticated {
                    break;
                }
                continue;
            }
            Ok(BoundedLine::Aborted | BoundedLine::Eof) | Err(_) => break,
        };

        let Ok(line_str): std::result::Result<&str, std::str::Utf8Error> =
            std::str::from_utf8(&raw_line)
        else {
            if !authenticated {
                break;
            }
            continue;
        };

        let trimmed: &str = line_str.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(packet): serde_json::Result<NdjsonPacket> =
            serde_json::from_str::<NdjsonPacket>(trimmed)
        else {
            if !authenticated {
                // Drop unauthenticated garbage immediately.
                break;
            }
            continue;
        };

        if !constant_time_eq(packet.n.as_bytes(), nonce.as_bytes()) {
            // Nonce mismatch: reject unknown local client.
            break;
        }
        authenticated = true;

        match packet.t.as_str() {
            PACKET_TYPE_MOD_OK => {
                if let Some(ref f) = cb {
                    f(InjectorEvent::ModLoaded {
                        file_name: packet.f.unwrap_or_default(),
                    });
                }
            }
            PACKET_TYPE_LOG => {
                if let Some(ref f) = cb {
                    f(InjectorEvent::Log {
                        level: parse_log_level(packet.l.as_deref()),
                        file_name: packet.f.unwrap_or_else(|| "bundle".to_string()),
                        message: packet.m.unwrap_or_default(),
                    });
                }
            }
            PACKET_TYPE_INIT_OK => {
                if let Some(ref f) = cb {
                    f(InjectorEvent::InitOk);
                }
                if let Some(tx) = init_tx_slot.lock().await.take() {
                    let _ = tx.send(InitHandshakeOutcome::Ok);
                }
            }
            PACKET_TYPE_INIT_ERR => {
                let file_name: String = packet.f.unwrap_or_else(|| "bundle".to_string());
                let message: String = packet
                    .m
                    .unwrap_or_else(|| "unknown script init error".to_string());
                if let Some(ref f) = cb {
                    f(InjectorEvent::InitError {
                        file_name: file_name.clone(),
                        message: message.clone(),
                    });
                }
                if let Some(tx) = init_tx_slot.lock().await.take() {
                    let _ = tx.send(InitHandshakeOutcome::Error { file_name, message });
                }
            }
            _ => {}
        }
    }

    if authenticated {
        if let Some(ref f) = cb {
            f(InjectorEvent::ChannelClosed);
        }
    }
}
