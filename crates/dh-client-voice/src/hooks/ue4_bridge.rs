use std::ffi::c_void;
use std::sync::atomic::Ordering;

use crate::consts::engine::MAX_UE4_UID_UTF16_LEN;
use crate::consts::ue4::{
    MAX_DEVICE_NAME_UTF16_LEN, MAX_SANE_DELEGATE_LISTENERS, OFFSET_CONTROLLER_PLAYER_STATE,
    OFFSET_DH_GAME_INSTANCE_MESSAGE_BUS, OFFSET_DH_GAME_INSTANCE_ONLINE_VOICE,
    OFFSET_DH_MESSAGE_BUS_ON_VOICE_CHAT_PARTICIPANT_CHANGED, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK,
    OFFSET_MULTICAST_DELEGATE_NUM, OFFSET_NET_DRIVER_SERVER_CONNECTION,
    OFFSET_PS_UNIQUE_NET_ID_PTR, OFFSET_UCLASS_BASE_CHAIN_ARRAY, OFFSET_UCLASS_BASE_CHAIN_DEPTH,
    OFFSET_UOBJECT_CLASS, OFFSET_UWORLD_GAME_STATE, OFFSET_UWORLD_NET_DRIVER,
    OFFSET_UWORLD_OWNING_GAME_INSTANCE, RVA_ADH_GAMESTATE_STATIC_CLASS,
    RVA_ADH_PLAYERSTATE_STATIC_CLASS, RVA_DH_GET_LOCAL_PLAYER_STATE,
    RVA_DH_GET_PS_FROM_UNIQUE_ID_STR, RVA_DH_ONLINE_VOICE_BEFORE_RECV_AUDIO,
    RVA_DH_ONLINE_VOICE_GET_VOICE_CHAT_USER, RVA_DH_ONLINE_VOICE_IS_IN_VOIP_RANGE,
    RVA_FMEMORY_FREE, RVA_GENGINE, RVA_PROCESS_MULTICAST_DELEGATE,
    RVA_UDH_GAMEINSTANCE_STATIC_CLASS, RVA_UGAMEENGINE_GET_GAME_WORLD,
    RVA_UGAMEINSTANCE_GET_FIRST_LOCAL_PC, RVA_UIPNETDRIVER_GET_SOCKET,
    RVA_UIPNETDRIVER_STATIC_CLASS, VTABLE_OFF_UNIQUE_NET_ID_IS_VALID,
    VTABLE_OFF_UNIQUE_NET_ID_TO_STRING, VTABLE_OFF_VOICE_CHAT_GET_INPUT_DEVICE_INFO,
    VTABLE_OFF_VOICE_CHAT_GET_INPUT_MUTED, VTABLE_OFF_VOICE_CHAT_GET_OUTPUT_MUTED,
    VTABLE_OFF_VOICE_CHAT_SET_INPUT_MUTED, VTABLE_OFF_VOICE_CHAT_SET_INPUT_VOLUME,
    VTABLE_OFF_VOICE_CHAT_SET_OUTPUT_MUTED,
};
use crate::hooks::ptr_guard::{
    checked_member_addr, is_plausible_user_addr, is_plausible_user_ptr, read_i32_at, read_u8_at,
    read_user_ptr, read_usize_at, read_vtable_slot,
};
use crate::hooks::ORIG_SET_WANTS_TO_TALK;
use crate::structs::state::MatchContext;
use crate::structs::ue4::{
    BeforeRecvAudioRenderedFn, FMemoryFreeFn, FString, FVoiceChatDeviceInfo, GetAudioMutedFn,
    GetDhPlayerStateFromUniqueIdFn, GetFirstLocalPcFn, GetGameWorldFn, GetInputDeviceInfoFn,
    GetLocalDhPlayerStateFn, GetNetDriverSocketFn, GetPrivateStaticClassFn, GetVoiceChatUserFn,
    IsInVoipRangeFn, ProcessMulticastDelegateFn, SetAudioInputVolumeFn, SetAudioMutedFn,
    SetWantsToTalkFn, TArrayViewI16, UniqueNetIdIsValidFn, UniqueNetIdToStringFn,
};
use crate::structs::wasapi::PreferredCaptureDevice;

/// Reads the local `ADH_PlayerState`'s `FUniqueNetId` string as UTF-8 on the game thread.
pub(crate) unsafe fn query_local_player_uid_utf8(
    base: usize,
    ctx: &MatchContext,
) -> Option<String> {
    if !is_plausible_user_ptr(ctx.local_ps, std::mem::align_of::<usize>()) {
        return None;
    }
    // SAFETY: `APlayerState::UniqueId.UniqueNetId.Object` is at aligned `+0x258`.
    let unique_net_id: *const c_void =
        unsafe { read_user_ptr(ctx.local_ps, OFFSET_PS_UNIQUE_NET_ID_PTR) }.cast_const();
    if unique_net_id.is_null() {
        return None;
    }

    let mut result: Option<String> = None;
    // SAFETY: Converting local `FUniqueNetId` to `FString` and freeing UE4 memory via `FMemory::Free`.
    let _ok: bool = unsafe {
        with_unique_net_id_fstring(base, unique_net_id, |id_fstr: &FString| {
            if let Some(id_utf16) = fstring_to_utf16_vec(id_fstr) {
                let s: String = String::from_utf16_lossy(&id_utf16);
                if !s.is_empty() && !s.contains('\0') && s.len() <= dh_voice_proto::MAX_UID_LEN {
                    result = Some(s);
                }
            }
        })
    };
    result
}

/// Queries Dread Hunger's in-game configured input microphone via `IVoiceChatUser::GetInputDeviceInfo`
/// (`vtable[+0x88]`, verified at `0xEAC162` & `0xA45B40`) and frees both returned `FString` buffers
/// via `FMemory::Free` (`0x10D50F0`).
pub(crate) unsafe fn query_in_game_input_device(
    base: usize,
    online_voice: *mut c_void,
) -> Option<PreferredCaptureDevice> {
    // SAFETY: Querying `UDH_OnlineVoice::GetVoiceChatUser` on the UE4 Game Thread.
    let user: *mut c_void = unsafe { call_get_voice_chat_user(base, online_voice) };
    if !is_plausible_user_ptr(user, std::mem::align_of::<usize>()) {
        return None;
    }
    // SAFETY: Reading verified `IVoiceChatUser::GetInputDeviceInfo` vtable slot (`+0x88`).
    let get_dev_addr: usize =
        unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_GET_INPUT_DEVICE_INFO) }?;
    // SAFETY: Verified `IVoiceChatUser::GetInputDeviceInfo(this, out FVoiceChatDeviceInfo*)` ABI.
    let get_dev_fn: GetInputDeviceInfoFn =
        unsafe { std::mem::transmute::<usize, GetInputDeviceInfoFn>(get_dev_addr) };

    let mut info: FVoiceChatDeviceInfo = FVoiceChatDeviceInfo {
        display_name: FString {
            data: std::ptr::null_mut(),
            num: 0,
            max: 0,
        },
        id: FString {
            data: std::ptr::null_mut(),
            num: 0,
            max: 0,
        },
    };
    // SAFETY: Populates `info.display_name` (`+0x00`) and `info.id` (`+0x10`) using UE4 `FMemory`.
    let _out: *mut FVoiceChatDeviceInfo = unsafe { get_dev_fn(user, &raw mut info) };

    // SAFETY: Reading bounded UTF-16 slices before releasing UE4 allocations below.
    let display_name: String =
        unsafe { fstring_to_utf16_vec_bounded(&info.display_name, MAX_DEVICE_NAME_UTF16_LEN) }
            .map_or_else(String::new, |u16s: Vec<u16>| {
                String::from_utf16_lossy(&u16s)
            });
    // SAFETY: Reading bounded UTF-16 slice for MMDevice ID before releasing UE4 allocation.
    let device_id: String =
        unsafe { fstring_to_utf16_vec_bounded(&info.id, MAX_DEVICE_NAME_UTF16_LEN) }
            .map_or_else(String::new, |u16s: Vec<u16>| {
                String::from_utf16_lossy(&u16s)
            });

    // SAFETY: Freeing both `FString::data` buffers via UE4's `FMemory::Free` (`0x10D50F0`).
    unsafe {
        free_ue4_fstring(base, &info.id);
        free_ue4_fstring(base, &info.display_name);
    }

    if device_id.trim().is_empty() && display_name.trim().is_empty() {
        None
    } else {
        Some(PreferredCaptureDevice {
            device_id,
            display_name,
        })
    }
}

/// Mutes EOS RTC input/output devices and zeros input volume via `IVoiceChatUser`.
pub(crate) unsafe fn silence_eos_voice_chat_user(base: usize, online_voice: *mut c_void) {
    // SAFETY: Querying `UDH_OnlineVoice::GetVoiceChatUser`.
    let user: *mut c_void = unsafe { call_get_voice_chat_user(base, online_voice) };
    if !is_plausible_user_ptr(user, std::mem::align_of::<usize>()) {
        return;
    }
    // SAFETY: Reading verified `IVoiceChatUser::SetAudioInputDeviceMuted` (`+0x38`).
    let Some(in_mute_addr): Option<usize> =
        (unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_SET_INPUT_MUTED) })
    else {
        return;
    };
    // SAFETY: Reading verified `IVoiceChatUser::SetAudioOutputDeviceMuted` (`+0x40`).
    let Some(out_mute_addr): Option<usize> =
        (unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_SET_OUTPUT_MUTED) })
    else {
        return;
    };
    // SAFETY: Reading verified `IVoiceChatUser::SetAudioInputVolume` (`+0x18`).
    let Some(in_vol_addr): Option<usize> =
        (unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_SET_INPUT_VOLUME) })
    else {
        return;
    };
    // SAFETY: Invoking `SetAudioInputDeviceMuted(true)`, `SetAudioOutputDeviceMuted(true)`, and
    // `SetAudioInputVolume(0.0)` via verified `FEOSPlusVoiceChatUser` vtable offsets.
    unsafe {
        let set_in_muted: SetAudioMutedFn =
            std::mem::transmute::<usize, SetAudioMutedFn>(in_mute_addr);
        let set_out_muted: SetAudioMutedFn =
            std::mem::transmute::<usize, SetAudioMutedFn>(out_mute_addr);
        let set_in_vol: SetAudioInputVolumeFn =
            std::mem::transmute::<usize, SetAudioInputVolumeFn>(in_vol_addr);
        set_in_muted(user, 1);
        set_out_muted(user, 1);
        set_in_vol(user, 0.0);
    }
}

/// Re-mutes EOS RTC devices if UE4 unmuted them during a Dedicated Server match.
pub(crate) unsafe fn reassert_eos_muted_if_needed(base: usize, online_voice: *mut c_void) {
    // SAFETY: Querying `UDH_OnlineVoice::GetVoiceChatUser`.
    let user: *mut c_void = unsafe { call_get_voice_chat_user(base, online_voice) };
    if !is_plausible_user_ptr(user, std::mem::align_of::<usize>()) {
        return;
    }
    // SAFETY: Reading verified `IVoiceChatUser::GetAudioInputDeviceMuted` (`+0x48`).
    let Some(get_in_addr): Option<usize> =
        (unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_GET_INPUT_MUTED) })
    else {
        return;
    };
    // SAFETY: Reading verified `IVoiceChatUser::GetAudioOutputDeviceMuted` (`+0x50`).
    let Some(get_out_addr): Option<usize> =
        (unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_GET_OUTPUT_MUTED) })
    else {
        return;
    };
    // SAFETY: Invoking verified `IVoiceChatUser` getter methods.
    unsafe {
        let get_in_muted: GetAudioMutedFn =
            std::mem::transmute::<usize, GetAudioMutedFn>(get_in_addr);
        let get_out_muted: GetAudioMutedFn =
            std::mem::transmute::<usize, GetAudioMutedFn>(get_out_addr);
        if get_in_muted(user) == 0 || get_out_muted(user) == 0 {
            silence_eos_voice_chat_user(base, online_voice);
        }
    }
}

/// Unmutes EOS RTC devices and restores Toggle-to-Talk state when returning to Lobby/Menu.
pub(crate) unsafe fn restore_eos_voice_chat_user(base: usize, online_voice: *mut c_void) {
    // SAFETY: Querying `UDH_OnlineVoice::GetVoiceChatUser`.
    let user: *mut c_void = unsafe { call_get_voice_chat_user(base, online_voice) };
    if is_plausible_user_ptr(user, std::mem::align_of::<usize>()) {
        // SAFETY: Reading verified `IVoiceChatUser::SetAudioInputDeviceMuted` vtable slot (`+0x38`).
        let in_addr_opt: Option<usize> =
            unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_SET_INPUT_MUTED) };
        // SAFETY: Reading verified `IVoiceChatUser::SetAudioOutputDeviceMuted` vtable slot (`+0x40`).
        let out_addr_opt: Option<usize> =
            unsafe { read_vtable_slot(user, VTABLE_OFF_VOICE_CHAT_SET_OUTPUT_MUTED) };
        if let (Some(in_addr), Some(out_addr)) = (in_addr_opt, out_addr_opt) {
            // SAFETY: Unmuting EOS RTC input/output devices upon returning to Lobby/Menu.
            unsafe {
                let set_in_muted: SetAudioMutedFn =
                    std::mem::transmute::<usize, SetAudioMutedFn>(in_addr);
                let set_out_muted: SetAudioMutedFn =
                    std::mem::transmute::<usize, SetAudioMutedFn>(out_addr);
                set_in_muted(user, 0);
                set_out_muted(user, 0);
            }
        }
    }

    // If Toggle-to-Talk is enabled (`bWantsToTalk != 0`), re-apply via vanilla `SetWantsToTalk`
    // so Lobby EOS voice immediately resumes transmitting without re-toggling the key.
    // SAFETY: `UDH_OnlineVoice::bWantsToTalk` is verified at `+0x80`.
    let wants: u8 =
        unsafe { read_u8_at(online_voice, OFFSET_DH_ONLINE_VOICE_WANTS_TO_TALK) }.unwrap_or(0);
    if wants != 0 {
        let orig_addr: usize = ORIG_SET_WANTS_TO_TALK.load(Ordering::Acquire);
        if is_plausible_user_addr(orig_addr, 1) {
            // SAFETY: `orig_addr` points to our verified `RX` original-call trampoline.
            let orig_fn: SetWantsToTalkFn =
                unsafe { std::mem::transmute::<usize, SetWantsToTalkFn>(orig_addr) };
            // SAFETY: Restoring vanilla EOS input volume for active Toggle-to-Talk in Lobby.
            unsafe {
                orig_fn(online_voice, 1);
            }
        }
    }
}

/// Collects live UE4 Dedicated Server match pointers, or `None` when in Lobby/Menu.
pub(crate) unsafe fn query_match_context(base: usize) -> Option<MatchContext> {
    // SAFETY: Reading active `UWorld*` from `GEngine` on the game thread.
    let world: *mut c_void = unsafe { get_game_world(base) };
    if !is_plausible_user_ptr(world, std::mem::align_of::<usize>()) {
        return None;
    }

    // SAFETY: `UWorld::NetDriver` is at aligned `+0x38`.
    let net_driver: *mut c_void = unsafe { read_user_ptr(world, OFFSET_UWORLD_NET_DRIVER) };
    if !is_plausible_user_ptr(net_driver, std::mem::align_of::<usize>()) {
        return None;
    }

    // SAFETY: `UNetDriver::ServerConnection` is at aligned `+0x88`.
    let server_conn: *mut c_void =
        unsafe { read_user_ptr(net_driver, OFFSET_NET_DRIVER_SERVER_CONNECTION) };
    if !is_plausible_user_ptr(server_conn, std::mem::align_of::<usize>()) {
        return None;
    }

    // SAFETY: `UWorld::GameState` is at aligned `+0x120`.
    let game_state: *mut c_void = unsafe { read_user_ptr(world, OFFSET_UWORLD_GAME_STATE) };
    if !is_plausible_user_ptr(game_state, std::mem::align_of::<usize>()) {
        return None;
    }

    // SAFETY: Verify `GameState->IsA(ADH_GameState::StaticClass())` (excludes `ADH_LobbyGameState`).
    if !unsafe { uobject_is_a(base, game_state, RVA_ADH_GAMESTATE_STATIC_CLASS) } {
        return None;
    }

    // SAFETY: `UWorld::OwningGameInstance` is at aligned `+0x180`.
    let game_instance: *mut c_void =
        unsafe { read_user_ptr(world, OFFSET_UWORLD_OWNING_GAME_INSTANCE) };
    if !is_plausible_user_ptr(game_instance, std::mem::align_of::<usize>()) {
        return None;
    }
    // SAFETY: Verify `OwningGameInstance->IsA(UDH_GameInstance::StaticClass())`.
    if !unsafe { uobject_is_a(base, game_instance, RVA_UDH_GAMEINSTANCE_STATIC_CLASS) } {
        return None;
    }

    // SAFETY: `UDH_GameInstance::MessageBus` is verified at aligned `+0x518`.
    let message_bus: *mut c_void =
        unsafe { read_user_ptr(game_instance, OFFSET_DH_GAME_INSTANCE_MESSAGE_BUS) };

    // SAFETY: `UDH_GameInstance::OnlineVoice` is verified at aligned `+0x520`.
    let online_voice: *mut c_void =
        unsafe { read_user_ptr(game_instance, OFFSET_DH_GAME_INSTANCE_ONLINE_VOICE) };

    // Resolve the exact `FSocketBSD*` owned by `UIpNetDriver::GetSocket()` (`0x909B80`).
    // SAFETY: Verifying `NetDriver->IsA(UIpNetDriver::StaticClass())` before invoking `GetSocket`.
    let game_socket_ptr: usize =
        if unsafe { uobject_is_a(base, net_driver, RVA_UIPNETDRIVER_STATIC_CLASS) } {
            // SAFETY: `net_driver` is a verified `UIpNetDriver*` on the game thread.
            let sock: *mut c_void = unsafe { call_ip_net_driver_get_socket(base, net_driver) };
            if is_plausible_user_ptr(sock, std::mem::align_of::<usize>()) {
                sock as usize
            } else {
                0
            }
        } else {
            0
        };

    // SAFETY: `UGameInstance::GetFirstLocalPlayerController(gi, nullptr)` (`0x29054E0`).
    let local_controller: *mut c_void = unsafe { call_get_first_local_pc(base, game_instance) };
    let local_player_state: *mut c_void =
        if is_plausible_user_ptr(local_controller, std::mem::align_of::<usize>()) {
            // SAFETY: `AController::PlayerState` is verified at aligned `+0x228`.
            let ps: *mut c_void =
                unsafe { read_user_ptr(local_controller, OFFSET_CONTROLLER_PLAYER_STATE) };
            if is_plausible_user_ptr(ps, std::mem::align_of::<usize>())
                // SAFETY: Verify `PlayerState->IsA(ADH_PlayerState::StaticClass())`.
                && unsafe { uobject_is_a(base, ps, RVA_ADH_PLAYERSTATE_STATIC_CLASS) }
            {
                ps
            } else {
                std::ptr::null_mut()
            }
        } else {
            std::ptr::null_mut()
        };

    Some(MatchContext {
        world,
        game_instance,
        message_bus,
        online_voice,
        local_pc: local_controller,
        local_ps: local_player_state,
        game_socket_ptr,
    })
}

/// Resolves the active `UDH_OnlineVoice*` from the current `UWorld` in any game mode.
pub(crate) unsafe fn query_any_online_voice(base: usize) -> Option<*mut c_void> {
    // SAFETY: Reading active `UWorld*` from `GEngine` on the game thread.
    let world: *mut c_void = unsafe { get_game_world(base) };
    if !is_plausible_user_ptr(world, std::mem::align_of::<usize>()) {
        return None;
    }
    // SAFETY: `UWorld::OwningGameInstance` is at aligned `+0x180`.
    let game_instance: *mut c_void =
        unsafe { read_user_ptr(world, OFFSET_UWORLD_OWNING_GAME_INSTANCE) };
    if !is_plausible_user_ptr(game_instance, std::mem::align_of::<usize>()) {
        return None;
    }
    // SAFETY: Verify `OwningGameInstance->IsA(UDH_GameInstance::StaticClass())`.
    if !unsafe { uobject_is_a(base, game_instance, RVA_UDH_GAMEINSTANCE_STATIC_CLASS) } {
        return None;
    }
    // SAFETY: `UDH_GameInstance::OnlineVoice` is verified at aligned `+0x520`.
    let online_voice: *mut c_void =
        unsafe { read_user_ptr(game_instance, OFFSET_DH_GAME_INSTANCE_ONLINE_VOICE) };
    if is_plausible_user_ptr(online_voice, std::mem::align_of::<usize>()) {
        Some(online_voice)
    } else {
        None
    }
}

/// Queries `GEngine->GetGameWorld()` on the UE4 Game Thread.
unsafe fn get_game_world(base: usize) -> *mut c_void {
    let Some(gengine_addr): Option<usize> = base.checked_add(RVA_GENGINE) else {
        return std::ptr::null_mut();
    };
    if !is_plausible_user_addr(gengine_addr, std::mem::align_of::<*mut c_void>()) {
        return std::ptr::null_mut();
    }
    // SAFETY: `GEngine` is a verified aligned global pointer inside the main client image.
    let engine: *mut c_void = unsafe { *(gengine_addr as *const *mut c_void) };
    if !is_plausible_user_ptr(engine, std::mem::align_of::<usize>()) {
        return std::ptr::null_mut();
    }
    let Some(fn_addr): Option<usize> = base.checked_add(RVA_UGAMEENGINE_GET_GAME_WORLD) else {
        return std::ptr::null_mut();
    };
    // SAFETY: Verified `UGameEngine::GetGameWorld` address and signature.
    let get_world_fn: GetGameWorldFn =
        unsafe { std::mem::transmute::<usize, GetGameWorldFn>(fn_addr) };
    // SAFETY: Querying the active game `UWorld*` from `GEngine` on the game thread.
    unsafe { get_world_fn(engine) }
}

/// Checks whether `obj` is an instance of the `UClass` identified by `static_class_rva`.
unsafe fn uobject_is_a(base: usize, obj: *const c_void, static_class_rva: usize) -> bool {
    if !is_plausible_user_ptr(obj, std::mem::align_of::<usize>()) {
        return false;
    }
    let Some(cls_fn_addr): Option<usize> = base.checked_add(static_class_rva) else {
        return false;
    };
    // SAFETY: Calling UE4 `T::GetPrivateStaticClass()`.
    let get_cls_fn: GetPrivateStaticClassFn =
        unsafe { std::mem::transmute::<usize, GetPrivateStaticClassFn>(cls_fn_addr) };
    // SAFETY: Returns singleton `UClass*` for the requested class.
    let target_cls: *mut c_void = unsafe { get_cls_fn() };
    if !is_plausible_user_ptr(target_cls, std::mem::align_of::<usize>()) {
        return false;
    }

    // SAFETY: Reading `UObjectBase::ClassPrivate` (`+0x10`).
    let obj_cls: *const c_void = unsafe { read_user_ptr(obj, OFFSET_UOBJECT_CLASS) }.cast_const();
    if !is_plausible_user_ptr(obj_cls, std::mem::align_of::<usize>()) {
        return false;
    }

    // SAFETY: `FStructBaseChain` depth (`i32` at aligned `+0x38`).
    let Some(target_depth): Option<i32> =
        (unsafe { read_i32_at(target_cls, OFFSET_UCLASS_BASE_CHAIN_DEPTH) })
    else {
        return false;
    };
    // SAFETY: Reading `obj_cls` base chain depth (`+0x38`).
    let Some(obj_depth): Option<i32> =
        (unsafe { read_i32_at(obj_cls, OFFSET_UCLASS_BASE_CHAIN_DEPTH) })
    else {
        return false;
    };
    if target_depth < 0 || target_depth > obj_depth {
        return false;
    }
    let Ok(depth_idx): Result<usize, std::num::TryFromIntError> = usize::try_from(target_depth)
    else {
        return false;
    };
    // SAFETY: Reading `obj_cls->StructBaseChainArray` (`+0x30`).
    let chain_arr: *const c_void =
        unsafe { read_user_ptr(obj_cls, OFFSET_UCLASS_BASE_CHAIN_ARRAY) }.cast_const();
    if !is_plausible_user_ptr(chain_arr, std::mem::align_of::<usize>()) {
        return false;
    }
    let Some(entry_byte_off): Option<usize> = depth_idx.checked_mul(std::mem::size_of::<usize>())
    else {
        return false;
    };
    // SAFETY: `depth_idx <= obj_depth`, so `chain_arr + entry_byte_off` is in bounds.
    let Some(chain_entry): Option<usize> = (unsafe { read_usize_at(chain_arr, entry_byte_off) })
    else {
        return false;
    };
    let expected_chain_ptr: usize =
        (target_cls as usize).wrapping_add(OFFSET_UCLASS_BASE_CHAIN_ARRAY);
    chain_entry == expected_chain_ptr
}

/// Invokes `FUniqueNetId::IsValid()` through its verified vtable slot.
unsafe fn call_unique_net_id_is_valid(unique_id: *const c_void) -> bool {
    // SAFETY: Reading `FUniqueNetId::IsValid()` (`vtable[+0x28]`).
    let Some(fn_addr): Option<usize> =
        (unsafe { read_vtable_slot(unique_id, VTABLE_OFF_UNIQUE_NET_ID_IS_VALID) })
    else {
        return false;
    };
    // SAFETY: Verified `FUniqueNetId::IsValid` signature.
    let is_valid_fn: UniqueNetIdIsValidFn =
        unsafe { std::mem::transmute::<usize, UniqueNetIdIsValidFn>(fn_addr) };
    // SAFETY: Calling `IsValid()` on live `FUniqueNetId`.
    unsafe { is_valid_fn(unique_id) != 0 }
}

/// Converts `unique_id` to an `FString`, passes it to `func`, and frees it via `FMemory::Free`.
pub(crate) unsafe fn with_unique_net_id_fstring<F>(
    base: usize,
    unique_id: *const c_void,
    func: F,
) -> bool
where
    F: FnOnce(&FString),
{
    if !is_plausible_user_ptr(unique_id, std::mem::align_of::<usize>()) {
        return false;
    }
    // SAFETY: `unique_id` is a verified user-space `const FUniqueNetId*`.
    if !unsafe { call_unique_net_id_is_valid(unique_id) } {
        return false;
    }
    // SAFETY: Reading `FUniqueNetId::ToString(FString* out)` (`vtable[+0x30]`).
    let Some(to_str_addr): Option<usize> =
        (unsafe { read_vtable_slot(unique_id, VTABLE_OFF_UNIQUE_NET_ID_TO_STRING) })
    else {
        return false;
    };
    // SAFETY: Verified `FUniqueNetId::ToString` signature.
    let to_str_fn: UniqueNetIdToStringFn =
        unsafe { std::mem::transmute::<usize, UniqueNetIdToStringFn>(to_str_addr) };

    let mut fstr: FString = FString {
        data: std::ptr::null_mut(),
        num: 0,
        max: 0,
    };
    // SAFETY: Populates `fstr` using UE4's `FMemory` allocator.
    let _out: *mut FString = unsafe { to_str_fn(unique_id, &raw mut fstr) };

    let valid: bool = is_plausible_user_ptr(fstr.data, std::mem::align_of::<u16>())
        && fstr.num > 1
        && fstr.max >= fstr.num;
    if valid {
        func(&fstr);
    }

    // SAFETY: Freeing UE4-allocated `FString::data` buffer exactly once via `FMemory::Free`.
    unsafe {
        free_ue4_fstring(base, &fstr);
    }
    valid
}

/// Releases an `FString`'s UE4 heap buffer via `FMemory::Free` (`0x10D50F0`) when non-null.
unsafe fn free_ue4_fstring(base: usize, fstr: &FString) {
    if is_plausible_user_ptr(fstr.data, 1) {
        if let Some(free_addr) = base.checked_add(RVA_FMEMORY_FREE) {
            // SAFETY: Verified `FMemory::Free` signature.
            let free_fn: FMemoryFreeFn =
                unsafe { std::mem::transmute::<usize, FMemoryFreeFn>(free_addr) };
            // SAFETY: Freeing UE4-allocated `FString::data` buffer exactly once.
            unsafe {
                free_fn(fstr.data.cast::<c_void>());
            }
        }
    }
}

/// Validates and copies a live UE4 `FString` into an owned UTF-16 `Vec<u16>` (excluding trailing NUL)
/// bounded by `max_utf16_len`.
///
/// # Safety
/// If `fstr.data` passes user-space pointer and length checks, it must point to at least
/// `fstr.num` readable UTF-16 code units.
#[must_use]
pub unsafe fn fstring_to_utf16_vec_bounded(
    fstr: &FString,
    max_utf16_len: usize,
) -> Option<Vec<u16>> {
    if !is_plausible_user_ptr(fstr.data, std::mem::align_of::<u16>())
        || fstr.num <= 1
        || fstr.max < fstr.num
    {
        return None;
    }
    let char_len: usize = usize::try_from(fstr.num - 1).ok()?;
    if char_len == 0 || char_len > max_utf16_len {
        return None;
    }
    let byte_len: usize = char_len.checked_mul(std::mem::size_of::<u16>())?;
    let end_addr: usize = (fstr.data as usize).checked_add(byte_len)?;
    if !is_plausible_user_addr(end_addr, 1) {
        return None;
    }
    // SAFETY: `fstr.data` holds `fstr.num` UTF-16 code units (last unit is trailing NUL).
    let slice: &[u16] = unsafe { std::slice::from_raw_parts(fstr.data, char_len) };
    Some(slice.to_vec())
}

/// Validates and copies a live UE4 `FString` into an owned UTF-16 `Vec<u16>` (excluding trailing NUL).
///
/// Rejects null/unaligned/out-of-range pointers, `num <= 1`, `max < num`, or lengths exceeding
/// `MAX_UE4_UID_UTF16_LEN`.
///
/// # Safety
/// If `fstr.data` passes user-space pointer and length checks, it must point to at least
/// `fstr.num` readable UTF-16 code units.
#[must_use]
pub unsafe fn fstring_to_utf16_vec(fstr: &FString) -> Option<Vec<u16>> {
    // SAFETY: Forwarding to bounded UTF-16 validator with UID length cap.
    unsafe { fstring_to_utf16_vec_bounded(fstr, MAX_UE4_UID_UTF16_LEN) }
}

/// Calls `UIpNetDriver::GetSocket()` to obtain the active game `FSocketBSD*`.
unsafe fn call_ip_net_driver_get_socket(base: usize, net_driver: *mut c_void) -> *mut c_void {
    let Some(addr): Option<usize> = base.checked_add(RVA_UIPNETDRIVER_GET_SOCKET) else {
        return std::ptr::null_mut();
    };
    // SAFETY: Verified `UIpNetDriver::GetSocket` address & signature.
    let func: GetNetDriverSocketFn =
        unsafe { std::mem::transmute::<usize, GetNetDriverSocketFn>(addr) };
    // SAFETY: `net_driver` was verified via `IsA(UIpNetDriver::StaticClass())`.
    unsafe { func(net_driver) }
}

/// Calls `UGameInstance::GetFirstLocalPlayerController()` with a null world filter.
unsafe fn call_get_first_local_pc(base: usize, game_instance: *mut c_void) -> *mut c_void {
    let Some(addr): Option<usize> = base.checked_add(RVA_UGAMEINSTANCE_GET_FIRST_LOCAL_PC) else {
        return std::ptr::null_mut();
    };
    // SAFETY: Verified `UGameInstance::GetFirstLocalPlayerController` address & signature.
    let func: GetFirstLocalPcFn = unsafe { std::mem::transmute::<usize, GetFirstLocalPcFn>(addr) };
    // SAFETY: Passing live `UGameInstance*` and null world filter (identical to `GetLocalDHPlayerState`).
    unsafe { func(game_instance, std::ptr::null_mut()) }
}

/// Calls `UDH_OnlineVoice::GetVoiceChatUser()` to fetch the underlying `IVoiceChatUser*`.
unsafe fn call_get_voice_chat_user(base: usize, online_voice: *mut c_void) -> *mut c_void {
    if !is_plausible_user_ptr(online_voice, std::mem::align_of::<usize>()) {
        return std::ptr::null_mut();
    }
    let Some(addr): Option<usize> = base.checked_add(RVA_DH_ONLINE_VOICE_GET_VOICE_CHAT_USER)
    else {
        return std::ptr::null_mut();
    };
    // SAFETY: Verified `UDH_OnlineVoice::GetVoiceChatUser` address & signature.
    let func: GetVoiceChatUserFn =
        unsafe { std::mem::transmute::<usize, GetVoiceChatUserFn>(addr) };
    // SAFETY: Invoking `GetVoiceChatUser` on live `UDH_OnlineVoice*`.
    unsafe { func(online_voice) }
}

/// Feeds decoded remote `48 kHz` mono PCM into `UDH_OnlineVoice::BeforeRecvAudioRendered`.
pub(crate) unsafe fn call_before_recv_audio_rendered(
    base: usize,
    online_voice_slot: *const *mut c_void,
    sender_id_str: *const FString,
    pcm_samples: *const TArrayViewI16,
) {
    let Some(addr): Option<usize> = base.checked_add(RVA_DH_ONLINE_VOICE_BEFORE_RECV_AUDIO) else {
        return;
    };
    // SAFETY: Verified `UDH_OnlineVoice::BeforeRecvAudioRendered` address & signature (`rcx = UDH_OnlineVoice**`).
    let func: BeforeRecvAudioRenderedFn =
        unsafe { std::mem::transmute::<usize, BeforeRecvAudioRenderedFn>(addr) };
    // SAFETY: Feeding 48 kHz mono `i16` PCM directly into Dread Hunger's 3D/2D spatial audio pipeline.
    unsafe {
        func(online_voice_slot, sender_id_str, pcm_samples);
    }
}

/// Resolves an `ADH_PlayerState*` from a string unique ID via `UDH_GameplayStatics`.
pub(crate) unsafe fn call_get_dh_ps_from_unique_id(
    base: usize,
    unique_id_str: *const FString,
    world_ctx: *mut c_void,
) -> *mut c_void {
    let Some(addr): Option<usize> = base.checked_add(RVA_DH_GET_PS_FROM_UNIQUE_ID_STR) else {
        return std::ptr::null_mut();
    };
    // SAFETY: Verified `UDH_GameplayStatics::GetDHPlayerStateFromStringUniqueId` address & signature.
    let func: GetDhPlayerStateFromUniqueIdFn =
        unsafe { std::mem::transmute::<usize, GetDhPlayerStateFromUniqueIdFn>(addr) };
    // SAFETY: Resolving `ADH_PlayerState*` from `"SteamID|EOS_PUID"` string on game thread.
    unsafe { func(unique_id_str, world_ctx) }
}

/// Queries the local `ADH_PlayerState*` via `UDH_GameplayStatics::GetLocalDHPlayerState`.
pub(crate) unsafe fn call_get_local_dh_player_state(
    base: usize,
    world_ctx: *mut c_void,
) -> *mut c_void {
    let Some(addr): Option<usize> = base.checked_add(RVA_DH_GET_LOCAL_PLAYER_STATE) else {
        return std::ptr::null_mut();
    };
    // SAFETY: Verified `UDH_GameplayStatics::GetLocalDHPlayerState` address & signature.
    let func: GetLocalDhPlayerStateFn =
        unsafe { std::mem::transmute::<usize, GetLocalDhPlayerStateFn>(addr) };
    // SAFETY: Querying local `ADH_PlayerState*` on game thread.
    unsafe { func(world_ctx) }
}

/// Queries `UDH_OnlineVoice::IsInVoipRange` for a remote `ADH_PlayerState*`.
pub(crate) unsafe fn call_is_in_voip_range(
    base: usize,
    online_voice: *mut c_void,
    player_state: *mut c_void,
    max_range: f32,
) -> u8 {
    let Some(addr): Option<usize> = base.checked_add(RVA_DH_ONLINE_VOICE_IS_IN_VOIP_RANGE) else {
        return 1;
    };
    // SAFETY: Verified `UDH_OnlineVoice::IsInVoipRange` address & signature.
    let func: IsInVoipRangeFn = unsafe { std::mem::transmute::<usize, IsInVoipRangeFn>(addr) };
    // SAFETY: Querying native 3D VOIP hearing range for speaking indicator UI.
    unsafe { func(online_voice, player_state, max_range) }
}

/// Fires `UDH_MessageBus::OnVoiceChatParticipantChangedDelegate` for ESC-menu speaker icons.
pub(crate) unsafe fn call_broadcast_voice_chat_participant_changed(
    base: usize,
    message_bus: *mut c_void,
    participant_id_str: *mut FString,
) {
    if !is_plausible_user_ptr(message_bus, std::mem::align_of::<usize>())
        || !is_plausible_user_ptr(participant_id_str, std::mem::align_of::<FString>())
    {
        return;
    }
    // SAFETY: `UDH_MessageBus::OnVoiceChatParticipantChangedDelegate` is verified at `+0x398`.
    let Some(delegate_addr): Option<usize> = checked_member_addr(
        message_bus,
        OFFSET_DH_MESSAGE_BUS_ON_VOICE_CHAT_PARTICIPANT_CHANGED,
        std::mem::align_of::<usize>(),
    ) else {
        return;
    };
    let delegate_ptr: *mut c_void = delegate_addr as *mut c_void;
    // SAFETY: `InvocationList.ArrayNum` (`i32`) is verified at delegate offset `+0x08`.
    let Some(listener_count): Option<i32> =
        (unsafe { read_i32_at(delegate_ptr, OFFSET_MULTICAST_DELEGATE_NUM) })
    else {
        return;
    };
    if listener_count <= 0 || listener_count > MAX_SANE_DELEGATE_LISTENERS {
        return;
    }
    let Some(addr): Option<usize> = base.checked_add(RVA_PROCESS_MULTICAST_DELEGATE) else {
        return;
    };
    // SAFETY: Verified `TMulticastScriptDelegate<FWeakObjectPtr>::ProcessMulticastDelegate<UObject>`
    // address (`0x7619D0`) and 2-pointer Win64 ABI signature matching `0x140EA001B`.
    let func: ProcessMulticastDelegateFn =
        unsafe { std::mem::transmute::<usize, ProcessMulticastDelegateFn>(addr) };
    // SAFETY: Firing multicast delegate on the UE4 Game Thread with live stack `FString` parameter.
    unsafe {
        func(delegate_ptr, participant_id_str.cast::<c_void>());
    }
}
