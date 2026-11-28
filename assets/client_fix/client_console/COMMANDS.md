# Dread Hunger 客户端调试控制台命令速查（`client_console.dll`）

> 本文档面向**大厅（单人本地场景 / 教程）**及**联机连接操作**，全部命令与召唤路径均已针对原版 `DreadHunger-Win64-Shipping.exe` 与 `DreadHunger-WindowsNoEditor.pak` 实际反汇编/索引核实。
>
> - **呼出热键**：按 **`~`** 或 **`F10`**（推荐，避开中文 / 日语输入法拦截）切换单行输入 / 展开历史 / 关闭。
> - **自动解锁**：`client_console.dll` 已在 `APlayerController::BeginPlay` 自动为本地控制器创建 `UDH_CheatManager`（并补丁放开 `EnableCheats`），进大厅后直接输入即可生效。

---

## 1. 连接服务器与切换地图命令

| 命令 | 示例 | 说明 |
| :--- | :--- | :--- |
| `open <IP:端口>` | `open 127.0.0.1:7895` | **直连指定专用服务器**（支持 IPv4 / 域名 + 端口） |
| `open <地图名>` | `open Expanse_Persistent` | **本地单人加载地图**（在大厅直接进单机地图探索/测试） |
| `disconnect` | `disconnect` | 断开当前服务器连接并返回主菜单/大厅 |
| `reconnect` | `reconnect` | 重新连接上一次连接过的服务器地址 |
| `cancel` | `cancel` | 取消当前正在进行的连接或切图请求 |
| `RestartLevel` | `RestartLevel` | 重置并重新加载当前本地地图（大厅/单人模式有效） |
| `SwitchLevel <URL>` | `SwitchLevel 127.0.0.1:7895` | 切换到指定服务器或本地地图（等同 `open`） |
| `LocalTravel <地图名>` | `LocalTravel MenuLobby` | 本地切换地图 |
| `quit` / `exit` | `quit` | 立即退出游戏客户端 |

### 可本地 `open` 的游戏地图名（已核对原版 PAK `.umap`）

| 地图名 | 说明 |
| :--- | :--- |
| `MenuLobby` | 大厅码头（Dock） |
| `Expanse_Persistent` | 广漠（The Expanse） |
| `Approach_Persistent` | 山顶 / 接近（The Approach） |
| `Departure_Persistent` | 启程（Departure） |
| `TutorialMission` | 教程关卡（Tutorial） |

---

## 2. 坐标显示与实时调试命令（大厅直接生效）

| 命令 | 示例 | 说明 |
| :--- | :--- | :--- |
| `ShowDebug` | `ShowDebug` | **开关左上角实时 HUD 调试面板**，显示自身世界坐标 `Location: X=... Y=... Z=...`、朝向 `Rotation: P=... Y=... R=...`、速度与移动状态；再输一次 `ShowDebug` 或 **`ShowDebug None`** 关闭 |
| `ShowDebug <类别>` | `ShowDebug Camera` | 切换/叠加指定调试视图：`Camera`（镜头坐标与 FOV）、`Physics`（物理与速度）、`Input`（输入）、`Bones`（骨骼）、`Animation`（动画）、`Collision`（碰撞）、`Reset`（重置） |
| `DisplayAllLocation <类名>` | `DisplayAllLocation DH_HumanCharacter` | **在屏幕 HUD 持续实时显示指定类所有对象的世界 XYZ 坐标**。常用类：`DH_HumanCharacter`（人类角色）、`DH_Warship`（大船）、`DH_Character`（所有人类/动物/食人鬼） |
| `DisplayAllRotation <类名>` | `DisplayAllRotation DH_HumanCharacter` | 在屏幕 HUD 持续实时显示指定类所有对象的朝向角度 |
| `DisplayAll <类名> <属性名>` | `DisplayAll DH_HumanCharacter CurrentHealth` | 在屏幕 HUD 实时监控对象属性（如 `CurrentHealth`、`Hunger`、`Warmth`） |
| `DisplayClear` | `DisplayClear` | 清空由 `DisplayAll*` 开启的所有屏幕常驻坐标/属性显示 |
| `GetAllLocation <类名>` | `GetAllLocation DH_HumanCharacter` | 一次性将指定类所有对象的当前坐标打印到控制台历史窗口 |
| `GetAllRotation <类名>` | `GetAllRotation DH_HumanCharacter` | 一次性将指定类所有对象的当前朝向打印到控制台历史窗口 |
| `ToggleDebugCamera` | `ToggleDebugCamera` | 切换自由调试相机（脱离角色自由飞行，屏幕同步显示镜头与准星目标坐标/距离/材质）；再输一次恢复 |
| `BugItGo <X> <Y> <Z> <Pitch> <Yaw> <Roll>` | `BugItGo 0 0 500 0 0 0` | 直接瞬移到指定世界坐标与朝向（配合 `ShowDebug` / `GetAllLocation` 获取的坐标使用） |
| `ShowHUD` | `ShowHUD` | 隐藏/显示游戏 HUD |

---

## 3. Dread Hunger 游戏专用命令（`UDH_CheatManager`，实存有效）

> **关于 `GiveInventory` 物品名的重要提示**：
> 底层匹配的是**当前客户端界面语言下、去掉空格后的物品显示名**（忽略大小写），而非内部蓝图名：
> - 英文界面：`GiveInventory Coal 5`、`GiveInventory BoneDagger 1`、`GiveInventory Flintlock 1`、`GiveInventory PowderKeg 1`
> - 中文 / 日语界面：需输入当前界面对应的中文 / 日语显示名（去空格），如中文界面 `GiveInventory 煤炭 5`、日语界面 `GiveInventory 石炭 5`；如果想无视语言直接刷出道具，请用第 4 节的 `Summon`！

### 3.1 物品、背包与燃料

| 命令 | 示例 | 说明 |
| :--- | :--- | :--- |
| `GiveInventory <物品显示名> <数量>` | `GiveInventory Coal 5` | 刷取指定道具到背包（详见上方语言提示） |
| `GiveBackpack` | `GiveBackpack` | 给予背包（扩容槽位） |
| `AddFuel <数量> <物品名>` | `AddFuel 5 Coal` | 向船只锅炉添加燃料 |

### 3.2 角色身份、生理数值与图腾咒文

| 命令 | 示例 | 说明 |
| :--- | :--- | :--- |
| `SetIsThrall <0\|1>` | `SetIsThrall 1` | 切换自身内鬼（傀儡）状态（`1` 开启 / `0` 关闭） |
| `ForceThrall` / `ForceSurvivor` | `ForceThrall` | 强制将自身设为内鬼 / 幸存者 |
| `SetHunger <数值>` | `SetHunger 100` | 设置饥饿值 |
| `SetWarmth <数值>` | `SetWarmth 100` | 设置体温值 |
| `SetSanity <数值>` | `SetSanity 100` | 设置理智值 |
| `SetIsCannibal <数值>` | `SetIsCannibal 1.0` | 设置食人度（`0`~`1`） |
| `SetSpellCharge <数值>` | `SetSpellCharge 100` | 设置图腾咒文充能 |
| `ResetSpellCooldowns` | `ResetSpellCooldowns` | 立即重置所有咒文冷却 |
| `TakeDamage <伤害> <延迟秒>` | `TakeDamage 25 0` | 对自身造成指定伤害 |
| `Spectate` | `Spectate` | 切换为旁观模式 |

### 3.3 时间、天气、AI 与流程

| 命令 | 示例 | 说明 |
| :--- | :--- | :--- |
| `SetTOD <小时>` | `SetTOD 12` | 设置当前时间（`0`~`24`，如 `12` 正午 / `0` 午夜） |
| `AdvanceDate` | `AdvanceDate` | 推进日期天数 |
| `SetBlizzardIntensity <强度>` | `SetBlizzardIntensity 0.8` | 设置暴风雪强度（`0` 关闭 ~ `1` 最大） |
| `AIIgnoreMe <0\|1>` | `AIIgnoreMe 1` | 让动物与食人鬼忽略自己 |
| `ShipEscaped` | `ShipEscaped` | 触发船只脱出事件 |
| `AllowLobbyStart` | `AllowLobbyStart` | 允许大厅直接开始流程 |
| `SetMaxPlayers <人数>` / `SetNumberOfThralls <人数>` | `SetMaxPlayers 8` | 修改最大玩家数 / 内鬼人数 |
| `EndMatch <0\|1>` | `EndMatch 1` | 触发结算（`1` 船员胜 / `0` 内鬼胜） |
| `DisplayMatchEndMessage` / `ShowPreGameInstructions` | `ShowPreGameInstructions` | 显示结算提示 / 开局引导界面 |
| `SetAllowAchievements <0\|1>` | `SetAllowAchievements 1` | 开关成就允许标记 |

> 注：`UDH_CheatManager` 中还存在 `Crash` 命令（故意触发客户端崩溃），请勿误输。

---

## 4. 角色控制、时间与 `Summon` 召唤全表（船只 / 建筑 / 容器 / 物品 / 生物）

### 4.1 角色与世界控制命令

| 命令 | 示例 | 说明 |
| :--- | :--- | :--- |
| `Summon <类名或完整路径>` | `Summon BP_BoneClub_Pickup_C` | 在准星前方召唤指定 Actor（详见下方召唤全表与路径说明） |
| `Slomo <倍率>` | `Slomo 1.45` | 调整世界时间流速（`1` 正常、`1.45` 加速、`0.5` 慢动作） |
| `God` | `God` | 开关无敌模式 |
| `Fly` / `Ghost` / `Walk` | `Fly` | 飞行 / 穿墙飞行 / 恢复正常步行 |
| `Teleport` | `Teleport` | 瞬移至准星指向位置 |
| `ChangeSize <倍率>` | `ChangeSize 2` | 缩放角色体型（`ChangeSize 1` 恢复） |
| `DamageTarget <伤害>` / `DestroyTarget` | `DestroyTarget` | 对准星目标造成伤害 / **直接删除准星指向的召唤物** |
| `PlayersOnly` / `Pause` | `PlayersOnly` | 冻结 AI 与物理动画 / 暂停本地世界 |
| `SetName <昵称>` / `FOV <角度>` | `SetName Allen Iverson` | 修改当前玩家名称 / 调整视野角度 |
| `ViewSelf` / `ViewActor <名>` / `ViewClass <类名>` | `ViewSelf` | 切回自身视角 / 观察指定对象或类 |
| `EnableCheats` | `EnableCheats` | 手动补建 `CheatManager`（一般进大厅已自动启用） |

> **`Summon` 短名 vs 完整路径的重要技巧（已反汇编 `0x27761C0` 确认）**：
> - **短名**（如 `Summon BP_BoneClub_Pickup_C`）：只能召唤**当前地图已加载进内存**的蓝图类；如果大厅没预加载该资源（例如废弃建筑、冰墙、熊、可开的大船等），短名会无反应。
> - **完整路径**（如 `Summon /Game/Blueprints/Ship/BP_Warship.BP_Warship_C`）：引擎会自动触发 `StaticLoadObject` 直接从 PAK 按需加载并刷出来，**在大厅里也能召唤任意船只、建筑、箱子、动物与道具！**
> - 召唤出太大的船或建筑挡路时，把准星对准它输入 **`DestroyTarget`** 即可删除。

### 4.2 船只与船体构件

| 说明 | 短名 | 完整路径（大厅未预加载时直接复制整段接在 `Summon ` 后） |
| :--- | :--- | :--- |
| 完整可航行战船 | `BP_Warship_C` | `/Game/Blueprints/Ship/BP_Warship.BP_Warship_C` |
| 大厅停泊版战船 | `BP_Warship_Docked_C` | `/Game/Blueprints/Ship/BP_Warship_Docked.BP_Warship_Docked_C` |
| 船只锅炉 | `BP_WarshipBoiler_C` | `/Game/Blueprints/Ship/BP_WarshipBoiler.BP_WarshipBoiler_C` |
| 船舵 | `BP_WarshipHelm_C` | `/Game/Blueprints/Ship/BP_WarshipHelm.BP_WarshipHelm_C` |
| 船钟 | `BP_Bell_C` | `/Game/Blueprints/Ship/BP_Bell.BP_Bell_C` |
| 锅炉压力表 | `BP_ShipsGauge_C` | `/Game/Blueprints/Ship/BP_ShipsGauge.BP_ShipsGauge_C` |
| 锅炉排气口 | `BP_BoilerVent_C` | `/Game/Blueprints/Ship/BP_BoilerVent.BP_BoilerVent_C` |
| 桅杆绳索 / 瞭望台绳索 | `BP_Rigging_C` / `BP_CrowsNestRigging_C` | `/Game/Blueprints/Ship/BP_Rigging.BP_Rigging_C` |
| 救生艇（储物） | `BP_LifebOat_Storage_Empty_C` | `/Game/Blueprints/Environment/EnvironmentContianers/BP_LifebOat_Storage_Empty.BP_LifebOat_Storage_Empty_C` |
| 船体/甲板/舱壁破口 | `BP_HullBreach_C` / `BP_FloorBreach_C` / `BP_WallBreach_C` | `/Game/Blueprints/Ship/BP_HullBreach.BP_HullBreach_C` |
| 英国国旗 / 小号国旗 | `BP_BritishFlag_C` / `BP_BritishFlag_Small_C` | `/Game/Environment/Blueprints/Flag/BP_BritishFlag.BP_BritishFlag_C` |
| 船尾旗帜（01~08） | `BP_SternFlag_01_C` ~ `BP_SternFlag_08_C` | `/Game/Blueprints/Ship/Customization/Flags/BP_SternFlag_01.BP_SternFlag_01_C` |

### 4.3 建筑、工作台、炉灶、篝火、门与地形障碍

| 说明 | 短名 | 完整路径 |
| :--- | :--- | :--- |
| 捕鲸站废弃建筑（03~06） | `BP_SM_DerelictBuilding_03_C` ~ `06_C` | `/Game/Environment/Kits/WhalingStation/Blueprints/BP_SM_DerelictBuilding_03.BP_SM_DerelictBuilding_03_C` |
| 探险家帐篷 | `BP_ExployersTent_C` | `/Game/Environment/Placeholders/Structures/BP_ExployersTent.BP_ExployersTent_C` |
| 工作台 | `BP_WorkBench_C` | `/Game/Blueprints/Game/Crafting/BP_WorkBench.BP_WorkBench_C` |
| 炉灶（大 / 小 / 壁炉） | `BP_Stove_C` / `BP_Stove_Small_C` / `BP_Stove_Fireplace_C` | `/Game/Blueprints/Game/Crafting/BP_Stove.BP_Stove_C` |
| 篝火 | `BP_Campfire_C` | `/Game/Blueprints/Environment/BP_Campfire.BP_Campfire_C` |
| 内鬼图腾 / 温迪戈图腾 | `BP_Totem_C` / `BP_Totem_Wendigo_C` | `/Game/Blueprints/Game/Totems/BP_Totem.BP_Totem_C` |
| 军械库门 / 密码锁轮 | `BP_ArmoryDoor_C` / `BP_ArmoryLockWheel_C` | `/Game/Environment/Blueprints/Doors/BP_ArmoryDoor.BP_ArmoryDoor_C` |
| 禁闭室门 / 船员门 / 船长门 / 雪地木门 | `BP_BrigDoor_C` / `BP_CrewDoor_C` / `BP_FancyDoor_C` / `BP_Door_Snow_C` | `/Game/Environment/Blueprints/Doors/BP_BrigDoor.BP_BrigDoor_C` |
| 冰墙（1~3）/ 可炸毁冰墙 | `BP_IceWall_C` / `BP_IceWall_2_C` / `BP_IceWall_3_C` / `BP_DestructibleIceWall_C` | `/Game/Environment/Blueprints/IceWall/BP_IceWall.BP_IceWall_C` |
| 浮冰块（大 / 中 / 小） | `BP_PackIceSheet_Large_C` / `Medium_C` / `Small_C` | `/Game/Environment/Blueprints/PackIce/BP_PackIceSheet_Large.BP_PackIceSheet_Large_C` |
| 可攀爬岩壁 | `BP_ClimableRockFace_C` | `/Game/Blueprints/Ship/BP_ClimableRockFace.BP_ClimableRockFace_C` |

### 4.4 容器、补给箱、雪橇、家具与大厅设施

| 说明 | 短名 | 完整路径 |
| :--- | :--- | :--- |
| 煤炭雪橇 / 船上煤箱 | `BP_CoalStorage_Sled_C` / `BP_CoalStorage_Sled_V2_C` / `BP_CoalStorage_C` | `/Game/Blueprints/Environment/BP_CoalStorage_Sled.BP_CoalStorage_Sled_C` |
| 储物箱 / 船长箱 / 弹药箱 | `BP_StorageTrunk_C` / `BP_StorageTrunk_Captain_C` / `BP_StorageTrunk_Ammo_C` | `/Game/Blueprints/Environment/BP_StorageTrunk.BP_StorageTrunk_C` |
| 医疗箱 / 背包箱 / 高价值补给箱 | `BP_StorageTrunk_Medical_C` / `BP_StorageTrunk_BackPack_C` / `BP_StorageTrunk_Supplies_High_C` | `/Game/Blueprints/Environment/EnvironmentContianers/BP_StorageTrunk_Supplies_High.BP_StorageTrunk_Supplies_High_C` |
| 高级板条箱 / 硝化甘油箱 | `BP_CoveredCrate_Storage_High_C` / `BP_CoveredCrate_Storage_Nitro_C` | `/Game/Blueprints/Environment/EnvironmentContianers/BP_CoveredCrate_Storage_High.BP_CoveredCrate_Storage_High_C` |
| 可破坏木箱 / 可破坏雪橇 | `BP_Destructible_Storage_Crate_01_C` / `BP_Destructible_Storage_Sledge_01_C` | `/Game/Blueprints/Environment/BP_Destructible_Storage_Crate_01.BP_Destructible_Storage_Crate_01_C` |
| 保险箱 / 埋藏保险箱 / 埋藏硝化甘油 / 坟墓 | `BP_StrongBox_C` / `BP_BuriedStrongbox_C` / `BP_BuriedNitro_C` / `BP_Grave_C` | `/Game/Blueprints/Environment/StrongBox/BP_StrongBox.BP_StrongBox_C` |
| 枪械陈列柜 / 军械枪柜 | `BP_GunCabinet_C` / `BP_GunLocker_C` | `/Game/Blueprints/Environment/StrongBox/BP_GunCabinet.BP_GunCabinet_C` |
| 上下铺 / 船长床 / 吊床 / 冰屋复活床 | `BP_Bunkbed_C` / `BP_ReviveBed_Captain_C` / `BP_ReviveBed_CrewHammock_C` / `BP_ReviveBed_Igloo_C` | `/Game/Blueprints/Environment/BP_ReviveBed_Igloo.BP_ReviveBed_Igloo_C` |
| 大厅设施（扑克桌 / 地图桌 / 魔典 / 日志 / 留声机 / 选角台） | `BP_DealerTable_C` / `BP_MapTable_C` / `BP_Grimoire_C` / `BP_Journal_C` / `BP_Phonograph_Stationary_C` / `BP_RoleSelectStation_C` | `/Game/Blueprints/Game/Lobby/BP_DealerTable.BP_DealerTable_C` |
| 装饰与趣味道具（圣诞装饰 / 南瓜 / 吊灯 / 玻璃浮球） | `BP_XMasDeco_C` / `BP_G_Pumpkins_C` / `BP_HangingLantern_C` / `BP_DestructibleGlassBuoy_C` | `/Game/Blueprints/Ship/Customization/Seasonal/BP_XMasDeco.BP_XMasDeco_C` |
| 爆炸实体（硝化甘油 / 火药 / 锅炉） | `BP_Explosion_Nitro_C` / `BP_Explosion_Gunpowder_C` / `BP_Explosion_Boiler_C` | `/Game/Blueprints/Game/BP_Explosion_Nitro.BP_Explosion_Nitro_C` |

### 4.5 武器、工具、燃料与消耗品掉落物（`BP_*_Pickup_C`，不受界面语言影响）

> 以下均可直接 `Summon <短名>`，若大厅未预加载则用 `/Game/Blueprints/Inventory/<子目录>/<文件名>.<文件名>_C`（硝化甘油路径为 `/Game/Blueprints/Environment/Nitro/BP_Nitro_Pickup.BP_Nitro_Pickup_C`）。

- **近战与远程武器**：
  - `BP_BoneClub_Pickup_C`（骨棒，注意拼写 `Pickup`） / `BP_BoneDagger_Pickup_C`（骨刀） / `BP_Sword_Pickup_C`（军刀）
  - `BP_Flintlock_Pickup_C`（燧发手枪） / `BP_Flintlock_Ammo_Pickup_C`（弹药） / `BP_Gunpowder_Pickup_C`（火药） / `BP_GunParts_Pickup_C`（枪械零件）
  - `BP_Musket_Pickup_C`（火枪） / `BP_Bow_Pickup_C`（弓） / `BP_Arrows_Pickup_C`（箭）
  - `BP_WoodAxe_Pickup_C`（伐木斧） / `BP_IceAxe_Pickup_C`（冰镐） / `BP_Cleaver_Pickup_C`（菜刀） / `BP_Shovel_Pickup_C`（铲子）
- **工具、钥匙与陷阱**：
  - `BP_Lantern_Pickup_C`（提灯） / `BP_Spyglass_Pickup_C`（望远镜） / `BP_BearTrap_Pickup_C`（捕兽夹）
  - `BP_SkeletonKey_Pickup_C`（万能钥匙） / `BP_CaptainsKey_Pickup_C`（船长钥匙） / `BP_Whetstone_Pickup_C`（磨刀石）
- **燃料、爆炸物与医疗**：
  - `BP_Coal_Pickup_C`（煤炭） / `BP_CoalBarrel_Pickup_C`（煤桶） / `BP_Powderkeg_Pickup_C`（火药桶） / `BP_Nitro_Pickup_C`（硝化甘油）
  - `BP_Syringe_Pickup_C`（注射器） / `BP_Laudanum_Pickup_C`（鸦片酊） / `BP_Poison_Pickup_C`（毒药） / `BP_Antidote_Pickup_C`（解毒剂）
- **食物与合成材料**：
  - `BP_Stew_Pickup_C`（炖菜） / `BP_Tea_Pickup_C`（茶） / `BP_Herbs_Pickup_C`（草药）
  - `BP_CookedMeat_Pickup_C`（熟肉） / `BP_AnimalMeat_Pickup_C`（生肉） / `BP_HumanMeat_Pickup_C`（人肉） / `BP_Blubber_Pickup_C`（鲸脂）
  - `BP_IronIngot_Pickup_C`（铁锭） / `BP_LeadIngot_Pickup_C`（铅锭） / `BP_Nails_Pickup_C`（钉子） / `BP_Stick_Pickup_C`（木棍） / `BP_Rock_Pickup_C`（石头） / `BP_Sinew_Pickup_C`（肌腱） / `BP_WolfPelt_Pickup_C`（狼皮）

### 4.6 生物、食人鬼、人类角色与 NPC

| 说明 | 短名 | 完整路径 |
| :--- | :--- | :--- |
| 北极熊 / 狼 | `BP_Predator_Bear_C` / `BP_Predator_Wolf_C` | `/Game/Blueprints/AI/Predators/BP_Predator_Bear.BP_Predator_Bear_C` |
| 兔子 / 海豹 / 老鼠 / 海鸥 | `BP_Prey_Rabbit_C` / `BP_Prey_Seal_C` / `BP_Prey_Rat_C` / `BP_Prey_Seagull_C` | `/Game/Blueprints/AI/Prey/BP_Prey_Rat.BP_Prey_Rat_C` |
| 食人鬼（普通 / 爬行 / 蹒跚） | `BP_Cannibal_C` / `BP_Cannibal_Crawler_C` / `BP_Cannibal_Shambler_C` | `/Game/Blueprints/AI/Cannibal/BP_Cannibal.BP_Cannibal_C` |
| 人类角色 / 囚犯 | `BP_HumanCharacter_C` / `BP_PrisonerPawn_C` | `/Game/Blueprints/Player/BP_HumanCharacter.BP_HumanCharacter_C` |
| 人类 AI（船长 / 猎人 / 海兵） | `BP_NPC_Captain_Driver_C` / `BP_NPC_Hunter_C` / `BP_NPC_Marine_C` | `/Game/Blueprints/AI/Human/BP_NPC_Marine.BP_NPC_Marine_C` |
| 大厅商人 NPC（帽子 / 首饰 / 面具 / 烟斗 / 船只 / 咒文） | `BP_HatMerchant_C` / `BP_JewelryMerchant_C` / `BP_MaskMerchant_C` / `BP_PipeMerchant_C` / `BP_ShipMerchant_C` / `BP_SpellMerchant_C` | `/Game/Blueprints/Game/Lobby/Merchants/BP_ShipMerchant.BP_ShipMerchant_C` |

---

## 5. 已确认被原版 Shipping 客户端置空的命令（勿再尝试）

以下网传/开发期命令经反汇编核实，在原版 `DreadHunger-Win64-Shipping.exe` 中已被官方编译为空操作（`ret 0`）或未注册，输入后无任何效果：
- **游戏专用（已置空）**：`UnlockArmory`、`BearFight`、`SpawnCannibalsOnMe`、`SetIsSpiritWalking`、`SetShipHealth`、`SetStorageLimit`、`GiveQuest`、`GiveRandomQuest`、`SetTutorialChapter`、`CompleteCurrentChapter`、`RandomizeThralls`、`ShowConnectToIP`、`SetAllowAllCosmetics`、`EquipCosmetic` / `RemoveCosmetic` / `EquipShipCosmetic` / `RemoveShipCosmetic` / `ResetCosmeticUnlocks`、`LoadReplay` / `DownloadReplay` / `ConvertReplay`、`IgnoreAnyExplorersAliveCheck`、`Scumbag`、`UseCheatDetection`、`ExportMatchStats`、`ExportTitleData`、`DumpEntitlementStates`、`HasEntitlement`、`ResetAchivements`、`GetIPCountry`、`SimulateLostServerConnection`、`SimulateDifferentServerVersion`
- **引擎命令（已裁剪）**：`Help`（未注册）、`LogLoc`（Shipping 裁剪了日志打印，请改用第 2 节的 `ShowDebug` / `DisplayAllLocation` / `GetAllLocation`）
