/**
 * @fileoverview トースト通知・タブ切替・3 ドットローダー等の共通 UI 部品ヘルパー。
 */

import { TOAST_AUTO_DISMISS_MS, TOAST_LEAVE_FALLBACK_MS } from "./constants.js";
import { els } from "./dom.js";

// ==================== 共通 UI 部品関数 ====================

/**
 * 画面右下へトースト通知を表示し、一定時間後にアニメーション付きで消去する。
 * @param {string} message 通知メッセージ
 * @param {"success" | "warn" | "error"} [variant] 通知スタイル種別
 */
export function showToast(message, variant) {
  if (!els.toastContainer) {
    return;
  }
  const toast = document.createElement("div");
  toast.className = "toast " + (variant || "success");
  toast.setAttribute("role", "alert");

  const msg = document.createElement("div");
  msg.className = "toast-message";
  msg.textContent = message;

  let autoTimer = null;

  /**
   * トースト DOM が接続中の場合のみ安全に削除する。
   */
  function removeSafely() {
    if (toast.isConnected) {
      toast.remove();
    }
  }

  /**
   * トースト要素を二重終了を防ぎつつ安全に閉じる。
   */
  function dismissToast() {
    if (!toast.isConnected || toast.dataset.closing === "1") {
      return;
    }
    toast.dataset.closing = "1";
    if (autoTimer !== null) {
      window.clearTimeout(autoTimer);
      autoTimer = null;
    }
    const reducedMotion =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reducedMotion) {
      toast.remove();
      return;
    }
    toast.addEventListener("animationend", removeSafely, { once: true });
    toast.classList.add("is-leaving");
    window.setTimeout(removeSafely, TOAST_LEAVE_FALLBACK_MS);
  }

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "toast-close";
  closeBtn.setAttribute("aria-label", "閉じる");
  closeBtn.textContent = "×";
  closeBtn.addEventListener("click", dismissToast);

  toast.appendChild(msg);
  toast.appendChild(closeBtn);
  els.toastContainer.appendChild(toast);

  autoTimer = window.setTimeout(dismissToast, TOAST_AUTO_DISMISS_MS);
}

/**
 * 画面上部のタブを切り替える。
 * @param {"launch" | "pak_mods"} tabId 表示対象タブ識別子
 */
export function switchTab(tabId) {
  const wraps = els.navTabWraps;
  for (let i = 0; i < wraps.length; i++) {
    const wrap = wraps[i];
    const active = wrap.getAttribute("data-tab-wrap") === tabId;
    wrap.classList.toggle("is-active", active);
    const btn = wrap.querySelector(".nav-tab");
    if (btn) {
      btn.setAttribute("aria-selected", active ? "true" : "false");
    }
  }
  const panels = els.tabPanels;
  for (let j = 0; j < panels.length; j++) {
    const panel = panels[j];
    panel.classList.toggle("is-active", panel.id === "tab-" + tabId);
  }
}

/**
 * 3 つのネオブルータリズム方形ドットが跳ねるローディング要素を生成する。
 * @param {"is-sm" | "is-lg" | ""} sizeClass サイズ修飾クラス
 * @returns {HTMLSpanElement} 3 ドットローダー DOM
 */
export function createThreeDotLoader(sizeClass) {
  const wrap = document.createElement("span");
  wrap.className = sizeClass ? "pak-loading-dots " + sizeClass : "pak-loading-dots";
  wrap.setAttribute("aria-hidden", "true");
  for (let i = 0; i < 3; i++) {
    wrap.appendChild(document.createElement("span"));
  }
  return wrap;
}

/**
 * 3 ドットローダー用の冪等キャッシュ属性を解除してプレーンテキストを設定する。
 * @param {HTMLElement | null} el 描画先要素
 * @param {string} text 表示するテキスト
 */
export function setPlainText(el, text) {
  if (!el) {
    return;
  }
  delete el.dataset.dotsLabel;
  delete el.dataset.dotsSize;
  if (el.textContent !== text || el.querySelector(".pak-loading-dots")) {
    el.textContent = text;
  }
}

/**
 * 指定要素へテキストと 3 ドットローディングアニメーションを冪等に描画する。
 * 同一ラベル・同一サイズのアニメーションが既に動作中の場合は DOM を再構築しない。
 * @param {HTMLElement | null} el 描画先要素
 * @param {string} labelText 表示ラベル
 * @param {"is-sm" | "is-lg" | ""} sizeClass ドットサイズ修飾クラス
 */
export function setLabelWithDots(el, labelText, sizeClass) {
  if (!el) {
    return;
  }
  const normalizedLabel = labelText || "";
  const normalizedSize = sizeClass || "";
  if (
    el.dataset.dotsLabel === normalizedLabel &&
    el.dataset.dotsSize === normalizedSize &&
    el.querySelector(".pak-loading-dots")
  ) {
    return;
  }
  el.textContent = "";
  if (normalizedLabel) {
    el.appendChild(document.createTextNode(normalizedLabel));
  }
  el.appendChild(createThreeDotLoader(normalizedSize));
  el.dataset.dotsLabel = normalizedLabel;
  el.dataset.dotsSize = normalizedSize;
}
