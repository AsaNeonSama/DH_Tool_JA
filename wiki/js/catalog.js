/**
 * @fileoverview DH_Tool_JA ガイド Wiki 用の可変カタログ設定データ。
 * MOD・PAK・新呪文・自動適用 JS・クライアント設定・F10 コマンドを追加／変更する際は、
 * 本ファイル（`js/catalog.js`）のみを編集すれば `index.html` の一覧・件数・自動ページ分割へ自動反映される。
 *
 * 簡易インライン記法（`description` / `note` / `effect` 等で利用可能）:
 * - `**太字**` : 強調表示（`<strong>`）
 * - `` `コード` `` : 等幅コード表示（`<code>`）
 * - `[[F10]]` : キー表記（`<kbd>`）
 *
 * ※ ローカル `file://` 直接閲覧と Cloudflare Workers 静的配信の双方で CORS なしに動くよう、
 *    グローバル定数 `window.DH_WIKI_CATALOG` として公開している。
 */
(function (root) {
  "use strict";

  // =========================================================================
  // 1. 型・設定データ定数（ここを編集して内容を更新）
  // =========================================================================

  /**
   * ガイド Wiki 全体のバージョンおよびリンク定数。
   * @type {{ version: string, commandsDocUrl: string }}
   */
  const META = Object.freeze({
    version: "v2.2.0",
    commandsDocUrl:
      "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/assets/client_fix/client_console/COMMANDS.md",
  });

  /**
   * 4.1 クライアントランチャーの設定オプション一覧。
   * @type {readonly Array<{
   *   title: string,
   *   defaultOn: boolean,
   *   description: string,
   *   keywords?: string
   * }>}
   */
  const CLIENT_OPTIONS = Object.freeze([
    {
      title: "EOS 修復",
      defaultOn: true,
      description:
        "切断後に再接続できなくなる公式バグを修正します。また、ホストが同じポートのまま次の試合を立て直しても接続できるようになります。迷ったら ON のままで OK です。",
      keywords: "EOS修復 再接続 ポート 連続開局 切断 修正",
    },
    {
      title: "UE デバッグコンソール",
      defaultOn: true,
      description:
        "[[F10]]（推奨）または [[~]] でコンソールを開けます。**ロビーのホストが `open IP:ポート` を実行すると、ロビー内の全員をまとめて専用サーバーへ移動**できます。ソロ検証コマンドにも対応。",
      keywords: "UEデバッグコンソール F10 ~ open travel 接続 ロビー ホスト 全員移動 ソロ",
    },
    {
      title: "自有音声クライアント",
      defaultOn: false,
      description:
        "将来、公式の音声サービス（EOS）が終了したときに備えた代替 3D 近接ボイスチャットです。ノイズ抑制・エコー軽減・マイク音量ゲージ＆ESC 発話アイコン・幽霊/ミュート分離に対応し、ロビーでは自動で EOS に切り替わります。**公式ボイスが使える間は OFF で OK**（使う場合はホスト側も ON）。",
      keywords: "自有音声クライアント 独自音声 ボイスチャット VC 3D 近接 ノイズ抑制 エコーキャンセル EOS",
    },
  ]);

  /**
   * 4.2 クライアント PAK MOD 一覧（Cloudflare R2 配信）。
   * `image` を省略または空文字にするとサムネイルなしで表示される。
   * @type {readonly Array<{
   *   title: string,
   *   file: string,
   *   image?: string,
   *   description: string,
   *   keywords?: string
   * }>}
   */
  const PAK_MODS = Object.freeze([
    {
      title: "カスタムスペル（新呪文 6 種）",
      file: "DH_TotemSpells_Client_p.pak",
      image: "https://dh.asashishi.jp/DH_TotemSpells_Client_p.jpg?v=2.2.0",
      description:
        "新呪文 6 種のアイコン・エフェクト・音声・ロビー図鑑（解説＆動画）を追加する必須 PAK です。導入済みの場合、ターゲット判定・魔導書ページ送り・幽体視界・錯乱演出の補助機能も自動で有効になります。",
      keywords: "カスタムスペル 新呪文 6種 錯乱 DH_TotemSpells_Client_p.pak ロビー 馬車 図鑑 解説動画 スキル選択",
    },
    {
      title: "クエスト日本語化",
      file: "DH_QuestJa_Client_p.pak",
      image: "https://dh.asashishi.jp/DH_QuestJa_Client_p.jpg",
      description:
        "原版では英語のままだった全 14 種のクエスト（配布・完了通知・ESC 進捗表示）を日本語化します。サーバー側の「クエスト報酬」MOD と合わせて使うと快適です。",
      keywords: "クエスト日本語化 クエスト報酬 DH_QuestJa_Client_p.pak 全14種 翻訳",
    },
    {
      title: "旧広漠マップ（Old Expanse + OldSky）",
      file: "Old_Expanse_p.pak",
      image: "https://dh.asashishi.jp/Old_Expanse_p.jpg",
      description:
        "公式オリジナル版の旧「広漠」マップと旧ロビーの空（OldSky）を復元します。透かしなし・牢屋の表示崩れもありません。",
      keywords: "旧広漠マップ Old Expanse OldSky Old_Expanse_p.pak 牢屋 透かしなし",
    },
  ]);

  /**
   * 4.3 カスタムスペル（新呪文）一覧。
   * @type {readonly Array<{
   *   title: string,
   *   badge?: string,
   *   cooldown: string,
   *   file: string,
   *   description: string,
   *   tiers: readonly Array<{ label: string, value: string }>,
   *   note?: string,
   *   keywords?: string
   * }>}
   */
  const CUSTOM_SPELLS = Object.freeze([
    {
      title: "爆弾ネズミ",
      cooldown: "CD 300秒",
      file: "カスタムスペル_爆弾ネズミ.js",
      description:
        "近づくと爆発するネズミの群れを召喚します。急斜面や氷壁も登って追跡し、接近 **0.4 秒後** に起爆（**7.5 ダメージ**）。爆発前に倒せば不発になります。約 **90 秒**（＋ランダム 3〜15 秒）で自然消滅。",
      tiers: [
        { label: "段階 1", value: "7 匹" },
        { label: "段階 2", value: "10 匹" },
        { label: "段階 3", value: "13 匹" },
      ],
      note: "**補足：**船やタラップには乗り込みません。野生のネズミには影響しません。",
      keywords: "爆弾ネズミ BombMice 召喚 爆発 追跡 登攀 新呪文",
    },
    {
      title: "船体爆破",
      cooldown: "CD 300秒",
      file: "カスタムスペル_船体爆破.js",
      description: "軍艦の周囲に爆発を起こし、船体に破損穴（破口）を開けます。",
      tiers: [
        { label: "段階 1", value: "破口 2 箇所" },
        { label: "段階 2", value: "破口 4 箇所" },
        { label: "段階 3", value: "破口 6 箇所" },
      ],
      keywords: "船体爆破 BoomShip 破口 穴 船 爆発 新呪文",
    },
    {
      title: "テレポート",
      cooldown: "CD 120秒",
      file: "カスタムスペル_テレポート.js",
      description:
        "指定したトーテムの位置へ、約 **2 秒間の霊界移動** を経て瞬間移動します。**牢屋に入れられていても発動可能**で、安全に脱獄できます。",
      tiers: [
        { label: "段階 1", value: "体力 0.8倍 / トーテム破壊" },
        { label: "段階 2", value: "体力 0.9倍 / トーテム残存" },
        { label: "段階 3", value: "体力 1.0倍 / トーテム残存" },
      ],
      note: "**ニトロ所持時：**手にニトログリセリンを持っていると、段階 1 は消滅・段階 2/3 は耐久 0 になります。",
      keywords: "テレポート Teleport 瞬間移動 トーテム 牢屋 脱獄 ニトロ 新呪文",
    },
    {
      title: "威嚇",
      cooldown: "CD 240秒",
      file: "カスタムスペル_威嚇.js",
      description:
        "半径 **20m** 以内の生存している探検家を恐怖させ、一定時間**丸腰状態**（攻撃・抜刀・照準・リロード・投擲すべて不可）にします。視界の暗転とスタミナ回復遅延つき。",
      tiers: [
        { label: "段階 1", value: "5 秒間" },
        { label: "段階 2", value: "10 秒間" },
        { label: "段階 3", value: "15 秒間" },
      ],
      keywords: "威嚇 Intimidate 恐怖 丸腰 武器禁止 暗転 スタミナ 20m 新呪文",
    },
    {
      title: "エネルギー譲渡",
      cooldown: "CD 90秒",
      file: "カスタムスペル_エネルギー譲渡.js",
      description:
        "生存している**仲間の傀儡**を指定して、自分のスペルチャージを分け与えます。",
      tiers: [
        { label: "段階 1", value: "約 20.5%" },
        { label: "段階 2", value: "約 55.5%" },
        { label: "段階 3", value: "100%（満タン）" },
      ],
      keywords: "エネルギー譲渡 Transfer チャージ 仲間 傀儡 新呪文",
    },
    {
      title: "錯乱",
      cooldown: "CD 210秒",
      file: "カスタムスペル_錯乱.js",
      description:
        "マップ全域を暗紅の霧と血蝕の空で覆い、**船室外にいる探検家の正気度を奪って間違った判断や認識をさせます**（船室内へ入ると即時回復）。発動と同時にマップ全域へ破壊可能な**幻影トーテム**を召喚します。",
      tiers: [
        { label: "段階 1", value: "30 秒間" },
        { label: "段階 2", value: "60 秒間" },
        { label: "段階 3", value: "90 秒間" },
      ],
      note: "**補足：**対象選択なしの即時全体発動（同時発動上限 1）。幻影トーテムは探検家・傀儡の双方から破壊でき、効果終了時に自動で消滅します。",
      keywords: "錯乱 HellManifest 正気度 霧 血蝕 幻影トーテム 全体発動 船室 新呪文",
    },
  ]);

  /**
   * 4.4 クライアント導入必須のサーバー MOD 一覧。
   * @type {readonly Array<{
   *   num: string,
   *   title: string,
   *   requirement: string,
   *   file: string,
   *   description: string,
   *   keywords?: string
   * }>}
   */
  const LINKED_SERVER_MODS = Object.freeze([
    {
      num: "C1",
      title: "カスタムスペル(新呪文6種)",
      requirement: "PAK 必須",
      file: "カスタムスペル_基盤.js + 6本",
      description:
        "上記 6 種の新呪文をサーバー側で有効にします（サーバーへの PAK 配置は不要）。参加者全員はクライアント「MOD管理」タブで `DH_TotemSpells_Client_p.pak` を入れてください。",
      keywords: "カスタムスペル 新呪文6種 錯乱 PAK必須 基盤",
    },
    {
      num: "C2",
      title: "自有音声サーバー",
      requirement: "DLL 必須",
      file: "dh_voice_server.dll",
      description:
        "独自 3D 近接ボイスチャットのサーバー側中継機能です。ゲームと同じ UDP ポートを使うため追加のポート開放は不要。参加者も「自有音声クライアント」を ON にしてください。",
      keywords: "自有音声サーバー 独自音声 ボイスチャット DLL必須 VC",
    },
  ]);

  /**
   * 4.5 サーバー自動適用 JS パッチ一覧（常時 ON）。
   * @type {readonly Array<{
   *   title: string,
   *   file: string,
   *   description: string,
   *   keywords?: string
   * }>}
   */
  const DEFAULT_PATCHES = Object.freeze([
    {
      title: "コンソール連携",
      file: "default/コンソール連携.js",
      description:
        "サーバーランチャーの「コンソール」タブとゲーム本体をつなぎ、アイテム付与・召喚・ステータス変更・傀儡切替・通知・キックを実行できるようにします。",
      keywords: "コンソール連携 管理コンソール 自動注入 アイテム付与 召喚 キック 傀儡切替",
    },
    {
      title: "スペルチャージ修正",
      file: "default/スペルチャージ修正.js",
      description:
        "試合開始時のスペルチャージ量に初期ボーナス（**+6%**）を加えて動作を安定させます。",
      keywords: "スペルチャージ修正 初期値 補正 自動注入",
    },
    {
      title: "オフラインアナウンス（切断通知）",
      file: "default/死亡切断通知.js",
      description:
        "プレイヤーの回線切断が起きたとき、全員へ日本語でリアルタイム通知します（死亡通知は無効設定のため送信されません）。",
      keywords: "オフラインアナウンス 死亡切断通知 切断 通知 日本語",
    },
    {
      title: "ネットワーク接続保護・乱入防止",
      file: "default/接続保護_乱入防止.js",
      description:
        "開始時の参加メンバーを記録して途中からの部外者乱入を拒否します。切断後の再接続が「満員」や残留接続で弾かれる不具合や、一時的な空室による 10 秒自動終了も防ぎます。",
      keywords: "ネットワーク接続保護 乱入防止 再接続 満員 空室 10秒 自動終了",
    },
    {
      title: "食人鬼登攀補強",
      file: "default/食人鬼登攀補強.js",
      description:
        "食人鬼が障害物を迂回し、急斜面や高い氷壁も登って追跡できるようにします。**船やタラップには乗り込みません。**召喚食人鬼は約 **180 秒**（＋ランダム 3〜15 秒）で自然消滅。野生動物には影響しません。",
      keywords: "食人鬼登攀補強 カニバル 氷壁 崖 登攀 迂回 乗船禁止 自然消滅 180秒",
    },
  ]);

  /**
   * 4.6 実用系サーバー単体 MOD 一覧（クライアント導入不要）。
   * @type {readonly Array<{
   *   num: string,
   *   title: string,
   *   conflict?: string,
   *   file: string,
   *   description: string,
   *   keywords?: string
   * }>}
   */
  const PRACTICAL_MODS = Object.freeze([
    {
      num: "01",
      title: "役職ランダム",
      file: "役職ランダム.js",
      description: "全 8 役職から重複なしで各プレイヤーへランダムに割り当てます。",
      keywords: "1 役職ランダム ロール シャッフル 8役職",
    },
    {
      num: "02",
      title: "開幕沈黙",
      file: "開幕沈黙.js",
      description: "試合開始 **0.5 秒後** に段階 1 の「沈黙（**30 秒間**）」を自動発動します。",
      keywords: "2 開幕沈黙 ハッシュ 30秒",
    },
    {
      num: "03",
      title: "マップ補強(山頂)",
      conflict: "併用不可: 04・21",
      file: "マップ補強_山頂.js",
      description: "山頂マップの開始時に、追加の動物・ニトロ箱・破壊可能な氷壁を配置します。",
      keywords: "3 マップ補強 山頂 Departure 動物 ニトロ 氷壁",
    },
    {
      num: "04",
      title: "マップ補強(広漠)",
      conflict: "併用不可: 03・22",
      file: "マップ補強_広漠.js",
      description: "広漠マップの開始時に、追加の動物・ニトロ箱・破壊可能な氷壁を配置します。",
      keywords: "4 マップ補強 広漠 Expanse 動物 ニトロ 氷壁",
    },
    {
      num: "05",
      title: "五サボ三カスタム",
      conflict: "併用不可: 24",
      file: "五サボ三カスタム.js",
      description:
        "傀儡の装備を **5 呪文構成**にし、**霊界歩き**と**ドッペルゲンガー**を 5 呪文時と同じ位置に固定。残り 3 枠へプレイヤーがロビーで選んだ呪文を選択順にそのまま配置します。",
      keywords: "5 五サボ三カスタム 5呪文 霊界歩き ドッペルゲンガー 固定 カスタム 3枠",
    },
    {
      num: "06",
      title: "狂人モード",
      file: "狂人モード.js",
      description:
        "狂人・先導役・傀儡の親子ロールを自動割り当て。所持枠調整と役職通知に加え、傀儡の「親」の死亡回数に応じて「子」の呪文段階が解放されます。",
      keywords: "6 狂人モード 先導役 傀儡親子 ロール",
    },
    {
      num: "07",
      title: "骨の短剣モード",
      file: "骨の短剣_{本体,ドロップ,初期装備}.js",
      description:
        "骨の短剣の出現率・初期装備を調整。傀儡が拾うとチャージ **+55%** ＆ CD **30 秒短縮**。探検家は体力 **30 以下**の瀕死被弾時に短剣を消費して **8 秒間の霊界歩き** が発動します。",
      keywords: "7 骨の短剣モード ドロップ 初期装備 霊界歩き チャージ回復",
    },
    {
      num: "08",
      title: "クエスト報酬",
      file: "クエスト報酬.js",
      description:
        "開始後にクエストを自動配布。達成すると 7 種（拳銃・拳銃パーツ・サーベル・砥石・注射器・シチュー・骨の鍵）から 1 つランダムで獲得。クライアント PAK「クエスト日本語化」併用推奨。",
      keywords: "8 クエスト報酬 拳銃 サーベル 砥石 注射器 シチュー 骨の鍵",
    },
    {
      num: "09",
      title: "全員バックパック",
      file: "全員バックパック.js",
      description: "開始時から全 8 役職のインベントリ上限を **10 枠** に拡張します。",
      keywords: "9 全員バックパック インベントリ 所持枠 10枠",
    },
    {
      num: "10",
      title: "万能砥石",
      file: "万能砥石.js",
      description:
        "あらゆるアイテムを砥石で研げるようにし、近接・遠距離（装填弾薬含む）・投擲のダメージに **+5** を加算します。",
      keywords: "10 万能砥石 研磨 ダメージ +5",
    },
    {
      num: "11",
      title: "矢回収100%",
      file: "矢回収100.js",
      description: "死体に刺さった矢が 50% 消える仕様をなくし、**100% すべて回収**できるようにします。",
      keywords: "11 矢回収100% 弓 矢 消失防止",
    },
    {
      num: "12",
      title: "暴風雪マスケット",
      conflict: "併用不可: 14",
      file: "暴風雪マスケット.js",
      description:
        "終盤の暴風雪が始まると、暗証番号なしで武器庫を開けられます（開始前は通常通り暗証番号が必要）。",
      keywords: "12 暴風雪マスケット 武器庫 暗証番号",
    },
    {
      num: "13",
      title: "銃・弓同時所持",
      file: "銃_弓同時所持.js",
      description: "**銃器 1 丁（拳銃またはマスケット）＋ 弓 1 張** の最大 2 本を同時に所持できます。",
      keywords: "13 銃・弓同時所持 遠距離武器 拳銃 マスケット 弓",
    },
  ]);

  /**
   * 4.7 バラエティ・特殊サーバー単体 MOD 一覧（クライアント導入不要）。
   * @type {readonly Array<{
   *   num: string,
   *   title: string,
   *   conflict?: string,
   *   file: string,
   *   description: string,
   *   keywords?: string
   * }>}
   */
  const FUN_MODS = Object.freeze([
    {
      num: "14",
      title: "開幕マスケット",
      conflict: "併用不可: 12",
      file: "開幕マスケット.js",
      description: "試合開始直後から、暗証番号なしで武器庫を開放できます。",
      keywords: "14 開幕マスケット 武器庫 暗証番号",
    },
    {
      num: "15",
      title: "毒耐性",
      file: "毒耐性.js",
      description: "毒による嘔吐の発生条件を緩和し、毒に強くなります。",
      keywords: "15 毒耐性 嘔吐 毒薬",
    },
    {
      num: "16",
      title: "ミステリーモード",
      file: "ミステリーモード.js",
      description:
        "本物の傀儡は **0 人**（開始前案内は 2 人表示）。代わりに AI の悪霊が呪文・船やボイラーの爆発・単体への毒付与を自動で引き起こす疑心暗鬼モードです。",
      keywords: "16 ミステリーモード 傀儡0人 AI 悪霊 爆発 毒",
    },
    {
      num: "17",
      title: "グレネード",
      file: "グレネード.js",
      description:
        "石・枝・石炭・鉛・砥石・骨の棍棒・石炭樽・サーベル・木こりの斧・ピッケル・肉切り包丁を投げて着地すると火薬爆発が起きます。",
      keywords: "17 グレネード 投擲 爆発 石 枝 石炭 鉛 砥石 棍棒 斧 サーベル",
    },
    {
      num: "18",
      title: "八艘飛び",
      file: "八艘飛び.js",
      description: "ジャンプ初速が **4 倍** になり、落下ダメージが完全に無効化されます。",
      keywords: "18 八艘飛び ジャンプ 4倍 落下ダメージ無効",
    },
    {
      num: "19",
      title: "スペルチャージCDなし",
      file: "スペルチャージCDなし.js",
      description:
        "原版 5 種・カスタムスペル全種とも、詠唱後や死亡後のクールダウンが **0 秒** になります（スペルチャージ残量は通常通り消費・蓄積されます）。",
      keywords: "19 スペルチャージCDなし クールダウン ゼロ CDなし 無冷却",
    },
    {
      num: "20",
      title: "無限復活",
      file: "無限復活.js",
      description: "牢屋へ収容されたプレイヤーを直後に自動解放し、扉を再生成して何度でも復活できます。",
      keywords: "20 無限復活 牢屋 自動解放",
    },
    {
      num: "21",
      title: "観光モード(山頂)",
      conflict: "併用不可: 03・22",
      file: "観光モード_山頂.js",
      description:
        "ボイラー自動給炭・過圧爆発防止・自動操舵・出口氷壁のニトロ爆破まで全自動で進むクルージングモードです。",
      keywords: "21 観光モード 山頂 Departure 自動操舵 自動給炭 氷壁爆破",
    },
    {
      num: "22",
      title: "観光モード(広漠)",
      conflict: "併用不可: 04・21",
      file: "観光モード_広漠.js",
      description:
        "広漠マップ版の全自動クルージング。障害物回避ルートで航行し、出口氷壁も自動で爆破します。",
      keywords: "22 観光モード 広漠 Expanse 自動操舵 自動給炭 氷壁爆破",
    },
    {
      num: "23",
      title: "ポーカースキップ",
      file: "ポーカースキップ.js",
      description:
        "最後に着席したプレイヤーの入座から **10 秒** 経過したタイミングで船室ポーカーをスキップし、そのまま開局（傀儡抽選・試合開始）へ進めます（追加着席・入室時は待機時間を自動更新、1 人開局にも対応）。",
      keywords: "23 ポーカースキップ 即時開局 ポーカー 省略 スキップ 準備段階",
    },
    {
      num: "24",
      title: "全サボタージュ",
      conflict: "併用不可: 05",
      file: "全サボタージュ.js",
      description: "傀儡がすべての呪文を同時装備します（通常 5 種、カスタムスペル併用時は**全 11 種**）。",
      keywords: "24 全サボタージュ 全呪文 同時装備 5種 11種",
    },
  ]);

  /**
   * 4.8 サーバーランチャー管理機能一覧。
   * @type {readonly Array<{
   *   title: string,
   *   badge: string,
   *   description: string,
   *   keywords?: string
   * }>}
   */
  const SERVER_ADMIN_FEATURES = Object.freeze([
    {
      title: "アプリ内蔵・管理コンソール",
      badge: "Server",
      description:
        "ランチャー内の「コンソール」タブから、召喚・傀儡切替・スペルチャージ・暴風雪・加速・無敵・試合終了・ステータス設定・アイテム追加・所持枠変更・通知チャット・キックを操作できます（ゲーム内自動告知 ON/OFF 対応）。",
      keywords: "サーバーランチャー 管理コンソール ステータス設定 アイテム追加 ストレージ チャット キック",
    },
    {
      title: "ルール設定 & 自動再起動",
      badge: "Server",
      description:
        "最大人数（1〜8）・暴風雪前日数（2〜7）・1 日の長さ（5〜16 分）・傀儡人数（0〜8）・動物ダメージ/寒さ/空腹（0.25〜3 倍）・石炭燃焼（0.1〜2 倍）を調整可能。試合終了を自動検知して再起動し、2 ポート交互切替（既定 `7895 / 7897`）または固定ポートを選べます。",
      keywords: "試合ルール ポート切替 7895 7897 自動再起動 ウォッチドッグ 寒さ 空腹 石炭",
    },
  ]);

  /**
   * 4.8 クライアント F10 コンソールよく使うコマンド早見表。
   * @type {readonly Array<{
   *   label: string,
   *   copy: string,
   *   effect: string
   * }>}
   */
  const CONSOLE_COMMANDS = Object.freeze([
    {
      label: "open <IP>:<ポート>",
      copy: "open 127.0.0.1:7895",
      effect: "専用サーバーへ接続。**ロビーのホストが実行すると全員同時移動**。",
    },
    {
      label: "Summon <完全パス>",
      copy: "Summon /Game/Blueprints/Ship/BP_Warship.BP_Warship_C",
      effect:
        "船・動物・アイテム等を目の前に召喚（ロビー未ロード時は完全パス推奨／削除は `DestroyTarget`）。",
    },
    {
      label: "reconnect / disconnect",
      copy: "reconnect",
      effect: "直前のサーバーへ再接続 ／ 切断してロビーへ戻る。",
    },
    {
      label: "ToggleDebugCamera",
      copy: "ToggleDebugCamera",
      effect: "自由に飛べるフリーカメラを切替（ソロ・ロビー用）。",
    },
    {
      label: "Slomo <倍率> / God",
      copy: "Slomo 2",
      effect: "時間速度を変更（`1` が通常） ／ 無敵モード切替（ソロ・ロビー用）。",
    },
  ]);

  // =========================================================================
  // 2. グローバル公開
  // =========================================================================

  root.DH_WIKI_CATALOG = Object.freeze({
    meta: META,
    clientOptions: CLIENT_OPTIONS,
    pakMods: PAK_MODS,
    customSpells: CUSTOM_SPELLS,
    linkedServerMods: LINKED_SERVER_MODS,
    defaultPatches: DEFAULT_PATCHES,
    practicalMods: PRACTICAL_MODS,
    funMods: FUN_MODS,
    serverAdminFeatures: SERVER_ADMIN_FEATURES,
    consoleCommands: CONSOLE_COMMANDS,
  });
})(typeof globalThis !== "undefined" ? globalThis : window);
