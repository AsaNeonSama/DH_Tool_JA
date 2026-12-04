use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use dh_server_launcher::consts::server_dlls::{
    VOICE_SERVER_DLL_FILE_NAME, VOICE_SERVER_DLL_RAW_LEN, VOICE_SERVER_DLL_SHA256,
};
use dh_server_launcher::languages;
use dh_server_launcher::mods::{
    are_mod_options_conflicting, build_injection_plan, extract_server_dll,
    find_conflicting_selected_options, find_content_option_by_number, find_option_by_number,
    get_mod_conflict_pairs, prepare_injection_plan, prepare_server_dll_plan, ServerBuiltinDllId,
    CONSOLE_PATCH_ID, CONSOLE_PATCH_PORT_TOKEN, CONTENT_MOD_ASSET_ROOT_TOKEN,
    DEFAULT_PATCH_SCRIPTS, SELECTABLE_CONTENT_MOD_OPTIONS, SELECTABLE_MOD_OPTIONS,
};

#[test]
fn embeds_all_35_non_empty_unique_scripts_plus_voice_dll_and_22_menu_options() {
    assert_eq!(DEFAULT_PATCH_SCRIPTS.len(), 5);
    assert_eq!(SELECTABLE_MOD_OPTIONS.len(), 22);
    assert_eq!(SELECTABLE_CONTENT_MOD_OPTIONS.len(), 2);

    let mut ids = HashSet::new();
    let mut file_names = HashSet::new();
    let mut total_scripts = 0usize;
    let mut total_dlls = 0usize;

    for patch in DEFAULT_PATCH_SCRIPTS {
        assert!(
            !patch.source.trim().is_empty(),
            "empty default: {}",
            patch.file_name
        );
        assert!(ids.insert(patch.id), "duplicate id: {}", patch.id);
        assert!(
            file_names.insert(patch.file_name),
            "duplicate file_name: {}",
            patch.file_name
        );
        total_scripts += 1;
    }

    for opt in SELECTABLE_CONTENT_MOD_OPTIONS {
        assert!(
            !opt.scripts.is_empty() || !opt.dlls.is_empty(),
            "content mod {} must declare at least one script or OEP DLL",
            opt.id
        );
        for patch in opt.scripts {
            assert!(
                !patch.source.trim().is_empty(),
                "empty content mod: {}",
                patch.file_name
            );
            assert!(ids.insert(patch.id), "duplicate id: {}", patch.id);
            assert!(
                file_names.insert(patch.file_name),
                "duplicate file_name: {}",
                patch.file_name
            );
            total_scripts += 1;
        }
        total_dlls += opt.dlls.len();
    }

    for (idx, opt) in SELECTABLE_MOD_OPTIONS.iter().enumerate() {
        assert_eq!(opt.number, u32::try_from(idx + 1).unwrap());
        assert!(!opt.scripts.is_empty());
        for patch in opt.scripts {
            assert!(
                !patch.source.trim().is_empty(),
                "empty mod: {}",
                patch.file_name
            );
            assert!(ids.insert(patch.id), "duplicate id: {}", patch.id);
            assert!(
                file_names.insert(patch.file_name),
                "duplicate file_name: {}",
                patch.file_name
            );
            total_scripts += 1;
        }
    }

    assert_eq!(total_scripts, 35);
    assert_eq!(total_dlls, 1);

    let network_fix = &DEFAULT_PATCH_SCRIPTS[3];
    assert_eq!(network_fix.id, "default:network_fix_win64");
    assert_eq!(network_fix.file_name, "接続保護_乱入防止.js");
    assert!(
        network_fix.source.contains("isMatchPreStart")
            && network_fix.source.contains("0x46CD148")
            && network_fix.source.contains("preMatchSeenUids"),
        "default network fix script must include EnteringMap pre-start guard (0x46CD148 / isMatchPreStart) and additive pre-match roster tracking (preMatchSeenUids)"
    );

    let cannibal_climb = &DEFAULT_PATCH_SCRIPTS[4];
    assert_eq!(cannibal_climb.id, "default:cannibal_climb_win64");
    assert_eq!(cannibal_climb.file_name, "食人鬼登攀補強.js");
    assert_eq!(
        languages::mod_label(cannibal_climb.label_code),
        "食人鬼登攀補強"
    );
    assert!(
        cannibal_climb.source.contains("0xE9F130")
            && cannibal_climb.source.contains("0x242E4E0")
            && cannibal_climb.source.contains("0xD4CA50")
            && cannibal_climb.source.contains("0x22E1260")
            && cannibal_climb.source.contains("0x2D7A130")
            && cannibal_climb.source.contains("0x241D1E0")
            && cannibal_climb.source.contains("0x241D5A0")
            && cannibal_climb.source.contains("0x2400340"),
        "default cannibal climb script must reference ADH_CannibalCharacter (0xE9F130), SetWalkableFloorAngle (0x242E4E0), CharacterStuck (0xD4CA50), K2_SetActorRotation (0x22E1260), StopMovement (0x2D7A130), IsWalkable (0x241D1E0), K2_FindFloor (0x241D5A0), and LineTraceSingleByChannel (0x2400340)"
    );
    assert!(
        cannibal_climb
            .source
            .contains("navWalkablePriorityMaxDistUU: 2000.0")
            && cannibal_climb
                .source
                .contains("navWalkablePriorityReleaseDistUU: 2250.0")
            && cannibal_climb
                .source
                .contains("WIDE_DETOUR_RINGS_UU = [600.0, 1200.0, 2000.0];")
            && cannibal_climb.source.contains("detourMaxCalcDistUU: 2000.0")
            && cannibal_climb.source.contains("elevatedMaxXyUU: 2000.0")
            && cannibal_climb.source.contains("climbMaxZGainUU: 6500.0")
            && cannibal_climb
                .source
                .contains("shipBroadphaseRadiusUU: 3600.0")
            && cannibal_climb.source.contains("0x2C8E320")
            && cannibal_climb.source.contains("probeLateralDetour")
            && cannibal_climb
                .source
                .contains("summonedCannibalMaxLifetimeSec: 180.0")
            && cannibal_climb
                .source
                .contains("summonedCannibalLifetimeJitterMinSec: 3.0")
            && cannibal_climb
                .source
                .contains("summonedCannibalLifetimeJitterMaxSec: 15.0")
            && cannibal_climb.source.contains("0x2555870")
            && cannibal_climb.source.contains("expireSummonedCannibal"),
        "default cannibal climb script must prioritize <=20m walkable NavMesh with hysteresis (2000/2250 UU via 0x2C8E320), cap wide lateral detour & elevated trigger at 2000 UU, preserve Expanse climb height cap (6500 UU) and Warship broadphase (3600 UU), and enforce 180s (+3-15s jitter) summoned cannibal max lifetime (0x2555870)"
    );
    assert!(
        !cannibal_climb.source.contains("0x241FA20"),
        "PackNetworkMovementMode (0x241FA20) swim disguise must stay removed from 食人鬼登攀補強.js"
    );

    let all_sabotage = find_option_by_number(5).expect("mod #5 must exist");
    assert_eq!(all_sabotage.id, "spell_custom");
    assert_eq!(
        languages::mod_label(all_sabotage.label_code),
        "全サボタージュ"
    );
    assert_eq!(all_sabotage.scripts[0].file_name, "全サボタージュ.js");
}

#[test]
fn console_bridge_substitutes_port_placeholder_cleanly() {
    let console_raw = DEFAULT_PATCH_SCRIPTS
        .iter()
        .find(|p| p.id == CONSOLE_PATCH_ID)
        .expect("console default patch must exist");
    assert!(
        console_raw.source.contains(CONSOLE_PATCH_PORT_TOKEN),
        "raw console bridge script must retain __CONSOLE_PATCH_PORT__"
    );

    let plan = build_injection_plan(&[], 17893);
    assert_eq!(plan.len(), 5);
    assert_eq!(plan[0].id, CONSOLE_PATCH_ID);
    assert_eq!(plan[0].file_name, "コンソール連携.js");
    assert!(!plan[0].source.contains(CONSOLE_PATCH_PORT_TOKEN));
    assert!(plan[0].source.contains("17893"));
}

#[test]
fn expands_bone_dagger_bundle_and_preserves_order() {
    let plan = build_injection_plan(&[1, 7, 13], 7893);
    assert_eq!(plan.len(), 5 + 1 + 3 + 1);
    let names: Vec<&str> = plan.iter().map(|p| p.file_name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "コンソール連携.js",
            "スペルチャージ修正.js",
            "死亡切断通知.js",
            "接続保護_乱入防止.js",
            "食人鬼登攀補強.js",
            "役職ランダム.js",
            "骨の短剣_本体.js",
            "骨の短剣_ドロップ.js",
            "骨の短剣_初期装備.js",
            "銃_弓同時所持.js",
        ]
    );
}

#[test]
fn enforces_all_five_bidirectional_conflict_rules() {
    let pairs: Vec<(u32, u32)> = get_mod_conflict_pairs()
        .into_iter()
        .map(|(a, b)| (a.number, b.number))
        .collect();
    assert_eq!(pairs, vec![(3, 4), (3, 21), (4, 22), (12, 14), (21, 22)]);

    for &(a_num, b_num) in &[(3, 4), (3, 21), (4, 22), (12, 14), (21, 22)] {
        let a = find_option_by_number(a_num).unwrap();
        let b = find_option_by_number(b_num).unwrap();
        assert!(are_mod_options_conflicting(a, b));
        assert!(are_mod_options_conflicting(b, a));
        assert_eq!(find_conflicting_selected_options(a, &[b_num]).len(), 1);
        assert_eq!(find_conflicting_selected_options(b, &[a_num]).len(), 1);
    }

    let map_plan = build_injection_plan(&[3, 4], 7893);
    let map_ids: Vec<&str> = map_plan.iter().skip(5).map(|p| p.id.as_str()).collect();
    assert_eq!(map_ids, vec!["single:resources_spawner_Departure_win64"]);

    let plan = build_injection_plan(&[3, 21, 12, 14, 22, 4], 7893);
    let ids: Vec<&str> = plan.iter().skip(5).map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "single:resources_spawner_Departure_win64",
            "single:blizzard_armory_open_win64",
            "single:sightseeing_expanse_win64",
        ]
    );
}

#[test]
fn embeds_totem_spells_js_and_rust_voice_server_dll_and_orders_before_server_only_mods() {
    assert_eq!(SELECTABLE_CONTENT_MOD_OPTIONS.len(), 2);
    let opt = find_content_option_by_number(1).expect("content mod #1 must exist");
    assert_eq!(opt.id, "content_totem_spells");
    assert_eq!(opt.scripts.len(), 6);
    assert_eq!(opt.dlls, []);

    let voice_opt =
        find_content_option_by_number(2).expect("content mod #2 (voice server) must exist");
    assert_eq!(voice_opt.id, "content_ue_voice");
    assert_eq!(
        languages::mod_label(voice_opt.label_code),
        "自有音声サーバー"
    );
    assert!(voice_opt.scripts.is_empty());
    assert_eq!(voice_opt.dlls, &[ServerBuiltinDllId::VoiceServer]);

    let expected_totem_files = [
        "カスタムスペル_基盤.js",
        "カスタムスペル_爆弾ネズミ.js",
        "カスタムスペル_船体爆破.js",
        "カスタムスペル_テレポート.js",
        "カスタムスペル_威嚇.js",
        "カスタムスペル_エネルギー譲渡.js",
    ];
    let actual_totem_files: Vec<&str> = opt.scripts.iter().map(|s| s.file_name).collect();
    assert_eq!(actual_totem_files, expected_totem_files);

    for script in opt.scripts {
        assert!(
            script.asset_bundle.is_none(),
            "Option C pure-JS totem spells server script {} must not embed server-side .uasset bundles",
            script.file_name
        );
        assert!(
            !script.source.contains(CONTENT_MOD_ASSET_ROOT_TOKEN),
            "Option C pure-JS totem spells script {} must not reference __CONTENT_MOD_ASSET_ROOT__",
            script.file_name
        );
        assert!(
            !script.source.contains("0x241FA20"),
            "PackNetworkMovementMode (0x241FA20) swim disguise must stay absent from {}",
            script.file_name
        );
    }

    let base_script = &opt.scripts[0];
    let bomb_mice_script = &opt.scripts[1];
    let boom_ship_script = &opt.scripts[2];
    let teleport_script = &opt.scripts[3];
    let intimidate_script = &opt.scripts[4];
    let transfer_script = &opt.scripts[5];

    assert!(
        base_script.source.contains("globalThis.__dhTotemSpells")
            && base_script.source.contains("synthesizeOrGetSpellClass"),
        "base script must expose globalThis.__dhTotemSpells and UClass synthesizer"
    );
    assert!(bomb_mice_script.source.contains("TS_BombMice_C"));
    assert!(boom_ship_script.source.contains("TS_BoomShip_C"));
    assert!(teleport_script.source.contains("TS_Teleport_C"));
    assert!(intimidate_script.source.contains("TS_Intimidate_C"));
    assert!(transfer_script.source.contains("TS_Transfer_C"));

    assert!(
        intimidate_script
            .source
            .contains("intimidateRadiusUU: 3000.0"),
        "TS_Intimidate radius must be 30m (3000.0 UU)"
    );
    assert!(
        intimidate_script.source.contains("0x2AA7C70")
            && intimidate_script.source.contains("0xD5E0D0")
            && intimidate_script
                .source
                .contains("intimidateCameraFadeAlpha: 0.74")
            && intimidate_script
                .source
                .contains("intimidateStaminaRegenDelayByTier")
            && intimidate_script
                .source
                .contains("intimidateCleanupRetryDelaysSec"),
        "TS_Intimidate must bind ClientSetCameraFade (0x2AA7C70, alpha 0.74), ModifyStamina (0xD5E0D0) with tiered regen delay, and bounded cleanup retries"
    );
    assert!(
        !intimidate_script.source.contains("!isFistsInventory("),
        "TS_Intimidate must block fist use and fist melee damage (no !isFistsInventory exemption)"
    );
    assert!(
        bomb_mice_script
            .source
            .contains("bombMiceExplosionDamage: 7.5")
            && bomb_mice_script.source.contains("0x25570C0")
            && bomb_mice_script.source.contains("0x255FCF0"),
        "TS_BombMice must use damage 7.5 with zero-CDO-mutation deferred explosion spawn (0x25570C0 / 0x255FCF0)"
    );
    assert!(
        bomb_mice_script
            .source
            .contains("bombMiceWalkableNavMaxDistUU: 2000.0")
            && bomb_mice_script
                .source
                .contains("bombMiceWalkableNavHysteresisUU: 250.0")
            && bomb_mice_script
                .source
                .contains("bombMiceLateralMaxRangeUU: 2000.0")
            && bomb_mice_script
                .source
                .contains("bombMiceElevatedMaxXyUU: 2000.0")
            && bomb_mice_script.source.contains("0x2C8E320")
            && bomb_mice_script
                .source
                .contains("probeBombMouseLateralBypass")
            && bomb_mice_script
                .source
                .contains("bombMiceClimbMaxZGainUU: 6500.0")
            && bomb_mice_script
                .source
                .contains("shipBroadphaseRadiusUU: 3600.0"),
        "TS_BombMice must prioritize <=20m walkable NavMesh with hysteresis (2000/2250 UU via GetPathLength 0x2C8E320), cap lateral detour & elevated trigger at 2000 UU, preserve tall Expanse climb height cap (6500 UU) and Warship broadphase (3600 UU)"
    );
    assert!(
        teleport_script.source.contains("0xE3A3A0")
            && teleport_script.source.contains("0x22EB150")
            && teleport_script.source.contains("0xE69380")
            && teleport_script.source.contains("0xDD3E40")
            && teleport_script.source.contains("0xDE3A30")
            && teleport_script.source.contains("0xDE36B0")
            && teleport_script.source.contains("0x2406C90")
            && teleport_script.source.contains("0xD6BBF0")
            && teleport_script.source.contains("getLivingBrigPrisonerAndCell")
            && teleport_script.source.contains("freePrisonerKeepingDoorClosed")
            && teleport_script
                .source
                .contains("deactivateBrigDoorUnlockComponents")
            && teleport_script.source.contains("openBrigDoorNow")
            && teleport_script.source.contains("pendingBrigDoorOpens")
            && teleport_script.source.contains("brigDoorOpenDelaySec: 0.30")
            && teleport_script.source.contains("handleTeleportOnDied"),
        "TS_Teleport must resolve living Brig prisoners via GetRealPrisonerPawn (0xE3A3A0), keep Brig door closed during FreePrisoner (0xE69380 / 0x2406C90 / 0xD6BBF0), enter Spirit Walk immediately on T=0.00s, open Brig door after 0.30s delay (0xDD3E40 / 0xDE3A30 / 0xDE36B0), teleport with AActor::TeleportTo (0x22EB150) fallback, and fail-safe open door on death"
    );
    assert!(
        bomb_mice_script.source.contains("0xE84190")
            && bomb_mice_script.source.contains("0x2DE69C0")
            && bomb_mice_script.source.contains("0x2D70720")
            && bomb_mice_script.source.contains("0x2C91A40")
            && bomb_mice_script.source.contains("0x242E4E0")
            && bomb_mice_script.source.contains("0x22E1260")
            && bomb_mice_script.source.contains("0x241D1E0")
            && bomb_mice_script.source.contains("0x241D5A0")
            && bomb_mice_script.source.contains("0x2400340"),
        "TS_BombMice must hook SpawnAI (0xE84190) and use pure-JS AAIController NavMesh pathfinding + vertical wall climbing + 3-layer ship/gangway guard (0x2DE69C0 / 0x2D70720 / 0x2C91A40 / 0x242E4E0 / 0x22E1260 / 0x241D1E0 / 0x241D5A0 / 0x2400340)"
    );

    assert!(
        bomb_mice_script
            .source
            .contains("defuseBombMouse(entry, 'died')")
            && bomb_mice_script
                .source
                .contains("defuseBombMouse(mEntry, 'not_alive')")
            && bomb_mice_script
                .source
                .contains("bombMiceMaxLifetimeSec: 90.0")
            && bomb_mice_script
                .source
                .contains("bombMiceLifetimeJitterMinSec: 3.0")
            && bomb_mice_script
                .source
                .contains("bombMiceLifetimeJitterMaxSec: 15.0")
            && bomb_mice_script.source.contains("0x2555870")
            && bomb_mice_script
                .source
                .contains("expireBombMouse(mEntry, wt.world, 'lifetime_expired')"),
        "TS_BombMice must defuse without exploding when killed/dead and auto-kill without exploding at 90s (+3-15s jitter) max lifetime (0x2555870)"
    );

    let temp_cache: PathBuf =
        std::env::temp_dir().join(format!("dh_content_mod_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_cache);

    // Injection order: 5 default -> Client-required JS MODs (base first, then 5 spells) -> Server-only JS MODs
    // (C2 injects dh_voice_server.dll via OEP rather than a JS script)
    let plan = prepare_injection_plan(&[1, 2], &[1, 13], 7893, Some(&temp_cache))
        .expect("prepare_injection_plan must succeed");
    let names: Vec<&str> = plan.iter().map(|p| p.file_name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "コンソール連携.js",
            "スペルチャージ修正.js",
            "死亡切断通知.js",
            "接続保護_乱入防止.js",
            "食人鬼登攀補強.js",
            "カスタムスペル_基盤.js",
            "カスタムスペル_爆弾ネズミ.js",
            "カスタムスペル_船体爆破.js",
            "カスタムスペル_テレポート.js",
            "カスタムスペル_威嚇.js",
            "カスタムスペル_エネルギー譲渡.js",
            "役職ランダム.js",
            "銃_弓同時所持.js",
        ]
    );
    assert!(
        !temp_cache.exists(),
        "zero-asset Option C Content MOD should not create any server asset cache directory"
    );

    // Server DLL extraction + SHA-256 verification + cache reuse + tamper self-healing
    assert_eq!(
        prepare_server_dll_plan(&[1], Some(&temp_cache)).expect("no server dlls for C1"),
        Vec::new()
    );

    let dlls_first =
        prepare_server_dll_plan(&[1, 2], Some(&temp_cache)).expect("extract dh_voice_server.dll");
    assert_eq!(dlls_first.len(), 1);
    let voice_dll = &dlls_first[0];
    assert_eq!(voice_dll.id, ServerBuiltinDllId::VoiceServer);
    assert_eq!(voice_dll.file_name, VOICE_SERVER_DLL_FILE_NAME);
    assert_eq!(voice_dll.sha256, VOICE_SERVER_DLL_SHA256);
    assert_eq!(voice_dll.raw_bytes, VOICE_SERVER_DLL_RAW_LEN);
    assert!(!voice_dll.reused_cache);
    let raw_bytes = fs::read(&voice_dll.path).expect("read extracted voice server dll");
    assert_eq!(raw_bytes.len(), VOICE_SERVER_DLL_RAW_LEN);
    assert_eq!(&raw_bytes[..2], b"MZ");

    let voice_cached = extract_server_dll(ServerBuiltinDllId::VoiceServer, Some(&temp_cache))
        .expect("reuse cached dh_voice_server.dll");
    assert!(voice_cached.reused_cache);
    assert_eq!(voice_cached.path, voice_dll.path);

    // Tamper cached DLL and confirm automatic SHA-256 re-extraction
    fs::write(&voice_dll.path, b"corrupted").expect("corrupt cached dll");
    let voice_healed = extract_server_dll(ServerBuiltinDllId::VoiceServer, Some(&temp_cache))
        .expect("self-heal tampered dh_voice_server.dll");
    assert!(!voice_healed.reused_cache);
    assert_eq!(
        fs::read(&voice_healed.path).expect("read healed dll").len(),
        VOICE_SERVER_DLL_RAW_LEN
    );

    let _ = fs::remove_dir_all(&temp_cache);
}

#[test]
fn console_bridge_handles_per_player_setspellcharge_directly() {
    let console_raw = DEFAULT_PATCH_SCRIPTS
        .iter()
        .find(|p| p.id == CONSOLE_PATCH_ID)
        .expect("console default patch must exist");
    assert!(
        console_raw.source.contains("cmdName === 'setspellcharge'"),
        "console bridge must intercept setspellcharge per player"
    );
    assert!(
        console_raw.source.contains("0xE82CC0"),
        "console bridge must bind ADH_SpellManager::SetSpellChargeLevel (0xE82CC0)"
    );
    assert!(
        console_raw.source.contains("cmdName === 'endmatch'"),
        "console bridge must intercept endmatch with victory side selection"
    );
    assert!(
        console_raw.source.contains("0xDA9C30"),
        "console bridge must bind ADH_GameState::SetMatchResult (0xDA9C30)"
    );
    assert!(
        console_raw.source.contains("BP_HumanCharacter_Thrall_C"),
        "console bridge must support summoning Thrall Marine (BP_HumanCharacter_Thrall_C)"
    );
    assert!(
        console_raw.source.contains("0x25570C0") && console_raw.source.contains("0x255FCF0"),
        "console bridge must use deferred PlayerState spawn so summoned Marines stay out of PlayerArray"
    );
    assert!(
        console_raw.source.contains("0xE81F00")
            && console_raw.source.contains("snapshotSpellManagerEquippedSpells")
            && console_raw.source.contains("restoreSpellManagerEquippedSpells"),
        "console bridge must snapshot and restore EquippedSpells via SetEquippedSpells (0xE81F00) across Thrall toggles"
    );
}
