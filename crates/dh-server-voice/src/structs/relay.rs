//! Types for the hardened zero-extra-port `DHV3` encrypted UDP server voice relay state machine.

use std::collections::HashMap;

use dh_voice_proto::{ServerStaticIdentity, SessionRx, SessionTx, MATCH_SALT_LEN};

/// Normalized UDP peer endpoint supporting both IPv4 (`AF_INET`) and IPv6 (`AF_INET6`).
///
/// Preserves the exact wire address family, `flowinfo`, and `scope_id` for `WinSock` `sendto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PeerEndpoint {
    /// IPv4 endpoint (`addr` in network byte order, `port` in host byte order).
    V4 {
        /// 4-byte IPv4 address.
        addr: [u8; 4],
        /// UDP port in host byte order.
        port: u16,
    },
    /// IPv6 endpoint (`addr`, `port` in host byte order, raw `flowinfo` and `scope_id`).
    V6 {
        /// 16-byte IPv6 address.
        addr: [u8; 16],
        /// UDP port in host byte order.
        port: u16,
        /// IPv6 flow info bytes (raw `WinSock` representation).
        flowinfo: [u8; 4],
        /// IPv6 scope ID bytes (raw `WinSock` representation).
        scope_id: [u8; 4],
    },
}

/// Canonical peer lookup key unifying `AF_INET` and dual-stack IPv4-mapped IPv6
/// (`::ffff:a.b.c.d`) endpoints while ignoring transient IPv6 `flowinfo` labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PeerKey {
    /// Canonical IPv4 lookup key (`addr` in network byte order, `port` in host byte order).
    V4 {
        /// 4-byte IPv4 address.
        addr: [u8; 4],
        /// UDP port in host byte order.
        port: u16,
    },
    /// Canonical non-mapped IPv6 lookup key (ignores `flowinfo`, keeps `scope_id`).
    V6 {
        /// 16-byte IPv6 address.
        addr: [u8; 16],
        /// UDP port in host byte order.
        port: u16,
        /// IPv6 scope ID bytes (preserved for link-local disambiguation).
        scope_id: [u8; 4],
    },
}

/// 8-byte aligned raw `SOCKADDR_IN` / `SOCKADDR_IN6` storage buffer for `WinSock` `sendto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, align(8))]
pub struct AlignedSockAddr {
    /// Raw `SOCKADDR_IN` (first 16 bytes) or `SOCKADDR_IN6` (28 bytes) bytes.
    pub bytes: [u8; 28],
}

/// Integer fixed-point millitoken bucket (`1 token = 1000 millitokens`) for deterministic rate limiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenBucket {
    /// Available balance in millitokens.
    pub tokens_milli: u64,
    /// Last monotonic refill timestamp in milliseconds.
    pub last_refill_ms: u64,
}

/// Make-before-break unconfirmed `Noise_NK` handshake staged until the client proves liveness
/// with its first valid `k_c2s`-authenticated `Data` packet (`Keepalive` or `VoiceFrame`).
#[derive(Debug)]
pub struct PendingVoiceSession {
    /// Candidate server-assigned peer slot (`1..=16`).
    pub peer_slot: u16,
    /// Peer's wire UDP socket endpoint (`IP:Port`).
    pub endpoint: PeerEndpoint,
    /// Authenticated player identifier string (printable ASCII `1..=128` bytes).
    pub uid: String,
    /// Monotonic timestamp (ms) when `HelloAck` was issued (expires after `PENDING_SESSION_TTL_MS`).
    pub created_ms: u64,
    /// Server-to-client AEAD encryptor (`k_s2c`).
    pub tx: SessionTx,
    /// Client-to-server AEAD decryptor (`k_c2s`) with 64-packet replay window.
    pub rx: SessionRx,
}

/// An active authenticated `DHV3` voice peer registered on a server UDP socket.
#[derive(Debug)]
pub struct VoicePeerEntry {
    /// Server-assigned authoritative peer slot (`1..=16`).
    pub peer_slot: u16,
    /// Peer's UDP socket endpoint (`IP:Port`).
    pub endpoint: PeerEndpoint,
    /// Player identifier string (printable ASCII `1..=128` bytes).
    pub uid: String,
    /// Last monotonic timestamp (ms) when a valid authenticated packet was received.
    pub last_seen_ms: u64,
    /// Per-peer `VoiceFrame` rate limiter (`100` pps steady, burst `30`).
    pub voice_limiter: TokenBucket,
    /// Server-to-client AEAD encryptor (`k_s2c`) with monotonic 64-bit counter.
    pub tx: SessionTx,
    /// Client-to-server AEAD decryptor (`k_c2s`) with 64-packet sliding replay window.
    pub rx: SessionRx,
}

/// Per-socket relay table tracking post-handshake UE4 game endpoints, rate limiters,
/// per-match cryptographic salt, pending handshakes, and active voice peers.
#[derive(Debug)]
pub struct SocketRelayState {
    /// Fresh per-match/per-socket CSPRNG salt mixed into every `HelloAck` `server_nonce`.
    pub match_salt: [u8; MATCH_SALT_LEN],
    /// Endpoints authenticated via UE4 post-handshake `UNetConnection::ReceivedPacket` (`canonical_key -> last_seen_ms`).
    pub authorized_game_peers: HashMap<PeerKey, u64>,
    /// Per-endpoint `HelloInit` rate limiters (`1/s`, burst `2`), persisted across `Bye` to prevent cycling spam.
    pub hello_limiters: HashMap<PeerKey, TokenBucket>,
    /// Unconfirmed `Noise_NK` handshakes staged make-before-break (capped at `MAX_PENDING_SESSIONS = 16`).
    pub pending_sessions: HashMap<PeerKey, PendingVoiceSession>,
    /// Active authenticated voice peers indexed by canonical [`PeerKey`] (capped at `MAX_VOICE_PEERS = 16`).
    pub voice_peers: HashMap<PeerKey, VoicePeerEntry>,
    /// Global outbound voice relay token bucket (`4000` outbound packets/sec across all peers).
    pub global_voice_limiter: Option<TokenBucket>,
    /// Last monotonic timestamp (ms) when stale peers and pending handshakes were swept.
    pub last_sweep_ms: u64,
}

/// Root relay state holding the server's static `X25519` identity and per-socket tables keyed
/// by raw Win32 `SOCKET` handle.
#[derive(Debug)]
pub struct RelayEngine {
    /// Long-term server `X25519` static identity (unmasked once on init, zeroized on drop).
    pub identity: ServerStaticIdentity,
    /// Active UDP socket states keyed by raw `SOCKET` handle (`usize`).
    pub sockets: HashMap<usize, SocketRelayState>,
}

/// Borrowed decrypted inbound `VoiceFrame` fields passed into relay fan-out processing.
pub(crate) struct InboundVoiceFrame<'a> {
    /// Voice frame flags (`FLAG_END_OF_TALKSPURT`, `FLAG_HAS_FEC`).
    pub(crate) flags: u8,
    /// Sender audio sequence number.
    pub(crate) seq: u16,
    /// Sender audio sample timestamp.
    pub(crate) timestamp: u32,
    /// Decrypted raw Opus payload bytes (`0..=512 B`).
    pub(crate) opus_payload: &'a [u8],
}

/// A serialized encrypted `DHV3` datagram to transmit to a specific peer endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboundControlPacket {
    /// Destination peer endpoint.
    pub target: PeerEndpoint,
    /// Complete wire-ready encrypted `DHV3` packet bytes.
    pub payload: Vec<u8>,
}

/// Action returned by [`RelayEngine::handle_dhv2_packet`] to be executed after releasing locks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayDispatch {
    /// Packet dropped (unauthorized endpoint, malformed/v2/tampered/replayed frame, rate-limited, or unregistered).
    Drop,
    /// Send one or more control packets (`HelloAck`, encrypted `PeerMap`, encrypted `KeepaliveAck`).
    SendControl(Vec<OutboundControlPacket>),
    /// Forward per-recipient encrypted `VoiceFrame` datagrams, plus any optional control broadcasts
    /// (e.g. encrypted `PeerMap` after peer promotion or stale-peer eviction).
    RelayVoice {
        /// Per-recipient encrypted `VoiceFrame` packets (`!= sender`, encrypted under each peer's `k_s2c`).
        voice_packets: Vec<OutboundControlPacket>,
        /// Optional encrypted control packets generated during promotion or stale cleanup.
        control_packets: Vec<OutboundControlPacket>,
    },
}
