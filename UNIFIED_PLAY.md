# 《灯下遗迹》统一对局与早晨验收

源码 e5242fc，分支 codex/unified-play-20261216。原样保留 codex/multiplayer-parity-20261215 的 1233553449934de4e5b2a2501f39db3c56b4ec39 作对照。没有基于缺 v6 的 main 73cb90ca 开发。未部署，未改平衡、用户存档或旧断言。

## 先手动验收

Windows 在项目根目录用已配置 Rust 和链接器的 PowerShell 构建。单机只执行第一和第三行即可，断网也可开局。

~~~powershell
cargo build --release --bin lantern-below
cargo build --release --no-default-features --features server --bin lantern-server
.\target\release\lantern-below.exe
~~~

1. 单机走主菜单「进入编辑模式」，放一个玩家与对手，选卡宾枪、一级甲，开始。把鼠标停在画面右上方，跳跃，最高点开火，落地后移动连跳。观察准星中心和朝向弧，投射物自身有离地高度。按 Esc 暂停，确认位置和时间冻结，再恢复。
2. 另开终端执行 `.\target\release\lantern-server.exe --loopback --port 17986`。再启动同一客户端三次，走「在线联机」，填 127.0.0.1:17986。房主创建团队死斗，第二人和观战者用房间码加入，分两队、选装备、部署。重复第一步，观察双方与观战画面，房主 Esc 时来宾仍可移动。
3. 用当前绑定切换、射击、装填，I 开背包，改绑 K 再试。拾取配件，右键装卸后丢给来宾回收，检查弹数和配件只有一份。测试投掷与落地拾回。另开占点地图，留一队占点至结束，检查三端结算返厅。仅本机测试，结束后 Ctrl+C 停回环服务。
4. 协议仍为 v6。请两端一起更新到本分支。NetInput 用原空闲位 INPUT_POINTER 标明 throw_tx/ty 带世界指针，未置位保留方向输入回退。包长未变，旧服务端不能提供新瞄准语义，未实测混版。

## 生产路径及保留边界

- 原单机从 src/client_app.rs 的 MenuCommand::OpenEditor、editor::Action::Start 经 PlaySession::launch、Game::with_tuning 创建 Map::Skirmish 对局，玩家由 Game 更新。原独服 src/bin/lantern_server.rs 直接 Battle::new_with_rules、battle.update_step(None, …)，真人沿战斗单位的控制与开火分支运行。客户端 src/online.rs 另做输入、相机和绘制。
- 现在编辑器开始和独服建局都用 src/game.rs 的 Game::with_tuning 和 Battle::from_setup。前者由 PlaySession 持有本机权威 Game，同帧直接交 Controls，离线无套接字、后台进程或网络等待。后者房间持有权威 Game，开启 enable_server_authoritative，接收经过席位验证的意图。两端实际调用 Game::advance_frame → Game::update_step → src/editor/combat.rs 的 Battle::update_step。单机其他地图、编辑、AI、存档和暂停继续走原有入口。
- 本地 Game::update_player 和远程 src/editor/combat/human.rs 的 HumanSeat::step 都进 Game::step_human。席位适配器把武器、背包及人物状态交给共享更新再写回。移动、跳跃、瞄准、切换、装填、弹药和开火复用玩家逻辑，真人不再走机器人的特殊开火分支。共用发射计算及弹道碰撞代码，伤害、死亡复活、拾取、占点与胜负由原 Battle 战场规则处理。单机主角与远程席位仍有不同的容器、碰撞目标集合、投射物及事件写回顺序。AI 决策、联网操作授权、序号去重和可见性过滤仍各司其职。
- 同一程序的两种玩法共用 client_app.rs 的 combat_input、frame_view、follow_player、shot_shake 和 src/view.rs 的 draw_match，复用玩家视图、动作、HUD、物品界面及渲染。联机仍在 online.rs 处理大厅、按键屏蔽、可靠操作队列、预测与确认、快照插值校正、观战与声音反馈，独服不引入图形依赖。没有把单机暂停同步给房间。未证明所有模式、声音、伤害事件次序或不同网络时序逐帧相等。

## 跳跃复现和测量

原屏幕十字中心跟着逻辑鼠标。偏移出在朝向弧与实际方向。原联机从地面参考点取方向，绘制用已抬高的握持点，跳起后指向了鼠标上方。现在用当前视图逆变换求世界指针，预测和权威按人物实际高度、握持原点计算方向，再用于发射。相机平移作用于整个画面，快照纠正会改变人物位置，均需重新相对指针求方向。保留弹体高度，未添加 HUD 抵消量。

隔离图形客户端固定逻辑鼠标 (384,105)，记录绘制函数中方向乘鼠标距离减握持点到鼠标向量，负 Y 表示向上。下表为首跳有效空中采样的最大绝对 Y 误差，单位为逻辑像素。数据来自渲染参数，PNG 供肉眼复核。文件名是请求帧，实际取样时刻查 log 的 capture。

|场景|旧版|新版|有效样本数 旧/新|
|---|---:|---:|---:|
|离线|0.000031|0.000031|42/42|
|房主|15.486|0.000021|10/29|
|延迟来宾|15.195|0.000021|5/40|

旧房主第二跳最大 15.493，新版 0.000001。第二跳与装填重合，有效弧线样本有限。首跳新版房主 t70 高度 22.061，相机 (19,202)，方向 (0.9999753,0.0070204)。旧房主 host-64.png 实采 t80，高度 16.728，Y 偏差 −15.486。图形局角色出生位置和帧率不同，菜单初入尚未对准时也会有偏差，CSV 全量保留。严格同条件数据另见下节。

## 原单机与两条新路径的对照

src/play_trace.rs 使用 24×24 地图、种子 1234567、一级甲、卡宾枪、每帧 1/60 秒和相同逐帧随机种子。t15、60 跳，t35 发射，t62–94 横移，t105 装填，第二跳改变相机偏移、旋转和缩放至 1.25。原提交单独编译取样。两次新单机输出的位置、高度、方向、弹量、装填与首弹状态均逐行吻合原版 210/210。远程在进程内用生产权威模式逐帧断言高度、弹量、装填相等，位置差 <0.001，方向差 <0.0001，另查起落事件。UDP 图形局独立验证传输。

- t35 原高度 22.283329、方向 (0.99990356,0.01388755)，t45 降至 17.824993，t59 为零，t60 再起至 2.0333335。t130 装填 0.34722185，末帧 30 发。旧地面方向在对照帧投影误差超过 20。
- t35 三路首段从 (299.91632,300.17908) 到 (372.10196,308.86115)。高墙加 AI 场景 t37 原单机与新本机终点 (479.17346,321.73904)，远程 (479.17343,321.73907)。远程轨迹扣除正常视觉高度后比较，浮点末位有差。墙测自动断言 X 区间，精确坐标来自日志。
- 双 Human 空地图故意保留差异。单机不生成第二名真人，t38 到 (660.02686,343.491)，远端命中第二人截于 (582.6793,334.18814)。该场景只能比较命中前轨迹。不能据此宣称所有碰撞终点一致。

## 图形回环及附件

证据包 unified-play-20261216.zip 解压后打开 index.html。隔离源码中替换输入读取、记录渲染参数并截帧，走真实菜单分派，脚本准备地图、房间和部署。未向桌面发送键鼠。测试预设用临时路径，来宾通过绑定接口设 K。生产提交不含驱动。房主与观战直连 17986，来宾经 17987 转发，每程通常 42 ms，周期性 82 ms，制造乱序、下行丢包及操作首包丢失。

|目录|验收记录|
|---|---|
|oldmenu / newmenu|R2VW / QJBL。单机先于服务器启动。新版房主 9 发后 21→30，I、来宾 K、背包关闭与暂停设置见日志及截图。|
|kit|4RBQ。仅此局用夹具服务端生成两件测试配件。装卸、重装、丢弃、来宾拾取，审计 124 个共同 tick 和 81 张图，检查物品守恒、修饰值和私有信息。来宾 5 个操作首包丢失、8 次重传，切换序号 242、249 后续恢复。|
|throw|GRYW。双方投掷，来宾 t344、房主 t394 拾回，t720 三端均无在途或地面残留。|
|cp|AAYP。自定义占点 150 比 0，房主、来宾、观战返厅。|
|pause|Z92Z。单机 t55–105 时间 3.6333306，X 621.1672，t106 时间恢复至 3.6499972。房主暂停期间服务 tick 182→334，房主 X 272 不变，来宾 X 464→567.83386。|

复查原基准可将 git archive 1233553 解到独立目录，把附件 baseline/play_trace.rs 放进 src，在 src/game.rs 末尾加下列两行，再执行 cargo test --lib play_trace -- --nocapture --test-threads=1。附件 scripts 保留采样脚本，路径相对于当时的隔离工作目录，需分别准备原版和新版源码、target/u 下的驱动及标准服务端副本 standard.exe。脚本会临时改源码，只在隔离副本运行。results.txt、graphics.txt 汇总原始日志。

~~~rust
#[cfg(test)]
#[path="play_trace.rs"] mod play_trace;
~~~

## 构建及测试结果

已先重建 release 无图形服务端，以下五条全部成功。英雄 2 项，权威 18 项，UDP 4 项通过、1 项公网忽略。

~~~powershell
cargo check --bin lantern-below
cargo check --no-default-features --features server --bin lantern-server
cargo test --lib hero::tests
cargo test --lib server_authoritative
cargo test --test online_loopback
~~~

cargo test --lib unified_play -- --nocapture --test-threads=1 通过 4 项。常规 release 客户端构建成功。完整 cargo test --lib 原版 181 通过，新版 185 通过，均 23 忽略、1 失败。唯一失败 bots::harness::tests::sniper_json_matches_armor_tier_one_shot_breakpoints 要求 tuning.shotgun[Field::MuzzleSpread] <= 14.1。详见 baseline/base.log 和 checks/all.log。保留链接器及未使用代码警告。图形环境默认音频端点获取失败，不能验收真实听感。未验证物理鼠标及显示器、公网、家庭或生产环境。
