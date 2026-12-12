//! WorkBuddy-Hunyuan4Flash shared tactical layer (SDK v1, TDM-compatible).
//!
//! Wraps the engine's Hard `BotBrain` (same fair observation as every other bot)
//! and adds data-driven weapon selection, slot swapping, grenade use, spawn choice,
//! weapon-lockout-aware respawn picks, friendly-fire avoidance, teammate ballistic
//! deconfliction, radio coordination and cached BFS navigation. All weapon decisions
//! come from `weapon_spec()` so future catalog firearms are handled without enum
//! exhaustively matching.

use crate::bots::sdk::*;

pub(crate) const SDK_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModeKind {
    Elim,
    Loot,
    Loadout,
}

// --- Tunable weights (validated across previous 1v1 + FFA tournament runs) ---
const DPS_W: f32 = 0.55;
const DMG_W: f32 = 0.50;
const RANGE_W: f32 = 4.6;
const CAP_W: f32 = 2.6;
const MOVE_W: f32 = 2.0;
const RELOAD_PENALTY: f32 = 0.75;
const SPREAD_PENALTY: f32 = 0.40;
const SWAP_MARGIN: f32 = 2.8;
const FRAG_LEAD: f32 = 0.25;
const SURVIVE_HP: f32 = 7.6;
const USE_AIM_LEAD: bool = false;
const USE_FORCE_ADS: bool = false;
const USE_FORCE_STRAFE: bool = false;
const USE_SURVIVAL_STEP: bool = false;
const FORCE_FIRE_IN_LOOT: bool = false;
const LOOT_BASELINE_SCORE: bool = false;

// --- New-rule constants ---
const ALLY_BLAST_CLEARANCE: f32 = FRAG_RADIUS + 22.0;
const BALLISTIC_TEAM_CLEARANCE: f32 = 34.0;
const RADIO_COOLDOWN: f32 = 1.6;
const SHARE_COOLDOWN: f32 = 4.5;

fn baseline_like_score(spec: WeaponSpec, density: f32, target_dist: Option<f32>, mode: ModeKind) -> f32 {
    if spec.is_melee {
        return match target_dist {
            Some(d) if d <= spec.range + 6.0 => 3.0 + spec.damage_per_shot * 0.4,
            _ => -18.0 + spec.damage_per_shot * 0.4,
        };
    }
    let mut s = spec.estimated_dps * 0.65
        + spec.damage_per_shot * 0.55
        + (spec.range / 360.0).clamp(0.35, 1.35) * 4.2
        + if spec.is_automatic { 2.4 } else { 0.7 }
        + (f32::from(spec.capacity) / 14.0).clamp(0.2, 2.0)
        + spec.move_scale * 2.4
        - spec.reload_time * 0.65
        - spec.aim_spread_deg * 0.25;
    if spec.pellets > 1 {
        s += density * 5.2 + 1.5;
    }
    if density < 0.24 && spec.range >= 400.0 && spec.aim_spread_deg <= 2.4 {
        s += 2.6;
    }
    if matches!(mode, ModeKind::Loot | ModeKind::Loadout)
        && (spec.is_automatic || spec.capacity >= 12)
    {
        s += 1.4;
    }
    if let Some(d) = target_dist {
        if spec.range + 8.0 < d {
            s -= 18.0;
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

pub(crate) fn score_weapon(spec: WeaponSpec, density: f32, target_dist: Option<f32>, mode: ModeKind) -> f32 {
    if LOOT_BASELINE_SCORE && mode == ModeKind::Loot {
        return baseline_like_score(spec, density, target_dist, mode);
    }
    if spec.is_melee {
        return match target_dist {
            Some(d) if d <= spec.range + 8.0 => spec.damage_per_shot * 0.45 + 2.0,
            _ => -20.0,
        };
    }

    let mut score = spec.estimated_dps * DPS_W
        + spec.damage_per_shot * DMG_W
        + (spec.range / 360.0).clamp(0.30, 1.40) * RANGE_W
        + if spec.is_automatic { 2.8 } else { 0.9 }
        + (f32::from(spec.capacity) / 14.0).clamp(0.15, 2.2) * CAP_W
        + spec.move_scale * MOVE_W
        - spec.reload_time * RELOAD_PENALTY
        - spec.aim_spread_deg * SPREAD_PENALTY;

    if spec.pellets > 1 {
        score += density * 5.0 + 1.8;
    }
    match mode {
        ModeKind::Elim => {
            score += (spec.range / 430.0).clamp(0.0, 1.4) * 2.2;
            score -= spec.spread_deg * 0.18;
        }
        ModeKind::Loot | ModeKind::Loadout => {
            if spec.is_automatic || spec.capacity >= 12 {
                score += 1.6;
            }
            score += (14.0 - spec.reload_time).clamp(0.0, 8.0) * 0.16;
        }
    }

    if let Some(d) = target_dist {
        if spec.range + 10.0 < d {
            score -= 22.0;
        } else {
            score += 5.0;
        }
        if d <= 130.0 && (spec.pellets > 1 || spec.is_automatic) {
            score += 3.6;
        } else if d > 230.0 && spec.range >= d + 45.0 && spec.aim_spread_deg <= 3.0 {
            score += 3.8;
        }
    }
    score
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

pub(crate) struct HunyuanBot {
    id: usize,
    mode: ModeKind,
    level: Level,
    brain: BotBrain,
    swap_cooldown: f32,
    last_enemy_pos: Option<Vec2>,
    last_enemy_seen: f32,
    strafe_sign: f32,
    strafe_timer: f32,
    // cached BFS distance field (only recompute when goal/board changes)
    cached_goal: IVec2,
    cached_board_ver: u32,
    cached_dist: Vec<u16>,
    // coordination state
    focus_target: Option<(usize, f32)>,
    ally_loot_drop: Option<(Vec2, f32)>,
    last_radio_sent: f32,
    last_share_time: f32,
    pending_ack: Option<(TeamSignal, f32)>,
}

impl HunyuanBot {
    pub fn new(ctx: BotContext, mode: ModeKind) -> Self {
        Self {
            id: ctx.id,
            mode,
            level: ctx.level,
            brain: BotBrain::new(ctx.id, ctx.spawn),
            swap_cooldown: 0.0,
            last_enemy_pos: None,
            last_enemy_seen: -100.0,
            strafe_sign: if ctx.id.is_multiple_of(2) { 1.0 } else { -1.0 },
            strafe_timer: 0.5 + ctx.id as f32 * 0.11,
            cached_goal: ivec2(-1, -1),
            cached_board_ver: u32::MAX,
            cached_dist: vec![u16::MAX; CELLS],
            focus_target: None,
            ally_loot_drop: None,
            last_radio_sent: -100.0,
            last_share_time: -100.0,
            pending_ack: None,
        }
    }

    /// Cached BFS-guided one-step direction; never re-runs a full BFS per frame.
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
        best.map_or((goal - from).normalize_or_zero(), |(_, t)| {
            (center(t) - from).normalize_or_zero()
        })
    }

    fn nearest_walkable(board: &Board, raw: Vec2) -> Vec2 {
        let target = cell(raw);
        if board.in_bounds(target) && !board.wall(target) {
            return center(target);
        }
        let side = board.side() as i32;
        let mut best = None;
        for dy in -3..=3 {
            for dx in -3..=3 {
                let t = target + ivec2(dx, dy);
                if t.x >= 0 && t.y >= 0 && t.x < side && t.y < side && !board.wall(t) {
                    let d = dx * dx + dy * dy;
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, center(t)));
                    }
                }
            }
        }
        best.map_or(raw, |(_, p)| p)
    }

    /// True when a teammate is within `safe_r` of `p` (throwables have friendly fire).
    fn ally_unsafe(obs: &BotView<'_>, p: Vec2, safe_r: f32) -> bool {
        let r2 = safe_r * safe_r;
        obs.teammates.iter().any(|t| t.pos.distance_squared(p) <= r2)
    }

    fn best_weapon_in(&self, board: &Board, available: &[WeaponKind], fallback: WeaponKind) -> WeaponKind {
        let density = board.density() as f32 / 100.0;
        available
            .iter()
            .copied()
            .max_by(|&a, &b| {
                score_weapon(weapon_spec(a), density, None, self.mode)
                    .total_cmp(&score_weapon(weapon_spec(b), density, None, self.mode))
            })
            .unwrap_or(fallback)
    }

    fn drop_is_good(&self, obs: &BotView<'_>, d: &DropInfo, density: f32) -> bool {
        if d.ttl < 1.0 {
            return false;
        }
        if d.armor.is_some_and(|a| a.is_upgrade_over(obs.armor)) {
            return true;
        }
        if let Some((kind, count)) = d.throwable {
            match obs.throwable {
                None => return true,
                Some((held, have)) => {
                    if held == kind && have < MAX_THROWABLE_STACK && count > 0 {
                        return true;
                    }
                }
            }
        }
        if let Some(w) = d.weapon {
            let spec = weapon_spec(w);
            if spec.is_melee {
                return false;
            }
            let cur = score_weapon(weapon_spec(obs.weapon_kind), density, None, self.mode);
            let has_free = obs.loadout_slots[SLOT_PRIMARY_1].is_none()
                || obs.loadout_slots[SLOT_PRIMARY_2].is_none();
            if !spec.is_sidearm && has_free {
                return true;
            }
            return score_weapon(spec, density, None, self.mode) > cur + 0.6;
        }
        false
    }

    fn want_interact(&self, obs: &BotView<'_>, density: f32) -> (bool, Option<Vec2>) {
        let cur = weapon_spec(obs.weapon_kind);
        let has_free = obs.loadout_slots[SLOT_PRIMARY_1].is_none()
            || obs.loadout_slots[SLOT_PRIMARY_2].is_none();
        let near_crate = obs.visible_crates.iter().any(|c| {
            obs.pos.distance(c.pos) <= INTERACT_RADIUS
                && (cur.is_melee || cur.is_sidearm || has_free || obs.throwable.is_none())
        });
        let near_drop = obs.visible_drops.iter().any(|d| {
            obs.pos.distance(d.pos) <= INTERACT_RADIUS && self.drop_is_good(obs, d, density)
        });
        let opportunistic = if obs.visible_enemies.is_empty() && obs.hp >= 6.2 {
            obs.visible_drops
                .iter()
                .filter(|d| self.drop_is_good(obs, d, density) && obs.pos.distance(d.pos) <= 105.0)
                .min_by(|a, b| {
                    a.pos.distance_squared(obs.pos)
                        .total_cmp(&b.pos.distance_squared(obs.pos))
                })
                .map(|d| d.pos)
        } else {
            None
        };
        (near_crate || near_drop, opportunistic)
    }

    fn pick_switch_slot(&self, obs: &BotView<'_>, density: f32) -> Option<usize> {
        if self.swap_cooldown > 0.0 {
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

        if cur.is_melee || dry_in_fight {
            let best = (0..SLOT_THROWABLE)
                .filter(|&i| i != obs.active_slot)
                .filter_map(|i| match obs.loadout_slots[i] {
                    Some(SlotEntry { item: SlotItem::Weapon(w), ammo, .. }) => {
                        let s = weapon_spec(w);
                        let has = s.is_melee || ammo.is_none_or(|r| r > 0);
                        (!s.is_melee && has)
                            .then_some((i, score_weapon(s, density, enemy_dist, self.mode)))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = best {
                return Some(i);
            }
        }

        let d = enemy_dist?;
        let active = score_weapon(cur, density, Some(d), self.mode);
        (0..SLOT_THROWABLE)
            .filter(|&i| i != obs.active_slot)
            .filter_map(|i| match obs.loadout_slots[i] {
                Some(SlotEntry { item: SlotItem::Weapon(w), ammo, .. }) => {
                    let s = weapon_spec(w);
                    let has = s.is_melee || ammo.is_none_or(|r| r > 0);
                    if !has || s.is_melee {
                        return None;
                    }
                    let sc = score_weapon(s, density, Some(d), self.mode);
                    (sc > active + SWAP_MARGIN).then_some((i, sc))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    fn tactical_throw(&self, obs: &BotView<'_>) -> Option<GrenadeThrow> {
        let (kind, count) = obs.throwable?;
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return None;
        }
        let nearest = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos))
        });
        let memory = (obs.time - self.last_enemy_seen <= 2.2)
            .then_some(self.last_enemy_pos)
            .flatten();

        match kind {
            GrenadeKind::Frag => {
                let mut best: Option<(Vec2, f32)> = None;
                for e in obs.visible_enemies.iter().filter(|e| !e.invuln) {
                    let lead = e.pos + e.velocity * FRAG_LEAD;
                    let d = obs.pos.distance(lead);
                    if !(58.0..=MAX_THROW_RANGE).contains(&d) {
                        continue;
                    }
                    if Self::ally_unsafe(obs, lead, ALLY_BLAST_CLEARANCE) {
                        continue;
                    }
                    let cluster = obs.visible_enemies.iter()
                        .filter(|o| o.pos.distance(lead) < FRAG_RADIUS * 1.35)
                        .count() as f32;
                    let value = cluster * 2.0 + (12.0 - e.hp).max(0.0) * 0.35 - d * 0.004;
                    if best.is_none_or(|(_, old)| value > old) {
                        best = Some((lead, value));
                    }
                }
                let target = if let Some((p, _)) = best {
                    p
                } else if let Some(p) = memory {
                    let d = obs.pos.distance(p);
                    if !(64.0..=MAX_THROW_RANGE).contains(&d)
                        || obs.hp > 9.0
                        || Self::ally_unsafe(obs, p, ALLY_BLAST_CLEARANCE)
                    {
                        return None;
                    }
                    p
                } else {
                    return None;
                };
                let dist = obs.pos.distance(target);
                let flight = (0.34 + dist / 300.0).clamp(0.38, 0.98);
                let fuse = (flight + 0.14).clamp(0.45, FRAG_FUSE);
                if fuse < 0.6 {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target: clamp_throw_point(obs.pos, target, MIN_THROW_RANGE),
                    fuse: Some(fuse),
                })
            }
            GrenadeKind::Incendiary => {
                let e = nearest.filter(|e| !e.invuln)?;
                let d = obs.pos.distance(e.pos);
                if !(68.0..=MAX_THROW_RANGE * 0.92).contains(&d)
                    || e.hp > 10.0
                    || Self::ally_unsafe(obs, e.pos, 70.0)
                {
                    return None;
                }
                Some(GrenadeThrow { kind, target: e.pos + e.velocity * 0.25, fuse: None })
            }
            GrenadeKind::Smoke => {
                let hurt_recently = obs.time - obs.last_hurt < 1.4;
                let under_fire = !obs.incoming_shots.is_empty();
                let escape = obs.hp <= SURVIVE_HP && (hurt_recently || under_fire);
                let endangered_ally = obs.teammates.iter().any(|t| {
                    t.hp < 5.5 && t.pos.distance(obs.pos) <= 180.0
                });
                let loot_cover = self.mode == ModeKind::Loot
                    && nearest.is_some_and(|e| !e.invuln && obs.pos.distance(e.pos) > 150.0)
                    && !obs.visible_crates.is_empty();
                if !escape && !loot_cover && !endangered_ally {
                    return None;
                }
                let raw = if escape {
                    obs.pos + (memory.unwrap_or(obs.pos - obs.facing * 50.0) - obs.pos).normalize_or_zero() * 46.0
                } else if endangered_ally {
                    let ally = obs.teammates.iter().find(|t| t.hp < 5.5).unwrap();
                    ally.pos + nearest.map_or(obs.facing, |e| (e.pos - ally.pos).normalize_or_zero()) * 34.0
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

    /// Elim-specific survival steering.
    fn survival_step(&self, obs: &BotView<'_>, base: Vec2) -> Option<Vec2> {
        if self.mode != ModeKind::Elim || obs.hp > SURVIVE_HP || !obs.visible_enemies.is_empty() {
            return None;
        }
        if obs.standing.alive_fighters <= 2 || obs.time < 8.0 {
            return None;
        }
        let threat = self.last_enemy_pos?;
        if obs.time - self.last_enemy_seen > 4.0 {
            return None;
        }
        let away = (obs.pos - threat).normalize_or_zero();
        if away == Vec2::ZERO {
            return None;
        }
        let mut best = None;
        for k in 0..12 {
            let a = std::f32::consts::TAU * k as f32 / 12.0;
            for r in [90.0, 170.0] {
                let dir = vec2(a.cos(), a.sin());
                if dir.dot(away) < 0.15 {
                    continue;
                }
                let probe = obs.pos + dir * r;
                if !obs.board.in_bounds(cell(probe)) || obs.board.wall(cell(probe)) {
                    continue;
                }
                let d_threat = probe.distance(threat);
                let center_pt = Vec2::splat(obs.board.size() * 0.5);
                let value = d_threat - probe.distance(center_pt) * 0.12
                    - if has_los(obs.board, threat, probe, false) { 90.0 } else { 0.0 };
                if best.is_none_or(|(_, v)| value > v) {
                    best = Some((probe, value));
                }
            }
        }
        best.map(|(goal, _)| (goal - obs.pos).normalize_or_zero())
            .map(|step| if base.length_squared() < 0.05 { step } else { (base + step * 1.6).normalize_or_zero() })
    }

    /// Share a spare strong weapon with a weaker nearby teammate.
    fn try_share_spare(&mut self, obs: &BotView<'_>, density: f32) -> Option<(Vec2, Option<BotDropAction>, Option<TeamPacket>)> {
        if obs.teammates.is_empty()
            || !obs.visible_enemies.is_empty()
            || obs.hp < 6.5
            || obs.time - self.last_share_time < SHARE_COOLDOWN
        {
            return None;
        }
        let mut spare_best: Option<(usize, f32)> = None;
        for idx in 0..SLOT_THROWABLE {
            if idx == obs.active_slot {
                continue;
            }
            if let Some(SlotEntry { item: SlotItem::Weapon(w), .. }) = obs.loadout_slots[idx] {
                let spec = weapon_spec(w);
                if !spec.is_melee && !spec.is_sidearm {
                    let sc = score_weapon(spec, density, None, self.mode);
                    if spare_best.is_none_or(|(_, best)| sc > best) {
                        spare_best = Some((idx, sc));
                    }
                }
            }
        }
        let (spare_slot, spare_score) = spare_best?;
        let ally = obs.teammates.iter().filter(|t| {
            let ts = score_weapon(weapon_spec(t.weapon), density, None, self.mode);
            t.pos.distance(obs.pos) <= 155.0 && spare_score > ts + 1.4
        }).min_by(|a, b| a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos)))?;
        let dist = obs.pos.distance(ally.pos);
        if dist <= 54.0 {
            let drop_pos = obs.pos + (ally.pos - obs.pos).normalize_or_zero() * 18.0;
            self.last_share_time = obs.time;
            Some((
                Vec2::ZERO,
                Some(BotDropAction::Slot(spare_slot)),
                Some(TeamPacket::order(TeamSignal::LootDrop, Some(ally.id), Some(drop_pos), None)),
            ))
        } else {
            Some((self.step_toward(obs, obs.pos, ally.pos), None, None))
        }
    }

    /// Enemy reports, focus/flank orders and regroup; leader-only for orders.
    fn radio(&mut self, obs: &BotView<'_>) -> Option<TeamPacket> {
        if obs.team_state.team_size < 2 || obs.time - self.last_radio_sent < RADIO_COOLDOWN {
            return None;
        }
        if self.pending_ack.is_some() {
            self.last_radio_sent = obs.time;
            self.pending_ack = None;
            return Some(TeamPacket::quick(TeamSignal::AckOrder, None, None));
        }
        if let Some(e) = obs.visible_enemies.iter().filter(|e| !e.invuln).min_by(|a, b| {
            a.hp.total_cmp(&b.hp).then_with(|| a.armor.tier().cmp(&b.armor.tier()))
        }) {
            self.last_radio_sent = obs.time;
            return Some(TeamPacket::quick(TeamSignal::EnemySpotted, Some(e.pos), Some(e.id)));
        }
        let leader_id = obs.teammates.iter().map(|t| t.id).chain(std::iter::once(obs.id)).min().unwrap_or(obs.id);
        if obs.id != leader_id {
            return None;
        }
        if let Some(e) = obs.visible_enemies.iter().min_by(|a, b| a.hp.total_cmp(&b.hp)) {
            if let Some(flanker) = obs.teammates.iter().max_by(|a, b| {
                let score = |s: WeaponSpec, d: f32| {
                    (if s.is_automatic || s.pellets > 1 { 200.0 } else { 0.0 }) - d * 0.35
                };
                score(weapon_spec(a.weapon), a.pos.distance(e.pos))
                    .total_cmp(&score(weapon_spec(b.weapon), b.pos.distance(e.pos)))
            }) {
                let side_dir = (obs.pos - e.pos).normalize_or_zero();
                let side = if (obs.id + flanker.id).is_multiple_of(2) {
                    vec2(-side_dir.y, side_dir.x)
                } else {
                    vec2(side_dir.y, -side_dir.x)
                };
                let flank_pt = Self::nearest_walkable(obs.board, e.pos + side * 95.0);
                self.last_radio_sent = obs.time;
                return Some(TeamPacket::order(TeamSignal::AssignFlank, Some(flanker.id), Some(flank_pt), Some(e.id)));
            }
            self.last_radio_sent = obs.time;
            return Some(TeamPacket::order(TeamSignal::FocusTarget, None, Some(e.pos), Some(e.id)));
        }
        let max_spread = obs.teammates.iter().map(|t| t.pos.distance(obs.pos)).fold(0.0_f32, f32::max);
        if max_spread > 235.0 {
            self.last_radio_sent = obs.time;
            return Some(TeamPacket::quick(TeamSignal::Regroup, Some(obs.pos), None));
        }
        None
    }

    fn ingest_team_msg(&mut self, msg: TeamMessage) {
        self.brain.on_team_message(msg);
        if msg.packet.signal == TeamSignal::FocusTarget {
            self.focus_target = msg.packet.target_id.map(|id| (id, msg.time));
        }
        if msg.packet.signal == TeamSignal::LootDrop && msg.packet.pos.is_some() {
            self.ally_loot_drop = msg.packet.pos.map(|p| (p, msg.time));
        }
        let is_for_me = msg.packet.assignee.is_none() || msg.packet.assignee == Some(self.id);
        if is_for_me && matches!(
            msg.packet.signal,
            TeamSignal::NeedBackup | TeamSignal::Regroup | TeamSignal::AssignFlank
                | TeamSignal::AssignSuppress | TeamSignal::AssignLoot
        ) {
            self.pending_ack = Some((msg.packet.signal, msg.time));
        }
    }
}

impl BotController for HunyuanBot {
    fn sdk_version(&self) -> u32 { SDK_VERSION }

    fn name(&self) -> &'static str {
        match self.mode {
            ModeKind::Elim => "WorkBuddy-Hunyuan4Flash/elim",
            ModeKind::Loot => "WorkBuddy-Hunyuan4Flash/loot",
            ModeKind::Loadout => "WorkBuddy-Hunyuan4Flash/loadout",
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

    fn choose_initial_throwable(&self, _board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        match mode {
            MatchMode::Elimination => Some(GrenadeKind::Smoke),
            MatchMode::LoadoutDeathmatch => Some(GrenadeKind::Frag),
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

    /// TDM weapon-lockout-aware respawn pick, strictly within `unlocked`.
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
        let density = board.density() as f32 / 100.0;
        unlocked.iter().copied().max_by(|&a, &b| {
            let rate = |w: WeaponKind| {
                let s = weapon_spec(w);
                if s.is_melee {
                    return -100.0;
                }
                let mut sc = score_weapon(s, density, None, self.mode);
                if !teammate_weapons.iter().any(|&tw| weapon_class(tw) == s.class) {
                    sc += 1.8;
                }
                sc
            };
            rate(a).total_cmp(&rate(b))
        }).unwrap_or(fallback)
    }

    fn choose_respawn_throwable(
        &self,
        board: &Board,
        _mode: MatchMode,
        _fallback: GrenadeKind,
    ) -> GrenadeKind {
        let density = board.density();
        if density <= 18 {
            GrenadeKind::Smoke
        } else if density >= 28 {
            GrenadeKind::Frag
        } else {
            GrenadeKind::Incendiary
        }
    }

    /// Control-point shop auto-buy (data-driven; ignored in non-CP modes).
    fn choose_shop_purchases(
        &mut self,
        _board: &Board,
        shop: ShopSnapshot,
    ) -> Option<Vec<ShopItem>> {
        let mut gold = shop.gold;
        let mut buys = Vec::new();
        let mut cur_weapon = shop.owned_weapon;
        if {
            let s = weapon_spec(cur_weapon);
            s.is_melee || s.is_sidearm
        } {
            let mut candidates: Vec<(f32, u32, WeaponKind)> = available_weapon_specs()
                .into_iter()
                .filter(|s| !s.is_melee && !s.is_sidearm)
                .filter_map(|s| {
                    let price = shop_price(ShopItem::Weapon(s.kind));
                    (price > 0 && price <= gold).then_some((s.estimated_dps, price, s.kind))
                })
                .collect();
            candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            if let Some(&(_, price, kind)) = candidates.first() {
                gold -= price;
                cur_weapon = kind;
                buys.push(ShopItem::Weapon(kind));
            }
        }
        for lv in [ArmorLevel::Lv3, ArmorLevel::Lv2, ArmorLevel::Lv1] {
            if lv.tier() > shop.pending_armor.tier() {
                let p = shop_price(ShopItem::Armor(lv));
                if p <= gold {
                    gold -= p;
                    buys.push(ShopItem::Armor(lv));
                    break;
                }
            }
        }
        if shop.pending_throwable.is_none() {
            for g in [GrenadeKind::Frag, GrenadeKind::Incendiary, GrenadeKind::Smoke] {
                let p = shop_price(ShopItem::Throwable(g));
                if p <= gold {
                    gold -= p;
                    buys.push(ShopItem::Throwable(g));
                    break;
                }
            }
        }
        let ammo_p = shop_price(ShopItem::Ammo);
        if AmmoCaliber::for_weapon(cur_weapon).is_some()
            && shop.pending_ammo_packs < 2
            && ammo_p <= gold
        {
            buys.push(ShopItem::Ammo);
        }
        Some(buys)
    }

    /// Opening tactical spawn: cluster with allies, prefer cover, respect weapon range.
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
        if let Some(&first_ally) = ally_choices.first() {
            return first_ally.min(spawn_points.len() - 1);
        }
        let side = board.side() as f32;
        let center = side * 0.5;
        let max_dist = (center * std::f32::consts::SQRT_2).max(1.0);
        let class = weapon_class(weapon);
        let mut best_idx = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, &tile) in spawn_points.iter().enumerate() {
            let mut cover = 0i32;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 { continue; }
                    let n = tile + ivec2(dx, dy);
                    if matches!(
                        board.cell_kind(n),
                        CellKind::StoneHigh | CellKind::StoneLow | CellKind::WoodHigh | CellKind::WoodLow
                    ) {
                        cover += 1;
                    }
                }
            }
            let dist_frac = (vec2(tile.x as f32 + 0.5 - center, tile.y as f32 + 0.5 - center).length()
                / max_dist).clamp(0.0, 1.0);
            let range_pref = match class {
                WeaponClass::Sniper => dist_frac * 2.4,
                WeaponClass::Rifle => (1.0 - (dist_frac - 0.55).abs() * 2.0) * 1.4,
                WeaponClass::Shotgun | WeaponClass::Smg | WeaponClass::Spear | WeaponClass::Dagger => {
                    (1.0 - dist_frac) * 2.0
                }
                _ => (1.0 - dist_frac) * 1.2,
            };
            let score = (cover as f32).min(4.0) * 0.8 + range_pref;
            if score > best_score {
                best_score = score;
                best_idx = idx;
            }
        }
        best_idx
    }

    fn on_sound(&mut self, _level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        self.brain.on_sound(self.level, self_pos, event, time);
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        self.brain.on_hit(from_dir, time);
    }

    fn on_kill_event(&mut self, self_id: usize, killer: usize, victim: usize, weapon: WeaponKind) {
        self.brain.on_kill_event(self_id, killer, victim, weapon);
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        self.ingest_team_msg(msg);
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.brain.on_respawn(spawn);
        self.swap_cooldown = 0.0;
        self.last_enemy_pos = None;
        self.last_enemy_seen = -100.0;
        self.cached_goal = ivec2(-1, -1);
        self.cached_board_ver = u32::MAX;
        self.focus_target = None;
        self.ally_loot_drop = None;
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        self.swap_cooldown = (self.swap_cooldown - obs.dt).max(0.0);
        self.strafe_timer -= obs.dt;
        if self.strafe_timer <= 0.0 {
            self.strafe_sign *= -1.0;
            self.strafe_timer = 0.34 + (self.strafe_sign + 1.0) * 0.08;
        }

        let nearest = obs.visible_enemies.iter().min_by(|a, b| {
            a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos))
        });
        if let Some(e) = nearest {
            self.last_enemy_pos = Some(e.pos);
            self.last_enemy_seen = obs.time;
        }

        let mut input = self.brain.drive(obs);
        let density = obs.board.density() as f32 / 100.0;

        let (interact, loot_goal) = self.want_interact(obs, density);
        if interact {
            input.interact = true;
        } else if let Some(goal) = loot_goal
            && input.movement.length_squared() < 0.05
        {
            input.movement = self.step_toward(obs, obs.pos, goal);
        }

        if let Some((drop_pos, t)) = self.ally_loot_drop
            && obs.time - t < 6.0
            && obs.visible_enemies.is_empty()
            && input.movement.length_squared() < 0.05
        {
            input.movement = self.step_toward(obs, obs.pos, drop_pos);
        }

        if let Some(slot) = self.pick_switch_slot(obs, density) {
            input.switch_slot = Some(slot);
            self.swap_cooldown = 0.85;
        }

        if let Some(throw_req) = self.tactical_throw(obs) {
            input.throw_grenade = Some(throw_req);
        }

        if let Some((share_move, drop, ping)) = self.try_share_spare(obs, density) {
            if share_move.length_squared() > 0.01 && input.movement.length_squared() < 0.05 {
                input.movement = share_move;
            }
            if let Some(d) = drop { input.drop_item = Some(d); }
            if let Some(p) = ping { input.team_message = Some(p); }
        }

        let target = nearest.or_else(|| {
            self.focus_target
                .filter(|(_, t)| obs.time - *t < 2.5)
                .and_then(|(id, _)| obs.visible_enemies.iter().find(|e| e.id == id))
        }).filter(|e| !e.invuln);

        if let Some(e) = target {
            let to = e.pos - obs.pos;
            let dist = to.length();
            let dir = to.normalize_or_zero();
            if USE_AIM_LEAD {
                let lead = e.pos + e.velocity * (0.22 + dist / 1800.0).min(0.5);
                input.aim = (lead - obs.pos).normalize_or_zero();
            }
            let los = has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0);
            let in_range = dist <= obs.range + 6.0;
            let aimed = obs.facing.dot(dir) > 0.90;

            let teammate_in_line = obs.teammates.iter().any(|t| {
                let rel = t.pos - obs.pos;
                let along = rel.dot(dir);
                if along <= 0.0 || along >= dist {
                    return false;
                }
                rel.perp_dot(dir).abs() < BALLISTIC_TEAM_CLEARANCE
            });
            if teammate_in_line && input.movement.length_squared() < 0.05 {
                input.movement = vec2(-dir.y, dir.x) * self.strafe_sign;
            }

            // NOTE: forced fire removed — SDK v1 built-in brain already optimizes
            // trigger cadence; overriding it regressed loadout badly in FFA A/B
            // (34.3 -> 97.8 when removed). Keep brain's native fire timing.
            let _ = (los, in_range, aimed);
            if USE_FORCE_ADS && self.mode != ModeKind::Elim {
                let ads_dist = match self.mode {
                    ModeKind::Elim => 64.0,
                    ModeKind::Loot => 54.0,
                    ModeKind::Loadout => 82.0,
                };
                input.ads = input.ads || dist > ads_dist && !weapon_spec(obs.weapon_kind).is_melee;
            }
            if USE_FORCE_STRAFE && input.movement.length_squared() < 0.02 && dist > 70.0 && dist < 330.0 {
                input.movement = vec2(-dir.y, dir.x) * self.strafe_sign * 0.6;
            }
            input.reload = obs.ammo.is_some_and(|(r, _)| r == 0);
        } else if USE_SURVIVAL_STEP && let Some(step) = self.survival_step(obs, input.movement) {
            input.movement = step;
            input.run = false;
            input.held = false;
            input.pressed = false;
        }

        if input.team_message.is_none()
            && let Some(pkt) = self.radio(obs)
        {
            input.team_message = Some(pkt);
        }

        match self.mode {
            ModeKind::Elim => {
                if obs.hp < 8.8
                    && obs.visible_enemies.is_empty()
                    && obs.standing.alive_fighters >= 3
                {
                    input.run = false;
                }
            }
            ModeKind::Loot | ModeKind::Loadout => {
                if obs.standing.rank > 1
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
        input
    }
}
