//! Shared tactical layer for the `DSH-DeepSeek41Flash` three-mode bot (SDK v1).
//!
//! Two layers, cleanly separated so the new team rules cannot regress the legacy duel logic:
//!
//! 1. **Legacy core** (active whenever `team_state.team_size <= 1`): the engine's own `BotBrain`
//!    (Hard tier) drives aiming, leading, peek/retreat micro and navigation; this file adds the
//!    measured economy (weapon scoring, looting, slot switching, throwables) and a survival-mode
//!    risk policy. Those numbers were A/B'd over 11-bot × 60-seed brawls: elim risk policy +0.37
//!    rank, Rifle-for-elim +0.50, incendiary-for-loadout +0.92, loot sprint +0.66.
//! 2. **Team layer** (only when `team_size > 1`): friendly-fire-free throwing, never shooting
//!    through an ally, opening-deployment spacing, weapon-lockout-aware respawn picks, radio
//!    traffic (`EnemySpotted` / `FocusTarget` / `NeedBackup` / `LootDrop`) and gear sharing.
//!
//! Performance: BFS distance fields and map density are cached by `board_version` (the engine
//! charges 220 µs/frame per bot and force-skips up to 12 frames when exceeded), so `drive()` runs
//! no per-frame `board.distances()`, no full-board scan, and no heap allocation.
//!
//! All weapon reasoning is data driven through `weapon_spec()`, so a firearm added to
//! `config/weapons/` later is scored and used automatically.

#![allow(dead_code)]

use crate::bots::sdk::*;

pub(crate) const SDK_VERSION: u32 = 1;

/// How long a fight/flee decision is held. 1.25 s measured better than 0.55 s (elim FFA: 2.65 vs 2.70).
const COMMIT_SECONDS: f32 = 1.25;

// ---- team-deathmatch tuning ---------------------------------------------------------------
/// Bonus for fielding a weapon class no teammate is currently carrying.
const TDM_DIVERSITY_BONUS: f32 = 2.2;
/// Never deploy on top of an ally: below this distance (tiles) the point is punished.
const TDM_STACK_TILES: f32 = 3.0;
/// Preferred grouping band from the ally deployment centroid, in tiles.
const TDM_GROUP_TILES: f32 = 10.0;
/// Clearance margin added to a blast radius before a grenade may land near an ally.
const ALLY_BLAST_MARGIN: f32 = 22.0;
/// Half-width of the firing lane in which an ally counts as blocking the shot.
const ALLY_LANE_RADIUS: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode3 {
    Elim,
    Loot,
    Loadout,
}

impl Mode3 {
    pub(crate) const fn is_deathmatch(self) -> bool {
        matches!(self, Mode3::Loot | Mode3::Loadout)
    }
}

const DIRS8: [Vec2; 8] = [
    vec2(1.0, 0.0),
    vec2(-1.0, 0.0),
    vec2(0.0, 1.0),
    vec2(0.0, -1.0),
    vec2(0.70710677, 0.70710677),
    vec2(0.70710677, -0.70710677),
    vec2(-0.70710677, 0.70710677),
    vec2(-0.70710677, -0.70710677),
];

/// Weapon rating.
///
/// The live config is a one-shot-kill meta (`HP = 12`, Rifle = 21, Crossbow = 17), so the currency
/// is *shots-to-kill* and *time-per-kill*, not the advertised `estimated_dps` — that field divides
/// damage by the fire interval only and ignores the magazine, which rates the 1-round Crossbow at
/// 77 dps and the 5-round Rifle at 17. This function re-derives sustained output from
/// `capacity / fire_interval / reload_time` and scores the one-shot breakpoint explicitly.
/// Previous-generation rating (dps-driven, tuned against the old HP/damage table). Kept purely as
/// an A/B control so the switch below is decided by measurement, not taste.
fn score_weapon_legacy(spec: WeaponSpec, density: f32, dist: Option<f32>, mode: Mode3) -> f32 {
    if spec.is_melee {
        let bonus = match dist {
            Some(d) if d <= spec.range + 6.0 => 3.0,
            _ => -18.0,
        };
        return spec.damage_per_shot * 0.4 + bonus;
    }
    let mut score = spec.estimated_dps * 0.65
        + spec.damage_per_shot * 0.55
        + (spec.range / 360.0).clamp(0.35, 1.35) * 4.2
        + if spec.is_automatic { 2.4 } else { 0.7 }
        + (f32::from(spec.capacity) / 14.0).clamp(0.2, 2.0)
        + spec.move_scale * 2.4
        - spec.reload_time * 0.65
        - spec.aim_spread_deg * 0.25;
    if spec.pellets > 1 {
        score += density * 5.2 + 1.5;
    }
    if density < 0.24 && spec.range >= 400.0 && spec.aim_spread_deg <= 2.4 {
        score += 2.6;
    }
    match mode {
        Mode3::Elim => {
            score += (spec.range / 420.0).clamp(0.0, 1.4) * 4.0;
            score += spec.damage_per_shot * 0.35;
            score -= spec.aim_spread_deg * 0.20;
        }
        Mode3::Loot | Mode3::Loadout => {
            if spec.is_automatic || f32::from(spec.capacity) >= 12.0 {
                score += 1.4;
            }
        }
    }
    if let Some(d) = dist {
        if spec.range + 8.0 < d {
            score -= 18.0;
        } else {
            score += 4.5;
        }
        if d <= 125.0 && (spec.pellets > 1 || spec.is_automatic) {
            score += 3.2;
        } else if d > 220.0 && spec.range >= d + 40.0 && spec.aim_spread_deg <= 2.8 {
            score += 3.4;
        }
    }
    score
}

/// A/B switch: which rating drives every weapon decision.
const USE_LEGACY_SCORE: bool = false;
pub(crate) fn score_weapon(spec: WeaponSpec, density: f32, dist: Option<f32>, mode: Mode3) -> f32 {
    if USE_LEGACY_SCORE {
        return score_weapon_legacy(spec, density, dist, mode);
    }
    if spec.is_melee {
        let bonus = match dist {
            Some(d) if d <= spec.range + 6.0 => 3.0,
            _ => -24.0,
        };
        return spec.damage_per_shot * 0.4 + bonus;
    }

    let hp = HP.max(1.0);
    // Fragmented weapons only land a fraction of their pellets at anything but point blank.
    let pellet_discount = if spec.pellets > 1 {
        12.0 / (12.0 + spec.spread_deg)
    } else {
        1.0
    };
    let per_shot = (spec.damage_per_shot * pellet_discount).max(0.1);
    let shots = (hp / per_shot).ceil().max(1.0);
    let mag = f32::from(spec.capacity.max(1));
    let cycle = (mag * spec.fire_interval + spec.reload_time).max(0.2);
    let sustained = mag * per_shot / cycle;

    let one_shot = if shots <= 1.0 { 14.0 } else { 0.0 };
    let accuracy = (9.0 - spec.aim_spread_deg).clamp(0.0, 9.0) * 1.5;
    // Reach saturates at the observation box (480×270 monitor ≈ 550 px diagonal); beyond that a
    // longer barrel buys nothing, while time-per-shot limits every engagement.
    let reach = (spec.range / 600.0).clamp(0.0, 1.0) * 2.0;
    let per_shot_cost = spec.fire_interval + spec.reload_time / mag;

    let mut score = one_shot
        + accuracy
        + reach
        + sustained * 0.55
        + mag.min(30.0) * 0.12
        + spec.move_scale * 2.2
        - spec.reload_time * 0.7
        - per_shot_cost * 3.0
        + (3.0 - shots).max(-2.0) * 4.0;

    if spec.pellets > 1 {
        score += density * 5.0 + 1.2;
    }

    match mode {
        Mode3::Elim => {
            // One life: a longer reach lets us take the shot without being shot back.
            score += reach * 0.8;
        }
        Mode3::Loot | Mode3::Loadout => {
            if spec.is_automatic || f32::from(spec.capacity) >= 12.0 {
                score += 1.4;
            }
            // Respawn modes re-engage every few seconds, so the gap between *shots* binds harder
            // than reach: emphasise cadence over barrel length here (A/B: 45% -> 30% when the
            // slower rifle outranked the crossbow).
            score += (1.65 - per_shot_cost) * 12.0;

        }
    }

    if let Some(d) = dist {
        if spec.range + 8.0 < d {
            score -= 20.0;
        } else {
            score += 4.0;
        }
        if d <= 125.0 && (spec.pellets > 1 || spec.is_automatic) {
            score += 3.0;
        }
    }
    score
}

pub(crate) fn best_weapon(
    board: &Board,
    available: &[WeaponKind],
    fallback: WeaponKind,
    mode: Mode3,
) -> WeaponKind {
    let density = (board.density() as f32 / 100.0).clamp(0.0, 1.0);
    // Barrel length only pays when the arena is larger than the monitor: on small tiers the
    // 480×270 view box caps every fight at ~550 px, but a 12-player match runs on 56×56 (1792 px)
    // where a 340-range crossbow is simply out-ranged. Scale the reach term by map size.
    let side_px = board.side() as f32 * TILE;
    let reach_mult = (side_px / 640.0).clamp(0.5, 4.0);
    let reach_bonus =
        |spec: WeaponSpec| (spec.range / 600.0).clamp(0.0, 1.0) * 2.0 * (reach_mult - 1.0);
    available
        .iter()
        .copied()
        .max_by(|&a, &b| {
            let sa = score_weapon(weapon_spec(a), density, None, mode) + reach_bonus(weapon_spec(a));
            let sb = score_weapon(weapon_spec(b), density, None, mode) + reach_bonus(weapon_spec(b));
            sa.total_cmp(&sb)
        })
        .unwrap_or(fallback)
}

/// Cached BFS distance field: recomputed only when the goal tile or the board changes. This is
/// what keeps `drive()` inside the per-bot thinking budget on 56×56..80×80 maps.
struct Nav {
    grid: Vec<u16>,
    goal: IVec2,
    version: u32,
    valid: bool,
}

impl Nav {
    fn new() -> Self {
        Self {
            grid: vec![u16::MAX; CELLS],
            goal: ivec2(-1, -1),
            version: u32::MAX,
            valid: false,
        }
    }

    #[inline]
    fn ensure(&mut self, board: &Board, goal: IVec2, version: u32) {
        if self.valid && self.goal == goal && self.version == version {
            return;
        }
        board.distances_into(goal, &mut self.grid);
        self.goal = goal;
        self.version = version;
        self.valid = true;
    }

    /// One walkable step from `from` toward `to`, or `None` when the goal is unreachable.
    fn step(&mut self, board: &Board, from: Vec2, to: Vec2, version: u32) -> Option<Vec2> {
        let goal = cell(to);
        if !board.in_bounds(goal) || board.wall(goal) {
            return None;
        }
        self.ensure(board, goal, version);
        let here = cell(from);
        if here == goal {
            return Some((to - from).normalize_or_zero());
        }
        let mut best: Option<IVec2> = None;
        let mut best_d = u16::MAX;
        for d in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
            let q = here + d;
            if !board.in_bounds(q) || board.wall(q) {
                continue;
            }
            let dc = self.grid[index(q)];
            if dc < best_d {
                best_d = dc;
                best = Some(q);
            }
        }
        let q = best.filter(|_| best_d != u16::MAX)?;
        let dir = (center(q) - from).normalize_or_zero();
        (dir != Vec2::ZERO).then_some(dir)
    }
}

fn nearest_enemy<'a>(obs: &BotView<'a>) -> Option<&'a VisibleEnemy> {
    obs.visible_enemies.iter().min_by(|a, b| {
        a.pos
            .distance_squared(obs.pos)
            .total_cmp(&b.pos.distance_squared(obs.pos))
    })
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

/// True when this match has teammates (team deathmatch / squad play), i.e. when the friendly-fire
/// and coordination rules actually apply. Legacy brawls keep the exact previously measured path.
#[inline]
fn team_active(obs: &BotView<'_>) -> bool {
    obs.team_state.team_size > 1
}

/// Pure geometry: is any of `mates` inside `radius` of `p`?
fn points_within(p: Vec2, mates: &[Vec2], radius: f32) -> bool {
    mates.iter().any(|m| m.distance(p) <= radius)
}

/// Pure geometry: does any of `mates` sit on the firing lane from `me` to `target`?
fn lane_blocked(me: Vec2, target: Vec2, mates: &[Vec2], radius: f32) -> bool {
    let to = target - me;
    let len = to.length();
    if len <= 2.0 {
        return false;
    }
    let dir = to / len;
    mates.iter().any(|m| {
        let v = *m - me;
        let along = v.dot(dir);
        along > 1.0 && along < len - 4.0 && (v - dir * along).length() < radius
    })
}

fn ally_positions(obs: &BotView<'_>, out: &mut [Vec2; 8]) -> usize {
    let mut n = 0;
    for t in obs.teammates {
        if n >= out.len() {
            break;
        }
        out[n] = t.pos;
        n += 1;
    }
    n
}

pub(crate) struct Tactician {
    mode: Mode3,
    level: Level,
    brain: BotBrain,
    swap_cooldown: f32,
    last_enemy_pos: Option<Vec2>,
    last_enemy_seen: f32,
    /// A fight/flee decision is held for `COMMIT_SECONDS` so the bot does not stutter.
    commit_until: f32,
    commit_fight: bool,
    nav: Nav,
    density: f32,
    density_version: u32,
    /// Team layer state (unused in legacy brawls).
    next_radio: f32,
    next_drop: f32,
    focus_id: Option<usize>,
    focus_until: f32,
    backup_pos: Option<Vec2>,
    backup_until: f32,
    ally_buf: [Vec2; 8],
}

impl Tactician {
    pub(crate) fn new(ctx: BotContext, mode: Mode3) -> Self {
        Self {
            mode,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
            swap_cooldown: 0.0,
            last_enemy_pos: None,
            last_enemy_seen: -100.0,
            commit_until: -100.0,
            commit_fight: false,
            nav: Nav::new(),
            density: 0.0,
            density_version: u32::MAX,
            next_radio: -100.0,
            next_drop: -100.0,
            focus_id: None,
            focus_until: -100.0,
            backup_pos: None,
            backup_until: -100.0,
            ally_buf: [Vec2::ZERO; 8],
        }
    }

    /// Map density, cached per board version (`board.density()` is a full-board scan).
    #[inline]
    fn map_density(&mut self, obs: &BotView<'_>) -> f32 {
        if self.density_version != obs.board_version {
            self.density = (obs.board.density() as f32 / 100.0).clamp(0.0, 1.0);
            self.density_version = obs.board_version;
        }
        self.density
    }

    fn step_dir(&mut self, obs: &BotView<'_>, goal: Vec2) -> Option<Vec2> {
        self.nav.step(obs.board, obs.pos, goal, obs.board_version)
    }

    /// Same loot decision the reference benchmark makes: take an upgrade within arm's reach, and
    /// detour to one only when the brain has nothing else to do (movement idle).
    fn want_interact(&self, obs: &BotView<'_>, density: f32) -> (bool, Option<Vec2>) {
        let cur_spec = weapon_spec(obs.weapon_kind);
        let cur_score = score_weapon(cur_spec, density, None, self.mode);
        let has_free_primary = obs.loadout_slots[SLOT_PRIMARY_1].is_none()
            || obs.loadout_slots[SLOT_PRIMARY_2].is_none();

        let near_useful_crate = obs.visible_crates.iter().any(|c| {
            obs.pos.distance(c.pos) <= INTERACT_RADIUS
                && (cur_spec.is_melee
                    || cur_spec.is_sidearm
                    || has_free_primary
                    || obs.throwable.is_none())
        });

        let is_good_drop = |d: &DropInfo| -> bool {
            if d.ttl < 1.0 {
                return false;
            }
            if let Some(armor) = d.armor
                && armor.is_upgrade_over(obs.armor)
            {
                return true;
            }
            if let Some((gkind, _)) = d.throwable {
                return match obs.throwable {
                    None => true,
                    Some((held, count)) => held == gkind && count < MAX_THROWABLE_STACK,
                };
            }
            if let Some(w) = d.weapon {
                let spec = weapon_spec(w);
                if spec.is_melee {
                    return false;
                }
                if !spec.is_sidearm && has_free_primary {
                    return true;
                }
                return score_weapon(spec, density, None, self.mode) > cur_score + 0.5;
            }
            false
        };

        let near_drop = obs
            .visible_drops
            .iter()
            .any(|d| obs.pos.distance(d.pos) <= INTERACT_RADIUS && is_good_drop(d));

        // Armor flips the one-shot breakpoint in this config (ranged 21 dmg x 0.4 = 8.4 < 12 HP),
        // so a vest is worth a detour in *every* mode, not just survival.
        let armor_detour = true
            && obs.visible_enemies.is_empty()
            && obs
                .visible_drops
                .iter()
                .any(|d| d.ttl > 1.0 && d.armor.is_some_and(|a| a.is_upgrade_over(obs.armor)));

        let opportunistic_loot = if obs.visible_enemies.is_empty() && obs.hp >= 6.5 {
            obs.visible_drops
                .iter()
                .filter(|d| is_good_drop(d) && obs.pos.distance(d.pos) <= 120.0)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
                .map(|d| d.pos)
                .or(if armor_detour {
                    obs.visible_drops
                        .iter()
                        .filter(|d| {
                            d.ttl > 1.0 && d.armor.is_some_and(|a| a.is_upgrade_over(obs.armor))
                        })
                        .min_by(|a, b| {
                            a.pos
                                .distance_squared(obs.pos)
                                .total_cmp(&b.pos.distance_squared(obs.pos))
                        })
                        .map(|d| d.pos)
                } else {
                    None
                })
        } else {
            None
        };

        (near_useful_crate || near_drop, opportunistic_loot)
    }

    fn try_tactical_throw(&self, obs: &BotView<'_>) -> Option<GrenadeThrow> {
        let (kind, count) = obs.throwable?;
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return None;
        }

        let enemy = nearest_enemy(obs);
        let team = team_active(obs);
        let mut mates = [Vec2::ZERO; 8];
        let mate_n = if team { ally_positions(obs, &mut mates) } else { 0 };
        let mates = &mates[..mate_n];

        match kind {
            GrenadeKind::Smoke => {
                let hurt_recently = obs.time - obs.last_hurt < 1.2;
                let under_fire = !obs.incoming_shots.is_empty();
                let should_smoke = (obs.hp <= 7.2 && (hurt_recently || under_fire))
                    || (self.mode == Mode3::Loot
                        && enemy.is_some_and(|e| !e.invuln && e.pos.distance(obs.pos) > 135.0)
                        && !obs.visible_crates.is_empty());
                if !should_smoke {
                    return None;
                }
                let raw_target = if let Some(cr) = obs.visible_crates.first() {
                    cr.pos
                } else if let Some(e) = enemy {
                    obs.pos + (e.pos - obs.pos).normalize_or_zero() * 52.0
                } else {
                    obs.pos + obs.facing * 42.0
                };
                let target = clamp_throw_point(obs.pos, raw_target, MIN_THROW_RANGE);
                // Smoke is harmless to allies, so it needs no friendly-fire gate.
                Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: Some((SMOKE_FUSE * 0.7).max(0.45)),
                })
            }
            GrenadeKind::Frag => {
                let candidate = enemy.map(|e| (e.pos, e.velocity, e.invuln)).or_else(|| {
                    (obs.time - self.last_enemy_seen <= 2.0)
                        .then_some(self.last_enemy_pos)
                        .flatten()
                        .map(|p| (p, Vec2::ZERO, false))
                })?;
                if candidate.2 {
                    return None;
                }
                let lead_pos = candidate.0 + candidate.1 * 0.35;
                let dist = obs.pos.distance(lead_pos);
                if !(62.0..=MAX_THROW_RANGE).contains(&dist) {
                    return None;
                }
                // Frag deals full friendly fire to allies *and* to us: clear the blast footprint.
                if team {
                    let safe_r = FRAG_RADIUS + ALLY_BLAST_MARGIN;
                    if points_within(lead_pos, mates, safe_r) || dist <= FRAG_RADIUS {
                        return None;
                    }
                }
                let flight = (0.36 + dist / 290.0).clamp(0.40, 0.98);
                Some(GrenadeThrow {
                    kind,
                    target: lead_pos,
                    fuse: Some((flight + 0.12).clamp(0.45, FRAG_FUSE)),
                })
            }
            GrenadeKind::Incendiary => {
                let candidate = enemy.map(|e| (e.pos, e.invuln)).or_else(|| {
                    (obs.time - self.last_enemy_seen <= 1.6)
                        .then_some(self.last_enemy_pos)
                        .flatten()
                        .map(|p| (p, false))
                })?;
                if candidate.1 {
                    return None;
                }
                let dist = obs.pos.distance(candidate.0);
                if !(64.0..=MAX_THROW_RANGE).contains(&dist) {
                    return None;
                }
                // Fire spreads over ~FIRE_SPREAD_RADIUS and burns allies just as hard.
                if team && points_within(candidate.0, mates, 66.0 + ALLY_BLAST_MARGIN) {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target: candidate.0,
                    fuse: None,
                })
            }
        }
    }

    fn pick_switch_slot(&self, obs: &BotView<'_>, density: f32) -> Option<usize> {
        if self.swap_cooldown > 0.0 {
            return None;
        }
        let cur_spec = weapon_spec(obs.weapon_kind);
        let enemy_dist = obs
            .visible_enemies
            .iter()
            .map(|e| obs.pos.distance(e.pos))
            .min_by(f32::total_cmp);

        let mag_dry_in_combat =
            enemy_dist.is_some() && (obs.ammo.is_some_and(|(r, _)| r == 0) || obs.reloading);
        if cur_spec.is_melee || mag_dry_in_combat {
            let best_backup = (0..SLOT_THROWABLE)
                .filter(|&idx| idx != obs.active_slot)
                .filter_map(|idx| match obs.loadout_slots[idx] {
                    Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        ammo,
                        ..
                    }) => {
                        let s = weapon_spec(w);
                        let has_rounds = s.is_melee || ammo.is_none_or(|r| r > 0);
                        (!s.is_melee && has_rounds)
                            .then_some((idx, score_weapon(s, density, enemy_dist, self.mode)))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((idx, _)) = best_backup {
                return Some(idx);
            }
        }

        let d = enemy_dist?;
        let active_score = score_weapon(cur_spec, density, Some(d), self.mode);
        (0..SLOT_THROWABLE)
            .filter(|&idx| idx != obs.active_slot)
            .filter_map(|idx| match obs.loadout_slots[idx] {
                Some(SlotEntry {
                    item: SlotItem::Weapon(w),
                    ammo,
                    ..
                }) => {
                    let s = weapon_spec(w);
                    let has_rounds = s.is_melee || ammo.is_none_or(|r| r > 0);
                    if !has_rounds || s.is_melee {
                        return None;
                    }
                    let sc = score_weapon(s, density, Some(d), self.mode);
                    (sc > active_score + 3.5).then_some((idx, sc))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx)
    }

    /// Escape heading: away from the threat, into open space, ideally breaking line of fire.
    fn evade_dir(&self, obs: &BotView<'_>, away: Vec2, threat: Vec2) -> Vec2 {
        let board = obs.board;
        let mut best = away;
        let mut best_score = f32::NEG_INFINITY;
        for d in DIRS8 {
            let clearance = board.clearance(obs.pos, d, 190.0);
            if clearance < 28.0 {
                continue;
            }
            let ahead = obs.pos + d * clearance.min(130.0);
            let los_broken = !has_los(board, ahead, threat, obs.lift > 0.0);
            let mut score = away.dot(d) * 3.0 + (clearance / 190.0) * 1.6;
            if los_broken {
                score += 2.4;
            }
            if score > best_score {
                best_score = score;
                best = d;
            }
        }
        if best_score == f32::NEG_INFINITY { away } else { best }
    }

    /// Survival mode: one life, no respawn. Ranks read "alive first, then lived longer, then kills,
    /// then damage", so a fair fight is a bad trade — commit only with a real edge.
    fn elim_policy(&mut self, obs: &BotView<'_>, density: f32, input: &mut BotInput) {

        let Some(e) = nearest_enemy(obs) else {
            if obs.hp < 5.0 {
                input.run = false;
            }
            return;
        };

        let to = e.pos - obs.pos;
        let dist = to.length();
        let dir = to.normalize_or_zero();
        let los = has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0);
        let in_range = los && dist <= obs.range + 6.0;

        // Is their facing actually covering us? A target looking elsewhere cannot shoot back.
        let toward_me = (obs.pos - e.pos).normalize_or_zero();
        let enemy_aware = e.facing.dot(toward_me) > 0.30 || e.lift > 0.0;

        let my_score = score_weapon(weapon_spec(obs.weapon_kind), density, Some(dist), self.mode);
        let his_score = score_weapon(weapon_spec(e.weapon), density, Some(dist), self.mode);
        let gun_edge = my_score > his_score + 5.0;
        let hp_edge = e.hp + 1.6 < obs.hp;
        let finishable = e.hp <= 3.6 && in_range;
        let cornered = dist < 128.0;
        let endgame = obs.standing.alive_fighters <= 2;
        let outnumbered = obs.visible_enemies.len() >= 2;
        let shielded = e.invuln;

        // Reach standoff: hit them from outside their own weapon envelope.
        let their_reach = weapon_spec(e.weapon).range;
        let standoff = in_range && dist > their_reach + 30.0 && !shielded;

        if obs.time >= self.commit_until {
            self.commit_fight = endgame
                || finishable
                || standoff
                || hp_edge
                || (gun_edge && !outnumbered)
                || (cornered && !shielded)
                || (!enemy_aware && in_range && dist < 240.0);
            self.commit_until = obs.time + COMMIT_SECONDS;
        }
        let mut fight = self.commit_fight;
        if shielded && !endgame && dist > 60.0 {
            fight = false;
        }
        if obs.hp <= 4.6 && !endgame && dist > 70.0 {
            fight = false;
        }
        if outnumbered && obs.hp < 7.0 && dist > 130.0 {
            fight = false;
        }

        if fight {
            if standoff {
                let side = vec2(-dir.y, dir.x);
                input.movement = side * 0.8;
                input.run = false;
            } else if !enemy_aware && in_range && !shielded {
                input.movement = Vec2::ZERO;
                input.run = false;
            }
            return;
        }

        // Break contact, but keep the gun on them while they are still in reach.
        if !in_range || shielded {
            input.held = false;
            input.pressed = false;
        }
        let away = (-dir).normalize_or_zero();
        input.movement = self.evade_dir(obs, away, e.pos);
        input.run = obs.hp > 3.0;
    }

    /// Kill-race modes: keep pressure on, and answer a fresh backup call when nothing is visible.
    fn deathmatch_press(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if obs.standing.rank > 1
            && obs.standing.kills < obs.standing.leader_kills
            && obs.visible_enemies.is_empty()
            && obs.hp >= 7.5
            && input.movement != Vec2::ZERO
            && !input.ads
        {
            input.run = true;
        }
        // Airdrop ranks kills first and deaths only third: dying is cheap, standing still is not.
        // Only sprint while nothing is in sight — the live config makes running cost ~28° of
        // spread against 0.5° aimed, which is a guaranteed miss on a one-shot weapon.
        if self.mode == Mode3::Loot
            && obs.visible_enemies.is_empty()
            && obs.hp > 5.5
            && !input.ads
            && input.movement != Vec2::ZERO
        {
            input.run = true;
        }
        if obs.visible_enemies.is_empty()
            && obs.time < self.backup_until
            && let Some(p) = self.backup_pos
            && obs.pos.distance(p) > 120.0
        {
            let dir = self.step_dir(obs, p);
            if let Some(d) = dir {
                input.movement = d;
                input.run = true;
            }
        }
    }

    /// One-shot-kill meta: a running shooter sprays at ~28° while an aimed one is at 0.5°, so
    /// running through a firing solution is nearly always a miss. Stand, aim, then reposition.
    fn engage_stance(&self, obs: &BotView<'_>, input: &mut BotInput) {

        let Some(e) = nearest_enemy(obs) else {
            return;
        };
        if e.invuln {
            return;
        }
        let dist = obs.pos.distance(e.pos);
        if dist > obs.range + 40.0 || !has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0) {
            return;
        }
        // Aiming tightens spread by an order of magnitude in this config; the 0.4x walk scale is
        // a fair price for a one-shot kill.
        input.run = false;
        input.ads = true;
    }

    /// Team-only layer: friendly-fire safety, lane clearing, radio traffic and gear sharing.
    fn team_layer(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if !team_active(obs) {
            return;
        }
        let mut mates = [Vec2::ZERO; 8];
        let n = ally_positions(obs, &mut mates);
        let mates = &mates[..n];

        // 1) Never fire through an ally: bullets stop on teammates, so shift the lane instead.
        if (input.held || input.pressed)
            && let Some(e) = nearest_enemy(obs)
            && lane_blocked(obs.pos, e.pos, mates, ALLY_LANE_RADIUS)
        {
            input.held = false;
            input.pressed = false;
            let dir = (e.pos - obs.pos).normalize_or_zero();
            let side = vec2(-dir.y, dir.x);
            input.movement = if obs.board.blocked(obs.pos + side * 26.0, RADIUS) {
                -side
            } else {
                side
            };
        }

        // 2) Radio: report contacts, prioritise wounded ones for focused fire, call for help.
        if obs.time >= self.next_radio {
            if let Some(e) = obs
                .visible_enemies
                .iter()
                .filter(|e| !e.invuln)
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
            {
                let signal = if e.hp <= 4.5 {
                    TeamSignal::FocusTarget
                } else {
                    TeamSignal::EnemySpotted
                };
                input.team_message = Some(TeamPacket::quick(signal, Some(e.pos), Some(e.id)));
                self.next_radio = obs.time + 0.6;
            } else if obs.hp <= 4.0 && !obs.incoming_shots.is_empty() {
                input.team_message =
                    Some(TeamPacket::quick(TeamSignal::NeedBackup, Some(obs.pos), None));
                self.next_radio = obs.time + 1.4;
            }
        }

        // 3) Hand a spare primary to an ally still holding a blade or a sidearm.
        if obs.time >= self.next_drop {
            let needy = obs.teammates.iter().any(|t| {
                let s = weapon_spec(t.weapon);
                (s.is_melee || s.is_sidearm) && t.pos.distance(obs.pos) < 300.0
            });
            if needy {
                let spare = (0..SLOT_THROWABLE).find(|&idx| {
                    if idx == obs.active_slot {
                        return false;
                    }
                    match obs.loadout_slots[idx] {
                        Some(SlotEntry {
                            item: SlotItem::Weapon(w),
                            ..
                        }) => {
                            let s = weapon_spec(w);
                            !s.is_melee && !s.is_sidearm
                        }
                        _ => false,
                    }
                });
                if let Some(idx) = spare {
                    // Only give away a gun while another firearm remains in our own loadout.
                    let keeps_one = (0..SLOT_THROWABLE).any(|j| {
                        j != idx
                            && match obs.loadout_slots[j] {
                                Some(SlotEntry {
                                    item: SlotItem::Weapon(w),
                                    ..
                                }) => !weapon_spec(w).is_melee,
                                _ => false,
                            }
                    });
                    if keeps_one {
                        input.drop_item = Some(BotDropAction::Slot(idx));
                        input.team_message =
                            Some(TeamPacket::quick(TeamSignal::LootDrop, Some(obs.pos), None));
                        self.next_drop = obs.time + 3.0;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod probe {
    use super::*;

    /// `cargo test --release -- probe_weapons --ignored --nocapture` — prints the live configured
    /// values this bot actually scores, so tuning stays data-driven instead of guessed.
    #[test]
    #[ignore]
    fn probe_weapons() {
        let (board, _) = Board::generate_level(7, 7);
        let density = (board.density() as f32 / 100.0).clamp(0.0, 1.0);
        println!("density={density:.3} side={}", board.side());
        for mode in [Mode3::Elim, Mode3::Loot, Mode3::Loadout] {
            let mut rows: Vec<(f32, String)> = skirmish_weapons()
                .iter()
                .map(|&k| {
                    let s = weapon_spec(k);
                    (
                        score_weapon(s, density, None, mode),
                        format!(
                            "{:?} dps={:5.1} dmg={:5.1} rng={:4.0} cap={:2} rel={:.2} auto={} pel={} sprd={:4.1}",
                            k,
                            s.estimated_dps,
                            s.damage_per_shot,
                            s.range,
                            s.capacity,
                            s.reload_time,
                            s.is_automatic,
                            s.pellets,
                            s.aim_spread_deg,
                        ),
                    )
                })
                .collect();
            rows.sort_by(|a, b| b.0.total_cmp(&a.0));
            println!("=== {:?} ===", mode);
            for (sc, row) in rows {
                println!("{sc:7.2}  {row}");
            }
        }
    }

    /// Lane geometry: only allies strictly between us and the target may veto a shot.
    #[test]
    fn lane_block_only_counts_allies_in_front() {
        let me = vec2(100.0, 100.0);
        let target = vec2(400.0, 100.0);
        assert!(lane_blocked(me, target, &[vec2(250.0, 104.0)], ALLY_LANE_RADIUS));
        // Behind us, beside us, or past the target: no veto.
        assert!(!lane_blocked(me, target, &[vec2(40.0, 100.0)], ALLY_LANE_RADIUS));
        assert!(!lane_blocked(me, target, &[vec2(250.0, 160.0)], ALLY_LANE_RADIUS));
        assert!(!lane_blocked(me, target, &[vec2(430.0, 100.0)], ALLY_LANE_RADIUS));
    }

    /// Blast safety: a frag may not be committed while an ally stands near the impact point.
    #[test]
    fn blast_radius_rejects_allies_inside_footprint() {
        let impact = vec2(200.0, 200.0);
        let safe_r = FRAG_RADIUS + ALLY_BLAST_MARGIN;
        assert!(points_within(impact, &[impact + vec2(safe_r - 1.0, 0.0)], safe_r));
        assert!(!points_within(impact, &[impact + vec2(safe_r + 1.0, 0.0)], safe_r));
        assert!(!points_within(impact, &[], safe_r));
    }

    /// The nav cache must produce a step that actually reduces distance to the goal.
    #[test]
    fn nav_cache_steps_toward_goal() {
        let (board, _) = Board::generate_level(11, 8);
        let side = board.side() as i32;
        let from_tile = (0..side)
            .flat_map(|y| (0..side).map(move |x| ivec2(x, y)))
            .find(|&t| board.cell_kind(t) == CellKind::Floor)
            .expect("floor tile");

        // Pick the furthest cell actually reachable from the start (boards can contain pockets).
        let mut reach = vec![u16::MAX; CELLS];
        board.distances_into(from_tile, &mut reach);
        let mut goal_tile = from_tile;
        let mut best = 0u16;
        for y in 0..side {
            for x in 0..side {
                let t = ivec2(x, y);
                let d = reach[index(t)];
                if d != u16::MAX && d > best {
                    best = d;
                    goal_tile = t;
                }
            }
        }
        assert!(best > 2, "map should have some depth");

        let mut nav = Nav::new();
        let from = center(from_tile);
        let goal = center(goal_tile);
        nav.ensure(&board, goal_tile, 1);
        let d_before = nav.grid[index(from_tile)];
        assert_ne!(d_before, u16::MAX);

        let step = nav.step(&board, from, goal, 1).expect("path exists");
        // Move far enough to leave the start tile, so the sampled cell is a real successor.
        let next_cell = cell(from + step * (TILE * 0.75));
        assert_ne!(next_cell, from_tile, "step must leave the current tile");
        let d_after = nav.grid[index(next_cell)];
        assert!(
            d_after < d_before,
            "step must close on the goal: {d_after} < {d_before}"
        );

        // A version bump forces a refresh rather than reusing a stale grid.
        nav.step(&board, from, goal, 2);
        assert_eq!(nav.version, 2);
    }
}

impl BotController for Tactician {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn name(&self) -> &'static str {
        match self.mode {
            Mode3::Elim => "DSH-DeepSeek41Flash/elim",
            Mode3::Loot => "DSH-DeepSeek41Flash/loot",
            Mode3::Loadout => "DSH-DeepSeek41Flash/loadout",
        }
    }

    fn choose_initial_weapon(
        &self,
        board: &Board,
        _mode: MatchMode,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        best_weapon(board, available, fallback, self.mode)
    }

    fn choose_initial_throwable(&self, _board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        match (self.mode, mode) {
            // One life: smoke is the escape hatch that lets us break a lost fight and heal.
            (Mode3::Elim, MatchMode::Elimination) => Some(GrenadeKind::Smoke),
            // Kill race: incendiary denies ground with no fuse to time (measured 4.48 vs 5.40
            // avg_rank against frag over 60 seeds).
            (Mode3::Loadout, MatchMode::LoadoutDeathmatch) => Some(GrenadeKind::Incendiary),
            _ => None,
        }
    }

    fn choose_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let weapons = skirmish_weapons();
        best_weapon(board, &weapons, fallback, self.mode)
    }

    fn choose_respawn_throwable(
        &self,
        board: &Board,
        _mode: MatchMode,
        fallback: GrenadeKind,
    ) -> GrenadeKind {
        let density = board.density();
        if density <= 16 {
            GrenadeKind::Smoke
        } else if density >= 26 {
            GrenadeKind::Incendiary
        } else {
            fallback
        }
    }

    /// Weapon-lockout aware respawn pick: strictly from `unlocked` (never a locked gun, which the
    /// engine would silently replace), preferring a class no teammate is carrying.
    fn choose_tdm_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        unlocked: &[WeaponKind],
        teammate_weapons: &[WeaponKind],
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        if unlocked.is_empty() {
            return fallback;
        }
        let density = (board.density() as f32 / 100.0).clamp(0.0, 1.0);
        let reach_mult = ((board.side() as f32 * TILE) / 640.0).clamp(0.5, 4.0);
        let mut best = unlocked[0];
        let mut best_score = f32::NEG_INFINITY;
        for &w in unlocked {
            let spec = weapon_spec(w);
            if spec.is_melee {
                continue;
            }
            let mut score = score_weapon(spec, density, None, Mode3::Loadout)
                + (spec.range / 600.0).clamp(0.0, 1.0) * 2.0 * (reach_mult - 1.0);
            if !teammate_weapons
                .iter()
                .any(|&tw| weapon_class(tw) == spec.class)
            {
                score += TDM_DIVERSITY_BONUS;
            }
            if score > best_score {
                best_score = score;
                best = w;
            }
        }
        if best_score == f32::NEG_INFINITY {
            unlocked
                .iter()
                .copied()
                .find(|&w| !weapon_spec(w).is_melee)
                .unwrap_or(fallback)
        } else {
            best
        }
    }

    /// Opening deployment: cover first, weapon-range fit second, never stacked on an ally —
    /// group inside the support band but keep at least `TDM_STACK_TILES` apart (splash + body
    /// blocking make a stacked deployment strictly bad).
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
        let class = weapon_class(weapon);
        let side = board.side() as f32;
        let mid = side * 0.5;
        let max_dist = (mid * std::f32::consts::SQRT_2).max(1.0);

        let mut ally_centroid = Vec2::ZERO;
        let mut ally_count = 0usize;
        for &idx in ally_choices {
            if let Some(&tile) = spawn_points.get(idx) {
                ally_centroid += vec2(tile.x as f32 + 0.5, tile.y as f32 + 0.5);
                ally_count += 1;
            }
        }
        if ally_count > 0 {
            ally_centroid /= ally_count as f32;
        }

        let mut best_idx = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, &tile) in spawn_points.iter().enumerate() {
            if ally_choices.contains(&idx) {
                continue;
            }
            let mut cover = 0i32;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    if matches!(
                        board.cell_kind(tile + ivec2(dx, dy)),
                        CellKind::StoneHigh
                            | CellKind::StoneLow
                            | CellKind::WoodHigh
                            | CellKind::WoodLow
                    ) {
                        cover += 1;
                    }
                }
            }
            let p = vec2(tile.x as f32 + 0.5, tile.y as f32 + 0.5);
            let dist_frac = (p.distance(Vec2::splat(mid)) / max_dist).clamp(0.0, 1.0);
            let range_pref = match class {
                WeaponClass::Sniper => dist_frac * 2.4,
                WeaponClass::Rifle => (1.0 - (dist_frac - 0.55).abs() * 2.0) * 1.4,
                WeaponClass::Shotgun
                | WeaponClass::Smg
                | WeaponClass::Spear
                | WeaponClass::Dagger => (1.0 - dist_frac) * 2.0,
                WeaponClass::Pistol => (1.0 - dist_frac) * 1.2,
            };
            let mut score = (cover as f32).min(4.0) * 0.8 + range_pref;
            if ally_count > 0 {
                let d = p.distance(ally_centroid);
                score += if d < TDM_STACK_TILES * TILE {
                    -4.5
                } else if d < TDM_GROUP_TILES * TILE {
                    2.4
                } else {
                    -0.6
                };
            }
            if score > best_score {
                best_score = score;
                best_idx = idx;
            }
        }
        best_idx
    }

    /// The control-point shop is out of scope for this build: defer to the engine auto-buyer.
    fn choose_shop_purchases(
        &mut self,
        _board: &Board,
        _shop: ShopSnapshot,
    ) -> Option<Vec<ShopItem>> {
        None
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        match msg.packet.signal {
            TeamSignal::FocusTarget => {
                if let Some(id) = msg.packet.target_id {
                    self.focus_id = Some(id);
                    self.focus_until = msg.time + 4.0;
                }
                if let Some(p) = msg.packet.pos {
                    self.last_enemy_pos = Some(p);
                    self.last_enemy_seen = msg.time;
                }
            }
            TeamSignal::EnemySpotted => {
                if let Some(p) = msg.packet.pos {
                    self.last_enemy_pos = Some(p);
                    self.last_enemy_seen = msg.time;
                }
            }
            TeamSignal::NeedBackup => {
                if let Some(p) = msg.packet.pos {
                    self.backup_pos = Some(p);
                    self.backup_until = msg.time + 6.0;
                }
            }
            _ => {}
        }
    }

    fn on_sound(&mut self, _level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        self.brain.on_sound(self.level, self_pos, event, time);
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        self.brain.on_hit(from_dir, time);
        // Shot from an angle we did not expect: reopen the fight/flee decision.
        self.commit_until = time + 0.25;
        self.commit_fight = false;
    }

    fn on_kill_event(
        &mut self,
        self_id: usize,
        killer: usize,
        victim: usize,
        killer_weapon: WeaponKind,
    ) {
        self.brain
            .on_kill_event(self_id, killer, victim, killer_weapon);
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.brain.on_respawn(spawn);
        self.swap_cooldown = 0.0;
        self.last_enemy_pos = None;
        self.last_enemy_seen = -100.0;
        self.commit_until = -100.0;
        self.commit_fight = false;
        self.next_radio = -100.0;
        self.next_drop = -100.0;
        self.focus_id = None;
        self.focus_until = -100.0;
        self.backup_pos = None;
        self.backup_until = -100.0;
        self.nav.valid = false;
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        self.swap_cooldown = (self.swap_cooldown - obs.dt).max(0.0);

        if let Some(nearest) = nearest_enemy(obs) {
            self.last_enemy_pos = Some(nearest.pos);
            self.last_enemy_seen = obs.time;
        }

        let mut input = self.brain.drive(obs);
        let density = self.map_density(obs);

        // ---- economy -------------------------------------------------------
        let (interact_now, nearby_loot) = self.want_interact(obs, density);
        if interact_now {
            input.interact = true;
        } else if let Some(goal) = nearby_loot
            && input.movement.length_squared() < 0.05
        {
            input.movement = (goal - obs.pos).normalize_or_zero();
        }

        if let Some(slot_idx) = self.pick_switch_slot(obs, density) {
            input.switch_slot = Some(slot_idx);
            self.swap_cooldown = 1.0;
        }

        if let Some(throw_req) = self.try_tactical_throw(obs) {
            input.throw_grenade = Some(throw_req);
        }

        // ---- mode ----------------------------------------------------------
        match self.mode {
            Mode3::Elim => {
                self.elim_policy(obs, density, &mut input);
                if obs.hp < 7.2
                    && obs.standing.alive_fighters > 2
                    && obs.visible_enemies.is_empty()
                {
                    input.run = false;
                }
            }
            Mode3::Loot | Mode3::Loadout => self.deathmatch_press(obs, &mut input),
        }

        // ---- team ----------------------------------------------------------
        self.engage_stance(obs, &mut input);
        self.team_layer(obs, &mut input);

        input
    }
}
