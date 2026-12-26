/**
 * @fileoverview DH_ServerLauncher 共有フロントエンド状態および O(1) 参照インデックス管理。
 */

/** アプリケーション全体で共有するフロントエンド状態。 */
export const state = {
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
  wikiUrl: "",
  isOpeningWiki: false,
  appVersion: "",
  updateCheckResult: null,
  updateModalMode: "idle",
  updateErrorMessage: "",
  updateOpenedByAutoPrompt: false,
  pendingCheckManual: false,
  updateCheckDismissed: false,
  isCheckingUpdate: false,
  isApplyingUpdate: false,
  applyingUpdateChannel: null,
};

/**
 * MOD カタログおよびステータス定義の O(1) 参照用 Map インデックスを再構築する。
 */
export function rebuildLookupIndices() {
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
 * ステータス属性キーに対応する仕様定義を O(1) で取得する。
 * @param {string} propValue ステータス属性キー
 * @returns {{value: string, label: string, isToggle: boolean} | null} 仕様定義（未存在時は null）
 */
export function findStatusSpec(propValue) {
  return state.statusSpecByValue.get(propValue) || null;
}

/**
 * サーバー単体 MOD を ID から O(1) で検索する。
 * @param {string} modId MOD 識別子
 * @returns {Record<string, any> | null} MOD 定義（未存在時は null）
 */
export function findServerModById(modId) {
  return state.serverModById.get(modId) || null;
}

/**
 * サーバー単体 MOD をメニュー番号から O(1) で検索する。
 * @param {number} num メニュー番号
 * @returns {Record<string, any> | null} MOD 定義（未存在時は null）
 */
export function findServerModByNumber(num) {
  return state.serverModByNumber.get(num) || null;
}
