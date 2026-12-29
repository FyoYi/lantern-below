# 空降航标、跨水纠偏与联机验证

## 从实拍发现的问题

在已发布的 [跳伞版](REPORT_AIRLIFT.md) 上试飞，标点只告诉玩家距离和方位。相同路线何时跳、该俯冲还是尽早开伞，都需要自己猜。接着用同一批航线和住宅门前落点做自动操纵复测，发现俯冲越过水道和房顶时，系统有时会提前转向身后近岸。

## 怎么玩

1. 舱内打开战术图，右键给自己标点。青色菱形表示建议离机位置，虚线连接个人标点。右侧面板列出俯冲、常规、提早开伞的估算可飞距离。机上起始约 31、121、217 格，预计不够会显示距离不足。水上标点提醒向岸修正。标点只作导航。
2. 等待提示变为现在离机，按跳跃键离机，方向键朝标点修正。近点可一直按奔跑键俯冲，常规点可以放到自动开伞，最远的点需离机 0.45 秒后尽早再按跳跃键开伞。越接近地面越应关注航标距离，接近标点后松方向。航线末仍自动离机。
3. 建议按照当前方向、加速度、速度和下降率分段估计，给减速和按键留出余量。优先选择能到达的最快下降方式，给出可采用该方式的第一个离机位置。它没有遍历所有途中换挡组合。急转、延迟、提前松开方向键、地形与多人避让会影响落点。
4. 航标只读本机姿态、公开航线和标点。低空引导不读标点。低于 105 米时，沿实际操纵方向查看剩余距离内是否还能越过障碍；有路就让驾驶者继续控制。最后 10 米和无法越过的海面仍按干地净空及占用情况引导。全程平移，有落点指示，不会吸附船体。
5. 协议 v35 隔离新旧预测。旧版封包在反序列化游戏内容前丢弃，v23–34 的已知错误信封可收到版本提示。客户端、服务端及诊断现在读取同一版本常量。

## 落点实验与复测

* 64 种子 × 三图全部 477 个门前目标，按三类航线计算入水道前的起跳点，逐步执行 60 Hz 飞行逻辑。河谷 125、群岛 198、雪原 194 次偏差大于两格，最远分别 9.90、16.12、14.04 格。加入前方可达性检查后同批均无超过两格的偏差，最远一格。`courses`、`ahead` 为两轮日志。
* 进一步给按键和减速留量，把离机时刻取整到帧，并按种子分别加入 −3、0、+4、+8 帧反应偏差。`COURSE_EXTRA_SEEDS=248 cargo test --lib -- airlift_course airlift_prediction unified_play_motion_requires_matching_wire_versions --nocapture --test-threads=1`，4/4，退出 0。测试只对预计可达的目标飞行，按标点方向减速，末段使用真实地形引导。人工操作精度未统计。

| 地图 | 256 条航线逐门组合 | 俯冲 | 常规 | 早开 | 超距 | 到达目标格 |
|---|---:|---:|---:|---:|---:|---:|
| 河谷 | 37888 | 6144 | 18129 | 13255 | 360 | 37528 |
| 群岛 | 45824 | 10386 | 26461 | 8848 | 129 | 45695 |
| 雪原 | 38400 | 8569 | 18526 | 10903 | 402 | 37998 |

* 三图 5,760 组航线几何校验单独检查等待时长、前进方向和剩余航程。客户端估算不向服务端提交位置。测试不把超距目标算作命中。
* 从 `cargo test --lib --no-run` 复制的 `guide-link.exe airlift_udp_delayed_and_reordered airlift_udp_split --test-threads=1 --nocapture`，2/2，退出 0，333.54 秒。三图 × LAN / 独服 × 普通 / 受损链路，共 12 个独立回环房间。两名真人席分跳、观战、晚加入、离开后以观战身份回房。受损链路在第一位驾驶者首次离机时丢前三个带跳跃边沿的包，随后双向加 35–120 毫秒延迟，每 17 个包丢 1 个，每 11 个包延时 640 毫秒复制发送。六个房间均恢复离机，迟到包没有造成误开伞。实际丢包和乱序计数见 `adverse`。仅本机 UDP 代理，没有跨公网。
* `cargo test --lib -- airlift_version_rejection_udp airlift_private_snapshot unified_play_motion_requires_matching_wire_versions --nocapture --test-threads=1`，3/3，退出 0。用实际 UDP 发 v23–34 请求头，验证错误版本及 v35 的正常 Ping，未启动历史客户端。
* 三图报告 A、B、C 的同一组筛选参数依次跑到 18/18、30/30、80/80，退出 0。此轮为引导和协议逻辑，单独的落地过渡视觉检查在后。证据 `guide-test0` 至 `guide-test2`。

## 可复看的证据

根目录 `C:/Users/Fyoyi/AppData/Roaming/orca/chat-scratch/5ba1e53035451374c2bfc4d56f9eea02/coast`。以 `git archive 9b4039c982cf89e6007a94dcce58eefa54a72849` 在本工作区 target 隔离构建旧程序，仅给两端套用同一实拍脚本 `examples/archipelago_review.rs`。离机时钟和位置逐步记录于同名目录。不修改原分支或其他工作区。隔离桌面、正式 Release 渲染，60 Hz 方向和按键输入，静音 15 fps、每侧 960×540。

* `guide/bank-compare.mp4` 左旧右新。群岛种子 13，两边同在第 1441 步离机、1930 步着地。目标格中心 (317.5,186.5)，旧版落在 (315.5,170.5)，新版准确落在目标。约 29–33 秒可看出引导分歧。航标在这里建议较稳的常规下降，演示特意复现原缺陷的压线俯冲。此版保留原黑雾，落地视觉后续另存。
* `guide/airlift-inlet/160.png` 为全图及建议。三图另有 `guide/movie-airlift-islands.mp4`、`guide/movie-airlift-frost.mp4`、`guide/movie-airlift-valley.mp4`，分跳和早开对照见同目录末尾为 dive、glide 的视频。自动输入经过 Controls。住宅演示按已知最近目标行走拾取，录像无竞技 Bot。

## 贴墙落地的视野过渡

录像复查时发现，朝墙落地会从全幅俯视突然变成近乎全黑，仅余脚下一小条可见区。试过用彩色格子表示岸线，辨识度低。最终复用飞行阶段已展示的静态地图纹理，在不透明战争迷雾上叠加暗色地形轮廓。范围限落点周围 304 像素，保持 0.55 秒，随后 2.35 秒淡出。看得见的地面仍使用原本视线、烟雾和遮挡规则。没有复制降落前的画面，不能显示墙后角色、战利品、动态门窗或破坏信息，也不写入探索记录。离开对应地图、玩家或对局即清空。

* `cargo test --lib -- airlift_touchdown_memory_cannot_open_fog airlift_course airlift_controlled_paths airlift_version_rejection_udp airlift_private_snapshot airlift_prediction airlift_normal_controls airlift_landing editor::fog:: --nocapture --test-threads=1` 通过 15/15，退出 0。三图检查叠层只落在未探索格、淡出归零、原视野不变。日志 `charttest`。
* 同一根目录 `chart/compare.mp4` 为贴墙前后对照，`chart/movie-airlift-inlet.mp4` 为连续全程。另存 `chart/movie-airlift-{islands,valley,frost,islands-dive,islands-glide}.mp4` 六段均为本次重新录制。复核海湾 32.7 秒、群岛 18 秒、河谷 19.3 秒和雪原 18.5 秒的实际视频帧。对照片左侧、右侧来自同机位不同版本的独立输入回放。

## 空降物资屋和落地实操

普通开局切换到运输机时，原部署页两处公开的高级物资屋不再可见。现在三图在跳伞战术地图上展示 A、B 两个门外落点及独立的飞行建议。右键点字母或右下对应条目，生成普通地图标记，再点同一条取消。普通右键地图标记仍然可用。玩家自己操作离机、转向、开伞和落地。没有更改物资等级、数量、种子、守卫和局内控制，也不会用物资屋坐标自动转向。

* 仅使用已有 MatchInit 公开的两处坐标和静态测绘数据。没有读取屋内实际装备、实时门窗状态、敌人或守卫。高级屋可能已经被搜过。名称指最近的地标，三图战术图和原调试部署面板共用同一份地名，清除了河谷原面板的西北雪岭、东北雪原和北境雪山口残留。
* 对 180 栋逐屋核对门内地板和门外干地。177 栋可在门外一格落地，3 栋群岛吊脚屋沿固定栈道反查陆岸，最远还需走 4 格。地图放大后用线段连接落点和门。静态安全性只表示地形可落，不代表没有伏击、火焰或后来抵达的其他人。
* `SITE_EXTRA_SEEDS=130816` 下跑 `airlift_public_sites`，三图各 131072 个种子，退出 0，耗时 19.65 秒。每局两处均有不同落点。以下是起飞时、满方向输入的预估，实际延迟、晚跳、转向和多人占位会影响结果。两处都太远时照常显示距离不足，保留玩家另选路线的自由。日志 `intro-seeds`。

|地图|俯冲|常规|早开|超距|两处均超距的局数|
|---|---:|---:|---:|---:|---:|
|群岛|36846|135206|88393|1699|30|
|雪原|32094|113123|112022|4905|102|
|河谷|32662|114588|111800|3094|8|

### 三张图各一次从运输机到装填

实拍根目录同上，`expedition/movie-airlift-supply-islands.mp4`、`expedition/movie-airlift-supply-valley.mp4`、`expedition/movie-airlift-supply-frost.mp4`。三段都是单局连续模拟，正式 Release 游戏渲染，关闭声音、保留实际迷雾，960×540，15 fps。对应目录下有 60 Hz 模拟每四步的坐标记录。另存 `site2/airlift-supply-{islands,valley,frost}/160.png` 高清战术图。

|地图|种子/卡片|离机步|着地步|配套枪弹齐备步|最后弹匣|落点格|
|---|---|---:|---:|---:|---|---|
|群岛|161 A|228|717|1057|Mini14 20 发|311,192|
|河谷|3 B|613|1578|1921|MP5 30 发|55,169|
|雪原|12 B|333|1298|1549|SLR 10 发|247,308|

拍摄脚本在第 128 步走与右键相同的条目命中与标记函数，离机及落地均通过游戏 Controls，没有操作桌面鼠标或注入落点。群岛特意选浮木村栈桥屋，俯冲后正常开伞；另两图走常规下降。脚本知道目标房和库存位置，沿实测室内格走到第一把可达的枪，再拾对应弹药并装填，仅用于可复核拍摄。首次回放取最近物品，河谷和雪原未满足背包里出现物品或枪的检查。保留 `siteproof` 记录，改为精确核对连续生成的枪弹 ID 已拾取、武器已装备、弹匣有弹。三段最终退出均为 0。

复测 `cargo test --lib -- airlift_public_site airlift_course airlift_landing airlift_prediction airlift_private_snapshot airlift_normal_controls airlift_udp_split airlift_udp_delayed_and_reordered --nocapture --test-threads=1`，10/10，退出 0，334.65 秒。包含 12 局真实 UDP 回环和延迟乱序测试，版本 v36。双端 check、Release 全部退出 0。地图标记测试逐个核对条目、地图上的 A/B 以及 6 倍缩放，清空掉落物和守卫后仍选到同样的落点，设置及取消标记前后飞行状态序列化结果完全相同。

## 落地前的信息边界（v38）

对空中席注入同坐标的敌方快艇、一声枪响、一枚破片弹爆炸和一条击杀公告。旧实现虽然在俯视画面里隐藏了人物，仍在 `WorldSnapshot` 发送地面音源，`authority::airlift_private_snapshot` 新增断言首次在 `s.sound_events.is_empty()` 失败（`coast/planeprior`）。

现在对实际飞行席与受限制的跟随视角，只发送本队成员、公共航班、定线船和公开战况。地面声纹、弹道、投掷物、烟火、现场门窗变化和可驾驶快艇不进入空中快照。可靠事件在产生时按空中席屏蔽，保留连续序号，避免落地后的重传暴露先前的爆炸点。单机俯视渲染也排除快艇。公开观战身份保留原权限。没有修改协议结构、武器或地图参数。

- 开关迷雾分别得到 0 条枪声、0 艘快艇，事件 1 为 Hidden，事件 2 为 Kill，保留击杀信息。公开观战收到 23 艘船和原始爆炸坐标。
- `cargo test --no-default-features --features server --lib --no-run` 后用该产物运行 `authority::airlift_ archipelago_ landscapes_ editor::combat::survival:: editor::combat::guards:: ruins_human_rounds valley_private_warning_and_furniture_snapshot water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments cache_pickup_two_humans --nocapture --test-threads=1`，65/65，20.30 秒，退出 0。用例包含合成声源和真实权威序列化前的结构检查，不把它计作网络抓包。
