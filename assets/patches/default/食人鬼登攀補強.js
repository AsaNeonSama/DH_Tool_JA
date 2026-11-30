/**
 * @file 食人鬼登攀補強パッチ（デフォルト自動注入）。
 * 食人鬼（ADH_CannibalCharacter）に対し、45 m（4500 UU）以内の完全な可歩行 NavMesh 経路を
 * 優先しつつ、迂回路がない急斜面・垂直氷壁・高崖（Expanse 旧/新マップの 25〜55 m 級岸壁含む）での
 * スタックを解消する 2 段階登攀補強と、軍艦・舷梯への乗船を完全に禁止する 3 層登船防止ガードを提供する。
 * バニラ BP_CannibalController_C / ThreatTable / TargetCharacter と完全互換を維持し、
 * 通常野生動物（狼・熊・野生ネズミ・兎・アザラシ等）には一切干渉しない。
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

    // 78 度可歩行斜面および 75 度復帰ヒステリシス判定用コサイン閾値
    var WALKABLE_SLOPE_COS_78 = Math.cos(78.0 * Math.PI / 180.0);
    var WALKABLE_RECOVER_COS_75 = Math.cos(75.0 * Math.PI / 180.0);
    var MAX_GANGWAY_CACHE = 2048;
    // ENavigationQueryResult::Success（完全な可歩行 NavMesh 経路が成立した場合の戻り値）
    var NAV_QUERY_RESULT_SUCCESS = 3;

    var CONFIG = {
        walkableFloorAngleDeg: 78.0,
        minMaxStepHeightUU: 75.0,
        meleeExemptDistUU: 220.0,
        climbExitDistUU: 180.0,
        stuckCheckIntervalSec: 0.70,
        stuckMinProgressUU: 70.0,
        // 45 m（4500 UU）以内に完全な可歩行 NavMesh 経路がある場合は壁登りを抑止して通常移動を優先する
        navWalkablePriorityMaxDistUU: 4500.0,
        // NavMesh 端点投影誤差を見込んだ直線距離の高速除外マージン（UU）
        navQueryFastRejectMarginUU: 1000.0,
        elevatedDzUU: 95.0,
        elevatedMaxXyUU: 2200.0,
        closeWallXyUU: 900.0,
        minCloseProgressUU: 90.0,
        minZProgressUU: 45.0,
        vaultVelZNormal: 520.0,
        vaultVelZUphill: 560.0,
        vaultUphillDeltaZUU: 40.0,
        vaultVelXY: 420.0,
        vaultCooldownSec: 1.2,
        climbFlySpeed: 900.0,
        climbVelZ: 480.0,
        climbVelXY: 210.0,
        climbBackoffVelXY: 220.0,
        climbBackoffVelZ: 280.0,
        climbBackoffSec: 0.30,
        crestVelXY: 460.0,
        crestVelZ: -40.0,
        crestDurationSec: 0.42,
        climbTopMarginUU: 35.0,
        climbMinClearanceUU: 150.0,
        climbMaxDurationSec: 18.0,
        climbMaxZGainUU: 6500.0,
        climbMaxNoZCount: 6,
        climbCooldownSec: 0.85,
        climbStuckGraceSec: 1.5,

        // 78 度未満の歩行可能斜面への傾角復帰判定パラメータ
        slopeRecoverGraceSec: 0.30,
        slopeRecoverMinZGainUU: 35.0,
        slopeCheckIntervalSec: 0.12,
        slopeRecoverMaxFloorDistUU: 45.0,
        slopeRecoverHitsNeeded: 2,

        // 軍艦・舷梯の登船防止ガード（Departure_Persistent 実測境界基準）
        shipBroadphaseRadiusUU: 3600.0,
        shipObbMinX: -2580.0,
        shipObbMaxX: 2060.0,
        shipObbMinY: -530.0,
        shipObbMaxY: 530.0,
        shipObbMinZ: -350.0,
        shipObbMaxZ: 3700.0,
        shipForwardTraceDistUU: 260.0,
        shipMidClimbTraceIntervalSec: 0.15
    };

    // DreadHungerServer-Win64-Shipping.pdb 検証済み RVA 一覧
    var RVA = {
        GUObjectArray: 0x45C40C8,
        GWorld: 0x46ED420,
        FMemory_Free: 0x105DD50,
        FName_GetPlainNameString: 0x11604F0,
        FCollisionResponseParams_DefaultResponseParam: 0x46C6EA8,

        ADH_CannibalCharacter_GetPrivateStaticClass: 0xE9F130,
        ADH_HumanCharacter_GetPrivateStaticClass: 0xEC3DA0,
        ADH_AIController_GetPrivateStaticClass: 0xE98330,
        ADH_Warship_GetPrivateStaticClass: 0xF05BF0,

        UDH_GameplayStatics_GetWarship: 0xE91C00,
        ADH_AIController_OnPossess: 0xD615A0,
        ADH_AIControllerMonster_CharacterStuck: 0xD4CA50,
        ADH_AnimalCharacter_BeginPlay: 0xD48B30,
        ADH_AnimalCharacter_Destroyed: 0xD4FDA0,
        ADH_Character_OnDied: 0xEA11C0,
        ADH_Character_IsAlive: 0xD5C850,
        ADH_GameState_Tick: 0xDAD420,
        AAIController_StopMovement: 0x2D7A130,
        AAIController_GetMoveStatus: 0x2D6BFB0,
        AAIController_HasPartialPath: 0x2D6D670,
        AActor_K2_SetActorRotation: 0x22E1260,
        AActor_GetWorldTimerManager: 0x22DDC30,
        FTimerManager_FindTimer: 0x28F2D80,
        FTimerManager_InternalClearTimer: 0x28F6A00,
        FCollisionQueryParams_Ctor: 0x23C7DE0,
        FCollisionQueryParams_AddIgnoredActor: 0x23CA2D0,
        UWorld_LineTraceSingleByChannel: 0x2400340,
        UCharacterMovementComponent_IsWalkable: 0x241D1E0,
        UCharacterMovementComponent_K2_FindFloor: 0x241D5A0,
        UCharacterMovementComponent_SetWalkableFloorAngle: 0x242E4E0,
        UCharacterMovementComponent_SetMovementMode: 0x242D7D0,
        UNavigationSystemV1_GetPathLength: 0x2C8E320
    };

    // WinDump および逆アセンブル検証済み構造体オフセット
    var OFFSETS = {
        UObject_InternalIndex: 0x0C,
        UObject_ClassPrivate: 0x10,
        UObject_NamePrivate: 0x18,
        UStruct_ChainArray: 0x30,
        UStruct_ChainDepth: 0x38,
        FUObjectArray_Objects: 0x10,
        FUObjectArray_NumElements: 0x24,
        FUObjectArray_NumChunks: 0x2C,

        UActorComponent_OwnerPrivate: 0xA0,
        USceneComponent_AttachParent: 0xC0,
        USceneComponent_ComponentToWorldQuat: 0x1C0,
        USceneComponent_ComponentToWorldTrans: 0x1D0,
        USceneComponent_ComponentToWorldScale: 0x1E0,
        UStaticMeshComponent_StaticMesh: 0x488,

        AActor_RootComponent: 0x130,
        UWorld_Levels: 0x138,
        ULevel_Actors: 0x98,
        UWorld_TimeSeconds: 0x598,
        ADH_GameState_Warship: 0x2B0,

        APawn_Controller: 0x258,
        ACharacter_CharacterMovement: 0x288,
        ACharacter_BasedMovement: 0x298,
        ADH_Character_CurrentLadder: 0x640,
        ADH_Character_Snare: 0x7A0,
        ADH_HumanCharacter_ShipBase: 0x9F8,
        ADH_AnimalCharacter_bCallingForHelp: 0x9E0,
        ADH_AnimalCharacter_StuckTimer: 0xA4C,

        ADH_AIController_TargetCharacter: 0x378,
        ADH_AIController_ControlledCharacter: 0x380,
        ADH_AIController_ChaseFilter: 0x398,
        ADH_AIController_bChaseTargetCharacter: 0x3AD,
        ADH_AIController_StuckTimerHandle: 0x3C0,

        UMovementComponent_Velocity: 0xC4,
        UNavMovementComponent_NavAgentProps_Flags: 0xF0,
        UNavMovementComponent_Flags: 0x124,
        UNavMovementComponent_MovementState: 0x125,
        UCharacterMovementComponent_MaxStepHeight: 0x154,
        UCharacterMovementComponent_WalkableFloorAngle: 0x160,
        UCharacterMovementComponent_WalkableFloorZ: 0x164,
        UCharacterMovementComponent_MovementMode: 0x168,
        UCharacterMovementComponent_MaxFlySpeed: 0x198,
        UCharacterMovementComponent_BrakingDecelerationFlying: 0x1C0,
        UDH_CharacterMovementComponent_AutoTreadDepthSpeed: 0xB30,
        UDH_CharacterMovementComponent_bCanMoveUnderWater: 0xB34,
        UDH_CharacterMovementComponent_bAutoStepUpOutOfWater: 0xB35,
        UDH_CharacterMovementComponent_bAlwaysAutoStepOutOfWater: 0xB36,
        UDH_CharacterMovementComponent_MaxSwimDepth: 0xB38,

        FHitResult_Distance: 0x0C,
        FHitResult_ImpactNormal: 0x34,
        FHitResult_Actor: 0x6C,
        FHitResult_Component: 0x74,

        FFindFloorResult_FloorDist: 0x04,
        FFindFloorResult_HitNormalZ: 0x48,
        FFindFloorResult_HitActor: 0x78,
        FFindFloorResult_HitComponent: 0x80
    };

    // グローバルポインタ・フック対象アドレス
    var gUObjectArrayPtr = moduleBase.add(RVA.GUObjectArray);
    var gWorldPtr = moduleBase.add(RVA.GWorld);
    var defaultResponseParamPtr = moduleBase.add(RVA.FCollisionResponseParams_DefaultResponseParam);
    var monsterCharacterStuckAddr = moduleBase.add(RVA.ADH_AIControllerMonster_CharacterStuck);
    var isWalkableAddr = moduleBase.add(RVA.UCharacterMovementComponent_IsWalkable);
    var aiControllerPossessAddr = moduleBase.add(RVA.ADH_AIController_OnPossess);
    var animalBeginPlayAddr = moduleBase.add(RVA.ADH_AnimalCharacter_BeginPlay);
    var animalDestroyedAddr = moduleBase.add(RVA.ADH_AnimalCharacter_Destroyed);
    var characterOnDiedAddr = moduleBase.add(RVA.ADH_Character_OnDied);
    var gameStateTickAddr = moduleBase.add(RVA.ADH_GameState_Tick);

    // UE4 ネイティブ関数バインディング
    var FMemory_Free = new NativeFunction(moduleBase.add(RVA.FMemory_Free), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FName_GetPlainNameString = new NativeFunction(moduleBase.add(RVA.FName_GetPlainNameString), 'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });

    var ADH_CannibalCharacter_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_CannibalCharacter_GetPrivateStaticClass),
        'pointer', [], { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_HumanCharacter_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_HumanCharacter_GetPrivateStaticClass),
        'pointer', [], { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_AIController_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_AIController_GetPrivateStaticClass),
        'pointer', [], { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_Warship_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.ADH_Warship_GetPrivateStaticClass),
        'pointer', [], { abi: 'win64', exceptions: 'propagate' }
    );
    var UDH_GameplayStatics_GetWarship = new NativeFunction(
        moduleBase.add(RVA.UDH_GameplayStatics_GetWarship),
        'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_Character_IsAlive = new NativeFunction(
        moduleBase.add(RVA.ADH_Character_IsAlive),
        'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var AAIController_StopMovement = new NativeFunction(
        moduleBase.add(RVA.AAIController_StopMovement),
        'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var AAIController_GetMoveStatus = new NativeFunction(
        moduleBase.add(RVA.AAIController_GetMoveStatus),
        'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var AAIController_HasPartialPath = new NativeFunction(
        moduleBase.add(RVA.AAIController_HasPartialPath),
        'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var AActor_K2_SetActorRotation = new NativeFunction(
        moduleBase.add(RVA.AActor_K2_SetActorRotation),
        'uint8', ['pointer', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' }
    );
    var AActor_GetWorldTimerManager = new NativeFunction(
        moduleBase.add(RVA.AActor_GetWorldTimerManager),
        'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var FTimerManager_FindTimer = new NativeFunction(
        moduleBase.add(RVA.FTimerManager_FindTimer),
        'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var FTimerManager_InternalClearTimer = new NativeFunction(
        moduleBase.add(RVA.FTimerManager_InternalClearTimer),
        'void', ['pointer', 'uint64'], { abi: 'win64', exceptions: 'propagate' }
    );
    var FCollisionQueryParams_Ctor = new NativeFunction(
        moduleBase.add(RVA.FCollisionQueryParams_Ctor),
        'pointer', ['pointer', 'uint64', 'pointer', 'uint8', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var FCollisionQueryParams_AddIgnoredActor = new NativeFunction(
        moduleBase.add(RVA.FCollisionQueryParams_AddIgnoredActor),
        'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var UWorld_LineTraceSingleByChannel = new NativeFunction(
        moduleBase.add(RVA.UWorld_LineTraceSingleByChannel),
        'uint8', ['pointer', 'pointer', 'pointer', 'pointer', 'uint32', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var UCharacterMovementComponent_K2_FindFloor = new NativeFunction(
        moduleBase.add(RVA.UCharacterMovementComponent_K2_FindFloor),
        'void', ['pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var UCharacterMovementComponent_SetWalkableFloorAngle = new NativeFunction(
        moduleBase.add(RVA.UCharacterMovementComponent_SetWalkableFloorAngle),
        'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' }
    );
    var UCharacterMovementComponent_SetMovementMode = new NativeFunction(
        moduleBase.add(RVA.UCharacterMovementComponent_SetMovementMode),
        'void', ['pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' }
    );
    // 静的 NavMesh 経路長照会関数（引数: WorldContext, PathStart&, PathEnd&, OutPathLength&, NavData, FilterClass）
    var UNavigationSystemV1_GetPathLength = new NativeFunction(
        moduleBase.add(RVA.UNavigationSystemV1_GetPathLength),
        'int32', ['pointer', 'pointer', 'pointer', 'pointer', 'pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );

    // ゲームスレッド専用の再利用作業バッファ
    var rotatorBuf = Memory.alloc(16);
    var traceStartBuf = Memory.alloc(16);
    var traceEndBuf = Memory.alloc(16);
    var traceHitBuf = Memory.alloc(0xA0);
    var queryParamsBuf = Memory.alloc(0x80);
    var floorLocBuf = Memory.alloc(16);
    var floorResultBuf = Memory.alloc(0xA0);
    var nameFStrBuf = Memory.alloc(16);
    var navStartBuf = Memory.alloc(16);
    var navEndBuf = Memory.alloc(16);
    var navPathLenBuf = Memory.alloc(8);
    var zeroHitBytes = new Array(0xA0);
    for (var zi = 0; zi < 0xA0; zi++) {
        zeroHitBytes[zi] = 0;
    }

    // モジュールスコープ状態・キャッシュ
    var cachedCannibalClass = ptr(0);
    var cachedHumanClass = ptr(0);
    var cachedDhAiCtrlClass = ptr(0);
    var cachedWarshipClass = ptr(0);
    var currentGameState = ptr(0);
    var trackedWorldKey = '';
    var trackedCannibals = new Map();
    var trackedMoveComps = new Map();
    var nextActorDiscoveryAt = 0.0;
    var gangwayCache = new Map();

    var shipCache = {
        warship: ptr(0),
        valid: false,
        qx: 0.0, qy: 0.0, qz: 0.0, qw: 1.0,
        tx: 0.0, ty: 0.0, tz: 0.0,
        sx: 1.0, sy: 1.0, sz: 1.0
    };

    // replaceFast 退避先および常駐 NativeCallback（GC 解放防止のためトップレベル固定）
    var origMonsterCharacterStuck = null;
    var characterStuckCb = new NativeCallback(handleMonsterCharacterStuck, 'void', ['pointer'], 'win64');
    var pinnedCallbacks = [characterStuckCb];

    // ========================================================================
    // 2. 補助関数・登攀制御・登船防止ガード・フックハンドラ
    // ========================================================================

    /**
     * ランチャーログまたは標準出力へ診断メッセージを出力する。
     * @param {string} msg - 出力メッセージ。
     */
    function log(msg) {
        var line = '[食人鬼登攀補強] ' + msg;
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
     * ADH_CannibalCharacter の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_CannibalCharacter の UClass ポインタ。
     */
    function getCannibalClass() {
        if (cachedCannibalClass.isNull()) {
            cachedCannibalClass = ADH_CannibalCharacter_GetPrivateStaticClass();
        }
        return cachedCannibalClass;
    }

    /**
     * ADH_HumanCharacter の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_HumanCharacter の UClass ポインタ。
     */
    function getHumanClass() {
        if (cachedHumanClass.isNull()) {
            cachedHumanClass = ADH_HumanCharacter_GetPrivateStaticClass();
        }
        return cachedHumanClass;
    }

    /**
     * ADH_AIController の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_AIController の UClass ポインタ。
     */
    function getDhAiControllerClass() {
        if (cachedDhAiCtrlClass.isNull()) {
            cachedDhAiCtrlClass = ADH_AIController_GetPrivateStaticClass();
        }
        return cachedDhAiCtrlClass;
    }

    /**
     * ADH_Warship の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_Warship の UClass ポインタ。
     */
    function getWarshipClass() {
        if (cachedWarshipClass.isNull()) {
            cachedWarshipClass = ADH_Warship_GetPrivateStaticClass();
        }
        return cachedWarshipClass;
    }

    /**
     * GUObjectArray を参照し、対象 UObject が無効または PendingKill 状態か判定する。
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
            var chunkPtr = objectsPtr.add(chunkIndex * 8).readPointer();
            if (chunkPtr.isNull()) {
                return true;
            }
            var itemPtr = chunkPtr.add((internalIndex & 0xFFFF) * 24);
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
     * FWeakObjectPtr を GUObjectArray とシリアル番号照合して生 UObject ポインタへ解決する。
     * @param {NativePointer} weakPtr - FWeakObjectPtr 構造体ポインタ。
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
            var itemSer = itemPtr.add(16).readS32();
            if (itemSer !== ser) {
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
     * UObject の NamePrivate をプレーン文字列として読み取る。
     * @param {NativePointer} objPtr - 対象 UObject ポインタ。
     * @returns {string} オブジェクト名（失敗時は空文字）。
     */
    function readObjectName(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return '';
        }
        nameFStrBuf.writePointer(ptr(0));
        nameFStrBuf.add(8).writeS32(0);
        nameFStrBuf.add(12).writeS32(0);
        try {
            FName_GetPlainNameString(objPtr.add(OFFSETS.UObject_NamePrivate), nameFStrBuf);
            var dp = nameFStrBuf.readPointer();
            var n = nameFStrBuf.add(8).readS32();
            if (dp.isNull() || n <= 1 || n > 1024) {
                return '';
            }
            return dp.readUtf16String(n - 1);
        } catch (e) {
            return '';
        } finally {
            var p = nameFStrBuf.readPointer();
            if (!p.isNull()) {
                try { FMemory_Free(p); } catch (e2) {}
            }
        }
    }

    /**
     * 現在の UWorld ポインタと UWorld::TimeSeconds（ゲーム内経過秒）を取得する。
     * @returns {{world: NativePointer, timeSeconds: number}} ワールドポインタと経過秒。
     */
    function getWorldAndTime() {
        var world = gWorldPtr.readPointer();
        if (world.isNull() || isPendingKill(world)) {
            return { world: ptr(0), timeSeconds: 0.0 };
        }
        var t = world.add(OFFSETS.UWorld_TimeSeconds).readFloat();
        return { world: world, timeSeconds: Number.isFinite(t) ? t : 0.0 };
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
        if (rootComp.isNull() || isPendingKill(rootComp)) {
            return null;
        }
        var x = rootComp.add(OFFSETS.USceneComponent_ComponentToWorldTrans).readFloat();
        var y = rootComp.add(OFFSETS.USceneComponent_ComponentToWorldTrans + 4).readFloat();
        var z = rootComp.add(OFFSETS.USceneComponent_ComponentToWorldTrans + 8).readFloat();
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
     * 直立姿勢（Pitch=0, Roll=0）を維持しつつ、水平方向ベクトル（dx, dy）へ Yaw のみ回転させる。
     * @param {NativePointer} actorPtr - 回転対象 AActor ポインタ。
     * @param {number} dx - 目標方向 X 成分。
     * @param {number} dy - 目標方向 Y 成分。
     */
    function setActorYawUpright(actorPtr, dx, dy) {
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return;
        }
        var horizSq = dx * dx + dy * dy;
        if (!Number.isFinite(horizSq) || horizSq <= 1.0) {
            return;
        }
        var yawDeg = Math.atan2(dy, dx) * (180.0 / Math.PI);
        if (!Number.isFinite(yawDeg)) {
            return;
        }
        try {
            rotatorBuf.writeFloat(0.0);
            rotatorBuf.add(4).writeFloat(yawDeg);
            rotatorBuf.add(8).writeFloat(0.0);
            AActor_K2_SetActorRotation(actorPtr, rotatorBuf, 0);
        } catch (e) {}
    }

    /**
     * アクターが保持する指定オフセットの FTimerHandle を安全に解除してゼロクリアする。
     * @param {NativePointer} actorPtr - 対象 AActor ポインタ。
     * @param {number} handleOffset - FTimerHandle フィールドのオフセット。
     */
    function clearActorTimer(actorPtr, handleOffset) {
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return;
        }
        try {
            var handlePtr = actorPtr.add(handleOffset);
            var handleVal = handlePtr.readU64();
            if (handleVal.equals(0)) {
                return;
            }
            var timerMgr = AActor_GetWorldTimerManager(actorPtr);
            if (!timerMgr.isNull()) {
                var found = FTimerManager_FindTimer(timerMgr, handlePtr);
                if (!found.isNull()) {
                    FTimerManager_InternalClearTimer(timerMgr, handleVal);
                }
            }
            handlePtr.writeU64(0);
        } catch (e) {}
    }

    /**
     * GameState から軍艦（ADH_Warship）の最新ワールド変換（クォータニオン・位置・スケール）をキャッシュする。
     * @param {NativePointer} gsPtr - ADH_GameState ポインタ。
     */
    function updateWarshipCache(gsPtr) {
        shipCache.valid = false;
        shipCache.warship = ptr(0);
        if (!gsPtr || gsPtr.isNull() || isPendingKill(gsPtr)) {
            return;
        }
        try {
            var ship = gsPtr.add(OFFSETS.ADH_GameState_Warship).readPointer();
            if (ship.isNull() || isPendingKill(ship)) {
                ship = UDH_GameplayStatics_GetWarship(gsPtr);
            }
            if (!ship || ship.isNull() || isPendingKill(ship)) {
                return;
            }
            var root = ship.add(OFFSETS.AActor_RootComponent).readPointer();
            if (root.isNull() || isPendingKill(root)) {
                return;
            }
            var qx = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat).readFloat();
            var qy = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 4).readFloat();
            var qz = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 8).readFloat();
            var qw = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 12).readFloat();
            var tx = root.add(OFFSETS.USceneComponent_ComponentToWorldTrans).readFloat();
            var ty = root.add(OFFSETS.USceneComponent_ComponentToWorldTrans + 4).readFloat();
            var tz = root.add(OFFSETS.USceneComponent_ComponentToWorldTrans + 8).readFloat();
            var sx = root.add(OFFSETS.USceneComponent_ComponentToWorldScale).readFloat();
            var sy = root.add(OFFSETS.USceneComponent_ComponentToWorldScale + 4).readFloat();
            var sz = root.add(OFFSETS.USceneComponent_ComponentToWorldScale + 8).readFloat();
            if (!Number.isFinite(qx) || !Number.isFinite(qy) || !Number.isFinite(qz) || !Number.isFinite(qw) ||
                !Number.isFinite(tx) || !Number.isFinite(ty) || !Number.isFinite(tz) ||
                !Number.isFinite(sx) || !Number.isFinite(sy) || !Number.isFinite(sz) ||
                Math.abs(sx) < 0.01 || Math.abs(sy) < 0.01 || Math.abs(sz) < 0.01) {
                return;
            }
            shipCache.warship = ship;
            shipCache.qx = qx; shipCache.qy = qy; shipCache.qz = qz; shipCache.qw = qw;
            shipCache.tx = tx; shipCache.ty = ty; shipCache.tz = tz;
            shipCache.sx = sx; shipCache.sy = sy; shipCache.sz = sz;
            shipCache.valid = true;
        } catch (e) {}
    }

    /**
     * 指定座標が軍艦の広域バウンディング（XY 平面）内にあるか簡易判定する。
     * @param {{x: number, y: number, z: number}|null} loc - 判定座標。
     * @returns {boolean} 軍艦の広域判定半径内であれば true。
     */
    function isNearShipBroadphase(loc) {
        if (!shipCache.valid || !loc) {
            return false;
        }
        var dx = loc.x - shipCache.tx;
        var dy = loc.y - shipCache.ty;
        return Math.abs(dx) <= CONFIG.shipBroadphaseRadiusUU && Math.abs(dy) <= CONFIG.shipBroadphaseRadiusUU;
    }

    /**
     * ワールド座標を軍艦のローカル座標系へ逆変換する。
     * @param {{x: number, y: number, z: number}} loc - ワールド座標。
     * @returns {{x: number, y: number, z: number}} 軍艦ローカル座標。
     */
    function worldToShipLocal(loc) {
        var dx = loc.x - shipCache.tx;
        var dy = loc.y - shipCache.ty;
        var dz = loc.z - shipCache.tz;
        var iqx = -shipCache.qx;
        var iqy = -shipCache.qy;
        var iqz = -shipCache.qz;
        var iqw = shipCache.qw;
        var rx = 2.0 * (iqy * dz - iqz * dy);
        var ry = 2.0 * (iqz * dx - iqx * dz);
        var rz = 2.0 * (iqx * dy - iqy * dx);
        return {
            x: (dx + iqw * rx + (iqy * rz - iqz * ry)) / shipCache.sx,
            y: (dy + iqw * ry + (iqz * rx - iqx * rz)) / shipCache.sy,
            z: (dz + iqw * rz + (iqx * ry - iqy * rx)) / shipCache.sz
        };
    }

    /**
     * 指定座標がマージン付き軍艦 OBB 内に含まれるか判定する。
     * @param {{x: number, y: number, z: number}|null} loc - ワールド座標。
     * @param {number} padXY - 水平方向パディング（UU）。
     * @param {number} padZ - 垂直方向パディング（UU）。
     * @returns {boolean} OBB 内であれば true。
     */
    function isPointInShipOBB(loc, padXY, padZ) {
        if (!shipCache.valid || !loc || !isNearShipBroadphase(loc)) {
            return false;
        }
        var lp = worldToShipLocal(loc);
        return lp.x >= (CONFIG.shipObbMinX - padXY) && lp.x <= (CONFIG.shipObbMaxX + padXY) &&
               lp.y >= (CONFIG.shipObbMinY - padXY) && lp.y <= (CONFIG.shipObbMaxY + padXY) &&
               lp.z >= (CONFIG.shipObbMinZ - padZ) && lp.z <= (CONFIG.shipObbMaxZ + padZ);
    }

    /**
     * アクターまたはコンポーネントが舷梯（Gangway）関連オブジェクトかをキャッシュ付きで判定する。
     * @param {NativePointer} objPtr - 検査対象の UObject ポインタ。
     * @param {boolean} isComp - コンポーネント検査の場合は true。
     * @returns {boolean} 舷梯関連オブジェクトであれば true。
     */
    function isGangwayObjectCached(objPtr, isComp) {
        if (!objPtr || objPtr.isNull()) {
            return false;
        }
        var key = (isComp ? 'c:' : 'a:') + objPtr.toString();
        var cached = gangwayCache.get(key);
        if (cached !== undefined) {
            return cached;
        }
        var result = false;
        try {
            var nm = readObjectName(objPtr);
            if (nm && nm.toLowerCase().indexOf('gangway') !== -1) {
                result = true;
            } else if (isComp) {
                var clsName = readObjectName(objPtr.add(OFFSETS.UObject_ClassPrivate).readPointer());
                if (clsName === 'StaticMeshComponent') {
                    var sm = objPtr.add(OFFSETS.UStaticMeshComponent_StaticMesh).readPointer();
                    if (!sm.isNull() && !isPendingKill(sm)) {
                        var smName = readObjectName(sm);
                        if (smName && smName.toLowerCase().indexOf('gangway') !== -1) {
                            result = true;
                        }
                    }
                }
            }
        } catch (e) {}
        if (gangwayCache.size > MAX_GANGWAY_CACHE) {
            gangwayCache.clear();
        }
        gangwayCache.set(key, result);
        return result;
    }

    /**
     * ヒットしたアクター・コンポーネント（およびアタッチ親チェーン）が軍艦本体または舷梯に属するか判定する。
     * @param {NativePointer} actorPtr - 対象 AActor ポインタ。
     * @param {NativePointer} compPtr - 対象 UPrimitiveComponent ポインタ。
     * @returns {boolean} 軍艦または舷梯に該当すれば true。
     */
    function isWarshipOrGangwayActor(actorPtr, compPtr) {
        var shipCls = getWarshipClass();
        var cur = actorPtr;
        for (var hop = 0; hop < 4 && cur && !cur.isNull(); hop++) {
            if (shipCache.valid && cur.equals(shipCache.warship)) {
                return true;
            }
            if (isA(cur, shipCls)) {
                return true;
            }
            if (hop === 0 && isGangwayObjectCached(cur, false)) {
                return true;
            }
            try {
                var root = cur.add(OFFSETS.AActor_RootComponent).readPointer();
                if (root.isNull()) {
                    break;
                }
                var attachParent = root.add(OFFSETS.USceneComponent_AttachParent).readPointer();
                if (attachParent.isNull()) {
                    break;
                }
                cur = attachParent.add(OFFSETS.UActorComponent_OwnerPrivate).readPointer();
            } catch (e) {
                break;
            }
        }
        if (compPtr && !compPtr.isNull()) {
            if (isGangwayObjectCached(compPtr, true)) {
                return true;
            }
            try {
                var compOwner = compPtr.add(OFFSETS.UActorComponent_OwnerPrivate).readPointer();
                if (!compOwner.isNull() && (!actorPtr || actorPtr.isNull() || !compOwner.equals(actorPtr))) {
                    if ((shipCache.valid && compOwner.equals(shipCache.warship)) || isA(compOwner, shipCls)) {
                        return true;
                    }
                }
            } catch (e2) {}
        }
        return false;
    }

    /**
     * キャラクターの足場（BasedMovement）が軍艦または舷梯上にあるか判定する。
     * @param {NativePointer} charPtr - ACharacter ポインタ。
     * @returns {boolean} 軍艦・舷梯を足場としていれば true。
     */
    function isCharacterBasedOnShip(charPtr) {
        if (!charPtr || charPtr.isNull() || isPendingKill(charPtr)) {
            return false;
        }
        try {
            var baseComp = charPtr.add(OFFSETS.ACharacter_BasedMovement).readPointer();
            if (!baseComp.isNull() && !isPendingKill(baseComp)) {
                var baseOwner = baseComp.add(OFFSETS.UActorComponent_OwnerPrivate).readPointer();
                if (isWarshipOrGangwayActor(baseOwner, baseComp)) {
                    return true;
                }
            }
        } catch (e) {}
        return false;
    }

    /**
     * 追跡ターゲットが現在軍艦上にいるか（ShipBase・BasedMovement・OBB の 3 基準で）判定する。
     * @param {NativePointer} targetPtr - ターゲット ACharacter ポインタ。
     * @param {{x: number, y: number, z: number}|null} targetLoc - ターゲットのワールド座標。
     * @returns {boolean} 船上にいれば true。
     */
    function isTargetOnShip(targetPtr, targetLoc) {
        if (!targetPtr || targetPtr.isNull() || isPendingKill(targetPtr)) {
            return false;
        }
        try {
            if (isA(targetPtr, getHumanClass())) {
                var sb = targetPtr.add(OFFSETS.ADH_HumanCharacter_ShipBase).readPointer();
                if (!sb.isNull() && !isPendingKill(sb)) {
                    return true;
                }
            }
        } catch (e) {}
        if (isCharacterBasedOnShip(targetPtr)) {
            return true;
        }
        return isPointInShipOBB(targetLoc, 50.0, 20.0);
    }

    /**
     * AI 個体が軍艦上に存在するか判定する。
     * @param {NativePointer} pawnPtr - AI ポーンポインタ。
     * @param {{x: number, y: number, z: number}|null} aiLoc - AI のワールド座標。
     * @returns {boolean} 船上にいれば true。
     */
    function isAiOnShip(pawnPtr, aiLoc) {
        if (isCharacterBasedOnShip(pawnPtr)) {
            return true;
        }
        return isPointInShipOBB(aiLoc, -25.0, 0.0);
    }

    /**
     * ECC_Pawn チャンネルで単一レイキャストを実行し、衝突有無・軍艦判定・距離・法線 Z を返す。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} ignoreA - 除外アクター 1。
     * @param {NativePointer} ignoreB - 除外アクター 2。
     * @param {number} sx - 始点 X。
     * @param {number} sy - 始点 Y。
     * @param {number} sz - 始点 Z。
     * @param {number} ex - 終点 X。
     * @param {number} ey - 終点 Y。
     * @param {number} ez - 終点 Z。
     * @returns {{hit: boolean, isShip: boolean, dist: number, normZ: number}} レイキャスト結果。
     */
    function traceSinglePawnRay(worldPtr, ignoreA, ignoreB, sx, sy, sz, ex, ey, ez) {
        try {
            traceStartBuf.writeFloat(sx);
            traceStartBuf.add(4).writeFloat(sy);
            traceStartBuf.add(8).writeFloat(sz);
            traceEndBuf.writeFloat(ex);
            traceEndBuf.add(4).writeFloat(ey);
            traceEndBuf.add(8).writeFloat(ez);
            traceHitBuf.writeByteArray(zeroHitBytes);

            FCollisionQueryParams_Ctor(queryParamsBuf, 0, ptr(0), 0, ignoreA);
            if (ignoreB && !ignoreB.isNull() && !isPendingKill(ignoreB)) {
                FCollisionQueryParams_AddIgnoredActor(queryParamsBuf, ignoreB);
            }
            var ok = UWorld_LineTraceSingleByChannel(
                worldPtr,
                traceHitBuf,
                traceStartBuf,
                traceEndBuf,
                2, // ポーン衝突チャンネル（ECC_Pawn）
                queryParamsBuf,
                defaultResponseParamPtr
            );
            if ((ok & 1) === 0 || (traceHitBuf.readU8() & 1) === 0) {
                return { hit: false, isShip: false, dist: 99999.0, normZ: 1.0 };
            }
            var hitActor = resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Actor));
            var hitComp = resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Component));
            var dist = traceHitBuf.add(OFFSETS.FHitResult_Distance).readFloat();
            var normZ = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal + 8).readFloat();
            return {
                hit: true,
                isShip: isWarshipOrGangwayActor(hitActor, hitComp),
                dist: Number.isFinite(dist) ? dist : 0.0,
                normZ: Number.isFinite(normZ) ? normZ : 0.0
            };
        } catch (e) {
            return { hit: false, isShip: false, dist: 99999.0, normZ: 1.0 };
        }
    }

    /**
     * 3 段階の高さから前方へレイを飛ばし、軍艦・舷梯または 78 度以上の急壁の有無を調査する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} pawnPtr - 発射元の食人鬼ポインタ。
     * @param {NativePointer} targetPtr - 除外するターゲットポインタ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 基準座標。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} maxDist - 探索距離（UU）。
     * @returns {{hitAny: boolean, hitShip: boolean, hitSteepWall: boolean}} 前方探査結果。
     */
    function probeForwardWall(worldPtr, pawnPtr, targetPtr, fromLoc, ux, uy, maxDist) {
        var res = { hitAny: false, hitShip: false, hitSteepWall: false };
        if (!worldPtr || worldPtr.isNull() || !fromLoc) {
            return res;
        }
        var heights = [-35.0, 20.0, 80.0];
        for (var i = 0; i < heights.length; i++) {
            var z = fromLoc.z + heights[i];
            var r = traceSinglePawnRay(
                worldPtr, pawnPtr, targetPtr,
                fromLoc.x, fromLoc.y, z,
                fromLoc.x + ux * maxDist, fromLoc.y + uy * maxDist, z
            );
            if (r.hit) {
                res.hitAny = true;
                if (r.isShip) {
                    res.hitShip = true;
                }
                if (r.normZ < WALKABLE_SLOPE_COS_78) {
                    res.hitSteepWall = true;
                }
            }
        }
        return res;
    }

    /**
     * 軍艦・舷梯に対する跳躍・登攀を遮断すべきか（ターゲット乗船・OBB・前方レイの 2 層で）判定する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @returns {boolean} 軍艦・舷梯ガードにより遮断すべきなら true。
     */
    function isShipClimbBlocked(worldPtr, entry, targetPtr, cLoc, tLoc) {
        if (isTargetOnShip(targetPtr, tLoc)) {
            return true;
        }
        if (isAiOnShip(entry.pawn, cLoc) || isPointInShipOBB(cLoc, 55.0, 20.0)) {
            return true;
        }
        var dx = tLoc.x - cLoc.x;
        var dy = tLoc.y - cLoc.y;
        var horiz = Math.sqrt(dx * dx + dy * dy);
        if (Number.isFinite(horiz) && horiz > 1.0 && (isNearShipBroadphase(cLoc) || isNearShipBroadphase(tLoc))) {
            var ux = dx / horiz;
            var uy = dy / horiz;
            var probe = probeForwardWall(worldPtr, entry.pawn, targetPtr, cLoc, ux, uy, CONFIG.shipForwardTraceDistUU);
            if (probe.hitShip) {
                return true;
            }
        }
        return false;
    }

    /**
     * 現在座標から目標座標まで、指定距離以内の完全な可歩行 NavMesh 経路が存在するか照会する。
     * UNavigationSystemV1::GetPathLength（0x2C8E320）は完全経路成立時のみ ENavigationQueryResult::Success（3）を返し、
     * 部分経路は Fail（2）となるため、通常経路による迂回可能性を正確に判定できる。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} ctrlPtr - ADH_AIController ポインタ（WorldContext および ChaseFilter 参照元）。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 始点ワールド座標。
     * @param {{x: number, y: number, z: number}|null} toLoc - 終点ワールド座標。
     * @param {number} maxPathLenUU - 可歩行経路として優先する最大経路長（UU）。
     * @returns {boolean} 完全な可歩行経路が maxPathLenUU 以内に存在すれば true。
     */
    function hasWalkableNavPathWithin(worldPtr, ctrlPtr, fromLoc, toLoc, maxPathLenUU) {
        if (!fromLoc || !toLoc || !Number.isFinite(maxPathLenUU) || maxPathLenUU <= 0.0) {
            return false;
        }
        var euclid3D = distance3D(fromLoc, toLoc);
        if (!Number.isFinite(euclid3D) || euclid3D > maxPathLenUU + CONFIG.navQueryFastRejectMarginUU) {
            return false;
        }
        var worldContext = ptr(0);
        var filterClass = ptr(0);
        if (ctrlPtr && !ctrlPtr.isNull() && !isPendingKill(ctrlPtr)) {
            worldContext = ctrlPtr;
            try {
                var cf = ctrlPtr.add(OFFSETS.ADH_AIController_ChaseFilter).readPointer();
                if (!cf.isNull() && !isPendingKill(cf)) {
                    filterClass = cf;
                }
            } catch (eCf) {}
        } else if (worldPtr && !worldPtr.isNull() && !isPendingKill(worldPtr)) {
            worldContext = worldPtr;
        }
        if (worldContext.isNull()) {
            return false;
        }
        try {
            navStartBuf.writeFloat(fromLoc.x);
            navStartBuf.add(4).writeFloat(fromLoc.y);
            navStartBuf.add(8).writeFloat(fromLoc.z);
            navEndBuf.writeFloat(toLoc.x);
            navEndBuf.add(4).writeFloat(toLoc.y);
            navEndBuf.add(8).writeFloat(toLoc.z);
            navPathLenBuf.writeFloat(-1.0);

            var queryResult = UNavigationSystemV1_GetPathLength(
                worldContext,
                navStartBuf,
                navEndBuf,
                navPathLenBuf,
                ptr(0),
                filterClass
            );
            if (queryResult !== NAV_QUERY_RESULT_SUCCESS) {
                return false;
            }
            var pathLen = navPathLenBuf.readFloat();
            return Number.isFinite(pathLen) && pathLen >= 0.0 && pathLen <= maxPathLenUU;
        } catch (e) {
            return false;
        }
    }

    /**
     * 食人鬼エントリに紐づく CharacterMovementComponent の逆引き登録を解除する。
     * @param {Object|null} entry - 追跡中の食人鬼エントリ。
     */
    function cleanupMoveCompTracking(entry) {
        if (!entry) {
            return;
        }
        if (entry.moveCompKey) {
            trackedMoveComps.delete(entry.moveCompKey);
        }
    }

    /**
     * ポインタ・InternalIndex・FName の一致検証付きで追跡中の食人鬼エントリを取得する。
     * @param {NativePointer} pawnPtr - 確認対象ポーンポインタ。
     * @returns {Object|null} 一致した追跡エントリ（未追跡または別個体時は null）。
     */
    function getTrackedCannibal(pawnPtr) {
        if (!pawnPtr || pawnPtr.isNull() || isPendingKill(pawnPtr)) {
            return null;
        }
        var key = pawnPtr.toString();
        var entry = trackedCannibals.get(key);
        if (!entry) {
            return null;
        }
        try {
            var curIdx = pawnPtr.add(OFFSETS.UObject_InternalIndex).readS32();
            var curNameRaw = pawnPtr.add(OFFSETS.UObject_NamePrivate).readU64();
            if (curIdx !== entry.internalIndex || !curNameRaw.equals(entry.nameRaw)) {
                cleanupMoveCompTracking(entry);
                trackedCannibals.delete(key);
                return null;
            }
        } catch (e) {
            cleanupMoveCompTracking(entry);
            trackedCannibals.delete(key);
            return null;
        }
        return entry;
    }

    /**
     * 食人鬼の CharacterMovementComponent へ 78 度斜面踏破・段差・水辺這い上がり・飛行能力を設定する。
     * @param {NativePointer} pawnPtr - 対象 ADH_CannibalCharacter ポインタ。
     * @returns {NativePointer} 設定した CharacterMovementComponent ポインタ（失敗時は NULL）。
     */
    function configureCannibalMovement(pawnPtr) {
        if (!pawnPtr || pawnPtr.isNull() || isPendingKill(pawnPtr)) {
            return ptr(0);
        }
        var moveComp = pawnPtr.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp)) {
            return ptr(0);
        }
        try {
            UCharacterMovementComponent_SetWalkableFloorAngle(moveComp, CONFIG.walkableFloorAngleDeg);
        } catch (eAngle) {
            moveComp.add(OFFSETS.UCharacterMovementComponent_WalkableFloorAngle).writeFloat(CONFIG.walkableFloorAngleDeg);
            moveComp.add(OFFSETS.UCharacterMovementComponent_WalkableFloorZ).writeFloat(WALKABLE_SLOPE_COS_78);
        }

        // バニラ BP_Cannibal の MaxStepHeight=128.0 は維持し、75 UU 未満の個体のみ引き上げる
        var curStep = moveComp.add(OFFSETS.UCharacterMovementComponent_MaxStepHeight).readFloat();
        if (!Number.isFinite(curStep) || curStep < CONFIG.minMaxStepHeightUU) {
            moveComp.add(OFFSETS.UCharacterMovementComponent_MaxStepHeight).writeFloat(CONFIG.minMaxStepHeightUU);
        }

        // ナビゲーション移動能力フラグを有効化（ジャンプ 0x02 / 歩行 0x04 / 遊泳 0x08 / 飛行 0x10）
        var navAgentFlags = moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).readU8();
        moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).writeU8(navAgentFlags | 0x1E);
        var moveStateFlags = moveComp.add(OFFSETS.UNavMovementComponent_MovementState).readU8();
        moveComp.add(OFFSETS.UNavMovementComponent_MovementState).writeU8(moveStateFlags | 0x1E);
        var navMoveFlags = moveComp.add(OFFSETS.UNavMovementComponent_Flags).readU8();
        moveComp.add(OFFSETS.UNavMovementComponent_Flags).writeU8(navMoveFlags | 0x06);

        moveComp.add(OFFSETS.UDH_CharacterMovementComponent_AutoTreadDepthSpeed).writeFloat(0.0);
        moveComp.add(OFFSETS.UDH_CharacterMovementComponent_bCanMoveUnderWater).writeU8(1);
        moveComp.add(OFFSETS.UDH_CharacterMovementComponent_bAutoStepUpOutOfWater).writeU8(1);
        moveComp.add(OFFSETS.UDH_CharacterMovementComponent_bAlwaysAutoStepOutOfWater).writeU8(1);
        moveComp.add(OFFSETS.UDH_CharacterMovementComponent_MaxSwimDepth).writeFloat(5.0);
        return moveComp;
    }

    /**
     * 食人鬼の垂直登攀状態を終了し、退避していた追跡フラグと移動パラメータを無条件復元する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrlHint - 優先参照する AIController ポインタ（省略可）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     */
    function exitCannibalWallClimb(entry, ctrlHint, nowTimeSec) {
        if (!entry) {
            return;
        }
        var wasClimbing = (entry.climbPhase !== 0);
        entry.climbPhase = 0;
        entry.stuckCount = 0;
        entry.walkableSlopeHits = 0;
        if (wasClimbing) {
            entry.climbCooldownUntil = nowTimeSec + CONFIG.climbCooldownSec;
            entry.climbProtectedUntil = nowTimeSec + CONFIG.climbStuckGraceSec;
        }
        try {
            var ctrl = (ctrlHint && !ctrlHint.isNull() && !isPendingKill(ctrlHint))
                ? ctrlHint
                : entry.savedCtrl;
            if ((!ctrl || ctrl.isNull() || isPendingKill(ctrl)) &&
                entry.pawn && !entry.pawn.isNull() && !isPendingKill(entry.pawn)) {
                ctrl = entry.pawn.add(OFFSETS.APawn_Controller).readPointer();
            }
            if (entry.savedChaseTarget !== null && ctrl && !ctrl.isNull() && !isPendingKill(ctrl) &&
                isA(ctrl, getDhAiControllerClass())) {
                ctrl.add(OFFSETS.ADH_AIController_bChaseTargetCharacter).writeU8(entry.savedChaseTarget);
            }
        } catch (eCtrl) {}
        entry.savedChaseTarget = null;
        entry.savedCtrl = ptr(0);

        if (wasClimbing) {
            try {
                if (entry.pawn && !entry.pawn.isNull() && !isPendingKill(entry.pawn)) {
                    var moveComp = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
                    if (!moveComp.isNull() && !isPendingKill(moveComp)) {
                        if (typeof entry.savedBrakingFly === 'number') {
                            moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).writeFloat(entry.savedBrakingFly);
                        }
                        if (typeof entry.savedMaxFlySpeed === 'number') {
                            moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).writeFloat(entry.savedMaxFlySpeed);
                        }
                        var vz = moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).readFloat();
                        if (Number.isFinite(vz) && vz > 0.0) {
                            moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(-20.0);
                        }
                        if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 5) {
                            // 落下状態へ遷移し、UE4 の着地判定で通常歩行へ自動接地させる
                            UCharacterMovementComponent_SetMovementMode(moveComp, 3, 0);
                        }
                    }
                    var curLoc = getActorLocation(entry.pawn);
                    if (curLoc) {
                        entry.lastProgressLoc = { x: curLoc.x, y: curLoc.y, z: curLoc.z };
                    }
                }
            } catch (eMc) {}
        }
        entry.lastProgressDist = null;
        entry.nextStuckCheckAt = nowTimeSec + CONFIG.stuckCheckIntervalSec;
    }

    /**
     * ワールド遷移を検知した際に全追跡食人鬼およびキャッシュを初期化する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     */
    function resetAllTrackedCannibals(worldPtr) {
        var wKey = (worldPtr && !worldPtr.isNull()) ? worldPtr.toString() : '';
        if (wKey === trackedWorldKey) {
            return;
        }
        trackedWorldKey = wKey;
        trackedCannibals.forEach(function (entry) {
            if (entry && entry.climbPhase !== 0) {
                exitCannibalWallClimb(entry, ptr(0), 0.0);
            }
        });
        trackedCannibals.clear();
        trackedMoveComps.clear();
        nextActorDiscoveryAt = 0.0;
        gangwayCache.clear();
        shipCache.valid = false;
        shipCache.warship = ptr(0);
    }

    /**
     * 未登録の生存食人鬼を検出し、移動設定適用と追跡テーブル登録を行う。
     * @param {NativePointer} pawnPtr - 検査対象のポーンポインタ。
     */
    function registerCannibalIfNeeded(pawnPtr) {
        if (!pawnPtr || pawnPtr.isNull() || isPendingKill(pawnPtr)) {
            return;
        }
        if (!isA(pawnPtr, getCannibalClass())) {
            return;
        }
        if ((ADH_Character_IsAlive(pawnPtr) & 1) === 0) {
            return;
        }
        if (getTrackedCannibal(pawnPtr)) {
            return;
        }

        var wt = getWorldAndTime();
        if (!wt.world.isNull()) {
            resetAllTrackedCannibals(wt.world);
        }

        var moveComp = configureCannibalMovement(pawnPtr);
        var moveCompKey = (!moveComp.isNull()) ? moveComp.toString() : '';
        var key = pawnPtr.toString();
        var initLoc = getActorLocation(pawnPtr);
        var startedOnShip = isAiOnShip(pawnPtr, initLoc);
        var entry = {
            pawn: pawnPtr,
            key: key,
            moveCompKey: moveCompKey,
            startedOnShip: startedOnShip,
            internalIndex: pawnPtr.add(OFFSETS.UObject_InternalIndex).readS32(),
            nameRaw: pawnPtr.add(OFFSETS.UObject_NamePrivate).readU64(),
            lastProgressLoc: initLoc ? { x: initLoc.x, y: initLoc.y, z: initLoc.z } : null,
            lastProgressDist: null,
            lastTargetKey: '',
            nextStuckCheckAt: wt.timeSeconds + CONFIG.stuckCheckIntervalSec,
            nextVaultAt: 0.0,
            stuckCount: 0,
            climbPhase: 0,
            climbStartAt: 0.0,
            climbStartZ: 0.0,
            climbMinGoalZ: 0.0,
            climbLastZCheckAt: 0.0,
            climbLastCheckZ: 0.0,
            climbBackoffUntil: 0.0,
            climbNoZCount: 0,
            climbCrestUntil: 0.0,
            climbCooldownUntil: 0.0,
            climbProtectedUntil: 0.0,
            climbNextFloorCheckAt: 0.0,
            climbNextShipTraceAt: 0.0,
            walkableSlopeHits: 0,
            savedChaseTarget: null,
            savedCtrl: ptr(0),
            savedBrakingFly: 0.0,
            savedMaxFlySpeed: 600.0
        };
        trackedCannibals.set(key, entry);
        if (moveCompKey) {
            trackedMoveComps.set(moveCompKey, entry);
        }
    }

    /**
     * 死亡または破棄された食人鬼の登攀状態を復元し、追跡テーブルから即時解除する。
     * @param {NativePointer} pawnPtr - 解除対象のポーンポインタ。
     */
    function untrackCannibal(pawnPtr) {
        if (!pawnPtr || pawnPtr.isNull()) {
            return;
        }
        var key = pawnPtr.toString();
        var entry = trackedCannibals.get(key);
        if (entry) {
            if (entry.climbPhase !== 0) {
                exitCannibalWallClimb(entry, ptr(0), 0.0);
            }
            cleanupMoveCompTracking(entry);
            trackedCannibals.delete(key);
        }
    }

    /**
     * 小障害物・段差突破のため、通常歩行中の食人鬼を目標方向へ短距離跳躍させる（軍艦周辺は遮断）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 跳躍を発動した場合は true。
     */
    function triggerCannibalVault(worldPtr, entry, targetPtr, cLoc, tLoc, nowTimeSec) {
        if (nowTimeSec < entry.nextVaultAt) {
            return false;
        }
        if (isShipClimbBlocked(worldPtr, entry, targetPtr, cLoc, tLoc)) {
            return false;
        }
        var moveComp = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp)) {
            return false;
        }
        // MOVE_Walking(1) のときのみ短距離跳躍を発動（空中連打・水中誤発火防止）
        if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() !== 1) {
            return false;
        }
        var dx = tLoc.x - cLoc.x;
        var dy = tLoc.y - cLoc.y;
        var horiz = Math.sqrt(dx * dx + dy * dy);
        if (!Number.isFinite(horiz) || horiz <= 1.0) {
            return false;
        }
        var velZTarget = (tLoc.z > cLoc.z + CONFIG.vaultUphillDeltaZUU)
            ? CONFIG.vaultVelZUphill
            : CONFIG.vaultVelZNormal;
        var curVelZ = moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).readFloat();
        var nextVelZ = Number.isFinite(curVelZ) ? Math.max(curVelZ, velZTarget) : velZTarget;

        moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat((dx / horiz) * CONFIG.vaultVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat((dy / horiz) * CONFIG.vaultVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(nextVelZ);
        UCharacterMovementComponent_SetMovementMode(moveComp, 3, 0); // 落下状態へ遷移（MOVE_Falling）
        entry.nextVaultAt = nowTimeSec + CONFIG.vaultCooldownSec;
        return true;
    }

    /**
     * 食人鬼を 2 段階垂直登攀ステートマシン（Phase 1: 垂直上昇）へ移行する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 登攀開始に成功した場合は true。
     */
    function enterCannibalWallClimb(worldPtr, entry, ctrl, targetPtr, cLoc, tLoc, nowTimeSec) {
        if (isShipClimbBlocked(worldPtr, entry, targetPtr, cLoc, tLoc)) {
            return false;
        }
        var moveComp = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp)) {
            return false;
        }
        var mcKey = moveComp.toString();
        if (mcKey !== entry.moveCompKey) {
            cleanupMoveCompTracking(entry);
            entry.moveCompKey = mcKey;
            trackedMoveComps.set(mcKey, entry);
        }

        // バニラ ADH_AIController::Tick が StopMovement 直後に MoveToActor を再発行して
        // Velocity を上書きしないよう、登攀中のみ bChaseTargetCharacter（+0x3AD）を一時停止する
        if (entry.savedChaseTarget === null) {
            entry.savedChaseTarget = ctrl.add(OFFSETS.ADH_AIController_bChaseTargetCharacter).readU8();
        }
        entry.savedCtrl = ctrl;
        ctrl.add(OFFSETS.ADH_AIController_bChaseTargetCharacter).writeU8(0);
        clearActorTimer(ctrl, OFFSETS.ADH_AIController_StuckTimerHandle);
        try { AAIController_StopMovement(ctrl); } catch (eStop) {}

        var origBraking = moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).readFloat();
        var origMaxFly = moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).readFloat();
        entry.savedBrakingFly = Number.isFinite(origBraking) ? origBraking : 0.0;
        entry.savedMaxFlySpeed = (Number.isFinite(origMaxFly) && origMaxFly > 0.0) ? origMaxFly : 600.0;

        var navAgentFlags = moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).readU8();
        moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).writeU8(navAgentFlags | 0x1E);
        var moveStateFlags = moveComp.add(OFFSETS.UNavMovementComponent_MovementState).readU8();
        moveComp.add(OFFSETS.UNavMovementComponent_MovementState).writeU8(moveStateFlags | 0x1E);

        moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).writeFloat(CONFIG.climbFlySpeed);
        moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).writeFloat(0.0);
        entry.pawn.add(OFFSETS.ADH_AnimalCharacter_StuckTimer).writeFloat(0.0);
        UCharacterMovementComponent_SetMovementMode(moveComp, 5, 0); // 飛行状態へ遷移（MOVE_Flying）

        entry.climbPhase = 1; // フェーズ 1: 垂直上昇（CLIMB_UP）
        entry.climbStartAt = nowTimeSec;
        entry.climbStartZ = cLoc.z;
        entry.climbMinGoalZ = Math.max(tLoc.z + CONFIG.climbTopMarginUU, cLoc.z + CONFIG.climbMinClearanceUU);
        entry.climbLastZCheckAt = nowTimeSec + 0.25;
        entry.climbLastCheckZ = cLoc.z;
        entry.climbBackoffUntil = 0.0;
        entry.climbNoZCount = 0;
        entry.climbCrestUntil = 0.0;
        entry.climbNextFloorCheckAt = nowTimeSec + CONFIG.slopeRecoverGraceSec;
        entry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
        entry.walkableSlopeHits = 0;
        entry.stuckCount = 0;
        return true;
    }

    /**
     * 登攀中の食人鬼のフレーム更新を行う（垂直上昇・オーバーハング回避・78 度未満傾角復帰・天面踏み込み）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 登攀継続中は true、終了した場合は false。
     */
    function tickCannibalWallClimb(worldPtr, entry, ctrl, targetPtr, cLoc, tLoc, nowTimeSec) {
        var moveComp = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp) || !cLoc || !tLoc) {
            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
            return false;
        }
        // 登攀中の船体接近・目標乗船を検知した場合は即座に中断する
        if (isTargetOnShip(targetPtr, tLoc) || isPointInShipOBB(cLoc, 40.0, 15.0)) {
            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
            return false;
        }

        var dx = tLoc.x - cLoc.x;
        var dy = tLoc.y - cLoc.y;
        var distXY = Math.sqrt(dx * dx + dy * dy);
        var dist3D = distance3D(cLoc, tLoc);
        var elapsed = nowTimeSec - entry.climbStartAt;
        var zGained = cLoc.z - entry.climbStartZ;

        if (dist3D <= CONFIG.climbExitDistUU ||
            elapsed >= CONFIG.climbMaxDurationSec ||
            zGained >= CONFIG.climbMaxZGainUU) {
            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
            return false;
        }

        var ux = (Number.isFinite(distXY) && distXY > 1.0) ? (dx / distXY) : 0.0;
        var uy = (Number.isFinite(distXY) && distXY > 1.0) ? (dy / distXY) : 0.0;

        // 登攀中は 0.15 秒ごとに船殻・舷梯レイを再検査する
        if (nowTimeSec >= entry.climbNextShipTraceAt) {
            entry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
            if (isNearShipBroadphase(cLoc) && distXY > 1.0) {
                var shipProbe = probeForwardWall(worldPtr, entry.pawn, targetPtr, cLoc, ux, uy, CONFIG.shipForwardTraceDistUU);
                if (shipProbe.hitShip) {
                    exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                    return false;
                }
            }
        }

        ctrl.add(OFFSETS.ADH_AIController_bChaseTargetCharacter).writeU8(0);
        entry.pawn.add(OFFSETS.ADH_AnimalCharacter_StuckTimer).writeFloat(0.0);
        moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).writeFloat(CONFIG.climbFlySpeed);
        moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).writeFloat(0.0);
        if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() !== 5) {
            UCharacterMovementComponent_SetMovementMode(moveComp, 5, 0);
        }
        try {
            if (AAIController_GetMoveStatus(ctrl) === 3) {
                AAIController_StopMovement(ctrl);
            }
        } catch (eSt) {}
        setActorYawUpright(entry.pawn, dx, dy);

        if (entry.climbPhase === 1) {
            // 78 度未満の傾角復帰判定（MOVE_Flying 中は CurrentFloor が空のため K2_FindFloor + 前方レイで判定）
            if (elapsed >= CONFIG.slopeRecoverGraceSec && zGained >= CONFIG.slopeRecoverMinZGainUU &&
                nowTimeSec >= entry.climbNextFloorCheckAt) {
                entry.climbNextFloorCheckAt = nowTimeSec + CONFIG.slopeCheckIntervalSec;
                try {
                    var wallAhead = (distXY > 1.0)
                        ? probeForwardWall(worldPtr, entry.pawn, targetPtr, cLoc, ux, uy, 145.0)
                        : { hitAny: false, hitShip: false, hitSteepWall: false };
                    if (wallAhead.hitShip) {
                        exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                        return false;
                    }
                    if (wallAhead.hitSteepWall) {
                        entry.walkableSlopeHits = 0;
                    } else {
                        floorLocBuf.writeFloat(cLoc.x);
                        floorLocBuf.add(4).writeFloat(cLoc.y);
                        floorLocBuf.add(8).writeFloat(cLoc.z);
                        floorResultBuf.writeByteArray(zeroHitBytes);
                        UCharacterMovementComponent_K2_FindFloor(moveComp, floorLocBuf, floorResultBuf);
                        var flFlags = floorResultBuf.readU8();
                        var bWalkable = (flFlags & 0x02) !== 0;
                        var flDist = floorResultBuf.add(OFFSETS.FFindFloorResult_FloorDist).readFloat();
                        var flNormZ = floorResultBuf.add(OFFSETS.FFindFloorResult_HitNormalZ).readFloat();
                        var flActor = resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitActor));
                        var flComp = resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitComponent));
                        if (bWalkable && Number.isFinite(flDist) && flDist <= CONFIG.slopeRecoverMaxFloorDistUU &&
                            Number.isFinite(flNormZ) && flNormZ > WALKABLE_RECOVER_COS_75 &&
                            !isWarshipOrGangwayActor(flActor, flComp)) {
                            entry.walkableSlopeHits++;
                            if (entry.walkableSlopeHits >= CONFIG.slopeRecoverHitsNeeded) {
                                // 78 度未満の歩行可能斜面・崖天面を検知したため通常歩行へ復帰
                                exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                                return false;
                            }
                        } else {
                            entry.walkableSlopeHits = 0;
                        }
                    }
                } catch (eFl) {}
            }

            var desiredZ = Math.max(tLoc.z + CONFIG.climbTopMarginUU, entry.climbMinGoalZ);
            if (cLoc.z >= desiredZ) {
                entry.climbPhase = 2;
                entry.climbCrestUntil = nowTimeSec + CONFIG.crestDurationSec;
            } else {
                if (nowTimeSec >= entry.climbLastZCheckAt) {
                    var dzStep = cLoc.z - entry.climbLastCheckZ;
                    entry.climbLastCheckZ = cLoc.z;
                    entry.climbLastZCheckAt = nowTimeSec + 0.25;
                    if (nowTimeSec >= entry.climbBackoffUntil && dzStep < 20.0) {
                        entry.climbNoZCount++;
                        if (entry.climbNoZCount >= CONFIG.climbMaxNoZCount) {
                            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                            return false;
                        }
                        entry.climbBackoffUntil = nowTimeSec + CONFIG.climbBackoffSec;
                    } else if (dzStep >= 20.0) {
                        entry.climbNoZCount = 0;
                    }
                }
                if (nowTimeSec < entry.climbBackoffUntil) {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(-ux * CONFIG.climbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(-uy * CONFIG.climbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.climbBackoffVelZ);
                } else {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * CONFIG.climbVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * CONFIG.climbVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.climbVelZ);
                }
                return true;
            }
        }

        // フェーズ 2: 天面踏み込み（崖天面へ水平に押し込んで確実に接地）
        if (nowTimeSec >= entry.climbCrestUntil || distXY <= 95.0) {
            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
            return false;
        }
        moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * CONFIG.crestVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * CONFIG.crestVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.crestVelZ);
        return true;
    }

    /**
     * ワールド内の全レベルアクターを定期走査し、未追跡の食人鬼を補完登録する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     */
    function discoverUntrackedCannibals(worldPtr) {
        if (!worldPtr || worldPtr.isNull() || isPendingKill(worldPtr)) {
            return;
        }
        try {
            var levelsPtr = worldPtr.add(OFFSETS.UWorld_Levels).readPointer();
            var levelCount = worldPtr.add(OFFSETS.UWorld_Levels + 8).readS32();
            if (levelsPtr.isNull() || levelCount <= 0 || levelCount > 64) {
                return;
            }
            var canCls = getCannibalClass();
            for (var li = 0; li < levelCount; li++) {
                var lvl = levelsPtr.add(li * 8).readPointer();
                if (lvl.isNull() || isPendingKill(lvl)) {
                    continue;
                }
                var actorsPtr = lvl.add(OFFSETS.ULevel_Actors).readPointer();
                var actorCount = lvl.add(OFFSETS.ULevel_Actors + 8).readS32();
                if (actorsPtr.isNull() || actorCount <= 0 || actorCount > 16384) {
                    continue;
                }
                for (var ai = 0; ai < actorCount; ai++) {
                    var act = actorsPtr.add(ai * 8).readPointer();
                    if (act.isNull()) {
                        continue;
                    }
                    if (trackedCannibals.has(act.toString())) {
                        continue;
                    }
                    if (!isPendingKill(act) && isA(act, canCls)) {
                        registerCannibalIfNeeded(act);
                    }
                }
            }
        } catch (e) {}
    }

    /**
     * 追跡中の全食人鬼をゲーム内時刻基準で更新し、スタック検知・跳躍・垂直登攀を駆動する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function tickTrackedCannibals(wt) {
        updateWarshipCache(currentGameState);
        if (wt.timeSeconds >= nextActorDiscoveryAt) {
            nextActorDiscoveryAt = wt.timeSeconds + 1.5;
            discoverUntrackedCannibals(wt.world);
        }
        if (trackedCannibals.size === 0) {
            return;
        }
        var dhAiCls = getDhAiControllerClass();
        var entries = Array.from(trackedCannibals.entries());
        for (var i = 0; i < entries.length; i++) {
            var k = entries[i][0];
            var raw = entries[i][1];
            if (!raw) {
                continue;
            }
            var entry = getTrackedCannibal(raw.pawn);
            if (!entry) {
                continue;
            }
            if ((ADH_Character_IsAlive(entry.pawn) & 1) === 0) {
                if (entry.climbPhase !== 0) {
                    exitCannibalWallClimb(entry, ptr(0), wt.timeSeconds);
                }
                cleanupMoveCompTracking(entry);
                trackedCannibals.delete(k);
                continue;
            }

            // 梯子登攀中・罠拘束中・仲間呼び硬直中は登攀を終了して干渉しない
            if (!entry.pawn.add(OFFSETS.ADH_Character_CurrentLadder).readPointer().isNull() ||
                !entry.pawn.add(OFFSETS.ADH_Character_Snare).readPointer().isNull() ||
                entry.pawn.add(OFFSETS.ADH_AnimalCharacter_bCallingForHelp).readU8() !== 0) {
                if (entry.climbPhase !== 0) {
                    exitCannibalWallClimb(entry, ptr(0), wt.timeSeconds);
                }
                continue;
            }

            // バニラ ThreatTable が選択した TargetCharacter（+0x378）のみを参照（ヘイトテーブルは改変しない）
            var ctrl = entry.pawn.add(OFFSETS.APawn_Controller).readPointer();
            if (ctrl.isNull() || isPendingKill(ctrl) || !isA(ctrl, dhAiCls)) {
                if (entry.climbPhase !== 0) {
                    exitCannibalWallClimb(entry, ptr(0), wt.timeSeconds);
                }
                continue;
            }
            var target = ctrl.add(OFFSETS.ADH_AIController_TargetCharacter).readPointer();
            if (target.isNull() || isPendingKill(target) || (ADH_Character_IsAlive(target) & 1) === 0) {
                if (entry.climbPhase !== 0) {
                    exitCannibalWallClimb(entry, ctrl, wt.timeSeconds);
                }
                entry.stuckCount = 0;
                entry.lastProgressDist = null;
                continue;
            }

            var cLoc = getActorLocation(entry.pawn);
            var tLoc = getActorLocation(target);
            if (!cLoc || !tLoc) {
                if (entry.climbPhase !== 0) {
                    exitCannibalWallClimb(entry, ctrl, wt.timeSeconds);
                }
                continue;
            }

            var tKey = target.toString();
            if (tKey !== entry.lastTargetKey) {
                entry.lastTargetKey = tKey;
                entry.lastProgressDist = null;
            }

            var moveCompCur = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
            if (entry.startedOnShip && !moveCompCur.isNull() && !isPendingKill(moveCompCur) &&
                moveCompCur.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 1 &&
                !isAiOnShip(entry.pawn, cLoc)) {
                entry.startedOnShip = false;
            }

            // 垂直壁・氷壁登攀中は 2 段階ステートマシンを実行
            if (entry.climbPhase !== 0) {
                tickCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                continue;
            }

            var dist3D = distance3D(cLoc, tLoc);
            // 近接攻撃圏内（<= 220 UU）では近接戦闘を妨げないようスキップ
            if (dist3D <= CONFIG.meleeExemptDistUU) {
                entry.stuckCount = 0;
                entry.lastProgressLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
                entry.lastProgressDist = dist3D;
                entry.nextStuckCheckAt = wt.timeSeconds + CONFIG.stuckCheckIntervalSec;
                continue;
            }

            if (wt.timeSeconds >= entry.nextStuckCheckAt) {
                var prevLoc = entry.lastProgressLoc;
                var prevDist = entry.lastProgressDist;
                entry.lastProgressLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
                entry.lastProgressDist = dist3D;
                entry.nextStuckCheckAt = wt.timeSeconds + CONFIG.stuckCheckIntervalSec;

                if (prevLoc) {
                    var moved = distance3D(cLoc, prevLoc);
                    var closedDist = (typeof prevDist === 'number') ? (prevDist - dist3D) : moved;
                    var zGainWin = cLoc.z - prevLoc.z;
                    var dz = tLoc.z - cLoc.z;
                    var dxT = tLoc.x - cLoc.x;
                    var dyT = tLoc.y - cLoc.y;
                    var distXY = Math.sqrt(dxT * dxT + dyT * dyT);
                    var canClimbNow = (wt.timeSeconds >= entry.climbCooldownUntil);

                    var moveStatus = 0;
                    var partialPath = false;
                    try { moveStatus = AAIController_GetMoveStatus(ctrl); } catch (eMs) {}
                    try { partialPath = (AAIController_HasPartialPath(ctrl) & 1) !== 0; } catch (ePp) {}

                    // 軍艦上のターゲットには跳躍・登攀を行わないため NavMesh クエリも省略する
                    var targetOnShip = isTargetOnShip(target, tLoc);
                    // このスタック判定ウィンドウ内で最大 1 回だけ NavMesh 経路長を遅延照会する（-1: 未照会, 0: なし, 1: あり）
                    var walkableState = -1;

                    // 条件 A: ターゲットが高所（dz >= 95 UU）で崖下停滞・部分経路停止
                    // 45 m（4500 UU）以内の完全な可歩行 NavMesh 経路が存在する場合は通常経路移動を優先して登攀を抑止する
                    var elevatedStalled = (dz >= CONFIG.elevatedDzUU && distXY <= CONFIG.elevatedMaxXyUU &&
                        ((closedDist < CONFIG.minCloseProgressUU && zGainWin < CONFIG.minZProgressUU) ||
                         (distXY <= CONFIG.closeWallXyUU && (moveStatus !== 3 || partialPath))));
                    if (canClimbNow && !targetOnShip && elevatedStalled) {
                        walkableState = hasWalkableNavPathWithin(
                            wt.world, ctrl, cLoc, tLoc, CONFIG.navWalkablePriorityMaxDistUU
                        ) ? 1 : 0;
                        if (walkableState === 0) {
                            if (enterCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds)) {
                                tickCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                                continue;
                            }
                        }
                    }

                    // 条件 B: 障害物・壁に引っかかり実移動 < 70 UU（船体・舷梯は跳躍・登攀ともに遮断）
                    // 45 m 以内の完全な可歩行経路がある場合は 1 回目の減速では介入せず、連続 2 回以上スタック（stuckCount >= 2）時のみフォールバックする
                    if (moved >= CONFIG.stuckMinProgressUU || targetOnShip) {
                        entry.stuckCount = 0;
                    } else {
                        entry.stuckCount++;
                        if (canClimbNow) {
                            var physicallyStuck = (entry.stuckCount >= 2);
                            var needsNavCheck = (!physicallyStuck || (dz < CONFIG.elevatedDzUU && entry.stuckCount < 3));
                            if (needsNavCheck && walkableState === -1) {
                                walkableState = hasWalkableNavPathWithin(
                                    wt.world, ctrl, cLoc, tLoc, CONFIG.navWalkablePriorityMaxDistUU
                                ) ? 1 : 0;
                            }
                            if (physicallyStuck || walkableState === 0) {
                                var shouldClimb = (dz >= CONFIG.elevatedDzUU ||
                                    (physicallyStuck && walkableState === 0) ||
                                    entry.stuckCount >= 3 ||
                                    !triggerCannibalVault(wt.world, entry, target, cLoc, tLoc, wt.timeSeconds));
                                if (shouldClimb) {
                                    if (enterCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds)) {
                                        tickCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /**
     * ADH_AIControllerMonster::CharacterStuck の置換ハンドラ。
     * 登攀中または登攀直後猶予中の追跡食人鬼のみスタック自爆を抑止し、他はそのまま実行する。
     * @param {NativePointer} ctrlPtr - ADH_AIControllerMonster ポインタ。
     */
    function handleMonsterCharacterStuck(ctrlPtr) {
        try {
            if (ctrlPtr && !ctrlPtr.isNull() && !isPendingKill(ctrlPtr)) {
                var controlled = ctrlPtr.add(OFFSETS.ADH_AIController_ControlledCharacter).readPointer();
                var entry = getTrackedCannibal(controlled);
                if (entry) {
                    var wt = getWorldAndTime();
                    if (entry.climbPhase !== 0 || wt.timeSeconds < entry.climbProtectedUntil) {
                        return;
                    }
                }
            }
        } catch (e) {}
        if (origMonsterCharacterStuck) {
            origMonsterCharacterStuck(ctrlPtr);
        }
    }

    /**
     * UCharacterMovementComponent::IsWalkable 入口フック（受動物理による登船防止ガード）。
     * 追跡中の食人鬼が軍艦・舷梯へ接地しようとした場合のみ遮断フラグを立てる。
     * @param {NativePointer[]} args - フック引数配列（args[0]: MoveComp*, args[1]: FHitResult*）。
     */
    function onIsWalkableEnter(args) {
        this.blockShipWalk = false;
        try {
            var mc = args[0];
            if (!mc || mc.isNull()) {
                return;
            }
            var entry = trackedMoveComps.get(mc.toString());
            if (!entry) {
                return; // プレイヤー・通常野生動物は O(1) で即時素通し
            }
            var hitPtr = args[1];
            if (!hitPtr || hitPtr.isNull() || (hitPtr.readU8() & 1) === 0) {
                return;
            }
            var hitActor = resolveWeakObject(hitPtr.add(OFFSETS.FHitResult_Actor));
            var hitComp = resolveWeakObject(hitPtr.add(OFFSETS.FHitResult_Component));
            if (isWarshipOrGangwayActor(hitActor, hitComp)) {
                if (!entry.startedOnShip) {
                    // 船外スポーンの食人鬼は船殻・舷梯・甲板縁を一切歩行不可とする
                    this.blockShipWalk = true;
                } else {
                    var hitNormZ = hitPtr.add(OFFSETS.FHitResult_ImpactNormal + 8).readFloat();
                    if (Number.isFinite(hitNormZ) && hitNormZ < 0.71) {
                        // 船内スポーン個体でも船縁・柱・マスト等の急傾斜は登らせない
                        this.blockShipWalk = true;
                    }
                }
            }
        } catch (e) {}
    }

    /**
     * UCharacterMovementComponent::IsWalkable 出口フック。遮断フラグ成立時に戻り値を false（0）へ置換する。
     * @param {InvocationReturnValue} retval - 戻り値ラッパー。
     */
    function onIsWalkableLeave(retval) {
        try {
            if (this.blockShipWalk) {
                retval.replace(ptr(0));
            }
        } catch (e) {}
    }

    /**
     * ADH_AIController::OnPossess 入口フック。憑依対象が食人鬼であれば追跡登録する。
     * @param {NativePointer[]} args - フック引数配列（args[1]: APawn*）。
     */
    function onAiControllerPossessEnter(args) {
        try {
            registerCannibalIfNeeded(args[1]);
        } catch (e) {}
    }

    /**
     * ADH_AnimalCharacter::BeginPlay 入口フック。ワールド配置済み食人鬼を補完登録する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_AnimalCharacter*）。
     */
    function onAnimalBeginPlayEnter(args) {
        try {
            registerCannibalIfNeeded(args[0]);
        } catch (e) {}
    }

    /**
     * ADH_AnimalCharacter::Destroyed / ADH_Character::OnDied 入口フック。追跡を即時解除する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ACharacter*）。
     */
    function onAnimalDestroyedOrDiedEnter(args) {
        try {
            untrackCannibal(args[0]);
        } catch (e) {}
    }

    /**
     * ADH_GameState::Tick 入口フック。ゲーム内時刻基準で全追跡食人鬼の登攀制御を更新する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_GameState*）。
     */
    function onGameStateTickEnter(args) {
        try {
            currentGameState = args[0];
            var wt = getWorldAndTime();
            if (wt.world.isNull()) {
                return;
            }
            resetAllTrackedCannibals(wt.world);
            tickTrackedCannibals(wt);
        } catch (e) {}
    }

    // ========================================================================
    // 3. フック登録・初期化処理
    // ========================================================================

    // QuickJS GC による NativeCallback トランポリン解放防止のためグローバルへ常駐保持
    if (!Array.isArray(globalThis.__dhPinnedCallbacks)) {
        globalThis.__dhPinnedCallbacks = [];
    }
    globalThis.__dhPinnedCallbacks.push.apply(globalThis.__dhPinnedCallbacks, pinnedCallbacks);

    // 1. ADH_AIControllerMonster::CharacterStuck（replaceFast: 登攀中の自爆抑止）
    origMonsterCharacterStuck = new NativeFunction(
        Interceptor.replaceFast(monsterCharacterStuckAddr, characterStuckCb),
        'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );

    // 2. UCharacterMovementComponent::IsWalkable（受動物理による登船防止ガード: onLeave 計 1 件）
    Interceptor.attach(isWalkableAddr, {
        onEnter: onIsWalkableEnter,
        onLeave: onIsWalkableLeave
    });

    // 3. ADH_AIController::OnPossess（onEnter のみ）
    Interceptor.attach(aiControllerPossessAddr, {
        onEnter: onAiControllerPossessEnter
    });

    // 4. ADH_AnimalCharacter::BeginPlay（onEnter のみ）
    Interceptor.attach(animalBeginPlayAddr, {
        onEnter: onAnimalBeginPlayEnter
    });

    // 5. ADH_AnimalCharacter::Destroyed / ADH_Character::OnDied（onEnter のみ）
    Interceptor.attach(animalDestroyedAddr, {
        onEnter: onAnimalDestroyedOrDiedEnter
    });
    Interceptor.attach(characterOnDiedAddr, {
        onEnter: onAnimalDestroyedOrDiedEnter
    });

    // 6. ADH_GameState::Tick（onEnter のみ）
    Interceptor.attach(gameStateTickAddr, {
        onEnter: onGameStateTickEnter
    });

    log('初期化完了（食人鬼 45m以内可歩行NavMesh優先 + 高崖登攀(65m/18s)+<78度傾角復帰 + 2B軍艦・舷梯3層登船防止ガード + バニラThreatTable互換）');
})();
