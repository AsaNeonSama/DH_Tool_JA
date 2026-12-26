use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dh_client_launcher::config::{
    evaluate_file_statuses, load_or_create_config_in, save_config_in,
};
use dh_client_launcher::consts::config::{CONFIG_FILE_NAME, DEFAULT_EXE_RELATIVE_PATH};
use dh_client_launcher::consts::discovery::MAX_STEAM_LIBRARY_ROOTS;
use dh_client_launcher::discovery::{
    auto_detect_client_exe, init_startup_config_in, parse_steam_library_folders_vdf,
    read_steam_library_folders_vdf_file,
};
use dh_client_launcher::structs::config::{LauncherConfig, StartupConfigInit};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq: u64 = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dh_client_launcher_disc_{prefix}_{}_{}",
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

fn touch(path: &Path) {
    if let Some(parent) = path.parent() {
        assert!(
            fs::create_dir_all(parent).is_ok(),
            "create parent dirs: {}",
            parent.display()
        );
    }
    assert!(
        fs::write(path, b"// stub").is_ok(),
        "write stub: {}",
        path.display()
    );
}

#[test]
fn parse_steam_library_folders_vdf_extracts_escaped_paths() {
    let vdf: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
	"2"
	{
		"path"		"D:\\SteamLibrary"
	}
}
"#;
    let roots: Vec<PathBuf> = parse_steam_library_folders_vdf(vdf);
    assert_eq!(
        roots,
        vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"D:\SteamLibrary"),
        ]
    );
}

#[test]
fn auto_detect_client_exe_finds_relative_executable_first() {
    let tmp: TempDirGuard = TempDirGuard::new("detect_exe");
    touch(
        &tmp.path()
            .join("DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe"),
    );

    let res = auto_detect_client_exe(tmp.path(), false);
    assert_eq!(
        res.found.as_deref(),
        Some("./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe")
    );
    assert_eq!(res.checked_count, 1);

    let empty_tmp: TempDirGuard = TempDirGuard::new("detect_exe_empty");
    let miss = auto_detect_client_exe(empty_tmp.path(), false);
    assert!(miss.found.is_none());
    assert!(miss.checked_count >= 1);
}

#[test]
fn read_steam_library_folders_vdf_file_enforces_size_cap_and_handles_utf8_bom_paths() {
    let tmp: TempDirGuard = TempDirGuard::new("vdf_bounds");
    let vdf_path: PathBuf = tmp.path().join("libraryfolders.vdf");
    let vdf_content: &str = "\u{FEFF}\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\ゲーム\\\\SteamLibrary\"\n\t}\n}\n";
    fs::write(&vdf_path, vdf_content).expect("write vdf");

    let parsed: Vec<PathBuf> =
        read_steam_library_folders_vdf_file(&vdf_path, 4096).expect("read bounded vdf");
    assert_eq!(parsed, vec![PathBuf::from(r"D:\ゲーム\SteamLibrary")]);

    let rejected: Option<Vec<PathBuf>> = read_steam_library_folders_vdf_file(&vdf_path, 16);
    assert!(rejected.is_none());
}

#[test]
fn parse_steam_library_folders_vdf_caps_root_count() {
    let mut big_vdf: String = String::from("\"libraryfolders\"\n{\n");
    for idx in 0..(MAX_STEAM_LIBRARY_ROOTS + 40) {
        let _ = writeln!(big_vdf, "\t\"path\"\t\t\"D:\\\\Lib_{idx}\"");
    }
    big_vdf.push_str("}\n");

    let roots: Vec<PathBuf> = parse_steam_library_folders_vdf(&big_vdf);
    assert_eq!(roots.len(), MAX_STEAM_LIBRARY_ROOTS);
}

#[test]
fn init_startup_config_in_auto_detects_on_first_launch_and_heals_stale_path() {
    // 1. Standard game root layout: canonical default path already exists -> no fallback rewrite needed.
    let standard_root: TempDirGuard = TempDirGuard::new("startup_standard");
    touch(
        &standard_root
            .path()
            .join("DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe"),
    );
    let init_std: StartupConfigInit = init_startup_config_in(standard_root.path(), false);
    assert!(!init_std.had_existing_config);
    assert_eq!(init_std.auto_detected_path, None);
    assert_eq!(init_std.config.exe_path, DEFAULT_EXE_RELATIVE_PATH);
    assert!(evaluate_file_statuses(standard_root.path(), &init_std.config).exe_exists);
    assert!(standard_root.path().join(CONFIG_FILE_NAME).is_file());

    // 2. Non-canonical subfolder layout (e.g. Dread Hunger\Launcher\) does not match extra relative guesses.
    let game_parent: TempDirGuard = TempDirGuard::new("startup_subfolder");
    touch(
        &game_parent
            .path()
            .join("DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe"),
    );
    let sub_dir: PathBuf = game_parent.path().join("Launcher");
    fs::create_dir_all(&sub_dir).expect("create subfolder");
    let init_sub: StartupConfigInit = init_startup_config_in(&sub_dir, false);
    assert!(!init_sub.had_existing_config);
    assert_eq!(init_sub.auto_detected_path, None);
    assert_eq!(init_sub.config.exe_path, DEFAULT_EXE_RELATIVE_PATH);
    assert!(!evaluate_file_statuses(&sub_dir, &init_sub.config).exe_exists);
    assert!(sub_dir.join(CONFIG_FILE_NAME).is_file());

    // 3. Existing config pointing to a valid custom exe is preserved verbatim.
    let custom_exe: PathBuf = standard_root.path().join("CustomClient.exe");
    touch(&custom_exe);
    let custom_cfg: LauncherConfig = LauncherConfig {
        exe_path: "./CustomClient.exe".to_string(),
        ..LauncherConfig::default()
    };
    save_config_in(standard_root.path(), &custom_cfg).expect("save custom config");
    let init_custom: StartupConfigInit = init_startup_config_in(standard_root.path(), false);
    assert!(init_custom.had_existing_config);
    assert_eq!(init_custom.auto_detected_path, None);
    assert_eq!(init_custom.config.exe_path, "./CustomClient.exe");

    // 4. Existing config with stale missing path heals back to canonical relative exe when present.
    let stale_cfg: LauncherConfig = LauncherConfig {
        exe_path: "./MissingOldPath.exe".to_string(),
        ..LauncherConfig::default()
    };
    save_config_in(standard_root.path(), &stale_cfg).expect("save stale config");
    let init_healed: StartupConfigInit = init_startup_config_in(standard_root.path(), false);
    assert!(init_healed.had_existing_config);
    assert_eq!(
        init_healed.auto_detected_path.as_deref(),
        Some(DEFAULT_EXE_RELATIVE_PATH)
    );
    assert_eq!(init_healed.config.exe_path, DEFAULT_EXE_RELATIVE_PATH);
    assert!(evaluate_file_statuses(standard_root.path(), &init_healed.config).exe_exists);
    let persisted: LauncherConfig =
        load_or_create_config_in(standard_root.path()).expect("reload healed startup config");
    assert_eq!(persisted.exe_path, DEFAULT_EXE_RELATIVE_PATH);

    // 5. Empty folder with no game present still creates default config cleanly.
    let empty_dir: TempDirGuard = TempDirGuard::new("startup_empty");
    let init_empty: StartupConfigInit = init_startup_config_in(empty_dir.path(), false);
    assert!(!init_empty.had_existing_config);
    assert_eq!(init_empty.auto_detected_path, None);
    assert_eq!(init_empty.config.exe_path, DEFAULT_EXE_RELATIVE_PATH);
    assert!(empty_dir.path().join(CONFIG_FILE_NAME).is_file());
}
