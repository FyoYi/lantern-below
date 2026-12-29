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
