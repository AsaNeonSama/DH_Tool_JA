/**
 * @fileoverview タブ 04（基本設定 `./launcher_config.json`）のフォーム描画・検証表示・保存処理。
 */

import { syncChatTextareaHeight } from "./console.js";
import { CONFIG_TEXT_INPUT_IDS } from "./constants.js";
import {
  byId,
  getCheckedById,
  onById,
  setCheckedById,
  setTextById,
  setValueById,
  showToast,
} from "./dom.js";
import { buildConfigFromForm, scheduleDraftSync } from "./draft.js";
import { callBackend } from "./ipc.js";
import { renderServerMonitor } from "./server.js";
import { state } from "./state.js";

/**
 * ループバック TCP 連携ポートの表示ラベルをタブバッジおよびログ見出しへ同期する。
 */
function renderBridgeLabels() {
  const activePort = state.config ? state.config.consolePatchPort : 7893;
  setTextById("conLoopbackPortLabel", "127.0.0.1:" + activePort);
  setTextById("tabConsoleBadge", "127.0.0.1:" + activePort);
}

/**
 * サーバー実行ファイルの検出状態および旧 `frida.dll` 警告帯を更新する。
 */
export function renderExeStatus() {
  const exeChip = byId("exeExistsChip");
  const legacyChip = byId("legacyFridaChip");
  const alertStrip = byId("globalAlertStrip");
  const alertText = byId("globalAlertText");

  if (exeChip) {
    if (state.serverExeExists) {
      exeChip.textContent = "実行ファイル検出済 (OK)";
      exeChip.className = "chip ok";
    } else {
      exeChip.textContent = "未検出 — パスを確認してください";
      exeChip.className = "chip err";
    }
  }

  if (legacyChip) {
    legacyChip.style.display = state.legacyFridaDllDetected ? "inline-flex" : "none";
  }

  if (alertStrip && alertText) {
    if (!state.serverExeExists) {
      alertStrip.className = "alert-strip is-visible is-danger";
      alertText.textContent =
        "サーバー実行ファイルが見つかりません (" +
        (state.config ? state.config.shippingExecutable : "") +
        ") — 「基本設定」タブで実行ファイルを選択またはサーバーフォルダへ配置してください。";
    } else if (state.legacyFridaDllDetected) {
      alertStrip.className = "alert-strip is-visible";
      alertText.textContent =
        "警告: 旧パッチ用の frida.dll がサーバーディレクトリ内に検出されました。未改造サーバー本体での安定稼働のため削除を推奨します。";
    } else {
      alertStrip.className = "alert-strip";
    }
  }
  window.requestAnimationFrame(syncChatTextareaHeight);
}

/**
 * 現在の設定ドラフトを基本設定フォームの各入力欄へ反映する。
 */
export function renderConfigForm() {
  const cfg = state.configDraft || state.config;
  if (!cfg) return;
  const ports =
    Array.isArray(cfg.serverPorts) && cfg.serverPorts.length >= 2
      ? cfg.serverPorts
      : [7895, 7897];
  setValueById("cfgShippingExe", cfg.shippingExecutable || "");
  setValueById("cfgPatchPort", String(cfg.consolePatchPort || 7893));
  setValueById("cfgPort1", String(ports[0]));
  setValueById("cfgPort2", String(ports[1]));
  setValueById("cfgRestartWait", String(cfg.restartWaitSeconds || 10));
  setCheckedById("cfgSwitchPort", Boolean(cfg.switchPortOnRestart));
  setCheckedById("cfgAutoBroadcast", Boolean(cfg.autoBroadcastDefault));
  setCheckedById("cfgWatchdog", Boolean(state.autoRestartWatchdog));

  const cfgPort2 = byId("cfgPort2");
  if (cfgPort2) {
    cfgPort2.disabled = !cfg.switchPortOnRestart;
  }
  renderBridgeLabels();
  renderExeStatus();
}

/**
 * 基本設定フォームの入力同期・実行ファイル選択・保存・リセットイベントを登録する。
 */
export function bindSettingsEvents() {
  CONFIG_TEXT_INPUT_IDS.forEach(function (id) {
    onById(id, "input", function () {
      scheduleDraftSync(false);
    });
  });

  onById("cfgSwitchPort", "change", function () {
    const port2 = byId("cfgPort2");
    if (port2) {
      port2.disabled = !getCheckedById("cfgSwitchPort");
    }
    scheduleDraftSync(true);
  });

  onById("cfgAutoBroadcast", "change", function () {
    scheduleDraftSync(true);
  });

  onById("cfgWatchdog", "change", function () {
    state.autoRestartWatchdog = getCheckedById("cfgWatchdog");
    renderServerMonitor();
    scheduleDraftSync(true);
  });

  onById("btnPickExe", "click", async function () {
    try {
      const picked = await callBackend("pick_server_executable");
      if (picked && picked.path) {
        setValueById("cfgShippingExe", picked.path);
        state.serverExeExists = Boolean(picked.exists);
        renderExeStatus();
        scheduleDraftSync(true);
        showToast(
          "実行ファイルを選択しました。「./launcher_config.json に保存」で反映できます。",
          "success"
        );
      }
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  onById("btnSaveConfig", "click", async function () {
    try {
      const cfg = buildConfigFromForm();
      const watchdog = getCheckedById("cfgWatchdog");
      const res = await callBackend("save_config", {
        config: cfg,
        autoRestartWatchdog: watchdog,
      });
      if (!res) return;
      state.config = res.config;
      state.configDraft = res.config;
      state.autoRestartWatchdog = res.autoRestartWatchdog;
      state.serverExeExists = res.serverExeExists;
      state.legacyFridaDllDetected = res.legacyFridaDllDetected;
      setCheckedById(
        "conAutoBroadcast",
        Boolean(res.config && res.config.autoBroadcastDefault)
      );
      renderConfigForm();
      renderServerMonitor();
      scheduleDraftSync(true);
      showToast("./launcher_config.json に設定を保存しました！", "success");
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  onById("btnResetConfig", "click", async function () {
    try {
      const defCfg = await callBackend("reset_default_config");
      state.configDraft = defCfg;
      state.autoRestartWatchdog = true;
      renderConfigForm();
      scheduleDraftSync(true);
      showToast("フォームをデフォルト値に戻しました（保存ボタンでファイル反映）", "warn");
    } catch (err) {
      showToast(String(err), "error");
    }
  });
}
