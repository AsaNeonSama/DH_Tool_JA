/**
 * 無限復活
 * 牢屋へ収容されたプレイヤーを直後に自動解放し、扉を再生成して何度でも復活可能にする。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var BRIG_DOOR_CLASS_KEYWORD = 'BP_BrigDoor';
var OLD_DOOR_LIFESPAN_SEC = 0.1;

var RVA_BRIG_CELL_ADD_PRISONER = 0xE5D180;
var RVA_BRIG_CELL_FREE_PRISONER = 0xE69380;
var RVA_DOOR_ACTOR_SET_OPEN = 0xDE3A30;
var RVA_ACTOR_SET_LIFESPAN = 0x22E9780;
var RVA_FNAME_GET_PLAIN_NAME_STRING = 0x11604F0;
var RVA_ACTOR_SPAWN_PARAMS_CTOR = 0x29584A0;
var RVA_UWORLD_SPAWN_ACTOR = 0x2624510;
var RVA_UOBJECT_GET_WORLD = 0x13075A0;
var RVA_ACTOR_ATTACH_TO_COMPONENT = 0x22CEF90;
var RVA_ACTOR_SET_RELATIVE_TRANSFORM = 0x22E8D50;
var RVA_FTRANSFORM_IDENTITY = 0x455C4E0;
var RVA_ATTACHMENT_RULES_SNAP = 0x4318720;

var OFF_TARRAY_NUM = 0x8;
var OFF_TARRAY_MAX = 0xC;
var OFF_UOBJECT_CLASS = 0x10;
var OFF_UOBJECT_NAME_PRIVATE = 0x18;
var OFF_ACTOR_OWNER = 0xE0;
var OFF_BRIG_CELL_ATTACH_COMP = 0x250;
var OFF_BRIG_CELL_HAS_PRISONER = 0x2B0;
var OFF_BRIG_CELL_DOOR_REL_TRANSFORM = 0x2C0;
var OFF_BRIG_CELL_PRISONER = 0x2F0;
var OFF_BRIG_CELL_DOOR_CLASS = 0x2F8;
var OFF_BRIG_CELL_DOOR_ACTOR = 0x300;
var OFF_SPAWN_PARAMS_OWNER = 0x10;
var OFF_SPAWN_PARAMS_COLLISION_METHOD = 0x28;
var SIZEOF_SPAWN_PARAMS = 0x30;
var SPAWN_COLLISION_ALWAYS_SPAWN = 1;

var base = Module.findBaseAddress(MODULE_NAME);
var ADH_BrigCell_AddPrisoner_addr = base.add(RVA_BRIG_CELL_ADD_PRISONER);
var ADH_DoorActor_SetOpen_addr = base.add(RVA_DOOR_ACTOR_SET_OPEN);
var FTransform_Identity = base.add(RVA_FTRANSFORM_IDENTITY);
var FAttachmentTransformRules_Snap = base.add(RVA_ATTACHMENT_RULES_SNAP);

var ADH_BrigCell_FreePrisoner = new NativeFunction(
    base.add(RVA_BRIG_CELL_FREE_PRISONER),
    'pointer',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var AActor_SetLifeSpan = new NativeFunction(
    base.add(RVA_ACTOR_SET_LIFESPAN),
    'void',
    ['pointer', 'float'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FName_GetPlainNameString = new NativeFunction(
    base.add(RVA_FNAME_GET_PLAIN_NAME_STRING),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FActorSpawnParameters_FActorSpawnParameters = new NativeFunction(
    base.add(RVA_ACTOR_SPAWN_PARAMS_CTOR),
    'void',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UWorld_SpawnActor = new NativeFunction(
    base.add(RVA_UWORLD_SPAWN_ACTOR),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UObject_GetWorld = new NativeFunction(
    base.add(RVA_UOBJECT_GET_WORLD),
    'pointer',
    ['pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var AActor_AttachToComponent = new NativeFunction(
    base.add(RVA_ACTOR_ATTACH_TO_COMPONENT),
    'void',
    ['pointer', 'pointer', 'pointer', 'uint64'],
    { abi: 'win64', exceptions: 'propagate' }
);
var AActor_SetActorRelativeTransform = new NativeFunction(
    base.add(RVA_ACTOR_SET_RELATIVE_TRANSFORM),
    'void',
    ['pointer', 'pointer', 'int8', 'pointer', 'int8'],
    { abi: 'win64', exceptions: 'propagate' }
);

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 指定文字数分のバッファを持つ一時 FString を確保する。
 * @param {number} length - 確保する UTF-16 文字数
 * @returns {NativePointer} 確保した FString ポインタ
 */
function newFString(length) {
    var fString = Memory.alloc(16 + length * 2);
    fString.writePointer(fString.add(16));
    fString.add(OFF_TARRAY_NUM).writeU32(0);
    fString.add(OFF_TARRAY_MAX).writeU32(length);
    return fString;
}

/**
 * UObject のプレーンなオブジェクト名を取得する。
 * @param {NativePointer} uObject - 対象 UObject ポインタ
 * @returns {string} オブジェクト名（取得不可時は空文字）
 */
function getObjectName(uObject) {
    if (uObject.isNull()) {
        return '';
    }
    var namePrivate = uObject.add(OFF_UOBJECT_NAME_PRIVATE);
    var nameBuffer = newFString(100);
    FName_GetPlainNameString(namePrivate, nameBuffer);
    var dataPtr = nameBuffer.readPointer();
    if (dataPtr.isNull()) {
        return '';
    }
    var text = dataPtr.readUtf16String();
    return text ? text : '';
}

/**
 * 牢屋セルに新しい扉アクターをスポーンしてアタッチする。
 * @param {NativePointer} brigCell - 対象 ADH_BrigCell ポインタ
 * @returns {NativePointer} 生成された扉アクターポインタ（失敗時は NULL）
 */
function spawnBrigDoor(brigCell) {
    if (brigCell.isNull()) {
        return ptr(0);
    }
    var brigDoorClass = brigCell.add(OFF_BRIG_CELL_DOOR_CLASS).readPointer();
    if (brigDoorClass.isNull()) {
        return ptr(0);
    }
    var world = UObject_GetWorld(brigCell);
    if (world.isNull()) {
        return ptr(0);
    }
    var spawnParams = Memory.alloc(SIZEOF_SPAWN_PARAMS);
    FActorSpawnParameters_FActorSpawnParameters(spawnParams);
    spawnParams.add(OFF_SPAWN_PARAMS_OWNER).writePointer(brigCell);
    // 衝突を無視して常にスポーンさせる (AlwaysSpawn)
    spawnParams.add(OFF_SPAWN_PARAMS_COLLISION_METHOD).writeU8(SPAWN_COLLISION_ALWAYS_SPAWN);
    var newDoor = UWorld_SpawnActor(world, brigDoorClass, FTransform_Identity, spawnParams);
    if (!newDoor.isNull()) {
        var attachComp = brigCell.add(OFF_BRIG_CELL_ATTACH_COMP).readPointer();
        if (!attachComp.isNull()) {
            AActor_AttachToComponent(newDoor, attachComp, FAttachmentTransformRules_Snap, uint64(0));
        }
        AActor_SetActorRelativeTransform(
            newDoor,
            brigCell.add(OFF_BRIG_CELL_DOOR_REL_TRANSFORM),
            0,
            ptr(0),
            0
        );
    }
    return newDoor;
}

/**
 * 牢屋セルの収容状態を初期化し、古い扉を破棄して新しい扉へ置き換える。
 * @param {NativePointer} brigCell - 対象 ADH_BrigCell ポインタ
 */
function resetBrigCell(brigCell) {
    if (brigCell.isNull()) {
        return;
    }
    brigCell.add(OFF_BRIG_CELL_HAS_PRISONER).writeU8(0);
    brigCell.add(OFF_BRIG_CELL_PRISONER).writePointer(ptr(0));
    var doorSlot = brigCell.add(OFF_BRIG_CELL_DOOR_ACTOR);
    var oldDoor = doorSlot.readPointer();
    if (!oldDoor.isNull()) {
        AActor_SetLifeSpan(oldDoor, OLD_DOOR_LIFESPAN_SEC);
    }
    doorSlot.writePointer(ptr(0));
    var newDoor = spawnBrigDoor(brigCell);
    doorSlot.writePointer(newDoor);
}

/**
 * 牢屋収容対象の ADH_BrigCell ポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_BrigCell）
 */
function onAddPrisonerEnter(args) {
    try {
        this.brigCell = args[0];
    } catch (e) {}
}

/**
 * 牢屋収容直後に自動で解放処理を実行する。
 */
function onAddPrisonerLeave() {
    try {
        var brigCell = this.brigCell;
        if (!brigCell || brigCell.isNull()) {
            return;
        }
        ADH_BrigCell_FreePrisoner(brigCell, ptr(0));
    } catch (e) {}
}

/**
 * 扉開閉対象の ADH_DoorActor ポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_DoorActor, args[1]: bNewIsOpen）
 */
function onDoorSetOpenEnter(args) {
    try {
        this.doorActor = args[0];
    } catch (e) {}
}

/**
 * 牢屋の扉が開閉されたタイミングで親の牢屋セルを再利用可能にリセットする。
 */
function onDoorSetOpenLeave() {
    try {
        var doorActor = this.doorActor;
        if (!doorActor || doorActor.isNull()) {
            return;
        }
        var doorClass = doorActor.add(OFF_UOBJECT_CLASS).readPointer();
        if (doorClass.isNull()) {
            return;
        }
        var className = getObjectName(doorClass);
        if (className.includes(BRIG_DOOR_CLASS_KEYWORD)) {
            var brigCell = doorActor.add(OFF_ACTOR_OWNER).readPointer();
            resetBrigCell(brigCell);
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_BrigCell_AddPrisoner_addr, {
    onEnter: onAddPrisonerEnter,
    onLeave: onAddPrisonerLeave,
});

Interceptor.attach(ADH_DoorActor_SetOpen_addr, {
    onEnter: onDoorSetOpenEnter,
    onLeave: onDoorSetOpenLeave,
});
