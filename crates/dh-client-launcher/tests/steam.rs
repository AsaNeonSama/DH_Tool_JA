use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dh_client_launcher::consts::steam::{
    ERR_STEAM_EXITED_BEFORE_LOGIN, ERR_STEAM_LOGIN_TIMEOUT, ERR_STEAM_PROCESS_NOT_FOUND,
    ERR_STEAM_START_TIMEOUT, ERR_STEAM_WAIT_CANCELLED, STEAM_CONFIRM_REQUIRED_PREFIX,
    STEAM_DETAIL_SETTLING, STEAM_DETAIL_STARTING, STEAM_DETAIL_WAITING_LOGIN, STEAM_OPEN_MAIN_URI,
};
use dh_client_launcher::steam::{
    classify_steam_readiness, ensure_steam_ready_with_ops, format_steam_confirm_required_error,
    normalize_steam_reg_path, resolve_steam_launch_target,
};
use dh_client_launcher::structs::state::ActiveLaunchCancelGuard;
use dh_client_launcher::structs::steam::{
    SteamActiveProcessReg, SteamEnsureOutcome, SteamInstallHints, SteamLaunchTarget,
    SteamReadiness, SteamStatusKind, SteamStatusSnapshot, SteamWaitConfig,
};
use dh_win32::ProcessInfo;

fn proc_entry(pid: u32, name: &str) -> ProcessInfo {
    ProcessInfo {
        pid,
        parent_pid: 4,
        name: name.to_string(),
    }
}

fn fast_wait_config() -> SteamWaitConfig {
    SteamWaitConfig {
        poll_interval: Duration::from_millis(10),
        process_appear_timeout: Duration::from_millis(60),
        ready_timeout: Duration::from_millis(250),
        post_login_settle: Duration::from_millis(20),
        settle_slice: Duration::from_millis(5),
        early_exit_grace: Duration::from_millis(40),
    }
}

#[test]
fn normalize_steam_reg_path_converts_forward_slashes_and_rejects_invalid() {
    assert_eq!(
        normalize_steam_reg_path("c:/program files (x86)/steam/steam.exe"),
        Some(PathBuf::from(r"c:\program files (x86)\steam\steam.exe"))
    );
    assert_eq!(
        normalize_steam_reg_path(r#"  "D:/Games/Steam"  "#),
        Some(PathBuf::from(r"D:\Games\Steam"))
    );
    assert_eq!(normalize_steam_reg_path("   "), None);
    assert_eq!(normalize_steam_reg_path(r#""""#), None);
    assert_eq!(normalize_steam_reg_path("c:/steam/\0bad.exe"), None);
}

#[test]
fn classify_steam_readiness_handles_ready_waiting_starting_stale_and_pid_reuse() {
    let valid_reg = SteamActiveProcessReg {
        pid: Some(4242),
        active_user: Some(123_456_789),
        steam_client_dll64: Some(r"C:\Program Files (x86)\Steam\steamclient64.dll".to_string()),
    };

    // 1. Live steam.exe + matching pid + SteamClientDll64 + ActiveUser != 0 => Ready.
    let procs = vec![proc_entry(4242, "steam.exe")];
    assert_eq!(
        classify_steam_readiness(&valid_reg, &procs, |pid| pid == 4242),
        SteamReadiness::Ready {
            pid: 4242,
            active_user: 123_456_789,
        }
    );

    // 2. Same live steam.exe + ActiveUser != 0, but SteamClientDll64 empty/whitespace => Starting.
    let missing_dll_reg = SteamActiveProcessReg {
        pid: Some(4242),
        active_user: Some(123_456_789),
        steam_client_dll64: Some("   ".to_string()),
    };
    assert_eq!(
        classify_steam_readiness(&missing_dll_reg, &procs, |pid| pid == 4242),
        SteamReadiness::Starting { pid: 4242 }
    );
    let none_dll_reg = SteamActiveProcessReg {
        steam_client_dll64: None,
        ..valid_reg.clone()
    };
    assert_eq!(
        classify_steam_readiness(&none_dll_reg, &procs, |pid| pid == 4242),
        SteamReadiness::Starting { pid: 4242 }
    );

    // 3. Live steam.exe + SteamClientDll64 present + ActiveUser == 0 => WaitingForLogin.
    let logged_out_reg = SteamActiveProcessReg {
        active_user: Some(0),
        ..valid_reg.clone()
    };
    assert_eq!(
        classify_steam_readiness(&logged_out_reg, &procs, |pid| pid == 4242),
        SteamReadiness::WaitingForLogin { pid: 4242 }
    );

    // 4. Stale registry PID after Steam crash (no steam.exe running) => NotRunning.
    assert_eq!(
        classify_steam_readiness(&valid_reg, &[], |_| true),
        SteamReadiness::NotRunning
    );

    // 5. Stale registry PID reused by unrelated process (notepad.exe) => NotRunning.
    let reused_procs = vec![proc_entry(4242, "notepad.exe")];
    assert_eq!(
        classify_steam_readiness(&valid_reg, &reused_procs, |pid| pid == 4242),
        SteamReadiness::NotRunning
    );

    // 6. Zombie steam.exe entry where is_alive returns false => NotRunning.
    assert_eq!(
        classify_steam_readiness(&valid_reg, &procs, |_| false),
        SteamReadiness::NotRunning
    );

    // 7. New steam.exe PID 9001 running while registry still holds stale PID 4242 => Starting(9001).
    let bootstrapping = vec![proc_entry(9001, "STEAM.EXE")];
    assert_eq!(
        classify_steam_readiness(&valid_reg, &bootstrapping, |pid| pid == 9001),
        SteamReadiness::Starting { pid: 9001 }
    );
}

#[test]
fn resolve_steam_launch_target_follows_registry_ancestor_env_and_uri_priority() {
    let game_exe = Path::new(
        r"D:\CustomSteam\steamapps\common\Dread Hunger\DreadHunger\Binaries\Win64\DreadHunger-Win64-Shipping.exe",
    );

    let full_hints = SteamInstallHints {
        hkcu_steam_exe: Some("c:/valve/hkcu_exe/steam.exe".to_string()),
        hkcu_steam_path: Some("c:/valve/hkcu_path".to_string()),
        active_client_dll64: Some(r"C:\Valve\ActiveDll\steamclient64.dll".to_string()),
        hklm_wow64_install_path: Some(r"C:\Valve\HklmWow64".to_string()),
        hklm_install_path: Some(r"C:\Valve\HklmNative".to_string()),
        program_files_x86: Some(PathBuf::from(r"C:\PF86")),
        program_files: Some(PathBuf::from(r"C:\PF64")),
    };

    let mut existing: HashSet<PathBuf> = HashSet::from([
        PathBuf::from(r"c:\valve\hkcu_exe\steam.exe"),
        PathBuf::from(r"c:\valve\hkcu_path\steam.exe"),
        PathBuf::from(r"C:\Valve\ActiveDll\steam.exe"),
        PathBuf::from(r"C:\Valve\HklmWow64\steam.exe"),
        PathBuf::from(r"C:\Valve\HklmNative\steam.exe"),
        PathBuf::from(r"D:\CustomSteam\steam.exe"),
        PathBuf::from(r"C:\PF86\Steam\steam.exe"),
        PathBuf::from(r"C:\PF64\Steam\steam.exe"),
    ]);

    // Step 1: HKCU SteamExe wins first (with normalized backslashes).
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"c:\valve\hkcu_exe\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"c:\valve\hkcu_exe\steam.exe"));

    // Step 2: HKCU SteamPath.
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"c:\valve\hkcu_path\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"c:\valve\hkcu_path\steam.exe"));

    // Step 3: ActiveProcess SteamClientDll64 parent.
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"C:\Valve\ActiveDll\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"C:\Valve\ActiveDll\steam.exe"));

    // Step 4: HKLM WOW6432Node InstallPath.
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"C:\Valve\HklmWow64\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"C:\Valve\HklmWow64\steam.exe"));

    // Step 5: HKLM native InstallPath.
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"C:\Valve\HklmNative\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"C:\Valve\HklmNative\steam.exe"));

    // Step 6: Game exe ancestor.
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"D:\CustomSteam\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"D:\CustomSteam\steam.exe"));

    // Step 7: ProgramFiles(x86) then ProgramFiles.
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"C:\PF86\Steam\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"C:\PF86\Steam\steam.exe"));

    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::Executable(PathBuf::from(r"C:\PF64\Steam\steam.exe"))
    );
    existing.remove(&PathBuf::from(r"C:\PF64\Steam\steam.exe"));

    // Step 8: Fallback to steam://open/main protocol URI.
    assert_eq!(
        resolve_steam_launch_target(&full_hints, game_exe, |p| existing.contains(p)),
        SteamLaunchTarget::ProtocolUri(STEAM_OPEN_MAIN_URI)
    );

    // Non-steam.exe HKCU SteamExe entry must be ignored.
    let bad_exe_hints = SteamInstallHints {
        hkcu_steam_exe: Some(r"C:\Temp\not_steam.exe".to_string()),
        ..SteamInstallHints::default()
    };
    assert_eq!(
        resolve_steam_launch_target(&bad_exe_hints, game_exe, |_| true),
        SteamLaunchTarget::Executable(PathBuf::from(
            r"D:\CustomSteam\steamapps\common\Dread Hunger\DreadHunger\Binaries\Win64\steam.exe"
        ))
    );

    // Single-component / relative paths must never probe bare "steam.exe" in CWD via empty parent.
    let rel_hints = SteamInstallHints {
        active_client_dll64: Some("steamclient64.dll".to_string()),
        ..SteamInstallHints::default()
    };
    let mut probed_paths: Vec<PathBuf> = Vec::new();
    let rel_target =
        resolve_steam_launch_target(&rel_hints, Path::new("sub/DreadHunger.exe"), |p| {
            probed_paths.push(p.to_path_buf());
            false
        });
    assert_eq!(
        rel_target,
        SteamLaunchTarget::ProtocolUri(STEAM_OPEN_MAIN_URI)
    );
    assert!(
        !probed_paths.contains(&PathBuf::from("steam.exe")),
        "empty parent/ancestor must never probe bare steam.exe; probed: {probed_paths:?}"
    );
}

#[tokio::test]
async fn ensure_steam_ready_hot_path_returns_immediately_without_spawning() {
    let spawn_calls = Arc::new(AtomicUsize::new(0));
    let status_updates = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let cancel = AtomicBool::new(false);

    let spawn_ref = Arc::clone(&spawn_calls);
    let status_ref = Arc::clone(&status_updates);
    let outcome = ensure_steam_ready_with_ops(
        || async {
            Ok(SteamReadiness::Ready {
                pid: 777,
                active_user: 888,
            })
        },
        || {
            let calls = Arc::clone(&spawn_ref);
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok("spawned".to_string())
            }
        },
        move |detail| {
            status_ref.lock().expect("lock status").push(detail);
        },
        |_, _| {},
        fast_wait_config(),
        false,
        &cancel,
    )
    .await
    .expect("hot path should succeed");

    assert_eq!(
        outcome,
        SteamEnsureOutcome::AlreadyReady {
            pid: 777,
            active_user: 888,
        }
    );
    assert_eq!(spawn_calls.load(Ordering::SeqCst), 0);
    assert!(status_updates.lock().expect("lock status").is_empty());
}

#[tokio::test]
async fn ensure_steam_ready_refuses_auto_launch_without_user_confirmation() {
    let cases: [(SteamReadiness, &str); 3] = [
        (SteamReadiness::NotRunning, "not_running"),
        (SteamReadiness::Starting { pid: 111 }, "starting"),
        (
            SteamReadiness::WaitingForLogin { pid: 222 },
            "waiting_for_login",
        ),
    ];
    let cancel = AtomicBool::new(false);

    for (state, expected_suffix) in cases {
        let spawn_calls = Arc::new(AtomicUsize::new(0));
        let status_updates = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let spawn_ref = Arc::clone(&spawn_calls);
        let status_ref = Arc::clone(&status_updates);

        let err = ensure_steam_ready_with_ops(
            move || async move { Ok(state) },
            move || {
                let calls = Arc::clone(&spawn_ref);
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok("must not spawn".to_string())
                }
            },
            move |detail| {
                status_ref.lock().expect("lock status").push(detail);
            },
            |_, _| {},
            fast_wait_config(),
            false,
            &cancel,
        )
        .await
        .expect_err("non-ready Steam must require explicit user confirmation");

        assert_eq!(err, format_steam_confirm_required_error(state));
        assert_eq!(
            err,
            format!("{STEAM_CONFIRM_REQUIRED_PREFIX}{expected_suffix}")
        );
        assert_eq!(spawn_calls.load(Ordering::SeqCst), 0);
        assert!(status_updates.lock().expect("lock status").is_empty());
    }
}

#[tokio::test]
async fn ensure_steam_ready_aborts_early_when_steam_exits_during_starting_phase() {
    let step = Arc::new(AtomicUsize::new(0));
    let step_ref = Arc::clone(&step);
    let no_cancel = AtomicBool::new(false);
    let cfg = SteamWaitConfig {
        poll_interval: Duration::from_millis(10),
        early_exit_grace: Duration::from_millis(35),
        ready_timeout: Duration::from_secs(2),
        ..fast_wait_config()
    };

    let err = ensure_steam_ready_with_ops(
        move || {
            let s = Arc::clone(&step_ref);
            async move {
                if s.fetch_add(1, Ordering::SeqCst) == 0 {
                    Ok(SteamReadiness::Starting { pid: 333 })
                } else {
                    Ok(SteamReadiness::NotRunning)
                }
            }
        },
        || async { Ok("unused".to_string()) },
        |_| {},
        |_, _| {},
        cfg,
        true,
        &no_cancel,
    )
    .await
    .expect_err("closing Steam during startup splash should abort via early_exit_grace");

    assert_eq!(err, ERR_STEAM_EXITED_BEFORE_LOGIN);
}

#[test]
fn steam_status_snapshot_maps_and_serializes_all_readiness_variants() {
    let ready = SteamStatusSnapshot::from(SteamReadiness::Ready {
        pid: 42,
        active_user: 99,
    });
    assert_eq!(ready.status, SteamStatusKind::Ready);
    assert_eq!(ready.pid, Some(42));
    assert_eq!(
        serde_json::to_string(&ready).expect("serialize ready"),
        r#"{"status":"ready","pid":42}"#
    );

    let waiting = SteamStatusSnapshot::from(SteamReadiness::WaitingForLogin { pid: 43 });
    assert_eq!(
        serde_json::to_string(&waiting).expect("serialize waiting"),
        r#"{"status":"waiting_for_login","pid":43}"#
    );

    let starting = SteamStatusSnapshot::from(SteamReadiness::Starting { pid: 44 });
    assert_eq!(
        serde_json::to_string(&starting).expect("serialize starting"),
        r#"{"status":"starting","pid":44}"#
    );

    let not_running = SteamStatusSnapshot::from(SteamReadiness::NotRunning);
    assert_eq!(not_running.pid, None);
    assert_eq!(
        serde_json::to_string(&not_running).expect("serialize not_running"),
        r#"{"status":"not_running"}"#
    );
}

#[tokio::test]
async fn ensure_steam_ready_cold_start_transitions_and_settles() {
    let sequence = Arc::new(Mutex::new(vec![
        SteamReadiness::NotRunning,
        SteamReadiness::Starting { pid: 100 },
        SteamReadiness::Starting { pid: 100 },
        SteamReadiness::WaitingForLogin { pid: 100 },
        SteamReadiness::WaitingForLogin { pid: 100 },
        SteamReadiness::Ready {
            pid: 100,
            active_user: 555,
        },
        // Re-probe after post-login settle.
        SteamReadiness::Ready {
            pid: 100,
            active_user: 555,
        },
    ]));
    let spawn_calls = Arc::new(AtomicUsize::new(0));
    let statuses = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let cancel = AtomicBool::new(false);

    let seq_ref = Arc::clone(&sequence);
    let spawn_ref = Arc::clone(&spawn_calls);
    let status_ref = Arc::clone(&statuses);

    let outcome = ensure_steam_ready_with_ops(
        move || {
            let seq = Arc::clone(&seq_ref);
            async move {
                let mut guard = seq.lock().expect("lock seq");
                if guard.len() > 1 {
                    Ok(guard.remove(0))
                } else {
                    Ok(guard[0])
                }
            }
        },
        move || {
            let calls = Arc::clone(&spawn_ref);
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok("spawned steam.exe".to_string())
            }
        },
        move |detail| {
            status_ref.lock().expect("lock statuses").push(detail);
        },
        |_, _| {},
        fast_wait_config(),
        true,
        &cancel,
    )
    .await
    .expect("cold start should succeed");

    assert_eq!(
        outcome,
        SteamEnsureOutcome::StartedAndReady {
            pid: 100,
            active_user: 555,
            launched_steam: true,
        }
    );
    assert_eq!(spawn_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        *statuses.lock().expect("lock statuses"),
        vec![
            STEAM_DETAIL_STARTING,
            STEAM_DETAIL_WAITING_LOGIN,
            STEAM_DETAIL_SETTLING,
        ]
    );
}

#[tokio::test]
async fn ensure_steam_ready_aborts_on_cancel_appear_timeout_early_exit_and_login_timeout() {
    // 1. Cancellation while waiting for login.
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let cancel_trigger = Arc::clone(&cancel_flag);
    let polls = Arc::new(AtomicUsize::new(0));
    let polls_ref = Arc::clone(&polls);
    let err = ensure_steam_ready_with_ops(
        move || {
            let p = Arc::clone(&polls_ref);
            let cf = Arc::clone(&cancel_trigger);
            async move {
                if p.fetch_add(1, Ordering::SeqCst) >= 2 {
                    cf.store(true, Ordering::Release);
                }
                Ok(SteamReadiness::WaitingForLogin { pid: 200 })
            }
        },
        || async { Ok("unused".to_string()) },
        |_| {},
        |_, _| {},
        fast_wait_config(),
        true,
        &cancel_flag,
    )
    .await
    .expect_err("cancel should return Err");
    assert_eq!(err, ERR_STEAM_WAIT_CANCELLED);

    // 2. Process-appear timeout when steam.exe never starts.
    let no_cancel = AtomicBool::new(false);
    let err_appear = ensure_steam_ready_with_ops(
        || async { Ok(SteamReadiness::NotRunning) },
        || async { Ok("spawned".to_string()) },
        |_| {},
        |_, _| {},
        fast_wait_config(),
        true,
        &no_cancel,
    )
    .await
    .expect_err("missing process should fail early");
    assert_eq!(err_appear, ERR_STEAM_PROCESS_NOT_FOUND);

    // 3. Continuous disappearance after WaitingForLogin => early exit abort.
    let exit_step = Arc::new(AtomicUsize::new(0));
    let exit_step_ref = Arc::clone(&exit_step);
    let err_exit = ensure_steam_ready_with_ops(
        move || {
            let s = Arc::clone(&exit_step_ref);
            async move {
                if s.fetch_add(1, Ordering::SeqCst) == 0 {
                    Ok(SteamReadiness::WaitingForLogin { pid: 300 })
                } else {
                    Ok(SteamReadiness::NotRunning)
                }
            }
        },
        || async { Ok("unused".to_string()) },
        |_| {},
        |_, _| {},
        fast_wait_config(),
        true,
        &no_cancel,
    )
    .await
    .expect_err("closing Steam at login screen should abort early");
    assert_eq!(err_exit, ERR_STEAM_EXITED_BEFORE_LOGIN);

    // 4. Overall timeout while WaitingForLogin => login timeout message.
    let short_timeout = SteamWaitConfig {
        ready_timeout: Duration::from_millis(50),
        ..fast_wait_config()
    };
    let err_login_to = ensure_steam_ready_with_ops(
        || async { Ok(SteamReadiness::WaitingForLogin { pid: 400 }) },
        || async { Ok("unused".to_string()) },
        |_| {},
        |_, _| {},
        short_timeout,
        true,
        &no_cancel,
    )
    .await
    .expect_err("login timeout");
    assert_eq!(err_login_to, ERR_STEAM_LOGIN_TIMEOUT);

    // 5. Overall timeout while still Starting => startup timeout message.
    let err_start_to = ensure_steam_ready_with_ops(
        || async { Ok(SteamReadiness::Starting { pid: 500 }) },
        || async { Ok("unused".to_string()) },
        |_| {},
        |_, _| {},
        short_timeout,
        true,
        &no_cancel,
    )
    .await
    .expect_err("start timeout");
    assert_eq!(err_start_to, ERR_STEAM_START_TIMEOUT);
}

#[tokio::test]
async fn ensure_steam_ready_cancels_during_settle_and_post_settle_probe() {
    // 1. Cancel triggered during post_login_settle sleep aborts immediately.
    let cancel_during_settle = Arc::new(AtomicBool::new(false));
    let cancel_clone = Arc::clone(&cancel_during_settle);
    let step = Arc::new(AtomicUsize::new(0));
    let step_ref = Arc::clone(&step);

    let cfg = SteamWaitConfig {
        poll_interval: Duration::from_millis(5),
        post_login_settle: Duration::from_millis(120),
        settle_slice: Duration::from_millis(10),
        ready_timeout: Duration::from_secs(2),
        ..fast_wait_config()
    };

    let err_settle = ensure_steam_ready_with_ops(
        move || {
            let s = Arc::clone(&step_ref);
            async move {
                match s.fetch_add(1, Ordering::SeqCst) {
                    0 => Ok(SteamReadiness::Starting { pid: 601 }),
                    _ => Ok(SteamReadiness::Ready {
                        pid: 601,
                        active_user: 901,
                    }),
                }
            }
        },
        || async { Ok("unused".to_string()) },
        move |detail| {
            if detail == STEAM_DETAIL_SETTLING {
                let c = Arc::clone(&cancel_clone);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    c.store(true, Ordering::Release);
                });
            }
        },
        |_, _| {},
        cfg,
        true,
        &cancel_during_settle,
    )
    .await
    .expect_err("cancel during post_login_settle must abort");
    assert_eq!(err_settle, ERR_STEAM_WAIT_CANCELLED);

    // 2. Cancel signaled while the post-settle re-probe itself is awaiting must NOT return Ok.
    let cancel_during_reprobe = Arc::new(AtomicBool::new(false));
    let cancel_reprobe_ref = Arc::clone(&cancel_during_reprobe);
    let reprobe_step = Arc::new(AtomicUsize::new(0));
    let reprobe_step_ref = Arc::clone(&reprobe_step);

    let err_reprobe = ensure_steam_ready_with_ops(
        move || {
            let s = Arc::clone(&reprobe_step_ref);
            let cf = Arc::clone(&cancel_reprobe_ref);
            async move {
                match s.fetch_add(1, Ordering::SeqCst) {
                    0 => Ok(SteamReadiness::Starting { pid: 602 }),
                    1 => Ok(SteamReadiness::Ready {
                        pid: 602,
                        active_user: 902,
                    }),
                    _ => {
                        cf.store(true, Ordering::Release);
                        Ok(SteamReadiness::Ready {
                            pid: 602,
                            active_user: 902,
                        })
                    }
                }
            }
        },
        || async { Ok("unused".to_string()) },
        |_| {},
        |_, _| {},
        fast_wait_config(),
        true,
        &cancel_during_reprobe,
    )
    .await
    .expect_err("cancel during post-settle probe must abort");
    assert_eq!(err_reprobe, ERR_STEAM_WAIT_CANCELLED);
}

#[tokio::test]
async fn ensure_steam_ready_tolerates_brief_not_running_restart_after_waiting_for_login() {
    let sequence = Arc::new(Mutex::new(vec![
        SteamReadiness::WaitingForLogin { pid: 700 },
        // Single transient disappearance (< early_exit_grace) mimicking Steam self-update restart.
        SteamReadiness::NotRunning,
        SteamReadiness::Starting { pid: 701 },
        SteamReadiness::Ready {
            pid: 701,
            active_user: 999,
        },
        // Post-settle confirmation probe.
        SteamReadiness::Ready {
            pid: 701,
            active_user: 999,
        },
    ]));
    let seq_ref = Arc::clone(&sequence);
    let no_cancel = AtomicBool::new(false);
    let cfg = SteamWaitConfig {
        poll_interval: Duration::from_millis(10),
        early_exit_grace: Duration::from_millis(150),
        post_login_settle: Duration::from_millis(15),
        settle_slice: Duration::from_millis(5),
        ready_timeout: Duration::from_secs(2),
        ..fast_wait_config()
    };

    let outcome = ensure_steam_ready_with_ops(
        move || {
            let seq = Arc::clone(&seq_ref);
            async move {
                let mut guard = seq.lock().expect("lock seq");
                if guard.len() > 1 {
                    Ok(guard.remove(0))
                } else {
                    Ok(guard[0])
                }
            }
        },
        || async { Ok("unused".to_string()) },
        |_| {},
        |_, _| {},
        cfg,
        true,
        &no_cancel,
    )
    .await
    .expect("transient NotRunning shorter than early_exit_grace must recover");

    assert_eq!(
        outcome,
        SteamEnsureOutcome::StartedAndReady {
            pid: 701,
            active_user: 999,
            launched_steam: false,
        }
    );
}

#[test]
fn active_launch_cancel_guard_clears_slot_on_normal_drop_and_panic_unwind() {
    let slot: Arc<Mutex<Option<Arc<AtomicBool>>>> = Arc::new(Mutex::new(None));
    let flag: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));

    // Normal scope exit clears the slot.
    {
        let _guard: ActiveLaunchCancelGuard =
            ActiveLaunchCancelGuard::acquire(Arc::clone(&slot), Arc::clone(&flag));
        assert!(slot.lock().expect("lock slot").is_some());
    }
    assert!(slot.lock().expect("lock slot after drop").is_none());

    // Panic unwind also clears the slot.
    let slot_for_panic: Arc<Mutex<Option<Arc<AtomicBool>>>> = Arc::clone(&slot);
    let flag_for_panic: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let unwind_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard: ActiveLaunchCancelGuard =
            ActiveLaunchCancelGuard::acquire(slot_for_panic, flag_for_panic);
        panic!("intentional unwind test");
    }));
    assert!(unwind_res.is_err());
    assert!(slot.lock().expect("lock slot after unwind").is_none());
}
