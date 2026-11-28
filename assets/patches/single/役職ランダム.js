/**
 * 役職ランダム
 * 各プレイヤーの役職設定時に、未割当の8役職から重複なくランダムに割り当てる。
 */

// ============================================================================
// 1. 定数・アドレス・ネイティブ関数・状態変数
// ============================================================================

var MODULE_NAME = 'DreadHungerServer-Win64-Shipping.exe';
var DEFAULT_ROLES = [1, 2, 3, 4, 5, 6, 7, 8];

var RVA_GWORLD = 0x46ED420;
var RVA_PLAYER_STATE_SET_PLAYER_ROLE = 0xE4F390;
var RVA_PLAYER_ROLE_DATA_FIND_BY_TYPE = 0xE33300;

var base = Module.findBaseAddress(MODULE_NAME);
var GWorld = base.add(RVA_GWORLD);
var ADH_PlayerState_SetPlayerRole_addr = base.add(RVA_PLAYER_STATE_SET_PLAYER_ROLE);

var UDH_PlayerRoleData_FindByType = new NativeFunction(
    base.add(RVA_PLAYER_ROLE_DATA_FIND_BY_TYPE),
    'pointer',
    ['char', 'pointer'],
    { abi: 'win64', exceptions: 'propagate' }
);

var activeWorldKey = null;
var roles = DEFAULT_ROLES.slice();

// ============================================================================
// 2. ヘルパー関数・フックハンドラ定義
// ============================================================================

/**
 * 0 以上 max 未満のランダムな整数を返す。
 * @param {number} max - 上限値（排他的）
 * @returns {number} ランダムな整数
 */
function randomNum(max) {
    return Math.floor(Math.random() * max);
}

/**
 * 役職設定呼び出し時に未割当プールからランダムな役職データを差し替える。
 * @param {InvocationArguments} args - 関数引数（args[0]: ADH_PlayerState, args[1]: UDH_PlayerRoleData）
 */
function onSetPlayerRoleEnter(args) {
    try {
        var world = GWorld.readPointer();
        if (!world.isNull()) {
            var worldKey = world.toString();
            if (activeWorldKey !== worldKey) {
                activeWorldKey = worldKey;
                roles = DEFAULT_ROLES.slice();
            }
        }
        var playerState = args[0];
        if (playerState.isNull() || roles.length === 0) {
            return;
        }
        var index = randomNum(roles.length);
        var role = roles[index];
        var newRoleData = UDH_PlayerRoleData_FindByType(role, playerState);
        if (!newRoleData.isNull()) {
            roles.splice(index, 1);
            args[1] = newRoleData;
        }
    } catch (e) {}
}

// ============================================================================
// 3. フック適用
// ============================================================================

Interceptor.attach(ADH_PlayerState_SetPlayerRole_addr, {
    onEnter: onSetPlayerRoleEnter,
});
