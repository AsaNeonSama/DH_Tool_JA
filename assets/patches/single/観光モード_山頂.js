/**
 * 観光モード（山頂 / Departure_Persistent）
 * ボイラー自動給炭・過圧防止・航路自動操舵・出口氷壁のニトロ爆破を行う。
 * 注意: マップ補強_山頂.js とは併用不可（追加氷壁が航路を塞ぐため）。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');
var WORLD_NAME_KEYWORD = 'departure';
var ROLE_AUTHORITY = 3;

var RVA_WARSHIP_SET_ENABLE_AUTO_MOVE = 0xE81E50;
var RVA_WARSHIP_FUEL_BOILER = 0xE69750;
var RVA_ACTOR_EXEC_K2_GET_ROTATION = 0x2988EF0;
var RVA_ACTOR_SET_ACTOR_ROTATION = 0x22E1260;
var RVA_UWORLD_SPAWN_ACTOR_5ARG = 0x26254A0;
var RVA_ACTOR_SPAWN_PARAMS_CTOR = 0x29584A0;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_STATIC_LOAD_OBJECT = 0x137B290;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_FNAME_GET_PLAIN_NAME_STRING = 0x11604F0;
var RVA_GWORLD = 0x46ED420;
var RVA_GAME_STATE_HANDLE_MATCH_STARTED = 0xD99080;
var RVA_GAME_STATE_TICK = 0xDAD420;
var RVA_WARSHIP_TICK_OVERPRESSURE_CHECK = 0xE88272;

// ADH_Warship::Tick (0xE88272) の過圧チェック期待命令列: comiss + jbe (0x76)
// +7バイト目 (0xE88279) を 0x76 (jbe) -> 0xEB (jmp) に書き換え、過圧上昇・爆発経路を無効化する
var EXPECTED_OVERPRESSURE_BYTES = [0x0F, 0x2F, 0x05, 0x4B, 0xDD, 0x5B, 0x02, 0x76, 0x12];
var OVERPRESSURE_PATCH_OFFSET = 7;
var OPCODE_JMP_SHORT = 0xEB;

// 検証済み UE4 構造体オフセット
var OFF_UOBJECT_NAME_PRIVATE = 0x18;
var OFF_ACTOR_ROLE = 0xF0;
var OFF_ACTOR_ROOT_COMPONENT = 0x130;
var OFF_SCENE_COMPONENT_WORLD_LOC_X = 0x1D0; // ワールド座標 X (ComponentToWorld.Translation.X)
var OFF_WORLD_TIME_SECONDS = 0x598;          // UWorld::TimeSeconds (slomo に追従)
var OFF_GAMESTATE_WARSHIP = 0x2B0;
var OFF_GAMESTATE_SHIP_ARRIVED = 0x3D0;
var OFF_GAMESTATE_WINNING_TEAM = 0x51C;
var OFF_WARSHIP_BOILER = 0x2E0;
var OFF_BOILER_PRESSURE_LEVEL = 0x2B4;
var OFF_FFRAME_CODE = 0x20;
var OFF_SPAWN_PARAMS_OWNER = 0x10;
var OFF_SPAWN_PARAMS_COLLISION_METHOD = 0x28;
var SIZEOF_SPAWN_PARAMS = 0x30;
var SPAWN_COLLISION_ALWAYS_SPAWN = 1;

// slomo 倍率に依存せず同一タイミングで操舵するためのゲーム内時間間隔（秒）
var SAILING_START_DELAY_SEC = 1.0;
var SAILING_TICK_INTERVAL_SEC = 0.1;

var NITRO_EXPLOSION_CLASS = '/Game/Blueprints/Game/BP_Explosion_Nitro.BP_Explosion_Nitro_C';
var NITRO_LOCATION = [20966.8984375, -12676.6982421875, 213.27685546875];
var NITRO_ROTATION = [1.0, 1.0, 1.0];

// 山頂マップ自動航行ウェイポイント（X座標閾値 -> 相対 Yaw 回転角 [度]）
var DEPARTURE_WAYPOINTS = [
    { x: -50854.26171875, yawOffset: 5 },
    { x: -43095.00390625, yawOffset: 15 },
    { x: -36204.8671875, yawOffset: -15 },
    { x: -29616.12109375, yawOffset: 25 },
    { x: -24594.099609375, yawOffset: -10 },
    { x: -21000.013671875, yawOffset: 30 },
    { x: -8551.7890625, yawOffset: -10 },
    { x: -5941.32177734375, yawOffset: -10 },
    { x: -2222.822265625, yawOffset: -20 },
    { x: 1808.0069580078125, yawOffset: -20 },
    { x: 6416.56787109375, yawOffset: -15 },
    { x: 9336.3857421875, yawOffset: -22 },
    { x: 15526.5, yawOffset: 0 },
];

var base = Module.findBaseAddress(MODULE_NAME);
var GWorld = base.add(RVA_GWORLD);
var ADH_GameState_HandleMatchHasStarted_addr = base.add(RVA_GAME_STATE_HANDLE_MATCH_STARTED);
var ADH_GameState_Tick_addr = base.add(RVA_GAME_STATE_TICK);
var ADH_Warship_Tick_OverpressureCheck_addr = base.add(RVA_WARSHIP_TICK_OVERPRESSURE_CHECK);

var ADH_Warship_SetEnableAutoMove = new NativeFunction(
    base.add(RVA_WARSHIP_SET_ENABLE_AUTO_MOVE),
    'void',
    ['pointer', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_Warship_FuelBoiler = new NativeFunction(
    base.add(RVA_WARSHIP_FUEL_BOILER),
    'void',
    ['pointer', 'float'],
    { abi: 'win64', exceptions: 'propagate' }
);
var AActor_execK2_GetActorRotation = new NativeFunction(
    base.add(RVA_ACTOR_EXEC_K2_GET_ROTATION),
    'void',
    ['pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var AActor_SetActorRotation = new NativeFunction(
    base.add(RVA_ACTOR_SET_ACTOR_ROTATION),
    'void',
    ['pointer', 'pointer', 'int32'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UWorld_SpawnActor = new NativeFunction(
    base.add(RVA_UWORLD_SPAWN_ACTOR_5ARG),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FActorSpawnParameters_ctor = new NativeFunction(
    base.add(RVA_ACTOR_SPAWN_PARAMS_CTOR),
    'void',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticFindObject = new NativeFunction(
    base.add(RVA_STATIC_FIND_OBJECT),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticLoadObject = new NativeFunction(
    base.add(RVA_STATIC_LOAD_OBJECT),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'pointer', 'int8', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UClass_GetPrivateStaticClass = new NativeFunction(
    base.add(RVA_UCLASS_GET_PRIVATE_STATIC_CLASS),
    'pointer',
    [],
    { abi: 'win64', exceptions: 'propagate' }
);
var FName_GetPlainNameString = new NativeFunction(
    base.add(RVA_FNAME_GET_PLAIN_NAME_STRING),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

// 再利用バッファ（毎 Tick の確保を回避。execK2_GetActorRotation が FFrame.Code [+0x20] を参照）
var gStackFrame = Memory.alloc(0x40);
var gRotResult = Memory.alloc(16);
var gNewRotation = Memory.alloc(16);

// 試合ごとの自動航行状態（ADH_GameState::HandleMatchHasStarted ごとにリセット）
var activeWorldKey = null;
var activeGameStateKey = null;
var nextWaypointIndex = 0;
var nitroSpawned = false;
var startAtGameSec = 0.0;
var lastTickGameSec = -1.0;

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * UObject のプレーンなオブジェクト名を取得する。
 * @param {NativePointer} uObjectPtr - 対象 UObject ポインタ
 * @returns {string} オブジェクト名（取得不可時は空文字）
 */
function getUObjectName(uObjectPtr) {
    if (uObjectPtr.isNull()) {
        return '';
    }
    var capacity = 128;
    var fStringPtr = Memory.alloc(16 + capacity * 2);
    fStringPtr.writePointer(fStringPtr.add(16));
    fStringPtr.add(8).writeU32(0);
    fStringPtr.add(12).writeU32(capacity);
    FName_GetPlainNameString(uObjectPtr.add(OFF_UOBJECT_NAME_PRIVATE), fStringPtr);
    var dataPtr = fStringPtr.readPointer();
    if (dataPtr.isNull()) {
        return '';
    }
    var text = dataPtr.readUtf16String();
    return text ? text : '';
}

/**
 * 対象ワールドが山頂マップ (Departure) であるか判定する。
 * @param {NativePointer} worldPtr - UWorld ポインタ
 * @returns {boolean} 山頂マップの場合 true
 */
function isDepartureWorld(worldPtr) {
    var worldName = getUObjectName(worldPtr);
    return worldName.toLowerCase().indexOf(WORLD_NAME_KEYWORD) !== -1;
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
function getClassByName(className) {
    var uClassPtr = UClass_GetPrivateStaticClass();
    if (uClassPtr.isNull()) {
        return ptr(0);
    }
    var found = findObjectByName(className, uClassPtr);
    if (!found.isNull()) {
        return found;
    }
    return loadObjectByName(className, uClassPtr);
}

/**
 * アクターのワールド X 座標を取得する。
 * @param {NativePointer} actorPtr - 対象 AActor ポインタ
 * @returns {number} ワールド X 座標（取得不可時は NaN）
 */
function getActorLocationX(actorPtr) {
    var rootComp = actorPtr.add(OFF_ACTOR_ROOT_COMPONENT).readPointer();
    if (rootComp.isNull()) {
        return NaN;
    }
    return rootComp.add(OFF_SCENE_COMPONENT_WORLD_LOC_X).readFloat();
}

/**
 * 艦船の現在 Yaw 角へ相対オフセットを加算して回転を更新する。
 * @param {NativePointer} warshipPtr - ADH_Warship ポインタ
 * @param {number} offsetYaw - 加算する Yaw 角度（度）
 */
function applyYawOffset(warshipPtr, offsetYaw) {
    if (offsetYaw === 0) {
        return;
    }
    gStackFrame.add(OFF_FFRAME_CODE).writePointer(ptr(0));
    AActor_execK2_GetActorRotation(warshipPtr, gStackFrame, gRotResult);
    var pitch = gRotResult.readFloat();
    var yaw = gRotResult.add(4).readFloat();
    var roll = gRotResult.add(8).readFloat();
    if (!Number.isFinite(pitch) || !Number.isFinite(yaw) || !Number.isFinite(roll)) {
        return;
    }

    gNewRotation.writeFloat(pitch);
    gNewRotation.add(4).writeFloat(yaw + offsetYaw);
    gNewRotation.add(8).writeFloat(roll);
    AActor_SetActorRotation(warshipPtr, gNewRotation, 0);
}

/**
 * 出口氷壁の位置へニトロ爆発アクターをスポーンする。
 * @param {NativePointer} worldPtr - 対象 UWorld ポインタ
 */
function spawnExitNitro(worldPtr) {
    var nitroClass = getClassByName(NITRO_EXPLOSION_CLASS);
    if (nitroClass.isNull()) {
        return;
    }
    var location = Memory.alloc(16);
    location.writeFloat(NITRO_LOCATION[0]);
    location.add(4).writeFloat(NITRO_LOCATION[1]);
    location.add(8).writeFloat(NITRO_LOCATION[2]);

    var rotation = Memory.alloc(16);
    rotation.writeFloat(NITRO_ROTATION[0]);
    rotation.add(4).writeFloat(NITRO_ROTATION[1]);
    rotation.add(8).writeFloat(NITRO_ROTATION[2]);

    var spawnParams = Memory.alloc(SIZEOF_SPAWN_PARAMS);
    FActorSpawnParameters_ctor(spawnParams);
    spawnParams.add(OFF_SPAWN_PARAMS_OWNER).writePointer(ptr(0));
    // 衝突を無視して常にスポーンさせる (AlwaysSpawn)
    spawnParams.add(OFF_SPAWN_PARAMS_COLLISION_METHOD).writeU8(SPAWN_COLLISION_ALWAYS_SPAWN);

    UWorld_SpawnActor(worldPtr, nitroClass, location, rotation, spawnParams);
}

/**
 * 給炭・過圧リセット・自動航行およびウェイポイント操舵を1周期分実行する。
 * @param {NativePointer} gameStatePtr - ADH_GameState ポインタ
 * @param {NativePointer} worldPtr - UWorld ポインタ
 */
function tickSightseeingSailing(gameStatePtr, worldPtr) {
    var warship = gameStatePtr.add(OFF_GAMESTATE_WARSHIP).readPointer();
    if (warship.isNull()) {
        return;
    }
    var boiler = warship.add(OFF_WARSHIP_BOILER).readPointer();
    if (boiler.isNull()) {
        return;
    }
    var shipX = getActorLocationX(warship);
    if (!Number.isFinite(shipX)) {
        return;
    }

    boiler.add(OFF_BOILER_PRESSURE_LEVEL).writeFloat(0.0);
    ADH_Warship_FuelBoiler(warship, 1.0);
    ADH_Warship_SetEnableAutoMove(warship, 1);

    if (nextWaypointIndex >= DEPARTURE_WAYPOINTS.length) {
        if (!nitroSpawned) {
            nitroSpawned = true;
            spawnExitNitro(worldPtr);
        }
        return;
    }

    var waypoint = DEPARTURE_WAYPOINTS[nextWaypointIndex];
    if (shipX >= waypoint.x) {
        applyYawOffset(warship, waypoint.yawOffset);
        nextWaypointIndex += 1;
    }
}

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
 * 過圧判定の条件分岐命令 (jbe) を無条件ジャンプ (jmp) へ書き換えるコールバック。
 * @param {NativePointer} code - 書き込み可能なコードポインタ
 */
function writeOverpressureJmpByte(code) {
    code.writeU8(OPCODE_JMP_SHORT);
}

/**
 * UWorld::TimeSeconds からゲーム内経過秒数を取得する（slomo 倍率に追従）。
 * @param {NativePointer} worldPtr - UWorld ポインタ
 * @returns {number} 経過秒数（無効時は NaN）
 */
function getWorldTimeSeconds(worldPtr) {
    if (worldPtr.isNull()) {
        return NaN;
    }
    var t = worldPtr.add(OFF_WORLD_TIME_SECONDS).readFloat();
    return Number.isFinite(t) ? t : NaN;
}

/**
 * 山頂マップでの試合開始時に自動航行状態を初期化する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
 */
function onMatchHasStartedEnter(args) {
    try {
        var gameState = args[0];
        var world = GWorld.readPointer();
        if (gameState.isNull() || world.isNull() || !isDepartureWorld(world)) {
            activeWorldKey = null;
            activeGameStateKey = null;
            return;
        }
        var nowGameSec = getWorldTimeSeconds(world);
        if (!Number.isFinite(nowGameSec)) {
            activeWorldKey = null;
            activeGameStateKey = null;
            return;
        }
        activeWorldKey = world.toString();
        activeGameStateKey = gameState.toString();
        nextWaypointIndex = 0;
        nitroSpawned = false;
        startAtGameSec = nowGameSec + SAILING_START_DELAY_SEC;
        lastTickGameSec = -1.0;
    } catch (e) {}
}

/**
 * GameState の Tick ごとにゲーム内時間ベースで山頂マップの自動航行制御を更新する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
 */
function onGameStateTickEnter(args) {
    try {
        if (activeWorldKey === null) {
            return;
        }
        var gameState = args[0];
        if (gameState.isNull() || gameState.toString() !== activeGameStateKey) {
            return;
        }
        if (gameState.add(OFF_ACTOR_ROLE).readU8() !== ROLE_AUTHORITY) {
            return;
        }
        var world = GWorld.readPointer();
        if (world.isNull() || world.toString() !== activeWorldKey) {
            activeWorldKey = null;
            activeGameStateKey = null;
            return;
        }
        if (
            gameState.add(OFF_GAMESTATE_SHIP_ARRIVED).readU8() !== 0 ||
            gameState.add(OFF_GAMESTATE_WINNING_TEAM).readU8() !== 0
        ) {
            activeWorldKey = null;
            activeGameStateKey = null;
            return;
        }
        var gameSec = getWorldTimeSeconds(world);
        if (!Number.isFinite(gameSec) || gameSec < startAtGameSec) {
            return;
        }
        if (lastTickGameSec >= 0.0 && (gameSec - lastTickGameSec) < SAILING_TICK_INTERVAL_SEC) {
            return;
        }
        lastTickGameSec = gameSec;
        tickSightseeingSailing(gameState, world);
    } catch (e) {}
}

// ============================================================================
// 3. フック・パッチ適用
// ============================================================================

Interceptor.attach(ADH_GameState_HandleMatchHasStarted_addr, {
    onEnter: onMatchHasStartedEnter,
});

Interceptor.attach(ADH_GameState_Tick_addr, {
    onEnter: onGameStateTickEnter,
});

try {
    if (matchesExpectedBytes(ADH_Warship_Tick_OverpressureCheck_addr, EXPECTED_OVERPRESSURE_BYTES)) {
        Memory.patchCode(
            ADH_Warship_Tick_OverpressureCheck_addr.add(OVERPRESSURE_PATCH_OFFSET),
            1,
            writeOverpressureJmpByte
        );
    }
} catch (e) {}
