/**
 * @file カスタムスペルサーバー実装パッチ（完全ゼロ資産・純 JS UClass メモリ合成 + 5 スペル全実装）。
 * サーバー側 .pak / .uasset / .uexp を一切使用せず、UE4 ネイティブ API で UBlueprintGeneratedClass を
 * メモリ上に動的合成し、クライアント側 BP_DreadGameInstance.ThrallSpells [5..9] とビット一致する
 * ClassNetCacheChecksum を維持したまま以下 5 スペルを実行する:
 * - [5] TS_BombMice_C   (爆弾ネズミ)     : バニラネズミ召喚 + 純 JS 専用 NavMesh 経路探索・急斜面/垂直壁登攀・軍艦登船防止 + 接近 0.4s / 死亡時起爆
 * - [6] TS_BoomShip_C   (船体爆破)       : 段階別に船体へ 2/4/6 箇所の破口を生成
 * - [7] TS_Teleport_C   (テレポート)     : 指定トーテムへの転移 + 牢獄脱出 + ニトロ破壊 + 霊界演出
 * - [8] TS_Intimidate_C (威嚇)           : 半径 50m 丸腰化 + 暗視野カメラフェード + 段階別スタミナ回復遅延 + 攻撃権威遮断
 * - [9] TS_Transfer_C   (エネルギー譲渡) : 生存中の仲間傀儡のみ指定可能な段階別チャージ譲渡
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・オフセット・ネイティブ関数・状態変数・コールバック
    // ========================================================================
    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var moduleBase = Module.findBaseAddress(MODULE_NAME);
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    // 78 度可歩行斜面および 75 度復帰ヒステリシス判定用コサイン閾値
    var WALKABLE_SLOPE_COS_78 = Math.cos(78.0 * Math.PI / 180.0);
    var WALKABLE_RECOVER_COS_75 = Math.cos(75.0 * Math.PI / 180.0);
    // 素手インベントリ種別（EInventoryType::CCT_FISTS = 0x23）
    var INVENTORY_TYPE_FISTS = 35;
    var MAX_GANGWAY_CACHE = 2048;

    // 調整可能パラメータ
    var CONFIG = {
        // 爆弾ネズミ（TS_BombMice）: 召喚ネズミ移動物理 + 純 JS 専用 NavMesh 経路探索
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
        bombMiceElevatedDzUU: 95.0,
        bombMiceElevatedMaxXyUU: 950.0,
        bombMiceCloseWallXyUU: 450.0,
        bombMiceMinCloseProgressUU: 90.0,
        bombMiceMinZProgressUU: 45.0,
        bombMiceClimbFlySpeed: 900.0,
        bombMiceClimbVelZ: 480.0,
        bombMiceClimbVelXY: 230.0,
        bombMiceClimbBackoffVelXY: 220.0,
        bombMiceClimbBackoffVelZ: 280.0,
        bombMiceClimbBackoffSec: 0.26,
        bombMiceCrestVelXY: 520.0,
        bombMiceCrestVelZ: -40.0,
        bombMiceCrestDurationSec: 0.42,
        bombMiceClimbTopMarginUU: 35.0,
        bombMiceClimbMinClearanceUU: 150.0,
        bombMiceClimbMaxDurationSec: 4.5,
        bombMiceClimbMaxZGainUU: 1400.0,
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
        bombMiceExplosionDamage: 7.0,
        bombMiceExplosionInnerRadius: 150.0,
        bombMiceExplosionOuterRadius: 1000.0,

        // 船体爆破（TS_BoomShip）
        boomShipCooldownSec: 300.0,
        boomShipDurationsByTier: { 2: 2.0, 3: 4.0, 4: 6.0 },
        boomShipBreachesByTier: {
            2: { count: 2, radius: 500.0 },
            3: { count: 4, radius: 1000.0 },
            4: { count: 6, radius: 1500.0 }
        },

        // テレポート（TS_Teleport）
        teleportCooldownSec: 120.0,
        teleportDurationSec: 2.0,
        teleportHealthFactorByTier: { 2: 0.8, 3: 0.9, 4: 1.0 },
        teleportSpiritWalkFallbackSec: 2.6,
        teleportSpiritWalkExitDelaySec: 0.15,

        // 威嚇（TS_Intimidate）: 通知なし・効果音のみ・即発動 / 半径 50m / 暗視野 + 段階別スタミナ回復遅延 + COND_OwnerOnly クライアント丸腰同期
        intimidateCooldownSec: 240.0,
        intimidateRadiusUU: 5000.0,
        intimidateDurationsByTier: { 2: 5.0, 3: 10.0, 4: 15.0 },
        intimidateStaminaRegenDelayByTier: { 2: 0.0, 3: 3.0, 4: 5.0 },
        intimidateNativeStaminaDelaySec: 5.0, // ADH_HumanCharacter::Tick（0xD74F44）のネイティブ 5.0 秒閾値
        intimidateRepSignalValue: -1.0, // SanityBoostRemaining（+0xFF0, COND_OwnerOnly）へ書き込むクライアント毎フレーム丸腰同期信号
        intimidateCameraFadeAlpha: 0.74,
        intimidateCameraFadeTimeSec: 0.45,
        intimidateCameraFadeOutTimeSec: 0.35,
        intimidateCameraFadeColorBGRA: 0xFF000000,
        intimidateCleanupRetryDelaysSec: [0.5, 1.5, 3.0],
        intimidateCleanupRetryMaxWindowSec: 6.0,
        intimidateCleanupNullPcPollSec: 0.5,

        // エネルギー譲渡（TS_Transfer）: 通知なし・効果音のみ・仲間の傀儡のみ指定可能
        transferCooldownSec: 90.0,
        transferDurationSec: 2.5,
        transferChargeByTier: {
            2: 0.205, // 段階 1（TST_ONE）
            3: 0.555, // 段階 2（TST_TWO）
            4: 1.000  // 段階 3（TST_THREE / 最大）
        }
    };

    // 検証済み RVA 一覧（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        GUObjectArray: 0x45C40C8,
        GWorld: 0x46ED420,
        FCollisionResponseParams_DefaultResponseParam: 0x46C6EA8,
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

        // DreadHunger / Engine StaticClass 取得
        UDH_TotemSpell_StaticClass: 0xEF7CA0,
        UDH_TotemSpell_Summoning_StaticClass: 0xEFD210,
        ADH_HumanCharacter_GetPrivateStaticClass: 0xEC3DA0,
        ADH_PlayerState_GetPrivateStaticClass: 0xEED6B0,
        ADH_PlayerController_GetPrivateStaticClass: 0xEE2F70,
        ADH_ThrallTotem_GetPrivateStaticClass: 0xEF76F0,
        ADH_PrisonerPawn_GetPrivateStaticClass: 0xEF3D00,
        ADH_NitroInventory_GetPrivateStaticClass: 0xEE4FE0,
        ADH_Warship_GetPrivateStaticClass: 0xF05BF0,
        APawn_GetPrivateStaticClass: 0x2A9E710,

        // GameInstance・GameState 関連
        UDH_GameInstance_Init: 0xD9A200,
        ADH_GameState_HandleMatchHasStarted: 0xD99080,
        ADH_GameState_Tick: 0xDAD420,

        // クライアント RPC 診断（onEnter のみ）
        ADH_PC_SetEquippedSpells_Impl: 0xE4E2B0,
        ADH_PC_CastTotemSpell_Impl: 0xE2F3B0,

        // トーテムスペル制御
        UDH_TotemSpell_IsValidCastingTarget: 0xE756C0,
        UDH_TotemSpell_CanCast: 0xEF99A0,
        UDH_TotemSpell_DoSpellEffects: 0xEFA0E0,
        UDH_TotemSpell_OnCast: 0xEFA550,
        UDH_TotemSpell_OnExpired: 0xEFA590,
        UDH_TotemSpell_GetPlayerCaster: 0xE70040,

        // スペルエネルギー操作
        ADH_SpellManager_ModifySpellChargeLevel: 0xE76070,

        // 船体爆破（TS_BoomShip）
        UDH_GameplayStatics_GetWarship: 0xE91C00,
        ADH_Warship_SpawnBreaches: 0xE84F90,

        // テレポート（TS_Teleport）
        AActor_K2_TeleportTo: 0x22E14B0,
        AActor_K2_SetActorRotation: 0x22E1260,
        ADH_PrisonerPawn_GetBrig: 0xE6B350,
        ADH_BrigCell_FreePrisoner: 0xE69380,
        ADH_DestructibleActor_BreakApart: 0xDBFB20,
        ADH_HumanCharacter_GetSelectedInventory: 0xD59620,
        ADH_Inventory_SetDurability: 0xDE2830,
        ADH_Inventory_DecreaseItemStack: 0xDC56D0,
        ADH_Character_SetCurrentHealth: 0xD6E5C0,

        // 爆弾ネズミ（TS_BombMice）および純 JS NavMesh 経路探索
        ADH_Character_OnDied: 0xEA11C0,
        ADH_AnimalCharacter_TakeDamage: 0xD73410,
        ADH_AnimalCharacter_Destroyed: 0xD4FDA0,
        UDH_TotemSpell_Summoning_SpawnAI: 0xE84190,
        AAIController_GetPrivateStaticClass: 0x2DE69C0,
        AAIController_MoveToActor: 0x2D70720,
        AAIController_MoveToLocation: 0x2D708B0,
        AAIController_StopMovement: 0x2D7A130,
        AAIController_GetMoveStatus: 0x2D6BFB0,
        AAIController_HasPartialPath: 0x2D6D670,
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
        FActorSpawnParameters_Ctor: 0x29584A0,
        UWorld_SpawnActor: 0x2624510,
        UGameplayStatics_BeginDeferredActorSpawnFromClass: 0x25570C0,
        UGameplayStatics_FinishSpawningActor: 0x255FCF0,
        UWorld_DestroyActor: 0x2616240,

        // キャラクター・霊界・カメラフェード・スタミナ・タイマー制御
        ADH_Character_IsAlive: 0xD5C850,
        ADH_HumanCharacter_SetIsSpiritWalking: 0xD70310,
        ADH_HumanCharacter_ModifyStamina: 0xD5E0D0,
        APlayerController_ClientSetCameraFade: 0x2AA7C70,
        AActor_GetWorldTimerManager: 0x22DDC30,
        FTimerManager_FindTimer: 0x28F2D80,
        FTimerManager_InternalClearTimer: 0x28F6A00,

        // インベントリ強制丸腰・攻撃権威遮断（威嚇用）
        FInventorySelection_GetInventory: 0xDCC660,
        UDH_InventoryManager_HolsterInventory_Impl: 0xDD2450,
        UDH_InventoryManager_SelectInventory_Impl: 0xDE20C0,
        UDH_InventoryManager_UseInventory_Impl: 0xDEABB0,
        UDH_InventoryManager_AimInventory_Impl: 0xDBD3D0,
        UDH_InventoryManager_ReloadInventory_Impl: 0xDDE3A0,
        UDH_InventoryManager_DropInventory_Impl: 0xDC6540,
        ADH_Weapon_Ranged_HitActor_Impl: 0xE04C50,
        ADH_Weapon_Melee_ApplyMeleeDamage_Impl: 0xDF6710
    };

    // UE4 構造体オフセット一覧
    var OFFSETS = {
        UObject_InternalIndex: 0x0C,
        UObject_ClassPrivate: 0x10,
        UObject_NamePrivate: 0x18,
        UStruct_ChainArray: 0x30,
        UStruct_ChainDepth: 0x38,
        FUObjectArray_Objects: 0x10,
        FUObjectArray_NumElements: 0x24,
        FUObjectArray_NumChunks: 0x2C,
        UClass_ClassFlags: 0xCC,
        UClass_ClassWithin: 0xD8,
        UClass_ClassConfigName: 0xE8,
        UClass_ClassDefaultObject: 0x118,

        FDamageEvent_DamageTypeClass: 0x08,

        AActor_Owner: 0xE0,
        AActor_Instigator: 0x118,
        AActor_RootComponent: 0x130,
        UActorComponent_OwnerPrivate: 0xA0,
        USceneComponent_AttachParent: 0xC0,
        USceneComponent_ComponentToWorldQuat: 0x1C0,
        USceneComponent_ComponentToWorldTrans: 0x1D0,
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
        APawn_Controller: 0x258,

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

        UWorld_OwningGameInstance: 0x180,
        UWorld_TimeSeconds: 0x598,

        UDH_GameInstance_ThrallSpells: 0x440,
        ADH_GameState_PlayerArray: 0x238,
        ADH_GameState_Warship: 0x2B0,

        APawn_PlayerState: 0x240,
        ADH_PlayerController_PlayerState: 0x228,
        ADH_PlayerController_Pawn: 0x250,
        ADH_PlayerController_ControlledHuman: 0x588,

        ADH_PlayerState_SpellManager: 0x488,
        ADH_PlayerState_bIsDead: 0x570,
        ADH_PlayerState_bIsDisconnected: 0x571,
        ADH_PlayerState_bIsThrall: 0x572,
        ADH_PlayerState_OtherThralls: 0x578,

        ADH_HumanCharacter_InventoryComponent: 0x808,
        ADH_HumanCharacter_ShipBase: 0x9F8,
        ADH_HumanCharacter_CurrentStamina: 0xA50,
        ADH_HumanCharacter_bSpiritWalking: 0xC71,
        ADH_HumanCharacter_SpiritWalkTimerHandle: 0xD50,
        ADH_HumanCharacter_SanityBoostRemaining: 0xFF0, // COND_OwnerOnly 複製 float（クライアント丸腰監視トリガ用）
        ADH_HumanCharacter_LastStaminaExhaustedTime: 0x102C, // UWorld::TimeSeconds 基準（0.0=遅延なし、経過 5.0 秒以内で回復停止）

        UDH_InventoryManager_HumanOwner: 0xD8,
        UDH_InventoryManager_SelectedInventory: 0xF8,
        UDH_InventoryManager_SelectedViewClass: 0x150,

        ADH_Inventory_HumanOwner: 0x268,
        ADH_Inventory_InventoryType: 0x290,

        ADH_SpellManager_SpellTierLevels: 0x230,
        ADH_SpellManager_SpellChargeLevel: 0x284,

        UDH_TotemSpell_FriendlyName: 0x28,
        UDH_TotemSpell_Description: 0x40,
        UDH_TotemSpell_OnlineCode: 0x58,
        UDH_TotemSpell_TargetingType: 0x7A,
        UDH_TotemSpell_Duration: 0x80,
        UDH_TotemSpell_CooldownTime: 0xD4,
        UDH_TotemSpell_ValidCastingTargets: 0xE0,
        UDH_TotemSpell_bAllowCorpseTargets: 0xF0,
        UDH_TotemSpell_bAllowDoppelgangerTargets: 0xF1,
        UDH_TotemSpell_Caster: 0x118,
        UDH_TotemSpell_bDefault: 0x120,
        UDH_TotemSpell_bReleased: 0x121,
        UDH_TotemSpell_CastTier: 0x135,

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
        BP_Totem: '/Game/Blueprints/Game/Totems/BP_Totem.BP_Totem_C',
        BP_Prey_Rat: '/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C',
        BP_Explosion_Gunpowder_OffShip: '/Game/Blueprints/Game/BP_Explosion_Gunpowder_OffShip.BP_Explosion_Gunpowder_OffShip_C',
        DT_CannibalBite: '/Game/Blueprints/Game/DamageTypes/DT_CannibalBite.DT_CannibalBite_C'
    };

    // 合成対象 5 スペル定義（クライアント側 BP_DreadGameInstance.ThrallSpells [5..9] と完全一致する順序）
    var CUSTOM_SPELL_SPECS = [
        {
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
        },
        {
            packagePath: '/Game/Mods/TotemSpells/BoomShip/TS_BoomShip',
            className: 'TS_BoomShip_C',
            isSummoning: false,
            friendlyName: '船体爆破',
            description: '船の周囲に爆発を起こし船体に損傷を与える',
            onlineCode: 'BoomShip',
            targetingType: 3, // 術者発動型（STS_CASTER）
            cooldownTime: CONFIG.boomShipCooldownSec,
            durationMap: {
                1: 0.0,
                2: CONFIG.boomShipDurationsByTier[2],
                3: CONFIG.boomShipDurationsByTier[3],
                4: CONFIG.boomShipDurationsByTier[4]
            },
            allowCorpse: 0,
            allowDoppelganger: 0
        },
        {
            packagePath: '/Game/Mods/TotemSpells/Teleport/TS_Teleport',
            className: 'TS_Teleport_C',
            isSummoning: false,
            friendlyName: 'テレポート',
            description: '指定したトーテムの位置へ瞬間移動する',
            onlineCode: 'Teleport',
            targetingType: 1, // 対象指定型（STS_TARGET）
            cooldownTime: CONFIG.teleportCooldownSec,
            durationMap: { 1: 0.0, 2: CONFIG.teleportDurationSec, 3: CONFIG.teleportDurationSec, 4: CONFIG.teleportDurationSec },
            allowCorpse: 0,
            allowDoppelganger: 0
        },
        {
            packagePath: '/Game/Mods/TotemSpells/Intimidate/TS_Intimidate',
            className: 'TS_Intimidate_C',
            isSummoning: false,
            friendlyName: '威嚇',
            description: '周囲の船員を恐怖させ、一定時間アイテムを持てなくする',
            onlineCode: 'Intimidate',
            targetingType: 3, // 術者発動型・即発動（STS_CASTER）
            cooldownTime: CONFIG.intimidateCooldownSec,
            durationMap: {
                1: 0.0,
                2: CONFIG.intimidateDurationsByTier[2],
                3: CONFIG.intimidateDurationsByTier[3],
                4: CONFIG.intimidateDurationsByTier[4]
            },
            allowCorpse: 0,
            allowDoppelganger: 0
        },
        {
            packagePath: '/Game/Mods/TotemSpells/Transfer/TS_Transfer',
            className: 'TS_Transfer_C',
            isSummoning: false,
            friendlyName: 'エネルギー譲渡',
            description: '自身のエネルギーを段階に応じて指定した仲間の傀儡へ分け与える',
            onlineCode: 'Transfer',
            targetingType: 1, // 対象指定型・仲間の傀儡限定（STS_TARGET）
            cooldownTime: CONFIG.transferCooldownSec,
            durationMap: { 1: 0.0, 2: CONFIG.transferDurationSec, 3: CONFIG.transferDurationSec, 4: CONFIG.transferDurationSec },
            allowCorpse: 0,
            allowDoppelganger: 0
        }
    ];

    // グローバルポインタ
    var gUObjectArrayPtr = moduleBase.add(RVA.GUObjectArray);
    var gWorldPtr = moduleBase.add(RVA.GWorld);
    var defaultResponseParamPtr = moduleBase.add(RVA.FCollisionResponseParams_DefaultResponseParam);

    // UE4 ネイティブ関数バインディング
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

    var UDH_TotemSpell_StaticClass = new NativeFunction(moduleBase.add(RVA.UDH_TotemSpell_StaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UDH_TotemSpell_Summoning_StaticClass = new NativeFunction(moduleBase.add(RVA.UDH_TotemSpell_Summoning_StaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerState_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PlayerState_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerController_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PlayerController_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_ThrallTotem_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_ThrallTotem_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PrisonerPawn_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PrisonerPawn_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_NitroInventory_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_NitroInventory_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Warship_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_Warship_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var APawn_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.APawn_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });

    var UDH_TotemSpell_GetPlayerCaster = new NativeFunction(moduleBase.add(RVA.UDH_TotemSpell_GetPlayerCaster), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_SpellManager_ModifySpellChargeLevel = new NativeFunction(moduleBase.add(RVA.ADH_SpellManager_ModifySpellChargeLevel), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });

    var UDH_GameplayStatics_GetWarship = new NativeFunction(moduleBase.add(RVA.UDH_GameplayStatics_GetWarship), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Warship_SpawnBreaches = new NativeFunction(moduleBase.add(RVA.ADH_Warship_SpawnBreaches), 'void', ['pointer', 'pointer', 'int32', 'pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });

    var AActor_K2_TeleportTo = new NativeFunction(moduleBase.add(RVA.AActor_K2_TeleportTo), 'uint8', ['pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_K2_SetActorRotation = new NativeFunction(moduleBase.add(RVA.AActor_K2_SetActorRotation), 'uint8', ['pointer', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PrisonerPawn_GetBrig = new NativeFunction(moduleBase.add(RVA.ADH_PrisonerPawn_GetBrig), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_BrigCell_FreePrisoner = new NativeFunction(moduleBase.add(RVA.ADH_BrigCell_FreePrisoner), 'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_DestructibleActor_BreakApart = new NativeFunction(moduleBase.add(RVA.ADH_DestructibleActor_BreakApart), 'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_GetSelectedInventory = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_GetSelectedInventory), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Inventory_SetDurability = new NativeFunction(moduleBase.add(RVA.ADH_Inventory_SetDurability), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Inventory_DecreaseItemStack = new NativeFunction(moduleBase.add(RVA.ADH_Inventory_DecreaseItemStack), 'void', ['pointer', 'int32', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Character_SetCurrentHealth = new NativeFunction(moduleBase.add(RVA.ADH_Character_SetCurrentHealth), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });

    var AAIController_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.AAIController_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_MoveToActor = new NativeFunction(moduleBase.add(RVA.AAIController_MoveToActor), 'uint8', ['pointer', 'pointer', 'float', 'uint8', 'uint8', 'uint8', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_MoveToLocation = new NativeFunction(moduleBase.add(RVA.AAIController_MoveToLocation), 'uint8', ['pointer', 'pointer', 'float', 'uint8', 'uint8', 'uint8', 'uint8', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_StopMovement = new NativeFunction(moduleBase.add(RVA.AAIController_StopMovement), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_GetMoveStatus = new NativeFunction(moduleBase.add(RVA.AAIController_GetMoveStatus), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AAIController_HasPartialPath = new NativeFunction(moduleBase.add(RVA.AAIController_HasPartialPath), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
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
    var FActorSpawnParameters_Ctor = new NativeFunction(moduleBase.add(RVA.FActorSpawnParameters_Ctor), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UWorld_SpawnActor = new NativeFunction(moduleBase.add(RVA.UWorld_SpawnActor), 'pointer', ['pointer', 'pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UGameplayStatics_BeginDeferredActorSpawnFromClass = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_BeginDeferredActorSpawnFromClass), 'pointer', ['pointer', 'pointer', 'pointer', 'uint8', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UGameplayStatics_FinishSpawningActor = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_FinishSpawningActor), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UWorld_DestroyActor = new NativeFunction(moduleBase.add(RVA.UWorld_DestroyActor), 'uint8', ['pointer', 'pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });

    var ADH_Character_IsAlive = new NativeFunction(moduleBase.add(RVA.ADH_Character_IsAlive), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_SetIsSpiritWalking = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_SetIsSpiritWalking), 'void', ['pointer', 'int8', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_ModifyStamina = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_ModifyStamina), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var APlayerController_ClientSetCameraFade = new NativeFunction(moduleBase.add(RVA.APlayerController_ClientSetCameraFade), 'void', ['pointer', 'uint8', 'uint32', 'uint64', 'float', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_GetWorldTimerManager = new NativeFunction(moduleBase.add(RVA.AActor_GetWorldTimerManager), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FTimerManager_FindTimer = new NativeFunction(moduleBase.add(RVA.FTimerManager_FindTimer), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FTimerManager_InternalClearTimer = new NativeFunction(moduleBase.add(RVA.FTimerManager_InternalClearTimer), 'void', ['pointer', 'uint64'], { abi: 'win64', exceptions: 'propagate' });
    var FInventorySelection_GetInventory = new NativeFunction(moduleBase.add(RVA.FInventorySelection_GetInventory), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });

    // ゲームスレッド専用の再利用作業バッファ（毎フレームのヒープ確保を排除）
    var navPointBuf = Memory.alloc(16);
    var navOutBuf = Memory.alloc(16);
    var navExtentBuf = Memory.alloc(16);
    var fadeAlphaBuf = Memory.alloc(8);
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

    // UClass キャッシュ・動的合成状態・ゲームスレッド状態変数
    var cachedClasses = {
        human: ptr(0),
        playerState: ptr(0),
        playerController: ptr(0),
        thrallTotem: ptr(0),
        prisonerPawn: ptr(0),
        nitroInventory: ptr(0),
        pawn: ptr(0),
        bpTotem: ptr(0),
        bpPreyRat: ptr(0),
        bpExplosion: ptr(0),
        dtCannibalBite: ptr(0),
        aiController: ptr(0),
        warship: ptr(0)
    };

    var synthesizedSpellClasses = new Map();
    var registeredTargetKeys = new Set();
    var inSpellRegistration = false;

    var trackedWorldKey = '';
    var currentGameState = ptr(0);

    // 威嚇（TS_Intimidate）管理テーブル
    var intimidatedHumans = new Map();
    var pendingIntimidateCleanups = new Map();

    // テレポート（TS_Teleport）管理テーブル
    var activeTeleportTargets = new Map();
    var teleportSpiritWalkMap = new Map();

    // 爆弾ネズミ（TS_BombMice）管理テーブルおよび軍艦キャッシュ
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

    // replaceFast 退避先の元関数ラッパー
    var origHolsterInventory = null;
    var origSelectInventory = null;
    var origUseInventory = null;
    var origAimInventory = null;
    var origReloadInventory = null;
    var origDropInventory = null;
    var origRangedHitActor = null;
    var origMeleeApplyDamage = null;
    var origIsValidCastingTarget = null;
    var origCanCast = null;
    var origDoSpellEffects = null;
    var origOnCast = null;
    var origOnExpired = null;
    var origAnimalTakeDamage = null;

    // 常駐 NativeCallback 宣言（QuickJS GC によるトランポリン解放防止のためトップレベル固定）
    var holsterInventoryCb = new NativeCallback(handleHolsterInventory, 'void', ['pointer', 'uint8'], 'win64');
    var selectInventoryCb = new NativeCallback(handleSelectInventory, 'void', ['pointer', 'pointer'], 'win64');
    var useInventoryCb = new NativeCallback(handleUseInventory, 'void', ['pointer', 'pointer', 'pointer'], 'win64');
    var aimInventoryCb = new NativeCallback(handleAimInventory, 'void', ['pointer', 'uint8'], 'win64');
    var reloadInventoryCb = new NativeCallback(handleReloadInventory, 'void', ['pointer'], 'win64');
    var dropInventoryCb = new NativeCallback(handleDropInventory, 'void', ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'uint8', 'uint8'], 'win64');
    var rangedHitActorCb = new NativeCallback(handleRangedHitActor, 'void', ['pointer', 'pointer'], 'win64');
    var meleeApplyDamageCb = new NativeCallback(handleMeleeApplyDamage, 'void', ['pointer', 'pointer', 'pointer'], 'win64');
    var isValidCastingTargetCb = new NativeCallback(handleIsValidCastingTarget, 'uint8', ['pointer', 'pointer'], 'win64');
    var canCastCb = new NativeCallback(handleCanCast, 'uint8', ['pointer', 'pointer'], 'win64');
    var doSpellEffectsCb = new NativeCallback(handleDoSpellEffects, 'uint8', ['pointer', 'pointer'], 'win64');
    var onCastCb = new NativeCallback(handleOnCast, 'void', ['pointer', 'pointer'], 'win64');
    var onExpiredCb = new NativeCallback(handleOnExpired, 'void', ['pointer', 'pointer'], 'win64');
    var animalTakeDamageCb = new NativeCallback(handleAnimalTakeDamage, 'float', ['pointer', 'float', 'pointer', 'pointer', 'pointer'], 'win64');

    var pinnedCallbacks = [
        holsterInventoryCb,
        selectInventoryCb,
        useInventoryCb,
        aimInventoryCb,
        reloadInventoryCb,
        dropInventoryCb,
        rangedHitActorCb,
        meleeApplyDamageCb,
        isValidCastingTargetCb,
        canCastCb,
        doSpellEffectsCb,
        onCastCb,
        onExpiredCb,
        animalTakeDamageCb
    ];

    // ========================================================================
    // 2. 補助関数・スペル合成・5 スペル実行ロジック・フックハンドラ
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
     * ADH_ThrallTotem の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_ThrallTotem の UClass ポインタ。
     */
    function getThrallTotemClass() {
        if (cachedClasses.thrallTotem.isNull()) {
            cachedClasses.thrallTotem = ADH_ThrallTotem_GetPrivateStaticClass();
        }
        return cachedClasses.thrallTotem;
    }

    /**
     * ADH_PrisonerPawn の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_PrisonerPawn の UClass ポインタ。
     */
    function getPrisonerPawnClass() {
        if (cachedClasses.prisonerPawn.isNull()) {
            cachedClasses.prisonerPawn = ADH_PrisonerPawn_GetPrivateStaticClass();
        }
        return cachedClasses.prisonerPawn;
    }

    /**
     * ADH_NitroInventory の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_NitroInventory の UClass ポインタ。
     */
    function getNitroInventoryClass() {
        if (cachedClasses.nitroInventory.isNull()) {
            cachedClasses.nitroInventory = ADH_NitroInventory_GetPrivateStaticClass();
        }
        return cachedClasses.nitroInventory;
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
        var found = StaticFindObject(uClassStatic, ptr('0xffffffffffffffff'), buf, 0);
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
     * 爆弾ネズミ起爆用の BP_Explosion_Gunpowder_OffShip_C クラスを取得する。
     * @returns {NativePointer} 爆発アクター UClass ポインタ。
     */
    function getBpExplosionClass() {
        if (cachedClasses.bpExplosion.isNull()) {
            cachedClasses.bpExplosion = loadVanillaClass(VANILLA_PATHS.BP_Explosion_Gunpowder_OffShip);
        }
        return cachedClasses.bpExplosion;
    }

    /**
     * 爆弾ネズミ同士の連鎖防止用ダメージ種別 DT_CannibalBite_C を取得する。
     * @returns {NativePointer} ダメージ種別 UClass ポインタ。
     */
    function getDtCannibalBiteClass() {
        if (cachedClasses.dtCannibalBite.isNull()) {
            cachedClasses.dtCannibalBite = loadVanillaClass(VANILLA_PATHS.DT_CannibalBite);
        }
        return cachedClasses.dtCannibalBite;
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
        return dataPtr.readUtf16String(num - 1);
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
        if (!world || world.isNull()) {
            return { world: ptr(0), timeSeconds: 0.0 };
        }
        var t = world.add(OFFSETS.UWorld_TimeSeconds).readFloat();
        if (!Number.isFinite(t)) {
            t = 0.0;
        }
        return { world: world, timeSeconds: t };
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
     * 霊界歩行タイマーハンドル（+0xD50）を安全に解除してゼロクリアする。
     * @param {NativePointer} humanPtr - ADH_HumanCharacter ポインタ。
     */
    function clearSpiritWalkTimer(humanPtr) {
        if (!humanPtr || humanPtr.isNull() || isPendingKill(humanPtr)) {
            return;
        }
        var timerHandlePtr = humanPtr.add(OFFSETS.ADH_HumanCharacter_SpiritWalkTimerHandle);
        var rawHandle = timerHandlePtr.readU64();
        if (!rawHandle.equals(0)) {
            var timerManager = AActor_GetWorldTimerManager(humanPtr);
            if (!timerManager.isNull()) {
                var timerData = FTimerManager_FindTimer(timerManager, timerHandlePtr);
                if (!timerData.isNull()) {
                    FTimerManager_InternalClearTimer(timerManager, rawHandle);
                }
            }
            timerHandlePtr.writeU64(0);
        }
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
     * 動的合成したカスタムスペルクラスの CDO へ名称・効果時間・クールダウン・召喚設定を反映する。
     * @param {NativePointer} cdo - 合成 UClass の ClassDefaultObject ポインタ。
     * @param {Object} spec - CUSTOM_SPELL_SPECS の 1 要素。
     */
    function configureSpellCdo(cdo, spec) {
        writeOwnedFText(cdo.add(OFFSETS.UDH_TotemSpell_FriendlyName), spec.friendlyName);
        writeOwnedFText(cdo.add(OFFSETS.UDH_TotemSpell_Description), spec.description);
        writeOwnedFString(cdo.add(OFFSETS.UDH_TotemSpell_OnlineCode), spec.onlineCode);

        cdo.add(OFFSETS.UDH_TotemSpell_TargetingType).writeU8(spec.targetingType);
        writeTierTMap(cdo.add(OFFSETS.UDH_TotemSpell_Duration), spec.durationMap, false);
        cdo.add(OFFSETS.UDH_TotemSpell_CooldownTime).writeFloat(spec.cooldownTime);
        cdo.add(OFFSETS.UDH_TotemSpell_bAllowCorpseTargets).writeU8(spec.allowCorpse ? 1 : 0);
        cdo.add(OFFSETS.UDH_TotemSpell_bAllowDoppelgangerTargets).writeU8(spec.allowDoppelganger ? 1 : 0);
        cdo.add(OFFSETS.UDH_TotemSpell_bDefault).writeU8(0);
        cdo.add(OFFSETS.UDH_TotemSpell_bReleased).writeU8(1);

        if (spec.className === 'TS_BombMice_C') {
            var cannibalCls = loadVanillaClass(VANILLA_PATHS.TS_CannibalAttack);
            if (!cannibalCls.isNull()) {
                var cannibalCdo = cannibalCls.add(OFFSETS.UClass_ClassDefaultObject).readPointer();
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
            var ratCls = loadVanillaClass(VANILLA_PATHS.BP_Prey_Rat);
            if (!ratCls.isNull()) {
                cachedClasses.bpPreyRat = ratCls;
                captureWildRatCdoDefaultsOnce(ratCls);
                writeOwnedPointerTArray(cdo.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIClasses), [ratCls]);
            }
            writeTierTMap(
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
            writeOwnedPointerTArray(cdo.add(OFFSETS.UDH_TotemSpell_ValidCastingTargets), [getHumanClass()]);
        } else if (spec.className === 'TS_Teleport_C') {
            var totemCls = loadVanillaClass(VANILLA_PATHS.BP_Totem);
            if (totemCls.isNull()) {
                totemCls = getThrallTotemClass();
            }
            cachedClasses.bpTotem = totemCls;
            writeOwnedPointerTArray(cdo.add(OFFSETS.UDH_TotemSpell_ValidCastingTargets), [totemCls]);
        } else if (spec.className === 'TS_Transfer_C') {
            writeOwnedPointerTArray(cdo.add(OFFSETS.UDH_TotemSpell_ValidCastingTargets), [getHumanClass()]);
        } else if (spec.className === 'TS_Intimidate_C' || spec.className === 'TS_BoomShip_C') {
            writeOwnedPointerTArray(cdo.add(OFFSETS.UDH_TotemSpell_ValidCastingTargets), []);
        }
    }

    /**
     * 指定スペル定義の UBlueprintGeneratedClass をメモリ上に動的合成（既存時は再利用）し RootSet 保護する。
     * @param {Object} spec - CUSTOM_SPELL_SPECS の 1 要素。
     * @returns {NativePointer} 合成または取得した UClass ポインタ（失敗時は NULL）。
     */
    function synthesizeOrGetSpellClass(spec) {
        var cached = synthesizedSpellClasses.get(spec.className);
        if (cached && !cached.isNull() && !isPendingKill(cached)) {
            return cached;
        }

        var fullPath = spec.packagePath + '.' + spec.className;
        var uClassStatic = UClass_GetPrivateStaticClass();
        var existing = StaticFindObject(uClassStatic, ptr('0xffffffffffffffff'), Memory.allocUtf16String(fullPath), 0);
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
     * 指定した GameInstance（CDO または LIVE）の ThrallSpells へ全 5 カスタムスペルを合成・登録する。
     * @param {NativePointer} targetPtr - UDH_GameInstance インスタンスまたは CDO ポインタ。
     * @param {string} sourceTag - ログ出力用の呼び出し元タグ。
     */
    function registerAllCustomSpellsIntoTarget(targetPtr, sourceTag) {
        if (!targetPtr || targetPtr.isNull() || inSpellRegistration) {
            return;
        }
        var key = targetPtr.toString();
        var thrallSpellsPtr = targetPtr.add(OFFSETS.UDH_GameInstance_ThrallSpells);
        var beforeNum = thrallSpellsPtr.add(8).readS32();
        if (registeredTargetKeys.has(key) && beforeNum >= 5 + CUSTOM_SPELL_SPECS.length) {
            return;
        }

        inSpellRegistration = true;
        try {
            log('スペル合成・登録開始 [' + sourceTag + ' @ ' + targetPtr + '] 既存 ThrallSpells=' + beforeNum);
            var okCount = 0;
            for (var i = 0; i < CUSTOM_SPELL_SPECS.length; i++) {
                var spec = CUSTOM_SPELL_SPECS[i];
                try {
                    var clsPtr = synthesizeOrGetSpellClass(spec);
                    if (!clsPtr || clsPtr.isNull()) {
                        log('  [FAIL] 合成失敗: ' + spec.className);
                        continue;
                    }
                    var res = appendUniquePointerToTArray(thrallSpellsPtr, clsPtr);
                    okCount++;
                    log('  [OK] ' + spec.className + ' @ ' + clsPtr + ' (OnlineCode=' + spec.onlineCode + ', TT=' + spec.targetingType + ', array=' + (res.added ? ('added@' + res.index) : res.reason) + ')');
                } catch (e) {
                    log('  [ERR] ' + spec.className + ': ' + e.message);
                }
            }

            var afterNum = thrallSpellsPtr.add(8).readS32();
            if (okCount === CUSTOM_SPELL_SPECS.length) {
                registeredTargetKeys.add(key);
            }
            log('スペル合成・登録完了 [' + sourceTag + ']: 成功=' + okCount + '/' + CUSTOM_SPELL_SPECS.length + ', ThrallSpells=' + beforeNum + ' -> ' + afterNum);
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
     * 2 つの float 値を FVector2D（8 バイト）として uint64 値へパックする。
     * @param {number} fromFloat - 開始値（X）。
     * @param {number} toFloat - 終了値（Y）。
     * @returns {UInt64} パック済み 64 ビット値。
     */
    function packFVector2D(fromFloat, toFloat) {
        fadeAlphaBuf.writeFloat(fromFloat);
        fadeAlphaBuf.add(4).writeFloat(toFloat);
        return fadeAlphaBuf.readU64();
    }

    /**
     * 威嚇エントリから死亡・リスポーン・再接続後の最新 PlayerController を優先的に解決する。
     * @param {Object} entry - 威嚇状態または回収リトライエントリ。
     * @returns {NativePointer} 有効な APlayerController ポインタ（未解決時は NULL）。
     */
    function resolvePlayerControllerForIntimidate(entry) {
        if (!entry) {
            return ptr(0);
        }
        if (entry.ps && !entry.ps.isNull() && !isPendingKill(entry.ps)) {
            var fromPs = getControllerFromPlayerState(entry.ps);
            if (!fromPs.isNull() && !isPendingKill(fromPs)) {
                return fromPs;
            }
        }
        if (entry.human && !entry.human.isNull() && !isPendingKill(entry.human)) {
            var ctrl = entry.human.add(OFFSETS.APawn_Controller).readPointer();
            if (!ctrl.isNull() && !isPendingKill(ctrl) && isA(ctrl, getPlayerControllerClass())) {
                return ctrl;
            }
        }
        if (entry.pc && !entry.pc.isNull() && !isPendingKill(entry.pc)) {
            return entry.pc;
        }
        return ptr(0);
    }

    /**
     * 威嚇エントリおよびコントローラから現在の生存・操作中 ADH_HumanCharacter を解決する。
     * @param {Object} entry - 威嚇状態または回収リトライエントリ。
     * @param {NativePointer} pcPtr - 解決済み APlayerController ポインタ。
     * @returns {NativePointer} ADH_HumanCharacter ポインタ（未解決時は NULL）。
     */
    function resolveLiveHumanForIntimidate(entry, pcPtr) {
        if (entry && entry.ps && !entry.ps.isNull() && !isPendingKill(entry.ps)) {
            var fromPs = getHumanFromPlayerState(entry.ps);
            if (!fromPs.isNull() && !isPendingKill(fromPs)) {
                return fromPs;
            }
        }
        if (pcPtr && !pcPtr.isNull() && !isPendingKill(pcPtr)) {
            var ctrlHuman = pcPtr.add(OFFSETS.ADH_PlayerController_ControlledHuman).readPointer();
            if (!ctrlHuman.isNull() && !isPendingKill(ctrlHuman) && isA(ctrlHuman, getHumanClass())) {
                return ctrlHuman;
            }
            var pawn = pcPtr.add(OFFSETS.ADH_PlayerController_Pawn).readPointer();
            if (!pawn.isNull() && !isPendingKill(pawn) && isA(pawn, getHumanClass())) {
                return pawn;
            }
        }
        if (entry && entry.human && !entry.human.isNull() && !isPendingKill(entry.human)) {
            return entry.human;
        }
        return ptr(0);
    }

    /**
     * COND_OwnerOnly 複製フィールド（SanityBoostRemaining）へクライアント丸腰監視信号を書き込む。
     * @param {NativePointer} humanPtr - 対象 ADH_HumanCharacter ポインタ。
     * @param {boolean} active - 威嚇有効時は true（-1.0f）、解除時は false（0.0f）。
     */
    function setIntimidateRepSignal(humanPtr, active) {
        if (!humanPtr || humanPtr.isNull() || isPendingKill(humanPtr)) {
            return;
        }
        try {
            humanPtr.add(OFFSETS.ADH_HumanCharacter_SanityBoostRemaining).writeFloat(
                active ? CONFIG.intimidateRepSignalValue : 0.0
            );
        } catch (eSig) {}
    }

    /**
     * 対象 PlayerController へ暗視野カメラフェード RPC（ClientSetCameraFade）を送信する。
     * @param {NativePointer} pcPtr - 送信先 APlayerController ポインタ。
     * @param {boolean} enableFading - フェード有効化フラグ。
     * @param {number} fromAlpha - 開始アルファ値（-1.0 で現在値から遷移）。
     * @param {number} toAlpha - 目標アルファ値。
     * @param {number} fadeTimeSec - 遷移秒数。
     * @param {boolean} holdWhenFinished - 完了後にフェードを保持する場合は true。
     */
    function applyIntimidateCameraFade(pcPtr, enableFading, fromAlpha, toAlpha, fadeTimeSec, holdWhenFinished) {
        if (!pcPtr || pcPtr.isNull() || isPendingKill(pcPtr)) {
            return;
        }
        try {
            APlayerController_ClientSetCameraFade(
                pcPtr,
                enableFading ? 1 : 0,
                CONFIG.intimidateCameraFadeColorBGRA,
                packFVector2D(fromAlpha, toAlpha),
                fadeTimeSec,
                0, // 音声フェードなし（bFadeAudio = false）
                holdWhenFinished ? 1 : 0
            );
        } catch (e) {}
    }

    /**
     * 生存中の被弾者について、威嚇解除時に収納されていた選択中アイテムを再展開する。
     * @param {NativePointer} liveHuman - 対象 ADH_HumanCharacter ポインタ。
     * @param {NativePointer} fallbackInvMgr - フォールバック用 UDH_InventoryManager ポインタ。
     */
    function tryUnholsterLiveHuman(liveHuman, fallbackInvMgr) {
        if (!origHolsterInventory || !liveHuman || liveHuman.isNull() || !isHumanAlive(liveHuman)) {
            return;
        }
        try {
            var invMgr = liveHuman.add(OFFSETS.ADH_HumanCharacter_InventoryComponent).readPointer();
            if (invMgr.isNull() || isPendingKill(invMgr)) {
                invMgr = fallbackInvMgr || ptr(0);
            }
            if (!invMgr || invMgr.isNull() || isPendingKill(invMgr)) {
                return;
            }
            var selectedInv = invMgr.add(OFFSETS.UDH_InventoryManager_SelectedInventory).readPointer();
            var viewClass = invMgr.add(OFFSETS.UDH_InventoryManager_SelectedViewClass).readPointer();
            if (!selectedInv.isNull() && !isPendingKill(selectedInv) && viewClass.isNull()) {
                origHolsterInventory(invMgr, 0);
            }
        } catch (eUnholster) {}
    }

    /**
     * 対象プレイヤーに紐づく保留中の威嚇終了回収リトライをキャンセルする。
     * @param {NativePointer} psPtr - ADH_PlayerState ポインタ。
     * @param {NativePointer} pcPtr - APlayerController ポインタ。
     * @param {NativePointer} humanPtr - ADH_HumanCharacter ポインタ。
     */
    function cancelIntimidateCleanupRetry(psPtr, pcPtr, humanPtr) {
        if (pendingIntimidateCleanups.size === 0) {
            return;
        }
        var toDelete = [];
        pendingIntimidateCleanups.forEach(function (r, rk) {
            if (!r) {
                toDelete.push(rk);
                return;
            }
            var matchPs = psPtr && !psPtr.isNull() && r.ps && !r.ps.isNull() && r.ps.equals(psPtr);
            var matchPc = pcPtr && !pcPtr.isNull() && r.pc && !r.pc.isNull() && r.pc.equals(pcPtr);
            var matchHuman = humanPtr && !humanPtr.isNull() && r.human && !r.human.isNull() && r.human.equals(humanPtr);
            if (matchPs || matchPc || matchHuman) {
                toDelete.push(rk);
            }
        });
        for (var i = 0; i < toDelete.length; i++) {
            pendingIntimidateCleanups.delete(toDelete[i]);
        }
    }

    /**
     * RPC 欠損や死亡遷移時のフェード残留を防ぐため、有界回数の冪等ハードクリアを予約する。
     * @param {string} hKey - キャラクターポインタキー。
     * @param {Object} entry - 解除した威嚇エントリ。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     */
    function enqueueIntimidateCleanupRetry(hKey, entry, nowTimeSec) {
        if (!entry || !Number.isFinite(nowTimeSec)) {
            return;
        }
        var hasPs = entry.ps && !entry.ps.isNull() && !isPendingKill(entry.ps);
        var hasPc = entry.pc && !entry.pc.isNull() && !isPendingKill(entry.pc);
        var hasHuman = entry.human && !entry.human.isNull() && !isPendingKill(entry.human);
        if (!hasPs && !hasPc && !hasHuman) {
            return;
        }
        // 既存リトライを重複排除してから再登録（PlayerState キー優先で死亡・リスポーンを跨いで追跡）
        cancelIntimidateCleanupRetry(entry.ps, entry.pc, entry.human);
        var retryKey = hasPs ? ('ps:' + entry.ps.toString()) : (hasPc ? ('pc:' + entry.pc.toString()) : ('h:' + hKey));
        pendingIntimidateCleanups.set(retryKey, {
            ps: hasPs ? entry.ps : ptr(0),
            pc: hasPc ? entry.pc : ptr(0),
            human: hasHuman ? entry.human : ptr(0),
            createdAt: nowTimeSec,
            expiresAt: nowTimeSec + CONFIG.intimidateCleanupRetryMaxWindowSec,
            nextRetryAt: nowTimeSec + CONFIG.intimidateCleanupRetryDelaysSec[0],
            completedValidRetries: 0
        });
    }

    /**
     * 威嚇エントリを解除し、丸腰信号クリア・フェードアウト・再展開・必要時の回収リトライ予約を行う。
     * @param {string} hKey - intimidatedHumans のキー。
     * @param {Object} entry - 解除対象の威嚇エントリ。
     * @param {boolean} skipUnholster - 死亡・ワールド切替時などで再展開を省略する場合は true。
     * @param {boolean} enqueueRetries - 有界リトライを予約する場合は true。
     */
    function clearIntimidateEntry(hKey, entry, skipUnholster, enqueueRetries) {
        intimidatedHumans.delete(hKey);
        if (!entry) {
            return;
        }
        // クライアント側毎フレーム監視アクターへ威嚇解除を即時通知
        setIntimidateRepSignal(entry.human, false);
        var pc = resolvePlayerControllerForIntimidate(entry);
        var liveHuman = resolveLiveHumanForIntimidate(entry, pc);
        if (!liveHuman.isNull() && (!entry.human || entry.human.isNull() || !liveHuman.equals(entry.human))) {
            setIntimidateRepSignal(liveHuman, false);
        }
        if (!pc.isNull()) {
            // 試行 #0: 0.74 -> 0.0 の滑らかなフェードアウト（0.35 秒, 保持なし）
            applyIntimidateCameraFade(pc, true, -1.0, 0.0, CONFIG.intimidateCameraFadeOutTimeSec, false);
        }
        if (!skipUnholster) {
            tryUnholsterLiveHuman(liveHuman, entry.invMgr);
        }
        if (enqueueRetries) {
            var wt = getWorldAndTime();
            if (!wt.world.isNull() && wt.world.toString() === trackedWorldKey) {
                enqueueIntimidateCleanupRetry(hKey, entry, wt.timeSeconds);
            }
        }
    }

    /**
     * 威嚇スペルの OnExpired 到達時に対象スペル紐付けを解除し、他威嚇が残っていなければ即解除する。
     * @param {NativePointer} spellPtr - 期限切れとなった TS_Intimidate インスタンスポインタ。
     */
    function handleIntimidateOnExpired(spellPtr) {
        if (!spellPtr || spellPtr.isNull() || intimidatedHumans.size === 0) {
            return;
        }
        var spellKey = spellPtr.toString();
        var wt = getWorldAndTime();
        var nowSec = wt.world.isNull() ? Infinity : wt.timeSeconds;
        var entries = Array.from(intimidatedHumans.entries());
        for (var i = 0; i < entries.length; i++) {
            var ik = entries[i][0];
            var entry = entries[i][1];
            if (!entry) {
                intimidatedHumans.delete(ik);
                continue;
            }
            if (!entry.spellKeys || !entry.spellKeys.has(spellKey)) {
                continue;
            }
            entry.spellKeys.delete(spellKey);
            // 複数傀儡の重複威嚇時は、他の有効スペルが残っている間は解除しない
            var maxRemaining = 0.0;
            var expiredSpellKeys = [];
            entry.spellKeys.forEach(function (expT, sk) {
                if (Number.isFinite(expT) && expT > nowSec && expT > maxRemaining) {
                    maxRemaining = expT;
                } else {
                    expiredSpellKeys.push(sk);
                }
            });
            for (var j = 0; j < expiredSpellKeys.length; j++) {
                entry.spellKeys.delete(expiredSpellKeys[j]);
            }
            if (maxRemaining <= 0.0) {
                var alive = isHumanAlive(entry.human);
                clearIntimidateEntry(ik, entry, !alive, true);
            } else {
                entry.expireTime = maxRemaining;
            }
        }
    }

    /**
     * 威嚇終了後の冪等ハードクリア予約キューを処理し、暗視野や丸腰状態の残留を防止する。
     * @param {number} nowTimeSec - 現在の UWorld::TimeSeconds。
     */
    function tickPendingIntimidateCleanups(nowTimeSec) {
        if (pendingIntimidateCleanups.size === 0) {
            return;
        }
        // 現在アクティブな威嚇対象を O(I) で Set 索引化し、後続ループでの重複判定を O(1) 化する
        var activePsKeys = new Set();
        var activePcKeys = new Set();
        var activeHumanKeys = new Set();
        intimidatedHumans.forEach(function (e) {
            if (!e) {
                return;
            }
            if (e.ps && !e.ps.isNull()) {
                activePsKeys.add(e.ps.toString());
            }
            if (e.pc && !e.pc.isNull()) {
                activePcKeys.add(e.pc.toString());
            }
            if (e.human && !e.human.isNull()) {
                activeHumanKeys.add(e.human.toString());
            }
        });

        var delays = CONFIG.intimidateCleanupRetryDelaysSec;
        var retries = Array.from(pendingIntimidateCleanups.entries());
        for (var i = 0; i < retries.length; i++) {
            var rk = retries[i][0];
            var r = retries[i][1];
            if (!r) {
                pendingIntimidateCleanups.delete(rk);
                continue;
            }
            if (nowTimeSec < r.nextRetryAt) {
                continue;
            }
            var psValid = r.ps && !r.ps.isNull() && !isPendingKill(r.ps);
            var pcStoredValid = r.pc && !r.pc.isNull() && !isPendingKill(r.pc);
            var humanValid = r.human && !r.human.isNull() && !isPendingKill(r.human);
            if (!psValid && !pcStoredValid && !humanValid) {
                pendingIntimidateCleanups.delete(rk);
                continue;
            }
            // 新規威嚇が再発動されている場合は即座にリトライを破棄し、新しい威嚇を上書きしない
            var livePc = resolvePlayerControllerForIntimidate(r);
            var liveHuman = resolveLiveHumanForIntimidate(r, livePc);
            var stillIntimidated =
                (psValid && activePsKeys.has(r.ps.toString())) ||
                (!livePc.isNull() && activePcKeys.has(livePc.toString())) ||
                (!liveHuman.isNull() && activeHumanKeys.has(liveHuman.toString()));
            if (stillIntimidated) {
                pendingIntimidateCleanups.delete(rk);
                continue;
            }
            if (!livePc.isNull() && !isPendingKill(livePc)) {
                r.pc = livePc;
                if (!psValid) {
                    var refreshedPs = livePc.add(OFFSETS.ADH_PlayerController_PlayerState).readPointer();
                    if (!refreshedPs.isNull() && !isPendingKill(refreshedPs) && isA(refreshedPs, getPlayerStateClass())) {
                        r.ps = refreshedPs;
                    }
                }
                // 冪等ハードクリア（enable=0）: 解除済みなら無害、ロスト時は暗視野を確実に強制解除
                applyIntimidateCameraFade(livePc, false, 0.0, 0.0, 0.0, false);
                setIntimidateRepSignal(liveHuman, false);
                if (!liveHuman.isNull() && isHumanAlive(liveHuman)) {
                    tryUnholsterLiveHuman(liveHuman, ptr(0));
                }
                r.completedValidRetries++;
                if (r.completedValidRetries >= delays.length || nowTimeSec >= r.expiresAt) {
                    pendingIntimidateCleanups.delete(rk);
                } else {
                    var scheduledAt = r.createdAt + delays[r.completedValidRetries];
                    r.nextRetryAt = Math.max(nowTimeSec + CONFIG.intimidateCleanupNullPcPollSec, scheduledAt);
                }
            } else if (nowTimeSec >= r.expiresAt) {
                // 切断・リスポーン遷移などで PC が一時的に NULL の場合は上限ウィンドウまで継続監視
                pendingIntimidateCleanups.delete(rk);
            } else {
                r.nextRetryAt = nowTimeSec + CONFIG.intimidateCleanupNullPcPollSec;
            }
        }
    }

    /**
     * ワールド切替を検知した場合に全スペルのランタイム状態とキャッシュを安全に初期化する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     */
    function resetRuntimeStateIfWorldChanged(worldPtr) {
        var key = worldPtr && !worldPtr.isNull() ? worldPtr.toString() : '';
        if (key !== trackedWorldKey) {
            trackedWorldKey = key;
            var oldIntEntries = Array.from(intimidatedHumans.entries());
            for (var oi = 0; oi < oldIntEntries.length; oi++) {
                clearIntimidateEntry(oldIntEntries[oi][0], oldIntEntries[oi][1], true, false);
            }
            trackedBombMice.forEach(function (oldMouse) {
                if (oldMouse && oldMouse.climbPhase !== 0) {
                    exitBombMouseWallClimb(oldMouse, oldMouse.controller, 0.0);
                }
            });
            intimidatedHumans.clear();
            pendingIntimidateCleanups.clear();
            activeTeleportTargets.clear();
            teleportSpiritWalkMap.clear();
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
     * 指定した人間キャラクターが現在威嚇効果中か判定し、期限切れ・死亡時は即時解除する。
     * @param {NativePointer} humanPtr - 判定対象 ADH_HumanCharacter ポインタ。
     * @returns {boolean} 威嚇効果中であれば true。
     */
    function isHumanIntimidated(humanPtr) {
        if (!humanPtr || humanPtr.isNull()) {
            return false;
        }
        var key = humanPtr.toString();
        var entry = intimidatedHumans.get(key);
        if (!entry) {
            return false;
        }
        var wt = getWorldAndTime();
        if (wt.world.isNull() || wt.world.toString() !== trackedWorldKey) {
            clearIntimidateEntry(key, entry, true, false);
            return false;
        }
        var alive = isHumanAlive(entry.human);
        if (wt.timeSeconds >= entry.expireTime || !alive) {
            clearIntimidateEntry(key, entry, !alive, true);
            return false;
        }
        return true;
    }

    /**
     * UDH_InventoryManager の所有者 ADH_HumanCharacter を取得する。
     * @param {NativePointer} invMgrPtr - UDH_InventoryManager ポインタ。
     * @returns {NativePointer} 所有者 ADH_HumanCharacter ポインタ（無効時は NULL）。
     */
    function getInvHumanOwner(invMgrPtr) {
        if (!invMgrPtr || invMgrPtr.isNull() || isPendingKill(invMgrPtr)) {
            return ptr(0);
        }
        return invMgrPtr.add(OFFSETS.UDH_InventoryManager_HumanOwner).readPointer();
    }

    /**
     * ADH_Inventory の所有者 ADH_HumanCharacter を取得する。
     * @param {NativePointer} invPtr - ADH_Inventory ポインタ。
     * @returns {NativePointer} 所有者 ADH_HumanCharacter ポインタ（無効時は NULL）。
     */
    function getInventoryHumanOwner(invPtr) {
        if (!invPtr || invPtr.isNull() || isPendingKill(invPtr)) {
            return ptr(0);
        }
        return invPtr.add(OFFSETS.ADH_Inventory_HumanOwner).readPointer();
    }

    /**
     * 指定インベントリアイテムが素手（CCT_FISTS）か判定する。
     * @param {NativePointer} invPtr - ADH_Inventory ポインタ。
     * @returns {boolean} 素手であれば true。
     */
    function isFistsInventory(invPtr) {
        if (!invPtr || invPtr.isNull() || isPendingKill(invPtr)) {
            return false;
        }
        try {
            return invPtr.add(OFFSETS.ADH_Inventory_InventoryType).readU8() === INVENTORY_TYPE_FISTS;
        } catch (e) {
            return false;
        }
    }

    /**
     * FInventorySelection が指す対象インベントリが素手か判定する。
     * @param {NativePointer} invMgrPtr - UDH_InventoryManager ポインタ。
     * @param {NativePointer} invSelectionPtr - FInventorySelection ポインタ。
     * @returns {boolean} 素手選択であれば true。
     */
    function isFistsInventorySelection(invMgrPtr, invSelectionPtr) {
        if (!invMgrPtr || invMgrPtr.isNull() || !invSelectionPtr || invSelectionPtr.isNull()) {
            return false;
        }
        try {
            var resolved = FInventorySelection_GetInventory(invSelectionPtr, invMgrPtr);
            return isFistsInventory(resolved);
        } catch (e) {
            return false;
        }
    }

    /**
     * 装備中アイテムが表示中であれば即座に収刀（Holster）を実行する。
     * @param {NativePointer} invMgrPtr - UDH_InventoryManager ポインタ。
     */
    function forceHolsterNow(invMgrPtr) {
        if (!invMgrPtr || invMgrPtr.isNull() || isPendingKill(invMgrPtr) || !origHolsterInventory) {
            return;
        }
        var selectedInv = invMgrPtr.add(OFFSETS.UDH_InventoryManager_SelectedInventory).readPointer();
        if (selectedInv.isNull()) {
            return;
        }
        var viewClass = invMgrPtr.add(OFFSETS.UDH_InventoryManager_SelectedViewClass).readPointer();
        if (!viewClass.isNull()) {
            origHolsterInventory(invMgrPtr, 1);
        }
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
     * 直立姿勢（Pitch=0, Roll=0）を維持したまま水平方向ベクトルへ Yaw のみ回転させる。
     * @param {NativePointer} actorPtr - 対象 AActor ポインタ。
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
     * GameState から軍艦（ADH_Warship）の最新ワールド変換をキャッシュする。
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
            if (!Number.isFinite(tx) || !Number.isFinite(ty) || !Number.isFinite(tz) ||
                !Number.isFinite(qw) || Math.abs(sx) < 0.01 || Math.abs(sy) < 0.01 || Math.abs(sz) < 0.01) {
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
            var nm = readObjectName(objPtr);
            if (nm && nm.toLowerCase().indexOf('gangway') !== -1) {
                result = true;
            } else if (isComp) {
                var clsName = readObjectClassName(objPtr);
                if (clsName && clsName.indexOf('StaticMeshComponent') !== -1) {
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
     * 追跡ターゲットが現在軍艦上にいるか判定する。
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
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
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
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return false;
        }
        if (!isHumanAlive(actorPtr)) {
            return false;
        }
        var ps = resolvePlayerStateFromActor(actorPtr);
        if (!ps.isNull() && !isPendingKill(ps)) {
            if (ps.add(OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
                return false;
            }
            if (ps.add(OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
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
            var loc = getActorLocation(humanPtr);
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
        var allPS = getAllPlayerStates();
        for (var p = 0; p < allPS.length; p++) {
            var ps = allPS[p];
            if (ps.add(OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
                continue;
            }
            if (ps.add(OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                continue;
            }
            pushCandidate(getHumanFromPlayerState(ps));
        }

        // 2) アクティブ呪文の CurrentCastingTarget（コンソール召喚した海兵等も追尾・起爆対象に含める）
        activeBombMiceSpells.forEach(function (sEntry) {
            if (!sEntry || !sEntry.spell || sEntry.spell.isNull() || isPendingKill(sEntry.spell)) {
                return;
            }
            pushCandidate(sEntry.spell.add(OFFSETS.UDH_TotemSpell_Summoning_CurrentCastingTarget).readPointer());
        });

        // 3) 追跡中ネズミが保持する優先・現在ターゲット（AAIController 構造体サイズ超過読み出し回避）
        trackedBombMice.forEach(function (mEntry) {
            if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || isPendingKill(mEntry.rat)) {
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

        var curKey = (mEntry.currentTarget && !mEntry.currentTarget.isNull() && !isPendingKill(mEntry.currentTarget))
            ? mEntry.currentTarget.toString() : '';
        var best = null;
        var bestDist = Infinity;
        var curEntry = null;
        var curDist = Infinity;

        for (var j = 0; j < targetPool.length; j++) {
            var cand = targetPool[j];
            var d = distance3D(ratLoc, cand.loc);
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
                if (!ctrl || ctrl.isNull() || isPendingKill(ctrl)) {
                    continue;
                }
                if (readObjectClassName(ctrl) !== 'AIController') {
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
        if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || isPendingKill(mEntry.rat)) {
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
            if (moveComp.isNull() || isPendingKill(moveComp)) {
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
        if (ratLoc && distance3D(ratLoc, targetEntry.loc) <= CONFIG.bombMiceDirectFallbackMaxDistUU &&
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
        if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || isPendingKill(mEntry.rat)) {
            return false;
        }
        if (isBombMouseShipClimbBlocked(worldPtr, mEntry, targetPtr, ratLoc, targetLoc)) {
            return false;
        }
        var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        if (moveComp.isNull() || isPendingKill(moveComp)) {
            return false;
        }
        var mcKey = moveComp.toString();
        if (mcKey !== mEntry.moveCompKey) {
            cleanupBombMouseMoveComp(mEntry);
            mEntry.moveCompKey = mcKey;
            trackedBombMouseMoveComps.set(mcKey, mEntry);
        }
        try {
            if (ctrl && !ctrl.isNull() && !isPendingKill(ctrl)) {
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
            if (mEntry.rat && !mEntry.rat.isNull() && !isPendingKill(mEntry.rat)) {
                var moveComp = mEntry.rat.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
                if (!moveComp.isNull() && !isPendingKill(moveComp)) {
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
                var curLoc = getActorLocation(mEntry.rat);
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
        if (moveComp.isNull() || isPendingKill(moveComp) || !ratLoc || !targetLoc) {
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
        var dist3D = distance3D(ratLoc, targetLoc);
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
                        var flActor = resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitActor));
                        var flComp = resolveWeakObject(floorResultBuf.add(OFFSETS.FFindFloorResult_HitComponent));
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
                        if (mEntry.climbNoZCount >= 4) {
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
        if (!mEntry || !mEntry.rat || mEntry.rat.isNull() || isPendingKill(mEntry.rat)) {
            return;
        }
        var ctrl = mEntry.rat.add(OFFSETS.APawn_Controller).readPointer();
        if (ctrl.isNull() || isPendingKill(ctrl)) {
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
        if (mEntry.startedOnShip && !mcCur.isNull() && !isPendingKill(mcCur) &&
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

        var distToTarget = ratLoc ? distance3D(ratLoc, chosen.loc) : 9999.0;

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
            var canClimbNow = (distToTarget > CONFIG.bombMiceWallClimbExemptDistUU && nowTimeSec >= (mEntry.climbCooldownUntil || 0.0));

            if (prevLoc) {
                var movedDist = distance3D(ratLoc, prevLoc);
                var closedDist = (typeof prevDist === 'number') ? (prevDist - distToTarget) : movedDist;
                var zGainWin = ratLoc.z - prevLoc.z;

                // 条件 A: ターゲットが高所（dz >= 95 UU）で崖下停滞・部分経路停止 -> 垂直登攀へ即移行（船体は遮断）
                var elevatedStalled = (dz >= CONFIG.bombMiceElevatedDzUU && distXY <= CONFIG.bombMiceElevatedMaxXyUU &&
                    ((closedDist < CONFIG.bombMiceMinCloseProgressUU && zGainWin < CONFIG.bombMiceMinZProgressUU) ||
                     (distXY <= CONFIG.bombMiceCloseWallXyUU && (moveStatus !== 3 || partialPath))));
                if (canClimbNow && elevatedStalled) {
                    if (enterBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec)) {
                        tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec);
                        return;
                    }
                }

                // 条件 B: 壁・岩に引っかかり実移動 < 70 UU（船体・舷梯は跳躍・登攀ともに遮断）
                if (movedDist >= CONFIG.bombMiceStuckMinProgressUU) {
                    mEntry.stuckCount = 0;
                } else {
                    mEntry.stuckCount++;
                    if (canClimbNow && (dz >= CONFIG.bombMiceElevatedDzUU || mEntry.stuckCount >= 2 ||
                        !triggerBombMouseVault(worldPtr, mEntry, chosen.human, ratLoc, chosen.loc, nowTimeSec))) {
                        if (enterBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec)) {
                            tickBombMouseWallClimb(worldPtr, mEntry, ctrl, chosen.human, ratLoc, chosen.loc, nowTimeSec);
                            return;
                        }
                    } else if (mEntry.stuckCount >= 3) {
                        // 登攀クールダウン中の連続スタック時は周辺 NavMesh へ一時迂回（自爆しない）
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
                            if (detourLoc && distance3D(ratLoc, detourLoc) >= 120.0) {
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
                distance3D(chosen.loc, mEntry.lastTargetLoc) >= CONFIG.bombMiceTargetMoveRepathUU) {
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
        var ratCdo = ratCls.add(OFFSETS.UClass_ClassDefaultObject).readPointer();
        if (ratCdo.isNull() || isPendingKill(ratCdo)) {
            return;
        }
        var ctrlCls = ratCdo.add(OFFSETS.APawn_AIControllerClass).readPointer();
        var ctrlName = (!ctrlCls.isNull() && !isPendingKill(ctrlCls)) ? readObjectName(ctrlCls) : '';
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
            if (isPendingKill(wildRatCdoDefaults.cdo)) {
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
        var internalIndex = ratPtr.add(OFFSETS.UObject_InternalIndex).readS32();
        var nameRaw = ratPtr.add(OFFSETS.UObject_NamePrivate).readU64();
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
        if (!ratPtr || ratPtr.isNull() || isPendingKill(ratPtr)) {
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
            var curIdx = ratPtr.add(OFFSETS.UObject_InternalIndex).readS32();
            var curNameRaw = ratPtr.add(OFFSETS.UObject_NamePrivate).readU64();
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
        if (!ratPtr || ratPtr.isNull() || isPendingKill(ratPtr)) {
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
        if (!moveComp.isNull() && !isPendingKill(moveComp)) {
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
        if (!ratPtr || ratPtr.isNull() || isPendingKill(ratPtr)) {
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
        var ctrl = ratPtr.add(OFFSETS.APawn_Controller).readPointer();
        var ctrlName = (!ctrl.isNull() && !isPendingKill(ctrl)) ? readObjectClassName(ctrl) : 'null';
        var teamId = ratPtr.add(OFFSETS.ADH_Character_TeamID).readU8();
        if (ctrlName === 'BP_PreyController_C' || (teamId !== 3 && ctrlName !== 'AIController')) {
            log('[TS_BombMice] 野生ネズミ誤登録防止スキップ rat=' + ratPtr + ' ctrl=' + ctrlName + ' team=' + teamId);
            return false;
        }

        configureSpawnedBombMouse(ratPtr);
        var wtCur = getWorldAndTime();
        if (!shipCache.valid && !currentGameState.isNull()) {
            updateWarshipCache(currentGameState);
        }
        var mcPtr = ratPtr.add(OFFSETS.ACharacter_CharacterMovement).readPointer();
        var mcKey = (!mcPtr.isNull() && !isPendingKill(mcPtr)) ? mcPtr.toString() : '';
        var initLoc = getActorLocation(ratPtr);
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
        log('[TS_BombMice] 個体登録完了 id=' + ident.identityKey + ' ctrl=' + ctrlName +
            ' tier=' + entry.lastMoveTier +
            ' target=' + (entry.currentTarget.isNull() ? 'none' : entry.currentTarget));
        return true;
    }

    /**
     * 爆弾ネズミ 1 個体の起爆演出・爆発ダメージ（CDO 無改変の遅延スポーン）およびアクタ破棄を実行する。
     * @param {Object} entry - 起爆対象の爆弾ネズミ追跡エントリ。
     */
    function executeBombMouseDetonation(entry) {
        if (!entry || !entry.rat || entry.rat.isNull() || isPendingKill(entry.rat)) {
            return;
        }
        var wt = getWorldAndTime();
        if (wt.world.isNull()) {
            return;
        }
        var loc = getActorLocation(entry.rat);
        var expCls = getBpExplosionClass();
        var dtCls = getDtCannibalBiteClass();

        if (loc && !expCls.isNull()) {
            // ゼロ CDO 改変（遅延スポーン）:
            // BeginDeferredActorSpawnFromClass -> 個体インスタンスのみへ Damage=7.0 等を設定 -> FinishSpawningActor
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

                var instigator = (entry.instigatorHuman && !entry.instigatorHuman.isNull() && !isPendingKill(entry.instigatorHuman))
                    ? entry.instigatorHuman : ptr(0);
                var worldCtx = !instigator.isNull() ? instigator : wt.world;

                var expActor = UGameplayStatics_BeginDeferredActorSpawnFromClass(
                    worldCtx,
                    expCls,
                    xform,
                    1, // 衝突無視で強制スポーン（ESpawnActorCollisionHandlingMethod::AlwaysSpawn）
                    ptr(0)
                );
                if (expActor && !expActor.isNull() && !isPendingKill(expActor)) {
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
                    log('[TS_BombMice] 爆弾ネズミ単独起爆 id=' + entry.identityKey +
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
        if ((!ctrlToClean || ctrlToClean.isNull()) && !isPendingKill(entry.rat)) {
            ctrlToClean = entry.rat.add(OFFSETS.APawn_Controller).readPointer();
        }
        if (ctrlToClean && !ctrlToClean.isNull() && !isPendingKill(ctrlToClean) &&
            readObjectClassName(ctrlToClean) === 'AIController') {
            try { AAIController_StopMovement(ctrlToClean); } catch (eStop) {}
        }

        if (!isPendingKill(entry.rat)) {
            UWorld_DestroyActor(wt.world, entry.rat, 0, 1);
        }
        if (ctrlToClean && !ctrlToClean.isNull() && !isPendingKill(ctrlToClean) &&
            readObjectClassName(ctrlToClean) === 'AIController') {
            try { UWorld_DestroyActor(wt.world, ctrlToClean, 0, 1); } catch (eCtrl) {}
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

        executeBombMouseDetonation(entry);
        var detIdx = 0;
        while (detIdx < pendingBombMouseDetonations.length) {
            var nextEntry = pendingBombMouseDetonations[detIdx];
            detIdx++;
            if (nextEntry) {
                executeBombMouseDetonation(nextEntry);
            }
        }
        pendingBombMouseDetonations.length = 0;
    }

    /**
     * 毎 Tick の爆弾ネズミ制御を行う（CDO 復元監視・未登録個体の補完登録・追尾・接近 0.4 秒起爆）。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function tickBombMice(wt) {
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
                if (!sEntry || !sEntry.spell || sEntry.spell.isNull() || isPendingKill(sEntry.spell)) {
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
                        if (rat.isNull() || isPendingKill(rat)) {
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
                detonateBombMouse(mEntry);
                continue;
            }
            var rLoc = getActorLocation(mEntry.rat);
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
                if (distance3D(rLoc, explorers[c].loc) <= CONFIG.bombMiceTriggerRadiusUU) {
                    mEntry.fusing = true;
                    mEntry.fuseAt = wt.timeSeconds + CONFIG.bombMiceFuseSec;
                    log('[TS_BombMice] 個体引火開始 id=' + mEntry.identityKey +
                        ' t=' + wt.timeSeconds.toFixed(2) + ' fuseAt=' + mEntry.fuseAt.toFixed(2));
                    break;
                }
            }
        }
    }

    /**
     * 船体爆破（TS_BoomShip）の詠唱可否を判定する（有効な軍艦アクターの存在確認）。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {boolean} 詠唱可能であれば true。
     */
    function handleBoomShipCanCast(spellPtr, inCasterPtr) {
        var ctx = (inCasterPtr && !inCasterPtr.isNull()) ? inCasterPtr : spellPtr;
        if (!ctx || ctx.isNull()) {
            return false;
        }
        var warship = UDH_GameplayStatics_GetWarship(ctx);
        return !warship.isNull() && !isPendingKill(warship);
    }

    /**
     * 船体爆破（TS_BoomShip）の効果を実行し、詠唱段階に応じた破口を軍艦へ生成する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @returns {boolean} 破口生成に成功した場合は true。
     */
    function handleBoomShipDoSpellEffects(spellPtr) {
        var casterPS = resolveCasterPlayerState(spellPtr, ptr(0));
        var casterPawn = getHumanFromPlayerState(casterPS);
        if (casterPawn.isNull()) {
            casterPawn = getCurrentPawnFromPlayerState(casterPS);
        }
        var ctx = !casterPawn.isNull() ? casterPawn : spellPtr;
        var warship = UDH_GameplayStatics_GetWarship(ctx);
        if (warship.isNull() || isPendingKill(warship)) {
            log('[TS_BoomShip] 発動失敗: 軍艦(Warship)が見つかりません');
            return false;
        }
        var shipLoc = getActorLocation(warship);
        if (!shipLoc) {
            return false;
        }
        var castTier = spellPtr.add(OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var tierSpec = CONFIG.boomShipBreachesByTier[castTier] || CONFIG.boomShipBreachesByTier[2];

        var locVec = Memory.alloc(12);
        locVec.writeFloat(shipLoc.x);
        locVec.add(4).writeFloat(shipLoc.y);
        locVec.add(8).writeFloat(shipLoc.z);

        ADH_Warship_SpawnBreaches(warship, casterPawn, tierSpec.count, locVec, tierSpec.radius);
        log('[TS_BoomShip] 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
            ' 破口数=' + tierSpec.count + ' 半径=' + tierSpec.radius);
        return true;
    }

    /**
     * テレポート（TS_Teleport）の詠唱可否を判定する（術者が生存状態であること）。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {boolean} 詠唱可能であれば true。
     */
    function handleTeleportCanCast(spellPtr, inCasterPtr) {
        var casterPS = resolveCasterPlayerState(spellPtr, inCasterPtr);
        if (casterPS.isNull() || isPendingKill(casterPS)) {
            return false;
        }
        return casterPS.add(OFFSETS.ADH_PlayerState_bIsDead).readU8() === 0;
    }

    /**
     * テレポート（TS_Teleport）の詠唱開始処理を行い、対象トーテム登録と霊界入場演出を実行する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 指定された ADH_ThrallTotem ポインタ。
     * @returns {boolean} 詠唱開始に成功した場合は true。
     */
    function handleTeleportDoSpellEffects(spellPtr, targetPtr) {
        var wt = getWorldAndTime();
        if (wt.world.isNull()) {
            return false;
        }
        resetRuntimeStateIfWorldChanged(wt.world);

        if (!targetPtr || targetPtr.isNull() || isPendingKill(targetPtr)) {
            return false;
        }
        if (!isA(targetPtr, getThrallTotemClass())) {
            return false;
        }

        var casterPS = resolveCasterPlayerState(spellPtr, ptr(0));
        if (casterPS.isNull() || isPendingKill(casterPS)) {
            return false;
        }
        var castTier = spellPtr.add(OFFSETS.UDH_TotemSpell_CastTier).readU8();

        activeTeleportTargets.set(spellPtr.toString(), {
            totem: targetPtr,
            casterPS: casterPS,
            castTier: castTier
        });

        // 発動直後の霊界入場エフェクト再生（既に霊界歩行中なら維持）
        var human = getHumanFromPlayerState(casterPS);
        if (isHumanAlive(human) && human.add(OFFSETS.ADH_HumanCharacter_bSpiritWalking).readU8() === 0) {
            clearSpiritWalkTimer(human);
            ADH_HumanCharacter_SetIsSpiritWalking(human, 1, CONFIG.teleportSpiritWalkFallbackSec);
            teleportSpiritWalkMap.set(human.toString(), {
                human: human,
                exitAt: wt.timeSeconds + CONFIG.teleportSpiritWalkFallbackSec
            });
        }

        log('[TS_Teleport] 詠唱開始 段階' + (castTier >= 2 ? (castTier - 1) : 0) + ' target=' + targetPtr);
        return true;
    }

    /**
     * テレポート（TS_Teleport）の詠唱完了時処理（牢獄脱出・ニトロ破壊・転移・段階別体力倍率・霊界解除予約）を行う。
     * @param {NativePointer} spellPtr - 完了した TS_Teleport インスタンスポインタ。
     */
    function handleTeleportOnExpired(spellPtr) {
        var sKey = spellPtr.toString();
        var tp = activeTeleportTargets.get(sKey);
        activeTeleportTargets.delete(sKey);
        if (!tp) {
            return;
        }

        var wt = getWorldAndTime();
        var casterPS = tp.casterPS;
        if (!casterPS || casterPS.isNull() || isPendingKill(casterPS)) {
            return;
        }

        // 投獄中（ADH_PrisonerPawn）の場合は牢獄から解放してから移動
        var curPawn = getCurrentPawnFromPlayerState(casterPS);
        if (!curPawn.isNull() && !isPendingKill(curPawn) && isA(curPawn, getPrisonerPawnClass())) {
            var brig = ADH_PrisonerPawn_GetBrig(curPawn);
            if (!brig.isNull() && !isPendingKill(brig)) {
                ADH_BrigCell_FreePrisoner(brig, casterPS);
            }
        }

        var human = getHumanFromPlayerState(casterPS);
        if (!isHumanAlive(human)) {
            return;
        }

        // トーテムが移動前に破壊されていた場合は霊界解除のみ行う
        if (!tp.totem || tp.totem.isNull() || isPendingKill(tp.totem)) {
            var deadEntry = teleportSpiritWalkMap.get(human.toString());
            if (deadEntry && !wt.world.isNull()) {
                deadEntry.exitAt = wt.timeSeconds + CONFIG.teleportSpiritWalkExitDelaySec;
            }
            return;
        }

        // ニトログリセリン所持時の破壊／耐久 0 処理
        var selectedInv = ADH_HumanCharacter_GetSelectedInventory(human);
        if (!selectedInv.isNull() && !isPendingKill(selectedInv) && isA(selectedInv, getNitroInventoryClass())) {
            if (tp.castTier === 2) {
                ADH_Inventory_DecreaseItemStack(selectedInv, 1, 0, 1);
            } else {
                ADH_Inventory_SetDurability(selectedInv, 0.0);
            }
        }

        var totemLoc = getActorLocation(tp.totem);
        if (totemLoc) {
            var destLoc = Memory.alloc(12);
            destLoc.writeFloat(totemLoc.x);
            destLoc.add(4).writeFloat(totemLoc.y);
            destLoc.add(8).writeFloat(totemLoc.z + 100.0);

            var destRot = Memory.alloc(12);
            destRot.writeFloat(0.0);
            destRot.add(4).writeFloat(0.0);
            destRot.add(8).writeFloat(0.0);

            AActor_K2_TeleportTo(human, destLoc, destRot);

            // 段階 1（TST_ONE）のみトーテムを破壊
            if (tp.castTier === 2) {
                ADH_DestructibleActor_BreakApart(tp.totem, 0);
            }

            // 段階別体力倍率（段階 1=0.8, 段階 2=0.9, 段階 3=1.0）
            var hpFactor = CONFIG.teleportHealthFactorByTier[tp.castTier];
            if (typeof hpFactor === 'number' && hpFactor > 0.0 && hpFactor < 1.0) {
                var curHp = human.add(OFFSETS.ADH_Character_CurrentHealth).readFloat();
                if (Number.isFinite(curHp) && curHp > 0.0) {
                    ADH_Character_SetCurrentHealth(human, curHp * hpFactor);
                }
            }
            log('[TS_Teleport] 転移完了 段階' + (tp.castTier >= 2 ? (tp.castTier - 1) : 0) +
                ' dest=(' + totemLoc.x.toFixed(0) + ',' + totemLoc.y.toFixed(0) + ',' + (totemLoc.z + 100).toFixed(0) + ')');
        }

        var entry = teleportSpiritWalkMap.get(human.toString());
        if (entry && !wt.world.isNull()) {
            entry.exitAt = wt.timeSeconds + CONFIG.teleportSpiritWalkExitDelaySec;
        }
    }

    /**
     * 威嚇（TS_Intimidate）の効果を実行し、範囲内の非傀儡船員へ丸腰化・暗視野フェード・スタミナ消費を適用する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 対象アクターポインタ（STS_CASTER のため補助基準）。
     * @returns {boolean} 発動に成功した場合は true。
     */
    function handleIntimidateDoSpellEffects(spellPtr, targetPtr) {
        var wt = getWorldAndTime();
        if (wt.world.isNull()) {
            return false;
        }
        resetRuntimeStateIfWorldChanged(wt.world);

        var casterPS = resolveCasterPlayerState(spellPtr, ptr(0));
        var casterHuman = getHumanFromPlayerState(casterPS);
        var castTier = spellPtr.add(OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var duration = CONFIG.intimidateDurationsByTier[castTier] || 5.0;

        // 術者発動型（STS_CASTER）: 術者自身を中心に範囲判定
        var center = getActorLocation(casterHuman);
        if (!center) {
            center = getActorLocation(targetPtr);
        }
        if (!center) {
            log('[TS_Intimidate] 発動失敗: 術者座標を取得できません');
            return false;
        }

        var spellKey = spellPtr.toString();
        var staminaDelaySec = CONFIG.intimidateStaminaRegenDelayByTier[castTier] || 0.0;
        var expireAt = wt.timeSeconds + duration;
        var allPS = getAllPlayerStates();
        var hitCount = 0;

        for (var i = 0; i < allPS.length; i++) {
            var ps = allPS[i];
            if (ps.add(OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
                continue;
            }
            if (ps.add(OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                continue;
            }

            var human = getHumanFromPlayerState(ps);
            if (!isHumanAlive(human)) {
                continue;
            }

            var loc = getActorLocation(human);
            if (!loc || distance3D(center, loc) > CONFIG.intimidateRadiusUU) {
                continue;
            }

            var invMgr = human.add(OFFSETS.ADH_HumanCharacter_InventoryComponent).readPointer();
            var pc = getControllerFromPlayerState(ps);
            if (pc.isNull()) {
                var pawnCtrl = human.add(OFFSETS.APawn_Controller).readPointer();
                if (!pawnCtrl.isNull() && !isPendingKill(pawnCtrl) && isA(pawnCtrl, getPlayerControllerClass())) {
                    pc = pawnCtrl;
                }
            }

            // 前回威嚇の終了リトライが残っている場合は即時キャンセル（新規威嚇の上書き解除を防止）
            cancelIntimidateCleanupRetry(ps, pc, human);

            var hKey = human.toString();
            var prev = intimidatedHumans.get(hKey);
            var nextExpire = prev ? Math.max(prev.expireTime, expireAt) : expireAt;
            var spellKeys = (prev && prev.spellKeys) ? prev.spellKeys : new Map();
            spellKeys.set(spellKey, expireAt);

            var intEntry = {
                human: human,
                ps: ps,
                pc: pc,
                invMgr: invMgr,
                expireTime: nextExpire,
                spellKeys: spellKeys,
                thirdPersonHolstered: false
            };
            intimidatedHumans.set(hKey, intEntry);

            // COND_OwnerOnly 複製フィールド（SanityBoostRemaining = -1.0f）で被弾者クライアントの丸腰監視を起動
            setIntimidateRepSignal(human, true);

            // 発動時の初回収刀・照準解除（攻撃後硬直等で弾かれた場合は Tick で 1 回のみ補完収刀）
            if (!invMgr.isNull() && !isPendingKill(invMgr)) {
                if (origAimInventory) {
                    origAimInventory(invMgr, 0);
                }
                forceHolsterNow(invMgr);
                try {
                    if (invMgr.add(OFFSETS.UDH_InventoryManager_SelectedViewClass).readPointer().isNull()) {
                        intEntry.thirdPersonHolstered = true;
                    }
                } catch (eVc) {}
            }

            // 暗視野カメラフェード（行動阻害なし・現在値から滑らかに 0.74 黒フェード保持）
            if (!pc.isNull()) {
                applyIntimidateCameraFade(pc, true, -1.0, CONFIG.intimidateCameraFadeAlpha, CONFIG.intimidateCameraFadeTimeSec, true);
            }

            // スタミナを 0.0 へリセット ＋ 段階別回復遅延（段階 1: 0 秒 / 段階 2: 3 秒 / 段階 3: 5 秒）
            // ADH_HumanCharacter::Tick は LastStaminaExhaustedTime（+0x102C）が非 0 のとき
            // (UWorld::TimeSeconds - LastStaminaExhaustedTime) <= 5.0 秒の間 ModifyStamina をスキップする
            try {
                var curStam = human.add(OFFSETS.ADH_HumanCharacter_CurrentStamina).readFloat();
                if (Number.isFinite(curStam) && curStam > 0.0) {
                    ADH_HumanCharacter_ModifyStamina(human, -curStam);
                }
                if (staminaDelaySec > 0.0) {
                    var targetStamp = wt.timeSeconds - (CONFIG.intimidateNativeStaminaDelaySec - staminaDelaySec);
                    // 0.0f は Tick 上で「遅延なし」扱いのため微小値へ回避
                    if (Math.abs(targetStamp) < 0.0001) {
                        targetStamp = 0.0001;
                    }
                    var curStamp = human.add(OFFSETS.ADH_HumanCharacter_LastStaminaExhaustedTime).readFloat();
                    var hasLongerActiveDelay = Number.isFinite(curStamp) && curStamp !== 0.0 &&
                        curStamp <= wt.timeSeconds && curStamp >= targetStamp;
                    if (!hasLongerActiveDelay) {
                        human.add(OFFSETS.ADH_HumanCharacter_LastStaminaExhaustedTime).writeFloat(targetStamp);
                    }
                }
            } catch (eStam) {}
            hitCount++;
        }

        // 通知なし（クライアント側効果音のみ再生）
        log('[TS_Intimidate] 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
            ' 持続=' + duration + 's スタミナ遅延=' + staminaDelaySec + 's 半径=' + CONFIG.intimidateRadiusUU + 'UU 命中=' + hitCount + '人');
        return true;
    }

    /**
     * 対象アクターがエネルギー譲渡可能な生存中傀儡プレイヤーか判定する。
     * @param {NativePointer} actorPtr - 判定対象アクターポインタ。
     * @returns {boolean} 生存中の傀儡人間キャラクターかつ有効な SpellManager を持てば true。
     */
    function isLivingThrallHumanTarget(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || isPendingKill(actorPtr)) {
            return false;
        }
        if (!isHumanAlive(actorPtr)) {
            return false;
        }
        var ps = resolvePlayerStateFromActor(actorPtr);
        if (ps.isNull() || isPendingKill(ps)) {
            return false;
        }
        if (ps.add(OFFSETS.ADH_PlayerState_bIsThrall).readU8() === 0) {
            return false;
        }
        if (ps.add(OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
            return false;
        }
        var sm = ps.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
        return !sm.isNull() && !isPendingKill(sm);
    }

    /**
     * 術者以外の生存中仲間傀儡が 1 人以上存在するか確認する。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     * @returns {boolean} 譲渡可能な仲間傀儡が存在すれば true。
     */
    function hasLivingThrallTeammate(casterPS) {
        if (!casterPS || casterPS.isNull() || isPendingKill(casterPS)) {
            return false;
        }
        var psClass = getPlayerStateClass();

        /**
         * 候補 PlayerState が術者以外の生存仲間傀儡か判定する。
         * @param {NativePointer} ps - 候補 ADH_PlayerState ポインタ。
         * @returns {boolean} 条件を満たす場合は true。
         */
        function checkCandidate(ps) {
            if (!ps || ps.isNull() || ps.equals(casterPS) || isPendingKill(ps) || !isA(ps, psClass)) {
                return false;
            }
            if (ps.add(OFFSETS.ADH_PlayerState_bIsThrall).readU8() === 0) {
                return false;
            }
            if (ps.add(OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                return false;
            }
            var sm = ps.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
            return !sm.isNull() && !isPendingKill(sm);
        }

        var otherPtr = casterPS.add(OFFSETS.ADH_PlayerState_OtherThralls);
        var otherData = otherPtr.readPointer();
        var otherNum = otherPtr.add(8).readS32();
        if (!otherData.isNull() && otherNum > 0 && otherNum <= 64) {
            for (var i = 0; i < otherNum; i++) {
                if (checkCandidate(otherData.add(i * 8).readPointer())) {
                    return true;
                }
            }
        }
        var allPS = getAllPlayerStates();
        for (var j = 0; j < allPS.length; j++) {
            if (checkCandidate(allPS[j])) {
                return true;
            }
        }
        return false;
    }

    /**
     * 味方 SpellManager の段階閾値テーブルから譲渡するチャージ加算量を算出する。
     * @param {NativePointer} allySpellMgr - 譲渡先 ADH_SpellManager ポインタ。
     * @param {number} castTier - 詠唱段階値（2..4）。
     * @returns {number} 加算するスペルチャージ量。
     */
    function readTransferDeltaForTier(allySpellMgr, castTier) {
        if (castTier === 4) {
            return CONFIG.transferChargeByTier[4];
        }
        try {
            var mapData = allySpellMgr.add(OFFSETS.ADH_SpellManager_SpellTierLevels).readPointer();
            var mapNum = allySpellMgr.add(OFFSETS.ADH_SpellManager_SpellTierLevels + 8).readS32();
            if (!mapData.isNull() && mapNum > 0 && mapNum <= 16) {
                for (var i = 0; i < mapNum; i++) {
                    var elem = mapData.add(i * 16);
                    var key = elem.readU8();
                    if (key === castTier) {
                        var val = elem.add(4).readFloat();
                        if (Number.isFinite(val) && val > 0.0 && val <= 1.0) {
                            return Math.min(1.0, val + 0.005);
                        }
                    }
                }
            }
        } catch (e) {}
        return CONFIG.transferChargeByTier[castTier] || 0.0;
    }

    /**
     * エネルギー譲渡（TS_Transfer）の詠唱可否を判定する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {boolean} 生存中の仲間傀儡が存在すれば true。
     */
    function handleTransferCanCast(spellPtr, inCasterPtr) {
        var casterPS = resolveCasterPlayerState(spellPtr, inCasterPtr);
        return hasLivingThrallTeammate(casterPS);
    }

    /**
     * エネルギー譲渡（TS_Transfer）の効果を実行し、指定された仲間傀儡へ段階別チャージを加算する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 指定された仲間傀儡アクターポインタ。
     * @returns {boolean} 譲渡に成功した場合は true。
     */
    function handleTransferDoSpellEffects(spellPtr, targetPtr) {
        var casterPS = resolveCasterPlayerState(spellPtr, ptr(0));
        if (casterPS.isNull() || isPendingKill(casterPS)) {
            return false;
        }
        var castTier = spellPtr.add(OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var tierDisplay = castTier >= 2 ? (castTier - 1) : 0;
        if (tierDisplay <= 0 || tierDisplay > 3) {
            return false;
        }

        // 厳格チェック: 指定先が生存中の仲間傀儡（自分以外）でなければ拒否（エネルギー・CD 消費なし）
        if (!isLivingThrallHumanTarget(targetPtr)) {
            log('[TS_Transfer] ターゲット拒否: 仲間の傀儡ではありません target=' + targetPtr);
            return false;
        }
        var allyPS = resolvePlayerStateFromActor(targetPtr);
        if (allyPS.isNull() || allyPS.equals(casterPS)) {
            log('[TS_Transfer] ターゲット拒否: 自分自身または無効対象');
            return false;
        }
        var allySM = allyPS.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
        if (allySM.isNull() || isPendingKill(allySM)) {
            return false;
        }

        var delta = readTransferDeltaForTier(allySM, castTier);
        if (delta <= 0.0) {
            return false;
        }

        var beforeCharge = allySM.add(OFFSETS.ADH_SpellManager_SpellChargeLevel).readFloat();
        ADH_SpellManager_ModifySpellChargeLevel(allySM, delta);
        var afterCharge = allySM.add(OFFSETS.ADH_SpellManager_SpellChargeLevel).readFloat();

        // 通知なし（クライアント側効果音のみ再生）
        log('[TS_Transfer] 段階' + tierDisplay + ' (+' + delta.toFixed(3) + ') 味方チャージ: ' +
            beforeCharge.toFixed(3) + ' -> ' + afterCharge.toFixed(3));
        return true;
    }

    /**
     * UDH_InventoryManager::HolsterInventory_Implementation の置換ハンドラ。
     * 威嚇中の抜刀要求（bHolster=0）をサーバー権威で遮断する。
     * @param {NativePointer} invMgr - UDH_InventoryManager ポインタ。
     * @param {number} bHolster - 収刀フラグ（1=収刀, 0=抜刀）。
     */
    function handleHolsterInventory(invMgr, bHolster) {
        try {
            if ((bHolster & 1) === 0 && isHumanIntimidated(getInvHumanOwner(invMgr))) {
                return;
            }
        } catch (e) {}
        if (origHolsterInventory) {
            origHolsterInventory(invMgr, bHolster);
        }
    }

    /**
     * UDH_InventoryManager::SelectInventory_Implementation の置換ハンドラ。
     * 威嚇中のアイテム切替を遮断し、素手切替のみサーバー状態同期を許可した上で収刀する。
     * @param {NativePointer} invMgr - UDH_InventoryManager ポインタ。
     * @param {NativePointer} invSelectionPtr - FInventorySelection ポインタ。
     */
    function handleSelectInventory(invMgr, invSelectionPtr) {
        try {
            if (isHumanIntimidated(getInvHumanOwner(invMgr))) {
                // クライアント側 TS_Intimidate::OnCast による素手強制切替はサーバー側と同期し、解除後の再装備詰まりを防止
                if (isFistsInventorySelection(invMgr, invSelectionPtr)) {
                    if (origSelectInventory) {
                        origSelectInventory(invMgr, invSelectionPtr);
                    }
                    forceHolsterNow(invMgr);
                    return;
                }
                forceHolsterNow(invMgr);
                return;
            }
        } catch (e) {}
        if (origSelectInventory) {
            origSelectInventory(invMgr, invSelectionPtr);
        }
    }

    /**
     * UDH_InventoryManager::UseInventory_Implementation の置換ハンドラ。
     * 威嚇中は素手での殴打のみ許可し、武器・アイテム使用を遮断する。
     * @param {NativePointer} invMgr - UDH_InventoryManager ポインタ。
     * @param {NativePointer} transformPtr - 使用位置 FTransform ポインタ。
     * @param {NativePointer} useStatePtr - 使用状態ポインタ。
     */
    function handleUseInventory(invMgr, transformPtr, useStatePtr) {
        try {
            if (isHumanIntimidated(getInvHumanOwner(invMgr))) {
                // 素手での殴打使用は許可し、武器・アイテム使用のみ遮断
                var selectedInv = invMgr.add(OFFSETS.UDH_InventoryManager_SelectedInventory).readPointer();
                if (!isFistsInventory(selectedInv)) {
                    forceHolsterNow(invMgr);
                    return;
                }
            }
        } catch (e) {}
        if (origUseInventory) {
            origUseInventory(invMgr, transformPtr, useStatePtr);
        }
    }

    /**
     * UDH_InventoryManager::AimInventory_Implementation の置換ハンドラ。
     * 威嚇中の照準開始要求を遮断する。
     * @param {NativePointer} invMgr - UDH_InventoryManager ポインタ。
     * @param {number} bWantsToAim - 照準要求フラグ。
     */
    function handleAimInventory(invMgr, bWantsToAim) {
        try {
            if ((bWantsToAim & 1) !== 0 && isHumanIntimidated(getInvHumanOwner(invMgr))) {
                return;
            }
        } catch (e) {}
        if (origAimInventory) {
            origAimInventory(invMgr, bWantsToAim);
        }
    }

    /**
     * UDH_InventoryManager::ReloadInventory_Implementation の置換ハンドラ。
     * 威嚇中のリロード要求を遮断する。
     * @param {NativePointer} invMgr - UDH_InventoryManager ポインタ。
     */
    function handleReloadInventory(invMgr) {
        try {
            if (isHumanIntimidated(getInvHumanOwner(invMgr))) {
                return;
            }
        } catch (e) {}
        if (origReloadInventory) {
            origReloadInventory(invMgr);
        }
    }

    /**
     * UDH_InventoryManager::DropInventory_Implementation の置換ハンドラ。
     * 威嚇中の投擲攻撃（bThrow=1）をサーバー権威で遮断し、通常ドロップのみ許可する。
     * @param {NativePointer} invMgr - UDH_InventoryManager ポインタ。
     * @param {NativePointer} invSelectionPtr - FInventorySelection ポインタ。
     * @param {NativePointer} offsetPtr - ドロップ位置オフセット。
     * @param {NativePointer} rotPtr - 回転ポインタ。
     * @param {number} numToDrop - 個数。
     * @param {number} bThrow - 投擲フラグ。
     * @param {number} dropMethod - ドロップ方式。
     */
    function handleDropInventory(invMgr, invSelectionPtr, offsetPtr, rotPtr, numToDrop, bThrow, dropMethod) {
        try {
            if ((bThrow & 1) !== 0 && isHumanIntimidated(getInvHumanOwner(invMgr))) {
                return;
            }
        } catch (e) {}
        if (origDropInventory) {
            origDropInventory(invMgr, invSelectionPtr, offsetPtr, rotPtr, numToDrop, bThrow, dropMethod);
        }
    }

    /**
     * ADH_Weapon_Ranged::HitActor_Implementation の置換ハンドラ。
     * 威嚇中のクライアント予測射撃（弓・銃）による命中ダメージ RPC を完全遮断する。
     * @param {NativePointer} weaponPtr - ADH_Weapon_Ranged ポインタ。
     * @param {NativePointer} hitResultPtr - FHitResult ポインタ。
     */
    function handleRangedHitActor(weaponPtr, hitResultPtr) {
        try {
            if (isHumanIntimidated(getInventoryHumanOwner(weaponPtr))) {
                return;
            }
        } catch (e) {}
        if (origRangedHitActor) {
            origRangedHitActor(weaponPtr, hitResultPtr);
        }
    }

    /**
     * ADH_Weapon_Melee::ApplyMeleeDamage_Implementation の置換ハンドラ。
     * 威嚇中の武器近接ダメージ RPC をサーバー権威で遮断する（素手殴打は許可）。
     * @param {NativePointer} weaponPtr - ADH_Weapon_Melee ポインタ。
     * @param {NativePointer} hitsArrayPtr - ヒット結果配列ポインタ。
     * @param {NativePointer} attackStatePtr - 攻撃状態ポインタ。
     */
    function handleMeleeApplyDamage(weaponPtr, hitsArrayPtr, attackStatePtr) {
        try {
            if (!isFistsInventory(weaponPtr) && isHumanIntimidated(getInventoryHumanOwner(weaponPtr))) {
                return;
            }
        } catch (e) {}
        if (origMeleeApplyDamage) {
            origMeleeApplyDamage(weaponPtr, hitsArrayPtr, attackStatePtr);
        }
    }

    /**
     * UDH_TotemSpell::IsValidCastingTarget の置換ハンドラ。
     * TS_Transfer_C に対して生存中の傀儡のみを有効ターゲットとして判定する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 判定対象 AActor ポインタ。
     * @returns {number} 有効なら 1、無効なら 0。
     */
    function handleIsValidCastingTarget(spellPtr, targetPtr) {
        try {
            var clsName = readObjectClassName(spellPtr);
            if (clsName === 'TS_Transfer_C') {
                return isLivingThrallHumanTarget(targetPtr) ? 1 : 0;
            }
        } catch (e) {}
        return origIsValidCastingTarget ? origIsValidCastingTarget(spellPtr, targetPtr) : 0;
    }

    /**
     * UDH_TotemSpell::CanCast の置換ハンドラ。カスタムスペル各種の詠唱可否判定を行う。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {number} 詠唱可能なら 1、不可なら 0。
     */
    function handleCanCast(spellPtr, inCasterPtr) {
        try {
            var clsName = readObjectClassName(spellPtr);
            if (clsName === 'TS_Transfer_C') {
                return handleTransferCanCast(spellPtr, inCasterPtr) ? 1 : 0;
            }
            if (clsName === 'TS_Intimidate_C') {
                return 1;
            }
            if (clsName === 'TS_BoomShip_C') {
                return handleBoomShipCanCast(spellPtr, inCasterPtr) ? 1 : 0;
            }
            if (clsName === 'TS_Teleport_C') {
                return handleTeleportCanCast(spellPtr, inCasterPtr) ? 1 : 0;
            }
        } catch (e) {
            log('CanCast 例外: ' + e.message);
        }
        return origCanCast ? origCanCast(spellPtr, inCasterPtr) : 0;
    }

    /**
     * UDH_TotemSpell::DoSpellEffects の置換ハンドラ。
     * 独自 4 スペルの効果を実行し、爆弾ネズミはネイティブ召喚実行後に追跡登録を行う。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 対象 AActor ポインタ。
     * @returns {number} 発動成功なら 1、失敗なら 0。
     */
    function handleDoSpellEffects(spellPtr, targetPtr) {
        var clsName = '';
        try {
            clsName = readObjectClassName(spellPtr);
            if (clsName === 'TS_Transfer_C') {
                return handleTransferDoSpellEffects(spellPtr, targetPtr) ? 1 : 0;
            }
            if (clsName === 'TS_Intimidate_C') {
                return handleIntimidateDoSpellEffects(spellPtr, targetPtr) ? 1 : 0;
            }
            if (clsName === 'TS_BoomShip_C') {
                return handleBoomShipDoSpellEffects(spellPtr) ? 1 : 0;
            }
            if (clsName === 'TS_Teleport_C') {
                return handleTeleportDoSpellEffects(spellPtr, targetPtr) ? 1 : 0;
            }
        } catch (e) {
            log('DoSpellEffects 独自ハンドラ例外 (' + clsName + '): ' + e.message);
            return 0;
        }

        // TS_BombMice_C はネイティブ UDH_TotemSpell_Summoning::DoSpellEffects_Implementation を実行し召喚を追跡
        var res = origDoSpellEffects ? origDoSpellEffects(spellPtr, targetPtr) : 0;
        if (clsName === 'TS_BombMice_C' && (res & 1) !== 0) {
            try {
                var wt = getWorldAndTime();
                if (!wt.world.isNull()) {
                    resetRuntimeStateIfWorldChanged(wt.world);
                }
                var casterPS = resolveCasterPlayerState(spellPtr, ptr(0));
                var instigatorHuman = getHumanFromPlayerState(casterPS);
                activeBombMiceSpells.set(spellPtr.toString(), {
                    spell: spellPtr,
                    instigatorHuman: instigatorHuman
                });
                log('[TS_BombMice] 召喚開始 spell=' + spellPtr + ' tier=' + spellPtr.add(OFFSETS.UDH_TotemSpell_CastTier).readU8());
            } catch (e2) {
                log('TS_BombMice 追跡登録例外: ' + e2.message);
            }
        }
        return res;
    }

    /**
     * UDH_TotemSpell::OnCast の置換ハンドラ。独自 4 スペルの不要な BP 側イベント呼び出しを抑止する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} worldContextPtr - ワールドコンテキストポインタ。
     */
    function handleOnCast(spellPtr, worldContextPtr) {
        try {
            var clsName = readObjectClassName(spellPtr);
            if (clsName === 'TS_Transfer_C' || clsName === 'TS_Intimidate_C' || clsName === 'TS_BoomShip_C' || clsName === 'TS_Teleport_C') {
                return;
            }
        } catch (e) {}
        if (origOnCast) {
            origOnCast(spellPtr, worldContextPtr);
        }
    }

    /**
     * UDH_TotemSpell::OnExpired の置換ハンドラ。
     * テレポート転移・威嚇解除・爆弾ネズミ持続終了時の非起爆クリーンアップを行う。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} worldContextPtr - ワールドコンテキストポインタ。
     */
    function handleOnExpired(spellPtr, worldContextPtr) {
        var clsName = '';
        try {
            clsName = readObjectClassName(spellPtr);
            if (clsName === 'TS_Teleport_C') {
                handleTeleportOnExpired(spellPtr);
                return;
            }
            if (clsName === 'TS_Intimidate_C') {
                handleIntimidateOnExpired(spellPtr);
                return;
            }
            if (clsName === 'TS_Transfer_C' || clsName === 'TS_BoomShip_C') {
                return;
            }
            if (clsName === 'TS_BombMice_C') {
                // 持続終了で消滅するネズミは爆発させずに追跡解除・完了マーク・専用コントローラ遅延回収を行う
                var expSpellKey = spellPtr.toString();
                activeBombMiceSpells.delete(expSpellKey);
                var toRemove = [];
                trackedBombMice.forEach(function (expEntry, rKey) {
                    if (expEntry && expEntry.spellKey === expSpellKey) {
                        if (expEntry.climbPhase !== 0) {
                            exitBombMouseWallClimb(expEntry, expEntry.controller, 0.0);
                        }
                        expEntry.detonated = true;
                        finishedBombMouseIds.add(expEntry.identityKey);
                        cleanupBombMouseMoveComp(expEntry);
                        scheduleBombMouseControllerCleanup(expEntry.controller);
                        toRemove.push(rKey);
                    }
                });
                for (var i = 0; i < toRemove.length; i++) {
                    trackedBombMice.delete(toRemove[i]);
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
     * UDH_GameInstance::Init 入口フック。GameInstance ポインタを退避する。
     * @param {NativePointer[]} args - フック引数配列（args[0]: UDH_GameInstance*）。
     */
    function onGameInstanceInitEnter(args) {
        this.gi = args[0];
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
            if (readObjectClassName(spellPtr) !== 'TS_BombMice_C') {
                return;
            }
            var ratCls = cachedClasses.bpPreyRat;
            if (ratCls.isNull()) {
                ratCls = loadVanillaClass(VANILLA_PATHS.BP_Prey_Rat);
                cachedClasses.bpPreyRat = ratCls;
            }
            if (ratCls.isNull()) {
                return;
            }
            captureWildRatCdoDefaultsOnce(ratCls);
            var ratCdo = ratCls.add(OFFSETS.UClass_ClassDefaultObject).readPointer();
            if (ratCdo.isNull() || isPendingKill(ratCdo)) {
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
            if (!desiredCtrlCls.isNull() && !isPendingKill(desiredCtrlCls)) {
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
            if (this.spellPtr && !this.spellPtr.isNull() && !isPendingKill(this.spellPtr)) {
                var sk = this.spellPtr.toString();
                var sEntry = activeBombMiceSpells.get(sk);
                var instigatorHuman = sEntry ? sEntry.instigatorHuman : getHumanFromPlayerState(resolveCasterPlayerState(this.spellPtr, ptr(0)));
                var preferredTarget = this.spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_CurrentCastingTarget).readPointer();
                var aiArr = this.spellPtr.add(OFFSETS.UDH_TotemSpell_Summoning_SummonedAIs);
                var aiData = aiArr.readPointer();
                var aiNum = aiArr.add(8).readS32();
                var wt = getWorldAndTime();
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
                if (entry.climbPhase !== 0) {
                    exitBombMouseWallClimb(entry, entry.controller, 0.0);
                }
                entry.detonated = true;
                finishedBombMouseIds.add(entry.identityKey);
                cleanupBombMouseMoveComp(entry);
                scheduleBombMouseControllerCleanup(entry.controller);
                trackedBombMice.delete(entry.ptrKey);
            }
        } catch (e) {}
    }

    /**
     * ADH_Character::OnDied 入口フック。
     * 威嚇中プレイヤーの死亡時フェード即時解除および撃破された爆弾ネズミの即起爆を行う。
     * @param {NativePointer[]} args - フック引数配列（args[0]: ADH_Character*）。
     */
    function onCharacterOnDiedEnter(args) {
        try {
            var charPtr = args[0];
            if (charPtr && !charPtr.isNull()) {
                var intKey = charPtr.toString();
                var intEntry = intimidatedHumans.get(intKey);
                if (intEntry) {
                    clearIntimidateEntry(intKey, intEntry, true, true);
                }
            }
            var entry = getTrackedBombMouse(charPtr);
            if (entry) {
                detonateBombMouse(entry);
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
            var hitActor = resolveWeakObject(hitPtr.add(OFFSETS.FHitResult_Actor));
            var hitComp = resolveWeakObject(hitPtr.add(OFFSETS.FHitResult_Component));
            if (isWarshipOrGangwayActor(hitActor, hitComp)) {
                if (!entry.startedOnShip) {
                    // 船外召喚の爆弾ネズミは船殻・舷梯・甲板縁を一切歩行不可
                    this.blockShipWalk = true;
                } else if (hitPtr.add(OFFSETS.FHitResult_ImpactNormal + 8).readFloat() < 0.71) {
                    // 船上召喚個体でも急傾斜（船縁・マスト等）は登らせない
                    this.blockShipWalk = true;
                }
            }
        } catch (e) {}
    }

    /**
     * UCharacterMovementComponent::IsWalkable 出口フック。登船遮断フラグ成立時に false（0）を返す。
     * @param {InvocationReturnValue} retval - 戻り値ラッパー。
     */
    function onIsWalkableLeave(retval) {
        if (this.blockShipWalk) {
            retval.replace(ptr(0));
        }
    }

    /**
     * ADH_GameState::Tick 入口フック。
     * 威嚇期限フォールバック・回収リトライ、テレポート霊界解除、爆弾ネズミ追尾・起爆を更新する。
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
            updateWarshipCache(currentGameState);

            // 1) 威嚇（TS_Intimidate）期限切れ・死亡時のフォールバック回収および有界リトライキュー駆動
            if (intimidatedHumans.size > 0) {
                var intEntries = Array.from(intimidatedHumans.entries());
                for (var i = 0; i < intEntries.length; i++) {
                    var ik = intEntries[i][0];
                    var ie = intEntries[i][1];
                    var ieAlive = ie ? isHumanAlive(ie.human) : false;
                    if (!ie || wt.timeSeconds >= ie.expireTime || !ieAlive) {
                        clearIntimidateEntry(ik, ie, !ieAlive, true);
                    } else if (!ie.thirdPersonHolstered && ie.invMgr && !ie.invMgr.isNull() && !isPendingKill(ie.invMgr)) {
                        // 被弾瞬間の攻撃後硬直等で初回収刀が弾かれた個体のみ 1 回補完収刀
                        try {
                            forceHolsterNow(ie.invMgr);
                            if (ie.invMgr.add(OFFSETS.UDH_InventoryManager_SelectedViewClass).readPointer().isNull()) {
                                ie.thirdPersonHolstered = true;
                            }
                        } catch (eHol) {}
                    }
                }
            }
            tickPendingIntimidateCleanups(wt.timeSeconds);

            // 2) テレポート（TS_Teleport）霊界出現エフェクトの解除処理
            if (teleportSpiritWalkMap.size > 0) {
                var tpEntries = Array.from(teleportSpiritWalkMap.entries());
                for (var j = 0; j < tpEntries.length; j++) {
                    var tk = tpEntries[j][0];
                    var te = tpEntries[j][1];
                    if (!te || !isHumanAlive(te.human)) {
                        teleportSpiritWalkMap.delete(tk);
                        continue;
                    }
                    if (wt.timeSeconds >= te.exitAt) {
                        teleportSpiritWalkMap.delete(tk);
                        clearSpiritWalkTimer(te.human);
                        if (te.human.add(OFFSETS.ADH_HumanCharacter_bSpiritWalking).readU8() !== 0) {
                            ADH_HumanCharacter_SetIsSpiritWalking(te.human, 0, 0.0);
                        }
                    }
                }
            }

            // 3) 爆弾ネズミ（TS_BombMice）召喚追跡および接近 0.4 秒起爆
            tickBombMice(wt);
        } catch (e) {}
    }

    // ========================================================================
    // 3. フック登録・初期化処理
    // ========================================================================

    // 3-1. GameInstance スペル合成登録フックおよび RPC 診断ログ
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

    // 3-2. 威嚇用インベントリ強制丸腰・攻撃権威遮断フック（replaceFast: onLeave 消費 0）
    origHolsterInventory = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_InventoryManager_HolsterInventory_Impl), holsterInventoryCb),
        'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' }
    );
    origSelectInventory = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_InventoryManager_SelectInventory_Impl), selectInventoryCb),
        'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origUseInventory = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_InventoryManager_UseInventory_Impl), useInventoryCb),
        'void', ['pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origAimInventory = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_InventoryManager_AimInventory_Impl), aimInventoryCb),
        'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' }
    );
    origReloadInventory = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_InventoryManager_ReloadInventory_Impl), reloadInventoryCb),
        'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origDropInventory = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.UDH_InventoryManager_DropInventory_Impl), dropInventoryCb),
        'void', ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' }
    );
    origRangedHitActor = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.ADH_Weapon_Ranged_HitActor_Impl), rangedHitActorCb),
        'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    origMeleeApplyDamage = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.ADH_Weapon_Melee_ApplyMeleeDamage_Impl), meleeApplyDamageCb),
        'void', ['pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' }
    );

    // 3-3. トーテムスペル実行および爆弾ネズミ制御フック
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
    Interceptor.attach(moduleBase.add(RVA.ADH_Character_OnDied), {
        onEnter: onCharacterOnDiedEnter
    });
    // 受動物理による登船防止ガード（食人鬼登攀補強.js と安全共存: 0x241D1E0 の onLeave 総数 <= 2）
    Interceptor.attach(moduleBase.add(RVA.UCharacterMovementComponent_IsWalkable), {
        onEnter: onIsWalkableEnter,
        onLeave: onIsWalkableLeave
    });

    // 3-4. ゲームスレッド Tick フック（onEnter のみ）
    Interceptor.attach(moduleBase.add(RVA.ADH_GameState_Tick), {
        onEnter: onGameStateTickEnter
    });

    log('カスタムスペル Option C 初期化完了（完全ゼロ資産・純JS UClass 合成 / 5スペル実装）');
})();
