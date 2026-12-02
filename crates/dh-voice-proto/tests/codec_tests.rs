//! Unit and security tests for the encrypted `DHV3` wire protocol (`X25519` `Noise_NK` +
//! `HKDF-SHA256` + `ChaCha20-Poly1305` + RFC 6479 sliding replay window).

use dh_voice_proto::consts::{
    AEAD_TAG_LEN, DATA_HEADER_LEN, DHV2_MAGIC, DHV3_COMMON_HEADER_LEN, DHV3_VERSION,
    FLAG_END_OF_TALKSPURT, FLAG_HAS_FEC, HELLO_ACK_TOTAL_LEN, HELLO_INIT_AAD_LEN, MAX_OPUS_PAYLOAD,
    MAX_PACKET_SIZE, MAX_PEERS, MAX_PEER_SLOT, MAX_UID_LEN, OFFSET_DATA_COUNTER,
    OFFSET_DATA_SESSION_ID, OFFSET_HS_EPH_PUB, OFFSET_PKT_KIND, OFFSET_VERSION,
    VOICE_FRAME_OVERHEAD_LEN, ZERO_PSK,
};
use dh_voice_proto::{
    build_aead_nonce, client_begin_handshake, client_verify_hello_ack, compute_pubkey_sha512,
    decode_data_header, decode_outer_header, is_dhv2_packet, random_bytes_16,
    random_nonzero_session_id, server_decrypt_hello_init, server_finish_handshake,
    verify_pinned_identity, ClientHandshakeState, ClientPinnedIdentity, Dhv3DataHeader,
    Dhv3Message, Dhv3OuterHeader, PacketDirection, PacketKind, ParsedHelloInit, PeerMapEntry,
    ProtoError, ReplayWindow, ServerStaticIdentity, SessionRx, SessionTx,
};

/// Performs a full valid `Noise_NK` handshake between a fresh server identity and pinned client.
fn establish_test_session(
    uid: &str,
    slot: u16,
) -> Result<
    (
        ServerStaticIdentity,
        ClientPinnedIdentity,
        SessionTx,
        SessionRx,
        SessionTx,
        SessionRx,
    ),
    ProtoError,
> {
    let server_id: ServerStaticIdentity = ServerStaticIdentity::generate();
    let client_pinned: ClientPinnedIdentity = server_id.to_client_pinned();
    let match_salt: [u8; 16] = random_bytes_16();
    let session_id: u32 = random_nonzero_session_id();

    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (hs_state, init_len): (ClientHandshakeState, usize) =
        client_begin_handshake(&client_pinned, uid, &ZERO_PSK, &mut init_buf)?;
    assert_eq!(init_len, HELLO_INIT_AAD_LEN + uid.len() + AEAD_TAG_LEN);

    let parsed: ParsedHelloInit =
        server_decrypt_hello_init(&server_id, &ZERO_PSK, &init_buf[..init_len])?;
    assert_eq!(parsed.uid, uid);

    let mut ack_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (srv_tx, srv_rx, ack_len): (SessionTx, SessionRx, usize) = server_finish_handshake(
        &parsed,
        &match_salt,
        &ZERO_PSK,
        slot,
        session_id,
        &mut ack_buf,
    )?;
    assert_eq!(ack_len, HELLO_ACK_TOTAL_LEN);
    assert!(ack_len <= init_len);

    let (cli_tx, cli_rx): (SessionTx, SessionRx) =
        client_verify_hello_ack(&hs_state, &ZERO_PSK, &ack_buf[..ack_len])?;
    drop(hs_state);

    assert_eq!(cli_tx.session_id(), session_id);
    assert_eq!(cli_rx.session_id(), session_id);
    assert_eq!(srv_tx.session_id(), session_id);
    assert_eq!(srv_rx.session_id(), session_id);
    assert_eq!(cli_tx.peer_slot(), slot);
    assert_eq!(srv_tx.peer_slot(), slot);

    Ok((server_id, client_pinned, cli_tx, cli_rx, srv_tx, srv_rx))
}

#[test]
fn magic_detection_and_hard_fail_closed_v2_rejection() {
    assert!(!is_dhv2_packet(&[]));
    assert!(!is_dhv2_packet(&DHV2_MAGIC[..7]));
    assert!(is_dhv2_packet(&DHV2_MAGIC));

    // Legacy v2 plaintext packet is STILL recognized by `is_dhv2_packet` (never leaks to UE4),
    // but MUST be rejected by `decode_outer_header` with `UnsupportedVersion(2)`!
    let mut legacy_v2: [u8; 22] = [0u8; 22];
    legacy_v2[..8].copy_from_slice(&DHV2_MAGIC);
    legacy_v2[OFFSET_VERSION] = 2;
    legacy_v2[OFFSET_PKT_KIND] = 1;
    assert!(is_dhv2_packet(&legacy_v2));
    assert_eq!(
        decode_outer_header(&legacy_v2),
        Err(ProtoError::UnsupportedVersion(2))
    );

    // Oversized packet rejected
    let mut huge: Vec<u8> = vec![0u8; MAX_PACKET_SIZE + 1];
    huge[..8].copy_from_slice(&DHV2_MAGIC);
    huge[OFFSET_VERSION] = DHV3_VERSION;
    assert_eq!(decode_outer_header(&huge), Err(ProtoError::PacketTooLarge));

    // Truncated packet rejected
    assert_eq!(
        decode_outer_header(&DHV2_MAGIC[..8]),
        Err(ProtoError::Truncated)
    );

    // Unknown packet kind rejected
    let mut bad_kind: [u8; DHV3_COMMON_HEADER_LEN] = [0u8; DHV3_COMMON_HEADER_LEN];
    bad_kind[..8].copy_from_slice(&DHV2_MAGIC);
    bad_kind[OFFSET_VERSION] = DHV3_VERSION;
    bad_kind[OFFSET_PKT_KIND] = 99;
    assert_eq!(
        decode_outer_header(&bad_kind),
        Err(ProtoError::UnknownPacketKind(99))
    );
}

#[test]
fn masked_static_identity_unmasks_and_rejects_corruption() {
    let id: ServerStaticIdentity = ServerStaticIdentity::generate();
    let secret = id.export_secret_bytes_zeroizing();
    let mask: [u8; 32] = [0xA5; 32];
    let mut masked: [u8; 32] = [0u8; 32];
    for i in 0..32 {
        masked[i] = secret[i] ^ mask[i];
    }

    let restored: ServerStaticIdentity =
        ServerStaticIdentity::from_masked_bytes(&masked, &mask, id.public_key()).unwrap();
    assert_eq!(restored.public_key(), id.public_key());

    let mut wrong_pub: [u8; 32] = *id.public_key();
    wrong_pub[0] ^= 0x01;
    assert_eq!(
        ServerStaticIdentity::from_masked_bytes(&masked, &mask, &wrong_pub).unwrap_err(),
        ProtoError::InvalidKeyMaterial
    );
}

#[test]
fn pinned_identity_sha512_verification_and_handshake_uid_secrecy() {
    let server_id: ServerStaticIdentity = ServerStaticIdentity::generate();
    let mut pinned: ClientPinnedIdentity = server_id.to_client_pinned();
    assert_eq!(
        pinned.sha512_fingerprint,
        compute_pubkey_sha512(&pinned.public_key)
    );
    assert_eq!(verify_pinned_identity(&pinned), Ok(()));

    // Flip 1 bit of SHA-512 fingerprint -> refused before network TX!
    pinned.sha512_fingerprint[63] ^= 0x80;
    assert_eq!(
        verify_pinned_identity(&pinned),
        Err(ProtoError::FingerprintMismatch)
    );
    let mut out: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    assert_eq!(
        client_begin_handshake(&pinned, "76561198000000001|eosA", &ZERO_PSK, &mut out).unwrap_err(),
        ProtoError::FingerprintMismatch
    );

    // Valid pinned identity encrypts UID on packet 1 (raw UID bytes must NOT appear on wire!)
    let valid_pinned: ClientPinnedIdentity = server_id.to_client_pinned();
    let uid: &str = "76561198000000001|0002secretuid";
    let (_hs, wire_len): (ClientHandshakeState, usize) =
        client_begin_handshake(&valid_pinned, uid, &ZERO_PSK, &mut out).unwrap();
    let wire: &[u8] = &out[..wire_len];
    assert!(
        !wire.windows(uid.len()).any(|w: &[u8]| w == uid.as_bytes()),
        "UID leaked in plaintext inside HelloInit!"
    );

    // Wrong server private key cannot decrypt HelloInit
    let wrong_server: ServerStaticIdentity = ServerStaticIdentity::generate();
    assert_eq!(
        server_decrypt_hello_init(&wrong_server, &ZERO_PSK, wire).unwrap_err(),
        ProtoError::AuthenticationFailed
    );

    // Low-order all-zero client ephemeral public key rejected cleanly
    let mut low_order: Vec<u8> = wire.to_vec();
    low_order[OFFSET_HS_EPH_PUB..OFFSET_HS_EPH_PUB + 32].fill(0);
    assert_eq!(
        server_decrypt_hello_init(&server_id, &ZERO_PSK, &low_order).unwrap_err(),
        ProtoError::InvalidKeyMaterial
    );

    // Wrong PSK fails immediately on HelloInit
    let other_psk: [u8; 32] = [0x42; 32];
    assert_eq!(
        server_decrypt_hello_init(&server_id, &other_psk, wire).unwrap_err(),
        ProtoError::AuthenticationFailed
    );
}

#[test]
fn handshake_rejects_tampered_hello_ack_without_destroying_state() {
    let server_id: ServerStaticIdentity = ServerStaticIdentity::generate();
    let pinned: ClientPinnedIdentity = server_id.to_client_pinned();
    let match_salt: [u8; 16] = random_bytes_16();
    let session_id: u32 = random_nonzero_session_id();

    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (hs_state, init_len): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "player-1", &ZERO_PSK, &mut init_buf).unwrap();
    let parsed: ParsedHelloInit =
        server_decrypt_hello_init(&server_id, &ZERO_PSK, &init_buf[..init_len]).unwrap();

    let mut ack_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (_stx, _srx, ack_len): (SessionTx, SessionRx, usize) =
        server_finish_handshake(&parsed, &match_salt, &ZERO_PSK, 3, session_id, &mut ack_buf)
            .unwrap();

    // Tampered HelloAck (1 flipped bit in ciphertext or AAD) fails without consuming `hs_state`.
    let mut bad_ack: Vec<u8> = ack_buf[..ack_len].to_vec();
    bad_ack[ack_len - 1] ^= 0x01;
    assert_eq!(
        client_verify_hello_ack(&hs_state, &ZERO_PSK, &bad_ack).unwrap_err(),
        ProtoError::AuthenticationFailed
    );

    // Legitimate HelloAck STILL succeeds immediately afterward!
    let (cli_tx, _cli_rx): (SessionTx, SessionRx) =
        client_verify_hello_ack(&hs_state, &ZERO_PSK, &ack_buf[..ack_len]).unwrap();
    assert_eq!(cli_tx.peer_slot(), 3);
}

#[test]
fn encrypted_round_trip_for_all_dhv3_messages_and_wire_size_budgets() {
    let (_sid, _pinned, cli_tx, mut cli_rx, srv_tx, mut srv_rx) =
        establish_test_session("76561198000000001|eosA", 4).unwrap();

    // 1. VoiceFrame (C->S and S->C) including max 512 B Opus payload
    let opus: Vec<u8> = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x11, 0x22, 0x33];
    let mut wire: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let vf_len: usize = cli_tx
        .encrypt_voice_frame_into(
            &mut wire,
            4,
            FLAG_HAS_FEC | FLAG_END_OF_TALKSPURT,
            42_001,
            0x1234_5678,
            &opus,
        )
        .unwrap();
    assert_eq!(vf_len, VOICE_FRAME_OVERHEAD_LEN + opus.len());
    let outer: Dhv3OuterHeader = decode_outer_header(&wire[..vf_len]).unwrap();
    assert_eq!(outer.version, DHV3_VERSION);
    assert_eq!(outer.kind, PacketKind::Data);
    let data_hdr: Dhv3DataHeader = decode_data_header(&wire[..vf_len]).unwrap();
    assert_eq!(data_hdr.session_id, cli_tx.session_id());
    assert_eq!(data_hdr.counter, 1);

    let dec_vf: Dhv3Message = srv_rx.decrypt_packet(&wire[..vf_len]).unwrap();
    assert_eq!(
        dec_vf,
        Dhv3Message::VoiceFrame {
            peer_slot: 4,
            flags: FLAG_HAS_FEC | FLAG_END_OF_TALKSPURT,
            seq: 42_001,
            timestamp: 0x1234_5678,
            payload: opus,
        }
    );

    // Max 512 B Opus frame stays at exact 562 B (well below 1200 B MTU)
    let max_opus: Vec<u8> = vec![0x5A; MAX_OPUS_PAYLOAD];
    let max_vf_len: usize = srv_tx
        .encrypt_voice_frame_into(&mut wire, 4, FLAG_HAS_FEC, 1, 960, &max_opus)
        .unwrap();
    assert_eq!(max_vf_len, 562);
    assert!(max_vf_len <= MAX_PACKET_SIZE);
    assert_eq!(
        cli_rx.decrypt_packet(&wire[..max_vf_len]).unwrap(),
        Dhv3Message::VoiceFrame {
            peer_slot: 4,
            flags: FLAG_HAS_FEC,
            seq: 1,
            timestamp: 960,
            payload: max_opus,
        }
    );

    // 2. PeerMap (S->C) hides UIDs on the wire
    let entries: Vec<PeerMapEntry> = vec![
        PeerMapEntry {
            peer_slot: 1,
            uid: "76561198000000001|eosA".to_owned(),
        },
        PeerMapEntry {
            peer_slot: 8,
            uid: "76561198000000008|eosH".to_owned(),
        },
    ];
    let map_len: usize = srv_tx.encrypt_peer_map_into(&mut wire, &entries).unwrap();
    assert!(!wire[..map_len]
        .windows(b"76561198000000008".len())
        .any(|w: &[u8]| w == b"76561198000000008"));
    assert_eq!(
        cli_rx.decrypt_packet(&wire[..map_len]).unwrap(),
        Dhv3Message::PeerMap { entries }
    );

    // 3. Keepalive (41 B) & KeepaliveAck (41 B)
    let ka_len: usize = cli_tx.encrypt_keepalive_into(&mut wire, false).unwrap();
    assert_eq!(ka_len, 41);
    assert_eq!(
        srv_rx.decrypt_packet(&wire[..ka_len]).unwrap(),
        Dhv3Message::Keepalive
    );
    let ka_ack_len: usize = srv_tx.encrypt_keepalive_into(&mut wire, true).unwrap();
    assert_eq!(ka_ack_len, 41);
    assert_eq!(
        cli_rx.decrypt_packet(&wire[..ka_ack_len]).unwrap(),
        Dhv3Message::KeepaliveAck
    );

    // 4. Bye (43 B)
    let bye_len: usize = cli_tx.encrypt_bye_into(&mut wire, 4).unwrap();
    assert_eq!(bye_len, 43);
    assert_eq!(
        srv_rx.decrypt_packet(&wire[..bye_len]).unwrap(),
        Dhv3Message::Bye { peer_slot: 4 }
    );
}

#[test]
fn directional_key_isolation_tamper_detection_and_replay_window_hardening() {
    let (_sid, _pinned, cli_tx, mut cli_rx, _srv_tx, mut srv_rx) =
        establish_test_session("peer-security", 2).unwrap();

    // Client-encrypted packet MUST NOT decrypt on client's own `cli_rx` (distinct k_c2s vs k_s2c + dir byte)
    let p1: Vec<u8> = cli_tx.encrypt_message(&Dhv3Message::Keepalive).unwrap();
    let p2: Vec<u8> = cli_tx.encrypt_message(&Dhv3Message::Keepalive).unwrap();
    let p3: Vec<u8> = cli_tx.encrypt_message(&Dhv3Message::Keepalive).unwrap();
    assert_eq!(
        cli_rx.decrypt_packet(&p1).unwrap_err(),
        ProtoError::AuthenticationFailed
    );

    // Forged high-counter packet (`u64::MAX - 10`) MUST fail auth AND must NOT advance replay window!
    let mut forged_high: Vec<u8> = p1.clone();
    forged_high[OFFSET_DATA_COUNTER..OFFSET_DATA_COUNTER + 8]
        .copy_from_slice(&(u64::MAX - 10).to_le_bytes());
    assert_eq!(
        srv_rx.decrypt_packet(&forged_high).unwrap_err(),
        ProtoError::AuthenticationFailed
    );
    assert_eq!(srv_rx.highest_counter(), 0);

    // Wrong session_id rejected immediately
    let mut wrong_sid: Vec<u8> = p1.clone();
    wrong_sid[OFFSET_DATA_SESSION_ID] ^= 0xFF;
    assert_eq!(
        srv_rx.decrypt_packet(&wrong_sid).unwrap_err(),
        ProtoError::SessionIdMismatch
    );

    // Tampered ciphertext rejected
    let mut tampered_ct: Vec<u8> = p1.clone();
    tampered_ct[DATA_HEADER_LEN] ^= 0x01;
    assert_eq!(
        srv_rx.decrypt_packet(&tampered_ct).unwrap_err(),
        ProtoError::AuthenticationFailed
    );

    // Out-of-order delivery (`p3`, `p1`, `p2`) succeeds within 64-packet window
    assert_eq!(srv_rx.decrypt_packet(&p3), Ok(Dhv3Message::Keepalive));
    assert_eq!(srv_rx.decrypt_packet(&p1), Ok(Dhv3Message::Keepalive));
    assert_eq!(srv_rx.decrypt_packet(&p2), Ok(Dhv3Message::Keepalive));

    // Exact replay of `p2` MUST be rejected
    assert_eq!(
        srv_rx.decrypt_packet(&p2).unwrap_err(),
        ProtoError::ReplayRejected
    );

    // Advance window by 65 packets -> counter 1..=3 fall outside 64-pkt window and are rejected
    let mut pkt_68: Vec<u8> = Vec::new();
    for _ in 0..65 {
        pkt_68 = cli_tx.encrypt_message(&Dhv3Message::Keepalive).unwrap();
    }
    assert_eq!(srv_rx.decrypt_packet(&pkt_68), Ok(Dhv3Message::Keepalive));
    assert_eq!(srv_rx.highest_counter(), 68);
    assert_eq!(
        srv_rx.decrypt_packet(&p1).unwrap_err(),
        ProtoError::ReplayRejected
    );
}

#[test]
fn replay_window_unit_boundaries_and_nonce_uniqueness() {
    let mut rw: ReplayWindow = ReplayWindow::new();
    assert!(!rw.is_acceptable(0));
    assert!(rw.is_acceptable(1));
    rw.accept(100);
    assert!(!rw.is_acceptable(100));
    assert!(rw.is_acceptable(37)); // 100 - 37 = 63 (in window)
    assert!(!rw.is_acceptable(36)); // 100 - 36 = 64 (outside 64-bit window)
    rw.accept(37);
    assert!(!rw.is_acceptable(37));

    // Direction byte separates nonces even for identical session_id & counter
    let n_c2s: [u8; 12] = build_aead_nonce(PacketDirection::ClientToServer, 0x1122_3344, 7);
    let n_s2c: [u8; 12] = build_aead_nonce(PacketDirection::ServerToClient, 0x1122_3344, 7);
    assert_ne!(n_c2s, n_s2c);
}

#[test]
fn rejects_oversized_opus_uid_and_peer_map_limits() {
    let (_sid, _pinned, cli_tx, _cli_rx, srv_tx, _srv_rx) =
        establish_test_session("limits-peer", 1).unwrap();

    let big_opus: Vec<u8> = vec![0x55; MAX_OPUS_PAYLOAD + 1];
    let mut out: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    assert_eq!(
        cli_tx.encrypt_voice_frame_into(&mut out, 1, 0, 1, 0, &big_opus),
        Err(ProtoError::OpusPayloadTooLarge(MAX_OPUS_PAYLOAD + 1))
    );

    let too_many: Vec<PeerMapEntry> = (0..=MAX_PEERS)
        .map(|i: usize| PeerMapEntry {
            peer_slot: 1,
            uid: format!("u{i}"),
        })
        .collect();
    assert_eq!(
        srv_tx.encrypt_peer_map_into(&mut out, &too_many),
        Err(ProtoError::TooManyPeers(MAX_PEERS + 1))
    );

    // Invalid slot in PeerMap
    assert_eq!(
        srv_tx.encrypt_peer_map_into(
            &mut out,
            &[PeerMapEntry {
                peer_slot: MAX_PEER_SLOT + 1,
                uid: "ok".to_owned(),
            }]
        ),
        Err(ProtoError::InvalidPeerSlot(MAX_PEER_SLOT + 1))
    );

    // Oversized UID in HelloInit
    let id: ServerStaticIdentity = ServerStaticIdentity::generate();
    let pinned: ClientPinnedIdentity = id.to_client_pinned();
    let long_uid: String = "x".repeat(MAX_UID_LEN + 1);
    assert_eq!(
        client_begin_handshake(&pinned, &long_uid, &ZERO_PSK, &mut out).unwrap_err(),
        ProtoError::InvalidUid
    );
}
