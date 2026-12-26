/**
 * @fileoverview ライセンス表示モーダルおよびランチャー更新確認モーダル（正式リリース / プレリリース対応）の制御。
 */

import { NON_CANCELLABLE_UPDATE_STAGES } from "./constants.js";
import { state } from "./state.js";
import { els } from "./dom.js";
import { hasTauri, invokeCmd } from "./ipc.js";
import { formatBytes, formatProgressStatsText } from "./format.js";
import { showToast, setPlainText, setLabelWithDots } from "./ui-widgets.js";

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
    parts.push(formatBytes(info.assetSize));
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
  if (!els.updateInlineAlert) {
    return;
  }
  if (!message) {
    els.updateInlineAlert.style.display = "none";
    els.updateInlineAlert.textContent = "";
    els.updateInlineAlert.className = "update-inline-alert";
    return;
  }
  els.updateInlineAlert.className =
    "update-inline-alert " + (variant === "warn" ? "is-warn" : "is-error");
  els.updateInlineAlert.textContent = message;
  els.updateInlineAlert.style.display = "";
}

/**
 * 更新モーダルの外枠アクセント・キッカー・見出しを状態に応じて同期する。
 * @param {"update" | "info" | "loading" | "error"} tone トーン種別
 * @param {string} kickerText キッカー文字列
 * @param {string} titleText モーダルタイトル
 */
function syncUpdateModalChrome(tone, kickerText, titleText) {
  if (els.updateModalShell) {
    for (let i = 0; i < UPDATE_SHELL_TONE_CLASSES.length; i++) {
      els.updateModalShell.classList.remove(UPDATE_SHELL_TONE_CLASSES[i]);
    }
    els.updateModalShell.classList.add("is-" + tone);
  }
  if (els.updateModalKicker) {
    for (let i = 0; i < UPDATE_KICKER_TONE_CLASSES.length; i++) {
      els.updateModalKicker.classList.remove(UPDATE_KICKER_TONE_CLASSES[i]);
    }
    if (tone === "error") {
      els.updateModalKicker.classList.add("nb-modal-kicker-danger");
    } else if (tone === "update") {
      els.updateModalKicker.classList.add("nb-modal-kicker-update");
    } else {
      els.updateModalKicker.classList.add("nb-modal-kicker-info");
    }
    els.updateModalKicker.textContent = kickerText;
  }
  if (els.updateModalTitle) {
    els.updateModalTitle.textContent = titleText;
  }
}

/**
 * 更新モーダル内の表示ビュー（確認中・エラー・結果）を切り替える。
 * @param {"loading" | "error" | "ready"} mode 表示モード
 */
function setUpdateModalViewMode(mode) {
  state.updateModalMode = mode;
  if (els.updateLoadingView) {
    els.updateLoadingView.style.display = mode === "loading" ? "flex" : "none";
  }
  if (els.updateErrorView) {
    els.updateErrorView.style.display = mode === "error" ? "flex" : "none";
  }
  if (els.updateReadyView) {
    els.updateReadyView.style.display = mode === "ready" ? "flex" : "none";
  }
}

/**
 * 更新モーダルのバックドロップを表示状態にする。
 */
function showUpdateModalBackdrop() {
  if (!els.updateModalBackdrop) {
    return;
  }
  state.updateCheckDismissed = false;
  els.updateModalBackdrop.classList.add("is-open");
  els.updateModalBackdrop.setAttribute("aria-hidden", "false");
}

/**
 * 正式リリースカードの表示内容を最新チェック結果から描画する。
 * @param {Record<string, any> | null | undefined} release 正式リリース情報
 * @param {boolean} currentIsPrerelease 現在の実行バイナリがプレリリースか
 * @param {boolean} openNotes 初期状態でリリースノートを展開するか
 */
function renderReleaseChannelCard(release, currentIsPrerelease, openNotes) {
  const hasRelease = Boolean(release);
  if (els.updateReleaseCard) {
    els.updateReleaseCard.classList.toggle("has-update", Boolean(hasRelease && release.isNewerThanCurrent));
    els.updateReleaseCard.classList.toggle("is-empty", !hasRelease);
  }
  if (els.updateReleaseBody) {
    els.updateReleaseBody.style.display = hasRelease ? "" : "none";
  }
  if (els.updateReleaseEmpty) {
    els.updateReleaseEmpty.style.display = hasRelease ? "none" : "";
  }

  if (!hasRelease) {
    if (els.updateReleaseStatusBadge) {
      els.updateReleaseStatusBadge.className = "update-card-status is-muted";
      els.updateReleaseStatusBadge.textContent = "未公開";
    }
    if (els.updateReleaseApplyBtn) {
      els.updateReleaseApplyBtn.style.display = "none";
      els.updateReleaseApplyBtn.dataset.defaultLabel = "";
      els.updateReleaseApplyBtn.dataset.canApply = "0";
    }
    return;
  }

  const summaryName = formatReleaseSummaryName(release.releaseName, release.tagName);
  if (els.updateReleaseVer) {
    els.updateReleaseVer.textContent = formatCoreVersionLabel(release.version || release.tagName);
    els.updateReleaseVer.title = formatFullVersionLabel(release.tagName || release.version);
  }
  if (els.updateReleaseMeta) {
    els.updateReleaseMeta.textContent = formatReleaseMeta(release);
  }
  if (els.updateReleaseName) {
    els.updateReleaseName.textContent = summaryName;
  }
  if (els.updateReleaseNotesText) {
    const notes = typeof release.releaseNotes === "string" ? release.releaseNotes.trim() : "";
    els.updateReleaseNotesText.textContent =
      notes || summaryName || "リリースノートは記載されていません。";
    els.updateReleaseNotesText.scrollTop = 0;
  }
  if (els.updateReleaseNotesDetails) {
    els.updateReleaseNotesDetails.open = Boolean(openNotes);
  }

  let statusClass = "is-available";
  let statusText = "公開中の安定版";
  let btnClass = "nb-btn nb-btn-cyan update-channel-btn";
  let btnLabel = "この正式版を適用";
  let canApply = true;

  if (release.isNewerThanCurrent) {
    statusClass = "is-upgrade";
    statusText = currentIsPrerelease ? "正式版へ更新推奨" : "更新あり";
    btnClass = "nb-btn nb-btn-green update-channel-btn";
    btnLabel = "正式版へ更新して再起動";
  } else if (release.isSameAsCurrent) {
    statusClass = "is-current";
    statusText = "適用中";
    btnClass = "nb-btn update-channel-btn";
    btnLabel = "適用済み";
    canApply = false;
  }

  if (els.updateReleaseStatusBadge) {
    els.updateReleaseStatusBadge.className = "update-card-status " + statusClass;
    els.updateReleaseStatusBadge.textContent = statusText;
  }
  if (els.updateReleaseApplyBtn) {
    els.updateReleaseApplyBtn.style.display = "";
    els.updateReleaseApplyBtn.className = btnClass;
    els.updateReleaseApplyBtn.dataset.defaultLabel = btnLabel;
    els.updateReleaseApplyBtn.dataset.canApply = canApply ? "1" : "0";
    setPlainText(els.updateReleaseApplyBtn, btnLabel);
  }
}

/**
 * テスト版（Pre-Release）カードの表示内容を最新チェック結果から描画する。
 * @param {Record<string, any> | null | undefined} prerelease プレリリース情報
 * @param {boolean} openNotes 初期状態でリリースノートを展開するか
 */
function renderPrereleaseChannelCard(prerelease, openNotes) {
  const hasPrerelease = Boolean(prerelease);
  if (els.updatePrereleaseCard) {
    els.updatePrereleaseCard.classList.toggle(
      "has-update",
      Boolean(hasPrerelease && prerelease.isNewerThanCurrent)
    );
    els.updatePrereleaseCard.classList.toggle("is-empty", !hasPrerelease);
  }
  if (els.updatePrereleaseBody) {
    els.updatePrereleaseBody.style.display = hasPrerelease ? "" : "none";
  }
  if (els.updatePrereleaseEmpty) {
    els.updatePrereleaseEmpty.style.display = hasPrerelease ? "none" : "";
  }

  if (!hasPrerelease) {
    if (els.updatePrereleaseStatusBadge) {
      els.updatePrereleaseStatusBadge.className = "update-card-status is-muted";
      els.updatePrereleaseStatusBadge.textContent = "なし";
    }
    if (els.updatePrereleaseApplyBtn) {
      els.updatePrereleaseApplyBtn.style.display = "none";
      els.updatePrereleaseApplyBtn.dataset.defaultLabel = "";
      els.updatePrereleaseApplyBtn.dataset.canApply = "0";
    }
    return;
  }

  const summaryName = formatReleaseSummaryName(prerelease.releaseName, prerelease.tagName);
  if (els.updatePrereleaseVer) {
    els.updatePrereleaseVer.textContent = formatCoreVersionLabel(
      prerelease.version || prerelease.tagName
    );
    els.updatePrereleaseVer.title = formatFullVersionLabel(
      prerelease.tagName || prerelease.version
    );
  }
  if (els.updatePrereleaseMeta) {
    els.updatePrereleaseMeta.textContent = formatReleaseMeta(prerelease);
  }
  if (els.updatePrereleaseName) {
    els.updatePrereleaseName.textContent = summaryName;
  }
  if (els.updatePrereleaseNotesText) {
    const notes = typeof prerelease.releaseNotes === "string" ? prerelease.releaseNotes.trim() : "";
    els.updatePrereleaseNotesText.textContent =
      notes || summaryName || "リリースノートは記載されていません。";
    els.updatePrereleaseNotesText.scrollTop = 0;
  }
  if (els.updatePrereleaseNotesDetails) {
    els.updatePrereleaseNotesDetails.open = Boolean(openNotes);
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
    btnClass = "nb-btn nb-btn-yellow update-channel-btn";
    btnLabel = "プレリリースへ更新";
  }

  if (els.updatePrereleaseStatusBadge) {
    els.updatePrereleaseStatusBadge.className = "update-card-status " + statusClass;
    els.updatePrereleaseStatusBadge.textContent = statusText;
  }
  if (els.updatePrereleaseApplyBtn) {
    els.updatePrereleaseApplyBtn.style.display = "";
    els.updatePrereleaseApplyBtn.className = btnClass;
    els.updatePrereleaseApplyBtn.dataset.defaultLabel = btnLabel;
    els.updatePrereleaseApplyBtn.dataset.canApply = canApply ? "1" : "0";
    setPlainText(els.updatePrereleaseApplyBtn, btnLabel);
  }
}

/**
 * 現在のチャネル適用ボタンの活性状態およびローディング表示を同期する。
 * @param {HTMLButtonElement | null} btn 対象ボタン
 * @param {"release" | "prerelease"} channel チャネル種別
 * @param {boolean} busy 更新適用中か
 */
function syncChannelActionButton(btn, channel, busy) {
  if (!btn || btn.style.display === "none") {
    return;
  }
  const canApply = btn.dataset.canApply === "1";
  const isTarget = busy && state.applyingUpdateChannel === channel;
  btn.disabled = busy || !canApply;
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
  if (state.isOpeningWiki) {
    return;
  }
  if (!hasTauri()) {
    showToast("Tauri バックエンドに接続できません (ブラウザ単体プレビュー中)", "warn");
    return;
  }
  state.isOpeningWiki = true;
  if (els.footerWikiBtn) {
    els.footerWikiBtn.disabled = true;
  }
  try {
    await invokeCmd("open_wiki_url");
  } catch (err) {
    showToast("公式 Wiki を開けませんでした: " + String(err), "error");
  } finally {
    state.isOpeningWiki = false;
    if (els.footerWikiBtn) {
      els.footerWikiBtn.disabled = false;
    }
  }
}

/**
 * ライセンスモーダルを開き、未取得の場合はバックエンドから本文を読み込む。
 */
export async function openLicenseModal() {
  if (!els.licenseModalBackdrop || !els.licenseModalText) {
    return;
  }
  els.licenseModalBackdrop.classList.add("is-open");
  els.licenseModalBackdrop.setAttribute("aria-hidden", "false");
  if (state.licenseText !== null) {
    els.licenseModalText.textContent = state.licenseText;
    els.licenseModalText.scrollTop = 0;
    return;
  }
  els.licenseModalText.textContent = "読み込み中...";
  try {
    const text = await invokeCmd("get_license_text");
    state.licenseText = typeof text === "string" ? text : "";
    els.licenseModalText.textContent = state.licenseText || "ライセンス本文が空です。";
    els.licenseModalText.scrollTop = 0;
  } catch (err) {
    els.licenseModalText.textContent = "ライセンス読込エラー: " + String(err);
  }
}

/**
 * ライセンスモーダルを非表示にする。
 */
export function closeLicenseModal() {
  if (els.licenseModalBackdrop) {
    els.licenseModalBackdrop.classList.remove("is-open");
    els.licenseModalBackdrop.setAttribute("aria-hidden", "true");
  }
}

/**
 * 更新モーダル内の全ボタン活性・ラベル状態を現在の確認・適用状態へ同期する。
 */
export function syncUpdateModalButtons() {
  const applying = Boolean(state.isApplyingUpdate);
  const checking = Boolean(state.isCheckingUpdate && state.updateModalMode === "loading");

  if (els.updateCloseBtn) {
    els.updateCloseBtn.disabled = applying;
  }
  if (els.updateRetryBtn) {
    const showRetry = state.updateModalMode === "ready" || state.updateModalMode === "error";
    els.updateRetryBtn.style.display = showRetry && !applying ? "" : "none";
    els.updateRetryBtn.disabled = applying || checking;
  }
  if (els.updateLaterBtn) {
    els.updateLaterBtn.disabled = applying;
    els.updateLaterBtn.style.display = applying ? "none" : "";
    const closeLabel =
      state.updateModalMode === "ready" && state.updateOpenedByAutoPrompt
        ? "今は更新しない"
        : "閉じる";
    els.updateLaterBtn.textContent = closeLabel;
  }
  if (els.updateCancelBtn) {
    els.updateCancelBtn.style.display = applying ? "" : "none";
    if (!applying) {
      els.updateCancelBtn.disabled = false;
    }
  }

  syncChannelActionButton(els.updateReleaseApplyBtn, UPDATE_CHANNEL_RELEASE, applying);
  syncChannelActionButton(els.updatePrereleaseApplyBtn, UPDATE_CHANNEL_PRERELEASE, applying);
}

/**
 * 自動更新モーダル内の進捗バーをインプレース更新する。
 * @param {{ stage?: string, downloadedBytes?: number, totalBytes?: number | null, percent?: number | null, speedBps?: number, message?: string } | null} ev 進捗情報
 */
export function renderUpdateProgress(ev) {
  if (!els.updateProgressBox) {
    return;
  }
  if (!ev || !state.isApplyingUpdate || TERMINAL_ERROR_UPDATE_STAGES.has(ev.stage)) {
    els.updateProgressBox.style.display = "none";
    return;
  }
  els.updateProgressBox.style.display = "";
  const hasPercent = typeof ev.percent === "number";
  if (els.updateProgressFill) {
    els.updateProgressFill.classList.toggle("is-indeterminate", !hasPercent);
    els.updateProgressFill.style.width = hasPercent
      ? Math.max(0, Math.min(100, ev.percent)) + "%"
      : "";
  }
  if (els.updateProgressStage) {
    els.updateProgressStage.textContent = ev.message || "更新処理中...";
  }
  if (els.updateProgressStats) {
    els.updateProgressStats.textContent = formatProgressStatsText(ev);
  }
  if (els.updateCancelBtn && NON_CANCELLABLE_UPDATE_STAGES.has(ev.stage)) {
    els.updateCancelBtn.disabled = true;
  }
}

/**
 * 更新確認モーダルをローディング状態で開く。
 */
export function openUpdateModalLoading() {
  if (!els.updateModalBackdrop) {
    return;
  }
  state.updateOpenedByAutoPrompt = false;
  setUpdateInlineAlert("", "");
  renderUpdateProgress(null);
  syncUpdateModalChrome("loading", "CHECKING", "アップデート確認中...");
  if (els.updateLoadingSub) {
    els.updateLoadingSub.textContent = state.appVersion
      ? "現在 " +
        formatCoreVersionLabel(state.appVersion) +
        " — GitHub から正式リリースおよびプレリリース一覧を取得しています。"
      : "GitHub から正式リリースおよびプレリリース一覧を取得しています。";
  }
  setUpdateModalViewMode("loading");
  syncUpdateModalButtons();
  showUpdateModalBackdrop();
}

/**
 * 更新確認エラー内容をモーダル内へ表示し、再試行ボタンを提供する。
 * @param {string} errorMessage エラー内容
 */
export function openUpdateModalError(errorMessage) {
  if (!els.updateModalBackdrop) {
    return;
  }
  state.updateErrorMessage = String(errorMessage || "不明なエラーが発生しました。");
  state.updateOpenedByAutoPrompt = false;
  setUpdateInlineAlert("", "");
  renderUpdateProgress(null);
  syncUpdateModalChrome("error", "ERROR", "更新確認に失敗しました");
  if (els.updateErrorText) {
    els.updateErrorText.textContent = state.updateErrorMessage;
    els.updateErrorText.scrollTop = 0;
  }
  setUpdateModalViewMode("error");
  syncUpdateModalButtons();
  showUpdateModalBackdrop();
  if (els.updateRetryBtn) {
    els.updateRetryBtn.focus();
  }
}

/**
 * 取得済みの更新チェック結果をモーダルへ描画して表示する。
 * @param {{ currentVersion: string, currentIsPrerelease: boolean, isCurrentLatestRelease: boolean, shouldAutoPromptRelease: boolean, latestRelease?: Record<string, any> | null, latestPrerelease?: Record<string, any> | null }} res 更新チェック結果
 * @param {boolean} autoPrompted 起動時自動チェックの正式版通知で開いた場合 true
 */
export function openUpdateModalWithResult(res, autoPrompted) {
  if (!res || !els.updateModalBackdrop) {
    return;
  }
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
  if (els.updateCurrentVer) {
    els.updateCurrentVer.textContent = formatCoreVersionLabel(rawCurrentVersion);
    els.updateCurrentVer.title = formatFullVersionLabel(rawCurrentVersion);
    els.updateCurrentVer.className =
      "update-ver-chip " + (currentIsPre ? "is-prerelease" : "is-release");
  }
  if (els.updateOverallBadge) {
    if (hasNewRelease) {
      els.updateOverallBadge.className = "update-status-pill is-update-available";
      els.updateOverallBadge.textContent = "正式版の更新があります";
    } else if (currentIsPre) {
      els.updateOverallBadge.className = "update-status-pill is-prerelease";
      els.updateOverallBadge.textContent = res.latestRelease
        ? "テスト版を使用中（最新正式版以上）"
        : "テスト版を使用中";
    } else if (res.latestRelease && res.isCurrentLatestRelease) {
      els.updateOverallBadge.className = "update-status-pill is-up-to-date";
      els.updateOverallBadge.textContent = "最新の正式版です";
    } else {
      els.updateOverallBadge.className = "update-status-pill is-neutral";
      els.updateOverallBadge.textContent = "公開中の正式リリースなし";
    }
  }

  renderReleaseChannelCard(res.latestRelease, currentIsPre, false);
  renderPrereleaseChannelCard(res.latestPrerelease, false);

  const channelsScroll = els.updateReadyView
    ? els.updateReadyView.querySelector(".update-channels-scroll")
    : null;
  if (channelsScroll) {
    channelsScroll.scrollTop = 0;
  }

  setUpdateModalViewMode("ready");
  syncUpdateModalButtons();
  showUpdateModalBackdrop();

  if (hasNewRelease && els.updateReleaseApplyBtn && !els.updateReleaseApplyBtn.disabled) {
    els.updateReleaseApplyBtn.focus();
  } else if (els.updateLaterBtn) {
    els.updateLaterBtn.focus();
  }
}

/**
 * 自動更新モーダルを閉じる（更新適用中は閉じない）。
 */
export function closeUpdateModal() {
  if (state.isApplyingUpdate) {
    return;
  }
  if (state.isCheckingUpdate) {
    state.updateCheckDismissed = true;
  }
  if (els.updateModalBackdrop) {
    els.updateModalBackdrop.classList.remove("is-open");
    els.updateModalBackdrop.setAttribute("aria-hidden", "true");
  }
}

/**
 * GitHub の最新正式リリースおよびプレリリースを確認する。
 * 手動確認時はモーダルを即時表示し、起動時確認時は正式リリースが現在より新しい場合のみ自動表示する。
 * @param {boolean} manual 手動ボタンまたは再確認ボタン経由の場合 true
 */
export async function checkForLauncherUpdate(manual) {
  if (state.isApplyingUpdate) {
    return;
  }
  if (!hasTauri()) {
    if (manual) {
      openUpdateModalError("Tauri バックエンドに接続できません (ブラウザ単体プレビュー中)");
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
  if (manual) {
    if (els.footerUpdateBtn) {
      els.footerUpdateBtn.disabled = true;
    }
    openUpdateModalLoading();
  }

  try {
    const res = await invokeCmd("check_launcher_update");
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
    if (els.footerUpdateBtn) {
      els.footerUpdateBtn.disabled = false;
    }
    syncUpdateModalButtons();
  }
}

/**
 * ユーザーが選択したチャネル（正式リリースまたはプレリリース）へランチャーを更新・再起動する。
 * @param {"release" | "prerelease"} channel 適用対象チャネル
 */
export async function startApplyLauncherUpdate(channel) {
  if (!hasTauri() || !state.updateCheckResult || state.isApplyingUpdate) {
    return;
  }
  const target =
    channel === UPDATE_CHANNEL_PRERELEASE
      ? state.updateCheckResult.latestPrerelease
      : state.updateCheckResult.latestRelease;
  if (!target || target.isSameAsCurrent) {
    return;
  }

  state.isApplyingUpdate = true;
  state.applyingUpdateChannel = channel;
  setUpdateInlineAlert("", "");
  syncUpdateModalButtons();
  if (els.updateCancelBtn) {
    els.updateCancelBtn.disabled = false;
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
    await invokeCmd("apply_launcher_update", invokeArgs);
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
 * 進行中の自動更新ダウンロードへキャンセルシグナルを送信する。
 */
export async function cancelLauncherUpdate() {
  if (!hasTauri() || !state.isApplyingUpdate) {
    return;
  }
  try {
    await invokeCmd("cancel_launcher_update");
  } catch (_) {
    // キャンセル要求失敗時は完了イベント側で状態を同期するため無視する
  }
}

// ==================== モーダルイベント登録 ====================

/**
 * フッターおよびライセンス・自動更新モーダルの操作イベントを登録する。
 */
export function bindModalEvents() {
  if (els.footerWikiBtn) {
    els.footerWikiBtn.addEventListener("click", function () {
      openOfficialWiki();
    });
  }

  if (els.footerUpdateBtn) {
    els.footerUpdateBtn.addEventListener("click", function () {
      checkForLauncherUpdate(true);
    });
  }

  if (els.footerLicenseBtn) {
    els.footerLicenseBtn.addEventListener("click", function () {
      openLicenseModal();
    });
  }

  if (els.updateCloseBtn) {
    els.updateCloseBtn.addEventListener("click", closeUpdateModal);
  }

  if (els.updateLaterBtn) {
    els.updateLaterBtn.addEventListener("click", closeUpdateModal);
  }

  if (els.updateRetryBtn) {
    els.updateRetryBtn.addEventListener("click", function () {
      checkForLauncherUpdate(true);
    });
  }

  if (els.updateReleaseApplyBtn) {
    els.updateReleaseApplyBtn.addEventListener("click", function () {
      startApplyLauncherUpdate(UPDATE_CHANNEL_RELEASE);
    });
  }

  if (els.updatePrereleaseApplyBtn) {
    els.updatePrereleaseApplyBtn.addEventListener("click", function () {
      startApplyLauncherUpdate(UPDATE_CHANNEL_PRERELEASE);
    });
  }

  if (els.updateCancelBtn) {
    els.updateCancelBtn.addEventListener("click", function () {
      cancelLauncherUpdate();
    });
  }

  if (els.updateReleaseNotesDetails) {
    els.updateReleaseNotesDetails.addEventListener("toggle", function () {
      scrollOpenedNotesIntoView(els.updateReleaseNotesDetails);
    });
  }

  if (els.updatePrereleaseNotesDetails) {
    els.updatePrereleaseNotesDetails.addEventListener("toggle", function () {
      scrollOpenedNotesIntoView(els.updatePrereleaseNotesDetails);
    });
  }

  if (els.updateModalBackdrop) {
    els.updateModalBackdrop.addEventListener("click", function (event) {
      if (event.target === els.updateModalBackdrop) {
        closeUpdateModal();
      }
    });
  }

  if (els.licenseCloseBtn) {
    els.licenseCloseBtn.addEventListener("click", closeLicenseModal);
  }

  if (els.licenseModalBackdrop) {
    els.licenseModalBackdrop.addEventListener("click", function (event) {
      if (event.target === els.licenseModalBackdrop) {
        closeLicenseModal();
      }
    });
  }
}
