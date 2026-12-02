/**
 * @fileoverview DH_ClientLauncher 全体で使用する定数および状態ラベル定義。
 */

// ==================== 定数定義 ====================

/** フロントエンドで保持するログ件数の上限。 */
export const MAX_LOG_ENTRIES = 600;
/** 実行ファイルパス編集時の自動保存デバウンス時間 (ms)。 */
export const SAVE_DEBOUNCE_MS = 220;
/** トースト通知の自動非表示時間 (ms)。 */
export const TOAST_AUTO_DISMISS_MS = 3600;
/** トースト退場アニメーション完了待ちフォールバック時間 (ms)。 */
export const TOAST_LEAVE_FALLBACK_MS = 260;
/** ログ表示設定を保存する localStorage キー。 */
export const VIEW_PREFS_STORAGE_KEY = "dh_client_launcher_view_prefs_v1";
/** 既定のゲームクライアント実行ファイル相対パス。 */
export const DEFAULT_EXE_PATH = "./DreadHunger/Binaries/Win64/DreadHunger-Win64-Shipping.exe";
/** モックプレビュー描画用の SVG 名前空間 URI。 */
export const SVG_NS = "http://www.w3.org/2000/svg";
/** 許可されたログフィルター種別集合。 */
export const VALID_LOG_FILTERS = new Set(["ALL", "DLL", "PAK", "ERR"]);
/** 許可された画面タブ識別子集合。 */
export const VALID_TABS = new Set(["launch", "pak_mods"]);
/** ダウンロード終了とみなす PAK 進捗ステージ集合。 */
export const TERMINAL_PAK_STAGES = new Set(["completed", "cancelled", "failed"]);
/** キャンセル不可とみなす自動更新ステージ集合。 */
export const NON_CANCELLABLE_UPDATE_STAGES = new Set(["applying", "restarting", "verifying"]);
/** PAK MOD 状態コードと日本語バッジ文言の対応表。 */
export const PAK_STATUS_LABELS = Object.freeze({
  verified: "検証済み",
  not_installed: "未導入",
  hash_mismatch: "SHA-512 一致しません",
  sig_mismatch: "署名修復が必要",
  url_unconfigured: "配布URL未設定",
  game_path_invalid: "ゲームパス未検出",
});
