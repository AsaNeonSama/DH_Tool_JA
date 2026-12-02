//! Compact encrypted `DHV3` UDP voice wire protocol (`X25519` `Noise_NK` + `HKDF-SHA256` +
//! `ChaCha20-Poly1305`) shared between `dh-server-voice` and `dh-client-voice`.

pub mod codec;
pub mod consts;
pub mod crypto;
pub mod structs;

pub use codec::{decode_data_header, decode_outer_header, is_dhv2_packet};
pub use consts::{
    AEAD_KEY_LEN, AEAD_NONCE_LEN, AEAD_TAG_LEN, DATA_HEADER_LEN, DATA_OVERHEAD_LEN, DHV2_MAGIC,
    DHV3_COMMON_HEADER_LEN, DHV3_VERSION, FLAG_END_OF_TALKSPURT, FLAG_HAS_FEC, HANDSHAKE_NONCE_LEN,
    HELLO_ACK_TOTAL_LEN, HELLO_INIT_AAD_LEN, MATCH_SALT_LEN, MAX_DATA_PLAINTEXT_SIZE,
    MAX_OPUS_PAYLOAD, MAX_PACKET_SIZE, MAX_PEERS, MAX_PEER_MAP_ENTRIES_BYTES, MAX_PEER_SLOT,
    MAX_UID_LEN, MIN_PEER_SLOT, PSK_LEN, REPLAY_WINDOW_SIZE, SHA512_DIGEST_LEN,
    VOICE_FRAME_OVERHEAD_LEN, X25519_KEY_LEN, ZERO_PSK,
};
pub use crypto::{
    build_aead_nonce, client_begin_handshake, client_verify_hello_ack, compute_pubkey_sha512,
    random_bytes_16, random_nonzero_session_id, server_decrypt_hello_init, server_finish_handshake,
    verify_pinned_identity,
};
pub use structs::{
    ClientHandshakeState, ClientPinnedIdentity, Dhv3DataHeader, Dhv3Message, Dhv3OuterHeader,
    InnerMsgType, PacketDirection, PacketKind, ParsedHelloInit, PeerMapEntry, ProtoError,
    ReplayWindow, ServerStaticIdentity, SessionRx, SessionTx,
};
