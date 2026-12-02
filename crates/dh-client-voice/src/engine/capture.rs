use std::sync::atomic::Ordering;
use std::sync::Arc;

use dh_voice_proto::{
    SessionTx, FLAG_END_OF_TALKSPURT, FLAG_HAS_FEC, MAX_OPUS_PAYLOAD, MAX_PACKET_SIZE,
};

use crate::consts::dsp::{
    DSP_FRAME_SAMPLES_10MS, LOCAL_ENERGY_ATTACK_ALPHA, LOCAL_ENERGY_RELEASE_ALPHA,
    OPUS_FRAME_SAMPLES_20MS,
};
use crate::consts::engine::{TX_DIAG_FIRST_TX_LOGGED, TX_DIAG_NO_SLOT_LOGGED};
use crate::dsp::{pcm_i16_rms_energy, smooth_meter_energy, DspPipeline};
use crate::engine::crypto::active_tx_session;
use crate::engine::{
    reset_local_mic_energy, send_raw_dhv2_packet, store_local_mic_energy, LOCAL_WANTS_TO_TALK,
};
use crate::logger::log_line;
use crate::structs::dsp::DspFrameResult;
use crate::structs::engine::TxCapturePipeline;
use crate::structs::opus::{OpusEncoder, OpusError};

impl TxCapturePipeline {
    /// Creates a new capture TX pipeline wrapping a fresh pure-Rust [`DspPipeline`] and
    /// configured in-process [`OpusEncoder`].
    #[must_use]
    pub fn new(encoder: OpusEncoder) -> Self {
        Self {
            dsp: DspPipeline::new(),
            encoder,
            pcm_20ms: [0i16; OPUS_FRAME_SAMPLES_20MS],
            has_first_half: false,
            first_half_speech: false,
            in_talkspurt: false,
            tx_seq: 0,
            tx_timestamp: 0,
            smoothed_energy: 0.0,
            opus_scratch: [0u8; MAX_OPUS_PAYLOAD],
            wire_scratch: [0u8; MAX_PACKET_SIZE],
            diag_flags: 0,
        }
    }

    /// Handles one `10 ms` (`480`-sample @ `48 kHz`) captured microphone frame and any queued
    /// chronological loopback render reference frames on the WASAPI capture thread.
    pub fn on_capture_10ms(
        &mut self,
        capture_mono_f32: &[f32; DSP_FRAME_SAMPLES_10MS],
        render_frames: &[[f32; DSP_FRAME_SAMPLES_10MS]],
    ) {
        let wants_talk: bool = LOCAL_WANTS_TO_TALK.load(Ordering::Acquire);

        if !render_frames.is_empty() {
            self.dsp.feed_render_frames(render_frames);
        }

        if !wants_talk {
            if self.in_talkspurt {
                if let Some(tx_session) = active_tx_session() {
                    self.emit_end_of_talkspurt(&tx_session, tx_session.peer_slot());
                }
                self.in_talkspurt = false;
            }
            if self.smoothed_energy > 0.0 {
                self.smoothed_energy = 0.0;
                reset_local_mic_energy();
            }
            self.has_first_half = false;
            self.first_half_speech = false;
            self.dsp.warmup_aec_10ms(capture_mono_f32, None);
            return;
        }

        let dsp_res: DspFrameResult = self.dsp.process_capture_10ms(capture_mono_f32, None);

        let raw_energy: f32 = if dsp_res.speech_active {
            pcm_i16_rms_energy(&dsp_res.pcm_i16)
        } else {
            0.0
        };
        self.smoothed_energy = smooth_meter_energy(
            self.smoothed_energy,
            raw_energy,
            LOCAL_ENERGY_ATTACK_ALPHA,
            LOCAL_ENERGY_RELEASE_ALPHA,
        );
        store_local_mic_energy(self.smoothed_energy);

        if !self.has_first_half {
            self.pcm_20ms[..DSP_FRAME_SAMPLES_10MS].copy_from_slice(&dsp_res.pcm_i16);
            self.first_half_speech = dsp_res.speech_active;
            self.has_first_half = true;
            return;
        }

        self.pcm_20ms[DSP_FRAME_SAMPLES_10MS..OPUS_FRAME_SAMPLES_20MS]
            .copy_from_slice(&dsp_res.pcm_i16);
        let speech_active: bool = self.first_half_speech || dsp_res.speech_active;
        self.has_first_half = false;
        self.first_half_speech = false;

        let tx_session_opt: Option<Arc<SessionTx>> = active_tx_session();
        let Some(tx_session): Option<Arc<SessionTx>> = tx_session_opt else {
            if speech_active && (self.diag_flags & TX_DIAG_NO_SLOT_LOGGED) == 0 {
                self.diag_flags |= TX_DIAG_NO_SLOT_LOGGED;
                log_line("TX skipped: speech detected while awaiting DHV3 Noise_NK HelloAck");
            }
            return;
        };
        let peer_slot: u16 = tx_session.peer_slot();

        if speech_active {
            if let Ok(enc_len) = self
                .encoder
                .encode_20ms(&self.pcm_20ms, &mut self.opus_scratch)
            {
                if enc_len > 0 {
                    let payload: &[u8] = &self.opus_scratch[..enc_len];
                    if let Ok(wire_len) = tx_session.encrypt_voice_frame_into(
                        &mut self.wire_scratch,
                        peer_slot,
                        FLAG_HAS_FEC,
                        self.tx_seq,
                        self.tx_timestamp,
                        payload,
                    ) {
                        let sent: bool = send_raw_dhv2_packet(&self.wire_scratch[..wire_len]);
                        if sent && (self.diag_flags & TX_DIAG_FIRST_TX_LOGGED) == 0 {
                            self.diag_flags |= TX_DIAG_FIRST_TX_LOGGED;
                            log_line(&format!(
                                "first DHV3 encrypted VoiceFrame transmitted (peer_slot={peer_slot}, wire_bytes={wire_len}, energy={:.3})",
                                self.smoothed_energy
                            ));
                        }
                        self.tx_seq = self.tx_seq.wrapping_add(1);
                        self.tx_timestamp = self
                            .tx_timestamp
                            .wrapping_add(u32::try_from(OPUS_FRAME_SAMPLES_20MS).unwrap_or(960));
                        self.in_talkspurt = true;
                    }
                }
            }
        } else if self.in_talkspurt {
            self.emit_end_of_talkspurt(&tx_session, peer_slot);
            self.in_talkspurt = false;
        }
    }

    /// Sends an encrypted zero-payload `DHV3` end-of-talkspurt control frame for `peer_slot` and
    /// resets Opus encoder predictor state so the next talkspurt begins cleanly.
    fn emit_end_of_talkspurt(&mut self, tx_session: &SessionTx, peer_slot: u16) {
        if let Ok(wire_len) = tx_session.encrypt_voice_frame_into(
            &mut self.wire_scratch,
            peer_slot,
            FLAG_END_OF_TALKSPURT,
            self.tx_seq,
            self.tx_timestamp,
            &[],
        ) {
            let _sent: bool = send_raw_dhv2_packet(&self.wire_scratch[..wire_len]);
            self.tx_seq = self.tx_seq.wrapping_add(1);
            self.tx_timestamp = self
                .tx_timestamp
                .wrapping_add(u32::try_from(OPUS_FRAME_SAMPLES_20MS).unwrap_or(960));
        }
        let _reset: Result<(), OpusError> = self.encoder.reset();
    }
}
