/**
 * @file スペルチャージ初期値補正パッチ（デフォルト自動注入）。
 * 初期インベントリ付与時に全プレイヤーのスペルチャージ量へ初期ボーナスを加算する。
 */
(function () {
    'use strict';

    // ========================================================================
    // 1. 定数・設定・RVA・オフセット・アドレス
    // ========================================================================
    var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
    var serverModule = Process.findModuleByName(MODULE_NAME);
    var moduleBase = serverModule ? serverModule.base : null;
    if (!moduleBase || moduleBase.isNull()) {
        return;
    }

    var CONFIG = {
        initialSpellChargeBonus: 0.06
    };

    var RVA = {
        ADH_HumanCharacter_AddStartingInventory: 0xD46F10
    };

    var OFFSETS = {
        pawnPlayerState: 0x240,
        playerStateSpellManager: 0x488,
        spellManagerChargeLevel: 0x284
    };

    var addStartingInventoryAddr = moduleBase.add(RVA.ADH_HumanCharacter_AddStartingInventory);

    // ========================================================================
    // 2. 補助関数・フックハンドラ
    // ========================================================================

    /**
     * 指定した SpellManager のスペルチャージ量へ初期ボーナスを加算する。
     * @param {NativePointer} spellManager - 対象の ADH_SpellManager ポインタ。
     */
    function addInitialSpellCharge(spellManager) {
        if (!spellManager || spellManager.isNull()) {
            return;
        }
        var chargePtr = spellManager.add(OFFSETS.spellManagerChargeLevel);
        var currentCharge = chargePtr.readFloat();
        if (!Number.isFinite(currentCharge)) {
            return;
        }
        chargePtr.writeFloat(currentCharge + CONFIG.initialSpellChargeBonus);
    }

    /**
     * ADH_HumanCharacter::AddStartingInventory 入口フック。
     * プレイヤーの SpellManager を取得してスペルチャージ初期値を補正する。
     * @param {NativePointer[]} args - フック引数配列（args[0] は ADH_HumanCharacter*）。
     */
    function onAddStartingInventoryEnter(args) {
        try {
            var humanCharacter = args[0];
            if (!humanCharacter || humanCharacter.isNull()) {
                return;
            }
            var playerState = humanCharacter.add(OFFSETS.pawnPlayerState).readPointer();
            if (playerState.isNull()) {
                return;
            }
            var spellManager = playerState.add(OFFSETS.playerStateSpellManager).readPointer();
            addInitialSpellCharge(spellManager);
        } catch (e) {}
    }

    // ========================================================================
    // 3. フック登録・初期化処理
    // ========================================================================
    Interceptor.attach(addStartingInventoryAddr, {
        onEnter: onAddStartingInventoryEnter
    });
})();
