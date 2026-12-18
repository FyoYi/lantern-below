> 当前联机协议为 v18。请先看[草丛隐蔽规则与实测](docs/grass18/README.md)。下文记录 v17 的历史版本。

# 雾汀河谷与双大厅 · v17

基线为 `a3b94d7d70aa8ec599fb4e6aa01fddfa1b329691`。本轮与 v16 的差异见下表。旧版画面和历史压测保留在下方，当前客户端、LAN 房主与独服统一使用 v17。

## 门窗与圈况

|场景|正式绘制帧（1440 × 810）|操作与判定|
|---|---|---|
|进屋|[v16 初始](docs/valley-polish/after/house.png) · [本局初始](docs/valley17/closed.png) · [打开](docs/valley17/house.png)|新局、再战和读取旧预设都会关门。靠近按 F 开关，活人压住门框时拒绝关门。距门心 26 像素内优先操作门，稍远时可先拾取更近的物资。关门挡移动、射击和视线，直达声音增加 80 像素等效距离。|
|普通窗|[完整](docs/valley17/closed.png) · [碎裂](docs/valley17/break.png) · [低窗台](docs/valley17/sill.png)|完整时能看穿，无法跳过。平射打碎后仍被窗台挡住，高弹道能继续命中。每块玻璃只响一次，碎片散落 0.32 秒。向窗外或窗内移动并跳跃，落地时越过窗台中线且对侧净空才会补足剩余距离。走路、实墙和训练基地观察窗仍挡人。|
|缩圈|[v16](docs/valley-polish/after/storm.png) · [等待](docs/valley17/wait.png) · [收缩](docs/valley17/shrink.png) · [圈外](docs/valley17/storm.png) · [战术地图](docs/valley17/map.png)|青色暂停符表示等待，金色向内箭头表示收缩。亮弧表示本阶段已过比例。圈外红底白箭头指向安全区中心，按住 CapsLock 查看人数、阶段、时间及回圈信息。|

小地图图层宽 62，含边框宽 64，提示直径 6.4，逻辑比例 10%。三倍绘制时，地图含边框 192 像素，图标设计直径 19.2 像素。在三张状态帧上检查图标中心水平扫描线，覆盖 x=89 至 108 共 20 个像素，含边框地图横跨 x=3 至 194 共 192 个像素，比例为 10.42%。截图来自 release 示例 `examples/valley_review.rs` 的正式 `draw_match` 路径，固定种子 137，镜头关闭迷雾。示例以指定门窗状态和时间复现画面，命中与移动由独立测试验证。

## 涉水声音对照

[原声 WAV](docs/valley17/before.wav) · [柔化后 WAV](docs/valley17/after.wav)。各 5 秒，44.1 kHz、16 位单声道。未播放音频。两段均由 60 Hz 跑步动画生成 19 个落脚点，首步 0.2 秒，间隔 8820 个样本（200 毫秒），使用相同的居中声像、零距离、总增益 1 和空间声系数 0.65。将左右等值声道取平均后混合，保留实际电平差，末尾留静音。

|指标|原声|柔化后|
|---|---:|---:|
|峰值 dBFS|−9.82|−21.07|
|整段 RMS dBFS|−27.19|−35.85|
|3 kHz 及以上频谱能量占比|23.256%|0.117%|
|首步前 5 毫秒峰值（满幅为 1）|0.247|0.0073|
|单步长度|约 295 毫秒|180 毫秒|

动画落脚产生 WalkStep 或 RunStep，单机通过 client_app 和 exercise、联机通过权威声音快照进入 spatial_cue。水面使用第 8 组空间声样本。只替换这一组的水声合成，增加低通层、29 毫秒平滑起音和尾部淡出，保留低频上扬气泡。实时时钟下同源最短间隔 165 毫秒，水声组最短间隔 90 毫秒，限制密集叠音。原声波距离、传播算法、其他效果和手调配置不变。测试环境设置 `VALLEY_WAV` 为已存在目录，运行 `cargo test --lib survival_water_mix -- --nocapture` 可静默重建。频谱按整段实数 FFT 的平方模求和计算，未进行响度归一化。

## 联机与验证

标准河谷 56 栋房屋共 148 扇门、270 块玻璃。193 格旧存档有 121 扇门，没有普通玻璃。旧存档落点正好在门上时会尝试移到相邻空地。v17 快照的 `shut` 列出关门坐标，新增 `shattered` 列出按地图行序编号的碎窗及其对局时间。破窗在一局内只能从完整变为破碎，按编号去重，首次快照只恢复现场，后续超过 350 毫秒的旧事件不补播声音。客户端在移动预测与校正前更新碰撞。局域网广播携带协议号，独服目录使用 LRQ5/LRP5。发布脚本声明 v17，配置 schema 2 不变。未发布、部署或合并。

[37 项专项通过记录](docs/valley17/targeted.txt)已略去重复的地图字符行。[构建及常规 UDP 回环记录](docs/valley17/loopback.txt)包括双端 check、release 和常规地图回环 1 项通过。独立进程中两人选同区，19.969 秒后落点相距 128 像素，观战快照 891 字节。

### 复核方法与范围

在 Windows 隔离 APPDATA 和 LOCALAPPDATA，离屏渲染置于独立隐藏桌面。验证使用本机 127.0.0.1 回环，未在公网或跨机器测试，未做听感盲测。下列命令分别针对客户端和仅 server 特性的独服。

```powershell
cargo check --bin lantern-below
cargo check --no-default-features --features server --bin lantern-server
cargo build --release --bin lantern-below --example valley_review --example valley_loopback
cargo build --release --no-default-features --features server --bin lantern-server
cargo test --lib -- survival_ ruins_delta ruins_valley_saves training_vests_and_vision training_stereo_pcm online::motion:: server_rooms_ server_authoritative_udp_bulk_loot unified_play_motion_requires_matching_wire_versions sound_print:: --skip dda_cost --test-threads=1 --nocapture
cargo test --lib ruins_udp -- --test-threads=1 --nocapture
```

- 4096 个种子的候选点、128 局共 7168 栋房屋的物资。关门时落点净空，开门后检验房间内外路径。单人实走到圈心，在连续 60 Hz 模拟中完成六阶段，存活 482.01 秒。
- 270 块玻璃逐块验证两侧步速跳跃共 540 次，涵盖墙边净空、重复破窗和新局恢复。卡宾枪平射目标生命值保持 100，跳射后为 85。另测单机与权威霰弹、客户端双向预测及训练基地观察窗。
- 生存回环使用两名真人协议席、观战席和中途加入的观战席，验证装填、实弹破窗、开关门、重复交互、整局状态与再战恢复。常规地图回环覆盖 2 至 8 席，含 7 人加观战和 4 对 4。独立进程测试使用 release 独服及 `valley_loopback`，日志里的 registered 只代表已登记的包，所有回环对局均为 0 Bot。
- 扩展筛选 `unified_play_` 时意外执行了一个使用静止 Bot 替身的历史单元测试 `unified_play_stationary_target`。在第 35 步，本地和远端弹道终点一致，但不匹配历史固定坐标，断言失败。该用例在 24 格空地图上运行，未改动其断言或枪械参数。发现后排除了含 Bot 的测试，没有重跑该用例。其余专项结果与这一项分列。

## v16 历史记录

基于 `de5587dc0c85c62624f0c1086bd98af361781e28`，开发分支为 `FyoYi/valley-world-and-lobby-20261218`。本次只在独立工作区和本机回环验证。

### 如何开始

单人游戏先选河谷、自定义对战或综合训练基地，再点右下角进入。预览使用实际地形，自定义对战以灰烬窑为示例。多人模式分局域网和公网服务器，可新建局域网房间、查看列表或连接独服。Esc 逐层返回。

生存采用方案 B。前 20 秒在 5 × 4 分区中盲选，每区优先抽取一处房屋，候选不足时随机选可站立的陆地。候选点相隔至少 10 格，顺序随机。超过 20 人时补点至参战人数。红色标出两个随机外围房区，每处额外刷护甲和背包。确认前可换点，超时由服务端分配。同区落点由服务端错开，其他人的预选不会进入本席快照，观战席收到空列表。再战重新抽种子。

### 画面对照与操作

下表链接为正式绘制路径的 1440 × 810 离屏帧。基线没有单人大厅或可切换的门，对应项使用旧主菜单或同位置的门洞。复现入口为 `examples/valley_review.rs`，固定场景、动作和镜头，展示地形时关闭迷雾。联网可见性另由逻辑与 UDP 测试验证。

|场景|基线|v16|操作与检查点|
|---|---|---|---|
|墙体与壁灯|[前](docs/valley-polish/before/lamp.png)|[后](docs/valley-polish/after/lamp.png)|按上下左右邻接拼接。只有两侧均为连续实墙的水平直段允许挂灯。|
|开门|[前](docs/valley-polish/before/house.png)|[后](docs/valley-polish/after/house.png)|靠近按 F。门开可通行、射击和观察。|
|关门|[前](docs/valley-polish/before/closed.png)|[后](docs/valley-polish/after/closed.png)|关闭后阻挡移动、视线和射击。门口有人时防止夹人。|
|玻璃与跳射|[前](docs/valley-polish/before/jump.png)|[后](docs/valley-polish/after/jump.png)|可以看穿。人物不能穿过，平射受阻，高于窗台的跳射可命中。|
|涉水|[前](docs/valley-polish/before/river.png)|[后](docs/valley-polish/after/river.png)|移速降至三分之一，水面遮下身。可用手枪和冷兵器，离水恢复。|
|树冠|[前](docs/valley-polish/before/forest.png)|[后](docs/valley-polish/after/forest.png)|树干参与深度排序，按可见角色与树冠的距离平滑淡出上层枝叶。|
|缩圈|[前](docs/valley-polish/before/storm.png)|[后](docs/valley-polish/after/storm.png)|小地图下显示阶段、时间、阶段进度与本人位置。圈外有闪烁提示、方向与距离。|
|战术地图|[前](docs/valley-polish/before/map.png)|[后](docs/valley-polish/after/map.png)|默认按住 CapsLock，滚轮围绕光标缩放，左键或中键拖动，Home 复位。训练场左键保留传送，使用中键拖动。右键放置、移动或清除标点。|
|分区盲选|[前](docs/valley-polish/before/deploy.png)|[后](docs/valley-polish/after/deploy.png)|红区实际增加物资。新枪弹匣为零，相邻一格放同口径 31 至 60 发。生存基础容量为 120，拾取后按 R 装填，死亡掉枪保留实弹。|
|主菜单|[前](docs/valley-polish/before/main.png)|[后](docs/valley-polish/after/main.png)|分开单人和多人入口。|
|单人大厅|[前](docs/valley-polish/before/main.png)|[后](docs/valley-polish/after/solo.png)|选择卡片切换预览与进入按钮。|
|多人大厅|[前](docs/valley-polish/before/multi.png)|[后](docs/valley-polish/after/multi.png)|局域网与公网入口分列。|

已有明确的 M 或自定义绑定继续生效。地图标记保存在各席，显示于大地图、小地图和方向提示。队伍对局由服务端按同队关系筛选，生存单排、敌人和观战者不能取得他人队标。

### 双路径听觉

直达声沿网格 DDA 累加材质损耗。空地、矮掩体、树干、玻璃、关门、高木墙、实心石墙、合金墙的默认等效距离分别为 0、20、30、50、80、95、130、220。开发者调参和 `config/combat.json` 可调整七类非零损耗。局部最短路用于估算绕行距离和入射方向，衍射分量加权后与直达声合成，音量不超过相同距离的无遮挡声。立体声与 HUD 共用传播结果。关门仍能听见近处动静，厚墙可消耗全部声程。

### 验证记录

Windows 本地，APPDATA、LOCALAPPDATA 指向工作区 target 下的隔离目录。所有联机席位使用真人客户端协议，由测试代码发输入，无游戏 Bot 或第三方 Bot 参赛。日志中的 registered 表示可用包登记数。以下编号对应[原始输出目录](docs/valley-polish/data/)中的同名 txt，过滤器之间有交集。

|编号|范围|结果|
|---|---|---|
|01–04|客户端、仅 server 特性的独服，check 和 release build|全部成功|
|05–08|生存、训练、菜单、声音|13、37、17、4 项通过|
|09–12|schema 2 配置、配置传输、商店、像素字体|8、6、6、1 项通过|
|13–14|枪械调试客户端、独服|9、5 项通过|
|15|release 声学|386 像素路径 20 万次 DDA 平均 131 ns，Board 65027 字节。未计入绕行搜索及音频设备开销|
|16|生存详细输出|4096 个种子的候选分布与可达性，128 个种子的房屋物资，门窗、水体、拾取、装填、开火、死亡掉落和观战|
|17|局域网及独服 UDP|2 至 8 席，含 4 对 4 标点共享、移动、清除与敌方隔离|
|18–20|版本拒绝、河谷地形、服务器房间页|1、1、2 项通过|

[独立进程](docs/valley-polish/data/dedicated.txt)使用 release 独服与 `examples/valley_loopback.rs`。两席同选第 3 区，观战席为空，19.969 秒后相距 128 像素，快照 587 字节。服务端峰值工作集 17563648 字节，CPU 时间 0.547 秒。[完整对局](docs/valley-polish/data/full-clock.txt)为开发中运行的独服回环，三名参战者和一名观战者共耗时 481.61 秒，六阶段后四端胜者一致，淘汰跟随及再战成功。后续随机选点和测试路径调整以 05、16 为准。

### 部署与边界

客户端、局域网房主、独服和发布脚本必须一起升级到 v16，房间发现使用 LRQ4/LRP4。旧客户端无法混用。应先结束既有对局，备份配置，同步二进制与配置并核对 UDP 端口（默认 7777）。保留 schema 2、手调参数和原字体单档光栅逻辑。本次没有部署或发版。

未在公网、跨机器或 Linux 1 GiB 实例压测。没有真实玩家听感盲测、实体 CapsLock 键验证或逐个界面的人工点击记录。截图与自动化测试覆盖绘制、命中区、导航栈及协议行为，不能据此推断所有显卡和输入设备的表现。
