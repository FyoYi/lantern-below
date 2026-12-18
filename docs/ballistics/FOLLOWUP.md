# 固定 60 Hz 权威与弹道首显复测

基线为同分支 `f72839dc4cd524ed6ed42cf56fcb0ec2f7a04ea3`。沿用 v13，未改消息、存档、地图、装备数值和训练手调配置。客户端和房主或独服均应使用同一构建。测试在隔离的 AppData 下无窗口运行，无游戏 Bot、无云端部署。

## 进程内和联网

- 本地正式比赛和训练设施由 client_app 传入渲染帧实际时长，经 Game::advance_frame → AuthorityClock → Game::update_step。LAN 和独服由 authority 的房间循环每次传入一个 SIM_STEP 到同一入口。固定 60 Hz，单机不建房、不发包、不等待确认。局内玩家和联网席位各自负责背包、席位和事件适配，共用 step_human、武器发射、RoundVolley、BoltVolley、human_hit 和护甲结算。
- 不足一步时保留按下、松开、跳跃和切换等边沿，连续轴取最新采样。一次补多步只在第一步消费边沿，后续步沿用持续状态。同一 tick 内同类边沿合并。短帧积累期间只在绘制时暂用小数步的位置、高度、朝向和准星，绘制后恢复。单机实际开火仍按下一权威步执行，高刷下最多等一个模拟步。暂停清掉余量和待处理输入，每帧计时最多 125 ms，超过 250 ms 的停滞仅接纳一步。
- 发现静止的第二真人席原先跳过待机动画，导致第 93 步第三发的轮廓交点相差约 1.975 像素，HP 为 95.57 对 95.58，一级甲耐久 9810 对 9811。现按空输入推进待机轮廓并更新上一位置，训练靶仍由设施管理。
- 固定种子 1234567，24×24 空图，两真人席。30、60、144 Hz 和循环 4/12/100/44/90/125/125 ms 四组各跑 150 tick。第 30、60、90 步单击，逐 tick 断言弹量、存活数、方向、飞行距离、高度、目标 HP 和护甲，另在终止步比较末段和权威 terminal 坐标。四组第 33、63、93 步都命中，HP 依次为 98.52、97.04、95.58，耐久 9936、9873、9811，余弹 27。独立的六种射击对照保留原 403 个位置样本。
- 正式训练设施使用 Profile::factory 和 Game::with_tuning。0.4 步的跳跃与瞄准预览不改权威状态，暂停后 60 秒长间隔只推进一步。第二次短按后接 100 ms 帧，六步只扣一发。服务端无绘制，省去预览断言。

## UDP 与显示

两真人席和一观战席。无窗口测试以按键布尔值和世界指针代替桌面硬件。共用 Trigger::sample、flags、submit_input、NetClient、FirePrediction::sample_gun、临时扣弹、confirm、sync_flights、Flights::draw_frame。服务端走真实 LAN 房主或独服房间，观战直连，两个玩家各走双向环回代理。未直接向 Flights 注入假射击。测试独立装配显示世界及武器状态，未运行菜单、纹理、完整运动相机和声音设备。伤害、发射和终止取自权威消息。

到包帧指 NetClient 本帧轮询后首次有可用轨迹，首显帧指首次产生绘制数据。两者差值不包含显示器和系统合成时间。抖动为单程 40–160 ms、每 13 包丢 1 包，允许乱序。第 30 帧按下，60 Hz。旧版基线记录三次空闲回拨造成的 7、5、6 帧额外等待。新版在首段已到时直接从该段起点开始，遇连续缺包再调节播放速度。仅在最新段仍在飞行时将剩余不足两步的位移分摊，最低每帧按 60 Hz 的 1/8 步消耗。无后续包时停在已验证端点，不外推命中或跨越遮挡。代价是抖动时会有短时减速。严重断流仍会缺段，过旧轨迹不补播。

![对手收到首包和实际绘制对照](first-draw.svg)

| 抖动轮次 | 旧到包 → 绘制 | 新到包 → 绘制 | 到包后等待（帧） | 短断显（帧） |
|---|---|---|---|---|
| 1 | 45 → 52 | 45 → 45 | 7 → 0 | 0 → 0 |
| 2 | 46 → 51 | 45 → 45 | 5 → 0 | 3 → 0 |
| 3 | 45 → 51 | 45 → 45 | 6 → 0 | 0 → 0 |

对手从按下到绘制中位数由 21 帧降到 15 帧，约 350 → 250 ms。到包后等待中位数少 100 ms。三轮可见连续帧中停顿和突跳都为 0，最大 X 步长由 27.98 降至 23.32 像素。三轮本人都在第 30 帧绘制，观战第 39、39、38 帧绘制。样本少，不能推断所有网络条件下都没有空帧。

| mode | 条件 | 本人 / 对手 / 观战首显帧 | 本人确认发射 / 终止段 | 本人显示 / 权威余弹 |
|---|---|---|---|---|
| 0 | LAN 低延迟 | 30 / 33 / 33 | 3 / 3 | 27 / 27 |
| 1 | 独服，单程 100 ms | 30 / 45 / 39 | 3 / 3 | 27 / 27 |
| 2 | 独服，抖动三轮 | 30 / 45 / 38–39 | 各 3 / 3 | 27 / 27 |
| 3 | 卡宾枪，55–84 帧断流 | 30 / 33 / 33 | 3 / 3 | 27 / 27 |
| 4 | 弩，同一断流 | 30 / 32 / 32 | 1 / 1 | 0 / 0 |
| 5 | 霰弹枪，单程 100 ms | 30 / 48 / 42 | 3 / 24 | 3 / 3 |
| 6 | 抖动，卡宾枪与弩同时发射 | 30 / 30 / 37 | 3 / 3 | 27 / 27 |
| 7 | 独服低延迟，30 Hz，第 15 帧按下 | 15 / 17 / 17 | 3 / 3 | 27 / 27 |
| 8 | 独服低延迟，120 Hz，第 60 帧按下 | 60 / 66 / 66 | 3 / 3 | 27 / 27 |

- 断流卡宾枪恢复后仍有 2 帧短断显，最终收到三发确认和一次 626 单位伤害。弩没有命中，本人、对手、直连观战分别有 53、24、54 帧可见，没有补播断流中遗漏的轨迹。霰弹 3 发共 24 个终止段，收到一次 400 单位伤害。
- 混合射击两席各自从临时 ID 1 开始，同帧各显示自己的首发。观战收到席 0 的 1、2、3 和席 1 的 1，各一次。席 1 弩余弹 0 / 0，双方待确认队列清空。确认事件按席位区分，未重复扣弹。
- 低延迟三组真实 UDP 发射 tick 均为 34、74、114，但 30 Hz 收到的伤害是 628，60 和 120 Hz 为 626。实时输入采样与发包间隔不同，不能将三局视为逐 tick 完全相同的输入回放。精确等价断言使用上方固定输入测试，未证明不同到达时序下的伤害相同。
- 双端 check、release 通过，MinGW 链接器仍有既有 .drectve 警告。客户端 62 项、纯服务端 11 项、既有无 Bot 选槽 UDP 集成 1 项通过，双端筛选有重叠。见[构建和测试摘要](fixed-checks.txt)。

## 离屏记录和复现

[旧版逐帧](idle.csv) · [旧版汇总](idle.txt) · [新版逐帧](fixed.csv) · [逐发事件、弹量和终点](fixed.txt) · [提取与复算](replay.py) · [基线仪表补丁](arrival.patch)

CSV 的 mode、run、frame 区分场景、轮次和渲染帧，三列 tick 分别为本人、对手、观战最后采纳的快照，三列 X 为最新线段头或弩箭位置，0 表示没有新段。混合射击和霰弹的 X 只取最后一个绘制对象，不能据此计算单颗的速度。result 依次列出首次到包帧、首显帧、有新段的帧数、本人发射数、本人终止段数、本人造成的伤害事件数及代理丢包数。shot 记录席位、真实编号、权威 tick 和观战收到事件的帧号，ids 列出临时编号和输入序号。指标只在单向卡宾枪样本上计算，间断为相邻有段帧相隔 2–10 帧之间的空帧总数，停顿为连续有段但 X 不变，突跳阈值为单帧向前超过 35 像素。

在仓库根目录运行以下 PowerShell。旧版复测需在独立的 f72839d 工作树应用 `git apply --unidiff-zero <补丁路径>`，只增加首包记录和三次循环，使用相同隔离设置执行 `cargo test --lib ballistic_udp -- --nocapture --test-threads=1 *> target/idle.log`。旧版沿用其原始直接预测探针，故首包到首显是此次比较的重点。网络调度和端口随机，重复实验数值会变化。

```powershell
$env:APPDATA = "$PWD\target\iso\AppData"
$env:LOCALAPPDATA = "$PWD\target\iso\LocalAppData"
New-Item -ItemType Directory -Force $env:APPDATA,$env:LOCALAPPDATA | Out-Null
cargo test --lib -- ballistic_ slow_frames_keep_elapsed training_facility training_match_armor gun_lab_humans gun_lab_loopback hero::tests online:: unified_play_original_solo_trace unified_play_tracks_original_jump server_authoritative_magazines_shells server_authoritative_throw_ server_authoritative_grenade_pin server_authoritative_repeated_input training_match_armor net::protocol::parity_tests --skip bots:: --nocapture --test-threads=1 *> target/last-client.log
cargo test --no-default-features --features server --lib -- ballistic_ gun_lab_humans server_authoritative_throw_ unified_play_tracks_original_jump server_authoritative_grenade_pin --nocapture --test-threads=1 *> target/last-server.log
cargo test --test online_loopback udp_slot_selection_survives_overtaken_input_and_is_consumed_once
python -X utf8 docs/ballistics/replay.py target/last-client.log
```

直接用 `python -X utf8 docs/ballistics/replay.py` 可复算已提交记录。提取新基线时在新版日志后追加旧版日志路径。未测公网、真实跨机、离线后重新加入新房、实体键鼠、屏幕录制和音频。
