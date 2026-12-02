/**
 * @fileoverview 実行ログの表示設定永続化、リングバッファ追記、フィルタ描画およびログ操作イベント。
 */

import { MAX_LOG_ENTRIES, VIEW_PREFS_STORAGE_KEY, VALID_LOG_FILTERS } from "./constants.js";
import { state } from "./state.js";
import { els } from "./dom.js";
import { hasTauri, invokeCmd } from "./ipc.js";
import { formatNow } from "./format.js";
import { showToast } from "./ui-widgets.js";

// ==================== ログ設定・描画関数 ====================

/**
 * localStorage から保存済みのログ表示設定を読み込む。
 * @returns {{ logFilter: string, autoScroll: boolean }} 復元された表示設定
 */
export function loadViewPrefs() {
  try {
    const raw = window.localStorage.getItem(VIEW_PREFS_STORAGE_KEY);
    if (!raw) {
      return { logFilter: "ALL", autoScroll: true };
    }
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") {
      return { logFilter: "ALL", autoScroll: true };
    }
    const filter =
      typeof parsed.logFilter === "string" && VALID_LOG_FILTERS.has(parsed.logFilter)
        ? parsed.logFilter
        : "ALL";
    return {
      logFilter: filter,
      autoScroll: typeof parsed.autoScroll === "boolean" ? parsed.autoScroll : true,
    };
  } catch (_) {
    return { logFilter: "ALL", autoScroll: true };
  }
}

/**
 * 現在のログフィルターと自動スクロール設定を localStorage へ保存する。
 */
export function saveViewPrefs() {
  try {
    window.localStorage.setItem(
      VIEW_PREFS_STORAGE_KEY,
      JSON.stringify({
        logFilter: state.logFilter,
        autoScroll: Boolean(els.autoScrollToggle && els.autoScrollToggle.checked),
      })
    );
  } catch (_) {
    // ストレージ容量超過やアクセス制限時は無視する
  }
}

/**
 * ログ項目が指定フィルター条件に一致するかを判定する。
 * @param {{ level: string, category: string }} item 正規化済みログ項目
 * @param {string} filter フィルター種別
 * @returns {boolean} 表示対象であれば true
 */
export function matchesLogFilter(item, filter) {
  if (filter === "ALL") {
    return true;
  }
  if (filter === "ERR") {
    return item.level === "ERR" || item.level === "WARN";
  }
  return item.category === filter;
}

/**
 * 単一ログ項目に対応する DOM 行要素を生成する。
 * @param {{ timestamp: string, level: string, category: string, source: string, message: string }} item 正規化済みログ項目
 * @returns {HTMLDivElement} ログ行 DOM 要素
 */
export function createLogLineElement(item) {
  const line = document.createElement("div");
  const lvlLower = item.level.toLowerCase();
  line.className = "log-line level-" + lvlLower;

  const timeEl = document.createElement("span");
  timeEl.className = "log-time";
  timeEl.textContent = "[" + item.timestamp + "]";

  const tagEl = document.createElement("span");
  tagEl.className = "log-tag log-tag-" + lvlLower;
  tagEl.textContent = item.level;

  const catEl = document.createElement("span");
  catEl.className = "log-cat";
  catEl.textContent = "[" + item.category + "]";

  const srcEl = document.createElement("span");
  srcEl.className = "log-src";
  srcEl.textContent = item.source + ":";

  const msgEl = document.createElement("span");
  msgEl.className = "log-msg";
  msgEl.textContent = item.message;

  line.appendChild(timeEl);
  line.appendChild(tagEl);
  line.appendChild(catEl);
  line.appendChild(srcEl);
  line.appendChild(msgEl);
  return line;
}

/**
 * 新規ログ 1 件を O(1) でログ領域へ差分追記し、上限超過時の最古行削除も同期する。
 * @param {{ timestamp: string, level: string, category: string, source: string, message: string }} entry 追加ログ項目
 * @param {{ timestamp: string, level: string, category: string, source: string, message: string } | null} evicted 上限超過で押し出された最古ログ項目
 */
export function appendLogEntryToFeed(entry, evicted) {
  if (!els.logFeed) {
    return;
  }
  const filter = state.logFilter;
  const evictedVisible = Boolean(evicted && matchesLogFilter(evicted, filter));
  const addedVisible = matchesLogFilter(entry, filter);

  if (evictedVisible) {
    const firstLine = els.logFeed.firstElementChild;
    if (firstLine && firstLine.classList.contains("log-line")) {
      els.logFeed.removeChild(firstLine);
    }
    state.visibleLogCount = Math.max(0, state.visibleLogCount - 1);
  }

  if (addedVisible) {
    const firstChild = els.logFeed.firstElementChild;
    if (firstChild && firstChild.classList.contains("log-empty")) {
      els.logFeed.textContent = "";
    }
    els.logFeed.appendChild(createLogLineElement(entry));
    state.visibleLogCount += 1;
  }

  if (state.visibleLogCount === 0) {
    const emptyText =
      state.logs.length === 0 ? "ログ待機中..." : "該当するログはありません。";
    const firstChild = els.logFeed.firstElementChild;
    if (firstChild && firstChild.classList.contains("log-empty")) {
      if (firstChild.textContent !== emptyText) {
        firstChild.textContent = emptyText;
      }
    } else {
      els.logFeed.textContent = "";
      const empty = document.createElement("div");
      empty.className = "log-empty";
      empty.textContent = emptyText;
      els.logFeed.appendChild(empty);
    }
  }

  if (els.logCountPill) {
    els.logCountPill.textContent = state.visibleLogCount + "件";
  }
  if (addedVisible && els.autoScrollToggle && els.autoScrollToggle.checked) {
    els.logFeed.scrollTop = els.logFeed.scrollHeight;
  }
}

/**
 * ログ項目を正規化してリングバッファへ追加し、実行ログ表示へ差分反映する。
 * @param {{ timestamp?: string, level?: string, category?: string, source?: string, message?: string } | null | undefined} entry ログ項目
 */
export function pushLog(entry) {
  if (!entry) {
    return;
  }
  const normalized = {
    timestamp: entry.timestamp || formatNow(),
    level: String(entry.level || "INFO").toUpperCase(),
    category: String(entry.category || "SYS").toUpperCase(),
    source: entry.source || "launcher",
    message: entry.message || "",
  };
  let evicted = null;
  state.logs.push(normalized);
  if (state.logs.length > MAX_LOG_ENTRIES) {
    evicted = state.logs.shift() || null;
  }
  appendLogEntryToFeed(normalized, evicted);
}

/**
 * 選択中のフィルター条件でログ一覧を絞り込み、実行ログ領域全体を再描画する。
 */
export function renderLogs() {
  if (!els.logFeed) {
    return;
  }
  const filter = state.logFilter;
  const filtered = state.logs.filter(function (item) {
    return matchesLogFilter(item, filter);
  });

  state.visibleLogCount = filtered.length;
  if (els.logCountPill) {
    els.logCountPill.textContent = filtered.length + "件";
  }
  els.logFeed.textContent = "";

  if (filtered.length === 0) {
    const empty = document.createElement("div");
    empty.className = "log-empty";
    empty.textContent =
      state.logs.length === 0 ? "ログ待機中..." : "該当するログはありません。";
    els.logFeed.appendChild(empty);
    return;
  }

  const frag = document.createDocumentFragment();
  for (let i = 0; i < filtered.length; i++) {
    frag.appendChild(createLogLineElement(filtered[i]));
  }

  els.logFeed.appendChild(frag);
  if (els.autoScrollToggle && els.autoScrollToggle.checked) {
    els.logFeed.scrollTop = els.logFeed.scrollHeight;
  }
}

// ==================== ログイベント登録 ====================

/**
 * ログフィルター、自動追従、コピーおよびクリアボタンのイベントを登録する。
 * @param {{ logFilter: string, autoScroll: boolean }} savedPrefs 復元された表示設定
 */
export function bindLogEvents(savedPrefs) {
  const filterBtns = els.filterBtns;
  for (let i = 0; i < filterBtns.length; i++) {
    const btnFilter = filterBtns[i].getAttribute("data-filter") || "ALL";
    filterBtns[i].classList.toggle("is-active", btnFilter === state.logFilter);
    filterBtns[i].addEventListener("click", function () {
      for (let j = 0; j < filterBtns.length; j++) {
        filterBtns[j].classList.remove("is-active");
      }
      this.classList.add("is-active");
      state.logFilter = this.getAttribute("data-filter") || "ALL";
      saveViewPrefs();
      renderLogs();
    });
  }

  if (els.autoScrollToggle) {
    els.autoScrollToggle.checked = savedPrefs.autoScroll;
    els.autoScrollToggle.addEventListener("change", function () {
      saveViewPrefs();
    });
  }

  if (els.copyLogBtn) {
    els.copyLogBtn.addEventListener("click", async function () {
      const text = state.logs
        .map(function (l) {
          return (
            "[" +
            l.timestamp +
            "] [" +
            l.level +
            "] [" +
            l.category +
            "] " +
            l.source +
            ": " +
            l.message
          );
        })
        .join("\n");
      if (!text) {
        showToast("コピー対象のログがありません。", "warn");
        return;
      }
      try {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          await navigator.clipboard.writeText(text);
          showToast("ログをコピーしました。", "success");
        } else {
          showToast("クリップボード API を利用できません。", "error");
        }
      } catch (err) {
        showToast("ログコピー失敗: " + String(err), "error");
      }
    });
  }

  if (els.clearLogBtn) {
    els.clearLogBtn.addEventListener("click", async function () {
      state.logs = [];
      renderLogs();
      if (hasTauri()) {
        try {
          await invokeCmd("clear_logs");
        } catch (_) {
          // バックエンド側のログクリア失敗時は画面上の消去状態を維持する
        }
      }
    });
  }
}
