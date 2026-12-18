# 雾汀河谷与双大厅 · v16

基于 `de5587dc0c85c62624f0c1086bd98af361781e28`，开发分支为 `FyoYi/valley-world-and-lobby-20261218`。本次只在独立工作区和本机回环验证。

## 如何开始

单人游戏先选河谷、自定义对战或综合训练基地，再点右下角进入。预览使用实际地形，自定义对战以灰烬窑为示例。多人模式分局域网和公网服务器，可新建局域网房间、查看列表或连接独服。Esc 逐层返回。

生存采用方案 B。前 20 秒在 5 × 4 分区中盲选，每区优先抽取一处房屋，候选不足时随机选可站立的陆地。候选点相隔至少 10 格，顺序随机。超过 20 人时补点至参战人数。红色标出两个随机外围房区，每处额外刷护甲和背包。确认前可换点，超时由服务端分配。同区落点由服务端错开，其他人的预选不会进入本席快照，观战席收到空列表。再战重新抽种子。

## 画面对照与操作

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

## 双路径听觉

直达声沿网格 DDA 累加材质损耗。空地、矮掩体、树干、玻璃、关门、高木墙、实心石墙、合金墙的默认等效距离分别为 0、20、30、50、80、95、130、220。开发者调参和 `config/combat.json` 可调整七类非零损耗。局部最短路用于估算绕行距离和入射方向，衍射分量加权后与直达声合成，音量不超过相同距离的无遮挡声。立体声与 HUD 共用传播结果。关门仍能听见近处动静，厚墙可消耗全部声程。

## 验证记录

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

## 部署与边界

客户端、局域网房主、独服和发布脚本必须一起升级到 v16，房间发现使用 LRQ4/LRP4。旧客户端无法混用。应先结束既有对局，备份配置，同步二进制与配置并核对 UDP 端口（默认 7777）。保留 schema 2、手调参数和原字体单档光栅逻辑。本次没有部署或发版。

未在公网、跨机器或 Linux 1 GiB 实例压测。没有真实玩家听感盲测、实体 CapsLock 键验证或逐个界面的人工点击记录。截图与自动化测试覆盖绘制、命中区、导航栈及协议行为，不能据此推断所有显卡和输入设备的表现。
