//! Comprehensive unit and security tests for the `DHV3` encrypted server voice relay state machine.

use dh_voice_proto::consts::{
    DHV2_MAGIC, FLAG_HAS_FEC, MAX_PACKET_SIZE, OFFSET_PKT_KIND, OFFSET_VERSION, ZERO_PSK,
};
use dh_voice_proto::{
    client_begin_handshake, client_verify_hello_ack, compute_pubkey_sha512, ClientHandshakeState,
    ClientPinnedIdentity, Dhv3Message, PeerMapEntry, ProtoError, ServerStaticIdentity, SessionRx,
    SessionTx,
};
use dh_voice_server::consts::identity::{
    SERVER_STATIC_PUBLIC_KEY, SERVER_STATIC_SECRET_MASK, SERVER_STATIC_SECRET_MASKED,
};
use dh_voice_server::consts::patch::{
    ADDR_FAMILY_INET, ADDR_FAMILY_INET6, SOCKADDR_IN6_LEN, SOCKADDR_IN_LEN,
};
use dh_voice_server::consts::relay::{
    GAME_PEER_AUTH_TTL_MS, GLOBAL_RELAY_BURST_PACKETS, HELLO_BURST_PACKETS,
    MAX_AUTHORIZED_GAME_PEERS, MAX_SERVER_UID_LEN, MAX_SERVER_VOICE_PAYLOAD, MAX_VOICE_PEERS,
    VOICE_BURST_PACKETS, VOICE_PEER_TIMEOUT_MS,
};
use dh_voice_server::{
    is_valid_server_uid, OutboundControlPacket, PeerEndpoint, PeerKey, RelayDispatch, RelayEngine,
};

fn v4(last_octet: u8, port: u16) -> PeerEndpoint {
    PeerEndpoint::V4 {
        addr: [127, 0, 0, last_octet],
        port,
    }
}

/// Builds a pinned client identity matching `engine`'s static server public key.
fn pinned_for(engine: &RelayEngine) -> ClientPinnedIdentity {
    let pub_key: [u8; 32] = *engine.server_public_key();
    ClientPinnedIdentity {
        public_key: pub_key,
        sha512_fingerprint: compute_pubkey_sha512(&pub_key),
    }
}

/// Performs a full `HelloInit -> HelloAck -> Keepalive` promotion handshake for `peer`,
/// returning `(client_tx, client_rx, promotion_control_packets)`.
fn handshake_and_promote(
    engine: &mut RelayEngine,
    sock: usize,
    peer: PeerEndpoint,
    uid: &str,
    now_ms: u64,
) -> Result<(SessionTx, SessionRx, Vec<OutboundControlPacket>), &'static str> {
    let pinned: ClientPinnedIdentity = pinned_for(engine);
    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (hs_state, init_len): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, uid, &ZERO_PSK, &mut init_buf)
            .map_err(|_e: ProtoError| "client_begin_handshake failed")?;

    let disp_init: RelayDispatch =
        engine.handle_dhv2_packet(sock, peer, &mut init_buf[..init_len], now_ms);
    let RelayDispatch::SendControl(ack_pkts) = disp_init else {
        return Err("expected SendControl HelloAck");
    };
    let ack_pkt: &OutboundControlPacket = ack_pkts.first().ok_or("missing HelloAck packet")?;
    if ack_pkt.target != peer {
        return Err("HelloAck sent to wrong target");
    }

    let (cli_tx, cli_rx): (SessionTx, SessionRx) =
        client_verify_hello_ack(&hs_state, &ZERO_PSK, &ack_pkt.payload)
            .map_err(|_e: ProtoError| "client_verify_hello_ack failed")?;
    drop(hs_state);

    let mut ka_pkt: Vec<u8> = cli_tx
        .encrypt_message(&Dhv3Message::Keepalive)
        .map_err(|_e: ProtoError| "encrypt keepalive failed")?;
    let disp_ka: RelayDispatch = engine.handle_dhv2_packet(sock, peer, &mut ka_pkt, now_ms + 1);
    let RelayDispatch::SendControl(ka_pkts) = disp_ka else {
        return Err("expected SendControl on promotion Keepalive");
    };
    Ok((cli_tx, cli_rx, ka_pkts))
}

#[test]
fn embedded_server_identity_unmasks_and_matches_public_key() {
    let unmasked: ServerStaticIdentity = ServerStaticIdentity::from_masked_bytes(
        &SERVER_STATIC_SECRET_MASKED,
        &SERVER_STATIC_SECRET_MASK,
        &SERVER_STATIC_PUBLIC_KEY,
    )
    .expect("build-embedded server identity must unmask cleanly");
    assert_eq!(unmasked.public_key(), &SERVER_STATIC_PUBLIC_KEY);

    let engine: RelayEngine = RelayEngine::new();
    assert_eq!(engine.server_public_key(), &SERVER_STATIC_PUBLIC_KEY);
}

#[test]
fn sockaddr_v4_and_v6_round_trip() {
    let ep4: PeerEndpoint = v4(1, 51_234);
    let (raw4, len4): ([u8; 28], i32) = ep4.to_sockaddr_bytes();
    assert_eq!(len4, SOCKADDR_IN_LEN);
    assert_eq!(u16::from_ne_bytes([raw4[0], raw4[1]]), ADDR_FAMILY_INET);
    assert_eq!(PeerEndpoint::from_sockaddr_bytes(&raw4), Some(ep4));

    let ep6: PeerEndpoint = PeerEndpoint::V6 {
        addr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 127, 0, 0, 1],
        port: 54_321,
        flowinfo: [1, 2, 3, 4],
        scope_id: [5, 6, 7, 8],
    };
    let (raw6, len6): ([u8; 28], i32) = ep6.to_sockaddr_bytes();
    assert_eq!(len6, SOCKADDR_IN6_LEN);
    assert_eq!(u16::from_ne_bytes([raw6[0], raw6[1]]), ADDR_FAMILY_INET6);
    assert_eq!(PeerEndpoint::from_sockaddr_bytes(&raw6), Some(ep6));

    let mut bad_port: [u8; 28] = raw4;
    bad_port[2] = 0;
    bad_port[3] = 0;
    assert_eq!(PeerEndpoint::from_sockaddr_bytes(&bad_port), None);

    let mut bad_family: [u8; 28] = [0u8; 28];
    bad_family[0..2].copy_from_slice(&99u16.to_ne_bytes());
    assert_eq!(PeerEndpoint::from_sockaddr_bytes(&bad_family), None);
}

#[test]
fn rejects_unauthenticated_expired_and_legacy_v2_plaintext_packets() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 1001;
    let peer_a: PeerEndpoint = v4(1, 40_001);
    let pinned: ClientPinnedIdentity = pinned_for(&engine);

    // Before post-handshake UE4 authorization: HelloInit must be dropped (0x amplification).
    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (_hs, init_len): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "76561198000000001|eosA", &ZERO_PSK, &mut init_buf)
            .unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, peer_a, &mut init_buf[..init_len], 1_000),
        RelayDispatch::Drop
    );
    assert_eq!(engine.active_voice_peer_count(sock), 0);

    // Record post-handshake UE4 packet at t=1_000.
    engine.record_authenticated_peer(sock, peer_a, 1_000);

    // Legacy v2 plaintext packet MUST be hard-rejected even from an authorized game peer!
    let mut legacy_v2: [u8; 26] = [0u8; 26];
    legacy_v2[..8].copy_from_slice(&DHV2_MAGIC);
    legacy_v2[OFFSET_VERSION] = 2;
    legacy_v2[OFFSET_PKT_KIND] = 1;
    assert_eq!(
        engine.handle_dhv2_packet(sock, peer_a, &mut legacy_v2, 1_005),
        RelayDispatch::Drop
    );

    // Within 30s TTL: encrypted DHV3 handshake succeeds.
    let (cli_tx, _cli_rx, _pkts): (SessionTx, SessionRx, Vec<OutboundControlPacket>) =
        handshake_and_promote(
            &mut engine,
            sock,
            peer_a,
            "76561198000000001|eosA",
            1_000 + GAME_PEER_AUTH_TTL_MS - 5,
        )
        .unwrap();
    assert_eq!(engine.active_voice_peer_count(sock), 1);

    // After 30s TTL without fresh authenticated UE4 packet: encrypted VoiceFrame is rejected.
    let mut vf: Vec<u8> = cli_tx
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: 0,
            seq: 1,
            timestamp: 960,
            payload: vec![1, 2, 3],
        })
        .unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, peer_a, &mut vf, 1_000 + GAME_PEER_AUTH_TTL_MS + 1),
        RelayDispatch::Drop
    );
}

#[test]
fn full_two_peer_encrypted_lifecycle_authoritative_slot_and_replay_rejection() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 2002;
    let peer_a: PeerEndpoint = v4(1, 50_001);
    let peer_b: PeerEndpoint = v4(1, 50_002);

    engine.record_authenticated_peer(sock, peer_a, 1_000);
    engine.record_authenticated_peer(sock, peer_b, 1_000);

    // Peer A handshakes & promotes -> receives KeepaliveAck + PeerMap([(1, A)]).
    let (tx_a, mut rx_a, pkts_a): (SessionTx, SessionRx, Vec<OutboundControlPacket>) =
        handshake_and_promote(&mut engine, sock, peer_a, "76561198000000001|eosA", 1_100).unwrap();
    assert_eq!(tx_a.peer_slot(), 1);
    assert_eq!(pkts_a.len(), 2);
    assert_eq!(
        rx_a.decrypt_packet(&pkts_a[0].payload).unwrap(),
        Dhv3Message::KeepaliveAck
    );
    assert_eq!(
        rx_a.decrypt_packet(&pkts_a[1].payload).unwrap(),
        Dhv3Message::PeerMap {
            entries: vec![PeerMapEntry {
                peer_slot: 1,
                uid: "76561198000000001|eosA".to_owned(),
            }]
        }
    );

    // Peer B handshakes & promotes -> B gets KeepaliveAck + PeerMap, AND A gets encrypted PeerMap under A's key!
    let (tx_b, mut rx_b, pkts_b): (SessionTx, SessionRx, Vec<OutboundControlPacket>) =
        handshake_and_promote(&mut engine, sock, peer_b, "76561198000000002|eosB", 1_200).unwrap();
    assert_eq!(tx_b.peer_slot(), 2);
    assert_eq!(pkts_b.len(), 3);
    assert_eq!(
        rx_b.decrypt_packet(&pkts_b[0].payload).unwrap(),
        Dhv3Message::KeepaliveAck
    );

    let expected_map: Dhv3Message = Dhv3Message::PeerMap {
        entries: vec![
            PeerMapEntry {
                peer_slot: 1,
                uid: "76561198000000001|eosA".to_owned(),
            },
            PeerMapEntry {
                peer_slot: 2,
                uid: "76561198000000002|eosB".to_owned(),
            },
        ],
    };
    for pkt in &pkts_b[1..] {
        if pkt.target == peer_a {
            assert_eq!(rx_a.decrypt_packet(&pkt.payload).unwrap(), expected_map);
        } else if pkt.target == peer_b {
            assert_eq!(rx_b.decrypt_packet(&pkt.payload).unwrap(), expected_map);
        } else {
            panic!("unexpected PeerMap target");
        }
    }

    // Peer A sends VoiceFrame with SPOOFED peer_slot = 63 -> server decrypts, overwrites to 1,
    // and re-encrypts ONLY to Peer B under Peer B's independent `k_s2c`!
    let opus: Vec<u8> = vec![0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
    let mut voice_pkt: Vec<u8> = tx_a
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 63,
            flags: FLAG_HAS_FEC,
            seq: 42,
            timestamp: 960,
            payload: opus.clone(),
        })
        .unwrap();
    let voice_replay_copy: Vec<u8> = voice_pkt.clone();
    let disp_voice: RelayDispatch = engine.handle_dhv2_packet(sock, peer_a, &mut voice_pkt, 3_500);
    let RelayDispatch::RelayVoice {
        voice_packets,
        control_packets,
    } = disp_voice
    else {
        panic!("expected RelayVoice");
    };
    assert_eq!(voice_packets.len(), 1);
    assert_eq!(voice_packets[0].target, peer_b);
    assert_eq!(control_packets, Vec::<OutboundControlPacket>::new());
    // Peer A cannot decrypt Peer B's relayed ciphertext (distinct session key)!
    assert!(rx_a.decrypt_packet(&voice_packets[0].payload).is_err());
    // Peer B decrypts cleanly and sees authoritative `peer_slot == 1`!
    assert_eq!(
        rx_b.decrypt_packet(&voice_packets[0].payload).unwrap(),
        Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: FLAG_HAS_FEC,
            seq: 42,
            timestamp: 960,
            payload: opus,
        }
    );

    // Exact replay of Peer A's VoiceFrame MUST be dropped by server's replay window!
    let mut replay_buf: Vec<u8> = voice_replay_copy;
    assert_eq!(
        engine.handle_dhv2_packet(sock, peer_a, &mut replay_buf, 3_510),
        RelayDispatch::Drop
    );

    // Make-before-break defense: replaying an unconfirmed HelloInit for Peer A MUST NOT disrupt
    // Peer A's active encrypted voice session!
    let pinned: ClientPinnedIdentity = pinned_for(&engine);
    let mut spoof_init: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (_spoof_hs, spoof_len): (ClientHandshakeState, usize) = client_begin_handshake(
        &pinned,
        "76561198000000001|eosA",
        &ZERO_PSK,
        &mut spoof_init,
    )
    .unwrap();
    let _ack_disp: RelayDispatch =
        engine.handle_dhv2_packet(sock, peer_a, &mut spoof_init[..spoof_len], 3_600);
    assert_eq!(engine.pending_session_count(sock), 1);

    // Peer A's existing session continues working seamlessly!
    let mut next_voice: Vec<u8> = tx_a
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: 0,
            seq: 43,
            timestamp: 1920,
            payload: vec![1, 2, 3, 4],
        })
        .unwrap();
    assert!(matches!(
        engine.handle_dhv2_packet(sock, peer_a, &mut next_voice, 3_620),
        RelayDispatch::RelayVoice { .. }
    ));

    // Peer B sends encrypted Bye -> removed immediately, Peer A gets updated encrypted PeerMap([1]).
    let mut bye_b: Vec<u8> = tx_b
        .encrypt_message(&Dhv3Message::Bye { peer_slot: 2 })
        .unwrap();
    let disp_bye: RelayDispatch = engine.handle_dhv2_packet(sock, peer_b, &mut bye_b, 4_000);
    let RelayDispatch::SendControl(pkts_bye) = disp_bye else {
        panic!("expected PeerMap broadcast after Bye");
    };
    assert_eq!(pkts_bye.len(), 1);
    assert_eq!(pkts_bye[0].target, peer_a);
    assert_eq!(
        rx_a.decrypt_packet(&pkts_bye[0].payload).unwrap(),
        Dhv3Message::PeerMap {
            entries: vec![PeerMapEntry {
                peer_slot: 1,
                uid: "76561198000000001|eosA".to_owned(),
            }]
        }
    );
    assert_eq!(engine.active_voice_peer_count(sock), 1);
}

#[test]
fn stale_peer_cleanup_and_uid_reconnect_reuse_slot() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 3003;
    let peer_a: PeerEndpoint = v4(1, 51_001);
    let peer_b: PeerEndpoint = v4(1, 51_002);

    engine.record_authenticated_peer(sock, peer_a, 1_000);
    engine.record_authenticated_peer(sock, peer_b, 1_000);

    let (tx_a, mut rx_a, _pa): (SessionTx, SessionRx, Vec<OutboundControlPacket>) =
        handshake_and_promote(&mut engine, sock, peer_a, "uid-alpha", 1_000).unwrap();
    let (_tx_b, _rx_b, _pb): (SessionTx, SessionRx, Vec<OutboundControlPacket>) =
        handshake_and_promote(&mut engine, sock, peer_b, "uid-beta", 1_000).unwrap();
    assert_eq!(engine.active_voice_peer_count(sock), 2);

    // Keep Peer A alive mid-window at t=9_000 while Peer B stays silent.
    let mut mid_ka_a: Vec<u8> = tx_a.encrypt_message(&Dhv3Message::Keepalive).unwrap();
    let mid_disp: RelayDispatch = engine.handle_dhv2_packet(sock, peer_a, &mut mid_ka_a, 9_000);
    let RelayDispatch::SendControl(mid_pkts) = mid_disp else {
        panic!("expected KeepaliveAck for Peer A mid-window");
    };
    assert_eq!(
        rx_a.decrypt_packet(&mid_pkts[0].payload).unwrap(),
        Dhv3Message::KeepaliveAck
    );

    // Advance beyond VOICE_PEER_TIMEOUT_MS so Peer B times out while Peer A remains active.
    let t_late: u64 = 1_000 + VOICE_PEER_TIMEOUT_MS + 1_500;
    engine.record_authenticated_peer(sock, peer_a, t_late);
    let mut ka_a: Vec<u8> = tx_a.encrypt_message(&Dhv3Message::Keepalive).unwrap();
    let disp: RelayDispatch = engine.handle_dhv2_packet(sock, peer_a, &mut ka_a, t_late);
    let RelayDispatch::SendControl(pkts) = disp else {
        panic!("expected SendControl after stale eviction");
    };
    assert_eq!(engine.active_voice_peer_count(sock), 1);
    assert_eq!(pkts.len(), 2);
    // Drain earlier PeerMap counter shift by checking KeepaliveAck + PeerMap:
    let first_msg: Dhv3Message = rx_a.decrypt_packet(&pkts[0].payload).unwrap();
    let second_msg: Dhv3Message = rx_a.decrypt_packet(&pkts[1].payload).unwrap();
    assert_eq!(first_msg, Dhv3Message::KeepaliveAck);
    assert_eq!(
        second_msg,
        Dhv3Message::PeerMap {
            entries: vec![PeerMapEntry {
                peer_slot: 1,
                uid: "uid-alpha".to_owned(),
            }]
        }
    );

    // Peer A reconnects from a new UDP port with the SAME UID -> reuses slot 1 cleanly on promotion.
    let peer_a_new: PeerEndpoint = v4(1, 59_999);
    engine.record_authenticated_peer(sock, peer_a_new, t_late + 100);
    let (tx_a_new, _rx_a_new, _pkts_new): (SessionTx, SessionRx, Vec<OutboundControlPacket>) =
        handshake_and_promote(&mut engine, sock, peer_a_new, "uid-alpha", t_late + 100).unwrap();
    assert_eq!(engine.active_voice_peer_count(sock), 1);
    assert_eq!(tx_a_new.peer_slot(), 1);
}

#[test]
fn authorized_game_peer_table_caps_at_64_with_lru_eviction() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 4004;

    for idx in 0u16..70u16 {
        let ep: PeerEndpoint = v4(1, 30_000 + idx);
        engine.record_authenticated_peer(sock, ep, 1_000 + u64::from(idx) * 10);
    }

    let state = engine.sockets.get(&sock).unwrap();
    assert_eq!(state.authorized_game_peers.len(), MAX_AUTHORIZED_GAME_PEERS);

    let pinned: ClientPinnedIdentity = pinned_for(&engine);
    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (_hs, len): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "probe", &ZERO_PSK, &mut init_buf).unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, v4(1, 30_000), &mut init_buf[..len], 2_000),
        RelayDispatch::Drop
    );
    assert!(matches!(
        engine.handle_dhv2_packet(sock, v4(1, 30_069), &mut init_buf[..len], 2_000),
        RelayDispatch::SendControl(_)
    ));
}

#[test]
fn socket_close_clears_only_target_socket_state() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock_a: usize = 5001;
    let sock_b: usize = 5002;
    let ep: PeerEndpoint = v4(1, 55_000);

    engine.record_authenticated_peer(sock_a, ep, 1_000);
    engine.record_authenticated_peer(sock_b, ep, 1_000);
    let _r1 = handshake_and_promote(&mut engine, sock_a, ep, "peer-1", 1_000).unwrap();
    let _r2 = handshake_and_promote(&mut engine, sock_b, ep, "peer-2", 1_000).unwrap();

    assert_eq!(engine.active_voice_peer_count(sock_a), 1);
    assert_eq!(engine.active_voice_peer_count(sock_b), 1);

    engine.on_socket_closed(sock_a);
    assert_eq!(engine.active_voice_peer_count(sock_a), 0);
    assert_eq!(engine.active_voice_peer_count(sock_b), 1);
}

#[test]
fn voice_frame_rate_limiter_enforces_100pps_and_burst_30() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 6001;
    let peer_a: PeerEndpoint = v4(1, 56_001);
    let peer_b: PeerEndpoint = v4(1, 56_002);

    engine.record_authenticated_peer(sock, peer_a, 1_000);
    engine.record_authenticated_peer(sock, peer_b, 1_000);
    let (tx_a, _rx_a, _pa) =
        handshake_and_promote(&mut engine, sock, peer_a, "talker-a", 1_000).unwrap();
    let (_tx_b, _rx_b, _pb) =
        handshake_and_promote(&mut engine, sock, peer_b, "listener-b", 1_000).unwrap();

    // Instant burst of 30 frames at t=1_001 must pass; 31st at same t must drop.
    for seq in 0u16..u16::try_from(VOICE_BURST_PACKETS).unwrap() {
        let mut pkt: Vec<u8> = tx_a
            .encrypt_message(&Dhv3Message::VoiceFrame {
                peer_slot: 1,
                flags: 0,
                seq,
                timestamp: u32::from(seq) * 960,
                payload: vec![1, 2, 3],
            })
            .unwrap();
        assert!(matches!(
            engine.handle_dhv2_packet(sock, peer_a, &mut pkt, 1_001),
            RelayDispatch::RelayVoice { .. }
        ));
    }
    let mut burst_overflow: Vec<u8> = tx_a
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: 0,
            seq: 99,
            timestamp: 0,
            payload: vec![1, 2, 3],
        })
        .unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, peer_a, &mut burst_overflow, 1_001),
        RelayDispatch::Drop
    );

    // Over the next 1000ms, sending 200 frames (200 pps flood) must relay AT MOST 100 frames.
    let mut relayed_flood: usize = 0;
    for idx in 1u64..=200u64 {
        let ts: u64 = 1_001 + idx * 5;
        let mut pkt: Vec<u8> = tx_a
            .encrypt_message(&Dhv3Message::VoiceFrame {
                peer_slot: 1,
                flags: 0,
                seq: u16::try_from(idx).unwrap(),
                timestamp: 0,
                payload: vec![9, 8, 7],
            })
            .unwrap();
        if matches!(
            engine.handle_dhv2_packet(sock, peer_a, &mut pkt, ts),
            RelayDispatch::RelayVoice { .. }
        ) {
            relayed_flood += 1;
        }
    }
    assert_eq!(relayed_flood, 100);

    // Normal 50 pps (every 20ms) after bucket recovers must pass 100% of frames.
    let mut relayed_normal: usize = 0;
    for idx in 0u64..50u64 {
        let ts: u64 = 4_000 + idx * 20;
        let mut pkt: Vec<u8> = tx_a
            .encrypt_message(&Dhv3Message::VoiceFrame {
                peer_slot: 1,
                flags: 0,
                seq: u16::try_from(idx).unwrap(),
                timestamp: 0,
                payload: vec![4, 5, 6],
            })
            .unwrap();
        if matches!(
            engine.handle_dhv2_packet(sock, peer_a, &mut pkt, ts),
            RelayDispatch::RelayVoice { .. }
        ) {
            relayed_normal += 1;
        }
    }
    assert_eq!(relayed_normal, 50);
}

#[test]
fn hello_rate_limiter_enforces_1pps_burst_2_even_across_bye_cycling() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 6002;
    let peer_a: PeerEndpoint = v4(1, 56_101);
    engine.record_authenticated_peer(sock, peer_a, 1_000);
    let pinned: ClientPinnedIdentity = pinned_for(&engine);

    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let mut last_tx: Option<SessionTx> = None;

    // First 2 HelloInits (burst = 2) at t=1_000 succeed.
    for _idx in 0..HELLO_BURST_PACKETS {
        let (hs, len): (ClientHandshakeState, usize) =
            client_begin_handshake(&pinned, "uid-hello-test", &ZERO_PSK, &mut init_buf).unwrap();
        let disp: RelayDispatch =
            engine.handle_dhv2_packet(sock, peer_a, &mut init_buf[..len], 1_000);
        let RelayDispatch::SendControl(pkts) = disp else {
            panic!("expected SendControl HelloAck");
        };
        let (tx, _rx): (SessionTx, SessionRx) =
            client_verify_hello_ack(&hs, &ZERO_PSK, &pkts[0].payload).unwrap();
        last_tx = Some(tx);
    }

    // 3rd HelloInit at t=1_000 must be dropped.
    let (_hs3, len3): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "uid-hello-test", &ZERO_PSK, &mut init_buf).unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, peer_a, &mut init_buf[..len3], 1_000),
        RelayDispatch::Drop
    );

    // Sending Bye and immediately sending HelloInit at t=1_200 must STILL be rate-limited!
    let mut bye: Vec<u8> = last_tx
        .unwrap()
        .encrypt_message(&Dhv3Message::Bye { peer_slot: 1 })
        .unwrap();
    let _bye_res: RelayDispatch = engine.handle_dhv2_packet(sock, peer_a, &mut bye, 1_200);
    let (_hs4, len4): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "uid-hello-test", &ZERO_PSK, &mut init_buf).unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, peer_a, &mut init_buf[..len4], 1_200),
        RelayDispatch::Drop
    );

    // After 1 full second (t=2_000), 1 token has refilled -> HelloInit succeeds again.
    let (_hs5, len5): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "uid-hello-test", &ZERO_PSK, &mut init_buf).unwrap();
    assert!(matches!(
        engine.handle_dhv2_packet(sock, peer_a, &mut init_buf[..len5], 2_000),
        RelayDispatch::SendControl(_)
    ));
}

#[test]
fn global_voice_relay_cap_enforces_4000_outbound_pps() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 6003;

    let mut peers: Vec<(PeerEndpoint, SessionTx)> = Vec::with_capacity(MAX_VOICE_PEERS);
    for idx in 0..MAX_VOICE_PEERS {
        let ep: PeerEndpoint = v4(1, 57_000 + u16::try_from(idx).unwrap());
        engine.record_authenticated_peer(sock, ep, 1_000);
        let (tx, _rx, _pkts) =
            handshake_and_promote(&mut engine, sock, ep, &format!("player-{idx}"), 1_000).unwrap();
        peers.push((ep, tx));
    }
    assert_eq!(engine.active_voice_peer_count(sock), MAX_VOICE_PEERS);

    let frames_in_burst: usize = usize::try_from(GLOBAL_RELAY_BURST_PACKETS).unwrap() / 15;
    assert_eq!(frames_in_burst, 26);
    for idx in 0..frames_in_burst {
        let (sender, ref tx): (PeerEndpoint, SessionTx) = peers[idx % MAX_VOICE_PEERS];
        let mut pkt: Vec<u8> = tx
            .encrypt_message(&Dhv3Message::VoiceFrame {
                peer_slot: 1,
                flags: 0,
                seq: u16::try_from(idx).unwrap(),
                timestamp: 0,
                payload: vec![0x11; 32],
            })
            .unwrap();
        let disp: RelayDispatch = engine.handle_dhv2_packet(sock, sender, &mut pkt, 1_001);
        let RelayDispatch::RelayVoice { voice_packets, .. } = disp else {
            panic!("expected global burst frame {idx} to pass");
        };
        assert_eq!(voice_packets.len(), 15);
    }

    let mut overflow_pkt: Vec<u8> = peers[15]
        .1
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: 0,
            seq: 999,
            timestamp: 0,
            payload: vec![0x11; 32],
        })
        .unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, peers[15].0, &mut overflow_pkt, 1_001),
        RelayDispatch::Drop
    );

    // After 10ms at 4000 pps, 40 outbound tokens refill (10 leftover + 40 = 50) -> 3 more frames
    // (45 outbound packets) pass, 4th drops (only 5 left < 15).
    for (idx, (peer_ep, tx)) in peers.iter().enumerate().take(3usize) {
        let mut pkt: Vec<u8> = tx
            .encrypt_message(&Dhv3Message::VoiceFrame {
                peer_slot: 1,
                flags: 0,
                seq: u16::try_from(500 + idx).unwrap(),
                timestamp: 0,
                payload: vec![0x22; 16],
            })
            .unwrap();
        assert!(matches!(
            engine.handle_dhv2_packet(sock, *peer_ep, &mut pkt, 1_011),
            RelayDispatch::RelayVoice { .. }
        ));
    }
    let mut pkt_drop: Vec<u8> = peers[3]
        .1
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: 0,
            seq: 503,
            timestamp: 0,
            payload: vec![0x22; 16],
        })
        .unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, peers[3].0, &mut pkt_drop, 1_011),
        RelayDispatch::Drop
    );
}

#[test]
fn voice_peers_capped_at_16_slots_and_512b_opus_passes() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 6005;
    let mut first_tx: Option<(PeerEndpoint, SessionTx)> = None;

    for idx in 1u16..=u16::try_from(MAX_VOICE_PEERS).unwrap() {
        let ep: PeerEndpoint = v4(1, 58_100 + idx);
        engine.record_authenticated_peer(sock, ep, 1_000);
        let (tx, _rx, _pkts) =
            handshake_and_promote(&mut engine, sock, ep, &format!("slot-{idx}"), 1_000).unwrap();
        assert_eq!(tx.peer_slot(), idx);
        if idx == 1 {
            first_tx = Some((ep, tx));
        }
    }
    assert_eq!(engine.active_voice_peer_count(sock), MAX_VOICE_PEERS);

    // 17th peer must be silently dropped while all 16 slots are active.
    let extra: PeerEndpoint = v4(1, 58_200);
    engine.record_authenticated_peer(sock, extra, 1_000);
    let pinned: ClientPinnedIdentity = pinned_for(&engine);
    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (_hs, len): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "slot-17", &ZERO_PSK, &mut init_buf).unwrap();
    assert_eq!(
        engine.handle_dhv2_packet(sock, extra, &mut init_buf[..len], 1_000),
        RelayDispatch::Drop
    );
    assert_eq!(engine.active_voice_peer_count(sock), MAX_VOICE_PEERS);

    // Max 512 B Opus frame from peer 1 encrypts & fans out cleanly.
    let (ep1, tx1): (PeerEndpoint, SessionTx) = first_tx.unwrap();
    let mut max_vf: Vec<u8> = tx1
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: FLAG_HAS_FEC,
            seq: 1,
            timestamp: 960,
            payload: vec![0x5A; MAX_SERVER_VOICE_PAYLOAD],
        })
        .unwrap();
    assert!(matches!(
        engine.handle_dhv2_packet(sock, ep1, &mut max_vf, 1_100),
        RelayDispatch::RelayVoice { .. }
    ));
}

#[test]
fn strict_hello_uid_validation_allows_only_printable_ascii_up_to_128_bytes() {
    assert!(is_valid_server_uid(
        "76561198000000001|0002abcdef1234567890"
    ));
    assert!(is_valid_server_uid(
        "76561198000000001_+_0002abcdef1234567890abcdef1234567890"
    ));
    assert!(is_valid_server_uid(&"A".repeat(97)));
    assert!(is_valid_server_uid(&"A".repeat(MAX_SERVER_UID_LEN)));

    assert!(!is_valid_server_uid(""));
    assert!(!is_valid_server_uid(&"A".repeat(MAX_SERVER_UID_LEN + 1)));
    assert!(!is_valid_server_uid("has space"));
    assert!(!is_valid_server_uid("has\nnewline"));
    assert!(!is_valid_server_uid("has\x7fdel"));
    assert!(!is_valid_server_uid("非ASCII文字"));

    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 6006;
    let ep: PeerEndpoint = v4(1, 58_300);
    engine.record_authenticated_peer(sock, ep, 1_000);
    let pinned: ClientPinnedIdentity = pinned_for(&engine);
    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];

    for bad_uid in ["bad uid", "bad\tuid", "日本語UID"] {
        let (_hs, len): (ClientHandshakeState, usize) =
            client_begin_handshake(&pinned, bad_uid, &ZERO_PSK, &mut init_buf).unwrap();
        assert_eq!(
            engine.handle_dhv2_packet(sock, ep, &mut init_buf[..len], 1_000),
            RelayDispatch::Drop
        );
    }
    assert_eq!(engine.active_voice_peer_count(sock), 0);

    let long_valid_uid: String = format!("76561198000000001_+_{}", "a".repeat(80));
    let _ok = handshake_and_promote(&mut engine, sock, ep, &long_valid_uid, 1_000).unwrap();
    assert_eq!(engine.active_voice_peer_count(sock), 1);
}

#[test]
fn dual_stack_ipv4_mapped_ipv6_and_flowinfo_match_while_preserving_wire_endpoint() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 6007;

    let host_v4: PeerEndpoint = PeerEndpoint::V4 {
        addr: [198, 51, 100, 10],
        port: 50_001,
    };
    let host_v6_addr: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 198, 51, 100, 10];
    let host_v6_mapped: PeerEndpoint = PeerEndpoint::V6 {
        addr: host_v6_addr,
        port: 50_001,
        flowinfo: [1, 2, 3, 4],
        scope_id: [0, 0, 0, 0],
    };
    let host_v6_flow2: PeerEndpoint = PeerEndpoint::V6 {
        addr: host_v6_addr,
        port: 50_001,
        flowinfo: [7, 7, 7, 7],
        scope_id: [0, 0, 0, 0],
    };

    let crew_v6_mapped: PeerEndpoint = PeerEndpoint::V6 {
        addr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 198, 51, 100, 20],
        port: 50_002,
        flowinfo: [9, 9, 9, 9],
        scope_id: [0, 0, 0, 0],
    };
    let crew_v4: PeerEndpoint = PeerEndpoint::V4 {
        addr: [198, 51, 100, 20],
        port: 50_002,
    };

    assert_eq!(host_v4.canonical_key(), host_v6_mapped.canonical_key());
    assert_eq!(
        host_v6_mapped.canonical_key(),
        host_v6_flow2.canonical_key()
    );
    assert_eq!(crew_v4.canonical_key(), crew_v6_mapped.canonical_key());

    let global_addr: [u8; 16] = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let global_v6: PeerEndpoint = PeerEndpoint::V6 {
        addr: global_addr,
        port: 7777,
        flowinfo: [1, 0, 0, 0],
        scope_id: [2, 0, 0, 0],
    };
    let global_v6_same_scope: PeerEndpoint = PeerEndpoint::V6 {
        addr: global_addr,
        port: 7777,
        flowinfo: [9, 9, 9, 9],
        scope_id: [2, 0, 0, 0],
    };
    let global_v6_diff_scope: PeerEndpoint = PeerEndpoint::V6 {
        addr: global_addr,
        port: 7777,
        flowinfo: [1, 0, 0, 0],
        scope_id: [3, 0, 0, 0],
    };
    assert_eq!(
        global_v6.canonical_key(),
        global_v6_same_scope.canonical_key()
    );
    assert_ne!(
        global_v6.canonical_key(),
        global_v6_diff_scope.canonical_key()
    );
    assert!(matches!(global_v6.canonical_key(), PeerKey::V6 { .. }));

    // Host authorized as AF_INET, handshakes over dual-stack AF_INET6 -> succeeds & preserves AF_INET6!
    engine.record_authenticated_peer(sock, host_v4, 1_000);
    let (tx_host, mut rx_host, _ph) =
        handshake_and_promote(&mut engine, sock, host_v6_mapped, "host-uid", 1_010).unwrap();

    // Crewmate authorized as AF_INET6 mapped, handshakes over AF_INET -> succeeds & preserves AF_INET!
    engine.record_authenticated_peer(sock, crew_v6_mapped, 1_020);
    let (tx_crew, mut rx_crew, _pc) =
        handshake_and_promote(&mut engine, sock, crew_v4, "crew-uid", 1_030).unwrap();

    // Host speaks with changed flowinfo -> relays encrypted frame to Crewmate's AF_INET endpoint.
    let mut host_voice_pkt: Vec<u8> = tx_host
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: FLAG_HAS_FEC,
            seq: 1,
            timestamp: 960,
            payload: vec![1, 2, 3, 4],
        })
        .unwrap();
    let host_voice_disp: RelayDispatch =
        engine.handle_dhv2_packet(sock, host_v6_flow2, &mut host_voice_pkt, 1_050);
    let RelayDispatch::RelayVoice { voice_packets, .. } = host_voice_disp else {
        panic!("expected Host voice frame to relay to Crewmate");
    };
    assert_eq!(voice_packets.len(), 1);
    assert_eq!(voice_packets[0].target, crew_v4);
    assert_eq!(
        rx_crew.decrypt_packet(&voice_packets[0].payload).unwrap(),
        Dhv3Message::VoiceFrame {
            peer_slot: 1,
            flags: FLAG_HAS_FEC,
            seq: 1,
            timestamp: 960,
            payload: vec![1, 2, 3, 4],
        }
    );

    // Crewmate speaks -> relays encrypted frame to Host's latest AF_INET6 endpoint.
    let mut crew_voice_pkt: Vec<u8> = tx_crew
        .encrypt_message(&Dhv3Message::VoiceFrame {
            peer_slot: 2,
            flags: FLAG_HAS_FEC,
            seq: 1,
            timestamp: 960,
            payload: vec![5, 6, 7, 8],
        })
        .unwrap();
    let crew_voice_disp: RelayDispatch =
        engine.handle_dhv2_packet(sock, crew_v4, &mut crew_voice_pkt, 1_070);
    let RelayDispatch::RelayVoice { voice_packets, .. } = crew_voice_disp else {
        panic!("expected Crewmate voice frame to relay to Host");
    };
    assert_eq!(voice_packets.len(), 1);
    assert_eq!(voice_packets[0].target, host_v6_flow2);
    assert_eq!(
        rx_host.decrypt_packet(&voice_packets[0].payload).unwrap(),
        Dhv3Message::VoiceFrame {
            peer_slot: 2,
            flags: FLAG_HAS_FEC,
            seq: 1,
            timestamp: 960,
            payload: vec![5, 6, 7, 8],
        }
    );
}

#[test]
fn authenticated_bye_clears_staged_pending_session_on_same_endpoint() {
    let mut engine: RelayEngine = RelayEngine::new();
    let sock: usize = 6008;
    let peer_a: PeerEndpoint = v4(1, 59_001);
    engine.record_authenticated_peer(sock, peer_a, 1_000);

    let (tx_a, _rx_a, _pkts): (SessionTx, SessionRx, Vec<OutboundControlPacket>) =
        handshake_and_promote(&mut engine, sock, peer_a, "peer-bye-pending", 1_000).unwrap();
    assert_eq!(engine.active_voice_peer_count(sock), 1);
    assert_eq!(engine.pending_session_count(sock), 0);

    // Stage an unconfirmed pending re-handshake for the same endpoint.
    let pinned: ClientPinnedIdentity = pinned_for(&engine);
    let mut init_buf: [u8; MAX_PACKET_SIZE] = [0u8; MAX_PACKET_SIZE];
    let (_hs, init_len): (ClientHandshakeState, usize) =
        client_begin_handshake(&pinned, "peer-bye-pending", &ZERO_PSK, &mut init_buf).unwrap();
    let _ack: RelayDispatch =
        engine.handle_dhv2_packet(sock, peer_a, &mut init_buf[..init_len], 2_500);
    assert_eq!(engine.pending_session_count(sock), 1);

    // Authenticated Bye on the active session must clear BOTH active and pending sessions.
    let mut bye_pkt: Vec<u8> = tx_a
        .encrypt_message(&Dhv3Message::Bye { peer_slot: 1 })
        .unwrap();
    let _disp: RelayDispatch = engine.handle_dhv2_packet(sock, peer_a, &mut bye_pkt, 2_600);
    assert_eq!(engine.active_voice_peer_count(sock), 0);
    assert_eq!(engine.pending_session_count(sock), 0);
}
