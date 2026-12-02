//! Data types, crypto session containers, and error definitions for the `DHV3` wire protocol.

use core::fmt;
use std::sync::atomic::AtomicU64;

use chacha20poly1305::ChaCha20Poly1305;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::consts::{
    AEAD_KEY_LEN, DIRECTION_C2S, DIRECTION_HELLO_INIT, DIRECTION_S2C, HANDSHAKE_NONCE_LEN,
    INNER_MSG_BYE, INNER_MSG_KEEPALIVE, INNER_MSG_KEEPALIVE_ACK, INNER_MSG_PEER_MAP,
    INNER_MSG_VOICE_FRAME, PKT_KIND_DATA, PKT_KIND_HELLO_ACK, PKT_KIND_HELLO_INIT, PSK_LEN,
    SHA512_DIGEST_LEN, X25519_KEY_LEN,
};

/// Outer unencrypted `DHV3` packet kind discriminant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PacketKind {
    /// Client-to-server `Noise_NK` handshake initiation carrying encrypted UID.
    HelloInit = PKT_KIND_HELLO_INIT,
    /// Server-to-client handshake completion proving static + ephemeral DH and assigning `peer_slot`.
    HelloAck = PKT_KIND_HELLO_ACK,
    /// Encrypted post-handshake transport envelope (`PeerMap`, `VoiceFrame`, `Bye`, `Keepalive`, `KeepaliveAck`).
    Data = PKT_KIND_DATA,
}

impl PacketKind {
    /// Converts a raw wire discriminant byte into a typed [`PacketKind`].
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            PKT_KIND_HELLO_INIT => Some(Self::HelloInit),
            PKT_KIND_HELLO_ACK => Some(Self::HelloAck),
            PKT_KIND_DATA => Some(Self::Data),
            _ => None,
        }
    }

    /// Returns the raw wire discriminant byte for this packet kind.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Encrypted inner message type discriminant carried inside [`PacketKind::Data`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum InnerMsgType {
    /// Server roster broadcast mapping `peer_slot -> uid`.
    PeerMap = INNER_MSG_PEER_MAP,
    /// Encoded Opus audio frame (client -> server -> peers).
    VoiceFrame = INNER_MSG_VOICE_FRAME,
    /// Client clean disconnect notification.
    Bye = INNER_MSG_BYE,
    /// Client-to-server encrypted liveness & promotion keepalive.
    Keepalive = INNER_MSG_KEEPALIVE,
    /// Server-to-client encrypted keepalive acknowledgement.
    KeepaliveAck = INNER_MSG_KEEPALIVE_ACK,
}

impl InnerMsgType {
    /// Converts a raw decrypted inner message discriminant byte into [`InnerMsgType`].
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            INNER_MSG_PEER_MAP => Some(Self::PeerMap),
            INNER_MSG_VOICE_FRAME => Some(Self::VoiceFrame),
            INNER_MSG_BYE => Some(Self::Bye),
            INNER_MSG_KEEPALIVE => Some(Self::Keepalive),
            INNER_MSG_KEEPALIVE_ACK => Some(Self::KeepaliveAck),
            _ => None,
        }
    }

    /// Returns the raw inner message discriminant byte.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Directional domain tag encoded into the 96-bit `ChaCha20-Poly1305` nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PacketDirection {
    /// Client-to-server 0-RTT `HelloInit` UID encryption domain.
    HelloInit = DIRECTION_HELLO_INIT,
    /// Client-to-server post-handshake `Data` direction (`k_c2s`).
    ClientToServer = DIRECTION_C2S,
    /// Server-to-client `HelloAck` and post-handshake `Data` direction (`k_s2c`).
    ServerToClient = DIRECTION_S2C,
}

impl PacketDirection {
    /// Returns the raw direction tag byte embedded in byte 0 of the 96-bit AEAD nonce.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Decoded common 12-byte unencrypted `DHV3` outer header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dhv3OuterHeader {
    /// Protocol version (always `3` for decoded headers).
    pub version: u8,
    /// Outer packet kind (`HelloInit`, `HelloAck`, or `Data`).
    pub kind: PacketKind,
    /// Outer flags bitmask (`0` in v3).
    pub flags: u16,
}

/// Decoded 24-byte unencrypted `Data` envelope header (`AAD`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dhv3DataHeader {
    /// Outer flags bitmask (`0` in v3).
    pub flags: u16,
    /// Server-assigned non-zero session identifier.
    pub session_id: u32,
    /// Monotonic per-direction packet counter (`>= 1`).
    pub counter: u64,
}

/// Single roster entry in a [`Dhv3Message::PeerMap`] message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerMapEntry {
    /// Server-assigned peer slot (`1..=64`).
    pub peer_slot: u16,
    /// Player identifier string (UTF-8, `1..=128` bytes).
    pub uid: String,
}

/// Decrypted post-handshake `DHV3` application message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dhv3Message {
    /// Server roster snapshot mapping every active `peer_slot` to its UID.
    PeerMap {
        /// Active peers (`0..=64` entries).
        entries: Vec<PeerMapEntry>,
    },
    /// Opus-encoded voice frame.
    VoiceFrame {
        /// Authoritative sender slot (server overwrites on relay).
        peer_slot: u16,
        /// Voice frame flags (`FLAG_END_OF_TALKSPURT`, `FLAG_HAS_FEC`).
        flags: u8,
        /// Per-stream 16-bit audio sequence number.
        seq: u16,
        /// Audio sample timestamp (e.g. `48 kHz` sample counter).
        timestamp: u32,
        /// Raw Opus payload bytes (`0..=512` bytes).
        payload: Vec<u8>,
    },
    /// Client clean disconnect notification.
    Bye {
        /// Sender's peer slot (or `0` if unassigned).
        peer_slot: u16,
    },
    /// Client-to-server encrypted keepalive / pending-session confirmation.
    Keepalive,
    /// Server-to-client encrypted keepalive acknowledgement.
    KeepaliveAck,
}

/// Server long-term static `X25519` identity held in memory (private bytes auto-zeroized on drop).
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct ServerStaticIdentity {
    /// 32-byte `X25519` static secret scalar.
    pub(crate) secret_bytes: [u8; X25519_KEY_LEN],
    /// Derived 32-byte `X25519` static public key.
    #[zeroize(skip)]
    pub(crate) public_bytes: [u8; X25519_KEY_LEN],
}

impl fmt::Debug for ServerStaticIdentity {
    /// Redacts the private key bytes when formatting for diagnostics.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerStaticIdentity")
            .field("secret_bytes", &"<redacted>")
            .field("public_bytes", &self.public_bytes)
            .finish()
    }
}

/// Client pinned server `X25519` public key and expected `SHA-512` fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientPinnedIdentity {
    /// Pinned 32-byte server `X25519` static public key.
    pub public_key: [u8; X25519_KEY_LEN],
    /// Expected 64-byte `SHA-512(public_key)` integrity fingerprint.
    pub sha512_fingerprint: [u8; SHA512_DIGEST_LEN],
}

/// Client in-flight `Noise_NK` handshake state (auto-zeroizes ephemeral secret and DH1 on drop).
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct ClientHandshakeState {
    /// Ephemeral client `X25519` secret bytes (`C_eph_priv`).
    pub(crate) client_eph_secret: [u8; X25519_KEY_LEN],
    /// Ephemeral client `X25519` public bytes (`C_eph_pub`).
    pub(crate) client_eph_pub: [u8; X25519_KEY_LEN],
    /// Client 16-byte CSPRNG handshake nonce.
    pub(crate) client_nonce: [u8; HANDSHAKE_NONCE_LEN],
    /// Verified pinned server static public key (`S_static_pub`).
    pub(crate) server_static_pub: [u8; X25519_KEY_LEN],
    /// Precomputed `DH(C_eph, S_static)` shared secret.
    pub(crate) dh1_shared: [u8; X25519_KEY_LEN],
}

impl fmt::Debug for ClientHandshakeState {
    /// Redacts secret key material when formatting for diagnostics.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientHandshakeState")
            .field("client_eph_pub", &self.client_eph_pub)
            .field("client_nonce", &self.client_nonce)
            .finish_non_exhaustive()
    }
}

/// Server-side decrypted `HelloInit` payload ready for UID validation, rate limiting, and `HelloAck`.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct ParsedHelloInit {
    /// Authenticated player UID decrypted from `HelloInit`.
    #[zeroize(skip)]
    pub uid: String,
    /// Client ephemeral `X25519` public key (`C_eph_pub`).
    pub(crate) client_eph_pub: [u8; X25519_KEY_LEN],
    /// Client 16-byte handshake nonce.
    pub(crate) client_nonce: [u8; HANDSHAKE_NONCE_LEN],
    /// Server static `X25519` public key (`S_static_pub`).
    pub(crate) server_static_pub: [u8; X25519_KEY_LEN],
    /// Verified `DH(S_static, C_eph)` shared secret.
    pub(crate) dh1_shared: [u8; X25519_KEY_LEN],
}

impl fmt::Debug for ParsedHelloInit {
    /// Redacts shared secret material when formatting for diagnostics.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedHelloInit")
            .field("uid", &self.uid)
            .field("client_eph_pub", &self.client_eph_pub)
            .finish_non_exhaustive()
    }
}

/// RFC 6479 64-packet sliding anti-replay window.
///
/// Always call [`ReplayWindow::is_acceptable`] before AEAD verification and call
/// [`ReplayWindow::accept`] ONLY after `ChaCha20-Poly1305` authentication succeeds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplayWindow {
    /// Whether at least one authenticated counter has been accepted.
    pub(crate) initialized: bool,
    /// Highest authenticated packet counter seen so far.
    pub(crate) highest: u64,
    /// 64-bit seen bitmap where bit `0` corresponds to `highest` and bit `k` to `highest - k`.
    pub(crate) bitmap: u64,
}

/// Borrowed handshake transcript and DH inputs passed into `HKDF-SHA256` key derivation.
pub(crate) struct HandshakeKeyInputs<'a> {
    /// Static+ephemeral shared secret `DH(C_eph, S_static)`.
    pub(crate) dh1_shared: &'a [u8; X25519_KEY_LEN],
    /// Ephemeral+ephemeral shared secret `DH(C_eph, S_eph)`.
    pub(crate) dh2_shared: &'a [u8; X25519_KEY_LEN],
    /// Server static `X25519` public key (`S_static_pub`).
    pub(crate) server_static_pub: &'a [u8; X25519_KEY_LEN],
    /// Client ephemeral `X25519` public key (`C_eph_pub`).
    pub(crate) client_eph_pub: &'a [u8; X25519_KEY_LEN],
    /// Client 16-byte handshake nonce.
    pub(crate) client_nonce: &'a [u8; HANDSHAKE_NONCE_LEN],
    /// Server ephemeral `X25519` public key (`S_eph_pub`).
    pub(crate) server_eph_pub: &'a [u8; X25519_KEY_LEN],
    /// Server 16-byte match-salt-bound handshake nonce.
    pub(crate) server_nonce: &'a [u8; HANDSHAKE_NONCE_LEN],
    /// Server-assigned non-zero 32-bit `session_id`.
    pub(crate) session_id: u32,
    /// Reserved 32-byte `PSK` (`ZERO_PSK` when unused).
    pub(crate) psk: &'a [u8; PSK_LEN],
}

/// Derived directional `ChaCha20-Poly1305` session keys (auto-zeroized on drop).
#[derive(Zeroize, ZeroizeOnDrop)]
pub(crate) struct DerivedSessionKeys {
    /// Client-to-server 256-bit AEAD key (`k_c2s`).
    pub(crate) client_to_server_key: [u8; AEAD_KEY_LEN],
    /// Server-to-client 256-bit AEAD key (`k_s2c`).
    pub(crate) server_to_client_key: [u8; AEAD_KEY_LEN],
}

/// Lock-free outbound AEAD encryptor holding a directional key and atomic 64-bit packet counter.
pub struct SessionTx {
    /// Authoritative non-zero session identifier bound to this key pair.
    pub(crate) session_id: u32,
    /// Server-assigned peer slot (`1..=64`).
    pub(crate) peer_slot: u16,
    /// Wire direction embedded into byte 0 of the 96-bit AEAD nonce.
    pub(crate) direction: PacketDirection,
    /// Pre-expanded `ChaCha20-Poly1305` cipher instance (`&self` encrypts concurrently).
    pub(crate) cipher: ChaCha20Poly1305,
    /// Strictly monotonic outbound packet counter starting at `1`.
    pub(crate) next_counter: AtomicU64,
    /// Raw key copy scrubbed on drop for defense-in-depth hygiene.
    pub(crate) _key_guard: Zeroizing<[u8; AEAD_KEY_LEN]>,
}

impl fmt::Debug for SessionTx {
    /// Formats non-secret session metadata for diagnostics.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionTx")
            .field("session_id", &self.session_id)
            .field("peer_slot", &self.peer_slot)
            .field("direction", &self.direction)
            .finish_non_exhaustive()
    }
}

/// Inbound AEAD decryptor holding a directional key and post-verify 64-packet replay window.
pub struct SessionRx {
    /// Authoritative non-zero session identifier expected on incoming `Data` envelopes.
    pub(crate) session_id: u32,
    /// Wire direction embedded into byte 0 of the 96-bit AEAD nonce.
    pub(crate) direction: PacketDirection,
    /// Pre-expanded `ChaCha20-Poly1305` cipher instance.
    pub(crate) cipher: ChaCha20Poly1305,
    /// Sliding 64-packet replay window updated strictly after AEAD verification.
    pub(crate) replay: ReplayWindow,
    /// Raw key copy scrubbed on drop for defense-in-depth hygiene.
    pub(crate) _key_guard: Zeroizing<[u8; AEAD_KEY_LEN]>,
}

impl fmt::Debug for SessionRx {
    /// Formats non-secret session metadata for diagnostics.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionRx")
            .field("session_id", &self.session_id)
            .field("direction", &self.direction)
            .field("replay", &self.replay)
            .finish_non_exhaustive()
    }
}

/// Validation, serialization, and cryptographic errors for `DHV3` packets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtoError {
    /// Input buffer is shorter than the fixed header, tag, or declared inner payload.
    Truncated,
    /// Total packet size exceeds `MAX_PACKET_SIZE` (1200 bytes).
    PacketTooLarge,
    /// Output buffer passed to an `*_into` encoder is too small.
    BufferTooSmall,
    /// Packet does not begin with `DHV2_MAGIC`.
    InvalidMagic,
    /// Protocol version byte is not `DHV3_VERSION` (`3`), including rejected plaintext `v2`.
    UnsupportedVersion(u8),
    /// Unknown outer packet kind discriminant.
    UnknownPacketKind(u8),
    /// Unknown decrypted inner message type discriminant.
    UnknownInnerMsgType(u8),
    /// Player UID is empty, exceeds `MAX_UID_LEN`, contains NUL, or is invalid UTF-8.
    InvalidUid,
    /// Peer slot is outside `1..=64` where a valid slot is required.
    InvalidPeerSlot(u16),
    /// Opus voice payload exceeds `MAX_OPUS_PAYLOAD` (512 bytes).
    OpusPayloadTooLarge(usize),
    /// `PeerMap` entry count exceeds `MAX_PEERS` (64).
    TooManyPeers(usize),
    /// Payload for a message type is malformed or contains unexpected trailing bytes.
    MalformedPayload,
    /// `X25519` key or shared secret failed contributory / identity validation.
    InvalidKeyMaterial,
    /// Pinned server public key `SHA-512` fingerprint verification failed.
    FingerprintMismatch,
    /// `ChaCha20-Poly1305` authentication tag verification failed.
    AuthenticationFailed,
    /// Incoming packet counter was rejected by the 64-packet sliding replay window.
    ReplayRejected,
    /// Incoming `Data` envelope `session_id` did not match the active session.
    SessionIdMismatch,
    /// Monotonic 64-bit packet counter reached its safe rekey ceiling.
    CounterExhausted,
}

impl fmt::Display for ProtoError {
    /// Formats a human-readable description of this protocol or cryptographic error.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Truncated => f.write_str("DHV3 packet is truncated"),
            Self::PacketTooLarge => f.write_str("DHV3 packet exceeds MAX_PACKET_SIZE"),
            Self::BufferTooSmall => f.write_str("output buffer is too small for DHV3 packet"),
            Self::InvalidMagic => f.write_str("DHV3 magic prefix mismatch"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported DHV3 version: {v}"),
            Self::UnknownPacketKind(k) => write!(f, "unknown DHV3 packet kind: {k}"),
            Self::UnknownInnerMsgType(t) => write!(f, "unknown DHV3 inner message type: {t}"),
            Self::InvalidUid => f.write_str("invalid DHV3 peer UID"),
            Self::InvalidPeerSlot(slot) => write!(f, "invalid DHV3 peer slot: {slot}"),
            Self::OpusPayloadTooLarge(len) => write!(f, "Opus payload too large: {len} bytes"),
            Self::TooManyPeers(count) => write!(f, "too many peers in PeerMap: {count}"),
            Self::MalformedPayload => f.write_str("malformed DHV3 message payload"),
            Self::InvalidKeyMaterial => f.write_str("invalid or low-order X25519 key material"),
            Self::FingerprintMismatch => {
                f.write_str("pinned server X25519 public key SHA-512 fingerprint mismatch")
            }
            Self::AuthenticationFailed => f.write_str("DHV3 AEAD authentication failed"),
            Self::ReplayRejected => f.write_str("DHV3 packet rejected by replay window"),
            Self::SessionIdMismatch => f.write_str("DHV3 packet session_id mismatch"),
            Self::CounterExhausted => f.write_str("DHV3 packet counter reached rekey ceiling"),
        }
    }
}

impl std::error::Error for ProtoError {}
