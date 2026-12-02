/**
 * @fileoverview DOM 要素キャッシュ・フォーム読み書き・トースト通知・整形ユーティリティ。
 */

import { TOAST_AUTO_DISMISS_MS, TOAST_LEAVE_FALLBACK_MS } from "./constants.js";

/** ID 指定 DOM 要素の高速参照用キャッシュ。 */
const domCache = new Map();

/**
 * 指定 ID の DOM 要素をキャッシュ経由で取得する。
 * @param {string} id 要素 ID
 * @returns {HTMLElement | null} 取得した要素（未存在時は null）
 */
export function byId(id) {
  const cached = domCache.get(id);
  if (cached && cached.isConnected) {
    return cached;
  }
  const el = document.getElementById(id);
  if (el) {
    domCache.set(id, el);
  } else if (cached) {
    domCache.delete(id);
  }
  return el;
}

/**
 * 指定 ID フォーム要素の文字列値を安全に取得する。
 * @param {string} id 要素 ID
 * @param {string} [fallback] 未存在時の既定値
 * @returns {string} 入力値文字列
 */
export function getValueById(id, fallback) {
  const el = byId(id);
  return el && "value" in el ? String(el.value) : (fallback || "");
}

/**
 * 指定 ID チェックボックス要素のチェック状態を安全に取得する。
 * @param {string} id 要素 ID
 * @returns {boolean} チェック状態
 */
export function getCheckedById(id) {
  const el = byId(id);
  return Boolean(el && "checked" in el && el.checked);
}

/**
 * 指定 ID フォーム要素の値を安全に設定する。
 * @param {string} id 要素 ID
 * @param {string} value 設定する文字列値
 */
export function setValueById(id, value) {
  const el = byId(id);
  if (el && "value" in el) {
    el.value = value;
  }
}

/**
 * 指定 ID チェックボックス要素のチェック状態を安全に設定する。
 * @param {string} id 要素 ID
 * @param {boolean} checked 設定するチェック状態
 */
export function setCheckedById(id, checked) {
  const el = byId(id);
  if (el && "checked" in el) {
    el.checked = Boolean(checked);
  }
}

/**
 * 指定 ID 要素のテキスト内容を安全に設定する。
 * @param {string} id 要素 ID
 * @param {string} text 表示文字列
 */
export function setTextById(id, text) {
  const el = byId(id);
  if (el) {
    el.textContent = text;
  }
}

/**
 * 指定 ID 要素の `style.display` を安全に設定する。
 * @param {string} id 要素 ID
 * @param {string} displayValue CSS display 値
 */
export function setDisplayById(id, displayValue) {
  const el = byId(id);
  if (el) {
    el.style.display = displayValue;
  }
}

/**
 * 指定 ID 要素へ安全にイベントリスナーを登録する。
 * @param {string} id 要素 ID
 * @param {string} eventName イベント名
 * @param {EventListener} handler イベントハンドラー
 */
export function onById(id, eventName, handler) {
  const el = byId(id);
  if (el) {
    el.addEventListener(eventName, handler);
  }
}

/**
 * 右下にネオブルータリスト形式のトースト通知を表示する。
 * @param {string} message 表示メッセージ
 * @param {"success" | "warn" | "error"} [type] 通知種別
 */
export function showToast(message, type) {
  const container = byId("toastContainer");
  if (!container) return;
  const toast = document.createElement("div");
  toast.className = "toast " + (type || "success");

  let autoDismissTimer = null;
  let fallbackTimer = null;

  /**
   * トースト DOM をタイマー解放と併せて即座に削除する。
   */
  function removeNow() {
    if (fallbackTimer !== null) {
      window.clearTimeout(fallbackTimer);
      fallbackTimer = null;
    }
    if (toast.parentNode) {
      toast.parentNode.removeChild(toast);
    }
  }

  /**
   * トーストを退場アニメーション付きで破棄する。
   */
  function dismissToast() {
    if (toast.dataset.closing === "1") return;
    toast.dataset.closing = "1";
    if (autoDismissTimer !== null) {
      window.clearTimeout(autoDismissTimer);
      autoDismissTimer = null;
    }
    if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      removeNow();
      return;
    }
    toast.addEventListener("animationend", removeNow, { once: true });
    toast.classList.add("is-leaving");
    fallbackTimer = window.setTimeout(removeNow, TOAST_LEAVE_FALLBACK_MS);
  }

  const msgSpan = document.createElement("span");
  msgSpan.className = "toast-msg";
  msgSpan.textContent = String(message || "");

  const closeBtn = document.createElement("button");
  closeBtn.type = "button";
  closeBtn.className = "toast-close";
  closeBtn.textContent = "×";
  closeBtn.addEventListener("click", dismissToast);

  toast.appendChild(msgSpan);
  toast.appendChild(closeBtn);
  container.appendChild(toast);

  autoDismissTimer = window.setTimeout(dismissToast, TOAST_AUTO_DISMISS_MS);
}

/**
 * ファイルパス文字列から末尾のファイル名のみを取り出す。
 * @param {string} pathStr パス文字列
 * @returns {string} 抽出されたファイル名
 */
export function extractFileName(pathStr) {
  if (!pathStr) return "";
  const parts = pathStr.replace(/\\/g, "/").split("/");
  return parts[parts.length - 1] || "";
}

/**
 * バイト数を人間が読みやすい単位 (B / KiB / MiB) へ整形する。
 * @param {number | null | undefined} bytes バイト数
 * @returns {string} 整形済みサイズ文字列
 */
export function formatUpdateBytes(bytes) {
  if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes <= 0) return "";
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KiB";
  return (bytes / (1024 * 1024)).toFixed(2) + " MiB";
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
  if (!el) return;
  delete el.dataset.dotsLabel;
  delete el.dataset.dotsSize;
  if (el.textContent !== text || el.querySelector(".pak-loading-dots")) {
    el.textContent = text;
  }
}

/**
 * 指定要素へテキストと 3 ドットローディングアニメーションを冪等に描画する。
 * @param {HTMLElement | null} el 描画先要素
 * @param {string} labelText 表示ラベル
 * @param {"is-sm" | "is-lg" | ""} sizeClass ドットサイズ修飾クラス
 */
export function setLabelWithDots(el, labelText, sizeClass) {
  if (!el) return;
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

/**
 * ウィンドウのフォーカスおよび可視状態から無限アニメーション停止クラスを同期する。
 */
export function syncWindowActivityState() {
  if (!document.body) {
    return;
  }
  const isInactive = Boolean(document.hidden || !document.hasFocus());
  document.body.classList.toggle("is-window-inactive", isInactive);
}
