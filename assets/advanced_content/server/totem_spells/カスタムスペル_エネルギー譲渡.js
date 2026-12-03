/**
 * @file カスタムスペル「エネルギー譲渡（TS_Transfer_C）」実装パッチ。
 * 生存中の仲間傀儡のみを有効ターゲットとし、詠唱段階（1〜3）に応じたスペルチャージ量を譲渡する。
 * 前提: カスタムスペル_基盤.js（globalThis.__dhTotemSpells）が先に読み込まれていること。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・オフセット・スペル定義・ネイティブ関数
    // ========================================================================
    var core = globalThis.__dhTotemSpells;
    if (!core) {
        return;
    }

    var moduleBase = core.moduleBase;
    var BASE_OFFSETS = core.OFFSETS;

    // エネルギー譲渡パラメータ（通知なし・効果音のみ・仲間の傀儡のみ指定可能・0.35s で即満了）
    var CONFIG = {
        transferCooldownSec: 90.0,
        transferDurationSec: 0.35,
        transferChargeByTier: {
            2: 0.205, // 段階 1（TST_ONE）
            3: 0.555, // 段階 2（TST_TWO）
            4: 1.000  // 段階 3（TST_THREE / 最大）
        }
    };

    // エネルギー譲渡専用 RVA（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        ADH_SpellManager_ModifySpellChargeLevel: 0xE76070
    };

    // エネルギー譲渡専用構造体オフセット
    var OFFSETS = {
        ADH_PlayerState_SpellManager: 0x488,
        ADH_PlayerState_OtherThralls: 0x578,
        ADH_SpellManager_SpellTierLevels: 0x230,
        ADH_SpellManager_SpellChargeLevel: 0x284
    };

    // ThrallSpells[9] 定義（クライアント BP_DreadGameInstance と一致）
    var SPELL_SPEC = {
        orderIndex: 4,
        packagePath: '/Game/Mods/TotemSpells/Transfer/TS_Transfer',
        className: 'TS_Transfer_C',
        isSummoning: false,
        friendlyName: 'エネルギー譲渡',
        description: '自身のエネルギーを段階に応じて指定した仲間の傀儡へ分け与える',
        onlineCode: 'Transfer',
        targetingType: 1, // 対象指定型・仲間の傀儡限定（STS_TARGET）
        cooldownTime: CONFIG.transferCooldownSec,
        durationMap: { 1: 0.0, 2: CONFIG.transferDurationSec, 3: CONFIG.transferDurationSec, 4: CONFIG.transferDurationSec },
        maxConcurrentPerPlayer: 0,
        allowCorpse: 0,
        allowDoppelganger: 0
    };

    var ADH_SpellManager_ModifySpellChargeLevel = new NativeFunction(
        moduleBase.add(RVA.ADH_SpellManager_ModifySpellChargeLevel),
        'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' }
    );

    // ========================================================================
    // 2. ターゲット判定・チャージ算出・実行ロジック
    // ========================================================================

    /**
     * エネルギー譲渡 CDO の有効ターゲットクラスへ ADH_HumanCharacter を設定する。
     * @param {NativePointer} cdo - TS_Transfer_C の ClassDefaultObject ポインタ。
     */
    function configureTransferCdo(cdo) {
        var humanCls = core.getHumanClass();
        core.writeOwnedPointerTArray(
            cdo.add(BASE_OFFSETS.UDH_TotemSpell_ValidCastingTargets),
            humanCls.isNull() ? [] : [humanCls]
        );
    }

    /**
     * 対象アクターがエネルギー譲渡可能な生存中傀儡プレイヤーか判定する。
     * @param {NativePointer} actorPtr - 判定対象アクターポインタ。
     * @returns {boolean} 生存中の傀儡人間キャラクターかつ有効な SpellManager を持てば true。
     */
    function isLivingThrallHumanTarget(actorPtr) {
        if (!actorPtr || actorPtr.isNull() || core.isPendingKill(actorPtr)) {
            return false;
        }
        if (!core.isHumanAlive(actorPtr)) {
            return false;
        }
        var ps = core.resolvePlayerStateFromActor(actorPtr);
        if (ps.isNull() || core.isPendingKill(ps)) {
            return false;
        }
        if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsThrall).readU8() === 0) {
            return false;
        }
        if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
            return false;
        }
        var sm = ps.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
        return !sm.isNull() && !core.isPendingKill(sm);
    }

    /**
     * 術者以外の生存中仲間傀儡が 1 人以上存在するか確認する。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     * @returns {boolean} 譲渡可能な仲間傀儡が存在すれば true。
     */
    function hasLivingThrallTeammate(casterPS) {
        if (!casterPS || casterPS.isNull() || core.isPendingKill(casterPS)) {
            return false;
        }
        var psClass = core.getPlayerStateClass();

        /**
         * 候補 PlayerState が術者以外の生存仲間傀儡か判定する。
         * @param {NativePointer} ps - 候補 ADH_PlayerState ポインタ。
         * @returns {boolean} 条件を満たす場合は true。
         */
        function checkCandidate(ps) {
            if (!ps || ps.isNull() || ps.equals(casterPS) || core.isPendingKill(ps) || !core.isA(ps, psClass)) {
                return false;
            }
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsThrall).readU8() === 0) {
                return false;
            }
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                return false;
            }
            var sm = ps.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
            return !sm.isNull() && !core.isPendingKill(sm);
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
        var allPS = core.getAllPlayerStates();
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
     * エネルギー譲渡（TS_Transfer）の有効ターゲット判定を行う。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 判定対象 AActor ポインタ。
     * @returns {boolean} 生存中の傀儡であれば true。
     */
    function handleTransferIsValidCastingTarget(spellPtr, targetPtr) {
        return isLivingThrallHumanTarget(targetPtr);
    }

    /**
     * エネルギー譲渡（TS_Transfer）の詠唱可否を判定する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} inCasterPtr - 術者アクターポインタ。
     * @returns {boolean} 生存中の仲間傀儡が存在すれば true。
     */
    function handleTransferCanCast(spellPtr, inCasterPtr) {
        var casterPS = core.resolveCasterPlayerState(spellPtr, inCasterPtr);
        return hasLivingThrallTeammate(casterPS);
    }

    /**
     * エネルギー譲渡（TS_Transfer）の効果を実行し、指定された仲間傀儡へ段階別チャージを加算する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 指定された仲間傀儡アクターポインタ。
     * @returns {boolean} 譲渡に成功した場合は true。
     */
    function handleTransferDoSpellEffects(spellPtr, targetPtr) {
        var casterPS = core.resolveCasterPlayerState(spellPtr, ptr(0));
        if (casterPS.isNull() || core.isPendingKill(casterPS)) {
            return false;
        }
        var castTier = spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var tierDisplay = castTier >= 2 ? (castTier - 1) : 0;
        if (tierDisplay <= 0 || tierDisplay > 3) {
            return false;
        }

        // 厳格チェック: 指定先が生存中の仲間傀儡（自分以外）でなければ拒否（エネルギー・CD 消費なし）
        if (!isLivingThrallHumanTarget(targetPtr)) {
            core.log('[TS_Transfer] ターゲット拒否: 仲間の傀儡ではありません target=' + targetPtr);
            return false;
        }
        var allyPS = core.resolvePlayerStateFromActor(targetPtr);
        if (allyPS.isNull() || allyPS.equals(casterPS)) {
            core.log('[TS_Transfer] ターゲット拒否: 自分自身または無効対象');
            return false;
        }
        var allySM = allyPS.add(OFFSETS.ADH_PlayerState_SpellManager).readPointer();
        if (allySM.isNull() || core.isPendingKill(allySM)) {
            return false;
        }

        var delta = readTransferDeltaForTier(allySM, castTier);
        if (!Number.isFinite(delta) || delta <= 0.0) {
            return false;
        }

        var beforeCharge = allySM.add(OFFSETS.ADH_SpellManager_SpellChargeLevel).readFloat();
        ADH_SpellManager_ModifySpellChargeLevel(allySM, delta);
        var afterCharge = allySM.add(OFFSETS.ADH_SpellManager_SpellChargeLevel).readFloat();

        // 通知なし（クライアント側効果音のみ再生）
        var beforeStr = Number.isFinite(beforeCharge) ? beforeCharge.toFixed(3) : 'NaN';
        var afterStr = Number.isFinite(afterCharge) ? afterCharge.toFixed(3) : 'NaN';
        core.log('[TS_Transfer] 段階' + tierDisplay + ' (+' + delta.toFixed(3) + ') 味方チャージ: ' +
            beforeStr + ' -> ' + afterStr);
        return true;
    }

    // ========================================================================
    // 3. 基盤ディスパッチャへのスペル登録
    // ========================================================================

    core.registerSpell({
        spec: SPELL_SPEC,
        configureCdo: configureTransferCdo,
        isValidCastingTarget: handleTransferIsValidCastingTarget,
        canCast: handleTransferCanCast,
        doSpellEffects: handleTransferDoSpellEffects,
        suppressDefaultOnCast: true,
        suppressDefaultOnExpired: true
    });
})();
