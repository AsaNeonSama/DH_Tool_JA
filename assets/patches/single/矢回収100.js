/**
 * 矢回収100%（劣化なし）
 * ADH_Character::DeathInventorySpawnPct (+0x634) を 0.5f から 1.0f へ変更し、
 * 死体に刺さった矢の50%消失を防いで100%回収可能にする。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・期待バイト列定義
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';

var RVA_CHARACTER_CTOR_SPAWN_PCT_PATCH = 0xD42DA6;
var RVA_CHARACTER_ADD_DEATH_INVENTORY = 0xD46930;

var OFF_CHARACTER_DEATH_INVENTORY_SPAWN_PCT = 0x634;
var SPAWN_PCT_PATCH_OFFSET = 9;
var SPAWN_PCT_PATCH_BYTE_1_0F = 0x80;

// 0xD42DA6 の期待命令列: mov qword ptr [r14+634h], 3F000000h (0.5f)
// +9バイト目 (0xD42DAF) を 0x00 -> 0x80 に書き換えて即値を 3F800000h (1.0f) へ変更する
var EXPECTED_CTOR_BYTES = [0x49, 0xC7, 0x86, 0x34, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3F];

var moduleBase = Module.findBaseAddress(MODULE_NAME);
var ADH_Character_ctor_SpawnPctPatch_addr = moduleBase.add(RVA_CHARACTER_CTOR_SPAWN_PCT_PATCH);
var ADH_Character_AddDeathInventory_addr = moduleBase.add(RVA_CHARACTER_ADD_DEATH_INVENTORY);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 指定アドレスの機械語バイト列が期待パターンと完全一致するか検証する。
 * @param {NativePointer} addr - 検証開始アドレス
 * @param {number[]} expected - 期待するバイト列
 * @returns {boolean} 一致する場合 true
 */
function matchesExpectedBytes(addr, expected) {
    var raw = addr.readByteArray(expected.length);
    if (!raw) {
        return false;
    }
    var view = new Uint8Array(raw);
    for (var i = 0; i < expected.length; i++) {
        if (view[i] !== expected[i]) {
            return false;
        }
    }
    return true;
}

/**
 * コンストラクタの即値バイトを 1.0f 用に書き換えるパッチコールバック。
 * @param {NativePointer} code - 書き込み可能なコードポインタ
 */
function writeSpawnPctPatchByte(code) {
    code.writeU8(SPAWN_PCT_PATCH_BYTE_1_0F);
}

/**
 * 注入前に生成済みのキャラクターに対しても死亡インベントリ追加時に 1.0f を適用する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_Character）
 */
function onAddDeathInventoryEnter(args) {
    try {
        var characterPtr = args[0];
        if (!characterPtr.isNull()) {
            characterPtr.add(OFF_CHARACTER_DEATH_INVENTORY_SPAWN_PCT).writeFloat(1.0);
        }
    } catch (e) {}
}

// ============================================================================
// 3. パッチ・フック適用
// ============================================================================

try {
    if (matchesExpectedBytes(ADH_Character_ctor_SpawnPctPatch_addr, EXPECTED_CTOR_BYTES)) {
        Memory.patchCode(
            ADH_Character_ctor_SpawnPctPatch_addr.add(SPAWN_PCT_PATCH_OFFSET),
            1,
            writeSpawnPctPatchByte
        );
    }
} catch (e) {}

Interceptor.attach(ADH_Character_AddDeathInventory_addr, {
    onEnter: onAddDeathInventoryEnter,
});
