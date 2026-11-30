/**
 * @file カスタムスペル「テレポート（TS_Teleport_C）」実装パッチ。
 * 指定したトーテム（ADH_ThrallTotem）位置へ瞬間移動し、投獄中なら牢獄脱出、
 * ニトログリセリン所持時は段階に応じた破壊／耐久 0 化、段階別体力倍率、および霊界入場・解除演出を実行する。
 * 前提: カスタムスペル_基盤.js（globalThis.__dhTotemSpells）が先に読み込まれていること。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・オフセット・スペル定義・ネイティブ関数・状態変数
    // ========================================================================
    var core = globalThis.__dhTotemSpells;
    if (!core) {
        return;
    }

    var moduleBase = core.moduleBase;
    var BASE_OFFSETS = core.OFFSETS;

    // テレポートパラメータ
    var CONFIG = {
        teleportCooldownSec: 120.0,
        teleportDurationSec: 2.0,
        teleportHealthFactorByTier: { 2: 0.8, 3: 0.9, 4: 1.0 },
        teleportSpiritWalkFallbackSec: 2.6,
        teleportSpiritWalkExitDelaySec: 0.15
    };

    // テレポート専用 RVA（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        ADH_ThrallTotem_GetPrivateStaticClass: 0xEF76F0,
        ADH_PrisonerPawn_GetPrivateStaticClass: 0xEF3D00,
        ADH_NitroInventory_GetPrivateStaticClass: 0xEE4FE0,
        AActor_K2_TeleportTo: 0x22E14B0,
        AActor_TeleportTo: 0x22EB150,
        AActor_ForceNetUpdate: 0x22D8050,
        ADH_PlayerController_GetRealPrisonerPawn: 0xE3A3A0,
        ADH_PrisonerPawn_GetBrig: 0xE6B350,
        ADH_BrigCell_FreePrisoner: 0xE69380,
        ADH_DestructibleActor_BreakApart: 0xDBFB20,
        ADH_HumanCharacter_GetSelectedInventory: 0xD59620,
        ADH_Inventory_SetDurability: 0xDE2830,
        ADH_Inventory_DecreaseItemStack: 0xDC56D0,
        ADH_Character_SetCurrentHealth: 0xD6E5C0,
        ADH_HumanCharacter_SetIsSpiritWalking: 0xD70310,
        AActor_GetWorldTimerManager: 0x22DDC30,
        FTimerManager_FindTimer: 0x28F2D80,
        FTimerManager_InternalClearTimer: 0x28F6A00
    };

    // テレポート専用構造体オフセット
    var OFFSETS = {
        ADH_Character_CurrentHealth: 0x94C,
        ADH_HumanCharacter_bSpiritWalking: 0xC71,
        ADH_HumanCharacter_SpiritWalkTimerHandle: 0xD50,
        ADH_PrisonerPawn_bIsDead: 0x34C,
        ADH_BrigCell_bHasFreedPrisoner: 0x2B0,
        ADH_BrigCell_Prisoner: 0x2F0
    };

    var VANILLA_PATHS = {
        BP_Totem: '/Game/Blueprints/Game/Totems/BP_Totem.BP_Totem_C'
    };

    // ThrallSpells[7] 定義（クライアント BP_DreadGameInstance と一致）
    var SPELL_SPEC = {
        orderIndex: 2,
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
    };

    // テレポート専用ネイティブ関数バインディング
    var ADH_ThrallTotem_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_ThrallTotem_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PrisonerPawn_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_PrisonerPawn_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var ADH_NitroInventory_GetPrivateStaticClass = new NativeFunction(moduleBase.add(RVA.ADH_NitroInventory_GetPrivateStaticClass), 'pointer', [], { abi: 'win64', exceptions: 'propagate' });
    var AActor_K2_TeleportTo = new NativeFunction(moduleBase.add(RVA.AActor_K2_TeleportTo), 'uint8', ['pointer', 'pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_TeleportTo = new NativeFunction(moduleBase.add(RVA.AActor_TeleportTo), 'uint8', ['pointer', 'pointer', 'pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_ForceNetUpdate = new NativeFunction(moduleBase.add(RVA.AActor_ForceNetUpdate), 'void', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerController_GetRealPrisonerPawn = new NativeFunction(moduleBase.add(RVA.ADH_PlayerController_GetRealPrisonerPawn), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PrisonerPawn_GetBrig = new NativeFunction(moduleBase.add(RVA.ADH_PrisonerPawn_GetBrig), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_BrigCell_FreePrisoner = new NativeFunction(moduleBase.add(RVA.ADH_BrigCell_FreePrisoner), 'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_DestructibleActor_BreakApart = new NativeFunction(moduleBase.add(RVA.ADH_DestructibleActor_BreakApart), 'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_GetSelectedInventory = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_GetSelectedInventory), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Inventory_SetDurability = new NativeFunction(moduleBase.add(RVA.ADH_Inventory_SetDurability), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Inventory_DecreaseItemStack = new NativeFunction(moduleBase.add(RVA.ADH_Inventory_DecreaseItemStack), 'void', ['pointer', 'int32', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_Character_SetCurrentHealth = new NativeFunction(moduleBase.add(RVA.ADH_Character_SetCurrentHealth), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_HumanCharacter_SetIsSpiritWalking = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_SetIsSpiritWalking), 'void', ['pointer', 'int8', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var AActor_GetWorldTimerManager = new NativeFunction(moduleBase.add(RVA.AActor_GetWorldTimerManager), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FTimerManager_FindTimer = new NativeFunction(moduleBase.add(RVA.FTimerManager_FindTimer), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var FTimerManager_InternalClearTimer = new NativeFunction(moduleBase.add(RVA.FTimerManager_InternalClearTimer), 'void', ['pointer', 'uint64'], { abi: 'win64', exceptions: 'propagate' });

    // 転移座標受け渡し用スクラッチバッファ（FVector / FRotator）
    var teleportDestLocBuf = Memory.alloc(12);
    var teleportDestRotBuf = Memory.alloc(12);

    // UClass キャッシュおよびランタイム管理テーブル
    var cachedClasses = {
        thrallTotem: ptr(0),
        prisonerPawn: ptr(0),
        nitroInventory: ptr(0),
        bpTotem: ptr(0)
    };
    var activeTeleportTargets = new Map();
    var teleportSpiritWalkMap = new Map();

    // ========================================================================
    // 2. 補助関数・CDO 設定・テレポート実行および霊界解除ロジック
    // ========================================================================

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
     * 霊界歩行タイマーハンドル（+0xD50）を安全に解除してゼロクリアする。
     * @param {NativePointer} humanPtr - ADH_HumanCharacter ポインタ。
     */
    function clearSpiritWalkTimer(humanPtr) {
        if (!humanPtr || humanPtr.isNull() || core.isPendingKill(humanPtr)) {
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
     * テレポート CDO の有効ターゲットクラスへ BP_Totem（取得失敗時は ADH_ThrallTotem）を設定する。
     * @param {NativePointer} cdo - TS_Teleport_C の ClassDefaultObject ポインタ。
     */
    function configureTeleportCdo(cdo) {
        var totemCls = core.loadVanillaClass(VANILLA_PATHS.BP_Totem);
        if (totemCls.isNull()) {
            totemCls = getThrallTotemClass();
        }
        cachedClasses.bpTotem = totemCls;
        core.writeOwnedPointerTArray(
            cdo.add(BASE_OFFSETS.UDH_TotemSpell_ValidCastingTargets),
            totemCls.isNull() ? [] : [totemCls]
        );
    }

    /**
     * 術者が牢獄に収容中の生存囚人（分身操作中を含む）であれば、実体 ADH_PrisonerPawn と収容先 ADH_BrigCell を返す。
     * 餓死済みの囚人・切断済み・解放済みセル・永久霊体（DeathCount >= 2）は null を返す。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     * @returns {{prisonerPawn: NativePointer, brig: NativePointer}|null} 有効な牢獄収容情報（該当なし時は null）。
     */
    function getLivingBrigPrisonerAndCell(casterPS) {
        if (!casterPS || casterPS.isNull() || core.isPendingKill(casterPS)) {
            return null;
        }
        try {
            // FreePrisoner は切断済みプレイヤーを拒否する（ADH_PlayerState::bIsDisconnected +0x571）
            if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDisconnected).readU8() !== 0) {
                return null;
            }
            var pc = core.getControllerFromPlayerState(casterPS);
            if (pc.isNull()) {
                return null;
            }
            // 分身操作中でも実体 ADH_PrisonerPawn（PS+0x638 / PS+0x280 / PC+0x250）を取得
            var prisonerPawn = ADH_PlayerController_GetRealPrisonerPawn(pc);
            if (prisonerPawn.isNull()) {
                var curPawn = core.getCurrentPawnFromPlayerState(casterPS);
                if (!curPawn.isNull() && !core.isPendingKill(curPawn) && core.isA(curPawn, getPrisonerPawnClass())) {
                    prisonerPawn = curPawn;
                }
            }
            if (prisonerPawn.isNull() || core.isPendingKill(prisonerPawn)) {
                return null;
            }
            if (prisonerPawn.add(OFFSETS.ADH_PrisonerPawn_bIsDead).readU8() !== 0) {
                return null;
            }
            var brig = ADH_PrisonerPawn_GetBrig(prisonerPawn);
            if (brig.isNull() || core.isPendingKill(brig)) {
                return null;
            }
            if (brig.add(OFFSETS.ADH_BrigCell_bHasFreedPrisoner).readU8() !== 0) {
                return null;
            }
            var brigPrisoner = brig.add(OFFSETS.ADH_BrigCell_Prisoner).readPointer();
            if (brigPrisoner.isNull() || !brigPrisoner.equals(casterPS)) {
                return null;
            }
            return {
                prisonerPawn: prisonerPawn,
                brig: brig
            };
        } catch (e) {
            return null;
        }
    }

    /**
     * 登録済みのテレポート霊界入場エフェクトに対し、短時間後の解除時刻を設定する。
     * @param {NativePointer} humanPtr - ADH_HumanCharacter ポインタ。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function scheduleSpiritWalkExit(humanPtr, wt) {
        if (!humanPtr || humanPtr.isNull() || !wt || wt.world.isNull()) {
            return;
        }
        var entry = teleportSpiritWalkMap.get(humanPtr.toString());
        if (entry) {
            entry.exitAt = wt.timeSeconds + CONFIG.teleportSpiritWalkExitDelaySec;
        }
    }

    /**
     * 指定キャラクターをトーテム上空（Z + 100）へ瞬間移動させ、衝突で失敗した場合は無検証テレポートへフォールバックする。
     * @param {NativePointer} humanPtr - 移動対象の ADH_HumanCharacter ポインタ。
     * @param {{x: number, y: number, z: number}} totemLoc - 転移先トーテムのワールド座標。
     * @returns {boolean} 瞬間移動に成功した場合は true。
     */
    function executeActorTeleport(humanPtr, totemLoc) {
        if (!humanPtr || humanPtr.isNull() || !totemLoc) {
            return false;
        }
        if (!Number.isFinite(totemLoc.x) || !Number.isFinite(totemLoc.y) || !Number.isFinite(totemLoc.z)) {
            return false;
        }
        teleportDestLocBuf.writeFloat(totemLoc.x);
        teleportDestLocBuf.add(4).writeFloat(totemLoc.y);
        teleportDestLocBuf.add(8).writeFloat(totemLoc.z + 100.0);
        teleportDestRotBuf.writeFloat(0.0);
        teleportDestRotBuf.add(4).writeFloat(0.0);
        teleportDestRotBuf.add(8).writeFloat(0.0);

        var ok = (AActor_K2_TeleportTo(humanPtr, teleportDestLocBuf, teleportDestRotBuf) & 1) !== 0;
        if (!ok) {
            // 狭所や船体付近で FindTeleportSpot が失敗した場合のみ bNoCheck=1 で強制転移する
            ok = (AActor_TeleportTo(humanPtr, teleportDestLocBuf, teleportDestRotBuf, 0, 1) & 1) !== 0;
        }
        if (ok) {
            AActor_ForceNetUpdate(humanPtr);
        }
        return ok;
    }

    /**
     * テレポート（TS_Teleport）の詠唱可否を判定する。
     * フィールド生存中（bIsDead === 0）または牢獄内の生存囚人（bIsDead === 1 でも FreePrisoner 解除対象）であれば詠唱可能。
     * 牢獄餓死後・リスポーン待機中・永久霊体（DeathCount >= 2）・切断済みは不可とする。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {boolean} 詠唱可能であれば true。
     */
    function handleTeleportCanCast(spellPtr, inCasterPtr) {
        var casterPS = core.resolveCasterPlayerState(spellPtr, inCasterPtr);
        if (casterPS.isNull() || core.isPendingKill(casterPS)) {
            return false;
        }
        if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDisconnected).readU8() !== 0) {
            return false;
        }
        if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() === 0) {
            return true;
        }
        // 死亡後の牢獄収容中は ADH_PlayerState::bIsDead が 1 のまま維持されるため、生存囚人かつ有効セルかを検証
        return getLivingBrigPrisonerAndCell(casterPS) !== null;
    }

    /**
     * テレポート（TS_Teleport）の詠唱開始処理を行い、対象トーテム登録と霊界入場演出を実行する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 指定された ADH_ThrallTotem ポインタ。
     * @returns {boolean} 詠唱開始に成功した場合は true。
     */
    function handleTeleportDoSpellEffects(spellPtr, targetPtr) {
        var wt = core.getWorldAndTime();
        if (wt.world.isNull()) {
            return false;
        }
        core.resetRuntimeStateIfWorldChanged(wt.world);

        if (!targetPtr || targetPtr.isNull() || core.isPendingKill(targetPtr)) {
            return false;
        }
        if (!core.isA(targetPtr, getThrallTotemClass())) {
            return false;
        }

        var casterPS = core.resolveCasterPlayerState(spellPtr, ptr(0));
        if (casterPS.isNull() || core.isPendingKill(casterPS)) {
            return false;
        }
        if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDisconnected).readU8() !== 0) {
            return false;
        }

        var isDeadFlag = casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0;
        var brigInfo = getLivingBrigPrisonerAndCell(casterPS);
        if (isDeadFlag && !brigInfo) {
            return false;
        }

        var castTier = spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8();

        activeTeleportTargets.set(spellPtr.toString(), {
            totem: targetPtr,
            casterPS: casterPS,
            castTier: castTier
        });

        // フィールド生存中のみ霊界入場エフェクトを再生（牢獄囚人や牢獄からの分身には適用しない）
        if (!isDeadFlag && !brigInfo) {
            var human = core.getHumanFromPlayerState(casterPS);
            if (core.isHumanAlive(human) && human.add(OFFSETS.ADH_HumanCharacter_bSpiritWalking).readU8() === 0) {
                clearSpiritWalkTimer(human);
                ADH_HumanCharacter_SetIsSpiritWalking(human, 1, CONFIG.teleportSpiritWalkFallbackSec);
                teleportSpiritWalkMap.set(human.toString(), {
                    human: human,
                    exitAt: wt.timeSeconds + CONFIG.teleportSpiritWalkFallbackSec
                });
            }
        }

        core.log('[TS_Teleport] 詠唱開始 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
            (brigInfo ? ' [牢獄]' : '') + ' target=' + targetPtr);
        return true;
    }

    /**
     * テレポート（TS_Teleport）の詠唱完了時処理（トーテム生存検証・牢獄脱出・ニトロ破壊・転移・段階別体力倍率・霊界解除予約）を行う。
     * @param {NativePointer} spellPtr - 完了した TS_Teleport インスタンスポインタ。
     */
    function handleTeleportOnExpired(spellPtr) {
        var sKey = spellPtr.toString();
        var tp = activeTeleportTargets.get(sKey);
        activeTeleportTargets.delete(sKey);
        if (!tp) {
            return;
        }

        var wt = core.getWorldAndTime();
        var casterPS = tp.casterPS;
        if (!casterPS || casterPS.isNull() || core.isPendingKill(casterPS)) {
            return;
        }
        if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDisconnected).readU8() !== 0) {
            return;
        }

        // 牢獄解放前にトーテムの生存と有効座標を確認し、破壊済みなら牢獄脱出させずに中断する
        var totemValid = Boolean(
            tp.totem && !tp.totem.isNull() && !core.isPendingKill(tp.totem) &&
            core.isA(tp.totem, getThrallTotemClass())
        );
        var totemLoc = totemValid ? core.getActorLocation(tp.totem) : null;
        if (!totemLoc || !Number.isFinite(totemLoc.x) || !Number.isFinite(totemLoc.y) || !Number.isFinite(totemLoc.z)) {
            if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() === 0) {
                scheduleSpiritWalkExit(core.getHumanFromPlayerState(casterPS), wt);
            }
            core.log('[TS_Teleport] 対象トーテム消失のため転移中断');
            return;
        }

        // 牢獄収容中（分身操作中を含む）なら同期的に解放し、新規 ADH_HumanCharacter をスポーン・憑依させる
        var freedFromBrig = false;
        var brigInfo = getLivingBrigPrisonerAndCell(casterPS);
        if (brigInfo) {
            var freed = ADH_BrigCell_FreePrisoner(brigInfo.brig, casterPS);
            if ((freed & 1) === 0) {
                core.log('[TS_Teleport] 牢獄解放失敗のため転移中断 brig=' + brigInfo.brig);
                return;
            }
            freedFromBrig = true;
        }

        // 永久霊体（ADH_Character::IsAlive は true だが bIsDead === 1）や詠唱中死亡を転移対象から除外
        if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
            return;
        }

        var human = core.getHumanFromPlayerState(casterPS);
        if (!core.isHumanAlive(human)) {
            return;
        }

        // ニトログリセリン所持時の破壊／耐久 0 処理
        var selectedInv = ADH_HumanCharacter_GetSelectedInventory(human);
        if (!selectedInv.isNull() && !core.isPendingKill(selectedInv) && core.isA(selectedInv, getNitroInventoryClass())) {
            if (tp.castTier === 2) {
                ADH_Inventory_DecreaseItemStack(selectedInv, 1, 0, 1);
            } else {
                ADH_Inventory_SetDurability(selectedInv, 0.0);
            }
        }

        var teleported = executeActorTeleport(human, totemLoc);
        if (teleported) {
            // 段階 1（TST_ONE）のみトーテムを破壊
            if (tp.castTier === 2 && !core.isPendingKill(tp.totem)) {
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
            core.log('[TS_Teleport] 転移完了 段階' + (tp.castTier >= 2 ? (tp.castTier - 1) : 0) +
                (freedFromBrig ? ' [牢獄脱出]' : '') +
                ' dest=(' + totemLoc.x.toFixed(0) + ',' + totemLoc.y.toFixed(0) + ',' + (totemLoc.z + 100).toFixed(0) + ')');
        } else {
            core.log('[TS_Teleport] 転移失敗 human=' + human +
                ' dest=(' + totemLoc.x.toFixed(0) + ',' + totemLoc.y.toFixed(0) + ',' + (totemLoc.z + 100).toFixed(0) + ')');
        }

        scheduleSpiritWalkExit(human, wt);
    }

    /**
     * 毎 Tick でテレポート霊界出現エフェクトの解除時刻を監視する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function onTeleportTick(wt) {
        if (teleportSpiritWalkMap.size === 0) {
            return;
        }
        var tpEntries = Array.from(teleportSpiritWalkMap.entries());
        for (var j = 0; j < tpEntries.length; j++) {
            var tk = tpEntries[j][0];
            var te = tpEntries[j][1];
            try {
                if (!te || !core.isHumanAlive(te.human)) {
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
            } catch (eTp) {}
        }
    }

    /**
     * ワールド切替時にテレポート管理テーブルをクリアする。
     */
    function handleTeleportWorldReset() {
        activeTeleportTargets.clear();
        teleportSpiritWalkMap.clear();
    }

    // ========================================================================
    // 3. 基盤ディスパッチャへのスペル登録
    // ========================================================================

    core.registerSpell({
        spec: SPELL_SPEC,
        configureCdo: configureTeleportCdo,
        canCast: handleTeleportCanCast,
        doSpellEffects: handleTeleportDoSpellEffects,
        onExpired: handleTeleportOnExpired,
        suppressDefaultOnCast: true,
        suppressDefaultOnExpired: true,
        onTick: onTeleportTick,
        onWorldReset: handleTeleportWorldReset
    });
})();
