//! Relay state machine, anti-spoofing, and anti-amplification rate-limiting constants.

/// Maximum consecutive `DHV3` packets drained inside a single `FSocketBSD::RecvFrom` call.
pub const MAX_DHV2_DRAIN_PER_CALL: usize = 256;

/// Preferred `WinSock` `SO_RCVBUF` sizes in bytes (`2 MiB -> 1 MiB` fallback) for the
/// shared dedicated-server UDP socket (16x UE4's `128 KiB` default; absorbs >1 s of 8-player
/// inbound bursts during 2-core CPU hitches while keeping Non-Paged Pool bounded under UDP floods).
pub const SERVER_UDP_RCVBUF_TARGETS: [i32; 2] = [2_097_152, 1_048_576];

/// Preferred `WinSock` `SO_SNDBUF` sizes in bytes (`4 MiB -> 2 MiB -> 1 MiB` fallback) for the
/// shared dedicated-server UDP socket (32x UE4's `128 KiB` default; covers 8-player 7x voice
/// fan-out + UE4 replication bursts up to ~3.5 MiB AFD charge while keeping total kernel buffer
/// quota `<= 6 MiB` for 2C4G Windows Server hosts).
pub const SERVER_UDP_SNDBUF_TARGETS: [i32; 3] = [4_194_304, 2_097_152, 1_048_576];

/// Maximum entries tracked in the post-handshake authorized game-peer table per UDP socket.
pub const MAX_AUTHORIZED_GAME_PEERS: usize = 64;

/// Maximum concurrent voice peers allowed on the server relay (Dread Hunger is an 8-player game;
/// caps max single-frame fanout strictly to `<= 15`).
pub const MAX_VOICE_PEERS: usize = 16;

/// Maximum concurrent unconfirmed pending `Noise_NK` handshakes per socket.
pub const MAX_PENDING_SESSIONS: usize = 16;

/// Maximum server-assigned peer slot (inclusive, `1..=16`).
pub const MAX_SERVER_PEER_SLOT: u16 = 16;

/// Maximum Opus voice frame payload bytes accepted and relayed by the server (`<= 512` B;
/// matches `dh_voice_proto::MAX_OPUS_PAYLOAD` so 48 kbps Fullband Opus VBR transients with FEC
/// are never dropped).
pub const MAX_SERVER_VOICE_PAYLOAD: usize = 512;

/// Maximum allowed UTF-8 byte length of a `HelloInit` peer UID on the server relay
/// (matches `dh_voice_proto::MAX_UID_LEN` to accommodate long `EOSPlus` IDs).
pub const MAX_SERVER_UID_LEN: usize = 128;

/// 12-byte RFC 4291 prefix identifying IPv4-mapped IPv6 addresses (`::ffff:0:0/96`).
pub const IPV4_MAPPED_V6_PREFIX: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF];

/// Minimum printable non-whitespace ASCII byte permitted in a peer UID (`'!'`).
pub const UID_ASCII_MIN: u8 = 0x21;

/// Maximum printable non-whitespace ASCII byte permitted in a peer UID (`'~'`).
pub const UID_ASCII_MAX: u8 = 0x7E;

/// Authorization TTL in milliseconds: an endpoint must have passed UE4 post-handshake
/// `UNetConnection::ReceivedPacket` within this window (30 seconds).
pub const GAME_PEER_AUTH_TTL_MS: u64 = 30_000;

/// Pending unconfirmed `HelloInit` session TTL in milliseconds (10 seconds).
pub const PENDING_SESSION_TTL_MS: u64 = 10_000;

/// Voice peer inactivity timeout in milliseconds: peers silent longer than this are evicted
/// and a fresh `PeerMap` is broadcast (15 seconds).
pub const VOICE_PEER_TIMEOUT_MS: u64 = 15_000;

/// Minimum interval in milliseconds between periodic stale-peer cleanup sweeps per socket.
pub const STALE_SWEEP_INTERVAL_MS: u64 = 1_000;

/// Fixed-point millitoken scale factor (`1 token = 1000 millitokens`).
pub const TOKEN_MILLI_SCALE: u64 = 1_000;

/// Per-peer `VoiceFrame` token bucket steady refill rate (packets/sec; normal 20 ms speech = 50 pps,
/// generous headroom absorbs server 30 Hz tick quantization and network burst arrivals).
pub const VOICE_RATE_PER_SEC: u64 = 100;

/// Per-peer `VoiceFrame` token bucket burst capacity (packets; covers up to 600 ms of bursty
/// arrivals after brief client/server hiccups without dropping valid voice packets).
pub const VOICE_BURST_PACKETS: u64 = 30;

/// Per-peer `HelloInit` token bucket steady refill rate (packets/sec; prevents handshake spam).
pub const HELLO_RATE_PER_SEC: u64 = 1;

/// Per-peer `HelloInit` token bucket burst capacity (packets).
pub const HELLO_BURST_PACKETS: u64 = 2;

/// Global per-socket outbound voice relay cap (outbound datagrams/sec across all peers;
/// 8 simultaneous talkers × 50 pps × 7 recipients = 2800 pps, with burst headroom to 4000 pps).
pub const GLOBAL_RELAY_RATE_PER_SEC: u64 = 4_000;

/// Global per-socket outbound voice relay burst capacity (outbound datagrams).
pub const GLOBAL_RELAY_BURST_PACKETS: u64 = 400;
