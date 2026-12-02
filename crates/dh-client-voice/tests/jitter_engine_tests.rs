use std::ffi::{c_char, c_void};
use std::time::{Duration, Instant};

use dh_voice_client::consts::dsp::OPUS_FRAME_SAMPLES_20MS;
use dh_voice_client::consts::engine::{
    SOCKADDR_AF_INET, SOCKADDR_AF_INET6, SOCKADDR_INET6_LEN, SOCKADDR_INET_LEN,
    SOCKADDR_STORAGE_SIZE,
};
use dh_voice_client::consts::jitter::{
    JITTER_INITIAL_TARGET_FRAMES, JITTER_MAX_BUFFERED_FRAMES, JITTER_MAX_PLAYOUT_FRAMES_PER_TICK,
    JITTER_MAX_PLC_FRAMES, JITTER_MAX_TARGET_FRAMES, JITTER_MIN_TARGET_FRAMES,
};
use dh_voice_client::consts::ue4::{
    OFFSET_FINTERNET_ADDR_BSD_STORAGE, SPEAKER_ACTIVE_WINDOW_MS, SPEAKER_UI_REFRESH_INTERVAL_MS,
};
use dh_voice_client::engine::{
    on_socket_close_observed, on_socket_send_to_observed, set_match_game_socket_ptr,
};
use dh_voice_client::{
    advance_playout_accumulator, advance_playout_accumulator_us, apply_plc_fade_in_place,
    cached_game_endpoint, collect_speaker_ui_notifications, encode_uid_utf16_nul,
    endpoint_fingerprint, parse_sockaddr_storage, plc_fade_gain, seq_diff, DecodedPlayoutFrame,
    GameSocketEndpoint, OpusApiTable, OpusDecoder, OpusEncoder, PlayoutAction, SpeakerEntry,
    SpeakerJitterBuffer, VoiceRxState,
};
use dh_voice_proto::{PeerMapEntry, FLAG_END_OF_TALKSPURT, FLAG_HAS_FEC};

unsafe extern "C" fn mock_get_size(_channels: i32) -> i32 {
    64
}

unsafe extern "C" fn mock_enc_init(_state: *mut c_void, _fs: i32, _ch: i32, _app: i32) -> i32 {
    0
}

unsafe extern "C" fn mock_enc_ctl_set(_state: *mut c_void, _req: i32, _val: i32) -> i32 {
    0
}

unsafe extern "C" fn mock_ctl_void(_state: *mut c_void, _req: i32) -> i32 {
    0
}

unsafe extern "C" fn mock_encode(
    _state: *mut c_void,
    pcm: *const i16,
    _frame_size: i32,
    data: *mut u8,
    max_bytes: i32,
) -> i32 {
    if max_bytes < 4 || pcm.is_null() || data.is_null() {
        return -1;
    }
    // SAFETY: Reading first PCM sample and writing 4 synthetic payload bytes.
    unsafe {
        let first: i16 = *pcm;
        let bytes: [u8; 2] = first.to_le_bytes();
        *data = 0xAB;
        *data.add(1) = 0xCD;
        *data.add(2) = bytes[0];
        *data.add(3) = bytes[1];
    }
    4
}

unsafe extern "C" fn mock_dec_init(_state: *mut c_void, _fs: i32, _ch: i32) -> i32 {
    0
}

unsafe extern "C" fn mock_decode(
    _state: *mut c_void,
    data: *const u8,
    len: i32,
    pcm: *mut i16,
    frame_size: i32,
    decode_fec: i32,
) -> i32 {
    let count: usize = usize::try_from(frame_size).unwrap_or(0);
    let fill_val: i16 = if data.is_null() || len == 0 {
        // PLC marker amplitude (`10_000`) so fade-out attenuation can be asserted precisely.
        10_000
    } else if decode_fec != 0 {
        4_321
    } else if len >= 4 {
        // SAFETY: `data` has at least 4 readable bytes when `len >= 4`.
        unsafe { i16::from_le_bytes([*data.add(2), *data.add(3)]) }
    } else {
        1_000
    };
    // SAFETY: Caller provides `count` writable `i16` samples at `pcm`.
    let out: &mut [i16] = unsafe { std::slice::from_raw_parts_mut(pcm, count) };
    out.fill(fill_val);
    frame_size
}

unsafe extern "C" fn mock_version() -> *const c_char {
    c"mock-libopus-1.1".as_ptr()
}

fn mock_opus_table() -> OpusApiTable {
    OpusApiTable {
        encoder_get_size: mock_get_size,
        encoder_init: mock_enc_init,
        encoder_ctl_set_int: mock_enc_ctl_set,
        encoder_ctl_void: mock_ctl_void,
        encode: mock_encode,
        decoder_get_size: mock_get_size,
        decoder_init: mock_dec_init,
        decoder_ctl_void: mock_ctl_void,
        decode: mock_decode,
        get_version_string: mock_version,
    }
}

#[test]
fn seq_diff_handles_u16_wraparound() {
    assert_eq!(seq_diff(0, 65_535), 1);
    assert_eq!(seq_diff(1, 65_534), 3);
    assert_eq!(seq_diff(65_535, 0), -1);
    assert_eq!(seq_diff(100, 100), 0);
}

#[test]
fn playout_accumulator_caps_burst_at_100ms() {
    let mut accum: u64 = 0;
    assert_eq!(advance_playout_accumulator(&mut accum, 15), 0);
    assert_eq!(accum, 15);
    assert_eq!(advance_playout_accumulator(&mut accum, 10), 1);
    assert_eq!(accum, 5);

    // Huge 600 ms frame hitch must cap at 5 frames (100 ms)
    let mut hitch_accum: u64 = 0;
    assert_eq!(
        advance_playout_accumulator(&mut hitch_accum, 600),
        JITTER_MAX_PLAYOUT_FRAMES_PER_TICK
    );
    assert_eq!(hitch_accum, 0);
}

#[test]
fn playout_accumulator_us_has_zero_clock_drift_at_60fps_and_144fps() {
    // 144 FPS (`6_944 us` per tick) over 10 seconds (`1_440` ticks = `9_999_360 us`) must emit
    // ~500 frames (`50 fps`), fixing the old `-13.6%` truncation bug (`as_millis()` -> 432 frames).
    let mut accum_144: u64 = 0;
    let mut frames_144: usize = 0;
    for _ in 0..1_440 {
        frames_144 += advance_playout_accumulator_us(&mut accum_144, 6_944);
    }
    assert!(
        (499..=500).contains(&frames_144),
        "unexpected 144 FPS playout frames over 10s: {frames_144}"
    );

    // 60 FPS (`16_667 us` per tick) over 10 seconds (`600` ticks = `10_000_200 us`) -> exact 500 frames.
    let mut accum_60: u64 = 0;
    let mut frames_60: usize = 0;
    for _ in 0..600 {
        frames_60 += advance_playout_accumulator_us(&mut accum_60, 16_667);
    }
    assert_eq!(frames_60, 500);
}

#[test]
fn jitter_buffer_reorders_wraps_recovers_fec_and_bounds_plc() {
    let mut jb: SpeakerJitterBuffer = SpeakerJitterBuffer::new();
    assert_eq!(jb.target_frames(), JITTER_INITIAL_TARGET_FRAMES);

    // Push out-of-order across u16 wrap: 65535, 65534, 1, 2 (skipping 0, with FEC on 1)
    jb.push_packet(65_535, FLAG_HAS_FEC, vec![1, 2, 3], 20);
    assert_eq!(jb.pop_playout_action(), PlayoutAction::Silence);
    jb.push_packet(65_534, FLAG_HAS_FEC, vec![4, 5, 6], 40);
    assert_eq!(jb.pop_playout_action(), PlayoutAction::Silence);
    jb.push_packet(1, FLAG_HAS_FEC, vec![7, 8, 9], 60);
    assert_eq!(jb.pop_playout_action(), PlayoutAction::Silence);
    jb.push_packet(2, FLAG_HAS_FEC, vec![10, 11, 12], 80);

    // Now 4 packets buffered -> talkspurt starts at 65534
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFrame {
            payload: vec![4, 5, 6]
        }
    );
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFrame {
            payload: vec![1, 2, 3]
        }
    );
    // Packet 0 is missing, packet 1 has FLAG_HAS_FEC -> 1-packet FEC recovery!
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFec {
            next_payload: vec![7, 8, 9]
        }
    );
    // Next pops play packets 1 and 2 normally
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFrame {
            payload: vec![7, 8, 9]
        }
    );
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFrame {
            payload: vec![10, 11, 12]
        }
    );

    // Missing subsequent packets -> strictly bounded `JITTER_MAX_PLC_FRAMES` (5) PLC frames, then silence!
    for streak in 1..=JITTER_MAX_PLC_FRAMES {
        assert_eq!(
            jb.pop_playout_action(),
            PlayoutAction::Plc {
                loss_streak: streak
            }
        );
    }
    assert_eq!(jb.pop_playout_action(), PlayoutAction::Silence);
    assert!(!jb.is_in_talkspurt());
    assert!(jb.target_frames() <= JITTER_MAX_TARGET_FRAMES);
    assert!(jb.target_frames() >= JITTER_MIN_TARGET_FRAMES);
}

#[test]
fn jitter_buffer_expand_plc_prevents_cascading_late_drops() {
    let mut jb: SpeakerJitterBuffer = SpeakerJitterBuffer::new();
    for seq in 0u16..4u16 {
        jb.push_packet(
            seq,
            FLAG_HAS_FEC,
            vec![u8::try_from(seq).unwrap()],
            u64::from(seq) * 20,
        );
    }
    for seq in 0u16..4u16 {
        assert_eq!(
            jb.pop_playout_action(),
            PlayoutAction::DecodeFrame {
                payload: vec![u8::try_from(seq).unwrap()]
            }
        );
    }

    // Queue runs dry before seq 4 arrives -> expand PLC widens target without advancing `next_seq`.
    let target_before: usize = jb.target_frames();
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::Plc { loss_streak: 1 }
    );
    assert_eq!(jb.target_frames(), target_before + 1);

    // Seq 4 and 5 arrive slightly late -> seq 4 MUST play cleanly instead of being dropped as late!
    jb.push_packet(4, FLAG_HAS_FEC, vec![4], 105);
    jb.push_packet(5, FLAG_HAS_FEC, vec![5], 125);
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFrame { payload: vec![4] }
    );
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFrame { payload: vec![5] }
    );
    assert_eq!(jb.stats().late_or_duplicate_drops, 0);
}

#[test]
fn jitter_buffer_honors_end_of_talkspurt_and_overflow_cap() {
    let mut jb: SpeakerJitterBuffer = SpeakerJitterBuffer::new();
    jb.push_packet(10, 0, vec![0xAA], 10);
    jb.push_packet(11, FLAG_END_OF_TALKSPURT, Vec::new(), 30);

    // End marker allows short talkspurt to start immediately without waiting for target_frames
    assert_eq!(
        jb.pop_playout_action(),
        PlayoutAction::DecodeFrame {
            payload: vec![0xAA]
        }
    );
    assert_eq!(jb.pop_playout_action(), PlayoutAction::Silence);
    assert!(!jb.is_in_talkspurt());

    // Pushing more than JITTER_MAX_BUFFERED_FRAMES enforces hard queue cap
    for seq in 0..25u16 {
        jb.push_packet(
            seq,
            0,
            vec![u8::try_from(seq).unwrap()],
            u64::from(seq) * 20,
        );
    }
    assert_eq!(jb.buffered_len(), JITTER_MAX_BUFFERED_FRAMES);
    assert!(jb.stats().overflow_drops > 0);
}

#[test]
fn parse_sockaddr_storage_validates_ipv4_and_ipv6() {
    let mut v4: [u8; SOCKADDR_STORAGE_SIZE] = [0u8; SOCKADDR_STORAGE_SIZE];
    v4[0..2].copy_from_slice(&SOCKADDR_AF_INET.to_le_bytes());
    v4[2..4].copy_from_slice(&7777u16.to_be_bytes());
    v4[4..8].copy_from_slice(&[127, 0, 0, 1]);
    v4[32] = 0xFF; // trailing garbage must be normalized to 0
    let (norm_v4, len_v4): ([u8; SOCKADDR_STORAGE_SIZE], i32) =
        parse_sockaddr_storage(&v4).expect("valid IPv4 sockaddr");
    assert_eq!(len_v4, SOCKADDR_INET_LEN);
    assert_eq!(norm_v4[32], 0);

    let mut v6: [u8; SOCKADDR_STORAGE_SIZE] = [0u8; SOCKADDR_STORAGE_SIZE];
    v6[0..2].copy_from_slice(&SOCKADDR_AF_INET6.to_le_bytes());
    v6[2..4].copy_from_slice(&7895u16.to_be_bytes());
    let (_norm_v6, len_v6): ([u8; SOCKADDR_STORAGE_SIZE], i32) =
        parse_sockaddr_storage(&v6).expect("valid IPv6 sockaddr");
    assert_eq!(len_v6, SOCKADDR_INET6_LEN);

    // Zero port rejected
    v4[2..4].copy_from_slice(&0u16.to_be_bytes());
    assert!(parse_sockaddr_storage(&v4).is_none());
}

#[test]
fn voice_rx_state_and_mock_opus_deliver_decoded_fec_and_faded_plc() {
    let api: OpusApiTable = mock_opus_table();
    assert_eq!(api.version_string(), "mock-libopus-1.1");

    let mut enc: OpusEncoder = OpusEncoder::new_voice_48k_mono(api).unwrap();
    let mut dec: OpusDecoder = OpusDecoder::new_voice_48k_mono(api).unwrap();
    let mut enc_out: [u8; 64] = [0u8; 64];
    let pcm_in: [i16; OPUS_FRAME_SAMPLES_20MS] = [1234; OPUS_FRAME_SAMPLES_20MS];
    let enc_len: usize = enc.encode_20ms(&pcm_in, &mut enc_out).unwrap();
    assert_eq!(enc_len, 4);

    let mut pcm_out: [i16; OPUS_FRAME_SAMPLES_20MS] = [0; OPUS_FRAME_SAMPLES_20MS];
    let dec_len: usize = dec
        .decode_20ms(Some(&enc_out[..enc_len]), &mut pcm_out, false)
        .unwrap();
    assert_eq!(dec_len, OPUS_FRAME_SAMPLES_20MS);
    assert_eq!(pcm_out[0], 1234);

    // End-to-end VoiceRxState with PeerMap + FEC + PLC fade-out
    let mut rx: VoiceRxState = VoiceRxState::new(Some(api));
    rx.apply_peer_map(&[PeerMapEntry {
        peer_slot: 2,
        uid: "76561198000000001|0002abc".to_string(),
    }]);
    assert_eq!(rx.peer_count(), 1);
    assert_eq!(rx.peer_uid(2), Some("76561198000000001|0002abc"));

    let t0: Instant = Instant::now();
    rx.push_voice_frame(2, FLAG_HAS_FEC, 0, enc_out[..4].to_vec(), t0);
    rx.push_voice_frame(
        2,
        FLAG_HAS_FEC,
        2,
        enc_out[..4].to_vec(),
        t0 + Duration::from_millis(40),
    );
    rx.push_voice_frame(
        2,
        FLAG_HAS_FEC,
        3,
        enc_out[..4].to_vec(),
        t0 + Duration::from_millis(60),
    );
    rx.push_voice_frame(
        2,
        FLAG_HAS_FEC,
        4,
        enc_out[..4].to_vec(),
        t0 + Duration::from_millis(80),
    );

    let mut out_frames: Vec<DecodedPlayoutFrame> = Vec::new();
    // Initialize playout clock at t0.
    rx.drain_playout_frames(t0, &mut out_frames);
    assert!(out_frames.is_empty());

    // First +20 ms step starts talkspurt and primes 2 frames (40 ms cushion): seq 0 + FEC seq 1.
    rx.drain_playout_frames(t0 + Duration::from_millis(20), &mut out_frames);
    assert_eq!(out_frames.len(), 2);
    let expected_uid: Vec<u16> = encode_uid_utf16_nul("76561198000000001|0002abc");
    assert_eq!(out_frames[0].uid_utf16_nul, expected_uid);
    assert_eq!(out_frames[0].pcm_i16[0], 1234);
    assert_eq!(out_frames[1].pcm_i16[0], 4_321); // In-Band FEC recovery for lost seq 1

    // Next +80 ms (4 slots): seq 2, seq 3, seq 4, PLC#1 (gain = 1.0)
    out_frames.clear();
    rx.drain_playout_frames(t0 + Duration::from_millis(100), &mut out_frames);
    assert_eq!(out_frames.len(), 4);
    assert_eq!(out_frames[0].pcm_i16[0], 1234);
    assert_eq!(out_frames[1].pcm_i16[0], 1234);
    assert_eq!(out_frames[2].pcm_i16[0], 1234);
    assert_eq!(out_frames[3].pcm_i16[0], 10_000); // PLC#1 gain = 1.0

    // Next +40 ms -> PLC#2 (0.85 fade) and PLC#3 (0.65 fade)
    out_frames.clear();
    rx.drain_playout_frames(t0 + Duration::from_millis(140), &mut out_frames);
    assert_eq!(out_frames.len(), 2);
    assert!((i32::from(out_frames[0].pcm_i16[0]) - 8_500).abs() <= 5);
    assert!((i32::from(out_frames[1].pcm_i16[0]) - 6_500).abs() <= 5);

    // Direct helper check
    let mut direct_plc: [i16; OPUS_FRAME_SAMPLES_20MS] = [10_000; OPUS_FRAME_SAMPLES_20MS];
    apply_plc_fade_in_place(&mut direct_plc, 3);
    assert!((plc_fade_gain(3) - 0.65).abs() < 1.0e-5);
    assert!((i32::from(direct_plc[0]) - 6_500).abs() <= 5);

    // PeerMap pruning removes vanished slots
    rx.apply_peer_map(&[]);
    assert_eq!(rx.peer_count(), 0);
}

#[test]
fn speaker_ui_notifications_transition_on_refresh_and_off_without_spam() {
    let t0: Instant = Instant::now();
    let uid_raw: Vec<u16> = "76561198000000009|0002def".encode_utf16().collect();
    let uid_nul: Vec<u16> = encode_uid_utf16_nul("76561198000000009|0002def");
    let mut speakers: Vec<SpeakerEntry> = vec![SpeakerEntry {
        id_utf16: uid_raw,
        last_heard: t0,
        energy: 0.75,
        notified_speaking: false,
        last_notify_at: t0,
    }];

    // 1. Instant ON on first active tick
    let on_notifs: Vec<Vec<u16>> = collect_speaker_ui_notifications(&mut speakers, t0);
    assert_eq!(on_notifs, vec![uid_nul.clone()]);
    assert!(speakers[0].notified_speaking);

    // 2. No spam while < SPEAKER_UI_REFRESH_INTERVAL_MS (250 ms)
    let t_early: Instant = t0 + Duration::from_millis(SPEAKER_UI_REFRESH_INTERVAL_MS - 10);
    speakers[0].last_heard = t_early;
    let empty: Vec<Vec<u16>> = Vec::new();
    assert_eq!(
        collect_speaker_ui_notifications(&mut speakers, t_early),
        empty
    );

    // 3. Periodic refresh at >= 250 ms while still actively speaking
    let t_refresh: Instant = t0 + Duration::from_millis(SPEAKER_UI_REFRESH_INTERVAL_MS);
    speakers[0].last_heard = t_refresh;
    let refresh_notifs: Vec<Vec<u16>> = collect_speaker_ui_notifications(&mut speakers, t_refresh);
    assert_eq!(refresh_notifs, vec![uid_nul.clone()]);
    assert!(speakers[0].notified_speaking);

    // 4. Still no spam immediately after refresh
    let t_mid: Instant = t_refresh + Duration::from_millis(100);
    assert_eq!(
        collect_speaker_ui_notifications(&mut speakers, t_mid),
        empty
    );

    // 5. Instant OFF right at >= SPEAKER_ACTIVE_WINDOW_MS (350 ms) since last_heard
    let t_off: Instant = t_refresh + Duration::from_millis(SPEAKER_ACTIVE_WINDOW_MS);
    let off_notifs: Vec<Vec<u16>> = collect_speaker_ui_notifications(&mut speakers, t_off);
    assert_eq!(off_notifs, vec![uid_nul]);
    assert!(!speakers[0].notified_speaking);
    assert_eq!(speakers[0].energy, 0.0);

    // 6. Zero repeated OFF spam on subsequent idle ticks
    let t_later: Instant = t_off + Duration::from_millis(500);
    assert_eq!(
        collect_speaker_ui_notifications(&mut speakers, t_later),
        empty
    );
    assert!(!speakers[0].notified_speaking);
}

#[test]
fn socket_send_to_updates_cached_endpoint_when_destination_changes_on_same_socket_ptr() {
    #[repr(C, align(8))]
    struct FakeInternetAddrBsd {
        vtable_pad: [u8; OFFSET_FINTERNET_ADDR_BSD_STORAGE],
        storage: [u8; SOCKADDR_STORAGE_SIZE],
    }

    let mut addr_a: FakeInternetAddrBsd = FakeInternetAddrBsd {
        vtable_pad: [0u8; OFFSET_FINTERNET_ADDR_BSD_STORAGE],
        storage: [0u8; SOCKADDR_STORAGE_SIZE],
    };
    addr_a.storage[0..2].copy_from_slice(&SOCKADDR_AF_INET.to_le_bytes());
    addr_a.storage[2..4].copy_from_slice(&7777u16.to_be_bytes());
    addr_a.storage[4..8].copy_from_slice(&[203, 0, 113, 10]);

    let mut addr_b: FakeInternetAddrBsd = FakeInternetAddrBsd {
        vtable_pad: [0u8; OFFSET_FINTERNET_ADDR_BSD_STORAGE],
        storage: [0u8; SOCKADDR_STORAGE_SIZE],
    };
    addr_b.storage[0..2].copy_from_slice(&SOCKADDR_AF_INET.to_le_bytes());
    addr_b.storage[2..4].copy_from_slice(&7895u16.to_be_bytes());
    addr_b.storage[4..8].copy_from_slice(&[203, 0, 113, 11]);

    let fake_socket_ptr: usize = 0x0000_0001_2345_0000;
    let fake_raw_sock: usize = 0x4444;
    set_match_game_socket_ptr(fake_socket_ptr);

    // SAFETY: `addr_a` matches `FInternetAddrBSD` layout (`SOCKADDR_STORAGE` at `+0x08`).
    unsafe {
        on_socket_send_to_observed(
            fake_socket_ptr,
            fake_raw_sock,
            (&raw const addr_a).cast::<c_void>(),
        );
    }
    let ep_a: GameSocketEndpoint = cached_game_endpoint().expect("endpoint A cached");
    assert_eq!(ep_a.socket_ptr, fake_socket_ptr);
    assert_eq!(ep_a.remote_addr[2..4], 7777u16.to_be_bytes());
    assert_eq!(ep_a.remote_addr[4..8], [203, 0, 113, 10]);

    // Same `socket_ptr`, different destination IP/port -> cache MUST update!
    // SAFETY: `addr_b` matches `FInternetAddrBSD` layout (`SOCKADDR_STORAGE` at `+0x08`).
    unsafe {
        on_socket_send_to_observed(
            fake_socket_ptr,
            fake_raw_sock,
            (&raw const addr_b).cast::<c_void>(),
        );
    }
    let ep_b: GameSocketEndpoint = cached_game_endpoint().expect("endpoint B cached");
    assert_eq!(ep_b.socket_ptr, fake_socket_ptr);
    assert_eq!(ep_b.remote_addr[2..4], 7895u16.to_be_bytes());
    assert_eq!(ep_b.remote_addr[4..8], [203, 0, 113, 11]);
    assert_ne!(
        endpoint_fingerprint(
            ep_a.socket_ptr,
            ep_a.raw_socket,
            &ep_a.remote_addr,
            ep_a.remote_addr_len
        ),
        endpoint_fingerprint(
            ep_b.socket_ptr,
            ep_b.raw_socket,
            &ep_b.remote_addr,
            ep_b.remote_addr_len
        )
    );

    on_socket_close_observed(fake_socket_ptr);
    set_match_game_socket_ptr(0);
    assert_eq!(cached_game_endpoint(), None);
}
