/**
 * マップ補強（広漠）
 * 広漠マップ開始時に追加の動物・ニトロ箱・破壊可能な氷壁をスポーン配置する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

var RVA_ACTOR_SPAWN_PARAMS_CTOR = 0x29584A0;
var RVA_UWORLD_SPAWN_ACTOR = 0x2624510;
var RVA_ACTOR_SET_ACTOR_SCALE_3D = 0x22E8E90;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_LOAD_OBJECT = 0x137B290;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_GWORLD = 0x46ED420;
var RVA_HUMAN_CHARACTER_ADD_STARTING_INVENTORY = 0xD46F10;

var OFF_WORLD_AUTHORITY_GAME_MODE = 0x118;
var OFF_GAME_MODE_GAME_STATE = 0x280;
var OFF_SPAWN_PARAMS_OWNER = 0x10;
var OFF_SPAWN_PARAMS_COLLISION_METHOD = 0x28;
var SIZEOF_SPAWN_PARAMS = 0x30;
var SPAWN_COLLISION_ALWAYS_SPAWN = 1;

// 追加配置するアクター一覧: [クラスパス, 回転[X,Y,Z], 座標[X,Y,Z], スケール[X,Y,Z]]
var ACTORS_TO_SPAWN = [
    [
        '/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C', // 左側巨大ネズミ（地表 Z=748.46 へ落下ゼロでスナップ着地）
        [0, 0, 0],
        [-15019.61, -3055.90, 575.00],
        [20, 20, 20],
    ],
    [
        '/Game/Blueprints/AI/Predators/BP_Predator_Bear.BP_Predator_Bear_C', // 中央島クマ
        [0, 0, 0],
        [-3537.25, 4185.95, 55.15],
        [1, 1, 1],
    ],
    [
        '/Game/Blueprints/AI/Predators/BP_Predator_Wolf.BP_Predator_Wolf_C', // 中央島オオカミ1
        [0, 0, 0],
        [-4745.48, 3453.55, 165.75],
        [1, 1, 1],
    ],
    [
        '/Game/Blueprints/AI/Predators/BP_Predator_Wolf.BP_Predator_Wolf_C', // 中央島オオカミ2
        [0, 0, 0],
        [-4775.48, 3453.55, 165.75],
        [1, 1, 1],
    ],
    [
        '/Game/Blueprints/AI/Predators/BP_Predator_Wolf.BP_Predator_Wolf_C', // 中央島オオカミ3
        [0, 0, 0],
        [-4805.48, 3453.55, 165.75],
        [1, 1, 1],
    ],
    [
        '/Game/Blueprints/AI/Predators/BP_Predator_Wolf.BP_Predator_Wolf_C', // 中央島オオカミ4
        [0, 0, 0],
        [-4845.48, 3453.55, 265.75],
        [1, 1, 1],
    ],
    [
        '/Game/Blueprints/AI/Predators/BP_Predator_Wolf.BP_Predator_Wolf_C', // 中央島オオカミ5
        [0, 0, 0],
        [-4875.48, 3453.55, 265.75],
        [1, 1, 1],
    ],
    [
        '/Game/Blueprints/Environment/EnvironmentContianers/BP_CoveredCrate_Storage_Nitro.BP_CoveredCrate_Storage_Nitro_C', // ニトロ箱
        [0, 0, 0],
        [-3891.89, 2710.32, 120.65],
        [1, 1, 1],
    ],
    [
        '/Game/Blueprints/Environment/DestructibleShip/BP_DestructibleIceWall.BP_DestructibleIceWall_C', // 左氷壁
        [0, 0, 0],
        [-6576.14, -1756.27, -75.50],
        [0.7, 0.7, 0.7],
    ],
    [
        '/Game/Blueprints/Environment/DestructibleShip/BP_DestructibleIceWall.BP_DestructibleIceWall_C', // 右氷壁
        [0, 0, 0],
        [-3741.89, 10318.94, -100.15],
        [0.7, 0.7, 0.7],
    ],
];

var base = Module.findBaseAddress(MODULE_NAME);
var GWorld = base.add(RVA_GWORLD);
var ADH_HumanCharacter_AddStartingInventory_addr = base.add(RVA_HUMAN_CHARACTER_ADD_STARTING_INVENTORY);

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
var AActor_SetActorScale3D = new NativeFunction(
    base.add(RVA_ACTOR_SET_ACTOR_SCALE_3D),
    'void',
    ['pointer', 'pointer'],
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

var lastSpawnedWorld = null;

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
 * オーナーを指定して衝突無視でアクターをスポーンする。
 * @param {NativePointer} world - 対象 UWorld ポインタ
 * @param {NativePointer} clazz - スポーンする UClass ポインタ
 * @param {NativePointer} transform - 16バイト整列済みの FTransform ポインタ
 * @param {NativePointer} owner - オーナーアクターポインタ
 * @returns {NativePointer} 生成されたアクター（失敗時は NULL）
 */
function spawnActor(world, clazz, transform, owner) {
    if (world.isNull() || clazz.isNull() || transform.isNull()) {
        return ptr(0);
    }
    var parameters = Memory.alloc(SIZEOF_SPAWN_PARAMS);
    FActorSpawnParameters_FActorSpawnParameters(parameters);
    parameters.add(OFF_SPAWN_PARAMS_OWNER).writePointer(owner);
    // 衝突を無視して常にスポーンさせる (AlwaysSpawn)
    parameters.add(OFF_SPAWN_PARAMS_COLLISION_METHOD).writeU8(SPAWN_COLLISION_ALWAYS_SPAWN);
    return UWorld_SpawnActor(world, clazz, transform, parameters);
}

/**
 * UWorld::SpawnActor の SSE 整列要件を満たす 16 バイト整列済み FTransform を構築する。
 * @param {number[]} rot - 回転ベクトル [X, Y, Z]
 * @param {number[]} pos - 座標 [X, Y, Z]
 * @param {number[]} scale - スケール [X, Y, Z]
 * @returns {NativePointer} FTransform ポインタ
 */
function makeTransform(rot, pos, scale) {
    // UWorld::SpawnActor の SSE 整列命令 (andps) 向けに 16 バイト整列し、GC 防止のため元バッファを保持する
    var rawBuffer = Memory.alloc(16 * 4);
    var transformBuffer = rawBuffer.add(15).and(ptr('0xFFFFFFFFFFFFFFF0'));
    transformBuffer._backing = rawBuffer;

    transformBuffer.add(0).writeFloat(rot[0]);
    transformBuffer.add(4).writeFloat(rot[1]);
    transformBuffer.add(8).writeFloat(rot[2]);
    transformBuffer.add(12).writeFloat(1.0); // 単位クォータニオン W

    transformBuffer.add(16).writeFloat(pos[0]);
    transformBuffer.add(20).writeFloat(pos[1]);
    transformBuffer.add(24).writeFloat(pos[2]);
    transformBuffer.add(28).writeFloat(0.0);

    transformBuffer.add(32).writeFloat(scale[0]);
    transformBuffer.add(36).writeFloat(scale[1]);
    transformBuffer.add(40).writeFloat(scale[2]);
    transformBuffer.add(44).writeFloat(0.0);
    return transformBuffer;
}

/**
 * 現在の GWorld から AGameState ポインタを取得する。
 * @returns {NativePointer} AGameState ポインタ（取得不可時は NULL）
 */
function getGameState() {
    var world = GWorld.readPointer();
    if (world.isNull()) {
        return ptr(0);
    }
    var authorityGameMode = world.add(OFF_WORLD_AUTHORITY_GAME_MODE).readPointer();
    if (authorityGameMode.isNull()) {
        return ptr(0);
    }
    return authorityGameMode.add(OFF_GAME_MODE_GAME_STATE).readPointer();
}

/**
 * 初期インベントリ付与完了後にワールド単位で一度だけ追加アクターを配置する。
 */
function onAddStartingInventoryLeave() {
    try {
        var world = GWorld.readPointer();
        var gameState = getGameState();
        if (world.isNull() || gameState.isNull()) {
            return;
        }
        var worldKey = world.toString();
        if (lastSpawnedWorld === worldKey) {
            return;
        }
        lastSpawnedWorld = worldKey;
        for (var i = 0; i < ACTORS_TO_SPAWN.length; i++) {
            try {
                var spec = ACTORS_TO_SPAWN[i];
                var actorClass = getClass(spec[0]);
                if (actorClass.isNull()) {
                    continue;
                }
                var scale = spec[3];
                var transform = makeTransform(spec[1], spec[2], scale);
                var actor = spawnActor(world, actorClass, transform, gameState);
                if (!actor.isNull() && (scale[0] !== 1 || scale[1] !== 1 || scale[2] !== 1)) {
                    var scaleVec = Memory.alloc(16);
                    scaleVec.add(0).writeFloat(scale[0]);
                    scaleVec.add(4).writeFloat(scale[1]);
                    scaleVec.add(8).writeFloat(scale[2]);
                    AActor_SetActorScale3D(actor, scaleVec);
                }
            } catch (e) {}
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_HumanCharacter_AddStartingInventory_addr, {
    onLeave: onAddStartingInventoryLeave,
});
