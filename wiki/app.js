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
  const pad2 = NS.dom.pad2;
  const pagesMod = NS.pages;
  const curlMod = NS.curl;
  const overlaysMod = NS.overlays;

  const bookRig = document.getElementById("bookRig");
  const coverDoor = document.getElementById("coverDoor");
  const coverFrontSlot = document.getElementById("coverFrontSlot");
  const coverBackSlot = document.getElementById("coverBackSlot");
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

  /** タッチスワイプ開始座標。 */
  let touchStartX = 0;
  let touchStartY = 0;

  /** 直近に反映した可視ビューポート高 (px)。 */
  let lastViewportH = 0;

  /** ビューポート高同期の rAF ID。 */
  let viewportRafId = null;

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
   * ピンチズーム中は縮小させない。
   */
  function syncViewportHeight() {
    const vv = window.visualViewport;
    if (vv && typeof vv.scale === "number" && vv.scale > 1.01) return;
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
   * 閉じたハードカバー表紙 DOM を生成する。
   * @returns {HTMLElement} 表紙要素
   */
  function buildCoverNode() {
    return pagesMod.makeClosedCover(pages.length);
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
   * ライブ DOM に現在位置の表紙または見開きを描画する（幅リフローなし）。
   * @param {number} pos 正規位置
   */
  function mountSpread(pos) {
    const cover = pos === 0;
    bookRig.classList.remove("is-opening", "is-open-handoff", "is-closing", "is-closing-prep", "is-curling");
    bookRig.classList.toggle("is-closed", cover);
    coverBackSlot.replaceChildren();

    if (isSingleMode) {
      coverDoor.classList.add("is-door-hidden");
      const frag = document.createDocumentFragment();
      frag.appendChild(cover ? buildCoverNode() : buildPageNode(pos, "right"));
      spreadEl.replaceChildren(frag);
      return;
    }

    ensureCoverFront();
    if (cover) {
      coverDoor.classList.remove("is-door-hidden");
      spreadEl.replaceChildren();
    } else {
      coverDoor.classList.add("is-door-hidden");
      const frag = document.createDocumentFragment();
      frag.appendChild(buildPageNode(pos, "left"));
      frag.appendChild(pos + 1 <= pages.length ? buildPageNode(pos + 1, "right") : buildPageNode(pages.length + 1, "right"));
      spreadEl.replaceChildren(frag);
    }
  }

  /**
   * 上部タブ・下部進捗・左右の立体ページ束厚み・めくりボタンの有効状態を同期する。
   */
  function syncChrome() {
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
    progressFill.style.width = Math.round(ratio * 100) + "%";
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

    const rootStyle = document.documentElement.style;
    if (currentPos === 0) {
      rootStyle.setProperty("--stack-left", "0px");
      rootStyle.setProperty("--stack-right", "24px");
      rootStyle.setProperty("--bottom-left-h", "0px");
      rootStyle.setProperty("--bottom-right-h", "0px");
    } else {
      const openRatio = max > 1 ? Math.max(0, Math.min(1, (currentPos - 1) / (max - 1))) : 0;
      rootStyle.setProperty("--stack-left", Math.round(4 + openRatio * 22) + "px");
      rootStyle.setProperty("--stack-right", Math.round(26 - openRatio * 22) + "px");
      rootStyle.setProperty("--bottom-left-h", Math.round(5 + openRatio * 7) + "px");
      rootStyle.setProperty("--bottom-right-h", Math.round(12 - openRatio * 7) + "px");
    }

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
      currentPos === 0 && !isSingleMode
        ? coverFrontSlot.childNodes.length > 0
        : spreadEl.childNodes.length > 0;

    if (nextPos === currentPos && hasMounted) {
      flashVisiblePage(pageNo);
      return;
    }

    const prevPos = currentPos;
    const dir = nextPos > prevPos ? "next" : "prev";
    flipCtrl.cancelCurl();

    // 初回・アニメーションなし・モーション低減
    if (!animate || reduceMotion || !hasMounted) {
      currentPos = nextPos;
      mountSpread(currentPos);
      syncChrome();
      if (shouldHash) syncHash(currentPos);
      return;
    }

    // 単ページモード（表紙・本文とも純 GPU スライド＋ライブ DOM 再利用でちらつき防止）
    if (isSingleMode) {
      if (prevPos === 0 && nextPos > 0) {
        flipCtrl.playSingleCoverDoor("open", nextPos, shouldHash);
        return;
      }
      if (prevPos > 0 && nextPos === 0) {
        flipCtrl.playSingleCoverDoor("close", 0, shouldHash);
        return;
      }
      const livePage = spreadEl.children[0] || null;
      const liveScroll = livePage ? livePage.querySelector(".page-scroll") : null;
      const savedScrollTop = liveScroll ? liveScroll.scrollTop : 0;
      flipCtrl.playSingleCurl(dir, livePage, savedScrollTop, nextPos, shouldHash);
      return;
    }

    // 閉じた表紙 (0) → 開いた見開き (1..N)
    if (prevPos === 0 && nextPos > 0) {
      flipCtrl.openFromCover(nextPos, shouldHash);
      return;
    }

    // 開いた見開き → 閉じた表紙 (0)
    if (prevPos > 0 && nextPos === 0) {
      flipCtrl.closeToCover(shouldHash);
      return;
    }

    // 見開き ↔ 見開き（右下角／左下角カール）
    if (spreadEl.children.length < 2) {
      currentPos = nextPos;
      mountSpread(currentPos);
      syncChrome();
      if (shouldHash) syncHash(currentPos);
      return;
    }

    const oldLeft = spreadEl.children[0].cloneNode(true);
    const oldRight = spreadEl.children[1].cloneNode(true);
    const newLeft = buildPageNode(nextPos, "left");
    const newRight = nextPos + 1 <= pages.length ? buildPageNode(nextPos + 1, "right") : buildPageNode(pages.length + 1, "right");

    // 背面（めくられた下に覗く側）を先に配置
    if (dir === "next") {
      spreadEl.replaceChildren(oldLeft, newRight);
    } else {
      spreadEl.replaceChildren(newLeft, oldRight);
    }

    currentPos = nextPos;
    syncChrome();
    if (shouldHash) syncHash(currentPos);

    if (dir === "next") {
      flipCtrl.playSpreadCurl("next", oldRight, newLeft, currentPos);
    } else {
      flipCtrl.playSpreadCurl("prev", oldLeft, newRight, currentPos);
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
    const key = String(id || "").replace(/^#/, "");
    if (!key || key === "cover" || key === "top") {
      goToPage(0, { animate: animate });
      return;
    }
    if (key === "folder") {
      goToId("download", animate);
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

  const built = pagesMod.buildBook(chapterTabsEl);
  pages = built.pages;

  flipCtrl = curlMod.createFlipController({
    bookRig: bookRig,
    coverDoor: coverDoor,
    coverBackSlot: coverBackSlot,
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
    mountSpread: mountSpread,
    syncChrome: syncChrome,
    syncHash: syncHash,
  });

  brandBtn.addEventListener("click", function () { goToPage(0); });
  prevBtn.addEventListener("click", function () { step("prev"); });
  nextBtn.addEventListener("click", function () { step("next"); });
  edgePrev.addEventListener("click", function () { edgePrev.blur(); step("prev"); });
  edgeNext.addEventListener("click", function () { edgeNext.blur(); step("next"); });
  cornerPrev.addEventListener("click", function () { cornerPrev.blur(); step("prev"); });
  cornerNext.addEventListener("click", function () { cornerNext.blur(); step("next"); });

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

  document.addEventListener("click", function (ev) {
    const t = ev.target instanceof Element ? ev.target : null;
    if (!t) return;

    const gotoPg = t.closest("[data-goto-page]");
    if (gotoPg) {
      goToPage(Number(gotoPg.getAttribute("data-goto-page")));
      return;
    }

    const gotoId = t.closest("[data-goto-id]");
    if (gotoId) {
      goToId(gotoId.getAttribute("data-goto-id"), true);
      return;
    }

    const turn = t.closest("[data-turn]");
    if (turn) {
      step(turn.getAttribute("data-turn"));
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

  // タッチスワイプでページめくり（閉じた表紙上にも対応）
  bookRig.addEventListener("touchstart", function (ev) {
    if (ev.touches.length !== 1) return;
    touchStartX = ev.touches[0].clientX;
    touchStartY = ev.touches[0].clientY;
  }, { passive: true });

  bookRig.addEventListener("touchend", function (ev) {
    if (ev.changedTouches.length !== 1) return;
    const dx = ev.changedTouches[0].clientX - touchStartX;
    const dy = ev.changedTouches[0].clientY - touchStartY;
    if (Math.abs(dx) >= SWIPE_MIN_X && Math.abs(dx) > Math.abs(dy) * 1.3) {
      step(dx < 0 ? "next" : "prev");
    }
  }, { passive: true });

  window.addEventListener("resize", function () {
    scheduleViewportSync();
    const nextSingle = window.innerWidth <= SINGLE_MODE_MAX_W;
    if (nextSingle !== isSingleMode) {
      isSingleMode = nextSingle;
      flipCtrl.cancelCurl();
      currentPos = normalizePos(currentPos);
      mountSpread(currentPos);
      syncChrome();
    }
  });

  window.addEventListener("orientationchange", scheduleViewportSync);
  window.addEventListener("pageshow", scheduleViewportSync);
  if (window.visualViewport) {
    window.visualViewport.addEventListener("resize", scheduleViewportSync);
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
    syncChrome();
  }
})(typeof globalThis !== "undefined" ? globalThis : window);
