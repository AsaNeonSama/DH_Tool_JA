/**
 * 八艘飛び
 * プレイヤーのジャンプ初速を4倍に強化し、落下ダメージを完全に無効化する。
 */

// ============================================================================
// 1. 定数・アドレス・コールバック定義
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var JUMP_SCALE = 4.0;

var RVA_CHARACTER_MOVEMENT_DO_JUMP = 0x2419404;
var RVA_CHARACTER_TAKE_FALLING_DAMAGE = 0xD74200;

var OFF_MOVEMENT_VELOCITY_Z = 0xCC;

var base = Module.findBaseAddress(MODULE_NAME);
var UCharacterMovementComponent_DoJump_addr = base.add(RVA_CHARACTER_MOVEMENT_DO_JUMP);
var ADH_Character_TakeFallingDamage_addr = base.add(RVA_CHARACTER_TAKE_FALLING_DAMAGE);

// QuickJS の GC によるトランポリン解放を防ぐため、トップレベルスコープで保持する
var noopTakeFallingDamage = new NativeCallback(
    noopTakeFallingDamageHandler,
    'void',
    ['pointer', 'pointer', 'pointer'],
    'win64'
);

// ============================================================================
// 2. フックハンドラ定義
// ============================================================================

/**
 * ジャンプ処理時の Z 軸速度に倍率を掛けて跳躍力を引き上げる。
 * @param {InvocationArguments} args - 関数引数
 */
function onDoJumpEnter(args) {
    try {
        var component = this.context.rbx;
        if (!component || component.isNull()) {
            return;
        }
        var velocityZPtr = component.add(OFF_MOVEMENT_VELOCITY_Z);
        var curZ = velocityZPtr.readFloat();
        if (Number.isFinite(curZ)) {
            velocityZPtr.writeFloat(curZ * JUMP_SCALE);
        }
    } catch (e) {}
}

/**
 * 落下ダメージ処理を無効化する空ハンドラ。
 */
function noopTakeFallingDamageHandler() {}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(UCharacterMovementComponent_DoJump_addr, {
    onEnter: onDoJumpEnter,
});

Interceptor.replace(ADH_Character_TakeFallingDamage_addr, noopTakeFallingDamage);
