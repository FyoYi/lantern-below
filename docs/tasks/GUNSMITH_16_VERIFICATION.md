# 枪匠 16 配件验收记录

## 基线与范围

- 仓库为 FyoYi/lantern-below。先执行 `git fetch origin integration/battle-parity-ui-20261227`，核对 FETCH_HEAD、初始 HEAD 和新分支创建记录，三者均为 `577f1811c92d76305bf1b43140585df7ab7424e5`。
- 工作分支为 `FyoYi/gunsmith-16-attachments-20261227`。Orca 已从该 SHA 创建独立分支，启动时工作区干净。
- `git diff --exit-code 577f1811c92d76305bf1b43140585df7ab7424e5 -- config/weapons config/combat.json` 无输出，退出码为 0，覆盖 9 个受保护文件。
- 保留协议 24 和六槽结构，模型索引 0 至 9 不变，10 至 15 依次为消焰器、收束器、2 倍镜、直角握把、轻型握把和轻型折叠托。贴图缓存将拆匣状态独立成布尔键，以免占用第 16 位。
- 原有键位、角色、地图与激光模块未改动。地图默认 CapsLock，激光长度 224px。新增枪口使用消焰器 5px、收束器 4px 的装枪几何。
- 方案中心继续使用现有 `config/profiles/plan-<名称>.json` 和全量包、补丁包。开发者调参同步更新当前方案与 `config/attachments.json`。旧包缺失的型号或字段从独立出厂表补齐。

## 默认值复核

任务书按 22 项编号，逐项拆开有 26 个独立键。以第二节每款明确列出的键值为期望，未列值置零，逐款对比 JSON。416 项中非零 106 项，零值 310 项。测试另将出厂表与 JSON 对比。下表列出全部非零项。

| 索引 | 型号 | 参数 |
|---|---|---|
| 0 | `MuzzleBrake` | `aim_time_pct` +6、`draw_stow_pct` +6、`move_scale_pct` -2、`recoil_pct` -22、`camera_shake_pct` -18、`move_spread_pct` -10、`bloom_pct` -20、`flash_pct` +35、`attack_sound_pct` +18 |
| 1 | `VerticalGrip` | `aim_time_pct` +10、`draw_stow_pct` +8、`move_scale_pct` -3、`recoil_pct` -22、`camera_shake_pct` -16、`recovery_pct` +10、`bloom_pct` -16 |
| 2 | `Suppressor` | `aim_time_pct` +14、`reload_time_pct` +6、`draw_stow_pct` +14、`move_scale_pct` -4、`recoil_pct` -8、`muzzle_spread_pct` -5、`bloom_pct` -6、`speed_pct` -10、`flash_pct` -100、`attack_sound_pct` -60 |
| 3 | `RedDot` | `aim_time_pct` -18、`draw_stow_pct` -4、`ads_turn_pct` +10、`ads_spread_pct` -8、`aim_look_px` +28 |
| 4 | `Scope4` | `aim_time_pct` +16、`draw_stow_pct` +12、`move_scale_pct` -4、`ads_move_pct` -10、`ads_turn_pct` -18、`ads_spread_pct` -22、`aim_look_px` +105 |
| 5 | `Scope8` | `aim_time_pct` +26、`draw_stow_pct` +18、`move_scale_pct` -6、`ads_move_pct` -22、`ads_turn_pct` -30、`ads_spread_pct` -28、`aim_look_px` +170 |
| 6 | `Extended` | `aim_time_pct` +10、`reload_time_pct` +16、`round_load_pct` +10、`draw_stow_pct` +10、`move_scale_pct` -4、`mag_capacity_pct` +35 |
| 7 | `Quick` | `aim_time_pct` -6、`reload_time_pct` -26、`round_load_pct` -22、`draw_stow_pct` -6、`reload_move_pct` +15、`reload_sound_pct` +15 |
| 8 | `Stock` | `aim_time_pct` +4、`draw_stow_pct` +4、`move_scale_pct` -2、`recoil_pct` -14、`recovery_pct` +18、`stability_pct` +18、`decay_pct` +12 |
| 9 | `Laser` | `aim_time_pct` -12、`draw_stow_pct` +2、`muzzle_spread_pct` -5、`hip_spread_pct` -30、`move_spread_pct` -20 |
| 10 | `FlashHider` | `aim_time_pct` +4、`draw_stow_pct` +4、`recoil_pct` -10、`bloom_pct` -8、`flash_pct` -100、`attack_sound_pct` -15 |
| 11 | `Choke` | `aim_time_pct` +10、`draw_stow_pct` +10、`move_scale_pct` -3、`recoil_pct` +16、`muzzle_spread_pct` -35、`move_spread_pct` +12、`range_pct` +12、`flash_pct` +10 |
| 12 | `Scope2` | `aim_time_pct` +9、`draw_stow_pct` +6、`move_scale_pct` -2、`ads_turn_pct` -8、`ads_spread_pct` -16、`aim_look_px` +60 |
| 13 | `AngledGrip` | `aim_time_pct` -22、`draw_stow_pct` -15、`ads_move_pct` +12、`ads_turn_pct` +10、`recoil_pct` -6、`bloom_pct` +6 |
| 14 | `LightGrip` | `aim_time_pct` -10、`stability_pct` +20、`ads_spread_pct` -22、`bloom_pct` +12 |
| 15 | `LightStock` | `aim_time_pct` -16、`draw_stow_pct` -20、`move_scale_pct` +8、`ads_move_pct` +16、`recoil_pct` +10、`camera_shake_pct` +12、`stability_pct` -12 |

操作性评分取前八项的有符号平均值。四种耗时取反，持枪、开镜、换弹移速和开镜转速取正。评分只展示，不参与战斗乘算。百分比逐配件相乘，最终倍率通常限于 0.05 至 8，声光允许到零。前探和倍率增量相加，装配后的倍率限于 0.65 至 2.5。霰弹枪沿用原本逐发装填的基础时长并应用单颗装填修正。

## 环境与验证边界

使用 Windows GNU Rust 工具链和本机 Qt MinGW GCC 链接器。系统默认 GCC 缺少 libgcc_eh，切换仅作用于构建进程。链接器出现 `corrupt .drectve at end of def file` 警告。测试使用进程级隔离 APPDATA、LOCALAPPDATA，按仓库已有验证方式设置 RUST_MIN_STACK=67108864，并使用测试优化级别 1。未手动启动游戏窗口或额外竞技 Bot 对局。

## 第五节专项验收

以下专项筛选共 31 项通过，0 项失败，另行执行了完整库测试。未修改任何测试的忽略标记。

1. **协议。** `server_authoritative_wire_preserves_every_attachment_combination` 遍历全部 65,536 个源掩码。按六槽安装同槽替换后，槽位条目和掉落物经编码、解码与原条目一致。第 16 款位值为 0x8000。非法同槽重复仍由解码器拒绝。移位前用 u32 扩宽。
2. **兼容与校验。** `attachment_migration_crc_and_room_scope` 验证缺段、缺字段、用户武器数值保留、全量与补丁压缩包往返、CRC 变化以及退出房间后恢复。局域网 `gun_lab_loopback` 用折叠托倍率增量 -0.325 测试临时作用域，商店 `workshop_patch_roundtrip` 用 2 倍镜弹速 +23.5% 测试上传下载。
3. **战斗。** `attachment_training_launch_reload_sound_and_detach` 给折叠托写入 26 个值，核对实际设置、移动速度、举镜后相机、弹丸的射程与速度、零火光、枪声和换弹声波、装弹及卸下时的余弹。卸下后逐项比较裸枪数据。另测倍率上下限、减容、六槽叠加、固有散布与动态扩散分离。
4. **几何。** `weapon_art::parity_raster_vs_launch` 通过。7 把远程武器 × 5 种枪口态 × 5 款角色 × 365 个角度共 63,875 组。每个整度从 0° 到 360°，另加 89.999°、90.001°、269.999°、270.001°。实测均小于 0.001px，未宣称浮点误差严格等于零。
5. **图标与贴图。** 16 款图标均通过不透明像素大于 40 的检查。装枪图层、激光与握把间隙、扩容和快速弹匣拆卸区域、复原测试通过。已离屏导出 7 枪新配件组合。单机军械库 41 个货架持续 1,805 帧保留 ID，间距大于 50px，补货与掉落物上限检查通过。旧靶场测试发现新增配件拦截换枪和地面武器拾取，改为两排并优先拾取距离更近的武器，5 项相关回归复测通过。

## 基线失败对照

在本工作区的构建输出目录用 `git archive 577f1811c92d76305bf1b43140585df7ab7424e5` 展开原版，未操作其他工作树。用该原版编译测试并逐项对照。两项过时的红线断言已按基线实际机制更新并复测通过。木地板测试在点火后推进 90 次 1/30 秒模拟，保留大于初始半径 1.15 倍的判定。浅水测试保留每帧小于 0.001 的误差限制，按浅水禁跑且步行速度与陆地一致计算。未改燃烧和涉水逻辑。

下列失败均在未修改的基线上复现，未更改这些断言或对应玩法。

| 测试 | 基线与本分支的失败点 |
|---|---|
| survival_geometry | 种子 3，序号 16 的 (205, 38) 未被阻挡，开门后距离仍为 65535。失败在扇区选点，早于物资刷新 |
| survival_sills | 窗台 (277, 22) 向下穿越失败。两版方向均为 (0, 1)，窗台碰撞逻辑无改动 |
| swim_and_dive | 从浅水起跳瞬移深水后预期高度 0，实际均为 3.9694448。仍有起跳高度，未改水域与跳跃逻辑 |
| valley_medical_authority | 两版生命值恢复结果 71.00021 与精确 71 比较。此处没有装枪操作 |
| survival_full_clock | 种子 137 终局两版均为箱子 3、区域 0、掉落物 340。失败在箱子非空，地面物资数量符合预期 |
| cache_pickup_two_humans | 更换护甲后背包应为空。两版均将原 Lv1 护甲（耐久 9877）放入背包，地上 0 件，未涉及配件 |
| ruins_human_rounds | 人类出生位置均为 (1872, 11888)，期望 (9552, 9488)。未改出生选点 |
| unified_play_original_solo_trace | 第 85 帧裸枪坐标均为 (269.50024, 335.96527)，期望 (299.10034, 335.96527)，偏差超过 0.001 |
| unified_play_stationary_target | 独立进程裸枪回放均命中 18 次，第 264 帧累计伤害 1114，未死亡，失败在死亡时间断言 |
| survival_udp（仅客户端） | 快照含非本地槽位的队友出生点，未通过仅包含本地槽位的断言。未改队友可见性或快照格式 |

## 首次交付 ea20f015 的六条命令（保留原始结果）

| 命令 | 结果 |
|---|---|
| `cargo check --bin lantern-below` | 通过，退出码 0 |
| `cargo check --no-default-features --features server --bin lantern-server` | 通过，退出码 0 |
| `cargo test --lib` | 403 通过，11 失败，24 项原有忽略，0 项过滤，退出码 101。耗时 550.71 秒，valley_udp_full_clock 通过 |
| `cargo test --no-default-features --features server --lib` | 289 通过，10 失败，23 项原有忽略，0 项过滤，退出码 101。耗时 64.96 秒 |
| `cargo build --release --bin lantern-below` | 通过，退出码 0，29,713,424 字节 |
| `cargo build --release --no-default-features --features server --bin lantern-server` | 通过，退出码 0，8,389,843 字节 |

客户端完整库失败项包括上表 10 项及 `grass_loopback`（满血使用饮料后快照与拾取时不一致）。服务端包括上表前 9 项及 `carbine_hits_immediately_before_the_player_moves_backward`（裸枪命中伤害范围）。后两项分别用最终客户端和服务端测试二进制单线程复测，均单独通过，未据此改写整套结果。未另开竞技 Bot 对局，库套件自身的竞技测试保留运行。没有调整既有忽略标记或过滤完整库。

未验证真实公网商店和跨机器房间，未启动交互式窗口人工确认不同 DPI 下的操作观感。联机与商店验证采用本机回环和包往返，美术验证采用离屏输出和自动化断言。

## 同机复验与归因

从原分支首个提交 `ea20f0152658f7399ffeebc567525cf011b1d8a0` 继续，父提交为指定原版。用 Git 对象逐个核对原版归档的 src、config、Cargo.toml、Cargo.lock、build.rs，统一换行后 115 个文件全部一致。两版都使用相同工具链、测试优化级别和栈大小，分别隔离配置目录。客户端 4 个测试线程，服务端 2 个。完整库均未筛选。下述额外探针仅在构建目录中的归档副本运行，未把诊断输出或固定种子写入游戏逻辑。

### 两项偶发失败

1. `net::lan::browser::tests::grass_loopback` 在第二局选择最近的药品，房间种子决定种类。原版全套本次通过，但原版二进制单线程连跑第 6 次复现首次交付的失败。前 5 次为急救包、绷带、急救包、绷带、急救包，第 6 次饮料的使用状态为 `Some((1, Drink, 238, 240))`，与首次失败一致。满血时绷带和急救包不可用，能量未满时饮料可用。根因是测试把三者都当成满血不可用，非网络延迟。现对饮料核对完整背包、使用中的物品 ID、类型和剩余时长，再发新序号取消。三类都保留原有整包相等、重复发包、丢弃及落地断言。新增 `full_health_medicine_use_and_cancel_preserves_inventory` 穷举三种药品。修复后单线程回环依次通过急救包、绷带、急救包、饮料。另在三份归档副本中仅将两次生存开局的随机种子输入固定为首次失败日志的 9419930545306035565 和 16033557193331286846。原版和 ea20f015 分别在 26.79 秒、26.84 秒复现相同的饮料状态与断言失败，修复版 26.86 秒通过，日志确认第二局为饮料。
2. `game::tests::carbine_hits_immediately_before_the_player_moves_backward` 在普通地图取进程共享随机数，其他测试消耗随机数会改变裸枪落点。原版两端全套本次通过。在两版归档分别提取原测试到伤害计算处，单线程逐次设 quad_rand 种子 7，射击前额外消耗 0 至 255 个随机数。两版均有 25 次伤害为 0，第 0 次伤害 897，额外取 1 次即为 0。再以 `spread_scope(0, 0, 1, false)` 隔离该次射击，均为 256 次命中，伤害均为 887。两版 512 条伤害与落点记录逐条相同。现仅在命中顺序测试使用线程局部散布，不修改全局种子、目标、伤害范围或后坐断言。新增 `shot_spread_is_independent_of_other_draws` 验证插入其他射击后原序列不变。

### 其余失败的对照方法

上表十项均核对失败位置与断言。另在原版和 ea20f015 的归档副本中仅增加观测输出，单线程复现地图可达性、终局物资、更换护甲、单机回放和静止目标五项，记录表中实际值。两版五项的观测输出一致，未发现新的失败点。未修改这些玩法或断言。

原版另有三项双端失败在开发版通过。除上文的动态燃烧与浅水步行两项外，`server_authoritative_weapon_catalog_switch_and_ammo` 在原版检查旧的后坐乘数为 1，实际 0.7216。开发版把配件效果合入拟合参数，旧乘数回到 1，原断言未改。原版服务端还出现 `hard_bot_dominates_loot_and_loadout_deathmatch`，LootDM 战绩 [17, 12, 2, 17] 并列，未满足严格领先。原版客户端与本次开发版两端均通过，单列为原版波动，未另开竞技 Bot 对局验证概率或归因。

### 第五节复验

1. 位图与协议往返在两端通过。16 款、65,536 个输入掩码，含满六槽与第 16 位。协议仍为 24。
2. 兼容、CRC32、序列化与作用域测试在两端通过。另对 ea20f015 的归档逐个改动 16 × 26 个字段，每次只改一项，零值改 0.125，非零值改 0。416 次 CRC32 均变化，JSON 解析后的配件与 CRC32 均精确相等，逐项复原后回到初始 CRC32。
3. 26 键实战、卸下复原测试在两端通过，涵盖上文列出的射击、换弹、移动、举镜、视野与声光等行为。
4. 客户端 63,875 组枪口几何回归通过，全部误差小于 0.001px。
5. 客户端 gear_art、weapon_art 图标和装枪回归共 11 项通过。服务端不编译这些客户端美术测试。

### 六条命令复验

原版客户端 398 通过、13 失败、24 忽略，556.78 秒。原版服务端 283 通过、13 失败、23 忽略，71.18 秒。两者均为 0 过滤，退出码 101。下表为本次修复后的开发版。

| 命令 | 实测结果 |
|---|---|
| `cargo check --bin lantern-below` | 通过，退出码 0，13.19 秒 |
| `cargo check --no-default-features --features server --bin lantern-server` | 通过，退出码 0，6.19 秒 |
| `cargo test --lib` | 406 通过、10 失败、24 既有忽略、0 过滤，551.40 秒，退出码 101，valley_udp_full_clock 通过 |
| `cargo test --no-default-features --features server --lib` | 292 通过、9 失败、23 既有忽略、0 过滤，79.51 秒，退出码 101 |
| `cargo build --release --bin lantern-below` | 通过，退出码 0，81 秒，29,713,424 字节 |
| `cargo build --release --no-default-features --features server --bin lantern-server` | 通过，退出码 0，28.95 秒，8,389,843 字节 |

本次客户端仍失败上表十项，服务端仍失败前九项，均与原版失败断言一致。没有新增失败。此次只改测试和验收记录，未改运行时代码。保护目录及文件与指定原版仍为零差异。保留首次完整运行记录，未增加忽略或放宽断言。未验证公网、跨机和不同 DPI 的人工操作体验，未额外运行竞技 Bot 对局。
