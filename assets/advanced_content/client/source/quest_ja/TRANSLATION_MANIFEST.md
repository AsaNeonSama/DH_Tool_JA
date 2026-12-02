# クエスト日本語化クライアント PAK 翻訳マニフェスト (`DH_QuestJa_Client_p.pak`)

> 本ドキュメントは、サーバー MOD `クエスト報酬.js`（`ADH_GameState::GiveQuest`）によって有効化される全バニラクエストのクライアント日本語化 PAK に関する技術仕様および全翻訳エントリ一覧です。R2 公開前の翻訳レビュー・実機検証用リファレンスとして管理します。

---

## 1. 技術サマリー

### 1.1 生成物・チェックサム

| 項目 | 値 |
|---|---|
| 出力 PAK | `tools/assets/advanced_content/client/paked/quest_ja/DH_QuestJa_Client_p.pak` |
| PAK サイズ | `64,080 B`（`62.6 KiB` / UE 4.26.1 Pak v11・無暗号化 `bEncryptedIndex=0`・Zlib 64 KiB ブロック圧縮） |
| PAK SHA-512 | `D2893BAEEA50ED05F44682F40022E8A265A2C84327FAD39354ABA61841236FF5417A0E1F170611F15E484EFE6CC4C4A02DB5D74850A122AE5E8D2236FAB9491E` |
| PAK SHA-256 | `CABF3776F951F0E21FCB43792829F29730107EB204B5673A966150D876E5D262` |
| 同梱 SIG | `tools/assets/advanced_content/client/paked/quest_ja/DH_QuestJa_Client_p.sig`（`1,021,940 B`、公式 `.sig` そのまま再利用 / SHA-256 `27143AFD8E72B2BF4AD0D14D892F6612B40D3F61B806092106CBB5906935E7BF`） |
| 再現ビルドスクリプト | `tools/assets/advanced_content/scripts/pack_quest_ja.mjs`（`node` / `bun` 両対応・決定論的出力） |
| パッチ済みソース LocRes | `tools/assets/advanced_content/client/source/quest_ja/Localization/Game/ja/Game.locres`（`140,504 B` / SHA-256 `C18C14788D954F308E369F86520184160B25BD7B05FFD2738E7D9CE376FC36B1`） |

### 1.2 PAK 内部ファイル構成と競合ゼロ証明

- **マウントポイント**: `../../../DreadHunger/Content/`
- **収録ファイル（1 件のみ）**:
  - `Localization/Game/ja/Game.locres`（解決先仮想パス: `../../../DreadHunger/Content/Localization/Game/ja/Game.locres`）
- **`DH_TotemSpells_Client_p.pak` との競合検査**:
  - `DH_TotemSpells_Client_p.pak` は `Blueprints/` および `Mods/TotemSpells/` 配下の 47 ファイルのみを収録しており、`Localization/` 配下のファイルを一切含まない。
  - `DreadHunger/Content/Paks/~dh_tool_mods/` に両 PAK を同時配置した場合でも **重複パス 0 件（完全無競合）** であることを自動検証済み。

### 1.3 UE 4.26.1 バイナリ解析によるローカライズ機構の証明

クライアント実行ファイル・サーバー PDB および全バニラクエスト関連アセットをバイナリ解析した結果、クエスト関連 UI・通知の全文字列は以下の通り 100% `Game` StringTable（`Localization/CSV/Game.csv` 定義・`Localization/Game/<Culture>/Game.locres` で言語解決）経由で描画されることを確認した。

1. **クエスト配布時の画面浮上ポップアップ（`ADH_PlayerState::OnQuestStateChanged` → `ReceiveGameplayMessage` → `BP_GameplayMessage`）**:
   - タイトル: `FText::FromStringTable(FName("Game"), FString("Quest"))` → **`Game::Quest`**
   - 本文: `FText::Format(Definition->Description, { RequiredScore })` → **`Game::Quest.<...>.Description`**（14 種）
2. **クエスト完了時の画面浮上ポップアップ（`ADH_QuestState::OnCompletedChanged` → `ReceiveGameplayMessage` → `BP_GameplayMessage`）**:
   - 本文: `Definition->CompletedText` → 全 14 種すべて **`Game::Quest.Completed`**
   - タイトル: `FText::GetEmpty()`（空）
   - ※ これと並行してサーバー MOD `クエスト報酬.js` が `ReceiveThrallMessage` で日本語報酬通知（`クエスト完了報酬: <アイテム名> を獲得しました！` 等）を送信する。
3. **ESC メニュー内クエスト進捗表示（`UDH_QuestInfoWidget::Update` → `WBP_QuestInfo::BP_SetText` / `BP_Complete`）**:
   - 表示テキスト: `FText::Format(Definition->ProgressText, { CurrentScore, RequiredScore })` → **`Game::Quest.<...>.Progress`**（14 種）
   - 完了時は `WBP_QuestInfo` の `"Completed"` アニメーション（取り消し線 `StrokeScaleBox`）が再生される。
   - `WBP_QuestInfo.uexp` 内の `"[Text Block]"` は UMG デザイナー用プレースホルダであり実行時に必ず `BP_SetText` で上書きされる。`BP_GameplayMessage.uexp` の `"Title text"` / `"Notification text"` も同様に実行時上書きされるため、`.uasset`/`.uexp` の上書きは一切不要。
4. **クエスト定義・種別・関連アイテム**:
   - `Content/Quests/` 配下の全 14 種の `QD_*.uexp`（`UDH_QuestDefinition`）は、`TypeText` / `Description` / `ProgressText` / `CompletedText` の 4 プロパティすべてが `ETextHistoryType::StringTableEntry (11)` で `"Game"` テーブルを参照している。
   - `Content/Quests/` 配下の全 22 種の `BP_*Quest*.uexp` にハードコードされた表示文字列は 0 件。
   - `Content/Blueprints/Inventory/Quest/BP_Quest_Inventory.uexp` の表示名も `StringTableEntry("Game", "Quest")`（`Game::Quest`）を参照している。
5. **バニラで英語のままだった原因と上書き動作**:
   - バニラ `en-US/Game.locres` には `Game::Quest*` の全 37 キーが含まれているが、バニラ `ja/Game.locres`（1,623 件）にはこれら 37 キーが丸ごと未収録だったため、`Game.csv` の英語原文へフォールバックしていた。
   - UE 4.26.1 の `FLocalizationResourceTextSource::LoadLocalizedResourcesFromPaths` → `FTextLocalizationResource::LoadFromFile` は `IFileManager::Get().CreateFileReader`（`FPakPlatformFile::OpenRead`）経由で `Localization/Game/ja/Game.locres` を読み込むため、`~dh_tool_mods/DH_QuestJa_Client_p.pak`（`_p.pak` パッチ優先度）に収録したパッチ済み `ja/Game.locres` が自動的に優先適用される。
   - パッチ済み `ja/Game.locres`（LocRes Version 3 / `Optimized_CityHash64_UTF16`）は **バニラ 1,623 件を 1 バイトの欠損・改変もなく 100% 保持** し、37 件を追加した計 **1,660 件**（ユニーク文字列 1,503 件・既存文字列の参照カウント整合済み）で構成している。全キーの `FTextKey` ハッシュ（CityHash64 UTF-16LE）および `SourceStringHash`（`FCrc::StrCrc32`）を `en-US/Game.locres` と全件一致検証済み。

---

## 2. クエスト定義アセット一覧（全 14 種）

| # | クエスト定義アセット (`Content/Quests/...`) | 種別 (`TypeText`) | 目標数 (`RequiredScore`) | バニラ状態・対象陣営備考 |
|---|---|---|---|---|
| 1 | `Build/Totem/QD_BuildTotem` | `Quest.Type.Build` | `1` | 有効・陣営制限あり（闇の傀儡向け） |
| 2 | `ClimbIceWall/QD_ClimbIceWall` | `Quest.Type.Action` | `1` | バニラ既定 `bEnabled=false`（将来有効化・コンソール付与に備え翻訳済み） |
| 3 | `Contribute/Stew/QD_ContributeToStew` | `Quest.Type.Contribute` | `3` | 有効・全陣営対象 |
| 4 | `Craft/Backpack/QD_CraftBackpack` | `Quest.Type.Craft` | `1` | 有効・全陣営対象 |
| 5 | `Craft/Stew/QD_CraftStew` | `Quest.Type.Craft` | `1` | 有効・全陣営対象 |
| 6 | `Destroy/Crate/QD_DestroyCrate` | `Quest.Type.Destroy` | `4` | 有効・全陣営対象 |
| 7 | `Destroy/Totem/QD_DestroyTotem` | `Quest.Type.Destroy` | `1` | 有効・陣営制限あり（探検家向け） |
| 8 | `Dig/StrongBox/QD_DigStrongBox` | `Quest.Type.Action` | `3` | 有効・全陣営対象 |
| 9 | `Inject/Heal/QD_InjectHeal` | `Quest.Type.Action` | `1` | 有効・陣営制限あり（探検家向け） |
| 10 | `Inject/Poison/QD_InjectPoison` | `Quest.Type.Action` | `1` | 有効・陣営制限あり（闇の傀儡向け） |
| 11 | `Kill/Rabbit/QD_KillRabbit` | `Quest.Type.Kill` | `5` | 有効・全陣営対象 |
| 12 | `Kill/Seal/QD_KillSeal` | `Quest.Type.Kill` | `5` | 有効・全陣営対象 |
| 13 | `Kill/Wolf/QD_KillWolf` | `Quest.Type.Kill` | `3` | 有効・全陣営対象 |
| 14 | `Craft/LootSkeletons/QD_LootSkeletons` | `Quest.Type.Loot` | `4` | 有効・全陣営対象 |

---

## 3. 全翻訳エントリ一覧（全 37 件 / `Game` 名前空間）

> プレースホルダ `{RequiredScore}` / `{CurrentScore}` は UE4 `FText::Format` の名前付き引数として完全保持しています。日本語では複数形分岐 `|plural(...)` が不要なため自然な日本語助数詞へ展開済みです。用語はバニラ公式 `ja/Game.locres`（`トーテム`・`氷壁`・`シチュー`・`材料`・`バックパック`・`物資箱`・`丈夫な箱`・`注射器`・`クルー仲間`・`ウサギ`・`アザラシ`・`オオカミ`・`骸骨` 等）に統一しています。

### 3.1 タイトル・完了通知ポップアップ（2 件）

| カテゴリ | Namespace::Key / 参照アセット | 原文 (English) | 日本語訳 | 備考 |
|---|---|---|---|---|
| Quest Title / Popup | `Game::Quest`（`ADH_PlayerState::OnQuestStateChanged`, `BP_Quest_Inventory`） | `Challenge` | `クエスト` | 配布時ポップアップ見出し＆アイテム名。サーバーMOD「クエスト報酬」の通知文言「クエスト完了報酬: ...」と統一（原文準拠の「チャレンジ」へ変更も可） |
| Completion Popup | `Game::Quest.Completed`（全 14 種 `QD_*::CompletedText` → `ADH_QuestState::OnCompletedChanged`） | `Challenge Completed!` | `クエスト完了！` | クエスト達成時に画面上へ浮上する完了バナー本文。「クエスト完了報酬: ...」通知と統一 |

### 3.2 クエスト種別ラベル（7 件）

| カテゴリ | Namespace::Key / 参照アセット | 原文 (English) | 日本語訳 | 備考 |
|---|---|---|---|---|
| Quest Type | `Game::Quest.Type.Action`（`QD_ClimbIceWall`, `QD_DigStrongBox`, `QD_InjectHeal`, `QD_InjectPoison`） | `Action` | `アクション` | `UDH_QuestDefinition::TypeText` |
| Quest Type | `Game::Quest.Type.Build`（`QD_BuildTotem`） | `Build` | `建設` | 公式 `Game::BuiltTotem`（`トーテムの建設`）準拠 |
| Quest Type | `Game::Quest.Type.Contribute`（`QD_ContributeToStew`） | `Contribute` | `協力` | 共有シチューへの材料投入カテゴリ |
| Quest Type | `Game::Quest.Type.Craft`（`QD_CraftBackpack`, `QD_CraftStew`） | `Craft` | `クラフト` | 公式 `Game::SettingCraft`（`クラフト`）準拠・既存文字列再利用 |
| Quest Type | `Game::Quest.Type.Destroy`（`QD_DestroyCrate`, `QD_DestroyTotem`） | `Destroy` | `破壊` | 公式 `Game::DestroyedTotem`（`トーテムの破壊`）準拠 |
| Quest Type | `Game::Quest.Type.Kill`（`QD_KillRabbit`, `QD_KillSeal`, `QD_KillWolf`） | `Kill` | `討伐` | 動物討伐系クエストカテゴリ |
| Quest Type | `Game::Quest.Type.Loot`（`QD_LootSkeletons`） | `Loot` | `略奪` | 公式 `Game::TutorialConceptsLooting`（`略奪`）準拠・既存文字列再利用 |

### 3.3 クエスト目標説明 — 配布時画面ポップアップ本文（14 件）

| カテゴリ | Namespace::Key / 参照アセット | 原文 (English) | 日本語訳 | 備考（実表示例） |
|---|---|---|---|---|
| Objective / Popup | `Game::Quest.Build.Totem.Description`（`QD_BuildTotem`） | `Build {RequiredScore} {RequiredScore}\|plural(one=totem,other=totems)` | `トーテムを{RequiredScore}個建設する` | 公式 `トーテムの建設`＋`個` 準拠（表示例: `トーテムを1個建設する`） |
| Objective / Popup | `Game::Quest.ClimbIceWall.Description`（`QD_ClimbIceWall`） | `Climb {RequiredScore} {RequiredScore}\|plural(one=ice wall,other=ice walls)` | `氷壁を{RequiredScore}回登る` | 公式 `氷壁を登る` 準拠（表示例: `氷壁を1回登る`） |
| Objective / Popup | `Game::Quest.Contribute.Stew.Description`（`QD_ContributeToStew`） | `Contribute {RequiredScore} {RequiredScore}\|plural(one=ingredient,other=ingredients) to the stew` | `シチューに材料を{RequiredScore}個投入する` | 公式 `シチュー`＋`材料` 準拠（表示例: `シチューに材料を3個投入する`） |
| Objective / Popup | `Game::Quest.Craft.Backpack.Description`（`QD_CraftBackpack`） | `Craft {RequiredScore} {RequiredScore}\|plural(one=backpack,other=backpacks)` | `バックパックを{RequiredScore}個クラフトする` | 公式 `バックパック`＋`クラフト` 準拠（表示例: `バックパックを1個クラフトする`） |
| Objective / Popup | `Game::Quest.Craft.Stew.Description`（`QD_CraftStew`） | `Cook {RequiredScore} {RequiredScore}\|plural(one=stew,other=stews)` | `シチューを{RequiredScore}回調理する` | 公式 `シチュー`＋`調理` 準拠（表示例: `シチューを1回調理する`） |
| Objective / Popup | `Game::Quest.Destroy.Crate.Description`（`QD_DestroyCrate`） | `Destroy {RequiredScore} {RequiredScore}\|plural(one=crate,other=crates)` | `物資箱を{RequiredScore}個破壊する` | 公式 `Game::SupplyCrate`（`物資箱`）準拠（表示例: `物資箱を4個破壊する`） |
| Objective / Popup | `Game::Quest.Destroy.Totem.Description`（`QD_DestroyTotem`） | `Destroy {RequiredScore} {RequiredScore}\|plural(one=totem,other=totems)` | `トーテムを{RequiredScore}個破壊する` | 公式 `トーテムの破壊`＋`個` 準拠（表示例: `トーテムを1個破壊する`） |
| Objective / Popup | `Game::Quest.Dig.StrongBox.Description`（`QD_DigStrongBox`） | `Dig up {RequiredScore} {RequiredScore}\|plural(one=strong box,other=strong boxes)` | `丈夫な箱を{RequiredScore}個掘り起こす` | 公式 `Game::StrongBox`（`丈夫な箱`）＋`掘り起こす` 準拠（表示例: `丈夫な箱を3個掘り起こす`） |
| Objective / Popup | `Game::Quest.Inject.Heal.Description`（`QD_InjectHeal`） | `Heal {RequiredScore} {RequiredScore}\|plural(one=crew mate,other=crew mates) with a syringe` | `注射器でクルー仲間を{RequiredScore}人回復する` | 公式 `注射器`＋`クルー仲間` 準拠（表示例: `注射器でクルー仲間を1人回復する`） |
| Objective / Popup | `Game::Quest.Inject.Poison.Description`（`QD_InjectPoison`） | `Poison {RequiredScore} {RequiredScore}\|plural(one=crew mate,other=crew mates) with a syringe` | `注射器でクルー仲間{RequiredScore}人に毒を盛る` | 公式 `注射器`＋`クルー仲間`＋`毒を盛る` 準拠（表示例: `注射器でクルー仲間1人に毒を盛る`） |
| Objective / Popup | `Game::Quest.Kill.Rabbit.Description`（`QD_KillRabbit`） | `Kill {RequiredScore} {RequiredScore}\|plural(one=rabbit,other=rabbits)` | `ウサギを{RequiredScore}匹倒す` | 公式 `ウサギ` 準拠（表示例: `ウサギを5匹倒す`） |
| Objective / Popup | `Game::Quest.Kill.Seal.Description`（`QD_KillSeal`） | `Kill {RequiredScore} {RequiredScore}\|plural(one=seal,other=seals)` | `アザラシを{RequiredScore}頭倒す` | 公式 `アザラシ` 準拠（表示例: `アザラシを5頭倒す`） |
| Objective / Popup | `Game::Quest.Kill.Wolf.Description`（`QD_KillWolf`） | `Kill {RequiredScore} {RequiredScore}\|plural(one=wolf,other=wolves)` | `オオカミを{RequiredScore}頭倒す` | 公式 `オオカミ` 準拠（表示例: `オオカミを3頭倒す`） |
| Objective / Popup | `Game::Quest.Loot.Skeletons.Description`（`QD_LootSkeletons`） | `Loot {RequiredScore} {RequiredScore}\|plural(one=skeleton,other=skeletons)` | `骸骨を{RequiredScore}体探索する` | 公式 `骸骨` 準拠・自然な日本語行動表現（表示例: `骸骨を4体探索する`） |

### 3.4 クエスト進捗トラッカー — ESC メニュー `WBP_QuestInfo` 表示（14 件）

| カテゴリ | Namespace::Key / 参照アセット | 原文 (English) | 日本語訳 | 備考（ESC メニュー表示例） |
|---|---|---|---|---|
| HUD / Tracker | `Game::Quest.Build.Totem.Progress`（`QD_BuildTotem` → `WBP_QuestInfo`） | `Built {CurrentScore} / {RequiredScore} totems` | `トーテムを建設: {CurrentScore} / {RequiredScore}` | 表示例: `トーテムを建設: 0 / 1`（完了時取り消し線） |
| HUD / Tracker | `Game::Quest.ClimbIceWall.Progress`（`QD_ClimbIceWall` → `WBP_QuestInfo`） | `Climbed {CurrentScore} / {RequiredScore} ice walls` | `氷壁を登る: {CurrentScore} / {RequiredScore}` | 表示例: `氷壁を登る: 0 / 1` |
| HUD / Tracker | `Game::Quest.Contribute.Stew.Progress`（`QD_ContributeToStew` → `WBP_QuestInfo`） | `Contributed {CurrentScore} / {RequiredScore} ingredients to the stew` | `シチューに材料を投入: {CurrentScore} / {RequiredScore}` | 表示例: `シチューに材料を投入: 1 / 3` |
| HUD / Tracker | `Game::Quest.Craft.Backpack.Progress`（`QD_CraftBackpack` → `WBP_QuestInfo`） | `Crafted {CurrentScore} / {RequiredScore} backpacks` | `バックパックをクラフト: {CurrentScore} / {RequiredScore}` | 表示例: `バックパックをクラフト: 0 / 1` |
| HUD / Tracker | `Game::Quest.Craft.Stew.Progress`（`QD_CraftStew` → `WBP_QuestInfo`） | `Cooked {CurrentScore} / {RequiredScore} stews` | `シチューを調理: {CurrentScore} / {RequiredScore}` | 表示例: `シチューを調理: 0 / 1` |
| HUD / Tracker | `Game::Quest.Destroy.Crate.Progress`（`QD_DestroyCrate` → `WBP_QuestInfo`） | `Destroyed {CurrentScore} / {RequiredScore} crates` | `物資箱を破壊: {CurrentScore} / {RequiredScore}` | 表示例: `物資箱を破壊: 2 / 4` |
| HUD / Tracker | `Game::Quest.Destroy.Totem.Progress`（`QD_DestroyTotem` → `WBP_QuestInfo`） | `Destroyed {CurrentScore} / {RequiredScore} totems` | `トーテムを破壊: {CurrentScore} / {RequiredScore}` | 表示例: `トーテムを破壊: 0 / 1` |
| HUD / Tracker | `Game::Quest.Dig.StrongBox.Progress`（`QD_DigStrongBox` → `WBP_QuestInfo`） | `Dug up {CurrentScore} / {RequiredScore} strong boxes` | `丈夫な箱を掘り起こす: {CurrentScore} / {RequiredScore}` | 表示例: `丈夫な箱を掘り起こす: 1 / 3` |
| HUD / Tracker | `Game::Quest.Inject.Heal.Progress`（`QD_InjectHeal` → `WBP_QuestInfo`） | `Healed {CurrentScore} / {RequiredScore} crew mates with a syringe` | `注射器でクルー仲間を回復: {CurrentScore} / {RequiredScore}` | 表示例: `注射器でクルー仲間を回復: 0 / 1` |
| HUD / Tracker | `Game::Quest.Inject.Poison.Progress`（`QD_InjectPoison` → `WBP_QuestInfo`） | `Poisoned {CurrentScore} / {RequiredScore} crew mates with a syringe` | `注射器でクルー仲間に毒を盛る: {CurrentScore} / {RequiredScore}` | 表示例: `注射器でクルー仲間に毒を盛る: 0 / 1` |
| HUD / Tracker | `Game::Quest.Kill.Rabbit.Progress`（`QD_KillRabbit` → `WBP_QuestInfo`） | `Killed {CurrentScore} / {RequiredScore} rabbits` | `ウサギを倒す: {CurrentScore} / {RequiredScore}` | 表示例: `ウサギを倒す: 3 / 5` |
| HUD / Tracker | `Game::Quest.Kill.Seal.Progress`（`QD_KillSeal` → `WBP_QuestInfo`） | `Killed {CurrentScore} / {RequiredScore} seals` | `アザラシを倒す: {CurrentScore} / {RequiredScore}` | 表示例: `アザラシを倒す: 2 / 5` |
| HUD / Tracker | `Game::Quest.Kill.Wolf.Progress`（`QD_KillWolf` → `WBP_QuestInfo`） | `Killed {CurrentScore} / {RequiredScore} wolves` | `オオカミを倒す: {CurrentScore} / {RequiredScore}` | 表示例: `オオカミを倒す: 1 / 3` |
| HUD / Tracker | `Game::Quest.Loot.Skeletons.Progress`（`QD_LootSkeletons` → `WBP_QuestInfo`） | `Looted {CurrentScore} / {RequiredScore} skeletons` | `骸骨を探索: {CurrentScore} / {RequiredScore}` | 表示例: `骸骨を探索: 2 / 4` |

---

## 4. ローカル実機テスト手順

1. 以下の 2 ファイルをゲームクライアントの `DreadHunger/Content/Paks/~dh_tool_mods/` へコピーする（既存の `DH_TotemSpells_Client_p.{pak,sig}` と共存可能）。
   - `tools/assets/advanced_content/client/paked/quest_ja/DH_QuestJa_Client_p.pak`
   - `tools/assets/advanced_content/client/paked/quest_ja/DH_QuestJa_Client_p.sig`
2. サーバー側で `クエスト報酬` MOD を有効化して試合を開始し、言語設定「日本語」のクライアントで確認する。
   - 試合開始 2 秒後に浮上するクエスト配布ポップアップ（見出し `クエスト`＋日本語目標説明）
   - ESC メニュー内のクエスト進捗表示（`〇〇: 0 / N` → 進捗加算 → 完了時取り消し線）
   - クエスト達成時に浮上する完了バナー（`クエスト完了！`）および報酬メッセージ
3. 翻訳の言い回し修正が必要な場合は `tools/assets/advanced_content/scripts/pack_quest_ja.mjs` の `QUEST_JA_TRANSLATIONS` を編集し、`node tools/assets/advanced_content/scripts/pack_quest_ja.mjs` を再実行するだけで即座に再生成できる。
