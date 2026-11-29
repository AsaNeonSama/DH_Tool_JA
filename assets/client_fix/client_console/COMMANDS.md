<div align="center">

<a id="commands-top"></a>

<h1><img src="../../../public/icons/console.svg" width="28" height="28" alt=""> Dread Hunger クライアントデバッグコンソール コマンド早見表</h1>

<p><code>client_console.dll</code> 向けリファレンス · <a href="../../../README.md">← README に戻る</a></p>

---

<p align="center">
  <a href="#section-1"><img src="../../../public/icons/globe.svg" width="15" height="15" alt=""> 1. サーバー接続・マップ切替</a> •
  <a href="#section-2"><img src="../../../public/icons/pin.svg" width="15" height="15" alt=""> 2. 座標表示・リアルタイムデバッグ</a> •
  <a href="#section-3"><img src="../../../public/icons/anchor.svg" width="15" height="15" alt=""> 3. ゲーム専用コマンド</a> •
  <a href="#section-4"><img src="../../../public/icons/compass.svg" width="15" height="15" alt=""> 4. キャラ制御・Summon 全表</a> •
  <a href="#section-5"><img src="../../../public/icons/ban.svg" width="15" height="15" alt=""> 5. 無効化済みコマンド</a>
</p>

</div>

---

> [!IMPORTANT]
> 本ドキュメントは**ロビー（ソロ用ローカルシーン／チュートリアル）**および**マルチプレイ接続操作**を対象としています。掲載している全コマンドと召喚パスは、原版 `DreadHunger-Win64-Shipping.exe` および `DreadHunger-WindowsNoEditor.pak` の実機逆アセンブル・インデックス照合により検証済みです。
>
> - **起動ホットキー**：<kbd>~</kbd> または <kbd>F10</kbd>（日本語／中国語 IME との競合を避けられる <kbd>F10</kbd> 推奨）で、1 行入力／履歴展開／閉じるを切り替えられます。
> - **自動アンロック**：`client_console.dll` は `APlayerController::BeginPlay` 時点でローカルコントローラーに `UDH_CheatManager` を自動生成し、`EnableCheats` の制限もパッチで解除済みのため、ロビーに入った直後からそのままコマンドを実行できます。

---

<a id="section-1"></a>

## <img src="../../../public/icons/globe.svg" width="20" height="20" alt=""> 1. サーバー接続・マップ切替コマンド

| コマンド | 入力例 | 説明 |
| :--- | :--- | :--- |
| `open <IP:ポート>` | `open 127.0.0.1:7895` | **指定した専用サーバーへ直接接続**（IPv4／ドメイン＋ポート対応） |
| `open <マップ名>` | `open Expanse_Persistent` | **ローカルソロでマップを読み込む**（ロビーからそのままソロ探索・検証へ移行） |
| `disconnect` | `disconnect` | 現在のサーバー接続を切断し、メインメニュー／ロビーへ戻る |
| `reconnect` | `reconnect` | 直前に接続していたサーバーアドレスへ再接続する |
| `cancel` | `cancel` | 現在進行中の接続またはマップ遷移リクエストをキャンセルする |
| `RestartLevel` | `RestartLevel` | 現在のローカルマップをリセットして再読み込みする（ロビー／ソロ時有効） |
| `SwitchLevel <URL>` | `SwitchLevel 127.0.0.1:7895` | 指定サーバーまたはローカルマップへ切り替える（`open` と同等） |
| `LocalTravel <マップ名>` | `LocalTravel MenuLobby` | ローカル環境でマップを切り替える |
| `quit` / `exit` | `quit` | ゲームクライアントを即時終了する |

### ローカル `open` 対応マップ名（原版 PAK `.umap` 照合済み）

| マップ名 | 説明 |
| :--- | :--- |
| `MenuLobby` | ロビー埠頭（Dock） |
| `Expanse_Persistent` | 広漠（The Expanse） |
| `Approach_Persistent` | 山頂（The Approach） |
| `Departure_Persistent` | 出航（Departure） |
| `TutorialMission` | チュートリアル（Tutorial） |

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<a id="section-2"></a>

## <img src="../../../public/icons/pin.svg" width="20" height="20" alt=""> 2. 座標表示・リアルタイムデバッグコマンド（ロビーで即有効）

| コマンド | 入力例 | 説明 |
| :--- | :--- | :--- |
| `ShowDebug` | `ShowDebug` | **左上のリアルタイム HUD デバッグパネルを切替**。自身のワールド座標 `Location: X=... Y=... Z=...`、向き `Rotation: P=... Y=... R=...`、速度・移動状態を表示。再度 `ShowDebug` または **`ShowDebug None`** で非表示 |
| `ShowDebug <カテゴリ>` | `ShowDebug Camera` | 指定デバッグ表示の切替／重ね表示：`Camera`（カメラ座標・FOV）、`Physics`（物理・速度）、`Input`（入力）、`Bones`（ボーン）、`Animation`（アニメーション）、`Collision`（コリジョン）、`Reset`（リセット） |
| `DisplayAllLocation <クラス名>` | `DisplayAllLocation DH_HumanCharacter` | **指定クラスの全オブジェクトのワールド XYZ 座標を画面 HUD に常時リアルタイム表示**。よく使うクラス：`DH_HumanCharacter`（人間キャラ）、`DH_Warship`（戦船）、`DH_Character`（人間／動物／食人鬼すべて） |
| `DisplayAllRotation <クラス名>` | `DisplayAllRotation DH_HumanCharacter` | 指定クラスの全オブジェクトの向き（回転角）を画面 HUD に常時リアルタイム表示 |
| `DisplayAll <クラス名> <プロパティ名>` | `DisplayAll DH_HumanCharacter CurrentHealth` | 指定オブジェクトのプロパティ値を画面 HUD でリアルタイム監視（例：`CurrentHealth`、`Hunger`、`Warmth`） |
| `DisplayClear` | `DisplayClear` | `DisplayAll*` で有効化した常駐座標／プロパティ表示をすべて消去 |
| `GetAllLocation <クラス名>` | `GetAllLocation DH_HumanCharacter` | 指定クラスの全オブジェクトの現在座標をコンソール履歴へ一括出力 |
| `GetAllRotation <クラス名>` | `GetAllRotation DH_HumanCharacter` | 指定クラスの全オブジェクトの現在の向きをコンソール履歴へ一括出力 |
| `ToggleDebugCamera` | `ToggleDebugCamera` | フリーデバッグカメラを切替（キャラから離れて自由飛行し、カメラ座標および照準先の座標・距離・マテリアルを画面表示）。再入力で復帰 |
| `BugItGo <X> <Y> <Z> <Pitch> <Yaw> <Roll>` | `BugItGo 0 0 500 0 0 0` | 指定したワールド座標・向きへ即座にテレポート（`ShowDebug`／`GetAllLocation` で取得した座標と併用） |
| `ShowHUD` | `ShowHUD` | ゲーム内 HUD の表示／非表示を切替 |

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<a id="section-3"></a>

## <img src="../../../public/icons/anchor.svg" width="20" height="20" alt=""> 3. Dread Hunger ゲーム専用コマンド（`UDH_CheatManager`・実機確認済み）

> [!TIP]
> **`GiveInventory` のアイテム名に関する重要な注意**：
> 内部ではブループリント名ではなく、**現在のクライアント表示言語におけるアイテム表示名から空白を除いた文字列**（大文字・小文字区別なし）で照合されます。
> - **英語 UI**：`GiveInventory Coal 5`、`GiveInventory BoneDagger 1`、`GiveInventory Flintlock 1`、`GiveInventory PowderKeg 1`
> - **日本語／中国語 UI**：現在の UI 言語に対応する表示名（空白除去）を入力してください（例：日本語 UI `GiveInventory 石炭 5`、中国語 UI `GiveInventory 煤炭 5`）。表示言語に関係なく確実にアイテムを出したい場合は、第 4 節の `Summon` を使用してください。

### 3.1 アイテム・バックパック・燃料

| コマンド | 入力例 | 説明 |
| :--- | :--- | :--- |
| `GiveInventory <アイテム表示名> <数量>` | `GiveInventory Coal 5` | 指定アイテムをインベントリへ付与（上記の言語仕様を参照） |
| `GiveBackpack` | `GiveBackpack` | バックパックを付与（インベントリ枠を拡張） |
| `AddFuel <数量> <アイテム名>` | `AddFuel 5 Coal` | 船のボイラーへ燃料を追加 |

### 3.2 役職・ステータス・トーテム呪文

| コマンド | 入力例 | 説明 |
| :--- | :--- | :--- |
| `SetIsThrall <0\|1>` | `SetIsThrall 1` | 自身の傀儡（スロール）状態を切替（`1` 有効／`0` 解除） |
| `ForceThrall` / `ForceSurvivor` | `ForceThrall` | 自身を強制的に傀儡／生存者へ変更 |
| `SetHunger <数値>` | `SetHunger 100` | 満腹度（空腹値）を設定 |
| `SetWarmth <数値>` | `SetWarmth 100` | 体温を設定 |
| `SetSanity <数値>` | `SetSanity 100` | 正気度を設定 |
| `SetIsCannibal <数値>` | `SetIsCannibal 1.0` | 食人度を設定（`0`〜`1`） |
| `SetSpellCharge <数値>` | `SetSpellCharge 100` | トーテム呪文のチャージ量を設定 |
| `ResetSpellCooldowns` | `ResetSpellCooldowns` | すべての呪文クールダウンを即時リセット |
| `TakeDamage <ダメージ> <遅延秒>` | `TakeDamage 25 0` | 自身に指定ダメージを適用 |
| `Spectate` | `Spectate` | 観戦モードへ切り替え |

### 3.3 時間・天候・AI・進行制御

| コマンド | 入力例 | 説明 |
| :--- | :--- | :--- |
| `SetTOD <時刻>` | `SetTOD 12` | 現在時刻を設定（`0`〜`24`。例：`12` 正午／`0` 深夜） |
| `AdvanceDate` | `AdvanceDate` | 日数を 1 日進める |
| `SetBlizzardIntensity <強度>` | `SetBlizzardIntensity 0.8` | 暴風雪の強度を設定（`0` 停止〜`1` 最大） |
| `AIIgnoreMe <0\|1>` | `AIIgnoreMe 1` | 野生動物と食人鬼が自分を無視するように設定 |
| `ShipEscaped` | `ShipEscaped` | 船の脱出イベントを発火 |
| `AllowLobbyStart` | `AllowLobbyStart` | ロビーからの直接試合開始を許可 |
| `SetMaxPlayers <人数>` / `SetNumberOfThralls <人数>` | `SetMaxPlayers 8` | 最大プレイヤー数／傀儡人数を変更 |
| `EndMatch <0\|1>` | `EndMatch 1` | 試合決着を発火（`1` 船員勝利／`0` 傀儡勝利） |
| `DisplayMatchEndMessage` / `ShowPreGameInstructions` | `ShowPreGameInstructions` | 決着メッセージ／開始前ガイド画面を表示 |
| `SetAllowAchievements <0\|1>` | `SetAllowAchievements 1` | 実績許可フラグを切替 |

> [!WARNING]
> `UDH_CheatManager` には意図的にクライアントをクラッシュさせる `Crash` コマンドも存在するため、誤入力しないよう注意してください。

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<a id="section-4"></a>

## <img src="../../../public/icons/compass.svg" width="20" height="20" alt=""> 4. キャラクター制御・時間・`Summon` 召喚全表（船・建築・容器・アイテム・生物）

### 4.1 キャラクター・ワールド制御コマンド

| コマンド | 入力例 | 説明 |
| :--- | :--- | :--- |
| `Summon <クラス名または完全パス>` | `Summon BP_BoneClub_Pickup_C` | 照準の前方に指定 Actor を召喚（下記の召喚全表およびパス解説を参照） |
| `Slomo <倍率>` | `Slomo 1.45` | ワールドの時間速度を変更（`1` 通常、`1.45` 加速、`0.5` スロー） |
| `God` | `God` | 無敵モードの切替 |
| `Fly` / `Ghost` / `Walk` | `Fly` | 飛行／壁抜け飛行／通常歩行へ復帰 |
| `Teleport` | `Teleport` | 照準先へ瞬時移動 |
| `ChangeSize <倍率>` | `ChangeSize 2` | キャラクターの体型倍率を変更（`ChangeSize 1` で復元） |
| `DamageTarget <ダメージ>` / `DestroyTarget` | `DestroyTarget` | 照準対象へダメージ付与／**照準先の召喚オブジェクトを直接削除** |
| `PlayersOnly` / `Pause` | `PlayersOnly` | AI・物理・アニメーションを凍結／ローカルワールドを一時停止 |
| `SetName <表示名>` / `FOV <角度>` | `SetName Allen Iverson` | 現在のプレイヤー名を変更／視野角（FOV）を変更 |
| `ViewSelf` / `ViewActor <名称>` / `ViewClass <クラス名>` | `ViewSelf` | 自分の視点へ戻す／指定オブジェクトまたはクラスへ視点切替 |
| `EnableCheats` | `EnableCheats` | `CheatManager` を手動生成（通常はロビー入場時に自動有効化済み） |

> [!TIP]
> **`Summon` の短縮名 vs 完全パスの重要テクニック（`0x27761C0` 逆アセンブル確認済み）**：
> - **短縮名**（例：`Summon BP_BoneClub_Pickup_C`）：**現在のマップでメモリ上に読み込み済み**のブループリントクラスのみ召喚可能です。ロビーで事前ロードされていないアセット（廃屋、氷壁、クマ、航行可能な戦船など）は短縮名だと無反応になります。
> - **完全パス**（例：`Summon /Game/Blueprints/Ship/BP_Warship.BP_Warship_C`）：エンジンが `StaticLoadObject` を自動実行して PAK からオンデマンド読み込みを行うため、**ロビー内でも任意の船・建築・木箱・動物・アイテムを召喚できます。**
> - 巨大な船や建築物を出して邪魔になった場合は、照準を合わせて **`DestroyTarget`** を実行すれば削除できます。

### 4.2 船および船体パーツ

| 説明 | 短縮名 | 完全パス（ロビー未ロード時は `Summon ` の後にそのまま貼付） |
| :--- | :--- | :--- |
| 航行可能な戦船（完全版） | `BP_Warship_C` | `/Game/Blueprints/Ship/BP_Warship.BP_Warship_C` |
| ロビー停泊版の戦船 | `BP_Warship_Docked_C` | `/Game/Blueprints/Ship/BP_Warship_Docked.BP_Warship_Docked_C` |
| 船のボイラー | `BP_WarshipBoiler_C` | `/Game/Blueprints/Ship/BP_WarshipBoiler.BP_WarshipBoiler_C` |
| 舵輪（ヘルム） | `BP_WarshipHelm_C` | `/Game/Blueprints/Ship/BP_WarshipHelm.BP_WarshipHelm_C` |
| 船鐘（ベル） | `BP_Bell_C` | `/Game/Blueprints/Ship/BP_Bell.BP_Bell_C` |
| ボイラー圧力計 | `BP_ShipsGauge_C` | `/Game/Blueprints/Ship/BP_ShipsGauge.BP_ShipsGauge_C` |
| ボイラー排気口 | `BP_BoilerVent_C` | `/Game/Blueprints/Ship/BP_BoilerVent.BP_BoilerVent_C` |
| マスト縄梯子／見張り台縄梯子 | `BP_Rigging_C` / `BP_CrowsNestRigging_C` | `/Game/Blueprints/Ship/BP_Rigging.BP_Rigging_C` |
| 救命ボート（収納付き） | `BP_LifebOat_Storage_Empty_C` | `/Game/Blueprints/Environment/EnvironmentContianers/BP_LifebOat_Storage_Empty.BP_LifebOat_Storage_Empty_C` |
| 船体／甲板／隔壁の破損穴 | `BP_HullBreach_C` / `BP_FloorBreach_C` / `BP_WallBreach_C` | `/Game/Blueprints/Ship/BP_HullBreach.BP_HullBreach_C` |
| イギリス国旗／小型国旗 | `BP_BritishFlag_C` / `BP_BritishFlag_Small_C` | `/Game/Environment/Blueprints/Flag/BP_BritishFlag.BP_BritishFlag_C` |
| 船尾旗（01〜08） | `BP_SternFlag_01_C` 〜 `BP_SternFlag_08_C` | `/Game/Blueprints/Ship/Customization/Flags/BP_SternFlag_01.BP_SternFlag_01_C` |

### 4.3 建築物・作業台・ストーブ・焚き火・扉・地形障害物

| 説明 | 短縮名 | 完全パス |
| :--- | :--- | :--- |
| 捕鯨基地の廃屋（03〜06） | `BP_SM_DerelictBuilding_03_C` 〜 `06_C` | `/Game/Environment/Kits/WhalingStation/Blueprints/BP_SM_DerelictBuilding_03.BP_SM_DerelictBuilding_03_C` |
| 探検家のテント | `BP_ExployersTent_C` | `/Game/Environment/Placeholders/Structures/BP_ExployersTent.BP_ExployersTent_C` |
| 作業台 | `BP_WorkBench_C` | `/Game/Blueprints/Game/Crafting/BP_WorkBench.BP_WorkBench_C` |
| ストーブ（大／小／暖炉） | `BP_Stove_C` / `BP_Stove_Small_C` / `BP_Stove_Fireplace_C` | `/Game/Blueprints/Game/Crafting/BP_Stove.BP_Stove_C` |
| 焚き火 | `BP_Campfire_C` | `/Game/Blueprints/Environment/BP_Campfire.BP_Campfire_C` |
| 傀儡トーテム／ウェンディゴトーテム | `BP_Totem_C` / `BP_Totem_Wendigo_C` | `/Game/Blueprints/Game/Totems/BP_Totem.BP_Totem_C` |
| 武器庫の扉／ダイヤル錠 | `BP_ArmoryDoor_C` / `BP_ArmoryLockWheel_C` | `/Game/Environment/Blueprints/Doors/BP_ArmoryDoor.BP_ArmoryDoor_C` |
| 営倉の扉／船員室の扉／船長室の扉／雪原の木扉 | `BP_BrigDoor_C` / `BP_CrewDoor_C` / `BP_FancyDoor_C` / `BP_Door_Snow_C` | `/Game/Environment/Blueprints/Doors/BP_BrigDoor.BP_BrigDoor_C` |
| 氷壁（1〜3）／爆破可能な氷壁 | `BP_IceWall_C` / `BP_IceWall_2_C` / `BP_IceWall_3_C` / `BP_DestructibleIceWall_C` | `/Game/Environment/Blueprints/IceWall/BP_IceWall.BP_IceWall_C` |
| 流氷（大／中／小） | `BP_PackIceSheet_Large_C` / `Medium_C` / `Small_C` | `/Game/Environment/Blueprints/PackIce/BP_PackIceSheet_Large.BP_PackIceSheet_Large_C` |
| 登攀可能な岩壁 | `BP_ClimableRockFace_C` | `/Game/Blueprints/Ship/BP_ClimableRockFace.BP_ClimableRockFace_C` |

### 4.4 容器・補給箱・ソリ・家具・ロビー設備

| 説明 | 短縮名 | 完全パス |
| :--- | :--- | :--- |
| 石炭ソリ／船上石炭箱 | `BP_CoalStorage_Sled_C` / `BP_CoalStorage_Sled_V2_C` / `BP_CoalStorage_C` | `/Game/Blueprints/Environment/BP_CoalStorage_Sled.BP_CoalStorage_Sled_C` |
| 収納トランク／船長用トランク／弾薬箱 | `BP_StorageTrunk_C` / `BP_StorageTrunk_Captain_C` / `BP_StorageTrunk_Ammo_C` | `/Game/Blueprints/Environment/BP_StorageTrunk.BP_StorageTrunk_C` |
| 医療箱／バックパック箱／高品質補給箱 | `BP_StorageTrunk_Medical_C` / `BP_StorageTrunk_BackPack_C` / `BP_StorageTrunk_Supplies_High_C` | `/Game/Blueprints/Environment/EnvironmentContianers/BP_StorageTrunk_Supplies_High.BP_StorageTrunk_Supplies_High_C` |
| 上級木箱／ニトログリセリン箱 | `BP_CoveredCrate_Storage_High_C` / `BP_CoveredCrate_Storage_Nitro_C` | `/Game/Blueprints/Environment/EnvironmentContianers/BP_CoveredCrate_Storage_High.BP_CoveredCrate_Storage_High_C` |
| 破壊可能な木箱／破壊可能なソリ | `BP_Destructible_Storage_Crate_01_C` / `BP_Destructible_Storage_Sledge_01_C` | `/Game/Blueprints/Environment/BP_Destructible_Storage_Crate_01.BP_Destructible_Storage_Crate_01_C` |
| 金庫／埋蔵金庫／埋蔵ニトログリセリン／墓 | `BP_StrongBox_C` / `BP_BuriedStrongbox_C` / `BP_BuriedNitro_C` / `BP_Grave_C` | `/Game/Blueprints/Environment/StrongBox/BP_StrongBox.BP_StrongBox_C` |
| 銃器キャビネット／武器庫ガンロッカー | `BP_GunCabinet_C` / `BP_GunLocker_C` | `/Game/Blueprints/Environment/StrongBox/BP_GunCabinet.BP_GunCabinet_C` |
| 二段ベッド／船長ベッド／ハンモック／イグルー復活ベッド | `BP_Bunkbed_C` / `BP_ReviveBed_Captain_C` / `BP_ReviveBed_CrewHammock_C` / `BP_ReviveBed_Igloo_C` | `/Game/Blueprints/Environment/BP_ReviveBed_Igloo.BP_ReviveBed_Igloo_C` |
| ロビー設備（ポーカー台／海図台／魔導書／日誌／蓄音機／役職選択台） | `BP_DealerTable_C` / `BP_MapTable_C` / `BP_Grimoire_C` / `BP_Journal_C` / `BP_Phonograph_Stationary_C` / `BP_RoleSelectStation_C` | `/Game/Blueprints/Game/Lobby/BP_DealerTable.BP_DealerTable_C` |
| 装飾・シーズン小物（クリスマス装飾／カボチャ／吊りランタン／ガラス浮き球） | `BP_XMasDeco_C` / `BP_G_Pumpkins_C` / `BP_HangingLantern_C` / `BP_DestructibleGlassBuoy_C` | `/Game/Blueprints/Ship/Customization/Seasonal/BP_XMasDeco.BP_XMasDeco_C` |
| 爆発エンティティ（ニトロ／火薬／ボイラー） | `BP_Explosion_Nitro_C` / `BP_Explosion_Gunpowder_C` / `BP_Explosion_Boiler_C` | `/Game/Blueprints/Game/BP_Explosion_Nitro.BP_Explosion_Nitro_C` |

### 4.5 武器・ツール・燃料・消耗品ドロップ（`BP_*_Pickup_C`・UI 言語非依存）

> [!NOTE]
> 以下はいずれも `Summon <短縮名>` で直接召喚できます。ロビーで未ロードの場合は `/Game/Blueprints/Inventory/<サブフォルダ>/<ファイル名>.<ファイル名>_C` を指定してください（ニトログリセリンのみ `/Game/Blueprints/Environment/Nitro/BP_Nitro_Pickup.BP_Nitro_Pickup_C`）。

- **近接・遠距離武器**：
  - `BP_BoneClub_Pickup_C`（骨の棍棒、`Pickup` の綴りに注意） / `BP_BoneDagger_Pickup_C`（骨の短剣） / `BP_Sword_Pickup_C`（サーベル）
  - `BP_Flintlock_Pickup_C`（ピストル） / `BP_Flintlock_Ammo_Pickup_C`（弾薬） / `BP_Gunpowder_Pickup_C`（火薬） / `BP_GunParts_Pickup_C`（銃の部品）
  - `BP_Musket_Pickup_C`（マスケット銃） / `BP_Bow_Pickup_C`（弓） / `BP_Arrows_Pickup_C`（矢）
  - `BP_WoodAxe_Pickup_C`（木こりの斧） / `BP_IceAxe_Pickup_C`（ピッケル） / `BP_Cleaver_Pickup_C`（肉切り包丁） / `BP_Shovel_Pickup_C`（シャベル）
- **ツール・鍵・罠**：
  - `BP_Lantern_Pickup_C`（ランタン） / `BP_Spyglass_Pickup_C`（望遠鏡） / `BP_BearTrap_Pickup_C`（熊罠）
  - `BP_SkeletonKey_Pickup_C`（スケルトンキー） / `BP_CaptainsKey_Pickup_C`（船長の鍵） / `BP_Whetstone_Pickup_C`（砥石）
- **燃料・爆発物・医療品**：
  - `BP_Coal_Pickup_C`（石炭） / `BP_CoalBarrel_Pickup_C`（石炭樽） / `BP_Powderkeg_Pickup_C`（火薬樽） / `BP_Nitro_Pickup_C`（ニトログリセリン）
  - `BP_Syringe_Pickup_C`（注射器） / `BP_Laudanum_Pickup_C`（アヘンチンキ） / `BP_Poison_Pickup_C`（毒薬） / `BP_Antidote_Pickup_C`（解毒剤）
- **食料・クラフト素材**：
  - `BP_Stew_Pickup_C`（シチュー） / `BP_Tea_Pickup_C`（お茶） / `BP_Herbs_Pickup_C`（薬草）
  - `BP_CookedMeat_Pickup_C`（調理済みの肉） / `BP_AnimalMeat_Pickup_C`（生肉） / `BP_HumanMeat_Pickup_C`（人肉） / `BP_Blubber_Pickup_C`（鯨脂）
  - `BP_IronIngot_Pickup_C`（鉄インゴット） / `BP_LeadIngot_Pickup_C`（鉛インゴット） / `BP_Nails_Pickup_C`（釘） / `BP_Stick_Pickup_C`（木の枝） / `BP_Rock_Pickup_C`（石） / `BP_Sinew_Pickup_C`（腱） / `BP_WolfPelt_Pickup_C`（オオカミの毛皮）

### 4.6 生物・食人鬼・人間キャラクター・NPC

| 説明 | 短縮名 | 完全パス |
| :--- | :--- | :--- |
| ホッキョクグマ／オオカミ | `BP_Predator_Bear_C` / `BP_Predator_Wolf_C` | `/Game/Blueprints/AI/Predators/BP_Predator_Bear.BP_Predator_Bear_C` |
| ウサギ／アザラシ／ネズミ／カモメ | `BP_Prey_Rabbit_C` / `BP_Prey_Seal_C` / `BP_Prey_Rat_C` / `BP_Prey_Seagull_C` | `/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C` |
| 食人鬼（通常／這いずり／よろめき） | `BP_Cannibal_C` / `BP_Cannibal_Crawler_C` / `BP_Cannibal_Shambler_C` | `/Game/Blueprints/AI/Cannibal/BP_Cannibal.BP_Cannibal_C` |
| 人間キャラクター／囚人 | `BP_HumanCharacter_C` / `BP_PrisonerPawn_C` | `/Game/Blueprints/Player/BP_HumanCharacter.BP_HumanCharacter_C` |
| 人間 AI（船長／ハンター／海兵） | `BP_NPC_Captain_Driver_C` / `BP_NPC_Hunter_C` / `BP_NPC_Marine_C` | `/Game/Blueprints/AI/Human/BP_NPC_Marine.BP_NPC_Marine_C` |
| ロビー商人 NPC（帽子／装飾品／仮面／パイプ／船／呪文） | `BP_HatMerchant_C` / `BP_JewelryMerchant_C` / `BP_MaskMerchant_C` / `BP_PipeMerchant_C` / `BP_ShipMerchant_C` / `BP_SpellMerchant_C` | `/Game/Blueprints/Game/Lobby/Merchants/BP_ShipMerchant.BP_ShipMerchant_C` |

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<a id="section-5"></a>

## <img src="../../../public/icons/ban.svg" width="20" height="20" alt=""> 5. 原版 Shipping クライアントで空実装・削除済みのコマンド（使用不可）

以下のネット上で紹介されているコマンドや開発用コマンドは、原版 `DreadHunger-Win64-Shipping.exe` の逆アセンブル結果により、公式ビルド時点で空処理（`ret 0`）または未登録となっていることを確認済みのため、入力しても効果はありません。

- **ゲーム専用（空実装）**：`UnlockArmory`、`BearFight`、`SpawnCannibalsOnMe`、`SetIsSpiritWalking`、`SetShipHealth`、`SetStorageLimit`、`GiveQuest`、`GiveRandomQuest`、`SetTutorialChapter`、`CompleteCurrentChapter`、`RandomizeThralls`、`ShowConnectToIP`、`SetAllowAllCosmetics`、`EquipCosmetic` / `RemoveCosmetic` / `EquipShipCosmetic` / `RemoveShipCosmetic` / `ResetCosmeticUnlocks`、`LoadReplay` / `DownloadReplay` / `ConvertReplay`、`IgnoreAnyExplorersAliveCheck`、`Scumbag`、`UseCheatDetection`、`ExportMatchStats`、`ExportTitleData`、`DumpEntitlementStates`、`HasEntitlement`、`ResetAchivements`、`GetIPCountry`、`SimulateLostServerConnection`、`SimulateDifferentServerVersion`
- **エンジンコマンド（削減済み）**：`Help`（未登録）、`LogLoc`（Shipping ビルドではログ出力が削減済み。第 2 節の `ShowDebug`／`DisplayAllLocation`／`GetAllLocation` を使用してください）

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>
