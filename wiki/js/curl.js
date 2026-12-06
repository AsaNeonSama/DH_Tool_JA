/**
 * @fileoverview 右下／左下角からの斜めページカール幾何計算・Canvas 陰影・3D 蝶番開閉制御。
 */
(function (root) {
  "use strict";

  /* ===================================================================
     1. 依存参照・定数
     =================================================================== */

  const NS = (root.DHWiki = root.DHWiki || {});
  const CURL_DURATION_MS = NS.CONSTS.CURL_DURATION_MS;
  const COVER_ANIM_MS = NS.CONSTS.COVER_ANIM_MS;
  const SINGLE_TURN_MS = NS.CONSTS.SINGLE_TURN_MS;
  const SINGLE_COVER_MS = NS.CONSTS.SINGLE_COVER_MS;
  const CURL_MAX_ANGLE_RAD = NS.CONSTS.CURL_MAX_ANGLE_RAD;
  const el = NS.dom.el;

  /* ===================================================================
     2. 純粋幾何・Canvas 陰影描画関数
     =================================================================== */

  /**
   * 滑らかなイージング関数（cubic ease-in-out）。
   * @param {number} t 0..1 の線形進捗
   * @returns {number} イージング済み進捗
   */
  function easeInOutCubic(t) {
    return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
  }

  /**
   * 凸多角形を半平面 `(x - ax) * nx + (y - ay) * ny >= 0`（または `<= 0`）でクリップする。
   * @param {Array<[number, number]>} poly 頂点配列
   * @param {number} ax 境界直線上の X
   * @param {number} ay 境界直線上の Y
   * @param {number} nx 単位法線 X
   * @param {number} ny 単位法線 Y
   * @param {boolean} keepPositive true なら `>= 0` 側を残す
   * @returns {Array<[number, number]>} クリップ後頂点配列
   */
  function clipPolygon(poly, ax, ay, nx, ny, keepPositive) {
    const sign = keepPositive ? 1 : -1;
    const out = [];
    const len = poly.length;
    if (len === 0) return out;

    for (let i = 0; i < len; i += 1) {
      const cur = poly[i];
      const nxt = poly[(i + 1) % len];
      const dc = ((cur[0] - ax) * nx + (cur[1] - ay) * ny) * sign;
      const dn = ((nxt[0] - ax) * nx + (nxt[1] - ay) * ny) * sign;
      const curIn = dc >= -1e-4;
      const nxtIn = dn >= -1e-4;

      if (curIn) out.push(cur);
      if (curIn !== nxtIn) {
        const denom = dc - dn;
        if (Math.abs(denom) > 1e-6) {
          const ratio = dc / denom;
          out.push([cur[0] + (nxt[0] - cur[0]) * ratio, cur[1] + (nxt[1] - cur[1]) * ratio]);
        }
      }
    }
    return out;
  }

  /**
   * 頂点配列を CSS `polygon(...px ...px)` 文字列へ変換する。
   * @param {Array<[number, number]>} poly 頂点配列
   * @returns {string} CSS clip-path 値
   */
  function toCssPolygon(poly) {
    if (poly.length < 3) return "polygon(0px 0px, 0px 0px, 0px 0px)";
    const parts = new Array(poly.length);
    for (let i = 0; i < poly.length; i += 1) {
      parts[i] = poly[i][0].toFixed(2) + "px " + poly[i][1].toFixed(2) + "px";
    }
    return "polygon(" + parts.join(", ") + ")";
  }

  /**
   * 折り目直線に沿った落下影とカール裏面の丸みハイライトを Canvas へ描画する。
   * @param {CanvasRenderingContext2D} ctx 2D コンテキスト
   * @param {number} cw キャンバス幅
   * @param {number} ch キャンバス高
   * @param {number} ax 折り目基準点 X
   * @param {number} ay 折り目基準点 Y
   * @param {number} nx 単位法線 X（めくれた角側が正）
   * @param {number} ny 単位法線 Y
   * @param {Array<[number, number]>} revealedPoly 下に露出したページ領域
   * @param {Array<[number, number]>} flapPoly 反射後のカール片領域
   * @param {number} intensity 影の強さ (0..1)
   */
  function drawCurlLighting(ctx, cw, ch, ax, ay, nx, ny, revealedPoly, flapPoly, intensity, skipClear) {
    if (!skipClear) ctx.clearRect(0, 0, cw, ch);
    if (intensity <= 0.01) return;

    // 1. めくられた下ページへ落ちる柔らかい影（+n 方向）
    if (revealedPoly.length >= 3) {
      const castDist = Math.min(cw, ch) * 0.085 * (0.45 + 0.55 * intensity);
      ctx.save();
      ctx.beginPath();
      ctx.moveTo(revealedPoly[0][0], revealedPoly[0][1]);
      for (let i = 1; i < revealedPoly.length; i += 1) {
        ctx.lineTo(revealedPoly[i][0], revealedPoly[i][1]);
      }
      ctx.closePath();
      ctx.clip();

      const gCast = ctx.createLinearGradient(ax, ay, ax + nx * castDist, ay + ny * castDist);
      gCast.addColorStop(0, "rgba(20, 12, 4, " + (0.42 * intensity).toFixed(3) + ")");
      gCast.addColorStop(0.45, "rgba(28, 17, 6, " + (0.16 * intensity).toFixed(3) + ")");
      gCast.addColorStop(1, "rgba(28, 17, 6, 0)");
      ctx.fillStyle = gCast;
      ctx.fillRect(0, 0, cw, ch);
      ctx.restore();
    }

    // 2. 巻き上がった裏面の円筒シェーディング（-n 方向：折り目暗 → ハイライト → 柔暗）
    if (flapPoly.length >= 3) {
      const sheenDist = Math.min(cw, ch) * 0.11 * (0.5 + 0.5 * intensity);
      ctx.save();
      ctx.beginPath();
      ctx.moveTo(flapPoly[0][0], flapPoly[0][1]);
      for (let i = 1; i < flapPoly.length; i += 1) {
        ctx.lineTo(flapPoly[i][0], flapPoly[i][1]);
      }
      ctx.closePath();
      ctx.clip();

      const gFlap = ctx.createLinearGradient(ax, ay, ax - nx * sheenDist, ay - ny * sheenDist);
      gFlap.addColorStop(0, "rgba(44, 28, 10, " + (0.3 * intensity).toFixed(3) + ")");
      gFlap.addColorStop(0.26, "rgba(228, 208, 166, " + (0.14 * intensity).toFixed(3) + ")");
      gFlap.addColorStop(0.64, "rgba(104, 74, 36, " + (0.08 * intensity).toFixed(3) + ")");
      gFlap.addColorStop(1, "rgba(104, 74, 36, 0)");
      ctx.fillStyle = gFlap;
      ctx.fillRect(0, 0, cw, ch);
      ctx.restore();
    }
  }

  /* ===================================================================
     3. ページめくり／ハードカバー開閉コントローラ生成
     =================================================================== */

  /**
   * ページカールおよび 3D ハードカバー開閉アニメーション制御器を生成する。
   * @param {
   *   bookRig: HTMLElement,
   *   coverDoor: HTMLElement,
   *   coverBackSlot: HTMLElement,
   *   spreadWrap: HTMLElement,
   *   spreadEl: HTMLElement,
   *   curlLayer: HTMLElement,
   *   getPageCount: function(): number,
   *   getCurrentPos: function(): number,
   *   setCurrentPos: function(number): void,
   *   isSingleMode: function(): boolean,
   *   ensureCoverFront: function(): void,
   *   makeClosedCover: function(): HTMLElement,
   *   makeInteriorPage: function(number, "left"|"right"): HTMLElement,
   *   mountSpread: function(number): void,
   *   syncChrome: function(): void,
   *   syncHash: function(number): void
   * } deps DOM 参照および状態コールバック
   * @returns {
   *   cancelCurl: function(): void,
   *   openFromCover: function(number, boolean): void,
   *   closeToCover: function(boolean): void,
   *   playSpreadCurl: function("next"|"prev", HTMLElement, HTMLElement, number): void,
   *   playSingleCoverDoor: function("open"|"close", number, boolean): void,
   *   playSingleCurl: function("next"|"prev", HTMLElement, number, number, boolean): void
   * } 制御 API
   */
  function createFlipController(deps) {
    const bookRig = deps.bookRig;
    const coverDoor = deps.coverDoor;
    const coverBackSlot = deps.coverBackSlot;
    const spreadWrap = deps.spreadWrap;
    const spreadEl = deps.spreadEl;
    const curlLayer = deps.curlLayer;

    /** 進行中の requestAnimationFrame ID。 */
    let curlRafId = null;

    /** 進行中カールの着地先正規位置（途中割り込み時の DOM 整合復元用）。 */
    let activeCurlTargetPos = null;

    /** 進行中の 3D ハードカバー開閉タイマー ID。 */
    let coverDoorTimer = null;

    /** 進行中の 3D ハードカバー開閉 rAF ID。 */
    let coverDoorRafId = null;

    /** 進行中の 3D ハードカバー transitionend リスナー。 */
    let coverDoorEndHandler = null;

    /** 単ページめくり／表紙開閉の rAF ID。 */
    let singleAnimRafId = null;

    /** 単ページめくり／表紙開閉の transitionend 監視対象要素とリスナー。 */
    let singleEndTarget = null;
    let singleEndHandler = null;

  /**
   * 進行中の単ページ用 transitionend / rAF 監視を解除する。
   */
  function clearSingleListeners() {
    if (singleAnimRafId !== null) {
      window.cancelAnimationFrame(singleAnimRafId);
      singleAnimRafId = null;
    }
    if (singleEndTarget !== null && singleEndHandler !== null) {
      singleEndTarget.removeEventListener("transitionend", singleEndHandler);
    }
    singleEndTarget = null;
    singleEndHandler = null;
  }

  /**
   * 次フレーム描画が確定してからコールバックを実行する（単ページ 0 フレーム閃光防止）。
   * @param {function(): void} fn 実行関数
   */
  function afterNextPaint(fn) {
    singleAnimRafId = window.requestAnimationFrame(function () {
      singleAnimRafId = window.requestAnimationFrame(function () {
        singleAnimRafId = null;
        fn();
      });
    });
  }

  /**
   * 進行中のカールおよび 3D 表紙開閉アニメーションを即時終了してクリアする。
   * 途中割り込み時は着地予定の見開きを DOM へ確定させ、ページ取りこぼしを防ぐ。
   */
  function cancelCurl() {
    clearSingleListeners();
    if (coverDoorTimer !== null) {
      window.clearTimeout(coverDoorTimer);
      coverDoorTimer = null;
    }
    if (coverDoorRafId !== null) {
      window.cancelAnimationFrame(coverDoorRafId);
      coverDoorRafId = null;
    }
    if (coverDoorEndHandler !== null) {
      coverDoor.removeEventListener("transitionend", coverDoorEndHandler);
      coverDoorEndHandler = null;
    }
    if (curlRafId !== null) {
      window.cancelAnimationFrame(curlRafId);
      curlRafId = null;
    }
    const interruptedPos = activeCurlTargetPos;
    activeCurlTargetPos = null;

    bookRig.classList.remove("is-opening", "is-open-handoff", "is-closing", "is-closing-prep", "is-curling");
    coverBackSlot.replaceChildren();
    curlLayer.classList.remove("is-active");
    curlLayer.replaceChildren();

    if (interruptedPos !== null) {
      deps.mountSpread(interruptedPos);
    } else {
      coverDoor.classList.toggle("is-door-hidden", deps.isSingleMode() || deps.getCurrentPos() > 0);
    }
  }

  /**
   * 閉じたハードカバーを中央背表紙軸で 3D 蝶番回転させて開く（拡縮・リフローなし）。
   * @param {number} targetPos 開いた後の正規見開き位置 (1, 3, 5...)
   * @param {boolean} shouldHash URL ハッシュを更新するか
   */
  function openFromCover(targetPos, shouldHash) {
    deps.ensureCoverFront();
    const backPage = deps.makeInteriorPage(targetPos, "left");
    const liveLeft = deps.makeInteriorPage(targetPos, "left");
    const liveRight = targetPos + 1 <= deps.getPageCount() ? deps.makeInteriorPage(targetPos + 1, "right") : deps.makeInteriorPage(deps.getPageCount() + 1, "right");

    coverBackSlot.replaceChildren(backPage);
    spreadEl.replaceChildren(liveLeft, liveRight);
    coverDoor.classList.remove("is-door-hidden");

    // 閉じたまま 3D レイヤーと初期 0deg を確定し、次フレームで滑らかに -180deg へ展開
    bookRig.classList.add("is-closed", "is-opening");
    void coverDoor.offsetWidth;
    bookRig.classList.remove("is-closed");

    deps.setCurrentPos(targetPos);
    deps.syncChrome();
    if (shouldHash) deps.syncHash(deps.getCurrentPos());

    let finished = false;
    function finishOpen() {
      if (finished) return;
      finished = true;
      if (coverDoorTimer !== null) {
        window.clearTimeout(coverDoorTimer);
        coverDoorTimer = null;
      }
      if (coverDoorEndHandler !== null) {
        coverDoor.removeEventListener("transitionend", coverDoorEndHandler);
        coverDoorEndHandler = null;
      }
      // まず下層のライブ左ページを表示してから 1 フレーム後にドアを外し、空白チラつきを完全防止
      bookRig.classList.add("is-open-handoff");
      coverDoorRafId = window.requestAnimationFrame(function () {
        coverDoorRafId = null;
        bookRig.classList.remove("is-opening", "is-open-handoff");
        coverDoor.classList.add("is-door-hidden");
        coverBackSlot.replaceChildren();
      });
    }

    coverDoorEndHandler = function (ev) {
      if (ev.target === coverDoor && ev.propertyName === "transform") finishOpen();
    };
    coverDoor.addEventListener("transitionend", coverDoorEndHandler);
    coverDoorTimer = window.setTimeout(finishOpen, COVER_ANIM_MS + 180);
  }

  /**
   * 開いた見開きからハードカバーを 3D 蝶番回転で閉じる（右ページを維持し暗転チラつきなし）。
   * @param {boolean} shouldHash URL ハッシュを更新するか
   */
  function closeToCover(shouldHash) {
    deps.ensureCoverFront();
    const leftChild = spreadEl.children[0];
    if (!leftChild) {
      deps.setCurrentPos(0);
      deps.mountSpread(0);
      deps.syncChrome();
      if (shouldHash) deps.syncHash(0);
      return;
    }

    // 現在の左ページをそのままドア裏面へ転写し、トランジション無しで -180deg に完全一致配置
    coverBackSlot.replaceChildren(leftChild.cloneNode(true));
    bookRig.classList.add("is-closing-prep");
    coverDoor.classList.remove("is-door-hidden");
    void coverDoor.offsetWidth;

    bookRig.classList.remove("is-closing-prep");
    bookRig.classList.add("is-closing", "is-closed");

    deps.setCurrentPos(0);
    deps.syncChrome();
    if (shouldHash) deps.syncHash(0);

    let finished = false;
    function finishClose() {
      if (finished) return;
      finished = true;
      if (coverDoorTimer !== null) {
        window.clearTimeout(coverDoorTimer);
        coverDoorTimer = null;
      }
      if (coverDoorEndHandler !== null) {
        coverDoor.removeEventListener("transitionend", coverDoorEndHandler);
        coverDoorEndHandler = null;
      }
      bookRig.classList.remove("is-closing");
      coverBackSlot.replaceChildren();
      spreadEl.replaceChildren();
    }

    coverDoorEndHandler = function (ev) {
      if (ev.target === coverDoor && ev.propertyName === "transform") finishClose();
    };
    coverDoor.addEventListener("transitionend", coverDoorEndHandler);
    coverDoorTimer = window.setTimeout(finishClose, COVER_ANIM_MS + 180);
  }

  /**
   * 2 ページ見開き用の右下角（次へ）／左下角（前へ）カールアニメーションを再生する。
   * @param {"next"|"prev"} dir 進行方向
   * @param {HTMLElement} oldPageClone めくられる元のページ（クローン）
   * @param {HTMLElement} flapBackNode 巻き上がった裏面に見せる次ページ
   * @param {number} targetPos 完了後の正規位置
   */
  function playSpreadCurl(dir, oldPageClone, flapBackNode, targetPos) {
    const rect = spreadWrap.getBoundingClientRect();
    const totalW = rect.width;
    const totalH = rect.height;
    const W = totalW / 2;
    const H = totalH;
    if (W < 40 || H < 40) {
      deps.mountSpread(targetPos);
      return;
    }

    const keepSlot = el("div", "curl-slot");
    keepSlot.style.width = W + "px";
    keepSlot.style.left = dir === "next" ? W + "px" : "0px";
    oldPageClone.style.width = W + "px";
    oldPageClone.style.height = H + "px";
    keepSlot.appendChild(oldPageClone);

    const flap = el("div", "curl-flap");
    flap.style.width = W + "px";
    flap.style.height = H + "px";
    flapBackNode.style.width = W + "px";
    flapBackNode.style.height = H + "px";
    flap.appendChild(flapBackNode);

    const canvas = document.createElement("canvas");
    canvas.className = "curl-canvas";
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.max(1, Math.round(totalW * dpr));
    canvas.height = Math.max(1, Math.round(totalH * dpr));
    const ctx = canvas.getContext("2d");
    if (ctx) ctx.scale(dpr, dpr);

    curlLayer.replaceChildren(keepSlot, flap, canvas);
    curlLayer.classList.add("is-active");
    bookRig.classList.add("is-curling");
    activeCurlTargetPos = targetPos;

    const pageRectSpread =
      dir === "next"
        ? [[W, 0], [2 * W, 0], [2 * W, H], [W, H]]
        : [[0, 0], [W, 0], [W, H], [0, H]];

    const startTime = performance.now();

    function frame(now) {
      const raw = Math.max(0, Math.min(1, (now - startTime) / CURL_DURATION_MS));
      const u = easeInOutCubic(raw);
      const alpha = CURL_MAX_ANGLE_RAD * Math.pow(1 - u, 1.25);

      const ax = dir === "next" ? 2 * W - W * u : W * u;
      const ay = H;
      const nx = dir === "next" ? Math.cos(alpha) : -Math.cos(alpha);
      const ny = Math.sin(alpha);

      // 静止している元ページ側（<= 0）と、めくれ上がった角側（>= 0）
      const keepSpread = clipPolygon(pageRectSpread, ax, ay, nx, ny, false);
      const liftSpread = clipPolygon(pageRectSpread, ax, ay, nx, ny, true);

      const keepLocal = keepSpread.map(function (pt) {
        return [dir === "next" ? pt[0] - W : pt[0], pt[1]];
      });
      keepSlot.style.clipPath = toCssPolygon(keepLocal);

      // 裏面ページ（next: newLeft [0..W]、prev: newRight [0..W]）のローカルクリップ
      const flapLocal = liftSpread.map(function (pt) {
        return [dir === "next" ? 2 * W - pt[0] : W - pt[0], pt[1]];
      });
      flap.style.clipPath = toCssPolygon(flapLocal);

      // 厳密な 2D 鏡映 × 裏面反転 = 純粋剛体回転＋平行移動 (det = +1)
      const a = 2 * nx * nx - 1;
      const b = 2 * nx * ny;
      const c = -2 * nx * ny;
      const d = 1 - 2 * ny * ny;
      const dotA = ax * nx + ay * ny;
      const mirrorX = dir === "next" ? 2 * W : W;
      const tx = (1 - 2 * nx * nx) * mirrorX + 2 * nx * dotA;
      const ty = -2 * nx * ny * mirrorX + 2 * ny * dotA;
      flap.style.transform =
        "matrix(" +
        a.toFixed(5) + "," +
        b.toFixed(5) + "," +
        c.toFixed(5) + "," +
        d.toFixed(5) + "," +
        tx.toFixed(2) + "," +
        ty.toFixed(2) + ")";

      if (ctx) {
        const reflected = liftSpread.map(function (pt) {
          const dist = (pt[0] - ax) * nx + (pt[1] - ay) * ny;
          return [pt[0] - 2 * dist * nx, pt[1] - 2 * dist * ny];
        });
        const intensity = Math.sin(Math.PI * Math.pow(raw, 0.85));
        drawCurlLighting(ctx, totalW, totalH, ax, ay, nx, ny, liftSpread, reflected, intensity);
      }

      if (raw < 1) {
        curlRafId = window.requestAnimationFrame(frame);
      } else {
        curlRafId = null;
        activeCurlTargetPos = null;
        // デコード済みの実 DOM ノードをそのまま再利用し、画像の再デコード閃光をゼロにする
        flapBackNode.style.width = "";
        flapBackNode.style.height = "";
        const underStay = dir === "next" ? spreadEl.children[1] : spreadEl.children[0];
        if (underStay) {
          if (dir === "next") {
            spreadEl.replaceChildren(flapBackNode, underStay);
          } else {
            spreadEl.replaceChildren(underStay, flapBackNode);
          }
        } else {
          deps.mountSpread(targetPos);
        }
        curlLayer.classList.remove("is-active");
        bookRig.classList.remove("is-curling");
        curlLayer.replaceChildren();
      }
    }

    frame(startTime);
  }

  /**
   * 単ページモード専用の純 GPU ハードカバー開閉（ライブ DOM 再利用で再デコード閃光を防止）。
   * @param {"open"|"close"} action 開く／閉じる
   * @param {number} targetPos 完了後の正規位置
   * @param {boolean} shouldHash URL ハッシュを更新するか
   */
  function playSingleCoverDoor(action, targetPos, shouldHash) {
    const scrim = el("div", "single-turn-scrim is-cover is-no-anim");
    const door = el("div", "single-cover-door is-no-anim");
    let coverNode = null;

    if (action === "open") {
      // 表示済み表紙 DOM をそのまま再利用し、背景・ロゴ画像の再デコード閃光をゼロにする
      const liveCover = spreadEl.children[0];
      coverNode = liveCover && liveCover.classList.contains("page-cover-closed") ? liveCover : deps.makeClosedCover();
      door.appendChild(coverNode);
      door.style.transform = "translate3d(0, 0, 0)";
      scrim.style.opacity = "0.26";
      curlLayer.replaceChildren(scrim, door);
      curlLayer.classList.add("is-active");

      deps.setCurrentPos(targetPos);
      deps.mountSpread(deps.getCurrentPos());
      deps.syncChrome();
      if (shouldHash) deps.syncHash(deps.getCurrentPos());

      afterNextPaint(function () {
        scrim.classList.remove("is-no-anim");
        door.classList.remove("is-no-anim");
        door.style.transform = "translate3d(-104%, 0, 0)";
        scrim.style.opacity = "0";
      });
    } else {
      // 現在の本文ページを下層に保持したまま、表紙ボードを左から滑らかに被せて閉じる
      coverNode = deps.makeClosedCover();
      door.appendChild(coverNode);
      door.style.transform = "translate3d(-104%, 0, 0)";
      scrim.style.opacity = "0";
      curlLayer.replaceChildren(scrim, door);
      curlLayer.classList.add("is-active");

      deps.setCurrentPos(0);
      deps.syncChrome();
      if (shouldHash) deps.syncHash(0);

      afterNextPaint(function () {
        scrim.classList.remove("is-no-anim");
        door.classList.remove("is-no-anim");
        door.style.transform = "translate3d(0, 0, 0)";
        scrim.style.opacity = "0.28";
      });
    }

    activeCurlTargetPos = targetPos;
    let done = false;
    function finishSingleDoor() {
      if (done) return;
      done = true;
      clearSingleListeners();
      if (coverDoorTimer !== null) {
        window.clearTimeout(coverDoorTimer);
        coverDoorTimer = null;
      }
      activeCurlTargetPos = null;
      if (action === "close") {
        // 描画済みの表紙ノードをそのまま本文スロットへ移し、暗転チラつきを防ぐ
        bookRig.classList.add("is-closed");
        spreadEl.replaceChildren(coverNode);
      }
      curlLayer.classList.remove("is-active");
      curlLayer.replaceChildren();
    }

    singleEndTarget = door;
    singleEndHandler = function (ev) {
      if (ev.target === door && ev.propertyName === "transform") finishSingleDoor();
    };
    door.addEventListener("transitionend", singleEndHandler);
    coverDoorTimer = window.setTimeout(finishSingleDoor, SINGLE_COVER_MS + 180);
  }

  /**
   * 単ページ（モバイル／タブレット）用の純 GPU スライドめくりアニメーションを再生する。
   * clip-path 毎フレーム更新と Canvas 同期ズレを排し、高リフレッシュ Android Chrome のちらつきを防ぐ。
   * @param {"next"|"prev"} dir 進行方向
   * @param {HTMLElement} outgoingNode めくられる元の単ページ DOM（ライブ再利用）
   * @param {number} savedScrollTop 元ページのスクロール位置 (px)
   * @param {number} targetPos 完了後の正規位置
   * @param {boolean} shouldHash URL ハッシュを更新するか
   */
  function playSingleCurl(dir, outgoingNode, savedScrollTop, targetPos, shouldHash) {
    const rect = spreadWrap.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40 || !outgoingNode) {
      deps.setCurrentPos(targetPos);
      deps.mountSpread(targetPos);
      deps.syncChrome();
      if (shouldHash) deps.syncHash(targetPos);
      return;
    }

    const scrim = el("div", "single-turn-scrim is-no-anim");
    scrim.style.opacity = "0.22";

    const sheet = el("div", "single-turn-sheet is-no-anim " + (dir === "next" ? "is-next" : "is-prev"));
    sheet.style.transform = "translate3d(0, 0, 0)";
    sheet.appendChild(outgoingNode);

    curlLayer.replaceChildren(scrim, sheet);
    curlLayer.classList.add("is-active");

    // 表示層へ移した直後にスクロール位置を復元し、めくり開始時の先頭ジャンプを防止
    if (savedScrollTop > 0) {
      const outScroll = outgoingNode.querySelector(".page-scroll");
      if (outScroll) outScroll.scrollTop = savedScrollTop;
    }

    deps.setCurrentPos(targetPos);
    deps.mountSpread(targetPos);
    deps.syncChrome();
    if (shouldHash) deps.syncHash(targetPos);

    activeCurlTargetPos = targetPos;
    const exitX = dir === "next" ? "-104%" : "104%";

    afterNextPaint(function () {
      scrim.classList.remove("is-no-anim");
      sheet.classList.remove("is-no-anim");
      sheet.style.transform = "translate3d(" + exitX + ", 0, 0)";
      scrim.style.opacity = "0";
    });

    let done = false;
    function finishSingleTurn() {
      if (done) return;
      done = true;
      clearSingleListeners();
      if (coverDoorTimer !== null) {
        window.clearTimeout(coverDoorTimer);
        coverDoorTimer = null;
      }
      activeCurlTargetPos = null;
      if (spreadEl.children.length === 0) deps.mountSpread(targetPos);
      curlLayer.classList.remove("is-active");
      bookRig.classList.remove("is-curling");
      curlLayer.replaceChildren();
    }

    singleEndTarget = sheet;
    singleEndHandler = function (ev) {
      if (ev.target === sheet && ev.propertyName === "transform") finishSingleTurn();
    };
    sheet.addEventListener("transitionend", singleEndHandler);
    coverDoorTimer = window.setTimeout(finishSingleTurn, SINGLE_TURN_MS + 180);
  }

    return Object.freeze({
      cancelCurl: cancelCurl,
      openFromCover: openFromCover,
      closeToCover: closeToCover,
      playSpreadCurl: playSpreadCurl,
      playSingleCoverDoor: playSingleCoverDoor,
      playSingleCurl: playSingleCurl,
    });
  }

  /* ===================================================================
     4. モジュール公開
     =================================================================== */

  NS.curl = Object.freeze({
    createFlipController: createFlipController,
  });
})(typeof globalThis !== "undefined" ? globalThis : window);
