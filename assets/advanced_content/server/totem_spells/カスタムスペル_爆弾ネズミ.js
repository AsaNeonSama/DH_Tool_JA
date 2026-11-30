/**
 * @file カスタムスペル「爆弾ネズミ（TS_BombMice_C）」実装パッチ。
 * バニラネズミ（BP_Prey_Rat）を召喚しつつ CDO を即座に野生ネズミ既定値へ復元し、
 * 純 JS 専用 AAIController による 4 段階 NavMesh 経路探索、45 m 以内の歩行可能 NavMesh 経路優先判定、
 * 78 度斜面踏破・2 段階垂直壁登攀（高崖対応）、3 層軍艦・舷梯登船防止ガード、
 * ゼロ CDO 改変の遅延爆発スポーン（Damage=7.5）、および接近 0.4 秒起爆（撃破・死亡時は非起爆解除）を行う。
 * 前提: カスタムスペル_基盤.js（globalThis.__dhTotemSpells）が先に読み込まれていること。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・オフセット・スペル定義・ネイティブ関数・状態変数・コールバック
    // ========================================================================
    var core = globalThis.__dhTotemSpells;
    if (!core) {
        return;
    }

    var moduleBase = core.moduleBase;
    var BASE_OFFSETS = core.OFFSETS;

    // 78 度可歩行斜面・75 度復帰ヒステリシス閾値および ENavigationQueryResult::Success 定数
    var WALKABLE_SLOPE_COS_78 = Math.cos(78.0 * Math.PI / 180.0);
    var WALKABLE_RECOVER_COS_75 = Math.cos(75.0 * Math.PI / 180.0);
    var NAV_QUERY_RESULT_SUCCESS = 3;
    var MAX_GANGWAY_CACHE = 2048;

    // 爆弾ネズミ（TS_BombMice）パラメータ: 召喚ネズミ移動物理 + 純 JS 専用 NavMesh 経路探索 + 軍艦ガード
    var CONFIG = {
        bombMiceCooldownSec: 300.0,
        bombMiceDurationSec: 300.0,
        bombMiceSummonRetrySec: 0.4,
        bombMiceCountByTier: { 2: 7, 3: 10, 4: 13 },
        bombMiceMaxHealth: 5.0,
        bombMiceSpeed: 650.0,
        bombMiceSwimSpeed: 700.0,
        bombMiceWalkableFloorAngle: 78.0,
        bombMiceMaxStepHeight: 65.0,
        bombMiceMaxAcceleration: 2400.0,
        bombMiceTurnRateYaw: 540.0,
        bombMiceMaxSwimDepth: 5.0,
        bombMiceStuckSpeed: 100.0,
        bombMiceNativeStuckJumpSec: 1.2,
        bombMiceJumpZVelocity: 420.0,
        bombMiceVaultVelZ: 510.0,
        bombMiceVaultVelXY: 400.0,
        bombMiceVaultCooldownSec: 1.1,
        bombMiceAcceptanceRadiusUU: 50.0,
        bombMiceRepathIntervalSec: 0.45,
        bombMiceCloseRepathIntervalSec: 0.25,
        bombMiceCloseRangeUU: 800.0,
        bombMiceIdleRepathCooldownSec: 0.20,
        bombMiceTargetMoveRepathUU: 120.0,
        bombMiceTargetSwitchHysteresisUU: 300.0,
        bombMiceNavProjectExtentXY: 500.0,
        bombMiceNavProjectExtentZ: 600.0,
        bombMiceNavReachableRadiusUU: 900.0,
        bombMiceDirectFallbackMaxDistUU: 1500.0,
        bombMiceStuckCheckIntervalSec: 0.65,
        bombMiceStuckMinProgressUU: 70.0,
        bombMiceWallClimbExemptDistUU: 160.0,
        bombMiceWalkableNavMaxDistUU: 4500.0,
        bombMiceElevatedDzUU: 95.0,
        bombMiceElevatedMaxXyUU: 2200.0,
        bombMiceCloseWallXyUU: 900.0,
        bombMiceMinCloseProgressUU: 90.0,
        bombMiceMinZProgressUU: 45.0,
        bombMiceClimbFlySpeed: 900.0,
        bombMiceClimbVelZ: 520.0,
        bombMiceClimbVelXY: 230.0,
        bombMiceClimbBackoffVelXY: 220.0,
        bombMiceClimbBackoffVelZ: 280.0,
        bombMiceClimbBackoffSec: 0.30,
        bombMiceClimbNoZMaxCount: 6,
        bombMiceCrestVelXY: 520.0,
        bombMiceCrestVelZ: -40.0,
        bombMiceCrestDurationSec: 0.42,
        bombMiceClimbTopMarginUU: 35.0,
        bombMiceClimbMinClearanceUU: 150.0,
        bombMiceClimbMaxDurationSec: 18.0,
        bombMiceClimbMaxZGainUU: 6500.0,
        bombMiceClimbCooldownSec: 0.85,
        bombMiceSlopeRecoverGraceSec: 0.30,
        bombMiceSlopeRecoverMinZGainUU: 35.0,
        bombMiceSlopeCheckIntervalSec: 0.12,
        bombMiceSlopeRecoverMaxFloorDistUU: 38.0,
        bombMiceSlopeRecoverHitsNeeded: 2,
        shipBroadphaseRadiusUU: 3600.0,
        shipObbMinX: -2580.0,
        shipObbMaxX: 2060.0,
        shipObbMinY: -530.0,
        shipObbMaxY: 530.0,
        shipObbMinZ: -350.0,
        shipObbMaxZ: 3700.0,
        shipForwardTraceDistUU: 220.0,
        shipMidClimbTraceIntervalSec: 0.15,
        bombMiceDetourRadiusUU: 450.0,
        bombMiceDetourDurationSec: 0.85,
        bombMiceTriggerRadiusUU: 200.0,
        bombMiceFuseSec: 0.4,
        bombMiceExplosionDamage: 7.5,
        bombMiceExplosionInnerRadius: 150.0,
        bombMiceExplosionOuterRadius: 1000.0
    };

    // 爆弾ネズミ専用 RVA（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        FCollisionResponseParams_DefaultResponseParam: 0x46C6EA8,
        ADH_Warship_GetPrivateStaticClass: 0xF05BF0,
        UDH_GameplayStatics_GetWarship: 0xE91C00,
        AActor_K2_SetActorRotation: 0x22E1260,
        ADH_Character_IsAlive: 0xD5C850,
        ADH_AnimalCharacter_TakeDamage: 0xD73410,
        ADH_AnimalCharacter_Destroyed: 0xD4FDA0,
        UDH_TotemSpell_Summoning_SpawnAI: 0xE84190,
        AAIController_GetPrivateStaticClass: 0x2DE69C0,
        AAIController_MoveToActor: 0x2D70720,
        AAIController_MoveToLocation: 0x2D708B0,
        AAIController_StopMovement: 0x2D7A130,
        AAIController_GetMoveStatus: 0x2D6BFB0,
        AAIController_HasPartialPath: 0x2D6D670,
        UNavigationSystemV1_GetPathLength: 0x2C8E320,
        UNavigationSystemV1_K2_ProjectPointToNavigation: 0x2C91A40,
        UNavigationSystemV1_K2_GetRandomReachablePointInRadius: 0x2C91890,
        ADH_Character_SetShouldRun: 0xD71200,
        ADH_AnimalCharacter_SetTargetCharacter: 0xD71930,
        UCharacterMovementComponent_SetMovementMode: 0x242D7D0,
        UCharacterMovementComponent_SetWalkableFloorAngle: 0x242E4E0,
        UCharacterMovementComponent_IsWalkable: 0x241D1E0,
        UCharacterMovementComponent_K2_FindFloor: 0x241D5A0,
        FCollisionQueryParams_Ctor: 0x23C7DE0,
        FCollisionQueryParams_AddIgnoredActor: 0x23CA2D0,
        UWorld_LineTraceSingleByChannel: 0x2400340,
        IDH_AITarget_Execute_IsAITargetable: 0xE9AC00,
        UGameplayStatics_BeginDeferredActorSpawnFromClass: 0x25570C0,
        UGameplayStatics_FinishSpawningActor: 0x255FCF0,
        UWorld_DestroyActor: 0x2616240
    };

    // 爆弾ネズミ専用構造体オフセット
    var OFFSETS = {
        FDamageEvent_DamageTypeClass: 0x08,

        AActor_Instigator: 0x118,
        UActorComponent_OwnerPrivate: 0xA0,
        USceneComponent_AttachParent: 0xC0,
        USceneComponent_ComponentToWorldQuat: 0x1C0,
        USceneComponent_ComponentToWorldScale: 0x1E0,
        UStaticMeshComponent_StaticMesh: 0x488,

        ACharacter_CharacterMovement: 0x288,
        ACharacter_BasedMovement: 0x298,
        FHitResult_Distance: 0x0C,
        FHitResult_ImpactNormal: 0x34,
        FHitResult_Actor: 0x6C,
        FHitResult_Component: 0x74,
        FFindFloorResult_FloorDist: 0x04,
        FFindFloorResult_HitNormalZ: 0x48,
        FFindFloorResult_HitActor: 0x78,
        FFindFloorResult_HitComponent: 0x80,
        UMovementComponent_Velocity: 0xC4,
        UNavMovementComponent_NavAgentProps_Flags: 0xF0,
        UNavMovementComponent_Flags: 0x124,
        UNavMovementComponent_MovementState: 0x125,
        UCharacterMovementComponent_MaxStepHeight: 0x154,
        UCharacterMovementComponent_JumpZVelocity: 0x158,
        UCharacterMovementComponent_WalkableFloorAngle: 0x160,
        UCharacterMovementComponent_WalkableFloorZ: 0x164,
        UCharacterMovementComponent_MovementMode: 0x168,
        UCharacterMovementComponent_MaxWalkSpeed: 0x18C,
        UCharacterMovementComponent_MaxWalkSpeedCrouched: 0x190,
        UCharacterMovementComponent_MaxSwimSpeed: 0x194,
        UCharacterMovementComponent_MaxFlySpeed: 0x198,
        UCharacterMovementComponent_MaxAcceleration: 0x1A0,
        UCharacterMovementComponent_BrakingDecelerationFlying: 0x1C0,
        UCharacterMovementComponent_RotationRate: 0x1E4,
        UCharacterMovementComponent_OrientFlags: 0x1F0,
        UDH_CharacterMovementComponent_AutoTreadDepthSpeed: 0xB30,
        UDH_CharacterMovementComponent_bCanMoveUnderWater: 0xB34,
        UDH_CharacterMovementComponent_bAutoStepUpOutOfWater: 0xB35,
        UDH_CharacterMovementComponent_bAlwaysAutoStepOutOfWater: 0xB36,
        UDH_CharacterMovementComponent_MaxSwimDepth: 0xB38,

        APawn_AutoPossessAI: 0x231,
        APawn_AIControllerClass: 0x238,

        ADH_Character_IdleSpeed: 0x6F0,
        ADH_Character_RunSpeed: 0x6F4,
        ADH_Character_MaximumHealth: 0x7E0,
        ADH_Character_bShouldRun: 0x940,
        ADH_Character_CurrentHealth: 0x94C,
        ADH_Character_TeamID: 0x955,
        ADH_AnimalCharacter_StuckSpeed: 0x9B0,
        ADH_AnimalCharacter_StuckTime: 0x9B4,
        ADH_AnimalCharacter_StuckTimer: 0xA4C,

        ADH_ExplosionActor_Damage: 0x228,
        ADH_ExplosionActor_bDamageOnSpawn: 0x230,
        ADH_ExplosionActor_DamageType: 0x238,
        ADH_ExplosionActor_OuterRadius: 0x240,
        ADH_ExplosionActor_InnerRadius: 0x254,

        ADH_GameState_Warship: 0x2B0,
        ADH_HumanCharacter_ShipBase: 0x9F8,

        UDH_TotemSpell_Summoning_AISpawnQuery: 0x138,
        UDH_TotemSpell_Summoning_AIFallbackQuery: 0x140,
        UDH_TotemSpell_Summoning_SummonedAIClasses: 0x148,
        UDH_TotemSpell_Summoning_AIControllerClass: 0x158,
        UDH_TotemSpell_Summoning_SummonedAICount: 0x160,
        UDH_TotemSpell_Summoning_SummonRetryTime: 0x1B0,
        UDH_TotemSpell_Summoning_SummonedAIs: 0x1B8,
        UDH_TotemSpell_Summoning_CurrentCastingTarget: 0x1C8
    };

    var VANILLA_PATHS = {
        TS_CannibalAttack: '/Game/Blueprints/Game/Totems/TS_CannibalAttack.TS_CannibalAttack_C',
        BP_Prey_Rat: '/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C',
        BP_Explosion_Gunpowder_OffShip: '/Game/Blueprints/Game/BP_Explosion_Gunpowder_OffShip.BP_Explosion_Gunpowder_OffShip_C',
        DT_CannibalBite: '/Game/Blueprints/Game/DamageTypes/DT_CannibalBite.DT_CannibalBite_C'
    };

    // ThrallSpells[5] 定義（クライアント BP_DreadGameInstance と一致）
    var SPELL_SPEC = {
        orderIndex: 0,
        packagePath: '/Game/Mods/TotemSpells/BombMice/TS_BombMice',
        className: 'TS_BombMice_C',
        isSummoning: true,
        friendlyName: '爆弾ネズミ',
        description: '近づくと爆発するネズミの群れを召喚する',
        onlineCode: 'BombMice',
        targetingType: 1, // 対象指定型（STS_TARGET）
        cooldownTime: CONFIG.bombMiceCooldownSec,
        durationMap: { 1: 0.0, 2: CONFIG.bombMiceDurationSec, 3: CONFIG.bombMiceDurationSec, 4: CONFIG.bombMiceDurationSec },
        allowCorpse: 0,
        allowDoppelganger: 0
    };

    // グローバルポインタ・ネイティブ関数バインディング
    var defaultResponseParamPtr = moduleBase.add(RVA.FCollisionResponseParams_DefaultResponseParam);
    var ADH_Warship_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_Warship_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UDH_GameplayStatics_GetWarship = new NativeFunction(moduleBase.add(RVA.UDH_GameplayStatics_GetWarship), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_K2_SetActorRotation = new NativeFunction(moduleBase.add(RVA.AActor_K2_SetActorRotation), 'uint8', ['pointer', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Character_IsAlive = new NativeFunction(moduleBase.add(RVA.ADH_Character_IsAlive), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.AAIController_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_MoveToActor = new NativeFunction(moduleBase.add(RVA.AAIController_MoveToActor), 'uint8', ['pointer', 'pointer', 'float', 'uint8', 'uint8', 'uint8', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_MoveToLocation = new NativeFunction(moduleBase.add(RVA.AAIController_MoveToLocation), 'uint8', ['pointer', 'pointer', 'float', 'uint8', 'uint8', 'uint8', 'uint8', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_StopMovement = new NativeFunction(moduleBase.add(RVA.AAIController_StopMovement), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_GetMoveStatus = new NativeFunction(moduleBase.add(RVA.AAIController_GetMoveStatus), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_HasPartialPath = new NativeFunction(moduleBase.add(RVA.AAIController_HasPartialPath), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    // 静的 NavMesh 経路長照会（UNavigationSystemV1::GetPathLength: WorldContext, Start&, End&, OutLen&, NavData, FilterClass）
    var UNavigationSystemV1_GetPathLength = new NativeFunction(moduleBase.add(RVA.UNavigationSystemV1_GetPathLength), 'int32', ['pointer', 'pointer', 'pointer', 'pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UNavigationSystemV1_K2_ProjectPointToNavigation = new NativeFunction(moduleBase.add(RVA.UNavigationSystemV1_K2_ProjectPointToNavigation), 'uint8', ['pointer', 'pointer', 'pointer', 'pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UNavigationSystemV1_K2_GetRandomReachablePointInRadius = new NativeFunction(moduleBase.add(RVA.UNavigationSystemV1_K2_GetRandomReachablePointInRadius), 'uint8', ['pointer', 'pointer', 'pointer', 'float', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Character_SetShouldRun = new NativeFunction(moduleBase.add(RVA.ADH_Character_SetShouldRun), 'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_AnimalCharacter_SetTargetCharacter = new NativeFunction(moduleBase.add(RVA.ADH_AnimalCharacter_SetTargetCharacter), 'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UCharacterMovementComponent_SetMovementMode = new NativeFunction(moduleBase.add(RVA.UCharacterMovementComponent_SetMovementMode), 'void', ['pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var UCharacterMovementComponent_SetWalkableFloorAngle = new NativeFunction(moduleBase.add(RVA.UCharacterMovementComponent_SetWalkableFloorAngle), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var UCharacterMovementComponent_K2_FindFloor = new NativeFunction(moduleBase.add(RVA.UCharacterMovementComponent_K2_FindFloor), 'void', ['pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FCollisionQueryParams_Ctor = new NativeFunction(moduleBase.add(RVA.FCollisionQueryParams_Ctor), 'pointer', ['pointer', 'uint64', 'pointer', 'uint8', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FCollisionQueryParams_AddIgnoredActor = new NativeFunction(moduleBase.add(RVA.FCollisionQueryParams_AddIgnoredActor), 'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UWorld_LineTraceSingleByChannel = new NativeFunction(moduleBase.add(RVA.UWorld_LineTraceSingleByChannel), 'uint8', ['pointer', 'pointer', 'pointer', 'pointer', 'uint32', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var IDH_AITarget_Execute_IsAITargetable = new NativeFunction(moduleBase.add(RVA.IDH_AITarget_Execute_IsAITargetable), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UGameplayStatics_BeginDeferredActorSpawnFromClass = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_BeginDeferredActorSpawnFromClass), 'pointer', ['pointer', 'pointer', 'pointer', 'uint8', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UGameplayStatics_FinishSpawningActor = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_FinishSpawningActor), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UWorld_DestroyActor = new NativeFunction(moduleBase.add(RVA.UWorld_DestroyActor), 'uint8', ['pointer', 'pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });

    // ゲームスレッド専用の再利用作業バッファ（毎フレームのヒープ確保を排除）
    var navPointBuf = Memory.alloc(16);
    var navOutBuf = Memory.alloc(16);
    var navExtentBuf = Memory.alloc(16);
    var navPathStartBuf = Memory.alloc(16);
    var navPathEndBuf = Memory.alloc(16);
    var navPathLenBuf = Memory.alloc(8);
    var rotatorBuf = Memory.alloc(16);
    var traceStartBuf = Memory.alloc(16);
    var traceEndBuf = Memory.alloc(16);
    var traceHitBuf = Memory.alloc(0xA0);
    var queryParamsBuf = Memory.alloc(0x80);
    var floorLocBuf = Memory.alloc(16);
    var floorResultBuf = Memory.alloc(0xA0);
    var zeroHitBytes = new Array(0xA0);
    for (var zhi = 0; zhi < 0xA0; zhi++) {
        zeroHitBytes[zhi] = 0;
    }

    // UClass キャッシュ・爆弾ネズミ管理テーブル・軍艦キャッシュ
    var cachedClasses = {
        bpPreyRat: ptr(0),
        bpExplosion: ptr(0),
        dtCannibalBite: ptr(0),
        aiController: ptr(0),
        warship: ptr(0)
    };

    var activeBombMiceSpells = new Map();
    var trackedBombMice = new Map();
    var trackedBombMouseMoveComps = new Map();
    var finishedBombMouseIds = new Set();
    var wildRatCdoDefaults = null;
    var ratCdoSwapDepth = 0;
    var inBombMouseDetonation = 0;
    var pendingBombMouseDetonations = [];
    var pendingDestroyControllers = [];
    var gangwayCache = new Map();
    var shipCache = {
        warship: ptr(0),
        valid: false,
        qx: 0.0, qy: 0.0, qz: 0.0, qw: 1.0,
        tx: 0.0, ty: 0.0, tz: 0.0,
        sx: 1.0, sy: 1.0, sz: 1.0
    };

    // replaceFast 退避先の元関数ラッパーおよび常駐 NativeCallback
    var origAnimalTakeDamage = null;
    var animalTakeDamageCb = new NativeCallback(handleAnimalTakeDamage, 'float', ['pointer', 'float', 'pointer', 'pointer', 'pointer'], 'win64');
    var pinnedCallbacks = [animalTakeDamageCb];

    // ========================================================================
    // 2. 軍艦ガード・NavMesh 経路探索・垂直壁登攀・起爆制御・専用フックハンドラ
    // ========================================================================

    /**
     * ADH_Warship の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_Warship の UClass ポインタ。
     */
    function getWarshipClass() {
        if (cachedClasses.warship.isNull()) {
            cachedClasses.warship = ADH_Warship_GetPrivateStaticClass();
        }
        return cachedClasses.warship;
    }

    /**
     * AAIController の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} AAIController の UClass ポインタ。
     */
    function getAiControllerClass() {
        if (cachedClasses.aiController.isNull()) {
            cachedClasses.aiController = AAIController_GetPrivateStaticClass();
        }
        return cachedClasses.aiController;
    }

    /**
     * 爆弾ネズミ起爆用の BP_Explosion_Gunpowder_OffShip_C クラスを取得する。
     * @returns {NativePointer} 爆発アクター UClass ポインタ。
     */
    function getBpExplosionClass() {
        if (cachedClasses.bpExplosion.isNull()) {
            cachedClasses.bpExplosion = core.loadVanillaClass(VANILLA_PATHS.BP_Explosion_Gunpowder_OffShip);
        }
        return cachedClasses.bpExplosion;
    }

    /**
     * 爆弾ネズミ同士の連鎖防止用ダメージ種別 DT_CannibalBite_C を取得する。
     * @returns {NativePointer} ダメージ種別 UClass ポインタ。
     */
    function getDtCannibalBiteClass() {
        if (cachedClasses.dtCannibalBite.isNull()) {
            cachedClasses.dtCannibalBite = core.loadVanillaClass(VANILLA_PATHS.DT_CannibalBite);
        }
        return cachedClasses.dtCannibalBite;
    }

    /**
     * 直立姿勢（Pitch=0, Roll=0）を維持したまま水平方向ベクトルへ Yaw のみ回転させる。
     * @param {NativePointer} actorPtr - 対象 AActor ポインタ。
     * @param {number} dx - 目標方向 X 成分。
     * @param {number} dy - 目標方向 Y 成分。
     */
    function setActorYawUpright(actorPtr, dx, dy) {
        if (!actorPtr || actorPtr.isNull() || core.isPendingKill(actorPtr)) {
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
     * GameState から軍艦（ADH_Warship）の最新ワールド変換をキャッシュする。
     * @param {NativePointer} gsPtr - ADH_GameState ポインタ。
     */
    function updateWarshipCache(gsPtr) {
        shipCache.valid = false;
        shipCache.warship = ptr(0);
        if (!gsPtr || gsPtr.isNull() || core.isPendingKill(gsPtr)) {
            return;
        }
        try {
            var ship = gsPtr.add(OFFSETS.ADH_GameState_Warship).readPointer();
            if (ship.isNull() || core.isPendingKill(ship)) {
                ship = UDH_GameplayStatics_GetWarship(gsPtr);
            }
            if (!ship || ship.isNull() || core.isPendingKill(ship)) {
                return;
            }
            var root = ship.add(BASE_OFFSETS.AActor_RootComponent).readPointer();
            if (root.isNull() || core.isPendingKill(root)) {
                return;
            }
            var qx = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat).readFloat();
            var qy = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 4).readFloat();
            var qz = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 8).readFloat();
            var qw = root.add(OFFSETS.USceneComponent_ComponentToWorldQuat + 12).readFloat();
            var tx = root.add(BASE_OFFSETS.USceneComponent_ComponentToWorldTrans).readFloat();
            var ty = root.add(BASE_OFFSETS.USceneComponent_ComponentToWorldTrans + 4).readFloat();
            var tz = root.add(BASE_OFFSETS.USceneComponent_ComponentToWorldTrans + 8).readFloat();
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
     * @returns {boolean} 広域判定半径内であれば true。
     */
    function isNearShipBroadphase(loc) {
        if (!shipCache.valid || !loc) {
            return false;
        }
        return Math.abs(loc.x - shipCache.tx) <= CONFIG.shipBroadphaseRadiusUU &&
               Math.abs(loc.y - shipCache.ty) <= CONFIG.shipBroadphaseRadiusUU;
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
     * 指定座標がパディング付き軍艦 OBB 内に含まれるか判定する。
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
            var nm = core.readObjectName(objPtr);
            if (nm && nm.toLowerCase().indexOf('gangway') !== -1) {
                result = true;
            } else if (isComp) {
                var clsName = core.readObjectClassName(objPtr);
                if (clsName && clsName.indexOf('StaticMeshComponent') !== -1) {
                    var sm = objPtr.add(OFFSETS.UStaticMeshComponent_StaticMesh).readPointer();
                    if (!sm.isNull() && !core.isPendingKill(sm)) {
                        var smName = core.readObjectName(sm);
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
     * ヒットしたアクター・コンポーネント（およびアタッチ親チェーン）が軍艦または舷梯に属するか判定する。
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
            if (core.isA(cur, shipCls)) {
                return true;
            }
            if (hop === 0 && isGangwayObjectCached(cur, false)) {
                return true;
            }
            try {
                var root = cur.add(BASE_OFFSETS.AActor_RootComponent).readPointer();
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
                    if ((shipCache.valid && compOwner.equals(shipCache.warship)) || core.isA(compOwner, shipCls)) {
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
        if (!charPtr || charPtr.isNull() || core.isPendingKill(charPtr)) {
            return false;
        }
        try {
            var baseComp = charPtr.add(OFFSETS.ACharacter_BasedMovement).readPointer();
            if (!baseComp.isNull() && !core.isPendingKill(baseComp)) {
                var baseOwner = baseComp.add(OFFSETS.UActorComponent_OwnerPrivate).readPointer();
                if (isWarshipOrGangwayActor(baseOwner, baseComp)) {
                    return true;
                }
            }
        } catch (e) {}
        return false;
    }

    /**
     * 追跡ターゲットが現在軍艦上にいるか判定する。
     * @param {NativePointer} targetPtr - ターゲット ACharacter ポインタ。
     * @param {{x: number, y: number, z: number}|null} targetLoc - ターゲットのワールド座標。
     * @returns {boolean} 船上にいれば true。
     */
    function isTargetOnShip(targetPtr, targetLoc) {
        if (!targetPtr || targetPtr.isNull() || core.isPendingKill(targetPtr)) {
            return false;
        }
        try {
            if (core.isA(targetPtr, core.getHumanClass())) {
                var sb = targetPtr.add(OFFSETS.ADH_HumanCharacter_ShipBase).readPointer();
                if (!sb.isNull() && !core.isPendingKill(sb)) {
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
     * 爆弾ネズミ個体が軍艦上に存在するか判定する。
     * @param {NativePointer} ratPtr - 爆弾ネズミポーンポインタ。
     * @param {{x: number, y: number, z: number}|null} ratLoc - 爆弾ネズミのワールド座標。
     * @returns {boolean} 船上にいれば true。
     */
    function isBombMouseOnShip(ratPtr, ratLoc) {
        if (isCharacterBasedOnShip(ratPtr)) {
            return true;
        }
        return isPointInShipOBB(ratLoc, -25.0, 0.0);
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
            if (ignoreB && !ignoreB.isNull() && !core.isPendingKill(ignoreB)) {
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
            var hitActor = core.resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Actor));
            var hitComp = core.resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Component));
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
     * 爆弾ネズミの前方 3 高度へレイを飛ばし、軍艦・舷梯または 78 度以上の急壁の有無を調査する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} ratPtr - 爆弾ネズミポインタ。
     * @param {NativePointer} targetPtr - 除外ターゲットポインタ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 基準座標。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} maxDist - 探索距離（UU）。
     * @returns {{hitAny: boolean, hitShip: boolean, hitSteepWall: boolean}} 前方探査結果。
     */
    function probeBombMouseForwardWall(worldPtr, ratPtr, targetPtr, fromLoc, ux, uy, maxDist) {
        var res = { hitAny: false, hitShip: false, hitSteepWall: false };
        if (!worldPtr || worldPtr.isNull() || !fromLoc) {
            return res;
        }
        var heights = [15.0, 55.0, 95.0];
        for (var i = 0; i < heights.length; i++) {
            var z = fromLoc.z + heights[i];
            var r = traceSinglePawnRay(
                worldPtr, ratPtr, targetPtr,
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
     * 爆弾ネズミの軍艦・舷梯に対する跳躍・登攀を遮断すべきか判定する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @returns {boolean} 軍艦・舷梯ガードにより遮断すべきなら true。
     */
    function isBombMouseShipClimbBlocked(worldPtr, mEntry, targetPtr, ratLoc, targetLoc) {
        if (isTargetOnShip(targetPtr, targetLoc)) {
            return true;
        }
        if (isBombMouseOnShip(mEntry.rat, ratLoc) || isPointInShipOBB(ratLoc, 55.0, 20.0)) {
            return true;
        }
        var dx = targetLoc.x - ratLoc.x;
        var dy = targetLoc.y - ratLoc.y;
        var horiz = Math.sqrt(dx * dx + dy * dy);
        if (Number.isFinite(horiz) && horiz > 1.0 && (isNearShipBroadphase(ratLoc) || isNearShipBroadphase(targetLoc))) {
            var probe = probeBombMouseForwardWall(worldPtr, mEntry.rat, targetPtr, ratLoc, dx / horiz, dy / horiz, CONFIG.shipForwardTraceDistUU);
            if (probe.hitShip) {
                return true;
            }
        }
        return false;
    }

    /**
     * 爆弾ネズミエントリに紐づく CharacterMovementComponent 逆引き登録を解除する。
     * @param {Object|null} entry - 爆弾ネズミ追跡エントリ。
     */
    function cleanupBombMouseMoveComp(entry) {
        if (entry && entry.moveCompKey) {
            trackedBombMouseMoveComps.delete(entry.moveCompKey);
        }
    }

    /**
     * 座標オブジェクトをネイティブ FVector（12 バイト）バッファへ書き込む。
     * @param {NativePointer} buf - 書き込み先バッファ。
     * @param {{x: number, y: number, z: number}} loc - 座標オブジェクト。
     */
    function writeFVector(buf, loc) {
        buf.writeFloat(loc.x);
        buf.add(4).writeFloat(loc.y);
        buf.add(8).writeFloat(loc.z);
    }

    /**
     * ネイティブ FVector（12 バイト）バッファから座標オブジェクトを読み取る。
     * @param {NativePointer} buf - 読み取り元バッファ。
     * @returns {{x: number, y: number, z: number}|null} 有効な座標、非有限値を含む場合は null。
     */
    function readFVector(buf) {
        var x = buf.readFloat();
        var y = buf.add(4).readFloat();
        var z = buf.add(8).readFloat();
        if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) {
            return null;
        }
        return { x: x, y: y, z: z };
    }

    /**
     * IDH_AITarget インターフェースで対象アクターが AI 標的可能か判定する。
     * @param {NativePointer} actorPtr - 判定対象アクターポインタ。
     * @returns {boolean} 標的可能であれば true。
     */
    function isActorAITargetable(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || core.isPendingKill(actorPtr)) {
            return false;
        }
        try {
            return (IDH_AITarget_Execute_IsAITargetable(actorPtr) & 1) !== 0;
        } catch (e) {
            return true;
        }
    }

    /**
     * 対象アクターが生存中の非傀儡（探検家側）人間キャラクターか判定する。
     * @param {NativePointer} actorPtr - 判定対象アクターポインタ。
     * @returns {boolean} 生存中の探検家であれば true。
     */
    function isLivingNonThrallHuman(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || core.isPendingKill(actorPtr)) {
            return false;
        }
        if (!core.isHumanAlive(actorPtr)) {
            return false;
        }
        var ps = core.resolvePlayerStateFromActor(actorPtr);
        if (!ps.isNull() && !core.isPendingKill(ps)) {
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
                return false;
            }
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                return false;
            }
        }
        return true;
    }

    /**
     * 爆弾ネズミの追跡対象となる生存探検家（実プレイヤーおよびコンソール召喚海兵含む）を重複なく収集する。
     * @returns {Array<{human: NativePointer, key: string, loc: {x: number, y: number, z: number}, targetable: boolean}>} 候補一覧。
     */
    function collectLivingExplorerTargets() {
        var targets = [];
        var seen = new Set();

        /**
         * 候補アクターを生存・非傀儡・重複検証の上で収集リストへ追加する。
         * @param {NativePointer} humanPtr - 候補人間キャラクターポインタ。
         */
        function pushCandidate(humanPtr) {
            if (!isLivingNonThrallHuman(humanPtr)) {
                return;
            }
            var hk = humanPtr.toString();
            if (seen.has(hk)) {
                return;
            }
            var loc = core.getActorLocation(humanPtr);
            if (!loc) {
                return;
            }
            seen.add(hk);
            targets.push({
                human: humanPtr,
                key: hk,
                loc: loc,
                targetable: isActorAITargetable(humanPtr)
            });
        }

        // 1) 実プレイヤーの非傀儡探検家
        var allPS = core.getAllPlayerStates();
        for (var p = 0; p < allPS.length; p++) {
            var ps = allPS[p];
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
                continue;
            }
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                continue;
            }
            pushCandidate(core.getHumanFromPlayerState(ps));
        }

        // 2) アクティブ呪文の CurrentCastingTarget（コンソール召喚した海兵等も追尾・起爆対象に含める）
        activeBombMiceSpells.forEach(function (sEntry) {
            if (!sEntry || !sEntry.spell || sEntry.spell.isNull() || core.isPendingKill(sEntry.spell)) {
                return;
            }
            pushCandidate(sEntry.spell.add(OFFSETS.UDH_TotemSpell_Summoning_CurrentCastingTarget).readPointer());
        });

        // 3) 追跡中ネズミが保持する優先・現在ターゲット（AAIController 構造体サイズ超過読み出し回避）
        trackedBombMice.forEach(function (mEntry) {
            if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || core.isPendingKill(mEntry.rat)) {
                return;
            }
            if (mEntry.currentTarget && !mEntry.currentTarget.isNull()) {
                pushCandidate(mEntry.currentTarget);
            }
            if (mEntry.preferredTarget && !mEntry.preferredTarget.isNull()) {
                pushCandidate(mEntry.preferredTarget);
            }
        });

        return targets;
    }

    /**
     * 収集済み探検家一覧から AI 標的可能優先の候補プールを構築する。
     * @param {Array<Object>} explorers - 生存探検家一覧。
     * @returns {Array<Object>} 優先ターゲット候補配列。
     */
    function buildTargetableExplorerPool(explorers) {
        if (!explorers || explorers.length === 0) {
            return [];
        }
        var pool = [];
        for (var i = 0; i < explorers.length; i++) {
            if (explorers[i].targetable) {
                pool.push(explorers[i]);
            }
        }
        return pool.length > 0 ? pool : explorers;
    }

    /**
     * 爆弾ネズミ個体の現在位置から最適な追跡ターゲットをヒステリシス付きで選定する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {{x: number, y: number, z: number}|null} ratLoc - 爆弾ネズミの座標。
     * @param {Array<Object>} targetPool - buildTargetableExplorerPool 済みの候補配列。
     * @returns {Object|null} 選定されたターゲットエントリ。
     */
    function selectBestBombMouseTarget(mEntry, ratLoc, targetPool) {
        if (!targetPool || targetPool.length === 0) {
            return null;
        }
        if (!ratLoc) {
            return targetPool[0];
        }

        var curKey = (mEntry.currentTarget && !mEntry.currentTarget.isNull() && !core.isPendingKill(mEntry.currentTarget))
            ? mEntry.currentTarget.toString() : '';
        var best = null;
        var bestDist = Infinity;
        var curEntry = null;
        var curDist = Infinity;

        for (var j = 0; j < targetPool.length; j++) {
            var cand = targetPool[j];
            var d = core.distance3D(ratLoc, cand.loc);
            if (d < bestDist) {
                bestDist = d;
                best = cand;
            }
            if (curKey && cand.key === curKey) {
                curEntry = cand;
                curDist = d;
            }
        }

        // 軽微なヒステリシス（300 UU）で等距離の 2 名間での往復振動を防ぎつつ、より近い対象へ切替
        if (curEntry && curDist <= bestDist + CONFIG.bombMiceTargetSwitchHysteresisUU) {
            return curEntry;
        }
        return best;
    }

    /**
     * 破棄済み爆弾ネズミに紐づいていた専用 AAIController を次 Tick での遅延破棄キューへ追加する。
     * @param {NativePointer} ctrlPtr - 回収対象の AAIController ポインタ。
     */
    function scheduleBombMouseControllerCleanup(ctrlPtr) {
        if (!ctrlPtr || ctrlPtr.isNull()) {
            return;
        }
        pendingDestroyControllers.push(ctrlPtr);
    }

    /**
     * 遅延破棄キューに積まれた爆弾ネズミ専用 AAIController を安全に停止・破棄する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     */
    function drainPendingDestroyControllers(worldPtr) {
        if (!worldPtr || worldPtr.isNull() || pendingDestroyControllers.length === 0) {
            return;
        }
        var list = pendingDestroyControllers;
        pendingDestroyControllers = [];
        for (var i = 0; i < list.length; i++) {
            var ctrl = list[i];
            try {
                if (!ctrl || ctrl.isNull() || core.isPendingKill(ctrl)) {
                    continue;
                }
                if (core.readObjectClassName(ctrl) !== 'AIController') {
                    continue;
                }
                try { AAIController_StopMovement(ctrl); } catch (e1) {}
                UWorld_DestroyActor(worldPtr, ctrl, 0, 1);
            } catch (e2) {}
        }
    }

    /**
     * 急斜面・岩段差を乗り越えるため、通常歩行中の爆弾ネズミを目標方向へ斜め上方に跳躍させる（船体は遮断）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 跳躍を発動した場合は true。
     */
    function triggerBombMouseVault(worldPtr, mEntry, targetPtr, ratLoc, targetLoc, nowTimeSec) {
        if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || core.isPendingKill(mEntry.rat)) {
            return false;
        }
        if (nowTimeSec < (mEntry.nextVaultAt || 0.0)) {
            return false;
        }
        if (isBombMouseShipClimbBlocked(worldPtr, mEntry, targetPtr, ratLoc, targetLoc)) {
            return false;
        }
        try {
            var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
            if (moveComp.isNull() || core.isPendingKill(moveComp)) {
                return false;
            }
            // MOVE_Walking(1) のときのみ安全に跳躍を発動（空中連打・水中誤発火を防止）
            if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() !== 1) {
                return false;
            }
            var curVelX = moveComp.add(OFFSETS.UMovementComponent_Velocity).readFloat();
            var curVelY = moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).readFloat();
            var curVelZ = moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).readFloat();
            var nextVelX = Number.isFinite(curVelX) ? curVelX : 0.0;
            var nextVelY = Number.isFinite(curVelY) ? curVelY : 0.0;
            if (ratLoc && targetLoc) {
                var dx = targetLoc.x - ratLoc.x;
                var dy = targetLoc.y - ratLoc.y;
                var horiz = Math.sqrt(dx * dx + dy * dy);
                if (Number.isFinite(horiz) && horiz > 1.0) {
                    nextVelX = (dx / horiz) * CONFIG.bombMiceVaultVelXY;
                    nextVelY = (dy / horiz) * CONFIG.bombMiceVaultVelXY;
                }
            }
            var nextVelZ = Number.isFinite(curVelZ)
                ? Math.max(curVelZ, CONFIG.bombMiceVaultVelZ)
                : CONFIG.bombMiceVaultVelZ;
            moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(nextVelX);
            moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(nextVelY);
            moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(nextVelZ);
            UCharacterMovementComponent_SetMovementMode(moveComp, 3, 0); // 落下状態へ遷移（MOVE_Falling）
            mEntry.nextVaultAt = nowTimeSec + CONFIG.bombMiceVaultCooldownSec;
            return true;
        } catch (e) {
            return false;
        }
    }

    /**
     * 現在位置から目標位置まで指定距離以内の完全な歩行可能 NavMesh 経路が存在するか判定する。
     * UNavigationSystemV1::GetPathLength は完全経路のみ Success(3) を返し、部分経路は Fail(2) を返す。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 始点ワールド座標。
     * @param {{x: number, y: number, z: number}|null} toLoc - 終点ワールド座標。
     * @param {number} maxLengthUU - 許容する最大経路長（UU）。
     * @returns {boolean} 完全な歩行可能 NavMesh 経路が maxLengthUU 以内に存在すれば true。
     */
    function hasWalkableNavPathWithinLimit(worldPtr, fromLoc, toLoc, maxLengthUU) {
        if (!worldPtr || worldPtr.isNull() || core.isPendingKill(worldPtr) || !fromLoc || !toLoc) {
            return false;
        }
        if (!Number.isFinite(maxLengthUU) || maxLengthUU <= 0.0) {
            return false;
        }
        // 三角不等式により直線距離が上限を超える場合は Recast 照会を省略する
        if (core.distance3D(fromLoc, toLoc) > maxLengthUU) {
            return false;
        }
        try {
            writeFVector(navPathStartBuf, fromLoc);
            writeFVector(navPathEndBuf, toLoc);
            navPathLenBuf.writeFloat(-1.0);
            var queryRes = UNavigationSystemV1_GetPathLength(
                worldPtr,
                navPathStartBuf,
                navPathEndBuf,
                navPathLenBuf,
                ptr(0), // 既定 ANavigationData を自動解決
                ptr(0)  // 既定クエリフィルタを使用
            );
            if (queryRes !== NAV_QUERY_RESULT_SUCCESS) {
                return false;
            }
            var pathLen = navPathLenBuf.readFloat();
            return Number.isFinite(pathLen) && pathLen >= 0.0 && pathLen <= maxLengthUU;
        } catch (e) {
            return false;
        }
    }

    /**
     * 4 段階の NavMesh 経路探索（MoveToActor -> 最近傍 NavMesh 投影 -> 周辺到達可能点 -> 近距離直進）を発行する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {{x: number, y: number, z: number}|null} ratLoc - 爆弾ネズミの座標。
     * @param {Object} targetEntry - ターゲットエントリ。
     * @returns {boolean} 移動要求の発行に成功した場合は true。
     */
    function issueBombMouseMove(mEntry, ctrl, ratLoc, targetEntry) {
        // 段階 1: ネイティブ RecastNavMesh によるターゲット追尾（フィルタなし・部分経路許容・衝突停止なし）
        try {
            var r1 = AAIController_MoveToActor(
                ctrl,
                targetEntry.human,
                CONFIG.bombMiceAcceptanceRadiusUU,
                0, // 重なり停止無効（bStopOnOverlap = false）
                1, // 経路探索有効（bUsePathfinding = true）
                0, // 横歩き無効（bCanStrafe = false）
                ptr(0), // 経路フィルタなし
                1  // 部分経路許容（bAllowPartialPath = true）
            );
            if (r1 !== 0) {
                mEntry.lastMoveTier = 1;
                mEntry.lastTargetLoc = { x: targetEntry.loc.x, y: targetEntry.loc.y, z: targetEntry.loc.z };
                return true;
            }
        } catch (e1) {}

        // 段階 2: ターゲットが岩・船縁・段差など NavMesh 外にいる場合、最近傍の NavMesh 座標へ投影
        try {
            writeFVector(navPointBuf, targetEntry.loc);
            navExtentBuf.writeFloat(CONFIG.bombMiceNavProjectExtentXY);
            navExtentBuf.add(4).writeFloat(CONFIG.bombMiceNavProjectExtentXY);
            navExtentBuf.add(8).writeFloat(CONFIG.bombMiceNavProjectExtentZ);
            var projOk = UNavigationSystemV1_K2_ProjectPointToNavigation(
                ctrl,
                navPointBuf,
                navOutBuf,
                ptr(0),
                ptr(0),
                navExtentBuf
            );
            if ((projOk & 1) !== 0 && readFVector(navOutBuf) !== null) {
                var r2 = AAIController_MoveToLocation(
                    ctrl,
                    navOutBuf,
                    40.0,
                    0, // 重なり停止無効
                    1, // 経路探索有効
                    1, // 目的地の NavMesh 投影有効
                    0, // 横歩き無効
                    ptr(0),
                    1  // 部分経路許容
                );
                if (r2 !== 0) {
                    mEntry.lastMoveTier = 2;
                    mEntry.lastTargetLoc = { x: targetEntry.loc.x, y: targetEntry.loc.y, z: targetEntry.loc.z };
                    return true;
                }
            }
        } catch (e2) {}

        // 段階 3: 投影範囲外（深い水上・船上高所など）ではターゲット周辺 900 UU の到達可能 NavMesh 点へ接近
        try {
            writeFVector(navPointBuf, targetEntry.loc);
            var randOk = UNavigationSystemV1_K2_GetRandomReachablePointInRadius(
                ctrl,
                navPointBuf,
                navOutBuf,
                CONFIG.bombMiceNavReachableRadiusUU,
                ptr(0),
                ptr(0)
            );
            if ((randOk & 1) !== 0 && readFVector(navOutBuf) !== null) {
                var r3 = AAIController_MoveToLocation(
                    ctrl,
                    navOutBuf,
                    40.0,
                    0,
                    1,
                    1,
                    0,
                    ptr(0),
                    1
                );
                if (r3 !== 0) {
                    mEntry.lastMoveTier = 3;
                    mEntry.lastTargetLoc = { x: targetEntry.loc.x, y: targetEntry.loc.y, z: targetEntry.loc.z };
                    return true;
                }
            }
        } catch (e3) {}

        // 段階 4: 全 NavMesh クエリ不成立かつ近距離（<= 1500 UU）時のみ一時的な直進フォールバック（船外から船上目標へは直進しない）
        if (ratLoc && core.distance3D(ratLoc, targetEntry.loc) <= CONFIG.bombMiceDirectFallbackMaxDistUU &&
            !(isTargetOnShip(targetEntry.human, targetEntry.loc) && !isBombMouseOnShip(mEntry.rat, ratLoc))) {
            try {
                var r4 = AAIController_MoveToActor(
                    ctrl,
                    targetEntry.human,
                    40.0,
                    0,
                    0, // 経路探索なしで直進（bUsePathfinding = false）
                    0,
                    ptr(0),
                    1
                );
                if (r4 !== 0) {
                    mEntry.lastMoveTier = 4;
                    mEntry.lastTargetLoc = { x: targetEntry.loc.x, y: targetEntry.loc.y, z: targetEntry.loc.z };
                    return true;
                }
            } catch (e4) {}
        }

        return false;
    }

    /**
     * 爆弾ネズミを 2 段階垂直氷壁・岸壁登攀ステートマシンへ移行する（軍艦・舷梯は遮断）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 登攀開始に成功した場合は true。
     */
    function enterBombMouseWallClimb(worldPtr, mEntry, ctrl, targetPtr, ratLoc, targetLoc, nowTimeSec) {
        if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || core.isPendingKill(mEntry.rat)) {
            return false;
        }
        if (isBombMouseShipClimbBlocked(worldPtr, mEntry, targetPtr, ratLoc, targetLoc)) {
            return false;
        }
        var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || core.isPendingKill(moveComp)) {
            return false;
        }
        var mcKey = moveComp.toString();
        if (mcKey !== mEntry.moveCompKey) {
            cleanupBombMouseMoveComp(mEntry);
            mEntry.moveCompKey = mcKey;
            trackedBombMouseMoveComps.set(mcKey, mEntry);
        }
        try {
            if (ctrl && !ctrl.isNull() && !core.isPendingKill(ctrl)) {
                AAIController_StopMovement(ctrl);
            }
        } catch (eStop) {}

        var origBraking = moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).readFloat();
        var origMaxFly = moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).readFloat();
        mEntry.savedBrakingFly = Number.isFinite(origBraking) ? origBraking : 0.0;
        mEntry.savedMaxFlySpeed = (Number.isFinite(origMaxFly) && origMaxFly > 0.0) ? origMaxFly : 600.0;

        var navAgentFlags = moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).readU8();
        moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).writeU8(navAgentFlags | 0x1E);
        var moveStateFlags = moveComp.add(OFFSETS.UNavMovementComponent_MovementState).readU8();
        moveComp.add(OFFSETS.UNavMovementComponent_MovementState).writeU8(moveStateFlags | 0x1E);

        moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).writeFloat(CONFIG.bombMiceClimbFlySpeed);
        moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).writeFloat(0.0);
        mEntry.rat.add(OFFSETS.ADH_AnimalCharacter_StuckTimer).writeFloat(0.0);
        UCharacterMovementComponent_SetMovementMode(moveComp, 5, 0); // 飛行状態へ遷移（MOVE_Flying）

        mEntry.climbPhase = 1; // フェーズ 1: 垂直上昇（CLIMB_UP）
        mEntry.climbStartAt = nowTimeSec;
        mEntry.climbStartZ = ratLoc.z;
        mEntry.climbMinGoalZ = Math.max(targetLoc.z + CONFIG.bombMiceClimbTopMarginUU, ratLoc.z + CONFIG.bombMiceClimbMinClearanceUU);
        mEntry.climbLastZCheckAt = nowTimeSec + 0.25;
        mEntry.climbLastCheckZ = ratLoc.z;
        mEntry.climbBackoffUntil = 0.0;
        mEntry.climbNoZCount = 0;
        mEntry.climbCrestUntil = 0.0;
        mEntry.climbNextFloorCheckAt = nowTimeSec + CONFIG.bombMiceSlopeRecoverGraceSec;
        mEntry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
        mEntry.walkableSlopeHits = 0;
        mEntry.detourUntil = 0.0;
        mEntry.stuckCount = 0;
        return true;
    }

    /**
     * 爆弾ネズミの垂直登攀状態を終了し、退避していた飛行パラメータと歩行モードを復元する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     */
    function exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec) {
        if (!mEntry || mEntry.climbPhase === 0) {
            return;
        }
        mEntry.climbPhase = 0;
        mEntry.climbCooldownUntil = nowTimeSec + CONFIG.bombMiceClimbCooldownSec;
        mEntry.stuckCount = 0;
        mEntry.walkableSlopeHits = 0;
        mEntry.nextRepathAt = nowTimeSec;
        mEntry.nextIdleRetryAt = nowTimeSec;
        try {
            if (mEntry.rat && !mEntry.rat.isNull() && !core.isPendingKill(mEntry.rat)) {
                var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
                if (!moveComp.isNull() && !core.isPendingKill(moveComp)) {
                    if (typeof mEntry.savedBrakingFly === 'number') {
                        moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).writeFloat(mEntry.savedBrakingFly);
                    }
                    if (typeof mEntry.savedMaxFlySpeed === 'number') {
                        moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).writeFloat(mEntry.savedMaxFlySpeed);
                    }
                    var vz = moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).readFloat();
                    if (Number.isFinite(vz) && vz > 0.0) {
                        moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(-20.0);
                    }
                    if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 5) {
                        // MOVE_Falling へ戻すことで UE4 の着地判定が即座に MOVE_Walking へ接地する
                        UCharacterMovementComponent_SetMovementMode(moveComp, 3, 0);
                    }
                }
                var curLoc = core.getActorLocation(mEntry.rat);
                if (curLoc) {
                    mEntry.lastProgressLoc = { x: curLoc.x, y: curLoc.y, z: curLoc.z };
                }
            }
        } catch (e) {}
        mEntry.lastProgressDist = null;
        mEntry.nextStuckCheckAt = nowTimeSec + CONFIG.bombMiceStuckCheckIntervalSec;
    }

    /**
     * 登攀中の爆弾ネズミのフレーム更新を行う（垂直上昇・78 度未満傾角復帰・天面踏み込み）。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 登攀継続中は true、終了した場合は false。
     */
    function tickBombMouseWallClimb(worldPtr, mEntry, ctrl, targetPtr, ratLoc, targetLoc, nowTimeSec) {
        var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || core.isPendingKill(moveComp) || !ratLoc || !targetLoc) {
            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
            return false;
        }
        // 登攀中の船体接近・目標乗船ガード（検知時は即座に中断）
        if (isTargetOnShip(targetPtr, targetLoc) || isPointInShipOBB(ratLoc, 40.0, 15.0)) {
            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
            return false;
        }

        var dx = targetLoc.x - ratLoc.x;
        var dy = targetLoc.y - ratLoc.y;
        var distXY = Math.sqrt(dx * dx + dy * dy);
        var dist3D = core.distance3D(ratLoc, targetLoc);
        var elapsed = nowTimeSec - mEntry.climbStartAt;
        var zGained = ratLoc.z - mEntry.climbStartZ;

        if (dist3D <= CONFIG.bombMiceWallClimbExemptDistUU ||
            elapsed >= CONFIG.bombMiceClimbMaxDurationSec ||
            zGained >= CONFIG.bombMiceClimbMaxZGainUU) {
            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
            return false;
        }

        var ux = (Number.isFinite(distXY) && distXY > 1.0) ? (dx / distXY) : 0.0;
        var uy = (Number.isFinite(distXY) && distXY > 1.0) ? (dy / distXY) : 0.0;

        // 登攀中は 0.15 秒ごとに船殻・舷梯レイを再検査する
        if (nowTimeSec >= mEntry.climbNextShipTraceAt) {
            mEntry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
            if (isNearShipBroadphase(ratLoc) && distXY > 1.0) {
                var shipProbe = probeBombMouseForwardWall(worldPtr, mEntry.rat, targetPtr, ratLoc, ux, uy, CONFIG.shipForwardTraceDistUU);
                if (shipProbe.hitShip) {
                    exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                    return false;
                }
            }
        }

        // バニラ ADH_AnimalCharacter::Tick のスタック強制 MOVE_Falling 化を抑止
        mEntry.rat.add(OFFSETS.ADH_AnimalCharacter_StuckTimer).writeFloat(0.0);
        moveComp.add(OFFSETS.UCharacterMovementComponent_MaxFlySpeed).writeFloat(CONFIG.bombMiceClimbFlySpeed);
        moveComp.add(OFFSETS.UCharacterMovementComponent_BrakingDecelerationFlying).writeFloat(0.0);
        if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() !== 5) {
            UCharacterMovementComponent_SetMovementMode(moveComp, 5, 0);
        }
        try {
            if (AAIController_GetMoveStatus(ctrl) === 3) {
                AAIController_StopMovement(ctrl);
            }
        } catch (eSt) {}
        setActorYawUpright(mEntry.rat, dx, dy);

        if (mEntry.climbPhase === 1) {
            // 78 度未満の傾角復帰判定（MOVE_Flying 中は CurrentFloor が空のため K2_FindFloor + 前方レイで判定）
            if (elapsed >= CONFIG.bombMiceSlopeRecoverGraceSec && zGained >= CONFIG.bombMiceSlopeRecoverMinZGainUU &&
                nowTimeSec >= mEntry.climbNextFloorCheckAt) {
                mEntry.climbNextFloorCheckAt = nowTimeSec + CONFIG.bombMiceSlopeCheckIntervalSec;
                try {
                    var wallAhead = (distXY > 1.0)
                        ? probeBombMouseForwardWall(worldPtr, mEntry.rat, targetPtr, ratLoc, ux, uy, 130.0)
                        : { hitAny: false, hitShip: false, hitSteepWall: false };
                    if (wallAhead.hitShip) {
                        exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                        return false;
                    }
                    if (wallAhead.hitSteepWall) {
                        mEntry.walkableSlopeHits = 0;
                    } else {
                        floorLocBuf.writeFloat(ratLoc.x);
                        floorLocBuf.add(4).writeFloat(ratLoc.y);
                        floorLocBuf.add(8).writeFloat(ratLoc.z);
                        floorResultBuf.writeByteArray(zeroHitBytes);
                        UCharacterMovementComponent_K2_FindFloor(moveComp, floorLocBuf, floorResultBuf);
                        var flFlags = floorResultBuf.readU8();
                        var bWalkable = (flFlags & 0x02) !== 0;
                        var flDist = floorResultBuf.add(OFFSETS.FFindFloorResult_FloorDist).readFloat();
                        var flNormZ = floorResultBuf.add(OFFSETS.FFindFloorResult_HitNormalZ).readFloat();
                        var flActor = core.resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitActor));
                        var flComp = core.resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitComponent));
                        if (bWalkable && Number.isFinite(flDist) && flDist <= CONFIG.bombMiceSlopeRecoverMaxFloorDistUU &&
                            Number.isFinite(flNormZ) && flNormZ > WALKABLE_RECOVER_COS_75 &&
                            !isWarshipOrGangwayActor(flActor, flComp)) {
                            mEntry.walkableSlopeHits++;
                            if (mEntry.walkableSlopeHits >= CONFIG.bombMiceSlopeRecoverHitsNeeded) {
                                exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                                return false;
                            }
                        } else {
                            mEntry.walkableSlopeHits = 0;
                        }
                    }
                } catch (eFl) {}
            }

            // フェーズ 1: 垂直上昇（直立姿勢で垂直壁・氷壁に沿ってカプセルスイープ上昇 + オーバーハング回避）
            var desiredZ = Math.max(targetLoc.z + CONFIG.bombMiceClimbTopMarginUU, mEntry.climbMinGoalZ);
            if (ratLoc.z >= desiredZ) {
                mEntry.climbPhase = 2;
                mEntry.climbCrestUntil = nowTimeSec + CONFIG.bombMiceCrestDurationSec;
            } else {
                if (nowTimeSec >= mEntry.climbLastZCheckAt) {
                    var dzStep = ratLoc.z - mEntry.climbLastCheckZ;
                    mEntry.climbLastCheckZ = ratLoc.z;
                    mEntry.climbLastZCheckAt = nowTimeSec + 0.25;
                    if (nowTimeSec >= mEntry.climbBackoffUntil && dzStep < 20.0) {
                        mEntry.climbNoZCount++;
                        if (mEntry.climbNoZCount >= CONFIG.bombMiceClimbNoZMaxCount) {
                            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                            return false;
                        }
                        mEntry.climbBackoffUntil = nowTimeSec + CONFIG.bombMiceClimbBackoffSec;
                    } else if (dzStep >= 20.0) {
                        mEntry.climbNoZCount = 0;
                    }
                }
                if (nowTimeSec < mEntry.climbBackoffUntil) {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(-ux * CONFIG.bombMiceClimbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(-uy * CONFIG.bombMiceClimbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.bombMiceClimbBackoffVelZ);
                } else {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * CONFIG.bombMiceClimbVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * CONFIG.bombMiceClimbVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.bombMiceClimbVelZ);
                }
                return true;
            }
        }

        // フェーズ 2: 天面踏み込み（崖天面へ水平に踏み込んで確実に乗せる）
        if (nowTimeSec >= mEntry.climbCrestUntil || distXY <= 85.0) {
            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
            return false;
        }
        moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * CONFIG.bombMiceCrestVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * CONFIG.bombMiceCrestVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.bombMiceCrestVelZ);
        return true;
    }

    /**
     * 爆弾ネズミ 1 個体のターゲット選定・登攀制御・スタック回避・NavMesh 再探索を駆動する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {{x: number, y: number, z: number}|null} ratLoc - 爆弾ネズミの座標。
     * @param {Array<Object>} targetPool - 優先ターゲット候補配列。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     */
    function driveBombMousePathfinding(worldPtr, mEntry, ratLoc, targetPool, nowTimeSec) {
        if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || core.isPendingKill(mEntry.rat)) {
            return;
        }
        var ctrl = mEntry.rat.add(BASE_OFFSETS.APawn_Controller).readPointer();
        if (ctrl.isNull() || core.isPendingKill(ctrl)) {
            return;
        }
        mEntry.controller = ctrl;

        var chosen = selectBestBombMouseTarget(mEntry, ratLoc, targetPool);
        if (!chosen) {
            if (mEntry.climbPhase !== 0) {
                exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
            }
            if (mEntry.currentTarget && !mEntry.currentTarget.isNull()) {
                mEntry.currentTarget = ptr(0);
                try { ADH_AnimalCharacter_SetTargetCharacter(mEntry.rat, ptr(0)); } catch (e0) {}
            }
            return;
        }

        var prevTargetKey = (mEntry.currentTarget && !mEntry.currentTarget.isNull()) ? mEntry.currentTarget.toString() : '';
        var targetChanged = (prevTargetKey !== chosen.key);
        if (targetChanged) {
            mEntry.currentTarget = chosen.human;
            mEntry.detourUntil = 0.0;
            mEntry.lastProgressDist = null;
            try {
                // ADH_AnimalCharacter::Tick のネイティブ段差スタック自動ジャンプを有効化・同期
                ADH_AnimalCharacter_SetTargetCharacter(mEntry.rat, chosen.human);
            } catch (e1) {}
        }

        // 船内スポーン個体が一度船外地面へ降りたら以降は船外個体扱い（再登船を禁止）
        var mcCur = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (mEntry.startedOnShip && !mcCur.isNull() && !core.isPendingKill(mcCur) &&
            mcCur.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 1 &&
            !isBombMouseOnShip(mEntry.rat, ratLoc)) {
            mEntry.startedOnShip = false;
        }

        // 垂直氷壁・岸壁登攀中は 2 段階ステートマシンが移動を完全制御する
        if (mEntry.climbPhase !== 0) {
            if (tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec)) {
                return;
            }
            // 登攀終了フレームは直ちに通常 NavMesh 追尾を再発行する
            targetChanged = true;
        }

        var moveStatus = 0;
        try {
            moveStatus = AAIController_GetMoveStatus(ctrl);
        } catch (e2) {
            moveStatus = 0;
        }
        var partialPath = false;
        try {
            partialPath = (AAIController_HasPartialPath(ctrl) & 1) !== 0;
        } catch (ePp0) {
            partialPath = false;
        }

        var distToTarget = ratLoc ? core.distance3D(ratLoc, chosen.loc) : 9999.0;

        // 1) スマート登攀・アンチスタック監視（0.65 秒毎に接近進捗 + 高度差 + 実移動を検査）
        var forceRepath = false;
        if (ratLoc && nowTimeSec >= mEntry.nextStuckCheckAt) {
            var prevLoc = mEntry.lastProgressLoc;
            var prevDist = mEntry.lastProgressDist;
            mEntry.lastProgressLoc = { x: ratLoc.x, y: ratLoc.y, z: ratLoc.z };
            mEntry.lastProgressDist = distToTarget;
            mEntry.nextStuckCheckAt = nowTimeSec + CONFIG.bombMiceStuckCheckIntervalSec;

            var dz = chosen.loc.z - ratLoc.z;
            var dxT = chosen.loc.x - ratLoc.x;
            var dyT = chosen.loc.y - ratLoc.y;
            var distXY = Math.sqrt(dxT * dxT + dyT * dyT);
            var canClimbNow = (distToTarget > CONFIG.bombMiceWallClimbExemptDistUU &&
                nowTimeSec >= (mEntry.climbCooldownUntil || 0.0) &&
                !isTargetOnShip(chosen.human, chosen.loc));

            if (prevLoc) {
                var movedDist = core.distance3D(ratLoc, prevLoc);
                var closedDist = (typeof prevDist === 'number') ? (prevDist - distToTarget) : movedDist;
                var zGainWin = ratLoc.z - prevLoc.z;

                if (movedDist >= CONFIG.bombMiceStuckMinProgressUU) {
                    mEntry.stuckCount = 0;
                } else {
                    mEntry.stuckCount++;
                }

                // 登攀発動直前のみ 1 検査窓につき最大 1 回だけ 45 m 以内の歩行可能 NavMesh 経路を遅延照会する
                var walkableNavChecked = false;
                var hasWalkableNav = false;
                var climbRejectedInTick = false;

                /**
                 * 現在のスタック検査窓内で最大 1 回だけ完全歩行可能 NavMesh 経路の有無を照会する。
                 * @returns {boolean} 45 m 以内の完全歩行可能 NavMesh 経路が存在すれば true。
                 */
                function checkWalkableNavOnce() {
                    if (!walkableNavChecked) {
                        walkableNavChecked = true;
                        hasWalkableNav = hasWalkableNavPathWithinLimit(
                            worldPtr,
                            ratLoc,
                            chosen.loc,
                            CONFIG.bombMiceWalkableNavMaxDistUU
                        );
                    }
                    return hasWalkableNav;
                }

                // 条件 A: ターゲットが高所（dz >= 95 UU）で崖下停滞・部分経路停止 -> 45 m 以内に完全歩行可能経路がなければ垂直登攀へ移行（船体は遮断）
                var elevatedStalled = (dz >= CONFIG.bombMiceElevatedDzUU && distXY <= CONFIG.bombMiceElevatedMaxXyUU &&
                    ((closedDist < CONFIG.bombMiceMinCloseProgressUU && zGainWin < CONFIG.bombMiceMinZProgressUU) ||
                     (distXY <= CONFIG.bombMiceCloseWallXyUU && (moveStatus !== 3 || partialPath))));
                if (canClimbNow && elevatedStalled) {
                    if (mEntry.stuckCount >= 2 || !checkWalkableNavOnce()) {
                        if (enterBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec)) {
                            tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec);
                            return;
                        }
                        climbRejectedInTick = true;
                    } else if (partialPath || moveStatus !== 3) {
                        // 45 m 以内の完全歩行可能 NavMesh 経路が存在するため登攀を抑止し、通常追尾へ復帰させる
                        forceRepath = true;
                    }
                }

                // 条件 B: 壁・岩に引っかかり実移動 < 70 UU（船体・舷梯は跳躍・登攀ともに遮断）
                if (movedDist < CONFIG.bombMiceStuckMinProgressUU) {
                    var shouldClimbStuck = false;
                    if (canClimbNow && !climbRejectedInTick) {
                        if (mEntry.stuckCount >= 2) {
                            // 2 回連続の物理スタック時は歩行可能経路の有無に関わらず登攀へフォールバックする
                            shouldClimbStuck = true;
                        } else if (dz >= CONFIG.bombMiceElevatedDzUU) {
                            if (!checkWalkableNavOnce()) {
                                shouldClimbStuck = true;
                            } else {
                                triggerBombMouseVault(worldPtr, mEntry, chosen.human, ratLoc, chosen.loc, nowTimeSec);
                            }
                        } else if (!triggerBombMouseVault(worldPtr, mEntry, chosen.human, ratLoc, chosen.loc, nowTimeSec) &&
                            !checkWalkableNavOnce()) {
                            shouldClimbStuck = true;
                        }
                    }
                    if (shouldClimbStuck &&
                        enterBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec)) {
                        tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec);
                        return;
                    }
                    if (mEntry.stuckCount >= 3) {
                        // 登攀クールダウン中・船体遮断中の連続スタック時は周辺 NavMesh へ一時迂回（自爆しない）
                        try {
                            writeFVector(navPointBuf, ratLoc);
                            var detourOk = UNavigationSystemV1_K2_GetRandomReachablePointInRadius(
                                ctrl,
                                navPointBuf,
                                navOutBuf,
                                CONFIG.bombMiceDetourRadiusUU,
                                ptr(0),
                                ptr(0)
                            );
                            var detourLoc = ((detourOk & 1) !== 0) ? readFVector(navOutBuf) : null;
                            if (detourLoc && core.distance3D(ratLoc, detourLoc) >= 120.0) {
                                var dr = AAIController_MoveToLocation(
                                    ctrl,
                                    navOutBuf,
                                    40.0,
                                    0,
                                    1,
                                    1,
                                    0,
                                    ptr(0),
                                    1
                                );
                                if (dr !== 0) {
                                    mEntry.lastMoveTier = 5;
                                    mEntry.detourUntil = nowTimeSec + CONFIG.bombMiceDetourDurationSec;
                                    mEntry.nextRepathAt = mEntry.detourUntil;
                                    mEntry.nextIdleRetryAt = nowTimeSec + CONFIG.bombMiceIdleRepathCooldownSec;
                                    return;
                                }
                            }
                        } catch (e3) {}
                    }
                    forceRepath = true;
                }
            }
        }

        // 迂回中（最大 0.85 秒）は移動継続を優先し、完了時は即座に本追尾へ復帰
        if (mEntry.detourUntil > nowTimeSec) {
            if (moveStatus === 3) {
                return;
            }
            mEntry.detourUntil = 0.0;
            forceRepath = true;
        }

        var repathInterval = (distToTarget <= CONFIG.bombMiceCloseRangeUU)
            ? CONFIG.bombMiceCloseRepathIntervalSec
            : CONFIG.bombMiceRepathIntervalSec;

        var needMove = false;
        if (targetChanged || forceRepath) {
            needMove = true;
        } else if (moveStatus !== 3 && nowTimeSec >= mEntry.nextIdleRetryAt) {
            // 経路完了（部分経路終端含む）・移動停止時は即座に再計算
            needMove = true;
        } else if (nowTimeSec >= mEntry.nextRepathAt) {
            // フォールバック中・部分経路中・またはターゲットが 120 UU 以上移動した場合のみ再探索
            if (mEntry.lastMoveTier !== 1 || partialPath || !mEntry.lastTargetLoc ||
                core.distance3D(chosen.loc, mEntry.lastTargetLoc) >= CONFIG.bombMiceTargetMoveRepathUU) {
                needMove = true;
            } else {
                mEntry.nextRepathAt = nowTimeSec + repathInterval;
            }
        }

        if (needMove) {
            issueBombMouseMove(mEntry, ctrl, ratLoc, chosen);
            mEntry.nextRepathAt = nowTimeSec + repathInterval;
            mEntry.nextIdleRetryAt = nowTimeSec + CONFIG.bombMiceIdleRepathCooldownSec;
        }
    }

    /**
     * 野生ネズミ（BP_Prey_Rat）CDO の本来の設定値を初回のみ不変スナップショットとして保存する。
     * @param {NativePointer} ratCls - BP_Prey_Rat_C の UClass ポインタ。
     */
    function captureWildRatCdoDefaultsOnce(ratCls) {
        if (wildRatCdoDefaults !== null || !ratCls || ratCls.isNull()) {
            return;
        }
        var ratCdo = ratCls.add(BASE_OFFSETS.UClass_ClassDefaultObject).readPointer();
        if (ratCdo.isNull() || core.isPendingKill(ratCdo)) {
            return;
        }
        var ctrlCls = ratCdo.add(OFFSETS.APawn_AIControllerClass).readPointer();
        var ctrlName = (!ctrlCls.isNull() && !core.isPendingKill(ctrlCls)) ? core.readObjectName(ctrlCls) : '';
        // 爆弾ネズミ用コントローラに書き換わった状態ではなく、野生ネズミ本来の CDO のみを保存
        if (ctrlName === 'BP_CannibalController_C' || ctrlName === 'AIController') {
            return;
        }
        wildRatCdoDefaults = {
            cdo: ratCdo,
            autoPossess: ratCdo.add(OFFSETS.APawn_AutoPossessAI).readU8(),
            teamId: ratCdo.add(OFFSETS.ADH_Character_TeamID).readU8(),
            aiControllerClass: ctrlCls
        };
    }

    /**
     * 一時変更した BP_Prey_Rat CDO の設定を野生ネズミ本来の不変スナップショットへ復元する。
     */
    function restoreWildRatCdoDefaults() {
        if (!wildRatCdoDefaults || !wildRatCdoDefaults.cdo || wildRatCdoDefaults.cdo.isNull()) {
            return;
        }
        try {
            if (core.isPendingKill(wildRatCdoDefaults.cdo)) {
                return;
            }
            wildRatCdoDefaults.cdo.add(OFFSETS.APawn_AutoPossessAI).writeU8(wildRatCdoDefaults.autoPossess);
            wildRatCdoDefaults.cdo.add(OFFSETS.ADH_Character_TeamID).writeU8(wildRatCdoDefaults.teamId);
            wildRatCdoDefaults.cdo.add(OFFSETS.APawn_AIControllerClass).writePointer(wildRatCdoDefaults.aiControllerClass);
        } catch (e) {}
    }

    /**
     * ポインタ・InternalIndex・64 ビット FName の 3 点から爆弾ネズミ個体識別情報を構築する。
     * @param {NativePointer} ratPtr - 爆弾ネズミポインタ。
     * @returns {{ptrKey: string, internalIndex: number, nameRaw: UInt64, identityKey: string}} 個体識別情報。
     */
    function buildBombMouseIdentity(ratPtr) {
        var ptrKey = ratPtr.toString();
        var internalIndex = ratPtr.add(BASE_OFFSETS.UObject_InternalIndex).readS32();
        var nameRaw = ratPtr.add(BASE_OFFSETS.UObject_NamePrivate).readU64();
        return {
            ptrKey: ptrKey,
            internalIndex: internalIndex,
            nameRaw: nameRaw,
            identityKey: ptrKey + ':' + internalIndex + ':' + nameRaw.toString()
        };
    }

    /**
     * 3 点完全一致（ポインタ・InternalIndex・64 ビット FName）で追跡中の爆弾ネズミを取得する。
     * 野生ネズミへのヒープ再利用誤爆を完全に遮断する。
     * @param {NativePointer} ratPtr - 確認対象の動物ポインタ。
     * @returns {Object|null} 一致した追跡エントリ（未追跡または別個体時は null）。
     */
    function getTrackedBombMouse(ratPtr) {
        if (!ratPtr || ratPtr.isNull() || core.isPendingKill(ratPtr)) {
            return null;
        }
        var ptrKey = ratPtr.toString();
        var entry = trackedBombMice.get(ptrKey);
        if (!entry) {
            return null;
        }
        if (entry.detonated) {
            cleanupBombMouseMoveComp(entry);
            trackedBombMice.delete(ptrKey);
            return null;
        }
        try {
            var curIdx = ratPtr.add(BASE_OFFSETS.UObject_InternalIndex).readS32();
            var curNameRaw = ratPtr.add(BASE_OFFSETS.UObject_NamePrivate).readU64();
            if (curIdx !== entry.internalIndex || !curNameRaw.equals(entry.nameRaw)) {
                // 別オブジェクト（野生ネズミ等）が同じメモリアドレスを再利用したため解除
                cleanupBombMouseMoveComp(entry);
                trackedBombMice.delete(ptrKey);
                return null;
            }
        } catch (e) {
            cleanupBombMouseMoveComp(entry);
            trackedBombMice.delete(ptrKey);
            return null;
        }
        return entry;
    }

    /**
     * 召喚された爆弾ネズミ個体のみへ体力・速度・急斜面踏破・水辺這い上がり物理を適用する。
     * @param {NativePointer} ratPtr - 召喚直後の爆弾ネズミポインタ。
     */
    function configureSpawnedBombMouse(ratPtr) {
        if (!ratPtr || ratPtr.isNull() || core.isPendingKill(ratPtr)) {
            return;
        }
        ratPtr.add(OFFSETS.ADH_Character_MaximumHealth).writeFloat(CONFIG.bombMiceMaxHealth);
        ratPtr.add(OFFSETS.ADH_Character_CurrentHealth).writeFloat(CONFIG.bombMiceMaxHealth);
        ratPtr.add(OFFSETS.ADH_Character_IdleSpeed).writeFloat(CONFIG.bombMiceSpeed);
        ratPtr.add(OFFSETS.ADH_Character_RunSpeed).writeFloat(CONFIG.bombMiceSpeed);
        ratPtr.add(OFFSETS.ADH_Character_TeamID).writeU8(3); // 敵対陣営（非傀儡船員へ敵対）
        ratPtr.add(OFFSETS.ADH_AnimalCharacter_StuckSpeed).writeFloat(CONFIG.bombMiceStuckSpeed);
        ratPtr.add(OFFSETS.ADH_AnimalCharacter_StuckTime).writeFloat(CONFIG.bombMiceNativeStuckJumpSec);

        // 召喚個体のみの CharacterMovementComponent 物理設定を適用（野生ネズミ CDO は不変）
        var moveComp = ratPtr.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (!moveComp.isNull() && !core.isPendingKill(moveComp)) {
            // 1) ナビゲーション移動能力フラグ（遊泳 0x08 + 飛行 0x10 含む）を召喚個体のみ有効化
            var navAgentFlags = moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).readU8();
            moveComp.add(OFFSETS.UNavMovementComponent_NavAgentProps_Flags).writeU8(navAgentFlags | 0x1E);
            var moveStateFlags = moveComp.add(OFFSETS.UNavMovementComponent_MovementState).readU8();
            moveComp.add(OFFSETS.UNavMovementComponent_MovementState).writeU8(moveStateFlags | 0x1E);

            // 2) 経路加減速および自動ジャンプ（bUseAccelerationForPaths + bUseFixedBrakingDistanceForPaths）を有効化
            var navMoveFlags = moveComp.add(OFFSETS.UNavMovementComponent_Flags).readU8();
            moveComp.add(OFFSETS.UNavMovementComponent_Flags).writeU8(navMoveFlags | 0x06);

            // 3) 速度・急斜面踏破（78 度）・岩段差踏破（65 UU）・加速度・旋回性能
            try {
                UCharacterMovementComponent_SetWalkableFloorAngle(moveComp, CONFIG.bombMiceWalkableFloorAngle);
            } catch (eAngle) {
                moveComp.add(OFFSETS.UCharacterMovementComponent_WalkableFloorAngle).writeFloat(CONFIG.bombMiceWalkableFloorAngle);
                moveComp.add(OFFSETS.UCharacterMovementComponent_WalkableFloorZ).writeFloat(Math.cos(CONFIG.bombMiceWalkableFloorAngle * Math.PI / 180.0));
            }
            moveComp.add(OFFSETS.UCharacterMovementComponent_MaxStepHeight).writeFloat(CONFIG.bombMiceMaxStepHeight);
            moveComp.add(OFFSETS.UCharacterMovementComponent_JumpZVelocity).writeFloat(CONFIG.bombMiceJumpZVelocity);
            moveComp.add(OFFSETS.UCharacterMovementComponent_MaxWalkSpeed).writeFloat(CONFIG.bombMiceSpeed);
            moveComp.add(OFFSETS.UCharacterMovementComponent_MaxWalkSpeedCrouched).writeFloat(CONFIG.bombMiceSpeed);
            moveComp.add(OFFSETS.UCharacterMovementComponent_MaxSwimSpeed).writeFloat(CONFIG.bombMiceSwimSpeed);
            moveComp.add(OFFSETS.UCharacterMovementComponent_MaxAcceleration).writeFloat(CONFIG.bombMiceMaxAcceleration);
            moveComp.add(OFFSETS.UCharacterMovementComponent_RotationRate + 4).writeFloat(CONFIG.bombMiceTurnRateYaw);

            // 4) 移動方向へ滑らかに向きを合わせる（bOrientRotationToMovement=1, bUseControllerDesiredRotation=0）
            var orientFlags = moveComp.add(OFFSETS.UCharacterMovementComponent_OrientFlags).readU8();
            moveComp.add(OFFSETS.UCharacterMovementComponent_OrientFlags).writeU8((orientFlags & 0xFB) | 0x08);

            // 5) 水辺・浅瀬・氷縁でのスタック防止設定
            moveComp.add(OFFSETS.UDH_CharacterMovementComponent_AutoTreadDepthSpeed).writeFloat(0.0);
            moveComp.add(OFFSETS.UDH_CharacterMovementComponent_bCanMoveUnderWater).writeU8(1);
            moveComp.add(OFFSETS.UDH_CharacterMovementComponent_bAutoStepUpOutOfWater).writeU8(1);
            moveComp.add(OFFSETS.UDH_CharacterMovementComponent_bAlwaysAutoStepOutOfWater).writeU8(1);
            moveComp.add(OFFSETS.UDH_CharacterMovementComponent_MaxSwimDepth).writeFloat(CONFIG.bombMiceMaxSwimDepth);
        }

        try {
            ADH_Character_SetShouldRun(ratPtr, 1);
        } catch (e) {}
    }

    /**
     * 召喚された爆弾ネズミを野生ネズミ除外検証の上で追跡テーブルへ登録し初回追尾を開始する。
     * @param {NativePointer} ratPtr - 召喚個体ポインタ。
     * @param {string} spellKey - 親スペルインスタンスのポインタキー。
     * @param {NativePointer} instigatorHuman - 術者の ADH_HumanCharacter ポインタ。
     * @param {NativePointer} preferredTarget - 詠唱時の初期指定ターゲット。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {Array<Object>} targetPool - 優先ターゲット候補配列。
     * @returns {boolean} 新規登録した場合は true。
     */
    function registerSummonedBombMouse(ratPtr, spellKey, instigatorHuman, preferredTarget, nowTimeSec, targetPool) {
        if (!ratPtr || ratPtr.isNull() || core.isPendingKill(ratPtr)) {
            return false;
        }
        if ((ADH_Character_IsAlive(ratPtr) & 1) === 0) {
            return false;
        }
        var ident = buildBombMouseIdentity(ratPtr);
        if (finishedBombMouseIds.has(ident.identityKey)) {
            return false;
        }
        if (getTrackedBombMouse(ratPtr)) {
            return false;
        }
        // 二重安全確認: 野生ネズミ（BP_PreyController_C / TeamID!=3）は絶対に登録しない
        var ctrl = ratPtr.add(BASE_OFFSETS.APawn_Controller).readPointer();
        var ctrlName = (!ctrl.isNull() && !core.isPendingKill(ctrl)) ? core.readObjectClassName(ctrl) : 'null';
        var teamId = ratPtr.add(OFFSETS.ADH_Character_TeamID).readU8();
        if (ctrlName === 'BP_PreyController_C' || (teamId !== 3 && ctrlName !== 'AIController')) {
            core.log('[TS_BombMice] 野生ネズミ誤登録防止スキップ rat=' + ratPtr + ' ctrl=' + ctrlName + ' team=' + teamId);
            return false;
        }

        configureSpawnedBombMouse(ratPtr);
        var wtCur = core.getWorldAndTime();
        var curGs = core.getCurrentGameState();
        if (!shipCache.valid && !curGs.isNull()) {
            updateWarshipCache(curGs);
        }
        var mcPtr = ratPtr.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        var mcKey = (!mcPtr.isNull() && !core.isPendingKill(mcPtr)) ? mcPtr.toString() : '';
        var initLoc = core.getActorLocation(ratPtr);
        var startedOnShip = isBombMouseOnShip(ratPtr, initLoc);
        var entry = {
            rat: ratPtr,
            controller: ctrl,
            moveCompKey: mcKey,
            startedOnShip: startedOnShip,
            ptrKey: ident.ptrKey,
            internalIndex: ident.internalIndex,
            nameRaw: ident.nameRaw,
            identityKey: ident.identityKey,
            spellKey: spellKey,
            instigatorHuman: instigatorHuman,
            preferredTarget: preferredTarget,
            currentTarget: ptr(0),
            lastTargetLoc: null,
            lastProgressLoc: initLoc ? { x: initLoc.x, y: initLoc.y, z: initLoc.z } : null,
            lastProgressDist: null,
            nextStuckCheckAt: nowTimeSec + CONFIG.bombMiceStuckCheckIntervalSec,
            stuckCount: 0,
            nextVaultAt: 0.0,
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
            climbNextFloorCheckAt: 0.0,
            climbNextShipTraceAt: 0.0,
            walkableSlopeHits: 0,
            savedBrakingFly: 0.0,
            savedMaxFlySpeed: 600.0,
            detourUntil: 0.0,
            lastMoveTier: 0,
            nextRepathAt: nowTimeSec,
            nextIdleRetryAt: nowTimeSec,
            fusing: false,
            fuseAt: 0.0,
            detonated: false
        };
        trackedBombMice.set(ident.ptrKey, entry);
        if (mcKey) {
            trackedBombMouseMoveComps.set(mcKey, entry);
        }
        driveBombMousePathfinding(wtCur.world, entry, initLoc, targetPool, nowTimeSec);
        core.log('[TS_BombMice] 個体登録完了 id=' + ident.identityKey + ' ctrl=' + ctrlName +
            ' tier=' + entry.lastMoveTier +
            ' target=' + (entry.currentTarget.isNull() ? 'none' : entry.currentTarget));
        return true;
    }

    /**
     * 爆弾ネズミ 1 個体の起爆演出・爆発ダメージ（CDO 無改変の遅延スポーン）およびアクタ破棄を実行する。
     * @param {Object} entry - 起爆対象の爆弾ネズミ追跡エントリ。
     */
    function executeBombMouseDetonation(entry) {
        if (!entry || !entry.rat || entry.rat.isNull() || core.isPendingKill(entry.rat)) {
            return;
        }
        // 既に死亡済みの個体はキュー遅延時を含め一切起爆させない（撃破時の誤爆防止）
        if ((ADH_Character_IsAlive(entry.rat) & 1) === 0) {
            scheduleBombMouseControllerCleanup(entry.controller);
            return;
        }
        var wt = core.getWorldAndTime();
        if (wt.world.isNull()) {
            return;
        }
        var loc = core.getActorLocation(entry.rat);
        var expCls = getBpExplosionClass();
        var dtCls = getDtCannibalBiteClass();

        if (loc && !expCls.isNull()) {
            // ゼロ CDO 改変（遅延スポーン）:
            // BeginDeferredActorSpawnFromClass -> 個体インスタンスのみへ Damage=7.5 等を設定 -> FinishSpawningActor
            // とすることで火薬樽・ニトロ・ボイラーへの波及を完全に防止する
            inBombMouseDetonation++;
            try {
                // 16 バイト整列済み FTransform（48 バイト: 回転・平行移動・スケール）
                var rawBuf = Memory.alloc(64);
                var rem = rawBuf.and(0xF).toInt32();
                var xform = rem === 0 ? rawBuf : rawBuf.add(16 - rem);
                xform.writeFloat(0.0); xform.add(4).writeFloat(0.0); xform.add(8).writeFloat(0.0); xform.add(12).writeFloat(1.0);
                xform.add(16).writeFloat(loc.x); xform.add(20).writeFloat(loc.y); xform.add(24).writeFloat(loc.z); xform.add(28).writeFloat(0.0);
                xform.add(32).writeFloat(1.0); xform.add(36).writeFloat(1.0); xform.add(40).writeFloat(1.0); xform.add(44).writeFloat(0.0);

                var instigator = (entry.instigatorHuman && !entry.instigatorHuman.isNull() && !core.isPendingKill(entry.instigatorHuman))
                    ? entry.instigatorHuman : ptr(0);
                var worldCtx = !instigator.isNull() ? instigator : wt.world;

                var expActor = UGameplayStatics_BeginDeferredActorSpawnFromClass(
                    worldCtx,
                    expCls,
                    xform,
                    1, // 衝突無視で強制スポーン（ESpawnActorCollisionHandlingMethod::AlwaysSpawn）
                    ptr(0)
                );
                if (expActor && !expActor.isNull() && !core.isPendingKill(expActor)) {
                    if (!instigator.isNull()) {
                        expActor.add(OFFSETS.AActor_Instigator).writePointer(instigator);
                    }
                    expActor.add(OFFSETS.ADH_ExplosionActor_Damage).writeFloat(CONFIG.bombMiceExplosionDamage);
                    expActor.add(OFFSETS.ADH_ExplosionActor_InnerRadius).writeFloat(CONFIG.bombMiceExplosionInnerRadius);
                    expActor.add(OFFSETS.ADH_ExplosionActor_OuterRadius).writeFloat(CONFIG.bombMiceExplosionOuterRadius);
                    expActor.add(OFFSETS.ADH_ExplosionActor_bDamageOnSpawn).writeU8(1);
                    if (!dtCls.isNull()) {
                        expActor.add(OFFSETS.ADH_ExplosionActor_DamageType).writePointer(dtCls);
                    }
                    UGameplayStatics_FinishSpawningActor(expActor, xform);
                    core.log('[TS_BombMice] 爆弾ネズミ単独起爆 id=' + entry.identityKey +
                        ' t=' + wt.timeSeconds.toFixed(2) +
                        ' dmg=' + CONFIG.bombMiceExplosionDamage +
                        ' loc=(' + loc.x.toFixed(0) + ',' + loc.y.toFixed(0) + ',' + loc.z.toFixed(0) + ')');
                }
            } finally {
                inBombMouseDetonation--;
                if (inBombMouseDetonation < 0) {
                    inBombMouseDetonation = 0;
                }
            }
        }

        var ctrlToClean = entry.controller;
        if ((!ctrlToClean || ctrlToClean.isNull()) && !core.isPendingKill(entry.rat)) {
            ctrlToClean = entry.rat.add(BASE_OFFSETS.APawn_Controller).readPointer();
        }
        if (ctrlToClean && !ctrlToClean.isNull() && !core.isPendingKill(ctrlToClean) &&
            core.readObjectClassName(ctrlToClean) === 'AIController') {
            try { AAIController_StopMovement(ctrlToClean); } catch (eStop) {}
        }

        if (!core.isPendingKill(entry.rat)) {
            try { UWorld_DestroyActor(wt.world, entry.rat, 0, 1); } catch (eRat) {}
        }
        if (ctrlToClean && !ctrlToClean.isNull() && !core.isPendingKill(ctrlToClean) &&
            core.readObjectClassName(ctrlToClean) === 'AIController') {
            try { UWorld_DestroyActor(wt.world, ctrlToClean, 0, 1); } catch (eCtrl) {}
        }
    }

    /**
     * 爆弾ネズミを起爆させずに追跡解除・登攀終了・移動停止・専用コントローラ遅延回収する。
     * プレイヤーによる撃破・死亡・持続終了・アクタ破棄時に共通利用する。
     * @param {Object} entry - 解除対象の爆弾ネズミ追跡エントリ。
     * @param {string} reason - 解除理由ラベル（ログ用）。
     */
    function defuseBombMouse(entry, reason) {
        if (!entry || entry.detonated) {
            return;
        }
        if (entry.climbPhase !== 0) {
            exitBombMouseWallClimb(entry, entry.controller, 0.0);
        }
        entry.detonated = true;
        entry.fusing = false;
        finishedBombMouseIds.add(entry.identityKey);
        cleanupBombMouseMoveComp(entry);
        if (entry.controller && !entry.controller.isNull() && !core.isPendingKill(entry.controller) &&
            core.readObjectClassName(entry.controller) === 'AIController') {
            try { AAIController_StopMovement(entry.controller); } catch (eStop) {}
        }
        scheduleBombMouseControllerCleanup(entry.controller);
        trackedBombMice.delete(entry.ptrKey);
        if (reason) {
            core.log('[TS_BombMice] 爆弾ネズミ非起爆解除 id=' + entry.identityKey + ' reason=' + reason);
        }
    }

    /**
     * 爆弾ネズミを追跡解除した上で再入安全な起爆キュー経由で順次起爆する。
     * @param {Object} entry - 起爆対象の爆弾ネズミ追跡エントリ。
     */
    function detonateBombMouse(entry) {
        if (!entry || entry.detonated) {
            return;
        }
        if (entry.climbPhase !== 0) {
            exitBombMouseWallClimb(entry, entry.controller, 0.0);
        }
        entry.detonated = true;
        finishedBombMouseIds.add(entry.identityKey);
        cleanupBombMouseMoveComp(entry);
        trackedBombMice.delete(entry.ptrKey);

        // 再入防止: 他個体の起爆処理中に呼ばれた場合はキューへ積み、完了後に順次処理する
        if (inBombMouseDetonation > 0) {
            pendingBombMouseDetonations.push(entry);
            return;
        }

        try {
            try {
                executeBombMouseDetonation(entry);
            } catch (eDetFirst) {}
            var detIdx = 0;
            while (detIdx < pendingBombMouseDetonations.length) {
                var nextEntry = pendingBombMouseDetonations[detIdx];
                detIdx++;
                if (nextEntry) {
                    try {
                        executeBombMouseDetonation(nextEntry);
                    } catch (eDetNext) {}
                }
            }
        } finally {
            pendingBombMouseDetonations.length = 0;
        }
    }

    /**
     * 爆弾ネズミ CDO へ EQS クエリ・専用 AAIController・召喚数テーブル・有効ターゲットクラスを設定する。
     * @param {NativePointer} cdo - TS_BombMice_C の ClassDefaultObject ポインタ。
     */
    function configureBombMiceCdo(cdo) {
        var cannibalCls = core.loadVanillaClass(VANILLA_PATHS.TS_CannibalAttack);
        if (!cannibalCls.isNull()) {
            var cannibalCdo = cannibalCls.add(BASE_OFFSETS.UClass_ClassDefaultObject).readPointer();
            if (!cannibalCdo.isNull()) {
                cdo.add(OFFSETS.UDH_TotemSpell_Summoning_AISpawnQuery).writePointer(
                    cannibalCdo.add(OFFSETS.UDH_TotemSpell_Summoning_AISpawnQuery).readPointer()
                );
                cdo.add(OFFSETS.UDH_TotemSpell_Summoning_AIFallbackQuery).writePointer(
                    cannibalCdo.add(OFFSETS.UDH_TotemSpell_Summoning_AIFallbackQuery).readPointer()
                );
                var aiCtrlCls = getAiControllerClass();
                if (!aiCtrlCls.isNull()) {
                    // 食人鬼 AIController（BP_CannibalController_C）の壁直進・散開・スタック自爆を避け、
                    // 純 JS 経路探索専用の AAIController（UPathFollowingComponent のみ）を割り当てる
                    cdo.add(OFFSETS.UDH_TotemSpell_Summoning_AIControllerClass).writePointer(aiCtrlCls);
                } else {
                    cdo.add(OFFSETS.UDH_TotemSpell_Summoning_AIControllerClass).writePointer(
                        cannibalCdo.add(OFFSETS.UDH_TotemSpell_Summoning_AIControllerClass).readPointer()
                    );
                }
            }
        }
        var ratCls = core.loadVanillaClass(VANILLA_PATHS.BP_Prey_Rat);
        if (!ratCls.isNull()) {
            cachedClasses.bpPreyRat = ratCls;
            captureWildRatCdoDefaultsOnce(ratCls);
            core.writeOwnedPointerTArray(cdo.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIClasses), [ratCls]);
        }
        core.writeTierTMap(
            cdo.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAICount),
            {
                1: 0,
                2: CONFIG.bombMiceCountByTier[2],
                3: CONFIG.bombMiceCountByTier[3],
                4: CONFIG.bombMiceCountByTier[4]
            },
            true
        );
        cdo.add(OFFSETS.UDH_TotemSpell_Summoning_SummonRetryTime).writeFloat(CONFIG.bombMiceSummonRetrySec);
        core.writeOwnedPointerTArray(cdo.add(BASE_OFFSETS.UDH_TotemSpell_ValidCastingTargets), [core.getHumanClass()]);
    }

    /**
     * ネイティブ UDH_TotemSpell_Summoning::DoSpellEffects 成功後に爆弾ネズミ召喚を追跡登録する。
     * @param {NativePointer} spellPtr - TS_BombMice_C インスタンスポインタ。
     */
    function handleBombMiceAfterNativeDoSpellEffects(spellPtr) {
        var wt = core.getWorldAndTime();
        if (!wt.world.isNull()) {
            core.resetRuntimeStateIfWorldChanged(wt.world);
        }
        var casterPS = core.resolveCasterPlayerState(spellPtr, ptr(0));
        var instigatorHuman = core.getHumanFromPlayerState(casterPS);
        activeBombMiceSpells.set(spellPtr.toString(), {
            spell: spellPtr,
            instigatorHuman: instigatorHuman
        });
        core.log('[TS_BombMice] 召喚開始 spell=' + spellPtr + ' tier=' + spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8());
    }

    /**
     * 爆弾ネズミ持続終了時の非起爆クリーンアップ（追跡解除・完了マーク・専用コントローラ遅延回収）を行う。
     * @param {NativePointer} spellPtr - 期限切れとなった TS_BombMice_C インスタンスポインタ。
     */
    function handleBombMiceOnExpired(spellPtr) {
        var expSpellKey = spellPtr.toString();
        activeBombMiceSpells.delete(expSpellKey);
        var toDefuse = [];
        trackedBombMice.forEach(function (expEntry) {
            if (expEntry && expEntry.spellKey === expSpellKey) {
                toDefuse.push(expEntry);
            }
        });
        for (var i = 0; i < toDefuse.length; i++) {
            defuseBombMouse(toDefuse[i], 'expired');
        }
    }

    /**
     * 爆弾ネズミ死亡時は起爆させずに非起爆解除する（撃破による誘爆を防止）。
     * @param {NativePointer} charPtr - 死亡した ADH_Character ポインタ。
     */
    function handleBombMiceOnDied(charPtr) {
        var entry = getTrackedBombMouse(charPtr);
        if (entry) {
            defuseBombMouse(entry, 'died');
        }
    }

    /**
     * ワールド切替時に爆弾ネズミの追跡状態・軍艦キャッシュ・野生ネズミ CDO を初期化する。
     */
    function handleBombMiceWorldReset() {
        trackedBombMice.forEach(function (oldMouse) {
            if (oldMouse && oldMouse.climbPhase !== 0) {
                exitBombMouseWallClimb(oldMouse, oldMouse.controller, 0.0);
            }
        });
        activeBombMiceSpells.clear();
        trackedBombMice.clear();
        trackedBombMouseMoveComps.clear();
        finishedBombMouseIds.clear();
        pendingBombMouseDetonations.length = 0;
        pendingDestroyControllers.length = 0;
        gangwayCache.clear();
        shipCache.valid = false;
        shipCache.warship = ptr(0);
        if (ratCdoSwapDepth === 0) {
            restoreWildRatCdoDefaults();
        }
    }

    /**
     * 毎 Tick の爆弾ネズミ制御を行う（軍艦キャッシュ更新・CDO 復元監視・未登録個体の補完登録・追尾・接近 0.4 秒起爆）。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     * @param {NativePointer} gameStatePtr - 現在の ADH_GameState ポインタ。
     */
    function onBombMiceTick(wt, gameStatePtr) {
        updateWarshipCache(gameStatePtr);

        // 防御的整合チェック: SpawnAI 外で BP_Prey_Rat CDO が変更されたままにならないよう復元
        if (ratCdoSwapDepth === 0) {
            restoreWildRatCdoDefaults();
        }
        // 破棄済み爆弾ネズミの専用 AAIController を安全に回収
        drainPendingDestroyControllers(wt.world);

        var explorerTargets = null;
        var targetablePool = null;

        /**
         * 生存探検家一覧を Tick 内で初回のみ遅延収集して返す。
         * @returns {Array<Object>} 生存探検家一覧。
         */
        function getExplorers() {
            if (explorerTargets === null) {
                explorerTargets = collectLivingExplorerTargets();
                targetablePool = buildTargetableExplorerPool(explorerTargets);
            }
            return explorerTargets;
        }

        /**
         * 優先ターゲット候補配列を Tick 内で初回のみ遅延構築して返す。
         * @returns {Array<Object>} 優先ターゲット候補配列。
         */
        function getTargetPool() {
            getExplorers();
            return targetablePool;
        }

        // 1) アクティブな TS_BombMice_C の SummonedAIs に未登録個体があれば補完登録（主登録は SpawnAI onLeave）
        if (activeBombMiceSpells.size > 0) {
            var spells = Array.from(activeBombMiceSpells.entries());
            for (var i = 0; i < spells.length; i++) {
                var sk = spells[i][0];
                var sEntry = spells[i][1];
                if (!sEntry || !sEntry.spell || sEntry.spell.isNull() || core.isPendingKill(sEntry.spell)) {
                    activeBombMiceSpells.delete(sk);
                    continue;
                }
                var preferredTarget = sEntry.spell.add(OFFSETS.UDH_TotemSpell_Summoning_CurrentCastingTarget).readPointer();
                var aiArr = sEntry.spell.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIs);
                var aiData = aiArr.readPointer();
                var aiNum = aiArr.add(8).readS32();
                if (!aiData.isNull() && aiNum > 0 && aiNum <= 64) {
                    for (var j = 0; j < aiNum; j++) {
                        var rat = aiData.add(j * 8).readPointer();
                        if (rat.isNull() || core.isPendingKill(rat)) {
                            continue;
                        }
                        registerSummonedBombMouse(rat, sk, sEntry.instigatorHuman, preferredTarget, wt.timeSeconds, getTargetPool());
                    }
                }
            }
        }

        if (trackedBombMice.size === 0) {
            return;
        }

        // 2) 各爆弾ネズミを 1 体ずつ独立に駆動（純 JS NavMesh 追尾・個体別接近検知・0.4 秒引火タイマー・単独起爆）
        var explorers = getExplorers();
        var pool = getTargetPool();
        var mice = Array.from(trackedBombMice.values());
        for (var k = 0; k < mice.length; k++) {
            var rawEntry = mice[k];
            if (!rawEntry) {
                continue;
            }
            var mEntry = getTrackedBombMouse(rawEntry.rat);
            if (!mEntry) {
                continue;
            }
            if ((ADH_Character_IsAlive(mEntry.rat) & 1) === 0) {
                defuseBombMouse(mEntry, 'not_alive');
                continue;
            }
            var rLoc = core.getActorLocation(mEntry.rat);
            if (mEntry.fusing) {
                if (wt.timeSeconds >= mEntry.fuseAt) {
                    detonateBombMouse(mEntry);
                    continue;
                }
                // 引火中（0.4 秒）も追尾を継続し、全力疾走中の探検家へ張り付いて起爆する
                driveBombMousePathfinding(wt.world, mEntry, rLoc, pool, wt.timeSeconds);
                continue;
            }
            driveBombMousePathfinding(wt.world, mEntry, rLoc, pool, wt.timeSeconds);
            if (!rLoc || explorers.length === 0) {
                continue;
            }
            for (var c = 0; c < explorers.length; c++) {
                if (core.distance3D(rLoc, explorers[c].loc) <= CONFIG.bombMiceTriggerRadiusUU) {
                    mEntry.fusing = true;
                    mEntry.fuseAt = wt.timeSeconds + CONFIG.bombMiceFuseSec;
                    core.log('[TS_BombMice] 個体引火開始 id=' + mEntry.identityKey +
                        ' t=' + wt.timeSeconds.toFixed(2) + ' fuseAt=' + mEntry.fuseAt.toFixed(2));
                    break;
                }
            }
        }
    }

    /**
     * ADH_AnimalCharacter::TakeDamage の置換ハンドラ。
     * 爆弾ネズミ同士の爆風連鎖および DT_CannibalBite_C 由来ダメージを無効化する（野生ネズミは素通し）。
     * @param {NativePointer} animalPtr - 被弾した ADH_AnimalCharacter ポインタ。
     * @param {number} damageAmount - ダメージ量。
     * @param {NativePointer} damageEventPtr - FDamageEvent ポインタ。
     * @param {NativePointer} instigatorPtr - 加害コントローラポインタ。
     * @param {NativePointer} damageCauserPtr - 加害アクターポインタ。
     * @returns {number} 適用ダメージ量。
     */
    function handleAnimalTakeDamage(animalPtr, damageAmount, damageEventPtr, instigatorPtr, damageCauserPtr) {
        try {
            var bombEntry = getTrackedBombMouse(animalPtr);
            if (bombEntry) {
                // 他個体の起爆処理中、または DT_CannibalBite_C 由来ダメージを無効化
                if (inBombMouseDetonation > 0) {
                    return 0.0;
                }
                if (damageEventPtr && !damageEventPtr.isNull()) {
                    var dtCls = getDtCannibalBiteClass();
                    var dmgTypePtr = damageEventPtr.add(OFFSETS.FDamageEvent_DamageTypeClass).readPointer();
                    if (!dtCls.isNull() && !dmgTypePtr.isNull() && dmgTypePtr.equals(dtCls)) {
                        return 0.0;
                    }
                }
            }
        } catch (e) {}
        return origAnimalTakeDamage
            ? origAnimalTakeDamage(animalPtr, damageAmount, damageEventPtr, instigatorPtr, damageCauserPtr)
            : 0.0;
    }

    /**
     * UDH_TotemSpell_Summoning::SpawnAI 入口フック。
     * 爆弾ネズミ召喚中のみ BP_Prey_Rat CDO のコントローラ・陣営を一時差し替えする。
     * @param {NativePointer[]} args - フック引数配列（args[0]: UDH_TotemSpell_Summoning*）。
     */
    function onSummoningSpawnAiEnter(args) {
        this.didSwap = false;
        this.spellPtr = ptr(0);
        this.prevAiCount = 0;
        try {
            var spellPtr = args[0];
            if (core.readObjectClassName(spellPtr) !== 'TS_BombMice_C') {
                return;
            }
            var ratCls = cachedClasses.bpPreyRat;
            if (ratCls.isNull()) {
                ratCls = core.loadVanillaClass(VANILLA_PATHS.BP_Prey_Rat);
                cachedClasses.bpPreyRat = ratCls;
            }
            if (ratCls.isNull()) {
                return;
            }
            captureWildRatCdoDefaultsOnce(ratCls);
            var ratCdo = ratCls.add(BASE_OFFSETS.UClass_ClassDefaultObject).readPointer();
            if (ratCdo.isNull() || core.isPendingKill(ratCdo)) {
                return;
            }
            var desiredCtrlCls = spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_AIControllerClass).readPointer();
            this.spellPtr = spellPtr;
            var aiArr = spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIs);
            var aiNum = aiArr.add(8).readS32();
            this.prevAiCount = (aiNum >= 0 && aiNum <= 64) ? aiNum : 0;

            ratCdoSwapDepth++;
            this.didSwap = true;
            ratCdo.add(OFFSETS.APawn_AutoPossessAI).writeU8(1); // ワールド配置時自動憑依（SpawnDefaultController 委譲）
            ratCdo.add(OFFSETS.ADH_Character_TeamID).writeU8(3); // 敵対陣営（食人鬼陣営）
            if (!desiredCtrlCls.isNull() && !core.isPendingKill(desiredCtrlCls)) {
                ratCdo.add(OFFSETS.APawn_AIControllerClass).writePointer(desiredCtrlCls);
            }
        } catch (e) {
            if (this.didSwap) {
                ratCdoSwapDepth = Math.max(0, ratCdoSwapDepth - 1);
                if (ratCdoSwapDepth === 0) {
                    restoreWildRatCdoDefaults();
                }
                this.didSwap = false;
            }
        }
    }

    /**
     * UDH_TotemSpell_Summoning::SpawnAI 出口フック。
     * BP_Prey_Rat CDO を即座に野生ネズミ既定値へ復元し、新規召喚個体のみを爆弾ネズミとして登録する。
     */
    function onSummoningSpawnAiLeave() {
        try {
            if (this.didSwap) {
                ratCdoSwapDepth = Math.max(0, ratCdoSwapDepth - 1);
                if (ratCdoSwapDepth === 0) {
                    restoreWildRatCdoDefaults();
                }
            }
            if (this.spellPtr && !this.spellPtr.isNull() && !core.isPendingKill(this.spellPtr)) {
                var sk = this.spellPtr.toString();
                var sEntry = activeBombMiceSpells.get(sk);
                var instigatorHuman = sEntry ? sEntry.instigatorHuman : core.getHumanFromPlayerState(core.resolveCasterPlayerState(this.spellPtr, ptr(0)));
                var preferredTarget = this.spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_CurrentCastingTarget).readPointer();
                var aiArr = this.spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIs);
                var aiData = aiArr.readPointer();
                var aiNum = aiArr.add(8).readS32();
                var wt = core.getWorldAndTime();
                if (!aiData.isNull() && aiNum > this.prevAiCount && aiNum <= 64) {
                    var targetPool = buildTargetableExplorerPool(collectLivingExplorerTargets());
                    for (var j = this.prevAiCount; j < aiNum; j++) {
                        var newRat = aiData.add(j * 8).readPointer();
                        registerSummonedBombMouse(newRat, sk, instigatorHuman, preferredTarget, wt.timeSeconds, targetPool);
                    }
                }
            }
        } catch (e) {}
    }

    /**
     * ADH_AnimalCharacter::Destroyed 入口フック。破棄された爆弾ネズミを即座に追跡解除する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_AnimalCharacter*）。
     */
    function onAnimalDestroyedEnter(args) {
        try {
            var animalPtr = args[0];
            var entry = getTrackedBombMouse(animalPtr);
            if (entry) {
                defuseBombMouse(entry, 'destroyed');
            }
        } catch (e) {}
    }

    /**
     * UCharacterMovementComponent::IsWalkable 入口フック（爆弾ネズミの受動物理による登船防止ガード）。
     * @param {NativePointer[]} args - フック引数配列（args[0]: MoveComp*, args[1]: FHitResult*）。
     */
    function onIsWalkableEnter(args) {
        this.blockShipWalk = false;
        try {
            var mc = args[0];
            if (!mc || mc.isNull()) {
                return;
            }
            var entry = trackedBombMouseMoveComps.get(mc.toString());
            if (!entry) {
                return; // プレイヤー・野生ネズミ・その他野生動物は O(1) で即時素通し
            }
            var hitPtr = args[1];
            if (!hitPtr || hitPtr.isNull() || (hitPtr.readU8() & 1) === 0) {
                return;
            }
            var hitActor = core.resolveWeakObject(hitPtr.add(OFFSETS.FHitResult_Actor));
            var hitComp = core.resolveWeakObject(hitPtr.add(OFFSETS.FHitResult_Component));
            if (isWarshipOrGangwayActor(hitActor, hitComp)) {
                if (!entry.startedOnShip) {
                    // 船外召喚の爆弾ネズミは船殻・舷梯・甲板縁を一切歩行不可
                    this.blockShipWalk = true;
                } else {
                    var hitNormZ = hitPtr.add(OFFSETS.FHitResult_ImpactNormal + 8).readFloat();
                    if (Number.isFinite(hitNormZ) && hitNormZ < 0.71) {
                        // 船上召喚個体でも急傾斜（船縁・マスト等）は登らせない
                        this.blockShipWalk = true;
                    }
                }
            }
        } catch (e) {}
    }

    /**
     * UCharacterMovementComponent::IsWalkable 出口フック。登船遮断フラグ成立時に false（0）を返す。
     * @param {InvocationReturnValue} retval - 戻り値ラッパー。
     */
    function onIsWalkableLeave(retval) {
        try {
            if (this.blockShipWalk) {
                retval.replace(ptr(0));
            }
        } catch (e) {}
    }

    // ========================================================================
    // 3. 爆弾ネズミ専用フック登録・基盤ディスパッチャ登録
    // ========================================================================

    origAnimalTakeDamage = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.ADH_AnimalCharacter_TakeDamage), animalTakeDamageCb),
        'float', ['pointer', 'float', 'pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );

    Interceptor.attach(moduleBase.add(RVA.UDH_TotemSpell_Summoning_SpawnAI), {
        onEnter: onSummoningSpawnAiEnter,
        onLeave: onSummoningSpawnAiLeave
    });
    Interceptor.attach(moduleBase.add(RVA.ADH_AnimalCharacter_Destroyed), {
        onEnter: onAnimalDestroyedEnter
    });
    // 受動物理による登船防止ガード（食人鬼登攀補強.js と安全共存: 0x241D1E0 の onLeave 総数 <= 2）
    Interceptor.attach(moduleBase.add(RVA.UCharacterMovementComponent_IsWalkable), {
        onEnter: onIsWalkableEnter,
        onLeave: onIsWalkableLeave
    });

    // QuickJS GC 保護のため基盤の常駐配列へも参照を保持
    core.pinnedCallbacks.push.apply(core.pinnedCallbacks, pinnedCallbacks);

    core.registerSpell({
        spec: SPELL_SPEC,
        configureCdo: configureBombMiceCdo,
        afterNativeDoSpellEffects: handleBombMiceAfterNativeDoSpellEffects,
        onExpired: handleBombMiceOnExpired,
        suppressDefaultOnCast: false,
        suppressDefaultOnExpired: false,
        onTick: onBombMiceTick,
        onDied: handleBombMiceOnDied,
        onWorldReset: handleBombMiceWorldReset
    });
})();
