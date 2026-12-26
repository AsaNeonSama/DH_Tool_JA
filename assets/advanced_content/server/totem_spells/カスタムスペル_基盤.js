/**
 * @file カスタムスペル共通基盤パッチ（完全ゼロ資産・純 JS UClass メモリ合成 + 中央ディスパッチャ）。
 * サーバー側 .pak / .uasset / .uexp を一切使用せず、UE4 ネイティブ API で UBlueprintGeneratedClass を
 * メモリ上に動的合成し、クライアント側 BP_DreadGameInstance.ThrallSpells [5..10] とビット一致する
 * ClassNetCacheChecksum を維持したまま各スペル個別スクリプトへ処理をディスパッチする。
 *
 * 読み込み順序（バンドル内で必ず最初に実行）:
 * 1. カスタムスペル_基盤.js（本ファイル: globalThis.__dhTotemSpells 公開）
 * 2. カスタムスペル_爆弾ネズミ.js     ([5] TS_BombMice_C)
 * 3. カスタムスペル_船体爆破.js       ([6] TS_BoomShip_C)
 * 4. カスタムスペル_テレポート.js     ([7] TS_Teleport_C)
 * 5. カスタムスペル_威嚇.js           ([8] TS_Intimidate_C)
 * 6. カスタムスペル_エネルギー譲渡.js ([9] TS_Transfer_C)
 * 7. カスタムスペル_錯乱.js           ([10] TS_HellManifest_C)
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

    var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

    // 検証済み共通 RVA 一覧（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        GUObjectArray: 0x45C40C8,
        GWorld: 0x46ED420,
        FMemory_Realloc: 0x106C3D0,
        FMemory_Free: 0x105DD50,
        FName_CtorWchar: 0x11592A0,
        FName_GetPlainNameString: 0x11604F0,
        FText_FromString: 0x10964E0, // const FString& コピー版（RPC UAF 文字化け防止）
        FText_Dtor: 0x75CB30,

        // 動的 UClass 合成 API（UE 4.26.1 実機検証済）
        CreatePackage: 0x13692D0,
        FStaticConstructObjectParameters_Ctor: 0x13637D0,
        StaticConstructObject_Internal: 0x1378CC0,
        StaticFindObject: 0x137AAA0,
        StaticLoadObject: 0x137B290,
        UObject_GetPrivateStaticClass: 0x137EDD0,
        UClass_GetPrivateStaticClass: 0x11F02E0,
        UBlueprintGeneratedClass_GetPrivateStaticClass: 0x29AF380,
        UClass_SetSuperStruct: 0x12CEFF0,
        UClass_Bind: 0x11EAD00,
        UStruct_StaticLink: 0x12CF5D0,
        UClass_CreateDefaultObject: 0x11EC670,
        UClass_AssembleReferenceTokenStream: 0x12D9830,
        UClass_SetUpRuntimeReplicationData: 0x12CF0B0,
        UBlueprintGeneratedClass_UpdateCustomPropertyListForPostConstruction: 0x23C3C10,

        // 共通 StaticClass 取得・複製アクター基盤 API
        AActor_GetPrivateStaticClass: 0x2984D50,
        USceneComponent_GetPrivateStaticClass: 0x2AC8570,
        AActor_SetRootComponent: 0x22EA020,
        UActorComponent_RegisterComponent: 0x24049F0,
        UDH_TotemSpell_StaticClass: 0xEF7CA0,
        UDH_TotemSpell_Summoning_StaticClass: 0xEFD210,
        ADH_HumanCharacter_GetPrivateStaticClass: 0xEC3DA0,
        ADH_PlayerState_GetPrivateStaticClass: 0xEED6B0,
        ADH_PlayerController_GetPrivateStaticClass: 0xEE2F70,
        APawn_GetPrivateStaticClass: 0x2A9E710,

        // GameInstance・GameState 関連
        UDH_GameInstance_Init: 0xD9A200,
        ADH_GameState_HandleMatchHasStarted: 0xD99080,
        ADH_GameState_Tick: 0xDAD420,
        ADH_GameStateBase_OnSpellExpired: 0xDA2460,
        AActor_ForceNetUpdate: 0x22D8050,

        // クライアント RPC 診断（onEnter のみ）
        ADH_PC_SetEquippedSpells_Impl: 0xE4E2B0,
        ADH_PC_CastTotemSpell_Impl: 0xE2F3B0,

        // トーテムスペル共通制御・キャラクター共通 API
        UDH_TotemSpell_IsValidCastingTarget: 0xE756C0,
        UDH_TotemSpell_CanCast: 0xEF99A0,
        UDH_TotemSpell_DoSpellEffects: 0xEFA0E0,
        UDH_TotemSpell_OnCast: 0xEFA550,
        UDH_TotemSpell_OnExpired: 0xEFA590,
        UDH_TotemSpell_Expire: 0xE676D0,
        UDH_TotemSpell_GetPlayerCaster: 0xE70040,
        ADH_Character_IsAlive: 0xD5C850,
        ADH_Character_OnDied: 0xEA11C0
    };

    // 共通 UE4 構造体オフセット一覧
    var OFFSETS = {
        UObject_InternalIndex: 0x0C,
        UObject_ClassPrivate: 0x10,
        UObject_NamePrivate: 0x18,
        UObject_OuterPrivate: 0x20,
        UStruct_ChainArray: 0x30,
        UStruct_ChainDepth: 0x38,
        FUObjectArray_Objects: 0x10,
        FUObjectArray_NumElements: 0x24,
        FUObjectArray_NumChunks: 0x2C,
        UClass_ClassFlags: 0xCC,
        UClass_ClassWithin: 0xD8,
        UClass_ClassConfigName: 0xE8,
        UClass_ClassDefaultObject: 0x118,

        AActor_NetFlags58: 0x58,
        AActor_NetFlags59: 0x59,
        AActor_NetFlags5B: 0x5B,
        AActor_RemoteRole: 0x5F,
        AActor_Owner: 0xE0,
        AActor_NetUpdateFrequency: 0x108,
        AActor_MinNetUpdateFrequency: 0x10C,
        AActor_RootComponent: 0x130,
        UActorComponent_OwnerPrivate: 0xA0,
        USceneComponent_RelativeLocation: 0x11C,
        USceneComponent_Mobility: 0x14F,
        USceneComponent_ComponentToWorldTrans: 0x1D0,

        UWorld_OwningGameInstance: 0x180,
        UWorld_TimeSeconds: 0x598,

        UDH_GameInstance_ThrallSpells: 0x440,
        ADH_GameState_PlayerArray: 0x238,
        ADH_GameStateBase_ActiveSpells: 0x338,
        FSpellInstance_Size: 0x10,
        FSpellInstance_SpellClass: 0x00,
        FSpellInstance_CastTier: 0x08,
        FSpellInstance_CastTime: 0x0C,

        APawn_PlayerState: 0x240,
        APawn_Controller: 0x258,
        ADH_PlayerController_PlayerState: 0x228,
        ADH_PlayerController_Pawn: 0x250,
        ADH_PlayerController_ControlledHuman: 0x588,

        ADH_PlayerState_bIsDead: 0x570,
        ADH_PlayerState_bIsDisconnected: 0x571,
        ADH_PlayerState_bIsThrall: 0x572,

        UDH_TotemSpell_FriendlyName: 0x28,
        UDH_TotemSpell_Description: 0x40,
        UDH_TotemSpell_OnlineCode: 0x58,
        UDH_TotemSpell_TargetingType: 0x7A,
        UDH_TotemSpell_Duration: 0x80,
        UDH_TotemSpell_CooldownTime: 0xD4,
        UDH_TotemSpell_MaxConcurrentInstances_Global: 0xD8,
        UDH_TotemSpell_MaxConcurrentInstances_PerPlayer: 0xDC,
        UDH_TotemSpell_ValidCastingTargets: 0xE0,
        UDH_TotemSpell_bAllowCorpseTargets: 0xF0,
        UDH_TotemSpell_bAllowDoppelgangerTargets: 0xF1,
        UDH_TotemSpell_Caster: 0x118,
        UDH_TotemSpell_bDefault: 0x120,
        UDH_TotemSpell_bReleased: 0x121,
        UDH_TotemSpell_bExpired: 0x134,
        UDH_TotemSpell_CastTier: 0x135
    };

    // グローバルポインタ
    var gUObjectArrayPtr = moduleBase.add(RVA.GUObjectArray);
    var gWorldPtr = moduleBase.add(RVA.GWorld);

    // 共通 UE4 ネイティブ関数バインディング
    var FMemory_Realloc = new NativeFunction(moduleBase.add(RVA.FMemory_Realloc), 'pointer', ['pointer', 'uint64', 'uint32'], { abi: 'win64', exceptions: 'propagate' });
    var FMemory_Free = new NativeFunction(moduleBase.add(RVA.FMemory_Free), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FName_CtorWchar = new NativeFunction(moduleBase.add(RVA.FName_CtorWchar), 'void', ['pointer', 'pointer', 'int32'], { abi: 'win64', exceptions: 'propagate' });
    var FName_GetPlainNameString = new NativeFunction(moduleBase.add(RVA.FName_GetPlainNameString), 'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FText_FromString = new NativeFunction(moduleBase.add(RVA.FText_FromString), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FText_Dtor = new NativeFunction(moduleBase.add(RVA.FText_Dtor), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });

    var CreatePackage = new NativeFunction(moduleBase.add(RVA.CreatePackage), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FStaticConstructObjectParameters_Ctor = new NativeFunction(moduleBase.add(RVA.FStaticConstructObjectParameters_Ctor), 'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var StaticConstructObject_Internal = new NativeFunction(moduleBase.add(RVA.StaticConstructObject_Internal), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var StaticFindObject = new NativeFunction(moduleBase.add(RVA.StaticFindObject), 'pointer', ['pointer', 'pointer', 'pointer', 'int8'], { abi: 'win64', exceptions: 'propagate' });
    var StaticLoadObject = new NativeFunction(moduleBase.add(RVA.StaticLoadObject), 'pointer', ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'pointer', 'int8', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UObject_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.UObject_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UClass_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.UClass_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UBlueprintGeneratedClass_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.UBlueprintGeneratedClass_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UClass_SetSuperStruct = new NativeFunction(moduleBase.add(RVA.UClass_SetSuperStruct), 'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UClass_Bind = new NativeFunction(moduleBase.add(RVA.UClass_Bind), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UStruct_StaticLink = new NativeFunction(moduleBase.add(RVA.UStruct_StaticLink), 'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var UClass_CreateDefaultObject = new NativeFunction(moduleBase.add(RVA.UClass_CreateDefaultObject), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UClass_AssembleReferenceTokenStream = new NativeFunction(moduleBase.add(RVA.UClass_AssembleReferenceTokenStream), 'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var UClass_SetUpRuntimeReplicationData = new NativeFunction(moduleBase.add(RVA.UClass_SetUpRuntimeReplicationData), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UBlueprintGeneratedClass_UpdateCustomPropertyListForPostConstruction = new NativeFunction(
        moduleBase.add(RVA.UBlueprintGeneratedClass_UpdateCustomPropertyListForPostConstruction),
        'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );

    var AActor_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.AActor_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var USceneComponent_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.USceneComponent_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var AActor_SetRootComponent = new NativeFunction(moduleBase.add(RVA.AActor_SetRootComponent), 'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UActorComponent_RegisterComponent = new NativeFunction(moduleBase.add(RVA.UActorComponent_RegisterComponent), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UDH_TotemSpell_StaticClass = new NativeFunction(moduleBase.add(RVA.UDH_TotemSpell_StaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UDH_TotemSpell_Summoning_StaticClass = new NativeFunction(moduleBase.add(RVA.UDH_TotemSpell_Summoning_StaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerState_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PlayerState_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerController_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PlayerController_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var APawn_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.APawn_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UDH_TotemSpell_Expire = new NativeFunction(moduleBase.add(RVA.UDH_TotemSpell_Expire), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UDH_TotemSpell_GetPlayerCaster = new NativeFunction(moduleBase.add(RVA.UDH_TotemSpell_GetPlayerCaster), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Character_IsAlive = new NativeFunction(moduleBase.add(RVA.ADH_Character_IsAlive), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_GameStateBase_OnSpellExpired = new NativeFunction(moduleBase.add(RVA.ADH_GameStateBase_OnSpellExpired), 'void', ['pointer', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_ForceNetUpdate = new NativeFunction(moduleBase.add(RVA.AActor_ForceNetUpdate), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });

    // 共通 UClass キャッシュ・動的合成状態・ワールド追跡変数
    var cachedClasses = {
        human: ptr(0),
        playerState: ptr(0),
        playerController: ptr(0),
        pawn: ptr(0)
    };

    var synthesizedSpellClasses = new Map();
    var synthesizedActorClasses = new Map();
    var registeredTargetKeys = new Set();
    var inSpellRegistration = false;
    var trackedWorldKey = '';
    var currentGameState = ptr(0);

    // 各スペルモジュールから登録される定義配列・イベントディスパッチテーブル
    var registeredSpellSpecs = [];
    var spellHandlersByClass = new Map();
    var tickHandlers = [];
    var onDiedHandlers = [];
    var worldResetHandlers = [];

    // replaceFast 退避先の元関数ラッパー
    var origIsValidCastingTarget = null;
    var origCanCast = null;
    var origDoSpellEffects = null;
    var origOnCast = null;
    var origOnExpired = null;

    // 常駐 NativeCallback 宣言（QuickJS GC によるトランポリン解放防止のためトップレベル固定）
    var isValidCastingTargetCb = new NativeCallback(handleIsValidCastingTarget, 'uint8', ['pointer', 'pointer'], 'win64');
    var canCastCb = new NativeCallback(handleCanCast, 'uint8', ['pointer', 'pointer'], 'win64');
    var doSpellEffectsCb = new NativeCallback(handleDoSpellEffects, 'uint8', ['pointer', 'pointer'], 'win64');
    var onCastCb = new NativeCallback(handleOnCast, 'void', ['pointer', 'pointer'], 'win64');
    var onExpiredCb = new NativeCallback(handleOnExpired, 'void', ['pointer', 'pointer'], 'win64');

    var pinnedCallbacks = [
        isValidCastingTargetCb,
        canCastCb,
        doSpellEffectsCb,
        onCastCb,
        onExpiredCb
    ];

    // ========================================================================
    // 2. 共通補助関数・UClass 動的合成・中央ディスパッチハンドラ
    // ========================================================================

    /**
     * ランチャーログまたはコンソールへカスタムスペル診断ログを出力する。
     * @param {string} msg - ログ本文。
     */
    function log(msg) {
        var line = '[CustomSpells] ' + msg;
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
     * ADH_HumanCharacter の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_HumanCharacter の UClass ポインタ。
     */
    function getHumanClass() {
        if (cachedClasses.human.isNull()) {
            cachedClasses.human = ADH_HumanCharacter_GetPrivateStaticClass();
        }
        return cachedClasses.human;
    }

    /**
     * ADH_PlayerState の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_PlayerState の UClass ポインタ。
     */
    function getPlayerStateClass() {
        if (cachedClasses.playerState.isNull()) {
            cachedClasses.playerState = ADH_PlayerState_GetPrivateStaticClass();
        }
        return cachedClasses.playerState;
    }

    /**
     * ADH_PlayerController の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_PlayerController の UClass ポインタ。
     */
    function getPlayerControllerClass() {
        if (cachedClasses.playerController.isNull()) {
            cachedClasses.playerController = ADH_PlayerController_GetPrivateStaticClass();
        }
        return cachedClasses.playerController;
    }

    /**
     * APawn の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} APawn の UClass ポインタ。
     */
    function getPawnClass() {
        if (cachedClasses.pawn.isNull()) {
            cachedClasses.pawn = APawn_GetPrivateStaticClass();
        }
        return cachedClasses.pawn;
    }

    /**
     * バニラブループリントクラスをパス検索・ロードし、RootSet へ登録して返す。
     * @param {string} pathStr - ブループリントクラスのフルパス。
     * @returns {NativePointer} ロード済み UClass ポインタ（失敗時は NULL）。
     */
    function loadVanillaClass(pathStr) {
        var uClassStatic = UClass_GetPrivateStaticClass();
        var buf = Memory.allocUtf16String(pathStr);
        var found = StaticFindObject(uClassStatic, ANY_PACKAGE, buf, 0);
        if (found && !found.isNull()) {
            addToRootSet(found);
            return found;
        }
        var loaded = StaticLoadObject(uClassStatic, ptr(0), buf, ptr(0), 0, ptr(0), 1, ptr(0));
        if (loaded && !loaded.isNull()) {
            addToRootSet(loaded);
            return loaded;
        }
        return ptr(0);
    }

    /**
     * GUObjectArray を照合して対象 UObject が無効または PendingKill 状態か判定する。
     * @param {NativePointer} objPtr - 確認対象 UObject ポインタ。
     * @returns {boolean} 無効または破棄予定の場合は true。
     */
    function isPendingKill(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return true;
        }
        try {
            var internalIndex = objPtr.add(OFFSETS.UObject_InternalIndex).readS32();
            var numElements = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_NumElements).readS32();
            if (internalIndex < 0 || internalIndex >= numElements) {
                return true;
            }
            var objectsPtr = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_Objects).readPointer();
            if (objectsPtr.isNull()) {
                return true;
            }
            var numChunks = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_NumChunks).readS32();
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
     * 対象 UObject の GUObjectArray フラグへ RootSet（0x40000000）を付与し GC 回収を防止する。
     * @param {NativePointer} objPtr - RootSet 保護対象の UObject ポインタ。
     * @returns {boolean} 設定に成功した場合は true。
     */
    function addToRootSet(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return false;
        }
        try {
            var internalIndex = objPtr.add(OFFSETS.UObject_InternalIndex).readS32();
            var numElements = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_NumElements).readS32();
            if (internalIndex < 0 || internalIndex >= numElements) {
                return false;
            }
            var objectsPtr = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_Objects).readPointer();
            if (objectsPtr.isNull()) {
                return false;
            }
            var numChunks = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_NumChunks).readS32();
            var chunkIndex = internalIndex >> 16;
            if (chunkIndex < 0 || chunkIndex >= numChunks) {
                return false;
            }
            var withinChunkIndex = internalIndex & 0xFFFF;
            var chunkPtr = objectsPtr.add(chunkIndex * 8).readPointer();
            if (chunkPtr.isNull()) {
                return false;
            }
            var itemPtr = chunkPtr.add(withinChunkIndex * 24);
            if (!itemPtr.readPointer().equals(objPtr)) {
                return false;
            }
            var flags = itemPtr.add(8).readU32();
            var nextFlags = (flags | 0x40000000) >>> 0;
            if (nextFlags !== flags) {
                itemPtr.add(8).writeU32(nextFlags);
            }
            return true;
        } catch (e) {
            return false;
        }
    }

    /**
     * UObject が指定した UClass のインスタンス（派生含む）か判定する。
     * @param {NativePointer} objPtr - 判定対象 UObject ポインタ。
     * @param {NativePointer} targetClassPtr - 対象 UClass ポインタ。
     * @returns {boolean} 該当クラスであれば true。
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
     * FString 構造体から UTF-16 文字列を読み取る。
     * @param {NativePointer} fstrPtr - FString ポインタ。
     * @returns {string} 読み取った文字列（無効時は空文字）。
     */
    function readFString(fstrPtr) {
        if (!fstrPtr || fstrPtr.isNull()) {
            return '';
        }
        var dataPtr = fstrPtr.readPointer();
        var num = fstrPtr.add(8).readS32();
        if (dataPtr.isNull() || num <= 1 || num > 4096) {
            return '';
        }
        try {
            return dataPtr.readUtf16String(num - 1);
        } catch (e) {
            return '';
        }
    }

    /**
     * FMemory 管理下の FString バッファを解放して新しい文字列を再確保・書き込みする。
     * @param {NativePointer} fstrPtr - 書き込み先 FString ポインタ。
     * @param {string} text - 設定する文字列。
     */
    function writeOwnedFString(fstrPtr, text) {
        var oldData = fstrPtr.readPointer();
        if (!oldData.isNull()) {
            FMemory_Free(oldData);
        }
        var count = text.length + 1;
        var mem = FMemory_Realloc(ptr(0), uint64(count * 2), 2);
        if (mem.isNull()) {
            fstrPtr.writePointer(ptr(0));
            fstrPtr.add(8).writeS32(0);
            fstrPtr.add(12).writeS32(0);
            return;
        }
        mem.writeUtf16String(text);
        fstrPtr.writePointer(mem);
        fstrPtr.add(8).writeS32(count);
        fstrPtr.add(12).writeS32(count);
    }

    /**
     * 既存の FText を破棄した上で const FString& 版 FText::FromString により安全に上書き構築する。
     * @param {NativePointer} ftextPtr - 書き込み先 FText フィールドポインタ。
     * @param {string} text - 設定する文字列。
     */
    function writeOwnedFText(ftextPtr, text) {
        FText_Dtor(ftextPtr);
        ftextPtr.writeU64(0);
        ftextPtr.add(8).writeU64(0);
        ftextPtr.add(16).writeU64(0);

        var cap = text.length + 3;
        var fStringPtr = Memory.alloc(16 + cap * 3);
        var bufPtr = fStringPtr.add(16);
        fStringPtr.writePointer(bufPtr);
        fStringPtr.add(8).writeU32(text.length + 1);
        fStringPtr.add(12).writeU32(cap);
        bufPtr.writeUtf16String(text);
        FText_FromString(ftextPtr, fStringPtr);
    }

    /**
     * UE4 ネイティブ互換の TMap<uint8, float|int32>（0x50 バイト）を FMemory 上に構築する。
     * @param {NativePointer} mapPtr - 構築先 TMap ポインタ。
     * @param {Object<string, number>} entriesObj - 段階キーと値の連想配列。
     * @param {boolean} isIntValue - 値を int32 で書き込む場合は true、float の場合は false。
     */
    function writeTierTMap(mapPtr, entriesObj, isIntValue) {
        var keys = Object.keys(entriesObj);
        var count = keys.length;
        if (count === 0 || count > 8) {
            return;
        }
        var elemBytes = count * 16;
        var elemMem = FMemory_Realloc(ptr(0), uint64(elemBytes), 8);
        var hashSize = 8;
        var hashMem = FMemory_Realloc(ptr(0), uint64(hashSize * 4), 4);
        if (elemMem.isNull() || hashMem.isNull()) {
            if (!elemMem.isNull()) {
                FMemory_Free(elemMem);
            }
            if (!hashMem.isNull()) {
                FMemory_Free(hashMem);
            }
            return;
        }
        for (var h = 0; h < hashSize; h++) {
            hashMem.add(h * 4).writeS32(-1);
        }
        var allocBitMask = 0;
        for (var i = 0; i < count; i++) {
            var k = parseInt(keys[i], 10) & 0xFF;
            var v = entriesObj[keys[i]];
            var bucket = k & (hashSize - 1);
            var prevHead = hashMem.add(bucket * 4).readS32();
            var slot = elemMem.add(i * 16);
            slot.writeU64(0);
            slot.add(8).writeU64(0);
            slot.writeU8(k);
            if (isIntValue) {
                slot.add(4).writeS32(v | 0);
            } else {
                slot.add(4).writeFloat(v);
            }
            slot.add(8).writeS32(prevHead); // 次のハッシュ要素インデックス（HashNextId）
            slot.add(12).writeS32(bucket);  // ハッシュバケット番号（HashIndex）
            hashMem.add(bucket * 4).writeS32(i);
            allocBitMask = (allocBitMask | (1 << i)) >>> 0;
        }

        // TSparseArray の要素配列（TArray<FSetElement>）
        mapPtr.writePointer(elemMem);
        mapPtr.add(0x08).writeS32(count);
        mapPtr.add(0x0C).writeS32(count);
        // TSparseArray の割当フラグ（TBitArray: インライン 4 要素 + 二次バッファ + ビット数 / 最大値）
        mapPtr.add(0x10).writeU32(allocBitMask);
        mapPtr.add(0x14).writeU32(0);
        mapPtr.add(0x18).writeU32(0);
        mapPtr.add(0x1C).writeU32(0);
        mapPtr.add(0x20).writePointer(ptr(0));
        mapPtr.add(0x28).writeS32(count);
        mapPtr.add(0x2C).writeS32(128);
        // 先頭空きインデックス / 空き要素数
        mapPtr.add(0x30).writeS32(-1);
        mapPtr.add(0x34).writeS32(0);
        // ハッシュテーブル（インライン 8 バイト + 二次バッファ +0x40 + サイズ +0x48）
        mapPtr.add(0x38).writeU64(0);
        mapPtr.add(0x40).writePointer(hashMem);
        mapPtr.add(0x48).writeS32(hashSize);
        mapPtr.add(0x4C).writeS32(0);
    }

    /**
     * FMemory 管理下のポインタ型 TArray を解放し、新しいポインタ配列で置き換える。
     * @param {NativePointer} arrPtr - 書き込み先 TArray ポインタ。
     * @param {NativePointer[]} ptrList - 設定するポインタ一覧。
     */
    function writeOwnedPointerTArray(arrPtr, ptrList) {
        var oldData = arrPtr.readPointer();
        if (!oldData.isNull()) {
            FMemory_Free(oldData);
        }
        var n = ptrList.length;
        if (n === 0) {
            arrPtr.writePointer(ptr(0));
            arrPtr.add(8).writeS32(0);
            arrPtr.add(12).writeS32(0);
            return;
        }
        var mem = FMemory_Realloc(ptr(0), uint64(n * 8), 8);
        if (mem.isNull()) {
            arrPtr.writePointer(ptr(0));
            arrPtr.add(8).writeS32(0);
            arrPtr.add(12).writeS32(0);
            return;
        }
        for (var i = 0; i < n; i++) {
            mem.add(i * 8).writePointer(ptrList[i]);
        }
        arrPtr.writePointer(mem);
        arrPtr.add(8).writeS32(n);
        arrPtr.add(12).writeS32(n);
    }

    /**
     * UObject の NamePrivate をプレーン文字列として読み取る。
     * @param {NativePointer} objPtr - 対象 UObject ポインタ。
     * @returns {string} オブジェクト名。
     */
    function readObjectName(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return '';
        }
        var fstr = Memory.alloc(16);
        fstr.writePointer(ptr(0));
        fstr.add(8).writeU32(0);
        fstr.add(12).writeU32(0);
        try {
            FName_GetPlainNameString(objPtr.add(OFFSETS.UObject_NamePrivate), fstr);
            return readFString(fstr);
        } finally {
            var dataPtr = fstr.readPointer();
            if (!dataPtr.isNull()) {
                FMemory_Free(dataPtr);
            }
        }
    }

    /**
     * UObject の所属 UClass 名を取得する。
     * @param {NativePointer} objPtr - 対象 UObject ポインタ。
     * @returns {string} クラス名（失敗時は空文字）。
     */
    function readObjectClassName(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return '';
        }
        var cls = objPtr.add(OFFSETS.UObject_ClassPrivate).readPointer();
        if (cls.isNull()) {
            return '';
        }
        return readObjectName(cls);
    }

    /**
     * 現在の UWorld ポインタと UWorld::TimeSeconds（ゲーム内経過秒）を取得する。
     * @returns {{world: NativePointer, timeSeconds: number}} ワールドポインタと経過秒。
     */
    function getWorldAndTime() {
        var world = gWorldPtr.readPointer();
        if (!world || world.isNull() || isPendingKill(world)) {
            return { world: ptr(0), timeSeconds: 0.0 };
        }
        var t = world.add(OFFSETS.UWorld_TimeSeconds).readFloat();
        if (!Number.isFinite(t)) {
            t = 0.0;
        }
        return { world: world, timeSeconds: t };
    }

    /**
     * 現在追跡中の ADH_GameState ポインタを返す。
     * @returns {NativePointer} ADH_GameState ポインタ。
     */
    function getCurrentGameState() {
        return currentGameState;
    }

    /**
     * 現在追跡中のワールドキー文字列を返す。
     * @returns {string} ワールドキー文字列。
     */
    function getTrackedWorldKey() {
        return trackedWorldKey;
    }

    /**
     * AActor の RootComponent からワールド座標を取得する。
     * @param {NativePointer} actorPtr - 対象 AActor ポインタ。
     * @returns {{x: number, y: number, z: number}|null} 座標オブジェクト（取得不可時は null）。
     */
    function getActorLocation(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return null;
        }
        var rootComp = actorPtr.add(OFFSETS.AActor_RootComponent).readPointer();
        if (!rootComp || rootComp.isNull() || isPendingKill(rootComp)) {
            return null;
        }
        var base = rootComp.add(OFFSETS.USceneComponent_ComponentToWorldTrans);
        var x = base.readFloat();
        var y = base.add(4).readFloat();
        var z = base.add(8).readFloat();
        if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
            return null;
        }
        return { x: x, y: y, z: z };
    }

    /**
     * 2 点間の 3 次元ユークリッド距離を計算する。
     * @param {{x: number, y: number, z: number}} a - 座標 A。
     * @param {{x: number, y: number, z: number}} b - 座標 B。
     * @returns {number} 3 次元距離（UU）。
     */
    function distance3D(a, b) {
        var dx = a.x - b.x;
        var dy = a.y - b.y;
        var dz = a.z - b.z;
        return Math.sqrt(dx * dx + dy * dy + dz * dz);
    }

    /**
     * 対象アクターが生存中の ADH_HumanCharacter であるか判定する。
     * @param {NativePointer} humanPtr - 判定対象アクターポインタ。
     * @returns {boolean} 生存中の人間キャラクターであれば true。
     */
    function isHumanAlive(humanPtr) {
        if (!humanPtr || humanPtr.isNull() || isPendingKill(humanPtr)) {
            return false;
        }
        if (!isA(humanPtr, getHumanClass())) {
            return false;
        }
        return (ADH_Character_IsAlive(humanPtr) & 1) !== 0;
    }

    /**
     * PlayerState / PlayerController / Pawn のいずれかから ADH_PlayerState を解決する。
     * @param {NativePointer} actorPtr - 解決元アクターポインタ。
     * @returns {NativePointer} ADH_PlayerState ポインタ（解決不可時は NULL）。
     */
    function resolvePlayerStateFromActor(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return ptr(0);
        }
        var psClass = getPlayerStateClass();
        if (isA(actorPtr, psClass)) {
            return actorPtr;
        }
        if (isA(actorPtr, getPlayerControllerClass())) {
            var pcPS = actorPtr.add(OFFSETS.ADH_PlayerController_PlayerState).readPointer();
            if (!pcPS.isNull() && !isPendingKill(pcPS) && isA(pcPS, psClass)) {
                return pcPS;
            }
        }
        if (isA(actorPtr, getPawnClass())) {
            var pawnPS = actorPtr.add(OFFSETS.APawn_PlayerState).readPointer();
            if (!pawnPS.isNull() && !isPendingKill(pawnPS) && isA(pawnPS, psClass)) {
                return pawnPS;
            }
        }
        return ptr(0);
    }

    /**
     * PlayerState のオーナーから ADH_PlayerController を取得する。
     * @param {NativePointer} psPtr - ADH_PlayerState ポインタ。
     * @returns {NativePointer} ADH_PlayerController ポインタ（取得不可時は NULL）。
     */
    function getControllerFromPlayerState(psPtr) {
        if (!psPtr || psPtr.isNull() || isPendingKill(psPtr)) {
            return ptr(0);
        }
        var owner = psPtr.add(OFFSETS.AActor_Owner).readPointer();
        if (owner.isNull() || isPendingKill(owner)) {
            return ptr(0);
        }
        if (isA(owner, getPlayerControllerClass())) {
            return owner;
        }
        return ptr(0);
    }

    /**
     * PlayerState に紐づく現在操作中の ADH_HumanCharacter を取得する。
     * @param {NativePointer} psPtr - ADH_PlayerState ポインタ。
     * @returns {NativePointer} ADH_HumanCharacter ポインタ（取得不可時は NULL）。
     */
    function getHumanFromPlayerState(psPtr) {
        var pc = getControllerFromPlayerState(psPtr);
        if (pc.isNull()) {
            return ptr(0);
        }
        var humanClass = getHumanClass();
        var controlled = pc.add(OFFSETS.ADH_PlayerController_ControlledHuman).readPointer();
        if (!controlled.isNull() && !isPendingKill(controlled) && isA(controlled, humanClass)) {
            return controlled;
        }
        var pawn = pc.add(OFFSETS.ADH_PlayerController_Pawn).readPointer();
        if (!pawn.isNull() && !isPendingKill(pawn) && isA(pawn, humanClass)) {
            return pawn;
        }
        return ptr(0);
    }

    /**
     * PlayerState に紐づく現在の APawn（投獄中の PrisonerPawn 含む）を取得する。
     * @param {NativePointer} psPtr - ADH_PlayerState ポインタ。
     * @returns {NativePointer} 現在の APawn ポインタ（取得不可時は NULL）。
     */
    function getCurrentPawnFromPlayerState(psPtr) {
        var pc = getControllerFromPlayerState(psPtr);
        if (pc.isNull()) {
            return ptr(0);
        }
        var pawn = pc.add(OFFSETS.ADH_PlayerController_Pawn).readPointer();
        if (!pawn.isNull() && !isPendingKill(pawn)) {
            return pawn;
        }
        return getHumanFromPlayerState(psPtr);
    }

    /**
     * スペルインスタンスまたは詠唱者引数から術者の ADH_PlayerState を解決する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell インスタンスポインタ。
     * @param {NativePointer} inCasterPtr - 補助用の術者アクターポインタ。
     * @returns {NativePointer} 術者の ADH_PlayerState ポインタ（解決不可時は NULL）。
     */
    function resolveCasterPlayerState(spellPtr, inCasterPtr) {
        var ps = ptr(0);
        if (spellPtr && !spellPtr.isNull()) {
            try {
                ps = UDH_TotemSpell_GetPlayerCaster(spellPtr);
            } catch (e) {
                ps = ptr(0);
            }
            if (ps.isNull()) {
                var rawCaster = spellPtr.add(OFFSETS.UDH_TotemSpell_Caster).readPointer();
                ps = resolvePlayerStateFromActor(rawCaster);
            }
        }
        if (ps.isNull() && inCasterPtr && !inCasterPtr.isNull()) {
            ps = resolvePlayerStateFromActor(inCasterPtr);
        }
        return ps;
    }

    /**
     * 現在の GameState->PlayerArray から有効な ADH_PlayerState の一覧を取得する。
     * @returns {NativePointer[]} 有効な ADH_PlayerState ポインタ配列。
     */
    function getAllPlayerStates() {
        var result = [];
        if (currentGameState.isNull() || isPendingKill(currentGameState)) {
            return result;
        }
        var paPtr = currentGameState.add(OFFSETS.ADH_GameState_PlayerArray);
        var dataPtr = paPtr.readPointer();
        var num = paPtr.add(8).readS32();
        if (dataPtr.isNull() || num <= 0 || num > 64) {
            return result;
        }
        var psClass = getPlayerStateClass();
        for (var i = 0; i < num; i++) {
            var ps = dataPtr.add(i * 8).readPointer();
            if (!ps.isNull() && !isPendingKill(ps) && isA(ps, psClass)) {
                result.push(ps);
            }
        }
        return result;
    }

    /**
     * FWeakObjectPtr を GUObjectArray とシリアル番号照合して生 UObject ポインタへ解決する。
     * @param {NativePointer} weakPtr - FWeakObjectPtr ポインタ。
     * @returns {NativePointer} 有効な UObject ポインタ（無効時は NULL）。
     */
    function resolveWeakObject(weakPtr) {
        if (!weakPtr || weakPtr.isNull()) {
            return ptr(0);
        }
        try {
            var idx = weakPtr.readS32();
            var ser = weakPtr.add(4).readS32();
            if (idx < 0 || ser < 1) {
                return ptr(0);
            }
            var numElements = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_NumElements).readS32();
            if (idx >= numElements) {
                return ptr(0);
            }
            var objectsPtr = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_Objects).readPointer();
            if (objectsPtr.isNull()) {
                return ptr(0);
            }
            var numChunks = gUObjectArrayPtr.add(OFFSETS.FUObjectArray_NumChunks).readS32();
            var chunkIndex = idx >> 16;
            if (chunkIndex < 0 || chunkIndex >= numChunks) {
                return ptr(0);
            }
            var chunkPtr = objectsPtr.add(chunkIndex * 8).readPointer();
            if (chunkPtr.isNull()) {
                return ptr(0);
            }
            var itemPtr = chunkPtr.add((idx & 0xFFFF) * 24);
            var obj = itemPtr.readPointer();
            if (obj.isNull()) {
                return ptr(0);
            }
            if (itemPtr.add(16).readS32() !== ser) {
                return ptr(0);
            }
            var flags = itemPtr.add(8).readU32();
            if (((flags >>> 29) & 1) !== 0) {
                return ptr(0);
            }
            return obj;
        } catch (e) {
            return ptr(0);
        }
    }

    /**
     * アクティブな UDH_TotemSpell インスタンスをゲームスレッド上で安全に即時満了させ、
     * ActiveSpells からの削除とクライアントへのレプリケーションを発火させる。
     * @param {NativePointer} spellPtr - 満了対象の UDH_TotemSpell インスタンスポインタ。
     * @returns {boolean} Expire() を呼び出した場合は true。
     */
    function expireSpell(spellPtr) {
        if (!spellPtr || spellPtr.isNull() || isPendingKill(spellPtr)) {
            return false;
        }
        try {
            if (spellPtr.add(OFFSETS.UDH_TotemSpell_bExpired).readU8() !== 0) {
                return false;
            }
            UDH_TotemSpell_Expire(spellPtr);
            return true;
        } catch (e) {
            return false;
        }
    }

    /**
     * 動的合成済みカスタムスペルの UClass ポインタをクラス名から取得する。
     * @param {string} className - クラス名（例: TS_HellManifest_C）。
     * @returns {NativePointer} 有効な UClass ポインタ（未合成時は NULL）。
     */
    function getSynthesizedSpellClass(className) {
        if (!className) {
            return ptr(0);
        }
        var cls = synthesizedSpellClasses.get(className);
        if (cls && !cls.isNull() && !isPendingKill(cls)) {
            return cls;
        }
        return ptr(0);
    }

    /**
     * UDH_TotemSpell インスタンスの Outer（通常 ADH_SpellManager）が生存しているか判定する。
     * SetIsThrall(0) 等で SpellManager が破棄・PendingKill になった場合の取りこぼし検知に用いる。
     * @param {NativePointer} spellPtr - 対象 UDH_TotemSpell インスタンスポインタ。
     * @returns {boolean} Outer が有効かつ PendingKill でなければ true。
     */
    function isSpellOuterAlive(spellPtr) {
        if (!spellPtr || spellPtr.isNull() || isPendingKill(spellPtr)) {
            return false;
        }
        try {
            var outerPtr = spellPtr.add(OFFSETS.UObject_OuterPrivate).readPointer();
            return !outerPtr.isNull() && !isPendingKill(outerPtr);
        } catch (e) {
            return false;
        }
    }

    /**
     * ADH_GameStateBase::ActiveSpells（+0x338）に残留した指定スペルクラスの FSpellInstance を
     * 存在確認付きで安全に除去し、ForceNetUpdate で全クライアントへ即時レプリケーションする。
     * バニラ ADH_GameStateBase::OnSpellExpired（0xDA2460）は未発見時の Index=-1 チェックを欠くため、
     * 必ず配列内の一致エントリと有限 CastTime を事前検証してから呼び出す。
     * @param {NativePointer} spellClassPtr - 除去対象の UDH_TotemSpell 派生 UClass ポインタ。
     * @param {NativePointer} [gameStatePtr] - 対象 ADH_GameStateBase ポインタ（省略時は追跡中の GameState）。
     * @returns {number} 除去した FSpellInstance 件数。
     */
    function removeSpellClassFromGameStateActiveSpells(spellClassPtr, gameStatePtr) {
        var gs = (gameStatePtr && !gameStatePtr.isNull()) ? gameStatePtr : currentGameState;
        if (!gs || gs.isNull() || isPendingKill(gs)) {
            return 0;
        }
        if (!spellClassPtr || spellClassPtr.isNull() || isPendingKill(spellClassPtr)) {
            return 0;
        }

        var activeSpellsPtr = gs.add(OFFSETS.ADH_GameStateBase_ActiveSpells);
        var removedCount = 0;

        for (var attempt = 0; attempt < 16; attempt++) {
            var dataPtr = activeSpellsPtr.readPointer();
            var num = activeSpellsPtr.add(8).readS32();
            if (dataPtr.isNull() || num <= 0 || num > 64) {
                break;
            }

            var matchedTier = -1;
            for (var i = 0; i < num; i++) {
                var elemPtr = dataPtr.add(i * OFFSETS.FSpellInstance_Size);
                var elemClass = elemPtr.add(OFFSETS.FSpellInstance_SpellClass).readPointer();
                if (!elemClass.equals(spellClassPtr)) {
                    continue;
                }
                var elemCastTime = elemPtr.add(OFFSETS.FSpellInstance_CastTime).readFloat();
                if (!Number.isFinite(elemCastTime) || elemCastTime >= 3.4e38) {
                    continue;
                }
                matchedTier = elemPtr.add(OFFSETS.FSpellInstance_CastTier).readU8();
                break;
            }

            if (matchedTier < 0) {
                break;
            }

            try {
                ADH_GameStateBase_OnSpellExpired(gs, spellClassPtr, matchedTier);
            } catch (eExpire) {
                log('ActiveSpells 残留除去例外: ' + eExpire.message);
                break;
            }

            var afterNum = activeSpellsPtr.add(8).readS32();
            removedCount++;
            if (afterNum >= num) {
                break;
            }
        }

        if (removedCount > 0) {
            try {
                AActor_ForceNetUpdate(gs);
            } catch (eNet) {}
        }
        return removedCount;
    }

    /**
     * 動的合成したカスタムスペルクラスの CDO へ共通属性および各スペル固有設定を反映する。
     * @param {NativePointer} cdo - 合成 UClass の ClassDefaultObject ポインタ。
     * @param {Object} spec - 登録済みスペル定義オブジェクト。
     */
    function configureSpellCdo(cdo, spec) {
        writeOwnedFText(cdo.add(OFFSETS.UDH_TotemSpell_FriendlyName), spec.friendlyName);
        writeOwnedFText(cdo.add(OFFSETS.UDH_TotemSpell_Description), spec.description);
        writeOwnedFString(cdo.add(OFFSETS.UDH_TotemSpell_OnlineCode), spec.onlineCode);

        cdo.add(OFFSETS.UDH_TotemSpell_TargetingType).writeU8(spec.targetingType);
        writeTierTMap(cdo.add(OFFSETS.UDH_TotemSpell_Duration), spec.durationMap, false);
        cdo.add(OFFSETS.UDH_TotemSpell_CooldownTime).writeFloat(spec.cooldownTime);
        if (typeof spec.maxConcurrentGlobal === 'number') {
            cdo.add(OFFSETS.UDH_TotemSpell_MaxConcurrentInstances_Global).writeS32(spec.maxConcurrentGlobal);
        }
        if (typeof spec.maxConcurrentPerPlayer === 'number') {
            cdo.add(OFFSETS.UDH_TotemSpell_MaxConcurrentInstances_PerPlayer).writeS32(spec.maxConcurrentPerPlayer);
        }
        cdo.add(OFFSETS.UDH_TotemSpell_bAllowCorpseTargets).writeU8(spec.allowCorpse ? 1 : 0);
        cdo.add(OFFSETS.UDH_TotemSpell_bAllowDoppelgangerTargets).writeU8(spec.allowDoppelganger ? 1 : 0);
        cdo.add(OFFSETS.UDH_TotemSpell_bDefault).writeU8(0);
        cdo.add(OFFSETS.UDH_TotemSpell_bReleased).writeU8(1);

        var handler = spellHandlersByClass.get(spec.className);
        if (handler && typeof handler.configureCdo === 'function') {
            handler.configureCdo(cdo, spec);
        } else {
            writeOwnedPointerTArray(cdo.add(OFFSETS.UDH_TotemSpell_ValidCastingTargets), []);
        }
    }

    /**
     * 指定スペル定義の UBlueprintGeneratedClass をメモリ上に動的合成（既存時は再利用）し RootSet 保護する。
     * @param {Object} spec - 登録済みスペル定義オブジェクト。
     * @returns {NativePointer} 合成または取得した UClass ポインタ（失敗時は NULL）。
     */
    function synthesizeOrGetSpellClass(spec) {
        var cached = synthesizedSpellClasses.get(spec.className);
        if (cached && !cached.isNull() && !isPendingKill(cached)) {
            return cached;
        }

        var fullPath = spec.packagePath + '.' + spec.className;
        var uClassStatic = UClass_GetPrivateStaticClass();
        var existing = StaticFindObject(uClassStatic, ANY_PACKAGE, Memory.allocUtf16String(fullPath), 0);
        if (existing && !existing.isNull() && !isPendingKill(existing)) {
            synthesizedSpellClasses.set(spec.className, existing);
            addToRootSet(existing);
            return existing;
        }

        var bpgcStatic = UBlueprintGeneratedClass_GetPrivateStaticClass();
        var uObjectStatic = UObject_GetPrivateStaticClass();
        var superClass = spec.isSummoning ? UDH_TotemSpell_Summoning_StaticClass() : UDH_TotemSpell_StaticClass();
        if (bpgcStatic.isNull() || uObjectStatic.isNull() || superClass.isNull()) {
            log('エラー: 基底 UClass 解決失敗 (' + spec.className + ')');
            return ptr(0);
        }

        var pkg = CreatePackage(Memory.allocUtf16String(spec.packagePath));
        if (pkg.isNull()) {
            log('エラー: CreatePackage 失敗 (' + spec.packagePath + ')');
            return ptr(0);
        }
        addToRootSet(pkg);

        var clsNameBuf = Memory.alloc(8);
        FName_CtorWchar(clsNameBuf, Memory.allocUtf16String(spec.className), 1);

        var params = Memory.alloc(0x60);
        params.writeByteArray(new Array(0x60).fill(0));
        FStaticConstructObjectParameters_Ctor(params, bpgcStatic);
        params.add(0x08).writePointer(pkg);               // 親パッケージ（Outer）
        params.add(0x10).writeU64(clsNameBuf.readU64());  // クラス名（Name）
        params.add(0x18).writeU32(0x00000003);            // オブジェクトフラグ（RF_Public | RF_Standalone）

        var cls = StaticConstructObject_Internal(params);
        if (cls.isNull()) {
            log('エラー: StaticConstructObject_Internal 失敗 (' + spec.className + ')');
            return ptr(0);
        }

        cls.add(OFFSETS.UClass_ClassWithin).writePointer(uObjectStatic);
        var cfgNameBuf = Memory.alloc(8);
        FName_CtorWchar(cfgNameBuf, Memory.allocUtf16String('Engine'), 1);
        cls.add(OFFSETS.UClass_ClassConfigName).writeU64(cfgNameBuf.readU64());

        UClass_SetSuperStruct(cls, superClass);
        UClass_Bind(cls);
        // SetSuperStruct / Bind が基底ネイティブクラスから CLASS_Native（0x800）を引き継ぐため解除し、
        // 実 BlueprintGeneratedClass と同一フラグ（0x00040010）を付与して CDO プロパティ複製を有効化する
        var rawFlags = cls.add(OFFSETS.UClass_ClassFlags).readU32();
        cls.add(OFFSETS.UClass_ClassFlags).writeU32(((rawFlags & ~0x00000800) | 0x00040010) >>> 0);
        UStruct_StaticLink(cls, 1);

        var cdo = UClass_CreateDefaultObject(cls);
        UClass_AssembleReferenceTokenStream(cls, 1);
        UClass_SetUpRuntimeReplicationData(cls);

        addToRootSet(cls);
        if (!cdo.isNull()) {
            addToRootSet(cdo);
            configureSpellCdo(cdo, spec);
            // CDO の差分プロパティを CustomPropertyList へ登録し、詠唱時の生成インスタンスへネイティブ複製させる
            UBlueprintGeneratedClass_UpdateCustomPropertyListForPostConstruction(cls);
        }

        synthesizedSpellClasses.set(spec.className, cls);
        return cls;
    }

    /**
     * クライアント専用 VFX 等の複製 AActor 派生 UBlueprintGeneratedClass をメモリ上に動的合成し RootSet 保護する。
     * SuperClass を AActor、追加複製変数・RPC をゼロとすることでクライアント側調理済み BP と
     * ClassNetCacheChecksum を完全一致させ、サーバーからのスポーン・破棄をネイティブ複製させる。
     * @param {string} packagePath - アセットパッケージパス（例: /Game/Mods/TotemSpells/Example/BP_ExampleVFX）。
     * @param {string} className - クラス名（例: BP_ExampleVFX_C）。
     * @returns {NativePointer} 合成または取得した UClass ポインタ（失敗時は NULL）。
     */
    function synthesizeOrGetReplicatedActorClass(packagePath, className) {
        if (!packagePath || !className) {
            return ptr(0);
        }
        var fullPath = packagePath + '.' + className;
        var cached = synthesizedActorClasses.get(fullPath);
        if (cached && !cached.isNull() && !isPendingKill(cached)) {
            return cached;
        }

        var uClassStatic = UClass_GetPrivateStaticClass();
        var existing = StaticFindObject(uClassStatic, ANY_PACKAGE, Memory.allocUtf16String(fullPath), 0);
        if (existing && !existing.isNull() && !isPendingKill(existing)) {
            synthesizedActorClasses.set(fullPath, existing);
            addToRootSet(existing);
            return existing;
        }

        var bpgcStatic = UBlueprintGeneratedClass_GetPrivateStaticClass();
        var uObjectStatic = UObject_GetPrivateStaticClass();
        var superClass = AActor_GetPrivateStaticClass();
        if (bpgcStatic.isNull() || uObjectStatic.isNull() || superClass.isNull()) {
            log('エラー: 複製アクター基底 UClass 解決失敗 (' + className + ')');
            return ptr(0);
        }

        var pkg = CreatePackage(Memory.allocUtf16String(packagePath));
        if (pkg.isNull()) {
            log('エラー: CreatePackage 失敗 (' + packagePath + ')');
            return ptr(0);
        }
        addToRootSet(pkg);

        var clsNameBuf = Memory.alloc(8);
        FName_CtorWchar(clsNameBuf, Memory.allocUtf16String(className), 1);

        var params = Memory.alloc(0x60);
        params.writeByteArray(new Array(0x60).fill(0));
        FStaticConstructObjectParameters_Ctor(params, bpgcStatic);
        params.add(0x08).writePointer(pkg);
        params.add(0x10).writeU64(clsNameBuf.readU64());
        params.add(0x18).writeU32(0x00000003); // RF_Public | RF_Standalone

        var cls = StaticConstructObject_Internal(params);
        if (cls.isNull()) {
            log('エラー: 複製アクター StaticConstructObject_Internal 失敗 (' + className + ')');
            return ptr(0);
        }

        cls.add(OFFSETS.UClass_ClassWithin).writePointer(uObjectStatic);
        var cfgNameBuf = Memory.alloc(8);
        FName_CtorWchar(cfgNameBuf, Memory.allocUtf16String('Engine'), 1);
        cls.add(OFFSETS.UClass_ClassConfigName).writeU64(cfgNameBuf.readU64());

        UClass_SetSuperStruct(cls, superClass);
        UClass_Bind(cls);
        var rawFlags = cls.add(OFFSETS.UClass_ClassFlags).readU32();
        cls.add(OFFSETS.UClass_ClassFlags).writeU32(((rawFlags & ~0x00000800) | 0x00040010) >>> 0);
        UStruct_StaticLink(cls, 1);

        var cdo = UClass_CreateDefaultObject(cls);
        UClass_AssembleReferenceTokenStream(cls, 1);
        UClass_SetUpRuntimeReplicationData(cls);

        addToRootSet(cls);
        if (!cdo.isNull()) {
            addToRootSet(cdo);
            // bAlwaysRelevant=1(0x08), bReplicateMovement=0(~0x10), bHidden=0(~0x20)
            var f58 = cdo.add(OFFSETS.AActor_NetFlags58).readU8();
            cdo.add(OFFSETS.AActor_NetFlags58).writeU8(((f58 | 0x08) & ~0x30) & 0xFF);
            // bNetLoadOnClient=1(0x01), bCanBeDamaged=0(~0x80)
            var f59 = cdo.add(OFFSETS.AActor_NetFlags59).readU8();
            cdo.add(OFFSETS.AActor_NetFlags59).writeU8(((f59 | 0x01) & ~0x80) & 0xFF);
            // bReplicates=1(0x01), RemoteRole=ROLE_SimulatedProxy(1)
            var f5B = cdo.add(OFFSETS.AActor_NetFlags5B).readU8();
            cdo.add(OFFSETS.AActor_NetFlags5B).writeU8((f5B | 0x01) & 0xFF);
            cdo.add(OFFSETS.AActor_RemoteRole).writeU8(1);
            cdo.add(OFFSETS.AActor_NetUpdateFrequency).writeFloat(10.0);
            cdo.add(OFFSETS.AActor_MinNetUpdateFrequency).writeFloat(2.0);
            UBlueprintGeneratedClass_UpdateCustomPropertyListForPostConstruction(cls);
        }

        synthesizedActorClasses.set(fullPath, cls);
        return cls;
    }

    /**
     * 動的合成した複製 AActor へ非複製 USceneComponent を RootComponent として接続・登録する。
     * UPackageMapClient::SerializeNewActor（0x26B1914）が RootComponent->ComponentToWorld から
     * 初期ワールド座標を読み取ってクライアントへ配信できるようにする。
     * @param {NativePointer} actorPtr - 対象の AActor インスタンスポインタ。
     * @param {{x: number, y: number, z: number}} loc - 初期配置ワールド座標。
     * @returns {NativePointer} 接続した USceneComponent ポインタ（失敗時は NULL）。
     */
    function attachDefaultSceneRoot(actorPtr, loc) {
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return ptr(0);
        }
        var existingRoot = actorPtr.add(OFFSETS.AActor_RootComponent).readPointer();
        if (!existingRoot.isNull() && !isPendingKill(existingRoot)) {
            return existingRoot;
        }
        var sceneCls = USceneComponent_GetPrivateStaticClass();
        if (sceneCls.isNull()) {
            return ptr(0);
        }

        var compNameBuf = Memory.alloc(8);
        FName_CtorWchar(compNameBuf, Memory.allocUtf16String('DefaultSceneRoot'), 1);

        var params = Memory.alloc(0x60);
        params.writeByteArray(new Array(0x60).fill(0));
        FStaticConstructObjectParameters_Ctor(params, sceneCls);
        params.add(0x08).writePointer(actorPtr);
        params.add(0x10).writeU64(compNameBuf.readU64());
        params.add(0x18).writeU32(0);

        var comp = StaticConstructObject_Internal(params);
        if (comp.isNull()) {
            return ptr(0);
        }
        if (comp.add(OFFSETS.UActorComponent_OwnerPrivate).readPointer().isNull()) {
            comp.add(OFFSETS.UActorComponent_OwnerPrivate).writePointer(actorPtr);
        }
        comp.add(OFFSETS.USceneComponent_Mobility).writeU8(2); // EComponentMobility::Movable
        if (loc && Number.isFinite(loc.x) && Number.isFinite(loc.y) && Number.isFinite(loc.z)) {
            var relPtr = comp.add(OFFSETS.USceneComponent_RelativeLocation);
            relPtr.writeFloat(loc.x);
            relPtr.add(4).writeFloat(loc.y);
            relPtr.add(8).writeFloat(loc.z);
        }
        AActor_SetRootComponent(actorPtr, comp);
        UActorComponent_RegisterComponent(comp);
        return comp;
    }

    /**
     * ポインタ型 TArray へ重複なし・必要時自動リサイズ付きで要素を追加する。
     * @param {NativePointer} tarrayPtr - 対象 TArray ポインタ。
     * @param {NativePointer} elemPtr - 追加する要素ポインタ。
     * @returns {{added: boolean, index?: number, newNum?: number, reason?: string}} 追加結果。
     */
    function appendUniquePointerToTArray(tarrayPtr, elemPtr) {
        var dataPtr = tarrayPtr.readPointer();
        var num = tarrayPtr.add(8).readS32();
        var max = tarrayPtr.add(12).readS32();
        if (num < 0 || max < 0 || num > 256 || max > 256) {
            return { added: false, reason: 'bounds(' + num + '/' + max + ')' };
        }
        if (num > 0 && dataPtr.isNull()) {
            return { added: false, reason: 'null_data' };
        }
        for (var i = 0; i < num; i++) {
            var cur = dataPtr.add(i * 8).readPointer();
            if (cur.equals(elemPtr)) {
                return { added: false, reason: 'exists@' + i };
            }
        }
        if (num >= max) {
            var newMax = max < 16 ? 16 : max * 2;
            var newData = FMemory_Realloc(dataPtr, uint64(newMax * 8), 8);
            if (newData.isNull()) {
                return { added: false, reason: 'realloc_failed' };
            }
            dataPtr = newData;
            tarrayPtr.writePointer(dataPtr);
            tarrayPtr.add(12).writeS32(newMax);
        }
        dataPtr.add(num * 8).writePointer(elemPtr);
        tarrayPtr.add(8).writeS32(num + 1);
        return { added: true, index: num, newNum: num + 1 };
    }

    /**
     * ThrallSpells TArray の要素クラス名をログ出力用サマリ文字列へ整形する。
     * @param {NativePointer} tarrayPtr - ThrallSpells TArray ポインタ。
     * @returns {string} 整形済み一覧文字列。
     */
    function formatSpellArraySummary(tarrayPtr) {
        var dataPtr = tarrayPtr.readPointer();
        var num = tarrayPtr.add(8).readS32();
        if (dataPtr.isNull() || num <= 0 || num > 64) {
            return '[]';
        }
        var parts = [];
        for (var i = 0; i < num; i++) {
            var elem = dataPtr.add(i * 8).readPointer();
            parts.push('[' + i + ']=' + (elem.isNull() ? 'null' : readObjectName(elem)));
        }
        return parts.join(', ');
    }

    /**
     * 指定した GameInstance（CDO または LIVE）の ThrallSpells へ登録済みカスタムスペルを所定順序で合成・登録する。
     * @param {NativePointer} targetPtr - UDH_GameInstance インスタンスまたは CDO ポインタ。
     * @param {string} sourceTag - ログ出力用の呼び出し元タグ。
     */
    function registerAllCustomSpellsIntoTarget(targetPtr, sourceTag) {
        if (!targetPtr || targetPtr.isNull() || inSpellRegistration || registeredSpellSpecs.length === 0) {
            return;
        }
        var key = targetPtr.toString();
        var thrallSpellsPtr = targetPtr.add(OFFSETS.UDH_GameInstance_ThrallSpells);
        var beforeNum = thrallSpellsPtr.add(8).readS32();
        if (registeredTargetKeys.has(key) && beforeNum >= 5 + registeredSpellSpecs.length) {
            return;
        }

        inSpellRegistration = true;
        try {
            log('スペル合成・登録開始 [' + sourceTag + ' @ ' + targetPtr + '] 既存 ThrallSpells=' + beforeNum);
            var okCount = 0;
            for (var i = 0; i < registeredSpellSpecs.length; i++) {
                var spec = registeredSpellSpecs[i];
                try {
                    var clsPtr = synthesizeOrGetSpellClass(spec);
                    if (!clsPtr || clsPtr.isNull()) {
                        log('  [FAIL] 合成失敗: ' + spec.className);
                        continue;
                    }
                    var res = appendUniquePointerToTArray(thrallSpellsPtr, clsPtr);
                    okCount++;
                    log('  [OK] ' + spec.className + ' @ ' + clsPtr + ' (OnlineCode=' + spec.onlineCode + ', TT=' + spec.targetingType + ', array=' + (res.added ? ('added@' + res.index) : res.reason) + ')');
                    if (Array.isArray(spec.replicatedActorClasses)) {
                        for (var rIdx = 0; rIdx < spec.replicatedActorClasses.length; rIdx++) {
                            var actorSpec = spec.replicatedActorClasses[rIdx];
                            if (actorSpec && actorSpec.packagePath && actorSpec.className) {
                                var actorClsPtr = synthesizeOrGetReplicatedActorClass(actorSpec.packagePath, actorSpec.className);
                                log('  [' + (actorClsPtr.isNull() ? 'FAIL' : 'OK') + '] 複製アクター ' + actorSpec.className + ' @ ' + actorClsPtr);
                            }
                        }
                    }
                } catch (e) {
                    log('  [ERR] ' + spec.className + ': ' + e.message);
                }
            }

            var afterNum = thrallSpellsPtr.add(8).readS32();
            if (okCount === registeredSpellSpecs.length) {
                registeredTargetKeys.add(key);
            }
            log('スペル合成・登録完了 [' + sourceTag + ']: 成功=' + okCount + '/' + registeredSpellSpecs.length + ', ThrallSpells=' + beforeNum + ' -> ' + afterNum);
            log('ThrallSpells 一覧 [' + sourceTag + ']: ' + formatSpellArraySummary(thrallSpellsPtr));
        } finally {
            inSpellRegistration = false;
        }
    }

    /**
     * GameInstance の CDO と LIVE インスタンス双方へカスタムスペルを登録する。
     * @param {NativePointer} giPtr - ライブ UDH_GameInstance ポインタ。
     * @param {string} sourceTag - ログ出力用の契機タグ。
     */
    function registerLiveAndCdoGameInstance(giPtr, sourceTag) {
        if (!giPtr || giPtr.isNull()) {
            return;
        }
        try {
            var giClass = giPtr.add(OFFSETS.UObject_ClassPrivate).readPointer();
            if (!giClass.isNull()) {
                var giCdo = giClass.add(OFFSETS.UClass_ClassDefaultObject).readPointer();
                if (!giCdo.isNull() && !giCdo.equals(giPtr)) {
                    registerAllCustomSpellsIntoTarget(giCdo, sourceTag + ':CDO');
                }
            }
        } catch (e) {}
        registerAllCustomSpellsIntoTarget(giPtr, sourceTag + ':LIVE');
    }

    /**
     * ワールド切替を検知した場合に全登録スペルのランタイム状態を初期化する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     */
    function resetRuntimeStateIfWorldChanged(worldPtr) {
        var key = worldPtr && !worldPtr.isNull() ? worldPtr.toString() : '';
        if (key !== trackedWorldKey) {
            trackedWorldKey = key;
            for (var i = 0; i < worldResetHandlers.length; i++) {
                try {
                    worldResetHandlers[i](worldPtr);
                } catch (e) {}
            }
        }
    }

    /**
     * 個別スペルモジュールからスペル定義およびイベントハンドラを中央ディスパッチャへ登録する。
     * ThrallSpells [5..10] のクライアント順序一致を保証するため orderIndex 昇順で整列する。
     * @param {Object} entry - スペル定義およびハンドラ群。
     */
    function registerSpell(entry) {
        if (!entry || !entry.spec || !entry.spec.className) {
            return;
        }
        var clsName = entry.spec.className;
        if (!spellHandlersByClass.has(clsName)) {
            registeredSpellSpecs.push(entry.spec);
            registeredSpellSpecs.sort(function (a, b) {
                var oa = typeof a.orderIndex === 'number' ? a.orderIndex : 999;
                var ob = typeof b.orderIndex === 'number' ? b.orderIndex : 999;
                return oa - ob;
            });
        }
        spellHandlersByClass.set(clsName, entry);

        if (typeof entry.onTick === 'function') {
            tickHandlers.push(entry.onTick);
        }
        if (typeof entry.onDied === 'function') {
            onDiedHandlers.push(entry.onDied);
        }
        if (typeof entry.onWorldReset === 'function') {
            worldResetHandlers.push(entry.onWorldReset);
        }
    }

    /**
     * 退避済みのバニラ UDH_TotemSpell::IsValidCastingTarget を呼び出す。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 判定対象 AActor ポインタ。
     * @returns {boolean} バニラ判定で有効であれば true。
     */
    function callOrigIsValidCastingTarget(spellPtr, targetPtr) {
        if (!origIsValidCastingTarget || !spellPtr || spellPtr.isNull() || !targetPtr || targetPtr.isNull()) {
            return false;
        }
        return (origIsValidCastingTarget(spellPtr, targetPtr) & 1) !== 0;
    }

    /**
     * UDH_TotemSpell::IsValidCastingTarget の中央ディスパッチ置換ハンドラ。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 判定対象 AActor ポインタ。
     * @returns {number} 有効なら 1、無効なら 0。
     */
    function handleIsValidCastingTarget(spellPtr, targetPtr) {
        try {
            var clsName = readObjectClassName(spellPtr);
            var handler = spellHandlersByClass.get(clsName);
            if (handler && typeof handler.isValidCastingTarget === 'function') {
                return handler.isValidCastingTarget(spellPtr, targetPtr) ? 1 : 0;
            }
        } catch (e) {}
        return origIsValidCastingTarget ? origIsValidCastingTarget(spellPtr, targetPtr) : 0;
    }

    /**
     * UDH_TotemSpell::CanCast の中央ディスパッチ置換ハンドラ。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {number} 詠唱可能なら 1、不可なら 0。
     */
    function handleCanCast(spellPtr, inCasterPtr) {
        try {
            var clsName = readObjectClassName(spellPtr);
            var handler = spellHandlersByClass.get(clsName);
            if (handler && typeof handler.canCast === 'function') {
                return handler.canCast(spellPtr, inCasterPtr) ? 1 : 0;
            }
        } catch (e) {
            log('CanCast 例外: ' + e.message);
        }
        return origCanCast ? origCanCast(spellPtr, inCasterPtr) : 0;
    }

    /**
     * UDH_TotemSpell::DoSpellEffects の中央ディスパッチ置換ハンドラ。
     * 独自実行スペルはハンドラへ委譲し、ネイティブ召喚併用スペルは元関数実行後に追跡フックを呼び出す。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 対象 AActor ポインタ。
     * @returns {number} 発動成功なら 1、失敗なら 0。
     */
    function handleDoSpellEffects(spellPtr, targetPtr) {
        var clsName = '';
        var handler = null;
        try {
            clsName = readObjectClassName(spellPtr);
            handler = spellHandlersByClass.get(clsName) || null;
            if (handler && typeof handler.doSpellEffects === 'function') {
                return handler.doSpellEffects(spellPtr, targetPtr) ? 1 : 0;
            }
        } catch (e) {
            log('DoSpellEffects 独自ハンドラ例外 (' + clsName + '): ' + e.message);
            return 0;
        }

        var res = origDoSpellEffects ? origDoSpellEffects(spellPtr, targetPtr) : 0;
        if (handler && typeof handler.afterNativeDoSpellEffects === 'function' && (res & 1) !== 0) {
            try {
                handler.afterNativeDoSpellEffects(spellPtr, targetPtr, res);
            } catch (e2) {
                log('DoSpellEffects 事後追跡例外 (' + clsName + '): ' + e2.message);
            }
        }
        return res;
    }

    /**
     * UDH_TotemSpell::OnCast の中央ディスパッチ置換ハンドラ。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} worldContextPtr - ワールドコンテキストポインタ。
     */
    function handleOnCast(spellPtr, worldContextPtr) {
        try {
            var clsName = readObjectClassName(spellPtr);
            var handler = spellHandlersByClass.get(clsName);
            if (handler && handler.suppressDefaultOnCast) {
                return;
            }
        } catch (e) {}
        if (origOnCast) {
            origOnCast(spellPtr, worldContextPtr);
        }
    }

    /**
     * UDH_TotemSpell::OnExpired の中央ディスパッチ置換ハンドラ。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} worldContextPtr - ワールドコンテキストポインタ。
     */
    function handleOnExpired(spellPtr, worldContextPtr) {
        var clsName = '';
        try {
            clsName = readObjectClassName(spellPtr);
            var handler = spellHandlersByClass.get(clsName);
            if (handler) {
                if (typeof handler.onExpired === 'function') {
                    handler.onExpired(spellPtr, worldContextPtr);
                }
                if (handler.suppressDefaultOnExpired) {
                    return;
                }
            }
        } catch (e) {
            log('OnExpired 例外 (' + clsName + '): ' + e.message);
        }
        if (origOnExpired) {
            origOnExpired(spellPtr, worldContextPtr);
        }
    }

    /**
     * UDH_GameInstance::Init 入口フック。GameInstance ポインタを退避する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: UDH_GameInstance*）。
     */
    function onGameInstanceInitEnter(args) {
        this.gi = ptr(0);
        try {
            this.gi = args[0];
        } catch (e) {}
    }

    /**
     * UDH_GameInstance::Init 出口フック。初期化直後に CDO / LIVE 双方へカスタムスペルを合成登録する。
     */
    function onGameInstanceInitLeave() {
        try {
            if (this.gi && !this.gi.isNull()) {
                registerLiveAndCdoGameInstance(this.gi, 'UDH_GameInstance::Init');
            }
        } catch (e) {
            log('Init 登録例外: ' + e.message);
        }
    }

    /**
     * ADH_GameState::HandleMatchHasStarted 入口フック（フォールバック登録経路）。
     */
    function onHandleMatchHasStartedEnter() {
        try {
            var wt = getWorldAndTime();
            if (wt.world.isNull()) {
                return;
            }
            var gi = wt.world.add(OFFSETS.UWorld_OwningGameInstance).readPointer();
            if (gi && !gi.isNull()) {
                registerLiveAndCdoGameInstance(gi, 'HandleMatchHasStarted');
            }
        } catch (e) {}
    }

    /**
     * ADH_PlayerController::SetEquippedSpells_Implementation 入口フック（装備 RPC 診断ログ）。
     * @param {NativePointer[]} args - フック引数配列（args[0]: PC*, args[1]: TArray<UClass*>*）。
     */
    function onSetEquippedSpellsEnter(args) {
        try {
            var arrPtr = args[1];
            if (!arrPtr || arrPtr.isNull()) {
                return;
            }
            var dataPtr = arrPtr.readPointer();
            var num = arrPtr.add(8).readS32();
            if (num < 0 || num > 16) {
                return;
            }
            var names = [];
            for (var i = 0; i < num; i++) {
                var sp = dataPtr.isNull() ? ptr(0) : dataPtr.add(i * 8).readPointer();
                names.push(sp.isNull() ? 'null' : readObjectName(sp));
            }
            log('[RPC SetEquippedSpells] pc=' + args[0] + ' count=' + num + ' -> [' + names.join(', ') + ']');
        } catch (e) {}
    }

    /**
     * ADH_PlayerController::CastTotemSpell_Implementation 入口フック（詠唱 RPC 診断ログ）。
     * @param {NativePointer[]} args - フック引数配列（args[0]: PC*, args[1]: SpellClass*, args[2]: Target*）。
     */
    function onCastTotemSpellEnter(args) {
        try {
            var spellCls = args[1];
            var clsName = (!spellCls || spellCls.isNull()) ? 'null' : readObjectName(spellCls);
            log('[RPC CastTotemSpell] pc=' + args[0] + ' spell=' + clsName + ' target=' + args[2]);
        } catch (e) {}
    }

    /**
     * ADH_Character::OnDied 入口フック。各スペルへキャラクター死亡イベントを通知する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_Character*）。
     */
    function onCharacterOnDiedEnter(args) {
        try {
            var charPtr = args[0];
            for (var i = 0; i < onDiedHandlers.length; i++) {
                try {
                    onDiedHandlers[i](charPtr);
                } catch (e) {}
            }
        } catch (eOuter) {}
    }

    /**
     * ADH_GameState::Tick 入口フック。ワールド切替検知と各スペルの Tick 更新を駆動する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_GameState*）。
     */
    function onGameStateTickEnter(args) {
        try {
            currentGameState = args[0];
            var wt = getWorldAndTime();
            if (wt.world.isNull()) {
                return;
            }
            resetRuntimeStateIfWorldChanged(wt.world);
            for (var i = 0; i < tickHandlers.length; i++) {
                try {
                    tickHandlers[i](wt, currentGameState);
                } catch (eTick) {}
            }
        } catch (e) {}
    }

    // ========================================================================
    // 3. 共有名前空間公開・中央フック登録
    // ========================================================================

    globalThis.__dhTotemSpells = {
        moduleBase: moduleBase,
        RVA: RVA,
        OFFSETS: OFFSETS,
        pinnedCallbacks: pinnedCallbacks,
        log: log,
        getHumanClass: getHumanClass,
        getPlayerStateClass: getPlayerStateClass,
        getPlayerControllerClass: getPlayerControllerClass,
        getPawnClass: getPawnClass,
        loadVanillaClass: loadVanillaClass,
        isPendingKill: isPendingKill,
        addToRootSet: addToRootSet,
        isA: isA,
        readFString: readFString,
        writeOwnedFString: writeOwnedFString,
        writeOwnedFText: writeOwnedFText,
        writeTierTMap: writeTierTMap,
        writeOwnedPointerTArray: writeOwnedPointerTArray,
        readObjectName: readObjectName,
        readObjectClassName: readObjectClassName,
        getWorldAndTime: getWorldAndTime,
        getCurrentGameState: getCurrentGameState,
        getTrackedWorldKey: getTrackedWorldKey,
        getActorLocation: getActorLocation,
        distance3D: distance3D,
        isHumanAlive: isHumanAlive,
        resolvePlayerStateFromActor: resolvePlayerStateFromActor,
        getControllerFromPlayerState: getControllerFromPlayerState,
        getHumanFromPlayerState: getHumanFromPlayerState,
        getCurrentPawnFromPlayerState: getCurrentPawnFromPlayerState,
        resolveCasterPlayerState: resolveCasterPlayerState,
        getAllPlayerStates: getAllPlayerStates,
        resolveWeakObject: resolveWeakObject,
        expireSpell: expireSpell,
        getSynthesizedSpellClass: getSynthesizedSpellClass,
        isSpellOuterAlive: isSpellOuterAlive,
        removeSpellClassFromGameStateActiveSpells: removeSpellClassFromGameStateActiveSpells,
        synthesizeOrGetReplicatedActorClass: synthesizeOrGetReplicatedActorClass,
        attachDefaultSceneRoot: attachDefaultSceneRoot,
        callOrigIsValidCastingTarget: callOrigIsValidCastingTarget,
        resetRuntimeStateIfWorldChanged: resetRuntimeStateIfWorldChanged,
        registerSpell: registerSpell
    };

    // GameInstance スペル合成登録フックおよび RPC 診断ログ
    Interceptor.attach(moduleBase.add(RVA.UDH_GameInstance_Init), {
        onEnter: onGameInstanceInitEnter,
        onLeave: onGameInstanceInitLeave
    });
    Interceptor.attach(moduleBase.add(RVA.ADH_GameState_HandleMatchHasStarted), {
        onEnter: onHandleMatchHasStartedEnter
    });
    Interceptor.attach(moduleBase.add(RVA.ADH_PC_SetEquippedSpells_Impl), {
        onEnter: onSetEquippedSpellsEnter
    });
    Interceptor.attach(moduleBase.add(RVA.ADH_PC_CastTotemSpell_Impl), {
        onEnter: onCastTotemSpellEnter
    });

    // トーテムスペル共通ディスパッチフック（replaceFast: onLeave 消費 0）
    origIsValidCastingTarget = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_TotemSpell_IsValidCastingTarget), isValidCastingTargetCb),
        'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origCanCast = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_TotemSpell_CanCast), canCastCb),
        'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origDoSpellEffects = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_TotemSpell_DoSpellEffects), doSpellEffectsCb),
        'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origOnCast = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_TotemSpell_OnCast), onCastCb),
        'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origOnExpired = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_TotemSpell_OnExpired), onExpiredCb),
        'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );

    // 共通キャラクター死亡・ゲームスレッド Tick フック（onEnter のみ）
    Interceptor.attach(moduleBase.add(RVA.ADH_Character_OnDied), {
        onEnter: onCharacterOnDiedEnter
    });
    Interceptor.attach(moduleBase.add(RVA.ADH_GameState_Tick), {
        onEnter: onGameStateTickEnter
    });

    log('カスタムスペル基盤 Option C 初期化完了（完全ゼロ資産・純JS UClass 合成ディスパッチャ）');
})();
