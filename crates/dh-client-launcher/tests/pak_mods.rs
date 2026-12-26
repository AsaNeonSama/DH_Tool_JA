use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dh_client_launcher::consts::pak_mods::{
    MANAGED_PAK_MODS_DIR_NAME, OFFICIAL_BASE_SIG_SHA512, OFFICIAL_SIG_EMBEDDED_LEN,
    OFFICIAL_SIG_IS_COMPRESSED, OFFICIAL_SIG_RAW_LEN, R2_DEFAULT_BASE_URL,
};
use dh_client_launcher::pak_mods::paths::{
    managed_file_path, resolve_pak_paths, sig_filename_for_pak, validate_safe_pak_filename,
};
use dh_client_launcher::pak_mods::r2::{
    build_r2_mod_image_url, build_r2_pak_download_url, is_html_content_type, normalize_r2_base_url,
    parse_https_url, resolve_mod_image_filename, resolve_redirect_url,
};
use dh_client_launcher::pak_mods::verify::{
    install_verified_sig_for_pak, is_valid_sha512_hex, load_embedded_official_sig_bytes,
    pre_launch_verify_entries, sha512_bytes_hex, sha512_file_hex, verify_embedded_official_sig,
    verify_manifest_entries,
};
use dh_client_launcher::pak_mods::{
    delete_managed_pak_mod, download_and_install_pak_mod, evaluate_single_pak_mod_status,
    load_embedded_manifest_file,
};
use dh_client_launcher::structs::pak_mods::{
    PakDownloadProgressEvent, PakManifestFile, PakModManifestEntry, PakModStatusItem,
    PakModStatusKind, PakModsOverview, PakProgressCallback, ParsedHttpsUrl, ResolvedPakPaths,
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
    let manifest: PakManifestFile =
        load_embedded_manifest_file().expect("embedded manifest must parse");
    assert_eq!(manifest.r2_base_url, R2_DEFAULT_BASE_URL);
    assert_ne!(manifest.mods.len(), 0);

    let totem: &PakModManifestEntry = manifest
        .mods
        .iter()
        .find(|e| e.id == "totem_spells")
        .expect("totem_spells entry must exist");
    assert_eq!(totem.name, "カスタムスペル (新呪文6種)");
    assert_eq!(totem.pak_filename, "DH_TotemSpells_Client_p.pak");
    assert_eq!(
        totem.image_filename.as_deref(),
        Some("DH_TotemSpells_Client_p.jpg")
    );
    assert!(
        totem.description.contains("新呪文6種"),
        "totem_spells description must reference 新呪文6種"
    );
    assert!(
        !totem.description.contains("骨刀の雨")
            && !totem.description.contains("短剣の雨")
            && !totem.description.contains("地獄顕現")
            && !totem.description.contains("降誕")
            && !totem.description.contains("Rush")
            && !totem.description.contains("代償"),
        "totem_spells description must not contain retired or excluded spell names"
    );
    for spell_name in [
        "爆弾ネズミ",
        "船体爆破",
        "テレポート",
        "威嚇",
        "エネルギー譲渡",
        "錯乱",
    ] {
        assert!(
            totem.description.contains(spell_name),
            "totem_spells description must include {spell_name}"
        );
    }
    assert_eq!(
        build_r2_pak_download_url(&manifest.r2_base_url, &totem.pak_filename)
            .expect("totem_spells r2 pak url valid"),
        "https://dh.asashishi.jp/DH_TotemSpells_Client_p.pak"
    );
    assert_eq!(
        build_r2_mod_image_url(
            &manifest.r2_base_url,
            &totem.pak_filename,
            totem.image_filename.as_deref()
        )
        .expect("totem_spells r2 image url valid"),
        (
            "DH_TotemSpells_Client_p.jpg".to_string(),
            "https://dh.asashishi.jp/DH_TotemSpells_Client_p.jpg".to_string()
        )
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

    let old_expanse: &PakModManifestEntry = manifest
        .mods
        .iter()
        .find(|e| e.id == "old_expanse")
        .expect("old_expanse entry must exist");
    assert_eq!(old_expanse.pak_filename, "Old_Expanse_p.pak");
    assert_eq!(
        old_expanse.image_filename.as_deref(),
        Some("Old_Expanse_p.jpg")
    );
    for expected_phrase in ["公式オリジナル版", "透かしなし", "牢屋の表示不具合なし"]
    {
        assert!(
            old_expanse.description.contains(expected_phrase),
            "old_expanse description must include {expected_phrase}"
        );
    }
    assert!(
        !old_expanse.description.contains("空気壁"),
        "old_expanse description must not mention air wall"
    );
    assert_eq!(
        build_r2_pak_download_url(&manifest.r2_base_url, &old_expanse.pak_filename)
            .expect("old_expanse r2 pak url valid"),
        "https://dh.asashishi.jp/Old_Expanse_p.pak"
    );
    assert_eq!(
        build_r2_mod_image_url(
            &manifest.r2_base_url,
            &old_expanse.pak_filename,
            old_expanse.image_filename.as_deref()
        )
        .expect("old_expanse r2 image url valid"),
        (
            "Old_Expanse_p.jpg".to_string(),
            "https://dh.asashishi.jp/Old_Expanse_p.jpg".to_string()
        )
    );
    assert!(is_valid_sha512_hex(&old_expanse.sha512));
    assert!(validate_safe_pak_filename(&old_expanse.pak_filename).is_ok());

    let quest_ja: &PakModManifestEntry = manifest
        .mods
        .iter()
        .find(|e| e.id == "quest_ja")
        .expect("quest_ja entry must exist");
    assert_eq!(quest_ja.pak_filename, "DH_QuestJa_Client_p.pak");
    assert_eq!(
        quest_ja.image_filename.as_deref(),
        Some("DH_QuestJa_Client_p.jpg")
    );
    assert_eq!(
        build_r2_pak_download_url(&manifest.r2_base_url, &quest_ja.pak_filename)
            .expect("quest_ja r2 pak url valid"),
        "https://dh.asashishi.jp/DH_QuestJa_Client_p.pak"
    );
    assert_eq!(
        build_r2_mod_image_url(
            &manifest.r2_base_url,
            &quest_ja.pak_filename,
            quest_ja.image_filename.as_deref()
        )
        .expect("quest_ja r2 image url valid"),
        (
            "DH_QuestJa_Client_p.jpg".to_string(),
            "https://dh.asashishi.jp/DH_QuestJa_Client_p.jpg".to_string()
        )
    );
    assert!(is_valid_sha512_hex(&quest_ja.sha512));
    assert!(validate_safe_pak_filename(&quest_ja.pak_filename).is_ok());

    let staged_quest_pak: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("advanced_content")
        .join("client")
        .join("paked")
        .join("quest_ja")
        .join("DH_QuestJa_Client_p.pak");
    let actual_quest_sha: String =
        sha512_file_hex(&staged_quest_pak).expect("hash staged quest pak");
    assert_eq!(quest_ja.sha512, actual_quest_sha);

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
fn r2_url_builder_validates_endpoints_pak_and_paired_image_filenames() {
    assert_eq!(
        normalize_r2_base_url("https://dh.asashishi.jp/").expect("normalize trailing slash"),
        "https://dh.asashishi.jp"
    );
    assert_eq!(
        normalize_r2_base_url("https://dh.asashishi.jp/paks/").expect("normalize subpath"),
        "https://dh.asashishi.jp/paks"
    );
    assert!(normalize_r2_base_url("").is_err());
    assert!(normalize_r2_base_url("http://dh.asashishi.jp").is_err());
    assert!(normalize_r2_base_url("https://dh.asashishi.jp/?foo=1").is_err());
    assert!(normalize_r2_base_url("https://user@dh.asashishi.jp").is_err());

    assert_eq!(
        build_r2_pak_download_url("https://dh.asashishi.jp/", "DH_TotemSpells_Client_p.pak")
            .expect("build pak url"),
        "https://dh.asashishi.jp/DH_TotemSpells_Client_p.pak"
    );
    assert!(build_r2_pak_download_url("https://dh.asashishi.jp/", "../escape.pak").is_err());
    assert!(build_r2_pak_download_url("https://dh.asashishi.jp/", "bad name.pak").is_err());

    // Omitting `image_filename` automatically derives `<pak_stem>.png`.
    assert_eq!(
        resolve_mod_image_filename("DH_TotemSpells_Client_p.pak", None).expect("default png"),
        "DH_TotemSpells_Client_p.png"
    );
    assert_eq!(
        build_r2_mod_image_url(
            "https://dh.asashishi.jp/",
            "DH_TotemSpells_Client_p.pak",
            Some("DH_TotemSpells_Client_p.webp")
        )
        .expect("configured webp"),
        (
            "DH_TotemSpells_Client_p.webp".to_string(),
            "https://dh.asashishi.jp/DH_TotemSpells_Client_p.webp".to_string()
        )
    );
    assert!(resolve_mod_image_filename("DH_TotemSpells_Client_p.pak", Some("bad.svg")).is_err());
    assert!(resolve_mod_image_filename("DH_TotemSpells_Client_p.pak", Some("../x.png")).is_err());
}

#[test]
fn https_url_parser_and_redirect_resolver_enforce_https_only() {
    assert!(is_html_content_type("text/html; charset=utf-8"));
    assert!(!is_html_content_type("application/octet-stream"));

    let base: ParsedHttpsUrl =
        parse_https_url("https://dh.asashishi.jp/DH_TotemSpells_Client_p.pak")
            .expect("parse https");
    assert_eq!(base.host, "dh.asashishi.jp");
    assert_eq!(base.port, 443);
    assert_eq!(base.path_and_query, "/DH_TotemSpells_Client_p.pak");

    assert_eq!(
        resolve_redirect_url(&base, "/mirror/DH_TotemSpells_Client_p.pak")
            .expect("relative redirect"),
        "https://dh.asashishi.jp/mirror/DH_TotemSpells_Client_p.pak"
    );
    assert_eq!(
        resolve_redirect_url(&base, "https://cdn.asashishi.jp/file.pak")
            .expect("absolute https redirect"),
        "https://cdn.asashishi.jp/file.pak"
    );
    assert!(resolve_redirect_url(&base, "http://dh.asashishi.jp/insecure.pak").is_err());
    assert!(parse_https_url("http://dh.asashishi.jp/DH_TotemSpells_Client_p.pak").is_err());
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
        image_filename: None,
        sha512: expected_sha512,
    };

    // 1. Not installed -> vanilla launch allowed, status is NotInstalled, embedded sig valid,
    //    and R2 paired image & download URLs are derived cleanly.
    let overview_empty: PakModsOverview = verify_manifest_entries(
        R2_DEFAULT_BASE_URL,
        std::slice::from_ref(&entry),
        Some(&paths),
    );
    assert!(overview_empty.game_root_valid);
    assert!(overview_empty.base_sig_valid);
    assert_eq!(overview_empty.attention_count, 0);
    assert_eq!(
        overview_empty.mods[0].status,
        PakModStatusKind::NotInstalled
    );
    assert_eq!(overview_empty.mods[0].image_filename, "DH_TestMod_p.png");
    assert_eq!(
        overview_empty.mods[0].image_url.as_deref(),
        Some("https://dh.asashishi.jp/DH_TestMod_p.png")
    );
    assert_eq!(
        overview_empty.mods[0].download_url.as_deref(),
        Some("https://dh.asashishi.jp/DH_TestMod_p.pak")
    );
    let vanilla_notices: Vec<String> =
        pre_launch_verify_entries(std::slice::from_ref(&entry), Some(&paths))
            .expect("vanilla play must not be blocked");
    assert_eq!(vanilla_notices, Vec::<String>::new());

    // 2. Installed PAK with missing .sig -> status SigMismatch, pre-launch auto-repairs from embedded sig!
    let managed_pak: PathBuf = paths.managed_dir.join("DH_TestMod_p.pak");
    let managed_sig: PathBuf = paths.managed_dir.join("DH_TestMod_p.sig");
    write_bytes(&managed_pak, pak_payload);

    let overview_sig_missing: PakModsOverview = verify_manifest_entries(
        R2_DEFAULT_BASE_URL,
        std::slice::from_ref(&entry),
        Some(&paths),
    );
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

    let overview_ok: PakModsOverview = verify_manifest_entries(
        R2_DEFAULT_BASE_URL,
        std::slice::from_ref(&entry),
        Some(&paths),
    );
    assert_eq!(overview_ok.attention_count, 0);
    assert_eq!(overview_ok.mods[0].status, PakModStatusKind::Verified);
    assert_eq!(overview_ok.mods[0].status_detail, "");

    // 3. Mismatched/custom PAK -> MOD tab surfaces HashMismatch, but pre-launch NEVER blocks startup
    //    (and skips adding the unverified mod ID to verified_mod_ids for companion DLLs).
    write_bytes(&managed_pak, b"CORRUPTED_OR_OUTDATED_PAK");
    let overview_bad: PakModsOverview = verify_manifest_entries(
        R2_DEFAULT_BASE_URL,
        std::slice::from_ref(&entry),
        Some(&paths),
    );
    assert_eq!(overview_bad.attention_count, 1);
    assert_eq!(overview_bad.mods[0].status, PakModStatusKind::HashMismatch);

    let mismatch_outcome =
        dh_client_launcher::pak_mods::verify::pre_launch_verify_entries_detailed(
            std::slice::from_ref(&entry),
            Some(&paths),
        )
        .expect("mismatched managed pak must not block launch");
    assert_eq!(mismatch_outcome.verified_mod_ids, Vec::<String>::new());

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
        image_filename: Some("DH_TotemSpells_Client_p.png".to_string()),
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
    assert_eq!(
        present.matched_pak_paths.get("totem_spells"),
        Some(&PathBuf::from(MANAGED_PAK_MODS_DIR_NAME).join(&entry.pak_filename))
    );
    assert_eq!(present.repair_notices.len(), 1);

    // Single-MOD evaluation verifies only the requested entry and rejects unknown IDs cleanly.
    let single_totem: PakModStatusItem = evaluate_single_pak_mod_status(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
        "totem_spells",
    )
    .expect("single totem_spells evaluation must succeed");
    assert_eq!(single_totem.id, "totem_spells");
    assert_eq!(single_totem.status, PakModStatusKind::HashMismatch);
    assert!(evaluate_single_pak_mod_status(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
        "nonexistent_mod",
    )
    .is_err());
}

fn setup_fake_game_paks(prefix: &str) -> (TempDirGuard, ResolvedPakPaths) {
    let tmp: TempDirGuard = TempDirGuard::new(prefix);
    let game_root: PathBuf = tmp.path().join("Game");
    let shipping_exe: PathBuf = game_root
        .join("DreadHunger")
        .join("Binaries")
        .join("Win64")
        .join("DreadHunger-Win64-Shipping.exe");
    let paks_dir: PathBuf = game_root.join("DreadHunger").join("Content").join("Paks");
    write_bytes(&shipping_exe, b"MZ");
    assert!(
        fs::create_dir_all(&paks_dir).is_ok(),
        "create paks dir: {}",
        paks_dir.display()
    );
    let paths: ResolvedPakPaths = match resolve_pak_paths(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
    ) {
        Ok(resolved) => resolved,
        Err(err) => panic!("resolve paths: {err}"),
    };
    (tmp, paths)
}

fn collect_dir_entry_names(dir: &Path) -> Vec<String> {
    let entries = match fs::read_dir(dir) {
        Ok(iter) => iter,
        Err(err) => panic!("read dir {}: {err}", dir.display()),
    };
    let mut names: Vec<String> = Vec::new();
    for res in entries {
        match res {
            Ok(entry) => names.push(entry.file_name().to_string_lossy().to_string()),
            Err(err) => panic!("read dir entry in {}: {err}", dir.display()),
        }
    }
    names.sort();
    names
}

#[test]
fn recursive_paks_scan_detects_pak_in_paks_root_without_managed_dir() {
    use dh_client_launcher::pak_mods::companions::resolve_active_pak_companions;
    use dh_client_launcher::pak_mods::verify::pre_launch_verify_entries_detailed;
    use dh_client_launcher::structs::pak_companions::{
        PakCompanionDllSpec, PreLaunchPakVerifyOutcome,
    };

    let (_tmp, paths): (TempDirGuard, ResolvedPakPaths) = setup_fake_game_paks("root_paks");
    assert!(!paths.managed_dir.exists());

    let pak_bytes: &[u8] = b"SYNTHETIC_TOTEM_SPELLS_IN_PAKS_ROOT";
    let entry: PakModManifestEntry = PakModManifestEntry {
        id: "totem_spells".to_string(),
        name: "カスタムスペル".to_string(),
        description: "テスト".to_string(),
        pak_filename: "DH_TotemSpells_Client_p.pak".to_string(),
        image_filename: None,
        sha512: sha512_bytes_hex(pak_bytes),
    };

    write_bytes(&paths.paks_dir.join(&entry.pak_filename), pak_bytes);

    let outcome: PreLaunchPakVerifyOutcome =
        pre_launch_verify_entries_detailed(std::slice::from_ref(&entry), Some(&paths))
            .expect("scan in Paks root must succeed without ~dh_tool_mods");
    assert_eq!(outcome.verified_mod_ids, vec!["totem_spells".to_string()]);
    assert_eq!(
        outcome.matched_pak_paths.get("totem_spells"),
        Some(&PathBuf::from("DH_TotemSpells_Client_p.pak"))
    );
    assert_eq!(outcome.repair_notices, Vec::<String>::new());

    let active_companions: Vec<&PakCompanionDllSpec> =
        resolve_active_pak_companions(&outcome.verified_mod_ids);
    assert_eq!(active_companions.len(), 1);
    assert_eq!(active_companions[0].file_name, "dh_client_totem_spells.dll");

    // External Content\Paks\ root must remain completely unmodified (no ~dh_tool_mods or .sig created).
    assert!(!paths.managed_dir.exists());
    assert_eq!(
        collect_dir_entry_names(&paths.paks_dir),
        vec!["DH_TotemSpells_Client_p.pak".to_string()]
    );
}

#[test]
fn recursive_paks_scan_detects_tilde_mods_and_nested_renamed_paks_read_only() {
    use dh_client_launcher::pak_mods::companions::resolve_active_pak_companions;
    use dh_client_launcher::pak_mods::verify::pre_launch_verify_entries_detailed;
    use dh_client_launcher::structs::pak_companions::PreLaunchPakVerifyOutcome;

    let totem_bytes: &[u8] = b"SYNTHETIC_TOTEM_SPELLS_PAYLOAD_V2";
    let second_bytes: &[u8] = b"SYNTHETIC_SECOND_MOD_PAYLOAD_V2";
    let entries: Vec<PakModManifestEntry> = vec![
        PakModManifestEntry {
            id: "totem_spells".to_string(),
            name: "カスタムスペル".to_string(),
            description: "テスト".to_string(),
            pak_filename: "DH_TotemSpells_Client_p.pak".to_string(),
            image_filename: None,
            sha512: sha512_bytes_hex(totem_bytes),
        },
        PakModManifestEntry {
            id: "quest_ja".to_string(),
            name: "クエスト日本語化".to_string(),
            description: "テスト".to_string(),
            pak_filename: "DH_QuestJa_Client_p.pak".to_string(),
            image_filename: None,
            sha512: sha512_bytes_hex(second_bytes),
        },
    ];

    // Case 1: Placed inside Content\Paks\~mods\ -> detected & ~mods\ stays untouched (no .sig written).
    let (_tmp_tilde, paths_tilde): (TempDirGuard, ResolvedPakPaths) =
        setup_fake_game_paks("tilde_mods");
    let tilde_dir: PathBuf = paths_tilde.paks_dir.join("~mods");
    write_bytes(&tilde_dir.join("DH_TotemSpells_Client_p.pak"), totem_bytes);

    let tilde_outcome: PreLaunchPakVerifyOutcome =
        pre_launch_verify_entries_detailed(&entries, Some(&paths_tilde))
            .expect("scan in ~mods must succeed");
    assert_eq!(
        tilde_outcome.verified_mod_ids,
        vec!["totem_spells".to_string()]
    );
    assert_eq!(
        tilde_outcome.matched_pak_paths.get("totem_spells"),
        Some(&PathBuf::from("~mods").join("DH_TotemSpells_Client_p.pak"))
    );
    assert_eq!(tilde_outcome.repair_notices, Vec::<String>::new());
    assert!(!paths_tilde.managed_dir.exists());
    assert_eq!(
        collect_dir_entry_names(&tilde_dir),
        vec!["DH_TotemSpells_Client_p.pak".to_string()]
    );
    assert_eq!(
        resolve_active_pak_companions(&tilde_outcome.verified_mod_ids).len(),
        1
    );

    // Case 2: Deeply nested + renamed `.pak` and uppercase `.PAK` -> detected in canonical manifest order.
    let (_tmp_nested, paths_nested): (TempDirGuard, ResolvedPakPaths) =
        setup_fake_game_paks("nested_renamed");
    let nested_dir: PathBuf = paths_nested.paks_dir.join("custom").join("sub");
    write_bytes(&nested_dir.join("renamed_p.pak"), totem_bytes);
    write_bytes(&paths_nested.paks_dir.join("a_first.PAK"), second_bytes);

    let nested_outcome: PreLaunchPakVerifyOutcome =
        pre_launch_verify_entries_detailed(&entries, Some(&paths_nested))
            .expect("scan in nested dirs must succeed");
    // Even though `a_first.PAK` is discovered first at depth 0, manifest order (`totem_spells`, `quest_ja`) is preserved.
    assert_eq!(
        nested_outcome.verified_mod_ids,
        vec!["totem_spells".to_string(), "quest_ja".to_string()]
    );
    assert_eq!(
        nested_outcome.matched_pak_paths.get("totem_spells"),
        Some(&PathBuf::from("custom").join("sub").join("renamed_p.pak"))
    );
    assert_eq!(
        nested_outcome.matched_pak_paths.get("quest_ja"),
        Some(&PathBuf::from("a_first.PAK"))
    );
    assert_eq!(nested_outcome.repair_notices, Vec::<String>::new());
    assert_eq!(
        collect_dir_entry_names(&nested_dir),
        vec!["renamed_p.pak".to_string()]
    );
}

#[test]
fn recursive_paks_scan_skips_vanilla_base_pak_and_rejects_corrupted_archives() {
    use dh_client_launcher::consts::pak_mods::{
        MAX_COMPANION_SCAN_PAK_BYTES, MAX_PAK_SCAN_DEPTH, MAX_PAK_SCAN_FILES,
        VANILLA_BASE_PAK_FILENAME,
    };
    use dh_client_launcher::pak_mods::companions::resolve_active_pak_companions;
    use dh_client_launcher::pak_mods::verify::pre_launch_verify_entries_detailed;
    use dh_client_launcher::structs::pak_companions::PreLaunchPakVerifyOutcome;

    assert_eq!(VANILLA_BASE_PAK_FILENAME, "DreadHunger-WindowsNoEditor.pak");
    assert_eq!(MAX_PAK_SCAN_DEPTH, 16);
    assert_eq!(MAX_PAK_SCAN_FILES, 4096);
    assert_eq!(MAX_COMPANION_SCAN_PAK_BYTES, 512 * 1024 * 1024);

    let (_tmp, paths): (TempDirGuard, ResolvedPakPaths) = setup_fake_game_paks("skip_vanilla");
    let valid_bytes: &[u8] = b"SYNTHETIC_TOTEM_SPELLS_STRICT_HASH";
    let entry: PakModManifestEntry = PakModManifestEntry {
        id: "totem_spells".to_string(),
        name: "カスタムスペル".to_string(),
        description: "テスト".to_string(),
        pak_filename: "DH_TotemSpells_Client_p.pak".to_string(),
        image_filename: None,
        sha512: sha512_bytes_hex(valid_bytes),
    };

    // Even if `DreadHunger-WindowsNoEditor.pak` (exact or different ASCII case) somehow had matching
    // bytes, it MUST be skipped without hashing.
    write_bytes(&paths.paks_dir.join(VANILLA_BASE_PAK_FILENAME), valid_bytes);
    write_bytes(
        &paths
            .paks_dir
            .join("backup")
            .join("dreadhunger-windowsnoeditor.pak"),
        valid_bytes,
    );
    // Corrupted / mismatched PAKs in Paks root and ~mods must NEVER activate companion DLLs.
    write_bytes(
        &paths.paks_dir.join("DH_TotemSpells_Client_p.pak"),
        b"CORRUPTED_ROOT_PAK",
    );
    write_bytes(
        &paths
            .paks_dir
            .join("~mods")
            .join("DH_TotemSpells_Client_p.pak"),
        b"CORRUPTED_TILDE_MODS_PAK",
    );
    // Non-.pak file with matching bytes must also be ignored.
    write_bytes(
        &paths.paks_dir.join("DH_TotemSpells_Client_p.pak.part"),
        valid_bytes,
    );

    let outcome: PreLaunchPakVerifyOutcome =
        pre_launch_verify_entries_detailed(std::slice::from_ref(&entry), Some(&paths))
            .expect("scan with vanilla + corrupted paks must succeed cleanly");
    assert_eq!(outcome.verified_mod_ids, Vec::<String>::new());
    assert!(outcome.matched_pak_paths.is_empty());
    assert_eq!(outcome.repair_notices, Vec::<String>::new());
    assert_eq!(
        resolve_active_pak_companions(&outcome.verified_mod_ids),
        Vec::<&dh_client_launcher::structs::pak_companions::PakCompanionDllSpec>::new()
    );
}

#[test]
fn recursive_paks_scan_deduplicates_and_prefers_managed_path_when_duplicates_exist() {
    use dh_client_launcher::pak_mods::verify::pre_launch_verify_entries_detailed;
    use dh_client_launcher::structs::pak_companions::PreLaunchPakVerifyOutcome;

    let (_tmp, paths): (TempDirGuard, ResolvedPakPaths) = setup_fake_game_paks("dedup_managed");
    let totem_bytes: &[u8] = b"SYNTHETIC_TOTEM_SPELLS_DUPLICATED";
    let entries: Vec<PakModManifestEntry> = vec![
        PakModManifestEntry {
            id: "totem_spells".to_string(),
            name: "カスタムスペル".to_string(),
            description: "テスト".to_string(),
            pak_filename: "DH_TotemSpells_Client_p.pak".to_string(),
            image_filename: None,
            sha512: sha512_bytes_hex(totem_bytes),
        },
        // Include an uninstalled second entry so Step B still executes across all of Content\Paks\.
        PakModManifestEntry {
            id: "quest_ja".to_string(),
            name: "クエスト日本語化".to_string(),
            description: "テスト".to_string(),
            pak_filename: "DH_QuestJa_Client_p.pak".to_string(),
            image_filename: None,
            sha512: sha512_bytes_hex(b"UNINSTALLED_QUEST_PAK"),
        },
    ];

    let tilde_dir: PathBuf = paths.paks_dir.join("~mods");
    write_bytes(
        &paths.managed_dir.join("DH_TotemSpells_Client_p.pak"),
        totem_bytes,
    );
    write_bytes(&tilde_dir.join("DH_TotemSpells_Client_p.pak"), totem_bytes);
    write_bytes(&paths.paks_dir.join("extra_copy_p.pak"), totem_bytes);

    let outcome: PreLaunchPakVerifyOutcome =
        pre_launch_verify_entries_detailed(&entries, Some(&paths))
            .expect("duplicate valid paks must deduplicate cleanly");
    assert_eq!(outcome.verified_mod_ids, vec!["totem_spells".to_string()]);
    assert_eq!(
        outcome.matched_pak_paths.get("totem_spells"),
        Some(&PathBuf::from(MANAGED_PAK_MODS_DIR_NAME).join("DH_TotemSpells_Client_p.pak"))
    );
    // `.sig` auto-repair runs strictly inside `~dh_tool_mods`, never in `~mods` or `Paks` root.
    assert_eq!(outcome.repair_notices.len(), 1);
    assert!(paths
        .managed_dir
        .join("DH_TotemSpells_Client_p.sig")
        .is_file());
    assert_eq!(
        collect_dir_entry_names(&tilde_dir),
        vec!["DH_TotemSpells_Client_p.pak".to_string()]
    );
    assert!(!paths.paks_dir.join("extra_copy_p.sig").exists());
}

#[test]
#[ignore = "live network test against Cloudflare R2; run with --ignored --nocapture"]
fn live_r2_download_and_install_totem_spells_end_to_end() {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    use dh_client_launcher::pak_mods::winhttp::download_https_to_part;
    use dh_client_launcher::pak_mods::{evaluate_pak_mods_overview, find_manifest_entry_with_base};

    let tmp: TempDirGuard = TempDirGuard::new("live_r2");
    let game_root: PathBuf = tmp.path().join("Game");
    let shipping_exe: PathBuf = game_root
        .join("DreadHunger")
        .join("Binaries")
        .join("Win64")
        .join("DreadHunger-Win64-Shipping.exe");
    let paks_dir: PathBuf = game_root.join("DreadHunger").join("Content").join("Paks");
    write_bytes(&shipping_exe, b"MZ");
    fs::create_dir_all(&paks_dir).expect("create paks dir");

    let (r2_base_url, entry): (String, PakModManifestEntry) =
        find_manifest_entry_with_base("totem_spells").expect("totem_spells in embedded manifest");
    let direct_url: String =
        build_r2_pak_download_url(&r2_base_url, &entry.pak_filename).expect("build direct r2 url");
    let probe_part: PathBuf = tmp.path().join("probe.pak.part");
    let cancel: AtomicBool = AtomicBool::new(false);
    let events: Arc<Mutex<Vec<PakDownloadProgressEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let events_cb: Arc<Mutex<Vec<PakDownloadProgressEvent>>> = Arc::clone(&events);
    let on_progress: PakProgressCallback = Arc::new(move |ev: PakDownloadProgressEvent| {
        if let Ok(mut guard) = events_cb.lock() {
            guard.push(ev);
        }
    });

    let probe = download_https_to_part(&entry.id, &direct_url, &probe_part, &cancel, &on_progress)
        .expect("live WinHTTP Cloudflare R2 download must succeed");
    assert_eq!(probe.sha512_hex, entry.sha512);

    // Full end-to-end download -> SHA-512 verify -> embedded `.sig` write -> startup verify.
    let installed_bytes: u64 = download_and_install_pak_mod(
        &game_root,
        "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
        &r2_base_url,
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
