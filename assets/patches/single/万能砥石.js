/**
 * 万能砥石
 * あらゆるアイテムを砥石で研磨可能にし、近接・遠距離（装填弾薬含む）・投擲に +5 ダメージを付与する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数・状態変数・コールバック定義
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

// 砥石によるダメージ加算値 (+5)
var UPGRADE_BONUS_DAMAGE = 5.0;
var ROLE_AUTHORITY = 3;
var DEFAULT_THROWN_DAMAGE_RAMP_START = 300.0;
var DEFAULT_THROWN_MAX_DAMAGE_MULTIPLIER = 1.0;
var MAX_TRACKED_AMMO_WEAPONS = 512;
var MAX_ITEM_STATES_COUNT = 256;
var FULL_DURABILITY_THRESHOLD = 0.999;

// ADH_Weapon::GetDamage_Implementation (0xE00F97) の期待命令列: je +0x11; movss xmm0, [rcx+0x86C]
// 先頭バイト (0x74) を 0xEB (jmp) に書き換えてネイティブ側の二重加算経路を無効化する
var EXPECTED_GET_DAMAGE_JE_BYTES = [0x74, 0x11, 0xF3, 0x0F, 0x10, 0x81];
var OPCODE_JMP_SHORT = 0xEB;

var DEFAULT_DAMAGE_TYPE_CANDIDATES = [
    '/Script/DreadHunger.DH_DamageType',
    '/Script/Engine.DamageType',
];

var RVA_INVENTORY_CAN_BE_APPLIED_TO = 0xECA220;
var RVA_WEAPON_GET_DAMAGE_IMPL_JE = 0xE00F97;
var RVA_WEAPON_GET_DAMAGE = 0xF0A7F0;
var RVA_WEAPON_RANGED_RELOAD = 0xE0E600;
var RVA_PICKUP_LAUNCH = 0xDD40A0;
var RVA_PICKUP_APPLY_THROWN_DAMAGE = 0xDC4CE0;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;
var RVA_WEAPON_RANGED_RELOADING_CONSUMES_AMMO = 0xF0AEF0;
var RVA_INVENTORY_MANAGER_FIND_INVENTORY = 0xDC8730;

// UE4 構造体オフセット
var OFFSETS = {
    actor_role: 0xF0,
    inventory_humanOwner: 0x268,
    inventory_bHasDurability: 0x441,
    inventory_bUpgradeItem: 0x458,
    inventory_damage: 0x868,
    inventory_slotIndex: 0x870,
    inventory_itemStatesData: 0x8B8,
    inventory_itemStatesNum: 0x8C0,
    inventory_replicatedTopItemUID: 0x8C8,
    inventory_replicatedTopUsesRemaining: 0x8CC,
    inventory_replicatedTopDurability: 0x8D0,
    inventory_replicatedTopUpgraded: 0x8D5,
    itemState_size: 0x38,
    itemState_bUpgraded: 0x0D,
    human_inventoryManager: 0x808,
    invManager_transactingInventory: 0xE0,
    weaponRanged_ammunitionClass: 0x928,
    pickup_bDamaging: 0x256,
    pickup_damageType: 0x258,
    pickup_damageRampStart: 0x260,
    pickup_maxDamageMultiplier: 0x264,
    pickup_saveStateUpgraded: 0x28D,
};

var moduleBase = Module.findBaseAddress(MODULE_NAME);
var ADH_Inventory_CanBeAppliedTo_addr = moduleBase.add(RVA_INVENTORY_CAN_BE_APPLIED_TO);
var ADH_Weapon_GetDamage_Impl_je_addr = moduleBase.add(RVA_WEAPON_GET_DAMAGE_IMPL_JE);
var ADH_Weapon_GetDamage_addr = moduleBase.add(RVA_WEAPON_GET_DAMAGE);
var ADH_Weapon_Ranged_Reload_addr = moduleBase.add(RVA_WEAPON_RANGED_RELOAD);
var ADH_InventoryPickup_Launch_addr = moduleBase.add(RVA_PICKUP_LAUNCH);
var ADH_InventoryPickup_ApplyThrownDamage_addr = moduleBase.add(RVA_PICKUP_APPLY_THROWN_DAMAGE);

var UClass_GetPrivateStaticClass = new NativeFunction(
    moduleBase.add(RVA_UCLASS_GET_PRIVATE_STATIC_CLASS),
    'pointer',
    [],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticFindObject = new NativeFunction(
    moduleBase.add(RVA_STATIC_FIND_OBJECT),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);
var ADH_Weapon_Ranged_ReloadingConsumesAmmo = new NativeFunction(
    moduleBase.add(RVA_WEAPON_RANGED_RELOADING_CONSUMES_AMMO),
    'uint8',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UDH_InventoryManager_FindInventory = new NativeFunction(
    moduleBase.add(RVA_INVENTORY_MANAGER_FIND_INVENTORY),
    'pointer',
    ['pointer', 'pointer', 'int32'],
    { abi: 'win64', exceptions: 'propagate' }
);

var origWeaponGetDamage = null;
var origApplyThrownDamage = null;
var weaponGetDamageTrampoline = null;
var applyThrownDamageTrampoline = null;
var cachedDefaultDamageTypeClass = ptr(0);

// 研磨済み弾薬を装填中の遠距離武器を追跡 (weaponPtrStr -> weaponItemUID)
var loadedUpgradedAmmo = new Map();

// QuickJS の GC によるトランポリン解放を防ぐため、トップレベルスコープで保持する
var weaponGetDamageReplacement = new NativeCallback(
    weaponGetDamageHandler,
    'float',
    ['pointer', 'pointer'],
    'win64'
);
var applyThrownDamageReplacement = new NativeCallback(
    applyThrownDamageHandler,
    'void',
    ['pointer', 'pointer', 'float', 'pointer', 'pointer', 'uint8'],
    'win64'
);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 遠距離武器に研磨済み弾薬が装填されたことを記録する。
 * @param {string} weaponKey - 武器ポインタ文字列
 * @param {number} weaponUID - 武器先頭アイテム UID
 */
function setLoadedUpgradedAmmo(weaponKey, weaponUID) {
    if (!loadedUpgradedAmmo.has(weaponKey) && loadedUpgradedAmmo.size >= MAX_TRACKED_AMMO_WEAPONS) {
        loadedUpgradedAmmo.clear();
    }
    loadedUpgradedAmmo.set(weaponKey, weaponUID);
}

/**
 * 遠距離武器の研磨済み弾薬装填記録を解除する。
 * @param {string} weaponKey - 武器ポインタ文字列
 */
function clearLoadedUpgradedAmmo(weaponKey) {
    loadedUpgradedAmmo.delete(weaponKey);
}

/**
 * 対象遠距離武器に研磨済み弾薬が現在装填されているか判定する。
 * @param {NativePointer} weaponPtr - ADH_Weapon ポインタ
 * @returns {boolean} 研磨済み弾薬が装填中の場合 true
 */
function isLoadedAmmoUpgraded(weaponPtr) {
    if (weaponPtr.isNull()) {
        return false;
    }
    var weaponKey = weaponPtr.toString();
    if (!loadedUpgradedAmmo.has(weaponKey)) {
        return false;
    }
    var currentUID = weaponPtr.add(OFFSETS.inventory_replicatedTopItemUID).readS32();
    return loadedUpgradedAmmo.get(weaponKey) === currentUID;
}

/**
 * インベントリアイテムの先頭スタックが研磨済みか判定する。
 * @param {NativePointer} inventoryPtr - ADH_Inventory ポインタ
 * @returns {boolean} 研磨済みの場合 true
 */
function isInventoryUpgraded(inventoryPtr) {
    if (inventoryPtr.isNull()) {
        return false;
    }
    if (inventoryPtr.add(OFFSETS.inventory_replicatedTopUpgraded).readU8() !== 0) {
        return true;
    }
    var statesCount = inventoryPtr.add(OFFSETS.inventory_itemStatesNum).readS32();
    if (statesCount > 0 && statesCount <= MAX_ITEM_STATES_COUNT) {
        var statesData = inventoryPtr.add(OFFSETS.inventory_itemStatesData).readPointer();
        if (!statesData.isNull()) {
            var topState = statesData.add((statesCount - 1) * OFFSETS.itemState_size);
            if (topState.add(OFFSETS.itemState_bUpgraded).readU8() !== 0) {
                return true;
            }
        }
    }
    return false;
}

/**
 * 非武器投擲物へ補完する既定の DamageType クラスをキャッシュ付きで取得する。
 * @returns {NativePointer} DamageType の UClass ポインタ（未発見時は NULL）
 */
function getDefaultDamageTypeClass() {
    if (!cachedDefaultDamageTypeClass.isNull()) {
        return cachedDefaultDamageTypeClass;
    }
    var uClassStatic = UClass_GetPrivateStaticClass();
    if (uClassStatic.isNull()) {
        return ptr(0);
    }
    for (var i = 0; i < DEFAULT_DAMAGE_TYPE_CANDIDATES.length; i++) {
        var pathStr = DEFAULT_DAMAGE_TYPE_CANDIDATES[i];
        var buf = Memory.alloc((pathStr.length + 1) * 2);
        buf.writeUtf16String(pathStr);
        var found = StaticFindObject(uClassStatic, ANY_PACKAGE, buf, 0);
        if (!found.isNull()) {
            cachedDefaultDamageTypeClass = found;
            return found;
        }
    }
    return ptr(0);
}

/**
 * 指定アドレスの機械語バイト列が期待パターンと完全一致するか検証する。
 * @param {NativePointer} addr - 検証開始アドレス
 * @param {number[]} expected - 期待するバイト列
 * @returns {boolean} 一致する場合 true
 */
function matchesExpectedBytes(addr, expected) {
    var raw = addr.readByteArray(expected.length);
    if (!raw) {
        return false;
    }
    var view = new Uint8Array(raw);
    for (var i = 0; i < expected.length; i++) {
        if (view[i] !== expected[i]) {
            return false;
        }
    }
    return true;
}

/**
 * ネイティブ側の研磨ボーナス二重加算分岐 (je) を無条件スキップ (jmp) へ書き換えるコールバック。
 * @param {NativePointer} code - 書き込み可能なコードポインタ
 */
function writeSkipNativeDoubleBonusByte(code) {
    code.writeU8(OPCODE_JMP_SHORT);
}

/**
 * 砥石を任意の未強化アイテム・耐久減少アイテムへ適用できるか事前判定する。
 * ネイティブの OnAppliedTo -> Upgrade(1) 経由で三角マークと効果音を同期する。
 * @param {InvocationArguments} args - 関数引数（args[0]: 使用元, args[1]: 適用先）
 */
function onCanBeAppliedToEnter(args) {
    try {
        this.shouldAllowUpgrade = false;
        var sourceInventory = args[0];
        var targetInventory = args[1];
        if (sourceInventory.isNull() || targetInventory.isNull()) {
            return;
        }
        // 使用元が砥石 (強化アイテム) のときのみ上書きする
        if (sourceInventory.add(OFFSETS.inventory_bUpgradeItem).readU8() === 0) {
            return;
        }
        // 砥石同士の誤消費を防止する
        if (targetInventory.add(OFFSETS.inventory_bUpgradeItem).readU8() !== 0) {
            return;
        }
        // 未強化なら研磨、耐久減少ありなら修理を許可する
        if (!isInventoryUpgraded(targetInventory)) {
            this.shouldAllowUpgrade = true;
            return;
        }
        if (targetInventory.add(OFFSETS.inventory_bHasDurability).readU8() !== 0) {
            var durability = targetInventory.add(OFFSETS.inventory_replicatedTopDurability).readFloat();
            if (Number.isFinite(durability) && durability < FULL_DURABILITY_THRESHOLD) {
                this.shouldAllowUpgrade = true;
            }
        }
    } catch (e) {
        this.shouldAllowUpgrade = false;
    }
}

/**
 * 研磨または修理許可と判定された場合、CanBeAppliedTo の戻り値を true (1) へ差し替える。
 * @param {InvocationReturnValue} retval - ネイティブ関数の戻り値ラッパー
 */
function onCanBeAppliedToLeave(retval) {
    try {
        if (this.shouldAllowUpgrade) {
            retval.replace(ptr(1));
        }
    } catch (e) {}
}

/**
 * ADH_Weapon::GetDamage の置換ハンドラ。
 * ブループリント上書きを維持しつつ、強化済み武器および強化済み装填弾薬ごとに +5 を加算する。
 * @param {NativePointer} weaponPtr - ADH_Weapon ポインタ
 * @param {NativePointer} useStatePtr - 使用状態構造体ポインタ
 * @returns {number} 最終ダメージ値
 */
function weaponGetDamageHandler(weaponPtr, useStatePtr) {
    try {
        if (weaponPtr.isNull()) {
            return 0.0;
        }
        var finalDamage = origWeaponGetDamage
            ? origWeaponGetDamage(weaponPtr, useStatePtr)
            : weaponPtr.add(OFFSETS.inventory_damage).readFloat();

        if (isInventoryUpgraded(weaponPtr)) {
            finalDamage += UPGRADE_BONUS_DAMAGE;
        }
        if (isLoadedAmmoUpgraded(weaponPtr)) {
            finalDamage += UPGRADE_BONUS_DAMAGE;
        }

        return Number.isFinite(finalDamage) ? finalDamage : 0.0;
    } catch (e) {
        return 0.0;
    }
}

/**
 * リロード開始時に消費予定の先頭弾薬が研磨済みかどうかを記録する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_Weapon_Ranged）
 */
function onReloadEnter(args) {
    try {
        this.weaponPtr = ptr(0);
        this.hadAmmoToConsume = false;
        this.pendingAmmoUpgraded = false;
        var weaponPtr = args[0];
        if (weaponPtr.isNull()) {
            return;
        }
        if (weaponPtr.add(OFFSETS.actor_role).readU8() !== ROLE_AUTHORITY) {
            return;
        }
        if (ADH_Weapon_Ranged_ReloadingConsumesAmmo(weaponPtr) === 0) {
            return;
        }
        var humanOwner = weaponPtr.add(OFFSETS.inventory_humanOwner).readPointer();
        if (humanOwner.isNull()) {
            return;
        }
        var invManager = humanOwner.add(OFFSETS.human_inventoryManager).readPointer();
        if (invManager.isNull()) {
            return;
        }
        if (!invManager.add(OFFSETS.invManager_transactingInventory).readPointer().isNull()) {
            return;
        }
        var ammoClass = weaponPtr.add(OFFSETS.weaponRanged_ammunitionClass).readPointer();
        if (ammoClass.isNull()) {
            return;
        }
        var slotIndex = weaponPtr.add(OFFSETS.inventory_slotIndex).readS32();
        var ammoPtr = UDH_InventoryManager_FindInventory(invManager, ammoClass, slotIndex);
        if (ammoPtr.isNull()) {
            return;
        }
        var ammoCount = ammoPtr.add(OFFSETS.inventory_itemStatesNum).readS32();
        if (ammoCount <= 0) {
            return;
        }

        this.weaponPtr = weaponPtr;
        this.hadAmmoToConsume = true;
        this.pendingAmmoUpgraded = isInventoryUpgraded(ammoPtr);
    } catch (e) {
        this.hadAmmoToConsume = false;
    }
}

/**
 * リロード完了後に装填成功を確認し、武器への研磨済み弾薬記録を更新または解除する。
 */
function onReloadLeave() {
    try {
        if (!this.hadAmmoToConsume || !this.weaponPtr || this.weaponPtr.isNull()) {
            return;
        }
        if (this.weaponPtr.add(OFFSETS.inventory_replicatedTopUsesRemaining).readU8() === 0) {
            return;
        }
        var weaponKey = this.weaponPtr.toString();
        if (this.pendingAmmoUpgraded) {
            var weaponUID = this.weaponPtr.add(OFFSETS.inventory_replicatedTopItemUID).readS32();
            setLoadedUpgradedAmmo(weaponKey, weaponUID);
        } else {
            clearLoadedUpgradedAmmo(weaponKey);
        }
    } catch (e) {}
}

/**
 * 研磨済みアイテムの投擲開始時に、非武器を含むヒットダメージ経路と既定パラメータを有効化する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_InventoryPickup, args[1]: bIsThrown）
 */
function onPickupLaunchEnter(args) {
    try {
        var pickupPtr = args[0];
        var isThrown = args[1].toInt32() & 1;
        if (isThrown === 0 || pickupPtr.isNull()) {
            return;
        }
        if (pickupPtr.add(OFFSETS.pickup_saveStateUpgraded).readU8() === 0) {
            return;
        }

        // 非武器ピックアップの投擲ヒット判定とダメージ経路を有効化する
        pickupPtr.add(OFFSETS.pickup_bDamaging).writeU8(1);

        // DamageType および距離減衰パラメータの安全な既定値を補完する
        if (pickupPtr.add(OFFSETS.pickup_damageType).readPointer().isNull()) {
            var defaultDamageType = getDefaultDamageTypeClass();
            if (!defaultDamageType.isNull()) {
                pickupPtr.add(OFFSETS.pickup_damageType).writePointer(defaultDamageType);
            }
        }
        var rampStart = pickupPtr.add(OFFSETS.pickup_damageRampStart).readFloat();
        if (!Number.isFinite(rampStart) || rampStart <= 0.0) {
            pickupPtr.add(OFFSETS.pickup_damageRampStart).writeFloat(DEFAULT_THROWN_DAMAGE_RAMP_START);
        }
        var maxMultiplier = pickupPtr.add(OFFSETS.pickup_maxDamageMultiplier).readFloat();
        if (!Number.isFinite(maxMultiplier) || maxMultiplier < 1.0) {
            pickupPtr.add(OFFSETS.pickup_maxDamageMultiplier).writeFloat(DEFAULT_THROWN_MAX_DAMAGE_MULTIPLIER);
        }
    } catch (e) {}
}

/**
 * ADH_InventoryPickup::ApplyThrownDamage の置換ハンドラ。
 * 研磨済みピックアップの投擲ヒットダメージへ +5 を加算する。
 * @param {NativePointer} pickupPtr - ADH_InventoryPickup ポインタ
 * @param {NativePointer} targetActorPtr - ヒット対象アクターポインタ
 * @param {number} baseDamage - 基本投擲ダメージ
 * @param {NativePointer} hitLocationPtr - ヒット座標ポインタ
 * @param {NativePointer} hitResultPtr - FHitResult ポインタ
 * @param {number} checkRamp - 距離減衰判定フラグ
 */
function applyThrownDamageHandler(
    pickupPtr,
    targetActorPtr,
    baseDamage,
    hitLocationPtr,
    hitResultPtr,
    checkRamp
) {
    try {
        var effectiveDamage = baseDamage;
        if (
            Number.isFinite(baseDamage) &&
            !pickupPtr.isNull() &&
            pickupPtr.add(OFFSETS.pickup_saveStateUpgraded).readU8() !== 0
        ) {
            effectiveDamage = baseDamage + UPGRADE_BONUS_DAMAGE;
        }
        if (origApplyThrownDamage) {
            origApplyThrownDamage(
                pickupPtr,
                targetActorPtr,
                effectiveDamage,
                hitLocationPtr,
                hitResultPtr,
                checkRamp
            );
        }
    } catch (e) {}
}

// ============================================================================
// 3. パッチ・フック適用
// ============================================================================

// 1. 砥石の適用条件を緩和
Interceptor.attach(ADH_Inventory_CanBeAppliedTo_addr, {
    onEnter: onCanBeAppliedToEnter,
    onLeave: onCanBeAppliedToLeave,
});

// 2. 近接・遠距離武器のネイティブ二重加算を無効化し、GetDamage を置換
try {
    if (matchesExpectedBytes(ADH_Weapon_GetDamage_Impl_je_addr, EXPECTED_GET_DAMAGE_JE_BYTES)) {
        Memory.patchCode(ADH_Weapon_GetDamage_Impl_je_addr, 1, writeSkipNativeDoubleBonusByte);
    }
} catch (e) {}

weaponGetDamageTrampoline = Interceptor.replaceFast(
    ADH_Weapon_GetDamage_addr,
    weaponGetDamageReplacement
);
origWeaponGetDamage = new NativeFunction(
    weaponGetDamageTrampoline,
    'float',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

// 3. 遠距離武器のリロード時に研磨済み弾薬を追跡
Interceptor.attach(ADH_Weapon_Ranged_Reload_addr, {
    onEnter: onReloadEnter,
    onLeave: onReloadLeave,
});

// 4. 研磨済み投擲物のダメージ経路を有効化し、投擲ダメージへ +5 を加算
Interceptor.attach(ADH_InventoryPickup_Launch_addr, {
    onEnter: onPickupLaunchEnter,
});

applyThrownDamageTrampoline = Interceptor.replaceFast(
    ADH_InventoryPickup_ApplyThrownDamage_addr,
    applyThrownDamageReplacement
);
origApplyThrownDamage = new NativeFunction(
    applyThrownDamageTrampoline,
    'void',
    ['pointer', 'pointer', 'float', 'pointer', 'pointer', 'uint8'],
    { abi: 'win64', exceptions: 'propagate' }
);
