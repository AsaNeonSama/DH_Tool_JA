/**
 * スペルチャージ無限
 * 原版5種およびカスタムスペル全種に対応し、詠唱・死亡時のクールダウンを完全ゼロ化して即座にフルチャージへ復帰させる。
 *
 * 検証済み根拠 (DreadHungerServer-Win64-Shipping.pdb / 逆アセンブリ):
 * - ADH_SpellManager::CastSpell(inner) (0xE634F0) の引数は args[0]=WorldContext, args[1]=SpellManager, args[2]=SpellType。
 * - ADH_SpellManager::ResetSpellCooldown (0xE80390) が SpellCooldowns (+0x2A8) へ ServerUsedTime を記録する唯一の詠唱経路 (0xE638B0)。
 * - ADH_SpellManager::ResetSpells (0xE80500) が死亡時 (OnPawnDied 0xE4405E) に全装備スペルをクールダウン化しチャージを 0 に戻す。
 * - ADH_PlayerState::ClearSpellCooldowns (0xE30040) と同じく TArray<FSpellCooldown>::ResizeTo (0x768CF0) で空配列化すると、
 *   サーバー・クライアント双方で GetTimeSinceLastCast (0xE71670) -> 0.0f / GetSpellCooldown (0xE70F30) -> 0.0f となり、
 *   CooldownTime=300s やクライアント時刻差・slomo 下でも確実にクールダウンが 0 になる。
 * - 開幕沈黙.js 等の GameState 所有一時 SpellManager に干渉しないよう Owner (+0xE0) が ADH_PlayerState の個体のみ対象とする。
 */
(function () {
    'use strict';

    // ============================================================================
    // 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数・コールバック定義
    // ============================================================================

    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var moduleBase = Module.findBaseAddress(MODULE_NAME);
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    var FULL_SPELL_CHARGE = 1.0;
    var MAX_PENDING_JOBS = 128;
    var MAX_COOLDOWN_ENTRIES = 256;
    var MAX_PLAYERS = 64;
    var ROLE_AUTHORITY = 3;

    var RVA = {
        GUObjectArray: 0x45C40C8,
        GWorld: 0x46ED420,
        TArray_FSpellCooldown_ResizeTo: 0x768CF0,
        ADH_HumanCharacter_AddStartingInventory: 0xD46F10,
        ADH_GameState_HandleMatchHasStarted: 0xD99080,
        ADH_GameState_Tick: 0xDAD420,
        ADH_SpellManager_CastSpell: 0xE634F0,
        ADH_SpellManager_ResetSpellCooldown: 0xE80390,
        ADH_SpellManager_ResetSpells: 0xE80500,
        ADH_SpellManager_SetEquippedSpells: 0xE81F00,
        ADH_SpellManager_SetSpellChargeLevel: 0xE82CC0,
        ADH_PlayerState_GetPrivateStaticClass: 0xEED6B0,
        ADH_SpellManager_GetPrivateStaticClass: 0xEF7340,
    };

    var OFFSETS = {
        UObject_InternalIndex: 0x0C,
        UObject_ClassPrivate: 0x10,
        UObject_NamePrivate: 0x18,
        UStruct_ChainArray: 0x30,
        UStruct_ChainDepth: 0x38,
        AActor_Owner: 0xE0,
        AActor_Role: 0xF0,
        UWorld_TimeSeconds: 0x598,
        ADH_GameState_PlayerArray: 0x238,
        APawn_PlayerState: 0x240,
        ADH_PlayerState_SpellManager: 0x488,
        ADH_SpellManager_CooldownMultiplier: 0x280,
        ADH_SpellManager_SpellChargeLevel: 0x284,
        ADH_SpellManager_SpellCooldowns: 0x2A8,
    };

    var GUObjectArray_ptr = moduleBase.add(RVA.GUObjectArray);
    var GWorld_ptr = moduleBase.add(RVA.GWorld);
    var ADH_SpellManager_ResetSpellCooldown_addr = moduleBase.add(RVA.ADH_SpellManager_ResetSpellCooldown);
    var ADH_SpellManager_ResetSpells_addr = moduleBase.add(RVA.ADH_SpellManager_ResetSpells);
    var ADH_SpellManager_CastSpell_addr = moduleBase.add(RVA.ADH_SpellManager_CastSpell);
    var ADH_SpellManager_SetEquippedSpells_addr = moduleBase.add(RVA.ADH_SpellManager_SetEquippedSpells);
    var ADH_HumanCharacter_AddStartingInventory_addr = moduleBase.add(RVA.ADH_HumanCharacter_AddStartingInventory);
    var ADH_GameState_HandleMatchHasStarted_addr = moduleBase.add(RVA.ADH_GameState_HandleMatchHasStarted);
    var ADH_GameState_Tick_addr = moduleBase.add(RVA.ADH_GameState_Tick);

    var TArray_FSpellCooldown_ResizeTo = new NativeFunction(
        moduleBase.add(RVA.TArray_FSpellCooldown_ResizeTo),
        'void',
        ['pointer', 'int32'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_SpellManager_SetSpellChargeLevel = new NativeFunction(
        moduleBase.add(RVA.ADH_SpellManager_SetSpellChargeLevel),
        'void',
        ['pointer', 'float'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_PlayerState_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_PlayerState_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_SpellManager_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_SpellManager_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );

    var cachedPlayerStateClass = ptr(0);
    var cachedSpellManagerClass = ptr(0);
    var origResetSpellCooldownPtr = null;
    var origResetSpellCooldown = null;
    var origResetSpellsPtr = null;
    var origResetSpells = null;

    // 詠唱完了後の次 Tick でチャージを 1.0f へ即時復帰させる GameThread キュー (UWorld::TimeSeconds 基準)
    var pendingSpellRestores = new Map();

    // QuickJS の GC によるトランポリン解放を防ぐため、トップレベルスコープで保持する
    var resetSpellCooldownCb = new NativeCallback(
        resetSpellCooldownHandler,
        'void',
        ['pointer', 'pointer'],
        'win64'
    );
    var resetSpellsCb = new NativeCallback(
        resetSpellsHandler,
        'void',
        ['pointer'],
        'win64'
    );
    var pinnedCallbacks = [resetSpellCooldownCb, resetSpellsCb];

    // ============================================================================
    // 2. ヘルパー関数・フックハンドラ定義
    // ============================================================================

    /**
     * 診断メッセージをランタイムログへ出力する。
     * @param {string} msg - 出力メッセージ
     */
    function log(msg) {
        var line = '[スペルチャージ無限] ' + msg;
        try {
            if (typeof send === 'function') {
                send(line);
                return;
            }
        } catch (e) {}
        try {
            console.log(line);
        } catch (e2) {}
    }

    /**
     * ADH_PlayerState の静的 UClass ポインタをキャッシュ付きで取得する。
     * @returns {NativePointer} ADH_PlayerState の UClass ポインタ
     */
    function getPlayerStateClass() {
        if (cachedPlayerStateClass.isNull()) {
            cachedPlayerStateClass = ADH_PlayerState_GetPrivateStaticClass();
        }
        return cachedPlayerStateClass;
    }

    /**
     * ADH_SpellManager の静的 UClass ポインタをキャッシュ付きで取得する。
     * @returns {NativePointer} ADH_SpellManager の UClass ポインタ
     */
    function getSpellManagerClass() {
        if (cachedSpellManagerClass.isNull()) {
            cachedSpellManagerClass = ADH_SpellManager_GetPrivateStaticClass();
        }
        return cachedSpellManagerClass;
    }

    /**
     * GUObjectArray を照合して対象 UObject が破棄待ち (PendingKill) または無効か判定する。
     * @param {NativePointer} objPtr - 検証対象 UObject ポインタ
     * @returns {boolean} 無効または破棄待ちの場合 true
     */
    function isPendingKill(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return true;
        }
        try {
            var internalIndex = objPtr.add(OFFSETS.UObject_InternalIndex).readS32();
            var numElements = GUObjectArray_ptr.add(0x24).readS32();
            if (internalIndex < 0 || internalIndex >= numElements) {
                return true;
            }
            var objectsPtr = GUObjectArray_ptr.add(0x10).readPointer();
            if (objectsPtr.isNull()) {
                return true;
            }
            var numChunks = GUObjectArray_ptr.add(0x2C).readS32();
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
     * UObject が指定 UClass のインスタンス（派生クラス含む）であるか判定する。
     * @param {NativePointer} objPtr - 対象 UObject ポインタ
     * @param {NativePointer} targetClassPtr - 判定基準の UClass ポインタ
     * @returns {boolean} 継承関係を満たす場合 true
     */
    function isA(objPtr, targetClassPtr) {
        if (!objPtr || objPtr.isNull() || !targetClassPtr || targetClassPtr.isNull()) {
            return false;
        }
        try {
            var objClass = objPtr.add(OFFSETS.UObject_ClassPrivate).readPointer();
            if (objClass.isNull()) {
                return false;
            }
            var targetDepth = targetClassPtr.add(OFFSETS.UStruct_ChainDepth).readS32();
            var objDepth = objClass.add(OFFSETS.UStruct_ChainDepth).readS32();
            if (targetDepth < 0 || targetDepth > objDepth) {
                return false;
            }
            var chainArray = objClass.add(OFFSETS.UStruct_ChainArray).readPointer();
            if (chainArray.isNull()) {
                return false;
            }
            return chainArray.add(targetDepth * 8).readPointer().equals(targetClassPtr.add(OFFSETS.UStruct_ChainArray));
        } catch (e) {
            return false;
        }
    }

    /**
     * ポインタが生存中の有効な ADH_SpellManager であるか検証する。
     * @param {NativePointer} smPtr - 対象ポインタ
     * @returns {boolean} 有効な SpellManager の場合 true
     */
    function isValidSpellManager(smPtr) {
        if (!smPtr || smPtr.isNull() || isPendingKill(smPtr)) {
            return false;
        }
        return isA(smPtr, getSpellManagerClass());
    }

    /**
     * 開幕沈黙.js 等の GameState 所有一時 SpellManager を除外し、実プレイヤーの SpellManager のみ許可する。
     * @param {NativePointer} smPtr - 対象 ADH_SpellManager ポインタ
     * @returns {boolean} サーバー権限を持つ実プレイヤーの SpellManager の場合 true
     */
    function isPlayerSpellManager(smPtr) {
        if (!isValidSpellManager(smPtr)) {
            return false;
        }
        if (smPtr.add(OFFSETS.AActor_Role).readU8() !== ROLE_AUTHORITY) {
            return false;
        }
        var owner = smPtr.add(OFFSETS.AActor_Owner).readPointer();
        if (owner.isNull() || isPendingKill(owner)) {
            return false;
        }
        return isA(owner, getPlayerStateClass());
    }

    /**
     * 現在の GWorld ポインタとゲーム内経過秒数 (UWorld::TimeSeconds) を取得する。
     * @returns {{world: NativePointer, worldKey: string, timeSeconds: number}} ワールド情報
     */
    function getWorldAndTime() {
        var world = GWorld_ptr.readPointer();
        if (!world || world.isNull()) {
            return { world: ptr(0), worldKey: '', timeSeconds: 0.0 };
        }
        var t = world.add(OFFSETS.UWorld_TimeSeconds).readFloat();
        if (!Number.isFinite(t)) {
            t = 0.0;
        }
        return { world: world, worldKey: world.toString(), timeSeconds: t };
    }

    /**
     * TArray の要素数を取得する。
     * @param {NativePointer} tArrayPtr - TArray ポインタ
     * @returns {number} 要素数
     */
    function getArraySize(tArrayPtr) {
        if (!tArrayPtr || tArrayPtr.isNull()) {
            return 0;
        }
        return tArrayPtr.add(8).readS32();
    }

    /**
     * ADH_PlayerState::ClearSpellCooldowns (0xE30040) と同一手順で SpellCooldowns (+0x2A8) を完全消去する。
     * @param {NativePointer} spellManager - 対象 ADH_SpellManager ポインタ
     */
    function clearSpellCooldowns(spellManager) {
        if (!isPlayerSpellManager(spellManager)) {
            return;
        }
        // サーバー側判定の保険として CooldownMultiplier (+0x280) も 0.0f に固定する
        spellManager.add(OFFSETS.ADH_SpellManager_CooldownMultiplier).writeFloat(0.0);

        var cdArray = spellManager.add(OFFSETS.ADH_SpellManager_SpellCooldowns);
        var cdNum = cdArray.add(8).readS32();
        var cdMax = cdArray.add(12).readS32();
        if (cdNum < 0 || cdMax < 0 || cdNum > MAX_COOLDOWN_ENTRIES || cdMax > MAX_COOLDOWN_ENTRIES) {
            return;
        }
        if (cdNum !== 0 || cdMax !== 0) {
            cdArray.add(8).writeS32(0);
            if (cdMax !== 0) {
                TArray_FSpellCooldown_ResizeTo(cdArray, 0);
            }
        }
    }

    /**
     * クールダウンを完全消去し、スペルチャージ残量を 1.0f へ満タン復帰させる。
     * @param {NativePointer} spellManager - 対象 ADH_SpellManager ポインタ
     */
    function refillSpellManager(spellManager) {
        if (!isPlayerSpellManager(spellManager)) {
            return;
        }
        clearSpellCooldowns(spellManager);
        ADH_SpellManager_SetSpellChargeLevel(spellManager, FULL_SPELL_CHARGE);
    }

    /**
     * 次回ゲームスレッド Tick で実行するスペルチャージ復帰ジョブを登録・更新する。
     * @param {NativePointer} spellManager - 対象 ADH_SpellManager ポインタ
     */
    function enqueueSpellManagerRestore(spellManager) {
        if (!isPlayerSpellManager(spellManager)) {
            return;
        }
        var wt = getWorldAndTime();
        if (wt.world.isNull()) {
            return;
        }
        var smKey = spellManager.toString();
        var jobKey = wt.worldKey + '|' + smKey;
        var internalIndex = spellManager.add(OFFSETS.UObject_InternalIndex).readS32();
        var nameRaw = spellManager.add(OFFSETS.UObject_NamePrivate).readU64();

        var existing = pendingSpellRestores.get(jobKey);
        if (existing) {
            existing.internalIndex = internalIndex;
            existing.nameRaw = nameRaw;
            existing.dueTime = wt.timeSeconds;
            return;
        }
        if (pendingSpellRestores.size >= MAX_PENDING_JOBS) {
            return;
        }
        pendingSpellRestores.set(jobKey, {
            worldKey: wt.worldKey,
            spellManagerPtr: spellManager,
            spellManagerKey: smKey,
            internalIndex: internalIndex,
            nameRaw: nameRaw,
            dueTime: wt.timeSeconds,
        });
    }

    /**
     * GameState->PlayerArray から現在生存している全プレイヤーの SpellManager マップを構築する。
     * @param {NativePointer} gameState - ADH_GameState ポインタ
     * @returns {Map<string, NativePointer>} SpellManager ポインタ文字列 -> ポインタのマップ
     */
    function collectLiveSpellManagers(gameState) {
        var liveMap = new Map();
        if (!gameState || gameState.isNull()) {
            return liveMap;
        }
        var playerArray = gameState.add(OFFSETS.ADH_GameState_PlayerArray);
        var playerCount = getArraySize(playerArray);
        var dataPtr = playerArray.readPointer();
        if (dataPtr.isNull() || playerCount <= 0 || playerCount > MAX_PLAYERS) {
            return liveMap;
        }
        for (var i = 0; i < playerCount; i++) {
            var ps = dataPtr.add(i * 8).readPointer();
            if (ps.isNull() || isPendingKill(ps)) {
                continue;
            }
            var sm = ps.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
            if (!sm.isNull() && isPlayerSpellManager(sm)) {
                liveMap.set(sm.toString(), sm);
            }
        }
        return liveMap;
    }

    /**
     * 保留ジョブに対応する生存中の SpellManager ポインタを安全に解決する。
     * @param {Map<string, NativePointer>} liveMap - PlayerArray 由来 SpellManager マップ
     * @param {object} job - 保留ジョブ
     * @returns {NativePointer} 検証済み SpellManager ポインタ（無効時は NULL）
     */
    function resolveLiveSpellManager(liveMap, job) {
        if (!job || !job.spellManagerKey) {
            return ptr(0);
        }
        // 1) 通常プレイヤー: PlayerArray から取得済みのマップを O(1) 参照する
        var mapped = liveMap.get(job.spellManagerKey);
        if (mapped) {
            return mapped;
        }
        // 2) PlayerArray 外のプレイヤー SpellManager: 3点同一性 (ptr + InternalIndex + FName) で厳密検証する
        var candidate = job.spellManagerPtr;
        if (candidate && isPlayerSpellManager(candidate)) {
            var curIdx = candidate.add(OFFSETS.UObject_InternalIndex).readS32();
            var curNameRaw = candidate.add(OFFSETS.UObject_NamePrivate).readU64();
            if (curIdx === job.internalIndex && curNameRaw.equals(job.nameRaw)) {
                return candidate;
            }
        }
        return ptr(0);
    }

    /**
     * ADH_SpellManager::ResetSpellCooldown の置換ハンドラ。
     * プレイヤーの詠唱直後に発生するクールダウン登録を遮断し、次 Tick でのチャージ復帰を予約する。
     * @param {NativePointer} spellManager - ADH_SpellManager ポインタ
     * @param {NativePointer} spellType - スペル UClass ポインタ
     */
    function resetSpellCooldownHandler(spellManager, spellType) {
        try {
            if (isPlayerSpellManager(spellManager)) {
                clearSpellCooldowns(spellManager);
                enqueueSpellManagerRestore(spellManager);
                return;
            }
        } catch (e) {}
        if (origResetSpellCooldown !== null) {
            try {
                origResetSpellCooldown(spellManager, spellType);
            } catch (e2) {}
        }
    }

    /**
     * ADH_SpellManager::ResetSpells の置換ハンドラ。
     * 死亡時 (OnPawnDied) に全装備スペルへクールダウンが付与されチャージが 0 に戻るのを防止する。
     * @param {NativePointer} spellManager - ADH_SpellManager ポインタ
     */
    function resetSpellsHandler(spellManager) {
        try {
            if (isPlayerSpellManager(spellManager)) {
                refillSpellManager(spellManager);
                return;
            }
        } catch (e) {}
        if (origResetSpells !== null) {
            try {
                origResetSpells(spellManager);
            } catch (e2) {}
        }
    }

    /**
     * CastSpell 呼び出し時に保険としてチャージ復帰ジョブを予約する。
     * @param {InvocationArguments} args - 関数引数（args[1]: ADH_SpellManager）
     */
    function onCastSpellEnter(args) {
        try {
            var spellManager = args[1];
            if (isPlayerSpellManager(spellManager)) {
                enqueueSpellManagerRestore(spellManager);
            }
        } catch (e) {}
    }

    /**
     * 呪文装備更新時（途中傀儡化含む）に即座にチャージを満タン化しクールダウンを消去する。
     * @param {InvocationArguments} args - 関数引数（args[0]: ADH_SpellManager）
     */
    function onSetEquippedSpellsEnter(args) {
        try {
            var spellManager = args[0];
            if (isPlayerSpellManager(spellManager)) {
                refillSpellManager(spellManager);
            }
        } catch (e) {}
    }

    /**
     * 初期インベントリ付与時にプレイヤーの SpellManager を満タン化しクールダウンを消去する。
     * @param {InvocationArguments} args - 関数引数（args[0]: ADH_HumanCharacter）
     */
    function onAddStartingInventoryEnter(args) {
        try {
            var humanChar = args[0];
            if (!humanChar || humanChar.isNull() || isPendingKill(humanChar)) {
                return;
            }
            var playerState = humanChar.add(OFFSETS.APawn_PlayerState).readPointer();
            if (playerState.isNull() || isPendingKill(playerState)) {
                return;
            }
            var spellManager = playerState.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
            refillSpellManager(spellManager);
        } catch (e) {}
    }

    /**
     * 試合開始時に全プレイヤーの SpellManager を初期満タン化しクールダウンを消去する。
     * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
     */
    function onMatchHasStartedEnter(args) {
        try {
            var gameState = args[0];
            if (!gameState || gameState.isNull() || isPendingKill(gameState)) {
                return;
            }
            var playerArray = gameState.add(OFFSETS.ADH_GameState_PlayerArray);
            var playerCount = getArraySize(playerArray);
            var dataPtr = playerArray.readPointer();
            if (dataPtr.isNull() || playerCount <= 0 || playerCount > MAX_PLAYERS) {
                return;
            }
            for (var i = 0; i < playerCount; i++) {
                var ps = dataPtr.add(i * 8).readPointer();
                if (ps.isNull() || isPendingKill(ps)) {
                    continue;
                }
                var sm = ps.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
                refillSpellManager(sm);
            }
        } catch (e) {}
    }

    /**
     * GameThread Tick 上で待機中のチャージ復帰キューを UWorld::TimeSeconds 基準で安全に消費する。
     * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）
     */
    function onGameStateTickEnter(args) {
        try {
            if (pendingSpellRestores.size === 0) {
                return;
            }
            var gameState = args[0];
            var wt = getWorldAndTime();
            if (!gameState || gameState.isNull() || wt.world.isNull()) {
                pendingSpellRestores.clear();
                return;
            }
            var liveMap = collectLiveSpellManagers(gameState);
            var nextPending = new Map();
            for (var entry of pendingSpellRestores) {
                var jobKey = entry[0];
                var job = entry[1];
                if (job.worldKey !== wt.worldKey) {
                    continue;
                }
                if (wt.timeSeconds < job.dueTime) {
                    nextPending.set(jobKey, job);
                    continue;
                }
                var liveSm = resolveLiveSpellManager(liveMap, job);
                if (!liveSm.isNull()) {
                    refillSpellManager(liveSm);
                }
            }
            pendingSpellRestores = nextPending;
        } catch (e) {}
    }

    // ============================================================================
    // 3. フック適用
    // ============================================================================

    // 1) ADH_SpellManager::ResetSpellCooldown (0xE80390) を replaceFast (onLeave 消費 0)
    origResetSpellCooldownPtr = Interceptor.replaceFast(
        ADH_SpellManager_ResetSpellCooldown_addr,
        resetSpellCooldownCb
    );
    origResetSpellCooldown = new NativeFunction(
        origResetSpellCooldownPtr,
        'void',
        ['pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );

    // 2) ADH_SpellManager::ResetSpells (0xE80500) を replaceFast (onLeave 消費 0)
    origResetSpellsPtr = Interceptor.replaceFast(
        ADH_SpellManager_ResetSpells_addr,
        resetSpellsCb
    );
    origResetSpells = new NativeFunction(
        origResetSpellsPtr,
        'void',
        ['pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );

    // 3) ADH_SpellManager::CastSpell(inner) (0xE634F0) 保険フック (onEnter のみ)
    Interceptor.attach(ADH_SpellManager_CastSpell_addr, {
        onEnter: onCastSpellEnter,
    });

    // 4) 呪文装備時 (onEnter のみ)
    Interceptor.attach(ADH_SpellManager_SetEquippedSpells_addr, {
        onEnter: onSetEquippedSpellsEnter,
    });

    // 5) 初期装備付与時 (onEnter のみ)
    Interceptor.attach(ADH_HumanCharacter_AddStartingInventory_addr, {
        onEnter: onAddStartingInventoryEnter,
    });

    // 6) 試合開始時 (onEnter のみ)
    Interceptor.attach(ADH_GameState_HandleMatchHasStarted_addr, {
        onEnter: onMatchHasStartedEnter,
    });

    // 7) GameThread Tick (onEnter のみ)
    Interceptor.attach(ADH_GameState_Tick_addr, {
        onEnter: onGameStateTickEnter,
    });

    // pinnedCallbacks を参照保持して最適化除去を防ぐ
    if (pinnedCallbacks.length === 2) {
        log('初期化完了 (原版＋カスタムスペル対応: クールダウン完全ゼロ化 & 即時フルチャージ復帰)');
    }
})();
