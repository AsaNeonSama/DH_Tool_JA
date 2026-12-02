/**
 * @fileoverview タブ 03（サーバー稼働モニター）のテレメトリ描画およびサーバー起動・再起動・停止操作。
 */

import {
  PHASE_LABELS,
  PHASE_PILL_CLASSES,
  SERVER_LOG_EMPTY_TEXT,
} from "./constants.js";
import { byId, onById, setTextById, showToast } from "./dom.js";
import { buildLaunchRequest } from "./draft.js";
import { callBackend } from "./ipc.js";
import { renderLogEntries } from "./logs.js";
import { state } from "./state.js";
import { switchTab } from "./tabs.js";

/**
 * サーバー稼働フェーズ識別子を日本語表示ラベルへ変換する。
 * @param {string} phase フェーズ識別子
 * @returns {string} 日本語フェーズ表示文言
 */
function phaseLabel(phase) {
  if (phase && Object.prototype.hasOwnProperty.call(PHASE_LABELS, phase)) {
    return PHASE_LABELS[phase];
  }
  return "停止中";
}

/**
 * サーバー稼働フェーズに対応するヘッダーステータスピルの CSS クラス名を返す。
 * @param {string} phase フェーズ識別子
 * @returns {string} CSS クラス名
 */
function phasePillClass(phase) {
  if (phase && Object.prototype.hasOwnProperty.call(PHASE_PILL_CLASSES, phase)) {
    return PHASE_PILL_CLASSES[phase];
  }
  return "is-stopped";
}

/**
 * サーバー監視タブのテレメトリ、ヘッダーピル、操作ボタンおよびカウントダウン表示を更新する。
 */
export function renderServerMonitor() {
  const st = state.serverStatus;
  if (!st) return;

  const phase = st.phase || "stopped";
  const isStopped = phase === "stopped";
  const isActive = !isStopped;
  const isCountdown = phase === "countdown" && typeof st.countdownSeconds === "number";

  const hdrPill = byId("hdrServerPill");
  if (hdrPill) {
    hdrPill.className = "status-pill " + phasePillClass(phase);
  }
  setTextById(
    "hdrServerText",
    isCountdown
      ? "サーバー: 自動再起動 " + st.countdownSeconds + "秒"
      : "サーバー: " + phaseLabel(phase) + (st.activePort && isActive ? " :" + st.activePort : "")
  );

  const monBadge = byId("tabMonBadge");
  if (monBadge) {
    if (isCountdown) {
      monBadge.textContent = st.countdownSeconds + "s";
      monBadge.classList.add("is-countdown");
    } else {
      monBadge.textContent = isActive ? (st.activePort ? ":" + st.activePort : "RUN") : "IDLE";
      monBadge.classList.remove("is-countdown");
    }
  }

  const btnMonLaunch = byId("btnMonLaunch");
  const btnMonRestart = byId("btnMonRestart");
  const btnMonStop = byId("btnMonStop");
  const btnLaunchFromSetup = byId("btnLaunchFromSetup");
  if (btnMonLaunch) btnMonLaunch.disabled = isActive;
  if (btnMonRestart) btnMonRestart.disabled = !(phase === "running" || phase === "countdown");
  if (btnMonStop) btnMonStop.disabled = isStopped || phase === "stopping";
  if (btnLaunchFromSetup) btnLaunchFromSetup.disabled = isActive;

  setTextById("teleStatus", phaseLabel(phase));
  setTextById("telePid", "PID: " + (st.pid ? String(st.pid) : "—"));

  const ports =
    Array.isArray(st.serverPorts) && st.serverPorts.length >= 2 ? st.serverPorts : [7895, 7897];
  const portModeText = st.switchPortOnRestart
    ? "切替: " + ports[0] + " ↔ " + ports[1]
    : "固定: " + ports[0];
  setTextById("telePort", st.activePort ? String(st.activePort) : "—");
  setTextById(
    "teleUdp",
    st.udpConfirmed ? "UDPリッスン確認済 (" + portModeText + ")" : portModeText
  );

  setTextById("teleMap", st.mapLabel || "—");
  setTextById(
    "teleRound",
    "ラウンド: #" + (st.round || 0) + (st.mapId ? " (" + st.mapId + ")" : "")
  );

  const totalPatches = st.totalPatchCount || 0;
  const injected = st.injectedCount || 0;
  setTextById("teleMods", injected + " / " + totalPatches);
  setTextById(
    "teleWatchdog",
    "自動再起動ウォッチドッグ: " + (state.autoRestartWatchdog ? "ON" : "OFF")
  );

  setTextById(
    "monLogFileBadge",
    st.currentPatchLogFile ? "パッチログ: " + st.currentPatchLogFile : "パッチログ: 未生成"
  );

  const inlineCountdown = byId("countdownInline");
  const portChip = byId("countdownPort");
  if (inlineCountdown) {
    if (isCountdown) {
      inlineCountdown.classList.add("is-visible");
      setTextById("countdownHeadline", "自動再起動 " + st.countdownSeconds + "秒");
      if (portChip) {
        if (st.nextPort) {
          portChip.textContent = "Port " + st.nextPort;
          portChip.style.display = "inline-flex";
        } else {
          portChip.style.display = "none";
        }
      }
    } else {
      inlineCountdown.classList.remove("is-visible");
    }
  }
}

/**
 * サーバー起動およびパッチ注入シーケンスをバックエンドへ要求する。
 */
async function triggerLaunch() {
  try {
    const req = buildLaunchRequest();
    const st = await callBackend("launch_server", { request: req });
    state.serverStatus = st;
    renderServerMonitor();
    switchTab("monitor", false);
    showToast("サーバー起動・Frida注入シーケンスを開始しました！", "success");
  } catch (err) {
    showToast(String(err), "error");
  }
}

/**
 * 稼働中サーバーの即時再起動をバックエンドへ要求する。
 */
async function triggerRestart() {
  try {
    await callBackend("restart_server_now");
    showToast("サーバーの即時再起動を要求しました。", "warn");
  } catch (err) {
    showToast(String(err), "error");
  }
}

/**
 * 稼働中サーバーの停止処理をバックエンドへ要求する。
 */
async function triggerStop() {
  try {
    await callBackend("stop_server");
    showToast("サーバー停止処理を実行しています。", "warn");
  } catch (err) {
    showToast(String(err), "error");
  }
}

/**
 * サーバー起動・再起動・停止・カウントダウン解除・ログ操作のイベントを登録する。
 */
export function bindServerEvents() {
  onById("btnLaunchFromSetup", "click", triggerLaunch);
  onById("btnMonLaunch", "click", triggerLaunch);
  onById("btnMonRestart", "click", triggerRestart);
  onById("btnMonStop", "click", triggerStop);

  onById("btnCountdownReconfig", "click", async function () {
    try {
      await callBackend("cancel_countdown_for_reconfigure");
      switchTab("mods", false);
      showToast(
        "自動再起動を停止しました。マップ・MODを変更して起動してください。",
        "success"
      );
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  onById("btnClearServerLogs", "click", async function () {
    try {
      await callBackend("clear_server_logs");
      state.serverLogs = [];
      renderLogEntries("serverLogBox", state.serverLogs, SERVER_LOG_EMPTY_TEXT, false);
    } catch (err) {
      showToast(String(err), "error");
    }
  });

  onById("btnOpenLogsDir", "click", async function () {
    try {
      await callBackend("open_logs_folder");
    } catch (err) {
      showToast(String(err), "error");
    }
  });
}
