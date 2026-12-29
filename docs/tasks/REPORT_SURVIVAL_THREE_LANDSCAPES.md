# 三张生存地图实测记录

本轮从 `origin/feature/archipelago-map-20261229` 的 `5ae65ed8e8cf535c34148b091dbafd6bd5cd5237` 独立派生 `feature/survival-three-landscapes`。保留原图和配置。三张新图都使用 384 × 384 格，每格 32 世界像素。

## 怎么玩

- 在单人大厅点击生存地图卡，或由多人房主点击地图卡，在雾汀河谷、苍溟群岛、霜镜雪原之间循环。展开设置也能换图。大厅缩略图、部署页、战术图和场景使用同一张材质表。
- 河谷沿宽路走到镇外，再循单格巷道进门。主道与屋墙之间保留退距，院内设回转空间。群岛适合在近岸掩体之间潜游，或按下文搭船。雪原可以从冰湖横切，也能沿林场和湖岸绕行。
- 群岛黄色旗台标出渡口。等渡船停稳，靠近按交互键（默认 F）上船，查看航线编号、下一站和离港倒计时。再次按交互键离船，优先选择四格附近可站立的干地，离岸时入水。单次停靠 6 秒，开局按航线错开。公共船可站 4 人。航线与船只位置是公开信息，敌人身份按视野过滤。
- 红色浮标处有双人快艇。先上船者驾驶，乘客无法抢舵，驾驶离开后乘客接手。按移动方向转向并加速，松开减速，低速才能上船。快艇最高 350 像素/秒，渡船 270。快艇按不超过 6 像素的步长检查水域净空，撞岸或桥会停，可转向退出。无人 35 秒回原泊位。船没有额外护甲或无敌时间，安全区伤害照常结算，维持原有深水武器限制。
- 冰面是可步行的浅蓝冰层，白色边缘和裂纹提示边界。松开移动有短滑行，反向可以刹停。冰面使用硬质脚步，雪地用软质脚步。测试以 132 像素/秒输入 20 帧后松开一秒，冰面滑出 19.395 像素，另外两图为 0。旧地图的北部雪地不触发冰面惯性。

## 几何与复查

| 项目 | 雾汀河谷 | 苍溟群岛 | 霜镜雪原 |
|---|---:|---:|---:|
| 房屋 / 内凹门廊或退台 |56 / 37|64 / 43|60 / 58|
| 门 / 窗 |148 / 270|179 / 255|150 / 210|
| 双向翻窗通过次数 |540|510|420|
| 每图 32 种子，前四阶段空投点数 |137|137|137|
| 按格行走，最迟进入第一圈目标范围 |72.24 秒|156.36 秒|84.61 秒|
| 同一路径最慢到达最终中心 |170.91 秒|250.43 秒|135.52 秒|

三图逐格检查开门后的可达性、窗内外落脚、房屋物资落点和门窗复位。物资仅落在真实内地板，沿用原分层和物资池。初稿隔断过密令河谷物资总量低于原测试下界，保留临界面积大屋的可用面积后，原 128 种子断言通过。移开挡窗家具，修复翻过碎窗后再次滑越窗台的落地错误。屋墙、隔断和家具参与碰撞与遮挡。放置物按地图分开，群岛有船坞、货架和南港灯塔，雪原有站房、金属地板、炉具、信号塔和雪堤。

**河谷**　原图的问题集中在路端贴院与道路不连贯。检查旧数据，主路字节与屋内没有重叠，沿屋边两格内却有 289 格主路，主路及桥面八邻接分量有 50 个。新版重新连通村镇、桥头并从门口接支路，主路格数 9,406 → 9,789，两格内主路 289 → 0，分量 50 → 1，148 扇门旁都有入户径。逐对主路相邻格用真实角色按 2 像素步长走通。保留 711 格桥面和原水域。对照点为 (157,175)。

**群岛**　原中央纵桥连续 72 格。拆除大跨度直连，补近海小岛、礁石和可从多方向进入的海岸。全图木板 2,000 → 1,085 格（含水上村），水面 98,446 → 97,038 格，浅水 26,187 → 15,375 格。沿四邻接水的可走非桥岸格 3,089 → 3,492，其三格范围有树、石、倒木的格数 2,438 → 3,053。10 地标两两共 45 条八向估算路径，深水权重 3，其他通行格权重 1，单段连续水面最大 94 → 47 格，中位 37 → 31 格。此数用于地形比较，允许斜走，未乘船。外海最长轴向水面仍为 375 格。实船跑完 20 线往返，单程最慢 20.07 秒（不含停站），40 处栈台逐一校验干地、距离及无遮挡，15 艘快艇各测 8 个方向。

**雪原**　24,148 格实冰。主湖向北、东南和林场伸出冰汊，湖内布置能挡弹的冰脊和积雪石堆。复查首版后调整各聚落的建筑朝向与退距，分离林场、矿场、冰钓湾、站房街区。雪原独立调查图及网络编号，冰面排除在出生、落地、空投及决赛圈中心候选之外。

圈测试从每种子的 20 个候选点出发，按开门后的四方向最短格路走到 focus，逐步比较当时的移动圈。干地按 132、浅水 66、深水 44 像素/秒估算。共 1,920 条路径未越圈，未计交火、搜物、开门延迟和冰上加减速。第一圈等待与缩圈合计 220 秒。多种子测试交替启用单机和服务器权威，校验部署、守卫、空投和安全落点。

## 航线

15 个港区、20 条往返线，各线两端独立停靠。可以沿岸换乘，也可直达中央岛。下表坐标是角色登船的岸格。完整航迹见 `src/editor/routes.json`，另附可交互的 routes.html。

|线|港区|岸格 A|岸格 B|
|---|---|---|---|
|01|北滩 ↔ 松岬|(78, 74)|(161, 78)|
|02|松岬 ↔ 北门|(164, 91)|(182, 151)|
|03|东湾 ↔ 沉船|(229, 82)|(285, 92)|
|04|东湾 ↔ 北门|(232, 80)|(187, 151)|
|05|沉船 ↔ 东村|(275, 92)|(276, 214)|
|06|西市 ↔ 北滩|(94, 190)|(76, 77)|
|07|西市 ↔ 南灯|(95, 196)|(106, 305)|
|08|西市 ↔ 西门|(96, 203)|(152, 177)|
|09|南灯 ↔ 双礁|(106, 309)|(178, 306)|
|10|南灯 ↔ 南门|(112, 316)|(191, 193)|
|11|双礁 ↔ 南门|(175, 308)|(195, 194)|
|12|风帆 ↔ 南沙|(252, 313)|(296, 272)|
|13|南沙 ↔ 东村|(289, 277)|(278, 215)|
|14|南沙 ↔ 南门|(285, 279)|(198, 202)|
|15|东村 ↔ 风帆|(268, 210)|(254, 315)|
|16|东村 ↔ 东门|(263, 207)|(223, 174)|
|17|西门 ↔ 松岬|(151, 174)|(150, 73)|
|18|西门 ↔ 南灯|(152, 170)|(108, 296)|
|19|东门 ↔ 东湾|(220, 170)|(237, 76)|
|20|新月 ↔ 南沙|(338, 205)|(292, 265)|

## 同步、兼容与实测

协议升至 v28，独立地图令牌 4 / 5 / 6，拒绝旧版本混房。不可破坏的边界标记区分新版、旧版和雪原。旧版 384 格 Board 保留旧材质表，门窗位置与编号沿用。不把旧图令牌解析为新布局。未做跨版本存档自动迁移。服务器同步船位与座位，非公开小艇按视野过滤。冰面速度写入本席校正状态。掉线按生存模式原规则淘汰，允许以新观战席重进同一局，不能借重连复活。

LAN 与独服分别用 127.0.0.1 实际 UDP 回环。两名真人协议席、一个观战席，无竞技 Bot。常规换图测试使用正常部署。移动专项只在测试服务器线程固定部署点，其余走真实报文和权威模拟，验证渡船两人随行、快艇驾驶和同乘、断线释放、同客户端返回观战、冰面加速与减速。观察到最后一名对手断线即终局时可能残留座位，已在淘汰时立即清座。重进观战仅接受大厅确认的新观战席和正确房间。

### 命令与结果

Windows 隔离目录，测试线程栈 64 MiB，`CARGO_PROFILE_TEST_OPT_LEVEL=1`。测试组有重叠，不能累加。

|命令|退出码|结果|
|---|---:|---|
| `cargo check --bin lantern-below` |0|客户端通过|
| `cargo check --no-default-features --features server --bin lantern-server` |0|独服通过|
| `cargo build --release --bin lantern-below` |0|客户端通过|
| `cargo build --release --no-default-features --features server --bin lantern-server` |0|独服通过|
| `cargo build --features review --example archipelago_review` |0|正式渲染采集器|
| `cargo run --example landscape_cost` |0|下列耗时比较|
| A 原任务第六节及相邻回归 |0|18 通过|
| B 三图与船只 |0|23 通过|
| C 扩展回归 |101|62 通过，4 个基线失败|
| D 原提交隔离复现 |101|30 通过，5 失败，本轮修复其中的 survival_sills|

```powershell
# A
cargo test --lib -- archipelago_ multiplayer_training_camp_and_survival_squad_start ruins_geometry valley_thumbnail valley_coast_and_density parity_wood_grows_reopens_and_expires_in_waves survival_geometry supply_stages_and_contents supply_two_seats_compete valley_private_warning_and_furniture_snapshot new_weapons_10_catalog_whitelists_airdrop_and_racks weapon_art::parity_raster_vs_launch unified_play_motion_requires_matching_wire_versions --nocapture --test-threads=1
# B
cargo test --lib -- landscapes_ archipelago_ ruins_delta valley_coast_and_density survival_geometry supply_stages_and_contents supply_two_seats_compete valley_private_warning_and_furniture_snapshot new_weapons_10_catalog_whitelists_airdrop_and_racks weapon_art::parity_raster_vs_launch unified_play_motion_requires_matching_wire_versions survival_sills water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments --nocapture --test-threads=1
# C
cargo test --lib -- landscapes_ ruins_human_rounds net::directory:: water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments archipelago_ multiplayer_training_camp_and_survival_squad_start ruins_geometry valley_thumbnail valley_coast_and_density parity_wood_grows_reopens_and_expires_in_waves editor::combat::survival:: editor::combat::guards:: valley_private_warning_and_furniture_snapshot weapon_art::parity_raster_vs_launch unified_play_motion_requires_matching_wire_versions ruins_delta online::motion:: survival_lamp_and_canopy --nocapture --test-threads=1
# D 通过 git archive 5ae65ed8e8cf535c34148b091dbafd6bd5cd5237 解到 target/base2，同环境运行
cargo test --lib -- editor::combat::survival:: editor::combat::guards:: ruins_human_rounds --nocapture --test-threads=1
```

船上子弹伤害、淘汰时按乘员坐标掉落绷带、驾驶继任和空艇回泊，在单机与服务器模拟下均通过。

四个未解决的旧失败在原提交同条件复现，未删减或放宽断言。

- `v23_cover_radio_consumption_and_disengage` 受击后治疗仍在使用。
- `swim_and_dive` 从浅水起跳后直接重设到深水，上一帧的离地高度 3.9694448 未清零。另一个浅水起跳、深水收枪及恢复配件专项通过。
- `valley_medical_authority` 治疗浮点值 71.00021 与 71.0 精确比较失败。
- `ruins_human_rounds` 河谷预设出生坐标不一致，原版实测 (1872,11888)，期望 (9552,9488)。

### 开销

`examples/landscape_cost.rs` 使用开发构建，种子 137–145，分别取 9 轮中位数。初始化含建图、Game 与物资。每轮测 120 次 60 Hz 空输入更新，关闭 AI 思考与雾刷新，无图形渲染。基线使用同一测量程序去掉新雪原枚举。机器同时有编译工作，单次数据供观察量级。

|地图|原初始化 ms|新初始化 ms|原单步 μs|新单步 μs|
|---|---:|---:|---:|---:|
|雾汀河谷|59.839|61.066|613|599|
|苍溟群岛|59.500|59.519|690|689|
|霜镜雪原|—|60.710|—|670|

## 画面与边界

在独立 Windows 桌面隐藏启动，不播放音频。种子 137，关闭本地战争迷雾，静帧 1440 × 810，逻辑画布 480 × 270。双大厅采用正式菜单与本地模拟大厅数据。局内静帧定点设置观察位置，1× 同机位对照另附 0.5×、1.6× 视距，30 个地标为 0.46×。对照主图看 before-valley/village.png 与 valley/village.png，以及 before-islands/village.png 与 islands/village.png。三图 map.png 为正式战术图。群岛目录含 ferry、launch、landing 及六张大厅预览。雪原 landmark 为极光站，三图 interior 为室内。

三段 MP4 为 960 × 540、15 fps、无音轨。复用单机正式渲染和 60 Hz 运动，初始位置固定，按脚本输入交互与移动，未手动插值船位。渡船 233 帧、驾驶 105 帧、冰面 75 帧。逐帧位置记录在对应 positions.csv。未用公网、丢包环境、真人实机组队或长时间满员压力测试，未试听音效。小艇只检测岸、障碍和桥面，不做船间刚体撞击。未改动枪械、物资配置、原始地形或元数据。
