/**
 * @fileoverview DH_ClientLauncher フロントエンド制御スクリプト。
 * Tauri IPC を通じた設定永続化、内蔵 DLL トグル切替、ゲーム起動・強制終了、
 * PAK MOD 管理（SHA-512 検証・配信）、リアルタイムログ表示、ライセンスおよび自動更新モーダル制御を担う。
 */
(function () {
  "use strict";

  // ==================== 定数・状態・DOM 参照 ====================

  /** フロントエンドで保持するログ件数の上限。 */
  const MAX_LOG_ENTRIES = 600;
  /** 実行ファイルパス編集時の自動保存デバウンス時間 (ms)。 */
  const SAVE_DEBOUNCE_MS = 220;
  /** トースト通知の自動非表示時間 (ms)。 */
  const TOAST_AUTO_DISMISS_MS = 3600;
  /** トースト退場アニメーション完了待ちフォールバック時間 (ms)。 */
  const TOAST_LEAVE_FALLBACK_MS = 260;
  /** ログ表示設定を保存する localStorage キー。 */
  const VIEW_PREFS_STORAGE_KEY = "dh_client_launcher_view_prefs_v1";
  /** 既定のゲームクライアント実行ファイル相対パス。 */
  const DEFAULT_EXE_PATH = "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe";
  /** 既定のライセンス参照先 URL。 */
  const DEFAULT_LICENSE_URL = "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/LICENSE";
  /** モックプレビュー描画用の SVG 名前空間 URI。 */
  const SVG_NS = "http://www.w3.org/2000/svg";
  /** 許可されたログフィルター種別集合。 */
  const VALID_LOG_FILTERS = new Set(["ALL", "DLL", "PAK", "ERR"]);
  /** 許可された画面タブ識別子集合。 */
  const VALID_TABS = new Set(["launch", "pak_mods"]);
  /** ダウンロード終了とみなす PAK 進捗ステージ集合。 */
  const TERMINAL_PAK_STAGES = new Set(["completed", "cancelled", "failed"]);
  /** キャンセル不可とみなす自動更新ステージ集合。 */
  const NON_CANCELLABLE_UPDATE_STAGES = new Set(["applying", "restarting", "verifying"]);
  /** PAK MOD 状態コードと日本語バッジ文言の対応表。 */
  const PAK_STATUS_LABELS = Object.freeze({
    verified: "検証済み",
    not_installed: "未導入",
    hash_mismatch: "SHA-512 一致しません",
    sig_mismatch: "署名修復が必要",
    url_unconfigured: "配布URL未設定",
    game_path_invalid: "ゲームパス未検出",
  });

  /** アプリケーション全体で共有するフロントエンド状態。 */
  const state = {
    activeTab: "launch",
    config: {
      exePath: DEFAULT_EXE_PATH,
      builtin: {
        eosFix: true,
        clientConsole: true,
        voiceChat: false,
      },
    },
    statuses: {
      exeExists: false,
    },
    pakMods: {
      gameRootValid: false,
      baseSigValid: false,
      managedDir: null,
      attentionCount: 0,
      mods: [],
    },
    pakLoaded: false,
    isVerifyingPaks: false,
    pakVerifyingById: {},
    pakVerifySeq: 0,
    lastVerifiedExePath: null,
    pakProgress: {},
    pakBusy: {},
    pakImageState: {},
    pakImageCacheBust: 0,
    pakImageBustById: {},
    pakCardById: new Map(),
    pendingDeleteMod: null,
    isDeletingPak: false,
    pendingUpdate: null,
    isCheckingUpdate: false,
    isApplyingUpdate: false,
    licenseUrl: DEFAULT_LICENSE_URL,
    licenseText: null,
    process: {
      status: "idle",
      pid: null,
      exitCode: null,
      modeLabel: "内蔵DLL (2件 / Frida未使用)",
    },
    logs: [],
    visibleLogCount: 0,
    logFilter: "ALL",
    saveTimer: null,
    isLaunching: false,
  };

  /** 画面上の主要 DOM 要素参照マップ。 */
  const els = {
    topNeonRibbon: document.getElementById("topNeonRibbon"),
    appHeader: document.getElementById("appHeader"),
    headerStatusBadge: document.getElementById("headerStatusBadge"),
    winMinBtn: document.getElementById("winMinBtn"),
    winCloseBtn: document.getElementById("winCloseBtn"),
    navTabWraps: document.querySelectorAll(".nav-tab-wrap"),
    tabPanels: document.querySelectorAll(".tab-panel"),
    navTabBtns: document.querySelectorAll(".nav-tab"),
    filterBtns: document.querySelectorAll(".filter-chip"),
    tabLaunchBadge: document.getElementById("tabLaunchBadge"),
    tabPakModsBadge: document.getElementById("tabPakModsBadge"),
    exePathInput: document.getElementById("exePathInput"),
    exeStatusPill: document.getElementById("exeStatusPill"),
    pickExeBtn: document.getElementById("pickExeBtn"),
    autoDetectExeBtn: document.getElementById("autoDetectExeBtn"),
    refreshStatusBtn: document.getElementById("refreshStatusBtn"),
    builtinCountPill: document.getElementById("builtinCountPill"),
    builtinEosFixBtn: document.getElementById("builtinEosFixBtn"),
    builtinConsoleBtn: document.getElementById("builtinConsoleBtn"),
    builtinVoiceBtn: document.getElementById("builtinVoiceBtn"),
    launchModeBadge: document.getElementById("launchModeBadge"),
    processDetailText: document.getElementById("processDetailText"),
    launchBtn: document.getElementById("launchBtn"),
    launchBtnLabel: document.getElementById("launchBtnLabel"),
    terminateBtn: document.getElementById("terminateBtn"),
    logCountPill: document.getElementById("logCountPill"),
    logFeed: document.getElementById("logFeed"),
    autoScrollToggle: document.getElementById("autoScrollToggle"),
    copyLogBtn: document.getElementById("copyLogBtn"),
    clearLogBtn: document.getElementById("clearLogBtn"),
    pakSummaryPill: document.getElementById("pakSummaryPill"),
    openPakFolderBtn: document.getElementById("openPakFolderBtn"),
    reverifyAllPaksBtn: document.getElementById("reverifyAllPaksBtn"),
    pakManagedDirText: document.getElementById("pakManagedDirText"),
    pakModList: document.getElementById("pakModList"),
    footerUpdateBtn: document.getElementById("footerUpdateBtn"),
    footerLicenseBtn: document.getElementById("footerLicenseBtn"),
    footerVersion: document.getElementById("footerVersion"),
    licenseModalBackdrop: document.getElementById("licenseModalBackdrop"),
    licenseModalText: document.getElementById("licenseModalText"),
    licenseCloseBtn: document.getElementById("licenseCloseBtn"),
    pakDeleteModalBackdrop: document.getElementById("pakDeleteModalBackdrop"),
    pakDeleteCloseBtn: document.getElementById("pakDeleteCloseBtn"),
    pakDeleteTargetName: document.getElementById("pakDeleteTargetName"),
    pakDeletePakFile: document.getElementById("pakDeletePakFile"),
    pakDeleteSigFile: document.getElementById("pakDeleteSigFile"),
    pakDeleteCancelBtn: document.getElementById("pakDeleteCancelBtn"),
    pakDeleteConfirmBtn: document.getElementById("pakDeleteConfirmBtn"),
    pakImageModalBackdrop: document.getElementById("pakImageModalBackdrop"),
    pakImageCloseBtn: document.getElementById("pakImageCloseBtn"),
    pakImageModalTitle: document.getElementById("pakImageModalTitle"),
    pakImageModalImg: document.getElementById("pakImageModalImg"),
    pakImageModalCaption: document.getElementById("pakImageModalCaption"),
    updateModalBackdrop: document.getElementById("updateModalBackdrop"),
    updateCloseBtn: document.getElementById("updateCloseBtn"),
    updateCurrentVer: document.getElementById("updateCurrentVer"),
    updateLatestVer: document.getElementById("updateLatestVer"),
    updateMetaText: document.getElementById("updateMetaText"),
    updateNotesText: document.getElementById("updateNotesText"),
    updateProgressBox: document.getElementById("updateProgressBox"),
    updateProgressFill: document.getElementById("updateProgressFill"),
    updateProgressStage: document.getElementById("updateProgressStage"),
    updateProgressStats: document.getElementById("updateProgressStats"),
    updateLaterBtn: document.getElementById("updateLaterBtn"),
    updateCancelBtn: document.getElementById("updateCancelBtn"),
    updateConfirmBtn: document.getElementById("updateConfirmBtn"),
    toastContainer: document.getElementById("toastContainer"),
  };

  // ==================== ヘルパー・描画・IPC 関数 ====================

  /**
   * localStorage から保存済みのログ表示設定を読み込む。
   * @returns {{ logFilter: string, autoScroll: boolean }} 復元された表示設定
   */
  function loadViewPrefs() {
    try {
      const raw = window.localStorage.getItem(VIEW_PREFS_STORAGE_KEY);
      if (!raw) {
        return { logFilter: "ALL", autoScroll: true };
      }
      const parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== "object") {
        return { logFilter: "ALL", autoScroll: true };
      }
      const filter =
        typeof parsed.logFilter === "string" && VALID_LOG_FILTERS.has(parsed.logFilter)
          ? parsed.logFilter
          : "ALL";
      return {
        logFilter: filter,
        autoScroll: typeof parsed.autoScroll === "boolean" ? parsed.autoScroll : true,
      };
    } catch (_) {
      return { logFilter: "ALL", autoScroll: true };
    }
  }

  /**
   * 現在のログフィルターと自動スクロール設定を localStorage へ保存する。
   */
  function saveViewPrefs() {
    try {
      window.localStorage.setItem(
        VIEW_PREFS_STORAGE_KEY,
        JSON.stringify({
          logFilter: state.logFilter,
          autoScroll: Boolean(els.autoScrollToggle && els.autoScrollToggle.checked),
        })
      );
    } catch (_) {
      // ストレージ容量超過やアクセス制限時は無視する
    }
  }

  /**
   * Tauri IPC コマンドブリッジが利用可能かを判定する。
   * @returns {boolean} Tauri 環境で実行中の場合 true
   */
  function hasTauri() {
    return Boolean(window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke);
  }

  /**
   * Tauri イベント購読ブリッジが利用可能かを判定する。
   * @returns {boolean} Tauri イベント API が利用可能な場合 true
   */
  function hasTauriEvent() {
    return Boolean(window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen);
  }

  /**
   * Tauri バックエンドコマンドを呼び出す。
   * @param {string} name コマンド名
   * @param {Record<string, unknown>} [args] 引数オブジェクト
   * @returns {Promise<any>} コマンド実行結果
   */
  async function invokeCmd(name, args) {
    if (!hasTauri()) {
      throw new Error("Tauri バックエンドに接続できません (ブラウザ単体プレビュー中)");
    }
    return window.__TAURI__.core.invoke(name, args || {});
  }

  /**
   * Tauri バックエンドイベントを安全に購読する。
   * @param {string} eventName イベント名
   * @param {(event: { payload?: any }) => void} handler 受信ハンドラー
   * @returns {Promise<(() => void) | null>} 購読解除関数（未接続時は null）
   */
  async function listenEvent(eventName, handler) {
    if (!hasTauriEvent()) {
      return null;
    }
    return window.__TAURI__.event.listen(eventName, handler);
  }

  /**
   * 画面右下へトースト通知を表示し、一定時間後にアニメーション付きで消去する。
   * @param {string} message 通知メッセージ
   * @param {"success" | "warn" | "error"} [variant] 通知スタイル種別
   */
  function showToast(message, variant) {
    if (!els.toastContainer) {
      return;
    }
    const toast = document.createElement("div");
    toast.className = "toast " + (variant || "success");
    toast.setAttribute("role", "alert");

    const msg = document.createElement("div");
    msg.className = "toast-message";
    msg.textContent = message;

    let autoTimer = null;

    /**
     * トースト DOM が接続中の場合のみ安全に削除する。
     */
    function removeSafely() {
      if (toast.isConnected) {
        toast.remove();
      }
    }

    /**
     * トースト要素を二重終了を防ぎつつ安全に閉じる。
     */
    function dismissToast() {
      if (!toast.isConnected || toast.dataset.closing === "1") {
        return;
      }
      toast.dataset.closing = "1";
      if (autoTimer !== null) {
        window.clearTimeout(autoTimer);
        autoTimer = null;
      }
      const reducedMotion =
        window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      if (reducedMotion) {
        toast.remove();
        return;
      }
      toast.addEventListener("animationend", removeSafely, { once: true });
      toast.classList.add("is-leaving");
      window.setTimeout(removeSafely, TOAST_LEAVE_FALLBACK_MS);
    }

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "toast-close";
    closeBtn.setAttribute("aria-label", "閉じる");
    closeBtn.textContent = "×";
    closeBtn.addEventListener("click", dismissToast);

    toast.appendChild(msg);
    toast.appendChild(closeBtn);
    els.toastContainer.appendChild(toast);

    autoTimer = window.setTimeout(dismissToast, TOAST_AUTO_DISMISS_MS);
  }

  /**
   * 数値を指定桁数のゼロ埋め文字列へ整形する。
   * @param {number} n 対象数値
   * @param {number} [width] 桁数（既定 2）
   * @returns {string} ゼロ埋め済み文字列
   */
  function padZero(n, width) {
    return String(n).padStart(width || 2, "0");
  }

  /**
   * 現在時刻を `HH:MM:SS.mmm` 形式で整形する。
   * @returns {string} 整形済みタイムスタンプ文字列
   */
  function formatNow() {
    const d = new Date();
    return (
      padZero(d.getHours()) +
      ":" +
      padZero(d.getMinutes()) +
      ":" +
      padZero(d.getSeconds()) +
      "." +
      padZero(d.getMilliseconds(), 3)
    );
  }

  /**
   * ログ項目が指定フィルター条件に一致するかを判定する。
   * @param {{ level: string, category: string }} item 正規化済みログ項目
   * @param {string} filter フィルター種別
   * @returns {boolean} 表示対象であれば true
   */
  function matchesLogFilter(item, filter) {
    if (filter === "ALL") {
      return true;
    }
    if (filter === "ERR") {
      return item.level === "ERR" || item.level === "WARN";
    }
    return item.category === filter;
  }

  /**
   * 単一ログ項目に対応する DOM 行要素を生成する。
   * @param {{ timestamp: string, level: string, category: string, source: string, message: string }} item 正規化済みログ項目
   * @returns {HTMLDivElement} ログ行 DOM 要素
   */
  function createLogLineElement(item) {
    const line = document.createElement("div");
    const lvlLower = item.level.toLowerCase();
    line.className = "log-line level-" + lvlLower;

    const timeEl = document.createElement("span");
    timeEl.className = "log-time";
    timeEl.textContent = "[" + item.timestamp + "]";

    const tagEl = document.createElement("span");
    tagEl.className = "log-tag log-tag-" + lvlLower;
    tagEl.textContent = item.level;

    const catEl = document.createElement("span");
    catEl.className = "log-cat";
    catEl.textContent = "[" + item.category + "]";

    const srcEl = document.createElement("span");
    srcEl.className = "log-src";
    srcEl.textContent = item.source + ":";

    const msgEl = document.createElement("span");
    msgEl.className = "log-msg";
    msgEl.textContent = item.message;

    line.appendChild(timeEl);
    line.appendChild(tagEl);
    line.appendChild(catEl);
    line.appendChild(srcEl);
    line.appendChild(msgEl);
    return line;
  }

  /**
   * 新規ログ 1 件を O(1) でログ領域へ差分追記し、上限超過時の最古行削除も同期する。
   * @param {{ timestamp: string, level: string, category: string, source: string, message: string }} entry 追加ログ項目
   * @param {{ timestamp: string, level: string, category: string, source: string, message: string } | null} evicted 上限超過で押し出された最古ログ項目
   */
  function appendLogEntryToFeed(entry, evicted) {
    if (!els.logFeed) {
      return;
    }
    const filter = state.logFilter;
    const evictedVisible = Boolean(evicted && matchesLogFilter(evicted, filter));
    const addedVisible = matchesLogFilter(entry, filter);

    if (evictedVisible) {
      const firstLine = els.logFeed.firstElementChild;
      if (firstLine && firstLine.classList.contains("log-line")) {
        els.logFeed.removeChild(firstLine);
      }
      state.visibleLogCount = Math.max(0, state.visibleLogCount - 1);
    }

    if (addedVisible) {
      const firstChild = els.logFeed.firstElementChild;
      if (firstChild && firstChild.classList.contains("log-empty")) {
        els.logFeed.textContent = "";
      }
      els.logFeed.appendChild(createLogLineElement(entry));
      state.visibleLogCount += 1;
    }

    if (state.visibleLogCount === 0) {
      const emptyText =
        state.logs.length === 0 ? "ログ待機中..." : "該当するログはありません。";
      const firstChild = els.logFeed.firstElementChild;
      if (firstChild && firstChild.classList.contains("log-empty")) {
        if (firstChild.textContent !== emptyText) {
          firstChild.textContent = emptyText;
        }
      } else {
        els.logFeed.textContent = "";
        const empty = document.createElement("div");
        empty.className = "log-empty";
        empty.textContent = emptyText;
        els.logFeed.appendChild(empty);
      }
    }

    if (els.logCountPill) {
      els.logCountPill.textContent = state.visibleLogCount + "件";
    }
    if (addedVisible && els.autoScrollToggle && els.autoScrollToggle.checked) {
      els.logFeed.scrollTop = els.logFeed.scrollHeight;
    }
  }

  /**
   * ログ項目を正規化してリングバッファへ追加し、実行ログ表示へ差分反映する。
   * @param {{ timestamp?: string, level?: string, category?: string, source?: string, message?: string } | null | undefined} entry ログ項目
   */
  function pushLog(entry) {
    if (!entry) {
      return;
    }
    const normalized = {
      timestamp: entry.timestamp || formatNow(),
      level: String(entry.level || "INFO").toUpperCase(),
      category: String(entry.category || "SYS").toUpperCase(),
      source: entry.source || "launcher",
      message: entry.message || "",
    };
    let evicted = null;
    state.logs.push(normalized);
    if (state.logs.length > MAX_LOG_ENTRIES) {
      evicted = state.logs.shift() || null;
    }
    appendLogEntryToFeed(normalized, evicted);
  }

  /**
   * `state.config.builtin` が未初期化の場合に既定値で補完して返す。
   * @returns {{ eosFix: boolean, clientConsole: boolean, voiceChat: boolean }} 内蔵パッチ設定
   */
  function ensureBuiltinConfig() {
    if (!state.config.builtin || typeof state.config.builtin !== "object") {
      state.config.builtin = { eosFix: true, clientConsole: true, voiceChat: false };
    }
    if (typeof state.config.builtin.eosFix !== "boolean") {
      state.config.builtin.eosFix = true;
    }
    if (typeof state.config.builtin.clientConsole !== "boolean") {
      state.config.builtin.clientConsole = true;
    }
    if (typeof state.config.builtin.voiceChat !== "boolean") {
      state.config.builtin.voiceChat = false;
    }
    return state.config.builtin;
  }

  /**
   * 現在有効化されている内蔵 DLL の合計件数を返す。
   * @returns {number} 有効件数 (0〜3)
   */
  function countEnabledBuiltins() {
    const b = ensureBuiltinConfig();
    let count = 0;
    if (b.eosFix) {
      count += 1;
    }
    if (b.clientConsole) {
      count += 1;
    }
    if (b.voiceChat) {
      count += 1;
    }
    return count;
  }

  /**
   * 実行ファイルパス入力欄と存在確認バッジを描画する。
   */
  function renderExeSection() {
    if (els.exePathInput && document.activeElement !== els.exePathInput) {
      els.exePathInput.value = state.config.exePath || "";
    }
    if (els.exeStatusPill) {
      const ok = Boolean(state.statuses.exeExists);
      els.exeStatusPill.textContent = ok ? "OK" : "未検出";
      els.exeStatusPill.className = "status-pill " + (ok ? "pill-ok" : "pill-missing");
    }
  }

  /**
   * 内蔵パッチ選択カードの ON/OFF 表示状態を更新する。
   * @param {HTMLElement | null} btn 対象カードボタン
   * @param {string} id 状態ピル識別子
   * @param {boolean} active 有効状態
   */
  function updateBuiltinTile(btn, id, active) {
    if (!btn) {
      return;
    }
    btn.classList.toggle("is-active", active);
    btn.setAttribute("aria-pressed", active ? "true" : "false");
    const pill = btn.querySelector('[data-state-pill="' + id + '"]');
    if (pill) {
      pill.textContent = active ? "ON" : "OFF";
    }
  }

  /**
   * 内蔵パッチ選択セクション全体と有効件数バッジを描画する。
   */
  function renderBuiltinSection() {
    const b = ensureBuiltinConfig();
    const eosFixActive = Boolean(b.eosFix);
    const consoleActive = Boolean(b.clientConsole);
    const voiceActive = Boolean(b.voiceChat);

    updateBuiltinTile(els.builtinEosFixBtn, "eos_fix", eosFixActive);
    updateBuiltinTile(els.builtinConsoleBtn, "client_console", consoleActive);
    updateBuiltinTile(els.builtinVoiceBtn, "voice_chat", voiceActive);

    const enabledCount = countEnabledBuiltins();
    if (els.builtinCountPill) {
      els.builtinCountPill.textContent = "有効 " + enabledCount + " / 3";
    }
    if (els.tabLaunchBadge) {
      els.tabLaunchBadge.textContent = "パッチ/Mods 3";
    }
  }

  /**
   * 現在の内蔵 DLL 有効数に対応する起動モード表示ラベルを生成する。
   * @returns {string} 起動モードラベル
   */
  function computeLaunchModeLabel() {
    const builtinEnabled = countEnabledBuiltins();
    if (builtinEnabled === 0) {
      return "通常起動 (内蔵MOD無効)";
    }
    return "内蔵DLL (" + builtinEnabled + "件 / Frida未使用)";
  }

  /**
   * ヘッダーステータス、プロセス詳細、起動・強制終了ボタンの状態を描画する。
   */
  function renderProcessStatus() {
    if (els.launchModeBadge) {
      els.launchModeBadge.textContent = computeLaunchModeLabel();
    }

    const p = state.process || {};
    const st = p.status || "idle";
    if (els.headerStatusBadge) {
      els.headerStatusBadge.className = "badge badge-status status-" + st;
    }

    if (st === "injecting") {
      if (els.headerStatusBadge) {
        els.headerStatusBadge.textContent = "起動中...";
      }
      if (els.processDetailText) {
        els.processDetailText.textContent = "内蔵DLL展開・OEP注入中...";
      }
      if (els.launchBtn) {
        els.launchBtn.classList.add("is-sending");
        els.launchBtn.disabled = true;
      }
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動";
      }
      if (els.terminateBtn) {
        els.terminateBtn.disabled = true;
      }
    } else if (st === "running") {
      const pidLabel = p.pid ? "PID: " + p.pid : "稼働中";
      if (els.headerStatusBadge) {
        els.headerStatusBadge.textContent = "起動中 (" + pidLabel + ")";
      }
      if (els.processDetailText) {
        els.processDetailText.textContent = "起動中 (" + pidLabel + ") — 多重起動ロック";
      }
      if (els.launchBtn) {
        els.launchBtn.classList.remove("is-sending");
        els.launchBtn.disabled = true;
      }
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動中";
      }
      if (els.terminateBtn) {
        els.terminateBtn.disabled = false;
      }
    } else if (st === "exited") {
      const codeStr =
        p.exitCode !== null && p.exitCode !== undefined ? "CODE: " + p.exitCode : "終了";
      if (els.headerStatusBadge) {
        els.headerStatusBadge.textContent = "終了 (" + codeStr + ")";
      }
      if (els.processDetailText) {
        els.processDetailText.textContent =
          "終了 (" + (p.pid ? "PID: " + p.pid + " / " : "") + codeStr + ")";
      }
      if (els.launchBtn) {
        els.launchBtn.classList.remove("is-sending");
        els.launchBtn.disabled = Boolean(state.isLaunching);
      }
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動";
      }
      if (els.terminateBtn) {
        els.terminateBtn.disabled = true;
      }
    } else {
      if (els.headerStatusBadge) {
        els.headerStatusBadge.textContent = "待機中";
      }
      if (els.processDetailText) {
        els.processDetailText.textContent = "待機中";
      }
      if (els.launchBtn) {
        els.launchBtn.classList.remove("is-sending");
        els.launchBtn.disabled = Boolean(state.isLaunching);
      }
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動";
      }
      if (els.terminateBtn) {
        els.terminateBtn.disabled = true;
      }
    }
  }

  /**
   * 選択中のフィルター条件でログ一覧を絞り込み、実行ログ領域全体を再描画する。
   */
  function renderLogs() {
    if (!els.logFeed) {
      return;
    }
    const filter = state.logFilter;
    const filtered = state.logs.filter(function (item) {
      return matchesLogFilter(item, filter);
    });

    state.visibleLogCount = filtered.length;
    if (els.logCountPill) {
      els.logCountPill.textContent = filtered.length + "件";
    }
    els.logFeed.textContent = "";

    if (filtered.length === 0) {
      const empty = document.createElement("div");
      empty.className = "log-empty";
      empty.textContent =
        state.logs.length === 0 ? "ログ待機中..." : "該当するログはありません。";
      els.logFeed.appendChild(empty);
      return;
    }

    const frag = document.createDocumentFragment();
    for (let i = 0; i < filtered.length; i++) {
      frag.appendChild(createLogLineElement(filtered[i]));
    }

    els.logFeed.appendChild(frag);
    if (els.autoScrollToggle && els.autoScrollToggle.checked) {
      els.logFeed.scrollTop = els.logFeed.scrollHeight;
    }
  }

  /**
   * バイト数を人間が読みやすい単位 (B / KB / MB / GB) へ整形する。
   * @param {number | null | undefined} bytes バイト数
   * @returns {string} 整形済みサイズ文字列
   */
  function formatBytes(bytes) {
    if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes < 0) {
      return "—";
    }
    if (bytes >= 1024 * 1024 * 1024) {
      return (bytes / (1024 * 1024 * 1024)).toFixed(2) + " GB";
    }
    if (bytes >= 1024 * 1024) {
      return (bytes / (1024 * 1024)).toFixed(2) + " MB";
    }
    if (bytes >= 1024) {
      return (bytes / 1024).toFixed(1) + " KB";
    }
    return bytes + " B";
  }

  /**
   * ダウンロード速度 (バイト/秒) を読みやすい単位文字列へ整形する。
   * @param {number | null | undefined} bps 秒間バイト数
   * @returns {string} 速度文字列
   */
  function formatSpeed(bps) {
    if (typeof bps !== "number" || !Number.isFinite(bps) || bps <= 0) {
      return "";
    }
    return formatBytes(bps) + "/s";
  }

  /**
   * 128 桁 SHA-512 ハッシュを先頭・末尾の短縮プレビューへ整形する。
   * @param {string | null | undefined} hash SHA-512 文字列
   * @returns {string} 短縮ハッシュ
   */
  function formatShortSha512(hash) {
    if (typeof hash !== "string" || hash.length <= 20) {
      return hash || "—";
    }
    return hash.slice(0, 12) + "..." + hash.slice(-8);
  }

  /**
   * PAK MOD の状態コードに対応する日本語バッジ文言を返す。
   * @param {string} status 状態コード
   * @returns {string} バッジ表示文字列
   */
  function pakStatusLabel(status) {
    if (status && Object.prototype.hasOwnProperty.call(PAK_STATUS_LABELS, status)) {
      return PAK_STATUS_LABELS[status];
    }
    return status || "不明";
  }

  /**
   * 画面上部のタブを切り替える。
   * @param {"launch" | "pak_mods"} tabId 表示対象タブ識別子
   */
  function switchTab(tabId) {
    state.activeTab = tabId;
    const wraps = els.navTabWraps;
    for (let i = 0; i < wraps.length; i++) {
      const wrap = wraps[i];
      const active = wrap.getAttribute("data-tab-wrap") === tabId;
      wrap.classList.toggle("is-active", active);
      const btn = wrap.querySelector(".nav-tab");
      if (btn) {
        btn.setAttribute("aria-selected", active ? "true" : "false");
      }
    }
    const panels = els.tabPanels;
    for (let j = 0; j < panels.length; j++) {
      const panel = panels[j];
      panel.classList.toggle("is-active", panel.id === "tab-" + tabId);
    }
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
    if (!el) {
      return;
    }
    delete el.dataset.dotsLabel;
    delete el.dataset.dotsSize;
    if (el.textContent !== text || el.querySelector(".pak-loading-dots")) {
      el.textContent = text;
    }
  }

  /**
   * 指定要素へテキストと 3 ドットローディングアニメーションを冪等に描画する。
   * 同一ラベル・同一サイズのアニメーションが既に動作中の場合は DOM を再構築しない。
   * @param {HTMLElement | null} el 描画先要素
   * @param {string} labelText 表示ラベル
   * @param {"is-sm" | "is-lg" | ""} sizeClass ドットサイズ修飾クラス
   */
  function setLabelWithDots(el, labelText, sizeClass) {
    if (!el) {
      return;
    }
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
   * ダウンロード進捗ペイロードの統計文字列（％・転送量・速度）を整形する。
   * @param {{ percent?: number | null, downloadedBytes?: number, totalBytes?: number | null, speedBps?: number } | null | undefined} progress 進捗情報
   * @returns {string} 整形済み統計文字列
   */
  function formatProgressStatsText(progress) {
    if (!progress) {
      return "";
    }
    const statsParts = [];
    if (typeof progress.percent === "number") {
      statsParts.push(progress.percent + "%");
    }
    if (typeof progress.downloadedBytes === "number" && progress.downloadedBytes > 0) {
      if (typeof progress.totalBytes === "number" && progress.totalBytes > 0) {
        statsParts.push(
          formatBytes(progress.downloadedBytes) + " / " + formatBytes(progress.totalBytes)
        );
      } else {
        statsParts.push(formatBytes(progress.downloadedBytes));
      }
    }
    const spd = formatSpeed(progress.speedBps);
    if (spd) {
      statsParts.push(spd);
    }
    return statsParts.join(" ・ ");
  }

  /**
   * MOD 管理タブのバッジおよびヘッダー集計表示を更新する。
   */
  function renderPakTabBadge() {
    const overview = state.pakMods || { mods: [], attentionCount: 0 };
    const mods = Array.isArray(overview.mods) ? overview.mods : [];
    let verifiedCount = 0;
    for (let k = 0; k < mods.length; k++) {
      if (mods[k].status === "verified") {
        verifiedCount += 1;
      }
    }
    const attentionCount = Number(overview.attentionCount || 0);

    let activeProgress = null;
    const progKeys = Object.keys(state.pakProgress);
    for (let i = 0; i < progKeys.length; i++) {
      const ev = state.pakProgress[progKeys[i]];
      if (ev && !TERMINAL_PAK_STAGES.has(ev.stage)) {
        activeProgress = ev;
        break;
      }
    }

    if (els.tabPakModsBadge) {
      els.tabPakModsBadge.classList.remove("is-attention", "is-downloading", "is-verifying");
      if (activeProgress) {
        const pctLabel =
          typeof activeProgress.percent === "number" ? activeProgress.percent + "%" : "...";
        setPlainText(els.tabPakModsBadge, "DL中 " + pctLabel);
        els.tabPakModsBadge.classList.add("is-downloading");
      } else if (state.isVerifyingPaks) {
        els.tabPakModsBadge.classList.add("is-verifying");
        setLabelWithDots(els.tabPakModsBadge, "検証中", "is-sm");
      } else if (attentionCount > 0) {
        setPlainText(els.tabPakModsBadge, "要確認 " + attentionCount + "件");
        els.tabPakModsBadge.classList.add("is-attention");
      } else {
        setPlainText(els.tabPakModsBadge, "導入 " + verifiedCount + " / " + mods.length);
      }
    }

    if (els.pakSummaryPill) {
      els.pakSummaryPill.classList.remove("is-verifying");
      if (state.isVerifyingPaks) {
        els.pakSummaryPill.classList.add("is-verifying");
        setLabelWithDots(els.pakSummaryPill, "検証中", "is-sm");
      } else if (attentionCount > 0) {
        setPlainText(els.pakSummaryPill, "要確認 " + attentionCount + "件");
      } else {
        setPlainText(els.pakSummaryPill, "検証済み " + verifiedCount + " / " + mods.length);
      }
    }

    if (els.reverifyAllPaksBtn) {
      els.reverifyAllPaksBtn.disabled = Boolean(state.isVerifyingPaks);
      if (state.isVerifyingPaks) {
        setLabelWithDots(els.reverifyAllPaksBtn, "検証中", "is-sm");
      } else {
        setPlainText(els.reverifyAllPaksBtn, "すべて再検証");
      }
    }
  }

  /**
   * プレビュー画像未アップロード時・読込待機中に表示するモックプレビュー要素を生成する。
   * @param {{ name: string, imageFilename?: string, pakFilename: string }} mod MOD 状態項目
   * @returns {HTMLDivElement} モックプレビュー DOM
   */
  function createPakMockPreview(mod) {
    const mock = document.createElement("div");
    mock.className = "pak-thumb-mock";

    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 48 48");
    svg.setAttribute("class", "pak-thumb-mock-svg");
    svg.setAttribute("aria-hidden", "true");

    const outerPoly = document.createElementNS(SVG_NS, "polygon");
    outerPoly.setAttribute("points", "24,4 42,14 42,34 24,44 6,34 6,14");
    outerPoly.setAttribute("fill", "rgba(11, 11, 16, 0.72)");
    outerPoly.setAttribute("stroke", "#00e5ff");
    outerPoly.setAttribute("stroke-width", "2.6");
    svg.appendChild(outerPoly);

    const innerTop = document.createElementNS(SVG_NS, "polyline");
    innerTop.setAttribute("points", "6,14 24,24 42,14");
    innerTop.setAttribute("fill", "none");
    innerTop.setAttribute("stroke", "#ff2a85");
    innerTop.setAttribute("stroke-width", "2.4");
    svg.appendChild(innerTop);

    const innerAxis = document.createElementNS(SVG_NS, "line");
    innerAxis.setAttribute("x1", "24");
    innerAxis.setAttribute("y1", "24");
    innerAxis.setAttribute("x2", "24");
    innerAxis.setAttribute("y2", "44");
    innerAxis.setAttribute("stroke", "#ffe600");
    innerAxis.setAttribute("stroke-width", "2.4");
    svg.appendChild(innerAxis);

    const label = document.createElement("span");
    label.className = "pak-thumb-mock-label";
    label.textContent = "R2 IMAGE";

    const caption = document.createElement("span");
    caption.className = "pak-thumb-mock-file";
    const fileLabel = mod.imageFilename || mod.pakFilename;
    caption.textContent = fileLabel;
    caption.title = fileLabel;

    mock.appendChild(svg);
    mock.appendChild(label);
    mock.appendChild(caption);
    return mock;
  }

  /**
   * 読込済みの MOD プレビュー画像を拡大モーダルで表示する。
   * @param {{ name: string, imageFilename?: string }} mod 対象 MOD
   * @param {string} src 表示する画像 URL
   */
  function openPakImageModal(mod, src) {
    if (!els.pakImageModalBackdrop || !els.pakImageModalImg) {
      return;
    }
    if (els.pakImageModalTitle) {
      els.pakImageModalTitle.textContent = mod.name || "MOD プレビュー";
    }
    els.pakImageModalImg.src = src;
    els.pakImageModalImg.alt = (mod.name || "MOD") + " プレビュー画像";
    if (els.pakImageModalCaption) {
      els.pakImageModalCaption.textContent = mod.imageFilename || src;
    }
    els.pakImageModalBackdrop.classList.add("is-open");
    els.pakImageModalBackdrop.setAttribute("aria-hidden", "false");
    if (els.pakImageCloseBtn) {
      els.pakImageCloseBtn.focus();
    }
  }

  /**
   * MOD プレビュー拡大モーダルを閉じる。
   */
  function closePakImageModal() {
    if (els.pakImageModalBackdrop) {
      els.pakImageModalBackdrop.classList.remove("is-open");
      els.pakImageModalBackdrop.setAttribute("aria-hidden", "true");
    }
  }

  /**
   * 対象 PAK MOD のキャッシュバスト済みプレビュー画像 URL を解決する。
   * @param {{ id: string, imageUrl?: string | null }} mod MOD 状態項目
   * @returns {string} 有効な画像 URL（未設定時は空文字）
   */
  function resolvePakEffectiveImageUrl(mod) {
    const baseUrl = typeof mod.imageUrl === "string" ? mod.imageUrl.trim() : "";
    if (!baseUrl) {
      return "";
    }
    const bust =
      (state.pakImageCacheBust || 0) + (state.pakImageBustById[mod.id] || 0);
    return bust > 0
      ? baseUrl + (baseUrl.indexOf("?") >= 0 ? "&" : "?") + "v=" + bust
      : baseUrl;
  }

  /**
   * R2 上の同名プレビュー画像とモックフォールバックを統合したメディア枠を生成する。
   * @param {{ id: string, name: string, pakFilename: string, imageFilename?: string, imageUrl?: string | null }} mod MOD 状態項目
   * @returns {HTMLDivElement} メディアサムネイル DOM
   */
  function createPakMediaSlot(mod) {
    const effectiveUrl = resolvePakEffectiveImageUrl(mod);
    const media = document.createElement("div");
    media.className = "pak-card-media";
    media.setAttribute("data-role", "pak-card-media");
    media.setAttribute("data-image-url", effectiveUrl);
    media.appendChild(createPakMockPreview(mod));

    const zoomHint = document.createElement("span");
    zoomHint.className = "pak-thumb-zoom-hint";
    zoomHint.textContent = "拡大";
    zoomHint.setAttribute("aria-hidden", "true");
    media.appendChild(zoomHint);

    if (!effectiveUrl) {
      return media;
    }

    const cachedState = state.pakImageState[effectiveUrl];
    if (cachedState === "error") {
      return media;
    }

    const img = document.createElement("img");
    img.className = "pak-card-thumb";
    img.alt = mod.name + " プレビュー";
    img.decoding = "async";
    img.loading = "eager";
    img.draggable = false;

    const loader = document.createElement("div");
    loader.className = "pak-thumb-loader";
    loader.setAttribute("aria-hidden", "true");
    const loaderBadge = document.createElement("span");
    loaderBadge.className = "pak-thumb-loader-badge";
    setLabelWithDots(loaderBadge, "読込中", "is-sm");
    loader.appendChild(loaderBadge);
    media.appendChild(loader);

    if (cachedState === "loaded") {
      media.classList.add("is-loaded");
    } else {
      state.pakImageState[effectiveUrl] = "loading";
      media.classList.add("is-loading");
    }

    img.addEventListener("load", function () {
      state.pakImageState[effectiveUrl] = "loaded";
      media.classList.remove("is-loading");
      media.classList.add("is-loaded");
    });

    img.addEventListener("error", function () {
      state.pakImageState[effectiveUrl] = "error";
      media.classList.remove("is-loading");
      media.classList.remove("is-loaded");
      if (img.parentNode === media) {
        media.removeChild(img);
      }
    });

    media.addEventListener("click", function () {
      if (media.classList.contains("is-loaded")) {
        openPakImageModal(mod, effectiveUrl);
      }
    });

    img.src = effectiveUrl;
    media.appendChild(img);
    if (img.complete && img.naturalWidth > 0) {
      state.pakImageState[effectiveUrl] = "loaded";
      media.classList.remove("is-loading");
      media.classList.add("is-loaded");
    }
    return media;
  }

  /**
   * 表示中の PAK MOD 一覧から指定 `modId` に対応するカード要素を O(1) キャッシュ優先で検索する。
   * @param {string} modId MOD 識別子
   * @returns {HTMLElement | null} 一致するカード要素
   */
  function findPakModCard(modId) {
    if (!els.pakModList || !modId) {
      return null;
    }
    const cached = state.pakCardById.get(modId);
    if (cached && cached.parentNode === els.pakModList) {
      return cached;
    }
    const children = els.pakModList.children;
    for (let i = 0; i < children.length; i++) {
      if (children[i].getAttribute("data-mod-id") === modId) {
        state.pakCardById.set(modId, children[i]);
        return children[i];
      }
    }
    return null;
  }

  /**
   * 単一 PAK MOD カードのステータス・進捗バー・操作ボタンをインプレース同期する。
   * 既存のサムネイル DOM は画像 URL が変化しない限り維持し、他カードやアニメーションへの干渉を防ぐ。
   * @param {HTMLElement} card 更新対象のカード要素
   * @param {Record<string, any>} mod MOD 状態項目
   * @param {Record<string, any>} overview PAK MOD 全体概要
   */
  function syncPakModCard(card, mod, overview) {
    const progress = state.pakProgress[mod.id] || null;
    const isDownloading = Boolean(
      state.pakBusy[mod.id] || (progress && !TERMINAL_PAK_STAGES.has(progress.stage))
    );
    const isVerifying = Boolean(state.isVerifyingPaks || state.pakVerifyingById[mod.id]);
    const effectiveStatusClass = isDownloading ? "downloading" : mod.status;

    card.className = "pak-mod-card status-" + effectiveStatusClass;
    card.setAttribute("data-mod-id", mod.id);
    card.setAttribute("data-downloading", isDownloading ? "1" : "0");
    card.setAttribute("data-verifying", isVerifying ? "1" : "0");

    const body = card.querySelector('[data-role="pak-card-body"]');
    const currentMedia = card.querySelector('[data-role="pak-card-media"]');
    const expectedUrl = resolvePakEffectiveImageUrl(mod);
    if (body && (!currentMedia || currentMedia.getAttribute("data-image-url") !== expectedUrl)) {
      const nextMedia = createPakMediaSlot(mod);
      if (currentMedia) {
        body.replaceChild(nextMedia, currentMedia);
      } else {
        body.insertBefore(nextMedia, body.firstChild);
      }
    }

    const titleEl = card.querySelector('[data-role="pak-card-title"]');
    if (titleEl) {
      titleEl.textContent = mod.name;
    }
    const fileChip = card.querySelector('[data-role="pak-file-chip"]');
    if (fileChip) {
      fileChip.textContent = mod.pakFilename;
    }
    const desc = card.querySelector('[data-role="pak-card-desc"]');
    if (desc) {
      desc.textContent = mod.description;
    }
    const hashEl = card.querySelector('[data-role="pak-hash-preview"]');
    if (hashEl) {
      hashEl.title = "期待 SHA-512: " + mod.expectedSha512;
      hashEl.textContent = "SHA-512: " + formatShortSha512(mod.expectedSha512);
    }
    const detailEl = card.querySelector('[data-role="pak-detail-text"]');
    if (detailEl) {
      detailEl.className = "pak-detail-text" + (mod.needsAttention ? " is-error" : "");
      detailEl.textContent = mod.statusDetail;
    }

    const badge = card.querySelector('[data-role="pak-status-badge"]');
    if (badge) {
      if (isDownloading) {
        badge.className = "pak-status-badge badge-downloading";
        setLabelWithDots(badge, "処理中", "is-sm");
      } else if (isVerifying) {
        badge.className = "pak-status-badge badge-verifying";
        setLabelWithDots(badge, "検証中", "is-sm");
      } else {
        badge.className = "pak-status-badge badge-" + effectiveStatusClass;
        setPlainText(badge, pakStatusLabel(mod.status));
      }
    }

    const actions = card.querySelector('[data-role="pak-card-actions"]');
    let progBox = card.querySelector('[data-role="pak-progress-box"]');
    if (progress && isDownloading) {
      if (!progBox) {
        progBox = document.createElement("div");
        progBox.className = "pak-progress-box";
        progBox.setAttribute("data-role", "pak-progress-box");

        const track = document.createElement("div");
        track.className = "pak-progress-track";
        const fillNew = document.createElement("div");
        fillNew.className = "pak-progress-fill";
        fillNew.setAttribute("data-role", "pak-progress-fill");
        track.appendChild(fillNew);

        const progMeta = document.createElement("div");
        progMeta.className = "pak-progress-meta";

        const stageNew = document.createElement("span");
        stageNew.className = "pak-progress-stage";
        stageNew.setAttribute("data-role", "pak-progress-stage");

        const statsNew = document.createElement("span");
        statsNew.className = "pak-progress-stats";
        statsNew.setAttribute("data-role", "pak-progress-stats");

        progMeta.appendChild(stageNew);
        progMeta.appendChild(statsNew);
        progBox.appendChild(track);
        progBox.appendChild(progMeta);
        if (actions) {
          card.insertBefore(progBox, actions);
        } else {
          card.appendChild(progBox);
        }
      }
      const fill = progBox.querySelector('[data-role="pak-progress-fill"]');
      const stageEl = progBox.querySelector('[data-role="pak-progress-stage"]');
      const statsEl = progBox.querySelector('[data-role="pak-progress-stats"]');
      const hasPercent = typeof progress.percent === "number";
      if (fill) {
        fill.classList.toggle("is-indeterminate", !hasPercent);
        fill.style.width = hasPercent ? Math.max(0, Math.min(100, progress.percent)) + "%" : "";
      }
      if (stageEl) {
        stageEl.textContent = progress.message || "処理中...";
      }
      if (statsEl) {
        statsEl.textContent = formatProgressStatsText(progress);
      }
    } else if (progBox && progBox.parentNode === card) {
      card.removeChild(progBox);
    }

    if (actions) {
      const actionsKey = [
        isDownloading ? "1" : "0",
        isVerifying ? "1" : "0",
        String(mod.status || ""),
        mod.installed ? "1" : "0",
        overview.gameRootValid ? "1" : "0",
        mod.downloadConfigured ? "1" : "0",
      ].join("|");
      if (actions.getAttribute("data-actions-key") !== actionsKey) {
        actions.setAttribute("data-actions-key", actionsKey);
        actions.textContent = "";

        if (isDownloading) {
          const cancelBtn = document.createElement("button");
          cancelBtn.type = "button";
          cancelBtn.className = "nb-btn nb-btn-red";
          cancelBtn.textContent = "キャンセル";
          cancelBtn.addEventListener("click", function () {
            cancelPakModDownload(mod.id);
          });
          actions.appendChild(cancelBtn);
        } else {
          if (mod.status === "sig_mismatch") {
            const repairBtn = document.createElement("button");
            repairBtn.type = "button";
            repairBtn.className = "nb-btn nb-btn-yellow";
            repairBtn.textContent = "署名修復";
            repairBtn.disabled = !overview.gameRootValid || isVerifying;
            repairBtn.addEventListener("click", function () {
              repairPakModSig(mod.id);
            });
            actions.appendChild(repairBtn);
          }

          const dlBtn = document.createElement("button");
          dlBtn.type = "button";
          dlBtn.className =
            mod.status === "hash_mismatch" ? "nb-btn nb-btn-yellow" : "nb-btn nb-btn-blue";
          if (mod.status === "verified") {
            dlBtn.textContent = "再ダウンロード";
          } else if (mod.status === "hash_mismatch") {
            dlBtn.textContent = "更新・再ダウンロード";
          } else {
            dlBtn.textContent = "ダウンロード";
          }
          dlBtn.disabled = !overview.gameRootValid || !mod.downloadConfigured || isVerifying;
          if (!mod.downloadConfigured) {
            dlBtn.title = "R2 配布エンドポイントが未設定です";
          } else if (!overview.gameRootValid) {
            dlBtn.title = "ゲーム実行ファイルパスを先に設定してください";
          }
          dlBtn.addEventListener("click", function () {
            startPakModDownload(mod.id);
          });
          actions.appendChild(dlBtn);

          const reverifyBtn = document.createElement("button");
          reverifyBtn.type = "button";
          reverifyBtn.className = "nb-btn nb-btn-cyan";
          reverifyBtn.disabled = isVerifying;
          if (isVerifying) {
            setLabelWithDots(reverifyBtn, "検証中", "is-sm");
          } else {
            reverifyBtn.textContent = "再検証";
          }
          reverifyBtn.addEventListener("click", function () {
            reverifySinglePakMod(mod.id);
          });
          actions.appendChild(reverifyBtn);

          if (mod.installed) {
            const delBtn = document.createElement("button");
            delBtn.type = "button";
            delBtn.className = "nb-btn nb-btn-red";
            delBtn.textContent = "削除";
            delBtn.disabled = isVerifying;
            delBtn.addEventListener("click", function () {
              openPakDeleteModal(mod);
            });
            actions.appendChild(delBtn);
          }
        }
      }
    }
  }

  /**
   * 新規の PAK MOD カード DOM 骨格を生成し、初期状態を同期する。
   * @param {Record<string, any>} mod MOD 状態項目
   * @param {Record<string, any>} overview PAK MOD 全体概要
   * @returns {HTMLElement} 生成されたカード要素
   */
  function createPakModCard(mod, overview) {
    const card = document.createElement("article");
    card.className = "pak-mod-card";
    card.setAttribute("data-mod-id", mod.id);

    const stripe = document.createElement("div");
    stripe.className = "pak-card-stripe";
    stripe.setAttribute("aria-hidden", "true");
    card.appendChild(stripe);

    const body = document.createElement("div");
    body.className = "pak-card-body";
    body.setAttribute("data-role", "pak-card-body");

    body.appendChild(createPakMediaSlot(mod));

    const mainCol = document.createElement("div");
    mainCol.className = "pak-card-main";

    const header = document.createElement("div");
    header.className = "pak-card-header";

    const titleGroup = document.createElement("div");
    titleGroup.className = "pak-card-title-group";

    const titleEl = document.createElement("h3");
    titleEl.className = "pak-card-title";
    titleEl.setAttribute("data-role", "pak-card-title");

    const fileChip = document.createElement("span");
    fileChip.className = "pak-file-chip";
    fileChip.setAttribute("data-role", "pak-file-chip");

    titleGroup.appendChild(titleEl);
    titleGroup.appendChild(fileChip);

    const badge = document.createElement("span");
    badge.className = "pak-status-badge";
    badge.setAttribute("data-role", "pak-status-badge");

    header.appendChild(titleGroup);
    header.appendChild(badge);
    mainCol.appendChild(header);

    const desc = document.createElement("p");
    desc.className = "pak-card-desc";
    desc.setAttribute("data-role", "pak-card-desc");
    mainCol.appendChild(desc);

    const metaRow = document.createElement("div");
    metaRow.className = "pak-meta-row";

    const hashEl = document.createElement("span");
    hashEl.className = "pak-hash-preview";
    hashEl.setAttribute("data-role", "pak-hash-preview");

    const detailEl = document.createElement("span");
    detailEl.className = "pak-detail-text";
    detailEl.setAttribute("data-role", "pak-detail-text");

    metaRow.appendChild(hashEl);
    metaRow.appendChild(detailEl);
    mainCol.appendChild(metaRow);

    body.appendChild(mainCol);
    card.appendChild(body);

    const actions = document.createElement("div");
    actions.className = "pak-card-actions";
    actions.setAttribute("data-role", "pak-card-actions");
    card.appendChild(actions);

    syncPakModCard(card, mod, overview);
    return card;
  }

  /**
   * MOD 管理タブのディレクトリ情報および全 PAK MOD カードを描画・差分更新する。
   */
  function renderPakModsSection() {
    renderPakTabBadge();
    const overview = state.pakMods || {
      gameRootValid: false,
      baseSigValid: false,
      managedDir: null,
      attentionCount: 0,
      mods: [],
    };

    if (els.pakManagedDirText) {
      if (overview.managedDir) {
        setPlainText(els.pakManagedDirText, overview.managedDir);
      } else if (state.isVerifyingPaks && !state.pakLoaded) {
        setLabelWithDots(els.pakManagedDirText, "管理ディレクトリを確認中", "is-sm");
      } else {
        setPlainText(
          els.pakManagedDirText,
          "ゲーム実行ファイル未検出 (「起動・設定」タブでパスを指定してください)"
        );
      }
    }
    if (els.openPakFolderBtn) {
      els.openPakFolderBtn.disabled = !overview.gameRootValid;
    }

    if (!els.pakModList) {
      return;
    }

    if (state.isVerifyingPaks && !state.pakLoaded) {
      state.pakCardById.clear();
      els.pakModList.textContent = "";
      const loadingCard = document.createElement("div");
      loadingCard.className = "pak-mod-loading";

      const stripe = document.createElement("div");
      stripe.className = "pak-card-stripe";
      stripe.setAttribute("aria-hidden", "true");
      loadingCard.appendChild(stripe);

      const loadingInner = document.createElement("div");
      loadingInner.className = "pak-mod-loading-inner";

      loadingInner.appendChild(createThreeDotLoader("is-lg"));

      const loadingTitle = document.createElement("div");
      loadingTitle.className = "pak-mod-loading-title";
      loadingTitle.textContent = "PAK MOD の SHA-512 検証中";
      loadingInner.appendChild(loadingTitle);

      const loadingSub = document.createElement("div");
      loadingSub.className = "pak-mod-loading-sub";
      loadingSub.textContent =
        "~dh_tool_mods 内の PAK ファイルと公式署名をバックグラウンドで確認しています...";
      loadingInner.appendChild(loadingSub);

      loadingCard.appendChild(loadingInner);
      els.pakModList.appendChild(loadingCard);
      return;
    }

    const mods = Array.isArray(overview.mods) ? overview.mods : [];
    if (mods.length === 0) {
      state.pakCardById.clear();
      els.pakModList.textContent = "";
      const empty = document.createElement("div");
      empty.className = "pak-mod-empty";
      empty.textContent = "管理対象のクライアント PAK MOD は登録されていません。";
      els.pakModList.appendChild(empty);
      return;
    }

    const existingById = new Map();
    const toRemove = [];
    const currentChildren = els.pakModList.children;
    for (let i = 0; i < currentChildren.length; i++) {
      const child = currentChildren[i];
      const existingId = child.getAttribute("data-mod-id");
      if (existingId) {
        existingById.set(existingId, child);
      } else {
        toRemove.push(child);
      }
    }
    for (let r = 0; r < toRemove.length; r++) {
      els.pakModList.removeChild(toRemove[r]);
    }

    const keepIds = new Set();
    state.pakCardById.clear();
    for (let m = 0; m < mods.length; m++) {
      const mod = mods[m];
      keepIds.add(mod.id);
      const existing = existingById.get(mod.id);
      if (existing) {
        syncPakModCard(existing, mod, overview);
        state.pakCardById.set(mod.id, existing);
      } else {
        const created = createPakModCard(mod, overview);
        els.pakModList.appendChild(created);
        state.pakCardById.set(mod.id, created);
      }
    }

    existingById.forEach(function (staleCard, staleId) {
      if (!keepIds.has(staleId) && staleCard && staleCard.parentNode === els.pakModList) {
        els.pakModList.removeChild(staleCard);
      }
    });
  }

  /**
   * 単一の PAK MOD のみを再検証し、他カードの表示・画像・アニメーションには一切触れずに更新する。
   * @param {string} modId 再検証対象の MOD 識別子
   */
  async function reverifySinglePakMod(modId) {
    if (
      !hasTauri() ||
      !modId ||
      state.isVerifyingPaks ||
      state.pakBusy[modId] ||
      state.pakVerifyingById[modId]
    ) {
      return;
    }
    const overview = state.pakMods;
    const mods = overview && Array.isArray(overview.mods) ? overview.mods : [];
    let targetMod = null;
    for (let i = 0; i < mods.length; i++) {
      if (mods[i].id === modId) {
        targetMod = mods[i];
        break;
      }
    }
    if (!targetMod) {
      return;
    }

    const prevUrl = resolvePakEffectiveImageUrl(targetMod);
    if (prevUrl && state.pakImageState[prevUrl] === "error") {
      delete state.pakImageState[prevUrl];
      state.pakImageBustById[modId] = (state.pakImageBustById[modId] || 0) + 1;
    }

    state.pakVerifyingById[modId] = true;
    const targetCard = findPakModCard(modId);
    if (targetCard) {
      syncPakModCard(targetCard, targetMod, overview);
    }

    try {
      const updated = await invokeCmd("verify_single_pak_mod", { modId: modId });
      delete state.pakVerifyingById[modId];
      if (updated && state.pakMods && Array.isArray(state.pakMods.mods)) {
        let attentionCount = 0;
        for (let j = 0; j < state.pakMods.mods.length; j++) {
          if (state.pakMods.mods[j].id === modId) {
            state.pakMods.mods[j] = updated;
          }
          if (state.pakMods.mods[j].needsAttention) {
            attentionCount += 1;
          }
        }
        state.pakMods.attentionCount = attentionCount;
        const cardAfter = findPakModCard(modId);
        if (cardAfter) {
          syncPakModCard(cardAfter, updated, state.pakMods);
        } else {
          renderPakModsSection();
        }
        renderPakTabBadge();
        if (updated.needsAttention) {
          showToast("「" + updated.name + "」: " + pakStatusLabel(updated.status), "warn");
        } else {
          showToast("「" + updated.name + "」の SHA-512 再検証が完了しました。", "success");
        }
      }
    } catch (err) {
      delete state.pakVerifyingById[modId];
      const cardAfter = findPakModCard(modId);
      if (cardAfter && state.pakMods) {
        syncPakModCard(cardAfter, targetMod, state.pakMods);
      }
      showToast("PAK MOD 再検証エラー: " + String(err), "error");
    }
  }

  /**
   * 進行中の PAK ダウンロードカードの進捗バーと統計テキストのみをインプレース更新し、
   * バッジの 3 ドットアニメーションやサムネイル DOM の再構築・リセットを防止する。
   * @param {{ modId: string, stage: string, downloadedBytes?: number, totalBytes?: number | null, percent?: number | null, speedBps?: number, message?: string }} ev 進捗イベント
   * @returns {boolean} 既存カードのインプレース更新に成功した場合 true
   */
  function updatePakProgressInPlace(ev) {
    renderPakTabBadge();
    if (!els.pakModList || !ev || !ev.modId) {
      return false;
    }
    const card = findPakModCard(ev.modId);
    if (!card || card.getAttribute("data-downloading") !== "1") {
      return false;
    }
    const fill = card.querySelector('[data-role="pak-progress-fill"]');
    const stageEl = card.querySelector('[data-role="pak-progress-stage"]');
    const statsEl = card.querySelector('[data-role="pak-progress-stats"]');
    if (!fill || !stageEl || !statsEl) {
      return false;
    }

    const hasPercent = typeof ev.percent === "number";
    fill.classList.toggle("is-indeterminate", !hasPercent);
    if (hasPercent) {
      fill.style.width = Math.max(0, Math.min(100, ev.percent)) + "%";
    } else {
      fill.style.width = "";
    }
    stageEl.textContent = ev.message || "処理中...";
    statsEl.textContent = formatProgressStatsText(ev);
    return true;
  }

  /**
   * バックエンドから最新の PAK MOD 検証状態を取得して再描画する。
   * @param {boolean} showDoneToast 完了トーストを表示する場合 true
   */
  async function refreshPakModsStatus(showDoneToast) {
    if (!hasTauri()) {
      return;
    }
    if (showDoneToast) {
      state.pakImageState = {};
      state.pakImageCacheBust += 1;
    }
    state.pakVerifyingById = {};
    state.pakVerifySeq += 1;
    const reqSeq = state.pakVerifySeq;
    const targetExePath = state.config.exePath;
    state.isVerifyingPaks = true;
    renderPakModsSection();
    try {
      const overview = await invokeCmd("get_pak_mods_status");
      if (reqSeq !== state.pakVerifySeq) {
        return;
      }
      state.isVerifyingPaks = false;
      state.pakLoaded = true;
      state.lastVerifiedExePath = targetExePath;
      if (overview) {
        state.pakMods = overview;
        renderPakModsSection();
        if (showDoneToast) {
          if (overview.attentionCount > 0) {
            showToast(
              "再検証完了: 要確認の PAK MOD が " + overview.attentionCount + " 件あります。",
              "warn"
            );
          } else {
            showToast("PAK MOD の SHA-512 再検証が完了しました。", "success");
          }
        }
      } else {
        renderPakModsSection();
      }
    } catch (err) {
      if (reqSeq !== state.pakVerifySeq) {
        return;
      }
      state.isVerifyingPaks = false;
      renderPakModsSection();
      showToast("PAK MOD 検証エラー: " + String(err), "error");
    }
  }

  /**
   * 指定された PAK MOD の Cloudflare R2 ダウンロード・SHA-512 検証・公式署名配置を実行する。
   * @param {string} modId 対象 MOD 識別子
   */
  async function startPakModDownload(modId) {
    if (!hasTauri() || state.pakBusy[modId]) {
      return;
    }
    state.pakBusy[modId] = true;
    state.pakProgress[modId] = {
      modId: modId,
      stage: "connecting",
      downloadedBytes: 0,
      totalBytes: null,
      percent: null,
      speedBps: 0,
      message: "配布サーバーへ接続中...",
    };
    renderPakModsSection();
    try {
      const overview = await invokeCmd("download_pak_mod", { modId: modId });
      delete state.pakBusy[modId];
      delete state.pakProgress[modId];
      if (overview) {
        state.pakMods = overview;
      }
      renderPakModsSection();
      showToast("PAK MOD のダウンロードと検証が完了しました。", "success");
    } catch (err) {
      delete state.pakBusy[modId];
      delete state.pakProgress[modId];
      const msg = String(err);
      showToast(msg, msg.indexOf("キャンセル") >= 0 ? "warn" : "error");
      await refreshPakModsStatus(false);
    }
  }

  /**
   * 進行中の PAK MOD ダウンロードへキャンセルシグナルを送信する。
   * @param {string} modId 対象 MOD 識別子
   */
  async function cancelPakModDownload(modId) {
    if (!hasTauri()) {
      return;
    }
    try {
      await invokeCmd("cancel_pak_mod_download", { modId: modId });
    } catch (err) {
      showToast("キャンセル要求エラー: " + String(err), "error");
    }
  }

  /**
   * 公式署名ファイルから対象 PAK MOD の `.sig` をローカル修復する。
   * @param {string} modId 対象 MOD 識別子
   */
  async function repairPakModSig(modId) {
    if (!hasTauri() || state.pakBusy[modId]) {
      return;
    }
    state.pakBusy[modId] = true;
    renderPakModsSection();
    try {
      const overview = await invokeCmd("repair_pak_mod_sig", { modId: modId });
      delete state.pakBusy[modId];
      if (overview) {
        state.pakMods = overview;
      }
      renderPakModsSection();
      showToast("公式署名ファイルを修復しました。", "success");
    } catch (err) {
      delete state.pakBusy[modId];
      renderPakModsSection();
      showToast("署名修復エラー: " + String(err), "error");
    }
  }

  /**
   * 削除確認モーダル内のボタン状態と文言を削除処理中フラグに応じて同期する。
   */
  function syncPakDeleteModalButtons() {
    const busy = Boolean(state.isDeletingPak);
    if (els.pakDeleteCancelBtn) {
      els.pakDeleteCancelBtn.disabled = busy;
    }
    if (els.pakDeleteCloseBtn) {
      els.pakDeleteCloseBtn.disabled = busy;
    }
    if (els.pakDeleteConfirmBtn) {
      els.pakDeleteConfirmBtn.disabled = busy;
      els.pakDeleteConfirmBtn.textContent = busy ? "削除中..." : "削除する";
    }
  }

  /**
   * 選択された PAK MOD の削除確認モーダルを表示する。
   * @param {{ id: string, name: string, pakFilename: string, sigFilename: string }} mod 削除対象 MOD 情報
   */
  function openPakDeleteModal(mod) {
    if (!mod || state.isDeletingPak || state.pakBusy[mod.id] || !els.pakDeleteModalBackdrop) {
      return;
    }
    state.pendingDeleteMod = {
      id: mod.id,
      name: mod.name,
      pakFilename: mod.pakFilename,
      sigFilename: mod.sigFilename,
    };
    if (els.pakDeleteTargetName) {
      els.pakDeleteTargetName.textContent = mod.name;
    }
    if (els.pakDeletePakFile) {
      els.pakDeletePakFile.textContent = mod.pakFilename;
    }
    if (els.pakDeleteSigFile) {
      els.pakDeleteSigFile.textContent = mod.sigFilename;
    }
    syncPakDeleteModalButtons();
    els.pakDeleteModalBackdrop.classList.add("is-open");
    els.pakDeleteModalBackdrop.setAttribute("aria-hidden", "false");
    if (els.pakDeleteCancelBtn) {
      els.pakDeleteCancelBtn.focus();
    }
  }

  /**
   * PAK MOD 削除確認モーダルを閉じる（削除処理実行中は閉じない）。
   */
  function closePakDeleteModal() {
    if (state.isDeletingPak) {
      return;
    }
    state.pendingDeleteMod = null;
    if (els.pakDeleteModalBackdrop) {
      els.pakDeleteModalBackdrop.classList.remove("is-open");
      els.pakDeleteModalBackdrop.setAttribute("aria-hidden", "true");
    }
  }

  /**
   * 削除確認モーダルで確定された PAK MOD を `~dh_tool_mods` から削除する。
   */
  async function confirmDeletePakMod() {
    const target = state.pendingDeleteMod;
    if (!hasTauri() || !target || state.isDeletingPak || state.pakBusy[target.id]) {
      return;
    }
    state.isDeletingPak = true;
    state.pakBusy[target.id] = true;
    syncPakDeleteModalButtons();
    renderPakModsSection();
    try {
      const overview = await invokeCmd("delete_pak_mod", { modId: target.id });
      delete state.pakBusy[target.id];
      state.isDeletingPak = false;
      closePakDeleteModal();
      if (overview) {
        state.pakMods = overview;
      }
      renderPakModsSection();
      showToast("「" + target.name + "」を ~dh_tool_mods から削除しました。", "warn");
    } catch (err) {
      delete state.pakBusy[target.id];
      state.isDeletingPak = false;
      syncPakDeleteModalButtons();
      renderPakModsSection();
      showToast("削除エラー: " + String(err), "error");
    }
  }

  /**
   * ランチャー画面のすべての UI セクションを一括で再描画する。
   */
  function renderAll() {
    renderExeSection();
    renderBuiltinSection();
    renderProcessStatus();
    renderPakModsSection();
    renderLogs();
  }

  /**
   * バックエンドから受け取った状態ペイロードを反映し、画面を再描画する。
   * @param {Record<string, any> | null | undefined} payload 状態レスポンス
   * @param {boolean} hydrateLogs 初期ログ履歴を上書き復元する場合 true
   */
  function applyStatePayload(payload, hydrateLogs) {
    if (!payload) {
      return;
    }
    if (payload.config) {
      state.config = {
        exePath: payload.config.exePath || "",
        builtin: payload.config.builtin || {
          eosFix: true,
          clientConsole: true,
          voiceChat: false,
        },
      };
      ensureBuiltinConfig();
    }
    if (payload.statuses) {
      state.statuses = payload.statuses;
    }
    if (payload.pakMods) {
      state.pakMods = payload.pakMods;
      state.pakLoaded = true;
    }
    if (payload.licenseUrl) {
      state.licenseUrl = payload.licenseUrl;
    }
    if (payload.process) {
      state.process = payload.process;
      state.isLaunching = payload.process.status === "injecting";
    }
    if (hydrateLogs && Array.isArray(payload.logs)) {
      state.logs = payload.logs.slice(-MAX_LOG_ENTRIES);
    }
    if (payload.version && els.footerVersion) {
      els.footerVersion.textContent = "DH_ClientLauncher v" + payload.version;
    }
    renderAll();
  }

  /**
   * EOS 修復 DLL の ON/OFF を切り替え、設定を即時保存する。
   */
  function toggleBuiltinEosFix() {
    const b = ensureBuiltinConfig();
    b.eosFix = !b.eosFix;
    persistConfigNow();
  }

  /**
   * UE デバッグコンソール DLL の ON/OFF を切り替え、設定を即時保存する。
   */
  function toggleBuiltinConsole() {
    const b = ensureBuiltinConfig();
    b.clientConsole = !b.clientConsole;
    persistConfigNow();
  }

  /**
   * 自有音声クライアント (音声チャット) の ON/OFF を切り替え、設定を即時保存する。
   */
  function toggleBuiltinVoice() {
    const b = ensureBuiltinConfig();
    b.voiceChat = !b.voiceChat;
    persistConfigNow();
  }

  /**
   * 編集中の設定ドラフトをバックエンドへ即時同期し、EXE 存在判定を更新する。
   */
  function syncDraftImmediate() {
    if (!hasTauri()) {
      return;
    }
    invokeCmd("sync_config_draft", { config: state.config })
      .then(function (statuses) {
        if (statuses) {
          state.statuses = statuses;
          renderExeSection();
        }
      })
      .catch(function () {});
  }

  /**
   * 入力変更後にドラフト同期を行い、デバウンス後に設定ファイルへ永続化する。
   */
  function scheduleSaveConfig() {
    syncDraftImmediate();
    if (state.saveTimer !== null) {
      window.clearTimeout(state.saveTimer);
    }
    state.saveTimer = window.setTimeout(function () {
      state.saveTimer = null;
      persistConfigNow();
    }, SAVE_DEBOUNCE_MS);
  }

  /**
   * 現在の設定を直ちに再描画し、Tauri バックエンドへ保存する。
   */
  async function persistConfigNow() {
    if (state.saveTimer !== null) {
      window.clearTimeout(state.saveTimer);
      state.saveTimer = null;
    }
    renderAll();
    if (!hasTauri()) {
      return;
    }
    try {
      const resp = await invokeCmd("save_config", { config: state.config });
      applyStatePayload(resp, false);
      if (state.config.exePath !== state.lastVerifiedExePath) {
        refreshPakModsStatus(false);
      }
    } catch (err) {
      showToast("設定保存エラー: " + String(err), "error");
    }
  }

  /**
   * ライセンスモーダルを開き、未取得の場合はバックエンドから本文を読み込む。
   */
  async function openLicenseModal() {
    if (!els.licenseModalBackdrop || !els.licenseModalText) {
      return;
    }
    els.licenseModalBackdrop.classList.add("is-open");
    els.licenseModalBackdrop.setAttribute("aria-hidden", "false");
    if (state.licenseText !== null) {
      els.licenseModalText.textContent = state.licenseText;
      els.licenseModalText.scrollTop = 0;
      return;
    }
    els.licenseModalText.textContent = "読み込み中...";
    try {
      const text = await invokeCmd("get_license_text");
      state.licenseText = typeof text === "string" ? text : "";
      els.licenseModalText.textContent = state.licenseText || "ライセンス本文が空です。";
      els.licenseModalText.scrollTop = 0;
    } catch (err) {
      els.licenseModalText.textContent = "ライセンス読込エラー: " + String(err);
    }
  }

  /**
   * ライセンスモーダルを非表示にする。
   */
  function closeLicenseModal() {
    if (els.licenseModalBackdrop) {
      els.licenseModalBackdrop.classList.remove("is-open");
      els.licenseModalBackdrop.setAttribute("aria-hidden", "true");
    }
  }

  /**
   * 自動更新モーダル内のボタン活性・表示状態を更新処理中フラグに応じて同期する。
   */
  function syncUpdateModalButtons() {
    const busy = Boolean(state.isApplyingUpdate);
    if (els.updateCloseBtn) {
      els.updateCloseBtn.disabled = busy;
    }
    if (els.updateLaterBtn) {
      els.updateLaterBtn.disabled = busy;
      els.updateLaterBtn.style.display = busy ? "none" : "";
    }
    if (els.updateCancelBtn) {
      els.updateCancelBtn.style.display = busy ? "" : "none";
      els.updateCancelBtn.disabled = false;
    }
    if (els.updateConfirmBtn) {
      els.updateConfirmBtn.disabled = busy;
      els.updateConfirmBtn.classList.toggle("is-updating", busy);
      if (busy) {
        setLabelWithDots(els.updateConfirmBtn, "更新中", "is-sm");
      } else {
        setPlainText(els.updateConfirmBtn, "今すぐ更新して再起動");
      }
    }
  }

  /**
   * 自動更新モーダル内の進捗バーをインプレース更新する。
   * @param {{ stage?: string, downloadedBytes?: number, totalBytes?: number | null, percent?: number | null, speedBps?: number, message?: string } | null} ev 進捗情報
   */
  function renderUpdateProgress(ev) {
    if (!els.updateProgressBox) {
      return;
    }
    if (!ev) {
      els.updateProgressBox.style.display = "none";
      return;
    }
    els.updateProgressBox.style.display = "";
    const hasPercent = typeof ev.percent === "number";
    if (els.updateProgressFill) {
      els.updateProgressFill.classList.toggle("is-indeterminate", !hasPercent);
      els.updateProgressFill.style.width = hasPercent
        ? Math.max(0, Math.min(100, ev.percent)) + "%"
        : "";
    }
    if (els.updateProgressStage) {
      els.updateProgressStage.textContent = ev.message || "更新処理中...";
    }
    if (els.updateProgressStats) {
      els.updateProgressStats.textContent = formatProgressStatsText(ev);
    }
    if (els.updateCancelBtn && NON_CANCELLABLE_UPDATE_STAGES.has(ev.stage)) {
      els.updateCancelBtn.disabled = true;
    }
  }

  /**
   * 新しい正式リリース確認モーダルを開く。
   * @param {{ currentVersion: string, latestVersion: string, tagName: string, releaseName: string, releaseNotes: string, publishedAt: string, assetName: string, assetSize: number }} info 更新情報
   */
  function openUpdateModal(info) {
    if (!info || !els.updateModalBackdrop) {
      return;
    }
    state.pendingUpdate = info;
    if (els.updateCurrentVer) {
      els.updateCurrentVer.textContent = "現在 v" + info.currentVersion;
    }
    if (els.updateLatestVer) {
      els.updateLatestVer.textContent = "最新 v" + info.latestVersion;
    }
    if (els.updateMetaText) {
      const metaParts = [];
      if (info.assetName) {
        metaParts.push(info.assetName);
      }
      if (typeof info.assetSize === "number" && info.assetSize > 0) {
        metaParts.push(formatBytes(info.assetSize));
      }
      if (info.publishedAt) {
        metaParts.push(info.publishedAt.slice(0, 10));
      }
      els.updateMetaText.textContent = metaParts.join(" ・ ");
    }
    if (els.updateNotesText) {
      els.updateNotesText.textContent =
        info.releaseNotes && info.releaseNotes.trim()
          ? info.releaseNotes
          : info.releaseName || "新しい正式リリースが公開されています。";
      els.updateNotesText.scrollTop = 0;
    }
    renderUpdateProgress(null);
    syncUpdateModalButtons();
    els.updateModalBackdrop.classList.add("is-open");
    els.updateModalBackdrop.setAttribute("aria-hidden", "false");
    if (els.updateConfirmBtn) {
      els.updateConfirmBtn.focus();
    }
  }

  /**
   * 自動更新モーダルを閉じる（更新適用中は閉じない）。
   */
  function closeUpdateModal() {
    if (state.isApplyingUpdate) {
      return;
    }
    if (els.updateModalBackdrop) {
      els.updateModalBackdrop.classList.remove("is-open");
      els.updateModalBackdrop.setAttribute("aria-hidden", "true");
    }
  }

  /**
   * GitHub の最新正式リリースを確認し、より新しい正式版があれば確認モーダルを表示する。
   * @param {boolean} manual 手動ボタン経由の確認なら true
   */
  async function checkForLauncherUpdate(manual) {
    if (!hasTauri() || state.isCheckingUpdate || state.isApplyingUpdate) {
      return;
    }
    state.isCheckingUpdate = true;
    if (els.footerUpdateBtn) {
      els.footerUpdateBtn.disabled = true;
    }
    try {
      const res = await invokeCmd("check_launcher_update");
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
      if (els.footerUpdateBtn) {
        els.footerUpdateBtn.disabled = false;
      }
    }
  }

  /**
   * ユーザー承認済みの正式リリースへランチャーを自動更新・再起動する。
   */
  async function startApplyLauncherUpdate() {
    if (!hasTauri() || !state.pendingUpdate || state.isApplyingUpdate) {
      return;
    }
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
      await invokeCmd("apply_launcher_update");
    } catch (err) {
      state.isApplyingUpdate = false;
      syncUpdateModalButtons();
      const msg = String(err);
      showToast(msg, msg.indexOf("キャンセル") >= 0 ? "warn" : "error");
    }
  }

  /**
   * 進行中の自動更新ダウンロードへキャンセルシグナルを送信する。
   */
  async function cancelLauncherUpdate() {
    if (!hasTauri() || !state.isApplyingUpdate) {
      return;
    }
    try {
      await invokeCmd("cancel_launcher_update");
    } catch (_) {
      // キャンセル要求失敗時は完了イベント側で状態を同期するため無視する
    }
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

  // ==================== イベント登録・初期化・起動 ====================

  /**
   * 右クリックメニューおよびリロード・開発者ツール用ショートカットを無効化する。
   */
  function installReloadAndContextMenuGuards() {
    document.addEventListener(
      "contextmenu",
      function (event) {
        event.preventDefault();
      },
      true
    );

    window.addEventListener(
      "keydown",
      function (event) {
        const key = (event.key || "").toLowerCase();
        const isF5 = key === "f5" || event.keyCode === 116;
        const isF12 = key === "f12" || event.keyCode === 123;
        const isCtrlR = (event.ctrlKey || event.metaKey) && key === "r";
        const isDevToolsShortcut =
          (event.ctrlKey || event.metaKey) &&
          event.shiftKey &&
          (key === "i" || key === "j" || key === "c");
        if (isF5 || isF12 || isCtrlR || isDevToolsShortcut) {
          event.preventDefault();
          event.stopPropagation();
        }
      },
      true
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
   * タイトルバー領域の単一左クリックドラッグを許可し、ダブルクリック最大化を遮断する。
   * @param {HTMLElement | null} el ドラッグ対象ヘッダー要素
   */
  function bindHeaderDragGuard(el) {
    if (!el) {
      return;
    }
    el.addEventListener("mousedown", function (event) {
      if (
        event.target &&
        event.target.closest &&
        event.target.closest("button, input, a, .window-controls")
      ) {
        return;
      }
      if (event.detail >= 2) {
        event.preventDefault();
        event.stopPropagation();
        return;
      }
      if (event.button === 0 && event.detail === 1 && hasTauri()) {
        event.preventDefault();
        invokeCmd("window_start_dragging").catch(function () {});
      }
    });
    el.addEventListener("dblclick", function (event) {
      event.preventDefault();
      event.stopPropagation();
    });
  }

  /**
   * 画面内のすべてのボタン・入力欄・モーダル・ウィンドウ制御イベントを登録する。
   * @param {{ logFilter: string, autoScroll: boolean }} savedPrefs 復元された表示設定
   */
  function bindEvents(savedPrefs) {
    bindHeaderDragGuard(els.appHeader);
    bindHeaderDragGuard(els.topNeonRibbon);

    if (els.footerUpdateBtn) {
      els.footerUpdateBtn.addEventListener("click", function () {
        checkForLauncherUpdate(true);
      });
    }

    if (els.footerLicenseBtn) {
      els.footerLicenseBtn.addEventListener("click", function () {
        openLicenseModal();
      });
    }

    if (els.updateCloseBtn) {
      els.updateCloseBtn.addEventListener("click", closeUpdateModal);
    }

    if (els.updateLaterBtn) {
      els.updateLaterBtn.addEventListener("click", closeUpdateModal);
    }

    if (els.updateConfirmBtn) {
      els.updateConfirmBtn.addEventListener("click", function () {
        startApplyLauncherUpdate();
      });
    }

    if (els.updateCancelBtn) {
      els.updateCancelBtn.addEventListener("click", function () {
        cancelLauncherUpdate();
      });
    }

    if (els.updateModalBackdrop) {
      els.updateModalBackdrop.addEventListener("click", function (event) {
        if (event.target === els.updateModalBackdrop) {
          closeUpdateModal();
        }
      });
    }

    if (els.licenseCloseBtn) {
      els.licenseCloseBtn.addEventListener("click", closeLicenseModal);
    }

    if (els.licenseModalBackdrop) {
      els.licenseModalBackdrop.addEventListener("click", function (event) {
        if (event.target === els.licenseModalBackdrop) {
          closeLicenseModal();
        }
      });
    }

    if (els.pakDeleteCloseBtn) {
      els.pakDeleteCloseBtn.addEventListener("click", closePakDeleteModal);
    }

    if (els.pakDeleteCancelBtn) {
      els.pakDeleteCancelBtn.addEventListener("click", closePakDeleteModal);
    }

    if (els.pakDeleteConfirmBtn) {
      els.pakDeleteConfirmBtn.addEventListener("click", function () {
        confirmDeletePakMod();
      });
    }

    if (els.pakDeleteModalBackdrop) {
      els.pakDeleteModalBackdrop.addEventListener("click", function (event) {
        if (event.target === els.pakDeleteModalBackdrop) {
          closePakDeleteModal();
        }
      });
    }

    if (els.pakImageCloseBtn) {
      els.pakImageCloseBtn.addEventListener("click", closePakImageModal);
    }

    if (els.pakImageModalBackdrop) {
      els.pakImageModalBackdrop.addEventListener("click", function (event) {
        if (event.target === els.pakImageModalBackdrop) {
          closePakImageModal();
        }
      });
    }

    window.addEventListener("keydown", function (event) {
      if (event.key !== "Escape") {
        return;
      }
      if (els.updateModalBackdrop && els.updateModalBackdrop.classList.contains("is-open")) {
        closeUpdateModal();
        return;
      }
      if (els.pakImageModalBackdrop && els.pakImageModalBackdrop.classList.contains("is-open")) {
        closePakImageModal();
        return;
      }
      if (els.pakDeleteModalBackdrop && els.pakDeleteModalBackdrop.classList.contains("is-open")) {
        closePakDeleteModal();
        return;
      }
      if (els.licenseModalBackdrop && els.licenseModalBackdrop.classList.contains("is-open")) {
        closeLicenseModal();
      }
    });

    if (els.winMinBtn) {
      els.winMinBtn.addEventListener("click", function () {
        if (hasTauri()) {
          invokeCmd("window_minimize").catch(function () {});
        }
      });
    }

    if (els.winCloseBtn) {
      els.winCloseBtn.addEventListener("click", function () {
        if (hasTauri()) {
          invokeCmd("window_close").catch(function () {});
        }
      });
    }

    const tabBtns = els.navTabBtns;
    for (let t = 0; t < tabBtns.length; t++) {
      tabBtns[t].addEventListener("click", function () {
        const targetTab = this.getAttribute("data-tab");
        if (targetTab && VALID_TABS.has(targetTab)) {
          switchTab(targetTab);
        }
      });
    }

    if (els.openPakFolderBtn) {
      els.openPakFolderBtn.addEventListener("click", async function () {
        try {
          await invokeCmd("open_pak_mods_folder");
        } catch (err) {
          showToast("フォルダ表示エラー: " + String(err), "error");
        }
      });
    }

    if (els.reverifyAllPaksBtn) {
      els.reverifyAllPaksBtn.addEventListener("click", function () {
        refreshPakModsStatus(true);
      });
    }

    if (els.exePathInput) {
      els.exePathInput.addEventListener("input", function () {
        state.config.exePath = els.exePathInput.value;
        scheduleSaveConfig();
      });

      els.exePathInput.addEventListener("blur", function () {
        persistConfigNow();
      });
    }

    if (els.builtinEosFixBtn) {
      els.builtinEosFixBtn.addEventListener("click", function () {
        toggleBuiltinEosFix();
      });
    }
    if (els.builtinConsoleBtn) {
      els.builtinConsoleBtn.addEventListener("click", function () {
        toggleBuiltinConsole();
      });
    }
    if (els.builtinVoiceBtn) {
      els.builtinVoiceBtn.addEventListener("click", function () {
        toggleBuiltinVoice();
      });
    }

    if (els.pickExeBtn) {
      els.pickExeBtn.addEventListener("click", async function () {
        try {
          const selected = await invokeCmd("pick_exe_file");
          if (selected) {
            state.config.exePath = selected;
            if (els.exePathInput) {
              els.exePathInput.value = selected;
            }
            await persistConfigNow();
            showToast("実行ファイルを設定しました。", "success");
          }
        } catch (err) {
          showToast("ファイル選択エラー: " + String(err), "error");
        }
      });
    }

    if (els.autoDetectExeBtn) {
      els.autoDetectExeBtn.addEventListener("click", async function () {
        try {
          const res = await invokeCmd("auto_detect_exe");
          if (res && res.found) {
            state.config.exePath = res.found;
            if (els.exePathInput) {
              els.exePathInput.value = res.found;
            }
            await persistConfigNow();
            showToast("実行ファイルを自動検出しました。", "success");
          } else {
            showToast(
              "実行ファイルが見つかりませんでした。「参照」から指定してください。",
              "warn"
            );
          }
        } catch (err) {
          showToast("自動検出エラー: " + String(err), "error");
        }
      });
    }

    if (els.refreshStatusBtn) {
      els.refreshStatusBtn.addEventListener("click", async function () {
        try {
          const resp = await invokeCmd("refresh_file_statuses");
          applyStatePayload(resp, false);
          refreshPakModsStatus(false);
          showToast("存在状態を更新しました。", "success");
        } catch (err) {
          showToast("状態確認エラー: " + String(err), "error");
        }
      });
    }

    if (els.launchBtn) {
      els.launchBtn.addEventListener("click", async function () {
        if (
          state.isLaunching ||
          state.process.status === "running" ||
          state.process.status === "injecting"
        ) {
          return;
        }
        state.isLaunching = true;
        state.process.status = "injecting";
        renderProcessStatus();
        try {
          const saved = await invokeCmd("save_config", { config: state.config });
          applyStatePayload(saved, false);
          state.isLaunching = true;
          state.process.status = "injecting";
          renderProcessStatus();
          const proc = await invokeCmd("launch_game");
          if (proc) {
            state.process = proc;
          }
          const pidText = proc && proc.pid !== undefined ? proc.pid : "不明";
          showToast("ゲームを起動しました (PID: " + pidText + ")", "success");
        } catch (err) {
          showToast("起動失敗: " + String(err), "error");
          try {
            const synced = await invokeCmd("get_process_status");
            if (synced) {
              state.process = synced;
            } else {
              state.process.status = "idle";
            }
          } catch (_) {
            state.process.status = "idle";
          }
        } finally {
          state.isLaunching = false;
          renderProcessStatus();
        }
      });
    }

    if (els.terminateBtn) {
      els.terminateBtn.addEventListener("click", async function () {
        try {
          const proc = await invokeCmd("terminate_game");
          if (proc) {
            state.process = proc;
          }
          renderProcessStatus();
          showToast("ゲームプロセスを終了しました。", "warn");
        } catch (err) {
          showToast("強制終了エラー: " + String(err), "error");
        }
      });
    }

    const filterBtns = els.filterBtns;
    for (let i = 0; i < filterBtns.length; i++) {
      const btnFilter = filterBtns[i].getAttribute("data-filter") || "ALL";
      filterBtns[i].classList.toggle("is-active", btnFilter === state.logFilter);
      filterBtns[i].addEventListener("click", function () {
        for (let j = 0; j < filterBtns.length; j++) {
          filterBtns[j].classList.remove("is-active");
        }
        this.classList.add("is-active");
        state.logFilter = this.getAttribute("data-filter") || "ALL";
        saveViewPrefs();
        renderLogs();
      });
    }

    if (els.autoScrollToggle) {
      els.autoScrollToggle.checked = savedPrefs.autoScroll;
      els.autoScrollToggle.addEventListener("change", function () {
        saveViewPrefs();
      });
    }

    if (els.copyLogBtn) {
      els.copyLogBtn.addEventListener("click", async function () {
        const text = state.logs
          .map(function (l) {
            return (
              "[" +
              l.timestamp +
              "] [" +
              l.level +
              "] [" +
              l.category +
              "] " +
              l.source +
              ": " +
              l.message
            );
          })
          .join("\n");
        if (!text) {
          showToast("コピー対象のログがありません。", "warn");
          return;
        }
        try {
          if (navigator.clipboard && navigator.clipboard.writeText) {
            await navigator.clipboard.writeText(text);
            showToast("ログをコピーしました。", "success");
          } else {
            showToast("クリップボード API を利用できません。", "error");
          }
        } catch (err) {
          showToast("ログコピー失敗: " + String(err), "error");
        }
      });
    }

    if (els.clearLogBtn) {
      els.clearLogBtn.addEventListener("click", async function () {
        state.logs = [];
        renderLogs();
        if (hasTauri()) {
          try {
            await invokeCmd("clear_logs");
          } catch (_) {
            // バックエンド側のログクリア失敗時は画面上の消去状態を維持する
          }
        }
      });
    }
  }

  /**
   * Tauri バックエンドから配信されるログ・プロセス状態・進捗イベントを購読する。
   */
  async function subscribeTauriEvents() {
    await listenEvent("launcher://log", function (event) {
      if (event && event.payload) {
        pushLog(event.payload);
      }
    });

    await listenEvent("launcher://status", function (event) {
      if (event && event.payload) {
        state.process = event.payload;
        state.isLaunching = event.payload.status === "injecting";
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
  async function init() {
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

  init().catch(function (err) {
    showToast("初期化エラー: " + String(err), "error");
  });
})();
