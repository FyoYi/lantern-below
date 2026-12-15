# Lantern Below — 联机架构与单机 100% 复刻交接指南

本文档面向接手本项目的开发 AI / 开发者，帮助你 1 分钟理解当前的联机架构、测试方式、部署规则，以及**将联机体验补齐到与单机 100% 一致**的具体待办清单。

---

## 1. 架构总览（单仓双二进制）

本项目在同一个 Cargo 仓库中共享核心战斗模拟库（`src/lib.rs`），通过 feature 编出两个产物：

1. **客户端 `lantern-below`**（默认 feature：`default = ["client"]`）
   - Windows 桌面端 Macroquad 游戏。
   - 保留全部单机模式（训练场、编辑器、团竞/占点、图鉴、统计），并在主菜单新增 **「在线联机」**。
   - 联机对局中通过维护一个客户端影子 `Game`（`Map::Skirmish(setup)` + `Battle`），直接调用单机渲染管线 `view::draw_world` 和 `view::draw_ui`，保证视觉、HUD、迷雾、特效与单机架构统一。
2. **权威服务端 `lantern-server`**（`--no-default-features --features server --bin lantern-server`）
   - 纯 CPU 无头（Headless）UDP 服务器，**零 OpenGL / X11 / 音频依赖**。
   - 60Hz 权威物理与 AI 模拟 + 30Hz 迷雾过滤快照下发 + 64 条可靠事件环缓冲（防丢包）。
   - 当前部署在阿里云轻量应用服务器（Ubuntu 24.04 x86_64，2 vCPU / **894 MB 内存**），公网地址 `47.108.134.79:7777`（UDP），`systemd` 常驻服务 `lantern-server.service`，内存占用仅约 **2 MB**。

---

## 2. 关键文件索引

| 模块 | 文件路径 | 说明 |
|---|---|---|
| 数学/颜色抽象 | `src/sim_math.rs` | `client` 导出 `macroquad::prelude::*`；`server` 导出 `glam` + 纯 CPU `Rect/Color/rand` |
| 声音事件解耦 | `src/sound_cue.rs` | 独立于客户端音频的 `SoundCue` 枚举 |
| 网络协议 | `src/net/protocol.rs` | `PROTOCOL_MAGIC`、`PROTOCOL_VERSION = 2`、bincode 编解码、RLE 地图压缩、`NetInput`/`WorldSnapshot`/`NetEvent`/`ClientPacket`/`ServerPacket` |
| 客户端 UDP 传输 | `src/net/client.rs` | 非阻塞 `UdpSocket`、Ping/RTT 测速、事件去重、8s 断线检测 |
| 联机大厅与局内同步 | `src/online.rs` | 大厅（房间列表/建房/房间号加入/皮肤预览）、房间内（实时地图预览/成员管理/房主设置）、局内影子 `Game` 同步与本地移动预测 |
| 权威多人服务端 | `src/bin/lantern_server.rs` | 多房间管理、4 位房间号、房主权限与自动移交、60Hz 模拟、30Hz 迷雾裁剪快照、12s 超时清理 |
| 多真人战斗引擎 | `src/editor/combat.rs` | `Battle::server_authoritative` 模式：`set_slot_input`、`set_slot_skin`、`set_slot_name`、`set_slot_respawn_*`、`request_slot_respawn`、`Fighter::apply_net_visual` |
| 单机复用渲染器 | `src/view.rs` | `draw_world`、`draw_ui`、`draw_rival`（已支持 `b.skin_of(i)` 和 `b.slot_name(i)`） |
| 自动化 UDP 测试 | `tests/online_loopback.rs` | 本机双客户端 + AI Bot 真实 UDP 全流程测试 + `#[ignore]` 阿里云公网冒烟测试 |
| 阿里云部署脚本 | `deploy/deploy_aliyun.ps1`、`deploy/lantern-server.service` | Windows 本地静态交叉编译 Linux `musl` 二进制并热更新到阿里云 |

---

## 3. 编译与本地验证命令

### 编译客户端与服务端
```bash
# 1. 客户端（默认 client feature）
cargo build --release --bin lantern-below

# 2. 本地测试用服务端（无图形依赖）
cargo build --release --no-default-features --features server --bin lantern-server

# 3. 检查双特征均无编译错误
cargo check --bin lantern-below
cargo check --no-default-features --features server --bin lantern-server
```

### 运行自动化测试（无需阿里云权限即可验证全流程）
```bash
# 角色受击轮廓测试（切勿破坏！）
cargo test --lib hero::tests

# 多真人权威模拟单元测试
cargo test --lib server_authoritative

# 真实 UDP 双客户端 + AI Bot 完整建房/加入/开局/部署/移动/返厅测试
# （需先执行上面的 cargo build --release --no-default-features --features server --bin lantern-server）
cargo test --test online_loopback -- --nocapture
```

### 双开人工联机自测
1. 启动 `target/release/lantern-server.exe`（默认监听 `0.0.0.0:7777`）。
2. 双开两个 `target/release/lantern-below.exe`，进入 **「在线联机」**，把服务器地址改为 `127.0.0.1:7777` 点「连接」即可零延迟本机双开调试。

---

## 4. 协议与阿里云部署红线（务必遵守）

1. **严禁在阿里云 894 MB 内存机器上直接安装 Rust 或跑 `cargo build`**（会触发 OOM/Swap 假死）。
   - 必须使用 **Windows/Linux 本机交叉编译**静态二进制：
     ```bash
     rustup target add x86_64-unknown-linux-musl
     # 用 rust-lld 静态链接（见 deploy/deploy_aliyun.ps1）
     cargo build --release --no-default-features --features server --bin lantern-server --target x86_64-unknown-linux-musl
     ```
2. **协议变更规则**：
   - 只改客户端渲染/UI（不改 `protocol.rs` / `lantern_server.rs`）：新版客户端可直接兼容现有阿里云服务端。
   - 修改 `src/net/protocol.rs` 任何结构体/枚举字段时：**必须递增 `PROTOCOL_VERSION`**，并同步重新部署阿里云服务端（由拥有 `ssh aliyun` 权限的主机运行 `deploy/deploy_aliyun.ps1`）。
3. **绝对不要破坏单机模式**：所有单机路径在 `battle.server_authoritative == false` 下必须保持 100% 原样。

---

## 5. 待补齐清单：让联机与单机 100% 一模一样

当前联机已复刻：2.5D 地图/木墙破损裂纹、迷雾、5 套 AI 娘皮肤与持枪偏移、4 槽位装备栏与滚轮切枪、射击模式切换（`B`）、丢备用主枪（`G`）、枪口焰/抛壳/空弹匣掉落/后坐力/刀光、手雷抛物线预览与拉环温雷、地面掉落物、补给箱、声音方位雷达、Ping 轮盘与 `Z/X/C` 信号、战前/阵亡选枪选点界面、`M/Tab` 地图与团队榜、赛后团队详情结算、房间内地图预览。

**以下是尚未 100% 复刻的单机功能，按优先级列出，方便直接逐项攻克：**

### P0 — 局内核心玩法与交互补齐
1. **对局内背包界面（`I` 键）完整同步**
   - 单机参考：`src/inventory_ui.rs`、`src/inventory.rs`、`src/client_app.rs`（搜 `inventory_ui`）。
   - 需补齐：在 `WorldSnapshot` 同步本地玩家的 `PlayerInventory`（背包等级、各口径备弹数量、未装备配件列表、4 槽位武器已装配件 `WeaponAttachments`）；新增 `ClientPacket::InventoryAction`（丢弃物品/装卸配件/交换槽位/从附近地面直接拾取）在服务端执行。
2. **地面物品与玩家武器的配件（`WeaponAttachments`）同步**
   - 目前 `NetSlotEntry` 构造时传入了空的 `WeaponAttachments::new()`。
   - 需补齐：把 6 槽位配件位掩码打包进 `NetSlotEntry` 和 `NetDrop`，确保联机装上枪口制退器/垂直握把后在服务端生效、客户端同步显示。
3. **特殊投射物表现同步（弩箭、飞矛、飞匕首）**
   - 单机参考：`src/game.rs`（`crossbow_bolts`、`spear_location`、`dagger_location`）、`src/view.rs:773-813`。
   - 需补齐：服务端将 `Battle::bullets` 中飞行中的弩箭/投掷长矛/插地可拾取长矛同步进快照，客户端填入影子 `Game` 的对应字段，`view::draw_world` 即可自动渲染。
4. **武器切换下拉动画与换弹细节**
   - 单机参考：`Player::switch_timer` / `switch_duration`（切枪抬枪动画）、`CarbineStep` 的 `bolt_open` / `bolt_close` / `magazine_insert` / `magazine_seat` 音效。
   - 需补齐：本地切枪触发 `switch_timer`，换弹过程按进度播全套机械音效（退匣、插匣、上膛、狙击拉栓）。

### P1 — 房主自定义地图 & 完整模式支持
5. **联机房间支持自定义编辑地图 & 导入单机布置预设**
   - 单机参考：`src/editor/ui.rs`、`src/editor/preset.rs`（`preset::load(slot)`）。
   - 需补齐：允许房主在联机房间内点击「编辑地图」或「导入单机布置」，将编辑好的 `Board`（已有 `encode_board_rle`）+ 自定义出生点直接通过 `ClientPacket::HostSetCustomMap` 上传给服务端，所有房内成员实时看到更新后的地图预览，开局直接打这张自定义图。
6. **开放占点模式（Control Point + 商店买枪买甲）与观战自由视角**
   - 单机参考：`src/editor/combat.rs`（`PlayMode::ControlPoint`、`buy_shop_item`、`zones`、`gold`）、`src/view.rs`（`draw_shop_overlay`、`shop_picker_hit`、`draw_control_zones`）。
   - 需补齐：在 `RoomConfig` 增加 `play_mode`，快照同步 `zones` / `team_scores` / `local_gold`，客户端对接 `view::shop_picker_hit` 发送 `NetPrepAction::BuyShopItem`。
   - 允许玩家在房间选择「观战席」，局内复用单机自由视角（`WASD` 漫游 + 滚轮缩放 + 全图无迷雾观战）。

### P2 — 局内系统菜单与手感打磨
7. **局内 `ESC` 接入完整单机暂停菜单（设置 / 音量 / 键位 / 画质）**
   - 单机参考：`src/client_app.rs` 中的 `MenuSystem` / `MenuPage::Pause`。
   - 需补齐：在联机局内按 `ESC` 时可进入设置页实时改音量、分辨率、全屏和键位，而不必先退出房间。
8. **地面掉落物自动 `[E]` 拾取高亮提示与交互范围指示**
   - 单机参考：`src/view.rs:1010-1017`（`pickup_hint`）及 `Battle::nearest_interactable`。
   - 需补齐：客户端基于同步后的 `b.crates` 和 `b.drops` 直接计算最近可交互物品并显示单机同款 `[E]` 拾取浮标。
9. **客户端预测微调（武器开火预测 & 延迟补偿）**
   - 可选进阶：本地开火立即预播枪口焰/后坐力（并在收到服务端 `Shot` 事件时去重不重复播放），在高延迟（>60ms）公网环境下也能做到零延迟开火反馈。
