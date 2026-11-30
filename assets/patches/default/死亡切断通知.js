/**
 * @file 死亡・切断通知パッチ（デフォルト自動注入）。
 * プレイヤーの死亡および回線切断を検知し、接続中の全プレイヤーへ日本語通知を送信する。
 * FText 生成には const FString& コピー版（0x10964E0）とデストラクタ（0x75CB30）を使用し、
 * RPC 経由の UAF 文字化けおよびメモリリークを防止する。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・オフセット・ネイティブ関数・状態変数
    // ========================================================================
    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var serverModule = Process.findModuleByName(MODULE_NAME);
    var moduleBase = serverModule ? serverModule.base : null;
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    // 通知機能の有効／無効設定（true: 有効 / false: 無効）
    var CONFIG = {
        deadNotice: false,
        disconnectedNotice: true
    };

    var PLAYER_STATE_INACTIVE_MASK = 0x20;
    var MAX_PLAYER_ARRAY = 64;

    var ROLE_NAMES = {
        1: '船長',
        2: 'エンジニア',
        3: '猟師',
        4: '船の料理人',
        5: '航海士',
        6: '牧師',
        7: 'イギリス海兵',
        8: '医師'
    };

    var RVA = {
        GWorld: 0x46ED420,
        GUObjectArray: 0x45C40C8,
        FText_FromString: 0x10964E0,
        FText_Dtor: 0x75CB30,
        ADH_PlayerController_ReceiveThrallMessage: 0xEE7810,
        APlayerController_GetPrivateStaticClass: 0x2AA84E0,
        ADH_PlayerState_SetIsDead: 0xE4E700,
        ADH_PlayerState_SetIsDisconnected: 0xE4E770
    };

    var OFFSETS = {
        uObjectInternalIndex: 0x0C,
        uObjectClassPrivate: 0x10,
        uStructChainArray: 0x30,
        uStructChainDepth: 0x38,
        uObjectArrayObjects: 0x10,
        uObjectArrayNumElements: 0x24,
        uObjectArrayNumChunks: 0x2C,
        worldAuthorityGameMode: 0x118,
        gameModeGameState: 0x280,
        gameStatePlayerArray: 0x238,
        playerStateOwnerController: 0xE0,
        playerStateFlags: 0x22A,
        playerStateIsDisconnected: 0x571,
        playerStateSelectedRole: 0x590,
        playerStateDeathCount: 0x630,
        roleDataIndex: 0x58
    };

    var gWorldPtr = moduleBase.add(RVA.GWorld);
    var gUObjectArrayPtr = moduleBase.add(RVA.GUObjectArray);
    var setIsDeadAddr = moduleBase.add(RVA.ADH_PlayerState_SetIsDead);
    var setIsDisconnectedAddr = moduleBase.add(RVA.ADH_PlayerState_SetIsDisconnected);

    // FNamePool 汚染および FString&& ムーブ由来 UAF（0x10963B0）回避のため const FString& 版を使用
    var FText_FromString = new NativeFunction(
        moduleBase.add(RVA.FText_FromString),
        'pointer',
        ['pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var FText_Dtor = new NativeFunction(
        moduleBase.add(RVA.FText_Dtor),
        'void',
        ['pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_PlayerController_ReceiveThrallMessage = new NativeFunction(
        moduleBase.add(RVA.ADH_PlayerController_ReceiveThrallMessage),
        'void',
        ['pointer', 'pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var APlayerController_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.APlayerController_GetPrivateStaticClass),
        'pointer',
        [],
        { abi: 'win64', exceptions: 'propagate' }
    );

    var cachedPlayerControllerClass = ptr(0);

    // ========================================================================
    // 2. 補助関数・フックハンドラ
    // ========================================================================

    /**
     * APlayerController の UClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} APlayerController の StaticClass ポインタ。
     */
    function getPlayerControllerClass() {
        if (cachedPlayerControllerClass.isNull()) {
            cachedPlayerControllerClass = APlayerController_GetPrivateStaticClass();
        }
        return cachedPlayerControllerClass;
    }

    /**
     * UObject が指定した UClass のインスタンス（派生含む）か判定する。
     * @param {NativePointer} objPtr - 判定対象の UObject ポインタ。
     * @param {NativePointer} targetClassPtr - 期待する UClass ポインタ。
     * @returns {boolean} 派生関係を満たす場合は true。
     */
    function isA(objPtr, targetClassPtr) {
        if (!objPtr || objPtr.isNull() || !targetClassPtr || targetClassPtr.isNull()) {
            return false;
        }
        try {
            var objClass = objPtr.add(OFFSETS.uObjectClassPrivate).readPointer();
            if (objClass.isNull()) {
                return false;
            }
            var targetDepth = targetClassPtr.add(OFFSETS.uStructChainDepth).readS32();
            var objDepth = objClass.add(OFFSETS.uStructChainDepth).readS32();
            if (targetDepth < 0 || targetDepth > objDepth) {
                return false;
            }
            var chainArray = objClass.add(OFFSETS.uStructChainArray).readPointer();
            if (chainArray.isNull()) {
                return false;
            }
            return chainArray.add(targetDepth * 8).readPointer().equals(targetClassPtr.add(OFFSETS.uStructChainArray));
        } catch (e) {
            return false;
        }
    }

    /**
     * GUObjectArray を参照し、対象 UObject が無効または PendingKill 状態か判定する。
     * @param {NativePointer} objPtr - 確認対象の UObject ポインタ。
     * @returns {boolean} 無効または破棄予定の場合は true。
     */
    function isPendingKill(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return true;
        }
        try {
            var internalIndex = objPtr.add(OFFSETS.uObjectInternalIndex).readS32();
            var numElements = gUObjectArrayPtr.add(OFFSETS.uObjectArrayNumElements).readS32();
            if (internalIndex < 0 || internalIndex >= numElements) {
                return true;
            }
            var objectsPtr = gUObjectArrayPtr.add(OFFSETS.uObjectArrayObjects).readPointer();
            if (objectsPtr.isNull()) {
                return true;
            }
            var numChunks = gUObjectArrayPtr.add(OFFSETS.uObjectArrayNumChunks).readS32();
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
     * 現在のワールドから GameState ポインタを取得する。
     * @returns {NativePointer} 有効な GameState ポインタ、取得不可時は NULL。
     */
    function getGameState() {
        var world = gWorldPtr.readPointer();
        if (world.isNull() || isPendingKill(world)) {
            return ptr(0);
        }
        var authorityGameMode = world.add(OFFSETS.worldAuthorityGameMode).readPointer();
        if (authorityGameMode.isNull() || isPendingKill(authorityGameMode)) {
            return ptr(0);
        }
        return authorityGameMode.add(OFFSETS.gameModeGameState).readPointer();
    }

    /**
     * JavaScript 文字列から UE4 FText を生成する（呼び出し側で FText_Dtor を実行すること）。
     * @param {string} text - 変換する文字列。
     * @returns {NativePointer} 確保した FText バッファのポインタ。
     */
    function createFTextFromString(text) {
        var fTextPtr = Memory.alloc(24);
        var capacityChars = text.length + 3;
        var fStringPtr = Memory.alloc(16 + capacityChars * 2);
        fStringPtr.writePointer(fStringPtr.add(16));
        fStringPtr.add(8).writeU32(text.length + 1);
        fStringPtr.add(12).writeU32(capacityChars);
        fStringPtr.add(16).writeUtf16String(text);
        FText_FromString(fTextPtr, fStringPtr);
        return fTextPtr;
    }

    /**
     * 指定した PlayerController へ通知メッセージを送信し、生成した FText を確実に破棄する。
     * @param {NativePointer} playerController - 送信先 ADH_PlayerController ポインタ。
     * @param {string} message - 表示する通知テキスト。
     * @param {NativePointer} soundPtr - 再生するサウンドアセット（不要時は NULL）。
     */
    function sendThrallMessage(playerController, message, soundPtr) {
        if (playerController.isNull() || isPendingKill(playerController)) {
            return;
        }
        try {
            var fTextMessage = createFTextFromString(message);
            try {
                ADH_PlayerController_ReceiveThrallMessage(playerController, fTextMessage, soundPtr);
            } finally {
                FText_Dtor(fTextMessage);
            }
        } catch (e) {}
    }

    /**
     * TArray の要素数を読み取る。
     * @param {NativePointer} tArrayPtr - 対象 TArray のポインタ。
     * @returns {number} 要素数。
     */
    function getArraySize(tArrayPtr) {
        if (tArrayPtr.isNull()) {
            return 0;
        }
        return tArrayPtr.add(8).readU32();
    }

    /**
     * TArray 内の指定インデックス要素アドレスを取得する。
     * @param {NativePointer} tArrayPtr - 対象 TArray のポインタ。
     * @param {number} elemSize - 1 要素あたりのバイト数。
     * @param {number} index - 取得する要素インデックス。
     * @returns {NativePointer|null} 要素アドレス、範囲外時は null。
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
     * PlayerState から選択中ロールの日本語名称を取得する。
     * @param {NativePointer} playerState - 対象 ADH_PlayerState ポインタ。
     * @returns {string} 日本語ロール名（未解決時は '不明'）。
     */
    function getPlayerRoleName(playerState) {
        if (playerState.isNull() || isPendingKill(playerState)) {
            return '不明';
        }
        var selectedRole = playerState.add(OFFSETS.playerStateSelectedRole).readPointer();
        if (selectedRole.isNull() || isPendingKill(selectedRole)) {
            return '不明';
        }
        var roleIndex = selectedRole.add(OFFSETS.roleDataIndex).readU8();
        return ROLE_NAMES[roleIndex] || '不明';
    }

    /**
     * GameState から通知対象となる接続中 PlayerController の一覧を収集する。
     * @param {NativePointer} gameState - 対象 GameState ポインタ。
     * @returns {NativePointer[]} 通知送信先の PlayerController 配列。
     */
    function collectNotifiablePlayers(gameState) {
        if (gameState.isNull() || isPendingKill(gameState)) {
            return [];
        }
        var playerArray = gameState.add(OFFSETS.gameStatePlayerArray);
        var arrSize = getArraySize(playerArray);
        if (arrSize === 0 || arrSize > MAX_PLAYER_ARRAY) {
            return [];
        }
        var pcClass = getPlayerControllerClass();
        var matchingPlayers = [];
        for (var i = 0; i < arrSize; i++) {
            var entry = getArrayItemAddr(playerArray, 8, i);
            if (entry === null) {
                continue;
            }
            var playerState = entry.readPointer();
            if (playerState.isNull() || isPendingKill(playerState)) {
                continue;
            }
            if (playerState.add(OFFSETS.playerStateIsDisconnected).readU8() !== 0) {
                continue;
            }
            var playerController = playerState.add(OFFSETS.playerStateOwnerController).readPointer();
            if (!playerController.isNull() && !isPendingKill(playerController) && isA(playerController, pcClass)) {
                matchingPlayers.push(playerController);
            }
        }
        return matchingPlayers;
    }

    /**
     * プレイヤーの死亡通知を接続中の全プレイヤーへ配信する。
     * @param {NativePointer} playerState - 死亡した ADH_PlayerState ポインタ。
     */
    function sendDeathMessage(playerState) {
        if (playerState.isNull() || isPendingKill(playerState)) {
            return;
        }
        if ((playerState.add(OFFSETS.playerStateFlags).readU8() & PLAYER_STATE_INACTIVE_MASK) !== 0) {
            return;
        }
        var roleName = getPlayerRoleName(playerState);
        var deathCount = playerState.add(OFFSETS.playerStateDeathCount).readU32();
        var deathNews = (deathCount === 1)
            ? (roleName + ' があの世へ旅立ちました〜')
            : (roleName + ' が死亡しました');
        var controllers = collectNotifiablePlayers(getGameState());
        for (var i = 0; i < controllers.length; i++) {
            sendThrallMessage(controllers[i], deathNews, ptr(0));
        }
    }

    /**
     * プレイヤーの切断通知を接続中の全プレイヤーへ配信する。
     * @param {NativePointer} playerState - 切断した ADH_PlayerState ポインタ。
     */
    function sendDisconnectedMessage(playerState) {
        if (playerState.isNull() || isPendingKill(playerState)) {
            return;
        }
        if ((playerState.add(OFFSETS.playerStateFlags).readU8() & PLAYER_STATE_INACTIVE_MASK) !== 0) {
            return;
        }
        var roleName = getPlayerRoleName(playerState);
        var disconnectedNews = roleName + ' がゲームから切断されました!';
        var controllers = collectNotifiablePlayers(getGameState());
        for (var i = 0; i < controllers.length; i++) {
            sendThrallMessage(controllers[i], disconnectedNews, ptr(0));
        }
    }

    /**
     * ADH_PlayerState::SetIsDead 入口フック。死亡フラグ成立時に死亡通知を発信する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: PlayerState*, args[1]: bool）。
     */
    function onSetIsDeadEnter(args) {
        try {
            var playerState = args[0];
            if (!playerState || playerState.isNull()) {
                return;
            }
            var deadFlag = args[1].toInt32() & 1;
            if (deadFlag) {
                sendDeathMessage(playerState);
            }
        } catch (e) {}
    }

    /**
     * ADH_PlayerState::SetIsDisconnected 入口フック。未切断から切断への遷移時のみ通知する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: PlayerState*, args[1]: bool）。
     */
    function onSetIsDisconnectedEnter(args) {
        try {
            var playerState = args[0];
            if (!playerState || playerState.isNull() || isPendingKill(playerState)) {
                return;
            }
            var discFlag = args[1].toInt32() & 1;
            if (!discFlag || playerState.add(OFFSETS.playerStateIsDisconnected).readU8() !== 0) {
                return;
            }
            sendDisconnectedMessage(playerState);
        } catch (e) {}
    }

    // ========================================================================
    // 3. フック登録・初期化処理
    // ========================================================================
    if (CONFIG.deadNotice) {
        Interceptor.attach(setIsDeadAddr, {
            onEnter: onSetIsDeadEnter
        });
    }

    if (CONFIG.disconnectedNotice) {
        Interceptor.attach(setIsDisconnectedAddr, {
            onEnter: onSetIsDisconnectedEnter
        });
    }
})();
