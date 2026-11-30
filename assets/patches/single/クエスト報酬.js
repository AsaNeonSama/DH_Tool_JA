/**
 * クエスト報酬
 * 試合開始後にクエスト未所持プレイヤーへ自動配布し、クエスト完了時にランダム報酬アイテムを付与する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

var QUEST_GIVE_DELAY_SECONDS = 2.0;
var PENDING_REWARD_RETRY_INTERVAL_SEC = 1.0;
var MAX_PLAYERS = 64;
var DROP_HEIGHT_OFFSET_Z = 45.0;

// クエスト完了時のランダム報酬プール（1つをランダム配布）
var REWARD_POOL = [
    { name: '拳銃', path: '/Game/Blueprints/Inventory/Flintlock/BP_Flintlock_Inventory.BP_Flintlock_Inventory_C' },
    { name: '拳銃パーツ', path: '/Game/Blueprints/Inventory/Flint/BP_GunParts_Inventory.BP_GunParts_Inventory_C' },
    { name: 'サーベル', path: '/Game/Blueprints/Inventory/Sword/BP_Sword_Inventory.BP_Sword_Inventory_C' },
    { name: '砥石', path: '/Game/Blueprints/Inventory/Metals/BP_Whetstone_Inventory.BP_Whetstone_Inventory_C' },
    { name: '注射器', path: '/Game/Blueprints/Inventory/Syringe/BP_Syringe_Inventory.BP_Syringe_Inventory_C' },
    { name: 'シチュー', path: '/Game/Blueprints/Inventory/Meat/BP_Stew_Inventory.BP_Stew_Inventory_C' },
    { name: '骨の鍵', path: '/Game/Blueprints/Inventory/LockPick/BP_SkeletonKey_Inventory.BP_SkeletonKey_Inventory_C' },
];

var RVA_GWORLD = 0x46ED420;
var RVA_GAME_STATE_HANDLE_MATCH_STARTED = 0xD99080;
var RVA_GAME_STATE_TICK = 0xDAD420;
var RVA_QUEST_STATE_ON_COMPLETED_CHANGED = 0xE42EF0;
var RVA_GAME_STATE_GIVE_QUEST = 0xD973E0;
var RVA_CHARACTER_IS_ALIVE = 0xD5C850;
var RVA_INVENTORY_MANAGER_ADD_INVENTORY = 0xDBC040;
var RVA_PLAYER_CONTROLLER_RECEIVE_THRALL_MESSAGE = 0xEE7810;
var RVA_UWORLD_SPAWN_ACTOR = 0x2624510;
var RVA_ACTOR_SPAWN_PARAMS_CTOR = 0x29584A0;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_LOAD_OBJECT = 0x137B290;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
// FString&& ムーブ版 (0x10963B0) による RPC UAF 文字化け防止のため、const FString& 版 (0x10964E0) で FMemory へコピーする
var RVA_FTEXT_FROM_STRING = 0x10964E0;
var RVA_FTEXT_DTOR = 0x75CB30;

var OFF_ACTOR_OWNER = 0xE0;
var OFF_UCLASS_CDO = 0x118;
var OFF_ACTOR_ROOT_COMPONENT = 0x130;
var OFF_SCENE_COMP_WORLD_LOC_X = 0x1D0;
var OFF_SCENE_COMP_WORLD_LOC_Y = 0x1D4;
var OFF_SCENE_COMP_WORLD_LOC_Z = 0x1D8;
var OFF_QUEST_STATE_COMPLETED = 0x228;
var OFF_QUEST_STATE_PLAYER_STATE = 0x238;
var OFF_GAMESTATE_PLAYER_ARRAY = 0x238;
var OFF_CONTROLLER_PAWN = 0x250;
var OFF_PLAYER_STATE_PAWN = 0x280;
var OFF_INVENTORY_PICKUP_CLASS = 0x2A8;
var OFF_PLAYER_STATE_QUEST = 0x478;
var OFF_PLAYER_STATE_DISCONNECTED = 0x571;
var OFF_WORLD_TIME_SECONDS = 0x598; // UWorld::TimeSeconds (slomo に追従)
var OFF_HUMAN_INVENTORY_COMPONENT = 0x808;
var OFF_SPAWN_PARAMS_COLLISION_METHOD = 0x28;
var SIZEOF_SPAWN_PARAMS = 0x40;
var SPAWN_COLLISION_ALWAYS_SPAWN = 1;

var base = Module.findBaseAddress(MODULE_NAME);
var GWorld = base.add(RVA_GWORLD);
var ADH_GameState_HandleMatchHasStarted_addr = base.add(RVA_GAME_STATE_HANDLE_MATCH_STARTED);
var ADH_GameState_Tick_addr = base.add(RVA_GAME_STATE_TICK);
var ADH_QuestState_OnCompletedChanged_addr = base.add(RVA_QUEST_STATE_ON_COMPLETED_CHANGED);

var ADH_GameState_GiveQuest = new NativeFunction(
    base.add(RVA_GAME_STATE_GIVE_QUEST),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_Character_IsAlive = new NativeFunction(
    base.add(RVA_CHARACTER_IS_ALIVE),
    'int8',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UDH_InventoryManager_AddInventory = new NativeFunction(
    base.add(RVA_INVENTORY_MANAGER_ADD_INVENTORY),
    'void',
    ['pointer', 'pointer', 'pointer', 'pointer', 'pointer', 'int8', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_PlayerController_ReceiveThrallMessage = new NativeFunction(
    base.add(RVA_PLAYER_CONTROLLER_RECEIVE_THRALL_MESSAGE),
    'void',
    ['pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UWorld_SpawnActor = new NativeFunction(
    base.add(RVA_UWORLD_SPAWN_ACTOR),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FActorSpawnParameters_FActorSpawnParameters = new NativeFunction(
    base.add(RVA_ACTOR_SPAWN_PARAMS_CTOR),
    'void',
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
var FText_FromString = new NativeFunction(
    base.add(RVA_FTEXT_FROM_STRING),
    'pointer',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FText_Dtor = new NativeFunction(
    base.add(RVA_FTEXT_DTOR),
    'void',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

var matchStartedWorldKey = null;
var matchStartedAtSec = -1.0;
var questAssignedWorldKey = null;
var rewardedQuestStates = new Set();
var pendingDeadRewards = [];
var lastPendingRetryAtSec = -1.0;

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * エラー時の診断情報をログファイルへ追記する。
 * @param {string} info - 出力メッセージ
 */
function logInfo(info) {
    try {
        var f = new File('output.log', 'a');
        f.write('[Patches] ' + info + '\n');
        f.close();
    } catch (e) {}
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
    if (clazz.isNull()) {
        clazz = loadObjectByName(className, staticClass);
    }
    return clazz;
}

/**
 * 指定文字数分のバッファを持つ一時 FString を確保する。
 * @param {number} length - 確保文字数目安
 * @returns {NativePointer} FString ポインタ
 */
function newFString(length) {
    var fString = Memory.alloc(16 + length * 3);
    fString.writePointer(fString.add(16));
    fString.add(8).writeU32(0);
    fString.add(12).writeU32(length);
    return fString;
}

/**
 * FString バッファへ UTF-16 文字列と長さを書き込む。
 * @param {NativePointer} fString - FString ポインタ
 * @param {string} data - 書き込む文字列
 */
function writeFString(fString, data) {
    fString.add(8).writeU32(data.length + 1);
    fString.readPointer().writeUtf16String(data);
}

/**
 * const FString& 経由で FMemory へディープコピーした安全な FText を生成する。
 * @param {string} text - 表示文字列
 * @returns {NativePointer} FText バッファポインタ（使用後に FText_Dtor で破棄必須）
 */
function newFText(text) {
    var fTextBuffer = Memory.alloc(24);
    var fStringBuffer = newFString(text.length + 3);
    writeFString(fStringBuffer, text);
    FText_FromString(fTextBuffer, fStringBuffer);
    return fTextBuffer;
}

/**
 * 対象プレイヤーへ画面通知メッセージを RPC 送信する。
 * @param {NativePointer} playerState - 送信先 ADH_PlayerState ポインタ
 * @param {string} message - 通知メッセージ
 */
function sendPlayerNotice(playerState, message) {
    if (playerState.isNull()) {
        return;
    }
    var playerController = playerState.add(OFF_ACTOR_OWNER).readPointer();
    if (playerController.isNull()) {
        return;
    }
    try {
        var fTextMessage = newFText(message);
        try {
            ADH_PlayerController_ReceiveThrallMessage(playerController, fTextMessage, ptr(0));
        } finally {
            FText_Dtor(fTextMessage);
        }
    } catch (e) {}
}

/**
 * FItemState 構造体を既定値（耐久 1.0・残数 1）で初期化する。
 * @param {NativePointer} state - FItemState ポインタ
 * @param {number} upgraded - 研磨済みフラグ (0/1)
 * @param {number} tainted - 毒混入フラグ (0/1)
 */
function initItemState(state, upgraded, tainted) {
    state.writeU32(0xFFFFFFFF);
    state.add(0x4).writeU8(1);
    state.add(0x8).writeFloat(1.0);
    state.add(0xC).writeU8(0);
    state.add(0xD).writeU8(upgraded);
    state.add(0xE).writeU8(tainted);
    state.add(0x10).writePointer(ptr(0));
    state.add(0x18).writePointer(ptr(0));
    state.add(0x20).writePointer(ptr(0));
    state.add(0x28).writePointer(ptr(0));
    state.add(0x30).writePointer(ptr(0));
}

/**
 * 16 バイト整列された一時メモリブロックを確保する。
 * @param {number} size - 必要バイト数
 * @returns {{raw: NativePointer, ptr: NativePointer}} 元バッファ参照と整列済みポインタ
 */
function allocAligned16(size) {
    var raw = Memory.alloc(size + 16);
    var rem = raw.toUInt32() & 0xF;
    var aligned = rem === 0 ? raw : raw.add(16 - rem);
    return { raw: raw, ptr: aligned };
}

/**
 * 指定ワールド座標を持つ 16 バイト整列済み FTransform を構築する。
 * @param {number} x - X 座標
 * @param {number} y - Y 座標
 * @param {number} z - Z 座標
 * @returns {{raw: NativePointer, ptr: NativePointer}} バッファ参照と FTransform ポインタ
 */
function makeTransform(x, y, z) {
    var block = allocAligned16(0x30);
    var t = block.ptr;
    // 回転クォータニオン（単位元: 0, 0, 0, 1）
    t.add(0x00).writeFloat(0.0);
    t.add(0x04).writeFloat(0.0);
    t.add(0x08).writeFloat(0.0);
    t.add(0x0C).writeFloat(1.0);
    // 位置 (x, y, z)
    t.add(0x10).writeFloat(x);
    t.add(0x14).writeFloat(y);
    t.add(0x18).writeFloat(z);
    t.add(0x1C).writeFloat(0.0);
    // スケール (1, 1, 1)
    t.add(0x20).writeFloat(1.0);
    t.add(0x24).writeFloat(1.0);
    t.add(0x28).writeFloat(1.0);
    t.add(0x2C).writeFloat(0.0);
    return block;
}

/**
 * PlayerState から操作中の Pawn ポインタを解決する。
 * @param {NativePointer} playerState - ADH_PlayerState ポインタ
 * @returns {NativePointer} APawn ポインタ（未所持時は NULL）
 */
function resolvePlayerPawn(playerState) {
    if (playerState.isNull()) {
        return ptr(0);
    }
    var pawn = playerState.add(OFF_PLAYER_STATE_PAWN).readPointer();
    if (!pawn.isNull()) {
        return pawn;
    }
    var playerController = playerState.add(OFF_ACTOR_OWNER).readPointer();
    if (!playerController.isNull()) {
        pawn = playerController.add(OFF_CONTROLLER_PAWN).readPointer();
        if (!pawn.isNull()) {
            return pawn;
        }
    }
    return ptr(0);
}

/**
 * インベントリ満杯時のフォールバックとして、プレイヤーの足元に報酬ピックアップをスポーンする。
 * @param {NativePointer} pawn - 対象 APawn ポインタ
 * @param {NativePointer} itemClass - 報酬インベントリの UClass ポインタ
 * @returns {boolean} スポーン成功時 true
 */
function spawnRewardPickupAtPawn(pawn, itemClass) {
    var world = GWorld.readPointer();
    if (world.isNull() || pawn.isNull() || itemClass.isNull()) {
        return false;
    }
    var defaultObject = itemClass.add(OFF_UCLASS_CDO).readPointer();
    if (defaultObject.isNull()) {
        return false;
    }
    var pickupClass = defaultObject.add(OFF_INVENTORY_PICKUP_CLASS).readPointer();
    if (pickupClass.isNull()) {
        return false;
    }
    var rootComponent = pawn.add(OFF_ACTOR_ROOT_COMPONENT).readPointer();
    if (rootComponent.isNull()) {
        return false;
    }
    // USceneComponent::ComponentToWorld.Translation（船上でも有効なワールド座標 XYZ）
    var x = rootComponent.add(OFF_SCENE_COMP_WORLD_LOC_X).readFloat();
    var y = rootComponent.add(OFF_SCENE_COMP_WORLD_LOC_Y).readFloat();
    var z = rootComponent.add(OFF_SCENE_COMP_WORLD_LOC_Z).readFloat() + DROP_HEIGHT_OFFSET_Z;
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
        return false;
    }

    var transformBlock = makeTransform(x, y, z);
    var spawnParams = Memory.alloc(SIZEOF_SPAWN_PARAMS);
    FActorSpawnParameters_FActorSpawnParameters(spawnParams);
    // 衝突を無視して常にスポーンさせる (AlwaysSpawn)
    spawnParams.add(OFF_SPAWN_PARAMS_COLLISION_METHOD).writeU8(SPAWN_COLLISION_ALWAYS_SPAWN);

    var spawned = UWorld_SpawnActor(world, pickupClass, transformBlock.ptr, spawnParams);
    return !spawned.isNull();
}

/**
 * 報酬プールからランダムに1件の報酬定義を抽選する。
 * @returns {{name: string, path: string}} 選択された報酬定義
 */
function pickRandomReward() {
    var idx = Math.floor(Math.random() * REWARD_POOL.length);
    if (idx < 0 || idx >= REWARD_POOL.length) {
        idx = 0;
    }
    return REWARD_POOL[idx];
}

/**
 * 対象プレイヤーへクエスト完了報酬を付与する（死亡中は保留、満杯時は足元ドロップ）。
 * @param {NativePointer} playerState - 対象 ADH_PlayerState ポインタ
 * @param {{name: string, path: string}} reward - 報酬定義
 * @returns {'inventory'|'dropped'|'defer'|'failed'} 配布結果ステータス
 */
function tryGrantReward(playerState, reward) {
    if (playerState.isNull()) {
        return 'failed';
    }
    var pawn = resolvePlayerPawn(playerState);
    if (pawn.isNull() || ADH_Character_IsAlive(pawn) === 0) {
        return 'defer';
    }
    var inventoryComponent = pawn.add(OFF_HUMAN_INVENTORY_COMPONENT).readPointer();
    if (inventoryComponent.isNull()) {
        return 'defer';
    }
    var itemClass = getClass(reward.path);
    if (itemClass.isNull()) {
        logInfo('[クエスト報酬] 報酬クラスのロードに失敗: ' + reward.path);
        return 'failed';
    }

    var outBuffer = Memory.alloc(8);
    outBuffer.writeU32(0);                  // 追加個数
    outBuffer.add(4).writeU32(0xFFFFFFFF);  // スロット番号

    var itemArray = Memory.alloc(16 + 56);
    itemArray.writePointer(itemArray.add(16));
    itemArray.add(8).writeU32(1);
    itemArray.add(12).writeU32(1);
    initItemState(itemArray.readPointer(), 0, 0);

    UDH_InventoryManager_AddInventory(
        inventoryComponent,
        itemClass,
        itemArray,
        outBuffer,
        outBuffer.add(4),
        0,
        ptr(0)
    );

    var numItemsAdded = outBuffer.readU32();
    if (numItemsAdded > 0) {
        sendPlayerNotice(playerState, 'クエスト完了報酬: ' + reward.name + ' を獲得しました！');
        return 'inventory';
    }

    // インベントリ満杯時は足元にドロップして報酬消失を防止する
    if (spawnRewardPickupAtPawn(pawn, itemClass)) {
        sendPlayerNotice(playerState, 'クエスト完了報酬: ' + reward.name + ' を足元にドロップしました！');
        return 'dropped';
    }

    return 'failed';
}

/**
 * 接続中かつクエスト未付与の全プレイヤーへクエストを自動配布する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 */
function assignQuestsToMissingPlayers(gameState) {
    if (gameState.isNull()) {
        return;
    }
    var playerArray = gameState.add(OFF_GAMESTATE_PLAYER_ARRAY);
    var players = playerArray.readPointer();
    var playerNum = playerArray.add(8).readU32();
    if (players.isNull() || playerNum === 0 || playerNum > MAX_PLAYERS) {
        return;
    }
    for (var i = 0; i < playerNum; i++) {
        var playerState = players.add(8 * i).readPointer();
        if (playerState.isNull()) {
            continue;
        }
        var bIsDisconnected = playerState.add(OFF_PLAYER_STATE_DISCONNECTED).readU8();
        if (bIsDisconnected !== 0) {
            continue;
        }
        var existingQuest = playerState.add(OFF_PLAYER_STATE_QUEST).readPointer();
        if (existingQuest.isNull()) {
            try {
                ADH_GameState_GiveQuest(gameState, playerState);
            } catch (e) {}
        }
    }
}

/**
 * GameState の PlayerArray に現在在籍している全 PlayerState キーの集合を構築する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 * @returns {Set<string>} 在籍 PlayerState のポインタ文字列表現集合
 */
function collectLivePlayerStateKeys(gameState) {
    var keys = new Set();
    if (gameState.isNull()) {
        return keys;
    }
    var playerArray = gameState.add(OFF_GAMESTATE_PLAYER_ARRAY);
    var players = playerArray.readPointer();
    var playerNum = playerArray.add(8).readU32();
    if (players.isNull() || playerNum === 0 || playerNum > MAX_PLAYERS) {
        return keys;
    }
    for (var i = 0; i < playerNum; i++) {
        var playerState = players.add(8 * i).readPointer();
        if (!playerState.isNull()) {
            keys.add(playerState.toString());
        }
    }
    return keys;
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
 * 試合開始時にクエスト配布および報酬管理状態をリセットする。
 */
function onMatchHasStartedEnter() {
    try {
        var world = GWorld.readPointer();
        var nowSec = !world.isNull() ? getWorldTimeSeconds(world) : NaN;
        if (!world.isNull() && Number.isFinite(nowSec)) {
            matchStartedWorldKey = world.toString();
            matchStartedAtSec = nowSec;
        } else {
            matchStartedWorldKey = null;
            matchStartedAtSec = -1.0;
        }
        questAssignedWorldKey = null;
        rewardedQuestStates.clear();
        pendingDeadRewards = [];
        lastPendingRetryAtSec = -1.0;
    } catch (e) {}
}

/**
 * GameState の Tick ごとにクエスト未所持者への配布および死亡時保留報酬の再配布を処理する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
 */
function onGameStateTickEnter(args) {
    try {
        var gameState = args[0];
        if (gameState.isNull()) {
            return;
        }
        var world = GWorld.readPointer();
        if (world.isNull()) {
            return;
        }
        var nowSec = getWorldTimeSeconds(world);
        if (!Number.isFinite(nowSec)) {
            return;
        }
        var worldKey = world.toString();

        // マッチ開始後2秒時点でクエスト未付与のプレイヤーに自動配布する
        // （骨の短剣モードの初期装備で既に付与済みならスキップ）
        if (
            matchStartedWorldKey === worldKey &&
            matchStartedAtSec >= 0.0 &&
            nowSec - matchStartedAtSec >= QUEST_GIVE_DELAY_SECONDS
        ) {
            if (questAssignedWorldKey !== worldKey) {
                questAssignedWorldKey = worldKey;
                assignQuestsToMissingPlayers(gameState);
            }
        }

        // 死亡中にクエスト完了したプレイヤーが復活したら報酬を再配布する
        if (
            pendingDeadRewards.length > 0 &&
            (lastPendingRetryAtSec < 0.0 || nowSec - lastPendingRetryAtSec >= PENDING_REWARD_RETRY_INTERVAL_SEC)
        ) {
            lastPendingRetryAtSec = nowSec;
            var livePlayerKeys = collectLivePlayerStateKeys(gameState);
            var remaining = [];
            for (var i = 0; i < pendingDeadRewards.length; i++) {
                var item = pendingDeadRewards[i];
                if (!livePlayerKeys.has(item.playerStateKey)) {
                    continue;
                }
                var status = tryGrantReward(item.playerState, item.reward);
                if (status === 'defer') {
                    remaining.push(item);
                }
            }
            pendingDeadRewards = remaining;
        }
    } catch (e) {}
}

/**
 * クエスト完了状態への遷移を検知し、ランダム報酬の付与または復活時保留を登録する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_QuestState）
 */
function onQuestCompletedChangedEnter(args) {
    try {
        var questState = args[0];
        if (questState.isNull()) {
            return;
        }
        var bCompleted = questState.add(OFF_QUEST_STATE_COMPLETED).readU8();
        if (bCompleted === 0) {
            return;
        }
        var questKey = questState.toString();
        if (rewardedQuestStates.has(questKey)) {
            return;
        }
        var playerState = questState.add(OFF_QUEST_STATE_PLAYER_STATE).readPointer();
        if (playerState.isNull()) {
            return;
        }
        rewardedQuestStates.add(questKey);

        var reward = pickRandomReward();
        var status = tryGrantReward(playerState, reward);
        if (status === 'defer') {
            pendingDeadRewards.push({
                playerState: playerState,
                playerStateKey: playerState.toString(),
                reward: reward,
            });
            sendPlayerNotice(playerState, 'クエスト完了！復活時に報酬 (' + reward.name + ') が配布されます');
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

Interceptor.attach(ADH_QuestState_OnCompletedChanged_addr, {
    onEnter: onQuestCompletedChangedEnter,
});
