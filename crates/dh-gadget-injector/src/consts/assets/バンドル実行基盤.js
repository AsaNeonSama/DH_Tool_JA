/**
 * Frida Gadget バンドル実行基盤スクリプト。
 * Frida 16 -> 17 互換シム、ループバック NDJSON ログ・ハンドシェイク通信
 * (ファイルフォールバック付き)、および MOD 単位の隔離実行ループを提供する。
 */

  // ==========================================================================
  // セクション 1: 定数・互換オブジェクト・状態変数定義
  // ==========================================================================

  /** Frida 16 互換 Module ラッパーオブジェクト */
  var __compatModule = Object.create(Module);
  /** Frida 16 互換 Memory ラッパーオブジェクト */
  var __compatMemory = Object.create(Memory);
  /** Memory.read* / Memory.write* 互換メソッド生成対象の型サフィックス一覧 */
  var __memSuffixes = [
    'S8', 'U8', 'S16', 'U16', 'S32', 'U32', 'S64', 'U64',
    'Short', 'UShort', 'Int', 'UInt', 'Long', 'ULong',
    'Float', 'Double', 'Pointer', 'ByteArray',
    'CString', 'Utf8String', 'Utf16String', 'AnsiString'
  ];

  /** 送信待機キューの保持上限件数 */
  var __MAX_QUEUE_ITEMS = 8192;
  /** ループバック TCP 接続の最大試行回数 */
  var __MAX_CONNECT_ATTEMPTS = 5;
  /** ループバック TCP 再接続の待機時間 (ミリ秒) */
  var __CONNECT_RETRY_MS = 100;

  /** 未送信 NDJSON パケットを保持するリング風キュー本体 */
  var __logQueue = [];
  /** 未送信キューの先頭読み出しインデックス (O(1) ドロップ用) */
  var __logQueueHead = 0;
  /** ループバック TCP の出力ストリーム */
  var __logOutput = null;
  /** 非同期 writeAll 実行中フラグ */
  var __logWriting = false;
  /** ファイル直接追記フォールバックへ移行済みかを示すフラグ */
  var __logFallback = false;
  /** 現在のループバック接続試行回数 */
  var __connectAttempts = 0;

  // ==========================================================================
  // セクション 2: ヘルパー関数定義
  // ==========================================================================

  /**
   * 1 種類のメモリアクセス型サフィックスに対する read/write 互換関数を登録する。
   * @param {string} suffix 型サフィックス (例: 'U32', 'Utf16String')
   */
  function __registerCompatMemoryAccessor(suffix) {
    var readName = 'read' + suffix;
    var writeName = 'write' + suffix;
    __compatMemory[readName] = function (address) {
      var p = (address instanceof NativePointer) ? address : ptr(address);
      var rest = Array.prototype.slice.call(arguments, 1);
      return p[readName].apply(p, rest);
    };
    __compatMemory[writeName] = function (address) {
      var p = (address instanceof NativePointer) ? address : ptr(address);
      var rest = Array.prototype.slice.call(arguments, 1);
      return p[writeName].apply(p, rest);
    };
  }

  /**
   * Frida 16 -> 17 互換 API を __compatModule および __compatMemory へ設定する。
   */
  function __initCompatShims() {
    /**
     * モジュール名からベースアドレスを検索して返す (未発見時は null)。
     * @param {string} name モジュール名
     * @returns {NativePointer|null} ベースアドレスまたは null
     */
    __compatModule.findBaseAddress = function (name) {
      var m = Process.findModuleByName(name);
      return m ? m.base : null;
    };

    /**
     * モジュール名からベースアドレスを取得する (未発見時は例外を送出)。
     * @param {string} name モジュール名
     * @returns {NativePointer} ベースアドレス
     */
    __compatModule.getBaseAddress = function (name) {
      return Process.getModuleByName(name).base;
    };

    /**
     * 指定モジュール (または全モジュール) からエクスポート関数アドレスを検索する。
     * @param {string|null|undefined} moduleName 対象モジュール名 (null 時はグローバル検索)
     * @param {string} exportName エクスポート名
     * @returns {NativePointer|null} 関数アドレスまたは null
     */
    __compatModule.findExportByName = function (moduleName, exportName) {
      if (moduleName === null || moduleName === undefined) {
        if (typeof Module.findGlobalExportByName === 'function') {
          return Module.findGlobalExportByName(exportName);
        }
        return typeof Module.findExportByName === 'function'
          ? Module.findExportByName(null, exportName)
          : null;
      }
      var m = Process.findModuleByName(moduleName);
      return m ? m.findExportByName(exportName) : null;
    };

    /**
     * 指定モジュール (または全モジュール) からエクスポート関数アドレスを取得する。
     * @param {string|null|undefined} moduleName 対象モジュール名 (null 時はグローバル検索)
     * @param {string} exportName エクスポート名
     * @returns {NativePointer} 関数アドレス
     */
    __compatModule.getExportByName = function (moduleName, exportName) {
      if (moduleName === null || moduleName === undefined) {
        if (typeof Module.getGlobalExportByName === 'function') {
          return Module.getGlobalExportByName(exportName);
        }
        var found = __compatModule.findExportByName(null, exportName);
        if (found === null) {
          throw new Error('unable to find global export ' + exportName);
        }
        return found;
      }
      return Process.getModuleByName(moduleName).getExportByName(exportName);
    };

    /**
     * 指定モジュール内からシンボルアドレスを検索する。
     * @param {string} moduleName 対象モジュール名
     * @param {string} symbolName シンボル名
     * @returns {NativePointer|null} シンボルアドレスまたは null
     */
    __compatModule.findSymbolByName = function (moduleName, symbolName) {
      if (!moduleName) {
        return null;
      }
      var m = Process.findModuleByName(moduleName);
      if (m && typeof m.findSymbolByName === 'function') {
        return m.findSymbolByName(symbolName);
      }
      return typeof Module.findSymbolByName === 'function'
        ? Module.findSymbolByName(moduleName, symbolName)
        : null;
    };

    /**
     * 指定モジュール内からシンボルアドレスを取得する (未発見時は例外を送出)。
     * @param {string} moduleName 対象モジュール名
     * @param {string} symbolName シンボル名
     * @returns {NativePointer} シンボルアドレス
     */
    __compatModule.getSymbolByName = function (moduleName, symbolName) {
      var addr = __compatModule.findSymbolByName(moduleName, symbolName);
      if (addr === null) {
        throw new Error('unable to find symbol ' + symbolName + ' in ' + moduleName);
      }
      return addr;
    };

    /**
     * Frida 16 互換のダミー初期化呼び出しを提供する。
     * @param {string} name モジュール名
     */
    __compatModule.ensureInitialized = function (name) {
      try {
        Process.findModuleByName(name);
      } catch (e) {}
    };

    for (var mi = 0; mi < __memSuffixes.length; mi++) {
      __registerCompatMemoryAccessor(__memSuffixes[mi]);
    }
  }

  /**
   * 2 桁ゼロ埋め文字列を返す。
   * @param {number} n 対象の整数
   * @returns {string} 2 桁以上の文字列
   */
  function __pad2(n) {
    return n < 10 ? '0' + n : String(n);
  }

  /**
   * 現在日時を YYYY-MM-DD HH:MM:SS 形式でフォーマットする。
   * @returns {string} フォーマット済みタイムスタンプ文字列
   */
  function __formatNow() {
    var d = new Date();
    return d.getFullYear() + '-' + __pad2(d.getMonth() + 1) + '-' + __pad2(d.getDate())
      + ' ' + __pad2(d.getHours()) + ':' + __pad2(d.getMinutes()) + ':' + __pad2(d.getSeconds());
  }

  /**
   * JavaScript 文字列を UTF-8 の ArrayBuffer へエンコードする。
   * @param {string} str エンコード対象文字列
   * @returns {ArrayBuffer} UTF-8 バイト列バッファ
   */
  function __encodeUtf8(str) {
    var bytes = [];
    for (var i = 0; i < str.length; i++) {
      var code = str.charCodeAt(i);
      if (code < 0x80) {
        bytes.push(code);
      } else if (code < 0x800) {
        bytes.push(0xC0 | (code >> 6));
        bytes.push(0x80 | (code & 0x3F));
      } else if (code >= 0xD800 && code <= 0xDBFF) {
        if (i + 1 < str.length) {
          var low = str.charCodeAt(i + 1);
          if (low >= 0xDC00 && low <= 0xDFFF) {
            i += 1;
            var cp = 0x10000 + (((code & 0x3FF) << 10) | (low & 0x3FF));
            bytes.push(0xF0 | (cp >> 18));
            bytes.push(0x80 | ((cp >> 12) & 0x3F));
            bytes.push(0x80 | ((cp >> 6) & 0x3F));
            bytes.push(0x80 | (cp & 0x3F));
            continue;
          }
        }
        bytes.push(0xEF, 0xBF, 0xBD);
      } else if (code >= 0xDC00 && code <= 0xDFFF) {
        bytes.push(0xEF, 0xBF, 0xBD);
      } else {
        bytes.push(0xE0 | (code >> 12));
        bytes.push(0x80 | ((code >> 6) & 0x3F));
        bytes.push(0x80 | (code & 0x3F));
      }
    }
    return new Uint8Array(bytes).buffer;
  }

  /**
   * 待機キューの有効エントリを全件取り出してキューを初期化する。
   * @returns {Array<Object>} 取り出した未送信パケット配列
   */
  function __drainPendingQueue() {
    var items = (__logQueueHead > 0) ? __logQueue.slice(__logQueueHead) : __logQueue;
    __logQueue = [];
    __logQueueHead = 0;
    return items;
  }

  /**
   * ループバック通信不可時にログファイルを直接追記する。
   * @param {Object} obj 出力対象のログパケット
   */
  function __writeFallbackEntry(obj) {
    if (!__PATCH_LOG_PATH || !obj) {
      return;
    }
    if (obj.t !== 'LOG' && obj.t !== 'INIT_ERR') {
      return;
    }
    try {
      var level = obj.l || (obj.t === 'INIT_ERR' ? 'ERROR' : 'INFO');
      var file = obj.f || 'bundle';
      var msg = obj.m || '';
      var f = new File(__PATCH_LOG_PATH, 'a');
      try {
        f.write('[' + __formatNow() + '] [' + level + '] [' + file + '] ' + msg + '\n');
      } finally {
        f.close();
      }
    } catch (e) {}
  }

  /**
   * ファイル追記フォールバックモードへ移行し、未送信キューをすべてファイルへ書き出す。
   */
  function __enterFallback() {
    __logFallback = true;
    __logOutput = null;
    __logWriting = false;
    var pending = __drainPendingQueue();
    for (var i = 0; i < pending.length; i++) {
      __writeFallbackEntry(pending[i]);
    }
  }

  /**
   * 待機キュー内のパケットを NDJSON としてループバック TCP へ一括送信する。
   */
  function __flushQueue() {
    if (__logFallback || !__logOutput || __logWriting || __logQueue.length <= __logQueueHead) {
      return;
    }
    __logWriting = true;
    var batchObjs = __drainPendingQueue();
    var lines = [];
    for (var i = 0; i < batchObjs.length; i++) {
      try {
        lines.push(JSON.stringify(batchObjs[i]));
      } catch (e) {}
    }
    if (lines.length === 0) {
      __logWriting = false;
      return;
    }
    var buf = __encodeUtf8(lines.join('\n') + '\n');
    try {
      __logOutput.writeAll(buf).then(function () {
        __logWriting = false;
        if (__logQueue.length > __logQueueHead) {
          __flushQueue();
        }
      }).catch(function () {
        for (var j = 0; j < batchObjs.length; j++) {
          __writeFallbackEntry(batchObjs[j]);
        }
        __enterFallback();
      });
    } catch (e) {
      for (var k = 0; k < batchObjs.length; k++) {
        __writeFallbackEntry(batchObjs[k]);
      }
      __enterFallback();
    }
  }

  /**
   * セッションノンスを付与してパケットを送信キューへ追加する (上限超過時は O(1) で最古を破棄)。
   * @param {Object} obj 送信対象パケット
   */
  function __enqueue(obj) {
    obj.n = __SESSION_NONCE;
    if (__logFallback) {
      __writeFallbackEntry(obj);
      return;
    }
    if (__logQueue.length - __logQueueHead >= __MAX_QUEUE_ITEMS) {
      __logQueueHead += 1;
      if (__logQueueHead >= __MAX_QUEUE_ITEMS) {
        __logQueue = __logQueue.slice(__logQueueHead);
        __logQueueHead = 0;
      }
    }
    __logQueue.push(obj);
    __flushQueue();
  }

  /**
   * ライフサイクル通知パケット (MOD_OK / INIT_OK / INIT_ERR) を送信キューへ積む。
   * @param {string} type パケット種別
   * @param {string|null|undefined} fileName 対象スクリプト名
   * @param {string|null|undefined} message 補足メッセージ
   */
  function __emitStatus(type, fileName, message) {
    var packet = { t: type };
    if (fileName !== null && fileName !== undefined) {
      packet.f = String(fileName);
    }
    if (message !== null && message !== undefined) {
      packet.m = String(message);
    }
    __enqueue(packet);
  }

  /**
   * 通常ログパケット (LOG) を送信キューへ積む。
   * @param {string} level ログレベル ('INFO' | 'WARN' | 'ERROR')
   * @param {string} fileName 出力元スクリプト名
   * @param {string} message ログ本文
   */
  function __emitLog(level, fileName, message) {
    __enqueue({
      t: 'LOG',
      l: level,
      f: String(fileName),
      m: String(message)
    });
  }

  /**
   * 任意の JavaScript 値を例外安全に文字列化する。
   * @param {*} val 変換対象値
   * @returns {string} 文字列化結果
   */
  function __safeStringify(val) {
    if (typeof val === 'string') {
      return val;
    }
    if (val === undefined) {
      return 'undefined';
    }
    if (val === null) {
      return 'null';
    }
    try {
      var serialized = JSON.stringify(val);
      if (typeof serialized === 'string') {
        return serialized;
      }
    } catch (e) {}
    try {
      return String(val);
    } catch (e2) {
      return '[unprintable]';
    }
  }

  /**
   * console 呼び出し引数を空白区切り文字列へ連結する。
   * @param {IArguments} args 引数リスト
   * @returns {string} 連結済み文字列
   */
  function __formatArgs(args) {
    var parts = [];
    for (var i = 0; i < args.length; i++) {
      parts.push(__safeStringify(args[i]));
    }
    return parts.join(' ');
  }

  /**
   * MOD ごとに隔離された console オブジェクトを生成する。
   * @param {string} fileName 対象 MOD ファイル名
   * @returns {Object} log/info/debug/warn/error を持つ console ラッパー
   */
  function __makeConsole(fileName) {
    return {
      log: function () { __emitLog('INFO', fileName, __formatArgs(arguments)); },
      info: function () { __emitLog('INFO', fileName, __formatArgs(arguments)); },
      debug: function () { __emitLog('INFO', fileName, __formatArgs(arguments)); },
      warn: function () { __emitLog('WARN', fileName, __formatArgs(arguments)); },
      error: function () { __emitLog('ERROR', fileName, __formatArgs(arguments)); }
    };
  }

  /**
   * MOD ごとに隔離された send 関数を生成する。
   * @param {string} fileName 対象 MOD ファイル名
   * @returns {Function} ペイロードを INFO ログとして送出する関数
   */
  function __makeSend(fileName) {
    return function (payload) {
      __emitLog('INFO', fileName, __safeStringify(payload));
    };
  }

  /**
   * 接続失敗時に上限回数までリトライし、超過時はファイルフォールバックへ切り替える。
   */
  function __scheduleReconnectOrFallback() {
    if (__connectAttempts < __MAX_CONNECT_ATTEMPTS) {
      setTimeout(__connectLogChannel, __CONNECT_RETRY_MS);
    } else {
      __enterFallback();
    }
  }

  /**
   * ランチャー側のループバック NDJSON サーバーへ非同期接続する。
   */
  function __connectLogChannel() {
    if (__logFallback || __logOutput) {
      return;
    }
    if (!__LOG_PORT || __LOG_PORT <= 0) {
      __enterFallback();
      return;
    }
    __connectAttempts += 1;
    try {
      Socket.connect({ family: 'ipv4', host: '127.0.0.1', port: __LOG_PORT })
        .then(function (conn) {
          if (__logFallback) {
            return;
          }
          if (!conn || !conn.output) {
            __scheduleReconnectOrFallback();
            return;
          }
          __logOutput = conn.output;
          __flushQueue();
        })
        .catch(__scheduleReconnectOrFallback);
    } catch (e) {
      __scheduleReconnectOrFallback();
    }
  }

  /**
   * 登録済み MOD スクリプトを順番に隔離実行し、結果を MOD_OK / INIT_OK / INIT_ERR で通知する。
   */
  function __runMods() {
    var hadInitError = false;
    for (var i = 0; i < __MODS.length; i++) {
      var mod = __MODS[i];
      var modConsole = __makeConsole(mod.fileName);
      var modSend = __makeSend(mod.fileName);
      try {
        var runner = new Function('console', 'send', 'Module', 'Memory', mod.source);
        runner(modConsole, modSend, __compatModule, __compatMemory);
        __emitStatus('MOD_OK', mod.fileName, null);
      } catch (err) {
        hadInitError = true;
        var detail = (err && err.stack) ? String(err.stack) : String(err);
        var msg = (err && err.message) ? String(err.message) : String(err);
        __emitLog('ERROR', mod.fileName, detail);
        __emitStatus('INIT_ERR', mod.fileName, msg);
        break;
      }
    }
    if (!hadInitError) {
      __emitStatus('INIT_OK', 'bundle', null);
    }
  }

  // ==========================================================================
  // セクション 3: 初期化・実行呼び出し
  // ==========================================================================

  __initCompatShims();
  // 同期フック登録が完了してから Winsock 接続を開始する。
  setTimeout(__connectLogChannel, 0);
  __runMods();
