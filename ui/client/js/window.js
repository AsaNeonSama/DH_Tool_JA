/**
 * @fileoverview ウィンドウ操作・ドラッグ制御・ショートカット抑止・タブ切替および Escape キー制御。
 */

import { VALID_TABS } from "./constants.js";
import { els } from "./dom.js";
import { hasTauri, invokeCmd } from "./ipc.js";
import { switchTab } from "./ui-widgets.js";
import { closePakDeleteModal, closePakImageModal } from "./mods.js";
import { closeSteamPromptModal } from "./launch.js";
import { closeLicenseModal, closeUpdateModal } from "./modals.js";

// ==================== ウィンドウ状態・ガード関数 ====================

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

/**
 * 右クリックメニューおよびリロード・開発者ツール用ショートカットを無効化する。
 */
export function installReloadAndContextMenuGuards() {
  document.addEventListener(
    "contextmenu",
    function (event) {
      event.preventDefault();
    },
    true
  );

  window.addEventListener(
    "keydown",
    function (event) {
      const key = (event.key || "").toLowerCase();
      const isF5 = key === "f5" || event.keyCode === 116;
      const isF12 = key === "f12" || event.keyCode === 123;
      const isCtrlR = (event.ctrlKey || event.metaKey) && key === "r";
      const isDevToolsShortcut =
        (event.ctrlKey || event.metaKey) &&
        event.shiftKey &&
        (key === "i" || key === "j" || key === "c");
      if (isF5 || isF12 || isCtrlR || isDevToolsShortcut) {
        event.preventDefault();
        event.stopPropagation();
      }
    },
    true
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
 * タイトルバー領域の単一左クリックドラッグを許可し、ダブルクリック最大化を遮断する。
 * @param {HTMLElement | null} el ドラッグ対象ヘッダー要素
 */
export function bindHeaderDragGuard(el) {
  if (!el) {
    return;
  }
  el.addEventListener("mousedown", function (event) {
    if (
      event.target &&
      event.target.closest &&
      event.target.closest("button, input, a, .window-controls")
    ) {
      return;
    }
    if (event.detail >= 2) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (event.button === 0 && event.detail === 1 && hasTauri()) {
      event.preventDefault();
      invokeCmd("window_start_dragging").catch(function () {});
    }
  });
  el.addEventListener("dblclick", function (event) {
    event.preventDefault();
    event.stopPropagation();
  });
}

// ==================== ウィンドウ・ナビゲーションイベント登録 ====================

/**
 * ヘッダードラッグ、ウィンドウ最小化・終了、タブ切替および Escape キーによるモーダル閉鎖を登録する。
 */
export function bindWindowChromeEvents() {
  bindHeaderDragGuard(els.appHeader);
  bindHeaderDragGuard(els.topNeonRibbon);

  window.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") {
      return;
    }
    if (els.updateModalBackdrop && els.updateModalBackdrop.classList.contains("is-open")) {
      closeUpdateModal();
      return;
    }
    if (els.pakImageModalBackdrop && els.pakImageModalBackdrop.classList.contains("is-open")) {
      closePakImageModal();
      return;
    }
    if (els.pakDeleteModalBackdrop && els.pakDeleteModalBackdrop.classList.contains("is-open")) {
      closePakDeleteModal();
      return;
    }
    if (
      els.steamPromptModalBackdrop &&
      els.steamPromptModalBackdrop.classList.contains("is-open")
    ) {
      closeSteamPromptModal();
      return;
    }
    if (els.licenseModalBackdrop && els.licenseModalBackdrop.classList.contains("is-open")) {
      closeLicenseModal();
    }
  });

  if (els.winMinBtn) {
    els.winMinBtn.addEventListener("click", function () {
      if (hasTauri()) {
        invokeCmd("window_minimize").catch(function () {});
      }
    });
  }

  if (els.winCloseBtn) {
    els.winCloseBtn.addEventListener("click", function () {
      if (hasTauri()) {
        invokeCmd("window_close").catch(function () {});
      }
    });
  }

  const tabBtns = els.navTabBtns;
  for (let t = 0; t < tabBtns.length; t++) {
    tabBtns[t].addEventListener("click", function () {
      const targetTab = this.getAttribute("data-tab");
      if (targetTab && VALID_TABS.has(targetTab)) {
        switchTab(targetTab);
      }
    });
  }
}
