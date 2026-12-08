/**
 * @fileoverview 共有定数および安全な DOM 生成ヘルパー群（innerHTML 不使用）。
 */
(function (root) {
  "use strict";

  /* ===================================================================
     1. 共有定数
     =================================================================== */

  const NS = (root.DHWiki = root.DHWiki || {});

  const PAGE_LIMITS = Object.freeze({
    spellsPerPage: 3,
    defaultsPerPage: 5,
    practicalPerPage: 7,
    funPerPage: 5,
  });

  /** 単ページ（モバイル/タブレット）へ切り替える幅 (px)。 */
  const SINGLE_MODE_MAX_W = 1020;

  /** 斜めカールめくりアニメーション時間 (ms)。 */
  const CURL_DURATION_MS = 640;

  /** 専用 rAF 蝶番ハードカバー開閉アニメーション時間 (ms)。CSS `--cover-anim-ms` と一致させる。 */
  const COVER_ANIM_MS = 820;

  /** 単ページ（モバイル）向け GPU スライドめくりアニメーション時間 (ms)。 */
  const SINGLE_TURN_MS = 320;

  /** 単ページ（モバイル）向けハードカバー開閉アニメーション時間 (ms)。 */
  const SINGLE_COVER_MS = 360;

  /** カールの初期斜め角（ラジアン・約 41 度）。 */
  const CURL_MAX_ANGLE_RAD = 0.72;

  /** トースト表示時間 (ms)。 */
  const TOAST_MS = 1800;

  /** スワイプ判定の最小移動距離 (px)。 */
  const SWIPE_MIN_X = 48;

  /** 簡易インライン記法（**太字** / `コード` / [[キー]]）。 */
  const INLINE_TOKEN_RE = /\*\*([^*]+)\*\*|`([^`]+)`|\[\[([^\]]+)\]\]/g;

  /** 公開リンク定数。 */
  const LINKS = Object.freeze({
    releases: "https://github.com/AsaNeonSama/DH_Tool_JA/releases",
    repo: "https://github.com/AsaNeonSama/DH_Tool_JA",
    license: "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/LICENSE",
    vanillaZip: "https://drive.google.com/file/d/1Nkk0RSHosRKIn8dsu6OkkjQXerrHHebH/view?usp=sharing",
    hamachi: "https://www.vpn.net/",
    heroArt: "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1418630/ss_62aae690307c00937ba95b2f542148b1d244a847.1920x1080.jpg",
    logo: "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1418630/logo.png",
  });

  /** 構築済み本文ページ一覧（1..N）。 */

  /* ===================================================================
     2. DOM 生成ヘルパー関数
     =================================================================== */

  /**
   * 指定タグの DOM 要素を生成する。
   * @param {string} tag タグ名
   * @param {string} [cls] クラス名
   * @param {string} [text] テキスト
   * @returns {HTMLElement} 生成要素
   */
  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  /**
   * 外部リンク要素（`target="_blank"`）を生成する。
   * @param {string} href URL
   * @param {string} text 表示文言
   * @param {string} [cls] クラス名
   * @returns {HTMLAnchorElement} アンカー要素
   */
  function extLink(href, text, cls) {
    const a = el("a", cls || "", text);
    a.href = href;
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    return a;
  }

  /**
   * 簡易インライン記法を安全な DocumentFragment へ変換する（**太字** 内の `コード` / [[キー]] にも対応）。
   * @param {string} raw 入力テキスト
   * @returns {DocumentFragment} フラグメント
   */
  function rich(raw) {
    const frag = document.createDocumentFragment();
    const s = String(raw || "");
    const re = new RegExp(INLINE_TOKEN_RE.source, "g");
    let last = 0;
    let m;
    while ((m = re.exec(s)) !== null) {
      if (m.index > last) frag.appendChild(document.createTextNode(s.slice(last, m.index)));
      if (m[1] !== undefined) {
        const strong = el("strong");
        strong.appendChild(rich(m[1]));
        frag.appendChild(strong);
      } else if (m[2] !== undefined) {
        frag.appendChild(el("code", "", m[2]));
      } else if (m[3] !== undefined) {
        frag.appendChild(el("kbd", "", m[3]));
      }
      last = re.lastIndex;
    }
    if (last < s.length) frag.appendChild(document.createTextNode(s.slice(last)));
    return frag;
  }

  /**
   * リッチテキスト入り `<p>` 要素を生成する。
   * @param {string} text 記法付き文字列
   * @param {string} [cls] クラス名
   * @returns {HTMLParagraphElement} 段落要素
   */
  function rp(text, cls) {
    const p = el("p", cls || "");
    p.appendChild(rich(text));
    return p;
  }

  /**
   * リッチテキスト入り箇条書きを生成する。
   * @param {string[]} items 項目配列
   * @param {boolean} [ordered] 番号付きリストにする場合 true
   * @returns {HTMLElement} ul/ol 要素
   */
  function rlist(items, ordered) {
    const list = el(ordered ? "ol" : "ul");
    for (let i = 0; i < items.length; i += 1) {
      const li = el("li");
      li.appendChild(rich(items[i]));
      list.appendChild(li);
    }
    return list;
  }

  /**
   * 画像右下へ重ねるクリック拡大明示バッジ（虫眼鏡＋アイコン）を生成する。
   * @param {boolean} [iconOnly] サムネイル向けアイコン単体表示にする場合 true
   * @returns {HTMLSpanElement} バッジ要素
   */
  function makeZoomBadge(iconOnly) {
    const badge = el("span", iconOnly ? "zoom-badge is-icon-only" : "zoom-badge");
    badge.setAttribute("aria-hidden", "true");
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "2.1");
    svg.setAttribute("stroke-linecap", "round");
    svg.setAttribute("stroke-linejoin", "round");
    const circle = document.createElementNS(ns, "circle");
    circle.setAttribute("cx", "10.5");
    circle.setAttribute("cy", "10.5");
    circle.setAttribute("r", "6.5");
    const handle = document.createElementNS(ns, "path");
    handle.setAttribute("d", "M20 20l-4.6-4.6M10.5 7.5v6M7.5 10.5h6");
    svg.appendChild(circle);
    svg.appendChild(handle);
    badge.appendChild(svg);
    if (!iconOnly) badge.appendChild(document.createTextNode("拡大"));
    return badge;
  }

  /**
   * 貼り込みスクリーンショット（クリック拡大対応・拡大アイコン付き）を生成する。
   * @param {Object} opts 画像オプション
   * @returns {HTMLElement} figure 要素
   */
  function plate(opts) {
    const fig = el("figure", "plate" + (opts.cls ? " " + opts.cls : ""));
    const btn = el("button", "plate-btn");
    btn.type = "button";
    btn.title = "クリックして拡大表示";
    btn.setAttribute("data-lb", opts.src);
    btn.setAttribute("data-cap", opts.cap);
    const img = el("img");
    img.src = opts.src;
    img.alt = opts.alt || opts.cap;
    if (opts.w) img.width = opts.w;
    if (opts.h) img.height = opts.h;
    img.decoding = "sync";
    btn.appendChild(img);
    btn.appendChild(makeZoomBadge(false));
    fig.appendChild(btn);
    const cap = el("figcaption");
    if (opts.prefixCls && opts.prefixText) {
      cap.appendChild(el("span", opts.prefixCls, opts.prefixText));
    }
    cap.appendChild(rich(opts.caption || opts.cap));
    fig.appendChild(cap);
    return fig;
  }

  /**
   * クリックコピーボタンを生成する。
   * @param {string} label 表示ラベル
   * @param {string} copyVal コピー対象文字列
   * @returns {HTMLButtonElement} ボタン要素
   */
  function copyBtn(label, copyVal) {
    const b = el("button", "copy-btn");
    b.type = "button";
    b.setAttribute("data-copy", copyVal);
    b.appendChild(el("span", "copy-label", label));
    b.appendChild(el("span", "hint", "コピー"));
    return b;
  }

  /**
   * 配列を指定件数ごとに分割する。
   * @param {readonly Array<T>} arr 元配列
   * @param {number} size 1 チャンク件数
   * @returns {Array<Array<T>>} 分割配列
   * @template T
   */
  function chunk(arr, size) {
    const out = [];
    for (let i = 0; i < arr.length; i += size) out.push(arr.slice(i, i + size));
    return out;
  }

  /**
   * 番号付き項目の範囲表記（例: `1〜7`）を返す。
   * @param {readonly Array<{ num?: string }>} list 項目配列
   * @returns {string} 範囲表記
   */
  function numRange(list) {
    if (!list.length) return "";
    const a = String(list[0].num || "1").replace(/^0+/, "") || "0";
    const b = String(list[list.length - 1].num || list.length).replace(/^0+/, "") || "0";
    return list.length === 1 ? a : a + "〜" + b;
  }

  /**
   * 2 桁ゼロ埋めのページ番号表記を返す。
   * @param {number} n ページ番号
   * @returns {string} 整形文字列
   */
  function pad2(n) {
    return n < 10 ? "0" + n : String(n);
  }

  /**
   * カタログ共通エントリ DOM を生成する。
   * @param {Object} opts 表示設定
   * @returns {HTMLElement} article 要素
   */
  function buildEntry(opts) {
    const art = el("article", opts.cls ? "entry " + opts.cls : "entry");
    const head = el("div", "entry-head");
    if (opts.num) head.appendChild(el("span", "entry-num", opts.num));
    head.appendChild(el("h4", "entry-title", opts.title));
    const tags = opts.tags || [];
    for (let i = 0; i < tags.length; i += 1) {
      head.appendChild(el("span", tags[i].cls ? "entry-tag " + tags[i].cls : "entry-tag", tags[i].label));
    }
    if (opts.file) head.appendChild(el("span", "entry-file", opts.file));
    art.appendChild(head);
    art.appendChild(rp(opts.description));

    if (opts.tiers && opts.tiers.length) {
      const tWrap = el("div", "tiers");
      for (let i = 0; i < opts.tiers.length; i += 1) {
        const c = el("div");
        c.appendChild(el("span", "", opts.tiers[i].label));
        c.appendChild(el("strong", "", opts.tiers[i].value));
        tWrap.appendChild(c);
      }
      art.appendChild(tWrap);
    }
    if (opts.note) art.appendChild(rp(opts.note, "entry-sub"));
    return art;
  }

  /* ===================================================================
     3. モジュール公開
     =================================================================== */

  NS.CONSTS = Object.freeze({
    PAGE_LIMITS: PAGE_LIMITS,
    SINGLE_MODE_MAX_W: SINGLE_MODE_MAX_W,
    CURL_DURATION_MS: CURL_DURATION_MS,
    COVER_ANIM_MS: COVER_ANIM_MS,
    SINGLE_TURN_MS: SINGLE_TURN_MS,
    SINGLE_COVER_MS: SINGLE_COVER_MS,
    CURL_MAX_ANGLE_RAD: CURL_MAX_ANGLE_RAD,
    TOAST_MS: TOAST_MS,
    SWIPE_MIN_X: SWIPE_MIN_X,
    LINKS: LINKS,
  });

  NS.dom = Object.freeze({
    el: el,
    extLink: extLink,
    rich: rich,
    rp: rp,
    rlist: rlist,
    makeZoomBadge: makeZoomBadge,
    plate: plate,
    copyBtn: copyBtn,
    chunk: chunk,
    numRange: numRange,
    pad2: pad2,
    buildEntry: buildEntry,
  });
})(typeof globalThis !== "undefined" ? globalThis : window);
