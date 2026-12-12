//! Minimal starter skeleton for AI agents writing a new bot.
//!
//! Zero-conflict per-mode drop-in directories (`build.rs` auto-discovers every `*.rs` file):
//! - `src/bots/agents/elim/<your_bot>.rs`    → 生存模式（1条命大混战）
//! - `src/bots/agents/loot/<your_bot>.rs`    → 空投模式（拾取/抢空投抢排名）
//! - `src/bots/agents/loadout/<your_bot>.rs` → 团竞模式（自选配装/击杀竞赛）
//! - `src/bots/agents/<your_bot>.rs`         → 全模式通用
//!
//! Requirements & key APIs:
//! - Keep `use crate::bots::sdk::*;` and top-level `pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController>`.
//! - Track scoreboard rank via `obs.standing` (`mode`, `rank`, `total_fighters`, `alive_fighters`, `kills`, `leader_kills`, `total_kills`, `target_kills`).
//! - Optional loadout/combat features:
//!   - `choose_initial_weapon`: pick preferred starting gun (`Elimination` / `LoadoutDeathmatch`).
//!   - `choose_initial_throwable`: optionally bring 1 starting `Frag`/`Smoke`/`Incendiary`.
//!   - `BotInput { interact: true, .. }`: loot nearby crates & ground weapons/armor/throwables.
//!   - `BotInput { switch_slot: Some(SLOT_PRIMARY_2), .. }`: swap carried guns in `obs.loadout_slots`.
//!   - `BotInput { throw_grenade: Some(GrenadeThrow { kind, target, fuse }), .. }`: throw grenades.
//! - Evaluate against all bots in that mode:
//!   `$env:BOT_MODE='elim'; $env:BOT_FORMAT='ffa'; cargo test --release -- bot_tournament --ignored --nocapture`

use crate::bots::sdk::*;

pub(crate) struct TemplateBot {
    spawn: Vec2,
    explore_phase: f32,
}

impl TemplateBot {
    pub fn new(ctx: BotContext) -> Self {
        Self {
            spawn: ctx.spawn,
            explore_phase: (ctx.id as f32) * 1.1,
        }
    }

    pub fn factory(ctx: BotContext) -> Box<dyn BotController> {
        Box::new(Self::new(ctx))
    }
}

/// Top-level `factory` signature required for `src/bots/agents/<your_bot>.rs` auto-discovery.
#[allow(dead_code)]
pub(crate) fn factory(ctx: BotContext) -> Box<dyn BotController> {
    TemplateBot::factory(ctx)
}

impl BotController for TemplateBot {
    fn name(&self) -> &'static str {
        "template"
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.spawn = spawn;
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        // 1. Acquire nearest visible enemy inside our 120° FOV + 480x270 monitor window.
        if let Some(enemy) = obs
            .visible_enemies
            .iter()
            .min_by(|a, b| a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos)))
        {
            let to_enemy = enemy.pos - obs.pos;
            let dist = to_enemy.length();
            let dir = to_enemy.normalize_or_zero();
            let firing = has_los(obs.board, obs.pos, enemy.pos, obs.lift > 0.0)
                && dist <= obs.range
                && obs.facing.dot(dir) > 0.85;

            return BotInput {
                movement: if dist > obs.range * 0.75 { dir } else { Vec2::ZERO },
                aim: dir,
                held: firing,
                pressed: firing,
                ads: dist > 110.0,
                reload: obs.ammo.is_some_and(|(r, _)| r == 0),
                ..BotInput::default()
            };
        }

        // 2. Otherwise wander gently using BFS/ray helpers (replace with real tactical policy).
        let center_world = Vec2::splat(obs.board.size() * 0.5);
        let target_tile = cell(center_world);
        let step_dir = next_step_tile(obs.board, cell(obs.pos), target_tile)
            .map(|t| (center(t) - obs.pos).normalize_or_zero())
            .unwrap_or_else(|| {
                let a = obs.time * 0.8 + self.explore_phase;
                vec2(a.cos(), a.sin())
            });

        BotInput {
            movement: step_dir,
            aim: if step_dir != Vec2::ZERO {
                step_dir
            } else {
                obs.facing
            },
            run: true,
            reload: obs.ammo.is_some_and(|(r, cap)| r < cap / 2),
            ..BotInput::default()
        }
    }
}
