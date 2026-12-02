/**
 * @fileoverview 日時・バイト数・速度・SHA-512・進捗統計の整形ヘルパー。
 */

import { PAK_STATUS_LABELS } from "./constants.js";

// ==================== 文字列・数値整形関数 ====================

/**
 * 数値を指定桁数のゼロ埋め文字列へ整形する。
 * @param {number} n 対象数値
 * @param {number} [width] 桁数（既定 2）
 * @returns {string} ゼロ埋め済み文字列
 */
export function padZero(n, width) {
  return String(n).padStart(width || 2, "0");
}

/**
 * 現在時刻を `HH:MM:SS.mmm` 形式で整形する。
 * @returns {string} 整形済みタイムスタンプ文字列
 */
export function formatNow() {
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
 * バイト数を人間が読みやすい単位 (B / KB / MB / GB) へ整形する。
 * @param {number | null | undefined} bytes バイト数
 * @returns {string} 整形済みサイズ文字列
 */
export function formatBytes(bytes) {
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
export function formatSpeed(bps) {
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
export function formatShortSha512(hash) {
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
export function pakStatusLabel(status) {
  if (status && Object.prototype.hasOwnProperty.call(PAK_STATUS_LABELS, status)) {
    return PAK_STATUS_LABELS[status];
  }
  return status || "不明";
}

/**
 * ダウンロード進捗ペイロードの統計文字列（％・転送量・速度）を整形する。
 * @param {{ percent?: number | null, downloadedBytes?: number, totalBytes?: number | null, speedBps?: number } | null | undefined} progress 進捗情報
 * @returns {string} 整形済み統計文字列
 */
export function formatProgressStatsText(progress) {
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
