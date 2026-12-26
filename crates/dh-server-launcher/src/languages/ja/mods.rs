use crate::structs::languages::ModLabelCode;

/// Returns the Japanese display label for a default, client-required, or server-only MOD.
#[must_use]
pub fn label(code: ModLabelCode) -> &'static str {
    match code {
        ModLabelCode::DefaultConsole => "コンソール連携",
        ModLabelCode::DefaultSpellChargeFix => "スペルチャージ修正",
        ModLabelCode::DefaultDeathOfflineAnnouncement => "オフラインアナウンス",
        ModLabelCode::DefaultNetworkFix => "ネットワーク接続保護・乱入防止",
        ModLabelCode::DefaultCannibalClimb => "食人鬼登攀補強",
        ModLabelCode::ContentTotemSpells => "カスタムスペル(新呪文6種)",
        ModLabelCode::ContentTotemSpellsScriptBase => "カスタムスペル (共通基盤)",
        ModLabelCode::ContentTotemSpellsScriptBombMice => "カスタムスペル (爆弾ネズミ)",
        ModLabelCode::ContentTotemSpellsScriptBoomShip => "カスタムスペル (船体爆破)",
        ModLabelCode::ContentTotemSpellsScriptTeleport => "カスタムスペル (テレポート)",
        ModLabelCode::ContentTotemSpellsScriptIntimidate => "カスタムスペル (威嚇)",
        ModLabelCode::ContentTotemSpellsScriptTransfer => "カスタムスペル (エネルギー譲渡)",
        ModLabelCode::ContentTotemSpellsScriptHellManifest => "カスタムスペル (錯乱)",
        ModLabelCode::ContentUeVoice => "自有音声サーバー",
        ModLabelCode::RandRole => "役職ランダム",
        ModLabelCode::SpellCastStart => "開幕沈黙",
        ModLabelCode::ResourcesSpawnerDeparture => "マップ補強(山頂)",
        ModLabelCode::ResourcesSpawnerExpanse => "マップ補強(広漠)",
        ModLabelCode::FiveSabotageThreeCustom => "五サボ三カスタム",
        ModLabelCode::MadmateNormalNolimit => "狂人モード",
        ModLabelCode::BoneDaggerMode => "骨の短剣モード",
        ModLabelCode::BoneDaggerScriptMain => "骨の短剣モード (短剣本体)",
        ModLabelCode::BoneDaggerScriptDropTable => "骨の短剣モード (ドロップテーブル)",
        ModLabelCode::BoneDaggerScriptInventory => "骨の短剣モード (初期装備設定)",
        ModLabelCode::QuestSystem => "クエスト報酬",
        ModLabelCode::AddStorage => "全員バックパック",
        ModLabelCode::WhetstoneAnyItem => "万能砥石",
        ModLabelCode::ArrowFullRecovery => "矢回収100%",
        ModLabelCode::BlizzardArmoryOpen => "暴風雪マスケット",
        ModLabelCode::GunAndBow => "銃・弓同時所持",
        ModLabelCode::StartArmoryOpen => "開幕マスケット",
        ModLabelCode::VomitModify => "毒耐性",
        ModLabelCode::NorthGhost => "ミステリーモード",
        ModLabelCode::Grenade => "グレネード",
        ModLabelCode::MoonJump => "八艘飛び",
        ModLabelCode::SpellNoCd => "スペルチャージCDなし",
        ModLabelCode::NoDeath => "無限復活",
        ModLabelCode::SightseeingDeparture => "観光モード(山頂)",
        ModLabelCode::SightseeingExpanse => "観光モード(広漠)",
        ModLabelCode::SkipPoker => "ポーカースキップ",
        ModLabelCode::SpellCustom => "全サボタージュ",
    }
}

/// Returns the concise Japanese client-requirement description for Content MODs.
#[must_use]
pub fn description(code: ModLabelCode) -> Option<&'static str> {
    match code {
        ModLabelCode::ContentTotemSpells => {
            Some("新呪文6種を追加します。クライアント側へ対応 .pak/.sig の導入が必須です。")
        }
        ModLabelCode::ContentUeVoice => {
            Some("クライアント側で「自有音声クライアント」を有効化してください。")
        }
        _ => None,
    }
}
