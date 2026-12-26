/**
 * @file スペルチャージCDなし（バラエティ・特殊サーバー単体 MOD）。
 * 原版 5 種およびカスタムスペル全種に対応し、詠唱後・死亡後のクールダウンのみを完全ゼロ化する。
 * スペルチャージ残量（+0x284）は固定せず、原版どおりの消費・蓄積・死亡時リセットを維持する。
 *
 * 検証済み根拠 (DreadHungerServer-Win64-Shipping.pdb / 逆アセンブリ):
 * - ADH_SpellManager::ResetSpellCooldown (0xE80390) が SpellCooldowns (+0x2A8) へ ServerUsedTime を記録する唯一の詠唱経路 (0xE638B0)。
 * - ADH_SpellManager::ResetSpells (0xE80500) が死亡時 (OnPawnDied 0xE4405E) に全装備スペルへクールダウンを付与しチャージ (+0x284) を 0.0f に戻す。
 * - ADH_PlayerState::ClearSpellCooldowns (0xE30040) と同じく TArray<FSpellCooldown>::ResizeTo (0x768CF0) で空配列化すると、
 *   サーバー・クライアント双方で GetTimeSinceLastCast (0xE71670) -> 0.0f / GetSpellCooldown (0xE70F30) -> 0.0f となり、
 *   CooldownTime=540s やクライアント時刻差・slomo 下でも確実にクールダウンが 0 になる。
 * - 開幕沈黙.js 等の GameState 所有一時 SpellManager に干渉しないよう Owner (+0xE0) が ADH_PlayerState の個体のみ対象とする。
 */
(function () {
    'use strict';

    // ============================================================================
    // 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数・コールバック定義
    // ============================================================================

    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var serverModule = Process.findModuleByName(MODULE_NAME);
    var moduleBase = serverModule ? serverModule.base : null;
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    var MAX_COOLDOWN_ENTRIES = 256;
    var MAX_PLAYERS = 64;
    var ROLE_AUTHORITY = 3;

    var RVA = {
        GUObjectArray: 0x45C40C8,
        TArray_FSpellCooldown_ResizeTo: 0x768CF0,
        ADH_HumanCharacter_AddStartingInventory: 0xD46F10,
        ADH_GameState_HandleMatchHasStarted: 0xD99080,
        ADH_SpellManager_ResetSpellCooldown: 0xE80390,
        ADH_SpellManager_ResetSpells: 0xE80500,
        ADH_SpellManager_SetEquippedSpells: 0xE81F00,
        ADH_PlayerState_GetPrivateStaticClass: 0xEED6B0,
        ADH_SpellManager_GetPrivateStaticClass: 0xEF7340,
    };

    var OFFSETS = {
        UObject_InternalIndex: 0x0C,
        UObject_ClassPrivate: 0x10,
        UStruct_ChainArray: 0x30,
        UStruct_ChainDepth: 0x38,
        AActor_Owner: 0xE0,
        AActor_Role: 0xF0,
        ADH_GameState_PlayerArray: 0x238,
        APawn_PlayerState: 0x240,
        ADH_PlayerState_SpellManager: 0x488,
        ADH_SpellManager_CooldownMultiplier: 0x280,
        ADH_SpellManager_SpellChargeLevel: 0x284,
        ADH_SpellManager_SpellCooldowns: 0x2A8,
    };

    var GUObjectArray_ptr = moduleBase.add(RVA.GUObjectArray);
    var ADH_SpellManager_ResetSpellCooldown_addr = moduleBase.add(RVA.ADH_SpellManager_ResetSpellCooldown);
    var ADH_SpellManager_ResetSpells_addr = moduleBase.add(RVA.ADH_SpellManager_ResetSpells);
    var ADH_SpellManager_SetEquippedSpells_addr = moduleBase.add(RVA.ADH_SpellManager_SetEquippedSpells);
    var ADH_HumanCharacter_AddStartingInventory_addr = moduleBase.add(RVA.ADH_HumanCharacter_AddStartingInventory);
    var ADH_GameState_HandleMatchHasStarted_addr = moduleBase.add(RVA.ADH_GameState_HandleMatchHasStarted);

    var TArray_FSpellCooldown_ResizeTo = new NativeFunction(
        moduleBase.add(RVA.TArray_FSpellCooldown_ResizeTo),
        'void',
        ['pointer', 'int32'],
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
        var line = '[スペルチャージCDなし] ' + msg;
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
     * 開幕沈黙.js 等の GameState 所有一時 SpellManager を除外し、実プレイヤーの SpellManager のみ許可する。
     * @param {NativePointer} smPtr - 対象 ADH_SpellManager ポインタ
     * @returns {boolean} サーバー権限を持つ実プレイヤーの SpellManager の場合 true
     */
    function isPlayerSpellManager(smPtr) {
        if (!smPtr || smPtr.isNull() || isPendingKill(smPtr)) {
            return false;
        }
        if (!isA(smPtr, getSpellManagerClass())) {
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
     * ADH_SpellManager::ResetSpellCooldown の置換ハンドラ。
     * プレイヤー詠唱時のクールダウン登録のみを遮断し、スペルチャージ消費は原版どおり維持する。
     * @param {NativePointer} spellManager - ADH_SpellManager ポインタ
     * @param {NativePointer} spellType - スペル UClass ポインタ
     */
    function resetSpellCooldownHandler(spellManager, spellType) {
        try {
            if (isPlayerSpellManager(spellManager)) {
                clearSpellCooldowns(spellManager);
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
     * 死亡時 (OnPawnDied) のクールダウン付与のみを無効化し、チャージ残量リセット (0.0f) は原版どおり実行する。
     * @param {NativePointer} spellManager - ADH_SpellManager ポインタ
     */
    function resetSpellsHandler(spellManager) {
        try {
            if (isPlayerSpellManager(spellManager)) {
                clearSpellCooldowns(spellManager);
                spellManager.add(OFFSETS.ADH_SpellManager_SpellChargeLevel).writeFloat(0.0);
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
     * 呪文装備更新時（途中傀儡化含む）にクールダウン倍率とクールダウン配列を初期化する。
     * @param {InvocationArguments} args - 関数引数（args[0]: ADH_SpellManager）
     */
    function onSetEquippedSpellsEnter(args) {
        try {
            clearSpellCooldowns(args[0]);
        } catch (e) {}
    }

    /**
     * 初期インベントリ付与時にプレイヤーの SpellManager からクールダウンを消去する。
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
            clearSpellCooldowns(spellManager);
        } catch (e) {}
    }

    /**
     * 試合開始時に全プレイヤーの SpellManager からクールダウンを消去する。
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
                clearSpellCooldowns(sm);
            }
        } catch (e) {}
    }

    // ============================================================================
    // 3. フック適用（全フック onLeave 消費 0）
    // ============================================================================

    // 1) ADH_SpellManager::ResetSpellCooldown (0xE80390) を replaceFast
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

    // 2) ADH_SpellManager::ResetSpells (0xE80500) を replaceFast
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

    // 3) 呪文装備時 (onEnter のみ)
    Interceptor.attach(ADH_SpellManager_SetEquippedSpells_addr, {
        onEnter: onSetEquippedSpellsEnter,
    });

    // 4) 初期装備付与時 (onEnter のみ)
    Interceptor.attach(ADH_HumanCharacter_AddStartingInventory_addr, {
        onEnter: onAddStartingInventoryEnter,
    });

    // 5) 試合開始時 (onEnter のみ)
    Interceptor.attach(ADH_GameState_HandleMatchHasStarted_addr, {
        onEnter: onMatchHasStartedEnter,
    });

    // pinnedCallbacks を参照保持して最適化除去を防ぐ
    if (pinnedCallbacks.length === 2) {
        log('初期化完了 (原版＋カスタムスペル対応: クールダウン完全ゼロ化のみ / チャージ残量は原版維持)');
    }
})();
