/**
 * @fileoverview アプリ内ライセンス表示モーダルおよびランチャー更新確認モーダル（正式リリース / プレリリース対応）の制御。
 */

import { NON_CANCELLABLE_UPDATE_STAGES } from "./constants.js";
import {
  byId,
  formatUpdateBytes,
  onById,
  setLabelWithDots,
  setPlainText,
  setTextById,
  showToast,
} from "./dom.js";
import { callBackend, hasBackendInvoke } from "./ipc.js";
import { state } from "./state.js";

// ==================== 更新モーダル定数 ====================

/** 正式リリースチャネル識別子。 */
const UPDATE_CHANNEL_RELEASE = "release";
/** プレリリースチャネル識別子。 */
const UPDATE_CHANNEL_PRERELEASE = "prerelease";
/** モーダル外枠のアクセントトーン用クラス一覧。 */
const UPDATE_SHELL_TONE_CLASSES = ["is-update", "is-info", "is-loading", "is-error"];
/** ヘッダーキッカーのトーン用クラス一覧。 */
const UPDATE_KICKER_TONE_CLASSES = [
  "nb-modal-kicker-update",
  "nb-modal-kicker-info",
  "nb-modal-kicker-danger",
];
/** 進捗バーを閉じて終了扱いとする終端エラー・中断ステージ集合。 */
const TERMINAL_ERROR_UPDATE_STAGES = new Set(["failed", "cancelled"]);
/** リリース名から除去する UUIDv7 形式のプレリリース識別子パターン。 */
const PRERELEASE_UUID_SUFFIX_RE =
  /(?:[-.](?:pre|alpha|beta|rc)[.-][0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})/gi;
/** バージョン番号直後の一般的なプレリリースサフィックスパターン。 */
const PRERELEASE_TAG_SUFFIX_RE = /(\d)-(?:pre|alpha|beta|rc)(?:\.[0-9a-z.-]+)?/gi;

// ==================== 整形・表示補助関数 ====================

/**
 * バージョン文字列へ先頭 `v` を統一付与して完全表記へ整形する（ツールチップ用）。
 * @param {string | null | undefined} version バージョン文字列またはタグ名
 * @returns {string} `v` 接頭辞付きの完全バージョン文字列
 */
function formatFullVersionLabel(version) {
  const raw = typeof version === "string" ? version.trim() : "";
  if (!raw) {
    return "v?";
  }
  return raw.startsWith("v") || raw.startsWith("V") ? "v" + raw.slice(1) : "v" + raw;
}

/**
 * バージョン文字列からプレリリース・ビルド識別子を除去し、`vX.Y.Z` 形式のコア表記へ整形する。
 * @param {string | null | undefined} version バージョン文字列またはタグ名
 * @returns {string} `v` 接頭辞付きのコアバージョン表示
 */
function formatCoreVersionLabel(version) {
  const full = formatFullVersionLabel(version);
  if (full === "v?") {
    return full;
  }
  const core = full.slice(1).split(/[-+]/)[0].trim();
  return core ? "v" + core : full;
}

/**
 * リリースノート見出し用にタイトルから UUIDv7 等の冗長なプレリリース識別子を除去する。
 * コアバージョン表記のみと重複する場合は空文字を返す。
 * @param {string | null | undefined} releaseName リリース表示名
 * @param {string | null | undefined} tagName タグ名
 * @returns {string} 整形済み見出し文字列
 */
function formatReleaseSummaryName(releaseName, tagName) {
  const raw = typeof releaseName === "string" ? releaseName.trim() : "";
  if (!raw) {
    return "";
  }
  const cleaned = raw
    .replace(PRERELEASE_UUID_SUFFIX_RE, "")
    .replace(PRERELEASE_TAG_SUFFIX_RE, "$1")
    .replace(/\(\s*\)/g, "")
    .replace(/\s{2,}/g, " ")
    .replace(/[\s\-–—:|/]+$/g, "")
    .trim();
  if (!cleaned) {
    return "";
  }
  const coreTag = tagName ? formatCoreVersionLabel(tagName).toLowerCase() : "";
  const bareCleaned = cleaned.toLowerCase();
  if (coreTag && (bareCleaned === coreTag || bareCleaned === coreTag.slice(1))) {
    return "";
  }
  return cleaned;
}

/**
 * 展開されたリリースノートカードが固定高さスクロール領域内へ収まるよう滑らかにスクロールする。
 * @param {HTMLDetailsElement | null} detailsEl 展開状態が変化した details 要素
 */
function scrollOpenedNotesIntoView(detailsEl) {
  if (!detailsEl || !detailsEl.open) {
    return;
  }
  const scroller = detailsEl.closest(".update-channels-scroll");
  if (!scroller) {
    return;
  }
  const scrollerRect = scroller.getBoundingClientRect();
  const targetCard = detailsEl.closest(".update-channel-card") || detailsEl;
  const targetRect = targetCard.getBoundingClientRect();
  if (targetRect.bottom > scrollerRect.bottom) {
    scroller.scrollBy({
      top: targetRect.bottom - scrollerRect.bottom + 8,
      behavior: "smooth",
    });
  } else if (targetRect.top < scrollerRect.top) {
    scroller.scrollBy({
      top: targetRect.top - scrollerRect.top - 4,
      behavior: "smooth",
    });
  }
}

/**
 * リリース情報のメタ文字列（ファイル名・サイズ・公開日）を整形する。
 * @param {{ assetName?: string, assetSize?: number, publishedAt?: string } | null | undefined} info リリース情報
 * @returns {string} 整形済みメタ文字列
 */
function formatReleaseMeta(info) {
  if (!info) {
    return "";
  }
  const parts = [];
  if (info.assetName) {
    parts.push(info.assetName);
  }
  if (typeof info.assetSize === "number" && info.assetSize > 0) {
    parts.push(formatUpdateBytes(info.assetSize));
  }
  if (typeof info.publishedAt === "string" && info.publishedAt.length >= 10) {
    parts.push(info.publishedAt.slice(0, 10));
  }
  return parts.join(" ・ ");
}

/**
 * 更新モーダル内のインラインエラー・警告バナーを切り替える。
 * @param {string} message 表示メッセージ（空文字で非表示）
 * @param {"warn" | "error" | ""} variant スタイル種別
 */
function setUpdateInlineAlert(message, variant) {
  const alertEl = byId("updateInlineAlert");
  if (!alertEl) return;
  if (!message) {
    alertEl.style.display = "none";
    alertEl.textContent = "";
    alertEl.className = "update-inline-alert selectable";
    return;
  }
  alertEl.className =
    "update-inline-alert selectable " + (variant === "warn" ? "is-warn" : "is-error");
  alertEl.textContent = message;
  alertEl.style.display = "";
}

/**
 * 更新モーダルの外枠アクセント・キッカー・見出しを状態に応じて同期する。
 * @param {"update" | "info" | "loading" | "error"} tone トーン種別
 * @param {string} kickerText キッカー文字列
 * @param {string} titleText モーダルタイトル
 */
function syncUpdateModalChrome(tone, kickerText, titleText) {
  const shellEl = byId("updateModalShell");
  if (shellEl) {
    for (let i = 0; i < UPDATE_SHELL_TONE_CLASSES.length; i++) {
      shellEl.classList.remove(UPDATE_SHELL_TONE_CLASSES[i]);
    }
    shellEl.classList.add("is-" + tone);
  }
  const kickerEl = byId("updateModalKicker");
  if (kickerEl) {
    for (let i = 0; i < UPDATE_KICKER_TONE_CLASSES.length; i++) {
      kickerEl.classList.remove(UPDATE_KICKER_TONE_CLASSES[i]);
    }
    if (tone === "error") {
      kickerEl.classList.add("nb-modal-kicker-danger");
    } else if (tone === "update") {
      kickerEl.classList.add("nb-modal-kicker-update");
    } else {
      kickerEl.classList.add("nb-modal-kicker-info");
    }
    kickerEl.textContent = kickerText;
  }
  setTextById("updateModalTitle", titleText);
}

/**
 * 更新モーダル内の表示ビュー（確認中・エラー・結果）を切り替える。
 * @param {"loading" | "error" | "ready"} mode 表示モード
 */
function setUpdateModalViewMode(mode) {
  state.updateModalMode = mode;
  const loadingEl = byId("updateLoadingView");
  const errorEl = byId("updateErrorView");
  const readyEl = byId("updateReadyView");
  if (loadingEl) loadingEl.style.display = mode === "loading" ? "flex" : "none";
  if (errorEl) errorEl.style.display = mode === "error" ? "flex" : "none";
  if (readyEl) readyEl.style.display = mode === "ready" ? "flex" : "none";
}

/**
 * 更新モーダルのバックドロップを表示状態にする。
 */
function showUpdateModalBackdrop() {
  const updateBackdrop = byId("updateModalBackdrop");
  if (!updateBackdrop) return;
  state.updateCheckDismissed = false;
  updateBackdrop.classList.add("is-open");
  updateBackdrop.setAttribute("aria-hidden", "false");
}

/**
 * 正式リリースカードの表示内容を最新チェック結果から描画する。
 * @param {Record<string, any> | null | undefined} release 正式リリース情報
 * @param {boolean} currentIsPrerelease 現在の実行バイナリがプレリリースか
 * @param {boolean} openNotes 初期状態でリリースノートを展開するか
 */
function renderReleaseChannelCard(release, currentIsPrerelease, openNotes) {
  const hasRelease = Boolean(release);
  const cardEl = byId("updateReleaseCard");
  const bodyEl = byId("updateReleaseBody");
  const emptyEl = byId("updateReleaseEmpty");
  const statusEl = byId("updateReleaseStatusBadge");
  const btnEl = byId("btnUpdateReleaseApply");

  if (cardEl) {
    cardEl.classList.toggle("has-update", Boolean(hasRelease && release.isNewerThanCurrent));
    cardEl.classList.toggle("is-empty", !hasRelease);
  }
  if (bodyEl) bodyEl.style.display = hasRelease ? "" : "none";
  if (emptyEl) emptyEl.style.display = hasRelease ? "none" : "";

  if (!hasRelease) {
    if (statusEl) {
      statusEl.className = "update-card-status is-muted";
      statusEl.textContent = "未公開";
    }
    if (btnEl) {
      btnEl.style.display = "none";
      btnEl.dataset.defaultLabel = "";
      btnEl.dataset.canApply = "0";
    }
    return;
  }

  const summaryName = formatReleaseSummaryName(release.releaseName, release.tagName);
  const releaseVerEl = byId("updateReleaseVer");
  if (releaseVerEl) {
    releaseVerEl.textContent = formatCoreVersionLabel(release.version || release.tagName);
    releaseVerEl.title = formatFullVersionLabel(release.tagName || release.version);
  }
  setTextById("updateReleaseMeta", formatReleaseMeta(release));
  setTextById("updateReleaseName", summaryName);

  const notesEl = byId("updateReleaseNotesText");
  if (notesEl) {
    const notes = typeof release.releaseNotes === "string" ? release.releaseNotes.trim() : "";
    notesEl.textContent = notes || summaryName || "リリースノートは記載されていません。";
    notesEl.scrollTop = 0;
  }
  const detailsEl = byId("updateReleaseNotesDetails");
  if (detailsEl && "open" in detailsEl) {
    detailsEl.open = Boolean(openNotes);
  }

  let statusClass = "is-available";
  let statusText = "公開中の安定版";
  let btnClass = "nb-btn btn-cyan update-channel-btn";
  let btnLabel = "この正式版を適用";
  let canApply = true;

  if (release.isNewerThanCurrent) {
    statusClass = "is-upgrade";
    statusText = currentIsPrerelease ? "正式版へ更新推奨" : "更新あり";
    btnClass = "nb-btn btn-update-primary update-channel-btn";
    btnLabel = "正式版へ更新して再起動";
  } else if (release.isSameAsCurrent) {
    statusClass = "is-current";
    statusText = "適用中";
    btnClass = "nb-btn update-channel-btn";
    btnLabel = "適用済み";
    canApply = false;
  }

  if (statusEl) {
    statusEl.className = "update-card-status " + statusClass;
    statusEl.textContent = statusText;
  }
  if (btnEl) {
    btnEl.style.display = "";
    btnEl.className = btnClass;
    btnEl.dataset.defaultLabel = btnLabel;
    btnEl.dataset.canApply = canApply ? "1" : "0";
    setPlainText(btnEl, btnLabel);
  }
}

/**
 * テスト版（Pre-Release）カードの表示内容を最新チェック結果から描画する。
 * @param {Record<string, any> | null | undefined} prerelease プレリリース情報
 * @param {boolean} openNotes 初期状態でリリースノートを展開するか
 */
function renderPrereleaseChannelCard(prerelease, openNotes) {
  const hasPrerelease = Boolean(prerelease);
  const cardEl = byId("updatePrereleaseCard");
  const bodyEl = byId("updatePrereleaseBody");
  const emptyEl = byId("updatePrereleaseEmpty");
  const statusEl = byId("updatePrereleaseStatusBadge");
  const btnEl = byId("btnUpdatePrereleaseApply");

  if (cardEl) {
    cardEl.classList.toggle("has-update", Boolean(hasPrerelease && prerelease.isNewerThanCurrent));
    cardEl.classList.toggle("is-empty", !hasPrerelease);
  }
  if (bodyEl) bodyEl.style.display = hasPrerelease ? "" : "none";
  if (emptyEl) emptyEl.style.display = hasPrerelease ? "none" : "";

  if (!hasPrerelease) {
    if (statusEl) {
      statusEl.className = "update-card-status is-muted";
      statusEl.textContent = "なし";
    }
    if (btnEl) {
      btnEl.style.display = "none";
      btnEl.dataset.defaultLabel = "";
      btnEl.dataset.canApply = "0";
    }
    return;
  }

  const summaryName = formatReleaseSummaryName(prerelease.releaseName, prerelease.tagName);
  const prereleaseVerEl = byId("updatePrereleaseVer");
  if (prereleaseVerEl) {
    prereleaseVerEl.textContent = formatCoreVersionLabel(
      prerelease.version || prerelease.tagName
    );
    prereleaseVerEl.title = formatFullVersionLabel(prerelease.tagName || prerelease.version);
  }
  setTextById("updatePrereleaseMeta", formatReleaseMeta(prerelease));
  setTextById("updatePrereleaseName", summaryName);

  const notesEl = byId("updatePrereleaseNotesText");
  if (notesEl) {
    const notes = typeof prerelease.releaseNotes === "string" ? prerelease.releaseNotes.trim() : "";
    notesEl.textContent = notes || summaryName || "リリースノートは記載されていません。";
    notesEl.scrollTop = 0;
  }
  const detailsEl = byId("updatePrereleaseNotesDetails");
  if (detailsEl && "open" in detailsEl) {
    detailsEl.open = Boolean(openNotes);
  }

  let statusClass = "is-available";
  let statusText = "公開中のテスト版";
  let btnClass = "nb-btn update-channel-btn";
  let btnLabel = "この Pre-Release を適用";
  let canApply = true;

  if (prerelease.isSameAsCurrent) {
    statusClass = "is-current";
    statusText = "適用中";
    btnLabel = "適用済み";
    canApply = false;
  } else if (prerelease.isNewerThanCurrent) {
    statusClass = "is-pre-upgrade";
    statusText = "新しいテスト版";
    btnClass = "nb-btn btn-yellow update-channel-btn";
    btnLabel = "プレリリースへ更新";
  }

  if (statusEl) {
    statusEl.className = "update-card-status " + statusClass;
    statusEl.textContent = statusText;
  }
  if (btnEl) {
    btnEl.style.display = "";
    btnEl.className = btnClass;
    btnEl.dataset.defaultLabel = btnLabel;
    btnEl.dataset.canApply = canApply ? "1" : "0";
    setPlainText(btnEl, btnLabel);
  }
}

/**
 * 現在のチャネル適用ボタンの活性状態およびローディング表示を同期する。
 * @param {HTMLElement | null} btn 対象ボタン
 * @param {"release" | "prerelease"} channel チャネル種別
 * @param {boolean} busy 更新適用中か
 */
function syncChannelActionButton(btn, channel, busy) {
  if (!btn || btn.style.display === "none") return;
  const canApply = btn.dataset.canApply === "1";
  const isTarget = busy && state.applyingUpdateChannel === channel;
  if ("disabled" in btn) {
    btn.disabled = busy || !canApply;
  }
  btn.classList.toggle("is-updating", isTarget);
  if (isTarget) {
    setLabelWithDots(btn, "更新中", "is-sm");
  } else {
    setPlainText(btn, btn.dataset.defaultLabel || "");
  }
}

// ==================== モーダル制御関数 ====================

/**
 * コンパイル時に埋め込まれた公式日本語ガイド Wiki を既定のブラウザで開く。
 */
export async function openOfficialWiki() {
  if (state.isOpeningWiki) return;
  if (!hasBackendInvoke()) {
    showToast("Tauri IPC が初期化されていません", "warn");
    return;
  }
  const wikiBtn = byId("btnOpenWiki");
  state.isOpeningWiki = true;
  if (wikiBtn && "disabled" in wikiBtn) {
    wikiBtn.disabled = true;
  }
  try {
    await callBackend("open_wiki_url");
  } catch (err) {
    showToast("公式 Wiki を開けませんでした: " + String(err), "error");
  } finally {
    state.isOpeningWiki = false;
    if (wikiBtn && "disabled" in wikiBtn) {
      wikiBtn.disabled = false;
    }
  }
}

/**
 * ライセンス表示モーダルを閉じる。
 */
export function closeLicenseModal() {
  const licenseBackdrop = byId("licenseModalBackdrop");
  if (!licenseBackdrop) return;
  licenseBackdrop.classList.remove("is-open");
  licenseBackdrop.setAttribute("aria-hidden", "true");
}

/**
 * ライセンス表示モーダルを開き、初回のみ埋め込みライセンス本文を取得する。
 */
export async function openLicenseModal() {
  const licenseBackdrop = byId("licenseModalBackdrop");
  const licenseTextEl = byId("licenseModalText");
  const closeLicenseBtn = byId("btnCloseLicenseModal");
  if (!licenseBackdrop || !licenseTextEl) return;
  licenseBackdrop.classList.add("is-open");
  licenseBackdrop.setAttribute("aria-hidden", "false");
  if (state.licenseText === null) {
    licenseTextEl.textContent = "読み込み中...";
    try {
      state.licenseText = await callBackend("get_license_text");
    } catch (err) {
      licenseTextEl.textContent = "ライセンス情報の読み込みに失敗しました: " + String(err);
      return;
    }
  }
  licenseTextEl.textContent = state.licenseText;
  licenseTextEl.scrollTop = 0;
  if (closeLicenseBtn) closeLicenseBtn.focus();
}

/**
 * 自動更新モーダル内の全ボタン活性・ラベル状態を現在の確認・適用状態へ同期する。
 */
function syncUpdateModalButtons() {
  const applying = Boolean(state.isApplyingUpdate);
  const checking = Boolean(state.isCheckingUpdate && state.updateModalMode === "loading");
  const closeUpdateBtn = byId("btnCloseUpdateModal");
  const updateRetryBtn = byId("btnUpdateRetry");
  const updateLaterBtn = byId("btnUpdateLater");
  const updateCancelBtn = byId("btnUpdateCancel");

  if (closeUpdateBtn && "disabled" in closeUpdateBtn) {
    closeUpdateBtn.disabled = applying;
  }
  if (updateRetryBtn) {
    const showRetry = state.updateModalMode === "ready" || state.updateModalMode === "error";
    updateRetryBtn.style.display = showRetry && !applying ? "" : "none";
    if ("disabled" in updateRetryBtn) {
      updateRetryBtn.disabled = applying || checking;
    }
  }
  if (updateLaterBtn) {
    if ("disabled" in updateLaterBtn) {
      updateLaterBtn.disabled = applying;
    }
    updateLaterBtn.style.display = applying ? "none" : "";
    updateLaterBtn.textContent =
      state.updateModalMode === "ready" && state.updateOpenedByAutoPrompt
        ? "今は更新しない"
        : "閉じる";
  }
  if (updateCancelBtn) {
    updateCancelBtn.style.display = applying ? "" : "none";
    if (!applying && "disabled" in updateCancelBtn) {
      updateCancelBtn.disabled = false;
    }
  }

  syncChannelActionButton(byId("btnUpdateReleaseApply"), UPDATE_CHANNEL_RELEASE, applying);
  syncChannelActionButton(byId("btnUpdatePrereleaseApply"), UPDATE_CHANNEL_PRERELEASE, applying);
}

/**
 * 自動更新モーダル内の進捗バーをインプレース更新する。
 * @param {{ stage?: string, downloadedBytes?: number, totalBytes?: number | null, percent?: number | null, speedBps?: number, message?: string } | null} ev 進捗イベントペイロード
 */
export function renderUpdateProgress(ev) {
  const box = byId("updateProgressBox");
  if (!box) return;
  if (!ev || !state.isApplyingUpdate || TERMINAL_ERROR_UPDATE_STAGES.has(ev.stage)) {
    box.style.display = "none";
    return;
  }
  box.style.display = "";
  const fill = byId("updateProgressFill");
  const stageEl = byId("updateProgressStage");
  const statsEl = byId("updateProgressStats");
  const updateCancelBtn = byId("btnUpdateCancel");
  const hasPercent = typeof ev.percent === "number";
  if (fill) {
    fill.classList.toggle("is-indeterminate", !hasPercent);
    fill.style.width = hasPercent ? Math.max(0, Math.min(100, ev.percent)) + "%" : "";
  }
  if (stageEl) {
    stageEl.textContent = ev.message || "更新処理中...";
  }
  if (statsEl) {
    const parts = [];
    if (hasPercent) parts.push(ev.percent + "%");
    if (typeof ev.downloadedBytes === "number" && ev.downloadedBytes > 0) {
      if (typeof ev.totalBytes === "number" && ev.totalBytes > 0) {
        parts.push(
          formatUpdateBytes(ev.downloadedBytes) + " / " + formatUpdateBytes(ev.totalBytes)
        );
      } else {
        parts.push(formatUpdateBytes(ev.downloadedBytes));
      }
    }
    if (typeof ev.speedBps === "number" && ev.speedBps > 0) {
      parts.push(formatUpdateBytes(ev.speedBps) + "/s");
    }
    statsEl.textContent = parts.join(" ・ ");
  }
  if (
    updateCancelBtn &&
    "disabled" in updateCancelBtn &&
    NON_CANCELLABLE_UPDATE_STAGES.has(ev.stage)
  ) {
    updateCancelBtn.disabled = true;
  }
}

/**
 * 更新確認モーダルをローディング状態で開く。
 */
function openUpdateModalLoading() {
  if (!byId("updateModalBackdrop")) return;
  state.updateOpenedByAutoPrompt = false;
  setUpdateInlineAlert("", "");
  renderUpdateProgress(null);
  syncUpdateModalChrome("loading", "CHECKING", "アップデート確認中...");
  setTextById(
    "updateLoadingSub",
    state.appVersion
      ? "現在 " +
          formatCoreVersionLabel(state.appVersion) +
          " — GitHub から正式リリースおよびプレリリース一覧を取得しています。"
      : "GitHub から正式リリースおよびプレリリース一覧を取得しています。"
  );
  setUpdateModalViewMode("loading");
  syncUpdateModalButtons();
  showUpdateModalBackdrop();
}

/**
 * 更新確認エラー内容をモーダル内へ表示し、再試行ボタンを提供する。
 * @param {string} errorMessage エラー内容
 */
function openUpdateModalError(errorMessage) {
  if (!byId("updateModalBackdrop")) return;
  state.updateErrorMessage = String(errorMessage || "不明なエラーが発生しました。");
  state.updateOpenedByAutoPrompt = false;
  setUpdateInlineAlert("", "");
  renderUpdateProgress(null);
  syncUpdateModalChrome("error", "ERROR", "更新確認に失敗しました");
  const errorTextEl = byId("updateErrorText");
  if (errorTextEl) {
    errorTextEl.textContent = state.updateErrorMessage;
    errorTextEl.scrollTop = 0;
  }
  setUpdateModalViewMode("error");
  syncUpdateModalButtons();
  showUpdateModalBackdrop();
  const retryBtn = byId("btnUpdateRetry");
  if (retryBtn) retryBtn.focus();
}

/**
 * 取得済みの更新チェック結果をモーダルへ描画して表示する。
 * @param {{ currentVersion: string, currentIsPrerelease: boolean, isCurrentLatestRelease: boolean, shouldAutoPromptRelease: boolean, latestRelease?: Record<string, any> | null, latestPrerelease?: Record<string, any> | null }} res 更新チェック結果
 * @param {boolean} autoPrompted 起動時自動チェックの正式版通知で開いた場合 true
 */
function openUpdateModalWithResult(res, autoPrompted) {
  if (!res || !byId("updateModalBackdrop")) return;
  state.updateCheckResult = res;
  state.updateOpenedByAutoPrompt = Boolean(autoPrompted);
  setUpdateInlineAlert("", "");
  renderUpdateProgress(null);

  const hasNewRelease = Boolean(res.shouldAutoPromptRelease);
  const currentIsPre = Boolean(res.currentIsPrerelease);

  if (hasNewRelease) {
    syncUpdateModalChrome("update", "UPDATE", "新しい正式リリースがあります");
  } else {
    syncUpdateModalChrome("info", "VERSION", "バージョン・更新確認");
  }

  const rawCurrentVersion = res.currentVersion || state.appVersion;
  const currentVerEl = byId("updateCurrentVer");
  if (currentVerEl) {
    currentVerEl.textContent = formatCoreVersionLabel(rawCurrentVersion);
    currentVerEl.title = formatFullVersionLabel(rawCurrentVersion);
    currentVerEl.className =
      "update-ver-chip selectable " + (currentIsPre ? "is-prerelease" : "is-release");
  }

  const overallBadgeEl = byId("updateOverallBadge");
  if (overallBadgeEl) {
    if (hasNewRelease) {
      overallBadgeEl.className = "update-status-pill is-update-available";
      overallBadgeEl.textContent = "正式版の更新があります";
    } else if (currentIsPre) {
      overallBadgeEl.className = "update-status-pill is-prerelease";
      overallBadgeEl.textContent = res.latestRelease
        ? "テスト版を使用中（最新正式版以上）"
        : "テスト版を使用中";
    } else if (res.latestRelease && res.isCurrentLatestRelease) {
      overallBadgeEl.className = "update-status-pill is-up-to-date";
      overallBadgeEl.textContent = "最新の正式版です";
    } else {
      overallBadgeEl.className = "update-status-pill is-neutral";
      overallBadgeEl.textContent = "公開中の正式リリースなし";
    }
  }

  renderReleaseChannelCard(res.latestRelease, currentIsPre, false);
  renderPrereleaseChannelCard(res.latestPrerelease, false);

  const readyViewEl = byId("updateReadyView");
  const channelsScroll = readyViewEl
    ? readyViewEl.querySelector(".update-channels-scroll")
    : null;
  if (channelsScroll) {
    channelsScroll.scrollTop = 0;
  }

  setUpdateModalViewMode("ready");
  syncUpdateModalButtons();
  showUpdateModalBackdrop();

  const releaseBtn = byId("btnUpdateReleaseApply");
  const laterBtn = byId("btnUpdateLater");
  if (hasNewRelease && releaseBtn && !releaseBtn.disabled) {
    releaseBtn.focus();
  } else if (laterBtn) {
    laterBtn.focus();
  }
}

/**
 * 自動更新モーダルを閉じる（更新処理実行中は閉じない）。
 */
export function closeUpdateModal() {
  const updateBackdrop = byId("updateModalBackdrop");
  if (state.isApplyingUpdate || !updateBackdrop) return;
  if (state.isCheckingUpdate) {
    state.updateCheckDismissed = true;
  }
  updateBackdrop.classList.remove("is-open");
  updateBackdrop.setAttribute("aria-hidden", "true");
}

/**
 * GitHub の最新正式リリースおよびプレリリースを確認する。
 * 手動確認時はモーダルを即時表示し、起動時確認時は正式リリースが現在より新しい場合のみ自動表示する。
 * @param {boolean} manual 手動ボタン操作による確認の場合 true
 */
export async function checkForLauncherUpdate(manual) {
  if (state.isApplyingUpdate) return;
  if (!hasBackendInvoke()) {
    if (manual) {
      openUpdateModalError("Tauri IPC が初期化されていません");
    }
    return;
  }
  if (state.isCheckingUpdate) {
    if (manual) {
      state.pendingCheckManual = true;
      openUpdateModalLoading();
    }
    return;
  }

  state.isCheckingUpdate = true;
  state.pendingCheckManual = Boolean(manual);
  state.updateCheckDismissed = false;
  const checkUpdateBtn = byId("btnCheckUpdate");
  if (manual) {
    if (checkUpdateBtn && "disabled" in checkUpdateBtn) {
      checkUpdateBtn.disabled = true;
    }
    openUpdateModalLoading();
  }

  try {
    const res = await callBackend("check_launcher_update");
    if (res && res.currentVersion) {
      state.appVersion = String(res.currentVersion);
    }
    state.updateCheckResult = res || null;
    if (state.pendingCheckManual) {
      if (!state.updateCheckDismissed) {
        if (res) {
          openUpdateModalWithResult(res, false);
        } else {
          openUpdateModalError("更新情報の応答が空でした。");
        }
      }
    } else if (res && res.shouldAutoPromptRelease) {
      openUpdateModalWithResult(res, true);
    }
  } catch (err) {
    if (state.pendingCheckManual && !state.updateCheckDismissed) {
      openUpdateModalError(String(err));
    }
  } finally {
    state.isCheckingUpdate = false;
    state.pendingCheckManual = false;
    if (checkUpdateBtn && "disabled" in checkUpdateBtn) {
      checkUpdateBtn.disabled = false;
    }
    syncUpdateModalButtons();
  }
}

/**
 * ユーザーが選択したチャネル（正式リリースまたはプレリリース）へサーバーランチャーを更新・再起動する。
 * @param {"release" | "prerelease"} channel 適用対象チャネル
 */
async function startApplyLauncherUpdate(channel) {
  if (!hasBackendInvoke() || !state.updateCheckResult || state.isApplyingUpdate) return;
  const target =
    channel === UPDATE_CHANNEL_PRERELEASE
      ? state.updateCheckResult.latestPrerelease
      : state.updateCheckResult.latestRelease;
  if (!target || target.isSameAsCurrent) return;

  state.isApplyingUpdate = true;
  state.applyingUpdateChannel = channel;
  setUpdateInlineAlert("", "");
  syncUpdateModalButtons();
  const cancelBtn = byId("btnUpdateCancel");
  if (cancelBtn && "disabled" in cancelBtn) {
    cancelBtn.disabled = false;
  }
  renderUpdateProgress({
    stage: "connecting",
    downloadedBytes: 0,
    totalBytes: null,
    percent: null,
    speedBps: 0,
    message:
      formatCoreVersionLabel(target.version || target.tagName) +
      " を取得するため GitHub 配布サーバーへ接続中...",
  });

  const invokeArgs = { channel: channel };
  if (target.tagName) {
    invokeArgs.targetTag = target.tagName;
  }

  try {
    await callBackend("apply_launcher_update", invokeArgs);
  } catch (err) {
    state.isApplyingUpdate = false;
    state.applyingUpdateChannel = null;
    renderUpdateProgress(null);
    syncUpdateModalButtons();
    const msg = String(err);
    const variant = msg.indexOf("キャンセル") >= 0 ? "warn" : "error";
    setUpdateInlineAlert(msg, variant);
    showToast(msg, variant);
  }
}

/**
 * 進行中のサーバーランチャー自動更新ダウンロードへキャンセルシグナルを送信する。
 */
function cancelLauncherUpdate() {
  if (!hasBackendInvoke() || !state.isApplyingUpdate) return;
  callBackend("cancel_launcher_update").catch(function () {});
}

// ==================== モーダルイベント登録 ====================

/**
 * ライセンスモーダル・自動更新モーダルおよび Escape キー閉鎖イベントを登録する。
 */
export function bindModalEvents() {
  // 公式日本語ガイド Wiki を既定ブラウザで起動
  onById("btnOpenWiki", "click", openOfficialWiki);

  // アプリ内ライセンスモーダル
  onById("btnShowLicense", "click", openLicenseModal);
  onById("btnCloseLicenseModal", "click", closeLicenseModal);
  onById("licenseModalBackdrop", "click", function (event) {
    if (event.target === byId("licenseModalBackdrop")) {
      closeLicenseModal();
    }
  });

  // アプリ内自動更新モーダル（正式リリース / プレリリース対応）
  onById("btnCheckUpdate", "click", function () {
    checkForLauncherUpdate(true);
  });
  onById("btnCloseUpdateModal", "click", closeUpdateModal);
  onById("btnUpdateLater", "click", closeUpdateModal);
  onById("btnUpdateRetry", "click", function () {
    checkForLauncherUpdate(true);
  });
  onById("btnUpdateReleaseApply", "click", function () {
    startApplyLauncherUpdate(UPDATE_CHANNEL_RELEASE);
  });
  onById("btnUpdatePrereleaseApply", "click", function () {
    startApplyLauncherUpdate(UPDATE_CHANNEL_PRERELEASE);
  });
  onById("btnUpdateCancel", "click", cancelLauncherUpdate);
  onById("updateReleaseNotesDetails", "toggle", function () {
    scrollOpenedNotesIntoView(byId("updateReleaseNotesDetails"));
  });
  onById("updatePrereleaseNotesDetails", "toggle", function () {
    scrollOpenedNotesIntoView(byId("updatePrereleaseNotesDetails"));
  });
  onById("updateModalBackdrop", "click", function (event) {
    if (event.target === byId("updateModalBackdrop")) {
      closeUpdateModal();
    }
  });

  document.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") return;
    const updateBackdrop = byId("updateModalBackdrop");
    if (updateBackdrop && updateBackdrop.classList.contains("is-open")) {
      event.preventDefault();
      closeUpdateModal();
      return;
    }
    const licenseBackdrop = byId("licenseModalBackdrop");
    if (licenseBackdrop && licenseBackdrop.classList.contains("is-open")) {
      event.preventDefault();
      closeLicenseModal();
    }
  });
}
