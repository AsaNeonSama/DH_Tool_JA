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

<table width="100%">
<thead>
  <tr>
    <th width="26%" align="left">コマンド</th>
    <th width="26%" align="left">入力例</th>
    <th width="48%" align="left">説明</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><code>open &lt;IP:ポート&gt;</code></td>
    <td><code>open 127.0.0.1:7895</code></td>
    <td><b>指定した専用サーバーへ接続</b>（IPv4／ドメイン＋ポート対応。ロビーのホストが実行した場合は EOS セッション URI 経由で<b>ロビー全員を同時にサーバーへ移動</b>し、非ホスト・ソロ／メインメニュー再接続・試合中は従来どおり直接接続）</td>
  </tr>
  <tr>
    <td><code>open &lt;マップ名&gt;</code></td>
    <td><code>open Expanse_Persistent</code></td>
    <td><b>ローカルソロでマップを読み込む</b>（ロビーからそのままソロ探索・検証へ移行）</td>
  </tr>
  <tr>
    <td><code>disconnect</code></td>
    <td><code>disconnect</code></td>
    <td>現在のサーバー接続を切断し、メインメニュー／ロビーへ戻る</td>
  </tr>
  <tr>
    <td><code>reconnect</code></td>
    <td><code>reconnect</code></td>
    <td>直前に接続していたサーバーアドレスへ再接続する</td>
  </tr>
  <tr>
    <td><code>cancel</code></td>
    <td><code>cancel</code></td>
    <td>現在進行中の接続またはマップ遷移リクエストをキャンセルする</td>
  </tr>
  <tr>
    <td><code>RestartLevel</code></td>
    <td><code>RestartLevel</code></td>
    <td>現在のローカルマップをリセットして再読み込みする（ロビー／ソロ時有効）</td>
  </tr>
  <tr>
    <td><code>SwitchLevel &lt;URL&gt;</code></td>
    <td><code>SwitchLevel 127.0.0.1:7895</code></td>
    <td>指定サーバーまたはローカルマップへ切り替える（<code>open</code> と同等）</td>
  </tr>
  <tr>
    <td><code>LocalTravel &lt;マップ名&gt;</code></td>
    <td><code>LocalTravel MenuLobby</code></td>
    <td>ローカル環境でマップを切り替える</td>
  </tr>
  <tr>
    <td><code>quit</code> / <code>exit</code></td>
    <td><code>quit</code></td>
    <td>ゲームクライアントを即時終了する</td>
  </tr>
</tbody>
</table>

> [!TIP]
> **ロビーホストによる `open <IP:ポート>` の全員同時移動について**
>
> ロビー（`MenuLobby`）で有効な EOS セッションを持つ**ホスト**が `open <IP:ポート>`（または `travel <IP:ポート>`）を実行すると、`client_console.dll` が Dread Hunger 標準の `ConnectToIP` 経路（`UDH_OnlineSession::OnConductorStartGameComplete`）へ自動ルーティングします。これにより EOS 経由で全クルーにサーバー URI が配信され、クルーの離脱を待ってからホストも合流するため、**他のメンバーが切断されず全員一緒に専用サーバーへ入室できます**。非ホストメンバーの再接続、メインメニューからの直接接続、および `open Expanse_Persistent` などのローカルマップ切替は従来どおりそのまま実行されます。

### ローカル `open` 対応マップ名（原版 PAK `.umap` 照合済み）

<table width="100%">
<thead>
  <tr>
    <th width="34%" align="left">マップ名</th>
    <th width="66%" align="left">説明</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><code>MenuLobby</code></td>
    <td>ロビー埠頭（Dock）</td>
  </tr>
  <tr>
    <td><code>Expanse_Persistent</code></td>
    <td>広漠（The Expanse）</td>
  </tr>
  <tr>
    <td><code>Approach_Persistent</code></td>
    <td>山頂（The Approach）</td>
  </tr>
  <tr>
    <td><code>Departure_Persistent</code></td>
    <td>出航（Departure）</td>
  </tr>
  <tr>
    <td><code>TutorialMission</code></td>
    <td>チュートリアル（Tutorial）</td>
  </tr>
</tbody>
</table>

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<a id="section-2"></a>

## <img src="../../../public/icons/pin.svg" width="20" height="20" alt=""> 2. 座標表示・リアルタイムデバッグコマンド（ロビーで即有効）

<table width="100%">
<thead>
  <tr>
    <th width="28%" align="left">コマンド</th>
    <th width="26%" align="left">入力例</th>
    <th width="46%" align="left">説明</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><code>ShowDebug</code></td>
    <td><code>ShowDebug</code></td>
    <td><b>左上のリアルタイム HUD デバッグパネルを切替</b>。自身のワールド座標 <code>Location: X=... Y=... Z=...</code>、向き <code>Rotation: P=... Y=... R=...</code>、速度・移動状態を表示。再度 <code>ShowDebug</code> または <b><code>ShowDebug None</code></b> で非表示</td>
  </tr>
  <tr>
    <td><code>ShowDebug &lt;カテゴリ&gt;</code></td>
    <td><code>ShowDebug Camera</code></td>
    <td>指定デバッグ表示の切替／重ね表示：<code>Camera</code>（カメラ座標・FOV）、<code>Physics</code>（物理・速度）、<code>Input</code>（入力）、<code>Bones</code>（ボーン）、<code>Animation</code>（アニメーション）、<code>Collision</code>（コリジョン）、<code>Reset</code>（リセット）</td>
  </tr>
  <tr>
    <td><code>DisplayAllLocation &lt;クラス名&gt;</code></td>
    <td><code>DisplayAllLocation DH_HumanCharacter</code></td>
    <td><b>指定クラスの全オブジェクトのワールド XYZ 座標を画面 HUD に常時リアルタイム表示</b>。よく使うクラス：<code>DH_HumanCharacter</code>（人間キャラ）、<code>DH_Warship</code>（戦船）、<code>DH_Character</code>（人間／動物／食人鬼すべて）</td>
  </tr>
  <tr>
    <td><code>DisplayAllRotation &lt;クラス名&gt;</code></td>
    <td><code>DisplayAllRotation DH_HumanCharacter</code></td>
    <td>指定クラスの全オブジェクトの向き（回転角）を画面 HUD に常時リアルタイム表示</td>
  </tr>
  <tr>
    <td><code>DisplayAll &lt;クラス名&gt; &lt;プロパティ名&gt;</code></td>
    <td><code>DisplayAll DH_HumanCharacter CurrentHealth</code></td>
    <td>指定オブジェクトのプロパティ値を画面 HUD でリアルタイム監視（例：<code>CurrentHealth</code>、<code>Hunger</code>、<code>Warmth</code>）</td>
  </tr>
  <tr>
    <td><code>DisplayClear</code></td>
    <td><code>DisplayClear</code></td>
    <td><code>DisplayAll*</code> で有効化した常駐座標／プロパティ表示をすべて消去</td>
  </tr>
  <tr>
    <td><code>GetAllLocation &lt;クラス名&gt;</code></td>
    <td><code>GetAllLocation DH_HumanCharacter</code></td>
    <td>指定クラスの全オブジェクトの現在座標をコンソール履歴へ一括出力</td>
  </tr>
  <tr>
    <td><code>GetAllRotation &lt;クラス名&gt;</code></td>
    <td><code>GetAllRotation DH_HumanCharacter</code></td>
    <td>指定クラスの全オブジェクトの現在の向きをコンソール履歴へ一括出力</td>
  </tr>
  <tr>
    <td><code>ToggleDebugCamera</code></td>
    <td><code>ToggleDebugCamera</code></td>
    <td>フリーデバッグカメラを切替（キャラから離れて自由飛行し、カメラ座標および照準先の座標・距離・マテリアルを画面表示）。再入力で復帰</td>
  </tr>
  <tr>
    <td><code>BugItGo &lt;X&gt; &lt;Y&gt; &lt;Z&gt; &lt;Pitch&gt; &lt;Yaw&gt; &lt;Roll&gt;</code></td>
    <td><code>BugItGo 0 0 500 0 0 0</code></td>
    <td>指定したワールド座標・向きへ即座にテレポート（<code>ShowDebug</code>／<code>GetAllLocation</code> で取得した座標と併用）</td>
  </tr>
  <tr>
    <td><code>ShowHUD</code></td>
    <td><code>ShowHUD</code></td>
    <td>ゲーム内 HUD の表示／非表示を切替</td>
  </tr>
</tbody>
</table>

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

<table width="100%">
<thead>
  <tr>
    <th width="32%" align="left">コマンド</th>
    <th width="24%" align="left">入力例</th>
    <th width="44%" align="left">説明</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><code>GiveInventory &lt;アイテム表示名&gt; &lt;数量&gt;</code></td>
    <td><code>GiveInventory Coal 5</code></td>
    <td>指定アイテムをインベントリへ付与（上記の言語仕様を参照）</td>
  </tr>
  <tr>
    <td><code>GiveBackpack</code></td>
    <td><code>GiveBackpack</code></td>
    <td>バックパックを付与（インベントリ枠を拡張）</td>
  </tr>
  <tr>
    <td><code>AddFuel &lt;数量&gt; &lt;アイテム名&gt;</code></td>
    <td><code>AddFuel 5 Coal</code></td>
    <td>船のボイラーへ燃料を追加</td>
  </tr>
</tbody>
</table>

### 3.2 役職・ステータス・トーテム呪文

<table width="100%">
<thead>
  <tr>
    <th width="32%" align="left">コマンド</th>
    <th width="24%" align="left">入力例</th>
    <th width="44%" align="left">説明</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><code>SetIsThrall &lt;0|1&gt;</code></td>
    <td><code>SetIsThrall 1</code></td>
    <td>自身の傀儡（スロール）状態を切替（<code>1</code> 有効／<code>0</code> 解除）</td>
  </tr>
  <tr>
    <td><code>ForceThrall</code><br><code>ForceSurvivor</code></td>
    <td><code>ForceThrall</code></td>
    <td>自身を強制的に傀儡／生存者へ変更</td>
  </tr>
  <tr>
    <td><code>SetHunger &lt;数値&gt;</code></td>
    <td><code>SetHunger 100</code></td>
    <td>満腹度（空腹値）を設定</td>
  </tr>
  <tr>
    <td><code>SetWarmth &lt;数値&gt;</code></td>
    <td><code>SetWarmth 100</code></td>
    <td>体温を設定</td>
  </tr>
  <tr>
    <td><code>SetSanity &lt;数値&gt;</code></td>
    <td><code>SetSanity 100</code></td>
    <td>正気度を設定</td>
  </tr>
  <tr>
    <td><code>SetIsCannibal &lt;数値&gt;</code></td>
    <td><code>SetIsCannibal 1.0</code></td>
    <td>食人度を設定（<code>0</code>〜<code>1</code>）</td>
  </tr>
  <tr>
    <td><code>SetSpellCharge &lt;数値&gt;</code></td>
    <td><code>SetSpellCharge 100</code></td>
    <td>トーテム呪文のチャージ量を設定</td>
  </tr>
  <tr>
    <td><code>ResetSpellCooldowns</code></td>
    <td><code>ResetSpellCooldowns</code></td>
    <td>すべての呪文クールダウンを即時リセット</td>
  </tr>
  <tr>
    <td><code>TakeDamage &lt;ダメージ&gt; &lt;遅延秒&gt;</code></td>
    <td><code>TakeDamage 25 0</code></td>
    <td>自身に指定ダメージを適用</td>
  </tr>
  <tr>
    <td><code>Spectate</code></td>
    <td><code>Spectate</code></td>
    <td>観戦モードへ切り替え</td>
  </tr>
</tbody>
</table>

### 3.3 時間・天候・AI・進行制御

<table width="100%">
<thead>
  <tr>
    <th width="32%" align="left">コマンド</th>
    <th width="24%" align="left">入力例</th>
    <th width="44%" align="left">説明</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><code>SetTOD &lt;時刻&gt;</code></td>
    <td><code>SetTOD 12</code></td>
    <td>現在時刻を設定（<code>0</code>〜<code>24</code>。例：<code>12</code> 正午／<code>0</code> 深夜）</td>
  </tr>
  <tr>
    <td><code>AdvanceDate</code></td>
    <td><code>AdvanceDate</code></td>
    <td>日数を 1 日進める</td>
  </tr>
  <tr>
    <td><code>SetBlizzardIntensity &lt;強度&gt;</code></td>
    <td><code>SetBlizzardIntensity 0.8</code></td>
    <td>暴風雪の強度を設定（<code>0</code> 停止〜<code>1</code> 最大）</td>
  </tr>
  <tr>
    <td><code>AIIgnoreMe &lt;0|1&gt;</code></td>
    <td><code>AIIgnoreMe 1</code></td>
    <td>野生動物と食人鬼が自分を無視するように設定</td>
  </tr>
  <tr>
    <td><code>ShipEscaped</code></td>
    <td><code>ShipEscaped</code></td>
    <td>船の脱出イベントを発火</td>
  </tr>
  <tr>
    <td><code>AllowLobbyStart</code></td>
    <td><code>AllowLobbyStart</code></td>
    <td>ロビーからの直接試合開始を許可</td>
  </tr>
  <tr>
    <td><code>SetMaxPlayers &lt;人数&gt;</code><br><code>SetNumberOfThralls &lt;人数&gt;</code></td>
    <td><code>SetMaxPlayers 8</code></td>
    <td>最大プレイヤー数／傀儡人数を変更</td>
  </tr>
  <tr>
    <td><code>EndMatch &lt;0|1&gt;</code></td>
    <td><code>EndMatch 1</code></td>
    <td>試合決着を発火（<code>1</code> 船員勝利／<code>0</code> 傀儡勝利）</td>
  </tr>
  <tr>
    <td><code>DisplayMatchEndMessage</code><br><code>ShowPreGameInstructions</code></td>
    <td><code>ShowPreGameInstructions</code></td>
    <td>決着メッセージ／開始前ガイド画面を表示</td>
  </tr>
  <tr>
    <td><code>SetAllowAchievements &lt;0|1&gt;</code></td>
    <td><code>SetAllowAchievements 1</code></td>
    <td>実績許可フラグを切替</td>
  </tr>
</tbody>
</table>

> [!WARNING]
> `UDH_CheatManager` には意図的にクライアントをクラッシュさせる `Crash` コマンドも存在するため、誤入力しないよう注意してください。

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<a id="section-4"></a>

## <img src="../../../public/icons/compass.svg" width="20" height="20" alt=""> 4. キャラクター制御・時間・`Summon` 召喚全表（船・建築・容器・アイテム・生物）

### 4.1 キャラクター・ワールド制御コマンド

<table width="100%">
<thead>
  <tr>
    <th width="30%" align="left">コマンド</th>
    <th width="26%" align="left">入力例</th>
    <th width="44%" align="left">説明</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><code>Summon &lt;クラス名または完全パス&gt;</code></td>
    <td><code>Summon BP_BoneClub_Pickup_C</code></td>
    <td>照準の前方に指定 Actor を召喚（下記の召喚全表およびパス解説を参照）</td>
  </tr>
  <tr>
    <td><code>Slomo &lt;倍率&gt;</code></td>
    <td><code>Slomo 1.45</code></td>
    <td>ワールドの時間速度を変更（<code>1</code> 通常、<code>1.45</code> 加速、<code>0.5</code> スロー）</td>
  </tr>
  <tr>
    <td><code>God</code></td>
    <td><code>God</code></td>
    <td>無敵モードの切替</td>
  </tr>
  <tr>
    <td><code>Fly</code> / <code>Ghost</code> / <code>Walk</code></td>
    <td><code>Fly</code></td>
    <td>飛行／壁抜け飛行／通常歩行へ復帰</td>
  </tr>
  <tr>
    <td><code>Teleport</code></td>
    <td><code>Teleport</code></td>
    <td>照準先へ瞬時移動</td>
  </tr>
  <tr>
    <td><code>ChangeSize &lt;倍率&gt;</code></td>
    <td><code>ChangeSize 2</code></td>
    <td>キャラクターの体型倍率を変更（<code>ChangeSize 1</code> で復元）</td>
  </tr>
  <tr>
    <td><code>DamageTarget &lt;ダメージ&gt;</code><br><code>DestroyTarget</code></td>
    <td><code>DestroyTarget</code></td>
    <td>照準対象へダメージ付与／<b>照準先の召喚オブジェクトを直接削除</b></td>
  </tr>
  <tr>
    <td><code>PlayersOnly</code> / <code>Pause</code></td>
    <td><code>PlayersOnly</code></td>
    <td>AI・物理・アニメーションを凍結／ローカルワールドを一時停止</td>
  </tr>
  <tr>
    <td><code>SetName &lt;表示名&gt;</code><br><code>FOV &lt;角度&gt;</code></td>
    <td><code>SetName Allen Iverson</code></td>
    <td>現在のプレイヤー名を変更／視野角（FOV）を変更</td>
  </tr>
  <tr>
    <td><code>ViewSelf</code><br><code>ViewActor &lt;名称&gt;</code><br><code>ViewClass &lt;クラス名&gt;</code></td>
    <td><code>ViewSelf</code></td>
    <td>自分の視点へ戻す／指定オブジェクトまたはクラスへ視点切替</td>
  </tr>
  <tr>
    <td><code>EnableCheats</code></td>
    <td><code>EnableCheats</code></td>
    <td><code>CheatManager</code> を手動生成（通常はロビー入場時に自動有効化済み）</td>
  </tr>
</tbody>
</table>

> [!TIP]
> **`Summon` の短縮名 vs 完全パスの重要テクニック（`0x27761C0` 逆アセンブル確認済み）**：
> - **短縮名**（例：`Summon BP_BoneClub_Pickup_C`）：**現在のマップでメモリ上に読み込み済み**のブループリントクラスのみ召喚可能です。ロビーで事前ロードされていないアセット（廃屋、氷壁、クマ、航行可能な戦船など）は短縮名だと無反応になります。
> - **完全パス**（例：`Summon /Game/Blueprints/Ship/BP_Warship.BP_Warship_C`）：エンジンが `StaticLoadObject` を自動実行して PAK からオンデマンド読み込みを行うため、**ロビー内でも任意の船・建築・木箱・動物・アイテムを召喚できます。**
> - 巨大な船や建築物を出して邪魔になった場合は、照準を合わせて **`DestroyTarget`** を実行すれば削除できます。

### 4.2 船および船体パーツ

<sub>ロビー未ロード時は各項目下段の「完全パス」を <code>Summon </code> の後にそのまま貼り付けてください。</sub>

<table width="100%">
<thead>
  <tr>
    <th width="42%" align="left">説明</th>
    <th width="58%" align="left">短縮名</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><b>航行可能な戦船（完全版）</b></td>
    <td><code>BP_Warship_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_Warship.BP_Warship_C</code></sub></td>
  </tr>
  <tr>
    <td><b>ロビー停泊版の戦船</b></td>
    <td><code>BP_Warship_Docked_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_Warship_Docked.BP_Warship_Docked_C</code></sub></td>
  </tr>
  <tr>
    <td><b>船のボイラー</b></td>
    <td><code>BP_WarshipBoiler_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_WarshipBoiler.BP_WarshipBoiler_C</code></sub></td>
  </tr>
  <tr>
    <td><b>舵輪（ヘルム）</b></td>
    <td><code>BP_WarshipHelm_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_WarshipHelm.BP_WarshipHelm_C</code></sub></td>
  </tr>
  <tr>
    <td><b>船鐘（ベル）</b></td>
    <td><code>BP_Bell_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_Bell.BP_Bell_C</code></sub></td>
  </tr>
  <tr>
    <td><b>ボイラー圧力計</b></td>
    <td><code>BP_ShipsGauge_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_ShipsGauge.BP_ShipsGauge_C</code></sub></td>
  </tr>
  <tr>
    <td><b>ボイラー排気口</b></td>
    <td><code>BP_BoilerVent_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_BoilerVent.BP_BoilerVent_C</code></sub></td>
  </tr>
  <tr>
    <td><b>マスト縄梯子／見張り台縄梯子</b></td>
    <td><code>BP_Rigging_C</code> / <code>BP_CrowsNestRigging_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_Rigging.BP_Rigging_C</code></sub></td>
  </tr>
  <tr>
    <td><b>救命ボート（収納付き）</b></td>
    <td><code>BP_LifebOat_Storage_Empty_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/EnvironmentContianers/BP_LifebOat_Storage_Empty.BP_LifebOat_Storage_Empty_C</code></sub></td>
  </tr>
  <tr>
    <td><b>船体／甲板／隔壁の破損穴</b></td>
    <td><code>BP_HullBreach_C</code> / <code>BP_FloorBreach_C</code> / <code>BP_WallBreach_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_HullBreach.BP_HullBreach_C</code></sub></td>
  </tr>
  <tr>
    <td><b>イギリス国旗／小型国旗</b></td>
    <td><code>BP_BritishFlag_C</code> / <code>BP_BritishFlag_Small_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Environment/Blueprints/Flag/BP_BritishFlag.BP_BritishFlag_C</code></sub></td>
  </tr>
  <tr>
    <td><b>船尾旗（01〜08）</b></td>
    <td><code>BP_SternFlag_01_C</code> 〜 <code>BP_SternFlag_08_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/Customization/Flags/BP_SternFlag_01.BP_SternFlag_01_C</code></sub></td>
  </tr>
</tbody>
</table>

### 4.3 建築物・作業台・ストーブ・焚き火・扉・地形障害物

<table width="100%">
<thead>
  <tr>
    <th width="42%" align="left">説明</th>
    <th width="58%" align="left">短縮名</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><b>捕鯨基地の廃屋（03〜06）</b></td>
    <td><code>BP_SM_DerelictBuilding_03_C</code> 〜 <code>06_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Environment/Kits/WhalingStation/Blueprints/BP_SM_DerelictBuilding_03.BP_SM_DerelictBuilding_03_C</code></sub></td>
  </tr>
  <tr>
    <td><b>探検家のテント</b></td>
    <td><code>BP_ExployersTent_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Environment/Placeholders/Structures/BP_ExployersTent.BP_ExployersTent_C</code></sub></td>
  </tr>
  <tr>
    <td><b>作業台</b></td>
    <td><code>BP_WorkBench_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Game/Crafting/BP_WorkBench.BP_WorkBench_C</code></sub></td>
  </tr>
  <tr>
    <td><b>ストーブ（大／小／暖炉）</b></td>
    <td><code>BP_Stove_C</code> / <code>BP_Stove_Small_C</code> / <code>BP_Stove_Fireplace_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Game/Crafting/BP_Stove.BP_Stove_C</code></sub></td>
  </tr>
  <tr>
    <td><b>焚き火</b></td>
    <td><code>BP_Campfire_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/BP_Campfire.BP_Campfire_C</code></sub></td>
  </tr>
  <tr>
    <td><b>傀儡トーテム／ウェンディゴトーテム</b></td>
    <td><code>BP_Totem_C</code> / <code>BP_Totem_Wendigo_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Game/Totems/BP_Totem.BP_Totem_C</code></sub></td>
  </tr>
  <tr>
    <td><b>武器庫の扉／ダイヤル錠</b></td>
    <td><code>BP_ArmoryDoor_C</code> / <code>BP_ArmoryLockWheel_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Environment/Blueprints/Doors/BP_ArmoryDoor.BP_ArmoryDoor_C</code></sub></td>
  </tr>
  <tr>
    <td><b>営倉の扉／船員室の扉／船長室の扉／雪原の木扉</b></td>
    <td><code>BP_BrigDoor_C</code> / <code>BP_CrewDoor_C</code><br><code>BP_FancyDoor_C</code> / <code>BP_Door_Snow_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Environment/Blueprints/Doors/BP_BrigDoor.BP_BrigDoor_C</code></sub></td>
  </tr>
  <tr>
    <td><b>氷壁（1〜3）／爆破可能な氷壁</b></td>
    <td><code>BP_IceWall_C</code> / <code>BP_IceWall_2_C</code> / <code>BP_IceWall_3_C</code><br><code>BP_DestructibleIceWall_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Environment/Blueprints/IceWall/BP_IceWall.BP_IceWall_C</code></sub></td>
  </tr>
  <tr>
    <td><b>流氷（大／中／小）</b></td>
    <td><code>BP_PackIceSheet_Large_C</code> / <code>Medium_C</code> / <code>Small_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Environment/Blueprints/PackIce/BP_PackIceSheet_Large.BP_PackIceSheet_Large_C</code></sub></td>
  </tr>
  <tr>
    <td><b>登攀可能な岩壁</b></td>
    <td><code>BP_ClimableRockFace_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/BP_ClimableRockFace.BP_ClimableRockFace_C</code></sub></td>
  </tr>
</tbody>
</table>

### 4.4 容器・補給箱・ソリ・家具・ロビー設備

<table width="100%">
<thead>
  <tr>
    <th width="42%" align="left">説明</th>
    <th width="58%" align="left">短縮名</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><b>石炭ソリ／船上石炭箱</b></td>
    <td><code>BP_CoalStorage_Sled_C</code> / <code>BP_CoalStorage_Sled_V2_C</code><br><code>BP_CoalStorage_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/BP_CoalStorage_Sled.BP_CoalStorage_Sled_C</code></sub></td>
  </tr>
  <tr>
    <td><b>収納トランク／船長用トランク／弾薬箱</b></td>
    <td><code>BP_StorageTrunk_C</code> / <code>BP_StorageTrunk_Captain_C</code><br><code>BP_StorageTrunk_Ammo_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/BP_StorageTrunk.BP_StorageTrunk_C</code></sub></td>
  </tr>
  <tr>
    <td><b>医療箱／バックパック箱／高品質補給箱</b></td>
    <td><code>BP_StorageTrunk_Medical_C</code> / <code>BP_StorageTrunk_BackPack_C</code><br><code>BP_StorageTrunk_Supplies_High_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/EnvironmentContianers/BP_StorageTrunk_Supplies_High.BP_StorageTrunk_Supplies_High_C</code></sub></td>
  </tr>
  <tr>
    <td><b>上級木箱／ニトログリセリン箱</b></td>
    <td><code>BP_CoveredCrate_Storage_High_C</code><br><code>BP_CoveredCrate_Storage_Nitro_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/EnvironmentContianers/BP_CoveredCrate_Storage_High.BP_CoveredCrate_Storage_High_C</code></sub></td>
  </tr>
  <tr>
    <td><b>破壊可能な木箱／破壊可能なソリ</b></td>
    <td><code>BP_Destructible_Storage_Crate_01_C</code><br><code>BP_Destructible_Storage_Sledge_01_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/BP_Destructible_Storage_Crate_01.BP_Destructible_Storage_Crate_01_C</code></sub></td>
  </tr>
  <tr>
    <td><b>金庫／埋蔵金庫／埋蔵ニトログリセリン／墓</b></td>
    <td><code>BP_StrongBox_C</code> / <code>BP_BuriedStrongbox_C</code><br><code>BP_BuriedNitro_C</code> / <code>BP_Grave_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/StrongBox/BP_StrongBox.BP_StrongBox_C</code></sub></td>
  </tr>
  <tr>
    <td><b>銃器キャビネット／武器庫ガンロッカー</b></td>
    <td><code>BP_GunCabinet_C</code> / <code>BP_GunLocker_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/StrongBox/BP_GunCabinet.BP_GunCabinet_C</code></sub></td>
  </tr>
  <tr>
    <td><b>二段ベッド／船長ベッド／ハンモック／イグルー復活ベッド</b></td>
    <td><code>BP_Bunkbed_C</code> / <code>BP_ReviveBed_Captain_C</code><br><code>BP_ReviveBed_CrewHammock_C</code> / <code>BP_ReviveBed_Igloo_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Environment/BP_ReviveBed_Igloo.BP_ReviveBed_Igloo_C</code></sub></td>
  </tr>
  <tr>
    <td><b>ロビー設備</b><br><sub>ポーカー台／海図台／魔導書／日誌／蓄音機／役職選択台</sub></td>
    <td><code>BP_DealerTable_C</code> / <code>BP_MapTable_C</code> / <code>BP_Grimoire_C</code><br><code>BP_Journal_C</code> / <code>BP_Phonograph_Stationary_C</code> / <code>BP_RoleSelectStation_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Game/Lobby/BP_DealerTable.BP_DealerTable_C</code></sub></td>
  </tr>
  <tr>
    <td><b>装飾・シーズン小物</b><br><sub>クリスマス装飾／カボチャ／吊りランタン／ガラス浮き球</sub></td>
    <td><code>BP_XMasDeco_C</code> / <code>BP_G_Pumpkins_C</code><br><code>BP_HangingLantern_C</code> / <code>BP_DestructibleGlassBuoy_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Ship/Customization/Seasonal/BP_XMasDeco.BP_XMasDeco_C</code></sub></td>
  </tr>
  <tr>
    <td><b>爆発エンティティ（ニトロ／火薬／ボイラー）</b></td>
    <td><code>BP_Explosion_Nitro_C</code> / <code>BP_Explosion_Gunpowder_C</code><br><code>BP_Explosion_Boiler_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Game/BP_Explosion_Nitro.BP_Explosion_Nitro_C</code></sub></td>
  </tr>
</tbody>
</table>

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

<table width="100%">
<thead>
  <tr>
    <th width="42%" align="left">説明</th>
    <th width="58%" align="left">短縮名</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><b>ホッキョクグマ／オオカミ</b></td>
    <td><code>BP_Predator_Bear_C</code> / <code>BP_Predator_Wolf_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/AI/Predators/BP_Predator_Bear.BP_Predator_Bear_C</code></sub></td>
  </tr>
  <tr>
    <td><b>ウサギ／アザラシ／ネズミ／カモメ</b></td>
    <td><code>BP_Prey_Rabbit_C</code> / <code>BP_Prey_Seal_C</code><br><code>BP_Prey_Rat_C</code> / <code>BP_Prey_Seagull_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C</code></sub></td>
  </tr>
  <tr>
    <td><b>食人鬼（通常／這いずり／よろめき）</b></td>
    <td><code>BP_Cannibal_C</code> / <code>BP_Cannibal_Crawler_C</code><br><code>BP_Cannibal_Shambler_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/AI/Cannibal/BP_Cannibal.BP_Cannibal_C</code></sub></td>
  </tr>
  <tr>
    <td><b>人間キャラクター／囚人</b></td>
    <td><code>BP_HumanCharacter_C</code> / <code>BP_PrisonerPawn_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Player/BP_HumanCharacter.BP_HumanCharacter_C</code></sub></td>
  </tr>
  <tr>
    <td><b>人間 AI（船長／ハンター／海兵）</b></td>
    <td><code>BP_NPC_Captain_Driver_C</code> / <code>BP_NPC_Hunter_C</code><br><code>BP_NPC_Marine_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/AI/Human/BP_NPC_Marine.BP_NPC_Marine_C</code></sub></td>
  </tr>
  <tr>
    <td><b>ロビー商人 NPC</b><br><sub>帽子／装飾品／仮面／パイプ／船／呪文</sub></td>
    <td><code>BP_HatMerchant_C</code> / <code>BP_JewelryMerchant_C</code> / <code>BP_MaskMerchant_C</code><br><code>BP_PipeMerchant_C</code> / <code>BP_ShipMerchant_C</code> / <code>BP_SpellMerchant_C</code></td>
  </tr>
  <tr>
    <td colspan="2"><sub>完全パス：<code>/Game/Blueprints/Game/Lobby/Merchants/BP_ShipMerchant.BP_ShipMerchant_C</code></sub></td>
  </tr>
</tbody>
</table>

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>

---

<a id="section-5"></a>

## <img src="../../../public/icons/ban.svg" width="20" height="20" alt=""> 5. 原版 Shipping クライアントで空実装・削除済みのコマンド（使用不可）

以下のネット上で紹介されているコマンドや開発用コマンドは、原版 `DreadHunger-Win64-Shipping.exe` の逆アセンブル結果により、公式ビルド時点で空処理（`ret 0`）または未登録となっていることを確認済みのため、入力しても効果はありません。

- **ゲーム専用（空実装）**：`UnlockArmory`、`BearFight`、`SpawnCannibalsOnMe`、`SetIsSpiritWalking`、`SetShipHealth`、`SetStorageLimit`、`GiveQuest`、`GiveRandomQuest`、`SetTutorialChapter`、`CompleteCurrentChapter`、`RandomizeThralls`、`ShowConnectToIP`、`SetAllowAllCosmetics`、`EquipCosmetic` / `RemoveCosmetic` / `EquipShipCosmetic` / `RemoveShipCosmetic` / `ResetCosmeticUnlocks`、`LoadReplay` / `DownloadReplay` / `ConvertReplay`、`IgnoreAnyExplorersAliveCheck`、`Scumbag`、`UseCheatDetection`、`ExportMatchStats`、`ExportTitleData`、`DumpEntitlementStates`、`HasEntitlement`、`ResetAchivements`、`GetIPCountry`、`SimulateLostServerConnection`、`SimulateDifferentServerVersion`
- **エンジンコマンド（削減済み）**：`Help`（未登録）、`LogLoc`（Shipping ビルドではログ出力が削減済み。第 2 節の `ShowDebug`／`DisplayAllLocation`／`GetAllLocation` を使用してください）

<p align="right"><sub><a href="#commands-top"><img src="../../../public/icons/arrow-up.svg" width="13" height="13" alt=""> トップへ戻る</a></sub></p>
