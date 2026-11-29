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
    <td><nobr><code>open &lt;IP:ポート&gt;</code></nobr></td>
    <td><nobr><code>open 127.0.0.1:7895</code></nobr></td>
    <td><b>指定した専用サーバーへ直接接続</b>（IPv4／ドメイン＋ポート対応）</td>
  </tr>
  <tr>
    <td><nobr><code>open &lt;マップ名&gt;</code></nobr></td>
    <td><nobr><code>open Expanse_Persistent</code></nobr></td>
    <td><b>ローカルソロでマップを読み込む</b>（ロビーからそのままソロ探索・検証へ移行）</td>
  </tr>
  <tr>
    <td><nobr><code>disconnect</code></nobr></td>
    <td><nobr><code>disconnect</code></nobr></td>
    <td>現在のサーバー接続を切断し、メインメニュー／ロビーへ戻る</td>
  </tr>
  <tr>
    <td><nobr><code>reconnect</code></nobr></td>
    <td><nobr><code>reconnect</code></nobr></td>
    <td>直前に接続していたサーバーアドレスへ再接続する</td>
  </tr>
  <tr>
    <td><nobr><code>cancel</code></nobr></td>
    <td><nobr><code>cancel</code></nobr></td>
    <td>現在進行中の接続またはマップ遷移リクエストをキャンセルする</td>
  </tr>
  <tr>
    <td><nobr><code>RestartLevel</code></nobr></td>
    <td><nobr><code>RestartLevel</code></nobr></td>
    <td>現在のローカルマップをリセットして再読み込みする（ロビー／ソロ時有効）</td>
  </tr>
  <tr>
    <td><nobr><code>SwitchLevel &lt;URL&gt;</code></nobr></td>
    <td><nobr><code>SwitchLevel 127.0.0.1:7895</code></nobr></td>
    <td>指定サーバーまたはローカルマップへ切り替える（<code>open</code> と同等）</td>
  </tr>
  <tr>
    <td><nobr><code>LocalTravel &lt;マップ名&gt;</code></nobr></td>
    <td><nobr><code>LocalTravel MenuLobby</code></nobr></td>
    <td>ローカル環境でマップを切り替える</td>
  </tr>
  <tr>
    <td><nobr><code>quit</code> / <code>exit</code></nobr></td>
    <td><nobr><code>quit</code></nobr></td>
    <td>ゲームクライアントを即時終了する</td>
  </tr>
</tbody>
</table>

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
    <td><nobr><code>MenuLobby</code></nobr></td>
    <td>ロビー埠頭（Dock）</td>
  </tr>
  <tr>
    <td><nobr><code>Expanse_Persistent</code></nobr></td>
    <td>広漠（The Expanse）</td>
  </tr>
  <tr>
    <td><nobr><code>Approach_Persistent</code></nobr></td>
    <td>山頂（The Approach）</td>
  </tr>
  <tr>
    <td><nobr><code>Departure_Persistent</code></nobr></td>
    <td>出航（Departure）</td>
  </tr>
  <tr>
    <td><nobr><code>TutorialMission</code></nobr></td>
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
    <td><nobr><code>ShowDebug</code></nobr></td>
    <td><nobr><code>ShowDebug</code></nobr></td>
    <td><b>左上のリアルタイム HUD デバッグパネルを切替</b>。自身のワールド座標 <code>Location: X=... Y=... Z=...</code>、向き <code>Rotation: P=... Y=... R=...</code>、速度・移動状態を表示。再度 <code>ShowDebug</code> または <b><code>ShowDebug None</code></b> で非表示</td>
  </tr>
  <tr>
    <td><nobr><code>ShowDebug &lt;カテゴリ&gt;</code></nobr></td>
    <td><nobr><code>ShowDebug Camera</code></nobr></td>
    <td>指定デバッグ表示の切替／重ね表示：<code>Camera</code>（カメラ座標・FOV）、<code>Physics</code>（物理・速度）、<code>Input</code>（入力）、<code>Bones</code>（ボーン）、<code>Animation</code>（アニメーション）、<code>Collision</code>（コリジョン）、<code>Reset</code>（リセット）</td>
  </tr>
  <tr>
    <td><nobr><code>DisplayAllLocation &lt;クラス名&gt;</code></nobr></td>
    <td><code>DisplayAllLocation DH_HumanCharacter</code></td>
    <td><b>指定クラスの全オブジェクトのワールド XYZ 座標を画面 HUD に常時リアルタイム表示</b>。よく使うクラス：<code>DH_HumanCharacter</code>（人間キャラ）、<code>DH_Warship</code>（戦船）、<code>DH_Character</code>（人間／動物／食人鬼すべて）</td>
  </tr>
  <tr>
    <td><nobr><code>DisplayAllRotation &lt;クラス名&gt;</code></nobr></td>
    <td><code>DisplayAllRotation DH_HumanCharacter</code></td>
    <td>指定クラスの全オブジェクトの向き（回転角）を画面 HUD に常時リアルタイム表示</td>
  </tr>
  <tr>
    <td><code>DisplayAll &lt;クラス名&gt; &lt;プロパティ名&gt;</code></td>
    <td><code>DisplayAll DH_HumanCharacter CurrentHealth</code></td>
    <td>指定オブジェクトのプロパティ値を画面 HUD でリアルタイム監視（例：<code>CurrentHealth</code>、<code>Hunger</code>、<code>Warmth</code>）</td>
  </tr>
  <tr>
    <td><nobr><code>DisplayClear</code></nobr></td>
    <td><nobr><code>DisplayClear</code></nobr></td>
    <td><code>DisplayAll*</code> で有効化した常駐座標／プロパティ表示をすべて消去</td>
  </tr>
  <tr>
    <td><nobr><code>GetAllLocation &lt;クラス名&gt;</code></nobr></td>
    <td><code>GetAllLocation DH_HumanCharacter</code></td>
    <td>指定クラスの全オブジェクトの現在座標をコンソール履歴へ一括出力</td>
  </tr>
  <tr>
    <td><nobr><code>GetAllRotation &lt;クラス名&gt;</code></nobr></td>
    <td><code>GetAllRotation DH_HumanCharacter</code></td>
    <td>指定クラスの全オブジェクトの現在の向きをコンソール履歴へ一括出力</td>
  </tr>
  <tr>
    <td><nobr><code>ToggleDebugCamera</code></nobr></td>
    <td><nobr><code>ToggleDebugCamera</code></nobr></td>
    <td>フリーデバッグカメラを切替（キャラから離れて自由飛行し、カメラ座標および照準先の座標・距離・マテリアルを画面表示）。再入力で復帰</td>
  </tr>
  <tr>
    <td><code>BugItGo &lt;X&gt; &lt;Y&gt; &lt;Z&gt; &lt;Pitch&gt; &lt;Yaw&gt; &lt;Roll&gt;</code></td>
    <td><nobr><code>BugItGo 0 0 500 0 0 0</code></nobr></td>
    <td>指定したワールド座標・向きへ即座にテレポート（<code>ShowDebug</code>／<code>GetAllLocation</code> で取得した座標と併用）</td>
  </tr>
  <tr>
    <td><nobr><code>ShowHUD</code></nobr></td>
    <td><nobr><code>ShowHUD</code></nobr></td>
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
    <td><nobr><code>GiveInventory Coal 5</code></nobr></td>
    <td>指定アイテムをインベントリへ付与（上記の言語仕様を参照）</td>
  </tr>
  <tr>
    <td><nobr><code>GiveBackpack</code></nobr></td>
    <td><nobr><code>GiveBackpack</code></nobr></td>
    <td>バックパックを付与（インベントリ枠を拡張）</td>
  </tr>
  <tr>
    <td><code>AddFuel &lt;数量&gt; &lt;アイテム名&gt;</code></td>
    <td><nobr><code>AddFuel 5 Coal</code></nobr></td>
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
    <td><nobr><code>SetIsThrall &lt;0|1&gt;</code></nobr></td>
    <td><nobr><code>SetIsThrall 1</code></nobr></td>
    <td>自身の傀儡（スロール）状態を切替（<code>1</code> 有効／<code>0</code> 解除）</td>
  </tr>
  <tr>
    <td><nobr><code>ForceThrall</code></nobr><br><nobr><code>ForceSurvivor</code></nobr></td>
    <td><nobr><code>ForceThrall</code></nobr></td>
    <td>自身を強制的に傀儡／生存者へ変更</td>
  </tr>
  <tr>
    <td><nobr><code>SetHunger &lt;数値&gt;</code></nobr></td>
    <td><nobr><code>SetHunger 100</code></nobr></td>
    <td>満腹度（空腹値）を設定</td>
  </tr>
  <tr>
    <td><nobr><code>SetWarmth &lt;数値&gt;</code></nobr></td>
    <td><nobr><code>SetWarmth 100</code></nobr></td>
    <td>体温を設定</td>
  </tr>
  <tr>
    <td><nobr><code>SetSanity &lt;数値&gt;</code></nobr></td>
    <td><nobr><code>SetSanity 100</code></nobr></td>
    <td>正気度を設定</td>
  </tr>
  <tr>
    <td><nobr><code>SetIsCannibal &lt;数値&gt;</code></nobr></td>
    <td><nobr><code>SetIsCannibal 1.0</code></nobr></td>
    <td>食人度を設定（<code>0</code>〜<code>1</code>）</td>
  </tr>
  <tr>
    <td><nobr><code>SetSpellCharge &lt;数値&gt;</code></nobr></td>
    <td><nobr><code>SetSpellCharge 100</code></nobr></td>
    <td>トーテム呪文のチャージ量を設定</td>
  </tr>
  <tr>
    <td><nobr><code>ResetSpellCooldowns</code></nobr></td>
    <td><nobr><code>ResetSpellCooldowns</code></nobr></td>
    <td>すべての呪文クールダウンを即時リセット</td>
  </tr>
  <tr>
    <td><code>TakeDamage &lt;ダメージ&gt; &lt;遅延秒&gt;</code></td>
    <td><nobr><code>TakeDamage 25 0</code></nobr></td>
    <td>自身に指定ダメージを適用</td>
  </tr>
  <tr>
    <td><nobr><code>Spectate</code></nobr></td>
    <td><nobr><code>Spectate</code></nobr></td>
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
    <td><nobr><code>SetTOD &lt;時刻&gt;</code></nobr></td>
    <td><nobr><code>SetTOD 12</code></nobr></td>
    <td>現在時刻を設定（<code>0</code>〜<code>24</code>。例：<code>12</code> 正午／<code>0</code> 深夜）</td>
  </tr>
  <tr>
    <td><nobr><code>AdvanceDate</code></nobr></td>
    <td><nobr><code>AdvanceDate</code></nobr></td>
    <td>日数を 1 日進める</td>
  </tr>
  <tr>
    <td><nobr><code>SetBlizzardIntensity &lt;強度&gt;</code></nobr></td>
    <td><nobr><code>SetBlizzardIntensity 0.8</code></nobr></td>
    <td>暴風雪の強度を設定（<code>0</code> 停止〜<code>1</code> 最大）</td>
  </tr>
  <tr>
    <td><nobr><code>AIIgnoreMe &lt;0|1&gt;</code></nobr></td>
    <td><nobr><code>AIIgnoreMe 1</code></nobr></td>
    <td>野生動物と食人鬼が自分を無視するように設定</td>
  </tr>
  <tr>
    <td><nobr><code>ShipEscaped</code></nobr></td>
    <td><nobr><code>ShipEscaped</code></nobr></td>
    <td>船の脱出イベントを発火</td>
  </tr>
  <tr>
    <td><nobr><code>AllowLobbyStart</code></nobr></td>
    <td><nobr><code>AllowLobbyStart</code></nobr></td>
    <td>ロビーからの直接試合開始を許可</td>
  </tr>
  <tr>
    <td><nobr><code>SetMaxPlayers &lt;人数&gt;</code></nobr><br><nobr><code>SetNumberOfThralls &lt;人数&gt;</code></nobr></td>
    <td><nobr><code>SetMaxPlayers 8</code></nobr></td>
    <td>最大プレイヤー数／傀儡人数を変更</td>
  </tr>
  <tr>
    <td><nobr><code>EndMatch &lt;0|1&gt;</code></nobr></td>
    <td><nobr><code>EndMatch 1</code></nobr></td>
    <td>試合決着を発火（<code>1</code> 船員勝利／<code>0</code> 傀儡勝利）</td>
  </tr>
  <tr>
    <td><nobr><code>DisplayMatchEndMessage</code></nobr><br><nobr><code>ShowPreGameInstructions</code></nobr></td>
    <td><nobr><code>ShowPreGameInstructions</code></nobr></td>
    <td>決着メッセージ／開始前ガイド画面を表示</td>
  </tr>
  <tr>
    <td><nobr><code>SetAllowAchievements &lt;0|1&gt;</code></nobr></td>
    <td><nobr><code>SetAllowAchievements 1</code></nobr></td>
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
    <td><nobr><code>Slomo &lt;倍率&gt;</code></nobr></td>
    <td><nobr><code>Slomo 1.45</code></nobr></td>
    <td>ワールドの時間速度を変更（<code>1</code> 通常、<code>1.45</code> 加速、<code>0.5</code> スロー）</td>
  </tr>
  <tr>
    <td><nobr><code>God</code></nobr></td>
    <td><nobr><code>God</code></nobr></td>
    <td>無敵モードの切替</td>
  </tr>
  <tr>
    <td><nobr><code>Fly</code> / <code>Ghost</code> / <code>Walk</code></nobr></td>
    <td><nobr><code>Fly</code></nobr></td>
    <td>飛行／壁抜け飛行／通常歩行へ復帰</td>
  </tr>
  <tr>
    <td><nobr><code>Teleport</code></nobr></td>
    <td><nobr><code>Teleport</code></nobr></td>
    <td>照準先へ瞬時移動</td>
  </tr>
  <tr>
    <td><nobr><code>ChangeSize &lt;倍率&gt;</code></nobr></td>
    <td><nobr><code>ChangeSize 2</code></nobr></td>
    <td>キャラクターの体型倍率を変更（<code>ChangeSize 1</code> で復元）</td>
  </tr>
  <tr>
    <td><nobr><code>DamageTarget &lt;ダメージ&gt;</code></nobr><br><nobr><code>DestroyTarget</code></nobr></td>
    <td><nobr><code>DestroyTarget</code></nobr></td>
    <td>照準対象へダメージ付与／<b>照準先の召喚オブジェクトを直接削除</b></td>
  </tr>
  <tr>
    <td><nobr><code>PlayersOnly</code> / <code>Pause</code></nobr></td>
    <td><nobr><code>PlayersOnly</code></nobr></td>
    <td>AI・物理・アニメーションを凍結／ローカルワールドを一時停止</td>
  </tr>
  <tr>
    <td><nobr><code>SetName &lt;表示名&gt;</code></nobr><br><nobr><code>FOV &lt;角度&gt;</code></nobr></td>
    <td><nobr><code>SetName Allen Iverson</code></nobr></td>
    <td>現在のプレイヤー名を変更／視野角（FOV）を変更</td>
  </tr>
  <tr>
    <td><nobr><code>ViewSelf</code></nobr><br><nobr><code>ViewActor &lt;名称&gt;</code></nobr><br><nobr><code>ViewClass &lt;クラス名&gt;</code></nobr></td>
    <td><nobr><code>ViewSelf</code></nobr></td>
    <td>自分の視点へ戻す／指定オブジェクトまたはクラスへ視点切替</td>
  </tr>
  <tr>
    <td><nobr><code>EnableCheats</code></nobr></td>
    <td><nobr><code>EnableCheats</code></nobr></td>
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

<table width="100%">
<thead>
  <tr>
    <th width="22%" align="left">説明</th>
    <th width="28%" align="left">短縮名</th>
    <th width="50%" align="left">完全パス（ロビー未ロード時は <code>Summon </code> の後にそのまま貼付）</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><nobr>航行可能な戦船（完全版）</nobr></td>
    <td><code>BP_Warship_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_Warship.BP_Warship_C</code></td>
  </tr>
  <tr>
    <td><nobr>ロビー停泊版の戦船</nobr></td>
    <td><code>BP_Warship_Docked_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_Warship_Docked.BP_Warship_Docked_C</code></td>
  </tr>
  <tr>
    <td><nobr>船のボイラー</nobr></td>
    <td><code>BP_WarshipBoiler_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_WarshipBoiler.BP_WarshipBoiler_C</code></td>
  </tr>
  <tr>
    <td><nobr>舵輪（ヘルム）</nobr></td>
    <td><code>BP_WarshipHelm_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_WarshipHelm.BP_WarshipHelm_C</code></td>
  </tr>
  <tr>
    <td><nobr>船鐘（ベル）</nobr></td>
    <td><code>BP_Bell_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_Bell.BP_Bell_C</code></td>
  </tr>
  <tr>
    <td><nobr>ボイラー圧力計</nobr></td>
    <td><code>BP_ShipsGauge_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_ShipsGauge.BP_ShipsGauge_C</code></td>
  </tr>
  <tr>
    <td><nobr>ボイラー排気口</nobr></td>
    <td><code>BP_BoilerVent_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_BoilerVent.BP_BoilerVent_C</code></td>
  </tr>
  <tr>
    <td><nobr>マスト縄梯子</nobr><br><nobr>見張り台縄梯子</nobr></td>
    <td><code>BP_Rigging_C</code><br><code>BP_CrowsNestRigging_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_Rigging.BP_Rigging_C</code></td>
  </tr>
  <tr>
    <td><nobr>救命ボート（収納付き）</nobr></td>
    <td><code>BP_LifebOat_Storage_Empty_C</code></td>
    <td><code>/Game/Blueprints/Environment/EnvironmentContianers/BP_LifebOat_Storage_Empty.BP_LifebOat_Storage_Empty_C</code></td>
  </tr>
  <tr>
    <td><nobr>船体／甲板／隔壁の破損穴</nobr></td>
    <td><code>BP_HullBreach_C</code><br><code>BP_FloorBreach_C</code><br><code>BP_WallBreach_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_HullBreach.BP_HullBreach_C</code></td>
  </tr>
  <tr>
    <td><nobr>イギリス国旗</nobr><br><nobr>小型国旗</nobr></td>
    <td><code>BP_BritishFlag_C</code><br><code>BP_BritishFlag_Small_C</code></td>
    <td><code>/Game/Environment/Blueprints/Flag/BP_BritishFlag.BP_BritishFlag_C</code></td>
  </tr>
  <tr>
    <td><nobr>船尾旗（01〜08）</nobr></td>
    <td><code>BP_SternFlag_01_C</code> 〜<br><code>BP_SternFlag_08_C</code></td>
    <td><code>/Game/Blueprints/Ship/Customization/Flags/BP_SternFlag_01.BP_SternFlag_01_C</code></td>
  </tr>
</tbody>
</table>

### 4.3 建築物・作業台・ストーブ・焚き火・扉・地形障害物

<table width="100%">
<thead>
  <tr>
    <th width="22%" align="left">説明</th>
    <th width="28%" align="left">短縮名</th>
    <th width="50%" align="left">完全パス</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><nobr>捕鯨基地の廃屋（03〜06）</nobr></td>
    <td><code>BP_SM_DerelictBuilding_03_C</code><br>〜 <code>06_C</code></td>
    <td><code>/Game/Environment/Kits/WhalingStation/Blueprints/BP_SM_DerelictBuilding_03.BP_SM_DerelictBuilding_03_C</code></td>
  </tr>
  <tr>
    <td><nobr>探検家のテント</nobr></td>
    <td><code>BP_ExployersTent_C</code></td>
    <td><code>/Game/Environment/Placeholders/Structures/BP_ExployersTent.BP_ExployersTent_C</code></td>
  </tr>
  <tr>
    <td><nobr>作業台</nobr></td>
    <td><code>BP_WorkBench_C</code></td>
    <td><code>/Game/Blueprints/Game/Crafting/BP_WorkBench.BP_WorkBench_C</code></td>
  </tr>
  <tr>
    <td><nobr>ストーブ（大／小／暖炉）</nobr></td>
    <td><code>BP_Stove_C</code><br><code>BP_Stove_Small_C</code><br><code>BP_Stove_Fireplace_C</code></td>
    <td><code>/Game/Blueprints/Game/Crafting/BP_Stove.BP_Stove_C</code></td>
  </tr>
  <tr>
    <td><nobr>焚き火</nobr></td>
    <td><code>BP_Campfire_C</code></td>
    <td><code>/Game/Blueprints/Environment/BP_Campfire.BP_Campfire_C</code></td>
  </tr>
  <tr>
    <td><nobr>傀儡トーテム</nobr><br><nobr>ウェンディゴトーテム</nobr></td>
    <td><code>BP_Totem_C</code><br><code>BP_Totem_Wendigo_C</code></td>
    <td><code>/Game/Blueprints/Game/Totems/BP_Totem.BP_Totem_C</code></td>
  </tr>
  <tr>
    <td><nobr>武器庫の扉</nobr><br><nobr>ダイヤル錠</nobr></td>
    <td><code>BP_ArmoryDoor_C</code><br><code>BP_ArmoryLockWheel_C</code></td>
    <td><code>/Game/Environment/Blueprints/Doors/BP_ArmoryDoor.BP_ArmoryDoor_C</code></td>
  </tr>
  <tr>
    <td><nobr>営倉の扉／船員室の扉</nobr><br><nobr>船長室の扉／雪原の木扉</nobr></td>
    <td><code>BP_BrigDoor_C</code><br><code>BP_CrewDoor_C</code><br><code>BP_FancyDoor_C</code><br><code>BP_Door_Snow_C</code></td>
    <td><code>/Game/Environment/Blueprints/Doors/BP_BrigDoor.BP_BrigDoor_C</code></td>
  </tr>
  <tr>
    <td><nobr>氷壁（1〜3）</nobr><br><nobr>爆破可能な氷壁</nobr></td>
    <td><code>BP_IceWall_C</code><br><code>BP_IceWall_2_C</code><br><code>BP_IceWall_3_C</code><br><code>BP_DestructibleIceWall_C</code></td>
    <td><code>/Game/Environment/Blueprints/IceWall/BP_IceWall.BP_IceWall_C</code></td>
  </tr>
  <tr>
    <td><nobr>流氷（大／中／小）</nobr></td>
    <td><code>BP_PackIceSheet_Large_C</code><br><code>Medium_C</code> / <code>Small_C</code></td>
    <td><code>/Game/Environment/Blueprints/PackIce/BP_PackIceSheet_Large.BP_PackIceSheet_Large_C</code></td>
  </tr>
  <tr>
    <td><nobr>登攀可能な岩壁</nobr></td>
    <td><code>BP_ClimableRockFace_C</code></td>
    <td><code>/Game/Blueprints/Ship/BP_ClimableRockFace.BP_ClimableRockFace_C</code></td>
  </tr>
</tbody>
</table>

### 4.4 容器・補給箱・ソリ・家具・ロビー設備

<table width="100%">
<thead>
  <tr>
    <th width="22%" align="left">説明</th>
    <th width="28%" align="left">短縮名</th>
    <th width="50%" align="left">完全パス</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><nobr>石炭ソリ</nobr><br><nobr>船上石炭箱</nobr></td>
    <td><code>BP_CoalStorage_Sled_C</code><br><code>BP_CoalStorage_Sled_V2_C</code><br><code>BP_CoalStorage_C</code></td>
    <td><code>/Game/Blueprints/Environment/BP_CoalStorage_Sled.BP_CoalStorage_Sled_C</code></td>
  </tr>
  <tr>
    <td><nobr>収納トランク</nobr><br><nobr>船長用トランク／弾薬箱</nobr></td>
    <td><code>BP_StorageTrunk_C</code><br><code>BP_StorageTrunk_Captain_C</code><br><code>BP_StorageTrunk_Ammo_C</code></td>
    <td><code>/Game/Blueprints/Environment/BP_StorageTrunk.BP_StorageTrunk_C</code></td>
  </tr>
  <tr>
    <td><nobr>医療箱／バックパック箱</nobr><br><nobr>高品質補給箱</nobr></td>
    <td><code>BP_StorageTrunk_Medical_C</code><br><code>BP_StorageTrunk_BackPack_C</code><br><code>BP_StorageTrunk_Supplies_High_C</code></td>
    <td><code>/Game/Blueprints/Environment/EnvironmentContianers/BP_StorageTrunk_Supplies_High.BP_StorageTrunk_Supplies_High_C</code></td>
  </tr>
  <tr>
    <td><nobr>上級木箱</nobr><br><nobr>ニトログリセリン箱</nobr></td>
    <td><code>BP_CoveredCrate_Storage_High_C</code><br><code>BP_CoveredCrate_Storage_Nitro_C</code></td>
    <td><code>/Game/Blueprints/Environment/EnvironmentContianers/BP_CoveredCrate_Storage_High.BP_CoveredCrate_Storage_High_C</code></td>
  </tr>
  <tr>
    <td><nobr>破壊可能な木箱</nobr><br><nobr>破壊可能なソリ</nobr></td>
    <td><code>BP_Destructible_Storage_Crate_01_C</code><br><code>BP_Destructible_Storage_Sledge_01_C</code></td>
    <td><code>/Game/Blueprints/Environment/BP_Destructible_Storage_Crate_01.BP_Destructible_Storage_Crate_01_C</code></td>
  </tr>
  <tr>
    <td><nobr>金庫／埋蔵金庫</nobr><br><nobr>埋蔵ニトログリセリン／墓</nobr></td>
    <td><code>BP_StrongBox_C</code><br><code>BP_BuriedStrongbox_C</code><br><code>BP_BuriedNitro_C</code><br><code>BP_Grave_C</code></td>
    <td><code>/Game/Blueprints/Environment/StrongBox/BP_StrongBox.BP_StrongBox_C</code></td>
  </tr>
  <tr>
    <td><nobr>銃器キャビネット</nobr><br><nobr>武器庫ガンロッカー</nobr></td>
    <td><code>BP_GunCabinet_C</code><br><code>BP_GunLocker_C</code></td>
    <td><code>/Game/Blueprints/Environment/StrongBox/BP_GunCabinet.BP_GunCabinet_C</code></td>
  </tr>
  <tr>
    <td><nobr>二段ベッド／船長ベッド</nobr><br><nobr>ハンモック／イグルー復活ベッド</nobr></td>
    <td><code>BP_Bunkbed_C</code><br><code>BP_ReviveBed_Captain_C</code><br><code>BP_ReviveBed_CrewHammock_C</code><br><code>BP_ReviveBed_Igloo_C</code></td>
    <td><code>/Game/Blueprints/Environment/BP_ReviveBed_Igloo.BP_ReviveBed_Igloo_C</code></td>
  </tr>
  <tr>
    <td><nobr>ロビー設備</nobr><br><sub><nobr>ポーカー台／海図台／魔導書</nobr><br><nobr>日誌／蓄音機／役職選択台</nobr></sub></td>
    <td><code>BP_DealerTable_C</code><br><code>BP_MapTable_C</code><br><code>BP_Grimoire_C</code><br><code>BP_Journal_C</code><br><code>BP_Phonograph_Stationary_C</code><br><code>BP_RoleSelectStation_C</code></td>
    <td><code>/Game/Blueprints/Game/Lobby/BP_DealerTable.BP_DealerTable_C</code></td>
  </tr>
  <tr>
    <td><nobr>装飾・シーズン小物</nobr><br><sub><nobr>クリスマス装飾／カボチャ</nobr><br><nobr>吊りランタン／ガラス浮き球</nobr></sub></td>
    <td><code>BP_XMasDeco_C</code><br><code>BP_G_Pumpkins_C</code><br><code>BP_HangingLantern_C</code><br><code>BP_DestructibleGlassBuoy_C</code></td>
    <td><code>/Game/Blueprints/Ship/Customization/Seasonal/BP_XMasDeco.BP_XMasDeco_C</code></td>
  </tr>
  <tr>
    <td><nobr>爆発エンティティ</nobr><br><sub><nobr>ニトロ／火薬／ボイラー</nobr></sub></td>
    <td><code>BP_Explosion_Nitro_C</code><br><code>BP_Explosion_Gunpowder_C</code><br><code>BP_Explosion_Boiler_C</code></td>
    <td><code>/Game/Blueprints/Game/BP_Explosion_Nitro.BP_Explosion_Nitro_C</code></td>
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
    <th width="22%" align="left">説明</th>
    <th width="28%" align="left">短縮名</th>
    <th width="50%" align="left">完全パス</th>
  </tr>
</thead>
<tbody>
  <tr>
    <td><nobr>ホッキョクグマ／オオカミ</nobr></td>
    <td><code>BP_Predator_Bear_C</code><br><code>BP_Predator_Wolf_C</code></td>
    <td><code>/Game/Blueprints/AI/Predators/BP_Predator_Bear.BP_Predator_Bear_C</code></td>
  </tr>
  <tr>
    <td><nobr>ウサギ／アザラシ</nobr><br><nobr>ネズミ／カモメ</nobr></td>
    <td><code>BP_Prey_Rabbit_C</code><br><code>BP_Prey_Seal_C</code><br><code>BP_Prey_Rat_C</code><br><code>BP_Prey_Seagull_C</code></td>
    <td><code>/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C</code></td>
  </tr>
  <tr>
    <td><nobr>食人鬼</nobr><br><sub><nobr>通常／這いずり／よろめき</nobr></sub></td>
    <td><code>BP_Cannibal_C</code><br><code>BP_Cannibal_Crawler_C</code><br><code>BP_Cannibal_Shambler_C</code></td>
    <td><code>/Game/Blueprints/AI/Cannibal/BP_Cannibal.BP_Cannibal_C</code></td>
  </tr>
  <tr>
    <td><nobr>人間キャラクター／囚人</nobr></td>
    <td><code>BP_HumanCharacter_C</code><br><code>BP_PrisonerPawn_C</code></td>
    <td><code>/Game/Blueprints/Player/BP_HumanCharacter.BP_HumanCharacter_C</code></td>
  </tr>
  <tr>
    <td><nobr>人間 AI</nobr><br><sub><nobr>船長／ハンター／海兵</nobr></sub></td>
    <td><code>BP_NPC_Captain_Driver_C</code><br><code>BP_NPC_Hunter_C</code><br><code>BP_NPC_Marine_C</code></td>
    <td><code>/Game/Blueprints/AI/Human/BP_NPC_Marine.BP_NPC_Marine_C</code></td>
  </tr>
  <tr>
    <td><nobr>ロビー商人 NPC</nobr><br><sub><nobr>帽子／装飾品／仮面</nobr><br><nobr>パイプ／船／呪文</nobr></sub></td>
    <td><code>BP_HatMerchant_C</code><br><code>BP_JewelryMerchant_C</code><br><code>BP_MaskMerchant_C</code><br><code>BP_PipeMerchant_C</code><br><code>BP_ShipMerchant_C</code><br><code>BP_SpellMerchant_C</code></td>
    <td><code>/Game/Blueprints/Game/Lobby/Merchants/BP_ShipMerchant.BP_ShipMerchant_C</code></td>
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
