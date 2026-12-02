/**
 * @fileoverview タブ 02（マップ・試合ルール・3 グループ MOD カタログおよび排他制御）の描画と操作。
 */

import { DEFAULT_MATCH_SETTINGS, RULE_INPUT_IDS } from "./constants.js";
import { byId, onById, setTextById, setValueById, showToast } from "./dom.js";
import {
  readMatchSettingsFromForm,
  scheduleDraftSync,
  scheduleNextRoundAutoSync,
} from "./draft.js";
import { findServerModById, findServerModByNumber, state } from "./state.js";

/**
 * 選択中 MOD から排他対象 MOD ID ごとの競合リストを O(選択数) で一括構築する。
 * @returns {Map<string, Array<Record<string, any>>>} MOD ID ごとの競合リスト
 */
function buildActiveConflictsMap() {
  const conflictsByModId = new Map();
  state.selectedOptionNumbers.forEach(function (selNum) {
    const selectedMod = findServerModByNumber(selNum);
    if (!selectedMod || !selectedMod.conflictsWith || selectedMod.conflictsWith.length === 0) {
      return;
    }
    selectedMod.conflictsWith.forEach(function (conflictId) {
      if (conflictId === selectedMod.id) return;
      let list = conflictsByModId.get(conflictId);
      if (!list) {
        list = [];
        conflictsByModId.set(conflictId, list);
      }
      list.push(selectedMod);
    });
  });
  return conflictsByModId;
}

/**
 * 指定 MOD と現在競合している選択済み MOD 一覧を O(排他エッジ数) で取得する。
 * @param {Record<string, any>} mod 対象 MOD
 * @returns {Array<Record<string, any>>} 競合中の MOD 一覧
 */
function getActiveConflictsForMod(mod) {
  if (!mod.conflictsWith || mod.conflictsWith.length === 0) return [];
  const conflicting = [];
  mod.conflictsWith.forEach(function (conflictId) {
    const other = findServerModById(conflictId);
    if (other && other.id !== mod.id && state.selectedOptionNumbers.has(other.number)) {
      conflicting.push(other);
    }
  });
  return conflicting;
}

/**
 * 試合ルールオブジェクトをフォーム入力欄へ反映し、UE 起動引数プレビューを更新する。
 * @param {Record<string, number> | null | undefined} settings 試合ルール設定
 */
export function applyMatchSettingsToForm(settings) {
  if (!settings) return;
  setValueById("ruleMaxPlayers", String(settings.maxPlayers));
  setValueById("ruleDaysBlizzard", String(settings.daysBeforeBlizzard));
  setValueById("ruleDayMinutes", String(settings.dayMinutes));
  setValueById("rulePredatorDmg", String(settings.predatorDamage));
  setValueById("ruleCold", String(settings.coldIntensity));
  setValueById("ruleHunger", String(settings.hungerRate));
  setValueById("ruleCoal", String(settings.coalBurnRate));
  setValueById("ruleThralls", String(settings.thralls));
  renderUeArgPreview();
}

/**
 * 現在選択中のマップと試合ルールから UE4 起動引数プレビューを更新する。
 */
export function renderUeArgPreview() {
  const s = readMatchSettingsFromForm();
  const preview =
    state.selectedMapId +
    "?maxplayers=" + s.maxPlayers +
    "?daysbeforeblizzard=" + s.daysBeforeBlizzard +
    "?dayminutes=" + s.dayMinutes +
    "?predatordamage=" + s.predatorDamage +
    "?coldintensity=" + s.coldIntensity +
    "?hungerrate=" + s.hungerRate +
    "?coalburnrate=" + s.coalBurnRate +
    "?thralls=" + s.thralls;
  setTextById("ueArgPreview", "UE起動引数: " + preview);
}

/**
 * 選択可能なマップタイル一覧を描画する。
 */
export function renderMaps() {
  const grid = byId("mapGrid");
  if (!grid) return;
  grid.textContent = "";
  const frag = document.createDocumentFragment();
  state.maps.forEach(function (mapOpt) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "map-tile" + (state.selectedMapId === mapOpt.id ? " is-selected" : "");

    const textWrap = document.createElement("div");
    const nameEl = document.createElement("div");
    nameEl.className = "map-tile-name";
    nameEl.textContent = mapOpt.label;
    const idEl = document.createElement("div");
    idEl.className = "map-tile-id";
    idEl.textContent = mapOpt.id;
    textWrap.appendChild(nameEl);
    textWrap.appendChild(idEl);

    const diamond = document.createElement("span");
    diamond.className = "map-diamond";

    btn.appendChild(textWrap);
    btn.appendChild(diamond);
    btn.addEventListener("click", function () {
      state.selectedMapId = mapOpt.id;
      renderMaps();
      renderUeArgPreview();
      scheduleDraftSync(true);
      scheduleNextRoundAutoSync();
    });
    frag.appendChild(btn);
  });
  grid.appendChild(frag);
}

/**
 * 自動注入される標準パッチのチップ帯を描画する。
 */
export function renderDefaultMods() {
  const strip = byId("defaultModsStrip");
  if (!strip) return;
  strip.textContent = "";
  const frag = document.createDocumentFragment();
  state.defaultMods.forEach(function (m) {
    const chip = document.createElement("span");
    chip.className = "chip dark";
    chip.textContent = m.label + " (" + m.fileName + ")";
    frag.appendChild(chip);
  });
  strip.appendChild(frag);
}

/**
 * 1 件の MOD 選択カード DOM を構築する。
 * @param {Record<string, any>} mod MOD 定義 DTO
 * @param {{isClientReq: boolean, isFun: boolean, activeConflictsMap?: Map<string, Array<Record<string, any>>>}} options 表示オプション
 * @returns {HTMLDivElement} 生成されたカードラッパー要素
 */
function buildModCard(mod, options) {
  const isClientReq = Boolean(options.isClientReq);
  const isFun = Boolean(options.isFun);
  const isSelected = isClientReq
    ? state.selectedContentNumbers.has(mod.number)
    : state.selectedOptionNumbers.has(mod.number);
  const activeConflicts = isClientReq
    ? []
    : options.activeConflictsMap
      ? options.activeConflictsMap.get(mod.id) || []
      : getActiveConflictsForMod(mod);

  const isConflicted = activeConflicts.length > 0 && !isSelected;
  let stateCls = isClientReq ? " is-client-req" : " is-server-only";
  if (isFun) stateCls += " is-fun";
  if (isSelected) stateCls += " is-selected";
  if (isConflicted) stateCls += " is-conflicted";

  const wrap = document.createElement("div");
  wrap.className = "mod-card-wrap" + stateCls;

  const card = document.createElement("button");
  card.type = "button";
  card.className = "mod-card" + stateCls;

  const inner = document.createElement("div");
  inner.className = "mod-card-inner";

  const titleWrap = document.createElement("div");
  titleWrap.className = "mod-card-title-wrap";

  const numSpan = document.createElement("span");
  numSpan.className = "mod-num";
  numSpan.textContent = isClientReq ? "C" + mod.number : "#" + mod.number;

  const titleSpan = document.createElement("span");
  titleSpan.className = "mod-title";
  titleSpan.textContent = mod.label;

  titleWrap.appendChild(numSpan);
  titleWrap.appendChild(titleSpan);

  const check = document.createElement("span");
  check.className = "mod-check";
  check.textContent = isSelected ? "✓" : "";

  if (!isClientReq) {
    // 均一高さの 1 行コンパクト表示 (サーバーのみ MOD カード)
    const rightWrap = document.createElement("div");
    rightWrap.className = "mod-card-right";

    const tooltipLines = [mod.label];

    if (mod.conflictsWith && mod.conflictsWith.length > 0) {
      const conflictNames = mod.conflictsWith.map(function (cid) {
        const found = findServerModById(cid);
        return found ? found.label : cid;
      });
      tooltipLines.push("排他対象: " + conflictNames.join(" / "));
      if (isConflicted) {
        tooltipLines.push("クリックすると選択中の排他MODを自動解除して切替えます");
      }
      const confBadge = document.createElement("span");
      confBadge.className =
        "mod-inline-badge is-conflict" + (isConflicted ? " is-active-conflict" : "");
      confBadge.textContent = "排他";
      rightWrap.appendChild(confBadge);
    }

    if (mod.description) {
      tooltipLines.push(mod.description);
    }
    card.title = tooltipLines.join("\n");

    rightWrap.appendChild(check);
    inner.appendChild(titleWrap);
    inner.appendChild(rightWrap);
  } else {
    const top = document.createElement("div");
    top.className = "mod-card-top";
    top.appendChild(titleWrap);
    top.appendChild(check);
    inner.appendChild(top);

    const meta = document.createElement("div");
    meta.className = "mod-meta";

    if (mod.requirementBadge) {
      const reqChip = document.createElement("span");
      reqChip.className =
        mod.requirementBadge.indexOf("DLL") !== -1 ? "chip purple" : "chip magenta";
      reqChip.textContent = mod.requirementBadge;
      meta.appendChild(reqChip);
    }

    if (mod.requirementDetail) {
      const detChip = document.createElement("span");
      detChip.className = "chip";
      detChip.textContent = mod.requirementDetail;
      meta.appendChild(detChip);
    }

    if (meta.childNodes.length > 0) {
      inner.appendChild(meta);
    }

    if (mod.description) {
      const descEl = document.createElement("div");
      descEl.className = "mod-desc";
      descEl.textContent = mod.description;
      inner.appendChild(descEl);
    }
  }

  card.appendChild(inner);
  wrap.appendChild(card);

  card.addEventListener("click", function () {
    if (isClientReq) {
      if (state.selectedContentNumbers.has(mod.number)) {
        state.selectedContentNumbers.delete(mod.number);
      } else {
        state.selectedContentNumbers.add(mod.number);
      }
    } else {
      if (state.selectedOptionNumbers.has(mod.number)) {
        state.selectedOptionNumbers.delete(mod.number);
      } else {
        const conflicts = getActiveConflictsForMod(mod);
        if (conflicts.length > 0) {
          conflicts.forEach(function (c) {
            state.selectedOptionNumbers.delete(c.number);
          });
          const removedNames = conflicts
            .map(function (c) {
              return "「" + c.label + "」";
            })
            .join("・");
          showToast(
            "排他ルールにより " + removedNames + " を解除し、「" + mod.label + "」を選択しました",
            "warn"
          );
        }
        state.selectedOptionNumbers.add(mod.number);
      }
    }
    renderModGrids();
    scheduleDraftSync(true);
    scheduleNextRoundAutoSync();
  });

  return wrap;
}

/**
 * クライアント必須・実用系・バラエティ系の全 MOD グリッドと選択件数サマリーを描画する。
 */
export function renderModGrids() {
  const activeConflictsMap = buildActiveConflictsMap();

  const clientGrid = byId("clientRequiredModGrid");
  if (clientGrid) {
    clientGrid.textContent = "";
    const clientFrag = document.createDocumentFragment();
    state.clientRequiredMods.forEach(function (mod) {
      clientFrag.appendChild(buildModCard(mod, { isClientReq: true, isFun: false }));
    });
    clientGrid.appendChild(clientFrag);
  }

  const practicalGrid = byId("practicalModGrid");
  let practicalSelected = 0;
  if (practicalGrid) {
    practicalGrid.textContent = "";
    const practicalFrag = document.createDocumentFragment();
    state.practicalMods.forEach(function (mod) {
      if (state.selectedOptionNumbers.has(mod.number)) practicalSelected += 1;
      practicalFrag.appendChild(
        buildModCard(mod, {
          isClientReq: false,
          isFun: false,
          activeConflictsMap: activeConflictsMap,
        })
      );
    });
    practicalGrid.appendChild(practicalFrag);
  }

  const funGrid = byId("funModGrid");
  let funSelected = 0;
  if (funGrid) {
    funGrid.textContent = "";
    const funFrag = document.createDocumentFragment();
    state.funMods.forEach(function (mod) {
      if (state.selectedOptionNumbers.has(mod.number)) funSelected += 1;
      funFrag.appendChild(
        buildModCard(mod, {
          isClientReq: false,
          isFun: true,
          activeConflictsMap: activeConflictsMap,
        })
      );
    });
    funGrid.appendChild(funFrag);
  }

  const clientCount = state.selectedContentNumbers.size;
  const totalCount = state.defaultMods.length + clientCount + practicalSelected + funSelected;

  setTextById("clientModCountChip", clientCount + " 件選択中");
  setTextById("practicalModCountChip", practicalSelected + " 件選択中");
  setTextById("funModCountChip", funSelected + " 件選択中");
  setTextById("tabModBadge", "MOD " + totalCount);

  const summary = byId("modSummaryBar");
  if (summary) {
    summary.textContent = "";
    const summaryFrag = document.createDocumentFragment();
    [
      { cls: "chip info", text: "自動注入 " + state.defaultMods.length },
      { cls: "chip purple", text: "クライアント必須 " + clientCount },
      { cls: "chip warn", text: "サーバーのみ " + (practicalSelected + funSelected) },
    ].forEach(function (c) {
      const span = document.createElement("span");
      span.className = c.cls;
      span.textContent = c.text;
      summaryFrag.appendChild(span);
    });
    summary.appendChild(summaryFrag);
  }
}

/**
 * 試合ルール数値入力・ルール初期化・MOD 選択クリアボタンのイベントを登録する。
 */
export function bindModsEvents() {
  RULE_INPUT_IDS.forEach(function (id) {
    onById(id, "input", function () {
      renderUeArgPreview();
      scheduleDraftSync(false);
      scheduleNextRoundAutoSync();
    });
  });

  onById("btnResetRules", "click", function () {
    applyMatchSettingsToForm(DEFAULT_MATCH_SETTINGS);
    scheduleDraftSync(true);
    scheduleNextRoundAutoSync();
    showToast("試合ルールをデフォルトに戻しました。", "success");
  });

  onById("btnClearMods", "click", function () {
    state.selectedContentNumbers.clear();
    state.selectedOptionNumbers.clear();
    renderModGrids();
    scheduleDraftSync(true);
    scheduleNextRoundAutoSync();
    showToast("選択中のMODをすべてクリアしました。", "warn");
  });
}
