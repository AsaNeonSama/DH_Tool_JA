/**
 * 骨の短剣モード（短剣本体）
 * 骨の短剣の移動・ドロップ挙動変更、傀儡拾得時のスペルチャージ回復およびクールダウン短縮、
 * 探検家が瀕死被弾時に短剣を消費して霊界歩きを発動する効果、および死亡時のインベントリ種別保護を行う。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');
var BONE_DAGGER_CLASS_PATH = '/Game/Blueprints/Inventory/Totem/BP_BoneDagger_Inventory.BP_BoneDagger_Inventory_C';

var CCT_BONEDAGGER = 24;
var MAX_COOLDOWN_ENTRIES = 64;
var MAX_STORED_INVENTORY = 256;
var THRALL_PICKUP_CHARGE_BONUS = 0.55;
var THRALL_PICKUP_COOLDOWN_REDUCTION_SEC = 30;
var EXPLORER_SPIRIT_WALK_HP_THRESHOLD = 30;
var EXPLORER_SPIRIT_WALK_DURATION_SEC = 8;

var RVA_INVENTORY_MANAGER_ADD_INVENTORY = 0xDBB960;
var RVA_BONE_DAGGER_CONSTRUCTOR = 0xE57AD0;
var RVA_HUMAN_CHARACTER_DIED = 0xD50CB0;
var RVA_HUMAN_CHARACTER_TAKE_DAMAGE = 0xD73DB0;

var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_CHARACTER_IS_ALIVE = 0xD5C850;
var RVA_HUMAN_CHARACTER_SET_IS_SPIRIT_WALKING = 0xD70310;
var RVA_INVENTORY_DECREASE_ITEM_STACK = 0xDC56D0;

var OFF_TARRAY_NUM = 0x8;
var OFF_UOBJECT_CLASS = 0x10;
var OFF_INV_MANAGER_HUMAN_OWNER = 0xD8;
var OFF_INV_MANAGER_SELECTED_INVENTORY = 0xF8;
var OFF_UCLASS_CDO = 0x118;
var OFF_INV_MANAGER_STORED_INVENTORY = 0x138;
var OFF_PAWN_PLAYER_STATE = 0x240;
var OFF_SPELL_MANAGER_CHARGE = 0x284;
var OFF_INVENTORY_TYPE = 0x290;
var OFF_SPELL_MANAGER_COOLDOWNS = 0x2A8;
var OFF_PLAYER_STATE_SPELL_MANAGER = 0x488;
var OFF_PLAYER_STATE_IS_THRALL = 0x572;
var OFF_INVENTORY_CAN_BE_DROPPED = 0x690;
var OFF_HUMAN_INVENTORY_MANAGER = 0x808;
var OFF_INVENTORY_REQUIRES_SLOT = 0x810;
var OFF_INVENTORY_CAN_BE_TRANSFERRED = 0x811;
var OFF_HUMAN_CURRENT_HEALTH = 0x94C;
var OFF_HUMAN_IS_SPIRIT_WALKING = 0xC71;
var SIZEOF_SPELL_COOLDOWN = 16;

var base = Module.findBaseAddress(MODULE_NAME);
var UDH_InventoryManager_AddInventory_addr = base.add(RVA_INVENTORY_MANAGER_ADD_INVENTORY);
var ADH_BoneDagger_Constructor_addr = base.add(RVA_BONE_DAGGER_CONSTRUCTOR);
var ADH_HumanCharacter_Died_addr = base.add(RVA_HUMAN_CHARACTER_DIED);
var ADH_HumanCharacter_TakeDamage_addr = base.add(RVA_HUMAN_CHARACTER_TAKE_DAMAGE);

var UClass_GetPrivateStaticClass = new NativeFunction(
    base.add(RVA_UCLASS_GET_PRIVATE_STATIC_CLASS),
    'pointer',
    [],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticFindObject = new NativeFunction(
    base.add(RVA_STATIC_FIND_OBJECT),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_Character_IsAlive = new NativeFunction(
    base.add(RVA_CHARACTER_IS_ALIVE),
    'int8',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_HumanCharacter_SetIsSpiritWalking = new NativeFunction(
    base.add(RVA_HUMAN_CHARACTER_SET_IS_SPIRIT_WALKING),
    'void',
    ['pointer', 'int8', 'float'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_Inventory_DecreaseItemStack = new NativeFunction(
    base.add(RVA_INVENTORY_DECREASE_ITEM_STACK),
    'void',
    ['pointer', 'int32', 'int8', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 指定クラスに属する既存 UObject をパス名で検索する。
 * @param {string} objectName - オブジェクトパス
 * @param {NativePointer} clazz - 対象 UClass ポインタ
 * @returns {NativePointer} 見つかった UObject（未発見時は NULL）
 */
function findObjectByName(objectName, clazz) {
    var buffer = Memory.alloc((objectName.length + 1) * 2);
    buffer.writeUtf16String(objectName);
    return StaticFindObject(clazz, ANY_PACKAGE, buffer, 0);
}

/**
 * ロード済みのブループリントクラスをパス名で検索する。
 * @param {string} className - ブループリントクラスパス
 * @returns {NativePointer} UClass ポインタ（未発見時は NULL）
 */
function findClassByName(className) {
    var staticClass = UClass_GetPrivateStaticClass();
    if (staticClass.isNull()) {
        return ptr(0);
    }
    return findObjectByName(className, staticClass);
}

/**
 * TArray の要素数を取得する。
 * @param {NativePointer} tArray - TArray ポインタ
 * @returns {number} 要素数
 */
function getArraySize(tArray) {
    if (tArray.isNull()) {
        return 0;
    }
    return tArray.add(OFF_TARRAY_NUM).readU32();
}

/**
 * TArray 内の指定インデックス要素のアドレスを取得する。
 * @param {NativePointer} tArray - TArray ポインタ
 * @param {number} size - 1要素あたりのバイト数
 * @param {number} index - 要素インデックス
 * @returns {NativePointer|null} 要素アドレス（範囲外時は null）
 */
function getArrayItemAddr(tArray, size, index) {
    var arrNum = getArraySize(tArray);
    if (index < 0 || index >= arrNum) {
        return null;
    }
    var dataPtr = tArray.readPointer();
    if (dataPtr.isNull()) {
        return null;
    }
    return dataPtr.add(index * size);
}

/**
 * 骨の短剣アイテムに対して受け渡し許可・投棄禁止フラグを設定する。
 * @param {NativePointer} itemObject - ADH_BoneDagger（または CDO）ポインタ
 */
function unlockItem(itemObject) {
    if (itemObject.isNull()) {
        return;
    }
    itemObject.add(OFF_INVENTORY_CAN_BE_TRANSFERRED).writeU8(1);
    itemObject.add(OFF_INVENTORY_CAN_BE_DROPPED).writeU8(0);
}

/**
 * 傀儡のスペルチャージを加算し、全スペルのクールダウンを30秒短縮する。
 * @param {NativePointer} spellManager - ADH_SpellManager ポインタ
 */
function resetSpells(spellManager) {
    if (spellManager.isNull()) {
        return;
    }
    var spellChargeLevel = spellManager.add(OFF_SPELL_MANAGER_CHARGE);
    var currentCharge = spellChargeLevel.readFloat();
    if (Number.isFinite(currentCharge)) {
        var nextCharge = currentCharge + THRALL_PICKUP_CHARGE_BONUS;
        spellChargeLevel.writeFloat(nextCharge <= 1.0 ? nextCharge : 1.0);
    }

    var spellCooldowns = spellManager.add(OFF_SPELL_MANAGER_COOLDOWNS);
    var cdSize = getArraySize(spellCooldowns);
    if (cdSize > MAX_COOLDOWN_ENTRIES) {
        return;
    }
    for (var i = 0; i < cdSize; i++) {
        var spellCooldown = getArrayItemAddr(spellCooldowns, SIZEOF_SPELL_COOLDOWN, i);
        if (spellCooldown === null) {
            continue;
        }
        var serverUsedTime = spellCooldown.add(8);
        var currentUsedTime = serverUsedTime.readFloat();
        if (Number.isFinite(currentUsedTime)) {
            var reducedTime = currentUsedTime - THRALL_PICKUP_COOLDOWN_REDUCTION_SEC;
            serverUsedTime.writeFloat(reducedTime > 0 ? reducedTime : 0);
        }
    }
}

/**
 * インベントリマネージャ内から指定クラスに一致するアイテムインスタンスを検索する。
 * @param {NativePointer} inventoryManager - UDH_InventoryManager ポインタ
 * @param {NativePointer} itemClass - 検索する UClass ポインタ
 * @returns {NativePointer} 見つかったアイテムポインタ（未所持時は NULL）
 */
function findInventory(inventoryManager, itemClass) {
    if (inventoryManager.isNull() || itemClass.isNull()) {
        return ptr(0);
    }
    var storedInventory = inventoryManager.add(OFF_INV_MANAGER_STORED_INVENTORY);
    var invSize = getArraySize(storedInventory);
    if (invSize > MAX_STORED_INVENTORY) {
        return ptr(0);
    }
    for (var i = 0; i < invSize; i++) {
        var entry = getArrayItemAddr(storedInventory, 8, i);
        if (entry === null) {
            continue;
        }
        var inventory = entry.readPointer();
        if (inventory.isNull()) {
            continue;
        }
        var clazz = inventory.add(OFF_UOBJECT_CLASS).readPointer();
        if (!clazz.isNull() && clazz.equals(itemClass)) {
            return inventory;
        }
    }
    return ptr(0);
}

/**
 * 骨の短剣のインベントリ追加時に傀儡・探検家に応じたスロット要件とスペル回復を処理する。
 * @param {InvocationArguments} args - 関数引数（args[0]: UDH_InventoryManager, args[1]: ItemClass）
 */
function onAddInventoryEnter(args) {
    try {
        var inventoryManager = args[0];
        var targetItem = args[1];
        if (inventoryManager.isNull() || targetItem.isNull()) {
            return;
        }
        var clazz = findClassByName(BONE_DAGGER_CLASS_PATH);
        if (clazz.isNull() || !targetItem.equals(clazz)) {
            return;
        }
        var unlock = 1;
        var humanOwner = inventoryManager.add(OFF_INV_MANAGER_HUMAN_OWNER).readPointer();

        if (!humanOwner.isNull() && ADH_Character_IsAlive(humanOwner)) {
            var playerState = humanOwner.add(OFF_PAWN_PLAYER_STATE).readPointer();
            if (!playerState.isNull()) {
                var isThrall = playerState.add(OFF_PLAYER_STATE_IS_THRALL).readU8();
                if (isThrall) {
                    unlock = 0;
                    var boneDagger = findInventory(inventoryManager, clazz);
                    if (!boneDagger.isNull()) {
                        var spellManager = playerState.add(OFF_PLAYER_STATE_SPELL_MANAGER).readPointer();
                        if (!spellManager.isNull()) {
                            resetSpells(spellManager);
                        }
                    }
                }
            }
        }
        var defaultObject = clazz.add(OFF_UCLASS_CDO).readPointer();
        if (defaultObject.isNull()) {
            return;
        }
        defaultObject.add(OFF_INVENTORY_REQUIRES_SLOT).writeU8(unlock);
        unlockItem(defaultObject);
    } catch (e) {}
}

/**
 * 骨の短剣コンストラクタ呼び出し時のインスタンスポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_BoneDagger）
 */
function onBoneDaggerCtorEnter(args) {
    try {
        this.itemObject = args[0];
    } catch (e) {}
}

/**
 * 骨の短剣インスタンス生成直後にスロット要件および移動可否フラグを設定する。
 */
function onBoneDaggerCtorLeave() {
    try {
        var itemObject = this.itemObject;
        if (!itemObject || itemObject.isNull()) {
            return;
        }
        itemObject.add(OFF_INVENTORY_REQUIRES_SLOT).writeU8(1);
        unlockItem(itemObject);
    } catch (e) {}
}

/**
 * 探検家が骨の短剣を装備した状態で体力 30 以下のダメージを受けた際、短剣を消費して霊界歩きを発動する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_HumanCharacter）
 */
function onTakeDamageEnter(args) {
    try {
        var humanCharacter = args[0];
        if (humanCharacter.isNull()) {
            return;
        }
        var bSpiritWalking = humanCharacter.add(OFF_HUMAN_IS_SPIRIT_WALKING).readU8();
        if (bSpiritWalking) {
            return;
        }
        var playerState = humanCharacter.add(OFF_PAWN_PLAYER_STATE).readPointer();
        if (playerState.isNull()) {
            return;
        }
        var inventoryManager = humanCharacter.add(OFF_HUMAN_INVENTORY_MANAGER).readPointer();
        if (inventoryManager.isNull()) {
            return;
        }
        var selectedInventory = inventoryManager.add(OFF_INV_MANAGER_SELECTED_INVENTORY).readPointer();
        if (selectedInventory.isNull()) {
            return;
        }
        var clazz = findClassByName(BONE_DAGGER_CLASS_PATH);
        if (clazz.isNull()) {
            return;
        }
        var isThrall = playerState.add(OFF_PLAYER_STATE_IS_THRALL).readU8();
        if (!isThrall) {
            var itemClass = selectedInventory.add(OFF_UOBJECT_CLASS).readPointer();
            var currentHealth = humanCharacter.add(OFF_HUMAN_CURRENT_HEALTH).readFloat();
            if (
                !itemClass.isNull() &&
                itemClass.equals(clazz) &&
                Number.isFinite(currentHealth) &&
                currentHealth <= EXPLORER_SPIRIT_WALK_HP_THRESHOLD
            ) {
                ADH_Inventory_DecreaseItemStack(selectedInventory, 1, 1, 0);
                ADH_HumanCharacter_SetIsSpiritWalking(humanCharacter, 1, EXPLORER_SPIRIT_WALK_DURATION_SEC);
            }
        }
    } catch (e) {}
}

/**
 * キャラクター死亡処理の直前に骨の短剣の InventoryType を一時的に 0 へ退避し、死体ドロップを可能にする。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_HumanCharacter）
 */
function onHumanDiedEnter(args) {
    try {
        this.boneDaggers = [];
        var humanCharacter = args[0];
        if (humanCharacter.isNull()) {
            return;
        }
        var inventoryManager = humanCharacter.add(OFF_HUMAN_INVENTORY_MANAGER).readPointer();
        if (inventoryManager.isNull()) {
            return;
        }
        var storedInventory = inventoryManager.add(OFF_INV_MANAGER_STORED_INVENTORY);
        var size = getArraySize(storedInventory);
        if (size > MAX_STORED_INVENTORY) {
            return;
        }
        for (var i = 0; i < size; i++) {
            var entry = getArrayItemAddr(storedInventory, 8, i);
            if (entry === null) {
                continue;
            }
            var inventory = entry.readPointer();
            if (inventory.isNull()) {
                continue;
            }
            var inventoryType = inventory.add(OFF_INVENTORY_TYPE);
            if (inventoryType.readU8() === CCT_BONEDAGGER) {
                inventoryType.writeU8(0);
                this.boneDaggers.push(inventory);
            }
        }
    } catch (e) {}
}

/**
 * キャラクター死亡処理完了後に退避していた骨の短剣の InventoryType を復元する。
 */
function onHumanDiedLeave() {
    try {
        var toRecover = this.boneDaggers;
        if (!toRecover) {
            return;
        }
        for (var i = 0; i < toRecover.length; i++) {
            var inventory = toRecover[i];
            if (inventory && !inventory.isNull()) {
                inventory.add(OFF_INVENTORY_TYPE).writeU8(CCT_BONEDAGGER);
            }
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(UDH_InventoryManager_AddInventory_addr, {
    onEnter: onAddInventoryEnter,
});

Interceptor.attach(ADH_BoneDagger_Constructor_addr, {
    onEnter: onBoneDaggerCtorEnter,
    onLeave: onBoneDaggerCtorLeave,
});

Interceptor.attach(ADH_HumanCharacter_TakeDamage_addr, {
    onEnter: onTakeDamageEnter,
});

Interceptor.attach(ADH_HumanCharacter_Died_addr, {
    onEnter: onHumanDiedEnter,
    onLeave: onHumanDiedLeave,
});
