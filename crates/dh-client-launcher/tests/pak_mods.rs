use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dh_client_launcher::consts::pak_mods::{
    MANAGED_PAK_MODS_DIR_NAME, OFFICIAL_BASE_SIG_SHA512, OFFICIAL_SIG_EMBEDDED_LEN,
    OFFICIAL_SIG_IS_COMPRESSED, OFFICIAL_SIG_RAW_LEN,
};
use dh_client_launcher::pak_mods::gdrive::{
    build_gdrive_download_url, extract_cookie_pair, extract_gdrive_file_id, is_html_content_type,
    parse_gdrive_interstitial_form, parse_https_url, resolve_redirect_url,
};
use dh_client_launcher::pak_mods::paths::{
    managed_file_path, resolve_pak_paths, sig_filename_for_pak, validate_safe_pak_filename,
};
use dh_client_launcher::pak_mods::verify::{
    install_verified_sig_for_pak, is_valid_sha512_hex, load_embedded_official_sig_bytes,
    pre_launch_verify_entries, sha512_bytes_hex, sha512_file_hex, verify_embedded_official_sig,
    verify_manifest_entries,
};
use dh_client_launcher::pak_mods::{
    delete_managed_pak_mod, download_and_install_pak_mod, load_embedded_manifest,
};
use dh_client_launcher::structs::pak_mods::{
    PakDownloadProgressEvent, PakModManifestEntry, PakModStatusKind, PakModsOverview,
    PakProgressCallback, ParsedHttpsUrl, ResolvedPakPaths,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq: u64 = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dh_client_launcher_pak_{prefix}_{}_{}",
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

fn write_bytes(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        assert!(fs::create_dir_all(parent).is_ok());
    }
    assert!(fs::write(path, data).is_ok());
}

fn sample_official_sig_bytes() -> Vec<u8> {
    let sig_asset: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("advanced_content")
        .join("client")
        .join("paked")
        .join("totem_spells")
        .join("DH_TotemSpells_Client_p.sig");
    match fs::read(&sig_asset) {
        Ok(bytes) => bytes,
        Err(err) => panic!(
            "read staged official sig asset {}: {err}",
            sig_asset.display()
        ),
    }
}

#[test]
fn embedded_pak_manifest_is_valid_and_matches_staged_totem_spells_pak_sha512() {
    let entries: Vec<PakModManifestEntry> =
        load_embedded_manifest().expect("embedded manifest must parse");
    assert_ne!(entries.len(), 0);

    let totem: &PakModManifestEntry = entries
        .iter()
        .find(|e| e.id == "totem_spells")
        .expect("totem_spells entry must exist");
    assert_eq!(totem.pak_filename, "DH_TotemSpells_Client_p.pak");
    for spell_name in [
        "爆弾ネズミ",
        "船体爆破",
        "テレポート",
        "威嚇",
        "エネルギー譲渡",
    ] {
        assert!(
            totem.description.contains(spell_name),
            "totem_spells description must include {spell_name}"
        );
    }
    assert_eq!(
        extract_gdrive_file_id(&totem.google_drive_url).expect("totem_spells gdrive url valid"),
        "1-wQ6IwBz2677D16pY8Vh_SXdFTqaid_m"
    );
    assert!(is_valid_sha512_hex(&totem.sha512));
    assert!(validate_safe_pak_filename(&totem.pak_filename).is_ok());

    let staged_pak: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("advanced_content")
        .join("client")
        .join("paked")
        .join("totem_spells")
        .join("DH_TotemSpells_Client_p.pak");
    let actual_pak_sha: String = sha512_file_hex(&staged_pak).expect("hash staged pak");
    assert_eq!(totem.sha512, actual_pak_sha);

    let official_sig: Vec<u8> = sample_official_sig_bytes();
    assert_eq!(sha512_bytes_hex(&official_sig), OFFICIAL_BASE_SIG_SHA512);
    assert!(verify_embedded_official_sig().is_ok());
    let embedded_sig: Vec<u8> =
        load_embedded_official_sig_bytes().expect("load embedded official sig");
    assert_eq!(embedded_sig.len(), OFFICIAL_SIG_RAW_LEN);
    assert_eq!(embedded_sig, official_sig);
    const {
        assert!(OFFICIAL_SIG_EMBEDDED_LEN <= OFFICIAL_SIG_RAW_LEN);
        assert!(OFFICIAL_SIG_IS_COMPRESSED == (OFFICIAL_SIG_EMBEDDED_LEN < OFFICIAL_SIG_RAW_LEN));
    }
}

#[test]
fn gdrive_url_parser_supports_all_share_formats_and_rejects_invalid_hosts() {
    let id: &str = "1AbCdEfGhIjKlMnOpQrStUvWxYz012345";
    let expected: String =
        format!("https://drive.usercontent.google.com/download?id={id}&export=download&confirm=t");

    let variants: [&str; 6] = [
        &format!("https://drive.google.com/file/d/{id}/view?usp=sharing"),
        &format!("https://drive.google.com/file/d/{id}/edit?usp=drive_link"),
        &format!("https://drive.google.com/open?id={id}"),
        &format!("https://drive.google.com/uc?export=download&id={id}"),
        &format!("https://drive.usercontent.google.com/download?id={id}&export=download&confirm=t"),
        id,
    ];
    for raw in variants {
        assert_eq!(extract_gdrive_file_id(raw).expect("extract id"), id);
        assert_eq!(build_gdrive_download_url(raw).expect("build url"), expected);
    }

    assert!(extract_gdrive_file_id("").is_err());
    assert!(extract_gdrive_file_id("short").is_err());
    assert!(
        extract_gdrive_file_id("https://example.com/file/d/1AbCdEfGhIjKlMnOpQrStUvWxYz").is_err()
    );
    assert!(
        extract_gdrive_file_id("ftp://drive.google.com/open?id=1AbCdEfGhIjKlMnOpQrStUvWxYz")
            .is_err()
    );
}

#[test]
fn gdrive_interstitial_form_parser_extracts_hidden_params_and_rejects_error_pages() {
    let html: &str = r#"<!DOCTYPE html>
<html><body>
<form id="download-form" action="https://drive.usercontent.google.com/download" method="get">
  <input type="submit" id="uc-download-link" value="Download anyway">
  <input type="hidden" name="id" value="1AbCdEfGhIjKlMnOpQrStUvWxYz012345">
  <input type="hidden" name="export" value="download">
  <input type="hidden" name="confirm" value="t">
  <input type="hidden" name="uuid" value="9f8e7d6c-1234-5678-90ab-cdef12345678">
  <input type="hidden" name="at" value="APZUnTU_abc+123/456:1700000000">
</form>
</body></html>"#;

    let follow_url: String =
        parse_gdrive_interstitial_form(html).expect("parse virus scan interstitial");
    assert!(follow_url.starts_with("https://drive.usercontent.google.com/download?"));
    assert!(follow_url.contains("id=1AbCdEfGhIjKlMnOpQrStUvWxYz012345"));
    assert!(follow_url.contains("export=download"));
    assert!(follow_url.contains("confirm=t"));
    assert!(follow_url.contains("uuid=9f8e7d6c-1234-5678-90ab-cdef12345678"));
    assert!(follow_url.contains("at=APZUnTU_abc%2B123%2F456%3A1700000000"));

    assert!(is_html_content_type("text/html; charset=utf-8"));
    assert!(!is_html_content_type("application/octet-stream"));

    let quota_html: &str = "<html><body>Sorry, too many users have viewed or downloaded this file recently (quota exceeded).</body></html>";
    let quota_err: String =
        parse_gdrive_interstitial_form(quota_html).expect_err("quota html must be rejected");
    assert!(quota_err.contains("上限"));

    let login_html: &str =
        "<html><body><a href='https://accounts.google.com/ServiceLogin'>Sign in</a></body></html>";
    let login_err: String =
        parse_gdrive_interstitial_form(login_html).expect_err("login wall must be rejected");
    assert!(login_err.contains("一般公開"));

    let base: ParsedHttpsUrl =
        parse_https_url("https://drive.google.com/uc?id=abc").expect("parse https");
    assert_eq!(
        resolve_redirect_url(&base, "/download?id=abc&confirm=t").expect("relative redirect"),
        "https://drive.google.com/download?id=abc&confirm=t"
    );
    assert!(resolve_redirect_url(&base, "http://drive.google.com/insecure").is_err());

    assert_eq!(
        extract_cookie_pair("NID=511=xyz; Path=/; HttpOnly"),
        Some(("NID".to_string(), "511=xyz".to_string()))
    );
}

#[test]
fn resolve_pak_paths_supports_both_shipping_and_bootstrap_exe_layouts() {
    let tmp: TempDirGuard = TempDirGuard::new("paths");
    let game_root: PathBuf = tmp.path().join("Dread Hunger");
    let shipping_exe: PathBuf = game_root
        .join("DreadHunger")
        .join("Binaries")
        .join("Win64")
        .join("DreadHunger-Win64-Shipping.exe");
    let bootstrap_exe: PathBuf = game_root.join("DreadHunger.exe");
    let paks_dir: PathBuf = game_root.join("DreadHunger").join("Content").join("Paks");

    write_bytes(&shipping_exe, b"MZ");
    write_bytes(&bootstrap_exe, b"MZ");
    fs::create_dir_all(&paks_dir).expect("create paks dir");

    let from_shipping: ResolvedPakPaths = resolve_pak_paths(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
    )
    .expect("resolve from shipping exe");
    let from_bootstrap: ResolvedPakPaths =
        resolve_pak_paths(&game_root, "./DreadHunger.exe").expect("resolve from bootstrap exe");

    assert_eq!(from_shipping.game_root, game_root);
    assert_eq!(from_shipping.paks_dir, paks_dir);
    assert_eq!(
        from_shipping.managed_dir,
        paks_dir.join(MANAGED_PAK_MODS_DIR_NAME)
    );
    assert_eq!(from_bootstrap, from_shipping);

    assert!(validate_safe_pak_filename("DH_TotemSpells_Client_p.pak").is_ok());
    assert_eq!(
        sig_filename_for_pak("DH_TotemSpells_Client_p.pak").expect("derive sig"),
        "DH_TotemSpells_Client_p.sig"
    );
    assert!(validate_safe_pak_filename("../escape.pak").is_err());
    assert!(validate_safe_pak_filename("sub/mod.pak").is_err());
    assert!(validate_safe_pak_filename("not_a_pak.txt").is_err());
    assert!(managed_file_path(&from_shipping.managed_dir, "..\\evil.pak").is_err());
}

#[test]
fn verify_embedded_sig_generation_pre_launch_gate_and_isolated_delete_work_without_local_base_sig()
{
    let tmp: TempDirGuard = TempDirGuard::new("e2e");
    let game_root: PathBuf = tmp.path().join("Game");
    let shipping_exe: PathBuf = game_root
        .join("DreadHunger")
        .join("Binaries")
        .join("Win64")
        .join("DreadHunger-Win64-Shipping.exe");
    let paks_dir: PathBuf = game_root.join("DreadHunger").join("Content").join("Paks");
    let other_player_mod: PathBuf = paks_dir.join("~mods").join("OtherPlayerMod_p.pak");

    // Deliberately DO NOT create any local `DreadHunger-WindowsNoEditor.sig` — the launcher must
    // generate `.sig` directly from its built-in embedded verified official `.sig` payload.
    write_bytes(&shipping_exe, b"MZ");
    fs::create_dir_all(&paks_dir).expect("create paks dir");
    write_bytes(&other_player_mod, b"player-mod-must-stay-untouched");

    let paths: ResolvedPakPaths = resolve_pak_paths(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
    )
    .expect("resolve paths");

    let pak_payload: &[u8] = b"PAK_V11_SYNTHETIC_PAYLOAD_FOR_SHA512_TEST";
    let expected_sha512: String = sha512_bytes_hex(pak_payload);
    let entry: PakModManifestEntry = PakModManifestEntry {
        id: "test_mod".to_string(),
        name: "テストMOD".to_string(),
        description: "テスト用".to_string(),
        pak_filename: "DH_TestMod_p.pak".to_string(),
        google_drive_url: "https://drive.google.com/file/d/1AbCdEfGhIjKlMnOpQrStUvWxYz012345/view"
            .to_string(),
        sha512: expected_sha512,
    };

    // 1. Not installed -> vanilla launch allowed, status is NotInstalled, embedded sig valid.
    let overview_empty: PakModsOverview =
        verify_manifest_entries(std::slice::from_ref(&entry), Some(&paths));
    assert!(overview_empty.game_root_valid);
    assert!(overview_empty.base_sig_valid);
    assert_eq!(overview_empty.attention_count, 0);
    assert_eq!(
        overview_empty.mods[0].status,
        PakModStatusKind::NotInstalled
    );
    let vanilla_notices: Vec<String> =
        pre_launch_verify_entries(std::slice::from_ref(&entry), Some(&paths))
            .expect("vanilla play must not be blocked");
    assert_eq!(vanilla_notices, Vec::<String>::new());

    // 2. Installed PAK with missing .sig -> status SigMismatch, pre-launch auto-repairs from embedded sig!
    let managed_pak: PathBuf = paths.managed_dir.join("DH_TestMod_p.pak");
    let managed_sig: PathBuf = paths.managed_dir.join("DH_TestMod_p.sig");
    write_bytes(&managed_pak, pak_payload);

    let overview_sig_missing: PakModsOverview =
        verify_manifest_entries(std::slice::from_ref(&entry), Some(&paths));
    assert_eq!(overview_sig_missing.attention_count, 1);
    assert_eq!(
        overview_sig_missing.mods[0].status,
        PakModStatusKind::SigMismatch
    );

    let notices: Vec<String> =
        pre_launch_verify_entries(std::slice::from_ref(&entry), Some(&paths))
            .expect("pre-launch must auto-repair missing sig from embedded payload");
    assert_eq!(notices.len(), 1);
    assert!(managed_sig.is_file());
    assert_eq!(
        sha512_file_hex(&managed_sig).expect("hash repaired sig"),
        OFFICIAL_BASE_SIG_SHA512
    );

    // Direct overwrite repair from tampered `.sig` succeeds and leaves no `.part` residue.
    write_bytes(&managed_sig, b"corrupted-sig");
    let repaired: PathBuf =
        install_verified_sig_for_pak(&paths, "DH_TestMod_p.sig").expect("repair tampered sig");
    assert_eq!(repaired, managed_sig);
    assert_eq!(
        sha512_file_hex(&managed_sig).expect("hash repaired sig 2"),
        OFFICIAL_BASE_SIG_SHA512
    );
    assert!(!paths.managed_dir.join("DH_TestMod_p.sig.part").exists());

    let overview_ok: PakModsOverview =
        verify_manifest_entries(std::slice::from_ref(&entry), Some(&paths));
    assert_eq!(overview_ok.attention_count, 0);
    assert_eq!(overview_ok.mods[0].status, PakModStatusKind::Verified);

    // 3. Corrupt PAK -> status HashMismatch AND pre-launch blocks game startup!
    write_bytes(&managed_pak, b"CORRUPTED_OR_OUTDATED_PAK");
    let overview_bad: PakModsOverview =
        verify_manifest_entries(std::slice::from_ref(&entry), Some(&paths));
    assert_eq!(overview_bad.attention_count, 1);
    assert_eq!(overview_bad.mods[0].status, PakModStatusKind::HashMismatch);

    let launch_err: String = pre_launch_verify_entries(std::slice::from_ref(&entry), Some(&paths))
        .expect_err("corrupt managed pak must block launch");
    assert!(launch_err.contains("SHA-512"));
    assert!(launch_err.contains("MOD管理"));

    // 4. Delete managed PAK -> removes ONLY ~dh_tool_mods files, leaving ~mods untouched!
    let removed: usize = delete_managed_pak_mod(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
        &entry,
    )
    .expect("delete managed pak");
    assert_eq!(removed, 2);
    assert!(!managed_pak.exists());
    assert!(!managed_sig.exists());
    assert!(other_player_mod.is_file());
}

#[test]
fn generic_pak_companion_registry_activates_and_verifies_sha512_only_when_pak_is_installed() {
    use dh_client_launcher::pak_mods::companions::{
        extract_active_pak_companions_in, pak_companion_registry, resolve_active_pak_companions,
    };
    use dh_client_launcher::pak_mods::verify::pre_launch_verify_entries_detailed;
    use dh_client_launcher::structs::pak_companions::{
        ExtractedPakCompanionDll, PakCompanionDllSpec, PreLaunchPakVerifyOutcome,
    };

    let registry: &[PakCompanionDllSpec] = pak_companion_registry();
    assert!(
        registry.iter().any(
            |spec: &PakCompanionDllSpec| spec.pak_mod_id == "totem_spells"
                && spec.file_name == "dh_client_totem_spells.dll"
        ),
        "registry must bind totem_spells to dh_client_totem_spells.dll"
    );

    // No verified PAKs -> zero companion DLLs activated.
    assert_eq!(
        resolve_active_pak_companions(&[]),
        Vec::<&PakCompanionDllSpec>::new()
    );
    assert_eq!(
        resolve_active_pak_companions(&["unknown_mod".to_string()]),
        Vec::<&PakCompanionDllSpec>::new()
    );

    // Verified `totem_spells` PAK -> activates & extracts companion DLL with SHA-512 validation.
    let tmp: TempDirGuard = TempDirGuard::new("companions");
    let cache_root: PathBuf = tmp.path().join("cache");
    let first: Vec<ExtractedPakCompanionDll> =
        extract_active_pak_companions_in(&cache_root, &["totem_spells".to_string()])
            .expect("extract totem_spells companion");
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].pak_mod_id, "totem_spells");
    assert_eq!(first[0].file_name, "dh_client_totem_spells.dll");
    assert!(!first[0].cache_hit);
    assert!(first[0].path.is_file());
    assert_eq!(
        sha512_file_hex(&first[0].path).expect("hash extracted companion"),
        first[0].sha512
    );

    // Second extraction reuses the verified SHA-512 cached DLL.
    let second: Vec<ExtractedPakCompanionDll> =
        extract_active_pak_companions_in(&cache_root, &["totem_spells".to_string()])
            .expect("cache hit for totem_spells companion");
    assert_eq!(second.len(), 1);
    assert!(second[0].cache_hit);
    assert_eq!(second[0].path, first[0].path);

    // End-to-end detailed pre-launch check reports verified_mod_ids only when installed in ~dh_tool_mods.
    let game_root: PathBuf = tmp.path().join("Game");
    let shipping_exe: PathBuf = game_root
        .join("DreadHunger")
        .join("Binaries")
        .join("Win64")
        .join("DreadHunger-Win64-Shipping.exe");
    let paks_dir: PathBuf = game_root.join("DreadHunger").join("Content").join("Paks");
    write_bytes(&shipping_exe, b"MZ");
    fs::create_dir_all(&paks_dir).expect("create paks dir");

    let paths: ResolvedPakPaths = resolve_pak_paths(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
    )
    .expect("resolve paths");
    let pak_bytes: &[u8] = b"SYNTHETIC_TOTEM_SPELLS_PAK";
    let entry: PakModManifestEntry = PakModManifestEntry {
        id: "totem_spells".to_string(),
        name: "カスタムスペル".to_string(),
        description: "テスト".to_string(),
        pak_filename: "DH_TotemSpells_Client_p.pak".to_string(),
        google_drive_url: "https://drive.google.com/file/d/1AbCdEfGhIjKlMnOpQrStUvWxYz012345/view"
            .to_string(),
        sha512: sha512_bytes_hex(pak_bytes),
    };

    let absent: PreLaunchPakVerifyOutcome =
        pre_launch_verify_entries_detailed(std::slice::from_ref(&entry), Some(&paths))
            .expect("absent pak must succeed");
    assert_eq!(absent.verified_mod_ids, Vec::<String>::new());

    write_bytes(&paths.managed_dir.join(&entry.pak_filename), pak_bytes);
    let present: PreLaunchPakVerifyOutcome =
        pre_launch_verify_entries_detailed(std::slice::from_ref(&entry), Some(&paths))
            .expect("installed pak must verify and auto-repair sig");
    assert_eq!(present.verified_mod_ids, vec!["totem_spells".to_string()]);
    assert_eq!(present.repair_notices.len(), 1);
}

#[test]
#[ignore = "live network test against Google Drive; run with --ignored --nocapture"]
fn live_gdrive_download_and_install_totem_spells_end_to_end() {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    use dh_client_launcher::pak_mods::winhttp::download_gdrive_to_part;
    use dh_client_launcher::pak_mods::{evaluate_pak_mods_overview, find_manifest_entry};

    let tmp: TempDirGuard = TempDirGuard::new("live_gdrive");
    let game_root: PathBuf = tmp.path().join("Game");
    let shipping_exe: PathBuf = game_root
        .join("DreadHunger")
        .join("Binaries")
        .join("Win64")
        .join("DreadHunger-Win64-Shipping.exe");
    let paks_dir: PathBuf = game_root.join("DreadHunger").join("Content").join("Paks");
    write_bytes(&shipping_exe, b"MZ");
    fs::create_dir_all(&paks_dir).expect("create paks dir");

    let entry: PakModManifestEntry =
        find_manifest_entry("totem_spells").expect("totem_spells in embedded manifest");
    let direct_url: String =
        build_gdrive_download_url(&entry.google_drive_url).expect("build direct url");
    let probe_part: PathBuf = tmp.path().join("probe.pak.part");
    let cancel: AtomicBool = AtomicBool::new(false);
    let events: Arc<Mutex<Vec<PakDownloadProgressEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_cb: Arc<Mutex<Vec<PakDownloadProgressEvent>>> = Arc::clone(&events);
    let on_progress: PakProgressCallback = Arc::new(move |ev: PakDownloadProgressEvent| {
        if let Ok(mut guard) = events_cb.lock() {
            guard.push(ev);
        }
    });

    let probe = download_gdrive_to_part(&entry.id, &direct_url, &probe_part, &cancel, &on_progress)
        .expect("live WinHTTP Google Drive download must succeed");
    assert_eq!(probe.sha512_hex, entry.sha512);

    // Full end-to-end download -> SHA-512 verify -> embedded `.sig` write -> startup verify.
    let installed_bytes: u64 = download_and_install_pak_mod(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
        &entry,
        &cancel,
        &on_progress,
    )
    .expect("full download_and_install_pak_mod must succeed");
    assert_eq!(installed_bytes, probe.bytes_written);

    let managed_dir: PathBuf = paks_dir.join(MANAGED_PAK_MODS_DIR_NAME);
    let installed_pak: PathBuf = managed_dir.join(&entry.pak_filename);
    let installed_sig: PathBuf = managed_dir.join("DH_TotemSpells_Client_p.sig");
    assert!(installed_pak.is_file());
    assert!(installed_sig.is_file());
    assert_eq!(
        sha512_file_hex(&installed_pak).expect("hash installed pak"),
        entry.sha512
    );
    assert_eq!(
        sha512_file_hex(&installed_sig).expect("hash installed sig"),
        OFFICIAL_BASE_SIG_SHA512
    );

    let overview: PakModsOverview = evaluate_pak_mods_overview(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
    );
    assert!(overview.game_root_valid);
    assert!(overview.base_sig_valid);
    assert_eq!(overview.attention_count, 0);
    assert_eq!(overview.mods[0].status, PakModStatusKind::Verified);
    assert_eq!(overview.mods[0].installed_bytes, Some(probe.bytes_written));
}
