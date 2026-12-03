/**
 * @fileoverview 全画面イベントの統合登録、Tauri イベント購読およびランチャー初期化起動。
 */

import { TERMINAL_PAK_STAGES } from "./constants.js";
import { state, isLaunchBusyStatus } from "./state.js";
import { hasTauri, invokeCmd, listenEvent } from "./ipc.js";
import { showToast } from "./ui-widgets.js";
import { loadViewPrefs, pushLog, bindLogEvents } from "./logs.js";
import {
  renderPakModsSection,
  updatePakProgressInPlace,
  refreshPakModsStatus,
  bindPakModEvents,
} from "./mods.js";
import {
  renderProcessStatus,
  renderAll,
  applyStatePayload,
  bindLaunchEvents,
} from "./launch.js";
import {
  renderUpdateProgress,
  checkForLauncherUpdate,
  bindModalEvents,
} from "./modals.js";
import {
  installReloadAndContextMenuGuards,
  installWindowActivityAnimationGuard,
  bindWindowChromeEvents,
} from "./window.js";

// ==================== イベント統合・購読・初期化関数 ====================

/**
 * 画面内のすべてのボタン・入力欄・モーダル・ウィンドウ制御イベントを登録する。
 * @param {{ logFilter: string, autoScroll: boolean }} savedPrefs 復元された表示設定
 */
export function bindEvents(savedPrefs) {
  bindWindowChromeEvents();
  bindModalEvents();
  bindPakModEvents();
  bindLaunchEvents();
  bindLogEvents(savedPrefs);
}

/**
 * Tauri バックエンドから配信されるログ・プロセス状態・進捗イベントを購読する。
 */
export async function subscribeTauriEvents() {
  await listenEvent("launcher://log", function (event) {
    if (event && event.payload) {
      pushLog(event.payload);
    }
  });

  await listenEvent("launcher://status", function (event) {
    if (event && event.payload) {
      state.process = event.payload;
      state.isLaunching = isLaunchBusyStatus(event.payload.status);
      if (event.payload.status !== "starting_steam") {
        state.isCancellingLaunch = false;
      }
      renderProcessStatus();
    }
  });

  await listenEvent("launcher://pak-mod-progress", function (event) {
    if (event && event.payload && event.payload.modId) {
      const ev = event.payload;
      state.pakProgress[ev.modId] = ev;
      if (TERMINAL_PAK_STAGES.has(ev.stage)) {
        delete state.pakBusy[ev.modId];
        renderPakModsSection();
        return;
      }
      if (!updatePakProgressInPlace(ev)) {
        renderPakModsSection();
      }
    }
  });

  await listenEvent("launcher://update-progress", function (event) {
    if (event && event.payload) {
      renderUpdateProgress(event.payload);
    }
  });
}

/**
 * アプリ起動時の初期化処理を実行し、Tauri イベント購読と初期状態の取得を行う。
 */
export async function init() {
  const savedPrefs = loadViewPrefs();
  state.logFilter = savedPrefs.logFilter;

  installReloadAndContextMenuGuards();
  installWindowActivityAnimationGuard();
  bindEvents(savedPrefs);
  renderAll();

  if (!hasTauri()) {
    pushLog({
      level: "WARN",
      category: "SYS",
      source: "ui",
      message: "プレビューモードで表示しています (Tauri IPC 未接続)。",
    });
    return;
  }

  try {
    await subscribeTauriEvents();

    state.isVerifyingPaks = true;
    renderPakModsSection();

    const initial = await invokeCmd("get_initial_state");
    applyStatePayload(initial, true);
    refreshPakModsStatus(false);
    checkForLauncherUpdate(false);
  } catch (err) {
    state.isVerifyingPaks = false;
    renderPakModsSection();
    showToast("初期化エラー: " + String(err), "error");
    pushLog({
      level: "ERR",
      category: "SYS",
      source: "init",
      message: String(err),
    });
  }
}

// ==================== 起動実行 ====================

init().catch(function (err) {
  showToast("初期化エラー: " + String(err), "error");
});
