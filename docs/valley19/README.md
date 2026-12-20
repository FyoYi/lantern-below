# 雾汀河谷 v19 开发验证

分支 `FyoYi/aim-guards-valley-life-20261220` 从 `9ed054d8037995b6125dd5fda34957220323ee58` 创建。运行代码提交为 `acc47368c1e7c36b75440e5c73459aef78efb368`，后续提交附本页和证据。客户端、LAN 广播和独服游戏协议统一为 **19**，目录使用 **LRQ7 / LRP7**。v18 必须双端一起升级。发版脚本仅修改清单中的版本号，未签发或上传任何版本。保留 schema 2，未更改 `config/`、竞技 Bot 包及注册表。

## 1　准心与判定

向右零散布射击时，旧版卡宾枪的准心比弹道低 3.125 世界像素，跳到 8.25 高度仍复现。基线 208 条射线的最坏垂距 17.625，应用修复后同样样本为 0.00001526。见[修复前失败记录](before.txt)、[同样本复测](after.txt)与第 46 帧的[旧版](before.png)和[新版](after.png)。

根因是瞄准使用取整的画面握把位置，实际子弹从有侧向偏移的枪口出发。直接平移瞄准向量会保留平行偏差。现在在真实指针距离上，根据角色高度、握把高度和当前允许的转向计算瞄准点，再从实际发射位置收敛，最后施加原散布。保留准心位置、转身速度、近距离死区、枪管碰墙及低掩体检测。例图用相同相机、武器、指针和开火帧，开阔区的碰撞格已清空，背景地貌因扩图而变化，斜黄线为安全区。

- 单机专项覆盖七种远程武器、八方向、站立、移动、ADS、移动 ADS 和跳跃移动，含霰弹逐颗检查，共 520 条发射射线。脚本按原高度逆投影计算垂距。贴柱、霰弹枪口遮挡、低掩体和窗台权威伤害另测。
- 两种 UDP 专项启动真实套接字、两个人类席位和旁观者。每种武器每种网络各选一个方向，合计覆盖八方向。逐次核对本地预测、权威轨迹、终止数、伤害事件和弹量。霜降仅通过测试线程部署后发放，正常选枪仍禁止直接选择空投武器。另有不同帧率、抖动和丢包回放。
- UDP 未穷举每一种武器、姿态和角度的笛卡尔积。单机 520 条测的是实际发射函数输出，对应的逐像素截图比对和逐条伤害检测没有全量执行。

## 2　守卫和编辑

进入单人雾汀河谷或联机生存单排，在落点准备页按 **G** 打开或退出[部署编辑](editor.png)。单人或房主可改。首次进入时准备时间延长到至少 120 秒，所有玩家确认后仍可提前开局。

| 操作 | 效果 |
| --- | --- |
| N、左键、滚轮 | 在指针处新增，点已有起点选中，点空地移动起点，滚轮调整 3 至 18 格半径 |
| 右键、Z、L | 追加航点、撤销末点、切换闭合与往返。调整中段可撤销后重画 |
| Delete、X、R、D | 删除选中、清空、重新随机、恢复本局默认 |
| F5、F9 | 写入或读取 `%APPDATA%/lantern-guards.json` |

一人一个防区，最多 16 人、每条路线最多 8 点，相邻点不超过 48 格。路线经过可达性检查，非法修改回退。服务端在部署阶段校验房主、对局号、递增版本、数量及路线，快照回送方案。两种 UDP 测了客人提交被拒和房主清空全席同步。未自动逐键驱动窗口、拖拽或执行预设磁盘读写。

默认十城设圆形防区，另尝试生成六条外围路线。卫兵按种子布点，沿缓存的四向路径活动，使用统一门交互和双路径声学。发现玩家后每人独立累积三档警告，持续可见满 2.4 秒后开火。离开视线记忆 4 秒，再每秒衰减 0.5 秒进度。受击或听到近距离枪声、爆炸等会激怒，仍受视野和防区约束。交战包含提前量、横移、距离调整和换弹找掩体。使用专用决策，未做与 Hydrogen 的胜率对战。

[巡逻](patrol.png) · [开门](threshold.png) · [警告](watch.png)。专项检查了早期不掉血、明处致死、短暂离开视野、衰减、挑衅、墙和烟雾、隐蔽、潜水、越界目标、脚步搜索、通门后关门、真实枪弹掉落和圈外死亡。卫兵不计入玩家存活数。测试用固定门位验证通行，全图逐门净空由地图测试覆盖，未实机录像逐一验证每条随机路线。

## 3　地图、物资与视野

[全图](map.png) · [落点](deploy.png) · [雪地](snow.png) · [河岸](river.png) · [海湾栈桥](bay.png)。384×384，边长为旧图 150.6%。二十个出生分区保留河岸草丛候选，随机选两处外围高资房。初始圈 272 格，按 135、74、36、12、4、0 格六阶段收缩，合计 567 秒。地图默认 1 倍，可放大到 6 倍。

56 栋房屋按五种主题轮换，含[卧房](house.png)、[档案](archive.png)、[食堂](tavern.png)、[诊所](clinic.png)、[货栈](warehouse.png)。家具使用低木掩体，地毯、纸张、花盆、晒衣、长凳及柴堆是贴地装饰。4096 个种子验证落点和高资点，128 局检查 7168 次房屋与 36352 件物资。148 道门、270 扇窗、540 次双向翻越，另测跨河通路、墙体视野和射线。

地图边长及门坐标扩至 u16，路径索引扩至 u32。内置地图短码传输，普通地图保留分段 RLE。旧 193、255 本地格图和门层保留，校验读写往返，旧网络短码不跨版本接入。Board 仍为固定大小的可复制数组，格层约 144 KiB。快照按门表和受损物件生成，导航搜索限界，视野分块剔除并按观察席分配探索图。用同一组射线对比启用和禁用分块的可见及探索掩码。

## 4　涉水与潜水

[浅滩起跳](jump.png)时人和枪一起升降。浅水移动为陆地八成，深水为三分之一，入深水清空跳高和竖直速度。深水自动切入副武器槽，允许手枪或近战，槽空则空手。上岸自由切换。按住 **C** [潜水](dive.png)，可在设置中改键。松开或离开深水上浮。潜水收枪，敌人快照省略角色，卫兵视野同样排除，自己可见半透明轮廓、气泡和氧气条。

满氧约 12 秒，换气约 5 秒回满。耗尽后每半秒扣 12 点生命并有受伤音效，伤害采用现有圈伤绕甲通路，死亡原因沿用圈伤。单机和权威测试覆盖浅深水跳跃、空手、匕首、手枪、禁火、氧耗、恢复和扣血。真实回环覆盖草丛静止两秒、动作显形、深水隐匿和上浮，未在 UDP 中逐项重复所有库存组合。

## 5　集成记录与复测方法

Windows 11 专业版，Core i5-10400 2.90 GHz（12 逻辑处理器），Intel UHD 630，物理内存约 15.75 GiB。Rust 1.100.0，x86_64-pc-windows-gnu。APPDATA、LOCALAPPDATA 和临时链接库均在本工作区 target 内，未改系统目录。本机 GNU 链接器缺少可搜索的 libgcc_eh.a，在隔离目录提供该库并用 RUSTFLAGS 指定搜索位置。

[双端构建日志](build.txt)中两端 check 和 release 编译均成功，零警告。额外 cargo check --all-targets 成功。选定 release 库测试 [41 项通过](checks.txt)，未执行无关竞技 Bot 对局。该轮防区内站立目标在第 212 tick 被击杀，警告期间未掉血。地图短码包 163 字节，40 次平均 BFS 759 微秒，视野更新由[分块前](pre-cull.txt)的 22507 微秒降至 4226 微秒。两次数据取自同一台主机，受后台负载影响。

在仓库根目录的 PowerShell 中可按下列命令复测。使用可用的 Windows GNU 工具链。部署页和战斗示例调用正式 draw_match，使用专用桌面及 1440×810 渲染目标。为展示地图，场景截图关闭玩家雾层，性能段开启。准心旧图使用同一 sight_review 示例复制到基线导出目录后独立构建。

```powershell
$env:APPDATA = "$PWD\target\isolated"
$env:LOCALAPPDATA = "$PWD\target\local"
$env:RUST_MIN_STACK = '67108864'
cargo check --bin lantern-below
cargo check --no-default-features --features server --bin lantern-server
cargo build --release --bin lantern-below --example life_review --example sight_review
cargo build --release --no-default-features --features server --bin lantern-server
cargo test --release --lib -- a_pillar_blocks shotgun_pellets_spread jumping_shots_clear survival_lamp_and_canopy editor::fog::tests survival_click_targets server_rooms_snapshot_retry server_rooms_rejects server_authoritative_map_requires unified_play_motion_requires unified_play_jump_retries unified_play_v6_pointer server_authoritative_wire guards::tests valley_legacy_coordinates survival_geometry survival_water swim_and_dive survival_sills survival_saved_threshold survival_window_authority_hit survival_same_sector_and_door survival_shotgun_pane valley_concealment survival_predicted_sill sight_projection_matrix survival_zoom_anchor survival_conflicts_and_finish survival_humans survival_full_clock ruins_delta --test-threads=1 --nocapture
cargo test --release --lib -- sight_udp_matrix ballistic_udp survival_udp grass_loopback --test-threads=1 --nocapture
python scripts/measure_valley.py server
python scripts/measure_valley.py desktop target/release/examples/life_review.exe target/life
python scripts/measure_valley.py desktop target/release/examples/sight_review.exe target/after
```

### 最终测量

- [真实回环日志](udp.txt)中 4 项均通过。LAN 与独服循环各 7 种武器的零散布射击均有权威伤害，预测最大垂距 0.00092316，权威最大垂距 0.00037384 世界像素。生存房间每种模式两轮，包含迟入观战、方案权限、门窗、拾取和视野核对。
- [客户端峰值](client.txt)为 531.89 MiB 工作集，含素材加载、渲染目标和截图回读。[180 帧](fps.txt)平均 59.73 FPS，画面见[性能场景](bench.png)。这是本机固定室内视角的离屏实测，未覆盖低配机器或所有地貌。另见[准心示例进程](sight.txt)。
- [独立服务端](server.txt)在 Windows Job Object 中设 1 GiB 进程内存上限，单房两名玩家、默认卫兵及迟入观战，工作集峰值 35.98 MiB。[每 60 tick 统计](ticks.txt)共 360 步，按批均值折算平均 464.0 微秒，批内 P95 最高 821 微秒，最慢 1101 微秒。计时只包裹权威 advance_frame，不含包序列化、套接字收发和等待。Windows 进程限额无法代表 Linux 实机、整机 1 GiB 下的操作系统开销、多人满房或长时间压力。未连接或修改线上服务器。
