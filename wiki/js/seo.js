/**
 * @fileoverview 章・ページハッシュ遷移に応じて document.title と meta[name="description"] を動的同期する軽量 SEO モジュール。
 * 視覚 DOM やブック描画には一切干渉せず、URL ハッシュ変更および history.replaceState を監視して検索クローラ・ブラウザ履歴向けメタ情報を更新する。
 */
(function (root) {
  "use strict";

  /* ===================================================================
     1. 定数・ページ別メタ定義・内部状態
     =================================================================== */

  /** 共有名前空間。 */
  const NS = (root.DHWiki = root.DHWiki || {});

  /** ページタイトル末尾に付与する共通サイト名。 */
  const SITE_SUFFIX = "｜Dread Hunger Wiki（DH_Tool_JA）";

  /** 表紙（既定状態）のフォールバック SEO メタ情報。 */
  const FALLBACK_DEFAULT_SEO = Object.freeze({
    title:
      "Dread Hunger 日本語ガイド Wiki｜サ終後のサーバー立て方・MOD・新サボ【DH_Tool_JA】",
    description:
      "ドレッドハンガー（DreadHunger / ドレハン）の2024年公式サーバー終了後もSteam版で遊べる個人サーバー（自鯖）立て方＆無料ランチャー「DH_Tool_JA」日本語Wiki。EOS再接続修正・独自VC・新呪文6種（新サボ）・旧広漠・クエスト日本語化・20種以上のMOD導入を解説。",
  });

  /** ページ番号（1〜28）とページ ID の対応表（全 28 ページ構成）。 */
  const PAGE_ORDER = Object.freeze([
    "toc",
    "quickstart",
    "usage",
    "download",
    "place-client",
    "place-server",
    "legacy",
    "restore",
    "launch",
    "update",
    "security",
    "security-steps",
    "privacy",
    "network",
    "features",
    "pak",
    "spells",
    "spells-2",
    "default-js",
    "practical",
    "practical-2",
    "fun",
    "fun-2",
    "fun-3",
    "admin",
    "console",
    "notes",
    "colophon",
  ]);

  /** 互換ハッシュおよびショートカットエイリアス定義。 */
  const HASH_ALIASES = Object.freeze({
    folder: "download",
    mods: "features",
  });

  /** ページ番号形式ハッシュ（`#p17` / `#p-17`）の照合正規表現。 */
  const PAGE_NUM_RE = /^p-?(\d+)$/i;

  /**
   * 各ページ ID ごとの SEO タイトル接頭辞・説明文マップ。
   * @type {Readonly<Record<string, { title: string, description: string }>>}
   */
  const PAGE_SEO_MAP = Object.freeze({
    toc: Object.freeze({
      title: "目次・全 28 ページ案内",
      description:
        "DreadHunger（ドレッドハンガー・ドレハン）向け日本語ランチャー DH_Tool_JA の全 28 ページ目次。サ終後のサーバー立て方・安全警告対処・プライバシー方針・MOD・新呪文 6 種（新サボ）・F10 コマンドへ直接移動できます。",
    }),
    quickstart: Object.freeze({
      title: "目的別クイック案内",
      description:
        "DreadHunger（ドレハン）サ終後の個人サーバー参加方法・サーバー立て方・警告対処・新サボ／収録 MOD 確認まで、目的別に最短ルートで案内します。",
    }),
    usage: Object.freeze({
      title: "使い方・導入手順（サ終後の個人サーバー・自鯖立て方）",
      description:
        "ドレッドハンガー（Dread Hunger・ドレハン）公式サーバー終了後も Steam 版で個人・ローカルサーバー（自鯖）を立てて遊ぶ導入手順。クライアントとサーバーランチャーの使い分けを解説。",
    }),
    download: Object.freeze({
      title: "ダウンロード手順・Steam フォルダの開き方",
      description:
        "DH_Tool_JA（DH_ClientLauncher.exe / DH_ServerLauncher.exe）の GitHub Releases ダウンロード手順と Steam から Dread Hunger のローカルフォルダを開く方法。",
    }),
    "place-client": Object.freeze({
      title: "クライアントランチャーの配置場所",
      description:
        "DH_ClientLauncher.exe を Dread Hunger フォルダ直下（DreadHunger.exe と同じ階層）へ配置する手順と launcher_config.json 自動生成の案内。",
    }),
    "place-server": Object.freeze({
      title: "専用サーバーランチャーの配置場所",
      description:
        "個人サーバーを立てるホスト向けに DH_ServerLauncher.exe を Dread Hunger\\WindowsServer 直下へ配置する手順と試合ログ自動管理の解説。",
    }),
    legacy: Object.freeze({
      title: "旧コミュニティ版 MOD の注意点・.pdb の扱い",
      description:
        "DreadHunger 専用サーバーに旧コミュニティ版 MOD（Patches・frida.dll 等）が残っている場合の競合注意点と、DreadHungerServer-Win64-Shipping.pdb の有無を解説。",
    }),
    restore: Object.freeze({
      title: "公式オリジナルサーバーファイルへの復元手順",
      description:
        "WindowsServer\\DreadHunger\\Binaries\\Win64 フォルダを丸ごと削除してから Steam の整合性チェック（4 ファイル）または簡易 ZIP（3 ファイル）で Dread Hunger 専用サーバーを公式オリジナル構成へ戻す手順。",
    }),
    launch: Object.freeze({
      title: "起動・PAK MOD 導入・サーバー接続方法",
      description:
        "DH_Tool_JA でのゲーム起動、MOD 管理タブからの PAK 導入、既定 UDP ポート 7895/7897・Hamachi・F10 コンソール open コマンドによるロビー全員同時接続方法を解説。",
    }),
    update: Object.freeze({
      title: "アップデート方法・よくある質問（FAQ）",
      description:
        "DH_Tool_JA ランチャーの自動アップデート（SHA-256 検証）、Steam 未起動・新呪文が馬車に出ない・交互ポート切替などのよくある質問と解決策。",
    }),
    security: Object.freeze({
      title: "安全警告（SmartScreen / Edge）が出る理由",
      description:
        "DreadHunger 向け非商用個人ツール DH_Tool_JA でブラウザや Windows SmartScreen が警告を出す理由（企業向け電子署名なし・メモリ読込方式）と安全性確認手順。",
    }),
    "security-steps": Object.freeze({
      title: "Edge / Windows SmartScreen / Chrome 警告の対処手順",
      description:
        "Microsoft Edge での 2 ステップ保存手順、Windows SmartScreen「詳細情報→実行」、Chrome 履歴からの保存、ウイルス対策ソフト除外設定を解説。",
    }),
    privacy: Object.freeze({
      title: "個人情報方針とローカル生成ファイル",
      description:
        "DH_Tool_JA のプライバシー方針。Steam/Epic 認証情報や利用統計・ボイス録音は一切収集せず、PC 内に作成される 3 種のファイルのみを明示。",
    }),
    network: Object.freeze({
      title: "発生するすべての通信先一覧（全 5 種）",
      description:
        "DH_Tool_JA のコード上で発生する全 5 種の通信先（Steam/EOS/ゲーム UDP、GitHub、Cloudflare R2 dh.asashishi.jp、Google Fonts、ローカル 127.0.0.1）を公開。",
    }),
    features: Object.freeze({
      title: "機能・クライアント設定・DreadHunger Mods・新サボ一覧",
      description:
        "DreadHunger Mod / DreadHunger Mods の主要機能一覧。EOS 再接続修正・F10 デバッグコンソール・独自 3D 近接ボイスチャット（ボイチャ／自有音声）・カスタムスペル新呪文 6 種（新サボ）を解説。",
    }),
    pak: Object.freeze({
      title: "クライアント PAK MOD 一覧（新サボ・クエスト日本語化・旧広漠）",
      description:
        "DH_ClientLauncher.exe「MOD管理」タブから SHA-512 検証付きで導入できる DreadHunger Mods クライアント PAK 3 種（カスタムスペル新呪文 6 種／新サボ・全 14 種クエスト日本語化・旧広漠マップ Old Expanse）。",
    }),
    spells: Object.freeze({
      title: "カスタムスペル新呪文 6 種・新サボ（爆弾ネズミ・船体爆破・テレポート）",
      description:
        "DreadHunger カスタムスペル（新呪文 6 種・新サボ）のうち爆弾ネズミ・船体爆破・テレポートのクールダウン・段階 1〜3 効果・ロビー馬車での装備方法を解説。",
    }),
    "spells-2": Object.freeze({
      title: "カスタムスペル新呪文 6 種・新サボ（威嚇・エネルギー譲渡・錯乱）",
      description:
        "DreadHunger カスタムスペル（新呪文 6 種・新サボ）の威嚇・エネルギー譲渡・錯乱（暗紅の霧・正気度低下・幻影トーテム召喚）の段階別効果と注意点を解説。",
    }),
    "default-js": Object.freeze({
      title: "サーバー自動適用 JS パッチ 5 種（接続保護・食人鬼登攀補強）",
      description:
        "DH_ServerLauncher.exe 起動時に常時 ON で自動適用される 5 種のパッチ（コンソール連携・スペルチャージ修正・切断通知・接続保護/乱入防止・食人鬼登攀補強）。",
    }),
    practical: Object.freeze({
      title: "実用系サーバー MOD 一覧（01〜07）",
      description:
        "参加者側の追加導入不要で使える Dread Hunger Mods 実用系サーバー MOD（01 役職ランダム〜07 骨の短剣モード・五サボ三カスタム・狂人モード・マップ補強）。",
    }),
    "practical-2": Object.freeze({
      title: "実用系サーバー MOD 一覧（08〜13）",
      description:
        "DreadHunger 実用系サーバー MOD（08 クエスト報酬・09 全員バックパック・10 万能砥石・11 矢回収 100%・12 暴風雪マスケット・13 銃・弓同時所持）の効果一覧。",
    }),
    fun: Object.freeze({
      title: "バラエティ・特殊サーバー MOD 一覧（14〜18）",
      description:
        "DreadHunger バラエティ系サーバー MOD（14 開幕マスケット・15 毒耐性・16 ミステリーモード・17 グレネード・18 八艘飛び）のルール解説。",
    }),
    "fun-2": Object.freeze({
      title: "バラエティ・特殊サーバー MOD 一覧（19〜23）",
      description:
        "DreadHunger バラエティ系サーバー MOD（19 スペルチャージCDなし・20 無限復活・21 観光モード(山頂)・22 観光モード(広漠)・23 ポーカースキップ）の効果解説。",
    }),
    "fun-3": Object.freeze({
      title: "バラエティ・特殊サーバー MOD 一覧（24 全サボタージュ）",
      description:
        "DreadHunger バラエティ系サーバー MOD（24 全サボタージュ：傀儡が全呪文を同時装備）の効果解説。",
    }),
    admin: Object.freeze({
      title: "専用サーバー管理コンソール・試合ルール設定",
      description:
        "DH_ServerLauncher.exe 内蔵の管理コンソール操作（召喚・傀儡切替・アイテム付与・キック等）と試合ルール・自動再起動・2 ポート交互切替（7895/7897）の仕様。",
    }),
    console: Object.freeze({
      title: "F10 デバッグコンソールコマンド早見表",
      description:
        "DreadHunger で F10 / ~ キーから使える主要コンソールコマンド（open IP:ポート全員移動、Summon、reconnect、ToggleDebugCamera、Slomo、God）の早見表。",
    }),
    notes: Object.freeze({
      title: "航海余白（フィールドノート）",
      description:
        "DH_Tool_JA ガイド Wiki の航海余白ページ。",
    }),
    colophon: Object.freeze({
      title: "奥付・ライセンス・クレジット",
      description:
        "DH_Tool_JA の作者・協力者情報および非商用ソース公開ライセンス（DH_Tool_JA Custom Source-Available Non-Commercial License）のご案内。",
    }),
  });

  /** `<meta name="description">` 要素参照。 */
  const descMetaEl =
    typeof document !== "undefined"
      ? document.querySelector('meta[name="description"]')
      : null;

  /** 初期読込時の既定タイトル・説明文（表紙へ戻した際に復元する）。 */
  const DEFAULT_SEO = Object.freeze({
    title:
      typeof document !== "undefined" && document.title
        ? document.title
        : FALLBACK_DEFAULT_SEO.title,
    description:
      descMetaEl && descMetaEl.getAttribute("content")
        ? descMetaEl.getAttribute("content")
        : FALLBACK_DEFAULT_SEO.description,
  });

  /** 直近に適用済みの正規キー（不要な DOM 更新を抑制する）。 */
  let lastAppliedKey = null;

  /* ===================================================================
     2. ハッシュ解決・メタ情報同期関数
     =================================================================== */

  /**
   * URL ハッシュ文字列から `PAGE_SEO_MAP` の正規キー（表紙の場合は空文字）を解決する。
   * @param {string} rawHash URL ハッシュ（`#` あり／なし両対応）
   * @returns {string} 解決済みページキー（表紙は `""`）
   */
  function resolveSeoKey(rawHash) {
    const cleaned = String(rawHash || "").replace(/^#/, "").trim();
    if (!cleaned || cleaned === "cover" || cleaned === "top") {
      return "";
    }

    const lower = cleaned.toLowerCase();
    if (Object.prototype.hasOwnProperty.call(HASH_ALIASES, lower)) {
      return HASH_ALIASES[lower];
    }

    const numMatch = PAGE_NUM_RE.exec(lower);
    if (numMatch) {
      const pageIndex = Number(numMatch[1]) - 1;
      if (pageIndex >= 0 && pageIndex < PAGE_ORDER.length) {
        return PAGE_ORDER[pageIndex];
      }
      return "";
    }

    if (Object.prototype.hasOwnProperty.call(PAGE_SEO_MAP, lower)) {
      return lower;
    }

    return "";
  }

  /**
   * 指定ハッシュに対応するタイトル・説明文を `document` へ反映する。
   * @param {string} rawHash URL ハッシュ
   * @returns {{ key: string, title: string, description: string }} 適用結果
   */
  function applySeoForHash(rawHash) {
    const key = resolveSeoKey(rawHash);
    const entry = key ? PAGE_SEO_MAP[key] : null;
    const nextTitle = entry ? entry.title + SITE_SUFFIX : DEFAULT_SEO.title;
    const nextDesc = entry ? entry.description : DEFAULT_SEO.description;

    if (key !== lastAppliedKey) {
      lastAppliedKey = key;
      if (typeof document !== "undefined") {
        if (document.title !== nextTitle) {
          document.title = nextTitle;
        }
        if (descMetaEl && descMetaEl.getAttribute("content") !== nextDesc) {
          descMetaEl.setAttribute("content", nextDesc);
        }
      }
    }

    return {
      key: key,
      title: nextTitle,
      description: nextDesc,
    };
  }

  /**
   * 現在の `window.location.hash` を読み取りメタ情報を同期する。
   */
  function syncSeoFromLocation() {
    try {
      const currentHash = root.location ? root.location.hash : "";
      applySeoForHash(currentHash);
    } catch (_err) {
      // メタ同期失敗時もアプリ本体へ影響させない
    }
  }

  /**
   * `history.replaceState` によるページめくり時のハッシュ更新も捕捉できるよう安全にフックする。
   */
  function installHistoryHook() {
    try {
      if (!root.history || typeof root.history.replaceState !== "function") {
        return;
      }
      const origReplaceState = root.history.replaceState;
      if (origReplaceState.__dhWikiSeoWrapped) {
        return;
      }
      const wrappedReplaceState = function (state, unused, url) {
        try {
          return origReplaceState.apply(this, arguments);
        } finally {
          try {
            if (typeof url === "string" && url.charAt(0) === "#") {
              applySeoForHash(url);
            } else {
              syncSeoFromLocation();
            }
          } catch (_seoErr) {
            // メタ同期の例外を元処理へ伝播させない
          }
        }
      };
      wrappedReplaceState.__dhWikiSeoWrapped = true;
      root.history.replaceState = wrappedReplaceState;
    } catch (_hookErr) {
      // replaceState の上書きが制限される環境では hashchange のみで動作
    }
  }

  /**
   * イベントリスナー登録と初期メタ同期を実行する。
   */
  function initSeo() {
    installHistoryHook();
    if (typeof root.addEventListener === "function") {
      root.addEventListener("hashchange", syncSeoFromLocation);
      root.addEventListener("popstate", syncSeoFromLocation);
    }
    syncSeoFromLocation();
  }

  /* ===================================================================
     3. モジュール公開・初期化実行
     =================================================================== */

  if (NS.seo) {
    return;
  }

  NS.seo = Object.freeze({
    resolveSeoKey: resolveSeoKey,
    applySeoForHash: applySeoForHash,
    syncSeoFromLocation: syncSeoFromLocation,
  });

  initSeo();
})(typeof globalThis !== "undefined" ? globalThis : window);
