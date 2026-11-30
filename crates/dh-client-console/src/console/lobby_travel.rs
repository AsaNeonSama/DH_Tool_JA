use std::net::{Ipv4Addr, Ipv6Addr};
#[cfg(windows)]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(windows)]
use crate::console::{is_plausible_user_addr, loaded_module_base};
use crate::consts::ue4::{
    LOCALHOST_IPV4, LOCALHOST_NAME, MAX_DNS_HOSTNAME_LEN, MAX_DNS_LABEL_LEN,
    UNREAL_URL_SCHEME_PREFIX,
};
#[cfg(windows)]
use crate::consts::ue4::{
    MAX_OPEN_CMD_WIDE_LEN, OFFSET_ONLINE_SESSION_IS_DESTROYING,
    OFFSET_ONLINE_SESSION_IS_TRAVELING_TO_SESSION, RVA_FOUTPUTDEVICE_LOG,
    RVA_GAME_INSTANCE_GET_INSTANCE, RVA_GAME_INSTANCE_RESET_URI, RVA_IS_LOBBY_MAP,
    RVA_ONLINE_SESSION_GET_INSTANCE, RVA_ONLINE_SESSION_HAS_SESSION,
    RVA_ONLINE_SESSION_IS_SESSION_OWNER, RVA_ONLINE_SESSION_SET_URI, SIG_FOUTPUTDEVICE_LOG,
    SIG_GAME_INSTANCE_GET_INSTANCE, SIG_GAME_INSTANCE_RESET_URI, SIG_IS_LOBBY_MAP,
    SIG_ONLINE_SESSION_GET_INSTANCE, SIG_ONLINE_SESSION_HAS_SESSION,
    SIG_ONLINE_SESSION_IS_SESSION_OWNER, SIG_ONLINE_SESSION_SET_URI,
};
#[cfg(windows)]
use crate::logger::log_line;
#[cfg(windows)]
use crate::patcher::verify_image_signature;
use crate::structs::ue4::OpenNetworkTarget;
#[cfg(windows)]
use crate::structs::ue4::UeFString;

/// Original-call trampoline address for `UEngine::HandleOpenCommand`.
#[cfg(windows)]
static ORIG_UENGINE_HANDLE_OPEN_COMMAND: AtomicUsize = AtomicUsize::new(0);
/// Original-call trampoline address for `UEngine::HandleTravelCommand`.
#[cfg(windows)]
static ORIG_UENGINE_HANDLE_TRAVEL_COMMAND: AtomicUsize = AtomicUsize::new(0);

/// Registers the original-call trampoline address for `UEngine::HandleOpenCommand`.
#[cfg(windows)]
pub(crate) fn set_orig_uengine_handle_open_command(addr: usize) {
    ORIG_UENGINE_HANDLE_OPEN_COMMAND.store(addr, Ordering::Release);
}

/// Registers the original-call trampoline address for `UEngine::HandleTravelCommand`.
#[cfg(windows)]
pub(crate) fn set_orig_uengine_handle_travel_command(addr: usize) {
    ORIG_UENGINE_HANDLE_TRAVEL_COMMAND.store(addr, Ordering::Release);
}

/// Parses an EOS-compatible `host:port` dedicated-server target from the argument string
/// passed to `UEngine::HandleOpenCommand` / `UEngine::HandleTravelCommand`.
///
/// Returns `None` for local map names (`MenuLobby`, `Expanse_Persistent`, `/Game/...`),
/// malformed inputs, unsupported URI schemes (`http://`, `STEAM:...`, `EOS:...`), and
/// dotless hosts/pure IPv6 literals (`[::1]:7895`) that vanilla `UDH_GameInstance::ConnectToURI`
/// (`0xE007E3`) cannot route without `.` (except `localhost`, which normalizes to `127.0.0.1`).
#[must_use]
pub fn parse_open_network_target(cmd: &str) -> Option<OpenNetworkTarget> {
    let first_token: &str = cmd.trim().split_ascii_whitespace().next()?;
    let unquoted: &str = strip_matching_quotes(first_token);
    if unquoted.is_empty() || unquoted.starts_with('/') || unquoted.starts_with('\\') {
        return None;
    }

    let without_scheme: &str = strip_optional_unreal_scheme(unquoted)?;
    let authority: &str = without_scheme.split(['?', '/', '#']).next()?;
    if authority.is_empty() {
        return None;
    }

    if let Some(after_open_bracket) = authority.strip_prefix('[') {
        let (ipv6_inner, port_str): (&str, &str) = after_open_bracket.split_once("]:")?;
        let port: u16 = parse_valid_port(port_str)?;
        // Vanilla `UDH_GameInstance::ConnectToURI` (`0xE007E3`) requires `.` (or `EOS` prefix) to
        // pass the URI verbatim to `SetClientTravel`; dotless IPv6 falls through to vanilla `open`.
        if !ipv6_inner.contains('.') || ipv6_inner.parse::<Ipv6Addr>().is_err() {
            return None;
        }
        return Some(OpenNetworkTarget {
            host: format!("[{ipv6_inner}]"),
            port,
        });
    }

    let (raw_host, port_str): (&str, &str) = authority.split_once(':')?;
    if port_str.contains(':') {
        return None;
    }
    let port: u16 = parse_valid_port(port_str)?;

    if raw_host.eq_ignore_ascii_case(LOCALHOST_NAME) {
        return Some(OpenNetworkTarget {
            host: String::from(LOCALHOST_IPV4),
            port,
        });
    }

    if raw_host.parse::<Ipv4Addr>().is_ok() || is_valid_dotted_domain(raw_host) {
        return Some(OpenNetworkTarget {
            host: raw_host.to_owned(),
            port,
        });
    }

    None
}

/// Removes one pair of matching surrounding ASCII double quotes when present.
fn strip_matching_quotes(token: &str) -> &str {
    if token.len() >= 2 && token.starts_with('"') && token.ends_with('"') {
        &token[1..token.len() - 1]
    } else {
        token
    }
}

/// Strips an optional case-insensitive `unreal://` scheme prefix and rejects any other `scheme://`.
fn strip_optional_unreal_scheme(token: &str) -> Option<&str> {
    if let Some((_scheme, rest)) = token.split_once("://") {
        let prefix_len: usize = UNREAL_URL_SCHEME_PREFIX.len();
        let prefix: &str = token.get(..prefix_len)?;
        if prefix.eq_ignore_ascii_case(UNREAL_URL_SCHEME_PREFIX) {
            Some(rest)
        } else {
            None
        }
    } else {
        Some(token)
    }
}

/// Parses a non-zero decimal TCP/UDP port (`1..=65535`) without signs or leading zeros.
fn parse_valid_port(port_str: &str) -> Option<u16> {
    if port_str.is_empty()
        || port_str.len() > 5
        || port_str.starts_with('0')
        || !port_str.bytes().all(|byte: u8| byte.is_ascii_digit())
    {
        return None;
    }
    let port: u16 = port_str.parse::<u16>().ok()?;
    (port > 0).then_some(port)
}

/// Validates a multi-label ASCII DNS hostname containing `.` with an alphabetic TLD.
fn is_valid_dotted_domain(host: &str) -> bool {
    if host.is_empty()
        || host.len() > MAX_DNS_HOSTNAME_LEN
        || host.starts_with('.')
        || host.ends_with('.')
    {
        return false;
    }

    let mut label_count: usize = 0;
    let mut last_label: &str = "";
    for label in host.split('.') {
        if label.is_empty()
            || label.len() > MAX_DNS_LABEL_LEN
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|byte: u8| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return false;
        }
        label_count += 1;
        last_label = label;
    }

    label_count >= 2
        && last_label
            .bytes()
            .any(|byte: u8| byte.is_ascii_alphabetic())
}

/// Validates leading machine-code bytes of every Dread Hunger / UE4 helper invoked when routing
/// lobby host `open`/`travel` commands through EOS.
#[cfg(windows)]
pub(crate) fn verify_lobby_travel_helper_signatures(module_base: usize, image_size: usize) -> bool {
    let checks: [(&str, usize, &[u8]); 8] = [
        (
            "UDH_GameplayStatics::IsLobbyMap",
            RVA_IS_LOBBY_MAP,
            SIG_IS_LOBBY_MAP,
        ),
        (
            "UDH_OnlineSession::GetInstance",
            RVA_ONLINE_SESSION_GET_INSTANCE,
            SIG_ONLINE_SESSION_GET_INSTANCE,
        ),
        (
            "UDH_OnlineSession::HasSession",
            RVA_ONLINE_SESSION_HAS_SESSION,
            SIG_ONLINE_SESSION_HAS_SESSION,
        ),
        (
            "UDH_OnlineSession::IsSessionOwner",
            RVA_ONLINE_SESSION_IS_SESSION_OWNER,
            SIG_ONLINE_SESSION_IS_SESSION_OWNER,
        ),
        (
            "UDH_OnlineSession::OnConductorStartGameComplete",
            RVA_ONLINE_SESSION_SET_URI,
            SIG_ONLINE_SESSION_SET_URI,
        ),
        (
            "UDH_GameInstance::GetInstance",
            RVA_GAME_INSTANCE_GET_INSTANCE,
            SIG_GAME_INSTANCE_GET_INSTANCE,
        ),
        (
            "UDH_GameInstance::ResetURI",
            RVA_GAME_INSTANCE_RESET_URI,
            SIG_GAME_INSTANCE_RESET_URI,
        ),
        (
            "FOutputDevice::Log",
            RVA_FOUTPUTDEVICE_LOG,
            SIG_FOUTPUTDEVICE_LOG,
        ),
    ];

    for (name, rva, sig) in checks {
        if !verify_image_signature(module_base, image_size, rva, sig) {
            log_line(&format!("signature mismatch for {name} at RVA 0x{rva:x}"));
            return false;
        }
    }
    true
}

/// Game-thread detour around `UEngine::HandleOpenCommand(Cmd, Ar, InWorld)` (`0x2D0B1A0`).
///
/// When the Lobby Host executes `open <host>:<port>` with an active EOS session, routes the
/// transition through `UDH_OnlineSession::OnConductorStartGameComplete` (`0xE7E2F0`) so EOS
/// broadcasts `URI` to every lobby crewmate and pulls Host + Crewmates into the server together.
/// All non-host, solo/main-menu, in-match, local-map, and dotless/pure-IPv6 invocations fall
/// through untouched to vanilla `UEngine::HandleOpenCommand`.
#[cfg(windows)]
pub(crate) extern "system" fn detour_uengine_handle_open_command(
    engine: usize,
    cmd: *const u16,
    ar: usize,
    in_world: usize,
) -> u8 {
    let routed: bool = std::panic::catch_unwind(|| try_route_lobby_open_via_eos(cmd, ar, in_world))
        .unwrap_or(false);
    if routed {
        return 1;
    }

    let orig_addr: usize = ORIG_UENGINE_HANDLE_OPEN_COMMAND.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `UEngine::HandleOpenCommand`.
        let orig_fn: extern "system" fn(usize, *const u16, usize, usize) -> u8 =
            unsafe { std::mem::transmute(orig_addr) };
        return orig_fn(engine, cmd, ar, in_world);
    }
    0
}

/// Game-thread detour around `UEngine::HandleTravelCommand(Cmd, Ar, InWorld)` (`0x2D0BC40`).
///
/// Mirrors [`detour_uengine_handle_open_command`] so a Lobby Host typing `travel <host>:<port>`
/// also brings the entire EOS lobby into the target server instead of dropping crewmates.
#[cfg(windows)]
pub(crate) extern "system" fn detour_uengine_handle_travel_command(
    engine: usize,
    cmd: *const u16,
    ar: usize,
    in_world: usize,
) -> u8 {
    let routed: bool = std::panic::catch_unwind(|| try_route_lobby_open_via_eos(cmd, ar, in_world))
        .unwrap_or(false);
    if routed {
        return 1;
    }

    let orig_addr: usize = ORIG_UENGINE_HANDLE_TRAVEL_COMMAND.load(Ordering::Acquire);
    if orig_addr != 0 {
        // SAFETY: `orig_addr` is our verified `RX` trampoline executing `UEngine::HandleTravelCommand`.
        let orig_fn: extern "system" fn(usize, *const u16, usize, usize) -> u8 =
            unsafe { std::mem::transmute(orig_addr) };
        return orig_fn(engine, cmd, ar, in_world);
    }
    0
}

/// Checks lobby/session ownership conditions on the UE4 game thread and, when all hold, triggers
/// Dread Hunger's official EOS session URI broadcast (`UDH_OnlineSession::OnConductorStartGameComplete`).
#[cfg(windows)]
fn try_route_lobby_open_via_eos(cmd: *const u16, ar: usize, in_world: usize) -> bool {
    let module_base: usize = loaded_module_base();
    if !is_plausible_user_addr(module_base) || !is_plausible_user_addr(in_world) {
        return false;
    }

    let Some(raw_cmd): Option<String> = read_wide_cstr_bounded(cmd, MAX_OPEN_CMD_WIDE_LEN) else {
        return false;
    };
    let Some(target): Option<OpenNetworkTarget> = parse_open_network_target(&raw_cmd) else {
        return false;
    };

    if !call_is_lobby_map(module_base, in_world) {
        return false;
    }

    let online_session: usize = call_get_online_session(module_base, in_world);
    if !is_plausible_user_addr(online_session) {
        return false;
    }
    if is_online_session_tearing_down(online_session) {
        return false;
    }
    if !call_has_session(module_base, online_session)
        || !call_is_session_owner(module_base, online_session)
    {
        return false;
    }

    let game_instance: usize = call_get_game_instance(module_base, in_world);
    if is_plausible_user_addr(game_instance) {
        call_reset_uri(module_base, game_instance);
    }

    let mut host_wide: Vec<u16> = target.host.encode_utf16().collect();
    host_wide.push(0);
    let Ok(host_num): Result<i32, std::num::TryFromIntError> = i32::try_from(host_wide.len())
    else {
        return false;
    };
    let host_fstring: UeFString = UeFString {
        data: host_wide.as_ptr() as usize,
        num: host_num,
        max: host_num,
    };
    let port_i32: i32 = i32::from(target.port);

    call_online_session_set_uri(
        module_base,
        online_session,
        &raw const host_fstring,
        port_i32,
    );

    let msg: String = format!(
        "[dh-client-console] Lobby host open routed via EOS URI: {}:{}",
        target.host, target.port
    );
    log_line(&msg);
    log_to_output_device(module_base, ar, &msg);
    true
}

/// Safely reads a NUL-terminated UTF-16LE string up to `max_units` code units.
#[cfg(windows)]
fn read_wide_cstr_bounded(ptr: *const u16, max_units: usize) -> Option<String> {
    let addr: usize = ptr as usize;
    if !is_plausible_user_addr(addr) || (addr & 1) != 0 {
        return None;
    }

    let mut len: usize = 0;
    while len < max_units {
        // SAFETY: `ptr` is an aligned, NUL-terminated UE4 `const TCHAR*` on the game thread.
        let unit: u16 = unsafe { *ptr.add(len) };
        if unit == 0 {
            break;
        }
        len += 1;
    }
    if len == 0 {
        return None;
    }

    // SAFETY: `ptr..ptr + len` contains `len` readable UTF-16LE code units.
    let slice: &[u16] = unsafe { std::slice::from_raw_parts(ptr, len) };
    Some(String::from_utf16_lossy(slice))
}

/// Returns `true` when `UDH_OnlineSession` is already destroying (`+0x3A`) or switching sessions (`+0x3B`).
#[cfg(windows)]
fn is_online_session_tearing_down(online_session: usize) -> bool {
    // SAFETY: `online_session` is a live `UDH_OnlineSession*` returned by `UDH_OnlineSession::GetInstance`;
    // `+0x3A` (`bIsDestroying`) and `+0x3B` (`bIsTravelingToSession`) are verified boolean fields.
    unsafe {
        let destroying: u8 = *((online_session + OFFSET_ONLINE_SESSION_IS_DESTROYING) as *const u8);
        let traveling: u8 =
            *((online_session + OFFSET_ONLINE_SESSION_IS_TRAVELING_TO_SESSION) as *const u8);
        destroying != 0 || traveling != 0
    }
}

/// Calls `UDH_GameplayStatics::IsLobbyMap(in_world)` (`0xF0AF50`) on the UE4 game thread.
#[cfg(windows)]
fn call_is_lobby_map(module_base: usize, in_world: usize) -> bool {
    let fn_addr: usize = module_base + RVA_IS_LOBBY_MAP;
    // SAFETY: `fn_addr` is signature-verified `UDH_GameplayStatics::IsLobbyMap(const UObject*)`.
    let is_lobby_fn: extern "system" fn(usize) -> u8 = unsafe { std::mem::transmute(fn_addr) };
    is_lobby_fn(in_world) != 0
}

/// Calls `UDH_OnlineSession::GetInstance(in_world)` (`0xE76F80`) on the UE4 game thread.
#[cfg(windows)]
fn call_get_online_session(module_base: usize, in_world: usize) -> usize {
    let fn_addr: usize = module_base + RVA_ONLINE_SESSION_GET_INSTANCE;
    // SAFETY: `fn_addr` is signature-verified `UDH_OnlineSession::GetInstance(const UObject*)`.
    let get_session_fn: extern "system" fn(usize) -> usize =
        unsafe { std::mem::transmute(fn_addr) };
    get_session_fn(in_world)
}

/// Calls `UDH_OnlineSession::HasSession(online_session)` (`0xE79D50`) on the UE4 game thread.
#[cfg(windows)]
fn call_has_session(module_base: usize, online_session: usize) -> bool {
    let fn_addr: usize = module_base + RVA_ONLINE_SESSION_HAS_SESSION;
    // SAFETY: `fn_addr` is signature-verified `UDH_OnlineSession::HasSession()`.
    let has_session_fn: extern "system" fn(usize) -> u8 = unsafe { std::mem::transmute(fn_addr) };
    has_session_fn(online_session) != 0
}

/// Calls `UDH_OnlineSession::IsSessionOwner(online_session)` (`0xE7B3D0`) on the UE4 game thread.
#[cfg(windows)]
fn call_is_session_owner(module_base: usize, online_session: usize) -> bool {
    let fn_addr: usize = module_base + RVA_ONLINE_SESSION_IS_SESSION_OWNER;
    // SAFETY: `fn_addr` is signature-verified `UDH_OnlineSession::IsSessionOwner()`.
    let is_owner_fn: extern "system" fn(usize) -> u8 = unsafe { std::mem::transmute(fn_addr) };
    is_owner_fn(online_session) != 0
}

/// Calls `UDH_GameInstance::GetInstance(in_world)` (`0xE08E20`) on the UE4 game thread.
#[cfg(windows)]
fn call_get_game_instance(module_base: usize, in_world: usize) -> usize {
    let fn_addr: usize = module_base + RVA_GAME_INSTANCE_GET_INSTANCE;
    // SAFETY: `fn_addr` is signature-verified `UDH_GameInstance::GetInstance(const UObject*)`.
    let get_gi_fn: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(fn_addr) };
    get_gi_fn(in_world)
}

/// Calls `UDH_GameInstance::ResetURI(game_instance)` (`0xE1CBD0`) to clear any stale `CurrentURI`.
#[cfg(windows)]
fn call_reset_uri(module_base: usize, game_instance: usize) {
    let fn_addr: usize = module_base + RVA_GAME_INSTANCE_RESET_URI;
    // SAFETY: `fn_addr` is signature-verified `UDH_GameInstance::ResetURI()`.
    let reset_uri_fn: extern "system" fn(usize) = unsafe { std::mem::transmute(fn_addr) };
    reset_uri_fn(game_instance);
}

/// Calls `UDH_OnlineSession::OnConductorStartGameComplete(online_session, &host_fstring, port)`
/// (`0xE7E2F0`), which formats `L"%s:%d"` into a UE4 `FMemory`-owned `FString` without freeing
/// `host_fstring` and invokes `UDH_OnlineSession::Update()` (also triggering `dh-client-eos-fix`'s
/// `StartUTCDateTime` trampoline at `0xE7E386` when installed).
#[cfg(windows)]
fn call_online_session_set_uri(
    module_base: usize,
    online_session: usize,
    host_fstring: *const UeFString,
    port: i32,
) {
    let fn_addr: usize = module_base + RVA_ONLINE_SESSION_SET_URI;
    // SAFETY: `fn_addr` is signature-verified `UDH_OnlineSession::OnConductorStartGameComplete`,
    // verified at `0xE7E2F0..0xE7E39A` to treat `rdx` (`const FString&`) as strictly read-only.
    let set_uri_fn: extern "system" fn(usize, *const UeFString, i32) =
        unsafe { std::mem::transmute(fn_addr) };
    set_uri_fn(online_session, host_fstring, port);
}

/// Echoes a single ASCII diagnostic line back to the UE4 console's `FOutputDevice` (`0x1189A10`).
#[cfg(windows)]
fn log_to_output_device(module_base: usize, ar: usize, message: &str) {
    if !is_plausible_user_addr(ar) {
        return;
    }
    let mut wide: Vec<u16> = message.encode_utf16().collect();
    wide.push(0);
    let fn_addr: usize = module_base + RVA_FOUTPUTDEVICE_LOG;
    // SAFETY: `fn_addr` is signature-verified `FOutputDevice::Log(const TCHAR*)`; `wide` is
    // NUL-terminated UTF-16LE read synchronously on the game thread.
    let log_fn: extern "system" fn(usize, *const u16) = unsafe { std::mem::transmute(fn_addr) };
    log_fn(ar, wide.as_ptr());
}
