//! Constants for the loopback NDJSON log/handshake server and session polling intervals.

/// Default relative fallback path for runtime JS logs when loopback TCP is unavailable.
pub const DEFAULT_PATCH_LOG_PATH: &str = "./patch_runtime.log";
/// Default timeout in seconds waiting for DLL/JS injection initialization to complete.
pub const DEFAULT_INIT_TIMEOUT_SECS: u64 = 30;
/// Polling interval in milliseconds when inspecting remote OEP progress in DLL-only mode.
pub const DLL_POLL_INTERVAL_MS: u64 = 15;
/// Polling interval in milliseconds when monitoring target liveness during JS handshake.
pub const HANDSHAKE_POLL_INTERVAL_MS: u64 = 50;
/// Maximum wait in milliseconds for a terminated process to exit before directory cleanup.
pub const PROCESS_EXIT_WAIT_MS: u32 = 1000;
/// Byte length (128 bits) of the CSPRNG session authentication nonce.
pub const SESSION_NONCE_BYTES: usize = 16;
/// Maximum accepted byte length of a single NDJSON line from the injected bundle (1 MiB).
pub const MAX_NDJSON_LINE_BYTES: usize = 1024 * 1024;
/// Maximum excess bytes discarded from an oversized authenticated line before dropping the socket (4 MiB).
pub const MAX_NDJSON_DISCARD_BYTES: usize = MAX_NDJSON_LINE_BYTES * 4;
/// Maximum number of concurrent TCP clients accepted by one loopback log server.
pub const MAX_CONCURRENT_LOG_CLIENTS: usize = 16;
/// Overall deadline in seconds for a new client to send its first valid authenticated packet.
pub const UNAUTH_FIRST_LINE_TIMEOUT_SECS: u64 = 5;

/// NDJSON packet `t` value indicating a single MOD script initialized successfully.
pub const PACKET_TYPE_MOD_OK: &str = "MOD_OK";
/// NDJSON packet `t` value carrying a runtime `console.*` / `send()` log message.
pub const PACKET_TYPE_LOG: &str = "LOG";
/// NDJSON packet `t` value indicating all MOD scripts finished initializing without error.
pub const PACKET_TYPE_INIT_OK: &str = "INIT_OK";
/// NDJSON packet `t` value reporting a fatal MOD initialization exception.
pub const PACKET_TYPE_INIT_ERR: &str = "INIT_ERR";
