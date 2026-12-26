use std::sync::atomic::AtomicU64;

use crate::structs::languages::ModLabelCode;
use crate::structs::mods::{ModGroup, ModKind, ModMenuOption, PatchScript, ServerBuiltinDllId};

/// Monotonic sequence counter for unique cache writability probe filenames.
pub(crate) static PROBE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Patch identifier for the default loopback Admin Console bridge script.
pub const CONSOLE_PATCH_ID: &str = "default:console_win64";
/// Placeholder token inside `コンソール連携.js` replaced with the configured TCP port.
pub const CONSOLE_PATCH_PORT_TOKEN: &str = "__CONSOLE_PATCH_PORT__";
/// Placeholder token inside Content MOD scripts replaced with an extracted asset root path.
pub const CONTENT_MOD_ASSET_ROOT_TOKEN: &str = "__CONTENT_MOD_ASSET_ROOT__";
/// Cache subdirectory holding unpacked server-side Content MOD asset bundles.
pub const CONTENT_MOD_CACHE_SUBDIR: &str = "content_mods";
/// Marker filename recording the verified archive SHA-256 inside an extracted asset directory.
pub const CONTENT_MOD_READY_MARKER: &str = ".ready";
/// Four-byte magic prefix identifying a `DHCM` packed Content MOD binary archive.
pub const CONTENT_MOD_ARCHIVE_MAGIC: &[u8; 4] = b"DHCM";
/// Maximum number of files permitted inside a single unpacked `DHCM` archive.
pub const MAX_CONTENT_ARCHIVE_FILES: u32 = 4096;
/// Maximum decompressed byte length permitted for a single `DHCM` archive (64 MiB).
pub const MAX_CONTENT_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;

/// Default auto-injected server JS patches (always injected first in exact order).
pub const DEFAULT_PATCH_SCRIPTS: &[PatchScript] = &[
    PatchScript {
        id: CONSOLE_PATCH_ID,
        file_name: "コンソール連携.js",
        label_code: ModLabelCode::DefaultConsole,
        group: ModGroup::Default,
        source: include_str!("../../../../assets/patches/default/コンソール連携.js"),
        asset_bundle: None,
    },
    PatchScript {
        id: "default:spell_charge_fix_win64",
        file_name: "スペルチャージ修正.js",
        label_code: ModLabelCode::DefaultSpellChargeFix,
        group: ModGroup::Default,
        source: include_str!("../../../../assets/patches/default/スペルチャージ修正.js"),
        asset_bundle: None,
    },
    PatchScript {
        id: "default:death_offline_announcement_win64",
        file_name: "死亡切断通知.js",
        label_code: ModLabelCode::DefaultDeathOfflineAnnouncement,
        group: ModGroup::Default,
        source: include_str!("../../../../assets/patches/default/死亡切断通知.js"),
        asset_bundle: None,
    },
    PatchScript {
        id: "default:network_fix_win64",
        file_name: "接続保護_乱入防止.js",
        label_code: ModLabelCode::DefaultNetworkFix,
        group: ModGroup::Default,
        source: include_str!("../../../../assets/patches/default/接続保護_乱入防止.js"),
        asset_bundle: None,
    },
    PatchScript {
        id: "default:cannibal_climb_win64",
        file_name: "食人鬼登攀補強.js",
        label_code: ModLabelCode::DefaultCannibalClimb,
        group: ModGroup::Default,
        source: include_str!("../../../../assets/patches/default/食人鬼登攀補強.js"),
        asset_bundle: None,
    },
];

/// Selectable client-cooperation-required Content MODs (requiring matching client `.pak` or `.dll`).
/// C1 runs pure-JS runtime patches; C2 early-injects the native Rust voice relay DLL at OEP.
pub const SELECTABLE_CONTENT_MOD_OPTIONS: &[ModMenuOption] = &[
    ModMenuOption {
        id: "content_totem_spells",
        number: 1,
        label_code: ModLabelCode::ContentTotemSpells,
        kind: ModKind::Mode,
        conflicts_with: &[],
        scripts: &[
            PatchScript {
                id: "content:totem_spells_base_win64",
                file_name: "カスタムスペル_基盤.js",
                label_code: ModLabelCode::ContentTotemSpellsScriptBase,
                group: ModGroup::ContentMod,
                source: include_str!(
                    "../../../../assets/advanced_content/server/totem_spells/カスタムスペル_基盤.js"
                ),
                asset_bundle: None,
            },
            PatchScript {
                id: "content:totem_spells_bomb_mice_win64",
                file_name: "カスタムスペル_爆弾ネズミ.js",
                label_code: ModLabelCode::ContentTotemSpellsScriptBombMice,
                group: ModGroup::ContentMod,
                source: include_str!(
                    "../../../../assets/advanced_content/server/totem_spells/カスタムスペル_爆弾ネズミ.js"
                ),
                asset_bundle: None,
            },
            PatchScript {
                id: "content:totem_spells_boom_ship_win64",
                file_name: "カスタムスペル_船体爆破.js",
                label_code: ModLabelCode::ContentTotemSpellsScriptBoomShip,
                group: ModGroup::ContentMod,
                source: include_str!(
                    "../../../../assets/advanced_content/server/totem_spells/カスタムスペル_船体爆破.js"
                ),
                asset_bundle: None,
            },
            PatchScript {
                id: "content:totem_spells_teleport_win64",
                file_name: "カスタムスペル_テレポート.js",
                label_code: ModLabelCode::ContentTotemSpellsScriptTeleport,
                group: ModGroup::ContentMod,
                source: include_str!(
                    "../../../../assets/advanced_content/server/totem_spells/カスタムスペル_テレポート.js"
                ),
                asset_bundle: None,
            },
            PatchScript {
                id: "content:totem_spells_intimidate_win64",
                file_name: "カスタムスペル_威嚇.js",
                label_code: ModLabelCode::ContentTotemSpellsScriptIntimidate,
                group: ModGroup::ContentMod,
                source: include_str!(
                    "../../../../assets/advanced_content/server/totem_spells/カスタムスペル_威嚇.js"
                ),
                asset_bundle: None,
            },
            PatchScript {
                id: "content:totem_spells_transfer_win64",
                file_name: "カスタムスペル_エネルギー譲渡.js",
                label_code: ModLabelCode::ContentTotemSpellsScriptTransfer,
                group: ModGroup::ContentMod,
                source: include_str!(
                    "../../../../assets/advanced_content/server/totem_spells/カスタムスペル_エネルギー譲渡.js"
                ),
                asset_bundle: None,
            },
            PatchScript {
                id: "content:totem_spells_hell_manifest_win64",
                file_name: "カスタムスペル_錯乱.js",
                label_code: ModLabelCode::ContentTotemSpellsScriptHellManifest,
                group: ModGroup::ContentMod,
                source: include_str!(
                    "../../../../assets/advanced_content/server/totem_spells/カスタムスペル_錯乱.js"
                ),
                asset_bundle: None,
            },
        ],
        dlls: &[],
    },
    ModMenuOption {
        id: "content_ue_voice",
        number: 2,
        label_code: ModLabelCode::ContentUeVoice,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[],
        dlls: &[ServerBuiltinDllId::VoiceServer],
    },
];

/// Selectable server-only JS MOD menu options (`1..=24`, no client `.pak` required).
pub const SELECTABLE_MOD_OPTIONS: &[ModMenuOption] = &[
    ModMenuOption {
        id: "rand_role",
        number: 1,
        label_code: ModLabelCode::RandRole,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:rand_role_win64",
            file_name: "役職ランダム.js",
            label_code: ModLabelCode::RandRole,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/役職ランダム.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "spell_cast_start",
        number: 2,
        label_code: ModLabelCode::SpellCastStart,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:spell_cast_start_win64",
            file_name: "開幕沈黙.js",
            label_code: ModLabelCode::SpellCastStart,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/開幕沈黙.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "resources_spawner_departure",
        number: 3,
        label_code: ModLabelCode::ResourcesSpawnerDeparture,
        kind: ModKind::Single,
        conflicts_with: &["resources_spawner_expanse", "sightseeing_departure"],
        scripts: &[PatchScript {
            id: "single:resources_spawner_Departure_win64",
            file_name: "マップ補強_山頂.js",
            label_code: ModLabelCode::ResourcesSpawnerDeparture,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/マップ補強_山頂.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "resources_spawner_expanse",
        number: 4,
        label_code: ModLabelCode::ResourcesSpawnerExpanse,
        kind: ModKind::Single,
        conflicts_with: &["resources_spawner_departure", "sightseeing_expanse"],
        scripts: &[PatchScript {
            id: "single:resources_spawner_Expanse_win64",
            file_name: "マップ補強_広漠.js",
            label_code: ModLabelCode::ResourcesSpawnerExpanse,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/マップ補強_広漠.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "five_sabotage_three_custom",
        number: 5,
        label_code: ModLabelCode::FiveSabotageThreeCustom,
        kind: ModKind::Single,
        conflicts_with: &["spell_custom"],
        scripts: &[PatchScript {
            id: "single:five_sabotage_three_custom_win64",
            file_name: "五サボ三カスタム.js",
            label_code: ModLabelCode::FiveSabotageThreeCustom,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/五サボ三カスタム.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "madmate_normal_nolimit",
        number: 6,
        label_code: ModLabelCode::MadmateNormalNolimit,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:madmate_normal_nolimit",
            file_name: "狂人モード.js",
            label_code: ModLabelCode::MadmateNormalNolimit,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/狂人モード.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "bone_dagger_mode",
        number: 7,
        label_code: ModLabelCode::BoneDaggerMode,
        kind: ModKind::Mode,
        conflicts_with: &[],
        scripts: &[
            PatchScript {
                id: "bone_dagger:bone_dagger_win64",
                file_name: "骨の短剣_本体.js",
                label_code: ModLabelCode::BoneDaggerScriptMain,
                group: ModGroup::BoneDagger,
                source: include_str!("../../../../assets/patches/bone_dagger/骨の短剣_本体.js"),
                asset_bundle: None,
            },
            PatchScript {
                id: "bone_dagger:custom_droptable_bone_dagger_win64",
                file_name: "骨の短剣_ドロップ.js",
                label_code: ModLabelCode::BoneDaggerScriptDropTable,
                group: ModGroup::BoneDagger,
                source: include_str!("../../../../assets/patches/bone_dagger/骨の短剣_ドロップ.js"),
                asset_bundle: None,
            },
            PatchScript {
                id: "bone_dagger:set_inventory_win64",
                file_name: "骨の短剣_初期装備.js",
                label_code: ModLabelCode::BoneDaggerScriptInventory,
                group: ModGroup::BoneDagger,
                source: include_str!("../../../../assets/patches/bone_dagger/骨の短剣_初期装備.js"),
                asset_bundle: None,
            },
        ],
        dlls: &[],
    },
    ModMenuOption {
        id: "quest_system",
        number: 8,
        label_code: ModLabelCode::QuestSystem,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:quest_system_win64",
            file_name: "クエスト報酬.js",
            label_code: ModLabelCode::QuestSystem,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/クエスト報酬.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "add_storage",
        number: 9,
        label_code: ModLabelCode::AddStorage,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:add_storage_win64",
            file_name: "全員バックパック.js",
            label_code: ModLabelCode::AddStorage,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/全員バックパック.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "whetstone_any_item",
        number: 10,
        label_code: ModLabelCode::WhetstoneAnyItem,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:whetstone_any_item_win64",
            file_name: "万能砥石.js",
            label_code: ModLabelCode::WhetstoneAnyItem,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/万能砥石.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "arrow_full_recovery",
        number: 11,
        label_code: ModLabelCode::ArrowFullRecovery,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:arrow_full_recovery_win64",
            file_name: "矢回収100.js",
            label_code: ModLabelCode::ArrowFullRecovery,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/矢回収100.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "blizzard_armory_open",
        number: 12,
        label_code: ModLabelCode::BlizzardArmoryOpen,
        kind: ModKind::Single,
        conflicts_with: &["start_armory_open"],
        scripts: &[PatchScript {
            id: "single:blizzard_armory_open_win64",
            file_name: "暴風雪マスケット.js",
            label_code: ModLabelCode::BlizzardArmoryOpen,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/暴風雪マスケット.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "gun_and_bow",
        number: 13,
        label_code: ModLabelCode::GunAndBow,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:gun_and_bow_win64",
            file_name: "銃_弓同時所持.js",
            label_code: ModLabelCode::GunAndBow,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/銃_弓同時所持.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "start_armory_open",
        number: 14,
        label_code: ModLabelCode::StartArmoryOpen,
        kind: ModKind::Single,
        conflicts_with: &["blizzard_armory_open"],
        scripts: &[PatchScript {
            id: "single:start_armory_open_win64",
            file_name: "開幕マスケット.js",
            label_code: ModLabelCode::StartArmoryOpen,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/開幕マスケット.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "vomit_modify",
        number: 15,
        label_code: ModLabelCode::VomitModify,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:vomit_modify_win64",
            file_name: "毒耐性.js",
            label_code: ModLabelCode::VomitModify,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/毒耐性.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "north_ghost",
        number: 16,
        label_code: ModLabelCode::NorthGhost,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:north_ghost_win64",
            file_name: "ミステリーモード.js",
            label_code: ModLabelCode::NorthGhost,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/ミステリーモード.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "grenade",
        number: 17,
        label_code: ModLabelCode::Grenade,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:grenade_win64",
            file_name: "グレネード.js",
            label_code: ModLabelCode::Grenade,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/グレネード.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "moon_jump",
        number: 18,
        label_code: ModLabelCode::MoonJump,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:moon_jump_win64",
            file_name: "八艘飛び.js",
            label_code: ModLabelCode::MoonJump,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/八艘飛び.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "spell_no_cd",
        number: 19,
        label_code: ModLabelCode::SpellNoCd,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:spell_no_cd_win64",
            file_name: "スペルチャージCDなし.js",
            label_code: ModLabelCode::SpellNoCd,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/スペルチャージCDなし.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "no_death",
        number: 20,
        label_code: ModLabelCode::NoDeath,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:no_death_win64",
            file_name: "無限復活.js",
            label_code: ModLabelCode::NoDeath,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/無限復活.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "sightseeing_departure",
        number: 21,
        label_code: ModLabelCode::SightseeingDeparture,
        kind: ModKind::Single,
        conflicts_with: &["resources_spawner_departure", "sightseeing_expanse"],
        scripts: &[PatchScript {
            id: "single:sightseeing_departure_win64",
            file_name: "観光モード_山頂.js",
            label_code: ModLabelCode::SightseeingDeparture,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/観光モード_山頂.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "sightseeing_expanse",
        number: 22,
        label_code: ModLabelCode::SightseeingExpanse,
        kind: ModKind::Single,
        conflicts_with: &["resources_spawner_expanse", "sightseeing_departure"],
        scripts: &[PatchScript {
            id: "single:sightseeing_expanse_win64",
            file_name: "観光モード_広漠.js",
            label_code: ModLabelCode::SightseeingExpanse,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/観光モード_広漠.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "skip_poker",
        number: 23,
        label_code: ModLabelCode::SkipPoker,
        kind: ModKind::Single,
        conflicts_with: &[],
        scripts: &[PatchScript {
            id: "single:skip_poker_win64",
            file_name: "ポーカースキップ.js",
            label_code: ModLabelCode::SkipPoker,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/ポーカースキップ.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
    ModMenuOption {
        id: "spell_custom",
        number: 24,
        label_code: ModLabelCode::SpellCustom,
        kind: ModKind::Single,
        conflicts_with: &["five_sabotage_three_custom"],
        scripts: &[PatchScript {
            id: "single:spell_custom_win64",
            file_name: "全サボタージュ.js",
            label_code: ModLabelCode::SpellCustom,
            group: ModGroup::Single,
            source: include_str!("../../../../assets/patches/single/全サボタージュ.js"),
            asset_bundle: None,
        }],
        dlls: &[],
    },
];
