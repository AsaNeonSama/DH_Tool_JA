/**
 * @fileoverview DH_ServerLauncher フロントエンド初期化・Tauri イベント購読・起動ブートストラップ。
 */

import { bindConsoleEvents, hydrateConsoleCatalogAndDraft } from "./console.js";
import {
  CONSOLE_LOG_EMPTY_TEXT,
  MAX_CONSOLE_LOGS,
  MAX_SERVER_LOGS,
  SERVER_LOG_EMPTY_TEXT,
} from "./constants.js";
import { byId, setTextById, showToast } from "./dom.js";
import { scheduleDraftSync } from "./draft.js";
import { callBackend, listenBackend } from "./ipc.js";
import { appendLogEntry, renderLogEntries } from "./logs.js";
import {
  bindModalEvents,
  checkForLauncherUpdate,
  renderUpdateProgress,
} from "./modals.js";
import {
  applyMatchSettingsToForm,
  bindModsEvents,
  renderDefaultMods,
  renderMaps,
  renderModGrids,
} from "./mods.js";
import { nbSelectEnhanceAll, setNbSelectItemFilterHandler } from "./select.js";
import { bindServerEvents, renderServerMonitor } from "./server.js";
import { bindSettingsEvents, renderConfigForm } from "./settings.js";
import { rebuildLookupIndices, state } from "./state.js";
import { bindTabEvents, switchTab } from "./tabs.js";
import {
  bindWindowControlEvents,
  installReloadAndWindowGuards,
  installWindowActivityAnimationGuard,
} from "./window.js";

/**
 * 画面上の全ボタン・フォーム入力・モーダルの DOM イベントリスナーを登録する。
 */
function bindEvents() {
  bindWindowControlEvents();
  bindTabEvents();
  bindConsoleEvents();
  bindSettingsEvents();
  bindModsEvents();
  bindServerEvents();
  bindModalEvents();
}

/**
 * バックエンドから配信されるログおよびサーバー状態の Tauri イベントを購読する。
 */
async function subscribeTauriEvents() {
  await listenBackend("dh://console-log", function (ev) {
    if (!ev || !ev.payload) return;
    state.consoleLogs.push(ev.payload);
    if (state.consoleLogs.length > MAX_CONSOLE_LOGS) {
      state.consoleLogs.shift();
    }
    appendLogEntry("consoleLogBox", ev.payload, MAX_CONSOLE_LOGS, true);
  });

  await listenBackend("dh://server-log", function (ev) {
    if (!ev || !ev.payload) return;
    state.serverLogs.push(ev.payload);
    if (state.serverLogs.length > MAX_SERVER_LOGS) {
      state.serverLogs.shift();
    }
    appendLogEntry("serverLogBox", ev.payload, MAX_SERVER_LOGS, false);
  });

  await listenBackend("dh://server-state", function (ev) {
    if (!ev || !ev.payload) return;
    state.serverStatus = ev.payload;
    renderServerMonitor();
  });

  await listenBackend("dh://update-progress", function (ev) {
    if (!ev || !ev.payload) return;
    renderUpdateProgress(ev.payload);
  });
}

/**
 * アプリ起動時にドロップダウン初期化、イベント購読、初期スナップショット反映を実行する。
 */
async function init() {
  installWindowActivityAnimationGuard();
  setNbSelectItemFilterHandler(function () {
    scheduleDraftSync(false);
  });
  nbSelectEnhanceAll();
  bindEvents();
  try {
    await subscribeTauriEvents();
    const snap = await callBackend("get_initial_state");
    if (!snap) return;

    state.config = snap.config;
    state.serverExeExists = Boolean(snap.serverExeExists);
    state.legacyFridaDllDetected = Boolean(snap.legacyFridaDllDetected);
    state.consoleCatalog = snap.consoleCatalog;
    state.maps = snap.maps || [];
    state.defaultMods = snap.defaultMods || [];
    state.clientRequiredMods = snap.clientRequiredMods || [];
    state.practicalMods = snap.practicalMods || [];
    state.funMods = snap.funMods || [];
    rebuildLookupIndices();
    state.serverStatus = snap.serverStatus;
    state.consoleLogs = Array.isArray(snap.consoleLogs)
      ? snap.consoleLogs.slice(-MAX_CONSOLE_LOGS)
      : [];
    state.serverLogs = Array.isArray(snap.serverLogs)
      ? snap.serverLogs.slice(-MAX_SERVER_LOGS)
      : [];

    if (snap.wikiUrl) {
      state.wikiUrl = String(snap.wikiUrl);
      const wikiBtn = byId("btnOpenWiki");
      if (wikiBtn) {
        wikiBtn.title = "公式日本語ガイド Wiki をブラウザで開く (" + state.wikiUrl + ")";
      }
    }

    if (snap.appVersion) {
      state.appVersion = String(snap.appVersion);
      setTextById("footerVersion", "DH_ServerLauncher v" + state.appVersion);
    }

    const draft = snap.uiDraft;
    if (draft) {
      state.activeTab = draft.activeTab || "console";
      state.consoleDraft = draft.consoleDraft;
      state.configDraft = draft.configDraft || snap.config;
      state.autoRestartWatchdog = Boolean(draft.autoRestartWatchdog);
      if (draft.matchDraft) {
        state.selectedMapId = draft.matchDraft.mapId || "Departure_Persistent";
        applyMatchSettingsToForm(draft.matchDraft.settings);
        state.selectedContentNumbers = new Set(draft.matchDraft.selectedContentNumbers || []);
        state.selectedOptionNumbers = new Set(draft.matchDraft.selectedOptionNumbers || []);
      } else {
        applyMatchSettingsToForm(snap.defaultMatchSettings);
      }
    } else {
      state.configDraft = snap.config;
      state.autoRestartWatchdog = Boolean(snap.autoRestartWatchdog);
      applyMatchSettingsToForm(snap.defaultMatchSettings);
    }

    hydrateConsoleCatalogAndDraft();
    renderConfigForm();
    renderMaps();
    renderDefaultMods();
    renderModGrids();
    renderServerMonitor();
    renderLogEntries("consoleLogBox", state.consoleLogs, CONSOLE_LOG_EMPTY_TEXT, true);
    renderLogEntries("serverLogBox", state.serverLogs, SERVER_LOG_EMPTY_TEXT, false);
    switchTab(state.activeTab, true);

    if (snap.configNotice) {
      showToast(snap.configNotice, snap.configOutcome === "load_failed" ? "warn" : "success");
    }
    checkForLauncherUpdate(false);
  } catch (err) {
    showToast("初期状態の読み込みに失敗しました: " + String(err), "error");
  }
}

/**
 * DOM 構築完了後に初期化を実行し、予期しない失敗をトーストへ通知する。
 */
function bootApplication() {
  init().catch(function (err) {
    showToast("初期状態の読み込みに失敗しました: " + String(err), "error");
  });
}

installReloadAndWindowGuards();
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", bootApplication, { once: true });
} else {
  bootApplication();
}
