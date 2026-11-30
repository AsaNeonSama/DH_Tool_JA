/**
 * 全員バックパック
 * 初期インベントリ付与時に全8役職の所持枠上限を10枠へ拡張する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';

var RVA_HUMAN_CHARACTER_ADD_STARTING_INVENTORY = 0xD46F10;
var RVA_INVENTORY_MANAGER_SET_STORAGE_LIMIT = 0xDE3DA0;

var OFF_TARRAY_NUM = 0x8;
var OFF_PAWN_PLAYER_STATE = 0x240;
var OFF_HUMAN_INVENTORY_COMPONENT = 0x808;
var OFF_PLAYER_STATE_SELECTED_ROLE = 0x590;
var OFF_ROLE_DATA_NAME = 0x48;

var STORAGE_LIMIT_BY_ROLE = new Map([
    ['Captain', 10],
    ['Chaplain', 10],
    ['Cook', 10],
    ['Doctor', 10],
    ['Engineer', 10],
    ['Hunter', 10],
    ['Marine', 10],
    ['Navigator', 10],
]);

var base = Module.findBaseAddress(MODULE_NAME);
var ADH_HumanCharacter_AddStartingInventory_addr = base.add(RVA_HUMAN_CHARACTER_ADD_STARTING_INVENTORY);

var UDH_InventoryManager_SetStorageLimit = new NativeFunction(
    base.add(RVA_INVENTORY_MANAGER_SET_STORAGE_LIMIT),
    'void',
    ['pointer', 'int32'],
    { abi: 'win64', exceptions: 'propagate' }
);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * TArray の要素数を取得する。
 * @param {NativePointer} tArray - TArray 構造体ポインタ
 * @returns {number} 要素数
 */
function getArraySize(tArray) {
    if (tArray.isNull()) {
        return 0;
    }
    return tArray.add(OFF_TARRAY_NUM).readU32();
}

/**
 * FString 構造体から UTF-16 文字列を読み取る。
 * @param {NativePointer} fString - FString 構造体ポインタ
 * @returns {string} 末尾 NUL を除去した文字列
 */
function getString(fString) {
    var size = getArraySize(fString);
    if (size === 0 || size > 4096) {
        return '';
    }
    var dataPtr = fString.readPointer();
    if (dataPtr.isNull()) {
        return '';
    }
    var text = dataPtr.readUtf16String(size);
    return text ? text.replace(/\0+$/, '') : '';
}

/**
 * 初期インベントリ付与前に役職名に応じた所持枠上限を適用する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_HumanCharacter）
 */
function onAddStartingInventoryEnter(args) {
    try {
        var humanCharacter = args[0];
        if (humanCharacter.isNull()) {
            return;
        }
        var playerState = humanCharacter.add(OFF_PAWN_PLAYER_STATE).readPointer();
        var inventoryComponent = humanCharacter.add(OFF_HUMAN_INVENTORY_COMPONENT).readPointer();
        if (playerState.isNull() || inventoryComponent.isNull()) {
            return;
        }
        var selectedRole = playerState.add(OFF_PLAYER_STATE_SELECTED_ROLE).readPointer();
        if (selectedRole.isNull()) {
            return;
        }
        var roleName = getString(selectedRole.add(OFF_ROLE_DATA_NAME));
        if (STORAGE_LIMIT_BY_ROLE.has(roleName)) {
            UDH_InventoryManager_SetStorageLimit(inventoryComponent, STORAGE_LIMIT_BY_ROLE.get(roleName));
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_HumanCharacter_AddStartingInventory_addr, {
    onEnter: onAddStartingInventoryEnter,
});
