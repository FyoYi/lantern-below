# *Lantern Below* (灯下遗迹) 生存模式可插拔 Bot 开发指南 (`SURVIVAL_SDK_VERSION = 1`)

> **拖入即生效**：只需把单个 `.rs` 文件（例如 `bots/survival/claude_reaper.rs`）或独立文件夹（`bots/survival/claude_reaper/mod.rs`）放进 `bots/survival/` 目录，重新编译后：
> 1. `build.rs` 会自动发现并注册，**无需修改任何引擎源码**；
> 2. 你的 Bot 会带着你声明的**角色外观（`HeroSkin`）**与**名字（`display_name`）**自动出现在单人 & 联机 24 人满编生存对局中（双排/四排中同队 AI 统一使用同一个 Bot 插件以实现原生小队配合）；
> 3. 可直接运行 24 人无头基准评测（`survival_bench`）与多 AI 生存大乱斗（`survival_tournament`）。

---

## 1. 文件放置与严格规则

- **单文件模式**：`bots/survival/<你的bot名>.rs`（如 `bots/survival/gpt_astra_v1.rs`）
- **多文件包模式**：`bots/survival/<你的bot名>/mod.rs`（同目录下可自由拆分 `combat.rs`、`squad.rs`、`weights/` 等）
- **命名规则**：ASCII 字母/数字/`-`/`_`/`.`，首尾必须为字母或数字，禁止以 `_` 或 `.` 开头（`_template.rs` 仅作模板会被跳过）。
- **严格禁止**：
  - 禁止修改任何引擎文件（`src/*`、`build.rs`、`config/*`、`assets/*`）；
  - 禁止读取全局内存/绕过公平视野（所有决策仅依据 `AirliftPlanView` / `AirliftView` / `SurvivalView` / `on_sound` / `on_hit`）；
  - 禁止对 `WeaponKind` 写无兜底的穷举 `match` —— 必须使用数据驱动的 `weapon_spec(kind)` 以自动兼容未来新武器。
- **与真人 100% 一致的物理上限（引擎底层强制执行）**：
  - **转向角速度**：腰射上限 `540°/s`（转 180° 需约 0.33s），开镜上限 `540°/s * ads_turn * weapon[Field::AdsTurn]`，禁止单帧瞬转，建议对准后再扣扳机（检查 `obs.facing.dot(target_dir)`）；
  - **移速与负重**：步行/冲刺/开镜/换弹/背包负重/打药移速（`0.30x`）与真人完全相同；
  - **水域与冰面**：浅水区不可冲刺，深水区不可跳跃且游速为 `1/3`，雪原冰面存在滑行惯性；
  - **跳跃惯性**：起跳后空中水平速度锁定，无法用方向键空中变向。

---

## 2. 必须导出的 2 个入口函数与外观声明

```rust
use crate::bots::survival_sdk::*;

pub(crate) fn profile() -> SurvivalBotProfile {
    SurvivalBotProfile {
        display_name: "星芒猎手",     // 击杀播报与战绩榜显示名（<= 14 字符）
        skin: HeroSkin::GptAstra,    // 可选 5 套角色外观之一
        author: "GPT",
        tagline: "Aggressive pincer squad & airdrop hunter",
    }
}

pub(crate) fn factory(ctx: SurvivalBotContext) -> Box<dyn SurvivalBotController> {
    Box::new(MySurvivalBot::new(ctx))
}
```

### 5 套可选角色外观 (`HeroSkin`)
| 枚举值 | 角色形象 |
| :--- | :--- |
| `HeroSkin::Default` | DeepSeek / 原版蓝发女仆 |
| `HeroSkin::GeminiBig` | Gemini / 霓虹 |
| `HeroSkin::GeminiSmall` | Gemini / 氢 |
| `HeroSkin::GptAstra` | GPT / 星芒 |
| `HeroSkin::MiniMax` | MiniMax / 鹿角 |

---

## 3. 完整生命周期接口 (`SurvivalBotController`)

1. **`plan_drop(&mut self, ctx: &AirliftPlanView<'_>) -> Option<Vec2>`**：开局运输机航线确定时调用一次，可根据航线 `ctx.flight`、地图房区 `ctx.homes`、队友落点 `ctx.ally_targets` 规划落点（返回 `None` 使用引擎默认分散落点）。
2. **`drive_airlift(&mut self, obs: &AirliftView<'_>) -> Stick`**：跳伞期每帧控制离机、俯冲/平飞、提前开伞与伞降落点修正（有默认精准落点实现，可重写以实现抢落地/抢房/避战）。
3. **`drive_ground(&mut self, obs: &SurvivalView<'_>) -> SurvivalAction`**：60 Hz 地面主决策循环：
   - **移动与战斗 (`act.input: BotInput`)**：`movement`, `aim`, `run`, `jump`, `ads`, `held`, `pressed`, `reload`, `switch_slot`；
   - **拾取物资**：设置 `act.auto_loot = true`（启用智能拣装）或通过 `act.loot_ids` 精确控制拾取指定掉落 ID；
   - **开关房门**：`act.toggle_door = Some(tile)`（44px 内可开关 `b'd'` 门格）；
   - **PUBG 医疗机制**：`act.use_med = Some(Medicine::Kit | Bandage | Drink)`（急救包/绷带最高回至 70% HP；能量饮料提供 +40% 能量条，支持 70→100% 持续回血与 3/4 级最高 +6.2% 移速）；
   - **投掷物**：`act.throw_grenade = Some((GrenadeKind::Frag | Smoke | Incendiary, world_pos))`；
   - **自定义小队电台 (`act.radio: Option<SquadRadio>`)**：向所有存活队友发送自定义 `tag` + 两个坐标 + 目标槽位，下帧通过 `obs.squad_inbox` 收到！
4. **`on_sound(&mut self, event: SoundEvent, my_pos: Vec2)` / `on_hit(&mut self, from_dir: Vec2, my_pos: Vec2, damage: u32)`**：声纹感知与受击瞬间回调。

---

## 4. 自测、压测与 24 人锦标赛命令（Windows PowerShell）

```powershell
# 1. 编译 + 烟雾自检（验证外观、跳伞落地、0 panic）
cargo test --lib survival_plugin_sdk_and_registry_smoke -- --nocapture

# 2. 对战内置强力困难基线 hard_baseline（单排 / 双排 / 四排 × 三图）
$env:SURVIVAL_BOT='<你的bot文件名>'; $env:SURVIVAL_MODE='solo';  $env:SURVIVAL_MAP='delta'; $env:SURVIVAL_SEEDS='4'
cargo test --release --lib survival_bench -- --ignored --nocapture

$env:SURVIVAL_BOT='<你的bot文件名>'; $env:SURVIVAL_MODE='duo';   $env:SURVIVAL_MAP='all';   $env:SURVIVAL_SEEDS='3'
cargo test --release --lib survival_bench -- --ignored --nocapture

$env:SURVIVAL_BOT='<你的bot文件名>'; $env:SURVIVAL_MODE='squad'; $env:SURVIVAL_MAP='all';   $env:SURVIVAL_SEEDS='3'
cargo test --release --lib survival_bench -- --ignored --nocapture

# 3. 所有 bots/survival/ 混战大乱斗排行榜
$env:SURVIVAL_MODE='squad'; $env:SURVIVAL_MAP='all'; $env:SURVIVAL_SEEDS='3'
cargo test --release --lib survival_tournament -- --ignored --nocapture

# 4. 重新编译正式客户端与服务端
cargo build --release --bin lantern-below
cargo build --release --no-default-features --features server --bin lantern-server
```

**性能硬指标**：24 人满编 + 20 卫兵完整单帧平均耗时建议保持在 `<= 3000 µs`（单 Bot 平均 `<= 120 µs/tick`），严禁在 `drive_ground` 中做 384×384 全图 BFS（请使用 `survival_astar(..., 600..1000)` + 路径缓存）。
