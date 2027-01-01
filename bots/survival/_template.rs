//! Starter template for a pluggable *Lantern Below* Survival Battle Royale Bot.
//!
//! Copy this file to `bots/survival/<your_bot_name>.rs` (NOT starting with `_`),
//! customize `profile()` (including your chosen `HeroSkin` avatar!) and `SurvivalBotController`,
//! then run `cargo build --release` — `build.rs` auto-discovers it with ZERO engine edits!

use crate::bots::survival_sdk::*;

/// Declare your bot's in-game name & avatar (`HeroSkin`).
/// Available skins:
/// - `HeroSkin::Default`     (DeepSeek / 原版女仆)
/// - `HeroSkin::GeminiBig`   (Gemini / 霓虹)
/// - `HeroSkin::GeminiSmall` (Gemini / 氢)
/// - `HeroSkin::GptAstra`    (GPT / 星芒)
/// - `HeroSkin::MiniMax`     (MiniMax / 鹿角)
pub(crate) fn profile() -> SurvivalBotProfile {
    SurvivalBotProfile {
        display_name: "Template",
        skin: HeroSkin::GptAstra,
        author: "YourName",
        tagline: "Starter Battle Royale template",
    }
}

pub(crate) fn factory(ctx: SurvivalBotContext) -> Box<dyn SurvivalBotController> {
    Box::new(TemplateSurvivalBot::new(ctx))
}

struct TemplateSurvivalBot {
    ctx: SurvivalBotContext,
    route: Vec<IVec2>,
    goal: Option<IVec2>,
    repath_timer: f32,
    heard: Option<(Vec2, f32)>,
    tap_phase: bool,
}

impl TemplateSurvivalBot {
    fn new(ctx: SurvivalBotContext) -> Self {
        Self {
            ctx,
            route: Vec::new(),
            goal: None,
            repath_timer: 0.0,
            heard: None,
            tap_phase: false,
        }
    }
}

impl SurvivalBotController for TemplateSurvivalBot {
    fn sdk_version(&self) -> u32 {
        SURVIVAL_SDK_VERSION
    }

    fn profile(&self) -> SurvivalBotProfile {
        profile()
    }

    fn plan_drop(&mut self, ctx: &AirliftPlanView<'_>) -> Option<Vec2> {
        // Duo/Squad: land near already-planned squadmates if any!
        if let Some(&ally_pad) = ctx.ally_targets.first() {
            return ctx
                .homes
                .iter()
                .filter(|h| h.pad.distance(ally_pad) <= TILE * 12.0)
                .min_by(|a, b| {
                    a.pad
                        .distance_squared(ally_pad)
                        .total_cmp(&b.pad.distance_squared(ally_pad))
                })
                .map(|h| h.pad);
        }
        // Solo / Squad Leader: pick a reachable house along the flight path.
        let mid = Vec2::from_array(ctx.flight.from).lerp(Vec2::from_array(ctx.flight.to), 0.45);
        ctx.homes
            .iter()
            .min_by(|a, b| {
                a.pad
                    .distance_squared(mid)
                    .total_cmp(&b.pad.distance_squared(mid))
            })
            .map(|h| h.pad)
    }

    fn drive_ground(&mut self, obs: &SurvivalView<'_>) -> SurvivalAction {
        self.repath_timer = (self.repath_timer - obs.dt).max(0.0);
        self.tap_phase = !self.tap_phase;
        if let Some((_, ttl)) = &mut self.heard {
            *ttl -= obs.dt;
            if *ttl <= 0.0 {
                self.heard = None;
            }
        }

        let mut act = SurvivalAction {
            auto_loot: obs.visible_enemies.is_empty(),
            ..Default::default()
        };

        // 1. Heal or boost safely when out of immediate combat.
        if !obs.burning && obs.visible_enemies.is_empty() && obs.using_med.is_none() {
            if obs.hp < obs.max_hp * 0.68 {
                if obs.med_count(Medicine::Kit) > 0 && obs.hp < 50.0 {
                    act.use_med = Some(Medicine::Kit);
                    return act;
                } else if obs.med_count(Medicine::Bandage) > 0 {
                    act.use_med = Some(Medicine::Bandage);
                    return act;
                }
            } else if obs.boost < 6_000 && obs.med_count(Medicine::Drink) > 0 {
                act.use_med = Some(Medicine::Drink);
                return act;
            }
        }

        // 2. Engage nearest visible enemy with ballistic lead + broadcast squad radio!
        if let Some(enemy) = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }) {
            let speed = obs
                .active_weapon
                .map(|w| weapon_spec(w).projectile_speed.max(350.0))
                .unwrap_or(900.0);
            let dist = obs.pos.distance(enemy.pos);
            let lead = enemy.pos + enemy.vel * (dist / speed).clamp(0.0, 0.45);
            let aim = (lead - obs.pos).normalize_or_zero();
            act.input.aim = aim;
            act.input.ads = dist > 110.0;
            act.radio = Some(SquadRadio {
                sender: obs.slot,
                tag: 1,
                target_slot: Some(enemy.slot),
                p0: enemy.pos,
                p1: enemy.vel,
            });
            if obs.has_loaded_firearm() {
                if obs.mag_rounds.is_some_and(|(r, _)| r == 0) {
                    act.input.reload = true;
                    act.input.movement = -aim;
                } else {
                    let is_auto = obs
                        .active_weapon
                        .is_some_and(|w| weapon_spec(w).is_automatic);
                    act.input.held = is_auto || self.tap_phase;
                    act.input.pressed = is_auto || self.tap_phase;
                    act.input.movement = aim.perp() * if self.ctx.slot % 2 == 0 { 0.8 } else { -0.8 };
                }
            } else {
                act.input.movement = -aim;
                act.input.run = true;
            }
            return act;
        }

        // 3. Move to safe zone or nearest house door using bounded A* + auto-open doors.
        let goal_world = if obs.pos.distance(obs.zone.target) > (obs.zone.next_radius - 64.0).max(32.0)
        {
            obs.zone.target
        } else if !obs.has_loaded_firearm() {
            obs.homes
                .iter()
                .min_by(|a, b| {
                    a.door
                        .distance_squared(obs.pos)
                        .total_cmp(&b.door.distance_squared(obs.pos))
                })
                .map_or(obs.zone.target, |h| h.home)
        } else {
            obs.squad_inbox
                .first()
                .map(|r| r.p0)
                .or_else(|| self.heard.map(|(p, _)| p))
                .unwrap_or(obs.zone.target)
        };

        let goal_cell = cell(goal_world);
        if self.goal != Some(goal_cell) || (self.route.is_empty() && self.repath_timer <= 0.0) {
            self.goal = Some(goal_cell);
            self.route = survival_astar(obs.board, cell(obs.pos), goal_cell, 800);
            self.repath_timer = 0.7;
        }
        while self
            .route
            .last()
            .is_some_and(|&t| center(t).distance(obs.pos) < 10.0)
        {
            self.route.pop();
        }
        if let Some(&next_t) = self.route.last() {
            if obs.board.material_is(next_t, b'd')
                && obs.board.wall(next_t)
                && center(next_t).distance(obs.pos) <= 43.0
            {
                act.toggle_door = Some(next_t);
            }
            let dir = (center(next_t) - obs.pos).normalize_or_zero();
            act.input.movement = dir;
            act.input.aim = dir;
            act.input.run = !obs.in_shallow_water;
        }
        act
    }

    fn on_sound(&mut self, event: SoundEvent, _my_pos: Vec2) {
        self.heard = Some((event.pos, 4.5));
    }

    fn on_hit(&mut self, from_dir: Vec2, my_pos: Vec2, _damage: u32) {
        if let Some(d) = from_dir.try_normalize() {
            self.heard = Some((my_pos - d * 180.0, 5.0));
        }
    }
}
