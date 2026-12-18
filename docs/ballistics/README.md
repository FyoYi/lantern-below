# 真人弹道和战斗同步 · 协议 v13

> [固定步和首显复测](FOLLOWUP.md) 记录当前实现。单机正式赛与训练已改用和 LAN、独服相同的 60 Hz 权威入口，UDP 回环已覆盖真实射击预测链路。以下变帧长分步和旧探针说明保留作历史对照。

基点 `43d5f01868a3afad1e0f9bac1cada76da656ff47`。客户端、LAN 房主和独服必须同版。v12 会被协议头检查拒绝。存档、配装、手调数据、训练设施、地图和移动参数均未迁移。没有部署。

![UDP 离屏坐标对照](flight.svg)

图中橙色是将同一次观战采样降至 30 Hz 后保持两帧的对照。绿线和紫线来自实际 UDP 运行时进入绘制列表的坐标。图为离屏数据图，未启动桌面窗口。

## 为什么卡顿

在独立工作区先给基点附加 `src/play_trace.rs` 的 `ballistic_frames` 测量函数，双真人席，空白 24 × 24 地图，种子 1234567，固定 60 Hz，t35 按一下。记录 [改前](before.txt) 和 [改后](after.txt)。列依次为武器、步号、第一枚仍在飞行的弹体 X、年龄不足 45 ms 的线段终点 X、目标 HP、发射者弹数。该夹具使用测试默认值，和后面的正式配置分开统计。

- v12 每两步发一包。卡宾枪 t35 开火，t38 弹体消失、目标 HP 100 → 98.5。t36 和 t38 都包含终点 471.98877 的同一段，旧客户端每次都把年龄重置为零。霰弹 t35–37 三步产生 21 段。旧快照仅取前 24 段。
- 弩箭 t35、36、37 的 X 为 291.1663、296.83286、302.49942。旧客户端每个快照替换弹体，60 Hz 下相邻帧交替停顿和跳约 11.33 px，真实步进约 5.67 px。生存不足两步的特殊投射物可能从未进入快照。
- v13 保留 60 Hz 权威、30 Hz 快照，传输最近六步的扫过线段，含终止步、发射者、武器、发次、弹丸编号和高度。先按生成时的可见性筛选，再取最近 256 段。普通席检查队伍视线与烟雾，观战沿用原来的全图权限。不可见射击、机械动作和投雷事件保留序号并隐藏内容。听觉提示对不可见声源只发送格中心。不是对整个协议做保密审计。
- `online/flights.rs` 只消费新 tick，在已知两端之间按绘制时间采样，通常最多按 1.25 倍消化积压。一秒内多次缺包时，空闲队列会预留最多七步，在 0.8–1.2 倍之间调整播放速度。间隔超过六步丢弃积压，仅从最新两步恢复。没有新数据时不能保证继续显示，避免越过未知撞点。手雷按飞行编号、反弹次数插值，反弹和断流时直接采用权威值。落地物替换对应在途武器。
- 本人通过原本的 FirePrediction 决定是否出手，只扣一次临时弹量。显示预演复用发射和碰撞，只读取临时计算的线段，丢弃伤害结果。第一帧至少扫到枪口外 3 px，仍检查枪管内碰撞。权威段按发次、武器和弹丸编号接管方向并在终点取消预测，不把延迟的旧弹重新画一遍。输入拒绝后按原始序列重排，部署和死亡清除本人预测，新对局新建队列。预测只知道收到的目标和地形，可能提前消失或短暂偏离，绝不修改 HP、护甲、木墙或击杀。

## 同一输入的权威对照

正式单机和训练继续直接调用进程内 `Game::advance_frame`，不建房、不发包，暂停仍由客户端停止推进。LAN 和独服调用同一个 `authority::serve_loop`。真人共用 `Game::step_human`、Player 的发射函数、RoundVolley、BoltVolley、FlyingWeapon、GrenadeWorld 和 Battle 的命中结算。弹丸散布根据地图种子、席位、发次及基准或枪口阶段派生，避免弹壳粒子、并行房间消耗同一随机流。具体随机落点与 v12 有变化。不同发次不再被当作同一次齐射合并。弩箭从身体到枪口也检查遮挡，飞行终点改为最后一个畅通采样点。高墙测试首轮发现弩箭终点落入墙内，修复后重测。

单机和联网仍有不同的席位存储、反馈与事件写回、训练靶及拾回规则。单机保留原 render dt 分步和暂停，联机固定 60 Hz。下表比较相同 1/60 秒步长，未把不同输入到达时刻或所有帧率视为等价。

`ballistic_parity` 使用仓库 Profile::legacy、相同地图与指针，第二真人席移出射线。逐步检查线段数量、终点、在飞弩箭位置和总发次。两端构建分别运行同一用例。三连发在夹具内启用 Burst，霜降在夹具内直接装备。没有改配置。

|武器|发次|采样点|单机与共享联网权威最大位置差 px|
|---|---:|---:|---:|
|卡宾枪连发|6|102|0|
|卡宾枪三连发|3|51|0|
|霰弹枪|1|176|0|
|Rifle|1|7|0|
|霜降|1|7|0|
|弩|1|60|0|

`ballistic_throw_and_wall` 另对照矛尖位置和落地，核对矛、卡宾枪、霰弹、弩均未越过 x=352 的石墙，背后真人无伤。120 Hz 播放测试注入一个丢失的快照、重复包和旧包，一步短弹分别画出 0→10、10→20，两步弩箭依次出现于 30、40、50、60，随后无残留。

## UDP 实测

[逐帧 CSV](udp.csv) · [汇总与伤害事件](summary.txt) · [分析脚本](analyze.py)

两真人输入席和一观战席，测试代码只把初始房间设为空并提供关闭通道。低延迟走 LAN 房主入口，另三组走独服入口，均为本机真实环回 UDP、独立服务线程和三个 NetClient。正式规则开局，固定种子、空白地图、卡宾枪。射手和对手各经双向代理，观战直连。代理按包施加单向 100 ms，或 40–160 ms 抖动且每 13 包丢 1 包，或第 55–84 帧双向断流。30、70、110 帧按下，采样 180 帧。断流边界恰在按下重传期限附近，因此 2 或 3 次获准都可能发生。

测试直接向 Flights 提交预测，省去音频、菜单和图形上下文。记录传给绘制器的每帧新弹头 X，0 表示当帧没有新线段。确认次数取本人快照，终止数取观战收到的不同步，伤害为独服或房主确认后发出的 Damage 事件。没有客户端伤害判定。真实 UDP 只覆盖卡宾枪，其余武器在同一权威内核确定性回放。没有对全部武器逐一跑三台独立机器。

|场景|首发额外帧 本人 / 对手 / 观战|显示帧数 本人 / 对手 / 观战|对手最大步距 px|确认发次 / 终止 / 实伤事件|代理丢包数|
|---|---|---|---:|---|---:|
|LAN 低延迟|0 / 3 / 3|39 / 43 / 43|23.32|3 / 3 / 1|0|
|独服约 200 ms RTT|0 / 15 / 10|39 / 43 / 43|23.32|3 / 3 / 1|0|
|独服抖动丢包乱序|0 / 21 / 10|39 / 46 / 43|27.98|3 / 3 / 1|28|
|独服双向断流约 500 ms|0 / 4 / 4|39 / 30 / 30|23.32|2 / 2 / 1|60|

这四组中，连续非零 X 的重复位置和单帧前进超过 35 px 的次数均为 0。短空帧按相邻有线段的采样间隔 2–10 帧计算，排除两枪之间的长空白。[缓冲调整前](before-buffer.csv) 的抖动场对手有 4 帧空白，首发晚 17 帧，最大步距 34.98 px。调整后空白为 0，代价是本次首发晚 21 帧。低延迟观战 43 帧有新线段。逐两帧采样并保持同一位置的 30 Hz 对照模型得到 21 次停顿、18 次超过 35 px、最大步距 46.64 px。该模型用于隔离显示差异，不能当作旧版公网录像。四组观战收到的伤害分别为 626、626、626、640 个百分之一 HP 单位。预测弹头不代表命中，断流中有一发仅本人预演、服务器未接受。没有把该发补算为伤害。

## 复验

Windows、Rust GNU 和 MinGW。仓库根目录使用独立环境目录，测试线程数 1。空房测试在编译测试时可用，未添加正式运行开关。双端 check、Release 成功，MinGW 仍有原有的 .drectve 链接器警告。客户端 59 项、纯服务端 9 项和既有 UDP 选槽测试 1 项通过，跨命令有重复用例。另见 [命令和筛选结果](checks.txt)。没有启动包含游戏 Bot 的对局，没有运行整库或默认填充 Bot 的旧联机脚本。

```powershell
$iso = (New-Item -ItemType Directory -Force target/ballistic-iso).FullName
$env:APPDATA = $env:LOCALAPPDATA = $env:TEMP = $env:TMP = $iso
$env:RUST_TEST_THREADS = '1'
cargo check --bin lantern-below
cargo check --no-default-features --features server --bin lantern-server
cargo build --release --bin lantern-below
cargo build --release --no-default-features --features server --bin lantern-server
cargo test --lib -- ballistic_ training_facility training_match_armor gun_lab_humans gun_lab_loopback hero::tests online:: unified_play_original_solo_trace unified_play_tracks_original_jump server_authoritative_magazines_shells server_authoritative_throw_ server_authoritative_grenade_pin server_authoritative_repeated_input net::protocol::parity_tests --skip bots:: --nocapture --test-threads=1 *> target/ballistics.log
cargo test --no-default-features --features server --lib -- ballistic_ gun_lab_humans server_authoritative_throw_ unified_play_tracks_original_jump server_authoritative_grenade_pin --nocapture --test-threads=1
cargo test --test online_loopback udp_slot_selection_survives_overtaken_input_and_is_consumed_once
python -X utf8 docs/ballistics/analyze.py
```

脚本无参数时读取已提交 CSV。附加参数 `target/ballistics.log` 会从新日志重新提取表格并更新图和记录。复查基线可将 `ballistic_frames` 这一个测试函数附加到基点的 `src/play_trace.rs` 末尾，在隔离副本执行 `cargo test --lib ballistic_frames -- --nocapture`。日志中的房间号、收包帧、伤害和延迟会随调度变化。

移动、跳跃准星、重装与弹量由 210 步旧单机和真人席对照及在线预测回归覆盖。护甲含四弹丸合并伤害、装备和 HUD，训练覆盖靶列、远射、穿透与遮挡、投掷、补给、架位和计分。未做实体键鼠、可见窗口、音频设备、GPU 录屏、跨机器或公网、长断线重新入房、极限人数带宽压测。UDP 驱动使用单独的显示世界和合成按键，不能据此声称整套界面已经在所有帧率下逐像素一致。
