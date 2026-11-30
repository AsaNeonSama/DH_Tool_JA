/**
 * 骨の短剣モード（カスタムドロップテーブル）
 * 人骨・死体・船長宝箱・金庫・武器庫クレート等のドロップテーブルを書き換え、
 * 骨の短剣や武器の出現確率を調整する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

var RVA_DROP_TABLE_GET_GUARANTEED_DROPS = 0xDC9010;
var RVA_DROP_TABLE_GET_RANDOM_DROPS = 0xDC9260;
var RVA_FNAME_GET_PLAIN_NAME_STRING = 0x11604F0;
var RVA_FMEMORY_REALLOC = 0x106C3D0;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_LOAD_OBJECT = 0x137B290;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;

var OFF_TARRAY_NUM = 0x8;
var OFF_TARRAY_MAX = 0xC;
var OFF_UOBJECT_NAME_PRIVATE = 0x18;
var OFF_DROP_TABLE_ENTRIES = 0x40;
var SIZEOF_DROP_TABLE_ENTRY = 40;

/*
 * アイテム ID 一覧:
 * 0: 拳
 * 遠距離武器: 1: 拳銃 / 2: マスケット / 3: 弓 / 4: 銃パーツ
 * 弾薬: 5: 弾丸 / 6: 矢
 * 近接武器: 7: サーベル / 8: 斧 / 9: ピッケル / 10: 包丁 / 11: シャベル
 * 素材: 12: 木材 / 13: 石 / 14: 鉄インゴット / 15: 釘 / 16: 鉛インゴット / 17: 石炭 / 18: 火薬 / 19: 腱 / 20: 毛皮 / 21: 薬草
 * 回復: 22: 注射器 / 23: 解毒剤 / 24: アヘンチンキ
 * 食料: 25: 生肉 / 26: 焼いた肉 / 27: 人肉 / 28: 骨の棍棒 / 29: 脂肪 / 30: シチュー / 31: お茶
 * 道具: 32: 砥石 / 33: トラバサミ / 34: 望遠鏡 / 35: ランタン / 36: 石炭樽 / 37: 火薬樽 / 38: 毒薬 / 39: ニトログリセリン
 * 鍵: 40: 骨の鍵 / 41: 船長の鍵
 * その他: 42: 武器庫の暗証番号 / 43: 骨の短剣 / 44: クエスト
 */
var ITEM_TABLE = new Map([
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

/*
 * 参照用ドロップテーブル名一覧:
 * - DT_HumanSkeleton (人骨), DT_OfficerSkeleton (士官の人骨), DT_HumanCorpse (死体)
 * - DT_CaptainsTrunk (船長宝箱), DT_StorageTrunk_Supplies (大物資箱), DT_StorageTrunk_Supplies_Low (小物資箱)
 * - DT_ArmoryBox_Musket (武器庫クレート), DT_CoalSled (石炭ソリ), DT_CoalSled_High (大石炭ソリ)
 * - DT_StorageTrunk_Ammo (弾薬箱), DT_StorageTrunk_Nitro (ニトロ箱), DT_StrongBox (金庫), DT_StrongBoxThrall (傀儡金庫)
 * - DT_ShipCoalStorage (ボイラー室収納箱), DT_ShipStorage (船内収納箱), DT_Stove (ストーブ), DT_ShipBoiler (ボイラー), DT_MedicalSupplies (医療箱)
 * - 死体剥ぎ取り系（Items の肉 ID は取得不可防止のため変更不可）:
 *   DT_Cannibal (人肉=27), DT_Bear (生肉=25 x6), DT_Wolf (生肉=25 x3), DT_SealPrey (生肉=25 x1), DT_SmallPrey (ウサギ/ネズミ 生肉=25 x1)
 */
var CUSTOM_DROP_TABLES = new Map([
    ['DT_HumanSkeleton', [ // 人骨
        { Items: [], Weight: 30, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [], Weight: 10, GuaranteedSpawns: 0, MaximumSpawns: 3, StackSizeToSpawn: 1 },
        { Items: [19], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [28], Weight: 20, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [24], Weight: 2, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        // 骨の短剣（重み 5 -> 5.6、約 +11%）
        { Items: [43], Weight: 5.6, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
    ]],
    ['DT_OfficerSkeleton', [ // 士官の人骨
        { Items: [], Weight: 30, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [19], Weight: 8, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [28], Weight: 30, GuaranteedSpawns: 0, MaximumSpawns: 2, StackSizeToSpawn: 1 },
        { Items: [7], Weight: 15, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        // 骨の短剣（重み 2 -> 2.2、約 +10%）
        { Items: [43], Weight: 2.2, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [5], Weight: 8, GuaranteedSpawns: 0, MaximumSpawns: 3, StackSizeToSpawn: 1 },
        { Items: [], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
    ]],
    ['DT_HumanCorpse', [ // 死体
        { Items: [27], Weight: 30, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [], Weight: 10, GuaranteedSpawns: 0, MaximumSpawns: 3, StackSizeToSpawn: 1 },
        { Items: [], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 3, StackSizeToSpawn: 1 },
        // 骨の短剣（重み 5 -> 5.6、約 +11%）
        { Items: [43], Weight: 5.6, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [19], Weight: 4, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [28], Weight: 20, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [24], Weight: 2, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
    ]],
    ['DT_CaptainsTrunk', [ // 船長宝箱
        // 骨の短剣確率 25.0% -> 28.0%（約 +12%）
        { Items: weightedItems([43], 7, [36, 22, 23], 6), Weight: 1, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [31], Weight: 1, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [33, 24, 20], Weight: 1, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [17, 35], Weight: 1, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
    ]],
    ['DT_StrongBox', [ // 金庫
        { Items: [4, 32, 22, 34, 9, 23], Weight: 30, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        // 骨の短剣確率 14.3% -> 16.3%（約 +14%）
        { Items: weightedItems([43], 7, [17, 33, 20, 36, 24, 35], 6), Weight: 10, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [15, 18, 5], Weight: 3, GuaranteedSpawns: 0, MaximumSpawns: 5, StackSizeToSpawn: 1 },
        { Items: [31, 26], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
    ]],
    ['DT_StrongBoxThrall', [ // 金庫（傀儡）
        // 骨の短剣確率 16.7% -> 18.9%（約 +13%）
        { Items: weightedItems([43], 7, [4, 32, 22, 9, 23], 6), Weight: 30, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [17, 33, 20, 36, 24, 35, 34], Weight: 10, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
        { Items: [38, 37], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 5, StackSizeToSpawn: 1 },
        { Items: [15, 18, 5], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 5, StackSizeToSpawn: 1 },
        { Items: [31, 26], Weight: 5, GuaranteedSpawns: 0, MaximumSpawns: 1, StackSizeToSpawn: 1 },
    ]],
    ['DT_ArmoryBox_Musket', [ // 武器庫クレート
        { Items: [1, 2, 2, 3], Weight: 30, GuaranteedSpawns: 1, MaximumSpawns: 1, StackSizeToSpawn: 1 },
    ]],
]);

var base = Module.findBaseAddress(MODULE_NAME);
var UDH_DropTable_GetGuaranteedDrops_addr = base.add(RVA_DROP_TABLE_GET_GUARANTEED_DROPS);
var UDH_DropTable_GetRandomDrops_addr = base.add(RVA_DROP_TABLE_GET_RANDOM_DROPS);

var FName_GetPlainNameString = new NativeFunction(
    base.add(RVA_FNAME_GET_PLAIN_NAME_STRING),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FMemory_Realloc = new NativeFunction(
    base.add(RVA_FMEMORY_REALLOC),
    'pointer',
    ['pointer', 'int64', 'int32'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UClass_GetPrivateStaticClass = new NativeFunction(
    base.add(RVA_UCLASS_GET_PRIVATE_STATIC_CLASS),
    'pointer',
    [],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticLoadObject = new NativeFunction(
    base.add(RVA_STATIC_LOAD_OBJECT),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'pointer', 'int8', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticFindObject = new NativeFunction(
    base.add(RVA_STATIC_FIND_OBJECT),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);

var patchedDropTables = new Map();

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 強化対象アイテムと通常アイテムを指定比率で展開した重み付きアイテム ID 配列を生成する。
 * @param {number[]} boostedIds - 確率を引き上げるアイテム ID 配列
 * @param {number} boostedWeight - 強化対象の繰り返し回数
 * @param {number[]} baseIds - その他の候補アイテム ID 配列
 * @param {number} baseWeight - 通常候補の繰り返し回数
 * @returns {number[]} 展開済みアイテム ID 配列
 */
function weightedItems(boostedIds, boostedWeight, baseIds, baseWeight) {
    var list = [];
    for (var i = 0; i < boostedIds.length; i++) {
        for (var r = 0; r < boostedWeight; r++) {
            list.push(boostedIds[i]);
        }
    }
    for (var j = 0; j < baseIds.length; j++) {
        for (var k = 0; k < baseWeight; k++) {
            list.push(baseIds[j]);
        }
    }
    return list;
}

/**
 * 指定文字数分のバッファを持つ一時 FString を確保する。
 * @param {number} length - 確保する UTF-16 文字数
 * @returns {NativePointer} FString ポインタ
 */
function newFString(length) {
    var fString = Memory.alloc(16 + length * 2);
    fString.writePointer(fString.add(16));
    fString.add(OFF_TARRAY_NUM).writeU32(0);
    fString.add(OFF_TARRAY_MAX).writeU32(length);
    return fString;
}

/**
 * UObject のプレーンなオブジェクト名を取得する。
 * @param {NativePointer} uObject - 対象 UObject ポインタ
 * @returns {string} オブジェクト名（取得不可時は空文字）
 */
function getObjectName(uObject) {
    if (uObject.isNull()) {
        return '';
    }
    var namePrivate = uObject.add(OFF_UOBJECT_NAME_PRIVATE);
    var nameBuffer = newFString(100);
    FName_GetPlainNameString(namePrivate, nameBuffer);
    var dataPtr = nameBuffer.readPointer();
    if (dataPtr.isNull()) {
        return '';
    }
    var text = dataPtr.readUtf16String();
    return text ? text : '';
}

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
 * 指定クラスに属する UObject をパス名から動的ロードする。
 * @param {string} objectName - オブジェクトパス
 * @param {NativePointer} clazz - 対象 UClass ポインタ
 * @returns {NativePointer} ロードされた UObject（失敗時は NULL）
 */
function loadObjectByName(objectName, clazz) {
    var buffer = Memory.alloc((objectName.length + 1) * 2);
    buffer.writeUtf16String(objectName);
    return StaticLoadObject(clazz, ptr(0), buffer, ptr(0), 0, ptr(0), 1, ptr(0));
}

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
 * アイテムクラスパスから UClass ポインタを取得する（未ロード時は動的ロード）。
 * @param {string} className - ブループリントクラスパス
 * @returns {NativePointer} UClass ポインタ（失敗時は NULL）
 */
function getItemClass(className) {
    var staticClass = UClass_GetPrivateStaticClass();
    if (staticClass.isNull()) {
        return ptr(0);
    }
    var clazz = findObjectByName(className, staticClass);
    if (clazz.isNull()) {
        clazz = loadObjectByName(className, staticClass);
    }
    return clazz;
}

/**
 * 対象 UDH_DropTable がカスタム定義に一致する場合、ドロップエントリ配列を上書きする。
 * @param {NativePointer} dropTable - 対象 UDH_DropTable ポインタ
 */
function applyCustomDropTable(dropTable) {
    if (dropTable.isNull()) {
        return;
    }
    var objectName = getObjectName(dropTable);
    var customDropTable = CUSTOM_DROP_TABLES.get(objectName);
    if (!customDropTable) {
        return;
    }
    var table = dropTable.add(OFF_DROP_TABLE_ENTRIES);
    var length = customDropTable.length;
    var tableKey = dropTable.toString();
    var currentDataKey = table.readPointer().toString();
    if (patchedDropTables.get(tableKey) === currentDataKey && table.add(OFF_TARRAY_NUM).readU32() === length) {
        return;
    }

    // TArray 変更前に全アイテムの UClass* を事前解決する（重複 ID は同一呼び出し内でキャッシュ）
    var localClassCache = new Map();
    var resolvedEntries = [];
    for (var i = 0; i < length; i++) {
        var inventoryInfo = customDropTable[i];
        var resolvedItems = [];
        for (var j = 0; j < inventoryInfo.Items.length; j++) {
            var itemId = inventoryInfo.Items[j];
            var itemClass = localClassCache.get(itemId);
            if (!itemClass) {
                var itemName = ITEM_TABLE.get(itemId);
                if (!itemName) {
                    continue;
                }
                itemClass = getItemClass(itemName);
                localClassCache.set(itemId, itemClass);
            }
            if (!itemClass.isNull()) {
                resolvedItems.push(itemClass);
            }
        }
        resolvedEntries.push({
            Info: inventoryInfo,
            Items: resolvedItems,
        });
    }

    if (!arrayResize(table, SIZEOF_DROP_TABLE_ENTRY, length)) {
        return;
    }
    table.add(OFF_TARRAY_NUM).writeU32(length);
    for (var k = 0; k < length; k++) {
        var inventoryList = getArrayItemAddr(table, SIZEOF_DROP_TABLE_ENTRY, k);
        if (inventoryList === null) {
            continue;
        }
        var entry = resolvedEntries[k];
        var entryInfo = entry.Info;
        var entryItems = entry.Items;

        inventoryList.add(0x10).writeFloat(entryInfo.Weight);
        inventoryList.add(0x14).writeU32(entryInfo.GuaranteedSpawns);
        inventoryList.add(0x18).writeU32(entryInfo.MaximumSpawns);
        inventoryList.add(0x1C).writeU32(entryInfo.StackSizeToSpawn);
        inventoryList.add(0x20).writeU64(0); // CurrentSpawns / パディング

        var itemNum = entryItems.length;
        if (!arrayInit(inventoryList, 8, itemNum, itemNum)) {
            continue;
        }
        for (var m = 0; m < itemNum; m++) {
            var itemSlot = getArrayItemAddr(inventoryList, 8, m);
            if (itemSlot !== null) {
                itemSlot.writePointer(entryItems[m]);
            }
        }
    }

    patchedDropTables.set(tableKey, table.readPointer().toString());
}

/**
 * ドロップテーブル参照前にカスタムドロップ定義を適用する。
 * @param {InvocationArguments} args - 関数引数（args[0]: UDH_DropTable）
 */
function onDropTableAccessEnter(args) {
    try {
        applyCustomDropTable(args[0]);
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(UDH_DropTable_GetGuaranteedDrops_addr, {
    onEnter: onDropTableAccessEnter,
});

Interceptor.attach(UDH_DropTable_GetRandomDrops_addr, {
    onEnter: onDropTableAccessEnter,
});
