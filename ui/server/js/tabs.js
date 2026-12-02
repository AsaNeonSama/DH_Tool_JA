/**
 * @fileoverview 4 タブナビゲーション切替およびグローバル警告バーからの設定遷移制御。
 */

import { syncChatTextareaHeight } from "./console.js";
import { VALID_TABS } from "./constants.js";
import { byId, onById } from "./dom.js";
import { scheduleDraftSync } from "./draft.js";
import { nbSelectClose } from "./select.js";
import { state } from "./state.js";

/**
 * 表示中のメインタブを切り替える。
 * @param {string} tabName タブ識別子
 * @param {boolean} skipSync ドラフト同期を抑止する場合 true
 */
export function switchTab(tabName, skipSync) {
  nbSelectClose(false);
  const target = VALID_TABS.has(tabName) ? tabName : "console";
  state.activeTab = target;
  document.querySelectorAll(".nav-tab-wrap").forEach(function (wrap) {
    wrap.classList.toggle("is-active", wrap.getAttribute("data-tab-wrap") === target);
  });
  document.querySelectorAll(".tab-panel").forEach(function (panel) {
    panel.classList.toggle("is-active", panel.id === "tab-" + target);
  });
  if (!skipSync) {
    scheduleDraftSync(true);
  }
  if (target === "console") {
    window.requestAnimationFrame(syncChatTextareaHeight);
  }
}

/**
 * ナビゲーションタブおよび警告バナーの設定ショートカットイベントを登録する。
 */
export function bindTabEvents() {
  document.querySelectorAll(".nav-tab").forEach(function (btn) {
    btn.addEventListener("click", function () {
      switchTab(btn.getAttribute("data-tab") || "console", false);
    });
  });

  onById("btnAlertGotoSettings", "click", function () {
    switchTab("settings", false);
    const exeInput = byId("cfgShippingExe");
    if (exeInput) exeInput.focus();
  });
}
