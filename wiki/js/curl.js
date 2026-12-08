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
   * 右小口の影を開状態 (`openMix = 1`) と閉状態 (`openMix = 0`) の間で連続補間する。
   * @param {number} openMix 開度係数 (0=閉, 1=開)
   * @returns {string} box-shadow 文字列
   */
  function buildForeStackRightShadow(openMix) {
    const t = Math.max(0, Math.min(1, openMix));
    const lerp = function (a, b) { return a + (b - a) * t; };
    return (
      "inset " + lerp(-1, -2).toFixed(2) + "px 0 " + lerp(2, 4).toFixed(2) + "px rgba(" +
        Math.round(lerp(12, 14)) + ", " + Math.round(lerp(8, 9)) + ", 4, " + lerp(0.56, 0.52).toFixed(3) + "), " +
      "inset " + lerp(7, 3).toFixed(2) + "px 0 " + lerp(11, 5).toFixed(2) + "px rgba(" +
        Math.round(lerp(0, 38)) + ", " + Math.round(lerp(0, 22)) + ", " + Math.round(lerp(0, 6)) + ", " + lerp(0.72, 0.36).toFixed(3) + "), " +
      "inset 1px 0 0 rgba(252, 244, 226, " + (0.48 * t).toFixed(3) + "), " +
      "inset 0 -5px 7px rgba(20, 12, 4, " + (0.58 * (1 - t)).toFixed(3) + "), " +
      "2px " + lerp(4, 3).toFixed(2) + "px " + lerp(10, 8).toFixed(2) + "px rgba(0, 0, 0, " + lerp(0.68, 0.52).toFixed(3) + ")"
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
    ctx.lineWidth = 1.5;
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
      ctx.fillRect(0, 0, cw, ch);
      ctx.restore();
    }

    // 2. 巻き上がった裏面の柔らかなマット羊皮紙円筒シェーディング（-n 方向）
    if (flapPoly.length >= 3) {
      const sheenDist = Math.min(minDim * 0.125, Math.max(20, curlExtent * 0.56));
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
   *   mountSpread: function(number): void,
   *   computeStackMetrics: function(number): { left: number, right: number, bottomLeft: number, bottomRight: number },
   *   maxPos: function(): number,
   *   syncChrome: function(Object=): void,
   *   syncStack: function(number, Object=): void,
   *   commitStack: function(number, boolean=): void,
   *   syncHash: function(number): void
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
   *   playSingleCoverDoor: function("open"|"close", number, boolean): void,
   *   playSingleCurl: function("next"|"prev", HTMLElement, number, number, boolean): void
   * } 制御 API
   */
  function createFlipController(deps) {
    const bookRig = deps.bookRig;
    const coverDoor = deps.coverDoor;
    const coverFrontSlot = deps.coverFrontSlot || document.getElementById("coverFrontSlot");
    const coverBackSlot = deps.coverBackSlot;
    const coverEdgeStrip = deps.coverEdgeStrip || document.getElementById("coverEdgeStrip");
    const spreadWrap = deps.spreadWrap;
    const spreadEl = deps.spreadEl;
    const curlLayer = deps.curlLayer;

    const stageEl = bookRig.parentElement;
    const boardLeft = bookRig.querySelector(".board-left");
    const spineBinding = bookRig.querySelector(".spine-binding");
    const spineOpenCap = bookRig.querySelector(".spine-open-cap");
    const spineClosedBarrel = bookRig.querySelector(".spine-closed-barrel");
    const foreStackRight = bookRig.querySelector(".fore-stack-right");
    const fanRightSteps = foreStackRight ? Array.prototype.slice.call(foreStackRight.querySelectorAll(".fan-step")) : [];
    const bottomEdgeRight = bookRig.querySelector(".bottom-edge-right");
    const coverCastShadow = bookRig.querySelector(".cover-cast-shadow");

    /** 進行中の requestAnimationFrame ID。 */
    let curlRafId = null;

    /** 進行中カールの着地先正規位置（途中割り込み時の DOM・厚み整合復元用）。 */
    let activeCurlTargetPos = null;

    /** 進行中ハードカバー開閉の着地先正規位置（途中割り込み時の DOM・厚み整合復元用）。 */
    let activeDoorTargetPos = null;

    /** 進行中の単ページ開閉タイマー ID。 */
    let coverDoorTimer = null;

    /** 進行中の専用 rAF ハードカバー開閉 ID。 */
    let coverDoorRafId = null;

    /** 単ページめくり／表紙開閉の rAF ID。 */
    let singleAnimRafId = null;

    /** 単ページめくり／表紙開閉の transitionend 監視対象要素とリスナー。 */
    let singleEndTarget = null;
    let singleEndHandler = null;

    /** ポインターがホバー中の右下／左下角方向（めくり完了後の再ホバー復帰用）。 */
    let hoveredCornerDir = null;

    /** 実ページ角ホバープレビューのセッション状態（非ホバー時は null）。 */
    let hoverSession = null;

    /** 角ホバープレビューの rAF ID。 */
    let hoverRafId = null;

    /** めくり完了後に角へポインターが留まっている場合の再立ち上げタイマー ID。 */
    let hoverReenterTimer = null;

  /**
   * 専用 rAF ハードカバー開閉で設定したインラインスタイルをすべて消去して CSS 既定へ戻す。
   */
  function clearDoorInlineStyles() {
    bookRig.style.transform = "";
    if (coverFrontSlot) {
      coverFrontSlot.style.opacity = "";
      coverFrontSlot.style.visibility = "";
      coverFrontSlot.style.zIndex = "";
      coverFrontSlot.style.transform = "";
      coverFrontSlot.style.boxShadow = "";
      coverFrontSlot.style.removeProperty("--door-front-shade");
    }
    coverBackSlot.style.opacity = "";
    coverBackSlot.style.visibility = "";
    coverBackSlot.style.zIndex = "";
    coverBackSlot.style.transform = "";
    coverBackSlot.style.removeProperty("--door-back-shade");
    coverBackSlot.style.removeProperty("--door-back-stack");
    coverBackSlot.style.removeProperty("--door-back-bot-h");
    if (coverEdgeStrip) {
      coverEdgeStrip.style.visibility = "";
      coverEdgeStrip.style.opacity = "";
      coverEdgeStrip.style.width = "";
      coverEdgeStrip.style.transform = "";
    }
    if (boardLeft) boardLeft.style.opacity = "";
    if (spineBinding) {
      spineBinding.style.width = "";
      spineBinding.style.transform = "";
    }
    if (spineOpenCap) spineOpenCap.style.opacity = "";
    if (spineClosedBarrel) spineClosedBarrel.style.opacity = "";
    if (foreStackRight) {
      foreStackRight.style.top = "";
      foreStackRight.style.bottom = "";
      foreStackRight.style.borderRadius = "";
      foreStackRight.style.boxShadow = "";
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
   * 現在のレイアウト寸法からハードカバー開閉 rAF 用の投影パラメータを計測する。
   * @returns {Object} 投影・背表紙・余白メトリクス
   */
  function measureDoorMetrics() {
    const rootCs = window.getComputedStyle(document.documentElement);
    // 非スケール時の小数ピクセル幅を取得し、CSS calc(-25% + ...) との 0.1px サブピクセル差を解消
    const prevTransform = bookRig.style.transform;
    const measuredW = prevTransform ? (bookRig.offsetWidth || 1000) : (bookRig.getBoundingClientRect().width || bookRig.offsetWidth || 1000);
    const rigW = Math.max(200, measuredW);
    const rigH = Math.max(200, prevTransform ? (bookRig.offsetHeight || 680) : (bookRig.getBoundingClientRect().height || bookRig.offsetHeight || 680));
    const stageH = stageEl ? Math.max(rigH, stageEl.clientHeight) : rigH + 24;
    const doorInset = readCssPx(rootCs, "--door-inset", 28);
    const slabDepth = readCssPx(rootCs, "--cover-slab-depth", 13);
    const spineClosedW = readCssPx(rootCs, "--spine-closed-w", 36);
    const spineClosedShift = readCssPx(rootCs, "--spine-closed-shift", 36);
    const spineOpenW = readCssPx(rootCs, "--spine-open-w", 48);
    const padTop = readCssPx(rootCs, "--board-pad-top", 14);
    const rimBot = readCssPx(rootCs, "--paper-rim-bot", 10);
    const backW = Math.max(1, rigW * 0.5);
    const frontW = Math.max(1, backW - doorInset);
    const perspPx = Math.max(6200, backW * 12.5);
    const maxPerspScale = perspPx / Math.max(1, perspPx - backW);
    // 90deg 付近の遠近拡大でも .stage 上下端に 0.0px もクリップされない控えめな引きスケールを算出
    const safeFit = Math.max(0.86, Math.min(1, (stageH - 18) / (rigH * maxPerspScale)));
    const pullBack = Math.min(0.11, Math.max(0.058, 1 - safeFit));
    return {
      rigW: rigW,
      rigH: rigH,
      frontW: frontW,
      backW: backW,
      slabDepth: slabDepth,
      spineClosedW: spineClosedW,
      spineOpenW: spineOpenW,
      padTop: padTop,
      rimBot: rimBot,
      closedShiftPx: -rigW * 0.25 + spineClosedShift * 0.5,
      perspPx: perspPx,
      pullBack: pullBack,
    };
  }

  /**
   * 進行度 `u` (0=完全閉, 1=完全開) に対する表紙・裏面・厚み側面・背表紙・左右小口・影を一括更新する。
   * `preserve-3d` と `backface-visibility` に依存せず角度で明示切替し、Z 干渉と閃光を根絶する。
   * @param {number} u 正規開度 (0..1)
   * @param {Object} m `measureDoorMetrics()` の戻り値
   * @param {{ openM: { left: number, right: number, bottomLeft: number, bottomRight: number }, closedRight: number }} [doorStack] 同期対象のページ束メトリクス
   */
  function applyDoorFrame(u, m, doorStack) {
    const clamped = Math.max(0, Math.min(1, u));
    const theta = clamped * Math.PI;
    const sinT = Math.sin(theta);

    // 1. ブックリグ水平センタリング＋微小な引きスケール（0/1 で完全 1.000・端点は CSS 既定へ一致）
    const rigX = m.closedShiftPx * (1 - clamped);
    const rigScale = 1 - m.pullBack * sinT;
    if (clamped <= 1e-4) {
      bookRig.style.transform = "translateX(calc(-25% + var(--spine-closed-shift) * 0.5))";
    } else if (clamped >= 1 - 1e-4) {
      bookRig.style.transform = "translateX(0)";
    } else {
      bookRig.style.transform =
        "translateX(" + rigX.toFixed(3) + "px) scale(" + rigScale.toFixed(5) + ")";
    }

    // 2. 背表紙クロスフェード（双方 opacity=0 となる u=0.5 で幅と位置を無音切替し黒帯の横滑りを防止）
    const barrelOp = 1 - smoothstep(0.06, 0.44, clamped);
    const capOp = smoothstep(0.56, 0.94, clamped);
    if (spineBinding) {
      if (clamped < 0.5) {
        spineBinding.style.width = (m.spineClosedW + 2) + "px";
        spineBinding.style.transform = "translateX(" + (-m.spineClosedW) + "px)";
      } else {
        spineBinding.style.width = m.spineOpenW + "px";
        spineBinding.style.transform = "translateX(" + (-m.spineOpenW * 0.5) + "px)";
      }
    }
    if (spineClosedBarrel) spineClosedBarrel.style.opacity = barrelOp.toFixed(4);
    if (spineOpenCap) spineOpenCap.style.opacity = capOp.toFixed(4);

    // 3. 左ボード接地影は表紙裏面がほぼ水平に着地する直前 (u=0.84..0.99) のみ出現させ、浮遊黒枠を防止
    if (boardLeft) {
      boardLeft.style.opacity = smoothstep(0.84, 0.99, clamped).toFixed(4);
    }

    // 4. 右小口の厚み・天地・留め継ぎ・段差トーン・影・下端小口を前表紙スイング (u=0.06..0.48) に完全同期
    const openMix = smoothstep(0.06, 0.48, clamped);
    if (doorStack) {
      const rootStyle = document.documentElement.style;
      const curRight = doorStack.closedRight + (doorStack.openM.right - doorStack.closedRight) * openMix;
      const curBotRight = doorStack.openM.bottomRight * openMix;
      rootStyle.setProperty("--stack-right", curRight.toFixed(2) + "px");
      rootStyle.setProperty("--bottom-right-h", curBotRight.toFixed(2) + "px");
    }
    if (foreStackRight) {
      const topPx = 8 + (m.padTop - 8) * openMix;
      const botPx = 8 + (m.rimBot - 8) * openMix;
      const radPx = 3 - openMix;
      foreStackRight.style.top = topPx.toFixed(2) + "px";
      foreStackRight.style.bottom = botPx.toFixed(2) + "px";
      foreStackRight.style.borderRadius = "0 " + radPx.toFixed(2) + "px " + radPx.toFixed(2) + "px 0";
      foreStackRight.style.boxShadow = buildForeStackRightShadow(openMix);
    }
    for (let i = 0; i < fanRightSteps.length; i += 1) {
      fanRightSteps[i].style.opacity = openMix.toFixed(4);
    }
    if (bottomEdgeRight) {
      bottomEdgeRight.style.opacity = openMix.toFixed(4);
    }

    // 5. 右ページ上の連動キャストシャドウ（0..90deg 区間のみ）
    if (coverCastShadow) {
      if (clamped < 0.5) {
        const cosS = Math.max(0, Math.cos(theta));
        coverCastShadow.style.opacity = (0.62 * Math.pow(cosS, 0.72)).toFixed(4);
        coverCastShadow.style.transform = "scaleX(" + (0.08 + 0.9 * cosS).toFixed(4) + ")";
      } else {
        coverCastShadow.style.opacity = "0";
        coverCastShadow.style.transform = "scaleX(0.08)";
      }
    }

    // 6. 表紙前面 / 裏面の明示切替＋動的厚みエッジ（両面とも visibility:visible で GPU 事前ウォーム維持）
    const P = m.perspPx;
    const edgeW = m.slabDepth * Math.pow(sinT, 0.85);
    if (theta < Math.PI * 0.5) {
      const cosT = Math.max(0, Math.cos(theta));
      const deg = -(theta * 180) / Math.PI;
      if (coverFrontSlot) {
        coverFrontSlot.style.visibility = "visible";
        coverFrontSlot.style.opacity = "1";
        coverFrontSlot.style.zIndex = "2";
        coverFrontSlot.style.transform =
          theta < 1e-4 ? "none" : "perspective(" + P.toFixed(0) + "px) rotateY(" + deg.toFixed(3) + "deg)";
        coverFrontSlot.style.setProperty("--door-front-shade", (0.42 * Math.pow(sinT, 1.15)).toFixed(4));
        coverFrontSlot.style.boxShadow = buildCoverFrontShadow(1 - smoothstep(0.0, 0.24, clamped));
      }
      coverBackSlot.style.visibility = "visible";
      coverBackSlot.style.opacity = "0";
      coverBackSlot.style.zIndex = "1";
      coverBackSlot.style.transform = "perspective(" + P.toFixed(0) + "px) rotateY(89.5deg)";
      coverBackSlot.style.setProperty("--door-back-shade", "0.34");

      if (coverEdgeStrip) {
        const stripOp = smoothstep(0.015, 0.08, clamped);
        if (edgeW > 0.35 && stripOp > 0.005) {
          const ps = P / Math.max(1, P - m.frontW * sinT);
          const xOut = m.frontW * cosT * ps;
          const centerBlend = 1 - smoothstep(0.0, 0.14, cosT);
          const stripX = xOut - 0.5 - edgeW * 0.5 * centerBlend;
          coverEdgeStrip.style.visibility = "visible";
          coverEdgeStrip.style.opacity = stripOp.toFixed(4);
          coverEdgeStrip.style.width = edgeW.toFixed(2) + "px";
          coverEdgeStrip.style.transform =
            "translate3d(" + stripX.toFixed(2) + "px, 0, 0) scaleY(" + ps.toFixed(5) + ")";
        } else {
          coverEdgeStrip.style.visibility = "hidden";
          coverEdgeStrip.style.opacity = "0";
        }
      }
    } else {
      const phi = Math.max(0, Math.PI - theta);
      const cosP = Math.max(0, Math.cos(phi));
      const sinP = Math.sin(phi);
      const degBack = (phi * 180) / Math.PI;
      if (coverFrontSlot) {
        coverFrontSlot.style.visibility = "visible";
        coverFrontSlot.style.opacity = "0";
        coverFrontSlot.style.zIndex = "1";
        coverFrontSlot.style.transform = "perspective(" + P.toFixed(0) + "px) rotateY(-89.5deg)";
        coverFrontSlot.style.setProperty("--door-front-shade", "0.42");
        coverFrontSlot.style.boxShadow = buildCoverFrontShadow(0);
      }
      coverBackSlot.style.visibility = "visible";
      coverBackSlot.style.opacity = "1";
      coverBackSlot.style.zIndex = "2";
      coverBackSlot.style.transform =
        phi < 1e-4 ? "none" : "perspective(" + P.toFixed(0) + "px) rotateY(" + degBack.toFixed(3) + "deg)";
      coverBackSlot.style.setProperty("--door-back-shade", (0.34 * Math.pow(sinP, 1.1)).toFixed(4));

      if (coverEdgeStrip) {
        const stripOp = 1 - smoothstep(0.92, 0.985, clamped);
        if (edgeW > 0.35 && stripOp > 0.005) {
          const ps = P / Math.max(1, P - m.backW * sinP);
          const xOut = -m.backW * cosP * ps;
          const centerBlend = 1 - smoothstep(0.0, 0.14, cosP);
          const stripX = xOut - edgeW + 0.5 + edgeW * 0.5 * centerBlend;
          coverEdgeStrip.style.visibility = "visible";
          coverEdgeStrip.style.opacity = stripOp.toFixed(4);
          coverEdgeStrip.style.width = edgeW.toFixed(2) + "px";
          coverEdgeStrip.style.transform =
            "translate3d(" + stripX.toFixed(2) + "px, 0, 0) scaleY(" + ps.toFixed(5) + ")";
        } else {
          coverEdgeStrip.style.visibility = "hidden";
          coverEdgeStrip.style.opacity = "0";
        }
      }
    }
  }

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
    if (s.underNewPage && s.underNewPage.parentNode === spreadEl) {
      spreadEl.replaceChild(s.oldPageNode, s.underNewPage);
      if (savedScroll > 0) {
        const restoredScroll = s.oldPageNode.querySelector(".page-scroll");
        if (restoredScroll) restoredScroll.scrollTop = savedScroll;
      }
    }
    curlLayer.classList.remove("is-active");
    bookRig.classList.remove("is-corner-peeling");
    curlLayer.replaceChildren();
  }

  /**
   * 進行中のカールおよび 3D 表紙開閉アニメーションを即時終了してクリアする。
   * 途中割り込み時は着地予定の見開きを DOM へ確定させ、ページ取りこぼしを防ぐ。
   */
  function cancelCurl() {
    teardownCornerHover();
    clearSingleListeners();
    if (coverDoorTimer !== null) {
      window.clearTimeout(coverDoorTimer);
      coverDoorTimer = null;
    }
    if (coverDoorRafId !== null) {
      window.cancelAnimationFrame(coverDoorRafId);
      coverDoorRafId = null;
    }
    if (curlRafId !== null) {
      window.cancelAnimationFrame(curlRafId);
      curlRafId = null;
    }
    const interruptedPos = activeCurlTargetPos;
    const interruptedDoorPos = activeDoorTargetPos;
    activeCurlTargetPos = null;
    activeDoorTargetPos = null;

    clearDoorInlineStyles();
    bookRig.classList.remove("is-opening", "is-open-handoff", "is-closing", "is-closing-prep", "is-curling", "is-corner-peeling");
    coverBackSlot.replaceChildren();
    curlLayer.classList.remove("is-active");
    curlLayer.replaceChildren();

    if (interruptedPos !== null) {
      deps.mountSpread(interruptedPos);
      deps.syncStack(interruptedPos, { mode: "sync", snap: true });
    } else if (interruptedDoorPos !== null) {
      deps.mountSpread(interruptedDoorPos);
      deps.syncStack(interruptedDoorPos, { mode: "sync", snap: true });
    } else {
      coverDoor.classList.toggle("is-door-hidden", deps.isSingleMode() || deps.getCurrentPos() > 0);
    }
  }

  /**
   * カールまたは 3D ハードカバー開閉が進行中か返す。
   * @returns {boolean} アニメーション中なら true
   */
  function isAnimating() {
    return (
      activeCurlTargetPos !== null ||
      activeDoorTargetPos !== null ||
      coverDoorTimer !== null ||
      coverDoorRafId !== null ||
      curlRafId !== null
    );
  }

  /**
   * 閉じたハードカバーを専用 rAF 蝶番アニメーションで開く（Z 干渉・底面黒帯追従・チラつきなし）。
   * @param {number} targetPos 開いた後の正規見開き位置 (1, 3, 5...)
   * @param {boolean} shouldHash URL ハッシュを更新するか
   */
  function openFromCover(targetPos, shouldHash) {
    deps.ensureCoverFront();
    const targetM = deps.computeStackMetrics(targetPos);
    const closedM = deps.computeStackMetrics(0);
    const doorStack = { openM: targetM, closedRight: closedM.right };

    const backPage = deps.makeInteriorPage(targetPos, "left");
    const backCrease = el("div", "cover-back-crease");
    backCrease.setAttribute("aria-hidden", "true");
    const backStackNodes = buildCoverBackStackNodes(targetM);
    const liveLeft = deps.makeInteriorPage(targetPos, "left");
    const liveRight = targetPos + 1 <= deps.getPageCount() ? deps.makeInteriorPage(targetPos + 1, "right") : deps.makeInteriorPage(deps.getPageCount() + 1, "right");

    coverBackSlot.style.setProperty("--door-back-stack", targetM.left + "px");
    coverBackSlot.style.setProperty("--door-back-bot-h", targetM.bottomLeft + "px");
    coverBackSlot.replaceChildren.apply(coverBackSlot, [backPage].concat(backStackNodes, [backCrease]));
    spreadEl.replaceChildren(liveLeft, liveRight);
    coverDoor.classList.remove("is-door-hidden");

    const metrics = measureDoorMetrics();
    bookRig.classList.add("is-opening");
    bookRig.classList.remove("is-closed");
    // 左小口変数は裏で目標値へ揃えておき、着地ハンドオフ時に 0px 差で引き継ぐ
    const rootStyle = document.documentElement.style;
    rootStyle.setProperty("--stack-left", targetM.left + "px");
    rootStyle.setProperty("--bottom-left-h", targetM.bottomLeft + "px");
    // フレーム 0 を静止閉状態と 0.00px 一致させ、裏面ページも透明状態で GPU へ事前アップロード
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

      // まず下層のライブ左ページ＋左小口を表示してから 1 フレーム後にドアを伏せ、空白チラつきを完全防止
      applyDoorFrame(1, metrics, doorStack);
      bookRig.classList.add("is-open-handoff");
      coverDoorRafId = window.requestAnimationFrame(function () {
        coverDoorRafId = null;
        activeDoorTargetPos = null;
        bookRig.classList.remove("is-opening", "is-open-handoff");
        coverDoor.classList.add("is-door-hidden");
        clearDoorInlineStyles();
        coverBackSlot.replaceChildren();
        deps.commitStack(targetPos, true);
      });
    }

    coverDoorRafId = window.requestAnimationFrame(stepOpen);
  }

  /**
   * 開いた見開きからハードカバーを専用 rAF 蝶番アニメーションで閉じる（ライブ左頁＋累積左右小口を滑らか収束）。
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

    const prevPos = deps.getCurrentPos();
    const prevM = deps.computeStackMetrics(prevPos);
    const closedM = deps.computeStackMetrics(0);
    const doorStack = { openM: prevM, closedRight: closedM.right };

    const leftScroll = leftChild.querySelector(".page-scroll");
    const savedLeftScroll = leftScroll ? leftScroll.scrollTop : 0;

    const backCrease = el("div", "cover-back-crease");
    backCrease.setAttribute("aria-hidden", "true");
    const backStackNodes = buildCoverBackStackNodes(prevM);
    // 描画済みの実 DOM 左ページと累積左小口を表紙裏へ直接移設し、開始時の瞬間消失と再デコード閃光を排除
    coverBackSlot.style.setProperty("--door-back-stack", prevM.left + "px");
    coverBackSlot.style.setProperty("--door-back-bot-h", prevM.bottomLeft + "px");
    coverBackSlot.replaceChildren.apply(coverBackSlot, [leftChild].concat(backStackNodes, [backCrease]));
    coverDoor.classList.remove("is-door-hidden");
    if (savedLeftScroll > 0 && leftScroll) leftScroll.scrollTop = savedLeftScroll;

    const metrics = measureDoorMetrics();
    bookRig.classList.add("is-closing", "is-closed");
    // フレーム 0 を静止開状態と 0.00px 一致させ、前表紙を透明状態で GPU へ事前ウォーム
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
      bookRig.classList.remove("is-closing");
      clearDoorInlineStyles();
      coverBackSlot.replaceChildren();
      spreadEl.replaceChildren();
      deps.commitStack(0, true);
    }

    coverDoorRafId = window.requestAnimationFrame(stepClose);
  }

  /**
   * 見開きカール用 DOM レイヤーと幾何セッションを組み立てる（ホバー角めくり・本めくり共通）。
   * @param {"next"|"prev"} dir 進行方向
   * @param {HTMLElement} oldPageNode めくられる元のページ（ライブ DOM）
   * @param {HTMLElement} flapBackNode 巻き上がった裏面に見せる次ページ
   * @param {HTMLElement|null} underNewPage ホバー終了時に元へ戻す背面ページ参照
   * @param {number} prevPos めくり開始前の正規位置
   * @param {number} targetPos 完了後の正規位置
   * @param {number} [savedScrollTop] 元ページのスクロール位置 (px)
   * @returns {Object|null} カールセッション（幅不足時は null）
   */
  function buildCurlSession(dir, oldPageNode, flapBackNode, underNewPage, prevPos, targetPos, savedScrollTop) {
    const rect = spreadWrap.getBoundingClientRect();
    const totalW = rect.width;
    const totalH = rect.height;
    const W = totalW / 2;
    const H = totalH;
    if (W < 40 || H < 40) return null;

    const prevM = deps.computeStackMetrics(prevPos);
    const targetM = deps.computeStackMetrics(targetPos);
    const rootCs = window.getComputedStyle(document.documentElement);
    const stackScale = readCssPx(rootCs, "--stack-scale", 1);
    const sStart = (dir === "next" ? prevM.right : prevM.left) * stackScale;
    const bStart = dir === "next" ? prevM.bottomRight : prevM.bottomLeft;

    const keepSlot = el("div", "curl-slot");
    keepSlot.style.width = W + "px";
    keepSlot.style.left = dir === "next" ? W + "px" : "0px";
    const keepUnder = el("div", "curl-under " + (dir === "next" ? "curl-under-right" : "curl-under-left"));
    keepUnder.setAttribute("aria-hidden", "true");
    const keepCrease = el("div", "curl-crease " + (dir === "next" ? "curl-crease-right" : "curl-crease-left"));
    keepCrease.setAttribute("aria-hidden", "true");
    oldPageNode.style.width = W + "px";
    oldPageNode.style.height = H + "px";
    keepSlot.appendChild(keepUnder);
    keepSlot.appendChild(oldPageNode);
    keepSlot.appendChild(keepCrease);

    const flap = el("div", "curl-flap");
    flap.style.width = W + "px";
    flap.style.height = H + "px";
    flap.style.left = dir === "prev" ? W + "px" : "0px";
    const flapUnder = el("div", "curl-under " + (dir === "next" ? "curl-under-left" : "curl-under-right"));
    flapUnder.setAttribute("aria-hidden", "true");
    flapUnder.style.opacity = "0";
    const flapCrease = el("div", "curl-crease " + (dir === "next" ? "curl-crease-left" : "curl-crease-right"));
    flapCrease.setAttribute("aria-hidden", "true");
    flapBackNode.style.width = W + "px";
    flapBackNode.style.height = H + "px";
    flap.appendChild(flapUnder);
    flap.appendChild(flapBackNode);
    flap.appendChild(flapCrease);

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const canvasW = Math.max(1, Math.round(totalW * dpr));
    const canvasH = Math.max(1, Math.round(totalH * dpr));

    const shadowCanvas = document.createElement("canvas");
    shadowCanvas.className = "curl-canvas";
    shadowCanvas.width = canvasW;
    shadowCanvas.height = canvasH;
    const shadowCtx = shadowCanvas.getContext("2d");
    if (shadowCtx) shadowCtx.scale(dpr, dpr);

    const lightCanvas = document.createElement("canvas");
    lightCanvas.className = "curl-canvas";
    lightCanvas.width = canvasW;
    lightCanvas.height = canvasH;
    const lightCtx = lightCanvas.getContext("2d");
    if (lightCtx) lightCtx.scale(dpr, dpr);

    curlLayer.replaceChildren(keepSlot, shadowCanvas, flap, lightCanvas);
    curlLayer.classList.add("is-active");
    if (savedScrollTop > 0) {
      const outScroll = oldPageNode.querySelector(".page-scroll");
      if (outScroll) outScroll.scrollTop = savedScrollTop;
    }

    return {
      dir: dir,
      oldPageNode: oldPageNode,
      flapBackNode: flapBackNode,
      underNewPage: underNewPage,
      prevPos: prevPos,
      targetPos: targetPos,
      prevM: prevM,
      targetM: targetM,
      totalW: totalW,
      totalH: totalH,
      W: W,
      H: H,
      dpr: dpr,
      sStart: sStart,
      bStart: bStart,
      keepSlot: keepSlot,
      flap: flap,
      flapUnder: flapUnder,
      shadowCtx: shadowCtx,
      lightCtx: lightCtx,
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
    const dir = s.dir;
    const W = s.W;
    const H = s.H;
    const alpha = CURL_MAX_ANGLE_RAD * Math.pow(1 - u, 1.25);

    // 実ページの可視角（小口・下端小口の内縁）を原点として折り目を走らせ、位置ズレと浮きはみ出しを根絶
    const xStart = dir === "next" ? 2 * W - s.sStart : s.sStart;
    const yStart = H - s.bStart;
    const ax = xStart + (W - xStart) * u;
    const ay = yStart + (H - yStart) * u;
    const nx = dir === "next" ? Math.cos(alpha) : -Math.cos(alpha);
    const ny = Math.sin(alpha);

    const keepRect =
      dir === "next"
        ? [[W, 0], [2 * W, 0], [2 * W, H], [W, H]]
        : [[0, 0], [W, 0], [W, H], [0, H]];

    // ホバー〜離陸直後は可視ページ角へ 0.0px 一致させ、中盤以降に反対側着地用の全幅へ滑らか展開
    const edgeRelax = isHover ? 0 : smoothstep(0.2, 0.72, u);
    const insetX = s.sStart * (1 - edgeRelax);
    const insetY = s.bStart * (1 - edgeRelax);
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
      const keepLocal = keepSpread.map(function (pt) {
        return [dir === "next" ? pt[0] - W : pt[0], pt[1]];
      });
      s.keepSlot.style.visibility = "";
      s.keepSlot.style.clipPath = toCssPolygon(keepLocal);
    } else {
      s.keepSlot.style.visibility = "hidden";
    }

    const flapLocal = liftSpread.map(function (pt) {
      return [dir === "next" ? 2 * W - pt[0] : W - pt[0], pt[1]];
    });
    s.flap.style.clipPath = toCssPolygon(flapLocal);

    // 厳密な 2D 鏡映 × 裏面反転 = 純粋剛体回転＋平行移動 (det = +1)
    const a = 2 * nx * nx - 1;
    const b = 2 * nx * ny;
    const c = -2 * nx * ny;
    const d = 1 - 2 * ny * ny;
    const dotA = ax * nx + ay * ny;
    const mirrorX = dir === "next" ? 2 * W : W;
    const tx = (1 - 2 * nx * nx) * mirrorX + 2 * nx * dotA - (dir === "prev" ? W : 0);
    const ty = -2 * nx * ny * mirrorX + 2 * ny * dotA;
    s.flap.style.transform =
      "matrix(" +
      a.toFixed(5) + "," +
      b.toFixed(5) + "," +
      c.toFixed(5) + "," +
      d.toFixed(5) + "," +
      tx.toFixed(2) + "," +
      ty.toFixed(2) + ")";

    // 着地直前 (raw=0.82..0.98) のみフラップ背面の下敷き羊皮紙を滑らかに立ち上げ、破れ欠けの色スナップを防止
    s.flapUnder.style.opacity = isHover ? "0" : smoothstep(0.82, 0.98, raw).toFixed(4);

    if (!isHover) {
      // 左右小口・下端小口の厚みをカール進行と同期させ、ホバー接続時／完了時の縁段差ポップを防止
      const rootStyle = document.documentElement.style;
      const depMix = smoothstep(0.2, 0.58, u);
      const landMix = smoothstep(0.55, 0.96, u);
      const leftMix = dir === "next" ? landMix : depMix;
      const rightMix = dir === "next" ? depMix : landMix;
      rootStyle.setProperty("--stack-left", (s.prevM.left + (s.targetM.left - s.prevM.left) * leftMix).toFixed(2) + "px");
      rootStyle.setProperty("--stack-right", (s.prevM.right + (s.targetM.right - s.prevM.right) * rightMix).toFixed(2) + "px");
      rootStyle.setProperty("--bottom-left-h", (s.prevM.bottomLeft + (s.targetM.bottomLeft - s.prevM.bottomLeft) * leftMix).toFixed(2) + "px");
      rootStyle.setProperty("--bottom-right-h", (s.prevM.bottomRight + (s.targetM.bottomRight - s.prevM.bottomRight) * rightMix).toFixed(2) + "px");
    }

    if (s.shadowCtx || s.lightCtx) {
      let curlExtent = 0;
      const reflected = liftSpread.map(function (pt) {
        const dist = (pt[0] - ax) * nx + (pt[1] - ay) * ny;
        if (dist > curlExtent) curlExtent = dist;
        return [pt[0] - 2 * dist * nx, pt[1] - 2 * dist * ny];
      });
      const intensity = computeCurlIntensity(u);
      if (s.shadowCtx) drawFlapShadow(s.shadowCtx, s.totalW, s.totalH, reflected, intensity, curlExtent, dir, s.dpr);
      if (s.lightCtx) drawCurlLighting(s.lightCtx, s.totalW, s.totalH, ax, ay, nx, ny, liftSpread, reflected, intensity, curlExtent);
    }

    s.u = u;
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

    const startTime = performance.now();

    function frame(now) {
      const elapsedFrac = Math.max(0, Math.min(1, (now - startTime) / durationMs));
      const raw = tStart + (1 - tStart) * elapsedFrac;
      const u = elapsedFrac <= 0 ? startU : (elapsedFrac >= 1 ? 1 : easeInOutWeighted(raw));

      renderCurlFrame(session, u, raw, false);

      if (elapsedFrac < 1) {
        curlRafId = window.requestAnimationFrame(frame);
      } else {
        curlRafId = null;
        activeCurlTargetPos = null;
        // デコード済みの実 DOM ノードをそのまま再利用し、画像の再デコード閃光をゼロにする
        session.flapBackNode.style.width = "";
        session.flapBackNode.style.height = "";
        const underStay = session.dir === "next" ? spreadEl.children[1] : spreadEl.children[0];
        if (underStay) {
          if (session.dir === "next") {
            spreadEl.replaceChildren(session.flapBackNode, underStay);
          } else {
            spreadEl.replaceChildren(underStay, session.flapBackNode);
          }
        } else {
          deps.mountSpread(session.targetPos);
        }
        curlLayer.classList.remove("is-active");
        bookRig.classList.remove("is-curling");
        curlLayer.replaceChildren();
        deps.commitStack(session.targetPos, true);

        // ポインターが角ボタン上に留まっている場合は一拍置いて新ページの角を優しくめくり上げる
        if (hoveredCornerDir !== null && !deps.isSingleMode()) {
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

    frame(startTime);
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
   * デスクトップ見開きの右下／左下角ホバー時に、実ページを使った角カールプレビューを開始する。
   * @param {"next"|"prev"} dir ホバー方向
   */
  function startCornerHoverPreview(dir) {
    if (deps.isSingleMode() || isAnimating()) return;
    if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const curPos = deps.getCurrentPos();
    const max = deps.maxPos();
    // 表紙上・最終見開きの次へ・p.01 の左角（硬質ハードカバー裏）では紙めくりホバーを出さない
    if (curPos <= 0) return;
    if (dir === "next" && curPos >= max) return;
    if (dir === "prev" && curPos <= 1) return;

    const targetPos = dir === "next" ? curPos + 2 : curPos - 2;
    if (hoverSession && hoverSession.dir === dir && hoverSession.targetPos === targetPos) {
      const span = Math.max(1, hoverSession.W - hoverSession.sStart);
      const hoverTargetU = Math.min(0.19, Math.max(0.11, 80 / span));
      animateCornerHoverTo(hoverTargetU, 220);
      return;
    }

    teardownCornerHover();
    if (spreadEl.children.length < 2) return;

    const oldPageNode = dir === "next" ? spreadEl.children[1] : spreadEl.children[0];
    oldPageNode.classList.remove("is-flash");
    const departingScroll = oldPageNode.querySelector(".page-scroll");
    const savedScrollTop = departingScroll ? departingScroll.scrollTop : 0;

    const pageCount = deps.getPageCount();
    const newLeft = deps.makeInteriorPage(targetPos, "left");
    const newRight = targetPos + 1 <= pageCount ? deps.makeInteriorPage(targetPos + 1, "right") : deps.makeInteriorPage(pageCount + 1, "right");
    const underNewPage = dir === "next" ? newRight : newLeft;
    const flapBackNode = dir === "next" ? newLeft : newRight;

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
   * 2 ページ見開き用の右下角（次へ）／左下角（前へ）カールアニメーションを再生する。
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
      isAnimating: isAnimating,
      setCornerHover: setCornerHover,
      consumeCornerHover: consumeCornerHover,
      openFromCover: openFromCover,
      closeToCover: closeToCover,
      playSpreadCurl: playSpreadCurl,
      continueSpreadCurl: continueSpreadCurl,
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
