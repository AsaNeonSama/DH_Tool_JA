/**
 * @fileoverview 右下／左下角からの斜めページカール幾何計算・Canvas 陰影・3D 蝶番開閉制御。
 * デスクトップ・タブレット・スマホのすべてで同一の 2 頁ハードカバーリグと物理モデルを共有する。
 */
(function (root) {
  "use strict";

  /* ===================================================================
     1. 依存参照・定数
     =================================================================== */

  const NS = (root.DHWiki = root.DHWiki || {});
  const CURL_DURATION_MS = NS.CONSTS.CURL_DURATION_MS;
  const COVER_ANIM_MS = NS.CONSTS.COVER_ANIM_MS;
  const SHADOW_CANVAS_SCALE = 1;
  const SHADOW_CANVAS_SCALE_MOBILE = 0.5;
  const LIGHT_CANVAS_SCALE = 1;
  const CURL_MAX_ANGLE_RAD = NS.CONSTS.CURL_MAX_ANGLE_RAD;
  const el = NS.dom.el;

  /**
   * 要素へ `clip-path` および `-webkit-clip-path` を同時反映する（iOS Safari / WebKit 互換）。
   * @param {HTMLElement} node 対象要素
   * @param {string} val clip-path 値（空文字で解除）
   */
  function setClipPath(node, val) {
    node.style.webkitClipPath = val;
    node.style.clipPath = val;
  }

  /* ===================================================================
     2. 純粋幾何・Canvas 陰影描画関数
     =================================================================== */

  /**
   * 重厚な革装ハードカバーの初動慣性と着地減衰を表現するイージング関数。
   * @param {number} t 0..1 の線形進捗
   * @returns {number} イージング済み進捗 (0..1)
   */
  function easeHardcover(t) {
    const cubic = t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
    const quint = t < 0.5 ? 16 * t * t * t * t * t : 1 - Math.pow(-2 * t + 2, 5) / 2;
    return cubic * 0.55 + quint * 0.45;
  }

  /**
   * 滑らかな Hermite 補間 (0..1) を返す。
   * @param {number} edge0 開始しきい値
   * @param {number} edge1 終了しきい値
   * @param {number} x 入力値
   * @returns {number} クランプ済み補間値 (0..1)
   */
  function smoothstep(edge0, edge1, x) {
    if (edge1 <= edge0) return x >= edge1 ? 1 : 0;
    const s = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
    return s * s * (3 - 2 * s);
  }

  /**
   * ドラッグ離指時の慣性減衰イージング（ease-out cubic）。
   * @param {number} t 0..1 の線形進捗
   * @returns {number} イージング済み進捗 (0..1)
   */
  function easeOutCubic(t) {
    return 1 - Math.pow(1 - t, 3);
  }

  /**
   * ルート要素の CSS カスタムプロパティから数値 (px) を取得する。
   * @param {CSSStyleDeclaration} rootCs 計算済みスタイル
   * @param {string} prop CSS 変数名
   * @param {number} fallback 取得失敗時の既定値
   * @returns {number} 数値 (px)
   */
  function readCssPx(rootCs, prop, fallback) {
    const val = parseFloat(rootCs.getPropertyValue(prop));
    return Number.isFinite(val) ? val : fallback;
  }

  /**
   * 前表紙の接地ベベル影を係数 (0..1) に応じて生成する。1.0 時は CSS 既定へ戻す。
   * @param {number} alpha 外周シャドウ係数 (0..1)
   * @returns {string} box-shadow 文字列（既定復帰時は空文字）
   */
  function buildCoverFrontShadow(alpha) {
    if (alpha >= 0.999) return "";
    const a = Math.max(0, alpha);
    const a1 = a.toFixed(3);
    const a5 = (0.82 * a).toFixed(3);
    const a6 = (0.68 * a).toFixed(3);
    return (
      "1px 0 0 rgba(33, 27, 22, " + a1 + "), " +
      "3px 0 0 rgba(17, 14, 11, " + a1 + "), " +
      "5px 1px 0 rgba(8, 6, 5, " + a1 + "), " +
      "6px 2px 0 rgba(4, 3, 2, " + a1 + "), " +
      "10px 3px 16px rgba(0, 0, 0, " + a5 + "), " +
      "2px 4px 10px rgba(0, 0, 0, " + a6 + "), " +
      "inset 0 1px 1px rgba(255, 232, 198, 0.09), " +
      "inset 0 -4px 6px rgba(0, 0, 0, 0.76)"
    );
  }

  /**
   * カール片の外側へ柔らかな 2 層浮遊シャドウを Canvas 描画する（内側は抜いて破れ欠けへの黒影侵入を防止）。
   * 紙の浮き上がり量 (`curlExtent`) に応じてボケ幅と方向オフセットを連続変化させ、自然な紙影を実現する。
   * @param {CanvasRenderingContext2D} ctx 2D コンテキスト
   * @param {number} cw キャンバス幅 (CSS px)
   * @param {number} ch キャンバス高 (CSS px)
   * @param {Array<[number, number]>} flapPoly 反射後のカール片領域
   * @param {number} intensity 影の強さ (0..1)
   * @param {number} curlExtent 折り目からの最大めくり距離 (CSS px)
   * @param {"next"|"prev"} dir 進行方向
   * @param {number} dpr デバイスピクセル比
   */
  function drawFlapShadow(ctx, cw, ch, flapPoly, intensity, curlExtent, dir, dpr) {
    ctx.clearRect(0, 0, cw, ch);
    if (intensity <= 0.01 || flapPoly.length < 3 || curlExtent <= 1) return;
    const loft = Math.min(1, curlExtent / 220);
    const dirSign = dir === "next" ? -1 : 1;

    ctx.save();
    ctx.beginPath();
    ctx.moveTo(flapPoly[0][0], flapPoly[0][1]);
    for (let i = 1; i < flapPoly.length; i += 1) {
      ctx.lineTo(flapPoly[i][0], flapPoly[i][1]);
    }
    ctx.closePath();

    // 1. 広く柔らかな環境浮遊影（持ち上がり高さに連動して拡散・オフセット）
    ctx.shadowColor = "rgba(22, 13, 4, " + (0.22 * intensity).toFixed(3) + ")";
    ctx.shadowBlur = (12 + 18 * loft) * dpr;
    ctx.shadowOffsetX = dirSign * (2.5 + 4 * loft) * dpr;
    ctx.shadowOffsetY = (3 + 4.5 * loft) * dpr;
    ctx.fillStyle = "rgba(22, 13, 4, 1)";
    ctx.fill();

    // 2. ページ近傍の控えめな接地影（角めくり初期でも自然に立体感を支える）
    ctx.shadowColor = "rgba(24, 14, 5, " + (0.14 * intensity).toFixed(3) + ")";
    ctx.shadowBlur = (5 + 6 * loft) * dpr;
    ctx.shadowOffsetX = dirSign * (1 + 1.5 * loft) * dpr;
    ctx.shadowOffsetY = (1.5 + 2.2 * loft) * dpr;
    ctx.fill();

    // カール片の内部（および 1.5px 境界フリンジ）を抜き、破れ欠けの奥へ影が落ちないようにする
    ctx.shadowColor = "transparent";
    ctx.shadowBlur = 0;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = 0;
    ctx.globalCompositeOperation = "destination-out";
    ctx.fill();
    ctx.lineWidth = dpr < 1 ? 2.5 : 1.5;
    ctx.stroke();
    ctx.restore();
  }

  /**
   * 紙の自重と慣性を感じるイージング関数（cubic と quart のブレンド）。
   * @param {number} t 0..1 の線形進捗
   * @returns {number} イージング済み進捗
   */
  function easeInOutWeighted(t) {
    const cubic = t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
    const quart = t < 0.5 ? 8 * t * t * t * t : 1 - Math.pow(-2 * t + 2, 4) / 2;
    return cubic * 0.45 + quart * 0.55;
  }

  /**
   * `easeInOutWeighted(t) === targetU` となる線形進捗 `t` を二分探索で求める。
   * ホバー角めくりから本めくりへ速度連続で接続するために使用する。
   * @param {number} targetU 目標進捗 (0..1)
   * @returns {number} 対応する線形進捗 (0..1)
   */
  function invertEaseInOutWeighted(targetU) {
    const clamped = Math.max(0, Math.min(1, targetU));
    let lo = 0;
    let hi = 1;
    for (let i = 0; i < 22; i += 1) {
      const mid = (lo + hi) * 0.5;
      if (easeInOutWeighted(mid) < clamped) lo = mid;
      else hi = mid;
    }
    return (lo + hi) * 0.5;
  }

  /**
   * 進捗 `u` (0..1) に対する滑らかな陰影強度を返す（ホバー〜クリック〜着地まで段差ゼロで連続）。
   * @param {number} u 正規カール進捗 (0..1)
   * @returns {number} 陰影強度 (0..1)
   */
  function computeCurlIntensity(u) {
    const liftIn = smoothstep(0.0, 0.08, u);
    const midBoost = 0.76 + 0.24 * smoothstep(0.14, 0.48, u);
    const settleOut = 1 - smoothstep(0.68, 0.995, u);
    return liftIn * midBoost * settleOut;
  }

  /**
   * 斜め折り目が出発側ページの外側上隅 `(sStart, 0)` を通過する進捗 `uClear` を二分探索で求める。
   * 大ジャンプめくり時に静止中の `keepSlot` 外縁より先に `.fore-stack` が後退して縦隙間が開くのを防ぐ。
   * @param {number} W 片頁幅 (px)
   * @param {number} H 頁高 (px)
   * @param {number} sStart 出発側の小口幅 (px)
   * @param {number} bStart 出発側の下端小口高 (px)
   * @returns {number} 上隅クリア進捗 (0.2..0.72)
   */
  function computeTopCornerClearU(W, H, sStart, bStart) {
    const spanX = Math.max(1, W - sStart);
    let lo = 0;
    let hi = 1;
    for (let i = 0; i < 20; i += 1) {
      const mid = (lo + hi) * 0.5;
      const alpha = CURL_MAX_ANGLE_RAD * Math.pow(1 - mid, 1.25);
      const signed = spanX * mid * Math.cos(alpha) - (H - bStart * (1 - mid)) * Math.sin(alpha);
      if (signed < 0) lo = mid;
      else hi = mid;
    }
    return Math.max(0.2, Math.min(0.72, hi + 0.015));
  }

  /**
   * 単ページモードの「前へ」めくり開始時に、折り目・カール片・浮遊影が画面左外へ完全に収まる最大初期進捗を求める。
   * これにより開始フレームの跳変を 0px に保ちつつ、画面左外での空走遅延を解消して即座に視界へ引き込む。
   * @param {number} W 片頁幅 (px)
   * @param {number} H 頁高 (px)
   * @param {number} sStart 出発側（左頁）の小口幅 (px)
   * @param {number} bStart 出発側（左頁）の下端小口高 (px)
   * @param {number} sTarget 着地側（右頁）の小口幅 (px)
   * @param {number} bTarget 着地側（右頁）の下端小口高 (px)
   * @param {number} viewportLeftInSpread `#spreadWrap` 座標における画面左端 X (px)
   * @returns {number} 安全な初期進捗 (0..0.46)
   */
  function computeSinglePrevStartU(W, H, sStart, bStart, sTarget, bTarget, viewportLeftInSpread) {
    const safeLimitX = viewportLeftInSpread - 52;
    if (safeLimitX <= sStart + 12) return 0;

    let lo = 0;
    let hi = 0.46;
    for (let i = 0; i < 14; i += 1) {
      const mid = (lo + hi) * 0.5;
      const alpha = CURL_MAX_ANGLE_RAD * Math.pow(1 - mid, 1.25);
      const cosA = Math.cos(alpha);
      const sinA = Math.sin(alpha);
      const ax = sStart + (W - sStart) * mid;
      const ay = (H - bStart) + bStart * mid;
      const foldMaxX = ax + (H - ay) * (sinA / Math.max(1e-4, cosA));

      const edgeRelax = smoothstep(0.2, 0.72, mid);
      const insetX = sStart + (sTarget - sStart) * edgeRelax;
      const insetY = bStart + (bTarget - bStart) * edgeRelax;
      const dBot = Math.max(0, (insetX - ax) * -cosA + (H - insetY - ay) * sinA);
      const dTop = Math.max(0, (insetX - ax) * -cosA + (0 - ay) * sinA);
      const maxX = Math.max(foldMaxX, insetX + 2 * dBot * cosA, insetX + 2 * dTop * cosA);

      if (maxX <= safeLimitX) lo = mid;
      else hi = mid;
    }
    return lo > 0.02 ? lo : 0;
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
   * 頂点配列を内包する矩形バウンディングボックスを算出する（Canvas fillRect の過剰塗りを抑止）。
   * @param {Array<[number, number]>} poly 頂点配列
   * @param {number} cw キャンバス幅
   * @param {number} ch キャンバス高
   * @returns {{ x: number, y: number, w: number, h: number }} バウンディングボックス
   */
  function computePolyBounds(poly, cw, ch) {
    let minX = poly[0][0];
    let maxX = minX;
    let minY = poly[0][1];
    let maxY = minY;
    for (let i = 1; i < poly.length; i += 1) {
      const px = poly[i][0];
      const py = poly[i][1];
      if (px < minX) minX = px;
      if (px > maxX) maxX = px;
      if (py < minY) minY = py;
      if (py > maxY) maxY = py;
    }
    const x = Math.max(0, Math.floor(minX) - 2);
    const y = Math.max(0, Math.floor(minY) - 2);
    const w = Math.min(cw - x, Math.ceil(maxX) - x + 4);
    const h = Math.min(ch - y, Math.ceil(maxY) - y + 4);
    return { x: x, y: y, w: Math.max(0, w), h: Math.max(0, h) };
  }

  /**
   * 折り目直線に沿った自然な落下影とカール裏面の柔らかな羊皮紙円筒シェーディングを Canvas へ描画する。
   * めくり幅 (`curlExtent`) に応じてグラデーション幅を自動スケーリングし、角ホバーから全面めくりまで破綻を防ぐ。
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
   * @param {number} curlExtent 折り目からの最大めくり距離 (CSS px)
   */
  function drawCurlLighting(ctx, cw, ch, ax, ay, nx, ny, revealedPoly, flapPoly, intensity, curlExtent) {
    ctx.clearRect(0, 0, cw, ch);
    if (intensity <= 0.01 || curlExtent <= 1) return;

    const minDim = Math.min(cw, ch);

    // 1. めくられた下ページへ落ちる自然な多段減衰シャドウ（+n 方向）
    if (revealedPoly.length >= 3) {
      const castDist = Math.min(minDim * 0.105, Math.max(16, curlExtent * 0.44));
      const rb = computePolyBounds(revealedPoly, cw, ch);
      if (rb.w > 0 && rb.h > 0) {
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(revealedPoly[0][0], revealedPoly[0][1]);
        for (let i = 1; i < revealedPoly.length; i += 1) {
          ctx.lineTo(revealedPoly[i][0], revealedPoly[i][1]);
        }
        ctx.closePath();
        ctx.clip();

        const gCast = ctx.createLinearGradient(ax, ay, ax + nx * castDist, ay + ny * castDist);
        gCast.addColorStop(0, "rgba(22, 13, 4, " + (0.36 * intensity).toFixed(3) + ")");
        gCast.addColorStop(0.18, "rgba(26, 15, 5, " + (0.24 * intensity).toFixed(3) + ")");
        gCast.addColorStop(0.42, "rgba(30, 18, 6, " + (0.12 * intensity).toFixed(3) + ")");
        gCast.addColorStop(0.7, "rgba(32, 20, 7, " + (0.04 * intensity).toFixed(3) + ")");
        gCast.addColorStop(1, "rgba(32, 20, 7, 0)");
        ctx.fillStyle = gCast;
        ctx.fillRect(rb.x, rb.y, rb.w, rb.h);
        ctx.restore();
      }
    }

    // 2. 巻き上がった裏面の柔らかなマット羊皮紙円筒シェーディング（-n 方向）
    if (flapPoly.length >= 3) {
      const sheenDist = Math.min(minDim * 0.125, Math.max(20, curlExtent * 0.56));
      const fb = computePolyBounds(flapPoly, cw, ch);
      if (fb.w > 0 && fb.h > 0) {
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(flapPoly[0][0], flapPoly[0][1]);
        for (let i = 1; i < flapPoly.length; i += 1) {
          ctx.lineTo(flapPoly[i][0], flapPoly[i][1]);
        }
        ctx.closePath();
        ctx.clip();

        const gFlap = ctx.createLinearGradient(ax, ay, ax - nx * sheenDist, ay - ny * sheenDist);
        gFlap.addColorStop(0, "rgba(36, 22, 7, " + (0.26 * intensity).toFixed(3) + ")");
        gFlap.addColorStop(0.1, "rgba(46, 28, 10, " + (0.09 * intensity).toFixed(3) + ")");
        gFlap.addColorStop(0.25, "rgba(255, 246, 224, " + (0.2 * intensity).toFixed(3) + ")");
        gFlap.addColorStop(0.44, "rgba(248, 234, 200, " + (0.08 * intensity).toFixed(3) + ")");
        gFlap.addColorStop(0.72, "rgba(74, 48, 18, " + (0.05 * intensity).toFixed(3) + ")");
        gFlap.addColorStop(1, "rgba(74, 48, 18, 0)");
        ctx.fillStyle = gFlap;
        ctx.fillRect(fb.x, fb.y, fb.w, fb.h);
        ctx.restore();
      }
    }
  }

  /* ===================================================================
     3. ページめくり／ハードカバー開閉コントローラ生成
     =================================================================== */

  /**
   * ページカールおよび 3D ハードカバー開閉アニメーション制御器を生成する。
   * @param {
   *   bookRig: HTMLElement,
   *   paperZone: HTMLElement,
   *   coverDoor: HTMLElement,
   *   coverFrontSlot: HTMLElement,
   *   coverBackSlot: HTMLElement,
   *   coverEdgeStrip: HTMLElement,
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
   *   makeSpreadPair: function(number): { left: HTMLElement, right: HTMLElement, leftIsEndpaper: boolean },
   *   mountSpread: function(number): void,
   *   computeStackMetrics: function(number): { left: number, right: number, bottomLeft: number, bottomRight: number },
   *   maxPos: function(): number,
   *   syncChrome: function(Object=): void,
   *   syncStack: function(number, Object=): void,
   *   commitStack: function(number, boolean=): void,
   *   syncHash: function(number): void,
   *   onAnimationEnd?: function(): void
   * } deps DOM 参照および状態コールバック
   * @returns {
   *   cancelCurl: function(): void,
   *   isAnimating: function(): boolean,
   *   setCornerHover: function("next"|"prev", boolean): void,
   *   consumeCornerHover: function("next"|"prev", number): (Object|null),
   *   openFromCover: function(number, boolean): void,
   *   closeToCover: function(boolean): void,
   *   playSpreadCurl: function("next"|"prev", HTMLElement, HTMLElement, number, number, number=): void,
   *   continueSpreadCurl: function(Object): void,
   *   startSingleDrag: function("next"|"prev"): boolean,
   *   moveSingleDrag: function(number): number,
   *   endSingleDrag: function(boolean, number): void,
   *   isDraggingSingle: function(): boolean,
   *   warmLayoutCache: function(): void,
   *   invalidateLayoutCache: function(): void
   * } 制御 API
   */
  function createFlipController(deps) {
    const bookRig = deps.bookRig;
    const paperZone = deps.paperZone || document.getElementById("paperZone");
    const coverDoor = deps.coverDoor;
    const coverFrontSlot = deps.coverFrontSlot || document.getElementById("coverFrontSlot");
    const coverBackSlot = deps.coverBackSlot;
    const coverEdgeStrip = deps.coverEdgeStrip || document.getElementById("coverEdgeStrip");
    const spreadWrap = deps.spreadWrap;
    const spreadEl = deps.spreadEl;
    const curlLayer = deps.curlLayer;

    const stageEl = bookRig.parentElement;
    const boardLeft = bookRig.querySelector(".board-left");
    const spineOpenCap = bookRig.querySelector(".spine-open-cap");
    const spineClosedBarrel = bookRig.querySelector(".spine-closed-barrel");
    const foreStackLeft = bookRig.querySelector(".fore-stack-left");
    const foreStackRight = bookRig.querySelector(".fore-stack-right");
    const fanRightSteps = foreStackRight ? Array.prototype.slice.call(foreStackRight.querySelectorAll(".fan-step")) : [];
    const bottomEdgeLeft = bookRig.querySelector(".bottom-edge-left");
    const bottomEdgeRight = bookRig.querySelector(".bottom-edge-right");
    const underSheetLeft = bookRig.querySelector(".under-sheet-left");
    const underSheetRight = bookRig.querySelector(".under-sheet-right");
    const coverCastShadow = bookRig.querySelector(".cover-cast-shadow");

    // 閉時右小口の影を box-shadow 再描画ではなくリーフ要素の純 GPU opacity で表現する
    let foreRightClosedShade = null;
    if (foreStackRight) {
      foreRightClosedShade = el("div", "fore-stack-right-closed-shade");
      foreRightClosedShade.setAttribute("aria-hidden", "true");
      foreStackRight.appendChild(foreRightClosedShade);
    }

    // 表紙前面・裏面の陰影ベールおよび左半分花布同期要素（親サブツリー再計算を根絶）
    let coverFrontShade = null;
    let coverBackShade = null;
    let coverBackSpineCap = null;

    // カール層内の 4 スロット・2D Canvas を常時マウントで再利用し、めくり毎の GPU テクスチャ再確保・閃光を根絶
    const persistentKeepSlot = el("div", "curl-slot");
    const persistentFlap = el("div", "curl-flap");
    const sharedShadowCanvas = document.createElement("canvas");
    sharedShadowCanvas.className = "curl-canvas curl-canvas-shadow";
    const sharedShadowCtx = sharedShadowCanvas.getContext("2d");
    const sharedLightCanvas = document.createElement("canvas");
    sharedLightCanvas.className = "curl-canvas curl-canvas-light";
    const sharedLightCtx = sharedLightCanvas.getContext("2d");
    let sharedShadowW = 0;
    let sharedShadowH = 0;
    let sharedLightW = 0;
    let sharedLightH = 0;
    curlLayer.replaceChildren(persistentKeepSlot, sharedShadowCanvas, persistentFlap, sharedLightCanvas);

    /** リサイズ時のみ破棄するレイアウト寸法キャッシュ（rAF・DOM 書込後の強制同期レイアウトを根絶）。 */
    let cachedSpreadSize = null;
    let cachedDoorMetrics = null;
    let cachedStackScale = null;
    let cachedPaperRimX = null;

    /** ハードカバー開閉 rAF のダーティチェック状態。 */
    let doorFrameState = null;

    /** 直接小口インラインスタイルが適用中か（commitStack / cancelCurl で一括解除）。 */
    let hasDirectSideStack = false;

    /** 進行中のカール rAF ID。 */
    let curlRafId = null;

    /** 進行中カールの着地先正規位置（途中割り込み時の DOM・厚み整合復元用）。 */
    let activeCurlTargetPos = null;

    /** 進行中ハードカバー開閉の着地先正規位置（途中割り込み時の DOM・厚み整合復元用）。 */
    let activeDoorTargetPos = null;

    /** 進行中の専用 rAF ハードカバー開閉 ID。 */
    let coverDoorRafId = null;

    /** 進行中の指先ドラッグ・慣性着地セッション（単ページモード統一エンジン）。 */
    let dragSession = null;

    /** 指先ドラッグ離指後の慣性着地 rAF ID。 */
    let dragRafId = null;

    /** 指先ドラッグ移動描画を vsync に統合する rAF ID。 */
    let dragMoveRafId = null;

    /** ポインターがホバー中の右下／左下角方向（めくり完了後の再ホバー復帰用）。 */
    let hoveredCornerDir = null;

    /** 実ページ角ホバープレビューのセッション状態（非ホバー時は null）。 */
    let hoverSession = null;

    /** 角ホバープレビューの rAF ID。 */
    let hoverRafId = null;

    /** めくり完了後に角へポインターが留まっている場合の再立ち上げタイマー ID。 */
    let hoverReenterTimer = null;

    /**
     * ページめくり前のクリーンなタイミングで寸法キャッシュを事前確定し、DOM 書込後の強制同期レイアウトを防止する。
     */
    function warmLayoutCache() {
      getSpreadSize();
      getStackScale();
    }

    /**
     * キャッシュ済みレイアウト寸法を破棄する（リサイズ・回転・単/見開き切替時に呼び出す）。
     */
    function invalidateLayoutCache() {
      cachedSpreadSize = null;
      cachedDoorMetrics = null;
      cachedStackScale = null;
      cachedPaperRimX = null;
    }

    /**
     * 現在の `--stack-scale` と `--paper-rim-x` をキャッシュ付きで取得する。
     * @returns {number} 小口スケール係数
     */
    function getStackScale() {
      if (cachedStackScale !== null) return cachedStackScale;
      const rootCs = window.getComputedStyle(document.documentElement);
      cachedStackScale = readCssPx(rootCs, "--stack-scale", 1);
      cachedPaperRimX = readCssPx(rootCs, "--paper-rim-x", 10);
      return cachedStackScale;
    }

    /**
     * `#spreadWrap` の表示寸法をキャッシュ付きで取得する（DOM 変更前に呼び出すこと）。
     * @returns {{ totalW: number, totalH: number, W: number, H: number }|null} 寸法
     */
    function getSpreadSize() {
      if (cachedSpreadSize !== null) return cachedSpreadSize;
      const rect = spreadWrap.getBoundingClientRect();
      if (rect.width < 40 || rect.height < 40) return null;
      cachedSpreadSize = {
        totalW: rect.width,
        totalH: rect.height,
        W: rect.width / 2,
        H: rect.height,
      };
      return cachedSpreadSize;
    }

    /**
     * 表紙前面スロット末尾へリーフ陰影ベール要素を配置（初回のみ）して返す。
     * @returns {HTMLElement|null} 陰影要素
     */
    function ensureCoverFrontShade() {
      if (!coverFrontSlot) return null;
      if (!coverFrontShade) {
        coverFrontShade = el("div", "cover-front-shade");
        coverFrontShade.setAttribute("aria-hidden", "true");
      }
      if (coverFrontShade.parentNode !== coverFrontSlot) {
        coverFrontSlot.appendChild(coverFrontShade);
      }
      return coverFrontShade;
    }

    /**
     * 共有浮遊影 Canvas・光沢 Canvas を指定 CSS 寸法へリサイズ（変更時のみ）して初期化する。
     * モバイル単ページでは浮遊影 Canvas を 0.5x で描画し、ぼかし負荷と GPU メモリを大幅削減する。
     * @param {number} totalW キャンバス表示幅 (CSS px)
     * @param {number} totalH キャンバス表示高 (CSS px)
     * @returns {number} 影キャンバスの実効スケール
     */
    function prepareCurlCanvases(totalW, totalH) {
      const dpr = window.devicePixelRatio || 1;
      const shadowScale = Math.min(dpr, deps.isSingleMode() ? SHADOW_CANVAS_SCALE_MOBILE : SHADOW_CANVAS_SCALE);
      const lightScale = Math.min(dpr, LIGHT_CANVAS_SCALE);
      const reqShadowW = Math.max(1, Math.round(totalW * shadowScale));
      const reqShadowH = Math.max(1, Math.round(totalH * shadowScale));
      if (sharedShadowW !== reqShadowW || sharedShadowH !== reqShadowH) {
        sharedShadowCanvas.width = reqShadowW;
        sharedShadowCanvas.height = reqShadowH;
        sharedShadowW = reqShadowW;
        sharedShadowH = reqShadowH;
      }
      if (sharedShadowCtx) {
        sharedShadowCtx.setTransform(shadowScale, 0, 0, shadowScale, 0, 0);
        sharedShadowCtx.clearRect(0, 0, totalW, totalH);
      }

      const reqLightW = Math.max(1, Math.round(totalW * lightScale));
      const reqLightH = Math.max(1, Math.round(totalH * lightScale));
      if (sharedLightW !== reqLightW || sharedLightH !== reqLightH) {
        sharedLightCanvas.width = reqLightW;
        sharedLightCanvas.height = reqLightH;
        sharedLightW = reqLightW;
        sharedLightH = reqLightH;
      }
      if (sharedLightCtx) {
        sharedLightCtx.setTransform(lightScale, 0, 0, lightScale, 0, 0);
        sharedLightCtx.clearRect(0, 0, totalW, totalH);
      }
      return shadowScale;
    }

    /**
     * カール層内の常駐 4 スロットが接続済みであることを保証する。
     */
    function ensureCurlStageMounted() {
      if (
        persistentKeepSlot.parentNode !== curlLayer ||
        sharedShadowCanvas.parentNode !== curlLayer ||
        persistentFlap.parentNode !== curlLayer ||
        sharedLightCanvas.parentNode !== curlLayer
      ) {
        curlLayer.replaceChildren(persistentKeepSlot, sharedShadowCanvas, persistentFlap, sharedLightCanvas);
      }
    }

    /**
     * 共有 Canvas を切り離さずにカール層を非表示化し、スロット内容と描画バッファを初期化する。
     */
    function clearCurlStage() {
      curlLayer.classList.remove("is-active");
      persistentKeepSlot.replaceChildren();
      persistentKeepSlot.style.visibility = "";
      persistentKeepSlot.style.width = "";
      persistentKeepSlot.style.left = "";
      setClipPath(persistentKeepSlot, "");
      persistentFlap.replaceChildren();
      persistentFlap.style.visibility = "";
      persistentFlap.style.opacity = "";
      persistentFlap.style.width = "";
      persistentFlap.style.height = "";
      persistentFlap.style.left = "";
      persistentFlap.style.transform = "";
      setClipPath(persistentFlap, "");
      if (sharedShadowCtx && sharedShadowW > 0 && sharedShadowH > 0) {
        sharedShadowCtx.save();
        sharedShadowCtx.setTransform(1, 0, 0, 1, 0, 0);
        sharedShadowCtx.clearRect(0, 0, sharedShadowW, sharedShadowH);
        sharedShadowCtx.restore();
      }
      if (sharedLightCtx && sharedLightW > 0 && sharedLightH > 0) {
        sharedLightCtx.save();
        sharedLightCtx.setTransform(1, 0, 0, 1, 0, 0);
        sharedLightCtx.clearRect(0, 0, sharedLightW, sharedLightH);
        sharedLightCtx.restore();
      }
    }

    /**
     * 全アニメーション完了後に保留中のビューポート同期などを通知する。
     */
    function notifyAnimationEnd() {
      if (typeof deps.onAnimationEnd === "function" && !isAnimating()) {
        deps.onAnimationEnd();
      }
    }

    /**
     * rAF 中の片側小口・下端小口・下敷き羊皮紙を `contain: layout style paint` リーフ要素へ直接反映する。
     * `scaleX` 歪み・背表紙越境 (`translate3d` の負移動)・開始フレーム跳変を完全に排除しつつ、
     * `--deckle-x` / `--deckle-b` は `@property (inherits: false)` で該当 1 頁のみ更新する。
     * @param {"left"|"right"} side 更新対象側
     * @param {number} visPx 現在のスケール済み小口幅 (px)
     * @param {number} botPx 現在の下端小口高 (px)
     * @param {HTMLElement|null} livePage 同時更新するライブ頁 DOM
     */
    function applySideStackDirect(side, visPx, botPx, livePage) {
      hasDirectSideStack = true;
      const foreEl = side === "left" ? foreStackLeft : foreStackRight;
      const botEl = side === "left" ? bottomEdgeLeft : bottomEdgeRight;
      const underEl = side === "left" ? underSheetLeft : underSheetRight;
      const visStr = visPx.toFixed(2) + "px";
      const botStr = botPx.toFixed(2) + "px";
      const miterStr = Math.max(0, visPx - 0.5).toFixed(2) + "px";

      if (foreEl) {
        foreEl.style.width = visStr;
        setClipPath(
          foreEl,
          side === "left"
            ? "polygon(0 0, 100% 0, 100% calc(100% - " + botStr + "), 0 100%)"
            : "polygon(0 0, 100% 0, 100% 100%, 0 calc(100% - " + botStr + "))"
        );
      }
      if (botEl) {
        botEl.style.height = botStr;
        setClipPath(
          botEl,
          side === "left"
            ? "polygon(" + miterStr + " 0, 100% 0, 100% 100%, 0 100%)"
            : "polygon(0 0, calc(100% - " + miterStr + ") 0, 100% 100%, 0 100%)"
        );
      }
      if (underEl) {
        if (side === "left") {
          underEl.style.left = visStr;
          underEl.style.width = "calc(50% - " + visStr + ")";
        } else {
          // 右側下敷きは left:50% を絶対に動かさず、背表紙側への羊皮紙はみ出しを構造的に防ぐ
          underEl.style.width = "calc(50% - " + visStr + ")";
        }
        underEl.style.bottom = botStr;
      }
      // モバイル単ページでは小口変位がサブピクセル未満のため、ライブ頁の 50 頂点 clip-path 再ラスタライズを抑止する
      if (!deps.isSingleMode() && livePage && !livePage.classList.contains("page-endpaper")) {
        livePage.style.setProperty("--deckle-x", visStr);
        livePage.style.setProperty("--deckle-b", botStr);
      }
    }

    /**
     * `applySideStackDirect` で付与したリーフ要素のインラインスタイルを消去して CSS 変数へ戻す。
     */
    function clearSideStackDirect() {
      if (!hasDirectSideStack) return;
      hasDirectSideStack = false;
      if (foreStackLeft) {
        foreStackLeft.style.width = "";
        setClipPath(foreStackLeft, "");
        foreStackLeft.style.transform = "";
        foreStackLeft.style.transformOrigin = "";
      }
      if (foreStackRight) {
        foreStackRight.style.top = "";
        foreStackRight.style.bottom = "";
        foreStackRight.style.width = "";
        foreStackRight.style.borderRadius = "";
        setClipPath(foreStackRight, "");
        foreStackRight.style.transform = "";
        foreStackRight.style.transformOrigin = "";
      }
      if (bottomEdgeLeft) {
        bottomEdgeLeft.style.height = "";
        setClipPath(bottomEdgeLeft, "");
        bottomEdgeLeft.style.transform = "";
        bottomEdgeLeft.style.transformOrigin = "";
      }
      if (bottomEdgeRight) {
        bottomEdgeRight.style.height = "";
        setClipPath(bottomEdgeRight, "");
        bottomEdgeRight.style.transform = "";
        bottomEdgeRight.style.transformOrigin = "";
      }
      if (underSheetLeft) {
        underSheetLeft.style.left = "";
        underSheetLeft.style.width = "";
        underSheetLeft.style.bottom = "";
        underSheetLeft.style.transform = "";
        underSheetLeft.style.willChange = "";
      }
      if (underSheetRight) {
        underSheetRight.style.width = "";
        underSheetRight.style.bottom = "";
        underSheetRight.style.transform = "";
        underSheetRight.style.willChange = "";
      }
      for (let i = 0; i < spreadEl.children.length; i += 1) {
        spreadEl.children[i].style.removeProperty("--deckle-x");
        spreadEl.children[i].style.removeProperty("--deckle-b");
      }
    }

    /**
     * 専用 rAF ハードカバー開閉で設定したインラインスタイルをすべて消去して CSS 既定へ戻す。
     */
    function clearDoorInlineStyles() {
      doorFrameState = null;
      clearSideStackDirect();
      bookRig.style.transform = "";
      if (stageEl) stageEl.classList.remove("is-cover-anim");
      if (boardLeft) boardLeft.style.opacity = "";
      if (foreRightClosedShade) foreRightClosedShade.style.opacity = "";
      if (coverFrontSlot) {
        coverFrontSlot.style.opacity = "";
        coverFrontSlot.style.visibility = "";
        coverFrontSlot.style.zIndex = "";
        coverFrontSlot.style.transform = "";
        coverFrontSlot.style.boxShadow = "";
      }
      if (coverFrontShade) coverFrontShade.style.opacity = "0";
      coverBackSlot.classList.remove("is-endpaper-back");
      coverBackSlot.style.opacity = "";
      coverBackSlot.style.visibility = "";
      coverBackSlot.style.zIndex = "";
      coverBackSlot.style.transform = "";
      coverBackSlot.style.removeProperty("--door-back-stack");
      coverBackSlot.style.removeProperty("--door-back-bot-h");
      if (coverBackShade) coverBackShade.style.opacity = "0";
      if (coverBackSpineCap) {
        coverBackSpineCap.style.opacity = "0";
        coverBackSpineCap = null;
      }
      if (coverEdgeStrip) {
        coverEdgeStrip.style.visibility = "";
        coverEdgeStrip.style.opacity = "";
        coverEdgeStrip.style.transform = "";
      }
      if (spineOpenCap) spineOpenCap.style.opacity = "";
      if (spineClosedBarrel) spineClosedBarrel.style.opacity = "";
      if (foreStackRight) {
        foreStackRight.style.top = "";
        foreStackRight.style.bottom = "";
        foreStackRight.style.borderRadius = "";
        foreStackRight.style.transform = "";
        foreStackRight.style.transformOrigin = "";
      }
      for (let i = 0; i < fanRightSteps.length; i += 1) {
        fanRightSteps[i].style.opacity = "";
      }
      if (bottomEdgeRight) bottomEdgeRight.style.opacity = "";
      if (coverCastShadow) {
        coverCastShadow.style.opacity = "";
        coverCastShadow.style.transform = "";
      }
    }

    /**
     * 表紙裏面の左ページへ重ねる累積小口・下端小口ノード群を生成する。
     * @param {{ left: number, bottomLeft: number }} stackM 左ページ束メトリクス
     * @returns {HTMLElement[]} 生成した小口ノード配列（厚み 0 の場合は空）
     */
    function buildCoverBackStackNodes(stackM) {
      const nodes = [];
      if (stackM.left > 0) {
        const fore = el("div", "cover-back-fore-left");
        fore.setAttribute("aria-hidden", "true");
        fore.appendChild(el("div", "fan-step fan-l3"));
        fore.appendChild(el("div", "fan-step fan-l2"));
        fore.appendChild(el("div", "fan-step fan-l1"));
        nodes.push(fore);
      }
      if (stackM.bottomLeft > 0) {
        const bot = el("div", "cover-back-bot-left");
        bot.setAttribute("aria-hidden", "true");
        nodes.push(bot);
      }
      return nodes;
    }

    /**
     * 現在のレイアウト寸法からハードカバー開閉 rAF 用の投影パラメータを計測・キャッシュする。
     * `bookRig` は一切 `scale()` せず純粋 2D `translateX()` のみで駆動し、テキスト AA 切替閃光を根絶する。
     * @returns {Object} 投影・余白・平行移動メトリクス
     */
    function measureDoorMetrics() {
      if (cachedDoorMetrics !== null) return cachedDoorMetrics;
      const rootCs = window.getComputedStyle(document.documentElement);
      // bookRig はスケールしないため getBoundingClientRect() で正確な小数 CSS 幅を直接取得できる
      const rect = bookRig.getBoundingClientRect();
      const rigW = Math.max(200, rect.width || bookRig.offsetWidth || 1000);
      const rigH = Math.max(200, rect.height || bookRig.offsetHeight || 680);
      const isSingle = deps.isSingleMode();
      const doorInset = readCssPx(rootCs, "--door-inset", 28);
      const slabDepth = readCssPx(rootCs, "--cover-slab-depth", 13);
      const spineClosedShift = readCssPx(rootCs, "--spine-closed-shift", 36);
      const padTop = readCssPx(rootCs, "--board-pad-top", 14);
      const rimBot = readCssPx(rootCs, "--paper-rim-bot", 10);
      const paperRimX = readCssPx(rootCs, "--paper-rim-x", 10);
      const stackScale = readCssPx(rootCs, "--stack-scale", 1);
      cachedStackScale = stackScale;
      cachedPaperRimX = paperRimX;

      const backW = Math.max(1, rigW * 0.5);
      const frontW = Math.max(1, backW - doorInset);
      // 90deg 時の遠近拡大を自然かつ端正に抑え、bookRig 無拡縮でも上下クリップや極端な突起を排除
      const perspPx = Math.max(8200, backW * 16);
      const closedShiftPx = -rigW * 0.25 + spineClosedShift * 0.5;
      const openShiftPx = isSingle ? -rigW * 0.25 : 0;

      cachedDoorMetrics = {
        rigW: rigW,
        rigH: rigH,
        isSingle: isSingle,
        frontW: frontW,
        backW: backW,
        slabDepth: slabDepth,
        padTop: padTop,
        rimBot: rimBot,
        closedPadTop: Math.min(8, padTop),
        closedPadBot: Math.min(8, rimBot),
        stackScale: stackScale,
        closedShiftPx: closedShiftPx,
        openShiftPx: openShiftPx,
        perspPx: perspPx,
      };
      return cachedDoorMetrics;
    }

    /**
     * 進行度 `u` (0=完全閉, 1=完全開) に対する表紙・裏面・厚み側面・背表紙・左右小口・影を一括更新する。
     * 純粋 `translateX`・無幅変更背表紙クロスフェード・90° C1 連続エッジにより、
     * デスクトップ・タブレット・スマホのすべてで閃光・レイアウト停止・90° 跳変を完全に排除する。
     * @param {number} u 正規開度 (0..1)
     * @param {Object} m `measureDoorMetrics()` の戻り値
     * @param {{ openM: { left: number, right: number, bottomLeft: number, bottomRight: number }, closedRight: number, rightPage: HTMLElement|null }} [doorStack] 同期対象のページ束メトリクス
     */
    function applyDoorFrame(u, m, doorStack) {
      if (!doorFrameState) {
        doorFrameState = {
          faceHalf: -1,
          lastOpenMix: -1,
          lastFrontShadowA: -1,
          lastEdgeVis: -1,
          lastCastHidden: false,
        };
      }
      const ds = doorFrameState;
      const clamped = Math.max(0, Math.min(1, u));
      const theta = clamped * Math.PI;
      const sinT = Math.sin(theta);

      // 1. ブックリグ水平センタリング（純粋 2D translateX のみ・scale ゼロで ClearType 閃光を完全排除）
      if (clamped <= 1e-4) {
        bookRig.style.transform = "translateX(calc(-25% + var(--spine-closed-shift) * 0.5))";
      } else if (clamped >= 1 - 1e-4) {
        bookRig.style.transform = m.isSingle ? "translateX(-25%)" : "translateX(0)";
      } else {
        const rigX = m.closedShiftPx + (m.openShiftPx - m.closedShiftPx) * clamped;
        bookRig.style.transform = "translateX(" + rigX.toFixed(3) + "px)";
      }

      // 2. 背表紙クロスフェード（幅変更ゼロ・ヘッドバンド／テールバンドも .spine-open-cap と表紙裏左半分へ完全連動）
      const barrelOp = 1 - smoothstep(0.06, 0.44, clamped);
      const capOp = smoothstep(0.56, 0.94, clamped);
      const capOpStr = capOp.toFixed(4);
      if (spineClosedBarrel) spineClosedBarrel.style.opacity = barrelOp.toFixed(4);
      if (spineOpenCap) spineOpenCap.style.opacity = capOpStr;
      if (coverBackSpineCap) coverBackSpineCap.style.opacity = capOpStr;

      // 3. 左ボード接地影は表紙裏面がほぼ水平に着地する直前 (u=0.84..0.99) のみ出現させ、浮遊黒枠を防止
      if (boardLeft) {
        boardLeft.style.opacity = smoothstep(0.84, 0.99, clamped).toFixed(4);
      }

      // 4. 右小口の厚み・天地・影を u=0.06..0.48 のみ直接補間（陰影オーバーレイで跳変ゼロ）
      const openMix = smoothstep(0.06, 0.48, clamped);
      if (Math.abs(openMix - ds.lastOpenMix) >= 0.0015 || (openMix === 0 && ds.lastOpenMix !== 0) || (openMix === 1 && ds.lastOpenMix !== 1)) {
        ds.lastOpenMix = openMix;
        const closedMix = 1 - openMix;
        if (doorStack) {
          const curRight = doorStack.closedRight + (doorStack.openM.right - doorStack.closedRight) * openMix;
          const curBotRight = doorStack.openM.bottomRight * openMix;
          applySideStackDirect("right", curRight * m.stackScale, curBotRight, doorStack.rightPage || null);
        }
        if (foreStackRight) {
          const topPx = m.closedPadTop + (m.padTop - m.closedPadTop) * openMix;
          const botPx = m.closedPadBot + (m.rimBot - m.closedPadBot) * openMix;
          const radPx = 3 - openMix;
          foreStackRight.style.top = topPx.toFixed(2) + "px";
          foreStackRight.style.bottom = botPx.toFixed(2) + "px";
          foreStackRight.style.borderRadius = "0 " + radPx.toFixed(2) + "px " + radPx.toFixed(2) + "px 0";
        }
        if (foreRightClosedShade) {
          foreRightClosedShade.style.opacity = closedMix.toFixed(4);
        }
        const openMixStr = openMix.toFixed(4);
        for (let i = 0; i < fanRightSteps.length; i += 1) {
          fanRightSteps[i].style.opacity = openMixStr;
        }
        if (bottomEdgeRight) {
          bottomEdgeRight.style.opacity = openMixStr;
        }
      }

      // 5. 右ページ上の連動キャストシャドウ（0..90deg 区間のみ）
      if (coverCastShadow) {
        if (clamped < 0.5) {
          ds.lastCastHidden = false;
          const cosS = Math.max(0, Math.cos(theta));
          coverCastShadow.style.opacity = (0.62 * Math.pow(cosS, 0.72)).toFixed(4);
          coverCastShadow.style.transform = "scaleX(" + (0.08 + 0.9 * cosS).toFixed(4) + ")";
        } else if (!ds.lastCastHidden) {
          ds.lastCastHidden = true;
          coverCastShadow.style.opacity = "0";
          coverCastShadow.style.transform = "scaleX(0.08)";
        }
      }

      // 6. 表紙前面 / 裏面の明示切替＋90deg C1 連続 GPU 厚みエッジ
      const P = m.perspPx;
      const edgeScaleX = Math.pow(sinT, 0.85);
      const edgeW = m.slabDepth * edgeScaleX;
      // 90deg 近傍 (u=0.40..0.60) で frontW→backW を滑らか補間し、90deg 跨ぎの縦横跳変を 0.00px 化
      const effW = m.frontW + (m.backW - m.frontW) * smoothstep(0.4, 0.6, clamped);
      const psEdge = P / Math.max(1, P - effW * sinT);
      const edgeSy = 1 + (psEdge - 1) * 0.72;
      const faceHalf = theta < Math.PI * 0.5 ? 0 : 1;
      const faceChanged = faceHalf !== ds.faceHalf;
      if (faceChanged) ds.faceHalf = faceHalf;

      if (faceHalf === 0) {
        const cosT = Math.max(0, Math.cos(theta));
        const deg = -(theta * 180) / Math.PI;
        if (coverFrontSlot) {
          if (faceChanged) {
            coverFrontSlot.style.visibility = "visible";
            coverFrontSlot.style.opacity = "1";
            coverFrontSlot.style.zIndex = "2";
          }
          coverFrontSlot.style.transform =
            "perspective(" + P.toFixed(0) + "px) rotateY(" + (theta < 1e-4 ? "0" : deg.toFixed(3)) + "deg) translateZ(0)";
          if (coverFrontShade) {
            coverFrontShade.style.opacity = (0.42 * Math.pow(sinT, 1.15)).toFixed(4);
          }
          const rawShadowA = 1 - smoothstep(0.0, 0.24, clamped);
          const shadowA = m.isSingle ? Math.round(rawShadowA * 4) / 4 : rawShadowA;
          if (Math.abs(shadowA - ds.lastFrontShadowA) >= 0.01 || (shadowA === 0 && ds.lastFrontShadowA !== 0)) {
            ds.lastFrontShadowA = shadowA;
            coverFrontSlot.style.boxShadow = buildCoverFrontShadow(shadowA);
          }
        }
        if (faceChanged) {
          coverBackSlot.style.visibility = "visible";
          coverBackSlot.style.opacity = "0";
          coverBackSlot.style.zIndex = "1";
          coverBackSlot.style.transform = "perspective(" + P.toFixed(0) + "px) rotateY(89.5deg) translateZ(0)";
          if (coverBackShade) coverBackShade.style.opacity = "0.34";
        }

        if (coverEdgeStrip) {
          const stripOp = smoothstep(0.015, 0.08, clamped);
          if (edgeW > 0.35 && stripOp > 0.005) {
            const xOut = effW * cosT * psEdge;
            const centerBlend = 1 - smoothstep(0.0, 0.14, cosT);
            // 90deg (centerBlend=1) で厳密に -0.5 * edgeW へ収束させ、表裏切替時の 1px ズレをゼロ化
            const stripX = xOut - 0.5 * (1 - centerBlend) - edgeW * 0.5 * centerBlend;
            if (ds.lastEdgeVis !== 1) {
              ds.lastEdgeVis = 1;
              coverEdgeStrip.style.visibility = "visible";
            }
            coverEdgeStrip.style.opacity = stripOp.toFixed(4);
            coverEdgeStrip.style.transform =
              "translate3d(" + stripX.toFixed(2) + "px, 0, 0) scaleX(" + Math.max(0.001, edgeScaleX).toFixed(4) + ") scaleY(" + edgeSy.toFixed(5) + ")";
          } else if (ds.lastEdgeVis !== 0) {
            ds.lastEdgeVis = 0;
            coverEdgeStrip.style.visibility = "hidden";
            coverEdgeStrip.style.opacity = "0";
          }
        }
      } else {
        const phi = Math.max(0, Math.PI - theta);
        const cosP = Math.max(0, Math.cos(phi));
        const sinP = Math.sin(phi);
        const degBack = (phi * 180) / Math.PI;
        if (faceChanged) {
          if (coverFrontSlot) {
            coverFrontSlot.style.visibility = "visible";
            coverFrontSlot.style.opacity = "0";
            coverFrontSlot.style.zIndex = "1";
            coverFrontSlot.style.transform = "perspective(" + P.toFixed(0) + "px) rotateY(-89.5deg) translateZ(0)";
            if (coverFrontShade) coverFrontShade.style.opacity = "0.42";
            if (ds.lastFrontShadowA !== 0) {
              ds.lastFrontShadowA = 0;
              coverFrontSlot.style.boxShadow = buildCoverFrontShadow(0);
            }
          }
          coverBackSlot.style.visibility = "visible";
          coverBackSlot.style.opacity = "1";
          coverBackSlot.style.zIndex = "2";
        }
        coverBackSlot.style.transform =
          "perspective(" + P.toFixed(0) + "px) rotateY(" + (phi < 1e-4 ? "0" : degBack.toFixed(3)) + "deg) translateZ(0)";
        if (coverBackShade) {
          coverBackShade.style.opacity = (0.34 * Math.pow(sinP, 1.1)).toFixed(4);
        }

        if (coverEdgeStrip) {
          const stripOp = 1 - smoothstep(0.92, 0.985, clamped);
          if (edgeW > 0.35 && stripOp > 0.005) {
            const xOut = -effW * cosP * psEdge;
            const centerBlend = 1 - smoothstep(0.0, 0.14, cosP);
            const stripX = xOut - edgeW + 0.5 * (1 - centerBlend) + edgeW * 0.5 * centerBlend;
            if (ds.lastEdgeVis !== 1) {
              ds.lastEdgeVis = 1;
              coverEdgeStrip.style.visibility = "visible";
            }
            coverEdgeStrip.style.opacity = stripOp.toFixed(4);
            coverEdgeStrip.style.transform =
              "translate3d(" + stripX.toFixed(2) + "px, 0, 0) scaleX(" + Math.max(0.001, edgeScaleX).toFixed(4) + ") scaleY(" + edgeSy.toFixed(5) + ")";
          } else if (ds.lastEdgeVis !== 0) {
            ds.lastEdgeVis = 0;
            coverEdgeStrip.style.visibility = "hidden";
            coverEdgeStrip.style.opacity = "0";
          }
        }
      }
    }

    /**
     * 表紙裏スロットへ `.board-left` と完全同一のベベル・左頁（または見返し）・左小口・綴じ谷・陰影を組み立てる。
     * @param {HTMLElement} leftNode 表紙裏へ載せる左頁 DOM（または `.page-endpaper`）
     * @param {{ left: number, bottomLeft: number }} stackM 左頁束メトリクス
     * @param {boolean} isEndpaper 見返しペーストダウンなら true
     */
    function mountCoverBackContents(leftNode, stackM, isEndpaper) {
      const backBevel = el("div", "cover-back-bevel");
      backBevel.setAttribute("aria-hidden", "true");
      coverBackSpineCap = el("div", "cover-back-spine-cap");
      coverBackSpineCap.setAttribute("aria-hidden", "true");
      const backCrease = el("div", "cover-back-crease");
      backCrease.setAttribute("aria-hidden", "true");
      coverBackShade = el("div", "cover-back-shade");
      coverBackShade.setAttribute("aria-hidden", "true");
      const backStackNodes = buildCoverBackStackNodes(stackM);
      coverBackSlot.classList.toggle("is-endpaper-back", Boolean(isEndpaper));
      coverBackSlot.style.setProperty("--door-back-stack", stackM.left + "px");
      coverBackSlot.style.setProperty("--door-back-bot-h", stackM.bottomLeft + "px");
      coverBackSlot.replaceChildren.apply(
        coverBackSlot,
        [backBevel, coverBackSpineCap, leftNode].concat(backStackNodes, [backCrease, coverBackShade])
      );
    }

    /**
     * 進行中の指先ドラッグ慣性・追従描画 rAF をすべて停止する。
     */
    function clearDragRaf() {
      if (dragRafId !== null) {
        window.cancelAnimationFrame(dragRafId);
        dragRafId = null;
      }
      if (dragMoveRafId !== null) {
        window.cancelAnimationFrame(dragMoveRafId);
        dragMoveRafId = null;
      }
    }

    /**
     * 進行中の角ホバープレビューを安全に終了し、元ページの実 DOM を `#spread` へ復元する。
     */
    function teardownCornerHover() {
      if (hoverReenterTimer !== null) {
        window.clearTimeout(hoverReenterTimer);
        hoverReenterTimer = null;
      }
      if (hoverRafId !== null) {
        window.cancelAnimationFrame(hoverRafId);
        hoverRafId = null;
      }
      if (!hoverSession) return;
      const s = hoverSession;
      hoverSession = null;
      const scrollEl = s.oldPageNode.querySelector(".page-scroll");
      const savedScroll = scrollEl ? scrollEl.scrollTop : 0;
      s.oldPageNode.style.width = "";
      s.oldPageNode.style.height = "";
      s.oldPageNode.style.removeProperty("--deckle-x");
      s.oldPageNode.style.removeProperty("--deckle-b");
      if (s.underNewPage && s.underNewPage.parentNode === spreadEl) {
        spreadEl.replaceChild(s.oldPageNode, s.underNewPage);
        if (savedScroll > 0) {
          const restoredScroll = s.oldPageNode.querySelector(".page-scroll");
          if (restoredScroll) restoredScroll.scrollTop = savedScroll;
        }
      }
      clearCurlStage();
      bookRig.classList.remove("is-corner-peeling");
    }

    /**
     * 進行中のカール・3D 表紙開閉・指先ドラッグアニメーションを即時終了してクリアする。
     * 途中割り込み時は確定先（または未確定ドラッグ時は元位置）の DOM と小口厚みを整合復元する。
     */
    function cancelCurl() {
      teardownCornerHover();
      clearDragRaf();
      if (coverDoorRafId !== null) {
        window.cancelAnimationFrame(coverDoorRafId);
        coverDoorRafId = null;
      }
      if (curlRafId !== null) {
        window.cancelAnimationFrame(curlRafId);
        curlRafId = null;
      }
      const interruptedDrag = dragSession;
      dragSession = null;
      const interruptedPos = activeCurlTargetPos;
      const interruptedDoorPos = activeDoorTargetPos;
      activeCurlTargetPos = null;
      activeDoorTargetPos = null;

      clearDoorInlineStyles();
      bookRig.classList.remove("is-opening", "is-open-handoff", "is-closing", "is-closing-prep", "is-curling", "is-corner-peeling");
      coverBackSlot.replaceChildren();
      clearCurlStage();

      if (interruptedDrag) {
        if (interruptedDrag.kind === "page" && interruptedDrag.curlSession) {
          const cs = interruptedDrag.curlSession;
          cs.oldPageNode.style.width = "";
          cs.oldPageNode.style.height = "";
          cs.oldPageNode.style.removeProperty("--deckle-x");
          cs.oldPageNode.style.removeProperty("--deckle-b");
          cs.flapBackNode.style.width = "";
          cs.flapBackNode.style.height = "";
          cs.flapBackNode.style.removeProperty("--deckle-x");
          cs.flapBackNode.style.removeProperty("--deckle-b");
          if (!interruptedDrag.committed && cs.underNewPage && cs.underNewPage.parentNode === spreadEl) {
            spreadEl.replaceChild(cs.oldPageNode, cs.underNewPage);
            if (interruptedDrag.savedScrollTop > 0) {
              const restoredScroll = cs.oldPageNode.querySelector(".page-scroll");
              if (restoredScroll) restoredScroll.scrollTop = interruptedDrag.savedScrollTop;
            }
            deps.syncStack(interruptedDrag.fromPos, { mode: "sync", snap: true });
            return;
          }
        }
        const restorePos = interruptedDrag.committed ? interruptedDrag.targetPos : interruptedDrag.fromPos;
        deps.mountSpread(restorePos);
        deps.syncStack(restorePos, { mode: "sync", snap: true });
        return;
      }

      if (interruptedPos !== null) {
        deps.mountSpread(interruptedPos);
        deps.syncStack(interruptedPos, { mode: "sync", snap: true });
      } else if (interruptedDoorPos !== null) {
        deps.mountSpread(interruptedDoorPos);
        deps.syncStack(interruptedDoorPos, { mode: "sync", snap: true });
      } else {
        coverDoor.classList.toggle("is-door-hidden", deps.getCurrentPos() > 0);
      }
    }

    /**
     * カール・3D ハードカバー開閉・ドラッグが進行中か返す。
     * @returns {boolean} アニメーション中なら true
     */
    function isAnimating() {
      return (
        dragSession !== null ||
        dragRafId !== null ||
        activeCurlTargetPos !== null ||
        activeDoorTargetPos !== null ||
        coverDoorRafId !== null ||
        curlRafId !== null
      );
    }

    /**
     * 閉じたハードカバーを専用 rAF 蝶番アニメーションで開く（全幅共通・Z 干渉／閃光／蒸発ゼロ）。
     * @param {number} targetPos 開いた後の正規位置 (1..N)
     * @param {boolean} shouldHash URL ハッシュを更新するか
     */
    function openFromCover(targetPos, shouldHash) {
      // 強制同期レイアウトを防ぐため、すべての DOM 書込より先にキャッシュ寸法を計測する
      const metrics = measureDoorMetrics();
      deps.ensureCoverFront();
      ensureCoverFrontShade();
      const targetM = deps.computeStackMetrics(targetPos);
      const closedM = deps.computeStackMetrics(0);

      // 左右頁ペアを 1 度だけ構築し、左頁（単ページ p.01 時は見返し）を表紙裏へ載せて着地時にそのまま移設
      const pair = deps.makeSpreadPair(targetPos);
      const sharedLeftPage = pair.left;
      const liveRight = pair.right;
      const doorStack = { openM: targetM, closedRight: closedM.right, rightPage: liveRight };

      // モバイル単ページでは rAF 中の liveRight 50 頂点 clip-path 再計算を抑止する代わりに、表紙裏で隠れている初期フレームに目標小口を 1 度だけ事前反映し着地跳びをゼロ化
      if (metrics.isSingle && liveRight && !liveRight.classList.contains("page-endpaper")) {
        hasDirectSideStack = true;
        liveRight.style.setProperty("--deckle-x", (targetM.right * metrics.stackScale).toFixed(2) + "px");
        liveRight.style.setProperty("--deckle-b", targetM.bottomRight.toFixed(2) + "px");
      }

      mountCoverBackContents(sharedLeftPage, targetM, pair.leftIsEndpaper);
      spreadEl.replaceChildren(liveRight);
      coverDoor.classList.remove("is-door-hidden");

      if (stageEl) stageEl.classList.add("is-cover-anim");
      bookRig.classList.add("is-opening");
      bookRig.classList.remove("is-closed");
      // 左小口変数は裏で目標値へ揃えておき、着地ハンドオフ時に 0px 差で引き継ぐ
      if (paperZone) {
        paperZone.style.setProperty("--stack-left", targetM.left + "px");
        paperZone.style.setProperty("--bottom-left-h", targetM.bottomLeft + "px");
      }
      // フレーム 0 を静止閉状態と 0.00px 一致させ、裏面ページも透明状態で GPU へ事前アップロード
      doorFrameState = null;
      applyDoorFrame(0, metrics, doorStack);

      activeDoorTargetPos = targetPos;
      deps.setCurrentPos(targetPos);
      deps.syncChrome({ stackMode: "keep" });
      if (shouldHash) deps.syncHash(deps.getCurrentPos());

      let startTime = null;
      function stepOpen(now) {
        if (startTime === null) startTime = now;
        const raw = Math.max(0, Math.min(1, (now - startTime) / COVER_ANIM_MS));
        const u = easeHardcover(raw);
        applyDoorFrame(u, metrics, doorStack);

        if (raw < 1) {
          coverDoorRafId = window.requestAnimationFrame(stepOpen);
          return;
        }

        // 同一ペイントフレーム内で左頁実 DOM を表紙裏から `#spread` へ直接移設し、無閃光・ゼロ強制レイアウトで確定
        applyDoorFrame(1, metrics, doorStack);
        coverDoorRafId = null;
        activeDoorTargetPos = null;
        if (liveRight.parentNode === spreadEl) {
          spreadEl.insertBefore(sharedLeftPage, liveRight);
        } else {
          deps.mountSpread(targetPos);
        }
        deps.commitStack(targetPos, true);
        clearDoorInlineStyles();
        bookRig.classList.remove("is-opening", "is-open-handoff");
        coverDoor.classList.add("is-door-hidden");
        coverBackSlot.replaceChildren();
        notifyAnimationEnd();
      }

      coverDoorRafId = window.requestAnimationFrame(stepOpen);
    }

    /**
     * 開いた見開きからハードカバーを専用 rAF 蝶番アニメーションで閉じる（全幅共通・ライブ左頁＋累積左右小口を滑らか収束）。
     * @param {boolean} shouldHash URL ハッシュを更新するか
     */
    function closeToCover(shouldHash) {
      // 強制同期レイアウトを防ぐため、DOM 書込前にスクロール位置と寸法を読み取る
      const leftChild = spreadEl.children[0];
      const rightChild = spreadEl.children[1] || null;
      if (!leftChild) {
        deps.ensureCoverFront();
        deps.setCurrentPos(0);
        deps.mountSpread(0);
        deps.syncChrome();
        if (shouldHash) deps.syncHash(0);
        return;
      }

      const leftScroll = leftChild.querySelector(".page-scroll");
      const savedLeftScroll = leftScroll ? leftScroll.scrollTop : 0;
      const leftIsEndpaper = leftChild.classList.contains("page-endpaper");
      const metrics = measureDoorMetrics();
      deps.ensureCoverFront();
      ensureCoverFrontShade();

      const prevPos = deps.getCurrentPos();
      const prevM = deps.computeStackMetrics(prevPos);
      const closedM = deps.computeStackMetrics(0);
      const doorStack = { openM: prevM, closedRight: closedM.right, rightPage: rightChild };

      // 描画済みの実 DOM 左ページ（または見返し）と累積左小口を表紙裏へ直接移設し、開始時の瞬間消失と再デコード閃光を排除
      mountCoverBackContents(leftChild, prevM, leftIsEndpaper);
      coverDoor.classList.remove("is-door-hidden");
      if (savedLeftScroll > 0 && leftScroll) leftScroll.scrollTop = savedLeftScroll;

      if (stageEl) stageEl.classList.add("is-cover-anim");
      bookRig.classList.add("is-closing", "is-closed");
      // フレーム 0 を静止開状態と 0.00px 一致させ、前表紙を透明状態で GPU へ事前ウォーム
      doorFrameState = null;
      applyDoorFrame(1, metrics, doorStack);

      activeDoorTargetPos = 0;
      deps.setCurrentPos(0);
      // 右小口の増厚・下端収束は applyDoorFrame が前表紙着地と同期して連続補間する
      deps.syncChrome({ stackMode: "keep" });
      if (shouldHash) deps.syncHash(0);

      let startTime = null;
      function stepClose(now) {
        if (startTime === null) startTime = now;
        const raw = Math.max(0, Math.min(1, (now - startTime) / COVER_ANIM_MS));
        const u = 1 - easeHardcover(raw);
        applyDoorFrame(u, metrics, doorStack);

        if (raw < 1) {
          coverDoorRafId = window.requestAnimationFrame(stepClose);
          return;
        }

        applyDoorFrame(0, metrics, doorStack);
        coverDoorRafId = null;
        activeDoorTargetPos = null;
        deps.commitStack(0, true);
        clearDoorInlineStyles();
        bookRig.classList.remove("is-closing");
        coverBackSlot.replaceChildren();
        spreadEl.replaceChildren();
        notifyAnimationEnd();
      }

      coverDoorRafId = window.requestAnimationFrame(stepClose);
    }

    /**
     * 見開きカール用 DOM レイヤーと幾何セッションを組み立てる（ホバー角めくり・本めくり・単ページドラッグ共通）。
     * @param {"next"|"prev"} dir 進行方向
     * @param {HTMLElement} oldPageNode めくられる元のページ（ライブ DOM）
     * @param {HTMLElement} flapBackNode 巻き上がった裏面に見せる次ページ
     * @param {HTMLElement|null} underNewPage ホバー・ドラッグキャンセル時に元へ戻す背面ページ参照
     * @param {number} prevPos めくり開始前の正規位置
     * @param {number} targetPos 完了後の正規位置
     * @param {number} [savedScrollTop] 元ページのスクロール位置 (px)
     * @returns {Object|null} カールセッション（幅不足時は null）
     */
    function buildCurlSession(dir, oldPageNode, flapBackNode, underNewPage, prevPos, targetPos, savedScrollTop) {
      const sz = getSpreadSize();
      if (!sz) return null;
      const totalW = sz.totalW;
      const totalH = sz.totalH;
      const W = sz.W;
      const H = sz.H;

      const prevM = deps.computeStackMetrics(prevPos);
      const targetM = deps.computeStackMetrics(targetPos);
      const stackScale = getStackScale();
      const sStart = (dir === "next" ? prevM.right : prevM.left) * stackScale;
      const bStart = dir === "next" ? prevM.bottomRight : prevM.bottomLeft;
      const sTarget = (dir === "next" ? targetM.left : targetM.right) * stackScale;
      const bTarget = dir === "next" ? targetM.bottomLeft : targetM.bottomRight;
      const uClear = computeTopCornerClearU(W, H, sStart, bStart);

      const isSingle = deps.isSingleMode();

      // 単ページ「前へ」めくりでは、画面左外で起きる初期空走を安全に詰めて即応性を高める
      let prevStartU = 0;
      if (isSingle && dir === "prev") {
        const paperRimX = cachedPaperRimX !== null ? cachedPaperRimX : 8;
        const singlePageW = W + paperRimX;
        const spineViewportX = Math.max(0, (window.innerWidth - singlePageW) * 0.5);
        const viewportLeftInSpread = W - spineViewportX;
        prevStartU = computeSinglePrevStartU(W, H, sStart, bStart, sTarget, bTarget, viewportLeftInSpread);
      }

      ensureCurlStageMounted();

      const keepSlot = persistentKeepSlot;
      keepSlot.style.visibility = "";
      keepSlot.style.width = W + "px";
      keepSlot.style.left = dir === "next" ? W + "px" : "0px";
      setClipPath(keepSlot, "none");
      const sStartStr = sStart.toFixed(2) + "px";
      const bStartStr = bStart.toFixed(2) + "px";
      const keepUnder = el("div", "curl-under " + (dir === "next" ? "curl-under-right" : "curl-under-left"));
      keepUnder.setAttribute("aria-hidden", "true");
      keepUnder.style.setProperty("--deckle-x", sStartStr);
      keepUnder.style.setProperty("--deckle-b", bStartStr);
      if (oldPageNode.classList.contains("page-endpaper")) keepUnder.style.display = "none";
      const keepCrease = el("div", "curl-crease " + (dir === "next" ? "curl-crease-right" : "curl-crease-left"));
      keepCrease.setAttribute("aria-hidden", "true");
      oldPageNode.style.width = W + "px";
      oldPageNode.style.height = H + "px";
      oldPageNode.style.setProperty("--deckle-x", sStartStr);
      oldPageNode.style.setProperty("--deckle-b", bStartStr);
      keepSlot.replaceChildren(keepUnder, oldPageNode, keepCrease);

      const flap = persistentFlap;
      flap.style.width = W + "px";
      flap.style.height = H + "px";
      flap.style.left = dir === "prev" ? W + "px" : "0px";
      // フレーム 0 では透明状態で GPU へ事前アップロードしておき、開始直後の未描画フラッシュを防ぐ
      flap.style.visibility = "visible";
      flap.style.opacity = "0";
      setClipPath(flap, "none");
      flap.style.transform = "matrix3d(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1)";
      const flapInitX = isSingle ? (dir === "prev" ? sTarget : Math.min(sStart, sTarget)) : sStart;
      const flapInitB = isSingle ? (dir === "prev" ? bTarget : Math.min(bStart, bTarget)) : bStart;
      const flapInitXStr = flapInitX.toFixed(2) + "px";
      const flapInitBStr = flapInitB.toFixed(2) + "px";
      const flapUnder = el("div", "curl-under " + (dir === "next" ? "curl-under-left" : "curl-under-right"));
      flapUnder.setAttribute("aria-hidden", "true");
      flapUnder.style.opacity = "0";
      flapUnder.style.setProperty("--deckle-x", flapInitXStr);
      flapUnder.style.setProperty("--deckle-b", flapInitBStr);
      if (flapBackNode.classList.contains("page-endpaper")) flapUnder.style.display = "none";
      const flapCrease = el("div", "curl-crease " + (dir === "next" ? "curl-crease-left" : "curl-crease-right"));
      flapCrease.setAttribute("aria-hidden", "true");
      flapBackNode.style.width = W + "px";
      flapBackNode.style.height = H + "px";
      flapBackNode.style.setProperty("--deckle-x", flapInitXStr);
      flapBackNode.style.setProperty("--deckle-b", flapInitBStr);
      flap.replaceChildren(flapUnder, flapBackNode, flapCrease);

      const shadowScale = prepareCurlCanvases(totalW, totalH);

      const liveLeftPage = spreadEl.children[0] || null;
      const liveRightPage = spreadEl.children[1] || null;
      // モバイル単ページでは rAF 中のライブ頁 clip-path 再計算を省く代わりに、keepSlot 下で完全遮蔽中の新頁へ目標小口を 1 度だけ事前適用して着地段差をゼロ化
      if (isSingle) {
        if (dir === "next" && liveRightPage && !liveRightPage.classList.contains("page-endpaper")) {
          hasDirectSideStack = true;
          liveRightPage.style.setProperty("--deckle-x", (targetM.right * stackScale).toFixed(2) + "px");
          liveRightPage.style.setProperty("--deckle-b", targetM.bottomRight.toFixed(2) + "px");
        } else if (dir === "prev" && liveLeftPage && !liveLeftPage.classList.contains("page-endpaper")) {
          hasDirectSideStack = true;
          liveLeftPage.style.setProperty("--deckle-x", (targetM.left * stackScale).toFixed(2) + "px");
          liveLeftPage.style.setProperty("--deckle-b", targetM.bottomLeft.toFixed(2) + "px");
        }
      }

      curlLayer.classList.add("is-active");
      if (savedScrollTop > 0) {
        const outScroll = oldPageNode.querySelector(".page-scroll");
        if (outScroll) outScroll.scrollTop = savedScrollTop;
      }

      return {
        dir: dir,
        isSingle: isSingle,
        oldPageNode: oldPageNode,
        flapBackNode: flapBackNode,
        underNewPage: underNewPage,
        liveLeftPage: liveLeftPage,
        liveRightPage: liveRightPage,
        prevPos: prevPos,
        targetPos: targetPos,
        prevM: prevM,
        targetM: targetM,
        stackScale: stackScale,
        totalW: totalW,
        totalH: totalH,
        W: W,
        H: H,
        shadowScale: shadowScale,
        sStart: sStart,
        bStart: bStart,
        sTarget: sTarget,
        bTarget: bTarget,
        uClear: uClear,
        prevStartU: prevStartU,
        lastFlapX: flapInitX,
        lastFlapB: flapInitB,
        lastStackLeft: prevM.left,
        lastStackRight: prevM.right,
        lastBotLeft: prevM.bottomLeft,
        lastBotRight: prevM.bottomRight,
        canvasCleared: true,
        keepSlot: keepSlot,
        flap: flap,
        flapUnder: flapUnder,
        shadowCtx: sharedShadowCtx,
        lightCtx: sharedLightCtx,
        u: 0,
      };
    }

    /**
     * 指定進行度 `u` (0..1) に従い、小口内縁の実ページ角へ厳密一致したカール幾何と陰影を描画する。
     * @param {Object} s `buildCurlSession()` が生成したセッション
     * @param {number} u 正規カール進捗 (0..1)
     * @param {number} raw 線形進捗 (0..1)
     * @param {boolean} isHover 角ホバープレビュー中なら true
     */
    function renderCurlFrame(s, u, raw, isHover) {
      const clampedU = Math.max(0, Math.min(1, u));
      const dir = s.dir;
      const W = s.W;
      const H = s.H;

      // 単ページ「前へ」の進捗 0 では完全に静止状態を維持し、開始フレームの 0px 一致を保証する
      if (s.prevStartU > 0 && clampedU <= 1e-4) {
        s.keepSlot.style.visibility = "";
        setClipPath(s.keepSlot, "none");
        s.flap.style.visibility = "visible";
        s.flap.style.opacity = "0";
        setClipPath(s.flap, "none");
        s.flap.style.transform = "matrix3d(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1)";
        s.flapUnder.style.opacity = "0";
        if (!s.canvasCleared) {
          if (s.shadowCtx) s.shadowCtx.clearRect(0, 0, s.totalW, s.totalH);
          if (s.lightCtx) s.lightCtx.clearRect(0, 0, s.totalW, s.totalH);
          s.canvasCleared = true;
        }
        s.u = 0;
        return;
      }

      const uEff = s.prevStartU > 0 ? s.prevStartU + (1 - s.prevStartU) * clampedU : clampedU;
      const alpha = CURL_MAX_ANGLE_RAD * Math.pow(1 - uEff, 1.25);

      // 実ページの可視角（小口・下端小口の内縁）を原点として折り目を走らせ、位置ズレと浮きはみ出しを根絶
      const xStart = dir === "next" ? 2 * W - s.sStart : s.sStart;
      const yStart = H - s.bStart;
      const ax = xStart + (W - xStart) * uEff;
      const ay = yStart + (H - yStart) * uEff;
      const nx = dir === "next" ? Math.cos(alpha) : -Math.cos(alpha);
      const ny = Math.sin(alpha);

      const keepRect =
        dir === "next"
          ? [[W, 0], [2 * W, 0], [2 * W, H], [W, H]]
          : [[0, 0], [W, 0], [W, H], [0, H]];

      // ホバー〜離陸直後は出発側の小口内縁へ一致させ、中盤で着地側の小口内縁 (sTarget, bTarget) へ連続移行する
      // モバイル単ページでは 50 頂点 clip-path の毎フレーム再計算を避けるため、開始時に確定した固定値を使用する
      const edgeRelax = isHover ? 0 : smoothstep(0.2, 0.72, uEff);
      const insetX = s.isSingle && dir === "prev" ? s.sTarget : s.sStart + (s.sTarget - s.sStart) * edgeRelax;
      const insetY = s.isSingle && dir === "prev" ? s.bTarget : s.bStart + (s.bTarget - s.bStart) * edgeRelax;
      if (!s.isSingle) {
        if (Math.abs(insetX - s.lastFlapX) >= 0.08) {
          s.lastFlapX = insetX;
          const xStr = insetX.toFixed(2) + "px";
          s.flapBackNode.style.setProperty("--deckle-x", xStr);
          s.flapUnder.style.setProperty("--deckle-x", xStr);
        }
        if (Math.abs(insetY - s.lastFlapB) >= 0.08) {
          s.lastFlapB = insetY;
          const bStr = insetY.toFixed(2) + "px";
          s.flapBackNode.style.setProperty("--deckle-b", bStr);
          s.flapUnder.style.setProperty("--deckle-b", bStr);
        }
      }
      const liftRect =
        dir === "next"
          ? [[W, 0], [2 * W - insetX, 0], [2 * W - insetX, H - insetY], [W, H - insetY]]
          : [[insetX, 0], [W, 0], [W, H - insetY], [insetX, H - insetY]];

      const keepSpread = clipPolygon(keepRect, ax, ay, nx, ny, false);
      const liftSpread = clipPolygon(liftRect, ax, ay, nx, ny, true);

      // 終端付近で極薄（幅 0.05px 未満）になった退化多角形を隠し、背表紙境界の 1px フリンジを防止
      let keepVisible = keepSpread.length >= 3;
      if (keepVisible) {
        let minX = keepSpread[0][0];
        let maxX = minX;
        for (let i = 1; i < keepSpread.length; i += 1) {
          const px = keepSpread[i][0];
          if (px < minX) minX = px;
          if (px > maxX) maxX = px;
        }
        if (maxX - minX < 0.05) keepVisible = false;
      }
      if (keepVisible) {
        const keepLocal = new Array(keepSpread.length);
        const offX = dir === "next" ? W : 0;
        for (let i = 0; i < keepSpread.length; i += 1) {
          keepLocal[i] = [keepSpread[i][0] - offX, keepSpread[i][1]];
        }
        s.keepSlot.style.visibility = "";
        setClipPath(s.keepSlot, toCssPolygon(keepLocal));
      } else {
        s.keepSlot.style.visibility = "hidden";
        setClipPath(s.keepSlot, "polygon(0px 0px, 0px 0px, 0px 0px)");
      }

      let flapVisible = liftSpread.length >= 3;
      if (flapVisible) {
        let fMinX = liftSpread[0][0];
        let fMaxX = fMinX;
        let fMinY = liftSpread[0][1];
        let fMaxY = fMinY;
        for (let i = 1; i < liftSpread.length; i += 1) {
          const px = liftSpread[i][0];
          const py = liftSpread[i][1];
          if (px < fMinX) fMinX = px;
          if (px > fMaxX) fMaxX = px;
          if (py < fMinY) fMinY = py;
          if (py > fMaxY) fMaxY = py;
        }
        if (fMaxX - fMinX < 0.25 || fMaxY - fMinY < 0.25) flapVisible = false;
      }
      if (flapVisible) {
        const flapLocal = new Array(liftSpread.length);
        const mirrorBase = dir === "next" ? 2 * W : W;
        for (let i = 0; i < liftSpread.length; i += 1) {
          flapLocal[i] = [mirrorBase - liftSpread[i][0], liftSpread[i][1]];
        }
        s.flap.style.visibility = "visible";
        s.flap.style.opacity = "1";
        setClipPath(s.flap, toCssPolygon(flapLocal));

        // 厳密な 2D 鏡映 × 裏面反転 = 純粋剛体回転＋平行移動 (det = +1) を matrix3d で GPU 層へ固定
        const a = 2 * nx * nx - 1;
        const b = 2 * nx * ny;
        const c = -2 * nx * ny;
        const d = 1 - 2 * ny * ny;
        const dotA = ax * nx + ay * ny;
        const tx = (1 - 2 * nx * nx) * mirrorBase + 2 * nx * dotA - (dir === "prev" ? W : 0);
        const ty = -2 * nx * ny * mirrorBase + 2 * ny * dotA;
        s.flap.style.transform =
          "matrix3d(" +
          a.toFixed(5) + "," +
          b.toFixed(5) + ",0,0," +
          c.toFixed(5) + "," +
          d.toFixed(5) + ",0,0,0,0,1,0," +
          tx.toFixed(2) + "," +
          ty.toFixed(2) + ",0,1)";
      } else {
        s.flap.style.visibility = "visible";
        s.flap.style.opacity = "0";
        setClipPath(s.flap, "none");
        s.flap.style.transform = "matrix3d(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1)";
      }

      // 着地直前 (raw=0.82..0.98) のみフラップ背面の下敷き羊皮紙を滑らかに立ち上げ、破れ欠けの色スナップを防止
      s.flapUnder.style.opacity = isHover ? "0" : smoothstep(0.82, 0.98, raw).toFixed(4);

      if (!isHover) {
        // 出発側は斜め折り目が外側上隅を通過後 (depStart) に滑らか減厚し、到着側は紙が実際に着地する終盤 (uEff=0.88..0.995) まで一切増厚しない
        const depStart = s.prevStartU > 0 ? Math.max(s.uClear, s.prevStartU + 0.02) : s.uClear;
        const depMix = smoothstep(depStart, Math.min(0.88, depStart + 0.32), uEff);
        const landMix = smoothstep(0.88, 0.995, uEff);
        const leftMix = dir === "next" ? landMix : depMix;
        const rightMix = dir === "next" ? depMix : landMix;
        const isFinal = clampedU >= 0.999;
        const stackStep = s.isSingle ? 0.5 : 0.12;

        const nextLeft = s.prevM.left + (s.targetM.left - s.prevM.left) * leftMix;
        const nextBotLeft = s.prevM.bottomLeft + (s.targetM.bottomLeft - s.prevM.bottomLeft) * leftMix;
        const leftChanged = Math.abs(nextLeft - s.lastStackLeft) >= stackStep || (isFinal && nextLeft !== s.lastStackLeft);
        const botLeftChanged = Math.abs(nextBotLeft - s.lastBotLeft) >= stackStep || (isFinal && nextBotLeft !== s.lastBotLeft);
        if (leftChanged || botLeftChanged) {
          s.lastStackLeft = nextLeft;
          s.lastBotLeft = nextBotLeft;
          applySideStackDirect("left", nextLeft * s.stackScale, nextBotLeft, s.liveLeftPage);
        }

        const nextRight = s.prevM.right + (s.targetM.right - s.prevM.right) * rightMix;
        const nextBotRight = s.prevM.bottomRight + (s.targetM.bottomRight - s.prevM.bottomRight) * rightMix;
        const rightChanged = Math.abs(nextRight - s.lastStackRight) >= stackStep || (isFinal && nextRight !== s.lastStackRight);
        const botRightChanged = Math.abs(nextBotRight - s.lastBotRight) >= stackStep || (isFinal && nextBotRight !== s.lastBotRight);
        if (rightChanged || botRightChanged) {
          s.lastStackRight = nextRight;
          s.lastBotRight = nextBotRight;
          applySideStackDirect("right", nextRight * s.stackScale, nextBotRight, s.liveRightPage);
        }
      }

      if (s.shadowCtx || s.lightCtx) {
        const intensity = computeCurlIntensity(uEff);
        if (intensity <= 0.01 || !flapVisible) {
          if (!s.canvasCleared) {
            if (s.shadowCtx) s.shadowCtx.clearRect(0, 0, s.totalW, s.totalH);
            if (s.lightCtx) s.lightCtx.clearRect(0, 0, s.totalW, s.totalH);
            s.canvasCleared = true;
          }
        } else {
          let curlExtent = 0;
          const reflected = new Array(liftSpread.length);
          for (let i = 0; i < liftSpread.length; i += 1) {
            const pt = liftSpread[i];
            const dist = (pt[0] - ax) * nx + (pt[1] - ay) * ny;
            if (dist > curlExtent) curlExtent = dist;
            reflected[i] = [pt[0] - 2 * dist * nx, pt[1] - 2 * dist * ny];
          }
          s.canvasCleared = false;
          if (s.shadowCtx) drawFlapShadow(s.shadowCtx, s.totalW, s.totalH, reflected, intensity, curlExtent, dir, s.shadowScale);
          if (s.lightCtx) drawCurlLighting(s.lightCtx, s.totalW, s.totalH, ax, ay, nx, ny, liftSpread, reflected, intensity, curlExtent);
        }
      }

      s.u = clampedU;
    }

    /**
     * カールセッションを完了し、デコード済みの実 DOM ノードを再利用して無閃光で `#spread` へ確定させる。
     * @param {Object} session カールセッション
     */
    function commitSpreadCurlDom(session) {
      session.flapBackNode.style.width = "";
      session.flapBackNode.style.height = "";
      session.flapBackNode.style.removeProperty("--deckle-x");
      session.flapBackNode.style.removeProperty("--deckle-b");
      const underStay = session.dir === "next" ? spreadEl.children[1] : spreadEl.children[0];
      if (underStay) {
        // 既に表示中の継続頁 (underStay) を DOM から切り離さず、着地側スロットのみ差し替えてクリック途切れを根絶
        if (session.dir === "next") {
          if (spreadEl.children.length >= 2) {
            spreadEl.replaceChild(session.flapBackNode, spreadEl.children[0]);
          } else {
            spreadEl.insertBefore(session.flapBackNode, underStay);
          }
        } else if (spreadEl.children.length >= 2) {
          spreadEl.replaceChild(session.flapBackNode, spreadEl.children[1]);
        } else {
          spreadEl.appendChild(session.flapBackNode);
        }
      } else {
        deps.mountSpread(session.targetPos);
      }
      deps.commitStack(session.targetPos, true);
      clearSideStackDirect();
      clearCurlStage();
      bookRig.classList.remove("is-curling");
      notifyAnimationEnd();
    }

    /**
     * カールセッションを `startU` から `1.0` まで滑らかに再生し、完了後に DOM と小口を確定させる。
     * @param {Object} session `buildCurlSession()` または `consumeCornerHover()` のセッション
     */
    function runSpreadCurlSession(session) {
      const startU = Math.max(0, Math.min(0.95, session.u || 0));
      const tStart = startU > 1e-4 ? invertEaseInOutWeighted(startU) : 0;
      const durationMs = Math.max(360, CURL_DURATION_MS * (1 - tStart));

      bookRig.classList.remove("is-corner-peeling");
      bookRig.classList.add("is-curling");
      activeCurlTargetPos = session.targetPos;

      // フレーム 0 を同期描画して GPU 事前アップロードを済ませ、rAF 初回タイムスタンプ起点で跳変を排除する
      renderCurlFrame(session, startU, tStart, false);
      let startTime = null;

      function frame(now) {
        if (startTime === null) {
          if (startU <= 1e-4) {
            startTime = now;
            curlRafId = window.requestAnimationFrame(frame);
            return;
          }
          startTime = now - 16;
        }
        const elapsedFrac = Math.max(0, Math.min(1, (now - startTime) / durationMs));
        const raw = tStart + (1 - tStart) * elapsedFrac;
        const u = elapsedFrac >= 1 ? 1 : easeInOutWeighted(raw);

        if (elapsedFrac < 1) {
          renderCurlFrame(session, u, raw, false);
          curlRafId = window.requestAnimationFrame(frame);
        } else {
          curlRafId = null;
          activeCurlTargetPos = null;
          commitSpreadCurlDom(session);

          // ポインターが角ボタン上に留まっている場合は一拍置いて新ページの角を優しくめくり上げる
          if (hoveredCornerDir !== null && (!deps.isSingleMode() || hoveredCornerDir === "next")) {
            const reopenDir = hoveredCornerDir;
            hoverReenterTimer = window.setTimeout(function () {
              hoverReenterTimer = null;
              if (hoveredCornerDir === reopenDir && !isAnimating()) {
                startCornerHoverPreview(reopenDir);
              }
            }, 90);
          }
        }
      }

      curlRafId = window.requestAnimationFrame(frame);
    }

    /**
     * 現在の角ホバープレビューを目標進行度 (`targetU`) へ向けて滑らかに補間する。
     * @param {number} targetU 目標進行度 (0 または角めくり量)
     * @param {number} durationMs 補間時間 (ms)
     */
    function animateCornerHoverTo(targetU, durationMs) {
      if (hoverRafId !== null) {
        window.cancelAnimationFrame(hoverRafId);
        hoverRafId = null;
      }
      if (!hoverSession) return;
      const fromU = hoverSession.u;
      if (Math.abs(targetU - fromU) < 1e-4) {
        if (targetU <= 1e-4) teardownCornerHover();
        return;
      }
      const startTime = performance.now();
      function stepHover(now) {
        if (!hoverSession) {
          hoverRafId = null;
          return;
        }
        const p = Math.max(0, Math.min(1, (now - startTime) / durationMs));
        const eased = 1 - Math.pow(1 - p, 3);
        const u = fromU + (targetU - fromU) * eased;
        renderCurlFrame(hoverSession, u, 0, true);
        if (p < 1) {
          hoverRafId = window.requestAnimationFrame(stepHover);
        } else {
          hoverRafId = null;
          if (targetU <= 1e-4) teardownCornerHover();
        }
      }
      hoverRafId = window.requestAnimationFrame(stepHover);
    }

    /**
     * ポインターホバー時に、実ページを使った角カールプレビューを開始する（デスクトップ＆ファインポインター狭幅共通）。
     * @param {"next"|"prev"} dir ホバー方向
     */
    function startCornerHoverPreview(dir) {
      const isSingle = deps.isSingleMode();
      if (isAnimating()) return;
      if (isSingle && dir === "prev") return;
      if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
      const curPos = deps.getCurrentPos();
      const max = deps.maxPos();
      // 表紙上・最終頁の次へ・p.01 の左角（硬質ハードカバー裏）では紙めくりホバーを出さない
      if (curPos <= 0) return;
      if (dir === "next" && curPos >= max) return;
      if (dir === "prev" && curPos <= 1) return;

      const stepDelta = isSingle ? 1 : 2;
      const targetPos = dir === "next" ? curPos + stepDelta : curPos - stepDelta;
      if (hoverSession && hoverSession.dir === dir && hoverSession.targetPos === targetPos) {
        const span = Math.max(1, hoverSession.W - hoverSession.sStart);
        const hoverTargetU = Math.min(0.19, Math.max(0.11, 80 / span));
        animateCornerHoverTo(hoverTargetU, 220);
        return;
      }

      teardownCornerHover();
      if (spreadEl.children.length < 2) return;

      const oldPageNode = dir === "next" ? spreadEl.children[1] : spreadEl.children[0];
      const departingScroll = oldPageNode.querySelector(".page-scroll");
      const savedScrollTop = departingScroll ? departingScroll.scrollTop : 0;
      // DOM 変更前に寸法キャッシュを確定させ強制同期レイアウトを防ぐ
      if (!getSpreadSize()) return;
      oldPageNode.classList.remove("is-flash");

      const nextPair = deps.makeSpreadPair(targetPos);
      const underNewPage = dir === "next" ? nextPair.right : nextPair.left;
      const flapBackNode = dir === "next" ? nextPair.left : nextPair.right;

      spreadEl.replaceChild(underNewPage, oldPageNode);
      const session = buildCurlSession(dir, oldPageNode, flapBackNode, underNewPage, curPos, targetPos, savedScrollTop);
      if (!session) {
        spreadEl.replaceChild(oldPageNode, underNewPage);
        return;
      }

      hoverSession = session;
      bookRig.classList.add("is-corner-peeling");
      renderCurlFrame(hoverSession, 0, 0, true);
      const span = Math.max(1, session.W - session.sStart);
      const hoverTargetU = Math.min(0.19, Math.max(0.11, 80 / span));
      animateCornerHoverTo(hoverTargetU, 230);
    }

    /**
     * 角ボタンへのポインター出入りを通知し、実ページ角ホバープレビューを滑らかに開閉する。
     * @param {"next"|"prev"} dir 角の方向
     * @param {boolean} active true でホバー開始、false で解除
     */
    function setCornerHover(dir, active) {
      if (active) {
        hoveredCornerDir = dir;
        if (hoverReenterTimer !== null) {
          window.clearTimeout(hoverReenterTimer);
          hoverReenterTimer = null;
        }
        startCornerHoverPreview(dir);
      } else {
        if (hoveredCornerDir === dir) hoveredCornerDir = null;
        if (hoverReenterTimer !== null) {
          window.clearTimeout(hoverReenterTimer);
          hoverReenterTimer = null;
        }
        if (hoverSession && hoverSession.dir === dir) {
          animateCornerHoverTo(0, 180);
        }
      }
    }

    /**
     * 進行中の角ホバープレビューが移動先 `(dir, targetPos)` と一致する場合、DOM を保ったまま引き渡す。
     * @param {"next"|"prev"} dir 移動方向
     * @param {number} targetPos 目標正規位置
     * @returns {Object|null} 引き継ぎ可能なセッション（不一致時は null）
     */
    function consumeCornerHover(dir, targetPos) {
      if (hoverReenterTimer !== null) {
        window.clearTimeout(hoverReenterTimer);
        hoverReenterTimer = null;
      }
      if (!hoverSession || hoverSession.dir !== dir || hoverSession.targetPos !== targetPos || hoverSession.u <= 0.002) {
        return null;
      }
      if (hoverRafId !== null) {
        window.cancelAnimationFrame(hoverRafId);
        hoverRafId = null;
      }
      const session = hoverSession;
      hoverSession = null;
      return session;
    }

    /**
     * 角ホバープレビューの現在位置から、途切れゼロで本めくりカールアニメーションを継続再生する。
     * @param {Object} session `consumeCornerHover()` が返したライブセッション
     */
    function continueSpreadCurl(session) {
      if (!session) return;
      runSpreadCurlSession(session);
    }

    /**
     * 右下角（次へ）／左下角（前へ）カールアニメーションを再生する（全幅統一エンジン）。
     * @param {"next"|"prev"} dir 進行方向
     * @param {HTMLElement} oldPageNode めくられる元のページ（ライブ DOM 再利用）
     * @param {HTMLElement} flapBackNode 巻き上がった裏面に見せる次ページ
     * @param {number} prevPos めくり開始前の正規位置
     * @param {number} targetPos 完了後の正規位置
     * @param {number} [savedScrollTop] 元ページのスクロール位置 (px)
     */
    function playSpreadCurl(dir, oldPageNode, flapBackNode, prevPos, targetPos, savedScrollTop) {
      const session = buildCurlSession(dir, oldPageNode, flapBackNode, null, prevPos, targetPos, savedScrollTop);
      if (!session) {
        deps.mountSpread(targetPos);
        deps.commitStack(targetPos, true);
        return;
      }
      runSpreadCurlSession(session);
    }

    /**
     * 単ページ指先ドラッグセッションの現在進捗 `dragU` (0..1) を統一ハードカバー／統一カールエンジンへ描画する。
     * @param {Object} s ドラッグセッション
     * @param {number} dragU ドラッグ進捗 (0=開始状態, 1=完了状態)
     */
    function renderDragFrame(s, dragU) {
      const clamped = Math.max(0, Math.min(1, dragU));
      s.u = clamped;
      if (s.kind === "cover") {
        const doorU = s.dir === "open" ? clamped : 1 - clamped;
        applyDoorFrame(doorU, s.metrics, s.doorStack);
      } else if (s.curlSession) {
        renderCurlFrame(s.curlSession, clamped, clamped, false);
      }
    }

    /**
     * 指先ドラッグセッションの確定またはキャンセルを無閃光 DOM ハンドオフで完了する。
     * @param {Object} s ドラッグセッション
     * @param {boolean} committed true で目標頁へ確定、false で元頁へ復元
     */
    function finishDragSession(s, committed) {
      clearDragRaf();
      if (dragSession === s) dragSession = null;
      activeCurlTargetPos = null;
      activeDoorTargetPos = null;

      if (s.kind === "cover") {
        if (s.dir === "open") {
          if (committed) {
            applyDoorFrame(1, s.metrics, s.doorStack);
            if (s.liveRight && s.liveRight.parentNode === spreadEl && s.sharedLeftPage) {
              spreadEl.insertBefore(s.sharedLeftPage, s.liveRight);
            } else {
              deps.mountSpread(s.targetPos);
            }
            deps.commitStack(s.targetPos, true);
            clearDoorInlineStyles();
            bookRig.classList.remove("is-opening", "is-open-handoff");
            coverDoor.classList.add("is-door-hidden");
            coverBackSlot.replaceChildren();
          } else {
            applyDoorFrame(0, s.metrics, s.doorStack);
            bookRig.classList.add("is-closed");
            bookRig.classList.remove("is-opening", "is-open-handoff");
            deps.commitStack(0, true);
            clearDoorInlineStyles();
            coverBackSlot.replaceChildren();
            spreadEl.replaceChildren();
          }
        } else {
          if (committed) {
            applyDoorFrame(0, s.metrics, s.doorStack);
            deps.commitStack(0, true);
            clearDoorInlineStyles();
            bookRig.classList.remove("is-closing");
            coverBackSlot.replaceChildren();
            spreadEl.replaceChildren();
          } else {
            applyDoorFrame(1, s.metrics, s.doorStack);
            if (s.rightChild && s.rightChild.parentNode === spreadEl && s.leftChild) {
              spreadEl.insertBefore(s.leftChild, s.rightChild);
              if (s.savedLeftScroll > 0 && s.leftScroll) s.leftScroll.scrollTop = s.savedLeftScroll;
            } else {
              deps.mountSpread(s.fromPos);
            }
            bookRig.classList.remove("is-closing", "is-closed");
            deps.commitStack(s.fromPos, true);
            clearDoorInlineStyles();
            coverDoor.classList.add("is-door-hidden");
            coverBackSlot.replaceChildren();
          }
        }
        notifyAnimationEnd();
        return;
      }

      // ページめくりドラッグ完了・キャンセル
      const cs = s.curlSession;
      if (!cs) {
        notifyAnimationEnd();
        return;
      }
      if (committed) {
        commitSpreadCurlDom(cs);
      } else {
        cs.oldPageNode.style.width = "";
        cs.oldPageNode.style.height = "";
        cs.oldPageNode.style.removeProperty("--deckle-x");
        cs.oldPageNode.style.removeProperty("--deckle-b");
        cs.flapBackNode.style.width = "";
        cs.flapBackNode.style.height = "";
        cs.flapBackNode.style.removeProperty("--deckle-x");
        cs.flapBackNode.style.removeProperty("--deckle-b");
        if (cs.underNewPage && cs.underNewPage.parentNode === spreadEl) {
          spreadEl.replaceChild(cs.oldPageNode, cs.underNewPage);
          if (s.savedScrollTop > 0) {
            const restoredScroll = cs.oldPageNode.querySelector(".page-scroll");
            if (restoredScroll) restoredScroll.scrollTop = s.savedScrollTop;
          }
        } else {
          deps.mountSpread(s.fromPos);
        }
        deps.commitStack(s.fromPos, true);
        clearSideStackDirect();
        clearCurlStage();
        bookRig.classList.remove("is-curling");
        notifyAnimationEnd();
      }
    }

    /**
     * 単ページモードで指先追従の対話型ページめくり／3D 表紙開閉ドラッグを開始する。
     * @param {"next"|"prev"} dir 進行方向
     * @returns {boolean} ドラッグ開始に成功したら true
     */
    function startSingleDrag(dir) {
      if (!deps.isSingleMode()) return false;
      if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) return false;

      if (isAnimating()) cancelCurl();

      const fromPos = deps.getCurrentPos();
      const max = deps.maxPos();
      if (dir === "next" && fromPos >= max) return false;
      if (dir === "prev" && fromPos <= 0) return false;

      const targetPos = dir === "next" ? (fromPos === 0 ? 1 : fromPos + 1) : (fromPos <= 1 ? 0 : fromPos - 1);

      // 1. 表紙を開くドラッグ (0 -> 1)
      if (fromPos === 0 && targetPos > 0) {
        const metrics = measureDoorMetrics();
        deps.ensureCoverFront();
        ensureCoverFrontShade();
        const targetM = deps.computeStackMetrics(targetPos);
        const closedM = deps.computeStackMetrics(0);
        const pair = deps.makeSpreadPair(targetPos);
        const doorStack = { openM: targetM, closedRight: closedM.right, rightPage: pair.right };

        if (metrics.isSingle && pair.right && !pair.right.classList.contains("page-endpaper")) {
          hasDirectSideStack = true;
          pair.right.style.setProperty("--deckle-x", (targetM.right * metrics.stackScale).toFixed(2) + "px");
          pair.right.style.setProperty("--deckle-b", targetM.bottomRight.toFixed(2) + "px");
        }

        mountCoverBackContents(pair.left, targetM, pair.leftIsEndpaper);
        spreadEl.replaceChildren(pair.right);
        coverDoor.classList.remove("is-door-hidden");
        if (stageEl) stageEl.classList.add("is-cover-anim");
        bookRig.classList.add("is-opening");
        bookRig.classList.remove("is-closed");
        if (paperZone) {
          paperZone.style.setProperty("--stack-left", targetM.left + "px");
          paperZone.style.setProperty("--bottom-left-h", targetM.bottomLeft + "px");
        }
        doorFrameState = null;

        dragSession = {
          kind: "cover",
          dir: "open",
          fromPos: fromPos,
          targetPos: targetPos,
          isDrag: true,
          committed: false,
          spanW: metrics.backW,
          metrics: metrics,
          doorStack: doorStack,
          sharedLeftPage: pair.left,
          liveRight: pair.right,
          u: 0,
        };
        renderDragFrame(dragSession, 0);
        return true;
      }

      // 2. 表紙を閉じるドラッグ (1 -> 0)
      if (fromPos > 0 && targetPos === 0) {
        const leftChild = spreadEl.children[0];
        const rightChild = spreadEl.children[1] || null;
        if (!leftChild) return false;

        const leftScroll = leftChild.querySelector(".page-scroll");
        const savedLeftScroll = leftScroll ? leftScroll.scrollTop : 0;
        const leftIsEndpaper = leftChild.classList.contains("page-endpaper");
        const metrics = measureDoorMetrics();
        deps.ensureCoverFront();
        ensureCoverFrontShade();
        const prevM = deps.computeStackMetrics(fromPos);
        const closedM = deps.computeStackMetrics(0);
        const doorStack = { openM: prevM, closedRight: closedM.right, rightPage: rightChild };

        mountCoverBackContents(leftChild, prevM, leftIsEndpaper);
        coverDoor.classList.remove("is-door-hidden");
        if (savedLeftScroll > 0 && leftScroll) leftScroll.scrollTop = savedLeftScroll;
        if (stageEl) stageEl.classList.add("is-cover-anim");
        bookRig.classList.add("is-closing", "is-closed");
        doorFrameState = null;

        dragSession = {
          kind: "cover",
          dir: "close",
          fromPos: fromPos,
          targetPos: 0,
          isDrag: true,
          committed: false,
          spanW: metrics.backW,
          metrics: metrics,
          doorStack: doorStack,
          leftChild: leftChild,
          rightChild: rightChild,
          leftScroll: leftScroll,
          savedLeftScroll: savedLeftScroll,
          u: 0,
        };
        renderDragFrame(dragSession, 0);
        return true;
      }

      // 3. 本文ページめくりドラッグ (N <-> N±1)
      if (spreadEl.children.length < 2) return false;
      warmLayoutCache();
      const oldPageNode = dir === "next" ? spreadEl.children[1] : spreadEl.children[0];
      const departingScroll = oldPageNode.querySelector(".page-scroll");
      const savedScrollTop = departingScroll ? departingScroll.scrollTop : 0;
      oldPageNode.classList.remove("is-flash");

      const nextPair = deps.makeSpreadPair(targetPos);
      const underNewPage = dir === "next" ? nextPair.right : nextPair.left;
      const flapBackNode = dir === "next" ? nextPair.left : nextPair.right;

      spreadEl.replaceChild(underNewPage, oldPageNode);
      const cs = buildCurlSession(dir, oldPageNode, flapBackNode, underNewPage, fromPos, targetPos, savedScrollTop);
      if (!cs) {
        spreadEl.replaceChild(oldPageNode, underNewPage);
        return false;
      }

      bookRig.classList.add("is-curling");
      dragSession = {
        kind: "page",
        dir: dir,
        fromPos: fromPos,
        targetPos: targetPos,
        isDrag: true,
        committed: false,
        spanW: cs.W,
        savedScrollTop: savedScrollTop,
        curlSession: cs,
        u: 0,
      };
      renderDragFrame(dragSession, 0);
      return true;
    }

    /**
     * 指先の水平移動量 `dx` に応じて進行中の単ページドラッグ位置を更新する。
     * 高レート touchmove (120Hz–240Hz) の多重描画によるティアリングを防ぐため、描画は 1 フレーム 1 回へ集約する。
     * @param {number} dx 開始位置からの水平移動量 (px)
     * @returns {number} 現在の正規進捗 (0..1)
     */
    function moveSingleDrag(dx) {
      const s = dragSession;
      if (!s || !s.isDrag) return 0;
      const isForward = s.kind === "cover" ? s.dir === "open" : s.dir === "next";
      const signedDx = isForward ? -dx : dx;
      const span = Math.max(120, s.spanW * 0.86);
      const u = Math.max(0, Math.min(0.98, signedDx / span));
      // s.u は実際に描画済みの進捗のみを保持（renderDragFrame で更新）し、rAF 前の高速フリック離指による瞬間跳びを防ぐ
      s.pendingDragU = u;
      if (dragMoveRafId === null) {
        dragMoveRafId = window.requestAnimationFrame(function () {
          dragMoveRafId = null;
          if (dragSession === s && s.isDrag && typeof s.pendingDragU === "number") {
            renderDragFrame(s, s.pendingDragU);
          }
        });
      }
      return u;
    }

    /**
     * 単ページドラッグの離指時に、確定めくりまたは元位置への自然な弾性復帰アニメーションを実行する。
     * @param {boolean} commit true なら次／前頁へ確定、false なら元頁へ戻す
     * @param {number} [dirVelocityPxMs] 進行方向への離指速度 (px/ms)
     */
    function endSingleDrag(commit, dirVelocityPxMs) {
      const s = dragSession;
      if (!s || !s.isDrag) return;
      clearDragRaf();
      const v = Number.isFinite(dirVelocityPxMs) ? Math.max(0, dirVelocityPxMs) : 0;
      const baseMs = s.kind === "cover" ? COVER_ANIM_MS : CURL_DURATION_MS;
      const startU = s.u;
      const targetU = commit ? 1 : 0;
      s.isDrag = false;
      s.committed = Boolean(commit);

      if (commit) {
        if (s.kind === "cover") activeDoorTargetPos = s.targetPos;
        else activeCurlTargetPos = s.targetPos;
        deps.setCurrentPos(s.targetPos);
        deps.syncChrome({ stackMode: "keep" });
        deps.syncHash(s.targetPos);
      }

      const remain = commit ? Math.max(0.08, 1 - startU) : Math.max(0.1, startU);
      const speedFactor = commit ? 1 / (1 + v * 0.85) : 1;
      const dur = commit
        ? Math.max(180, Math.min(baseMs, Math.round(baseMs * Math.sqrt(remain) * speedFactor)))
        : Math.max(150, Math.min(280, Math.round(250 * Math.sqrt(remain))));

      if (Math.abs(targetU - startU) < 1e-4) {
        if (s.kind === "cover") renderDragFrame(s, targetU);
        finishDragSession(s, commit);
        return;
      }

      let startTime = null;
      function tickDrag(now) {
        if (dragSession !== s) {
          dragRafId = null;
          return;
        }
        if (startTime === null) startTime = now;
        const raw = Math.max(0, Math.min(1, (now - startTime) / dur));
        const u = startU + (targetU - startU) * easeOutCubic(raw);
        if (raw < 1) {
          renderDragFrame(s, u);
          dragRafId = window.requestAnimationFrame(tickDrag);
        } else {
          dragRafId = null;
          if (s.kind === "cover" || !commit) renderDragFrame(s, targetU);
          finishDragSession(s, commit);
        }
      }

      dragRafId = window.requestAnimationFrame(tickDrag);
    }

    /**
     * 単ページ指先ドラッグが進行中か返す。
     * @returns {boolean} ドラッグ中なら true
     */
    function isDraggingSingle() {
      return Boolean(dragSession && dragSession.isDrag);
    }

    return Object.freeze({
      cancelCurl: cancelCurl,
      isAnimating: isAnimating,
      setCornerHover: setCornerHover,
      consumeCornerHover: consumeCornerHover,
      openFromCover: openFromCover,
      closeToCover: closeToCover,
      playSpreadCurl: playSpreadCurl,
      continueSpreadCurl: continueSpreadCurl,
      startSingleDrag: startSingleDrag,
      moveSingleDrag: moveSingleDrag,
      endSingleDrag: endSingleDrag,
      isDraggingSingle: isDraggingSingle,
      warmLayoutCache: warmLayoutCache,
      invalidateLayoutCache: invalidateLayoutCache,
    });
  }

  /* ===================================================================
     4. モジュール公開
     =================================================================== */

  NS.curl = Object.freeze({
    createFlipController: createFlipController,
  });
})(typeof globalThis !== "undefined" ? globalThis : window);
