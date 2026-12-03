/**
 * @file カスタムスペル「テレポート（TS_Teleport_C）」実装パッチ。
 * 指定したトーテム（ADH_ThrallTotem）位置へ瞬間移動し、投獄中なら
 * 「牢獄扉を閉鎖・施錠したまま囚人解放 → 同一 Tick で即座に霊界入場（無敵・透明化・隙 0ms）→ 遅延後に牢獄扉を開放 → 転移実行 → 霊界解除」
 * の順でゲームスレッド制御を行い、ニトログリセリン所持時は段階に応じた破壊／耐久 0 化、段階別体力倍率、および霊界入場・解除演出を実行する。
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

    // テレポートパラメータ（すべて UWorld::TimeSeconds 駆動で slomo 不変）
    var CONFIG = {
        teleportCooldownSec: 120.0,
        // ActiveSpells 滞留時間（CastSound 配信に十分な 0.35s で満了させ即クールダウン状態へ移行）
        teleportSpellActiveSec: 0.35,
        // 詠唱開始から転移実行までの霊界潜航ディレイ（onTeleportTick で独立制御）
        teleportDelaySec: 2.0,
        teleportHealthFactorByTier: { 2: 0.8, 3: 0.9, 4: 1.0 },
        teleportSpiritWalkFallbackSec: 2.6,
        teleportSpiritWalkExitDelaySec: 0.15,
        spiritWalkNativeTimerMarginSec: 0.25,
        brigDoorOpenDelaySec: 0.30 // 霊界入場（T=0.00s）がサーバー・クライアント双方へ到達した後に牢獄扉を開放する待機秒
    };

    // テレポート専用 RVA（DreadHungerServer-Win64-Shipping.pdb 照合済）
    var RVA = {
        ADH_ThrallTotem_GetPrivateStaticClass: 0xEF76F0,
        ADH_PrisonerPawn_GetPrivateStaticClass: 0xEF3D00,
        ADH_NitroInventory_GetPrivateStaticClass: 0xEE4FE0,
        AActor_K2_TeleportTo: 0x22E14B0,
        AActor_TeleportTo: 0x22EB150,
        AActor_ForceNetUpdate: 0x22D8050,
        UActorComponent_SetActive: 0x2406C90,
        TMulticastScriptDelegate_RemoveAll: 0xD6BBF0,
        ADH_PlayerController_GetRealPrisonerPawn: 0xE3A3A0,
        ADH_PrisonerPawn_GetBrig: 0xE6B350,
        ADH_BrigCell_FreePrisoner: 0xE69380,
        ADH_DoorActor_IsOpen: 0xDD3E40,
        ADH_DoorActor_SetOpen: 0xDE3A30,
        UDH_DoorLockComponent_SetIsLocked: 0xDE36B0,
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
        ADH_PlayerState_DeathCount: 0x630,
        ADH_Character_CurrentHealth: 0x94C,
        ADH_HumanCharacter_bSpiritWalking: 0xC71,
        ADH_HumanCharacter_SpiritWalkTimerHandle: 0xD50,
        ADH_PrisonerPawn_bIsDead: 0x34C,
        ADH_BrigCell_bHasFreedPrisoner: 0x2B0,
        ADH_BrigCell_Prisoner: 0x2F0,
        ADH_BrigCell_BrigDoor: 0x300,
        ADH_BrigDoor_UnlockComponent: 0x3A8,
        ADH_BrigDoor_InventoryComponent: 0x3B0,
        UDH_CraftingComponent_OnProjectStarted: 0x130,
        UDH_CraftingComponent_OnProjectComplete: 0x150,
        ADH_DoorActor_LockComponent: 0x238,
        UDH_DoorLockComponent_bLocked: 0x50A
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
        durationMap: { 1: 0.0, 2: CONFIG.teleportSpellActiveSec, 3: CONFIG.teleportSpellActiveSec, 4: CONFIG.teleportSpellActiveSec },
        maxConcurrentPerPlayer: 0,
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
    var UActorComponent_SetActive = new NativeFunction(moduleBase.add(RVA.UActorComponent_SetActive), 'void', ['pointer', 'uint8', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var TMulticastScriptDelegate_RemoveAll = new NativeFunction(moduleBase.add(RVA.TMulticastScriptDelegate_RemoveAll), 'void', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PlayerController_GetRealPrisonerPawn = new NativeFunction(moduleBase.add(RVA.ADH_PlayerController_GetRealPrisonerPawn), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_PrisonerPawn_GetBrig = new NativeFunction(moduleBase.add(RVA.ADH_PrisonerPawn_GetBrig), 'pointer', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_BrigCell_FreePrisoner = new NativeFunction(moduleBase.add(RVA.ADH_BrigCell_FreePrisoner), 'uint8', ['pointer', 'pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_DoorActor_IsOpen = new NativeFunction(moduleBase.add(RVA.ADH_DoorActor_IsOpen), 'uint8', ['pointer'], { abi: 'win64', exceptions: 'propagate' });
    var ADH_DoorActor_SetOpen = new NativeFunction(moduleBase.add(RVA.ADH_DoorActor_SetOpen), 'void', ['pointer', 'uint8', 'pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
    var UDH_DoorLockComponent_SetIsLocked = new NativeFunction(moduleBase.add(RVA.UDH_DoorLockComponent_SetIsLocked), 'void', ['pointer', 'uint8'], { abi: 'win64', exceptions: 'propagate' });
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
        nitroInventory: ptr(0)
    };
    var activeTeleportTargets = new Map();
    var pendingBrigDoorOpens = new Map();
    var teleportSpiritWalkMap = new Map();

    // ========================================================================
    // 2. 補助関数・CDO 設定・牢獄閉鎖維持解放→即時霊界入場→遅延開扉→転移実行ロジック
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
     * PlayerState が切断済み状態か判定する。
     * @param {NativePointer} psPtr - 判定対象の ADH_PlayerState ポインタ。
     * @returns {boolean} 無効・PendingKill・切断済みの場合は true。
     */
    function isPlayerDisconnected(psPtr) {
        if (!psPtr || psPtr.isNull() || core.isPendingKill(psPtr)) {
            return true;
        }
        return psPtr.add(BASE_OFFSETS.ADH_PlayerState_bIsDisconnected).readU8() !== 0;
    }

    /**
     * PlayerState が永久霊体（DeathCount >= 2）状態か判定する。
     * @param {NativePointer} psPtr - 判定対象の ADH_PlayerState ポインタ。
     * @returns {boolean} 2 回以上死亡している場合は true。
     */
    function isPermanentGhost(psPtr) {
        if (!psPtr || psPtr.isNull() || core.isPendingKill(psPtr)) {
            return false;
        }
        return psPtr.add(OFFSETS.ADH_PlayerState_DeathCount).readS32() >= 2;
    }

    /**
     * 対象トーテムが有効な ADH_ThrallTotem かつ有限座標を持つか検証し、座標を返す。
     * @param {NativePointer} totemPtr - 検証対象のトーテムアクターポインタ。
     * @returns {{x: number, y: number, z: number}|null} 有効なトーテム座標（無効時は null）。
     */
    function getValidTotemLocation(totemPtr) {
        if (!totemPtr || totemPtr.isNull() || core.isPendingKill(totemPtr)) {
            return null;
        }
        if (!core.isA(totemPtr, getThrallTotemClass())) {
            return null;
        }
        var loc = core.getActorLocation(totemPtr);
        if (!loc || !Number.isFinite(loc.x) || !Number.isFinite(loc.y) || !Number.isFinite(loc.z)) {
            return null;
        }
        return loc;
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
     * テレポート演出用の霊界歩行へ安全に入場させ、自動解除監視テーブルへ登録する。
     * 既に外部（通常の霊界歩行スキル等）で霊界歩行中の場合は既存タイマーを上書きせず維持する。
     * @param {NativePointer} humanPtr - 対象の ADH_HumanCharacter ポインタ。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     * @param {number} fallbackSec - 解除フォールバックまでの秒数。
     * @returns {boolean} 霊界状態が有効（既存霊界含む）であれば true。
     */
    function enterTeleportSpiritWalk(humanPtr, casterPS, wt, fallbackSec) {
        if (!core.isHumanAlive(humanPtr) || isPermanentGhost(casterPS) || !wt || wt.world.isNull()) {
            return false;
        }
        var hKey = humanPtr.toString();
        var clampedFallback = (Number.isFinite(fallbackSec) && fallbackSec > 0.2)
            ? fallbackSec
            : CONFIG.teleportSpiritWalkFallbackSec;
        var targetExitAt = wt.timeSeconds + clampedFallback;

        if (humanPtr.add(OFFSETS.ADH_HumanCharacter_bSpiritWalking).readU8() !== 0) {
            var existing = teleportSpiritWalkMap.get(hKey);
            if (existing) {
                existing.casterPS = casterPS;
                if (targetExitAt > existing.exitAt) {
                    existing.exitAt = targetExitAt;
                }
                // 連続再詠唱時は前回詠唱のネイティブ自動終了タイマー（+0xD50）を解除し、
                // 転移完了前に EndSpiritWalk で途中解除・スタミナ全消費される事故を防止する
                clearSpiritWalkTimer(humanPtr);
            }
            return true;
        }

        clearSpiritWalkTimer(humanPtr);
        // ネイティブ自動終了タイマーは JS 解除時刻より少し長めに設定し、通常の解除時に
        // EndSpiritWalk のスタミナ全消費を避けつつ、万一の異常時も霊界固着を防ぐ
        ADH_HumanCharacter_SetIsSpiritWalking(
            humanPtr,
            1,
            clampedFallback + CONFIG.spiritWalkNativeTimerMarginSec
        );
        AActor_ForceNetUpdate(humanPtr);
        teleportSpiritWalkMap.set(hKey, {
            human: humanPtr,
            casterPS: casterPS,
            exitAt: targetExitAt
        });
        return true;
    }

    /**
     * テレポート用に開始した霊界歩行を即座に安全解除する（永久霊体は操作しない）。
     * @param {NativePointer} humanPtr - 解除対象の ADH_HumanCharacter ポインタ。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     */
    function exitTeleportSpiritWalkNow(humanPtr, casterPS) {
        if (!humanPtr || humanPtr.isNull()) {
            return;
        }
        var hKey = humanPtr.toString();
        var tracked = teleportSpiritWalkMap.get(hKey);
        if (!tracked) {
            return;
        }
        teleportSpiritWalkMap.delete(hKey);
        var psToCheck = (casterPS && !casterPS.isNull()) ? casterPS : tracked.casterPS;
        if (!core.isHumanAlive(humanPtr) || isPermanentGhost(psToCheck)) {
            return;
        }
        clearSpiritWalkTimer(humanPtr);
        if (humanPtr.add(OFFSETS.ADH_HumanCharacter_bSpiritWalking).readU8() !== 0) {
            ADH_HumanCharacter_SetIsSpiritWalking(humanPtr, 0, 0.0);
            AActor_ForceNetUpdate(humanPtr);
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
     * テレポート CDO の有効ターゲットクラスへ BP_Totem（取得失敗時は ADH_ThrallTotem）を設定する。
     * @param {NativePointer} cdo - TS_Teleport_C の ClassDefaultObject ポインタ。
     */
    function configureTeleportCdo(cdo) {
        var totemCls = core.loadVanillaClass(VANILLA_PATHS.BP_Totem);
        if (totemCls.isNull()) {
            totemCls = getThrallTotemClass();
        }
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
            // FreePrisoner は切断済みプレイヤーを拒否し、永久霊体（DeathCount >= 2）は牢獄対象外
            if (isPlayerDisconnected(casterPS) || isPermanentGhost(casterPS)) {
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
     * 牢獄扉の解錠クラフトおよびインベントリコンポーネントを無効化し、解錠完了デリゲートによる
     * 二重 FreePrisoner 発火を防止する（LockComponent の施錠状態と扉閉鎖状態は維持する）。
     * ADH_BrigCell::FreePrisoner (0xE69443..0xE6949A) と同一の無効化手順。
     * @param {NativePointer} brigDoorPtr - 対象の ADH_BrigDoor ポインタ。
     */
    function deactivateBrigDoorUnlockComponents(brigDoorPtr) {
        if (!brigDoorPtr || brigDoorPtr.isNull() || core.isPendingKill(brigDoorPtr)) {
            return;
        }
        var invComp = brigDoorPtr.add(OFFSETS.ADH_BrigDoor_InventoryComponent).readPointer();
        if (!invComp.isNull() && !core.isPendingKill(invComp)) {
            UActorComponent_SetActive(invComp, 0, 0);
        }
        var unlockComp = brigDoorPtr.add(OFFSETS.ADH_BrigDoor_UnlockComponent).readPointer();
        if (!unlockComp.isNull() && !core.isPendingKill(unlockComp)) {
            TMulticastScriptDelegate_RemoveAll(
                unlockComp.add(OFFSETS.UDH_CraftingComponent_OnProjectStarted),
                brigDoorPtr
            );
            TMulticastScriptDelegate_RemoveAll(
                unlockComp.add(OFFSETS.UDH_CraftingComponent_OnProjectComplete),
                brigDoorPtr
            );
            UActorComponent_SetActive(unlockComp, 0, 0);
        }
    }

    /**
     * 閉鎖維持していた牢獄扉を解錠・開放して即時レプリケーションする。
     * 無限復活 MOD 等により扉が差し替えられた場合は新規扉を再操作しない。
     * @param {NativePointer} brigPtr - 対象の ADH_BrigCell ポインタ。
     * @param {NativePointer} expectedDoorPtr - 解放時に追跡していた ADH_BrigDoor ポインタ。
     * @param {NativePointer} instigatorPtr - 開扉起案アクター（無効時は brigPtr へフォールバック）。
     * @returns {boolean} 対象扉の解錠・開放または開扉確認を完了した場合は true。
     */
    function openBrigDoorNow(brigPtr, expectedDoorPtr, instigatorPtr) {
        if (!brigPtr || brigPtr.isNull() || core.isPendingKill(brigPtr)) {
            return false;
        }
        if (!expectedDoorPtr || expectedDoorPtr.isNull() || core.isPendingKill(expectedDoorPtr)) {
            return false;
        }
        var currentBrigDoor = brigPtr.add(OFFSETS.ADH_BrigCell_BrigDoor).readPointer();
        if (!currentBrigDoor.equals(expectedDoorPtr)) {
            return false;
        }
        var lockComp = expectedDoorPtr.add(OFFSETS.ADH_DoorActor_LockComponent).readPointer();
        if (!lockComp.isNull() && !core.isPendingKill(lockComp) &&
            lockComp.add(OFFSETS.UDH_DoorLockComponent_bLocked).readU8() !== 0) {
            UDH_DoorLockComponent_SetIsLocked(lockComp, 0);
        }
        if ((ADH_DoorActor_IsOpen(expectedDoorPtr) & 1) === 0) {
            // ADH_DoorActor::SetOpen (0xDE3A30) は OpenInstigator == nullptr で即 return するため非 NULL を保証
            var validInstigator = (instigatorPtr && !instigatorPtr.isNull() && !core.isPendingKill(instigatorPtr))
                ? instigatorPtr
                : brigPtr;
            ADH_DoorActor_SetOpen(expectedDoorPtr, 1, validInstigator, 0);
        }
        if (!core.isPendingKill(expectedDoorPtr)) {
            AActor_ForceNetUpdate(expectedDoorPtr);
        }
        return true;
    }

    /**
     * 牢獄扉が閉鎖中であれば施錠・閉鎖状態（銃弾遮断・視線遮断）を維持したまま囚人を解放し、
     * 新規スポーンされた ADH_HumanCharacter を返す。扉が既に開放済みの場合はそのまま解放する。
     * @param {NativePointer} brigPtr - 対象の ADH_BrigCell ポインタ。
     * @param {NativePointer} casterPS - 術者の ADH_PlayerState ポインタ。
     * @returns {{ok: boolean, human: NativePointer, brigDoor: NativePointer, doorHeldClosed: boolean, wasDoorAlreadyOpen: boolean}} 解放結果。
     */
    function freePrisonerKeepingDoorClosed(brigPtr, casterPS) {
        var result = {
            ok: false,
            human: ptr(0),
            brigDoor: ptr(0),
            doorHeldClosed: false,
            wasDoorAlreadyOpen: false
        };
        if (!brigPtr || brigPtr.isNull() || core.isPendingKill(brigPtr)) {
            return result;
        }
        var brigDoorSlot = brigPtr.add(OFFSETS.ADH_BrigCell_BrigDoor);
        var brigDoor = brigDoorSlot.readPointer();
        var hasValidDoor = !brigDoor.isNull() && !core.isPendingKill(brigDoor);
        if (hasValidDoor) {
            result.brigDoor = brigDoor;
            result.wasDoorAlreadyOpen = (ADH_DoorActor_IsOpen(brigDoor) & 1) !== 0;
        }

        // 扉が閉鎖中の場合は FreePrisoner 呼び出し中のみ BrigDoor (+0x300) を一時的に NULL 退避し、
        // FreePrisoner 内の SetIsLocked(false) / SetOpen(true)（0xE69433..0xE694C2）をスキップさせて
        // 囚人解放・新規 ADH_HumanCharacter スポーン中も扉を施錠・閉鎖（コリジョン有効）のまま維持する。
        // フック追加ゼロ（onLeave 消費 0）のため 無限復活.js の SetOpen フックとも競合しない。
        var holdClosed = hasValidDoor && !result.wasDoorAlreadyOpen;
        var freed = 0;
        if (holdClosed) {
            brigDoorSlot.writePointer(ptr(0));
            try {
                freed = ADH_BrigCell_FreePrisoner(brigPtr, casterPS);
            } finally {
                if (brigDoorSlot.readPointer().isNull()) {
                    brigDoorSlot.writePointer(brigDoor);
                }
            }
        } else {
            freed = ADH_BrigCell_FreePrisoner(brigPtr, casterPS);
        }

        if ((freed & 1) === 0) {
            return result;
        }

        if (holdClosed) {
            // 閉鎖待機中に他プレイヤーの解錠クラフト完了で二重 FreePrisoner が走らないよう
            // UnlockComponent / InventoryComponent のみ先行無効化する（施錠・閉鎖状態は維持）
            deactivateBrigDoorUnlockComponents(brigDoor);
            result.doorHeldClosed = true;
        } else if (hasValidDoor) {
            // 既に開放済みだった場合は差し替え未発生時のみ確実な開扉状態を確認して即時レプリケーション
            openBrigDoorNow(brigPtr, brigDoor, casterPS);
        }

        var freedHuman = core.getHumanFromPlayerState(casterPS);
        if (core.isHumanAlive(freedHuman)) {
            result.human = freedHuman;
        }
        result.ok = true;
        return result;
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
     * ニトログリセリン処理・瞬間移動・段階 1 トーテム破壊・段階別体力倍率・霊界解除予約を一括実行する。
     * @param {{totem: NativePointer, castTier: number, fromBrig: boolean}} tp - テレポート実行コンテキスト。
     * @param {NativePointer} humanPtr - 転移対象の ADH_HumanCharacter ポインタ。
     * @param {{x: number, y: number, z: number}} totemLoc - 転移先トーテムのワールド座標。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function completeTeleportTransfer(tp, humanPtr, totemLoc, wt) {
        // ニトログリセリン所持時の破壊／耐久 0 処理
        var selectedInv = ADH_HumanCharacter_GetSelectedInventory(humanPtr);
        if (!selectedInv.isNull() && !core.isPendingKill(selectedInv) && core.isA(selectedInv, getNitroInventoryClass())) {
            if (tp.castTier === 2) {
                ADH_Inventory_DecreaseItemStack(selectedInv, 1, 0, 1);
            } else {
                ADH_Inventory_SetDurability(selectedInv, 0.0);
            }
        }

        var teleported = executeActorTeleport(humanPtr, totemLoc);
        if (teleported) {
            // 段階 1（TST_ONE）のみトーテムを破壊
            if (tp.castTier === 2 && !core.isPendingKill(tp.totem)) {
                ADH_DestructibleActor_BreakApart(tp.totem, 0);
            }

            // 段階別体力倍率（段階 1=0.8, 段階 2=0.9, 段階 3=1.0）
            var hpFactor = CONFIG.teleportHealthFactorByTier[tp.castTier];
            if (typeof hpFactor === 'number' && hpFactor > 0.0 && hpFactor < 1.0) {
                var curHp = humanPtr.add(OFFSETS.ADH_Character_CurrentHealth).readFloat();
                if (Number.isFinite(curHp) && curHp > 0.0) {
                    ADH_Character_SetCurrentHealth(humanPtr, curHp * hpFactor);
                }
            }
            core.log('[TS_Teleport] 転移完了 段階' + (tp.castTier >= 2 ? (tp.castTier - 1) : 0) +
                (tp.fromBrig ? ' [霊界先行→開扉→転移]' : '') +
                ' dest=(' + totemLoc.x.toFixed(0) + ',' + totemLoc.y.toFixed(0) + ',' + (totemLoc.z + 100).toFixed(0) + ')');
        } else {
            core.log('[TS_Teleport] 転移失敗 human=' + humanPtr +
                ' dest=(' + totemLoc.x.toFixed(0) + ',' + totemLoc.y.toFixed(0) + ',' + (totemLoc.z + 100).toFixed(0) + ')');
        }

        scheduleSpiritWalkExit(humanPtr, wt);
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
        if (isPlayerDisconnected(casterPS)) {
            return false;
        }
        if (casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() === 0) {
            return true;
        }
        // 死亡後の牢獄収容中は ADH_PlayerState::bIsDead が 1 のまま維持されるため、生存囚人かつ有効セルかを検証
        return getLivingBrigPrisonerAndCell(casterPS) !== null;
    }

    /**
     * テレポート（TS_Teleport）の詠唱開始処理を行う。
     * 牢獄収容中なら扉を閉鎖・施錠したまま囚人を解放し、同一 Tick（T=0.00s・隙 0ms）で即座に
     * 霊界歩行へ入場させて銃撃無敵・透明化を成立させた後、短時間遅延で牢獄扉を開放する。
     * フィールド生存中は即座に霊界入場する。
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

        if (!getValidTotemLocation(targetPtr)) {
            return false;
        }

        var casterPS = core.resolveCasterPlayerState(spellPtr, ptr(0));
        if (casterPS.isNull() || core.isPendingKill(casterPS) || isPlayerDisconnected(casterPS)) {
            return false;
        }

        var isDeadFlag = casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0;
        var brigInfo = getLivingBrigPrisonerAndCell(casterPS);
        if (isDeadFlag && !brigInfo) {
            return false;
        }

        var castTier = spellPtr.add(BASE_OFFSETS.UDH_TotemSpell_CastTier).readU8();
        var casterKey = casterPS.toString();
        var prevTp = activeTeleportTargets.get(casterKey);
        var executeAt = wt.timeSeconds + CONFIG.teleportDelaySec;

        // 牢獄収容中（分身操作中を含む）:
        // 1) 牢獄扉を閉鎖・施錠のまま FreePrisoner で新規 ADH_HumanCharacter をスポーン・憑依（銃撃遮断）
        // 2) 同一 Tick（T=0.00s・隙 0ms）で即座に SetIsSpiritWalking(true) + ForceNetUpdate（無敵・透明化・初期レプリケーション済）
        // 3) brigDoorOpenDelaySec (0.30s) 後に牢獄扉を解錠・開放（onTeleportTick）
        // 4) スペル本体は 0.35s で ActiveSpells から満了し、T=2.00s に onTeleportTick がトーテムへ転移・+0.15s 後に霊界解除
        if (brigInfo) {
            var prevPendingDoor = pendingBrigDoorOpens.get(casterKey);
            if (prevPendingDoor) {
                pendingBrigDoorOpens.delete(casterKey);
                openBrigDoorNow(prevPendingDoor.brig, prevPendingDoor.brigDoor, prevPendingDoor.casterPS);
            }

            var releaseRes = freePrisonerKeepingDoorClosed(brigInfo.brig, casterPS);
            if (!releaseRes.ok) {
                core.log('[TS_Teleport] 牢獄解放失敗のため詠唱中断 brig=' + brigInfo.brig);
                return false;
            }

            if (!core.isHumanAlive(releaseRes.human)) {
                if (releaseRes.doorHeldClosed) {
                    openBrigDoorNow(brigInfo.brig, releaseRes.brigDoor, casterPS);
                }
                core.log('[TS_Teleport] 牢獄解放後の人間アクター無効のため中断 brig=' + brigInfo.brig);
                return false;
            }

            // 同一 Tick（T=0.00s）で即座に霊界入場:
            // ADH_HumanCharacter::TakeDamage (0xD73DBA) は bSpiritWalking != 0 で即 0.0f を返し、
            // UpdateSpiritWalking (0xD79890) が同一フレームでコリジョンを SpiritWalking へ切り替えるため被弾の隙は 0ms
            var swEntered = enterTeleportSpiritWalk(
                releaseRes.human,
                casterPS,
                wt,
                CONFIG.teleportSpiritWalkFallbackSec
            );
            if (!swEntered) {
                if (releaseRes.doorHeldClosed) {
                    openBrigDoorNow(brigInfo.brig, releaseRes.brigDoor, casterPS);
                }
                core.log('[TS_Teleport] 牢獄解放後の霊界入場失敗のため中断 human=' + releaseRes.human);
                return false;
            }

            if (prevTp && prevTp.human && !prevTp.human.isNull() && !prevTp.human.equals(releaseRes.human)) {
                exitTeleportSpiritWalkNow(prevTp.human, prevTp.casterPS);
            }

            activeTeleportTargets.set(casterKey, {
                totem: targetPtr,
                casterPS: casterPS,
                human: releaseRes.human,
                castTier: castTier,
                fromBrig: true,
                executeAt: executeAt
            });

            if (releaseRes.doorHeldClosed) {
                pendingBrigDoorOpens.set(casterKey, {
                    brig: brigInfo.brig,
                    brigDoor: releaseRes.brigDoor,
                    casterPS: casterPS,
                    human: releaseRes.human,
                    openAt: wt.timeSeconds + CONFIG.brigDoorOpenDelaySec
                });
                core.log('[TS_Teleport] 詠唱開始 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
                    ' [先霊界入場(0ms)→開扉待機 ' + CONFIG.brigDoorOpenDelaySec.toFixed(2) + 's] target=' + targetPtr);
            } else {
                core.log('[TS_Teleport] 詠唱開始 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
                    ' [扉開放済・先霊界入場(0ms)] target=' + targetPtr);
            }
            return true;
        }

        // フィールド生存中: 連続再詠唱時は同一術者の未完了転移を安全に上書き更新し、霊界入場を維持・延長する
        var human = core.getHumanFromPlayerState(casterPS);
        if (prevTp && prevTp.human && !prevTp.human.isNull() && !prevTp.human.equals(human)) {
            exitTeleportSpiritWalkNow(prevTp.human, prevTp.casterPS);
        }
        var existingBrigDoor = pendingBrigDoorOpens.get(casterKey);
        if (existingBrigDoor && existingBrigDoor.human && !existingBrigDoor.human.isNull() &&
            (!human || human.isNull() || !existingBrigDoor.human.equals(human))) {
            pendingBrigDoorOpens.delete(casterKey);
            openBrigDoorNow(existingBrigDoor.brig, existingBrigDoor.brigDoor, existingBrigDoor.casterPS);
        }

        activeTeleportTargets.set(casterKey, {
            totem: targetPtr,
            casterPS: casterPS,
            human: human,
            castTier: castTier,
            fromBrig: (prevTp && prevTp.fromBrig && prevTp.human && !prevTp.human.isNull() && human && !human.isNull() && prevTp.human.equals(human)) ? true : false,
            executeAt: executeAt
        });
        enterTeleportSpiritWalk(human, casterPS, wt, CONFIG.teleportSpiritWalkFallbackSec);

        core.log('[TS_Teleport] 詠唱開始 段階' + (castTier >= 2 ? (castTier - 1) : 0) +
            ' target=' + targetPtr);
        return true;
    }

    /**
     * 予定時刻に到達したテレポート予約を検証・実行する（未開放牢獄扉の確実開放、生存・切断検証、トーテム検証、転移実行、霊界解除予約）。
     * @param {string} casterKey - 術者 PlayerState のポインタキー。
     * @param {Object} tp - 実行対象のテレポート予約エントリ。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function executePendingTeleport(casterKey, tp, wt) {
        var pendingDoor = pendingBrigDoorOpens.get(casterKey);
        if (pendingDoor) {
            pendingBrigDoorOpens.delete(casterKey);
            openBrigDoorNow(pendingDoor.brig, pendingDoor.brigDoor, pendingDoor.casterPS);
        }

        if (!tp) {
            return;
        }

        var casterPS = tp.casterPS;
        if (!casterPS || casterPS.isNull() || core.isPendingKill(casterPS)) {
            exitTeleportSpiritWalkNow(tp.human, casterPS);
            return;
        }

        var human = core.getHumanFromPlayerState(casterPS);
        if (isPlayerDisconnected(casterPS) ||
            isPermanentGhost(casterPS) ||
            casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0) {
            exitTeleportSpiritWalkNow(human.isNull() ? tp.human : human, casterPS);
            return;
        }

        if (!core.isHumanAlive(human)) {
            exitTeleportSpiritWalkNow(tp.human, casterPS);
            return;
        }
        // 牢獄解放後に別アクターへ切り替わっていた場合（再死亡等）は転移しない
        if (tp.fromBrig && tp.human && !tp.human.isNull() && !human.equals(tp.human)) {
            exitTeleportSpiritWalkNow(tp.human, casterPS);
            return;
        }

        // 転移前にトーテムの生存と有効座標を検証
        var totemLoc = getValidTotemLocation(tp.totem);
        if (!totemLoc) {
            scheduleSpiritWalkExit(human, wt);
            core.log('[TS_Teleport] 対象トーテム消失のため転移中断');
            return;
        }

        completeTeleportTransfer(tp, human, totemLoc, wt);
    }

    /**
     * テレポート（TS_Teleport）のスペル満了時コールバック。
     * スペル本体は CastSound 配信後（0.35s）に ActiveSpells から早期解放し、
     * 実際の 2.0s 遅延転移は onTeleportTick（processPendingTeleports）で独立制御するため無処理とする。
     */
    function handleTeleportOnExpired() {
        // 転移本体は UWorld::TimeSeconds 駆動の processPendingTeleports へ分離済み
    }

    /**
     * 転移予定時刻に到達したテレポート予約を UWorld::TimeSeconds 基準で順次実行する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function processPendingTeleports(wt) {
        if (activeTeleportTargets.size === 0) {
            return;
        }
        var tpEntries = Array.from(activeTeleportTargets.entries());
        for (var i = 0; i < tpEntries.length; i++) {
            var casterKey = tpEntries[i][0];
            var tp = tpEntries[i][1];
            try {
                if (!tp) {
                    activeTeleportTargets.delete(casterKey);
                    continue;
                }
                if (wt.timeSeconds < tp.executeAt) {
                    continue;
                }
                activeTeleportTargets.delete(casterKey);
                executePendingTeleport(casterKey, tp, wt);
            } catch (eExec) {
                activeTeleportTargets.delete(casterKey);
            }
        }
    }

    /**
     * 先行霊界入場済みの牢獄テレポートに対し、予定時刻到達時（または途中異常発生時）に牢獄扉を確実に解錠・開放する。
     * 切断・死亡・トーテム破壊が発生しても牢獄扉が施錠固着しないよう必ず開放する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function processPendingBrigDoorOpens(wt) {
        if (pendingBrigDoorOpens.size === 0) {
            return;
        }
        var entries = Array.from(pendingBrigDoorOpens.entries());
        for (var i = 0; i < entries.length; i++) {
            var sKey = entries[i][0];
            var entry = entries[i][1];
            try {
                if (!entry) {
                    pendingBrigDoorOpens.delete(sKey);
                    continue;
                }
                var aborted = !entry.casterPS || entry.casterPS.isNull() || core.isPendingKill(entry.casterPS) ||
                    isPlayerDisconnected(entry.casterPS) || isPermanentGhost(entry.casterPS) ||
                    entry.casterPS.add(BASE_OFFSETS.ADH_PlayerState_bIsDead).readU8() !== 0 ||
                    !core.isHumanAlive(entry.human);
                if (!aborted && wt.timeSeconds < entry.openAt) {
                    continue;
                }
                pendingBrigDoorOpens.delete(sKey);
                if (openBrigDoorNow(entry.brig, entry.brigDoor, entry.casterPS)) {
                    core.log('[TS_Teleport] 霊界入場後の牢獄扉開放完了 door=' + entry.brigDoor +
                        (aborted ? ' (中断時フェイルセーフ開放)' : ''));
                }
            } catch (eDoor) {
                pendingBrigDoorOpens.delete(sKey);
            }
        }
    }

    /**
     * テレポート霊界出現エフェクトの解除時刻到達を監視して安全に解除する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function processSpiritWalkExits(wt) {
        if (teleportSpiritWalkMap.size === 0) {
            return;
        }
        var tpEntries = Array.from(teleportSpiritWalkMap.entries());
        for (var j = 0; j < tpEntries.length; j++) {
            var tk = tpEntries[j][0];
            var te = tpEntries[j][1];
            try {
                if (!te || !core.isHumanAlive(te.human) || isPermanentGhost(te.casterPS)) {
                    teleportSpiritWalkMap.delete(tk);
                    continue;
                }
                if (wt.timeSeconds >= te.exitAt) {
                    exitTeleportSpiritWalkNow(te.human, te.casterPS);
                }
            } catch (eTp) {
                teleportSpiritWalkMap.delete(tk);
            }
        }
    }

    /**
     * 毎 Tick で先行霊界入場後の遅延開扉・遅延転移実行・霊界解除を UWorld::TimeSeconds 駆動で処理する。
     * @param {{world: NativePointer, timeSeconds: number}} wt - 現在のワールドと経過秒。
     */
    function onTeleportTick(wt) {
        if (activeTeleportTargets.size === 0 && pendingBrigDoorOpens.size === 0 && teleportSpiritWalkMap.size === 0) {
            return;
        }
        processPendingBrigDoorOpens(wt);
        processPendingTeleports(wt);
        processSpiritWalkExits(wt);
    }

    /**
     * 詠唱中・遷移中のキャラクターが死亡した際に該当テレポート待機状態と霊界監視を即座に清掃し、
     * 閉鎖待機中の牢獄扉があれば施錠固着を防ぐため即座に解錠・開放する。
     * 分身死亡で本体側の状態が誤消去されないよう、厳密に追跡中の human ポインタ一致時のみ処理する。
     * @param {NativePointer} charPtr - 死亡した ADH_Character ポインタ。
     */
    function handleTeleportOnDied(charPtr) {
        if (!charPtr || charPtr.isNull()) {
            return;
        }
        try {
            var charKey = charPtr.toString();
            if (teleportSpiritWalkMap.has(charKey)) {
                teleportSpiritWalkMap.delete(charKey);
                clearSpiritWalkTimer(charPtr);
            }
            if (pendingBrigDoorOpens.size > 0) {
                var doorEntries = Array.from(pendingBrigDoorOpens.entries());
                for (var i = 0; i < doorEntries.length; i++) {
                    var bKey = doorEntries[i][0];
                    var bVal = doorEntries[i][1];
                    if (bVal && bVal.human && !bVal.human.isNull() && bVal.human.equals(charPtr)) {
                        pendingBrigDoorOpens.delete(bKey);
                        activeTeleportTargets.delete(bKey);
                        openBrigDoorNow(bVal.brig, bVal.brigDoor, bVal.casterPS);
                    }
                }
            }
            if (activeTeleportTargets.size > 0) {
                var actEntries = Array.from(activeTeleportTargets.entries());
                for (var k = 0; k < actEntries.length; k++) {
                    var aKey = actEntries[k][0];
                    var aVal = actEntries[k][1];
                    if (aVal && aVal.human && !aVal.human.isNull() && aVal.human.equals(charPtr)) {
                        activeTeleportTargets.delete(aKey);
                    }
                }
            }
        } catch (e) {}
    }

    /**
     * ワールド切替時にテレポート管理テーブルをすべてクリアする。
     */
    function handleTeleportWorldReset() {
        activeTeleportTargets.clear();
        pendingBrigDoorOpens.clear();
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
        onDied: handleTeleportOnDied,
        onWorldReset: handleTeleportWorldReset
    });
})();
