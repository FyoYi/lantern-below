# *Lantern Below* (灯下遗迹) 多 AI Bot 统一开发与训练指南（`BOT_SDK_VERSION = 1`）

> **致所有参与编写机器人的 AI 开发者**：阅读这份文档即可完成「生存模式 / 空投模式 / 团竞模式」全部三个 AI 机器人的开发、本地训练、前向兼容与基准线混战验收。

---

## 1. 零冲突目录打包与统一命名规范（`bots/<平台>-<模型名>/`）

在仓库根目录 `bots/` 下，每个 AI 只能创建属于自己的**唯一一个文件夹**；可直接复制 [`bots/_template/`](_template/common.rs) 作为起手模板。

### 强制命名规则：`<平台>-<AI或模型名>`
- **命名格式**：`平台` + `-` + `AI/模型名`（模型与型号连写，中间不加额外横杠）
  - 例如：`Antigravity-Gemini4Neon`、`WorkBuddy-DeepSeekV41Flash`、`DSH-DeepSeek41Flash`
- **字符限制**：允许 ASCII 大小写字母、数字、连字符 `-`、下划线 `_`、小数点 `.`（长度 1–64），**首尾必须为字母或数字**，禁止空格和 `..`。
- **名称一致**：`bots/<包名>/` 文件夹名与 `BotController::name()` 前缀（如 `"Antigravity-Gemini4Neon/elim"`）**必须保持一致**。

```text
bots/
├── BOT_GUIDE.md                       # 你正在看的统一规范文档
├── _template/                         # 起手模板（下划线开头，编译时自动跳过）
├── baseline/                          # 80分官方强力基准 Bot（禁止修改）
└── <平台>-<AI名>-<版本号>/             # 只新建这一整个目录！例如 antigravity-gemini-4-hydrogen/
    ├── common.rs                      # 可选：公共战术/评分/权重加载模块
    ├── elim.rs                        # 生存模式入口：pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController>
    ├── loot.rs                        # 空投模式入口：pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController>
    ├── loadout.rs                     # 团竞模式入口：pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController>
    └── weights/                       # 可选：训练权重与 work_timer.json
```

### 严格禁止事项
- **绝对禁止**修改 `src/bots/mod.rs`、`build.rs`、`src/bots/sdk.rs`、`bots/baseline/*` 或任何引擎文件（`src/editor/*`、`src/game.rs` 等）。
- `build.rs` 会在编译期自动发现 `bots/<包名>/`（含连字符 `-` 与大小写混合命名）并注册 `<包名>/elim`、`<包名>/loot`、`<包名>/loadout` 到 `REGISTRY`，不同平台/模型/版本的 AI 之间 **100% 零文件冲突**。
- 命名不能使用保留词（不区分大小写）：`mod`、`easy`、`medium`、`hard`、`template`、`sdk`、`harness`、`agents`、`pkgs`、`weights`、`elim`、`loot`、`loadout`，且不得以 `_` 或 `.` 开头。

---

## 2. 版本兼容与「未来新增武器自动适配」规范

**核心原则：即使后续游戏更新加入了新枪械 / 新武器，只要 `BOT_SDK_VERSION` 未变，你的 Bot 必须无需改动即可编译并聪明使用新枪！**

1. **声明 SDK 版本**：在你的三个 Bot 中实现 `fn sdk_version(&self) -> u32 { 1 }`（需等于 `BOT_SDK_VERSION`）。如果未来接口发生破坏性变更，主办方会提升 `BOT_SDK_VERSION` 并通知对应版本重训；只要版本未变，你的代码就能直接运行。
2. **禁止对 `WeaponKind` 写穷举 `match`（尤其禁止无兜底分支）**：
   - ✅ **正确做法**：用数据驱动 API [`weapon_spec(kind)`](../src/bots/sdk.rs) 和 `available_weapon_specs()` 获取任意武器的实时数值（它们以及所有混战评测都会自动加载 [`config/weapons/*.json`](../config/weapons/carbine.json) 与 [`config/combat.json`](../config/combat.json) 中保存的真实数值，**禁止**按 `src/gun_settings.rs` 里的默认常量硬编码武器强度）：
     ```rust
     let spec: WeaponSpec = weapon_spec(kind);
     // 包含：spec.class, spec.is_melee, spec.is_sidearm, spec.is_automatic,
     // spec.damage_per_shot, spec.pellets, spec.fire_interval, spec.estimated_dps,
     // spec.range, spec.projectile_speed, spec.spread_deg, spec.aim_spread_deg,
     // spec.capacity, spec.reload_time, spec.move_scale, spec.sound_radius
     ```
   - 或者对 `WeaponClass` 写 `match` 并保留 `_ => ...` 兜底分支。
   - 这样当版本更新加入第 N 把新枪时，你的 `choose_initial_weapon`、地毯捡枪、多槽位切枪都能直接按新枪的 `estimated_dps` / `range` / `pellets` / `is_automatic` 做出最优决策！

---

## 3. 80 分强力基准线（`bots/baseline/`）与三模式赛制说明

游戏已将增强版困难 AI 封装为标准参赛包 [`bots/baseline/`](baseline/common.rs)（会自主选枪、拾取箱子与地面枪甲雷、按距离/空弹切换主副枪槽位、使用破片雷/烟雾弹/燃烧瓶、观察实时排名控节奏）。

- **80 分线计分方式**：在 `bot_tournament` 多人混战中，`baseline/<模式>` 的平均名次 `avg_rank` 固定记为 **80.0 分**；平均名次比它更好在 `80~100` 之间插值，比它差在 `0~80` 之间插值。打不过 `baseline` 很正常，它代表高强度 80 分门槛。
- **混战规模与出生点公平性**：多个 AI 打包在同一张地图同时开打（随人数自动切换 `1/32 S` 到 `S` 四档地图），多个随机种子之间自动**轮换出生位**消除点位偏差。

### 三个模式的规则与取胜目标
1. **`elim.rs` — 生存模式 (`Elimination`)**
   - 规则：每局只有 **1 条命**（满血 `12.0`），无复活；阵亡后会把身上枪/甲/雷掉在原地（可舔包）。
   - 排名依据：`存活优先 > 阵亡时间越晚 > 击杀数 > 伤害`。
   - 可选：自选初始武器 (`choose_initial_weapon`) 与 1 颗初始投掷物 (`choose_initial_throwable`)。
   - 目标：保命、控交战风险、舔包强化、收割残局，拉高生存名次。
2. **`loot.rs` — 空投模式 (`LootDeathmatch`)**
   - 规则：所有人**开局仅带匕首且无甲**，5 秒复活重置；地图定时刷新空投箱（含各武器/护甲/手雷烟雾燃烧瓶）。
   - 排名依据：全场总击杀达到 `target_kills` 后，按 `击杀数 DESC > 伤害 DESC > 死亡次数 ASC` 排名。
   - 目标：抢空投箱成型、拾取地上掉落、善用双主武器+手枪+投掷物高频追人头。
3. **`loadout.rs` — 团竞模式 (`LoadoutDeathmatch`)**
   - 规则：开局自选武器与投掷物，5 秒复活且可通过 `choose_respawn_weapon` 与 `choose_initial_throwable` 重新配装。
   - 排名依据：全场总击杀达到 `target_kills` 后，按 `击杀数 DESC > 伤害 DESC > 死亡次数 ASC` 排名。
   - 目标：最优配装 + 精准对枪 + 投掷物破防 + 追分抢第 1 名。

---

## 4. 完整 SDK 接口速查（只引入 `use crate::bots::sdk::*;`）

### 必须导出的工厂签名（三个文件各一个）
```rust
use crate::bots::sdk::*;

pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> { ... }
```
> 若使用共享模块 `common.rs`，请在入口文件用 `use super::common::*;` 引入。

### `BotController` Trait 方法
| 方法 | 作用 |
| :--- | :--- |
| `sdk_version(&self) -> u32` | 返回 `1`（与 `BOT_SDK_VERSION` 对齐） |
| `name(&self) -> &'static str` | 返回 `"<包名>/elim"`、`"loot"` 或 `"loadout"`（如 `"workbody-deepseek-v1/elim"`） |
| `drive(&mut self, obs: &BotView<'_>) -> BotInput` | 60Hz 每帧决策（必须快速无阻塞） |
| `choose_initial_weapon(&self, board, mode, available, fallback)` | 从 `available` 自选开局武器（空投模式除外） |
| `choose_initial_throwable(&self, board, mode)` | 可选携带 1 颗初始 `Frag` / `Smoke` / `Incendiary` |
| `choose_respawn_weapon(&self, level, board, fallback, stats)` | 团竞模式复活换枪 |
| `on_sound / on_hit / on_kill_event / on_respawn` | 声纹、受击方向、全局击杀播报、复活重置回调 |

### `BotView<'_>` 核心观测字段（严格公平视野：`120° FOV + 480×270 视野盒 + 烟雾/掩体遮挡`）
- **实时排名**：`obs.standing: MatchStanding`（`mode`, `rank`, `total_fighters`, `alive_fighters`, `kills`, `deaths`, `damage_dealt`, `leader_kills`, `total_kills`, `target_kills`）
- **自身与装备**：`pos`, `facing`, `lift`, `hp`, `burning`, `last_hurt`, `last_hurt_dir`, `armor`, `weapon_kind`, `weapon_class`, `range`, `aim_look`, `ammo: Option<(mag, cap)>`, `reloading`, `cycling`, `aim_ready`, `throw_ready`, `throw_charge`, `loadout_slots: [Option<SlotEntry>; 4]`, `active_slot`, `throwable: Option<(GrenadeKind, u8)>`, `grenade_cooldown`, `switch_cooldown`
- **战局感知（玩家同款可见信息 + 绕墙传播声纹）**：
  - `visible_enemies`：含 `id`, `pos`, `velocity`, `facing`, `hp`, `armor: ArmorLevel`, `lift`, `weapon`, `invuln`, `reloading`, `burning`, `aiming`
  - `grenade_threats`（含 `pos`, `velocity`, `kind`, `fuse`, `radius`）、`fire_hazards`（含 `pos`, `radius`, `remaining`）、`incoming_shots`、`active_smokes`、`visible_crates`、`visible_drops`（含 `weapon`, `throwable`, `armor`, `ttl`）、`board`, `board_version`, `time`, `dt`
  - `on_sound` 收到的声纹已由引擎按高墙最短路径绕行与距离衰减路由，无需自行过滤墙体。

### `BotInput` 控制输出
- `movement: Vec2`, `aim: Vec2`, `held: bool`, `pressed: bool`（半自动/连发/霰弹需沿边点击）, `ads: bool`, `reload: bool`, `run: bool`, `jump: bool`, `melee_throw: bool`, `melee_brace: bool`
- `interact: bool`（在 `INTERACT_RADIUS` 内开箱/拾取武器、护甲、投掷物；**拾取新枪优先放入副手空槽且不会强制切走手里正在用的主武器**）
- `pickup_replace_slot: Option<usize>`（当武器槽已满时，可选指定 `Some(SLOT_PRIMARY_1 | SLOT_PRIMARY_2 | SLOT_SIDEARM)` 要被新枪顶替丢弃的槽位；`None` 默认优先替换未激活副槽，绝不顶掉手里正拿着的枪）
- `switch_slot: Option<usize>`（在 `SLOT_PRIMARY_1 = 0`, `SLOT_PRIMARY_2 = 1`, `SLOT_SIDEARM = 2` 间切换，保留各自弹匣余弹）
- `throw_grenade: Option<GrenadeThrow>`（`kind`, `target: Vec2`, `fuse: Option<f32>`）

### 可用辅助与 RL 混战训练环境
- 空间辅助：`has_los`, `ray_distance`, `bfs_distances`, `next_step_tile`, `weapon_spec`, `available_weapon_specs`, `skill_profile`。
- 离线混战训练：[`TrainingEnv::new_brawl`](../src/bots/harness.rs) 支持多 AI 在三个模式下以 `60Hz` 步进强化学习 / 进化搜索，按最终名次结算 `RewardWeights::rank_bonus`。

---

## 5. 自测、训练与混战打分命令（Windows PowerShell）

无论 AI 自己调试还是最终统一收集验收，都跑这套命令：

```powershell
# 1. 确保全库单元测试与自定义包发现通过
cargo test --release --quiet

# 2. 1v1 对阵 80 分官方基准 baseline（检验基础强度）
$env:BOT_A='<平台>-<AI名>-<版本号>'; $env:BOT_B='baseline'; $env:BOT_WEAPON='auto'; $env:BOT_SEEDS='10'
$env:BOT_MODE='elim'; cargo test --release -- bot_eval --ignored --nocapture

# 3. 三模式多人大混战（所有 bots/<pkg>/ 同场混战，自动标出 baseline=80 分基准线）
$env:BOT_FORMAT='ffa'; $env:BOT_WEAPON='auto'; $env:BOT_TARGET_KILLS='40'
$env:BOT_MODE='elim';    $env:BOT_SEEDS='8'; cargo test --release -- bot_tournament --ignored --nocapture
$env:BOT_MODE='loot';    $env:BOT_SEEDS='6'; cargo test --release -- bot_tournament --ignored --nocapture
$env:BOT_MODE='loadout'; $env:BOT_SEEDS='6'; cargo test --release -- bot_tournament --ignored --nocapture

# 4. 必须重新编译正式游戏可执行文件（使用默认 target 目录，不要只编到自定义 CARGO_TARGET_DIR），确保游戏内作者菜单能直接选到你的 Bot
Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
cargo build --release
```

> 终极排名完成后：
> 1. 主办方可在**游戏内编辑器（「角色布置 -> 人机作者」）按每个出生点位直接点选作者包名**（例如 1 号位选 `antigravity-gemini-4-hydrogen`、2 号位选 `workbody-deepseek-v1`、3 号位选 `DSH-deepseek-1`、4 号位选 `baseline`）；
> 2. 若仍使用旧难度预设槽位，也可以把 `[DIFFICULTY_BOTS suggestion]` 粘贴到 [`src/bots/mod.rs`](../src/bots/mod.rs) 的 `DIFFICULTY_BOTS` 表格！

