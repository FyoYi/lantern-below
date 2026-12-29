# 生存物资与空投 v25 验收记录

## 起点与隔离

仓库为 [FyoYi/lantern-below](https://github.com/FyoYi/lantern-below)。2026-12-29 在独立工作区执行以下操作，初始工作区干净。基线为 [707c88d61e8b294ff898aeceb57332ffefc72750](https://github.com/FyoYi/lantern-below/commit/707c88d61e8b294ff898aeceb57332ffefc72750)。

```text
git rev-parse HEAD                                          # 初始工作区
707c88d61e8b294ff898aeceb57332ffefc72750
git fetch https://github.com/FyoYi/lantern-below integration/gunsmith-combat-polish-20261229
git rev-parse FETCH_HEAD
707c88d61e8b294ff898aeceb57332ffefc72750
git ls-remote https://github.com/FyoYi/lantern-below refs/heads/integration/gunsmith-combat-polish-20261229
707c88d61e8b294ff898aeceb57332ffefc72750 refs/heads/integration/gunsmith-combat-polish-20261229
git switch -c feature/loot-airdrop-v25-20261229 707c88d61e8b294ff898aeceb57332ffefc72750
git rev-parse HEAD                                          # 创建后
707c88d61e8b294ff898aeceb57332ffefc72750
git reflog show feature/loot-airdrop-v25-20261229 --format="%H %gs"
707c88d61e8b294ff898aeceb57332ffefc72750 branch: Created from 707c88d61e8b294ff898aeceb57332ffefc72750
```

核对后通读[任务书](TASK_LOOT_AND_AIRDROP.md)。提交前分别执行 `git diff --exit-code 707c88d61e8b294ff898aeceb57332ffefc72750 -- <路径>`，`config/weapons`、`config/combat.json`、`config/attachments.json` 均无输出，各退出 0。没有合并、强推、开 PR 或部署。

## 按任务书第四节验收

### 1. 地面物资与弹药规则

[房屋生成](../../src/editor/combat/survival/supply.rs#L70)和[逐屋测试](../../src/editor/combat/survival.rs#L1309)检查了 128 个种子和 7,168 栋房屋。对照原每图 340 件，现共 94,831 件，平均每图 740.87 件，约 2.18 倍。先筛选可达且未阻挡的室内地板，再不放回抽格。可用面积小于 68 格为小屋，68 至 85 格为中屋，86 格起或富矿点为大屋。

|要求|实际结果|
|---|---|
|地面零三级甲，限制三级包|所有护甲均为一、二级，权重 2 比 1。三级包仅大屋或富矿点可出，概率 1/16|
|空仓枪械与相邻同口径跟枪弹|步枪及冲锋 60，狙击及手枪 30，霰弹 16，弩 10，逐枪断言通过|
|无枪弹堆与专属弹隔离|每局均有独立弹堆，普通 20 至 70，霰弹 8 至 20，弩箭 3 至 10，地面零 Magnum|
|面积梯度与密度|小屋 622 栋共 2,078 件，中屋 2,439 栋共 24,405 件，大屋 4,107 栋共 68,348 件。配件从全部 16 种中抽取|

### 2. 空投调度与落点合法性

[调度实现](../../src/editor/combat/survival/supply.rs#L264)与[多种子测试](../../src/editor/combat/survival.rs#L1192)通过。16 个种子逐阶段核对第 1 至 4 阶段各一架、第 5 至 6 阶段停飞，以及投放瞬间飞机经过落点。第三阶段以三分之一概率尝试沿航线相隔 2.5 秒双投，测试覆盖双投。若找不到合法的第二点则仅投第一箱。验证所有样本在当前和下一安全区内、避开深水、建筑与阻挡，地面路径可达。航程 22 秒，离境后航线淡出 4 秒。

### 3. 箱内物品、武器池和容器搜刮

[物资生成](../../src/editor/combat/survival/supply.rs#L158)与[开箱测试](../../src/editor/combat/survival.rs#L1192)通过。每箱满耐久三级甲、三级包、池内空仓武器、同口径弹、两个急救包和一件优先兼容的高阶配件。当前重狙配 20 发。独立注入步枪、冲锋枪、狙击枪、霰弹枪、手枪、弩分别验证 60、60、20、16、30、10 发。另给原池追加步枪抽取 128 次，确认两个成员均被抽中。

[回环测试](../../src/authority.rs#L2643)验证伞降期没有可拾取条目，落地后按独立容器键列出六条物品，逐件取走，重复 ID 被拒绝，最后一件取走后标空、烟雾在一秒内渐熄。伞降 7 秒，未搜空时烟柱持续 55 秒。F 和 Tab 复用已有背包及死亡箱交互。[双人争抢测试](../../src/editor/combat/survival.rs#L1156)让两个权威席位按 1、0、1 的顺序请求同一件甲，仅第一个席位装备成功，箱内剩五条。

### 4. 联机同步与 v25 协议往返

[版本测试](../../src/net/protocol.rs#L1413)断言 v25 并拒绝 v24。单机、LAN 房主与独服使用同一 Battle 实现。待投坐标只留在权威端。全球快照携带航线、起飞时间、已释放箱体及烟雾状态，客户端依据快照时间还原进度和高度。可搜刮列表沿用 420 像素范围裁剪及容器距离、视线和生存状态校验，远端和观战者不接收私有箱内清单。生存掉落不受普通模式的 64 件上限影响。

[UDP 回环](../../src/authority.rs#L2643)通过真实本地套接字、压缩分片、重组和解码，比对权威时间、空投状态与物品序列化内容。在最后一次客户端定向复测中，入域、伞降、落地、空箱四次原始快照分别为 1875、1905、1704、1450 字节，各一个数据报，线上大小为 896、921、792、715 字节。样本含 17、17、6、0 条附近掉落。[地图和世界呈现](../../src/view/air.rs)与[引擎和落地音效](../../src/audio.rs#L1548)均编入客户端。

以上为自动化验证。静默测试未打开游戏窗口，没有人工实机确认视听、拖拽、右键、观战切换，未测跨机弱网、满房负载及 GPU 帧率。数据报大小是回环样本，不能代表网络峰值。

## 命令和基线归因

Windows GNU 工具链。预热时本机 w64devkit 链接器找不到 libgcc_eh.a，在本工作区 target/native 下使用 INPUT(-lgcc) 链接脚本，通过 LIBRARY_PATH 与 RUSTFLAGS 的 -L native 指向该目录。测试设置 RUST_MIN_STACK=16777216。基线用 git archive 从指定提交解到本工作区 target/base 后按相同工具链执行。未修改系统或其他工作区。


首个开发提交 [569e8e2](https://github.com/FyoYi/lantern-below/commit/569e8e291b0af58f69392496967c060c7236de3c) 的唯一直接父提交为 707c88d61e8b294ff898aeceb57332ffefc72750。开发中复现新物资与落地玩家脚下的物品争抢拾取顺序，基线的 injured_human_mixed_fifo 通过。[9b78f73](https://github.com/FyoYi/lantern-below/commit/9b78f73bd97a3febc82c867eaffd159ea4625483) 让刷物避开出生格并增加逐格验证，保持原动作队列断言，复测通过。

|命令|退出码|通过|失败|忽略|结果|
|---|---:|---:|---:|---:|---|
|`cargo check --bin lantern-below`|0|—|—|—|客户端检查成功|
|`cargo check --no-default-features --features server --bin lantern-server`|0|—|—|—|独服检查成功|
|`cargo test --lib`|101|410|9|24|客户端库测试有失败|
|`cargo test --no-default-features --features server --lib`|101|296|8|23|独服库测试有失败|
|`cargo build --release --bin lantern-below`|0|—|—|—|客户端 release 成功|
|`cargo build --release --no-default-features --features server --bin lantern-server`|0|—|—|—|独服 release 成功|

最终测试与基线按相同功能选项运行。测试内另有子进程输出，以最后一行完整套件汇总为准。Cargo 在 Windows 上对运行中的测试二进制持有锁，复测使用 CARGO_PROFILE_TEST_INCREMENTAL=false 分离产物。原有忽略项保持原状。

- 客户端基线退出 101，通过 406，失败 11，忽略 24。本次失败均在基线复现。
- 独服基线退出 101，通过 292，失败 10，忽略 23。本次失败均在基线复现。

|失败测试|客户端|独服|基线对应现象|
|---|---|---|---|
|`editor::combat::guards::tests::v23_cover_radio_consumption_and_disengage`|失败|失败|守卫治疗状态未清空|
|`editor::combat::survival::tests::survival_sills`|失败|失败|窗台越障|
|`editor::combat::survival::tests::swim_and_dive`|失败|失败|潜水高度残留|
|`editor::combat::survival::tests::valley_medical_authority`|失败|失败|药品数量验收通过，后续饮料回血 71.00021 与 71.0 精确比较失败|
|`editor::combat::tests::cache_pickup_two_humans`|失败|失败|旧死亡箱换甲后，原甲放进背包，与旧断言预期不同|
|`editor::combat::tests::ruins_human_rounds`|失败|失败|非生存模式地图出生坐标|
|`editor::ruins::tests::survival_udp`|失败|—|准备期队友出生点可见性断言，发生于起飞前|
|`game::play_trace::unified_play_original_solo_trace`|失败|失败|移动轨迹坐标|
|`game::play_trace::unified_play_stationary_target`|失败|失败|击杀时限及子进程退出状态|

基线的 survival_geometry 和 survival_full_clock 在此分支通过。上述遗留失败未通过跳过测试或放宽断言处理。

长时联机生存测试 valley_udp_full_clock 在最终客户端套件中通过。开发中部分并行运行曾出现 hard_bot_dominates_loot_and_loadout_deathmatch、sight_udp_matrix、workshop_patch_roundtrip 和 workshop_store_upload_list_download_like_and_admin 偶发失败。四项在基线与开发版分别串行复验均通过，最终完整套件也通过。未确定偶发失败的具体原因。

### 执行输出摘录

以下定向运行选用客户端 review 测试二进制，对最终代码额外验证 8 项。完整库测试结果见上表。

```text
running 8 tests
test net::protocol::unified_play_motion_requires_matching_wire_versions ... ok
walk 14 ticks to IVec2(296, 331)
test editor::combat::survival::tests::supply_two_seats_compete ... ok
v25 snapshot 1875 bytes 17 drops 1 frames 896 wire bytes
v25 snapshot 1905 bytes 17 drops 1 frames 921 wire bytes
walk 14 ticks to IVec2(295, 331)
v25 snapshot 1704 bytes 6 drops 1 frames 792 wire bytes
v25 snapshot 1450 bytes 0 drops 1 frames 715 wire bytes
test authority::valley_private_warning_and_furniture_snapshot ... ok
server=false ammo after firing=Some((27, 30)) drops=744
timeout, contention, armor bypass, reentry, no regen, simultaneous draw, single whole gun drop passed
reloaded without pack Some((30, 30))
test editor::combat::survival::tests::survival_conflicts_and_finish ... ok
test action_queue::tests::injured_human_mixed_fifo ... ok
walk 14 ticks to IVec2(296, 331)
walk 14 ticks to IVec2(295, 331)
server=true ammo after firing=Some((27, 30)) drops=744
reloaded without pack Some((30, 30))
test editor::combat::survival::tests::survival_humans ... ok
test editor::combat::survival::tests::supply_stages_and_contents ... ok
tier samples [622, 2439, 4107] items [2078, 24405, 68348]
128 rounds, 7168 homes, tiered loot, nested circles and reachable focus
test editor::combat::survival::tests::survival_geometry ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 435 filtered out; finished in 20.40s

cargo check --bin lantern-below   exit 0
Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.48s
cargo check --no-default-features --features server --bin lantern-server   exit 0
Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.11s
cargo test --lib   exit 101
test result: FAILED. 410 passed; 9 failed; 24 ignored; 0 measured; 0 filtered out; finished in 572.84s
cargo test --no-default-features --features server --lib   exit 101
test result: FAILED. 296 passed; 8 failed; 23 ignored; 0 measured; 0 filtered out; finished in 427.99s
cargo build --release --bin lantern-below   exit 0
Finished `release` profile [optimized] target(s) in 2m 02s
cargo build --release --no-default-features --features server --bin lantern-server   exit 0
Finished `release` profile [optimized] target(s) in 40.49s
baseline 客户端
test result: FAILED. 406 passed; 11 failed; 24 ignored; 0 measured; 0 filtered out; finished in 578.81s
baseline 独服
test result: FAILED. 292 passed; 10 failed; 23 ignored; 0 measured; 0 filtered out; finished in 685.34s
```
