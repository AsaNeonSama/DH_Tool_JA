#![cfg(all(windows, target_arch = "x86_64"))]

use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicUsize, Ordering};

use dh_client_eos_fix::consts::patch::{
    EOS_LOBBY_MAX_ATTRIBUTE_LEN, ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN,
    ON_JOIN_RESET_URI_TRAMPOLINE_LEN, ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN,
    OWNER_RESET_TRAMPOLINE_LEN, POST_UPDATE_TRAMPOLINE_LEN, SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN,
    SET_URI_START_TIME_TRAMPOLINE_LEN,
};
use dh_client_eos_fix::{
    encode_on_destroy_clear_started_trampoline, encode_on_join_reset_uri_trampoline,
    encode_on_participants_keep_members_trampoline, encode_owner_reset_trampoline,
    encode_post_update_empty_uri_trampoline, encode_set_lobby_attributes_max_len_trampoline,
    encode_set_uri_start_time_trampoline, TrampolineError,
};
use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_EXECUTE_READ, PAGE_PROTECTION_FLAGS, PAGE_READWRITE,
};
use windows::Win32::System::Threading::GetCurrentProcess;

fn alloc_and_encode_rx_trampoline<const N: usize, F>(anchor_fn: usize, encode: F) -> *mut c_void
where
    F: FnOnce(usize) -> Result<[u8; N], TrampolineError>,
{
    let mut page_ptr: *mut c_void = std::ptr::null_mut();
    let base_probe: usize = anchor_fn & !0xFFFFusize;
    for step in 1usize..4096usize {
        for candidate in [
            base_probe.wrapping_add(step * 0x10000),
            base_probe.wrapping_sub(step * 0x10000),
        ] {
            // SAFETY: Requesting a fresh private `PAGE_READWRITE` page near the test binary.
            let p: *mut c_void = unsafe {
                VirtualAlloc(
                    Some(candidate as *const c_void),
                    0x1000,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_READWRITE,
                )
            };
            if !p.is_null() {
                page_ptr = p;
                break;
            }
        }
        if !page_ptr.is_null() {
            break;
        }
    }
    assert!(!page_ptr.is_null(), "failed to allocate nearby test page");

    let Ok(stub): Result<[u8; N], TrampolineError> = encode(page_ptr as usize) else {
        panic!("encode test trampoline failed");
    };
    // SAFETY: `page_ptr` is a freshly committed 4 KiB writable page.
    unsafe {
        std::ptr::write_bytes(page_ptr.cast::<u8>(), 0xCC, 0x1000);
        std::ptr::copy_nonoverlapping(stub.as_ptr(), page_ptr.cast::<u8>(), stub.len());
    }
    let mut old_prot: PAGE_PROTECTION_FLAGS = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: Flipping the test trampoline page from `RW` to `RX` and flushing icache.
    let (prot_res, flush_res) = unsafe {
        (
            VirtualProtect(page_ptr, 0x1000, PAGE_EXECUTE_READ, &raw mut old_prot),
            FlushInstructionCache(GetCurrentProcess(), Some(page_ptr), 0x1000),
        )
    };
    assert!(prot_res.is_ok(), "VirtualProtect RX failed: {prot_res:?}");
    assert!(
        flush_res.is_ok(),
        "FlushInstructionCache failed: {flush_res:?}"
    );
    page_ptr
}

#[test]
fn post_update_trampoline_resets_only_dedicated_uri_when_session_uri_empty_and_preserves_lobby() {
    #[repr(C)]
    struct MockFString {
        data: *const u16,
        array_num: i32,
        array_max: i32,
    }

    #[repr(C)]
    struct MockGameInstance {
        pad: [u8; 0x570],
        last_connected_uri: MockFString,
    }

    static NEXT_GET_FOUND: AtomicBool = AtomicBool::new(false);
    static NEXT_URI_LEN: AtomicI32 = AtomicI32::new(0);
    static NEXT_GI_PTR: AtomicUsize = AtomicUsize::new(0);
    static RESET_CALL_COUNT: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_SESSION_CTX: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_GI: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn mock_get_setting(_settings: usize, _key: usize, out_str: *mut MockFString) -> u8 {
        // SAFETY: `out_str` points to a valid `MockFString` provided by the test harness.
        unsafe {
            (*out_str).array_num = NEXT_URI_LEN.load(Ordering::SeqCst);
        }
        u8::from(NEXT_GET_FOUND.load(Ordering::SeqCst))
    }

    extern "C" fn mock_get_gi(ctx: usize) -> usize {
        CAPTURED_SESSION_CTX.store(ctx, Ordering::SeqCst);
        NEXT_GI_PTR.load(Ordering::SeqCst)
    }

    extern "C" fn mock_reset_uri(gi: usize) {
        CAPTURED_GI.store(gi, Ordering::SeqCst);
        RESET_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    }

    assert_eq!(
        std::mem::offset_of!(MockGameInstance, last_connected_uri),
        0x570
    );

    let get_addr: usize = mock_get_setting as *const () as usize;
    let gi_addr: usize = mock_get_gi as *const () as usize;
    let reset_addr: usize = mock_reset_uri as *const () as usize;

    let page_ptr: *mut c_void = alloc_and_encode_rx_trampoline::<POST_UPDATE_TRAMPOLINE_LEN, _>(
        get_addr,
        |tramp_addr: usize| {
            encode_post_update_empty_uri_trampoline(tramp_addr, get_addr, gi_addr, reset_addr)
        },
    );
    let tramp_addr: usize = page_ptr as usize;

    let invoke_raw = |found: bool, uri_len: i32, gi_ptr: usize| -> u8 {
        NEXT_GET_FOUND.store(found, Ordering::SeqCst);
        NEXT_URI_LEN.store(uri_len, Ordering::SeqCst);
        NEXT_GI_PTR.store(gi_ptr, Ordering::SeqCst);
        let mut out_uri: MockFString = MockFString {
            data: std::ptr::null(),
            array_num: 0,
            array_max: 0,
        };
        let session_this: usize = 0x1234_5678usize;
        let ret_val: usize;
        // SAFETY: Invokes our verified 109-byte `RX` trampoline with `rsi = session_this`
        // matching `UDH_OnlineSession::PostUpdate` at `0xE8894B`.
        unsafe {
            core::arch::asm!(
                "push rsi",
                "sub rsp, 0x28",
                "mov rsi, r11",
                "call r10",
                "add rsp, 0x28",
                "pop rsi",
                inout("r11") session_this => _,
                inout("r10") tramp_addr => _,
                inout("rcx") 0x1111usize => _,
                inout("rdx") 0x2222usize => _,
                inout("r8") (&raw mut out_uri as usize) => _,
                lateout("rax") ret_val,
                clobber_abi("C"),
            );
        }
        u8::try_from(ret_val & 0xFF).unwrap()
    };

    let invoke_with_last_uri = |found: bool, uri_len: i32, last_uri_wide: &[u16]| -> (u8, usize) {
        let mut gi: MockGameInstance = MockGameInstance {
            pad: [0xA5u8; 0x570],
            last_connected_uri: MockFString {
                data: if last_uri_wide.is_empty() {
                    std::ptr::null()
                } else {
                    last_uri_wide.as_ptr()
                },
                array_num: i32::try_from(last_uri_wide.len()).unwrap(),
                array_max: i32::try_from(last_uri_wide.len()).unwrap(),
            },
        };
        let gi_ptr: usize = (&raw mut gi) as usize;
        let ret: u8 = invoke_raw(found, uri_len, gi_ptr);
        (ret, gi_ptr)
    };

    let to_ue_wide = |s: &str| -> Vec<u16> {
        let mut w: Vec<u16> = s.encode_utf16().collect();
        w.push(0u16);
        w
    };

    RESET_CALL_COUNT.store(0, Ordering::SeqCst);

    // 1. Active match EOS URI present ("1.2.3.4:7895", len=13) with dedicated IP cached -> MUST NOT reset!
    let dedicated_ip: Vec<u16> = to_ue_wide("127.0.0.1:7777");
    let (ret1, _) = invoke_with_last_uri(true, 13, &dedicated_ip);
    assert_eq!(ret1, 1);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 0);

    // 2. Waiting lobby (URI absent) while cached URI is EOS Listen Server -> MUST NOT reset (prevents reload loop!).
    let eos_p2p: Vec<u16> = to_ue_wide("EOS:0002abcdef0123456789abcdef012345:GameNetDriver:26");
    let (ret2, _) = invoke_with_last_uri(false, 0, &eos_p2p);
    assert_eq!(ret2, 0);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 0);

    // 3. Waiting lobby (URI empty "") while cached URI is EOS Listen Server -> MUST NOT reset!
    let (ret3, _) = invoke_with_last_uri(true, 1, &eos_p2p);
    assert_eq!(ret3, 1);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 0);

    // 4. Waiting lobby while cached URI is Steam Listen Server -> MUST NOT reset!
    let steam_p2p: Vec<u16> = to_ue_wide("76561198000000000:7777");
    let (ret4, _) = invoke_with_last_uri(false, 0, &steam_p2p);
    assert_eq!(ret4, 0);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 0);

    // 5. Empty cached URI ("", ArrayNum=1), ArrayNum=0 / NULL Data, negative ArrayNum, NULL GI -> MUST NOT reset!
    let empty_wide: Vec<u16> = vec![0u16];
    assert_eq!(invoke_with_last_uri(false, 0, &empty_wide).0, 0);
    assert_eq!(invoke_with_last_uri(false, 0, &[]).0, 0);
    let mut neg_gi: MockGameInstance = MockGameInstance {
        pad: [0u8; 0x570],
        last_connected_uri: MockFString {
            data: dedicated_ip.as_ptr(),
            array_num: -1,
            array_max: 0,
        },
    };
    assert_eq!(invoke_raw(false, 0, (&raw mut neg_gi) as usize), 0);
    assert_eq!(invoke_raw(false, 0, 0), 0);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 0);

    // 6. Post-match return (URI absent) while cached URI is Dedicated Server IPv4 -> MUST reset!
    let (ret6, gi_ptr6) = invoke_with_last_uri(false, 0, &dedicated_ip);
    assert_eq!(ret6, 0);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 1);
    assert_eq!(CAPTURED_SESSION_CTX.load(Ordering::SeqCst), 0x1234_5678);
    assert_eq!(CAPTURED_GI.load(Ordering::SeqCst), gi_ptr6);

    // 7. Post-match return (URI empty "") while cached URI is Dedicated Server FQDN -> MUST reset!
    let fqdn_uri: Vec<u16> = to_ue_wide("dh.example.com:7777");
    let (ret7, gi_ptr7) = invoke_with_last_uri(true, 1, &fqdn_uri);
    assert_eq!(ret7, 1);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 2);
    assert_eq!(CAPTURED_GI.load(Ordering::SeqCst), gi_ptr7);

    // 8. Boundaries: single dot "." resets; single non-dot "a" skips; dot after NUL skips!
    let dot_only: Vec<u16> = to_ue_wide(".");
    assert_eq!(invoke_with_last_uri(false, 0, &dot_only).0, 0);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 3);

    let no_dot_single: Vec<u16> = to_ue_wide("a");
    assert_eq!(invoke_with_last_uri(false, 0, &no_dot_single).0, 0);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 3);

    let dot_after_nul: [u16; 6] = [
        u16::from(b'E'),
        u16::from(b'O'),
        u16::from(b'S'),
        0,
        u16::from(b'.'),
        0,
    ];
    assert_eq!(invoke_with_last_uri(false, 0, &dot_after_nul).0, 0);
    assert_eq!(RESET_CALL_COUNT.load(Ordering::SeqCst), 3);

    // SAFETY: Release the test page.
    unsafe {
        VirtualFree(page_ptr, 0, MEM_RELEASE).expect("VirtualFree");
    }
}

#[test]
fn set_uri_start_time_trampoline_sets_unix_utc_seconds_and_calls_update() {
    #[repr(C)]
    struct MockOnlineSession {
        padding: [u8; 0x48],
        start_utc_date_time: i64,
        sentinel_after: u64,
    }

    const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    const TICKS_PER_SECOND: i64 = 10_000_000;

    static MOCK_UTC_TICKS: AtomicI64 = AtomicI64::new(0);
    static UPDATE_CALL_COUNT: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_UPDATE_THIS: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_START_TIME_IN_UPDATE: AtomicI64 = AtomicI64::new(0);

    extern "C" fn mock_utc_now(out_ticks: *mut i64) -> *mut i64 {
        // SAFETY: `out_ticks` points to our trampoline's 8-byte stack slot `[rsp+0x20]`.
        unsafe {
            *out_ticks = MOCK_UTC_TICKS.load(Ordering::SeqCst);
        }
        out_ticks
    }

    extern "C" fn mock_update_session(session: *const MockOnlineSession) {
        CAPTURED_UPDATE_THIS.store(session as usize, Ordering::SeqCst);
        // SAFETY: `session` points to our `MockOnlineSession` stack instance.
        let stamped: i64 = unsafe { (*session).start_utc_date_time };
        CAPTURED_START_TIME_IN_UPDATE.store(stamped, Ordering::SeqCst);
        UPDATE_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    }

    let utc_now_addr: usize = mock_utc_now as *const () as usize;
    let update_addr: usize = mock_update_session as *const () as usize;

    let page_ptr: *mut c_void = alloc_and_encode_rx_trampoline::<
        SET_URI_START_TIME_TRAMPOLINE_LEN,
        _,
    >(utc_now_addr, |tramp_addr: usize| {
        encode_set_uri_start_time_trampoline(tramp_addr, utc_now_addr, update_addr)
    });
    let tramp_addr: usize = page_ptr as usize;

    let invoke = |ticks: i64| -> (i64, usize) {
        MOCK_UTC_TICKS.store(ticks, Ordering::SeqCst);
        let mut session: MockOnlineSession = MockOnlineSession {
            padding: [0xA5u8; 0x48],
            start_utc_date_time: 0,
            sentinel_after: 0xDEAD_BEEF_CAFE_BABEu64,
        };
        let session_ptr: usize = (&raw mut session) as usize;
        // SAFETY: Invokes our verified 91-byte `RX` trampoline with `rcx = session_ptr`,
        // matching `UDH_OnlineSession::SetURI` at `0xE7E386`.
        unsafe {
            core::arch::asm!(
                "sub rsp, 0x28",
                "call r10",
                "add rsp, 0x28",
                inout("r10") tramp_addr => _,
                inout("rcx") session_ptr => _,
                clobber_abi("C"),
            );
        }
        assert_eq!(session.sentinel_after, 0xDEAD_BEEF_CAFE_BABEu64);
        assert!(session.padding.iter().all(|b: &u8| *b == 0xA5u8));
        assert_eq!(CAPTURED_UPDATE_THIS.load(Ordering::SeqCst), session_ptr);
        assert_eq!(
            CAPTURED_START_TIME_IN_UPDATE.load(Ordering::SeqCst),
            session.start_utc_date_time
        );
        (
            session.start_utc_date_time,
            UPDATE_CALL_COUNT.load(Ordering::SeqCst),
        )
    };

    UPDATE_CALL_COUNT.store(0, Ordering::SeqCst);

    // Case 1: Normal modern UTC timestamp (2026-11-26T00:00:00Z + 999.9999 ms sub-second fraction).
    let expected_sec: i64 = 1_795_564_800;
    let modern_ticks: i64 = UNIX_EPOCH_TICKS + expected_sec * TICKS_PER_SECOND + 9_999_999;
    assert_eq!(invoke(modern_ticks), (expected_sec, 1));

    // Case 2: Zero ticks (broken clock / default FDateTime) -> clamped to 1.
    assert_eq!(invoke(0), (1, 2));

    // Case 3: Negative ticks -> clamped to 1 without signed overflow.
    assert_eq!(invoke(-123_456_789), (1, 3));

    // Case 4: Exact Unix epoch (1970-01-01T00:00:00Z) -> clamped to 1.
    assert_eq!(invoke(UNIX_EPOCH_TICKS), (1, 4));

    // Case 5: Sub-second post-epoch (quotient == 0) -> clamped to 1.
    assert_eq!(invoke(UNIX_EPOCH_TICKS + 5_000_000), (1, 5));

    // Case 6: Exactly 1 second post-epoch -> 1.
    assert_eq!(invoke(UNIX_EPOCH_TICKS + TICKS_PER_SECOND), (1, 6));

    // Case 7: 2 seconds post-epoch -> 2.
    assert_eq!(invoke(UNIX_EPOCH_TICKS + 2 * TICKS_PER_SECOND), (2, 7));

    // SAFETY: Release the test page.
    unsafe {
        VirtualFree(page_ptr, 0, MEM_RELEASE).expect("VirtualFree");
    }
}

#[test]
fn owner_reset_trampoline_resets_only_for_session_owner_and_preserves_return() {
    #[repr(C)]
    struct MockOnlineSessionFlag {
        pad: [u8; 0x16E],
        b_has_game_started: u8,
        sentinel_after: u8,
    }

    static IS_OWNER: AtomicBool = AtomicBool::new(false);
    static RESET_COUNT: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_THIS: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_GI: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn mock_is_owner() -> u8 {
        u8::from(IS_OWNER.load(Ordering::SeqCst))
    }

    extern "C" fn mock_get_gi(ctx: usize) -> usize {
        CAPTURED_THIS.store(ctx, Ordering::SeqCst);
        0xCAFE_BABEusize
    }

    extern "C" fn mock_reset_uri(gi: usize) {
        CAPTURED_GI.store(gi, Ordering::SeqCst);
        RESET_COUNT.fetch_add(1, Ordering::SeqCst);
    }

    let owner_addr: usize = mock_is_owner as *const () as usize;
    let gi_addr: usize = mock_get_gi as *const () as usize;
    let reset_addr: usize = mock_reset_uri as *const () as usize;

    let page_ptr: *mut c_void = alloc_and_encode_rx_trampoline::<OWNER_RESET_TRAMPOLINE_LEN, _>(
        owner_addr,
        |tramp_addr: usize| {
            encode_owner_reset_trampoline(tramp_addr, owner_addr, gi_addr, reset_addr)
        },
    );
    let tramp_addr: usize = page_ptr as usize;

    let invoke = |owner: bool, session_ptr: usize| -> u8 {
        IS_OWNER.store(owner, Ordering::SeqCst);
        let ret_val: usize;
        // SAFETY: Invokes our verified 53-byte `RX` trampoline with `rdi = session_ptr`
        // matching `OnMatchEnded` (`0xE81B59`) and `ResetCurrentData` (`0xE8B3A3`).
        unsafe {
            core::arch::asm!(
                "push rdi",
                "sub rsp, 0x28",
                "mov rdi, r11",
                "call r10",
                "add rsp, 0x28",
                "pop rdi",
                inout("r11") session_ptr => _,
                inout("r10") tramp_addr => _,
                lateout("rax") ret_val,
                clobber_abi("C"),
            );
        }
        u8::try_from(ret_val & 0xFF).unwrap()
    };

    RESET_COUNT.store(0, Ordering::SeqCst);

    // Non-host: clears bHasGameStarted (1 -> 0) but must NOT reset URI prematurely, returns 0.
    let mut non_owner_session: MockOnlineSessionFlag = MockOnlineSessionFlag {
        pad: [0x5Au8; 0x16E],
        b_has_game_started: 1,
        sentinel_after: 0xEE,
    };
    assert_eq!(invoke(false, (&raw mut non_owner_session) as usize), 0);
    assert_eq!(non_owner_session.b_has_game_started, 0);
    assert_eq!(non_owner_session.sentinel_after, 0xEE);
    assert!(non_owner_session.pad.iter().all(|b: &u8| *b == 0x5Au8));
    assert_eq!(RESET_COUNT.load(Ordering::SeqCst), 0);

    // Session owner: clears bHasGameStarted (1 -> 0), resets URI via GetInstance(rdi), returns 1.
    let mut owner_session: MockOnlineSessionFlag = MockOnlineSessionFlag {
        pad: [0xA5u8; 0x16E],
        b_has_game_started: 1,
        sentinel_after: 0xCC,
    };
    let owner_ptr: usize = (&raw mut owner_session) as usize;
    assert_eq!(invoke(true, owner_ptr), 1);
    assert_eq!(owner_session.b_has_game_started, 0);
    assert_eq!(owner_session.sentinel_after, 0xCC);
    assert!(owner_session.pad.iter().all(|b: &u8| *b == 0xA5u8));
    assert_eq!(RESET_COUNT.load(Ordering::SeqCst), 1);
    assert_eq!(CAPTURED_THIS.load(Ordering::SeqCst), owner_ptr);
    assert_eq!(CAPTURED_GI.load(Ordering::SeqCst), 0xCAFE_BABE);

    // Null rdi safety check (does not crash on null session pointer).
    assert_eq!(invoke(false, 0), 0);

    // SAFETY: Release the test page.
    unsafe {
        VirtualFree(page_ptr, 0, MEM_RELEASE).expect("VirtualFree");
    }
}

#[test]
fn set_lobby_attributes_max_len_trampoline_copies_up_to_1000_utf8_bytes_safely() {
    #[repr(C)]
    struct MockCallerFrame {
        pad: [u8; 0x80],
        value_as_utf8: usize,
        sentinel_after: u64,
    }

    #[repr(C)]
    struct MockFtcharToUtf8 {
        pad: [u8; 0x88],
        utf8_ptr: *const u8,
    }

    // Separate private RW data page (never marked executable) matching live patcher architecture.
    // SAFETY: Allocating a fresh private 4 KiB `PAGE_READWRITE` page for the test copy buffer.
    let rw_buf_ptr: *mut c_void =
        unsafe { VirtualAlloc(None, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
    assert!(!rw_buf_ptr.is_null(), "VirtualAlloc RW buffer failed");
    let rw_buf_addr: usize = rw_buf_ptr as usize;

    let code_page: *mut c_void =
        alloc_and_encode_rx_trampoline::<SET_LOBBY_ATTR_MAX_LEN_TRAMPOLINE_LEN, _>(
            set_lobby_attributes_max_len_trampoline_copies_up_to_1000_utf8_bytes_safely as *const ()
                as usize,
            |_tramp_addr: usize| encode_set_lobby_attributes_max_len_trampoline(rw_buf_addr),
        );
    let tramp_addr: usize = code_page as usize;

    let invoke_raw = |conv_ptr: usize| -> String {
        // Fill destination page with non-zero sentinel bytes to verify proper NUL termination.
        // SAFETY: `rw_buf_ptr` is a 4 KiB writable page owned by this test.
        unsafe {
            std::ptr::write_bytes(rw_buf_ptr.cast::<u8>(), 0xFE, 0x1000);
        }
        let mut frame: MockCallerFrame = MockCallerFrame {
            pad: [0x33u8; 0x80],
            value_as_utf8: 0x1111_2222_3333_4444,
            sentinel_after: 0xDEAD_BEEF_CAFE_BABE,
        };
        let frame_ptr: usize = (&raw mut frame) as usize;
        let ret_rax: usize;
        // SAFETY: Saves/restores `rbp` cleanly around invoking our verified 98-byte `RX` leaf
        // trampoline with `rax = conv_ptr` and `rbp = &frame`, matching `0xA03820`.
        unsafe {
            core::arch::asm!(
                "push rbp",
                "sub rsp, 0x28",
                "mov rbp, r11",
                "call r10",
                "add rsp, 0x28",
                "pop rbp",
                inout("r11") frame_ptr => _,
                inout("r10") tramp_addr => _,
                inout("rax") conv_ptr => ret_rax,
                clobber_abi("C"),
            );
        }
        assert_eq!(ret_rax, rw_buf_addr);
        assert_eq!(frame.value_as_utf8, rw_buf_addr);
        assert_eq!(frame.sentinel_after, 0xDEAD_BEEF_CAFE_BABE);
        assert!(frame.pad.iter().all(|b: &u8| *b == 0x33u8));

        // SAFETY: Trampoline NUL-terminates within `0..=1000` bytes inside the 4 KiB RW page.
        let cstr: &CStr = unsafe { CStr::from_ptr(rw_buf_ptr.cast::<i8>()) };
        let bytes: &[u8] = cstr.to_bytes();
        assert!(bytes.len() <= EOS_LOBBY_MAX_ATTRIBUTE_LEN);
        std::str::from_utf8(bytes)
            .expect("output must always be valid UTF-8")
            .to_owned()
    };

    let invoke_bytes = |nul_terminated: &[u8]| -> String {
        assert_eq!(nul_terminated.last(), Some(&0u8));
        let conv: MockFtcharToUtf8 = MockFtcharToUtf8 {
            pad: [0u8; 0x88],
            utf8_ptr: nul_terminated.as_ptr(),
        };
        invoke_raw((&raw const conv) as usize)
    };

    // 1. Short ASCII string.
    assert_eq!(invoke_bytes(b"1.2.3.4:7895\0"), "1.2.3.4:7895");

    // 2. Empty string.
    assert_eq!(invoke_bytes(b"\0"), "");

    // 3. 300-byte ASCII (> legacy 256B limit!).
    let ascii_300: String = "A".repeat(300);
    let mut buf_300: Vec<u8> = ascii_300.as_bytes().to_vec();
    buf_300.push(0);
    assert_eq!(invoke_bytes(&buf_300), ascii_300);

    // 4. Realistic 8-player Japanese + PUID MEMBERS string (~850 bytes).
    let mut members_8: String = String::new();
    for idx in 1..=8 {
        if idx > 1 {
            members_8.push(',');
        }
        std::fmt::Write::write_fmt(
            &mut members_8,
            format_args!("0002abcdef0123456789abcdef01234{idx}:船員プレイヤー名前_{idx}_テスト"),
        )
        .unwrap();
    }
    assert!(members_8.len() > 400 && members_8.len() < EOS_LOBBY_MAX_ATTRIBUTE_LEN);
    let mut members_buf: Vec<u8> = members_8.as_bytes().to_vec();
    members_buf.push(0);
    assert_eq!(invoke_bytes(&members_buf), members_8);

    // 5. Exact 1000-byte ASCII & 1050-byte ASCII truncation.
    let ascii_1000: String = "B".repeat(1000);
    let mut buf_1000: Vec<u8> = ascii_1000.as_bytes().to_vec();
    buf_1000.push(0);
    assert_eq!(invoke_bytes(&buf_1000), ascii_1000);

    let mut buf_1050: Vec<u8> = "C".repeat(1050).into_bytes();
    buf_1050.push(0);
    assert_eq!(invoke_bytes(&buf_1050), "C".repeat(1000));

    // 6. Complete 3-byte Japanese char ending at byte 1000 (997 + 3 = 1000), followed by another.
    let mut exact_jp: String = "x".repeat(997);
    exact_jp.push('あ');
    let expected_exact_jp: String = exact_jp.clone();
    exact_jp.push('い');
    let mut exact_jp_buf: Vec<u8> = exact_jp.into_bytes();
    exact_jp_buf.push(0);
    assert_eq!(invoke_bytes(&exact_jp_buf), expected_exact_jp);

    // 7. Split 3-byte Japanese char starting at 998 (998, 999, 1000) -> drops split char -> 998B.
    let mut split_998: String = "y".repeat(998);
    split_998.push_str("あい");
    let mut split_998_buf: Vec<u8> = split_998.into_bytes();
    split_998_buf.push(0);
    assert_eq!(invoke_bytes(&split_998_buf), "y".repeat(998));

    // 8. Split 3-byte Japanese char starting at 999 (999, 1000, 1001) -> drops split char -> 999B.
    let mut split_999: String = "z".repeat(999);
    split_999.push('あ');
    let mut split_999_buf: Vec<u8> = split_999.into_bytes();
    split_999_buf.push(0);
    assert_eq!(invoke_bytes(&split_999_buf), "z".repeat(999));

    // 9. Split 4-byte emoji at 997..1000 -> drops split emoji -> 997B.
    let mut split_emoji: String = "e".repeat(997);
    split_emoji.push('😀');
    let mut split_emoji_buf: Vec<u8> = split_emoji.into_bytes();
    split_emoji_buf.push(0);
    assert_eq!(invoke_bytes(&split_emoji_buf), "e".repeat(997));

    // 10. Split 2-byte UTF-8 char at 999..1000 -> drops split char -> 999B.
    let mut split_2b: String = "d".repeat(999);
    split_2b.push('é');
    let mut split_2b_buf: Vec<u8> = split_2b.into_bytes();
    split_2b_buf.push(0);
    assert_eq!(invoke_bytes(&split_2b_buf), "d".repeat(999));

    // 11. Pathological 1001 raw UTF-8 continuation bytes -> safely walks back to 0 without underflow.
    let mut bad_cont: Vec<u8> = vec![0x80u8; 1001];
    bad_cont.push(0);
    assert_eq!(invoke_bytes(&bad_cont), "");

    // 12. NULL FTCHARToUTF8* and NULL utf8_ptr guards.
    assert_eq!(invoke_raw(0), "");
    let null_str_conv: MockFtcharToUtf8 = MockFtcharToUtf8 {
        pad: [0u8; 0x88],
        utf8_ptr: std::ptr::null(),
    };
    assert_eq!(invoke_raw((&raw const null_str_conv) as usize), "");

    // SAFETY: Release both test pages.
    unsafe {
        VirtualFree(code_page, 0, MEM_RELEASE).expect("VirtualFree code_page");
        VirtualFree(rw_buf_ptr, 0, MEM_RELEASE).expect("VirtualFree rw_buf_ptr");
    }
}

#[test]
fn on_destroy_clear_started_trampoline_clears_flag_and_tail_calls_callee() {
    #[repr(C)]
    struct MockOnlineSession {
        pad: [u8; 0x16E],
        b_has_game_started: u8,
        sentinel_after: u8,
    }

    static CAPTURED_CTX: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_FLAG_AT_CALLEE: AtomicUsize = AtomicUsize::new(99);
    static CALL_COUNT: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn mock_destroy_callee(session: *const MockOnlineSession) -> usize {
        CAPTURED_CTX.store(session as usize, Ordering::SeqCst);
        if !session.is_null() {
            // SAFETY: `session` points to our valid stack `MockOnlineSession`.
            let flag: u8 = unsafe { (*session).b_has_game_started };
            CAPTURED_FLAG_AT_CALLEE.store(usize::from(flag), Ordering::SeqCst);
        }
        CALL_COUNT.fetch_add(1, Ordering::SeqCst);
        if session.is_null() {
            0
        } else {
            0xDEAD_1234usize
        }
    }

    let callee_addr: usize = mock_destroy_callee as *const () as usize;
    let page_ptr: *mut c_void =
        alloc_and_encode_rx_trampoline::<ON_DESTROY_CLEAR_STARTED_TRAMPOLINE_LEN, _>(
            callee_addr,
            |tramp_addr: usize| encode_on_destroy_clear_started_trampoline(tramp_addr, callee_addr),
        );
    let tramp_addr: usize = page_ptr as usize;

    let invoke = |session_ptr: usize| -> usize {
        let ret_val: usize;
        // SAFETY: Invokes our 17-byte `RX` trampoline with `rcx = session_ptr`, matching `0xE7EDC9`.
        unsafe {
            core::arch::asm!(
                "sub rsp, 0x28",
                "call r10",
                "add rsp, 0x28",
                inout("r10") tramp_addr => _,
                inout("rcx") session_ptr => _,
                lateout("rax") ret_val,
                clobber_abi("C"),
            );
        }
        ret_val
    };

    CALL_COUNT.store(0, Ordering::SeqCst);
    let mut session: MockOnlineSession = MockOnlineSession {
        pad: [0x77u8; 0x16E],
        b_has_game_started: 1,
        sentinel_after: 0xAA,
    };
    let session_ptr: usize = (&raw mut session) as usize;
    assert_eq!(invoke(session_ptr), 0xDEAD_1234);
    assert_eq!(session.b_has_game_started, 0);
    assert_eq!(session.sentinel_after, 0xAA);
    assert!(session.pad.iter().all(|b: &u8| *b == 0x77u8));
    assert_eq!(CAPTURED_CTX.load(Ordering::SeqCst), session_ptr);
    assert_eq!(CAPTURED_FLAG_AT_CALLEE.load(Ordering::SeqCst), 0);

    // NULL rcx safety check -> forwards to callee without dereferencing.
    assert_eq!(invoke(0), 0);
    assert_eq!(CAPTURED_CTX.load(Ordering::SeqCst), 0);
    assert_eq!(CALL_COUNT.load(Ordering::SeqCst), 2);

    // SAFETY: Release test page.
    unsafe {
        VirtualFree(page_ptr, 0, MEM_RELEASE).expect("VirtualFree");
    }
}

#[test]
fn on_join_reset_uri_trampoline_resets_uri_before_tail_calling_get_subsystem() {
    static NEXT_GI_PTR: AtomicUsize = AtomicUsize::new(0);
    static CALL_TRACE: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_GI_CTX: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_RESET_GI: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_SUBSYSTEM_NAME_PTR: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn mock_get_gi(ctx: usize) -> usize {
        CAPTURED_GI_CTX.store(ctx, Ordering::SeqCst);
        let prev: usize = CALL_TRACE.load(Ordering::SeqCst);
        CALL_TRACE.store(prev * 10 + 1, Ordering::SeqCst);
        NEXT_GI_PTR.load(Ordering::SeqCst)
    }

    extern "C" fn mock_reset_uri(gi: usize) {
        CAPTURED_RESET_GI.store(gi, Ordering::SeqCst);
        let prev: usize = CALL_TRACE.load(Ordering::SeqCst);
        CALL_TRACE.store(prev * 10 + 2, Ordering::SeqCst);
    }

    extern "C" fn mock_get_subsystem(name_ptr: usize) -> usize {
        CAPTURED_SUBSYSTEM_NAME_PTR.store(name_ptr, Ordering::SeqCst);
        let prev: usize = CALL_TRACE.load(Ordering::SeqCst);
        CALL_TRACE.store(prev * 10 + 3, Ordering::SeqCst);
        0x55AAusize
    }

    let gi_addr: usize = mock_get_gi as *const () as usize;
    let reset_addr: usize = mock_reset_uri as *const () as usize;
    let get_sub_addr: usize = mock_get_subsystem as *const () as usize;

    let page_ptr: *mut c_void = alloc_and_encode_rx_trampoline::<ON_JOIN_RESET_URI_TRAMPOLINE_LEN, _>(
        gi_addr,
        |tramp_addr: usize| {
            encode_on_join_reset_uri_trampoline(tramp_addr, gi_addr, reset_addr, get_sub_addr)
        },
    );
    let tramp_addr: usize = page_ptr as usize;

    let invoke =
        |session_this: usize, subsystem_name_ptr: usize, gi_ret: usize| -> (usize, usize) {
            NEXT_GI_PTR.store(gi_ret, Ordering::SeqCst);
            CALL_TRACE.store(0, Ordering::SeqCst);
            CAPTURED_GI_CTX.store(0, Ordering::SeqCst);
            CAPTURED_RESET_GI.store(0, Ordering::SeqCst);
            CAPTURED_SUBSYSTEM_NAME_PTR.store(0, Ordering::SeqCst);
            let ret_val: usize;
            let preserved_rdi: usize;
            // SAFETY: Invokes our 49-byte `RX` trampoline with `rdi = session_this` and
            // `rcx = subsystem_name_ptr`, matching `UDH_OnlineSession::OnJoinInternalComplete` (`0xE80E35`).
            unsafe {
                core::arch::asm!(
                    "push rdi",
                    "sub rsp, 0x28",
                    "mov rdi, r11",
                    "call r10",
                    "mov r11, rdi",
                    "add rsp, 0x28",
                    "pop rdi",
                    inout("r11") session_this => preserved_rdi,
                    inout("r10") tramp_addr => _,
                    inout("rcx") subsystem_name_ptr => _,
                    lateout("rax") ret_val,
                    clobber_abi("C"),
                );
            }
            (ret_val, preserved_rdi)
        };

    // Case 1: Valid this (`rdi`) + valid GameInstance -> GetInstance(rdi) -> ResetURI(gi) ->
    // IOnlineSubsystem::Get(rcx), preserving `rdi` and `rcx`.
    assert_eq!(
        invoke(0x1122_3344, 0xAAAA_BBBB, 0x9988_7766),
        (0x55AA, 0x1122_3344)
    );
    assert_eq!(CALL_TRACE.load(Ordering::SeqCst), 123);
    assert_eq!(CAPTURED_GI_CTX.load(Ordering::SeqCst), 0x1122_3344);
    assert_eq!(CAPTURED_RESET_GI.load(Ordering::SeqCst), 0x9988_7766);
    assert_eq!(
        CAPTURED_SUBSYSTEM_NAME_PTR.load(Ordering::SeqCst),
        0xAAAA_BBBB
    );

    // Case 2: Valid this (`rdi`) + Null GameInstance -> skips ResetURI and still tail-calls
    // IOnlineSubsystem::Get(rcx).
    assert_eq!(invoke(0x5566_7788, 0xCCCC_DDDD, 0), (0x55AA, 0x5566_7788));
    assert_eq!(CALL_TRACE.load(Ordering::SeqCst), 13);
    assert_eq!(CAPTURED_GI_CTX.load(Ordering::SeqCst), 0x5566_7788);
    assert_eq!(CAPTURED_RESET_GI.load(Ordering::SeqCst), 0);
    assert_eq!(
        CAPTURED_SUBSYSTEM_NAME_PTR.load(Ordering::SeqCst),
        0xCCCC_DDDD
    );

    // Case 3: Null this (`rdi == 0`) -> skips GetInstance + ResetURI safely and still tail-calls
    // IOnlineSubsystem::Get(rcx).
    assert_eq!(invoke(0, 0xEEEE_FFFF, 0x9988_7766), (0x55AA, 0));
    assert_eq!(CALL_TRACE.load(Ordering::SeqCst), 3);
    assert_eq!(CAPTURED_GI_CTX.load(Ordering::SeqCst), 0);
    assert_eq!(CAPTURED_RESET_GI.load(Ordering::SeqCst), 0);
    assert_eq!(
        CAPTURED_SUBSYSTEM_NAME_PTR.load(Ordering::SeqCst),
        0xEEEE_FFFF
    );

    // SAFETY: Release test page.
    unsafe {
        VirtualFree(page_ptr, 0, MEM_RELEASE).expect("VirtualFree");
    }
}

#[test]
fn on_participants_keep_members_trampoline_guards_started_matches_only() {
    #[repr(C)]
    struct MockOnlineSessionTime {
        pad: [u8; 0x48],
        start_utc_date_time: i64,
    }

    static IS_LOBBY_MAP_RET: AtomicBool = AtomicBool::new(false);
    static IS_LOBBY_MAP_CALLS: AtomicUsize = AtomicUsize::new(0);
    static CAPTURED_CTX: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn mock_is_lobby_map(ctx: usize) -> u8 {
        CAPTURED_CTX.store(ctx, Ordering::SeqCst);
        IS_LOBBY_MAP_CALLS.fetch_add(1, Ordering::SeqCst);
        u8::from(IS_LOBBY_MAP_RET.load(Ordering::SeqCst))
    }

    let is_lobby_addr: usize = mock_is_lobby_map as *const () as usize;
    let page_ptr: *mut c_void = alloc_and_encode_rx_trampoline::<
        ON_PARTICIPANTS_KEEP_MEMBERS_TRAMPOLINE_LEN,
        _,
    >(is_lobby_addr, |tramp_addr: usize| {
        encode_on_participants_keep_members_trampoline(tramp_addr, is_lobby_addr)
    });
    let tramp_addr: usize = page_ptr as usize;

    let invoke = |session_ptr: usize, lobby_ret: bool| -> u8 {
        IS_LOBBY_MAP_RET.store(lobby_ret, Ordering::SeqCst);
        let ret_val: usize;
        // SAFETY: Invokes our 20-byte `RX` trampoline with `rcx = session_ptr`, matching `0xE85B28`.
        unsafe {
            core::arch::asm!(
                "sub rsp, 0x28",
                "call r10",
                "add rsp, 0x28",
                inout("r10") tramp_addr => _,
                inout("rcx") session_ptr => _,
                lateout("rax") ret_val,
                clobber_abi("C"),
            );
        }
        u8::try_from(ret_val & 0xFF).unwrap()
    };

    IS_LOBBY_MAP_CALLS.store(0, Ordering::SeqCst);

    // Case 1: Match already started (StartUTCDateTime != 0) -> returns 0 WITHOUT calling IsLobbyMap!
    let started: MockOnlineSessionTime = MockOnlineSessionTime {
        pad: [0u8; 0x48],
        start_utc_date_time: 1_795_564_800,
    };
    assert_eq!(invoke((&raw const started) as usize, true), 0);
    assert_eq!(IS_LOBBY_MAP_CALLS.load(Ordering::SeqCst), 0);

    // Case 2: Pre-match lobby (StartUTCDateTime == 0) -> delegates to IsLobbyMap and returns 1.
    let pre_match: MockOnlineSessionTime = MockOnlineSessionTime {
        pad: [0u8; 0x48],
        start_utc_date_time: 0,
    };
    let pre_ptr: usize = (&raw const pre_match) as usize;
    assert_eq!(invoke(pre_ptr, true), 1);
    assert_eq!(IS_LOBBY_MAP_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(CAPTURED_CTX.load(Ordering::SeqCst), pre_ptr);

    // Case 3: Pre-match non-lobby -> delegates to IsLobbyMap and returns 0.
    assert_eq!(invoke(pre_ptr, false), 0);
    assert_eq!(IS_LOBBY_MAP_CALLS.load(Ordering::SeqCst), 2);

    // Case 4: Null rcx -> safely delegates to IsLobbyMap(0).
    assert_eq!(invoke(0, true), 1);
    assert_eq!(IS_LOBBY_MAP_CALLS.load(Ordering::SeqCst), 3);
    assert_eq!(CAPTURED_CTX.load(Ordering::SeqCst), 0);

    // SAFETY: Release test page.
    unsafe {
        VirtualFree(page_ptr, 0, MEM_RELEASE).expect("VirtualFree");
    }
}
