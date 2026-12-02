//! Unit and integration tests for `dh-client-voice` `DHV3` `Noise_NK` crypto, `SHA-512` pinned
//! server identity verification, replay protection, and liveness recovery.

use std::time::{Duration, Instant};

use dh_voice_client::consts::engine::SERVER_LIVENESS_TIMEOUT_MS;
use dh_voice_client::consts::identity::{
    CLIENT_PINNED_SERVER_PUBLIC_KEY, CLIENT_PINNED_SERVER_PUBLIC_KEY_SHA512,
};
use dh_voice_client::engine::crypto::{
    active_tx_session, begin_client_handshake, is_session_confirmed, reset_client_crypto_state,
    reset_if_server_liveness_expired,
};
use dh_voice_client::{
    configure_pinned_identity_for_test, embedded_pinned_identity, process_incoming_dhv3_packet,
    ClientCryptoRxOutcome,
};
use dh_voice_proto::consts::{
    DHV2_MAGIC, FLAG_HAS_FEC, MAX_PACKET_SIZE, OFFSET_PKT_KIND, OFFSET_VERSION, ZERO_PSK,
};
use dh_voice_proto::{
    compute_pubkey_sha512, random_bytes_16, random_nonzero_session_id, server_decrypt_hello_init,
    server_finish_handshake, verify_pinned_identity, ClientPinnedIdentity, Dhv3Message,
    ParsedHelloInit, PeerMapEntry, ServerStaticIdentity, SessionRx, SessionTx,
};

#[test]
fn embedded_client_pinned_identity_passes_sha512_fingerprint_verification() {
    let pinned: ClientPinnedIdentity = embedded_pinned_identity();
    assert_eq!(pinned.public_key, CLIENT_PINNED_SERVER_PUBLIC_KEY);
    assert_eq!(
        pinned.sha512_fingerprint,
        CLIENT_PINNED_SERVER_PUBLIC_KEY_SHA512
    );
    assert_eq!(
        compute_pubkey_sha512(&pinned.public_key),
        pinned.sha512_fingerprint
    );
    assert_eq!(verify_pinned_identity(&pinned), Ok(()));
}

#[test]
fn client_crypto_full_handshake_data_replay_v2_reject_and_liveness_timeout() {
    // 1. Configure an isolated server identity for this end-to-end test.
    let server_id: ServerStaticIdentity = ServerStaticIdentity::generate();
    let pinned: ClientPinnedIdentity = server_id.to_client_pinned();
    configure_pinned_identity_for_test(pinned);

    let t0: Instant = Instant::now();
    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let init_len: usize = begin_client_handshake("76561198000000001|eosClient", t0, &mut init_buf)
        .expect("begin_client_handshake must succeed with verified SHA-512 fingerprint");

    // 2. Server decrypts HelloInit and generates HelloAck.
    let parsed: ParsedHelloInit =
        server_decrypt_hello_init(&server_id, &ZERO_PSK, &init_buf[..init_len]).unwrap();
    assert_eq!(parsed.uid, "76561198000000001|eosClient");
    let match_salt: [u8; 16] = random_bytes_16();
    let session_id: u32 = random_nonzero_session_id();
    let mut ack_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (srv_tx, mut srv_rx, ack_len): (SessionTx, SessionRx, usize) =
        server_finish_handshake(&parsed, &match_salt, &ZERO_PSK, 3, session_id, &mut ack_buf)
            .unwrap();

    // 3. Bogus tampered HelloAck is dropped WITHOUT wiping pending handshake!
    let mut bad_ack: Vec<u8> = ack_buf[..ack_len].to_vec();
    bad_ack[ack_len - 1] ^= 0x55;
    assert!(matches!(
        process_incoming_dhv3_packet(&bad_ack, t0 + Duration::from_millis(5)),
        ClientCryptoRxOutcome::Drop
    ));

    // 4. Legitimate HelloAck completes handshake and emits immediate encrypted Keepalive!
    let outcome: ClientCryptoRxOutcome =
        process_incoming_dhv3_packet(&ack_buf[..ack_len], t0 + Duration::from_millis(12));
    let ClientCryptoRxOutcome::HandshakeCompleted {
        peer_slot,
        session_id: got_sid,
        rtt_ms,
        confirm_keepalive,
    } = outcome
    else {
        panic!("expected HandshakeCompleted");
    };
    assert_eq!(peer_slot, 3);
    assert_eq!(got_sid, session_id);
    assert_eq!(rtt_ms, 12);
    assert!(!is_session_confirmed());
    assert_eq!(
        srv_rx.decrypt_packet(&confirm_keepalive).unwrap(),
        Dhv3Message::Keepalive
    );

    // 5. Legacy v2 plaintext packet MUST be rejected fail-closed.
    let mut legacy_v2: [u8; 22] = [0u8; 22];
    legacy_v2[..8].copy_from_slice(&DHV2_MAGIC);
    legacy_v2[OFFSET_VERSION] = 2;
    legacy_v2[OFFSET_PKT_KIND] = 3;
    assert!(matches!(
        process_incoming_dhv3_packet(&legacy_v2, t0 + Duration::from_millis(20)),
        ClientCryptoRxOutcome::Drop
    ));

    // 6. Encrypted server PeerMap confirms session and decrypts cleanly.
    let map_pkt: Vec<u8> = srv_tx
        .encrypt_message(&Dhv3Message::PeerMap {
            entries: vec![PeerMapEntry {
                peer_slot: 3,
                uid: "76561198000000001|eosClient".to_owned(),
            }],
        })
        .unwrap();
    let map_outcome: ClientCryptoRxOutcome =
        process_incoming_dhv3_packet(&map_pkt, t0 + Duration::from_millis(25));
    assert!(matches!(
        map_outcome,
        ClientCryptoRxOutcome::Decrypted(Dhv3Message::PeerMap { .. })
    ));
    assert!(is_session_confirmed());

    // 7. Replaying exact same PeerMap MUST be rejected by client's 64-packet replay window!
    assert!(matches!(
        process_incoming_dhv3_packet(&map_pkt, t0 + Duration::from_millis(30)),
        ClientCryptoRxOutcome::Drop
    ));

    // 8. Lock-free active TX session encrypts VoiceFrame decryptable by server.
    let tx = active_tx_session().expect("active TX session installed");
    let mut wire: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let vf_len: usize = tx
        .encrypt_voice_frame_into(&mut wire, 3, FLAG_HAS_FEC, 7, 960, &[1, 2, 3, 4])
        .unwrap();
    assert_eq!(
        srv_rx.decrypt_packet(&wire[..vf_len]).unwrap(),
        Dhv3Message::VoiceFrame {
            peer_slot: 3,
            flags: FLAG_HAS_FEC,
            seq: 7,
            timestamp: 960,
            payload: vec![1, 2, 3, 4],
        }
    );

    // 9. Server liveness timeout (10s without authenticated server packet) resets session cleanly.
    let t_before: Instant = t0 + Duration::from_millis(25 + SERVER_LIVENESS_TIMEOUT_MS - 1);
    assert!(!reset_if_server_liveness_expired(t_before));
    let t_after: Instant = t0 + Duration::from_millis(25 + SERVER_LIVENESS_TIMEOUT_MS);
    assert!(reset_if_server_liveness_expired(t_after));
    assert!(active_tx_session().is_none());

    // Restore embedded pinned identity and clean state for any subsequent tests.
    configure_pinned_identity_for_test(embedded_pinned_identity());
    reset_client_crypto_state();
}
