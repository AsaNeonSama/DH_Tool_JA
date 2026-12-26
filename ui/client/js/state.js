/**
 * @fileoverview DH_ClientLauncher の共有フロントエンド状態および内蔵パッチ設定補助。
 */

import { DEFAULT_EXE_PATH } from "./constants.js";

// ==================== 共有状態 ====================

/** アプリケーション全体で共有するフロントエンド状態。 */
export const state = {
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
  appVersion: "",
  wikiUrl: "",
  isOpeningWiki: false,
  updateCheckResult: null,
  updateModalMode: "idle",
  updateErrorMessage: "",
  updateOpenedByAutoPrompt: false,
  pendingCheckManual: false,
  updateCheckDismissed: false,
  isCheckingUpdate: false,
  isApplyingUpdate: false,
  applyingUpdateChannel: null,
  licenseText: null,
  process: {
    status: "idle",
    pid: null,
    exitCode: null,
    modeLabel: "内蔵DLL (2件 / Frida未使用)",
    statusDetail: null,
  },
  logs: [],
  visibleLogCount: 0,
  logFilter: "ALL",
  saveTimer: null,
  isCheckingSteam: false,
  isLaunching: false,
  isCancellingLaunch: false,
};

// ==================== 状態補助関数 ====================

/**
 * 指定されたプロセス状態が起動処理中 (Steam 起動待機または OEP 注入中) かどうかを判定する。
 * @param {string | null | undefined} status プロセス状態文字列
 * @returns {boolean} 起動処理中であれば true
 */
export function isLaunchBusyStatus(status) {
  return status === "injecting" || status === "starting_steam";
}

/**
 * `state.config.builtin` が未初期化の場合に既定値で補完して返す。
 * @returns {{ eosFix: boolean, clientConsole: boolean, voiceChat: boolean }} 内蔵パッチ設定
 */
export function ensureBuiltinConfig() {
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
export function countEnabledBuiltins() {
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
