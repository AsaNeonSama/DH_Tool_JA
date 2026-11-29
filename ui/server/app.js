/**
 * @file DH_TOOL_JA_ServerLauncher デスクトップ GUI フロントエンド制御スクリプト。
 * 管理者コンソール送信、試合・MOD 設定、サーバー監視、基本設定の各タブと
 * Tauri v2 IPC およびリアルタイムイベント購読を管理する。
 */
"use strict";

(function () {
  const tauriGlobal = window.__TAURI__;
  const invoke = tauriGlobal && tauriGlobal.core ? tauriGlobal.core.invoke : null;
  const listen = tauriGlobal && tauriGlobal.event ? tauriGlobal.event.listen : null;
  const DRAFT_STORAGE_KEY = "dh_server_launcher_ui_draft_v1";

  const COMMAND_PREFIX_MAP = {
    summon: "summon",
    isThrall: "setisthrall",
    spellCharge: "setspellcharge",
    blizzardIntensity: "setblizzardintensity",
    slomo: "slomo",
    god: "god",
    endMatch: "endmatch",
  };

  const STORAGE_PRESET_SHORT_LABELS = {
    "10": "10 (通常)",
    "20": "20 (2倍)",
    "30": "30 (3倍)",
  };

  const state = {
    activeTab: "console",
    config: null,
    configDraft: null,
    autoRestartWatchdog: true,
    serverExeExists: false,
    legacyFridaDllDetected: false,
    consoleCatalog: null,
    consoleDraft: null,
    maps: [],
    defaultMods: [],
    clientRequiredMods: [],
    practicalMods: [],
    funMods: [],
    conflictPairs: [],
    serverModById: new Map(),
    serverModByNumber: new Map(),
    statusSpecByValue: new Map(),
    selectedMapId: "Departure_Persistent",
    selectedContentNumbers: new Set(),
    selectedOptionNumbers: new Set(),
    serverStatus: null,
    consoleLogs: [],
    serverLogs: [],
    syncTimer: null,
    planSyncTimer: null,
    submittingConsole: false,
    licenseText: null,
  };

  // ==================== リロード・コンテキストメニュー・ヘッダー最大化抑止 ====================
  document.addEventListener(
    "contextmenu",
    function (event) {
      event.preventDefault();
    },
    { capture: true }
  );

  // カスタムヘッダー上のダブルクリック最大化を抑止し、単一ドラッグ移動のみ維持する
  window.addEventListener(
    "dblclick",
    function (event) {
      const target = event.target instanceof Element ? event.target : null;
      if (target && target.closest(".app-header, .neon-ribbon, [data-tauri-drag-region]")) {
        event.preventDefault();
        event.stopPropagation();
      }
    },
    { capture: true }
  );

  window.addEventListener(
    "mousedown",
    function (event) {
      const target = event.target instanceof Element ? event.target : null;
      if (
        event.detail >= 2 &&
        target &&
        target.closest(".app-header, .neon-ribbon, [data-tauri-drag-region]")
      ) {
        event.preventDefault();
        event.stopPropagation();
      }
    },
    { capture: true }
  );

  window.addEventListener(
    "keydown",
    function (event) {
      const key = (event.key || "").toLowerCase();
      const ctrlOrMeta = event.ctrlKey || event.metaKey;
      const isReloadShortcut =
        key === "f5" ||
        (ctrlOrMeta && key === "r") ||
        (ctrlOrMeta && event.shiftKey && key === "r");
      const isBrowserNavOrDevtools =
        key === "f12" ||
        (ctrlOrMeta && event.shiftKey && (key === "i" || key === "j" || key === "c")) ||
        (ctrlOrMeta && key === "u") ||
        (event.altKey && (key === "arrowleft" || key === "arrowright"));
      if (isReloadShortcut || isBrowserNavOrDevtools) {
        event.preventDefault();
        event.stopPropagation();
      }
    },
    { capture: true }
  );

  /**
   * 指定 ID の DOM 要素を取得する。
   * @param {string} id 要素 ID
   * @returns {HTMLElement | null}
   */
  function byId(id) {
    return document.getElementById(id);
  }

  /**
   * 右下にネオブルータリスト形式のトースト通知を表示する。
   * @param {string} message 表示メッセージ
   * @param {"success" | "warn" | "error"} [type] 通知種別
   */
  function showToast(message, type) {
    const container = byId("toastContainer");
    if (!container) return;
    const toast = document.createElement("div");
    toast.className = "toast " + (type || "success");

    let autoDismissTimer = null;
    let fallbackTimer = null;

    /** トーストを退場アニメーション付きで破棄する。 */
    function dismissToast() {
      if (toast.dataset.closing === "1") return;
      toast.dataset.closing = "1";
      if (autoDismissTimer !== null) {
        window.clearTimeout(autoDismissTimer);
        autoDismissTimer = null;
      }
      const removeNow = function () {
        if (fallbackTimer !== null) {
          window.clearTimeout(fallbackTimer);
          fallbackTimer = null;
        }
        if (toast.parentNode) toast.parentNode.removeChild(toast);
      };
      if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
        removeNow();
        return;
      }
      toast.addEventListener("animationend", removeNow, { once: true });
      toast.classList.add("is-leaving");
      fallbackTimer = window.setTimeout(removeNow, 260);
    }

    const msgSpan = document.createElement("span");
    msgSpan.className = "toast-msg";
    msgSpan.textContent = String(message || "");

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "toast-close";
    closeBtn.textContent = "×";
    closeBtn.addEventListener("click", dismissToast);

    toast.appendChild(msgSpan);
    toast.appendChild(closeBtn);
    container.appendChild(toast);

    autoDismissTimer = window.setTimeout(dismissToast, 4200);
  }

  /**
   * Tauri バックエンドの IPC コマンドを呼び出す。
   * @param {string} cmd コマンド名
   * @param {Record<string, unknown>} [args] 引数オブジェクト
   * @returns {Promise<any>}
   */
  async function callBackend(cmd, args) {
    if (!invoke) {
      throw new Error("Tauri IPC が初期化されていません");
    }
    return await invoke(cmd, args || {});
  }

  /**
   * ファイルパス文字列から末尾のファイル名のみを取り出す。
   * @param {string} pathStr パス文字列
   * @returns {string}
   */
  function extractFileName(pathStr) {
    if (!pathStr) return "";
    const parts = pathStr.replace(/\\/g, "/").split("/");
    return parts[parts.length - 1] || "";
  }

  // ==================== カスタムドロップダウンポータル (nbSelect) ====================
  const nbSelect = (function () {
    const DEFAULT_VISIBLE_ITEMS = 3;
    const FALLBACK_OPTION_HEIGHT_PX = 41;
    const OPTION_GAP_PX = 4;
    const LIST_PADDING_TOP_PX = 6;
    const LIST_PADDING_BOTTOM_PX = 6;
    const PORTAL_BORDER_OVERHEAD_PX = 8;
    const SEARCH_BAR_OVERHEAD_PX = 50;
    const VIEWPORT_MARGIN_PX = 12;
    const TRIGGER_GAP_PX = 6;
    const MIN_LIST_HEIGHT_PX = 96;

    const widgetMap = new WeakMap();
    const allSelects = [];
    let activeSelect = null;
    let activeVisibleIdx = -1;
    let visibleOptionIndices = [];
    let portalReady = false;
    let portalWrap = null;
    let portalSearch = null;
    let portalSearchInput = null;
    let portalCount = null;
    let portalClear = null;
    let portalList = null;

    /** ドロップダウンポータル用の共有 DOM とグローバルイベントを初回のみ構築する。 */
    function ensurePortalDom() {
      if (portalReady) return;
      portalReady = true;

      portalWrap = document.createElement("div");
      portalWrap.className = "nb-portal-wrap";
      portalWrap.setAttribute("role", "dialog");
      portalWrap.setAttribute("aria-modal", "false");

      const portalBorder = document.createElement("div");
      portalBorder.className = "nb-portal-border";

      const portalMenu = document.createElement("div");
      portalMenu.className = "nb-portal-menu";

      portalSearch = document.createElement("div");
      portalSearch.className = "nb-portal-search";

      portalSearchInput = document.createElement("input");
      portalSearchInput.type = "text";
      portalSearchInput.className = "nb-portal-search-input";
      portalSearchInput.placeholder = "アイテムを検索 (日本語 / Blueprint名)...";

      portalCount = document.createElement("span");
      portalCount.className = "nb-portal-count";

      portalClear = document.createElement("button");
      portalClear.type = "button";
      portalClear.className = "nb-portal-clear";
      portalClear.setAttribute("aria-label", "検索クリア");
      portalClear.textContent = "×";

      portalSearch.appendChild(portalSearchInput);
      portalSearch.appendChild(portalCount);
      portalSearch.appendChild(portalClear);

      portalList = document.createElement("ul");
      portalList.className = "nb-portal-list";
      portalList.setAttribute("role", "listbox");

      portalMenu.appendChild(portalSearch);
      portalMenu.appendChild(portalList);
      portalBorder.appendChild(portalMenu);
      portalWrap.appendChild(portalBorder);
      document.body.appendChild(portalWrap);

      portalSearchInput.addEventListener("input", function () {
        if (!activeSelect) return;
        const filterEl = byId("conItemFilter");
        if (activeSelect.id === "conItemSelect" && filterEl) {
          filterEl.value = portalSearchInput.value;
          scheduleDraftSync(false);
        }
        renderPortalOptions(activeSelect, portalSearchInput.value);
        positionPortal(activeSelect);
      });

      portalSearchInput.addEventListener("keydown", function (event) {
        if (event.key === "ArrowDown") {
          event.preventDefault();
          moveActive(1);
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          moveActive(-1);
        } else if (event.key === "Enter") {
          event.preventDefault();
          commitActive();
        } else if (event.key === "Escape") {
          event.preventDefault();
          close(true);
        }
      });

      portalClear.addEventListener("click", function (event) {
        event.preventDefault();
        event.stopPropagation();
        portalSearchInput.value = "";
        if (activeSelect && activeSelect.id === "conItemSelect") {
          const filterEl = byId("conItemFilter");
          if (filterEl) filterEl.value = "";
          scheduleDraftSync(false);
        }
        if (activeSelect) {
          renderPortalOptions(activeSelect, "");
          positionPortal(activeSelect);
        }
        portalSearchInput.focus();
      });

      document.addEventListener("click", function (event) {
        if (!activeSelect) return;
        const target = event.target;
        if (target instanceof Node && portalWrap.contains(target)) return;
        const entry = widgetMap.get(activeSelect);
        if (entry && target instanceof Node && entry.root.contains(target)) return;
        close(false);
      });

      document.addEventListener("keydown", function (event) {
        if (!activeSelect) return;
        if (document.activeElement === portalSearchInput) return;
        if (event.key === "Escape") {
          event.preventDefault();
          close(true);
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          moveActive(1);
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          moveActive(-1);
        } else if (event.key === "Home") {
          event.preventDefault();
          setActiveVisible(0);
        } else if (event.key === "End") {
          event.preventDefault();
          setActiveVisible(visibleOptionIndices.length - 1);
        } else if (event.key === "Enter") {
          event.preventDefault();
          commitActive();
        } else if (event.key === "Tab") {
          close(false);
        }
      });

      window.addEventListener("resize", function () {
        if (activeSelect) positionPortal(activeSelect);
      });

      window.addEventListener(
        "scroll",
        function (event) {
          if (!activeSelect) return;
          if (event.target instanceof Node && portalWrap.contains(event.target)) return;
          positionPortal(activeSelect);
        },
        true
      );
    }

    /**
     * ネイティブ select 要素で現在選択されている表示ラベルを返す。
     * @param {HTMLSelectElement} select 対象 select 要素
     * @returns {string}
     */
    function getSelectedText(select) {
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
    function refresh(select) {
      if (!select) return;
      const entry = widgetMap.get(select);
      if (!entry) return;
      entry.valueEl.textContent = getSelectedText(select);
      entry.trigger.disabled = Boolean(select.disabled);
    }

    /** 登録済みすべてのカスタムセレクトの表示を同期する。 */
    function refreshAll() {
      allSelects.forEach(refresh);
    }

    /**
     * カスタムセレクトの表示状態を切り替える。
     * @param {HTMLSelectElement | null} select 対象 select 要素
     * @param {boolean} visible 表示するかどうか
     */
    function setVisible(select, visible) {
      if (!select) return;
      const entry = widgetMap.get(select);
      if (!entry) return;
      entry.root.style.display = visible ? "" : "none";
      if (!visible && activeSelect === select) {
        close(false);
      }
    }

    /**
     * 表示中の候補リスト内でキーボードフォーカス位置を更新する。
     * @param {number} visIdx 表示インデックス
     */
    function setActiveVisible(visIdx) {
      const items = portalList.querySelectorAll(".nb-portal-option");
      if (items.length === 0) {
        activeVisibleIdx = -1;
        return;
      }
      const clamped = Math.max(0, Math.min(items.length - 1, visIdx));
      activeVisibleIdx = clamped;
      items.forEach(function (item, idx) {
        if (idx === clamped) {
          item.classList.add("is-active");
          item.scrollIntoView({ block: "nearest" });
        } else {
          item.classList.remove("is-active");
        }
      });
    }

    /**
     * フォーカス中の候補インデックスを循環移動させる。
     * @param {number} delta 移動量
     */
    function moveActive(delta) {
      const count = visibleOptionIndices.length;
      if (count === 0) return;
      const next = activeVisibleIdx < 0 ? 0 : (activeVisibleIdx + delta + count) % count;
      setActiveVisible(next);
    }

    /**
     * 指定オプションを選択確定し、必要に応じて change イベントを発火する。
     * @param {number} optionIdx ネイティブ select のオプション番号
     */
    function commitOptionIndex(optionIdx) {
      if (!activeSelect) return;
      const target = activeSelect;
      if (optionIdx >= 0 && optionIdx < target.options.length) {
        const changed = target.selectedIndex !== optionIdx;
        target.selectedIndex = optionIdx;
        refresh(target);
        close(true);
        if (changed) {
          target.dispatchEvent(new Event("change", { bubbles: true }));
        }
      } else {
        close(true);
      }
    }

    /** 現在ハイライト中の候補を確定してポータルを閉じる。 */
    function commitActive() {
      if (activeVisibleIdx >= 0 && activeVisibleIdx < visibleOptionIndices.length) {
        commitOptionIndex(visibleOptionIndices[activeVisibleIdx]);
      } else {
        close(true);
      }
    }

    /**
     * 検索クエリで絞り込んだ候補一覧をポータルへ描画する。
     * @param {HTMLSelectElement} select 対象 select 要素
     * @param {string} rawQuery 検索文字列
     */
    function renderPortalOptions(select, rawQuery) {
      const query = (rawQuery || "").trim().toLowerCase();
      const total = select.options.length;
      const selectedIdx = select.selectedIndex;

      portalList.textContent = "";
      visibleOptionIndices = [];
      let selectedVisiblePos = -1;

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
        const visPos = visibleOptionIndices.length;
        visibleOptionIndices.push(i);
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
          setActiveVisible(visPos);
        });

        li.addEventListener("click", function (event) {
          event.preventDefault();
          event.stopPropagation();
          commitOptionIndex(i);
        });

        portalList.appendChild(li);
      }

      if (select.getAttribute("data-searchable") === "true") {
        portalCount.textContent = visibleOptionIndices.length + " / " + total;
        portalClear.classList.toggle("is-visible", Boolean(rawQuery));
      }

      if (visibleOptionIndices.length === 0) {
        const empty = document.createElement("li");
        empty.className = "nb-portal-empty";
        empty.textContent = "一致する項目がありません";
        portalList.appendChild(empty);
        activeVisibleIdx = -1;
      } else {
        setActiveVisible(selectedVisiblePos >= 0 ? selectedVisiblePos : 0);
      }
    }

    /**
     * トリガー要素の画面座標に合わせてドロップダウンポータルの位置と高さ（既定 3 件表示・下方優先）を計算する。
     * @param {HTMLSelectElement} select 対象 select 要素
     */
    function positionPortal(select) {
      const entry = widgetMap.get(select);
      if (!entry) return;
      const rect = entry.trigger.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) {
        close(false);
        return;
      }
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const firstOpt = portalList.querySelector(".nb-portal-option");
      const optionH =
        firstOpt && firstOpt.offsetHeight > 0 ? firstOpt.offsetHeight : FALLBACK_OPTION_HEIGHT_PX;
      const threeItemsBodyH =
        LIST_PADDING_TOP_PX +
        optionH * DEFAULT_VISIBLE_ITEMS +
        OPTION_GAP_PX * (DEFAULT_VISIBLE_ITEMS - 1);
      const maxListH =
        visibleOptionIndices.length > DEFAULT_VISIBLE_ITEMS
          ? threeItemsBodyH + OPTION_GAP_PX
          : threeItemsBodyH + LIST_PADDING_BOTTOM_PX + 2;
      const searchOverhead =
        select.getAttribute("data-searchable") === "true" ? SEARCH_BAR_OVERHEAD_PX : 0;

      const width = Math.min(Math.max(rect.width, 220), vw - VIEWPORT_MARGIN_PX * 2);
      const left = Math.max(
        VIEWPORT_MARGIN_PX,
        Math.min(rect.left, vw - width - VIEWPORT_MARGIN_PX)
      );
      portalWrap.style.width = Math.round(width) + "px";
      portalWrap.style.left = Math.round(left) + "px";

      const spaceBelow = vh - rect.bottom - VIEWPORT_MARGIN_PX - TRIGGER_GAP_PX;
      const spaceAbove = rect.top - VIEWPORT_MARGIN_PX - TRIGGER_GAP_PX;
      const desiredListH = Math.min(portalList.scrollHeight, maxListH);
      const desiredTotalH = desiredListH + searchOverhead + PORTAL_BORDER_OVERHEAD_PX;

      if (spaceBelow < desiredTotalH && spaceAbove > spaceBelow) {
        const listMaxH = Math.max(
          MIN_LIST_HEIGHT_PX,
          Math.min(maxListH, spaceAbove - searchOverhead - PORTAL_BORDER_OVERHEAD_PX)
        );
        portalList.style.maxHeight = Math.floor(listMaxH) + "px";
        const actualH =
          portalWrap.offsetHeight ||
          Math.min(desiredTotalH, listMaxH + searchOverhead + PORTAL_BORDER_OVERHEAD_PX);
        portalWrap.style.top =
          Math.max(VIEWPORT_MARGIN_PX, Math.round(rect.top - actualH - TRIGGER_GAP_PX)) + "px";
      } else {
        const listMaxH = Math.max(
          MIN_LIST_HEIGHT_PX,
          Math.min(maxListH, spaceBelow - searchOverhead - PORTAL_BORDER_OVERHEAD_PX)
        );
        portalList.style.maxHeight = Math.floor(listMaxH) + "px";
        portalWrap.style.top = Math.round(rect.bottom + TRIGGER_GAP_PX) + "px";
      }
    }

    /**
     * 指定 select のドロップダウンポータルを開く。
     * @param {HTMLSelectElement} select 対象 select 要素
     */
    function open(select) {
      ensurePortalDom();
      const entry = widgetMap.get(select);
      if (!entry || entry.trigger.disabled) return;
      if (activeSelect && activeSelect !== select) {
        close(false);
      }

      activeSelect = select;
      entry.root.classList.add("is-open");
      entry.trigger.setAttribute("aria-expanded", "true");

      const searchable = select.getAttribute("data-searchable") === "true";
      portalSearch.classList.toggle("is-visible", searchable);
      let initialQuery = "";
      if (searchable) {
        const filterEl = select.id === "conItemSelect" ? byId("conItemFilter") : null;
        initialQuery = filterEl ? filterEl.value || "" : "";
        portalSearchInput.value = initialQuery;
      } else {
        portalSearchInput.value = "";
      }

      renderPortalOptions(select, initialQuery);
      portalWrap.classList.add("is-open");
      positionPortal(select);

      if (searchable) {
        window.requestAnimationFrame(function () {
          if (activeSelect === select && portalSearchInput) {
            portalSearchInput.focus();
            portalSearchInput.select();
          }
        });
      }
    }

    /**
     * 開いているドロップダウンポータルを閉じ、必要に応じトリガーへフォーカスを戻す。
     * @param {boolean} restoreFocus トリガーへフォーカスを戻すか
     */
    function close(restoreFocus) {
      if (!activeSelect) return;
      const prev = activeSelect;
      const entry = widgetMap.get(prev);
      activeSelect = null;
      activeVisibleIdx = -1;
      visibleOptionIndices = [];

      if (entry) {
        entry.root.classList.remove("is-open");
        entry.trigger.setAttribute("aria-expanded", "false");
      }
      if (portalWrap) {
        portalWrap.classList.remove("is-open");
      }
      if (restoreFocus && entry && entry.trigger.isConnected) {
        entry.trigger.focus({ preventScroll: true });
      }
    }

    /**
     * 単一のネイティブ select 要素をカスタムドロップダウンウィジェットで装飾する。
     * @param {HTMLSelectElement} select 対象 select 要素
     */
    function enhanceOne(select) {
      if (!select || widgetMap.has(select)) {
        refresh(select);
        return;
      }
      ensurePortalDom();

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
      chevron.innerHTML =
        '<svg viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">' +
        '<path d="M2.5 5.25L8 11.25L13.5 5.25" stroke="currentColor" stroke-width="2.8" stroke-linecap="square" stroke-linejoin="miter"/>' +
        "</svg>";

      trigger.appendChild(valueEl);
      trigger.appendChild(chevron);
      shell.appendChild(trigger);
      root.appendChild(shell);

      const entry = { root: root, trigger: trigger, valueEl: valueEl, select: select };
      widgetMap.set(select, entry);
      allSelects.push(select);
      select.insertAdjacentElement("afterend", root);
      refresh(select);

      trigger.addEventListener("click", function (event) {
        event.preventDefault();
        event.stopPropagation();
        if (activeSelect === select) {
          close(false);
        } else {
          open(select);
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
          if (activeSelect !== select) {
            open(select);
          } else if (event.key === "ArrowDown") {
            moveActive(1);
          } else if (event.key === "ArrowUp") {
            moveActive(-1);
          } else {
            commitActive();
          }
        } else if (event.key === "Escape" && activeSelect === select) {
          event.preventDefault();
          event.stopPropagation();
          close(true);
        }
      });

      select.addEventListener("change", function () {
        refresh(select);
      });
    }

    /** ページ内の全 `.nb-select-native` 要素をカスタムドロップダウンへ変換し、label 連携を登録する。 */
    function enhanceAll() {
      document.querySelectorAll("select.nb-select-native").forEach(enhanceOne);
      document.addEventListener("click", function (event) {
        const label = event.target instanceof Element ? event.target.closest("label[for]") : null;
        if (!label) return;
        const targetId = label.getAttribute("for");
        if (!targetId) return;
        const targetEl = byId(targetId);
        if (targetEl && targetEl.tagName === "SELECT" && widgetMap.has(targetEl)) {
          event.preventDefault();
          event.stopPropagation();
          if (activeSelect === targetEl) {
            close(false);
          } else {
            open(targetEl);
          }
        }
      });
    }

    return {
      enhanceAll: enhanceAll,
      refresh: refresh,
      refreshAll: refreshAll,
      setVisible: setVisible,
      close: close,
      getActiveSelect: function () { return activeSelect; },
    };
  })();

  /**
   * select 要素の選択肢を再構築し、初期選択値とカスタム表示を同期する。
   * @param {HTMLSelectElement | null} selectEl 対象 select 要素
   * @param {Array<{value: string, label: string}>} items 選択肢一覧
   * @param {string | null | undefined} selectedValue 選択値
   */
  function populateSelect(selectEl, items, selectedValue) {
    if (!selectEl) return;
    selectEl.textContent = "";
    items.forEach(function (item) {
      const opt = document.createElement("option");
      opt.value = item.value;
      opt.textContent = item.label;
      selectEl.appendChild(opt);
    });
    if (selectedValue !== undefined && selectedValue !== null) {
      const hasMatch = items.some(function (it) { return it.value === selectedValue; });
      if (hasMatch) {
        selectEl.value = selectedValue;
      } else if (items.length > 0) {
        selectEl.value = items[0].value;
      }
    }
    nbSelect.refresh(selectEl);
  }

  /**
   * 現在の全タブのフォーム入力状態からバックエンド同期用ドラフトを構築する。
   * @returns {Record<string, unknown>}
   */
  function buildUiDraftPayload() {
    const cfg = buildConfigFromForm();
    return {
      activeTab: state.activeTab,
      consoleDraft: readConsoleDraftFromForm(),
      configDraft: cfg,
      autoRestartWatchdog: Boolean(byId("cfgWatchdog").checked),
      matchDraft: {
        mapId: state.selectedMapId,
        settings: readMatchSettingsFromForm(),
        selectedContentNumbers: Array.from(state.selectedContentNumbers).sort(function (a, b) { return a - b; }),
        selectedOptionNumbers: Array.from(state.selectedOptionNumbers).sort(function (a, b) { return a - b; }),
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
   * @param {boolean} immediate 即時送信する場合は true、120ms デバウンスする場合は false
   */
  function scheduleDraftSync(immediate) {
    const draft = buildUiDraftPayload();
    state.consoleDraft = draft.consoleDraft;
    state.configDraft = draft.configDraft;
    persistLocalDraft(draft);

    if (state.syncTimer !== null) {
      window.clearTimeout(state.syncTimer);
      state.syncTimer = null;
    }

    const push = function () {
      state.syncTimer = null;
      if (!invoke) return;
      invoke("sync_ui_draft", { draft: buildUiDraftPayload() }).catch(function () {});
    };

    if (immediate) {
      push();
    } else {
      state.syncTimer = window.setTimeout(push, 120);
    }
  }

  /** サーバー稼働中にマップ・ルール・MOD の変更を次回ラウンド設定へ自動反映する。 */
  function scheduleNextRoundAutoSync() {
    if (!invoke) return;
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
      invoke("update_next_round_plan", { request: buildLaunchRequest() }).catch(function () {});
    }, 300);
  }

  /**
   * 表示中のメインタブを切り替える。
   * @param {string} tabName タブ識別子
   * @param {boolean} skipSync ドラフト同期を抑止する場合 true
   */
  function switchTab(tabName, skipSync) {
    nbSelect.close(false);
    const validTabs = ["console", "mods", "monitor", "settings"];
    const target = validTabs.indexOf(tabName) !== -1 ? tabName : "console";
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

  /** チャット送信テキストエリアの高さを 3 行〜送信ボタン直前までの範囲で動的調整する。 */
  function syncChatTextareaHeight() {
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

  // ==================== タブ 01: アプリ内管理者コンソール ====================

  /**
   * ステータス属性キーに対応する仕様定義を O(1) で取得する。
   * @param {string} propValue ステータス属性キー
   * @returns {{value: string, label: string, isToggle: boolean} | null}
   */
  function findStatusSpec(propValue) {
    return state.statusSpecByValue.get(propValue) || null;
  }

  /**
   * 管理者コンソールフォームの現在の入力値をドラフトオブジェクトとして読み取る。
   * @returns {Record<string, unknown>}
   */
  function readConsoleDraftFromForm() {
    const cur = state.consoleDraft || {};
    return {
      operation: cur.operation || "console_command",
      targetMode: cur.targetMode || "role",
      targetRole: byId("conTargetRole").value || cur.targetRole || "Captain",
      customTarget: byId("conCustomTarget").value || "",
      autoBroadcast: Boolean(byId("conAutoBroadcast").checked),
      consoleOrder: byId("conCommandType").value || "summon",
      summonTarget: byId("conSummon").value || "BP_Prey_Rat_C",
      isThrall: byId("conIsThrall").value || "1",
      spellCharge: byId("conSpellCharge").value || "0.37",
      blizzardIntensity: byId("conBlizzard").value || "0.15",
      slomo: byId("conSlomo").value || "2",
      god: byId("conGod").value || "1",
      endMatch: byId("conEndMatch").value || "1",
      rawCommand: byId("conRawCommand").value || "",
      statusProp: byId("conStatusProp").value || "bSpiritWalking",
      statusToggle: byId("conStatusToggle").value || "1",
      statusNumber: byId("conStatusNumber").value || "100",
      itemFilter: byId("conItemFilter").value || "",
      itemPath: byId("conItemSelect").value || cur.itemPath || "",
      itemCount: byId("conItemCount").value || "1",
      storageLimit: byId("conStorageLimit").value || "10",
      chatBroadcast: Boolean(byId("conChatBroadcast").checked),
      chatMessage: byId("conChatMessage").value || "",
    };
  }

  /** 管理者コンソールの各セレクト候補と初期ドラフト値をフォームへ反映する。 */
  function hydrateConsoleCatalogAndDraft() {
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
      cat.statuses.map(function (s) { return { value: s.value, label: s.label }; }),
      draft.statusProp
    );

    byId("conCustomTarget").value = draft.customTarget || "";
    byId("conAutoBroadcast").checked = Boolean(draft.autoBroadcast);
    byId("conIsThrall").value = draft.isThrall || "1";
    byId("conGod").value = draft.god || "1";
    byId("conEndMatch").value = draft.endMatch || "1";
    byId("conRawCommand").value = draft.rawCommand || "";
    byId("conStatusToggle").value = draft.statusToggle || "1";
    byId("conStatusNumber").value = draft.statusNumber || "100";
    byId("conItemFilter").value = draft.itemFilter || "";
    byId("conItemCount").value = draft.itemCount || "1";
    byId("conStorageLimit").value = draft.storageLimit || "10";
    byId("conChatBroadcast").checked = Boolean(draft.chatBroadcast);
    byId("conChatMessage").value = draft.chatMessage || "";

    populateSelect(byId("conItemSelect"), cat.items, draft.itemPath);
    nbSelect.refreshAll();
    renderItemCountPresets();
    renderStoragePresets();
    renderConsoleVisibility();
  }

  /** アイテム付与個数のクイックプリセットボタン群を描画する。 */
  function renderItemCountPresets() {
    const cat = state.consoleCatalog;
    const box = byId("conItemCountPresets");
    if (!cat || !box) return;
    box.textContent = "";
    const curVal = String(byId("conItemCount").value || "");
    cat.itemCounts.forEach(function (cnt) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "preset-btn" + (curVal === String(cnt) ? " is-active" : "");
      btn.textContent = "x" + cnt;
      btn.addEventListener("click", function () {
        byId("conItemCount").value = String(cnt);
        renderItemCountPresets();
        scheduleDraftSync(false);
      });
      box.appendChild(btn);
    });
  }

  /** ストレージ容量のクイックプリセットボタン群を描画する。 */
  function renderStoragePresets() {
    const cat = state.consoleCatalog;
    const box = byId("conStoragePresets");
    if (!cat || !box) return;
    box.textContent = "";
    const curVal = String(byId("conStorageLimit").value || "");
    cat.storages.forEach(function (st) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "preset-btn" + (curVal === st.value ? " is-active" : "");
      btn.textContent = STORAGE_PRESET_SHORT_LABELS[st.value] || (st.value + " (" + st.label + ")");
      btn.title = st.value + " (" + st.label + ")";
      btn.addEventListener("click", function () {
        byId("conStorageLimit").value = st.value;
        renderStoragePresets();
        scheduleDraftSync(false);
      });
      box.appendChild(btn);
    });
  }

  /** 選択中の管理者操作・コマンド種別・ステータス種別に応じてサブフォーム表示を切り替える。 */
  function renderConsoleVisibility() {
    nbSelect.close(false);
    const draft = state.consoleDraft;
    if (!draft) return;
    const op = draft.operation || "console_command";

    document.querySelectorAll("[data-op-wrap]").forEach(function (wrap) {
      wrap.classList.toggle("is-active", wrap.getAttribute("data-op-wrap") === op);
    });

    const isChatBroadcast = op === "send_thrall_msg" && Boolean(byId("conChatBroadcast").checked);
    byId("consoleTargetGroup").style.display = isChatBroadcast ? "none" : "flex";

    const useCustom = draft.targetMode === "custom";
    byId("btnTargetRole").classList.toggle("is-active", !useCustom);
    byId("btnTargetCustom").classList.toggle("is-active", useCustom);
    nbSelect.setVisible(byId("conTargetRole"), !useCustom);
    byId("conCustomTarget").style.display = useCustom ? "block" : "none";

    byId("conPanelCommand").style.display = op === "console_command" ? "flex" : "none";
    byId("conPanelStatus").style.display = op === "set_human" ? "flex" : "none";
    byId("conPanelItem").style.display = op === "add_item" ? "flex" : "none";
    byId("conPanelStorage").style.display = op === "set_storage" ? "flex" : "none";
    byId("conPanelChat").style.display = op === "send_thrall_msg" ? "flex" : "none";
    byId("conPanelKick").style.display = op === "kick_player" ? "flex" : "none";
    byId("conAutoBroadcastWrap").style.display = op === "send_thrall_msg" ? "none" : "flex";
    if (op === "send_thrall_msg") {
      window.requestAnimationFrame(syncChatTextareaHeight);
    }

    // コマンド種別ごとのサブ入力欄を切り替える
    const cmdType = byId("conCommandType").value || "summon";
    byId("conSubSummon").style.display = cmdType === "summon" ? "flex" : "none";
    byId("conSubThrall").style.display = cmdType === "isThrall" ? "flex" : "none";
    byId("conSubSpellCharge").style.display = cmdType === "spellCharge" ? "flex" : "none";
    byId("conSubBlizzard").style.display = cmdType === "blizzardIntensity" ? "flex" : "none";
    byId("conSubSlomo").style.display = cmdType === "slomo" ? "flex" : "none";
    byId("conSubGod").style.display = cmdType === "god" ? "flex" : "none";
    byId("conSubEndMatch").style.display = cmdType === "endMatch" ? "flex" : "none";
    byId("conSubRaw").style.display = cmdType === "raw" ? "flex" : "none";

    // ステータス項目のトグル入力と数値入力を切り替える
    const statusProp = byId("conStatusProp").value || "bSpiritWalking";
    const statusMeta = findStatusSpec(statusProp);
    const isToggle = statusMeta ? Boolean(statusMeta.isToggle) : false;
    byId("conStatusToggleWrap").style.display = isToggle ? "flex" : "none";
    byId("conStatusNumWrap").style.display = isToggle ? "none" : "flex";
  }

  /**
   * 管理者コンソールの現在の入力内容からバックエンド送信用アクション要求を生成する。
   * @returns {Record<string, unknown> | null}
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

  // ==================== タブ 02: 試合・MOD 設定 ====================

  /** MOD カタログおよびステータス定義の O(1) 参照用 Map インデックスを再構築する。 */
  function rebuildLookupIndices() {
    state.serverModById.clear();
    state.serverModByNumber.clear();
    state.practicalMods.forEach(function (mod) {
      state.serverModById.set(mod.id, mod);
      state.serverModByNumber.set(mod.number, mod);
    });
    state.funMods.forEach(function (mod) {
      state.serverModById.set(mod.id, mod);
      state.serverModByNumber.set(mod.number, mod);
    });

    state.statusSpecByValue.clear();
    if (state.consoleCatalog && Array.isArray(state.consoleCatalog.statuses)) {
      state.consoleCatalog.statuses.forEach(function (spec) {
        state.statusSpecByValue.set(spec.value, spec);
      });
    }
  }

  /**
   * サーバー単体 MOD を ID から O(1) で検索する。
   * @param {string} modId MOD 識別子
   * @returns {Record<string, any> | null}
   */
  function findServerModById(modId) {
    return state.serverModById.get(modId) || null;
  }

  /**
   * サーバー単体 MOD をメニュー番号から O(1) で検索する。
   * @param {number} num メニュー番号
   * @returns {Record<string, any> | null}
   */
  function findServerModByNumber(num) {
    return state.serverModByNumber.get(num) || null;
  }

  /**
   * 選択中 MOD から排他対象 MOD ID ごとの競合リストを O(選択数) で一括構築する。
   * @returns {Map<string, Array<Record<string, any>>>}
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
   * @returns {Array<Record<string, any>>}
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
   * 試合ルール入力フォームから現在の数値設定を読み取る。
   * @returns {Record<string, number>}
   */
  function readMatchSettingsFromForm() {
    return {
      maxPlayers: parseInt(byId("ruleMaxPlayers").value, 10) || 8,
      daysBeforeBlizzard: parseInt(byId("ruleDaysBlizzard").value, 10) || 3,
      dayMinutes: parseInt(byId("ruleDayMinutes").value, 10) || 9,
      predatorDamage: parseFloat(byId("rulePredatorDmg").value) || 1.0,
      coldIntensity: parseFloat(byId("ruleCold").value) || 1.0,
      hungerRate: parseFloat(byId("ruleHunger").value) || 1.0,
      coalBurnRate: parseFloat(byId("ruleCoal").value) || 1.0,
      thralls: parseInt(byId("ruleThralls").value, 10) || 0,
    };
  }

  /**
   * 試合ルールオブジェクトをフォーム入力欄へ反映し、UE 起動引数プレビューを更新する。
   * @param {Record<string, number> | null | undefined} settings 試合ルール設定
   */
  function applyMatchSettingsToForm(settings) {
    if (!settings) return;
    byId("ruleMaxPlayers").value = String(settings.maxPlayers);
    byId("ruleDaysBlizzard").value = String(settings.daysBeforeBlizzard);
    byId("ruleDayMinutes").value = String(settings.dayMinutes);
    byId("rulePredatorDmg").value = String(settings.predatorDamage);
    byId("ruleCold").value = String(settings.coldIntensity);
    byId("ruleHunger").value = String(settings.hungerRate);
    byId("ruleCoal").value = String(settings.coalBurnRate);
    byId("ruleThralls").value = String(settings.thralls);
    renderUeArgPreview();
  }

  /** 現在選択中のマップと試合ルールから UE4 起動引数プレビューを更新する。 */
  function renderUeArgPreview() {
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
    byId("ueArgPreview").textContent = "UE起動引数: " + preview;
  }

  /** 選択可能なマップタイル一覧を描画する。 */
  function renderMaps() {
    const grid = byId("mapGrid");
    grid.textContent = "";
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
      grid.appendChild(btn);
    });
  }

  /** 自動注入される標準パッチのチップ帯を描画する。 */
  function renderDefaultMods() {
    const strip = byId("defaultModsStrip");
    strip.textContent = "";
    state.defaultMods.forEach(function (m) {
      const chip = document.createElement("span");
      chip.className = "chip dark";
      chip.textContent = m.label + " (" + m.fileName + ")";
      strip.appendChild(chip);
    });
  }

  /**
   * 1 件の MOD 選択カード DOM を構築する。
   * @param {Record<string, any>} mod MOD 定義 DTO
   * @param {{isClientReq: boolean, isFun: boolean, activeConflictsMap?: Map<string, Array<Record<string, any>>>}} options 表示オプション
   * @returns {HTMLDivElement}
   */
  function buildModCard(mod, options) {
    const isClientReq = Boolean(options.isClientReq);
    const isFun = Boolean(options.isFun);
    const isSelected = isClientReq
      ? state.selectedContentNumbers.has(mod.number)
      : state.selectedOptionNumbers.has(mod.number);
    const activeConflicts = isClientReq
      ? []
      : (options.activeConflictsMap
          ? (options.activeConflictsMap.get(mod.id) || [])
          : getActiveConflictsForMod(mod));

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
          "mod-inline-badge is-conflict" +
          (isConflicted ? " is-active-conflict" : "");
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
        reqChip.className = mod.requirementBadge.indexOf("DLL") !== -1 ? "chip purple" : "chip magenta";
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
            const removedNames = conflicts.map(function (c) { return "「" + c.label + "」"; }).join("・");
            showToast("排他ルールにより " + removedNames + " を解除し、「" + mod.label + "」を選択しました", "warn");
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

  /** クライアント必須・実用系・バラエティ系の全 MOD グリッドと選択件数サマリーを描画する。 */
  function renderModGrids() {
    const activeConflictsMap = buildActiveConflictsMap();

    const clientGrid = byId("clientRequiredModGrid");
    clientGrid.textContent = "";
    state.clientRequiredMods.forEach(function (mod) {
      clientGrid.appendChild(buildModCard(mod, { isClientReq: true, isFun: false }));
    });

    const practicalGrid = byId("practicalModGrid");
    practicalGrid.textContent = "";
    let practicalSelected = 0;
    state.practicalMods.forEach(function (mod) {
      if (state.selectedOptionNumbers.has(mod.number)) practicalSelected += 1;
      practicalGrid.appendChild(
        buildModCard(mod, {
          isClientReq: false,
          isFun: false,
          activeConflictsMap: activeConflictsMap,
        })
      );
    });

    const funGrid = byId("funModGrid");
    funGrid.textContent = "";
    let funSelected = 0;
    state.funMods.forEach(function (mod) {
      if (state.selectedOptionNumbers.has(mod.number)) funSelected += 1;
      funGrid.appendChild(
        buildModCard(mod, {
          isClientReq: false,
          isFun: true,
          activeConflictsMap: activeConflictsMap,
        })
      );
    });

    const clientCount = state.selectedContentNumbers.size;
    const totalCount = state.defaultMods.length + clientCount + practicalSelected + funSelected;

    byId("clientModCountChip").textContent = clientCount + " 件選択中";
    byId("practicalModCountChip").textContent = practicalSelected + " 件選択中";
    byId("funModCountChip").textContent = funSelected + " 件選択中";
    byId("tabModBadge").textContent = "MOD " + totalCount;

    const summary = byId("modSummaryBar");
    summary.textContent = "";
    [
      { cls: "chip info", text: "自動注入 " + state.defaultMods.length },
      { cls: "chip purple", text: "クライアント必須 " + clientCount },
      { cls: "chip warn", text: "サーバーのみ " + (practicalSelected + funSelected) },
    ].forEach(function (c) {
      const span = document.createElement("span");
      span.className = c.cls;
      span.textContent = c.text;
      summary.appendChild(span);
    });
  }

  // ==================== タブ 03: サーバー稼働モニター ====================

  /**
   * サーバー稼働フェーズ識別子を日本語表示ラベルへ変換する。
   * @param {string} phase フェーズ識別子
   * @returns {string}
   */
  function phaseLabel(phase) {
    switch (phase) {
      case "launching": return "起動・注入中";
      case "running": return "稼働中";
      case "countdown": return "再起動待機中";
      case "restarting": return "再起動中";
      case "stopping": return "停止処理中";
      default: return "停止中";
    }
  }

  /**
   * サーバー稼働フェーズに対応するヘッダーステータスピルの CSS クラス名を返す。
   * @param {string} phase フェーズ識別子
   * @returns {string}
   */
  function phasePillClass(phase) {
    switch (phase) {
      case "launching": return "is-launching";
      case "running": return "is-running";
      case "countdown": return "is-countdown";
      case "restarting": return "is-restarting";
      case "stopping": return "is-stopping";
      default: return "is-stopped";
    }
  }

  /** サーバー監視タブのテレメトリ、ヘッダーピル、操作ボタンおよびカウントダウン表示を更新する。 */
  function renderServerMonitor() {
    const st = state.serverStatus;
    if (!st) return;

    const phase = st.phase || "stopped";
    const isStopped = phase === "stopped";
    const isActive = !isStopped;

    const isCountdown = phase === "countdown" && typeof st.countdownSeconds === "number";

    byId("hdrServerPill").className = "status-pill " + phasePillClass(phase);
    byId("hdrServerText").textContent = isCountdown
      ? "サーバー: 自動再起動 " + st.countdownSeconds + "秒"
      : "サーバー: " + phaseLabel(phase) + (st.activePort && isActive ? " :" + st.activePort : "");

    const monBadge = byId("tabMonBadge");
    if (isCountdown) {
      monBadge.textContent = st.countdownSeconds + "s";
      monBadge.classList.add("is-countdown");
    } else {
      monBadge.textContent = isActive ? (st.activePort ? ":" + st.activePort : "RUN") : "IDLE";
      monBadge.classList.remove("is-countdown");
    }

    byId("btnMonLaunch").disabled = isActive;
    byId("btnMonRestart").disabled = !(phase === "running" || phase === "countdown");
    byId("btnMonStop").disabled = isStopped || phase === "stopping";
    byId("btnLaunchFromSetup").disabled = isActive;

    byId("teleStatus").textContent = phaseLabel(phase);
    byId("telePid").textContent = "PID: " + (st.pid ? String(st.pid) : "—");

    const portModeText = st.switchPortOnRestart
      ? "切替: " + st.serverPorts[0] + " ↔ " + st.serverPorts[1]
      : "固定: " + st.serverPorts[0];
    byId("telePort").textContent = st.activePort ? String(st.activePort) : "—";
    byId("teleUdp").textContent = st.udpConfirmed
      ? "UDPリッスン確認済 (" + portModeText + ")"
      : portModeText;

    byId("teleMap").textContent = st.mapLabel || "—";
    byId("teleRound").textContent = "ラウンド: #" + (st.round || 0) + (st.mapId ? " (" + st.mapId + ")" : "");

    const totalPatches = st.totalPatchCount || 0;
    const injected = st.injectedCount || 0;
    byId("teleMods").textContent = injected + " / " + totalPatches;
    byId("teleWatchdog").textContent = "自動再起動ウォッチドッグ: " + (state.autoRestartWatchdog ? "ON" : "OFF");

    byId("monLogFileBadge").textContent = st.currentPatchLogFile
      ? "パッチログ: " + st.currentPatchLogFile
      : "パッチログ: 未生成";

    const inlineCountdown = byId("countdownInline");
    const portChip = byId("countdownPort");
    if (isCountdown) {
      inlineCountdown.classList.add("is-visible");
      byId("countdownHeadline").textContent = "自動再起動 " + st.countdownSeconds + "秒";
      if (st.nextPort) {
        portChip.textContent = "Port " + st.nextPort;
        portChip.style.display = "inline-flex";
      } else {
        portChip.style.display = "none";
      }
    } else {
      inlineCountdown.classList.remove("is-visible");
    }
  }

  // ==================== タブ 04: 基本設定 ====================

  /** 現在の設定ドラフトを基本設定フォームの各入力欄へ反映する。 */
  function renderConfigForm() {
    const cfg = state.configDraft || state.config;
    if (!cfg) return;
    byId("cfgShippingExe").value = cfg.shippingExecutable || "";
    byId("cfgPatchPort").value = String(cfg.consolePatchPort || 7893);
    byId("cfgPort1").value = String(cfg.serverPorts ? cfg.serverPorts[0] : 7895);
    byId("cfgPort2").value = String(cfg.serverPorts ? cfg.serverPorts[1] : 7897);
    byId("cfgRestartWait").value = String(cfg.restartWaitSeconds || 10);
    byId("cfgSwitchPort").checked = Boolean(cfg.switchPortOnRestart);
    byId("cfgAutoBroadcast").checked = Boolean(cfg.autoBroadcastDefault);
    byId("cfgWatchdog").checked = Boolean(state.autoRestartWatchdog);

    byId("cfgPort2").disabled = !cfg.switchPortOnRestart;
    renderBridgeLabels();
    renderExeStatus();
  }

  /** ループバック TCP 連携ポートの表示ラベルをタブバッジおよびログ見出しへ同期する。 */
  function renderBridgeLabels() {
    const activePort = state.config ? state.config.consolePatchPort : 7893;
    byId("conLoopbackPortLabel").textContent = "127.0.0.1:" + activePort;
    byId("tabConsoleBadge").textContent = "127.0.0.1:" + activePort;
  }

  /** サーバー実行ファイルの検出状態および旧 `frida.dll` 警告帯を更新する。 */
  function renderExeStatus() {
    const exeChip = byId("exeExistsChip");
    const legacyChip = byId("legacyFridaChip");
    const alertStrip = byId("globalAlertStrip");
    const alertText = byId("globalAlertText");

    if (state.serverExeExists) {
      exeChip.textContent = "実行ファイル検出済 (OK)";
      exeChip.className = "chip ok";
    } else {
      exeChip.textContent = "未検出 — パスを確認してください";
      exeChip.className = "chip err";
    }

    legacyChip.style.display = state.legacyFridaDllDetected ? "inline-flex" : "none";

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
    window.requestAnimationFrame(syncChatTextareaHeight);
  }

  /**
   * 基本設定フォームの入力値からバックエンド保存用の `AppConfig` オブジェクトを構築する。
   * @returns {Record<string, unknown>}
   */
  function buildConfigFromForm() {
    const base = state.config || {};
    const shippingExe = byId("cfgShippingExe").value.trim();
    const port1 = parseInt(byId("cfgPort1").value, 10) || 7895;
    const port2 = parseInt(byId("cfgPort2").value, 10) || 7897;
    const switchPort = Boolean(byId("cfgSwitchPort").checked);
    return {
      serverPorts: [port1, switchPort ? port2 : port1 === 7897 ? 7895 : 7897],
      switchPortOnRestart: switchPort,
      consolePatchPort: parseInt(byId("cfgPatchPort").value, 10) || 7893,
      restartWaitSeconds: parseInt(byId("cfgRestartWait").value, 10) || 10,
      autoBroadcastDefault: Boolean(byId("cfgAutoBroadcast").checked),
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
   * @returns {Record<string, unknown>}
   */
  function buildLaunchRequest() {
    return {
      mapId: state.selectedMapId,
      settings: readMatchSettingsFromForm(),
      selectedContentNumbers: Array.from(state.selectedContentNumbers).sort(function (a, b) { return a - b; }),
      selectedOptionNumbers: Array.from(state.selectedOptionNumbers).sort(function (a, b) { return a - b; }),
      autoRestartWatchdog: Boolean(byId("cfgWatchdog").checked),
    };
  }

  /**
   * コンソールログまたはサーバーログの配列を単一行ログボックスへ描画し末尾へスクロールする。
   * @param {string} containerId ログコンテナ要素 ID
   * @param {Array<Record<string, any>>} entries ログエントリ一覧
   * @param {string} emptyText 空時のプレースホルダー文言
   * @param {boolean} isConsole 管理者コンソールログの場合 true
   */
  function renderLogEntries(containerId, entries, emptyText, isConsole) {
    const box = byId(containerId);
    if (!box) return;
    box.textContent = "";
    if (!entries || entries.length === 0) {
      const empty = document.createElement("div");
      empty.className = "log-empty";
      empty.textContent = emptyText;
      box.appendChild(empty);
      return;
    }
    const frag = document.createDocumentFragment();
    entries.forEach(function (entry) {
      const line = document.createElement("div");
      line.className = "log-line";

      const timeEl = document.createElement("span");
      timeEl.className = "log-time";
      timeEl.textContent = "[" + entry.time + "]";

      const tagEl = document.createElement("span");
      const tone = isConsole ? (entry.tone || "info") : (entry.level || "info");
      tagEl.className = "log-tag tone-" + tone;
      tagEl.textContent = isConsole ? entry.category : (entry.level || "INFO").toUpperCase();

      const msgEl = document.createElement("span");
      msgEl.className = "log-msg selectable";
      msgEl.textContent = isConsole ? entry.detail : entry.message;

      line.appendChild(timeEl);
      line.appendChild(tagEl);
      line.appendChild(msgEl);
      frag.appendChild(line);
    });
    box.appendChild(frag);
    box.scrollTop = box.scrollHeight;
  }

  // ==================== イベントバインド ====================

  /** 画面上の全ボタン・フォーム入力・モーダルの DOM イベントリスナーを登録する。 */
  function bindEvents() {
    // カスタムフレームレスウィンドウ操作ボタン
    byId("btnWinMin").addEventListener("click", function () {
      callBackend("window_minimize").catch(function () {});
    });

    byId("btnWinClose").addEventListener("click", function () {
      callBackend("window_close").catch(function () {});
    });

    // タブ切替
    document.querySelectorAll(".nav-tab").forEach(function (btn) {
      btn.addEventListener("click", function () {
        switchTab(btn.getAttribute("data-tab"), false);
      });
    });

    byId("btnAlertGotoSettings").addEventListener("click", function () {
      switchTab("settings", false);
      byId("cfgShippingExe").focus();
    });

    // 管理者コンソール操作種別タイル
    document.querySelectorAll("[data-op]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        if (!state.consoleDraft) return;
        state.consoleDraft.operation = btn.getAttribute("data-op");
        renderConsoleVisibility();
        scheduleDraftSync(true);
      });
    });

    byId("btnTargetRole").addEventListener("click", function () {
      if (!state.consoleDraft) return;
      state.consoleDraft.targetMode = "role";
      renderConsoleVisibility();
      scheduleDraftSync(true);
    });

    byId("btnTargetCustom").addEventListener("click", function () {
      if (!state.consoleDraft) return;
      state.consoleDraft.targetMode = "custom";
      renderConsoleVisibility();
      scheduleDraftSync(true);
    });

    // 管理者コンソール選択系フォーム変更時の即時同期
    [
      "conTargetRole",
      "conCommandType",
      "conSummon",
      "conIsThrall",
      "conSpellCharge",
      "conBlizzard",
      "conSlomo",
      "conGod",
      "conEndMatch",
      "conStatusProp",
      "conStatusToggle",
      "conItemSelect",
      "conChatBroadcast",
      "conAutoBroadcast",
    ].forEach(function (id) {
      byId(id).addEventListener("change", function () {
        renderConsoleVisibility();
        scheduleDraftSync(true);
      });
    });

    [
      "conCustomTarget",
      "conRawCommand",
      "conStatusNumber",
    ].forEach(function (id) {
      byId(id).addEventListener("input", function () {
        scheduleDraftSync(false);
      });
    });

    byId("conChatMessage").addEventListener("input", function () {
      syncChatTextareaHeight();
      scheduleDraftSync(false);
    });

    window.addEventListener("resize", function () {
      syncChatTextareaHeight();
    });

    byId("conItemCount").addEventListener("input", function () {
      renderItemCountPresets();
      scheduleDraftSync(false);
    });

    byId("conStorageLimit").addEventListener("input", function () {
      renderStoragePresets();
      scheduleDraftSync(false);
    });

    // 管理者コンソール送信ボタン
    byId("btnConsoleSubmit").addEventListener("click", async function () {
      if (state.submittingConsole) return;
      const req = buildConsoleActionRequest();
      if (!req) return;
      const btn = byId("btnConsoleSubmit");
      state.submittingConsole = true;
      btn.disabled = true;
      btn.classList.add("is-sending");
      btn.setAttribute("aria-busy", "true");
      try {
        const res = await callBackend("execute_admin_console_action", { request: req });
        const toastType = res.ok
          ? (res.code === "API_HIGH_VALUE_WARNING" ? "warn" : "success")
          : "error";
        showToast(res.message, toastType);
      } catch (err) {
        showToast(String(err), "error");
      } finally {
        state.submittingConsole = false;
        btn.classList.remove("is-sending");
        btn.removeAttribute("aria-busy");
        btn.disabled = false;
      }
    });

    byId("btnClearConsoleLogs").addEventListener("click", async function () {
      try {
        await callBackend("clear_console_logs");
        state.consoleLogs = [];
        renderLogEntries(
          "consoleLogBox",
          state.consoleLogs,
          "コンソールから送信した操作ログがここにリアルタイム表示されます。",
          true
        );
      } catch (err) {
        showToast(String(err), "error");
      }
    });

    // 基本設定フォーム入力時のドラフト自動同期
    [
      "cfgShippingExe",
      "cfgPort1",
      "cfgPort2",
      "cfgPatchPort",
      "cfgRestartWait",
    ].forEach(function (id) {
      byId(id).addEventListener("input", function () {
        scheduleDraftSync(false);
      });
    });

    byId("cfgSwitchPort").addEventListener("change", function () {
      byId("cfgPort2").disabled = !byId("cfgSwitchPort").checked;
      scheduleDraftSync(true);
    });

    byId("cfgAutoBroadcast").addEventListener("change", function () {
      scheduleDraftSync(true);
    });

    byId("cfgWatchdog").addEventListener("change", function () {
      state.autoRestartWatchdog = Boolean(byId("cfgWatchdog").checked);
      renderServerMonitor();
      scheduleDraftSync(true);
    });

    byId("btnPickExe").addEventListener("click", async function () {
      try {
        const picked = await callBackend("pick_server_executable");
        if (picked && picked.path) {
          byId("cfgShippingExe").value = picked.path;
          state.serverExeExists = Boolean(picked.exists);
          renderExeStatus();
          scheduleDraftSync(true);
          showToast("実行ファイルを選択しました。「./launcher_config.json に保存」で反映できます。", "success");
        }
      } catch (err) {
        showToast(String(err), "error");
      }
    });

    byId("btnSaveConfig").addEventListener("click", async function () {
      try {
        const cfg = buildConfigFromForm();
        const watchdog = Boolean(byId("cfgWatchdog").checked);
        const res = await callBackend("save_config", {
          config: cfg,
          autoRestartWatchdog: watchdog,
        });
        state.config = res.config;
        state.configDraft = res.config;
        state.autoRestartWatchdog = res.autoRestartWatchdog;
        state.serverExeExists = res.serverExeExists;
        state.legacyFridaDllDetected = res.legacyFridaDllDetected;
        byId("conAutoBroadcast").checked = Boolean(res.config.autoBroadcastDefault);
        renderConfigForm();
        renderServerMonitor();
        scheduleDraftSync(true);
        showToast("./launcher_config.json に設定を保存しました！", "success");
      } catch (err) {
        showToast(String(err), "error");
      }
    });

    byId("btnResetConfig").addEventListener("click", async function () {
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

    // 試合ルール入力
    [
      "ruleMaxPlayers",
      "ruleDaysBlizzard",
      "ruleDayMinutes",
      "ruleThralls",
      "rulePredatorDmg",
      "ruleCold",
      "ruleHunger",
      "ruleCoal",
    ].forEach(function (id) {
      byId(id).addEventListener("input", function () {
        renderUeArgPreview();
        scheduleDraftSync(false);
        scheduleNextRoundAutoSync();
      });
    });

    byId("btnResetRules").addEventListener("click", function () {
      applyMatchSettingsToForm({
        maxPlayers: 8,
        daysBeforeBlizzard: 3,
        dayMinutes: 9,
        predatorDamage: 1.0,
        coldIntensity: 1.0,
        hungerRate: 1.0,
        coalBurnRate: 1.0,
        thralls: 2,
      });
      scheduleDraftSync(true);
      scheduleNextRoundAutoSync();
      showToast("試合ルールをデフォルトに戻しました。", "success");
    });

    byId("btnClearMods").addEventListener("click", function () {
      state.selectedContentNumbers.clear();
      state.selectedOptionNumbers.clear();
      renderModGrids();
      scheduleDraftSync(true);
      scheduleNextRoundAutoSync();
      showToast("選択中のMODをすべてクリアしました。", "warn");
    });

    // サーバー起動・即時再起動・停止・カウントダウン制御

    /** サーバー起動およびパッチ注入シーケンスをバックエンドへ要求する。 */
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

    byId("btnLaunchFromSetup").addEventListener("click", triggerLaunch);
    byId("btnMonLaunch").addEventListener("click", triggerLaunch);

    /** 稼働中サーバーの即時再起動をバックエンドへ要求する。 */
    async function triggerRestart() {
      try {
        await callBackend("restart_server_now");
        showToast("サーバーの即時再起動を要求しました。", "warn");
      } catch (err) {
        showToast(String(err), "error");
      }
    }

    /** 稼働中サーバーの停止処理をバックエンドへ要求する。 */
    async function triggerStop() {
      try {
        await callBackend("stop_server");
        showToast("サーバー停止処理を実行しています。", "warn");
      } catch (err) {
        showToast(String(err), "error");
      }
    }

    byId("btnMonRestart").addEventListener("click", triggerRestart);
    byId("btnMonStop").addEventListener("click", triggerStop);

    byId("btnCountdownReconfig").addEventListener("click", async function () {
      try {
        await callBackend("cancel_countdown_for_reconfigure");
        switchTab("mods", false);
        showToast("自動再起動を停止しました。マップ・MODを変更して起動してください。", "success");
      } catch (err) {
        showToast(String(err), "error");
      }
    });

    byId("btnClearServerLogs").addEventListener("click", async function () {
      try {
        await callBackend("clear_server_logs");
        state.serverLogs = [];
        renderLogEntries(
          "serverLogBox",
          state.serverLogs,
          "サーバー起動・ウォッチドッグ・再起動イベントがここに表示されます。",
          false
        );
      } catch (err) {
        showToast(String(err), "error");
      }
    });

    byId("btnOpenLogsDir").addEventListener("click", async function () {
      try {
        await callBackend("open_logs_folder");
      } catch (err) {
        showToast(String(err), "error");
      }
    });

    // アプリ内ライセンスモーダル
    const licenseBackdrop = byId("licenseModalBackdrop");
    const licenseTextEl = byId("licenseModalText");
    const closeLicenseBtn = byId("btnCloseLicenseModal");

    /** ライセンス表示モーダルを閉じる。 */
    function closeLicenseModal() {
      if (!licenseBackdrop) return;
      licenseBackdrop.classList.remove("is-open");
      licenseBackdrop.setAttribute("aria-hidden", "true");
    }

    /** ライセンス表示モーダルを開き、初回のみ埋め込みライセンス本文を取得する。 */
    async function openLicenseModal() {
      if (!licenseBackdrop || !licenseTextEl) return;
      licenseBackdrop.classList.add("is-open");
      licenseBackdrop.setAttribute("aria-hidden", "false");
      if (state.licenseText === null) {
        licenseTextEl.textContent = "読み込み中...";
        try {
          state.licenseText = await callBackend("get_license_text");
        } catch (err) {
          licenseTextEl.textContent = "ライセンス情報の読み込みに失敗しました: " + String(err);
          return;
        }
      }
      licenseTextEl.textContent = state.licenseText;
      licenseTextEl.scrollTop = 0;
      if (closeLicenseBtn) closeLicenseBtn.focus();
    }

    byId("btnShowLicense").addEventListener("click", openLicenseModal);
    closeLicenseBtn.addEventListener("click", closeLicenseModal);
    licenseBackdrop.addEventListener("click", function (event) {
      if (event.target === licenseBackdrop) {
        closeLicenseModal();
      }
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && licenseBackdrop.classList.contains("is-open")) {
        event.preventDefault();
        closeLicenseModal();
      }
    });
  }

  /** バックエンドから配信されるログおよびサーバー状態の Tauri イベントを購読する。 */
  async function subscribeTauriEvents() {
    if (!listen) return;
    await listen("dh://console-log", function (ev) {
      if (!ev || !ev.payload) return;
      state.consoleLogs.push(ev.payload);
      if (state.consoleLogs.length > 300) state.consoleLogs.shift();
      renderLogEntries(
        "consoleLogBox",
        state.consoleLogs,
        "コンソールから送信した操作ログがここにリアルタイム表示されます。",
        true
      );
    });

    await listen("dh://server-log", function (ev) {
      if (!ev || !ev.payload) return;
      state.serverLogs.push(ev.payload);
      if (state.serverLogs.length > 400) state.serverLogs.shift();
      renderLogEntries(
        "serverLogBox",
        state.serverLogs,
        "サーバー起動・ウォッチドッグ・再起動イベントがここに表示されます。",
        false
      );
    });

    await listen("dh://server-state", function (ev) {
      if (!ev || !ev.payload) return;
      state.serverStatus = ev.payload;
      renderServerMonitor();
    });
  }

  /**
   * ウィンドウのフォーカスおよび可視状態から無限アニメーション停止クラスを同期する。
   */
  function syncWindowActivityState() {
    if (!document.body) {
      return;
    }
    const isInactive = Boolean(document.hidden || !document.hasFocus());
    document.body.classList.toggle("is-window-inactive", isInactive);
  }

  /**
   * ウィンドウ非アクティブまたは非表示時に無限アニメーションを一時停止するガードを登録する。
   */
  function installWindowActivityAnimationGuard() {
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

  /** アプリ起動時にドロップダウン初期化、イベント購読、初期スナップショット反映を実行する。 */
  async function init() {
    installWindowActivityAnimationGuard();
    nbSelect.enhanceAll();
    bindEvents();
    await subscribeTauriEvents();
    try {
      const snap = await callBackend("get_initial_state");
      state.config = snap.config;
      state.serverExeExists = Boolean(snap.serverExeExists);
      state.legacyFridaDllDetected = Boolean(snap.legacyFridaDllDetected);
      state.consoleCatalog = snap.consoleCatalog;
      state.maps = snap.maps || [];
      state.defaultMods = snap.defaultMods || [];
      state.clientRequiredMods = snap.clientRequiredMods || [];
      state.practicalMods = snap.practicalMods || [];
      state.funMods = snap.funMods || [];
      state.conflictPairs = snap.conflictPairs || [];
      rebuildLookupIndices();
      state.serverStatus = snap.serverStatus;
      state.consoleLogs = snap.consoleLogs || [];
      state.serverLogs = snap.serverLogs || [];

      if (snap.appVersion) {
        byId("footerVersion").textContent = "DH_TOOL_JA_ServerLauncher v" + snap.appVersion;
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
      renderLogEntries(
        "consoleLogBox",
        state.consoleLogs,
        "コンソールから送信した操作ログがここにリアルタイム表示されます。",
        true
      );
      renderLogEntries(
        "serverLogBox",
        state.serverLogs,
        "サーバー起動・ウォッチドッグ・再起動イベントがここに表示されます。",
        false
      );
      switchTab(state.activeTab, true);

      if (snap.configNotice) {
        showToast(snap.configNotice, snap.configOutcome === "load_failed" ? "warn" : "success");
      }
    } catch (err) {
      showToast("初期状態の読み込みに失敗しました: " + String(err), "error");
    }
  }

  document.addEventListener("DOMContentLoaded", init);
})();
