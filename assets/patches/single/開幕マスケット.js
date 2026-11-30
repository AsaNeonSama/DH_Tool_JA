/**
 * 開幕マスケット
 * 武器庫の暗証番号照合を常に成功させ、試合開始直後から武器庫を開放可能にする。
 */

// ============================================================================
// 1. 定数・アドレス定義
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var RVA_ARMORY_LOCK_HAS_CORRECT_COMBINATION = 0xE73240;

var base = Module.findBaseAddress(MODULE_NAME);
var UDH_ArmoryLockComponent_HasCorrectCombination_addr = base.add(RVA_ARMORY_LOCK_HAS_CORRECT_COMBINATION);

// ============================================================================
// 2. フックハンドラ定義
// ============================================================================

/**
 * 暗証番号チェックの戻り値を常に true (1) へ差し替える。
 * @param {InvocationReturnValue} ret - ネイティブ関数の戻り値ラッパー
 */
function onHasCorrectCombinationLeave(ret) {
    try {
        ret.replace(ptr(1));
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(UDH_ArmoryLockComponent_HasCorrectCombination_addr, {
    onLeave: onHasCorrectCombinationLeave,
});
