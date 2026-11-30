/**
 * Windows 環境向け NativeFunction 前処理スクリプト。
 * すべてのネイティブ関数呼び出しに exceptions:"propagate" を既定適用し、
 * UE4 の OutputDebugStringW (0x4001000A) 等で Frida の VEH が異常終了するのを防止する。
 */
(function () {
  // --- 参照・定数定義 ---
  var _NF = NativeFunction;

  // --- ヘルパー関数 ---
  /**
   * exceptions:"propagate" を既定適用して NativeFunction を生成する。
   * @param {NativePointer} address 呼び出し先ネイティブ関数アドレス
   * @param {string|Array} retType 戻り値の型指定
   * @param {Array} argTypes 引数の型指定配列
   * @param {string|Object} [options] ABI 名またはオプションオブジェクト
   * @returns {NativeFunction} 例外伝播設定済みの NativeFunction インスタンス
   */
  function _PNF(address, retType, argTypes, options) {
    var resolved = (options === undefined || options === null)
      ? { exceptions:"propagate" }
      : (typeof options === "string"
        ? { abi: options, exceptions:"propagate" }
        : Object.assign({ exceptions:"propagate" }, options));
    return new _NF(address, retType, argTypes, resolved);
  }

  // --- 実行処理 ---
  _PNF.prototype = _NF.prototype;
  globalThis.NativeFunction = _PNF;
})();

