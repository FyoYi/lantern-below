# 灯下综合训练基地与配置跨版本兼容

**2026-12-17 训练基地更新**　[五区实渲染与操作](docs/facility/POLISH.md) · [验收记录](docs/facility/polish-tests.txt)

## 前版配置兼容基线

基线为 `integration/attachments-loot-workshop-20261217` 的 `ecac514fe691322127a1bc1d4e2b5dfa5690cec6`。独立分支为 `codex/config-compat-and-training-v2`。本次配置文件升至 schema 2，对局保持 **v12**。

[基地全图、五区细图与商店选项](docs/facility/guide.svg) · [离屏采样](docs/facility/base.json) · [逐项验证记录](docs/facility/verification.txt)

![训练基地导览与商店示意](docs/facility/guide.svg)

## 选择配置保存方式

本地另存、导出和商店上传前可以切换模式。推荐用**差异补丁包**分享玩法。例如下面的文件只固定生命和跑速，新武器、枪械曲线及其他参数全部跟随安装版本的出厂值。

```json
{"schema":2,"mode":"patch","combat":{"max_hp":200,"run_speed":160}}
```

**完整快照包**写入当时的全部有效值，适合复现实验。后续新加的字段仍由新版补齐。修改现有本地方案再保存时延续该文件模式。注意以下语义。

- 比较基准是 `Profile::factory()` 的内置平衡，和当前活动方案、房间参数、磁盘上一次保存都无关。与出厂相同的显式值也会省略。空补丁合法。对象按字段取差异，定长数组作为一个值保存，修改数组会锁定整组。
- 射速显示值由射击间隔推导时不写入补丁，避免只改全自动间隔却锁死单发。旧版仅有 rate 时按倒数补齐缺失的间隔，已写明的间隔优先。
- 由旧快照另存为补丁时，旧平衡与当前出厂值不同的部分也会留下。程序无法从旧快照还原作者当初哪些项是手调的。
- 出厂基准复验包含霰弹散布 20°、步枪伤害 15、手雷 80、跑速 132。保留配置目录中的伤害曲线、配件纯外观规则、字体单档光栅和签名更新机制。

### 读入、迁移和写盘

客户端和纯服务端共用 [profile.rs](src/profile.rs)。读入先限制原始 JSON 为 64 KiB，线上压缩流另限 24 KiB，要求单条完整 zlib 流、长度和 CRC 校验通过。解析时先检查 JSON，再用保留键序列的树递归查重。无 schema 按 1 处理，缺 mode 按 full 处理。迁移逐级调用 `migrate_v1_to_v2`，未来改名或换单位应追加下一步并保留前面的函数。未来 schema 返回“该配置需要更高版本游戏才可使用”。

按出厂值初始化后分别叠加 combat、melee、各枪和 targets。只对传入且已知的字段做类型、范围、数组长度与有效值核对，拒绝会被静默截断或钳制的非法输入。浮点字段按游戏使用的 f32 精度核对。未知合法键忽略，重新导出不会携带废弃键。非补丁至少需要一个有效区段。旧版投影只供测试构造样例。

选择旧文件先在内存迁移，原文件不变。首次主动覆盖前将原始字节独占写入同目录，例如 `plan-A.json` 对应 `plan-A.v1.bak`。相同备份可复用，内容冲突、无法读取或创建时停止保存，保留原文件。恢复时先复制备份到新文件名再导入。启动时活动文件不可用会尝试从历史散装设置恢复到新方案，不会覆盖坏文件。直接选择或导入可查看错误。

### 商店和房间同步

[transfer.rs](src/transfer.rs) 与 [hub.rs](src/hub.rs) 保留原排序、对比、下载、点赞、作者 HMAC 管理和官方推送。索引给 schema、game_version、is_patch 提供反序列化缺省值。旧索引可从原条目补算有效 CRC 和统计，保留下载与点赞。卡片区分补丁、完整、版本、旧版补齐及需升级状态。新版商店下载用操作 24 的 v2 请求取相应包，旧请求得到完整兼容数据。建议先更新服务端再启用新商店上传，旧服务端未验证可接收新包。部署前备份 official_config.json 和整个 workshop 目录，保持原有密钥和权限。

传输校验针对实际包字节。房间 CRC32 则在迁移、补默认之后，针对 `Profile::bytes()` 的稳定完整序列计算。房主、权威端与成员使用同一组有效参数，房间作用域退出后恢复原配置，不把房主方案写回本地。v12 的完整同步外层继续标 schema 1。实测将新版同步样本送入基线的原 `Profile::unpack`，14,652 字节、CRC32 `FBE6769A`，读回再序列化一致。同一旧读取器拒绝直接发送的 schema 2 快照。因此仅存盘与新版商店使用新格式，保持大厅、对局快照、发布脚本版本不变。

## 在基地训练

[各模式架构核对、实战护甲条和本轮回归](docs/facility/ARCHITECTURE.md)

[新版操作、材质清单、实机渲染与回归](docs/facility/POLISH.md) · [按住 M 传送](docs/facility/map.png) · [四甲靶位](docs/facility/range.png)

训练沿用 Battle、Board 和真人输入。从主菜单或编辑器进入，退出回到原页面。左上角是小地图。按住地图键（默认 M），点色块或左栏传送，右栏控制房间与无限补给。军械库按 F 取物，I 查看附近物品，地图下方或 F6、方括号切换皮肤。展架常驻，取走自动补货。到靶场直接射击四甲人偶，往北穿过横轨练经典固定与移动标靶，沿西侧金线向北测距。暗室跟随绕墙声音清房，赛场默认实弹，致命伤直接退回门口。道具区每 20 秒补木障。

下文的配置、兼容性与测试记录属于基线版本。新版验收见上面的链接。

### 从商店下载到离房的回环验证

三个案例都用临时商店和 127.0.0.1 UDP。下载后把该方案作为当前房主配置，调用 Lan::host 创建空大厅，再由第二个真人席位直连。核对服务端在两端大厅广播的 profile_crc、成员解包后的完整规范字节和生效血量，成员退出房间作用域后核对本地 CRC。旧索引保留 7 次下载和 3 次点赞后再发起下载。两份 schema 2 样本的生命均为 160、跑速 155，因此最终 CRC 一致。

|来源|房主、服务端、成员有效 CRC32|退出恢复 CRC32|
|---|---|---|
|历史 v9 商店条目，旧索引不含三个新增键|A7EA28C7|FBE6769A|
|schema 2 差异补丁|E4DE6B25|FBE6769A|
|schema 2 完整快照|E4DE6B25|FBE6769A|

## 复验记录 · 2026-12-17

Windows x86_64-pc-windows-gnu，Intel Core i5-10400 @ 2.90 GHz，rustc 1.100.0。测试进程的 APPDATA、LOCALAPPDATA、TEMP、TMP 指向工作区 target 下的隔离目录，单测试线程，使用内置样例、临时文件和本机回环。MinGW 链接在隔离目录提供了本机 libgcc 的 libgcc_eh.a 副本，未改系统工具链或仓库 config。测试前用 `cargo test --lib -- --list` 和服务端 gun_lab 的 `--list` 核对范围，发现 training 会匹配两项 bots::harness 的 training_env。通过 Cargo 的目标 runner 为测试程序统一追加 `--skip bots::`。自行复验训练时请用 `cargo test --lib training -- --skip bots::`。未运行第三方 Bot。

### 核查方法与发现

- 配置覆盖无版本文件、v9 投影、缺霜降、旧射速、手调和缺省混合、合法未知嵌套字段与 Unicode、重复键、类型、越界、非有限数、超限、未来版本、压缩流截断和尾随数据。备份冲突时核对原字节不变。用替换后的出厂基准验证补丁跟随新版霰弹和单发间隔、全量保持旧值。嵌套进入房间作用域后检查退出恢复本地 CRC。
- 商店在回环 UDP 上分别测试完整和补丁上传下载、旧索引和官方条目、点赞与作者管理、超时和重放。初检发现把传输包 CRC 用于有效值比较会造成误判，已区分两种校验并复测。签名 HTTP 样例只访问本机。历史客户端复验用基线 git archive 的隔离副本，在原 profile 模块末尾加测试入口，读取本版 balance_profile_roundtrip 通过 LANTERN_AUDIT_OUT 导出的同步字节，压缩后送入旧解包器。另把 schema 改为 2 并加入 full 作为负对照。
- 从实际训练构造函数验证 Battle 存在、旧 training 为空、五个落点步行连通、传送不撞墙、HUD 选项命中、重开与返回来源。取霜降、安装八倍镜、补弹补甲、热调枪械和标靶。Release 近距离样本中霜降实扣 100，步枪临时调成每发 4 枚、每枚 23 后实扣 92，霰弹本轮实扣 45（有散布），军刀实扣 10，均记一次。另测双狙长靶道、挥砍角边界、交错弹丸、甲吸收与立即复活。连续三次过量致死记录 300 实伤，1 秒和 5 秒窗口分别为 300 和 60。跨区重生后首发致死为 0 秒、1 发。
- 暗室验证初始直视被墙挡住、双声源绕行、盲听无波纹、切回提示、准确命中、90° 偏离及下一轮。声道测试只检查 PCM 数据。赛场每条路线每个速度检查 601 个采样点。首轮发现 5 号席位横移碰墙，修正奇数路线纵向跨度后复验。另查靶机死亡、重生、步态、迷雾、反击关闭、空包无弹和实弹造成致命伤后回满。道具区检查破片实伤、木障手动及自动复原、烟火生成及离区清除、跨区木障保护。
- Release 通过实际 Game 以 1/60 秒步长推进 600 帧，四靶机、迷雾、实弹反击。单步墙钟时间 P50 **642 µs**、P95 **697 µs**、最大 **946 µs**。仅含本机模拟及视野更新，不含 GPU 绘制、音频播放、网络和窗口调度，单次样本不能推算整机帧率。
- 无窗导览由 `view::facility::training_nav_hit_and_export` 通过 LANTERN_FACILITY_OUT 采集瓦片、补给、标位、各区初始角色和声路。把输出保存为 docs/facility/base.json，保留同目录的 range.json 实测读数，在该目录执行 `python render.py` 生成 SVG。几何数据取自游戏，配色、排版与商店选项为示意。未启动图形窗口或音响。

### 验证边界

未做实机窗口点按、耳机听感、高 DPI 图形、长时间 GPU 帧率或多机弱网测试。用历史等价格式与本机双端验证，未读取真实玩家文件、线上商店和服务器，未在 Ubuntu 24.04 / 1 GiB 实例上压测。没有执行公网部署、签发更新、发布或合并。上线前仍需实机走查五区、旧新端同房及目标机内存与帧耗时复测。

### 命令与统计

|序号|实际 Cargo 命令|结果|
|---|---|---|
|1|`cargo check --bin lantern-below`|通过|
|2|`cargo check --no-default-features --features server --bin lantern-server`|通过|
|3|`cargo build --release --bin lantern-below`|通过|
|4|`cargo build --release --no-default-features --features server --bin lantern-server`|通过|
|5|`cargo test --lib profile::`|8 项通过|
|6|`cargo test --lib transfer::`|6 项通过|
|7|`cargo test --lib hub::`|6 项通过|
|8|`cargo test --lib pixel_text::`|1 项通过|
|9|`cargo test --lib gun_lab`|9 项通过|
|10|`cargo test --no-default-features --features server --lib gun_lab`|5 项通过|
|11|`cargo test --lib selector_icons`|2 项通过|
|12|`cargo test --lib training`|25 项通过|
|13|`cargo test --lib hero::tests`|2 项通过|
|专项|`cargo test --lib -- update:: sound_print::`|4 项通过|
|专项|`cargo test --release --lib training_facility -- --nocapture`|11 项通过|
|专项|`cargo test --no-default-features --features server --lib -- training_facility profile::`|19 项通过|
|专项|`cargo test --lib -- grenade::tests attachments::tests weapon::balance_slash_edges weapon_art::attachment_offscreen_layers client_app::navigation_rules_restore_editor_or_main game::tests::attachment_hot_change_and_full_bag net::protocol::parity_tests::server_authoritative_wire_preserves_every_attachment_combination gun_menu::attachment_menu_click_cancel_apply_and_share game::tests::developer_balance_pellet_count_uses_one_round`|14 项通过|
|专项|`cargo test --lib transfer::tests::workshop -- --nocapture`|3 项通过|

本轮串行执行指定 13 条命令全部通过，其中 4 条检查或构建、9 组测试共 64 项次。另有 51 项次专项，包含上述 3 种商店到房间的 UDP 回环复验。按执行次数统计，包含不同特性、优化级别和筛选条件下重复的用例。基线读取器的对照沿用首轮记录，本轮重新核对了同步样本 CRC。详见[复验摘要](docs/facility/verification.txt)。
