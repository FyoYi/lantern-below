# 六槽配件与死亡掉落

开发起点为 `codex/airdrop-frost-20261217` 的 `e5dac7e61b201d493947eda0edd14827c25ddef4`。本分支 `codex/attachments-loot-20261217` 使用 **协议 v11**。房主、局域网来宾、观战端、独服和客户端须一起更新。

## 试用和管理

- 训练场先到武器台取枪，十个配件架分两排放在弹药架右侧。走近后按交互键（默认 F），或在背包附近列表里取用。打开背包，拖到武器或对应小格安装。右键背包配件按当前枪、其余可用枪的顺序尝试，右键已装格卸下。背包容量不足时留意脚下掉落。
- 对战沿用普通物资箱的配件抽取。团队死斗空投额外按每箱 1/5 的概率从允许列表等概率抽一件。地图编辑器 → 对局规则 → 团队死斗 → 空投配件，亮色允许，全部关闭就不出。地图预设和房主自定义地图传递此选项。占点模式沿用已有补给和商店规则。
- 设置 → 游戏性 → 开发者模式 → 选武器 → 配件槽位。格内显示已选数与可选数，点击后可多选、全部关闭、取消或应用选择，最后点页面的「应用并保存」。本页默认只还原此枪的配件许可，整枪默认还会重置其他参数。基础设置 → 配件属性可逐件选择，均显示「暂无属性」。
- 所有配件只改变外观。红镭射只有红色灯头。倍镜不放大，消音枪管不降噪，弹匣不改容量或装填。制退器、握把不再影响散布和后坐。旧四个倍率键留作兼容数据，预测、房主和独服都不读取它们计算效果。沿用背包计重，制退器重 8、握把重 10，新配件均重 8，包内整枪计入已装配件重量。

## 默认兼容

卡宾枪、普通狙、霜降、V-9、手枪、霰弹枪、十字弩各自默认开放下表全部型号。匕首、军刀、长矛不装配件。每枪有独立挂点。空槽、禁用或卸下后均显示原厂枪体，包括标准弹匣、枪托、握把、枪管、枪口和机瞄。只移除霜降原图画死的外挂瞄准镜和镜脚。扩容沿原供弹方向延长一至两个像素，霰弹枪沿水平弹管延长。快速弹匣用绿色底板识别，枪托加装后垫和金色小标。换弹时卡宾枪和 V-9 原弹匣随动画临时分离，其余装配保留。

| 玩家顺序 | 默认可装型号与编号 | 旧存储下标 |
| --- | --- | --- |
| 枪口 | 枪口制退器 0、消音枪管 2 | 0 |
| 倍镜 | 红点瞄准镜 3、4 倍镜 4、8 倍镜 5 | 2 |
| 握把 | 垂直握把 1 | 1 |
| 弹匣 | 扩容弹匣 6、快速弹匣 7 | 3 |
| 枪托 | 枪托 8 | 4 |
| 下挂 | 红镭射 9 | 5，沿用 Tactical |

## 死亡和归属

对战中的淘汰、搜刮死斗、自选死斗、团队死斗与占点共用致死结算。结算只执行一次。角色剩余的枪槽、投掷物、护甲、背包本体及包内物品整批移出。每把枪保留原槽已装配件和余弹，零发也保留。只把原来零散的配件单独落地。保留命中吸收之后的护甲耐久。已消耗、破损、投出而不在身上的物品不再生成。飞行或待收回的投矛和匕首沿用原死亡清理。实存弹药按数量掉落。正常复活配发、弹药架、开箱和商店发放仍按原模式规则。

每个角色实例有独立标识，复活沿用，另行创建的同席角色会取得新标识。死亡批次只挂在权威端地面记录上。复活和他人死亡都不会清理，只有同一角色下次死亡时收走上批未取物资，空包也触发。对局结束时随世界销毁。部分拾取保留剩余量和原归属，拾走后另丢按普通掉落处理。普通掉落保留 10 秒和数量限制，死亡批次单独计算，不参与普通合堆。开局后原规则只允许新入场者观战，不增加断线接管玩家的功能。

## 配置和后续合入

保留 schema 1。个人方案、分享包、房主临时配置和 `config/weapons/melee.json` 的 `attachment_slots` 沿用旧下标。每槽布尔值 true 代表本类全开，false 全关，部分开放写入编号数组。例如旧序数组 `[true,true,[3,5],true,true,true]` 只允许红点与 8 倍镜。旧版 v9、v10 仍按原规范字节和校验逻辑读取。配件属性是逐件空结构，没有可编辑的效果值。禁用现有配件时卸回背包，装不下则落地，地面枪变更时拆出的配件继承原死亡批次。

合入新版配置商店前，核对协议号、配件编号以及地图 crate_pool 的第 32 至 41 位（置位排除）。旧默认掩码仍可出全部配件，切换配件不改变原霜降资格。保留新版商店接口、签名、校验和用户文件，切勿整包覆盖。新旧规范投影、未知键保留、两房不同参数和退房恢复须一起回归。旧程序无法正确识别部分开放的数组，升级前备份个人配置，避免旧程序回写。

协议 v11 用 16 位型号位图传手持、武器槽和地面整枪，拒绝未知位和同槽冲突。旧协议在解析负载前拒绝，LAN 可见不兼容提示，旧独服连接可能超时。保留战争迷雾过滤，取消 48 件截断。超过 12,000 字节的服务端消息先压缩再按 1,152 字节分片，完整校验后才应用，解压上限 2 MiB。缺片等待下一份完整快照。

## 验收

- 离线镜像用例实测霜降余 2 发，枪上与包内各一枚 8 倍镜，落地恰好一把带镜枪和一枚散镜。权威端用零发霜降、六类各 3 发、三级包和散镜检查编码、拾取、原主空包再死与新主再死。占点、团队死斗和经典模式均实测只有一枚散镜，拾取后活动槽与手持快照保留原镜，余弹仍为零。原主再次死亡时新主持枪不受影响，新主死亡时原枪原镜和零发一起掉落。另测残甲、同地换席、满包、7 发只拿 2 发后原批保留 5 发。离线镜像用例使用两个真人席位，不启动游戏 Bot。
- 对照基线提交中的原图及加载逻辑逐像素核对。霰弹枪沿用基线显示调色，十字弩沿用基线程序生成。霜降 44×10 只有顶部镜体与镜脚的 30 个像素改为透明，另六把变化均为零。七把枪卸下后与空槽的像素差异全部为零。原素材文件未改。离屏测试覆盖七把枪各十件单装、两种满装、卸下还原、换弹分离和握点。
- 本地证据包的 factory-native / factory-zoom 是原图、空槽、扩容、快速、卸下五列，attachments-native / attachments-zoom 是全配件和持枪对照。持枪示意使用默认待机首帧、实际持枪参数和正式合成图层。未实测真实桌面交互、逐帧动画、全皮肤、声音、跨机 LAN 和互联网弱网。
- 按最新要求暂停 Bot 开发和运行。修订后只运行筛选的无 Bot 专项，不运行全库、含 Bot 的联机对局、基准或结算。修订前已完成的全库及含 Bot 场景结果不计入本轮。未访问远程游戏服务、外部商店或家用设备。
- Windows GNU 后台运行，临时设置 LIBRARY_PATH 和隔离的 APPDATA、LOCALAPPDATA、TEMP、TMP，测试优化等级 1。无 Bot 专项共 33 项通过，含玩家装配与掉落、原图及卸下、配置迁移、LAN 地址和协议校验、4,096 把带镜零发霜降的 UDP 分片回环、选槽输入乱序。双端检查及 Release 构建通过，独服保留未使用代码警告。专项选择器如下，命令记录和结果摘要见本地证据包。

```text
cargo check --bin lantern-below
cargo check --no-default-features --features server --bin lantern-server
cargo test --lib -- weapon_art:: gear_art:: hero::tests:: attachments::tests:: inventory::tests:: frost_magnum_bag_split_and_recover attachment_menu_click_cancel_apply_and_share server_authoritative_attachment_drag_roundtrip_and_remove attachment_hot_change_and_full_bag training_ammo_racks_attachment_stands_crossbow_and_dev_slot_locks offline_death_mirror_keeps_one_scope_on_frost_and_one_loose server_authoritative_death_kit_owner_transfer_and_empty_batch server_authoritative_partial_pickup_and_seat_reuse server_authoritative_wire_preserves_every_attachment_combination server_authoritative_udp_bulk_loot
cargo test --lib -- net::lan::browser::tests::lan_validation profile::balance_profile_roundtrip profile::frost_v9_active_and_share_migration gun_menu::tests:: balance::tests::combat_balance_json_roundtrip_and_field_accessors transfer::tests::balance_fragment_limits_and_order
cargo test --test online_loopback udp_slot_selection_survives_overtaken_input_and_is_consumed_once
cargo build --release --no-default-features --features server --bin lantern-server
cargo build --release --bin lantern-below
```
