use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::time::Instant;

use crate::consts::dsp::OPUS_FRAME_SAMPLES_20MS;
use crate::consts::ue4::{
    FALLBACK_VOIP_MAX_RANGE, MATCH_REASSERT_TICK_INTERVAL, OFFSET_DH_ONLINE_VOICE_MAX_RANGE,
    OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK, OFFSET_PS_CAN_HEAR_GHOSTS, OFFSET_PS_IS_GHOST,
    OFFSET_PS_IS_MUTED, OFFSET_PS_UNIQUE_NET_ID_PTR,
};
use crate::dsp::pcm_i16_rms_energy;
use crate::engine::{
    drain_ready_playout_frames, read_local_mic_energy, reset_local_mic_energy,
    set_local_wants_to_talk, set_match_game_socket_ptr, start_match_session, stop_match_session,
    tick_hello_keepalive,
};
use crate::hooks::ptr_guard::{
    is_plausible_user_ptr, read_f32_at, read_u8_at, read_user_ptr, write_u8_at,
};
use crate::hooks::speaker_ui::{
    clear_active_speakers, decay_existing_speaker_energy, dispatch_speaker_ui_notifications,
    has_audible_speech, is_speaker_recently_active, mark_speaker_inactive, prune_stale_speakers,
    query_speaker_energy, record_active_speaker,
};
use crate::hooks::ue4_bridge::{
    call_before_recv_audio_rendered, call_get_dh_ps_from_unique_id, call_get_local_dh_player_state,
    call_is_in_voip_range, fstring_to_utf16_vec, query_any_online_voice,
    query_in_game_input_device, query_local_player_uid_utf8, query_match_context,
    reassert_eos_muted_if_needed, restore_eos_voice_chat_user, silence_eos_voice_chat_user,
    with_unique_net_id_fstring,
};
use crate::hooks::{
    IN_DEDICATED_MATCH, MATCH_TICK_COUNTER, MODULE_BASE, MODULE_IMAGE_SIZE, ORIG_ENGINE_LOOP_TICK,
    ORIG_GET_PARTICIPANT_AUDIO_ENERGY, ORIG_GET_WANTS_TO_TALK, ORIG_IS_PARTICIPANT_SPEAKING,
    ORIG_IS_PLAYER_IN_VOICE_CHAT, ORIG_SET_WANTS_TO_TALK, RESOLVED_OPUS_API,
};
use crate::logger::{is_logging_enabled, log_line};
use crate::structs::engine::DecodedPlayoutFrame;
use crate::structs::opus::OpusApiTable;
use crate::structs::state::MatchContext;
use crate::structs::ue4::{
    EngineLoopTickFn, FString, GetParticipantAudioEnergyFn, GetWantsToTalkFn,
    IsParticipantSpeakingFn, IsPlayerInVoiceChatFn, SetWantsToTalkFn, TArrayViewI16,
};
use crate::structs::wasapi::PreferredCaptureDevice;
use crate::wasapi::set_preferred_capture_device;

/// Detour entry point for `FEngineLoop::Tick(FEngineLoop* this)`.
///
/// Drives the Plan A dual-mode state machine on the UE4 Game Thread:
/// - Main Menu / Lobby (`ADH_LobbyGameState` or no `ServerConnection`): keeps vanilla EOS Voice
///   fully active with zero WASAPI threads or microphone contention.
/// - Dedicated Server (`ADH_GameState` + `NetDriver->ServerConnection != null`): silences EOS
///   RTC, runs pure-Rust WASAPI + AEC3 + `RNNoise` + Opus TX over the existing game UDP port,
///   sends `DHV2::Hello` keepalives, delivers decoded remote PCM into
///   `UDH_OnlineVoice::BeforeRecvAudioRendered`, and broadcasts ESC-menu speaker notifications.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `FEngineLoop::Tick` detour on the game thread.
pub unsafe extern "C" fn detour_engine_loop_tick(engine_loop: *mut c_void) {
    let _res: Result<(), Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: Running on the UE4 Game Thread inside verified `FEngineLoop::Tick` detour.
            unsafe {
                detour_engine_loop_tick_inner(engine_loop);
            }
        }));
}

/// Drives the per-frame Dedicated Server vs. Lobby/Menu voice state machine after `FEngineLoop::Tick`.
unsafe fn detour_engine_loop_tick_inner(engine_loop: *mut c_void) {
    let orig_addr: usize = ORIG_ENGINE_LOOP_TICK.load(Ordering::Acquire);
    if orig_addr == 0 {
        return;
    }
    // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
    let orig_fn: EngineLoopTickFn =
        unsafe { std::mem::transmute::<usize, EngineLoopTickFn>(orig_addr) };
    // SAFETY: Execute UE4's full engine frame tick first so world/world-state pointers are live.
    unsafe {
        orig_fn(engine_loop);
    }

    let base: usize = MODULE_BASE.load(Ordering::Acquire);
    let image_size: usize = MODULE_IMAGE_SIZE.load(Ordering::Acquire);
    if base == 0 || image_size == 0 {
        return;
    }

    // SAFETY: Running on the UE4 Game Thread after `FEngineLoop::Tick`.
    let match_ctx_opt: Option<MatchContext> = unsafe { query_match_context(base) };
    let was_in_match: bool = IN_DEDICATED_MATCH.load(Ordering::Acquire);

    if let Some(ctx) = match_ctx_opt {
        if ctx.game_socket_ptr != 0 {
            set_match_game_socket_ptr(ctx.game_socket_ptr);
        }

        if was_in_match {
            let tick_num: u32 = MATCH_TICK_COUNTER
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_add(1);
            if tick_num.is_multiple_of(MATCH_REASSERT_TICK_INTERVAL) {
                // SAFETY: Periodic game-thread EOS re-mute and stale speaker pruning.
                unsafe {
                    maintain_dedicated_match_mode(base, &ctx);
                }
            }
        } else {
            IN_DEDICATED_MATCH.store(true, Ordering::Release);
            MATCH_TICK_COUNTER.store(0, Ordering::Release);
            // SAFETY: Entering Dedicated Server pure-Rust voice mode on the game thread.
            unsafe {
                enter_dedicated_match_mode(base, image_size, &ctx);
            }
        }

        // Keep local PTT gate synchronized defensively with `UDH_OnlineVoice::bWantsToTalk`.
        // SAFETY: `UDH_OnlineVoice::bWantsToTalk` is verified at `+0x80`.
        let wants_opt: Option<u8> =
            unsafe { read_u8_at(ctx.online_voice, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK) };
        if let Some(wants) = wants_opt {
            set_local_wants_to_talk(wants != 0);
        }

        let now: Instant = Instant::now();
        // SAFETY: Querying local player's `"SteamID|EOS_PUID"` string on game thread.
        let local_uid_opt: Option<String> = unsafe { query_local_player_uid_utf8(base, &ctx) };
        tick_hello_keepalive(local_uid_opt.as_deref(), now);

        // SAFETY: Draining paced `<= 100 ms` remote decoded frames and delivering into UE4 3D audio.
        unsafe {
            deliver_ready_remote_audio(base, &ctx, now);
        }

        // SAFETY: Broadcasting ESC-menu speaking icon ON/refresh/OFF state transitions on game thread.
        unsafe {
            dispatch_speaker_ui_notifications(base, &ctx, now);
        }
    } else if was_in_match {
        IN_DEDICATED_MATCH.store(false, Ordering::Release);
        // SAFETY: Exiting Dedicated Server back to Lobby/Main Menu on the game thread.
        unsafe {
            exit_dedicated_match_mode(base);
        }
    }
}

/// Detour entry point for `UDH_OnlineVoice::SetWantsToTalk(UDH_OnlineVoice* this, bool bWants)`.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `UDH_OnlineVoice::SetWantsToTalk` detour on
/// the game thread with a live `UDH_OnlineVoice*` (or null).
pub unsafe extern "C" fn detour_set_wants_to_talk(online_voice: *mut c_void, wants_to_talk: u8) {
    let _res: Result<(), Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: Running on the UE4 Game Thread inside verified `SetWantsToTalk` detour.
            unsafe {
                detour_set_wants_to_talk_inner(online_voice, wants_to_talk);
            }
        }));
}

/// Updates `UDH_OnlineVoice::bWantsToTalk` and the local TX gate, or forwards to vanilla EOS in Lobby.
unsafe fn detour_set_wants_to_talk_inner(online_voice: *mut c_void, wants_to_talk: u8) {
    let base: usize = MODULE_BASE.load(Ordering::Acquire);
    let in_dedicated: bool = IN_DEDICATED_MATCH.load(Ordering::Acquire)
        || (base != 0
            // SAFETY: Fallback check if PTT fires on the first frame before `FEngineLoop::Tick`.
            && unsafe { query_match_context(base).is_some() });

    if !in_dedicated {
        let orig_addr: usize = ORIG_SET_WANTS_TO_TALK.load(Ordering::Acquire);
        if orig_addr != 0 {
            // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
            let orig_fn: SetWantsToTalkFn =
                unsafe { std::mem::transmute::<usize, SetWantsToTalkFn>(orig_addr) };
            // SAFETY: Forwarding Lobby/Menu PTT state directly to vanilla EOS implementation.
            unsafe {
                orig_fn(online_voice, wants_to_talk);
            }
        }
        return;
    }

    if !is_plausible_user_ptr(online_voice, std::mem::align_of::<usize>()) || base == 0 {
        return;
    }

    let wants_flag: u8 = u8::from(wants_to_talk != 0);
    // SAFETY: `UDH_OnlineVoice::bWantsToTalk` is verified at `+0x80`.
    let prev_flag: u8 =
        unsafe { read_u8_at(online_voice, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK) }.unwrap_or(0);
    // SAFETY: `UDH_OnlineVoice::bWantsToTalk` is verified at `+0x80`.
    let _written: bool = unsafe {
        write_u8_at(
            online_voice,
            OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK,
            wants_flag,
        )
    };
    set_local_wants_to_talk(wants_flag != 0);
    if wants_flag == 0 {
        reset_local_mic_energy();
    }
    if is_logging_enabled() && (prev_flag != 0) != (wants_flag != 0) {
        log_line(&format!(
            "SetWantsToTalk transition: {} -> {}",
            u8::from(prev_flag != 0),
            wants_flag
        ));
    }

    // SAFETY: Keep EOS RTC input muted while on a Dedicated Server.
    unsafe {
        silence_eos_voice_chat_user(base, online_voice);
    }
}

/// Detour entry point for `UDH_OnlineVoice::GetWantsToTalk(UDH_OnlineVoice* this) -> bool`.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `UDH_OnlineVoice::GetWantsToTalk` detour on
/// the game thread with a live `UDH_OnlineVoice*` (or null).
pub unsafe extern "C" fn detour_get_wants_to_talk(online_voice: *mut c_void) -> u8 {
    let res: Result<u8, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if !IN_DEDICATED_MATCH.load(Ordering::Acquire) {
                let orig_addr: usize = ORIG_GET_WANTS_TO_TALK.load(Ordering::Acquire);
                if orig_addr == 0 {
                    return 0;
                }
                // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
                let orig_fn: GetWantsToTalkFn =
                    unsafe { std::mem::transmute::<usize, GetWantsToTalkFn>(orig_addr) };
                // SAFETY: Forwarding Lobby/Menu query directly to vanilla EOS implementation.
                return unsafe { orig_fn(online_voice) };
            }

            // SAFETY: `UDH_OnlineVoice::bWantsToTalk` is verified at `+0x80`.
            let flag: u8 =
                unsafe { read_u8_at(online_voice, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK) }
                    .unwrap_or(0);
            u8::from(flag != 0)
        }));
    res.unwrap_or(0)
}

/// Detour entry point for `UDH_OnlineVoice::IsParticipantSpeaking(this, ADH_PlayerState*, bool)`.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `UDH_OnlineVoice::IsParticipantSpeaking`
/// detour on the game thread with live `UDH_OnlineVoice*` and `ADH_PlayerState*` pointers (or null).
pub unsafe extern "C" fn detour_is_participant_speaking(
    online_voice: *mut c_void,
    player_state: *mut c_void,
    check_range: u8,
) -> u8 {
    let res: Result<u8, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: Running on the UE4 Game Thread inside verified `IsParticipantSpeaking` detour.
            unsafe { detour_is_participant_speaking_inner(online_voice, player_state, check_range) }
        }));
    res.unwrap_or(0)
}

/// Reports live speaking status for HUD/ESC indicators while enforcing mute, ghost, and VOIP range rules.
unsafe fn detour_is_participant_speaking_inner(
    online_voice: *mut c_void,
    player_state: *mut c_void,
    check_range: u8,
) -> u8 {
    if !IN_DEDICATED_MATCH.load(Ordering::Acquire) {
        let orig_addr: usize = ORIG_IS_PARTICIPANT_SPEAKING.load(Ordering::Acquire);
        if orig_addr == 0 {
            return 0;
        }
        // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
        let orig_fn: IsParticipantSpeakingFn =
            unsafe { std::mem::transmute::<usize, IsParticipantSpeakingFn>(orig_addr) };
        // SAFETY: Forwarding Lobby/Menu speaking indicator query to vanilla EOS implementation.
        return unsafe { orig_fn(online_voice, player_state, check_range) };
    }

    let base: usize = MODULE_BASE.load(Ordering::Acquire);
    if base == 0
        || !is_plausible_user_ptr(online_voice, std::mem::align_of::<usize>())
        || !is_plausible_user_ptr(player_state, std::mem::align_of::<usize>())
    {
        return 0;
    }

    // SAFETY: Checking whether the queried `ADH_PlayerState*` is the local player.
    let local_ps: *mut c_void = unsafe { call_get_local_dh_player_state(base, online_voice) };
    if is_plausible_user_ptr(local_ps, std::mem::align_of::<usize>()) && local_ps == player_state {
        // SAFETY: Local talking indicator tracks `UDH_OnlineVoice::bWantsToTalk` (`+0x80`).
        let wants: u8 =
            unsafe { read_u8_at(online_voice, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK) }.unwrap_or(0);
        return u8::from(wants != 0);
    }

    // Enforce manual/global mute and ghost isolation so muted players and isolated dead ghosts
    // never light up ESC-menu speaking icons or character lip-sync animations.
    // SAFETY: `ADH_PlayerState::bIsMuted` is verified at `+0x642`.
    if unsafe { read_u8_at(player_state, OFFSET_PS_IS_MUTED) }.unwrap_or(0) != 0 {
        return 0;
    }
    if is_plausible_user_ptr(local_ps, std::mem::align_of::<usize>()) {
        // SAFETY: `ADH_PlayerState::bCanHearGhosts` (`+0x647`) and `bIsDeadGhost` (`+0x646`).
        let local_can_hear_ghosts: u8 =
            unsafe { read_u8_at(local_ps, OFFSET_PS_CAN_HEAR_GHOSTS) }.unwrap_or(0);
        // SAFETY: Reading `ADH_PlayerState::bIsDeadGhost` (`+0x646`).
        let target_is_ghost: u8 =
            unsafe { read_u8_at(player_state, OFFSET_PS_IS_GHOST) }.unwrap_or(0);
        if local_can_hear_ghosts == 0 && target_is_ghost != 0 {
            return 0;
        }
    }

    // SAFETY: `APlayerState::UniqueId.UniqueNetId.Object` is at aligned `+0x258`.
    let unique_net_id: *const c_void =
        unsafe { read_user_ptr(player_state, OFFSET_PS_UNIQUE_NET_ID_PTR) }.cast_const();
    if unique_net_id.is_null() {
        return 0;
    }

    let mut is_active: bool = false;
    // SAFETY: Converting `FUniqueNetId` to `FString` and freeing it cleanly via RAII helper.
    let _ok: bool = unsafe {
        with_unique_net_id_fstring(base, unique_net_id, |id_fstr: &FString| {
            if let Some(id_utf16) = fstring_to_utf16_vec(id_fstr) {
                is_active = is_speaker_recently_active(&id_utf16);
            }
        })
    };
    if !is_active {
        return 0;
    }

    if check_range != 0 {
        // SAFETY: Reading cached `UDH_OnlineVoice::CachedVoipMaxRange` (`+0x9C`).
        let stored_range: f32 =
            unsafe { read_f32_at(online_voice, OFFSET_DH_ONLINE_VOICE_MAX_RANGE) }.unwrap_or(0.0);
        let range: f32 = if stored_range > 1.0 && stored_range.is_finite() {
            stored_range
        } else {
            FALLBACK_VOIP_MAX_RANGE
        };
        // SAFETY: Invoking Dread Hunger's native `UDH_OnlineVoice::IsInVoipRange`.
        return unsafe { call_is_in_voip_range(base, online_voice, player_state, range) };
    }

    1
}

/// Detour entry point for `UDH_OnlineVoice::IsPlayerInVoiceChat(const FString*, UObject*) -> bool`.
///
/// Keeps the Tab-menu Mute button and per-player volume slider enabled during Dedicated Server
/// matches even when EOS RTC is silenced or offline.
///
/// # Safety
/// Must only be invoked by UE4 through our verified `UDH_OnlineVoice::IsPlayerInVoiceChat` detour
/// on the game thread with valid pointers (or null).
pub unsafe extern "C" fn detour_is_player_in_voice_chat(
    player_id_str: *const FString,
    world_ctx: *mut c_void,
) -> u8 {
    let res: Result<u8, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if !IN_DEDICATED_MATCH.load(Ordering::Acquire) {
                let orig_addr: usize = ORIG_IS_PLAYER_IN_VOICE_CHAT.load(Ordering::Acquire);
                if orig_addr == 0 {
                    return 0;
                }
                // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
                let orig_fn: IsPlayerInVoiceChatFn =
                    unsafe { std::mem::transmute::<usize, IsPlayerInVoiceChatFn>(orig_addr) };
                // SAFETY: Forwarding Lobby/Menu check directly to vanilla EOS implementation.
                return unsafe { orig_fn(player_id_str, world_ctx) };
            }

            let base: usize = MODULE_BASE.load(Ordering::Acquire);
            if base == 0
                || !is_plausible_user_ptr(player_id_str, std::mem::align_of::<FString>())
                || !is_plausible_user_ptr(world_ctx, std::mem::align_of::<usize>())
            {
                return 0;
            }

            // SAFETY: Checking whether `player_id_str` resolves to an active `ADH_PlayerState*`.
            let ps: *mut c_void =
                unsafe { call_get_dh_ps_from_unique_id(base, player_id_str, world_ctx) };
            u8::from(is_plausible_user_ptr(ps, std::mem::align_of::<usize>()))
        }));
    res.unwrap_or(0)
}

/// Detour entry point for `UDH_GameplayStatics::GetParticipantPositionalAudioEnergy(APlayerState*)`.
///
/// Drives Dread Hunger's HUD microphone volume meter (`UDH_VOIPTalkingWidget::NativeTick`, used by
/// both `UDH_PushToTalkWidget` and `UDH_LobbySlotSpeakingWidget`).
///
/// # Safety
/// Must only be invoked by UE4 through our verified
/// `UDH_GameplayStatics::GetParticipantPositionalAudioEnergy` detour on the game thread.
pub unsafe extern "C" fn detour_get_participant_audio_energy(player_state: *mut c_void) -> f32 {
    let res: Result<f32, Box<dyn std::any::Any + Send>> =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: Running on the UE4 Game Thread inside verified energy detour.
            unsafe { detour_get_participant_audio_energy_inner(player_state) }
        }));
    res.unwrap_or(0.0)
}

/// Returns smoothed local or remote voice meter energy (`0.0..=1.0`) for HUD talking widgets.
unsafe fn detour_get_participant_audio_energy_inner(player_state: *mut c_void) -> f32 {
    if !IN_DEDICATED_MATCH.load(Ordering::Acquire) {
        let orig_addr: usize = ORIG_GET_PARTICIPANT_AUDIO_ENERGY.load(Ordering::Acquire);
        if orig_addr == 0 {
            return 0.0;
        }
        // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
        let orig_fn: GetParticipantAudioEnergyFn =
            unsafe { std::mem::transmute::<usize, GetParticipantAudioEnergyFn>(orig_addr) };
        // SAFETY: Forwarding Lobby/Menu mic meter query directly to vanilla EOS implementation.
        return unsafe { orig_fn(player_state) };
    }

    let base: usize = MODULE_BASE.load(Ordering::Acquire);
    if base == 0 || !is_plausible_user_ptr(player_state, std::mem::align_of::<usize>()) {
        return 0.0;
    }

    // SAFETY: Querying active Dedicated Server match pointers on the game thread.
    let Some(ctx): Option<MatchContext> = (unsafe { query_match_context(base) }) else {
        return 0.0;
    };

    // Local player microphone volume meter (lock-free atomic read from WASAPI post-DSP pipeline).
    if is_plausible_user_ptr(ctx.local_ps, std::mem::align_of::<usize>())
        && player_state == ctx.local_ps
    {
        if is_plausible_user_ptr(ctx.online_voice, std::mem::align_of::<usize>()) {
            // SAFETY: `UDH_OnlineVoice::bWantsToTalk` is verified at `+0x80`.
            let wants: u8 =
                unsafe { read_u8_at(ctx.online_voice, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK) }
                    .unwrap_or(0);
            if wants == 0 {
                return 0.0;
            }
        }
        return read_local_mic_energy();
    }

    // Remote player meter: enforce manual/global mute and ghost isolation.
    // SAFETY: `ADH_PlayerState::bIsMuted` is verified at `+0x642`.
    if unsafe { read_u8_at(player_state, OFFSET_PS_IS_MUTED) }.unwrap_or(0) != 0 {
        return 0.0;
    }
    if is_plausible_user_ptr(ctx.local_ps, std::mem::align_of::<usize>()) {
        // SAFETY: `ADH_PlayerState::bCanHearGhosts` (`+0x647`) and `bIsDeadGhost` (`+0x646`).
        let local_can_hear_ghosts: u8 =
            unsafe { read_u8_at(ctx.local_ps, OFFSET_PS_CAN_HEAR_GHOSTS) }.unwrap_or(0);
        // SAFETY: Reading `ADH_PlayerState::bIsDeadGhost` (`+0x646`).
        let target_is_ghost: u8 =
            unsafe { read_u8_at(player_state, OFFSET_PS_IS_GHOST) }.unwrap_or(0);
        if local_can_hear_ghosts == 0 && target_is_ghost != 0 {
            return 0.0;
        }
    }

    // SAFETY: `APlayerState::UniqueId.UniqueNetId.Object` is at aligned `+0x258`.
    let unique_net_id: *const c_void =
        unsafe { read_user_ptr(player_state, OFFSET_PS_UNIQUE_NET_ID_PTR) }.cast_const();
    if unique_net_id.is_null() {
        return 0.0;
    }

    let mut energy: f32 = 0.0;
    // SAFETY: Converting `FUniqueNetId` to `FString` and freeing UE4 memory via `FMemory::Free`.
    let _ok: bool = unsafe {
        with_unique_net_id_fstring(base, unique_net_id, |id_fstr: &FString| {
            if let Some(id_utf16) = fstring_to_utf16_vec(id_fstr) {
                energy = query_speaker_energy(&id_utf16);
            }
        })
    };
    energy
}

/// Silences EOS RTC, resolves in-process `libopus`, and starts the pure-Rust WASAPI match session.
unsafe fn enter_dedicated_match_mode(base: usize, image_size: usize, ctx: &MatchContext) {
    let mut initial_wants: u8 = 0;
    if is_plausible_user_ptr(ctx.online_voice, std::mem::align_of::<usize>()) {
        // SAFETY: Querying Dread Hunger's in-game selected microphone before opening WASAPI.
        let in_game_mic: Option<PreferredCaptureDevice> =
            unsafe { query_in_game_input_device(base, ctx.online_voice) };
        set_preferred_capture_device(in_game_mic);

        // SAFETY: `UDH_OnlineVoice::bWantsToTalk` is verified at `+0x80`.
        initial_wants =
            unsafe { read_u8_at(ctx.online_voice, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK) }
                .unwrap_or(0);
        set_local_wants_to_talk(initial_wants != 0);
        // SAFETY: Muting EOS RTC devices on entering Dedicated Server match.
        unsafe {
            silence_eos_voice_chat_user(base, ctx.online_voice);
        }
    } else {
        set_preferred_capture_device(None);
    }

    clear_active_speakers();

    let opus_api_opt: Option<OpusApiTable> = if let Some(cached) = RESOLVED_OPUS_API.get() {
        Some(*cached)
    } else {
        // SAFETY: `base` and `image_size` were verified from live `DreadHunger-Win64-Shipping.exe`.
        match unsafe { OpusApiTable::resolve_from_client_image(base, image_size) } {
            Ok(table) => {
                let ver: String = table.version_string();
                let _stored: Result<(), OpusApiTable> = RESOLVED_OPUS_API.set(table);
                log_line(&format!(
                    "resolved in-process libopus successfully (version='{ver}')"
                ));
                Some(table)
            }
            Err(err) => {
                log_line(&format!(
                    "failed to resolve in-process libopus table: {err:?}"
                ));
                None
            }
        }
    };

    if let Some(opus_api) = opus_api_opt {
        start_match_session(opus_api);
    }

    log_line(&format!(
        "mode switch -> Dedicated Server (Plan A DHV2 active, EOS RTC silenced, game_sock=0x{:X}, local_ps_ready={}, initial_wants={})",
        ctx.game_socket_ptr,
        !ctx.local_ps.is_null(),
        u8::from(initial_wants != 0)
    ));
}

/// Periodically re-mutes EOS RTC devices, syncs in-game mic changes, and prunes stale speakers.
unsafe fn maintain_dedicated_match_mode(base: usize, ctx: &MatchContext) {
    if is_plausible_user_ptr(ctx.online_voice, std::mem::align_of::<usize>()) {
        // SAFETY: Periodic check for mid-match microphone selection changes in Dread Hunger Settings.
        let in_game_mic: Option<PreferredCaptureDevice> =
            unsafe { query_in_game_input_device(base, ctx.online_voice) };
        set_preferred_capture_device(in_game_mic);

        // SAFETY: Periodic game-thread check ensuring EOS RTC remains muted during match.
        unsafe {
            reassert_eos_muted_if_needed(base, ctx.online_voice);
        }
    }
    prune_stale_speakers();
}

/// Stops the pure-Rust match voice session, releases WASAPI handles, and restores EOS RTC for Lobby.
unsafe fn exit_dedicated_match_mode(base: usize) {
    stop_match_session();
    set_preferred_capture_device(None);
    clear_active_speakers();

    // SAFETY: Restoring EOS RTC input/output unmuted for Lobby/Menu voice.
    if let Some(online_voice) = unsafe { query_any_online_voice(base) } {
        // SAFETY: `online_voice` is a live `UDH_OnlineVoice*` from the active `UDH_GameInstance`.
        unsafe {
            restore_eos_voice_chat_user(base, online_voice);
        }
    }
    log_line("mode switch -> Lobby/Menu (Plan A DHV2 stopped, mic released, EOS RTC restored)");
}

/// Drains paced remote decoded `20 ms` PCM frames and feeds them into `UDH_OnlineVoice::BeforeRecvAudioRendered`.
unsafe fn deliver_ready_remote_audio(base: usize, ctx: &MatchContext, now: Instant) {
    if !is_plausible_user_ptr(ctx.online_voice, std::mem::align_of::<usize>()) {
        return;
    }
    let mut frames: Vec<DecodedPlayoutFrame> = Vec::new();
    drain_ready_playout_frames(now, &mut frames);
    if frames.is_empty() {
        return;
    }

    let sample_len_i32: i32 = i32::try_from(OPUS_FRAME_SAMPLES_20MS).unwrap_or(960);
    let online_voice_slot: *mut c_void = ctx.online_voice;

    for mut frame in frames {
        if frame.uid_utf16_nul.len() < 2 {
            continue;
        }
        let Ok(num_i32): Result<i32, std::num::TryFromIntError> =
            i32::try_from(frame.uid_utf16_nul.len())
        else {
            continue;
        };

        let sender_fstr: FString = FString {
            data: frame.uid_utf16_nul.as_mut_ptr(),
            num: num_i32,
            max: num_i32,
        };

        // SAFETY: Resolving sender's `ADH_PlayerState*` on game thread using read-only `const FString&`.
        let target_ps: *mut c_void = unsafe {
            call_get_dh_ps_from_unique_id(base, &raw const sender_fstr, ctx.online_voice)
        };
        let no_nul_len: usize = frame.uid_utf16_nul.len() - 1;
        if is_plausible_user_ptr(target_ps, std::mem::align_of::<usize>()) {
            if target_ps == ctx.local_ps {
                continue;
            }
            // SAFETY: `ADH_PlayerState::bIsMuted` (manual + global mute) is verified at `+0x642`.
            if unsafe { read_u8_at(target_ps, OFFSET_PS_IS_MUTED) }.unwrap_or(0) != 0 {
                mark_speaker_inactive(&frame.uid_utf16_nul[..no_nul_len], now);
                continue;
            }
            if is_plausible_user_ptr(ctx.local_ps, std::mem::align_of::<usize>()) {
                // SAFETY: Ghost isolation fields verified at `+0x646` / `+0x647`.
                let local_can_hear_ghosts: u8 =
                    unsafe { read_u8_at(ctx.local_ps, OFFSET_PS_CAN_HEAR_GHOSTS) }.unwrap_or(0);
                // SAFETY: Reading `ADH_PlayerState::bIsDeadGhost` (`+0x646`).
                let target_is_ghost: u8 =
                    unsafe { read_u8_at(target_ps, OFFSET_PS_IS_GHOST) }.unwrap_or(0);
                if local_can_hear_ghosts == 0 && target_is_ghost != 0 {
                    mark_speaker_inactive(&frame.uid_utf16_nul[..no_nul_len], now);
                    continue;
                }
            }
        }

        let frame_energy: f32 = pcm_i16_rms_energy(&frame.pcm_i16);
        if has_audible_speech(&frame.pcm_i16) {
            record_active_speaker(
                frame.uid_utf16_nul[..no_nul_len].to_vec(),
                frame_energy,
                now,
            );
        } else {
            decay_existing_speaker_energy(&frame.uid_utf16_nul[..no_nul_len]);
        }

        let pcm_view: TArrayViewI16 = TArrayViewI16 {
            data: frame.pcm_i16.as_ptr(),
            num: sample_len_i32,
            pad: 0,
        };
        // SAFETY: Injecting decoded `48 kHz` mono `i16` PCM directly into Dread Hunger's 3D/2D
        // spatial audio pipeline (`UDH_OnlineVoice::BeforeRecvAudioRendered`).
        unsafe {
            call_before_recv_audio_rendered(
                base,
                &raw const online_voice_slot,
                &raw const sender_fstr,
                &raw const pcm_view,
            );
        }
    }
}
