/**
 * @fileoverview クライアント PAK MOD の一覧描画、プレビュー表示、SHA-512 検証、配信・修復・削除制御。
 */

import { SVG_NS, TERMINAL_PAK_STAGES } from "./constants.js";
import { state } from "./state.js";
import { els } from "./dom.js";
import { hasTauri, invokeCmd } from "./ipc.js";
import { formatShortSha512, pakStatusLabel, formatProgressStatsText } from "./format.js";
import { showToast, createThreeDotLoader, setPlainText, setLabelWithDots } from "./ui-widgets.js";

// ==================== PAK MOD 描画・制御関数 ====================

/**
 * MOD 管理タブのバッジおよびヘッダー集計表示を更新する。
 */
export function renderPakTabBadge() {
  const overview = state.pakMods || { mods: [], attentionCount: 0 };
  const mods = Array.isArray(overview.mods) ? overview.mods : [];
  let verifiedCount = 0;
  for (let k = 0; k < mods.length; k++) {
    if (mods[k].status === "verified") {
      verifiedCount += 1;
    }
  }
  const attentionCount = Number(overview.attentionCount || 0);

  let activeProgress = null;
  const progKeys = Object.keys(state.pakProgress);
  for (let i = 0; i < progKeys.length; i++) {
    const ev = state.pakProgress[progKeys[i]];
    if (ev && !TERMINAL_PAK_STAGES.has(ev.stage)) {
      activeProgress = ev;
      break;
    }
  }

  if (els.tabPakModsBadge) {
    els.tabPakModsBadge.classList.remove("is-attention", "is-downloading", "is-verifying");
    if (activeProgress) {
      const pctLabel =
        typeof activeProgress.percent === "number" ? activeProgress.percent + "%" : "...";
      setPlainText(els.tabPakModsBadge, "DL中 " + pctLabel);
      els.tabPakModsBadge.classList.add("is-downloading");
    } else if (state.isVerifyingPaks) {
      els.tabPakModsBadge.classList.add("is-verifying");
      setLabelWithDots(els.tabPakModsBadge, "検証中", "is-sm");
    } else if (attentionCount > 0) {
      setPlainText(els.tabPakModsBadge, "要確認 " + attentionCount + "件");
      els.tabPakModsBadge.classList.add("is-attention");
    } else {
      setPlainText(els.tabPakModsBadge, "導入 " + verifiedCount + " / " + mods.length);
    }
  }

  if (els.pakSummaryPill) {
    els.pakSummaryPill.classList.remove("is-verifying");
    if (state.isVerifyingPaks) {
      els.pakSummaryPill.classList.add("is-verifying");
      setLabelWithDots(els.pakSummaryPill, "検証中", "is-sm");
    } else if (attentionCount > 0) {
      setPlainText(els.pakSummaryPill, "要確認 " + attentionCount + "件");
    } else {
      setPlainText(els.pakSummaryPill, "検証済み " + verifiedCount + " / " + mods.length);
    }
  }

  if (els.reverifyAllPaksBtn) {
    els.reverifyAllPaksBtn.disabled = Boolean(state.isVerifyingPaks);
    if (state.isVerifyingPaks) {
      setLabelWithDots(els.reverifyAllPaksBtn, "検証中", "is-sm");
    } else {
      setPlainText(els.reverifyAllPaksBtn, "すべて再検証");
    }
  }
}

/**
 * プレビュー画像未アップロード時・読込待機中に表示するモックプレビュー要素を生成する。
 * @param {{ name: string, imageFilename?: string, pakFilename: string }} mod MOD 状態項目
 * @returns {HTMLDivElement} モックプレビュー DOM
 */
export function createPakMockPreview(mod) {
  const mock = document.createElement("div");
  mock.className = "pak-thumb-mock";

  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 48 48");
  svg.setAttribute("class", "pak-thumb-mock-svg");
  svg.setAttribute("aria-hidden", "true");

  const outerPoly = document.createElementNS(SVG_NS, "polygon");
  outerPoly.setAttribute("points", "24,4 42,14 42,34 24,44 6,34 6,14");
  outerPoly.setAttribute("fill", "rgba(11, 11, 16, 0.72)");
  outerPoly.setAttribute("stroke", "#00e5ff");
  outerPoly.setAttribute("stroke-width", "2.6");
  svg.appendChild(outerPoly);

  const innerTop = document.createElementNS(SVG_NS, "polyline");
  innerTop.setAttribute("points", "6,14 24,24 42,14");
  innerTop.setAttribute("fill", "none");
  innerTop.setAttribute("stroke", "#ff2a85");
  innerTop.setAttribute("stroke-width", "2.4");
  svg.appendChild(innerTop);

  const innerAxis = document.createElementNS(SVG_NS, "line");
  innerAxis.setAttribute("x1", "24");
  innerAxis.setAttribute("y1", "24");
  innerAxis.setAttribute("x2", "24");
  innerAxis.setAttribute("y2", "44");
  innerAxis.setAttribute("stroke", "#ffe600");
  innerAxis.setAttribute("stroke-width", "2.4");
  svg.appendChild(innerAxis);

  const label = document.createElement("span");
  label.className = "pak-thumb-mock-label";
  label.textContent = "R2 IMAGE";

  const caption = document.createElement("span");
  caption.className = "pak-thumb-mock-file";
  const fileLabel = mod.imageFilename || mod.pakFilename;
  caption.textContent = fileLabel;
  caption.title = fileLabel;

  mock.appendChild(svg);
  mock.appendChild(label);
  mock.appendChild(caption);
  return mock;
}

/**
 * 読込済みの MOD プレビュー画像を拡大モーダルで表示する。
 * @param {{ name: string, imageFilename?: string }} mod 対象 MOD
 * @param {string} src 表示する画像 URL
 */
export function openPakImageModal(mod, src) {
  if (!els.pakImageModalBackdrop || !els.pakImageModalImg) {
    return;
  }
  if (els.pakImageModalTitle) {
    els.pakImageModalTitle.textContent = mod.name || "MOD プレビュー";
  }
  els.pakImageModalImg.src = src;
  els.pakImageModalImg.alt = (mod.name || "MOD") + " プレビュー画像";
  if (els.pakImageModalCaption) {
    els.pakImageModalCaption.textContent = mod.imageFilename || src;
  }
  els.pakImageModalBackdrop.classList.add("is-open");
  els.pakImageModalBackdrop.setAttribute("aria-hidden", "false");
  if (els.pakImageCloseBtn) {
    els.pakImageCloseBtn.focus();
  }
}

/**
 * MOD プレビュー拡大モーダルを閉じる。
 */
export function closePakImageModal() {
  if (els.pakImageModalBackdrop) {
    els.pakImageModalBackdrop.classList.remove("is-open");
    els.pakImageModalBackdrop.setAttribute("aria-hidden", "true");
  }
}

/**
 * 対象 PAK MOD のキャッシュバスト済みプレビュー画像 URL を解決する。
 * @param {{ id: string, imageUrl?: string | null }} mod MOD 状態項目
 * @returns {string} 有効な画像 URL（未設定時は空文字）
 */
export function resolvePakEffectiveImageUrl(mod) {
  const baseUrl = typeof mod.imageUrl === "string" ? mod.imageUrl.trim() : "";
  if (!baseUrl) {
    return "";
  }
  const bust =
    (state.pakImageCacheBust || 0) + (state.pakImageBustById[mod.id] || 0);
  return bust > 0
    ? baseUrl + (baseUrl.indexOf("?") >= 0 ? "&" : "?") + "v=" + bust
    : baseUrl;
}

/**
 * R2 上の同名プレビュー画像とモックフォールバックを統合したメディア枠を生成する。
 * @param {{ id: string, name: string, pakFilename: string, imageFilename?: string, imageUrl?: string | null }} mod MOD 状態項目
 * @returns {HTMLDivElement} メディアサムネイル DOM
 */
export function createPakMediaSlot(mod) {
  const effectiveUrl = resolvePakEffectiveImageUrl(mod);
  const media = document.createElement("div");
  media.className = "pak-card-media";
  media.setAttribute("data-role", "pak-card-media");
  media.setAttribute("data-image-url", effectiveUrl);
  media.appendChild(createPakMockPreview(mod));

  const zoomHint = document.createElement("span");
  zoomHint.className = "pak-thumb-zoom-hint";
  zoomHint.textContent = "拡大";
  zoomHint.setAttribute("aria-hidden", "true");
  media.appendChild(zoomHint);

  if (!effectiveUrl) {
    return media;
  }

  const cachedState = state.pakImageState[effectiveUrl];
  if (cachedState === "error") {
    return media;
  }

  const img = document.createElement("img");
  img.className = "pak-card-thumb";
  img.alt = mod.name + " プレビュー";
  img.decoding = "async";
  img.loading = "eager";
  img.draggable = false;

  const loader = document.createElement("div");
  loader.className = "pak-thumb-loader";
  loader.setAttribute("aria-hidden", "true");
  const loaderBadge = document.createElement("span");
  loaderBadge.className = "pak-thumb-loader-badge";
  setLabelWithDots(loaderBadge, "読込中", "is-sm");
  loader.appendChild(loaderBadge);
  media.appendChild(loader);

  if (cachedState === "loaded") {
    media.classList.add("is-loaded");
  } else {
    state.pakImageState[effectiveUrl] = "loading";
    media.classList.add("is-loading");
  }

  img.addEventListener("load", function () {
    state.pakImageState[effectiveUrl] = "loaded";
    media.classList.remove("is-loading");
    media.classList.add("is-loaded");
  });

  img.addEventListener("error", function () {
    state.pakImageState[effectiveUrl] = "error";
    media.classList.remove("is-loading");
    media.classList.remove("is-loaded");
    if (img.parentNode === media) {
      media.removeChild(img);
    }
  });

  media.addEventListener("click", function () {
    if (media.classList.contains("is-loaded")) {
      openPakImageModal(mod, effectiveUrl);
    }
  });

  img.src = effectiveUrl;
  media.appendChild(img);
  if (img.complete && img.naturalWidth > 0) {
    state.pakImageState[effectiveUrl] = "loaded";
    media.classList.remove("is-loading");
    media.classList.add("is-loaded");
  }
  return media;
}

/**
 * 表示中の PAK MOD 一覧から指定 `modId` に対応するカード要素を O(1) キャッシュ優先で検索する。
 * @param {string} modId MOD 識別子
 * @returns {HTMLElement | null} 一致するカード要素
 */
export function findPakModCard(modId) {
  if (!els.pakModList || !modId) {
    return null;
  }
  const cached = state.pakCardById.get(modId);
  if (cached && cached.parentNode === els.pakModList) {
    return cached;
  }
  const children = els.pakModList.children;
  for (let i = 0; i < children.length; i++) {
    if (children[i].getAttribute("data-mod-id") === modId) {
      state.pakCardById.set(modId, children[i]);
      return children[i];
    }
  }
  return null;
}

/**
 * 単一 PAK MOD カードのステータス・進捗バー・操作ボタンをインプレース同期する。
 * 既存のサムネイル DOM は画像 URL が変化しない限り維持し、他カードやアニメーションへの干渉を防ぐ。
 * @param {HTMLElement} card 更新対象のカード要素
 * @param {Record<string, any>} mod MOD 状態項目
 * @param {Record<string, any>} overview PAK MOD 全体概要
 */
export function syncPakModCard(card, mod, overview) {
  const progress = state.pakProgress[mod.id] || null;
  const isDownloading = Boolean(
    state.pakBusy[mod.id] || (progress && !TERMINAL_PAK_STAGES.has(progress.stage))
  );
  const isVerifying = Boolean(state.isVerifyingPaks || state.pakVerifyingById[mod.id]);
  const effectiveStatusClass = isDownloading ? "downloading" : mod.status;

  card.className = "pak-mod-card status-" + effectiveStatusClass;
  card.setAttribute("data-mod-id", mod.id);
  card.setAttribute("data-downloading", isDownloading ? "1" : "0");
  card.setAttribute("data-verifying", isVerifying ? "1" : "0");

  const body = card.querySelector('[data-role="pak-card-body"]');
  const currentMedia = card.querySelector('[data-role="pak-card-media"]');
  const expectedUrl = resolvePakEffectiveImageUrl(mod);
  if (body && (!currentMedia || currentMedia.getAttribute("data-image-url") !== expectedUrl)) {
    const nextMedia = createPakMediaSlot(mod);
    if (currentMedia) {
      body.replaceChild(nextMedia, currentMedia);
    } else {
      body.insertBefore(nextMedia, body.firstChild);
    }
  }

  const titleEl = card.querySelector('[data-role="pak-card-title"]');
  if (titleEl) {
    titleEl.textContent = mod.name;
  }
  const fileChip = card.querySelector('[data-role="pak-file-chip"]');
  if (fileChip) {
    fileChip.textContent = mod.pakFilename;
  }
  const desc = card.querySelector('[data-role="pak-card-desc"]');
  if (desc) {
    desc.textContent = mod.description;
  }
  const hashEl = card.querySelector('[data-role="pak-hash-preview"]');
  if (hashEl) {
    hashEl.title = "期待 SHA-512: " + mod.expectedSha512;
    hashEl.textContent = "SHA-512: " + formatShortSha512(mod.expectedSha512);
  }
  const detailEl = card.querySelector('[data-role="pak-detail-text"]');
  if (detailEl) {
    const detailText = typeof mod.statusDetail === "string" ? mod.statusDetail.trim() : "";
    detailEl.className = "pak-detail-text" + (mod.needsAttention ? " is-error" : "");
    detailEl.textContent = detailText;
    detailEl.hidden = detailText.length === 0;
  }

  const badge = card.querySelector('[data-role="pak-status-badge"]');
  if (badge) {
    if (isDownloading) {
      badge.className = "pak-status-badge badge-downloading";
      setLabelWithDots(badge, "処理中", "is-sm");
    } else if (isVerifying) {
      badge.className = "pak-status-badge badge-verifying";
      setLabelWithDots(badge, "検証中", "is-sm");
    } else {
      badge.className = "pak-status-badge badge-" + effectiveStatusClass;
      setPlainText(badge, pakStatusLabel(mod.status));
    }
  }

  const actions = card.querySelector('[data-role="pak-card-actions"]');
  let progBox = card.querySelector('[data-role="pak-progress-box"]');
  if (progress && isDownloading) {
    if (!progBox) {
      progBox = document.createElement("div");
      progBox.className = "pak-progress-box";
      progBox.setAttribute("data-role", "pak-progress-box");

      const track = document.createElement("div");
      track.className = "pak-progress-track";
      const fillNew = document.createElement("div");
      fillNew.className = "pak-progress-fill";
      fillNew.setAttribute("data-role", "pak-progress-fill");
      track.appendChild(fillNew);

      const progMeta = document.createElement("div");
      progMeta.className = "pak-progress-meta";

      const stageNew = document.createElement("span");
      stageNew.className = "pak-progress-stage";
      stageNew.setAttribute("data-role", "pak-progress-stage");

      const statsNew = document.createElement("span");
      statsNew.className = "pak-progress-stats";
      statsNew.setAttribute("data-role", "pak-progress-stats");

      progMeta.appendChild(stageNew);
      progMeta.appendChild(statsNew);
      progBox.appendChild(track);
      progBox.appendChild(progMeta);
      if (actions) {
        card.insertBefore(progBox, actions);
      } else {
        card.appendChild(progBox);
      }
    }
    const fill = progBox.querySelector('[data-role="pak-progress-fill"]');
    const stageEl = progBox.querySelector('[data-role="pak-progress-stage"]');
    const statsEl = progBox.querySelector('[data-role="pak-progress-stats"]');
    const hasPercent = typeof progress.percent === "number";
    if (fill) {
      fill.classList.toggle("is-indeterminate", !hasPercent);
      fill.style.width = hasPercent ? Math.max(0, Math.min(100, progress.percent)) + "%" : "";
    }
    if (stageEl) {
      stageEl.textContent = progress.message || "処理中...";
    }
    if (statsEl) {
      statsEl.textContent = formatProgressStatsText(progress);
    }
  } else if (progBox && progBox.parentNode === card) {
    card.removeChild(progBox);
  }

  if (actions) {
    const actionsKey = [
      isDownloading ? "1" : "0",
      isVerifying ? "1" : "0",
      String(mod.status || ""),
      mod.installed ? "1" : "0",
      overview.gameRootValid ? "1" : "0",
      mod.downloadConfigured ? "1" : "0",
    ].join("|");
    if (actions.getAttribute("data-actions-key") !== actionsKey) {
      actions.setAttribute("data-actions-key", actionsKey);
      actions.textContent = "";

      if (isDownloading) {
        const cancelBtn = document.createElement("button");
        cancelBtn.type = "button";
        cancelBtn.className = "nb-btn nb-btn-red";
        cancelBtn.textContent = "キャンセル";
        cancelBtn.addEventListener("click", function () {
          cancelPakModDownload(mod.id);
        });
        actions.appendChild(cancelBtn);
      } else {
        if (mod.status === "sig_mismatch") {
          const repairBtn = document.createElement("button");
          repairBtn.type = "button";
          repairBtn.className = "nb-btn nb-btn-yellow";
          repairBtn.textContent = "署名修復";
          repairBtn.disabled = !overview.gameRootValid || isVerifying;
          repairBtn.addEventListener("click", function () {
            repairPakModSig(mod.id);
          });
          actions.appendChild(repairBtn);
        }

        const dlBtn = document.createElement("button");
        dlBtn.type = "button";
        dlBtn.className =
          mod.status === "hash_mismatch" ? "nb-btn nb-btn-yellow" : "nb-btn nb-btn-blue";
        if (mod.status === "verified") {
          dlBtn.textContent = "再ダウンロード";
        } else if (mod.status === "hash_mismatch") {
          dlBtn.textContent = "更新・再ダウンロード";
        } else {
          dlBtn.textContent = "ダウンロード";
        }
        dlBtn.disabled = !overview.gameRootValid || !mod.downloadConfigured || isVerifying;
        if (!mod.downloadConfigured) {
          dlBtn.title = "R2 配布エンドポイントが未設定です";
        } else if (!overview.gameRootValid) {
          dlBtn.title = "ゲーム実行ファイルパスを先に設定してください";
        }
        dlBtn.addEventListener("click", function () {
          startPakModDownload(mod.id);
        });
        actions.appendChild(dlBtn);

        const reverifyBtn = document.createElement("button");
        reverifyBtn.type = "button";
        reverifyBtn.className = "nb-btn nb-btn-cyan";
        reverifyBtn.disabled = isVerifying;
        if (isVerifying) {
          setLabelWithDots(reverifyBtn, "検証中", "is-sm");
        } else {
          reverifyBtn.textContent = "再検証";
        }
        reverifyBtn.addEventListener("click", function () {
          reverifySinglePakMod(mod.id);
        });
        actions.appendChild(reverifyBtn);

        if (mod.installed) {
          const delBtn = document.createElement("button");
          delBtn.type = "button";
          delBtn.className = "nb-btn nb-btn-red";
          delBtn.textContent = "削除";
          delBtn.disabled = isVerifying;
          delBtn.addEventListener("click", function () {
            openPakDeleteModal(mod);
          });
          actions.appendChild(delBtn);
        }
      }
    }
  }
}

/**
 * 新規の PAK MOD カード DOM 骨格を生成し、初期状態を同期する。
 * @param {Record<string, any>} mod MOD 状態項目
 * @param {Record<string, any>} overview PAK MOD 全体概要
 * @returns {HTMLElement} 生成されたカード要素
 */
export function createPakModCard(mod, overview) {
  const card = document.createElement("article");
  card.className = "pak-mod-card";
  card.setAttribute("data-mod-id", mod.id);

  const stripe = document.createElement("div");
  stripe.className = "pak-card-stripe";
  stripe.setAttribute("aria-hidden", "true");
  card.appendChild(stripe);

  const body = document.createElement("div");
  body.className = "pak-card-body";
  body.setAttribute("data-role", "pak-card-body");

  body.appendChild(createPakMediaSlot(mod));

  const mainCol = document.createElement("div");
  mainCol.className = "pak-card-main";

  const header = document.createElement("div");
  header.className = "pak-card-header";

  const titleGroup = document.createElement("div");
  titleGroup.className = "pak-card-title-group";

  const titleEl = document.createElement("h3");
  titleEl.className = "pak-card-title";
  titleEl.setAttribute("data-role", "pak-card-title");

  const fileChip = document.createElement("span");
  fileChip.className = "pak-file-chip";
  fileChip.setAttribute("data-role", "pak-file-chip");

  titleGroup.appendChild(titleEl);
  titleGroup.appendChild(fileChip);

  const badge = document.createElement("span");
  badge.className = "pak-status-badge";
  badge.setAttribute("data-role", "pak-status-badge");

  header.appendChild(titleGroup);
  header.appendChild(badge);
  mainCol.appendChild(header);

  const desc = document.createElement("p");
  desc.className = "pak-card-desc";
  desc.setAttribute("data-role", "pak-card-desc");
  mainCol.appendChild(desc);

  const metaRow = document.createElement("div");
  metaRow.className = "pak-meta-row";

  const hashEl = document.createElement("span");
  hashEl.className = "pak-hash-preview";
  hashEl.setAttribute("data-role", "pak-hash-preview");

  const detailEl = document.createElement("span");
  detailEl.className = "pak-detail-text";
  detailEl.setAttribute("data-role", "pak-detail-text");

  metaRow.appendChild(hashEl);
  metaRow.appendChild(detailEl);
  mainCol.appendChild(metaRow);

  body.appendChild(mainCol);
  card.appendChild(body);

  const actions = document.createElement("div");
  actions.className = "pak-card-actions";
  actions.setAttribute("data-role", "pak-card-actions");
  card.appendChild(actions);

  syncPakModCard(card, mod, overview);
  return card;
}

/**
 * MOD 管理タブのディレクトリ情報および全 PAK MOD カードを描画・差分更新する。
 */
export function renderPakModsSection() {
  renderPakTabBadge();
  const overview = state.pakMods || {
    gameRootValid: false,
    baseSigValid: false,
    managedDir: null,
    attentionCount: 0,
    mods: [],
  };

  if (els.pakManagedDirText) {
    if (overview.managedDir) {
      setPlainText(els.pakManagedDirText, overview.managedDir);
    } else if (state.isVerifyingPaks && !state.pakLoaded) {
      setLabelWithDots(els.pakManagedDirText, "管理ディレクトリを確認中", "is-sm");
    } else {
      setPlainText(
        els.pakManagedDirText,
        "ゲーム実行ファイル未検出 (「起動・設定」タブでパスを指定してください)"
      );
    }
  }
  if (els.openPakFolderBtn) {
    els.openPakFolderBtn.disabled = !overview.gameRootValid;
  }

  if (!els.pakModList) {
    return;
  }

  if (state.isVerifyingPaks && !state.pakLoaded) {
    state.pakCardById.clear();
    els.pakModList.textContent = "";
    const loadingCard = document.createElement("div");
    loadingCard.className = "pak-mod-loading";

    const stripe = document.createElement("div");
    stripe.className = "pak-card-stripe";
    stripe.setAttribute("aria-hidden", "true");
    loadingCard.appendChild(stripe);

    const loadingInner = document.createElement("div");
    loadingInner.className = "pak-mod-loading-inner";

    loadingInner.appendChild(createThreeDotLoader("is-lg"));

    const loadingTitle = document.createElement("div");
    loadingTitle.className = "pak-mod-loading-title";
    loadingTitle.textContent = "PAK MOD の SHA-512 検証中";
    loadingInner.appendChild(loadingTitle);

    const loadingSub = document.createElement("div");
    loadingSub.className = "pak-mod-loading-sub";
    loadingSub.textContent =
      "~dh_tool_mods 内の PAK ファイルと公式署名をバックグラウンドで確認しています...";
    loadingInner.appendChild(loadingSub);

    loadingCard.appendChild(loadingInner);
    els.pakModList.appendChild(loadingCard);
    return;
  }

  const mods = Array.isArray(overview.mods) ? overview.mods : [];
  if (mods.length === 0) {
    state.pakCardById.clear();
    els.pakModList.textContent = "";
    const empty = document.createElement("div");
    empty.className = "pak-mod-empty";
    empty.textContent = "管理対象のクライアント PAK MOD は登録されていません。";
    els.pakModList.appendChild(empty);
    return;
  }

  const existingById = new Map();
  const toRemove = [];
  const currentChildren = els.pakModList.children;
  for (let i = 0; i < currentChildren.length; i++) {
    const child = currentChildren[i];
    const existingId = child.getAttribute("data-mod-id");
    if (existingId) {
      existingById.set(existingId, child);
    } else {
      toRemove.push(child);
    }
  }
  for (let r = 0; r < toRemove.length; r++) {
    els.pakModList.removeChild(toRemove[r]);
  }

  const keepIds = new Set();
  state.pakCardById.clear();
  for (let m = 0; m < mods.length; m++) {
    const mod = mods[m];
    keepIds.add(mod.id);
    const existing = existingById.get(mod.id);
    if (existing) {
      syncPakModCard(existing, mod, overview);
      state.pakCardById.set(mod.id, existing);
    } else {
      const created = createPakModCard(mod, overview);
      els.pakModList.appendChild(created);
      state.pakCardById.set(mod.id, created);
    }
  }

  existingById.forEach(function (staleCard, staleId) {
    if (!keepIds.has(staleId) && staleCard && staleCard.parentNode === els.pakModList) {
      els.pakModList.removeChild(staleCard);
    }
  });
}

/**
 * 単一の PAK MOD のみを再検証し、他カードの表示・画像・アニメーションには一切触れずに更新する。
 * @param {string} modId 再検証対象の MOD 識別子
 */
export async function reverifySinglePakMod(modId) {
  if (
    !hasTauri() ||
    !modId ||
    state.isVerifyingPaks ||
    state.pakBusy[modId] ||
    state.pakVerifyingById[modId]
  ) {
    return;
  }
  const overview = state.pakMods;
  const mods = overview && Array.isArray(overview.mods) ? overview.mods : [];
  let targetMod = null;
  for (let i = 0; i < mods.length; i++) {
    if (mods[i].id === modId) {
      targetMod = mods[i];
      break;
    }
  }
  if (!targetMod) {
    return;
  }

  const prevUrl = resolvePakEffectiveImageUrl(targetMod);
  if (prevUrl && state.pakImageState[prevUrl] === "error") {
    delete state.pakImageState[prevUrl];
    state.pakImageBustById[modId] = (state.pakImageBustById[modId] || 0) + 1;
  }

  state.pakVerifyingById[modId] = true;
  const targetCard = findPakModCard(modId);
  if (targetCard) {
    syncPakModCard(targetCard, targetMod, overview);
  }

  try {
    const updated = await invokeCmd("verify_single_pak_mod", { modId: modId });
    delete state.pakVerifyingById[modId];
    if (updated && state.pakMods && Array.isArray(state.pakMods.mods)) {
      let attentionCount = 0;
      for (let j = 0; j < state.pakMods.mods.length; j++) {
        if (state.pakMods.mods[j].id === modId) {
          state.pakMods.mods[j] = updated;
        }
        if (state.pakMods.mods[j].needsAttention) {
          attentionCount += 1;
        }
      }
      state.pakMods.attentionCount = attentionCount;
      const cardAfter = findPakModCard(modId);
      if (cardAfter) {
        syncPakModCard(cardAfter, updated, state.pakMods);
      } else {
        renderPakModsSection();
      }
      renderPakTabBadge();
      if (updated.needsAttention) {
        showToast("「" + updated.name + "」: " + pakStatusLabel(updated.status), "warn");
      } else {
        showToast("「" + updated.name + "」の SHA-512 再検証が完了しました。", "success");
      }
    }
  } catch (err) {
    delete state.pakVerifyingById[modId];
    const cardAfter = findPakModCard(modId);
    if (cardAfter && state.pakMods) {
      syncPakModCard(cardAfter, targetMod, state.pakMods);
    }
    showToast("PAK MOD 再検証エラー: " + String(err), "error");
  }
}

/**
 * 進行中の PAK ダウンロードカードの進捗バーと統計テキストのみをインプレース更新し、
 * バッジの 3 ドットアニメーションやサムネイル DOM の再構築・リセットを防止する。
 * @param {{ modId: string, stage: string, downloadedBytes?: number, totalBytes?: number | null, percent?: number | null, speedBps?: number, message?: string }} ev 進捗イベント
 * @returns {boolean} 既存カードのインプレース更新に成功した場合 true
 */
export function updatePakProgressInPlace(ev) {
  renderPakTabBadge();
  if (!els.pakModList || !ev || !ev.modId) {
    return false;
  }
  const card = findPakModCard(ev.modId);
  if (!card || card.getAttribute("data-downloading") !== "1") {
    return false;
  }
  const fill = card.querySelector('[data-role="pak-progress-fill"]');
  const stageEl = card.querySelector('[data-role="pak-progress-stage"]');
  const statsEl = card.querySelector('[data-role="pak-progress-stats"]');
  if (!fill || !stageEl || !statsEl) {
    return false;
  }

  const hasPercent = typeof ev.percent === "number";
  fill.classList.toggle("is-indeterminate", !hasPercent);
  if (hasPercent) {
    fill.style.width = Math.max(0, Math.min(100, ev.percent)) + "%";
  } else {
    fill.style.width = "";
  }
  stageEl.textContent = ev.message || "処理中...";
  statsEl.textContent = formatProgressStatsText(ev);
  return true;
}

/**
 * バックエンドから最新の PAK MOD 検証状態を取得して再描画する。
 * @param {boolean} showDoneToast 完了トーストを表示する場合 true
 */
export async function refreshPakModsStatus(showDoneToast) {
  if (!hasTauri()) {
    return;
  }
  if (showDoneToast) {
    state.pakImageState = {};
    state.pakImageCacheBust += 1;
  }
  state.pakVerifyingById = {};
  state.pakVerifySeq += 1;
  const reqSeq = state.pakVerifySeq;
  const targetExePath = state.config.exePath;
  state.isVerifyingPaks = true;
  renderPakModsSection();
  try {
    const overview = await invokeCmd("get_pak_mods_status");
    if (reqSeq !== state.pakVerifySeq) {
      return;
    }
    state.isVerifyingPaks = false;
    state.pakLoaded = true;
    state.lastVerifiedExePath = targetExePath;
    if (overview) {
      state.pakMods = overview;
      renderPakModsSection();
      if (showDoneToast) {
        if (overview.attentionCount > 0) {
          showToast(
            "再検証完了: 要確認の PAK MOD が " + overview.attentionCount + " 件あります。",
            "warn"
          );
        } else {
          showToast("PAK MOD の SHA-512 再検証が完了しました。", "success");
        }
      }
    } else {
      renderPakModsSection();
    }
  } catch (err) {
    if (reqSeq !== state.pakVerifySeq) {
      return;
    }
    state.isVerifyingPaks = false;
    renderPakModsSection();
    showToast("PAK MOD 検証エラー: " + String(err), "error");
  }
}

/**
 * 指定された PAK MOD の Cloudflare R2 ダウンロード・SHA-512 検証・公式署名配置を実行する。
 * @param {string} modId 対象 MOD 識別子
 */
export async function startPakModDownload(modId) {
  if (!hasTauri() || state.pakBusy[modId]) {
    return;
  }
  state.pakBusy[modId] = true;
  state.pakProgress[modId] = {
    modId: modId,
    stage: "connecting",
    downloadedBytes: 0,
    totalBytes: null,
    percent: null,
    speedBps: 0,
    message: "配布サーバーへ接続中...",
  };
  renderPakModsSection();
  try {
    const overview = await invokeCmd("download_pak_mod", { modId: modId });
    delete state.pakBusy[modId];
    delete state.pakProgress[modId];
    if (overview) {
      state.pakMods = overview;
    }
    renderPakModsSection();
    showToast("PAK MOD のダウンロードと検証が完了しました。", "success");
  } catch (err) {
    delete state.pakBusy[modId];
    delete state.pakProgress[modId];
    const msg = String(err);
    showToast(msg, msg.indexOf("キャンセル") >= 0 ? "warn" : "error");
    await refreshPakModsStatus(false);
  }
}

/**
 * 進行中の PAK MOD ダウンロードへキャンセルシグナルを送信する。
 * @param {string} modId 対象 MOD 識別子
 */
export async function cancelPakModDownload(modId) {
  if (!hasTauri()) {
    return;
  }
  try {
    await invokeCmd("cancel_pak_mod_download", { modId: modId });
  } catch (err) {
    showToast("キャンセル要求エラー: " + String(err), "error");
  }
}

/**
 * 公式署名ファイルから対象 PAK MOD の `.sig` をローカル修復する。
 * @param {string} modId 対象 MOD 識別子
 */
export async function repairPakModSig(modId) {
  if (!hasTauri() || state.pakBusy[modId]) {
    return;
  }
  state.pakBusy[modId] = true;
  renderPakModsSection();
  try {
    const overview = await invokeCmd("repair_pak_mod_sig", { modId: modId });
    delete state.pakBusy[modId];
    if (overview) {
      state.pakMods = overview;
    }
    renderPakModsSection();
    showToast("公式署名ファイルを修復しました。", "success");
  } catch (err) {
    delete state.pakBusy[modId];
    renderPakModsSection();
    showToast("署名修復エラー: " + String(err), "error");
  }
}

/**
 * 削除確認モーダル内のボタン状態と文言を削除処理中フラグに応じて同期する。
 */
export function syncPakDeleteModalButtons() {
  const busy = Boolean(state.isDeletingPak);
  if (els.pakDeleteCancelBtn) {
    els.pakDeleteCancelBtn.disabled = busy;
  }
  if (els.pakDeleteCloseBtn) {
    els.pakDeleteCloseBtn.disabled = busy;
  }
  if (els.pakDeleteConfirmBtn) {
    els.pakDeleteConfirmBtn.disabled = busy;
    els.pakDeleteConfirmBtn.textContent = busy ? "削除中..." : "削除する";
  }
}

/**
 * 選択された PAK MOD の削除確認モーダルを表示する。
 * @param {{ id: string, name: string, pakFilename: string, sigFilename: string }} mod 削除対象 MOD 情報
 */
export function openPakDeleteModal(mod) {
  if (!mod || state.isDeletingPak || state.pakBusy[mod.id] || !els.pakDeleteModalBackdrop) {
    return;
  }
  state.pendingDeleteMod = {
    id: mod.id,
    name: mod.name,
    pakFilename: mod.pakFilename,
    sigFilename: mod.sigFilename,
  };
  if (els.pakDeleteTargetName) {
    els.pakDeleteTargetName.textContent = mod.name;
  }
  if (els.pakDeletePakFile) {
    els.pakDeletePakFile.textContent = mod.pakFilename;
  }
  if (els.pakDeleteSigFile) {
    els.pakDeleteSigFile.textContent = mod.sigFilename;
  }
  syncPakDeleteModalButtons();
  els.pakDeleteModalBackdrop.classList.add("is-open");
  els.pakDeleteModalBackdrop.setAttribute("aria-hidden", "false");
  if (els.pakDeleteCancelBtn) {
    els.pakDeleteCancelBtn.focus();
  }
}

/**
 * PAK MOD 削除確認モーダルを閉じる（削除処理実行中は閉じない）。
 */
export function closePakDeleteModal() {
  if (state.isDeletingPak) {
    return;
  }
  state.pendingDeleteMod = null;
  if (els.pakDeleteModalBackdrop) {
    els.pakDeleteModalBackdrop.classList.remove("is-open");
    els.pakDeleteModalBackdrop.setAttribute("aria-hidden", "true");
  }
}

/**
 * 削除確認モーダルで確定された PAK MOD を `~dh_tool_mods` から削除する。
 */
export async function confirmDeletePakMod() {
  const target = state.pendingDeleteMod;
  if (!hasTauri() || !target || state.isDeletingPak || state.pakBusy[target.id]) {
    return;
  }
  state.isDeletingPak = true;
  state.pakBusy[target.id] = true;
  syncPakDeleteModalButtons();
  renderPakModsSection();
  try {
    const overview = await invokeCmd("delete_pak_mod", { modId: target.id });
    delete state.pakBusy[target.id];
    state.isDeletingPak = false;
    closePakDeleteModal();
    if (overview) {
      state.pakMods = overview;
    }
    renderPakModsSection();
    showToast("「" + target.name + "」を ~dh_tool_mods から削除しました。", "warn");
  } catch (err) {
    delete state.pakBusy[target.id];
    state.isDeletingPak = false;
    syncPakDeleteModalButtons();
    renderPakModsSection();
    showToast("削除エラー: " + String(err), "error");
  }
}

// ==================== PAK MOD イベント登録 ====================

/**
 * PAK MOD 管理タブ、削除確認モーダルおよびプレビューモーダルのイベントを登録する。
 */
export function bindPakModEvents() {
  if (els.pakDeleteCloseBtn) {
    els.pakDeleteCloseBtn.addEventListener("click", closePakDeleteModal);
  }

  if (els.pakDeleteCancelBtn) {
    els.pakDeleteCancelBtn.addEventListener("click", closePakDeleteModal);
  }

  if (els.pakDeleteConfirmBtn) {
    els.pakDeleteConfirmBtn.addEventListener("click", function () {
      confirmDeletePakMod();
    });
  }

  if (els.pakDeleteModalBackdrop) {
    els.pakDeleteModalBackdrop.addEventListener("click", function (event) {
      if (event.target === els.pakDeleteModalBackdrop) {
        closePakDeleteModal();
      }
    });
  }

  if (els.pakImageCloseBtn) {
    els.pakImageCloseBtn.addEventListener("click", closePakImageModal);
  }

  if (els.pakImageModalBackdrop) {
    els.pakImageModalBackdrop.addEventListener("click", function (event) {
      if (event.target === els.pakImageModalBackdrop) {
        closePakImageModal();
      }
    });
  }

  if (els.openPakFolderBtn) {
    els.openPakFolderBtn.addEventListener("click", async function () {
      try {
        await invokeCmd("open_pak_mods_folder");
      } catch (err) {
        showToast("フォルダ表示エラー: " + String(err), "error");
      }
    });
  }

  if (els.reverifyAllPaksBtn) {
    els.reverifyAllPaksBtn.addEventListener("click", function () {
      refreshPakModsStatus(true);
    });
  }
}
