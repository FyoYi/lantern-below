# 三图生存模式开发与实测 · 2026 年 12 月 30 日

分支 [feature/survival-three-landscapes](https://github.com/FyoYi/lantern-below/tree/feature/survival-three-landscapes)，对照提交 [ce54ddb](https://github.com/FyoYi/lantern-below/commit/ce54ddb6b604855743819ac8cf2ae01f5003cb1e)。这一轮先提交并推送地图，再分别推送空降和船型，之后按实拍与回环结果逐个修正。早期报告的协议号、旧失败和尺寸是当时记录。交付时双端要求 **v39**，客户端、LAN 房主和独服都要更新。

**先看结论**　地图第六节 18/18、三图 36/36、扩展 90/90、独服 66/66、武器 35/35、空降 24/24。客户端和服务器的 check、Release 均退出 0。另有一项早于本次任务的单人跳跃轨迹仍失败，一次旧版 UDP 射击异常未能复现。西市到北滩候船较长，选点时要看首圈。详见[候船风险](#候船风险)和[验证边界](#失败处置和验证边界)。

|里程碑（UTC+8）|独立提交|
|---|---|
|12 月 29 日 23:40　三图道路、岛群与侧靠|[041c772ba51b350516930118b243ddf702870c57](https://github.com/FyoYi/lantern-below/commit/041c772ba51b350516930118b243ddf702870c57)|
|12 月 30 日 00:18　可操控空降|[6e2346d1146c5804fc576bd6743e5e405822bacb](https://github.com/FyoYi/lantern-below/commit/6e2346d1146c5804fc576bd6743e5e405822bacb)|
|12 月 30 日 00:33　邮轮和货轮重塑|[c46046b49dca0f9a87eb52702f440e70dd015c71](https://github.com/FyoYi/lantern-below/commit/c46046b49dca0f9a87eb52702f440e70dd015c71)|

## 怎样玩

1. 选择雾汀河谷、苍溟群岛或霜镜雪原的生存模式。每局运输机沿同一条种子航线带全员飞行 28 秒。默认 Caps Lock 看地图，右键标点。右键选择富集屋、港口或队友报点只设置个人导航，不直接生成角色。A、B 标记指向本局公开的高物资房屋入口，不显示实时库存。
2. 空格离机，WASD 转向，左 Shift 俯冲。离机 0.45 秒后再按空格可提前开伞，低至 126 米自动开伞。伞下仍可修正。掌握速度后接近目的地松方向。来不及越过水面或净空不足时会引导到可站立位置。飞到远海可能延长滞空，无法在船上着陆。空中收起武器、背包与地面交互。首圈在第 105 秒开始收缩，补给机仍走原时钟。
3. 群岛有一条八站环线、四条直达往返线，四艘邮轮错峰巡航，四艘货轮往返，另有十五条可驾驶快艇。看青色或金色航线、舷侧和收板倒计时。等停稳且跳板展开后直接从岸上走上船。甲板可以停步随船、绕舱交战、跳海。水中请先回岸。船底和跳板侧缘不会吸人上船。快艇在岸边按交互键，支持双人，WASD 操纵，松开减速。
4. 落地依照拾取卡上的当前绑定键搜物、换装。枪械卡显示枪名、弹量和即将换出的武器。换弹过程中可以辨别卸匣、装回和逐发装填。靠墙或货柜瞄准时，琥珀色阻挡提示只读取枪口附近的掩体，不检查敌人。枪械伤害、散布、弹量和玩家配置未改动。

## 改动依据

|现场问题|处理及测量|详细记录|
|---|---|---|
|河谷、雪原过直，海岛港村缺路|最长横直段河谷 66→27、雪原 108→29 格。群岛 33→179 个外门接入，三图合计 477/477。雪原离路距离 P95 从 38.9 增至 49.8 格，保留林缘与雪地绕行纵深。|[海岸与道路](REPORT_COAST_AND_ROADS.md)|
|海岛规整、船靠岸斜接|偏西双岬大岛与疏密不同的离岛，第一阶段水域占 60.7%。16 处固定码头按船侧法线接驳，补西市两处候船掩体。|[航班、近岸导航与西市](REPORT_HARBOR_GUIDE.md)|
|大船像平台|邮轮 447×160、货轮 424×160 世界像素。扣除实体后约 51.54 与 51.00 平方格，最小实测扫掠净空 11.48 像素。护栏可跃过，舱楼和集装箱有不可破坏的实体碰撞。|[船形与净空](REPORT_VESSELS.md)|
|点选出生缺少过程|同种子同一第 9 秒离机，俯冲 8.15 秒与远飘 38.30 秒触地，终点相隔 152.2 格。低空纠偏不再提前拉回错误岛岸。|[空降](REPORT_AIRLIFT.md) · [航标、视野和回环](REPORT_DROP_NAVIGATION.md)|
|多人协作和信息边界|恢复四人编队、队伍胜负、队员视野、旁观隔离和队友报点。修正雪原满员触地后退回旧位置。|[小队与满员测试](REPORT_SURVIVAL_SQUADS.md)|
|船上看不清交战|使用独立收包回放，实弹绕舱，核验三端血量。航行提示移到小地图右侧。|[联运、交接、整局和交火](REPORT_SURVIVAL_TRANSPORT.md)|
|换弹、换枪和命中反馈|12 款枪按实际位置拆装弹匣，S686 折管装填。拾取卡与权威使用同一选择顺序。近障反馈不消耗射击随机数。|[枪械](REPORT_ARMORY_RELOAD.md) · [拾取](REPORT_FIELD_LOOT.md) · [近障](REPORT_BORE_CLEARANCE.md)|
|旧回血失败|守卫实际受击会中断治疗，连续小额恢复保留浮点余数。|[治疗复核](REPORT_TREATMENT.md)|

## 最终几何和航班

在隔离目录用 `python tools/survey_coast.py` 重建，以 `python tools/audit_coast.py` 重测，用 Git 对象逐字节对照。三张图、`harbours.json`、`routes.json` 五份均一致，命令退出 0。最终群岛有深水 79,605 格、浅水 9,988 格，占 60.76%。前五块相连非水区分别为 15,669、8,802、6,285、6,113、3,158 格。河谷、雪原、群岛主路各 6,254、5,817、2,135 格，对照版有 5,660、8,533、0 个主路过密的 25×25 窗口，新版有 262、80、103 个。群岛增路集中在港村，陆地离路距离 P95 从 66.7 降至 38.6 格。三图都保留房前小径。账面路网密度不能代表真人对局热度。

环线只顺时针，四线货轮双向，回程反推，表中标船头方向。泊位按船侧法线接岸，码头中心离船心 6 格。收板阶段走面跟随板端，滞留深水段会落水。绿灯后再上船。护栏可跃过，近侧楼体在跟随角色受遮挡时让出视线。艇、航线和倒计时只使用公开信息或当前席可见信息。

最后复跑四轮环线和四线双向往返。船体与岸最小实测距离 11.48 世界像素，最长单段 18.02 秒，600 秒内最近船心距离 1,028.60 像素。每站核验三列双向上下船。另测收板滞留、游泳和跳海拒登。测试六人随船转弯、战利品随行、断线和旁观返场，快艇另测 120 个操舵方向。邮轮的 6 处和货轮的 7 处实体掩体共用船体局部坐标。舷侧小件、栏杆与救生艇不作额外实体。

### 从运输机到对岸的 32 次实测

每一行是同一方案各跑一次 LAN 和独服，每局两个协议玩家和一个旁观席。单位秒。离机、触地和抵达码头按 LAN 对局时钟，距开板为此刻预报剩余时间。**最后两列从两人到齐码头开始另计墙钟**，包括等船、登船、航行、绕舱、两人都走到岸上。不能直接当作开局时刻或船速。数据取自 `shiptransfer39`。

|起点|驶往|艏向与舷侧|种子|离机计划|两人均触地|接近码头|距开板|LAN 到岸|独服到岸|
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
|R1 北滩|松岬|东 · 右|1|22.13|30.27|31.63|22.87|54.64|54.62|
|R2 松岬|东湾|东 · 左|16|7.08|15.23|16.63|3.87|37.40|37.40|
|R3 东湾|浮木村|东 · 左|25|22.59|30.73|32.13|19.37|51.91|51.87|
|R4 浮木村|鹭湾|南 · 左|7|9.90|18.07|19.47|2.03|35.57|35.59|
|R5 鹭湾|南灯|南 · 左|16|24.92|33.07|34.47|18.03|53.58|53.54|
|R6 南灯|南堡|西 · 左|2|4.16|12.30|13.70|11.80|43.60|43.59|
|R7 南堡|西市|西 · 右|7|24.54|32.70|34.10|17.40|56.18|56.13|
|R8 西市|北滩|北 · 左|17|24.92|33.07|36.37|48.13|83.90|83.93|
|C1外 松岬南|北门|东 · 左|10|23.87|32.00|33.40|24.10|56.64|56.63|
|C1内 北门|松岬南|西 · 左|3|18.27|26.40|27.80|0.00|32.24|32.25|
|C2外 浮木北|东门|北 · 右|4|18.64|26.80|28.20|20.30|52.84|52.83|
|C2内 东门|浮木北|南 · 右|2|15.45|23.60|25.00|0.00|26.00|26.00|
|C3外 灯塔西|南门|西 · 左|3|4.31|12.47|13.87|0.00|23.17|23.16|
|C3内 南门|灯塔西|东 · 左|3|8.64|16.80|18.20|16.30|48.84|48.80|
|C4外 渔港北|西门|南 · 左|5|3.36|11.50|13.37|43.13|75.63|75.64|
|C4内 西门|渔港北|南 · 左|1|17.77|25.93|27.33|0.00|31.67|31.70|

西市样本在码头等了约 48 秒，含步行上下船至两人登岸合计约 84 秒，是这批最长的一站。起飞后约两分钟才到北滩，首圈已经开始收缩。等船前先按战术图核对进圈方向，也可从渔港北经 C4 转西门、使用快艇或绕行。游戏内航班只预报时间，不保证火力封锁、追圈或错过本班时仍安全。后续值得用真人路径比较这两处泊位的到达分布，再决定是否调整相位。

### 候船风险

按每站 256 个种子从运输机以 60 Hz 输入瞄准岸上落点。988 次俯冲、2,412 次常规、696 次早开，4,096 个最终误差均小于 1 像素，估时偏差最大 0.117 秒。用机上显示的 4 秒余量选班，按实测触地时刻加 1 秒模拟走到候船点。下表前三个数是此后还要等多久，单位秒。末列按班次下一站船体停稳时刻统计，不含收放板或走下船。合计 294/4,096，约 7.18%。这是开局导航对班次的模拟，与上表真实回环分开。晚于首圈开始不代表一定受伤，仍取决于具体圈位。

|出发|下一站|候船中位数|P95|最长|第 105 秒及以后靠泊|
|---|---|---:|---:|---:|---:|
|R1 北滩|松岬|22.38|41.46|43.94|0/256|
|R2 松岬|东湾|3.43|40.58|47.03|84/256|
|R3 东湾|浮木村|23.21|35.88|39.85|0/256|
|R4 浮木村|鹭湾|0.00|6.24|7.43|0/256|
|R5 鹭湾|南灯|19.82|35.43|42.80|0/256|
|R6 南灯|南堡|6.41|45.58|50.95|42/256|
|R7 南堡|西市|18.78|40.31|41.35|0/256|
|R8 西市|北滩|41.59|50.64|50.99|166/256|
|C1外 松岬南|北门|26.65|40.43|46.02|0/256|
|C1内 北门|松岬南|4.33|11.16|12.54|0/256|
|C2外 浮木北|东门|24.66|33.28|33.81|0/256|
|C2内 东门|浮木北|0.00|0.00|0.51|0/256|
|C3外 灯塔西|南门|27.89|44.90|45.77|0/256|
|C3内 南门|灯塔西|11.57|18.71|19.08|0/256|
|C4外 渔港北|西门|24.45|39.43|45.85|0/256|
|C4内 西门|渔港北|2.24|12.76|45.68|2/256|

`shore-opportunities` 同时验证 4,096 次着陆与开板余量、34,560 次跳板时间采样、两种门口、导航和选屋，7/7，63.34 秒，退出 0。补日志后武器组复跑 35/35，140.25 秒，退出 0。六项历史对照再加拥堵门口为 6/7，63.54 秒，退出 101，仍仅旧跳跃失败。

## 最终验证

Windows，隔离应用数据和临时目录，测试栈 64 MiB，测试优化级别 1。双端使用同一分支，联机为本机 UDP 回环。分组间有重叠，不能相加当作唯一用例数。正式游戏逻辑截至 `7cfeb9a`，其后只加强测试与录制。长跑在对应版本保存，未把早期长测标成每次提交都重新跑过。

|命令或过滤组|通过数|退出码|耗时秒|日志|
|---|---:|---:|---:|---|
|`cargo check --bin lantern-below`|1/1|0|322|threshold-build39-check-lantern-below|
|`cargo check --no-default-features --features server --bin lantern-server`|1/1|0|5.37|threshold-build39-check-lantern-server|
|`cargo build --release --bin lantern-below`|1/1|0|64|threshold-build39-build-lantern-below|
|`cargo build --release --no-default-features --features server --bin lantern-server`|1/1|0|44.68|threshold-build39-build-lantern-server|
|A 原图与第六节|18/18|0|7.06|threshold-final-0|
|B 三图、两类船和航线|36/36|0|247.04|threshold-final-1|
|C 扩展、服务目录、真人席、守卫|90/90|0|256.74|threshold-final-2|
|独服特性专项|66/66|0|19.10|threshold-server|
|武器、枪口、镜具、物资和装配|35/35|0|142.62|full-guns39|
|空降、组队、导航、整局和弱网 v39|24/24|0|3305.54|air39|
|三图地形和飞行规划 v38|2/2|0|6111.92|soak38|
|v39 再跑外门航线|1/1|0|3126.24|nav39|
|v39 受控输入轨迹|1/1|0|1067.58|paths39|
|满员同落点反例与版本校验|3/3|0|63.52|root39|
|满员分队压力|1/1|0|2509.66|full39|
|16 处逐站登离，两种房间|16×1/1|0|分站记时|quays39|
|六席同乘与货轮|2/2|0|124.83|quays39/riders.log|
|空降至换港、离机时刻扰动|2/2|0|2342.75|shiptransfer39|
|两型船移动掩体实弹|1/1|0|55.51|broad39|
|独立收包回放，14 局 28 个视角|3/3|0|353.51|film39|
|开伞姿态与导航回归|7/7|0|1.48|inflation39|
|重复交接一秒后仍保持唯一归属|1/1|0|201.03|new-handoff39|
|拥挤门口和交互优先级|7/7|0|66.76|door39b|
|旧首局与拥挤再战种子交叉|2/2|0|60.05|oldnew39|
|六项历史对照，ce54ddb|1/6|101|0.97|ce54-check|
|同六项历史对照，v39|5/6|101|33.42|full-legacy39|

**交付代码复跑**　上表是修正门口后的普通构建和各阶段留存。在 `5da7367` 对应代码上再次运行同样四条构建命令。客户端与服务器 check 各 8.97、5.45 秒，Release 各 68、28.79 秒，全部退出 0。以该提交的 `cargo test --features review --lib --no-run` 产物再次执行 A、B、C 原过滤器，分别 18/18、36/36、90/90，用时 7.03、247.08、256.50 秒。独服特性重新编译后 66/66，18.79 秒。四组均退出 0，无忽略。日志为 `last-build39-*`、`last-suite-0/1/2` 与 `last-server`。该提交只增加测试诊断及候船断言。最后的总报告提交不改代码。

A、B、C 按下列顺序列出。独服特性和武器专项可用相同过滤器运行本地编译的测试程序。实际长跑为避免 Windows 锁住输出文件，把 Cargo 生成的测试程序复制到隔离目录，逐组执行。日志中的耗时含编译锁等待，长跑彼此并行。

```powershell
cargo test --lib -- archipelago_ multiplayer_training_camp_and_survival_squad_start ruins_geometry valley_thumbnail valley_coast_and_density parity_wood_grows_reopens_and_expires_in_waves survival_geometry supply_stages_and_contents supply_two_seats_compete valley_private_warning_and_furniture_snapshot new_weapons_10_catalog_whitelists_airdrop_and_racks weapon_art::parity_raster_vs_launch unified_play_motion_requires_matching_wire_versions --nocapture --test-threads=1
cargo test --lib -- landscapes_ archipelago_ ruins_delta valley_coast_and_density survival_geometry supply_stages_and_contents supply_two_seats_compete valley_private_warning_and_furniture_snapshot new_weapons_10_catalog_whitelists_airdrop_and_racks weapon_art::parity_raster_vs_launch unified_play_motion_requires_matching_wire_versions survival_sills water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments --nocapture --test-threads=1
cargo test --lib -- landscapes_ ruins_human_rounds net::directory:: water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments archipelago_ multiplayer_training_camp_and_survival_squad_start ruins_geometry valley_thumbnail valley_coast_and_density parity_wood_grows_reopens_and_expires_in_waves editor::combat::survival:: editor::combat::guards:: valley_private_warning_and_furniture_snapshot weapon_art::parity_raster_vs_launch unified_play_motion_requires_matching_wire_versions ruins_delta online::motion:: survival_lamp_and_canopy --nocapture --test-threads=1
cargo test --no-default-features --features server --lib -- authority::airlift_ archipelago_ landscapes_ editor::combat::survival:: editor::combat::guards:: ruins_human_rounds valley_private_warning_and_furniture_snapshot water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments cache_pickup_two_humans --nocapture --test-threads=1
cargo test --lib -- play_trace::udp::ballistic_udp sight_ grass_loopback loot_cache_loopback survival_pickup_ server_authoritative_weapon_catalog_switch_and_ammo cache_pickup_two_humans game::tests::a_pillar shotgun_pellets_spread weapon_art:: attachment game::tests::carbine_reload game::tests::reload_training --test-threads=1 --nocapture
cargo test --lib -- --exact editor::combat::guards::tests::v23_cover_radio_consumption_and_disengage editor::combat::survival::tests::valley_medical_authority editor::combat::tests::cache_pickup_two_humans editor::ruins::tests::survival_udp game::play_trace::unified_play_original_solo_trace game::play_trace::unified_play_tracks_original_jump_and_remote_authority --test-threads=1 --nocapture
cargo test --features review --lib -- airlift_quay_pins_and_transfer_windows landscapes_every_timetable_window_matches_physical_gangways airlift_course_ airlift_public_site_cards_only_move_the_pin survival_udp --test-threads=1 --nocapture
```

### 压力样本和结论

- `LANDSCAPE_EXTRA_SEEDS=131040`，`landscapes_geometry_and_supply`。最终地形每图 131,072 局，合计 393,216 局，检查出生点、房屋物资、门窗、守卫、圈和 1 至 4 阶段共 1,703,686 次空投。抽样走通地形的时间不能保证每个出生点徒步走向任意圈心都能无伤。
- `COURSE_EXTRA_SEEDS=65528`，`airlift_course_fly_to_real_doors`。每图 65,536 条航线，合计 31,260,672 对航线与外门，31,047,974 对在航程内且准确到达。余下 212,698 对超航程，未计入成功。早期 30,528 对里有 517 对落点偏离两格以上。
- `AIRLIFT_EXTRA_SEEDS=130944`，`airlift_controlled_paths`。每图 655,360 条轨迹，合计 1,966,080，最长离机后 45.82 秒落地。即使按全程 28 秒后离机计算，这批样本在首圈开始前还剩 31.18 秒。
- `AIRLIFT_MORE_ROUNDS=39`，`airlift_squads_udp`。240 个不同种子，各图 80 局，3,840 人次。触地后继续观察 0.25 秒，位移小于 1 像素，河谷、群岛、雪原最近间距各 10.21、10.22、10.22 像素。此前雪原种子 `8729998614641159858` 有人贴树后退回旧位置，改用地面人物实际半径后同种子复测通过。
- `cargo test --features review --lib -- airlift_ --test-threads=3 --nocapture` 包括三图两房型整局，约 537 秒到第六阶段，河谷、群岛、雪原分别 5、4、4 次空投，验证胜者同步。还覆盖重复、延迟、乱序输入，晚加入、换图、旁观视野及旧版拒绝。用公开地图作背景，空中不下发隐藏敌人与地面掉落，队友标点只复制路线。
- `AIRLIFT_PORTS=0,2,4,6,8,10,12,14,16,17,18,19,20,21,22,23`，`airlift_quay_plans airlift_port_transfer`。16 处码头、32 局共 64 个落点距目标均小于 1 世界像素。另按同一列表逐一设置 `LANTERN_QUAYS`，运行 `landscapes_udp_all_quays`。用 `landscapes_udp_cargo landscapes_udp_riders` 验证同乘和双向接驳。战术图预报与真实跳板另核对 34,560 次。
- `landscapes_udp_moving_cover` 通过两名玩家与一名旁观席核对。Mk14 对舱楼和集装箱连续三枪，目标仍 100 HP，绕行后第四枪 48 HP。 `airlift_udp_house_handoff` 在交接后再发旧丢弃及拾取请求，六局均只有接收方持枪，Mini14、SLR、MP5 分别保留 20、10、30 发。

## 失败、处置和验证边界

1. 第一阶段 A 18/18、B 29/29 退出 0，C 70/72 退出 101。两处治疗失败分别涉及守卫受击中断和小数累计，均已随后修正，未改药效。基线 `ce54ddb` 隔离复跑六项还出现双人拾取、河谷 UDP 和单人轨迹失败。双人拾取及河谷 UDP 使用权威掉落、实际耐久与观战规则复核，保留逐发命中、三端同步和再战校验。
2. **仍有一个可复现的基线失败**。`game::play_trace::unified_play_original_solo_trace` 在基线和当前版本都命中 `src/play_trace.rs:91`，第 85 帧横坐标 269.50024，旧断言期望 299.10034。第 60 帧原地起跳，62 至 95 帧输入水平移动，现有地面运动限制不允许空中这样加速。另一项同跳跃与远端权威对照通过。没有改动常规跳跃规则或放宽断言。该地面跳跃轨迹与本次运输机空降分开。
3. **尚未判明的一次 UDP 开火异常**。v38 的 `clock38` 为 2/3，退出 101。种子 `4313399029088104263` 第一发 Rifle 从第 284 帧开始瞄准，窗口内没有观察到开火计数递增。原日志没有射前状态。随后固定首局种子 40 次及门口修正后 20 次随机组合全部通过。首轮复跑进入瞄准多在第 258 至 262 帧，不能据此声称修好。新增仅测试使用的 `LANTERN_LANE_AIM_TICK` 及射前、射后状态记录，保留原来的扣扳机次数、时间限制和伤害断言。设 `LANTERN_LANE_SEED=4313399029088104263`、`LANTERN_REMATCH_SEED=15163766535457102522`，按 284、282、286、280、288、再七次 284 设置上述瞄准帧。每次执行 `--exact editor::ruins::tests::survival_udp --test-threads=1 --nocapture`，12/12 退出 0。在 LAN 和独服 24 次首发中，16 次精确对齐第 284 帧，其余 8 次在相邻帧。全部从弹匣 5 发变为 4 发，射前未在换弹或拉栓。23 次在射前快照后 4 帧收到开火确认，1 次在 2 帧后收到。此为回环快照间隔，未还原当时的系统调度，原故障原因仍未知。日志 `aim284-1.log` 至 `aim284-12.log`。
4. 另一次随机再战种子 `15163766535457102522` 确有两扇门被物资抢占交互的情况。在生存模式中给关门外沿留出 4 像素的操作带，退回就能拾物。专门保留拥挤种子和原空门用例。今后若复现开火问题，先核对射手当时的枪械、换弹、拉栓、输入序列与服务端接受时刻，再决定是否改动生产逻辑。
5. 未在公网、跨设备或真人高延迟对局中验证，也未做玩家平衡统计和全库无过滤测试。未运行竞技 Bot 比赛，未修改竞技 Bot 行为、原始任务资料、河谷及群岛源图、`config/`、伤害、弹量或散布。协议 v39 以前的旧端需更新，v39 内也请使用同一提交，避免门口提示与判定不一致。

## 复看素材

聊天目录 `coast/index.html` 可离线分章播放，`INDEX.md` 列绝对路径，`proof.sha256` 记录 48 张图、26 段原片和 1 段节选。27 个影片均逐段解码到结尾，全部原图与海报均校验通过。`highlights.mp4` 是 12 段各 5 秒的原速节选，单独保留连续录像。界面为简体中文，正式游戏渲染器在隔离隐藏桌面运行，静音。画面经脚本喂入普通控制或回放真实收包生成，没有把脚本席算成外部真人。

|要复看什么|相对路径与采集条件|
|---|---|
|三图与道路|根目录 `{valley,frost,islands}-map.png`、`valley-farms.png`、`frost-logging.png`、`islands-headland.png`。左为对照提交，右为道路阶段同机位。后来的局部疏浚及西市掩体见最新逐站图。|
|航线和停靠|`ring.png`、`cargo.png` 是按航线数据输出的示意图。`west38-berths/berth-01.png` 至 `berth-16.png` 是最终几何的实景，部分界面早于最终版。|
|两类船|`ocean/liner-pair.png` 和 `ocean/cargo-pair.png` 上旧下新。另保留正常缩放、航行和遮挡切开。实景原图多为 1440×810。|
|连续登离船|`final-play/movie-ferry-cursor.mp4`、`movie-cargo-cursor.mp4`、`movie-ferry-splash.mp4`、`movie-launch.mp4`。同目录，960×540，60 Hz 模拟、15 fps。主角用移动与射击输入，其余五个同场角色按编排布置，另有跳海与双人快艇。|
|联机实弹|`duel-hud/versus-lan-0.mp4`、`duel-hud/versus-dedicated-16.mp4`。两席独立收包，经在线渲染器并排重放，左射手右目标。按朝向重建准星，离线回放延迟显示不代表当时链路。|
|空降对照|`flight-final/compare.mp4` 同秒离机，左俯冲、右远飘。提前结束的左侧保留末帧。`pilot/flight-pair.mp4` 用同一包流对照新旧伞具、姿态及速度反馈。|
|选点、进屋和转乘|`flight-final/movie-airlift-supply-{valley,islands,frost}.mp4` 和 `flight-final/movie-airlift-transfer-pier.mp4`。后者连续 86 秒。联机转乘另见 `pilot/movie-lan-transfer-0-0.mp4` 与 `pilot/movie-dedicated-transfer-16-0.mp4`。|
|装配、切换和交接|`guns/reload-pairs.png`、`guns/film/arsenal.mp4` 为四枪各 6 秒。 `exchange-new/compare.mp4`、`sightnew/compare-cargo.mp4` 是提示前后。`stable-play/exchange.mp4` 为交接双方实收状态并排，1920×540，30 fps。|

### 离线包与日志

- `coast-brief.zip` 为 35,192,283 字节，含 48 张原图、1 分钟视频及 16 站候船查询。SHA-256 为 `db04b33f16fb2152f9058c674bd263b1878fe92a49ebd159fbb1dc2183e4c919`。
- `coast-full.zip` 为 526,336,589 字节，另含完整录像。SHA-256 为 `6c4bd34dcde8818316204368058573fb42fb0410f8fc9a7390b7658c1cc60c47`。
- 两包均解压后逐文件核对，浏览器离线打开 `index.html` 验证。完整版的 11 个分组均有抽图，站名可切换实景。独立日志表 `results.csv` 保存 127 份选定记录的相对路径、退出码及散列，包含上文基线、复跑及未复现异常的失败日志。它们是不同版本和多次执行的记录，不能按行汇总成通过率。
- 与 `ce54ddb` 比较，`config/`、`docs/tasks/archipelago/`、`docs/tasks/TASK_ARCHIPELAGO_MAP.md`、`src/editor/valley384.txt` 及 `src/editor/archipelago384.txt` 共 26 个受保护对象，路径、模式和 Git 对象号逐项一致。

## 各阶段提交

前三项分别独立提交、正常推送并核对远端后才进入下一项。第一项的唯一父提交是本文开头的对照版本。以下列出本报告之前本轮所有提交，未改写历史。

|序号|主要内容|完整提交|
|---:|---|---|
|1|三图路网、岛群和 16 处侧靠码头|[`041c772ba51b350516930118b243ddf702870c57`](https://github.com/FyoYi/lantern-below/commit/041c772ba51b350516930118b243ddf702870c57)|
|2|运输机开局与可控跳伞|[`6e2346d1146c5804fc576bd6743e5e405822bacb`](https://github.com/FyoYi/lantern-below/commit/6e2346d1146c5804fc576bd6743e5e405822bacb)|
|3|邮轮和货轮重塑与泊位净空|[`c46046b49dca0f9a87eb52702f440e70dd015c71`](https://github.com/FyoYi/lantern-below/commit/c46046b49dca0f9a87eb52702f440e70dd015c71)|
|4|守卫治疗中断和小数回血|[`1f08eb6f50789478cea1ffcf1cf8109d6d7ea5a9`](https://github.com/FyoYi/lantern-below/commit/1f08eb6f50789478cea1ffcf1cf8109d6d7ea5a9)|
|5|逐弹丸和空投枪联机校验|[`a7289872fa1c45a139fdd290b0678ea8fcd12acb`](https://github.com/FyoYi/lantern-below/commit/a7289872fa1c45a139fdd290b0678ea8fcd12acb)|
|6|装配枪换匣、弹壳和折管|[`9b4039c982cf89e6007a94dcce58eefa54a72849`](https://github.com/FyoYi/lantern-below/commit/9b4039c982cf89e6007a94dcce58eefa54a72849)|
|7|离机窗口和越岸纠偏|[`44528a67a1b3d6b0133a10424acce04e888a924c`](https://github.com/FyoYi/lantern-below/commit/44528a67a1b3d6b0133a10424acce04e888a924c)|
|8|触地地图渐隐和雾层|[`4a7eab6601c28cc61a3491e15c0b7712a46a05d4`](https://github.com/FyoYi/lantern-below/commit/4a7eab6601c28cc61a3491e15c0b7712a46a05d4)|
|9|港口到站和靠岸侧别|[`f399dcae0f395d83a24e9ad02bcaaab6aae914ec`](https://github.com/FyoYi/lantern-below/commit/f399dcae0f395d83a24e9ad02bcaaab6aae914ec)|
|10|西市候船和全泊位回环|[`bffde8d5dd27db1121b77dfc82f0923a4ab9f94e`](https://github.com/FyoYi/lantern-below/commit/bffde8d5dd27db1121b77dfc82f0923a4ab9f94e)|
|11|高物资房屋入口与标记|[`fb12f08039b81ea9a5392721ef221d422e7fbcf6`](https://github.com/FyoYi/lantern-below/commit/fb12f08039b81ea9a5392721ef221d422e7fbcf6)|
|12|分队、隐蔽、观战、队伍胜负|[`a5b801a670901ce0ce6959dbae51e6d5f0fa714e`](https://github.com/FyoYi/lantern-below/commit/a5b801a670901ce0ce6959dbae51e6d5f0fa714e)|
|13|装备预览与战利品换装|[`c82c6fb050f6362a25a00f3779a151463a8cbf15`](https://github.com/FyoYi/lantern-below/commit/c82c6fb050f6362a25a00f3779a151463a8cbf15)|
|14|进屋搜物联机回环|[`d9a941f558128fc30ba878a4d0022d9acb0ca16e`](https://github.com/FyoYi/lantern-below/commit/d9a941f558128fc30ba878a4d0022d9acb0ca16e)|
|15|编号队友与个人报点|[`8e6952eb4c51d7ecc3e842fbe3685f832a041770`](https://github.com/FyoYi/lantern-below/commit/8e6952eb4c51d7ecc3e842fbe3685f832a041770)|
|16|近掩体枪口阻挡反馈|[`b2d62cb2dec6506056d558782c9828888af8e499`](https://github.com/FyoYi/lantern-below/commit/b2d62cb2dec6506056d558782c9828888af8e499)|
|17|沿岸可达导航和收板估算|[`b6da4d75753450291f0d5682e67a6df2316cac17`](https://github.com/FyoYi/lantern-below/commit/b6da4d75753450291f0d5682e67a6df2316cac17)|
|18|海雾中的己方甲板与连续空海转乘|[`3e4d21bb3f6551ff8caa717a36aedfb517846049`](https://github.com/FyoYi/lantern-below/commit/3e4d21bb3f6551ff8caa717a36aedfb517846049)|
|19|鱼市视线与候船掩体|[`dc369f0b41ff1c053b05438bb1f27a6427e742bf`](https://github.com/FyoYi/lantern-below/commit/dc369f0b41ff1c053b05438bb1f27a6427e742bf)|
|20|空中隐藏地面事件与快艇|[`27bd1606f6b9e0a08736a8c6b0366c8f09140d58`](https://github.com/FyoYi/lantern-below/commit/27bd1606f6b9e0a08736a8c6b0366c8f09140d58)|
|21|空中选港和落点时刻|[`75b6108de37fc1630616c10d7da3db04fc8a9a09`](https://github.com/FyoYi/lantern-below/commit/75b6108de37fc1630616c10d7da3db04fc8a9a09)|
|22|普通与空投枪械目录校验|[`4738006dade05359ade8668b7a980f5ac5f95962`](https://github.com/FyoYi/lantern-below/commit/4738006dade05359ade8668b7a980f5ac5f95962)|
|23|满包换枪、挂件和弹量|[`5c383fad176733273c92e9b1c2b32db10b7777a5`](https://github.com/FyoYi/lantern-below/commit/5c383fad176733273c92e9b1c2b32db10b7777a5)|
|24|联运、重复交接和全程缩圈|[`22d59bee081a53860e363bc1608a452812ff5500`](https://github.com/FyoYi/lantern-below/commit/22d59bee081a53860e363bc1608a452812ff5500)|
|25|满员落地净空与 v39|[`51b6c26ff49ecf263406de63e9d12eac16019f0e`](https://github.com/FyoYi/lantern-below/commit/51b6c26ff49ecf263406de63e9d12eac16019f0e)|
|26|多人移动掩体实弹|[`1a2184129689174484c5f66358cc71a46c92a642`](https://github.com/FyoYi/lantern-below/commit/1a2184129689174484c5f66358cc71a46c92a642)|
|27|航船信息位置与双接收端回放|[`f105527fbbdcd6eed8782526d8f87ff5e27ba1df`](https://github.com/FyoYi/lantern-below/commit/f105527fbbdcd6eed8782526d8f87ff5e27ba1df)|
|28|联运和交接两席独立录制|[`996b12e15eca1d88fc8869ba63f606bc404ae226`](https://github.com/FyoYi/lantern-below/commit/996b12e15eca1d88fc8869ba63f606bc404ae226)|
|29|伞下速度、落体姿态与开伞|[`adacb6f2dc21903712db4ae7bf7fbc68c3033547`](https://github.com/FyoYi/lantern-below/commit/adacb6f2dc21903712db4ae7bf7fbc68c3033547)|
|30|拥挤门口交互及再战反例|[`7cfeb9a33a8fadfafaa0225752fcbe01aa2d92ec`](https://github.com/FyoYi/lantern-below/commit/7cfeb9a33a8fadfafaa0225752fcbe01aa2d92ec)|
|31|交接后重复消息与末帧|[`713a3724b827c4c46b460ba60de02be3b232c7f3`](https://github.com/FyoYi/lantern-below/commit/713a3724b827c4c46b460ba60de02be3b232c7f3)|
|32|首发时刻重放和逐站候船分布|[`5da736786d39bd4f688fcd333394a3fae89b5e17`](https://github.com/FyoYi/lantern-below/commit/5da736786d39bd4f688fcd333394a3fae89b5e17)|
