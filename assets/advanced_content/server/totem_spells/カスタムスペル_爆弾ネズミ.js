/**
 * @file カスタムスペル「爆弾ネズミ（TS_BombMice_C）」実装パッチ。
 * バニラネズミ（BP_Prey_Rat）を召喚しつつ CDO を即座に野生ネズミ既定値へ復元し、
 * 純 JS 専用 AAIController による 4 段階 NavMesh 経路探索、30 m 以内の歩行可能 NavMesh 経路優先判定（ヒステリシス・1 秒キャッシュ・A* 予算制御付き）、
 * 30 m（3000 UU）レンジ対応・2 リング低障害物左右迂回バイパス（足元基準レイ・ヒステリシス・3 秒失敗側記憶・予算繰延付き）、
 * 78 度斜面踏破・実カプセル身長基準の段階的垂直登攀（<75 度傾角復帰・天面着地即終了・高崖加速対応）、3 層軍艦・舷梯登船防止ガード、
 * ゼロ CDO 改変の遅延爆発スポーン（Damage=7.5）、接近 0.4 秒起爆（撃破・死亡時は非起爆解除）、および個体別 90 秒＋3〜15 秒ランダム揺らぎによる自然死亡処理を行う。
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
    // 途中満了後に進行中 EQS コールバック（SpawnAI 0xE8477D）が再試行タイマーを再武装しないよう停止させる番兵値
    var EXPIRED_SPAWN_COUNT_SENTINEL = 9999;
    // ホットパスの配列再確保を避ける固定探査テーブル（足元基準比率）
    var FORWARD_PROBE_HEIGHT_RATIOS = [0.30, 0.85];

    // 爆弾ネズミ（TS_BombMice）パラメータ: 召喚ネズミ移動物理 + 純 JS 専用 NavMesh 経路探索 + 30 m 左右迂回 + 段階的登攀 + 軍艦ガード
    var CONFIG = {
        bombMiceCooldownSec: 300.0,
        // スペル本体の ActiveSpells 滞留上限（全個体スポーン完了時は bombMiceMinActiveSec 以降に即 Expire、EQS 停滞時の安全上限 6.0 秒）
        bombMiceDurationSec: 6.0,
        bombMiceMinActiveSec: 0.35,
        // 召喚個体ごとの最大生存時間（UWorld::TimeSeconds 基準、90 秒＋個体別 3〜15 秒揺らぎで非起爆のまま自然死亡させる）
        bombMiceMaxLifetimeSec: 90.0,
        bombMiceLifetimeJitterMinSec: 3.0,
        bombMiceLifetimeJitterMaxSec: 15.0,
        bombMiceLifetimeKillDamage: 9999.0,
        bombMiceSummonRetrySec: 0.15,
        bombMiceCountByTier: { 2: 7, 3: 10, 4: 13 },
        // 実測カプセル寸法フォールバック（BP_Prey_Rat: hh=24, H=48, R=15 / BP_HumanCharacter: hh=88）
        bombMiceDefaultCapsuleHalfHeightUU: 24.0,
        bombMiceDefaultCapsuleRadiusUU: 15.0,
        bombMiceDefaultTargetHalfHeightUU: 88.0,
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
        // モデル身長（48 UU）基準の控えめな跳躍（頂点約 55 UU ≈ 1.15×H で過大な飛び上がりを抑止）
        bombMiceVaultVelZ: 330.0,
        bombMiceVaultVelXY: 360.0,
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
        // 30 m（3000 UU）以内の完全歩行可能 NavMesh 経路優先（+300 UU ヒステリシス・1 秒キャッシュ・1 Tick 最大 1 回 A* 上限）
        bombMiceWalkableNavMaxDistUU: 3000.0,
        bombMiceWalkableNavHysteresisUU: 300.0,
        bombMiceWalkableNavHysteresisTtlSec: 4.0,
        bombMiceNavQueryFastRejectMarginUU: 600.0,
        bombMiceMaxNavQueriesPerTick: 1,
        bombMiceNavCacheTtlSec: 1.0,
        bombMiceNavCacheInvalidateMoveUU: 250.0,
        // 30 m（3000 UU）レンジ対応・2 リング低障害物左右迂回バイパス設定（Gold 6133 2C4G 向け厳格予算: 1 Tick 最大 12 レイ）
        bombMiceLateralMaxRangeUU: 3000.0,
        bombMiceMaxLateralTracesPerTick: 12,
        bombMiceLateralMinBudgetToStart: 9,
        bombMiceLateralMaxProbeTraces: 12,
        bombMiceLateralMaxPawnRetriesPerProbe: 2,
        bombMiceLateralBudgetDeferSec: 0.01,
        bombMiceLateralMaxBudgetDefers: 14,
        bombMiceLowSpeedThresholdUU: 115.0,
        bombMiceLowSpeedTriggerSec: 0.30,
        bombMiceLowSpeedCheckIntervalSec: 0.15,
        bombMiceLateralForwardProbeDistUU: 140.0,
        bombMiceLateralHighCheckDistUU: 160.0,
        bombMiceLateralRing1OffsetUU: 95.0,
        bombMiceLateralRing2OffsetUU: 215.0,
        bombMiceLateralMinSideClearUU: 65.0,
        bombMiceLateralShoulderFwdDistUU: 240.0,
        bombMiceLateralMinShoulderClearUU: 125.0,
        bombMiceLateralGroundDropMaxUU: 160.0,
        bombMiceLateralHysteresisBonusUU: 130.0,
        bombMiceLateralSideMemorySec: 3.5,
        bombMiceLateralFailSideMemorySec: 3.0,
        bombMiceLateralFailSidePenaltyUU: 220.0,
        bombMiceLateralPhase1MaxSec: 0.65,
        bombMiceLateralTtlSec: 1.25,
        bombMiceLateralStallCheckSec: 0.40,
        bombMiceLateralStallMinMoveUU: 35.0,
        bombMiceLateralWpAcceptUU: 55.0,
        bombMiceLateralCooldownSec: 0.55,
        bombMiceLateralProbeCooldownSec: 0.55,
        bombMiceLateralFailCooldownSec: 1.80,
        bombMiceLateralMaxConsecutiveFails: 2,
        bombMiceLateralTallCliffFootDzUU: 180.0,
        // 足元基準高度差（footDz）閾値およびモデル身長基準の段階的登攀設定（Gold 6133 2C4G: 1 Tick 最大 4 検査）
        bombMiceElevatedFootDzUU: 85.0,
        bombMiceElevatedMaxXyUU: 3000.0,
        bombMiceCloseWallXyUU: 900.0,
        bombMiceMinCloseProgressUU: 90.0,
        bombMiceMinZProgressUU: 45.0,
        bombMiceMaxClimbChecksPerTick: 4,
        bombMiceClimbFlySpeed: 900.0,
        bombMiceClimbSegHeightRatio: 0.85,
        bombMiceClimbLipHalfSegRatio: 0.45,
        bombMiceClimbTallSegRatio: 1.50,
        bombMiceClimbVelZInitial: 220.0,
        bombMiceClimbVelZCliff: 420.0,
        bombMiceClimbVelXY: 210.0,
        bombMiceClimbApproachVelXY: 260.0,
        bombMiceClimbPreProbeElevatedMaxDistUU: 420.0,
        bombMiceClimbRimAbortMarginMinUU: 95.0,
        bombMiceClimbRimAbortMarginHeightMult: 1.25,
        bombMiceClimbBackoffVelXY: 190.0,
        bombMiceClimbBackoffVelZ: 210.0,
        bombMiceClimbBackoffSec: 0.24,
        bombMiceClimbNoZMaxCount: 6,
        bombMiceClimbTallCheckIntervalSec: 0.22,
        bombMiceCrestVelXY: 380.0,
        bombMiceCrestVelZ: -40.0,
        bombMiceCrestDurationSec: 0.32,
        bombMiceCrestTouchdownDelaySec: 0.08,
        bombMiceCrestTouchdownIntervalSec: 0.08,
        bombMiceCrestTouchdownFloorDistUU: 18.0,
        bombMiceClimbMaxDurationSec: 18.0,
        bombMiceClimbMaxZGainUU: 6500.0,
        bombMiceClimbCooldownSec: 0.85,
        // 密閉建物・塔外壁登攀抑止（汎用幾何＋NavMesh 判定: ターゲット頭上外壁・下向き天井・4.5 秒バックオフ）
        bombMiceEnclosedWallAboveTargetZUU: 90.0,
        bombMiceEnclosedCeilingCheckZUU: 320.0,
        bombMiceEnclosedSameWallSlackUU: 220.0,
        bombMiceEnclosedClimbBackoffSec: 4.5,
        bombMiceClimbFlatObstacleMaxZUU: 150.0,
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
        UGameplayStatics_ApplyDamage: 0x2555870,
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
        ACharacter_CapsuleComponent: 0x290,
        ACharacter_BasedMovement: 0x298,
        UCapsuleComponent_CapsuleHalfHeight: 0x468,
        UCapsuleComponent_CapsuleRadius: 0x46C,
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
        ADH_Character_CurrentHealth: 0x94C,
        ADH_Character_TeamID: 0x955,
        ADH_AnimalCharacter_StuckSpeed: 0x9B0,
        ADH_AnimalCharacter_StuckTime: 0x9B4,
        ADH_AnimalCharacter_Summoner: 0x9D8,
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
        UDH_TotemSpell_Summoning_CurrentCastingTarget: 0x1C8,
        UDH_TotemSpell_Summoning_SpawnCount: 0x1EC
    };

    var VANILLA_PATHS = {
        TS_CannibalAttack: '/Game/Blueprints/Game/Totems/TS_CannibalAttack.TS_CannibalAttack_C',
        BP_Prey_Rat: '/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C',
        BP_Explosion_Gunpowder_OffShip: '/Game/Blueprints/Game/BP_Explosion_Gunpowder_OffShip.BP_Explosion_Gunpowder_OffShip_C',
        DT_CannibalBite: '/Game/Blueprints/Game/DamageTypes/DT_CannibalBite.DT_CannibalBite_C',
        NavQuery_NoClimb: '/Game/Blueprints/AI/NavQuery_NoClimb.NavQuery_NoClimb_C'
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
        maxConcurrentPerPlayer: 0,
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
    var UGameplayStatics_ApplyDamage = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_ApplyDamage), 'float', ['pointer', 'float', 'pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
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
    var zeroHitBytes = new Array(0xA0).fill(0);

    // UClass キャッシュ・爆弾ネズミ管理テーブル・軍艦キャッシュ
    var cachedClasses = {
        bpPreyRat: ptr(0),
        bpExplosion: ptr(0),
        dtCannibalBite: ptr(0),
        aiController: ptr(0),
        warship: ptr(0),
        navQueryNoClimb: ptr(0),
        navQueryNoClimbTried: false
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
    // Gold 6133 2C4G サーバー向け: 1 Tick あたりの左右探査レイ・段階的登攀検査・NavMesh A* 予算とパック分散カウンタ
    var tickLateralTracesRemaining = CONFIG.bombMiceMaxLateralTracesPerTick;
    var tickClimbChecksRemaining = CONFIG.bombMiceMaxClimbChecksPerTick;
    var tickNavQueriesRemaining = CONFIG.bombMiceMaxNavQueriesPerTick;
    var ratSpawnCounter = 0;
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
     * NavArea_Climb（氷壁・梯子用 NavLink_Climb）を除外する NavQuery_NoClimb_C を遅延取得してキャッシュする。
     * 氷壁上の登攀リンクを「歩行可能な 30 m 以内経路」と誤認する不具合を防ぐ。
     * @returns {NativePointer} UNavQuery_NoClimb_C ポインタ（取得不可時は NULL）。
     */
    function getNoClimbNavFilterClass() {
        if (!cachedClasses.navQueryNoClimb.isNull()) {
            if (!core.isPendingKill(cachedClasses.navQueryNoClimb)) {
                return cachedClasses.navQueryNoClimb;
            }
            cachedClasses.navQueryNoClimb = ptr(0);
            cachedClasses.navQueryNoClimbTried = false;
        }
        if (cachedClasses.navQueryNoClimbTried) {
            return ptr(0);
        }
        cachedClasses.navQueryNoClimbTried = true;
        try {
            var cls = core.loadVanillaClass(VANILLA_PATHS.NavQuery_NoClimb);
            if (cls && !cls.isNull() && !core.isPendingKill(cls)) {
                cachedClasses.navQueryNoClimb = cls;
                return cls;
            }
        } catch (e) {}
        return ptr(0);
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
     * ECC_Pawn チャンネルで単一レイキャストを実行し、衝突有無・軍艦/ポーン判定・距離・法線を返す。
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
            if (ignoreB && !ignoreB.isNull() && !core.isPendingKill(ignoreB)) {
                FCollisionQueryParams_AddIgnoredActor(queryParamsBuf, ignoreB);
            }
            if (ignoreC && !ignoreC.isNull() && !core.isPendingKill(ignoreC)) {
                FCollisionQueryParams_AddIgnoredActor(queryParamsBuf, ignoreC);
            }
            if (ignoreD && !ignoreD.isNull() && !core.isPendingKill(ignoreD)) {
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
            var hitActor = core.resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Actor));
            var hitComp = core.resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Component));
            var dist = traceHitBuf.add(OFFSETS.FHitResult_Distance).readFloat();
            var normX = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal).readFloat();
            var normY = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal + 4).readFloat();
            var normZ = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal + 8).readFloat();
            return {
                hit: true,
                startPenetrating: (hitFlags & 0x02) !== 0,
                isShip: isWarshipOrGangwayActor(hitActor, hitComp),
                isPawn: !hitActor.isNull() && core.isA(hitActor, core.getPawnClass()),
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
     * 群れで密集する味方ネズミポーンを最大 2 体まで透過除外しつつ地形・氷壁・船体へのレイキャストを実行する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {NativePointer} selfRat - 発射元ネズミポインタ。
     * @param {NativePointer} targetPtr - ターゲットポインタ。
     * @param {number} sx - 始点 X。
     * @param {number} sy - 始点 Y。
     * @param {number} sz - 始点 Z。
     * @param {number} ex - 終点 X。
     * @param {number} ey - 終点 Y。
     * @param {number} ez - 終点 Z。
     * @returns {{hit: boolean, startPenetrating: boolean, isShip: boolean, isPawn: boolean, hitActor: NativePointer, dist: number, normX: number, normY: number, normZ: number}} レイキャスト結果。
     */
    function traceWallRayIgnorePawns(worldPtr, selfRat, targetPtr, sx, sy, sz, ex, ey, ez) {
        var r = traceSinglePawnRay(worldPtr, selfRat, targetPtr, sx, sy, sz, ex, ey, ez);
        if (r.hit && r.isPawn && !r.hitActor.isNull()) {
            var pawn1 = r.hitActor;
            r = traceSinglePawnRay(worldPtr, selfRat, targetPtr, sx, sy, sz, ex, ey, ez, pawn1);
            if (r.hit && r.isPawn && !r.hitActor.isNull() && !r.hitActor.equals(pawn1)) {
                r = traceSinglePawnRay(worldPtr, selfRat, targetPtr, sx, sy, sz, ex, ey, ez, pawn1, r.hitActor);
            }
        }
        return r;
    }

    /**
     * ACharacter の CapsuleComponent（+0x290）から実スケールの半高・全高・半径を読み取る。
     * 取得失敗時や異常値時は検証済みのフォールバック寸法を返す。
     * @param {NativePointer} actorPtr - 対象 ACharacter ポインタ。
     * @param {number} fallbackHalfHeight - 半高フォールバック値（UU）。
     * @param {number} fallbackRadius - 半径フォールバック値（UU）。
     * @returns {{halfHeight: number, fullHeight: number, radius: number}} 実カプセル寸法。
     */
    function readActorCapsuleMetrics(actorPtr, fallbackHalfHeight, fallbackRadius) {
        var hh = fallbackHalfHeight;
        var rad = fallbackRadius;
        if (actorPtr && !actorPtr.isNull() && !core.isPendingKill(actorPtr)) {
            try {
                var capComp = actorPtr.add(OFFSETS.ACharacter_CapsuleComponent).readPointer();
                if (capComp && !capComp.isNull() && !core.isPendingKill(capComp)) {
                    var rawHH = capComp.add(OFFSETS.UCapsuleComponent_CapsuleHalfHeight).readFloat();
                    var rawR = capComp.add(OFFSETS.UCapsuleComponent_CapsuleRadius).readFloat();
                    var sx = Math.abs(capComp.add(OFFSETS.USceneComponent_ComponentToWorldScale).readFloat());
                    var sy = Math.abs(capComp.add(OFFSETS.USceneComponent_ComponentToWorldScale + 4).readFloat());
                    var sz = Math.abs(capComp.add(OFFSETS.USceneComponent_ComponentToWorldScale + 8).readFloat());
                    var scaleZ = (Number.isFinite(sz) && sz >= 0.2 && sz <= 5.0) ? sz : 1.0;
                    var scaleXY = (Number.isFinite(sx) && Number.isFinite(sy) && Math.max(sx, sy) >= 0.2 && Math.max(sx, sy) <= 5.0)
                        ? Math.max(sx, sy)
                        : 1.0;
                    if (Number.isFinite(rawHH) && rawHH >= 8.0 && rawHH <= 250.0) {
                        hh = rawHH * scaleZ;
                    }
                    if (Number.isFinite(rawR) && rawR >= 5.0 && rawR <= 150.0) {
                        rad = rawR * scaleXY;
                    }
                }
            } catch (e) {}
        }
        return {
            halfHeight: hh,
            fullHeight: hh * 2.0,
            radius: rad
        };
    }

    /**
     * 爆弾ネズミの足元基準 2 高度（脛 0.30×H・頭部 0.85×H）および必要時の上部崖面へ前方レイを飛ばし、軍艦・急壁の有無を調査する。
     * 密集する味方ネズミポーンを最大 2 体まで透過除外して地形・氷壁・船体を正確に判定する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} targetPtr - 除外ターゲットポインタ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 基準座標。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} [maxDistOverride] - 探索距離上書き（省略時はモデル寸法基準）。
     * @param {boolean} [allowUpperCheck] - 脛・頭が雪の裾斜面・張り出し下で急壁を捉えない場合に上部崖面レイ 1 本を追加するか。
     * @param {number} [maxUpperDz] - 上部崖面レイの最大相対高度（UU）。
     * @returns {{hitShip: boolean, hitSteepWall: boolean, shinSteep: boolean, shinDist: number, headSteep: boolean, headDist: number, headAny: boolean, upperSteep: boolean, minWallDist: number}} 前方壁面探査結果。
     */
    function probeBombMouseSegmentWall(worldPtr, mEntry, targetPtr, fromLoc, ux, uy, maxDistOverride, allowUpperCheck, maxUpperDz) {
        var res = {
            hitShip: false,
            hitSteepWall: false,
            shinSteep: false,
            shinDist: 99999.0,
            headSteep: false,
            headDist: 99999.0,
            headAny: false,
            upperSteep: false,
            minWallDist: 99999.0
        };
        if (!worldPtr || worldPtr.isNull() || !mEntry || !fromLoc) {
            return res;
        }
        var hh = mEntry.capsuleHalfHeight || CONFIG.bombMiceDefaultCapsuleHalfHeightUU;
        var fullH = mEntry.capsuleHeight || (hh * 2.0);
        var rad = mEntry.capsuleRadius || CONFIG.bombMiceDefaultCapsuleRadiusUU;
        var footZ = fromLoc.z - hh;
        var maxDist = (typeof maxDistOverride === 'number' && Number.isFinite(maxDistOverride) && maxDistOverride > 0.0)
            ? maxDistOverride
            : (rad + Math.max(60.0, fullH * 0.90));

        for (var i = 0; i < FORWARD_PROBE_HEIGHT_RATIOS.length; i++) {
            var z = footZ + fullH * FORWARD_PROBE_HEIGHT_RATIOS[i];
            var r = traceWallRayIgnorePawns(
                worldPtr, mEntry.rat, targetPtr,
                fromLoc.x, fromLoc.y, z,
                fromLoc.x + ux * maxDist, fromLoc.y + uy * maxDist, z
            );
            if (r.hit && !r.isPawn) {
                if (r.isShip) {
                    res.hitShip = true;
                }
                var isSteep = (r.normZ < WALKABLE_SLOPE_COS_78);
                if (isSteep) {
                    res.hitSteepWall = true;
                    res.minWallDist = Math.min(res.minWallDist, r.dist);
                }
                if (i === 0) {
                    res.shinDist = r.dist;
                    res.shinSteep = isSteep;
                } else {
                    res.headAny = true;
                    res.headDist = r.dist;
                    res.headSteep = isSteep;
                }
            }
        }

        // 雪の裾斜面（55〜77 度）や氷庇直下で脛・頭レイが急壁に届かない場合、上部崖面を 1 レイ確認
        if (!res.hitShip && allowUpperCheck && !res.shinSteep && !res.headSteep) {
            var upperCap = (typeof maxUpperDz === 'number' && Number.isFinite(maxUpperDz) && maxUpperDz > 0.0)
                ? maxUpperDz
                : Math.max(150.0, fullH * 2.8);
            var upperOffset = Math.min(upperCap, Math.max(150.0, fullH * 2.8));
            if (upperOffset > fullH * 0.85 + 20.0) {
                var zUpper = footZ + upperOffset;
                var rUpper = traceWallRayIgnorePawns(
                    worldPtr, mEntry.rat, targetPtr,
                    fromLoc.x, fromLoc.y, zUpper,
                    fromLoc.x + ux * maxDist, fromLoc.y + uy * maxDist, zUpper
                );
                if (rUpper.hit && !rUpper.isPawn) {
                    if (rUpper.isShip) {
                        res.hitShip = true;
                    } else if (rUpper.normZ < WALKABLE_SLOPE_COS_78) {
                        res.hitSteepWall = true;
                        res.upperSteep = true;
                        res.minWallDist = Math.min(res.minWallDist, rUpper.dist);
                    }
                }
            }
        }
        return res;
    }

    /**
     * 離陸前の氷壁・高崖検証を実行する。
     * 高所ターゲット時は NavMesh 境界後退（150〜380 UU）・雪の裾斜面（55〜77 度）・氷庇に対応するため
     * 最大 420 UU レンジで脛・頭・上部水平・斜め上向きレイを段階評価し、平地空地での誤飛行を抑止する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} targetPtr - 除外ターゲットポインタ。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {number} ux - 目標方向単位ベクトル X。
     * @param {number} uy - 目標方向単位ベクトル Y。
     * @param {number} distXY - 目標までの水平距離（UU）。
     * @param {number} footDz - 足元基準の高度差（targetFootZ - ratFootZ）。
     * @returns {Object} 離陸前壁面検証結果。
     */
    function probeBombMouseWallForEntry(worldPtr, mEntry, targetPtr, ratLoc, ux, uy, distXY, footDz) {
        var hh = mEntry.capsuleHalfHeight || CONFIG.bombMiceDefaultCapsuleHalfHeightUU;
        var fullH = mEntry.capsuleHeight || (hh * 2.0);
        var rad = mEntry.capsuleRadius || CONFIG.bombMiceDefaultCapsuleRadiusUU;
        var elevatedThresh = Math.max(CONFIG.bombMiceElevatedFootDzUU, fullH * 1.75);
        var isElevated = (footDz >= elevatedThresh);
        var normalDist = rad + Math.max(60.0, fullH * 0.90);
        var preProbeDist = isElevated
            ? Math.min(distXY, Math.max(normalDist, CONFIG.bombMiceClimbPreProbeElevatedMaxDistUU))
            : normalDist;
        var wall = probeBombMouseSegmentWall(
            worldPtr, mEntry, targetPtr, ratLoc, ux, uy,
            preProbeDist,
            isElevated,
            isElevated ? Math.max(150.0, footDz * 0.65) : 0.0
        );
        if (wall.hitShip || wall.hitSteepWall || !isElevated || footDz < CONFIG.bombMiceLateralTallCliffFootDzUU) {
            return wall;
        }
        // 大規模な雪の裾斜面奥の垂直氷壁を斜め上向きレイ 1 本で補完検知
        var footZ = ratLoc.z - hh;
        var diagStartZ = footZ + fullH * 0.85;
        var diagEndZ = footZ + Math.min(footDz * 0.85, Math.max(260.0, fullH * 4.5));
        var rDiag = traceWallRayIgnorePawns(
            worldPtr, mEntry.rat, targetPtr,
            ratLoc.x, ratLoc.y, diagStartZ,
            ratLoc.x + ux * preProbeDist, ratLoc.y + uy * preProbeDist, diagEndZ
        );
        if (rDiag.hit && !rDiag.isPawn) {
            if (rDiag.isShip) {
                wall.hitShip = true;
            } else if (rDiag.normZ < WALKABLE_SLOPE_COS_78) {
                wall.hitSteepWall = true;
                wall.upperSteep = true;
                wall.minWallDist = Math.min(wall.minWallDist, rDiag.dist);
            }
        }
        return wall;
    }

    /**
     * RootComponent のクォータニオンからアクターの水平前方単位ベクトル（XY）を直接算出する。
     * @param {NativePointer} actorPtr - 対象 AActor ポインタ。
     * @returns {{x: number, y: number}|null} 正規化済みの前方 XY ベクトル（取得不可時は null）。
     */
    function readActorForwardXY(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || core.isPendingKill(actorPtr)) {
            return null;
        }
        try {
            var root = actorPtr.add(BASE_OFFSETS.AActor_RootComponent).readPointer();
            if (root.isNull() || core.isPendingKill(root)) {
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
     * 障害物探査に用いる前方単位ベクトル（XY）を決定する。
     * NavMesh 経路に沿って曲がっている最中は個体向きを、通常追尾・部分経路時は目標方向を採用する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @param {number} moveStatus - AAIController::GetMoveStatus 戻り値。
     * @param {boolean} partialPath - 部分経路フラグ。
     * @returns {{ux: number, uy: number, distXY: number}|null} 前方単位ベクトルと目標水平距離。
     */
    function computeLateralProbeHeading(mEntry, ratLoc, targetLoc, moveStatus, partialPath) {
        var dx = targetLoc.x - ratLoc.x;
        var dy = targetLoc.y - ratLoc.y;
        var distXY = Math.sqrt(dx * dx + dy * dy);
        if (!Number.isFinite(distXY) || distXY <= 1.0) {
            return null;
        }
        var ux = dx / distXY;
        var uy = dy / distXY;
        if (moveStatus === 3 && !partialPath && mEntry.lastMoveTier === 1) {
            var actorFwd = readActorForwardXY(mEntry.rat);
            if (actorFwd && (actorFwd.x * ux + actorFwd.y * uy) < 0.60) {
                ux = actorFwd.x;
                uy = actorFwd.y;
            }
        }
        return { ux: ux, uy: uy, distXY: distXY };
    }

    /**
     * 指定側（-1: 左, +1: 右）の側方クリアランスと前方抜けを評価し、迂回候補（接地検証前）を返す。
     * 歩行可能な上り斜面は壁扱いせず傾斜路として受理し、軍艦 OBB・舷梯は即座に除外する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {number} footZ - 足元ワールド Z（ratLoc.z - hh）。
     * @param {number} fullH - 実カプセル全高（UU）。
     * @param {number} rad - 実カプセル半径（UU）。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} distXY - 目標水平距離（UU）。
     * @param {number} side - 探査側符号（-1: 左, +1: 右）。
     * @param {number} targetOffset - 目標横オフセット距離（UU）。
     * @param {number} startOffset - 検証済み内側横距離（Ring 1 は 0.0、Ring 2 は Ring 1 オフセット）。
     * @param {number|null} fwdObsDist - 前方障害物までの距離（コーナー引っ掛かり時は null）。
     * @param {number} obsNormX - 前方障害物法線 X。
     * @param {number} obsNormY - 前方障害物法線 Y。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {function(number, number, number, number, number, number, boolean): Object|null} runRay - 予算管理付きレイ実行関数。
     * @returns {Object} 評価結果（valid / latOpen / hitShip / side / wp1 / wp2 / shoulderZ / score / failedRecently / clearDist）。
     */
    function evaluateBombMouseLateralSide(
        mEntry, ratLoc, footZ, fullH, rad, ux, uy, distXY,
        side, targetOffset, startOffset, fwdObsDist, obsNormX, obsNormY, nowTimeSec, runRay
    ) {
        var sx = side * (-uy);
        var sy = side * ux;
        var zSideBase = footZ + fullH * 0.50;

        var latStartX = ratLoc.x + sx * startOffset;
        var latStartY = ratLoc.y + sy * startOffset;
        var latEndX = ratLoc.x + sx * targetOffset;
        var latEndY = ratLoc.y + sy * targetOffset;

        if (!mEntry.startedOnShip && isPointInShipOBB({ x: latEndX, y: latEndY, z: ratLoc.z }, 55.0, 20.0)) {
            return { valid: false, latOpen: false, hitShip: true };
        }

        var rSide = runRay(latStartX, latStartY, zSideBase, latEndX, latEndY, zSideBase, true);
        if (rSide === null) {
            return { valid: false, latOpen: false, hitShip: false, budgetExhausted: true };
        }
        if (rSide.isShip) {
            return { valid: false, latOpen: false, hitShip: true };
        }
        if (rSide.startPenetrating) {
            return { valid: false, latOpen: false, hitShip: false };
        }

        var effOffset = targetOffset;
        var shoulderZ = zSideBase;
        var latOpen = (!rSide.hit || rSide.isPawn);
        if (rSide.hit && !rSide.isPawn) {
            if (rSide.normZ >= WALKABLE_SLOPE_COS_78) {
                // 歩行可能な上り斜面は障害物ではなく傾斜路として一段高い位置から前方を探査する
                var slopeClear = Math.min(targetOffset, Math.max(startOffset + rSide.dist + 35.0, CONFIG.bombMiceLateralMinSideClearUU));
                effOffset = slopeClear;
                shoulderZ = zSideBase + Math.min(fullH * 0.85, 42.0);
                latOpen = true;
            } else {
                var totalSideClear = startOffset + rSide.dist;
                if (totalSideClear < CONFIG.bombMiceLateralMinSideClearUU) {
                    return { valid: false, latOpen: false, hitShip: false };
                }
                effOffset = totalSideClear - Math.max(24.0, rad * 1.60);
                if (effOffset < CONFIG.bombMiceLateralMinSideClearUU - 15.0) {
                    return { valid: false, latOpen: false, hitShip: false };
                }
                if (startOffset > 0.0 && effOffset <= startOffset + 25.0) {
                    return { valid: false, latOpen: false, hitShip: false };
                }
            }
        }

        var wp1 = {
            x: ratLoc.x + sx * effOffset,
            y: ratLoc.y + sy * effOffset,
            z: ratLoc.z
        };
        if (!mEntry.startedOnShip && isPointInShipOBB(wp1, 55.0, 20.0)) {
            return { valid: false, latOpen: false, hitShip: true };
        }

        var fwdLen = Math.min(CONFIG.bombMiceLateralShoulderFwdDistUU, Math.max(140.0, distXY - 40.0));
        var passX = wp1.x + ux * fwdLen;
        var passY = wp1.y + uy * fwdLen;
        if (!mEntry.startedOnShip && isPointInShipOBB({ x: passX, y: passY, z: ratLoc.z }, 55.0, 20.0)) {
            return { valid: false, latOpen: latOpen, hitShip: true };
        }

        var rFwd = runRay(wp1.x, wp1.y, shoulderZ, passX, passY, shoulderZ, true);
        if (rFwd === null) {
            return { valid: false, latOpen: latOpen, hitShip: false, budgetExhausted: true };
        }
        if (rFwd.isShip) {
            return { valid: false, latOpen: latOpen, hitShip: true };
        }
        if (rFwd.startPenetrating) {
            return { valid: false, latOpen: latOpen, hitShip: false };
        }

        var minFwdNeed = (fwdObsDist !== null)
            ? Math.min(Math.max(CONFIG.bombMiceLateralMinShoulderClearUU, fwdObsDist + 75.0), Math.max(100.0, distXY - 20.0))
            : Math.min(145.0, Math.max(100.0, distXY - 20.0));

        var fwdClear = fwdLen;
        if (rFwd.hit && !rFwd.isPawn) {
            if (rFwd.normZ >= WALKABLE_SLOPE_COS_78) {
                // 歩行可能な上り斜面へのヒットは通過可能なランプとして受理する
                fwdClear = Math.max(rFwd.dist + 95.0, fwdLen * 0.85);
            } else {
                fwdClear = rFwd.dist;
            }
        }
        if (fwdClear < minFwdNeed) {
            return { valid: false, latOpen: latOpen, hitShip: false };
        }

        var bypassFwd = Math.min(
            210.0,
            Math.max(115.0, (fwdObsDist !== null ? (fwdObsDist + 95.0) : 135.0)),
            Math.max(105.0, distXY - 45.0),
            Math.max(100.0, fwdClear - 25.0)
        );
        var wp2 = {
            x: wp1.x + ux * bypassFwd,
            y: wp1.y + uy * bypassFwd,
            z: ratLoc.z
        };
        if (!mEntry.startedOnShip && isPointInShipOBB(wp2, 55.0, 20.0)) {
            return { valid: false, latOpen: latOpen, hitShip: true };
        }

        var normalBias = (fwdObsDist !== null) ? (obsNormX * sx + obsNormY * sy) : 0.0;
        if (normalBias > 1.0) {
            normalBias = 1.0;
        } else if (normalBias < -1.0) {
            normalBias = -1.0;
        }
        var hysteresisBonus = (mEntry.lateralLastSide === side && nowTimeSec < (mEntry.lateralSideMemoryUntil || 0.0))
            ? CONFIG.bombMiceLateralHysteresisBonusUU
            : 0.0;
        var failedRecently = (mEntry.lateralFailedSide === side && nowTimeSec < (mEntry.lateralFailedSideUntil || 0.0));
        var failPenalty = failedRecently ? CONFIG.bombMiceLateralFailSidePenaltyUU : 0.0;
        var packPreferredSide = ((mEntry.internalIndex & 1) === 0) ? 1 : -1;
        var packBias = (side === packPreferredSide) ? 8.0 : 0.0;
        var score = fwdClear * 1.4 + effOffset * 0.35 + normalBias * 60.0 + hysteresisBonus - failPenalty + packBias;

        return {
            valid: true,
            latOpen: latOpen,
            hitShip: false,
            side: side,
            wp1: wp1,
            wp2: wp2,
            shoulderZ: shoulderZ,
            score: score,
            failedRecently: failedRecently,
            clearDist: Math.min(Math.max(95.0, (fwdObsDist !== null ? (fwdObsDist + 80.0) : 115.0)), Math.max(95.0, distXY - 35.0))
        };
    }

    /**
     * 側方迂回候補の足元安全性を下方レイ 1 本で検証し、実カプセル半高（groundHitZ + hh）の正確座標へ補正する。
     * 緩やかな上り斜面（最大 +55 UU / +1.15×H）も安全に受理する。
     * @param {Object} cand - 評価済み側方迂回候補。
     * @param {number} footZ - 爆弾ネズミの現在足元 Z。
     * @param {number} fullH - 実カプセル全高（UU）。
     * @param {number} hh - 実カプセル半高（UU）。
     * @param {function(number, number, number, number, number, number, boolean): Object|null} runRay - 予算管理付きレイ実行関数。
     * @returns {{ok: boolean, budgetExhausted: boolean}} 接地検証結果。
     */
    function verifyLateralCandidateGround(cand, footZ, fullH, hh, runRay) {
        if (!cand || !cand.valid) {
            return { ok: false, budgetExhausted: false };
        }
        var gStartZ = Math.max(footZ + Math.max(90.0, fullH * 1.35), cand.shoulderZ + fullH * 0.85);
        var gEndZ = footZ - Math.max(CONFIG.bombMiceLateralGroundDropMaxUU, fullH * 2.20);
        var rGround = runRay(cand.wp1.x, cand.wp1.y, gStartZ, cand.wp1.x, cand.wp1.y, gEndZ, true);
        if (rGround === null) {
            return { ok: false, budgetExhausted: true };
        }
        if (!rGround.hit || rGround.startPenetrating || rGround.isShip || rGround.isPawn ||
            rGround.normZ < WALKABLE_SLOPE_COS_78) {
            return { ok: false, budgetExhausted: false };
        }
        var groundHitZ = gStartZ - rGround.dist;
        var dzGround = groundHitZ - footZ;
        var maxUpUU = Math.max(55.0, fullH * 1.15);
        var maxDownUU = Math.max(140.0, fullH * 2.20);
        if (!Number.isFinite(groundHitZ) || dzGround < -maxDownUU || dzGround > maxUpUU) {
            return { ok: false, budgetExhausted: false };
        }
        var exactWpZ = groundHitZ + hh;
        cand.wp1.z = exactWpZ;
        cand.wp2.z = exactWpZ;
        return { ok: true, budgetExhausted: false };
    }

    /**
     * 足元基準レイ（0.35 / 0.75 / 2.20×H）と 2 リング（95 UU / 215 UU）探査で低・狭障害物の左右迂回計画を生成する。
     * Gold 6133 2C4G 向けに 1 Tick 最大 12 レイを厳守し、予算不足時は null を返して次 Tick へ安全に繰延する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {number} ux - 前方単位ベクトル X。
     * @param {number} uy - 前方単位ベクトル Y。
     * @param {number} distXY - 目標までの水平距離（UU）。
     * @param {number} footDz - 足元基準の高度差（targetFootZ - ratFootZ）。
     * @param {boolean} requireForwardHit - 前方障害物ヒットを必須とする場合は true（低速監視・高所優先時）。
     * @param {boolean} requireLowObstacle - 高所目標時に低障害物のみ迂回を許可する場合は true。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {Object|null} 探査結果（Tick 予算不足時は null）。
     */
    function probeBombMouseLateralBypass(
        worldPtr, mEntry, targetPtr, ratLoc, ux, uy, distXY, footDz,
        requireForwardHit, requireLowObstacle, nowTimeSec
    ) {
        if (!worldPtr || worldPtr.isNull() || !ratLoc) {
            return { flankable: false };
        }
        if (tickLateralTracesRemaining < CONFIG.bombMiceLateralMinBudgetToStart) {
            return null;
        }

        var hh = mEntry.capsuleHalfHeight || CONFIG.bombMiceDefaultCapsuleHalfHeightUU;
        var fullH = mEntry.capsuleHeight || (hh * 2.0);
        var rad = mEntry.capsuleRadius || CONFIG.bombMiceDefaultCapsuleRadiusUU;
        var footZ = ratLoc.z - hh;
        var fwdProbeDist = Math.max(CONFIG.bombMiceLateralForwardProbeDistUU, rad + fullH * 2.50);
        var probeTracesUsed = 0;
        var pawnRetriesUsed = 0;

        /**
         * 1 プローブ・1 Tick の双方のレイ上限（最大 12 本）とポーン透過上限を守りつつ単一レイを実行する。
         * @param {number} sx - 始点 X。
         * @param {number} sy - 始点 Y。
         * @param {number} sz - 始点 Z。
         * @param {number} ex - 終点 X。
         * @param {number} ey - 終点 Y。
         * @param {number} ez - 終点 Z。
         * @param {boolean} allowPawnRetry - 他ポーン命中時に 1 回のみ透過再試行するか。
         * @returns {Object|null} レイ結果（予算超過時は null）。
         */
        function runRay(sx, sy, sz, ex, ey, ez, allowPawnRetry) {
            if (probeTracesUsed >= CONFIG.bombMiceLateralMaxProbeTraces || tickLateralTracesRemaining <= 0) {
                return null;
            }
            probeTracesUsed++;
            tickLateralTracesRemaining--;
            var res = traceSinglePawnRay(worldPtr, mEntry.rat, targetPtr, sx, sy, sz, ex, ey, ez);
            if (allowPawnRetry && res.hit && res.isPawn && !res.hitActor.isNull() &&
                pawnRetriesUsed < CONFIG.bombMiceLateralMaxPawnRetriesPerProbe &&
                (probeTracesUsed + 1) < CONFIG.bombMiceLateralMaxProbeTraces &&
                tickLateralTracesRemaining >= 3) {
                pawnRetriesUsed++;
                probeTracesUsed++;
                tickLateralTracesRemaining--;
                res = traceSinglePawnRay(worldPtr, mEntry.rat, targetPtr, sx, sy, sz, ex, ey, ez, res.hitActor);
            }
            return res;
        }

        // 1) 足元基準 0.35×H（約 17 UU）と 0.75×H（約 36 UU）で低い岩・段差・雪稜を確実に検出
        var zLow = footZ + fullH * 0.35;
        var rLow = runRay(ratLoc.x, ratLoc.y, zLow, ratLoc.x + ux * fwdProbeDist, ratLoc.y + uy * fwdProbeDist, zLow, true);
        if (rLow === null) {
            return null;
        }
        if (rLow.isShip) {
            return { flankable: false };
        }

        var fwdHit = (rLow.hit && !rLow.isPawn && rLow.normZ < WALKABLE_SLOPE_COS_78) ? rLow : null;
        if (!fwdHit) {
            var zMid = footZ + fullH * 0.75;
            var rMid = runRay(ratLoc.x, ratLoc.y, zMid, ratLoc.x + ux * fwdProbeDist, ratLoc.y + uy * fwdProbeDist, zMid, true);
            if (rMid === null) {
                return null;
            }
            if (rMid.isShip) {
                return { flankable: false };
            }
            if (rMid.hit && !rMid.isPawn && rMid.normZ < WALKABLE_SLOPE_COS_78) {
                fwdHit = rMid;
            }
        }
        if (requireForwardHit && !fwdHit) {
            return { flankable: false };
        }

        var obsDist = null;
        var obsNormX = 0.0;
        var obsNormY = 0.0;
        var isLowObstacle = true;
        if (fwdHit) {
            obsDist = fwdHit.dist;
            obsNormX = fwdHit.normX;
            obsNormY = fwdHit.normY;
            // 2) 足元基準 2.20×H（約 106 UU）の上部レイで低障害物か高崖かを分類（傾斜氷壁の誤低障害物判定を防止するため射程を延長）
            var zHigh = footZ + fullH * 2.20;
            var highDist = Math.max(CONFIG.bombMiceLateralHighCheckDistUU, fwdProbeDist + 110.0, obsDist + Math.max(65.0, fullH * 1.40) + 30.0);
            var rHigh = runRay(ratLoc.x, ratLoc.y, zHigh, ratLoc.x + ux * highDist, ratLoc.y + uy * highDist, zHigh, false);
            if (rHigh === null) {
                return null;
            }
            if (rHigh.isShip) {
                return { flankable: false };
            }
            isLowObstacle = (!rHigh.hit || rHigh.isPawn ||
                rHigh.dist > obsDist + Math.max(65.0, fullH * 1.40) || rHigh.normZ >= WALKABLE_SLOPE_COS_78);
        } else if (footDz >= CONFIG.bombMiceElevatedFootDzUU) {
            return { flankable: false };
        }

        if ((footDz >= CONFIG.bombMiceLateralTallCliffFootDzUU && !isLowObstacle) ||
            (requireLowObstacle && !isLowObstacle)) {
            return { flankable: false };
        }

        // 3) Ring 1（95 UU: 狭い岩間・段差脇対応）を左右対称に評価
        var candL = evaluateBombMouseLateralSide(
            mEntry, ratLoc, footZ, fullH, rad, ux, uy, distXY,
            -1, CONFIG.bombMiceLateralRing1OffsetUU, 0.0,
            obsDist, obsNormX, obsNormY, nowTimeSec, runRay
        );
        if (candL.budgetExhausted) {
            return null;
        }
        var candR = evaluateBombMouseLateralSide(
            mEntry, ratLoc, footZ, fullH, rad, ux, uy, distXY,
            1, CONFIG.bombMiceLateralRing1OffsetUU, 0.0,
            obsDist, obsNormX, obsNormY, nowTimeSec, runRay
        );
        if (candR.budgetExhausted) {
            return null;
        }

        var firstCand = null;
        var secondCand = null;
        if (candL.valid && candR.valid) {
            if (candL.failedRecently && candR.failedRecently) {
                // 両側とも 3 秒以内に失敗済みのため採択しない
            } else if (candL.failedRecently) {
                firstCand = candR;
            } else if (candR.failedRecently) {
                firstCand = candL;
            } else if (Math.abs(candR.score - candL.score) < 10.0) {
                if ((mEntry.internalIndex & 1) === 0) {
                    firstCand = candR;
                    secondCand = candL;
                } else {
                    firstCand = candL;
                    secondCand = candR;
                }
            } else if (candR.score > candL.score) {
                firstCand = candR;
                secondCand = candL;
            } else {
                firstCand = candL;
                secondCand = candR;
            }
        } else if (candL.valid && !candL.failedRecently) {
            firstCand = candL;
        } else if (candR.valid && !candR.failedRecently) {
            firstCand = candR;
        }

        var chosenCand = null;
        if (firstCand) {
            var g1 = verifyLateralCandidateGround(firstCand, footZ, fullH, hh, runRay);
            if (g1.budgetExhausted) {
                return null;
            }
            if (g1.ok) {
                chosenCand = firstCand;
            } else if (secondCand && !secondCand.failedRecently) {
                var g2 = verifyLateralCandidateGround(secondCand, footZ, fullH, hh, runRay);
                if (g2.budgetExhausted) {
                    return null;
                }
                if (g2.ok) {
                    chosenCand = secondCand;
                }
            }
        }

        // 4) Ring 1 が岩幅に収まらなかった場合のみ Ring 2（215 UU）を側方開放側から探索（残予算 3 本以上時のみ）
        if (!chosenCand && (isLowObstacle || obsDist === null)) {
            var prefSide = ((mEntry.internalIndex & 1) === 0) ? 1 : -1;
            if (nowTimeSec < (mEntry.lateralSideMemoryUntil || 0.0) && mEntry.lateralLastSide !== 0) {
                prefSide = mEntry.lateralLastSide;
            } else if (obsDist !== null) {
                var rightDot = obsNormX * (-uy) + obsNormY * ux;
                if (Math.abs(rightDot) >= 0.08) {
                    prefSide = (rightDot > 0.0) ? 1 : -1;
                }
            }
            for (var ri = 0; ri < 2; ri++) {
                var rSideSign = (ri === 0) ? prefSide : -prefSide;
                var innerCand = (rSideSign < 0) ? candL : candR;
                if (!innerCand || !innerCand.latOpen || innerCand.hitShip) {
                    continue;
                }
                if (nowTimeSec < (mEntry.lateralFailedSideUntil || 0.0) && rSideSign === mEntry.lateralFailedSide) {
                    continue;
                }
                if (tickLateralTracesRemaining < 3 || (probeTracesUsed + 3) > CONFIG.bombMiceLateralMaxProbeTraces) {
                    break;
                }
                var outerCand = evaluateBombMouseLateralSide(
                    mEntry, ratLoc, footZ, fullH, rad, ux, uy, distXY,
                    rSideSign, CONFIG.bombMiceLateralRing2OffsetUU, CONFIG.bombMiceLateralRing1OffsetUU,
                    obsDist, obsNormX, obsNormY, nowTimeSec, runRay
                );
                if (outerCand.budgetExhausted) {
                    return null;
                }
                if (outerCand.valid && !outerCand.failedRecently) {
                    var gOut = verifyLateralCandidateGround(outerCand, footZ, fullH, hh, runRay);
                    if (gOut.budgetExhausted) {
                        return null;
                    }
                    if (gOut.ok) {
                        chosenCand = outerCand;
                        break;
                    }
                }
            }
        }

        if (!chosenCand) {
            return { flankable: false };
        }
        return {
            flankable: true,
            side: chosenCand.side,
            wp1: chosenCand.wp1,
            wp2: chosenCand.wp2,
            clearDist: chosenCand.clearDist
        };
    }

    /**
     * レイ検証済みの側方迂回ウェイポイントへ直接ステア移動を指示する。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {{x: number, y: number, z: number}|null} wp - 目標ウェイポイント座標。
     * @returns {boolean} 移動要求が受理された場合は true。
     */
    function issueLateralMoveToWaypoint(ctrl, wp) {
        if (!ctrl || ctrl.isNull() || core.isPendingKill(ctrl) || !wp) {
            return false;
        }
        try {
            writeFVector(navPointBuf, wp);
            var r = AAIController_MoveToLocation(
                ctrl,
                navPointBuf,
                35.0, // ウェイポイント到達許容半径
                0,    // 重なり停止無効
                0,    // レイ検証済みの短距離クリア空間へ直接滑らかにステア（bUsePathfinding = false）
                0,    // NavMesh 外の岩脇での投影戻りを防止（bProjectDestinationToNavigation = false）
                0,    // 横歩き無効
                ptr(0),
                1     // 部分経路許容
            );
            return r !== 0;
        } catch (e) {
            return false;
        }
    }

    /**
     * 低障害物左右迂回ステートを終了し、進捗実績に応じてクールダウン・3 秒失敗側記憶・次スタック検査を調整する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {boolean} completedCleanly - ウェイポイント到達または障害物通過で正常終了した場合は true。
     * @param {{x: number, y: number, z: number}|null} ratLoc - 終了時の爆弾ネズミ座標。
     * @param {{x: number, y: number, z: number}|null} targetLoc - 終了時のターゲット座標。
     */
    function exitBombMouseLateralDetour(mEntry, nowTimeSec, completedCleanly, ratLoc, targetLoc) {
        if (!mEntry || mEntry.lateralPhase === 0) {
            return;
        }
        var finishedSide = mEntry.lateralSide;
        var madeProgress = false;
        if (ratLoc && mEntry.lateralStartLoc) {
            var moved = core.distance3D(ratLoc, mEntry.lateralStartLoc);
            var fwdProg = (ratLoc.x - mEntry.lateralStartLoc.x) * mEntry.lateralForwardX +
                          (ratLoc.y - mEntry.lateralStartLoc.y) * mEntry.lateralForwardY;
            var curTargetDist = targetLoc ? core.distance3D(ratLoc, targetLoc) : mEntry.lateralStartTargetDist;
            var closed = mEntry.lateralStartTargetDist - curTargetDist;
            if ((completedCleanly && (moved >= 95.0 || fwdProg >= 75.0 || closed >= 70.0)) ||
                fwdProg >= 95.0 || closed >= 95.0) {
                madeProgress = true;
            }
        }

        mEntry.lateralPhase = 0;
        mEntry.lateralSide = 0;
        mEntry.lateralUntil = 0.0;
        mEntry.lateralWp1 = null;
        mEntry.lateralWp2 = null;
        mEntry.lateralStallLoc = null;
        mEntry.lowSpeedSince = 0.0;
        mEntry.lateralBudgetDefers = 0;
        mEntry.navCacheValid = false;
        mEntry.navCacheCompletePath = false;
        mEntry.nextRepathAt = nowTimeSec;
        mEntry.nextIdleRetryAt = nowTimeSec;

        if (madeProgress) {
            mEntry.lateralFailStreak = 0;
            mEntry.stuckCount = 0;
            mEntry.lateralSideMemoryUntil = nowTimeSec + CONFIG.bombMiceLateralSideMemorySec;
            mEntry.lateralCooldownUntil = nowTimeSec + CONFIG.bombMiceLateralCooldownSec;
            if (ratLoc) {
                mEntry.lastProgressLoc = { x: ratLoc.x, y: ratLoc.y, z: ratLoc.z };
            }
            mEntry.lastProgressDist = (ratLoc && targetLoc) ? core.distance3D(ratLoc, targetLoc) : null;
            mEntry.nextStuckCheckAt = nowTimeSec + CONFIG.bombMiceStuckCheckIntervalSec;
        } else {
            mEntry.lateralLastSide = 0;
            mEntry.lateralSideMemoryUntil = 0.0;
            if (finishedSide !== 0) {
                mEntry.lateralFailedSide = finishedSide;
                mEntry.lateralFailedSideUntil = nowTimeSec + CONFIG.bombMiceLateralFailSideMemorySec;
            }
            mEntry.lateralFailStreak = (mEntry.lateralFailStreak || 0) + 1;
            if (mEntry.lateralFailStreak >= CONFIG.bombMiceLateralMaxConsecutiveFails) {
                // 両側失敗時は迂回を長めにバックオフし、直ちに跳躍・段階的登攀へ引き継ぐ
                mEntry.lateralCooldownUntil = nowTimeSec + CONFIG.bombMiceLateralFailCooldownSec;
                mEntry.nextStuckCheckAt = nowTimeSec + 0.15;
            } else {
                // 初回片側失敗時は反対側を即座に再試行できるようクールダウン満了直後にスタック検査を合わせる
                mEntry.lateralCooldownUntil = nowTimeSec + 0.15;
                mEntry.nextStuckCheckAt = nowTimeSec + 0.20;
            }
        }
    }

    /**
     * スタック・停滞中の爆弾ネズミに対し 30 m（3000 UU）レンジ内の低障害物左右迂回を試行・開始する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @param {number} targetHalfHeight - ターゲットのカプセル半高（UU）。
     * @param {number} moveStatus - 現在の移動ステータス。
     * @param {boolean} partialPath - 部分経路フラグ。
     * @param {boolean} requireForwardHit - 前方障害物ヒット必須の場合は true。
     * @param {boolean} requireLowObstacle - 高所目標時に低障害物のみ迂回を許可する場合は true。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {number} 1: 迂回開始, 0: 非適用/迂回不可, -1: Tick トレース予算満杯により 1 Tick 繰延。
     */
    function tryStartBombMouseLateralDetour(
        worldPtr, mEntry, ctrl, targetPtr, ratLoc, targetLoc, targetHalfHeight,
        moveStatus, partialPath, requireForwardHit, requireLowObstacle, nowTimeSec
    ) {
        if (!mEntry || !ratLoc || !targetLoc || mEntry.fusing || mEntry.climbPhase !== 0 || mEntry.lateralPhase !== 0) {
            return 0;
        }
        if (nowTimeSec < (mEntry.lateralCooldownUntil || 0.0) || nowTimeSec < (mEntry.nextLateralProbeAt || 0.0)) {
            return 0;
        }
        if ((mEntry.lateralFailStreak || 0) >= CONFIG.bombMiceLateralMaxConsecutiveFails) {
            mEntry.lateralFailStreak = 0;
        }
        if (isBombMouseOnShip(mEntry.rat, ratLoc) || (!mEntry.startedOnShip && isPointInShipOBB(ratLoc, 50.0, 20.0))) {
            return 0;
        }
        var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || core.isPendingKill(moveComp)) {
            return 0;
        }
        // 通常歩行（MOVE_Walking=1）時のみ安全に側方迂回を開始する
        if (moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() !== 1) {
            return 0;
        }

        var heading = computeLateralProbeHeading(mEntry, ratLoc, targetLoc, moveStatus, partialPath);
        if (!heading) {
            return 0;
        }
        // 左右迂回の計算レンジ上限: 30 m（3000 UU）以内を対象とする
        if (heading.distXY > CONFIG.bombMiceLateralMaxRangeUU) {
            return 0;
        }
        var ratHH = mEntry.capsuleHalfHeight || CONFIG.bombMiceDefaultCapsuleHalfHeightUU;
        var tgtHH = (typeof targetHalfHeight === 'number' && Number.isFinite(targetHalfHeight))
            ? targetHalfHeight
            : CONFIG.bombMiceDefaultTargetHalfHeightUU;
        var footDz = (targetLoc.z - tgtHH) - (ratLoc.z - ratHH);

        var probe = probeBombMouseLateralBypass(
            worldPtr, mEntry, targetPtr, ratLoc,
            heading.ux, heading.uy, heading.distXY, footDz,
            requireForwardHit, requireLowObstacle, nowTimeSec
        );
        if (probe === null) {
            // Tick あたりのトレース予算上限到達時は即登攀へ落とさず 1 Tick 繰延する（上限超過時は通常進行へフォールバック）
            mEntry.lateralBudgetDefers = (mEntry.lateralBudgetDefers || 0) + 1;
            if (mEntry.lateralBudgetDefers <= CONFIG.bombMiceLateralMaxBudgetDefers) {
                mEntry.nextLateralProbeAt = nowTimeSec + CONFIG.bombMiceLateralBudgetDeferSec;
                return -1;
            }
            mEntry.lateralBudgetDefers = 0;
            return 0;
        }
        mEntry.lateralBudgetDefers = 0;
        if (!probe.flankable) {
            mEntry.nextLateralProbeAt = nowTimeSec + CONFIG.bombMiceLateralProbeCooldownSec;
            return 0;
        }

        if (!issueLateralMoveToWaypoint(ctrl, probe.wp1)) {
            mEntry.nextLateralProbeAt = nowTimeSec + CONFIG.bombMiceLateralProbeCooldownSec;
            return 0;
        }

        mEntry.lateralPhase = 1;
        mEntry.lateralSide = probe.side;
        mEntry.lateralLastSide = probe.side;
        mEntry.lateralSideMemoryUntil = nowTimeSec + CONFIG.bombMiceLateralSideMemorySec;
        mEntry.lateralPhaseStartAt = nowTimeSec;
        mEntry.lateralUntil = nowTimeSec + CONFIG.bombMiceLateralTtlSec;
        mEntry.lateralNextStallCheckAt = nowTimeSec + CONFIG.bombMiceLateralStallCheckSec;
        mEntry.lateralStartLoc = { x: ratLoc.x, y: ratLoc.y, z: ratLoc.z };
        mEntry.lateralStallLoc = { x: ratLoc.x, y: ratLoc.y, z: ratLoc.z };
        mEntry.lateralStartTargetDist = core.distance3D(ratLoc, targetLoc);
        mEntry.lateralWp1 = probe.wp1;
        mEntry.lateralWp2 = probe.wp2;
        mEntry.lateralForwardX = heading.ux;
        mEntry.lateralForwardY = heading.uy;
        mEntry.lateralClearDist = probe.clearDist;
        mEntry.detourUntil = 0.0;
        mEntry.lowSpeedSince = 0.0;
        mEntry.lastMoveTier = 6;
        mEntry.nextIdleRetryAt = nowTimeSec + 0.15;
        return 1;
    }

    /**
     * 低障害物左右迂回ステートマシン（Phase 1: 側方クリア点 -> Phase 2: 検証済みレーン前方抜け -> 通常追尾復帰）を更新する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {{x: number, y: number, z: number}|null} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}|null} targetLoc - ターゲットの座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 左右迂回を継続中は true、終了して通常追尾へ戻す場合は false。
     */
    function tickBombMouseLateralDetour(mEntry, ctrl, ratLoc, targetLoc, nowTimeSec) {
        if (!mEntry || mEntry.lateralPhase === 0) {
            return false;
        }
        if (!ratLoc || !targetLoc || !mEntry.lateralStartLoc || mEntry.climbPhase !== 0) {
            exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
            return false;
        }
        // 引火中または起爆接近圏内へ入ったら即座に迂回を終えて本追尾・起爆へ移行する
        if (mEntry.fusing || core.distance3D(ratLoc, targetLoc) <= CONFIG.bombMiceTriggerRadiusUU) {
            exitBombMouseLateralDetour(mEntry, nowTimeSec, true, ratLoc, targetLoc);
            return false;
        }
        // 軍艦・舷梯上（BasedMovement 含む）または船外個体が軍艦 OBB へ接近した場合は即時中止
        if (isBombMouseOnShip(mEntry.rat, ratLoc) || (!mEntry.startedOnShip && isPointInShipOBB(ratLoc, 50.0, 20.0))) {
            exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
            return false;
        }
        var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || core.isPendingKill(moveComp)) {
            exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
            return false;
        }
        var moveMode = moveComp.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8();
        if (moveMode === 0 || moveMode === 5) {
            exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
            return false;
        }
        if (nowTimeSec >= mEntry.lateralUntil) {
            exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
            return false;
        }

        // 途中スタック検知（0.40 秒あたり 35 UU 未満なら失敗側を記録して即座に中断・反対側または登攀へ切替）
        if (nowTimeSec >= (mEntry.lateralNextStallCheckAt || 0.0)) {
            mEntry.lateralNextStallCheckAt = nowTimeSec + CONFIG.bombMiceLateralStallCheckSec;
            var stallMoved = mEntry.lateralStallLoc ? core.distance3D(ratLoc, mEntry.lateralStallLoc) : 999.0;
            mEntry.lateralStallLoc = { x: ratLoc.x, y: ratLoc.y, z: ratLoc.z };
            if (stallMoved < CONFIG.bombMiceLateralStallMinMoveUU) {
                exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
                return false;
            }
        }

        if (mEntry.lateralPhase === 1) {
            if (!mEntry.lateralWp1) {
                exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
                return false;
            }
            var d1x = mEntry.lateralWp1.x - ratLoc.x;
            var d1y = mEntry.lateralWp1.y - ratLoc.y;
            var distWp1 = Math.sqrt(d1x * d1x + d1y * d1y);
            var sideX = mEntry.lateralSide * (-mEntry.lateralForwardY);
            var sideY = mEntry.lateralSide * mEntry.lateralForwardX;
            var sideProg = (ratLoc.x - mEntry.lateralStartLoc.x) * sideX +
                           (ratLoc.y - mEntry.lateralStartLoc.y) * sideY;
            var phase1Elapsed = nowTimeSec - mEntry.lateralPhaseStartAt;

            if (distWp1 <= CONFIG.bombMiceLateralWpAcceptUU ||
                (phase1Elapsed >= CONFIG.bombMiceLateralPhase1MaxSec && sideProg >= 50.0)) {
                // Phase 1 で検証済みの側方レーン（wp1）を基準に Phase 2 へ移行し、岩角への内切れを防ぐ
                var nextWp2 = mEntry.lateralWp2;
                if (nextWp2 && !mEntry.startedOnShip && isPointInShipOBB(nextWp2, 55.0, 20.0)) {
                    exitBombMouseLateralDetour(mEntry, nowTimeSec, sideProg >= 65.0, ratLoc, targetLoc);
                    return false;
                }
                if (!nextWp2 || !issueLateralMoveToWaypoint(ctrl, nextWp2)) {
                    exitBombMouseLateralDetour(mEntry, nowTimeSec, sideProg >= 65.0, ratLoc, targetLoc);
                    return false;
                }
                mEntry.lateralPhase = 2;
                mEntry.lateralPhaseStartAt = nowTimeSec;
                mEntry.nextIdleRetryAt = nowTimeSec + 0.15;
                return true;
            }
            if (phase1Elapsed >= CONFIG.bombMiceLateralPhase1MaxSec) {
                exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
                return false;
            }
        } else {
            if (!mEntry.lateralWp2) {
                exitBombMouseLateralDetour(mEntry, nowTimeSec, true, ratLoc, targetLoc);
                return false;
            }
            var fwdProg = (ratLoc.x - mEntry.lateralStartLoc.x) * mEntry.lateralForwardX +
                          (ratLoc.y - mEntry.lateralStartLoc.y) * mEntry.lateralForwardY;
            var d2x = mEntry.lateralWp2.x - ratLoc.x;
            var d2y = mEntry.lateralWp2.y - ratLoc.y;
            var distWp2 = Math.sqrt(d2x * d2x + d2y * d2y);
            if (distWp2 <= CONFIG.bombMiceLateralWpAcceptUU || fwdProg >= mEntry.lateralClearDist) {
                exitBombMouseLateralDetour(mEntry, nowTimeSec, true, ratLoc, targetLoc);
                return false;
            }
        }

        // 経路終了・瞬間停止時は現在フェーズの目標点へ再指示して滑走を維持
        var curStatus = 0;
        try { curStatus = AAIController_GetMoveStatus(ctrl); } catch (eLs) {}
        if (curStatus !== 3 && nowTimeSec >= mEntry.nextIdleRetryAt) {
            var activeWp = (mEntry.lateralPhase === 1) ? mEntry.lateralWp1 : mEntry.lateralWp2;
            if (!issueLateralMoveToWaypoint(ctrl, activeWp)) {
                exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, targetLoc);
                return false;
            }
            mEntry.nextIdleRetryAt = nowTimeSec + 0.15;
        }
        return true;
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
            var probe = probeBombMouseSegmentWall(worldPtr, mEntry, targetPtr, ratLoc, dx / horiz, dy / horiz, CONFIG.shipForwardTraceDistUU);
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
     * @returns {Array<{human: NativePointer, key: string, loc: {x: number, y: number, z: number}, halfHeight: number, targetable: boolean}>} 候補一覧。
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
            var metrics = readActorCapsuleMetrics(humanPtr, CONFIG.bombMiceDefaultTargetHalfHeightUU, 34.0);
            seen.add(hk);
            targets.push({
                human: humanPtr,
                key: hk,
                loc: loc,
                halfHeight: metrics.halfHeight,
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
            if (!sEntry || !sEntry.spell || sEntry.spell.isNull() || core.isPendingKill(sEntry.spell) ||
                sEntry.spell.add(BASE_OFFSETS.UDH_TotemSpell_bExpired).readU8() !== 0) {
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
     * 現在位置から目標位置までの完全歩行可能 NavMesh 経路長（UU）を照会する。
     * UNavigationSystemV1::GetPathLength は完全経路のみ Success(3) を返し、部分経路は Fail(2) を返す。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 始点ワールド座標。
     * @param {{x: number, y: number, z: number}|null} toLoc - 終点ワールド座標。
     * @param {number} fastRejectDistUU - 直線距離による高速除外上限（UU）。
     * @returns {number} 完全経路長（UU）。経路なし・上限超過・失敗時は -1.0。
     */
    function queryWalkableNavPathLength(worldPtr, fromLoc, toLoc, fastRejectDistUU) {
        if (!worldPtr || worldPtr.isNull() || core.isPendingKill(worldPtr) || !fromLoc || !toLoc) {
            return -1.0;
        }
        if (!Number.isFinite(fastRejectDistUU) || fastRejectDistUU <= 0.0) {
            return -1.0;
        }
        // 端点投影誤差マージン込みの上限を超える場合は Recast 照会を省略する
        if (core.distance3D(fromLoc, toLoc) > fastRejectDistUU) {
            return -1.0;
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
                ptr(0),                  // 既定 ANavigationData を自動解決
                getNoClimbNavFilterClass() // NavArea_Climb（氷壁登攀リンク）を除外し純粋な可歩行経路のみ照会
            );
            if (queryRes !== NAV_QUERY_RESULT_SUCCESS) {
                return -1.0;
            }
            var pathLen = navPathLenBuf.readFloat();
            return (Number.isFinite(pathLen) && pathLen >= 0.0) ? pathLen : -1.0;
        } catch (e) {
            return -1.0;
        }
    }

    /**
     * ヒステリシス・1 秒個体キャッシュ・Tick あたり A* 上限（1 回/Tick）付きで 30 m 以内の完全歩行可能 NavMesh 経路を判定・更新する。
     * 未優先時は 3000 UU（30 m）以内、優先継続中（4 秒以内）は 3300 UU（33 m）以内を許容して境界振動を抑止する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {{x: number, y: number, z: number}|null} fromLoc - 始点ワールド座標。
     * @param {{x: number, y: number, z: number}|null} toLoc - 終点ワールド座標。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {number} 1: 優先範囲内の歩行可能経路あり, 0: なし, -1: Tick A* 予算上限により 1 Tick 繰延。
     */
    function evaluateWalkableNavPriority(worldPtr, mEntry, fromLoc, toLoc, nowTimeSec) {
        if (!fromLoc || !toLoc) {
            return 0;
        }
        // 1) 個体別 1 秒キャッシュ（移動 < 250 UU 以内）で重複 A* クエリを排除
        if (mEntry && mEntry.navCacheValid && mEntry.navCacheFromLoc && mEntry.navCacheToLoc) {
            var cacheAge = nowTimeSec - (mEntry.navCacheTime || 0.0);
            if (cacheAge >= 0.0 && cacheAge <= CONFIG.bombMiceNavCacheTtlSec &&
                core.distance3D(fromLoc, mEntry.navCacheFromLoc) <= CONFIG.bombMiceNavCacheInvalidateMoveUU &&
                core.distance3D(toLoc, mEntry.navCacheToLoc) <= CONFIG.bombMiceNavCacheInvalidateMoveUU) {
                return mEntry.navCacheResult ? 1 : 0;
            }
        }

        var stampAge = mEntry ? (nowTimeSec - (mEntry.navPriorityStampAt || 0.0)) : -1.0;
        var keepHysteresis = !!(mEntry && mEntry.navPriorityActive &&
            stampAge >= 0.0 && stampAge <= CONFIG.bombMiceWalkableNavHysteresisTtlSec);
        var effectiveLimit = keepHysteresis
            ? (CONFIG.bombMiceWalkableNavMaxDistUU + CONFIG.bombMiceWalkableNavHysteresisUU)
            : CONFIG.bombMiceWalkableNavMaxDistUU;
        var fastReject = effectiveLimit + CONFIG.bombMiceNavQueryFastRejectMarginUU;

        // 2) 高速直線距離除外は A* 予算を消費せずに即座に 0 を返す
        if (core.distance3D(fromLoc, toLoc) > fastReject) {
            if (mEntry) {
                mEntry.navPriorityActive = false;
                mEntry.navPriorityStampAt = 0.0;
                mEntry.navCacheValid = true;
                mEntry.navCacheTime = nowTimeSec;
                mEntry.navCacheResult = false;
                mEntry.navCacheCompletePath = false;
                mEntry.navCacheFromLoc = { x: fromLoc.x, y: fromLoc.y, z: fromLoc.z };
                mEntry.navCacheToLoc = { x: toLoc.x, y: toLoc.y, z: toLoc.z };
            }
            return 0;
        }

        // 3) Gold 6133 2C4G 保護: 1 Tick あたり最大 1 回に制限し、超過分は 1 Tick 繰延
        if (tickNavQueriesRemaining <= 0) {
            return -1;
        }
        tickNavQueriesRemaining--;

        var pathLen = queryWalkableNavPathLength(worldPtr, fromLoc, toLoc, fastReject);
        var hasCompletePath = (pathLen >= 0.0);
        var withinLimit = (hasCompletePath && pathLen <= effectiveLimit);
        if (mEntry) {
            mEntry.navPriorityActive = withinLimit;
            mEntry.navPriorityStampAt = withinLimit ? nowTimeSec : 0.0;
            mEntry.navCacheValid = true;
            mEntry.navCacheTime = nowTimeSec;
            mEntry.navCacheResult = withinLimit;
            mEntry.navCacheCompletePath = hasCompletePath;
            mEntry.navCacheFromLoc = { x: fromLoc.x, y: fromLoc.y, z: fromLoc.z };
            mEntry.navCacheToLoc = { x: toLoc.x, y: toLoc.y, z: toLoc.z };
        }
        return withinLimit ? 1 : 0;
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
     * 爆弾ネズミをモデル身長基準の段階的垂直登攀ステートマシンへ移行する（登攀前壁面検証・軍艦遮断付き）。
     * 前方に 78 度以上の急壁が存在しない場合は空飛びを防止するため発動しない。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @param {number} targetHalfHeight - ターゲットのカプセル半高（UU）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {number} 1: 登攀開始, 0: 非適用/壁面なし, -1: Tick 登攀検査予算満杯により 1 Tick 繰延。
     */
    function enterBombMouseWallClimb(worldPtr, mEntry, ctrl, targetPtr, ratLoc, targetLoc, targetHalfHeight, nowTimeSec) {
        if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || core.isPendingKill(mEntry.rat) || !ratLoc || !targetLoc) {
            return 0;
        }
        if (isBombMouseShipClimbBlocked(worldPtr, mEntry, targetPtr, ratLoc, targetLoc)) {
            return 0;
        }
        var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || core.isPendingKill(moveComp)) {
            return 0;
        }

        // 登攀前の必須急壁検証（前方 2 レイで 78 度以上の壁が確認できない場合は空中浮遊を禁止）
        var hh = mEntry.capsuleHalfHeight || CONFIG.bombMiceDefaultCapsuleHalfHeightUU;
        var fullH = mEntry.capsuleHeight || (hh * 2.0);
        var rad = mEntry.capsuleRadius || CONFIG.bombMiceDefaultCapsuleRadiusUU;
        var tgtHH = (typeof targetHalfHeight === 'number' && Number.isFinite(targetHalfHeight))
            ? targetHalfHeight
            : CONFIG.bombMiceDefaultTargetHalfHeightUU;
        var ratFootZ = ratLoc.z - hh;
        var footDz = (targetLoc.z - tgtHH) - ratFootZ;
        var dx = targetLoc.x - ratLoc.x;
        var dy = targetLoc.y - ratLoc.y;
        var distXY = Math.sqrt(dx * dx + dy * dy);
        if (!Number.isFinite(distXY) || distXY <= 1.0) {
            return 0;
        }
        // Gold 6133 2C4G 保護: 登攀前壁面検証も 1 Tick あたり最大 4 回の登攀検査予算に含める
        if (tickClimbChecksRemaining <= 0) {
            return -1;
        }
        tickClimbChecksRemaining--;
        var uxPre = dx / distXY;
        var uyPre = dy / distXY;
        var preWall = probeBombMouseWallForEntry(worldPtr, mEntry, targetPtr, ratLoc, uxPre, uyPre, distXY, footDz);
        if (preWall.hitShip || !preWall.hitSteepWall) {
            return 0;
        }

        // 登攀前の汎用密閉構造物・外壁貫通チェック（マップ名・建物名ハードコードなし）
        // 目の前の同じ外壁面（preWall.minWallDist 付近）がターゲット床高 + max(90, H) でも塞いでおり、
        // かつターゲット頭上に下向き法線（normZ < -0.5）の屋根・天井があるか完全歩行可能 NavMesh 経路（NavQuery_NoClimb）が存在する場合のみ外壁登攀を拒否する
        var targetFootZ = targetLoc.z - tgtHH;
        var aboveWallRayDist = Math.min(distXY, CONFIG.bombMiceLateralMaxRangeUU);
        if (aboveWallRayDist > 70.0) {
            var zAbove = Math.max(targetFootZ, ratFootZ) + Math.max(CONFIG.bombMiceEnclosedWallAboveTargetZUU, fullH);
            var aboveRay = traceWallRayIgnorePawns(
                worldPtr, mEntry.rat, targetPtr,
                ratLoc.x, ratLoc.y, zAbove,
                ratLoc.x + uxPre * aboveWallRayDist, ratLoc.y + uyPre * aboveWallRayDist, zAbove
            );
            if (aboveRay.isShip) {
                return 0;
            }
            var sameExteriorWall = !(Number.isFinite(preWall.minWallDist) && preWall.minWallDist < 90000.0 &&
                aboveRay.dist > (preWall.minWallDist + CONFIG.bombMiceEnclosedSameWallSlackUU));
            if (aboveRay.hit && !aboveRay.isPawn &&
                aboveRay.normZ < WALKABLE_SLOPE_COS_78 &&
                aboveRay.dist < (aboveWallRayDist - 60.0) &&
                sameExteriorWall) {
                var hasAnyCompleteNav = !!(mEntry.navCacheValid && mEntry.navCacheCompletePath);
                if (!mEntry.navCacheValid && ctrl && !ctrl.isNull() && !core.isPendingKill(ctrl)) {
                    try {
                        var ctrlStatus = AAIController_GetMoveStatus(ctrl);
                        var ctrlPartial = (AAIController_HasPartialPath(ctrl) & 1) !== 0;
                        if (ctrlStatus === 3 && !ctrlPartial && mEntry.lastMoveTier === 1) {
                            hasAnyCompleteNav = true;
                        }
                    } catch (eNavEncl) {}
                }
                var hasOverheadCover = false;
                if (!hasAnyCompleteNav) {
                    var ceilStartZ = targetFootZ + Math.min(tgtHH, 80.0);
                    var ceilRay = traceWallRayIgnorePawns(
                        worldPtr, mEntry.rat, targetPtr,
                        targetLoc.x, targetLoc.y, ceilStartZ,
                        targetLoc.x, targetLoc.y, ceilStartZ + CONFIG.bombMiceEnclosedCeilingCheckZUU
                    );
                    if (ceilRay.hit && !ceilRay.isPawn && !ceilRay.startPenetrating && ceilRay.normZ < -0.5) {
                        hasOverheadCover = true;
                    }
                }
                if (hasOverheadCover || hasAnyCompleteNav) {
                    mEntry.climbCooldownUntil = nowTimeSec + CONFIG.bombMiceEnclosedClimbBackoffSec;
                    return 0;
                }
            }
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

        var segStepZ = fullH * CONFIG.bombMiceClimbSegHeightRatio;
        var elevatedThresh = Math.max(CONFIG.bombMiceElevatedFootDzUU, fullH * 1.75);
        var normalProbeDist = rad + Math.max(60.0, fullH * 0.90);
        var isElevatedCliff = (footDz >= elevatedThresh && (preWall.headSteep || preWall.upperSteep));
        var firstSegZ = (preWall.shinSteep && !preWall.headSteep && !preWall.upperSteep)
            ? Math.max(fullH * 0.55, segStepZ * 0.70)
            : segStepZ;

        mEntry.climbPhase = 1; // フェーズ 1: モデル身長基準の段階上昇（CLIMB_SEGMENT）
        mEntry.climbStartAt = nowTimeSec;
        mEntry.climbStartZ = ratLoc.z;
        mEntry.climbStartFootZ = ratFootZ;
        mEntry.climbSegmentIndex = 1;
        mEntry.climbSegmentGoalZ = ratLoc.z + firstSegZ;
        mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZInitial;
        mEntry.climbCheckedAboveTarget = false;
        mEntry.climbIsElevatedCliff = isElevatedCliff;
        mEntry.climbLastWallDist = preWall.minWallDist;
        mEntry.climbApproachProbeDist = isElevatedCliff
            ? Math.min(CONFIG.bombMiceClimbPreProbeElevatedMaxDistUU, Math.max(normalProbeDist, preWall.minWallDist + 80.0))
            : normalProbeDist;
        mEntry.climbNextSegmentCheckAt = nowTimeSec + 0.08;
        mEntry.climbLastZCheckAt = nowTimeSec + 0.25;
        mEntry.climbLastCheckZ = ratLoc.z;
        mEntry.climbBackoffUntil = 0.0;
        mEntry.climbNoZCount = 0;
        mEntry.climbCrestUntil = 0.0;
        mEntry.climbCrestNextFloorAt = 0.0;
        mEntry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
        mEntry.detourUntil = 0.0;
        mEntry.lateralPhase = 0;
        mEntry.lateralSide = 0;
        mEntry.lateralUntil = 0.0;
        mEntry.lateralWp1 = null;
        mEntry.lateralWp2 = null;
        mEntry.lateralStallLoc = null;
        mEntry.lowSpeedSince = 0.0;
        mEntry.navPriorityActive = false;
        mEntry.navPriorityStampAt = 0.0;
        mEntry.navCacheValid = false;
        mEntry.stuckCount = 0;
        return 1;
    }

    /**
     * 爆弾ネズミの垂直登攀状態を終了し、退避していた飛行パラメータと歩行モードを復元する。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {number} [cooldownOverrideSec] - 登攀クールダウン上書き秒数（外壁中断時は 4.5 秒）。
     */
    function exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec, cooldownOverrideSec) {
        if (!mEntry || mEntry.climbPhase === 0) {
            return;
        }
        var cooldownSec = (typeof cooldownOverrideSec === 'number' && Number.isFinite(cooldownOverrideSec) && cooldownOverrideSec > 0.0)
            ? cooldownOverrideSec
            : CONFIG.bombMiceClimbCooldownSec;
        mEntry.climbPhase = 0;
        mEntry.climbCooldownUntil = nowTimeSec + cooldownSec;
        mEntry.climbSegmentIndex = 0;
        mEntry.climbCheckedAboveTarget = false;
        mEntry.climbIsElevatedCliff = false;
        mEntry.climbApproachProbeDist = 0.0;
        mEntry.climbLastWallDist = 99999.0;
        mEntry.stuckCount = 0;
        mEntry.lateralFailStreak = 0;
        mEntry.navCacheValid = false;
        mEntry.navCacheCompletePath = false;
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
     * K2_FindFloor を実行し、現在位置直下の可歩行性・距離・法線・軍艦該当有無を返す。
     * @param {NativePointer} moveComp - UCharacterMovementComponent ポインタ。
     * @param {{x: number, y: number, z: number}} loc - 検査座標。
     * @returns {{walkable: boolean, dist: number, normZ: number, isShip: boolean}} 床面検査結果。
     */
    function queryBombMouseFloorBelow(moveComp, loc) {
        try {
            floorLocBuf.writeFloat(loc.x);
            floorLocBuf.add(4).writeFloat(loc.y);
            floorLocBuf.add(8).writeFloat(loc.z);
            floorResultBuf.writeByteArray(zeroHitBytes);
            UCharacterMovementComponent_K2_FindFloor(moveComp, floorLocBuf, floorResultBuf);
            var flFlags = floorResultBuf.readU8();
            var bWalkable = (flFlags & 0x02) !== 0;
            var flDist = floorResultBuf.add(OFFSETS.FFindFloorResult_FloorDist).readFloat();
            var flNormZ = floorResultBuf.add(OFFSETS.FFindFloorResult_HitNormalZ).readFloat();
            var flActor = core.resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitActor));
            var flComp = core.resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitComponent));
            return {
                walkable: bWalkable,
                dist: Number.isFinite(flDist) ? flDist : 99999.0,
                normZ: Number.isFinite(flNormZ) ? flNormZ : 0.0,
                isShip: isWarshipOrGangwayActor(flActor, flComp)
            };
        } catch (e) {
            return { walkable: false, dist: 99999.0, normZ: 0.0, isShip: false };
        }
    }

    /**
     * 段階的登攀中の爆弾ネズミをフレーム更新する。
     * 1 セグメント（0.85×H ≈ 41 UU）ごとに前方 2 レイ・天面下方レイ・<75 度傾角復帰・空飛び防止ガードを評価し、
     * 低障害物は最小高度で即座に天面接地（CREST_STEP）または歩行復帰し、Seg >= 3 の高崖のみ 420 UU/s へ加速する。
     * @param {NativePointer} worldPtr - UWorld ポインタ。
     * @param {Object} mEntry - 爆弾ネズミ追跡エントリ。
     * @param {NativePointer} ctrl - AAIController ポインタ。
     * @param {NativePointer} targetPtr - ターゲットアクター。
     * @param {{x: number, y: number, z: number}} ratLoc - 爆弾ネズミの座標。
     * @param {{x: number, y: number, z: number}} targetLoc - ターゲットの座標。
     * @param {number} targetHalfHeight - ターゲットのカプセル半高（UU）。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @returns {boolean} 登攀継続中は true、終了した場合は false。
     */
    function tickBombMouseWallClimb(worldPtr, mEntry, ctrl, targetPtr, ratLoc, targetLoc, targetHalfHeight, nowTimeSec) {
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
        var hh = mEntry.capsuleHalfHeight || CONFIG.bombMiceDefaultCapsuleHalfHeightUU;
        var fullH = mEntry.capsuleHeight || (hh * 2.0);
        var rad = mEntry.capsuleRadius || CONFIG.bombMiceDefaultCapsuleRadiusUU;
        var tgtHH = (typeof targetHalfHeight === 'number' && Number.isFinite(targetHalfHeight))
            ? targetHalfHeight
            : CONFIG.bombMiceDefaultTargetHalfHeightUU;
        var footZ = ratLoc.z - hh;
        var targetFootZ = targetLoc.z - tgtHH;

        // 登攀中は軍艦近傍のみ 0.15 秒ごとに船殻・舷梯レイを再検査する
        if (nowTimeSec >= mEntry.climbNextShipTraceAt) {
            mEntry.climbNextShipTraceAt = nowTimeSec + CONFIG.shipMidClimbTraceIntervalSec;
            if (isNearShipBroadphase(ratLoc) && distXY > 1.0) {
                var shipProbe = probeBombMouseSegmentWall(worldPtr, mEntry, targetPtr, ratLoc, ux, uy, CONFIG.shipForwardTraceDistUU);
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
            var atSegBoundary = (ratLoc.z >= mEntry.climbSegmentGoalZ && nowTimeSec >= mEntry.climbNextSegmentCheckAt);
            var tallPeriodicCheck = (mEntry.climbSegmentIndex >= 3 && nowTimeSec >= mEntry.climbNextSegmentCheckAt);
            var aboveTargetCeiling = (targetFootZ > mEntry.climbStartFootZ && footZ >= targetFootZ + fullH * 0.25);
            if (!aboveTargetCeiling) {
                mEntry.climbCheckedAboveTarget = false;
            }
            var needAboveTargetCheck = (aboveTargetCeiling && !mEntry.climbCheckedAboveTarget);
            var aboveRimAbortCeiling = (targetFootZ > mEntry.climbStartFootZ &&
                footZ >= targetFootZ + Math.max(CONFIG.bombMiceClimbRimAbortMarginMinUU, fullH * CONFIG.bombMiceClimbRimAbortMarginHeightMult));
            var aboveFlatCeiling = (targetFootZ <= mEntry.climbStartFootZ &&
                footZ >= mEntry.climbStartFootZ + Math.max(CONFIG.bombMiceClimbFlatObstacleMaxZUU, fullH * 3.0));
            var holdForBudget = false;

            if (atSegBoundary || tallPeriodicCheck || needAboveTargetCheck || aboveRimAbortCeiling || aboveFlatCeiling) {
                if (tickClimbChecksRemaining <= 0) {
                    // Gold 6133 2C4G 保護: 1 Tick 上限到達時は 1 Tick だけ垂直静止待機し過上昇を抑止する
                    if (atSegBoundary || needAboveTargetCheck || aboveRimAbortCeiling || aboveFlatCeiling) {
                        holdForBudget = true;
                    }
                } else {
                    tickClimbChecksRemaining--;
                    if (aboveTargetCeiling) {
                        mEntry.climbCheckedAboveTarget = true;
                    }
                    var normalProbeDist = rad + Math.max(60.0, fullH * 0.90);
                    var segProbeDist = (mEntry.climbIsElevatedCliff && (mEntry.climbApproachProbeDist || 0.0) > normalProbeDist)
                        ? Math.min(distXY, mEntry.climbApproachProbeDist)
                        : normalProbeDist;
                    var allowUpperSeg = !!(mEntry.climbIsElevatedCliff && targetFootZ > footZ + fullH * 0.75);
                    var wall = (distXY > 1.0)
                        ? probeBombMouseSegmentWall(
                            worldPtr, mEntry, targetPtr, ratLoc, ux, uy,
                            segProbeDist, allowUpperSeg, Math.max(150.0, targetFootZ - footZ)
                        )
                        : { hitShip: false, hitSteepWall: false, shinSteep: false, shinDist: 99999.0, headSteep: false, headDist: 99999.0, headAny: false, upperSteep: false, minWallDist: 99999.0 };

                    if (wall.hitShip) {
                        exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                        return false;
                    }
                    if (wall.hitSteepWall) {
                        mEntry.climbLastWallDist = wall.minWallDist;
                        if (wall.minWallDist <= normalProbeDist) {
                            mEntry.climbApproachProbeDist = normalProbeDist;
                        }
                    }

                    if (wall.shinSteep) {
                        // ターゲット外壁上限（+95 UU）または平地障害物上限を超えても依然として急壁が隔てている場合は
                        // 建物・塔の外壁とみなして即座に登攀中断（4.5 秒バックオフ）し、通常 NavMesh で出入口へ迂回させる
                        if (aboveRimAbortCeiling || aboveFlatCeiling) {
                            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec, CONFIG.bombMiceEnclosedClimbBackoffSec);
                            return false;
                        }
                        // 足元前方に依然として急壁あり: 頭上・上部が開けていれば半段（リップ越え）で止め、壁が続く場合のみ次段へ
                        if (!wall.headSteep && !wall.upperSteep) {
                            mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZInitial;
                            mEntry.climbSegmentGoalZ = ratLoc.z + fullH * CONFIG.bombMiceClimbLipHalfSegRatio;
                            mEntry.climbNextSegmentCheckAt = nowTimeSec + 0.08;
                        } else if (!wall.upperSteep && wall.headAny && wall.headDist > wall.shinDist + fullH * 0.60) {
                            mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZInitial;
                            mEntry.climbSegmentGoalZ = ratLoc.z + fullH * CONFIG.bombMiceClimbLipHalfSegRatio;
                            mEntry.climbNextSegmentCheckAt = nowTimeSec + 0.08;
                        } else {
                            mEntry.climbSegmentIndex++;
                            if (mEntry.climbSegmentIndex >= 3) {
                                // Seg >= 3（確定高崖）のみ Expanse 級岸壁向けに 420 UU/s へ加速
                                mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZCliff;
                                mEntry.climbSegmentGoalZ = ratLoc.z + fullH * CONFIG.bombMiceClimbTallSegRatio;
                                mEntry.climbNextSegmentCheckAt = nowTimeSec + CONFIG.bombMiceClimbTallCheckIntervalSec;
                            } else {
                                mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZInitial;
                                mEntry.climbSegmentGoalZ = ratLoc.z + fullH * CONFIG.bombMiceClimbSegHeightRatio;
                                mEntry.climbNextSegmentCheckAt = nowTimeSec + 0.10;
                            }
                        }
                    } else if (wall.headSteep || wall.upperSteep) {
                        // 脛高さは雪の裾斜面（55〜77 度）や氷庇下で抜けているが、すぐ上部・前方に垂直氷壁が立ち上がっている:
                        // 雪の裾斜面を天面と誤認して早期着地せず、垂直氷壁へ滑らかに上昇接続する
                        if (aboveRimAbortCeiling || aboveFlatCeiling) {
                            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec, CONFIG.bombMiceEnclosedClimbBackoffSec);
                            return false;
                        }
                        mEntry.climbSegmentIndex++;
                        if (mEntry.climbSegmentIndex >= 3) {
                            mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZCliff;
                            mEntry.climbSegmentGoalZ = ratLoc.z + fullH * CONFIG.bombMiceClimbTallSegRatio;
                            mEntry.climbNextSegmentCheckAt = nowTimeSec + CONFIG.bombMiceClimbTallCheckIntervalSec;
                        } else {
                            mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZInitial;
                            mEntry.climbSegmentGoalZ = ratLoc.z + fullH * CONFIG.bombMiceClimbSegHeightRatio;
                            mEntry.climbNextSegmentCheckAt = nowTimeSec + 0.10;
                        }
                    } else {
                        // 脛・頭・上部の全レイが開放または連続緩斜面へ復帰: 前方天面レイ + 足元床面検査で即座に踏み込みまたは歩行復帰
                        var enteredMicroSeg = false;
                        if (distXY > 1.0) {
                            var ledgeFwdDist = rad + Math.max(38.0, fullH * 0.55);
                            var ledgeX = ratLoc.x + ux * ledgeFwdDist;
                            var ledgeY = ratLoc.y + uy * ledgeFwdDist;
                            var ledgeStartZ = footZ + fullH * 0.85;
                            var ledgeEndZ = footZ - fullH * 0.75;
                            var ledgeRay = traceWallRayIgnorePawns(
                                worldPtr, mEntry.rat, targetPtr,
                                ledgeX, ledgeY, ledgeStartZ,
                                ledgeX, ledgeY, ledgeEndZ
                            );
                            if (ledgeRay.isShip) {
                                exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                                return false;
                            }
                            if (ledgeRay.hit && !ledgeRay.isPawn && !ledgeRay.startPenetrating &&
                                ledgeRay.normZ >= WALKABLE_RECOVER_COS_75) {
                                var ledgeTopZ = ledgeStartZ - ledgeRay.dist;
                                if (Number.isFinite(ledgeTopZ)) {
                                    // MOVE_Flying には StepUp が無いため、足元（footZ）が天面高さ（+3 UU 以内）まで確実に上がってから CREST_STEP へ移行する
                                    if (ledgeTopZ <= footZ + 3.0) {
                                        // 障害物天面をクリア: 即座に短い CREST_STEP へ移行して過上昇ゼロで着地する
                                        mEntry.climbPhase = 2;
                                        mEntry.climbCrestUntil = nowTimeSec + CONFIG.bombMiceCrestDurationSec;
                                        mEntry.climbCrestNextFloorAt = nowTimeSec + CONFIG.bombMiceCrestTouchdownDelaySec;
                                    } else {
                                        // 既に 75 度未満の連続可歩行斜面上に到達していれば、前方斜面を追い掛けず即座に通常歩行へ復帰する
                                        var slopeTolLedge = Math.max(28.0, fullH * 0.55);
                                        var flLedge = queryBombMouseFloorBelow(moveComp, ratLoc);
                                        if (flLedge.walkable && !flLedge.isShip && flLedge.dist <= slopeTolLedge && flLedge.normZ > WALKABLE_RECOVER_COS_75) {
                                            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                                            return false;
                                        }
                                        // リップ直下: 天面高さに合わせた極小マイクロセグメントのみ上昇
                                        mEntry.climbVelZCurrent = CONFIG.bombMiceClimbVelZInitial;
                                        mEntry.climbSegmentGoalZ = ledgeTopZ + hh + 8.0;
                                        mEntry.climbNextSegmentCheckAt = nowTimeSec + 0.06;
                                        enteredMicroSeg = true;
                                    }
                                }
                            }
                        }

                        if (mEntry.climbPhase === 1 && !enteredMicroSeg) {
                            var fl = queryBombMouseFloorBelow(moveComp, ratLoc);
                            var slopeTol = Math.max(28.0, fullH * 0.55);
                            if (fl.walkable && !fl.isShip && fl.dist <= slopeTol && fl.normZ > WALKABLE_RECOVER_COS_75) {
                                // <75 度の可歩行斜面へ復帰済み: 直ちに MOVE_Walking へ戻す
                                exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                                return false;
                            }
                            if (aboveTargetCeiling) {
                                // 足元基準でターゲット床高をクリア済みかつ前方急壁なし -> 天面踏み込みへ
                                mEntry.climbPhase = 2;
                                mEntry.climbCrestUntil = nowTimeSec + CONFIG.bombMiceCrestDurationSec;
                                mEntry.climbCrestNextFloorAt = nowTimeSec + CONFIG.bombMiceCrestTouchdownDelaySec;
                            } else if (aboveFlatCeiling) {
                                exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec, CONFIG.bombMiceEnclosedClimbBackoffSec);
                                return false;
                            } else {
                                // 空飛び防止ガード: 前方・上部・天面とも完全に開放空間であれば上昇継続せず自然着地へ戻す
                                exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                                return false;
                            }
                        }
                    }
                }
            }

            if (mEntry.climbPhase === 1) {
                if (holdForBudget) {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(0.0);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(0.0);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(0.0);
                    return true;
                }
                if (nowTimeSec >= mEntry.climbLastZCheckAt) {
                    var dzStep = ratLoc.z - mEntry.climbLastCheckZ;
                    mEntry.climbLastCheckZ = ratLoc.z;
                    mEntry.climbLastZCheckAt = nowTimeSec + 0.25;
                    var minZStep = Math.max(12.0, fullH * 0.22);
                    if (nowTimeSec >= mEntry.climbBackoffUntil && dzStep < minZStep) {
                        mEntry.climbNoZCount++;
                        if (mEntry.climbNoZCount >= CONFIG.bombMiceClimbNoZMaxCount) {
                            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                            return false;
                        }
                        mEntry.climbBackoffUntil = nowTimeSec + CONFIG.bombMiceClimbBackoffSec;
                    } else if (dzStep >= minZStep) {
                        mEntry.climbNoZCount = 0;
                    }
                }
                if (nowTimeSec < mEntry.climbBackoffUntil) {
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(-ux * CONFIG.bombMiceClimbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(-uy * CONFIG.bombMiceClimbBackoffVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.bombMiceClimbBackoffVelZ);
                } else {
                    var activeVelXY = (mEntry.climbIsElevatedCliff && (mEntry.climbLastWallDist || 0.0) > rad + 75.0)
                        ? CONFIG.bombMiceClimbApproachVelXY
                        : CONFIG.bombMiceClimbVelXY;
                    var curVelZ = (typeof mEntry.climbVelZCurrent === 'number' && mEntry.climbVelZCurrent > 0.0)
                        ? mEntry.climbVelZCurrent
                        : CONFIG.bombMiceClimbVelZInitial;
                    moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * activeVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * activeVelXY);
                    moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(curVelZ);
                }
                return true;
            }
        }

        // フェーズ 2: 天面踏み込み（CREST_STEP: 短時間水平押し込み＋着地検知で即 MOVE_Walking 復帰）
        if (nowTimeSec >= mEntry.climbCrestUntil || distXY <= 75.0) {
            exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
            return false;
        }
        if (nowTimeSec >= (mEntry.climbCrestNextFloorAt || 0.0)) {
            mEntry.climbCrestNextFloorAt = nowTimeSec + CONFIG.bombMiceCrestTouchdownIntervalSec;
            var crestFl = queryBombMouseFloorBelow(moveComp, ratLoc);
            if (crestFl.walkable && !crestFl.isShip &&
                crestFl.dist <= CONFIG.bombMiceCrestTouchdownFloorDistUU &&
                crestFl.normZ > WALKABLE_RECOVER_COS_75) {
                exitBombMouseWallClimb(mEntry, ctrl, nowTimeSec);
                return false;
            }
        }
        moveComp.add(OFFSETS.UMovementComponent_Velocity).writeFloat(ux * CONFIG.bombMiceCrestVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 4).writeFloat(uy * CONFIG.bombMiceCrestVelXY);
        moveComp.add(OFFSETS.UMovementComponent_Velocity + 8).writeFloat(CONFIG.bombMiceCrestVelZ);
        return true;
    }

    /**
     * 爆弾ネズミ 1 個体のターゲット選定・登攀制御・低障害物左右迂回・スタック回避・NavMesh 再探索を駆動する。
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
            if (mEntry.lateralPhase !== 0) {
                exitBombMouseLateralDetour(mEntry, nowTimeSec, false, ratLoc, null);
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
            mEntry.lateralPhase = 0;
            mEntry.lateralSide = 0;
            mEntry.lateralLastSide = 0;
            mEntry.lateralSideMemoryUntil = 0.0;
            mEntry.lateralFailedSide = 0;
            mEntry.lateralFailedSideUntil = 0.0;
            mEntry.lateralUntil = 0.0;
            mEntry.lateralWp1 = null;
            mEntry.lateralWp2 = null;
            mEntry.lateralStallLoc = null;
            mEntry.lateralFailStreak = 0;
            mEntry.lateralBudgetDefers = 0;
            mEntry.lowSpeedSince = 0.0;
            mEntry.navPriorityActive = false;
            mEntry.navPriorityStampAt = 0.0;
            mEntry.navCacheValid = false;
            mEntry.navCacheCompletePath = false;
            mEntry.lastProgressDist = null;
            try {
                // ADH_AnimalCharacter::Tick のネイティブ段差スタック自動ジャンプを有効化・同期
                ADH_AnimalCharacter_SetTargetCharacter(mEntry.rat, chosen.human);
            } catch (e1) {}
        }

        var tgtHH = (typeof chosen.halfHeight === 'number' && Number.isFinite(chosen.halfHeight))
            ? chosen.halfHeight
            : CONFIG.bombMiceDefaultTargetHalfHeightUU;
        var ratHH = mEntry.capsuleHalfHeight || CONFIG.bombMiceDefaultCapsuleHalfHeightUU;
        var ratFullH = mEntry.capsuleHeight || (ratHH * 2.0);
        var elevatedFootThresh = Math.max(CONFIG.bombMiceElevatedFootDzUU, ratFullH * 1.75);

        // 船内スポーン個体が一度船外地面へ降りたら以降は船外個体扱い（再登船を禁止）
        var mcCur = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (mEntry.startedOnShip && !mcCur.isNull() && !core.isPendingKill(mcCur) &&
            mcCur.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 1 &&
            !isBombMouseOnShip(mEntry.rat, ratLoc)) {
            mEntry.startedOnShip = false;
        }

        // 垂直氷壁・岸壁の段階的登攀中はステートマシンが移動を完全制御する
        if (mEntry.climbPhase !== 0) {
            if (tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH, nowTimeSec)) {
                return;
            }
            // 登攀終了フレームは直ちに通常 NavMesh 追尾を再発行する
            targetChanged = true;
        }

        // 低障害物の左右迂回中は 2 段階ラテラルバイパスステートマシンが移動を制御する
        if (mEntry.lateralPhase !== 0) {
            if (tickBombMouseLateralDetour(mEntry, ctrl, ratLoc, chosen.loc, nowTimeSec)) {
                return;
            }
            // 迂回完了・終了フレームは即座に通常 NavMesh 追尾を再発行する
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

        // 0) 早期低速スタック監視（0.15 秒毎に水平速度のみ読み取り、0.30 秒以上停滞した時のみ 30 m 以内の低障害物左右迂回を探査）
        if (ratLoc && distToTarget > CONFIG.bombMiceTriggerRadiusUU &&
            mEntry.detourUntil <= nowTimeSec && nowTimeSec >= (mEntry.nextLowSpeedCheckAt || 0.0)) {
            mEntry.nextLowSpeedCheckAt = nowTimeSec + CONFIG.bombMiceLowSpeedCheckIntervalSec;
            if (!mcCur.isNull() && !core.isPendingKill(mcCur) &&
                mcCur.add(OFFSETS.UCharacterMovementComponent_MovementMode).readU8() === 1) {
                var vx = mcCur.add(OFFSETS.UMovementComponent_Velocity).readFloat();
                var vy = mcCur.add(OFFSETS.UMovementComponent_Velocity + 4).readFloat();
                var speedXySq = (Number.isFinite(vx) && Number.isFinite(vy)) ? (vx * vx + vy * vy) : 0.0;
                if (speedXySq < CONFIG.bombMiceLowSpeedThresholdUU * CONFIG.bombMiceLowSpeedThresholdUU) {
                    if (mEntry.lowSpeedSince <= 0.0) {
                        mEntry.lowSpeedSince = nowTimeSec;
                    } else if ((nowTimeSec - mEntry.lowSpeedSince) >= CONFIG.bombMiceLowSpeedTriggerSec) {
                        var earlyFootDz = (chosen.loc.z - tgtHH) - (ratLoc.z - ratHH);
                        // 高崖・氷壁下（footDz >= 180 UU）では早期左右迂回で予算を消費せず直後の登攀判定へ渡す
                        if (earlyFootDz < CONFIG.bombMiceLateralTallCliffFootDzUU) {
                            var requireLowEarly = (earlyFootDz >= elevatedFootThresh);
                            var earlyDetourRes = tryStartBombMouseLateralDetour(
                                worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH,
                                moveStatus, partialPath, true, requireLowEarly, nowTimeSec
                            );
                            if (earlyDetourRes === 1) {
                                return;
                            }
                            if (earlyDetourRes === -1) {
                                mEntry.nextLowSpeedCheckAt = nowTimeSec + CONFIG.bombMiceLateralBudgetDeferSec;
                                return;
                            }
                        }
                    }
                } else {
                    mEntry.lowSpeedSince = 0.0;
                }
            } else {
                mEntry.lowSpeedSince = 0.0;
            }
        }

        // 1) スマート段階的登攀・アンチスタック監視（0.65 秒毎に接近進捗 + 足元基準高度差 footDz + 実移動を検査）
        var forceRepath = false;
        if (ratLoc && nowTimeSec >= mEntry.nextStuckCheckAt) {
            var prevLoc = mEntry.lastProgressLoc;
            var prevDist = mEntry.lastProgressDist;
            var prevStuckCount = mEntry.stuckCount;
            mEntry.lastProgressLoc = { x: ratLoc.x, y: ratLoc.y, z: ratLoc.z };
            mEntry.lastProgressDist = distToTarget;
            mEntry.nextStuckCheckAt = nowTimeSec + CONFIG.bombMiceStuckCheckIntervalSec;

            var footDz = (chosen.loc.z - tgtHH) - (ratLoc.z - ratHH);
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
                    mEntry.lateralFailStreak = 0;
                } else {
                    mEntry.stuckCount++;
                }

                // 登攀発動直前のみ 1 検査窓につき最大 1 回だけ 30 m 以内の歩行可能 NavMesh 経路（1 秒キャッシュ・A* 予算付き）を遅延照会する
                var walkableNavChecked = false;
                var walkableNavState = 0;
                var climbRejectedInTick = false;

                /**
                 * 現在のスタック検査窓内で最大 1 回だけ 30 m 優先範囲の完全歩行可能 NavMesh 経路を照会する。
                 * @returns {number} 1: 経路あり, 0: 経路なし, -1: Tick A* 予算上限により繰延。
                 */
                function checkWalkableNavOnce() {
                    if (!walkableNavChecked) {
                        walkableNavChecked = true;
                        walkableNavState = evaluateWalkableNavPriority(
                            worldPtr,
                            mEntry,
                            ratLoc,
                            chosen.loc,
                            nowTimeSec
                        );
                    }
                    return walkableNavState;
                }

                /**
                 * Tick 予算超過時にスタック検査状態を巻き戻し、1 Tick 後へ安全に繰延する。
                 */
                function deferStuckCheckOneTick() {
                    mEntry.lastProgressLoc = prevLoc;
                    mEntry.lastProgressDist = prevDist;
                    mEntry.stuckCount = prevStuckCount;
                    mEntry.nextStuckCheckAt = nowTimeSec + CONFIG.bombMiceLateralBudgetDeferSec;
                }

                // 条件 A: ターゲットが高所（足元基準 footDz >= 85 UU, 30 m 以内）で停滞・部分経路停止
                // 30 m 以内の完全歩行可能 NavMesh 経路がある場合は通常 NavMesh 追尾へ復帰させる
                var elevatedStalled = (footDz >= elevatedFootThresh && distXY <= CONFIG.bombMiceElevatedMaxXyUU &&
                    ((closedDist < CONFIG.bombMiceMinCloseProgressUU && zGainWin < CONFIG.bombMiceMinZProgressUU) ||
                     (distXY <= CONFIG.bombMiceCloseWallXyUU && (moveStatus !== 3 || partialPath))));
                if (canClimbNow && elevatedStalled) {
                    // 高崖・氷壁（footDz >= 180 UU）では 13 体密集時の迂回予算消費・繰延飢餓を避けて直接登攀判定へ進む
                    if (footDz < CONFIG.bombMiceLateralTallCliffFootDzUU &&
                        distToTarget > CONFIG.bombMiceTriggerRadiusUU && distXY <= CONFIG.bombMiceLateralMaxRangeUU) {
                        var elevDetourRes = tryStartBombMouseLateralDetour(
                            worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH,
                            moveStatus, partialPath, true, true, nowTimeSec
                        );
                        if (elevDetourRes === 1) {
                            return;
                        }
                        if (elevDetourRes === -1) {
                            deferStuckCheckOneTick();
                            return;
                        }
                    }
                    var elevNavRes = checkWalkableNavOnce();
                    if (elevNavRes === -1) {
                        deferStuckCheckOneTick();
                        return;
                    }
                    if (elevNavRes === 0) {
                        var elevClimbRes = enterBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH, nowTimeSec);
                        if (elevClimbRes === 1) {
                            tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH, nowTimeSec);
                            return;
                        }
                        if (elevClimbRes === -1) {
                            deferStuckCheckOneTick();
                            return;
                        }
                        climbRejectedInTick = true;
                    } else {
                        // 30 m 以内の完全歩行可能 NavMesh 経路が存在するため飛行登攀を禁止し、通常 NavMesh 追尾へ復帰させる
                        forceRepath = true;
                    }
                }

                // 条件 B: 障害物・壁に引っかかり実移動 < 70 UU（低障害物は左右迂回を最優先、完全歩行可能経路あり時は通常追尾優先）
                if (movedDist < CONFIG.bombMiceStuckMinProgressUU) {
                    if ((footDz < CONFIG.bombMiceLateralTallCliffFootDzUU || distXY > 450.0) &&
                        distToTarget > CONFIG.bombMiceTriggerRadiusUU && distXY <= CONFIG.bombMiceLateralMaxRangeUU) {
                        var stuckDetourRes = tryStartBombMouseLateralDetour(
                            worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH,
                            moveStatus, partialPath, false, footDz >= elevatedFootThresh, nowTimeSec
                        );
                        if (stuckDetourRes === 1) {
                            return;
                        }
                        if (stuckDetourRes === -1) {
                            deferStuckCheckOneTick();
                            return;
                        }
                    }
                    var shouldClimbStuck = false;
                    if (canClimbNow && !climbRejectedInTick) {
                        // 物理スタック時（stuckCount >= 2 / 入口混雑含む）も必ず NavMesh 到達性を確認し、
                        // 30 m 以内の完全歩行可能経路が存在する場合は通常追尾を優先する
                        var stuckNavRes = checkWalkableNavOnce();
                        if (stuckNavRes === -1) {
                            deferStuckCheckOneTick();
                            return;
                        }
                        if (stuckNavRes === 1) {
                            // 完全歩行可能経路あり: 平地小段差の初回のみ控えめ跳躍を許可し、通常追尾を再発行
                            // ただし開放氷壁下で壊れた坂道 NavMesh により 3 回以上完全停止した場合は密閉建物検査付きで登攀へフォールバック
                            if (footDz < elevatedFootThresh && mEntry.stuckCount === 1) {
                                triggerBombMouseVault(worldPtr, mEntry, chosen.human, ratLoc, chosen.loc, nowTimeSec);
                            } else if (mEntry.stuckCount >= 3 && footDz >= elevatedFootThresh && (moveStatus !== 3 || partialPath)) {
                                shouldClimbStuck = true;
                            }
                            forceRepath = true;
                        } else if (mEntry.stuckCount >= 2 || footDz >= elevatedFootThresh) {
                            shouldClimbStuck = true;
                        } else if (!triggerBombMouseVault(worldPtr, mEntry, chosen.human, ratLoc, chosen.loc, nowTimeSec)) {
                            shouldClimbStuck = true;
                        }
                    }
                    if (shouldClimbStuck) {
                        var stuckClimbRes = enterBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH, nowTimeSec);
                        if (stuckClimbRes === 1) {
                            tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, tgtHH, nowTimeSec);
                            return;
                        }
                        if (stuckClimbRes === -1) {
                            deferStuckCheckOneTick();
                            return;
                        }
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
     * 召喚された爆弾ネズミ個体のみへ体力・速度・急斜面踏破・水辺這い上がり物理およびレプリケーション用 Summoner を適用する。
     * バニラ SpawnAI (0xE84190) は Outer (ADH_SpellManager) を ADH_PlayerState へキャストして NULL を書き込むため、
     * 傀儡術者の ADH_PlayerState を Summoner (+0x9D8, COND_None) へ明示設定し、クライアント側霊界視野の青枠判定を可能にする。
     * @param {NativePointer} ratPtr - 召喚直後の爆弾ネズミポインタ。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ（未解決時は NULL）。
     */
    function configureSpawnedBombMouse(ratPtr, casterPS) {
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
        if (casterPS && !casterPS.isNull() && !core.isPendingKill(casterPS) &&
            core.isA(casterPS, core.getPlayerStateClass()) &&
            casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
            ratPtr.add(OFFSETS.ADH_AnimalCharacter_Summoner).writePointer(casterPS);
        }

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
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     * @param {NativePointer} instigatorHuman - 術者の ADH_HumanCharacter ポインタ。
     * @param {NativePointer} preferredTarget - 詠唱時の初期指定ターゲット。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {Array<Object>} targetPool - 優先ターゲット候補配列。
     * @returns {boolean} 新規登録した場合は true。
     */
    function registerSummonedBombMouse(ratPtr, casterPS, instigatorHuman, preferredTarget, nowTimeSec, targetPool) {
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

        configureSpawnedBombMouse(ratPtr, casterPS);
        var wtCur = core.getWorldAndTime();
        var curGs = core.getCurrentGameState();
        if (!shipCache.valid && !curGs.isNull()) {
            updateWarshipCache(curGs);
        }
        var mcPtr = ratPtr.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        var mcKey = (!mcPtr.isNull() && !core.isPendingKill(mcPtr)) ? mcPtr.toString() : '';
        var initLoc = core.getActorLocation(ratPtr);
        var startedOnShip = isBombMouseOnShip(ratPtr, initLoc);
        var ratCapsule = readActorCapsuleMetrics(
            ratPtr,
            CONFIG.bombMiceDefaultCapsuleHalfHeightUU,
            CONFIG.bombMiceDefaultCapsuleRadiusUU
        );
        // パック召喚時のスタック検査・低速監視を複数 Tick へ分散して 2C4G サーバーのスパイクを防ぐ
        var packStaggerSec = (ratSpawnCounter % 6) * 0.05;
        ratSpawnCounter = (ratSpawnCounter + 1) & 0x7FFFFFFF;
        var validNowSec = Number.isFinite(nowTimeSec) ? nowTimeSec : 0.0;
        var ratLifetimeJitterSec = CONFIG.bombMiceLifetimeJitterMinSec +
            Math.random() * (CONFIG.bombMiceLifetimeJitterMaxSec - CONFIG.bombMiceLifetimeJitterMinSec);
        var entry = {
            rat: ratPtr,
            controller: ctrl,
            moveCompKey: mcKey,
            startedOnShip: startedOnShip,
            capsuleHalfHeight: ratCapsule.halfHeight,
            capsuleHeight: ratCapsule.fullHeight,
            capsuleRadius: ratCapsule.radius,
            ptrKey: ident.ptrKey,
            internalIndex: ident.internalIndex,
            nameRaw: ident.nameRaw,
            identityKey: ident.identityKey,
            instigatorHuman: instigatorHuman,
            preferredTarget: preferredTarget,
            expiresAt: validNowSec + CONFIG.bombMiceMaxLifetimeSec + ratLifetimeJitterSec,
            currentTarget: ptr(0),
            lastTargetLoc: null,
            lastProgressLoc: initLoc ? { x: initLoc.x, y: initLoc.y, z: initLoc.z } : null,
            lastProgressDist: null,
            nextStuckCheckAt: nowTimeSec + CONFIG.bombMiceStuckCheckIntervalSec + packStaggerSec,
            stuckCount: 0,
            nextVaultAt: 0.0,
            navPriorityActive: false,
            navPriorityStampAt: 0.0,
            navCacheValid: false,
            navCacheTime: 0.0,
            navCacheResult: false,
            navCacheCompletePath: false,
            navCacheFromLoc: null,
            navCacheToLoc: null,
            lateralPhase: 0,
            lateralSide: 0,
            lateralLastSide: 0,
            lateralSideMemoryUntil: 0.0,
            lateralFailedSide: 0,
            lateralFailedSideUntil: 0.0,
            lateralPhaseStartAt: 0.0,
            lateralUntil: 0.0,
            lateralNextStallCheckAt: 0.0,
            lateralStartLoc: null,
            lateralStallLoc: null,
            lateralStartTargetDist: 0.0,
            lateralWp1: null,
            lateralWp2: null,
            lateralForwardX: 0.0,
            lateralForwardY: 0.0,
            lateralClearDist: 0.0,
            lateralCooldownUntil: 0.0,
            nextLateralProbeAt: nowTimeSec + 0.40 + packStaggerSec,
            lateralFailStreak: 0,
            lateralBudgetDefers: 0,
            lowSpeedSince: 0.0,
            nextLowSpeedCheckAt: nowTimeSec + 0.35 + packStaggerSec,
            climbPhase: 0,
            climbStartAt: 0.0,
            climbStartZ: 0.0,
            climbStartFootZ: 0.0,
            climbSegmentIndex: 0,
            climbSegmentGoalZ: 0.0,
            climbVelZCurrent: CONFIG.bombMiceClimbVelZInitial,
            climbCheckedAboveTarget: false,
            climbIsElevatedCliff: false,
            climbApproachProbeDist: 0.0,
            climbLastWallDist: 99999.0,
            climbNextSegmentCheckAt: 0.0,
            climbLastZCheckAt: 0.0,
            climbLastCheckZ: 0.0,
            climbBackoffUntil: 0.0,
            climbNoZCount: 0,
            climbCrestUntil: 0.0,
            climbCrestNextFloorAt: 0.0,
            climbCooldownUntil: 0.0,
            climbNextShipTraceAt: 0.0,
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
        entry.lateralPhase = 0;
        entry.lateralSide = 0;
        entry.lateralUntil = 0.0;
        entry.lateralWp1 = null;
        entry.lateralWp2 = null;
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
        entry.lateralPhase = 0;
        entry.lateralSide = 0;
        entry.lateralUntil = 0.0;
        entry.lateralWp1 = null;
        entry.lateralWp2 = null;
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
     * スペルインスタンスの SummonedAIs に含まれる未登録の爆弾ネズミを追跡テーブルへ補完登録する。
     * @param {NativePointer} spellPtr - TS_BombMice_C インスタンスポインタ。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     * @param {NativePointer} instigatorHuman - 術者の ADH_HumanCharacter ポインタ。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     * @param {Function} getTargetPoolFn - 優先ターゲット候補配列を遅延取得する関数。
     */
    function harvestSummonedBombMiceFromSpell(spellPtr, casterPS, instigatorHuman, nowTimeSec, getTargetPoolFn) {
        if (!spellPtr || spellPtr.isNull() || core.isPendingKill(spellPtr)) {
            return;
        }
        var preferredTarget = spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_CurrentCastingTarget).readPointer();
        var aiArr = spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIs);
        var aiData = aiArr.readPointer();
        var aiNum = aiArr.add(8).readS32();
        if (aiData.isNull() || aiNum <= 0 || aiNum > 64) {
            return;
        }
        for (var j = 0; j < aiNum; j++) {
            var rat = aiData.add(j * 8).readPointer();
            if (rat.isNull() || core.isPendingKill(rat) || getTrackedBombMouse(rat)) {
                continue;
            }
            registerSummonedBombMouse(rat, casterPS, instigatorHuman, preferredTarget, nowTimeSec, getTargetPoolFn());
        }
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
        var castTier = spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var targetCount = CONFIG.bombMiceCountByTier[castTier] || 0;
        activeBombMiceSpells.set(spellPtr.toString(), {
            spell: spellPtr,
            casterPS: casterPS,
            instigatorHuman: instigatorHuman,
            castTime: wt.timeSeconds,
            targetCount: targetCount,
            expireRequested: false
        });
        core.log('[TS_BombMice] 召喚開始 spell=' + spellPtr + ' tier=' + castTier + ' targetCount=' + targetCount);
    }

    /**
     * 最大生存時間に達した爆弾ネズミを起爆させずに自然死亡（失敗時は強制破棄）させる。
     * @param {Object} entry - 期限切れとなった爆弾ネズミ追跡エントリ。
     * @param {NativePointer} world - 現在の UWorld ポインタ。
     * @param {string} reason - 終了理由ラベル（ログ用）。
     */
    function expireBombMouse(entry, world, reason) {
        if (!entry || entry.detonated) {
            return;
        }
        var ratPtr = entry.rat;
        defuseBombMouse(entry, reason);
        if (!ratPtr || ratPtr.isNull() || core.isPendingKill(ratPtr)) {
            return;
        }
        if ((ADH_Character_IsAlive(ratPtr) & 1) !== 0) {
            try {
                UGameplayStatics_ApplyDamage(ratPtr, CONFIG.bombMiceLifetimeKillDamage, ptr(0), ptr(0), ptr(0));
            } catch (eDmg) {}
        }
        if (!core.isPendingKill(ratPtr) && (ADH_Character_IsAlive(ratPtr) & 1) !== 0 &&
            world && !world.isNull()) {
            try {
                UWorld_DestroyActor(world, ratPtr, 0, 1);
            } catch (eDestroy) {}
        }
    }

    /**
     * 爆弾ネズミスペル満了時の切り離し処理を行う。
     * 未登録の召喚済み個体を先行回収した上で SummonedAIs の ArrayNum を 0 化し、
     * 直後に走る UDH_TotemSpell_Summoning::BeginDestroy の Suicide 巻き添え殺害を防止するとともに、
     * SpawnCount へ番兵値を書き込んで進行中 EQS コールバックからの再試行スピンループを遮断する。
     * 各個体の生存・自然死亡（90 秒＋3〜15 秒）および起爆は独立して onBombMiceTick で管理し続ける。
     * @param {NativePointer} spellPtr - 期限切れとなった TS_BombMice_C インスタンスポインタ。
     */
    function handleBombMiceOnExpired(spellPtr) {
        if (!spellPtr || spellPtr.isNull()) {
            return;
        }
        var expSpellKey = spellPtr.toString();
        var sEntry = activeBombMiceSpells.get(expSpellKey);
        if (!core.isPendingKill(spellPtr)) {
            var wt = core.getWorldAndTime();
            var casterPS = (sEntry && sEntry.casterPS && !sEntry.casterPS.isNull() && !core.isPendingKill(sEntry.casterPS))
                ? sEntry.casterPS
                : core.resolveCasterPlayerState(spellPtr, ptr(0));
            var instigatorHuman = (sEntry && sEntry.instigatorHuman)
                ? sEntry.instigatorHuman
                : core.getHumanFromPlayerState(casterPS);
            var lazyPool = null;
            try {
                harvestSummonedBombMiceFromSpell(
                    spellPtr,
                    casterPS,
                    instigatorHuman,
                    wt.timeSeconds,
                    function () {
                        if (lazyPool === null) {
                            lazyPool = buildTargetableExplorerPool(collectLivingExplorerTargets());
                        }
                        return lazyPool;
                    }
                );
            } catch (eHarvest) {}
            // BeginDestroy (0xE5FB0F) の Suicide ループをスキップしつつ、SpawnAI (0xE8477D) の EQS 再試行ループも完全停止させる
            try {
                spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIs + 8).writeS32(0);
                spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_SpawnCount).writeS32(EXPIRED_SPAWN_COUNT_SENTINEL);
            } catch (eDetach) {}
        }
        activeBombMiceSpells.delete(expSpellKey);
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
        tickLateralTracesRemaining = CONFIG.bombMiceMaxLateralTracesPerTick;
        tickClimbChecksRemaining = CONFIG.bombMiceMaxClimbChecksPerTick;
        tickNavQueriesRemaining = CONFIG.bombMiceMaxNavQueriesPerTick;
        ratSpawnCounter = 0;
        shipCache.valid = false;
        shipCache.warship = ptr(0);
        if (cachedClasses.navQueryNoClimb.isNull() || core.isPendingKill(cachedClasses.navQueryNoClimb)) {
            cachedClasses.navQueryNoClimb = ptr(0);
            cachedClasses.navQueryNoClimbTried = false;
        }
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
        tickLateralTracesRemaining = CONFIG.bombMiceMaxLateralTracesPerTick;
        tickClimbChecksRemaining = CONFIG.bombMiceMaxClimbChecksPerTick;
        tickNavQueriesRemaining = CONFIG.bombMiceMaxNavQueriesPerTick;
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

        // 1) アクティブな TS_BombMice_C の SummonedAIs に未登録個体があれば補完登録し、全個体スポーン完了後は即時 Expire させる
        if (activeBombMiceSpells.size > 0) {
            var spells = Array.from(activeBombMiceSpells.entries());
            var spellsToExpire = [];
            for (var i = 0; i < spells.length; i++) {
                var sk = spells[i][0];
                var sEntry = spells[i][1];
                if (!sEntry || !sEntry.spell || sEntry.spell.isNull() || core.isPendingKill(sEntry.spell)) {
                    activeBombMiceSpells.delete(sk);
                    continue;
                }
                var tickCasterPS = (sEntry.casterPS && !sEntry.casterPS.isNull() && !core.isPendingKill(sEntry.casterPS))
                    ? sEntry.casterPS
                    : core.resolveCasterPlayerState(sEntry.spell, ptr(0));
                harvestSummonedBombMiceFromSpell(sEntry.spell, tickCasterPS, sEntry.instigatorHuman, wt.timeSeconds, getTargetPool);
                // ConditionalBeginDestroy は PendingKill ではなく RF_BeginDestroyed のみ設定するため、bExpired でも即座に退避する
                if (sEntry.spell.add(BASE_OFFSETS.UDH_TotemSpell_bExpired).readU8() !== 0) {
                    try {
                        sEntry.spell.add(OFFSETS.UDH_TotemSpell_Summoning_SpawnCount).writeS32(EXPIRED_SPAWN_COUNT_SENTINEL);
                    } catch (eStopSpin) {}
                    activeBombMiceSpells.delete(sk);
                    continue;
                }
                if (!sEntry.expireRequested && sEntry.targetCount > 0 &&
                    Number.isFinite(wt.timeSeconds) && Number.isFinite(sEntry.castTime)) {
                    var spawnCount = sEntry.spell.add(OFFSETS.UDH_TotemSpell_Summoning_SpawnCount).readS32();
                    if (spawnCount >= sEntry.targetCount &&
                        wt.timeSeconds >= sEntry.castTime + CONFIG.bombMiceMinActiveSec) {
                        sEntry.expireRequested = true;
                        spellsToExpire.push(sEntry.spell);
                    }
                }
            }
            // ループ外で Expire() を実行し、handleBombMiceOnExpired による activeBombMiceSpells 再入変更を完全に排除する
            for (var eIdx = 0; eIdx < spellsToExpire.length; eIdx++) {
                core.expireSpell(spellsToExpire[eIdx]);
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
            if (Number.isFinite(mEntry.expiresAt) && wt.timeSeconds >= mEntry.expiresAt) {
                expireBombMouse(mEntry, wt.world, 'lifetime_expired');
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
            if (spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_bExpired).readU8() !== 0) {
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
                var casterPS = (sEntry && sEntry.casterPS && !sEntry.casterPS.isNull() && !core.isPendingKill(sEntry.casterPS))
                    ? sEntry.casterPS
                    : core.resolveCasterPlayerState(this.spellPtr, ptr(0));
                var instigatorHuman = sEntry ? sEntry.instigatorHuman : core.getHumanFromPlayerState(casterPS);
                var preferredTarget = this.spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_CurrentCastingTarget).readPointer();
                var aiArr = this.spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIs);
                var aiData = aiArr.readPointer();
                var aiNum = aiArr.add(8).readS32();
                var wt = core.getWorldAndTime();
                if (!aiData.isNull() && aiNum > this.prevAiCount && aiNum <= 64) {
                    var targetPool = buildTargetableExplorerPool(collectLivingExplorerTargets());
                    for (var j = this.prevAiCount; j < aiNum; j++) {
                        var newRat = aiData.add(j * 8).readPointer();
                        registerSummonedBombMouse(newRat, casterPS, instigatorHuman, preferredTarget, wt.timeSeconds, targetPool);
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
