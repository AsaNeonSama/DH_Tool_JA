/**
 * @fileoverview Tauri IPC コマンド呼び出しおよびイベント購読ラッパー。
 */

// ==================== Tauri IPC ブリッジ関数 ====================

/**
 * Tauri IPC コマンドブリッジが利用可能かを判定する。
 * @returns {boolean} Tauri 環境で実行中の場合 true
 */
export function hasTauri() {
  return Boolean(window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke);
}

/**
 * Tauri イベント購読ブリッジが利用可能かを判定する。
 * @returns {boolean} Tauri イベント API が利用可能な場合 true
 */
export function hasTauriEvent() {
  return Boolean(window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen);
}

/**
 * Tauri バックエンドコマンドを呼び出す。
 * @param {string} name コマンド名
 * @param {Record<string, unknown>} [args] 引数オブジェクト
 * @returns {Promise<any>} コマンド実行結果
 */
export async function invokeCmd(name, args) {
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
export async function listenEvent(eventName, handler) {
  if (!hasTauriEvent()) {
    return null;
  }
  return window.__TAURI__.event.listen(eventName, handler);
}
