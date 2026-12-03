/**
 * @file カスタムスペル「船体爆破（TS_BoomShip_C）」実装パッチ。
 * 詠唱段階（1〜3）に応じて軍艦（ADH_Warship）へ 2 / 4 / 6 箇所の破口を生成する。
 * 前提: カスタムスペル_基盤.js（globalThis.__dhTotemSpells）が先に読み込まれていること。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・スペル定義・ネイティブ関数
    // ========================================================================
    var core = globalThis.__dhTotemSpells;
    if (!core) {
        return;
    }

    var moduleBase = core.moduleBase;
    var OFFSETS = core.OFFSETS;

    // 船体爆破パラメータ（即時効果型: 0.35s のみ ActiveSpells に滞留して CastSound 配信後に即満了）
    var CONFIG = {
        boomShipCooldownSec: 300.0,
        boomShipDurationSec: 0.35,
        boomShipBreachesByTier: {
            2: { count: 2, radius: 500.0 },
            3: { count: 4, radius: 1000.0 },
            4: { count: 6, radius: 1500.0 }
        }
    };

    // 船体爆破専用 RVA（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        UDH_GameplayStatics_GetWarship: 0xE91C00,
        ADH_Warship_SpawnBreaches: 0xE84F90
    };

    // ThrallSpells[6] 定義（クライアント BP_DreadGameInstance と一致）
    var SPELL_SPEC = {
        orderIndex: 1,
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
            2: CONFIG.boomShipDurationSec,
            3: CONFIG.boomShipDurationSec,
            4: CONFIG.boomShipDurationSec
        },
        maxConcurrentPerPlayer: 0,
        allowCorpse: 0,
        allowDoppelganger: 0
    };

    var UDH_GameplayStatics_GetWarship = new NativeFunction(
        moduleBase.add(RVA.UDH_GameplayStatics_GetWarship),
        'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' }
    );
    var ADH_Warship_SpawnBreaches = new NativeFunction(
        moduleBase.add(RVA.ADH_Warship_SpawnBreaches),
        'void', ['pointer', 'pointer', 'int32', 'pointer', 'float'], { abi: 'win64', exceptions: 'propagate' }
    );

    // ========================================================================
    // 2. スペル判定・実行ロジック
    // ========================================================================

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
        return !warship.isNull() && !core.isPendingKill(warship);
    }

    /**
     * 船体爆破（TS_BoomShip）の効果を実行し、詠唱段階に応じた破口を軍艦へ生成する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @returns {boolean} 破口生成に成功した場合は true。
     */
    function handleBoomShipDoSpellEffects(spellPtr) {
        if (!spellPtr || spellPtr.isNull()) {
            return false;
        }
        var casterPS = core.resolveCasterPlayerState(spellPtr, ptr(0));
        var casterPawn = core.getHumanFromPlayerState(casterPS);
        if (casterPawn.isNull()) {
            casterPawn = core.getCurrentPawnFromPlayerState(casterPS);
        }
        var ctx = !casterPawn.isNull() ? casterPawn : spellPtr;
        var warship = UDH_GameplayStatics_GetWarship(ctx);
        if (warship.isNull() || core.isPendingKill(warship)) {
            core.log('[TS_BoomShip] 発動失敗: 軍艦(Warship)が見つかりません');
            return false;
        }
        var shipLoc = core.getActorLocation(warship);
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
        core.log('[TS_BoomShip] 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
            ' 破口数=' + tierSpec.count + ' 半径=' + tierSpec.radius);
        return true;
    }

    // ========================================================================
    // 3. 基盤ディスパッチャへのスペル登録
    // ========================================================================

    core.registerSpell({
        spec: SPELL_SPEC,
        canCast: handleBoomShipCanCast,
        doSpellEffects: handleBoomShipDoSpellEffects,
        suppressDefaultOnCast: true,
        suppressDefaultOnExpired: true
    });
})();
