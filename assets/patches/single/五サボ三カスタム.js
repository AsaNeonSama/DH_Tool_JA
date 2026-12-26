/**
 * 五サボ三カスタム
 * 傀儡の装備呪文を 5 枠構成とし、霊界歩き（スロット 3 / index 2）とドッペルゲンガー（スロット 4 / index 3）を
 * 原版 5 呪文時と同一位置に固定した上で、残り 3 空き枠（index 0, 1, 4）へプレイヤーがロビーで選択した呪文を
 * 選択順どおりに配置する。
 *
 * 検証済み根拠 (DreadHungerServer-Win64-Shipping.pdb / 逆アセンブリ):
 * - BP_DreadGameInstance::ThrallSpells (+0x440) の原版 5 要素順は
 *   [0:食人鬼召喚, 1:ホワイトアウト, 2:ドッペルゲンガー, 3:霊界歩き, 4:沈黙]。
 * - 全サボタージュ.js と同一の 5 呪文配置順 [0, 1, 3, 2, 4] において、
 *   index 2 が霊界歩き (ThrallSpells[3])、index 3 がドッペルゲンガー (ThrallSpells[2]) となる。
 * - クライアントのロビー選択呪文は ADH_PlayerController::SetEquippedSpellsFromSave (0xE4E0D0) ->
 *   ADH_PlayerState::SetEquippedSpells (0xE4E090) -> ADH_SpellManager::SetEquippedSpells (0xE81F00)
 *   へ選択順の TArray<TSubclassOf<UDH_TotemSpell>> として渡される。
 * - プレイヤー選択に霊界歩き・ドッペルゲンガーが含まれて重複した場合は重複を除外し、
 *   空いた枠を原版残り枠フォールバック [0:食人鬼召喚, 1:ホワイトアウト, 4:沈黙]（既配置除外）で補完して
 *   常に 5 枠構成・位置固定を維持する（再接続時の再適用も冪等）。
 * - 開幕沈黙.js 等の GameState 所有一時 SpellManager へ干渉しないよう Owner (+0xE0) が
 *   ADH_PlayerState 以外なら素通りする。
 */
(function () {
    'use strict';

    // ============================================================================
    // 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数
    // ============================================================================

    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var moduleBase = Module.findBaseAddress(MODULE_NAME);
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    // 5 呪文装備枠の構成（全サボタージュ原版 5 種順 [0, 1, 3, 2, 4] と完全一致）
    // スロット index 2 = 霊界歩き (ThrallSpells[3])、スロット index 3 = ドッペルゲンガー (ThrallSpells[2])
    var TARGET_EQUIPPED_COUNT = 5;
    var MIN_THRALL_SPELL_POOL = 5;
    var FIXED_SPIRIT_WALK_THRALL_INDEX = 3;
    var FIXED_DOPPELGANGER_THRALL_INDEX = 2;
    var FIXED_SPIRIT_WALK_SLOT = 2;
    var FIXED_DOPPELGANGER_SLOT = 3;
    var CUSTOM_EMPTY_SLOTS = [0, 1, 4];
    var FALLBACK_VANILLA_INDICES = [0, 1, 4];
    var MAX_READ_SPELLS = 64;
    var MAX_PLAYERS = 64;
    var ROLE_AUTHORITY = 3;

    var RVA = {
        GUObjectArray: 0x45C40C8,
        GWorld: 0x46ED420,
        UDH_GameInstance_GetInstance: 0xD93240,
        ADH_GameState_HandleMatchHasStarted: 0xD99080,
        ADH_SpellManager_SetEquippedSpells: 0xE81F00,
        ADH_PlayerState_GetPrivateStaticClass: 0xEED6B0,
        UDH_TotemSpell_GetPrivateStaticClass: 0xEF7CA0,
    };

    var OFFSETS = {
        UObject_InternalIndex: 0x0C,
        UObject_ClassPrivate: 0x10,
        UStruct_ChainArray: 0x30,
        UStruct_ChainDepth: 0x38,
        UClass_ClassDefaultObject: 0x118,
        AActor_Owner: 0xE0,
        AActor_Role: 0xF0,
        ADH_GameState_PlayerArray: 0x238,
        ADH_PlayerState_SpellManager: 0x488,
        UDH_GameInstance_ThrallSpells: 0x440,
        ADH_SpellManager_MaxSpells: 0x228,
        ADH_SpellManager_EquippedSpells: 0x288,
        UDH_TotemSpell_bDefault: 0x120,
        UDH_TotemSpell_bReleased: 0x121,
    };

    var GUObjectArray_ptr = moduleBase.add(RVA.GUObjectArray);
    var GWorld_ptr = moduleBase.add(RVA.GWorld);
    var ADH_SpellManager_SetEquippedSpells_addr = moduleBase.add(RVA.ADH_SpellManager_SetEquippedSpells);
    var ADH_GameState_HandleMatchHasStarted_addr = moduleBase.add(RVA.ADH_GameState_HandleMatchHasStarted);

    var UDH_GameInstance_GetInstance = new NativeFunction(
        moduleBase.add(RVA.UDH_GameInstance_GetInstance),
        'pointer',
        ['pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_SpellManager_SetEquippedSpells = new NativeFunction(
        ADH_SpellManager_SetEquippedSpells_addr,
        'void',
        ['pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_PlayerState_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_PlayerState_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var UDH_TotemSpell_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.UDH_TotemSpell_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );

    // 5 呪文 TArray 構築用再利用バッファ（ヘッダ 16B + ポインタ 5 件 = 56B）
    var spellListBuffer = Memory.alloc(16 + TARGET_EQUIPPED_COUNT * 8);

    var cachedPlayerStateClass = ptr(0);
    var cachedTotemSpellClass = ptr(0);
    var inSelfApply = false;
    var lastLoggedWorldKey = '';

    // ============================================================================
    // 2. ヘルパー関数・フックハンドラ定義
    // ============================================================================

    /**
     * 診断メッセージをランタイムログへ出力する。
     * @param {string} msg - 出力メッセージ。
     */
    function log(msg) {
        var line = '[五サボ三カスタム] ' + msg;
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
     * @returns {NativePointer} ADH_PlayerState の UClass ポインタ。
     */
    function getPlayerStateClass() {
        if (cachedPlayerStateClass.isNull()) {
            cachedPlayerStateClass = ADH_PlayerState_GetPrivateStaticClass();
        }
        return cachedPlayerStateClass;
    }

    /**
     * UDH_TotemSpell の静的 UClass ポインタをキャッシュ付きで取得する。
     * @returns {NativePointer} UDH_TotemSpell の UClass ポインタ。
     */
    function getTotemSpellClass() {
        if (cachedTotemSpellClass.isNull()) {
            cachedTotemSpellClass = UDH_TotemSpell_GetPrivateStaticClass();
        }
        return cachedTotemSpellClass;
    }

    /**
     * GUObjectArray を照合して対象 UObject が破棄待ち (PendingKill) または無効か判定する。
     * @param {NativePointer} objPtr - 検証対象 UObject ポインタ。
     * @returns {boolean} 無効または破棄待ちの場合 true。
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
     * @param {NativePointer} objPtr - 対象 UObject ポインタ。
     * @param {NativePointer} targetClassPtr - 判定基準の UClass ポインタ。
     * @returns {boolean} 継承関係を満たす場合 true。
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
     * 指定 UClass が基底 UClass のサブクラス（同一含む）であるか判定する。
     * @param {NativePointer} clsPtr - 判定対象 UClass ポインタ。
     * @param {NativePointer} baseClassPtr - 基底 UClass ポインタ。
     * @returns {boolean} サブクラスである場合 true。
     */
    function isSubclassOf(clsPtr, baseClassPtr) {
        if (!clsPtr || clsPtr.isNull() || !baseClassPtr || baseClassPtr.isNull()) {
            return false;
        }
        try {
            var baseDepth = baseClassPtr.add(OFFSETS.UStruct_ChainDepth).readS32();
            var clsDepth = clsPtr.add(OFFSETS.UStruct_ChainDepth).readS32();
            if (baseDepth < 0 || baseDepth > clsDepth) {
                return false;
            }
            var chainArray = clsPtr.add(OFFSETS.UStruct_ChainArray).readPointer();
            if (chainArray.isNull()) {
                return false;
            }
            return chainArray.add(baseDepth * 8).readPointer().equals(baseClassPtr.add(OFFSETS.UStruct_ChainArray));
        } catch (e) {
            return false;
        }
    }

    /**
     * TArray の要素数を取得する。
     * @param {NativePointer} tArrayPtr - TArray ポインタ。
     * @returns {number} 要素数。
     */
    function getArraySize(tArrayPtr) {
        if (!tArrayPtr || tArrayPtr.isNull()) {
            return 0;
        }
        return tArrayPtr.add(8).readS32();
    }

    /**
     * TArray 内の指定インデックス要素のアドレスを取得する。
     * @param {NativePointer} tArrayPtr - TArray ポインタ。
     * @param {number} elemSize - 1 要素あたりのバイト数。
     * @param {number} index - 要素インデックス。
     * @returns {NativePointer|null} 要素アドレス（範囲外時は null）。
     */
    function getArrayItemAddr(tArrayPtr, elemSize, index) {
        var arrNum = getArraySize(tArrayPtr);
        if (index < 0 || index >= arrNum) {
            return null;
        }
        var dataPtr = tArrayPtr.readPointer();
        if (dataPtr.isNull()) {
            return null;
        }
        return dataPtr.add(index * elemSize);
    }

    /**
     * スペルクラスが装備可能な有効 UDH_TotemSpell 派生クラスであるか検証する。
     * @param {NativePointer} spellCls - スペル UClass ポインタ。
     * @returns {boolean} 装備可能な場合 true。
     */
    function isEquippableSpellClass(spellCls) {
        if (!spellCls || spellCls.isNull() || isPendingKill(spellCls)) {
            return false;
        }
        if (!isSubclassOf(spellCls, getTotemSpellClass())) {
            return false;
        }
        var cdo = spellCls.add(OFFSETS.UClass_ClassDefaultObject).readPointer();
        if (cdo.isNull() || isPendingKill(cdo)) {
            return false;
        }
        var bDefault = cdo.add(OFFSETS.UDH_TotemSpell_bDefault).readU8();
        var bReleased = cdo.add(OFFSETS.UDH_TotemSpell_bReleased).readU8();
        return bDefault !== 0 || bReleased !== 0;
    }

    /**
     * GameInstance の ThrallSpells から固定枠（霊界歩き・ドッペルゲンガー）とフォールバック候補を解決する。
     * @param {NativePointer} contextObj - WorldContext となる UObject ポインタ。
     * @returns {{spiritWalk: NativePointer, doppelganger: NativePointer, fallbacks: NativePointer[], poolSize: number}|null}
     */
    function resolveFixedAndFallbackSpells(contextObj) {
        if (!contextObj || contextObj.isNull()) {
            return null;
        }
        var gameInstance = UDH_GameInstance_GetInstance(contextObj);
        if (gameInstance.isNull() || isPendingKill(gameInstance)) {
            return null;
        }
        var thrallSpells = gameInstance.add(OFFSETS.UDH_GameInstance_ThrallSpells);
        var size = getArraySize(thrallSpells);
        if (size < MIN_THRALL_SPELL_POOL || size > MAX_READ_SPELLS) {
            return null;
        }

        var swAddr = getArrayItemAddr(thrallSpells, 8, FIXED_SPIRIT_WALK_THRALL_INDEX);
        var dpAddr = getArrayItemAddr(thrallSpells, 8, FIXED_DOPPELGANGER_THRALL_INDEX);
        if (swAddr === null || dpAddr === null) {
            return null;
        }
        var spiritWalk = swAddr.readPointer();
        var doppelganger = dpAddr.readPointer();
        if (!isEquippableSpellClass(spiritWalk) || !isEquippableSpellClass(doppelganger)) {
            return null;
        }

        var fallbacks = [];
        var seen = new Set();
        seen.add(spiritWalk.toString());
        seen.add(doppelganger.toString());

        // 優先フォールバック: 原版残り枠 [0:食人鬼召喚, 1:ホワイトアウト, 4:沈黙]
        for (var i = 0; i < FALLBACK_VANILLA_INDICES.length; i++) {
            var fbAddr = getArrayItemAddr(thrallSpells, 8, FALLBACK_VANILLA_INDICES[i]);
            if (fbAddr === null) {
                continue;
            }
            var fbCls = fbAddr.readPointer();
            if (!isEquippableSpellClass(fbCls)) {
                continue;
            }
            var fbKey = fbCls.toString();
            if (!seen.has(fbKey)) {
                seen.add(fbKey);
                fallbacks.push(fbCls);
            }
        }
        // 万一原版枠が不足していた場合は残余の ThrallSpells から補完する
        for (var j = 0; j < size; j++) {
            var extraAddr = getArrayItemAddr(thrallSpells, 8, j);
            if (extraAddr === null) {
                continue;
            }
            var extraCls = extraAddr.readPointer();
            if (!isEquippableSpellClass(extraCls)) {
                continue;
            }
            var extraKey = extraCls.toString();
            if (!seen.has(extraKey)) {
                seen.add(extraKey);
                fallbacks.push(extraCls);
            }
        }

        return {
            spiritWalk: spiritWalk,
            doppelganger: doppelganger,
            fallbacks: fallbacks,
            poolSize: size,
        };
    }

    /**
     * プレイヤーが選択したスペル TArray から、固定枠 2 種（霊界歩き / ドッペルゲンガー）を
     * index 2 / 3 に維持しつつ、空き枠 [0, 1, 4] をプレイヤー選択順で埋めた 5 呪文列を構築する。
     * @param {NativePointer} incomingTArrayPtr - 入力の TArray<TSubclassOf<UDH_TotemSpell>>*。
     * @param {{spiritWalk: NativePointer, doppelganger: NativePointer, fallbacks: NativePointer[], poolSize: number}} fixedInfo - 固定枠およびフォールバック情報。
     * @returns {NativePointer[]|null} 構築済み 5 要素スペル配列（構築不可時は null）。
     */
    function buildFiveSlotLoadout(incomingTArrayPtr, fixedInfo) {
        var seen = new Set();
        seen.add(fixedInfo.spiritWalk.toString());
        seen.add(fixedInfo.doppelganger.toString());

        var customPicks = [];
        var incomingCount = getArraySize(incomingTArrayPtr);
        var cappedCount = incomingCount > MAX_READ_SPELLS ? MAX_READ_SPELLS : incomingCount;
        var incomingData = (cappedCount > 0 && incomingTArrayPtr && !incomingTArrayPtr.isNull())
            ? incomingTArrayPtr.readPointer()
            : ptr(0);

        if (!incomingData.isNull() && cappedCount > 0) {
            for (var i = 0; i < cappedCount; i++) {
                var spellCls = incomingData.add(i * 8).readPointer();
                if (!isEquippableSpellClass(spellCls)) {
                    continue;
                }
                var key = spellCls.toString();
                if (seen.has(key)) {
                    continue;
                }
                seen.add(key);
                customPicks.push(spellCls);
                if (customPicks.length >= CUSTOM_EMPTY_SLOTS.length) {
                    break;
                }
            }
        }

        // 重複除外または選択不足で 3 枠未満になった場合、原版残り枠フォールバックで補完
        for (var f = 0; f < fixedInfo.fallbacks.length && customPicks.length < CUSTOM_EMPTY_SLOTS.length; f++) {
            var fbCls = fixedInfo.fallbacks[f];
            var fbKey = fbCls.toString();
            if (seen.has(fbKey)) {
                continue;
            }
            seen.add(fbKey);
            customPicks.push(fbCls);
        }

        if (customPicks.length < CUSTOM_EMPTY_SLOTS.length) {
            return null;
        }

        var loadout = new Array(TARGET_EQUIPPED_COUNT);
        loadout[FIXED_SPIRIT_WALK_SLOT] = fixedInfo.spiritWalk;
        loadout[FIXED_DOPPELGANGER_SLOT] = fixedInfo.doppelganger;
        for (var s = 0; s < CUSTOM_EMPTY_SLOTS.length; s++) {
            loadout[CUSTOM_EMPTY_SLOTS[s]] = customPicks[s];
        }
        return loadout;
    }

    /**
     * 既に 5 枠かつ固定枠（index 2=霊界歩き, index 3=ドッペルゲンガー）で装備済みか判定する。
     * @param {NativePointer} equippedTArrayPtr - ADH_SpellManager::EquippedSpells ポインタ。
     * @param {{spiritWalk: NativePointer, doppelganger: NativePointer}} fixedInfo - 固定枠情報。
     * @returns {boolean} 既に 5 枠構成が適用済みなら true。
     */
    function isAlreadyFiveSlotLoadout(equippedTArrayPtr, fixedInfo) {
        if (getArraySize(equippedTArrayPtr) !== TARGET_EQUIPPED_COUNT) {
            return false;
        }
        var swSlot = getArrayItemAddr(equippedTArrayPtr, 8, FIXED_SPIRIT_WALK_SLOT);
        var dpSlot = getArrayItemAddr(equippedTArrayPtr, 8, FIXED_DOPPELGANGER_SLOT);
        if (swSlot === null || dpSlot === null) {
            return false;
        }
        return swSlot.readPointer().equals(fixedInfo.spiritWalk) &&
            dpSlot.readPointer().equals(fixedInfo.doppelganger);
    }

    /**
     * 再利用用の TArray バッファへ 5 呪文列を書き込む。
     * @param {NativePointer[]} spells - 5 要素のスペル UClass ポインタ配列。
     */
    function writeSpellListBuffer(spells) {
        var count = spells.length;
        spellListBuffer.writePointer(spellListBuffer.add(16));
        spellListBuffer.add(8).writeS32(count);
        spellListBuffer.add(12).writeS32(count);
        for (var i = 0; i < count; i++) {
            spellListBuffer.add(16 + 8 * i).writePointer(spells[i]);
        }
    }

    /**
     * ワールドごとに一度だけ適用モードログを出力する。
     * @param {number} poolSize - GameInstance::ThrallSpells 登録数。
     */
    function logActiveOnce(poolSize) {
        var world = GWorld_ptr.readPointer();
        var worldKey = ((!world || world.isNull()) ? 'none' : world.toString()) + ':' + poolSize;
        if (worldKey === lastLoggedWorldKey) {
            return;
        }
        lastLoggedWorldKey = worldKey;
        log('有効化完了 (ThrallSpells=' + poolSize + ') -> 固定枠[2:霊界歩き, 3:ドッペルゲンガー] + 空き枠[0, 1, 4]へプレイヤー選択3種を順配置');
    }

    /**
     * プレイヤー所有 SpellManager の SetEquippedSpells 引数を 5 枠構成（固定2＋カスタム3）へ差し替える。
     * @param {InvocationArguments} args - 関数引数（args[0]: ADH_SpellManager, args[1]: TArray*）。
     */
    function onSetEquippedSpellsEnter(args) {
        try {
            if (inSelfApply) {
                return;
            }
            var spellManager = args[0];
            if (!spellManager || spellManager.isNull() || isPendingKill(spellManager)) {
                return;
            }
            if (spellManager.add(OFFSETS.AActor_Role).readU8() !== ROLE_AUTHORITY) {
                return;
            }
            // 開幕沈黙.js 等の GameState 所有一時 SpellManager には干渉しない
            var owner = spellManager.add(OFFSETS.AActor_Owner).readPointer();
            if (owner.isNull() || isPendingKill(owner) || !isA(owner, getPlayerStateClass())) {
                return;
            }

            var fixedInfo = resolveFixedAndFallbackSpells(spellManager);
            if (!fixedInfo) {
                return;
            }

            var loadout = buildFiveSlotLoadout(args[1], fixedInfo);
            if (!loadout) {
                return;
            }

            spellManager.add(OFFSETS.ADH_SpellManager_MaxSpells).writeS32(TARGET_EQUIPPED_COUNT);
            writeSpellListBuffer(loadout);
            args[1] = spellListBuffer;
            logActiveOnce(fixedInfo.poolSize);
        } catch (e) {}
    }

    /**
     * 試合開始時のフォールバックとして、未変換プレイヤーの装備スペルを 5 枠構成へ再同期する。
     * @param {InvocationArguments} args - 関数引数（args[0]: ADH_GameState）。
     */
    function onMatchHasStartedEnter(args) {
        try {
            var gameState = args[0];
            if (!gameState || gameState.isNull() || isPendingKill(gameState)) {
                return;
            }
            var fixedInfo = resolveFixedAndFallbackSpells(gameState);
            if (!fixedInfo) {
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
                if (sm.isNull() || isPendingKill(sm)) {
                    continue;
                }
                if (sm.add(OFFSETS.AActor_Role).readU8() !== ROLE_AUTHORITY) {
                    continue;
                }
                var equippedPtr = sm.add(OFFSETS.ADH_SpellManager_EquippedSpells);
                if (isAlreadyFiveSlotLoadout(equippedPtr, fixedInfo)) {
                    continue;
                }
                var loadout = buildFiveSlotLoadout(equippedPtr, fixedInfo);
                if (!loadout) {
                    continue;
                }
                sm.add(OFFSETS.ADH_SpellManager_MaxSpells).writeS32(TARGET_EQUIPPED_COUNT);
                writeSpellListBuffer(loadout);
                inSelfApply = true;
                try {
                    ADH_SpellManager_SetEquippedSpells(sm, spellListBuffer);
                } finally {
                    inSelfApply = false;
                }
            }
            logActiveOnce(fixedInfo.poolSize);
        } catch (e) {}
    }

    // ============================================================================
    // 3. 初期化・フック適用
    // ============================================================================

    spellListBuffer.writePointer(spellListBuffer.add(16));
    spellListBuffer.add(8).writeS32(0);
    spellListBuffer.add(12).writeS32(0);

    // 1) ADH_SpellManager::SetEquippedSpells (0xE81F00) フック (onEnter のみ・onLeave 消費 0)
    Interceptor.attach(ADH_SpellManager_SetEquippedSpells_addr, {
        onEnter: onSetEquippedSpellsEnter,
    });

    // 2) 試合開始時フォールバック (onEnter のみ・onLeave 消費 0)
    Interceptor.attach(ADH_GameState_HandleMatchHasStarted_addr, {
        onEnter: onMatchHasStartedEnter,
    });

    log('初期化完了 (5枠固定: [2:霊界歩き, 3:ドッペルゲンガー] + プレイヤー選択3種を [0, 1, 4] へ順配置)');
})();
