/**
 * 骨の短剣モード（初期装備設定）
 * ゲーム初期化時に各役職の初期所持ドロップテーブルを骨の短剣モード仕様へ書き換える。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var MAX_ROLE_COUNT = 64;

var RVA_GAME_MODE_INIT_GAME = 0xD9B220;
var RVA_GAME_INSTANCE_GET_INSTANCE = 0xD93240;
var RVA_ACTOR_GET_PRIVATE_STATIC_CLASS = 0x2984D50;
var RVA_STATIC_LOAD_CLASS = 0x137AB40;
var RVA_FMEMORY_REALLOC = 0x106C3D0;

var OFF_TARRAY_NUM = 0x8;
var OFF_TARRAY_MAX = 0xC;
var OFF_DROP_TABLE_ENTRIES = 0x40;
var OFF_ROLE_DATA_ONLINE_NAME = 0x48;
var OFF_ROLE_DATA_STARTING_DROP_TABLE = 0x128;
var OFF_GAME_INSTANCE_PLAYER_ROLE_LIST = 0x3B8;
var SIZEOF_DROP_TABLE_ENTRY = 40;

var REGISTER_ITEM_CLASS = new Map([
    [0, '/Game/Blueprints/Inventory/Fists/BP_Fists_Inventory.BP_Fists_Inventory_C'],
    [1, '/Game/Blueprints/Inventory/Flintlock/BP_Flintlock_Inventory.BP_Flintlock_Inventory_C'],
    [2, '/Game/Blueprints/Inventory/Musket/BP_Musket_Inventory.BP_Musket_Inventory_C'],
    [3, '/Game/Blueprints/Inventory/Bow/BP_Bow_Inventory.BP_Bow_Inventory_C'],
    [4, '/Game/Blueprints/Inventory/Flint/BP_GunParts_Inventory.BP_GunParts_Inventory_C'],
    [5, '/Game/Blueprints/Inventory/Flintlock/BP_Flintlock_Ammo_Inventory.BP_Flintlock_Ammo_Inventory_C'],
    [6, '/Game/Blueprints/Inventory/Bow/BP_Arrows_Inventory.BP_Arrows_Inventory_C'],
    [7, '/Game/Blueprints/Inventory/Sword/BP_Sword_Inventory.BP_Sword_Inventory_C'],
    [8, '/Game/Blueprints/Inventory/WoodAxe/BP_WoodAxe_Inventory.BP_WoodAxe_Inventory_C'],
    [9, '/Game/Blueprints/Inventory/IceAxe/BP_IceAxe_Inventory.BP_IceAxe_Inventory_C'],
    [10, '/Game/Blueprints/Inventory/Cleaver/BP_Cleaver_Inventory.BP_Cleaver_Inventory_C'],
    [11, '/Game/Blueprints/Inventory/Shovel/BP_Shovel_Inventory.BP_Shovel_Inventory_C'],
    [12, '/Game/Blueprints/Inventory/Stick/BP_Stick_Inventory.BP_Stick_Inventory_C'],
    [13, '/Game/Blueprints/Inventory/Rock/BP_Rock_Inventory.BP_Rock_Inventory_C'],
    [14, '/Game/Blueprints/Inventory/Metals/BP_IronIngot_Inventory.BP_IronIngot_Inventory_C'],
    [15, '/Game/Blueprints/Inventory/Metals/BP_Nails_Inventory.BP_Nails_Inventory_C'],
    [16, '/Game/Blueprints/Inventory/Metals/BP_LeadIngot_Inventory.BP_LeadIngot_Inventory_C'],
    [17, '/Game/Blueprints/Inventory/Coal/BP_Coal_Inventory.BP_Coal_Inventory_C'],
    [18, '/Game/Blueprints/Inventory/Flintlock/BP_Gunpowder_Inventory.BP_Gunpowder_Inventory_C'],
    [19, '/Game/Blueprints/Inventory/AnimalParts/BP_Sinew_Inventory.BP_Sinew_Inventory_C'],
    [20, '/Game/Blueprints/Inventory/AnimalParts/BP_WolfPelt_Inventory.BP_WolfPelt_Inventory_C'],
    [21, '/Game/Blueprints/Inventory/Tea/BP_Herbs_Inventory.BP_Herbs_Inventory_C'],
    [22, '/Game/Blueprints/Inventory/Syringe/BP_Syringe_Inventory.BP_Syringe_Inventory_C'],
    [23, '/Game/Blueprints/Inventory/Poison/BP_Antidote_Inventory.BP_Antidote_Inventory_C'],
    [24, '/Game/Blueprints/Inventory/Syringe/BP_Inventory_Laudanum.BP_Inventory_Laudanum_C'],
    [25, '/Game/Blueprints/Inventory/Meat/BP_AnimalMeat_Inventory.BP_AnimalMeat_Inventory_C'],
    [26, '/Game/Blueprints/Inventory/Meat/BP_CookedMeat_Inventory.BP_CookedMeat_Inventory_C'],
    [27, '/Game/Blueprints/Inventory/Meat/BP_HumanMeat_Inventory.BP_HumanMeat_Inventory_C'],
    [28, '/Game/Blueprints/Inventory/Meat/BP_BoneClub_Inventory.BP_BoneClub_Inventory_C'],
    [29, '/Game/Blueprints/Inventory/AnimalParts/BP_Blubber_Inventory.BP_Blubber_Inventory_C'],
    [30, '/Game/Blueprints/Inventory/Meat/BP_Stew_Inventory.BP_Stew_Inventory_C'],
    [31, '/Game/Blueprints/Inventory/Tea/BP_Tea_Inventory.BP_Tea_Inventory_C'],
    [32, '/Game/Blueprints/Inventory/Metals/BP_Whetstone_Inventory.BP_Whetstone_Inventory_C'],
    [33, '/Game/Blueprints/Inventory/BearTrap/BP_BearTrap_Inventory.BP_BearTrap_Inventory_C'],
    [34, '/Game/Blueprints/Inventory/Spyglass/BP_Spyglass_Inventory.BP_Spyglass_Inventory_C'],
    [35, '/Game/Blueprints/Inventory/Lantern/BP_Lantern_Inventory.BP_Lantern_Inventory_C'],
    [36, '/Game/Blueprints/Inventory/Powderkeg/BP_CoalBarrel_Inventory.BP_CoalBarrel_Inventory_C'],
    [37, '/Game/Blueprints/Inventory/Powderkeg/BP_Powderkeg_Inventory.BP_Powderkeg_Inventory_C'],
    [38, '/Game/Blueprints/Inventory/Poison/BP_Poison_Inventory.BP_Poison_Inventory_C'],
    [39, '/Game/Blueprints/Environment/Nitro/BP_Nitro_Inventory.BP_Nitro_Inventory_C'],
    [40, '/Game/Blueprints/Inventory/LockPick/BP_SkeletonKey_Inventory.BP_SkeletonKey_Inventory_C'],
    [41, '/Game/Blueprints/Inventory/LockPick/BP_CaptainsKey_Inventory.BP_CaptainsKey_Inventory_C'],
    [42, '/Game/Blueprints/Inventory/Armory/BP_Code_Inventory.BP_Code_Inventory_C'],
    [43, '/Game/Blueprints/Inventory/Totem/BP_BoneDagger_Inventory.BP_BoneDagger_Inventory_C'],
    [44, '/Game/Blueprints/Inventory/Quest/BP_Quest_Inventory.BP_Quest_Inventory_C'],
]);

// 役職ごとの初期装備定義: [アイテムID, 個数]
var ROLE_INIT_INVENTORY = new Map([
    ['Captain', [ // 船長
        [7, 1],
        [31, 1],
        [17, 1],
    ]],
    ['Chaplain', [ // 牧師
        [11, 1],
        [40, 1],
        [17, 1],
    ]],
    ['Cook', [ // 料理人
        [10, 1],
        [30, 1],
        [17, 1],
    ]],
    ['Doctor', [ // 医師
        [10, 1],
        [24, 1],
        [22, 1],
        [17, 1],
    ]],
    ['Engineer', [ // 技師
        [8, 1],
        [36, 1],
        [17, 1],
    ]],
    ['Hunter', [ // 猟師
        [3, 1],
        [6, 4],
        [33, 2],
        [17, 1],
    ]],
    ['Marine', [ // 海兵
        [1, 1],
        [17, 1],
    ]],
    ['Navigator', [ // 航海士
        [34, 1],
        [35, 1],
        [17, 1],
    ]],
]);

var base = Module.findBaseAddress(MODULE_NAME);
var ADH_GameMode_InitGame_addr = base.add(RVA_GAME_MODE_INIT_GAME);

var UDH_GameInstance_GetInstance = new NativeFunction(
    base.add(RVA_GAME_INSTANCE_GET_INSTANCE),
    'pointer',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var AActor_GetPrivateStaticClass = new NativeFunction(
    base.add(RVA_ACTOR_GET_PRIVATE_STATIC_CLASS),
    'pointer',
    [],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticLoadClass = new NativeFunction(
    base.add(RVA_STATIC_LOAD_CLASS),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FMemory_Realloc = new NativeFunction(
    base.add(RVA_FMEMORY_REALLOC),
    'pointer',
    ['pointer', 'int64', 'int32'],
    { abi: 'win64', exceptions: 'propagate' }
);

var resolvedItemClass = new Map();
var itemClassesInitialized = false;

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * TArray の確保容量を指定要素数へリサイズする。
 * @param {NativePointer} arrayPtr - TArray ポインタ
 * @param {number} elementSize - 1要素あたりのバイト数
 * @param {number} num - 確保する要素数
 * @returns {boolean} 成功した場合 true
 */
function arrayResize(arrayPtr, elementSize, num) {
    if (arrayPtr.isNull()) {
        return false;
    }
    var allocator = arrayPtr.readPointer();
    var newBuf = FMemory_Realloc(allocator, num * elementSize, 0);
    if (num > 0 && newBuf.isNull()) {
        return false;
    }
    arrayPtr.writePointer(newBuf);
    arrayPtr.add(OFF_TARRAY_MAX).writeU32(num);
    return true;
}

/**
 * 未初期化の TArray 構造体を指定サイズで初期化する。
 * @param {NativePointer} arrayPtr - TArray ポインタ
 * @param {number} elementSize - 1要素あたりのバイト数
 * @param {number} initSize - 初期要素数
 * @param {number} maxSize - 確保容量
 * @returns {boolean} 成功した場合 true
 */
function arrayInit(arrayPtr, elementSize, initSize, maxSize) {
    if (arrayPtr.isNull()) {
        return false;
    }
    arrayPtr.writePointer(ptr(0));
    arrayPtr.add(OFF_TARRAY_NUM).writeU32(0);
    arrayPtr.add(OFF_TARRAY_MAX).writeU32(0);
    if (maxSize > 0 && !arrayResize(arrayPtr, elementSize, maxSize)) {
        return false;
    }
    arrayPtr.add(OFF_TARRAY_NUM).writeU32(initSize);
    return true;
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
 * FString 構造体から UTF-16 文字列を読み取る。
 * @param {NativePointer} fString - FString ポインタ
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
 * AActor 派生のブループリントクラスをパス名から動的ロードする。
 * @param {string} className - ブループリントクラスパス
 * @returns {NativePointer} UClass ポインタ（失敗時は NULL）
 */
function loadActorClassByName(className) {
    var actorClass = AActor_GetPrivateStaticClass();
    if (actorClass.isNull()) {
        return ptr(0);
    }
    var buffer = Memory.alloc((className.length + 1) * 2);
    buffer.writeUtf16String(className);
    return StaticLoadClass(actorClass, ptr(0), buffer, ptr(0), 0, ptr(0));
}

/**
 * 登録済み全アイテム ID の UClass ポインタを一括ロードしてキャッシュする。
 * @returns {boolean} 全クラスロード成功時 true
 */
function initItemClass() {
    if (itemClassesInitialized) {
        return true;
    }
    var tempMap = new Map();
    for (var entry of REGISTER_ITEM_CLASS) {
        var id = entry[0];
        var className = entry[1];
        var clazz = loadActorClassByName(className);
        if (clazz.isNull()) {
            return false;
        }
        tempMap.set(id, clazz);
    }
    resolvedItemClass = tempMap;
    itemClassesInitialized = true;
    return true;
}

/**
 * GameMode 初期化時に各役職の StartingDropTable をカスタム初期装備へ書き換える。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameMode）
 */
function onInitGameEnter(args) {
    try {
        var gameMode = args[0];
        if (gameMode.isNull()) {
            return;
        }
        var gameInstance = UDH_GameInstance_GetInstance(gameMode);
        if (gameInstance.isNull()) {
            return;
        }
        var playerRoleList = gameInstance.add(OFF_GAME_INSTANCE_PLAYER_ROLE_LIST);
        if (!initItemClass()) {
            return;
        }

        var roleCount = getArraySize(playerRoleList);
        if (roleCount === 0 || roleCount > MAX_ROLE_COUNT) {
            return;
        }
        for (var i = 0; i < roleCount; i++) {
            var roleEntryPtr = getArrayItemAddr(playerRoleList, 8, i);
            if (roleEntryPtr === null) {
                continue;
            }
            var roleData = roleEntryPtr.readPointer();
            if (roleData.isNull()) {
                continue;
            }
            var onlineName = getString(roleData.add(OFF_ROLE_DATA_ONLINE_NAME));
            var desiredInventory = ROLE_INIT_INVENTORY.get(onlineName);
            if (!desiredInventory || desiredInventory.length === 0) {
                continue;
            }
            var startingDropTable = roleData.add(OFF_ROLE_DATA_STARTING_DROP_TABLE).readPointer();
            if (startingDropTable.isNull()) {
                continue;
            }
            var table = startingDropTable.add(OFF_DROP_TABLE_ENTRIES);

            if (!arrayResize(table, SIZEOF_DROP_TABLE_ENTRY, desiredInventory.length)) {
                continue;
            }
            table.add(OFF_TARRAY_NUM).writeU32(desiredInventory.length);
            for (var j = 0; j < desiredInventory.length; j++) {
                var inventoryInfo = desiredInventory[j];
                if (!inventoryInfo || inventoryInfo.length !== 2) {
                    continue;
                }
                var classId = inventoryInfo[0];
                var desiredNum = inventoryInfo[1];
                var clazz = resolvedItemClass.get(classId);
                if (!clazz || clazz.isNull()) {
                    continue;
                }

                var inventoryList = getArrayItemAddr(table, SIZEOF_DROP_TABLE_ENTRY, j);
                if (inventoryList === null) {
                    continue;
                }
                if (!arrayInit(inventoryList, 8, 1, 1)) {
                    continue;
                }
                var itemClassSlot = getArrayItemAddr(inventoryList, 8, 0);
                if (itemClassSlot === null) {
                    continue;
                }
                inventoryList.add(0x10).writeFloat(1.0);       // 重み
                inventoryList.add(0x14).writeU32(desiredNum);  // 最小生成数
                inventoryList.add(0x18).writeU32(0);           // 最大生成数
                inventoryList.add(0x1C).writeU32(1);           // スタック数
                inventoryList.add(0x20).writeU64(0);           // パディング（8バイト）

                itemClassSlot.writePointer(clazz);
            }
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_GameMode_InitGame_addr, {
    onEnter: onInitGameEnter,
});
