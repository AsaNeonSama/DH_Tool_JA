//! Wire packet, bounded-line reader, handshake outcome, and server handle types for the NDJSON log channel.

use serde::Deserialize;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// Single deserialized NDJSON packet sent by `bundle.js` over the loopback log channel.
#[derive(Debug, Deserialize)]
pub(crate) struct NdjsonPacket {
    /// 32-character hex session authentication nonce.
    pub(crate) n: String,
    /// Packet type tag (`MOD_OK`, `LOG`, `INIT_OK`, `INIT_ERR`).
    pub(crate) t: String,
    /// Optional severity tag (`INFO`, `WARN`, `ERROR`) for `LOG` packets.
    #[serde(default)]
    pub(crate) l: Option<String>,
    /// Optional source MOD filename.
    #[serde(default)]
    pub(crate) f: Option<String>,
    /// Optional message body or error detail.
    #[serde(default)]
    pub(crate) m: Option<String>,
}

/// Initialization outcome reported by the Gadget bundle over the loopback channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitHandshakeOutcome {
    /// All MOD scripts initialized cleanly and `INIT_OK` was received.
    Ok,
    /// A MOD script threw an error during initialization and sent `INIT_ERR`.
    Error {
        /// Filename of the MOD script that failed.
        file_name: String,
        /// Exception message captured in `QuickJS`.
        message: String,
    },
}

/// Outcome of reading a single bounded `\n`-delimited line from a client TCP stream.
pub(crate) enum BoundedLine {
    /// Stream reached clean EOF before any bytes of a new line arrived.
    Eof,
    /// Complete line bytes (with trailing `\r\n` / `\n` stripped) within `max_bytes`.
    Line(Vec<u8>),
    /// A single line exceeded `max_bytes` but its trailing `\n` was consumed within budget,
    /// keeping the stream aligned on the next line boundary.
    TooLong,
    /// Line overflow aborted before finding a newline (fail-fast or exceeded discard budget);
    /// the caller must drop the connection to avoid mid-line desynchronization.
    Aborted,
}

/// Active loopback NDJSON log & handshake TCP server (`127.0.0.1:0`).
#[derive(Debug)]
pub struct LogServerHandle {
    /// Ephemeral `127.0.0.1` TCP port assigned by the OS.
    pub(crate) port: u16,
    /// 128-bit lowercase hex session nonce required on every client packet.
    pub(crate) session_nonce: String,
    /// Oneshot trigger signaling the accept loop to stop.
    pub(crate) shutdown_tx: Option<oneshot::Sender<()>>,
    /// Background Tokio task running the accept loop and client `JoinSet`.
    pub(crate) task: Option<JoinHandle<()>>,
}
