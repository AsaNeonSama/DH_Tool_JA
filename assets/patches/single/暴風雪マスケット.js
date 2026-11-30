/**
 * 暴風雪マスケット
 * 終盤の暴風雪開始後 (ADH_GameStateBase::bBlizzardStarted +0x359)、暗証番号なしで武器庫を開放可能にする。
 * 暴風雪開始前は通常の暗証番号チェックを維持する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';

var RVA_ARMORY_LOCK_HAS_CORRECT_COMBINATION = 0xE73240;
var RVA_UOBJECT_GET_WORLD = 0x13075A0;
var RVA_GWORLD = 0x46ED420;

var OFF_UWORLD_GAMESTATE = 0x120;
var OFF_GAMESTATE_BLIZZARD_STARTED = 0x359;

var base = Module.findBaseAddress(MODULE_NAME);
var UDH_ArmoryLockComponent_HasCorrectCombination_addr = base.add(RVA_ARMORY_LOCK_HAS_CORRECT_COMBINATION);
var GWorld = base.add(RVA_GWORLD);

var UObject_GetWorld = new NativeFunction(
    base.add(RVA_UOBJECT_GET_WORLD),
    'pointer',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

// ============================================================================
// 2. フックハンドラ定義
// ============================================================================

/**
 * 暗証番号チェック対象コンポーネントのポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: UDH_ArmoryLockComponent）
 */
function onHasCorrectCombinationEnter(args) {
    try {
        this.armoryLockComponent = args[0];
    } catch (e) {}
}

/**
 * 暴風雪が開始済みであれば暗証番号チェックの戻り値を true (1) に差し替える。
 * @param {InvocationReturnValue} ret - ネイティブ関数の戻り値ラッパー
 */
function onHasCorrectCombinationLeave(ret) {
    try {
        if ((ret.toInt32() & 1) !== 0) {
            return;
        }
        var world = ptr(0);
        var lockComp = this.armoryLockComponent;
        if (lockComp && !lockComp.isNull()) {
            world = UObject_GetWorld(lockComp);
        }
        if (world.isNull()) {
            world = GWorld.readPointer();
        }
        if (world.isNull()) {
            return;
        }
        var gameState = world.add(OFF_UWORLD_GAMESTATE).readPointer();
        if (gameState.isNull()) {
            return;
        }
        var blizzardStarted = gameState.add(OFF_GAMESTATE_BLIZZARD_STARTED).readU8();
        if (blizzardStarted !== 0) {
            ret.replace(ptr(1));
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(UDH_ArmoryLockComponent_HasCorrectCombination_addr, {
    onEnter: onHasCorrectCombinationEnter,
    onLeave: onHasCorrectCombinationLeave,
});
