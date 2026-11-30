/**
 * 開幕沈黙
 * 試合開始 (InProgress 遷移) から 0.5 秒後に Tier 1 の「沈黙」スペルを自動発動する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

// ETotemSpellTiers: 0=未定義, 1=Tier0, 2=Tier1(30秒), 3=Tier2(45秒), 4=Tier3(60秒)
var SPELL_TIER_LEVEL_1 = 2;
var OPENING_HUSH_DELAY_SEC = 0.5;
var MIN_TIER1_CHARGE = 0.37;
var HUSH_SPELL_CLASS = '/Game/Blueprints/Game/Totems/TS_Hush.TS_Hush_C';
var SPELL_MANAGER_CLASS = '/Game/Blueprints/Game/Totems/BP_PlayerSpellManager.BP_PlayerSpellManager_C';

var RVA_ACTOR_SPAWN_PARAMS_CTOR = 0x29584A0;
var RVA_UWORLD_SPAWN_ACTOR = 0x2624510;
var RVA_UOBJECT_GET_WORLD = 0x13075A0;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_LOAD_OBJECT = 0x137B290;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_SPELL_MANAGER_CAST_SPELL = 0xE634A0;
var RVA_SPELL_MANAGER_CAST_SPELL_STATIC = 0xE63990;
var RVA_SPELL_MANAGER_SET_EQUIPPED_SPELLS = 0xE81F00;
var RVA_SPELL_MANAGER_SET_SPELL_CHARGE_TIER = 0xE82CF0;
var RVA_FTRANSFORM_IDENTITY = 0x455C4E0;
var RVA_GWORLD = 0x46ED420;
var RVA_GAME_STATE_HANDLE_MATCH_STARTED = 0xD99080;
var RVA_GAME_STATE_TICK = 0xDAD420;

var OFF_SPAWN_PARAMS_OWNER = 0x10;
var OFF_SPAWN_PARAMS_COLLISION_METHOD = 0x28;
var SIZEOF_SPAWN_PARAMS = 0x30;
var SPAWN_COLLISION_ALWAYS_SPAWN = 1;
var OFF_SPELL_MANAGER_EQUIPPED_COUNT = 0x228;
var OFF_SPELL_MANAGER_CHARGE = 0x284;
var OFF_WORLD_TIME_SECONDS = 0x598; // UWorld::TimeSeconds (slomo に追従)

var base = Module.findBaseAddress(MODULE_NAME);
var FTransform_Identity = base.add(RVA_FTRANSFORM_IDENTITY);
var GWorld = base.add(RVA_GWORLD);
var ADH_GameState_HandleMatchHasStarted_addr = base.add(RVA_GAME_STATE_HANDLE_MATCH_STARTED);
var ADH_GameState_Tick_addr = base.add(RVA_GAME_STATE_TICK);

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
var UObject_GetWorld = new NativeFunction(
    base.add(RVA_UOBJECT_GET_WORLD),
    'pointer',
    ['pointer'],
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
var ADH_SpellManager_CastSpell = new NativeFunction(
    base.add(RVA_SPELL_MANAGER_CAST_SPELL),
    'pointer',
    ['pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_SpellManager_CastSpellStatic = new NativeFunction(
    base.add(RVA_SPELL_MANAGER_CAST_SPELL_STATIC),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'uint8'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_SpellManager_SetEquippedSpells = new NativeFunction(
    base.add(RVA_SPELL_MANAGER_SET_EQUIPPED_SPELLS),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_SpellManager_SetSpellChargeTier = new NativeFunction(
    base.add(RVA_SPELL_MANAGER_SET_SPELL_CHARGE_TIER),
    'void',
    ['pointer', 'uint8'],
    { abi: 'win64', exceptions: 'propagate' }
);

var activeSpellManagers = [];
var pendingWorldKey = null;
var pendingCastAtSec = 0.0;
var lastCastWorldKey = null;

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
    var uClassPtr = UClass_GetPrivateStaticClass();
    if (uClassPtr.isNull()) {
        return ptr(0);
    }
    var clazz = findObjectByName(className, uClassPtr);
    if (!clazz.isNull()) {
        return clazz;
    }
    return loadObjectByName(className, uClassPtr);
}

/**
 * オーナーを指定して衝突無視でアクターをスポーンする。
 * @param {NativePointer} world - 対象 UWorld ポインタ
 * @param {NativePointer} clazz - スポーンする UClass ポインタ
 * @param {NativePointer} position - ワールド Transform ポインタ
 * @param {NativePointer} owner - オーナーアクターポインタ
 * @returns {NativePointer} 生成されたアクター（失敗時は NULL）
 */
function spawnActor(world, clazz, position, owner) {
    if (world.isNull() || clazz.isNull() || position.isNull()) {
        return ptr(0);
    }
    var parameters = Memory.alloc(SIZEOF_SPAWN_PARAMS);
    FActorSpawnParameters_FActorSpawnParameters(parameters);
    parameters.add(OFF_SPAWN_PARAMS_OWNER).writePointer(owner);
    // 衝突を無視して常にスポーンさせる (AlwaysSpawn)
    parameters.add(OFF_SPAWN_PARAMS_COLLISION_METHOD).writeU8(SPAWN_COLLISION_ALWAYS_SPAWN);
    return UWorld_SpawnActor(world, clazz, position, parameters);
}

/**
 * ワールド所有の一時 SpellManager を生成し、Tier 1 の沈黙スペルを発動する。
 * @param {NativePointer} gameState - 対象 ADH_GameState ポインタ
 * @returns {boolean} スペル発動に成功した場合 true
 */
function castOpeningHush(gameState) {
    if (gameState.isNull()) {
        return false;
    }
    var world = UObject_GetWorld(gameState);
    if (world.isNull()) {
        return false;
    }
    var spellManagerClass = getClass(SPELL_MANAGER_CLASS);
    var spellClass = getClass(HUSH_SPELL_CLASS);
    if (spellManagerClass.isNull() || spellClass.isNull()) {
        return false;
    }

    // 沈黙未装備でも全クライアントへ ActiveSpells を同期するため、ワールド所有の SpellManager を生成する
    var spellManager = spawnActor(world, spellManagerClass, FTransform_Identity, gameState);
    if (spellManager.isNull()) {
        return false;
    }
    activeSpellManagers.push(spellManager);

    // ワールド所有の一時 SpellManager には TS_Hush 単体のみを装備し、プレイヤー装備へ影響させない
    spellManager.add(OFF_SPELL_MANAGER_EQUIPPED_COUNT).writeU32(1);
    var singleSpellArr = Memory.alloc(24);
    singleSpellArr.writePointer(singleSpellArr.add(16));
    singleSpellArr.add(8).writeU32(1);
    singleSpellArr.add(12).writeU32(1);
    singleSpellArr.add(16).writePointer(spellClass);
    ADH_SpellManager_SetEquippedSpells(spellManager, singleSpellArr);

    // Tier 1 (TST_ONE=2、30秒) を設定し、チャージ残量 (+0x284) が閾値を満たすよう補正する
    ADH_SpellManager_SetSpellChargeTier(spellManager, SPELL_TIER_LEVEL_1);
    var currentCharge = spellManager.add(OFF_SPELL_MANAGER_CHARGE).readFloat();
    if (!Number.isFinite(currentCharge) || currentCharge < MIN_TIER1_CHARGE) {
        spellManager.add(OFF_SPELL_MANAGER_CHARGE).writeFloat(MIN_TIER1_CHARGE);
    }

    var spell = ADH_SpellManager_CastSpell(spellManager, spellClass, ptr(0));
    if (spell.isNull()) {
        spell = ADH_SpellManager_CastSpellStatic(gameState, spellClass, ptr(0), SPELL_TIER_LEVEL_1);
    }
    return !spell.isNull();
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
 * 試合開始時に開幕沈黙の遅延発動スケジュールを登録する。
 */
function onMatchHasStartedEnter() {
    try {
        var world = GWorld.readPointer();
        if (world.isNull()) {
            return;
        }
        var worldKey = world.toString();
        if (lastCastWorldKey === worldKey) {
            return;
        }
        var nowSec = getWorldTimeSeconds(world);
        if (!Number.isFinite(nowSec)) {
            return;
        }
        activeSpellManagers = [];
        // ポーカー画面終了後に確実に同期されるよう、InProgress 遷移から 0.5 秒後に発動する
        pendingWorldKey = worldKey;
        pendingCastAtSec = nowSec + OPENING_HUSH_DELAY_SEC;
    } catch (e) {}
}

/**
 * GameState の Tick 上で発動予定時刻を確認し、ゲームスレッド上で開幕沈黙を実行する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
 */
function onGameStateTickEnter(args) {
    try {
        if (pendingWorldKey === null) {
            return;
        }
        var gameState = args[0];
        if (gameState.isNull()) {
            return;
        }
        var world = GWorld.readPointer();
        if (world.isNull() || world.toString() !== pendingWorldKey) {
            return;
        }
        var nowSec = getWorldTimeSeconds(world);
        if (!Number.isFinite(nowSec) || nowSec < pendingCastAtSec) {
            return;
        }
        var worldToCast = pendingWorldKey;
        pendingWorldKey = null;
        if (castOpeningHush(gameState)) {
            lastCastWorldKey = worldToCast;
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_GameState_HandleMatchHasStarted_addr, {
    onEnter: onMatchHasStartedEnter,
});

Interceptor.attach(ADH_GameState_Tick_addr, {
    onEnter: onGameStateTickEnter,
});
