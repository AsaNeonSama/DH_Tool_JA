/**
 * @fileoverview カスタムドロップダウンポータル (nbSelect) の描画・検索・キーボード操作管理。
 */

import { NB_SELECT_CHEVRON_SVG, NB_SELECT_CONFIG } from "./constants.js";
import { byId } from "./dom.js";

/** カスタムドロップダウンポータル (nbSelect) の共有状態。 */
const nbSelectState = {
  widgetMap: new WeakMap(),
  allSelects: [],
  activeSelect: null,
  activeVisibleIdx: -1,
  visibleOptionIndices: [],
  portalOptionEls: [],
  portalReady: false,
  labelListenerBound: false,
  portalWrap: null,
  portalSearch: null,
  portalSearchInput: null,
  portalCount: null,
  portalClear: null,
  portalList: null,
  onItemFilterChange: null,
};

/**
 * アイテム検索フィルタ変更時に呼び出す外部コールバックを登録する。
 * @param {(() => void) | null} handler 変更通知コールバック
 */
export function setNbSelectItemFilterHandler(handler) {
  nbSelectState.onItemFilterChange = typeof handler === "function" ? handler : null;
}

/**
 * ドロップダウンポータル用の共有 DOM とグローバルイベントを初回のみ構築する。
 */
function nbSelectEnsurePortalDom() {
  if (nbSelectState.portalReady) return;
  nbSelectState.portalReady = true;

  const portalWrap = document.createElement("div");
  portalWrap.className = "nb-portal-wrap";
  portalWrap.setAttribute("role", "dialog");
  portalWrap.setAttribute("aria-modal", "false");

  const portalBorder = document.createElement("div");
  portalBorder.className = "nb-portal-border";

  const portalMenu = document.createElement("div");
  portalMenu.className = "nb-portal-menu";

  const portalSearch = document.createElement("div");
  portalSearch.className = "nb-portal-search";

  const portalSearchInput = document.createElement("input");
  portalSearchInput.type = "text";
  portalSearchInput.className = "nb-portal-search-input";
  portalSearchInput.placeholder = "アイテムを検索 (日本語 / Blueprint名)...";

  const portalCount = document.createElement("span");
  portalCount.className = "nb-portal-count";

  const portalClear = document.createElement("button");
  portalClear.type = "button";
  portalClear.className = "nb-portal-clear";
  portalClear.setAttribute("aria-label", "検索クリア");
  portalClear.textContent = "×";

  portalSearch.appendChild(portalSearchInput);
  portalSearch.appendChild(portalCount);
  portalSearch.appendChild(portalClear);

  const portalList = document.createElement("ul");
  portalList.className = "nb-portal-list";
  portalList.setAttribute("role", "listbox");

  portalMenu.appendChild(portalSearch);
  portalMenu.appendChild(portalList);
  portalBorder.appendChild(portalMenu);
  portalWrap.appendChild(portalBorder);
  document.body.appendChild(portalWrap);

  nbSelectState.portalWrap = portalWrap;
  nbSelectState.portalSearch = portalSearch;
  nbSelectState.portalSearchInput = portalSearchInput;
  nbSelectState.portalCount = portalCount;
  nbSelectState.portalClear = portalClear;
  nbSelectState.portalList = portalList;

  portalSearchInput.addEventListener("input", function () {
    if (!nbSelectState.activeSelect) return;
    const filterEl = byId("conItemFilter");
    if (nbSelectState.activeSelect.id === "conItemSelect" && filterEl) {
      filterEl.value = portalSearchInput.value;
      if (nbSelectState.onItemFilterChange) {
        nbSelectState.onItemFilterChange();
      }
    }
    nbSelectRenderPortalOptions(nbSelectState.activeSelect, portalSearchInput.value);
    nbSelectPositionPortal(nbSelectState.activeSelect);
  });

  portalSearchInput.addEventListener("keydown", function (event) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      nbSelectMoveActive(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      nbSelectMoveActive(-1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      nbSelectCommitActive();
    } else if (event.key === "Escape") {
      event.preventDefault();
      nbSelectClose(true);
    }
  });

  portalClear.addEventListener("click", function (event) {
    event.preventDefault();
    event.stopPropagation();
    portalSearchInput.value = "";
    if (nbSelectState.activeSelect && nbSelectState.activeSelect.id === "conItemSelect") {
      const filterEl = byId("conItemFilter");
      if (filterEl) filterEl.value = "";
      if (nbSelectState.onItemFilterChange) {
        nbSelectState.onItemFilterChange();
      }
    }
    if (nbSelectState.activeSelect) {
      nbSelectRenderPortalOptions(nbSelectState.activeSelect, "");
      nbSelectPositionPortal(nbSelectState.activeSelect);
    }
    portalSearchInput.focus();
  });

  document.addEventListener("click", function (event) {
    if (!nbSelectState.activeSelect) return;
    const target = event.target;
    if (target instanceof Node && portalWrap.contains(target)) return;
    const entry = nbSelectState.widgetMap.get(nbSelectState.activeSelect);
    if (entry && target instanceof Node && entry.root.contains(target)) return;
    nbSelectClose(false);
  });

  document.addEventListener("keydown", function (event) {
    if (!nbSelectState.activeSelect) return;
    if (document.activeElement === portalSearchInput) return;
    if (event.key === "Escape") {
      event.preventDefault();
      nbSelectClose(true);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      nbSelectMoveActive(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      nbSelectMoveActive(-1);
    } else if (event.key === "Home") {
      event.preventDefault();
      nbSelectSetActiveVisible(0);
    } else if (event.key === "End") {
      event.preventDefault();
      nbSelectSetActiveVisible(nbSelectState.visibleOptionIndices.length - 1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      nbSelectCommitActive();
    } else if (event.key === "Tab") {
      nbSelectClose(false);
    }
  });

  window.addEventListener("resize", function () {
    if (nbSelectState.activeSelect) {
      nbSelectPositionPortal(nbSelectState.activeSelect);
    }
  });

  window.addEventListener(
    "scroll",
    function (event) {
      if (!nbSelectState.activeSelect) return;
      if (event.target instanceof Node && portalWrap.contains(event.target)) return;
      nbSelectPositionPortal(nbSelectState.activeSelect);
    },
    true
  );
}

/**
 * ネイティブ select 要素で現在選択されている表示ラベルを返す。
 * @param {HTMLSelectElement} select 対象 select 要素
 * @returns {string} 選択中オプションの表示文字列
 */
function nbSelectGetSelectedText(select) {
  const idx = select.selectedIndex;
  if (idx >= 0 && select.options[idx]) {
    return select.options[idx].textContent || "";
  }
  return select.options[0] ? select.options[0].textContent || "" : "";
}

/**
 * 単一 select に対応するカスタムトリガーの表示と無効状態を同期する。
 * @param {HTMLSelectElement | null} select 対象 select 要素
 */
export function nbSelectRefresh(select) {
  if (!select) return;
  const entry = nbSelectState.widgetMap.get(select);
  if (!entry) return;
  entry.valueEl.textContent = nbSelectGetSelectedText(select);
  entry.trigger.disabled = Boolean(select.disabled);
}

/**
 * 登録済みすべてのカスタムセレクトの表示を同期する。
 */
export function nbSelectRefreshAll() {
  for (let i = 0; i < nbSelectState.allSelects.length; i++) {
    nbSelectRefresh(nbSelectState.allSelects[i]);
  }
}

/**
 * カスタムセレクトの表示状態を切り替える。
 * @param {HTMLSelectElement | null} select 対象 select 要素
 * @param {boolean} visible 表示するかどうか
 */
export function nbSelectSetVisible(select, visible) {
  if (!select) return;
  const entry = nbSelectState.widgetMap.get(select);
  if (!entry) return;
  entry.root.style.display = visible ? "" : "none";
  if (!visible && nbSelectState.activeSelect === select) {
    nbSelectClose(false);
  }
}

/**
 * 表示中の候補リスト内でキーボードフォーカス位置を O(1) で更新する。
 * @param {number} visIdx 表示インデックス
 */
function nbSelectSetActiveVisible(visIdx) {
  const items = nbSelectState.portalOptionEls;
  if (items.length === 0) {
    nbSelectState.activeVisibleIdx = -1;
    return;
  }
  const clamped = Math.max(0, Math.min(items.length - 1, visIdx));
  const prevIdx = nbSelectState.activeVisibleIdx;
  if (prevIdx >= 0 && prevIdx < items.length && prevIdx !== clamped) {
    items[prevIdx].classList.remove("is-active");
  }
  nbSelectState.activeVisibleIdx = clamped;
  items[clamped].classList.add("is-active");
  items[clamped].scrollIntoView({ block: "nearest" });
}

/**
 * フォーカス中の候補インデックスを循環移動させる。
 * @param {number} delta 移動量
 */
function nbSelectMoveActive(delta) {
  const count = nbSelectState.visibleOptionIndices.length;
  if (count === 0) return;
  const next =
    nbSelectState.activeVisibleIdx < 0
      ? 0
      : (nbSelectState.activeVisibleIdx + delta + count) % count;
  nbSelectSetActiveVisible(next);
}

/**
 * 指定オプションを選択確定し、必要に応じて change イベントを発火する。
 * @param {number} optionIdx ネイティブ select のオプション番号
 */
function nbSelectCommitOptionIndex(optionIdx) {
  if (!nbSelectState.activeSelect) return;
  const target = nbSelectState.activeSelect;
  if (optionIdx >= 0 && optionIdx < target.options.length) {
    const changed = target.selectedIndex !== optionIdx;
    target.selectedIndex = optionIdx;
    nbSelectRefresh(target);
    nbSelectClose(true);
    if (changed) {
      target.dispatchEvent(new Event("change", { bubbles: true }));
    }
  } else {
    nbSelectClose(true);
  }
}

/**
 * 現在ハイライト中の候補を確定してポータルを閉じる。
 */
function nbSelectCommitActive() {
  if (
    nbSelectState.activeVisibleIdx >= 0 &&
    nbSelectState.activeVisibleIdx < nbSelectState.visibleOptionIndices.length
  ) {
    nbSelectCommitOptionIndex(nbSelectState.visibleOptionIndices[nbSelectState.activeVisibleIdx]);
  } else {
    nbSelectClose(true);
  }
}

/**
 * 検索クエリで絞り込んだ候補一覧をポータルへ描画する。
 * @param {HTMLSelectElement} select 対象 select 要素
 * @param {string} rawQuery 検索文字列
 */
function nbSelectRenderPortalOptions(select, rawQuery) {
  const portalList = nbSelectState.portalList;
  if (!portalList) return;

  const query = (rawQuery || "").trim().toLowerCase();
  const total = select.options.length;
  const selectedIdx = select.selectedIndex;

  portalList.textContent = "";
  nbSelectState.visibleOptionIndices = [];
  nbSelectState.portalOptionEls = [];
  nbSelectState.activeVisibleIdx = -1;
  let selectedVisiblePos = -1;

  const frag = document.createDocumentFragment();
  for (let i = 0; i < total; i += 1) {
    const opt = select.options[i];
    const label = opt.textContent || "";
    const val = opt.value || "";
    if (
      query &&
      label.toLowerCase().indexOf(query) === -1 &&
      val.toLowerCase().indexOf(query) === -1
    ) {
      continue;
    }
    const visPos = nbSelectState.visibleOptionIndices.length;
    nbSelectState.visibleOptionIndices.push(i);
    if (i === selectedIdx) selectedVisiblePos = visPos;

    const li = document.createElement("li");
    li.className = "nb-portal-option" + (i === selectedIdx ? " is-selected" : "");
    li.setAttribute("role", "option");
    li.setAttribute("aria-selected", i === selectedIdx ? "true" : "false");

    const textSpan = document.createElement("span");
    textSpan.textContent = label;

    const mark = document.createElement("span");
    mark.className = "nb-opt-mark";
    mark.setAttribute("aria-hidden", "true");

    li.appendChild(textSpan);
    li.appendChild(mark);

    li.addEventListener("mouseenter", function () {
      nbSelectSetActiveVisible(visPos);
    });

    li.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      nbSelectCommitOptionIndex(i);
    });

    nbSelectState.portalOptionEls.push(li);
    frag.appendChild(li);
  }

  if (select.getAttribute("data-searchable") === "true") {
    if (nbSelectState.portalCount) {
      nbSelectState.portalCount.textContent =
        nbSelectState.visibleOptionIndices.length + " / " + total;
    }
    if (nbSelectState.portalClear) {
      nbSelectState.portalClear.classList.toggle("is-visible", Boolean(rawQuery));
    }
  }

  if (nbSelectState.visibleOptionIndices.length === 0) {
    const empty = document.createElement("li");
    empty.className = "nb-portal-empty";
    empty.textContent = "一致する項目がありません";
    portalList.appendChild(empty);
    nbSelectState.activeVisibleIdx = -1;
  } else {
    portalList.appendChild(frag);
    nbSelectSetActiveVisible(selectedVisiblePos >= 0 ? selectedVisiblePos : 0);
  }
}

/**
 * トリガー要素の画面座標に合わせてドロップダウンポータルの位置と高さ（既定 3 件表示・下方優先）を計算する。
 * @param {HTMLSelectElement} select 対象 select 要素
 */
function nbSelectPositionPortal(select) {
  const entry = nbSelectState.widgetMap.get(select);
  const portalWrap = nbSelectState.portalWrap;
  const portalList = nbSelectState.portalList;
  if (!entry || !portalWrap || !portalList) return;

  const rect = entry.trigger.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) {
    nbSelectClose(false);
    return;
  }
  const cfg = NB_SELECT_CONFIG;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const firstOpt = nbSelectState.portalOptionEls[0] || null;
  const optionH =
    firstOpt && firstOpt.offsetHeight > 0 ? firstOpt.offsetHeight : cfg.fallbackOptionHeightPx;
  const threeItemsBodyH =
    cfg.listPaddingTopPx +
    optionH * cfg.defaultVisibleItems +
    cfg.optionGapPx * (cfg.defaultVisibleItems - 1);
  const maxListH =
    nbSelectState.visibleOptionIndices.length > cfg.defaultVisibleItems
      ? threeItemsBodyH + cfg.optionGapPx
      : threeItemsBodyH + cfg.listPaddingBottomPx + 2;
  const searchOverhead =
    select.getAttribute("data-searchable") === "true" ? cfg.searchBarOverheadPx : 0;

  const width = Math.min(
    Math.max(rect.width, cfg.minPortalWidthPx),
    vw - cfg.viewportMarginPx * 2
  );
  const left = Math.max(
    cfg.viewportMarginPx,
    Math.min(rect.left, vw - width - cfg.viewportMarginPx)
  );
  portalWrap.style.width = Math.round(width) + "px";
  portalWrap.style.left = Math.round(left) + "px";

  const spaceBelow = vh - rect.bottom - cfg.viewportMarginPx - cfg.triggerGapPx;
  const spaceAbove = rect.top - cfg.viewportMarginPx - cfg.triggerGapPx;
  const desiredListH = Math.min(portalList.scrollHeight, maxListH);
  const desiredTotalH = desiredListH + searchOverhead + cfg.portalBorderOverheadPx;

  if (spaceBelow < desiredTotalH && spaceAbove > spaceBelow) {
    const listMaxH = Math.max(
      cfg.minListHeightPx,
      Math.min(maxListH, spaceAbove - searchOverhead - cfg.portalBorderOverheadPx)
    );
    portalList.style.maxHeight = Math.floor(listMaxH) + "px";
    const actualH =
      portalWrap.offsetHeight ||
      Math.min(desiredTotalH, listMaxH + searchOverhead + cfg.portalBorderOverheadPx);
    portalWrap.style.top =
      Math.max(cfg.viewportMarginPx, Math.round(rect.top - actualH - cfg.triggerGapPx)) + "px";
  } else {
    const listMaxH = Math.max(
      cfg.minListHeightPx,
      Math.min(maxListH, spaceBelow - searchOverhead - cfg.portalBorderOverheadPx)
    );
    portalList.style.maxHeight = Math.floor(listMaxH) + "px";
    portalWrap.style.top = Math.round(rect.bottom + cfg.triggerGapPx) + "px";
  }
}

/**
 * 指定 select のドロップダウンポータルを開く。
 * @param {HTMLSelectElement} select 対象 select 要素
 */
function nbSelectOpen(select) {
  nbSelectEnsurePortalDom();
  const entry = nbSelectState.widgetMap.get(select);
  if (!entry || entry.trigger.disabled) return;
  if (nbSelectState.activeSelect && nbSelectState.activeSelect !== select) {
    nbSelectClose(false);
  }

  nbSelectState.activeSelect = select;
  entry.root.classList.add("is-open");
  entry.trigger.setAttribute("aria-expanded", "true");

  const searchable = select.getAttribute("data-searchable") === "true";
  if (nbSelectState.portalSearch) {
    nbSelectState.portalSearch.classList.toggle("is-visible", searchable);
  }
  let initialQuery = "";
  if (searchable) {
    const filterEl = select.id === "conItemSelect" ? byId("conItemFilter") : null;
    initialQuery = filterEl ? filterEl.value || "" : "";
    if (nbSelectState.portalSearchInput) {
      nbSelectState.portalSearchInput.value = initialQuery;
    }
  } else if (nbSelectState.portalSearchInput) {
    nbSelectState.portalSearchInput.value = "";
  }

  nbSelectRenderPortalOptions(select, initialQuery);
  if (nbSelectState.portalWrap) {
    nbSelectState.portalWrap.classList.add("is-open");
  }
  nbSelectPositionPortal(select);

  if (searchable) {
    window.requestAnimationFrame(function () {
      if (nbSelectState.activeSelect === select && nbSelectState.portalSearchInput) {
        nbSelectState.portalSearchInput.focus();
        nbSelectState.portalSearchInput.select();
      }
    });
  }
}

/**
 * 開いているドロップダウンポータルを閉じ、必要に応じトリガーへフォーカスを戻す。
 * @param {boolean} restoreFocus トリガーへフォーカスを戻すか
 */
export function nbSelectClose(restoreFocus) {
  if (!nbSelectState.activeSelect) return;
  const prev = nbSelectState.activeSelect;
  const entry = nbSelectState.widgetMap.get(prev);
  nbSelectState.activeSelect = null;
  nbSelectState.activeVisibleIdx = -1;
  nbSelectState.visibleOptionIndices = [];
  nbSelectState.portalOptionEls = [];

  if (entry) {
    entry.root.classList.remove("is-open");
    entry.trigger.setAttribute("aria-expanded", "false");
  }
  if (nbSelectState.portalWrap) {
    nbSelectState.portalWrap.classList.remove("is-open");
  }
  if (restoreFocus && entry && entry.trigger.isConnected) {
    entry.trigger.focus({ preventScroll: true });
  }
}

/**
 * 単一のネイティブ select 要素をカスタムドロップダウンウィジェットで装飾する。
 * @param {HTMLSelectElement} select 対象 select 要素
 */
function nbSelectEnhanceOne(select) {
  if (!select || nbSelectState.widgetMap.has(select)) {
    nbSelectRefresh(select);
    return;
  }
  nbSelectEnsurePortalDom();

  select.classList.add("native-select-hidden");
  select.setAttribute("tabindex", "-1");
  select.setAttribute("aria-hidden", "true");

  const root = document.createElement("div");
  root.className = "nb-select";
  root.dataset.nbFor = select.id || "";

  const shell = document.createElement("div");
  shell.className = "nb-select-shell";

  const trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = "nb-select-trigger";
  trigger.setAttribute("aria-haspopup", "listbox");
  trigger.setAttribute("aria-expanded", "false");

  const valueEl = document.createElement("span");
  valueEl.className = "nb-select-value";

  const chevron = document.createElement("span");
  chevron.className = "nb-select-chevron";
  chevron.setAttribute("aria-hidden", "true");
  chevron.innerHTML = NB_SELECT_CHEVRON_SVG;

  trigger.appendChild(valueEl);
  trigger.appendChild(chevron);
  shell.appendChild(trigger);
  root.appendChild(shell);

  const entry = { root: root, trigger: trigger, valueEl: valueEl, select: select };
  nbSelectState.widgetMap.set(select, entry);
  nbSelectState.allSelects.push(select);
  select.insertAdjacentElement("afterend", root);
  nbSelectRefresh(select);

  trigger.addEventListener("click", function (event) {
    event.preventDefault();
    event.stopPropagation();
    if (nbSelectState.activeSelect === select) {
      nbSelectClose(false);
    } else {
      nbSelectOpen(select);
    }
  });

  trigger.addEventListener("keydown", function (event) {
    if (
      event.key === "ArrowDown" ||
      event.key === "ArrowUp" ||
      event.key === "Enter" ||
      event.key === " "
    ) {
      event.preventDefault();
      event.stopPropagation();
      if (nbSelectState.activeSelect !== select) {
        nbSelectOpen(select);
      } else if (event.key === "ArrowDown") {
        nbSelectMoveActive(1);
      } else if (event.key === "ArrowUp") {
        nbSelectMoveActive(-1);
      } else {
        nbSelectCommitActive();
      }
    } else if (event.key === "Escape" && nbSelectState.activeSelect === select) {
      event.preventDefault();
      event.stopPropagation();
      nbSelectClose(true);
    }
  });

  select.addEventListener("change", function () {
    nbSelectRefresh(select);
  });
}

/**
 * ページ内の全 `.nb-select-native` 要素をカスタムドロップダウンへ変換し、label 連携を登録する。
 */
export function nbSelectEnhanceAll() {
  document.querySelectorAll("select.nb-select-native").forEach(nbSelectEnhanceOne);
  if (nbSelectState.labelListenerBound) return;
  nbSelectState.labelListenerBound = true;
  document.addEventListener("click", function (event) {
    const label = event.target instanceof Element ? event.target.closest("label[for]") : null;
    if (!label) return;
    const targetId = label.getAttribute("for");
    if (!targetId) return;
    const targetEl = byId(targetId);
    if (targetEl && targetEl.tagName === "SELECT" && nbSelectState.widgetMap.has(targetEl)) {
      event.preventDefault();
      event.stopPropagation();
      if (nbSelectState.activeSelect === targetEl) {
        nbSelectClose(false);
      } else {
        nbSelectOpen(targetEl);
      }
    }
  });
}

/**
 * select 要素の選択肢を再構築し、初期選択値とカスタム表示を同期する。
 * @param {HTMLSelectElement | null} selectEl 対象 select 要素
 * @param {Array<{value: string, label: string}>} items 選択肢一覧
 * @param {string | null | undefined} selectedValue 選択値
 */
export function populateSelect(selectEl, items, selectedValue) {
  if (!selectEl || !Array.isArray(items)) return;
  selectEl.textContent = "";
  const frag = document.createDocumentFragment();
  let hasMatch = false;
  for (let i = 0; i < items.length; i++) {
    const item = items[i];
    const opt = document.createElement("option");
    opt.value = item.value;
    opt.textContent = item.label;
    if (selectedValue !== undefined && selectedValue !== null && item.value === selectedValue) {
      hasMatch = true;
    }
    frag.appendChild(opt);
  }
  selectEl.appendChild(frag);
  if (selectedValue !== undefined && selectedValue !== null) {
    if (hasMatch) {
      selectEl.value = selectedValue;
    } else if (items.length > 0) {
      selectEl.value = items[0].value;
    }
  }
  nbSelectRefresh(selectEl);
}
