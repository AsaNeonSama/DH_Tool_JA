/**
 * @fileoverview 実行ファイルパス管理、内蔵 DLL パッチ選択、設定保存およびゲーム起動・終了制御。
 */

import { MAX_LOG_ENTRIES, SAVE_DEBOUNCE_MS } from "./constants.js";
import { state, ensureBuiltinConfig, countEnabledBuiltins } from "./state.js";
import { els } from "./dom.js";
import { hasTauri, invokeCmd } from "./ipc.js";
import { showToast } from "./ui-widgets.js";
import { renderLogs } from "./logs.js";
import { renderPakModsSection, refreshPakModsStatus } from "./mods.js";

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
    state.isLaunching = payload.process.status === "injecting";
  }
  if (hydrateLogs && Array.isArray(payload.logs)) {
    state.logs = payload.logs.slice(-MAX_LOG_ENTRIES);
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
}
