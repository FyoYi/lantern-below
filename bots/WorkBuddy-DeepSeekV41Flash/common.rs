//! `WorkBuddy-DeepSeekV41Flash` — shared tactical layer for the three-mode bot package.
//!
//! Design contract:
//! * The engine's own `BotBrain` (Hard tier) stays the *executor*: aim leading, turn-rate,
//!   trigger cadence, peek/retreat micro and tile navigation are already excellent there.
//! * This module is the *commander*: it decides **whether to fight at all**, **where to go**,
//!   **what to pick up**, **which slot to hold**, **when to spend a throwable**, **where to
//!   deploy**, and **what to tell the squad**, then rewrites a subset of `BotInput`.
//!
//! Mode doctrine (matches the actual scoreboard rules in `Battle::rankings_into`):
//! * `Elim`    – ranking is `alive > later death > kills > damage`, i.e. survival is the score.
//!               Fight only with a clear edge, otherwise break line of sight and farm armour.
//! * `Loot`    – everyone spawns on a dagger: crate rush, then kill race with a real gun.
//! * `Loadout` – self-owned loadout: best gun for map density, then constant pressure for kills.
//!
//! Team doctrine (used whenever `team_state.team_size > 1`, i.e. real TDM):
//! * 战前部署 picks a cover-weighted, ally-separated spawn instead of stacking on one tile.
//! * 武器锁定 (`unlocked`) is scored with a squad-diversity penalty so the squad never fields
//!   four identical barrels while a perfectly good alternative sits unlocked.
//! * 友伤规避: every frag / incendiary target is validated against ally positions *and* the
//!   throw lane; the trigger is held whenever an ally body sits on the bullet line.
//! * 电台: `EnemySpotted` / `FocusTarget` / `NeedBackup` / `AssignFlank` are emitted on a
//!   deliberately slow cadence, and incoming orders steer the roam goal.
//!
//! Every weapon decision is data driven through `weapon_spec()` / `available_weapon_specs()`,
//! so a firearm added to the catalog later is scored automatically (no exhaustive `WeaponKind`
//! match anywhere in this file).

#![allow(dead_code)]

use crate::bots::sdk::*;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub(crate) const SDK_VERSION: u32 = 1;

/// Fire spread radius of an incendiary (see `config/combat.json`; not re-exported by the SDK).
const FIRE_RADIUS: f32 = 70.0;
/// Ally bodies closer than this to our bullet line make us hold fire (they block the shot).
const ALLY_LANE_PAD: f32 = 13.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode3 {
    Elim,
    Loot,
    Loadout,
}

impl Mode3 {
    pub(crate) const fn is_dm(self) -> bool {
        matches!(self, Mode3::Loot | Mode3::Loadout)
    }
}

const fn self_mode_elim(mode: Mode3) -> bool {
    matches!(mode, Mode3::Elim)
}

fn density_of(board: &Board) -> f32 {
    (board.density() as f32 / 100.0).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------------------------
// Weapon valuation (forward compatible: only `WeaponSpec` numbers are used)
// ---------------------------------------------------------------------------------------------

/// Fraction of pellets that actually connect at `dist`.
///
/// The balance pass moved shotguns to 8 small pellets with a default 20° cone: raw `pellets * damage`
/// looks like the best dps in the game, but at 200px the cone is already ~60px wide, so only a
/// third of the pellets land on a body. Modelling that is the difference between "always pick
/// the shotgun" and picking the right barrel for the map.
fn pellet_frac(spec: WeaponSpec, dist: f32) -> f32 {
    if spec.pellets <= 1 {
        return 1.0;
    }
    let half = (spec.spread_deg.to_radians() * 0.5).tan().max(0.02);
    let cone = dist * half;
    (14.0 / (cone + 8.0)).clamp(0.15, 1.0)
}

/// Typical engagement distance for weapon *selection* (no enemy in sight yet).
pub(crate) fn typical_range(board: &Board) -> f32 {
    (board.size() * 0.24).clamp(140.0, 330.0)
}

/// Half-width of a body hitbox, in pixels: the yardstick a spread cone is measured against.
const BODY_HALF: f32 = 5.2;
/// Distance assumed when no contact is visible (drop valuation, spawn-time picks).
const NOMINAL_DIST: f32 = 210.0;

/// Fraction of single-bullet rounds that land on a body at `dist`.
///
/// Two live mechanics decide this and neither is in `estimated_dps`:
/// * the muzzle cone widens linearly with distance (a 2° SMG is a 7 px circle at 210 px),
/// * a slow round arrives late: at 800 px/s the shot reaches 210 px in 0.26 s, and a target
///   that is strafing at 120 px/s has moved ~31 px away from the lead point by then, which is
///   three body widths. That is why the 20 rounds/s v9 loses the DPS race to the carbine
///   despite a nominal 44 vs 26 damage per second.
fn hit_frac(spec: WeaponSpec, dist: f32) -> f32 {
    if spec.pellets > 1 {
        return pellet_frac(spec, dist);
    }
    let cone = dist * (spec.spread_deg * 0.5).to_radians().tan().max(0.0005);
    let spread_hit = (BODY_HALF / (cone + 2.2)).clamp(0.15, 1.0);
    let flight = dist / spec.projectile_speed.max(120.0);
    let lead_hit = (1.0 - (flight - 0.10).max(0.0) * 1.45).clamp(0.45, 1.0);
    spread_hit * lead_hit
}

pub(crate) fn score_gun(spec: WeaponSpec, density: f32, dist: Option<f32>, mode: Mode3) -> f32 {
    if spec.is_melee {
        return match dist {
            Some(d) if d <= spec.range + 5.0 => 3.0,
            _ => -40.0,
        };
    }

    let acc = (6.0 - spec.aim_spread_deg).clamp(0.0, 6.0);
    let reach = (spec.range / 400.0).clamp(0.25, 1.0);
    // Damage per full magazine cycle, reload included: this is what actually kills people
    // (a 5-round sniper has great burst dps but terrible sustain), then discounted by the
    // fraction of rounds that can physically connect at that distance.
    let cap = f32::from(spec.capacity).max(1.0);
    let cycle = cap * spec.fire_interval + spec.reload_time;
    let frac = hit_frac(spec, dist.unwrap_or(NOMINAL_DIST));
    let sustain = (cap * spec.damage_per_shot * frac / cycle.max(0.1)).clamp(0.0, 40.0);

    let mut s = sustain * 2.2
        + reach * 8.0
        + acc * 0.8
        + if spec.is_automatic { 1.5 } else { 0.0 }
        + spec.move_scale * 2.0
        + (cap / 12.0).clamp(0.0, 2.0);
    if self_mode_elim(mode) {
        // Survival: one-shot punch and reach matter a bit more, magazine endurance less.
        s += spec.damage_per_shot * 1.0 + reach * 1.6 - (cap / 12.0).clamp(0.0, 2.0) * 0.5;
        // A single round that removes a whole health bar collapses the 0.5 s trade into one
        // click. `estimated_dps` cannot see that: the sniper is the best elim barrel even
        // though its sustained dps is the worst in the game (measured 45% vs 25% win rate).
        if spec.pellets <= 1 && spec.damage_per_shot >= HP {
            s += 9.0;
        }
    }

    if spec.pellets > 1 {
        s += density * 4.0 + 1.4;
    }
    if let Some(d) = dist {
        if spec.range + 10.0 < d {
            s -= 24.0;
        } else {
            s += 4.0;
        }
        if d < 125.0 && (spec.pellets > 1 || spec.is_automatic) {
            s += 2.6;
        } else if d > 230.0 && spec.range >= d + 50.0 {
            s += acc * 0.7 + 1.4;
        }
    }
    s
}

pub(crate) fn best_gun(
    board: &Board,
    available: &[WeaponKind],
    fallback: WeaponKind,
    mode: Mode3,
) -> WeaponKind {
    let density = density_of(board);
    let typical = typical_range(board);
    available
        .iter()
        .copied()
        .filter(|&k| !weapon_spec(k).is_melee)
        .max_by(|&a, &b| {
            score_gun(weapon_spec(a), density, Some(typical), mode)
                .total_cmp(&score_gun(weapon_spec(b), density, Some(typical), mode))
        })
        .unwrap_or(fallback)
}

// ---------------------------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------------------------

fn nearest_enemy<'a>(obs: &BotView<'a>) -> Option<&'a VisibleEnemy> {
    obs.visible_enemies.iter().min_by(|a, b| {
        a.pos
            .distance_squared(obs.pos)
            .total_cmp(&b.pos.distance_squared(obs.pos))
    })
}

/// True when we play a real multi-member team (legacy FFA / duel reports `team_size == 1`).
fn team_mode(obs: &BotView<'_>) -> bool {
    if matches!(obs.team_state.play_mode, PlayMode::Legacy) {
        return false;
    }
    let size = usize::from(obs.team_state.team_size);
    // A "team" of everyone is just FFA: only use squad logic when bodies exist outside it.
    if size < 2 || obs.standing.total_fighters <= size || obs.teammates.is_empty() {
        return false;
    }
    // Belt and braces: never treat a visible enemy as a squadmate (legacy lobbies report a
    // `team_size` even when every slot is its own faction).
    !obs.teammates
        .iter()
        .any(|a| obs.visible_enemies.iter().any(|e| e.id == a.id))
}

/// Lowest `seg_dist` from any ally body to our shot lane, or `f32::INFINITY` when clear.
fn ally_lane_clearance(obs: &BotView<'_>, to: Vec2) -> (f32, Vec2) {
    let mut worst = f32::INFINITY;
    let mut at = Vec2::ZERO;
    for a in obs.teammates {
        let d = seg_dist(obs.pos, to, a.pos);
        if d < worst {
            worst = d;
            at = a.pos;
        }
    }
    (worst, at)
}

/// Are allies safe from a blast centred on `target` (both the point and the throw lane)?
fn blast_hits_ally(obs: &BotView<'_>, target: Vec2, radius: f32) -> bool {
    for a in obs.teammates {
        if a.pos.distance(target) <= radius + 12.0 {
            return true;
        }
        // The grenade flies over the lane; a landing short of the target still hurts.
        if seg_dist(obs.pos, target, a.pos) <= radius * 0.75 && a.pos.distance(obs.pos) < target.distance(obs.pos) + 40.0 {
            return true;
        }
    }
    false
}

/// Tuning switches (`WB_LAYER=noflee|nomove|bare|raw`), read once; unset = full doctrine.
/// `raw` bypasses the whole commander layer and hands the frame straight back to the engine.
#[derive(Clone, Copy)]
struct LayerCfg {
    flee: bool,
    route: bool,
    raw: bool,
}

fn layer_cfg() -> LayerCfg {
    static CFG: std::sync::OnceLock<LayerCfg> = std::sync::OnceLock::new();
    *CFG.get_or_init(|| {
        let raw = std::env::var("WB_LAYER").unwrap_or_default();
        let raw = raw.trim().to_ascii_lowercase();
        LayerCfg {
            flee: !matches!(raw.as_str(), "noflee" | "bare" | "nomove"),
            route: !matches!(raw.as_str(), "nomove" | "bare"),
            raw: raw == "raw",
        }
    })
}

fn nearest_enemy_dist(obs: &BotView<'_>) -> Option<f32> {
    nearest_enemy(obs).map(|e| obs.pos.distance(e.pos))
}

/// Dev switch: force a gun family in both initial and respawn selection (`WB_FORCE_GUN=carbine`).
fn forced_gun() -> Option<WeaponKind> {
    static G: std::sync::OnceLock<Option<WeaponKind>> = std::sync::OnceLock::new();
    *G.get_or_init(|| {
        let raw = std::env::var("WB_FORCE_GUN").ok()?.trim().to_ascii_lowercase();
        skirmish_weapons()
            .into_iter()
            .find(|&w| weapon_label_match(w, &raw))
    })
}

fn weapon_label_match(kind: WeaponKind, needle: &str) -> bool {
    let spec = weapon_spec(kind);
    if spec.is_melee {
        return false;
    }
    match needle {
        "carbine" | "ar" => (380.0..500.0).contains(&spec.range),
        "smg" | "v9" => spec.is_automatic && spec.range < 340.0,
        "sniper" | "rifle" => spec.range >= 600.0,
        "shotgun" => spec.pellets > 1,
        "crossbow" => spec.range < 300.0 && !spec.is_automatic,
        _ => false,
    }
}

fn seg_dist(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1.0 {
        return a.distance(p);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

const DIRS16: usize = 16;

// ---------------------------------------------------------------------------------------------
// Spawn point valuation (pre-match deployment)
// ---------------------------------------------------------------------------------------------

/// Scores one tactical spawn tile for a given weapon class.
/// Cover-dense, ally-separated, and shaped around the weapon's comfortable engagement band.
fn spawn_score(board: &Board, tile: IVec2, class: WeaponClass, ally_tiles: &[IVec2]) -> f32 {
    let p = center(tile);
    let mut cover = 0.0;
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            if dx == 0 && dy == 0 {
                continue;
            }
            if board.wall(tile + ivec2(dx, dy)) {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                cover += 1.0 / (0.4 + d * 0.32);
            }
        }
    }
    let side = board.side() as f32;
    let max_r = (side * 0.5 * std::f32::consts::SQRT_2).max(1.0);
    let dist_frac = (p.distance(vec2(side * 0.5, side * 0.5)) / max_r).clamp(0.0, 1.0);

    // Long unobstructed rays = sniper lanes; tight alleys = smg/shotgun rooms.
    let mut lanes = 0;
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        if board.clearance(p, vec2(a.cos(), a.sin()), 280.0) > 210.0 {
            lanes += 1;
        }
    }

    let shape = match class {
        WeaponClass::Sniper => dist_frac * 2.3 + lanes as f32 * 0.30 + cover * 0.30,
        WeaponClass::Rifle => {
            (1.0 - (dist_frac - 0.55).abs() * 2.0) * 1.25 + cover * 0.42 + lanes as f32 * 0.08
        }
        WeaponClass::Pistol => (1.0 - dist_frac) * 1.1 + cover * 0.55,
        _ => (1.0 - dist_frac) * 1.55 + cover * 0.65 + lanes as f32 * 0.04,
    };

    let mut ally_pen = 0.0;
    for at in ally_tiles {
        let d = center(*at).distance(p);
        if d < 72.0 {
            ally_pen += 7.0;
        } else if d < 128.0 {
            ally_pen += 2.2;
        } else if d > 460.0 {
            ally_pen += 0.6; // a lone wolf is a free kill; stay inside supporting distance
        }
    }
    cover * 0.55 + shape - ally_pen
}

pub(crate) struct Tactician {
    mode: Mode3,
    level: Level,
    brain: BotBrain,
    // Slot bookkeeping.
    swap_cd: f32,
    // Enemy memory (fair: only what we saw/heard ourselves).
    seen_pos: Option<Vec2>,
    seen_vel: Vec2,
    seen_hp: f32,
    seen_at: f32,
    heard_pos: Option<Vec2>,
    heard_at: f32,
    hurt_at: f32,
    // Sticky decisions so the bot does not flap between fight and flee every frame.
    commit_until: f32,
    commit_fight: bool,
    // Goal caches.
    flee: Option<(Vec2, f32)>,
    roam: Option<(Vec2, f32)>,
    loot: Option<(Vec2, f32)>,
    // Stuck detection.
    last_pos: Vec2,
    still: f32,
    nudge_until: f32,
    nudge_dir: Vec2,
    // Squad radio bookkeeping.
    radio_cd: f32,
    report_cd: f32,
    flank_cd: f32,
    order_pos: Option<Vec2>,
    order_until: f32,
    drop_cd: f32,
    last_spawn_pick: usize,
    patrol_goal: Option<Vec2>,
    patrol_at: f32,
}

impl Tactician {
    pub(crate) fn new(ctx: BotContext, mode: Mode3) -> Self {
        Self {
            mode,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
            swap_cd: 0.0,
            seen_pos: None,
            seen_vel: Vec2::ZERO,
            seen_hp: HP,
            seen_at: -100.0,
            heard_pos: None,
            heard_at: -100.0,
            hurt_at: -100.0,
            commit_until: -100.0,
            commit_fight: false,
            flee: None,
            roam: None,
            loot: None,
            last_pos: ctx.spawn,
            still: 0.0,
            nudge_until: -100.0,
            nudge_dir: Vec2::ZERO,
            radio_cd: -100.0,
            report_cd: -100.0,
            flank_cd: -100.0,
            order_pos: None,
            order_until: -100.0,
            drop_cd: -100.0,
            last_spawn_pick: 0,
            patrol_goal: None,
            patrol_at: -100.0,
        }
    }

    fn gun_score(&self, spec: WeaponSpec, density: f32, dist: Option<f32>) -> f32 {
        score_gun(spec, density, dist, self.mode)
    }

    fn free_primary(&self, obs: &BotView<'_>) -> Option<usize> {
        [SLOT_PRIMARY_1, SLOT_PRIMARY_2]
            .into_iter()
            .find(|&i| obs.loadout_slots[i].is_none())
    }

    /// Threat positions we still believe in: live contacts plus a short-lived sighting memory.
    /// Writes into a caller-owned buffer so the hot path never allocates.
    fn threats_into(&self, obs: &BotView<'_>, out: &mut [Vec2; MAX_SLOTS + 1]) -> usize {
        let mut n = 0usize;
        for e in obs.visible_enemies {
            if n >= out.len() {
                break;
            }
            out[n] = e.pos;
            n += 1;
        }
        if n == 0
            && let Some(p) = self.seen_pos
            && obs.time - self.seen_at < 9.0
        {
            out[0] = p + self.seen_vel * (obs.time - self.seen_at).min(1.0);
            n = 1;
        }
        n
    }

    // --- movement planning -------------------------------------------------------------------

    /// Pick a heading that maximises distance to every known threat and prefers broken LOS.
    fn flee_dir(&mut self, obs: &BotView<'_>, threats: &[Vec2], bias: Vec2) -> Vec2 {
        if let Some((dir, until)) = self.flee
            && obs.time < until
            && dir != Vec2::ZERO
        {
            return dir;
        }
        let mut best = Vec2::ZERO;
        let mut best_score = f32::NEG_INFINITY;
        for i in 0..DIRS16 {
            let ang = i as f32 * std::f32::consts::TAU / DIRS16 as f32;
            let dir = vec2(ang.cos(), ang.sin());
            let clear = obs.board.clearance(obs.pos, dir, 170.0);
            if clear < 30.0 {
                continue;
            }
            let probe = obs.pos + dir * clear.min(120.0);
            let mut score = bias.dot(dir) * 1.4 + (clear / 170.0) * 1.2;
            for t in threats {
                score += (probe.distance(*t) / 110.0).min(3.5);
                if !has_los(obs.board, probe, *t, false) {
                    score += 1.5;
                }
            }
            if score > best_score {
                best_score = score;
                best = dir;
            }
        }
        let dir = if best_score == f32::NEG_INFINITY { bias } else { best };
        self.flee = Some((dir, obs.time + 0.20));
        dir
    }

    /// Best reachable cover step: only returns a heading when it genuinely breaks the sight line
    /// (or when the threat is far enough that plain distance works as an escape).
    fn escape_dir(&mut self, obs: &BotView<'_>, threat: Vec2) -> Option<Vec2> {
        if let Some((dir, until)) = self.flee
            && obs.time < until
        {
            return (dir != Vec2::ZERO).then_some(dir);
        }
        let here = cell(obs.pos);
        let mut best: Option<(f32, Vec2)> = None;
        for dy in -3..=3 {
            for dx in -3..=3 {
                let q = here + ivec2(dx, dy);
                if !obs.board.in_bounds(q) || obs.board.wall(q) {
                    continue;
                }
                let c = center(q);
                let d = c.distance(obs.pos);
                if !(14.0..=104.0).contains(&d) {
                    continue;
                }
                if has_los(obs.board, c, threat, false) {
                    continue;
                }
                // Prefer the closest cover that also steps away from the shooter.
                let score = d - (c.distance(threat) - obs.pos.distance(threat)) * 0.4;
                if best.is_none_or(|(bs, _)| score < bs) {
                    best = Some((score, c));
                }
            }
        }
        let dir = match best {
            Some((_, target)) => {
                let wp = obs.board.waypoint(obs.pos, target);
                let v = wp - obs.pos;
                (v.length_squared() > 1.0).then(|| v.normalize_or_zero())
            }
            None => {
                if obs.pos.distance(threat) > 250.0 {
                    self.flee = None;
                    let away = (obs.pos - threat).normalize_or_zero();
                    Some(self.flee_dir(obs, &[threat], away))
                } else {
                    None
                }
            }
        };
        self.flee = Some((dir.unwrap_or(Vec2::ZERO), obs.time + 0.25));
        dir
    }

    /// Systematic sweep: every few seconds walk to the walkable 3x3 anchor furthest from us.
    /// With the enlarged maps a passive bot simply never meets anyone, which zeroes both damage
    /// and any tie-break that depends on it.
    fn sweep_goal(&mut self, obs: &BotView<'_>) -> Vec2 {
        let size = obs.board.size();
        if self.patrol_goal.is_none() || obs.time >= self.patrol_at {
            let mut best = None;
            let mut best_d = -1.0f32;
            for gy in 0..3 {
                for gx in 0..3 {
                    let p = vec2(
                        size * (gx as f32 + 0.5) / 3.0,
                        size * (gy as f32 + 0.5) / 3.0,
                    );
                    let q = cell(p);
                    if !obs.board.in_bounds(q) || obs.board.wall(q) {
                        continue;
                    }
                    let d = p.distance(obs.pos);
                    if d > best_d {
                        best_d = d;
                        best = Some(p);
                    }
                }
            }
            self.patrol_goal = best;
            self.patrol_at = obs.time + 7.0;
        }
        self.patrol_goal
            .unwrap_or_else(|| vec2(size * 0.5, size * 0.5))
    }

    /// Elimination roaming: the grid point that is furthest from anything we know about.
    fn quiet_goal(&mut self, obs: &BotView<'_>) -> Vec2 {
        if let Some((p, until)) = self.roam
            && obs.time < until
        {
            return p;
        }
        let mut buf = [Vec2::ZERO; MAX_SLOTS + 1];
        let n = self.threats_into(obs, &mut buf);
        let threats = &buf[..n];
        let size = obs.board.size();
        let mut best = obs.pos;
        let mut best_score = f32::NEG_INFINITY;
        for gy in 1..5 {
            for gx in 1..5 {
                let p = vec2(size * gx as f32 / 5.0, size * gy as f32 / 5.0);
                let q = cell(p);
                if !obs.board.in_bounds(q) || obs.board.wall(q) {
                    continue;
                }
                let mut score = -obs.pos.distance(p) / 300.0;
                for t in threats {
                    score += (p.distance(*t) / 110.0).min(4.0);
                    if !has_los(obs.board, p, *t, false) {
                        score += 1.0;
                    }
                    // Do not pick a "quiet" corner whose walking line runs past a contact.
                    let lane = seg_dist(obs.pos, p, *t);
                    if lane < 170.0 {
                        score -= (170.0 - lane) / 55.0;
                    }
                }
                if threats.is_empty() {
                    // Nothing known: patrol outward instead of hugging a random corner.
                    score += p.distance(obs.pos) / 900.0;
                }
                if score > best_score {
                    best_score = score;
                    best = p;
                }
            }
        }
        self.roam = Some((best, obs.time + 2.0));
        best
    }

    /// Squad-augmented roaming: an active order overrides aimless drifting in TDM.
    fn team_goal(&self, obs: &BotView<'_>) -> Option<Vec2> {
        if !team_mode(obs) || obs.time > self.order_until {
            return None;
        }
        let p = self.order_pos?;
        (obs.pos.distance(p) > 70.0).then_some(p)
    }

    /// Deathmatch hunting: fresh sighting > needed loot > stale sighting > crate > map centre.
    fn hunt_goal(&mut self, obs: &BotView<'_>) -> Vec2 {
        let seen_fresh = obs.time - self.seen_at;
        let gear_ok = obs.armor.level >= ArmorLevel::Lv1 || obs.time > 45.0;
        // A live trail always beats walking to a box: kills are the only scoreboard that matters.
        if let Some(p) = self.seen_pos
            && seen_fresh < 6.0
            && gear_ok
        {
            return p + self.seen_vel * seen_fresh.min(0.7);
        }
        // Gunfire / footstep trail: the cheapest way to find a fight is to walk at the noise.
        if let Some(p) = self.heard_pos
            && obs.time - self.heard_at < 7.0
            && obs.pos.distance(p) > 60.0
            && obs.hp >= 6.0
        {
            return p;
        }
        if let Some(p) = self.useful_loot(obs)
            && obs.pos.distance(p) < 240.0
        {
            return p;
        }
        if let Some(p) = self.team_goal(obs) {
            return p;
        }
        if let Some(p) = self.seen_pos
            && seen_fresh < 15.0
        {
            return p + self.seen_vel * seen_fresh.min(0.7);
        }
        if let Some(c) = obs.visible_crates.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }) {
            return c.pos;
        }
        self.sweep_goal(obs)
    }

    // --- looting -----------------------------------------------------------------------------

    fn drop_value(&self, obs: &BotView<'_>, d: &DropInfo, density: f32) -> f32 {
        if d.ttl < 1.0 {
            return 0.0;
        }
        // Scored at map scale, not at crate range: measuring loot guns at 140 px made the bot
        // over-value close-quarters barrels and dropped FFA from ~57 to ~33 (6 seeds).
        let reach: Option<f32> = None;
        let cur = weapon_spec(obs.weapon_kind);
        let cur_score = self.gun_score(cur, density, reach);
        let mut v = 0.0;
        if let Some(armor) = d.armor
            && armor.is_upgrade_over(obs.armor)
        {
            // Armour is effective HP (Lv3 absorbs 15 points vs a 12 point health bar).
            v += match armor.level {
                ArmorLevel::Lv3 => 6.0,
                ArmorLevel::Lv2 => 11.0,
                _ => 15.0,
            };
            if self.mode == Mode3::Elim {
                v += 2.0;
            }
        }
        if let Some((gkind, _)) = d.throwable {
            let want = match obs.throwable {
                None => true,
                Some((held, count)) => held == gkind && count < MAX_THROWABLE_STACK,
            };
            if want {
                v += if gkind == GrenadeKind::Frag { 4.0 } else { 2.6 };
            }
        }
        if let Some(w) = d.weapon {
            let spec = weapon_spec(w);
            if !spec.is_melee {
                if cur.is_melee {
                    v += 12.0;
                } else {
                    let gain = self.gun_score(spec, density, reach) - cur_score;
                    // With a free primary slot the pickup can be *stashed* (`pickup_replace_slot`),
                    // so even a sidegrade is worth walking over.
                    if self.free_primary(obs).is_some() {
                        if gain > -1.0 {
                            v += 4.0 + (gain * 0.5).clamp(-2.0, 8.0);
                        }
                    } else if gain > 2.0 {
                        v += (gain * 0.8).min(13.0);
                    }
                }
            }
        }
        v
    }

    fn crate_wanted(&self, obs: &BotView<'_>) -> bool {
        weapon_spec(obs.weapon_kind).is_melee
            || self.free_primary(obs).is_some()
            // Early vest is worth a detour; late-game a Lv2 vest is not worth leaving the fight.
            || obs.armor.level < ArmorLevel::Lv2
            || obs.throwable.is_none()
    }

    /// Best pickup worth walking to, refreshed into `self.loot`.
    fn useful_loot(&mut self, obs: &BotView<'_>) -> Option<Vec2> {
        if let Some((p, until)) = self.loot
            && obs.time < until
            && obs.pos.distance(p) > INTERACT_RADIUS * 0.6
        {
            return Some(p);
        }
        let density = density_of(obs.board);
        let mut best: Option<(f32, Vec2)> = None;
        for d in obs.visible_drops {
            let v = self.drop_value(obs, d, density);
            if v <= 0.5 {
                continue;
            }
            let dist = obs.pos.distance(d.pos);
            if dist > 420.0 {
                continue;
            }
            let prio = v - dist / 55.0;
            if best.is_none_or(|(b, _)| prio > b) {
                best = Some((prio, d.pos));
            }
        }
        if self.crate_wanted(obs)
            && let Some(c) = obs.visible_crates.iter().min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })
        {
            let dist = obs.pos.distance(c.pos);
            if dist <= 420.0 {
                let prio = 5.0 - dist / 60.0;
                if best.is_none_or(|(b, _)| prio > b) {
                    best = Some((prio, c.pos));
                }
            }
        }
        let goal = best.map(|(_, p)| p);
        self.loot = goal.map(|p| (p, obs.time + 2.5));
        goal
    }

    /// Press `interact` when something genuinely useful is already inside reach.
    fn apply_interact(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let enemy_near = nearest_enemy_dist(obs);
        let guarded = |limit: f32| enemy_near.is_none_or(|d| d > limit);

        let density = density_of(obs.board);
        let mut best_drop: Option<(f32, Vec2)> = None;
        for d in obs.visible_drops {
            if obs.pos.distance(d.pos) > INTERACT_RADIUS {
                continue;
            }
            let v = self.drop_value(obs, d, density);
            // Stashing into a free slot still re-equips through the loadout, so keep it out of
            // live duels entirely.
            if v > 0.5 && guarded(340.0) && best_drop.is_none_or(|(bv, _)| v > bv) {
                best_drop = Some((v, d.pos));
            }
        }
        if best_drop.is_some() {
            // Stash instead of swapping: a ground weapon normally overwrites the *active* slot,
            // which is exactly how a duel gets lost halfway through.
            input.pickup_replace_slot = self.free_primary(obs);
            input.interact = true;
            return;
        }
        if self.crate_wanted(obs)
            && guarded(340.0)
            && obs
                .visible_crates
                .iter()
                .any(|c| obs.pos.distance(c.pos) <= INTERACT_RADIUS)
        {
            input.interact = true;
        }
    }

    // --- weapon slots ------------------------------------------------------------------------

    fn best_backup(&self, obs: &BotView<'_>, density: f32, dist: Option<f32>) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for idx in 0..SLOT_THROWABLE {
            if idx == obs.active_slot {
                continue;
            }
            if let Some(SlotEntry {
                item: SlotItem::Weapon(w),
                ammo,
                ..
            }) = obs.loadout_slots[idx]
            {
                let spec = weapon_spec(w);
                if spec.is_melee || ammo.is_some_and(|r| r == 0) {
                    continue;
                }
                let s = self.gun_score(spec, density, dist);
                if best.is_none_or(|(_, b)| s > b) {
                    best = Some((idx, s));
                }
            }
        }
        best
    }

    fn pick_slot(&mut self, obs: &BotView<'_>, density: f32) -> Option<usize> {
        let enemy_dist = nearest_enemy_dist(obs);
        let cur = weapon_spec(obs.weapon_kind);
        let (idx, sc) = self.best_backup(obs, density, enemy_dist)?;

        if cur.is_melee {
            return Some(idx);
        }
        if enemy_dist.is_some_and(|d| d < 320.0) {
            let dry = obs.ammo.is_some_and(|(r, _)| r == 0);
            if dry {
                return Some(idx);
            }
            // Only re-arm onto a *clearly* better barrel, and never mid-reload: every switch
            // costs 0.35s of trigger time and can drop us into a 5-round sniper at 40px.
            let cur_sc = self.gun_score(cur, density, enemy_dist);
            let _ = sc;
            if cur_sc < 0.0 && !obs.reloading {
                return Some(idx);
            }
        }
        None
    }

    // --- throwables --------------------------------------------------------------------------

    fn plan_throw(&self, obs: &BotView<'_>) -> Option<GrenadeThrow> {
        let (kind, count) = obs.throwable?;
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return None;
        }
        let live = nearest_enemy(obs).filter(|e| !e.invuln);
        let friendly = team_mode(obs);
        // The throw wind-up is 0.42s while TTK is ~0.5s: never spend it inside someone's sights.
        let under_sights = live.is_some_and(|e| obs.pos.distance(e.pos) < 230.0 && !e.invuln);
        match kind {
            GrenadeKind::Frag => {
                let (target, hp) = match live {
                    Some(e) => (e.pos + e.velocity * 0.35, e.hp),
                    None => {
                        if obs.time - self.seen_at <= 2.2 {
                            (self.seen_pos?, 6.0)
                        } else {
                            return None;
                        }
                    }
                };
                let dist = obs.pos.distance(target);
                // Stay outside our own blast radius, stay inside throwing reach.
                if !(FRAG_RADIUS + 8.0..=MAX_THROW_RANGE).contains(&dist) {
                    return None;
                }
                // Frags now one-shot a full-health body: throw far more liberally than before,
                // but never into a squadmate's lap.
                if hp > 11.0 && dist > 200.0 {
                    return None;
                }
                if friendly && blast_hits_ally(obs, target, FRAG_RADIUS) {
                    return None;
                }
                if under_sights {
                    return None;
                }
                let flight = (0.36 + dist / 300.0).clamp(0.42, 1.0);
                Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: Some((flight + 0.12).clamp(0.45, FRAG_FUSE)),
                })
            }
            GrenadeKind::Smoke => {
                let hurt = obs.time - obs.last_hurt < 1.6;
                let under_fire = !obs.incoming_shots.is_empty();
                if !(obs.hp <= 7.0 || hurt || under_fire) {
                    return None;
                }
                let dir = live
                    .map(|e| (e.pos - obs.pos).normalize_or_zero())
                    .or_else(|| obs.incoming_shots.first().map(|s| s.dir))
                    .unwrap_or(obs.facing);
                // Smoke is mutual blindness: never drop it on top of a squadmate's firing lane.
                let target = obs.pos + dir * 46.0;
                if friendly && obs.teammates.iter().any(|a| a.pos.distance(target) < SMOKE_RADIUS) {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: Some(0.42),
                })
            }
            GrenadeKind::Incendiary => {
                let e = live?;
                let dist = obs.pos.distance(e.pos);
                if !(FRAG_RADIUS..=MAX_THROW_RANGE).contains(&dist) {
                    return None;
                }
                if friendly && blast_hits_ally(obs, e.pos, FIRE_RADIUS) {
                    return None;
                }
                if under_sights {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target: e.pos,
                    fuse: None,
                })
            }
        }
    }

    // --- squad coordination ------------------------------------------------------------------

    /// Hold the trigger when a squadmate body sits on our bullet line (bullets do not pass
    /// through allies), and strafe the opposite way to open the lane again.
    fn friendly_fire_guard(&mut self, obs: &BotView<'_>, target: Vec2, input: &mut BotInput) -> bool {
        if !team_mode(obs) || obs.teammates.is_empty() {
            return false;
        }
        let (clear, ally) = ally_lane_clearance(obs, target);
        if clear >= ALLY_LANE_PAD {
            return false;
        }
        // A teammate is closer to the muzzle than the enemy: shooting now is a wasted mag.
        if ally.distance(obs.pos) < target.distance(obs.pos) + 20.0 {
            input.held = false;
            input.pressed = false;
            let side = if (obs.id + obs.time as usize) % 2 == 0 {
                vec2(-obs.facing.y, obs.facing.x)
            } else {
                vec2(obs.facing.y, -obs.facing.x)
            };
            let away = seg_dist(obs.pos, target, ally);
            let dir = if side.dot(ally - obs.pos) > 0.0 { -side } else { side };
            let _ = away;
            if obs.board.clearance(obs.pos, dir, 40.0) > 26.0 {
                input.movement = dir;
            }
            return true;
        }
        false
    }

    /// Emit at most one radio packet per `TEAM_MSG_COOLDOWN`, only when it carries information.
    fn squad_radio(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if !team_mode(obs) || obs.time < self.radio_cd {
            return;
        }
        if let Some(e) = nearest_enemy(obs) {
            let dist = obs.pos.distance(e.pos);
            // Focus fire on a nearly-dead target we can actually see; otherwise just spot.
            if e.hp <= 3.5 && dist < 300.0 {
                input.team_message = Some(TeamPacket::quick(
                    TeamSignal::FocusTarget,
                    Some(e.pos),
                    Some(e.id),
                ));
                self.radio_cd = obs.time + TEAM_MSG_COOLDOWN * 3.0;
                return;
            }
            if obs.time >= self.report_cd {
                input.team_message = Some(TeamPacket::quick(
                    TeamSignal::EnemySpotted,
                    Some(e.pos),
                    Some(e.id),
                ));
                self.radio_cd = obs.time + TEAM_MSG_COOLDOWN * 2.0;
                self.report_cd = obs.time + 1.1;
                // Mid-range contact with a healthy squad: ask for a pincer instead of a
                // head-on trade. The waypoint is one flank-width to the contact's side.
                if obs.team_state.team_size >= 2 && obs.time >= self.flank_cd && obs.hp > 7.0 && dist > 170.0
                {
                    let side = if (obs.id + obs.time as usize) % 2 == 0 {
                        vec2(-(e.pos - obs.pos).y, (e.pos - obs.pos).x).normalize_or_zero()
                    } else {
                        vec2((e.pos - obs.pos).y, -(e.pos - obs.pos).x).normalize_or_zero()
                    };
                    let p = e.pos + side * 150.0;
                    input.team_message =
                        Some(TeamPacket::quick(TeamSignal::AssignFlank, Some(p), Some(e.id)));
                    self.flank_cd = obs.time + 9.0;
                }
                return;
            }
        }
        if obs.hp <= 5.0 && nearest_enemy_dist(obs).is_some_and(|d| d < 320.0) {
            input.team_message = Some(TeamPacket::quick(TeamSignal::NeedBackup, Some(obs.pos), None));
            self.radio_cd = obs.time + TEAM_MSG_COOLDOWN * 4.0;
        }
    }

    /// Hand a spare primary to a squadmate who is still holding a blade.
    fn share_gear(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        if !team_mode(obs) || obs.time < self.drop_cd || obs.time < self.radio_cd {
            return;
        }
        let needy = obs.teammates.iter().find(|a| {
            weapon_spec(a.weapon).is_melee && a.pos.distance(obs.pos) < 110.0
        });
        if needy.is_none() {
            return;
        }
        let spare = [SLOT_PRIMARY_2, SLOT_PRIMARY_1].into_iter().find(|&i| {
            i != obs.active_slot
                && matches!(
                    obs.loadout_slots[i],
                    Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        ammo,
                        ..
                    }) if !weapon_spec(w).is_melee && ammo != Some(0)
                )
        });
        let Some(slot) = spare else {
            return;
        };
        input.drop_item = Some(BotDropAction::Slot(slot));
        input.team_message = Some(TeamPacket::quick(TeamSignal::LootDrop, Some(obs.pos), None));
        self.drop_cd = obs.time + 9.0;
        self.radio_cd = obs.time + TEAM_MSG_COOLDOWN * 2.0;
    }

    // --- mode policies ------------------------------------------------------------------------

    fn elim_policy(
        &mut self,
        obs: &BotView<'_>,
        density: f32,
        brain_busy: bool,
        input: &mut BotInput,
    ) {
        let endgame = obs.standing.alive_fighters <= 2
            || (obs.standing.kills == 0 && obs.time > 90.0 && obs.standing.alive_fighters <= 3);

        if let Some(e) = nearest_enemy(obs) {
            let dist = obs.pos.distance(e.pos);
            let in_range = dist <= obs.range * 0.95 + 8.0;
            let my = self.gun_score(weapon_spec(obs.weapon_kind), density, Some(dist));
            let his = score_gun(weapon_spec(e.weapon), density, Some(dist), Mode3::Elim);
            let hp_adv = obs.hp - e.hp;

            if obs.time >= self.commit_until {
                let outnumbered = obs.visible_enemies.len() >= 2;
                self.commit_fight = (e.hp <= 2.8 && in_range && obs.hp >= 5.0)
                    || (hp_adv >= 2.5 && in_range)
                    || (my > his + 6.0 && !outnumbered && obs.hp >= 8.0)
                    || dist < 56.0
                    || endgame;
                self.commit_until = obs.time + 0.6;
            }
            let mut fight = self.commit_fight;
            if obs.visible_enemies.len() >= 2 && obs.hp < 6.0 {
                fight = false;
            }
            if e.invuln && !endgame {
                fight = false;
            }
            // TTK is ~0.5s in the current balance: anything except "let the executor duel" is
            // suicide. We only step in for the trigger discipline and for hopeless retreats.
            if fight {
                self.friendly_fire_guard(obs, e.pos, input);
                if dist < obs.range * 0.6 && input.movement == Vec2::ZERO && !brain_busy {
                    input.ads = true;
                }
                return;
            }
            if obs.hp > 2.5 || dist < 150.0 {
                self.friendly_fire_guard(obs, e.pos, input);
                return;
            }
            if brain_busy {
                return;
            }
            if let Some(dir) = self.escape_dir(obs, e.pos) {
                input.movement = dir;
                input.run = true;
                input.ads = false;
            }
            return;
        }

        if brain_busy {
            return;
        }
        // The engine's own navigation is cover-aware and duels far better than a hand-rolled
        // sweep: only steer after a long quiet spell, when it would otherwise stall to a timeout.
        let stale = obs.time - self.seen_at.max(self.heard_at) > 10.0;
        if !layer_cfg().route || !stale {
            return;
        }
        let goal = self.elim_goal(obs);
        if let Some(dir) = self.nav_toward(obs, goal) {
            input.movement = dir;
            input.ads = false;
            input.run = obs.time - self.hurt_at > 4.0 && obs.time - self.seen_at > 6.0;
        }
        if obs.ammo.is_some_and(|(r, cap)| r * 2 < cap) {
            input.reload = true;
        }
    }

    fn elim_goal(&mut self, obs: &BotView<'_>) -> Vec2 {
        // Small lobbies: stop roaming and force the meeting at the centre. Time-outs are decided
        // by damage, so a pacifist loses every single one of them.
        let small_lobby = obs.standing.total_fighters <= 3;
        if small_lobby && obs.time > 55.0 {
            let size = obs.board.size();
            return vec2(size * 0.5, size * 0.5);
        }
        // Wounded: break contact and heal behind cover.
        if obs.hp <= 6.0 && obs.time - self.hurt_at < 9.0 {
            return self.quiet_goal(obs);
        }
        let armor_need = obs.armor.level < ArmorLevel::Lv2;
        if armor_need
            && let Some(p) = self.useful_loot(obs)
            && obs.pos.distance(p) < 320.0
        {
            return p;
        }
        if let Some(p) = self.heard_pos
            && obs.time - self.heard_at < 6.0
        {
            return p;
        }
        // Eight bodies on one life each: the last one seen is the first one dead. Roam quiet
        // cover instead of sweeping through the middle of the map.
        if !small_lobby {
            return self.quiet_goal(obs);
        }
        self.sweep_goal(obs)
    }

    fn dm_policy(
        &mut self,
        obs: &BotView<'_>,
        _density: f32,
        brain_busy: bool,
        input: &mut BotInput,
    ) {
        if let Some(e) = nearest_enemy(obs) {
            let dist = obs.pos.distance(e.pos);
            // Only disengage when the trade is already lost beyond saving.
            let losing = layer_cfg().flee && obs.hp <= 2.0 && e.hp > obs.hp + 1.0 && dist > 150.0;
            if losing && !brain_busy
                && let Some(dir) = self.escape_dir(obs, e.pos)
            {
                input.movement = dir;
                input.run = true;
                input.ads = false;
                return;
            }
            self.friendly_fire_guard(obs, e.pos, input);
            // Wounded target and we are still healthy: press, but leave trigger/ADS timing to
            // the executor (it already counter-strafes and holds ADS at the right moment).
            if e.hp <= 4.0 && obs.hp >= 6.0 && dist > 150.0 {
                input.run = true;
            }
            return;
        }

        if brain_busy {
            return;
        }
        // Unarmed in loot mode: let the engine rush the crate.
        if obs.is_loot_mode && weapon_spec(obs.weapon_kind).is_melee {
            return;
        }
        if !layer_cfg().route {
            return;
        }
        // No contact: chasing the freshest gunfire was measured as a trade-off we do not take.
        // In a 1v1 it is free information (+12 points of win rate), but in a real lobby every
        // gunshot is bait and it cost ~17 FFA points (81 → 64). The executor's own cover-aware
        // patrol stays in charge; only the noise *we already chased into* is used, above.
        let chasing_noise = self.mode == Mode3::Loot
            && self.heard_pos.is_some()
            && obs.time - self.heard_at < 4.0;
        if input.movement.length_squared() > 0.04 && !chasing_noise {
            return;
        }
        let goal = self.hunt_goal(obs);
        if let Some(dir) = self.nav_toward(obs, goal) {
            input.movement = dir;
            input.run = true;
            input.ads = false;
        }
    }

    fn nav_toward(&self, obs: &BotView<'_>, goal: Vec2) -> Option<Vec2> {
        if obs.pos.distance(goal) < 10.0 {
            return None;
        }
        let wp = obs.board.waypoint(obs.pos, goal);
        let d = wp - obs.pos;
        (d.length_squared() > 1.0).then(|| d.normalize_or_zero())
    }

    fn update_memory(&mut self, obs: &BotView<'_>) {
        if let Some(e) = nearest_enemy(obs) {
            self.seen_pos = Some(e.pos);
            self.seen_vel = e.velocity;
            self.seen_hp = e.hp;
            self.seen_at = obs.time;
        }
        if obs.time - obs.last_hurt < obs.dt * 1.5 {
            self.hurt_at = obs.time;
        }
    }

    fn unstick(&mut self, obs: &BotView<'_>, input: &mut BotInput) {
        let moved = obs.pos.distance(self.last_pos);
        self.last_pos = obs.pos;
        if input.movement.length_squared() > 0.2 && moved < 0.25 {
            self.still += obs.dt;
        } else {
            self.still = 0.0;
        }
        if self.still > 0.45 && obs.time >= self.nudge_until {
            let side = if (obs.id + (obs.time as usize)) % 2 == 0 {
                vec2(-obs.facing.y, obs.facing.x)
            } else {
                vec2(obs.facing.y, -obs.facing.x)
            };
            self.nudge_dir = side.normalize_or_zero();
            self.nudge_until = obs.time + 0.45;
            self.still = 0.0;
            self.flee = None;
            self.roam = None;
            self.loot = None;
        }
        if obs.time < self.nudge_until && self.nudge_dir != Vec2::ZERO {
            input.movement = self.nudge_dir;
            input.run = false;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Frame budget probe (opt-in via `WB_PROFILE=1`, costs two `Instant::now` per frame)
// ---------------------------------------------------------------------------------------------

static PROFILE_TOTAL_US: AtomicU64 = AtomicU64::new(0);
static PROFILE_FRAMES: AtomicU64 = AtomicU64::new(0);
static PROFILE_MAX_US: AtomicU32 = AtomicU32::new(0);

fn profile_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("WB_PROFILE").is_ok())
}

fn profile_report(us: u32) {
    let frames = PROFILE_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    PROFILE_TOTAL_US.fetch_add(u64::from(us), Ordering::Relaxed);
    PROFILE_MAX_US.fetch_max(us, Ordering::Relaxed);
    if frames % 1800 == 0 {
        let total = PROFILE_TOTAL_US.load(Ordering::Relaxed);
        let max = PROFILE_MAX_US.load(Ordering::Relaxed);
        eprintln!(
            "[wb] frames={frames} avg_us={:.1} max_us={max}",
            total as f64 / frames as f64
        );
    }
}

impl BotController for Tactician {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn name(&self) -> &'static str {
        match self.mode {
            Mode3::Elim => "WorkBuddy-DeepSeekV41Flash/elim",
            Mode3::Loot => "WorkBuddy-DeepSeekV41Flash/loot",
            Mode3::Loadout => "WorkBuddy-DeepSeekV41Flash/loadout",
        }
    }

    fn choose_initial_weapon(
        &self,
        board: &Board,
        _mode: MatchMode,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        let pick = forced_gun()
            .filter(|g| available.contains(g))
            .unwrap_or_else(|| best_gun(board, available, fallback, self.mode));
        if std::env::var("WB_DEBUG").is_ok() {
            eprintln!(
                "[wb] init pick={} fallback={} density={} mode={:?}",
                pick.label(),
                fallback.label(),
                board.density(),
                self.mode
            );
        }
        pick
    }

    fn choose_initial_throwable(&self, _board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        match mode {
            MatchMode::Elimination => Some(GrenadeKind::Smoke),
            MatchMode::LoadoutDeathmatch => Some(GrenadeKind::Frag),
            MatchMode::LootDeathmatch => None,
        }
    }

    fn choose_respawn_throwable(
        &self,
        _board: &Board,
        mode: MatchMode,
        fallback: GrenadeKind,
    ) -> GrenadeKind {
        match mode {
            // A frag is a guaranteed kill on a full-health body in the current balance.
            MatchMode::LoadoutDeathmatch => GrenadeKind::Frag,
            MatchMode::Elimination => GrenadeKind::Smoke,
            MatchMode::LootDeathmatch => fallback,
        }
    }

    fn choose_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        if let Some(g) = forced_gun() {
            return g;
        }
        best_gun(board, &skirmish_weapons(), fallback, self.mode)
    }

    /// Team-deathmatch respawn: honour the two-life weapon lockout, and deliberately diversify
    /// the squad so it never fields four copies of the same barrel.
    fn choose_tdm_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        unlocked: &[WeaponKind],
        teammate_weapons: &[WeaponKind],
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        if let Some(g) = forced_gun()
            && unlocked.contains(&g)
        {
            return g;
        }
        let density = density_of(board);
        let mut best = fallback;
        let mut best_score = f32::NEG_INFINITY;
        for &w in unlocked {
            let spec = weapon_spec(w);
            if spec.is_melee {
                continue;
            }
            let mut s = self.gun_score(spec, density, None);
            if spec.is_sidearm {
                s -= 12.0; // never open a life on the pistol
            }
            // Squad diversity: duplicating a teammate's weapon class costs a little, unless the
            // duplicate is clearly the strongest option on the board.
            if teammate_weapons
                .iter()
                .any(|&tw| weapon_spec(tw).class == spec.class)
            {
                s -= 3.2;
            }
            if s > best_score {
                best_score = s;
                best = w;
            }
        }
        if unlocked.contains(&best) { best } else { fallback }
    }

    /// Pre-match deployment: cover-weighted, weapon-shaped, and separated from ally picks.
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
        if std::env::var("WB_NO_SPAWN").is_ok() {
            return default_opening_spawn_choice(board, spawn_points, ally_choices, weapon);
        }
        let class = weapon_class(weapon);
        let ally_tiles: [IVec2; 4] = {
            let mut buf = [spawn_points[0]; 4];
            for (k, &idx) in ally_choices.iter().take(4).enumerate() {
                if idx < spawn_points.len() {
                    buf[k] = spawn_points[idx];
                }
            }
            buf
        };
        let ally_len = ally_choices.len().min(4);
        let mut best_idx = 0usize;
        let mut best = f32::NEG_INFINITY;
        for (idx, &tile) in spawn_points.iter().enumerate() {
            let s = spawn_score(board, tile, class, &ally_tiles[..ally_len]);
            if s > best {
                best = s;
                best_idx = idx;
            }
        }
        self.last_spawn_pick = best_idx;
        if std::env::var("WB_DEBUG").is_ok() {
            eprintln!(
                "[wb] spawn pick={best_idx}/{} score={best:.2} class={class:?}",
                spawn_points.len()
            );
        }
        best_idx
    }

    fn allows_throwables(&self) -> bool {
        true
    }

    fn on_sound(&mut self, level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        self.brain.on_sound(level, self_pos, event, time);
        // The engine already routed this event around walls and dropped it when out of range,
        // so no extra hearing filter here (that would double-penalise Medium/Hard).
        if matches!(
            event.kind,
            SoundKind::Gunshot
                | SoundKind::HeavyShot
                | SoundKind::Explosion
                | SoundKind::RunStep
                | SoundKind::Reload
        ) {
            self.heard_pos = Some(event.pos);
            self.heard_at = time;
        }
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        self.brain.on_hit(from_dir, time);
        self.hurt_at = time;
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
        self.swap_cd = 0.0;
        self.seen_pos = None;
        self.seen_at = -100.0;
        self.hurt_at = -100.0;
        self.commit_until = -100.0;
        self.commit_fight = false;
        self.flee = None;
        self.roam = None;
        self.loot = None;
        self.last_pos = spawn;
        self.still = 0.0;
        self.order_pos = None;
        self.order_until = -100.0;
    }

    /// Squad orders steer the roam goal: flank / regroup / push / backup all reduce to
    /// "walk to this coordinate until the order expires".
    fn on_team_message(&mut self, msg: TeamMessage) {
        let life = match msg.packet.signal {
            TeamSignal::AssignFlank => 9.0,
            TeamSignal::PushZone => 8.0,
            TeamSignal::NeedBackup => 6.0,
            TeamSignal::Regroup => 7.0,
            TeamSignal::FocusTarget | TeamSignal::EnemySpotted => 3.5,
            TeamSignal::LootDrop => 6.0,
            _ => return,
        };
        if let Some(pos) = msg.packet.pos
            && msg.time + life > self.order_until
        {
            self.order_pos = Some(pos);
            self.order_until = msg.time + life;
        }
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        let t0 = if profile_on() {
            Some(std::time::Instant::now())
        } else {
            None
        };

        self.swap_cd = (self.swap_cd - obs.dt).max(0.0);
        self.update_memory(obs);

        // 1. Engine executor first: this gives us a fully valid input every frame.
        let mut input = self.brain.drive(obs);
        if layer_cfg().raw {
            return input;
        }
        let density = density_of(obs.board);
        let brain_busy = self.brain.is_peeking() || self.brain.is_retreating();

        // 2. Commander layer overrides *intent* (never the trigger math).
        match self.mode {
            Mode3::Elim => self.elim_policy(obs, density, brain_busy, &mut input),
            Mode3::Loot | Mode3::Loadout => self.dm_policy(obs, density, brain_busy, &mut input),
        }

        // 3. Economy: pick up what is under our feet, walk to what is worth a detour.
        self.apply_interact(obs, &mut input);

        // 4. Slot discipline: never duel on an empty magazine or a dagger.
        if self.swap_cd <= 0.0
            && let Some(slot) = self.pick_slot(obs, density)
        {
            input.switch_slot = Some(slot);
            self.swap_cd = 0.9;
        }

        // 5. Throwables (free action): frag pressure, smoke escapes, fire denial.
        if let Some(throw) = self.plan_throw(obs) {
            input.throw_grenade = Some(throw);
        }

        // 6. Squad layer: radio, gear sharing, and keeping the firing lane clear.
        self.squad_radio(obs, &mut input);
        self.share_gear(obs, &mut input);

        if obs.visible_enemies.is_empty() {
            self.unstick(obs, &mut input);
        }


        if let Some(t0) = t0 {
            profile_report(t0.elapsed().as_micros().min(u32::MAX as u128) as u32);
        }
        input
    }
}
