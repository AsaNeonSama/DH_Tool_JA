/**
 * @fileoverview DH_ClientLauncher フロントエンド制御スクリプト。
 * Tauri IPC を通じた設定永続化、内蔵 DLL トグル切替、ゲーム起動・強制終了、
 * リアルタイムログ表示およびライセンスモーダル制御を担う。
 */
(function () {
  "use strict";

  /** フロントエンドで保持するログ件数の上限。 */
  const MAX_LOG_ENTRIES = 600;
  /** 実行ファイルパス編集時の自動保存デバウンス時間 (ms)。 */
  const SAVE_DEBOUNCE_MS = 220;
  /** ログ表示設定を保存する localStorage キー。 */
  const VIEW_PREFS_STORAGE_KEY = "dh_client_launcher_view_prefs_v1";
  /** 許可されたログフィルター種別集合。 */
  const VALID_LOG_FILTERS = new Set(["ALL", "DLL", "PAK", "ERR"]);

  /** アプリケーション全体で共有するフロントエンド状態。 */
  const state = {
    activeTab: "launch",
    config: {
      exePath: "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe",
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
    pakVerifySeq: 0,
    lastVerifiedExePath: null,
    pakProgress: {},
    pakBusy: {},
    pakImageState: {},
    pakImageCacheBust: 0,
    pendingDeleteMod: null,
    isDeletingPak: false,
    licenseUrl: "https://github.com/AsaNeonSama/DH_Tool_JA/blob/main/LICENSE",
    licenseText: null,
    process: {
      status: "idle",
      pid: null,
      exitCode: null,
      modeLabel: "内蔵DLL (2件 / Frida未使用)",
    },
    logs: [],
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
    toastContainer: document.getElementById("toastContainer"),
  };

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
    } catch (_) {}
  }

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
          (event.ctrlKey || event.metaKey) && event.shiftKey && (key === "i" || key === "j" || key === "c");
        if (isF5 || isF12 || isCtrlR || isDevToolsShortcut) {
          event.preventDefault();
          event.stopPropagation();
        }
      },
      true
    );
  }

  /**
   * Tauri IPC ブリッジが利用可能かを判定する。
   * @returns {boolean} Tauri 環境で実行中の場合 true
   */
  function hasTauri() {
    return Boolean(window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke);
  }

  /**
   * Tauri バックエンドコマンドを呼び出す。
   * @param {string} name コマンド名
   * @param {Record<string, unknown>} [args] 引数オブジェクト
   * @returns {Promise<unknown>} コマンド実行結果
   */
  async function invokeCmd(name, args) {
    if (!hasTauri()) {
      throw new Error("Tauri バックエンドに接続できません (ブラウザ単体プレビュー中)");
    }
    return window.__TAURI__.core.invoke(name, args || {});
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
      const removeSafely = function () {
        if (toast.isConnected) {
          toast.remove();
        }
      };
      toast.addEventListener("animationend", removeSafely, { once: true });
      toast.classList.add("is-leaving");
      window.setTimeout(removeSafely, 260);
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

    autoTimer = window.setTimeout(dismissToast, 3600);
  }

  /**
   * 現在時刻を `HH:MM:SS.mmm` 形式で整形する。
   * @returns {string} 整形済みタイムスタンプ文字列
   */
  function formatNow() {
    const d = new Date();
    const pad = function (n, width) {
      return String(n).padStart(width || 2, "0");
    };
    return (
      pad(d.getHours()) +
      ":" +
      pad(d.getMinutes()) +
      ":" +
      pad(d.getSeconds()) +
      "." +
      pad(d.getMilliseconds(), 3)
    );
  }

  /**
   * ログ項目を正規化してリングバッファへ追加し、ログ一覧を再描画する。
   * @param {{ timestamp?: string, level?: string, category?: string, source?: string, message?: string }} entry ログ項目
   */
  function pushLog(entry) {
    const normalized = {
      timestamp: entry.timestamp || formatNow(),
      level: String(entry.level || "INFO").toUpperCase(),
      category: String(entry.category || "SYS").toUpperCase(),
      source: entry.source || "launcher",
      message: entry.message || "",
    };
    state.logs.push(normalized);
    if (state.logs.length > MAX_LOG_ENTRIES) {
      state.logs.splice(0, state.logs.length - MAX_LOG_ENTRIES);
    }
    renderLogs();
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
    if (document.activeElement !== els.exePathInput) {
      els.exePathInput.value = state.config.exePath || "";
    }
    const ok = Boolean(state.statuses.exeExists);
    els.exeStatusPill.textContent = ok ? "OK" : "未検出";
    els.exeStatusPill.className = "status-pill " + (ok ? "pill-ok" : "pill-missing");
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

    const p = state.process;
    const st = p.status || "idle";
    els.headerStatusBadge.className = "badge badge-status status-" + st;

    if (st === "injecting") {
      els.headerStatusBadge.textContent = "起動中...";
      els.processDetailText.textContent = "内蔵DLL展開・OEP注入中...";
      els.launchBtn.classList.add("is-sending");
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動";
      }
      els.launchBtn.disabled = true;
      els.terminateBtn.disabled = true;
    } else if (st === "running") {
      const pidLabel = p.pid ? "PID: " + p.pid : "稼働中";
      els.headerStatusBadge.textContent = "起動中 (" + pidLabel + ")";
      els.processDetailText.textContent = "起動中 (" + pidLabel + ") — 多重起動ロック";
      els.launchBtn.classList.remove("is-sending");
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動中";
      }
      els.launchBtn.disabled = true;
      els.terminateBtn.disabled = false;
    } else if (st === "exited") {
      const codeStr =
        p.exitCode !== null && p.exitCode !== undefined ? "CODE: " + p.exitCode : "終了";
      els.headerStatusBadge.textContent = "終了 (" + codeStr + ")";
      els.processDetailText.textContent =
        "終了 (" + (p.pid ? "PID: " + p.pid + " / " : "") + codeStr + ")";
      els.launchBtn.classList.remove("is-sending");
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動";
      }
      els.launchBtn.disabled = Boolean(state.isLaunching);
      els.terminateBtn.disabled = true;
    } else {
      els.headerStatusBadge.textContent = "待機中";
      els.processDetailText.textContent = "待機中";
      els.launchBtn.classList.remove("is-sending");
      if (els.launchBtnLabel) {
        els.launchBtnLabel.textContent = "ゲーム起動";
      }
      els.launchBtn.disabled = Boolean(state.isLaunching);
      els.terminateBtn.disabled = true;
    }
  }

  /**
   * 選択中のフィルター条件でログ一覧を絞り込み、実行ログ領域を描画する。
   */
  function renderLogs() {
    const filter = state.logFilter;
    const filtered = state.logs.filter(function (item) {
      if (filter === "ALL") {
        return true;
      }
      if (filter === "ERR") {
        return item.level === "ERR" || item.level === "WARN";
      }
      return item.category === filter;
    });

    els.logCountPill.textContent = filtered.length + "件";
    els.logFeed.textContent = "";

    if (filtered.length === 0) {
      const empty = document.createElement("div");
      empty.className = "log-empty";
      empty.textContent =
        state.logs.length === 0
          ? "ログ待機中..."
          : "該当するログはありません。";
      els.logFeed.appendChild(empty);
      return;
    }

    const frag = document.createDocumentFragment();
    filtered.forEach(function (item) {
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
      frag.appendChild(line);
    });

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
   * ダウンロード速度 (bytes/sec) を読みやすい単位文字列へ整形する。
   * @param {number} bps 秒間バイト数
   * @returns {string} 速度文字列
   */
  function formatSpeed(bps) {
    if (typeof bps !== "number" || !Number.isFinite(bps) || bps <= 0) {
      return "";
    }
    return formatBytes(bps) + "/s";
  }

  /**
   * 128桁 SHA-512 ハッシュを先頭・末尾の短縮プレビューへ整形する。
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
    switch (status) {
      case "verified":
        return "検証済 OK";
      case "not_installed":
        return "未導入";
      case "hash_mismatch":
        return "SHA-512 不一致";
      case "sig_mismatch":
        return "署名修復が必要";
      case "url_unconfigured":
        return "配布URL未設定";
      case "game_path_invalid":
        return "ゲームパス未検出";
      default:
        return status || "不明";
    }
  }

  /**
   * 画面上部のタブを切り替える。
   * @param {"launch" | "pak_mods"} tabId 表示対象タブ識別子
   */
  function switchTab(tabId) {
    state.activeTab = tabId;
    const wraps = document.querySelectorAll(".nav-tab-wrap");
    for (let i = 0; i < wraps.length; i++) {
      const wrap = wraps[i];
      const active = wrap.getAttribute("data-tab-wrap") === tabId;
      wrap.classList.toggle("is-active", active);
      const btn = wrap.querySelector(".nav-tab");
      if (btn) {
        btn.setAttribute("aria-selected", active ? "true" : "false");
      }
    }
    const panels = document.querySelectorAll(".tab-panel");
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
   * 指定要素へテキストと 3 ドットローディングアニメーションを安全に描画する。
   * @param {HTMLElement | null} el 描画先要素
   * @param {string} labelText 表示ラベル
   * @param {"is-sm" | "is-lg" | ""} sizeClass ドットサイズ修飾クラス
   */
  function setLabelWithDots(el, labelText, sizeClass) {
    if (!el) {
      return;
    }
    el.textContent = "";
    if (labelText) {
      el.appendChild(document.createTextNode(labelText));
    }
    el.appendChild(createThreeDotLoader(sizeClass));
  }

  /**
   * MOD管理タブのバッジおよびヘッダー集計表示を更新する。
   */
  function renderPakTabBadge() {
    const overview = state.pakMods || { mods: [], attentionCount: 0 };
    const mods = Array.isArray(overview.mods) ? overview.mods : [];
    const verifiedCount = mods.filter(function (m) {
      return m.status === "verified";
    }).length;
    const attentionCount = Number(overview.attentionCount || 0);

    let activeProgress = null;
    const progKeys = Object.keys(state.pakProgress);
    for (let i = 0; i < progKeys.length; i++) {
      const ev = state.pakProgress[progKeys[i]];
      if (
        ev &&
        ev.stage !== "completed" &&
        ev.stage !== "cancelled" &&
        ev.stage !== "failed"
      ) {
        activeProgress = ev;
        break;
      }
    }

    if (els.tabPakModsBadge) {
      els.tabPakModsBadge.classList.remove("is-attention", "is-downloading", "is-verifying");
      if (activeProgress) {
        const pctLabel =
          typeof activeProgress.percent === "number" ? activeProgress.percent + "%" : "...";
        els.tabPakModsBadge.textContent = "DL中 " + pctLabel;
        els.tabPakModsBadge.classList.add("is-downloading");
      } else if (state.isVerifyingPaks) {
        els.tabPakModsBadge.classList.add("is-verifying");
        setLabelWithDots(els.tabPakModsBadge, "検証中", "is-sm");
      } else if (attentionCount > 0) {
        els.tabPakModsBadge.textContent = "要確認 " + attentionCount + "件";
        els.tabPakModsBadge.classList.add("is-attention");
      } else {
        els.tabPakModsBadge.textContent = "導入 " + verifiedCount + " / " + mods.length;
      }
    }

    if (els.pakSummaryPill) {
      els.pakSummaryPill.classList.remove("is-verifying");
      if (state.isVerifyingPaks) {
        els.pakSummaryPill.classList.add("is-verifying");
        setLabelWithDots(els.pakSummaryPill, "検証中", "is-sm");
      } else if (attentionCount > 0) {
        els.pakSummaryPill.textContent = "要確認 " + attentionCount + "件";
      } else {
        els.pakSummaryPill.textContent = "検証済 " + verifiedCount + " / " + mods.length;
      }
    }

    if (els.reverifyAllPaksBtn) {
      els.reverifyAllPaksBtn.disabled = Boolean(state.isVerifyingPaks);
      if (state.isVerifyingPaks) {
        setLabelWithDots(els.reverifyAllPaksBtn, "検証中", "is-sm");
      } else {
        els.reverifyAllPaksBtn.textContent = "すべて再検証";
      }
    }
  }

  /**
   * プレビュー画像未アップロード時・読込待機中に表示する Mock プレビュー要素を生成する。
   * @param {{ name: string, imageFilename?: string, pakFilename: string }} mod MOD 状態項目
   * @returns {HTMLDivElement} Mock プレビュー DOM
   */
  function createPakMockPreview(mod) {
    const mock = document.createElement("div");
    mock.className = "pak-thumb-mock";

    const pill = document.createElement("span");
    pill.className = "pak-thumb-mock-tag";
    pill.textContent = "MOCK PREVIEW";

    const svgNs = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(svgNs, "svg");
    svg.setAttribute("viewBox", "0 0 48 48");
    svg.setAttribute("class", "pak-thumb-mock-svg");
    svg.setAttribute("aria-hidden", "true");

    const outerPoly = document.createElementNS(svgNs, "polygon");
    outerPoly.setAttribute("points", "24,4 42,14 42,34 24,44 6,34 6,14");
    outerPoly.setAttribute("fill", "rgba(11, 11, 16, 0.72)");
    outerPoly.setAttribute("stroke", "#00e5ff");
    outerPoly.setAttribute("stroke-width", "2.6");
    svg.appendChild(outerPoly);

    const innerTop = document.createElementNS(svgNs, "polyline");
    innerTop.setAttribute("points", "6,14 24,24 42,14");
    innerTop.setAttribute("fill", "none");
    innerTop.setAttribute("stroke", "#ff2a85");
    innerTop.setAttribute("stroke-width", "2.4");
    svg.appendChild(innerTop);

    const innerAxis = document.createElementNS(svgNs, "line");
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

    mock.appendChild(pill);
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
   * R2 上の同名プレビュー画像と Mock フォールバックを統合したメディア枠を生成する。
   * @param {{ id: string, name: string, pakFilename: string, imageFilename?: string, imageUrl?: string | null }} mod MOD 状態項目
   * @returns {HTMLDivElement} メディアサムネイル DOM
   */
  function createPakMediaSlot(mod) {
    const media = document.createElement("div");
    media.className = "pak-card-media";
    media.appendChild(createPakMockPreview(mod));

    const zoomHint = document.createElement("span");
    zoomHint.className = "pak-thumb-zoom-hint";
    zoomHint.textContent = "拡大";
    zoomHint.setAttribute("aria-hidden", "true");
    media.appendChild(zoomHint);

    const baseUrl = typeof mod.imageUrl === "string" ? mod.imageUrl.trim() : "";
    if (!baseUrl) {
      return media;
    }

    const effectiveUrl =
      state.pakImageCacheBust > 0
        ? baseUrl + (baseUrl.indexOf("?") >= 0 ? "&" : "?") + "v=" + state.pakImageCacheBust
        : baseUrl;
    const cachedState = state.pakImageState[effectiveUrl];
    if (cachedState === "error") {
      return media;
    }

    const img = document.createElement("img");
    img.className = "pak-card-thumb";
    img.alt = mod.name + " プレビュー";
    img.decoding = "async";
    img.loading = "lazy";
    img.draggable = false;

    if (cachedState === "loaded") {
      media.classList.add("is-loaded");
    } else {
      state.pakImageState[effectiveUrl] = "loading";
    }

    img.addEventListener("load", function () {
      state.pakImageState[effectiveUrl] = "loaded";
      media.classList.add("is-loaded");
    });

    img.addEventListener("error", function () {
      state.pakImageState[effectiveUrl] = "error";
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
    return media;
  }

  /**
   * MOD管理タブのディレクトリ情報および全 PAK MOD カードを描画する。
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
        els.pakManagedDirText.textContent = overview.managedDir;
      } else if (state.isVerifyingPaks && !state.pakLoaded) {
        setLabelWithDots(els.pakManagedDirText, "管理ディレクトリを確認中", "is-sm");
      } else {
        els.pakManagedDirText.textContent =
          "ゲーム実行ファイル未検出 (「起動・設定」タブでパスを指定してください)";
      }
    }
    if (els.openPakFolderBtn) {
      els.openPakFolderBtn.disabled = !overview.gameRootValid;
    }

    if (!els.pakModList) {
      return;
    }
    els.pakModList.textContent = "";

    if (state.isVerifyingPaks && !state.pakLoaded) {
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
      const empty = document.createElement("div");
      empty.className = "pak-mod-empty";
      empty.textContent = "管理対象のクライアント PAK MOD は登録されていません。";
      els.pakModList.appendChild(empty);
      return;
    }

    const frag = document.createDocumentFragment();
    mods.forEach(function (mod) {
      const progress = state.pakProgress[mod.id] || null;
      const isDownloading = Boolean(
        state.pakBusy[mod.id] ||
          (progress &&
            progress.stage !== "completed" &&
            progress.stage !== "cancelled" &&
            progress.stage !== "failed")
      );
      const effectiveStatusClass = isDownloading ? "downloading" : mod.status;

      const card = document.createElement("article");
      card.className = "pak-mod-card status-" + effectiveStatusClass;

      const stripe = document.createElement("div");
      stripe.className = "pak-card-stripe";
      stripe.setAttribute("aria-hidden", "true");
      card.appendChild(stripe);

      const body = document.createElement("div");
      body.className = "pak-card-body";

      const mediaSlot = createPakMediaSlot(mod);
      body.appendChild(mediaSlot);

      const mainCol = document.createElement("div");
      mainCol.className = "pak-card-main";

      const header = document.createElement("div");
      header.className = "pak-card-header";

      const titleGroup = document.createElement("div");
      titleGroup.className = "pak-card-title-group";

      const titleEl = document.createElement("h3");
      titleEl.className = "pak-card-title";
      titleEl.textContent = mod.name;

      const fileChip = document.createElement("span");
      fileChip.className = "pak-file-chip";
      fileChip.textContent = mod.pakFilename;

      titleGroup.appendChild(titleEl);
      titleGroup.appendChild(fileChip);

      const badge = document.createElement("span");
      if (isDownloading) {
        badge.className = "pak-status-badge badge-downloading";
        setLabelWithDots(badge, "処理中", "is-sm");
      } else if (state.isVerifyingPaks) {
        badge.className = "pak-status-badge badge-verifying";
        setLabelWithDots(badge, "検証中", "is-sm");
      } else {
        badge.className = "pak-status-badge badge-" + effectiveStatusClass;
        badge.textContent = pakStatusLabel(mod.status);
      }

      header.appendChild(titleGroup);
      header.appendChild(badge);
      mainCol.appendChild(header);

      const desc = document.createElement("p");
      desc.className = "pak-card-desc";
      desc.textContent = mod.description;
      mainCol.appendChild(desc);

      const metaRow = document.createElement("div");
      metaRow.className = "pak-meta-row";

      const hashEl = document.createElement("span");
      hashEl.className = "pak-hash-preview";
      hashEl.title = "期待 SHA-512: " + mod.expectedSha512;
      const sizeSuffix =
        typeof mod.installedBytes === "number" ? " (" + formatBytes(mod.installedBytes) + ")" : "";
      hashEl.textContent = "SHA-512: " + formatShortSha512(mod.expectedSha512) + sizeSuffix;

      const detailEl = document.createElement("span");
      detailEl.className = "pak-detail-text" + (mod.needsAttention ? " is-error" : "");
      detailEl.textContent = mod.statusDetail;

      metaRow.appendChild(hashEl);
      metaRow.appendChild(detailEl);
      mainCol.appendChild(metaRow);

      body.appendChild(mainCol);
      card.appendChild(body);

      if (progress && isDownloading) {
        const progBox = document.createElement("div");
        progBox.className = "pak-progress-box";

        const track = document.createElement("div");
        track.className = "pak-progress-track";
        const fill = document.createElement("div");
        const hasPercent = typeof progress.percent === "number";
        fill.className = "pak-progress-fill" + (hasPercent ? "" : " is-indeterminate");
        if (hasPercent) {
          fill.style.width = Math.max(0, Math.min(100, progress.percent)) + "%";
        }
        track.appendChild(fill);

        const progMeta = document.createElement("div");
        progMeta.className = "pak-progress-meta";

        const stageEl = document.createElement("span");
        stageEl.className = "pak-progress-stage";
        stageEl.textContent = progress.message || "処理中...";

        const statsParts = [];
        if (hasPercent) {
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

        const statsEl = document.createElement("span");
        statsEl.className = "pak-progress-stats";
        statsEl.textContent = statsParts.join(" ・ ");

        progMeta.appendChild(stageEl);
        progMeta.appendChild(statsEl);

        progBox.appendChild(track);
        progBox.appendChild(progMeta);
        card.appendChild(progBox);
      }

      const actions = document.createElement("div");
      actions.className = "pak-card-actions";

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
          repairBtn.disabled = !overview.gameRootValid;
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
        dlBtn.disabled = !overview.gameRootValid || !mod.downloadConfigured;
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
        reverifyBtn.disabled = Boolean(state.isVerifyingPaks);
        if (state.isVerifyingPaks) {
          setLabelWithDots(reverifyBtn, "検証中", "is-sm");
        } else {
          reverifyBtn.textContent = "再検証";
        }
        reverifyBtn.addEventListener("click", function () {
          refreshPakModsStatus(true);
        });
        actions.appendChild(reverifyBtn);

        if (mod.installed) {
          const delBtn = document.createElement("button");
          delBtn.type = "button";
          delBtn.className = "nb-btn nb-btn-red";
          delBtn.textContent = "削除";
          delBtn.addEventListener("click", function () {
            openPakDeleteModal(mod);
          });
          actions.appendChild(delBtn);
        }
      }

      card.appendChild(actions);
      frag.appendChild(card);
    });

    els.pakModList.appendChild(frag);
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
      const signaled = await invokeCmd("cancel_pak_mod_download", { modId: modId });
      if (signaled) {
        showToast("ダウンロードのキャンセルを要求しました。", "warn");
      }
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
   * タイトルバー領域の単一左クリックドラッグを許可し、ダブルクリック最大化を遮断する。
   * @param {HTMLElement | null} el ドラッグ対象ヘッダー要素
   */
  function bindHeaderDragGuard(el) {
    if (!el) {
      return;
    }
    el.addEventListener("mousedown", function (event) {
      if (event.target && event.target.closest && event.target.closest("button, input, a, .window-controls")) {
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

    if (els.footerLicenseBtn) {
      els.footerLicenseBtn.addEventListener("click", function () {
        openLicenseModal();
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
      if (
        els.pakImageModalBackdrop &&
        els.pakImageModalBackdrop.classList.contains("is-open")
      ) {
        closePakImageModal();
        return;
      }
      if (
        els.pakDeleteModalBackdrop &&
        els.pakDeleteModalBackdrop.classList.contains("is-open")
      ) {
        closePakDeleteModal();
        return;
      }
      if (
        els.licenseModalBackdrop &&
        els.licenseModalBackdrop.classList.contains("is-open")
      ) {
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

    const tabBtns = document.querySelectorAll(".nav-tab");
    for (let t = 0; t < tabBtns.length; t++) {
      tabBtns[t].addEventListener("click", function () {
        const targetTab = this.getAttribute("data-tab");
        if (targetTab === "launch" || targetTab === "pak_mods") {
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

    els.exePathInput.addEventListener("input", function () {
      state.config.exePath = els.exePathInput.value;
      scheduleSaveConfig();
    });

    els.exePathInput.addEventListener("blur", function () {
      persistConfigNow();
    });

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

    els.pickExeBtn.addEventListener("click", async function () {
      try {
        const selected = await invokeCmd("pick_exe_file");
        if (selected) {
          state.config.exePath = selected;
          els.exePathInput.value = selected;
          await persistConfigNow();
          showToast("実行ファイルを設定しました。", "success");
        }
      } catch (err) {
        showToast("ファイル選択エラー: " + String(err), "error");
      }
    });

    els.autoDetectExeBtn.addEventListener("click", async function () {
      try {
        const res = await invokeCmd("auto_detect_exe");
        if (res && res.found) {
          state.config.exePath = res.found;
          els.exePathInput.value = res.found;
          await persistConfigNow();
          showToast("実行ファイルを自動検出しました。", "success");
        } else {
          showToast("実行ファイルが見つかりませんでした。「参照」から指定してください。", "warn");
        }
      } catch (err) {
        showToast("自動検出エラー: " + String(err), "error");
      }
    });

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
        state.process = proc;
        showToast("ゲームを起動しました (PID: " + proc.pid + ")", "success");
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

    els.terminateBtn.addEventListener("click", async function () {
      try {
        const proc = await invokeCmd("terminate_game");
        state.process = proc;
        renderProcessStatus();
        showToast("ゲームプロセスを終了しました。", "warn");
      } catch (err) {
        showToast("強制終了エラー: " + String(err), "error");
      }
    });

    const filterBtns = document.querySelectorAll(".filter-chip");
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

    els.copyLogBtn.addEventListener("click", async function () {
      const text = state.logs
        .map(function (l) {
          return "[" + l.timestamp + "] [" + l.level + "] [" + l.category + "] " + l.source + ": " + l.message;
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

    els.clearLogBtn.addEventListener("click", async function () {
      state.logs = [];
      renderLogs();
      if (hasTauri()) {
        try {
          await invokeCmd("clear_logs");
        } catch (_) {}
      }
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
      await window.__TAURI__.event.listen("launcher://log", function (event) {
        if (event && event.payload) {
          pushLog(event.payload);
        }
      });

      await window.__TAURI__.event.listen("launcher://status", function (event) {
        if (event && event.payload) {
          state.process = event.payload;
          state.isLaunching = event.payload.status === "injecting";
          renderProcessStatus();
        }
      });

      await window.__TAURI__.event.listen("launcher://pak-mod-progress", function (event) {
        if (event && event.payload && event.payload.modId) {
          const ev = event.payload;
          state.pakProgress[ev.modId] = ev;
          if (
            ev.stage === "completed" ||
            ev.stage === "cancelled" ||
            ev.stage === "failed"
          ) {
            delete state.pakBusy[ev.modId];
          }
          renderPakModsSection();
        }
      });

      state.isVerifyingPaks = true;
      renderPakModsSection();

      const initial = await invokeCmd("get_initial_state");
      applyStatePayload(initial, true);
      refreshPakModsStatus(false);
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

  init();
})();
