//! Protocol constants for the encrypted `DHV3` UDP voice wire format.

/// 8-byte magic prefix shared with `DHV2` so UE4 `FSocketBSD::RecvFrom` hooks always demultiplex
/// voice packets cleanly without ever leaking mismatched versions into `UNetConnection`.
pub const DHV2_MAGIC: [u8; 8] = [0xFE, 0x44, 0x48, 0x56, 0x32, 0x00, 0xA5, 0x5A];

/// Encrypted `DHV3` wire protocol version (hard fail-closed; plaintext `v2` is rejected).
pub const DHV3_VERSION: u8 = 3;

/// Common unencrypted outer framing header length in bytes (`magic[8] + ver[1] + kind[1] + flags[2]`).
pub const DHV3_COMMON_HEADER_LEN: usize = 12;

/// Byte offset of the 8-byte magic prefix.
pub const OFFSET_MAGIC: usize = 0;

/// Byte offset of the protocol version byte.
pub const OFFSET_VERSION: usize = 8;

/// Byte offset of the outer packet kind byte.
pub const OFFSET_PKT_KIND: usize = 9;

/// Byte offset of the little-endian `u16` outer flags field.
pub const OFFSET_OUTER_FLAGS: usize = 10;

/// Outer packet kind for client-to-server `HelloInit`.
pub const PKT_KIND_HELLO_INIT: u8 = 1;

/// Outer packet kind for server-to-client `HelloAck`.
pub const PKT_KIND_HELLO_ACK: u8 = 2;

/// Outer packet kind for encrypted post-handshake `Data` envelopes.
pub const PKT_KIND_DATA: u8 = 3;

/// Inner encrypted message type discriminant for `PeerMap`.
pub const INNER_MSG_PEER_MAP: u8 = 3;

/// Inner encrypted message type discriminant for `VoiceFrame`.
pub const INNER_MSG_VOICE_FRAME: u8 = 4;

/// Inner encrypted message type discriminant for `Bye`.
pub const INNER_MSG_BYE: u8 = 5;

/// Inner encrypted message type discriminant for client-to-server `Keepalive`.
pub const INNER_MSG_KEEPALIVE: u8 = 6;

/// Inner encrypted message type discriminant for server-to-client `KeepaliveAck`.
pub const INNER_MSG_KEEPALIVE_ACK: u8 = 7;

/// Flag bit 0 on inner `VoiceFrame`: marks the end of a talkspurt.
pub const FLAG_END_OF_TALKSPURT: u8 = 1 << 0;

/// Flag bit 1 on inner `VoiceFrame`: indicates in-band FEC data is present in the Opus payload.
pub const FLAG_HAS_FEC: u8 = 1 << 1;

/// X25519 scalar / public key length in bytes.
pub const X25519_KEY_LEN: usize = 32;

/// Handshake random nonce length in bytes (`client_nonce` / `server_nonce`).
pub const HANDSHAKE_NONCE_LEN: usize = 16;

/// Server per-match random salt length in bytes.
pub const MATCH_SALT_LEN: usize = 16;

/// ChaCha20-Poly1305 AEAD key length in bytes.
pub const AEAD_KEY_LEN: usize = 32;

/// ChaCha20-Poly1305 AEAD nonce length in bytes (96-bit).
pub const AEAD_NONCE_LEN: usize = 12;

/// Poly1305 authentication tag length in bytes (128-bit).
pub const AEAD_TAG_LEN: usize = 16;

/// SHA-512 fingerprint length in bytes for server static public key pinning.
pub const SHA512_DIGEST_LEN: usize = 64;

/// Reserved pre-shared key (`PSK`) length in bytes (`ZERO_PSK` when unused).
pub const PSK_LEN: usize = 32;

/// Default all-zero `PSK` mixed into `HKDF-SHA256` when no optional room passphrase is active.
pub const ZERO_PSK: [u8; PSK_LEN] = [0u8; PSK_LEN];

/// Byte offset of `client_eph_pub` inside `HelloInit` (or `server_eph_pub` inside `HelloAck`).
pub const OFFSET_HS_EPH_PUB: usize = DHV3_COMMON_HEADER_LEN;

/// Byte offset of `client_nonce` inside `HelloInit` (or `server_nonce` inside `HelloAck`).
pub const OFFSET_HS_NONCE: usize = OFFSET_HS_EPH_PUB + X25519_KEY_LEN;

/// Byte length of unencrypted `AAD` prefix in `HelloInit` (`12 + 32 + 16 = 60`).
pub const HELLO_INIT_AAD_LEN: usize = OFFSET_HS_NONCE + HANDSHAKE_NONCE_LEN;

/// Byte offset of little-endian `u32` `session_id` inside `HelloAck`.
pub const OFFSET_HELLO_ACK_SESSION_ID: usize = OFFSET_HS_NONCE + HANDSHAKE_NONCE_LEN;

/// Byte length of unencrypted `AAD` prefix in `HelloAck` (`12 + 32 + 16 + 4 = 64`).
pub const HELLO_ACK_AAD_LEN: usize = OFFSET_HELLO_ACK_SESSION_ID + 4;

/// Plaintext byte length inside `HelloAck` (`assigned_peer_slot: u16`).
pub const HELLO_ACK_PLAINTEXT_LEN: usize = 2;

/// Exact total wire byte length of `HelloAck` (`64 + 2 + 16 = 82`).
pub const HELLO_ACK_TOTAL_LEN: usize = HELLO_ACK_AAD_LEN + HELLO_ACK_PLAINTEXT_LEN + AEAD_TAG_LEN;

/// Byte offset of little-endian `u32` `session_id` inside `Data` outer header.
pub const OFFSET_DATA_SESSION_ID: usize = DHV3_COMMON_HEADER_LEN;

/// Byte offset of little-endian `u64` `counter` inside `Data` outer header.
pub const OFFSET_DATA_COUNTER: usize = OFFSET_DATA_SESSION_ID + 4;

/// Unencrypted `Data` outer header (`AAD`) length in bytes (`12 + 4 + 8 = 24`).
pub const DATA_HEADER_LEN: usize = OFFSET_DATA_COUNTER + 8;

/// Total non-plaintext wire overhead of a `Data` packet (`24 B` header + `16 B` tag = `40 B`).
pub const DATA_OVERHEAD_LEN: usize = DATA_HEADER_LEN + AEAD_TAG_LEN;

/// Byte length of the inner `VoiceFrame` metadata header (`type[1] + flags[1] + slot[2] + seq[2] + ts[4]`).
pub const VOICE_INNER_HEADER_LEN: usize = 10;

/// Total wire overhead of an encrypted `VoiceFrame` (`40 B` envelope + `10 B` inner header = `50 B`).
pub const VOICE_FRAME_OVERHEAD_LEN: usize = DATA_OVERHEAD_LEN + VOICE_INNER_HEADER_LEN;

/// Byte length of the inner `Bye` plaintext (`type[1] + peer_slot[2]`).
pub const BYE_INNER_LEN: usize = 3;

/// Byte length of the inner `Keepalive` / `KeepaliveAck` plaintext (`type[1]`).
pub const KEEPALIVE_INNER_LEN: usize = 1;

/// Direction byte used in the 96-bit AEAD nonce for `HelloInit`.
pub const DIRECTION_HELLO_INIT: u8 = 0x00;

/// Direction byte used in the 96-bit AEAD nonce for client-to-server `Data`.
pub const DIRECTION_C2S: u8 = 0x01;

/// Direction byte used in the 96-bit AEAD nonce for server-to-client `HelloAck` & `Data`.
pub const DIRECTION_S2C: u8 = 0x02;

/// Counter value reserved exclusively for `HelloAck` under `k_s2c`.
pub const COUNTER_HELLO_ACK: u64 = 0;

/// First valid post-handshake `Data` packet counter value.
pub const COUNTER_FIRST_DATA: u64 = 1;

/// Hard safety ceiling on monotonic `u64` counters before refusing further encrypts (forces rekey).
pub const COUNTER_REKEY_LIMIT: u64 = u64::MAX - 1_024;

/// Width of the RFC 6479 sliding anti-replay window in packets.
pub const REPLAY_WINDOW_SIZE: u64 = 64;

/// HKDF info prefix for `HelloInit` 0-RTT UID encryption key derivation.
pub const LABEL_INIT_INFO: &[u8] = b"dhv3-hello-init-v1";

/// SHA-256 domain prefix for deriving per-connection `server_nonce` from `match_salt`.
pub const LABEL_SERVER_NONCE: &[u8] = b"dhv3-server-nonce-v1";

/// SHA-256 domain prefix for `HKDF-Extract` salt derivation.
pub const LABEL_HKDF_SALT: &[u8] = b"dhv3-hkdf-salt-v1";

/// SHA-256 domain prefix for handshake transcript hashing.
pub const LABEL_HS_TRANSCRIPT: &[u8] = b"DHV3-HS-v1";

/// HKDF expand label for the client-to-server directional AEAD key.
pub const LABEL_KEY_C2S: &[u8] = b"dhv3-c2s-v1";

/// HKDF expand label for the server-to-client directional AEAD key.
pub const LABEL_KEY_S2C: &[u8] = b"dhv3-s2c-v1";

/// Maximum UTF-8 byte length of a player UID string.
pub const MAX_UID_LEN: usize = 128;

/// Maximum Opus payload byte length in a single `VoiceFrame`.
pub const MAX_OPUS_PAYLOAD: usize = 512;

/// Maximum total `DHV3` datagram size in bytes (safe below standard Ethernet & IPv6 min MTU).
pub const MAX_PACKET_SIZE: usize = 1200;

/// Maximum plaintext byte length that fits inside an encrypted `Data` datagram (`1160 B`).
pub const MAX_DATA_PLAINTEXT_SIZE: usize = MAX_PACKET_SIZE - DATA_OVERHEAD_LEN;

/// Maximum byte budget for serialized `PeerMap` entries inside a `Data` envelope (`1158 B`).
pub const MAX_PEER_MAP_ENTRIES_BYTES: usize = MAX_DATA_PLAINTEXT_SIZE - 2;

/// Maximum concurrent voice peers supported per server socket.
pub const MAX_PEERS: usize = 64;

/// Minimum valid server-assigned peer slot (inclusive).
pub const MIN_PEER_SLOT: u16 = 1;

/// Maximum valid server-assigned peer slot (inclusive).
pub const MAX_PEER_SLOT: u16 = 64;

/// Minimum payload header bytes per entry inside a `PeerMap` (`peer_slot: u16` + `uid_len: u8`).
pub const PEER_MAP_ENTRY_OVERHEAD: usize = 3;
