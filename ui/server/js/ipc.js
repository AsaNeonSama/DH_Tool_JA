/**
 * @fileoverview Tauri v2 バックエンド IPC コマンド呼び出しおよびイベント購読ブリッジ。
 */

/** Tauri グローバルブリッジ参照。 */
const tauriGlobal = window.__TAURI__;
/** Tauri バックエンドコマンド呼び出し関数。 */
const invoke = tauriGlobal && tauriGlobal.core ? tauriGlobal.core.invoke : null;
/** Tauri バックエンドイベント購読関数。 */
const listen = tauriGlobal && tauriGlobal.event ? tauriGlobal.event.listen : null;

/**
 * Tauri バックエンドの IPC コマンドを呼び出す。
 * @param {string} cmd コマンド名
 * @param {Record<string, unknown>} [args] 引数オブジェクト
 * @returns {Promise<any>} コマンド実行結果
 */
export async function callBackend(cmd, args) {
  if (!invoke) {
    throw new Error("Tauri IPC が初期化されていません");
  }
  return await invoke(cmd, args || {});
}

/**
 * Tauri バックエンドの IPC コマンドを失敗無視のベストエフォートで呼び出す。
 * @param {string} cmd コマンド名
 * @param {Record<string, unknown>} [args] 引数オブジェクト
 */
export function invokeBackendSilent(cmd, args) {
  if (!invoke) return;
  invoke(cmd, args || {}).catch(function () {});
}

/**
 * Tauri IPC コマンド関数が利用可能かどうかを返す。
 * @returns {boolean} 利用可能な場合 true
 */
export function hasBackendInvoke() {
  return Boolean(invoke);
}

/**
 * Tauri バックエンドイベントを購読する（イベントブリッジ未初期化時は何もしない）。
 * @param {string} eventName イベント名
 * @param {(ev: { payload?: any }) => void} handler イベントハンドラー
 * @returns {Promise<(() => void) | null>} 購読解除関数（未初期化時は null）
 */
export async function listenBackend(eventName, handler) {
  if (!listen) return null;
  return await listen(eventName, handler);
}
