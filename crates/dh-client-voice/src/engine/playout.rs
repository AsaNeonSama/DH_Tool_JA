use std::collections::{HashMap, HashSet};
use std::time::Instant;

use dh_voice_proto::{PeerMapEntry, MAX_PEER_SLOT, MIN_PEER_SLOT};

use crate::consts::dsp::{OPUS_FRAME_SAMPLES_20MS, PCM_S16_SCALE};
use crate::consts::jitter::{
    JITTER_MAX_PLAYOUT_FRAMES_PER_TICK, JITTER_MAX_SPEAKERS, JITTER_TALKSPURT_PRIME_FRAMES,
};
use crate::dsp::normalized_f32_to_i16;
use crate::jitter::{advance_playout_accumulator_us, plc_fade_gain, SpeakerJitterBuffer};
use crate::structs::engine::{DecodedPlayoutFrame, RemotePeerVoice, VoiceRxState};
use crate::structs::jitter::PlayoutAction;
use crate::structs::opus::{OpusApiTable, OpusDecoder, OpusError};

/// Encodes a UTF-8 player UID into a NUL-terminated UTF-16LE buffer suitable for read-only
/// UE4 `FString` parameters.
#[must_use]
pub fn encode_uid_utf16_nul(uid: &str) -> Vec<u16> {
    let mut out: Vec<u16> = uid.encode_utf16().collect();
    out.push(0u16);
    out
}

/// Applies smooth PLC fade-out attenuation (`[1.0, 0.85, 0.65, 0.40, 0.20]`) to a synthesized `20 ms` PCM frame.
pub fn apply_plc_fade_in_place(pcm: &mut [i16; OPUS_FRAME_SAMPLES_20MS], loss_streak: u32) {
    let gain: f32 = plc_fade_gain(loss_streak);
    if gain >= 0.999 {
        return;
    }
    for sample in pcm.iter_mut() {
        let norm: f32 = (f32::from(*sample) / PCM_S16_SCALE) * gain;
        *sample = normalized_f32_to_i16(norm);
    }
}

impl VoiceRxState {
    /// Creates an empty receive table with an optional resolved `OpusApiTable`.
    #[must_use]
    pub fn new(opus_api: Option<OpusApiTable>) -> Self {
        Self {
            epoch: Instant::now(),
            opus_api,
            peers: HashMap::new(),
            last_playout_tick: None,
            playout_accum_us: 0,
        }
    }

    /// Resets all remote peers, jitter buffers, decoders, and playout timing for a fresh match.
    pub fn reset_for_new_match(&mut self, opus_api: Option<OpusApiTable>) {
        self.epoch = Instant::now();
        self.opus_api = opus_api;
        self.peers.clear();
        self.last_playout_tick = None;
        self.playout_accum_us = 0;
    }

    /// Number of currently tracked remote peer slots.
    #[must_use]
    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    /// Returns the mapped UTF-8 UID for `peer_slot`, if known.
    #[must_use]
    pub fn peer_uid(&self, peer_slot: u16) -> Option<&str> {
        self.peers
            .get(&peer_slot)
            .filter(|peer: &&RemotePeerVoice| !peer.uid_utf8.is_empty())
            .map(|peer: &RemotePeerVoice| peer.uid_utf8.as_str())
    }

    /// Applies an authoritative server `PeerMap` snapshot, updating UIDs, pruning departed slots,
    /// and resetting jitter/decoder state whenever a slot is reassigned to a different player.
    pub fn apply_peer_map(&mut self, entries: &[PeerMapEntry]) {
        let mut active_slots: HashSet<u16> = HashSet::with_capacity(entries.len());
        for entry in entries {
            if !(MIN_PEER_SLOT..=MAX_PEER_SLOT).contains(&entry.peer_slot) {
                continue;
            }
            let _inserted: bool = active_slots.insert(entry.peer_slot);

            if let Some(existing) = self.peers.get_mut(&entry.peer_slot) {
                if existing.uid_utf8 != entry.uid {
                    let was_mapped: bool = !existing.uid_utf8.is_empty();
                    existing.uid_utf8.clone_from(&entry.uid);
                    existing.uid_utf16_nul = encode_uid_utf16_nul(&entry.uid);
                    if was_mapped {
                        existing.jitter.reset();
                        if let Some(decoder) = existing.decoder.as_mut() {
                            let _reset: Result<(), OpusError> = decoder.reset();
                        }
                    }
                }
            } else if self.peers.len() < JITTER_MAX_SPEAKERS {
                let _prev: Option<RemotePeerVoice> = self.peers.insert(
                    entry.peer_slot,
                    RemotePeerVoice {
                        uid_utf8: entry.uid.clone(),
                        uid_utf16_nul: encode_uid_utf16_nul(&entry.uid),
                        jitter: SpeakerJitterBuffer::new(),
                        decoder: None,
                    },
                );
            }
        }

        self.peers
            .retain(|slot: &u16, _peer: &mut RemotePeerVoice| active_slots.contains(slot));
    }

    /// Inserts an arriving `DHV2::VoiceFrame` into `peer_slot`'s adaptive jitter buffer.
    pub fn push_voice_frame(
        &mut self,
        peer_slot: u16,
        flags: u8,
        seq: u16,
        payload: Vec<u8>,
        now: Instant,
    ) {
        if !(MIN_PEER_SLOT..=MAX_PEER_SLOT).contains(&peer_slot) {
            return;
        }
        let arrival_ms: u64 = u64::try_from(now.saturating_duration_since(self.epoch).as_millis())
            .unwrap_or(u64::MAX);

        if let Some(peer) = self.peers.get_mut(&peer_slot) {
            peer.jitter.push_packet(seq, flags, payload, arrival_ms);
            return;
        }
        if self.peers.len() >= JITTER_MAX_SPEAKERS {
            return;
        }
        let mut jitter: SpeakerJitterBuffer = SpeakerJitterBuffer::new();
        jitter.push_packet(seq, flags, payload, arrival_ms);
        let _prev: Option<RemotePeerVoice> = self.peers.insert(
            peer_slot,
            RemotePeerVoice {
                uid_utf8: String::new(),
                uid_utf16_nul: Vec::new(),
                jitter,
                decoder: None,
            },
        );
    }

    /// Steps the exact microsecond-paced `20 ms` playout clock (`<= 100 ms` burst cap), primes
    /// `40 ms` (`2` frames) into `USoundWaveProcedural` when a talkspurt begins to prevent audio
    /// thread underruns between game ticks, and decodes ready remote voice frames into `out`.
    pub fn drain_playout_frames(&mut self, now: Instant, out: &mut Vec<DecodedPlayoutFrame>) {
        let elapsed_us: u64 = match self.last_playout_tick {
            Some(prev) => {
                u64::try_from(now.saturating_duration_since(prev).as_micros()).unwrap_or(u64::MAX)
            }
            None => 0,
        };
        self.last_playout_tick = Some(now);

        let steps: usize = advance_playout_accumulator_us(&mut self.playout_accum_us, elapsed_us);
        if steps == 0 {
            return;
        }

        let Some(api): Option<OpusApiTable> = self.opus_api else {
            return;
        };

        for (&peer_slot, peer) in &mut self.peers {
            if peer.uid_utf16_nul.len() < 2 {
                continue;
            }
            let was_in_talkspurt: bool = peer.jitter.is_in_talkspurt();
            let mut remaining_steps: usize = steps;
            let mut primed_talkspurt: bool = false;
            let mut emitted_for_peer: usize = 0;

            while remaining_steps > 0 && emitted_for_peer < JITTER_MAX_PLAYOUT_FRAMES_PER_TICK {
                remaining_steps -= 1;
                let action: PlayoutAction = peer.jitter.pop_playout_action();
                if matches!(action, PlayoutAction::Silence) {
                    break;
                }

                // On talkspurt start, prime an extra buffered 20 ms frame (total 40 ms) into
                // UE4's `USoundWaveProcedural` so normal 16–33 ms `FEngineLoop::Tick` jitter
                // cannot drain `USoundWaveProcedural::GeneratePCMData` to zero.
                if !was_in_talkspurt
                    && !primed_talkspurt
                    && peer.jitter.is_in_talkspurt()
                    && steps < JITTER_TALKSPURT_PRIME_FRAMES
                    && peer.jitter.buffered_len() >= 1
                {
                    let extra_prime: usize = JITTER_TALKSPURT_PRIME_FRAMES.saturating_sub(steps);
                    remaining_steps = remaining_steps.saturating_add(extra_prime);
                    primed_talkspurt = true;
                }

                if peer.decoder.is_none() {
                    if let Ok(dec) = OpusDecoder::new_voice_48k_mono(api) {
                        peer.decoder = Some(dec);
                    } else {
                        break;
                    }
                }
                let Some(decoder): Option<&mut OpusDecoder> = peer.decoder.as_mut() else {
                    break;
                };

                let mut pcm: [i16; OPUS_FRAME_SAMPLES_20MS] = [0i16; OPUS_FRAME_SAMPLES_20MS];
                let decoded_ok: bool = match action {
                    PlayoutAction::DecodeFrame { payload } => {
                        matches!(decoder.decode_20ms(Some(&payload), &mut pcm, false), Ok(n) if n > 0)
                    }
                    PlayoutAction::DecodeFec { next_payload } => {
                        matches!(
                            decoder.decode_20ms(Some(&next_payload), &mut pcm, true),
                            Ok(n) if n > 0
                        )
                    }
                    PlayoutAction::Plc { loss_streak } => {
                        if matches!(decoder.decode_20ms(None, &mut pcm, false), Ok(n) if n > 0) {
                            apply_plc_fade_in_place(&mut pcm, loss_streak);
                            true
                        } else {
                            false
                        }
                    }
                    PlayoutAction::Silence => false,
                };

                if decoded_ok {
                    emitted_for_peer += 1;
                    out.push(DecodedPlayoutFrame {
                        peer_slot,
                        uid_utf16_nul: peer.uid_utf16_nul.clone(),
                        pcm_i16: pcm,
                    });
                }
            }
        }
    }
}
