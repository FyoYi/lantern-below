# 满房分跳与小队生存

## 为什么改

大厅支持单排、双排、四排。房主选四排且 16 名玩家均已就绪时，开局名单正确，战斗构建却把生存模式强制重置为单排。原测试只验证房间返回的预设与生存模式是否启用。在 v36 实际连接 16 名客户端，首个玩家只收到自己一份空中状态，期望为本队四人。复现见 `coast/muster`，退出 101。该问题同时影响航迹、队友标记、伤害归属与胜负。

## 行为

* 服务端和客户端均保留按实际席位生成的队伍。沿用原人数规则，四排至少 8 人，4–7 人用双排，少于 4 人为单排。守卫单独编组，无人占据人类席位。友伤使用原配置。
* 生存模式保留人数显示，最后只剩同队多人时由权威端立即结算，获胜队号传回所有人。单人生存的终局时间不变，客户端不会从迷雾内残缺的可见名单推测获胜。
* 空中只同步本队成员及其标点。阵亡后若仍有在场的队友，Tab 只在队友间轮换。服务端检查目标，重新解析过期目标时同样限制在本队，不能借选中别人读取敌方跳伞轨迹、物品和守卫坐标。全队出局后恢复普通观战。独立旁观席沿用原规则。
* 协议 v37，防止旧客户端沿用强制单排的本地初始化。测试 `airlift_version_rejection_udp` 用真实 UDP 校验 v23–36 版本诊断与现版本响应，1/1，退出 0，0.04 秒。

## 实验

`cargo test --lib --no-run` 产生的测试程序独立副本，执行 `airlift_last_squad_survives airlift_private_snapshot airlift_squads_udp unified_play_motion_requires_matching_wire_versions multiplayer_training_camp_and_survival_squad_start --test-threads=1 --nocapture`，5/5，退出 0，62.17 秒。日志 `coast/muster4`。

* 16 个独立 UDP 套接字，房主 + 15 名脚本控制的真人席。LAN 和独服各跑三张图，用同一房间回大厅换图。验证地图、种子航线、队员身份、3 枚队友标记，16 人同一时间同向速降，离机时尝试开火和拾取。每席检查落地不在水里、墙里或潜水中，任意两人首个落地快照的距离达到两倍角色半径再加 2 个世界单位。实测最小距离如下。
* 每组最后一局其余三队全部离房，4 人存活的队伍均收到结束快照和同一个获胜队号。另测单排 16 人、双排 4 人、四排 7/8/16 人逐一弃权、错误观战请求、团队消亡和客户端视野不全。
* 全部为本机回环，不模拟十六名真人的复杂战术。采用真实局内时钟、按键包和服务端物理。未测异地公网带宽与 NAT。

|地图|LAN|独服|
|---|---:|---:|
|苍溟群岛|11.87|11.87|
|霜镜雪原|11.45|11.87|
|雾汀河谷|11.87|11.24|

客户端 `cargo check --bin lantern-below`、`cargo build --release --bin lantern-below` 和独服 `cargo check --no-default-features --features server --bin lantern-server`、`cargo build --release --no-default-features --features server --bin lantern-server` 均退出 0，用时依次为 5.16、45.21、3.56、26.98 秒。

## 连续满房换图

`AIRLIFT_MORE_ROUNDS=15`，执行 `airlift_squads_udp --test-threads=1 --nocapture`，日志 `coast/muster-long`。1/1，退出 0，978.08 秒。每种房间 16 轮，轮内群岛、雪原、河谷各一局，共 96 局 96 个不同种子，实测 1536 人次。首个落地快照的最小间距为群岛 10.30、雪原 10.22、河谷 10.22 世界单位。全程通过每席本队 4 条轨迹、3 枚其他队友的标记、空中不暴露战利品、零开火和首个落地快照安全性检查。每种房间最后一局以 3 队离开、1 队获胜结束。

同一个 v37 测试程序依次执行 `REPORT_SURVIVAL_THREE_LANDSCAPES.md` 的前三组命令，日志 `coast/crew-test0` 至 `crew-test2`。A 18/18，8.22 秒。B 33/33，192.23 秒。C 85/85，201.86 秒。三组退出码均为 0。

## 分跳时区分队友

重新用满房实收快照回放，旧图在队友分跳后只剩小圆点，同一片海上看不出谁在机上和谁在落伞。现在打开空中战术图，左侧列出队友槽号、昵称、当前阶段和高度，地图用同色编号连接到真实坐标。地图外不挤出编号。未落地的非同队席位沿用服务端过滤，客户端绘制也做队伍过滤。独狼没有空栏。

右键队友行把该队友当前标点复制为自己的航标，再点同一标点取消。队友改标点不拖着自己的目标移动。未标点和已淘汰的行不能复制。水面预警在复制前后都能看到。地图里只显示数值高度以免高度尺与队伍栏交叠。关闭地图恢复高度尺。离机、操纵、开伞都仍由玩家控制。

实录方法如下。建立 LAN 和独服的本机回环房各一间，16 个真人协议席，用输入包控制四种不同时刻离机、俯冲和主动开伞。首席在 7.5 秒用测试脚本采用第四席实际发来的标点，11.5 秒离机，验证同队标记分发。没有操作系统鼠标回放。独立测试遍历 16 席的点击框、队伍范围、取消、阵亡和未移动角色。测试启动前设置 `LANTERN_SQUAD_TRACE` 为输出目录，执行 `airlift_udp_squad_navigation`。机舱、自由落体、降落伞和已着陆阶段均在同一场中出现，另三队的轨迹不在首席的快照里。

* `coast/teamtrack/lan.bin` 540 个快照，种子 2614269131927449589。独服 `dedicated.bin` 539 个快照，种子 10645680920924752879。均使用接收端 0 号槽的状态。
* 编译 `cargo build --release --features review --example archipelago_review`，用 `LANTERN_SQUAD_REPLAY` 指向采集文件，在隔离桌面走正式绘制路径。0 至 17.73 秒，按 15fps 取最近的实收快照，不插帧，无音轨。战术图开关为定时控制。片段用于核对队友位置、标点和同屏布局，不是桌面录屏，不用于证明预测延迟。旧图回放用完全相同的输入记录。
* `coast/teamtrack/airlift-team-old/195.png` 与 `airlift-team-lan/195.png` 为同机位前后，1440×810。另有 `airlift-team-dedicated/118.png` 与 `airlift-team-english/217.png`。连续视频 `movie-airlift-team-lan.mp4`、`movie-airlift-team-dedicated.mp4`，960×540。

### 观战和历史联机用例

旁观者的空槽默认属于 0 队，旧准备期测试因此会把 0 队的选点误发给没有队伍的旁观者。现对出生点和队内消息都先检查旁观身份。普通跳伞不再有选点准备期，原来的地面部署调试用例仍然保留。首测 `coast/loot-clocks` 中 `survival_udp` 在旁观出生点处失败，`valley_udp_full_clock` 则于第六阶段完成，540.91 秒剩 1 人，并成功再开一局。

修正隐私后，`private1` 日志暴露下一条旧假设，MP5 一发后等待木家具完全销毁。实际固定命中机制由 `WeaponKind::obstacle_hit_units` 决定，普通步枪、冲锋枪需要 10 发，指定射手步枪需 5 发。保留门窗同步、初始备弹至少 30、每次触发的响应预算、弹道、摧毁、晚加入等原要求。测试夹具改为找配弹足够且一发一弹丸、同一弹匣能完成家具和窗户射击的枪，按当前枪械实际耐久规则逐发触发。新增每次只发一发、三席每一发后的准确剩余耐久断言。第二局走到能正常交互且不被同位置物资抢先的门口，停在距门中心 22 至 25 之间以免人物阻止关门。没有改伤害、弹匣、木材耐久或门口碰撞。

`cargo test --lib -- survival_udp airlift_udp_squad_navigation airlift_pin_is_team_only airlift_private_snapshot airlift_last_squad_survives airlift_squads_udp airlift_public_site --test-threads=1 --nocapture` 的独立副本，8/8，退出 0，130.20 秒，日志 `coast/teamgate`。先前的 `private4` 也是 3/3，69.10 秒。上述客户端和独服 Release 用时 66、29.36 秒，check 用时 19.33、21.39 秒，均退出 0。
