/**
 * @fileoverview DH_Tool_JA ガイド Wiki のルートエントリ（初期化・状態管理・ナビゲーション・イベント登録）。
 * 各機能モジュールは `./js/*.js`（`window.DHWiki`）および `./js/catalog.js`（`window.DH_WIKI_CATALOG`）から読み込む。
 */
(function (root) {
  "use strict";

  /* ===================================================================
     1. 依存モジュール・状態・DOM 参照
     =================================================================== */

  const NS = root.DHWiki;
  const SINGLE_MODE_MAX_W = NS.CONSTS.SINGLE_MODE_MAX_W;
  const SWIPE_MIN_X = NS.CONSTS.SWIPE_MIN_X;

  /** 閉じた状態の右小口ページ束幅 (px)。p.01 の右小口 (24px) より厚くして開く時に自然減少させる。 */
  const CLOSED_STACK_RIGHT_PX = 28;

  /** 見開き時の左右ページ束の最小幅・可変幅 (px)。左右合計は常に 28px で一定（外縁固定・上面側へ増厚）。 */
  const OPEN_STACK_MIN_PX = 4;
  const OPEN_STACK_SPAN_PX = 20;

  /** 見開き時の下端小口の最小高・可変高 (px)。底辺固定で上方向へ控えめに積み上げる（左右合計 11px 一定）。 */
  const BOTTOM_EDGE_MIN_PX = 3;
  const BOTTOM_EDGE_SPAN_PX = 5;
  const pad2 = NS.dom.pad2;
  const pagesMod = NS.pages;
  const curlMod = NS.curl;
  const overlaysMod = NS.overlays;

  const bookRig = document.getElementById("bookRig");
  const paperZone = document.getElementById("paperZone");
  const coverDoor = document.getElementById("coverDoor");
  const coverFrontSlot = document.getElementById("coverFrontSlot");
  const coverBackSlot = document.getElementById("coverBackSlot");
  const coverEdgeStrip = document.getElementById("coverEdgeStrip");
  const spreadWrap = document.getElementById("spreadWrap");
  const spreadEl = document.getElementById("spread");
  const curlLayer = document.getElementById("curlLayer");
  const chapterTabsEl = document.getElementById("chapterTabs");
  const brandBtn = document.getElementById("brandBtn");
  const prevBtn = document.getElementById("prevBtn");
  const nextBtn = document.getElementById("nextBtn");
  const edgePrev = document.getElementById("edgePrev");
  const edgeNext = document.getElementById("edgeNext");
  const cornerPrev = document.getElementById("cornerPrev");
  const cornerNext = document.getElementById("cornerNext");
  const progressLabel = document.getElementById("progressLabel");
  const progressTrack = document.getElementById("progressTrack");
  const progressFill = document.getElementById("progressFill");

  const lb = document.getElementById("lightbox");
  const lbImg = document.getElementById("lbImg");
  const lbCap = document.getElementById("lbCap");
  const lbClose = document.getElementById("lbClose");
  const toastEl = document.getElementById("toast");

  /** 構築済み本文ページ一覧（1..N）。 */
  let pages = [];

  /** 現在のビュー位置（0=閉じた表紙、単ページ: 1..N、見開き: 1,3,5...）。 */
  let currentPos = 0;

  /** 現在単ページモードか。 */
  let isSingleMode = window.innerWidth <= SINGLE_MODE_MAX_W;

  /** タッチジェスチャー追跡状態（縦スクロール保護・横ドラッグ追従・誤反応防止）。 */
  const touchState = {
    active: false,
    blocked: false,
    onControl: false,
    locked: null,
    dir: null,
    dragStarted: false,
    progress: 0,
    target: null,
    startX: 0,
    startY: 0,
    lastX: 0,
    lastY: 0,
    lastTime: 0,
    prevX: 0,
    prevTime: 0,
  };

  /** 水平ドラッグ直後のゴーストクリック抑止用タイムスタンプ (ms)。 */
  let lastDragEndTime = 0;

  /** めくり着地・ホバー解除の DOM 差替を跨いだクリック救済用ポインター押下状態。 */
  let pendingSpreadNav = null;

  /** ポインター救済直後の重複 click 抑止用タイムスタンプ (ms)。 */
  let lastRescuedNavTime = 0;

  /** `is-stack-snap` クラス解除用の次フレーム rAF ID（強制同期レイアウト `offsetWidth` を排除）。 */
  let stackSnapRafId = null;

  /** 直近に `#paperZone` へ反映済みの小口数値（同一値の冗長 CSS 書込を防止）。 */
  const appliedStackState = { left: -1, right: -1, bottomLeft: -1, bottomRight: -1 };

  /** 直近に反映した可視ビューポート高 (px)。 */
  let lastViewportH = 0;

  /** ビューポート高同期の rAF ID。 */
  let viewportRafId = null;

  /** アニメーション中に保留したビューポート高・キャッシュ再同期フラグ。 */
  let pendingViewportSync = false;

  /** 近傍ページ先行デコード済み画像の保持マップ（URL -> Image）。 */
  const preloadedImages = new Map();

  /** ページ ID ごとのローカル掲載スクリーンショット一覧（近傍先行デコード用）。 */
  const PAGE_LOCAL_IMAGES = Object.freeze({
    download: ["./public/steam_ローカルファイル閲覧.png"],
    "place-client": ["./public/配置位置_クライアント.png"],
    "place-server": ["./public/配置位置_サーバー.png"],
    legacy: ["./public/正常例_公式オリジナルファイル.png", "./public/非対応例_旧コミュニティMOD構成.png"],
    restore: ["./public/公式オリジナルファイル_ダウンロード手順.png"],
    "security-steps": ["./public/edge_セキュリティ警告_手順1.png", "./public/edge_セキュリティ警告_手順2.png"],
  });

  /** ライトボックス・トースト・コピー制御器。 */
  const overlays = overlaysMod.createOverlays({
    lb: lb,
    lbImg: lbImg,
    lbCap: lbCap,
    lbClose: lbClose,
    toastEl: toastEl,
  });

  /** カール・3D ハードカバー開閉制御器（関数宣言後に初期化）。 */
  let flipCtrl = null;

  /* ===================================================================
     2. ビュー制御・ナビゲーション関数
     =================================================================== */

  /**
   * Chrome 上部バーや X アプリ内ブラウザ下部バーの伸縮に合わせて `--app-vh` を同期する。
   * ピンチズーム中およびページめくり・カバー開閉アニメーション中は途中リサイズ閃光を防ぐため保留する。
   */
  function syncViewportHeight() {
    const vv = window.visualViewport;
    if (vv && typeof vv.scale === "number" && vv.scale > 1.01) return;
    if (flipCtrl && flipCtrl.isAnimating()) {
      pendingViewportSync = true;
      return;
    }
    pendingViewportSync = false;
    const rawH = vv && Number.isFinite(vv.height) && vv.height > 0 ? vv.height : window.innerHeight;
    const rounded = Math.round(rawH);
    if (rounded <= 0 || rounded === lastViewportH) return;
    lastViewportH = rounded;
    document.documentElement.style.setProperty("--app-vh", rounded + "px");
  }

  /**
   * 連続するリサイズ／ツールバー伸縮イベントを rAF へまとめてビューポート高を更新する。
   */
  function scheduleViewportSync() {
    if (viewportRafId !== null) return;
    viewportRafId = window.requestAnimationFrame(function () {
      viewportRafId = null;
      syncViewportHeight();
    });
  }

  /**
   * 現在位置の前後 1〜2 ページにあるローカル画像をアイドル時に先行デコードし、めくり直後の黒枠フラッシュを防ぐ。
   * @param {number} pos 現在の正規位置
   */
  function prefetchAdjacentImages(pos) {
    if (typeof Image === "undefined" || pages.length === 0) return;
    const stepDelta = isSingleMode ? 1 : 2;
    const candidates = isSingleMode
      ? [pos + 1, pos - 1]
      : [pos + stepDelta, pos + stepDelta + 1, pos - stepDelta, pos - stepDelta + 1];
    const urls = [];
    for (let i = 0; i < candidates.length; i += 1) {
      const pNo = candidates[i];
      if (pNo < 1 || pNo > pages.length) continue;
      const def = pages[pNo - 1];
      const list = def && PAGE_LOCAL_IMAGES[def.id];
      if (!list) continue;
      for (let j = 0; j < list.length; j += 1) {
        if (!preloadedImages.has(list[j])) urls.push(list[j]);
      }
    }
    if (urls.length === 0) return;
    const warm = function () {
      for (let i = 0; i < urls.length; i += 1) {
        const src = urls[i];
        if (preloadedImages.has(src)) continue;
        const img = new Image();
        img.decoding = "async";
        img.src = src;
        preloadedImages.set(src, img);
        if (typeof img.decode === "function") {
          img.decode().catch(function () {});
        }
      }
    };
    if (typeof window.requestIdleCallback === "function") {
      window.requestIdleCallback(warm, { timeout: 400 });
    } else {
      window.setTimeout(warm, 80);
    }
  }

  /**
   * 閉じたハードカバー表紙 DOM を生成する。
   * @returns {HTMLElement} 表紙要素
   */
  function buildCoverNode() {
    return pagesMod.makeClosedCover(pages.length);
  }

  /**
   * 単ページ p.01 開帳時に左翼（前表紙裏）へ常駐する暗色オイルレザー見返しペーストダウン DOM を生成する。
   * @returns {HTMLElement} 見返し要素
   */
  function buildEndpaperNode() {
    const ep = NS.dom.el("section", "page page-left page-endpaper");
    ep.setAttribute("aria-hidden", "true");
    return ep;
  }

  /**
   * 指定ページ番号 (1..N) の羊皮紙ページ DOM を生成する。
   * @param {number} pageNo 1 始まりのページ番号
   * @param {"left"|"right"} side 左右配置
   * @returns {HTMLElement} ページ要素
   */
  function buildPageNode(pageNo, side) {
    return pagesMod.makeInteriorPage(pages, pageNo, side, isSingleMode);
  }

  /**
   * 指定正規位置 (`pos >= 1`) に表示する左右 2 ページ DOM ペアを生成する。
   * 単ページモードでは右頁に `pos`、左翼に `pos - 1`（p.01 時は見返しペーストダウン）を配置し、
   * 画面左端まで実在する見開き構造をデスクトップと完全に共有する。
   * @param {number} pos 1 始まりの正規位置
   * @returns {{ left: HTMLElement, right: HTMLElement, leftIsEndpaper: boolean }} 左右ページペア
   */
  function buildSpreadPair(pos) {
    if (isSingleMode) {
      const leftIsEndpaper = pos <= 1;
      return {
        left: leftIsEndpaper ? buildEndpaperNode() : buildPageNode(pos - 1, "left"),
        right: buildPageNode(pos, "right"),
        leftIsEndpaper: leftIsEndpaper,
      };
    }
    return {
      left: buildPageNode(pos, "left"),
      right: pos + 1 <= pages.length ? buildPageNode(pos + 1, "right") : buildPageNode(pages.length + 1, "right"),
      leftIsEndpaper: false,
    };
  }

  /**
   * 3D 表紙ドアの前面スロットへ表紙 DOM が未配置なら生成して差し込む。
   */
  function ensureCoverFront() {
    if (coverFrontSlot && coverFrontSlot.childNodes.length === 0) {
      coverFrontSlot.appendChild(buildCoverNode());
    }
  }

  /**
   * ページ番号を現在モードの正規ビュー位置へ丸める。
   * @param {number} pageNo 0=表紙, 1..N=本文
   * @returns {number} 正規位置
   */
  function normalizePos(pageNo) {
    const clamped = Math.max(0, Math.min(pages.length, pageNo));
    if (clamped === 0) return 0;
    if (isSingleMode) return clamped;
    return clamped % 2 === 1 ? clamped : clamped - 1;
  }

  /**
   * 現在モードの最大ビュー位置を返す。
   * @returns {number} 最大位置
   */
  function maxPos() {
    if (pages.length === 0) return 0;
    if (isSingleMode) return pages.length;
    return pages.length % 2 === 1 ? pages.length : pages.length - 1;
  }

  /**
   * ライブ DOM に現在位置の表紙または見開きを描画する（幅リフローなし・デスクトップ／単ページ完全統一）。
   * @param {number} pos 正規位置
   */
  function mountSpread(pos) {
    const cover = pos === 0;
    bookRig.classList.remove("is-opening", "is-open-handoff", "is-closing", "is-closing-prep", "is-curling", "is-corner-peeling");
    bookRig.classList.toggle("is-closed", cover);
    coverBackSlot.replaceChildren();
    coverBackSlot.classList.remove("is-endpaper-back");

    ensureCoverFront();
    if (cover) {
      coverDoor.classList.remove("is-door-hidden");
      spreadEl.replaceChildren();
    } else {
      coverDoor.classList.add("is-door-hidden");
      const pair = buildSpreadPair(pos);
      const frag = document.createDocumentFragment();
      frag.appendChild(pair.left);
      frag.appendChild(pair.right);
      spreadEl.replaceChildren(frag);
    }
  }

  /**
   * 指定ビュー位置に対応する左右ページ束幅・下端アーチ高を算出する。
   * @param {number} pos 0=表紙, 1..max=本文
   * @returns {{ left: number, right: number, bottomLeft: number, bottomRight: number }} 小口寸法
   */
  function computeStackMetrics(pos) {
    if (pos <= 0) {
      return {
        left: 0,
        right: CLOSED_STACK_RIGHT_PX,
        bottomLeft: 0,
        bottomRight: 0,
      };
    }
    const max = maxPos();
    const totalSide = OPEN_STACK_MIN_PX * 2 + OPEN_STACK_SPAN_PX;
    const totalBot = BOTTOM_EDGE_MIN_PX * 2 + BOTTOM_EDGE_SPAN_PX;
    if (isSingleMode && pos === 1) {
      // 単ページ p.01 は左翼が見返し（表紙裏）のため既読左束 0px、全ページが右束に残る
      return {
        left: 0,
        right: totalSide - OPEN_STACK_MIN_PX,
        bottomLeft: 0,
        bottomRight: totalBot - BOTTOM_EDGE_MIN_PX,
      };
    }
    const openRatio = max > 1 ? Math.max(0, Math.min(1, (pos - 1) / (max - 1))) : 0;
    const left = Math.round(OPEN_STACK_MIN_PX + openRatio * OPEN_STACK_SPAN_PX);
    const bottomLeft = Math.round(BOTTOM_EDGE_MIN_PX + openRatio * BOTTOM_EDGE_SPAN_PX);
    return {
      left: left,
      right: totalSide - left,
      bottomLeft: bottomLeft,
      bottomRight: totalBot - bottomLeft,
    };
  }

  /**
   * 左右ページ束および下端アーチ小口の CSS カスタムプロパティを `#paperZone` へ局所反映する。
   * `<html>` への書込と強制同期レイアウト (`offsetWidth`) を廃し、全幅で小口・破れ縁を同期する。
   * @param {{ left: number, bottomLeft: number }} leftM 左側寸法
   * @param {{ right: number, bottomRight: number }} rightM 右側寸法
   * @param {boolean} [snap] true の場合は次フレームまでトランジション抑止
   */
  function applyStackVars(leftM, rightM, snap) {
    if (!paperZone) return;
    const sameValues =
      appliedStackState.left === leftM.left &&
      appliedStackState.right === rightM.right &&
      appliedStackState.bottomLeft === leftM.bottomLeft &&
      appliedStackState.bottomRight === rightM.bottomRight;
    if (sameValues && !snap) return;

    if (snap) {
      bookRig.classList.add("is-stack-snap");
      if (stackSnapRafId !== null) window.cancelAnimationFrame(stackSnapRafId);
    }
    if (!sameValues) {
      appliedStackState.left = leftM.left;
      appliedStackState.right = rightM.right;
      appliedStackState.bottomLeft = leftM.bottomLeft;
      appliedStackState.bottomRight = rightM.bottomRight;
      const pzStyle = paperZone.style;
      pzStyle.setProperty("--stack-left", leftM.left + "px");
      pzStyle.setProperty("--stack-right", rightM.right + "px");
      pzStyle.setProperty("--bottom-left-h", leftM.bottomLeft + "px");
      pzStyle.setProperty("--bottom-right-h", rightM.bottomRight + "px");
    }
    if (snap) {
      // 2 フレーム待ってから is-stack-snap を外し、rAF 内コール直後の WebKit トランジション誤発火を完全に防ぐ
      stackSnapRafId = window.requestAnimationFrame(function () {
        stackSnapRafId = window.requestAnimationFrame(function () {
          stackSnapRafId = null;
          bookRig.classList.remove("is-stack-snap");
        });
      });
    }
  }

  /**
   * めくり方向に応じたタイミングで左右ページ束の厚みを同期する。
   * - `sync`（既定）: 左右ともに `pos` へ同期
   * - `keep`: rAF 側で毎フレーム補間するため小口変数を変更しない
   * - `defer-left`: 次へめくり開始時。右束のみ即時減少し、左束は `prevPos` のまま保持
   * - `defer-right`: 前へめくり開始時。左束のみ即時減少し、右束は `prevPos` のまま保持
   * @param {number} pos 目標正規位置
   * @param {{ mode?: "sync"|"keep"|"defer-left"|"defer-right", prevPos?: number, snap?: boolean }} [opts] オプション
   */
  function syncStack(pos, opts) {
    const cfg = opts || {};
    const mode = cfg.mode || "sync";
    if (mode === "keep") return;
    const snap = Boolean(cfg.snap);
    const targetM = computeStackMetrics(pos);
    if (mode === "defer-left" && typeof cfg.prevPos === "number") {
      applyStackVars(computeStackMetrics(cfg.prevPos), targetM, snap);
      return;
    }
    if (mode === "defer-right" && typeof cfg.prevPos === "number") {
      applyStackVars(targetM, computeStackMetrics(cfg.prevPos), snap);
      return;
    }
    applyStackVars(targetM, targetM, snap);
  }

  /**
   * アニメーション完了時に保留していた着地側のページ束厚みを確定する。
   * @param {number} targetPos 完了した目標正規位置
   * @param {boolean} [snap] true の場合は即時スナップ
   */
  function commitStack(targetPos, snap) {
    if (targetPos !== currentPos) return;
    syncStack(targetPos, { mode: "sync", snap: Boolean(snap) });
  }

  /**
   * 上部タブ・下部進捗・左右の立体ページ束厚み・めくりボタンの有効状態を同期する。
   * @param {{ stackMode?: "sync"|"keep"|"defer-left"|"defer-right", prevPos?: number, snap?: boolean }} [opts] 厚み同期オプション
   */
  function syncChrome(opts) {
    const cfg = opts || {};
    const max = maxPos();
    const atStart = currentPos <= 0;
    const atEnd = currentPos >= max;
    prevBtn.disabled = atStart;
    edgePrev.disabled = atStart;
    cornerPrev.disabled = atStart;
    nextBtn.disabled = atEnd;
    edgeNext.disabled = atEnd;
    // 硬質ハードカバー上には紙の角めくりを出さない
    cornerNext.disabled = atEnd || currentPos === 0;

    const ratio = max > 0 ? currentPos / max : 0;
    const shiftPct = Math.round(ratio * 100) - 100;
    progressFill.style.transform = "translate3d(" + shiftPct + "%, 0, 0)";
    progressTrack.setAttribute("aria-valuemax", String(max));
    progressTrack.setAttribute("aria-valuenow", String(currentPos));

    if (currentPos === 0) {
      progressLabel.textContent = "表紙 / 全 " + pages.length + " 頁";
    } else if (isSingleMode) {
      progressLabel.textContent = "p." + pad2(currentPos) + " / " + pad2(pages.length);
    } else {
      const rightNo = Math.min(pages.length, currentPos + 1);
      progressLabel.textContent = "p." + pad2(currentPos) + "–" + pad2(rightNo) + " / " + pad2(pages.length);
    }

    syncStack(currentPos, {
      mode: cfg.stackMode || "sync",
      prevPos: cfg.prevPos,
      snap: Boolean(cfg.snap),
    });

    let activeKey = "cover";
    if (currentPos > 0) {
      const def = pages[currentPos - 1];
      activeKey = def ? def.chapter : "toc";
      if (activeKey === "colophon") activeKey = "features";
    }
    const tabs = chapterTabsEl.querySelectorAll(".chap-tab");
    for (let i = 0; i < tabs.length; i += 1) {
      tabs[i].classList.toggle("is-active", tabs[i].getAttribute("data-chap-key") === activeKey);
    }

    prefetchAdjacentImages(currentPos);
  }

  /**
   * URL ハッシュを静かに更新する。
   * @param {number} pos 正規位置
   */
  function syncHash(pos) {
    const target = pos === 0 ? "#cover" : "#" + (pages[pos - 1].id || "p-" + pos);
    if (window.location.hash !== target) {
      try {
        window.history.replaceState(null, "", target);
      } catch (_e) {
        // file:// 環境等で制限される場合は無視
      }
    }
  }

  /**
   * 既に表示中の見開き内ページへジャンプした際、該当ページを軽くハイライトする。
   * @param {number} pageNo 対象ページ番号 (1..N)
   */
  function flashVisiblePage(pageNo) {
    if (isSingleMode || pageNo <= 0 || spreadEl.children.length < 2) return;
    const target = pageNo === currentPos ? spreadEl.children[0] : spreadEl.children[1];
    if (!target) return;
    target.classList.remove("is-flash");
    void target.offsetWidth;
    target.classList.add("is-flash");
  }

  /**
   * 指定ページへカールめくりまたは 3D 蝶番開閉アニメーション付きで移動する。
   * @param {number} pageNo 移動先ページ番号 (0=表紙, 1..N=本文)
   * @param {{ animate?: boolean, updateHash?: boolean }} [opts] オプション
   */
  function goToPage(pageNo, opts) {
    const cfg = opts || {};
    const nextPos = normalizePos(pageNo);
    const animate = cfg.animate !== false;
    const shouldHash = cfg.updateHash !== false;
    const reduceMotion = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    const hasMounted =
      currentPos === 0
        ? coverFrontSlot.childNodes.length > 0
        : spreadEl.childNodes.length > 0;

    if (nextPos === currentPos && hasMounted) {
      flashVisiblePage(pageNo);
      return;
    }

    const prevPos = currentPos;
    const dir = nextPos > prevPos ? "next" : "prev";
    // 右下角／左下角のホバーめくりからシームレス連続または新規カール（全幅統一）
    const hoverSession =
      animate && !reduceMotion && hasMounted && prevPos > 0 && nextPos > 0
        ? flipCtrl.consumeCornerHover(dir, nextPos)
        : null;
    if (hoverSession) {
      currentPos = nextPos;
      syncChrome({ stackMode: "keep" });
      if (shouldHash) syncHash(currentPos);
      flipCtrl.continueSpreadCurl(hoverSession);
      return;
    }

    flipCtrl.cancelCurl();

    // 初回・アニメーションなし・モーション低減
    if (!animate || reduceMotion || !hasMounted) {
      currentPos = nextPos;
      mountSpread(currentPos);
      syncChrome({ snap: true });
      if (shouldHash) syncHash(currentPos);
      return;
    }

    // 閉じた表紙 (0) → 開いた見開き (1..N)（デスクトップ／タブレット／スマホ完全統一 3D ハードカバー開閉）
    if (prevPos === 0 && nextPos > 0) {
      flipCtrl.openFromCover(nextPos, shouldHash);
      return;
    }

    // 開いた見開き → 閉じた表紙 (0)
    if (prevPos > 0 && nextPos === 0) {
      flipCtrl.closeToCover(shouldHash);
      return;
    }

    // 見開き ↔ 見開き（全幅統一の右下角／左下角カール）
    if (spreadEl.children.length < 2) {
      currentPos = nextPos;
      mountSpread(currentPos);
      syncChrome({ snap: true });
      if (shouldHash) syncHash(currentPos);
      return;
    }

    const oldLeftLive = spreadEl.children[0];
    const oldRightLive = spreadEl.children[1];
    // 強制同期レイアウトを防ぐため、クラス変更・DOM 置換より先にスクロール位置と寸法キャッシュを読み取る
    flipCtrl.warmLayoutCache();
    const departingNode = dir === "next" ? oldRightLive : oldLeftLive;
    const departingScroll = departingNode.querySelector(".page-scroll");
    const savedScrollTop = departingScroll ? departingScroll.scrollTop : 0;
    oldLeftLive.classList.remove("is-flash");
    oldRightLive.classList.remove("is-flash");
    const nextPair = buildSpreadPair(nextPos);
    const newLeft = nextPair.left;
    const newRight = nextPair.right;

    // 静止側ライブ DOM は差し替えず、めくる側の実 DOM のみカール層へ移して再描画閃光を防ぐ
    if (dir === "next") {
      spreadEl.replaceChild(newRight, oldRightLive);
    } else {
      spreadEl.replaceChild(newLeft, oldLeftLive);
    }

    currentPos = nextPos;
    // 左右ページ束の厚みは playSpreadCurl の rAF がカール進行と同期して連続補間する
    syncChrome({ stackMode: "keep" });
    if (shouldHash) syncHash(currentPos);

    if (dir === "next") {
      flipCtrl.playSpreadCurl("next", oldRightLive, newLeft, prevPos, currentPos, savedScrollTop);
    } else {
      flipCtrl.playSpreadCurl("prev", oldLeftLive, newRight, prevPos, currentPos, savedScrollTop);
    }
  }

  /**
   * 1 ステップ前後へページをめくる。
   * @param {"prev"|"next"} dir 方向
   */
  function step(dir) {
    if (dir === "next") {
      if (currentPos === 0) goToPage(1);
      else goToPage(currentPos + (isSingleMode ? 1 : 2));
    } else {
      if (currentPos <= 1) goToPage(0);
      else goToPage(currentPos - (isSingleMode ? 1 : 2));
    }
  }

  /**
   * ページ ID（`#security` 等）から対応ページへ移動する。
   * @param {string} id 識別子
   * @param {boolean} [animate] アニメーション有無
   */
  function goToId(id, animate) {
    const key = String(id || "").replace(/^#/, "").trim().toLowerCase();
    if (!key || key === "cover" || key === "top") {
      goToPage(0, { animate: animate });
      return;
    }
    if (key === "folder") {
      goToId("download", animate);
      return;
    }
    if (key === "mods") {
      goToId("features", animate);
      return;
    }
    const m = /^p-?(\d+)$/.exec(key);
    if (m) {
      goToPage(Number(m[1]), { animate: animate });
      return;
    }
    for (let i = 0; i < pages.length; i += 1) {
      if (pages[i].id === key) {
        goToPage(pages[i].pageNo, { animate: animate });
        return;
      }
    }
    goToPage(0, { animate: animate });
  }

  /* ===================================================================
     3. 初期化・イベント登録
     =================================================================== */

  // 進捗バーを純 GPU translate3d クリップ枠へ内包し、280ms 間の毎フレーム width レイアウトを完全に排除
  if (progressFill && progressFill.parentNode === progressTrack) {
    const progressClip = NS.dom.el("div", "progress-clip");
    progressClip.setAttribute("aria-hidden", "true");
    progressTrack.insertBefore(progressClip, progressFill);
    progressClip.appendChild(progressFill);
  }

  const built = pagesMod.buildBook(chapterTabsEl);
  pages = built.pages;

  flipCtrl = curlMod.createFlipController({
    bookRig: bookRig,
    paperZone: paperZone,
    coverDoor: coverDoor,
    coverFrontSlot: coverFrontSlot,
    coverBackSlot: coverBackSlot,
    coverEdgeStrip: coverEdgeStrip,
    spreadWrap: spreadWrap,
    spreadEl: spreadEl,
    curlLayer: curlLayer,
    getPageCount: function () { return pages.length; },
    getCurrentPos: function () { return currentPos; },
    setCurrentPos: function (pos) { currentPos = pos; },
    isSingleMode: function () { return isSingleMode; },
    ensureCoverFront: ensureCoverFront,
    makeClosedCover: buildCoverNode,
    makeInteriorPage: buildPageNode,
    makeSpreadPair: buildSpreadPair,
    mountSpread: mountSpread,
    computeStackMetrics: computeStackMetrics,
    maxPos: maxPos,
    syncChrome: syncChrome,
    syncStack: syncStack,
    commitStack: commitStack,
    syncHash: syncHash,
    onAnimationEnd: function () {
      if (pendingViewportSync) {
        flipCtrl.invalidateLayoutCache();
        scheduleViewportSync();
      }
    },
  });

  brandBtn.addEventListener("click", function () { goToPage(0); });
  prevBtn.addEventListener("click", function () { step("prev"); });
  nextBtn.addEventListener("click", function () { step("next"); });
  edgePrev.addEventListener("click", function () { edgePrev.blur(); step("prev"); });
  edgeNext.addEventListener("click", function () { edgeNext.blur(); step("next"); });
  cornerPrev.addEventListener("click", function () { cornerPrev.blur(); step("prev"); });
  cornerNext.addEventListener("click", function () { cornerNext.blur(); step("next"); });

  // デスクトップのポインターホバーで実ページ角を滑らかにめくり上げ、クリック時はそのまま本めくりへ連続接続
  cornerPrev.addEventListener("pointerenter", function (ev) {
    if (ev.pointerType === "touch") return;
    flipCtrl.setCornerHover("prev", true);
  });
  cornerPrev.addEventListener("pointerleave", function (ev) {
    if (ev.pointerType === "touch") return;
    flipCtrl.setCornerHover("prev", false);
  });
  cornerNext.addEventListener("pointerenter", function (ev) {
    if (ev.pointerType === "touch") return;
    flipCtrl.setCornerHover("next", true);
  });
  cornerNext.addEventListener("pointerleave", function (ev) {
    if (ev.pointerType === "touch") return;
    flipCtrl.setCornerHover("next", false);
  });

  progressTrack.addEventListener("click", function (ev) {
    const rect = progressTrack.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
    goToPage(Math.round(ratio * maxPos()));
  });

  lbClose.addEventListener("click", overlays.closeLightbox);
  lb.addEventListener("click", function (ev) {
    if (ev.target === lb) overlays.closeLightbox();
  });

  /**
   * クリック／押下対象から最寄りのブック内ナビゲーション操作を解決する。
   * @param {EventTarget|null} target イベント対象
   * @returns {{ node: Element, kind: "gotoPage"|"gotoId"|"turn", val: string }|null} 解決結果
   */
  function resolveSpreadNav(target) {
    const t = target instanceof Element ? target : null;
    if (!t) return null;
    const gotoPg = t.closest("[data-goto-page]");
    if (gotoPg) return { node: gotoPg, kind: "gotoPage", val: gotoPg.getAttribute("data-goto-page") || "" };
    const gotoId = t.closest("[data-goto-id]");
    if (gotoId) return { node: gotoId, kind: "gotoId", val: gotoId.getAttribute("data-goto-id") || "" };
    const turn = t.closest("[data-turn]");
    if (turn) return { node: turn, kind: "turn", val: turn.getAttribute("data-turn") || "" };
    return null;
  }

  /**
   * 解決済みナビゲーション操作を実行する。
   * @param {{ kind: "gotoPage"|"gotoId"|"turn", val: string }} act 操作情報
   */
  function runSpreadNav(act) {
    if (act.kind === "gotoPage") {
      goToPage(Number(act.val));
    } else if (act.kind === "gotoId") {
      goToId(act.val, true);
    } else if (act.kind === "turn") {
      step(act.val);
    }
  }

  // めくり完了（前へ）やホバー解除で押下中の頁内ボタンが差し替わった場合でも 1 クリックで確実にめくる
  document.addEventListener("pointerdown", function (ev) {
    if (!ev.isPrimary || ev.button !== 0 || overlays.isLightboxOpen()) {
      pendingSpreadNav = null;
      return;
    }
    const act = resolveSpreadNav(ev.target);
    const inSpread = Boolean(act && spreadEl.contains(act.node));
    const inCurl = Boolean(act && curlLayer.contains(act.node));
    if (act && (inSpread || inCurl)) {
      pendingSpreadNav = {
        node: act.node,
        kind: act.kind,
        val: act.val,
        fromCurl: inCurl,
        pointerId: ev.pointerId,
        x: ev.clientX,
        y: ev.clientY,
        time: performance.now(),
      };
    } else {
      pendingSpreadNav = null;
    }
  });

  document.addEventListener("pointercancel", function () {
    pendingSpreadNav = null;
  });

  document.addEventListener("pointerup", function (ev) {
    if (!pendingSpreadNav || ev.pointerId !== pendingSpreadNav.pointerId) return;
    const down = pendingSpreadNav;
    pendingSpreadNav = null;
    // 元ボタンが同じコンテナ内に留まっていれば通常の click イベントへ任せ、二重発火を防ぐ
    const movedOrDetached = !down.node.isConnected || (down.fromCurl && !curlLayer.contains(down.node));
    if (!movedOrDetached) return;
    const now = performance.now();
    if (overlays.isLightboxOpen() || now - lastDragEndTime < 90 || now - down.time > 1200) return;
    const dist = Math.hypot(ev.clientX - down.x, ev.clientY - down.y);
    if (dist > 18) return;
    lastRescuedNavTime = now;
    runSpreadNav(down);
  });

  document.addEventListener("click", function (ev) {
    const now = performance.now();
    if (now - lastDragEndTime < 90 || now - lastRescuedNavTime < 80) return;
    const t = ev.target instanceof Element ? ev.target : null;
    if (!t) return;

    const nav = resolveSpreadNav(t);
    if (nav) {
      runSpreadNav(nav);
      return;
    }

    const cp = t.closest("[data-copy]");
    if (cp) {
      overlays.copyText(cp.getAttribute("data-copy"));
      return;
    }

    const lbt = t.closest("[data-lb]");
    if (lbt) {
      overlays.openLightbox(lbt.getAttribute("data-lb"), lbt.getAttribute("data-cap") || "画像プレビュー");
    }
  });

  document.addEventListener("keydown", function (ev) {
    if (ev.key === "Escape") {
      if (overlays.isLightboxOpen()) overlays.closeLightbox();
      return;
    }
    if (overlays.isLightboxOpen()) return;
    if (ev.key === "ArrowRight" || ev.key === "PageDown") {
      ev.preventDefault();
      step("next");
    } else if (ev.key === "ArrowLeft" || ev.key === "PageUp") {
      ev.preventDefault();
      step("prev");
    } else if (ev.key === "Home") {
      ev.preventDefault();
      goToPage(0);
    } else if (ev.key === "End") {
      ev.preventDefault();
      goToPage(pages.length);
    }
  });

  /**
   * タッチ開始要素が横スクロール可能な領域（テーブル・コードブロック等）内にあるか判定する。
   * @param {EventTarget|null} target タッチ開始要素
   * @returns {boolean} 横スクロール可能領域内なら true
   */
  function isInsideHorizontalScrollable(target) {
    let node = target instanceof Element ? target : null;
    while (node && node !== bookRig) {
      if (node.scrollWidth > node.clientWidth + 2) {
        const cs = window.getComputedStyle(node);
        const ox = cs.overflowX;
        if (ox === "auto" || ox === "scroll") return true;
      }
      node = node.parentElement;
    }
    return false;
  }

  /**
   * タッチ追跡状態を初期化する。
   */
  function resetTouchState() {
    touchState.active = false;
    touchState.blocked = false;
    touchState.onControl = false;
    touchState.locked = null;
    touchState.dir = null;
    touchState.dragStarted = false;
    touchState.progress = 0;
    touchState.target = null;
  }

  // タッチスワイプ／単ページ指先追従めくり（縦スクロール・ピンチズーム・横スクロール要素を厳格保護）
  bookRig.addEventListener("touchstart", function (ev) {
    if (ev.touches.length !== 1 || overlays.isLightboxOpen()) {
      if (touchState.dragStarted) {
        flipCtrl.endSingleDrag(false, 0);
        lastDragEndTime = performance.now();
      }
      resetTouchState();
      return;
    }
    const vv = window.visualViewport;
    if (vv && typeof vv.scale === "number" && vv.scale > 1.02) {
      resetTouchState();
      return;
    }
    const t = ev.touches[0];
    const now = performance.now();
    const targetEl = ev.target instanceof Element ? ev.target : null;
    touchState.active = true;
    touchState.blocked = false;
    touchState.onControl = Boolean(targetEl && targetEl.closest("button, a"));
    touchState.locked = null;
    touchState.dir = null;
    touchState.dragStarted = false;
    touchState.progress = 0;
    // 横スクロール要素の getComputedStyle 判定は水平移動確定時まで遅延し、通常タップ・縦スクロール時の負荷をゼロにする
    touchState.target = ev.target;
    touchState.startX = t.clientX;
    touchState.startY = t.clientY;
    touchState.lastX = t.clientX;
    touchState.lastY = t.clientY;
    touchState.lastTime = now;
    touchState.prevX = t.clientX;
    touchState.prevTime = now;
  }, { passive: true });

  bookRig.addEventListener("touchmove", function (ev) {
    if (!touchState.active || touchState.blocked) return;
    if (ev.touches.length !== 1) {
      if (touchState.dragStarted) {
        flipCtrl.endSingleDrag(false, 0);
        lastDragEndTime = performance.now();
      }
      resetTouchState();
      return;
    }

    const t = ev.touches[0];
    const now = performance.now();
    const dx = t.clientX - touchState.startX;
    const dy = t.clientY - touchState.startY;
    const absDx = Math.abs(dx);
    const absDy = Math.abs(dy);

    if (now - touchState.lastTime >= 8) {
      touchState.prevX = touchState.lastX;
      touchState.prevTime = touchState.lastTime;
    }
    touchState.lastX = t.clientX;
    touchState.lastY = t.clientY;
    touchState.lastTime = now;

    if (touchState.locked === null) {
      const lockMin = touchState.onControl ? 18 : 10;
      if (Math.max(absDx, absDy) < lockMin) return;
      // 縦方向の読み進めスクロールを最優先し、斜め操作での誤めくりを防ぐ
      if (absDy >= absDx * 0.85) {
        touchState.locked = "vertical";
        return;
      }
      if (absDx > absDy * 1.2) {
        if (isInsideHorizontalScrollable(touchState.target)) {
          touchState.blocked = true;
          return;
        }
        touchState.locked = "horizontal";
        touchState.dir = dx < 0 ? "next" : "prev";
        if (isSingleMode) {
          const started = flipCtrl.startSingleDrag(touchState.dir);
          if (started) {
            touchState.dragStarted = true;
            touchState.progress = flipCtrl.moveSingleDrag(dx);
            if (ev.cancelable) ev.preventDefault();
          }
        }
      }
      return;
    }

    if (touchState.locked === "horizontal" && touchState.dragStarted) {
      touchState.progress = flipCtrl.moveSingleDrag(dx);
      if (ev.cancelable) ev.preventDefault();
    }
  }, { passive: false });

  /**
   * タッチ終了・キャンセル時にドラッグ確定／復帰または単発スワイプめくりを判定する。
   * @param {TouchEvent} ev タッチイベント
   * @param {boolean} isCancel touchcancel による中断なら true
   */
  function handleTouchFinish(ev, isCancel) {
    if (!touchState.active) return;
    const wasBlocked = touchState.blocked;
    const wasLocked = touchState.locked;
    const dir = touchState.dir;
    const dragStarted = touchState.dragStarted;
    const progress = touchState.progress;

    const changed = ev.changedTouches && ev.changedTouches.length > 0 ? ev.changedTouches[0] : null;
    const endX = changed ? changed.clientX : touchState.lastX;
    const endY = changed ? changed.clientY : touchState.lastY;
    const dx = endX - touchState.startX;
    const dy = endY - touchState.startY;

    const dt = Math.max(8, performance.now() - touchState.prevTime);
    const vx = (endX - touchState.prevX) / dt;
    const dirVel = dir === "next" ? -vx : vx;

    resetTouchState();

    if (dragStarted) {
      lastDragEndTime = performance.now();
      const shouldCommit =
        !isCancel &&
        Math.abs(dx) >= 24 &&
        (progress >= 0.24 || (progress >= 0.08 && dirVel >= 0.3));
      flipCtrl.endSingleDrag(shouldCommit, dirVel);
      return;
    }

    if (isCancel || wasBlocked || wasLocked === "vertical") return;
    if (Math.abs(dx) >= SWIPE_MIN_X && Math.abs(dx) > Math.abs(dy) * 1.35) {
      step(dx < 0 ? "next" : "prev");
    }
  }

  bookRig.addEventListener("touchend", function (ev) {
    handleTouchFinish(ev, false);
  }, { passive: true });

  bookRig.addEventListener("touchcancel", function (ev) {
    handleTouchFinish(ev, true);
  }, { passive: true });

  window.addEventListener("resize", function () {
    const nextSingle = window.innerWidth <= SINGLE_MODE_MAX_W;
    if (nextSingle !== isSingleMode) {
      isSingleMode = nextSingle;
      flipCtrl.invalidateLayoutCache();
      flipCtrl.cancelCurl();
      scheduleViewportSync();
      currentPos = normalizePos(currentPos);
      mountSpread(currentPos);
      appliedStackState.left = -1;
      syncChrome({ snap: true });
      if (!isSingleMode && NS.parchment && NS.parchment.prebakeParchmentGrain) {
        NS.parchment.prebakeParchmentGrain(paperZone);
      }
    } else if (flipCtrl.isAnimating()) {
      pendingViewportSync = true;
    } else {
      flipCtrl.invalidateLayoutCache();
      scheduleViewportSync();
      flipCtrl.cancelCurl();
      syncStack(currentPos, { mode: "sync", snap: true });
    }
  });

  window.addEventListener("orientationchange", function () {
    flipCtrl.invalidateLayoutCache();
    scheduleViewportSync();
  });
  window.addEventListener("pageshow", scheduleViewportSync);
  if (window.visualViewport) {
    window.visualViewport.addEventListener("resize", function () {
      if (flipCtrl && flipCtrl.isAnimating()) {
        pendingViewportSync = true;
        return;
      }
      flipCtrl.invalidateLayoutCache();
      scheduleViewportSync();
    });
    window.visualViewport.addEventListener("scroll", scheduleViewportSync);
  }

  window.addEventListener("hashchange", function () {
    goToId(window.location.hash, false);
  });

  // 初期表示（ハッシュ未指定時は閉じた表紙）
  syncViewportHeight();
  if (window.location.hash) {
    goToId(window.location.hash, false);
  } else {
    mountSpread(0);
    syncChrome({ snap: true });
  }
  if (!isSingleMode && NS.parchment && NS.parchment.prebakeParchmentGrain) {
    NS.parchment.prebakeParchmentGrain(paperZone);
  }
})(typeof globalThis !== "undefined" ? globalThis : window);
