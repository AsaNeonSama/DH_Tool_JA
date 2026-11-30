/**
 * 銃・弓同時所持
 * 遠距離武器の所持上限を最大2本（銃器1丁 [拳銃/マスケット] ＋ 弓1張）へ拡張する。
 * FindRangedWeapon の呼び出し元3箇所から取得対象クラスを追跡して競合判定を切り替える。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・状態変数・コールバック定義
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';

var RVA_INVENTORY_MANAGER_ADD_INVENTORY = 0xDBB960;
var RVA_INVENTORY_MANAGER_CAN_ADD_INVENTORY = 0xDC2150;
var RVA_PLAYER_CONTROLLER_CAN_INTERACT_INVENTORY = 0xE2F130;
var RVA_INVENTORY_MANAGER_FIND_RANGED_WEAPON = 0xDC89C0;

// 検証済み UE4 構造体オフセット・EInventoryType 列挙値
var OFF_UCLASS_CDO = 0x118;
var OFF_INV_MANAGER_STORED_INVENTORY = 0x138; // 所持インベントリ配列 TArray<ADH_Inventory*> (Data +0x138, Num +0x140)
var OFF_INVENTORY_TYPE = 0x290;               // アイテム種別 ADH_Inventory::InventoryType (uint8)
var OFF_PICKUP_INVENTORY_CLASS = 0x248;       // ピックアップ対象クラス ADH_InventoryPickup::InventoryClass (UClass*)

var EINV_PISTOL = 26; // 拳銃 (CCT_PISTOL)
var EINV_MUSKET = 27; // マスケット (CCT_MUSKET)
var EINV_BOW = 36;    // 弓 (CCT_BOW)

var CATEGORY_OTHER = 0;
var CATEGORY_FIREARM = 1;
var CATEGORY_BOW = 2;

var MAX_STORED_ITEMS = 256;
var MAX_RANGED_TOTAL = 2;
var MAX_STACK_DEPTH = 32;

var base = Module.findBaseAddress(MODULE_NAME);
var UDH_InventoryManager_AddInventory_addr = base.add(RVA_INVENTORY_MANAGER_ADD_INVENTORY);
var UDH_InventoryManager_CanAddInventory_addr = base.add(RVA_INVENTORY_MANAGER_CAN_ADD_INVENTORY);
var ADH_PlayerController_CanInventoryBeInteractedWith_addr = base.add(RVA_PLAYER_CONTROLLER_CAN_INTERACT_INVENTORY);
var UDH_InventoryManager_FindRangedWeapon_addr = base.add(RVA_INVENTORY_MANAGER_FIND_RANGED_WEAPON);

// FindRangedWeapon 呼び出し元3箇所が積む取得対象 InventoryClass スタック
var incomingClassStack = [];
var findRangedWeaponTrampoline = null;
var origFindRangedWeapon = null;

// QuickJS の GC によるトランポリン解放を防ぐため、トップレベルスコープで保持する
var findRangedWeaponReplacement = new NativeCallback(
    findRangedWeaponHandler,
    'pointer',
    ['pointer'],
    'win64'
);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 取得対象の InventoryClass をコンテキストスタックへ積む。
 * @param {NativePointer} classPtr - 取得対象の UClass ポインタ
 */
function pushIncomingClass(classPtr) {
    if (incomingClassStack.length >= MAX_STACK_DEPTH) {
        incomingClassStack.shift();
    }
    incomingClassStack.push(classPtr);
}

/**
 * コンテキストスタックの最上位から取得対象クラスをポップする。
 */
function popIncomingClass() {
    if (incomingClassStack.length > 0) {
        incomingClassStack.pop();
    }
}

/**
 * EInventoryType から遠距離武器カテゴリ（銃器 / 弓 / その他）を判定する。
 * @param {number} invType - EInventoryType 列挙値
 * @returns {number} カテゴリ定数
 */
function getRangedCategory(invType) {
    if (invType === EINV_PISTOL || invType === EINV_MUSKET) {
        return CATEGORY_FIREARM;
    }
    if (invType === EINV_BOW) {
        return CATEGORY_BOW;
    }
    return CATEGORY_OTHER;
}

/**
 * UClass の CDO から EInventoryType を読み取る。
 * @param {NativePointer} classPtr - 対象 UClass ポインタ
 * @returns {number} EInventoryType（取得不可時は -1）
 */
function resolveIncomingInventoryType(classPtr) {
    if (!classPtr || classPtr.isNull()) {
        return -1;
    }
    var cdo = classPtr.add(OFF_UCLASS_CDO).readPointer();
    if (cdo.isNull()) {
        return -1;
    }
    return cdo.add(OFF_INVENTORY_TYPE).readU8();
}

/**
 * 所持中のインベントリから取得対象と競合する遠距離武器を検索する。
 * @param {NativePointer} invManager - UDH_InventoryManager ポインタ
 * @param {number} incomingInvType - 取得対象の EInventoryType
 * @returns {NativePointer} 競合する既存遠距離武器（競合なし時は NULL）
 */
function findConflictingRangedWeapon(invManager, incomingInvType) {
    if (invManager.isNull()) {
        return ptr(0);
    }
    var storedData = invManager.add(OFF_INV_MANAGER_STORED_INVENTORY).readPointer();
    var storedNum = invManager.add(OFF_INV_MANAGER_STORED_INVENTORY + 8).readS32();
    if (storedData.isNull() || storedNum <= 0 || storedNum > MAX_STORED_ITEMS) {
        return ptr(0);
    }

    var incomingCat = getRangedCategory(incomingInvType);
    var firstRanged = ptr(0);
    var rangedCount = 0;

    for (var i = 0; i < storedNum; i++) {
        var item = storedData.add(i * 8).readPointer();
        if (item.isNull()) {
            continue;
        }
        var itemType = item.add(OFF_INVENTORY_TYPE).readU8();
        var itemCat = getRangedCategory(itemType);

        if (itemCat !== CATEGORY_OTHER) {
            if (firstRanged.isNull()) {
                firstRanged = item;
            }
            rangedCount += 1;
            if (incomingCat !== CATEGORY_OTHER && itemCat === incomingCat) {
                return item;
            }
        } else if (incomingCat === CATEGORY_OTHER && itemType === incomingInvType) {
            return item;
        }
    }

    if (rangedCount >= MAX_RANGED_TOTAL) {
        return firstRanged;
    }
    return ptr(0);
}

/**
 * UDH_InventoryManager::FindRangedWeapon の置換ハンドラ。
 * 追跡中の取得対象クラスに応じて銃器1丁＋弓1張の同時所持を許可する。
 * @param {NativePointer} invManager - UDH_InventoryManager ポインタ
 * @returns {NativePointer} 競合武器ポインタ（許可時は NULL）
 */
function findRangedWeaponHandler(invManager) {
    try {
        if (invManager.isNull()) {
            return ptr(0);
        }
        if (incomingClassStack.length > 0) {
            var incomingClass = incomingClassStack[incomingClassStack.length - 1];
            var incomingInvType = resolveIncomingInventoryType(incomingClass);
            if (incomingInvType >= 0) {
                return findConflictingRangedWeapon(invManager, incomingInvType);
            }
        }
        if (origFindRangedWeapon) {
            return origFindRangedWeapon(invManager);
        }
    } catch (e) {}
    return ptr(0);
}

/**
 * AddInventory / CanAddInventory 呼び出し時に第2引数の InventoryClass をスタックへ積む。
 * @param {InvocationArguments} args - 関数引数（args[1]: InventoryClass）
 */
function onInventoryClassArgEnter(args) {
    try {
        this._pushedIncoming = false;
        var invClass = args[1];
        if (invClass && !invClass.isNull()) {
            pushIncomingClass(invClass);
            this._pushedIncoming = true;
        }
    } catch (e) {}
}

/**
 * CanInventoryBeInteractedWith 呼び出し時にピックアップの InventoryClass をスタックへ積む。
 * @param {InvocationArguments} args - 関数引数（args[1]: ADH_InventoryPickup）
 */
function onCanInteractEnter(args) {
    try {
        this._pushedIncoming = false;
        var pickup = args[1];
        if (pickup && !pickup.isNull()) {
            var invClass = pickup.add(OFF_PICKUP_INVENTORY_CLASS).readPointer();
            if (!invClass.isNull()) {
                pushIncomingClass(invClass);
                this._pushedIncoming = true;
            }
        }
    } catch (e) {}
}

/**
 * フック完了時に自分が積んだ取得対象クラスをスタックからポップする。
 */
function onPopIncomingClassLeave() {
    try {
        if (this._pushedIncoming) {
            popIncomingClass();
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

findRangedWeaponTrampoline = Interceptor.replaceFast(
    UDH_InventoryManager_FindRangedWeapon_addr,
    findRangedWeaponReplacement
);
origFindRangedWeapon = new NativeFunction(
    findRangedWeaponTrampoline,
    'pointer',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

// 呼び出し元1: UDH_InventoryManager::AddInventory(this, InventoryClass, ...)
Interceptor.attach(UDH_InventoryManager_AddInventory_addr, {
    onEnter: onInventoryClassArgEnter,
    onLeave: onPopIncomingClassLeave,
});

// 呼び出し元2: UDH_InventoryManager::CanAddInventory(this, InventoryClass, ...)
Interceptor.attach(UDH_InventoryManager_CanAddInventory_addr, {
    onEnter: onInventoryClassArgEnter,
    onLeave: onPopIncomingClassLeave,
});

// 呼び出し元3: ADH_PlayerController::CanInventoryBeInteractedWith(this, ADH_InventoryPickup*)
Interceptor.attach(ADH_PlayerController_CanInventoryBeInteractedWith_addr, {
    onEnter: onCanInteractEnter,
    onLeave: onPopIncomingClassLeave,
});
