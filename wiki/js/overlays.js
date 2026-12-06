/**
 * @fileoverview 画像拡大ライトボックス・トースト通知・クリップボードコピー制御。
 */
(function (root) {
  "use strict";

  /* ===================================================================
     1. 依存参照
     =================================================================== */

  const NS = (root.DHWiki = root.DHWiki || {});
  const TOAST_MS = NS.CONSTS.TOAST_MS;

  /* ===================================================================
     2. オーバーレイ制御器生成
     =================================================================== */

  /**
   * ライトボックス・トースト・コピー機能の制御器を生成する。
   * @param {
   *   lb: HTMLElement,
   *   lbImg: HTMLImageElement,
   *   lbCap: HTMLElement,
   *   lbClose: HTMLElement,
   *   toastEl: HTMLElement
   * } els DOM 要素群
   * @returns {
   *   showToast: function(string): void,
   *   copyText: function(string): void,
   *   openLightbox: function(string, string): void,
   *   closeLightbox: function(): void,
   *   isLightboxOpen: function(): boolean
   * } 制御 API
   */
  function createOverlays(els) {
    const lb = els.lb;
    const lbImg = els.lbImg;
    const lbCap = els.lbCap;
    const lbClose = els.lbClose;
    const toastEl = els.toastEl;

    /** トースト消去タイマー。 */
    let toastTimer = null;

    /** ライトボックス表示前のフォーカス要素。 */
    let prevFocus = null;

  /**
   * トースト通知を一時表示する。
   * @param {string} msg 表示テキスト
   */
  function showToast(msg) {
    toastEl.textContent = msg;
    toastEl.classList.add("is-show");
    if (toastTimer !== null) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(function () {
      toastEl.classList.remove("is-show");
      toastTimer = null;
    }, TOAST_MS);
  }

  /**
   * 文字列をクリップボードへコピーする。
   * @param {string} val コピー対象
   */
  function copyText(val) {
    if (navigator.clipboard && window.isSecureContext) {
      navigator.clipboard.writeText(val).then(
        function () { showToast("コピーしました: " + val); },
        function () { fallbackCopy(val); }
      );
      return;
    }
    fallbackCopy(val);
  }

  /**
   * 非セキュア環境向けフォールバックコピー。
   * @param {string} val コピー対象
   */
  function fallbackCopy(val) {
    const ta = document.createElement("textarea");
    ta.value = val;
    ta.setAttribute("readonly", "");
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    try {
      document.execCommand("copy");
      showToast("コピーしました: " + val);
    } catch (_e) {
      showToast("コピーに失敗しました");
    }
    document.body.removeChild(ta);
  }

  /**
   * 画像ライトボックスを開く。
   * @param {string} src 画像 URL
   * @param {string} cap キャプション
   */
  function openLightbox(src, cap) {
    prevFocus = document.activeElement;
    lbImg.src = src;
    lbImg.alt = cap;
    lbCap.textContent = cap;
    lb.classList.add("is-open");
    lb.setAttribute("aria-hidden", "false");
    lbClose.focus();
  }

  /**
   * 画像ライトボックスを閉じる。
   */
  function closeLightbox() {
    lb.classList.remove("is-open");
    lb.setAttribute("aria-hidden", "true");
    lbImg.src = "";
    if (prevFocus && typeof prevFocus.focus === "function") {
      prevFocus.focus();
      prevFocus = null;
    }
  }

    /**
     * ライトボックスが開いているか返す。
     * @returns {boolean} 表示中なら true
     */
    function isLightboxOpen() {
      return lb.classList.contains("is-open");
    }

    return Object.freeze({
      showToast: showToast,
      copyText: copyText,
      openLightbox: openLightbox,
      closeLightbox: closeLightbox,
      isLightboxOpen: isLightboxOpen,
    });
  }

  /* ===================================================================
     3. モジュール公開
     =================================================================== */

  NS.overlays = Object.freeze({
    createOverlays: createOverlays,
  });
})(typeof globalThis !== "undefined" ? globalThis : window);
