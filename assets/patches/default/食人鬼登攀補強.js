/**
 * @file 食人鬼登攀補強パッチ（デフォルト自動注入）。
 * 食人鬼（ADH_CannibalCharacter）に対し、20 m（2000 UU・ヒステリシス 2250 UU）以内の完全な可歩行
 * NavMesh 経路を優先しつつ、最大 20 m（2000 UU）計算距離での低・中・広幅障害物に対する左右迂回ステアリング
 * （モデル幅基準の 2 リング近距離迂回＋地形追従型の広幅 20 m 迂回走査）、
 * 迂回路がない急斜面・垂直氷壁・高崖（Expanse 旧/新マップの 25〜55 m 級岸壁含む）で個体カプセル全高（H）に
 * 比例した段階的登攀（低障害物での過上昇防止・<75 度傾角即時復帰・空振り上昇抑止・早期接地天面踏み込み）、
 * 軍艦・舷梯への乗船を完全に禁止する 3 層登船防止ガード、
 * および召喚食人鬼（Summoner 設定済み・稼働開始後）の 180 秒＋3〜15 秒ランダム揺らぎによる自然死亡制御を提供する。
 * 2C4G（Intel Xeon Gold 6133 想定）サーバー保護のため 1 Tick あたりのレイ・登攀検査・NavMesh A* 照会を厳格制限し、
 * バニラ BP_CannibalController_C / ThreatTable / TargetCharacter と完全互換を維持、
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
    var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');
    // 登攀リンク（NavArea_Climb / ANavLink_Climb）を除外して純粋な可歩行 NavMesh のみを評価する既定フィルタパス
    var NAV_QUERY_NOCLIMB_PATH = '/Game/Blueprints/AI/NavQuery_NoClimb.NavQuery_NoClimb_C';
    // 広幅障害物に対する最大 20 m（2000 UU）段階走査リング（ホットパス配列再確保を排除）
    var WIDE_DETOUR_RINGS_UU = [600.0, 1200.0, 2000.0];
    // 船体前方チェック用の足元基準高さ比率（モデル全高 H に対する比率）
    var SHIP_FORWARD_HEIGHT_RATIOS = [0.25, 0.65, 1.05];

    var CONFIG = {
        walkableFloorAngleDeg: 78.0,
        minMaxStepHeightUU: 75.0,
        meleeExemptDistUU: 220.0,
        climbExitDistUU: 180.0,
        stuckCheckIntervalSec: 0.70,
        stuckMinProgressUU: 70.0,

        // 実行時カプセル取得失敗時のフォールバック値（BP_Cannibal.uexp / BP_HumanCharacter.uexp 実測検証済）
        defaultCapsuleHalfHeightUU: 44.0,
        defaultCapsuleRadiusUU: 34.0,
        defaultTargetHalfHeightUU: 88.0,

        // 20 m（2000 UU）以内に完全な可歩行 NavMesh 経路がある場合は壁登りを抑止して通常移動を優先する
        navWalkablePriorityMaxDistUU: 2000.0,
        // 20 m 境界付近でのモード振動を防ぐヒステリシス解除距離（22.5 m = 2250 UU、navCacheMaxMoveUU と整合する +250 UU 幅）
        navWalkablePriorityReleaseDistUU: 2250.0,
        // NavMesh 端点投影誤差を見込んだ直線距離の高速除外マージン（UU）
        navQueryFastRejectMarginUU: 800.0,
        // 個体別 NavMesh 経路優先結果キャッシュ（1.0 秒 / 移動 250 UU 以内は A* 再実行を省略）
        navCacheTtlSec: 1.0,
        navCacheMaxMoveUU: 250.0,

        // 最大 20 m（2000 UU）計算距離の左右迂回ステアリング設定
        detourMaxCalcDistUU: 2000.0,
        detourFastCheckIntervalSec: 0.35,
        detourFastLowSpeedUU: 145.0,
        detourFastMinMovedUU: 48.0,
        detourMissBackoffSec: 0.45,
        detourForwardProbeDistUU: 210.0,
        detourFastForwardProbeDistUU: 175.0,
        // 足元基準のモデル全高（H）比率による前方探査高度（0.35H / 0.75H / 2.2H）
        detourForwardLowRatio: 0.35,
        detourForwardMidRatio: 0.75,
        detourForwardHighRatio: 2.2,
        detourProbeBodyRatio: 0.55,
        detourHighClearGapUU: 95.0,
        // ターゲット足元高度差がこの値以上かつ高崖壁のときのみ直接登攀を優先
        detourMaxTallCliffFootDzUU: 220.0,
        // Ring 1（近距離 135 UU = 約 4R）-> Ring 2（中距離 275 UU = 約 8R）-> 広幅走査（600..2000 UU）
        detourSideOffsetInnerUU: 135.0,
        detourSideOffsetOuterUU: 275.0,
        detourMinSideClearUU: 85.0,
        detourForwardClearDistUU: 270.0,
        detourForwardGainMinUU: 105.0,
        detourWideForwardClearDistUU: 320.0,
        detourWideScanMaxAgeSec: 0.45,
        detourWideScanMaxMoveUU: 120.0,
        detourWideExhaustedCooldownSec: 1.5,
        detourAdvanceDistUU: 230.0,
        detourAcceptRadiusUU: 45.0,
        detourPhase1ArriveXYUU: 68.0,
        detourPhase2ArriveXYUU: 75.0,
        detourPhase1MaxSec: 0.78,
        detourTotalTtlSec: 1.55,
        detourWidePhase1MaxCapSec: 7.5,
        detourWideSpeedEstUU: 380.0,
        detourWideExtraTtlSec: 1.5,
        detourStallCheckSec: 0.45,
        detourStallMinMoveUU: 42.0,
        detourFallAbortSec: 0.45,
        detourSuccessCooldownSec: 0.45,
        detourFailCooldownSec: 0.85,
        detourSideMemorySec: 4.0,
        detourSideHysteresisBonus: 140.0,
        detourFailSideMemorySec: 3.0,
        detourFailSidePenalty: 220.0,
        detourStuckGraceSec: 1.0,
        detourMinSuccessMoveUU: 100.0,

        // 2C4G（Gold 6133）サーバー性能保護用: 1 Tick あたりの厳格ハード上限
        maxDetourProbesPerTick: 2,
        maxDetourTracesPerTick: 12,
        minDetourTracesForProbe: 9,
        minDetourTracesForWideStep: 3,
        maxDetourTracesPerProbe: 12,
        maxClimbChecksPerTick: 4,
        maxNavQueriesPerTick: 1,

        // 足元基準の高所ターゲット判定（1.1 m 以上の氷段差・氷壁・高崖、水平 20 m = 2000 UU まで）
        elevatedFootDzUU: 110.0,
        elevatedMaxXyUU: 2000.0,
        closeWallXyUU: 900.0,
        minCloseProgressUU: 90.0,
        minZProgressUU: 45.0,

        // モデル全高（H=88 UU）基準の穏やかな小段差跳躍（頂点約 1.15H = 101 UU）
        vaultVelZNormal: 445.0,
        vaultVelZUphill: 475.0,
        vaultUphillFootDzUU: 45.0,
        vaultVelXY: 390.0,
        vaultCooldownSec: 1.2,

        // モデル全高（H）比例の段階的登攀パラメータ（低障害物での過上昇を抑止しつつ雪の裾斜面・後退氷壁・Expanse 高崖も確実に登攀）
        climbFlySpeed: 900.0,
        climbSegmentHeightRatio: 0.85,
        climbLipHalfSegRatio: 0.45,
        climbTallSegStepRatio: 1.50,
        climbBaseVelZ: 300.0,
        climbTallVelZ: 440.0,
        climbTallRampSegIndex: 3,
        climbVelXY: 210.0,
        climbApproachVelXY: 260.0,
        climbBackoffVelXY: 220.0,
        climbBackoffVelZ: 260.0,
        climbBackoffSec: 0.24,
        climbShinHeightRatio: 0.30,
        climbHeadHeightRatio: 0.85,
        climbWallProbeMinDistUU: 60.0,
        climbWallProbeHeightMult: 0.90,
        climbPreProbeElevatedMaxDistUU: 420.0,
        climbLedgeAheadMinDistUU: 38.0,
        climbLedgeAheadHeightMult: 0.55,
        climbTopFootMarginRatio: 0.25,
        climbRimAbortMarginMinUU: 110.0,
        climbRimAbortMarginHeightMult: 1.25,
        climbSlopeFloorTolMinUU: 28.0,
        climbSlopeFloorTolRatio: 0.55,
        climbOpenAirMaxSegs: 1,
        crestVelXY: 400.0,
        crestVelZ: -40.0,
        crestDurationSec: 0.36,
        crestFloorCheckDelaySec: 0.08,
        crestFloorCheckIntervalSec: 0.08,
        crestTouchdownMaxFloorDistUU: 18.0,
        climbMaxDurationSec: 18.0,
        climbMaxZGainUU: 6500.0,
        climbMaxNoZCount: 6,
        climbCooldownSec: 0.85,
        climbEnclosedBackoffSec: 4.5,
        climbEnclosedAboveTargetMinUU: 90.0,
        climbEnclosedCeilingProbeUU: 320.0,
        climbEnclosedSameWallSlackUU: 220.0,
        climbStuckGraceSec: 1.5,

        // 軍艦・舷梯の登船防止ガード（Departure_Persistent 実測境界基準）
        shipBroadphaseRadiusUU: 3600.0,
        shipObbMinX: -2580.0,
        shipObbMaxX: 2060.0,
        shipObbMinY: -530.0,
        shipObbMaxY: 530.0,
        shipObbMinZ: -350.0,
        shipObbMaxZ: 3700.0,
        shipForwardTraceDistUU: 260.0,
        shipMidClimbTraceIntervalSec: 0.15,

        // 召喚食人鬼の最大生存時間（UWorld::TimeSeconds 基準、稼働開始から 180 秒＋個体別 3〜15 秒揺らぎで自然死亡させる）
        summonedCannibalMaxLifetimeSec: 180.0,
        summonedCannibalLifetimeJitterMinSec: 3.0,
        summonedCannibalLifetimeJitterMaxSec: 15.0,
        summonedCannibalLifetimeKillDamage: 9999.0
    };

    // DreadHungerServer-Win64-Shipping.pdb 検証済み RVA 一覧
    var RVA = {
        GUObjectArray: 0x45C40C8,
        GWorld: 0x46ED420,
        FMemory_Free: 0x105DD50,
        FName_GetPlainNameString: 0x11604F0,
        UClass_GetPrivateStaticClass: 0x11F02E0,
        StaticFindObject: 0x137AAA0,
        StaticLoadObject: 0x137B290,
        FCollisionResponseParams_DefaultResponseParam: 0x46C6EA8,

        APawn_GetPrivateStaticClass: 0x2A9E710,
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
        AAIController_MoveToLocation: 0x2D708B0,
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
        UNavigationSystemV1_GetPathLength: 0x2C8E320,
        UGameplayStatics_ApplyDamage: 0x2555870,
        UWorld_DestroyActor: 0x2616240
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
        UCapsuleComponent_CapsuleHalfHeight: 0x468,
        UCapsuleComponent_CapsuleRadius: 0x46C,
        UStaticMeshComponent_StaticMesh: 0x488,

        AActor_RootComponent: 0x130,
        UWorld_Levels: 0x138,
        ULevel_Actors: 0x98,
        UWorld_TimeSeconds: 0x598,
        ADH_GameState_Warship: 0x2B0,

        APawn_Controller: 0x258,
        ACharacter_CharacterMovement: 0x288,
        ACharacter_CapsuleComponent: 0x290,
        ACharacter_BasedMovement: 0x298,
        ADH_Character_CurrentLadder: 0x640,
        ADH_Character_Snare: 0x7A0,
        ADH_HumanCharacter_ShipBase: 0x9F8,
        ADH_AnimalCharacter_Summoner: 0x9D8,
        ADH_AnimalCharacter_bCallingForHelp: 0x9E0,
        ADH_AnimalCharacter_StuckTimer: 0xA4C,
        ADH_CannibalCharacter_bActive: 0xB10,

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
    var UClass_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.UClass_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var StaticFindObject = new NativeFunction(moduleBase.add(RVA.StaticFindObject), 'pointer', ['pointer', 'pointer', 'pointer', 'int8'], { abi: 'win64', exceptions: 'propagate' });
    var StaticLoadObject = new NativeFunction(moduleBase.add(RVA.StaticLoadObject), 'pointer', ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'pointer', 'int8', 'pointer'], { abi: 'win64', exceptions: 'propagate' });

    var APawn_GetPrivateStaticClass = new NativeFunction(
        moduleBase.add(RVA.APawn_GetPrivateStaticClass),
        'pointer', [], { abi: 'win64', exceptions: 'propagate' }
    );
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
    var AAIController_MoveToLocation = new NativeFunction(
        moduleBase.add(RVA.AAIController_MoveToLocation),
        'uint8', ['pointer', 'pointer', 'float', 'uint8', 'uint8', 'uint8', 'uint8', 'pointer', 'uint8'],
        { abi: 'win64', exceptions: 'propagate' }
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
    var UGameplayStatics_ApplyDamage = new NativeFunction(
        moduleBase.add(RVA.UGameplayStatics_ApplyDamage),
        'float', ['pointer', 'float', 'pointer', 'pointer', 'pointer'],
        { abi: 'win64', exceptions: 'propagate' }
    );
    var UWorld_DestroyActor = new NativeFunction(
        moduleBase.add(RVA.UWorld_DestroyActor),
        'uint8', ['pointer', 'pointer', 'uint8', 'uint8'],
        { abi: 'win64', exceptions: 'propagate' }
    );

    // ゲームスレッド専用の再利用作業バッファ（ホットパス Memory.alloc = 0）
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
    var detourDestBuf = Memory.alloc(16);
    var navQueryNoClimbPathBuf = Memory.allocUtf16String(NAV_QUERY_NOCLIMB_PATH);
    var zeroHitBytes = new Array(0xA0).fill(0);

    // 1 Tick あたりの性能保護予算（毎 Tick リセットして再利用）
    var tickDetourBudget = {
        probesLeft: 0,
        tracesLeft: 0,
        climbChecksLeft: 0,
        navQueriesLeft: 0
    };

    // モジュールスコープ状態・キャッシュ
    var cachedPawnClass = ptr(0);
    var cachedCannibalClass = ptr(0);
    var cachedHumanClass = ptr(0);
    var cachedDhAiCtrlClass = ptr(0);
    var cachedWarshipClass = ptr(0);
    var cachedUClassStatic = ptr(0);
    var cachedNavQueryNoClimbClass = ptr(0);
    var navQueryNoClimbLookupDone = false;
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
     * APawn の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} APawn の UClass ポインタ。
     */
    function getPawnClass() {
        if (cachedPawnClass.isNull()) {
            cachedPawnClass = APawn_GetPrivateStaticClass();
        }
        return cachedPawnClass;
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
     * NavArea_Climb（氷壁・梯子用 NavLink_Climb）を除外する既定 NavQuery_NoClimb_C クラスを遅延取得してキャッシュする。
     * 未ロード時は StaticLoadObject へフォールバックし、氷壁上の登攀リンクを「歩行可能な 20 m 以内経路」と誤認する不具合を防ぐ。
     * @returns {NativePointer} UNavQuery_NoClimb_C ポインタ（取得不可時は NULL）。
     */
    function getNoClimbNavFilterClass() {
        if (!cachedNavQueryNoClimbClass.isNull()) {
            if (!isPendingKill(cachedNavQueryNoClimbClass)) {
                return cachedNavQueryNoClimbClass;
            }
            cachedNavQueryNoClimbClass = ptr(0);
            navQueryNoClimbLookupDone = false;
        }
        if (navQueryNoClimbLookupDone) {
            return ptr(0);
        }
        navQueryNoClimbLookupDone = true;
        try {
            if (cachedUClassStatic.isNull()) {
                cachedUClassStatic = UClass_GetPrivateStaticClass();
            }
            if (!cachedUClassStatic.isNull()) {
                var found = StaticFindObject(cachedUClassStatic, ANY_PACKAGE, navQueryNoClimbPathBuf, 0);
                if (found && !found.isNull() && !isPendingKill(found)) {
                    cachedNavQueryNoClimbClass = found;
                    return found;
                }
                var loaded = StaticLoadObject(cachedUClassStatic, ptr(0), navQueryNoClimbPathBuf, ptr(0), 0, ptr(0), 1, ptr(0));
                if (loaded && !loaded.isNull() && !isPendingKill(loaded)) {
                    cachedNavQueryNoClimbClass = loaded;
                    return loaded;
                }
            }
        } catch (e) {}
        return ptr(0);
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
     * ACharacter の CapsuleComponent から実行時スケール込みのカプセル半高・全高・半径を読み取る。
     * @param {NativePointer} charPtr - 対象 ACharacter ポインタ。
     * @param {number} fallbackHH - 取得不可時の既定半高（UU）。
     * @param {number} fallbackR - 取得不可時の既定半径（UU）。
     * @returns {{halfHeight: number, fullHeight: number, radius: number}} カプセル寸法オブジェクト。
     */
    function readActorCapsuleMetrics(charPtr, fallbackHH, fallbackR) {
        var hh = fallbackHH;
        var rad = fallbackR;
        if (charPtr && !charPtr.isNull() && !isPendingKill(charPtr)) {
            try {
                var capComp = charPtr.add(OFFSETS.ACharacter_CapsuleComponent).readPointer();
                if (!capComp.isNull() && !isPendingKill(capComp)) {
                    var rawHH = capComp.add(OFFSETS.UCapsuleComponent_CapsuleHalfHeight).readFloat();
                    var rawR = capComp.add(OFFSETS.UCapsuleComponent_CapsuleRadius).readFloat();
                    var sx = Math.abs(capComp.add(OFFSETS.USceneComponent_ComponentToWorldScale).readFloat());
                    var sy = Math.abs(capComp.add(OFFSETS.USceneComponent_ComponentToWorldScale + 4).readFloat());
                    var sz = Math.abs(capComp.add(OFFSETS.USceneComponent_ComponentToWorldScale + 8).readFloat());
                    var scaleZ = (Number.isFinite(sz) && sz >= 0.2 && sz <= 5.0) ? sz : 1.0;
                    var scaleXY = (Number.isFinite(sx) && Number.isFinite(sy) && sx >= 0.2 && sx <= 5.0 && sy >= 0.2 && sy <= 5.0)
                        ? Math.max(sx, sy) : 1.0;
                    if (Number.isFinite(rawHH) && rawHH >= 8.0 && rawHH <= 250.0) {
                        hh = rawHH * scaleZ;
                    }
                    if (Number.isFinite(rawR) && rawR >= 5.0 && rawR <= 150.0) {
                        rad = rawR * scaleXY;
                    }
                }
            } catch (e) {}
        }
        return { halfHeight: hh, fullHeight: hh * 2.0, radius: rad };
    }

    /**
     * ACharacter の実行時スケール込みカプセル半高（UU）のみを軽量に読み取る。
     * @param {NativePointer} charPtr - 対象 ACharacter ポインタ。
     * @param {number} fallbackHH - 取得不可時の既定半高（UU）。
     * @returns {number} スケール込みカプセル半高（UU）。
     */
    function readActorHalfHeight(charPtr, fallbackHH) {
        if (!charPtr || charPtr.isNull() || isPendingKill(charPtr)) {
            return fallbackHH;
        }
        try {
            var capComp = charPtr.add(OFFSETS.ACharacter_CapsuleComponent).readPointer();
            if (capComp.isNull() || isPendingKill(capComp)) {
                return fallbackHH;
            }
            var rawHH = capComp.add(OFFSETS.UCapsuleComponent_CapsuleHalfHeight).readFloat();
            var sz = Math.abs(capComp.add(OFFSETS.USceneComponent_ComponentToWorldScale + 8).readFloat());
            var scaleZ = (Number.isFinite(sz) && sz >= 0.2 && sz <= 5.0) ? sz : 1.0;
            if (Number.isFinite(rawHH) && rawHH >= 8.0 && rawHH <= 250.0) {
                return rawHH * scaleZ;
            }
        } catch (e) {}
        return fallbackHH;
    }

    /**
     * RootComponent のクォータニオンからアクターの水平前方単位ベクトル（XY）を直接算出する。
     * @param {NativePointer} actorPtr - 対象 AActor ポインタ。
     * @returns {{x: number, y: number}|null} 正規化済み前方 XY ベクトル（取得不可時は null）。
     */
    function readActorForwardXY(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return null;
        }
        try {
            var root = actorPtr.add(OFFSETS.AActor_RootComponent).readPointer();
            if (root.isNull() || isPendingKill(root)) {
                return null;
            }
            var qx = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat).readFloat();
            var qy = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 4).readFloat();
            var qz = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 8).readFloat();
            var qw = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 12).readFloat();
            if (!Number.isFinite(qx) || !Number.isFinite(qy) || !Number.isFinite(qz) || !Number.isFinite(qw)) {
                return null;
            }
            var fx = 1.0 - 2.0 * (qy * qy + qz * qz);
            var fy = 2.0 * (qx * qy + qw * qz);
            var len = Math.sqrt(fx * fx + fy * fy);
            if (!Number.isFinite(len) || len <= 0.05) {
                return null;
            }
            return { x: fx / len, y: fy / len };
        } catch (e) {
            return null;
        }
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
     * ECC_Pawn チャンネルで単一レイキャストを実行し、衝突有無・初期貫通・軍艦/ポーン判定・距離・法線を返す。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} ignoreA - 除外アクター 1。
     * @param {NativePointer} ignoreB - 除外アクター 2。
     * @param {number} sx - 始点 X。
     * @param {number} sy - 始点 Y。
     * @param {number} sz - 始点 Z。
     * @param {number} ex - 終点 X。
     * @param {number} ey - 終点 Y。
     * @param {number} ez - 終点 Z。
     * @param {NativePointer} [ignoreC] - 追加除外アクター 3（省略可、TInlineAllocator<8> 範囲内）。
     * @param {NativePointer} [ignoreD] - 追加除外アクター 4（省略可、TInlineAllocator<8> 範囲内）。
     * @returns {{hit: boolean, startPenetrating: boolean, isShip: boolean, isPawn: boolean, hitActor: NativePointer, dist: number, normX: number, normY: number, normZ: number}} レイキャスト結果。
     */
    function traceSinglePawnRay(worldPtr, ignoreA, ignoreB, sx, sy, sz, ex, ey, ez, ignoreC, ignoreD) {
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
            if (ignoreC && !ignoreC.isNull() && !isPendingKill(ignoreC)) {
                FCollisionQueryParams_AddIgnoredActor(queryParamsBuf, ignoreC);
            }
            if (ignoreD && !ignoreD.isNull() && !isPendingKill(ignoreD)) {
                FCollisionQueryParams_AddIgnoredActor(queryParamsBuf, ignoreD);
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
            var hitFlags = traceHitBuf.readU8();
            if ((ok & 1) === 0 || (hitFlags & 0x01) === 0) {
                return {
                    hit: false,
                    startPenetrating: false,
                    isShip: false,
                    isPawn: false,
                    hitActor: ptr(0),
                    dist: 99999.0,
                    normX: 0.0,
                    normY: 0.0,
                    normZ: 1.0
                };
            }
            var hitActor = resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Actor));
            var hitComp = resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Component));
            var dist = traceHitBuf.add(OFFSETS.FHitResult_Distance).readFloat();
            var normX = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal).readFloat();
            var normY = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal + 4).readFloat();
            var normZ = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal + 8).readFloat();
            return {
                hit: true,
                startPenetrating: (hitFlags & 0x02) !== 0,
                isShip: isWarshipOrGangwayActor(hitActor, hitComp),
                isPawn: !hitActor.isNull() && isA(hitActor, getPawnClass()),
                hitActor: hitActor,
                dist: Number.isFinite(dist) ? dist : 0.0,
                normX: Number.isFinite(normX) ? normX : 0.0,
                normY: Number.isFinite(normY) ? normY : 0.0,
                normZ: Number.isFinite(normZ) ? normZ : 0.0
            };
        } catch (e) {
            return {
                hit: false,
                startPenetrating: false,
                isShip: false,
                isPawn: false,
                hitActor: ptr(0),
                dist: 99999.0,
                normX: 0.0,
                normY: 0.0,
                normZ: 1.0
            };
        }
    }

    /**
     * 群れで密集する味方食人鬼ポーンを最大 2 体まで透過除外しつつ地形・氷壁・船体へのレイキャストを実行する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} selfPawn - 発射元ポーンポインタ。
     * @param {NativePointer} targetPtr - ターゲットポインタ。
     * @param {number} sx - 始点 X。
     * @param {number} sy - 始点 Y。
     * @param {number} sz - 始点 Z。
     * @param {number} ex - 終点 X。
     * @param {number} ey - 終点 Y。
     * @param {number} ez - 終点 Z。
     * @returns {{hit: boolean, startPenetrating: boolean, isShip: boolean, isPawn: boolean, hitActor: NativePointer, dist: number, normX: number, normY: number, normZ: number}} レイキャスト結果。
     */
    function traceWallRayIgnorePawns(worldPtr, selfPawn, targetPtr, sx, sy, sz, ex, ey, ez) {
        var r = traceSinglePawnRay(worldPtr, selfPawn, targetPtr, sx, sy, sz, ex, ey, ez);
        if (r.hit && r.isPawn && !r.hitActor.isNull()) {
            var pawn1 = r.hitActor;
            r = traceSinglePawnRay(worldPtr, selfPawn, targetPtr, sx, sy, sz, ex, ey, ez, pawn1);
            if (r.hit && r.isPawn && !r.hitActor.isNull() && !r.hitActor.equals(pawn1)) {
                r = traceSinglePawnRay(worldPtr, selfPawn, targetPtr, sx, sy, sz, ex, ey, ez, pawn1, r.hitActor);
            }
        }
        return r;
    }

    /**
     * 足元基準のモデル全高（H）比率 3 高度から前方へレイを飛ばし、軍艦・舷梯の有無を調査する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} pawnPtr - 発射元の食人鬼ポインタ。
     * @param {NativePointer} targetPtr - 除外するターゲットポインタ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 基準座標。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} maxDist - 探索距離（UU）。
     * @param {number} [halfHeight] - カプセル半高（UU、省略時は既定値）。
     * @returns {{hitShip: boolean}} 前方探査結果。
     */
    function probeForwardWall(worldPtr, pawnPtr, targetPtr, fromLoc, ux, uy, maxDist, halfHeight) {
        var res = { hitShip: false };
        if (!worldPtr || worldPtr.isNull() || !fromLoc) {
            return res;
        }
        var hh = (typeof halfHeight === 'number' && Number.isFinite(halfHeight))
            ? halfHeight
            : CONFIG.defaultCapsuleHalfHeightUU;
        var footZ = fromLoc.z - hh;
        var fullH = hh * 2.0;
        for (var i = 0; i < SHIP_FORWARD_HEIGHT_RATIOS.length; i++) {
            var z = footZ + fullH * SHIP_FORWARD_HEIGHT_RATIOS[i];
            var r = traceSinglePawnRay(
                worldPtr, pawnPtr, targetPtr,
                fromLoc.x, fromLoc.y, z,
                fromLoc.x + ux * maxDist, fromLoc.y + uy * maxDist, z
            );
            if (r.hit && !r.isPawn && r.isShip) {
                res.hitShip = true;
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
            var probe = probeForwardWall(worldPtr, entry.pawn, targetPtr, cLoc, ux, uy, CONFIG.shipForwardTraceDistUU, entry.capsuleHalfHeight);
            if (probe.hitShip) {
                return true;
            }
        }
        return false;
    }

    /**
     * 現在座標から目標座標までの完全な可歩行 NavMesh 経路長を照会する。
     * UNavigationSystemV1::GetPathLength（0x2C8E320）は完全経路成立時のみ ENavigationQueryResult::Success（3）を返し、
     * 部分経路は Fail（2）となるため、通常経路による迂回可能性を正確に判定できる。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} ctrlPtr - ADH_AIController ポインタ（WorldContext および ChaseFilter 参照元）。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 始点ワールド座標。
     * @param {{x: number, y: number, z: number}|null} toLoc - 終点ワールド座標。
     * @param {number} fastRejectDistUU - 直線距離がこの値を超えた場合に NavMesh 照会を省略する上限（UU）。
     * @returns {number} 完全経路成立時は経路長（>= 0.0）、不成立・高速除外・失敗時は -1.0。
     */
    function queryWalkableNavPathLength(worldPtr, ctrlPtr, fromLoc, toLoc, fastRejectDistUU) {
        if (!fromLoc || !toLoc || !Number.isFinite(fastRejectDistUU) || fastRejectDistUU <= 0.0) {
            return -1.0;
        }
        var euclid3D = distance3D(fromLoc, toLoc);
        if (!Number.isFinite(euclid3D) || euclid3D > fastRejectDistUU) {
            return -1.0;
        }
        var worldContext = ptr(0);
        var filterClass = getNoClimbNavFilterClass();
        if (ctrlPtr && !ctrlPtr.isNull() && !isPendingKill(ctrlPtr)) {
            worldContext = ctrlPtr;
            if (filterClass.isNull()) {
                try {
                    var cf = ctrlPtr.add(OFFSETS.ADH_AIController_ChaseFilter).readPointer();
                    if (!cf.isNull() && !isPendingKill(cf)) {
                        filterClass = cf;
                    }
                } catch (eCf) {}
            }
        } else if (worldPtr && !worldPtr.isNull() && !isPendingKill(worldPtr)) {
            worldContext = worldPtr;
        }
        if (worldContext.isNull()) {
            return -1.0;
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
                return -1.0;
            }
            var pathLen = navPathLenBuf.readFloat();
            return (Number.isFinite(pathLen) && pathLen >= 0.0) ? pathLen : -1.0;
        } catch (e) {
            return -1.0;
        }
    }

    /**
     * 20 m（2000 UU）進入 / 22.5 m（2250 UU）解除のヒステリシス付きで可歩行 NavMesh 経路優先状態を評価・更新する。
     * 2C4G サーバー負荷抑制のため、1.0 秒個体キャッシュと 1 Tick あたり最大 1 回の同期 A* ハード上限を強制する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrlPtr - ADH_AIController ポインタ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 始点ワールド座標。
     * @param {{x: number, y: number, z: number}|null} toLoc - 終点ワールド座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {number} 1: 可歩行 NavMesh 優先あり, 0: なし, -2: 今 Tick の A* 予算上限による 1 Tick 繰延。
     */
    function evaluateWalkableNavPriority(worldPtr, entry, ctrlPtr, fromLoc, toLoc, nowTimeSec) {
        if (!fromLoc || !toLoc) {
            return 0;
        }
        // 1) 個体別 1.0 秒キャッシュ（双方の移動が 250 UU 以内なら A* 呼び出し 0 回で再利用）
        if (entry && entry.navCacheValid && entry.navCacheFrom && entry.navCacheTo &&
            Number.isFinite(nowTimeSec) && (nowTimeSec - entry.navCacheAt) >= 0.0 &&
            (nowTimeSec - entry.navCacheAt) <= CONFIG.navCacheTtlSec &&
            distance3D(fromLoc, entry.navCacheFrom) <= CONFIG.navCacheMaxMoveUU &&
            distance3D(toLoc, entry.navCacheTo) <= CONFIG.navCacheMaxMoveUU) {
            entry.navHasCompletePath = !!entry.navCacheCompletePath;
            return entry.navCacheWithin ? 1 : 0;
        }

        var thresholdUU = (entry && entry.navPriorityActive)
            ? CONFIG.navWalkablePriorityReleaseDistUU
            : CONFIG.navWalkablePriorityMaxDistUU;
        var fastRejectUU = thresholdUU + CONFIG.navQueryFastRejectMarginUU;

        // 2) 直線距離による高速除外（予算消費 0）
        var euclid3D = distance3D(fromLoc, toLoc);
        if (!Number.isFinite(euclid3D) || euclid3D > fastRejectUU) {
            if (entry) {
                entry.navPriorityActive = false;
                entry.navHasCompletePath = false;
                entry.navCacheValid = true;
                entry.navCacheWithin = false;
                entry.navCacheCompletePath = false;
                entry.navCacheAt = nowTimeSec;
                entry.navCacheFrom = { x: fromLoc.x, y: fromLoc.y, z: fromLoc.z };
                entry.navCacheTo = { x: toLoc.x, y: toLoc.y, z: toLoc.z };
            }
            return 0;
        }

        // 3) 2C4G 保護: 1 Tick あたり同期 A* 上限（1 回/Tick）到達時は次 Tick へ繰延する
        if (tickDetourBudget.navQueriesLeft <= 0) {
            return -2;
        }
        tickDetourBudget.navQueriesLeft--;

        var pathLen = queryWalkableNavPathLength(
            worldPtr,
            ctrlPtr,
            fromLoc,
            toLoc,
            fastRejectUU
        );
        var hasComplete = (pathLen >= 0.0);
        var within = (hasComplete && pathLen <= thresholdUU);
        if (entry) {
            entry.navPriorityActive = within;
            entry.navHasCompletePath = hasComplete;
            entry.navCacheValid = true;
            entry.navCacheWithin = within;
            entry.navCacheCompletePath = hasComplete;
            entry.navCacheAt = nowTimeSec;
            entry.navCacheFrom = { x: fromLoc.x, y: fromLoc.y, z: fromLoc.z };
            entry.navCacheTo = { x: toLoc.x, y: toLoc.y, z: toLoc.z };
        }
        return within ? 1 : 0;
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
     * 登攀・左右迂回中にバニラ ADH_AIController::Tick の MoveToActor 再発行を一時停止する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     */
    function suspendVanillaChase(entry, ctrl) {
        if (!entry || !ctrl || ctrl.isNull() || isPendingKill(ctrl)) {
            return;
        }
        if (entry.savedChaseTarget === null) {
            entry.savedChaseTarget = ctrl.add(OFFSETS.ADH_AIController_bChaseTargetCharacter).readU8();
        }
        entry.savedCtrl = ctrl;
        ctrl.add(OFFSETS.ADH_AIController_bChaseTargetCharacter).writeU8(0);
        clearActorTimer(ctrl, OFFSETS.ADH_AIController_StuckTimerHandle);
    }

    /**
     * 登攀および左右迂回が両方終了している場合のみ、退避していた bChaseTargetCharacter を復元する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrlHint - 優先参照する AIController ポインタ（省略可）。
     */
    function restoreVanillaChase(entry, ctrlHint) {
        if (!entry || entry.climbPhase !== 0 || entry.detourPhase !== 0) {
            return;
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
    }

    /**
     * 食人鬼の垂直登攀状態を終了し、退避していた追跡フラグと移動パラメータを無条件復元する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrlHint - 優先参照する AIController ポインタ（省略可）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {number} [cooldownOverrideSec] - 閉鎖建物外壁中止時等の延長クールダウン秒（省略時は既定値）。
     */
    function exitCannibalWallClimb(entry, ctrlHint, nowTimeSec, cooldownOverrideSec) {
        if (!entry) {
            return;
        }
        var wasClimbing = (entry.climbPhase !== 0);
        entry.climbPhase = 0;
        entry.climbSegmentIndex = 0;
        entry.climbSegmentGoalZ = 0.0;
        entry.climbVelZCurrent = CONFIG.climbBaseVelZ;
        entry.climbOpenAirSegs = 0;
        entry.climbCheckedAboveTarget = false;
        entry.climbIsElevatedCliff = false;
        entry.climbApproachProbeDist = 0.0;
        entry.climbLastWallDist = 99999.0;
        entry.climbCrestNextFloorAt = 0.0;
        entry.stuckCount = 0;
        if (wasClimbing) {
            var cdSec = (typeof cooldownOverrideSec === 'number' && Number.isFinite(cooldownOverrideSec) && cooldownOverrideSec > 0.0)
                ? cooldownOverrideSec
                : CONFIG.climbCooldownSec;
            entry.climbCooldownUntil = Math.max(entry.climbCooldownUntil, nowTimeSec + cdSec);
            entry.climbProtectedUntil = Math.max(entry.climbProtectedUntil, nowTimeSec + CONFIG.climbStuckGraceSec);
            entry.navPriorityActive = false;
            entry.navCacheValid = false;
        }
        restoreVanillaChase(entry, ctrlHint);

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
                        entry.lastFastLoc = { x: curLoc.x, y: curLoc.y, z: curLoc.z };
                    }
                }
            } catch (eMc) {}
        }
        entry.lastProgressDist = null;
        entry.nextStuckCheckAt = nowTimeSec + CONFIG.stuckCheckIntervalSec;
        entry.nextFastCheckAt = nowTimeSec + CONFIG.detourFastCheckIntervalSec;
    }

    /**
     * 食人鬼の低障害物左右迂回状態を終了し、バニラ追跡フラグと進捗監視を復元する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrlHint - 優先参照する AIController ポインタ（省略可）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {boolean} succeeded - 迂回が有効移動を伴い正常完了した場合は true。
     * @param {boolean} markSideFailed - 進行不能により当該側を直近失敗側として記録する場合は true。
     */
    function exitCannibalLateralDetour(entry, ctrlHint, nowTimeSec, succeeded, markSideFailed) {
        if (!entry) {
            return;
        }
        var wasDetouring = (entry.detourPhase !== 0);
        var finishedSide = entry.detourSide;
        entry.detourPhase = 0;
        entry.detourSide = 0;
        entry.detourWp1 = null;
        entry.detourWp2 = null;
        entry.detourStartLoc = null;
        entry.detourStallLoc = null;
        entry.detourFallStartAt = 0.0;
        entry.wideDetourScan = null;
        if (wasDetouring) {
            if (succeeded) {
                entry.stuckCount = 0;
                entry.detourCooldownUntil = nowTimeSec + CONFIG.detourSuccessCooldownSec;
                entry.climbProtectedUntil = Math.max(entry.climbProtectedUntil, nowTimeSec + CONFIG.detourStuckGraceSec);
            } else {
                entry.detourCooldownUntil = nowTimeSec + CONFIG.detourFailCooldownSec;
                if (markSideFailed && finishedSide !== 0) {
                    entry.detourFailedSide = finishedSide;
                    entry.detourFailedSideUntil = nowTimeSec + CONFIG.detourFailSideMemorySec;
                }
            }
            try {
                var ctrlStop = (ctrlHint && !ctrlHint.isNull() && !isPendingKill(ctrlHint))
                    ? ctrlHint
                    : entry.savedCtrl;
                if (ctrlStop && !ctrlStop.isNull() && !isPendingKill(ctrlStop) &&
                    isA(ctrlStop, getDhAiControllerClass())) {
                    AAIController_StopMovement(ctrlStop);
                }
            } catch (eStop) {}
            try {
                if (entry.pawn && !entry.pawn.isNull() && !isPendingKill(entry.pawn)) {
                    var curLoc = getActorLocation(entry.pawn);
                    if (curLoc) {
                        entry.lastProgressLoc = { x: curLoc.x, y: curLoc.y, z: curLoc.z };
                        entry.lastFastLoc = { x: curLoc.x, y: curLoc.y, z: curLoc.z };
                    }
                }
            } catch (eLoc) {}
            entry.lastProgressDist = null;
            entry.nextStuckCheckAt = nowTimeSec + CONFIG.stuckCheckIntervalSec;
            entry.nextFastCheckAt = nowTimeSec + CONFIG.detourFastCheckIntervalSec;
        }
        restoreVanillaChase(entry, ctrlHint);
    }

    /**
     * 食人鬼に対して実行中の登攀・左右迂回の両制御を安全に解除する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrlHint - 優先参照する AIController ポインタ（省略可）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     */
    function exitAllCannibalOverrides(entry, ctrlHint, nowTimeSec) {
        if (!entry) {
            return;
        }
        entry.wideDetourScan = null;
        if (entry.climbPhase !== 0) {
            exitCannibalWallClimb(entry, ctrlHint, nowTimeSec);
        }
        if (entry.detourPhase !== 0) {
            exitCannibalLateralDetour(entry, ctrlHint, nowTimeSec, false, false);
        }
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
            if (entry && (entry.climbPhase !== 0 || entry.detourPhase !== 0 || entry.wideDetourScan !== null)) {
                exitAllCannibalOverrides(entry, ptr(0), 0.0);
            }
        });
        trackedCannibals.clear();
        trackedMoveComps.clear();
        nextActorDiscoveryAt = 0.0;
        gangwayCache.clear();
        shipCache.valid = false;
        shipCache.warship = ptr(0);
        if (cachedNavQueryNoClimbClass.isNull() || isPendingKill(cachedNavQueryNoClimbClass)) {
            cachedNavQueryNoClimbClass = ptr(0);
            navQueryNoClimbLookupDone = false;
        }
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
        var capMetrics = readActorCapsuleMetrics(
            pawnPtr,
            CONFIG.defaultCapsuleHalfHeightUU,
            CONFIG.defaultCapsuleRadiusUU
        );
        var entry = {
            pawn: pawnPtr,
            key: key,
            moveCompKey: moveCompKey,
            startedOnShip: startedOnShip,
            internalIndex: pawnPtr.add(OFFSETS.UObject_InternalIndex).readS32(),
            nameRaw: pawnPtr.add(OFFSETS.UObject_NamePrivate).readU64(),
            capsuleHalfHeight: capMetrics.halfHeight,
            capsuleHeight: capMetrics.fullHeight,
            capsuleRadius: capMetrics.radius,
            lastProgressLoc: initLoc ? { x: initLoc.x, y: initLoc.y, z: initLoc.z } : null,
            lastFastLoc: initLoc ? { x: initLoc.x, y: initLoc.y, z: initLoc.z } : null,
            lastProgressDist: null,
            lastTargetKey: '',
            navPriorityActive: false,
            navHasCompletePath: false,
            navCacheValid: false,
            navCacheWithin: false,
            navCacheCompletePath: false,
            navCacheAt: 0.0,
            navCacheFrom: null,
            navCacheTo: null,
            nextStuckCheckAt: wt.timeSeconds + CONFIG.stuckCheckIntervalSec,
            nextFastCheckAt: wt.timeSeconds + CONFIG.detourFastCheckIntervalSec,
            nextObstructionProbeAt: 0.0,
            nextVaultAt: 0.0,
            stuckCount: 0,
            climbPhase: 0,
            climbStartAt: 0.0,
            climbStartZ: 0.0,
            climbStartFootZ: 0.0,
            climbSegmentIndex: 0,
            climbSegmentGoalZ: 0.0,
            climbVelZCurrent: CONFIG.climbBaseVelZ,
            climbOpenAirSegs: 0,
            climbCheckedAboveTarget: false,
            climbIsElevatedCliff: false,
            climbApproachProbeDist: 0.0,
            climbLastWallDist: 99999.0,
            climbLastZCheckAt: 0.0,
            climbLastCheckZ: 0.0,
            climbBackoffUntil: 0.0,
            climbNoZCount: 0,
            climbCrestUntil: 0.0,
            climbCrestNextFloorAt: 0.0,
            climbCooldownUntil: 0.0,
            climbProtectedUntil: 0.0,
            climbNextShipTraceAt: 0.0,
            detourPhase: 0,
            detourSide: 0,
            detourStartAt: 0.0,
            detourPhase1Until: 0.0,
            detourPhase2StartAt: 0.0,
            detourUntil: 0.0,
            detourCooldownUntil: 0.0,
            detourNextStallCheckAt: 0.0,
            detourNextShipTraceAt: 0.0,
            detourFallStartAt: 0.0,
            detourStartLoc: null,
            detourStallLoc: null,
            detourWp1: null,
            detourWp2: null,
            detourFwdX: 0.0,
            detourFwdY: 0.0,
            lastDetourSide: 0,
            lastDetourSideUntil: 0.0,
            detourFailedSide: 0,
            detourFailedSideUntil: 0.0,
            wideDetourScan: null,
            wideDetourExhaustedUntil: 0.0,
            savedChaseTarget: null,
            savedCtrl: ptr(0),
            savedBrakingFly: 0.0,
            savedMaxFlySpeed: 600.0,
            summonExpiresAt: -1.0
        };
        trackedCannibals.set(key, entry);
        if (moveCompKey) {
            trackedMoveComps.set(moveCompKey, entry);
        }
    }

    /**
     * 最大生存時間（180 秒＋3〜15 秒揺らぎ）に達した召喚食人鬼の登攀・迂回状態を復元した上で自然死亡（失敗時は強制破棄）させる。
     * @param {Object} entry - 期限切れとなった食人鬼追跡エントリ。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     */
    function expireSummonedCannibal(entry, worldPtr, nowTimeSec) {
        if (!entry) {
            return;
        }
        var pawnPtr = entry.pawn;
        exitAllCannibalOverrides(entry, ptr(0), nowTimeSec);
        cleanupMoveCompTracking(entry);
        trackedCannibals.delete(entry.key);
        if (!pawnPtr || pawnPtr.isNull() || isPendingKill(pawnPtr)) {
            return;
        }
        if ((ADH_Character_IsAlive(pawnPtr) & 1) !== 0) {
            try {
                UGameplayStatics_ApplyDamage(
                    pawnPtr,
                    CONFIG.summonedCannibalLifetimeKillDamage,
                    ptr(0),
                    ptr(0),
                    ptr(0)
                );
            } catch (eDmg) {}
        }
        if (!isPendingKill(pawnPtr) && (ADH_Character_IsAlive(pawnPtr) & 1) !== 0 &&
            worldPtr && !worldPtr.isNull()) {
            try {
                UWorld_DestroyActor(worldPtr, pawnPtr, 0, 1);
            } catch (eDestroy) {}
        }
    }

    /**
     * 死亡または破棄された食人鬼の登攀・迂回状態を復元し、追跡テーブルから即時解除する。
     * @param {NativePointer} pawnPtr - 解除対象のポーンポインタ。
     */
    function untrackCannibal(pawnPtr) {
        if (!pawnPtr || pawnPtr.isNull()) {
            return;
        }
        var key = pawnPtr.toString();
        var entry = trackedCannibals.get(key);
        if (entry) {
            if (entry.climbPhase !== 0 || entry.detourPhase !== 0) {
                exitAllCannibalOverrides(entry, ptr(0), 0.0);
            }
            cleanupMoveCompTracking(entry);
            trackedCannibals.delete(key);
        }
    }

    /**
     * 小障害物・段差突破のため、通常歩行中の食人鬼をモデル全高基準の穏やかな跳躍で目標方向へ飛び越えさせる（軍艦周辺は遮断）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} footDz - 足元基準の高度差（targetFootZ - aiFootZ）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 跳躍を発動した場合は true。
     */
    function triggerCannibalVault(worldPtr, entry, targetPtr, cLoc, tLoc, footDz, nowTimeSec) {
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
        var velZTarget = (footDz > CONFIG.vaultUphillFootDzUU)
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
     * 障害物探査に用いる前方単位ベクトル（XY）を決定する。
     * 完全 NavMesh 経路に沿って曲がっている最中は個体向きを、それ以外は目標方向を採用する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} moveStatus - AAIController::GetMoveStatus 戻り値。
     * @param {boolean} partialPath - 部分経路フラグ。
     * @returns {{ux: number, uy: number, distXY: number}|null} 正規化前方ベクトルと目標水平距離。
     */
    function computeDetourHeading(entry, cLoc, tLoc, moveStatus, partialPath) {
        var dx = tLoc.x - cLoc.x;
        var dy = tLoc.y - cLoc.y;
        var distXY = Math.sqrt(dx * dx + dy * dy);
        if (!Number.isFinite(distXY) || distXY <= 1.0) {
            return null;
        }
        var ux = dx / distXY;
        var uy = dy / distXY;
        if (moveStatus === 3 && !partialPath) {
            var actorFwd = readActorForwardXY(entry.pawn);
            if (actorFwd && (actorFwd.x * ux + actorFwd.y * uy) < 0.60) {
                ux = actorFwd.x;
                uy = actorFwd.y;
            }
        }
        return { ux: ux, uy: uy, distXY: distXY };
    }

    /**
     * 指定側（-1: 左, +1: 右）の横展開レーン・前方抜けを評価する（足元接地レイは候補採択後に遅延実行してレイ消費を節約）。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {number} aiFootZ - 食人鬼の足元 Z 座標（cLoc.z - capsuleHalfHeight）。
     * @param {number} ux - 探査前方単位ベクトル X。
     * @param {number} uy - 探査前方単位ベクトル Y。
     * @param {number} distXY - 目標までの水平距離（UU）。
     * @param {number} sideSign - 探査側符号（-1: 左, +1: 右）。
     * @param {number} sideOffset - 目標横オフセット距離（UU）。
     * @param {number} startSideDist - 既検証済みの内側横距離（初回 0.0、Ring 2 拡張時は Ring 1 距離）。
     * @param {number|null} fwdObsDist - 前方障害物までの距離（エッジ引っ掛かり時は null）。
     * @param {number} fwdNormX - 前方障害物法線 X。
     * @param {number} fwdNormY - 前方障害物法線 Y。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {function(number, number, number, number, number, number, boolean): Object|null} runRay - 予算管理付きレイ実行関数。
     * @returns {Object} 評価結果（valid / latOpen / hitShip / side / sideX / sideY / effSide / score / failedRecently）。
     */
    function evaluateLateralSide(
        entry, cLoc, aiFootZ, ux, uy, distXY,
        sideSign, sideOffset, startSideDist,
        fwdObsDist, fwdNormX, fwdNormY, nowTimeSec, runRay
    ) {
        var latX = -uy * sideSign;
        var latY = ux * sideSign;
        var fullH = entry.capsuleHeight;
        var zProbe = aiFootZ + fullH * CONFIG.detourProbeBodyRatio;

        var latStartX = cLoc.x + latX * startSideDist;
        var latStartY = cLoc.y + latY * startSideDist;
        var latEndX = cLoc.x + latX * sideOffset;
        var latEndY = cLoc.y + latY * sideOffset;

        if (isPointInShipOBB({ x: latEndX, y: latEndY, z: cLoc.z }, 60.0, 20.0)) {
            return { valid: false, latOpen: false, hitShip: true };
        }

        var latRay = runRay(latStartX, latStartY, zProbe, latEndX, latEndY, zProbe, true);
        if (!latRay) {
            return { valid: false, latOpen: false, hitShip: false };
        }
        if (latRay.isShip || latRay.startPenetrating) {
            return { valid: false, latOpen: false, hitShip: latRay.isShip };
        }

        var effSide = sideOffset;
        var fwdZ = zProbe;
        var latOpen = (!latRay.hit || latRay.isPawn);
        if (latRay.hit && !latRay.isPawn) {
            if (latRay.normZ >= WALKABLE_SLOPE_COS_78) {
                // 歩行可能な上り斜面への接触は壁ではなく通過可能な傾斜路として扱い、一段上から前方を検証する
                latOpen = true;
                var totalSlopeClear = startSideDist + latRay.dist;
                effSide = Math.min(sideOffset, Math.max(totalSlopeClear + 45.0, CONFIG.detourMinSideClearUU + 10.0));
                fwdZ = zProbe + fullH * 0.55;
            } else {
                var totalLatClear = startSideDist + latRay.dist;
                var sideMargin = entry.capsuleRadius + 14.0;
                if (totalLatClear < CONFIG.detourMinSideClearUU + sideMargin * 0.5) {
                    return { valid: false, latOpen: false, hitShip: false };
                }
                effSide = totalLatClear - sideMargin;
                if (effSide < CONFIG.detourMinSideClearUU) {
                    return { valid: false, latOpen: false, hitShip: false };
                }
                if (startSideDist > 0.0 && effSide <= startSideDist + 30.0) {
                    return { valid: false, latOpen: false, hitShip: false };
                }
            }
        }

        var sideX = cLoc.x + latX * effSide;
        var sideY = cLoc.y + latY * effSide;
        if (isPointInShipOBB({ x: sideX, y: sideY, z: cLoc.z }, 55.0, 20.0)) {
            return { valid: false, latOpen: false, hitShip: true };
        }

        // 横展開位置から前方へ障害物を抜けられるか検証（上り可歩行斜面は通過可能とみなす）
        var fwdLen = Math.min(CONFIG.detourForwardClearDistUU, Math.max(185.0, distXY - 60.0));
        var passX = sideX + ux * fwdLen;
        var passY = sideY + uy * fwdLen;
        if (isPointInShipOBB({ x: passX, y: passY, z: cLoc.z }, 55.0, 20.0)) {
            return { valid: false, latOpen: latOpen, hitShip: true };
        }

        var fwdRay = runRay(sideX, sideY, fwdZ, passX, passY, fwdZ, true);
        if (!fwdRay) {
            return { valid: false, latOpen: latOpen, hitShip: false };
        }
        if (fwdRay.isShip) {
            return { valid: false, latOpen: latOpen, hitShip: true };
        }
        if (fwdRay.startPenetrating) {
            return { valid: false, latOpen: latOpen, hitShip: false };
        }

        var fwdClear = fwdLen;
        if (fwdRay.hit && !fwdRay.isPawn) {
            var walkableSlopeAhead = (fwdRay.normZ >= WALKABLE_SLOPE_COS_78);
            if (walkableSlopeAhead && fwdRay.dist >= 75.0) {
                fwdClear = Math.max(fwdRay.dist, 220.0);
            } else if (fwdObsDist !== null) {
                if (fwdRay.dist < fwdObsDist + CONFIG.detourForwardGainMinUU) {
                    return { valid: false, latOpen: latOpen, hitShip: false, effSide: effSide };
                }
                fwdClear = fwdRay.dist;
            } else {
                if (fwdRay.dist < 145.0) {
                    return { valid: false, latOpen: latOpen, hitShip: false, effSide: effSide };
                }
                fwdClear = fwdRay.dist;
            }
        }

        var score = fwdClear + (fwdRay.hit && !fwdRay.isPawn ? 0.0 : 80.0) + effSide * 0.35;
        if (fwdObsDist !== null) {
            score += (fwdNormX * latX + fwdNormY * latY) * 90.0;
        }
        if (nowTimeSec < entry.lastDetourSideUntil && sideSign === entry.lastDetourSide) {
            score += CONFIG.detourSideHysteresisBonus;
        }
        var failedRecently = (nowTimeSec < entry.detourFailedSideUntil && sideSign === entry.detourFailedSide);
        if (failedRecently) {
            score -= CONFIG.detourFailSidePenalty;
        }

        return {
            valid: true,
            latOpen: latOpen,
            hitShip: false,
            side: sideSign,
            sideX: sideX,
            sideY: sideY,
            effSide: effSide,
            score: score,
            failedRecently: failedRecently
        };
    }

    /**
     * 横展開・前方抜けに合格した候補点の足元接地可歩行性を下方レイ 1 本で検証し、正確なカプセル中心 Z（groundZ + capsuleHalfHeight）の迂回計画を構築する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {Object} cand - evaluateLateralSide の合格候補。
     * @param {number} aiFootZ - 食人鬼の足元 Z 座標。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} distXY - 目標までの水平距離（UU）。
     * @param {number|null} fwdObsDist - 前方障害物までの距離。
     * @param {function(number, number, number, number, number, number, boolean): Object|null} runRay - 予算管理付きレイ実行関数。
     * @returns {{side: number, wp1: Object, wp2: Object, fwdX: number, fwdY: number, isWide: boolean, wideDist: number}|null} 迂回計画。
     */
    function verifyLateralGroundAndBuildPlan(
        entry, cand, aiFootZ, ux, uy, distXY, fwdObsDist, runRay
    ) {
        if (!cand || !cand.valid || cand.failedRecently) {
            return null;
        }
        var fullH = entry.capsuleHeight;
        var gStartZ = aiFootZ + Math.max(90.0, fullH * 1.35);
        var gEndZ = aiFootZ - Math.max(180.0, fullH * 2.2);
        var groundRay = runRay(cand.sideX, cand.sideY, gStartZ, cand.sideX, cand.sideY, gEndZ, true);
        if (!groundRay || !groundRay.hit || groundRay.startPenetrating || groundRay.isShip || groundRay.isPawn) {
            return null;
        }
        if (groundRay.normZ < WALKABLE_SLOPE_COS_78) {
            return null;
        }
        var groundHitZ = gStartZ - groundRay.dist;
        var dzGround = groundHitZ - aiFootZ;
        if (!Number.isFinite(groundHitZ) || dzGround < -(fullH * 2.0) || dzGround > (fullH * 0.95)) {
            return null;
        }

        // 正確な食人鬼カプセル中心 Z（足元地面 + capsuleHalfHeight = +44 UU）を設定
        var wpZ = groundHitZ + entry.capsuleHalfHeight;
        var fwdLead = (fwdObsDist !== null && fwdObsDist > 110.0) ? 35.0 : 0.0;
        var wp1 = { x: cand.sideX + ux * fwdLead, y: cand.sideY + uy * fwdLead, z: wpZ };
        var advanceDist = Math.min(CONFIG.detourAdvanceDistUU, Math.max(120.0, distXY - 110.0));
        var wp2 = { x: wp1.x + ux * advanceDist, y: wp1.y + uy * advanceDist, z: wpZ };
        if (isPointInShipOBB(wp1, 55.0, 20.0) || isPointInShipOBB(wp2, 55.0, 20.0)) {
            return null;
        }
        return {
            side: cand.side,
            wp1: wp1,
            wp2: wp2,
            fwdX: ux,
            fwdY: uy,
            isWide: false,
            wideDist: cand.effSide
        };
    }

    /**
     * 前方障害物の高さと左右クリアランスを 2C4G 予算（12 レイ/Tick）内で探査し、最大 20 m（2000 UU）までの左右迂回計画を生成する。
     * Ring 1（135 UU）・Ring 2（275 UU）で抜けない広幅障害物は地形追従型の広幅走査（600..2000 UU）へ引き継ぐ。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} footDz - 足元基準の高度差（targetFootZ - aiFootZ）。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} distXY - 目標までの水平距離（UU）。
     * @param {boolean} requireForwardHit - 前方障害物ヒットを必須とする場合は true（軽量減速トリガ用）。
     * @param {boolean} requireLowObstacleOnly - 低障害物（上部レイ開放）のみ許可する場合は true（高崖目標時用）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {{status: string, plan: Object|null}} status は 'plan' / 'scanning' / 'deferred' / 'none'。
     */
    function probeLateralDetour(
        worldPtr, entry, targetPtr, cLoc, tLoc, footDz,
        ux, uy, distXY, requireForwardHit, requireLowObstacleOnly, nowTimeSec
    ) {
        if (!worldPtr || worldPtr.isNull() || !cLoc || !tLoc) {
            return { status: 'none', plan: null };
        }
        if (tickDetourBudget.probesLeft <= 0 || tickDetourBudget.tracesLeft < CONFIG.minDetourTracesForProbe) {
            return { status: 'deferred', plan: null };
        }
        if (isTargetOnShip(targetPtr, tLoc) || isAiOnShip(entry.pawn, cLoc) || isPointInShipOBB(cLoc, 55.0, 20.0)) {
            return { status: 'none', plan: null };
        }

        tickDetourBudget.probesLeft--;
        var probeTracesUsed = 0;
        var budgetExhausted = false;

        /**
         * 1 プローブ・1 Tick の双方のレイ上限を守りつつ単一レイ（必要時は味方ポーンを 1 回透過再試行）を実行する。
         * @param {number} sx - 始点 X。
         * @param {number} sy - 始点 Y。
         * @param {number} sz - 始点 Z。
         * @param {number} ex - 終点 X。
         * @param {number} ey - 終点 Y。
         * @param {number} ez - 終点 Z。
         * @param {boolean} allowPawnRetry - 他ポーンにヒットした際に除外して 1 回再試行するか。
         * @returns {Object|null} レイ結果（予算超過時は null）。
         */
        function runRay(sx, sy, sz, ex, ey, ez, allowPawnRetry) {
            if (probeTracesUsed >= CONFIG.maxDetourTracesPerProbe || tickDetourBudget.tracesLeft <= 0) {
                budgetExhausted = true;
                return null;
            }
            probeTracesUsed++;
            tickDetourBudget.tracesLeft--;
            var res = traceSinglePawnRay(worldPtr, entry.pawn, targetPtr, sx, sy, sz, ex, ey, ez);
            if (allowPawnRetry && res.hit && res.isPawn && !res.hitActor.isNull() &&
                (probeTracesUsed + 1) < CONFIG.maxDetourTracesPerProbe && tickDetourBudget.tracesLeft > 1) {
                probeTracesUsed++;
                tickDetourBudget.tracesLeft--;
                res = traceSinglePawnRay(worldPtr, entry.pawn, targetPtr, sx, sy, sz, ex, ey, ez, res.hitActor);
            }
            return res;
        }

        var aiFootZ = cLoc.z - entry.capsuleHalfHeight;
        var fullH = entry.capsuleHeight;
        var fwdLen = requireForwardHit ? CONFIG.detourFastForwardProbeDistUU : CONFIG.detourForwardProbeDistUU;
        var fwdLowZ = aiFootZ + fullH * CONFIG.detourForwardLowRatio;
        var fwdLow = runRay(cLoc.x, cLoc.y, fwdLowZ, cLoc.x + ux * fwdLen, cLoc.y + uy * fwdLen, fwdLowZ, true);
        if (!fwdLow) {
            return { status: budgetExhausted ? 'deferred' : 'none', plan: null };
        }
        if (fwdLow.isShip) {
            return { status: 'none', plan: null };
        }

        var fwdHit = null;
        if (fwdLow.hit && !fwdLow.isPawn && fwdLow.normZ < WALKABLE_SLOPE_COS_78) {
            fwdHit = fwdLow;
        } else {
            // 低部レイが外れた・緩斜面だった場合は胴〜頭高さ（0.75H）で障害物本体を確認
            var fwdMidZ = aiFootZ + fullH * CONFIG.detourForwardMidRatio;
            var fwdMid = runRay(cLoc.x, cLoc.y, fwdMidZ, cLoc.x + ux * fwdLen, cLoc.y + uy * fwdLen, fwdMidZ, true);
            if (!fwdMid) {
                return { status: budgetExhausted ? 'deferred' : 'none', plan: null };
            }
            if (fwdMid.isShip) {
                return { status: 'none', plan: null };
            }
            if (fwdMid.hit && !fwdMid.isPawn && fwdMid.normZ < WALKABLE_SLOPE_COS_78) {
                fwdHit = fwdMid;
            } else if (!requireForwardHit && fwdLow.hit && !fwdLow.isPawn) {
                fwdHit = fwdLow;
            }
        }

        if (requireForwardHit && !fwdHit) {
            return { status: 'none', plan: null };
        }

        var isLowObstacle = false;
        var fwdObsDist = null;
        var fwdNormX = 0.0;
        var fwdNormY = 0.0;
        if (fwdHit) {
            fwdObsDist = fwdHit.dist;
            fwdNormX = fwdHit.normX;
            fwdNormY = fwdHit.normY;
            var fwdHighZ = aiFootZ + fullH * CONFIG.detourForwardHighRatio;
            var fwdHighLen = Math.max(fwdLen + 110.0, fwdObsDist + CONFIG.detourHighClearGapUU + 30.0);
            var fwdHigh = runRay(cLoc.x, cLoc.y, fwdHighZ, cLoc.x + ux * fwdHighLen, cLoc.y + uy * fwdHighLen, fwdHighZ, false);
            if (!fwdHigh) {
                return { status: budgetExhausted ? 'deferred' : 'none', plan: null };
            }
            if (fwdHigh.isShip) {
                return { status: 'none', plan: null };
            }
            isLowObstacle = (!fwdHigh.hit || fwdHigh.isPawn ||
                fwdHigh.dist > fwdHit.dist + CONFIG.detourHighClearGapUU ||
                fwdHigh.normZ >= WALKABLE_SLOPE_COS_78);
        } else if (footDz >= CONFIG.elevatedFootDzUU) {
            return { status: 'none', plan: null };
        }

        // 高所ターゲット（足元差 >= 220 UU）かつ高い氷壁は左右迂回せず垂直登攀へ委譲する
        if ((footDz >= CONFIG.detourMaxTallCliffFootDzUU && !isLowObstacle) ||
            (requireLowObstacleOnly && !isLowObstacle)) {
            return { status: 'none', plan: null };
        }

        // Ring 1（135 UU）: 左右対称に横・前方抜けを評価し、上位候補から足元接地レイを遅延検証
        var candL = evaluateLateralSide(
            entry, cLoc, aiFootZ, ux, uy, distXY,
            -1, CONFIG.detourSideOffsetInnerUU, 0.0,
            fwdObsDist, fwdNormX, fwdNormY, nowTimeSec, runRay
        );
        var candR = evaluateLateralSide(
            entry, cLoc, aiFootZ, ux, uy, distXY,
            1, CONFIG.detourSideOffsetInnerUU, 0.0,
            fwdObsDist, fwdNormX, fwdNormY, nowTimeSec, runRay
        );
        if (budgetExhausted) {
            return { status: 'deferred', plan: null };
        }

        var firstCand = null;
        var secondCand = null;
        var validL = !!(candL && candL.valid && !candL.failedRecently);
        var validR = !!(candR && candR.valid && !candR.failedRecently);
        if (validL && validR) {
            if (Math.abs(candR.score - candL.score) < 10.0) {
                firstCand = ((entry.internalIndex & 1) !== 0) ? candR : candL;
                secondCand = (firstCand === candR) ? candL : candR;
            } else if (candR.score > candL.score) {
                firstCand = candR;
                secondCand = candL;
            } else {
                firstCand = candL;
                secondCand = candR;
            }
        } else if (validL) {
            firstCand = candL;
        } else if (validR) {
            firstCand = candR;
        }

        if (firstCand) {
            var plan1 = verifyLateralGroundAndBuildPlan(
                entry, firstCand, aiFootZ, ux, uy, distXY, fwdObsDist, runRay
            );
            if (plan1) {
                return { status: 'plan', plan: plan1 };
            }
            if (budgetExhausted) {
                return { status: 'deferred', plan: null };
            }
        }
        if (secondCand) {
            var plan2 = verifyLateralGroundAndBuildPlan(
                entry, secondCand, aiFootZ, ux, uy, distXY, fwdObsDist, runRay
            );
            if (plan2) {
                return { status: 'plan', plan: plan2 };
            }
            if (budgetExhausted) {
                return { status: 'deferred', plan: null };
            }
        }

        // 優先側順を決定（前回成功側 -> 障害物法線側 -> 個体決定論分散）
        var firstSide = 0;
        if (nowTimeSec < entry.lastDetourSideUntil && entry.lastDetourSide !== 0) {
            firstSide = entry.lastDetourSide;
        } else if (fwdObsDist !== null) {
            var rightDot = fwdNormX * (-uy) + fwdNormY * ux;
            if (Math.abs(rightDot) >= 0.08) {
                firstSide = (rightDot > 0.0) ? 1 : -1;
            } else {
                firstSide = ((entry.internalIndex & 1) !== 0) ? 1 : -1;
            }
        } else {
            firstSide = ((entry.internalIndex & 1) !== 0) ? 1 : -1;
        }

        // Ring 2（275 UU）: 残り予算内で優先開放側を即座に拡張検証
        var wideOpenSides = [];
        var sideOrder = [firstSide, -firstSide];
        for (var si = 0; si < 2; si++) {
            var s = sideOrder[si];
            var innerCand = (s < 0) ? candL : candR;
            if (!innerCand || !innerCand.latOpen || innerCand.hitShip) {
                continue;
            }
            if (nowTimeSec < entry.detourFailedSideUntil && s === entry.detourFailedSide) {
                continue;
            }
            if (tickDetourBudget.tracesLeft < CONFIG.minDetourTracesForWideStep ||
                (probeTracesUsed + CONFIG.minDetourTracesForWideStep) > CONFIG.maxDetourTracesPerProbe) {
                // 残り予算不足時は Ring 1 開放端から広幅走査（600..2000 UU）へ引き継ぐ
                wideOpenSides.push({ side: s, startDist: CONFIG.detourSideOffsetInnerUU });
                continue;
            }
            var outerCand = evaluateLateralSide(
                entry, cLoc, aiFootZ, ux, uy, distXY,
                s, CONFIG.detourSideOffsetOuterUU, CONFIG.detourSideOffsetInnerUU,
                fwdObsDist, fwdNormX, fwdNormY, nowTimeSec, runRay
            );
            if (budgetExhausted) {
                return { status: 'deferred', plan: null };
            }
            if (outerCand && outerCand.valid && !outerCand.failedRecently) {
                var outerPlan = verifyLateralGroundAndBuildPlan(
                    entry, outerCand, aiFootZ, ux, uy, distXY, fwdObsDist, runRay
                );
                if (outerPlan) {
                    return { status: 'plan', plan: outerPlan };
                }
                if (budgetExhausted) {
                    return { status: 'deferred', plan: null };
                }
            }
            if (outerCand && outerCand.latOpen && !outerCand.hitShip) {
                wideOpenSides.push({ side: s, startDist: CONFIG.detourSideOffsetOuterUU });
            }
        }

        // 広幅障害物（Ring 1/2 まで横開放かつ前方閉塞）: 平地障害物（footDz < elevatedFootDzUU）のみ最大 20 m 段階走査へ引き継ぐ
        // 高所ターゲット（氷壁・高崖）では崖沿いに 20 m 横走査させず垂直登攀へ即座に委譲する
        if (wideOpenSides.length > 0 && nowTimeSec >= entry.wideDetourExhaustedUntil &&
            footDz < CONFIG.elevatedFootDzUU) {
            entry.wideDetourScan = {
                sides: wideOpenSides,
                sideIdx: 0,
                ringIdx: 0,
                prevDist: wideOpenSides[0].startDist,
                prevGroundZ: aiFootZ,
                startLoc: { x: cLoc.x, y: cLoc.y, z: cLoc.z },
                startFootZ: aiFootZ,
                ux: ux,
                uy: uy,
                distXY: distXY,
                fwdObsDist: fwdObsDist,
                expiresAt: nowTimeSec + CONFIG.detourWideScanMaxAgeSec
            };
            return { status: 'scanning', plan: null };
        }

        return { status: budgetExhausted ? 'deferred' : 'none', plan: null };
    }

    /**
     * 広幅障害物（3 m〜20 m = 2000 UU）に対する地形追従型の段階左右走査を 2C4G 予算内で継続する。
     * 各リング（600 / 1200 / 2000 UU）につき最大 3 レイ（接地＋傾斜追従コード＋前方抜け）のみで検証する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 走査継続中または迂回開始済みの場合は true、走査完了（20 m 以内迂回路なし）の場合は false。
     */
    function tickWideDetourScan(worldPtr, entry, ctrl, targetPtr, cLoc, tLoc, nowTimeSec) {
        var scan = entry.wideDetourScan;
        if (!scan) {
            return false;
        }
        if (nowTimeSec >= scan.expiresAt ||
            !cLoc || !tLoc ||
            distance3D(cLoc, scan.startLoc) > CONFIG.detourWideScanMaxMoveUU ||
            isTargetOnShip(targetPtr, tLoc) ||
            isAiOnShip(entry.pawn, cLoc) ||
            isPointInShipOBB(cLoc, 55.0, 20.0)) {
            entry.wideDetourScan = null;
            return false;
        }

        /**
         * 広幅走査を次の開放側へ進める。
         */
        function advanceWideSide() {
            scan.sideIdx++;
            scan.ringIdx = 0;
            if (scan.sideIdx < scan.sides.length) {
                scan.prevDist = scan.sides[scan.sideIdx].startDist;
            }
            scan.prevGroundZ = scan.startFootZ;
        }

        var fullH = entry.capsuleHeight;
        var bodyH = fullH * CONFIG.detourProbeBodyRatio;
        var fwdLen = Math.min(CONFIG.detourWideForwardClearDistUU, Math.max(185.0, scan.distXY - 60.0));
        var fwdNeed = (scan.fwdObsDist !== null)
            ? Math.min(fwdLen, scan.fwdObsDist + CONFIG.detourForwardGainMinUU)
            : Math.min(fwdLen, 165.0);

        while (scan.sideIdx < scan.sides.length && tickDetourBudget.tracesLeft >= CONFIG.minDetourTracesForWideStep) {
            var side = scan.sides[scan.sideIdx].side;
            var ringDist = WIDE_DETOUR_RINGS_UU[scan.ringIdx];
            if (ringDist > CONFIG.detourMaxCalcDistUU) {
                advanceWideSide();
                continue;
            }

            var latX = -scan.uy * side;
            var latY = scan.ux * side;
            var prevX = scan.startLoc.x + latX * scan.prevDist;
            var prevY = scan.startLoc.y + latY * scan.prevDist;
            var candX = scan.startLoc.x + latX * ringDist;
            var candY = scan.startLoc.y + latY * ringDist;

            if (isPointInShipOBB({ x: candX, y: candY, z: scan.prevGroundZ + entry.capsuleHalfHeight }, 60.0, 20.0)) {
                advanceWideSide();
                continue;
            }

            var stepDelta = Math.max(100.0, ringDist - scan.prevDist);
            var zSpanUp = Math.min(600.0, 120.0 + stepDelta * 0.55);
            var zSpanDown = Math.min(600.0, 180.0 + stepDelta * 0.55);
            var gStartZ = scan.prevGroundZ + zSpanUp;
            var gEndZ = scan.prevGroundZ - zSpanDown;

            // 1) 候補点の地形高度・可歩行性・軍艦除外を下方レイ 1 本で確認
            tickDetourBudget.tracesLeft--;
            var gRay = traceSinglePawnRay(worldPtr, entry.pawn, targetPtr, candX, candY, gStartZ, candX, candY, gEndZ);
            if (!gRay.hit || gRay.startPenetrating || gRay.isShip || gRay.isPawn || gRay.normZ < WALKABLE_SLOPE_COS_78) {
                advanceWideSide();
                continue;
            }
            var candGroundZ = gStartZ - gRay.dist;

            // 2) 前回リングから候補点への傾斜追従コードレイで側方通路の開通を確認
            tickDetourBudget.tracesLeft--;
            var chordRay = traceSinglePawnRay(
                worldPtr, entry.pawn, targetPtr,
                prevX, prevY, scan.prevGroundZ + bodyH,
                candX, candY, candGroundZ + bodyH
            );
            if (chordRay.isShip || chordRay.startPenetrating ||
                (chordRay.hit && !chordRay.isPawn && chordRay.normZ < WALKABLE_SLOPE_COS_78)) {
                advanceWideSide();
                continue;
            }

            // 3) 候補点から前方へ障害物の切れ目（または可歩行斜面）を確認
            var fwdZ = candGroundZ + bodyH;
            var passX = candX + scan.ux * fwdLen;
            var passY = candY + scan.uy * fwdLen;
            if (isPointInShipOBB({ x: passX, y: passY, z: fwdZ }, 55.0, 20.0)) {
                advanceWideSide();
                continue;
            }
            tickDetourBudget.tracesLeft--;
            var fwdRay = traceSinglePawnRay(worldPtr, entry.pawn, targetPtr, candX, candY, fwdZ, passX, passY, fwdZ);
            if (fwdRay.isShip) {
                advanceWideSide();
                continue;
            }

            var fwdOpened = (!fwdRay.hit || fwdRay.isPawn ||
                (fwdRay.normZ >= WALKABLE_SLOPE_COS_78 && fwdRay.dist >= 85.0) ||
                fwdRay.dist >= fwdNeed);
            if (fwdOpened) {
                var wpZ = candGroundZ + entry.capsuleHalfHeight;
                var wp1 = { x: candX, y: candY, z: wpZ };
                var advDist = Math.min(CONFIG.detourAdvanceDistUU, Math.max(120.0, scan.distXY - 110.0));
                var wp2 = { x: wp1.x + scan.ux * advDist, y: wp1.y + scan.uy * advDist, z: wpZ };
                entry.wideDetourScan = null;
                if (!isPointInShipOBB(wp1, 55.0, 20.0) && !isPointInShipOBB(wp2, 55.0, 20.0)) {
                    var widePlan = {
                        side: side,
                        wp1: wp1,
                        wp2: wp2,
                        fwdX: scan.ux,
                        fwdY: scan.uy,
                        isWide: true,
                        wideDist: ringDist
                    };
                    if (enterCannibalLateralDetour(entry, ctrl, cLoc, widePlan, nowTimeSec)) {
                        return true;
                    }
                }
                return false;
            }

            // まだ前方壁が続くが横通路は開いているため、次の広幅リング（最大 2000 UU = 20 m）へ進む
            scan.prevDist = ringDist;
            scan.prevGroundZ = candGroundZ;
            scan.ringIdx++;
            if (scan.ringIdx >= WIDE_DETOUR_RINGS_UU.length) {
                advanceWideSide();
            }
        }

        if (scan.sideIdx >= scan.sides.length) {
            entry.wideDetourScan = null;
            entry.wideDetourExhaustedUntil = nowTimeSec + CONFIG.detourWideExhaustedCooldownSec;
            return false;
        }
        return true;
    }

    /**
     * 迂回ウェイポイントへ地上移動を発行する（近距離は直接ステアリング、広幅 20 m 迂回は NavMesh 併用＋直接フォールバック）。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {{x: number, y: number, z: number}|null} destLoc - 移動先ワールド座標。
     * @param {boolean} [usePathfinding] - 広幅迂回で NavMesh 経路探索を優先する場合は true。
     * @returns {number} EPathFollowingRequestResult（0: 失敗, 1: 到達済, 2: 要求受理）。
     */
    function issueDetourMoveTo(ctrl, destLoc, usePathfinding) {
        if (!ctrl || ctrl.isNull() || isPendingKill(ctrl) || !destLoc ||
            !Number.isFinite(destLoc.x) || !Number.isFinite(destLoc.y) || !Number.isFinite(destLoc.z)) {
            return 0;
        }
        try {
            detourDestBuf.writeFloat(destLoc.x);
            detourDestBuf.add(4).writeFloat(destLoc.y);
            detourDestBuf.add(8).writeFloat(destLoc.z);
            if (usePathfinding) {
                var navRes = AAIController_MoveToLocation(
                    ctrl,
                    detourDestBuf,
                    CONFIG.detourAcceptRadiusUU,
                    0, // 重なり停止無効（bStopOnOverlap = false）
                    1, // 経路探索有効（6〜20 m 広幅迂回時は地形起伏を NavMesh で滑らかに追従）
                    1, // 目的地の NavMesh 投影有効（bProjectDestinationToNavigation = true）
                    0, // 横歩き無効（bCanStrafe = false）
                    ptr(0),
                    1  // 部分経路許容（bAllowPartialPath = true）
                );
                if (navRes !== 0) {
                    return navRes;
                }
            }
            return AAIController_MoveToLocation(
                ctrl,
                detourDestBuf,
                CONFIG.detourAcceptRadiusUU,
                0, // 重なり停止無効（bStopOnOverlap = false）
                0, // 経路探索無効（小岩・NavMesh ギャップ上を直接地上ステアリング）
                0, // 目的地の NavMesh 投影無効（bProjectDestinationToNavigation = false）
                0, // 横歩き無効（bCanStrafe = false）
                ptr(0),
                1  // 部分経路許容（bAllowPartialPath = true）
            );
        } catch (e) {
            return 0;
        }
    }

    /**
     * 20 m 以内の完全な可歩行 NavMesh 経路が存在するにも関わらずバニラ ADH_AIController::Tick の直進（bUsePathfinding=0）で
     * 壁面に引っ掛かっている個体へ、NavMesh 経路探索有効（bUsePathfinding=1）の正規移動を再発行する。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {{x: number, y: number, z: number}|null} destLoc - ターゲット座標。
     * @returns {number} EPathFollowingRequestResult（0: 失敗, 1: 到達済, 2: 要求受理）。
     */
    function issueWalkableNavMoveTo(ctrl, destLoc) {
        if (!ctrl || ctrl.isNull() || isPendingKill(ctrl) || !destLoc ||
            !Number.isFinite(destLoc.x) || !Number.isFinite(destLoc.y) || !Number.isFinite(destLoc.z)) {
            return 0;
        }
        try {
            detourDestBuf.writeFloat(destLoc.x);
            detourDestBuf.add(4).writeFloat(destLoc.y);
            detourDestBuf.add(8).writeFloat(destLoc.z);
            return AAIController_MoveToLocation(
                ctrl,
                detourDestBuf,
                CONFIG.detourAcceptRadiusUU,
                0, // 重なり停止無効（bStopOnOverlap = false）
                1, // 経路探索有効（塔の出入口・螺旋階段・可歩行坂道を確実に追従）
                1, // 目的地の NavMesh 投影有効（bProjectDestinationToNavigation = true）
                0, // 横歩き無効（bCanStrafe = false）
                getNoClimbNavFilterClass(),
                1  // 部分経路許容（bAllowPartialPath = true）
            );
        } catch (e) {
            return 0;
        }
    }

    /**
     * 食人鬼を左右迂回ステートマシン（Phase 1: 横展開 -> Phase 2: 回り込み前進）へ移行する。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{side: number, wp1: Object, wp2: Object, fwdX: number, fwdY: number, isWide: boolean, wideDist: number}} plan - 探査済み迂回計画。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 迂回開始に成功した場合は true。
     */
    function enterCannibalLateralDetour(entry, ctrl, cLoc, plan, nowTimeSec) {
        if (!entry || !plan || !cLoc || entry.climbPhase !== 0) {
            return false;
        }
        var moveComp = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp)) {
            return false;
        }
        // MOVE_Walking(1) 中のみ地上左右迂回を開始する
        if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() !== 1) {
            return false;
        }
        var mcKey = moveComp.toString();
        if (mcKey !== entry.moveCompKey) {
            cleanupMoveCompTracking(entry);
            entry.moveCompKey = mcKey;
            trackedMoveComps.set(mcKey, entry);
        }

        suspendVanillaChase(entry, ctrl);
        entry.pawn.add(OFFSETS.ADH_AnimalCharacter_StuckTimer).writeFloat(0.0);

        var isWide = !!plan.isWide;
        var r1 = issueDetourMoveTo(ctrl, plan.wp1, isWide);
        var startPhase = 1;
        if (r1 === 0) {
            restoreVanillaChase(entry, ctrl);
            return false;
        }
        if (r1 === 1) {
            // 既に Phase 1 到達済みの場合はそのまま Phase 2 へ直行
            var r2 = issueDetourMoveTo(ctrl, plan.wp2, false);
            if (r2 !== 2) {
                restoreVanillaChase(entry, ctrl);
                return false;
            }
            startPhase = 2;
        }

        var wideDist = (typeof plan.wideDist === 'number' && Number.isFinite(plan.wideDist)) ? plan.wideDist : 0.0;
        var p1Dur = isWide
            ? Math.min(CONFIG.detourWidePhase1MaxCapSec, Math.max(1.5, wideDist / CONFIG.detourWideSpeedEstUU + 0.8))
            : CONFIG.detourPhase1MaxSec;
        var totalTtl = isWide
            ? (p1Dur + CONFIG.detourWideExtraTtlSec)
            : CONFIG.detourTotalTtlSec;

        entry.detourPhase = startPhase;
        entry.detourSide = plan.side;
        entry.detourStartAt = nowTimeSec;
        entry.detourPhase1Until = nowTimeSec + p1Dur;
        entry.detourPhase2StartAt = (startPhase === 2) ? nowTimeSec : 0.0;
        entry.detourUntil = nowTimeSec + totalTtl;
        entry.detourNextStallCheckAt = nowTimeSec + CONFIG.detourStallCheckSec;
        entry.detourNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
        entry.detourFallStartAt = 0.0;
        entry.detourStartLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
        entry.detourStallLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
        entry.detourWp1 = plan.wp1;
        entry.detourWp2 = plan.wp2;
        entry.detourFwdX = plan.fwdX;
        entry.detourFwdY = plan.fwdY;
        entry.lastDetourSide = plan.side;
        entry.lastDetourSideUntil = nowTimeSec + CONFIG.detourSideMemorySec;
        entry.wideDetourScan = null;
        return true;
    }

    /**
     * 左右迂回中の食人鬼を毎フレーム更新し、横展開・回り込み前進・途中スタック中断・軍艦ガードを実行する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 迂回継続中は true、終了した場合は false。
     */
    function tickCannibalLateralDetour(worldPtr, entry, ctrl, targetPtr, cLoc, tLoc, nowTimeSec) {
        var moveComp = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp) || !cLoc || !tLoc) {
            exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, false);
            return false;
        }
        // 軍艦接近・目標乗船時は即座に迂回を中断する（3 層登船防止ガード）
        if (isTargetOnShip(targetPtr, tLoc) || isPointInShipOBB(cLoc, 45.0, 15.0)) {
            exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, true);
            return false;
        }

        var dist3D = distance3D(cLoc, tLoc);
        if (dist3D <= CONFIG.meleeExemptDistUU) {
            exitCannibalLateralDetour(entry, ctrl, nowTimeSec, true, false);
            return false;
        }

        // 水中・飛行・長時間落下へ遷移した場合は地上迂回を安全終了する
        var curMode = moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8();
        if (curMode === 4 || curMode === 5) {
            exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, true);
            return false;
        }
        if (curMode === 3) {
            if (entry.detourFallStartAt <= 0.0) {
                entry.detourFallStartAt = nowTimeSec;
            } else if (nowTimeSec - entry.detourFallStartAt >= CONFIG.detourFallAbortSec) {
                exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, true);
                return false;
            }
        } else {
            entry.detourFallStartAt = 0.0;
        }

        var totalMoved = entry.detourStartLoc ? distance3D(cLoc, entry.detourStartLoc) : 0.0;
        if (nowTimeSec >= entry.detourUntil) {
            var okTtl = (totalMoved >= CONFIG.detourMinSuccessMoveUU);
            if (!okTtl) {
                entry.stuckCount++;
            }
            exitCannibalLateralDetour(entry, ctrl, nowTimeSec, okTtl, !okTtl);
            return false;
        }

        // 途中スタック検知（0.45 秒あたり 42 UU 未満なら失敗側を記録して即座に中断）
        if (nowTimeSec >= entry.detourNextStallCheckAt) {
            entry.detourNextStallCheckAt = nowTimeSec + CONFIG.detourStallCheckSec;
            var movedStep = entry.detourStallLoc ? distance3D(cLoc, entry.detourStallLoc) : 999.0;
            entry.detourStallLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
            if (movedStep < CONFIG.detourStallMinMoveUU) {
                entry.stuckCount++;
                exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, true);
                return false;
            }
        }

        // 軍艦近傍のときのみ 0.15 秒ごとに進行方向の単一レイで船殻・舷梯を検査する
        var activeWp = (entry.detourPhase === 1) ? entry.detourWp1 : entry.detourWp2;
        if (nowTimeSec >= entry.detourNextShipTraceAt) {
            entry.detourNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
            if (activeWp && isNearShipBroadphase(cLoc)) {
                var swx = activeWp.x - cLoc.x;
                var swy = activeWp.y - cLoc.y;
                var swDist = Math.sqrt(swx * swx + swy * swy);
                if (Number.isFinite(swDist) && swDist > 1.0) {
                    var checkDist = Math.min(CONFIG.shipForwardTraceDistUU, swDist);
                    var rz = (cLoc.z - entry.capsuleHalfHeight) + entry.capsuleHeight * CONFIG.detourProbeBodyRatio;
                    var shipRay = traceSinglePawnRay(
                        worldPtr, entry.pawn, targetPtr,
                        cLoc.x, cLoc.y, rz,
                        cLoc.x + (swx / swDist) * checkDist,
                        cLoc.y + (swy / swDist) * checkDist,
                        rz
                    );
                    if (shipRay.isShip) {
                        exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, true);
                        return false;
                    }
                }
            }
        }

        ctrl.add(OFFSETS.ADH_AIController_bChaseTargetCharacter).writeU8(0);
        entry.pawn.add(OFFSETS.ADH_AnimalCharacter_StuckTimer).writeFloat(0.0);

        var moveStatus = 0;
        try { moveStatus = AAIController_GetMoveStatus(ctrl); } catch (eMs) {}

        if (entry.detourPhase === 1) {
            var wp1 = entry.detourWp1;
            var d1 = wp1 ? Math.sqrt((wp1.x - cLoc.x) * (wp1.x - cLoc.x) + (wp1.y - cLoc.y) * (wp1.y - cLoc.y)) : 0.0;
            var elapsed1 = nowTimeSec - entry.detourStartAt;
            var p1TimedOut = (nowTimeSec >= entry.detourPhase1Until);
            if (!wp1 || d1 <= CONFIG.detourPhase1ArriveXYUU ||
                p1TimedOut ||
                (elapsed1 >= 0.10 && moveStatus !== 3)) {
                // Phase 1 がタイムアウトまたは移動停止した際に横展開が不十分なら前進せず失敗側を記録して即中断
                if (wp1 && d1 > CONFIG.detourPhase1ArriveXYUU * 1.5 && totalMoved < 75.0) {
                    entry.stuckCount++;
                    exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, true);
                    return false;
                }
                var dxNow = tLoc.x - cLoc.x;
                var dyNow = tLoc.y - cLoc.y;
                var distXYNow = Math.sqrt(dxNow * dxNow + dyNow * dyNow);
                var advanceDist = Math.min(CONFIG.detourAdvanceDistUU, Math.max(120.0, distXYNow - 110.0));
                // Phase 1 で検証済みの外側レーン（wp1）を基準に Phase 2 を設定し、岩角への内切れを防ぐ
                var anchorX = wp1 ? wp1.x : cLoc.x;
                var anchorY = wp1 ? wp1.y : cLoc.y;
                var nextWp2 = {
                    x: anchorX + entry.detourFwdX * advanceDist,
                    y: anchorY + entry.detourFwdY * advanceDist,
                    z: cLoc.z
                };
                if (isPointInShipOBB(nextWp2, 55.0, 20.0)) {
                    var okShip = (totalMoved >= CONFIG.detourMinSuccessMoveUU);
                    exitCannibalLateralDetour(entry, ctrl, nowTimeSec, okShip, !okShip);
                    return false;
                }
                var mr2 = issueDetourMoveTo(ctrl, nextWp2, false);
                if (mr2 === 2) {
                    entry.detourPhase = 2;
                    entry.detourWp2 = nextWp2;
                    entry.detourPhase2StartAt = nowTimeSec;
                    return true;
                }
                var okP2Fail = (totalMoved >= CONFIG.detourMinSuccessMoveUU);
                if (!okP2Fail) {
                    entry.stuckCount++;
                }
                exitCannibalLateralDetour(entry, ctrl, nowTimeSec, okP2Fail, !okP2Fail);
                return false;
            }
            return true;
        }

        // Phase 2: 障害物の側面を回り切り次第、即座に通常追尾へ復帰する
        var wp2 = entry.detourWp2;
        var d2 = wp2 ? Math.sqrt((wp2.x - cLoc.x) * (wp2.x - cLoc.x) + (wp2.y - cLoc.y) * (wp2.y - cLoc.y)) : 0.0;
        var elapsed2 = nowTimeSec - entry.detourPhase2StartAt;
        if (!wp2 || d2 <= CONFIG.detourPhase2ArriveXYUU || (elapsed2 >= 0.10 && moveStatus !== 3)) {
            var okDone = (totalMoved >= CONFIG.detourMinSuccessMoveUU);
            if (!okDone) {
                entry.stuckCount++;
            }
            exitCannibalLateralDetour(entry, ctrl, nowTimeSec, okDone, !okDone);
            return false;
        }
        return true;
    }

    /**
     * 段階的登攀用: 足元基準の脛（0.30H）・頭（0.85H）および必要時の上部崖面レイで前方急壁の有無と距離を判定する。
     * 密集する味方ポーンを最大 2 体まで透過除外するため、群れの後続個体も氷壁を見失わない。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {number} ux - 目標方向単位ベクトル X。
     * @param {number} uy - 目標方向単位ベクトル Y。
     * @param {number} [probeDistOverride] - 探索距離の上書き値（UU、省略時は既定のモデル全高比例距離）。
     * @param {boolean} [allowUpperCheck] - 脛・頭が雪の裾斜面や張り出し下で急壁を捉えない場合に上部崖面レイ 1 本を追加するか。
     * @param {number} [maxUpperDz] - 上部崖面レイの最大相対高度（UU）。
     * @returns {{hitShip: boolean, shinSteep: boolean, headSteep: boolean, upperSteep: boolean, anySteep: boolean, minWallDist: number}} 判定結果。
     */
    function probeClimbWallPair(worldPtr, entry, targetPtr, cLoc, ux, uy, probeDistOverride, allowUpperCheck, maxUpperDz) {
        var res = {
            hitShip: false,
            shinSteep: false,
            headSteep: false,
            upperSteep: false,
            anySteep: false,
            minWallDist: 99999.0
        };
        if (!worldPtr || worldPtr.isNull() || !cLoc) {
            return res;
        }
        var hh = entry.capsuleHalfHeight;
        var fullH = entry.capsuleHeight;
        var footZ = cLoc.z - hh;
        var probeDist = (typeof probeDistOverride === 'number' && Number.isFinite(probeDistOverride) && probeDistOverride > 0.0)
            ? probeDistOverride
            : (entry.capsuleRadius + Math.max(CONFIG.climbWallProbeMinDistUU, fullH * CONFIG.climbWallProbeHeightMult));

        var zShin = footZ + fullH * CONFIG.climbShinHeightRatio;
        var rShin = traceWallRayIgnorePawns(
            worldPtr, entry.pawn, targetPtr,
            cLoc.x, cLoc.y, zShin,
            cLoc.x + ux * probeDist, cLoc.y + uy * probeDist, zShin
        );
        if (rShin.isShip) {
            res.hitShip = true;
            return res;
        }
        if (rShin.hit && !rShin.isPawn && rShin.normZ < WALKABLE_SLOPE_COS_78) {
            res.shinSteep = true;
            res.anySteep = true;
            res.minWallDist = Math.min(res.minWallDist, rShin.dist);
        }

        var zHead = footZ + fullH * CONFIG.climbHeadHeightRatio;
        var rHead = traceWallRayIgnorePawns(
            worldPtr, entry.pawn, targetPtr,
            cLoc.x, cLoc.y, zHead,
            cLoc.x + ux * probeDist, cLoc.y + uy * probeDist, zHead
        );
        if (rHead.isShip) {
            res.hitShip = true;
            return res;
        }
        if (rHead.hit && !rHead.isPawn && rHead.normZ < WALKABLE_SLOPE_COS_78) {
            res.headSteep = true;
            res.anySteep = true;
            res.minWallDist = Math.min(res.minWallDist, rHead.dist);
        }

        // 雪の裾斜面（55〜77 度）や氷庇直下で脛・頭レイが急壁に届かない場合、上部崖面（+150 UU / +1.9H）を 1 レイ確認
        if (allowUpperCheck && !res.shinSteep && !res.headSteep) {
            var upperCap = (typeof maxUpperDz === 'number' && Number.isFinite(maxUpperDz) && maxUpperDz > 0.0)
                ? maxUpperDz
                : Math.max(150.0, fullH * 1.9);
            var upperOffset = Math.min(upperCap, Math.max(150.0, fullH * 1.9));
            if (upperOffset > fullH * CONFIG.climbHeadHeightRatio + 20.0) {
                var zUpper = footZ + upperOffset;
                var rUpper = traceWallRayIgnorePawns(
                    worldPtr, entry.pawn, targetPtr,
                    cLoc.x, cLoc.y, zUpper,
                    cLoc.x + ux * probeDist, cLoc.y + uy * probeDist, zUpper
                );
                if (rUpper.isShip) {
                    res.hitShip = true;
                    return res;
                }
                if (rUpper.hit && !rUpper.isPawn && rUpper.normZ < WALKABLE_SLOPE_COS_78) {
                    res.upperSteep = true;
                    res.anySteep = true;
                    res.minWallDist = Math.min(res.minWallDist, rUpper.dist);
                }
            }
        }
        return res;
    }

    /**
     * 離陸前の氷壁・高崖検証を実行する。
     * 高所ターゲット時は NavMesh 境界後退（150〜380 UU）・裾野の緩雪面（55〜77 度）・氷庇オーバーハングに対応するため
     * 最大 420 UU レンジで脛・頭・上部水平・斜め上向きレイを段階評価し、平地空地での誤飛行は厳格に抑止する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {number} ux - 目標方向単位ベクトル X。
     * @param {number} uy - 目標方向単位ベクトル Y。
     * @param {number} distXY - 目標までの水平距離（UU）。
     * @param {number} footDz - 足元基準の高度差（targetFootZ - aiFootZ）。
     * @returns {{hitShip: boolean, shinSteep: boolean, headSteep: boolean, upperSteep: boolean, anySteep: boolean, minWallDist: number}} 離陸前検証結果。
     */
    function probeClimbWallForEntry(worldPtr, entry, targetPtr, cLoc, ux, uy, distXY, footDz) {
        var isElevated = (footDz >= CONFIG.elevatedFootDzUU);
        var fullH = entry.capsuleHeight;
        var normalDist = entry.capsuleRadius + Math.max(CONFIG.climbWallProbeMinDistUU, fullH * CONFIG.climbWallProbeHeightMult);
        var preProbeDist = isElevated
            ? Math.min(distXY, Math.min(480.0, Math.max(CONFIG.climbPreProbeElevatedMaxDistUU, entry.capsuleRadius + fullH * 2.5)))
            : normalDist;
        var wall = probeClimbWallPair(
            worldPtr, entry, targetPtr, cLoc, ux, uy,
            preProbeDist,
            isElevated,
            isElevated ? Math.max(150.0, footDz * 0.65) : 0.0
        );
        if (wall.hitShip || wall.anySteep || !isElevated || footDz < 220.0) {
            return wall;
        }
        // 大規模な雪の裾斜面・氷河下部奥から立ち上がる垂直氷壁を斜め上向きレイ 1 本で補完検知
        var footZ = cLoc.z - entry.capsuleHalfHeight;
        var diagStartZ = footZ + fullH * CONFIG.climbHeadHeightRatio;
        var diagEndZ = footZ + Math.min(footDz * 0.85, Math.max(280.0, fullH * 3.0));
        var rDiag = traceWallRayIgnorePawns(
            worldPtr, entry.pawn, targetPtr,
            cLoc.x, cLoc.y, diagStartZ,
            cLoc.x + ux * preProbeDist, cLoc.y + uy * preProbeDist, diagEndZ
        );
        if (rDiag.isShip) {
            wall.hitShip = true;
            return wall;
        }
        if (rDiag.hit && !rDiag.isPawn && rDiag.normZ < WALKABLE_SLOPE_COS_78) {
            wall.upperSteep = true;
            wall.anySteep = true;
            wall.minWallDist = Math.min(wall.minWallDist, rDiag.dist);
        }
        return wall;
    }

    /**
     * 段階的登攀用: 脛レイが抜けた直後に前方下方へ 1 レイを飛ばし、乗越え先の可歩行天面・緩斜面（<75 度）を検知する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {number} ux - 目標方向単位ベクトル X。
     * @param {number} uy - 目標方向単位ベクトル Y。
     * @returns {{valid: boolean, hitShip: boolean, ledgeTopZ: number, normZ: number}} 天面検知結果。
     */
    function probeClimbLedgeTop(worldPtr, entry, targetPtr, cLoc, ux, uy) {
        var res = { valid: false, hitShip: false, ledgeTopZ: 0.0, normZ: 0.0 };
        if (!worldPtr || worldPtr.isNull() || !cLoc) {
            return res;
        }
        var hh = entry.capsuleHalfHeight;
        var fullH = entry.capsuleHeight;
        var footZ = cLoc.z - hh;
        var aheadDist = entry.capsuleRadius + Math.max(CONFIG.climbLedgeAheadMinDistUU, fullH * CONFIG.climbLedgeAheadHeightMult);
        var lx = cLoc.x + ux * aheadDist;
        var ly = cLoc.y + uy * aheadDist;
        var startZ = footZ + fullH * 0.85;
        var endZ = footZ - fullH * 0.75;
        if (isPointInShipOBB({ x: lx, y: ly, z: cLoc.z }, 45.0, 15.0)) {
            res.hitShip = true;
            return res;
        }
        var r = traceWallRayIgnorePawns(worldPtr, entry.pawn, targetPtr, lx, ly, startZ, lx, ly, endZ);
        if (r.isShip) {
            res.hitShip = true;
            return res;
        }
        if (r.hit && !r.startPenetrating && !r.isPawn && r.normZ >= WALKABLE_RECOVER_COS_75) {
            var topZ = startZ - r.dist;
            if (Number.isFinite(topZ)) {
                res.valid = true;
                res.ledgeTopZ = topZ;
                res.normZ = r.normZ;
            }
        }
        return res;
    }

    /**
     * K2_FindFloor を実行し、現在位置直下の非軍艦可歩行床（<75 度）の有無と距離を返す。
     * @param {NativePointer} moveComp - UCharacterMovementComponent ポインタ。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {number} maxFloorDistUU - 許容最大床距離（UU）。
     * @returns {boolean} 非軍艦かつ傾角 75 度未満の床が許容距離内にあれば true。
     */
    function hasWalkableFloorBeneath(moveComp, cLoc, maxFloorDistUU) {
        try {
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
            return bWalkable &&
                Number.isFinite(flDist) && flDist <= maxFloorDistUU &&
                Number.isFinite(flNormZ) && flNormZ > WALKABLE_RECOVER_COS_75 &&
                !isWarshipOrGangwayActor(flActor, flComp);
        } catch (e) {
            return false;
        }
    }

    /**
     * 離陸前の汎用閉鎖構造物（塔・建物外壁等）判定を行う。
     * 目の前の外壁（preWallDist 付近）がターゲット足元より上（targetFootZ + max(90, H)）まで連続して遮蔽しており、
     * かつ「ターゲット頭上に下向き法線（normZ < -0.5）の屋根・天井がある」または「NavQuery_NoClimb による完全な可歩行 NavMesh 経路が存在する」場合のみ
     * 外壁登攀を禁止して出入口からの通常経路へ誘導する（開放された高崖・氷壁・雪尾根での誤遮断を完全に排除する）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} aiFootZ - 食人鬼の足元 Z 座標。
     * @param {number} targetFootZ - ターゲットの足元 Z 座標。
     * @param {number} targetHH - ターゲットのカプセル半高（UU）。
     * @param {number} distXY - 目標までの水平距離（UU）。
     * @param {number} preWallDist - 離陸前検証で検知した目の前の急壁までの水平距離（UU）。
     * @param {boolean} hasFullControllerPath - AIController が完全経路を走行中なら true。
     * @returns {boolean} 閉鎖構造物外壁と判定し登攀を遮断すべきなら true。
     */
    function isEnclosedStructureWallClimb(worldPtr, entry, targetPtr, cLoc, tLoc, aiFootZ, targetFootZ, targetHH, distXY, preWallDist, hasFullControllerPath) {
        if (!worldPtr || worldPtr.isNull() || !cLoc || !tLoc || !Number.isFinite(distXY) || distXY <= 80.0) {
            return false;
        }
        var traceLen = Math.min(distXY, CONFIG.detourMaxCalcDistUU);
        var ux = (tLoc.x - cLoc.x) / distXY;
        var uy = (tLoc.y - cLoc.y) / distXY;
        var zAboveTarget = Math.max(targetFootZ, aiFootZ) + Math.max(CONFIG.climbEnclosedAboveTargetMinUU, entry.capsuleHeight);
        var rAbove = traceWallRayIgnorePawns(
            worldPtr, entry.pawn, targetPtr,
            cLoc.x, cLoc.y, zAboveTarget,
            cLoc.x + ux * traceLen, cLoc.y + uy * traceLen, zAboveTarget
        );
        if (!rAbove.hit || rAbove.isPawn || rAbove.normZ >= WALKABLE_SLOPE_COS_78 || rAbove.dist >= (traceLen - 60.0)) {
            return false;
        }
        // 遠方の上り尾根・山肌ではなく、目の前の同じ外壁面がターゲット頭上まで連続していることを確認
        if (Number.isFinite(preWallDist) && preWallDist < 90000.0 &&
            rAbove.dist > (preWallDist + CONFIG.climbEnclosedSameWallSlackUU)) {
            return false;
        }
        // 外壁がターゲット高度より上まで連続している: NavQuery_NoClimb による完全な可歩行経路（螺旋階段等）が存在すれば即遮断
        if (entry.navHasCompletePath || (!entry.navCacheValid && hasFullControllerPath)) {
            return true;
        }
        // ターゲット頭上（+min(targetHH, 80) .. +320 UU）への上方レイで下向き法線（normZ < -0.5）の屋根・天井・上層床を確認
        var ceilStartZ = targetFootZ + Math.min(targetHH, 80.0);
        var ceilEndZ = ceilStartZ + CONFIG.climbEnclosedCeilingProbeUU;
        var rCeil = traceWallRayIgnorePawns(
            worldPtr, entry.pawn, targetPtr,
            tLoc.x, tLoc.y, ceilStartZ,
            tLoc.x, tLoc.y, ceilEndZ
        );
        return !!(rCeil.hit && !rCeil.isPawn && !rCeil.startPenetrating && rCeil.normZ < -0.5);
    }

    /**
     * 食人鬼をモデル全高（H）比例の段階的登攀ステートマシン（Phase 1: 段階上昇）へ移行する。
     * 2C4G 保護の climbChecksLeft 予算で制限し、離陸前に前方急壁検証（雪の裾斜面・後退崖対応）と汎用閉鎖構造物外壁チェックを実施する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} entry - 追跡中の食人鬼エントリ。
     * @param {NativePointer} ctrl - ADH_AIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} cLoc - 食人鬼の座標。
     * @param {{x: number, y: number, z: number}} tLoc - ターゲットの座標。
     * @param {number} targetFootZ - ターゲットの足元 Z 座標。
     * @param {number} targetHH - ターゲットのカプセル半高（UU）。
     * @param {number} footDz - 足元基準の高度差（targetFootZ - aiFootZ）。
     * @param {boolean} hasFullControllerPath - AIController が完全経路を保持している場合は true。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {number} 1: 登攀開始成功, 0: 条件不成立・遮断, -1: 今 Tick の climbChecksLeft 上限による繰延。
     */
    function enterCannibalWallClimb(worldPtr, entry, ctrl, targetPtr, cLoc, tLoc, targetFootZ, targetHH, footDz, hasFullControllerPath, nowTimeSec) {
        if (isShipClimbBlocked(worldPtr, entry, targetPtr, cLoc, tLoc)) {
            return 0;
        }
        var dx = tLoc.x - cLoc.x;
        var dy = tLoc.y - cLoc.y;
        var distXY = Math.sqrt(dx * dx + dy * dy);
        if (!Number.isFinite(distXY) || distXY <= 1.0) {
            return 0;
        }
        // 2C4G 保護: 離陸前チェックも 1 Tick あたり climbChecksLeft（最大 4 回/Tick）で厳格制限
        if (tickDetourBudget.climbChecksLeft <= 0) {
            return -1;
        }
        tickDetourBudget.climbChecksLeft--;

        var ux = dx / distXY;
        var uy = dy / distXY;

        // 離陸前の前方急壁検証: 雪の裾斜面・NavMesh 境界後退（最大 420 UU）・味方密集を考慮しつつ平地空地の誤飛行を防止
        var preWall = probeClimbWallForEntry(worldPtr, entry, targetPtr, cLoc, ux, uy, distXY, footDz);
        if (preWall.hitShip) {
            return 0;
        }
        if (!preWall.anySteep) {
            return 0;
        }

        // 汎用閉鎖構造物チェック: 目の前の外壁がターゲット上空まで連続＋下向き天井または完全可歩行経路なら 4.5 秒退避
        var aiFootZ = cLoc.z - entry.capsuleHalfHeight;
        if (footDz >= -50.0 && isEnclosedStructureWallClimb(
            worldPtr, entry, targetPtr, cLoc, tLoc,
            aiFootZ, targetFootZ, targetHH, distXY, preWall.minWallDist, hasFullControllerPath
        )) {
            entry.climbCooldownUntil = Math.max(entry.climbCooldownUntil, nowTimeSec + CONFIG.climbEnclosedBackoffSec);
            entry.stuckCount = 0;
            return 0;
        }

        if (entry.detourPhase !== 0) {
            exitCannibalLateralDetour(entry, ctrl, nowTimeSec, false, false);
        }
        entry.wideDetourScan = null;

        var moveComp = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp)) {
            return 0;
        }
        var mcKey = moveComp.toString();
        if (mcKey !== entry.moveCompKey) {
            cleanupMoveCompTracking(entry);
            entry.moveCompKey = mcKey;
            trackedMoveComps.set(mcKey, entry);
        }

        // バニラ ADH_AIController::Tick が StopMovement 直後に MoveToActor を再発行して
        // Velocity を上書きしないよう、登攀中のみ bChaseTargetCharacter（+0x3AD）を一時停止する
        suspendVanillaChase(entry, ctrl);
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

        var fullH = entry.capsuleHeight;
        var normalProbeDist = entry.capsuleRadius + Math.max(CONFIG.climbWallProbeMinDistUU, fullH * CONFIG.climbWallProbeHeightMult);
        var isElevatedCliff = (footDz >= CONFIG.elevatedFootDzUU && (preWall.headSteep || preWall.upperSteep));
        // 頭レイ・上部レイが抜けている低い障害物のみ最初から半セグメント（0.45H = 約 40 UU）で縁だけ越える
        var firstSegZ = (preWall.shinSteep && !preWall.headSteep && !preWall.upperSteep)
            ? (fullH * CONFIG.climbLipHalfSegRatio)
            : (fullH * CONFIG.climbSegmentHeightRatio);

        entry.climbPhase = 1; // フェーズ 1: モデル全高比例の段階上昇（CLIMB_SEGMENT）
        entry.climbStartAt = nowTimeSec;
        entry.climbStartZ = cLoc.z;
        entry.climbStartFootZ = cLoc.z - entry.capsuleHalfHeight;
        entry.climbSegmentIndex = 1;
        entry.climbSegmentGoalZ = cLoc.z + firstSegZ;
        entry.climbVelZCurrent = CONFIG.climbBaseVelZ;
        entry.climbOpenAirSegs = 0;
        entry.climbCheckedAboveTarget = false;
        entry.climbIsElevatedCliff = isElevatedCliff;
        entry.climbLastWallDist = preWall.minWallDist;
        entry.climbApproachProbeDist = isElevatedCliff
            ? Math.min(CONFIG.climbPreProbeElevatedMaxDistUU, Math.max(normalProbeDist, preWall.minWallDist + 80.0))
            : normalProbeDist;
        entry.climbLastZCheckAt = nowTimeSec + 0.25;
        entry.climbLastCheckZ = cLoc.z;
        entry.climbBackoffUntil = 0.0;
        entry.climbNoZCount = 0;
        entry.climbCrestUntil = 0.0;
        entry.climbCrestNextFloorAt = 0.0;
        entry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
        entry.stuckCount = 0;
        return 1;
    }

    /**
     * 登攀中の食人鬼をモデル全高（H）比例の段階的ステートマシンで更新する。
     * 各セグメント境界で前方 2 レイ＋天面レイ＋<75 度傾角復帰＋空振りガード＋ターゲット高度上限での外壁遮断を判定し、
     * 低障害物では即座に天面踏み込み（早期接地）へ遷移、建物外壁では 4.5 秒退避で通常 NavMesh へ戻す。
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

        // 登攀中は軍艦近傍のみ 0.15 秒ごとに船殻・舷梯レイを再検査する
        if (nowTimeSec >= entry.climbNextShipTraceAt) {
            entry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
            if (isNearShipBroadphase(cLoc) && distXY > 1.0) {
                var shipProbe = probeForwardWall(worldPtr, entry.pawn, targetPtr, cLoc, ux, uy, CONFIG.shipForwardTraceDistUU, entry.capsuleHalfHeight);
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

        var hh = entry.capsuleHalfHeight;
        var fullH = entry.capsuleHeight;
        var aiFootZ = cLoc.z - hh;

        if (entry.climbPhase === 1) {
            var targetHH = readActorHalfHeight(targetPtr, CONFIG.defaultTargetHalfHeightUU);
            var targetFootZ = tLoc.z - targetHH;
            var aboveElevatedTarget = (targetFootZ > entry.climbStartFootZ &&
                aiFootZ >= targetFootZ + fullH * CONFIG.climbTopFootMarginRatio);
            if (!aboveElevatedTarget) {
                entry.climbCheckedAboveTarget = false;
            }
            var needAboveTargetCheck = (aboveElevatedTarget && !entry.climbCheckedAboveTarget);
            var aboveRimAbortCeiling = (targetFootZ > entry.climbStartFootZ &&
                aiFootZ >= targetFootZ + Math.max(CONFIG.climbRimAbortMarginMinUU, fullH * CONFIG.climbRimAbortMarginHeightMult));
            var aboveFlatCeiling = (targetFootZ <= entry.climbStartFootZ &&
                aiFootZ >= entry.climbStartFootZ + Math.max(220.0, fullH * 2.5));

            var waitingCheckBudget = false;
            // 各セグメント目標高度、ターゲット高度初回超過（+0.25H）、または外壁上限へ到達した瞬間に境界検査を実行（2C4G 保護: 1 Tick 最大 4 個体）
            if (cLoc.z >= entry.climbSegmentGoalZ || needAboveTargetCheck || aboveRimAbortCeiling || aboveFlatCeiling) {
                if (tickDetourBudget.climbChecksLeft <= 0) {
                    // 予算上限時は 1 Tick（33 ms）だけ垂直速度を止めて過上昇を防ぎ、次 Tick で即評価
                    waitingCheckBudget = true;
                } else {
                    tickDetourBudget.climbChecksLeft--;
                    if (aboveElevatedTarget) {
                        entry.climbCheckedAboveTarget = true;
                    }
                    var normalProbeDist = entry.capsuleRadius + Math.max(CONFIG.climbWallProbeMinDistUU, fullH * CONFIG.climbWallProbeHeightMult);
                    var segProbeDist = (entry.climbIsElevatedCliff && entry.climbApproachProbeDist > normalProbeDist)
                        ? Math.min(distXY, entry.climbApproachProbeDist)
                        : normalProbeDist;
                    var allowUpperSeg = (entry.climbIsElevatedCliff && targetFootZ > aiFootZ + fullH * 0.75);
                    var wall = (distXY > 1.0)
                        ? probeClimbWallPair(
                            worldPtr, entry, targetPtr, cLoc, ux, uy,
                            segProbeDist, allowUpperSeg, Math.max(150.0, targetFootZ - aiFootZ)
                        )
                        : { hitShip: false, shinSteep: false, headSteep: false, upperSteep: false, anySteep: false, minWallDist: 99999.0 };
                    if (wall.hitShip) {
                        exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                        return false;
                    }
                    if (wall.anySteep) {
                        entry.climbLastWallDist = wall.minWallDist;
                        if (wall.minWallDist <= normalProbeDist) {
                            entry.climbApproachProbeDist = normalProbeDist;
                        }
                    }

                    if (wall.shinSteep) {
                        // 高所ターゲット外壁上限（+110 UU）または平地外壁上限へ到達済みなのに急壁がなお前方を遮る場合（塔・建物外壁）は
                        // 即時中断し 4.5 秒退避で通常 NavMesh へ戻す（崖縁の小雪庇 40〜80 UU は越え切る）
                        if (aboveRimAbortCeiling || aboveFlatCeiling) {
                            exitCannibalWallClimb(entry, ctrl, nowTimeSec, CONFIG.climbEnclosedBackoffSec);
                            return false;
                        }
                        // まだ足元前方に急壁あり: 頭・上部レイとも抜けていれば半セグメントで縁だけ越え、壁が続くなら高崖として続行
                        entry.climbOpenAirSegs = 0;
                        if (!wall.headSteep && !wall.upperSteep) {
                            entry.climbVelZCurrent = CONFIG.climbBaseVelZ;
                            entry.climbSegmentGoalZ = cLoc.z + fullH * CONFIG.climbLipHalfSegRatio;
                        } else {
                            entry.climbSegmentIndex++;
                            if (entry.climbSegmentIndex >= CONFIG.climbTallRampSegIndex) {
                                entry.climbVelZCurrent = CONFIG.climbTallVelZ;
                                entry.climbSegmentGoalZ = cLoc.z + fullH * CONFIG.climbTallSegStepRatio;
                            } else {
                                entry.climbVelZCurrent = CONFIG.climbBaseVelZ;
                                entry.climbSegmentGoalZ = cLoc.z + fullH * CONFIG.climbSegmentHeightRatio;
                            }
                        }
                    } else if (wall.headSteep || wall.upperSteep) {
                        // 脛高さは雪の裾斜面（55〜77 度）や氷庇下で抜けているが、すぐ上部・前方に垂直氷壁が立ち上がっている:
                        // 雪の裾斜面を天面と誤認して早期降下せず、垂直氷壁へ滑らかに上昇接続する
                        if (aboveRimAbortCeiling || aboveFlatCeiling) {
                            exitCannibalWallClimb(entry, ctrl, nowTimeSec, CONFIG.climbEnclosedBackoffSec);
                            return false;
                        }
                        entry.climbOpenAirSegs = 0;
                        entry.climbSegmentIndex++;
                        if (entry.climbSegmentIndex >= CONFIG.climbTallRampSegIndex) {
                            entry.climbVelZCurrent = CONFIG.climbTallVelZ;
                            entry.climbSegmentGoalZ = cLoc.z + fullH * CONFIG.climbTallSegStepRatio;
                        } else {
                            entry.climbVelZCurrent = CONFIG.climbBaseVelZ;
                            entry.climbSegmentGoalZ = cLoc.z + fullH * CONFIG.climbSegmentHeightRatio;
                        }
                    } else {
                        // 脛・頭・上部の全レイが抜けた（障害物天面・連続緩斜面復帰・または空中開放）: 前方天面レイで乗越え先を確定
                        var ledge = (distXY > 1.0)
                            ? probeClimbLedgeTop(worldPtr, entry, targetPtr, cLoc, ux, uy)
                            : { valid: false, hitShip: false, ledgeTopZ: 0.0, normZ: 0.0 };
                        if (ledge.hitShip) {
                            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                            return false;
                        }
                        if (ledge.valid) {
                            // MOVE_Flying には StepUp が無いため、足元（aiFootZ）が天面高さ付近（+4 UU 以内）まで
                            // 確実に上がってから Phase 2（velZ=-40）へ遷移し、縁引っ掛かりによる滑落を防止する
                            if (ledge.ledgeTopZ <= aiFootZ + 4.0) {
                                // 天面または緩斜面を足元が越えたため即座に天面踏み込み（Phase 2）へ移行
                                entry.climbPhase = 2;
                                entry.climbCrestUntil = nowTimeSec + CONFIG.crestDurationSec;
                                entry.climbCrestNextFloorAt = nowTimeSec + CONFIG.crestFloorCheckDelaySec;
                            } else {
                                // 連続する 75 度未満の可歩行斜面上に既に到達していれば、前方斜面を追い掛けて上昇し続けず即座に歩行へ復帰する
                                var slopeTolLedge = Math.max(CONFIG.climbSlopeFloorTolMinUU, fullH * CONFIG.climbSlopeFloorTolRatio);
                                if (hasWalkableFloorBeneath(moveComp, cLoc, slopeTolLedge)) {
                                    exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                                    return false;
                                }
                                // 足元がまだ天面より下にある場合は天面＋10 UU へピンポイントにマイクロ上昇
                                entry.climbVelZCurrent = CONFIG.climbBaseVelZ;
                                entry.climbSegmentGoalZ = ledge.ledgeTopZ + hh + 10.0;
                            }
                        } else {
                            // 直下 K2_FindFloor による 75 度未満斜面復帰チェック
                            var slopeTol = Math.max(CONFIG.climbSlopeFloorTolMinUU, fullH * CONFIG.climbSlopeFloorTolRatio);
                            if (hasWalkableFloorBeneath(moveComp, cLoc, slopeTol)) {
                                exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                                return false;
                            }
                            if (aboveElevatedTarget) {
                                entry.climbPhase = 2;
                                entry.climbCrestUntil = nowTimeSec + CONFIG.crestDurationSec;
                                entry.climbCrestNextFloorAt = nowTimeSec + CONFIG.crestFloorCheckDelaySec;
                            } else if (aboveFlatCeiling) {
                                exitCannibalWallClimb(entry, ctrl, nowTimeSec, CONFIG.climbEnclosedBackoffSec);
                                return false;
                            } else {
                                // 空振り上昇ガード: 前方・上部・天面とも壁がない空中状態は即座に通常歩行へ降下復帰
                                entry.climbOpenAirSegs++;
                                if (entry.climbOpenAirSegs >= CONFIG.climbOpenAirMaxSegs) {
                                    exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                                    return false;
                                }
                                entry.climbSegmentGoalZ = cLoc.z + fullH * CONFIG.climbLipHalfSegRatio;
                            }
                        }
                    }
                }
            }

            if (entry.climbPhase === 1) {
                var minZStep = Math.max(15.0, fullH * 0.22);
                if (nowTimeSec >= entry.climbLastZCheckAt) {
                    var dzStep = cLoc.z - entry.climbLastCheckZ;
                    entry.climbLastCheckZ = cLoc.z;
                    entry.climbLastZCheckAt = nowTimeSec + 0.25;
                    if (!waitingCheckBudget && nowTimeSec >= entry.climbBackoffUntil && dzStep < minZStep) {
                        entry.climbNoZCount++;
                        if (entry.climbNoZCount >= CONFIG.climbMaxNoZCount) {
                            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                            return false;
                        }
                        entry.climbBackoffUntil = nowTimeSec + CONFIG.climbBackoffSec;
                    } else if (dzStep >= minZStep) {
                        entry.climbNoZCount = 0;
                    }
                }
                var activeVelXY = (entry.climbIsElevatedCliff && entry.climbLastWallDist > entry.capsuleRadius + 75.0)
                    ? CONFIG.climbApproachVelXY
                    : CONFIG.climbVelXY;
                if (waitingCheckBudget) {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * activeVelXY * 0.5);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * activeVelXY * 0.5);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(0.0);
                } else if (nowTimeSec < entry.climbBackoffUntil) {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(-ux * CONFIG.climbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(-uy * CONFIG.climbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.climbBackoffVelZ);
                } else {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * activeVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * activeVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(entry.climbVelZCurrent);
                }
                return true;
            }
        }

        // フェーズ 2: 天面踏み込み（早期接地判定付きで狭い岩天面からの飛び出しを防止）
        if (nowTimeSec >= entry.climbCrestUntil || distXY <= 95.0) {
            exitCannibalWallClimb(entry, ctrl, nowTimeSec);
            return false;
        }
        if (nowTimeSec >= entry.climbCrestNextFloorAt && tickDetourBudget.climbChecksLeft > 0) {
            tickDetourBudget.climbChecksLeft--;
            entry.climbCrestNextFloorAt = nowTimeSec + CONFIG.crestFloorCheckIntervalSec;
            if (hasWalkableFloorBeneath(moveComp, cLoc, CONFIG.crestTouchdownMaxFloorDistUU)) {
                exitCannibalWallClimb(entry, ctrl, nowTimeSec);
                return false;
            }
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
     * 追跡中の全食人鬼をゲーム内時刻基準で更新し、最大 20 m 左右迂回・スタック検知・跳躍・モデル全高比例の段階的登攀を駆動する。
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
        // 2C4G（Gold 6133）サーバー保護: 毎 Tick で迂回レイ・登攀検査・同期 NavMesh A* の全ハード上限をリセット
        tickDetourBudget.probesLeft = CONFIG.maxDetourProbesPerTick;
        tickDetourBudget.tracesLeft = CONFIG.maxDetourTracesPerTick;
        tickDetourBudget.climbChecksLeft = CONFIG.maxClimbChecksPerTick;
        tickDetourBudget.navQueriesLeft = CONFIG.maxNavQueriesPerTick;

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
                exitAllCannibalOverrides(entry, ptr(0), wt.timeSeconds);
                cleanupMoveCompTracking(entry);
                trackedCannibals.delete(k);
                continue;
            }

            // 召喚食人鬼（Summoner != null かつ bActive == 1）の稼働開始時刻を記録し、180 秒＋個体別 3〜15 秒揺らぎで自然死亡させる
            // ※ マップ初期配置（Summoner == null）および待機キュー中（InactiveCannibals: bActive == 0）には干渉しない
            if (entry.summonExpiresAt < 0.0) {
                var summonerPtr = entry.pawn.add(OFFSETS.ADH_AnimalCharacter_Summoner).readPointer();
                if (!summonerPtr.isNull() &&
                    (entry.pawn.add(OFFSETS.ADH_CannibalCharacter_bActive).readU8() & 1) !== 0 &&
                    Number.isFinite(wt.timeSeconds)) {
                    var cannibalJitterSec = CONFIG.summonedCannibalLifetimeJitterMinSec +
                        Math.random() * (CONFIG.summonedCannibalLifetimeJitterMaxSec - CONFIG.summonedCannibalLifetimeJitterMinSec);
                    entry.summonExpiresAt = wt.timeSeconds + CONFIG.summonedCannibalMaxLifetimeSec + cannibalJitterSec;
                }
            } else if (wt.timeSeconds >= entry.summonExpiresAt) {
                expireSummonedCannibal(entry, wt.world, wt.timeSeconds);
                continue;
            }

            // 梯子登攀中・罠拘束中・仲間呼び硬直中は登攀・迂回を終了して干渉しない
            if (!entry.pawn.add(OFFSETS.ADH_Character_CurrentLadder).readPointer().isNull() ||
                !entry.pawn.add(OFFSETS.ADH_Character_Snare).readPointer().isNull() ||
                entry.pawn.add(OFFSETS.ADH_AnimalCharacter_bCallingForHelp).readU8() !== 0) {
                exitAllCannibalOverrides(entry, ptr(0), wt.timeSeconds);
                continue;
            }

            // バニラ ThreatTable が選択した TargetCharacter（+0x378）のみを参照（ヘイトテーブルは改変しない）
            var ctrl = entry.pawn.add(OFFSETS.APawn_Controller).readPointer();
            if (ctrl.isNull() || isPendingKill(ctrl) || !isA(ctrl, dhAiCls)) {
                exitAllCannibalOverrides(entry, ptr(0), wt.timeSeconds);
                continue;
            }
            var target = ctrl.add(OFFSETS.ADH_AIController_TargetCharacter).readPointer();
            if (target.isNull() || isPendingKill(target) || (ADH_Character_IsAlive(target) & 1) === 0) {
                exitAllCannibalOverrides(entry, ctrl, wt.timeSeconds);
                entry.stuckCount = 0;
                entry.lastProgressDist = null;
                entry.lastFastLoc = null;
                entry.navPriorityActive = false;
                entry.navCacheValid = false;
                continue;
            }

            var cLoc = getActorLocation(entry.pawn);
            var tLoc = getActorLocation(target);
            if (!cLoc || !tLoc) {
                exitAllCannibalOverrides(entry, ctrl, wt.timeSeconds);
                continue;
            }

            var tKey = target.toString();
            if (tKey !== entry.lastTargetKey) {
                if (entry.detourPhase !== 0) {
                    exitCannibalLateralDetour(entry, ctrl, wt.timeSeconds, false, false);
                }
                entry.lastTargetKey = tKey;
                entry.lastProgressDist = null;
                entry.lastFastLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
                entry.nextFastCheckAt = wt.timeSeconds + CONFIG.detourFastCheckIntervalSec;
                entry.navPriorityActive = false;
                entry.navHasCompletePath = false;
                entry.navCacheValid = false;
                entry.navCacheCompletePath = false;
                entry.lastDetourSide = 0;
                entry.lastDetourSideUntil = 0.0;
                entry.detourFailedSide = 0;
                entry.detourFailedSideUntil = 0.0;
                entry.wideDetourScan = null;
                entry.wideDetourExhaustedUntil = 0.0;
            }

            var moveCompCur = entry.pawn.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
            if (entry.startedOnShip && !moveCompCur.isNull() && !isPendingKill(moveCompCur) &&
                moveCompCur.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 1 &&
                !isAiOnShip(entry.pawn, cLoc)) {
                entry.startedOnShip = false;
            }

            // モデル全高比例の段階的登攀中は専用ステートマシンを実行
            if (entry.climbPhase !== 0) {
                tickCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                continue;
            }

            // 低〜広幅（最大 20 m）障害物の左右迂回中は 2 段階地上ステアリングを実行
            if (entry.detourPhase !== 0) {
                tickCannibalLateralDetour(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                continue;
            }

            // 広幅 20 m 左右迂回走査（600..2000 UU）が進行中なら今 Tick の予算内で継続する
            if (entry.wideDetourScan !== null) {
                if (tickWideDetourScan(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds)) {
                    continue;
                }
            }

            var dist3D = distance3D(cLoc, tLoc);
            // 近接攻撃圏内（<= 220 UU）では近接戦闘を妨げないようスキップ
            if (dist3D <= CONFIG.meleeExemptDistUU) {
                entry.stuckCount = 0;
                entry.lastProgressLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
                entry.lastFastLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
                entry.lastProgressDist = dist3D;
                entry.nextStuckCheckAt = wt.timeSeconds + CONFIG.stuckCheckIntervalSec;
                entry.nextFastCheckAt = wt.timeSeconds + CONFIG.detourFastCheckIntervalSec;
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
                    var targetHH = readActorHalfHeight(target, CONFIG.defaultTargetHalfHeightUU);
                    var targetFootZ = tLoc.z - targetHH;
                    var footDz = targetFootZ - (cLoc.z - entry.capsuleHalfHeight);
                    var dxT = tLoc.x - cLoc.x;
                    var dyT = tLoc.y - cLoc.y;
                    var distXY = Math.sqrt(dxT * dxT + dyT * dyT);
                    var canClimbNow = (wt.timeSeconds >= entry.climbCooldownUntil);

                    var moveStatus = 0;
                    var partialPath = false;
                    try { moveStatus = AAIController_GetMoveStatus(ctrl); } catch (eMs) {}
                    try { partialPath = (AAIController_HasPartialPath(ctrl) & 1) !== 0; } catch (ePp) {}
                    var hasFullControllerPath = (moveStatus === 3 && !partialPath);

                    // 軍艦上のターゲットには迂回・跳躍・登攀を行わないため NavMesh クエリも省略する
                    var targetOnShip = isTargetOnShip(target, tLoc);
                    // このスタック判定ウィンドウ内で最大 1 回だけ NavMesh 経路長を遅延照会する（-1: 未照会, -2: 予算繰延, 0: なし, 1: あり）
                    var walkableState = -1;
                    var climbRejectedInTick = false;

                    // 条件 A: ターゲットが高所（足元差 >= 110 UU、水平 20 m = 2000 UU 以内）で崖下停滞・部分経路停止
                    // 20 m（2000 UU・解除 2250 UU）以内の完全な可歩行 NavMesh 経路がある場合は飛行登攀を抑止し、正規 NavMesh 移動を再発行する
                    var elevatedStalled = (footDz >= CONFIG.elevatedFootDzUU && distXY <= CONFIG.elevatedMaxXyUU &&
                        ((closedDist < CONFIG.minCloseProgressUU && zGainWin < CONFIG.minZProgressUU) ||
                         (distXY <= CONFIG.closeWallXyUU && (moveStatus !== 3 || partialPath))));
                    if (canClimbNow && !targetOnShip && elevatedStalled) {
                        walkableState = evaluateWalkableNavPriority(wt.world, entry, ctrl, cLoc, tLoc, wt.timeSeconds);
                        if (walkableState === -2) {
                            // 同期 A* の 1 Tick 上限到達時は直前状態を保持して次 Tick へ繰延（未判定での誤飛行防止）
                            entry.lastProgressLoc = prevLoc;
                            entry.lastProgressDist = prevDist;
                            entry.nextStuckCheckAt = wt.timeSeconds;
                            continue;
                        }
                        if (walkableState === 0) {
                            // 低めの高所差（< 220 UU）で手前に低い岩がある場合のみ近距離 Ring 1/2 左右迂回を先に試行
                            // 高崖・氷壁（footDz >= 220 UU）では迂回予算消費・繰延飢餓を避けて即座に登攀へ入る
                            if (footDz < CONFIG.detourMaxTallCliffFootDzUU &&
                                wt.timeSeconds >= entry.detourCooldownUntil &&
                                Number.isFinite(distXY) && distXY > 1.0) {
                                var elevHeading = computeDetourHeading(entry, cLoc, tLoc, moveStatus, partialPath);
                                if (elevHeading) {
                                    var elevDetourRes = probeLateralDetour(
                                        wt.world, entry, target, cLoc, tLoc, footDz,
                                        elevHeading.ux, elevHeading.uy, elevHeading.distXY,
                                        true, true, wt.timeSeconds
                                    );
                                    if (elevDetourRes.status === 'plan' &&
                                        enterCannibalLateralDetour(entry, ctrl, cLoc, elevDetourRes.plan, wt.timeSeconds)) {
                                        continue;
                                    }
                                    if (elevDetourRes.status === 'scanning' || elevDetourRes.status === 'deferred') {
                                        entry.lastProgressLoc = prevLoc;
                                        entry.lastProgressDist = prevDist;
                                        entry.nextStuckCheckAt = wt.timeSeconds;
                                        continue;
                                    }
                                }
                            }
                            var elevClimbRes = enterCannibalWallClimb(
                                wt.world, entry, ctrl, target, cLoc, tLoc,
                                targetFootZ, targetHH, footDz, hasFullControllerPath, wt.timeSeconds
                            );
                            if (elevClimbRes === -1) {
                                entry.lastProgressLoc = prevLoc;
                                entry.lastProgressDist = prevDist;
                                entry.nextStuckCheckAt = wt.timeSeconds;
                                continue;
                            }
                            if (elevClimbRes === 1) {
                                tickCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                                continue;
                            }
                            climbRejectedInTick = true;
                        } else if (moveStatus !== 3 || partialPath) {
                            // バニラ ADH_AIController::Tick の直進（bUsePathfinding=0）壁張り付きを解消し、20 m 以内可歩行経路へ復帰させる
                            issueWalkableNavMoveTo(ctrl, tLoc);
                        }
                    }

                    // 条件 B: 障害物・壁・出入口混雑で実移動 < 70 UU（船体・舷梯は迂回・跳躍・登攀ともに遮断）
                    // 低・中障害物は左右迂回を最優先し、20 m 以内可歩行経路がある場合は正規 NavMesh 移動を再発行する
                    // ※ 跳躍直後の垂直往復（同じ XY での空ジャンプ）で stuckCount がリセットされないよう XY 進捗で判定する
                    var movedXY = Math.sqrt((cLoc.x - prevLoc.x) * (cLoc.x - prevLoc.x) + (cLoc.y - prevLoc.y) * (cLoc.y - prevLoc.y));
                    var curModeStuck = (!moveCompCur.isNull() && !isPendingKill(moveCompCur))
                        ? moveCompCur.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8()
                        : 1;
                    var madeStuckProgress = (wt.timeSeconds < entry.nextVaultAt + 0.45)
                        ? (movedXY >= CONFIG.stuckMinProgressUU || (curModeStuck === 1 && zGainWin >= 55.0))
                        : (moved >= CONFIG.stuckMinProgressUU);
                    if (madeStuckProgress || targetOnShip) {
                        entry.stuckCount = 0;
                    } else {
                        if ((footDz < CONFIG.detourMaxTallCliffFootDzUU || distXY > 450.0) &&
                            wt.timeSeconds >= entry.detourCooldownUntil && Number.isFinite(distXY) && distXY > 1.0) {
                            var stuckHeading = computeDetourHeading(entry, cLoc, tLoc, moveStatus, partialPath);
                            if (stuckHeading) {
                                var stuckDetourRes = probeLateralDetour(
                                    wt.world, entry, target, cLoc, tLoc, footDz,
                                    stuckHeading.ux, stuckHeading.uy, stuckHeading.distXY,
                                    false, footDz >= CONFIG.elevatedFootDzUU, wt.timeSeconds
                                );
                                if (stuckDetourRes.status === 'plan' &&
                                    enterCannibalLateralDetour(entry, ctrl, cLoc, stuckDetourRes.plan, wt.timeSeconds)) {
                                    continue;
                                }
                                if (stuckDetourRes.status === 'scanning' || stuckDetourRes.status === 'deferred') {
                                    // レイ予算上限または 20 m 広幅走査継続中は stuckCount を増やさず次 Tick へ繰延
                                    entry.lastProgressLoc = prevLoc;
                                    entry.lastProgressDist = prevDist;
                                    entry.nextStuckCheckAt = wt.timeSeconds;
                                    continue;
                                }
                                entry.nextObstructionProbeAt = wt.timeSeconds + CONFIG.detourMissBackoffSec;
                            }
                        }

                        var nextStuckCount = entry.stuckCount + 1;
                        if (canClimbNow && !climbRejectedInTick) {
                            // 常に NavMesh 到達可能性を確認（塔・建物外壁や出入口混雑での誤飛行を防止）
                            if (walkableState === -1) {
                                walkableState = evaluateWalkableNavPriority(wt.world, entry, ctrl, cLoc, tLoc, wt.timeSeconds);
                                if (walkableState === -2) {
                                    entry.lastProgressLoc = prevLoc;
                                    entry.lastProgressDist = prevDist;
                                    entry.nextStuckCheckAt = wt.timeSeconds;
                                    continue;
                                }
                            }
                            if (walkableState === 1) {
                                // 20 m 以内に完全な可歩行 NavMesh 経路（塔の出入口・螺旋階段・坂道等）が存在:
                                // まずは bUsePathfinding=1 で正規 NavMesh 移動を再発行し、平地小段差のみ穏やかな跳躍を許可する
                                if (moveStatus !== 3 || partialPath || nextStuckCount >= 2) {
                                    issueWalkableNavMoveTo(ctrl, tLoc);
                                }
                                if (footDz < CONFIG.elevatedFootDzUU && nextStuckCount >= 2) {
                                    entry.stuckCount = nextStuckCount;
                                    triggerCannibalVault(wt.world, entry, target, cLoc, tLoc, footDz, wt.timeSeconds);
                                } else if (nextStuckCount >= 3 && footDz >= CONFIG.elevatedFootDzUU && !hasFullControllerPath) {
                                    // 開放氷壁の横で壊れた坂道 NavMesh に引っ掛かり 2.1 秒以上完全停止した場合のみ登攀を試行
                                    // （塔・密閉建物は enterCannibalWallClimb 内の isEnclosedStructureWallClimb が確実に遮断する）
                                    var fallbackClimbRes = enterCannibalWallClimb(
                                        wt.world, entry, ctrl, target, cLoc, tLoc,
                                        targetFootZ, targetHH, footDz, hasFullControllerPath, wt.timeSeconds
                                    );
                                    if (fallbackClimbRes === -1) {
                                        entry.lastProgressLoc = prevLoc;
                                        entry.lastProgressDist = prevDist;
                                        entry.nextStuckCheckAt = wt.timeSeconds;
                                        continue;
                                    }
                                    if (fallbackClimbRes === 1) {
                                        tickCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                                        continue;
                                    }
                                    if (wt.timeSeconds >= entry.climbCooldownUntil) {
                                        entry.stuckCount = nextStuckCount;
                                    }
                                } else {
                                    entry.stuckCount = nextStuckCount;
                                }
                            } else {
                                // walkableState === 0（20 m 以内の完全な可歩行 NavMesh 経路なし）
                                var physicallyStuck = (nextStuckCount >= 2);
                                var shouldClimb = (footDz >= CONFIG.elevatedFootDzUU ||
                                    physicallyStuck ||
                                    nextStuckCount >= 3 ||
                                    !triggerCannibalVault(wt.world, entry, target, cLoc, tLoc, footDz, wt.timeSeconds));
                                if (shouldClimb) {
                                    var stuckClimbRes = enterCannibalWallClimb(
                                        wt.world, entry, ctrl, target, cLoc, tLoc,
                                        targetFootZ, targetHH, footDz, hasFullControllerPath, wt.timeSeconds
                                    );
                                    if (stuckClimbRes === -1) {
                                        entry.lastProgressLoc = prevLoc;
                                        entry.lastProgressDist = prevDist;
                                        entry.nextStuckCheckAt = wt.timeSeconds;
                                        continue;
                                    }
                                    if (stuckClimbRes === 1) {
                                        tickCannibalWallClimb(wt.world, entry, ctrl, target, cLoc, tLoc, wt.timeSeconds);
                                        continue;
                                    }
                                    if (wt.timeSeconds >= entry.climbCooldownUntil) {
                                        entry.stuckCount = nextStuckCount;
                                    }
                                } else {
                                    entry.stuckCount = nextStuckCount;
                                }
                            }
                        } else if (!climbRejectedInTick || wt.timeSeconds >= entry.climbCooldownUntil) {
                            entry.stuckCount = nextStuckCount;
                        }
                    }
                }
                entry.lastFastLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
                entry.nextFastCheckAt = wt.timeSeconds + CONFIG.detourFastCheckIntervalSec;
                continue;
            }

            // ゼロトレース前置フィルタ付きの軽量閉塞検知（0.35 秒間隔: 通常走行時はレイ 0 本）
            if (wt.timeSeconds >= entry.nextFastCheckAt) {
                var prevFastLoc = entry.lastFastLoc;
                entry.lastFastLoc = { x: cLoc.x, y: cLoc.y, z: cLoc.z };
                entry.nextFastCheckAt = wt.timeSeconds + CONFIG.detourFastCheckIntervalSec;

                if (prevFastLoc &&
                    wt.timeSeconds >= entry.detourCooldownUntil &&
                    wt.timeSeconds >= entry.nextObstructionProbeAt &&
                    !moveCompCur.isNull() && !isPendingKill(moveCompCur) &&
                    moveCompCur.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 1) {
                    var targetHHFast = readActorHalfHeight(target, CONFIG.defaultTargetHalfHeightUU);
                    var footDzFast = (tLoc.z - targetHHFast) - (cLoc.z - entry.capsuleHalfHeight);
                    // 高崖・氷壁下（footDz >= 220 UU）では早期左右迂回を走らせず、直後の登攀判定へ素早く渡す
                    if (footDzFast < CONFIG.detourMaxTallCliffFootDzUU) {
                        var vxFast = moveCompCur.add(OFFSETS.UMovementComponent_Velocity).readFloat();
                        var vyFast = moveCompCur.add(OFFSETS.UMovementComponent_Velocity + 4).readFloat();
                        var speedSqFast = (Number.isFinite(vxFast) && Number.isFinite(vyFast))
                            ? (vxFast * vxFast + vyFast * vyFast)
                            : 0.0;
                        var lowSpeedLimSq = CONFIG.detourFastLowSpeedUU * CONFIG.detourFastLowSpeedUU;
                        if (speedSqFast < lowSpeedLimSq &&
                            distance3D(cLoc, prevFastLoc) < CONFIG.detourFastMinMovedUU &&
                            !isTargetOnShip(target, tLoc)) {
                            var msFast = 0;
                            var ppFast = false;
                            try { msFast = AAIController_GetMoveStatus(ctrl); } catch (eMsf) {}
                            try { ppFast = (AAIController_HasPartialPath(ctrl) & 1) !== 0; } catch (ePpf) {}
                            var fastHeading = computeDetourHeading(entry, cLoc, tLoc, msFast, ppFast);
                            if (fastHeading) {
                                var fastRes = probeLateralDetour(
                                    wt.world, entry, target, cLoc, tLoc, footDzFast,
                                    fastHeading.ux, fastHeading.uy, fastHeading.distXY,
                                    true, footDzFast >= CONFIG.elevatedFootDzUU, wt.timeSeconds
                                );
                                if (fastRes.status === 'plan' &&
                                    enterCannibalLateralDetour(entry, ctrl, cLoc, fastRes.plan, wt.timeSeconds)) {
                                    continue;
                                }
                                if (fastRes.status === 'deferred') {
                                    // 予算上限時は直前座標を保持して次 Tick へ 1 フレーム遅延する
                                    entry.lastFastLoc = prevFastLoc;
                                    entry.nextFastCheckAt = wt.timeSeconds;
                                } else if (fastRes.status === 'none') {
                                    entry.nextObstructionProbeAt = wt.timeSeconds + CONFIG.detourMissBackoffSec;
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
     * 登攀中・左右迂回中・広幅迂回走査中または完了直後猶予中の追跡食人鬼のみスタック自爆を抑止し、他はそのまま実行する。
     * @param {NativePointer} ctrlPtr - ADH_AIControllerMonster ポインタ。
     */
    function handleMonsterCharacterStuck(ctrlPtr) {
        try {
            if (ctrlPtr && !ctrlPtr.isNull() && !isPendingKill(ctrlPtr)) {
                var controlled = ctrlPtr.add(OFFSETS.ADH_AIController_ControlledCharacter).readPointer();
                var entry = getTrackedCannibal(controlled);
                if (entry) {
                    var wt = getWorldAndTime();
                    if (entry.climbPhase !== 0 || entry.detourPhase !== 0 ||
                        entry.wideDetourScan !== null || wt.timeSeconds < entry.climbProtectedUntil) {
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

    log('初期化完了（食人鬼 20m以内可歩行NavMesh優先(解除22.5m・1回/Tick+1sキャッシュ) + 最大20m左右迂回(2リング+広幅走査・12レイ/Tick) + モデル全高比例の段階的登攀(Seg=0.85H・<75度復帰・早期接地・4検査/Tick) + 2B軍艦・舷梯3層登船防止ガード + バニラThreatTable互換）');
})();
