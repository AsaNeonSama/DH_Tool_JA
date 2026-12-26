use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dh_client_launcher::consts::app::{
    APP_LICENSE_URL, APP_VERSION, APP_WIKI_URL, DREAD_HUNGER_STEAM_APP_ID, ENV_STEAM_APP_ID,
    ENV_STEAM_GAME_ID, MAX_BUFFERED_LOGS,
};
use dh_client_launcher::consts::events::{CATEGORY_DLL, CATEGORY_SYS, LEVEL_INFO, LEVEL_OK};
use dh_client_launcher::launcher::{
    clear_buffered_logs, count_enabled_builtins, make_log_event, prepare_launch_inputs,
    push_buffered_log, reconcile_running_game_state, snapshot_buffered_logs,
    steam_launch_env_overrides, try_begin_launch_slot,
};
use dh_client_launcher::structs::builtin_dlls::{BuiltinDllConfig, BuiltinDllId};
use dh_client_launcher::structs::config::{FileStatuses, LauncherConfig};
use dh_client_launcher::structs::launcher::{ProcessLifecycle, ProcessSnapshot};
use dh_client_launcher::structs::state::{
    LaunchSlotGuard, LauncherStateResponse, LogBuffer, TrackedProcess,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq: u64 = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dh_client_launcher_launch_{prefix}_{}_{}",
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(
            fs::create_dir_all(&dir).is_ok(),
            "create temp dir: {}",
            dir.display()
        );
        Self { path: dir }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        assert!(
            fs::create_dir_all(parent).is_ok(),
            "create parent dirs: {}",
            parent.display()
        );
    }
    assert!(
        fs::write(path, content).is_ok(),
        "write file: {}",
        path.display()
    );
}

#[test]
fn steam_launch_env_overrides_sets_dread_hunger_app_and_game_id() {
    let overrides: Vec<(String, String)> = steam_launch_env_overrides();
    assert_eq!(
        overrides,
        vec![
            (
                ENV_STEAM_APP_ID.to_string(),
                DREAD_HUNGER_STEAM_APP_ID.to_string(),
            ),
            (
                ENV_STEAM_GAME_ID.to_string(),
                DREAD_HUNGER_STEAM_APP_ID.to_string(),
            ),
        ]
    );
    assert_eq!(DREAD_HUNGER_STEAM_APP_ID, "1418630");
}

#[test]
fn prepare_launch_inputs_rejects_empty_and_missing_exe() {
    let tmp: TempDirGuard = TempDirGuard::new("missing");
    let empty_exe_cfg: LauncherConfig = LauncherConfig {
        exe_path: "   ".to_string(),
        builtin: BuiltinDllConfig {
            eos_fix: false,
            client_console: false,
            voice_chat: false,
        },
    };
    assert!(prepare_launch_inputs(tmp.path(), &empty_exe_cfg).is_err());

    let missing_exe_cfg: LauncherConfig = LauncherConfig::default();
    assert!(prepare_launch_inputs(tmp.path(), &missing_exe_cfg).is_err());
}

#[test]
fn prepare_launch_inputs_uses_default_empty_args_steam_env_and_zero_frida_mods() {
    let tmp: TempDirGuard = TempDirGuard::new("default_launch");
    write_file(&tmp.path().join("game.exe"), "MZ");

    let cfg: LauncherConfig = LauncherConfig {
        exe_path: "./game.exe".to_string(),
        builtin: BuiltinDllConfig::default(),
    };

    let prepared = prepare_launch_inputs(tmp.path(), &cfg).expect("prepare launch inputs");

    assert!(prepared.exe_path.ends_with("game.exe"));
    assert_eq!(prepared.args, Vec::<String>::new());
    assert_eq!(prepared.mods.len(), 0);
    assert_eq!(
        prepared.builtin_ids,
        vec![BuiltinDllId::EosFix, BuiltinDllId::ClientConsole]
    );
    assert_eq!(prepared.env_overrides, steam_launch_env_overrides());
    assert!(prepared.mode_label.contains("内蔵DLL"));
    assert!(prepared.mode_label.contains("2件"));
    assert!(prepared.mode_label.contains("Frida未使用"));
}

#[test]
fn prepare_launch_inputs_supports_plain_mode_when_all_builtins_disabled() {
    let tmp: TempDirGuard = TempDirGuard::new("plain_launch");
    write_file(&tmp.path().join("game.exe"), "MZ");

    let cfg: LauncherConfig = LauncherConfig {
        exe_path: "./game.exe".to_string(),
        builtin: BuiltinDllConfig {
            eos_fix: false,
            client_console: false,
            voice_chat: false,
        },
    };

    let prepared = prepare_launch_inputs(tmp.path(), &cfg).expect("prepare plain launch");
    assert_eq!(prepared.args, Vec::<String>::new());
    assert_eq!(prepared.builtin_ids, Vec::<BuiltinDllId>::new());
    assert_eq!(prepared.mods.len(), 0);
    assert_eq!(prepared.env_overrides, steam_launch_env_overrides());
    assert!(prepared.mode_label.contains("通常起動"));
}

#[test]
fn count_enabled_builtins_and_log_event_helpers_work() {
    let default_cfg: LauncherConfig = LauncherConfig::default();
    assert_eq!(count_enabled_builtins(&default_cfg), 2);

    let all_cfg: LauncherConfig = LauncherConfig {
        exe_path: "./game.exe".to_string(),
        builtin: BuiltinDllConfig {
            eos_fix: true,
            client_console: true,
            voice_chat: true,
        },
    };
    assert_eq!(count_enabled_builtins(&all_cfg), 3);

    let none_cfg: LauncherConfig = LauncherConfig {
        exe_path: "./game.exe".to_string(),
        builtin: BuiltinDllConfig {
            eos_fix: false,
            client_console: false,
            voice_chat: false,
        },
    };
    assert_eq!(count_enabled_builtins(&none_cfg), 0);

    let ev = make_log_event(LEVEL_OK, CATEGORY_DLL, "eos_fix.dll", "loaded");
    assert_eq!(ev.level, LEVEL_OK);
    assert_eq!(ev.category, CATEGORY_DLL);
    assert_eq!(ev.source, "eos_fix.dll");
    assert_eq!(ev.message, "loaded");
    assert_eq!(ev.timestamp.len(), 12);
}

#[test]
fn buffered_logs_preserve_order_enforce_ring_cap_and_clear() {
    let buffer: LogBuffer = Arc::new(Mutex::new(VecDeque::new()));
    let total: usize = MAX_BUFFERED_LOGS + 15;
    for idx in 0..total {
        push_buffered_log(
            &buffer,
            make_log_event(LEVEL_INFO, CATEGORY_SYS, "test", format!("msg-{idx}")),
        );
    }

    let snap = snapshot_buffered_logs(&buffer);
    assert_eq!(snap.len(), MAX_BUFFERED_LOGS);
    assert_eq!(snap[0].message, "msg-15");
    assert_eq!(
        snap[MAX_BUFFERED_LOGS - 1].message,
        format!("msg-{}", total - 1)
    );

    clear_buffered_logs(&buffer);
    assert_eq!(snapshot_buffered_logs(&buffer).len(), 0);
}

#[test]
fn buffered_logs_recover_from_poisoned_mutex() {
    let buffer: LogBuffer = Arc::new(Mutex::new(VecDeque::new()));
    let poison_target: LogBuffer = Arc::clone(&buffer);
    let _ = std::thread::spawn(move || {
        let mut guard = poison_target.lock().expect("acquire before poison");
        guard.push_back(make_log_event(LEVEL_INFO, CATEGORY_SYS, "poison", "before"));
        panic!("intentional poison");
    })
    .join();

    assert!(buffer.is_poisoned());
    push_buffered_log(
        &buffer,
        make_log_event(LEVEL_OK, CATEGORY_SYS, "recover", "after"),
    );
    let snap = snapshot_buffered_logs(&buffer);
    assert_eq!(snap.len(), 2);
    assert_eq!(snap[1].message, "after");

    clear_buffered_logs(&buffer);
    assert_eq!(snapshot_buffered_logs(&buffer).len(), 0);
}

#[test]
fn tracked_state_recovers_from_poisoned_mutex() {
    let tracked: Arc<Mutex<TrackedProcess>> = Arc::new(Mutex::new(TrackedProcess::default()));
    let poison_target: Arc<Mutex<TrackedProcess>> = Arc::clone(&tracked);
    let _ = std::thread::spawn(move || {
        let _guard = poison_target.lock().expect("acquire tracked before poison");
        panic!("intentional tracked poison");
    })
    .join();

    assert!(tracked.is_poisoned());
    let outcome = reconcile_running_game_state(&tracked, None).expect("reconcile after poison");
    assert_eq!(outcome.snapshot.status, ProcessLifecycle::Idle);

    let (gen_id, _prev) =
        try_begin_launch_slot(&tracked, "内蔵DLL (1件)").expect("claim slot after poison");
    assert_eq!(gen_id, 1);
}

#[test]
fn launch_slot_guard_rolls_back_when_armed_and_skips_when_disarmed_or_stale() {
    let tracked: Arc<Mutex<TrackedProcess>> = Arc::new(Mutex::new(TrackedProcess::default()));
    let (gen1, _) = try_begin_launch_slot(&tracked, "mode-1").expect("claim gen1");
    {
        let _armed: LaunchSlotGuard = LaunchSlotGuard::new(Arc::clone(&tracked), gen1, "mode-1");
    }
    {
        let guard = tracked.lock().expect("lock after armed drop");
        assert!(!guard.launching);
        assert_eq!(guard.snapshot.status, ProcessLifecycle::Idle);
    }

    let (gen2, _) = try_begin_launch_slot(&tracked, "mode-2").expect("claim gen2");
    {
        let mut disarmed: LaunchSlotGuard =
            LaunchSlotGuard::new(Arc::clone(&tracked), gen2, "mode-2");
        disarmed.disarm();
    }
    {
        let guard = tracked.lock().expect("lock after disarmed drop");
        assert!(guard.launching);
        assert_eq!(guard.snapshot.status, ProcessLifecycle::Injecting);
    }

    // A stale guard from gen1 must never clobber active gen2 state.
    {
        let _stale: LaunchSlotGuard = LaunchSlotGuard::new(Arc::clone(&tracked), gen1, "stale");
    }
    {
        let guard = tracked.lock().expect("lock after stale drop");
        assert!(guard.launching);
        assert_eq!(guard.generation, gen2);
        assert_eq!(guard.snapshot.status, ProcessLifecycle::Injecting);
    }
}

#[test]
fn embedded_client_app_version_parses_for_release_and_prerelease_updater_checks() {
    let parsed = dh_updater::parse_semver(APP_VERSION).expect("APP_VERSION must be valid SemVer");
    assert_eq!(parsed.normalized_string(), APP_VERSION);
}

#[test]
fn process_snapshot_serializes_starting_steam_and_optional_status_detail() {
    let snap = ProcessSnapshot {
        status: ProcessLifecycle::StartingSteam,
        pid: None,
        exit_code: None,
        mode_label: "内蔵DLL (2件 / Frida未使用)".to_string(),
        status_detail: Some("Steam のログイン完了を待機中...".to_string()),
    };
    let json = serde_json::to_string(&snap).expect("serialize StartingSteam snapshot");
    assert!(json.contains(r#""status":"starting_steam""#));
    assert!(json.contains(r#""statusDetail":"Steam のログイン完了を待機中...""#));

    let idle = ProcessSnapshot::default();
    let idle_json = serde_json::to_string(&idle).expect("serialize idle snapshot");
    assert!(idle_json.contains(r#""status":"idle""#));
    assert!(!idle_json.contains("statusDetail"));
}

#[test]
fn bundled_client_wiki_url_is_valid_https_and_serializes_in_state_response() {
    assert_eq!(APP_WIKI_URL, "https://dh.asashishi.com/");
    assert!(dh_win32::validate_https_url(APP_WIKI_URL).is_ok());

    let response = LauncherStateResponse {
        config: LauncherConfig::default(),
        statuses: FileStatuses { exe_exists: false },
        process: ProcessSnapshot::default(),
        logs: Vec::new(),
        builtin_meta: Vec::new(),
        pak_mods: None,
        license_url: APP_LICENSE_URL.to_string(),
        wiki_url: APP_WIKI_URL.to_string(),
        version: APP_VERSION.to_string(),
    };
    let json = serde_json::to_string(&response).expect("serialize LauncherStateResponse");
    assert!(json.contains(r#""wikiUrl":"https://dh.asashishi.com/""#));
}
