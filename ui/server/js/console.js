/**
 * @fileoverview タブ 01（アプリ内管理者コンソール）のフォーム描画・要求構築・送信制御。
 */

import {
  COMMAND_PREFIX_MAP,
  CONSOLE_CHANGE_INPUT_IDS,
  CONSOLE_LOG_EMPTY_TEXT,
  CONSOLE_TEXT_INPUT_IDS,
  STORAGE_PRESET_SHORT_LABELS,
} from "./constants.js";
import {
  byId,
  getCheckedById,
  getValueById,
  onById,
  setCheckedById,
  setDisplayById,
  setValueById,
  showToast,
} from "./dom.js";
import { readConsoleDraftFromForm, scheduleDraftSync } from "./draft.js";
import { callBackend } from "./ipc.js";
import { renderLogEntries } from "./logs.js";
import {
  nbSelectClose,
  nbSelectRefreshAll,
  nbSelectSetVisible,
  populateSelect,
} from "./select.js";
import { findStatusSpec, state } from "./state.js";

/**
 * チャット送信テキストエリアの高さを 3 行〜送信ボタン直前までの範囲で動的調整する。
 */
export function syncChatTextareaHeight() {
  const textarea = byId("conChatMessage");
  const chatPanel = byId("conPanelChat");
  if (!textarea || !chatPanel || chatPanel.style.display === "none") return;
  const taRect = textarea.getBoundingClientRect();
  if (taRect.width <= 0) return;

  const cs = window.getComputedStyle(textarea);
  const lineHeight = parseFloat(cs.lineHeight) || 20;
  const padY = (parseFloat(cs.paddingTop) || 0) + (parseFloat(cs.paddingBottom) || 0);
  const borderY = (parseFloat(cs.borderTopWidth) || 0) + (parseFloat(cs.borderBottomWidth) || 0);
  const minHeight = Math.ceil(lineHeight * 3 + padY + borderY);

  const fields = textarea.closest(".console-form-fields");
  const card = textarea.closest(".console-form-card");
  const footer = card ? card.querySelector(".console-form-footer") : null;
  const submitBtn = byId("btnConsoleSubmit");
  const submitWrap = submitBtn ? submitBtn.closest(".nb-cta-wrap") || submitBtn : null;

  let maxBottom = taRect.top + minHeight;
  if (fields) {
    const fieldsRect = fields.getBoundingClientRect();
    // テキストエリアの影切れやカード内スクロール発生を防ぐため下端余白を確保する
    maxBottom = fieldsRect.bottom - 6;
  }
  if (footer) {
    const footerTop = footer.getBoundingClientRect().top;
    maxBottom = Math.min(maxBottom, footerTop - 6);
  }
  if (submitWrap) {
    const submitTop = submitWrap.getBoundingClientRect().top;
    maxBottom = Math.min(maxBottom, submitTop - 14);
  }

  const maxHeight = Math.max(minHeight, Math.floor(maxBottom - taRect.top));
  textarea.style.minHeight = minHeight + "px";
  textarea.style.maxHeight = maxHeight + "px";
  textarea.style.height = minHeight + "px";

  const neededHeight = Math.ceil(textarea.scrollHeight + borderY);
  if (neededHeight > maxHeight) {
    textarea.style.height = maxHeight + "px";
    textarea.style.overflowY = "auto";
  } else {
    textarea.style.height = Math.max(minHeight, neededHeight) + "px";
    textarea.style.overflowY = "hidden";
  }
}

/**
 * 管理者コンソールの各セレクト候補と初期ドラフト値をフォームへ反映する。
 */
export function hydrateConsoleCatalogAndDraft() {
  const cat = state.consoleCatalog;
  const draft = state.consoleDraft;
  if (!cat || !draft) return;

  populateSelect(byId("conTargetRole"), cat.roles, draft.targetRole);
  populateSelect(byId("conCommandType"), cat.commandTypes, draft.consoleOrder);
  populateSelect(byId("conSummon"), cat.summons, draft.summonTarget);
  populateSelect(byId("conSpellCharge"), cat.spellCharges, draft.spellCharge);
  populateSelect(byId("conBlizzard"), cat.blizzardIntensities, draft.blizzardIntensity);
  populateSelect(byId("conSlomo"), cat.slomos, draft.slomo);
  populateSelect(
    byId("conStatusProp"),
    cat.statuses.map(function (s) {
      return { value: s.value, label: s.label };
    }),
    draft.statusProp
  );

  setValueById("conCustomTarget", draft.customTarget || "");
  setCheckedById("conAutoBroadcast", Boolean(draft.autoBroadcast));
  setValueById("conIsThrall", draft.isThrall || "1");
  setValueById("conGod", draft.god || "1");
  setValueById("conEndMatch", draft.endMatch || "1");
  setValueById("conRawCommand", draft.rawCommand || "");
  setValueById("conStatusToggle", draft.statusToggle || "1");
  setValueById("conStatusNumber", draft.statusNumber || "100");
  setValueById("conItemFilter", draft.itemFilter || "");
  setValueById("conItemCount", draft.itemCount || "1");
  setValueById("conStorageLimit", draft.storageLimit || "10");
  setCheckedById("conChatBroadcast", Boolean(draft.chatBroadcast));
  setValueById("conChatMessage", draft.chatMessage || "");

  populateSelect(byId("conItemSelect"), cat.items, draft.itemPath);
  nbSelectRefreshAll();
  renderItemCountPresets();
  renderStoragePresets();
  renderConsoleVisibility();
}

/**
 * アイテム付与個数のクイックプリセットボタン群を描画する。
 */
function renderItemCountPresets() {
  const cat = state.consoleCatalog;
  const box = byId("conItemCountPresets");
  if (!cat || !box || !Array.isArray(cat.itemCounts)) return;
  box.textContent = "";
  const curVal = getValueById("conItemCount");
  const frag = document.createDocumentFragment();
  cat.itemCounts.forEach(function (cnt) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "preset-btn" + (curVal === String(cnt) ? " is-active" : "");
    btn.textContent = "x" + cnt;
    btn.addEventListener("click", function () {
      setValueById("conItemCount", String(cnt));
      renderItemCountPresets();
      scheduleDraftSync(false);
    });
    frag.appendChild(btn);
  });
  box.appendChild(frag);
}

/**
 * ストレージ容量のクイックプリセットボタン群を描画する。
 */
function renderStoragePresets() {
  const cat = state.consoleCatalog;
  const box = byId("conStoragePresets");
  if (!cat || !box || !Array.isArray(cat.storages)) return;
  box.textContent = "";
  const curVal = getValueById("conStorageLimit");
  const frag = document.createDocumentFragment();
  cat.storages.forEach(function (st) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "preset-btn" + (curVal === st.value ? " is-active" : "");
    btn.textContent = STORAGE_PRESET_SHORT_LABELS[st.value] || st.value + " (" + st.label + ")";
    btn.title = st.value + " (" + st.label + ")";
    btn.addEventListener("click", function () {
      setValueById("conStorageLimit", st.value);
      renderStoragePresets();
      scheduleDraftSync(false);
    });
    frag.appendChild(btn);
  });
  box.appendChild(frag);
}

/**
 * 選択中の管理者操作・コマンド種別・ステータス種別に応じてサブフォーム表示を切り替える。
 */
export function renderConsoleVisibility() {
  nbSelectClose(false);
  const draft = state.consoleDraft;
  if (!draft) return;
  const op = draft.operation || "console_command";

  document.querySelectorAll("[data-op-wrap]").forEach(function (wrap) {
    wrap.classList.toggle("is-active", wrap.getAttribute("data-op-wrap") === op);
  });

  const isChatBroadcast = op === "send_thrall_msg" && getCheckedById("conChatBroadcast");
  setDisplayById("consoleTargetGroup", isChatBroadcast ? "none" : "flex");

  const useCustom = draft.targetMode === "custom";
  const btnTargetRole = byId("btnTargetRole");
  const btnTargetCustom = byId("btnTargetCustom");
  if (btnTargetRole) btnTargetRole.classList.toggle("is-active", !useCustom);
  if (btnTargetCustom) btnTargetCustom.classList.toggle("is-active", useCustom);
  nbSelectSetVisible(byId("conTargetRole"), !useCustom);
  setDisplayById("conCustomTarget", useCustom ? "block" : "none");

  setDisplayById("conPanelCommand", op === "console_command" ? "flex" : "none");
  setDisplayById("conPanelStatus", op === "set_human" ? "flex" : "none");
  setDisplayById("conPanelItem", op === "add_item" ? "flex" : "none");
  setDisplayById("conPanelStorage", op === "set_storage" ? "flex" : "none");
  setDisplayById("conPanelChat", op === "send_thrall_msg" ? "flex" : "none");
  setDisplayById("conPanelKick", op === "kick_player" ? "flex" : "none");
  setDisplayById("conAutoBroadcastWrap", op === "send_thrall_msg" ? "none" : "flex");
  if (op === "send_thrall_msg") {
    window.requestAnimationFrame(syncChatTextareaHeight);
  }

  // コマンド種別ごとのサブ入力欄を切り替える
  const cmdType = getValueById("conCommandType") || "summon";
  setDisplayById("conSubSummon", cmdType === "summon" ? "flex" : "none");
  setDisplayById("conSubThrall", cmdType === "isThrall" ? "flex" : "none");
  setDisplayById("conSubSpellCharge", cmdType === "spellCharge" ? "flex" : "none");
  setDisplayById("conSubBlizzard", cmdType === "blizzardIntensity" ? "flex" : "none");
  setDisplayById("conSubSlomo", cmdType === "slomo" ? "flex" : "none");
  setDisplayById("conSubGod", cmdType === "god" ? "flex" : "none");
  setDisplayById("conSubEndMatch", cmdType === "endMatch" ? "flex" : "none");
  setDisplayById("conSubRaw", cmdType === "raw" ? "flex" : "none");

  // ステータス項目のトグル入力と数値入力を切り替える
  const statusProp = getValueById("conStatusProp") || "bSpiritWalking";
  const statusMeta = findStatusSpec(statusProp);
  const isToggle = statusMeta ? Boolean(statusMeta.isToggle) : false;
  setDisplayById("conStatusToggleWrap", isToggle ? "flex" : "none");
  setDisplayById("conStatusNumWrap", isToggle ? "none" : "flex");
}

/**
 * 管理者コンソールの現在の入力内容からバックエンド送信用アクション要求を生成する。
 * @returns {Record<string, unknown> | null} アクション要求（不正時は null）
 */
function buildConsoleActionRequest() {
  const draft = readConsoleDraftFromForm();
  const targetPlayer =
    draft.targetMode === "custom" ? draft.customTarget.trim() : draft.targetRole;

  switch (draft.operation) {
    case "console_command": {
      let fullCommand = "";
      if (draft.consoleOrder === "raw") {
        fullCommand = draft.rawCommand.trim();
      } else {
        const prefix = COMMAND_PREFIX_MAP[draft.consoleOrder] || draft.consoleOrder;
        let argVal = "";
        if (draft.consoleOrder === "summon") argVal = draft.summonTarget;
        else if (draft.consoleOrder === "isThrall") argVal = draft.isThrall;
        else if (draft.consoleOrder === "spellCharge") argVal = draft.spellCharge;
        else if (draft.consoleOrder === "blizzardIntensity") argVal = draft.blizzardIntensity;
        else if (draft.consoleOrder === "slomo") argVal = draft.slomo;
        else if (draft.consoleOrder === "god") argVal = draft.god;
        else if (draft.consoleOrder === "endMatch") argVal = draft.endMatch;
        fullCommand = prefix + " " + argVal;
      }
      return {
        action: "console_command",
        playerName: targetPlayer,
        command: fullCommand,
        autoBroadcast: draft.autoBroadcast,
      };
    }
    case "set_human": {
      const statusMeta = findStatusSpec(draft.statusProp);
      const isToggle = statusMeta ? Boolean(statusMeta.isToggle) : false;
      return {
        action: "set_human",
        playerName: targetPlayer,
        propName: draft.statusProp,
        value: isToggle ? draft.statusToggle : draft.statusNumber,
        autoBroadcast: draft.autoBroadcast,
      };
    }
    case "add_item":
      return {
        action: "add_item",
        playerName: targetPlayer,
        itemName: draft.itemPath,
        count: draft.itemCount,
        autoBroadcast: draft.autoBroadcast,
      };
    case "set_storage":
      return {
        action: "set_storage",
        playerName: targetPlayer,
        limit: draft.storageLimit,
        autoBroadcast: draft.autoBroadcast,
      };
    case "send_thrall_msg":
      return {
        action: "send_thrall_msg",
        playerName: targetPlayer,
        msg: draft.chatMessage,
        broadcast: draft.chatBroadcast,
      };
    case "kick_player":
      return {
        action: "kick_player",
        playerName: targetPlayer,
        autoBroadcast: draft.autoBroadcast,
      };
    default:
      return null;
  }
}

/**
 * 管理者コンソールタブ内の操作タイル・フォーム入力・送信およびログクリアのイベントを登録する。
 */
export function bindConsoleEvents() {
  // 管理者コンソール操作種別タイル
  document.querySelectorAll("[data-op]").forEach(function (btn) {
    btn.addEventListener("click", function () {
      if (!state.consoleDraft) return;
      state.consoleDraft.operation = btn.getAttribute("data-op");
      renderConsoleVisibility();
      scheduleDraftSync(true);
    });
  });

  onById("btnTargetRole", "click", function () {
    if (!state.consoleDraft) return;
    state.consoleDraft.targetMode = "role";
    renderConsoleVisibility();
    scheduleDraftSync(true);
  });

  onById("btnTargetCustom", "click", function () {
    if (!state.consoleDraft) return;
    state.consoleDraft.targetMode = "custom";
    renderConsoleVisibility();
    scheduleDraftSync(true);
  });

  // 管理者コンソール選択系フォーム変更時の即時同期
  CONSOLE_CHANGE_INPUT_IDS.forEach(function (id) {
    onById(id, "change", function () {
      renderConsoleVisibility();
      scheduleDraftSync(true);
    });
  });

  CONSOLE_TEXT_INPUT_IDS.forEach(function (id) {
    onById(id, "input", function () {
      scheduleDraftSync(false);
    });
  });

  onById("conChatMessage", "input", function () {
    syncChatTextareaHeight();
    scheduleDraftSync(false);
  });

  window.addEventListener("resize", function () {
    syncChatTextareaHeight();
  });

  onById("conItemCount", "input", function () {
    renderItemCountPresets();
    scheduleDraftSync(false);
  });

  onById("conStorageLimit", "input", function () {
    renderStoragePresets();
    scheduleDraftSync(false);
  });

  // 管理者コンソール送信ボタン
  onById("btnConsoleSubmit", "click", async function () {
    if (state.submittingConsole) return;
    const req = buildConsoleActionRequest();
    const btn = byId("btnConsoleSubmit");
    if (!req || !btn) return;
    state.submittingConsole = true;
    btn.disabled = true;
    btn.classList.add("is-sending");
    btn.setAttribute("aria-busy", "true");
    try {
      const res = await callBackend("execute_admin_console_action", { request: req });
      const toastType =
        res && res.ok
          ? res.code === "API_HIGH_VALUE_WARNING"
            ? "warn"
            : "success"
          : "error";
      showToast(res ? res.message : "", toastType);
    } catch (err) {
      showToast(String(err), "error");
    } finally {
      state.submittingConsole = false;
      btn.classList.remove("is-sending");
      btn.removeAttribute("aria-busy");
      btn.disabled = false;
    }
  });

  onById("btnClearConsoleLogs", "click", async function () {
    try {
      await callBackend("clear_console_logs");
      state.consoleLogs = [];
      renderLogEntries("consoleLogBox", state.consoleLogs, CONSOLE_LOG_EMPTY_TEXT, true);
    } catch (err) {
      showToast(String(err), "error");
    }
  });
}
