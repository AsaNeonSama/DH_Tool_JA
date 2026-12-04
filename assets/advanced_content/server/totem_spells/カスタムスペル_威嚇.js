/**
 * @file カスタムスペル「威嚇（TS_Intimidate_C）」実装パッチ。
 * 半径 30m 以内の生存非傀儡船員へ丸腰化・暗視野カメラフェード・段階別スタミナ回復遅延を適用し、
 * COND_OwnerOnly 複製信号（SanityBoostRemaining = -1.0f）およびサーバー権威 replaceFast フック 8 種で
 * 武器・アイテム・素手を含む全攻撃と抜刀・照準・リロード・投擲を完全遮断する。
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

    // 素手インベントリ種別（EInventoryType::CCT_FISTS = 0x23）
    var INVENTORY_TYPE_FISTS = 35;

    // 威嚇パラメータ（通知なし・効果音のみ・即発動 / 半径 30m = 3000 UU / 暗視野 + 段階別スタミナ回復遅延 + クライアント毎フレーム丸腰同期）
    var CONFIG = {
        intimidateCooldownSec: 240.0,
        intimidateRadiusUU: 3000.0,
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
        intimidateCleanupNullPcPollSec: 0.5
    };

    // 威嚇専用 RVA（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        ADH_HumanCharacter_ModifyStamina: 0xD5E0D0,
        APlayerController_ClientSetCameraFade: 0x2AA7C70,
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

    // 威嚇専用構造体オフセット
    var OFFSETS = {
        ADH_HumanCharacter_InventoryComponent: 0x808,
        ADH_HumanCharacter_CurrentStamina: 0xA50,
        ADH_HumanCharacter_SanityBoostRemaining: 0xFF0, // COND_OwnerOnly 複製 float（クライアント丸腰監視トリガ用）
        ADH_HumanCharacter_LastStaminaExhaustedTime: 0x102C, // UWorld::TimeSeconds 基準（0.0=遅延なし、経過 5.0 秒以内で回復停止）
        UDH_InventoryManager_HumanOwner: 0xD8,
        UDH_InventoryManager_SelectedInventory: 0xF8,
        UDH_InventoryManager_SelectedViewClass: 0x150,
        ADH_Inventory_HumanOwner: 0x268,
        ADH_Inventory_InventoryType: 0x290
    };

    // ThrallSpells[8] 定義（クライアント BP_DreadGameInstance と一致）
    var SPELL_SPEC = {
        orderIndex: 3,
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
    };

    // 威嚇専用ネイティブ関数バインディング
    var ADH_HumanCharacter_ModifyStamina = new NativeFunction(moduleBase.add(RVA.ADH_HumanCharacter_ModifyStamina), 'void', ['pointer', 'float'], { abi: 'win64', exceptions: 'propagate' });
    var APlayerController_ClientSetCameraFade = new NativeFunction(moduleBase.add(RVA.APlayerController_ClientSetCameraFade), 'void', ['pointer', 'uint8', 'uint32', 'uint64', 'float', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var FInventorySelection_GetInventory = new NativeFunction(moduleBase.add(RVA.FInventorySelection_GetInventory), 'pointer', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });

    // 再利用作業バッファ・状態テーブル
    var fadeAlphaBuf = Memory.alloc(8);
    var intimidatedHumans = new Map();
    var pendingIntimidateCleanups = new Map();

    // replaceFast 退避先の元関数ラッパー
    var origHolsterInventory = null;
    var origSelectInventory = null;
    var origUseInventory = null;
    var origAimInventory = null;
    var origReloadInventory = null;
    var origDropInventory = null;
    var origRangedHitActor = null;
    var origMeleeApplyDamage = null;

    // 常駐 NativeCallback 宣言（QuickJS GC によるトランポリン解放防止のためトップレベル固定）
    var holsterInventoryCb = new NativeCallback(handleHolsterInventory, 'void', ['pointer', 'uint8'], 'win64');
    var selectInventoryCb = new NativeCallback(handleSelectInventory, 'void', ['pointer', 'pointer'], 'win64');
    var useInventoryCb = new NativeCallback(handleUseInventory, 'void', ['pointer', 'pointer', 'pointer'], 'win64');
    var aimInventoryCb = new NativeCallback(handleAimInventory, 'void', ['pointer', 'uint8'], 'win64');
    var reloadInventoryCb = new NativeCallback(handleReloadInventory, 'void', ['pointer'], 'win64');
    var dropInventoryCb = new NativeCallback(handleDropInventory, 'void', ['pointer', 'pointer', 'pointer', 'pointer', 'int32', 'uint8', 'uint8'], 'win64');
    var rangedHitActorCb = new NativeCallback(handleRangedHitActor, 'void', ['pointer', 'pointer'], 'win64');
    var meleeApplyDamageCb = new NativeCallback(handleMeleeApplyDamage, 'void', ['pointer', 'pointer', 'pointer'], 'win64');

    var pinnedCallbacks = [
        holsterInventoryCb,
        selectInventoryCb,
        useInventoryCb,
        aimInventoryCb,
        reloadInventoryCb,
        dropInventoryCb,
        rangedHitActorCb,
        meleeApplyDamageCb
    ];

    // ========================================================================
    // 2. 威嚇状態管理・スペル実行・サーバー権威攻撃遮断ハンドラ
    // ========================================================================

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
        if (entry.ps && !entry.ps.isNull() && !core.isPendingKill(entry.ps)) {
            var fromPs = core.getControllerFromPlayerState(entry.ps);
            if (!fromPs.isNull() && !core.isPendingKill(fromPs)) {
                return fromPs;
            }
        }
        if (entry.human && !entry.human.isNull() && !core.isPendingKill(entry.human)) {
            var ctrl = entry.human.add(BASE_OFFSETS.APawn_Controller).readPointer();
            if (!ctrl.isNull() && !core.isPendingKill(ctrl) && core.isA(ctrl, core.getPlayerControllerClass())) {
                return ctrl;
            }
        }
        if (entry.pc && !entry.pc.isNull() && !core.isPendingKill(entry.pc)) {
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
        if (entry && entry.ps && !entry.ps.isNull() && !core.isPendingKill(entry.ps)) {
            var fromPs = core.getHumanFromPlayerState(entry.ps);
            if (!fromPs.isNull() && !core.isPendingKill(fromPs)) {
                return fromPs;
            }
        }
        if (pcPtr && !pcPtr.isNull() && !core.isPendingKill(pcPtr)) {
            var ctrlHuman = pcPtr.add(BASE_OFFSETS.ADH_PlayerController_ControlledHuman).readPointer();
            if (!ctrlHuman.isNull() && !core.isPendingKill(ctrlHuman) && core.isA(ctrlHuman, core.getHumanClass())) {
                return ctrlHuman;
            }
            var pawn = pcPtr.add(BASE_OFFSETS.ADH_PlayerController_Pawn).readPointer();
            if (!pawn.isNull() && !core.isPendingKill(pawn) && core.isA(pawn, core.getHumanClass())) {
                return pawn;
            }
        }
        if (entry && entry.human && !entry.human.isNull() && !core.isPendingKill(entry.human)) {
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
        if (!humanPtr || humanPtr.isNull() || core.isPendingKill(humanPtr)) {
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
        if (!pcPtr || pcPtr.isNull() || core.isPendingKill(pcPtr)) {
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
        if (!origHolsterInventory || !liveHuman || liveHuman.isNull() || !core.isHumanAlive(liveHuman)) {
            return;
        }
        try {
            var invMgr = liveHuman.add(OFFSETS.ADH_HumanCharacter_InventoryComponent).readPointer();
            if (invMgr.isNull() || core.isPendingKill(invMgr)) {
                invMgr = fallbackInvMgr || ptr(0);
            }
            if (!invMgr || invMgr.isNull() || core.isPendingKill(invMgr)) {
                return;
            }
            var selectedInv = invMgr.add(OFFSETS.UDH_InventoryManager_SelectedInventory).readPointer();
            var viewClass = invMgr.add(OFFSETS.UDH_InventoryManager_SelectedViewClass).readPointer();
            if (!selectedInv.isNull() && !core.isPendingKill(selectedInv) && viewClass.isNull()) {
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
        var hasPs = entry.ps && !entry.ps.isNull() && !core.isPendingKill(entry.ps);
        var hasPc = entry.pc && !entry.pc.isNull() && !core.isPendingKill(entry.pc);
        var hasHuman = entry.human && !entry.human.isNull() && !core.isPendingKill(entry.human);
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
            var wt = core.getWorldAndTime();
            if (!wt.world.isNull() && wt.world.toString() === core.getTrackedWorldKey()) {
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
        var wt = core.getWorldAndTime();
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
                var alive = core.isHumanAlive(entry.human);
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
            try {
                if (!r) {
                    pendingIntimidateCleanups.delete(rk);
                    continue;
                }
                if (nowTimeSec < r.nextRetryAt) {
                    continue;
                }
                var psValid = r.ps && !r.ps.isNull() && !core.isPendingKill(r.ps);
                var pcStoredValid = r.pc && !r.pc.isNull() && !core.isPendingKill(r.pc);
                var humanValid = r.human && !r.human.isNull() && !core.isPendingKill(r.human);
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
                if (!livePc.isNull() && !core.isPendingKill(livePc)) {
                    r.pc = livePc;
                    if (!psValid) {
                        var refreshedPs = livePc.add(BASE_OFFSETS.ADH_PlayerController_PlayerState).readPointer();
                        if (!refreshedPs.isNull() && !core.isPendingKill(refreshedPs) && core.isA(refreshedPs, core.getPlayerStateClass())) {
                            r.ps = refreshedPs;
                        }
                    }
                    // 冪等ハードクリア（enable=0）: 解除済みなら無害、ロスト時は暗視野を確実に強制解除
                    applyIntimidateCameraFade(livePc, false, 0.0, 0.0, 0.0, false);
                    setIntimidateRepSignal(liveHuman, false);
                    if (!liveHuman.isNull() && core.isHumanAlive(liveHuman)) {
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
            } catch (eRetry) {}
        }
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
        var wt = core.getWorldAndTime();
        if (wt.world.isNull() || wt.world.toString() !== core.getTrackedWorldKey()) {
            clearIntimidateEntry(key, entry, true, false);
            return false;
        }
        var alive = core.isHumanAlive(entry.human);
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
        if (!invMgrPtr || invMgrPtr.isNull() || core.isPendingKill(invMgrPtr)) {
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
        if (!invPtr || invPtr.isNull() || core.isPendingKill(invPtr)) {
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
        if (!invPtr || invPtr.isNull() || core.isPendingKill(invPtr)) {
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
        if (!invMgrPtr || invMgrPtr.isNull() || core.isPendingKill(invMgrPtr) || !origHolsterInventory) {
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
     * 威嚇（TS_Intimidate）の詠唱可否を判定する（術者発動型のため常に詠唱可能）。
     * @returns {boolean} 常に true。
     */
    function handleIntimidateCanCast() {
        return true;
    }

    /**
     * 威嚇（TS_Intimidate）の効果を実行し、範囲内の非傀儡船員へ丸腰化・暗視野フェード・スタミナ消費を適用する。
     * @param {NativePointer} spellPtr - UDH_TotemSpell ポインタ。
     * @param {NativePointer} targetPtr - 対象アクターポインタ（STS_CASTER のため補助基準）。
     * @returns {boolean} 発動に成功した場合は true。
     */
    function handleIntimidateDoSpellEffects(spellPtr, targetPtr) {
        var wt = core.getWorldAndTime();
        if (wt.world.isNull()) {
            return false;
        }
        core.resetRuntimeStateIfWorldChanged(wt.world);

        var casterPS = core.resolveCasterPlayerState(spellPtr, ptr(0));
        var casterHuman = core.getHumanFromPlayerState(casterPS);
        var castTier = spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var duration = CONFIG.intimidateDurationsByTier[castTier] || 5.0;

        // 術者発動型（STS_CASTER）: 術者自身を中心に範囲判定
        var center = core.getActorLocation(casterHuman);
        if (!center) {
            center = core.getActorLocation(targetPtr);
        }
        if (!center) {
            core.log('[TS_Intimidate] 発動失敗: 術者座標を取得できません');
            return false;
        }

        var spellKey = spellPtr.toString();
        var staminaDelaySec = CONFIG.intimidateStaminaRegenDelayByTier[castTier] || 0.0;
        var expireAt = wt.timeSeconds + duration;
        var allPS = core.getAllPlayerStates();
        var hitCount = 0;

        for (var i = 0; i < allPS.length; i++) {
            var ps = allPS[i];
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsThrall).readU8() !== 0) {
                continue;
            }
            if (ps.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
                continue;
            }

            var human = core.getHumanFromPlayerState(ps);
            if (!core.isHumanAlive(human)) {
                continue;
            }

            var loc = core.getActorLocation(human);
            if (!loc || core.distance3D(center, loc) > CONFIG.intimidateRadiusUU) {
                continue;
            }

            var invMgr = human.add(OFFSETS.ADH_HumanCharacter_InventoryComponent).readPointer();
            var pc = core.getControllerFromPlayerState(ps);
            if (pc.isNull()) {
                var pawnCtrl = human.add(BASE_OFFSETS.APawn_Controller).readPointer();
                if (!pawnCtrl.isNull() && !core.isPendingKill(pawnCtrl) && core.isA(pawnCtrl, core.getPlayerControllerClass())) {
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
            if (!invMgr.isNull() && !core.isPendingKill(invMgr)) {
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
        core.log('[TS_Intimidate] 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
            ' 持続=' + duration + 's スタミナ遅延=' + staminaDelaySec + 's 半径=' + CONFIG.intimidateRadiusUU + 'UU 命中=' + hitCount + '人');
        return true;
    }

    /**
     * 毎 Tick で威嚇期限切れ・死亡時のフォールバック回収、補完収刀、および有界リトライキューを駆動する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function onIntimidateTick(wt) {
        if (intimidatedHumans.size > 0) {
            var intEntries = Array.from(intimidatedHumans.entries());
            for (var i = 0; i < intEntries.length; i++) {
                var ik = intEntries[i][0];
                var ie = intEntries[i][1];
                try {
                    var ieAlive = ie ? core.isHumanAlive(ie.human) : false;
                    if (!ie || wt.timeSeconds >= ie.expireTime || !ieAlive) {
                        clearIntimidateEntry(ik, ie, !ieAlive, true);
                    } else if (!ie.thirdPersonHolstered && ie.invMgr && !ie.invMgr.isNull() && !core.isPendingKill(ie.invMgr)) {
                        // 被弾瞬間の攻撃後硬直等で初回収刀が弾かれた個体のみ 1 回補完収刀
                        try {
                            forceHolsterNow(ie.invMgr);
                            if (ie.invMgr.add(OFFSETS.UDH_InventoryManager_SelectedViewClass).readPointer().isNull()) {
                                ie.thirdPersonHolstered = true;
                            }
                        } catch (eHol) {}
                    }
                } catch (eInt) {}
            }
        }
        tickPendingIntimidateCleanups(wt.timeSeconds);
    }

    /**
     * 威嚇中プレイヤー死亡時に暗視野フェードと丸腰信号を即時解除する。
     * @param {NativePointer} charPtr - 死亡した ADH_Character ポインタ。
     */
    function handleIntimidateOnDied(charPtr) {
        if (!charPtr || charPtr.isNull()) {
            return;
        }
        var intKey = charPtr.toString();
        var intEntry = intimidatedHumans.get(intKey);
        if (intEntry) {
            clearIntimidateEntry(intKey, intEntry, true, true);
        }
    }

    /**
     * ワールド切替時に威嚇状態と回収リトライキューを全解除する。
     */
    function handleIntimidateWorldReset() {
        var oldIntEntries = Array.from(intimidatedHumans.entries());
        for (var oi = 0; oi < oldIntEntries.length; oi++) {
            clearIntimidateEntry(oldIntEntries[oi][0], oldIntEntries[oi][1], true, false);
        }
        intimidatedHumans.clear();
        pendingIntimidateCleanups.clear();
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
     * 威嚇中のアイテム・武器・素手の全使用（攻撃）要求をサーバー権威で遮断し、収刀状態を維持する。
     * @param {NativePointer} invMgr - UDH_InventoryManager ポインタ。
     * @param {NativePointer} transformPtr - 使用位置 FTransform ポインタ。
     * @param {NativePointer} useStatePtr - 使用状態ポインタ。
     */
    function handleUseInventory(invMgr, transformPtr, useStatePtr) {
        try {
            if (isHumanIntimidated(getInvHumanOwner(invMgr))) {
                forceHolsterNow(invMgr);
                return;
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
     * 威嚇中の近接ダメージ RPC（武器・素手を含む全近接攻撃）をサーバー権威で完全遮断する。
     * @param {NativePointer} weaponPtr - ADH_Weapon_Melee ポインタ。
     * @param {NativePointer} hitsArrayPtr - ヒット結果配列ポインタ。
     * @param {NativePointer} attackStatePtr - 攻撃状態ポインタ。
     */
    function handleMeleeApplyDamage(weaponPtr, hitsArrayPtr, attackStatePtr) {
        try {
            if (isHumanIntimidated(getInventoryHumanOwner(weaponPtr))) {
                return;
            }
        } catch (e) {}
        if (origMeleeApplyDamage) {
            origMeleeApplyDamage(weaponPtr, hitsArrayPtr, attackStatePtr);
        }
    }

    // ========================================================================
    // 3. 威嚇専用フック登録・基盤ディスパッチャ登録
    // ========================================================================

    // 威嚇用インベントリ強制丸腰・攻撃権威遮断フック（replaceFast: onLeave 消費 0）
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

    // QuickJS GC 保護のため基盤の常駐配列へも参照を保持
    core.pinnedCallbacks.push.apply(core.pinnedCallbacks, pinnedCallbacks);

    core.registerSpell({
        spec: SPELL_SPEC,
        canCast: handleIntimidateCanCast,
        doSpellEffects: handleIntimidateDoSpellEffects,
        onExpired: handleIntimidateOnExpired,
        suppressDefaultOnCast: true,
        suppressDefaultOnExpired: true,
        onTick: onIntimidateTick,
        onDied: handleIntimidateOnDied,
        onWorldReset: handleIntimidateWorldReset
    });
})();
