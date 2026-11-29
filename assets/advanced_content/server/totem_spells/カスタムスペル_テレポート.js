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
        ADH_HumanCharacter_SpiritWalkTimerHandle: 0xD50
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
            [totemCls]
        );
    }

    /**
     * テレポート（TS_Teleport）の詠唱可否を判定する（術者が生存状態であること）。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {boolean} 詠唱可能であれば true。
     */
    function handleTeleportCanCast(spellPtr, inCasterPtr) {
        var casterPS = core.resolveCasterPlayerState(spellPtr, inCasterPtr);
        if (casterPS.isNull() || core.isPendingKill(casterPS)) {
            return false;
        }
        return casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() === 0;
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
        var castTier = spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8();

        activeTeleportTargets.set(spellPtr.toString(), {
            totem: targetPtr,
            casterPS: casterPS,
            castTier: castTier
        });

        // 発動直後の霊界入場エフェクト再生（既に霊界歩行中なら維持）
        var human = core.getHumanFromPlayerState(casterPS);
        if (core.isHumanAlive(human) && human.add(OFFSETS.ADH_HumanCharacter_bSpiritWalking).readU8() === 0) {
            clearSpiritWalkTimer(human);
            ADH_HumanCharacter_SetIsSpiritWalking(human, 1, CONFIG.teleportSpiritWalkFallbackSec);
            teleportSpiritWalkMap.set(human.toString(), {
                human: human,
                exitAt: wt.timeSeconds + CONFIG.teleportSpiritWalkFallbackSec
            });
        }

        core.log('[TS_Teleport] 詠唱開始 段階' + (castTier >= 2 ? (castTier - 1) : 0) + ' target=' + targetPtr);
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

        var wt = core.getWorldAndTime();
        var casterPS = tp.casterPS;
        if (!casterPS || casterPS.isNull() || core.isPendingKill(casterPS)) {
            return;
        }

        // 投獄中（ADH_PrisonerPawn）の場合は牢獄から解放してから移動
        var curPawn = core.getCurrentPawnFromPlayerState(casterPS);
        if (!curPawn.isNull() && !core.isPendingKill(curPawn) && core.isA(curPawn, getPrisonerPawnClass())) {
            var brig = ADH_PrisonerPawn_GetBrig(curPawn);
            if (!brig.isNull() && !core.isPendingKill(brig)) {
                ADH_BrigCell_FreePrisoner(brig, casterPS);
            }
        }

        var human = core.getHumanFromPlayerState(casterPS);
        if (!core.isHumanAlive(human)) {
            return;
        }

        // トーテムが移動前に破壊されていた場合は霊界解除のみ行う
        if (!tp.totem || tp.totem.isNull() || core.isPendingKill(tp.totem)) {
            var deadEntry = teleportSpiritWalkMap.get(human.toString());
            if (deadEntry && !wt.world.isNull()) {
                deadEntry.exitAt = wt.timeSeconds + CONFIG.teleportSpiritWalkExitDelaySec;
            }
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

        var totemLoc = core.getActorLocation(tp.totem);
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
            core.log('[TS_Teleport] 転移完了 段階' + (tp.castTier >= 2 ? (tp.castTier - 1) : 0) +
                ' dest=(' + totemLoc.x.toFixed(0) + ',' + totemLoc.y.toFixed(0) + ',' + (totemLoc.z + 100).toFixed(0) + ')');
        }

        var entry = teleportSpiritWalkMap.get(human.toString());
        if (entry && !wt.world.isNull()) {
            entry.exitAt = wt.timeSeconds + CONFIG.teleportSpiritWalkExitDelaySec;
        }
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
