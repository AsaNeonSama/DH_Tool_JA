/**
 * @file ポーカースキップ（バラエティ・特殊サーバー単体 MOD）。
 * 最後に着席したプレイヤーの着席時点から 10 秒経過したタイミングで、
 * 船室ポーカー（打牌ラウンド）を開始せずに直接開局判定（CheckMatchIsReadyToStart）へ進める。
 * 待機中に新たなプレイヤーが着席した場合は待機タイマーを最新着席から 10 秒に更新し、
 * 入室・役職選択中のプレイヤーがいる間も猶予待機を行う。1 人着席でのソロ開局にも対応する。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・RVA・オフセット・ネイティブ関数・状態変数・コールバック
    // ========================================================================

    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var serverModule = Process.findModuleByName(MODULE_NAME);
    var moduleBase = serverModule ? serverModule.base : null;
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    var MAX_PLAYER_ARRAY = 64;
    var ROLE_AUTHORITY = 3;
    var PLAYER_STATE_INACTIVE_MASK = 0x20;
    var PREP_WAIT_SEC = 10.0;
    var PREP_WAIT_EPSILON_SEC = 0.05;
    var POLL_INTERVAL_SEC = 0.25;
    var ROLE_PICK_GRACE_SEC = 20.0;
    var ZERO_8 = [0, 0, 0, 0, 0, 0, 0, 0];

    // PDB（DreadHungerServer-Win64-Shipping.pdb）で検証済みの RVA 一覧
    var RVA = {
        GWorld: 0x46ED420,
        GUObjectArray: 0x45C40C8,
        MatchState_WaitingToStart: 0x46CD2A0,

        ADH_GameMode_CheckMatchIsReadyToStart: 0xD88740,
        ADH_GameMode_GetPrivateStaticClass: 0xEB5E20,
        ADH_LobbyPawn_GetPrivateStaticClass: 0xED8AA0,
        ADH_PlayerState_GetPrivateStaticClass: 0xEED6B0,
        ADH_GameState_Tick: 0xDAD420,
        ADH_RoleDealer_DealPlayerIn: 0xDFD2F0,
        ADH_RoleDealer_StartGame: 0xE1D200,
        ADH_RoleDealer_StartRound: 0xE1D3B0,

        AActor_GetWorldTimerManager: 0x22DDC30,
        FTimerManager_FindTimer: 0x28F2D80,
        FTimerManager_InternalClearTimer: 0x28F6A00
    };

    var OFF = {
        uObjectInternalIndex: 0x0C,
        uObjectClassPrivate: 0x10,
        uStructChainArray: 0x30,
        uStructChainDepth: 0x38,
        uObjectArrayObjects: 0x10,
        uObjectArrayNumElements: 0x24,
        uObjectArrayNumChunks: 0x2C,

        actorRole: 0x0F0,

        worldAuthorityGameMode: 0x118,
        worldTimeSeconds: 0x598,

        gameModeGameSession: 0x278,
        gameModeMatchState: 0x2C0,
        gameModeNumTravellingPlayers: 0x2D4,
        gameModeRoleDealer: 0x3B0,
        gameModeDHGameState: 0x3E8,
        gameModeStartWithoutAllPlayersTime: 0x408,
        gameModeInstantPreGameValue: 0x491,
        gameModeInstantPreGameIsSet: 0x492,

        gameSessionMaxPlayers: 0x224,
        gameStatePlayerArray: 0x238,

        playerStateFlags: 0x22A,
        playerStateSelectedRole: 0x590,

        roleDealerActivePlayersData: 0x340,
        roleDealerActivePlayersNum: 0x348,
        roleDealerGameEnded: 0x350,
        roleDealerStartRoundTimerHandle: 0x4A8
    };

    // グローバル変数・フック対象アドレス
    var gWorldPtr = moduleBase.add(RVA.GWorld);
    var gUObjectArrayPtr = moduleBase.add(RVA.GUObjectArray);
    var matchStateWaitingToStartPtr = moduleBase.add(RVA.MatchState_WaitingToStart);
    var gameStateTickAddr = moduleBase.add(RVA.ADH_GameState_Tick);
    var roleDealerDealPlayerInAddr = moduleBase.add(RVA.ADH_RoleDealer_DealPlayerIn);
    var roleDealerStartRoundAddr = moduleBase.add(RVA.ADH_RoleDealer_StartRound);

    // ネイティブ関数バインディング（Frida 16 単独実行互換のため exceptions: 'propagate' 明示）
    var ADH_GameMode_CheckMatchIsReadyToStart = new NativeFunction(
        moduleBase.add(RVA.ADH_GameMode_CheckMatchIsReadyToStart),
        'void',
        ['pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_GameMode_StaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_GameMode_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_LobbyPawn_StaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_LobbyPawn_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_PlayerState_StaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_PlayerState_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_RoleDealer_StartGame = new NativeFunction(
        moduleBase.add(RVA.ADH_RoleDealer_StartGame),
        'void',
        ['pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var AActor_GetWorldTimerManager = new NativeFunction(
        moduleBase.add(RVA.AActor_GetWorldTimerManager),
        'pointer',
        ['pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var FTimerManager_FindTimer = new NativeFunction(
        moduleBase.add(RVA.FTimerManager_FindTimer),
        'pointer',
        ['pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var FTimerManager_InternalClearTimer = new NativeFunction(
        moduleBase.add(RVA.FTimerManager_InternalClearTimer),
        'void',
        ['pointer', 'uint64'],
        { abi: 'win64', exceptions: 'propagate' }
    );

    // UClass キャッシュおよびワールド単位の待機状態
    var cachedDHGameModeClass = ptr(0);
    var cachedDHLobbyPawnClass = ptr(0);
    var cachedDHPlayerStateClass = ptr(0);
    var trackedWorldKey = null;
    var lastSeatAtSec = -1.0;
    var waitExpiredAtSec = -1.0;
    var lastConnectingCount = 0;
    var lastPollAtSec = -1.0;
    var pendingTimerReset = false;
    var isCheckingStart = false;

    // replaceFast 退避ポインタおよび常駐 NativeCallback（GC 解放防止のためトップレベル固定）
    var roleDealerStartRoundTrampoline = ptr(0);
    var roleDealerStartRoundWrapper = new NativeCallback(
        handleRoleDealerStartRound,
        'void',
        ['pointer'],
        'win64'
    );

    // ========================================================================
    // 2. 補助関数・フックハンドラ定義
    // ========================================================================

    /**
     * 診断ログをランチャーへ送信する。
     * @param {string} message - ログ本文。
     */
    function logEvent(message) {
        try {
            send('[ポーカースキップ] ' + message);
        } catch (e) {}
    }

    /**
     * ADH_GameMode の StaticClass ポインタを取得する。
     * @returns {NativePointer} ADH_GameMode の UClass ポインタ。
     */
    function getDHGameModeClass() {
        if (cachedDHGameModeClass.isNull()) {
            cachedDHGameModeClass = ADH_GameMode_StaticClass();
        }
        return cachedDHGameModeClass;
    }

    /**
     * ADH_LobbyPawn の StaticClass ポインタを取得する。
     * @returns {NativePointer} ADH_LobbyPawn の UClass ポインタ。
     */
    function getDHLobbyPawnClass() {
        if (cachedDHLobbyPawnClass.isNull()) {
            cachedDHLobbyPawnClass = ADH_LobbyPawn_StaticClass();
        }
        return cachedDHLobbyPawnClass;
    }

    /**
     * ADH_PlayerState の StaticClass ポインタを取得する。
     * @returns {NativePointer} ADH_PlayerState の UClass ポインタ。
     */
    function getDHPlayerStateClass() {
        if (cachedDHPlayerStateClass.isNull()) {
            cachedDHPlayerStateClass = ADH_PlayerState_StaticClass();
        }
        return cachedDHPlayerStateClass;
    }

    /**
     * UObject が指定 UClass（または派生クラス）に属するか判定する。
     * @param {NativePointer} objPtr - 判定対象 UObject ポインタ。
     * @param {NativePointer} targetClassPtr - 対象 UClass ポインタ。
     * @returns {boolean} 該当クラスなら true。
     */
    function isA(objPtr, targetClassPtr) {
        if (!objPtr || objPtr.isNull() || !targetClassPtr || targetClassPtr.isNull()) {
            return false;
        }
        try {
            var objClass = objPtr.add(OFF.uObjectClassPrivate).readPointer();
            if (objClass.isNull()) {
                return false;
            }
            var targetDepth = targetClassPtr.add(OFF.uStructChainDepth).readS32();
            var objDepth = objClass.add(OFF.uStructChainDepth).readS32();
            if (targetDepth < 0 || targetDepth > objDepth) {
                return false;
            }
            var chainArray = objClass.add(OFF.uStructChainArray).readPointer();
            if (chainArray.isNull()) {
                return false;
            }
            return chainArray.add(targetDepth * 8).readPointer().equals(targetClassPtr.add(OFF.uStructChainArray));
        } catch (e) {
            return false;
        }
    }

    /**
     * GUObjectArray を照合して対象 UObject が無効または破棄予定か判定する。
     * @param {NativePointer} objPtr - 判定対象 UObject ポインタ。
     * @returns {boolean} 無効または PendingKill なら true。
     */
    function isPendingKill(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return true;
        }
        try {
            var internalIndex = objPtr.add(OFF.uObjectInternalIndex).readS32();
            var numElements = gUObjectArrayPtr.add(OFF.uObjectArrayNumElements).readS32();
            if (internalIndex < 0 || internalIndex >= numElements) {
                return true;
            }
            var objectsPtr = gUObjectArrayPtr.add(OFF.uObjectArrayObjects).readPointer();
            if (objectsPtr.isNull()) {
                return true;
            }
            var numChunks = gUObjectArrayPtr.add(OFF.uObjectArrayNumChunks).readS32();
            var chunkIndex = internalIndex >> 16;
            if (chunkIndex < 0 || chunkIndex >= numChunks) {
                return true;
            }
            var withinChunkIndex = internalIndex & 0xFFFF;
            var chunkPtr = objectsPtr.add(chunkIndex * 8).readPointer();
            if (chunkPtr.isNull()) {
                return true;
            }
            var itemPtr = chunkPtr.add(withinChunkIndex * 24);
            if (!itemPtr.readPointer().equals(objPtr)) {
                return true;
            }
            var flags = itemPtr.add(8).readU32();
            return ((flags >>> 29) & 1) !== 0;
        } catch (e) {
            return true;
        }
    }

    /**
     * UWorld::TimeSeconds を取得する（slomo 倍率に追従）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @returns {number} 経過秒数（無効時は NaN）。
     */
    function getWorldTimeSeconds(worldPtr) {
        if (!worldPtr || worldPtr.isNull()) {
            return NaN;
        }
        var t = worldPtr.add(OFF.worldTimeSeconds).readFloat();
        return Number.isFinite(t) ? t : NaN;
    }

    /**
     * 開局待機状態を初期化する。
     */
    function resetWaitState() {
        lastSeatAtSec = -1.0;
        waitExpiredAtSec = -1.0;
        lastConnectingCount = 0;
        lastPollAtSec = -1.0;
        pendingTimerReset = false;
    }

    /**
     * ワールド切替時に準備段階の追跡状態を初期化する。
     * @param {string} worldKey - 現在の UWorld ポインタ文字列表現。
     */
    function ensureWorldState(worldKey) {
        if (trackedWorldKey === worldKey) {
            return;
        }
        trackedWorldKey = worldKey;
        resetWaitState();
    }

    /**
     * 試合状態が WaitingToStart か判定する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @returns {boolean} WaitingToStart の場合は true。
     */
    function isMatchWaitingToStart(gameModePtr) {
        if (!gameModePtr || gameModePtr.isNull()) {
            return false;
        }
        var currentState = gameModePtr.add(OFF.gameModeMatchState).readU64();
        return currentState.equals(matchStateWaitingToStartPtr.readU64());
    }

    /**
     * 指定 Pawn が既に ADH_RoleDealer::ActivePlayers に着席済みか判定する。
     * @param {NativePointer} roleDealerPtr - ADH_RoleDealer ポインタ。
     * @param {NativePointer} pawnPtr - 判定対象 Pawn ポインタ。
     * @returns {boolean} 既に ActivePlayers に含まれていれば true。
     */
    function isPawnInActivePlayers(roleDealerPtr, pawnPtr) {
        var dataPtr = roleDealerPtr.add(OFF.roleDealerActivePlayersData).readPointer();
        var count = roleDealerPtr.add(OFF.roleDealerActivePlayersNum).readS32();
        if (dataPtr.isNull() || count <= 0 || count > MAX_PLAYER_ARRAY) {
            return false;
        }
        for (var i = 0; i < count; i++) {
            if (dataPtr.add(i * 8).readPointer().equals(pawnPtr)) {
                return true;
            }
        }
        return false;
    }

    /**
     * ADH_RoleDealer の StartRound 待機タイマーハンドル（+0x4A8）を安全に解除・初期化する。
     * @param {NativePointer} roleDealerPtr - ADH_RoleDealer ポインタ。
     */
    function clearStartRoundTimer(roleDealerPtr) {
        if (!roleDealerPtr || roleDealerPtr.isNull() || isPendingKill(roleDealerPtr)) {
            return;
        }
        var timerMgr = AActor_GetWorldTimerManager(roleDealerPtr);
        var handlePtr = roleDealerPtr.add(OFF.roleDealerStartRoundTimerHandle);
        if (!timerMgr.isNull()) {
            var timerData = FTimerManager_FindTimer(timerMgr, handlePtr);
            if (!timerData.isNull()) {
                FTimerManager_InternalClearTimer(timerMgr, handlePtr.readU64());
            }
        }
        handlePtr.writeByteArray(ZERO_8);
    }

    /**
     * 役職未選択のアクティブなプレイヤー数を PlayerArray から集計する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @returns {number} 役職選択画面で待機中のアクティブ人数。
     */
    function countActiveRolePickers(gameModePtr) {
        var gameState = gameModePtr.add(OFF.gameModeDHGameState).readPointer();
        if (gameState.isNull() || isPendingKill(gameState)) {
            return 0;
        }
        var arrPtr = gameState.add(OFF.gameStatePlayerArray);
        var dataPtr = arrPtr.readPointer();
        var count = arrPtr.add(8).readS32();
        if (dataPtr.isNull() || count <= 0 || count > MAX_PLAYER_ARRAY) {
            return 0;
        }
        var dhPsClass = getDHPlayerStateClass();
        var unpickedCount = 0;
        for (var i = 0; i < count; i++) {
            var ps = dataPtr.add(i * 8).readPointer();
            if (ps.isNull() || isPendingKill(ps) || !isA(ps, dhPsClass)) {
                continue;
            }
            var flags = ps.add(OFF.playerStateFlags).readU8();
            if ((flags & PLAYER_STATE_INACTIVE_MASK) !== 0) {
                continue;
            }
            var selectedRole = ps.add(OFF.playerStateSelectedRole).readPointer();
            if (selectedRole.isNull()) {
                unpickedCount++;
            }
        }
        return unpickedCount;
    }

    /**
     * 着席直後の次 Tick で、1 人着席時にも 10 秒準備タイマーが最新時刻から再開されるよう同期する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     */
    function syncPrepTimerAfterSeat(worldPtr) {
        if (worldPtr.isNull() || isPendingKill(worldPtr)) {
            return;
        }
        var gameMode = worldPtr.add(OFF.worldAuthorityGameMode).readPointer();
        if (gameMode.isNull() || isPendingKill(gameMode) || !isA(gameMode, getDHGameModeClass())) {
            return;
        }
        if (!isMatchWaitingToStart(gameMode)) {
            resetWaitState();
            return;
        }
        var dealer = gameMode.add(OFF.gameModeRoleDealer).readPointer();
        if (dealer.isNull() || isPendingKill(dealer)) {
            return;
        }
        if (dealer.add(OFF.roleDealerGameEnded).readU8() !== 0) {
            resetWaitState();
            return;
        }
        var activePlayersNum = dealer.add(OFF.roleDealerActivePlayersNum).readS32();
        if (activePlayersNum < 1) {
            resetWaitState();
            return;
        }
        // 2人以上着席時は原版 DealPlayerIn 内で StartGame が再実行されるため、1人着席時のみ明示的に再設定する
        if (activePlayersNum === 1) {
            ADH_RoleDealer_StartGame(dealer);
        }
    }

    /**
     * 最終着席から 10 秒経過している場合にポーカーを省略して開局判定を実行する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @param {NativePointer} roleDealerPtr - 現在の ADH_RoleDealer ポインタ。
     * @param {number} nowSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} WaitingToStart から開局シーケンスへ遷移した場合 true。
     */
    function tryStartMatchWithoutPoker(worldPtr, roleDealerPtr, nowSec) {
        if (isCheckingStart || worldPtr.isNull() || isPendingKill(worldPtr)) {
            return false;
        }
        var gameMode = worldPtr.add(OFF.worldAuthorityGameMode).readPointer();
        if (gameMode.isNull() || isPendingKill(gameMode) || !isA(gameMode, getDHGameModeClass())) {
            return false;
        }
        if (!isMatchWaitingToStart(gameMode)) {
            resetWaitState();
            return false;
        }

        var dealer = roleDealerPtr;
        if (!dealer || dealer.isNull() || isPendingKill(dealer)) {
            dealer = gameMode.add(OFF.gameModeRoleDealer).readPointer();
        }
        if (dealer.isNull() || isPendingKill(dealer)) {
            return false;
        }
        if (dealer.add(OFF.roleDealerGameEnded).readU8() !== 0) {
            resetWaitState();
            return false;
        }

        // 1人以上着席していれば開局対象とする（全員退出時は待機状態を初期化）
        var activePlayersNum = dealer.add(OFF.roleDealerActivePlayersNum).readS32();
        if (activePlayersNum < 1) {
            resetWaitState();
            return false;
        }

        // 最後に着席したプレイヤーから 10 秒経過するまでは必ず待機する
        if (lastSeatAtSec < 0.0 || (nowSec - lastSeatAtSec) < (PREP_WAIT_SEC - PREP_WAIT_EPSILON_SEC)) {
            return false;
        }

        // 入室移動中または役職選択画面で操作中のプレイヤーがいる間は猶予待機する
        var travellingPlayers = gameMode.add(OFF.gameModeNumTravellingPlayers).readS32();
        if (travellingPlayers < 0) {
            travellingPlayers = 0;
        }
        var connectingCount = travellingPlayers + countActiveRolePickers(gameMode);
        if (connectingCount > 0) {
            if (waitExpiredAtSec < 0.0) {
                waitExpiredAtSec = nowSec;
                lastConnectingCount = connectingCount;
                logEvent('入室・役職選択中のプレイヤーがいるため開局を待機します (待機中=' + connectingCount + ', 着席=' + activePlayersNum + ')');
                return false;
            }
            if (connectingCount > lastConnectingCount) {
                waitExpiredAtSec = nowSec;
                lastConnectingCount = connectingCount;
                logEvent('新たな入室者を検知したため役職選択の待機時間を延長しました (待機中=' + connectingCount + ', 着席=' + activePlayersNum + ')');
                return false;
            }
            lastConnectingCount = connectingCount;
            if ((nowSec - waitExpiredAtSec) < ROLE_PICK_GRACE_SEC) {
                return false;
            }
        } else {
            lastConnectingCount = 0;
        }

        var gameSession = gameMode.add(OFF.gameModeGameSession).readPointer();
        var maxPlayers = (!gameSession.isNull() && !isPendingKill(gameSession))
            ? gameSession.add(OFF.gameSessionMaxPlayers).readS32()
            : 0;

        // 準備段階終了後は人数未満でも待機せず開局し、ポーカー勝者バナー待機（約 3 秒）も省略する
        var prevStartWithoutAll = gameMode.add(OFF.gameModeStartWithoutAllPlayersTime).readFloat();
        var prevInstantVal = gameMode.add(OFF.gameModeInstantPreGameValue).readU8();
        var prevInstantSet = gameMode.add(OFF.gameModeInstantPreGameIsSet).readU8();
        isCheckingStart = true;
        try {
            gameMode.add(OFF.gameModeStartWithoutAllPlayersTime).writeFloat(-1.0);
            gameMode.add(OFF.gameModeInstantPreGameValue).writeU8(1);
            gameMode.add(OFF.gameModeInstantPreGameIsSet).writeU8(1);
            ADH_GameMode_CheckMatchIsReadyToStart(gameMode);
        } finally {
            isCheckingStart = false;
            gameMode.add(OFF.gameModeStartWithoutAllPlayersTime).writeFloat(prevStartWithoutAll);
            gameMode.add(OFF.gameModeInstantPreGameValue).writeU8(prevInstantVal);
            gameMode.add(OFF.gameModeInstantPreGameIsSet).writeU8(prevInstantSet);
        }

        if (!isMatchWaitingToStart(gameMode)) {
            resetWaitState();
            logEvent('最終着席から10秒経過したためポーカーをスキップし、開局処理へ遷移しました (着席=' + activePlayersNum + ', 上限=' + maxPlayers + ')');
            return true;
        }
        return false;
    }

    /**
     * ADH_RoleDealer::StartRound の replaceFast 代替ハンドラ。
     * ポーカーラウンドの開始を常に抑止し、最終着席から 10 秒経過済みなら開局判定へ移行する。
     * @param {NativePointer} roleDealerPtr - ADH_RoleDealer ポインタ。
     */
    function handleRoleDealerStartRound(roleDealerPtr) {
        try {
            if (!roleDealerPtr || roleDealerPtr.isNull() || isPendingKill(roleDealerPtr)) {
                return;
            }
            clearStartRoundTimer(roleDealerPtr);
            if (roleDealerPtr.add(OFF.roleDealerGameEnded).readU8() !== 0) {
                resetWaitState();
                return;
            }
            var world = gWorldPtr.readPointer();
            if (world.isNull() || isPendingKill(world)) {
                return;
            }
            var nowSec = getWorldTimeSeconds(world);
            if (!Number.isFinite(nowSec)) {
                return;
            }
            ensureWorldState(world.toString());
            if (roleDealerPtr.add(OFF.roleDealerActivePlayersNum).readS32() < 1) {
                resetWaitState();
                return;
            }
            if (lastSeatAtSec < 0.0) {
                lastSeatAtSec = nowSec - PREP_WAIT_SEC;
            }
            lastPollAtSec = nowSec;
            tryStartMatchWithoutPoker(world, roleDealerPtr, nowSec);
        } catch (e) {}
    }

    /**
     * ADH_RoleDealer::DealPlayerIn 入口フック。
     * 新規プレイヤーの着席を検知するたびに最終着席時刻を更新し、待機タイマーを 10 秒にリセットする。
     * @param {NativePointer[]} args - (this: ADH_RoleDealer*, Player: APawn*)。
     */
    function onRoleDealerDealPlayerInEnter(args) {
        try {
            var dealer = args[0];
            var pawn = args[1];
            if (!dealer || dealer.isNull() || !pawn || pawn.isNull()) {
                return;
            }
            if (isPendingKill(dealer) || isPendingKill(pawn)) {
                return;
            }
            if (dealer.add(OFF.roleDealerGameEnded).readU8() !== 0) {
                return;
            }
            if (dealer.add(OFF.actorRole).readU8() !== ROLE_AUTHORITY) {
                return;
            }
            if (!isA(pawn, getDHLobbyPawnClass()) || isPawnInActivePlayers(dealer, pawn)) {
                return;
            }
            var world = gWorldPtr.readPointer();
            if (world.isNull() || isPendingKill(world)) {
                return;
            }
            var nowSec = getWorldTimeSeconds(world);
            if (!Number.isFinite(nowSec)) {
                return;
            }
            ensureWorldState(world.toString());
            var currentSeatedCount = dealer.add(OFF.roleDealerActivePlayersNum).readS32();
            var hadPreviousSeat = lastSeatAtSec >= 0.0 && currentSeatedCount > 0;
            var nextSeatedCount = currentSeatedCount + 1;
            lastSeatAtSec = nowSec;
            waitExpiredAtSec = -1.0;
            lastConnectingCount = 0;
            lastPollAtSec = nowSec;
            pendingTimerReset = true;
            if (hadPreviousSeat) {
                logEvent('追加の着席を検知したため開局待機タイマーを10秒に更新しました (着席=' + nextSeatedCount + ')');
            } else {
                logEvent('着席を検知したため開局待機タイマー(10秒)を開始しました (着席=' + nextSeatedCount + ')');
            }
        } catch (e) {}
    }

    /**
     * ADH_GameState::Tick 入口フック。
     * 着席後のタイマー同期と、最終着席から 10 秒経過後の開局判定を定期確認する。
     */
    function onGameStateTickEnter() {
        try {
            if (!pendingTimerReset && lastSeatAtSec < 0.0) {
                return;
            }
            var world = gWorldPtr.readPointer();
            if (world.isNull() || isPendingKill(world)) {
                resetWaitState();
                return;
            }
            ensureWorldState(world.toString());
            if (pendingTimerReset) {
                pendingTimerReset = false;
                syncPrepTimerAfterSeat(world);
            }
            if (lastSeatAtSec < 0.0) {
                return;
            }
            var nowSec = getWorldTimeSeconds(world);
            if (!Number.isFinite(nowSec)) {
                return;
            }
            if (lastPollAtSec >= 0.0 && (nowSec - lastPollAtSec) < POLL_INTERVAL_SEC) {
                return;
            }
            if ((nowSec - lastSeatAtSec) < (PREP_WAIT_SEC - PREP_WAIT_EPSILON_SEC)) {
                return;
            }
            lastPollAtSec = nowSec;
            tryStartMatchWithoutPoker(world, ptr(0), nowSec);
        } catch (e) {}
    }

    // ========================================================================
    // 3. フック適用（全フック onLeave 消費 0）
    // ========================================================================

    roleDealerStartRoundTrampoline = Interceptor.replaceFast(
        roleDealerStartRoundAddr,
        roleDealerStartRoundWrapper
    );

    Interceptor.attach(roleDealerDealPlayerInAddr, {
        onEnter: onRoleDealerDealPlayerInEnter
    });

    Interceptor.attach(gameStateTickAddr, {
        onEnter: onGameStateTickEnter
    });
})();
