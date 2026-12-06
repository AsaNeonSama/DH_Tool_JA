/**
 * @fileoverview 古羊皮紙の決定論的ランダム縁破損（clip-path）と見開き対称シミ変調。
 */
(function (root) {
  "use strict";

  const NS = (root.DHWiki = root.DHWiki || {});

  /* ===================================================================
     1. 擬似乱数・エッジ生成・質感変調関数
     =================================================================== */

  /**
   * ページ番号ごとに再現性のある擬似乱数生成器（Mulberry32）を返す。
   * @param {number} seed 32-bit 初期シード
   * @returns {function(): number} 0..1 未満の乱数関数
   */
  function mulberry32(seed) {
    let a = seed >>> 0;
    return function () {
      a = (a + 0x6d2b79f5) >>> 0;
      let t = Math.imul(a ^ (a >>> 15), 1 | a);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  /**
   * 1 辺ぶんの微細な毛羽立ちと非対称な破れノッチの `(t%, depthPx)` 列を O(n) で生成する。
   * @param {function(): number} rng 乱数関数
   * @param {number} startPct 開始位置 (%)
   * @param {number} endPct 終了位置 (%)
   * @param {number} baseSteps 基準ステップ数
   * @param {number} notchCount 破れ欠けの個数
   * @param {number} minDepth 欠け最小深さ (px)
   * @param {number} maxDepth 欠け最大深さ (px)
   * @param {number} jitterPx 通常辺のゆらぎ最大値 (px)
   * @returns {Array<[number, number]>} 昇順ソート済み `(pos%, depthPx)` 配列
   */
  function buildDeckleEdgeSamples(rng, startPct, endPct, baseSteps, notchCount, minDepth, maxDepth, jitterPx) {
    const span = endPct - startPct;
    const notches = [];
    if (notchCount > 0 && span > 18) {
      const margin = 4;
      const band = (span - margin * 2) / notchCount;
      for (let i = 0; i < notchCount; i += 1) {
        const halfW = 0.85 + rng() * 1.45;
        const lo = startPct + margin + band * i + halfW;
        const hi = startPct + margin + band * (i + 1) - halfW;
        if (hi <= lo) continue;
        const center = lo + rng() * (hi - lo);
        const depth = minDepth + rng() * (maxDepth - minDepth);
        const skew = (rng() - 0.5) * halfW * 0.65;
        const hasJag = rng() > 0.42;
        notches.push({
          left: center - halfW,
          right: center + halfW,
          peakA: center + skew,
          depthA: depth,
          hasJag: hasJag,
          peakB: center + skew + (skew >= 0 ? -halfW * 0.36 : halfW * 0.36),
          depthB: depth * (0.48 + rng() * 0.32),
        });
      }
    }

    const pts = [];
    let ni = 0;
    for (let i = 0; i <= baseSteps; i += 1) {
      const p = startPct + (span * i) / baseSteps + (i > 0 && i < baseSteps ? (rng() - 0.5) * (span / baseSteps) * 0.35 : 0);
      while (ni < notches.length && notches[ni].right < p) {
        const n = notches[ni];
        pts.push([n.left, 0.6 + rng() * 1.1]);
        if (n.hasJag && n.peakB < n.peakA) pts.push([n.peakB, n.depthB]);
        pts.push([n.peakA, n.depthA]);
        if (n.hasJag && n.peakB >= n.peakA) pts.push([n.peakB, n.depthB]);
        pts.push([n.right, 0.5 + rng() * 1.1]);
        ni += 1;
      }
      if (ni < notches.length && p >= notches[ni].left - 0.4 && p <= notches[ni].right + 0.4) {
        continue;
      }
      pts.push([p, rng() * jitterPx]);
    }
    while (ni < notches.length) {
      const n = notches[ni];
      pts.push([n.left, 0.6 + rng() * 1.1]);
      if (n.hasJag && n.peakB < n.peakA) pts.push([n.peakB, n.depthB]);
      pts.push([n.peakA, n.depthA]);
      if (n.hasJag && n.peakB >= n.peakA) pts.push([n.peakB, n.depthB]);
      pts.push([n.right, 0.5 + rng() * 1.1]);
      ni += 1;
    }
    return pts;
  }

  /**
   * ページ番号・左右配置ごとに固有のランダムな羊皮紙エッジ `clip-path` を生成する。
   * 背表紙側の辺は常に直線に保ち、見開き中央に隙間ができないようにする。
   * @param {number} pageNo 1 始まりのページ番号
   * @param {"left"|"right"} side 左右配置
   * @returns {string} CSS `polygon(...)` 値
   */
  function buildDeckleClipPath(pageNo, side) {
    const seed = Math.imul(pageNo + 23, 2654435761) ^ (side === "left" ? 0x9e3779b9 : 0x85ebca6b);
    const rng = mulberry32(seed);

    const topNotches = 1 + (rng() > 0.36 ? 1 : 0);
    const sideNotches = 2 + (rng() > 0.34 ? 1 : 0) + (rng() > 0.8 ? 1 : 0);
    const botNotches = 1 + (rng() > 0.4 ? 1 : 0);

    const cTop = (1.8 + rng() * 3.2).toFixed(1);
    const cBot = (1.8 + rng() * 2.8).toFixed(1);
    const out = [];

    if (side === "left") {
      // 上辺: 左上角 → 右上背表紙 (100% 0px)
      out.push(cTop + "px " + (1.2 + rng() * 2.2).toFixed(1) + "px");
      const top = buildDeckleEdgeSamples(rng, 5, 92, 13, topNotches, 3.6, 8.2, 2.2);
      for (let i = 0; i < top.length; i += 1) {
        out.push(top[i][0].toFixed(2) + "% " + top[i][1].toFixed(1) + "px");
      }
      out.push("100% 0px");
      out.push("100% 100%");

      // 下辺: 右下背表紙 → 左下角
      const bot = buildDeckleEdgeSamples(rng, 8, 92, 12, botNotches, 3.5, 7.6, 2.2);
      for (let i = bot.length - 1; i >= 0; i -= 1) {
        out.push(bot[i][0].toFixed(2) + "% calc(100% - " + bot[i][1].toFixed(1) + "px)");
      }
      out.push(cBot + "px calc(100% - " + (1.4 + rng() * 2.2).toFixed(1) + "px)");

      // 左外辺: 下 → 上
      const edge = buildDeckleEdgeSamples(rng, 6, 91, 16, sideNotches, 4.2, 9.6, 2.6);
      for (let i = edge.length - 1; i >= 0; i -= 1) {
        out.push(edge[i][1].toFixed(1) + "px " + edge[i][0].toFixed(2) + "%");
      }
    } else {
      // 上辺: 左上背表紙 (0px 0px) → 右上角
      out.push("0px 0px");
      const top = buildDeckleEdgeSamples(rng, 8, 95, 13, topNotches, 3.6, 8.2, 2.2);
      for (let i = 0; i < top.length; i += 1) {
        out.push(top[i][0].toFixed(2) + "% " + top[i][1].toFixed(1) + "px");
      }
      out.push("calc(100% - " + cTop + "px) " + (1.2 + rng() * 2.2).toFixed(1) + "px");

      // 右外辺: 上 → 下
      const edge = buildDeckleEdgeSamples(rng, 6, 91, 16, sideNotches, 4.2, 9.6, 2.6);
      for (let i = 0; i < edge.length; i += 1) {
        out.push("calc(100% - " + edge[i][1].toFixed(1) + "px) " + edge[i][0].toFixed(2) + "%");
      }
      out.push("calc(100% - " + cBot + "px) calc(100% - " + (1.4 + rng() * 2.2).toFixed(1) + "px)");

      // 下辺: 右下角 → 左下背表紙 (0px 100%)
      const bot = buildDeckleEdgeSamples(rng, 8, 92, 12, botNotches, 3.5, 7.6, 2.2);
      for (let i = bot.length - 1; i >= 0; i -= 1) {
        out.push(bot[i][0].toFixed(2) + "% calc(100% - " + bot[i][1].toFixed(1) + "px)");
      }
      out.push("0px 100%");
    }

    return "polygon(" + out.join(", ") + ")";
  }

  /**
   * ページ要素へ固有のランダム縁破損・染み位置・繊維ノイズ位置を適用する。
   * @param {HTMLElement} sec ページ section 要素
   * @param {number} pageNo 1 始まりのページ番号
   * @param {"left"|"right"} side 左右配置
   */
  function applyParchmentVariation(sec, pageNo, side) {
    sec.style.clipPath = buildDeckleClipPath(pageNo, side);

    const rng = mulberry32(Math.imul(pageNo + 97, 1597334677) ^ (side === "left" ? 0x517cc1b7 : 0x27d4eb2f));
    // 見開きペア（左右）で地色の濃さを共有し、片側だけ暗く変色して見える現象を防ぐ
    const spreadIdx = Math.floor(Math.max(0, pageNo - 1) / 2);
    const spreadRng = mulberry32(Math.imul(spreadIdx + 31, 2246822519));
    const st = sec.style;
    st.setProperty("--sx1", (16 + rng() * 68).toFixed(1) + "%");
    st.setProperty("--sy1", (12 + rng() * 32).toFixed(1) + "%");
    st.setProperty("--so1", (0.048 + rng() * 0.044).toFixed(3));
    st.setProperty("--sx2", (16 + rng() * 68).toFixed(1) + "%");
    st.setProperty("--sy2", (56 + rng() * 32).toFixed(1) + "%");
    st.setProperty("--so2", (0.045 + rng() * 0.042).toFixed(3));
    st.setProperty("--sx3", (18 + rng() * 64).toFixed(1) + "%");
    st.setProperty("--sy3", (20 + rng() * 60).toFixed(1) + "%");
    st.setProperty("--nx", Math.round(rng() * 320) + "px");
    st.setProperty("--ny", Math.round(rng() * 320) + "px");
    st.setProperty("--fx", Math.round(rng() * 420) + "px");
    st.setProperty("--fy", Math.round(rng() * 420) + "px");
    st.setProperty("--age-tint", (spreadRng() * 0.014).toFixed(3));
  }

  /* ===================================================================
     2. モジュール公開
     =================================================================== */

  NS.parchment = Object.freeze({
    mulberry32: mulberry32,
    buildDeckleClipPath: buildDeckleClipPath,
    applyParchmentVariation: applyParchmentVariation,
  });
})(typeof globalThis !== "undefined" ? globalThis : window);
