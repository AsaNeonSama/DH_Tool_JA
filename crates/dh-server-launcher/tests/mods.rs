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
fn embeds_all_38_non_empty_unique_scripts_plus_voice_dll_and_24_menu_options() {
    assert_eq!(DEFAULT_PATCH_SCRIPTS.len(), 5);
    assert_eq!(SELECTABLE_MOD_OPTIONS.len(), 24);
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

    assert_eq!(total_scripts, 38);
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
            .contains("navWalkablePriorityMaxDistUU: 3000.0")
            && cannibal_climb
                .source
                .contains("navWalkablePriorityReleaseDistUU: 3300.0")
            && cannibal_climb
                .source
                .contains("WIDE_DETOUR_RINGS_UU = [600.0, 1200.0, 2000.0, 3000.0];")
            && cannibal_climb.source.contains("detourMaxCalcDistUU: 3000.0")
            && cannibal_climb.source.contains("elevatedMaxXyUU: 3000.0")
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
        "default cannibal climb script must prioritize <=30m walkable NavMesh with hysteresis (3000/3300 UU via 0x2C8E320), cap wide lateral detour & elevated trigger at 3000 UU, preserve Expanse climb height cap (6500 UU) and Warship broadphase (3600 UU), and enforce 180s (+3-15s jitter) summoned cannibal max lifetime (0x2555870)"
    );
    assert!(
        !cannibal_climb.source.contains("0x241FA20"),
        "PackNetworkMovementMode (0x241FA20) swim disguise must stay removed from 食人鬼登攀補強.js"
    );

    let five_custom = find_option_by_number(5).expect("mod #5 must exist");
    assert_eq!(five_custom.id, "five_sabotage_three_custom");
    assert_eq!(
        languages::mod_label(five_custom.label_code),
        "五サボ三カスタム"
    );
    assert_eq!(five_custom.scripts[0].file_name, "五サボ三カスタム.js");
    assert!(
        five_custom.scripts[0]
            .source
            .contains("FIXED_SPIRIT_WALK_THRALL_INDEX = 3")
            && five_custom.scripts[0]
                .source
                .contains("FIXED_DOPPELGANGER_THRALL_INDEX = 2")
            && five_custom.scripts[0]
                .source
                .contains("FIXED_SPIRIT_WALK_SLOT = 2")
            && five_custom.scripts[0]
                .source
                .contains("FIXED_DOPPELGANGER_SLOT = 3")
            && five_custom.scripts[0]
                .source
                .contains("CUSTOM_EMPTY_SLOTS = [0, 1, 4]")
            && five_custom.scripts[0].source.contains("0xE81F00")
            && five_custom.scripts[0].source.contains("0xD99080")
            && !five_custom.scripts[0].source.contains("onLeave:"),
        "five_sabotage_three_custom must fix SpiritWalk (slot 2) & Doppelganger (slot 3), fill [0, 1, 4] from player selections in order, and use zero onLeave hooks"
    );

    let all_sabotage = find_option_by_number(24).expect("mod #24 must exist");
    assert_eq!(all_sabotage.id, "spell_custom");
    assert_eq!(
        languages::mod_label(all_sabotage.label_code),
        "全サボタージュ"
    );
    assert_eq!(all_sabotage.scripts[0].file_name, "全サボタージュ.js");

    let spell_no_cd = find_option_by_number(19).expect("mod #19 must exist");
    assert_eq!(spell_no_cd.id, "spell_no_cd");
    assert_eq!(
        languages::mod_label(spell_no_cd.label_code),
        "スペルチャージCDなし"
    );
    assert_eq!(spell_no_cd.scripts[0].file_name, "スペルチャージCDなし.js");
    assert!(
        spell_no_cd.scripts[0].source.contains("0xE80390")
            && spell_no_cd.scripts[0].source.contains("0xE80500")
            && spell_no_cd.scripts[0].source.contains("0x768CF0")
            && spell_no_cd.scripts[0].source.contains("Interceptor.replaceFast")
            && !spell_no_cd.scripts[0].source.contains("0xE82CC0")
            && !spell_no_cd.scripts[0].source.contains("FULL_SPELL_CHARGE")
            && !spell_no_cd.scripts[0].source.contains("onLeave:"),
        "spell_no_cd must clear cooldowns via 0xE80390/0xE80500/0x768CF0 without locking charge (0xE82CC0/FULL_SPELL_CHARGE) and with zero onLeave hooks"
    );

    let skip_poker = find_option_by_number(23).expect("mod #23 must exist");
    assert_eq!(skip_poker.id, "skip_poker");
    assert_eq!(
        languages::mod_label(skip_poker.label_code),
        "ポーカースキップ"
    );
    assert_eq!(skip_poker.scripts[0].file_name, "ポーカースキップ.js");
    assert!(
        skip_poker.scripts[0].source.contains("0xD88740")
            && skip_poker.scripts[0].source.contains("0xED8AA0")
            && skip_poker.scripts[0].source.contains("0xE1D200")
            && skip_poker.scripts[0].source.contains("0xE1D3B0")
            && skip_poker.scripts[0].source.contains("0xDFD2F0")
            && skip_poker.scripts[0].source.contains("0xDAD420")
            && skip_poker.scripts[0].source.contains("0x46CD2A0")
            && skip_poker.scripts[0].source.contains("PREP_WAIT_SEC = 10.0")
            && skip_poker.scripts[0].source.contains("Interceptor.replaceFast")
            && !skip_poker.scripts[0].source.contains("onLeave:"),
        "skip_poker must hook ADH_RoleDealer::StartRound (0xE1D3B0 via replaceFast), DealPlayerIn (0xDFD2F0 with 0xED8AA0 LobbyPawn dedup), and ADH_GameState::Tick (0xDAD420) with StartGame (0xE1D200), CheckMatchIsReadyToStart (0xD88740), WaitingToStart (0x46CD2A0), 10s post-last-seat wait, and zero onLeave hooks"
    );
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
fn enforces_all_six_bidirectional_conflict_rules() {
    let pairs: Vec<(u32, u32)> = get_mod_conflict_pairs()
        .into_iter()
        .map(|(a, b)| (a.number, b.number))
        .collect();
    assert_eq!(
        pairs,
        vec![(3, 4), (3, 21), (4, 22), (5, 24), (12, 14), (21, 22)]
    );

    for &(a_num, b_num) in &[(3, 4), (3, 21), (4, 22), (5, 24), (12, 14), (21, 22)] {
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
    assert_eq!(
        languages::mod_label(opt.label_code),
        "カスタムスペル(新呪文6種)"
    );
    assert_eq!(opt.scripts.len(), 7);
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
        "カスタムスペル_錯乱.js",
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
    let hell_manifest_script = &opt.scripts[6];

    assert!(
        base_script.source.contains("globalThis.__dhTotemSpells")
            && base_script.source.contains("synthesizeOrGetSpellClass")
            && base_script
                .source
                .contains("synthesizeOrGetReplicatedActorClass")
            && base_script.source.contains("attachDefaultSceneRoot")
            && base_script.source.contains("callOrigIsValidCastingTarget")
            && base_script
                .source
                .contains("UDH_TotemSpell_MaxConcurrentInstances_Global: 0xD8")
            && base_script.source.contains("spec.maxConcurrentGlobal")
            && base_script
                .source
                .contains("ADH_GameStateBase_OnSpellExpired: 0xDA2460")
            && base_script
                .source
                .contains("AActor_ForceNetUpdate: 0x22D8050")
            && base_script.source.contains("UObject_OuterPrivate: 0x20")
            && base_script
                .source
                .contains("ADH_GameStateBase_ActiveSpells: 0x338")
            && base_script.source.contains("getSynthesizedSpellClass")
            && base_script.source.contains("isSpellOuterAlive")
            && base_script
                .source
                .contains("removeSpellClassFromGameStateActiveSpells"),
        "base script must expose globalThis.__dhTotemSpells, spell/actor UClass synthesizers, callOrigIsValidCastingTarget, MaxConcurrentInstances_Global (+0xD8) CDO support, and safe GameState::ActiveSpells (+0x338) zombie cleanup helpers"
    );
    assert!(bomb_mice_script.source.contains("TS_BombMice_C"));
    assert!(boom_ship_script.source.contains("TS_BoomShip_C"));
    assert!(teleport_script.source.contains("TS_Teleport_C"));
    assert!(intimidate_script.source.contains("TS_Intimidate_C"));
    assert!(transfer_script.source.contains("TS_Transfer_C"));

    assert!(
        intimidate_script
            .source
            .contains("intimidateRadiusUU: 2000.0"),
        "TS_Intimidate radius must be 20m (2000.0 UU)"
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
            .contains("bombMiceWalkableNavMaxDistUU: 3000.0")
            && bomb_mice_script
                .source
                .contains("bombMiceWalkableNavHysteresisUU: 300.0")
            && bomb_mice_script
                .source
                .contains("bombMiceLateralMaxRangeUU: 3000.0")
            && bomb_mice_script
                .source
                .contains("bombMiceElevatedMaxXyUU: 3000.0")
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
        "TS_BombMice must prioritize <=30m walkable NavMesh with hysteresis (3000/3300 UU via GetPathLength 0x2C8E320), cap lateral detour & elevated trigger at 3000 UU, preserve tall Expanse climb height cap (6500 UU) and Warship broadphase (3600 UU)"
    );
    assert!(
        teleport_script.source.contains("0xE3A3A0")
            && teleport_script.source.contains("0x22EB150")
            && teleport_script.source.contains("0xE69380")
            && teleport_script.source.contains("handleTeleportOnDied"),
        "TS_Teleport must remain bundled in totem_spells"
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

    assert!(
        bomb_mice_script
            .source
            .contains("ADH_AnimalCharacter_Summoner: 0x9D8")
            && bomb_mice_script
                .source
                .contains("ratPtr.add(OFFSETS.ADH_AnimalCharacter_Summoner).writePointer(casterPS)"),
        "TS_BombMice must explicitly write Thrall caster ADH_PlayerState* to replicated ADH_AnimalCharacter::Summoner (+0x9D8) so clients distinguish summoned rats from wild rats in Spirit Vision"
    );

    assert_eq!(
        languages::mod_label(hell_manifest_script.label_code),
        "カスタムスペル (錯乱)"
    );
    assert!(
        hell_manifest_script.source.contains("orderIndex: 5")
            && hell_manifest_script.source.contains("TS_HellManifest_C")
            && hell_manifest_script
                .source
                .contains("friendlyName: '錯乱'")
            && hell_manifest_script
                .source
                .contains("onlineCode: 'HellManifest'")
            && hell_manifest_script.source.contains("targetingType: 2")
            && hell_manifest_script
                .source
                .contains("maxConcurrentGlobal: 1")
            && hell_manifest_script
                .source
                .contains("cooldownSec: 210.0")
            && hell_manifest_script.source.contains("2: 30.0")
            && hell_manifest_script.source.contains("3: 60.0")
            && hell_manifest_script.source.contains("4: 90.0")
            && hell_manifest_script
                .source
                .contains("className: 'BP_HellManifestVFX_C'")
            && hell_manifest_script
                .source
                .contains("ADH_HumanCharacter_bInMainShipVolume: 0xE44")
            && hell_manifest_script
                .source
                .contains("ADH_HumanCharacter_CurrentSanity: 0x1020")
            && hell_manifest_script.source.contains("0xD5D280")
            && hell_manifest_script.source.contains("0xD6E6D0")
            && hell_manifest_script.source.contains("0xDBFB20")
            && hell_manifest_script.source.contains("0x134D400")
            && hell_manifest_script.source.contains("0x1356990")
            && hell_manifest_script.source.contains("0xF0A200")
            && hell_manifest_script.source.contains("0x29687E0")
            && hell_manifest_script.source.contains("0x2400340")
            && hell_manifest_script.source.contains("0x25570C0")
            && hell_manifest_script.source.contains("0x255FCF0")
            && hell_manifest_script.source.contains("0x2616240")
            && hell_manifest_script
                .source
                .contains("ADH_WorldSettings_OverheadBoundsVolume: 0x3E0")
            && hell_manifest_script
                .source
                .contains("ADH_WorldSettings_WorldSize: 0x538")
            && hell_manifest_script
                .source
                .contains("ADH_WorldSettings_WorldCenterLocation: 0x544")
            && hell_manifest_script
                .source
                .contains("ADH_DestructibleActor_bCompletelyDestroy: 0x220")
            && hell_manifest_script
                .source
                .contains("ADH_DestructibleActor_DamageStat: 0x238")
            && hell_manifest_script
                .source
                .contains("ADH_DestructibleActor_DestructionStat: 0x239")
            && hell_manifest_script
                .source
                .contains("ADH_DestructibleActor_Fragments: 0x270")
            && hell_manifest_script
                .source
                .contains("MAX_STATIC_TOTEMS = 200")
            && hell_manifest_script
                .source
                .contains("totemGridCellSizeUU: 2000.0")
            && hell_manifest_script
                .source
                .contains("totemGridJitterUU: 250.0")
            && hell_manifest_script
                .source
                .contains("totemMinSpacingUU: 1500.0")
            && hell_manifest_script
                .source
                .contains("totemMaxTracesPerTick: 40")
            && hell_manifest_script.source.contains("resolveMapBounds")
            && hell_manifest_script
                .source
                .contains("buildStaticMapTotemCandidates")
            && hell_manifest_script
                .source
                .contains("drainStaticTotemSpawnQueue")
            && hell_manifest_script.source.contains("makeWeakRef")
            && hell_manifest_script.source.contains("resolveWeakRef")
            && hell_manifest_script.source.contains("isHumanInShipCabin")
            && hell_manifest_script
                .source
                .contains("var pinnedCallbacks = [destructibleBreakApartCb];")
            && hell_manifest_script
                .source
                .contains("vfxPostExpireDestroyDelaySec: 3.0")
            && hell_manifest_script
                .source
                .contains("pendingVfxDestroys = []")
            && hell_manifest_script
                .source
                .contains("isActorInPendingVfxDestroys")
            && hell_manifest_script
                .source
                .contains("scheduleDelayedVfxDestroy")
            && hell_manifest_script
                .source
                .contains("drainPendingVfxDestroys(wt, false)")
            && hell_manifest_script
                .source
                .contains("drainPendingVfxDestroys(wt, true)")
            && hell_manifest_script
                .source
                .contains("destroyRemainingHellVfxActors(wt.world, false)")
            && hell_manifest_script
                .source
                .contains("destroyRemainingHellVfxActors(wt.world, true)")
            && hell_manifest_script
                .source
                .contains("totemMaxDestroysPerTick: 8")
            && hell_manifest_script
                .source
                .contains("drainPendingTotemDestroys")
            && hell_manifest_script
                .source
                .contains("ADH_Character_MaximumHealth: 0x7E0")
            && hell_manifest_script
                .source
                .contains("ADH_Character_CurrentHealth: 0x94C")
            && hell_manifest_script
                .source
                .contains("ADH_Character_CurrentReservedHealth: 0x950")
            && hell_manifest_script
                .source
                .contains("healthResyncNudgeDelaySec: 0.0")
            && hell_manifest_script
                .source
                .contains("healthResyncRevertDelaySec: 0.20")
            && hell_manifest_script
                .source
                .contains("healthResyncNudgeDelta: 0.05")
            && hell_manifest_script
                .source
                .contains("sweepStaleGameStateActiveSpells")
            && hell_manifest_script
                .source
                .contains("destroyRemainingHellVfxActors")
            && hell_manifest_script
                .source
                .contains("pendingActiveSpellsVerify")
            && hell_manifest_script
                .source
                .contains("tick_fallback_gc_spell")
            && hell_manifest_script
                .source
                .contains("tick_fallback_dead_outer")
            && hell_manifest_script
                .source
                .contains("tryRestoreStrayHuman")
            && hell_manifest_script
                .source
                .contains("computeEffectiveMaxHealth")
            && hell_manifest_script
                .source
                .contains("revertHealthResyncIfUnchanged")
            && hell_manifest_script
                .source
                .contains("scheduleHealthResync(exp.human, nowSec, true)")
            && hell_manifest_script
                .source
                .contains("scheduleHealthResync(liveHuman, nowSec, false)")
            && hell_manifest_script
                .source
                .contains("scheduleHealthResync(humanPtr, nowSec, false)")
            && hell_manifest_script.source.contains("expectInsane")
            && hell_manifest_script.source.contains("origVal")
            && hell_manifest_script
                .source
                .contains("drainPendingHealthResyncs")
            && hell_manifest_script
                .source
                .contains("cancelPendingHealthResync"),
        "TS_HellManifest must register at orderIndex 5 (STS_GLOBAL, MaxConcurrentInstances_Global=1, 30/60/90s, single BP_HellManifestVFX_C), enforce cabin-only sanity exemption via bInMainShipVolume (+0xE44) for living Explorers, perform one-shot static map-wide totem scatter via ADH_WorldSettings bounds (1500-2500 UU spacing, MAX_STATIC_TOTEMS=200, zero dynamic refresh/recycling, non-counting zero-fragment zero-stat), allow both Explorers and Thralls to destroy phantom totems via BreakApart-only (0xDBFB20) tracking, silently destroy remaining phantom totems on expiry via rate-limited UWorld::DestroyActor (totemMaxDestroysPerTick: 8) without mass client BreakApart/SpawnFragments stutters, defer BP_HellManifestVFX_C actor teardown by 3.0s (vfxPostExpireDestroyDelaySec) via pendingVfxDestroys / drainPendingVfxDestroys while flushing fading VFX before recast and protecting pending VFX from stray sweeps, clean zombie ActiveSpells (+0x338) / stray VFX / stray sanity after SetIsThrall(0) SpellManager destruction, and perform bidirectional 0.05 HP CurrentHealth (+0x94C) resync on both sanity drop (true) and sanity recovery (false)"
    );
    assert!(
        !hell_manifest_script.source.contains("0x2555870")
            && !hell_manifest_script.source.contains("0xDE6B80")
            && !hell_manifest_script
                .source
                .contains("ADH_ThrallTotem_BreakApart")
            && !hell_manifest_script
                .source
                .contains("drainPendingTotemBreaks")
            && !hell_manifest_script
                .source
                .contains("ADH_DestructibleActor_TakeDamage")
            && !hell_manifest_script.source.contains("isAttackerThrall")
            && !hell_manifest_script
                .source
                .contains("handleDestructibleTakeDamage")
            && !hell_manifest_script
                .source
                .contains("origDestructibleTakeDamage")
            && !hell_manifest_script
                .source
                .contains("destructibleTakeDamageCb")
            && !hell_manifest_script
                .source
                .contains("healthResyncNudgeDelta: 0.001")
            && !hell_manifest_script.source.contains("ApplyDamage")
            && !hell_manifest_script.source.contains("damagePerSecond")
            && !hell_manifest_script.source.contains("999999")
            && !hell_manifest_script.source.contains("0xFF0")
            && !hell_manifest_script.source.contains("SanityBoostRemaining")
            && !hell_manifest_script.source.contains("BP_HellManifestVFX_T1")
            && !hell_manifest_script.source.contains("totemRecycleDistUU")
            && !hell_manifest_script.source.contains("updateDynamicTotems")
            && !hell_manifest_script.source.contains("地獄顕現")
            && !hell_manifest_script.source.contains("降誕")
            && !hell_manifest_script.source.contains("onLeave:"),
        "TS_HellManifest must remove mass expiry BreakApart (0xE62570 / drainPendingTotemBreaks), Thrall TakeDamage block (0xDE6B80 / isAttackerThrall / handleDestructibleTakeDamage), stale 0.001 HP nudge delta, HP DoT (ApplyDamage), invincibility (999999 HP), legacy T1/T2/T3 VFX variants, dynamic totem recycling/refresh, SanityBoostRemaining (+0xFF0) writes, stale 地獄顕現/降誕 naming, and onLeave hooks"
    );
    let hell_tick_start = hell_manifest_script
        .source
        .find("function onHellManifestTick(")
        .expect("TS_HellManifest must define onHellManifestTick");
    let hell_tick_tail = &hell_manifest_script.source[hell_tick_start..];
    let hell_tick_end = hell_tick_tail
        .find("\n    }")
        .expect("onHellManifestTick closing brace must exist");
    let hell_tick_body = &hell_tick_tail[..hell_tick_end];
    let hell_active_check_pos = hell_tick_body
        .find("if (!activeHellCast)")
        .expect("onHellManifestTick must check activeHellCast");
    let hell_first_drain_pos = hell_tick_body
        .find("drainPendingHealthResyncs(wt)")
        .expect("onHellManifestTick must call drainPendingHealthResyncs");
    let hell_sync_pos = hell_tick_body
        .find("syncExplorersSanity(wt, explorers)")
        .expect("onHellManifestTick must call syncExplorersSanity");
    let hell_last_drain_pos = hell_tick_body
        .rfind("drainPendingHealthResyncs(wt)")
        .expect("onHellManifestTick must drain pending health resyncs after sync");
    assert!(
        hell_active_check_pos < hell_first_drain_pos && hell_sync_pos < hell_last_drain_pos,
        "onHellManifestTick must run syncExplorersSanity before drainPendingHealthResyncs on active ticks and never drain health resyncs before activeHellCast/sanity handling"
    );

    let temp_cache: PathBuf =
        std::env::temp_dir().join(format!("dh_content_mod_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_cache);

    // Injection order: 5 default -> Client-required JS MODs (base first, then 6 spells) -> Server-only JS MODs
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
            "カスタムスペル_錯乱.js",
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
