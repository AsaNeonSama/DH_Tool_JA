/**
 * @file カスタムスペル「錯乱（TS_HellManifest_C）」実装パッチ。
 * 即時全体詠唱（STS_GLOBAL, 対象選択不要, 同時発動上限 1）により、段階 1〜3 で 30 / 60 / 90 秒間
 * マップ全域に距離に応じて視界が徐々に悪化する暗紅の霧・降雪・地獄スカイボックス演出用複製アクター（BP_HellManifestVFX_C）を展開する。
 *
 * サーバー側責務:
 * 1. 生存中の非傀儡探検家（!IsThrall, コンソール召喚船員含む）のうち、船室（bInMainShipVolume +0xE44）外
 *    （陸上および開放甲板を含む）にいる全員の正気度（CurrentSanity +0x1020）を 0.0 へ固定する。
 *    船室へ入った瞬間に 1.0 へ即時復元し、再び船室外へ出ると 0.0 へ戻す。効果終了・死亡時にも 1.0 へ復元する。
 *    （傀儡は対象外、継続 HP ダメージなし、他スペルの専用状態フィールドへは一切触れない）
 * 2. 発動時に ADH_WorldSettings（WorldSize +0x538 / WorldCenterLocation +0x544 / OverheadBoundsVolume +0x3E0）
 *    からマップ境界を取得し、1500〜2500 UU 間隔のジッター格子候補をプレイヤー・軍艦近傍から外側へソートして
 *    1 回限りの静的マップ全域配置（動的リスポーン・遠方回収なし、上限 200 本、毎 Tick 分散生成）を行う。
 *    偽トーテム（BP_Totem_C）は非カウント・破片無し・統計無し・探検家および傀儡の双方から破壊可能とし、通常の建築トーテムはバニラ挙動を維持する。
 * 3. 効果終了時（OnExpired および Tick 満了フォールバック）に ActiveSpells 除去・全探検家正気度復元・
 *    全残存偽トーテムの分散サイレント破棄（BreakApart による大量クライアント破片・エフェクト発生を回避し、
 *    1 Tick 最大 8 本ずつ UWorld::DestroyActor で安全消滅）を実行しつつ、BP_HellManifestVFX_C はクライアント側の
 *    滑らかなフェードアウト演出完了まで 3.0 秒間（UWorld::TimeSeconds 基準）遅延破棄キューで生存維持する。
 *    再詠唱時は待機中の旧 VFX を新規スポーン前に即時破棄し、SerialNumber 付き弱参照（GUObjectArray 照合）
 *    により UAF・重複 VFX・カウント不整合ゼロで確実破棄する。
 *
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

    // 衝突チャンネル・弱参照フラグ・上限値
    var COLLISION_CHANNEL_WORLD_STATIC = 0;
    var FUOBJECT_ITEM_SIZE = 24;
    var INTERNAL_FLAG_UNREACHABLE = 0x10000000;
    var INTERNAL_FLAG_PENDING_KILL = 0x20000000;
    var INTERNAL_FLAG_INVALID_MASK = (INTERNAL_FLAG_UNREACHABLE | INTERNAL_FLAG_PENDING_KILL) >>> 0;
    var MAX_GANGWAY_CACHE = 1024;
    var MAX_SCANNED_HUMAN_ACTORS = 256;
    var MAX_STATIC_TOTEMS = 200;

    // 錯乱パラメータ（すべて UWorld::TimeSeconds 基準で slomo 不変）
    var CONFIG = {
        cooldownSec: 210.0,
        // 段階別持続秒数（ETotemSpellTiers: 2=段階1 / 3=段階2 / 4=段階3 -> 30 / 60 / 90 秒）
        tierDurations: {
            2: 30.0,
            3: 60.0,
            4: 90.0
        },
        // ネイティブ SetExpirationTimer 満了後の安全フォールバック猶予秒
        expireFallbackGraceSec: 0.5,
        // 正気度同期・コンソール召喚船員再走査間隔（秒）
        sanitySyncIntervalSec: 0.25,
        extraHumanScanIntervalSec: 0.5,
        // 1 回限りの静的マップ全域トーテム配置（間隔 1500〜2500 UU, 動的再湧き・回収なし）
        totemMaxStaticCap: MAX_STATIC_TOTEMS,
        totemGridCellSizeUU: 2000.0,
        totemGridJitterUU: 250.0,
        totemMinSpacingUU: 1500.0,
        totemPlayerClearanceUU: 200.0,
        totemMaxSpawnsPerTick: 10,
        totemMaxTracesPerTick: 40,
        totemMinFloorNormalZ: 0.65,
        totemWaterClearanceUU: 5.0,
        // WorldSettings 未取得時のフォールバック境界（Approach / Departure 標準サイズ 90000 UU）
        fallbackHalfExtentUU: 45000.0,
        fallbackTraceStartZ: 16500.0,
        fallbackTraceEndZ: -2000.0,
        // 効果終了時および手動破壊後の分散破棄上限（1 Tick 最大 8 本）と手動破壊後の破棄猶予秒
        totemMaxDestroysPerTick: 8,
        totemPostBreakDestroyDelaySec: 2.5,
        // 効果終了後の複製 VFX 遅延破棄猶予秒（クライアント側のフェードアウト演出完了まで生存維持）
        vfxPostExpireDestroyDelaySec: 3.0,
        // バニラ OnRep_CurrentHealth（CurrentSanity<1 時の HP 0 化および 1.0 復帰）双方向再同期パラメータ
        healthResyncNudgeDelaySec: 0.0,
        healthResyncRevertDelaySec: 0.20,
        healthResyncNudgeDelta: 0.05
    };

    // 錯乱専用 RVA（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        FMemory_Free: 0x105DD50,
        FUObjectArray_AllocateSerialNumber: 0x134D400,
        FSoftObjectPath_ResolveObject: 0x1356990,
        FCollisionResponseParams_DefaultResponseParam: 0x46C6EA8,
        ADH_Warship_GetPrivateStaticClass: 0xF05BF0,
        ADH_WorldSettings_GetPrivateStaticClass: 0xF0A200,
        UDH_GameplayStatics_GetWarship: 0xE91C00,
        UDH_GameplayStatics_GetOceanVolume: 0xE905D0,
        ADH_HumanCharacter_IsThrall: 0xD5D280,
        ADH_HumanCharacter_SetCurrentSanity: 0xD6E6D0,
        ADH_DestructibleActor_BreakApart: 0xDBFB20,
        AActor_SetCanBeDamaged: 0x22E9370,
        AActor_K2_SetActorLocation: 0x22E0E10,
        AActor_GetActorBounds: 0x22D85E0,
        AActor_ForceNetUpdate: 0x22D8050,
        FCollisionQueryParams_Ctor: 0x23C7DE0,
        UWorld_LineTraceSingleByChannel: 0x2400340,
        UGameplayStatics_BeginDeferredActorSpawnFromClass: 0x25570C0,
        UGameplayStatics_FinishSpawningActor: 0x255FCF0,
        UGameplayStatics_GetAllActorsOfClass: 0x25609C0,
        UWorld_DestroyActor: 0x2616240,
        UWorld_GetWorldSettings: 0x29687E0
    };

    // 錯乱専用構造体オフセット（DreadHungerServer SDK / PDB / 逆アセンブル照合済）
    var OFFSETS = {
        FUObjectItem_Flags: 0x08,
        FUObjectItem_SerialNumber: 0x10,

        AActor_Instigator: 0x118,
        UActorComponent_OwnerPrivate: 0xA0,
        USceneComponent_AttachParent: 0xC0,
        UStaticMeshComponent_StaticMesh: 0x488,

        FHitResult_Flags: 0x00,
        FHitResult_ImpactPoint: 0x1C,
        FHitResult_ImpactNormal: 0x34,
        FHitResult_Actor: 0x6C,
        FHitResult_Component: 0x74,

        ADH_GameState_Warship: 0x2B0,
        ADH_WorldSettings_OverheadBoundsVolume: 0x3E0,
        ADH_WorldSettings_OverheadBoundsSoftPath: 0x3F0,
        ADH_WorldSettings_WorldMapTraceStartZ: 0x508,
        ADH_WorldSettings_WorldMapTraceEndZ: 0x50C,
        ADH_WorldSettings_WorldSize: 0x538,
        ADH_WorldSettings_WorldCenterLocation: 0x544,

        ADH_Character_MaximumHealth: 0x7E0,
        ADH_Character_CurrentHealth: 0x94C,
        ADH_Character_CurrentReservedHealth: 0x950,
        ADH_HumanCharacter_bInMainShipVolume: 0xE44,
        ADH_HumanCharacter_CurrentSanity: 0x1020,
        ADH_HumanCharacter_bIsDoppelganger: 0x11D2,

        ADH_DestructibleActor_bCompletelyDestroy: 0x220,
        ADH_DestructibleActor_DamageStat: 0x238,
        ADH_DestructibleActor_DestructionStat: 0x239,
        ADH_DestructibleActor_Fragments: 0x270,
        ADH_DestructibleActor_DestroyedState: 0x2A8,
        ADH_ThrallTotem_MaxSanityDrainRate: 0x33C,
        ADH_ThrallTotem_SanityDrainRampUpRate: 0x340
    };

    var VANILLA_PATHS = {
        BP_Totem: '/Game/Blueprints/Game/Totems/BP_Totem.BP_Totem_C'
    };

    // クライアント調理済み単一複製 VFX ブループリント（SuperClass = AActor, CPF_Net 0 件）
    var VFX_ACTOR_SPEC = {
        packagePath: '/Game/Mods/TotemSpells/HellManifest/BP_HellManifestVFX',
        className: 'BP_HellManifestVFX_C'
    };

    // ThrallSpells[10] 定義（クライアント BP_DreadGameInstance / カスタムアイコン T_TS_HellManifest_Icon と完全一致）
    var SPELL_SPEC = {
        orderIndex: 5,
        packagePath: '/Game/Mods/TotemSpells/HellManifest/TS_HellManifest',
        className: 'TS_HellManifest_C',
        isSummoning: false,
        friendlyName: '錯乱',
        description: '全域を紅蓮の霧で覆い、船室外の探検家の正気度を0にして他船員の姿を錯乱させ、マップ全域へ破壊可能な偽トーテム群を出現させる（30/60/90秒）',
        onlineCode: 'HellManifest',
        targetingType: 2, // 即時全体発動（STS_GLOBAL: 対象選択画面スキップ）
        cooldownTime: CONFIG.cooldownSec,
        durationMap: {
            1: 0.0,
            2: CONFIG.tierDurations[2],
            3: CONFIG.tierDurations[3],
            4: CONFIG.tierDurations[4]
        },
        maxConcurrentGlobal: 1,
        maxConcurrentPerPlayer: 1,
        allowCorpse: 0,
        allowDoppelganger: 0,
        replicatedActorClasses: [VFX_ACTOR_SPEC]
    };

    // グローバルポインタおよびネイティブ関数バインディング
    var gUObjectArrayPtr = moduleBase.add(core.RVA.GUObjectArray);
    var defaultResponseParamPtr = moduleBase.add(RVA.FCollisionResponseParams_DefaultResponseParam);
    var FMemory_Free = new NativeFunction(moduleBase.add(RVA.FMemory_Free), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FUObjectArray_AllocateSerialNumber = new NativeFunction(moduleBase.add(RVA.FUObjectArray_AllocateSerialNumber), 'int32', ['pointer', 'int32'], { abi: 'win64', exceptions: 'propagate' });
    var FSoftObjectPath_ResolveObject = new NativeFunction(moduleBase.add(RVA.FSoftObjectPath_ResolveObject), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Warship_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_Warship_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_WorldSettings_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_WorldSettings_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var UDH_GameplayStatics_GetWarship = new NativeFunction(moduleBase.add(RVA.UDH_GameplayStatics_GetWarship), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UDH_GameplayStatics_GetOceanVolume = new NativeFunction(moduleBase.add(RVA.UDH_GameplayStatics_GetOceanVolume), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_IsThrall = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_IsThrall), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_SetCurrentSanity = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_SetCurrentSanity), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_SetCanBeDamaged = new NativeFunction(moduleBase.add(RVA.AActor_SetCanBeDamaged), 'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_K2_SetActorLocation = new NativeFunction(moduleBase.add(RVA.AActor_K2_SetActorLocation), 'uint8', ['pointer', 'pointer', 'uint8', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_GetActorBounds = new NativeFunction(moduleBase.add(RVA.AActor_GetActorBounds), 'void', ['pointer', 'uint8', 'pointer', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_ForceNetUpdate = new NativeFunction(moduleBase.add(RVA.AActor_ForceNetUpdate), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FCollisionQueryParams_Ctor = new NativeFunction(moduleBase.add(RVA.FCollisionQueryParams_Ctor), 'pointer', ['pointer', 'uint64', 'pointer', 'uint8', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UWorld_LineTraceSingleByChannel = new NativeFunction(moduleBase.add(RVA.UWorld_LineTraceSingleByChannel), 'uint8', ['pointer', 'pointer', 'pointer', 'pointer', 'uint32', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UGameplayStatics_BeginDeferredActorSpawnFromClass = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_BeginDeferredActorSpawnFromClass), 'pointer', ['pointer', 'pointer', 'pointer', 'uint8', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UGameplayStatics_FinishSpawningActor = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_FinishSpawningActor), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UGameplayStatics_GetAllActorsOfClass = new NativeFunction(moduleBase.add(RVA.UGameplayStatics_GetAllActorsOfClass), 'void', ['pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var UWorld_DestroyActor = new NativeFunction(moduleBase.add(RVA.UWorld_DestroyActor), 'uint8', ['pointer', 'pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var UWorld_GetWorldSettings = new NativeFunction(moduleBase.add(RVA.UWorld_GetWorldSettings), 'pointer', ['pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });

    // ゲームスレッド専用再利用バッファ（16 バイト整列済み FTransform を含む）
    var rawTransformBuf = Memory.alloc(64);
    var transformRem = rawTransformBuf.and(0xF).toInt32();
    var alignedTransformBuf = transformRem === 0 ? rawTransformBuf : rawTransformBuf.add(16 - transformRem);
    var locVecBuf = Memory.alloc(16);
    var traceStartBuf = Memory.alloc(16);
    var traceEndBuf = Memory.alloc(16);
    var traceHitBuf = Memory.alloc(0xA0);
    var queryParamsBuf = Memory.alloc(0x80);
    var boundsOriginBuf = Memory.alloc(16);
    var boundsExtentBuf = Memory.alloc(16);
    var actorsOutArrayBuf = Memory.alloc(16);
    var zeroHitBytes = new Array(0xA0).fill(0);

    // UClass キャッシュ・海面高度キャッシュ・ランタイム管理状態
    var cachedClasses = {
        warship: ptr(0),
        worldSettings: ptr(0),
        bpTotem: ptr(0)
    };
    var cachedOceanSurfaceZ = null;
    var activeHellCast = null;
    var lastSpellClassPtr = ptr(0);
    var pendingActiveSpellsVerify = false;
    var affectedSanityByHuman = new Map();
    var pendingHealthResyncs = new Map();
    var trackedHellTotems = new Map();
    var pendingTotemDestroys = [];
    var pendingVfxDestroys = [];
    var gangwayCache = new Map();
    var cachedExtraHumanWeakRefs = [];
    var lastExtraHumanScanTime = -1.0;

    // replaceFast 退避先および常駐 NativeCallback（QuickJS GC 解放防止のためトップレベル固定）
    var origDestructibleBreakApart = null;
    var destructibleBreakApartCb = new NativeCallback(
        handleDestructibleBreakApart,
        'void',
        ['pointer', 'uint8'],
        'win64'
    );
    var pinnedCallbacks = [destructibleBreakApartCb];

    // ========================================================================
    // 2. 弱参照・判定補助・マップ境界取得・静的全域配置・正気度制御・フックハンドラ
    // ========================================================================

    /**
     * GUObjectArray から指定 InternalIndex の FUObjectItem ポインタを境界検査付きで取得する。
     * @param {number} internalIndex - UObjectBase::InternalIndex。
     * @returns {NativePointer} FUObjectItem ポインタ（範囲外時は NULL）。
     */
    function lookupUObjectItem(internalIndex) {
        if (internalIndex < 0) {
            return ptr(0);
        }
        try {
            var numElements = gUObjectArrayPtr.add(BASE_OFFSETS.FUObjectArray_NumElements).readS32();
            if (internalIndex >= numElements) {
                return ptr(0);
            }
            var objectsPtr = gUObjectArrayPtr.add(BASE_OFFSETS.FUObjectArray_Objects).readPointer();
            if (objectsPtr.isNull()) {
                return ptr(0);
            }
            var numChunks = gUObjectArrayPtr.add(BASE_OFFSETS.FUObjectArray_NumChunks).readS32();
            var chunkIndex = internalIndex >> 16;
            if (chunkIndex < 0 || chunkIndex >= numChunks) {
                return ptr(0);
            }
            var chunkPtr = objectsPtr.add(chunkIndex * 8).readPointer();
            if (chunkPtr.isNull()) {
                return ptr(0);
            }
            return chunkPtr.add((internalIndex & 0xFFFF) * FUOBJECT_ITEM_SIZE);
        } catch (e) {
            return ptr(0);
        }
    }

    /**
     * UObject から SerialNumber 付き弱参照（FWeakObjectPtr 相当）を生成する。
     * 未割当時は FUObjectArray::AllocateSerialNumber でシリアルを確定し、GC 再利用時の ABA 誤参照を防ぐ。
     * @param {NativePointer} objPtr - 追跡対象 UObject ポインタ。
     * @returns {{ptr: NativePointer, index: number, serial: number}|null} 弱参照レコード（無効時は null）。
     */
    function makeWeakRef(objPtr) {
        if (!objPtr || objPtr.isNull()) {
            return null;
        }
        try {
            var internalIndex = objPtr.add(BASE_OFFSETS.UObject_InternalIndex).readS32();
            var itemPtr = lookupUObjectItem(internalIndex);
            if (itemPtr.isNull()) {
                return null;
            }
            if (!itemPtr.readPointer().equals(objPtr)) {
                return null;
            }
            var flags = itemPtr.add(OFFSETS.FUObjectItem_Flags).readU32();
            if (((flags & INTERNAL_FLAG_INVALID_MASK) >>> 0) !== 0) {
                return null;
            }
            var serial = itemPtr.add(OFFSETS.FUObjectItem_SerialNumber).readS32();
            if (serial <= 0) {
                serial = FUObjectArray_AllocateSerialNumber(gUObjectArrayPtr, internalIndex);
            }
            if (serial <= 0) {
                return null;
            }
            return {
                ptr: objPtr,
                index: internalIndex,
                serial: serial
            };
        } catch (e) {
            return null;
        }
    }

    /**
     * SerialNumber 付き弱参照を GUObjectArray 経由で安全に解決する（解放済み生ポインタを参照しない）。
     * @param {{ptr: NativePointer, index: number, serial: number}|null} weakRef - 解決対象の弱参照レコード。
     * @returns {NativePointer} 有効な UObject ポインタ（失効時は NULL）。
     */
    function resolveWeakRef(weakRef) {
        if (!weakRef || weakRef.index < 0 || weakRef.serial <= 0) {
            return ptr(0);
        }
        try {
            var itemPtr = lookupUObjectItem(weakRef.index);
            if (itemPtr.isNull()) {
                return ptr(0);
            }
            if (itemPtr.add(OFFSETS.FUObjectItem_SerialNumber).readS32() !== weakRef.serial) {
                return ptr(0);
            }
            var flags = itemPtr.add(OFFSETS.FUObjectItem_Flags).readU32();
            if (((flags & INTERNAL_FLAG_INVALID_MASK) >>> 0) !== 0) {
                return ptr(0);
            }
            var livePtr = itemPtr.readPointer();
            if (livePtr.isNull()) {
                return ptr(0);
            }
            if (weakRef.ptr && !livePtr.equals(weakRef.ptr)) {
                return ptr(0);
            }
            return livePtr;
        } catch (e) {
            return ptr(0);
        }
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
     * ADH_WorldSettings の StaticClass ポインタを遅延取得してキャッシュする。
     * @returns {NativePointer} ADH_WorldSettings の UClass ポインタ。
     */
    function getWorldSettingsClass() {
        if (cachedClasses.worldSettings.isNull()) {
            cachedClasses.worldSettings = ADH_WorldSettings_GetPrivateStaticClass();
        }
        return cachedClasses.worldSettings;
    }

    /**
     * BP_Totem_C の UClass ポインタを遅延ロードしてキャッシュする。
     * @returns {NativePointer} BP_Totem_C の UClass ポインタ（失敗時は NULL）。
     */
    function getBpTotemClass() {
        if (cachedClasses.bpTotem.isNull() || core.isPendingKill(cachedClasses.bpTotem)) {
            cachedClasses.bpTotem = core.loadVanillaClass(VANILLA_PATHS.BP_Totem);
        }
        return cachedClasses.bpTotem;
    }

    /**
     * 16 バイト整列済み FTransform バッファへ Yaw 回転・座標・等倍スケールを書き込む。
     * @param {{x: number, y: number, z: number}} loc - ワールド座標。
     * @param {number} yawRad - Z 軸回転角（ラジアン）。
     */
    function writeTransformBuf(loc, yawRad) {
        var halfYaw = yawRad * 0.5;
        alignedTransformBuf.writeFloat(0.0);
        alignedTransformBuf.add(4).writeFloat(0.0);
        alignedTransformBuf.add(8).writeFloat(Math.sin(halfYaw));
        alignedTransformBuf.add(12).writeFloat(Math.cos(halfYaw));
        alignedTransformBuf.add(16).writeFloat(loc.x);
        alignedTransformBuf.add(20).writeFloat(loc.y);
        alignedTransformBuf.add(24).writeFloat(loc.z);
        alignedTransformBuf.add(28).writeFloat(0.0);
        alignedTransformBuf.add(32).writeFloat(1.0);
        alignedTransformBuf.add(36).writeFloat(1.0);
        alignedTransformBuf.add(40).writeFloat(1.0);
        alignedTransformBuf.add(44).writeFloat(0.0);
    }

    /**
     * 対象人間キャラクターが軍艦の密閉船室内（ADH_WarshipInteriorVolume）にいるか判定する。
     * ADH_HumanCharacter::OnPhysicsVolumeChanged（0xD61220）が更新する bInMainShipVolume（+0xE44）を参照し、
     * 開放甲板や陸上は 0（効果対象）、船室内部のみ 1（安全地帯）として扱う。
     * @param {NativePointer} humanPtr - 判定対象の ADH_HumanCharacter ポインタ。
     * @returns {boolean} 船室内部にいる場合は true。
     */
    function isHumanInShipCabin(humanPtr) {
        if (!humanPtr || humanPtr.isNull() || core.isPendingKill(humanPtr)) {
            return false;
        }
        try {
            return humanPtr.add(OFFSETS.ADH_HumanCharacter_bInMainShipVolume).readU8() !== 0;
        } catch (e) {
            return false;
        }
    }

    /**
     * 対象アクターが生存中の非傀儡探検家（ADH_HumanCharacter）か判定する。
     * コンソール召喚ダミー互換のため bIsDisconnected による除外は行わない。
     * @param {NativePointer} actorPtr - 判定対象アクターポインタ。
     * @returns {boolean} 生存中の非傀儡探検家であれば true。
     */
    function isLivingExplorer(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || core.isPendingKill(actorPtr)) {
            return false;
        }
        if (!core.isHumanAlive(actorPtr)) {
            return false;
        }
        if (actorPtr.add(OFFSETS.ADH_HumanCharacter_bIsDoppelganger).readU8() !== 0) {
            return false;
        }
        if ((ADH_HumanCharacter_IsThrall(actorPtr) & 1) !== 0) {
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
     * UGameplayStatics::GetAllActorsOfClass でワールド内の全 ADH_HumanCharacter を弱参照で定期収集する。
     * GameState::PlayerArray 外のコンソール召喚船員（bIsInactive/bIsABot や PlayerState=NULL）を補足する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @param {number} nowSec - 現在の UWorld::TimeSeconds。
     * @param {boolean} forceRefresh - 間隔を待たず即時再走査する場合は true。
     * @returns {NativePointer[]} 有効な ADH_HumanCharacter ポインタ一覧。
     */
    function refreshExtraHumanActors(worldPtr, nowSec, forceRefresh) {
        if (!worldPtr || worldPtr.isNull() || core.isPendingKill(worldPtr)) {
            cachedExtraHumanWeakRefs = [];
            return [];
        }
        var needScan = forceRefresh ||
            lastExtraHumanScanTime < 0.0 ||
            nowSec < lastExtraHumanScanTime ||
            (nowSec - lastExtraHumanScanTime) >= CONFIG.extraHumanScanIntervalSec;
        if (needScan) {
            lastExtraHumanScanTime = Number.isFinite(nowSec) ? nowSec : 0.0;
            var humanCls = core.getHumanClass();
            var nextRefs = [];
            if (!humanCls.isNull()) {
                actorsOutArrayBuf.writePointer(ptr(0));
                actorsOutArrayBuf.add(8).writeS32(0);
                actorsOutArrayBuf.add(12).writeS32(0);
                try {
                    UGameplayStatics_GetAllActorsOfClass(worldPtr, humanCls, actorsOutArrayBuf);
                    var dataPtr = actorsOutArrayBuf.readPointer();
                    var num = actorsOutArrayBuf.add(8).readS32();
                    if (!dataPtr.isNull() && num > 0) {
                        var capped = num > MAX_SCANNED_HUMAN_ACTORS ? MAX_SCANNED_HUMAN_ACTORS : num;
                        for (var i = 0; i < capped; i++) {
                            var actor = dataPtr.add(i * 8).readPointer();
                            var weak = makeWeakRef(actor);
                            if (weak) {
                                nextRefs.push(weak);
                            }
                        }
                    }
                } catch (e) {
                    nextRefs = [];
                } finally {
                    var allocatedData = actorsOutArrayBuf.readPointer();
                    if (!allocatedData.isNull()) {
                        try {
                            FMemory_Free(allocatedData);
                        } catch (eFree) {}
                    }
                    actorsOutArrayBuf.writePointer(ptr(0));
                    actorsOutArrayBuf.add(8).writeS32(0);
                    actorsOutArrayBuf.add(12).writeS32(0);
                }
            }
            cachedExtraHumanWeakRefs = nextRefs;
        }

        var resolved = [];
        for (var j = 0; j < cachedExtraHumanWeakRefs.length; j++) {
            var live = resolveWeakRef(cachedExtraHumanWeakRefs[j]);
            if (!live.isNull()) {
                resolved.push(live);
            }
        }
        return resolved;
    }

    /**
     * 実プレイヤー（PlayerArray）とコンソール召喚船員（PlayerArray 外）の双方から
     * 生存中の非傀儡探検家を重複なしで収集する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     * @param {boolean} forceRefreshExtra - ワールド内アクター走査を即時更新する場合は true。
     * @returns {Array<{human: NativePointer, hKey: string, inCabin: boolean, loc: {x: number, y: number, z: number}}>} 探検家配列。
     */
    function collectLivingExplorers(wt, forceRefreshExtra) {
        var result = [];
        var seen = new Set();

        /**
         * 候補人間アクターが生存非傀儡探検家であれば重複排除して追加する。
         * @param {NativePointer} humanPtr - 候補 ADH_HumanCharacter ポインタ。
         */
        function tryAddExplorer(humanPtr) {
            if (!humanPtr || humanPtr.isNull()) {
                return;
            }
            var hKey = humanPtr.toString();
            if (seen.has(hKey)) {
                return;
            }
            if (!isLivingExplorer(humanPtr)) {
                return;
            }
            var loc = core.getActorLocation(humanPtr);
            if (!loc) {
                return;
            }
            seen.add(hKey);
            result.push({
                human: humanPtr,
                hKey: hKey,
                inCabin: isHumanInShipCabin(humanPtr),
                loc: loc
            });
        }

        var allPS = core.getAllPlayerStates();
        for (var i = 0; i < allPS.length; i++) {
            var ps = allPS[i];
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
                continue;
            }
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                continue;
            }
            tryAddExplorer(core.getHumanFromPlayerState(ps));
        }

        if (wt && wt.world && !wt.world.isNull()) {
            var extraHumans = refreshExtraHumanActors(wt.world, wt.timeSeconds, forceRefreshExtra);
            for (var j = 0; j < extraHumans.length; j++) {
                tryAddExplorer(extraHumans[j]);
            }
        }

        return result;
    }

    /**
     * 詠唱時点の全生存人間キャラクター（探検家・傀儡・召喚船員含む）および軍艦の座標をアンカー配列として収集する。
     * 静的マップ全域配置の優先ソートおよび足元クリアランス検査に使用する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     * @param {NativePointer} warshipPtr - 現在の ADH_Warship ポインタ。
     * @returns {{anchors: Array<{x: number, y: number}>, humanLocs: Array<{x: number, y: number}>}} アンカー座標群。
     */
    function collectCastAnchorLocations(wt, warshipPtr) {
        var anchors = [];
        var humanLocs = [];
        var seen = new Set();

        /**
         * 生存人間キャラクターの XY 座標を重複排除して追加する。
         * @param {NativePointer} humanPtr - 候補 ADH_HumanCharacter ポインタ。
         */
        function tryAddHumanLoc(humanPtr) {
            if (!humanPtr || humanPtr.isNull()) {
                return;
            }
            var key = humanPtr.toString();
            if (seen.has(key) || !core.isHumanAlive(humanPtr)) {
                return;
            }
            var loc = core.getActorLocation(humanPtr);
            if (!loc) {
                return;
            }
            seen.add(key);
            var pt = { x: loc.x, y: loc.y };
            humanLocs.push(pt);
            anchors.push(pt);
        }

        var allPS = core.getAllPlayerStates();
        for (var i = 0; i < allPS.length; i++) {
            tryAddHumanLoc(core.getHumanFromPlayerState(allPS[i]));
        }
        if (wt && wt.world && !wt.world.isNull()) {
            var extraHumans = refreshExtraHumanActors(wt.world, wt.timeSeconds, true);
            for (var j = 0; j < extraHumans.length; j++) {
                tryAddHumanLoc(extraHumans[j]);
            }
        }
        if (warshipPtr && !warshipPtr.isNull() && !core.isPendingKill(warshipPtr)) {
            var shipLoc = core.getActorLocation(warshipPtr);
            if (shipLoc) {
                anchors.push({ x: shipLoc.x, y: shipLoc.y });
            }
        }
        return {
            anchors: anchors,
            humanLocs: humanLocs
        };
    }

    /**
     * 現在のワールドにおける軍艦（ADH_Warship）アクターを取得する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @returns {NativePointer} 有効な ADH_Warship ポインタ（未取得時は NULL）。
     */
    function getCurrentWarship(worldPtr) {
        try {
            var gs = core.getCurrentGameState();
            if (gs && !gs.isNull() && !core.isPendingKill(gs)) {
                var ship = gs.add(OFFSETS.ADH_GameState_Warship).readPointer();
                if (!ship.isNull() && !core.isPendingKill(ship)) {
                    return ship;
                }
            }
            if (worldPtr && !worldPtr.isNull() && !core.isPendingKill(worldPtr)) {
                var fromStatics = UDH_GameplayStatics_GetWarship(worldPtr);
                if (!fromStatics.isNull() && !core.isPendingKill(fromStatics)) {
                    return fromStatics;
                }
            }
        } catch (e) {}
        return ptr(0);
    }

    /**
     * ADH_WorldSettings からマップ全域の XY 範囲および上下トレース範囲を解決する。
     * 1) WorldSize (+0x538) / WorldCenterLocation (+0x544) が有効なら優先使用。
     * 2) 未設定時は OverheadBoundsVolume (+0x3E0 / +0x3F0) を解決して AActor::GetActorBounds を取得。
     * 3) いずれも取得不可時は軍艦・プレイヤー重心基準のフォールバック範囲を返す。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @param {Array<{x: number, y: number}>} anchors - フォールバック重心算出用アンカー座標配列。
     * @returns {{centerX: number, centerY: number, halfX: number, halfY: number, traceStartZ: number, traceEndZ: number, source: string}} マップ境界情報。
     */
    function resolveMapBounds(worldPtr, anchors) {
        var traceStartZ = CONFIG.fallbackTraceStartZ;
        var traceEndZ = CONFIG.fallbackTraceEndZ;

        if (worldPtr && !worldPtr.isNull() && !core.isPendingKill(worldPtr)) {
            try {
                var ws = UWorld_GetWorldSettings(worldPtr, 0, 0);
                var wsCls = getWorldSettingsClass();
                if (ws && !ws.isNull() && !core.isPendingKill(ws) && core.isA(ws, wsCls)) {
                    var cfgStartZ = ws.add(OFFSETS.ADH_WorldSettings_WorldMapTraceStartZ).readFloat();
                    var cfgEndZ = ws.add(OFFSETS.ADH_WorldSettings_WorldMapTraceEndZ).readFloat();
                    if (Number.isFinite(cfgStartZ) && Number.isFinite(cfgEndZ) &&
                        cfgStartZ > cfgEndZ + 500.0 && cfgStartZ >= 2000.0 && cfgStartZ <= 50000.0 &&
                        cfgEndZ >= -10000.0 && cfgEndZ <= 2000.0) {
                        traceStartZ = cfgStartZ;
                        traceEndZ = cfgEndZ;
                    }

                    // 1. WorldSize (+0x538) / WorldCenterLocation (+0x544) 優先
                    var wsSizeX = ws.add(OFFSETS.ADH_WorldSettings_WorldSize).readFloat();
                    var wsSizeY = ws.add(OFFSETS.ADH_WorldSettings_WorldSize + 4).readFloat();
                    var wsCenterX = ws.add(OFFSETS.ADH_WorldSettings_WorldCenterLocation).readFloat();
                    var wsCenterY = ws.add(OFFSETS.ADH_WorldSettings_WorldCenterLocation + 4).readFloat();
                    if (Number.isFinite(wsSizeX) && Number.isFinite(wsSizeY) &&
                        Number.isFinite(wsCenterX) && Number.isFinite(wsCenterY) &&
                        wsSizeX >= 10000.0 && wsSizeY >= 10000.0 &&
                        wsSizeX <= 250000.0 && wsSizeY <= 250000.0) {
                        return {
                            centerX: wsCenterX,
                            centerY: wsCenterY,
                            halfX: wsSizeX * 0.5,
                            halfY: wsSizeY * 0.5,
                            traceStartZ: traceStartZ,
                            traceEndZ: traceEndZ,
                            source: 'WorldSize'
                        };
                    }

                    // 2. OverheadBoundsVolume (+0x3E0 Weak / +0x3F0 SoftPath) -> GetActorBounds
                    var boundsVol = core.resolveWeakObject(ws.add(OFFSETS.ADH_WorldSettings_OverheadBoundsVolume));
                    if (boundsVol.isNull()) {
                        boundsVol = FSoftObjectPath_ResolveObject(ws.add(OFFSETS.ADH_WorldSettings_OverheadBoundsSoftPath));
                    }
                    if (boundsVol && !boundsVol.isNull() && !core.isPendingKill(boundsVol)) {
                        boundsOriginBuf.writeFloat(0.0);
                        boundsOriginBuf.add(4).writeFloat(0.0);
                        boundsOriginBuf.add(8).writeFloat(0.0);
                        boundsExtentBuf.writeFloat(0.0);
                        boundsExtentBuf.add(4).writeFloat(0.0);
                        boundsExtentBuf.add(8).writeFloat(0.0);
                        AActor_GetActorBounds(boundsVol, 0, boundsOriginBuf, boundsExtentBuf, 0);
                        var ox = boundsOriginBuf.readFloat();
                        var oy = boundsOriginBuf.add(4).readFloat();
                        var ex = boundsExtentBuf.readFloat();
                        var ey = boundsExtentBuf.add(4).readFloat();
                        if (Number.isFinite(ox) && Number.isFinite(oy) &&
                            Number.isFinite(ex) && Number.isFinite(ey) &&
                            ex >= 5000.0 && ey >= 5000.0 &&
                            ex <= 150000.0 && ey <= 150000.0) {
                            return {
                                centerX: ox,
                                centerY: oy,
                                halfX: ex,
                                halfY: ey,
                                traceStartZ: traceStartZ,
                                traceEndZ: traceEndZ,
                                source: 'OverheadBoundsVolume'
                            };
                        }
                    }
                }
            } catch (e) {}
        }

        // 3. フォールバック: 軍艦・プレイヤー重心基準
        var fbX = 0.0;
        var fbY = 0.0;
        if (anchors && anchors.length > 0) {
            for (var i = 0; i < anchors.length; i++) {
                fbX += anchors[i].x;
                fbY += anchors[i].y;
            }
            fbX /= anchors.length;
            fbY /= anchors.length;
        }
        return {
            centerX: fbX,
            centerY: fbY,
            halfX: CONFIG.fallbackHalfExtentUU,
            halfY: CONFIG.fallbackHalfExtentUU,
            traceStartZ: traceStartZ,
            traceEndZ: traceEndZ,
            source: 'AnchorFallback'
        };
    }

    /**
     * マップ境界全体へ 2000 UU セル・±250 UU ジッター（隣接 1500〜2500 UU）の候補点を一括生成し、
     * 最寄り生存プレイヤー・軍艦からの距離昇順（内側から全域へ放射展開）に並べ替える。
     * @param {{centerX: number, centerY: number, halfX: number, halfY: number}} bounds - マップ XY 境界。
     * @param {Array<{x: number, y: number}>} anchors - 距離ソート基準となるプレイヤー・軍艦座標群。
     * @returns {Array<{x: number, y: number, distSq: number}>} ソート済み 1 回限り候補配列。
     */
    function buildStaticMapTotemCandidates(bounds, anchors) {
        var cell = CONFIG.totemGridCellSizeUU;
        var jitter = CONFIG.totemGridJitterUU;
        var minX = bounds.centerX - bounds.halfX + cell * 0.5;
        var maxX = bounds.centerX + bounds.halfX - cell * 0.5;
        var minY = bounds.centerY - bounds.halfY + cell * 0.5;
        var maxY = bounds.centerY + bounds.halfY - cell * 0.5;
        var hasAnchors = anchors && anchors.length > 0;

        var candidates = [];
        for (var gx = minX; gx <= maxX; gx += cell) {
            for (var gy = minY; gy <= maxY; gy += cell) {
                var cx = gx + (Math.random() * 2.0 - 1.0) * jitter;
                var cy = gy + (Math.random() * 2.0 - 1.0) * jitter;
                var minDistSq = 0.0;
                if (hasAnchors) {
                    minDistSq = Infinity;
                    for (var a = 0; a < anchors.length; a++) {
                        var dx = cx - anchors[a].x;
                        var dy = cy - anchors[a].y;
                        var dSq = dx * dx + dy * dy;
                        if (dSq < minDistSq) {
                            minDistSq = dSq;
                        }
                    }
                } else {
                    var cdx = cx - bounds.centerX;
                    var cdy = cy - bounds.centerY;
                    minDistSq = cdx * cdx + cdy * cdy;
                }
                candidates.push({
                    x: cx,
                    y: cy,
                    distSq: minDistSq
                });
            }
        }

        candidates.sort(function (lhs, rhs) {
            return lhs.distSq - rhs.distSq;
        });
        return candidates;
    }

    /**
     * オブジェクトが舷梯（Gangway）関連かキャッシュ付きで判定する。
     * @param {NativePointer} objPtr - 検査対象の UObject ポインタ。
     * @param {boolean} isComp - コンポーネント検査時は true。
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
     * レイキャスト衝突先が軍艦または舷梯に属するか判定する。
     * @param {NativePointer} actorPtr - ヒットした AActor ポインタ。
     * @param {NativePointer} compPtr - ヒットした UPrimitiveComponent ポインタ。
     * @param {NativePointer} warshipPtr - 現在の ADH_Warship ポインタ。
     * @returns {boolean} 軍艦・舷梯へのヒットであれば true。
     */
    function isShipOrGangwayHit(actorPtr, compPtr, warshipPtr) {
        var shipCls = getWarshipClass();
        var cur = actorPtr;
        for (var hop = 0; hop < 4 && cur && !cur.isNull(); hop++) {
            if (!warshipPtr.isNull() && cur.equals(warshipPtr)) {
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
                    if ((!warshipPtr.isNull() && compOwner.equals(warshipPtr)) || core.isA(compOwner, shipCls)) {
                        return true;
                    }
                }
            } catch (e2) {}
        }
        return false;
    }

    /**
     * ワールドの海洋ボリューム（ADH_PhysicsVolume）上面 Z 座標を取得・キャッシュする。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @returns {number|null} 海面 Z 座標（取得不可時は null）。
     */
    function getOceanSurfaceZ(worldPtr) {
        if (cachedOceanSurfaceZ !== null) {
            return cachedOceanSurfaceZ;
        }
        if (!worldPtr || worldPtr.isNull() || core.isPendingKill(worldPtr)) {
            return null;
        }
        try {
            var oceanVol = UDH_GameplayStatics_GetOceanVolume(worldPtr);
            if (!oceanVol || oceanVol.isNull() || core.isPendingKill(oceanVol)) {
                return null;
            }
            boundsOriginBuf.writeFloat(0.0);
            boundsOriginBuf.add(4).writeFloat(0.0);
            boundsOriginBuf.add(8).writeFloat(0.0);
            boundsExtentBuf.writeFloat(0.0);
            boundsExtentBuf.add(4).writeFloat(0.0);
            boundsExtentBuf.add(8).writeFloat(0.0);
            AActor_GetActorBounds(oceanVol, 0, boundsOriginBuf, boundsExtentBuf, 0);
            var oz = boundsOriginBuf.add(8).readFloat();
            var ez = boundsExtentBuf.add(8).readFloat();
            if (Number.isFinite(oz) && Number.isFinite(ez) && ez > 1.0) {
                cachedOceanSurfaceZ = oz + ez;
                return cachedOceanSurfaceZ;
            }
        } catch (e) {}
        return null;
    }

    /**
     * 指定 XY 座標へマップ全体の上下範囲で地形レイキャストを行い、偽トーテム設置に適した地上座標を返す。
     * 急斜面・船体/舷梯上・水面下・埋まりヒットを除外する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @param {number} px - 探索ワールド X。
     * @param {number} py - 探索ワールド Y。
     * @param {number} traceStartZ - レイ開始高度 Z。
     * @param {number} traceEndZ - レイ終端高度 Z。
     * @param {NativePointer} warshipPtr - 現在の ADH_Warship ポインタ。
     * @param {number|null} oceanSurfaceZ - 海洋水面 Z 座標。
     * @returns {{x: number, y: number, z: number}|null} 接地座標（不適時は null）。
     */
    function traceGroundPointForTotem(worldPtr, px, py, traceStartZ, traceEndZ, warshipPtr, oceanSurfaceZ) {
        try {
            traceStartBuf.writeFloat(px);
            traceStartBuf.add(4).writeFloat(py);
            traceStartBuf.add(8).writeFloat(traceStartZ);
            traceEndBuf.writeFloat(px);
            traceEndBuf.add(4).writeFloat(py);
            traceEndBuf.add(8).writeFloat(traceEndZ);
            traceHitBuf.writeByteArray(zeroHitBytes);

            FCollisionQueryParams_Ctor(queryParamsBuf, 0, ptr(0), 0, ptr(0));
            var hitOk = UWorld_LineTraceSingleByChannel(
                worldPtr,
                traceHitBuf,
                traceStartBuf,
                traceEndBuf,
                COLLISION_CHANNEL_WORLD_STATIC,
                queryParamsBuf,
                defaultResponseParamPtr
            );
            if ((hitOk & 1) === 0) {
                return null;
            }
            var hitFlags = traceHitBuf.add(OFFSETS.FHitResult_Flags).readU8();
            // bStartPenetrating（bit 1）の場合は埋まり配置を避けて却下
            if ((hitFlags & 2) !== 0) {
                return null;
            }
            var normZ = traceHitBuf.add(OFFSETS.FHitResult_ImpactNormal + 8).readFloat();
            if (!Number.isFinite(normZ) || normZ < CONFIG.totemMinFloorNormalZ) {
                return null;
            }
            var hx = traceHitBuf.add(OFFSETS.FHitResult_ImpactPoint).readFloat();
            var hy = traceHitBuf.add(OFFSETS.FHitResult_ImpactPoint + 4).readFloat();
            var hz = traceHitBuf.add(OFFSETS.FHitResult_ImpactPoint + 8).readFloat();
            if (!Number.isFinite(hx) || !Number.isFinite(hy) || !Number.isFinite(hz)) {
                return null;
            }
            if (oceanSurfaceZ !== null && hz < oceanSurfaceZ + CONFIG.totemWaterClearanceUU) {
                return null;
            }
            var hitActor = core.resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Actor));
            var hitComp = core.resolveWeakObject(traceHitBuf.add(OFFSETS.FHitResult_Component));
            if (isShipOrGangwayHit(hitActor, hitComp, warshipPtr)) {
                return null;
            }
            return { x: hx, y: hy, z: hz };
        } catch (e) {
            return null;
        }
    }

    /**
     * 単一のクライアント調理済み複製 VFX アクター（BP_HellManifestVFX_C）を原点へスポーンする。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @returns {{ptr: NativePointer, index: number, serial: number}|null} VFX アクターの弱参照（失敗時は null）。
     */
    function spawnHellVfxActor(worldPtr) {
        var vfxClass = core.synthesizeOrGetReplicatedActorClass(VFX_ACTOR_SPEC.packagePath, VFX_ACTOR_SPEC.className);
        if (!vfxClass || vfxClass.isNull()) {
            core.log('[TS_HellManifest] VFX クラス合成失敗: ' + VFX_ACTOR_SPEC.className);
            return null;
        }
        var origin = { x: 0.0, y: 0.0, z: 0.0 };
        try {
            writeTransformBuf(origin, 0.0);
            var vfxActor = UGameplayStatics_BeginDeferredActorSpawnFromClass(
                worldPtr,
                vfxClass,
                alignedTransformBuf,
                1, // ESpawnActorCollisionHandlingMethod::AlwaysSpawn
                ptr(0)
            );
            if (!vfxActor || vfxActor.isNull() || core.isPendingKill(vfxActor)) {
                return null;
            }
            // CDO 由来の複製フラグ（bReplicates=1, bAlwaysRelevant=1）をインスタンス上でも担保する
            var f58 = vfxActor.add(BASE_OFFSETS.AActor_NetFlags58).readU8();
            vfxActor.add(BASE_OFFSETS.AActor_NetFlags58).writeU8(((f58 | 0x08) & ~0x30) & 0xFF);
            var f59 = vfxActor.add(BASE_OFFSETS.AActor_NetFlags59).readU8();
            vfxActor.add(BASE_OFFSETS.AActor_NetFlags59).writeU8(((f59 | 0x01) & ~0x80) & 0xFF);
            var f5B = vfxActor.add(BASE_OFFSETS.AActor_NetFlags5B).readU8();
            vfxActor.add(BASE_OFFSETS.AActor_NetFlags5B).writeU8((f5B | 0x01) & 0xFF);
            vfxActor.add(BASE_OFFSETS.AActor_RemoteRole).writeU8(1);

            core.attachDefaultSceneRoot(vfxActor, origin);
            UGameplayStatics_FinishSpawningActor(vfxActor, alignedTransformBuf);

            locVecBuf.writeFloat(0.0);
            locVecBuf.add(4).writeFloat(0.0);
            locVecBuf.add(8).writeFloat(0.0);
            traceHitBuf.writeByteArray(zeroHitBytes);
            AActor_K2_SetActorLocation(vfxActor, locVecBuf, 0, traceHitBuf, 1);
            AActor_ForceNetUpdate(vfxActor);
            return makeWeakRef(vfxActor);
        } catch (e) {
            core.log('[TS_HellManifest] VFX スポーン例外: ' + e.message);
            return null;
        }
    }

    /**
     * 破壊可能・非カウント・破片無し・統計無しの偽 BP_Totem_C を指定地上座標へ 1 本スポーンする。
     * Instigator = NULL とすることで BeginPlay（0xE609C0）および BreakApart（0xE62570）が
     * AddTotem / RemoveTotem / AddOwnedTotem / RemoveOwnedTotem を完全にスキップする。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @param {NativePointer} totemCls - BP_Totem_C の UClass ポインタ。
     * @param {{x: number, y: number, z: number}} pt - 接地ワールド座標。
     * @returns {{key: string, weakRef: {ptr: NativePointer, index: number, serial: number}, x: number, y: number, z: number}|null} 生成レコード。
     */
    function spawnSingleFakeTotem(worldPtr, totemCls, pt) {
        try {
            var yawRad = Math.random() * Math.PI * 2.0;
            writeTransformBuf(pt, yawRad);
            var totem = UGameplayStatics_BeginDeferredActorSpawnFromClass(
                worldPtr,
                totemCls,
                alignedTransformBuf,
                1, // ESpawnActorCollisionHandlingMethod::AlwaysSpawn
                ptr(0)
            );
            if (!totem || totem.isNull() || core.isPendingKill(totem)) {
                return null;
            }

            // FinishSpawningActor（BeginPlay）前に非カウント・破片無し・統計無し・通常破壊可能状態を設定
            totem.add(OFFSETS.AActor_Instigator).writePointer(ptr(0));
            totem.add(OFFSETS.ADH_DestructibleActor_bCompletelyDestroy).writeU8(1);
            totem.add(OFFSETS.ADH_DestructibleActor_DamageStat).writeU8(0);
            totem.add(OFFSETS.ADH_DestructibleActor_DestructionStat).writeU8(0);

            // Fragments（FDestructibleFragment は POD）を空にして DormantFragments 事前生成・無限ドロップを防止
            var fragArrPtr = totem.add(OFFSETS.ADH_DestructibleActor_Fragments);
            var oldFragData = fragArrPtr.readPointer();
            if (!oldFragData.isNull()) {
                FMemory_Free(oldFragData);
            }
            fragArrPtr.writePointer(ptr(0));
            fragArrPtr.add(8).writeS32(0);
            fragArrPtr.add(12).writeS32(0);

            // 通常耐久値の破壊可能トーテムを維持しつつ、個別の正気度ドレインのみ 0 化（全域制御へ統一）
            AActor_SetCanBeDamaged(totem, 1);
            totem.add(OFFSETS.ADH_ThrallTotem_MaxSanityDrainRate).writeFloat(0.0);
            totem.add(OFFSETS.ADH_ThrallTotem_SanityDrainRampUpRate).writeFloat(0.0);

            UGameplayStatics_FinishSpawningActor(totem, alignedTransformBuf);
            AActor_ForceNetUpdate(totem);

            var weakRef = makeWeakRef(totem);
            if (!weakRef) {
                return null;
            }
            var key = totem.toString();
            var rec = {
                key: key,
                weakRef: weakRef,
                x: pt.x,
                y: pt.y,
                z: pt.z
            };
            trackedHellTotems.set(key, rec);
            return rec;
        } catch (e) {
            return null;
        }
    }

    /**
     * 候補 XY 座標が既配置偽トーテム（最小間隔 1500 UU）および人間足元（200 UU）と干渉していないか判定する。
     * @param {number} cx - 候補 X。
     * @param {number} cy - 候補 Y。
     * @param {Array<{x: number, y: number}>} placedCoords - 既配置偽トーテム座標一覧。
     * @param {Array<{x: number, y: number}>} humanLocs - 詠唱時点の生存人間座標一覧。
     * @returns {boolean} 配置可能であれば true。
     */
    function isStaticTotemCandidateClear(cx, cy, placedCoords, humanLocs) {
        var minTotemDistSq = CONFIG.totemMinSpacingUU * CONFIG.totemMinSpacingUU;
        for (var i = 0; i < placedCoords.length; i++) {
            var dx = cx - placedCoords[i].x;
            var dy = cy - placedCoords[i].y;
            if (dx * dx + dy * dy < minTotemDistSq) {
                return false;
            }
        }
        var minPlayerDistSq = CONFIG.totemPlayerClearanceUU * CONFIG.totemPlayerClearanceUU;
        for (var j = 0; j < humanLocs.length; j++) {
            var pdx = cx - humanLocs[j].x;
            var pdy = cy - humanLocs[j].y;
            if (pdx * pdx + pdy * pdy < minPlayerDistSq) {
                return false;
            }
        }
        return true;
    }

    /**
     * 1 回限りの静的マップ全域トーテム配置キューを 1 Tick あたりの上限内で分散消化する。
     * 候補枯渇または上限（200 本）到達で完了し、以降の動的再湧き・遠方回収は一切行わない。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function drainStaticTotemSpawnQueue(wt) {
        if (!activeHellCast || activeHellCast.staticSpawnDone || !wt || wt.world.isNull()) {
            return;
        }
        var cast = activeHellCast;
        var candidates = cast.spawnCandidates;
        if (!candidates || cast.candidateCursor >= candidates.length || cast.spawnedTotal >= CONFIG.totemMaxStaticCap) {
            cast.staticSpawnDone = true;
            cast.spawnCandidates = [];
            return;
        }

        var totemCls = getBpTotemClass();
        if (!totemCls || totemCls.isNull()) {
            cast.staticSpawnDone = true;
            cast.spawnCandidates = [];
            return;
        }

        var warshipPtr = getCurrentWarship(wt.world);
        var oceanSurfaceZ = getOceanSurfaceZ(wt.world);
        var tracesThisTick = 0;
        var spawnsThisTick = 0;

        while (cast.candidateCursor < candidates.length &&
            cast.spawnedTotal < CONFIG.totemMaxStaticCap &&
            spawnsThisTick < CONFIG.totemMaxSpawnsPerTick &&
            tracesThisTick < CONFIG.totemMaxTracesPerTick) {
            var cand = candidates[cast.candidateCursor];
            cast.candidateCursor++;

            if (!isStaticTotemCandidateClear(cand.x, cand.y, cast.placedCoords, cast.castHumanLocs)) {
                continue;
            }
            tracesThisTick++;
            var pt = traceGroundPointForTotem(
                wt.world,
                cand.x,
                cand.y,
                cast.mapBounds.traceStartZ,
                cast.mapBounds.traceEndZ,
                warshipPtr,
                oceanSurfaceZ
            );
            if (!pt) {
                continue;
            }
            var rec = spawnSingleFakeTotem(wt.world, totemCls, pt);
            if (rec) {
                cast.placedCoords.push({ x: pt.x, y: pt.y });
                cast.spawnedTotal++;
                spawnsThisTick++;
            }
        }

        if (cast.candidateCursor >= candidates.length || cast.spawnedTotal >= CONFIG.totemMaxStaticCap) {
            cast.staticSpawnDone = true;
            cast.spawnCandidates = [];
            core.log('[TS_HellManifest] 静的マップ全域トーテム配置完了 配置数=' + cast.spawnedTotal +
                '/' + CONFIG.totemMaxStaticCap + ' 境界=' + cast.mapBounds.source);
        }
    }

    /**
     * 錯乱（TS_HellManifest_C）の UClass ポインタをキャッシュまたは基盤から取得する。
     * @returns {NativePointer} 有効な TS_HellManifest_C の UClass ポインタ（未解決時は NULL）。
     */
    function resolveHellSpellClass() {
        if (lastSpellClassPtr && !lastSpellClassPtr.isNull() && !core.isPendingKill(lastSpellClassPtr)) {
            return lastSpellClassPtr;
        }
        var fromCore = core.getSynthesizedSpellClass(SPELL_SPEC.className);
        if (fromCore && !fromCore.isNull() && !core.isPendingKill(fromCore)) {
            lastSpellClassPtr = fromCore;
            return fromCore;
        }
        return ptr(0);
    }

    /**
     * ADH_GameStateBase::ActiveSpells（+0x338）に残留した錯乱エントリを検出し、
     * バニラ OnSpellExpired 経由で安全に除去して全クライアントへ即時レプリケーションする。
     * @param {NativePointer} [gameStatePtr] - 対象 ADH_GameStateBase ポインタ。
     * @returns {number} 除去した残留エントリ数。
     */
    function sweepStaleGameStateActiveSpells(gameStatePtr) {
        var spellCls = resolveHellSpellClass();
        if (spellCls.isNull()) {
            return 0;
        }
        var removed = core.removeSpellClassFromGameStateActiveSpells(spellCls, gameStatePtr);
        if (removed > 0) {
            core.log('[TS_HellManifest] 残留 GameState::ActiveSpells をクリーンアップ 削除件数=' + removed);
        }
        return removed;
    }

    /**
     * 指定アクターが遅延破棄待機中の BP_HellManifestVFX_C キュー（pendingVfxDestroys）に
     * 登録されているか弱参照解決結果で判定する。
     * @param {NativePointer} actorPtr - 検査対象の AActor ポインタ。
     * @returns {boolean} 待機キュー内に一致する有効エントリがあれば true。
     */
    function isActorInPendingVfxDestroys(actorPtr) {
        if (!actorPtr || actorPtr.isNull()) {
            return false;
        }
        for (var i = 0; i < pendingVfxDestroys.length; i++) {
            var item = pendingVfxDestroys[i];
            if (!item || !item.weakRef) {
                continue;
            }
            var livePending = resolveWeakRef(item.weakRef);
            if (!livePending.isNull() && livePending.equals(actorPtr)) {
                return true;
            }
        }
        return false;
    }

    /**
     * 終了した錯乱の複製 VFX アクター（BP_HellManifestVFX_C）を即時破棄せず、
     * クライアント側の滑らかなフェードアウト完了後に破棄するため遅延破棄キューへ登録する。
     * @param {{world: NativePointer, timeSeconds: number}|null} wt - 現在のワールドと経過秒。
     * @param {{ptr: NativePointer, index: number, serial: number}|null} vfxWeakRef - 対象 VFX アクター弱参照。
     * @returns {boolean} 有効な遅延破棄予約を追加（または既に登録済み）した場合は true。
     */
    function scheduleDelayedVfxDestroy(wt, vfxWeakRef) {
        if (!wt || !wt.world || wt.world.isNull() || core.isPendingKill(wt.world) || !vfxWeakRef) {
            return false;
        }
        var liveVfx = resolveWeakRef(vfxWeakRef);
        if (liveVfx.isNull()) {
            return false;
        }
        if (isActorInPendingVfxDestroys(liveVfx)) {
            return true;
        }
        var worldWeakRef = makeWeakRef(wt.world);
        if (!worldWeakRef) {
            return false;
        }
        var nowSec = Number.isFinite(wt.timeSeconds) ? wt.timeSeconds : 0.0;
        pendingVfxDestroys.push({
            weakRef: vfxWeakRef,
            worldRef: worldWeakRef,
            destroyAt: nowSec + CONFIG.vfxPostExpireDestroyDelaySec
        });
        return true;
    }

    /**
     * 効果終了後の遅延 VFX 破棄キュー（pendingVfxDestroys）を UWorld::TimeSeconds 基準で消化する。
     * 弱参照の SerialNumber 検証および生成元 UWorld 一致確認により UAF・異ワールド誤破棄を防ぐ。
     * @param {{world: NativePointer, timeSeconds: number}|null} wt - 現在のワールドと経過秒。
     * @param {boolean} [forceAll] - true の場合は待機期限に関わらず全件を即時破棄する（再詠唱前の一掃用）。
     * @returns {number} 今回破棄した VFX アクター数。
     */
    function drainPendingVfxDestroys(wt, forceAll) {
        if (pendingVfxDestroys.length === 0) {
            return 0;
        }
        if (!wt || !wt.world || wt.world.isNull() || core.isPendingKill(wt.world)) {
            if (forceAll) {
                pendingVfxDestroys = [];
            }
            return 0;
        }
        var nowSec = Number.isFinite(wt.timeSeconds) ? wt.timeSeconds : 0.0;
        var destroyedCount = 0;
        var remaining = [];
        for (var i = 0; i < pendingVfxDestroys.length; i++) {
            var item = pendingVfxDestroys[i];
            if (!item || !item.weakRef || !item.worldRef) {
                continue;
            }
            var itemWorld = resolveWeakRef(item.worldRef);
            if (itemWorld.isNull() || !itemWorld.equals(wt.world)) {
                continue;
            }
            var liveVfx = resolveWeakRef(item.weakRef);
            if (liveVfx.isNull()) {
                continue;
            }
            if (forceAll || nowSec >= item.destroyAt) {
                try {
                    UWorld_DestroyActor(wt.world, liveVfx, 0, 1);
                    destroyedCount++;
                } catch (eDestroyVfx) {}
            } else {
                remaining.push(item);
            }
        }
        pendingVfxDestroys = remaining;
        return destroyedCount;
    }

    /**
     * ワールド内に残存する BP_HellManifestVFX_C アクターを走査して孤立・重複アクターを破棄する。
     * includePending=false（既定）時は現在稼働中またはフェードアウト待機中（pendingVfxDestroys）の
     * VFX アクターを保護し、includePending=true 時のみ新規詠唱前の一掃として全件破棄する。
     * @param {NativePointer} worldPtr - 現在の UWorld ポインタ。
     * @param {boolean} [includePending] - true の場合は待機中 VFX も含め全件破棄する。
     */
    function destroyRemainingHellVfxActors(worldPtr, includePending) {
        if (!worldPtr || worldPtr.isNull() || core.isPendingKill(worldPtr)) {
            return;
        }
        var vfxClass = core.synthesizeOrGetReplicatedActorClass(VFX_ACTOR_SPEC.packagePath, VFX_ACTOR_SPEC.className);
        if (!vfxClass || vfxClass.isNull() || core.isPendingKill(vfxClass)) {
            return;
        }
        var activeVfx = (!includePending && activeHellCast && activeHellCast.vfxWeakRef)
            ? resolveWeakRef(activeHellCast.vfxWeakRef)
            : ptr(0);
        actorsOutArrayBuf.writePointer(ptr(0));
        actorsOutArrayBuf.add(8).writeS32(0);
        actorsOutArrayBuf.add(12).writeS32(0);
        try {
            UGameplayStatics_GetAllActorsOfClass(worldPtr, vfxClass, actorsOutArrayBuf);
            var dataPtr = actorsOutArrayBuf.readPointer();
            var num = actorsOutArrayBuf.add(8).readS32();
            if (!dataPtr.isNull() && num > 0) {
                var capped = num > 32 ? 32 : num;
                for (var i = 0; i < capped; i++) {
                    var actor = dataPtr.add(i * 8).readPointer();
                    if (actor.isNull() || core.isPendingKill(actor)) {
                        continue;
                    }
                    if (!includePending) {
                        if (!activeVfx.isNull() && actor.equals(activeVfx)) {
                            continue;
                        }
                        if (isActorInPendingVfxDestroys(actor)) {
                            continue;
                        }
                    }
                    try {
                        UWorld_DestroyActor(worldPtr, actor, 0, 1);
                    } catch (eDestroyVfx) {}
                }
            }
        } catch (eScan) {
        } finally {
            var allocatedData = actorsOutArrayBuf.readPointer();
            if (!allocatedData.isNull()) {
                try {
                    FMemory_Free(allocatedData);
                } catch (eFree) {}
            }
            actorsOutArrayBuf.writePointer(ptr(0));
            actorsOutArrayBuf.add(8).writeS32(0);
            actorsOutArrayBuf.add(12).writeS32(0);
        }
    }

    /**
     * 予約体力（CurrentReservedHealth）を差し引いた現在の実効最大体力を算出する。
     * @param {NativePointer} humanPtr - 対象 ADH_HumanCharacter ポインタ。
     * @param {number} fallbackHp - 最大体力取得失敗時のフォールバック値。
     * @returns {number} 実効最大体力。
     */
    function computeEffectiveMaxHealth(humanPtr, fallbackHp) {
        var maxHp = humanPtr.add(OFFSETS.ADH_Character_MaximumHealth).readFloat();
        var resHp = humanPtr.add(OFFSETS.ADH_Character_CurrentReservedHealth).readFloat();
        if (Number.isFinite(maxHp) && maxHp > 1.0) {
            var reserved = (Number.isFinite(resHp) && resHp > 0.0) ? resHp : 0.0;
            var eff = maxHp - reserved;
            if (Number.isFinite(eff) && eff > 0.0) {
                return eff;
            }
        }
        return fallbackHp;
    }

    /**
     * 極小 HP ナッジ済み（revert 待ち）のキャラクターについて、実ダメージや外部回復が無ければ元値へ戻す。
     * マイナス方向ナッジ時は自然回復による部分的な増加を許容し、プラス方向ナッジ時は無変動時のみ元値へ戻す。
     * @param {NativePointer} liveHuman - 生存中の ADH_HumanCharacter ポインタ。
     * @param {{origVal: number, delta: number, nudgedVal: number}} item - 再同期タスク情報。
     */
    function revertHealthResyncIfUnchanged(liveHuman, item) {
        var liveCur = liveHuman.add(OFFSETS.ADH_Character_CurrentHealth).readFloat();
        if (!Number.isFinite(liveCur) || !Number.isFinite(item.origVal) || !Number.isFinite(item.nudgedVal)) {
            return;
        }
        if (item.delta < 0.0) {
            if (liveCur >= item.nudgedVal - 0.001 && liveCur <= item.origVal + 0.001) {
                var effectiveMax = computeEffectiveMaxHealth(liveHuman, item.origVal);
                var restoreHp = Math.min(effectiveMax, item.origVal);
                if (Number.isFinite(restoreHp) && restoreHp > 0.0) {
                    liveHuman.add(OFFSETS.ADH_Character_CurrentHealth).writeFloat(restoreHp);
                    AActor_ForceNetUpdate(liveHuman);
                }
            }
        } else if (item.delta > 0.0) {
            if (Math.abs(liveCur - item.nudgedVal) < 0.002) {
                liveHuman.add(OFFSETS.ADH_Character_CurrentHealth).writeFloat(item.origVal);
                AActor_ForceNetUpdate(liveHuman);
            }
        }
    }

    /**
     * 正気度状態が反転する探検家について、待機中の HP 再同期タスクを安全に取り消す。
     * 既に極小ナッジ済み（revert 待ち）であれば実ダメージ未発生を確認して即座に元値へ戻す。
     * @param {NativePointer} humanPtr - 対象 ADH_HumanCharacter ポインタ。
     */
    function cancelPendingHealthResync(humanPtr) {
        if (!humanPtr || humanPtr.isNull()) {
            return;
        }
        var hKey = humanPtr.toString();
        var item = pendingHealthResyncs.get(hKey);
        if (!item) {
            return;
        }
        pendingHealthResyncs.delete(hKey);
        if (item.phase === 'revert' && item.weakRef) {
            var liveHuman = resolveWeakRef(item.weakRef);
            if (!liveHuman.isNull() && core.isHumanAlive(liveHuman)) {
                try {
                    revertHealthResyncIfUnchanged(liveHuman, item);
                } catch (eRevert) {}
            }
        }
    }

    /**
     * 正気度の双方向遷移（1.0->0.0 低下 / 0.0->1.0 復元）直後にバニラクライアントの
     * OnRep_CurrentHealth を確実に発火させるための極小 CurrentHealth 再同期タスクを予約する。
     * Pure-PAK クライアントでも同一レプリケーションバンチで HP HUD の隠蔽・復帰を一致させる。
     * @param {NativePointer} humanPtr - 対象 ADH_HumanCharacter ポインタ。
     * @param {number} nowSec - 現在の UWorld::TimeSeconds。
     * @param {boolean} expectInsane - 正気度 0 低下時の隠蔽同期なら true、1.0 復帰時の復元同期なら false。
     */
    function scheduleHealthResync(humanPtr, nowSec, expectInsane) {
        if (!humanPtr || humanPtr.isNull() || !core.isHumanAlive(humanPtr)) {
            return;
        }
        var hKey = humanPtr.toString();
        var expectInsaneFlag = Boolean(expectInsane);
        var existing = pendingHealthResyncs.get(hKey);
        if (existing) {
            if (existing.phase === 'revert' && existing.expectInsane === expectInsaneFlag) {
                return;
            }
            if (existing.expectInsane !== expectInsaneFlag) {
                cancelPendingHealthResync(humanPtr);
            }
        }
        var weakRef = makeWeakRef(humanPtr);
        if (!weakRef) {
            return;
        }
        var baseSec = Number.isFinite(nowSec) ? nowSec : 0.0;
        pendingHealthResyncs.set(hKey, {
            weakRef: weakRef,
            phase: 'nudge',
            runAt: baseSec + CONFIG.healthResyncNudgeDelaySec,
            expectInsane: expectInsaneFlag,
            origVal: 0.0,
            delta: 0.0,
            nudgedVal: 0.0
        });
    }

    /**
     * 予約済みの CurrentHealth 双方向極小再同期タスク（nudge -> revert）をゲームスレッドで消化する。
     * nudge 時は正気度と現在の船室/発動状態の双方が expectInsane と一致することを検証する。
     * @param {{world: NativePointer, timeSeconds: number}|null} wt - 現在のワールドと経過秒。
     */
    function drainPendingHealthResyncs(wt) {
        if (pendingHealthResyncs.size === 0 || !wt || !wt.world || wt.world.isNull()) {
            return;
        }
        var nowSec = Number.isFinite(wt.timeSeconds) ? wt.timeSeconds : 0.0;
        var entries = Array.from(pendingHealthResyncs.entries());
        for (var i = 0; i < entries.length; i++) {
            var hKey = entries[i][0];
            var item = entries[i][1];
            if (!item || !item.weakRef) {
                pendingHealthResyncs.delete(hKey);
                continue;
            }
            if (nowSec < item.runAt) {
                continue;
            }
            var liveHuman = resolveWeakRef(item.weakRef);
            if (liveHuman.isNull() || !core.isHumanAlive(liveHuman)) {
                pendingHealthResyncs.delete(hKey);
                continue;
            }
            try {
                if (item.phase === 'nudge') {
                    var curSanity = liveHuman.add(OFFSETS.ADH_HumanCharacter_CurrentSanity).readFloat();
                    var sanityMatches = item.expectInsane ? (curSanity < 0.999) : (curSanity >= 0.999);
                    var stateMatches = item.expectInsane
                        ? (activeHellCast !== null && !isHumanInShipCabin(liveHuman))
                        : (activeHellCast === null || isHumanInShipCabin(liveHuman) || !isLivingExplorer(liveHuman));
                    if (!Number.isFinite(curSanity) || !sanityMatches || !stateMatches) {
                        pendingHealthResyncs.delete(hKey);
                        continue;
                    }
                    var curHp = liveHuman.add(OFFSETS.ADH_Character_CurrentHealth).readFloat();
                    if (!Number.isFinite(curHp) || curHp <= 0.05) {
                        pendingHealthResyncs.delete(hKey);
                        continue;
                    }
                    var effectiveMax = computeEffectiveMaxHealth(liveHuman, curHp);
                    var delta = (curHp >= effectiveMax - CONFIG.healthResyncNudgeDelta && curHp > 0.5)
                        ? -CONFIG.healthResyncNudgeDelta
                        : CONFIG.healthResyncNudgeDelta;
                    var nudgedVal = curHp + delta;
                    liveHuman.add(OFFSETS.ADH_Character_CurrentHealth).writeFloat(nudgedVal);
                    AActor_ForceNetUpdate(liveHuman);
                    item.phase = 'revert';
                    item.runAt = nowSec + CONFIG.healthResyncRevertDelaySec;
                    item.origVal = curHp;
                    item.delta = delta;
                    item.nudgedVal = nudgedVal;
                } else {
                    revertHealthResyncIfUnchanged(liveHuman, item);
                    pendingHealthResyncs.delete(hKey);
                }
            } catch (eResync) {
                pendingHealthResyncs.delete(hKey);
            }
        }
    }

    /**
     * 船室外の生存探検家の正気度を 0.0 へ固定し、船室内へ入った探検家および離脱者の正気度を 1.0 へ即時復元する。
     * 正気度の低下・復帰双方で双方向 HP 再同期を予約し、Pure-PAK クライアントの HUD 表示を同期する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     * @param {Array<{human: NativePointer, hKey: string, inCabin: boolean, loc: {x: number, y: number, z: number}}>} explorers - 生存探検家配列。
     */
    function syncExplorersSanity(wt, explorers) {
        var nowSec = (wt && Number.isFinite(wt.timeSeconds)) ? wt.timeSeconds : 0.0;
        var activeOffCabinKeys = new Set();

        for (var i = 0; i < explorers.length; i++) {
            var exp = explorers[i];
            if (exp.inCabin) {
                if (affectedSanityByHuman.has(exp.hKey)) {
                    restoreSanityEntry(exp.hKey, affectedSanityByHuman.get(exp.hKey), nowSec);
                }
                continue;
            }

            activeOffCabinKeys.add(exp.hKey);
            if (!affectedSanityByHuman.has(exp.hKey)) {
                var weakRef = makeWeakRef(exp.human);
                if (weakRef) {
                    affectedSanityByHuman.set(exp.hKey, { weakRef: weakRef });
                }
                cancelPendingHealthResync(exp.human);
                try {
                    ADH_HumanCharacter_SetCurrentSanity(exp.human, 0.0);
                    AActor_ForceNetUpdate(exp.human);
                    scheduleHealthResync(exp.human, nowSec, true);
                } catch (eSet) {}
            } else {
                var existingResync = pendingHealthResyncs.get(exp.hKey);
                if (existingResync && !existingResync.expectInsane) {
                    cancelPendingHealthResync(exp.human);
                }
                try {
                    var curSanity = exp.human.add(OFFSETS.ADH_HumanCharacter_CurrentSanity).readFloat();
                    if (!Number.isFinite(curSanity) || curSanity > 0.0001) {
                        var wasSane = !Number.isFinite(curSanity) || curSanity >= 0.999;
                        if (wasSane) {
                            cancelPendingHealthResync(exp.human);
                        }
                        ADH_HumanCharacter_SetCurrentSanity(exp.human, 0.0);
                        AActor_ForceNetUpdate(exp.human);
                        if (wasSane) {
                            scheduleHealthResync(exp.human, nowSec, true);
                        }
                    }
                } catch (ePin) {}
            }
        }

        // 船室入り・死亡・傀儡化等で対象外になった探検家の正気度を即時 1.0 へ復元
        if (affectedSanityByHuman.size > 0) {
            var entries = Array.from(affectedSanityByHuman.entries());
            for (var j = 0; j < entries.length; j++) {
                var hKey = entries[j][0];
                if (!activeOffCabinKeys.has(hKey)) {
                    restoreSanityEntry(hKey, entries[j][1], nowSec);
                }
            }
        }
    }

    /**
     * 管理対象から 1 名を削除し、弱参照が有効であれば正気度を 1.0 へ復元して復帰側 HP 再同期を予約する。
     * @param {string} hKey - affectedSanityByHuman のキー。
     * @param {{weakRef: {ptr: NativePointer, index: number, serial: number}}|undefined} entry - 追跡エントリ。
     * @param {number} [nowSec] - 現在の UWorld::TimeSeconds。
     */
    function restoreSanityEntry(hKey, entry, nowSec) {
        affectedSanityByHuman.delete(hKey);
        if (!entry || !entry.weakRef) {
            return;
        }
        var liveHuman = resolveWeakRef(entry.weakRef);
        if (liveHuman.isNull()) {
            return;
        }
        try {
            cancelPendingHealthResync(liveHuman);
            ADH_HumanCharacter_SetCurrentSanity(liveHuman, 1.0);
            AActor_ForceNetUpdate(liveHuman);
            scheduleHealthResync(liveHuman, nowSec, false);
        } catch (e) {}
    }

    /**
     * 現在追跡中の全探検家およびワールド内の全生存人間キャラクター（途中陣営切替含む）から
     * 正気度低下状態を取りこぼしなく 1.0 へ復元し、復帰側 HP 再同期を予約する。
     * @param {{world: NativePointer, timeSeconds: number}|null} [wt] - 現在のワールドと経過秒。
     */
    function restoreAllAffectedSanity(wt) {
        var nowSec = (wt && Number.isFinite(wt.timeSeconds)) ? wt.timeSeconds : 0.0;
        var restoredKeys = new Set();

        if (affectedSanityByHuman.size > 0) {
            var entries = Array.from(affectedSanityByHuman.entries());
            for (var i = 0; i < entries.length; i++) {
                restoredKeys.add(entries[i][0]);
                restoreSanityEntry(entries[i][0], entries[i][1], nowSec);
            }
            affectedSanityByHuman.clear();
        }

        /**
         * 未復元かつ正気度が 1.0 未満の生存人間キャラクターへ正気度 1.0 と復帰側 HP 再同期を適用する。
         * @param {NativePointer} humanPtr - 検査対象の ADH_HumanCharacter ポインタ。
         */
        function tryRestoreStrayHuman(humanPtr) {
            if (!humanPtr || humanPtr.isNull() || core.isPendingKill(humanPtr)) {
                return;
            }
            var hKey = humanPtr.toString();
            if (restoredKeys.has(hKey) || !core.isHumanAlive(humanPtr)) {
                return;
            }
            restoredKeys.add(hKey);
            try {
                var curSanity = humanPtr.add(OFFSETS.ADH_HumanCharacter_CurrentSanity).readFloat();
                if (!Number.isFinite(curSanity) || curSanity < 0.999) {
                    cancelPendingHealthResync(humanPtr);
                    ADH_HumanCharacter_SetCurrentSanity(humanPtr, 1.0);
                    AActor_ForceNetUpdate(humanPtr);
                    scheduleHealthResync(humanPtr, nowSec, false);
                }
            } catch (eStray) {}
        }

        var allPS = core.getAllPlayerStates();
        for (var p = 0; p < allPS.length; p++) {
            tryRestoreStrayHuman(core.getHumanFromPlayerState(allPS[p]));
        }
        if (wt && wt.world && !wt.world.isNull()) {
            var extraHumans = refreshExtraHumanActors(wt.world, nowSec, true);
            for (var eIdx = 0; eIdx < extraHumans.length; eIdx++) {
                tryRestoreStrayHuman(extraHumans[eIdx]);
            }
        }
    }

    /**
     * 予約済みの偽トーテム破棄キュー（pendingTotemDestroys）を 1 Tick あたり上限（totemMaxDestroysPerTick）内で
     * 分散消化する。BreakApart を介さず直接 UWorld::DestroyActor で消滅させることで、クライアント側
     * OnRep_IsDestroyed -> SpawnFragments による大量 PhysX 破片・パーティクル・音声バーストを防止する。
     * 既に GC 破棄済みのアクターは resolveWeakRef が NULL を返すため UAF ゼロ。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function drainPendingTotemDestroys(wt) {
        if (pendingTotemDestroys.length === 0 || !wt || wt.world.isNull()) {
            return;
        }
        var nowSec = Number.isFinite(wt.timeSeconds) ? wt.timeSeconds : 0.0;
        var destroyedThisTick = 0;
        var remaining = [];
        for (var i = 0; i < pendingTotemDestroys.length; i++) {
            var item = pendingTotemDestroys[i];
            if (!item || !item.weakRef) {
                continue;
            }
            if (nowSec < item.destroyAt || destroyedThisTick >= CONFIG.totemMaxDestroysPerTick) {
                remaining.push(item);
                continue;
            }
            var liveTotem = resolveWeakRef(item.weakRef);
            if (liveTotem.isNull()) {
                continue;
            }
            try {
                UWorld_DestroyActor(wt.world, liveTotem, 0, 1);
                destroyedThisTick++;
            } catch (eDestroy) {}
        }
        pendingTotemDestroys = remaining;
    }

    /**
     * アクティブな錯乱を終了し、VFX アクターの遅延破棄予約（置換時のみ即時破棄）・全残存偽トーテムの分散サイレント破棄予約・
     * 全探検家の正気度復元および GameState::ActiveSpells の残留除去を行う。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     * @param {string} reason - 終了理由ログ用ラベル。
     * @param {NativePointer} [gameStatePtr] - 対象 ADH_GameStateBase ポインタ。
     */
    function cleanupHellCast(wt, reason, gameStatePtr) {
        var cast = activeHellCast;
        activeHellCast = null;
        if (!cast) {
            return;
        }
        cast.spawnCandidates = [];
        cast.staticSpawnDone = true;

        // 1. 複製 VFX アクターの終了処理
        //    再詠唱置換時は重複防止のため即時破棄し、通常満了・フォールバック終了時は
        //    クライアント側の滑らかなフェードアウト完了まで 3.0 秒間遅延破棄キューへ退避する
        var delayedVfxQueued = false;
        if (wt && wt.world && !wt.world.isNull()) {
            if (reason === 'replaced') {
                if (cast.vfxWeakRef) {
                    var replacedVfx = resolveWeakRef(cast.vfxWeakRef);
                    if (!replacedVfx.isNull()) {
                        try {
                            UWorld_DestroyActor(wt.world, replacedVfx, 0, 1);
                        } catch (eVfxReplace) {}
                    }
                }
                drainPendingVfxDestroys(wt, true);
                destroyRemainingHellVfxActors(wt.world, true);
            } else {
                delayedVfxQueued = scheduleDelayedVfxDestroy(wt, cast.vfxWeakRef);
                // 意図的にフェードアウト待機中の VFX は保護し、孤立・重複アクターのみ掃除する
                destroyRemainingHellVfxActors(wt.world, false);
            }
        }

        // 2. 全残存偽トーテムを遠方優先（逆順）で分散サイレント破棄キューへ移行し、初回バッチのみ実行
        //    ※ 大量 BreakApart はクライアント側で最大 200 本分の PhysX 破片・パーティクル・音声を一斉発生させ
        //      数秒間のフレーム低下を引き起こすため、終了時は直接 DestroyActor（最大 8 本/Tick）で静かに消滅させる
        var nowSec = (wt && Number.isFinite(wt.timeSeconds)) ? wt.timeSeconds : 0.0;
        var expiringWeakRefs = [];
        trackedHellTotems.forEach(function (rec) {
            if (rec && rec.weakRef) {
                expiringWeakRefs.push(rec.weakRef);
            }
        });
        trackedHellTotems.clear();
        for (var tIdx = expiringWeakRefs.length - 1; tIdx >= 0; tIdx--) {
            pendingTotemDestroys.push({
                weakRef: expiringWeakRefs[tIdx],
                destroyAt: nowSec
            });
        }
        var queuedDestroys = expiringWeakRefs.length;
        drainPendingTotemDestroys(wt);

        // 3. 影響中およびワールド内の全対象キャラクターの正気度を 1.0 へ即時復元し、同 Tick で HP 再同期を発火
        restoreAllAffectedSanity(wt);
        if (reason !== 'replaced') {
            drainPendingHealthResyncs(wt);
        }

        // 4. ADH_GameStateBase::ActiveSpells (+0x338) の残留ゾンビエントリ除去
        //    on_expired 経路では直後にネイティブ UDH_TotemSpell::Expire（0xE677BB）が OnSpellExpired を
        //    ブロードキャストするため次 Tick で検証し、フォールバック経路では即座に除去する
        var removedActiveSpells = 0;
        if (reason === 'on_expired') {
            pendingActiveSpellsVerify = true;
        } else {
            pendingActiveSpellsVerify = false;
            removedActiveSpells = sweepStaleGameStateActiveSpells(gameStatePtr);
        }

        core.log('[TS_HellManifest] 終了 段階' + cast.tierDisplay +
            ' 理由=' + reason +
            ' VFX破棄=' + (delayedVfxQueued ? ('遅延' + CONFIG.vfxPostExpireDestroyDelaySec + 's') : '即時') +
            ' 分散消滅対象トーテム=' + queuedDestroys +
            ' 残留ActiveSpells除去=' + removedActiveSpells);
    }

    /**
     * 錯乱（TS_HellManifest）の詠唱可否判定ハンドラ。
     * 同時発動上限 1（グローバル）と有効 UWorld を確認する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {boolean} 詠唱可能であれば true。
     */
    function handleHellManifestCanCast(spellPtr, inCasterPtr) {
        var wt = core.getWorldAndTime();
        if (wt.world.isNull()) {
            return false;
        }
        core.resetRuntimeStateIfWorldChanged(wt.world);
        if (activeHellCast !== null) {
            return false;
        }
        return true;
    }

    /**
     * 錯乱（TS_HellManifest）の発動ハンドラ（STS_GLOBAL 即時全体発動）。
     * 単一 VFX アクターをスポーンし、船室外探検家の正気度 0 化と 1 回限りの静的マップ全域トーテム展開を開始する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 未使用（STS_GLOBAL のため NULL）。
     * @returns {boolean} 発動に成功した場合は true。
     */
    function handleHellManifestDoSpellEffects(spellPtr, targetPtr) {
        var wt = core.getWorldAndTime();
        if (wt.world.isNull()) {
            return false;
        }
        core.resetRuntimeStateIfWorldChanged(wt.world);

        if (activeHellCast !== null) {
            cleanupHellCast(wt, 'replaced', core.getCurrentGameState());
        } else {
            // 前回詠唱のフェードアウト待機中 VFX が残っていれば新規スポーン前に即時破棄（重複 VFX 防止）
            var flushedVfxCount = drainPendingVfxDestroys(wt, true);
            if (flushedVfxCount > 0) {
                core.log('[TS_HellManifest] 新規詠唱前にフェードアウト待機中 VFX を即時破棄 件数=' + flushedVfxCount);
            }
            destroyRemainingHellVfxActors(wt.world, true);
        }
        pendingActiveSpellsVerify = false;

        var spellClassPtr = spellPtr.add(BASE_OFFSETS.UObject_ClassPrivate).readPointer();
        if (!spellClassPtr.isNull()) {
            lastSpellClassPtr = spellClassPtr;
        }

        var castTier = spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var durationSec = CONFIG.tierDurations[castTier] || CONFIG.tierDurations[2];
        var tierDisplay = castTier >= 2 ? (castTier - 1) : 1;
        var vfxWeakRef = spawnHellVfxActor(wt.world);
        var warshipPtr = getCurrentWarship(wt.world);
        var anchorInfo = collectCastAnchorLocations(wt, warshipPtr);
        var mapBounds = resolveMapBounds(wt.world, anchorInfo.anchors);
        var spawnCandidates = buildStaticMapTotemCandidates(mapBounds, anchorInfo.anchors);

        activeHellCast = {
            spellKey: spellPtr.toString(),
            spellWeakRef: makeWeakRef(spellPtr),
            castTier: castTier,
            tierDisplay: tierDisplay,
            durationSec: durationSec,
            castTime: wt.timeSeconds,
            expireAt: wt.timeSeconds + durationSec + CONFIG.expireFallbackGraceSec,
            lastSanitySyncTime: wt.timeSeconds,
            vfxWeakRef: vfxWeakRef,
            mapBounds: mapBounds,
            castHumanLocs: anchorInfo.humanLocs,
            spawnCandidates: spawnCandidates,
            candidateCursor: 0,
            placedCoords: [],
            spawnedTotal: 0,
            staticSpawnDone: false
        };

        // 発動瞬間に全生存探検家（召喚船員含む）を捕捉して正気度 0 化・同 Tick HP 再同期・初回バッチの静的トーテムを展開
        var explorers = collectLivingExplorers(wt, false);
        syncExplorersSanity(wt, explorers);
        drainPendingHealthResyncs(wt);
        drainStaticTotemSpawnQueue(wt);

        core.log('[TS_HellManifest] 発動 段階' + tierDisplay +
            ' 持続=' + durationSec + 's' +
            ' VFX=' + (vfxWeakRef ? vfxWeakRef.ptr : ptr(0)) +
            ' 検出探検家=' + explorers.length +
            ' 境界=' + mapBounds.source + '(' + (mapBounds.halfX * 2).toFixed(0) + 'x' + (mapBounds.halfY * 2).toFixed(0) + ')' +
            ' 候補格子=' + spawnCandidates.length +
            ' 初回配置=' + activeHellCast.spawnedTotal);
        return true;
    }

    /**
     * スペル満了通知（UDH_TotemSpell::OnExpired）時に錯乱を即時クリーンアップする。
     * @param {NativePointer} spellPtr - 満了した TS_HellManifest インスタンスポインタ。
     */
    function handleHellManifestOnExpired(spellPtr) {
        if (!spellPtr || spellPtr.isNull() || !activeHellCast) {
            return;
        }
        if (activeHellCast.spellKey === spellPtr.toString()) {
            cleanupHellCast(core.getWorldAndTime(), 'on_expired', core.getCurrentGameState());
        }
    }

    /**
     * 毎 Tick（ADH_GameState::Tick）で 1 回限り静的トーテム分散生成・正気度同期・
     * トーテムおよび VFX 分散遅延破棄・HP 再同期・ActiveSpells 残留検証を駆動する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     * @param {NativePointer} [gameStatePtr] - 現在の ADH_GameState ポインタ。
     */
    function onHellManifestTick(wt, gameStatePtr) {
        drainPendingTotemDestroys(wt);
        drainPendingVfxDestroys(wt, false);

        if (!activeHellCast) {
            if (pendingActiveSpellsVerify) {
                pendingActiveSpellsVerify = false;
                sweepStaleGameStateActiveSpells(gameStatePtr);
                if (gameStatePtr && !gameStatePtr.isNull() && !core.isPendingKill(gameStatePtr)) {
                    try {
                        AActor_ForceNetUpdate(gameStatePtr);
                    } catch (eForceGs) {}
                }
            }
            if (affectedSanityByHuman.size > 0) {
                restoreAllAffectedSanity(wt);
            }
            drainPendingHealthResyncs(wt);
            return;
        }

        // SetIsThrall(0) による SpellManager 破棄・GC 回収、または SetExpirationTimer 取りこぼし対策
        var liveSpell = resolveWeakRef(activeHellCast.spellWeakRef);
        var spellIntact = !liveSpell.isNull() && core.isSpellOuterAlive(liveSpell);
        var baseExpireAt = activeHellCast.castTime + activeHellCast.durationSec;

        if (!spellIntact && wt.timeSeconds >= baseExpireAt) {
            if (!liveSpell.isNull()) {
                // 破棄予定 SpellManager 上の残存タイマーが後発で OnSpellExpired を二重発火しないよう bExpired=1 で封印
                try {
                    liveSpell.add(BASE_OFFSETS.UDH_TotemSpell_bExpired).writeU8(1);
                } catch (eMark) {}
            }
            cleanupHellCast(
                wt,
                liveSpell.isNull() ? 'tick_fallback_gc_spell' : 'tick_fallback_dead_outer',
                gameStatePtr
            );
            drainPendingHealthResyncs(wt);
            return;
        }

        if (wt.timeSeconds >= activeHellCast.expireAt) {
            if (!liveSpell.isNull()) {
                core.expireSpell(liveSpell);
            }
            if (activeHellCast) {
                cleanupHellCast(wt, 'tick_fallback', gameStatePtr);
            } else {
                pendingActiveSpellsVerify = false;
                sweepStaleGameStateActiveSpells(gameStatePtr);
            }
            drainPendingHealthResyncs(wt);
            return;
        }

        // 1 回限り静的配置キューが未完なら毎 Tick 分散消化（完了後は一切スポーン・回収しない）
        if (!activeHellCast.staticSpawnDone) {
            drainStaticTotemSpawnQueue(wt);
        }

        var needSanitySync = (wt.timeSeconds < activeHellCast.lastSanitySyncTime) ||
            ((wt.timeSeconds - activeHellCast.lastSanitySyncTime) >= CONFIG.sanitySyncIntervalSec);
        if (needSanitySync) {
            activeHellCast.lastSanitySyncTime = wt.timeSeconds;
            var explorers = collectLivingExplorers(wt, false);
            syncExplorersSanity(wt, explorers);
        }

        // 正気度同期の直後に HP 再同期を消化し、同 Tick・同レプリケーションバンチで配信する
        drainPendingHealthResyncs(wt);
    }

    /**
     * キャラクター死亡時（ADH_Character::OnDied）に影響中だった正気度を即座に 1.0 へ復元する。
     * @param {NativePointer} charPtr - 死亡した ADH_Character ポインタ。
     */
    function handleHellManifestOnDied(charPtr) {
        if (!charPtr || charPtr.isNull()) {
            return;
        }
        var hKey = charPtr.toString();
        pendingHealthResyncs.delete(hKey);
        var entry = affectedSanityByHuman.get(hKey);
        if (entry) {
            var wt = core.getWorldAndTime();
            restoreSanityEntry(hKey, entry, wt ? wt.timeSeconds : 0.0);
        }
    }

    /**
     * ワールド切替・試合終了時に全管理テーブルとキャッシュを安全に初期化する（旧ワールドの生ポインタに触れない）。
     */
    function handleHellManifestWorldReset() {
        affectedSanityByHuman.clear();
        pendingHealthResyncs.clear();
        activeHellCast = null;
        pendingActiveSpellsVerify = false;
        trackedHellTotems.clear();
        pendingTotemDestroys = [];
        pendingVfxDestroys = [];
        gangwayCache.clear();
        cachedExtraHumanWeakRefs = [];
        lastExtraHumanScanTime = -1.0;
        cachedOceanSurfaceZ = null;
    }

    /**
     * ADH_DestructibleActor::BreakApart（0xDBFB20）の置換ハンドラ。
     * 効果中に探検家または傀儡が偽トーテムを破壊した場合、ボーナス破片生成を無効化した上で
     * 追跡テーブルから即座に除外して遅延破棄を予約する（再湧きは行わず、通常建築トーテムはバニラ挙動を維持）。
     * @param {NativePointer} actorPtr - 破壊される ADH_DestructibleActor ポインタ。
     * @param {number} bSpawnBonusFragments - ボーナス破片生成フラグ。
     */
    function handleDestructibleBreakApart(actorPtr, bSpawnBonusFragments) {
        var bonusFlag = bSpawnBonusFragments;
        try {
            if (actorPtr && !actorPtr.isNull()) {
                var key = actorPtr.toString();
                var rec = trackedHellTotems.get(key);
                if (rec) {
                    bonusFlag = 0;
                    trackedHellTotems.delete(key);
                    var wt = core.getWorldAndTime();
                    var nowSec = (wt && Number.isFinite(wt.timeSeconds)) ? wt.timeSeconds : 0.0;
                    if (rec.weakRef) {
                        pendingTotemDestroys.push({
                            weakRef: rec.weakRef,
                            destroyAt: nowSec + CONFIG.totemPostBreakDestroyDelaySec
                        });
                    }
                }
            }
        } catch (e) {}
        if (origDestructibleBreakApart) {
            origDestructibleBreakApart(actorPtr, bonusFlag);
        }
    }

    // ========================================================================
    // 3. フック登録・基盤ディスパッチャへのスペル登録
    // ========================================================================

    // 偽トーテムの破壊追跡フック（探検家・傀儡双方から破壊可、通常建築トーテムはバニラ維持、replaceFast: onLeave 消費 0）
    origDestructibleBreakApart = new NativeFunction(
        Interceptor.replaceFast(moduleBase.add(RVA.ADH_DestructibleActor_BreakApart), destructibleBreakApartCb),
        'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' }
    );

    // QuickJS GC 保護のため基盤の常駐配列へもコールバック参照を保持
    core.pinnedCallbacks.push.apply(core.pinnedCallbacks, pinnedCallbacks);

    core.registerSpell({
        spec: SPELL_SPEC,
        canCast: handleHellManifestCanCast,
        doSpellEffects: handleHellManifestDoSpellEffects,
        onExpired: handleHellManifestOnExpired,
        suppressDefaultOnCast: true,
        suppressDefaultOnExpired: true,
        onTick: onHellManifestTick,
        onDied: handleHellManifestOnDied,
        onWorldReset: handleHellManifestWorldReset
    });
})();
