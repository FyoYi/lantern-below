# 基地复核与比赛护甲条 · 2026-12-17

本轮以 `5c0c0ec2121e4754c36034b4c980f288ae0e0be4` 为修前版本。[五区导览示意](guide.svg) · [操作与材质](POLISH.md) · [命令和测量原始记录](followup-tests.txt)

## 全部模式是否已经统一

正式可玩的对局共用 `Game → Battle → Board`。本地真人、服务器真人都调用 `Game::step_human`。**输入调度、弹道和投掷物的推进位置、联网预测、训练规则、观战及旧测试场景仍有区别**。不能据此承诺所有路径逐帧完全一致。

以下路径相对仓库根目录，按函数或枚举分支检索。架构核对采用源码走查，含 AI 的分支只读代码。

|入口或规则|实际调用链|差异与边界|
|---|---|---|
|客户端、单机编辑器、预设| `src/main.rs::main` → `src/client_app.rs::run_client`。主菜单 `OpenEditor` 进入编辑器，`editor::Action::Start(setup)` 或 `MenuCommand::PlayPreset` → `enter_playing` → `PlaySession::launch` → `src/game.rs::Game::with_tuning(Map::Skirmish(setup))` → `construct` → `src/editor/combat.rs::Battle::from_setup → new_with_rules` |编辑器和保存的预设负责组装 Setup。地形和障碍使用 `src/editor/board.rs::Board`。重开经 `src/game/exercise.rs::Game::restart_map` 回到对应构造路径。|
|本地真人| `client_app.rs::combat_input` → `Game::advance_frame → Controls::frame_steps → update_step`，`update_player → step_human` 和 `Battle::update_step`，最后 `view::draw_match` |本机权威。玩家武器、碰撞与反馈可沿 Game 的 `targets_filtered / apply_target_damage` 处理，席位、战局、物品、规则还需 Battle 同步。|
|团队死斗、据点和历史规则| `src/editor/combat.rs::PlayMode`、`MatchMode`、`Battle::new_with_rules / update_step` |TeamDeathmatch 与 ControlPoint 共用 LoadoutDeathmatch 基础机制，各有准备、出生、补给或据点计分分支。Legacy 下 Elimination、LootDeathmatch、LoadoutDeathmatch 使用同一个 Battle。规则名的 Legacy 与旧 Combat 场景是两回事。|
|训练|主菜单 `StartTraining` 或编辑器 `Action::Training` → `PlaySession::launch` → `Game::with_tuning(Map::Training)` → `construct(Map::Skirmish(facility::setup()))` → 安装 `battle.facility` → `teleport(0)` |基地使用 Legacy 装备死斗的基础设置。运行时 `game.training` 为空。脚本人偶、跨区、展架、无限补给、撤退、亮区与经典靶只在训练启用。旧靶复用了对象和绘制函数。|
|LAN 建房、搜索和直连| `MenuCommand::OpenLan` → `src/online.rs::OnlineController` 和 `src/net/lan.rs::Lan::{host,join,direct}`。房主线程 `authority::serve(socket, Some(local))`，客户端走 NetClient |发现和建房在本地，房主也经客户端通道操作。与独服共享权威循环。|
|线上、独服| `MenuCommand::OpenOnline` → `OnlineController::update_and_draw`。另一端 `src/bin/lantern_server.rs::main` → `src/authority.rs::dedicated → serve(socket, None)`。两种服务器均由 `Room::start_match` 生成 Skirmish，调用 `enable_server_authoritative`，以 `world.advance_frame(TICK_DT, …)` 推进 |房间规则在 TeamDeathmatch 与 ControlPoint 中选择。服务器收集各席输入，`Battle::update_step → src/editor/combat/human.rs::HumanSeat::step → Game::step_human`，同文件的 `advance_human_rounds / advance_human_throws` 推进真人弹道与投掷。服务器裁定命中、装备和生死，无图形渲染。|
|联机显示和校正| `src/online.rs::OnlineMatchState::from_init / apply_snapshot` 构造并刷新显示用 Game、Battle。`OnlineController::update_and_draw_match` → `Fighter::apply_net_visual` → `view::draw_match` |本地移动由 `src/online/motion.rs::Prediction::advance / reconcile` 预测、按确认序号校正。枪口和后坐力可先行表现，远端插值。血甲按权威快照更新。|
|观战、淘汰和复活| `PlaySession::launch` 根据真人席设置自由镜头。`Game::has_live_player / camera_subject / refresh_fog`、`Battle::observed / next_observer`、`src/view.rs::draw_world / draw_ui` |同一局更换观察对象或相机。跟随角色按原视野路径绘制，自由镜头沿用既有权限。等待部署时走 `human_respawn_remaining / draw_respawn_overlay`。联机只能显示收到的席位。|
|F2 和历史场景| `client_app.rs::run_client` 两个 `KeyCode::F2` 分支。编辑器、联机大厅打开设置。游戏内切换仅接受实际地图为 Combat 或 Training |正式基地已转为 Skirmish，普通比赛同样不满足条件。旧 `Map::Combat` 仍保留敌群、场景视野、胜负和独立障碍逻辑。旧 `TrainingRange` 保留独立靶场对象。直接 `Game::for_map`、`Game::new` 受 cfg(test) 限制，未发现正常菜单可进入原始场景。|
|菜单演示、调参、测试| `src/menu/backdrop.rs::spawn_demo_game` 建 Skirmish，`MenuBackdrop::update / draw` 用 `Game::update / view::draw_world`。设置、配置商店、武器调参是界面。 `src/play_trace.rs`、`src/editor/endurance.rs` 为测试模块 |演示另建世界，未执行演示或任何含 Bot 对局。Cargo 的 release-sign 为签名工具，不是游戏入口。|

## 本轮体验与证据

![常态小地图和四甲靶](range.png)

- 小地图移到左上角，提示放在地图底部，远射和清房信息从地图右缘再留 9 px。常态不画训练计分框。[远射提示](longshot.png) · [M 全图与传送](map.png) · [军械库选项](terminal.png)
- 军械库内部由 18 × 13 格增至 21 × 13 格，向东加 96 px。落位 (10,6)，东门 (22,6–7)，玻璃 (22,3–4)。枪架间隔 48 → 64 px，35 个展位逐个测过通行及间距。[枪架](racks.png) · [观察窗与东门](window.png)
- 未领取也会消失的原因在 `Battle::update_step`。原来 `drill_tick` 先检查架位，当帧后续按普通物品的 10 秒寿命清除，下一帧才补齐。修前以 60 Hz 空输入运行，在 600、1200、1800 帧剩 0 件，下一帧恢复 35 件，首 ID 从 1 变为 36、71、106。[空架](before-expired.png) · [下一帧](before-full.png)
- 现在架位用永久寿命，排除死亡物品与飞行落物，避开普通 64 件上限、合堆与倒计时条。跨区只清在途投掷等临时物。F 与 I 仍取实际掉落，残余退回由架位补货处理。连续 1805 步逐帧核对全部 ID，中间离开再返回。另测过期引用、100 轮领取和退回、80 件普通掉落挤压与超时回收。[等待 30 秒后](after-wait.png)
- 经典靶在靶场东北，沿横轨继续向北。复用 `src/training.rs::classic_targets / TrainingTarget::hit / advance` 和 `src/view.rs::practice_target`，四排 48、100、156、248 px，每排 3 固定、2 移动，保留靶纸、同心圆、摆动、倒靶、复位、飘字、命中声事件和调参。独立于西侧长道、四甲与横轨。扩建挤占旧回归的西侧射击起点，首测霜降 0 命中，改在南侧通道同距离射击并检查起点碰撞，复测霜降实扣 100、四弹丸步枪 92。[靶列](classic.png) · [真实开火](classic-hit.png) · [横轨](rail.png)
- `view.rs::hud / draw_rival` 共用 `armor_strip`。耐久占比取 `ArmorState::durability_ratio`，残余至少 1 像素，无甲、卸甲、破甲不画。角色血甲条随跳跃一起抬升。服务器 `fighter_visible_to_team / build_snapshot_for_human / snapshot_fighter` 管理可见性和已有的 armor_lv、armor_hp。客户端丢弃本次快照缺失的敌人，`snapshot_armor` 同时供本地 HUD 和可见席位使用。绘制附在已有血条路径，无额外目标扫描或网络字段。协议仍为 `src/net/protocol.rs::PROTOCOL_VERSION = 12`，`src/profile.rs::CURRENT_SCHEMA = 2`。

![非训练对局，二级甲半耐久与三级甲四分之三耐久](armor.png)

[墙后不可见](armor-hidden.png) · [本地卸甲与对方破甲](armor-broken.png) · [淘汰后跟随](armor-watch.png) · [待复活界面](armor-respawn.png)

以上 PNG 为正式 `view::draw_match` 离屏渲染。修前两张来自旧版本的空输入循环，其余见 [入口](preview.rs)。比赛对照图使用无 Facility 的两真人席 Skirmish，手设耐久、死亡和墙体以固定镜头条件。它们没有经过公网传输。SVG 为数据示意。

## 本轮验证

指定 13 组全部通过，其中客户端与纯服务端各完成 check 和 Release 构建。测试项次允许跨命令重复。以下列出实际筛选范围，训练筛选跳过 bots::，未启动任何含 Bot 的对局。

|命令|通过|过滤|秒（含编译和等待）|
|---|---:|---:|---:|
|`cargo check --bin lantern-below`|成功|—|16.44|
|`cargo check --no-default-features --features server --bin lantern-server`|成功|—|2.07|
|`cargo build --release --bin lantern-below`|成功|—|32.07|
|`cargo build --release --no-default-features --features server --bin lantern-server`|成功|—|20.15|
|`cargo test --lib training -- --skip bots::`|36|307|67.39|
|`cargo test --lib profile::`|8|335|33.97|
|`cargo test --lib transfer::`|6|337|49.55|
|`cargo test --lib hub::`|6|337|26.19|
|`cargo test --lib pixel_text::`|1|342|28.11|
|`cargo test --lib gun_lab`|9|334|24.35|
|`cargo test --no-default-features --features server --lib gun_lab`|5|257|43.45|
|`cargo test --lib selector_icons`|2|341|22.59|
|`cargo test --lib hero::tests`|2|341|23.7|
|`cargo test --release --lib training_facility -- --skip bots:: --nocapture`|19|324|51.06|
|`cargo test --lib -- editor::fog:: sound_print:: net::protocol::parity_tests:: --skip bots::`|10|333|19.4|

前 13 组的 9 条测试命令共通过 75 项次。追加 Release 基地 19 项、雾效声路协议 10 项、已编译测试程序定向 6 项。定向检查涵盖三级换甲、卸甲、吸收至破甲、死亡与模拟复活后的快照读取。gun_lab_humans 使用双真人席，gun_lab_loopback 为本机回环。

地图导出 44 × 44，330 格为边界或障碍，1606 格地板全连通。Release 四台脚本靶机、实弹、迷雾，步长 1/60 秒，600 帧模拟与视野更新 P50 / P95 / 最大为 842 / 864 / 1028 微秒。未计入显卡、音频、窗口调度和网络开销。

未测可见窗口下亲自操作、耳机试听、高 DPI 实机、多机 LAN、公网独服、含 Bot 的模式及长时间 GPU 压测。联机和复活验证限于回环、双真人席模拟、协议、快照与指定状态离屏画面。没有合并、发布或部署。
