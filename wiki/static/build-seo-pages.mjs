/**
 * @fileoverview DH_Tool_JA ガイド Wiki の静的 SEO 記事ページ（7 種）および sitemap.xml を
 * `wiki/js/catalog.js` を単一情報源（Single Source of Truth）として生成するスクリプト。
 *
 * 実行方法:
 *   node wiki/static/build-seo-pages.mjs
 */

import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

// ============================================================================
// 1. パス・サイト共通定数・リンク・画像・ナビゲーション定義
// ============================================================================

/** スクリプト自身の絶対パス。 */
const SCRIPT_PATH = fileURLToPath(import.meta.url);

/** 静的 SEO 記事を格納するディレクトリ名（`wiki/static/`）。 */
const STATIC_DIR_NAME = "static";

/** `wiki/static/` ディレクトリ。 */
const STATIC_DIR = path.dirname(SCRIPT_PATH);

/** `wiki/` ルートディレクトリ。 */
const WIKI_DIR = path.resolve(STATIC_DIR, "..");

/** カタログ設定ファイルのパス。 */
const CATALOG_PATH = path.join(WIKI_DIR, "js", "catalog.js");

/** サイトマップ出力先パス。 */
const SITEMAP_PATH = path.join(WIKI_DIR, "sitemap.xml");

/** ブック版の総ページ数（`js/seo.js` の `PAGE_ORDER` と一致）。 */
const BOOK_PAGE_COUNT = 28;

/** サイト共通メタ定数。 */
const SITE = Object.freeze({
  origin: "https://dh.asashishi.com",
  name: "DH_Tool_JA — Dread Hunger 日本語ガイド Wiki",
  author: "アサネオン",
  verificationToken: "AhDZa8INUye-v-pEtQISnJxjNPaHAxZGRj2kxzgQ2QI",
  publishedDate: "2026-04-01",
  lastModified: "2026-12-15",
  ogImage:
    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1418630/ss_62aae690307c00937ba95b2f542148b1d244a847.1920x1080.jpg",
  ogImageWidth: 1920,
  ogImageHeight: 1080,
  ogImageAlt: "極海に停泊する Dread Hunger（ドレッドハンガー）の探検艦",
  fontsHref:
    "https://fonts.googleapis.com/css2?family=Bodoni+Moda:opsz,wght@6..96,500;6..96,700&family=IBM+Plex+Mono:wght@400;500&display=swap",
});

/** 外部参照リンク定数（`js/dom.js` と同一）。 */
const LINKS = Object.freeze({
  releases: "https://github.com/AsaNeonSama/DH_Tool_JA/releases",
  repo: "https://github.com/AsaNeonSama/DH_Tool_JA",
  license: "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/LICENSE",
  vanillaZip:
    "https://drive.google.com/file/d/1Nkk0RSHosRKIn8dsu6OkkjQXerrHHebH/view?usp=sharing",
  hamachi: "https://www.vpn.net/",
  steamStore: "https://store.steampowered.com/app/1418630/",
  collaboratorHinamon: "https://x.com/0achad0",
});

/** 簡易インライン記法（**太字** / `コード` / [[キー]]）。 */
const INLINE_TOKEN_RE = /\*\*([^*]+)\*\*|`([^`]+)`|\[\[([^\]]+)\]\]/g;

/** 静的記事ページ 7 種のナビゲーション定義（ページャー順と一致）。 */
const NAV_PAGES = Object.freeze([
  Object.freeze({
    slug: "play",
    navLabel: "サ終後の遊び方",
    crumbLabel: "サ終後の遊び方・自鯖比較ガイド",
    bookHash: "quickstart",
    priority: "0.95",
    changefreq: "weekly",
  }),
  Object.freeze({
    slug: "setup",
    navLabel: "導入・立て方",
    crumbLabel: "個人サーバー立て方・導入手順",
    bookHash: "usage",
    priority: "0.9",
    changefreq: "weekly",
  }),
  Object.freeze({
    slug: "spells",
    navLabel: "新呪文・PAK",
    crumbLabel: "カスタムスペル新呪文 6 種＆PAK MOD",
    bookHash: "spells",
    priority: "0.9",
    changefreq: "weekly",
  }),
  Object.freeze({
    slug: "mods",
    navLabel: "全MOD・VC",
    crumbLabel: "Dread Hunger MOD 全一覧・独自VC",
    bookHash: "features",
    priority: "0.9",
    changefreq: "weekly",
  }),
  Object.freeze({
    slug: "console",
    navLabel: "F10コンソール",
    crumbLabel: "F10 デバッグコンソール早見表",
    bookHash: "console",
    priority: "0.8",
    changefreq: "monthly",
  }),
  Object.freeze({
    slug: "security",
    navLabel: "警告対処",
    crumbLabel: "安全警告（Edge / SmartScreen）対処",
    bookHash: "security",
    priority: "0.8",
    changefreq: "monthly",
  }),
  Object.freeze({
    slug: "privacy",
    navLabel: "プライバシー・通信",
    crumbLabel: "個人情報方針・通信先一覧・奥付",
    bookHash: "privacy",
    priority: "0.7",
    changefreq: "monthly",
  }),
]);

/** 掲載スクリーンショットの実寸メタデータ（`wiki/public/*.png`）。 */
const SCREENSHOTS = Object.freeze({
  steamLocal: Object.freeze({
    file: "steam_ローカルファイル閲覧.png",
    w: 951,
    h: 654,
    alt: "Steam ライブラリで Dread Hunger を右クリックし「管理」から「ローカルファイルを閲覧」を開く手順",
  }),
  placeClient: Object.freeze({
    file: "配置位置_クライアント.png",
    w: 1122,
    h: 686,
    alt: "DH_ClientLauncher.exe を Dread Hunger フォルダ直下（DreadHunger.exe と同じ階層）へ配置した例",
  }),
  placeServer: Object.freeze({
    file: "配置位置_サーバー.png",
    w: 1122,
    h: 686,
    alt: "DH_ServerLauncher.exe を Dread Hunger WindowsServer フォルダ直下（DreadHungerServer.exe と同じ階層）へ配置した例",
  }),
  vanillaOk: Object.freeze({
    file: "正常例_公式オリジナルファイル.png",
    w: 1120,
    h: 685,
    alt: "正常例：公式オリジナルサーバー構成（基本 3 ファイル・.pdb の有無は問わない）",
  }),
  legacyNg: Object.freeze({
    file: "非対応例_旧コミュニティMOD構成.png",
    w: 1120,
    h: 685,
    alt: "非対応例：Patches や frida.dll 等の旧コミュニティ版 MOD ファイルが残っている状態",
  }),
  driveDownload: Object.freeze({
    file: "公式オリジナルファイル_ダウンロード手順.png",
    w: 1040,
    h: 636,
    alt: "Google Drive の確認画面で青い「エラーを無視してダウンロード」ボタンをクリックする手順",
  }),
  edgeStep1: Object.freeze({
    file: "edge_セキュリティ警告_手順1.png",
    w: 1698,
    h: 1020,
    alt: "Microsoft Edge のダウンロード欄で「...」メニューから「保存」をクリックする手順 1",
  }),
  edgeStep2: Object.freeze({
    file: "edge_セキュリティ警告_手順2.png",
    w: 1698,
    h: 1020,
    alt: "Microsoft Edge の警告ダイアログで青い「削除 ∨」矢印から「保持する」をクリックする手順 2",
  }),
});

/** 導入手順 5 ステップ定義（可視本文と HowTo 構造化データで 100% 共有）。 */
const SETUP_HOWTO_STEPS = Object.freeze([
  Object.freeze({
    id: "step-01",
    badge: "STEP 01",
    name: "GitHub Releases からランチャーをダウンロード",
    text: "配布元の GitHub Releases ページの Assets から、参加のみの方は DH_ClientLauncher.exe を、サーバーを立てるホストは DH_ClientLauncher.exe と DH_ServerLauncher.exe の両方をそのまま保存します（ZIP 解凍不要・Windows 64-bit Steam 版対応）。Edge や Windows SmartScreen の警告が出た場合は安全警告の対処手順に沿って保存・実行してください。",
  }),
  Object.freeze({
    id: "step-02",
    badge: "STEP 02",
    name: "Steam から Dread Hunger のインストールフォルダを開く",
    text: "Steam ライブラリで Dread Hunger を右クリックし、「管理」→「ローカルファイルを閲覧」からゲームのルートフォルダを開きます。",
  }),
  Object.freeze({
    id: "step-03",
    badge: "STEP 03",
    name: "クライアント・サーバー各 EXE を所定フォルダ直下へ配置",
    text: "DH_ClientLauncher.exe は Dread Hunger\\ フォルダ直下（DreadHunger.exe と同じ場所）へ、ホスト用の DH_ServerLauncher.exe は Dread Hunger\\WindowsServer\\ 直下（DreadHungerServer.exe と同じ場所）へ配置します。旧コミュニティ版 MOD が残っている場合は、先に WindowsServer\\DreadHunger\\Binaries\\Win64 フォルダを丸ごと削除してから Steam の整合性確認または公式オリジナル ZIP で復元してください。",
  }),
  Object.freeze({
    id: "step-04",
    badge: "STEP 04",
    name: "必要に応じて PAK MOD を導入しゲームを起動",
    text: "Steam を起動した状態で DH_ClientLauncher.exe を開き、新呪文 6 種・クエスト日本語化・旧広漠マップを使う場合は「MOD管理」タブからワンクリックでダウンロードします（SHA-512 検証・.sig 自動生成）。その後「起動・設定」タブで「ゲーム起動」を押します（既定の EOS 修復・UE デバッグコンソールは ON のままで OK）。",
  }),
  Object.freeze({
    id: "step-05",
    badge: "STEP 05",
    name: "個人サーバーを起動して接続・出航する",
    text: "ホストは DH_ServerLauncher.exe でマップ・試合ルール・MOD を選んでサーバーを起動します（既定 UDP ポート 7895 / 7897）。参加者はゲーム内の「出航」または F10 コンソールからローカル IP（127.0.0.1:7895）や Hamachi IP を指定して接続します（ロビーホストが F10 で open IP:ポート を実行すると全員まとめて移動可能）。",
  }),
]);

/** ページ別 FAQ データ（可視 <dl> 本文と FAQPage JSON-LD で 100% 同一文言を使用）。 */
const PAGE_FAQS = Object.freeze({
  play: Object.freeze([
    Object.freeze({
      q: "Dread Hunger（ドレッドハンガー・ドレハン）は公式サーバー終了後（サ終後）でも現在遊べますか？",
      a: "はい、Steam ライブラリに Windows 64-bit 版の Dread Hunger を所有していれば現在もマルチプレイで遊べます。公式ゲームフォルダ内に同梱されている専用サーバー（WindowsServer）を利用し、DH_Tool_JA のサーバーランチャーとクライアントランチャーで自鯖（個人・ローカルサーバー）を立てて仲間とプレイできます。",
    }),
    Object.freeze({
      q: "今から Steam で Dread Hunger を新規購入できますか？",
      a: "2023 年 12 月 1 日をもって Steam ストアでの新規販売は終了しており、2024 年 1 月 1 日に公式サーバーも終了しました。すでに Steam ライブラリに購入済みのアカウントであれば、現在もゲームのインストールおよび個人サーバーでのプレイが可能です。",
    }),
    Object.freeze({
      q: "個人サーバー（自鯖）を立てるのにルーターのポート開放は必須ですか？",
      a: "必須ではありません。ポート開放（既定 UDP 7895 / 7897）の代わりに、Hamachi などの仮想 LAN ツールを使えばホストの仮想 IP（例：25.x.x.x:7895）へ直接接続できます。また独自 3D 近接ボイスチャットを使う場合もゲーム本体と同じ UDP ポートを共有するため追加のポート開放は不要です。",
    }),
    Object.freeze({
      q: "Discord のサーバーボットと個人サーバー（DH_Tool_JA 自鯖）の違いは何ですか？",
      a: "Discord のサーバーボットはコマンドだけで外部クラウド上に部屋を立てられる手軽さがある一方、DH_Tool_JA を使った自鯖は手元の PC で身内専用サーバーを無料・無制限に運用でき、EOS 再接続バグ修正・同ポート連続開局・独自 3D 近接ボイチャ・クエスト日本語化・旧広漠マップ・新呪文 6 種（新サボ）・20 種以上のサーバー MOD・アプリ内管理コンソールを日本語 GUI から一括操作できる点が大きな特徴です。",
    }),
  ]),
  setup: Object.freeze([
    Object.freeze({
      q: "DreadHunger（ドレッドハンガー・ドレハン）はサ終後（公式サービス終了後）でも遊べますか？個人サーバーの立て方は？",
      a: "はい、Windows 64-bit Steam 版の Dread Hunger をお持ちであれば、DH_Tool_JA を使って仲間と個人用専用サーバー（自鯖）で遊べます。参加者は DH_ClientLauncher.exe を Dread Hunger\\ 直下に配置して Steam 起動状態で「ゲーム起動」を押し、ホストは DH_ServerLauncher.exe を Dread Hunger\\WindowsServer\\ 直下に配置してマップ・ルール・MOD を選んで起動します（既定 UDP ポート 7895 / 7897、Hamachi やローカル IP で接続可能）。",
    }),
    Object.freeze({
      q: "Steam が起動していないと出た場合はどうすればいいですか？",
      a: "案内の「Steam を起動する」を押すか、手動で Steam にログインしてから「ゲーム起動」を押してください。",
    }),
    Object.freeze({
      q: "DreadHungerServer-Win64-Shipping.pdb は必要ですか？旧コミュニティ版 MOD が残っている場合は？",
      a: "DreadHungerServer-Win64-Shipping.pdb は、あってもなくても問題なく動作します。Steam の整合性確認で戻る 4 ファイル構成、簡易 ZIP の 3 ファイル構成のどちらも正常に起動できます。なお WindowsServer\\DreadHunger\\Binaries\\Win64\\ に旧コミュニティ版の Patches・frida.dll・frida.config・patched.exe が残っていると競合してクラッシュします。Steam の整合性確認だけでは残った旧 MOD ファイルは消えないため、必ず先に WindowsServer\\DreadHunger\\Binaries\\Win64 フォルダを丸ごと削除してから復元してください。",
    }),
    Object.freeze({
      q: "2 試合目のポート番号が変わったのはなぜですか？",
      a: "既定では連続開局トラブル防止のため 7895 と 7897 を交互に切替えます。固定したい場合はサーバーランチャーの「基本設定」タブで交互切替を OFF にしてください。",
    }),
  ]),
  spells: Object.freeze([
    Object.freeze({
      q: "カスタムスペル（新呪文 6 種・新サボ）やクエスト日本語化・旧広漠 PAK の導入方法は？",
      a: "DH_ClientLauncher.exe の「MOD管理」タブからワンクリックで導入できます。ダウンロード後の SHA-512 改ざん検証、公式 .sig 署名の自動生成、DreadHunger\\Content\\Paks\\~dh_tool_mods\\ への隔離配置まで自動で完了します。",
    }),
    Object.freeze({
      q: "新呪文（新サボ）がロビーの馬車に出てこない場合は？",
      a: "新呪文はロビーにある馬車から選択・装備します（5 種ごとのページ送り対応・ロビー図鑑での解説動画表示にも対応）。表示されない場合はクライアント「MOD管理」タブで DH_TotemSpells_Client_p.pak が検証済みになっているか確認し、サーバー側でも「カスタムスペル(新呪文6種)」を ON にしてください。",
    }),
    Object.freeze({
      q: "サーバー側にもクライアント用の .pak ファイルを配置する必要がありますか？",
      a: "いいえ、サーバーへの PAK 配置は不要です。ホストは DH_ServerLauncher.exe で「カスタムスペル(新呪文6種)」にチェックを入れるだけで動作します。参加者全員のみクライアント「MOD管理」タブから DH_TotemSpells_Client_p.pak を導入してください。",
    }),
    Object.freeze({
      q: "クライアント PAK MOD を入れると他の MOD や公式ファイルが壊れませんか？",
      a: "DH_Tool_JA が導入する PAK は専用フォルダ Content\\Paks\\~dh_tool_mods\\ に隔離配置されるため、公式ファイルや他の PAK へ上書き影響を与えません。不要になった場合も「MOD管理」タブまたは同フォルダ削除だけで元に戻せます。",
    }),
  ]),
  console: Object.freeze([
    Object.freeze({
      q: "F10 デバッグコンソールでロビー全員をまとめて専用サーバーへ移動できますか？",
      a: "はい。DH_ClientLauncher.exe の「UE デバッグコンソール」（既定 ON）を有効にしてゲームを起動し、ロビーのホストが F10（推奨）または ~ キーから「open <IP>:<ポート>」（例：open 127.0.0.1:7895）を実行すると、ロビー内のクルー全員がはぐれずまとめて専用サーバーへ移動できます。",
    }),
    Object.freeze({
      q: "F10 キーを押してもデバッグコンソールが開かない場合は？",
      a: "DH_ClientLauncher.exe の「起動・設定」タブで「UE デバッグコンソール」が ON になっているか確認し、必ず DH_ClientLauncher.exe からゲームを起動してください。キーボード配列によっては F10 以外に ~ キーでも開閉できます。",
    }),
    Object.freeze({
      q: "Summon・Slomo・God などの検証コマンドはマルチプレイでも使えますか？",
      a: "ToggleDebugCamera・Slomo・God などのクライアント検証コマンドは主にソロ・ロビー用です。専用サーバーの試合中に召喚・傀儡切替・ステータス変更・アイテム付与・キックなどを行いたい場合は、ホスト側の DH_ServerLauncher.exe に内蔵された「コンソール」タブを使用してください。",
    }),
  ]),
  security: Object.freeze([
    Object.freeze({
      q: "ブラウザや Windows SmartScreen・Defender で「安全ではない可能性があります」と警告が出るのはなぜですか？",
      a: "非商用の個人制作ツールで高額な企業向け電子署名（コードサイニング証明書）を取得していないこと、およびゲーム本体ファイルを壊さないよう起動中のメモリ上へ修正パッチや MOD を読み込む方式をとっているため、ブラウザやセキュリティソフトが自動で警告・誤検知を出す場合があります。",
    }),
    Object.freeze({
      q: "本当に安全かどうかを確認するチェック方法はありますか？",
      a: "必ず公式の配布元である GitHub Releases から取得し、再配布ファイルは使わないでください。ソースコードは GitHub で公開済みで誰でも処理内容を確認でき、さらにランチャー更新時は SHA-256、PAK MOD 取得時は SHA-512 で改ざんチェックが自動実行されます。",
    }),
    Object.freeze({
      q: "Windows SmartScreen の青い警告画面は毎回表示されますか？",
      a: "いいえ。初回起動時に「詳細情報」→「実行」を選択すれば、同じ実行ファイルでは次回以降表示されなくなります。",
    }),
  ]),
});

// ============================================================================
// 2. カタログ読込・HTML 生成ヘルパー関数
// ============================================================================

/**
 * `wiki/js/catalog.js` を Node `vm` サンドボックスで読み込み、カタログ定義オブジェクトを返す。
 * @returns {Record<string, any>} `DH_WIKI_CATALOG` オブジェクト
 */
function loadCatalog() {
  const source = fs.readFileSync(CATALOG_PATH, "utf8");
  const sandbox = { window: {} };
  sandbox.globalThis = sandbox;
  vm.runInNewContext(source, sandbox, { filename: CATALOG_PATH });
  const catalog = sandbox.DH_WIKI_CATALOG || sandbox.window.DH_WIKI_CATALOG;
  if (!catalog || !catalog.meta) {
    throw new Error("DH_WIKI_CATALOG の読み込みに失敗しました: " + CATALOG_PATH);
  }
  return catalog;
}

/**
 * HTML テキスト・属性値向けに特殊文字を安全にエスケープする。
 * @param {string} value 入力文字列
 * @returns {string} エスケープ済み文字列
 */
function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/**
 * XML 要素テキスト向けに特殊文字をエスケープする。
 * @param {string} value 入力文字列
 * @returns {string} エスケープ済み文字列
 */
function escapeXml(value) {
  return escapeHtml(value);
}

/**
 * `catalog.js` 互換の簡易インライン記法（`**太字**` / `` `コード` `` / `[[キー]]`）を
 * HTML エスケープ済みの安全なマークアップへ変換する。
 * @param {string} raw 記法付き文字列
 * @returns {string} HTML 文字列
 */
function richHtml(raw) {
  const text = String(raw ?? "");
  const re = new RegExp(INLINE_TOKEN_RE.source, "g");
  let out = "";
  let last = 0;
  let match;
  while ((match = re.exec(text)) !== null) {
    if (match.index > last) {
      out += escapeHtml(text.slice(last, match.index));
    }
    if (match[1] !== undefined) {
      out += `<strong>${richHtml(match[1])}</strong>`;
    } else if (match[2] !== undefined) {
      out += `<code>${escapeHtml(match[2])}</code>`;
    } else if (match[3] !== undefined) {
      out += `<kbd>${escapeHtml(match[3])}</kbd>`;
    }
    last = re.lastIndex;
  }
  if (last < text.length) {
    out += escapeHtml(text.slice(last));
  }
  return out;
}

/**
 * 外部リンク `<a>` HTML を生成する。
 * @param {string} href 遷移先 URL
 * @param {string} label 表示ラベル
 * @returns {string} HTML 文字列
 */
function extLinkHtml(href, label) {
  return `<a href="${escapeHtml(href)}" target="_blank" rel="noopener noreferrer">${escapeHtml(label)}</a>`;
}

/**
 * JSON-LD オブジェクトを `<script type="application/ld+json">` 向けに安全に直列化する。
 * @param {object} graphObj JSON-LD オブジェクト
 * @returns {string} 整形済み JSON 文字列
 */
function serializeJsonLd(graphObj) {
  return JSON.stringify(graphObj, null, 2).replace(/<\//g, "<\\/");
}

/**
 * 静的記事ページの正規 HTTPS URL（`https://dh.asashishi.com/static/<slug>/`）を生成する。
 * @param {string} slug ページスラッグ
 * @returns {string} 正規 URL
 */
function staticPageUrl(slug) {
  return `${SITE.origin}/${STATIC_DIR_NAME}/${slug}/`;
}

/**
 * 公開 PNG ファイルの相対パス（`../../public/...`）を生成する。
 * @param {string} filename ファイル名
 * @returns {string} 相対 URL
 */
function publicImgRel(filename) {
  return `../../public/${filename}`;
}

/**
 * 公開 PNG ファイルの正規 HTTPS URL（パーセントエンコード済み）を生成する。
 * @param {string} filename ファイル名
 * @returns {string} 絶対 URL
 */
function publicImgAbs(filename) {
  return `${SITE.origin}/public/${encodeURIComponent(filename)}`;
}

/**
 * スクリーンショット `<figure>` プレート HTML を生成する。
 * @param {object} opts プレート設定
 * @param {{ file: string, w: number, h: number, alt: string }} opts.img 画像メタ
 * @param {string} opts.caption キャプション（簡易インライン記法対応）
 * @param {"ok"|"ng"|""} [opts.state] 枠色修飾
 * @param {string} [opts.prefix] 先頭強調ラベル
 * @returns {string} HTML 文字列
 */
function renderPlate({ img, caption, state = "", prefix = "" }) {
  const cls = state ? `art-plate is-${state}` : "art-plate";
  const prefixHtml = prefix
    ? `<span class="${state === "ok" ? "art-ok-label" : "art-ng-label"}">${escapeHtml(prefix)}</span>`
    : "";
  return [
    `<figure class="${cls}">`,
    `  <div class="art-plate-frame">`,
    `    <img src="${escapeHtml(publicImgRel(img.file))}" alt="${escapeHtml(img.alt)}" width="${img.w}" height="${img.h}" loading="lazy" decoding="async">`,
    `  </div>`,
    `  <figcaption>${prefixHtml}${richHtml(caption)}</figcaption>`,
    `</figure>`,
  ].join("\n");
}

/**
 * ページ内目次チップ HTML を生成する。
 * @param {Array<{ id: string, label: string }>} items 目次項目
 * @returns {string} HTML 文字列
 */
function renderInPageToc(items) {
  const links = items
    .map((item) => `<a href="#${escapeHtml(item.id)}">${escapeHtml(item.label)}</a>`)
    .join("\n      ");
  return [
    `<nav class="art-toc" aria-label="このページの目次">`,
    `  <p class="art-toc-title">このページの内容</p>`,
    `  <div class="art-toc-links">`,
    `      ${links}`,
    `  </div>`,
    `</nav>`,
  ].join("\n");
}

/**
 * FAQ リスト HTML を生成する（JSON-LD `FAQPage` と完全一致のテキストを使用）。
 * @param {readonly Array<{ q: string, a: string }>} faqs FAQ 配列
 * @returns {string} HTML 文字列
 */
function renderFaqList(faqs) {
  const items = faqs
    .map(
      (item) => [
        `  <div class="art-faq-item">`,
        `    <dt>Q. ${escapeHtml(item.q)}</dt>`,
        `    <dd>${escapeHtml(item.a)}</dd>`,
        `  </div>`,
      ].join("\n"),
    )
    .join("\n");
  return `<dl class="art-faq">\n${items}\n</dl>`;
}

/**
 * MOD・設定・自動パッチ共通カード HTML を生成する。
 * @param {object} opts カード設定
 * @returns {string} HTML 文字列
 */
function renderCatalogCard({ num = "", title, badges = [], file = "", description, tiers = [], note = "" }) {
  const headParts = [];
  if (num) {
    headParts.push(`<span class="art-card-num">${escapeHtml(num)}</span>`);
  }
  headParts.push(`<h3 class="art-card-title">${escapeHtml(title)}</h3>`);
  for (const badge of badges) {
    const cls = badge.cls ? `art-badge ${badge.cls}` : "art-badge";
    headParts.push(`<span class="${cls}">${escapeHtml(badge.label)}</span>`);
  }
  if (file) {
    headParts.push(`<span class="art-card-file">${escapeHtml(file)}</span>`);
  }

  const lines = [
    `<article class="art-card">`,
    `  <div class="art-card-head">${headParts.join("")}</div>`,
    `  <p>${richHtml(description)}</p>`,
  ];

  if (tiers.length > 0) {
    const tierCells = tiers
      .map(
        (t) =>
          `<div class="art-tier-cell"><span>${escapeHtml(t.label)}</span><strong>${escapeHtml(t.value)}</strong></div>`,
      )
      .join("");
    lines.push(`  <div class="art-tiers">${tierCells}</div>`);
  }
  if (note) {
    lines.push(`  <p class="art-card-note">${richHtml(note)}</p>`);
  }
  lines.push(`</article>`);
  return lines.join("\n");
}

/**
 * 全ページ共通の JSON-LD 基礎エンティティ（WebSite / Person / VideoGame）を返す。
 * @returns {Array<object>} 共通エンティティ配列
 */
function createBaseGraphEntities() {
  return [
    {
      "@type": "WebSite",
      "@id": `${SITE.origin}/#website`,
      url: `${SITE.origin}/`,
      name: SITE.name,
      inLanguage: "ja",
      publisher: { "@id": `${SITE.origin}/#author` },
      about: { "@id": `${SITE.origin}/#videogame` },
    },
    {
      "@type": "Person",
      "@id": `${SITE.origin}/#author`,
      name: SITE.author,
      url: LINKS.repo,
    },
    {
      "@type": "VideoGame",
      "@id": `${SITE.origin}/#videogame`,
      name: "Dread Hunger",
      alternateName: ["DreadHunger", "ドレッドハンガー", "ドレハン"],
      url: LINKS.steamStore,
      sameAs: [LINKS.steamStore],
      identifier: {
        "@type": "PropertyValue",
        propertyID: "SteamAppID",
        value: "1418630",
      },
      gamePlatform: ["PC", "Windows 64-bit", "Steam"],
      applicationCategory: "Game",
      operatingSystem: "Windows 64-bit",
    },
  ];
}

/**
 * 共通 BreadcrumbList / WebPage / TechArticle JSON-LD エンティティを構築する。
 * @param {object} page ページ定義
 * @returns {Array<object>} JSON-LD ノード配列
 */
function createArticleGraphNodes(page) {
  const canonicalUrl = staticPageUrl(page.slug);
  const webPageId = `${canonicalUrl}#webpage`;
  const breadcrumbId = `${canonicalUrl}#breadcrumb`;
  const articleId = `${canonicalUrl}#article`;

  const nodes = [
    ...createBaseGraphEntities(),
    {
      "@type": "BreadcrumbList",
      "@id": breadcrumbId,
      itemListElement: [
        {
          "@type": "ListItem",
          position: 1,
          name: "DH_Tool_JA — Dread Hunger 日本語ガイド Wiki",
          item: `${SITE.origin}/`,
        },
        {
          "@type": "ListItem",
          position: 2,
          name: page.nav.crumbLabel,
          item: canonicalUrl,
        },
      ],
    },
    {
      "@type": "WebPage",
      "@id": webPageId,
      url: canonicalUrl,
      name: page.title,
      description: page.description,
      isPartOf: { "@id": `${SITE.origin}/#website` },
      about: { "@id": `${SITE.origin}/#videogame` },
      mainEntity: { "@id": articleId },
      breadcrumb: { "@id": breadcrumbId },
      inLanguage: "ja",
      datePublished: SITE.publishedDate,
      dateModified: SITE.lastModified,
      primaryImageOfPage: {
        "@type": "ImageObject",
        url: SITE.ogImage,
        width: SITE.ogImageWidth,
        height: SITE.ogImageHeight,
      },
    },
    {
      "@type": "TechArticle",
      "@id": articleId,
      url: canonicalUrl,
      mainEntityOfPage: { "@id": webPageId },
      headline: page.headline,
      alternativeHeadline: page.altHeadline,
      inLanguage: "ja",
      datePublished: SITE.publishedDate,
      dateModified: SITE.lastModified,
      image: {
        "@type": "ImageObject",
        url: SITE.ogImage,
        width: SITE.ogImageWidth,
        height: SITE.ogImageHeight,
      },
      author: { "@id": `${SITE.origin}/#author` },
      publisher: { "@id": `${SITE.origin}/#author` },
      about: { "@id": `${SITE.origin}/#videogame` },
      keywords: page.keywords,
      description: page.description,
    },
  ];

  if (page.extraJsonLd && page.extraJsonLd.length > 0) {
    nodes.push(...page.extraJsonLd);
  }
  return nodes;
}

/**
 * FAQPage JSON-LD ノードを構築する。
 * @param {string} slug ページスラッグ
 * @param {readonly Array<{ q: string, a: string }>} faqs FAQ 配列
 * @returns {object} FAQPage ノード
 */
function createFaqJsonLd(slug, faqs) {
  const canonicalUrl = staticPageUrl(slug);
  return {
    "@type": "FAQPage",
    "@id": `${canonicalUrl}#faq`,
    url: canonicalUrl,
    inLanguage: "ja",
    mainEntity: faqs.map((item) => ({
      "@type": "Question",
      name: item.q,
      acceptedAnswer: {
        "@type": "Answer",
        text: item.a,
      },
    })),
  };
}

/**
 * 共通 HTML シェルに各ページ本文・メタ・JSON-LD を流し込み完全な HTML 文書を返す。
 * @param {object} page ページ定義
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {string} 完全な HTML 文書
 */
function renderFullHtml(page, catalog) {
  const version = catalog.meta.version;
  const commandsUrl = catalog.meta.commandsDocUrl;
  const canonicalUrl = staticPageUrl(page.slug);
  const bookUrl = `../../#${page.nav.bookHash}`;
  const currentIdx = NAV_PAGES.findIndex((p) => p.slug === page.slug);
  const prevNav = currentIdx > 0 ? NAV_PAGES[currentIdx - 1] : null;
  const nextNav = currentIdx >= 0 && currentIdx < NAV_PAGES.length - 1 ? NAV_PAGES[currentIdx + 1] : null;

  const navLinksHtml = NAV_PAGES.map((item) => {
    const currentAttr = item.slug === page.slug ? ' aria-current="page"' : "";
    return `<a class="art-nav-link" href="../${item.slug}/"${currentAttr}>${escapeHtml(item.navLabel)}</a>`;
  }).join("\n        ");

  const footerNavLinks = NAV_PAGES.map(
    (item) => `<a href="../${item.slug}/">${escapeHtml(item.crumbLabel)}</a>`,
  ).join("\n        ");

  const pagerParts = [];
  if (prevNav) {
    pagerParts.push(
      [
        `<a class="art-pager-link is-prev" href="../${prevNav.slug}/">`,
        `  <span class="art-pager-dir">‹ 前の記事</span>`,
        `  <span class="art-pager-label">${escapeHtml(prevNav.crumbLabel)}</span>`,
        `</a>`,
      ].join("\n"),
    );
  }
  if (nextNav) {
    pagerParts.push(
      [
        `<a class="art-pager-link is-next" href="../${nextNav.slug}/">`,
        `  <span class="art-pager-dir">次の記事 ›</span>`,
        `  <span class="art-pager-label">${escapeHtml(nextNav.crumbLabel)}</span>`,
        `</a>`,
      ].join("\n"),
    );
  }

  const jsonLd = serializeJsonLd({
    "@context": "https://schema.org",
    "@graph": createArticleGraphNodes(page),
  });

  return `<!DOCTYPE html>
<html lang="ja">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover">
  <title>${escapeHtml(page.title)}</title>
  <meta name="description" content="${escapeHtml(page.description)}">
  <meta name="keywords" content="${escapeHtml(page.keywords)}">
  <meta name="author" content="${escapeHtml(SITE.author)}">
  <meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1">
  <meta name="googlebot" content="index, follow, max-image-preview:large, max-snippet:-1">
  <meta name="google-site-verification" content="${SITE.verificationToken}" />
  <meta name="format-detection" content="telephone=no">
  <meta name="theme-color" content="#07090d">
  <link rel="canonical" href="${escapeHtml(canonicalUrl)}">
  <link rel="alternate" hreflang="ja" href="${escapeHtml(canonicalUrl)}">
  <link rel="alternate" hreflang="x-default" href="${escapeHtml(canonicalUrl)}">

  <!-- Open Graph / SNS シェアメタ -->
  <meta property="og:type" content="article">
  <meta property="og:url" content="${escapeHtml(canonicalUrl)}">
  <meta property="og:locale" content="ja_JP">
  <meta property="og:site_name" content="${escapeHtml(SITE.name)}">
  <meta property="og:title" content="${escapeHtml(page.title)}">
  <meta property="og:description" content="${escapeHtml(page.description)}">
  <meta property="og:image" content="${escapeHtml(SITE.ogImage)}">
  <meta property="og:image:width" content="${SITE.ogImageWidth}">
  <meta property="og:image:height" content="${SITE.ogImageHeight}">
  <meta property="og:image:type" content="image/jpeg">
  <meta property="og:image:alt" content="${escapeHtml(SITE.ogImageAlt)}">
  <meta property="article:published_time" content="${SITE.publishedDate}T00:00:00+09:00">
  <meta property="article:modified_time" content="${SITE.lastModified}T00:00:00+09:00">

  <!-- X (Twitter) Card -->
  <meta name="twitter:card" content="summary_large_image">
  <meta name="twitter:title" content="${escapeHtml(page.title)}">
  <meta name="twitter:description" content="${escapeHtml(page.description)}">
  <meta name="twitter:image" content="${escapeHtml(SITE.ogImage)}">
  <meta name="twitter:image:alt" content="${escapeHtml(SITE.ogImageAlt)}">

  <!-- Favicon -->
  <link rel="icon" href="../../public/favicon.ico" sizes="any">
  <link rel="icon" type="image/png" href="../../public/favicon.png" sizes="256x256">
  <link rel="apple-touch-icon" href="../../public/favicon.png">

  <!-- 構造化データ (JSON-LD) -->
  <script type="application/ld+json">
${jsonLd}
  </script>

  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="${SITE.fontsHref}" rel="stylesheet">
  <link rel="stylesheet" href="../article.css">
</head>
<body>
  <a class="skip-link" href="#main-content">本文へスキップ</a>

  <header class="art-topbar">
    <div class="art-topbar-inner">
      <a class="art-brand" href="../../" title="DH_Tool_JA ブック版トップへ">
        <img class="art-brand-icon" src="../../public/favicon.png" alt="" width="24" height="24" loading="lazy" decoding="async" aria-hidden="true">
        <span>DH_Tool_JA</span>
      </a>

      <nav class="art-nav" aria-label="記事版ガイドメニュー">
        ${navLinksHtml}
      </nav>

      <a class="art-book-cta" href="${escapeHtml(bookUrl)}">本で読む</a>
    </div>
  </header>

  <main id="main-content" class="art-shell">
    <article class="art-sheet">
      <nav class="art-breadcrumb" aria-label="パンくずリスト">
        <ol>
          <li><a href="../../">DH_Tool_JA Wiki（ブック版）</a></li>
          <li aria-current="page">${escapeHtml(page.nav.crumbLabel)}</li>
        </ol>
      </nav>

      <header class="art-header">
        <span class="art-kicker">${escapeHtml(page.kicker)}</span>
        <h1 class="art-title">${escapeHtml(page.headline)}</h1>
        <div class="art-meta">
          <span class="art-meta-pill">${escapeHtml(version)}</span>
          <span>対象: Windows 64-bit（Steam 版 Dread Hunger）</span>
          <span>更新日: ${SITE.lastModified}</span>
        </div>
        <p class="art-lead">${richHtml(page.lead)}</p>
      </header>

      ${page.bodyHtml}

      <aside class="art-book-banner" aria-label="ページめくりブック版への案内">
        <div>
          <strong>ページめくり本バージョンでも閲覧できます（全 ${BOOK_PAGE_COUNT} ページ）</strong>
          <p>クリック拡大・コマンドワンクリックコピー対応のグリモア版トップへ直接開きます。</p>
        </div>
        <a class="art-book-cta" href="${escapeHtml(bookUrl)}">該当章を本で読む</a>
      </aside>

      <nav class="art-pager" aria-label="前後の記事ナビゲーション">
        ${pagerParts.join("\n        ")}
      </nav>
    </article>
  </main>

  <footer class="art-footer">
    <div class="art-footer-inner">
      <nav class="art-footer-nav" aria-label="記事版ガイド一覧">
        <a href="../../">ブック版トップ</a>
        ${footerNavLinks}
      </nav>
      <div class="art-footer-nav">
        ${extLinkHtml(LINKS.releases, "GitHub Releases ↗")}
        ${extLinkHtml(LINKS.repo, "ソースコード ↗")}
        ${extLinkHtml(commandsUrl, "F10 コマンド完全版 (COMMANDS.md) ↗")}
        ${extLinkHtml(LINKS.license, "非商用ライセンス ↗")}
      </div>
      <p class="art-footer-credit">DH_Tool_JA ${escapeHtml(version)} — 作者：${escapeHtml(SITE.author)} / Build With Antigravity（Dread Hunger の権利は各権利者に帰属します）</p>
    </div>
  </footer>
</body>
</html>
`;
}

// ============================================================================
// 3. 7 ページの個別コンテンツビルダー
// ============================================================================

/**
 * 1. `wiki/static/play/index.html`（サ終後の遊び方・自鯖比較・マップ／役職／呪文ガイド）を構築する。
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {object} ページ定義
 */
function buildPlayPage(catalog) {
  const nav = NAV_PAGES[0];
  const version = catalog.meta.version;
  const faqs = PAGE_FAQS.play;
  const spellCount = catalog.customSpells.length;
  const spellNamesJoined = catalog.customSpells.map((s) => s.title).join("・");
  const totalServerMods =
    catalog.linkedServerMods.length +
    catalog.defaultPatches.length +
    catalog.practicalMods.length +
    catalog.funMods.length;

  const toc = renderInPageToc([
    { id: "after-shutdown", label: "2024 年公式サ終後の現状と遊べる条件" },
    { id: "compare-methods", label: "サ終後に遊ぶ 3 つの方法の比較" },
    { id: "game-basics", label: "マップ・役職・呪文（新サボ）対応表" },
    { id: "route-guide", label: "目的別ガイドへの最短ルート" },
    { id: "faq", label: "よくある質問 (FAQ)" },
  ]);

  const compareRows = [
    [
      "**DH_Tool_JA＋個人サーバー（自鯖）**",
      "無料・日本語 GUI で起動＆設定",
      `EOS 再接続バグ修正・同ポート連続開局・乱入防止・独自 3D ボイチャ・新呪文 ${spellCount} 種（新サボ）・クエスト日本語化・旧広漠・20 種以上の MOD・アプリ内管理コンソール対応。ポート開放または Hamachi で身内プレイ可能。`,
    ],
    [
      "**Discord サーバーボット**",
      "Discord コマンドでクラウド部屋生成",
      "自宅 PC でサーバーを動かさず IP を発行できる手軽さがある一方、細かな日本語 GUI 管理・クライアント側の EOS 再接続修正・独自 3D ボイチャ・クエスト日本語化等は別途必要。",
    ],
    [
      "**公式同梱 WindowsServer をそのまま起動**",
      "追加ツール不要（コマンド操作）",
      "バニラ（原版）構成でローカルサーバーを動かせるが、切断後の再接続不能バグ・同ポート連続開局不可・途中乱入・空室 10 秒終了などの不具合や MOD 管理を自力で対処する必要がある。",
    ],
  ];
  const compareRowsHtml = compareRows
    .map(
      ([method, ease, detail]) =>
        `<tr><td>${richHtml(method)}</td><td>${escapeHtml(ease)}</td><td>${richHtml(detail)}</td></tr>`,
    )
    .join("\n        ");

  const elementRows = [
    [
      "**マップ 3 種**",
      "広漠の地（Expanse）／ 進入路（Approach）／ 山頂（Summit）",
      "旧広漠マップ復元 PAK（`Old_Expanse_p.pak`）、マップ補強（山頂・広漠）、観光モード（山頂・広漠）に対応。",
    ],
    [
      "**陣営・役職（8 役職）**",
      "探検家（クルー：船長・牧師・料理人・医師・技師・猟師・海兵・航海士）vs 闇の傀儡（スラール／裏切り者）",
      "役職ランダム、狂人モード、ミステリーモード（傀儡 0 人＋AI 悪霊）、全員バックパック等のサーバー MOD で試合展開を拡張可能。",
    ],
    [
      "**トーテム呪文（サボタージュ）**",
      `原版 5 種（幽霊歩き・ホワイトアウト・人食い人種・ドッペルゲンガー・沈黙）＋ 新呪文 ${spellCount} 種（新サボ）`,
      `新サボ（${spellNamesJoined}）、開幕沈黙、全サボタージュなどに対応。`,
    ],
    [
      "**クエスト・通信・VC**",
      "英語のままだった全 14 種クエスト・EOS 接続・近接ボイスチャット",
      "全 14 種クエスト日本語化 PAK、EOS 再接続修正、同 UDP ポート共有の独自 3D 近接ボイチャ、F10 `open` 全員移動を搭載。",
    ],
  ];
  const elementRowsHtml = elementRows
    .map(
      ([cat, vanilla, dhTool]) =>
        `<tr><td>${richHtml(cat)}</td><td>${escapeHtml(vanilla)}</td><td>${richHtml(dhTool)}</td></tr>`,
    )
    .join("\n        ");

  const bodyHtml = [
    toc,
    `<section id="after-shutdown" class="art-section">`,
    `  <h2 class="art-h2">2024 年の公式サーバー終了（サ終）後も現在遊べる理由</h2>`,
    `  <p>極地サバイバル人狼ゲーム <strong>Dread Hunger（ドレッドハンガー / ドレハン）</strong>は、2023 年 12 月 1 日に Steam での新規販売が停止され、<strong>2024 年 1 月 1 日をもって公式サーバーが終了（サ終）</strong>しました。</p>`,
    `  <p>しかし、開発元より専用サーバープログラム（<code>WindowsServer</code> / <code>LinuxServer</code>）が Steam のゲームフォルダ内に同梱公開されているため、<strong>すでに Steam ライブラリに Dread Hunger（Windows 64-bit 版）を所有しているプレイヤーであれば、個人サーバー（自鯖・ローカルサーバー）を立てて現在も仲間とマルチプレイが可能</strong>です。</p>`,
    `  <div class="art-callout is-ok">`,
    `    <span class="art-callout-title">DH_Tool_JA（無料・非商用・ソース公開）でできること</span>`,
    `    <p><strong>DH_Tool_JA</strong> は、サ終後の自鯖運用でつまずきやすい「起動・ポート切替・切断後の再接続不能（EOS バグ）・部外者の乱入・旧コミュニティ MOD との競合」をまとめて解決し、さらに<strong>新呪文 ${spellCount} 種（新サボ）・全 14 種クエスト日本語化・旧広漠マップ（Old Expanse）・全 ${totalServerMods} 種のサーバー MOD・独自 3D 近接ボイチャ</strong>を日本語画面からワンクリックで扱えるランチャーです。</p>`,
    `  </div>`,
    `</section>`,

    `<section id="compare-methods" class="art-section">`,
    `  <h2 class="art-h2">サ終後に Dread Hunger を遊ぶ 3 つの方法の比較</h2>`,
    `  <p>現在、日本のドレハンプレイヤーがマルチプレイを行う方法は大きく 3 パターンに分かれます。身内での定期開催や日本語環境・MOD 導入を重視する場合は <strong>DH_Tool_JA を使った自鯖（個人サーバー）</strong>が最も扱いやすい構成です。</p>`,
    `  <div class="art-table-wrap">`,
    `    <table class="art-table">`,
    `      <thead><tr><th>プレイ方式</th><th>特徴</th><th>できること・注意点</th></tr></thead>`,
    `      <tbody>`,
    `        ${compareRowsHtml}`,
    `      </tbody>`,
    `    </table>`,
    `  </div>`,
    `  <p>具体的なサーバー立て方とクライアント導入手順（画像 6 枚付き）は <a href="../setup/">個人サーバー立て方・自鯖導入手順ページ</a> で 5 ステップに分けて解説しています。</p>`,
    `</section>`,

    `<section id="game-basics" class="art-section">`,
    `  <h2 class="art-h2">マップ・役職・サボタージュ（呪文）と DH_Tool_JA 対応早見表</h2>`,
    `  <p>Dread Hunger（極地サバイバル人狼）は、8 人の探検家（クルー）が船で脱出を目指す中で、2 人の闇の傀儡（スラール／裏切り者）がトーテム呪文（サボタージュ）や妨害で進行を阻むマルチプレイゲームです。DH_Tool_JA では原版の各要素を壊さずに拡張できます。</p>`,
    `  <div class="art-table-wrap">`,
    `    <table class="art-table">`,
    `      <thead><tr><th>ゲーム要素</th><th>原版（バニラ）構成</th><th>DH_Tool_JA の対応・拡張機能</th></tr></thead>`,
    `      <tbody>`,
    `        ${elementRowsHtml}`,
    `      </tbody>`,
    `    </table>`,
    `  </div>`,
    `  <p>新呪文 ${spellCount} 種（新サボ）やクエスト日本語化・旧広漠 PAK の詳細は <a href="../spells/">新サボ＆クライアント PAK MOD ガイド</a>、全 ${totalServerMods} 種のサーバー MOD と独自 3D ボイチャは <a href="../mods/">Dread Hunger MOD 全一覧ページ</a> をご覧ください。</p>`,
    `</section>`,

    `<section id="route-guide" class="art-section">`,
    `  <h2 class="art-h2">目的別ガイドへの最短ルート</h2>`,
    `  <div class="art-grid-2">`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">これから始める方</span>`,
    `      <h3>導入・自鯖の立て方</h3>`,
    `      <ul>`,
    `        <li><a href="../setup/">個人サーバー立て方・導入手順（画像 6 枚）</a></li>`,
    `        <li><a href="../security/">Edge・Windows SmartScreen 警告の対処手順</a></li>`,
    `        <li><a href="../privacy/">個人情報方針・全 5 種の通信先一覧・ライセンス</a></li>`,
    `      </ul>`,
    `    </div>`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">MOD・上級操作を探す方</span>`,
    `      <h3>新サボ・MOD・F10 コマンド</h3>`,
    `      <ul>`,
    `        <li><a href="../spells/">カスタムスペル新呪文 ${spellCount} 種（新サボ）＆PAK MOD</a></li>`,
    `        <li><a href="../mods/">サーバー MOD 全一覧・EOS 再接続修正・独自ボイチャ</a></li>`,
    `        <li><a href="../console/">F10 デバッグコンソール早見表・open 全員移動</a></li>`,
    `      </ul>`,
    `    </div>`,
    `  </div>`,
    `</section>`,

    `<section id="faq" class="art-section">`,
    `  <h2 class="art-h2">サ終後の遊び方・自鯖に関するよくある質問（FAQ）</h2>`,
    renderFaqList(faqs),
    `</section>`,
  ].join("\n");

  return {
    slug: nav.slug,
    nav,
    title: "Dread Hunger サ終後の遊び方・自鯖とDiscord Bot比較｜DH_Tool_JA Wiki",
    description:
      "ドレッドハンガー（DreadHunger・ドレハン）2024年公式サーバー終了後も現在遊ぶ方法を解説。Steam所有済みアカウントでの個人サーバー（自鯖）構築とDiscordボットの違い、広漠の地・進入路・山頂や傀儡の新サボ・日本語化MOD対応をまとめました。",
    keywords:
      "Dread Hunger,DreadHunger,ドレッドハンガー,ドレハン,サ終,サ終後,サービス終了後,公式サーバー終了,2024年1月1日,今から遊ぶ方法,現在,遊び方,自鯖,個人サーバー,ローカルサーバー,Discord Bot,サーバーボット,サバイバル人狼,広漠の地,進入路,山頂,傀儡,スラール,サボタージュ,新サボ,MOD,DH_Tool_JA",
    kicker: `Overview — Playing After Official Shutdown (${version})`,
    headline: "Dread Hunger サ終後の遊び方・自鯖比較・マップ／傀儡ガイド",
    altHeadline: `2024 年公式サーバー終了後も Steam 版で遊べる個人サーバー（自鯖）と DH_Tool_JA ${version} 全体ガイド`,
    lead: "2024 年 1 月 1 日の公式サーバー終了（サ終）後も、所有済みの Steam 版 **Dread Hunger（ドレッドハンガー・ドレハン）**は個人サーバー（自鯖）で仲間と遊べます。現在の遊び方の比較と、DH_Tool_JA で拡張できるマップ・役職・新サボ・MOD の全体像をまとめました。",
    bodyHtml,
    extraJsonLd: [createFaqJsonLd(nav.slug, faqs)],
    sitemapImages: [],
  };
}

/**
 * 2. `wiki/static/setup/index.html`（個人サーバー立て方・導入手順・旧 MOD 復元）を構築する。
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {object} ページ定義
 */
function buildSetupPage(catalog) {
  const nav = NAV_PAGES[1];
  const version = catalog.meta.version;
  const canonicalUrl = staticPageUrl(nav.slug);
  const faqs = PAGE_FAQS.setup;

  const toc = renderInPageToc([
    { id: "which-exe", label: "どっちの EXE を使う？" },
    { id: "steps", label: "導入 5 ステップ" },
    { id: "legacy-restore", label: "旧コミュニティ MOD 確認・復元" },
    { id: "update", label: "アップデート方法" },
    { id: "faq", label: "よくある質問 (FAQ)" },
  ]);

  const bodyHtml = [
    toc,
    `<section id="which-exe" class="art-section">`,
    `  <h2 class="art-h2">どっちの EXE を使えばいい？</h2>`,
    `  <p>ZIP の解凍や面倒なファイル差し替えはありません。Windows 64-bit（Steam 版）で 3 分ほどあれば、DreadHunger（ドレッドハンガー・ドレハン）のサ終後も個人サーバーで遊べます。</p>`,
    `  <div class="art-grid-2">`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">参加するプレイヤー全員</span>`,
    `      <h3>クライアントランチャー</h3>`,
    `      <span class="art-box-mono">DH_ClientLauncher.exe</span>`,
    `      <ul>`,
    `        <li>${richHtml("普段のゲーム起動用（**Steam を起動した状態で**使います）")}</li>`,
    `        <li>${richHtml("切断後の再接続バグ修正・[[F10]] コンソールを自動有効化")}</li>`,
    `        <li>新呪文などの PAK MOD（DreadHunger Mods）をワンクリック導入</li>`,
    `        <li>${richHtml("置く場所：`Dread Hunger\\` 直下")}</li>`,
    `      </ul>`,
    `    </div>`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">部屋を立てるホストだけ</span>`,
    `      <h3>サーバーランチャー</h3>`,
    `      <span class="art-box-mono">DH_ServerLauncher.exe</span>`,
    `      <ul>`,
    `        <li>専用サーバーを立ててマップ・ルール・MOD を選ぶ用</li>`,
    `        <li>20 種以上のサーバー MOD を画面からチェックするだけ</li>`,
    `        <li>試合終了後の自動再起動・アプリ内管理コンソールつき</li>`,
    `        <li>${richHtml("置く場所：`Dread Hunger\\WindowsServer\\` 直下")}</li>`,
    `      </ul>`,
    `    </div>`,
    `  </div>`,
    `  <div class="art-callout">`,
    `    <p>${richHtml("サーバーに入るだけの人は `DH_ClientLauncher.exe` だけで OK！ 実用系・バラエティ系 MOD だけの部屋なら原版からも入れますが、再接続修正や新呪文・クエスト日本語化を使う場合は参加者もランチャーから起動してください。")}</p>`,
    `  </div>`,
    `</section>`,

    `<section id="steps" class="art-section">`,
    `  <h2 class="art-h2">導入から出航までの 5 ステップ</h2>`,
    `  <div class="art-step-list">`,

    `    <section id="${SETUP_HOWTO_STEPS[0].id}" class="art-step">`,
    `      <div class="art-step-head">`,
    `        <span class="art-step-badge">${SETUP_HOWTO_STEPS[0].badge}</span>`,
    `        <h3 class="art-step-title">${escapeHtml(SETUP_HOWTO_STEPS[0].name)}</h3>`,
    `      </div>`,
    `      <p>配布元の ${extLinkHtml(LINKS.releases, "GitHub Releases ページ")} の <strong>Assets</strong> から、参加のみの方は <code>DH_ClientLauncher.exe</code> を、サーバーを立てるホストは <code>DH_ClientLauncher.exe</code> と <code>DH_ServerLauncher.exe</code> の両方をそのまま保存します（ZIP 解凍不要・Windows 64-bit Steam 版対応）。Edge や Windows SmartScreen の警告が出た場合は <a href="../security/">安全警告の対処手順</a> に沿って保存・実行してください。</p>`,
    `    </section>`,

    `    <section id="${SETUP_HOWTO_STEPS[1].id}" class="art-step">`,
    `      <div class="art-step-head">`,
    `        <span class="art-step-badge">${SETUP_HOWTO_STEPS[1].badge}</span>`,
    `        <h3 class="art-step-title">${escapeHtml(SETUP_HOWTO_STEPS[1].name)}</h3>`,
    `      </div>`,
    `      <p>${richHtml("Steam ライブラリで **Dread Hunger** を右クリックし、**「管理」→「ローカルファイルを閲覧」** からゲームのルートフォルダを開きます。")}</p>`,
    renderPlate({
      img: SCREENSHOTS.steamLocal,
      caption:
        "`.exe` 本体はこのフォルダ構成どおりに配置してください（デスクトップ等からのショートカット起動は可）。",
    }),
    `    </section>`,

    `    <section id="${SETUP_HOWTO_STEPS[2].id}" class="art-step">`,
    `      <div class="art-step-head">`,
    `        <span class="art-step-badge">${SETUP_HOWTO_STEPS[2].badge}</span>`,
    `        <h3 class="art-step-title">${escapeHtml(SETUP_HOWTO_STEPS[2].name)}</h3>`,
    `      </div>`,
    `      <p>${richHtml("`DH_ClientLauncher.exe` は **`Dread Hunger\\` フォルダ直下**（`DreadHunger.exe` と同じ場所）へ、ホスト用の `DH_ServerLauncher.exe` は **`Dread Hunger\\WindowsServer\\` 直下**（`DreadHungerServer.exe` と同じ場所）へ配置します。旧コミュニティ版 MOD が残っている場合は下の復元手順で公式オリジナル構成へ戻してください。")}</p>`,
    `      <div class="art-plate-pair">`,
    renderPlate({
      img: SCREENSHOTS.placeClient,
      caption: "クライアント配置例：`DreadHunger.exe` と同じ階層に並べます。",
    }),
    renderPlate({
      img: SCREENSHOTS.placeServer,
      caption: "サーバー配置例：`DreadHungerServer.exe` と同じ階層に置きます。",
    }),
    `      </div>`,
    `      <div class="art-callout">`,
    `        <p>${richHtml("初回起動時に設定ファイル `launcher_config.json` が同じ場所へ自動生成されます。またサーバーを動かすと `patch_runtime_*.log` が作成されますが、直近 **3 試合分のみ保持** して古いログは自動削除されます。")}</p>`,
    `      </div>`,
    `    </section>`,

    `    <section id="${SETUP_HOWTO_STEPS[3].id}" class="art-step">`,
    `      <div class="art-step-head">`,
    `        <span class="art-step-badge">${SETUP_HOWTO_STEPS[3].badge}</span>`,
    `        <h3 class="art-step-title">${escapeHtml(SETUP_HOWTO_STEPS[3].name)}</h3>`,
    `      </div>`,
    `      <p>${richHtml(`**Steam を起動した状態**で \`DH_ClientLauncher.exe\` を開き、新呪文 ${catalog.customSpells.length} 種・クエスト日本語化・旧広漠マップを使う場合は **「MOD管理」** タブからワンクリックでダウンロードします（SHA-512 検証・\`.sig\` 自動生成）。その後 **「起動・設定」** タブで **「ゲーム起動」** を押します（既定の EOS 修復・UE デバッグコンソールは ON のままで OK）。`)}</p>`,
    `    </section>`,

    `    <section id="${SETUP_HOWTO_STEPS[4].id}" class="art-step">`,
    `      <div class="art-step-head">`,
    `        <span class="art-step-badge">${SETUP_HOWTO_STEPS[4].badge}</span>`,
    `        <h3 class="art-step-title">${escapeHtml(SETUP_HOWTO_STEPS[4].name)}</h3>`,
    `      </div>`,
    `      <p>${richHtml("ホストは `DH_ServerLauncher.exe` でマップ・試合ルール・MOD を選んでサーバーを起動します（既定 UDP ポート `7895` / `7897`）。参加者はゲーム内の「出航」または [[F10]] コンソールからローカル IP（`127.0.0.1:7895`）や")} ${extLinkHtml(LINKS.hamachi, "Hamachi")} IP（<code>25.x.x.x</code>＋ポート番号）を指定して接続します（ロビーホストが <kbd>F10</kbd> で <code>open &lt;IP&gt;:&lt;ポート&gt;</code> を実行すると全員まとめて移動可能）。</p>`,
    `      <div class="art-box">`,
    `        <span class="art-box-label">接続入力の例</span>`,
    `        <ul>`,
    `          <li>${richHtml("**自分の PC の部屋に入る（ローカル）**：`127.0.0.1:7895`（ランチャー表示ポートに合わせる）")}</li>`,
    `          <li>${extLinkHtml(LINKS.hamachi, "Hamachi")} ${richHtml("**で遊ぶ**：ホストの Hamachi IP（`25.x.x.x`）＋ ポート番号")}</li>`,
    `          <li>${richHtml("**ロビー全員で同時移動**：ロビーのホストが [[F10]] → `open 127.0.0.1:7895`（または `open <IP>:<ポート>`）を実行（詳しくは ") }<a href="../console/">F10 コンソール早見表</a>）</li>`,
    `        </ul>`,
    `      </div>`,
    `    </section>`,

    `  </div>`,
    `</section>`,

    `<section id="legacy-restore" class="art-section">`,
    `  <h2 class="art-h2">【ホスト重要】旧コミュニティ版 MOD の確認と公式オリジナル復元</h2>`,
    `  <p>${richHtml("`WindowsServer\\DreadHunger\\Binaries\\Win64\\` に昔の `Patches`・`frida.dll`・`frida.config`・`patched.exe` が残っていると、**古い仕組みと競合してクラッシュします。**ホストの方は起動前に必ず確認してください。")}</p>`,
    `  <div class="art-callout is-ok">`,
    `    <span class="art-callout-title">DreadHungerServer-Win64-Shipping.pdb は有無どちらでも動作します</span>`,
    `    <p>${richHtml("`DreadHungerServer-Win64-Shipping.pdb` は、あってもなくても問題なく動作します（Steam 復元は `.pdb` 込み 4 ファイル、簡易 ZIP は 3 ファイルでどちらも正常です）。")}</p>`,
    `  </div>`,
    `  <div class="art-plate-pair">`,
    renderPlate({
      img: SCREENSHOTS.vanillaOk,
      state: "ok",
      prefix: "OK（正常例）：",
      caption: "基本 3 ファイルのみ（`.pdb` は有無どちらでも OK）",
    }),
    renderPlate({
      img: SCREENSHOTS.legacyNg,
      state: "ng",
      prefix: "NG（旧 MOD 混在）：",
      caption: "`Patches`・`frida.dll` 等が残っている → 下の手順で公式オリジナルへ復元",
    }),
    `  </div>`,

    `  <h3 class="art-h3">公式オリジナルへ戻す 2 つの方法</h3>`,
    `  <p>${richHtml("念のため既存の `Win64` フォルダを別場所へバックアップしたうえで、次のどちらかで復元します（`.pdb` の有無は問いません）。")}</p>`,
    `  <div class="art-grid-2">`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">方法 A（おすすめ・確実）</span>`,
    `      <h3>Steam の整合性チェックで復元</h3>`,
    `      <p>${richHtml("**前提：先に `WindowsServer\\DreadHunger\\Binaries\\Win64` フォルダを丸ごと削除してください**（残った旧 MOD ファイルは整合性チェックでは消えません）。その後、Steam で Dread Hunger を右クリック →「プロパティ」→「インストール済みファイル」→ **「ゲームファイルの整合性を確認」** を実行します（`.pdb` を含む 4 ファイルが戻ります）。")}</p>`,
    `    </div>`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">方法 B（かんたん・約 37.3 MB）</span>`,
    `      <h3>簡易ダウンロード ZIP を使う</h3>`,
    `      <p>${richHtml("`Win64` フォルダ内を空にしてから")} ${extLinkHtml(LINKS.vanillaZip, "公式オリジナルサーバーファイル（Google Drive）")} ${richHtml("を解凍し、中の 3 ファイル（`.pdb` なし・そのまま動作可）を入れます。下のような画面が出たら青い **「エラーを無視してダウンロード」** を押してください。")}</p>`,
    `    </div>`,
    `  </div>`,
    renderPlate({
      img: SCREENSHOTS.driveDownload,
      caption: "Google Drive の確認画面：サイズ上限によりスキャン省略の確認が出ますが、青いボタンから保存できます。",
    }),
    `</section>`,

    `<section id="update" class="art-section">`,
    `  <h2 class="art-h2">アップデート方法</h2>`,
    `  <p>${richHtml("両ランチャー右下の **「更新確認」** ボタンから、最新の **正式版（Release）** と開発中の **テスト版（Pre-Release）** を確認できます。")}</p>`,
    `  <p>${richHtml("そのままボタンひとつでダウンロード → 改ざんチェック（**SHA-256**）→ 自動再起動まで完了します。PAK MOD に更新がある場合は「MOD管理」タブから再ダウンロードしてください。")}</p>`,
    `</section>`,

    `<section id="faq" class="art-section">`,
    `  <h2 class="art-h2">導入・接続のよくある質問（FAQ）</h2>`,
    renderFaqList(faqs),
    `</section>`,
  ].join("\n");

  const howToJsonLd = {
    "@type": "HowTo",
    "@id": `${canonicalUrl}#howto`,
    name: "DreadHunger（ドレッドハンガー・ドレハン）サ終後の個人サーバー立て方＆クライアントランチャー（DH_Tool_JA）導入手順",
    description:
      "サ終後（公式サーバー終了後）の DreadHunger（Windows 64-bit Steam 版）を、DH_Tool_JA クライアントランチャー・サーバーランチャーで起動して個人サーバーで遊ぶまでの 5 ステップ。",
    inLanguage: "ja",
    totalTime: "PT3M",
    about: { "@id": `${SITE.origin}/#videogame` },
    tool: [
      { "@type": "HowToTool", name: "Dread Hunger（Windows 64-bit Steam 版）" },
      { "@type": "HowToTool", name: "DH_ClientLauncher.exe（参加するプレイヤー全員）" },
      { "@type": "HowToTool", name: "DH_ServerLauncher.exe（個人サーバーを立てるホストのみ）" },
    ],
    step: SETUP_HOWTO_STEPS.map((step, index) => ({
      "@type": "HowToStep",
      position: index + 1,
      name: step.name,
      text: step.text,
      url: `${canonicalUrl}#${step.id}`,
    })),
  };

  return {
    slug: nav.slug,
    nav,
    title: "Dread Hunger サ終後の個人サーバー立て方・自鯖導入手順｜DH_Tool_JA Wiki",
    description:
      "ドレッドハンガー（DreadHunger・ドレハン）公式サーバー終了後もSteam版で遊べる個人・ローカルサーバー（自鯖）の立て方と無料ランチャー導入ガイド。配置・旧MOD復元（Win64削除→Steam整合性チェック）・Hamachi/F10 IP接続を画像6枚付きで解説。",
    keywords:
      "Dread Hunger,DreadHunger,ドレッドハンガー,ドレハン,DH_Tool_JA,サ終,サ終後,サービス終了後,個人サーバー,自鯖,ローカルサーバー,専用サーバー,サーバー立て方,サーバー建て方,導入手順,遊び方,MOD,Mods,DreadHunger Mods,旧MOD復元,WindowsServer,Win64,整合性チェック,Hamachi,F10,IP接続",
    kicker: `Chapter I — Voyage & Server Setup (${version})`,
    headline: "Dread Hunger サ終後の個人サーバー立て方・自鯖導入手順",
    altHeadline: `DH_Tool_JA ${version} クライアント・サーバー配置、旧 MOD 復元、接続・アップデート完全ガイド`,
    lead: "公式サーバー終了（サ終）後も Steam 版 Dread Hunger（ドレッドハンガー・ドレハン）を仲間と遊べる無料ランチャー **DH_Tool_JA** の導入ガイドです（自鯖と他方式の比較はサ終後の遊び方ガイドも参照）。ZIP 解凍なしで配置から MOD 導入・IP 接続まで 5 ステップで解説します。",
    bodyHtml,
    extraJsonLd: [howToJsonLd, createFaqJsonLd(nav.slug, faqs)],
    sitemapImages: [
      SCREENSHOTS.steamLocal,
      SCREENSHOTS.placeClient,
      SCREENSHOTS.placeServer,
      SCREENSHOTS.vanillaOk,
      SCREENSHOTS.legacyNg,
      SCREENSHOTS.driveDownload,
    ],
  };
}

/**
 * 3. `wiki/static/spells/index.html`（カスタムスペル新呪文＆クライアント PAK MOD）を構築する。
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {object} ページ定義
 */
function buildSpellsPage(catalog) {
  const nav = NAV_PAGES[2];
  const version = catalog.meta.version;
  const pakMods = catalog.pakMods;
  const customSpells = catalog.customSpells;
  const spellCount = customSpells.length;
  const spellNamesJoined = customSpells.map((s) => s.title).join("・");
  const spellNamesCsv = customSpells.map((s) => s.title).join(",");
  const serverSpellModTitle =
    (catalog.linkedServerMods[0] && catalog.linkedServerMods[0].title) || `カスタムスペル(新呪文${spellCount}種)`;
  const faqs = PAGE_FAQS.spells;

  const toc = renderInPageToc([
    { id: "pak-mods", label: `クライアント PAK MOD（${pakMods.length}種）` },
    { id: "custom-spells", label: `カスタムスペル新呪文 ${customSpells.length} 種（新サボ）` },
    { id: "how-to-equip", label: "使用時の前提・馬車での装備" },
    { id: "faq", label: "よくある質問 (FAQ)" },
  ]);

  const pakCardsHtml = pakMods
    .map((pak) => {
      const hasImage = Boolean(pak.image);
      const thumbHtml = hasImage
        ? [
            `  <div class="art-pak-thumb">`,
            `    <img src="${escapeHtml(pak.image)}" alt="${escapeHtml(pak.title)} のプレビュー" width="1280" height="720" loading="lazy" decoding="async">`,
            `  </div>`,
          ].join("\n")
        : "";
      return [
        `<article class="art-pak-card${hasImage ? "" : " no-thumb"}">`,
        thumbHtml,
        `  <div>`,
        `    <div class="art-card-head">`,
        `      <h3 class="art-card-title">${escapeHtml(pak.title)}</h3>`,
        `      <span class="art-card-file">${escapeHtml(pak.file)}</span>`,
        `    </div>`,
        `    <p>${richHtml(pak.description)}</p>`,
        `  </div>`,
        `</article>`,
      ]
        .filter(Boolean)
        .join("\n");
    })
    .join("\n");

  const spellCardsHtml = customSpells
    .map((spell) => {
      const badges = [];
      if (spell.badge) badges.push({ label: spell.badge, cls: "is-brass" });
      if (spell.cooldown) badges.push({ label: spell.cooldown, cls: "is-brass" });
      return renderCatalogCard({
        title: spell.title,
        badges,
        file: spell.file,
        description: spell.description,
        tiers: spell.tiers || [],
        note: spell.note || "",
      });
    })
    .join("\n");

  const bodyHtml = [
    toc,
    `<section id="pak-mods" class="art-section">`,
    `  <h2 class="art-h2">クライアント PAK MOD 一覧（全 ${pakMods.length} 種）</h2>`,
    `  <p>${richHtml("`DH_ClientLauncher.exe` の **「MOD管理」** タブからワンクリック導入できます。Cloudflare R2 から取得後、**SHA-512 検証**・公式 `.sig` 署名の自動生成・`DreadHunger\\Content\\Paks\\~dh_tool_mods\\` への隔離配置まで自動で完了します。")}</p>`,
    `  <div class="art-pak-list">`,
    pakCardsHtml,
    `  </div>`,
    `</section>`,

    `<section id="custom-spells" class="art-section">`,
    `  <h2 class="art-h2">カスタムスペル新呪文 ${customSpells.length} 種（新サボ）効果・段階一覧</h2>`,
    `  <p>原版 5 種のトーテム呪文に加え、傀儡（スラール）が装備できる <strong>新呪文 ${customSpells.length} 種（新サボ）</strong> を追加します。各呪文のクールダウン・段階 1〜3 の効果は以下のとおりです。</p>`,
    `  <div class="art-card-list">`,
    spellCardsHtml,
    `  </div>`,
    `</section>`,

    `<section id="how-to-equip" class="art-section">`,
    `  <h2 class="art-h2">使用時の前提・ロビー馬車での装備方法</h2>`,
    `  <div class="art-callout is-ok">`,
    `    <span class="art-callout-title">新呪文を使うための 3 ステップ</span>`,
    `    <ol>`,
    `      <li>${richHtml(`ホストは \`DH_ServerLauncher.exe\` で **「${serverSpellModTitle}」** を ON にしてサーバーを起動する（サーバーへの PAK 配置は不要）。`)}</li>`,
    `      <li>${richHtml("参加者全員は `DH_ClientLauncher.exe` の **「MOD管理」** タブから `DH_TotemSpells_Client_p.pak` をワンクリック導入し、検証済み表示を確認する。")}</li>`,
    `      <li>${richHtml("ゲーム起動後、**ロビーにある馬車**から新呪文を選択・装備して出航する（5 種ごとのページ送り・ロビー図鑑の解説動画に対応。霊界・分身固定の 5 枠構成は `05 五サボ三カスタム`、全呪文同時装備は `24 全サボタージュ` と併用可能）。")}</li>`,
    `    </ol>`,
    `  </div>`,
    `  <p>すべてのサーバー MOD や EOS 修復・独自 3D ボイチャの仕様は <a href="../mods/">DreadHunger Mod / Mods 全一覧ページ</a> もあわせてご覧ください。</p>`,
    `</section>`,

    `<section id="faq" class="art-section">`,
    `  <h2 class="art-h2">新呪文・PAK MOD のよくある質問（FAQ）</h2>`,
    renderFaqList(faqs),
    `</section>`,
  ].join("\n");

  return {
    slug: nav.slug,
    nav,
    title: `Dread Hunger 新サボ（新呪文${spellCount}種）・旧広漠・日本語化PAK｜DH_Tool_JA`,
    description: `ドレッドハンガー（DreadHunger・ドレハン）傀儡向け新サボ（カスタムスペル新呪文${spellCount}種：${spellNamesJoined}）と全14種クエスト日本語化・旧広漠マップ（Old Expanse）PAK MODの効果・魔導書ページ送り・導入手順を解説。`,
    keywords: `Dread Hunger,DreadHunger,ドレッドハンガー,ドレハン,DH_Tool_JA,カスタムスペル,新呪文,新サボ,新スペル,サボタージュ,トーテム呪文,傀儡,スラール,${spellNamesCsv},クエスト日本語化,旧広漠,Old Expanse,OldSky,PAK MOD,Mods,DreadHunger Mods`,
    kicker: `Chapter IV — Grimoire & Client PAKs (${version})`,
    headline: `カスタムスペル新呪文 ${spellCount} 種（新サボ）＆クライアント PAK MOD 完全ガイド`,
    altHeadline: `DH_Tool_JA ${version} 新呪文 ${spellCount} 種・全 14 種クエスト日本語化・旧広漠マップ（Old Expanse + OldSky）解説`,
    lead: `Dread Hunger（ドレハン）向けクライアント PAK MOD ${pakMods.length} 種と、ロビーの馬車から装備できる **カスタムスペル新呪文 ${spellCount} 種（新サボ）** のクールダウン・段階別効果・導入手順をまとめました（5 種ごとのページ送り対応）。`,
    bodyHtml,
    extraJsonLd: [createFaqJsonLd(nav.slug, faqs)],
    sitemapImages: [],
  };
}

/**
 * 4. `wiki/static/mods/index.html`（サーバー MOD 全一覧・EOS 再接続修正・独自 3D ボイチャ・管理機能）を構築する。
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {object} ページ定義
 */
function buildModsPage(catalog) {
  const nav = NAV_PAGES[3];
  const version = catalog.meta.version;
  const canonicalUrl = staticPageUrl(nav.slug);
  const clientOptions = catalog.clientOptions;
  const linked = catalog.linkedServerMods;
  const defaults = catalog.defaultPatches;
  const practical = catalog.practicalMods;
  const fun = catalog.funMods;
  const admins = catalog.serverAdminFeatures;
  const totalServerMods = linked.length + defaults.length + practical.length + fun.length;

  const toc = renderInPageToc([
    { id: "client-options", label: `クライアント設定・EOS修復・独自VC（${clientOptions.length}種）` },
    { id: "linked-mods", label: `クライアント連携サーバーMOD（${linked.length}種）` },
    { id: "default-patches", label: `常時自動適用パッチ（${defaults.length}種）` },
    { id: "practical-mods", label: `実用系サーバーMOD（${practical.length}種）` },
    { id: "fun-mods", label: `バラエティ・特殊MOD（${fun.length}種）` },
    { id: "server-admin", label: "サーバー管理機能＆交互ポート" },
  ]);

  const clientCardsHtml = clientOptions
    .map((opt) =>
      renderCatalogCard({
        title: opt.title,
        badges: [{ label: opt.defaultOn ? "既定 ON" : "既定 OFF", cls: opt.defaultOn ? "is-on" : "" }],
        description: opt.description,
      }),
    )
    .join("\n");

  const linkedCardsHtml = linked
    .map((mod) =>
      renderCatalogCard({
        num: mod.num,
        title: mod.title,
        badges: mod.requirement ? [{ label: mod.requirement, cls: "is-danger" }] : [],
        file: mod.file,
        description: mod.description,
      }),
    )
    .join("\n");

  const defaultCardsHtml = defaults
    .map((patch) =>
      renderCatalogCard({
        title: patch.title,
        badges: [{ label: "常時 ON", cls: "is-on" }],
        file: patch.file,
        description: patch.description,
      }),
    )
    .join("\n");

  const practicalCardsHtml = practical
    .map((mod) =>
      renderCatalogCard({
        num: mod.num,
        title: mod.title,
        badges: mod.conflict ? [{ label: mod.conflict, cls: "is-danger" }] : [],
        file: mod.file,
        description: mod.description,
      }),
    )
    .join("\n");

  const funCardsHtml = fun
    .map((mod) =>
      renderCatalogCard({
        num: mod.num,
        title: mod.title,
        badges: mod.conflict ? [{ label: mod.conflict, cls: "is-danger" }] : [],
        file: mod.file,
        description: mod.description,
      }),
    )
    .join("\n");

  const adminCardsHtml = admins
    .map((feat) =>
      renderCatalogCard({
        title: feat.title,
        badges: feat.badge ? [{ label: feat.badge, cls: "is-brass" }] : [],
        description: feat.description,
      }),
    )
    .join("\n");

  const ruleSpecs = [
    ["最大人数 ／ 傀儡人数", "`1〜8` 人 ／ `0〜8` 人（既定 `8` / `2`）"],
    ["暴風雪前日数 ／ 1 日の長さ", "`2〜7` 日 ／ `5〜16` 分（既定 `3` / `9`）"],
    ["動物ダメージ・寒さ・空腹", "`0.25〜3.0` 倍（既定 `1.0`）"],
    ["石炭の燃焼速度", "`0.1〜2.0` 倍（既定 `1.0`）"],
    ["ゲーム UDP ポート", "既定 `7895` / `7897`（2 ポート交互切替・固定を選択可）"],
  ];
  const ruleRowsHtml = ruleSpecs
    .map(
      ([label, val]) =>
        `<tr><td><strong>${escapeHtml(label)}</strong></td><td>${richHtml(val)}</td></tr>`,
    )
    .join("\n        ");

  const bodyHtml = [
    toc,
    `<section id="client-options" class="art-section">`,
    `  <h2 class="art-h2">クライアント設定オプション（EOS 再接続修正・F10・独自 3D ボイチャ）</h2>`,
    `  <p>${richHtml("`DH_ClientLauncher.exe` の「起動・設定」タブからワンクリックで切替できる 3 つの内蔵機能です。独自 3D 近接ボイスチャット（ボイチャ／自有音声）は公式 EOS ボイスが使える間は OFF のままで OK です。")}</p>`,
    `  <div class="art-card-list">`,
    clientCardsHtml,
    `  </div>`,
    `</section>`,

    `<section id="linked-mods" class="art-section">`,
    `  <h2 class="art-h2">クライアント必須の連携サーバー MOD（全 ${linked.length} 種）</h2>`,
    `  <p>ホストと参加者の双方で対応する PAK または DLL を有効にして使う連携 MOD です。新呪文の詳しい効果や段階表は <a href="../spells/">カスタムスペル新呪文 ${catalog.customSpells.length} 種＆PAK ガイド</a> をご覧ください。</p>`,
    `  <div class="art-card-list">`,
    linkedCardsHtml,
    `  </div>`,
    `</section>`,

    `<section id="default-patches" class="art-section">`,
    `  <h2 class="art-h2">常時自動適用 JS パッチ（全 ${defaults.length} 種）</h2>`,
    `  <p>サーバー起動時に毎回自動で読み込まれる基本パッチです。チェック操作は不要で、管理コンソール連携・切断通知・部外者乱入防止・満員誤判定や空室 10 秒自動終了の防止・食人鬼登攀補強が常に機能します。</p>`,
    `  <div class="art-card-list">`,
    defaultCardsHtml,
    `  </div>`,
    `</section>`,

    `<section id="practical-mods" class="art-section">`,
    `  <h2 class="art-h2">実用系サーバー単体 MOD（01〜13・全 ${practical.length} 種）</h2>`,
    `  <p>ホストがチェックを入れるだけで動作するサーバー単体 MOD です。<strong>参加者側の追加導入は不要</strong>で、原版クライアントから参加しても機能します（一部 MOD の併用不可バッジにご注意ください）。</p>`,
    `  <div class="art-card-list">`,
    practicalCardsHtml,
    `  </div>`,
    `</section>`,

    `<section id="fun-mods" class="art-section">`,
    `  <h2 class="art-h2">バラエティ・特殊サーバー単体 MOD（${fun[0].num}〜${fun[fun.length - 1].num}・全 ${fun.length} 種）</h2>`,
    `  <p>お祭り・練習・クルージング観賞用のユニークな特殊ルール MOD です。こちらも<strong>参加者側の追加導入は不要</strong>です。</p>`,
    `  <div class="art-card-list">`,
    funCardsHtml,
    `  </div>`,
    `</section>`,

    `<section id="server-admin" class="art-section">`,
    `  <h2 class="art-h2">サーバー管理機能・試合ルール・交互ポート（7895 / 7897）</h2>`,
    `  <div class="art-card-list">`,
    adminCardsHtml,
    `  </div>`,
    `  <h3 class="art-h3">調整できる主な試合ルール</h3>`,
    `  <div class="art-table-wrap">`,
    `    <table class="art-table">`,
    `      <thead><tr><th>設定項目</th><th>調整範囲・既定値</th></tr></thead>`,
    `      <tbody>`,
    `        ${ruleRowsHtml}`,
    `      </tbody>`,
    `    </table>`,
    `  </div>`,
    `  <p>管理コンソールおよびクライアント F10 コマンドの詳細は <a href="../console/">F10 デバッグコンソール早見表</a> をご覧ください。</p>`,
    `</section>`,
  ].join("\n");

  const softwareJsonLd = {
    "@type": "SoftwareApplication",
    "@id": `${SITE.origin}/#software`,
    name: "DH_Tool_JA",
    alternateName: [
      "DreadHunger Mod",
      "DreadHunger Mods",
      "Dread Hunger Mod",
      "Dread Hunger Mods",
      "DreadHunger 個人サーバーランチャー",
      "Dread Hunger MOD ランチャー",
      "ドレハン MOD",
    ],
    url: canonicalUrl,
    softwareVersion: version.replace(/^v/, ""),
    operatingSystem: "Windows 64-bit",
    applicationCategory: "GameApplication",
    applicationSubCategory: "Game Launcher & Community Mod Tool",
    inLanguage: "ja",
    isAccessibleForFree: true,
    offers: {
      "@type": "Offer",
      price: "0",
      priceCurrency: "JPY",
      availability: "https://schema.org/InStock",
    },
    author: { "@id": `${SITE.origin}/#author` },
    about: { "@id": `${SITE.origin}/#videogame` },
    downloadUrl: LINKS.releases,
    installUrl: LINKS.releases,
    license: LINKS.license,
    featureList: [
      "EOS 再接続バグ修正・同ポート連続開局対応",
      "UE デバッグコンソール（F10 / ロビーホスト全員同時移動 open コマンド）",
      "独自 3D 近接ボイスチャット（ボイチャ／同 UDP ポート共有・ノイズ抑制・エコー軽減）",
      `カスタムスペル新呪文 ${catalog.customSpells.length} 種（新サボ：${catalog.customSpells.map((s) => s.title).join("・")}）`,
      `サーバー MOD 全 ${totalServerMods} 種（連携 ${linked.length}・常時自動適用 ${defaults.length}・実用系 ${practical.length}・バラエティ ${fun.length}）`,
      "専用サーバー自動再起動・2 ポート交互切替（7895 / 7897）・アプリ内蔵管理コンソール",
    ],
    description: `DreadHunger Mod / DreadHunger Mods（Dread Hunger Mods）を一括管理できる非商用ランチャー DH_Tool_JA ${version}。サーバー MOD 全 ${totalServerMods} 種、EOS 再接続修正、独自 3D 近接ボイチャ、試合ルール調整と管理コンソールを内蔵。`,
  };

  return {
    slug: nav.slug,
    nav,
    title: "Dread Hunger MOD一覧（サーバーMOD・EOS再接続修正・独自VC）｜DH_Tool_JA",
    description: `DreadHunger Mods（ドレハンMOD）完全一覧。狂人モード・骨の短剣・全サボタージュ・観光モード等サーバーMOD全${totalServerMods}種、切断後のEOS再接続バグ修正、ポート開放不要の独自3D近接ボイチャ（VC）、試合ルール設定と管理コンソールを網羅。`,
    keywords:
      "Dread Hunger,DreadHunger,ドレッドハンガー,ドレハン,DH_Tool_JA,MOD,Mods,DreadHunger Mod,DreadHunger Mods,Dread Hunger Mods,サーバーMOD,EOS修復,再接続修正,独自VC,ボイチャ,ボイスチャット,ポート開放不要,狂人モード,骨の短剣,全サボタージュ,観光モード,交互ポート,7895,7897",
    kicker: `Chapter IV — Dread Hunger Mods & Server Arsenal (${version})`,
    headline: "Dread Hunger MOD 全一覧・EOS 再接続修正・独自 3D ボイチャ・サーバー管理",
    altHeadline: `DH_Tool_JA ${version} サーバー MOD 全 ${totalServerMods} 種（連携 ${linked.length}・自動適用 ${defaults.length}・実用 ${practical.length}・バラエティ ${fun.length}）と管理機能`,
    lead: `**Dread Hunger MOD（DreadHunger Mods）** をワンクリックで扱える DH_Tool_JA ${version} の全機能カタログです。サーバー MOD 全 ${totalServerMods} 種（連携 ${linked.length}・自動適用 ${defaults.length}・実用系 ${practical.length}・バラエティ ${fun.length}）、EOS 再接続修正、独自 3D 近接ボイスチャット（ボイチャ）、試合ルール調整と交互ポート 7895/7897 の仕様を網羅しています。`,
    bodyHtml,
    extraJsonLd: [softwareJsonLd],
    sitemapImages: [],
  };
}

/**
 * 5. `wiki/static/console/index.html`（F10 デバッグコンソール＆管理コンソール）を構築する。
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {object} ページ定義
 */
function buildConsolePage(catalog) {
  const nav = NAV_PAGES[4];
  const version = catalog.meta.version;
  const commands = catalog.consoleCommands;
  const commandsUrl = catalog.meta.commandsDocUrl;
  const faqs = PAGE_FAQS.console;

  const toc = renderInPageToc([
    { id: "open-travel", label: "ロビーホスト全員同時移動 (open)" },
    { id: "command-table", label: "F10 主要コマンド早見表" },
    { id: "server-console", label: "サーバー内蔵管理コンソール" },
    { id: "faq", label: "よくある質問 (FAQ)" },
  ]);

  const cmdRowsHtml = commands
    .map(
      (cmd) =>
        [
          `<tr>`,
          `  <td><code>${escapeHtml(cmd.label)}</code><span class="art-cmd-example">例: <code>${escapeHtml(cmd.copy)}</code></span></td>`,
          `  <td>${richHtml(cmd.effect)}</td>`,
          `</tr>`,
        ].join("\n"),
    )
    .join("\n        ");

  const bodyHtml = [
    toc,
    `<section id="open-travel" class="art-section">`,
    `  <h2 class="art-h2">ロビーホストの <code>open IP:ポート</code> で全員同時移動</h2>`,
    `  <p>${richHtml("`DH_ClientLauncher.exe` の **「UE デバッグコンソール」**（既定 ON）を有効にしてゲームを起動すると、ゲーム内で [[F10]]（推奨）または [[~]] キーからコンソールを開けます。")}</p>`,
    `  <div class="art-callout is-ok">`,
    `    <span class="art-callout-title">全員まとめて専用サーバーへ入室する方法</span>`,
    `    <p>${richHtml("ロビーのホストが [[F10]] を押し、`open 127.0.0.1:7895` のように **`open <IP>:<ポート>`** を実行すると、ロビー内のクルー全員がはぐれず同時に専用サーバーへ移動できます。")}</p>`,
    `  </div>`,
    `</section>`,

    `<section id="command-table" class="art-section">`,
    `  <h2 class="art-h2">F10 デバッグコンソール主要コマンド早見表</h2>`,
    `  <p>${richHtml("ゲーム内で [[F10]]（推奨）または [[~]] を押して入力できる代表的なコマンドです。")}</p>`,
    `  <div class="art-table-wrap">`,
    `    <table class="art-table">`,
    `      <thead><tr><th>コマンド・入力例</th><th>効果</th></tr></thead>`,
    `      <tbody>`,
    `        ${cmdRowsHtml}`,
    `      </tbody>`,
    `    </table>`,
    `  </div>`,
    `  <p>召喚（<code>Summon</code>）全表などの完全版リストは ${extLinkHtml(commandsUrl, "GitHub の COMMANDS.md ↗")} をご覧ください。</p>`,
    `</section>`,

    `<section id="server-console" class="art-section">`,
    `  <h2 class="art-h2">サーバーランチャー内蔵「管理コンソール」でできる操作</h2>`,
    `  <p>${richHtml("ホスト用の `DH_ServerLauncher.exe` では、常時自動適用の `default/コンソール連携.js` により、ランチャー内の **「コンソール」** タブから安全にゲーム本体を操作できます（PC 内部通信 `127.0.0.1` のみ・外部公開なし）。")}</p>`,
    `  <ul>`,
    `    <li>${richHtml("**演出・進行操作**：召喚（動物・アイテム等）、傀儡切替、スペルチャージ付与、暴風雪の開始、ゲーム速度（加速）、無敵切替、試合終了")}</li>`,
    `    <li>${richHtml("**プレイヤー管理**：ステータス設定、アイテム付与、所持枠（バックパック）変更、ゲーム内通知チャット送信、キック")}</li>`,
    `    <li>${richHtml("**自動告知コントロール**：操作実行時のゲーム内自動告知は ON / OFF を切替可能")}</li>`,
    `  </ul>`,
    `</section>`,

    `<section id="faq" class="art-section">`,
    `  <h2 class="art-h2">コンソール操作のよくある質問（FAQ）</h2>`,
    renderFaqList(faqs),
    `</section>`,
  ].join("\n");

  return {
    slug: nav.slug,
    nav,
    title: "Dread Hunger F10コンソールコマンド早見表・open全員接続｜DH_Tool_JA",
    description:
      "ドレッドハンガー（DreadHunger・ドレハン）でF10 / ~キーから使えるUEデバッグコンソールコマンド一覧。ロビーホストのopen IP:ポート全員同時移動、Summon召喚、reconnect、ToggleDebugCamera、Slomo、Godとサーバー管理コンソールを解説。",
    keywords:
      "Dread Hunger,DreadHunger,ドレッドハンガー,ドレハン,DH_Tool_JA,F10,F10コンソール,デバッグコンソール,コンソールコマンド,open,travel,IP接続,Summon,ToggleDebugCamera,Slomo,God,reconnect,管理コンソール",
    kicker: `Chapter IV — Console & Host Controls (${version})`,
    headline: "F10 デバッグコンソールコマンド早見表・ロビー全員移動＆サーバー管理操作",
    altHeadline: `DH_Tool_JA ${version} open IP:ポート 全員同時移動・主要コマンド一覧・アプリ内蔵管理コンソールガイド`,
    lead: "Dread Hunger（ドレハン）で [[F10]] / [[~]] から使えるデバッグコンソールコマンドの早見表と、ロビーホストによる `open IP:ポート` 全員同時移動、サーバーランチャー内蔵の管理コンソール機能を解説します。",
    bodyHtml,
    extraJsonLd: [createFaqJsonLd(nav.slug, faqs)],
    sitemapImages: [],
  };
}

/**
 * 6. `wiki/static/security/index.html`（Edge・SmartScreen・Chrome 安全警告の理由と対処手順）を構築する。
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {object} ページ定義
 */
function buildSecurityPage(catalog) {
  const nav = NAV_PAGES[5];
  const version = catalog.meta.version;
  const faqs = PAGE_FAQS.security;

  const toc = renderInPageToc([
    { id: "why-warning", label: "なぜ警告が出るのか" },
    { id: "safety-checks", label: "安心して使うための 3 チェック" },
    { id: "edge-steps", label: "Edge での保存手順（画像）" },
    { id: "other-screens", label: "SmartScreen / Chrome / 除外設定" },
    { id: "faq", label: "よくある質問 (FAQ)" },
  ]);

  const otherRows = [
    [
      "Windows SmartScreen",
      "初回起動の青い画面で **「詳細情報」→「実行」** をクリック（次回以降は表示されません）",
    ],
    ["Google Chrome", "[[Ctrl]] + [[J]] でダウンロード履歴を開き **「保存 / 続行」** を選択"],
    [
      "ウイルス対策ソフト",
      "配布元 Releases のファイルであることを確認し、`Dread Hunger` フォルダを除外設定へ追加",
    ],
  ];
  const otherRowsHtml = otherRows
    .map(([name, desc]) => `<tr><td><strong>${escapeHtml(name)}</strong></td><td>${richHtml(desc)}</td></tr>`)
    .join("\n        ");

  const bodyHtml = [
    toc,
    `<section id="why-warning" class="art-section">`,
    `  <h2 class="art-h2">なぜ「安全ではない」と警告が出るの？</h2>`,
    `  <p>${richHtml("ダウンロード時や初回起動時に警告が出ますが、ウイルスだからではなく **個人制作のソフトや MOD ツールに共通する仕組み** によるものです。")}</p>`,
    `  <div class="art-grid-2">`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">理由 1（いちばん大きい原因）</span>`,
    `      <h3>個人制作で「企業の電子署名」がない</h3>`,
    `      <p>${richHtml("本ツールは非商用の個人制作のため、企業向けの高額な電子署名（コードサイニング証明書）を取得していません。Windows やブラウザは **「発行元：不明」かつ「ダウンロード人数が少ない `.exe`」** を見ると、中身が安全でも自動で警告を出します。")}</p>`,
    `    </div>`,
    `    <div class="art-box">`,
    `      <span class="art-box-label">理由 2（MOD ツール共通の性質）</span>`,
    `      <h3>起動中のゲームへ MOD を読み込む</h3>`,
    `      <p>${richHtml("ゲーム本体のファイルを壊さないよう、起動時のメモリ上へ修正パッチや MOD を読み込む方式をとっています。セキュリティソフトによっては「別アプリにパッチを当てる動作」自体を警戒し、誤検知することがあります。")}</p>`,
    `    </div>`,
    `  </div>`,
    `</section>`,

    `<section id="safety-checks" class="art-section">`,
    `  <h2 class="art-h2">安心して使うための 3 つのチェック</h2>`,
    `  <div class="art-callout is-ok">`,
    `    <span class="art-callout-title">安全性の確認ポイント</span>`,
    `    <ul>`,
    `      <li>必ず配布元の ${extLinkHtml(LINKS.releases, "GitHub Releases")} から取得する（再配布ファイルは使わない）</li>`,
    `      <li>ソースコードは ${extLinkHtml(LINKS.repo, "GitHub リポジトリ")} で公開済みで、誰でも処理内容を確認できる</li>`,
    `      <li>${richHtml("更新は **SHA-256**、PAK MOD は **SHA-512** で改ざんを自動チェック（通信先一覧は ") }<a href="../privacy/">プライバシー・通信先ページ</a> で公開中）</li>`,
    `    </ul>`,
    `  </div>`,
    `</section>`,

    `<section id="edge-steps" class="art-section">`,
    `  <h2 class="art-h2">Microsoft Edge での保存手順（2 ステップ）</h2>`,
    `  <p>${richHtml("Edge でダウンロードがブロックされた場合は、以下の 2 ステップでそのまま保存できます。")}</p>`,
    `  <div class="art-plate-pair">`,
    renderPlate({
      img: SCREENSHOTS.edgeStep1,
      caption: "**手順 1**：右上のダウンロード欄で `…` を押し **「保存」** をクリック",
    }),
    renderPlate({
      img: SCREENSHOTS.edgeStep2,
      caption: "**手順 2**：青い「削除 ∨」の矢印を押し **「保持する」** をクリック",
    }),
    `  </div>`,
    `</section>`,

    `<section id="other-screens" class="art-section">`,
    `  <h2 class="art-h2">Windows SmartScreen・Chrome・ウイルス対策ソフトの対処法</h2>`,
    `  <div class="art-table-wrap">`,
    `    <table class="art-table">`,
    `      <thead><tr><th>表示される環境</th><th>対処手順</th></tr></thead>`,
    `      <tbody>`,
    `        ${otherRowsHtml}`,
    `      </tbody>`,
    `    </table>`,
    `  </div>`,
    `  <p>保存が完了したら、<a href="../setup/">個人サーバー立て方・導入手順ページ</a> に戻って配置・起動を進めてください。</p>`,
    `</section>`,

    `<section id="faq" class="art-section">`,
    `  <h2 class="art-h2">安全警告に関するよくある質問（FAQ）</h2>`,
    renderFaqList(faqs),
    `</section>`,
  ].join("\n");

  return {
    slug: nav.slug,
    nav,
    title: "DH_Tool_JA 安全警告（Edge・SmartScreen）の理由と対処手順｜Dread Hunger",
    description:
      "Dread Hunger向けランチャーDH_Tool_JAのダウンロード・初回起動時にEdge・Windows SmartScreen・Chrome・Defenderで警告が出る理由（個人制作・電子署名なし）と、安全な保存・実行手順を画像2枚付きでわかりやすく解説します。",
    keywords:
      "Dread Hunger,DreadHunger,ドレッドハンガー,ドレハン,DH_Tool_JA,安全警告,SmartScreen,Windows Defender,Edge,保存できない,保持する,Chrome,誤検知,ウイルス対策,電子署名",
    kicker: `Chapter II — Security & Browser Warnings (${version})`,
    headline: "安全警告（Edge / Windows SmartScreen / Chrome）の理由と対処手順",
    altHeadline: `DH_Tool_JA ${version} 警告が出る理由・安全性確認チェック・Edge 2 ステップ保存手順`,
    lead: "DH_Tool_JA のダウンロード時や初回起動時に Microsoft Edge・Windows SmartScreen・Chrome 等で警告が表示される理由と、安全に保存・起動するための対処手順を画像付きで解説します。",
    bodyHtml,
    extraJsonLd: [createFaqJsonLd(nav.slug, faqs)],
    sitemapImages: [SCREENSHOTS.edgeStep1, SCREENSHOTS.edgeStep2],
  };
}

/**
 * 7. `wiki/static/privacy/index.html`（個人情報方針・ローカルファイル・全 5 種の通信先・奥付）を構築する。
 * @param {Record<string, any>} catalog カタログデータ
 * @returns {object} ページ定義
 */
function buildPrivacyPage(catalog) {
  const nav = NAV_PAGES[6];
  const version = catalog.meta.version;

  const toc = renderInPageToc([
    { id: "no-collection", label: "一切収集しない情報" },
    { id: "local-files", label: "PC 内に作られるファイル（3種）" },
    { id: "network-ledger", label: "発生する全 5 種の通信先" },
    { id: "colophon", label: "奥付・クレジット・非商用ライセンス" },
  ]);

  const localFiles = [
    ["`./launcher_config.json`", "ランチャーの設定（パス・ポート・ON/OFF）"],
    ["`Content\\Paks\\~dh_tool_mods\\`", "「MOD管理」の PAK 専用フォルダ（他 MOD に無影響）"],
    ["`./patch_runtime_*.log`", "サーバー動作ログ（直近 **3 試合分のみ自動保持**）"],
  ];
  const localFilesRows = localFiles
    .map(([file, desc]) => `<tr><td>${richHtml(file)}</td><td>${richHtml(desc)}</td></tr>`)
    .join("\n        ");

  const netRows = [
    [
      "**ゲーム本体・マルチ**",
      "Steam / EOS / 接続先サーバー（UDP `7895`・`7897` 等）",
      "起動・ログイン・部屋移動・試合同期など通常通信。独自音声も同じ UDP ポートを共有。",
    ],
    [
      "**GitHub**（HTTPS）",
      "`api.github.com` / `github.com` / `*.githubusercontent.com`",
      "「更新確認」時のバージョン取得と、更新時の `.exe` 取得（SHA-256 検証）。",
    ],
    [
      "**Cloudflare R2**（HTTPS）",
      "`dh.asashishi.jp`",
      "「MOD管理」のプレビュー画像と PAK MOD（`.pak`）取得（SHA-512 検証）。",
    ],
    [
      "**Google Fonts**（HTTPS）",
      "`fonts.googleapis.com` / `fonts.gstatic.com`",
      "フォント読込のみ。オフラインでも PC 標準フォントで動作。",
    ],
    [
      "**PC 内部のみ**（非公開）",
      "`127.0.0.1`（既定 TCP `7893`）",
      "サーバーランチャーとゲーム本体をつなぐ内部連絡用。外部へは一切出ません。",
    ],
  ];
  const netRowsHtml = netRows
    .map(
      ([dest, domain, usage]) =>
        `<tr><td>${richHtml(dest)}</td><td>${richHtml(domain)}</td><td>${richHtml(usage)}</td></tr>`,
    )
    .join("\n        ");

  const bodyHtml = [
    toc,
    `<section id="no-collection" class="art-section">`,
    `  <h2 class="art-h2">個人情報の取得とデータの扱い</h2>`,
    `  <div class="art-callout is-ok">`,
    `    <span class="art-callout-title">プライバシー情報は一切収集・送信しません</span>`,
    `    <p>外部との通信は、ゲーム動作に必須の通信・GitHub（更新確認）・Cloudflare R2（MOD 取得）・画面フォントのみです。</p>`,
    `  </div>`,
    `  <h3 class="art-h3">一切収集しないもの</h3>`,
    `  <ul>`,
    `    <li>${richHtml("**アカウント・認証情報**：Steam / Epic のパスワード、メールアドレス、トークン等")}</li>`,
    `    <li>${richHtml("**利用統計・追跡**：起動回数・プレイ履歴・端末 ID などを開発者へ送る機能はありません")}</li>`,
    `    <li>${richHtml("**ボイス・チャットの保存**：独自音声は試合サーバーで中継するのみで、録音・外部保存しません")}</li>`,
    `    <li>${richHtml("**ゲーム外のファイル**：Dread Hunger フォルダと本ツールの設定・ログ以外は触れません")}</li>`,
    `  </ul>`,
    `</section>`,

    `<section id="local-files" class="art-section">`,
    `  <h2 class="art-h2">PC 内に作られるローカルファイル（全 3 種）</h2>`,
    `  <p>${richHtml("Windows レジストリは一切使いません。不要になったら `.exe` と以下の 3 項目を削除するだけで完全に元の状態へ戻せます。")}</p>`,
    `  <div class="art-table-wrap">`,
    `    <table class="art-table">`,
    `      <thead><tr><th>作成場所・ファイル</th><th>役割</th></tr></thead>`,
    `      <tbody>`,
    `        ${localFilesRows}`,
    `      </tbody>`,
    `    </table>`,
    `  </div>`,
    `</section>`,

    `<section id="network-ledger" class="art-section">`,
    `  <h2 class="art-h2">発生するすべての通信先一覧（全 5 種）</h2>`,
    `  <p>実際のプログラムコード上で使用する通信先は、以下の 5 種類だけです。広告サーバーや謎の第三者サーバーへの通信はありません。</p>`,
    `  <div class="art-table-wrap">`,
    `    <table class="art-table">`,
    `      <thead><tr><th>通信先</th><th>ドメイン / 経路</th><th>用途</th></tr></thead>`,
    `      <tbody>`,
    `        ${netRowsHtml}`,
    `      </tbody>`,
    `    </table>`,
    `  </div>`,
    `  <div class="art-callout">`,
    `    <span class="art-callout-title">補足</span>`,
    `    <p>GitHub・Cloudflare R2・Google Fonts へアクセスする際は、通常の Web 閲覧と同じく通信に必要な最低限の情報（接続元 IP 等）が各インフラ側へ届きますが、作者が個人特定や追跡に使うことは一切ありません。</p>`,
    `  </div>`,
    `</section>`,

    `<section id="colophon" class="art-section">`,
    `  <h2 class="art-h2">奥付・クレジット・非商用ライセンス</h2>`,
    `  <div class="art-colophon">`,
    `    <p class="art-colophon-title">DH_Tool_JA</p>`,
    `    <div class="art-colophon-ver">Handbook — ${escapeHtml(version)}</div>`,
    `    <p>${richHtml("作者：**アサネオン** / Build With Antigravity")}</p>`,
    `    <p>オリジナル品の協力者：${extLinkHtml(LINKS.collaboratorHinamon, "ひなもん")} ・ とまとざうるす</p>`,
    `    <p class="art-colophon-note"><strong>注記：</strong>本ソフトウェアのパッケージ内には本ライセンス（${extLinkHtml(LINKS.license, "DH_Tool_JA Custom Source-Available Non-Commercial License")}）が含まれています。ソフトウェア本体のみを配布する場合、本ライセンスを別途配布する必要はありません。ダウンロードした時点で、本ライセンスの内容を承知し同意したものとみなされます。</p>`,
    `    <p class="art-colophon-note">本アプリはすべてがオリジナルではなく、「狂人モード」など、プレイヤーコミュニティによって作成された公開ファイルの一部を使用しています。ライセンスに記載の通り、本アプリではこれらに一部の改変および統合を行っています。権利者の方が必要と判断された場合は、クレジット表記または削除に対応いたしますので、本プロジェクトのメンテナーまでご連絡ください。</p>`,
    `    <p class="art-colophon-note">Dread Hunger およびカバー画像の権利は各権利者に帰属します。</p>`,
    `  </div>`,
    `</section>`,
  ].join("\n");

  return {
    slug: nav.slug,
    nav,
    title: "DH_Tool_JA プライバシー方針・通信先一覧・非商用ライセンス｜Dread Hunger",
    description: `Dread Hunger向け非商用・オープンソースランチャーDH_Tool_JA ${version}の個人情報方針、PC内に作られる3種のファイル、コード上で発生する全5種の通信先一覧（Steam/EOS・GitHub・Cloudflare R2等）とクレジット・ライセンスを公開。`,
    keywords:
      "Dread Hunger,DreadHunger,ドレッドハンガー,ドレハン,DH_Tool_JA,個人情報,プライバシーポリシー,通信先,安全性,ローカルファイル,オープンソース,非商用ライセンス,クレジット,奥付",
    kicker: `Chapter III & Colophon — Privacy & Network Ledger (${version})`,
    headline: "個人情報方針・全 5 種の通信先一覧・奥付と非商用ライセンス",
    altHeadline: `DH_Tool_JA ${version} プライバシー方針・ローカル生成ファイル 3 種・ネットワーク透明性・ライセンス表記`,
    lead: "DH_Tool_JA が収集しない情報、PC 内に作成する 3 種のローカルファイル、コード上で発生する全 5 種の通信先、および非商用ソース公開ライセンスとクレジットをすべて明示しています。",
    bodyHtml,
    extraJsonLd: [],
    sitemapImages: [],
  };
}

/**
 * 全 8 URL（トップ + 静的記事 7 ページ）と画像エントリを含む `sitemap.xml` を生成する。
 * @param {Array<object>} pages 生成対象ページ定義配列
 * @returns {string} XML 文字列
 */
function buildSitemapXml(pages) {
  const entries = [
    {
      loc: `${SITE.origin}/`,
      priority: "1.0",
      changefreq: "weekly",
      images: [],
    },
    ...pages.map((page) => ({
      loc: staticPageUrl(page.slug),
      priority: page.nav.priority,
      changefreq: page.nav.changefreq,
      images: page.sitemapImages || [],
    })),
  ];

  const urlBlocks = entries.map((entry) => {
    const lines = [
      `  <url>`,
      `    <loc>${escapeXml(entry.loc)}</loc>`,
      `    <lastmod>${SITE.lastModified}</lastmod>`,
      `    <changefreq>${entry.changefreq}</changefreq>`,
      `    <priority>${entry.priority}</priority>`,
      `    <xhtml:link rel="alternate" hreflang="ja" href="${escapeXml(entry.loc)}"/>`,
      `    <xhtml:link rel="alternate" hreflang="x-default" href="${escapeXml(entry.loc)}"/>`,
    ];
    for (const img of entry.images) {
      lines.push(`    <image:image>`);
      lines.push(`      <image:loc>${escapeXml(publicImgAbs(img.file))}</image:loc>`);
      lines.push(`      <image:title>${escapeXml(img.alt)}</image:title>`);
      lines.push(`    </image:image>`);
    }
    lines.push(`  </url>`);
    return lines.join("\n");
  });

  return [
    `<?xml version="1.0" encoding="UTF-8"?>`,
    `<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"`,
    `        xmlns:image="http://www.google.com/schemas/sitemap-image/1.1"`,
    `        xmlns:xhtml="http://www.w3.org/1999/xhtml">`,
    ...urlBlocks,
    `</urlset>`,
    "",
  ].join("\n");
}

/**
 * ファイルを UTF-8（LF 統一）で確実に書き出す。
 * @param {string} filePath 出力先絶対パス
 * @param {string} content 書き込む文字列
 */
function writeUtf8File(filePath, content) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  const normalized = content.replace(/\r\n/g, "\n");
  fs.writeFileSync(filePath, normalized, "utf8");
}

// ============================================================================
// 4. メイン生成処理の実行
// ============================================================================

/**
 * 静的 SEO ページ 7 本と `sitemap.xml` を一括生成する。
 */
function main() {
  const catalog = loadCatalog();
  const pages = [
    buildPlayPage(catalog),
    buildSetupPage(catalog),
    buildSpellsPage(catalog),
    buildModsPage(catalog),
    buildConsolePage(catalog),
    buildSecurityPage(catalog),
    buildPrivacyPage(catalog),
  ];

  for (const page of pages) {
    const outPath = path.join(STATIC_DIR, page.slug, "index.html");
    const html = renderFullHtml(page, catalog);
    writeUtf8File(outPath, html);
    console.log(`[生成完了] ${path.relative(WIKI_DIR, outPath)}`);
  }

  const sitemapXml = buildSitemapXml(pages);
  writeUtf8File(SITEMAP_PATH, sitemapXml);
  console.log(`[生成完了] ${path.relative(WIKI_DIR, SITEMAP_PATH)}`);
}

main();
