/**
 * @fileoverview 管理者コンソールログおよびサーバー稼働ログの DOM 描画ユーティリティ。
 */

import { byId } from "./dom.js";

/**
 * コンソールログまたはサーバーログ 1 件分の DOM 行要素を生成する。
 * @param {Record<string, any>} entry ログエントリ
 * @param {boolean} isConsole 管理者コンソールログの場合 true
 * @returns {HTMLDivElement} ログ行 DOM 要素
 */
function createLogEntryElement(entry, isConsole) {
  const line = document.createElement("div");
  line.className = "log-line";

  const timeEl = document.createElement("span");
  timeEl.className = "log-time";
  timeEl.textContent = "[" + (entry.time || "") + "]";

  const tagEl = document.createElement("span");
  const tone = isConsole ? (entry.tone || "info") : (entry.level || "info");
  tagEl.className = "log-tag tone-" + tone;
  tagEl.textContent = isConsole ? (entry.category || "") : (entry.level || "INFO").toUpperCase();

  const msgEl = document.createElement("span");
  msgEl.className = "log-msg selectable";
  msgEl.textContent = isConsole ? (entry.detail || "") : (entry.message || "");

  line.appendChild(timeEl);
  line.appendChild(tagEl);
  line.appendChild(msgEl);
  return line;
}

/**
 * 新規ログ 1 件を O(1) でログボックスへ追記し、上限超過分の最古行を削除して末尾へスクロールする。
 * @param {string} containerId ログコンテナ要素 ID
 * @param {Record<string, any>} entry 追加ログエントリ
 * @param {number} maxEntries 最大表示行数
 * @param {boolean} isConsole 管理者コンソールログの場合 true
 */
export function appendLogEntry(containerId, entry, maxEntries, isConsole) {
  const box = byId(containerId);
  if (!box || !entry) return;
  const firstChild = box.firstElementChild;
  if (firstChild && firstChild.classList.contains("log-empty")) {
    box.textContent = "";
  }
  box.appendChild(createLogEntryElement(entry, isConsole));
  while (box.children.length > maxEntries) {
    box.removeChild(box.firstElementChild);
  }
  box.scrollTop = box.scrollHeight;
}

/**
 * コンソールログまたはサーバーログの配列を単一行ログボックスへ全件描画し末尾へスクロールする。
 * @param {string} containerId ログコンテナ要素 ID
 * @param {Array<Record<string, any>>} entries ログエントリ一覧
 * @param {string} emptyText 空時のプレースホルダー文言
 * @param {boolean} isConsole 管理者コンソールログの場合 true
 */
export function renderLogEntries(containerId, entries, emptyText, isConsole) {
  const box = byId(containerId);
  if (!box) return;
  box.textContent = "";
  if (!entries || entries.length === 0) {
    const empty = document.createElement("div");
    empty.className = "log-empty";
    empty.textContent = emptyText;
    box.appendChild(empty);
    return;
  }
  const frag = document.createDocumentFragment();
  for (let i = 0; i < entries.length; i++) {
    frag.appendChild(createLogEntryElement(entries[i], isConsole));
  }
  box.appendChild(frag);
  box.scrollTop = box.scrollHeight;
}
