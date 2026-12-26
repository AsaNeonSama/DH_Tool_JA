/**
 * @fileoverview 実行ファイルパス管理、内蔵 DLL パッチ選択、設定保存およびゲーム起動・終了制御。
 */

import { MAX_LOG_ENTRIES, SAVE_DEBOUNCE_MS } from "./constants.js";
import {
  state,
  ensureBuiltinConfig,
  countEnabledBuiltins,
  isLaunchBusyStatus,
} from "./state.js";
import { els } from "./dom.js";
import { hasTauri, invokeCmd } from "./ipc.js";
import { showToast } from "./ui-widgets.js";
import { renderLogs } from "./logs.js";
import { renderPakModsSection, refreshPakModsStatus } from "./mods.js";

// ==================== Steam 確認モーダル文言定数 ====================

/** バックエンドが Steam 確認モーダル表示を要求する際の構造化エラー接頭辞。 */
const STEAM_CONFIRM_REQUIRED_PREFIX = "STEAM_CONFIRM_REQUIRED:";

/**
 * Steam 未準備状態ごとの確認モーダル表示文言定義。
 * @type {Record<string, { title: string, lead: string, note: string, confirmLabel: string }>}
 */
const STEAM_PROMPT_COPY = {
  not_running: {
    title: "Steam が起動していません",
    lead: "Dread Hunger をプレイするには、Steam の起動およびログインが必要です。",
    note: "「Steam を起動する」を押すと、このランチャーから Steam を起動し、ログイン完了後に自動でゲームを開始します。手動で Steam を起動してから再度お試しいただくこともできます。",
    confirmLabel: "Steam を起動する",
  },
  waiting_for_login: {
    title: "Steam にログインされていません",
    lead: "Steam は起動していますが、アカウントへのログインが完了していません。",
    note: "Steam ウィンドウでログインを完了してください。「ログイン完了を待機する」を押すと、ログイン完了後に自動でゲームを開始します。",
    confirmLabel: "ログイン完了を待機する",
  },
  starting: {
    title: "Steam が起動中です",
    lead: "Steam は現在起動・初期化中です。準備が完了するまでゲームを開始できません。",
    note: "「起動完了を待機する」を押すと、Steam の準備完了後に自動でゲームを開始します。閉じて少し待ってから再度お試しいただくこともできます。",
    confirmLabel: "起動完了を待機する",
  },
};

// ==================== 起動・設定描画および永続化関数 ====================

/**
 * 実行ファイルパス入力欄と存在確認バッジを描画する。
 */
export function renderExeSection() {
  if (els.exePathInput && document.activeElement !== els.exePathInput) {
    els.exePathInput.value = state.config.exePath || "";
  }
  if (els.exeStatusPill) {
    const ok = Boolean(state.statuses.exeExists);
    els.exeStatusPill.textContent = ok ? "検出済" : "未検出";
    els.exeStatusPill.className = "status-pill " + (ok ? "pill-ok" : "pill-missing");
  }
}

/**
 * 内蔵パッチ選択カードの ON/OFF 表示状態を更新する。
 * @param {HTMLElement | null} btn 対象カードボタン
 * @param {string} id 状態ピル識別子
 * @param {boolean} active 有効状態
 */
export function updateBuiltinTile(btn, id, active) {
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
export function renderBuiltinSection() {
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
export function computeLaunchModeLabel() {
  const builtinEnabled = countEnabledBuiltins();
  if (builtinEnabled === 0) {
    return "通常起動 (内蔵MOD無効)";
  }
  return "内蔵DLL (" + builtinEnabled + "件 / Frida未使用)";
}

/**
 * ヘッダーステータス、プロセス詳細、起動・強制終了ボタンの状態を描画する。
 */
export function renderProcessStatus() {
  if (els.launchModeBadge) {
    els.launchModeBadge.textContent = computeLaunchModeLabel();
  }

  const p = state.process || {};
  const st = p.status || "idle";
  if (els.headerStatusBadge) {
    els.headerStatusBadge.className = "badge badge-status status-" + st;
  }

  if (st === "starting_steam") {
    if (els.headerStatusBadge) {
      els.headerStatusBadge.textContent = "Steam起動中...";
    }
    if (els.processDetailText) {
      els.processDetailText.textContent =
        p.statusDetail || "Steam を起動しています...";
    }
    if (els.launchBtn) {
      els.launchBtn.classList.add("is-sending");
      els.launchBtn.disabled = true;
    }
    if (els.launchBtnLabel) {
      els.launchBtnLabel.textContent = "ゲーム起動";
    }
    if (els.terminateBtn) {
      els.terminateBtn.textContent = state.isCancellingLaunch
        ? "キャンセル中..."
        : "キャンセル";
      els.terminateBtn.disabled = Boolean(state.isCancellingLaunch);
    }
  } else if (st === "injecting") {
    if (els.headerStatusBadge) {
      els.headerStatusBadge.textContent = "起動中...";
    }
    if (els.processDetailText) {
      els.processDetailText.textContent =
        p.statusDetail || "内蔵DLL展開・OEP注入中...";
    }
    if (els.launchBtn) {
      els.launchBtn.classList.add("is-sending");
      els.launchBtn.disabled = true;
    }
    if (els.launchBtnLabel) {
      els.launchBtnLabel.textContent = "ゲーム起動";
    }
    if (els.terminateBtn) {
      els.terminateBtn.textContent = "強制終了";
      els.terminateBtn.disabled = true;
    }
  } else if (st === "running") {
    const pidLabel = p.pid ? "PID: " + p.pid : "稼働中";
    if (els.headerStatusBadge) {
      els.headerStatusBadge.textContent = "起動中 (" + pidLabel + ")";
    }
    if (els.processDetailText) {
      els.processDetailText.textContent = "起動中 (" + pidLabel + ")";
    }
    if (els.launchBtn) {
      els.launchBtn.classList.remove("is-sending");
      els.launchBtn.disabled = true;
    }
    if (els.launchBtnLabel) {
      els.launchBtnLabel.textContent = "ゲーム起動中";
    }
    if (els.terminateBtn) {
      els.terminateBtn.textContent = "強制終了";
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
      els.terminateBtn.textContent = "強制終了";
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
      els.terminateBtn.textContent = "強制終了";
      els.terminateBtn.disabled = true;
    }
  }
}

/**
 * ランチャー画面のすべての UI セクションを一括で再描画する。
 */
export function renderAll() {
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
export function applyStatePayload(payload, hydrateLogs) {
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
  if (payload.process) {
    state.process = payload.process;
    state.isLaunching = isLaunchBusyStatus(payload.process.status);
    if (payload.process.status !== "starting_steam") {
      state.isCancellingLaunch = false;
    }
  }
  if (hydrateLogs && Array.isArray(payload.logs)) {
    state.logs = payload.logs.slice(-MAX_LOG_ENTRIES);
  }
  if (payload.wikiUrl) {
    state.wikiUrl = String(payload.wikiUrl);
    if (els.footerWikiBtn) {
      els.footerWikiBtn.title = "公式日本語ガイド Wiki をブラウザで開く (" + state.wikiUrl + ")";
    }
  }
  if (payload.version) {
    state.appVersion = String(payload.version);
    if (els.footerVersion) {
      els.footerVersion.textContent = "DH_ClientLauncher v" + state.appVersion;
    }
  }
  renderAll();
}

/**
 * EOS 修復 DLL の ON/OFF を切り替え、設定を即時保存する。
 */
export function toggleBuiltinEosFix() {
  const b = ensureBuiltinConfig();
  b.eosFix = !b.eosFix;
  persistConfigNow();
}

/**
 * UE デバッグコンソール DLL の ON/OFF を切り替え、設定を即時保存する。
 */
export function toggleBuiltinConsole() {
  const b = ensureBuiltinConfig();
  b.clientConsole = !b.clientConsole;
  persistConfigNow();
}

/**
 * 自有音声クライアント (音声チャット) の ON/OFF を切り替え、設定を即時保存する。
 */
export function toggleBuiltinVoice() {
  const b = ensureBuiltinConfig();
  b.voiceChat = !b.voiceChat;
  persistConfigNow();
}

/**
 * 編集中の設定ドラフトをバックエンドへ即時同期し、EXE 存在判定を更新する。
 */
export function syncDraftImmediate() {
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
export function scheduleSaveConfig() {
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
export async function persistConfigNow() {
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
 * Steam 未起動・未ログイン時の確認モーダルを状態に応じた文言で開く。
 * @param {string} steamStatus バックエンドから返却された Steam 状態種別
 */
export function openSteamPromptModal(steamStatus) {
  if (!els.steamPromptModalBackdrop) {
    return;
  }
  const copy = STEAM_PROMPT_COPY[steamStatus] || STEAM_PROMPT_COPY.not_running;
  if (els.steamPromptModalTitle) {
    els.steamPromptModalTitle.textContent = copy.title;
  }
  if (els.steamPromptLead) {
    els.steamPromptLead.textContent = copy.lead;
  }
  if (els.steamPromptNote) {
    els.steamPromptNote.textContent = copy.note;
  }
  if (els.steamPromptConfirmBtn) {
    els.steamPromptConfirmBtn.textContent = copy.confirmLabel;
  }
  els.steamPromptModalBackdrop.classList.add("is-open");
  els.steamPromptModalBackdrop.setAttribute("aria-hidden", "false");
}

/**
 * Steam 起動確認モーダルを閉じる。
 */
export function closeSteamPromptModal() {
  if (!els.steamPromptModalBackdrop) {
    return;
  }
  els.steamPromptModalBackdrop.classList.remove("is-open");
  els.steamPromptModalBackdrop.setAttribute("aria-hidden", "true");
}

/**
 * ゲーム本体を起動・注入する。`allowSteamLaunch` が true の場合のみ Steam 起動または待機を許可する。
 * @param {boolean} allowSteamLaunch ユーザー確認済みで Steam 起動・待機を許可するか
 */
async function executeGameLaunch(allowSteamLaunch) {
  if (
    state.isLaunching ||
    state.process.status === "running" ||
    isLaunchBusyStatus(state.process.status)
  ) {
    return;
  }
  state.isLaunching = true;
  state.isCancellingLaunch = false;
  state.process.status = "injecting";
  state.process.statusDetail = null;
  renderProcessStatus();
  let deferredSteamPromptStatus = null;
  try {
    const proc = await invokeCmd("launch_game", {
      allowSteamLaunch: Boolean(allowSteamLaunch),
    });
    if (proc) {
      state.process = proc;
    }
    const pidText = proc && proc.pid !== undefined ? proc.pid : "不明";
    showToast("ゲームを起動しました (PID: " + pidText + ")", "success");
  } catch (err) {
    const errText = String(err);
    if (errText.startsWith(STEAM_CONFIRM_REQUIRED_PREFIX)) {
      deferredSteamPromptStatus =
        errText.slice(STEAM_CONFIRM_REQUIRED_PREFIX.length).trim() || "not_running";
    } else if (errText.includes("キャンセル")) {
      showToast(errText, "warn");
    } else {
      showToast("起動失敗: " + errText, "error");
    }
    try {
      const synced = await invokeCmd("get_process_status");
      if (synced) {
        state.process = synced;
      } else {
        state.process.status = "idle";
        state.process.statusDetail = null;
      }
    } catch (_) {
      state.process.status = "idle";
      state.process.statusDetail = null;
    }
  } finally {
    state.isLaunching = isLaunchBusyStatus(state.process.status);
    state.isCancellingLaunch = false;
    renderProcessStatus();
  }
  if (deferredSteamPromptStatus) {
    openSteamPromptModal(deferredSteamPromptStatus);
  }
}

// ==================== 起動・設定イベント登録 ====================

/**
 * 実行ファイル操作、内蔵パッチ選択、ゲーム起動および強制終了ボタンのイベントを登録する。
 */
export function bindLaunchEvents() {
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
        state.isCheckingSteam ||
        state.process.status === "running" ||
        isLaunchBusyStatus(state.process.status)
      ) {
        return;
      }
      state.isCheckingSteam = true;
      let shouldLaunchImmediately = false;
      let promptSteamStatus = null;
      try {
        const saved = await invokeCmd("save_config", { config: state.config });
        applyStatePayload(saved, false);
        if (
          state.process.status === "running" ||
          isLaunchBusyStatus(state.process.status)
        ) {
          return;
        }
        if (!state.statuses.exeExists) {
          shouldLaunchImmediately = true;
        } else {
          const steam = await invokeCmd("check_steam_status");
          if (steam && steam.status && steam.status !== "ready") {
            promptSteamStatus = steam.status;
          } else {
            shouldLaunchImmediately = true;
          }
        }
      } catch (err) {
        showToast("起動前確認エラー: " + String(err), "error");
      } finally {
        state.isCheckingSteam = false;
      }

      if (promptSteamStatus) {
        openSteamPromptModal(promptSteamStatus);
      } else if (shouldLaunchImmediately) {
        await executeGameLaunch(false);
      }
    });
  }

  if (els.steamPromptCloseBtn) {
    els.steamPromptCloseBtn.addEventListener("click", closeSteamPromptModal);
  }

  if (els.steamPromptCancelBtn) {
    els.steamPromptCancelBtn.addEventListener("click", closeSteamPromptModal);
  }

  if (els.steamPromptModalBackdrop) {
    els.steamPromptModalBackdrop.addEventListener("click", function (event) {
      if (event.target === els.steamPromptModalBackdrop) {
        closeSteamPromptModal();
      }
    });
  }

  if (els.steamPromptConfirmBtn) {
    els.steamPromptConfirmBtn.addEventListener("click", async function () {
      closeSteamPromptModal();
      await executeGameLaunch(true);
    });
  }

  if (els.terminateBtn) {
    els.terminateBtn.addEventListener("click", async function () {
      if (state.process.status === "starting_steam") {
        if (state.isCancellingLaunch) {
          return;
        }
        state.isCancellingLaunch = true;
        renderProcessStatus();
        try {
          const cancelled = await invokeCmd("cancel_launch");
          if (!cancelled) {
            state.isCancellingLaunch = false;
            try {
              const synced = await invokeCmd("get_process_status");
              if (synced) {
                state.process = synced;
                state.isLaunching = isLaunchBusyStatus(synced.status);
              }
            } catch (_) {
              // 状態再同期失敗時は現在の描画を維持する
            }
            renderProcessStatus();
          }
        } catch (err) {
          state.isCancellingLaunch = false;
          renderProcessStatus();
          showToast("キャンセルエラー: " + String(err), "error");
        }
        return;
      }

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
}
