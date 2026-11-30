/**
 * グレネード
 * 対象アイテムを投擲して着地した地点に火薬爆発アクターを生成する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');
var PICKUP_DESTROY_DELAY_SEC = 0.1;

/*
 * 爆発ブループリント候補:
 * - /Game/Blueprints/Game/BP_Explosion_Nitro.BP_Explosion_Nitro_C (ニトロ)
 * - /Game/Blueprints/Game/BP_Explosion_Gunpowder.BP_Explosion_Gunpowder_C (火薬)
 * - /Game/Blueprints/Game/BP_Explosion_Gunpowder_OffShip.BP_Explosion_Gunpowder_OffShip_C (船外火薬)
 */
var EXPLOSION_CLASS_PATH = '/Game/Blueprints/Game/BP_Explosion_Gunpowder.BP_Explosion_Gunpowder_C';

var GRENADE_PICKUP_NAMES = new Set([
    'BP_Rock_Pickup_C',
    'BP_Stick_Pickup_C',
    'BP_Coal_Pickup_C',
    'BP_LeadIngot_Pickup_C',
    'BP_Whetstone_Pickup_C',
    'BP_BoneClub_Pickup_C',
    'BP_CoalBarrel_Pickup_C',
    'BP_Sword_Pickup_C',
    'BP_WoodAxe_Pickup_C',
    'BP_IceAxe_Pickup_C',
    'BP_Cleaver_Pickup_C',
]);

var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_LOAD_OBJECT = 0x137B290;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_UOBJECT_GET_WORLD = 0x13075A0;
var RVA_ACTOR_SET_LIFESPAN = 0x22E9780;
var RVA_ACTOR_SPAWN_PARAMS_CTOR = 0x29584A0;
var RVA_UWORLD_SPAWN_ACTOR = 0x2624510;
var RVA_FNAME_GET_PLAIN_NAME_STRING = 0x11604F0;
var RVA_PICKUP_ON_MOVEMENT_STOPPED = 0xDD77C0;

var OFF_TARRAY_NUM = 0x8;
var OFF_TARRAY_MAX = 0xC;
var OFF_UOBJECT_NAME_PRIVATE = 0x18;
var OFF_ACTOR_ROOT_COMPONENT = 0x130;
var OFF_SCENE_COMP_TO_WORLD = 0x1C0;
var OFF_SPAWN_PARAMS_COLLISION_METHOD = 0x28;
var SIZEOF_SPAWN_PARAMS = 0x30;
var SPAWN_COLLISION_ALWAYS_SPAWN = 1;

var base = Module.findBaseAddress(MODULE_NAME);
var ADH_InventoryPickup_OnPickupMovementStopped_addr = base.add(RVA_PICKUP_ON_MOVEMENT_STOPPED);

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
var UObject_GetWorld = new NativeFunction(
    base.add(RVA_UOBJECT_GET_WORLD),
    'pointer',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var AActor_SetLifeSpan = new NativeFunction(
    base.add(RVA_ACTOR_SET_LIFESPAN),
    'void',
    ['pointer', 'float'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FActorSpawnParameters_FActorSpawnParameters = new NativeFunction(
    base.add(RVA_ACTOR_SPAWN_PARAMS_CTOR),
    'void',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UWorld_SpawnActor = new NativeFunction(
    base.add(RVA_UWORLD_SPAWN_ACTOR),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FName_GetPlainNameString = new NativeFunction(
    base.add(RVA_FNAME_GET_PLAIN_NAME_STRING),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * アクターの RootComponent からワールド Transform ポインタを取得する。
 * @param {NativePointer} actor - 対象 AActor ポインタ
 * @returns {NativePointer} ComponentToWorld のポインタ（取得不可時は NULL）
 */
function getActorTransform(actor) {
    if (actor.isNull()) {
        return ptr(0);
    }
    var rootComponent = actor.add(OFF_ACTOR_ROOT_COMPONENT).readPointer();
    if (rootComponent.isNull()) {
        return ptr(0);
    }
    return rootComponent.add(OFF_SCENE_COMP_TO_WORLD);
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
 * クラスパスから UClass ポインタを取得する（未ロード時は動的ロード）。
 * @param {string} className - ブループリントクラスパス
 * @returns {NativePointer} UClass ポインタ（失敗時は NULL）
 */
function getClass(className) {
    var staticClass = UClass_GetPrivateStaticClass();
    if (staticClass.isNull()) {
        return ptr(0);
    }
    var clazz = findObjectByName(className, staticClass);
    if (!clazz.isNull()) {
        return clazz;
    }
    return loadObjectByName(className, staticClass);
}

/**
 * 衝突を無視して指定ワールドにアクターをスポーンする。
 * @param {NativePointer} world - 対象 UWorld ポインタ
 * @param {NativePointer} clazz - スポーンする UClass ポインタ
 * @param {NativePointer} transform - ワールド Transform ポインタ
 * @returns {NativePointer} 生成されたアクター（失敗時は NULL）
 */
function spawnActor(world, clazz, transform) {
    if (world.isNull() || clazz.isNull() || transform.isNull()) {
        return ptr(0);
    }
    var parameters = Memory.alloc(SIZEOF_SPAWN_PARAMS);
    FActorSpawnParameters_FActorSpawnParameters(parameters);
    // 衝突を無視して常にスポーンさせる (AlwaysSpawn)
    parameters.add(OFF_SPAWN_PARAMS_COLLISION_METHOD).writeU8(SPAWN_COLLISION_ALWAYS_SPAWN);
    return UWorld_SpawnActor(world, clazz, transform, parameters);
}

/**
 * 指定文字数分のバッファを持つ一時 FString を確保する。
 * @param {number} length - 確保する UTF-16 文字数
 * @returns {NativePointer} 確保した FString ポインタ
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
 * 着地イベント発生元のピックアップポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_InventoryPickup）
 */
function onPickupMovementStoppedEnter(args) {
    try {
        this.inventoryPickup = args[0];
    } catch (e) {}
}

/**
 * 対象アイテムの着地完了時にアイテムを破棄し、火薬爆発を生成する。
 */
function onPickupMovementStoppedLeave() {
    try {
        var pickup = this.inventoryPickup;
        if (!pickup || pickup.isNull()) {
            return;
        }
        var inventoryName = getObjectName(pickup);
        if (!GRENADE_PICKUP_NAMES.has(inventoryName)) {
            return;
        }
        var pos = getActorTransform(pickup);
        var explosionClass = getClass(EXPLOSION_CLASS_PATH);
        var world = UObject_GetWorld(pickup);
        if (pos.isNull() || explosionClass.isNull() || world.isNull()) {
            return;
        }
        AActor_SetLifeSpan(pickup, PICKUP_DESTROY_DELAY_SEC);
        spawnActor(world, explosionClass, pos);
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_InventoryPickup_OnPickupMovementStopped_addr, {
    onEnter: onPickupMovementStoppedEnter,
    onLeave: onPickupMovementStoppedLeave,
});
