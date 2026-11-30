/**
 * 狂人モード
 * 狂人・先導役・傀儡親子ロールの自動割り当て、所持枠調整、役職通知、
 * および傀儡の親の死亡回数に応じた傀儡の子の呪文段階解放を制御する。
 */

// ============================================================================
// 1. 定数・設定・アドレス・オフセット・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var JS_NAME = 'madmate.js';
var LOG_OUTPUT = false; // ログ出力の有効/無効
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

// 機能トグル設定
var RANDOM_ROLE_ON = false;
var MAD_ON = true;
var LEADER_ON = true;
var THRALL_PARENT_ON = true;
var THRALL_CHILD_ON = true;

/*
 * SPELL_SELECTION の添字対応:
 * 0: 傀儡召喚
 * 1: ホワイトアウト
 * 2: ドッペルゲンガー
 * 3: 幽霊歩き
 * 4: 沈黙
 */
var SPELL_SELECTION = [
    [0, 4, 3, 1, 2],
];
var MAX_SPELLS_CONFIGURED = computeMaxSpellsConfigured(SPELL_SELECTION);

var DEFAULT_RANDOM_ROLES = [1, 2, 3, 4, 5, 6, 7, 8];
var MAX_PLAYERS = 64;
var INITIAL_SPELL_CHARGE_BONUS = 0.05;
var BLOCKED_SPELL_HEALTH_BOOST = 8.0;
var REPEATED_MESSAGE_INTERVAL_SEC = 10.0;
var REPEATED_MESSAGE_MAX_COUNT = 5;

var ROLE_JAPANESE_NAMES = {
    Captain: '船長',
    Engineer: '技師',
    Hunter: '猟師',
    Cook: '料理人',
    Navigator: '航海士',
    Chaplain: '牧師',
    Marine: '海兵',
    Doctor: '医師',
};

var TOTEM_SPELL_PATHS = {
    spiritWalk: '/Game/Blueprints/Game/Totems/TS_SpiritWalk.TS_SpiritWalk_C',
    whiteout: '/Game/Blueprints/Game/Totems/TS_Whiteout.TS_Whiteout_C',
    hush: '/Game/Blueprints/Game/Totems/TS_Hush.TS_Hush_C',
    doppelganger: '/Game/Blueprints/Game/Totems/TS_Doppelganger.TS_Doppelganger_C',
    cannibalAttack: '/Game/Blueprints/Game/Totems/TS_CannibalAttack.TS_CannibalAttack_C',
};

var STORAGE_LIMIT_MAD = 8;
var STORAGE_LIMIT_LEADER = 10;
var STORAGE_LIMIT_THRALL = 8;

// フック対象・ネイティブ関数 RVA
var RVA_GWORLD = 0x46ED420;
var RVA_PLAYER_STATE_SET_PLAYER_ROLE = 0xE4F390;
var RVA_PLAYER_STATE_SET_IS_DEAD = 0xE4E700;
var RVA_HUMAN_CHARACTER_ADD_STARTING_INVENTORY = 0xD46F10;
var RVA_GAME_STATE_TICK = 0xDAD420;
var RVA_GAME_STATE_HANDLE_MATCH_STARTED = 0xD99080;
var RVA_SPELL_MANAGER_INIT = 0xE58AC0;
var RVA_SPELL_MANAGER_SET_EQUIPPED_SPELLS = 0xE81F00;
var RVA_SPELL_MANAGER_CAST_SPELL = 0xE634F0;

var RVA_PLAYER_ROLE_DATA_FIND_BY_TYPE = 0xE33300;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_GAME_INSTANCE_GET_INSTANCE = 0xD93240;
var RVA_INVENTORY_MANAGER_SET_STORAGE_LIMIT = 0xDE3DA0;
var RVA_PLAYER_STATE_GET_OWNING_CONTROLLER = 0xE39820;
// FNamePool 汚染・FString&& ムーブ由来の UAF (0x10963B0)・リーク防止のため、
// const FString& 版 (0x10964E0) と FText::~FText (0x75CB30) を使用する
var RVA_FTEXT_FROM_STRING = 0x10964E0;
var RVA_FTEXT_DTOR = 0x75CB30;
var RVA_PC_RECEIVE_THRALL_MESSAGE = 0xEE7810;

// 検証済み UE4 構造体オフセット
var OFF_ROLE_DATA_NAME = 0x48;
var OFF_ACTOR_OWNER = 0xE0;
var OFF_WORLD_GAME_MODE = 0x118;
var OFF_SPELL_MANAGER_MAX_SPELLS = 0x228;
var OFF_GAMESTATE_PLAYER_ARRAY = 0x238;
var OFF_PAWN_PLAYER_STATE = 0x240;
var OFF_GAME_MODE_GAME_STATE = 0x280;
var OFF_PLAYER_STATE_PAWN = 0x280;
var OFF_SPELL_MANAGER_CHARGE = 0x284;
var OFF_GAMESTATE_BLIZZARD_STARTED = 0x359;
var OFF_GAMEINSTANCE_THRALL_SPELLS = 0x440;
var OFF_PLAYER_STATE_SPELL_MANAGER = 0x488;
var OFF_PLAYER_STATE_IS_DEAD = 0x570;
var OFF_PLAYER_STATE_IS_DISCONNECTED = 0x571;
var OFF_PLAYER_STATE_IS_THRALL = 0x572;
var OFF_PC_CONTROLLED_HUMAN = 0x588;
var OFF_PLAYER_STATE_SELECTED_ROLE = 0x590;
var OFF_WORLD_TIME_SECONDS = 0x598; // UWorld::TimeSeconds (slomo に追従)
var OFF_HUMAN_INVENTORY_COMPONENT = 0x808;
var OFF_HUMAN_HEALTH_BOOST_REMAINING = 0xFFC;

var base = Module.findBaseAddress(MODULE_NAME);
var GWorld = base.add(RVA_GWORLD);

var ADH_PlayerState_SetPlayerRole_addr = base.add(RVA_PLAYER_STATE_SET_PLAYER_ROLE);
var ADH_PlayerState_SetIsDead_addr = base.add(RVA_PLAYER_STATE_SET_IS_DEAD);
var ADH_HumanCharacter_AddStartingInventory_addr = base.add(RVA_HUMAN_CHARACTER_ADD_STARTING_INVENTORY);
var ADH_GameState_Tick_addr = base.add(RVA_GAME_STATE_TICK);
var ADH_GameState_HandleMatchHasStarted_addr = base.add(RVA_GAME_STATE_HANDLE_MATCH_STARTED);
var SpellManagerInit_addr = base.add(RVA_SPELL_MANAGER_INIT);
var ADH_SpellManager_SetEquippedSpells_addr = base.add(RVA_SPELL_MANAGER_SET_EQUIPPED_SPELLS);
var ADH_SpellManager_CastSpell_addr = base.add(RVA_SPELL_MANAGER_CAST_SPELL);

var UDH_PlayerRoleData_FindByType = new NativeFunction(
    base.add(RVA_PLAYER_ROLE_DATA_FIND_BY_TYPE),
    'pointer',
    ['char', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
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
var UDH_GameInstance_GetInstance = new NativeFunction(
    base.add(RVA_GAME_INSTANCE_GET_INSTANCE),
    'pointer',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UDH_InventoryManager_SetStorageLimit = new NativeFunction(
    base.add(RVA_INVENTORY_MANAGER_SET_STORAGE_LIMIT),
    'void',
    ['pointer', 'int32'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_PlayerState_GetOwningController = new NativeFunction(
    base.add(RVA_PLAYER_STATE_GET_OWNING_CONTROLLER),
    'pointer',
    ['pointer'],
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
var ADH_PlayerController_ReceiveThrallMessage = new NativeFunction(
    base.add(RVA_PC_RECEIVE_THRALL_MESSAGE),
    'void',
    ['pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

// 傀儡用スペルリスト構築バッファ
var spellListBuffer = Memory.alloc(0x100);

// 試合ごとの可変状態（GWorld 切替時に自動リセット）
var activeWorldKey = null;
var availableRandomRoles = DEFAULT_RANDOM_ROLES.slice();
var rolesAssigned = false;
var blizzardAnnounced = false;
var parentDeathCount = 0;
var parentDeath1Announced = false;
var parentDeath2Announced = false;

var thrallParentKey = '';
var thrallChildKey = '';
var madmateKey = '';
var leaderKey = '';
var madmateRoleName = '';
var leaderRoleName = '';
var thrallRoleNames = [];

var notifiedPlayerKeys = new Set();
var appliedStorageKeys = new Set();
var scheduledMessageJobs = [];
var spellPresetIndex = 0;

var spellClassesInitialized = false;
var WhiteoutClass = ptr(0);
var HushClass = ptr(0);
var DoppelgangerClass = ptr(0);
var CannibalAttackClass = ptr(0);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * スペルプリセット配列から最大装備呪文数を算出する。
 * @param {number[][]} selections - スペル添字プリセット一覧
 * @returns {number} 最大呪文数
 */
function computeMaxSpellsConfigured(selections) {
    var maxCount = 0;
    for (var i = 0; i < selections.length; i++) {
        if (selections[i].length > maxCount) {
            maxCount = selections[i].length;
        }
    }
    return maxCount;
}

/**
 * デバッグログ出力が有効な場合のみファイルへ追記する。
 * @param {string} info - 出力メッセージ
 */
function logInfo(info) {
    if (!LOG_OUTPUT) {
        return;
    }
    try {
        var f = new File('output.log', 'a');
        f.write('[Patches:' + JS_NAME + '] ' + info + '\n');
        f.close();
    } catch (e) {}
}

/**
 * 保留中の定期通知ジョブをすべて破棄する。
 */
function clearAllMessageTimers() {
    scheduledMessageJobs = [];
}

/**
 * 新しいワールド遷移時に試合ごとのロール・通知・死亡カウント状態を初期化する。
 * @param {string} newWorldKey - 新しい UWorld ポインタ文字列表現
 */
function resetMatchState(newWorldKey) {
    clearAllMessageTimers();
    activeWorldKey = newWorldKey;
    availableRandomRoles = DEFAULT_RANDOM_ROLES.slice();
    rolesAssigned = false;
    blizzardAnnounced = false;
    parentDeathCount = 0;
    parentDeath1Announced = false;
    parentDeath2Announced = false;

    thrallParentKey = '';
    thrallChildKey = '';
    madmateKey = '';
    leaderKey = '';
    madmateRoleName = '';
    leaderRoleName = '';
    thrallRoleNames = [];

    notifiedPlayerKeys.clear();
    appliedStorageKeys.clear();
    logInfo('ワールド切替に伴い試合状態をリセット: ' + newWorldKey);
}

/**
 * 現在の GWorld を確認し、ワールドが切り替わっていれば試合状態をリセットする。
 * @returns {NativePointer|null} 現在の UWorld ポインタ（未ロード時は null）
 */
function ensureCurrentWorld() {
    var world = GWorld.readPointer();
    if (world.isNull()) {
        return null;
    }
    var worldKey = world.toString();
    if (activeWorldKey !== worldKey) {
        resetMatchState(worldKey);
    }
    return world;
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
    return tArray.add(8).readU32();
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
 * PlayerState から選択済み役職の英語識別名を取得する。
 * @param {NativePointer} playerState - ADH_PlayerState ポインタ
 * @returns {string} 役職名（未確定時は空文字）
 */
function getRoleOnlineName(playerState) {
    if (playerState.isNull()) {
        return '';
    }
    var selectedRole = playerState.add(OFF_PLAYER_STATE_SELECTED_ROLE).readPointer();
    if (selectedRole.isNull()) {
        return '';
    }
    return getString(selectedRole.add(OFF_ROLE_DATA_NAME));
}

/**
 * 役職の英語識別名を日本語表示名へ変換する。
 * @param {string} onlineName - 英語役職名
 * @returns {string} 日本語役職名
 */
function getJapaneseName(onlineName) {
    if (!onlineName) {
        return 'なし';
    }
    return ROLE_JAPANESE_NAMES[onlineName] || onlineName;
}

/**
 * 現在の GWorld から生存中の ADH_GameState ポインタを取得する。
 * @returns {NativePointer} ADH_GameState ポインタ（取得不可時は NULL）
 */
function getLiveGameState() {
    var world = GWorld.readPointer();
    if (world.isNull()) {
        return ptr(0);
    }
    var gameMode = world.add(OFF_WORLD_GAME_MODE).readPointer();
    if (gameMode.isNull()) {
        return ptr(0);
    }
    return gameMode.add(OFF_GAME_MODE_GAME_STATE).readPointer();
}

/**
 * GameState->PlayerArray から全生存 PlayerState のキー -> ポインタマップを構築する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 * @returns {Map<string, NativePointer>} PlayerState マップ
 */
function collectLivePlayerStatesMap(gameState) {
    var map = new Map();
    if (gameState.isNull()) {
        return map;
    }
    var playerArray = gameState.add(OFF_GAMESTATE_PLAYER_ARRAY);
    var count = getArraySize(playerArray);
    if (count === 0 || count > MAX_PLAYERS) {
        return map;
    }
    for (var i = 0; i < count; i++) {
        var entry = getArrayItemAddr(playerArray, 8, i);
        if (entry === null) {
            continue;
        }
        var ps = entry.readPointer();
        if (!ps.isNull()) {
            map.set(ps.toString(), ps);
        }
    }
    return map;
}

/**
 * PlayerState から所有元の ADH_PlayerController を解決する。
 * @param {NativePointer} playerState - ADH_PlayerState ポインタ
 * @returns {NativePointer} ADH_PlayerController ポインタ（取得不可時は NULL）
 */
function resolvePlayerController(playerState) {
    if (playerState.isNull()) {
        return ptr(0);
    }
    var ctrl = ptr(0);
    try {
        ctrl = ADH_PlayerState_GetOwningController(playerState);
    } catch (e) {}
    if (ctrl.isNull()) {
        ctrl = playerState.add(OFF_ACTOR_OWNER).readPointer();
    }
    return ctrl;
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
    var buffer = Memory.alloc((className.length + 1) * 2);
    buffer.writeUtf16String(className);
    return StaticFindObject(staticClass, ANY_PACKAGE, buffer, 0);
}

/**
 * 配列を Fisher-Yates 法でインプレースシャッフルする。
 * @param {Array} array - シャッフル対象配列
 * @returns {Array} シャッフル済み配列
 */
function shuffleArray(array) {
    for (var i = array.length - 1; i > 0; i--) {
        var j = Math.floor(Math.random() * (i + 1));
        var temp = array[i];
        array[i] = array[j];
        array[j] = temp;
    }
    return array;
}

/**
 * const FString& 経由で FMemory へディープコピーした安全な FText を生成する。
 * @param {string} text - 表示文字列
 * @returns {NativePointer} FText バッファポインタ（使用後に FText_Dtor で破棄必須）
 */
function createFTextFromString(text) {
    var fTextBuffer = Memory.alloc(24);
    var capacityChars = text.length + 3;
    var fStringBuffer = Memory.alloc(16 + capacityChars * 2);
    fStringBuffer.writePointer(fStringBuffer.add(16));
    fStringBuffer.add(8).writeU32(text.length + 1);
    fStringBuffer.add(12).writeU32(capacityChars);
    fStringBuffer.add(16).writeUtf16String(text);
    FText_FromString(fTextBuffer, fStringBuffer);
    return fTextBuffer;
}

/**
 * 指定 PlayerController へ画面通知メッセージを RPC 送信する。
 * @param {NativePointer} playerController - 送信先 ADH_PlayerController ポインタ
 * @param {string} message - 通知メッセージ
 */
function sendThrallMessage(playerController, message) {
    if (playerController.isNull()) {
        return;
    }
    try {
        var fTextMsg = createFTextFromString(message);
        try {
            ADH_PlayerController_ReceiveThrallMessage(playerController, fTextMsg, ptr(0));
        } finally {
            FText_Dtor(fTextMsg);
        }
    } catch (e) {}
}

/**
 * 現在の GWorld から UWorld::TimeSeconds を取得する（slomo 倍率に追従）。
 * @returns {number} 経過秒数（取得不可時は NaN）
 */
function getCurrentWorldTimeSeconds() {
    var world = GWorld.readPointer();
    if (world.isNull()) {
        return NaN;
    }
    var t = world.add(OFF_WORLD_TIME_SECONDS).readFloat();
    return Number.isFinite(t) ? t : NaN;
}

/**
 * 定期通知ジョブを1回分送信し、継続が必要かどうかを返す。
 * @param {Map<string, NativePointer>} livePlayerMap - 生存 PlayerState マップ
 * @param {object} job - 通知ジョブ
 * @param {number} nowSec - 現在のゲーム内経過秒数
 * @returns {boolean} 次回送信を継続する場合 true
 */
function dispatchScheduledMessageJob(livePlayerMap, job, nowSec) {
    if (activeWorldKey !== job.worldKey) {
        return false;
    }
    var livePs = livePlayerMap.get(job.playerStateKey);
    if (!livePs || livePs.isNull() || livePs.add(OFF_PLAYER_STATE_IS_DISCONNECTED).readU8() !== 0) {
        return false;
    }
    var ctrl = resolvePlayerController(livePs);
    if (!ctrl.isNull()) {
        for (var i = 0; i < job.messageList.length; i++) {
            sendThrallMessage(ctrl, job.messageList[i]);
        }
    }
    job.sentCount += 1;
    job.nextDueAtSec = Number.isFinite(nowSec) ? nowSec + REPEATED_MESSAGE_INTERVAL_SEC : 0.0;
    return job.sentCount < REPEATED_MESSAGE_MAX_COUNT;
}

/**
 * 送信予定時刻に達した定期通知ジョブをゲームスレッド上で処理する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 */
function processScheduledMessageJobs(gameState) {
    if (scheduledMessageJobs.length === 0 || gameState.isNull()) {
        return;
    }
    var nowSec = getCurrentWorldTimeSeconds();
    if (!Number.isFinite(nowSec)) {
        return;
    }
    var livePlayerMap = null;
    var remaining = [];
    for (var i = 0; i < scheduledMessageJobs.length; i++) {
        var job = scheduledMessageJobs[i];
        if (activeWorldKey !== job.worldKey) {
            continue;
        }
        if (nowSec < job.nextDueAtSec) {
            remaining.push(job);
            continue;
        }
        if (livePlayerMap === null) {
            livePlayerMap = collectLivePlayerStatesMap(gameState);
        }
        if (dispatchScheduledMessageJob(livePlayerMap, job, nowSec)) {
            remaining.push(job);
        }
    }
    scheduledMessageJobs = remaining;
}

/**
 * UE4 ゲームスレッド上で同一 World 内の PlayerState 生存を確認しつつ、ゲーム内時間10秒ごとに最大5回通知を送る。
 * @param {string} targetWorldKey - 対象ワールドキー
 * @param {string} playerStateKey - 対象 PlayerState キー
 * @param {string[]} messageList - 送信メッセージ行配列
 */
function sendRepeatedMessagesToPlayerKey(targetWorldKey, playerStateKey, messageList) {
    if (!targetWorldKey || !playerStateKey || !messageList || messageList.length === 0) {
        return;
    }
    var nowSec = getCurrentWorldTimeSeconds();
    var job = {
        worldKey: targetWorldKey,
        playerStateKey: playerStateKey,
        messageList: messageList,
        sentCount: 0,
        nextDueAtSec: Number.isFinite(nowSec) ? nowSec : 0.0,
    };
    var gameState = getLiveGameState();
    if (!gameState.isNull()) {
        var livePlayerMap = collectLivePlayerStatesMap(gameState);
        if (dispatchScheduledMessageJob(livePlayerMap, job, nowSec)) {
            scheduledMessageJobs.push(job);
        }
    } else {
        scheduledMessageJobs.push(job);
    }
}

/**
 * 全接続プレイヤーの役職確定後に、狂人・先導役・傀儡親子ロールをランダム割り当てする。
 * 少人数テストを含む全人数に対応する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 */
function tryAssignSpecialRoles(gameState) {
    if (rolesAssigned || gameState.isNull()) {
        return;
    }
    var playerArray = gameState.add(OFF_GAMESTATE_PLAYER_ARRAY);
    var totalPlayers = getArraySize(playerArray);
    if (totalPlayers === 0 || totalPlayers > MAX_PLAYERS) {
        return;
    }

    var thralls = [];
    var explorers = [];
    var seenThrallRoles = new Set(thrallRoleNames);
    var readyCount = 0;

    for (var i = 0; i < totalPlayers; i++) {
        var entry = getArrayItemAddr(playerArray, 8, i);
        if (entry === null) {
            continue;
        }
        var ps = entry.readPointer();
        if (ps.isNull()) {
            continue;
        }
        var roleName = getRoleOnlineName(ps);
        if (!roleName) {
            continue;
        }
        readyCount++;

        var isDead = ps.add(OFF_PLAYER_STATE_IS_DEAD).readU8();
        var isDisconnected = ps.add(OFF_PLAYER_STATE_IS_DISCONNECTED).readU8();
        var isThrall = ps.add(OFF_PLAYER_STATE_IS_THRALL).readU8();
        if (isDead !== 0 || isDisconnected !== 0) {
            continue;
        }

        var record = { ps: ps, key: ps.toString(), roleName: roleName };
        if (isThrall !== 0) {
            thralls.push(record);
            if (!seenThrallRoles.has(roleName)) {
                seenThrallRoles.add(roleName);
                thrallRoleNames.push(roleName);
            }
        } else {
            explorers.push(record);
        }
    }

    // 全接続プレイヤーの役職確定を待機する
    if (readyCount < totalPlayers) {
        return;
    }

    shuffleArray(thralls);
    shuffleArray(explorers);

    if (THRALL_PARENT_ON && thralls.length >= 1) {
        thrallParentKey = thralls[0].key;
    }
    if (THRALL_CHILD_ON && thralls.length >= 2) {
        thrallChildKey = thralls[1].key;
    }
    if (MAD_ON && explorers.length >= 1) {
        madmateKey = explorers[0].key;
        madmateRoleName = explorers[0].roleName;
    }
    if (LEADER_ON && explorers.length >= 2) {
        leaderKey = explorers[1].key;
        leaderRoleName = explorers[1].roleName;
    }

    rolesAssigned = true;
    logInfo(
        '特殊ロール割り当て完了 (人数=' + totalPlayers +
        ', 傀儡=' + thralls.length +
        ', 探検家=' + explorers.length +
        ', 狂人=' + madmateRoleName +
        ', 先導役=' + leaderRoleName + ')'
    );
}

/**
 * 特殊ロールに応じた所持枠上限の変更および役割通知を対象プレイヤーへ適用する。
 * @param {NativePointer} humanCharacter - ADH_HumanCharacter ポインタ
 * @param {NativePointer} playerState - ADH_PlayerState ポインタ
 */
function applyStorageAndNoticeForPlayer(humanCharacter, playerState) {
    if (!rolesAssigned || humanCharacter.isNull() || playerState.isNull()) {
        return;
    }
    var psKey = playerState.toString();
    var inventoryComponent = humanCharacter.add(OFF_HUMAN_INVENTORY_COMPONENT).readPointer();
    var isThrall = playerState.add(OFF_PLAYER_STATE_IS_THRALL).readU8();

    if (!inventoryComponent.isNull() && !appliedStorageKeys.has(psKey)) {
        if (psKey === madmateKey) {
            UDH_InventoryManager_SetStorageLimit(inventoryComponent, STORAGE_LIMIT_MAD);
            appliedStorageKeys.add(psKey);
        } else if (psKey === leaderKey) {
            UDH_InventoryManager_SetStorageLimit(inventoryComponent, STORAGE_LIMIT_LEADER);
            appliedStorageKeys.add(psKey);
        } else if (isThrall !== 0 && (THRALL_PARENT_ON || THRALL_CHILD_ON)) {
            UDH_InventoryManager_SetStorageLimit(inventoryComponent, STORAGE_LIMIT_THRALL);
            appliedStorageKeys.add(psKey);
        }
    }

    if (!notifiedPlayerKeys.has(psKey)) {
        if (psKey === madmateKey) {
            notifiedPlayerKeys.add(psKey);
            sendRepeatedMessagesToPlayerKey(activeWorldKey, psKey, [
                '狂人として探検家を惑わせろ',
            ]);
        } else if (psKey === leaderKey) {
            notifiedPlayerKeys.add(psKey);
            sendRepeatedMessagesToPlayerKey(activeWorldKey, psKey, [
                '仲間を先導し闇の傀儡を暴け',
            ]);
        } else if (psKey === thrallParentKey) {
            notifiedPlayerKeys.add(psKey);
            sendRepeatedMessagesToPlayerKey(activeWorldKey, psKey, [
                '傀儡の親としていつも通りにやればいい',
            ]);
        } else if (psKey === thrallChildKey) {
            notifiedPlayerKeys.add(psKey);
            sendRepeatedMessagesToPlayerKey(activeWorldKey, psKey, [
                '傀儡の子として親の背中を追え',
            ]);
        }
    }
}

/**
 * まだ所持枠変更や通知が未適用の全プレイヤーに対して処理を実行する。
 * @param {NativePointer} gameState - ADH_GameState ポインタ
 */
function applyPendingStorageAndNotices(gameState) {
    if (!rolesAssigned || gameState.isNull()) {
        return;
    }
    var playerArray = gameState.add(OFF_GAMESTATE_PLAYER_ARRAY);
    var count = getArraySize(playerArray);
    if (count === 0 || count > MAX_PLAYERS) {
        return;
    }
    for (var i = 0; i < count; i++) {
        var entry = getArrayItemAddr(playerArray, 8, i);
        if (entry === null) {
            continue;
        }
        var ps = entry.readPointer();
        if (ps.isNull()) {
            continue;
        }
        var pawn = ps.add(OFF_PLAYER_STATE_PAWN).readPointer();
        if (!pawn.isNull()) {
            applyStorageAndNoticeForPlayer(pawn, ps);
        }
    }
}

/**
 * 傀儡の子の呪文制限判定で使用する4種のスペル UClass ポインタをキャッシュ初期化する。
 * @returns {boolean} 全クラス取得完了時 true
 */
function initSpellClasses() {
    var whiteout = findClassByName(TOTEM_SPELL_PATHS.whiteout);
    var hush = findClassByName(TOTEM_SPELL_PATHS.hush);
    var doppelganger = findClassByName(TOTEM_SPELL_PATHS.doppelganger);
    var cannibal = findClassByName(TOTEM_SPELL_PATHS.cannibalAttack);
    if (whiteout.isNull() || hush.isNull() || doppelganger.isNull() || cannibal.isNull()) {
        return false;
    }
    WhiteoutClass = whiteout;
    HushClass = hush;
    DoppelgangerClass = doppelganger;
    CannibalAttackClass = cannibal;
    return true;
}

/**
 * 試合開始時にワールド切替チェックと状態初期化を行う。
 */
function onMatchHasStartedEnter() {
    try {
        ensureCurrentWorld();
    } catch (e) {}
}

/**
 * ランダム役職設定が有効な場合、未割当プールから役職を差し替える。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_PlayerState, args[1]: UDH_PlayerRoleData）
 */
function onSetPlayerRoleEnter(args) {
    try {
        ensureCurrentWorld();
        var playerState = args[0];
        var roleData = args[1];
        if (playerState.isNull() || roleData.isNull()) {
            return;
        }
        if (RANDOM_ROLE_ON && availableRandomRoles.length > 0) {
            var index = Math.floor(Math.random() * availableRandomRoles.length);
            var roleId = availableRandomRoles[index];
            var newRoleData = UDH_PlayerRoleData_FindByType(roleId, playerState);
            if (!newRoleData.isNull()) {
                availableRandomRoles.splice(index, 1);
                args[1] = newRoleData;
            }
        }
    } catch (e) {}
}

/**
 * 初期装備付与時に初期スペルチャージを加算し、特殊ロールの割り当てと通知を試みる。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_HumanCharacter）
 */
function onAddStartingInventoryEnter(args) {
    try {
        ensureCurrentWorld();
        var humanCharacter = args[0];
        if (humanCharacter.isNull()) {
            return;
        }
        var playerState = humanCharacter.add(OFF_PAWN_PLAYER_STATE).readPointer();
        if (playerState.isNull()) {
            return;
        }

        // 初期スペルチャージ微増 (+0.05)
        var spellManager = playerState.add(OFF_PLAYER_STATE_SPELL_MANAGER).readPointer();
        if (!spellManager.isNull()) {
            var spellChargePtr = spellManager.add(OFF_SPELL_MANAGER_CHARGE);
            var currentCharge = spellChargePtr.readFloat();
            if (Number.isFinite(currentCharge)) {
                spellChargePtr.writeFloat(currentCharge + INITIAL_SPELL_CHARGE_BONUS);
            }
        }

        var gameState = getLiveGameState();
        if (!gameState.isNull()) {
            tryAssignSpecialRoles(gameState);
            applyStorageAndNoticeForPlayer(humanCharacter, playerState);
        }
    } catch (e) {}
}

/**
 * SpellManager 初期化対象のポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_SpellManager）
 */
function onSpellManagerInitEnter(args) {
    try {
        this.spellManager = args[0];
    } catch (e) {}
}

/**
 * 傀儡用5呪文を装備できるよう MaxSpells の下限を保証する（他 MOD の大きい値は維持）。
 */
function onSpellManagerInitLeave() {
    try {
        var sm = this.spellManager;
        if (!sm || sm.isNull()) {
            return;
        }
        var currentMax = sm.add(OFF_SPELL_MANAGER_MAX_SPELLS).readU32();
        if (currentMax < MAX_SPELLS_CONFIGURED) {
            sm.add(OFF_SPELL_MANAGER_MAX_SPELLS).writeU32(MAX_SPELLS_CONFIGURED);
        }
    } catch (e) {}
}

/**
 * 装備呪文設定時に原版5呪文構成であればプリセット順の呪文配列へ差し替える。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_SpellManager, args[1]: TArray*）
 */
function onSetEquippedSpellsEnter(args) {
    try {
        var spellManager = args[0];
        if (spellManager.isNull()) {
            return;
        }
        var gameInstance = UDH_GameInstance_GetInstance(spellManager);
        if (gameInstance.isNull()) {
            return;
        }
        var thrallSpells = gameInstance.add(OFF_GAMEINSTANCE_THRALL_SPELLS);
        var spellPoolSize = getArraySize(thrallSpells);
        if (spellPoolSize === 5) {
            if (spellPresetIndex >= SPELL_SELECTION.length) {
                spellPresetIndex = 0;
            }
            var preset = SPELL_SELECTION[spellPresetIndex];
            if (!preset || preset.length > 30) {
                return;
            }
            var resolvedPtrs = [];
            for (var i = 0; i < preset.length; i++) {
                if (preset[i] < 0 || preset[i] >= spellPoolSize) {
                    return;
                }
                var spellTypePtr = getArrayItemAddr(thrallSpells, 8, preset[i]);
                if (spellTypePtr === null) {
                    return;
                }
                resolvedPtrs.push(spellTypePtr.readPointer());
            }
            spellListBuffer.add(8).writeU32(resolvedPtrs.length);
            for (var j = 0; j < resolvedPtrs.length; j++) {
                spellListBuffer.add(16 + 8 * j).writePointer(resolvedPtrs[j]);
            }
            args[1] = spellListBuffer;
            spellPresetIndex++;
        }
    } catch (e) {}
}

/**
 * 傀儡の親の死亡回数をカウントする。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_PlayerState, args[1]: bIsDead）
 */
function onSetIsDeadEnter(args) {
    try {
        var deadFlag = args[1].toInt32() & 1;
        if (deadFlag === 0) {
            return;
        }
        var playerState = args[0];
        if (playerState.isNull()) {
            return;
        }
        if (thrallParentKey && playerState.toString() === thrallParentKey) {
            parentDeathCount++;
            logInfo('傀儡の親の死亡回数: ' + parentDeathCount);
        }
    } catch (e) {}
}

/**
 * GameState の Tick 上で通知ジョブ処理・ロール確定・親死亡通知・暴風雪時の役職開示を実行する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
 */
function onGameStateTickEnter(args) {
    try {
        var gameState = args[0];
        if (gameState.isNull()) {
            return;
        }
        ensureCurrentWorld();
        processScheduledMessageJobs(gameState);

        if (!rolesAssigned) {
            tryAssignSpecialRoles(gameState);
        }
        if (rolesAssigned) {
            applyPendingStorageAndNotices(gameState);
        }

        // 傀儡の親が1回目・2回目に死亡した際に狂人へ各1回通知する
        if (madmateKey) {
            if (parentDeathCount === 1 && !parentDeath1Announced) {
                parentDeath1Announced = true;
                sendRepeatedMessagesToPlayerKey(activeWorldKey, madmateKey, [
                    '力が湧いてきたようだ',
                ]);
            } else if (parentDeathCount >= 2 && !parentDeath2Announced) {
                parentDeath2Announced = true;
                sendRepeatedMessagesToPlayerKey(activeWorldKey, madmateKey, [
                    '今こそ復讐の時だ',
                ]);
            }
        }

        // 暴風雪開始時に先導役へ狂人と傀儡の役職を開示する
        var blizzardStarted = gameState.add(OFF_GAMESTATE_BLIZZARD_STARTED).readU8();
        if (!blizzardAnnounced && blizzardStarted === 1) {
            blizzardAnnounced = true;
            if (leaderKey) {
                var jpThralls = thrallRoleNames.map(getJapaneseName);
                var jpMadmate = getJapaneseName(madmateRoleName);
                var leaderMessages = [
                    '',
                    '狂人：' + jpMadmate,
                    '傀儡：' + (jpThralls.length > 0 ? jpThralls.join(', ') : 'なし'),
                ];
                sendRepeatedMessagesToPlayerKey(activeWorldKey, leaderKey, leaderMessages);
            }
        }
    } catch (e) {}
}

/**
 * 傀儡の子の呪文詠唱を監視し、親の死亡回数に応じた未解放スペルを遮断して体力回復ブーストへ変換する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_SpellManager, args[2]: SpellType）
 */
function onCastSpellEnter(args) {
    try {
        if (!thrallChildKey) {
            return;
        }
        if (!spellClassesInitialized) {
            if (!initSpellClasses()) {
                return;
            }
            spellClassesInitialized = true;
        }

        var spellManager = args[0];
        var spellType = args[2];
        if (spellManager.isNull() || spellType.isNull()) {
            return;
        }
        var playerState = spellManager.add(OFF_ACTOR_OWNER).readPointer();
        if (playerState.isNull() || playerState.toString() !== thrallChildKey) {
            return;
        }

        var isDead = playerState.add(OFF_PLAYER_STATE_IS_DEAD).readU8();
        if (isDead !== 0) {
            return;
        }

        var playerController = resolvePlayerController(playerState);
        if (playerController.isNull()) {
            return;
        }
        var controlledHuman = playerController.add(OFF_PC_CONTROLLED_HUMAN).readPointer();
        if (controlledHuman.isNull()) {
            return;
        }

        var blocked = false;
        if (parentDeathCount < 2 && (spellType.equals(WhiteoutClass) || spellType.equals(CannibalAttackClass))) {
            blocked = true;
        } else if (parentDeathCount < 1 && (spellType.equals(HushClass) || spellType.equals(DoppelgangerClass))) {
            blocked = true;
        }

        if (blocked) {
            args[2] = ptr(0);
            var healthBoostRemaining = controlledHuman.add(OFF_HUMAN_HEALTH_BOOST_REMAINING);
            var currentBoost = healthBoostRemaining.readFloat();
            if (Number.isFinite(currentBoost)) {
                healthBoostRemaining.writeFloat(currentBoost + BLOCKED_SPELL_HEALTH_BOOST);
            }
        }
    } catch (e) {}
}

// ============================================================================
// 3. 初期化・フック適用
// ============================================================================

logInfo('開始');

spellListBuffer.writePointer(spellListBuffer.add(16));
spellListBuffer.add(12).writeU32(MAX_SPELLS_CONFIGURED);

Interceptor.attach(ADH_GameState_HandleMatchHasStarted_addr, {
    onEnter: onMatchHasStartedEnter,
});

Interceptor.attach(ADH_PlayerState_SetPlayerRole_addr, {
    onEnter: onSetPlayerRoleEnter,
});

Interceptor.attach(ADH_HumanCharacter_AddStartingInventory_addr, {
    onEnter: onAddStartingInventoryEnter,
});

Interceptor.attach(SpellManagerInit_addr, {
    onEnter: onSpellManagerInitEnter,
    onLeave: onSpellManagerInitLeave,
});

Interceptor.attach(ADH_SpellManager_SetEquippedSpells_addr, {
    onEnter: onSetEquippedSpellsEnter,
});

Interceptor.attach(ADH_PlayerState_SetIsDead_addr, {
    onEnter: onSetIsDeadEnter,
});

Interceptor.attach(ADH_GameState_Tick_addr, {
    onEnter: onGameStateTickEnter,
});

Interceptor.attach(ADH_SpellManager_CastSpell_addr, {
    onEnter: onCastSpellEnter,
});
