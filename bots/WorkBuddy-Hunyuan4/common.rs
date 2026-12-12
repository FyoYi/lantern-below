//! WorkBuddy-Hunyuan4 — shared tactical layer for all three modes.
//!
//! v2 (new engine / team-deathmatch rules):
//!  * Built-in Hard `BotBrain` still owns aiming, fire control, cover peeking,
//!    hazard dodging and base navigation. This layer adds the decisions it does
//!    not make: data-driven weapon valuation, active loot acquisition, multi-slot
//!    swapping, cooked grenades, mode tempo, and full team coordination.
//!  * Performance contract: NO per-frame `bfs_distances()` / `board.distances()`
//!    and no per-frame heap allocation. Pathfinding distance fields are cached in
//!    the bot and recomputed only when the goal tile or `board_version` changes.
//!    Every hot-path scan is bounded by the size of the observed slices.
//!  * Forward compatibility: all weapon decisions use `weapon_spec(kind)` /
//!    `available_weapon_specs()`. No exhaustive `match` on `WeaponKind`.
//!  * Tuning: `HY_*` env vars override the defaults, used by `weights/ab_sweep.py`.

use crate::bots::sdk::*;

pub(crate) const SDK_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModeKind {
    Elim,
    Loot,
    Loadout,
}

fn env_f32(key: &str, default: f32) -> f32 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn env_u8(key: &str, default: u8) -> u8 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse::<u8>().ok())
        .unwrap_or(default)
}

fn env_on(key: &str, default: bool) -> bool {
    std::env::var(key)
        .ok()
        .map(|v| {
            !matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "no" | "off"
            )
        })
        .unwrap_or(default)
}

/// All tunable coefficients, loaded once per match from the environment.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Params {
    // --- weapon value function ---
    pub eff_dps_w: f32,
    pub dps_w: f32,
    pub dmg_w: f32,
    pub oneshot_w: f32,
    pub range_w: f32,
    pub cap_w: f32,
    pub move_w: f32,
    pub reload_w: f32,
    pub spread_w: f32,
    /// Penalty for unusable hip-fire spread (sniper: 18.3deg vs crossbow: 1.45deg).
    pub hip_spread_w: f32,
    /// Penalty for slow trigger cadence between shots.
    pub interval_w: f32,
    pub auto_w: f32,
    pub pellet_w: f32,
    pub proj_speed_w: f32,
    /// Crowded arenas (side >= 44) reward sustained output over one-shot burst.
    pub crowd_eff_dps_w: f32,
    pub crowd_dmg_cut: f32,
    /// Elimination is one-life: a long-range one-shot peek beats sustained fire,
    /// so the crowd shift is scaled down for it (0.0 = keep the burst value
    /// function). 50-seed FFA: applying the full crowd shift to elim dropped
    /// 53.3 -> 38.7 while lifting loadout 65.1 -> 77.3.
    pub elim_crowd_scale: f32,
    // --- mode / arena adaptation ---
    pub elim_range_w: f32,
    pub elim_burst_w: f32,
    pub elim_spread_w: f32,
    pub brawl_range_w: f32,
    pub brawl_burst_w: f32,
    /// `board.side()` above this is a crowded arena (new tiers: 32/44/56/68/80).
    pub brawl_side: u8,
    pub elim_passive_alive: u8,
    pub elim_passive_time: f32,
    pub elim_passive_range: f32,
    // --- loot / swapping / grenades ---
    pub swap_margin: f32,
    pub crate_seek: bool,
    pub loot_crate_seek: bool,
    pub crate_radius: f32,
    pub crate_greedy: bool,
    pub drop_radius: f32,
    pub loot_allow_throwables: bool,
    pub frag_lead: f32,
    pub frag_min: f32,
    pub frag_fuse_add: f32,
    pub smoke_hp: f32,
    pub elim_throw: u8,
    pub elim_throw_brawl: u8,
    pub loadout_throw: u8,
    pub throw_probe: u8,
    pub aggro_run: bool,
    pub sound_rush: bool,
    pub elim_stealth: bool,
    /// 255 = data-driven choice; otherwise force `available[idx % len]`.
    pub pick_index: u8,
    // --- team rules ---
    pub throw_ally_r: f32,
    pub fire_ally_r: f32,
    pub block_avoid: f32,
    pub team_spacing: f32,
    pub team_cohesion: f32,
    pub tdm_diversity_w: f32,
    pub tdm_dup_penalty: f32,
    pub opening_range_w: f32,
    pub opening_ally_w: f32,
    pub radio: bool,
    pub share_gear: bool,
    pub focus_fire: bool,
    pub smart_shop: bool,
}

impl Params {
    pub fn load() -> Self {
        Self {
            // Sustained DPS (magazine cycle incl. reload) is the honest metric;
            // `estimated_dps` ignores reload/attenuation and is deliberately tiny.
            // 50-seed knob sweep: high sustained-DPS weight was net negative,
            // high spread / range weights were net positive in Loadout.
            eff_dps_w: env_f32("HY_EFF_DPS_W", 0.05),
            dps_w: env_f32("HY_DPS_W", 0.02),
            dmg_w: env_f32("HY_DMG_W", 0.42),
            oneshot_w: env_f32("HY_ONESHOT_W", 2.0),
            range_w: env_f32("HY_RANGE_W", 5.5),
            cap_w: env_f32("HY_CAP_W", 1.3),
            move_w: env_f32("HY_MOVE_W", 1.6),
            reload_w: env_f32("HY_RELOAD_W", 1.0),
            spread_w: env_f32("HY_SPREAD_W", 1.0),
            hip_spread_w: env_f32("HY_HIP_SPREAD_W", 0.35),
            interval_w: env_f32("HY_INTERVAL_W", 0.0),
            auto_w: env_f32("HY_AUTO_W", 2.0),
            pellet_w: env_f32("HY_PELLET_W", 4.0),
            proj_speed_w: env_f32("HY_PROJ_SPEED_W", 0.0),
            // FFA weapon sweep on 44x44: SMG scored 71.1 vs Rifle 45.0 and
            // Crossbow 61.1, while the 32x32 duel prefers Crossbow. Shift the
            // value function from burst to sustained DPS as the arena grows.
            // 50-seed FFA crowd sweep: 0.42 -> loadout 65.1, 0.90 -> 77.3,
            // 1.60 -> 78.2; 1.20 sits on the plateau without over-fitting.
            crowd_eff_dps_w: env_f32("HY_CROWD_EFF_DPS_W", 1.20),
            crowd_dmg_cut: env_f32("HY_CROWD_DMG_CUT", 0.18),
            elim_crowd_scale: env_f32("HY_ELIM_CROWD_SCALE", 0.0),
            elim_range_w: env_f32("HY_ELIM_RANGE_W", 1.4),
            elim_burst_w: env_f32("HY_ELIM_BURST_W", 0.10),
            elim_spread_w: env_f32("HY_ELIM_SPREAD_W", 0.14),
            brawl_range_w: env_f32("HY_BRAWL_RANGE_W", 1.4),
            brawl_burst_w: env_f32("HY_BRAWL_BURST_W", 0.10),
            brawl_side: env_u8("HY_BRAWL_SIDE", 32),
            elim_passive_alive: env_u8("HY_ELIM_PASSIVE_ALIVE", 0),
            elim_passive_time: env_f32("HY_ELIM_PASSIVE_TIME", 45.0),
            elim_passive_range: env_f32("HY_ELIM_PASSIVE_RANGE", 220.0),
            swap_margin: env_f32("HY_SWAP_MARGIN", 4.0),
            crate_seek: env_on("HY_CRATE_SEEK", true),
            loot_crate_seek: env_on("HY_LOOT_CRATE_SEEK", false),
            crate_radius: env_f32("HY_CRATE_RADIUS", 230.0),
            crate_greedy: env_on("HY_CRATE_GREEDY", false),
            drop_radius: env_f32("HY_DROP_RADIUS", 180.0),
            // The old "preference rewrites the crate pool" exploit is gone in
            // this engine (`roll_crate_item()` is now global); this now only
            // controls whether we pick throwables up off the ground.
            loot_allow_throwables: env_on("HY_LOOT_ALLOW_THROWABLES", true),
            frag_lead: env_f32("HY_FRAG_LEAD", 0.15),
            frag_min: env_f32("HY_FRAG_MIN", 82.0),
            frag_fuse_add: env_f32("HY_FRAG_FUSE_ADD", 0.12),
            smoke_hp: env_f32("HY_SMOKE_HP", 7.4),
            // 80-seed throwable sweep: Frag beats Incendiary 38.8% vs 26.2%
            // in Loadout and 46.9% vs 40.0% in Elimination.
            elim_throw: env_u8("HY_ELIM_THROW", 0),
            elim_throw_brawl: env_u8("HY_ELIM_THROW_BRAWL", 0),
            loadout_throw: env_u8("HY_LOADOUT_THROW", 0),
            throw_probe: env_u8("HY_THROW_PROBE", 255),
            aggro_run: env_on("HY_AGGRO_RUN", false),
            sound_rush: env_on("HY_SOUND_RUSH", true),
            elim_stealth: env_on("HY_ELIM_STEALTH", true),
            pick_index: env_u8("HY_PICK_INDEX", 255),
            throw_ally_r: env_f32("HY_THROW_ALLY_R", 24.0),
            fire_ally_r: env_f32("HY_FIRE_ALLY_R", 8.0),
            block_avoid: env_f32("HY_BLOCK_AVOID", 0.9),
            team_spacing: env_f32("HY_TEAM_SPACING", 42.0),
            team_cohesion: env_f32("HY_TEAM_COHESION", 175.0),
            tdm_diversity_w: env_f32("HY_TDM_DIVERSITY_W", 1.6),
            tdm_dup_penalty: env_f32("HY_TDM_DUP_PENALTY", 0.75),
            opening_range_w: env_f32("HY_OPENING_RANGE_W", 1.6),
            opening_ally_w: env_f32("HY_OPENING_ALLY_W", 0.30),
            radio: env_on("HY_RADIO", true),
            share_gear: env_on("HY_SHARE_GEAR", true),
            focus_fire: env_on("HY_FOCUS_FIRE", true),
            smart_shop: env_on("HY_SMART_SHOP", true),
        }
    }
}

/// `estimated_dps` in the SDK is `damage / fire_interval`: it ignores magazine
/// size, reload and attenuation. A 1-round crossbow shows 77 DPS but actually
/// sustains ~13. This is the number our value function uses instead.
pub(crate) fn sustained_dps(spec: WeaponSpec) -> f32 {
    if spec.is_melee || spec.capacity == 0 {
        return spec.estimated_dps;
    }
    let cap = f32::from(spec.capacity);
    let cycle = (spec.fire_interval * cap + spec.reload_time).max(0.08);
    spec.damage_per_shot * cap / cycle
}

/// Version-stable weapon valuation. `arena_side` lets the same function serve
/// 32x32 duel maps and 80x80 squad maps without hardcoding a weapon enum.
pub(crate) fn score_weapon(
    spec: WeaponSpec,
    density: f32,
    target_dist: Option<f32>,
    mode: ModeKind,
    p: &Params,
    arena_side: f32,
) -> f32 {
    if spec.is_melee {
        let reach = match target_dist {
            Some(d) if d <= spec.range + 8.0 => 3.0,
            _ => -18.0,
        };
        return spec.damage_per_shot * 0.4 + reach;
    }

    let scale = (arena_side / 32.0).clamp(1.0, 2.5);
    // side 32 (duel) -> 0.0, side 44+ (FFA / squad) -> 1.0.
    let crowd = ((arena_side - 36.0) / 8.0).clamp(0.0, 1.0);
    // One-life Elimination keeps the burst-oriented valuation; respawn modes
    // (Loot / Loadout) want sustained output in crowded arenas.
    let shift = crowd
        * match mode {
            ModeKind::Elim => p.elim_crowd_scale,
            ModeKind::Loot | ModeKind::Loadout => 1.0,
        };
    let eff_w = p.eff_dps_w + shift * p.crowd_eff_dps_w;
    let dmg_w = (p.dmg_w - shift * p.crowd_dmg_cut).max(0.0);
    let cap = f32::from(spec.capacity.max(1));
    let mut s = sustained_dps(spec) * eff_w
        + spec.estimated_dps * p.dps_w
        + spec.damage_per_shot * dmg_w
        + (spec.range / (360.0 * scale)).clamp(0.25, 1.60) * p.range_w
        + if spec.is_automatic { p.auto_w } else { 0.5 }
        + (cap / 14.0).clamp(0.20, 2.10) * p.cap_w
        + spec.move_scale * p.move_w
        - spec.reload_time * p.reload_w
        - spec.aim_spread_deg * p.spread_w
        - spec.spread_deg * p.hip_spread_w
        - spec.fire_interval * p.interval_w
        + (spec.projectile_speed / 1400.0).clamp(0.05, 1.2) * p.proj_speed_w;

    // HP is 12: a single hit that removes a full health bar is worth a premium,
    // because the brain only needs one clean peek instead of a sustained trade.
    if spec.damage_per_shot >= 12.0 {
        s += p.oneshot_w;
    }
    if spec.pellets > 1 {
        s += density * p.pellet_w + 1.5;
    }
    if density < 0.24 && spec.range >= 400.0 && spec.aim_spread_deg <= 2.4 {
        s += 2.4;
    }

    match mode {
        ModeKind::Elim => {
            s += (spec.range / (500.0 * scale)).clamp(0.0, 1.6) * p.elim_range_w;
            s += spec.damage_per_shot * p.elim_burst_w;
            s -= spec.spread_deg * p.elim_spread_w;
        }
        ModeKind::Loot | ModeKind::Loadout => {
            if spec.is_automatic || spec.capacity >= 12 {
                s += 1.4;
            }
            s += (1.6 - spec.reload_time).clamp(0.0, 1.2) * 0.6;
        }
    }

    if let Some(d) = target_dist {
        if spec.range + 10.0 < d {
            s -= 20.0;
        } else {
            s += 4.5;
        }
        if d <= 125.0 && (spec.pellets > 1 || spec.is_automatic) {
            s += 3.2;
        } else if d > 220.0 && spec.range >= d + 40.0 && spec.aim_spread_deg <= 2.8 {
            s += 3.4;
        }
    }
    s
}

fn clamp_throw_point(from: Vec2, target: Vec2, min_dist: f32) -> Vec2 {
    let delta = target - from;
    let dist = delta.length();
    if dist < 0.01 {
        from + Vec2::X * min_dist
    } else if dist < min_dist {
        from + delta / dist * min_dist
    } else if dist > MAX_THROW_RANGE {
        from + delta / dist * MAX_THROW_RANGE
    } else {
        target
    }
}

fn throwable_from_index(idx: u8) -> Option<GrenadeKind> {
    let all = GrenadeKind::ALL;
    let i = usize::from(idx);
    (i < all.len()).then(|| all[i])
}

pub(crate) struct HyBot {
    id: usize,
    mode: ModeKind,
    level: Level,
    brain: BotBrain,
    p: Params,
    swap_cooldown: f32,
    last_enemy_pos: Option<Vec2>,
    last_enemy_seen: f32,
    last_sound_pos: Option<(Vec2, f32)>,
    focus_target: Option<(usize, f32)>,
    ally_loot_drop: Option<(Vec2, f32)>,
    active_order: Option<(TeamSignal, Vec2, f32)>,
    last_radio: f32,
    last_share: f32,
    // Cached BFS distance field (stride SIDE=80, 6400 cells). Recomputed only
    // when the goal tile or board version changes — never per frame.
    cached_goal: IVec2,
    cached_board_ver: u32,
    cached_dist: Vec<u16>,
}

impl HyBot {
    pub fn new(ctx: BotContext, mode: ModeKind) -> Self {
        Self {
            id: ctx.id,
            mode,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
            p: Params::load(),
            swap_cooldown: 0.0,
            last_enemy_pos: None,
            last_enemy_seen: -100.0,
            last_sound_pos: None,
            focus_target: None,
            ally_loot_drop: None,
            active_order: None,
            last_radio: -10.0,
            last_share: -10.0,
            cached_goal: ivec2(-1, -1),
            cached_board_ver: u32::MAX,
            cached_dist: vec![u16::MAX; CELLS],
        }
    }

    fn best_weapon_in(&self, board: &Board, available: &[WeaponKind], fallback: WeaponKind) -> WeaponKind {
        if self.p.pick_index != 255 && !available.is_empty() {
            return available[usize::from(self.p.pick_index) % available.len()];
        }
        let density = board.density() as f32 / 100.0;
        let side = board.side() as f32;
        // Crowded one-life brawls reward long-range burst weapons. Derived from
        // weapon_spec only, so newly added firearms are scored automatically.
        let crowded = self.mode == ModeKind::Elim && board.side() > usize::from(self.p.brawl_side);
        let brawl_bonus = |kind: WeaponKind| -> f32 {
            if !crowded {
                return 0.0;
            }
            let s = weapon_spec(kind);
            if s.is_melee {
                return -100.0;
            }
            (s.range / (500.0 * (side / 32.0).clamp(1.0, 2.5))).clamp(0.0, 1.6)
                * self.p.brawl_range_w
                + s.damage_per_shot * self.p.brawl_burst_w
        };
        available
            .iter()
            .copied()
            .max_by(|&a, &b| {
                (score_weapon(weapon_spec(a), density, None, self.mode, &self.p, side)
                    + brawl_bonus(a))
                    .total_cmp(
                        &(score_weapon(weapon_spec(b), density, None, self.mode, &self.p, side)
                            + brawl_bonus(b)),
                    )
            })
            .unwrap_or(fallback)
    }

    fn free_primary(obs: &BotView<'_>) -> bool {
        obs.loadout_slots[SLOT_PRIMARY_1].is_none() || obs.loadout_slots[SLOT_PRIMARY_2].is_none()
    }

    fn drop_is_good(&self, obs: &BotView<'_>, d: &DropInfo, density: f32, side: f32) -> bool {
        if d.ttl < 1.0 {
            return false;
        }
        if d.armor.is_some_and(|a| a.is_upgrade_over(obs.armor)) || d.ammo.is_some() {
            return true;
        }
        if let Some((kind, count)) = d.throwable {
            if count == 0 {
                return false;
            }
            return match obs.throwable {
                None => true,
                Some((held, have)) => held == kind && have < MAX_THROWABLE_STACK,
            };
        }
        if let Some(w) = d.weapon {
            let spec = weapon_spec(w);
            if spec.is_melee {
                return false;
            }
            if !spec.is_sidearm && Self::free_primary(obs) {
                return true;
            }
            let cur = score_weapon(
                weapon_spec(obs.weapon_kind),
                density,
                None,
                self.mode,
                &self.p,
                side,
            );
            return score_weapon(spec, density, None, self.mode, &self.p, side) > cur + 0.6;
        }
        false
    }

    /// Returns (interact_now, detour_goal, slot_to_replace). A `pickup_replace_slot`
    /// is supplied when every slot is occupied so a crate never silently replaces
    /// our best primary with a worse roll.
    fn want_interact(&self, obs: &BotView<'_>, density: f32, side: f32) -> (bool, Option<Vec2>, Option<usize>) {
        let cur = weapon_spec(obs.weapon_kind);
        let want_crate = cur.is_melee
            || cur.is_sidearm
            || Self::free_primary(obs)
            || obs.throwable.is_none()
            || !obs.armor.is_intact()
            || self.p.crate_greedy;

        let near_crate = want_crate
            && obs
                .visible_crates
                .iter()
                .any(|c| obs.pos.distance(c.pos) <= INTERACT_RADIUS);
        let near_drop = obs.visible_drops.iter().any(|d| {
            obs.pos.distance(d.pos) <= INTERACT_RADIUS && self.drop_is_good(obs, d, density, side)
        });

        let detour = if obs.visible_enemies.is_empty() && obs.hp >= 6.2 {
            obs.visible_drops
                .iter()
                .filter(|d| {
                    self.drop_is_good(obs, d, density, side)
                        && obs.pos.distance(d.pos) <= self.p.drop_radius
                })
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
                .map(|d| d.pos)
        } else {
            None
        };

        // Pick the weakest non-active primary as the deliberate replacement target.
        let replace = if !Self::free_primary(obs) {
            (0..SLOT_THROWABLE)
                .filter(|&i| i != obs.active_slot)
                .filter_map(|i| match obs.loadout_slots[i] {
                    Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        ..
                    }) => Some((
                        i,
                        score_weapon(weapon_spec(w), density, None, self.mode, &self.p, side),
                    )),
                    _ => None,
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        } else {
            None
        };
        (near_crate || near_drop, detour, replace)
    }

    /// Cached BFS step toward a world goal. No allocation and no full BFS unless
    /// the goal tile or board version changed (engine budget: 220us/bot/frame).
    fn step_toward(&mut self, obs: &BotView<'_>, from: Vec2, goal: Vec2) -> Vec2 {
        let from_tile = cell(from);
        let goal_tile = cell(goal);
        if from_tile == goal_tile {
            return (goal - from).normalize_or_zero();
        }
        if self.cached_goal != goal_tile
            || self.cached_board_ver != obs.board_version
            || self.cached_dist.len() < CELLS
        {
            if self.cached_dist.len() < CELLS {
                self.cached_dist.resize(CELLS, u16::MAX);
            }
            obs.board.distances_into(goal_tile, &mut self.cached_dist);
            self.cached_goal = goal_tile;
            self.cached_board_ver = obs.board_version;
        }
        let mut best: Option<(u16, IVec2)> = None;
        for d in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
            let n = from_tile + d;
            if obs.board.in_bounds(n) && !obs.board.wall(n) {
                let dist = self.cached_dist[index(n)];
                if dist != u16::MAX && best.is_none_or(|(bd, _)| dist < bd) {
                    best = Some((dist, n));
                }
            }
        }
        best.map_or_else(
            || (goal - from).normalize_or_zero(),
            |(_, t)| (center(t) - from).normalize_or_zero(),
        )
    }

    /// Active crate acquisition. Straight-line ranking (cheap) instead of a
    /// per-frame BFS; navigation itself goes through the cached distance field.
    fn crate_goal(&self, obs: &BotView<'_>) -> Option<Vec2> {
        if !self.p.crate_seek || !obs.visible_enemies.is_empty() {
            return None;
        }
        if self.mode == ModeKind::Loot
            && (!self.p.loot_crate_seek || weapon_spec(obs.weapon_kind).is_melee)
        {
            return None;
        }
        if obs.grenade_threats.iter().any(|t| {
            t.fuse <= 1.6
                && matches!(t.kind, GrenadeKind::Frag | GrenadeKind::Incendiary)
                && obs.pos.distance(t.pos) < t.radius + 26.0
        }) || obs
            .fire_hazards
            .iter()
            .any(|f| f.remaining > 0.0 && obs.pos.distance(f.pos) < f.radius + 20.0)
        {
            return None;
        }
        let want_gear = obs.armor.level.tier() < 3
            || obs.throwable.is_none()
            || Self::free_primary(obs)
            || weapon_spec(obs.weapon_kind).is_melee
            || self.p.crate_greedy;
        if !want_gear {
            return None;
        }
        obs.visible_crates
            .iter()
            .map(|c| c.pos)
            .filter(|pos| obs.pos.distance(*pos) <= self.p.crate_radius)
            .min_by(|a, b| {
                a.distance_squared(obs.pos)
                    .total_cmp(&b.distance_squared(obs.pos))
            })
    }

    fn pick_switch_slot(&self, obs: &BotView<'_>, density: f32, side: f32) -> Option<usize> {
        if self.swap_cooldown > 0.0 || obs.cycling || obs.switch_cooldown > 0.0 {
            return None;
        }
        let cur = weapon_spec(obs.weapon_kind);
        let enemy_dist = obs
            .visible_enemies
            .iter()
            .map(|e| obs.pos.distance(e.pos))
            .min_by(f32::total_cmp);
        let dry_in_fight = enemy_dist.is_some()
            && (obs.ammo.is_some_and(|(r, _)| r == 0) || obs.reloading);

        if cur.is_melee || cur.is_sidearm || dry_in_fight {
            let best = (0..SLOT_THROWABLE)
                .filter(|&i| i != obs.active_slot)
                .filter_map(|i| match obs.loadout_slots[i] {
                    Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        ammo,
                        ..
                    }) => {
                        let s = weapon_spec(w);
                        let has_rounds = s.is_melee || ammo.is_none_or(|r| r > 0);
                        (!s.is_melee && has_rounds).then_some((
                            i,
                            score_weapon(s, density, enemy_dist, self.mode, &self.p, side),
                        ))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = best {
                return Some(i);
            }
        }

        let d = enemy_dist?;
        let active = score_weapon(cur, density, Some(d), self.mode, &self.p, side);
        (0..SLOT_THROWABLE)
            .filter(|&i| i != obs.active_slot)
            .filter_map(|i| match obs.loadout_slots[i] {
                Some(SlotEntry {
                    item: SlotItem::Weapon(w),
                    ammo,
                    ..
                }) => {
                    let s = weapon_spec(w);
                    if s.is_melee || !ammo.is_none_or(|r| r > 0) {
                        return None;
                    }
                    let sc = score_weapon(s, density, Some(d), self.mode, &self.p, side);
                    (sc > active + self.p.swap_margin).then_some((i, sc))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Frag / Incendiary are friendly-fire capable in this engine. Never throw
    /// into a blast radius containing a teammate (or our own feet).
    fn blast_safe(&self, obs: &BotView<'_>, target: Vec2, radius: f32) -> bool {
        let r = radius + self.p.throw_ally_r;
        let r2 = r * r;
        if obs.pos.distance_squared(target) < r2 * 0.55 {
            return false;
        }
        !obs
            .teammates
            .iter()
            .any(|t| t.pos.distance_squared(target) <= r2)
    }

    fn tactical_throw(&self, obs: &BotView<'_>) -> Option<GrenadeThrow> {
        let (kind, count) = obs.throwable?;
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return None;
        }
        let nearest = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        });
        let memory = (obs.time - self.last_enemy_seen <= 2.2)
            .then_some(self.last_enemy_pos)
            .flatten();

        match kind {
            GrenadeKind::Frag => {
                let mut best: Option<(Vec2, f32)> = None;
                for e in obs.visible_enemies.iter().filter(|e| !e.invuln) {
                    let lead = e.pos + e.velocity * self.p.frag_lead;
                    let d = obs.pos.distance(lead);
                    if !(self.p.frag_min..=MAX_THROW_RANGE * 0.98).contains(&d) {
                        continue;
                    }
                    let cluster = obs
                        .visible_enemies
                        .iter()
                        .filter(|o| !o.invuln && o.pos.distance(lead) < FRAG_RADIUS * 1.3)
                        .count() as f32;
                    let value = cluster * 2.2 + (12.0 - e.hp).max(0.0) * 0.32 - d * 0.004;
                    if best.is_none_or(|(_, old)| value > old) {
                        best = Some((lead, value));
                    }
                }
                let target = if let Some((p, _)) = best {
                    p
                } else if let Some(p) = memory {
                    if !(self.p.frag_min + 4.0..=MAX_THROW_RANGE * 0.95)
                        .contains(&obs.pos.distance(p))
                        || obs.hp > 9.0
                    {
                        return None;
                    }
                    p
                } else {
                    return None;
                };
                if !self.blast_safe(obs, target, FRAG_RADIUS) {
                    return None;
                }
                let dist = obs.pos.distance(target);
                let flight = (0.34 + dist / 300.0).clamp(0.38, 0.98);
                Some(GrenadeThrow {
                    kind,
                    target: clamp_throw_point(obs.pos, target, MIN_THROW_RANGE),
                    fuse: Some((flight + self.p.frag_fuse_add).clamp(0.45, FRAG_FUSE)),
                })
            }
            GrenadeKind::Incendiary => {
                let e = nearest.filter(|e| !e.invuln)?;
                let d = obs.pos.distance(e.pos);
                if !(64.0..=MAX_THROW_RANGE * 0.92).contains(&d) || e.hp > 10.5 {
                    return None;
                }
                let target = e.pos + e.velocity * 0.22;
                if !self.blast_safe(obs, target, 66.0 + self.p.fire_ally_r) {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target: clamp_throw_point(obs.pos, target, MIN_THROW_RANGE),
                    fuse: None,
                })
            }
            GrenadeKind::Smoke => {
                let hurt_recently = obs.time - obs.last_hurt < 1.4;
                let under_fire = !obs.incoming_shots.is_empty();
                let escape = obs.hp <= self.p.smoke_hp && (hurt_recently || under_fire);
                let loot_cover = self.mode == ModeKind::Loot
                    && nearest.is_some_and(|e| !e.invuln && obs.pos.distance(e.pos) > 150.0)
                    && !obs.visible_crates.is_empty();
                if !escape && !loot_cover {
                    return None;
                }
                let raw = if escape {
                    let threat = memory
                        .or_else(|| nearest.map(|e| e.pos))
                        .unwrap_or(obs.pos - obs.facing * 50.0);
                    obs.pos + (threat - obs.pos).normalize_or_zero() * 46.0
                } else if let Some(c) = obs.visible_crates.first() {
                    c.pos
                } else {
                    obs.pos + obs.facing * 46.0
                };
                Some(GrenadeThrow {
                    kind,
                    target: clamp_throw_point(obs.pos, raw, MIN_THROW_RANGE),
                    fuse: Some((SMOKE_FUSE * 0.65).max(0.4)),
                })
            }
        }
    }

    fn ingest_team_msg(&mut self, msg: TeamMessage) {
        self.brain.on_team_message(msg);
        match msg.packet.signal {
            TeamSignal::FocusTarget => {
                self.focus_target = msg.packet.target_id.map(|id| (id, msg.time));
            }
            TeamSignal::LootDrop => {
                if let Some(pos) = msg.packet.pos {
                    self.ally_loot_drop = Some((pos, msg.time));
                }
            }
            TeamSignal::NeedBackup
            | TeamSignal::Regroup
            | TeamSignal::PushZone
            | TeamSignal::AssignFlank
            | TeamSignal::AssignSuppress
            | TeamSignal::AssignLoot => {
                let is_for_me =
                    msg.packet.assignee.is_none() || msg.packet.assignee == Some(self.id);
                if is_for_me && let Some(pos) = msg.packet.pos {
                    self.active_order = Some((msg.packet.signal, pos, msg.time));
                }
            }
            _ => {}
        }
    }

    fn radio_packet(&mut self, obs: &BotView<'_>) -> Option<TeamPacket> {
        if !self.p.radio
            || obs.team_state.team_size < 2
            || obs.time - self.last_radio < TEAM_MSG_COOLDOWN
        {
            return None;
        }
        let leader = obs
            .teammates
            .iter()
            .map(|t| t.id)
            .chain(std::iter::once(obs.id))
            .min()
            .unwrap_or(obs.id);
        let enemy = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        });
        let pkt = if obs.hp < 5.0 && enemy.is_some() {
            TeamPacket::quick(TeamSignal::NeedBackup, Some(obs.pos), None)
        } else if let Some(e) = enemy {
            if obs.id == leader {
                TeamPacket::quick(TeamSignal::FocusTarget, Some(e.pos), Some(e.id))
            } else {
                TeamPacket::quick(TeamSignal::EnemySpotted, Some(e.pos), Some(e.id))
            }
        } else if obs
            .teammates
            .iter()
            .any(|t| t.pos.distance(obs.pos) > self.p.team_cohesion * 1.5)
        {
            TeamPacket::quick(TeamSignal::Regroup, Some(obs.pos), None)
        } else {
            return None;
        };
        self.last_radio = obs.time;
        Some(pkt)
    }

    /// Share a strictly better spare primary with an under-equipped teammate,
    /// then ping the exact drop position over the encrypted team radio.
    fn share_gear(&mut self, obs: &BotView<'_>, density: f32, side: f32) -> Option<BotDropAction> {
        if !self.p.share_gear
            || obs.teammates.is_empty()
            || !obs.visible_enemies.is_empty()
            || obs.hp < 6.5
            || obs.time - self.last_share < 4.5
        {
            return None;
        }
        let mut spare: Option<(usize, f32)> = None;
        for i in 0..SLOT_THROWABLE {
            if i == obs.active_slot {
                continue;
            }
            if let Some(SlotEntry {
                item: SlotItem::Weapon(w),
                ..
            }) = obs.loadout_slots[i]
            {
                let spec = weapon_spec(w);
                if !spec.is_melee && !spec.is_sidearm {
                    let sc = score_weapon(spec, density, None, self.mode, &self.p, side);
                    if spare.is_none_or(|(_, best)| sc > best) {
                        spare = Some((i, sc));
                    }
                }
            }
        }
        let (slot, sc) = spare?;
        let needy = obs.teammates.iter().any(|t| {
            t.pos.distance(obs.pos) <= 54.0
                && sc
                    > score_weapon(weapon_spec(t.weapon), density, None, self.mode, &self.p, side)
                        + 1.4
        });
        if !needy {
            return None;
        }
        self.last_share = obs.time;
        Some(BotDropAction::Slot(slot))
    }
}

impl BotController for HyBot {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn allows_throwables(&self) -> bool {
        if self.mode == ModeKind::Loot {
            self.p.loot_allow_throwables
        } else {
            true
        }
    }

    fn name(&self) -> &'static str {
        match self.mode {
            ModeKind::Elim => "WorkBuddy-Hunyuan4/elim",
            ModeKind::Loot => "WorkBuddy-Hunyuan4/loot",
            ModeKind::Loadout => "WorkBuddy-Hunyuan4/loadout",
        }
    }

    fn choose_initial_weapon(
        &self,
        board: &Board,
        _mode: MatchMode,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        self.best_weapon_in(board, available, fallback)
    }

    fn choose_initial_throwable(&self, board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        if self.p.throw_probe != 255 {
            return throwable_from_index(self.p.throw_probe);
        }
        match mode {
            MatchMode::Elimination => {
                let idx = if board.side() <= usize::from(self.p.brawl_side) {
                    self.p.elim_throw
                } else {
                    self.p.elim_throw_brawl
                };
                throwable_from_index(idx)
            }
            MatchMode::LoadoutDeathmatch => throwable_from_index(self.p.loadout_throw),
            MatchMode::LootDeathmatch => None,
        }
    }

    fn choose_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        self.best_weapon_in(board, &skirmish_weapons(), fallback)
    }

    /// Strictly honour the 2-life weapon lockout: score only `unlocked` and
    /// add a class-diversity bonus so a squad does not all queue the same gun.
    fn choose_tdm_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        unlocked: &[WeaponKind],
        teammate_weapons: &[WeaponKind],
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let density = board.density() as f32 / 100.0;
        let side = board.side() as f32;
        let rate = |w: WeaponKind| -> f32 {
            let s = weapon_spec(w);
            let base = score_weapon(s, density, None, self.mode, &self.p, side);
            let dup = teammate_weapons
                .iter()
                .filter(|&&tw| weapon_class(tw) == s.class)
                .count();
            base + if dup == 0 {
                self.p.tdm_diversity_w
            } else {
                -(dup as f32) * self.p.tdm_dup_penalty
            }
        };
        unlocked
            .iter()
            .copied()
            .max_by(|&a, &b| rate(a).total_cmp(&rate(b)))
            .unwrap_or(fallback)
    }

    fn choose_respawn_throwable(
        &self,
        board: &Board,
        _mode: MatchMode,
        _fallback: GrenadeKind,
    ) -> GrenadeKind {
        if self.p.throw_probe != 255 {
            return throwable_from_index(self.p.throw_probe).unwrap_or(GrenadeKind::Frag);
        }
        let d = board.density();
        if d <= 18 {
            GrenadeKind::Smoke
        } else if d >= 28 {
            GrenadeKind::Incendiary
        } else {
            GrenadeKind::Frag
        }
    }

    /// 15s pre-match deployment: prefer covered tiles, push long guns outward
    /// and short guns inward, and keep squad members within mutual support
    /// range without stacking on the exact same spawn point.
    fn choose_opening_spawn_point(
        &mut self,
        board: &Board,
        spawn_points: &[IVec2],
        ally_choices: &[usize],
        weapon: WeaponKind,
    ) -> usize {
        if spawn_points.is_empty() {
            return 0;
        }
        let side = board.side() as f32;
        let center = side * 0.5;
        let max_dist = (center * std::f32::consts::SQRT_2).max(1.0);
        let spec = weapon_spec(weapon);
        let long_gun = (spec.range / 600.0).clamp(0.2, 1.6);
        let mut best = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, &tile) in spawn_points.iter().enumerate() {
            let mut cover = 0i32;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let n = tile + ivec2(dx, dy);
                    if !board.in_bounds(n) || board.wall(n) {
                        cover += 1;
                    }
                }
            }
            let p = vec2(tile.x as f32 + 0.5, tile.y as f32 + 0.5);
            let dist_frac = ((p - Vec2::splat(center)).length() / max_dist).clamp(0.0, 1.0);
            let range_pref = if spec.is_melee {
                (1.0 - dist_frac) * 2.0
            } else {
                (dist_frac - 0.45) * long_gun * self.p.opening_range_w
            };
            let mut ally_bonus = 0.0f32;
            for &j in ally_choices {
                if let Some(&q) = spawn_points.get(j) {
                    let d = (p - vec2(q.x as f32 + 0.5, q.y as f32 + 0.5)).length() * TILE;
                    let gather = (220.0 - d).max(0.0) * self.p.opening_ally_w * 0.25;
                    let stack = if j == idx { -6.0 } else { 0.0 };
                    ally_bonus += gather + stack;
                }
            }
            let score = (cover as f32).min(4.0) * 0.8 + range_pref + ally_bonus;
            if score > best_score {
                best_score = score;
                best = idx;
            }
        }
        best
    }

    fn choose_shop_purchases(
        &mut self,
        board: &Board,
        shop: ShopSnapshot,
    ) -> Option<Vec<ShopItem>> {
        if !self.p.smart_shop {
            return None;
        }
        let mut gold = shop.gold;
        let mut buys = Vec::new();
        let mut cur = shop.owned_weapon;
        let density = board.density() as f32 / 100.0;
        let side = board.side() as f32;

        if weapon_spec(cur).is_melee || weapon_spec(cur).is_sidearm {
            let mut best: Option<(f32, u32, WeaponKind)> = None;
            for spec in available_weapon_specs() {
                if spec.is_sidearm || spec.is_melee {
                    continue;
                }
                let price = shop_price(ShopItem::Weapon(spec.kind));
                if price == 0 || price > gold {
                    continue;
                }
                let sc = score_weapon(spec, density, None, self.mode, &self.p, side);
                if best.is_none_or(|(bs, _, _)| sc > bs) {
                    best = Some((sc, price, spec.kind));
                }
            }
            if let Some((_, price, kind)) = best {
                gold -= price;
                cur = kind;
                buys.push(ShopItem::Weapon(kind));
            }
        }
        for lv in [ArmorLevel::Lv3, ArmorLevel::Lv2, ArmorLevel::Lv1] {
            if lv.tier() > shop.pending_armor.tier() {
                let price = shop_price(ShopItem::Armor(lv));
                if price > 0 && price <= gold {
                    gold -= price;
                    buys.push(ShopItem::Armor(lv));
                    break;
                }
            }
        }
        if shop.pending_throwable.is_none() {
            let order = [
                throwable_from_index(self.p.loadout_throw).unwrap_or(GrenadeKind::Frag),
                GrenadeKind::Frag,
                GrenadeKind::Smoke,
                GrenadeKind::Incendiary,
            ];
            for g in order {
                let price = shop_price(ShopItem::Throwable(g));
                if price > 0 && price <= gold {
                    gold -= price;
                    buys.push(ShopItem::Throwable(g));
                    break;
                }
            }
        }
        if AmmoCaliber::for_weapon(cur).is_some() && shop.pending_ammo_packs == 0 {
            let price = shop_price(ShopItem::Ammo);
            if price > 0 && price <= gold {
                buys.push(ShopItem::Ammo);
            }
        }
        Some(buys)
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        self.ingest_team_msg(msg);
    }

    fn on_sound(&mut self, _level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        self.brain.on_sound(self.level, self_pos, event, time);
        if matches!(
            event.kind,
            SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Explosion | SoundKind::Crate
        ) && event.pos.distance(self_pos) <= event.loudness
        {
            self.last_sound_pos = Some((event.pos, time));
        }
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        self.brain.on_hit(from_dir, time);
    }

    fn on_kill_event(&mut self, self_id: usize, killer: usize, victim: usize, weapon: WeaponKind) {
        self.brain.on_kill_event(self_id, killer, victim, weapon);
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.brain.on_respawn(spawn);
        self.swap_cooldown = 0.0;
        self.last_enemy_pos = None;
        self.last_enemy_seen = -100.0;
        self.last_sound_pos = None;
        self.focus_target = None;
        self.ally_loot_drop = None;
        self.active_order = None;
        self.cached_goal = ivec2(-1, -1);
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        self.swap_cooldown = (self.swap_cooldown - obs.dt).max(0.0);

        if let Some(e) = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }) {
            self.last_enemy_pos = Some(e.pos);
            self.last_enemy_seen = obs.time;
        }

        let mut input = self.brain.drive(obs);
        let density = obs.board.density() as f32 / 100.0;
        let side = obs.board.side() as f32;

        // 1. Pickups + detour, with explicit replacement slot so a worse crate
        //    roll can never displace our best primary gun.
        let (interact, detour, replace) = self.want_interact(obs, density, side);
        if interact {
            input.interact = true;
            input.pickup_replace_slot = replace;
        } else if let Some(goal) = detour
            && input.movement.length_squared() < 0.06
        {
            input.movement = self.step_toward(obs, obs.pos, goal);
        }

        // 2. Teammate-dropped loot pinged over radio.
        if let Some((drop_pos, t)) = self.ally_loot_drop {
            if obs.time - t > 6.5 {
                self.ally_loot_drop = None;
            } else if obs.visible_enemies.is_empty() && obs.hp >= 5.0 {
                if obs.pos.distance(drop_pos) <= INTERACT_RADIUS {
                    input.interact = true;
                    self.ally_loot_drop = None;
                } else {
                    input.movement = self.step_toward(obs, obs.pos, drop_pos);
                }
            }
        }

        // 3. Active crate acquisition (cheap ranking + cached BFS navigation).
        if !interact
            && obs.time - obs.last_hurt > 2.5
            && let Some(goal) = self.crate_goal(obs)
        {
            let d = obs.pos.distance(goal);
            if d <= INTERACT_RADIUS {
                input.interact = true;
                input.pickup_replace_slot = replace;
            } else {
                let step = self.step_toward(obs, obs.pos, goal);
                if step != Vec2::ZERO {
                    input.movement = step;
                    input.run = d > 70.0;
                }
            }
        }

        // 4. Team spacing / cohesion (no effect in Legacy solo evaluation).
        if obs.team_state.team_size >= 2 && !obs.teammates.is_empty() {
            if let Some(t) = obs
                .teammates
                .iter()
                .find(|t| t.pos.distance(obs.pos) < self.p.team_spacing)
            {
                let away = (obs.pos - t.pos).normalize_or_zero();
                if away != Vec2::ZERO {
                    input.movement = (input.movement + away * 0.65).normalize_or_zero();
                }
            } else if obs.visible_enemies.is_empty()
                && self.active_order.is_none()
                && self.ally_loot_drop.is_none()
                && obs.hp >= 6.5
                && let Some(mate) = obs.teammates.iter().min_by_key(|t| t.id)
                && obs.pos.distance(mate.pos) > self.p.team_cohesion
            {
                input.movement = self.step_toward(obs, obs.pos, mate.pos);
                input.run = true;
            }
        } else if self.p.sound_rush
            && obs.team_state.team_size == 1
            && obs.visible_enemies.is_empty()
            && obs.hp >= 7.5
            && let Some((snd, t)) = self.last_sound_pos
            && obs.time - t <= 2.6
            && obs.pos.distance(snd) > 48.0
        {
            // Solo third-partying toward fresh gunshots / crate openings.
            input.movement = self.step_toward(obs, obs.pos, snd);
            input.run = true;
        }

        // 5. Executed radio orders (flank / regroup / loot) while disengaged.
        if let Some((sig, order_pos, order_t)) = self.active_order {
            if obs.time - order_t > 4.5 {
                self.active_order = None;
            } else if obs.visible_enemies.is_empty() && obs.hp >= 5.5 {
                if obs.pos.distance(order_pos) > 22.0 {
                    input.movement = self.step_toward(obs, obs.pos, order_pos);
                    input.run = obs.hp >= 7.0;
                } else if sig == TeamSignal::AssignLoot {
                    input.interact = true;
                    self.active_order = None;
                }
            }
        }

        // 6. Friendly bullets are stopped by teammate bodies. Strafe off the
        //    shooting lane instead of dumping a magazine into an ally's back.
        if self.p.block_avoid > 0.0 && !obs.teammates.is_empty() {
            if let Some(e) = obs.visible_enemies.iter().min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            }) {
                let to_e = e.pos - obs.pos;
                let d = to_e.length();
                if d > 1.0 {
                    let dir = to_e / d;
                    let side_dir = vec2(-dir.y, dir.x);
                    for t in obs.teammates.iter() {
                        let rel = t.pos - obs.pos;
                        let along = rel.dot(dir);
                        if along <= 12.0 || along >= d - 12.0 {
                            continue;
                        }
                        let perp = (rel - dir * along).length();
                        if perp < 26.0 {
                            let sign = if rel.dot(side_dir) > 0.0 { -1.0 } else { 1.0 };
                            input.movement = (input.movement + side_dir * sign * self.p.block_avoid)
                                .normalize_or_zero();
                            break;
                        }
                    }
                }
            }
        }

        // 7. Leader's FocusTarget gets our aim when we have a clean lane.
        if self.p.focus_fire && let Some((ft_id, ft_t)) = self.focus_target {
            if obs.time - ft_t > 3.5 {
                self.focus_target = None;
            } else if let Some(e) = obs.visible_enemies.iter().find(|e| e.id == ft_id && !e.invuln)
                && obs.pos.distance(e.pos) <= obs.range
            {
                let to = (e.pos + e.velocity * 0.08 - obs.pos).normalize_or_zero();
                if to != Vec2::ZERO {
                    input.aim = to;
                }
            }
        }

        // 8. Distance-aware slot swapping.
        if let Some(slot) = self.pick_switch_slot(obs, density, side) {
            input.switch_slot = Some(slot);
            self.swap_cooldown = 0.85;
        }

        // 9. Cooked, cluster-aware, friendly-fire-safe grenades.
        if let Some(req) = self.tactical_throw(obs) {
            input.throw_grenade = Some(req);
        }

        // 10. Share spare gear + team radio.
        if let Some(act) = self.share_gear(obs, density, side) {
            input.drop_item = Some(act);
            let drop_pos = obs.pos + obs.facing * 18.0;
            input.team_message = Some(TeamPacket::quick(
                TeamSignal::LootDrop,
                Some(drop_pos),
                None,
            ));
        }
        if input.team_message.is_none() && let Some(pkt) = self.radio_packet(obs) {
            input.team_message = Some(pkt);
        }

        // 11. Mode-specific risk / tempo control.
        match self.mode {
            ModeKind::Elim => {
                if self.p.elim_stealth
                    && obs.hp < 8.8
                    && obs.visible_enemies.is_empty()
                    && obs.standing.alive_fighters >= 3
                {
                    input.run = false;
                }
            }
            ModeKind::Loot | ModeKind::Loadout => {
                if self.p.aggro_run
                    && obs.standing.rank > 1
                    && obs.standing.kills < obs.standing.leader_kills
                    && obs.visible_enemies.is_empty()
                    && obs.hp >= 7.2
                    && input.movement != Vec2::ZERO
                    && !input.ads
                {
                    input.run = true;
                }
            }
        }
        if obs.team_state.play_mode == PlayMode::ControlPoint
            && obs.team_state.my_team_score < obs.team_state.enemy_top_score
            && obs.visible_enemies.is_empty()
            && obs.hp >= 6.5
            && input.movement != Vec2::ZERO
            && !input.ads
        {
            input.run = true;
        }

        // 12. Optional multi-bot Elimination disengage (off by default; all
        //     passive variants were net-negative in the previous A/B sweep).
        if self.mode == ModeKind::Elim
            && self.p.elim_passive_alive > 0
            && obs.standing.alive_fighters >= usize::from(self.p.elim_passive_alive)
            && obs.time <= self.p.elim_passive_time
            && obs.hp >= 6.0
            && !obs.reloading
            && let Some(e) = obs
                .visible_enemies
                .iter()
                .filter(|e| !e.invuln)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
            && obs.pos.distance(e.pos) > self.p.elim_passive_range
        {
            input.held = false;
            input.pressed = false;
            input.run = false;
            let away = (obs.pos - e.pos).normalize_or_zero();
            let goal = obs.pos + away * 150.0;
            let step = self.step_toward(obs, obs.pos, goal);
            input.movement = (step * 0.8 + input.movement * 0.2).normalize_or_zero();
        }
        input
    }
}

#[cfg(test)]
mod hy4_diag {
    use super::*;

    #[test]
    fn hy4_dump_specs() {
        println!("HY_SPEC count={}", available_weapon_specs().len());
        for (i, s) in available_weapon_specs().iter().enumerate() {
            println!(
                "HY_SPEC {i:2} {:?} class={:?} melee={} sidearm={} auto={} dps={:.2} eff_dps={:.2} dmg={:.2} range={:.0} cap={} reload={:.2} aim_spread={:.2} pellets={} speed={:.0}",
                s.kind,
                s.class,
                s.is_melee,
                s.is_sidearm,
                s.is_automatic,
                s.estimated_dps,
                sustained_dps(*s),
                s.damage_per_shot,
                s.range,
                s.capacity,
                s.reload_time,
                s.aim_spread_deg,
                s.pellets,
                s.projectile_speed
            );
        }
    }

    /// Forward-compatibility + hook sanity on the largest (80x80) arena.
    #[test]
    fn hy4_hooks_and_forward_compat() {
        let board = Board::generate_with_side(7, 80);
        let ctx = BotContext {
            id: 0,
            spawn: Vec2::ZERO,
            level: Level::Hard,
            seed: 7,
        };
        let bot = HyBot::new(ctx, ModeKind::Loadout);
        let all = skirmish_weapons();
        let fallback = all.first().copied().unwrap_or(WeaponKind::Carbine);

        // Every catalog weapon scores finitely (no enum hardcoding, no NaN).
        for w in available_weapon_specs() {
            let sc = score_weapon(w, 0.3, None, ModeKind::Loadout, &bot.p, 80.0);
            assert!(sc.is_finite(), "non-finite score for {:?}", w.kind);
        }
        // TDM hook must strictly return an unlocked weapon.
        let unlocked = &all[..all.len().saturating_sub(1)];
        let pick = bot.choose_tdm_respawn_weapon(
            Level::Hard,
            &board,
            unlocked,
            &[WeaponKind::Carbine],
            fallback,
            &[MatchStats::default(); MAX_SLOTS],
        );
        assert!(unlocked.contains(&pick), "lockout violated: {pick:?}");

        // Opening spawn index must be in range and stable.
        let points = [ivec2(4, 4), ivec2(20, 20), ivec2(60, 60), ivec2(70, 10)];
        let mut bot2 = HyBot::new(ctx, ModeKind::Loadout);
        let idx = bot2.choose_opening_spawn_point(&board, &points, &[1], WeaponKind::Carbine);
        assert!(idx < points.len());
        let idx2 = bot2.choose_opening_spawn_point(&board, &points, &[], WeaponKind::Dagger);
        assert!(idx2 < points.len());
    }

    /// Prints the actual data-driven pick on every arena tier so weight changes
    /// can be verified without running a full tournament.
    #[test]
    fn hy4_dump_pick() {
        let ctx = BotContext {
            id: 0,
            spawn: Vec2::ZERO,
            level: Level::Hard,
            seed: 3,
        };
        let all = skirmish_weapons();
        for side in [32usize, 44, 56, 80] {
            let board = Board::generate_with_side(100 + side as u64, side);
            for mode in [ModeKind::Elim, ModeKind::Loot, ModeKind::Loadout] {
                let bot = HyBot::new(ctx, mode);
                let pick = bot.best_weapon_in(&board, &all, WeaponKind::Carbine);
                println!("HY_PICK side={side} mode={mode:?} -> {pick:?}");
            }
        }
    }

    /// Micro-benchmark of the added decision layer (excluding the built-in
    /// brain): 200k full weapon valuations must stay far below the 220us/frame
    /// budget once amortised to a handful of specs per frame.
    #[test]
    fn hy4_score_layer_budget() {
        let specs = available_weapon_specs();
        let p = Params::load();
        let t0 = std::time::Instant::now();
        let mut acc = 0.0f32;
        for _ in 0..20_000 {
            for s in &specs {
                acc += score_weapon(*s, 0.3, Some(180.0), ModeKind::Loadout, &p, 44.0);
            }
        }
        let per_call_ns = t0.elapsed().as_nanos() as f64 / (20_000 * specs.len()) as f64;
        assert!(acc.is_finite());
        println!("HY_PERF score_weapon={per_call_ns:.1} ns/call, {} specs", specs.len());
        assert!(per_call_ns < 2_000.0, "score layer too slow: {per_call_ns:.1} ns");
    }
}
