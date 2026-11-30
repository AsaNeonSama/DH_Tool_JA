use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::consts::dsp::{REMOTE_ENERGY_ATTACK_ALPHA, REMOTE_ENERGY_RELEASE_ALPHA};
use crate::consts::ue4::{
    MAX_TRACKED_SPEAKERS, SPEAKER_ACTIVE_WINDOW_MS, SPEAKER_PRUNE_WINDOW_MS,
    SPEAKER_UI_REFRESH_INTERVAL_MS, SPEECH_PEAK_THRESHOLD,
};
use crate::dsp::{decay_meter_energy, smooth_meter_energy};
use crate::hooks::ptr_guard::is_plausible_user_ptr;
use crate::hooks::ue4_bridge::call_broadcast_voice_chat_participant_changed;
use crate::structs::state::{MatchContext, SpeakerEntry};
use crate::structs::ue4::FString;

/// Active remote speaker activity & energy table keyed by UTF-16LE UID for `O(1)` lookup.
static ACTIVE_SPEAKERS: OnceLock<Mutex<HashMap<Vec<u16>, SpeakerEntry>>> = OnceLock::new();

/// Returns the lazy-initialized `ACTIVE_SPEAKERS` map guarded by a mutex.
fn active_speakers_map() -> &'static Mutex<HashMap<Vec<u16>, SpeakerEntry>> {
    ACTIVE_SPEAKERS.get_or_init(|| Mutex::new(HashMap::with_capacity(MAX_TRACKED_SPEAKERS)))
}

/// Returns `true` if any sample in `samples` meets or exceeds [`SPEECH_PEAK_THRESHOLD`].
#[must_use]
pub(crate) fn has_audible_speech(samples: &[i16]) -> bool {
    for sample in samples {
        let abs_val: i32 = i32::from(*sample).abs();
        if abs_val >= i32::from(SPEECH_PEAK_THRESHOLD) {
            return true;
        }
    }
    false
}

/// Evaluates a single speaker entry's ON/refresh/OFF UI notification transition at `now`.
fn evaluate_speaker_notification(
    entry: &mut SpeakerEntry,
    now: Instant,
    active_window: Duration,
    refresh_interval: Duration,
) -> Option<Vec<u16>> {
    if entry.id_utf16.is_empty() {
        return None;
    }
    let is_active: bool = now.saturating_duration_since(entry.last_heard) < active_window;
    if is_active {
        let should_broadcast: bool = if entry.notified_speaking {
            now.saturating_duration_since(entry.last_notify_at) >= refresh_interval
        } else {
            entry.notified_speaking = true;
            true
        };
        if should_broadcast {
            entry.last_notify_at = now;
            let mut uid_nul: Vec<u16> = Vec::with_capacity(entry.id_utf16.len() + 1);
            uid_nul.extend_from_slice(&entry.id_utf16);
            uid_nul.push(0u16);
            return Some(uid_nul);
        }
    } else if entry.notified_speaking {
        entry.notified_speaking = false;
        entry.last_notify_at = now;
        entry.energy = 0.0;
        let mut uid_nul: Vec<u16> = Vec::with_capacity(entry.id_utf16.len() + 1);
        uid_nul.extend_from_slice(&entry.id_utf16);
        uid_nul.push(0u16);
        return Some(uid_nul);
    }
    None
}

/// Evaluates tracked remote speakers against `now` and returns NUL-terminated UTF-16LE UIDs
/// requiring a `UDH_MessageBus::OnVoiceChatParticipantChangedDelegate` broadcast:
/// - Instant ON when an active speaker (`elapsed < SPEAKER_ACTIVE_WINDOW_MS`) has not yet been
///   notified.
/// - Periodic refresh every `SPEAKER_UI_REFRESH_INTERVAL_MS` (`250 ms`) while active so VOIP
///   range entry/exit, Thrall Hush, and Mute updates propagate promptly.
/// - Instant OFF right at `elapsed >= SPEAKER_ACTIVE_WINDOW_MS` (`350 ms`) with zero repeated
///   OFF spam afterwards.
#[must_use]
pub fn collect_speaker_ui_notifications(
    speakers: &mut [SpeakerEntry],
    now: Instant,
) -> Vec<Vec<u16>> {
    let active_window: Duration = Duration::from_millis(SPEAKER_ACTIVE_WINDOW_MS);
    let refresh_interval: Duration = Duration::from_millis(SPEAKER_UI_REFRESH_INTERVAL_MS);
    let mut notifications: Vec<Vec<u16>> = Vec::new();

    for entry in speakers.iter_mut() {
        if let Some(uid_nul) =
            evaluate_speaker_notification(entry, now, active_window, refresh_interval)
        {
            notifications.push(uid_nul);
        }
    }

    notifications
}

/// Broadcasts pending speaker ON/refresh/OFF state transitions on the UE4 Game Thread.
pub(crate) unsafe fn dispatch_speaker_ui_notifications(
    base: usize,
    ctx: &MatchContext,
    now: Instant,
) {
    if !is_plausible_user_ptr(ctx.message_bus, std::mem::align_of::<usize>()) {
        return;
    }

    let active_window: Duration = Duration::from_millis(SPEAKER_ACTIVE_WINDOW_MS);
    let refresh_interval: Duration = Duration::from_millis(SPEAKER_UI_REFRESH_INTERVAL_MS);

    // Release `ACTIVE_SPEAKERS` lock BEFORE invoking UE4 delegates to eliminate any re-entrancy
    // deadlock when `UDH_LobbySlotSpeakingWidget::Update` calls back into `IsParticipantSpeaking`.
    let pending: Vec<Vec<u16>> = {
        let mut speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<Vec<u16>> = Vec::new();
        for entry in speakers.values_mut() {
            if let Some(uid_nul) =
                evaluate_speaker_notification(entry, now, active_window, refresh_interval)
            {
                out.push(uid_nul);
            }
        }
        out
    };

    if pending.is_empty() {
        return;
    }

    for mut uid_utf16_nul in pending {
        if uid_utf16_nul.len() < 2 {
            continue;
        }
        let Ok(num_i32): Result<i32, std::num::TryFromIntError> =
            i32::try_from(uid_utf16_nul.len())
        else {
            continue;
        };
        let mut participant_fstr: FString = FString {
            data: uid_utf16_nul.as_mut_ptr(),
            num: num_i32,
            max: num_i32,
        };
        // SAFETY: `ctx.message_bus` is a live `UDH_MessageBus*` on the game thread and
        // `participant_fstr` is a valid read-only stack `FString` deep-copied by UE4's delegate exec.
        unsafe {
            call_broadcast_voice_chat_participant_changed(
                base,
                ctx.message_bus,
                &raw mut participant_fstr,
            );
        }
    }
}

/// Records audible decoded voice activity and updates smoothed energy for `id_utf16` in `O(1)`.
pub(crate) fn record_active_speaker(id_utf16: Vec<u16>, frame_energy: f32, now: Instant) {
    let mut speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = speakers.get_mut(id_utf16.as_slice()) {
        entry.last_heard = now;
        entry.energy = smooth_meter_energy(
            entry.energy,
            frame_energy,
            REMOTE_ENERGY_ATTACK_ALPHA,
            REMOTE_ENERGY_RELEASE_ALPHA,
        );
        return;
    }
    if speakers.len() >= MAX_TRACKED_SPEAKERS {
        let cutoff: Duration = Duration::from_millis(SPEAKER_PRUNE_WINDOW_MS);
        speakers.retain(|_key: &Vec<u16>, entry: &mut SpeakerEntry| {
            entry.notified_speaking || now.saturating_duration_since(entry.last_heard) <= cutoff
        });
    }
    if speakers.len() < MAX_TRACKED_SPEAKERS {
        let initial_energy: f32 = smooth_meter_energy(
            0.0,
            frame_energy,
            REMOTE_ENERGY_ATTACK_ALPHA,
            REMOTE_ENERGY_RELEASE_ALPHA,
        );
        let key: Vec<u16> = id_utf16.clone();
        let _prev: Option<SpeakerEntry> = speakers.insert(
            key,
            SpeakerEntry {
                id_utf16,
                last_heard: now,
                energy: initial_energy,
                notified_speaking: false,
                last_notify_at: now,
            },
        );
    }
}

/// Expires a muted or ghost-isolated speaker immediately so OFF broadcasts on the current tick.
pub(crate) fn mark_speaker_inactive(id_utf16: &[u16], now: Instant) {
    let mut speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = speakers.get_mut(id_utf16) {
        entry.energy = 0.0;
        if let Some(expired) = now.checked_sub(Duration::from_millis(SPEAKER_ACTIVE_WINDOW_MS)) {
            entry.last_heard = expired;
        }
    }
}

/// Smoothly decays an existing speaker's meter energy toward `0.0` on quiet frames in `O(1)`.
pub(crate) fn decay_existing_speaker_energy(id_utf16: &[u16]) {
    let mut speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = speakers.get_mut(id_utf16) {
        entry.energy = smooth_meter_energy(
            entry.energy,
            0.0,
            REMOTE_ENERGY_ATTACK_ALPHA,
            REMOTE_ENERGY_RELEASE_ALPHA,
        );
    }
}

/// Queries the decayed HUD microphone energy (`0.0..=1.0`) for `id_utf16` in `O(1)`.
pub(crate) fn query_speaker_energy(id_utf16: &[u16]) -> f32 {
    let speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(entry): Option<&SpeakerEntry> = speakers.get(id_utf16) else {
        return 0.0;
    };
    let now: Instant = Instant::now();
    let elapsed_ms: u64 =
        u64::try_from(now.saturating_duration_since(entry.last_heard).as_millis())
            .unwrap_or(u64::MAX);
    decay_meter_energy(entry.energy, elapsed_ms, SPEAKER_ACTIVE_WINDOW_MS)
}

/// Returns `true` if `id_utf16` produced audible speech within `SPEAKER_ACTIVE_WINDOW_MS` (`O(1)`).
pub(crate) fn is_speaker_recently_active(id_utf16: &[u16]) -> bool {
    let speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(entry): Option<&SpeakerEntry> = speakers.get(id_utf16) else {
        return false;
    };
    let now: Instant = Instant::now();
    let window: Duration = Duration::from_millis(SPEAKER_ACTIVE_WINDOW_MS);
    now.saturating_duration_since(entry.last_heard) < window
}

/// Prunes inactive speakers older than `SPEAKER_PRUNE_WINDOW_MS` while preserving notified entries.
pub(crate) fn prune_stale_speakers() {
    let mut speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let now: Instant = Instant::now();
    let cutoff: Duration = Duration::from_millis(SPEAKER_PRUNE_WINDOW_MS);
    speakers.retain(|_key: &Vec<u16>, entry: &mut SpeakerEntry| {
        entry.notified_speaking || now.saturating_duration_since(entry.last_heard) <= cutoff
    });
}

/// Clears all tracked remote speaker records on match entry/exit.
pub(crate) fn clear_active_speakers() {
    let mut speakers: MutexGuard<'_, HashMap<Vec<u16>, SpeakerEntry>> = active_speakers_map()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    speakers.clear();
}
