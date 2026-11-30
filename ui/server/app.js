/**
 * @fileoverview DH_ServerLauncher デスクトップ GUI フロントエンド制御スクリプト。
 * 管理者コンソール送信、試合・MOD 設定、サーバー監視、基本設定の各タブと
 * Tauri v2 IPC、リアルタイムイベント購読、ライセンスおよび自動更新モーダルを管理する。
 */
(function () {
  "use strict";

  // ==================== 定数・Tauri ブリッジ・状態・DOM キャッシュ ====================

  /** Tauri グローバルブリッジ参照。 */
  const tauriGlobal = window.__TAURI__;
  /** Tauri バックエンドコマンド呼び出し関数。 */
  const invoke = tauriGlobal && tauriGlobal.core ? tauriGlobal.core.invoke : null;
  /** Tauri バックエンドイベント購読関数。 */
  const listen = tauriGlobal && tauriGlobal.event ? tauriGlobal.event.listen : null;

  /** UI ドラフトを保存する localStorage キー。 */
  const DRAFT_STORAGE_KEY = "dh_server_launcher_ui_draft_v1";
  /** UI ドラフト IPC 同期のデバウンス時間 (ms)。 */
  const DRAFT_SYNC_DEBOUNCE_MS = 120;
  /** 次回ラウンド設定自動反映のデバウンス時間 (ms)。 */
  const PLAN_SYNC_DEBOUNCE_MS = 300;
  /** トースト通知の自動非表示時間 (ms)。 */
  const TOAST_AUTO_DISMISS_MS = 4200;
  /** トースト退場アニメーション完了待ちフォールバック時間 (ms)。 */
  const TOAST_LEAVE_FALLBACK_MS = 260;
  /** 管理者コンソールログの最大保持件数。 */
  const MAX_CONSOLE_LOGS = 300;
  /** サーバー稼働イベントログの最大保持件数。 */
  const MAX_SERVER_LOGS = 400;

  /** 許可されたメインタブ識別子集合。 */
  const VALID_TABS = new Set(["console", "mods", "monitor", "settings"]);
  /** コンソールログ空時のプレースホルダー文言。 */
  const CONSOLE_LOG_EMPTY_TEXT = "コンソールから送信した操作ログがここにリアルタイム表示されます。";
  /** サーバーログ空時のプレースホルダー文言。 */
  const SERVER_LOG_EMPTY_TEXT = "サーバー起動・ウォッチドッグ・再起動イベントがここに表示されます。";
  /** キャンセル不可とみなす自動更新ステージ集合。 */
  const NON_CANCELLABLE_UPDATE_STAGES = new Set(["verifying", "applying", "restarting"]);

  /** 管理者コンソール命令種別と実行コマンド接頭辞の対応表。 */
  const COMMAND_PREFIX_MAP = Object.freeze({
    summon: "summon",
    isThrall: "setisthrall",
    spellCharge: "setspellcharge",
    blizzardIntensity: "setblizzardintensity",
    slomo: "slomo",
    god: "god",
    endMatch: "endmatch",
  });

  /** ストレージ容量プリセットの短縮表示ラベル対応表。 */
  const STORAGE_PRESET_SHORT_LABELS = Object.freeze({
    "10": "10 (通常)",
    "20": "20 (2倍)",
    "30": "30 (3倍)",
  });

  /** 試合ルールの既定値セット。 */
  const DEFAULT_MATCH_SETTINGS = Object.freeze({
    maxPlayers: 8,
    daysBeforeBlizzard: 3,
    dayMinutes: 9,
    predatorDamage: 1.0,
    coldIntensity: 1.0,
    hungerRate: 1.0,
    coalBurnRate: 1.0,
    thralls: 2,
  });

  /** サーバー稼働フェーズ識別子と日本語表示ラベルの対応表。 */
  const PHASE_LABELS = Object.freeze({
    launching: "起動・注入中",
    running: "稼働中",
    countdown: "再起動待機中",
    restarting: "再起動中",
    stopping: "停止処理中",
  });

  /** サーバー稼働フェーズ識別子とステータスピル CSS クラスの対応表。 */
  const PHASE_PILL_CLASSES = Object.freeze({
    launching: "is-launching",
    running: "is-running",
    countdown: "is-countdown",
    restarting: "is-restarting",
    stopping: "is-stopping",
  });

  /** 変更イベントで即時同期する管理者コンソール入力要素 ID 一覧。 */
  const CONSOLE_CHANGE_INPUT_IDS = Object.freeze([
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
  ]);

  /** 入力イベントでデバウンス同期する管理者コンソール文字列入力 ID 一覧。 */
  const CONSOLE_TEXT_INPUT_IDS = Object.freeze([
    "conCustomTarget",
    "conRawCommand",
    "conStatusNumber",
  ]);

  /** 入力イベントでデバウンス同期する基本設定入力 ID 一覧。 */
  const CONFIG_TEXT_INPUT_IDS = Object.freeze([
    "cfgShippingExe",
    "cfgPort1",
    "cfgPort2",
    "cfgPatchPort",
    "cfgRestartWait",
  ]);

  /** 試合ルール数値入力要素 ID 一覧。 */
  const RULE_INPUT_IDS = Object.freeze([
    "ruleMaxPlayers",
    "ruleDaysBlizzard",
    "ruleDayMinutes",
    "ruleThralls",
    "rulePredatorDmg",
    "ruleCold",
    "ruleHunger",
    "ruleCoal",
  ]);

  /** カスタムドロップダウンポータル (nbSelect) のレイアウト定数。 */
  const NB_SELECT_CONFIG = Object.freeze({
    defaultVisibleItems: 3,
    fallbackOptionHeightPx: 41,
    optionGapPx: 4,
    listPaddingTopPx: 6,
    listPaddingBottomPx: 6,
    portalBorderOverheadPx: 8,
    searchBarOverheadPx: 50,
    viewportMarginPx: 12,
    triggerGapPx: 6,
    minListHeightPx: 96,
    minPortalWidthPx: 220,
  });

  /** カスタムドロップダウントリガー用の下向き矢印 SVG マークアップ。 */
  const NB_SELECT_CHEVRON_SVG =
    '<svg viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">' +
    '<path d="M2.5 5.25L8 11.25L13.5 5.25" stroke="currentColor" stroke-width="2.8" stroke-linecap="square" stroke-linejoin="miter"/>' +
    "</svg>";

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
  };

  /** ID 指定 DOM 要素の高速参照用キャッシュ。 */
  const domCache = new Map();

  /** アプリケーション全体で共有するフロントエンド状態。 */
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
    pendingUpdate: null,
    isCheckingUpdate: false,
    isApplyingUpdate: false,
  };

  // ==================== ヘルパー・UI 描画・IPC 関数 ====================

  /**
   * 指定 ID の DOM 要素をキャッシュ経由で取得する。
   * @param {string} id 要素 ID
   * @returns {HTMLElement | null} 取得した要素（未存在時は null）
   */
  function byId(id) {
    const cached = domCache.get(id);
    if (cached && cached.isConnected) {
      return cached;
    }
    const el = document.getElementById(id);
    if (el) {
      domCache.set(id, el);
    } else if (cached) {
      domCache.delete(id);
    }
    return el;
  }

  /**
   * 指定 ID フォーム要素の文字列値を安全に取得する。
   * @param {string} id 要素 ID
   * @param {string} [fallback] 未存在時の既定値
   * @returns {string} 入力値文字列
   */
  function getValueById(id, fallback) {
    const el = byId(id);
    return el && "value" in el ? String(el.value) : (fallback || "");
  }

  /**
   * 指定 ID チェックボックス要素のチェック状態を安全に取得する。
   * @param {string} id 要素 ID
   * @returns {boolean} チェック状態
   */
  function getCheckedById(id) {
    const el = byId(id);
    return Boolean(el && "checked" in el && el.checked);
  }

  /**
   * 指定 ID フォーム要素の値を安全に設定する。
   * @param {string} id 要素 ID
   * @param {string} value 設定する文字列値
   */
  function setValueById(id, value) {
    const el = byId(id);
    if (el && "value" in el) {
      el.value = value;
    }
  }

  /**
   * 指定 ID チェックボックス要素のチェック状態を安全に設定する。
   * @param {string} id 要素 ID
   * @param {boolean} checked 設定するチェック状態
   */
  function setCheckedById(id, checked) {
    const el = byId(id);
    if (el && "checked" in el) {
      el.checked = Boolean(checked);
    }
  }

  /**
   * 指定 ID 要素のテキスト内容を安全に設定する。
   * @param {string} id 要素 ID
   * @param {string} text 表示文字列
   */
  function setTextById(id, text) {
    const el = byId(id);
    if (el) {
      el.textContent = text;
    }
  }

  /**
   * 指定 ID 要素の `style.display` を安全に設定する。
   * @param {string} id 要素 ID
   * @param {string} displayValue CSS display 値
   */
  function setDisplayById(id, displayValue) {
    const el = byId(id);
    if (el) {
      el.style.display = displayValue;
    }
  }

  /**
   * 指定 ID 要素へ安全にイベントリスナーを登録する。
   * @param {string} id 要素 ID
   * @param {string} eventName イベント名
   * @param {EventListener} handler イベントハンドラー
   */
  function onById(id, eventName, handler) {
    const el = byId(id);
    if (el) {
      el.addEventListener(eventName, handler);
    }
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

    /**
     * トースト DOM をタイマー解放と併せて即座に削除する。
     */
    function removeNow() {
      if (fallbackTimer !== null) {
        window.clearTimeout(fallbackTimer);
        fallbackTimer = null;
      }
      if (toast.parentNode) {
        toast.parentNode.removeChild(toast);
      }
    }

    /**
     * トーストを退場アニメーション付きで破棄する。
     */
    function dismissToast() {
      if (toast.dataset.closing === "1") return;
      toast.dataset.closing = "1";
      if (autoDismissTimer !== null) {
        window.clearTimeout(autoDismissTimer);
        autoDismissTimer = null;
      }
      if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
        removeNow();
        return;
      }
      toast.addEventListener("animationend", removeNow, { once: true });
      toast.classList.add("is-leaving");
      fallbackTimer = window.setTimeout(removeNow, TOAST_LEAVE_FALLBACK_MS);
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

    autoDismissTimer = window.setTimeout(dismissToast, TOAST_AUTO_DISMISS_MS);
  }

  /**
   * Tauri バックエンドの IPC コマンドを呼び出す。
   * @param {string} cmd コマンド名
   * @param {Record<string, unknown>} [args] 引数オブジェクト
   * @returns {Promise<any>} コマンド実行結果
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
   * @returns {string} 抽出されたファイル名
   */
  function extractFileName(pathStr) {
    if (!pathStr) return "";
    const parts = pathStr.replace(/\\/g, "/").split("/");
    return parts[parts.length - 1] || "";
  }

  /**
   * バイト数を人間が読みやすい単位 (B / KiB / MiB) へ整形する。
   * @param {number | null | undefined} bytes バイト数
   * @returns {string} 整形済みサイズ文字列
   */
  function formatUpdateBytes(bytes) {
    if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes <= 0) return "";
    if (bytes < 1024) return bytes + " B";
    if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KiB";
    return (bytes / (1024 * 1024)).toFixed(2) + " MiB";
  }

  /**
   * 3 つのネオブルータリズム方形ドットが跳ねるローディング要素を生成する。
   * @param {"is-sm" | "is-lg" | ""} sizeClass サイズ修飾クラス
   * @returns {HTMLSpanElement} 3 ドットローダー DOM
   */
  function createThreeDotLoader(sizeClass) {
    const wrap = document.createElement("span");
    wrap.className = sizeClass ? "pak-loading-dots " + sizeClass : "pak-loading-dots";
    wrap.setAttribute("aria-hidden", "true");
    for (let i = 0; i < 3; i++) {
      wrap.appendChild(document.createElement("span"));
    }
    return wrap;
  }

  /**
   * 3 ドットローダー用の冪等キャッシュ属性を解除してプレーンテキストを設定する。
   * @param {HTMLElement | null} el 描画先要素
   * @param {string} text 表示するテキスト
   */
  function setPlainText(el, text) {
    if (!el) return;
    delete el.dataset.dotsLabel;
    delete el.dataset.dotsSize;
    if (el.textContent !== text || el.querySelector(".pak-loading-dots")) {
      el.textContent = text;
    }
  }

  /**
   * 指定要素へテキストと 3 ドットローディングアニメーションを冪等に描画する。
   * @param {HTMLElement | null} el 描画先要素
   * @param {string} labelText 表示ラベル
   * @param {"is-sm" | "is-lg" | ""} sizeClass ドットサイズ修飾クラス
   */
  function setLabelWithDots(el, labelText, sizeClass) {
    if (!el) return;
    const normalizedLabel = labelText || "";
    const normalizedSize = sizeClass || "";
    if (
      el.dataset.dotsLabel === normalizedLabel &&
      el.dataset.dotsSize === normalizedSize &&
      el.querySelector(".pak-loading-dots")
    ) {
      return;
    }
    el.textContent = "";
    if (normalizedLabel) {
      el.appendChild(document.createTextNode(normalizedLabel));
    }
    el.appendChild(createThreeDotLoader(normalizedSize));
    el.dataset.dotsLabel = normalizedLabel;
    el.dataset.dotsSize = normalizedSize;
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

  // ==================== カスタムドロップダウンポータル (nbSelect) ====================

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
        scheduleDraftSync(false);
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
        scheduleDraftSync(false);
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
  function nbSelectRefresh(select) {
    if (!select) return;
    const entry = nbSelectState.widgetMap.get(select);
    if (!entry) return;
    entry.valueEl.textContent = nbSelectGetSelectedText(select);
    entry.trigger.disabled = Boolean(select.disabled);
  }

  /**
   * 登録済みすべてのカスタムセレクトの表示を同期する。
   */
  function nbSelectRefreshAll() {
    for (let i = 0; i < nbSelectState.allSelects.length; i++) {
      nbSelectRefresh(nbSelectState.allSelects[i]);
    }
  }

  /**
   * カスタムセレクトの表示状態を切り替える。
   * @param {HTMLSelectElement | null} select 対象 select 要素
   * @param {boolean} visible 表示するかどうか
   */
  function nbSelectSetVisible(select, visible) {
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
  function nbSelectClose(restoreFocus) {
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
  function nbSelectEnhanceAll() {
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
  function populateSelect(selectEl, items, selectedValue) {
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

  // ==================== ドラフト同期・タブ切替・レイアウト調整 ====================

  /**
   * 現在の全タブのフォーム入力状態からバックエンド同期用ドラフトを構築する。
   * @returns {Record<string, unknown>} 同期用 UI ドラフト
   */
  function buildUiDraftPayload() {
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
  function scheduleDraftSync(immediate) {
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
      if (!invoke) return;
      invoke("sync_ui_draft", { draft: buildUiDraftPayload() }).catch(function () {});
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
    }, PLAN_SYNC_DEBOUNCE_MS);
  }

  /**
   * 表示中のメインタブを切り替える。
   * @param {string} tabName タブ識別子
   * @param {boolean} skipSync ドラフト同期を抑止する場合 true
   */
  function switchTab(tabName, skipSync) {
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
   * チャット送信テキストエリアの高さを 3 行〜送信ボタン直前までの範囲で動的調整する。
   */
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
   * @returns {{value: string, label: string, isToggle: boolean} | null} 仕様定義（未存在時は null）
   */
  function findStatusSpec(propValue) {
    return state.statusSpecByValue.get(propValue) || null;
  }

  /**
   * 管理者コンソールフォームの現在の入力値をドラフトオブジェクトとして読み取る。
   * @returns {Record<string, any>} コンソール入力ドラフト
   */
  function readConsoleDraftFromForm() {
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
   * 管理者コンソールの各セレクト候補と初期ドラフト値をフォームへ反映する。
   */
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
  function renderConsoleVisibility() {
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

  // ==================== タブ 02: 試合・MOD 設定 ====================

  /**
   * MOD カタログおよびステータス定義の O(1) 参照用 Map インデックスを再構築する。
   */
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
   * @returns {Record<string, any> | null} MOD 定義（未存在時は null）
   */
  function findServerModById(modId) {
    return state.serverModById.get(modId) || null;
  }

  /**
   * サーバー単体 MOD をメニュー番号から O(1) で検索する。
   * @param {number} num メニュー番号
   * @returns {Record<string, any> | null} MOD 定義（未存在時は null）
   */
  function findServerModByNumber(num) {
    return state.serverModByNumber.get(num) || null;
  }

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
   * 試合ルール入力フォームから現在の数値設定を読み取る。
   * @returns {Record<string, number>} 試合ルール設定オブジェクト
   */
  function readMatchSettingsFromForm() {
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
   * 試合ルールオブジェクトをフォーム入力欄へ反映し、UE 起動引数プレビューを更新する。
   * @param {Record<string, number> | null | undefined} settings 試合ルール設定
   */
  function applyMatchSettingsToForm(settings) {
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
    setTextById("ueArgPreview", "UE起動引数: " + preview);
  }

  /**
   * 選択可能なマップタイル一覧を描画する。
   */
  function renderMaps() {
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
  function renderDefaultMods() {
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
  function renderModGrids() {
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

  // ==================== タブ 03: サーバー稼働モニター ====================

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
  function renderServerMonitor() {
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

  // ==================== タブ 04: 基本設定・ログ描画 ====================

  /**
   * 現在の設定ドラフトを基本設定フォームの各入力欄へ反映する。
   */
  function renderConfigForm() {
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
  function renderExeStatus() {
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
   * 基本設定フォームの入力値からバックエンド保存用の `AppConfig` オブジェクトを構築する。
   * @returns {Record<string, unknown>} 設定オブジェクト
   */
  function buildConfigFromForm() {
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
  function buildLaunchRequest() {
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
   * コンソールログまたはサーバーログ 1 件分の DOM 行要素を生成する。
   * @param {Record<string, any>} entry ログエントリ
   * @param {boolean} isConsole 管理者コンソールログの場合 true
   * @returns {HTMLDivElement} ログ行 DOM 要素
   */
  function createLogEntryElement(entry, isConsole) {
    const line = document.createElement("div");
    line.className = "log-line";

    const timeEl = document.createElement("span");
    timeEl.className = "log-time";
    timeEl.textContent = "[" + (entry.time || "") + "]";

    const tagEl = document.createElement("span");
    const tone = isConsole ? (entry.tone || "info") : (entry.level || "info");
    tagEl.className = "log-tag tone-" + tone;
    tagEl.textContent = isConsole ? (entry.category || "") : (entry.level || "INFO").toUpperCase();

    const msgEl = document.createElement("span");
    msgEl.className = "log-msg selectable";
    msgEl.textContent = isConsole ? (entry.detail || "") : (entry.message || "");

    line.appendChild(timeEl);
    line.appendChild(tagEl);
    line.appendChild(msgEl);
    return line;
  }

  /**
   * 新規ログ 1 件を O(1) でログボックスへ追記し、上限超過分の最古行を削除して末尾へスクロールする。
   * @param {string} containerId ログコンテナ要素 ID
   * @param {Record<string, any>} entry 追加ログエントリ
   * @param {number} maxEntries 最大表示行数
   * @param {boolean} isConsole 管理者コンソールログの場合 true
   */
  function appendLogEntry(containerId, entry, maxEntries, isConsole) {
    const box = byId(containerId);
    if (!box || !entry) return;
    const firstChild = box.firstElementChild;
    if (firstChild && firstChild.classList.contains("log-empty")) {
      box.textContent = "";
    }
    box.appendChild(createLogEntryElement(entry, isConsole));
    while (box.children.length > maxEntries) {
      box.removeChild(box.firstElementChild);
    }
    box.scrollTop = box.scrollHeight;
  }

  /**
   * コンソールログまたはサーバーログの配列を単一行ログボックスへ全件描画し末尾へスクロールする。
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
    for (let i = 0; i < entries.length; i++) {
      frag.appendChild(createLogEntryElement(entries[i], isConsole));
    }
    box.appendChild(frag);
    box.scrollTop = box.scrollHeight;
  }

  // ==================== サーバー操作・モーダル・自動更新 ====================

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
   * ライセンス表示モーダルを閉じる。
   */
  function closeLicenseModal() {
    const licenseBackdrop = byId("licenseModalBackdrop");
    if (!licenseBackdrop) return;
    licenseBackdrop.classList.remove("is-open");
    licenseBackdrop.setAttribute("aria-hidden", "true");
  }

  /**
   * ライセンス表示モーダルを開き、初回のみ埋め込みライセンス本文を取得する。
   */
  async function openLicenseModal() {
    const licenseBackdrop = byId("licenseModalBackdrop");
    const licenseTextEl = byId("licenseModalText");
    const closeLicenseBtn = byId("btnCloseLicenseModal");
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

  /**
   * 自動更新モーダル内のボタン活性状態を更新実行中フラグへ同期する。
   */
  function syncUpdateModalButtons() {
    const busy = Boolean(state.isApplyingUpdate);
    const closeUpdateBtn = byId("btnCloseUpdateModal");
    const updateLaterBtn = byId("btnUpdateLater");
    const updateCancelBtn = byId("btnUpdateCancel");
    const updateConfirmBtn = byId("btnUpdateConfirm");

    if (closeUpdateBtn) closeUpdateBtn.disabled = busy;
    if (updateLaterBtn) {
      updateLaterBtn.disabled = busy;
      updateLaterBtn.style.display = busy ? "none" : "";
    }
    if (updateCancelBtn) {
      updateCancelBtn.style.display = busy ? "" : "none";
      updateCancelBtn.disabled = false;
    }
    if (updateConfirmBtn) {
      updateConfirmBtn.disabled = busy;
      updateConfirmBtn.classList.toggle("is-updating", busy);
      if (busy) {
        setLabelWithDots(updateConfirmBtn, "更新中", "is-sm");
      } else {
        setPlainText(updateConfirmBtn, "今すぐ更新して再起動");
      }
    }
  }

  /**
   * 自動更新モーダル内の進捗バーをインプレース更新する。
   * @param {{ stage?: string, downloadedBytes?: number, totalBytes?: number | null, percent?: number | null, speedBps?: number, message?: string } | null} ev 進捗イベントペイロード
   */
  function renderUpdateProgress(ev) {
    const box = byId("updateProgressBox");
    if (!box) return;
    if (!ev) {
      box.style.display = "none";
      return;
    }
    box.style.display = "";
    const fill = byId("updateProgressFill");
    const stageEl = byId("updateProgressStage");
    const statsEl = byId("updateProgressStats");
    const updateCancelBtn = byId("btnUpdateCancel");
    const hasPercent = typeof ev.percent === "number";
    if (fill) {
      fill.classList.toggle("is-indeterminate", !hasPercent);
      fill.style.width = hasPercent ? Math.max(0, Math.min(100, ev.percent)) + "%" : "";
    }
    if (stageEl) {
      stageEl.textContent = ev.message || "更新処理中...";
    }
    if (statsEl) {
      const parts = [];
      if (hasPercent) parts.push(ev.percent + "%");
      if (typeof ev.downloadedBytes === "number" && ev.downloadedBytes > 0) {
        if (typeof ev.totalBytes === "number" && ev.totalBytes > 0) {
          parts.push(
            formatUpdateBytes(ev.downloadedBytes) + " / " + formatUpdateBytes(ev.totalBytes)
          );
        } else {
          parts.push(formatUpdateBytes(ev.downloadedBytes));
        }
      }
      if (typeof ev.speedBps === "number" && ev.speedBps > 0) {
        parts.push(formatUpdateBytes(ev.speedBps) + "/s");
      }
      statsEl.textContent = parts.join(" ・ ");
    }
    if (updateCancelBtn && NON_CANCELLABLE_UPDATE_STAGES.has(ev.stage)) {
      updateCancelBtn.disabled = true;
    }
  }

  /**
   * 新しい正式リリース確認モーダルを表示する。
   * @param {{ currentVersion: string, latestVersion: string, tagName?: string, releaseName?: string, releaseNotes?: string, publishedAt?: string, assetName?: string, assetSize?: number }} info 更新情報
   */
  function openUpdateModal(info) {
    const updateBackdrop = byId("updateModalBackdrop");
    if (!info || !updateBackdrop) return;
    state.pendingUpdate = info;
    setTextById("updateCurrentVer", "現在 v" + info.currentVersion);
    setTextById("updateLatestVer", "最新 v" + info.latestVersion);
    const metaEl = byId("updateMetaText");
    if (metaEl) {
      const parts = [];
      if (info.assetName) parts.push(info.assetName);
      if (typeof info.assetSize === "number" && info.assetSize > 0) {
        parts.push(formatUpdateBytes(info.assetSize));
      }
      if (info.publishedAt) parts.push(info.publishedAt.slice(0, 10));
      metaEl.textContent = parts.join(" ・ ");
    }
    const notesEl = byId("updateNotesText");
    if (notesEl) {
      notesEl.textContent =
        info.releaseNotes && info.releaseNotes.trim()
          ? info.releaseNotes
          : info.releaseName || "新しい正式リリースが公開されています。";
      notesEl.scrollTop = 0;
    }
    renderUpdateProgress(null);
    syncUpdateModalButtons();
    updateBackdrop.classList.add("is-open");
    updateBackdrop.setAttribute("aria-hidden", "false");
    const updateConfirmBtn = byId("btnUpdateConfirm");
    if (updateConfirmBtn) updateConfirmBtn.focus();
  }

  /**
   * 自動更新モーダルを閉じる（更新処理実行中は閉じない）。
   */
  function closeUpdateModal() {
    const updateBackdrop = byId("updateModalBackdrop");
    if (state.isApplyingUpdate || !updateBackdrop) return;
    updateBackdrop.classList.remove("is-open");
    updateBackdrop.setAttribute("aria-hidden", "true");
  }

  /**
   * GitHub の最新正式リリースを確認する（起動時はサイレント、手動時は結果通知）。
   * @param {boolean} manual 手動ボタン操作による確認の場合 true
   */
  async function checkForLauncherUpdate(manual) {
    if (state.isCheckingUpdate || state.isApplyingUpdate) return;
    state.isCheckingUpdate = true;
    const checkUpdateBtn = byId("btnCheckUpdate");
    if (checkUpdateBtn) checkUpdateBtn.disabled = true;
    try {
      const res = await callBackend("check_launcher_update");
      if (res && res.updateAvailable && res.update) {
        openUpdateModal(res.update);
      } else if (manual) {
        showToast("現在のバージョンが最新の正式リリースです。", "success");
      }
    } catch (err) {
      if (manual) {
        showToast("更新確認エラー: " + String(err), "warn");
      }
    } finally {
      state.isCheckingUpdate = false;
      if (checkUpdateBtn) checkUpdateBtn.disabled = false;
    }
  }

  /**
   * 承認された正式リリースへサーバーランチャーを自動更新・再起動する。
   */
  async function startApplyLauncherUpdate() {
    if (!state.pendingUpdate || state.isApplyingUpdate) return;
    state.isApplyingUpdate = true;
    syncUpdateModalButtons();
    renderUpdateProgress({
      stage: "connecting",
      downloadedBytes: 0,
      totalBytes: null,
      percent: null,
      speedBps: 0,
      message: "GitHub 配布サーバーへ接続中...",
    });
    try {
      await callBackend("apply_launcher_update");
    } catch (err) {
      state.isApplyingUpdate = false;
      syncUpdateModalButtons();
      const msg = String(err);
      showToast(msg, msg.indexOf("キャンセル") >= 0 ? "warn" : "error");
    }
  }

  /**
   * 進行中のサーバーランチャー自動更新ダウンロードへキャンセルシグナルを送信する。
   */
  function cancelLauncherUpdate() {
    callBackend("cancel_launcher_update").catch(function () {});
  }

  // ==================== イベント登録・初期化・起動 ====================

  /**
   * 右クリックメニュー、リロード、開発者ツールおよびカスタムヘッダーのダブルクリック最大化を抑止する。
   */
  function installReloadAndWindowGuards() {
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

  /**
   * 画面上の全ボタン・フォーム入力・モーダルの DOM イベントリスナーを登録する。
   */
  function bindEvents() {
    // カスタムフレームレスウィンドウ操作ボタン
    onById("btnWinMin", "click", function () {
      callBackend("window_minimize").catch(function () {});
    });

    onById("btnWinClose", "click", function () {
      callBackend("window_close").catch(function () {});
    });

    // タブ切替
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

    // 基本設定フォーム入力時のドラフト自動同期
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

    // 試合ルール入力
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

    // サーバー起動・即時再起動・停止・カウントダウン制御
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

    // アプリ内ライセンスモーダル
    onById("btnShowLicense", "click", openLicenseModal);
    onById("btnCloseLicenseModal", "click", closeLicenseModal);
    onById("licenseModalBackdrop", "click", function (event) {
      if (event.target === byId("licenseModalBackdrop")) {
        closeLicenseModal();
      }
    });

    // アプリ内自動更新モーダル（正式リリースのみ対象）
    onById("btnCheckUpdate", "click", function () {
      checkForLauncherUpdate(true);
    });
    onById("btnCloseUpdateModal", "click", closeUpdateModal);
    onById("btnUpdateLater", "click", closeUpdateModal);
    onById("btnUpdateConfirm", "click", startApplyLauncherUpdate);
    onById("btnUpdateCancel", "click", cancelLauncherUpdate);
    onById("updateModalBackdrop", "click", function (event) {
      if (event.target === byId("updateModalBackdrop")) {
        closeUpdateModal();
      }
    });

    document.addEventListener("keydown", function (event) {
      if (event.key !== "Escape") return;
      const updateBackdrop = byId("updateModalBackdrop");
      if (updateBackdrop && updateBackdrop.classList.contains("is-open")) {
        event.preventDefault();
        closeUpdateModal();
        return;
      }
      const licenseBackdrop = byId("licenseModalBackdrop");
      if (licenseBackdrop && licenseBackdrop.classList.contains("is-open")) {
        event.preventDefault();
        closeLicenseModal();
      }
    });
  }

  /**
   * バックエンドから配信されるログおよびサーバー状態の Tauri イベントを購読する。
   */
  async function subscribeTauriEvents() {
    if (!listen) return;
    await listen("dh://console-log", function (ev) {
      if (!ev || !ev.payload) return;
      state.consoleLogs.push(ev.payload);
      if (state.consoleLogs.length > MAX_CONSOLE_LOGS) {
        state.consoleLogs.shift();
      }
      appendLogEntry("consoleLogBox", ev.payload, MAX_CONSOLE_LOGS, true);
    });

    await listen("dh://server-log", function (ev) {
      if (!ev || !ev.payload) return;
      state.serverLogs.push(ev.payload);
      if (state.serverLogs.length > MAX_SERVER_LOGS) {
        state.serverLogs.shift();
      }
      appendLogEntry("serverLogBox", ev.payload, MAX_SERVER_LOGS, false);
    });

    await listen("dh://server-state", function (ev) {
      if (!ev || !ev.payload) return;
      state.serverStatus = ev.payload;
      renderServerMonitor();
    });

    await listen("dh://update-progress", function (ev) {
      if (!ev || !ev.payload) return;
      renderUpdateProgress(ev.payload);
    });
  }

  /**
   * アプリ起動時にドロップダウン初期化、イベント購読、初期スナップショット反映を実行する。
   */
  async function init() {
    installWindowActivityAnimationGuard();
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
      state.conflictPairs = snap.conflictPairs || [];
      rebuildLookupIndices();
      state.serverStatus = snap.serverStatus;
      state.consoleLogs = Array.isArray(snap.consoleLogs)
        ? snap.consoleLogs.slice(-MAX_CONSOLE_LOGS)
        : [];
      state.serverLogs = Array.isArray(snap.serverLogs)
        ? snap.serverLogs.slice(-MAX_SERVER_LOGS)
        : [];

      if (snap.appVersion) {
        setTextById("footerVersion", "DH_ServerLauncher v" + snap.appVersion);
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

  installReloadAndWindowGuards();
  document.addEventListener("DOMContentLoaded", function () {
    init().catch(function (err) {
      showToast("初期状態の読み込みに失敗しました: " + String(err), "error");
    });
  });
})();
