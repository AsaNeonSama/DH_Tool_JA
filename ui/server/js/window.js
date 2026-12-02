/**
 * @fileoverview フレームレスウィンドウ操作ボタン・リロード/DevTools 抑止・非アクティブ時アニメーション制御。
 */

import { onById, syncWindowActivityState } from "./dom.js";
import { callBackend } from "./ipc.js";

/** ヘッダー上のダブルクリック最大化抑止対象セレクター。 */
const DRAG_REGION_SELECTOR = ".app-header, .neon-ribbon, [data-tauri-drag-region]";

/**
 * 右クリックメニュー、リロード、開発者ツールおよびカスタムヘッダーのダブルクリック最大化を抑止する。
 */
export function installReloadAndWindowGuards() {
  document.addEventListener(
    "contextmenu",
    function (event) {
      event.preventDefault();
    },
    { capture: true }
  );

  // カスタムヘッダー上のダブルクリック最大化を抑止し、単一ドラッグ移動のみ維持する
  window.addEventListener(
    "dblclick",
    function (event) {
      const target = event.target instanceof Element ? event.target : null;
      if (target && target.closest(DRAG_REGION_SELECTOR)) {
        event.preventDefault();
        event.stopPropagation();
      }
    },
    { capture: true }
  );

  window.addEventListener(
    "mousedown",
    function (event) {
      const target = event.target instanceof Element ? event.target : null;
      if (event.detail >= 2 && target && target.closest(DRAG_REGION_SELECTOR)) {
        event.preventDefault();
        event.stopPropagation();
      }
    },
    { capture: true }
  );

  window.addEventListener(
    "keydown",
    function (event) {
      const key = (event.key || "").toLowerCase();
      const ctrlOrMeta = event.ctrlKey || event.metaKey;
      const isReloadShortcut =
        key === "f5" ||
        (ctrlOrMeta && key === "r") ||
        (ctrlOrMeta && event.shiftKey && key === "r");
      const isBrowserNavOrDevtools =
        key === "f12" ||
        (ctrlOrMeta && event.shiftKey && (key === "i" || key === "j" || key === "c")) ||
        (ctrlOrMeta && key === "u") ||
        (event.altKey && (key === "arrowleft" || key === "arrowright"));
      if (isReloadShortcut || isBrowserNavOrDevtools) {
        event.preventDefault();
        event.stopPropagation();
      }
    },
    { capture: true }
  );
}

/**
 * ウィンドウ非アクティブまたは非表示時に無限アニメーションを一時停止するガードを登録する。
 */
export function installWindowActivityAnimationGuard() {
  syncWindowActivityState();
  window.addEventListener("blur", function () {
    if (document.body) {
      document.body.classList.add("is-window-inactive");
    }
  });
  window.addEventListener("focus", function () {
    if (document.body) {
      document.body.classList.toggle("is-window-inactive", Boolean(document.hidden));
    }
  });
  document.addEventListener("visibilitychange", syncWindowActivityState);
}

/**
 * カスタムフレームレスウィンドウの最小化・終了ボタンイベントを登録する。
 */
export function bindWindowControlEvents() {
  onById("btnWinMin", "click", function () {
    callBackend("window_minimize").catch(function () {});
  });

  onById("btnWinClose", "click", function () {
    callBackend("window_close").catch(function () {});
  });
}
