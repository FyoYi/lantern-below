use crate::bots::sdk::*;

pub(crate) const SDK_VERSION: u32 = BOT_SDK_VERSION;

const GRIP_H: f32 = 10.0;
const LOW_COVER_H: f32 = 10.5;
const NEON_RADIO_CH: u8 = 0x4E;
const NEON_MAGIC: [u8; 2] = [0x4E, 0x34]; // "N4"

const DIRS4: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModeKind {
    Elim,
    Loot,
    Loadout,
}

#[derive(Clone, Copy)]
struct EnemyTrack {
    active: bool,
    pos: Vec2,
    vel: Vec2,
    prev_vel: Vec2,
    hp: f32,
    armor: ArmorLevel,
    weapon: WeaponKind,
    last_seen: f32,
    last_heard: f32,
    reloading_until: f32,
    visible_now: bool,
    invuln: bool,
    lift: f32,
    strafe_jitter: f32,
}

impl Default for EnemyTrack {
    fn default() -> Self {
        Self {
            active: false,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            prev_vel: Vec2::ZERO,
            hp: HP,
            armor: ArmorLevel::None,
            weapon: WeaponKind::Carbine,
            last_seen: -100.0,
            last_heard: -100.0,
            reloading_until: -100.0,
            visible_now: false,
            invuln: false,
            lift: 0.0,
            strafe_jitter: 0.0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct RivalProfile {
    samples: u32,
    avg_dist: f32,
    jump_rate: f32,
    rush_score: f32,
    kills_on_me: u16,
    my_kills_on: u16,
}

#[derive(Clone, Copy)]
struct SquadOrder {
    signal: TeamSignal,
    pos: Vec2,
    time: f32,
}

#[derive(Clone, Copy, Debug)]
struct WeaponEval {
    is_sniper_like: bool,
    is_shotgun_like: bool,
    is_auto: bool,
    is_melee: bool,
}

impl WeaponEval {
    fn from_spec(s: WeaponSpec) -> Self {
        Self {
            is_sniper_like: !s.is_melee && s.pellets == 1 && s.damage_per_shot >= 15.0 && s.range >= 600.0,
            is_shotgun_like: !s.is_melee && s.pellets > 1,
            is_auto: s.is_automatic,
            is_melee: s.is_melee,
        }
    }
}

/// 100% data-driven weapon rating using `weapon_spec(kind)` (forward-compatible with any catalog firearm).
pub(crate) fn rate_weapon(
    spec: WeaponSpec,
    density: f32,
    dist: Option<f32>,
    mode: ModeKind,
) -> f32 {
    let ev = WeaponEval::from_spec(spec);
    if ev.is_melee {
        return match dist {
            Some(d) if d <= spec.range + 8.0 => spec.damage_per_shot * 0.55 + 4.0,
            _ => -30.0 + spec.damage_per_shot * 0.25,
        };
    }

    // True cycle DPS + lethality rating calibrated from live tournament data.
    let mag = f32::from(spec.capacity.max(1));
    let burst_dps = if spec.capacity <= 1 {
        spec.damage_per_shot / (spec.fire_interval + spec.reload_time).max(0.1)
    } else {
        spec.estimated_dps
    };
    let mag_time = (mag - 1.0) * spec.fire_interval + spec.reload_time.max(spec.fire_interval);
    let sustain_dps = (spec.damage_per_shot * mag) / mag_time.max(0.1);

    let speed_factor = (spec.projectile_speed / 1000.0).clamp(0.35, 1.40);
    let spread_pen = if ev.is_shotgun_like {
        spec.aim_spread_deg * 0.04
    } else {
        spec.aim_spread_deg * 0.55
    };

    let mut score = burst_dps * 0.42
        + sustain_dps * 0.55
        + spec.damage_per_shot * 0.45
        + speed_factor * 6.5
        + (spec.range / 380.0).clamp(0.35, 1.40) * 5.0
        + spec.move_scale * 4.0
        - spec.reload_time * 1.4
        - spread_pen;

        // Precision automatics (Carbine) and 44-DPS close-mid shredders (SMG-v9)
    if ev.is_auto {
        score += 7.5;
        if spec.range >= 380.0 && spec.aim_spread_deg <= 2.0 && spec.projectile_speed >= 1100.0 {
            // Precision assault rifle (Carbine): laser accuracy, 1400 speed, 30 mag
            score += 18.0;
        } else if burst_dps >= 34.0 {
            // High-ROF SMG (v9): 44 DPS zero-drop shredder
            score += 14.5 + density * 9.0;
        }
    }

    // One-shot burst breakpoint (>= 15 dmg -> one-shots Lv0 AND Lv1 armor!)
    if spec.damage_per_shot >= 15.0 {
        if ev.is_shotgun_like {
            // Shotgun: 1.61 K/D beast on dense maps / CQC, risky on very open maps
            score += 8.0 + density * 28.0;
            if density < 0.20 {
                score -= 7.0;
            }
        } else if ev.is_sniper_like {
            // Sniper: 21 dmg hitscan, 1000 range, scales on open maps
            score += 14.0 + (0.24 - density).clamp(-0.16, 0.24) * 36.0;
        } else {
            // Jump-elevated Crossbow: 2.14 K/D, 17 dmg one-shots Lv0 & Lv1 armor, silent (135px)!
            score += 38.0 + if spec.sound_radius <= 180.0 { 7.0 } else { 0.0 };
        }
    }

    // Mode preferences
    match mode {
        ModeKind::Elim => {
            // Survival & mid-long pick power: Carbine / Crossbow / Sniper shine; avoid Shotgun suicide in open Elim
            if spec.range >= 330.0 {
                score += 5.0;
            }
            if ev.is_shotgun_like && density < 0.28 {
                score -= 9.0;
            }
            if ev.is_sniper_like && density <= 0.22 {
                score += 4.5;
            }
        }
        ModeKind::Loadout => {
            // High-tempo kill confirm: jump-elevated Crossbow, SMG-v9, Carbine lead TDM & FFA
            if ev.is_auto && f32::from(spec.capacity) >= 18.0 {
                score += 4.5;
            }
        }
        ModeKind::Loot => {
            if ev.is_auto && f32::from(spec.capacity) >= 18.0 {
                score += 5.5;
            }
        }
    }

    // Engagement distance adjustment for mid-match weapon switching
    if let Some(d) = dist {
        if d > spec.range + 6.0 {
            score -= 38.0;
        } else if ev.is_shotgun_like {
            if d <= 96.0 {
                score += 18.0;
            } else if d <= 145.0 {
                score += 6.0;
            } else {
                score -= 12.0;
            }
        } else if ev.is_sniper_like {
            if d >= 185.0 {
                score += 13.0;
            } else if d < 85.0 {
                score -= 10.0;
            }
        } else if ev.is_auto {
            if d <= 140.0 && burst_dps >= 34.0 {
                score += 9.0;
            } else if d > 160.0 && spec.range >= 400.0 && spec.aim_spread_deg <= 2.2 {
                score += 8.0;
            }
        }
    }

    score
}

pub(crate) struct NeonBot {
    id: usize,
    mode: ModeKind,
    level: Level,
    tick: u32,
    prev_pos: Vec2,
    my_vel: Vec2,

    // Perception & enemy tracking
    tracks: [EnemyTrack; MAX_SLOTS],
    profiles: [RivalProfile; MAX_SLOTS],
    hit_alert_dir: Option<Vec2>,
    hit_alert_time: f32,
    last_crate_heard: Option<(Vec2, f32)>,
    last_combat_sound: Option<(Vec2, f32)>,

    // Navigation & cached BFS (single heap alloc at init, updated lazily)
    cached_goal: IVec2,
    cached_board_ver: u32,
    cached_dist: Vec<u16>,
    last_bfs_time: f32,
    explored_at: Vec<f32>,
    explore_goal: Option<IVec2>,
    explore_set_at: f32,

    // Combat micro state
    strafe_dir: f32,
    strafe_timer: f32,
    swap_cooldown: f32,
    low_cover_jump_cd: f32,
    retreat_until: f32,
    retreat_cooldown_until: f32,
    retreat_tile: Option<IVec2>,
    stuck_ticks: u16,
    last_progress_pos: Vec2,
    rng_state: u64,

    // Weapon meta memory (across respawns in TDM/Loadout)
    last_weapon: WeaponKind,
    weapon_kills: [u16; 64],
    weapon_deaths: [u16; 64],

    // Squad radio & team coordination
    focus_target: Option<(usize, Vec2, f32)>,
    active_order: Option<SquadOrder>,
    ally_loot_drop: Option<(Vec2, f32)>,
    pending_reply: Option<(TeamSignal, Option<Vec2>, f32)>,
    last_radio_sent: f32,
    last_callout_sent: f32,
    last_share_time: f32,
}

impl NeonBot {
    pub fn new(ctx: BotContext, mode: ModeKind) -> Self {
        let mut rng = ctx.seed ^ ((ctx.id as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        if rng == 0 {
            rng = 0x517C_C1B7_2722_0A95;
        }
        let mut explored_at = vec![-100.0; CELLS];
        let start_tile = cell(ctx.spawn);
        if start_tile.x >= 0
            && start_tile.y >= 0
            && (start_tile.x as usize) < SIDE
            && (start_tile.y as usize) < SIDE
        {
            explored_at[index(start_tile)] = 0.0;
        }
        Self {
            id: ctx.id,
            mode,
            level: ctx.level,
            tick: 0,
            prev_pos: ctx.spawn,
            my_vel: Vec2::ZERO,
            tracks: [EnemyTrack::default(); MAX_SLOTS],
            profiles: [RivalProfile::default(); MAX_SLOTS],
            hit_alert_dir: None,
            hit_alert_time: -100.0,
            last_crate_heard: None,
            last_combat_sound: None,
            cached_goal: ivec2(-1, -1),
            cached_board_ver: u32::MAX,
            cached_dist: vec![u16::MAX; CELLS],
            last_bfs_time: -10.0,
            explored_at,
            explore_goal: None,
            explore_set_at: -100.0,
            strafe_dir: if ctx.id.is_multiple_of(2) { 1.0 } else { -1.0 },
            strafe_timer: 0.35 + (ctx.id as f32 * 0.07) % 0.25,
            swap_cooldown: 0.0,
            low_cover_jump_cd: 0.0,
            retreat_until: -10.0,
            retreat_cooldown_until: -10.0,
            retreat_tile: None,
            stuck_ticks: 0,
            last_progress_pos: ctx.spawn,
            rng_state: rng,
            last_weapon: WeaponKind::Carbine,
            weapon_kills: [0; 64],
            weapon_deaths: [0; 64],
            focus_target: None,
            active_order: None,
            ally_loot_drop: None,
            pending_reply: None,
            last_radio_sent: -10.0,
            last_callout_sent: -10.0,
            last_share_time: -10.0,
        }
    }

    #[inline]
    fn next_rand_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn weapon_meta_score(&self, kind: WeaponKind, density: f32) -> f32 {
        let spec = weapon_spec(kind);
        let mut sc = rate_weapon(spec, density, None, self.mode);
        let idx = kind as usize;
        if idx < 64 {
            let k = f32::from(self.weapon_kills[idx]);
            let d = f32::from(self.weapon_deaths[idx]);
            if k + d >= 2.0 {
                let kd_adj = ((k + 1.0) / (d + 1.0) - 1.0).clamp(-1.0, 2.0);
                sc += kd_adj * 1.4;
            }
        }
        sc
    }

    fn best_weapon_in(&self, board: &Board, available: &[WeaponKind], fallback: WeaponKind) -> WeaponKind {
        let density = board.density() as f32 / 100.0;
        available
            .iter()
            .copied()
            .max_by(|&a, &b| {
                self.weapon_meta_score(a, density)
                    .total_cmp(&self.weapon_meta_score(b, density))
            })
            .unwrap_or(fallback)
    }

    /// Cached BFS pathfinding: only runs `distances_into` when goal changes meaningfully or board mutates.
    fn step_toward(&mut self, obs: &BotView<'_>, raw_goal: Vec2) -> (Vec2, bool) {
        let start = cell(obs.pos);
        let mut goal = cell(raw_goal);
        if !obs.board.in_bounds(goal) || obs.board.wall(goal) {
            goal = nearest_walkable_tile(obs.board, goal).unwrap_or(start);
        }
        if start == goal {
            let delta = raw_goal - obs.pos;
            return (delta.normalize_or_zero(), true);
        }

        // Fast direct-line shortcut if straight corridor is clear and close.
        let dist_px = obs.pos.distance(raw_goal);
        if dist_px < 120.0 && has_los(obs.board, obs.pos, raw_goal, false) {
            let dir = (raw_goal - obs.pos).normalize_or_zero();
            let perp = vec2(-dir.y, dir.x) * (RADIUS + 1.5);
            if has_los(obs.board, obs.pos + perp, raw_goal + perp, false)
                && has_los(obs.board, obs.pos - perp, raw_goal - perp, false)
            {
                return (dir, true);
            }
        }

        let goal_shifted = (goal - self.cached_goal).abs().max_element();
        let need_bfs = self.cached_board_ver != obs.board_version
            || self.cached_goal.x < 0
            || (goal_shifted >= 1 && (obs.time - self.last_bfs_time >= 0.22 || goal_shifted >= 3 || self.cached_dist[index(start)] <= 2));

        if need_bfs {
            obs.board.distances_into(goal, &mut self.cached_dist);
            self.cached_goal = goal;
            self.cached_board_ver = obs.board_version;
            self.last_bfs_time = obs.time;
        }

        let cur_d = self.cached_dist[index(start)];
        let mut best_tile: Option<(u16, IVec2)> = None;
        for &d in &DIRS4 {
            let n = start + d;
            if obs.board.in_bounds(n) && !obs.board.wall(n) {
                let nd = self.cached_dist[index(n)];
                if nd != u16::MAX && best_tile.is_none_or(|(bd, _)| nd < bd) {
                    best_tile = Some((nd, n));
                }
            }
        }
        // Also check diagonal corner-cut if both orthogonal neighbors are open floor!
        if let Some((best_d, orth_tile)) = best_tile {
            let mut target_world = center(orth_tile);
            let mut straight = !obs.board.wall(orth_tile + (orth_tile - start));
            for &(dx, dy) in &[(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                let diag = start + ivec2(dx, dy);
                if obs.board.in_bounds(diag)
                    && !obs.board.wall(diag)
                    && !obs.board.wall(start + ivec2(dx, 0))
                    && !obs.board.wall(start + ivec2(0, dy))
                {
                    let dd = self.cached_dist[index(diag)];
                    if dd < best_d && dd < cur_d {
                        target_world = center(diag);
                        straight = true;
                        break;
                    }
                }
            }
            let dir = (target_world - obs.pos).normalize_or_zero();
            (dir, straight)
        } else {
            ((raw_goal - obs.pos).normalize_or_zero(), false)
        }
    }

    /// Lightweight O(1) per-tick vision stamping (stamps visible local footprint without expensive ray loops).
    fn stamp_explored(&mut self, obs: &BotView<'_>) {
        let sc = cell(obs.pos);
        let side = obs.board.side() as i32;
        let fwd = obs.facing.normalize_or_zero();
        // Stamp 5x5 local radius + 5 short cone rays every 3 ticks (ultra cheap: < 8 us)
        for dy in -2..=2 {
            for dx in -2..=2 {
                let t = sc + ivec2(dx, dy);
                if t.x >= 0 && t.y >= 0 && t.x < side && t.y < side {
                    self.explored_at[index(t)] = obs.time;
                }
            }
        }
        if self.tick % 3 == 0 && fwd != Vec2::ZERO {
            let right = vec2(-fwd.y, fwd.x);
            let jumping = obs.lift > 0.0;
            for &ang in &[-0.85f32, -0.42, 0.0, 0.42, 0.85] {
                let dir = fwd * ang.cos() + right * ang.sin();
                let dist = ray_distance(obs.board, obs.pos, dir, jumping).min(240.0);
                let steps = ((dist / TILE) as i32).clamp(1, 7);
                for k in 1..=steps {
                    let p = obs.pos + dir * (k as f32 * TILE);
                    if obs.screen_rect.contains(p) {
                        let t = cell(p);
                        if t.x >= 0 && t.y >= 0 && t.x < side && t.y < side {
                            self.explored_at[index(t)] = obs.time;
                        }
                    }
                }
            }
        }
    }

    /// Fast bounded exploration target picker (strided scan, never exceeds ~400 tiles checked).
    fn pick_explore_goal(&mut self, obs: &BotView<'_>) -> Vec2 {
        let self_tile = cell(obs.pos);
        if let Some(g) = self.explore_goal
            && obs.board.in_bounds(g)
            && !obs.board.wall(g)
            && self_tile.as_vec2().distance(g.as_vec2()) > 1.5
            && obs.time - self.explore_set_at < 5.5
            && self.stuck_ticks < 24
        {
            return center(g);
        }

        let side = obs.board.side() as i32;
        let step = if side >= 64 {
            3
        } else if side >= 42 {
            2
        } else {
            1
        };
        let center_w = Vec2::splat(obs.board.size() * 0.5);
        let anti_stall = obs.time - obs.last_damage > 9.0;
        let offset_x = ((self.tick as i32 + self.id as i32) % step).max(0);
        let offset_y = (((self.tick as i32) / step + self.id as i32) % step).max(0);

        let mut best_tile = self_tile;
        let mut best_score = f32::NEG_INFINITY;
        let mut y = offset_y;
        while y < side {
            let mut x = offset_x;
            while x < side {
                let t = ivec2(x, y);
                if !obs.board.wall(t) && t != self_tile {
                    let idx = index(t);
                    let raw_stale = (obs.time - self.explored_at[idx]).min(45.0);
                    let p = center(t);
                    let dist_self = obs.pos.distance(p);
                    let dist_center = p.distance(center_w);
                    let mut sc = raw_stale * 3.8 - dist_self * 0.085;
                    if self.explored_at[idx] < -50.0 {
                        sc += 32.0;
                    }
                    // Bias toward center in DM/TDM for fast action; in multi-player Elim hold safe mid-outer cover!
                    if self.mode == ModeKind::Elim && obs.standing.alive_fighters > 2 && !anti_stall {
                        let ring_err = (dist_center - obs.board.size() * 0.32).abs();
                        sc -= ring_err * 0.04;
                    } else if self.mode != ModeKind::Elim || anti_stall {
                        sc -= dist_center * 0.045;
                    } else {
                        sc -= dist_center * 0.015;
                    }
                    // Avoid standing right on top of teammates when exploring in Duo/Squad
                    for tm in obs.teammates {
                        let d_tm = p.distance(tm.pos);
                        if d_tm < 96.0 {
                            sc -= 18.0;
                        } else if d_tm < 220.0 {
                            sc += 12.0; // Stay within mutual support distance!
                        }
                    }
                    if sc > best_score {
                        best_score = sc;
                        best_tile = t;
                    }
                }
                x += step;
            }
            y += step;
        }

        self.explore_goal = Some(best_tile);
        self.explore_set_at = obs.time;
        center(best_tile)
    }

    fn update_perception(&mut self, obs: &BotView<'_>) {
        for tr in &mut self.tracks {
            tr.visible_now = false;
        }

        for e in obs.visible_enemies {
            if e.id >= MAX_SLOTS {
                continue;
            }
            let tr = &mut self.tracks[e.id];
            if tr.active && obs.time - tr.last_seen < 0.25 {
                let dv = (e.velocity - tr.vel).length();
                tr.strafe_jitter = tr.strafe_jitter * 0.85 + (dv / 140.0).min(1.5) * 0.15;
            } else {
                tr.strafe_jitter *= 0.7;
            }
            tr.prev_vel = tr.vel;
            tr.active = true;
            tr.pos = e.pos;
            tr.vel = e.velocity;
            tr.hp = e.hp;
            tr.armor = e.armor;
            tr.weapon = e.weapon;
            tr.last_seen = obs.time;
            tr.visible_now = true;
            tr.invuln = e.invuln;
            tr.lift = e.lift;
            if e.reloading {
                tr.reloading_until = tr.reloading_until.max(obs.time + 0.55);
            }

            // Update persistent match rival profile
            let prof = &mut self.profiles[e.id];
            prof.samples = prof.samples.saturating_add(1);
            let a = if prof.samples < 10 { 0.25 } else { 0.04 };
            let to_e = e.pos - obs.pos;
            let dist = to_e.length();
            let closing = -(e.velocity.dot(to_e.normalize_or_zero()));
            let jumping = if e.lift > 1.0 { 1.0 } else { 0.0 };
            if prof.samples == 1 {
                prof.avg_dist = dist;
                prof.rush_score = closing;
                prof.jump_rate = jumping;
            } else {
                prof.avg_dist += (dist - prof.avg_dist) * a;
                prof.rush_score += (closing - prof.rush_score) * a;
                prof.jump_rate += (jumping - prof.jump_rate) * a;
            }
        }

        // Dead-reckon unseen tracks and expire ghosts we look directly at
        let screen_vis = Rect::new(
            obs.screen_rect.x - RADIUS,
            obs.screen_rect.y - RADIUS,
            obs.screen_rect.w + RADIUS * 2.0,
            obs.screen_rect.h + RADIUS * 2.0,
        );
        for tr in &mut self.tracks {
            if !tr.active || tr.visible_now {
                continue;
            }
            let sight_age = obs.time - tr.last_seen;
            let sound_age = obs.time - tr.last_heard;
            if sight_age > 6.0 && sound_age > 4.5 {
                tr.active = false;
                continue;
            }
            if sight_age < 2.0 && tr.vel.length_squared() > 16.0 {
                let damp = (1.0 - sight_age * 0.42).clamp(0.15, 1.0);
                tr.pos = obs.board.move_body(tr.pos, tr.vel * obs.dt * damp);
            }
            if sight_age.min(sound_age) > 0.22
                && screen_vis.contains(tr.pos)
                && fog::can_see_with_smoke(
                    obs.board,
                    obs.pos,
                    obs.facing,
                    obs.lift > 0.0,
                    obs.active_smokes,
                    tr.pos,
                )
            {
                tr.active = false;
            }
        }

        if let Some((cpos, ct)) = self.last_crate_heard
            && (obs.time - ct > 11.0
                || (obs.pos.distance(cpos) <= INTERACT_RADIUS + 8.0 && obs.visible_crates.is_empty()))
        {
            self.last_crate_heard = None;
        }
        if let Some((_, st)) = self.last_combat_sound
            && obs.time - st > 3.5
        {
            self.last_combat_sound = None;
        }
    }

    fn ingest_team_msg(&mut self, msg: TeamMessage) {
        // Decode high-density Neon binary telemetry packet (Custom(0x4E))
        if msg.packet.signal == TeamSignal::Custom(NEON_RADIO_CH)
            && msg.packet.payload_len >= 16
            && msg.packet.payload[0] == NEON_MAGIC[0]
            && msg.packet.payload[1] == NEON_MAGIC[1]
        {
            let p = &msg.packet.payload;
            let tid = usize::from(p[2]);
            let flags = p[3];
            let ex = f32::from_le_bytes([p[4], p[5], p[6], p[7]]);
            let ey = f32::from_le_bytes([p[8], p[9], p[10], p[11]]);
            let vx = f32::from(i16::from_le_bytes([p[12], p[13]]));
            let vy = f32::from(i16::from_le_bytes([p[14], p[15]]));
            let ehp = if msg.packet.payload_len >= 17 {
                f32::from(p[16]) * 0.1
            } else {
                HP
            };
            if tid < MAX_SLOTS && ex.is_finite() && ey.is_finite() {
                let tr = &mut self.tracks[tid];
                if !tr.visible_now && msg.time >= tr.last_seen.max(tr.last_heard) - 0.05 {
                    tr.active = true;
                    tr.pos = vec2(ex, ey);
                    tr.vel = vec2(vx, vy);
                    tr.hp = ehp;
                    tr.last_heard = msg.time;
                }
                if (flags & 0x01) != 0 {
                    self.focus_target = Some((tid, vec2(ex, ey), msg.time));
                }
                if (flags & 0x02) != 0 {
                    // Teammate requests urgent backup!
                    self.active_order = Some(SquadOrder {
                        signal: TeamSignal::NeedBackup,
                        pos: vec2(ex, ey),
                        time: msg.time,
                    });
                }
            }
            return;
        }

        // Standard SDK radio interoperability (works with humans & other AI packages!)
        if msg.packet.signal == TeamSignal::FocusTarget
            && let Some(tid) = msg.packet.target_id
        {
            let pos = msg.packet.pos.unwrap_or(Vec2::ZERO);
            self.focus_target = Some((tid, pos, msg.time));
        }

        if let Some(pos) = msg.packet.pos
            && let Some(tid) = msg.packet.target_id
            && tid < MAX_SLOTS
            && matches!(
                msg.packet.signal,
                TeamSignal::EnemySpotted
                    | TeamSignal::FocusTarget
                    | TeamSignal::AssignFlank
                    | TeamSignal::AssignSuppress
            )
        {
            let tr = &mut self.tracks[tid];
            if !tr.visible_now && msg.time >= tr.last_heard {
                tr.active = true;
                tr.pos = pos;
                tr.last_heard = msg.time;
            }
        }

        let is_for_me = msg.packet.assignee.is_none() || msg.packet.assignee == Some(self.id);
        if !is_for_me {
            return;
        }
        if matches!(
            msg.packet.signal,
            TeamSignal::FocusTarget
                | TeamSignal::NeedBackup
                | TeamSignal::Regroup
                | TeamSignal::PushZone
                | TeamSignal::AssignFlank
                | TeamSignal::AssignSuppress
                | TeamSignal::AssignLoot
                | TeamSignal::LootDrop
        ) {
            self.pending_reply = Some((msg.packet.signal, msg.packet.pos, msg.time));
        }
        if msg.packet.signal == TeamSignal::LootDrop
            && let Some(pos) = msg.packet.pos
        {
            self.ally_loot_drop = Some((pos, msg.time));
            return;
        }
        if let Some(pos) = msg.packet.pos
            && matches!(
                msg.packet.signal,
                TeamSignal::NeedBackup
                    | TeamSignal::Regroup
                    | TeamSignal::PushZone
                    | TeamSignal::AssignFlank
                    | TeamSignal::AssignSuppress
                    | TeamSignal::AssignLoot
            )
        {
            self.active_order = Some(SquadOrder {
                signal: msg.packet.signal,
                pos,
                time: msg.time,
            });
        }
    }

    /// Selects the highest-priority visible enemy (prioritizing kill-confirms, focus fire, threats, and clean LOS).
    fn select_target<'a>(&self, obs: &'a BotView<'a>, spec: WeaponSpec) -> Option<&'a VisibleEnemy> {
        let focus_id = self
            .focus_target
            .filter(|&(_, _, t)| obs.time - t <= 2.8)
            .map(|(id, _, _)| id);

        let mut best: Option<(f32, &'a VisibleEnemy)> = None;
        for e in obs.visible_enemies {
            let d = obs.pos.distance(e.pos);
            let clear = has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0);
            let low_cov = !clear && low_cover_between(obs.board, obs.pos, e.pos);

            let mut sc = 120.0 - d * 0.28;
            if e.invuln {
                sc -= 140.0;
            }
            if clear {
                sc += 45.0;
            } else if low_cov {
                sc += 18.0;
            } else {
                sc -= 25.0;
            }
            if d <= obs.range {
                sc += 30.0;
            } else {
                sc -= 40.0;
            }
            // Finish wounded / one-shot enemies immediately!
            let eff_hp = e.hp + f32::from(e.armor.tier()) * 2.2;
            if e.hp <= spec.damage_per_shot * 1.1 {
                sc += 55.0;
            } else if e.hp <= 4.5 {
                sc += 34.0;
            } else {
                sc += (HP - eff_hp.min(HP)) * 2.6;
            }
            if e.reloading {
                sc += 22.0;
            }
            if e.burning {
                sc += 10.0;
            }
            // Squad focus fire synergy!
            if focus_id == Some(e.id) {
                sc += 38.0;
            }
            // Prioritize enemy looking straight at us (active lethal threat)
            let to_me = (obs.pos - e.pos).normalize_or_zero();
            if e.facing.dot(to_me) > 0.78 {
                sc += 14.0;
                if e.aiming {
                    sc += 10.0;
                }
            }
            // Slight penalty if teammate currently blocks our line to this target
            if ally_blocks_line(obs.pos, e.pos, obs.teammates) {
                sc -= 16.0;
            }

            if best.is_none_or(|(bs, _)| sc > bs) {
                best = Some((sc, e));
            }
        }
        best.map(|(_, e)| e)
    }

    /// Exact quadratic ballistic intercept with wall clamping & strafe-jitter damping.
    fn compute_aim_point(&self, obs: &BotView<'_>, e: &VisibleEnemy, spec: WeaponSpec, elevated: bool) -> Vec2 {
        let r = e.pos - obs.pos;
        let dist = r.length();
        let speed = spec.projectile_speed.max(150.0);

        // Solve |r + v*t|^2 = (s*t)^2
        let v = e.velocity;
        let a = v.length_squared() - speed * speed;
        let b = 2.0 * r.dot(v);
        let c = r.length_squared();
        let mut t = if a.abs() < 1e-3 {
            if b.abs() > 1e-3 { (-c / b).max(0.0) } else { dist / speed }
        } else {
            let disc = b * b - 4.0 * a * c;
            if disc >= 0.0 {
                let sq = disc.sqrt();
                let t1 = (-b - sq) / (2.0 * a);
                let t2 = (-b + sq) / (2.0 * a);
                if t1 > 0.0 && t2 > 0.0 {
                    t1.min(t2)
                } else if t1 > 0.0 {
                    t1
                } else if t2 > 0.0 {
                    t2
                } else {
                    dist / speed
                }
            } else {
                dist / speed
            }
        };

        // Clamp lead time and dampen slightly when enemy is rapidly jitter-strafing
        let jitter = if e.id < MAX_SLOTS {
            self.tracks[e.id].strafe_jitter
        } else {
            0.0
        };
        let lead_scale = (1.0 - jitter * 0.32).clamp(0.58, 1.0);
        t = (t * lead_scale).clamp(0.0, 0.56);

        let mut aim_pt = if t > 0.004 && v.length_squared() > 4.0 {
            obs.board.move_body(e.pos, v * t)
        } else {
            e.pos
        };

        // Corner-edge visibility bias so we don't clip wall corners when only half of enemy is exposed
        let dir = (e.pos - obs.pos).normalize_or_zero();
        let side = vec2(-dir.y, dir.x);
        let open_l = has_los(obs.board, obs.pos, e.pos + side * RADIUS, elevated);
        let open_r = has_los(obs.board, obs.pos, e.pos - side * RADIUS, elevated);
        if open_l != open_r {
            aim_pt += side * if open_l { 1.4 } else { -1.4 };
        }
        // If predicted point lost LOS behind a corner, pull back toward visible enemy center
        if !has_los(obs.board, obs.pos, aim_pt, elevated) {
            aim_pt = e.pos;
        }
        aim_pt
    }

    /// Priority 1 survival: escape Frag explosions and Incendiary fire zones.
    fn evade_hazards(&self, obs: &BotView<'_>) -> Option<(Vec2, bool)> {
        let mut danger_pos: Option<Vec2> = None;
        let mut urgent_jump = false;

        for g in obs.grenade_threats {
            if g.kind == GrenadeKind::Smoke {
                continue;
            }
            let pred = g.pos + g.velocity * g.fuse.min(0.45);
            let d = obs.pos.distance(pred).min(obs.pos.distance(g.pos));
            if g.fuse <= 1.85 && d < g.radius + 20.0 {
                danger_pos = Some(pred);
                break;
            }
        }
        if danger_pos.is_none() {
            for f in obs.fire_hazards {
                let d = obs.pos.distance(f.pos);
                if d < f.radius + 14.0 {
                    danger_pos = Some(f.pos);
                    urgent_jump = d < f.radius && obs.lift <= 0.0 && obs.jump_cooldown <= 0.0;
                    break;
                }
            }
        }
        let hazard = danger_pos?;

        let mut best_dir = (obs.pos - hazard).normalize_or_zero();
        let mut best_score = f32::NEG_INFINITY;
        for k in 0..12 {
            let ang = (k as f32) * (std::f32::consts::TAU / 12.0);
            let dir = vec2(ang.cos(), ang.sin());
            let probe = obs.board.move_body(obs.pos, dir * 28.0);
            if probe.distance_squared(obs.pos) < 48.0 {
                continue;
            }
            let mut sc = probe.distance(hazard);
            for g in obs.grenade_threats {
                if g.kind != GrenadeKind::Smoke && g.fuse <= 1.9 {
                    let pred = g.pos + g.velocity * g.fuse.min(0.45);
                    if probe.distance(pred) < g.radius + 8.0 {
                        sc -= 140.0;
                    }
                }
            }
            for f in obs.fire_hazards {
                if probe.distance(f.pos) < f.radius + 6.0 {
                    sc -= 120.0;
                }
            }
            // Prefer moving away from close visible enemies while escaping
            for e in obs.visible_enemies {
                if probe.distance(e.pos) < 60.0 {
                    sc -= 25.0;
                }
            }
            if sc > best_score {
                best_score = sc;
                best_dir = dir;
            }
        }
        Some((best_dir, urgent_jump))
    }

    /// Priority 2 survival: detect incoming shots and return (dodge_dir, should_jump).
    /// Only jump-dodges when jumping won't sabotage our own ADS laser spray (unless lethal weapon / reloading / CQC).
    fn evade_incoming_shots(
        &self,
        obs: &BotView<'_>,
        allow_jump: bool,
        enemy_lethal_burst: bool,
    ) -> Option<(Vec2, bool)> {
        let body = obs.pos - Vec2::Y * 11.0;
        let mut best: Option<(f32, Vec2, bool)> = None;

        for shot in obs.incoming_shots {
            let bullet_pt = shot.pos - Vec2::Y * shot.height;
            let to_me = body - bullet_pt;
            let along = to_me.dot(shot.dir);
            if along < -4.0 || along > shot.speed * 0.34 {
                continue;
            }
            let perp = to_me.perp_dot(shot.dir).abs();
            if perp > 13.5 {
                continue;
            }
            let tti = (along.max(0.0)) / shot.speed.max(100.0);
            let side = vec2(-shot.dir.y, shot.dir.x);
            let pref_sign = if to_me.dot(side) >= 0.0 { 1.0 } else { -1.0 };
            let mut dodge = side * pref_sign;
            if obs.board.move_body(obs.pos, dodge * 16.0).distance_squared(obs.pos) < 40.0 {
                dodge = -dodge;
            }
            // Jump-dodge ground shots when enemy shoots slow/high-damage projectiles (Crossbow/Shotgun/Sniper)
            // or when we are reloading/cycling/low-HP, without ruining our own long-range Carbine/SMG ADS spray!
            let slow_or_lethal_shot = shot.speed < 750.0 || enemy_lethal_burst || obs.hp < 5.5 || obs.reloading || obs.cycling;
            let can_jump_over = allow_jump
                && slow_or_lethal_shot
                && shot.height <= LOW_COVER_H
                && obs.lift <= 0.0
                && obs.jump_cooldown <= 0.0
                && tti <= 0.30;
            if best.is_none_or(|(bt, _, _)| tti < bt) {
                best = Some((tti, dodge, can_jump_over));
            }
        }
        best.map(|(_, d, j)| (d, j))
    }

    /// Fast bounded local cover search (±4 tiles = max 81 tiles, ultra fast < 10us).
    fn find_local_cover_tile(&self, obs: &BotView<'_>, threat_pos: Vec2, radius_tiles: i32) -> Option<IVec2> {
        let sc = cell(obs.pos);
        let side = obs.board.side() as i32;
        let mut best: Option<(f32, IVec2)> = None;

        for dy in -radius_tiles..=radius_tiles {
            for dx in -radius_tiles..=radius_tiles {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let t = sc + ivec2(dx, dy);
                if t.x < 0 || t.y < 0 || t.x >= side || t.y >= side || obs.board.wall(t) {
                    continue;
                }
                let p = center(t);
                // Quick reject fire hazards
                if obs.fire_hazards.iter().any(|f| p.distance(f.pos) < f.radius + 8.0) {
                    continue;
                }
                if has_los(obs.board, threat_pos, p, false) {
                    continue;
                }
                // Check walkability from current tile (prefer adjacent or clean path)
                let dist_self = obs.pos.distance(p);
                let dist_threat = p.distance(threat_pos);
                let wall_adj = DIRS4.iter().filter(|&&d| obs.board.wall(t + d)).count() as f32;
                // Prefer 1–2 adjacent walls (cover without trapping in a 3-wall box)
                let cover_bonus = if wall_adj >= 1.0 && wall_adj <= 2.0 { 16.0 } else { 4.0 };
                let score = -dist_self * 1.15 + dist_threat * 0.28 + cover_bonus;
                if best.is_none_or(|(bs, _)| score > bs) {
                    best = Some((score, t));
                }
            }
        }
        best.map(|(_, t)| t)
    }

    /// Precision airburst Frag / Incendiary / defensive Smoke launcher with strict friendly-fire prevention.
    fn try_throw_grenade(&self, obs: &BotView<'_>, primary_enemy: Option<&VisibleEnemy>) -> Option<GrenadeThrow> {
        let (kind, count) = obs.throwable?;
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return None;
        }

        let ally_in_blast = |landing: Vec2, safe_r: f32| -> bool {
            let r2 = safe_r * safe_r;
            if obs.pos.distance_squared(landing) < (FRAG_RADIUS - 14.0).powi(2) && kind != GrenadeKind::Smoke {
                return true;
            }
            obs.teammates.iter().any(|t| t.pos.distance_squared(landing) <= r2)
        };

        // Ensure no immediately adjacent high wall bounces our lethal grenade back into our face!
        let immediate_high_wall_blocked = |target: Vec2| -> bool {
            let dir = (target - obs.pos).normalize_or_zero();
            if dir == Vec2::ZERO {
                return true;
            }
            let probe = obs.pos + dir * 13.5;
            matches!(
                obs.board.cell_kind(cell(probe)),
                CellKind::Boundary | CellKind::StoneHigh | CellKind::WoodHigh | CellKind::Void
            )
        };

        match kind {
            GrenadeKind::Frag => {
                // Target either a visible non-invuln enemy or a very fresh unseen enemy behind cover!
                let cand: Option<(Vec2, Vec2, bool, bool)> = if let Some(e) = primary_enemy {
                    (!e.invuln).then_some((e.pos, e.velocity, true, e.aiming || e.reloading))
                } else {
                    self.tracks
                        .iter()
                        .filter(|tr| tr.active && !tr.invuln && obs.time - tr.last_seen <= 1.7)
                        .min_by(|a, b| {
                            a.pos
                                .distance_squared(obs.pos)
                                .total_cmp(&b.pos.distance_squared(obs.pos))
                        })
                        .map(|tr| (tr.pos, tr.vel, false, false))
                };
                let (epos, evel, is_vis, enemy_slow) = cand?;
                let raw_dist = obs.pos.distance(epos);
                let behind_cover = !has_los(obs.board, obs.pos, epos, false);
                // Throw when behind cover (up to 195px), or enemy is ADS/reloading (up to 165px),
                // or short-mid range (64..132px) where airburst arrives before they can sprint out of 76px radius!
                let max_effective = if behind_cover {
                    195.0
                } else if enemy_slow {
                    165.0
                } else {
                    132.0
                };
                if !(62.0..=max_effective).contains(&raw_dist) {
                    return None;
                }
                if is_vis && !behind_cover && raw_dist < 66.0 && obs.hp > 5.5 {
                    return None;
                }

                let est_flight = (0.36 + raw_dist.min(MAX_THROW_RANGE) / 290.0).clamp(0.40, 0.98);
                let lead_pos = if evel.length_squared() > 9.0 {
                    obs.board.move_body(epos, evel * (est_flight * 0.52))
                } else {
                    epos
                };
                // Compensate for thrower velocity bonus (`vel = delta/flight + my_vel*0.25`)
                let compensated = lead_pos - self.my_vel * (0.25 * est_flight);
                let target = clamp_throw_point(obs.pos, compensated, 62.0);
                let final_dist = obs.pos.distance(target);
                let actual_flight = (0.36 + final_dist / 290.0).clamp(0.40, 0.98);

                if final_dist < 62.0
                    || ally_in_blast(lead_pos, FRAG_RADIUS + 26.0)
                    || ally_in_blast(target, FRAG_RADIUS + 26.0)
                    || immediate_high_wall_blocked(target)
                {
                    return None;
                }

                // Airburst right on arrival so opponent has zero time to escape!
                let fuse = (actual_flight - 0.01).clamp(0.35, FRAG_FUSE);
                Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: Some(fuse),
                })
            }
            GrenadeKind::Incendiary => {
                let cand: Option<(Vec2, Vec2)> = if let Some(e) = primary_enemy {
                    (!e.invuln).then_some((e.pos, e.velocity))
                } else {
                    self.tracks
                        .iter()
                        .filter(|tr| tr.active && !tr.invuln && obs.time - tr.last_seen <= 1.8)
                        .min_by(|a, b| {
                            a.pos
                                .distance_squared(obs.pos)
                                .total_cmp(&b.pos.distance_squared(obs.pos))
                        })
                        .map(|tr| (tr.pos, tr.vel))
                };
                let (epos, evel) = cand?;
                let raw_dist = obs.pos.distance(epos);
                if !(68.0..=MAX_THROW_RANGE).contains(&raw_dist) {
                    return None;
                }
                let est_flight = (0.36 + raw_dist / 290.0).clamp(0.40, 0.98);
                let lead_pos = obs.board.move_body(epos, evel * (est_flight * 0.45));
                let target = clamp_throw_point(obs.pos, lead_pos - self.my_vel * (0.25 * est_flight), 68.0);
                if ally_in_blast(lead_pos, 84.0)
                    || ally_in_blast(target, 84.0)
                    || immediate_high_wall_blocked(target)
                {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: None,
                })
            }
            GrenadeKind::Smoke => {
                let hurt_recently = obs.time - obs.last_hurt < 1.1;
                let under_fire = !obs.incoming_shots.is_empty();
                let low_ally = obs
                    .teammates
                    .iter()
                    .filter(|t| t.hp < 5.2 && t.pos.distance(obs.pos) <= 170.0)
                    .min_by(|a, b| a.hp.total_cmp(&b.hp));

                let need_self_smoke = if self.mode == ModeKind::Elim {
                    obs.hp <= 7.8 && (hurt_recently || under_fire)
                } else {
                    obs.hp <= 6.2 && (hurt_recently || under_fire)
                };
                let loot_smoke = self.mode == ModeKind::Loot
                    && !obs.visible_crates.is_empty()
                    && primary_enemy.is_some_and(|e| !e.invuln && e.pos.distance(obs.pos) > 120.0);

                if !need_self_smoke && low_ally.is_none() && !loot_smoke {
                    return None;
                }
                let raw = if let Some(ally) = low_ally {
                    if let Some(e) = primary_enemy {
                        ally.pos + (e.pos - ally.pos).normalize_or_zero() * 32.0
                    } else {
                        ally.pos
                    }
                } else if loot_smoke {
                    obs.visible_crates[0].pos
                } else if let Some(e) = primary_enemy {
                    obs.pos + (e.pos - obs.pos).normalize_or_zero() * 44.0
                } else if let Some(hdir) = self.hit_alert_dir {
                    obs.pos + hdir * 42.0
                } else {
                    obs.pos + obs.facing * 36.0
                };
                let target = clamp_throw_point(obs.pos, raw, MIN_THROW_RANGE);
                Some(GrenadeThrow {
                    kind,
                    target,
                    fuse: Some(0.45),
                })
            }
        }
    }

    /// Evaluates ground drops & crates for interaction, optimal replace slot, and opportunistic pickup.
    fn evaluate_loot(
        &self,
        obs: &BotView<'_>,
        density: f32,
        cur_spec: WeaponSpec,
    ) -> (bool, Option<usize>, Option<Vec2>) {
        let cur_score = rate_weapon(cur_spec, density, None, self.mode);
        let p1_weapon = match obs.loadout_slots[SLOT_PRIMARY_1] {
            Some(SlotEntry { item: SlotItem::Weapon(w), .. }) => Some(w),
            _ => None,
        };
        let p2_weapon = match obs.loadout_slots[SLOT_PRIMARY_2] {
            Some(SlotEntry { item: SlotItem::Weapon(w), .. }) => Some(w),
            _ => None,
        };
        let has_free_primary = p1_weapon.is_none() || p2_weapon.is_none();

        let weaker_primary_slot = || -> Option<usize> {
            match (p1_weapon, p2_weapon) {
                (Some(w1), Some(w2)) => {
                    let s1 = rate_weapon(weapon_spec(w1), density, None, self.mode);
                    let s2 = rate_weapon(weapon_spec(w2), density, None, self.mode);
                    Some(if s1 <= s2 { SLOT_PRIMARY_1 } else { SLOT_PRIMARY_2 })
                }
                _ => None,
            }
        };

        let drop_value = |d: &DropInfo| -> (f32, Option<usize>) {
            if d.ttl < 0.8 {
                return (0.0, None);
            }
            if let Some(vest) = d.armor
                && vest.is_upgrade_over(obs.armor)
            {
                let tier_gain = f32::from(vest.level.tier()) - f32::from(obs.armor.level.tier());
                let val = 28.0 + tier_gain * 18.0 + vest.durability_ratio() * 8.0;
                return (val, None);
            }
            if let Some((gkind, _)) = d.throwable {
                let want = match obs.throwable {
                    None => true,
                    Some((held, cnt)) => {
                        (held == gkind && cnt < MAX_THROWABLE_STACK)
                            || (held != GrenadeKind::Frag && gkind == GrenadeKind::Frag && cnt == 1)
                    }
                };
                if want {
                    let val = if gkind == GrenadeKind::Frag { 18.0 } else { 11.0 };
                    return (val, None);
                }
            }
            if let Some(w) = d.weapon {
                let s = weapon_spec(w);
                if s.is_melee {
                    return (0.0, None);
                }
                let sc = rate_weapon(s, density, None, self.mode);
                if s.is_sidearm {
                    let cur_side_sc = match obs.loadout_slots[SLOT_SIDEARM] {
                        Some(SlotEntry { item: SlotItem::Weapon(sw), .. }) => {
                            rate_weapon(weapon_spec(sw), density, None, self.mode)
                        }
                        _ => -100.0,
                    };
                    if sc > cur_side_sc + 1.0 {
                        return ((sc - cur_side_sc).max(6.0), None);
                    }
                    return (0.0, None);
                }
                if cur_spec.is_melee || cur_spec.is_sidearm {
                    return (60.0 + sc, None);
                }
                if has_free_primary {
                    // Prefer carrying a complementary second primary!
                    let complementary = p1_weapon
                        .or(p2_weapon)
                        .is_some_and(|pw| weapon_class(pw) != s.class);
                    let bonus = if complementary { 14.0 } else { 7.0 };
                    return ((sc * 0.5 + bonus).max(8.0), None);
                }
                if let Some(rep) = weaker_primary_slot() {
                    let rep_w = match obs.loadout_slots[rep] {
                        Some(SlotEntry { item: SlotItem::Weapon(rw), .. }) => rw,
                        _ => obs.weapon_kind,
                    };
                    let rep_sc = rate_weapon(weapon_spec(rep_w), density, None, self.mode);
                    if sc > rep_sc + 1.5 {
                        return (14.0 + (sc - rep_sc) * 2.5, Some(rep));
                    }
                }
                if sc > cur_score + 2.0 {
                    return (12.0 + (sc - cur_score) * 2.0, weaker_primary_slot());
                }
            }
            (0.0, None)
        };

        let mut interact_now = false;
        let mut replace_slot = None;

        // Immediate pickup check within INTERACT_RADIUS
        let mut best_near_val = 0.0f32;
        for d in obs.visible_drops {
            if obs.pos.distance(d.pos) <= INTERACT_RADIUS {
                let (v, rep) = drop_value(d);
                if v > best_near_val {
                    best_near_val = v;
                    interact_now = true;
                    replace_slot = rep;
                }
            }
        }
        // Remember closest visible crate so we don't lose track of it if we turn away for 1 tick
        let want_crate = cur_spec.is_melee
            || cur_spec.is_sidearm
            || (has_free_primary && obs.visible_enemies.is_empty())
            || obs.armor.level.tier() < 2
            || obs.throwable.is_none();
        if !interact_now
            && want_crate
            && obs
                .visible_crates
                .iter()
                .any(|c| obs.pos.distance(c.pos) <= INTERACT_RADIUS)
        {
            interact_now = true;
        }

        // Opportunistic loot navigation goal
        let mut best_goal: Option<(f32, Vec2)> = None;
        let urgent_armed = cur_spec.is_melee || (cur_spec.is_sidearm && self.mode == ModeKind::Loot);
        let safe_for_loot = obs.visible_enemies.is_empty() && obs.hp >= 5.5;

        if urgent_armed || safe_for_loot {
            let max_drop_dist = if urgent_armed { 440.0 } else { 155.0 };
            for d in obs.visible_drops {
                let dist = obs.pos.distance(d.pos);
                if dist > max_drop_dist {
                    continue;
                }
                let (v, _) = drop_value(d);
                if v <= 0.0 {
                    continue;
                }
                let score = v * 2.4 - dist * 0.28;
                if best_goal.is_none_or(|(bs, _)| score > bs) {
                    best_goal = Some((score, d.pos));
                }
            }
            if want_crate {
                let crate_base = if cur_spec.is_melee {
                    210.0
                } else if cur_spec.is_sidearm {
                    130.0
                } else if obs.armor.level.tier() == 0 {
                    44.0
                } else {
                    24.0
                };
                let max_crate_dist = if urgent_armed {
                    460.0
                } else if obs.armor.level.tier() == 0 {
                    125.0
                } else {
                    82.0
                };
                for c in obs.visible_crates {
                    let dist = obs.pos.distance(c.pos);
                    if dist > max_crate_dist {
                        continue;
                    }
                    let score = crate_base - dist * 0.30;
                    if best_goal.is_none_or(|(bs, _)| score > bs) {
                        best_goal = Some((score, c.pos));
                    }
                }
                if best_goal.is_none()
                    && urgent_armed
                    && let Some((cpos, _)) = self.last_crate_heard
                {
                    best_goal = Some((crate_base * 0.7, cpos));
                }
            }
        }

        (interact_now, replace_slot, best_goal.map(|(_, p)| p))
    }

    /// Instant combat slot switching: dry mag swap OR optimal range swap.
    fn pick_switch_slot(
        &self,
        obs: &BotView<'_>,
        density: f32,
        cur_spec: WeaponSpec,
        enemy_dist: Option<f32>,
    ) -> Option<usize> {
        if self.swap_cooldown > 0.0 || obs.switch_cooldown > 0.0 {
            return None;
        }
        let mag_dry_in_fight = enemy_dist.is_some()
            && (obs.ammo.is_some_and(|(r, _)| r == 0)
                || (obs.reloading && obs.ammo.is_some_and(|(r, _)| r <= 1)));

        if cur_spec.is_melee || mag_dry_in_fight {
            return (0..SLOT_THROWABLE)
                .filter(|&idx| idx != obs.active_slot)
                .filter_map(|idx| match obs.loadout_slots[idx] {
                    Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        ammo,
                        ..
                    }) => {
                        let s = weapon_spec(w);
                        let loaded = s.is_melee || ammo.is_none_or(|r| r > 0);
                        (!s.is_melee && loaded)
                            .then_some((idx, rate_weapon(s, density, enemy_dist, self.mode)))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(idx, _)| idx);
        }

        // Out-of-combat auto-equip: ALWAYS pre-equip our highest-rated loaded firearm (fixes Pistol stuck active after looting primary!)
        let Some(d) = enemy_dist else {
            let active_sc = rate_weapon(cur_spec, density, None, self.mode);
            return (0..SLOT_THROWABLE)
                .filter(|&idx| idx != obs.active_slot)
                .filter_map(|idx| match obs.loadout_slots[idx] {
                    Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        ammo,
                        ..
                    }) => {
                        let s = weapon_spec(w);
                        let loaded = ammo.is_none_or(|r| r > 0);
                        if s.is_melee || !loaded {
                            return None;
                        }
                        let sc = rate_weapon(s, density, None, self.mode);
                        (sc > active_sc + 2.0).then_some((idx, sc))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(idx, _)| idx);
        };

        // Dynamic range-optimal switching (e.g., Shotgun up close vs Carbine/Crossbow at range)
        let active_sc = rate_weapon(cur_spec, density, Some(d), self.mode);
        (0..SLOT_THROWABLE)
            .filter(|&idx| idx != obs.active_slot)
            .filter_map(|idx| match obs.loadout_slots[idx] {
                Some(SlotEntry {
                    item: SlotItem::Weapon(w),
                    ammo,
                    ..
                }) => {
                    let s = weapon_spec(w);
                    let loaded = ammo.is_none_or(|r| r > 0);
                    if s.is_melee || !loaded {
                        return None;
                    }
                    let sc = rate_weapon(s, density, Some(d), self.mode);
                    (sc > active_sc + 5.5).then_some((idx, sc))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx)
    }

    /// Optimal combat spacing range based on our weapon vs enemy weapon.
    fn desired_spacing(&self, obs: &BotView<'_>, spec: WeaponSpec, enemy: &VisibleEnemy) -> (f32, f32) {
        let ev = WeaponEval::from_spec(spec);
        let e_spec = weapon_spec(enemy.weapon);
        let e_ev = WeaponEval::from_spec(e_spec);

        let (mut min_r, mut max_r): (f32, f32) = if ev.is_melee {
            (10.0, spec.range * 0.85)
        } else if ev.is_shotgun_like {
            // Shotgun: 8 pellets in 18° cone => < 48px lands ALL pellets for instant 1-shot kill!
            (18.0, 48.0)
        } else if ev.is_sniper_like {
            (120.0, obs.range.min(320.0))
        } else if ev.is_auto && spec.estimated_dps >= 34.0 {
            // High-DPS SMG (v9): 100% damage curve <= 99px, shreds at 44 DPS!
            (42.0, 108.0)
        } else if ev.is_auto {
            // Precision Rifle (Carbine): keep ADS laser up to 210px (never sprint-break ADS!)
            (88.0, 210.0)
        } else if spec.damage_per_shot >= 15.0 {
            // Crossbow: mid range so jump-elevated un-dodgeable bolt hits reliably!
            (62.0, 165.0)
        } else {
            (44.0, 120.0)
        };

        // Counter-spacing against opponent weapon class
        if !ev.is_shotgun_like && !ev.is_melee && (e_ev.is_shotgun_like || e_ev.is_melee) {
            min_r = min_r.max(115.0);
            max_r = max_r.max(170.0);
        } else if !ev.is_sniper_like && e_ev.is_sniper_like {
            max_r = max_r.min(125.0);
        }
        (min_r, max_r.min(obs.range * 0.92))
    }

    /// Shares a spare primary firearm with an under-equipped nearby teammate when out of combat.
    fn try_share_gear(
        &mut self,
        obs: &BotView<'_>,
        density: f32,
    ) -> Option<(Vec2, Option<BotDropAction>, Option<TeamPacket>)> {
        if obs.teammates.is_empty()
            || !obs.visible_enemies.is_empty()
            || obs.hp < 7.0
            || obs.time - self.last_share_time < 5.0
        {
            return None;
        }
        let mut spare: Option<(usize, f32)> = None;
        for idx in [SLOT_PRIMARY_1, SLOT_PRIMARY_2] {
            if idx == obs.active_slot {
                continue;
            }
            if let Some(SlotEntry { item: SlotItem::Weapon(w), .. }) = obs.loadout_slots[idx] {
                let s = weapon_spec(w);
                if !s.is_melee && !s.is_sidearm {
                    let sc = rate_weapon(s, density, None, self.mode);
                    if spare.is_none_or(|(_, b)| sc > b) {
                        spare = Some((idx, sc));
                    }
                }
            }
        }
        let (spare_slot, spare_sc) = spare?;
        let needy = obs
            .teammates
            .iter()
            .filter(|t| {
                t.pos.distance(obs.pos) <= 140.0
                    && spare_sc > rate_weapon(weapon_spec(t.weapon), density, None, self.mode) + 4.0
            })
            .min_by(|a, b| a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos)))?;

        if obs.pos.distance(needy.pos) <= 52.0 {
            self.last_share_time = obs.time;
            let drop_pos = obs.pos + (needy.pos - obs.pos).normalize_or_zero() * 14.0;
            Some((
                Vec2::ZERO,
                Some(BotDropAction::Slot(spare_slot)),
                Some(TeamPacket::order(
                    TeamSignal::LootDrop,
                    Some(needy.id),
                    Some(drop_pos),
                    None,
                )),
            ))
        } else {
            let (dir, _) = self.step_toward(obs, needy.pos);
            Some((dir, None, None))
        }
    }

    /// Emits encrypted Neon telemetry + standard squad radio callouts.
    fn build_team_radio(&mut self, obs: &BotView<'_>, target: Option<&VisibleEnemy>) -> Option<TeamPacket> {
        if obs.teammates.is_empty() || obs.time - self.last_radio_sent < TEAM_MSG_COOLDOWN + 0.04 {
            return None;
        }

        // Reply to pending order from human/ally
        if let Some((sig, pos, sent_at)) = self.pending_reply.take()
            && obs.time - sent_at <= 2.2
        {
            let decline = (obs.hp < 4.5
                && matches!(
                    sig,
                    TeamSignal::FocusTarget | TeamSignal::AssignFlank | TeamSignal::AssignSuppress | TeamSignal::PushZone
                ))
                || (matches!(sig, TeamSignal::LootDrop | TeamSignal::AssignLoot)
                    && pos.is_some_and(|p| p.distance(obs.pos) > 250.0)
                    && obs.armor.level.tier() >= 2);
            if decline {
                self.active_order = None;
                if matches!(sig, TeamSignal::LootDrop | TeamSignal::AssignLoot) {
                    self.ally_loot_drop = None;
                }
            }
            self.last_radio_sent = obs.time;
            return Some(TeamPacket::quick(
                if decline { TeamSignal::DeclineOrder } else { TeamSignal::AckOrder },
                None,
                None,
            ));
        }

        if let Some(e) = target
            && !e.invuln
        {
            let need_backup = obs.hp <= 5.5 || obs.visible_enemies.len() >= 2;
            let focus = e.hp <= 6.5 || obs.visible_enemies.len() == 1;

            // Alternate between standard FocusTarget/NeedBackup (for human/mixed teammates)
            // and high-frequency Neon binary Custom(0x4E) (exact pos+vel+hp sync for Neon squadmates)
            if obs.time - self.last_callout_sent >= 1.15 {
                self.last_callout_sent = obs.time;
                self.last_radio_sent = obs.time;
                let sig = if need_backup {
                    TeamSignal::NeedBackup
                } else if focus {
                    TeamSignal::FocusTarget
                } else {
                    TeamSignal::EnemySpotted
                };
                return Some(TeamPacket::quick(sig, Some(e.pos), Some(e.id)));
            }

            let mut buf = [0u8; 17];
            buf[0] = NEON_MAGIC[0];
            buf[1] = NEON_MAGIC[1];
            buf[2] = e.id as u8;
            buf[3] = u8::from(focus) | (u8::from(need_backup) << 1);
            buf[4..8].copy_from_slice(&e.pos.x.to_le_bytes());
            buf[8..12].copy_from_slice(&e.pos.y.to_le_bytes());
            let vx = (e.velocity.x.clamp(-3000.0, 3000.0)).round() as i16;
            let vy = (e.velocity.y.clamp(-3000.0, 3000.0)).round() as i16;
            buf[12..14].copy_from_slice(&vx.to_le_bytes());
            buf[14..16].copy_from_slice(&vy.to_le_bytes());
            buf[16] = (e.hp * 10.0).clamp(0.0, 255.0).round() as u8;
            self.last_radio_sent = obs.time;
            return Some(TeamPacket::custom(NEON_RADIO_CH, &buf));
        }
        None
    }

    /// Corridor-slicing forward vision with brief rear-flank check every 0.40s:
    /// Looks down the longest open corridor/unexplored corner so WE spot enemies FIRST down hallways!
    fn corridor_slice_dir(&self, obs: &BotView<'_>, base_dir: Vec2, allow_rear_glance: bool) -> Vec2 {
        let base = if base_dir.length_squared() > 0.01 {
            base_dir.normalize()
        } else {
            obs.facing.normalize_or_zero()
        };
        if base == Vec2::ZERO {
            return Vec2::X;
        }
        // Quick 1-tick rear check every 24 ticks (0.40s) so flanks never catch us off-guard
        if allow_rear_glance && self.tick % 24 == 23 {
            return -base;
        }
        let mut best_dir = base;
        let mut best_score = ray_distance(obs.board, obs.pos, base, false);
        for &ang in &[-0.52f32, 0.52, -0.92, 0.92] {
            let probe = base.rotate(Vec2::from_angle(ang));
            let reach = ray_distance(obs.board, obs.pos, probe, false);
            let sample = cell(obs.pos + probe * reach.min(88.0));
            let stale_bonus = if obs.board.in_bounds(sample)
                && obs.time - self.explored_at[index(sample)] > 3.5
            {
                28.0
            } else {
                0.0
            };
            if reach + stale_bonus > best_score + 16.0 {
                best_score = reach + stale_bonus;
                best_dir = probe;
            }
        }
        best_dir
    }

    /// Computes deterministic squad role rank (0..squad_size) among alive squadmates for automatic pincer flanks.
    fn squad_role_rank(&self, obs: &BotView<'_>) -> usize {
        obs.teammates.iter().filter(|t| t.id < obs.id).count()
    }

    /// Offsets a target waypoint laterally for Duo/Squad flankers:
    /// - Duo (2P): tight 46px fireteam angle so both bots arrive together for instant 2v1 crossfire!
    /// - Squad (4P): ranks 0&1 form tight push pair (0 / 44px), ranks 2&3 wrap wide flanks (±84px)!
    fn pincer_approach_point(&self, obs: &BotView<'_>, enemy_pos: Vec2) -> Vec2 {
        if obs.team_state.team_size < 2 || obs.teammates.is_empty() {
            return enemy_pos;
        }
        let dist = obs.pos.distance(enemy_pos);
        if dist < 72.0 {
            return enemy_pos;
        }
        let rank = self.squad_role_rank(obs);
        if rank == 0 {
            return enemy_pos;
        }
        let from_enemy = (obs.pos - enemy_pos).normalize_or_zero();
        if from_enemy == Vec2::ZERO {
            return enemy_pos;
        }
        let perp = vec2(-from_enemy.y, from_enemy.x);
        let flank_offset = if obs.team_state.team_size <= 2 {
            // Duo: tight 46px offset so teammates stay synchronized and melt 2v1!
            perp * 46.0
        } else {
            match rank % 4 {
                1 => perp * 44.0,
                2 => -perp * 84.0,
                _ => perp * 84.0,
            }
        };
        let raw = enemy_pos + flank_offset;
        if let Some(tile) = nearest_walkable_tile(obs.board, cell(raw)) {
            center(tile)
        } else {
            enemy_pos
        }
    }
}

impl BotController for NeonBot {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn name(&self) -> &'static str {
        match self.mode {
            ModeKind::Elim => "Antigravity-Gemini4Neon/elim",
            ModeKind::Loot => "Antigravity-Gemini4Neon/loot",
            ModeKind::Loadout => "Antigravity-Gemini4Neon/loadout",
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
        match mode {
            MatchMode::LootDeathmatch => None,
            MatchMode::Elimination => {
                // Smoke enables life-saving disengages & HP regen in multi-player Elimination!
                Some(GrenadeKind::Smoke)
            }
            MatchMode::LoadoutDeathmatch => {
                if board.density() >= 30 && self.id % 4 == 3 {
                    Some(GrenadeKind::Incendiary)
                } else {
                    Some(GrenadeKind::Frag)
                }
            }
        }
    }

    fn choose_respawn_weapon(
        &self,
        _level: Level,
        board: &Board,
        fallback: WeaponKind,
        _stats: &[MatchStats; MAX_SLOTS],
    ) -> WeaponKind {
        let all = skirmish_weapons();
        self.best_weapon_in(board, &all, fallback)
    }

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
        unlocked
            .iter()
            .copied()
            .max_by(|&a, &b| {
                let score_tdm = |w: WeaponKind| {
                    let s = weapon_spec(w);
                    let mut sc = self.weapon_meta_score(w, density);
                    if !s.is_melee && !s.is_sidearm && !teammate_weapons.is_empty() {
                        let dup = teammate_weapons
                            .iter()
                            .filter(|&&tw| weapon_class(tw) == s.class)
                            .count();
                        if dup == 0 {
                            sc += 2.2;
                        } else {
                            sc -= (dup as f32) * 1.1;
                        }
                    }
                    sc
                };
                score_tdm(a).total_cmp(&score_tdm(b))
            })
            .unwrap_or(fallback)
    }

    fn choose_respawn_throwable(
        &self,
        board: &Board,
        _mode: MatchMode,
        _fallback: GrenadeKind,
    ) -> GrenadeKind {
        let density = board.density();
        if self.id % 4 == 2 && density >= 28 {
            GrenadeKind::Incendiary
        } else if self.id % 4 == 3 && density <= 16 {
            GrenadeKind::Smoke
        } else {
            GrenadeKind::Frag
        }
    }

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
        // In Duo/Squad: coordinate tightly with teammates for instant 2v1 / 4v2 crossfire!
        if !ally_choices.is_empty() {
            let first = ally_choices[0].min(spawn_points.len() - 1);
            let same_count = ally_choices.iter().filter(|&&c| c == first).count();
            if same_count < 2 {
                // Buddy up on exact same spawn point (pairs stay together!)
                return first;
            }
            // For 3rd/4th squad member: pick closest neighboring spawn point to create pincer!
            let anchor = spawn_points[first];
            let mut best_idx = first;
            let mut best_d = i32::MAX;
            for (idx, &pt) in spawn_points.iter().enumerate() {
                let d2 = (pt - anchor).length_squared();
                if d2 > 0 && d2 < best_d && d2 <= 100 {
                    best_d = d2;
                    best_idx = idx;
                }
            }
            return best_idx;
        }

        // Solo or first squad member: score cover quality, escape exits, sightlines, and ring depth
        let side = board.side() as f32;
        let mid = side * 0.5;
        let max_r = (mid * std::f32::consts::SQRT_2).max(1.0);
        let spec = weapon_spec(weapon);
        let ev = WeaponEval::from_spec(spec);

        let mut best_idx = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, &tile) in spawn_points.iter().enumerate() {
            let mut high_cov = 0i32;
            let mut low_cov = 0i32;
            let mut exits = 0i32;
            for &d in &DIRS4 {
                let n = tile + d;
                if board.in_bounds(n) && !board.wall(n) {
                    exits += 1;
                }
            }
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    match board.cell_kind(tile + ivec2(dx, dy)) {
                        CellKind::StoneHigh | CellKind::WoodHigh => high_cov += 1,
                        CellKind::StoneLow | CellKind::WoodLow => low_cov += 1,
                        _ => {}
                    }
                }
            }
            let dist_frac = (vec2(tile.x as f32 + 0.5 - mid, tile.y as f32 + 0.5 - mid).length()
                / max_r)
                .clamp(0.0, 1.0);
            let ring_pref = if ev.is_sniper_like {
                dist_frac * 3.0
            } else if ev.is_shotgun_like {
                (1.0 - (dist_frac - 0.35).abs() * 2.2) * 2.5
            } else {
                (1.0 - (dist_frac - 0.45).abs() * 2.0) * 2.2
            };

            let p = center(tile);
            let avg_sight = (ray_distance(board, p, Vec2::X, false)
                + ray_distance(board, p, Vec2::NEG_X, false)
                + ray_distance(board, p, Vec2::Y, false)
                + ray_distance(board, p, Vec2::NEG_Y, false))
                * 0.25;
            let sight_pref = if ev.is_sniper_like {
                (avg_sight / 260.0).min(2.2) * 2.4
            } else if ev.is_shotgun_like {
                (1.0 - (avg_sight / 260.0).min(1.0)) * 1.6
            } else {
                (avg_sight / 220.0).clamp(0.4, 1.4) * 1.1
            };

            let cover_score = (high_cov.min(3) as f32) * 0.9
                + (low_cov.min(2) as f32) * 0.7
                + if exits >= 3 { 1.8 } else if exits == 2 { 0.8 } else { -2.5 };
            let total = cover_score + ring_pref + sight_pref;
            if total > best_score {
                best_score = total;
                best_idx = idx;
            }
        }
        best_idx
    }

    fn choose_shop_purchases(&mut self, board: &Board, shop: ShopSnapshot) -> Option<Vec<ShopItem>> {
        let mut gold = shop.gold;
        let mut buys = Vec::new();
        let mut cur_weapon = shop.owned_weapon;
        let density = board.density() as f32 / 100.0;

        if weapon_spec(cur_weapon).is_sidearm || weapon_spec(cur_weapon).is_melee {
            let mut cands: Vec<(f32, u32, WeaponKind)> = available_weapon_specs()
                .into_iter()
                .filter(|s| !s.is_melee && !s.is_sidearm)
                .filter_map(|s| {
                    let p = shop_price(ShopItem::Weapon(s.kind));
                    (p > 0 && p <= gold).then(|| (rate_weapon(s, density, None, self.mode), p, s.kind))
                })
                .collect();
            cands.sort_by(|a, b| b.0.total_cmp(&a.0));
            if let Some(&(_, price, kind)) = cands.first() {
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
            && shop.pending_ammo_packs == 0
            && ammo_p <= gold
        {
            buys.push(ShopItem::Ammo);
        }
        Some(buys)
    }

    fn on_sound(&mut self, _level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        let max_d = event.loudness.max(0.0) * skill_profile(self.level).hearing_mult;
        if max_d <= 0.0 || self_pos.distance(event.pos) >= max_d {
            return;
        }
        if event.kind == SoundKind::Crate {
            self.last_crate_heard = Some((event.pos, time));
            return;
        }
        if matches!(
            event.kind,
            SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Explosion
        ) {
            self.last_combat_sound = Some((event.pos, time));
        }
        let Some(src) = event.source else {
            return;
        };
        if src >= MAX_SLOTS || src == self.id {
            return;
        }
        let tr = &mut self.tracks[src];
        if event.kind == SoundKind::Reload {
            tr.reloading_until = time + 1.5;
        }
        if !tr.visible_now {
            tr.active = true;
            tr.pos = event.pos;
            tr.last_heard = time;
        }
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        if let Some(d) = from_dir.try_normalize() {
            self.hit_alert_dir = Some(d);
            self.hit_alert_time = time;
        }
    }

    fn on_kill_event(&mut self, self_id: usize, killer: usize, victim: usize, killer_weapon: WeaponKind) {
        if victim < MAX_SLOTS {
            self.tracks[victim].active = false;
            self.tracks[victim].visible_now = false;
            if let Some((fid, _, _)) = self.focus_target
                && fid == victim
            {
                self.focus_target = None;
            }
        }
        if killer == self_id && victim != self_id {
            let idx = killer_weapon as usize;
            if idx < 64 {
                self.weapon_kills[idx] = self.weapon_kills[idx].saturating_add(1);
            }
            if victim < MAX_SLOTS {
                self.profiles[victim].my_kills_on = self.profiles[victim].my_kills_on.saturating_add(1);
            }
        } else if victim == self_id {
            let widx = self.last_weapon as usize;
            if widx < 64 {
                self.weapon_deaths[widx] = self.weapon_deaths[widx].saturating_add(1);
            }
            if killer < MAX_SLOTS && killer != self_id {
                self.profiles[killer].kills_on_me = self.profiles[killer].kills_on_me.saturating_add(1);
            }
        }
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        self.ingest_team_msg(msg);
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.prev_pos = spawn;
        self.my_vel = Vec2::ZERO;
        self.tracks = [EnemyTrack::default(); MAX_SLOTS];
        self.hit_alert_dir = None;
        self.hit_alert_time = -100.0;
        self.last_crate_heard = None;
        self.last_combat_sound = None;
        self.cached_goal = ivec2(-1, -1);
        self.explore_goal = None;
        self.retreat_until = -10.0;
        self.retreat_cooldown_until = -10.0;
        self.retreat_tile = None;
        self.swap_cooldown = 0.0;
        self.focus_target = None;
        self.active_order = None;
        self.ally_loot_drop = None;
        self.pending_reply = None;
        self.stuck_ticks = 0;
        self.last_progress_pos = spawn;
        self.explored_at.fill(-100.0);
        let t = cell(spawn);
        if t.x >= 0 && t.y >= 0 && (t.x as usize) < SIDE && (t.y as usize) < SIDE {
            self.explored_at[index(t)] = 0.0;
        }
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        self.tick = self.tick.wrapping_add(1);
        let dt = obs.dt.max(1e-4);
        self.my_vel = (obs.pos - self.prev_pos) / dt;
        self.prev_pos = obs.pos;
        self.swap_cooldown = (self.swap_cooldown - dt).max(0.0);
        self.low_cover_jump_cd = (self.low_cover_jump_cd - dt).max(0.0);

        if obs.pos.distance_squared(self.last_progress_pos) > 16.0 {
            self.last_progress_pos = obs.pos;
            self.stuck_ticks = 0;
        } else {
            self.stuck_ticks = self.stuck_ticks.saturating_add(1);
        }

        // Update strafe timer with irregular cadence to defeat enemy lead prediction
        self.strafe_timer -= dt;
        if self.strafe_timer <= 0.0 {
            self.strafe_dir = -self.strafe_dir;
            self.strafe_timer = 0.28 + self.next_rand_f32() * 0.34;
        }

        for &msg in obs.team_messages {
            self.ingest_team_msg(msg);
        }
        self.stamp_explored(obs);
        self.update_perception(obs);

        let mut input = BotInput::default();
        let density = obs.board.density() as f32 / 100.0;
        self.last_weapon = obs.weapon_kind;
        let cur_spec = weapon_spec(obs.weapon_kind);
        let cur_ev = WeaponEval::from_spec(cur_spec);
        // True airborne half-angle spread in degrees = Offset * AirSpread (from gun_settings.rs)
        let air_half_deg = obs
            .settings
            .map_or(0.0, |s| s[Field::Offset] * s[Field::AirSpread]);
        let hip_walk_half_deg = obs
            .settings
            .map_or(0.0, |s| s[Field::Offset] * s[Field::WalkMin]);
        let must_ads_gun = hip_walk_half_deg > 10.0 || cur_ev.is_sniper_like;
        let accurate_in_air = air_half_deg < 4.5 || cur_ev.is_shotgun_like;
        let allow_defensive_jump = !must_ads_gun || obs.cycling || obs.reloading;

        // Remember nearest visible crate so we can still navigate to it if we briefly look away in Loot mode
        if let Some(nc) = obs.visible_crates.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }) {
            self.last_crate_heard = Some((nc.pos, obs.time));
        }

        // 1. Loot evaluation & instant nearby interaction
        let (interact_now, replace_slot, loot_goal) = self.evaluate_loot(obs, density, cur_spec);
        if interact_now {
            input.interact = true;
            input.pickup_replace_slot = replace_slot;
        }

        // 2. Select primary target
        let target = self.select_target(obs, cur_spec);
        let target_dist = target.map(|e| obs.pos.distance(e.pos));

        // 3. Weapon slot switching (dry mag emergency swap OR range-optimal swap)
        if let Some(slot_idx) = self.pick_switch_slot(obs, density, cur_spec, target_dist) {
            input.switch_slot = Some(slot_idx);
            self.swap_cooldown = 0.55;
        }

        // 4. Precision grenades (friendly-safe airburst Frag / Incendiary / defensive Smoke)
        if let Some(throw_req) = self.try_throw_grenade(obs, target) {
            input.throw_grenade = Some(throw_req);
        }

        // 5. Team radio callouts & encrypted Neon telemetry
        if let Some(pkt) = self.build_team_radio(obs, target) {
            input.team_message = Some(pkt);
        }

        // 6. Survival Priority 1 & 2: Hazard Evasion + Incoming Shot Dodge
        let enemy_lethal_burst = target.is_some_and(|e| {
            let es = weapon_spec(e.weapon);
            es.damage_per_shot >= 14.0 || es.pellets > 1
        });
        let hazard_evade = self.evade_hazards(obs);
        let shot_dodge = self.evade_incoming_shots(obs, allow_defensive_jump, enemy_lethal_burst);

        // 7. Smart Disengage with Cooldown (prevents retreat oscillation & preserves kill-confirm tempo!)
        let retreat_hp = match self.mode {
            ModeKind::Elim => {
                if obs.standing.alive_fighters > 2 { 6.8 } else { 4.8 }
            }
            ModeKind::Loot => {
                if cur_spec.is_melee { 12.1 } else { 3.5 }
            }
            ModeKind::Loadout => 3.3,
        };
        let burst_finish_hp = if cur_ev.is_auto {
            (cur_spec.damage_per_shot * 2.4).max(5.0)
        } else {
            cur_spec.damage_per_shot * 1.15
        };
        let can_finish_target = target.is_some_and(|e| {
            !e.invuln
                && (e.hp <= burst_finish_hp
                    || (obs.hp >= e.hp - 0.8 && obs.visible_enemies.len() == 1))
        });
        let outnumbered_low = obs.visible_enemies.len() >= 2 && obs.hp < 6.4;
        let losing_trade = target.is_some_and(|e| !e.invuln && obs.hp <= retreat_hp && e.hp > obs.hp + 1.8 && !e.reloading);
        let want_retreat = if cur_spec.is_melee && self.mode == ModeKind::Loot {
            // In Loot mode with Dagger, NEVER freeze in retreat — sprint to loot_goal or evade armed enemies!
            loot_goal.is_none() && target.is_some_and(|e| !weapon_spec(e.weapon).is_melee && obs.pos.distance(e.pos) > 34.0)
        } else if obs.time >= self.retreat_cooldown_until
            && obs.invuln_timer <= 0.0
            && !can_finish_target
            && (outnumbered_low
                || losing_trade
                || (self.mode == ModeKind::Elim && target.is_none() && obs.hp <= retreat_hp && obs.time - obs.last_hurt < 2.2))
        {
            true
        } else {
            false
        };
        if want_retreat && obs.time >= self.retreat_until {
            self.retreat_until = obs.time + if self.mode == ModeKind::Elim { 5.2 } else { 1.4 };
            self.retreat_cooldown_until = obs.time + if self.mode == ModeKind::Elim { 7.5 } else { 12.0 };
        }
        if obs.hp >= HP - 0.5
            || (self.mode == ModeKind::Elim && obs.hp >= 10.6)
            || (self.mode != ModeKind::Elim && obs.hp >= 7.5)
        {
            self.retreat_until = -10.0;
            self.retreat_tile = None;
        }
        let urgent_unarmed_loot = cur_spec.is_melee && loot_goal.is_some();
        let retreating = !urgent_unarmed_loot && obs.time < self.retreat_until && !can_finish_target;

        // 8. Combat Engagement Branch
        if let Some(e) = target
            && !(cur_spec.is_melee && loot_goal.is_some() && !weapon_spec(e.weapon).is_melee)
        {
            let to_e = e.pos - obs.pos;
            let dist = to_e.length().max(0.01);
            let dir_e = to_e / dist;
            let side = vec2(-dir_e.y, dir_e.x);

            let clear_ground_los = has_los(obs.board, obs.pos, e.pos, false);
            let jumping_clear = obs.lift > (LOW_COVER_H - GRIP_H) + 0.2;
            let low_cov = !clear_ground_los && low_cover_between(obs.board, obs.pos, e.pos);
            let wood_cov = !clear_ground_los && !low_cov && destructible_between(obs.board, obs.pos, e.pos);
            let ally_blocked = ally_blocks_line(obs.pos, e.pos, obs.teammates);

            // Instant exact ballistic aim!
            let aim_pt = self.compute_aim_point(obs, e, cur_spec, jumping_clear);
            let aim_dir = (aim_pt - obs.pos).normalize_or_zero();
            input.aim = if aim_dir != Vec2::ZERO { aim_dir } else { dir_e };

            // Movement decision during combat
            let need_cover_reload = obs.reloading
                || obs.ammo.is_some_and(|(r, _)| r == 0)
                || (obs.cycling && (cur_ev.is_sniper_like || (cur_ev.is_shotgun_like && dist > 65.0)));

            // Detect slow high-damage bolt (Crossbow)
            let is_slow_bolt = !cur_ev.is_melee
                && !cur_ev.is_shotgun_like
                && cur_spec.damage_per_shot >= 14.0
                && cur_spec.projectile_speed < 600.0;

            if let Some((hdir, hjump)) = hazard_evade {
                input.movement = hdir;
                input.run = true;
                input.jump = hjump;
            } else if let Some((ddir, djump)) = shot_dodge {
                // Only sprint-dodge if enemy has a lethal burst weapon or we are reloading/low HP;
                // against normal Carbine/SMG bullets while ADS-ready, step laterally without breaking ADS!
                let hard_dodge = djump || enemy_lethal_burst || obs.reloading || obs.cycling || obs.hp < 5.5;
                input.movement = ddir;
                input.run = hard_dodge && !must_ads_gun;
                input.jump = djump;
            } else if retreating || need_cover_reload || (e.invuln && dist < 130.0) {
                // Duck behind nearest cover while reloading, cycling bolt, waiting out enemy spawn shield, or healing
                let cov_tile = self
                    .retreat_tile
                    .filter(|&t| !has_los(obs.board, e.pos, center(t), false) && obs.pos.distance(center(t)) < 160.0)
                    .or_else(|| self.find_local_cover_tile(obs, e.pos, 4));
                self.retreat_tile = cov_tile;
                if let Some(ct) = cov_tile {
                    let cp = center(ct);
                    if obs.pos.distance(cp) > 5.0 {
                        let (m, _) = self.step_toward(obs, cp);
                        input.movement = m;
                        input.run = true;
                    }
                } else {
                    input.movement = (-dir_e + side * self.strafe_dir * 0.5).normalize_or_zero();
                    input.run = true;
                }
            } else if ally_blocked {
                // Actively sidestep away from blocking teammate to open clean crossfire lane!
                let block_side = ally_block_side(obs.pos, e.pos, obs.teammates);
                let sidestep = side * (-block_side);
                if obs.board.move_body(obs.pos, sidestep * 16.0).distance_squared(obs.pos) > 36.0 {
                    input.movement = sidestep;
                } else {
                    input.movement = -sidestep;
                }
                input.run = dist > 95.0 && !must_ads_gun;
            } else if !clear_ground_los && !low_cov && !wood_cov {
                let approach_pt = self.pincer_approach_point(obs, e.pos);
                let (step, straight) = self.step_toward(obs, approach_pt);
                input.movement = step;
                input.run = straight || dist > 85.0;
            } else if low_cov && !must_ads_gun && dist <= obs.range {
                // Jump-peek over low cover with ALL non-Sniper weapons: shoot over cover in air, shielded on ground!
                if obs.lift <= 0.0 && obs.jump_cooldown <= 0.0 && self.low_cover_jump_cd <= 0.0 {
                    input.jump = true;
                    self.low_cover_jump_cd = 0.28;
                }
                input.movement = side * self.strafe_dir * 0.75;
            } else {
                // Range-controlled unpredictable strafe + crossfire angle vs teammates!
                let (min_r, max_r) = self.desired_spacing(obs, cur_spec, e);
                // If strafing would hit a wall, flip strafe_dir immediately
                let strafe_probe = obs.board.move_body(obs.pos, side * self.strafe_dir * 14.0);
                if strafe_probe.distance_squared(obs.pos) < 36.0 {
                    self.strafe_dir = -self.strafe_dir;
                }

                // Crossfire bias: in Duo/Squad, spread laterally away from teammates fighting the same target
                let mut crossfire_sign = self.strafe_dir;
                if let Some(mate) = obs.teammates.iter().min_by(|a, b| {
                    a.pos.distance_squared(obs.pos).total_cmp(&b.pos.distance_squared(obs.pos))
                }) {
                    if obs.pos.distance(mate.pos) < 76.0 {
                        let mate_side = (mate.pos - obs.pos).dot(side);
                        crossfire_sign = if mate_side >= 0.0 { -1.0 } else { 1.0 };
                    }
                }

                if dist > max_r {
                    let (step, straight) = self.step_toward(obs, e.pos);
                    input.movement = (step + side * crossfire_sign * 0.22).normalize_or_zero();
                    // Shotgun / SMG sprint aggressively to enter lethal zone!
                    input.run = !must_ads_gun && (cur_ev.is_shotgun_like || (straight && dist > max_r + 22.0));
                } else if dist < min_r {
                    let back = (-dir_e + side * crossfire_sign * 0.65).normalize_or_zero();
                    if must_ads_gun && !obs.cycling && !obs.reloading && clear_ground_los && dist > 52.0 {
                        // CRITICAL for Sniper: NEVER sprint-cancel ADS while ready to fire! Walk/strafe in ADS!
                        input.movement = side * crossfire_sign * 0.8;
                        input.run = false;
                    } else if obs.board.move_body(obs.pos, back * 14.0).distance_squared(obs.pos) > 36.0 {
                        input.movement = back;
                        input.run = !must_ads_gun && dist < min_r - 22.0 && !cur_ev.is_shotgun_like;
                    } else {
                        input.movement = side * crossfire_sign;
                    }
                } else {
                    input.movement = side * crossfire_sign;
                }

                // Offensive jump-shooting for weapons accurate in mid-air (Shotgun & Crossbow!)
                // Elevated shots (lift > 0.7) shoot over low cover, cannot be jump-dodged, AND dodge enemy ground bullets!
                if accurate_in_air
                    && !must_ads_gun
                    && obs.lift <= 0.0
                    && obs.jump_cooldown <= 0.0
                    && !e.invuln
                    && !obs.reloading
                    && obs.next_trigger <= 0.14
                    && ((cur_ev.is_shotgun_like && dist < 115.0)
                        || (is_slow_bolt && dist < 270.0))
                {
                    input.jump = true;
                }
            }

            // ADS & precision counter-strafe discipline:
            let ads_min_dist = if must_ads_gun {
                0.0
            } else if cur_ev.is_shotgun_like {
                92.0
            } else if cur_ev.is_auto && cur_spec.aim_spread_deg <= 1.6 {
                // Carbine-class precision rifle
                58.0
            } else {
                68.0
            };
            let want_ads = !cur_ev.is_melee
                && !input.run
                && !input.jump
                && obs.lift <= 0.0
                && dist >= ads_min_dist
                && dist <= obs.range;
            input.ads = want_ads;

            // Firing gate:
            let is_precision_rifle = cur_ev.is_auto && cur_spec.aim_spread_deg <= 1.6 && cur_spec.range >= 380.0;
            let ads_ok = if jumping_clear {
                !must_ads_gun && (accurate_in_air || low_cov || dist < 82.0)
            } else if must_ads_gun {
                obs.aim_ready || dist < 36.0
            } else if is_precision_rifle && dist > 110.0 {
                obs.aim_ready || e.hp <= cur_spec.damage_per_shot * 1.1
            } else {
                true
            };
            let eff_range = if cur_ev.is_shotgun_like {
                let shells = obs.ammo.map_or(6, |(r, _)| r);
                if e.hp <= 3.5 || low_cov || shells >= 4 {
                    165.0
                } else {
                    95.0
                }
            } else {
                obs.range
            };
            let los_ok = clear_ground_los
                || (low_cov && jumping_clear)
                || (wood_cov && (cur_ev.is_auto || cur_ev.is_shotgun_like) && dist < 175.0);
            let air_immune = !jumping_clear && e.lift > 9.0 && !cur_ev.is_melee;

            // For Crossbow (slow bolt that enemies jump-dodge on ground), prefer firing once airborne if we just triggered jump!
            let waiting_jump_elev = input.jump && accurate_in_air && !cur_ev.is_shotgun_like && !jumping_clear;

            // Firing control:
            // Keep 100% max ROF via `held = true` + `pressed = true`, and ONLY counter-strafe (`movement = ZERO`)
            // on the exact shot tick for Sniper & long-range Carbine — NEVER freeze SMG/Shotgun/Crossbow!
            let can_shoot_now = !e.invuln
                && !ally_blocked
                && !air_immune
                && !waiting_jump_elev
                && ads_ok
                && los_ok
                && dist <= eff_range
                && !obs.reloading;
            let sniper_fire_tick = must_ads_gun && obs.aim_ready && obs.next_trigger <= 0.04;
            let rifle_fire_tick = is_precision_rifle && dist > 100.0 && obs.aim_ready && obs.next_trigger <= dt * 1.15 && obs.next_trigger > 0.0;

            if can_shoot_now
                && (sniper_fire_tick || rifle_fire_tick)
                && obs.lift <= 0.0
                && hazard_evade.is_none()
                && !retreating
            {
                input.movement = Vec2::ZERO;
                input.run = false;
            }

            if can_shoot_now {
                input.held = true;
                input.pressed = true;
            }

            // Reload ONLY when empty or genuinely low while behind cover (never suicide-reload mid-fight!)
            if let Some((ammo, cap)) = obs.ammo {
                let low_thresh = if cur_ev.is_auto { (cap / 4).min(6) } else { 1 };
                if ammo == 0 || (!clear_ground_los && ammo <= low_thresh && !obs.reloading) {
                    input.reload = true;
                }
            }
            return input;
        }

        // 9. Out-of-Sight Tactical Macro: Hazards -> Ally Drop -> Loot -> Gear Share -> Squad Order -> Hunt/Investigate -> Explore
        if let Some((hdir, hjump)) = hazard_evade {
            input.movement = hdir;
            input.run = true;
            input.jump = hjump;
            input.aim = self.corridor_slice_dir(obs, hdir, false);
            return input;
        }
        if let Some((ddir, djump)) = shot_dodge {
            input.movement = ddir;
            input.run = true;
            input.jump = djump;
            if let Some(hdir) = self.hit_alert_dir {
                input.aim = hdir;
            } else {
                input.aim = self.corridor_slice_dir(obs, ddir, false);
            }
            return input;
        }

        // If retreating while unseen (healing up in Elim/DM), hold cover and scan threat direction!
        // Also in multi-player Elim, if we are below 8.5 HP and regenerating, wait briefly behind cover to top up!
        let elim_regen_hold = self.mode == ModeKind::Elim
            && obs.standing.alive_fighters > 2
            && obs.hp < 8.5
            && obs.time - obs.last_hurt >= 2.0
            && obs.time - obs.last_damage < 12.0;
        if retreating || elim_regen_hold {
            if let Some(ct) = self.retreat_tile {
                let cp = center(ct);
                if obs.pos.distance(cp) > 8.0 {
                    let (m, _) = self.step_toward(obs, cp);
                    input.movement = m;
                    input.run = true;
                }
            }
            let threat_look = self
                .hit_alert_dir
                .filter(|_| obs.time - self.hit_alert_time < 3.0)
                .unwrap_or_else(|| self.corridor_slice_dir(obs, obs.facing, true));
            input.aim = threat_look;
            if let Some((ammo, cap)) = obs.ammo
                && ammo < cap
            {
                input.reload = true;
            }
            return input;
        }

        // Share spare gear with needy teammate when safe
        if input.drop_item.is_none()
            && self.ally_loot_drop.is_none()
            && let Some((mdir, dact, pkt)) = self.try_share_gear(obs, density)
        {
            if let Some(a) = dact {
                input.drop_item = Some(a);
            } else if mdir != Vec2::ZERO {
                input.movement = mdir;
                input.run = true;
            }
            if let Some(p) = pkt {
                input.team_message = Some(p);
            }
            input.aim = self.corridor_slice_dir(obs, if mdir != Vec2::ZERO { mdir } else { obs.facing }, true);
            return input;
        }

        // Pick macro navigation goal
        let mut goal_world: Option<(Vec2, bool)> = None; // (pos, urgent_run)

        // Priority A: Urgent unarmed loot (Loot mode Dagger)
        if (cur_spec.is_melee || cur_spec.is_sidearm)
            && let Some(lg) = loot_goal
        {
            goal_world = Some((lg, true));
        }

        // Priority B: Teammate LootDrop ping
        if goal_world.is_none()
            && let Some((dpos, dt_at)) = self.ally_loot_drop
        {
            if obs.time - dt_at > 6.5 {
                self.ally_loot_drop = None;
            } else if obs.pos.distance(dpos) <= INTERACT_RADIUS {
                input.interact = true;
                self.ally_loot_drop = None;
            } else {
                goal_world = Some((dpos, true));
            }
        }

        // Priority C: Opportunistic nearby upgrade drop / crate
        if goal_world.is_none()
            && let Some(lg) = loot_goal
        {
            goal_world = Some((lg, obs.pos.distance(lg) > 40.0));
        }

        // Priority D: Fresh squad order / teammate focus target
        if goal_world.is_none()
            && let Some(ord) = self.active_order
        {
            if obs.time - ord.time > 4.2 {
                self.active_order = None;
            } else if obs.pos.distance(ord.pos) > 26.0 {
                goal_world = Some((ord.pos, true));
            } else if ord.signal == TeamSignal::AssignLoot {
                input.interact = true;
                self.active_order = None;
            }
        }
        if goal_world.is_none()
            && let Some((_, fpos, ft)) = self.focus_target
            && obs.time - ft <= 2.6
            && fpos != Vec2::ZERO
        {
            let pincer_pt = self.pincer_approach_point(obs, fpos);
            goal_world = Some((pincer_pt, true));
        }

        // Priority E: Active tracked enemy memory (prioritize reload-punish & anti-heal hunt!)
        let best_track = self
            .tracks
            .iter()
            .filter(|tr| tr.active)
            .min_by(|a, b| {
                let rec_a = (obs.time - a.last_seen.max(a.last_heard)).max(0.0);
                let rec_b = (obs.time - b.last_seen.max(b.last_heard)).max(0.0);
                let punish_a = if a.reloading_until > obs.time { -90.0 } else if a.hp <= 6.5 { -55.0 } else { 0.0 };
                let punish_b = if b.reloading_until > obs.time { -90.0 } else if b.hp <= 6.5 { -55.0 } else { 0.0 };
                let sa = obs.pos.distance(a.pos) + rec_a * 45.0 + punish_a;
                let sb = obs.pos.distance(b.pos) + rec_b * 45.0 + punish_b;
                sa.total_cmp(&sb)
            })
            .copied();

        if goal_world.is_none()
            && let Some(tr) = best_track
        {
            let d = obs.pos.distance(tr.pos);
            let reload_punish = tr.reloading_until > obs.time;
            let anti_heal = tr.hp <= 6.5 && obs.time - tr.last_seen < 5.0;
            let stealth = self.mode == ModeKind::Elim && !reload_punish && !anti_heal && d < 115.0 && obs.time - tr.last_seen > 1.8;
            let approach_pt = self.pincer_approach_point(obs, tr.pos);
            goal_world = Some((approach_pt, reload_punish || anti_heal || !stealth));
        }

        // Priority F: Fresh gunshot / explosion third-party in DM/TDM
        if goal_world.is_none()
            && self.mode != ModeKind::Elim
            && obs.hp >= 7.0
            && let Some((spos, st)) = self.last_combat_sound
            && obs.time - st <= 3.0
            && obs.pos.distance(spos) > 48.0
        {
            goal_world = Some((spos, true));
        }

        // Priority G: Control Point zone if active
        if goal_world.is_none()
            && obs.team_state.play_mode == PlayMode::ControlPoint
            && !obs.zones.is_empty()
        {
            if let Some(z) = obs.zones.iter().min_by(|a, b| {
                (a.owner == Some(obs.team_state.my_team))
                    .cmp(&(b.owner == Some(obs.team_state.my_team)))
                    .then_with(|| obs.pos.distance(a.pos).total_cmp(&obs.pos.distance(b.pos)))
            }) {
                if obs.pos.distance(z.pos) > z.radius * 0.5 {
                    goal_world = Some((z.pos, true));
                }
            }
        }

        // Priority H: Squad cohesion (stay within mutual trade range of teammates in Duo/Squad!)
        if goal_world.is_none()
            && obs.team_state.team_size >= 2
            && !obs.teammates.is_empty()
        {
            let anchor = obs.teammates.iter().min_by_key(|t| t.id);
            let max_sep = if obs.team_state.team_size <= 2 { 135.0 } else { 165.0 };
            if let Some(mate) = anchor
                && obs.pos.distance(mate.pos) > max_sep
            {
                goal_world = Some((mate.pos, obs.pos.distance(mate.pos) > max_sep + 25.0));
            }
        }

        // Priority I: Fast frontier exploration
        let (dest, want_run) = goal_world.unwrap_or_else(|| {
            let g = self.pick_explore_goal(obs);
            let run = self.mode != ModeKind::Elim || obs.pos.distance(g) > 90.0;
            (g, run)
        });

        let (mut move_dir, straight) = self.step_toward(obs, dest);

        // Anti-cluster teammate repulsion (never stack on top of ally!)
        if obs.team_state.team_size >= 2
            && let Some(too_close) = obs
                .teammates
                .iter()
                .find(|t| obs.pos.distance(t.pos) < 42.0)
        {
            let away = (obs.pos - too_close.pos).normalize_or_zero();
            if away != Vec2::ZERO {
                move_dir = (move_dir + away * 0.7).normalize_or_zero();
            }
        }

        // Avoid blindly walking into active smoke clouds (prevents 0.5s smoke_blind!) unless unarmed looting
        if !cur_spec.is_melee
            && !obs.active_smokes.is_empty()
            && move_dir != Vec2::ZERO
        {
            let probe = obs.pos + move_dir * 18.0;
            if let Some(sm) = obs
                .active_smokes
                .iter()
                .find(|s| probe.distance(s.center) < s.radius + 6.0 && obs.pos.distance(s.center) >= s.radius - 4.0)
            {
                let away = (obs.pos - sm.center).normalize_or_zero();
                let tang = vec2(-away.y, away.x);
                let side_sign = if tang.dot(move_dir) >= 0.0 { 1.0 } else { -1.0 };
                let skirt = (tang * side_sign + away * 0.35).normalize_or_zero();
                if obs.board.move_body(obs.pos, skirt * 14.0).distance_squared(obs.pos) > 25.0 {
                    move_dir = skirt;
                }
            }
        }

        input.movement = move_dir;
        input.run = want_run && (straight || obs.pos.distance(dest) > 55.0);

        // Aim: snap to hit alert or tracked enemy with corridor-slicing forward vision!
        if obs.time - self.hit_alert_time <= 1.2
            && let Some(hdir) = self.hit_alert_dir
        {
            input.aim = hdir;
            input.run = true;
        } else if let Some(tr) = best_track
            && (has_los(obs.board, obs.pos, tr.pos, false)
                || (obs.time - tr.last_seen < 1.8 && obs.pos.distance(tr.pos) < 190.0))
        {
            input.aim = (tr.pos - obs.pos).normalize_or_zero();
            if must_ads_gun && has_los(obs.board, obs.pos, tr.pos, false) {
                input.ads = true;
                input.run = false;
            }
        } else {
            let slice_base = if move_dir != Vec2::ZERO { move_dir } else { obs.facing };
            input.aim = self.corridor_slice_dir(obs, slice_base, true);
            // Sniper active long-lane ADS scout when exploring
            if must_ads_gun && obs.aim_look > 20.0 && self.tick % 120 < 40 {
                let clear_d = ray_distance(obs.board, obs.pos, input.aim, false);
                if clear_d > 150.0 {
                    input.ads = true;
                    input.run = false;
                    input.movement = Vec2::ZERO;
                }
            }
        }

        // Smart out-of-combat reload: NEVER start a 1.25s reload with 20 bullets left when a foe is right around the corner!
        if let Some((ammo, cap)) = obs.ammo
            && ammo < cap
            && !obs.reloading
        {
            let enemy_close = best_track.is_some_and(|tr| {
                obs.time - tr.last_seen.max(tr.last_heard) < 3.5 && obs.pos.distance(tr.pos) < 230.0
            });
            let thresh = if enemy_close {
                if cur_ev.is_auto {
                    (cap / 3).clamp(5, 8)
                } else if cur_ev.is_shotgun_like {
                    2
                } else {
                    1
                }
            } else {
                cap
            };
            if ammo == 0 || ammo < thresh {
                input.reload = true;
            }
        }

        input
    }
}

fn nearest_walkable_tile(board: &Board, target: IVec2) -> Option<IVec2> {
    if board.in_bounds(target) && !board.wall(target) {
        return Some(target);
    }
    let side = board.side() as i32;
    let mut best: Option<(i32, IVec2)> = None;
    for dy in -4..=4 {
        for dx in -4..=4 {
            let t = target + ivec2(dx, dy);
            if t.x >= 0 && t.y >= 0 && t.x < side && t.y < side && !board.wall(t) {
                let d2 = dx * dx + dy * dy;
                if best.is_none_or(|(bd, _)| d2 < bd) {
                    best = Some((d2, t));
                }
            }
        }
    }
    best.map(|(_, t)| t)
}

fn clamp_throw_point(from: Vec2, target: Vec2, min_dist: f32) -> Vec2 {
    let delta = target - from;
    let d = delta.length();
    if d < 0.01 {
        from + Vec2::X * min_dist
    } else if d < min_dist {
        from + delta / d * min_dist
    } else if d > MAX_THROW_RANGE {
        from + delta / d * MAX_THROW_RANGE
    } else {
        target
    }
}

fn low_cover_between(board: &Board, from: Vec2, to: Vec2) -> bool {
    let dist = from.distance(to);
    let dir = (to - from).normalize_or_zero();
    if dist < 8.0 || dir == Vec2::ZERO {
        return false;
    }
    let (_, hit) = board.clearance_with_hit(from, dir, dist, GRIP_H);
    if let Some(tile) = hit
        && matches!(board.cell_kind(tile), CellKind::StoneLow | CellKind::WoodLow)
    {
        let (open_hi, _) = board.clearance_with_hit(from, dir, dist, LOW_COVER_H + 2.0);
        return open_hi + 1.0 >= dist;
    }
    false
}

fn destructible_between(board: &Board, from: Vec2, to: Vec2) -> bool {
    let dist = from.distance(to);
    let dir = (to - from).normalize_or_zero();
    if dist < 8.0 || dir == Vec2::ZERO {
        return false;
    }
    let (_, hit) = board.clearance_with_hit(from, dir, dist, GRIP_H);
    hit.is_some_and(|t| board.cell_kind(t).destructible())
}

/// Returns true if any teammate stands close enough to segment `[from, to]` to block bullets.
fn ally_blocks_line(from: Vec2, to: Vec2, teammates: &[VisibleTeammate]) -> bool {
    if teammates.is_empty() {
        return false;
    }
    let delta = to - from;
    let dist = delta.length();
    if dist < 4.0 {
        return false;
    }
    let dir = delta / dist;
    let safe_r = RADIUS + 2.5;
    for t in teammates {
        let rel = t.pos - from;
        let proj = rel.dot(dir);
        if proj > 2.0 && proj < dist - 4.0 && rel.perp_dot(dir).abs() < safe_r {
            return true;
        }
    }
    false
}

/// Returns +1.0 or -1.0 indicating which lateral side of `[from, to]` the blocking teammate is on.
fn ally_block_side(from: Vec2, to: Vec2, teammates: &[VisibleTeammate]) -> f32 {
    let dir = (to - from).normalize_or_zero();
    let side = vec2(-dir.y, dir.x);
    let dist = from.distance(to);
    for t in teammates {
        let rel = t.pos - from;
        let proj = rel.dot(dir);
        if proj > 2.0 && proj < dist - 4.0 && rel.perp_dot(dir).abs() < RADIUS + 2.5 {
            return if rel.dot(side) >= 0.0 { 1.0 } else { -1.0 };
        }
    }
    1.0
}

#[cfg(test)]
mod neon_bench {
    use super::*;
    use crate::bots::harness::{EvalConfig, evaluate_duel};
    use crate::editor::combat::{Battle, MatchRules};

    #[test]
    fn neon_sdk_contract_lockout_and_spawn_unit_test() {
        let (board, spawns) = Board::generate_level(1234, 8);
        let ctx = BotContext {
            id: 0,
            spawn: center(spawns[0]),
            level: Level::Hard,
            seed: 1234,
        };
        let mut bot_l = NeonBot::new(ctx, ModeKind::Loadout);
        let bot_e = NeonBot::new(ctx, ModeKind::Elim);
        let bot_lo = NeonBot::new(ctx, ModeKind::Loot);
        assert_eq!(bot_l.sdk_version(), BOT_SDK_VERSION);
        assert_eq!(bot_l.name(), "Antigravity-Gemini4Neon/loadout");
        assert_eq!(bot_e.name(), "Antigravity-Gemini4Neon/elim");
        assert_eq!(bot_lo.name(), "Antigravity-Gemini4Neon/loot");

        // Opening spawn choice must stay in-bounds and coordinate with allies
        let sp0 = bot_l.choose_opening_spawn_point(&board, &spawns, &[], WeaponKind::Carbine);
        assert!(sp0 < spawns.len());
        let sp_ally = bot_l.choose_opening_spawn_point(&board, &spawns, &[sp0], WeaponKind::Shotgun);
        assert_eq!(sp_ally, sp0, "duo partner should buddy-spawn with teammate");
        let sp_3rd = bot_l.choose_opening_spawn_point(&board, &spawns, &[sp0, sp0], WeaponKind::Rifle);
        assert!(sp_3rd < spawns.len());

        // TDM weapon lockout compliance: strictly picks from `unlocked` even when top choices are locked
        let all = skirmish_weapons();
        let stats = [MatchStats::default(); MAX_SLOTS];
        let p1 = bot_l.choose_tdm_respawn_weapon(Level::Hard, &board, &all, &[], WeaponKind::Carbine, &stats);
        assert!(all.contains(&p1));
        let unlocked_after_1: Vec<WeaponKind> = all.iter().copied().filter(|&w| w != p1).collect();
        let p2 = bot_l.choose_tdm_respawn_weapon(Level::Hard, &board, &unlocked_after_1, &[p1], WeaponKind::Carbine, &stats);
        assert!(unlocked_after_1.contains(&p2) && p2 != p1);
        let unlocked_after_2: Vec<WeaponKind> = unlocked_after_1.iter().copied().filter(|&w| w != p2).collect();
        let p3 = bot_l.choose_tdm_respawn_weapon(Level::Hard, &board, &unlocked_after_2, &[p1, p2], WeaponKind::Carbine, &stats);
        assert!(unlocked_after_2.contains(&p3) && p3 != p1 && p3 != p2);
    }

    #[test]
    #[ignore]
    fn neon_diag_weapons_and_tdm() {
        println!("=== Weapon Spec & Scores (density=0.22) ===");
        for s in available_weapon_specs() {
            let sc_l = rate_weapon(s, 0.22, None, ModeKind::Loadout);
            let sc_e = rate_weapon(s, 0.22, None, ModeKind::Elim);
            println!(
                "  {:?} class={:?} dmg={:.1}x{} int={:.2} cap={} rel={:.2} spd={:.0} rng={:.0} est_dps={:.1} => loadout={:.2} elim={:.2}",
                s.kind, s.class, s.damage_per_shot, s.pellets, s.fire_interval, s.capacity, s.reload_time,
                s.projectile_speed, s.range, s.estimated_dps, sc_l, sc_e
            );
        }

        // Test TDM 2v2 (Duo) and 4v4 (Squad) vs baseline with PlayMode::TeamDeathmatch + weapon lockout!
        let (tuning, profiles) = crate::bots::sdk::active_tuning_and_profiles();
        for &(label, team_size, preset, target_kills, seeds) in &[
            ("TDM-1v1-Solo", 1usize, TeamPreset::Solo, 12u16, 6usize),
            ("TDM-2v2-Duo", 2usize, TeamPreset::Duo, 16u16, 4usize),
            ("TDM-4v4-Squad", 4usize, TeamPreset::Squad, 24u16, 3usize),
        ] {
            let mut neon_wins = 0usize;
            let mut neon_kills = 0u32;
            let mut base_kills = 0u32;
            let mut max_us = 0u32;
            let mut sum_us = 0u64;
            let mut samples = 0u64;

            for s in 0..seeds {
                let seed = 500 + s as u64;
                let total = team_size * 2;
                let (board, spawns) = Board::generate_level(seed, total);
                let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
                for i in 0..total {
                    let is_neon = i < team_size;
                    slots[i] = Slot {
                        role: Role::Author(if is_neon { "Antigravity-Gemini4Neon" } else { "baseline" }),
                        weapon: WeaponKind::Carbine,
                        tile: spawns[i],
                        armor: ArmorLevel::Lv1,
                    };
                }
                let config = MatchConfig {
                    mode: MatchMode::LoadoutDeathmatch,
                    target_kills,
                    crate_interval: 12,
                    crate_count: 3,
                    crate_pool: default_crate_pool(),
                };
                let mut rules = MatchRules::default();
                rules.play_mode = PlayMode::TeamDeathmatch;
                rules.team_preset = preset;
                let mut battle = Battle::new_with_rules(board, slots, config, rules, seed, &tuning, &profiles);
                let dt = 1.0 / 60.0;
                for _ in 0..(120 * 60) {
                    let t0 = std::time::Instant::now();
                    battle.update(None, dt);
                    let elapsed = t0.elapsed().as_micros() as u32;
                    sum_us += u64::from(elapsed);
                    samples += 1;
                    if elapsed > max_us {
                        max_us = elapsed;
                    }
                    if battle.is_finished() {
                        break;
                    }
                }
                let nk = u32::from(battle.team_kills(0));
                let bk = u32::from(battle.team_kills(1));
                neon_kills += nk;
                base_kills += bk;
                if battle.winning_team() == Some(0) {
                    neon_wins += 1;
                }
            }
            let avg_tick_us = sum_us as f64 / samples.max(1) as f64;
            println!(
                "[{label}] Neon wins={neon_wins}/{seeds} kills={neon_kills} vs Base kills={base_kills} (ratio={:.2}) avg_battle_tick={:.1}us max={max_us}us",
                neon_kills as f32 / base_kills.max(1) as f32,
                avg_tick_us
            );
        }

        // Quick 1v1 Loadout eval
        let cfg = EvalConfig {
            mode: MatchMode::LoadoutDeathmatch,
            seeds: 6,
            weapon: None,
            ..EvalConfig::default()
        };
        let (a, b) = evaluate_duel("Antigravity-Gemini4Neon", "baseline", &cfg);
        println!(
            "[Loadout-1v1] Neon win={:.1}% K/D={:.2} dmg={:.0} | Base win={:.1}% K/D={:.2} dmg={:.0}",
            a.win_rate() * 100.0, a.kd_ratio(), a.avg_damage(),
            b.win_rate() * 100.0, b.kd_ratio(), b.avg_damage()
        );
    }

    #[test]
    #[ignore]
    fn neon_deep_diag() {
        use crate::editor::combat::KillCause;
        let (tuning, profiles) = crate::bots::sdk::active_tuning_and_profiles();

        // 1. Check what baseline picks vs Neon picks, and break down kills & deaths by cause!
        for &(label, play_mode, preset, team_size, seeds) in &[
            ("Loadout-1v1-Legacy", PlayMode::Legacy, TeamPreset::Solo, 1usize, 6usize),
            ("TDM-2v2-Duo", PlayMode::TeamDeathmatch, TeamPreset::Duo, 2usize, 6usize),
            ("TDM-4v4-Squad", PlayMode::TeamDeathmatch, TeamPreset::Squad, 4usize, 4usize),
        ] {
            let mut neon_kills = 0u32;
            let mut base_kills = 0u32;
            let mut neon_self_or_ff = 0u32;
            let mut neon_died_frag = 0u32;
            let mut neon_died_fire = 0u32;
            let mut neon_died_gun = 0u32;
            let mut neon_got_frag = 0u32;
            let mut base_w_sample = WeaponKind::Carbine;
            let mut neon_w_sample = WeaponKind::Carbine;
            let mut wins = 0usize;

            for s in 0..seeds {
                let seed = 600 + s as u64;
                let total = team_size * 2;
                let (board, spawns) = Board::generate_level(seed, total);
                let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
                for i in 0..total {
                    let is_neon = i < team_size;
                    slots[i] = Slot {
                        role: Role::Author(if is_neon { "Antigravity-Gemini4Neon" } else { "baseline" }),
                        weapon: WeaponKind::Carbine,
                        tile: spawns[i],
                        armor: if play_mode == PlayMode::TeamDeathmatch { ArmorLevel::Lv1 } else { ArmorLevel::None },
                    };
                }
                let config = MatchConfig {
                    mode: MatchMode::LoadoutDeathmatch,
                    target_kills: if team_size == 1 { 15 } else { 20 },
                    crate_interval: 10,
                    crate_count: 3,
                    crate_pool: default_crate_pool(),
                };
                let mut rules = if play_mode == PlayMode::Legacy {
                    MatchRules::legacy(&slots, config)
                } else {
                    let mut r = MatchRules::default();
                    r.play_mode = play_mode;
                    r.team_preset = preset;
                    r
                };
                let _ = &mut rules;
                let mut battle = Battle::new_with_rules(board, slots, config, rules, seed, &tuning, &profiles);
                if s == 0 {
                    neon_w_sample = battle.fighters[0].as_ref().unwrap().slot.weapon;
                    base_w_sample = battle.fighters[team_size].as_ref().unwrap().slot.weapon;
                }
                let mut seen_feed = 0usize;
                for _ in 0..(120 * 60) {
                    battle.update(None, 1.0 / 60.0);
                    // Track newly pushed kill events (feed caps at 8, track by time)
                    while seen_feed < battle.kill_feed.len() {
                        let ev = battle.kill_feed[seen_feed];
                        seen_feed += 1;
                        let victim_neon = ev.victim < team_size;
                        let killer_neon = ev.killer < team_size;
                        if victim_neon && killer_neon {
                            neon_self_or_ff += 1;
                        } else if victim_neon {
                            match ev.cause {
                                KillCause::Frag => neon_died_frag += 1,
                                KillCause::Incendiary => neon_died_fire += 1,
                                _ => neon_died_gun += 1,
                            }
                        } else if killer_neon && matches!(ev.cause, KillCause::Frag) {
                            neon_got_frag += 1;
                        }
                    }
                    if battle.kill_feed.len() == 8 {
                        seen_feed = 7;
                    }
                    if battle.is_finished() {
                        break;
                    }
                }
                let nk: u32 = (0..team_size).map(|i| u32::from(battle.stats[i].eliminations)).sum();
                let bk: u32 = (team_size..total).map(|i| u32::from(battle.stats[i].eliminations)).sum();
                neon_kills += nk;
                base_kills += bk;
                if nk > bk {
                    wins += 1;
                }
            }
            println!(
                "[{label}] wins={wins}/{seeds} Neon={neon_kills} Base={base_kills} (ratio={:.2}) | NeonW={neon_w_sample:?} BaseW={base_w_sample:?} | died(gun={neon_died_gun} frag={neon_died_frag} fire={neon_died_fire} self/ff={neon_self_or_ff}) got_frag={neon_got_frag}",
                neon_kills as f32 / base_kills.max(1) as f32
            );
        }

        // 2. Test each fixed weapon in Loadout 1v1 against baseline (mirrored) + cross-weapon vs baseline(auto)
        for &(wname, wk) in &[
            ("Carbine", WeaponKind::Carbine),
            ("Shotgun", WeaponKind::Shotgun),
            ("Sniper", WeaponKind::Rifle),
            ("Crossbow", WeaponKind::Crossbow),
            ("SMG-v9", crate::weapon::SMGS[0]),
        ] {
            let cfg = EvalConfig {
                mode: MatchMode::LoadoutDeathmatch,
                seeds: 4,
                weapon: Some(wk),
                ..EvalConfig::default()
            };
            let (a, b) = evaluate_duel("Antigravity-Gemini4Neon", "baseline", &cfg);
            println!(
                "[Loadout-Mirror {wname:<8}] Neon win={:5.1}% K/D={:.2} ({}/{}) dmg={:.0} | Base K/D={:.2}",
                a.win_rate() * 100.0, a.kd_ratio(), a.kills, a.deaths, a.avg_damage(), b.kd_ratio()
            );
        }

        // 2b. TRUE Cross-weapon test: each Neon weapon vs baseline's Crossbow (Lv1 armor = TDM) & vs baseline's auto!
        for &(wname, wk) in &[
            ("Carbine", WeaponKind::Carbine),
            ("Shotgun", WeaponKind::Shotgun),
            ("Sniper", WeaponKind::Rifle),
            ("Crossbow", WeaponKind::Crossbow),
            ("SMG-v9", crate::weapon::SMGS[0]),
        ] {
            let mut nk = 0u32;
            let mut bk = 0u32;
            let mut wins = 0usize;
            for s in 0..6u64 {
                let seed = 700 + s;
                let (board, spawns) = Board::generate_level(seed, 2);
                let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
                slots[0] = Slot { role: Role::Bot(Level::Hard), weapon: wk, tile: spawns[0], armor: ArmorLevel::Lv1 };
                slots[1] = Slot { role: Role::Bot(Level::Hard), weapon: WeaponKind::Crossbow, tile: spawns[1], armor: ArmorLevel::Lv1 };
                let config = MatchConfig { mode: MatchMode::LoadoutDeathmatch, target_kills: 15, ..MatchConfig::default() };
                let mut battle = Battle::new_with_config(board, slots, config, seed, &tuning, &profiles);
                let ctx0 = BotContext { id: 0, spawn: center(spawns[0]), level: Level::Hard, seed };
                let ctx1 = BotContext { id: 1, spawn: center(spawns[1]), level: Level::Hard, seed };
                battle.set_custom_bot(0, Box::new(NeonBot::new(ctx0, ModeKind::Loadout)));
                battle.set_custom_bot(1, crate::bots::create_bot_for_mode("baseline", MatchMode::LoadoutDeathmatch, ctx1).unwrap());
                // Do NOT call apply_custom_initial_loadout so exact `wk` vs `Crossbow` arms are preserved!
                for _ in 0..(120 * 60) {
                    battle.update(None, 1.0 / 60.0);
                    if battle.is_finished() { break; }
                }
                let k0 = u32::from(battle.stats[0].eliminations);
                let k1 = u32::from(battle.stats[1].eliminations);
                nk += k0;
                bk += k1;
                if k0 > k1 { wins += 1; }
            }
            println!(
                "[TRUE Cross Lv1 {wname:<8} vs Base-Xbow] wins={wins}/6 Neon={nk} Base={bk} (ratio={:.2})",
                nk as f32 / bk.max(1) as f32
            );
        }

        // 3. Profile single NeonBot::drive() latency on an 80x80 XL map (32 players)
        let (xl_board, xl_spawns) = Board::generate_level(999, 28);
        let mut slots = [Slot::empty(xl_spawns[0]); MAX_SLOTS];
        for i in 0..28 {
            slots[i] = Slot {
                role: Role::Author("Antigravity-Gemini4Neon"),
                weapon: WeaponKind::Carbine,
                tile: xl_spawns[i],
                armor: ArmorLevel::Lv1,
            };
        }
        let mut rules = MatchRules::default();
        rules.play_mode = PlayMode::TeamDeathmatch;
        rules.team_preset = TeamPreset::Squad;
        let mut xl_battle = Battle::new_with_rules(xl_board, slots, MatchConfig::default(), rules, 999, &tuning, &profiles);
        let t_start = std::time::Instant::now();
        let ticks = 300usize;
        for _ in 0..ticks {
            xl_battle.update(None, 1.0 / 60.0);
        }
        let total_us = t_start.elapsed().as_micros();
        println!(
            "[XL-80x80 28-Neon-Bots] {ticks} ticks total={total_us}us => {:.1}us/frame => {:.1}us/bot/tick (budget=220us)",
            total_us as f64 / ticks as f64,
            total_us as f64 / (ticks as f64 * 28.0)
        );
    }
}
