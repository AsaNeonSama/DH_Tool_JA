/**
 * @fileoverview フォーム入力値読み取り・起動要求構築・UI ドラフトおよび次回ラウンド自動同期管理。
 */

import {
  DRAFT_STORAGE_KEY,
  DRAFT_SYNC_DEBOUNCE_MS,
  PLAN_SYNC_DEBOUNCE_MS,
} from "./constants.js";
import { extractFileName, getCheckedById, getValueById } from "./dom.js";
import { hasBackendInvoke, invokeBackendSilent } from "./ipc.js";
import { state } from "./state.js";

/**
 * 管理者コンソールフォームの現在の入力値をドラフトオブジェクトとして読み取る。
 * @returns {Record<string, any>} コンソール入力ドラフト
 */
export function readConsoleDraftFromForm() {
  const cur = state.consoleDraft || {};
  return {
    operation: cur.operation || "console_command",
    targetMode: cur.targetMode || "role",
    targetRole: getValueById("conTargetRole") || cur.targetRole || "Captain",
    customTarget: getValueById("conCustomTarget"),
    autoBroadcast: getCheckedById("conAutoBroadcast"),
    consoleOrder: getValueById("conCommandType") || "summon",
    summonTarget: getValueById("conSummon") || "BP_Prey_Rat_C",
    isThrall: getValueById("conIsThrall") || "1",
    spellCharge: getValueById("conSpellCharge") || "0.37",
    blizzardIntensity: getValueById("conBlizzard") || "0.15",
    slomo: getValueById("conSlomo") || "2",
    god: getValueById("conGod") || "1",
    endMatch: getValueById("conEndMatch") || "1",
    rawCommand: getValueById("conRawCommand"),
    statusProp: getValueById("conStatusProp") || "bSpiritWalking",
    statusToggle: getValueById("conStatusToggle") || "1",
    statusNumber: getValueById("conStatusNumber") || "100",
    itemFilter: getValueById("conItemFilter"),
    itemPath: getValueById("conItemSelect") || cur.itemPath || "",
    itemCount: getValueById("conItemCount") || "1",
    storageLimit: getValueById("conStorageLimit") || "10",
    chatBroadcast: getCheckedById("conChatBroadcast"),
    chatMessage: getValueById("conChatMessage"),
  };
}

/**
 * 試合ルール入力フォームから現在の数値設定を読み取る。
 * @returns {Record<string, number>} 試合ルール設定オブジェクト
 */
export function readMatchSettingsFromForm() {
  return {
    maxPlayers: parseInt(getValueById("ruleMaxPlayers"), 10) || 8,
    daysBeforeBlizzard: parseInt(getValueById("ruleDaysBlizzard"), 10) || 3,
    dayMinutes: parseInt(getValueById("ruleDayMinutes"), 10) || 9,
    predatorDamage: parseFloat(getValueById("rulePredatorDmg")) || 1.0,
    coldIntensity: parseFloat(getValueById("ruleCold")) || 1.0,
    hungerRate: parseFloat(getValueById("ruleHunger")) || 1.0,
    coalBurnRate: parseFloat(getValueById("ruleCoal")) || 1.0,
    thralls: parseInt(getValueById("ruleThralls"), 10) || 0,
  };
}

/**
 * 基本設定フォームの入力値からバックエンド保存用の `AppConfig` オブジェクトを構築する。
 * @returns {Record<string, unknown>} 設定オブジェクト
 */
export function buildConfigFromForm() {
  const base = state.config || {};
  const shippingExe = getValueById("cfgShippingExe").trim();
  const port1 = parseInt(getValueById("cfgPort1"), 10) || 7895;
  const port2 = parseInt(getValueById("cfgPort2"), 10) || 7897;
  const switchPort = getCheckedById("cfgSwitchPort");
  return {
    serverPorts: [port1, switchPort ? port2 : port1 === 7897 ? 7895 : 7897],
    switchPortOnRestart: switchPort,
    consolePatchPort: parseInt(getValueById("cfgPatchPort"), 10) || 7893,
    restartWaitSeconds: parseInt(getValueById("cfgRestartWait"), 10) || 10,
    autoBroadcastDefault: getCheckedById("cfgAutoBroadcast"),
    serverExecutable: base.serverExecutable || "./DreadHungerServer.exe",
    shippingExecutable: shippingExe,
    shippingProcessName:
      extractFileName(shippingExe) ||
      base.shippingProcessName ||
      "DreadHungerServer-Win64-Shipping.exe",
  };
}

/**
 * 選択中のマップ・試合ルール・MOD・ウォッチドッグ設定からサーバー起動要求を構築する。
 * @returns {Record<string, unknown>} サーバー起動要求ペイロード
 */
export function buildLaunchRequest() {
  return {
    mapId: state.selectedMapId,
    settings: readMatchSettingsFromForm(),
    selectedContentNumbers: Array.from(state.selectedContentNumbers).sort(function (a, b) {
      return a - b;
    }),
    selectedOptionNumbers: Array.from(state.selectedOptionNumbers).sort(function (a, b) {
      return a - b;
    }),
    autoRestartWatchdog: getCheckedById("cfgWatchdog"),
  };
}

/**
 * 現在の全タブのフォーム入力状態からバックエンド同期用ドラフトを構築する。
 * @returns {Record<string, unknown>} 同期用 UI ドラフト
 */
export function buildUiDraftPayload() {
  const cfg = buildConfigFromForm();
  return {
    activeTab: state.activeTab,
    consoleDraft: readConsoleDraftFromForm(),
    configDraft: cfg,
    autoRestartWatchdog: getCheckedById("cfgWatchdog"),
    matchDraft: {
      mapId: state.selectedMapId,
      settings: readMatchSettingsFromForm(),
      selectedContentNumbers: Array.from(state.selectedContentNumbers).sort(function (a, b) {
        return a - b;
      }),
      selectedOptionNumbers: Array.from(state.selectedOptionNumbers).sort(function (a, b) {
        return a - b;
      }),
    },
  };
}

/**
 * UI ドラフトを localStorage へベストエフォート保存する。
 * @param {Record<string, unknown>} draft ドラフトデータ
 */
function persistLocalDraft(draft) {
  try {
    window.localStorage.setItem(DRAFT_STORAGE_KEY, JSON.stringify(draft));
  } catch (_) {
    // ストレージ容量超過やアクセス制限時は無視する
  }
}

/**
 * UI ドラフトのローカル保存およびバックエンド IPC 同期を予約する。
 * @param {boolean} immediate 即時送信する場合は true、デバウンスする場合は false
 */
export function scheduleDraftSync(immediate) {
  const draft = buildUiDraftPayload();
  state.consoleDraft = draft.consoleDraft;
  state.configDraft = draft.configDraft;
  persistLocalDraft(draft);

  if (state.syncTimer !== null) {
    window.clearTimeout(state.syncTimer);
    state.syncTimer = null;
  }

  /**
   * 現在の UI ドラフトをバックエンドへ送信する。
   */
  function pushDraft() {
    state.syncTimer = null;
    if (!hasBackendInvoke()) return;
    invokeBackendSilent("sync_ui_draft", { draft: buildUiDraftPayload() });
  }

  if (immediate) {
    pushDraft();
  } else {
    state.syncTimer = window.setTimeout(pushDraft, DRAFT_SYNC_DEBOUNCE_MS);
  }
}

/**
 * サーバー稼働中にマップ・ルール・MOD の変更を次回ラウンド設定へ自動反映する。
 */
export function scheduleNextRoundAutoSync() {
  if (!hasBackendInvoke()) return;
  const phase = state.serverStatus ? state.serverStatus.phase : "stopped";
  if (!phase || phase === "stopped") return;

  if (state.planSyncTimer !== null && state.planSyncTimer !== undefined) {
    window.clearTimeout(state.planSyncTimer);
    state.planSyncTimer = null;
  }

  state.planSyncTimer = window.setTimeout(function () {
    state.planSyncTimer = null;
    const curPhase = state.serverStatus ? state.serverStatus.phase : "stopped";
    if (!curPhase || curPhase === "stopped") return;
    invokeBackendSilent("update_next_round_plan", { request: buildLaunchRequest() });
  }, PLAN_SYNC_DEBOUNCE_MS);
}
