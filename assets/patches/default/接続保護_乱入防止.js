/**
 * @file サーバー接続保護・開局名簿ガードパッチ（デフォルト自動注入）。
 * 以下の 4 つの保護機能を提供する:
 * 1. 開局メンバーホワイトリスト（乱入防止）: EnteringMap / WaitingToStart 中の認証参加者を継続記録し、
 *    RandomizeThralls / HandleMatchHasStarted（および MatchState 遷移フォールバック）で開局メンバーを確定して
 *    試合開始後の開局外プレイヤーによる途中乱入を拒否する。
 * 2. ゾンビ UNetConnection / 旧 Controller の事前整理: PreLogin / Login 時の同一 UID・同一 IP 旧接続と、
 *    FindInactivePlayer 入口での残存旧 Controller / 接続を破棄し、60 秒タイムアウト遅延による誤切断を防止する。
 * 3. AGameSession::AtCapacity バイパス: 開局メンバー再接続時の満員拒否を回避する。
 * 4. 10 秒空室 CloseServer タイマー（+0x478）の解除およびアクティブ接続残存時の誤終了抑止。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・オフセット・ネイティブ関数・状態変数・コールバック
    // ========================================================================
    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var serverModule = Process.findModuleByName(MODULE_NAME);
    var moduleBase = serverModule ? serverModule.base : null;
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    var NMT_LOGIN = 5;
    var NMT_JOIN_SPLIT = 10;
    var USOCK_CLOSED = 1;
    var CLIENT_LOGIN_STATE_CLEANED_UP = 4;
    var PLAYER_STATE_INACTIVE_MASK = 0x20;
    var MAX_PLAYER_ARRAY = 64;
    var MAX_CLIENT_CONNECTIONS = 128;
    var MAX_PRELOGIN_ADDR_CACHE = 128;
    var MAX_ADDRS_PER_NAME = 8;
    var REJECT_MID_MATCH_MESSAGE = 'Match already in progress.';
    var ZERO_16 = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    // PDB（DreadHungerServer-Win64-Shipping.pdb）で検証済みの RVA 一覧
    var RVA = {
        GWorld: 0x46ED420,
        GUObjectArray: 0x45C40C8,
        MatchState_EnteringMap: 0x46CD148,
        MatchState_WaitingToStart: 0x46CD2A0,
        MatchState_PokerGame: 0x4500DB0,
        MatchState_InProgress: 0x46CD2A8,
        MatchState_WaitingPostMatch: 0x46CD2B0,
        MatchState_LeavingMap: 0x46CD2B8,
        MatchState_Aborted: 0x46CD2C0,

        UWorld_NotifyControlMessage: 0x296D350,
        AGameModeBase_PreLogin: 0x25709B0,
        AGameSession_AtCapacity: 0x2556F70,
        ADH_GameMode_Login: 0xDA0700,
        AGameMode_PostLogin: 0x256FEB0,
        ADH_GameMode_FindInactivePlayer: 0xD8F900,
        ADH_GameMode_RandomizeThralls: 0xDA4620,
        ADH_GameMode_HandleMatchHasStarted: 0xD98A50,
        ADH_GameMode_CloseServer: 0xD89800,
        AGameMode_HasMatchEnded: 0x2568770,
        AGameModeBase_MustSpectate: 0x29EA330,

        UNetConnection_CleanUp: 0x2670DF0,
        FUniqueNetIdWrapper_ToString: 0x894480,
        FMemory_Free: 0x105DD50,
        FMemory_Realloc: 0x106C3D0,
        AActor_GetWorldTimerManager: 0x22DDC30,
        FTimerManager_FindTimer: 0x28F2D80,
        FTimerManager_InternalClearTimer: 0x28F6A00,

        APlayerState_GetPlayerName: 0x27CAED0,
        AActor_Destroy: 0x22D1D40,

        ADH_GameMode_GetPrivateStaticClass: 0xEB5E20,
        ADH_GameState_StaticClass: 0xEBE030,
        ADH_PlayerState_GetPrivateStaticClass: 0xEED6B0,
        APlayerController_GetPrivateStaticClass: 0x2AA84E0,
        ADH_PlayerController_GetPrivateStaticClass: 0xEE2F70
    };

    var OFF = {
        uObjectClassPrivate: 0x10,
        uObjectInternalIndex: 0x0C,
        uStructChainArray: 0x30,
        uStructChainDepth: 0x38,
        uObjectArrayObjects: 0x10,
        uObjectArrayNumElements: 0x24,
        uObjectArrayNumChunks: 0x2C,

        actorOwner: 0xE0,

        worldNetDriver: 0x38,

        netDriverClientConnections: 0x90,
        netConnPlayerController: 0x30,
        netConnOwningActor: 0x98,
        netConnState: 0x134,
        netConnPlayerId: 0x160,
        netConnClientLoginState: 0x1C8,

        gameModeGameState: 0x280,
        gameModeMatchState: 0x2C0,
        gameModeCloseServerTimerHandle: 0x478,

        gameStatePlayerArray: 0x238,
        gameStateExpectedPlayerIds: 0x420,

        controllerPlayerState: 0x228,
        playerControllerNetConnection: 0x418,
        dhControllerPlayerState: 0x658,

        playerStateFlags: 0x22A,
        playerStateSavedNetworkAddress: 0x240,
        playerStateUniqueId: 0x250,
        playerStateIsDisconnected: 0x571
    };

    // グローバル変数・フック対象アドレス
    var gWorldPtr = moduleBase.add(RVA.GWorld);
    var gUObjectArrayPtr = moduleBase.add(RVA.GUObjectArray);
    var matchStateEnteringMapPtr = moduleBase.add(RVA.MatchState_EnteringMap);
    var matchStateWaitingToStartPtr = moduleBase.add(RVA.MatchState_WaitingToStart);
    var matchStatePokerGamePtr = moduleBase.add(RVA.MatchState_PokerGame);
    var matchStateInProgressPtr = moduleBase.add(RVA.MatchState_InProgress);
    var matchStateWaitingPostMatchPtr = moduleBase.add(RVA.MatchState_WaitingPostMatch);
    var matchStateLeavingMapPtr = moduleBase.add(RVA.MatchState_LeavingMap);
    var matchStateAbortedPtr = moduleBase.add(RVA.MatchState_Aborted);

    var randomizeThrallsAddr = moduleBase.add(RVA.ADH_GameMode_RandomizeThralls);
    var handleMatchHasStartedAddr = moduleBase.add(RVA.ADH_GameMode_HandleMatchHasStarted);
    var notifyControlMessageAddr = moduleBase.add(RVA.UWorld_NotifyControlMessage);
    var preLoginAddr = moduleBase.add(RVA.AGameModeBase_PreLogin);
    var dhGameModeLoginAddr = moduleBase.add(RVA.ADH_GameMode_Login);
    var atCapacityAddr = moduleBase.add(RVA.AGameSession_AtCapacity);
    var postLoginAddr = moduleBase.add(RVA.AGameMode_PostLogin);
    var findInactivePlayerAddr = moduleBase.add(RVA.ADH_GameMode_FindInactivePlayer);
    var closeServerAddr = moduleBase.add(RVA.ADH_GameMode_CloseServer);

    // ネイティブ関数バインディング（Frida 16 単独実行互換のため exceptions: 'propagate' 明示）
    var UNetConnection_CleanUp = new NativeFunction(moduleBase.add(RVA.UNetConnection_CleanUp), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FUniqueNetIdWrapper_ToString = new NativeFunction(moduleBase.add(RVA.FUniqueNetIdWrapper_ToString), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FMemory_Free = new NativeFunction(moduleBase.add(RVA.FMemory_Free), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FMemory_Realloc = new NativeFunction(moduleBase.add(RVA.FMemory_Realloc), 'pointer', ['pointer', 'uint64', 'uint32'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_GetWorldTimerManager = new NativeFunction(moduleBase.add(RVA.AActor_GetWorldTimerManager), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FTimerManager_FindTimer = new NativeFunction(moduleBase.add(RVA.FTimerManager_FindTimer), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FTimerManager_InternalClearTimer = new NativeFunction(moduleBase.add(RVA.FTimerManager_InternalClearTimer), 'void', ['pointer', 'uint64'], { abi: 'win64', exceptions: 'propagate' });
    var AGameMode_HasMatchEnded = new NativeFunction(moduleBase.add(RVA.AGameMode_HasMatchEnded), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AGameModeBase_MustSpectate = new NativeFunction(moduleBase.add(RVA.AGameModeBase_MustSpectate), 'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var APlayerState_GetPlayerName = new NativeFunction(moduleBase.add(RVA.APlayerState_GetPlayerName), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_Destroy = new NativeFunction(moduleBase.add(RVA.AActor_Destroy), 'uint8', ['pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });

    var ADH_GameMode_StaticClass = new NativeFunction(moduleBase.add(RVA.ADH_GameMode_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_GameState_StaticClass = new NativeFunction(moduleBase.add(RVA.ADH_GameState_StaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerState_StaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PlayerState_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var APlayerController_StaticClass = new NativeFunction(moduleBase.add(RVA.APlayerController_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerController_StaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PlayerController_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });

    // 再利用スクラッチバッファ（ゲームスレッド専用）
    var scratchFStringBuf = Memory.alloc(16);

    // UClass ポインタキャッシュ（UE4 クラス初期化後に遅延解決）
    var cachedDHGameModeClass = ptr(0);
    var cachedDHGameStateClass = ptr(0);
    var cachedDHPlayerStateClass = ptr(0);
    var cachedPlayerControllerClass = ptr(0);
    var cachedDHPlayerControllerClass = ptr(0);

    // ゲームスレッド上の呼び出し状態
    var currentLoginConnection = ptr(0);
    var reconnectCapacityBypassDepth = 0;
    var isCleaningUpStaleConnection = false;

    // 開局名簿ホワイトリスト状態（ADH_GameMode インスタンス単位で管理）
    var lockedRosterGameMode = ptr(0);
    var matchRosterLocked = false;
    var preMatchSeenUids = new Set();
    var preMatchSeenNames = new Set();
    var preMatchSeenAddrsByName = new Map();
    var allowedUids = new Set();
    var allowedNames = new Set();
    var preLoginAddrByConn = new Map();

    // replaceFast 元の関数トランポリンおよび常駐 NativeCallback（GC 解放防止のためトップレベル固定）
    var dhGameModeLoginTrampoline = ptr(0);
    var dhGameModeLoginOrig = null;
    var closeServerTrampoline = ptr(0);
    var closeServerOrig = null;

    var dhGameModeLoginWrapper = new NativeCallback(
        handleDHGameModeLogin,
        'pointer',
        ['pointer', 'pointer', 'int32', 'pointer', 'pointer', 'pointer', 'pointer'],
        'win64'
    );
    var closeServerWrapper = new NativeCallback(
        handleCloseServer,
        'void',
        ['pointer'],
        'win64'
    );

    // ========================================================================
    // 2. 補助関数・フックハンドラ
    // ========================================================================

    /**
     * ログ出力用に制御文字を除去し、最大 48 文字へ切り詰める。
     * @param {string} value - 整形対象の文字列。
     * @returns {string} 整形後の文字列（無効時は '-'）。
     */
    function sanitizeLogValue(value) {
        if (!value || typeof value !== 'string') {
            return '-';
        }
        var cleaned = value.replace(/[\x00-\x1f\x7f]/g, ' ').trim();
        if (cleaned.length === 0) {
            return '-';
        }
        if (cleaned.length > 48) {
            return cleaned.slice(0, 45) + '...';
        }
        return cleaned;
    }

    /**
     * 文字列の FNV-1a 32 ビットハッシュを 8 桁 16 進文字列として返す。
     * @param {string} str - ハッシュ計算対象の文字列。
     * @returns {string} 8 桁の小文字 16 進ハッシュ値。
     */
    function fnv1a32Hex(str) {
        var hash = 0x811c9dc5;
        for (var i = 0; i < str.length; i++) {
            hash ^= str.charCodeAt(i);
            hash = (hash + ((hash << 1) + (hash << 4) + (hash << 7) + (hash << 8) + (hash << 24))) >>> 0;
        }
        var hex = hash.toString(16);
        while (hex.length < 8) {
            hex = '0' + hex;
        }
        return hex;
    }

    /**
     * 診断ログ用に正規化 UID をハッシュ化タグへ変換し、生 ID の露出を防ぐ。
     * @param {string} normalizedUid - 正規化済みの UniqueNetId 文字列。
     * @returns {string} 診断用タグ文字列。
     */
    function formatUidTag(normalizedUid) {
        if (!normalizedUid || typeof normalizedUid !== 'string' || normalizedUid.length === 0) {
            return 'empty';
        }
        var hasPipe = normalizedUid.indexOf('|') !== -1 ? 1 : 0;
        return 'ok#' + fnv1a32Hex(normalizedUid) + '(len=' + normalizedUid.length + ',pipe=' + hasPipe + ')';
    }

    /**
     * IP アドレス文字列からポート番号や IPv6 角括弧を除去し小文字へ正規化する。
     * @param {string} rawAddr - 生のネットワークアドレス文字列。
     * @returns {string} 正規化済みアドレス文字列。
     */
    function normalizeAddress(rawAddr) {
        if (!rawAddr || typeof rawAddr !== 'string') {
            return '';
        }
        var s = rawAddr.trim().toLowerCase();
        if (s.length === 0) {
            return '';
        }
        if (s.charAt(0) === '[') {
            var closeBracket = s.indexOf(']');
            if (closeBracket > 1) {
                return s.slice(1, closeBracket);
            }
        }
        var firstColon = s.indexOf(':');
        if (firstColon > 0 && s.indexOf(':', firstColon + 1) === -1) {
            return s.slice(0, firstColon);
        }
        return s;
    }

    /**
     * PreLogin で取得した正規化アドレスを接続ポインタに紐づけてキャッシュする。
     * @param {NativePointer} connPtr - UNetConnection ポインタ。
     * @param {string} normalizedAddr - 正規化済み IP アドレス。
     */
    function cachePreLoginAddress(connPtr, normalizedAddr) {
        if (connPtr.isNull() || normalizedAddr.length === 0) {
            return;
        }
        var key = connPtr.toString();
        if (!preLoginAddrByConn.has(key) && preLoginAddrByConn.size >= MAX_PRELOGIN_ADDR_CACHE) {
            preLoginAddrByConn.clear();
        }
        preLoginAddrByConn.set(key, normalizedAddr);
    }

    /**
     * 接続ポインタに紐づくキャッシュ済み PreLogin アドレスを取得する。
     * @param {NativePointer} connPtr - UNetConnection ポインタ。
     * @returns {string} キャッシュ済みアドレス（未登録時は空文字）。
     */
    function getCachedPreLoginAddress(connPtr) {
        if (connPtr.isNull()) {
            return '';
        }
        var val = preLoginAddrByConn.get(connPtr.toString());
        return typeof val === 'string' ? val : '';
    }

    /**
     * 診断イベントログをランチャーへ送信する。
     * @param {string} message - ログメッセージ本文。
     */
    function logEvent(message) {
        try {
            send(message);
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
     * ADH_GameState の StaticClass ポインタを取得する。
     * @returns {NativePointer} ADH_GameState の UClass ポインタ。
     */
    function getDHGameStateClass() {
        if (cachedDHGameStateClass.isNull()) {
            cachedDHGameStateClass = ADH_GameState_StaticClass();
        }
        return cachedDHGameStateClass;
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
     * APlayerController の StaticClass ポインタを取得する。
     * @returns {NativePointer} APlayerController の UClass ポインタ。
     */
    function getPlayerControllerClass() {
        if (cachedPlayerControllerClass.isNull()) {
            cachedPlayerControllerClass = APlayerController_StaticClass();
        }
        return cachedPlayerControllerClass;
    }

    /**
     * ADH_PlayerController の StaticClass ポインタを取得する。
     * @returns {NativePointer} ADH_PlayerController の UClass ポインタ。
     */
    function getDHPlayerControllerClass() {
        if (cachedDHPlayerControllerClass.isNull()) {
            cachedDHPlayerControllerClass = ADH_PlayerController_StaticClass();
        }
        return cachedDHPlayerControllerClass;
    }

    /**
     * UObject が指定した UClass（またはその派生クラス）に属するか判定する。
     * @param {NativePointer} objPtr - 判定対象 UObject ポインタ。
     * @param {NativePointer} targetClassPtr - 対象 UClass ポインタ。
     * @returns {boolean} 該当クラスの場合は true。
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
     * GUObjectArray を照合して対象 UObject が無効または PendingKill か判定する。
     * @param {NativePointer} objPtr - 判定対象 UObject ポインタ。
     * @returns {boolean} 無効または破棄予定の場合は true。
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
     * 所有権を奪わずに FString から UTF-16 文字列を読み取る。
     * @param {NativePointer} fstrPtr - FString 構造体のポインタ。
     * @returns {string} 読み取った文字列（無効時は空文字）。
     */
    function readFStringNonOwning(fstrPtr) {
        if (fstrPtr.isNull()) {
            return '';
        }
        var dataPtr = fstrPtr.readPointer();
        var num = fstrPtr.add(8).readS32();
        if (dataPtr.isNull() || num <= 1 || num >= 8192) {
            return '';
        }
        try {
            return dataPtr.readUtf16String(num - 1);
        } catch (e) {
            return '';
        }
    }

    /**
     * ネイティブ関数が書き込んだ FString を読み取り、内部バッファを FMemory::Free で解放する。
     * @param {NativePointer} fstrPtr - 戻り値用 FString バッファのポインタ。
     * @returns {string} 読み取った文字列。
     */
    function readAndFreeFString(fstrPtr) {
        var dataPtr = fstrPtr.readPointer();
        var num = fstrPtr.add(8).readS32();
        var out = '';
        try {
            if (!dataPtr.isNull() && num > 1 && num < 4096) {
                out = dataPtr.readUtf16String(num - 1);
            }
        } catch (e) {
            out = '';
        } finally {
            if (!dataPtr.isNull()) {
                FMemory_Free(dataPtr);
            }
        }
        return out;
    }

    /**
     * UE4 管理下の FString へ UTF-16 文字列を再確保して書き込む。
     * @param {NativePointer} fstrPtr - 書き込み先 FString ポインタ。
     * @param {string} text - 設定する文字列。
     */
    function writeUEFString(fstrPtr, text) {
        if (fstrPtr.isNull()) {
            return;
        }
        var oldData = fstrPtr.readPointer();
        var charCount = text.length + 1;
        var byteSize = charCount * 2;
        var newData = FMemory_Realloc(oldData, byteSize, 0);
        if (newData.isNull()) {
            return;
        }
        newData.writeUtf16String(text);
        fstrPtr.writePointer(newData);
        fstrPtr.add(8).writeS32(charCount);
        fstrPtr.add(12).writeS32(charCount);
    }

    /**
     * 接続オプション文字列（`?Name=...` 形式）から小文字正規化済みプレイヤー名を抽出する。
     * @param {NativePointer} optionsFStringPtr - Options FString のポインタ。
     * @returns {string} 正規化済みプレイヤー名（未指定時は空文字）。
     */
    function parseOptionName(optionsFStringPtr) {
        var raw = readFStringNonOwning(optionsFStringPtr);
        if (raw.length === 0) {
            return '';
        }
        var parts = raw.split('?');
        for (var i = 0; i < parts.length; i++) {
            var part = parts[i];
            var eq = part.indexOf('=');
            if (eq <= 0) {
                continue;
            }
            if (part.slice(0, eq).toLowerCase() === 'name') {
                var val = part.slice(eq + 1);
                try {
                    val = decodeURIComponent(val);
                } catch (e) {}
                return val.trim().toLowerCase();
            }
        }
        return '';
    }

    /**
     * 生の UniqueNetId 文字列をトリム・小文字化し、'invalid' を空文字へ正規化する。
     * @param {string} raw - 生の UID 文字列。
     * @returns {string} 正規化済み UID（無効時は空文字）。
     */
    function normalizeUidRaw(raw) {
        if (!raw || typeof raw !== 'string') {
            return '';
        }
        var trimmed = raw.trim();
        if (trimmed.length === 0) {
            return '';
        }
        var lower = trimmed.toLowerCase();
        if (lower === 'invalid') {
            return '';
        }
        return lower;
    }

    /**
     * FUniqueNetIdWrapper から正規化済み UID 文字列を取得する。
     * @param {NativePointer} uniqueIdWrapperPtr - FUniqueNetIdWrapper ポインタ。
     * @returns {string} 正規化済み UID（無効時は空文字）。
     */
    function getNormalizedUniqueIdString(uniqueIdWrapperPtr) {
        if (uniqueIdWrapperPtr.isNull()) {
            return '';
        }
        var sharedObj = uniqueIdWrapperPtr.add(8).readPointer();
        if (sharedObj.isNull()) {
            return '';
        }
        scratchFStringBuf.writeByteArray(ZERO_16);
        FUniqueNetIdWrapper_ToString(uniqueIdWrapperPtr, scratchFStringBuf);
        return normalizeUidRaw(readAndFreeFString(scratchFStringBuf));
    }

    /**
     * PlayerState から小文字正規化済みプレイヤー名を取得する。
     * @param {NativePointer} playerStatePtr - APlayerState ポインタ。
     * @returns {string} 正規化済みプレイヤー名。
     */
    function getNormalizedPlayerName(playerStatePtr) {
        if (playerStatePtr.isNull()) {
            return '';
        }
        scratchFStringBuf.writeByteArray(ZERO_16);
        APlayerState_GetPlayerName(playerStatePtr, scratchFStringBuf);
        return readAndFreeFString(scratchFStringBuf).trim().toLowerCase();
    }

    /**
     * 試合状態が開始前（EnteringMap または WaitingToStart）か判定する。
     * バニラ AGameMode::HasMatchStarted（0x25687E0）と同一基準で EnteringMap 中の空ロックを防ぐ。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @returns {boolean} 開始前状態なら true。
     */
    function isMatchPreStart(gameModePtr) {
        if (gameModePtr.isNull()) {
            return true;
        }
        var currentMatchState = gameModePtr.add(OFF.gameModeMatchState).readU64();
        if (currentMatchState.equals(matchStateEnteringMapPtr.readU64())) {
            return true;
        }
        if (currentMatchState.equals(matchStateWaitingToStartPtr.readU64())) {
            return true;
        }
        return false;
    }

    /**
     * 試合が既に終了しているか判定する。
     * @param {NativePointer} gameModePtr - AGameMode ポインタ。
     * @returns {boolean} 試合終了済みなら true。
     */
    function isMatchEnded(gameModePtr) {
        if (gameModePtr.isNull()) {
            return false;
        }
        return (AGameMode_HasMatchEnded(gameModePtr) & 1) !== 0;
    }

    /**
     * 診断ログ用に現在の MatchState を文字列表現へ変換する。
     * @param {NativePointer} gameModePtr - AGameMode ポインタ。
     * @returns {string} MatchState ラベル文字列。
     */
    function getMatchStateLabel(gameModePtr) {
        if (gameModePtr.isNull()) {
            return 'Unknown';
        }
        var current = gameModePtr.add(OFF.gameModeMatchState).readU64();
        if (current.equals(matchStateEnteringMapPtr.readU64())) {
            return 'EnteringMap';
        }
        if (current.equals(matchStateWaitingToStartPtr.readU64())) {
            return 'WaitingToStart';
        }
        if (current.equals(matchStatePokerGamePtr.readU64())) {
            return 'PokerGame';
        }
        if (current.equals(matchStateInProgressPtr.readU64())) {
            return 'InProgress';
        }
        if (current.equals(matchStateWaitingPostMatchPtr.readU64())) {
            return 'WaitingPostMatch';
        }
        if (current.equals(matchStateLeavingMapPtr.readU64())) {
            return 'LeavingMap';
        }
        if (current.equals(matchStateAbortedPtr.readU64())) {
            return 'Aborted';
        }
        if (isMatchEnded(gameModePtr)) {
            return 'Ended';
        }
        return 'Other';
    }

    /**
     * 指定した GameMode インスタンス向けに開局名簿状態を初期化する。
     * @param {NativePointer} gameModePtr - 新たに追跡する ADH_GameMode ポインタ。
     */
    function resetRosterState(gameModePtr) {
        lockedRosterGameMode = gameModePtr;
        matchRosterLocked = false;
        preMatchSeenUids.clear();
        preMatchSeenNames.clear();
        preMatchSeenAddrsByName.clear();
        allowedUids.clear();
        allowedNames.clear();
        preLoginAddrByConn.clear();
    }

    /**
     * GameMode インスタンスが切り替わっていた場合に開局名簿状態をリセットする。
     * @param {NativePointer} gameModePtr - 現在の ADH_GameMode ポインタ。
     */
    function ensureRosterGameMode(gameModePtr) {
        if (!lockedRosterGameMode.equals(gameModePtr)) {
            resetRosterState(gameModePtr);
        }
    }

    /**
     * 開局前（EnteringMap / WaitingToStart）に認証通過した参加者の UID・名前・IP を履歴へ記録する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {string} uid - 正規化済み UID。
     * @param {string} name - 正規化済みプレイヤー名。
     * @param {string} normalizedAddr - 正規化済み IP アドレス。
     */
    function recordPreMatchParticipant(gameModePtr, uid, name, normalizedAddr) {
        if (gameModePtr.isNull() || isPendingKill(gameModePtr) || !isA(gameModePtr, getDHGameModeClass())) {
            return;
        }
        ensureRosterGameMode(gameModePtr);
        if (matchRosterLocked || !isMatchPreStart(gameModePtr)) {
            return;
        }
        if (uid && uid.length > 0) {
            preMatchSeenUids.add(uid);
        }
        if (name && name.length > 0) {
            preMatchSeenNames.add(name);
            if (normalizedAddr && normalizedAddr.length > 0) {
                var addrSet = preMatchSeenAddrsByName.get(name);
                if (!addrSet) {
                    addrSet = new Set();
                    preMatchSeenAddrsByName.set(name, addrSet);
                }
                if (!addrSet.has(normalizedAddr) && addrSet.size < MAX_ADDRS_PER_NAME) {
                    addrSet.add(normalizedAddr);
                }
            }
        }
    }

    /**
     * 開局前履歴・PlayerArray・ExpectedPlayerIDs・有効な ClientConnections を和集合統合し、
     * 開局メンバーホワイトリストを確定・補完する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {string} reasonLabel - ログ出力用の確定契機ラベル。
     */
    function lockMatchRoster(gameModePtr, reasonLabel) {
        if (gameModePtr.isNull() || isPendingKill(gameModePtr) || !isA(gameModePtr, getDHGameModeClass())) {
            return;
        }
        ensureRosterGameMode(gameModePtr);

        var wasLocked = matchRosterLocked;
        var prevUidTotal = allowedUids.size;
        var prevNameTotal = allowedNames.size;
        matchRosterLocked = true;

        // 1. 開局前（EnteringMap / WaitingToStart）に認証通過した全参加者を和集合統合
        preMatchSeenUids.forEach(function (preUid) {
            allowedUids.add(preUid);
        });
        preMatchSeenNames.forEach(function (preName) {
            allowedNames.add(preName);
        });

        // 2. GameState->PlayerArray の全 PlayerState を統合
        var gameState = gameModePtr.add(OFF.gameModeGameState).readPointer();
        if (!gameState.isNull() && !isPendingKill(gameState)) {
            var arrPtr = gameState.add(OFF.gameStatePlayerArray);
            var dataPtr = arrPtr.readPointer();
            var count = arrPtr.add(8).readS32();
            if (!dataPtr.isNull() && count > 0 && count <= MAX_PLAYER_ARRAY) {
                for (var i = 0; i < count; i++) {
                    var ps = dataPtr.add(i * 8).readPointer();
                    if (ps.isNull() || isPendingKill(ps)) {
                        continue;
                    }
                    var psUid = getNormalizedUniqueIdString(ps.add(OFF.playerStateUniqueId));
                    if (psUid.length > 0) {
                        allowedUids.add(psUid);
                    }
                    var psName = getNormalizedPlayerName(ps);
                    if (psName.length > 0) {
                        allowedNames.add(psName);
                    }
                }
            }

            // 3. ADH_GameState::ExpectedPlayerIDs（+0x420）を統合
            if (isA(gameState, getDHGameStateClass())) {
                var expArrPtr = gameState.add(OFF.gameStateExpectedPlayerIds);
                var expData = expArrPtr.readPointer();
                var expCount = expArrPtr.add(8).readS32();
                if (!expData.isNull() && expCount > 0 && expCount <= MAX_PLAYER_ARRAY) {
                    for (var e = 0; e < expCount; e++) {
                        var expUid = normalizeUidRaw(readFStringNonOwning(expData.add(e * 16)));
                        if (expUid.length > 0) {
                            allowedUids.add(expUid);
                        }
                    }
                }
            }
        }

        // 4. マップ読込中の有効な UNetConnection も統合
        var world = gWorldPtr.readPointer();
        if (!world.isNull() && !isPendingKill(world)) {
            var netDriver = world.add(OFF.worldNetDriver).readPointer();
            if (!netDriver.isNull() && !isPendingKill(netDriver)) {
                var connsPtr = netDriver.add(OFF.netDriverClientConnections);
                var connData = connsPtr.readPointer();
                var connCount = connsPtr.add(8).readS32();
                var pcClass = getPlayerControllerClass();
                if (!connData.isNull() && connCount > 0 && connCount <= MAX_CLIENT_CONNECTIONS) {
                    for (var c = 0; c < connCount; c++) {
                        var conn = connData.add(c * 8).readPointer();
                        if (conn.isNull() || isPendingKill(conn)) {
                            continue;
                        }
                        var connState = conn.add(OFF.netConnState).readS32();
                        var loginState = conn.add(OFF.netConnClientLoginState).readS32();
                        if (connState === USOCK_CLOSED || loginState === CLIENT_LOGIN_STATE_CLEANED_UP) {
                            continue;
                        }
                        var connUid = getNormalizedUniqueIdString(conn.add(OFF.netConnPlayerId));
                        if (connUid.length > 0) {
                            allowedUids.add(connUid);
                        }
                        var connPC = conn.add(OFF.netConnPlayerController).readPointer();
                        if (!connPC.isNull() && !isPendingKill(connPC) && isA(connPC, pcClass)) {
                            var connPS = connPC.add(OFF.controllerPlayerState).readPointer();
                            if (!connPS.isNull() && !isPendingKill(connPS)) {
                                var connPSUid = getNormalizedUniqueIdString(connPS.add(OFF.playerStateUniqueId));
                                if (connPSUid.length > 0) {
                                    allowedUids.add(connPSUid);
                                }
                                var connPSName = getNormalizedPlayerName(connPS);
                                if (connPSName.length > 0) {
                                    allowedNames.add(connPSName);
                                }
                            }
                        }
                    }
                }
            }
        }

        var uidTotal = allowedUids.size;
        var nameTotal = allowedNames.size;
        var preUidTotal = preMatchSeenUids.size;
        if (!wasLocked) {
            logEvent(
                '[開局ロック] ' + (reasonLabel || '試合開始') +
                'により開局メンバーを確定しました (UID: ' + uidTotal + '件 / 名前: ' + nameTotal +
                '件 / 開局前履歴UID: ' + preUidTotal + '件 / State: ' + getMatchStateLabel(gameModePtr) + ')'
            );
        } else if (uidTotal > prevUidTotal || nameTotal > prevNameTotal) {
            logEvent(
                '[開局名簿統合] ' + (reasonLabel || '試合開始') +
                'で開局メンバーを補完しました (UID: ' + prevUidTotal + '->' + uidTotal +
                '件 / 名前: ' + prevNameTotal + '->' + nameTotal +
                '件 / State: ' + getMatchStateLabel(gameModePtr) + ')'
            );
        }
    }

    /**
     * 開局名簿による乱入制限が現在有効か判定し、開始済み未ロック時は即座に確定する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @returns {boolean} 制限適用中であれば true。
     */
    function isRosterEnforced(gameModePtr) {
        if (gameModePtr.isNull() || isPendingKill(gameModePtr) || !isA(gameModePtr, getDHGameModeClass())) {
            return false;
        }
        ensureRosterGameMode(gameModePtr);
        if (matchRosterLocked) {
            return true;
        }
        if (!isMatchPreStart(gameModePtr)) {
            lockMatchRoster(gameModePtr, 'MatchState遷移');
            return true;
        }
        return false;
    }

    /**
     * UID 不一致時の名前フォールバックによる再接続可否を判定する。
     * 別 IP で同名プレイヤーが接続中の場合はなりすましとして拒否し、
     * 切断済み一致・同一 IP ゾンビ一致・開局前同一 IP 履歴一致のみを許可する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {string} normalizedName - 正規化済みプレイヤー名。
     * @param {string} normalizedAddr - 正規化済み IP アドレス。
     * @returns {{allowed: boolean, matchedPS: NativePointer, reason: string, needsZombieCleanup: boolean}} 判定結果。
     */
    function findReconnectCandidateByName(gameModePtr, normalizedName, normalizedAddr) {
        if (gameModePtr.isNull() || normalizedName.length === 0) {
            return { allowed: false, matchedPS: ptr(0), reason: 'not_in_roster', needsZombieCleanup: false };
        }
        var gameState = gameModePtr.add(OFF.gameModeGameState).readPointer();
        if (gameState.isNull() || isPendingKill(gameState)) {
            return { allowed: false, matchedPS: ptr(0), reason: 'not_in_roster', needsZombieCleanup: false };
        }
        var arrPtr = gameState.add(OFF.gameStatePlayerArray);
        var dataPtr = arrPtr.readPointer();
        var count = arrPtr.add(8).readS32();
        var dhPsClass = getDHPlayerStateClass();

        var totalNameMatches = 0;
        var disconnectedMatches = [];
        var sameAddrActiveMatches = [];
        var otherActiveMatches = 0;

        if (!dataPtr.isNull() && count > 0 && count <= MAX_PLAYER_ARRAY) {
            for (var i = 0; i < count; i++) {
                var ps = dataPtr.add(i * 8).readPointer();
                if (ps.isNull() || isPendingKill(ps) || !isA(ps, dhPsClass)) {
                    continue;
                }
                var psName = getNormalizedPlayerName(ps);
                if (psName.length === 0 || psName !== normalizedName) {
                    continue;
                }
                totalNameMatches += 1;
                var isInactive = (ps.add(OFF.playerStateFlags).readU8() & PLAYER_STATE_INACTIVE_MASK) !== 0;
                var isDisc = ps.add(OFF.playerStateIsDisconnected).readU8() !== 0;
                if (isInactive || isDisc) {
                    disconnectedMatches.push(ps);
                } else {
                    var savedAddr = normalizeAddress(readFStringNonOwning(ps.add(OFF.playerStateSavedNetworkAddress)));
                    if (normalizedAddr.length > 0 && savedAddr.length > 0 && savedAddr === normalizedAddr) {
                        sameAddrActiveMatches.push(ps);
                    } else {
                        otherActiveMatches += 1;
                    }
                }
            }
        }

        if (otherActiveMatches > 0) {
            return { allowed: false, matchedPS: ptr(0), reason: 'name_active_conflict', needsZombieCleanup: false };
        }
        if (disconnectedMatches.length === 1 && sameAddrActiveMatches.length === 0) {
            return { allowed: true, matchedPS: disconnectedMatches[0], reason: 'name_disconnected', needsZombieCleanup: false };
        }
        if (sameAddrActiveMatches.length === 1 && disconnectedMatches.length === 0) {
            return { allowed: true, matchedPS: sameAddrActiveMatches[0], reason: 'name_same_addr', needsZombieCleanup: true };
        }
        if (totalNameMatches === 0 && normalizedAddr.length > 0) {
            var seenAddrs = preMatchSeenAddrsByName.get(normalizedName);
            if (seenAddrs && seenAddrs.has(normalizedAddr)) {
                return { allowed: true, matchedPS: ptr(0), reason: 'name_prematch_addr', needsZombieCleanup: false };
            }
        }
        return { allowed: false, matchedPS: ptr(0), reason: 'not_in_roster', needsZombieCleanup: false };
    }

    /**
     * 受信プレイヤーについて開局名簿に基づく試合途中参加／再接続の可否を判定する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {string} incomingUid - 正規化済み UID。
     * @param {NativePointer} optionsPtr - Options FString ポインタ。
     * @param {string} normalizedAddr - 正規化済み IP アドレス。
     * @returns {{allowed: boolean, enforced: boolean, reason: string, incomingName: string, matchedPS: NativePointer, needsZombieCleanup: boolean}} 判定結果。
     */
    function checkMidMatchReconnectAllowance(gameModePtr, incomingUid, optionsPtr, normalizedAddr) {
        var incomingName = parseOptionName(optionsPtr);
        if (!isRosterEnforced(gameModePtr)) {
            return {
                allowed: true,
                enforced: false,
                reason: 'before_lock',
                incomingName: incomingName,
                matchedPS: ptr(0),
                needsZombieCleanup: false
            };
        }
        if (isMatchEnded(gameModePtr)) {
            return {
                allowed: false,
                enforced: true,
                reason: 'match_ended',
                incomingName: incomingName,
                matchedPS: ptr(0),
                needsZombieCleanup: false
            };
        }
        if (incomingUid.length > 0 && allowedUids.has(incomingUid)) {
            return {
                allowed: true,
                enforced: true,
                reason: 'uid',
                incomingName: incomingName,
                matchedPS: ptr(0),
                needsZombieCleanup: false
            };
        }
        if (incomingName.length > 0 && allowedNames.has(incomingName)) {
            var nameRes = findReconnectCandidateByName(gameModePtr, incomingName, normalizedAddr || '');
            if (nameRes.allowed) {
                return {
                    allowed: true,
                    enforced: true,
                    reason: nameRes.reason,
                    incomingName: incomingName,
                    matchedPS: nameRes.matchedPS,
                    needsZombieCleanup: nameRes.needsZombieCleanup
                };
            }
            return {
                allowed: false,
                enforced: true,
                reason: nameRes.reason,
                incomingName: incomingName,
                matchedPS: ptr(0),
                needsZombieCleanup: false
            };
        }
        return {
            allowed: false,
            enforced: true,
            reason: 'not_in_roster',
            incomingName: incomingName,
            matchedPS: ptr(0),
            needsZombieCleanup: false
        };
    }

    /**
     * ADH_GameMode の 10 秒空室終了タイマー（+0x478）を安全に解除する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @returns {boolean} 稼働中のタイマーを解除した場合は true。
     */
    function clearCloseServerTimer(gameModePtr) {
        if (gameModePtr.isNull() || isPendingKill(gameModePtr)) {
            return false;
        }
        if (!isA(gameModePtr, getDHGameModeClass())) {
            return false;
        }
        if (isMatchEnded(gameModePtr)) {
            return false;
        }
        var handlePtr = gameModePtr.add(OFF.gameModeCloseServerTimerHandle);
        var handleVal = handlePtr.readU64();
        if (handleVal.equals(0)) {
            return false;
        }
        var timerManager = AActor_GetWorldTimerManager(gameModePtr);
        if (timerManager.isNull()) {
            return false;
        }
        var timerData = FTimerManager_FindTimer(timerManager, handlePtr);
        if (!timerData.isNull()) {
            FTimerManager_InternalClearTimer(timerManager, handleVal);
            logEvent('[終了タイマー解除] プレイヤー再接続により10秒サーバー終了タイマーを解除しました');
        }
        handlePtr.writeU64(0);
        return !timerData.isNull();
    }

    /**
     * 指定 UID に一致する既存 PlayerState が GameState->PlayerArray に存在するか確認する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {string} normalizedUid - 正規化済み UID。
     * @returns {boolean} 一致する PlayerState が存在すれば true。
     */
    function hasExistingPlayerStateByUid(gameModePtr, normalizedUid) {
        if (gameModePtr.isNull() || isPendingKill(gameModePtr) || normalizedUid.length === 0) {
            return false;
        }
        var gameState = gameModePtr.add(OFF.gameModeGameState).readPointer();
        if (gameState.isNull() || isPendingKill(gameState)) {
            return false;
        }
        var arrPtr = gameState.add(OFF.gameStatePlayerArray);
        var dataPtr = arrPtr.readPointer();
        var count = arrPtr.add(8).readS32();
        if (dataPtr.isNull() || count <= 0 || count > MAX_PLAYER_ARRAY) {
            return false;
        }
        for (var i = 0; i < count; i++) {
            var ps = dataPtr.add(i * 8).readPointer();
            if (ps.isNull() || isPendingKill(ps)) {
                continue;
            }
            var psUid = getNormalizedUniqueIdString(ps.add(OFF.playerStateUniqueId));
            if (psUid.length > 0 && psUid === normalizedUid) {
                return true;
            }
        }
        return false;
    }

    /**
     * アクティブな PlayerState または未閉鎖の UNetConnection が 1 件以上残存しているか確認する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @returns {boolean} アクティブなプレイヤーまたは接続が残存していれば true。
     */
    function hasAnyActivePlayerOrConnection(gameModePtr) {
        if (gameModePtr.isNull() || isPendingKill(gameModePtr)) {
            return false;
        }
        var gameState = gameModePtr.add(OFF.gameModeGameState).readPointer();
        if (!gameState.isNull() && !isPendingKill(gameState)) {
            var arrPtr = gameState.add(OFF.gameStatePlayerArray);
            var dataPtr = arrPtr.readPointer();
            var count = arrPtr.add(8).readS32();
            if (!dataPtr.isNull() && count > 0 && count <= MAX_PLAYER_ARRAY) {
                for (var i = 0; i < count; i++) {
                    var ps = dataPtr.add(i * 8).readPointer();
                    if (ps.isNull() || isPendingKill(ps)) {
                        continue;
                    }
                    var flags = ps.add(OFF.playerStateFlags).readU8();
                    if ((flags & PLAYER_STATE_INACTIVE_MASK) === 0) {
                        return true;
                    }
                }
            }
        }
        var world = gWorldPtr.readPointer();
        if (!world.isNull() && !isPendingKill(world)) {
            var netDriver = world.add(OFF.worldNetDriver).readPointer();
            if (!netDriver.isNull() && !isPendingKill(netDriver)) {
                var connsPtr = netDriver.add(OFF.netDriverClientConnections);
                var connData = connsPtr.readPointer();
                var connCount = connsPtr.add(8).readS32();
                if (!connData.isNull() && connCount > 0 && connCount <= MAX_CLIENT_CONNECTIONS) {
                    for (var j = 0; j < connCount; j++) {
                        var conn = connData.add(j * 8).readPointer();
                        if (conn.isNull() || isPendingKill(conn)) {
                            continue;
                        }
                        var connState = conn.add(OFF.netConnState).readS32();
                        var loginState = conn.add(OFF.netConnClientLoginState).readS32();
                        if (connState !== USOCK_CLOSED && loginState !== CLIENT_LOGIN_STATE_CLEANED_UP) {
                            return true;
                        }
                    }
                }
            }
        }
        return false;
    }

    /**
     * UNetConnection 自体または紐づく PlayerState から実効 UID を取得する。
     * @param {NativePointer} connPtr - UNetConnection ポインタ。
     * @param {NativePointer} pcClass - APlayerController の UClass ポインタ。
     * @returns {string} 正規化済み UID（未取得時は空文字）。
     */
    function getConnectionEffectiveUid(connPtr, pcClass) {
        var connUid = getNormalizedUniqueIdString(connPtr.add(OFF.netConnPlayerId));
        if (connUid.length > 0) {
            return connUid;
        }
        var connPC = connPtr.add(OFF.netConnPlayerController).readPointer();
        if (!connPC.isNull() && !isPendingKill(connPC) && isA(connPC, pcClass)) {
            var connPS = connPC.add(OFF.controllerPlayerState).readPointer();
            if (!connPS.isNull() && !isPendingKill(connPS)) {
                return getNormalizedUniqueIdString(connPS.add(OFF.playerStateUniqueId));
            }
        }
        return '';
    }

    /**
     * 再入防止ガード付きで古い UNetConnection および孤立 PlayerController を破棄する。
     * @param {NativePointer[]} staleConns - 破棄対象の UNetConnection 配列。
     * @param {NativePointer[]} staleOrphanPCs - 破棄対象の孤立 PlayerController 配列。
     * @returns {number} 実際にクリーンアップした件数。
     */
    function executeStaleObjectCleanup(staleConns, staleOrphanPCs) {
        isCleaningUpStaleConnection = true;
        var cleaned = 0;
        try {
            for (var i = 0; i < staleConns.length; i++) {
                var targetConn = staleConns[i];
                if (targetConn.isNull() || isPendingKill(targetConn)) {
                    continue;
                }
                if (targetConn.add(OFF.netConnClientLoginState).readS32() === CLIENT_LOGIN_STATE_CLEANED_UP) {
                    continue;
                }
                UNetConnection_CleanUp(targetConn);
                cleaned += 1;
            }
            for (var j = 0; j < staleOrphanPCs.length; j++) {
                var orphanPC = staleOrphanPCs[j];
                if (orphanPC.isNull() || isPendingKill(orphanPC)) {
                    continue;
                }
                AActor_Destroy(orphanPC, 0, 1);
                cleaned += 1;
            }
        } finally {
            isCleaningUpStaleConnection = false;
        }
        return cleaned;
    }

    /**
     * 同一 UID を持つ古い UNetConnection を事前クリーンアップする（受信中の接続は厳格除外）。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {string} incomingUid - 再接続してきた正規化済み UID。
     * @param {NativePointer} excludeConnPtr - 除外すべき受信中 UNetConnection ポインタ。
     * @returns {number} クリーンアップ件数。
     */
    function cleanupStaleConnectionsForUid(gameModePtr, incomingUid, excludeConnPtr) {
        // 受信中の新規接続を誤破棄しないよう、非 NULL の excludeConnPtr を必須とする
        if (isCleaningUpStaleConnection || incomingUid.length === 0 || excludeConnPtr.isNull()) {
            return 0;
        }
        var world = gWorldPtr.readPointer();
        if (world.isNull() || isPendingKill(world)) {
            return 0;
        }
        var netDriver = world.add(OFF.worldNetDriver).readPointer();
        if (netDriver.isNull() || isPendingKill(netDriver)) {
            return 0;
        }
        var connsPtr = netDriver.add(OFF.netDriverClientConnections);
        var connData = connsPtr.readPointer();
        var connCount = connsPtr.add(8).readS32();
        if (connData.isNull() || connCount <= 0 || connCount > MAX_CLIENT_CONNECTIONS) {
            return 0;
        }

        var pcClass = getPlayerControllerClass();
        var staleConns = [];
        for (var i = 0; i < connCount; i++) {
            var conn = connData.add(i * 8).readPointer();
            if (conn.isNull() || isPendingKill(conn)) {
                continue;
            }
            if (conn.equals(excludeConnPtr)) {
                continue;
            }
            var loginState = conn.add(OFF.netConnClientLoginState).readS32();
            if (loginState === CLIENT_LOGIN_STATE_CLEANED_UP) {
                continue;
            }
            var connUid = getConnectionEffectiveUid(conn, pcClass);
            if (connUid.length > 0 && connUid === incomingUid) {
                staleConns.push(conn);
            }
        }

        if (staleConns.length === 0) {
            return 0;
        }

        var cleaned = executeStaleObjectCleanup(staleConns, []);

        // 最後のゾンビ接続を破棄すると 10 秒 CloseServer タイマーが起動するため直ちに解除する
        if (cleaned > 0) {
            if (!gameModePtr.isNull()) {
                clearCloseServerTimer(gameModePtr);
            }
            logEvent(
                '[ゾンビ切断整理] 同一UIDの古い接続を ' + cleaned + '件 クリーンアップしました (UID: ' +
                formatUidTag(incomingUid) + ')'
            );
        }
        return cleaned;
    }

    /**
     * 指定 PlayerState に紐づく古い UNetConnection を事前クリーンアップする（同一 IP 再接続用）。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {NativePointer} targetPS - 対象 ADH_PlayerState ポインタ。
     * @param {NativePointer} excludeConnPtr - 除外すべき受信中 UNetConnection ポインタ。
     * @returns {number} クリーンアップ件数。
     */
    function cleanupStaleConnectionsForPlayerState(gameModePtr, targetPS, excludeConnPtr) {
        if (isCleaningUpStaleConnection || targetPS.isNull() || isPendingKill(targetPS) || excludeConnPtr.isNull()) {
            return 0;
        }
        var pcClass = getPlayerControllerClass();
        var dhPcClass = getDHPlayerControllerClass();
        var staleConns = [];
        var seen = new Set();

        /**
         * 指定 PC が targetPS を参照している場合、その旧接続を破棄リストへ登録する。
         * @param {NativePointer} pcPtr - 検査対象 APlayerController ポインタ。
         */
        function tryRecordConnFromPC(pcPtr) {
            if (pcPtr.isNull() || isPendingKill(pcPtr) || !isA(pcPtr, pcClass)) {
                return;
            }
            var pcPS = pcPtr.add(OFF.controllerPlayerState).readPointer();
            var pcDHPS = isA(pcPtr, dhPcClass) ? pcPtr.add(OFF.dhControllerPlayerState).readPointer() : ptr(0);
            if (!pcPS.equals(targetPS) && !pcDHPS.equals(targetPS)) {
                return;
            }
            var pcConn = pcPtr.add(OFF.playerControllerNetConnection).readPointer();
            if (pcConn.isNull() || isPendingKill(pcConn) || pcConn.equals(excludeConnPtr)) {
                return;
            }
            if (pcConn.add(OFF.netConnClientLoginState).readS32() === CLIENT_LOGIN_STATE_CLEANED_UP) {
                return;
            }
            var key = pcConn.toString();
            if (!seen.has(key)) {
                seen.add(key);
                staleConns.push(pcConn);
            }
        }

        tryRecordConnFromPC(targetPS.add(OFF.actorOwner).readPointer());

        var world = gWorldPtr.readPointer();
        if (!world.isNull() && !isPendingKill(world)) {
            var netDriver = world.add(OFF.worldNetDriver).readPointer();
            if (!netDriver.isNull() && !isPendingKill(netDriver)) {
                var connsPtr = netDriver.add(OFF.netDriverClientConnections);
                var connData = connsPtr.readPointer();
                var connCount = connsPtr.add(8).readS32();
                if (!connData.isNull() && connCount > 0 && connCount <= MAX_CLIENT_CONNECTIONS) {
                    for (var c = 0; c < connCount; c++) {
                        var conn = connData.add(c * 8).readPointer();
                        if (conn.isNull() || isPendingKill(conn) || conn.equals(excludeConnPtr)) {
                            continue;
                        }
                        if (conn.add(OFF.netConnClientLoginState).readS32() === CLIENT_LOGIN_STATE_CLEANED_UP) {
                            continue;
                        }
                        var connPC = conn.add(OFF.netConnPlayerController).readPointer();
                        var connOwner = conn.add(OFF.netConnOwningActor).readPointer();
                        if (!connPC.isNull()) {
                            tryRecordConnFromPC(connPC);
                        }
                        if (!connOwner.isNull() && !connOwner.equals(connPC)) {
                            tryRecordConnFromPC(connOwner);
                        }
                    }
                }
            }
        }

        if (staleConns.length === 0) {
            return 0;
        }

        var cleaned = executeStaleObjectCleanup(staleConns, []);
        if (cleaned > 0) {
            if (!gameModePtr.isNull()) {
                clearCloseServerTimer(gameModePtr);
            }
            logEvent(
                '[ゾンビ切断整理] 同一IP再接続対象の旧接続を ' + cleaned + '件 クリーンアップしました (Name: ' +
                sanitizeLogValue(getNormalizedPlayerName(targetPS)) + ')'
            );
        }
        return cleaned;
    }

    /**
     * FindInactivePlayer 実行前に再紐付け候補 PlayerState を参照する旧 Controller / 接続を事前整理する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     * @param {NativePointer} newPC - 新規ログインした APlayerController ポインタ。
     * @returns {number} クリーンアップ件数。
     */
    function cleanupStaleControllersForCandidatePlayerState(gameModePtr, newPC) {
        if (isCleaningUpStaleConnection || gameModePtr.isNull() || newPC.isNull() || isPendingKill(newPC)) {
            return 0;
        }
        if (!isA(gameModePtr, getDHGameModeClass()) || isMatchPreStart(gameModePtr) || isMatchEnded(gameModePtr)) {
            return 0;
        }
        if ((AGameModeBase_MustSpectate(gameModePtr, newPC) & 1) !== 0) {
            return 0;
        }
        var newPS = newPC.add(OFF.controllerPlayerState).readPointer();
        if (newPS.isNull() || isPendingKill(newPS)) {
            return 0;
        }
        var gameState = gameModePtr.add(OFF.gameModeGameState).readPointer();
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
        var incomingUid = getNormalizedUniqueIdString(newPS.add(OFF.playerStateUniqueId));
        var incomingName = getNormalizedPlayerName(newPS);
        var incomingNetAddr = normalizeAddress(readFStringNonOwning(newPS.add(OFF.playerStateSavedNetworkAddress)));
        var candidatePS = ptr(0);

        // 1. UniqueId の完全一致（大小文字無視）
        if (incomingUid.length > 0) {
            for (var i = 0; i < count; i++) {
                var psUidCand = dataPtr.add(i * 8).readPointer();
                if (psUidCand.isNull() || psUidCand.equals(newPS) || isPendingKill(psUidCand) || !isA(psUidCand, dhPsClass)) {
                    continue;
                }
                var candUid = getNormalizedUniqueIdString(psUidCand.add(OFF.playerStateUniqueId));
                if (candUid.length > 0 && candUid === incomingUid) {
                    candidatePS = psUidCand;
                    break;
                }
            }
        } else if (incomingNetAddr.length > 0 && incomingName.length > 0) {
            // 2. UID 無効時のフォールバック: SavedNetworkAddress + PlayerName 一致
            for (var k = 0; k < count; k++) {
                var psAddrCand = dataPtr.add(k * 8).readPointer();
                if (psAddrCand.isNull() || psAddrCand.equals(newPS) || isPendingKill(psAddrCand) || !isA(psAddrCand, dhPsClass)) {
                    continue;
                }
                var candAddr = normalizeAddress(readFStringNonOwning(psAddrCand.add(OFF.playerStateSavedNetworkAddress)));
                if (candAddr.length === 0 || candAddr !== incomingNetAddr) {
                    continue;
                }
                var candName = getNormalizedPlayerName(psAddrCand);
                if (candName.length > 0 && candName === incomingName) {
                    candidatePS = psAddrCand;
                    break;
                }
            }
        }

        if (candidatePS.isNull()) {
            return 0;
        }

        var pcClass = getPlayerControllerClass();
        var dhPcClass = getDHPlayerControllerClass();
        var newConn = isA(newPC, pcClass) ? newPC.add(OFF.playerControllerNetConnection).readPointer() : ptr(0);
        var activeLoginConn = currentLoginConnection;

        /**
         * 指定接続が現在ログイン処理中の新規接続と一致するか判定する。
         * @param {NativePointer} connPtr - 検査対象の UNetConnection ポインタ。
         * @returns {boolean} 受信中の新規接続であれば true。
         */
        function isIncomingConnection(connPtr) {
            if (connPtr.isNull()) {
                return false;
            }
            if (!newConn.isNull() && connPtr.equals(newConn)) {
                return true;
            }
            if (!activeLoginConn.isNull() && connPtr.equals(activeLoginConn)) {
                return true;
            }
            return false;
        }

        var staleConns = [];
        var staleOrphanPCs = [];
        var seenConns = new Set();
        var seenPCs = new Set();

        /**
         * candidatePS を参照する旧 PlayerController（またはその接続）を破棄対象へ分類する。
         * @param {NativePointer} pcPtr - 検査対象の APlayerController ポインタ。
         */
        function recordStalePC(pcPtr) {
            if (pcPtr.isNull() || pcPtr.equals(newPC) || isPendingKill(pcPtr) || !isA(pcPtr, pcClass)) {
                return;
            }
            var pcPS = pcPtr.add(OFF.controllerPlayerState).readPointer();
            var pcDHPS = isA(pcPtr, dhPcClass) ? pcPtr.add(OFF.dhControllerPlayerState).readPointer() : ptr(0);
            if (!pcPS.equals(candidatePS) && !pcDHPS.equals(candidatePS)) {
                return;
            }
            var pcConn = pcPtr.add(OFF.playerControllerNetConnection).readPointer();
            if (!pcConn.isNull() && !isPendingKill(pcConn)) {
                if (isIncomingConnection(pcConn)) {
                    return;
                }
                if (pcConn.add(OFF.netConnClientLoginState).readS32() !== CLIENT_LOGIN_STATE_CLEANED_UP) {
                    var connKey = pcConn.toString();
                    if (!seenConns.has(connKey)) {
                        seenConns.add(connKey);
                        staleConns.push(pcConn);
                    }
                    return;
                }
            }
            var pcKey = pcPtr.toString();
            if (!seenPCs.has(pcKey)) {
                seenPCs.add(pcKey);
                staleOrphanPCs.push(pcPtr);
            }
        }

        // 対象 PlayerState の現在の Owner を確認
        recordStalePC(candidatePS.add(OFF.actorOwner).readPointer());

        // NetDriver->ClientConnections から対象 PlayerState を参照する旧接続を走査
        var world = gWorldPtr.readPointer();
        if (!world.isNull() && !isPendingKill(world)) {
            var netDriver = world.add(OFF.worldNetDriver).readPointer();
            if (!netDriver.isNull() && !isPendingKill(netDriver)) {
                var connsPtr = netDriver.add(OFF.netDriverClientConnections);
                var connData = connsPtr.readPointer();
                var connCount = connsPtr.add(8).readS32();
                if (!connData.isNull() && connCount > 0 && connCount <= MAX_CLIENT_CONNECTIONS) {
                    for (var c = 0; c < connCount; c++) {
                        var conn = connData.add(c * 8).readPointer();
                        if (conn.isNull() || isPendingKill(conn)) {
                            continue;
                        }
                        if (isIncomingConnection(conn)) {
                            continue;
                        }
                        if (conn.add(OFF.netConnClientLoginState).readS32() === CLIENT_LOGIN_STATE_CLEANED_UP) {
                            continue;
                        }
                        var connPC = conn.add(OFF.netConnPlayerController).readPointer();
                        var connOwner = conn.add(OFF.netConnOwningActor).readPointer();
                        if (!connPC.isNull()) {
                            recordStalePC(connPC);
                        }
                        if (!connOwner.isNull() && !connOwner.equals(connPC)) {
                            recordStalePC(connOwner);
                        }
                    }
                }
            }
        }

        if (staleConns.length === 0 && staleOrphanPCs.length === 0) {
            return 0;
        }

        var cleaned = executeStaleObjectCleanup(staleConns, staleOrphanPCs);
        if (cleaned > 0) {
            clearCloseServerTimer(gameModePtr);
            logEvent(
                '[ゾンビPC整理] 再紐付け対象の旧Controller/接続を ' + cleaned + '件 事前整理しました (Name: ' +
                sanitizeLogValue(incomingName) + ')'
            );
        }
        return cleaned;
    }

    /**
     * ADH_GameMode::RandomizeThralls 入口フック。役職確定時に開局名簿を確定・補完する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_GameMode*）。
     */
    function onRandomizeThrallsEnter(args) {
        try {
            lockMatchRoster(args[0], '役職確定(RandomizeThralls)');
        } catch (e) {}
    }

    /**
     * ADH_GameMode::HandleMatchHasStarted 入口フック。試合開始時に開局名簿を確定・補完する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_GameMode*）。
     */
    function onHandleMatchHasStartedEnter(args) {
        try {
            lockMatchRoster(args[0], '試合開始(HandleMatchHasStarted)');
        } catch (e) {}
    }

    /**
     * UWorld::NotifyControlMessage 入口フック。NMT_Login / NMT_JoinSplit の受信接続を記録する。
     * @param {NativePointer[]} args - フック引数配列（args[1]: UNetConnection*, args[2]: MessageType）。
     */
    function onNotifyControlMessageEnter(args) {
        this.savedLoginConn = false;
        try {
            var msgType = args[2].toInt32() & 0xFF;
            if (msgType === NMT_LOGIN || msgType === NMT_JOIN_SPLIT) {
                this.prevLoginConn = currentLoginConnection;
                currentLoginConnection = args[1];
                this.savedLoginConn = true;
            }
        } catch (e) {}
    }

    /**
     * UWorld::NotifyControlMessage 出口フック。退避した受信接続ポインタを復元する。
     */
    function onNotifyControlMessageLeave() {
        try {
            if (this.savedLoginConn) {
                currentLoginConnection = this.prevLoginConn || ptr(0);
            }
        } catch (e) {}
    }

    /**
     * AGameModeBase::PreLogin 入口フック。
     * 開局外プレイヤー拒否・旧接続整理・AtCapacity バイパス・10 秒終了タイマー解除を行う。
     * @param {NativePointer[]} args - フック引数配列。
     */
    function onPreLoginEnter(args) {
        this.isDHMode = false;
        this.gameModePtr = ptr(0);
        this.pushedBypass = false;
        this.rejectOutsider = false;
        this.enforced = false;
        this.incomingUid = '';
        this.incomingName = '';
        this.incomingAddr = '';
        this.errorMsgPtr = ptr(0);
        try {
            var gameMode = args[0];
            var optionsPtr = args[1];
            var addressPtr = args[2];
            var uniqueIdPtr = args[3];
            this.errorMsgPtr = args[4];
            if (gameMode.isNull() || !isA(gameMode, getDHGameModeClass())) {
                return;
            }
            this.isDHMode = true;
            this.gameModePtr = gameMode;
            var incomingUid = getNormalizedUniqueIdString(uniqueIdPtr);
            var incomingAddr = normalizeAddress(readFStringNonOwning(addressPtr));
            this.incomingUid = incomingUid;
            this.incomingAddr = incomingAddr;
            if (!currentLoginConnection.isNull() && incomingAddr.length > 0) {
                cachePreLoginAddress(currentLoginConnection, incomingAddr);
            }

            var check = checkMidMatchReconnectAllowance(gameMode, incomingUid, optionsPtr, incomingAddr);
            this.enforced = check.enforced;
            this.incomingName = check.incomingName;

            if (check.enforced) {
                if (!check.allowed) {
                    this.rejectOutsider = true;
                    logEvent(
                        '[接続拒否] 開局外プレイヤーを拒否しました (PreLogin / 理由: ' + check.reason +
                        ' / UID: ' + formatUidTag(incomingUid) +
                        ' / Name: ' + sanitizeLogValue(check.incomingName) +
                        ' / State: ' + getMatchStateLabel(gameMode) + ')'
                    );
                    return;
                }
                logEvent(
                    '[再接続許可] 開局メンバーのPreLoginを受け入れました (一致: ' + check.reason +
                    ' / UID: ' + formatUidTag(incomingUid) +
                    ' / Name: ' + sanitizeLogValue(check.incomingName) +
                    ' / State: ' + getMatchStateLabel(gameMode) + ')'
                );
            }

            if (!isMatchEnded(gameMode)) {
                clearCloseServerTimer(gameMode);
            }
            if (incomingUid.length > 0) {
                cleanupStaleConnectionsForUid(gameMode, incomingUid, currentLoginConnection);
            }
            if (check.needsZombieCleanup && !check.matchedPS.isNull()) {
                cleanupStaleConnectionsForPlayerState(gameMode, check.matchedPS, currentLoginConnection);
            }
            if (!isMatchEnded(gameMode)) {
                if (check.enforced || hasExistingPlayerStateByUid(gameMode, incomingUid)) {
                    reconnectCapacityBypassDepth += 1;
                    this.pushedBypass = true;
                }
            }
        } catch (e) {}
    }

    /**
     * AGameModeBase::PreLogin 出口フック。
     * 拒否メッセージ書き込み・開局前参加者の履歴登録・UE4 エラー診断ログ出力を行う。
     */
    function onPreLoginLeave() {
        try {
            if (this.pushedBypass && reconnectCapacityBypassDepth > 0) {
                reconnectCapacityBypassDepth -= 1;
            }
            if (!this.isDHMode) {
                return;
            }
            if (this.rejectOutsider && !this.errorMsgPtr.isNull()) {
                var existingLen = this.errorMsgPtr.add(8).readS32();
                if (existingLen <= 1) {
                    writeUEFString(this.errorMsgPtr, REJECT_MID_MATCH_MESSAGE);
                }
            } else if (!this.errorMsgPtr.isNull()) {
                var ueErr = readFStringNonOwning(this.errorMsgPtr);
                if (ueErr.length > 0) {
                    logEvent(
                        '[PreLoginエラー] UE4側で接続が拒否されました (' +
                        (this.enforced ? '開局後' : '開局前') +
                        ' / 理由: ' + sanitizeLogValue(ueErr) +
                        ' / UID: ' + formatUidTag(this.incomingUid) +
                        ' / Name: ' + sanitizeLogValue(this.incomingName) +
                        ' / State: ' + getMatchStateLabel(this.gameModePtr) + ')'
                    );
                } else if (!this.enforced) {
                    recordPreMatchParticipant(
                        this.gameModePtr,
                        this.incomingUid,
                        this.incomingName,
                        this.incomingAddr
                    );
                    logEvent(
                        '[開局前PreLogin] 参加者を受け入れました (UID: ' + formatUidTag(this.incomingUid) +
                        ' / Name: ' + sanitizeLogValue(this.incomingName) +
                        ' / State: ' + getMatchStateLabel(this.gameModePtr) + ')'
                    );
                }
            }
        } catch (e) {}
    }

    /**
     * ADH_GameMode::Login の置換ハンドラ。
     * 乱入時は元関数を呼ばずに即拒否し、許可時は旧接続整理・AtCapacity バイパス・開局前履歴記録を行う。
     * @param {NativePointer} gameMode - ADH_GameMode ポインタ。
     * @param {NativePointer} newPlayerConn - 新規 UPlayer / UNetConnection ポインタ。
     * @param {number} remoteRole - ENetRole 値。
     * @param {NativePointer} portalPtr - Portal FString ポインタ。
     * @param {NativePointer} optionsPtr - Options FString ポインタ。
     * @param {NativePointer} uniqueIdPtr - FUniqueNetIdRepl ポインタ。
     * @param {NativePointer} errorMsgPtr - ErrorMessage FString ポインタ。
     * @returns {NativePointer} 生成された APlayerController ポインタ、拒否時は NULL。
     */
    function handleDHGameModeLogin(
        gameMode,
        newPlayerConn,
        remoteRole,
        portalPtr,
        optionsPtr,
        uniqueIdPtr,
        errorMsgPtr
    ) {
        var savedLoginConn = false;
        var prevLoginConn = ptr(0);
        var pushedBypass = false;
        var rejectOutsider = false;
        var enforced = false;
        var incomingUid = '';
        var incomingName = '';
        var incomingAddr = '';

        try {
            try {
                if (!newPlayerConn.isNull()) {
                    prevLoginConn = currentLoginConnection;
                    currentLoginConnection = newPlayerConn;
                    savedLoginConn = true;
                    incomingAddr = getCachedPreLoginAddress(newPlayerConn);
                }

                if (!gameMode.isNull() && !isPendingKill(gameMode) && isA(gameMode, getDHGameModeClass())) {
                    incomingUid = getNormalizedUniqueIdString(uniqueIdPtr);
                    var check = checkMidMatchReconnectAllowance(gameMode, incomingUid, optionsPtr, incomingAddr);
                    enforced = check.enforced;
                    incomingName = check.incomingName;

                    if (check.enforced && !check.allowed) {
                        rejectOutsider = true;
                        logEvent(
                            '[接続拒否] 開局外プレイヤーを拒否しました (Login / 理由: ' + check.reason +
                            ' / UID: ' + formatUidTag(incomingUid) +
                            ' / Name: ' + sanitizeLogValue(incomingName) +
                            ' / State: ' + getMatchStateLabel(gameMode) + ')'
                        );
                        if (!errorMsgPtr.isNull() && errorMsgPtr.add(8).readS32() <= 1) {
                            writeUEFString(errorMsgPtr, REJECT_MID_MATCH_MESSAGE);
                        }
                    } else {
                        if (!isMatchEnded(gameMode)) {
                            clearCloseServerTimer(gameMode);
                        }
                        if (incomingUid.length > 0) {
                            cleanupStaleConnectionsForUid(gameMode, incomingUid, newPlayerConn);
                        }
                        if (check.needsZombieCleanup && !check.matchedPS.isNull()) {
                            cleanupStaleConnectionsForPlayerState(gameMode, check.matchedPS, newPlayerConn);
                        }
                        if (!isMatchEnded(gameMode)) {
                            if (check.enforced || hasExistingPlayerStateByUid(gameMode, incomingUid)) {
                                reconnectCapacityBypassDepth += 1;
                                pushedBypass = true;
                            }
                        }
                    }
                }
            } catch (e) {}

            if (rejectOutsider) {
                return ptr(0);
            }

            var resultPC = dhGameModeLoginOrig !== null
                ? dhGameModeLoginOrig(gameMode, newPlayerConn, remoteRole, portalPtr, optionsPtr, uniqueIdPtr, errorMsgPtr)
                : ptr(0);

            try {
                if (!resultPC.isNull() && !isPendingKill(resultPC)) {
                    if (!enforced && !gameMode.isNull()) {
                        var spawnedName = incomingName;
                        var spawnedUid = incomingUid;
                        var spawnedPS = resultPC.add(OFF.controllerPlayerState).readPointer();
                        if (!spawnedPS.isNull() && !isPendingKill(spawnedPS)) {
                            var psUid = getNormalizedUniqueIdString(spawnedPS.add(OFF.playerStateUniqueId));
                            if (psUid.length > 0) {
                                spawnedUid = psUid;
                            }
                            var psName = getNormalizedPlayerName(spawnedPS);
                            if (psName.length > 0) {
                                spawnedName = psName;
                            }
                        }
                        recordPreMatchParticipant(gameMode, spawnedUid, spawnedName, incomingAddr);
                    }
                } else if (enforced) {
                    var loginErr = !errorMsgPtr.isNull() ? readFStringNonOwning(errorMsgPtr) : '';
                    logEvent(
                        '[Loginエラー] プレイヤー生成に失敗しました (理由: ' + sanitizeLogValue(loginErr) +
                        ' / UID: ' + formatUidTag(incomingUid) +
                        ' / Name: ' + sanitizeLogValue(incomingName) + ')'
                    );
                }
            } catch (e) {}

            return resultPC;
        } finally {
            if (pushedBypass && reconnectCapacityBypassDepth > 0) {
                reconnectCapacityBypassDepth -= 1;
            }
            if (savedLoginConn) {
                currentLoginConnection = prevLoginConn || ptr(0);
            }
        }
    }

    /**
     * AGameSession::AtCapacity 入口フック。観戦者フラグを記録する。
     * @param {NativePointer[]} args - フック引数配列（args[1]: bSpectator）。
     */
    function onAtCapacityEnter(args) {
        this.bSpectator = false;
        try {
            this.bSpectator = (args[1].toInt32() & 1) !== 0;
        } catch (e) {}
    }

    /**
     * AGameSession::AtCapacity 出口フック。開局メンバー再接続中の満員判定をバイパスする。
     * @param {InvocationReturnValue} retval - 戻り値ラッパー。
     */
    function onAtCapacityLeave(retval) {
        try {
            if (!this.bSpectator && reconnectCapacityBypassDepth > 0) {
                retval.replace(ptr(0));
            }
        } catch (e) {}
    }

    /**
     * AGameMode::PostLogin 入口フック。ログイン完了後に 10 秒空室終了タイマーを解除する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: AGameMode*）。
     */
    function onPostLoginEnter(args) {
        try {
            var gameMode = args[0];
            if (!gameMode.isNull() && isA(gameMode, getDHGameModeClass()) && !isMatchEnded(gameMode)) {
                clearCloseServerTimer(gameMode);
            }
        } catch (e) {}
    }

    /**
     * ADH_GameMode::FindInactivePlayer 入口フック。
     * 再紐付け前に対象 PlayerState を参照する残存旧 Controller / 接続を事前破棄する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: GameMode*, args[1]: NewPC*）。
     */
    function onFindInactivePlayerEnter(args) {
        this.shouldLogOutcome = false;
        this.uidTag = 'empty';
        this.playerName = '-';
        try {
            var gameMode = args[0];
            var newPC = args[1];
            cleanupStaleControllersForCandidatePlayerState(gameMode, newPC);
            if (!gameMode.isNull() && !isPendingKill(gameMode) && isA(gameMode, getDHGameModeClass())) {
                if (!isMatchPreStart(gameMode) && !isMatchEnded(gameMode)) {
                    this.shouldLogOutcome = true;
                    if (!newPC.isNull() && !isPendingKill(newPC)) {
                        var newPS = newPC.add(OFF.controllerPlayerState).readPointer();
                        if (!newPS.isNull() && !isPendingKill(newPS)) {
                            this.uidTag = formatUidTag(getNormalizedUniqueIdString(newPS.add(OFF.playerStateUniqueId)));
                            this.playerName = sanitizeLogValue(getNormalizedPlayerName(newPS));
                        }
                    }
                }
            }
        } catch (e) {}
    }

    /**
     * ADH_GameMode::FindInactivePlayer 出口フック。試合開始後の再紐付け成否を診断ログへ記録する。
     * @param {InvocationReturnValue} retval - 戻り値ラッパー（再紐付け成否 bool）。
     */
    function onFindInactivePlayerLeave(retval) {
        try {
            if (!this.shouldLogOutcome) {
                return;
            }
            var matched = (retval.toInt32() & 1) !== 0;
            logEvent(
                '[再紐付け結果] FindInactivePlayer: ' + (matched ? '成功(既存PlayerState復元)' : '未一致(新規扱い)') +
                ' (UID: ' + this.uidTag + ' / Name: ' + this.playerName + ')'
            );
        } catch (e) {}
    }

    /**
     * ADH_GameMode::CloseServer の置換ハンドラ。
     * 試合継続中にアクティブなプレイヤーまたは接続が残存している場合は誤終了を抑止する。
     * @param {NativePointer} gameModePtr - ADH_GameMode ポインタ。
     */
    function handleCloseServer(gameModePtr) {
        try {
            if (!gameModePtr.isNull() && !isPendingKill(gameModePtr) && isA(gameModePtr, getDHGameModeClass())) {
                if (!isMatchEnded(gameModePtr) && hasAnyActivePlayerOrConnection(gameModePtr)) {
                    logEvent('[終了抑止] アクティブ接続が存在するためCloseServerを抑止しました');
                    return;
                }
            }
        } catch (e) {}
        if (closeServerOrig !== null) {
            closeServerOrig(gameModePtr);
        }
    }

    // ========================================================================
    // 3. フック登録・初期化処理
    // ========================================================================

    // QuickJS GC による NativeCallback トランポリン解放防止のためグローバルへ常駐保持
    if (!Array.isArray(globalThis.__dhPinnedCallbacks)) {
        globalThis.__dhPinnedCallbacks = [];
    }
    globalThis.__dhPinnedCallbacks.push(dhGameModeLoginWrapper, closeServerWrapper);

    // フック 0: ポーカー開始・試合開始時に開局名簿を確定／和集合補完（onEnter のみ）
    Interceptor.attach(randomizeThrallsAddr, {
        onEnter: onRandomizeThrallsEnter
    });
    Interceptor.attach(handleMatchHasStartedAddr, {
        onEnter: onHandleMatchHasStartedEnter
    });

    // フック 1: UWorld::NotifyControlMessage（NMT_Login / NMT_JoinSplit の受信接続追跡）
    Interceptor.attach(notifyControlMessageAddr, {
        onEnter: onNotifyControlMessageEnter,
        onLeave: onNotifyControlMessageLeave
    });

    // フック 2: AGameModeBase::PreLogin（開局名簿判定・旧接続整理・AtCapacity バイパス）
    Interceptor.attach(preLoginAddr, {
        onEnter: onPreLoginEnter,
        onLeave: onPreLoginLeave
    });

    // フック 3: ADH_GameMode::Login（replaceFast: 乱入時即拒否・許可時整理）
    dhGameModeLoginTrampoline = Interceptor.replaceFast(dhGameModeLoginAddr, dhGameModeLoginWrapper);
    dhGameModeLoginOrig = new NativeFunction(
        dhGameModeLoginTrampoline,
        'pointer',
        ['pointer', 'pointer', 'int32', 'pointer', 'pointer', 'pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );

    // フック 4: AGameSession::AtCapacity（開局メンバー再接続時の満員拒否を回避）
    Interceptor.attach(atCapacityAddr, {
        onEnter: onAtCapacityEnter,
        onLeave: onAtCapacityLeave
    });

    // フック 5: AGameMode::PostLogin（ログイン後の 10 秒空室終了タイマー解除）
    Interceptor.attach(postLoginAddr, {
        onEnter: onPostLoginEnter
    });

    // フック 6: ADH_GameMode::FindInactivePlayer（残存旧 Controller / 接続事前整理・診断ログ）
    Interceptor.attach(findInactivePlayerAddr, {
        onEnter: onFindInactivePlayerEnter,
        onLeave: onFindInactivePlayerLeave
    });

    // フック 7: ADH_GameMode::CloseServer（アクティブ接続残存時の誤終了抑止）
    closeServerTrampoline = Interceptor.replaceFast(closeServerAddr, closeServerWrapper);
    closeServerOrig = new NativeFunction(
        closeServerTrampoline,
        'void',
        ['pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
})();
