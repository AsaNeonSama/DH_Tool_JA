/**
 * @fileoverview DH_ServerLauncher フロントエンド共通定数・入力 ID 一覧・対応表定義。
 */

/** UI ドラフトを保存する localStorage キー。 */
export const DRAFT_STORAGE_KEY = "dh_server_launcher_ui_draft_v1";
/** UI ドラフト IPC 同期のデバウンス時間 (ms)。 */
export const DRAFT_SYNC_DEBOUNCE_MS = 120;
/** 次回ラウンド設定自動反映のデバウンス時間 (ms)。 */
export const PLAN_SYNC_DEBOUNCE_MS = 300;
/** トースト通知の自動非表示時間 (ms)。 */
export const TOAST_AUTO_DISMISS_MS = 4200;
/** トースト退場アニメーション完了待ちフォールバック時間 (ms)。 */
export const TOAST_LEAVE_FALLBACK_MS = 260;
/** 管理者コンソールログの最大保持件数。 */
export const MAX_CONSOLE_LOGS = 300;
/** サーバー稼働イベントログの最大保持件数。 */
export const MAX_SERVER_LOGS = 400;

/** 許可されたメインタブ識別子集合。 */
export const VALID_TABS = new Set(["console", "mods", "monitor", "settings"]);
/** コンソールログ空時のプレースホルダー文言。 */
export const CONSOLE_LOG_EMPTY_TEXT = "コンソールから送信した操作ログがここにリアルタイム表示されます。";
/** サーバーログ空時のプレースホルダー文言。 */
export const SERVER_LOG_EMPTY_TEXT = "サーバー起動・ウォッチドッグ・再起動イベントがここに表示されます。";
/** キャンセル不可とみなす自動更新ステージ集合。 */
export const NON_CANCELLABLE_UPDATE_STAGES = new Set(["verifying", "applying", "restarting"]);

/** 管理者コンソール命令種別と実行コマンド接頭辞の対応表。 */
export const COMMAND_PREFIX_MAP = Object.freeze({
  summon: "summon",
  isThrall: "setisthrall",
  spellCharge: "setspellcharge",
  blizzardIntensity: "setblizzardintensity",
  slomo: "slomo",
  god: "god",
  endMatch: "endmatch",
});

/** ストレージ容量プリセットの短縮表示ラベル対応表。 */
export const STORAGE_PRESET_SHORT_LABELS = Object.freeze({
  "10": "10 (通常)",
  "20": "20 (2倍)",
  "30": "30 (3倍)",
});

/** 試合ルールの既定値セット。 */
export const DEFAULT_MATCH_SETTINGS = Object.freeze({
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
export const PHASE_LABELS = Object.freeze({
  launching: "起動・注入中",
  running: "稼働中",
  countdown: "再起動待機中",
  restarting: "再起動中",
  stopping: "停止処理中",
});

/** サーバー稼働フェーズ識別子とステータスピル CSS クラスの対応表。 */
export const PHASE_PILL_CLASSES = Object.freeze({
  launching: "is-launching",
  running: "is-running",
  countdown: "is-countdown",
  restarting: "is-restarting",
  stopping: "is-stopping",
});

/** 変更イベントで即時同期する管理者コンソール入力要素 ID 一覧。 */
export const CONSOLE_CHANGE_INPUT_IDS = Object.freeze([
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
export const CONSOLE_TEXT_INPUT_IDS = Object.freeze([
  "conCustomTarget",
  "conRawCommand",
  "conStatusNumber",
]);

/** 入力イベントでデバウンス同期する基本設定入力 ID 一覧。 */
export const CONFIG_TEXT_INPUT_IDS = Object.freeze([
  "cfgShippingExe",
  "cfgPort1",
  "cfgPort2",
  "cfgPatchPort",
  "cfgRestartWait",
]);

/** 試合ルール数値入力要素 ID 一覧。 */
export const RULE_INPUT_IDS = Object.freeze([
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
export const NB_SELECT_CONFIG = Object.freeze({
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
export const NB_SELECT_CHEVRON_SVG =
  '<svg viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">' +
  '<path d="M2.5 5.25L8 11.25L13.5 5.25" stroke="currentColor" stroke-width="2.8" stroke-linecap="square" stroke-linejoin="miter"/>' +
  "</svg>";
