/**
 * ミステリーモード
 * 実傀儡を0人（試合前案内は傀儡2人表示）に設定し、UE4 ゲームスレッド上で
 * AI 悪霊イベント（呪文発動・船/ボイラー爆発・段階的な単体毒付与）を自動駆動する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');
var ROLE_AUTHORITY = 3;
var MAX_PLAYERS = 64;
var PRE_GAME_DISPLAY_THRALL_COUNT = 2;
var AI_SPELL_MANAGER_COUNT = 2;
var OUTDOOR_TARGET_MIN_DISTANCE = 1000;

var HUMAN_CHARACTER_CLASS_NAME = 'BP_HumanCharacter_C';
var SPELL_MANAGER_CLASS_PATH = '/Game/Blueprints/Game/Totems/BP_PlayerSpellManager.BP_PlayerSpellManager_C';
var EXPLOSION_CLASS_PATH = '/Game/Blueprints/Game/BP_Explosion_Gunpowder.BP_Explosion_Gunpowder_C';
var CANNIBAL_SPELL_CLASS_PATH = '/Game/Blueprints/Game/Totems/TS_CannibalAttack.TS_CannibalAttack_C';
var WHITEOUT_SPELL_CLASS_PATH = '/Game/Blueprints/Game/Totems/TS_Whiteout.TS_Whiteout_C';
var HUSH_SPELL_CLASS_PATH = '/Game/Blueprints/Game/Totems/TS_Hush.TS_Hush_C';

var RVA_ACTOR_SPAWN_PARAMS_CTOR = 0x29584A0;
var RVA_UWORLD_SPAWN_ACTOR = 0x2624510;
var RVA_UOBJECT_GET_WORLD = 0x13075A0;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_LOAD_OBJECT = 0x137B290;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_SPELL_MANAGER_CAST_SPELL = 0xE634A0;
var RVA_SPELL_MANAGER_CAN_CAST = 0xE62E30;
var RVA_SPELL_MANAGER_SET_EQUIPPED_SPELLS = 0xE81F00;
var RVA_GAME_INSTANCE_GET_INSTANCE = 0xD93240;
var RVA_SPELL_MANAGER_SET_SPELL_CHARGE_TIER = 0xE82CF0;
var RVA_FNAME_GET_PLAIN_NAME_STRING = 0x11604F0;
var RVA_FTRANSFORM_IDENTITY = 0x455C4E0;
var RVA_GWORLD = 0x46ED420;
var RVA_GAME_STATE_HANDLE_MATCH_STARTED = 0xD99080;
var RVA_GAME_STATE_TICK = 0xDAD420;
var RVA_PC_SHOW_PREGAME_INSTRUCTIONS = 0xEE7E50;
var RVA_GAME_MODE_RANDOMIZE_THRALLS = 0xDA4620;
var RVA_PLAYER_STATE_SET_IS_THRALL = 0xE4E880;

// 検証済み UE4 構造体オフセット
var OFF_UOBJECT_CLASS_PRIVATE = 0x10;
var OFF_UOBJECT_NAME_PRIVATE = 0x18;
var OFF_ACTOR_ROLE = 0xF0;
var OFF_ACTOR_ROOT_COMPONENT = 0x130;
var OFF_SCENE_COMPONENT_WORLD_TRANSFORM = 0x1C0;
var OFF_GAMESTATE_PLAYER_ARRAY = 0x238;
var OFF_GAMESTATE_WARSHIP = 0x2B0;
var OFF_GAMESTATE_SHIP_ARRIVED = 0x3D0;
var OFF_GAMESTATE_WINNING_TEAM = 0x51C;
var OFF_WARSHIP_BOILER = 0x2E0;
var OFF_PLAYERSTATE_PAWN = 0x280;
var OFF_PLAYERSTATE_IS_DEAD = 0x570;
var OFF_PLAYERSTATE_IS_THRALL = 0x572;
var OFF_WORLD_TIME_SECONDS = 0x598; // UWorld::TimeSeconds (slomo に追従)
var OFF_HUMAN_SHIP_BASE = 0x9F8;
var OFF_HUMAN_INSIDE_SHIP = 0xE44;
var OFF_HUMAN_POISONED = 0x1250;
var OFF_SPELLMANAGER_MAX_SPELLS = 0x228;
var OFF_SPELLMANAGER_CHARGE_LEVEL = 0x284;
var OFF_GAMEINSTANCE_THRALL_SPELLS = 0x440;
var OFF_SPAWN_PARAMS_OWNER = 0x10;
var OFF_SPAWN_PARAMS_COLLISION_METHOD = 0x28;
var SIZEOF_SPAWN_PARAMS = 0x30;
var SPAWN_COLLISION_ALWAYS_SPAWN = 1;

// イベント発生間隔設定（秒）
var CAST_INITIAL_MIN_SEC = 240;
var CAST_INITIAL_MAX_SEC = 360;
var CAST_COOLDOWN_MIN_SEC = 5;
var CAST_COOLDOWN_MAX_SEC = 20;

var POISON_INITIAL_MIN_SEC = 300;
var POISON_INITIAL_MAX_SEC = 520;
var POISON_COOLDOWN_MIN_SEC = 240;
var POISON_COOLDOWN_MAX_SEC = 480;
var MAX_POISON_EVENTS = 4;

var EXPLOSION_INITIAL_MIN_SEC = 600;
var EXPLOSION_INITIAL_MAX_SEC = 720;
var EXPLOSION_COOLDOWN_MIN_SEC = 480;
var EXPLOSION_COOLDOWN_MAX_SEC = 600;

var base = Module.findBaseAddress(MODULE_NAME);
var FTransform_Identity = base.add(RVA_FTRANSFORM_IDENTITY);
var GWorld = base.add(RVA_GWORLD);

var ADH_GameState_HandleMatchHasStarted_addr = base.add(RVA_GAME_STATE_HANDLE_MATCH_STARTED);
var ADH_GameState_Tick_addr = base.add(RVA_GAME_STATE_TICK);
var ADH_PlayerController_ShowPreGameInstructions_addr = base.add(RVA_PC_SHOW_PREGAME_INSTRUCTIONS);
var ADH_GameMode_RandomizeThralls_addr = base.add(RVA_GAME_MODE_RANDOMIZE_THRALLS);
var ADH_PlayerState_SetIsThrall_addr = base.add(RVA_PLAYER_STATE_SET_IS_THRALL);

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
var ADH_SpellManager_CanCast = new NativeFunction(
    base.add(RVA_SPELL_MANAGER_CAN_CAST),
    'int8',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_SpellManager_SetEquippedSpells = new NativeFunction(
    base.add(RVA_SPELL_MANAGER_SET_EQUIPPED_SPELLS),
    'pointer',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UDH_GameInstance_GetInstance = new NativeFunction(
    base.add(RVA_GAME_INSTANCE_GET_INSTANCE),
    'pointer',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_SpellManager_SetSpellChargeTier = new NativeFunction(
    base.add(RVA_SPELL_MANAGER_SET_SPELL_CHARGE_TIER),
    'void',
    ['pointer', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FName_GetPlainNameString = new NativeFunction(
    base.add(RVA_FNAME_GET_PLAIN_NAME_STRING),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

// 試合ごとの状態（ADH_GameState::HandleMatchHasStarted ごとにリセット）
var activeWorldKey = null;
var activeGameStateKey = null;
var lastTickGameSec = NaN;
var spellManagers = [];

var castTimer = 0;
var castLevel = 2;
var castedTime = 0;

var poisonTimer = 0;
var poisonCount = 0;
var poisonedPlayerKeys = new Set();

var explosionTimer = 0;
var inRandomizeThralls = false;

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 指定範囲 [minVal, maxVal) の一様乱数を返す。
 * @param {number} minVal - 下限値
 * @param {number} maxVal - 上限値
 * @returns {number} 乱数値
 */
function randomRange(minVal, maxVal) {
    return minVal + Math.random() * (maxVal - minVal);
}

/**
 * 発動スペル Tier（ETotemSpellTiers: 2=Tier1, 3=Tier2）をランダムに選択する。
 * @returns {number} スペル Tier 列挙値
 */
function randomCastTier() {
    return Math.floor(Math.random() * 2) + 2;
}

/**
 * 配列を Fisher-Yates 法でインプレースシャッフルする。
 * @param {Array} items - シャッフル対象配列
 * @returns {Array} シャッフル済み配列
 */
function shuffleInPlace(items) {
    for (var i = items.length - 1; i > 0; i--) {
        var j = Math.floor(Math.random() * (i + 1));
        var tmp = items[i];
        items[i] = items[j];
        items[j] = tmp;
    }
    return items;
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
 * 指定文字数分のバッファを持つ一時 FString を確保する。
 * @param {number} length - 確保する UTF-16 文字数
 * @returns {NativePointer} FString ポインタ
 */
function newFString(length) {
    var fString = Memory.alloc(16 + length * 2);
    fString.writePointer(fString.add(16));
    fString.add(8).writeU32(0);
    fString.add(12).writeU32(length);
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
    var name = dataPtr.readUtf16String();
    return name ? name : '';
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
 * アクターの RootComponent からワールド Transform ポインタを取得する。
 * @param {NativePointer} actor - 対象 AActor ポインタ
 * @returns {NativePointer} ComponentToWorld ポインタ（取得不可時は NULL）
 */
function getActorTransform(actor) {
    if (actor.isNull()) {
        return ptr(0);
    }
    var rootComponent = actor.add(OFF_ACTOR_ROOT_COMPONENT).readPointer();
    if (rootComponent.isNull()) {
        return ptr(0);
    }
    return rootComponent.add(OFF_SCENE_COMPONENT_WORLD_TRANSFORM);
}

/**
 * 2つの FTransform 間のユークリッド距離を計算する。
 * @param {NativePointer} transform1 - 1つ目の FTransform ポインタ
 * @param {NativePointer} transform2 - 2つ目の FTransform ポインタ
 * @returns {number} 2点間の距離
 */
function getDistance(transform1, transform2) {
    if (transform1.isNull() || transform2.isNull()) {
        return 0;
    }
    var translation1 = transform1.add(0x10);
    var translation2 = transform2.add(0x10);
    var x = translation1.readFloat() - translation2.readFloat();
    var y = translation1.add(4).readFloat() - translation2.add(4).readFloat();
    var z = translation1.add(8).readFloat() - translation2.add(8).readFloat();
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
        return 0;
    }
    return Math.sqrt(x * x + y * y + z * z);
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
 * AI 悪霊用の SpellManager アクターを生成し、全呪文と初期チャージ Tier を設定する。
 * @param {NativePointer} owner - オーナー（ADH_GameState）
 * @param {number} spellChargeLevel - 初期チャージレベル
 * @returns {NativePointer} 生成された SpellManager（失敗時は NULL）
 */
function initSpellManager(owner, spellChargeLevel) {
    if (owner.isNull()) {
        return ptr(0);
    }
    var world = UObject_GetWorld(owner);
    if (world.isNull()) {
        return ptr(0);
    }
    var spellManagerClass = getClass(SPELL_MANAGER_CLASS_PATH);
    if (spellManagerClass.isNull()) {
        return ptr(0);
    }
    var spellManager = spawnActor(world, spellManagerClass, FTransform_Identity, owner);
    if (spellManager.isNull()) {
        return ptr(0);
    }
    var gameInstance = UDH_GameInstance_GetInstance(spellManager);
    if (gameInstance.isNull()) {
        return spellManager;
    }
    // TS_Hush (index 4) を含む全5呪文を許可する
    spellManager.add(OFF_SPELLMANAGER_MAX_SPELLS).writeU32(10);
    var thrallSpells = gameInstance.add(OFF_GAMEINSTANCE_THRALL_SPELLS);
    ADH_SpellManager_SetEquippedSpells(spellManager, thrallSpells);
    ADH_SpellManager_SetSpellChargeTier(spellManager, 1 + spellChargeLevel);
    return spellManager;
}

/**
 * 試合開始時に AI 悪霊イベントのタイマー・状態および SpellManager を初期化する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 * @param {NativePointer} world - UWorld ポインタ
 */
function resetMatchState(gameState, world) {
    activeWorldKey = world.toString();
    activeGameStateKey = gameState.toString();
    lastTickGameSec = getWorldTimeSeconds(world);
    spellManagers = [];

    for (var i = 0; i < AI_SPELL_MANAGER_COUNT; i++) {
        var manager = initSpellManager(gameState, 3);
        if (!manager.isNull()) {
            spellManagers.push(manager);
        }
    }

    castTimer = randomRange(CAST_INITIAL_MIN_SEC, CAST_INITIAL_MAX_SEC);
    castLevel = randomCastTier();
    castedTime = 0;

    poisonTimer = randomRange(POISON_INITIAL_MIN_SEC, POISON_INITIAL_MAX_SEC);
    poisonCount = 0;
    poisonedPlayerKeys.clear();

    explosionTimer = randomRange(EXPLOSION_INITIAL_MIN_SEC, EXPLOSION_INITIAL_MAX_SEC);
}

/**
 * 生存中の非傀儡人間キャラクターから条件に一致する候補一覧を収集する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 * @param {function(NativePointer, NativePointer): boolean} [filterFn] - 追加フィルタ関数
 * @returns {Array<{playerState: NativePointer, pawn: NativePointer}>} 候補配列
 */
function collectHumanCandidates(gameState, filterFn) {
    var results = [];
    var playerArray = gameState.add(OFF_GAMESTATE_PLAYER_ARRAY);
    var players = playerArray.readPointer();
    var playerNum = playerArray.add(8).readU32();
    if (players.isNull() || playerNum === 0 || playerNum > MAX_PLAYERS) {
        return results;
    }
    for (var j = 0; j < playerNum; j++) {
        var playerState = players.add(8 * j).readPointer();
        if (playerState.isNull()) {
            continue;
        }
        var isDead = playerState.add(OFF_PLAYERSTATE_IS_DEAD).readU8();
        var isThrall = playerState.add(OFF_PLAYERSTATE_IS_THRALL).readU8();
        if (isDead === 1 || isThrall === 1) {
            continue;
        }
        var pawn = playerState.add(OFF_PLAYERSTATE_PAWN).readPointer();
        if (pawn.isNull()) {
            continue;
        }
        var pawnClass = pawn.add(OFF_UOBJECT_CLASS_PRIVATE).readPointer();
        if (getObjectName(pawnClass) !== HUMAN_CHARACTER_CLASS_NAME) {
            continue;
        }
        if (filterFn && !filterFn(playerState, pawn)) {
            continue;
        }
        results.push({ playerState: playerState, pawn: pawn });
    }
    return results;
}

/**
 * キャラクターが現在中毒状態でないか判定するフィルタ関数。
 * @param {NativePointer} _ps - ADH_PlayerState（未使用）
 * @param {NativePointer} pawn - ADH_HumanCharacter ポインタ
 * @returns {boolean} 非中毒の場合 true
 */
function isNotPoisonedHuman(_ps, pawn) {
    return pawn.add(OFF_HUMAN_POISONED).readU8() === 0;
}

/**
 * キャラクターが艦船外にいるか判定するフィルタ関数。
 * @param {NativePointer} _ps - ADH_PlayerState（未使用）
 * @param {NativePointer} pawn - ADH_HumanCharacter ポインタ
 * @returns {boolean} 船外にいる場合 true
 */
function isOutdoorHuman(_ps, pawn) {
    var shipBase = pawn.add(OFF_HUMAN_SHIP_BASE).readPointer();
    var bInsideShip = pawn.add(OFF_HUMAN_INSIDE_SHIP).readU8();
    return shipBase.isNull() && bInsideShip === 0;
}

/**
 * 未中毒の生存者から1名を公平に抽選し、単体で毒状態を付与する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 * @returns {boolean} 毒付与を実行した場合 true
 */
function tryPoisonOneRandomPlayer(gameState) {
    var allCandidates = collectHumanCandidates(gameState, isNotPoisonedHuman);
    if (allCandidates.length === 0) {
        return false;
    }

    // この試合で未中毒のプレイヤーを優先して公平に抽選する
    var freshCandidates = [];
    for (var i = 0; i < allCandidates.length; i++) {
        var key = allCandidates[i].playerState.toString();
        if (!poisonedPlayerKeys.has(key)) {
            freshCandidates.push(allCandidates[i]);
        }
    }

    var pool = freshCandidates.length > 0 ? freshCandidates : allCandidates;
    shuffleInPlace(pool);

    var chosen = pool[Math.floor(Math.random() * pool.length)];
    chosen.pawn.add(OFF_HUMAN_POISONED).writeU8(1);
    poisonedPlayerKeys.add(chosen.playerState.toString());
    poisonCount += 1;
    return true;
}

/**
 * AI 悪霊イベント（火薬爆発・単体毒付与・チャージ回復・呪文発動）を1フレーム分更新する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 * @param {NativePointer} world - UWorld ポインタ
 * @param {number} deltaSec - 経過時間（秒）
 */
function runGhostTick(gameState, world, deltaSec) {
    var warship = gameState.add(OFF_GAMESTATE_WARSHIP).readPointer();
    if (warship.isNull()) {
        return;
    }
    var boiler = warship.add(OFF_WARSHIP_BOILER).readPointer();
    if (boiler.isNull()) {
        return;
    }

    var warshipPos = getActorTransform(warship);
    var boilerPos = getActorTransform(boiler);

    // 1. 定期的な船体/ボイラー火薬爆発
    explosionTimer -= deltaSec;
    if (explosionTimer <= 0.0) {
        explosionTimer = randomRange(EXPLOSION_COOLDOWN_MIN_SEC, EXPLOSION_COOLDOWN_MAX_SEC);
        var explosionClass = getClass(EXPLOSION_CLASS_PATH);
        if (!explosionClass.isNull()) {
            var spawnPos = Math.random() < 0.5 ? warshipPos : boilerPos;
            if (!spawnPos.isNull()) {
                spawnActor(world, explosionClass, spawnPos, ptr(0));
            }
        }
    }

    // 2. 時間差の単体ランダム毒付与（同時に複数人へ付与しない）
    if (poisonCount < MAX_POISON_EVENTS) {
        poisonTimer -= deltaSec;
        if (poisonTimer <= 0.0) {
            tryPoisonOneRandomPlayer(gameState);
            poisonTimer = randomRange(POISON_COOLDOWN_MIN_SEC, POISON_COOLDOWN_MAX_SEC);
        }
    }

    // 3. AI 悪霊用 SpellManager のチャージ回復
    var effectiveCasts = castedTime > 6 ? 6 : castedTime;
    var chargeGain = deltaSec / (1500.0 - effectiveCasts * 100.0);
    for (var i = 0; i < spellManagers.length; i++) {
        var manager = spellManagers[i];
        if (manager.isNull()) {
            continue;
        }
        var currentCharge = manager.add(OFF_SPELLMANAGER_CHARGE_LEVEL).readFloat();
        if (Number.isFinite(currentCharge)) {
            var nextCharge = currentCharge + chargeGain;
            manager.add(OFF_SPELLMANAGER_CHARGE_LEVEL).writeFloat(nextCharge >= 1.0 ? 1.0 : nextCharge);
        }
    }

    // 4. 船外の孤立プレイヤーおよび全体へ悪霊呪文を発動
    castTimer -= deltaSec;
    if (castTimer <= 0.0) {
        castTimer = randomRange(CAST_COOLDOWN_MIN_SEC, CAST_COOLDOWN_MAX_SEC);
        var outdoorCandidates = collectHumanCandidates(gameState, isOutdoorHuman);

        var maxDist = 0;
        var farthestTarget = ptr(0);
        if (!warshipPos.isNull()) {
            for (var j = 0; j < outdoorCandidates.length; j++) {
                var pos = getActorTransform(outdoorCandidates[j].pawn);
                var dist = getDistance(warshipPos, pos);
                if (dist >= maxDist && dist >= OUTDOOR_TARGET_MIN_DISTANCE) {
                    maxDist = dist;
                    farthestTarget = outdoorCandidates[j].pawn;
                }
            }
        }

        for (var k = 0; k < spellManagers.length; k++) {
            var spellManager = spellManagers[k];
            if (spellManager.isNull()) {
                continue;
            }

            if (!farthestTarget.isNull()) {
                var cannibalSpell = getClass(CANNIBAL_SPELL_CLASS_PATH);
                if (!cannibalSpell.isNull() && ADH_SpellManager_CanCast(spellManager, cannibalSpell) === 1) {
                    castedTime += 1;
                    ADH_SpellManager_SetSpellChargeTier(spellManager, castLevel);
                    ADH_SpellManager_CastSpell(spellManager, cannibalSpell, farthestTarget);
                    castLevel = randomCastTier();
                    break;
                }
            }

            if (Math.random() > 0.2) {
                var whiteoutSpell = getClass(WHITEOUT_SPELL_CLASS_PATH);
                if (!whiteoutSpell.isNull() && ADH_SpellManager_CanCast(spellManager, whiteoutSpell) === 1) {
                    castedTime += 1;
                    ADH_SpellManager_SetSpellChargeTier(spellManager, castLevel);
                    ADH_SpellManager_CastSpell(spellManager, whiteoutSpell, farthestTarget);
                    castLevel = randomCastTier();
                    break;
                }
            } else {
                var hushSpell = getClass(HUSH_SPELL_CLASS_PATH);
                if (!hushSpell.isNull() && ADH_SpellManager_CanCast(spellManager, hushSpell) === 1) {
                    castedTime += 1;
                    ADH_SpellManager_SetSpellChargeTier(spellManager, castLevel);
                    ADH_SpellManager_CastSpell(spellManager, hushSpell, farthestTarget);
                    castLevel = randomCastTier();
                    break;
                }
            }
        }
    }
}

/**
 * 試合開始処理の ADH_GameState ポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
 */
function onMatchHasStartedEnter(args) {
    try {
        this.gameState = args[0];
    } catch (e) {}
}

/**
 * 試合開始処理完了後にサーバー権限を確認してミステリーモードの状態を初期化する。
 */
function onMatchHasStartedLeave() {
    try {
        var gameState = this.gameState;
        var world = GWorld.readPointer();
        if (!gameState || gameState.isNull() || world.isNull()) {
            activeWorldKey = null;
            activeGameStateKey = null;
            return;
        }
        if (gameState.add(OFF_ACTOR_ROLE).readU8() !== ROLE_AUTHORITY) {
            return;
        }
        resetMatchState(gameState, world);
    } catch (e) {}
}

/**
 * GameState の Tick 上で AI 悪霊イベントを安全に更新する。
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
            spellManagers = [];
            return;
        }
        if (
            gameState.add(OFF_GAMESTATE_SHIP_ARRIVED).readU8() !== 0 ||
            gameState.add(OFF_GAMESTATE_WINNING_TEAM).readU8() !== 0
        ) {
            activeWorldKey = null;
            activeGameStateKey = null;
            spellManagers = [];
            return;
        }

        var nowGameSec = getWorldTimeSeconds(world);
        if (!Number.isFinite(nowGameSec)) {
            return;
        }
        if (!Number.isFinite(lastTickGameSec)) {
            lastTickGameSec = nowGameSec;
            return;
        }
        var deltaSec = nowGameSec - lastTickGameSec;
        lastTickGameSec = nowGameSec;
        if (!Number.isFinite(deltaSec) || deltaSec <= 0) {
            return;
        }
        if (deltaSec > 1.0) {
            deltaSec = 1.0;
        }

        runGhostTick(gameState, world, deltaSec);
    } catch (e) {}
}

/**
 * 試合前案内の傀儡人数表示を常に 2 人へ差し替える。
 * @param {InvocationArguments} args - 関数引数（args[1]: 表示傀儡人数）
 */
function onShowPreGameInstructionsEnter(args) {
    try {
        args[1] = ptr(PRE_GAME_DISPLAY_THRALL_COUNT);
    } catch (e) {}
}

/**
 * 傀儡抽選処理の開始フラグを立てる。
 */
function onRandomizeThrallsEnter() {
    try {
        inRandomizeThralls = true;
    } catch (e) {}
}

/**
 * 傀儡抽選処理の終了フラグを降ろす。
 */
function onRandomizeThrallsLeave() {
    try {
        inRandomizeThralls = false;
    } catch (e) {}
}

/**
 * 傀儡抽選中のみ SetIsThrall の引数を 0 へ差し替え、実傀儡の割り当てを防止する。
 * @param {InvocationArguments} args - 関数引数（args[1]: bIsThrall）
 */
function onSetIsThrallEnter(args) {
    try {
        if (inRandomizeThralls) {
            args[1] = ptr(0);
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_GameState_HandleMatchHasStarted_addr, {
    onEnter: onMatchHasStartedEnter,
    onLeave: onMatchHasStartedLeave,
});

Interceptor.attach(ADH_GameState_Tick_addr, {
    onEnter: onGameStateTickEnter,
});

Interceptor.attach(ADH_PlayerController_ShowPreGameInstructions_addr, {
    onEnter: onShowPreGameInstructionsEnter,
});

Interceptor.attach(ADH_GameMode_RandomizeThralls_addr, {
    onEnter: onRandomizeThrallsEnter,
    onLeave: onRandomizeThrallsLeave,
});

Interceptor.attach(ADH_PlayerState_SetIsThrall_addr, {
    onEnter: onSetIsThrallEnter,
});
