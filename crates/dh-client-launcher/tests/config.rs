use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dh_client_launcher::config::{
    describe_launch_mode, diagnose_missing_exe_file, evaluate_file_statuses,
    format_missing_exe_diagnostics, load_or_create_config_in, normalize_display_path,
    resolve_base_dir_detailed, resolve_base_dir_from, resolve_entry_path, save_config_in,
};
use dh_client_launcher::consts::app::{APP_LICENSE_TEXT, MAIN_WINDOW_TITLE};
use dh_client_launcher::consts::config::{
    CONFIG_FILE_NAME, DEFAULT_EXE_RELATIVE_PATH, MAX_CONFIG_FILE_BYTES,
};
use dh_client_launcher::structs::builtin_dlls::BuiltinDllConfig;
use dh_client_launcher::structs::config::{BaseDirResolution, LauncherConfig};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq: u64 = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dh_client_launcher_{prefix}_{}_{}",
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        assert!(
            fs::create_dir_all(&dir).is_ok(),
            "create temp test dir: {}",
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

fn touch(path: &Path) {
    if let Some(parent) = path.parent() {
        assert!(
            fs::create_dir_all(parent).is_ok(),
            "create parent dirs: {}",
            parent.display()
        );
    }
    assert!(
        fs::write(path, b"stub").is_ok(),
        "write stub file: {}",
        path.display()
    );
}

#[test]
fn default_config_uses_relative_exe_path_and_builtin_defaults() {
    let cfg: LauncherConfig = LauncherConfig::default();
    assert_eq!(cfg.exe_path, DEFAULT_EXE_RELATIVE_PATH);
    assert!(cfg.builtin.eos_fix);
    assert!(cfg.builtin.client_console);
    assert!(!cfg.builtin.voice_chat);
}

#[test]
fn load_or_create_config_creates_file_with_builtin_toggles() {
    let tmp: TempDirGuard = TempDirGuard::new("cfg_autocreate");

    let cfg: LauncherConfig = load_or_create_config_in(tmp.path()).expect("load or create config");

    assert!(tmp.path().join(CONFIG_FILE_NAME).is_file());
    assert_eq!(cfg.exe_path, DEFAULT_EXE_RELATIVE_PATH);
    assert!(cfg.builtin.eos_fix);
    assert!(cfg.builtin.client_console);
    assert!(!cfg.builtin.voice_chat);
}

#[test]
fn load_or_create_config_ignores_legacy_launch_args_and_external_fields() {
    let tmp: TempDirGuard = TempDirGuard::new("cfg_legacy");
    let legacy_json: &str = r#"{
  "exePath": "./DreadHunger-Win64-Shipping.exe",
  "launchArgs": "-dx11 -windowed",
  "builtin": {
    "eosFix": false,
    "voiceChat": true
  },
  "dlls": [
    {
      "path": "./custom.dll",
      "name": "custom.dll",
      "enabled": true
    }
  ],
  "scripts": [
    {
      "path": "./client_scripts/hud.js",
      "name": "hud.js",
      "enabled": true
    }
  ],
  "jsScripts": ["./legacy.js"]
}"#;
    fs::write(tmp.path().join(CONFIG_FILE_NAME), legacy_json).expect("write legacy json");

    let parsed: LauncherConfig =
        load_or_create_config_in(tmp.path()).expect("legacy config must deserialize cleanly");
    assert_eq!(parsed.exe_path, "./DreadHunger-Win64-Shipping.exe");
    assert!(!parsed.builtin.eos_fix);
    assert!(parsed.builtin.client_console);
    assert!(parsed.builtin.voice_chat);

    let minimal_tmp: TempDirGuard = TempDirGuard::new("cfg_minimal");
    fs::write(
        minimal_tmp.path().join(CONFIG_FILE_NAME),
        r#"{"exePath": "./game.exe"}"#,
    )
    .expect("write minimal json");
    let minimal: LauncherConfig =
        load_or_create_config_in(minimal_tmp.path()).expect("minimal config must apply defaults");
    assert!(minimal.builtin.eos_fix);
    assert!(minimal.builtin.client_console);
    assert!(!minimal.builtin.voice_chat);
}

#[test]
fn save_and_reload_config_roundtrip_preserves_builtin_fields_without_removed_keys() {
    let tmp: TempDirGuard = TempDirGuard::new("cfg_roundtrip");
    let original: LauncherConfig = LauncherConfig {
        exe_path: "./DreadHunger-Win64-Shipping.exe".to_string(),
        builtin: BuiltinDllConfig {
            eos_fix: false,
            client_console: false,
            voice_chat: true,
        },
    };

    save_config_in(tmp.path(), &original).expect("save config");
    let raw: String =
        fs::read_to_string(tmp.path().join(CONFIG_FILE_NAME)).expect("read saved config");
    assert!(!raw.contains("launchArgs"));
    assert!(!raw.contains("\"dlls\""));
    assert!(!raw.contains("\"scripts\""));
    assert!(raw.contains("\"eosFix\": false"));

    let reloaded: LauncherConfig = load_or_create_config_in(tmp.path()).expect("reload config");
    assert_eq!(reloaded, original);
}

#[test]
fn evaluate_file_statuses_tracks_existing_and_missing_exe() {
    let tmp: TempDirGuard = TempDirGuard::new("cfg_statuses");
    let cfg: LauncherConfig = LauncherConfig::default();

    let missing = evaluate_file_statuses(tmp.path(), &cfg);
    assert!(!missing.exe_exists);

    touch(
        &tmp.path()
            .join("DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe"),
    );
    let present = evaluate_file_statuses(tmp.path(), &cfg);
    assert!(present.exe_exists);
}

#[test]
fn normalize_display_path_returns_relative_for_children() {
    let tmp: TempDirGuard = TempDirGuard::new("cfg_norm_path");
    let child: PathBuf = tmp
        .path()
        .join("DreadHunger")
        .join("Binaries")
        .join("Win64")
        .join("DreadHunger-Win64-Shipping.exe");
    touch(&child);

    let normalized: String = normalize_display_path(tmp.path(), &child);
    assert_eq!(
        normalized,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe"
    );
}

#[test]
fn resolve_entry_path_strips_curdir_and_normalizes_separators() {
    let base: PathBuf = PathBuf::from(r"D:\SteamLibrary\steamapps\common\Dread Hunger");
    let resolved: PathBuf = resolve_entry_path(&base, DEFAULT_EXE_RELATIVE_PATH);
    let rendered: String = resolved.display().to_string();
    assert_eq!(
        rendered,
        r"D:\SteamLibrary\steamapps\common\Dread Hunger\DreadHunger\Binaries\Win64\DreadHunger-Win64-Shipping.exe"
    );
    assert!(!rendered.contains("./"));
    assert!(!rendered.contains('/'));

    let parent_collapsed: PathBuf =
        resolve_entry_path(&base, "./DreadHunger/Binaries/../Binaries/Win64/game.exe");
    assert_eq!(
        parent_collapsed.display().to_string(),
        r"D:\SteamLibrary\steamapps\common\Dread Hunger\DreadHunger\Binaries\Win64\game.exe"
    );
}

#[test]
fn describe_launch_mode_covers_all_modes() {
    assert!(describe_launch_mode(0, 0).contains("通常起動"));
    assert!(describe_launch_mode(2, 0).contains("内蔵DLL"));
    assert!(describe_launch_mode(2, 0).contains("Frida未使用"));
    assert!(describe_launch_mode(0, 1).contains("内蔵JS"));
    assert!(describe_launch_mode(2, 1).contains("内蔵DLL"));
    assert!(describe_launch_mode(2, 1).contains("内蔵JS"));
}

#[test]
fn embedded_license_text_is_present() {
    assert!(APP_LICENSE_TEXT.len() > 1000);
    assert!(APP_LICENSE_TEXT.contains("DH_Tool_JA"));
    assert!(APP_LICENSE_TEXT.contains("日本語"));
    assert_eq!(
        MAIN_WINDOW_TITLE,
        "DH_ClientLauncher — クライアントランチャー"
    );
    assert!(!MAIN_WINDOW_TITLE.contains("Dread Hunger"));
}

#[test]
fn load_or_create_config_rejects_oversized_file_and_accepts_utf8_bom() {
    let oversized_tmp: TempDirGuard = TempDirGuard::new("cfg_oversized");
    let oversized_len: usize = usize::try_from(MAX_CONFIG_FILE_BYTES).expect("fits usize") + 64;
    let oversized_bytes: Vec<u8> = vec![b' '; oversized_len];
    fs::write(oversized_tmp.path().join(CONFIG_FILE_NAME), oversized_bytes)
        .expect("write oversized config");
    let err: String = load_or_create_config_in(oversized_tmp.path())
        .expect_err("oversized config must be rejected");
    assert!(err.contains("上限"));

    let bom_tmp: TempDirGuard = TempDirGuard::new("cfg_bom");
    let bom_json: String =
        "\u{FEFF}{\"exePath\":\"./game.exe\",\"builtin\":{\"eosFix\":true,\"voiceChat\":true}}"
            .to_string();
    fs::write(bom_tmp.path().join(CONFIG_FILE_NAME), bom_json).expect("write bom config");
    let parsed: LauncherConfig =
        load_or_create_config_in(bom_tmp.path()).expect("BOM config must parse");
    assert_eq!(parsed.exe_path, "./game.exe");
    assert!(parsed.builtin.eos_fix);
    assert!(parsed.builtin.voice_chat);
}

#[test]
fn save_config_in_leaves_no_temp_residue_files() {
    let tmp: TempDirGuard = TempDirGuard::new("cfg_atomic_clean");
    let cfg: LauncherConfig = LauncherConfig::default();
    save_config_in(tmp.path(), &cfg).expect("atomic save config");
    save_config_in(tmp.path(), &cfg).expect("overwrite existing config atomically");

    let leftover_temps: Vec<String> = fs::read_dir(tmp.path())
        .expect("read config dir")
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        })
        .collect();
    assert_eq!(leftover_temps, Vec::<String>::new());
}

#[test]
fn resolve_base_dir_from_falls_back_to_exe_dir_when_cwd_lacks_client_layout() {
    let wrong_cwd: TempDirGuard = TempDirGuard::new("base_wrong_cwd");
    let game_dir: TempDirGuard = TempDirGuard::new("base_game_dir");
    touch(
        &game_dir
            .path()
            .join("DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe"),
    );

    // Simulates browser download "Open" / UAC "Run as Administrator" (C:\Windows\System32)
    // / Desktop shortcut without Start-in: cwd is unrelated while exe sits in the game folder.
    let resolved: PathBuf = resolve_base_dir_from(Some(wrong_cwd.path()), Some(game_dir.path()));
    assert_eq!(resolved, game_dir.path());

    // Even if wrong_cwd accidentally has a stray launcher_config.json, exe_dir's real game layout wins.
    touch(&wrong_cwd.path().join(CONFIG_FILE_NAME));
    let resolved_over_stray_cfg: PathBuf =
        resolve_base_dir_from(Some(wrong_cwd.path()), Some(game_dir.path()));
    assert_eq!(resolved_over_stray_cfg, game_dir.path());

    // Conversely, when cwd explicitly holds the game layout (e.g. dev launching from game root
    // with exe in dist/), cwd is respected.
    let dist_dir: TempDirGuard = TempDirGuard::new("base_dist_dir");
    let resolved_cwd_game: PathBuf =
        resolve_base_dir_from(Some(game_dir.path()), Some(dist_dir.path()));
    assert_eq!(resolved_cwd_game, game_dir.path());

    // When neither folder contains the game layout, prefer exe_dir so config stays next to the launcher.
    let standalone_exe_dir: TempDirGuard = TempDirGuard::new("base_standalone");
    let empty_cwd: TempDirGuard = TempDirGuard::new("base_empty_cwd");
    let resolved_standalone: PathBuf =
        resolve_base_dir_from(Some(empty_cwd.path()), Some(standalone_exe_dir.path()));
    assert_eq!(resolved_standalone, standalone_exe_dir.path());
}

#[test]
fn diagnose_missing_exe_file_classifies_existing_directory_and_not_found() {
    let tmp: TempDirGuard = TempDirGuard::new("diag_missing_exe");
    let present_file: PathBuf = tmp.path().join("present.exe");
    touch(&present_file);

    assert_eq!(diagnose_missing_exe_file(&present_file), None);

    let dir_reason: String =
        diagnose_missing_exe_file(tmp.path()).expect("directory must report diagnostic reason");
    assert!(dir_reason.contains("ディレクトリ"));

    let missing_file: PathBuf = tmp.path().join("DreadHunger/Binaries/Win64/missing.exe");
    let missing_reason: String =
        diagnose_missing_exe_file(&missing_file).expect("missing file must report reason");
    assert!(missing_reason.contains("存在しません"));
    assert!(missing_reason.contains("os error"));
}

#[test]
fn format_missing_exe_diagnostics_reports_paths_game_dir_status_and_os_error() {
    let tmp: TempDirGuard = TempDirGuard::new("diag_format");
    let fake_cwd: PathBuf = tmp.path().join("cwd_dir");
    let fake_exe: PathBuf = tmp.path().join("DH_ClientLauncher.exe");
    let resolution: BaseDirResolution = BaseDirResolution {
        initial_cwd: Some(fake_cwd.clone()),
        current_exe: Some(fake_exe.clone()),
        base_dir: tmp.path().to_path_buf(),
    };

    // Case 1: DreadHunger folder itself is absent (e.g. sandbox/temp/wrong directory)
    let (warn_missing_dir, info_missing_dir): (String, String) =
        format_missing_exe_diagnostics(&resolution, DEFAULT_EXE_RELATIVE_PATH, false);
    assert!(warn_missing_dir.contains("DreadHunger-Win64-Shipping.exe"));
    assert!(warn_missing_dir.contains("os error"));
    assert!(info_missing_dir.contains(&fake_exe.display().to_string()));
    assert!(info_missing_dir.contains(&fake_cwd.display().to_string()));
    assert!(info_missing_dir.contains("DreadHungerフォルダ=不在"));
    assert!(info_missing_dir.contains("既存設定=なし"));

    // Case 2: DreadHunger folder exists, but the shipping exe inside is missing (e.g. AV quarantine)
    fs::create_dir_all(tmp.path().join("DreadHunger")).expect("create DreadHunger subdir");
    let (warn_present_dir, info_present_dir): (String, String) =
        format_missing_exe_diagnostics(&resolution, DEFAULT_EXE_RELATIVE_PATH, true);
    assert!(warn_present_dir.contains("os error"));
    assert!(info_present_dir.contains("DreadHungerフォルダ=存在"));
    assert!(info_present_dir.contains("既存設定=あり"));

    // Case 3: Empty configured path handled cleanly without crashing
    let (warn_empty, info_empty): (String, String) =
        format_missing_exe_diagnostics(&resolution, "   ", false);
    assert!(warn_empty.contains("空です"));
    assert!(info_empty.contains("base_dir="));

    // Detailed resolver captures live process metadata cleanly
    let live: BaseDirResolution = resolve_base_dir_detailed();
    assert!(live.current_exe.is_some());
    assert!(!live.base_dir.as_os_str().is_empty());
}
