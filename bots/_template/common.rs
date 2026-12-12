use crate::bots::sdk::*;

pub(crate) const SDK_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModeKind {
    Elim,
    Loot,
    Loadout,
}

/// Forward-compatible weapon scoring: uses `weapon_spec(kind)` properties rather than hardcoding
/// `WeaponKind` enum variants, so adding new guns in later versions automatically works.
pub(crate) fn pick_best_weapon(board: &Board, available: &[WeaponKind], fallback: WeaponKind) -> WeaponKind {
    let density = board.density() as f32 / 100.0;
    available
        .iter()
        .copied()
        .max_by(|&a, &b| {
            let sa = score_spec(weapon_spec(a), density);
            let sb = score_spec(weapon_spec(b), density);
            sa.total_cmp(&sb)
        })
        .unwrap_or(fallback)
}

fn score_spec(spec: WeaponSpec, density: f32) -> f32 {
    if spec.is_melee {
        return -10.0;
    }
    spec.estimated_dps
        + (spec.range / 360.0).min(1.3) * 3.0
        + if spec.pellets > 1 { density * 4.0 } else { 0.0 }
        + if spec.is_automatic { 1.5 } else { 0.0 }
        - spec.reload_time * 0.5
}

pub(crate) struct StarterBot {
    pub mode: ModeKind,
    pub spawn: Vec2,
}

impl StarterBot {
    pub fn new(ctx: BotContext, mode: ModeKind) -> Self {
        Self {
            mode,
            spawn: ctx.spawn,
        }
    }
}

impl BotController for StarterBot {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    // Replace `<platform>-<ai>-<version>` with your exact folder name under `bots/`
    // (e.g. "workbody-deepseek-v1/elim", "DSH-deepseek-1/elim", "antigravity-gemini-4-hydrogen/elim").
    fn name(&self) -> &'static str {
        match self.mode {
            ModeKind::Elim => "template/elim",
            ModeKind::Loot => "template/loot",
            ModeKind::Loadout => "template/loadout",
        }
    }

    fn choose_initial_weapon(
        &self,
        board: &Board,
        _mode: MatchMode,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        pick_best_weapon(board, available, fallback)
    }

    fn choose_initial_throwable(&self, _board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        match mode {
            MatchMode::Elimination => Some(GrenadeKind::Smoke),
            MatchMode::LoadoutDeathmatch => Some(GrenadeKind::Frag),
            MatchMode::LootDeathmatch => None,
        }
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.spawn = spawn;
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        let mut input = BotInput::default();

        // 1. Loot nearby crate or ground upgrade (weapons / armor / throwables).
        if obs
            .visible_drops
            .iter()
            .any(|d| obs.pos.distance(d.pos) <= INTERACT_RADIUS)
            || (weapon_spec(obs.weapon_kind).is_melee
                && obs
                    .visible_crates
                    .iter()
                    .any(|c| obs.pos.distance(c.pos) <= INTERACT_RADIUS))
        {
            input.interact = true;
        }

        // 2. Engage nearest visible enemy inside our fair 120° FOV + 480x270 monitor window.
        if let Some(enemy) = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }) {
            let to_enemy = enemy.pos - obs.pos;
            let dist = to_enemy.length();
            let dir = to_enemy.normalize_or_zero();
            let firing = has_los(obs.board, obs.pos, enemy.pos, obs.lift > 0.0)
                && dist <= obs.range
                && obs.facing.dot(dir) > 0.85;

            input.movement = if dist > obs.range * 0.75 { dir } else { Vec2::ZERO };
            input.aim = dir;
            input.held = firing;
            input.pressed = firing;
            input.ads = dist > 110.0;
            input.reload = obs.ammo.is_some_and(|(r, _)| r == 0);
            if let Some((GrenadeKind::Frag, _)) = obs.throwable
                && obs.grenade_cooldown <= 0.0
                && (70.0..=MAX_THROW_RANGE).contains(&dist)
            {
                input.throw_grenade = Some(GrenadeThrow {
                    kind: GrenadeKind::Frag,
                    target: enemy.pos,
                    fuse: Some(0.9),
                });
            }
            return input;
        }

        // 3. Navigate toward arena center or crates; track scoreboard standing via `obs.standing`.
        let goal_world = if self.mode == ModeKind::Loot && !obs.visible_crates.is_empty() {
            obs.visible_crates[0].pos
        } else {
            Vec2::splat(obs.board.size() * 0.5)
        };
        let step_dir = next_step_tile(obs.board, cell(obs.pos), cell(goal_world))
            .map(|t| (center(t) - obs.pos).normalize_or_zero())
            .unwrap_or(obs.facing);
        input.movement = step_dir;
        input.aim = if step_dir != Vec2::ZERO {
            step_dir
        } else {
            obs.facing
        };
        input.run = obs.standing.rank > 1 || self.mode != ModeKind::Elim;
        input.reload = obs.ammo.is_some_and(|(r, cap)| r < cap / 2);
        input
    }
}
