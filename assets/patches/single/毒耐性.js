/**
 * 毒耐性
 * BP_HumanCharacter の CDO が保持する毒嘔吐カーブ (PoisonReserveHealth) を緩和し、毒耐性を付与する。
 */

// ============================================================================
// 1. 定数・アドレス・オフセット・ネイティブ関数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var HUMAN_CHARACTER_CLASS_NAME = 'BP_HumanCharacter_C';
var HUMAN_CHARACTER_CLASS_PATH = '/Game/Blueprints/Player/BP_HumanCharacter.BP_HumanCharacter_C';
var ANY_PACKAGE = ptr('0xFFFFFFFFFFFFFFFF');

var VOMIT_CURVE = [
    0.0, 0.11, 0.12, 0.13, 0.14, 0.15, 0.16, 0.17, 0.18, 0.19, 0.20,
    0.21, 0.22, 0.23, 0.24, 0.25, 0.88, 0.89, 0.975, 0.99, 1.0,
];

var RVA_UCLASS_SERIALIZE_DEFAULT_OBJECT = 0x11C3530;
var RVA_GWORLD = 0x46ED420;
var RVA_FNAME_GET_PLAIN_NAME_STRING = 0x11604F0;
var RVA_FMEMORY_REALLOC = 0x106C3D0;
var RVA_UCLASS_GET_PRIVATE_STATIC_CLASS = 0x11F02E0;
var RVA_STATIC_FIND_OBJECT = 0x137AAA0;

var OFF_TARRAY_NUM = 0x8;
var OFF_TARRAY_MAX = 0xC;
var OFF_UOBJECT_NAME_PRIVATE = 0x18;
var OFF_UCLASS_CDO = 0x118;
var OFF_HUMAN_POISON_RESERVE_HEALTH = 0xC10;
var OFF_CURVE_FLOAT_CURVE = 0x30;
var OFF_REAL_CURVE_KEYS = 0x70;
var SIZEOF_RICH_CURVE_KEY = 28;

var base = Module.findBaseAddress(MODULE_NAME);
var UClass_SerializeDefaultObject_addr = base.add(RVA_UCLASS_SERIALIZE_DEFAULT_OBJECT);
var GWorld = base.add(RVA_GWORLD);

var FName_GetPlainNameString = new NativeFunction(
    base.add(RVA_FNAME_GET_PLAIN_NAME_STRING),
    'void',
    ['pointer', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);
var FMemory_Realloc = new NativeFunction(
    base.add(RVA_FMEMORY_REALLOC),
    'pointer',
    ['pointer', 'int64', 'int32'],
    { abi: 'win64', exceptions: 'propagate' }
);
var UClass_GetPrivateStaticClass = new NativeFunction(
    base.add(RVA_UCLASS_GET_PRIVATE_STATIC_CLASS),
    'pointer',
    [],
    { abi: 'win64', exceptions: 'propagate' }
);
var StaticFindObject = new NativeFunction(
    base.add(RVA_STATIC_FIND_OBJECT),
    'pointer',
    ['pointer', 'pointer', 'pointer', 'int8'],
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
 * TArray の確保容量を指定要素数へリサイズする。
 * @param {NativePointer} arrayPtr - TArray ポインタ
 * @param {number} elementSize - 1要素あたりのバイト数
 * @param {number} num - 確保する要素数
 * @returns {boolean} 成功した場合 true
 */
function arrayResize(arrayPtr, elementSize, num) {
    if (arrayPtr.isNull()) {
        return false;
    }
    var allocator = arrayPtr.readPointer();
    var newBuf = FMemory_Realloc(allocator, num * elementSize, 0);
    if (num > 0 && newBuf.isNull()) {
        return false;
    }
    arrayPtr.writePointer(newBuf);
    arrayPtr.add(OFF_TARRAY_MAX).writeU32(num);
    return true;
}

/**
 * TArray の現在の要素数を取得する。
 * @param {NativePointer} tArray - TArray ポインタ
 * @returns {number} 要素数
 */
function getArraySize(tArray) {
    if (tArray.isNull()) {
        return 0;
    }
    return tArray.add(OFF_TARRAY_NUM).readU32();
}

/**
 * TArray 内の指定インデックス要素のアドレスを取得する。
 * @param {NativePointer} tArray - TArray ポインタ
 * @param {number} size - 1要素あたりのバイト数
 * @param {number} index - 要素インデックス
 * @returns {NativePointer|null} 要素アドレス（範囲外時は null）
 */
function getArrayItemAddr(tArray, size, index) {
    var arrNum = getArraySize(tArray);
    if (index < 0 || index >= arrNum) {
        return null;
    }
    var dataPtr = tArray.readPointer();
    if (dataPtr.isNull()) {
        return null;
    }
    return dataPtr.add(index * size);
}

/**
 * BP_HumanCharacter の CDO に緩和済みの毒嘔吐カーブキー配列を書き込む。
 * @param {NativePointer} cdo - BP_HumanCharacter の CDO ポインタ
 */
function applyVomitCurveToCdo(cdo) {
    if (cdo.isNull()) {
        return;
    }
    var poisonReserveHealth = cdo.add(OFF_HUMAN_POISON_RESERVE_HEALTH).readPointer();
    if (poisonReserveHealth.isNull()) {
        return;
    }
    var floatCurve = poisonReserveHealth.add(OFF_CURVE_FLOAT_CURVE);
    var floatKeys = floatCurve.add(OFF_REAL_CURVE_KEYS);
    if (!arrayResize(floatKeys, SIZEOF_RICH_CURVE_KEY, VOMIT_CURVE.length)) {
        return;
    }
    floatKeys.add(OFF_TARRAY_NUM).writeU32(VOMIT_CURVE.length);
    for (var i = 0; i < VOMIT_CURVE.length; i++) {
        var curveKey = getArrayItemAddr(floatKeys, SIZEOF_RICH_CURVE_KEY, i);
        if (curveKey === null) {
            continue;
        }
        curveKey.add(0x0).writeU8(0);
        curveKey.add(0x1).writeU8(0);
        curveKey.add(0x2).writeU8(0);
        curveKey.add(0x4).writeFloat(i);
        curveKey.add(0x8).writeFloat(VOMIT_CURVE[i]);
        curveKey.add(0xC).writeFloat(0);
        curveKey.add(0x10).writeFloat(0);
        curveKey.add(0x14).writeFloat(0);
        curveKey.add(0x18).writeFloat(0);
    }
}

/**
 * 後付けアタッチ時に、既にロード済みの BP_HumanCharacter CDO へカーブを即時適用する。
 */
function applyVomitCurveToExistingCdo() {
    try {
        if (GWorld.readPointer().isNull()) {
            return;
        }
        var staticClass = UClass_GetPrivateStaticClass();
        if (staticClass.isNull()) {
            return;
        }
        var nameBuf = Memory.alloc((HUMAN_CHARACTER_CLASS_PATH.length + 1) * 2);
        nameBuf.writeUtf16String(HUMAN_CHARACTER_CLASS_PATH);
        var humanClass = StaticFindObject(staticClass, ANY_PACKAGE, nameBuf, 0);
        if (!humanClass.isNull()) {
            var existingCdo = humanClass.add(OFF_UCLASS_CDO).readPointer();
            applyVomitCurveToCdo(existingCdo);
        }
    } catch (e) {}
}

/**
 * CDO シリアライズ対象の UClass と CDO ポインタを退避する。
 * @param {InvocationArguments} args - 関数引数（args[0]: UClass, args[1]: ClassDefaultObject）
 */
function onSerializeDefaultObjectEnter(args) {
    try {
        this.uClass = args[0];
        this.classDefaultObject = args[1];
    } catch (e) {}
}

/**
 * BP_HumanCharacter_C の CDO シリアライズ完了直後に毒嘔吐カーブを上書きする。
 */
function onSerializeDefaultObjectLeave() {
    try {
        if (!this.uClass || this.uClass.isNull() || !this.classDefaultObject || this.classDefaultObject.isNull()) {
            return;
        }
        if (getObjectName(this.uClass) !== HUMAN_CHARACTER_CLASS_NAME) {
            return;
        }
        applyVomitCurveToCdo(this.classDefaultObject);
    } catch (e) {}
}

// ============================================================================
// 3. フック適用・初期化
// ============================================================================

Interceptor.attach(UClass_SerializeDefaultObject_addr, {
    onEnter: onSerializeDefaultObjectEnter,
    onLeave: onSerializeDefaultObjectLeave,
});

applyVomitCurveToExistingCdo();
