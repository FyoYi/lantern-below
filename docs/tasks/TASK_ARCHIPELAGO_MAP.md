# 任务书：接入第二张 384×384 水域主导生存地图《苍溟群岛》（Ruin::Archipelago）

- **基线分支**：`integration/weapons-10-archipelago-base-20261229`（包含已验收的 v26 10 款新武器、空投、物资分层与全部战斗手感修复）
- **建议开发分支**：`feature/archipelago-map-20261229`
- **交付验收报告**：完成后将完整测试与核验记录写入 `docs/tasks/REPORT_ARCHIPELAGO_MAP.md`
- **已终审地图数据（直接原样使用）**：
  - `docs/tasks/archipelago/archipelago384.txt`：`384×384` 原生材质网格（总水域 71.9%：深水 `W` 49.0% + 浅滩 `~` 17.8% + 外海边界 `D` 5.2%；64 栋建筑、179 扇门、255 扇窗、0 不可达死角）。**请直接原样复制到 `src/editor/archipelago384.txt`，严禁擅自重生成或大改地形**（仅允许在发现真实阻塞 bug 时做最小局部修复并在报告注明）。
  - `docs/tasks/archipelago/archipelago_meta.json`：已自动校验的 64 栋房屋 `(x, y, w, h)` 坐标数组、10 大地标 `TOWNS` 名称/坐标，以及 32 个干地出生点 `spawns`。

---

## 一、核心红线（严禁触碰）

1. **禁止修改已有手调参数与旧图**：
   - 不得改动 `config/combat.json`、`config/attachments.json` 及 `config/weapons/*.json`；
   - 不得改动 `src/editor/valley384.txt` 及《雾汀河谷》（`Ruin::Delta`）的任何地形、房屋、地标与单人/联机行为。
2. **禁止破坏旧地图和旧存档**：
   - 《雾汀河谷》的原有守卫布防、空投逻辑、雪原渲染、门窗 ID 必须 100% 保持原样无回归；
   - 默认地图键保持 `CapsLock`，AI 角色名保持 `DeepSeek/Gemini/GPT/MiniMax`。
3. **单人、局域网与独服完全统一**：
   - 两张 384×384 生存地图共用同一套生存权威仿真（物资分层、空投、毒圈、守卫、水战/潜水、门窗破坏、木板燃烧 2× 扩散）与同步协议。

---

## 二、多 384×384 生存图架构改造（核心关键）

目前代码库多处通过 `side == 384` 默认假定当前地图一定是 `delta::map()`（《雾汀河谷》）。新增同尺寸 `384×384` 的《苍溟群岛》后，**必须将「384 尺寸」与「具体哪张 384 调查图」彻底解耦**：

1. **新增 `Survey` 枚举与 O(1) 零协议变更识别**：
   - 在 `src/editor/delta.rs`（或拆分独立 `src/editor/archipelago.rs` + 统一门面）中定义：
     ```rust
     #[derive(Clone, Copy, PartialEq, Eq, Debug)]
     pub enum Survey {
         Delta,       // 雾汀河谷
         Archipelago, // 苍溟群岛
     }
     ```
   - 在 `Board`（`src/editor/board.rs`）上提供 `pub fn survey(&self) -> Option<Survey>`：
     - `valley384.txt` 在 `(4, 3)` 处为 `S`（`CellKind::Floor`），而 `archipelago384.txt` 外圈 4–6 格全为不可破坏外海边界 `D`（`CellKind::Boundary`），且 `Boundary` 局内不可被摧毁；
     - 因此当 `self.side() == 384` 时，只需检查 `self.cell_kind(ivec2(4, 3)) == CellKind::Boundary` 即可 O(1) 无歧义区分 `Survey::Archipelago` 与 `Survey::Delta`（且经过 `encode_board_rle` / `decode_board_rle` / `CustomMapPacket` 联机传输后天然保持一致，**无需破坏现有地图压缩结构**！）。
2. **新增 `Ruin::Archipelago`（`src/editor/ruins.rs`）**：
   - 在 `Ruin` 中追加 `Archipelago`（追加在 `Delta` 之后）：
     - 中文名：`苍溟群岛`，英文名：`Azure Archipelago`
     - 简介：`8–32人 · 群岛水战`
     - `Ruin::ALL`、`Ruin::next`、`Ruin::identify`、`Ruin::board`、`Ruin::points` 全部支持 `Ruin::Archipelago`。
3. **全量排查并按 `Survey` 分发所有 `delta::` 调用点**（重点！一处都不能漏）：
   - `src/editor/board.rs`：`material_is`、`water`、`deep`、`shallow`、`is_tree`、`is_wood_floor`、`obstacle_durability`、`obstacle_max_hp`、`is_burnable_obstacle`、`reset_house_state`、`round_panes`、`pane_id`、`broken_pane`、`break_pane`、`door_near` — **全部基于 `self.survey()` 读取对应地图的 `art / homes / doors / panes`**！
   - `src/view/valley.rs` 与 `src/view/valley/dressing.rs`：`swatch`、`ground`、`ground_scorched`、`details`、`canopy` 接收 `Survey`（或 `&Board`），正确渲染《苍溟群岛》的深水 `W`、碧绿浅滩 `~`、木桥栈道 `=`、沙滩 `s`、海岛林地 `g/u/t/m/f` 与滨海木屋/水上吊脚楼！
   - `src/view.rs`：
     - 战术大地图/小地图底图与地标名：按 `b.board.survey()` 显示对应地图的 `TOWNS`（《苍溟群岛》显示 10 大岛屿地标名；不再在群岛图上画河谷专属的 `delta::CROSS` 渡口线！）；
     - 草丛/芦苇隐身 `cover` 判定按 `b.board.survey()` 读取。
   - `src/editor/combat.rs`：
     - 雪地脚印/雪原判定（`in_snow`）：**仅 `Survey::Delta` 生效**，《苍溟群岛》为暖海群岛，无北境雪原！
     - 地面火焰蔓延与木板燃烧 2× 扩散：按 `self.board.survey()` 判定木地板与木桥 `=`（确保浮木水上村与跨岛木桥均可触发 2× 火焰蔓延，提升封桥玩法！）。
     - `Survival` 模式判定（`board.side() == delta::N`）天然同时覆盖两张 384 图，但任何 `self.ruin == Some(Ruin::Delta)` 特判请逐一核对是否应同步支持 `Some(Ruin::Archipelago)`！
   - `src/audio.rs`：脚步材质表面识别（水声/木板桥声/草地/石砖）按 `board.survey()` 查对应 `art`。
   - `src/authority.rs`、`src/online.rs`、`src/client_app.rs`：门开关状态 `house_doors` 与玻璃破损 `house_panes` 全部按 `board.survey()` 查对应地图的门窗列表，确保单人/局域网/独服在《苍溟群岛》开门关门、打碎玻璃 100% 精准同步。

---

## 三、生存模式适配：安全区、刷物、空投、守卫（针对 71.9% 水域优化）

因为《苍溟群岛》水域占比高达 **71.9%**（深水 49.0% + 浅滩 17.8% + 外海边界 5.2%），必须确保生存局内所有随机机制都贴合群岛地形，绝不出现“决赛圈刷在大海正中央”或“空投/出生点落进死水里”：

1. **房屋物资刷新（`src/editor/combat/survival/supply.rs`）**：
   - `stock_homes` 按 `self.board.survey()` 遍历对应地图的 `homes`（《苍溟群岛》为 64 栋建筑，坐标见 `archipelago_meta.json`），完整沿用现行 3 档房屋面积刷物、空仓跟枪弹、零地面三级甲、10 款新武器地面池规则。
   - 注意：**浮木水上村的 7 栋水上吊脚楼和 4 栋海峡沙洲屋**也在 `homes` 中，其室内均为 `i` 木地板且有门 `d` 通向木质栈道 `=`，必须正常刷新物资且可达！
2. **出生点与富矿点（`src/editor/combat/survival.rs::sectors`）**：
   - `sectors` 中所有 `delta::map().homes` / `delta::art` / `reachable` 全部按当前地图的 `Survey` 分发！
   - 出生点必须全部落在**非深水、非浅水、无阻挡、可通达全图**的干地或室内/木桥旁（参考 `archipelago_meta.json` 中的 32 个已校验干地出生点或按房屋中心安全采样）。
3. **决赛圈中心 `focus`（极其关键！）**：
   - 在《苍溟群岛》上，生成决赛圈最终中心 `focus` 时，**必须约束 `focus` 落在干地（非 `D`、非 `W`、非 `~`，且周边一定半径内有充足陆地/建筑掩体）**，确保第 4–6 阶段最终缩圈不会变成“所有人在无掩体深海里互泡憋死”！
4. **空投调度（`supply.rs::step_airspace` & `open()`）**：
   - `open()` 判定空投落点时使用当前地图的 `homes` 与 `board.water(p)`，确保空投必定落在安全区内的干地岛屿/沙滩/广场上（避开深水、浅水、建筑内部与阻挡物），且在第 1–4 阶段高水域占比下仍能稳定找到合法落点（如缩圈靠海时可适当提高采样上限，例如 `4096` 次，并在必要时放宽到岛屿空旷沙滩）。
5. **守卫刷新（`src/editor/combat/guards.rs` & `src/guard_editor.rs`）**：
   - 生存模式默认随机守卫与巡逻路线在《苍溟群岛》上能正常生成在岛屿陆地与木桥/城镇中，不卡深水、不报错；
   - 守卫编辑器（如当前仅支持编辑河谷）至少不能因新增群岛而崩溃，若顺手支持切换编辑河谷/群岛更佳。

---

## 四、单人 & 多人大厅选图入口

1. **单人大厅（`src/menu/mod.rs`）**：
   - 在左侧生存模式卡片或展开面板中，支持玩家清晰切换生存地图：**《雾汀河谷》** / **《苍溟群岛》**（带实时缩略图预览，使用对应 `Survey` 的 `swatch` 生成缩略图！），选择《苍溟群岛》后点击「开始游戏」直接进入 `Ruin::Archipelago` 生存对局。
2. **多人大厅（`src/online.rs`、`src/authority.rs`、`src/client_app.rs`）**：
   - 多人生存模式房主同样可以在房间配置中一键切换地图：**《雾汀河谷》** ↔ **《苍溟群岛》**（房主切换后通过现有 `HostSetCustomMap(Ruin::Archipelago.packet())` 下发给所有成员，大厅预览图同步刷新为《苍溟群岛》战术缩略图！）；
   - 自定义对战 / 团竞的预设地图循环 `Ruin::next` 亦包含 `Ruin::Archipelago`。
3. **联机协议核查**：
   - 由于 `Board::survey()` 通过地图格本身识别且地图通过现有 `CustomMapPacket` 传输，请核对是否需要升级 `PROTOCOL_VERSION`（如果所有数据包结构与枚举序列化均向后兼容则可保持 `v26`，若有新增枚举变体跨越线协议则升级至 `v27` 并在 `authority.rs`/`client.rs` 同步）。

---

## 五、视觉质感小加分项（保持像素风统一）

- 在 `src/view/valley.rs` 渲染《苍溟群岛》时，复用全套成熟像素画风，同时可做两处轻量精致化：
  - 深海 `W` 保持深蓝海面波光，浅滩 `~` 保持明亮碧绿珊瑚浅水，沙滩 `s` 与海面交界自然柔和；
  - 确认全图无雪地漂移边缘（群岛无 `S`/`P` 格，但 `in_snow` 必须关闭以防北部 `y < 74` 误判降雪/雪脚印！）。

---

## 六、自动化验收清单（写入 `docs/tasks/REPORT_ARCHIPELAGO_MAP.md`）

1. **红线自检**：确认 `config/combat.json`、`config/attachments.json`、全部 `config/weapons/*.json` 以及 `src/editor/valley384.txt` 均零改动。
2. **双端编译**：
   - `cargo check --bin lantern-below`
   - `cargo check --no-default-features --features server --bin lantern-server`
   - `cargo build --release --bin lantern-below`
   - `cargo build --release --no-default-features --features server --bin lantern-server`
3. **新增与回归单元测试（全部通过）**：
   - **群岛拓扑与标识测试**：验证 `Ruin::Archipelago.board().survey() == Some(Survey::Archipelago)`、`Ruin::Delta.board().survey() == Some(Survey::Delta)`、`Ruin::identify` 精确区分两张 384 图、经 RLE 编解码后 `survey()` 不变；全图打开门后 BFS 连通率 100%（0 不可达格）、64 栋房屋均可达、门窗数量匹配（`panes().len() <= 320`）。
   - **群岛生存 16+ 种子全流程测试**：验证多种子下《苍溟群岛》：
     - 64 栋房屋正常刷出分层物资（零三级甲、空仓跟枪弹、包含 8 把新地面枪、零 `Frost/Groza/Mk14`）；
     - 所有出生点均在干地且可达；
     - 决赛圈 `focus` 均在干地（非深水/非浅水）；
     - 1–4 阶段空投均可稳定找到安全区内干地落点并正常降落、开箱、同步、熄烟；
     - 群岛北部 `y < 74` 不触发雪原判定；木桥 `=` 触发 `is_wood_floor() == true` 支持火焰弹 2× 蔓延。
   - **雾汀河谷零回归测试**：原有 `survival_geometry`、`supply_stages_and_contents`、`supply_two_seats_compete`、`valley_private_warning_and_furniture_snapshot`、`new_weapons_10_catalog_whitelists_airdrop_and_racks`、`weapon_art::parity_raster_vs_launch` 全部保持通过！
4. **提交与推送**：提交并推送至 `feature/archipelago-map-20261229`（不要合并到其他分支或强推）。
