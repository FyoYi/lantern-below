use crate::bots::sdk::*;

pub(crate) const SDK_VERSION: u32 = 1;
const LOW_COVER_CLEAR_H: f32 = 10.5;
const GRIP_H: f32 = 10.0;
const REGEN_WAIT: f32 = 5.0;
const FOUR_DIRS: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];
const EIGHT_DIRS: [IVec2; 8] = [
    IVec2::X,
    IVec2::Y,
    IVec2::NEG_X,
    IVec2::NEG_Y,
    ivec2(1, 1),
    ivec2(-1, 1),
    ivec2(1, -1),
    ivec2(-1, -1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HydrogenMode {
    Elim,
    Loot,
    Loadout,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HydrogenPolicy {
    pub elim_retreat_hp: f32,
    pub loot_retreat_hp: f32,
    pub loadout_retreat_hp: f32,
    pub elim_ads_dist: f32,
    pub loot_ads_dist: f32,
    pub loadout_ads_dist: f32,
    pub elim_stop_shoot_dist: f32,
    pub loot_stop_shoot_dist: f32,
    pub loadout_stop_shoot_dist: f32,
    pub hipfire_run_dist: f32,
    pub jump_dodge_window: f32,
    pub jump_dodge_perp: f32,
    pub frag_min_dist: f32,
    pub frag_fuse_offset: f32,
    pub smoke_hp_thresh: f32,
    pub crate_desire_unarmed: f32,
    pub crate_desire_upgrade: f32,
    pub drop_seek_radius: f32,
    pub aggro_hunt_bias: f32,
    pub elim_hunt_max_dist: f32,
    pub elim_stealth_walk: f32,
    pub range_weight: f32,
    pub mag_dmg_weight: f32,
    pub elim_dps_weight: f32,
    pub dm_dps_weight: f32,
}

impl Default for HydrogenPolicy {
    fn default() -> Self {
        Self::from_cfg(include_str!("weights/policy.cfg"))
    }
}

impl HydrogenPolicy {
    pub fn from_cfg(raw: &str) -> Self {
        let mut p = Self {
            elim_retreat_hp: 5.2,
            loot_retreat_hp: 3.6,
            loadout_retreat_hp: 2.8,
            elim_ads_dist: 72.0,
            loot_ads_dist: 68.0,
            loadout_ads_dist: 155.0,
            elim_stop_shoot_dist: 72.0,
            loot_stop_shoot_dist: 60.0,
            loadout_stop_shoot_dist: 92.0,
            hipfire_run_dist: 52.0,
            jump_dodge_window: 0.36,
            jump_dodge_perp: 15.0,
            frag_min_dist: 82.0,
            frag_fuse_offset: 0.10,
            smoke_hp_thresh: 7.4,
            crate_desire_unarmed: 340.0,
            crate_desire_upgrade: 85.0,
            drop_seek_radius: 140.0,
            aggro_hunt_bias: 1.20,
            elim_hunt_max_dist: 95.0,
            elim_stealth_walk: 1.0,
            range_weight: 4.0,
            mag_dmg_weight: 0.08,
            elim_dps_weight: 0.92,
            dm_dps_weight: 0.92,
        };
        for line in raw.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let Ok(val) = v.trim().parse::<f32>() else {
                continue;
            };
            if !val.is_finite() {
                continue;
            }
            match k.trim() {
                "elim_retreat_hp" => p.elim_retreat_hp = val,
                "loot_retreat_hp" => p.loot_retreat_hp = val,
                "loadout_retreat_hp" => p.loadout_retreat_hp = val,
                "elim_ads_dist" => p.elim_ads_dist = val,
                "loot_ads_dist" => p.loot_ads_dist = val,
                "loadout_ads_dist" => p.loadout_ads_dist = val,
                "elim_stop_shoot_dist" => p.elim_stop_shoot_dist = val,
                "loot_stop_shoot_dist" => p.loot_stop_shoot_dist = val,
                "loadout_stop_shoot_dist" => p.loadout_stop_shoot_dist = val,
                "hipfire_run_dist" => p.hipfire_run_dist = val,
                "jump_dodge_window" => p.jump_dodge_window = val,
                "jump_dodge_perp" => p.jump_dodge_perp = val,
                "frag_min_dist" => p.frag_min_dist = val,
                "frag_fuse_offset" => p.frag_fuse_offset = val,
                "smoke_hp_thresh" => p.smoke_hp_thresh = val,
                "crate_desire_unarmed" => p.crate_desire_unarmed = val,
                "crate_desire_upgrade" => p.crate_desire_upgrade = val,
                "drop_seek_radius" => p.drop_seek_radius = val,
                "aggro_hunt_bias" => p.aggro_hunt_bias = val,
                "elim_hunt_max_dist" => p.elim_hunt_max_dist = val,
                "elim_stealth_walk" => p.elim_stealth_walk = val,
                "range_weight" => p.range_weight = val,
                "mag_dmg_weight" => p.mag_dmg_weight = val,
                "elim_dps_weight" => p.elim_dps_weight = val,
                "dm_dps_weight" => p.dm_dps_weight = val,
                _ => {}
            }
        }
        p
    }

    pub fn ads_dist(&self, mode: HydrogenMode) -> f32 {
        match mode {
            HydrogenMode::Elim => self.elim_ads_dist,
            HydrogenMode::Loot => self.loot_ads_dist,
            HydrogenMode::Loadout => self.loadout_ads_dist,
        }
    }

    pub fn stop_shoot_dist(&self, mode: HydrogenMode) -> f32 {
        match mode {
            HydrogenMode::Elim => self.elim_stop_shoot_dist,
            HydrogenMode::Loot => self.loot_stop_shoot_dist,
            HydrogenMode::Loadout => self.loadout_stop_shoot_dist,
        }
    }

    pub fn dps_weight(&self, mode: HydrogenMode) -> f32 {
        match mode {
            HydrogenMode::Elim => self.elim_dps_weight,
            HydrogenMode::Loot | HydrogenMode::Loadout => self.dm_dps_weight,
        }
    }

    #[cfg(test)]
    pub fn to_cfg(&self) -> String {
        format!(
            "# Tuned policy parameters for Antigravity-Gemini4Hydrogen\n\
            elim_retreat_hp = {:.3}\n\
            loot_retreat_hp = {:.3}\n\
            loadout_retreat_hp = {:.3}\n\
            elim_ads_dist = {:.3}\n\
            loot_ads_dist = {:.3}\n\
            loadout_ads_dist = {:.3}\n\
            elim_stop_shoot_dist = {:.3}\n\
            loot_stop_shoot_dist = {:.3}\n\
            loadout_stop_shoot_dist = {:.3}\n\
            hipfire_run_dist = {:.3}\n\
            jump_dodge_window = {:.3}\n\
            jump_dodge_perp = {:.3}\n\
            frag_min_dist = {:.3}\n\
            frag_fuse_offset = {:.3}\n\
            smoke_hp_thresh = {:.3}\n\
            crate_desire_unarmed = {:.3}\n\
            crate_desire_upgrade = {:.3}\n\
            drop_seek_radius = {:.3}\n\
            aggro_hunt_bias = {:.3}\n\
            elim_hunt_max_dist = {:.3}\n\
            elim_stealth_walk = {:.3}\n\
            range_weight = {:.3}\n\
            mag_dmg_weight = {:.3}\n\
            elim_dps_weight = {:.3}\n\
            dm_dps_weight = {:.3}\n",
            self.elim_retreat_hp,
            self.loot_retreat_hp,
            self.loadout_retreat_hp,
            self.elim_ads_dist,
            self.loot_ads_dist,
            self.loadout_ads_dist,
            self.elim_stop_shoot_dist,
            self.loot_stop_shoot_dist,
            self.loadout_stop_shoot_dist,
            self.hipfire_run_dist,
            self.jump_dodge_window,
            self.jump_dodge_perp,
            self.frag_min_dist,
            self.frag_fuse_offset,
            self.smoke_hp_thresh,
            self.crate_desire_unarmed,
            self.crate_desire_upgrade,
            self.drop_seek_radius,
            self.aggro_hunt_bias,
            self.elim_hunt_max_dist,
            self.elim_stealth_walk,
            self.range_weight,
            self.mag_dmg_weight,
            self.elim_dps_weight,
            self.dm_dps_weight,
        )
    }
}

/// Forward-compatible, purely data-driven weapon evaluation using `WeaponSpec` + `WeaponClass` fallback.
/// Works automatically for any new weapons added in future game versions without touching `WeaponKind` variants.
pub(crate) fn score_weapon_spec_with(
    spec: WeaponSpec,
    density: f32,
    dist_opt: Option<f32>,
    mode: HydrogenMode,
    policy: &HydrogenPolicy,
) -> f32 {
    if spec.is_melee {
        let close_bonus = match dist_opt {
            Some(d) if d <= spec.range + 8.0 => 4.0,
            _ => -30.0,
        };
        return spec.damage_per_shot * 0.45 + close_bonus;
    }

    let cap_f = f32::from(spec.capacity.max(1));
    let total_mag_dmg = spec.damage_per_shot * cap_f;
    let cycle_time = (spec.fire_interval * cap_f + spec.reload_time).max(0.1);
    let sustained_dps = total_mag_dmg / cycle_time;
    let eff_dps = if spec.capacity <= 2 {
        sustained_dps
    } else {
        sustained_dps * 0.65 + spec.estimated_dps.min(sustained_dps * 1.65) * 0.35
    };
    let speed_bonus = if spec.projectile_speed < 550.0 {
        -6.5
    } else {
        (spec.projectile_speed / 1000.0).clamp(0.3, 2.5) * 3.8
    };
    let mut score = eff_dps * (policy.dps_weight(mode) * 0.62)
        + spec.damage_per_shot * 0.30
        + (spec.range / 360.0).clamp(0.35, 1.35) * policy.range_weight
        + if spec.is_automatic { 3.6 } else { 0.2 }
        + total_mag_dmg.min(90.0) * 0.14
        + spec.move_scale * 2.5
        + speed_bonus
        - spec.reload_time * 0.75
        - (spec.spread_deg * 0.85).min(10.0);

    if spec.pellets > 1 {
        if density >= 0.40 {
            score += (density - 0.34) * 14.0;
        } else {
            score -= 4.0;
        }
    }
    if density >= 0.42 && !spec.is_sidearm && spec.is_automatic {
        // On tight multi-room/corridor maps, close-mid DPS and mobility win brawls.
        score += spec.estimated_dps * 0.25 + spec.move_scale * 2.0;
    }
    if spec.is_sidearm {
        score -= 2.5;
    }

    match mode {
        HydrogenMode::Elim => {
            score += (spec.range / 380.0).clamp(0.0, 1.35) * 2.6;
            if spec.damage_per_shot >= 5.0 && spec.range >= 500.0 && density <= 0.15 {
                score += 1.8;
            }
        }
        HydrogenMode::Loot | HydrogenMode::Loadout => {
            if spec.is_automatic && f32::from(spec.capacity) >= 20.0 {
                score += 2.2;
            }
            if spec.range < 240.0 && !spec.is_automatic {
                score -= 1.6;
            }
        }
    }

    if let Some(d) = dist_opt {
        if spec.range + 6.0 < d {
            return -50.0 + spec.range * 0.01;
        }
        if spec.pellets > 1 {
            if d <= spec.range * 0.45 {
                score += 10.5;
            } else if d <= spec.range * 0.72 {
                score += 3.0;
            } else {
                score -= 10.0;
            }
        } else if d <= 115.0 {
            score += spec.estimated_dps * 0.40 + if spec.is_automatic { 2.2 } else { -1.5 };
        } else if d <= 230.0 {
            let reach_fit = (spec.range / d.max(1.0)).clamp(0.4, 2.0);
            score += reach_fit * 3.6 - spec.spread_deg * 0.28;
        } else {
            let reach_fit = (spec.range / d.max(1.0)).clamp(0.3, 2.5);
            score += reach_fit * 4.8 + spec.damage_per_shot * 0.85;
        }
    }

    score
}

pub(crate) fn score_weapon_spec(
    spec: WeaponSpec,
    density: f32,
    dist_opt: Option<f32>,
    mode: HydrogenMode,
) -> f32 {
    score_weapon_spec_with(spec, density, dist_opt, mode, &HydrogenPolicy::default())
}

#[derive(Clone, Copy)]
struct EnemyMem {
    active: bool,
    visible_now: bool,
    pos: Vec2,
    vel: Vec2,
    hp: f32,
    weapon: WeaponKind,
    last_seen: f32,
    last_heard: f32,
    last_shot_heard: f32,
    reloading_until: f32,
    invuln: bool,
}

impl Default for EnemyMem {
    fn default() -> Self {
        Self {
            active: false,
            visible_now: false,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            hp: HP,
            weapon: WeaponKind::Carbine,
            last_seen: -100.0,
            last_heard: -100.0,
            last_shot_heard: -100.0,
            reloading_until: -100.0,
            invuln: false,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct RivalStats {
    samples: u32,
    jump_rate: f32,
    rush_score: f32,
    kills_on_me: u16,
    shotgun_sniper_bias: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BotTactic {
    Explore,
    Loot,
    Hunt,
    Engage,
    Retreat,
}

pub(crate) struct HydrogenBot {
    mode: HydrogenMode,
    id: usize,
    level: Level,
    policy: HydrogenPolicy,
    elim_throwable: GrenadeKind,
    explored_at: Vec<f32>,
    last_sweep: f32,
    last_sweep_pos: Vec2,
    last_sweep_facing: Vec2,
    last_sweep_rect: Rect,
    sweep_board_ver: u32,
    enemies: [EnemyMem; MAX_SLOTS],
    known_teammates: [bool; MAX_SLOTS],
    rivals: [RivalStats; MAX_SLOTS],
    last_crate_heard: Option<(Vec2, f32)>,
    hit_alert: Option<(Vec2, f32)>,
    incoming_alert: Option<(Vec2, f32)>,
    dist_self: Vec<u16>,
    cached_self_cell: IVec2,
    cached_self_ver: u32,
    dist_goal: Vec<u16>,
    cached_goal_cell: IVec2,
    cached_goal_ver: u32,
    tactic: BotTactic,
    retreat_tile: Option<IVec2>,
    retreat_started: f32,
    retreat_cooldown_until: f32,
    target_id: Option<usize>,
    strafe_dir: f32,
    strafe_timer: f32,
    strafe_step: u32,
    last_hurt_seen: f32,
    swap_cooldown: f32,
    explore_goal: Option<IVec2>,
    explore_set_at: f32,
    prev_pos: Vec2,
    vel_est: Vec2,
    stuck_ticks: u16,
    unstuck_dir: Vec2,
    unstuck_until: f32,
    scan_timer: f32,
    scout_timer: f32,
    scout_cooldown: f32,
    active_order: Option<(TeamSignal, Vec2, Option<usize>, f32)>,
    ally_loot_drop: Option<(Vec2, f32)>,
    focus_target: Option<(usize, f32)>,
    last_order_sent: f32,
    last_share_time: f32,
    last_callout_time: f32,
}

impl HydrogenBot {
    pub fn new(ctx: BotContext, mode: HydrogenMode) -> Self {
        let invalid = ivec2(-1, -1);
        let mut bot = Self {
            mode,
            id: ctx.id,
            level: ctx.level,
            policy: HydrogenPolicy::default(),
            elim_throwable: GrenadeKind::Frag,
            explored_at: vec![-100.0; CELLS],
            last_sweep: -10.0,
            last_sweep_pos: ctx.spawn,
            last_sweep_facing: Vec2::ZERO,
            last_sweep_rect: Rect::new(0., 0., 0., 0.),
            sweep_board_ver: u32::MAX,
            enemies: [EnemyMem::default(); MAX_SLOTS],
            known_teammates: [false; MAX_SLOTS],
            rivals: [RivalStats::default(); MAX_SLOTS],
            last_crate_heard: None,
            hit_alert: None,
            incoming_alert: None,
            dist_self: vec![u16::MAX; CELLS],
            cached_self_cell: invalid,
            cached_self_ver: u32::MAX,
            dist_goal: vec![u16::MAX; CELLS],
            cached_goal_cell: invalid,
            cached_goal_ver: u32::MAX,
            tactic: BotTactic::Explore,
            retreat_tile: None,
            retreat_started: -100.0,
            retreat_cooldown_until: -100.0,
            target_id: None,
            strafe_dir: if ctx.id.is_multiple_of(2) { 1.0 } else { -1.0 },
            strafe_timer: 0.28 + (ctx.id as f32) * 0.05,
            strafe_step: ctx.id as u32,
            last_hurt_seen: -100.0,
            swap_cooldown: 0.0,
            explore_goal: None,
            explore_set_at: -100.0,
            prev_pos: ctx.spawn,
            vel_est: Vec2::ZERO,
            stuck_ticks: 0,
            unstuck_dir: Vec2::ZERO,
            unstuck_until: -100.0,
            scan_timer: 1.4,
            scout_timer: 0.0,
            scout_cooldown: 0.4,
            active_order: None,
            ally_loot_drop: None,
            focus_target: None,
            last_order_sent: -10.0,
            last_share_time: -10.0,
            last_callout_time: -10.0,
        };
        let t = cell(ctx.spawn);
        if t.x >= 0 && t.y >= 0 && (t.x as usize) < SIDE && (t.y as usize) < SIDE {
            bot.explored_at[index(t)] = 0.0;
        }
        bot
    }

    pub fn with_policy(mut self, policy: HydrogenPolicy) -> Self {
        self.policy = policy;
        self
    }

    pub fn with_elim_throwable(mut self, kind: GrenadeKind) -> Self {
        self.elim_throwable = kind;
        self
    }

    fn best_weapon_for_board(
        &self,
        board: &Board,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        let density = board.density() as f32 / 100.0;
        available
            .iter()
            .copied()
            .max_by(|&a, &b| {
                let sa =
                    score_weapon_spec_with(weapon_spec(a), density, None, self.mode, &self.policy);
                let sb =
                    score_weapon_spec_with(weapon_spec(b), density, None, self.mode, &self.policy);
                sa.total_cmp(&sb)
            })
            .unwrap_or(fallback)
    }

    fn sweep_vision(&mut self, obs: &BotView<'_>) {
        let moved = obs.pos.distance_squared(self.last_sweep_pos) > 25.0;
        let turned = obs.facing.dot(self.last_sweep_facing) < 0.98;
        let rect_moved = (obs.screen_rect.x - self.last_sweep_rect.x).abs() > 8.0
            || (obs.screen_rect.y - self.last_sweep_rect.y).abs() > 8.0;
        let board_changed = obs.board_version != self.sweep_board_ver;
        if obs.time - self.last_sweep < 0.16 && !moved && !turned && !rect_moved && !board_changed
        {
            return;
        }
        self.last_sweep = obs.time;
        self.last_sweep_pos = obs.pos;
        self.last_sweep_facing = obs.facing;
        self.last_sweep_rect = obs.screen_rect;
        self.sweep_board_ver = obs.board_version;

        let forward = obs.facing.normalize_or_zero();
        let forward = if forward == Vec2::ZERO {
            Vec2::X
        } else {
            forward
        };
        let right = vec2(-forward.y, forward.x);
        let jumping = obs.lift > 0.0;
        let rays = if obs.board.side() >= 56 { 11 } else { 17 };
        for k in 0..rays {
            let angle =
                -fog::HALF_FOV + (2.0 * fog::HALF_FOV) * (k as f32 + 0.5) / rays as f32;
            let dir = forward * angle.cos() + right * angle.sin();
            fog::ray_distance_with_smoke(
                obs.board,
                obs.pos,
                dir,
                jumping,
                obs.active_smokes,
                |tile| {
                    if obs.board.in_bounds(tile) && obs.screen_rect.contains(center(tile)) {
                        self.explored_at[index(tile)] = obs.time;
                    }
                },
            );
        }
    }

    fn update_beliefs(&mut self, obs: &BotView<'_>) {
        for t in obs.teammates {
            if t.id < MAX_SLOTS {
                self.known_teammates[t.id] = true;
                self.enemies[t.id].active = false;
                self.enemies[t.id].visible_now = false;
            }
        }
        for e in &mut self.enemies {
            e.visible_now = false;
        }
        for ve in obs.visible_enemies {
            if ve.id >= MAX_SLOTS || ve.id == obs.id || self.known_teammates[ve.id] {
                continue;
            }
            let e = &mut self.enemies[ve.id];
            e.active = true;
            e.visible_now = true;
            e.pos = ve.pos;
            e.vel = ve.velocity;
            e.hp = ve.hp;
            e.weapon = ve.weapon;
            e.last_seen = obs.time;
            e.invuln = ve.invuln;

            let r = &mut self.rivals[ve.id];
            r.samples += 1;
            let alpha = if r.samples < 10 { 0.25 } else { 0.05 };
            let jump = if ve.lift > 1.0 { 1.0 } else { 0.0 };
            r.jump_rate += (jump - r.jump_rate) * alpha;
            let to_me = (obs.pos - ve.pos).normalize_or_zero();
            let closing = ve.velocity.dot(to_me);
            r.rush_score += (closing - r.rush_score) * alpha;
            let spec = weapon_spec(ve.weapon);
            let bias_sample = if spec.pellets > 1 {
                1.0
            } else if spec.range >= 550.0 {
                -1.0
            } else {
                0.0
            };
            r.shotgun_sniper_bias += (bias_sample - r.shotgun_sniper_bias) * 0.1;
        }

        let screen_vis = Rect::new(
            obs.screen_rect.x - RADIUS,
            obs.screen_rect.y - RADIUS,
            obs.screen_rect.w + RADIUS * 2.0,
            obs.screen_rect.h + RADIUS * 2.0,
        );
        for (idx, e) in self.enemies.iter_mut().enumerate() {
            if idx == obs.id || !e.active || e.visible_now {
                continue;
            }
            let sight_age = obs.time - e.last_seen;
            let sound_age = obs.time - e.last_heard;
            if sight_age > 7.5 && sound_age > 5.0 {
                e.active = false;
                continue;
            }
            if sight_age < 2.2 && e.vel.length_squared() > 16.0 {
                let next = obs.board.move_body(e.pos, e.vel * obs.dt);
                if next.distance_squared(e.pos) > 0.01 {
                    e.pos = next;
                }
            }
            if screen_vis.contains(e.pos)
                && fog::can_see_with_smoke(
                    obs.board,
                    obs.pos,
                    obs.facing,
                    obs.lift > 0.0,
                    obs.active_smokes,
                    e.pos,
                )
                && sight_age.min(sound_age) > 0.18
            {
                e.active = false;
            }
        }

        if let Some((cpos, ctime)) = self.last_crate_heard
            && (obs.time - ctime > 10.0
                || (obs.pos.distance(cpos) <= INTERACT_RADIUS + 8.0
                    && obs.visible_crates.is_empty()))
        {
            self.last_crate_heard = None;
        }

        if let Some(shot) = obs.incoming_shots.first() {
            let shooter_dir = (-shot.dir).normalize_or_zero();
            if shooter_dir != Vec2::ZERO && obs.visible_enemies.is_empty() {
                self.incoming_alert = Some((shooter_dir, obs.time));
            }
        }
    }

    fn ensure_self_dist(&mut self, obs: &BotView<'_>) {
        let sc = cell(obs.pos);
        if sc != self.cached_self_cell || obs.board_version != self.cached_self_ver {
            obs.board.distances_into(sc, &mut self.dist_self);
            self.cached_self_cell = sc;
            self.cached_self_ver = obs.board_version;
        }
    }

    fn ensure_goal_dist(&mut self, obs: &BotView<'_>, goal: IVec2) {
        let same_region = self.cached_goal_cell.x >= 0
            && (goal - self.cached_goal_cell).abs().max_element() <= 2;
        if (goal != self.cached_goal_cell && (!same_region || obs.board.side() < 44))
            || obs.board_version != self.cached_goal_ver
        {
            obs.board.distances_into(goal, &mut self.dist_goal);
            self.cached_goal_cell = goal;
            self.cached_goal_ver = obs.board_version;
        }
    }

    fn body_segment_clear(board: &Board, from: Vec2, to: Vec2) -> bool {
        let d = from.distance(to);
        if d < 1.0 {
            return true;
        }
        let steps = (d / 8.0).ceil().max(2.0) as usize;
        (1..=steps).all(|s| {
            let p = from.lerp(to, s as f32 / steps as f32);
            !board.blocked(p, RADIUS + 1.0)
        })
    }

    fn smooth_move_toward(&mut self, obs: &BotView<'_>, dest: Vec2) -> (Vec2, bool) {
        let start = cell(obs.pos);
        let mut goal = cell(dest);
        if !obs.board.in_bounds(goal) || obs.board.wall(goal) {
            goal = nearest_floor_tile(obs.board, goal).unwrap_or(start);
        }
        if start == goal {
            return ((dest - obs.pos).normalize_or_zero(), true);
        }
        if Self::body_segment_clear(obs.board, obs.pos, dest) {
            return ((dest - obs.pos).normalize_or_zero(), true);
        }

        self.ensure_goal_dist(obs, goal);
        if self.dist_goal[index(start)] == u16::MAX {
            return ((dest - obs.pos).normalize_or_zero(), false);
        }

        let mut cur = start;
        let mut best_target = center(start);
        let mut first_step_dir = IVec2::ZERO;
        let mut straight = true;

        for step_idx in 0..5 {
            let Some(next) = FOUR_DIRS
                .iter()
                .map(|&d| cur + d)
                .filter(|&q| obs.board.in_bounds(q) && !obs.board.wall(q))
                .min_by_key(|&q| self.dist_goal[index(q)])
            else {
                break;
            };
            if self.dist_goal[index(next)] >= self.dist_goal[index(cur)] {
                break;
            }
            if step_idx == 0 {
                first_step_dir = next - cur;
                best_target = center(next);
            } else if next - cur != first_step_dir {
                straight = false;
            }
            let c = center(next);
            if Self::body_segment_clear(obs.board, obs.pos, c) {
                best_target = c;
            } else if step_idx > 0 {
                break;
            }
            cur = next;
            if cur == goal {
                if Self::body_segment_clear(obs.board, obs.pos, dest) {
                    best_target = dest;
                }
                break;
            }
        }

        ((best_target - obs.pos).normalize_or_zero(), straight)
    }

    fn pick_explore_tile(&mut self, obs: &BotView<'_>) -> IVec2 {
        let self_tile = cell(obs.pos);
        let anti_stall = obs.time - obs.last_damage > 10.0;
        if let Some(goal) = self.explore_goal
            && obs.board.in_bounds(goal)
            && !obs.board.wall(goal)
            && self_tile != goal
            && obs.time - self.explore_set_at < 6.5
        {
            return goal;
        }
        let side = obs.board.side() as i32;
        let use_bfs = side <= 36;
        if use_bfs {
            self.ensure_self_dist(obs);
        }
        let step = if side >= 56 {
            3
        } else if side >= 44 {
            2
        } else {
            1
        };
        let center_world = Vec2::splat(obs.board.size() * 0.5);
        let elim_early_caution =
            self.mode == HydrogenMode::Elim && obs.standing.alive_fighters >= 4 && !anti_stall;
        let ally_anchor = if obs.team_state.team_size >= 2 {
            obs.teammates.iter().min_by_key(|t| t.id).map(|t| t.pos)
        } else {
            None
        };
        let mut best = self_tile;
        let mut best_score = f32::NEG_INFINITY;
        for y in (0..side).step_by(step) {
            for x in (0..side).step_by(step) {
                let tile = ivec2(x, y);
                if tile == self_tile || obs.board.wall(tile) {
                    continue;
                }
                let idx = index(tile);
                let dist_steps = if use_bfs {
                    let s = self.dist_self[idx];
                    if s == u16::MAX || s == 0 {
                        continue;
                    }
                    f32::from(s)
                } else {
                    ((tile.x - self_tile.x).abs() + (tile.y - self_tile.y).abs()) as f32
                };
                let staleness = (obs.time - self.explored_at[idx]).min(32.0);
                let p = center(tile);
                let open = FOUR_DIRS
                    .iter()
                    .filter(|&&d| !obs.board.wall(tile + d))
                    .count() as f32;
                let fwd = (p - obs.pos).normalize_or_zero().dot(obs.facing).max(0.0);
                let mut s = staleness * 4.2 - dist_steps * 0.72 + fwd * 1.8;
                if self.explored_at[idx] < -50.0 {
                    s += 38.0;
                }
                if let Some(ap) = ally_anchor {
                    s -= (p.distance(ap) - 96.0).max(0.0) * 0.12;
                }
                if elim_early_caution {
                    let cover = 4.0 - open;
                    s += cover * 6.0 + p.distance(center_world) * 0.04;
                } else if anti_stall {
                    s += (obs.time - self.explored_at[idx]) * 4.0 + open * 2.4
                        - p.distance(center_world) * 0.04;
                } else {
                    s += open * 2.4 - p.distance(center_world) * 0.02;
                }
                if s > best_score {
                    best_score = s;
                    best = tile;
                }
            }
        }
        self.explore_goal = Some(best);
        self.explore_set_at = obs.time;
        best
    }

    fn pick_retreat_tile(&mut self, obs: &BotView<'_>, threat_pos: Vec2) -> Option<IVec2> {
        let self_tile = cell(obs.pos);
        let side = obs.board.side() as i32;
        let min_x = (self_tile.x - 9).max(0);
        let max_x = (self_tile.x + 9).min(side - 1);
        let min_y = (self_tile.y - 9).max(0);
        let max_y = (self_tile.y + 9).min(side - 1);
        let ally_pos = obs.teammates.iter().min_by(|a, b| {
            a.pos
                .distance_squared(obs.pos)
                .total_cmp(&b.pos.distance_squared(obs.pos))
        }).map(|t| t.pos);
        let mut best_hidden: Option<(f32, IVec2)> = None;
        let mut best_fallback: Option<(f32, IVec2)> = None;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let tile = ivec2(x, y);
                if tile == self_tile || obs.board.wall(tile) {
                    continue;
                }
                let manhattan = (tile.x - self_tile.x).abs() + (tile.y - self_tile.y).abs();
                if manhattan > 11 {
                    continue;
                }
                let p = center(tile);
                let sep = p.distance(threat_pos);
                let cover = FOUR_DIRS
                    .iter()
                    .filter(|&&d| obs.board.wall(tile + d))
                    .count() as f32
                    * 8.0;
                let ally_pull = ally_pos.map_or(0.0, |ap| -p.distance(ap) * 0.35);
                let base_score = sep - (manhattan as f32) * 10.0 + cover + ally_pull;
                let exposed_primary = has_los(obs.board, threat_pos, p, false);
                let exposed_any = obs
                    .visible_enemies
                    .iter()
                    .any(|ve| has_los(obs.board, ve.pos, p, false));
                if !exposed_primary && !exposed_any {
                    if best_hidden.is_none_or(|(bs, _)| base_score > bs) {
                        best_hidden = Some((base_score, tile));
                    }
                } else if best_fallback.is_none_or(|(bs, _)| base_score > bs) {
                    best_fallback = Some((base_score, tile));
                }
            }
        }
        best_hidden.or(best_fallback).map(|(_, t)| t)
    }

    fn find_adjacent_cover_step(&self, obs: &BotView<'_>, threat_pos: Vec2) -> Option<Vec2> {
        let self_tile = cell(obs.pos);
        let mut best: Option<(f32, IVec2)> = None;
        for d in EIGHT_DIRS {
            let tile = self_tile + d;
            if !obs.board.in_bounds(tile) || obs.board.wall(tile) {
                continue;
            }
            let p = center(tile);
            if !has_los(obs.board, threat_pos, p, false) {
                let score = -obs.pos.distance(p) + p.distance(threat_pos) * 0.15;
                if best.is_none_or(|(bs, _)| score > bs) {
                    best = Some((score, tile));
                }
            }
        }
        best.map(|(_, t)| (center(t) - obs.pos).normalize_or_zero())
    }

    fn has_free_primary(obs: &BotView<'_>) -> bool {
        obs.loadout_slots[SLOT_PRIMARY_1].is_none() || obs.loadout_slots[SLOT_PRIMARY_2].is_none()
    }

    fn is_drop_upgrade(&self, obs: &BotView<'_>, d: &DropInfo, density: f32) -> (bool, f32) {
        if d.ttl < 0.8 {
            return (false, 0.0);
        }
        if let Some(armor) = d.armor
            && armor.is_upgrade_over(obs.armor)
        {
            return (true, f32::from(armor.level.tier()) * 48.0);
        }
        if let Some((gkind, _)) = d.throwable {
            match obs.throwable {
                None => return (true, 40.0),
                Some((held, count)) => {
                    if held == gkind && count < MAX_THROWABLE_STACK {
                        return (true, 22.0);
                    }
                    if self.mode != HydrogenMode::Elim
                        && held == GrenadeKind::Smoke
                        && gkind == GrenadeKind::Frag
                    {
                        return (true, 26.0);
                    }
                }
            }
            return (false, 0.0);
        }
        if let Some(w) = d.weapon {
            let spec = weapon_spec(w);
            if spec.is_melee {
                return (false, 0.0);
            }
            let cur_spec = weapon_spec(obs.weapon_kind);
            if cur_spec.is_melee {
                return (
                    true,
                    160.0
                        + score_weapon_spec_with(spec, density, None, self.mode, &self.policy)
                            * 2.0,
                );
            }
            if !spec.is_sidearm && Self::has_free_primary(obs) {
                let dup = obs.loadout_slots[SLOT_PRIMARY_1]
                    .is_some_and(|e| matches!(e.item, SlotItem::Weapon(ew) if ew == w));
                if !dup {
                    return (
                        true,
                        70.0 + score_weapon_spec_with(spec, density, None, self.mode, &self.policy),
                    );
                }
            }
            let cur_s = score_weapon_spec_with(cur_spec, density, None, self.mode, &self.policy);
            let new_s = score_weapon_spec_with(spec, density, None, self.mode, &self.policy);
            if new_s > cur_s + 0.8 {
                return (true, (new_s - cur_s) * 18.0);
            }
        }
        (false, 0.0)
    }

    fn want_crate(&self, obs: &BotView<'_>) -> bool {
        let cur_spec = weapon_spec(obs.weapon_kind);
        if cur_spec.is_melee || cur_spec.is_sidearm {
            return true;
        }
        if Self::has_free_primary(obs)
            || obs.armor.level < ArmorLevel::Lv2
            || obs.throwable.is_none()
            || (obs.visible_enemies.is_empty() && obs.armor.level < ArmorLevel::Lv3)
        {
            return true;
        }
        false
    }

    fn best_loot_goal(&mut self, obs: &BotView<'_>, density: f32) -> Option<(Vec2, f32)> {
        self.ensure_self_dist(obs);
        let cur_spec = weapon_spec(obs.weapon_kind);
        let mut best: Option<(f32, Vec2)> = None;

        for drop in obs.visible_drops {
            let (useful, value) = self.is_drop_upgrade(obs, drop, density);
            if !useful {
                continue;
            }
            let dist = obs.pos.distance(drop.pos);
            let max_seek = if cur_spec.is_melee {
                320.0
            } else if obs.visible_enemies.is_empty() {
                self.policy.drop_seek_radius
            } else {
                INTERACT_RADIUS + 8.0
            };
            if dist > max_seek {
                continue;
            }
            let t = cell(drop.pos);
            if !obs.board.in_bounds(t) || self.dist_self[index(t)] == u16::MAX {
                continue;
            }
            let score = value - dist * 0.45;
            if best.is_none_or(|(bs, _)| score > bs) {
                best = Some((score, drop.pos));
            }
        }

        if obs.is_loot_mode && self.want_crate(obs) {
            let base_crate_val = if cur_spec.is_melee {
                self.policy.crate_desire_unarmed
            } else if cur_spec.is_sidearm {
                self.policy.crate_desire_unarmed * 0.7
            } else if !obs.armor.is_intact() {
                self.policy.crate_desire_upgrade
            } else {
                self.policy.crate_desire_upgrade * 0.65
            };
            for cr in obs.visible_crates {
                let t = cell(cr.pos);
                if !obs.board.in_bounds(t) || self.dist_self[index(t)] == u16::MAX {
                    continue;
                }
                let score = base_crate_val - obs.pos.distance(cr.pos) * 0.42;
                if best.is_none_or(|(bs, _)| score > bs) {
                    best = Some((score, cr.pos));
                }
            }
            if best.is_none()
                && (cur_spec.is_melee || !obs.armor.is_intact())
                && let Some((cpos, _)) = self.last_crate_heard
            {
                let t = cell(cpos);
                if obs.board.in_bounds(t) && self.dist_self[index(t)] != u16::MAX {
                    let score = base_crate_val * 0.65 - obs.pos.distance(cpos) * 0.4;
                    best = Some((score, cpos));
                }
            }
        }

        best.map(|(s, p)| (p, s))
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

        let mag_dry_in_combat = enemy_dist.is_some_and(|d| {
            obs.ammo.is_some_and(|(r, _)| r == 0)
                || (obs.reloading && (obs.ammo.is_some_and(|(r, _)| r <= 2) || d <= 105.0))
        });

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
                        let in_reach = enemy_dist.is_none_or(|d| s.range + 4.0 >= d);
                        (!s.is_melee && has_rounds && in_reach).then_some((
                            idx,
                            score_weapon_spec_with(
                                s,
                                density,
                                enemy_dist,
                                self.mode,
                                &self.policy,
                            ),
                        ))
                    }
                    _ => None,
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((idx, _)) = best_backup {
                return Some(idx);
            }
        }

        let d = enemy_dist?;
        let active_score =
            score_weapon_spec_with(cur_spec, density, Some(d), self.mode, &self.policy);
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
                    let sc = score_weapon_spec_with(s, density, Some(d), self.mode, &self.policy);
                    (sc > active_score + 2.8).then_some((idx, sc))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx)
    }

    fn throw_arc_safe(board: &Board, from: Vec2, target: Vec2) -> bool {
        let mut delta = target - from;
        let raw_dist = delta.length();
        if raw_dist < 0.01 {
            return false;
        }
        if raw_dist > MAX_THROW_RANGE {
            delta *= MAX_THROW_RANGE / raw_dist;
        } else if raw_dist < MIN_THROW_RANGE {
            delta *= MIN_THROW_RANGE / raw_dist;
        }
        let dist = delta.length();
        let flight_time = (0.36 + dist / 290.0).clamp(0.40, 0.98);
        let apex_height = (28.0 + dist * 0.16).clamp(28.0, 62.0);
        let rise = (apex_height - 12.0).max(4.0);
        let s = rise.sqrt() + apex_height.sqrt();
        let gravity = 2.0 * s * s / (flight_time * flight_time);
        let vz0 = (2.0 * gravity * rise).sqrt();

        for k in 1..=10 {
            let t = flight_time * (k as f32 / 10.0);
            let h = 12.0 + vz0 * t - 0.5 * gravity * t * t;
            let pos = from + delta * (k as f32 / 10.0);
            if board.blocked_throwable(pos, 2.5, h.max(0.0)).is_some() {
                return false;
            }
        }
        true
    }

    fn try_tactical_throw(&self, obs: &BotView<'_>) -> Option<GrenadeThrow> {
        let (kind, count) = obs.throwable?;
        if count == 0 || obs.grenade_cooldown > 0.0 {
            return None;
        }
        // Preserve 3s spawn invulnerability while still unarmed and seeking loot.
        if obs.invuln_timer > 0.35 && weapon_spec(obs.weapon_kind).is_melee {
            return None;
        }

        let vis_enemy = obs
            .visible_enemies
            .iter()
            .filter(|e| !e.invuln)
            .min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            });

        let mem_enemy = self
            .enemies
            .iter()
            .enumerate()
            .filter(|(id, e)| {
                *id != obs.id
                    && !self.known_teammates[*id]
                    && e.active
                    && !e.visible_now
                    && !e.invuln
                    && (obs.time - e.last_seen <= 2.2 || obs.time - e.last_heard <= 1.2)
            })
            .min_by(|(_, a), (_, b)| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })
            .map(|(_, e)| e);

        let ally_unsafe = |p: Vec2, safe_r: f32| -> bool {
            let r2 = safe_r * safe_r;
            obs.teammates.iter().any(|t| t.pos.distance_squared(p) <= r2)
        };
        let ally_in_path = |target: Vec2| -> bool {
            let delta = target - obs.pos;
            let len = delta.length();
            if len < 4.0 {
                return false;
            }
            let dir = delta / len;
            obs.teammates.iter().any(|t| {
                let rel = t.pos - obs.pos;
                let along = rel.dot(dir);
                along > 4.0 && along < len && rel.perp_dot(dir).abs() < 14.0
            })
        };

        match kind {
            GrenadeKind::Smoke => {
                let hurt_recently = obs.time - obs.last_hurt < 1.3;
                let under_fire = !obs.incoming_shots.is_empty();
                let outnumbered = obs.visible_enemies.len() >= 2 && obs.hp < 9.5;
                let endangered_ally = obs
                    .teammates
                    .iter()
                    .filter(|t| t.hp < 5.5 && t.pos.distance(obs.pos) <= 180.0)
                    .min_by(|a, b| a.hp.total_cmp(&b.hp));
                let need_heal_smoke = (obs.hp <= self.policy.smoke_hp_thresh
                    && (hurt_recently || under_fire || vis_enemy.is_some()))
                    || outnumbered
                    || endangered_ally.is_some();
                let need_loot_smoke = self.mode == HydrogenMode::Loot
                    && weapon_spec(obs.weapon_kind).is_melee
                    && vis_enemy.is_some_and(|e| obs.pos.distance(e.pos) > 120.0)
                    && !obs.visible_crates.is_empty();
                if !need_heal_smoke && !need_loot_smoke {
                    return None;
                }
                let raw = if let Some(ally) = endangered_ally {
                    if let Some(e) = vis_enemy {
                        ally.pos + (e.pos - ally.pos).normalize_or_zero() * 32.0
                    } else {
                        ally.pos
                    }
                } else if need_loot_smoke && let Some(cr) = obs.visible_crates.first() {
                    cr.pos
                } else if let Some(e) = vis_enemy {
                    obs.pos + (e.pos - obs.pos).normalize_or_zero() * 32.0
                } else {
                    obs.pos + obs.facing * 28.0
                };
                let compensated =
                    clamp_throw_point(obs.pos, raw - self.vel_est * 0.08, MIN_THROW_RANGE);
                if ally_unsafe(compensated, 80.0)
                    || ally_in_path(compensated)
                    || !Self::throw_arc_safe(obs.board, obs.pos, compensated)
                {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target: compensated,
                    fuse: Some(0.35),
                })
            }
            GrenadeKind::Frag => {
                let (epos, evel, is_vis) = if let Some(e) = vis_enemy {
                    (e.pos, e.velocity, true)
                } else if let Some(e) = mem_enemy {
                    (e.pos, e.vel * 0.4, false)
                } else {
                    return None;
                };

                let base_dist = obs.pos.distance(epos);
                if base_dist > MAX_THROW_RANGE + 18.0 || base_dist < self.policy.frag_min_dist {
                    return None;
                }
                // Save Frag if enemy is almost dead (<= 2.2 HP) and directly exposed in close gun range.
                let clear_los = has_los(obs.board, obs.pos, epos, false);
                if is_vis
                    && clear_los
                    && base_dist < 115.0
                    && obs.visible_enemies.iter().find(|e| !e.invuln).is_some_and(|e| e.hp <= 2.2)
                    && obs.visible_enemies.len() < 2
                {
                    return None;
                }

                let flight_est = (0.36 + base_dist / 290.0).clamp(0.40, 0.98);
                let mut desired_land = epos + evel * (flight_est * 0.65);
                if obs.board.wall(cell(desired_land)) {
                    desired_land = epos;
                }
                if obs.pos.distance(desired_land) < self.policy.frag_min_dist {
                    return None;
                }
                let compensated = clamp_throw_point(
                    obs.pos,
                    desired_land - self.vel_est * (0.25 * flight_est),
                    self.policy.frag_min_dist,
                );
                if obs.pos.distance(compensated) < FRAG_RADIUS + 4.0
                    || ally_unsafe(compensated, FRAG_RADIUS + 22.0)
                    || ally_in_path(compensated)
                {
                    return None;
                }
                if ally_unsafe(compensated, 80.0)
                    || ally_in_path(compensated)
                    || !Self::throw_arc_safe(obs.board, obs.pos, compensated)
                {
                    return None;
                }
                let actual_dist = obs.pos.distance(compensated);
                let actual_flight = (0.36 + actual_dist / 290.0).clamp(0.40, 0.98);
                Some(GrenadeThrow {
                    kind,
                    target: compensated,
                    fuse: Some(
                        (actual_flight + self.policy.frag_fuse_offset).clamp(0.35, FRAG_FUSE),
                    ),
                })
            }
            GrenadeKind::Incendiary => {
                let (epos, evel) = if let Some(e) = vis_enemy {
                    (e.pos, e.velocity)
                } else if let Some(e) = mem_enemy {
                    (e.pos, e.vel * 0.3)
                } else {
                    return None;
                };
                let dist = obs.pos.distance(epos);
                if !(68.0..=MAX_THROW_RANGE).contains(&dist) {
                    return None;
                }
                let flight_est = (0.36 + dist / 290.0).clamp(0.40, 0.98);
                let desired_land = epos + evel * (flight_est * 0.5);
                let compensated = clamp_throw_point(
                    obs.pos,
                    desired_land - self.vel_est * (0.25 * flight_est),
                    68.0,
                );
                if ally_unsafe(compensated, 80.0)
                    || ally_in_path(compensated)
                    || !Self::throw_arc_safe(obs.board, obs.pos, compensated)
                {
                    return None;
                }
                Some(GrenadeThrow {
                    kind,
                    target: compensated,
                    fuse: None,
                })
            }
        }
    }

    fn teammate_blocks_line(obs: &BotView<'_>, dir: Vec2, target_dist: f32) -> Option<f32> {
        if obs.teammates.is_empty() || dir == Vec2::ZERO {
            return None;
        }
        let mut closest_along = f32::INFINITY;
        let mut block_sign = None;
        for t in obs.teammates {
            let rel = t.pos - obs.pos;
            let along = rel.dot(dir);
            if along > 2.0 && along < target_dist - 4.0 {
                let perp = rel.perp_dot(dir);
                if perp.abs() < RADIUS * 2.15 && along < closest_along {
                    closest_along = along;
                    block_sign = Some(if perp >= 0.0 { 1.0 } else { -1.0 });
                }
            }
        }
        block_sign
    }

    fn ingest_team_msg(&mut self, msg: TeamMessage) {
        if msg.sender < MAX_SLOTS && msg.sender != self.id {
            self.known_teammates[msg.sender] = true;
            self.enemies[msg.sender].active = false;
        }
        if msg.sender == self.id {
            return;
        }
        if msg.packet.signal == TeamSignal::FocusTarget {
            self.focus_target = msg
                .packet
                .target_id
                .filter(|&tid| tid < MAX_SLOTS && !self.known_teammates[tid])
                .map(|id| (id, msg.time));
        }
        if matches!(
            msg.packet.signal,
            TeamSignal::EnemySpotted | TeamSignal::FocusTarget | TeamSignal::NeedBackup
        ) && let Some(tid) = msg.packet.target_id
            && tid < MAX_SLOTS
            && tid != self.id
            && !self.known_teammates[tid]
            && let Some(pos) = msg.packet.pos
        {
            let e = &mut self.enemies[tid];
            if !e.visible_now && msg.time >= e.last_heard {
                e.active = true;
                e.pos = pos;
                e.last_heard = msg.time;
            }
        }
        let is_for_me = msg.packet.assignee.is_none() || msg.packet.assignee == Some(self.id);
        if !is_for_me {
            return;
        }
        if msg.packet.signal == TeamSignal::LootDrop
            && let Some(pos) = msg.packet.pos
        {
            self.ally_loot_drop = Some((pos, msg.time));
            return;
        }
        if matches!(
            msg.packet.signal,
            TeamSignal::AssignFlank | TeamSignal::AssignSuppress | TeamSignal::AssignLoot
        ) && let Some(pos) = msg.packet.pos
        {
            self.active_order = Some((msg.packet.signal, pos, msg.packet.target_id, msg.time));
        }
    }

    fn try_share_spare_gear(
        &mut self,
        obs: &BotView<'_>,
        density: f32,
    ) -> Option<(Vec2, Option<BotDropAction>, Option<TeamPacket>)> {
        if obs.teammates.is_empty()
            || !obs.visible_enemies.is_empty()
            || obs.hp < 6.5
            || obs.time - self.last_share_time < 4.5
        {
            return None;
        }
        let mut spare_best: Option<(usize, f32)> = None;
        for idx in 0..SLOT_THROWABLE {
            if idx == obs.active_slot {
                continue;
            }
            if let Some(SlotEntry {
                item: SlotItem::Weapon(w),
                ..
            }) = obs.loadout_slots[idx]
            {
                let spec = weapon_spec(w);
                if !spec.is_melee && !spec.is_sidearm {
                    let sc = score_weapon_spec_with(spec, density, None, self.mode, &self.policy);
                    if spare_best.is_none_or(|(_, best)| sc > best) {
                        spare_best = Some((idx, sc));
                    }
                }
            }
        }
        let (spare_slot, spare_score) = spare_best?;
        let ally = obs
            .teammates
            .iter()
            .filter(|t| {
                let ts = score_weapon_spec_with(
                    weapon_spec(t.weapon),
                    density,
                    None,
                    self.mode,
                    &self.policy,
                );
                t.pos.distance(obs.pos) <= 155.0 && spare_score > ts + 1.5
            })
            .min_by(|a, b| {
                a.pos
                    .distance_squared(obs.pos)
                    .total_cmp(&b.pos.distance_squared(obs.pos))
            })?;
        let dist = obs.pos.distance(ally.pos);
        if dist <= 52.0 {
            let drop_pos = obs.pos + (ally.pos - obs.pos).normalize_or_zero() * 18.0;
            self.last_share_time = obs.time;
            Some((
                Vec2::ZERO,
                Some(BotDropAction::Slot(spare_slot)),
                Some(TeamPacket::order(
                    TeamSignal::LootDrop,
                    Some(ally.id),
                    Some(drop_pos),
                    None,
                )),
            ))
        } else {
            let (step, _) = self.smooth_move_toward(obs, ally.pos);
            Some((step, None, None))
        }
    }

    fn issue_squad_comms(&mut self, obs: &BotView<'_>) -> Option<TeamPacket> {
        if obs.team_state.team_size < 2 || obs.teammates.is_empty() {
            return None;
        }
        if obs.hp < 4.5
            && !obs.visible_enemies.is_empty()
            && obs.time - self.last_callout_time >= 1.1
        {
            self.last_callout_time = obs.time;
            let threat_id = obs.visible_enemies.first().map(|e| e.id);
            return Some(TeamPacket::quick(
                TeamSignal::NeedBackup,
                Some(obs.pos),
                threat_id,
            ));
        }
        if obs.time - self.last_order_sent >= 0.95
            && let Some(enemy) = obs
                .visible_enemies
                .iter()
                .filter(|e| !e.invuln)
                .min_by(|a, b| {
                    let ea = a.hp + f32::from(a.armor.tier()) * 4.0;
                    let eb = b.hp + f32::from(b.armor.tier()) * 4.0;
                    ea.total_cmp(&eb)
                })
        {
            let leader_id = obs
                .teammates
                .iter()
                .map(|t| t.id)
                .chain(std::iter::once(obs.id))
                .min()
                .unwrap_or(obs.id);
            self.last_order_sent = obs.time;
            if obs.id == leader_id {
                return Some(TeamPacket::order(
                    TeamSignal::FocusTarget,
                    None,
                    Some(enemy.pos),
                    Some(enemy.id),
                ));
            }
            if obs.time - self.last_callout_time >= 1.2 {
                self.last_callout_time = obs.time;
                return Some(TeamPacket::quick(
                    TeamSignal::EnemySpotted,
                    Some(enemy.pos),
                    Some(enemy.id),
                ));
            }
        }
        None
    }

    fn should_jump_dodge(&self, obs: &BotView<'_>) -> Option<Vec2> {
        if obs.lift > 0.0 || obs.jump_cooldown > 0.0 {
            return None;
        }
        let body_center = obs.pos - Vec2::Y * 12.0;
        for shot in obs.incoming_shots {
            if shot.height > LOW_COVER_CLEAR_H {
                continue;
            }
            let to_self = body_center - (shot.pos - Vec2::Y * shot.height);
            let along = to_self.dot(shot.dir);
            if along < 0.0 || along > shot.speed * self.policy.jump_dodge_window {
                continue;
            }
            let perp = to_self.perp_dot(shot.dir).abs();
            if perp <= self.policy.jump_dodge_perp {
                let side = vec2(-shot.dir.y, shot.dir.x);
                let sign = if to_self.dot(side) >= 0.0 { 1.0 } else { -1.0 };
                let cand = (side * sign).normalize_or_zero();
                if !obs.board.blocked(obs.pos + cand * 8.0, RADIUS) {
                    return Some(cand);
                }
                return Some((-cand).normalize_or_zero());
            }
        }
        None
    }

    fn avoid_hazards(&self, obs: &BotView<'_>) -> Option<(Vec2, bool)> {
        let mut threat: Option<Vec2> = None;
        let mut in_fire_core = false;
        for g in obs.grenade_threats {
            if g.fuse <= 2.1 && obs.pos.distance(g.pos) < g.radius + 22.0 {
                threat = Some(g.pos);
                break;
            }
        }
        if threat.is_none() {
            for f in obs.fire_hazards {
                let d = obs.pos.distance(f.pos);
                if d < f.radius + 12.0 {
                    threat = Some(f.pos);
                    in_fire_core = d < f.radius;
                    break;
                }
            }
        }
        let hazard = threat?;
        let mut best_dir = (obs.pos - hazard).normalize_or_zero();
        let mut best_score = f32::NEG_INFINITY;
        for d in EIGHT_DIRS {
            let dir = d.as_vec2().normalize_or_zero();
            if dir == Vec2::ZERO {
                continue;
            }
            let probe = obs.board.move_body(obs.pos, dir * 24.0);
            if probe.distance_squared(obs.pos) < 30.0 {
                continue;
            }
            let mut score = probe.distance(hazard);
            for f in obs.fire_hazards {
                if probe.distance(f.pos) < f.radius + 6.0 {
                    score -= 100.0;
                }
            }
            for g in obs.grenade_threats {
                if probe.distance(g.pos) < g.radius + 8.0 {
                    score -= 80.0;
                }
            }
            if score > best_score {
                best_score = score;
                best_dir = dir;
            }
        }
        let jump = in_fire_core && obs.lift <= 0.0 && obs.jump_cooldown <= 0.0;
        Some((best_dir, jump))
    }

    fn low_cover_between(board: &Board, from: Vec2, to: Vec2) -> Option<IVec2> {
        let dist = from.distance(to);
        let dir = (to - from).normalize_or_zero();
        if dist < 8.0 || dir == Vec2::ZERO {
            return None;
        }
        let (_, hit) = board.clearance_with_hit(from, dir, dist, GRIP_H);
        let tile = hit?;
        let kind = board.cell_kind(tile);
        if matches!(kind, CellKind::StoneLow | CellKind::WoodLow) {
            let (open_jump, _) = board.clearance_with_hit(from, dir, dist, LOW_COVER_CLEAR_H + 2.0);
            if open_jump + 1.0 >= dist {
                return Some(tile);
            }
        }
        None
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

    fn preferred_engage_band(&self, obs: &BotView<'_>, e: &VisibleEnemy) -> (f32, f32) {
        let spec = weapon_spec(obs.weapon_kind);
        if spec.is_melee {
            if obs.weapon_class == WeaponClass::Spear && obs.throw_ready {
                return (85.0, 145.0);
            }
            return (14.0, (spec.range - 2.0).max(20.0));
        }
        let espec = weapon_spec(e.weapon);
        let enemy_is_cqc = espec.pellets > 1 || espec.is_melee;

        let (auto_min_r, auto_max_r): (f32, f32) = match self.mode {
            HydrogenMode::Elim => (92.0, 140.0),
            HydrogenMode::Loot => (54.0, (spec.range * 0.30).clamp(96.0, 120.0)),
            HydrogenMode::Loadout => (34.0, (spec.range * 0.30).clamp(96.0, 120.0)),
        };
        let (mut min_r, mut max_r) = if spec.pellets > 1 {
            (28.0, 86.0)
        } else if spec.range >= 550.0 {
            (110.0, 225.0)
        } else if spec.is_automatic {
            if enemy_is_cqc {
                (88.0, 128.0)
            } else if espec.range >= 550.0 {
                (auto_min_r.min(48.0), 96.0)
            } else {
                (auto_min_r, auto_max_r)
            }
        } else {
            let ideal = (spec.range * 0.28).clamp(56.0, 112.0);
            ((ideal - 22.0).max(22.0), (ideal + 20.0).min(obs.range - 12.0))
        };

        if enemy_is_cqc && spec.range > 200.0 {
            min_r = min_r.max(88.0);
            max_r = max_r.max(122.0);
        }
        let finish_hp = if self.mode == HydrogenMode::Elim { 3.5 } else { 4.5 };
        if e.hp <= finish_hp && !spec.is_melee && !enemy_is_cqc {
            max_r = max_r.min(if self.mode == HydrogenMode::Elim { 95.0 } else { 84.0 });
        }
        max_r = max_r.min((obs.range - 12.0).max(min_r + 8.0));
        (min_r, max_r)
    }

    fn corner_look_dir(&self, obs: &BotView<'_>, move_dir: Vec2) -> Vec2 {
        let base = if move_dir.length_squared() > 0.01 {
            move_dir.normalize()
        } else {
            obs.facing
        };
        let mut best_dir = base;
        let mut best_score = ray_distance(obs.board, obs.pos, base, false);
        for off in [-0.55f32, 0.55, -0.95, 0.95] {
            let probe = base.rotate(Vec2::from_angle(off));
            let reach = ray_distance(obs.board, obs.pos, probe, false);
            let sample = cell(obs.pos + probe * reach.min(85.0));
            let unseen =
                if obs.board.in_bounds(sample) && obs.time - self.explored_at[index(sample)] > 3.5 {
                    26.0
                } else {
                    0.0
                };
            if reach + unseen > best_score + 14.0 {
                best_score = reach + unseen;
                best_dir = probe;
            }
        }
        best_dir
    }

    fn pick_hunt_goal(&self, obs: &BotView<'_>) -> Option<(usize, &EnemyMem)> {
        let anti_stall = obs.time - obs.last_damage > 12.0;
        let elim_cautious =
            self.mode == HydrogenMode::Elim && obs.standing.alive_fighters >= 3 && !anti_stall;
        let mut best: Option<(f32, usize, &EnemyMem)> = None;
        for (id, e) in self.enemies.iter().enumerate() {
            if id == obs.id || self.known_teammates[id] || !e.active || e.visible_now {
                continue;
            }
            let age = (obs.time - e.last_seen.max(e.last_heard)).max(0.0);
            let dist = obs.pos.distance(e.pos);
            let reloading_now = e.reloading_until > obs.time;
            let low_hp = e.hp <= 6.0 && obs.time - e.last_seen < 5.0;

            if elim_cautious {
                if dist > self.policy.elim_hunt_max_dist && !low_hp {
                    continue;
                }
                if obs.hp < 8.5 && !low_hp && !reloading_now {
                    continue;
                }
            }

            let mut score = -age * 14.0 - dist * 0.25;
            if reloading_now {
                score += 60.0;
            }
            if low_hp {
                score += 50.0;
            }
            let firefight_near = self.enemies.iter().enumerate().any(|(oid, oe)| {
                oid != id
                    && oid != obs.id
                    && oe.active
                    && (obs.time - oe.last_shot_heard) < 3.0
                    && oe.pos.distance(e.pos) < 180.0
            });
            if firefight_near {
                let weight = if self.mode == HydrogenMode::Elim {
                    if obs.hp >= 9.0 { 25.0 } else { -20.0 }
                } else {
                    40.0 * self.policy.aggro_hunt_bias
                };
                score += weight;
            }
            if best.is_none_or(|(bs, _, _)| score > bs) {
                best = Some((score, id, e));
            }
        }
        best.map(|(_, id, e)| (id, e))
    }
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

fn nearest_floor_tile(board: &Board, target: IVec2) -> Option<IVec2> {
    let side = board.side() as i32;
    let mut best: Option<(i32, IVec2)> = None;
    for y in 0..side {
        for x in 0..side {
            let t = ivec2(x, y);
            if !board.wall(t) {
                let d = (t - target).abs().element_sum();
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, t));
                }
            }
        }
    }
    best.map(|(_, t)| t)
}

impl BotController for HydrogenBot {
    fn sdk_version(&self) -> u32 {
        SDK_VERSION
    }

    fn name(&self) -> &'static str {
        match self.mode {
            HydrogenMode::Elim => "Antigravity-Gemini4Hydrogen/elim",
            HydrogenMode::Loot => "Antigravity-Gemini4Hydrogen/loot",
            HydrogenMode::Loadout => "Antigravity-Gemini4Hydrogen/loadout",
        }
    }

    fn choose_initial_weapon(
        &self,
        board: &Board,
        _mode: MatchMode,
        available: &[WeaponKind],
        fallback: WeaponKind,
    ) -> WeaponKind {
        self.best_weapon_for_board(board, available, fallback)
    }

    fn choose_initial_throwable(&self, _board: &Board, mode: MatchMode) -> Option<GrenadeKind> {
        match mode {
            MatchMode::Elimination => Some(self.elim_throwable),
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
        let weapons = skirmish_weapons();
        self.best_weapon_for_board(board, &weapons, fallback)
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
        let has_firearm = unlocked.iter().any(|&w| !weapon_spec(w).is_melee);
        unlocked
            .iter()
            .copied()
            .filter(|&w| !has_firearm || !weapon_spec(w).is_melee)
            .max_by(|&a, &b| {
                let score_tdm = |w: WeaponKind| {
                    let s = weapon_spec(w);
                    let base =
                        score_weapon_spec_with(s, density, None, self.mode, &self.policy);
                    let dup_count = teammate_weapons
                        .iter()
                        .filter(|&&tw| weapon_class(tw) == s.class)
                        .count();
                    let div_bonus = if dup_count == 0 {
                        1.4
                    } else {
                        -(dup_count as f32) * 0.8
                    };
                    base + div_bonus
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
        if board.density() >= 32 && !self.id.is_multiple_of(2) {
            GrenadeKind::Incendiary
        } else {
            GrenadeKind::Frag
        }
    }

    fn choose_shop_purchases(
        &mut self,
        board: &Board,
        shop: ShopSnapshot,
    ) -> Option<Vec<ShopItem>> {
        let mut gold = shop.gold;
        let mut buys = Vec::new();
        let mut cur_weapon = shop.owned_weapon;
        let density = board.density() as f32 / 100.0;

        let cur_spec = weapon_spec(cur_weapon);
        if cur_spec.is_sidearm || cur_spec.is_melee {
            let best_gun = available_weapon_specs()
                .into_iter()
                .filter(|s| !s.is_sidearm && !s.is_melee)
                .filter_map(|s| {
                    let p = shop_price(ShopItem::Weapon(s.kind));
                    (p > 0 && p <= gold).then(|| {
                        (
                            score_weapon_spec_with(s, density, None, self.mode, &self.policy),
                            p,
                            s.kind,
                        )
                    })
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((_, price, kind)) = best_gun {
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
        let map_center = side * 0.5;
        let max_dist = (map_center * std::f32::consts::SQRT_2).max(1.0);
        let spec = weapon_spec(weapon);

        let mut best_idx = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, &tile) in spawn_points.iter().enumerate() {
            let mut cover = 0i32;
            let mut exits = 0i32;
            for d in FOUR_DIRS {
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
                    let n = tile + ivec2(dx, dy);
                    if matches!(
                        board.cell_kind(n),
                        CellKind::StoneHigh
                            | CellKind::StoneLow
                            | CellKind::WoodHigh
                            | CellKind::WoodLow
                    ) {
                        cover += 1;
                    }
                }
            }
            let dist_frac =
                (vec2(tile.x as f32 + 0.5 - map_center, tile.y as f32 + 0.5 - map_center)
                    .length()
                    / max_dist)
                    .clamp(0.0, 1.0);
            let range_pref = if spec.range >= 500.0 {
                dist_frac * 2.2
            } else if spec.pellets > 1 || spec.range < 340.0 {
                (1.0 - dist_frac) * 1.8
            } else {
                (1.0 - (dist_frac - 0.5).abs() * 2.0) * 1.4
            };
            let mut ally_score = 0.0f32;
            for &ac in ally_choices {
                if ac == idx {
                    ally_score -= 3.5;
                } else if let Some(&at) = spawn_points.get(ac) {
                    let td = tile.as_vec2().distance(at.as_vec2());
                    if (2.0..=8.0).contains(&td) {
                        ally_score += 4.5;
                    } else if td <= 14.0 {
                        ally_score += 2.2;
                    } else {
                        ally_score -= (td - 14.0) * 0.15;
                    }
                }
            }
            let score =
                (cover as f32).min(4.0) * 0.9 + (exits as f32) * 0.4 + range_pref + ally_score;
            if score > best_score {
                best_score = score;
                best_idx = idx;
            }
        }
        best_idx
    }

    fn on_team_message(&mut self, msg: TeamMessage) {
        self.ingest_team_msg(msg);
    }

    fn on_sound(&mut self, level: Level, self_pos: Vec2, event: SoundEvent, time: f32) {
        let max_dist = event.loudness.max(0.0) * skill_profile(level).hearing_mult;
        if max_dist <= 0.0 || self_pos.distance(event.pos) >= max_dist {
            return;
        }
        if event.kind == SoundKind::Crate {
            if event.source.is_none() {
                // Newly spawned unopened crate!
                self.last_crate_heard = Some((event.pos, time));
            } else if let Some(src) = event.source
                && src < MAX_SLOTS
                && src != self.id
                && !self.known_teammates[src]
            {
                // Rival opened a crate here: clear old crate hint nearby and track the rival!
                if let Some((cp, _)) = self.last_crate_heard
                    && cp.distance(event.pos) < 36.0
                {
                    self.last_crate_heard = None;
                }
                let e = &mut self.enemies[src];
                if !e.visible_now {
                    e.active = true;
                    e.pos = event.pos;
                    e.last_heard = time;
                }
            }
            return;
        }
        let Some(src) = event.source else {
            return;
        };
        if src >= MAX_SLOTS || src == self.id || self.known_teammates[src] {
            return;
        }
        let e = &mut self.enemies[src];
        if event.kind == SoundKind::Reload {
            e.reloading_until = time + 1.5;
        }
        if matches!(
            event.kind,
            SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Bolt | SoundKind::Explosion
        ) {
            e.last_shot_heard = time;
        }
        if e.visible_now {
            return;
        }
        e.active = true;
        e.pos = event.pos;
        e.last_heard = time;
    }

    fn on_hit(&mut self, from_dir: Vec2, time: f32) {
        if let Some(d) = from_dir.try_normalize() {
            self.hit_alert = Some((d, time));
        }
    }

    fn on_kill_event(
        &mut self,
        self_id: usize,
        killer: usize,
        victim: usize,
        _killer_weapon: WeaponKind,
    ) {
        if killer < MAX_SLOTS && killer != self_id && victim == self_id {
            self.rivals[killer].kills_on_me = self.rivals[killer].kills_on_me.saturating_add(1);
        }
        if victim < MAX_SLOTS {
            self.enemies[victim].active = false;
            self.enemies[victim].visible_now = false;
        }
    }

    fn on_respawn(&mut self, spawn: Vec2) {
        self.enemies = [EnemyMem::default(); MAX_SLOTS];
        self.last_crate_heard = None;
        self.hit_alert = None;
        self.incoming_alert = None;
        self.tactic = BotTactic::Explore;
        self.retreat_tile = None;
        self.target_id = None;
        self.explore_goal = None;
        self.prev_pos = spawn;
        self.vel_est = Vec2::ZERO;
        self.stuck_ticks = 0;
        self.unstuck_until = -100.0;
        self.swap_cooldown = 0.0;
        self.last_sweep = -10.0;
        self.active_order = None;
        self.ally_loot_drop = None;
        self.focus_target = None;
        self.last_order_sent = -10.0;
        self.last_share_time = -10.0;
        self.last_callout_time = -10.0;
        self.cached_self_cell = ivec2(-1, -1);
        self.cached_goal_cell = ivec2(-1, -1);
        self.explored_at.fill(-100.0);
        let t = cell(spawn);
        if t.x >= 0 && t.y >= 0 && (t.x as usize) < SIDE && (t.y as usize) < SIDE {
            self.explored_at[index(t)] = 0.0;
        }
    }

    fn drive(&mut self, obs: &BotView<'_>) -> BotInput {
        let dt = obs.dt.max(1e-4);
        self.vel_est = (obs.pos - self.prev_pos) / dt;
        let moved_dist = obs.pos.distance(self.prev_pos);
        self.prev_pos = obs.pos;

        self.swap_cooldown = (self.swap_cooldown - dt).max(0.0);
        self.strafe_timer -= dt;
        let just_hurt = obs.last_hurt > self.last_hurt_seen && obs.time - obs.last_hurt < 0.08;
        if just_hurt {
            self.last_hurt_seen = obs.last_hurt;
        }
        if self.strafe_timer <= 0.0 || just_hurt {
            self.strafe_dir *= -1.0;
            self.strafe_step = self.strafe_step.wrapping_add(1);
            let jitter = [0.21, 0.33, 0.26, 0.37][self.strafe_step as usize % 4];
            self.strafe_timer = jitter;
        }
        self.scan_timer -= dt;
        self.scout_timer = (self.scout_timer - dt).max(0.0);
        self.scout_cooldown = (self.scout_cooldown - dt).max(0.0);

        self.sweep_vision(obs);
        self.update_beliefs(obs);
        for &msg in obs.team_messages {
            self.ingest_team_msg(msg);
        }
        if let Some((_, ft_t)) = self.focus_target
            && obs.time - ft_t > 3.5
        {
            self.focus_target = None;
        }

        let density = obs.board.density() as f32 / 100.0;
        let cur_spec = weapon_spec(obs.weapon_kind);
        let mut input = BotInput::default();

        let near_good_drop = obs.visible_drops.iter().any(|d| {
            obs.pos.distance(d.pos) <= INTERACT_RADIUS && self.is_drop_upgrade(obs, d, density).0
        });
        let near_useful_crate = obs.is_loot_mode
            && self.want_crate(obs)
            && obs
                .visible_crates
                .iter()
                .any(|c| obs.pos.distance(c.pos) <= INTERACT_RADIUS);
        if near_good_drop || near_useful_crate {
            input.interact = true;
        }

        if let Some(slot_idx) = self.pick_switch_slot(obs, density) {
            input.switch_slot = Some(slot_idx);
            self.swap_cooldown = 0.45;
        }

        if let Some(throw_req) = self.try_tactical_throw(obs) {
            input.throw_grenade = Some(throw_req);
        }

        let focus_id = self.focus_target.map(|(id, _)| id);
        let visible_target = obs.visible_enemies.iter().min_by(|a, b| {
            let key = |e: &&VisibleEnemy| {
                let d = obs.pos.distance(e.pos);
                let eff_hp = e.hp + f32::from(e.armor.tier()) * 4.5
                    - if e.reloading { 2.0 } else { 0.0 }
                    - if focus_id == Some(e.id) { 1.5 } else { 0.0 };
                let hp_bucket: u8 = if eff_hp <= 3.0 {
                    0
                } else if eff_hp <= 5.8 {
                    1
                } else if eff_hp <= 8.5 {
                    2
                } else {
                    3
                };
                let sticky = self.target_id == Some(e.id);
                (e.invuln, hp_bucket, !sticky, d)
            };
            let ka = key(a);
            let kb = key(b);
            ka.0.cmp(&kb.0)
                .then_with(|| ka.1.cmp(&kb.1))
                .then_with(|| ka.2.cmp(&kb.2))
                .then_with(|| ka.3.total_cmp(&kb.3))
        });

        let hunt_mem = self.pick_hunt_goal(obs).map(|(id, e)| (id, *e));
        let loot_goal = self.best_loot_goal(obs, density);

        let threat_pos_opt = visible_target
            .map(|e| e.pos)
            .or_else(|| hunt_mem.map(|(_, e)| e.pos));

        let retreat_hp = match self.mode {
            HydrogenMode::Elim => self.policy.elim_retreat_hp,
            HydrogenMode::Loot => self.policy.loot_retreat_hp,
            HydrogenMode::Loadout => self.policy.loadout_retreat_hp,
        };
        let outnumbered = self.mode == HydrogenMode::Elim
            && obs.visible_enemies.len() >= 2
            && obs.hp < 9.5
            && visible_target.is_none_or(|e| e.hp > 3.2);
        let losing_trade = visible_target
            .is_some_and(|e| !e.invuln && obs.hp <= 7.8 && e.hp > obs.hp + 1.8);
        let target_killable = visible_target.is_some_and(|e| {
            !e.invuln
                && obs.pos.distance(e.pos) <= obs.range * 0.85
                && match self.mode {
                    HydrogenMode::Loot => e.hp <= 2.6,
                    HydrogenMode::Elim => e.hp <= 3.8,
                    HydrogenMode::Loadout => e.hp <= 4.4 || e.hp <= obs.hp + 0.8,
                }
        });
        let elim_hard_low = if self.mode == HydrogenMode::Elim && visible_target.is_some() {
            obs.hp <= 5.4
        } else {
            obs.hp <= retreat_hp
        };
        let critical_hp = (elim_hard_low
            || (self.mode == HydrogenMode::Elim && (losing_trade || outnumbered)))
            && !target_killable
            && !cur_spec.is_melee;

        if self.tactic == BotTactic::Retreat {
            let expired = obs.time - self.retreat_started > 7.0;
            let healed = obs.hp >= 9.4
                || (obs.hp >= 7.8 && obs.time - obs.last_hurt >= REGEN_WAIT + 2.0);
            let can_finish = visible_target.is_some_and(|e| {
                !e.invuln
                    && obs.pos.distance(e.pos) <= obs.range * 0.9
                    && match self.mode {
                        HydrogenMode::Loot => e.hp <= 2.4,
                        HydrogenMode::Elim => e.hp <= 3.0,
                        HydrogenMode::Loadout => e.hp <= 3.8 || e.hp <= obs.hp + 0.5,
                    }
            });
            if healed || expired || can_finish {
                self.tactic = BotTactic::Explore;
                self.retreat_tile = None;
                self.retreat_cooldown_until = obs.time
                    + if self.mode == HydrogenMode::Elim {
                        2.8
                    } else {
                        14.0
                    };
            }
        } else if critical_hp
            && obs.time >= self.retreat_cooldown_until
            && obs.invuln_timer <= 0.0
            && let Some(tp) = threat_pos_opt
            && let Some(tile) = self.pick_retreat_tile(obs, tp)
        {
            self.tactic = BotTactic::Retreat;
            self.retreat_started = obs.time;
            self.retreat_tile = Some(tile);
        }

        if self.tactic != BotTactic::Retreat {
            let hunt_urgent = hunt_mem.is_some_and(|(_, mem)| {
                !cur_spec.is_melee
                    && obs.pos.distance(mem.pos) < 120.0
                    && (mem.reloading_until > obs.time || (mem.hp <= 5.5 && obs.time - mem.last_seen < 3.5))
            });
            let urgent_loot = loot_goal.is_some_and(|(gp, score)| {
                (cur_spec.is_melee
                    && visible_target.is_none_or(|e| {
                        obs.invuln_timer > 0.45
                            || obs.pos.distance(e.pos) > obs.pos.distance(gp) * 0.85
                    }))
                    || (cur_spec.is_sidearm
                        && obs.pos.distance(gp) < 75.0
                        && visible_target.is_none_or(|e| obs.pos.distance(e.pos) > 135.0))
                    || (visible_target.is_none() && !hunt_urgent && score > 30.0)
            });

            if urgent_loot {
                self.tactic = BotTactic::Loot;
            } else if let Some(e) = visible_target {
                self.tactic = BotTactic::Engage;
                self.target_id = Some(e.id);
            } else if let Some((id, _)) = hunt_mem {
                self.tactic = BotTactic::Hunt;
                self.target_id = Some(id);
            } else if loot_goal.is_some() {
                self.tactic = BotTactic::Loot;
            } else {
                self.tactic = BotTactic::Explore;
                self.target_id = None;
            }
        }

        let jump_dodge = self.should_jump_dodge(obs);

        match self.tactic {
            BotTactic::Retreat => {
                let tile = self.retreat_tile.unwrap_or_else(|| cell(obs.pos));
                let goal = center(tile);
                let dist_goal = obs.pos.distance(goal);
                if dist_goal > 6.0 {
                    let (step, _) = self.smooth_move_toward(obs, goal);
                    input.movement = step;
                    input.run = dist_goal > 10.0;
                }
                if let Some(dodge) = jump_dodge {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                }
                if let Some(e) = visible_target {
                    let dir = (e.pos - obs.pos).normalize_or_zero();
                    let edist = obs.pos.distance(e.pos);
                    input.aim = dir;
                    if !e.invuln
                        && has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0)
                        && edist <= obs.range
                        && obs.next_trigger <= 0.0
                        && Self::teammate_blocks_line(obs, dir, edist).is_none()
                    {
                        input.held = true;
                        input.pressed = true;
                    }
                } else {
                    input.aim = if dist_goal <= 16.0
                        && let Some(tp) = threat_pos_opt
                    {
                        (tp - obs.pos).normalize_or_zero()
                    } else if input.movement.length_squared() > 0.01 {
                        input.movement
                    } else {
                        obs.facing
                    };
                    if let Some((ammo, cap)) = obs.ammo
                        && ammo < cap
                    {
                        input.reload = true;
                    }
                }
            }
            BotTactic::Loot => {
                let (goal, _) = loot_goal.unwrap_or((obs.pos, 0.0));
                let dist = obs.pos.distance(goal);
                if dist <= INTERACT_RADIUS {
                    input.interact = true;
                }
                let (step, _) = self.smooth_move_toward(obs, goal);
                input.movement = if dist > 5.0 { step } else { Vec2::ZERO };
                input.run = dist > 14.0;
                if let Some(dodge) = jump_dodge {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                }
                if let Some(e) = visible_target {
                    let dir = (e.pos - obs.pos).normalize_or_zero();
                    let edist = obs.pos.distance(e.pos);
                    input.aim = dir;
                    if !cur_spec.is_melee
                        && !e.invuln
                        && has_los(obs.board, obs.pos, e.pos, obs.lift > 0.0)
                        && edist <= obs.range
                        && obs.next_trigger <= 0.0
                        && Self::teammate_blocks_line(obs, dir, edist).is_none()
                    {
                        input.held = true;
                        input.pressed = true;
                    }
                } else {
                    input.aim = if dist > 16.0 {
                        self.corner_look_dir(obs, step)
                    } else {
                        (goal - obs.pos).normalize_or_zero()
                    };
                }
            }
            BotTactic::Engage => {
                let e = visible_target.expect("visible target in Engage");
                let to_e = e.pos - obs.pos;
                let dist = to_e.length();
                let dir_e = to_e.normalize_or_zero();
                let side = vec2(-dir_e.y, dir_e.x);

                let clear_los = has_los(obs.board, obs.pos, e.pos, false);
                let low_cover = (!clear_los)
                    .then(|| Self::low_cover_between(obs.board, obs.pos, e.pos))
                    .flatten();
                let wood_cover = !clear_los && Self::destructible_between(obs.board, obs.pos, e.pos);

                if let Some(dodge) = jump_dodge {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                } else if (low_cover.is_some()
                    || (self.rivals[e.id].jump_rate > 0.25 && e.lift > 6.0 && clear_los)
                    || (e.aiming
                        && clear_los
                        && weapon_spec(e.weapon).damage_per_shot >= 10.0))
                    && obs.lift <= 0.0
                    && obs.jump_cooldown <= 0.0
                    && dist <= obs.range
                    && obs.next_trigger <= 0.14
                    && !obs.reloading
                    && !obs.cycling
                {
                    input.jump = true;
                }

                let jumping_clear = obs.lift > LOW_COVER_CLEAR_H - GRIP_H + 0.2;
                let (min_r, max_r) = self.preferred_engage_band(obs, e);

                let need_cover = obs.ammo.is_some_and(|(a, _)| a == 0)
                    || (obs.reloading && obs.ammo.is_some_and(|(a, _)| a <= 1))
                    || (obs.cycling && cur_spec.fire_interval >= 0.55 && e.hp > 4.0)
                    || (e.invuln && dist < 120.0);

                let hold_spawn_shield = obs.invuln_timer > 0.45
                    && dist > if self.mode == HydrogenMode::Loot { 118.0 } else { 160.0 }
                    && !e.invuln
                    && !cur_spec.is_melee
                    && e.hp > 4.5;

                if input.jump && jump_dodge.is_some() {
                } else if hold_spawn_shield {
                    let (step, _) = self.smooth_move_toward(obs, e.pos);
                    input.movement = step;
                    input.run = true;
                } else if need_cover && let Some(duck) = self.find_adjacent_cover_step(obs, e.pos)
                {
                    input.movement = duck;
                    input.run = true;
                } else if e.invuln {
                    if dist < 110.0 {
                        input.movement =
                            (-dir_e + side * self.strafe_dir * 0.4).normalize_or_zero();
                        input.run = true;
                    } else {
                        input.movement = side * self.strafe_dir * 0.7;
                    }
                } else if !clear_los && low_cover.is_none() && !wood_cover {
                    let (step, straight) = self.smooth_move_toward(obs, e.pos);
                    input.movement = step;
                    input.run = straight || dist > obs.range * 0.75;
                } else if cur_spec.is_melee {
                    if obs.weapon_class == WeaponClass::Spear
                        && obs.throw_ready
                        && dist > 78.0
                        && dist < 185.0
                    {
                        input.melee_throw = true;
                        input.movement = side * self.strafe_dir * 0.6;
                    } else if dist > 20.0 {
                        input.movement =
                            (dir_e + side * self.strafe_dir * 0.28).normalize_or_zero();
                        input.run = true;
                    } else {
                        input.movement = side * self.strafe_dir;
                        input.run = true;
                    }
                } else if dist > max_r {
                    let (step, straight) = self.smooth_move_toward(obs, e.pos);
                    input.movement = (step + side * self.strafe_dir * 0.25).normalize_or_zero();
                    input.run = straight && dist > max_r + 16.0;
                } else if dist < min_r {
                    let back = (-dir_e + side * self.strafe_dir * 0.55).normalize_or_zero();
                    if !obs.board.blocked(obs.pos + back * 8.0, RADIUS) {
                        input.movement = back;
                        input.run = dist < min_r - 12.0;
                    } else {
                        input.movement = side * self.strafe_dir;
                    }
                } else {
                    // Wall-aware strafe: bounce off corridor walls instead of grinding into them.
                    let s_vec = side * self.strafe_dir;
                    if obs.board.blocked(obs.pos + s_vec * 8.0, RADIUS)
                        && !obs.board.blocked(obs.pos - s_vec * 8.0, RADIUS)
                    {
                        self.strafe_dir *= -1.0;
                    }
                    input.movement = side * self.strafe_dir;
                    if dist <= self.policy.hipfire_run_dist && cur_spec.is_automatic {
                        input.run = true;
                    }
                }

                let proj_speed = if cur_spec.is_melee && input.melee_throw {
                    300.0
                } else {
                    cur_spec.projectile_speed.max(150.0)
                };
                let intercept_t = (dist / proj_speed).min(0.42);
                let mut aim_point = e.pos + e.velocity * intercept_t;
                if obs.board.wall(cell(aim_point)) {
                    aim_point = e.pos;
                }
                let open_l = has_los(obs.board, obs.pos, e.pos + side * RADIUS, jumping_clear);
                let open_r = has_los(obs.board, obs.pos, e.pos - side * RADIUS, jumping_clear);
                if open_l != open_r {
                    aim_point += side * if open_l { 1.4 } else { -1.4 };
                }
                let desired_dir = (aim_point - obs.pos).normalize_or_zero();
                input.aim = if desired_dir != Vec2::ZERO {
                    desired_dir
                } else {
                    obs.facing
                };

                let is_sniper_like =
                    !cur_spec.is_automatic && cur_spec.range >= 500.0 && !cur_spec.is_melee;
                let aim_time = obs.settings.map_or(0.12, |s| s[Field::AimTime]);
                let slow_cycle_sprint = !cur_spec.is_melee
                    && cur_spec.fire_interval >= 0.35
                    && obs.next_trigger > aim_time + 0.06;
                if slow_cycle_sprint && !need_cover && !hold_spawn_shield {
                    input.run = true;
                }
                let want_ads = if cur_spec.is_melee || input.run || hold_spawn_shield || slow_cycle_sprint {
                    false
                } else if is_sniper_like {
                    obs.next_trigger <= aim_time + 0.06 || dist > 110.0
                } else {
                    dist > self.policy.ads_dist(self.mode).max(205.0)
                };
                input.ads = want_ads;
                if input.ads {
                    input.run = false;
                }

                let ads_ok = if jumping_clear || cur_spec.is_melee || cur_spec.pellets > 1 {
                    true
                } else if is_sniper_like {
                    obs.aim_ready || dist < 68.0
                } else if dist > 170.0 {
                    obs.aim_ready || cur_spec.is_automatic
                } else {
                    true
                };

                let eff_range = if cur_spec.pellets > 1 {
                    (obs.range * 0.65).max(155.0)
                } else {
                    obs.range
                };

                let los_clear = clear_los || wood_cover || (low_cover.is_some() && jumping_clear);
                let air_dodge_skip = !jumping_clear
                    && e.lift > 9.0
                    && !cur_spec.is_melee
                    && !cur_spec.is_automatic
                    && cur_spec.pellets == 1;
                let barrel_blocked = cur_spec.pellets > 1
                    && ray_distance(obs.board, obs.pos, input.aim, jumping_clear) < 16.0;
                let ally_block_sign = Self::teammate_blocks_line(obs, input.aim, dist);
                if let Some(block_sign) = ally_block_sign
                    && !input.jump
                {
                    let dodge_side = -side * block_sign;
                    input.movement = if !obs.board.blocked(obs.pos + dodge_side * 8.0, RADIUS) {
                        dodge_side
                    } else {
                        -dodge_side
                    };
                    input.run = false;
                }

                let can_fire = !e.invuln
                    && !hold_spawn_shield
                    && !barrel_blocked
                    && ally_block_sign.is_none()
                    && ads_ok
                    && los_clear
                    && dist <= eff_range
                    && !air_dodge_skip
                    && obs.next_trigger <= 0.0;

                if cur_spec.is_melee && input.melee_throw {
                    if !e.invuln && obs.throw_charge >= 0.72 && los_clear && dist <= 220.0 {
                        input.held = true;
                        input.pressed = true;
                    }
                } else if can_fire {
                    if !cur_spec.is_automatic
                        && cur_spec.pellets == 1
                        && dist > self.policy.stop_shoot_dist(self.mode)
                        && !input.jump
                        && obs.lift <= 0.0
                        && !cur_spec.is_melee
                    {
                        input.movement = Vec2::ZERO;
                        input.run = false;
                        input.ads = true;
                    }
                    input.held = true;
                    input.pressed = true;
                }

                if let Some((ammo, cap)) = obs.ammo {
                    input.reload =
                        ammo == 0 || (!clear_los && ammo * 2 < cap && !obs.reloading);
                }
            }
            BotTactic::Hunt => {
                let (_, mem) = hunt_mem.expect("hunt_mem in Hunt");
                let dist_goal = obs.pos.distance(mem.pos);
                let (step, straight) = self.smooth_move_toward(obs, mem.pos);
                input.movement = step;

                let almost_regen = obs.hp < 6.8
                    && (obs.time - obs.last_hurt) >= 3.2
                    && (obs.time - obs.last_hurt) < 6.2;
                let stealth_close = (self.mode == HydrogenMode::Elim
                    && dist_goal < 115.0
                    && obs.time - mem.last_seen > 1.8
                    && mem.reloading_until <= obs.time)
                    || (almost_regen && mem.hp > 5.0);
                input.run = !stealth_close
                    && (straight
                        || mem.reloading_until > obs.time
                        || self.mode != HydrogenMode::Elim);

                if let Some(dodge) = jump_dodge {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                }

                let look = if has_los(obs.board, obs.pos, mem.pos, false) || dist_goal < 150.0 {
                    (mem.pos - obs.pos).normalize_or_zero()
                } else {
                    self.corner_look_dir(obs, step)
                };
                input.aim = look;

                if obs.aim_look > 20.0
                    && mem.reloading_until <= obs.time
                    && self.scout_cooldown <= 0.0
                    && self.scout_timer <= 0.0
                    && dist_goal > 125.0
                {
                    self.scout_timer = 0.65;
                    self.scout_cooldown = 1.5;
                }
                if self.scout_timer > 0.0 && obs.aim_look > 20.0 {
                    input.ads = true;
                    input.movement = Vec2::ZERO;
                    input.run = false;
                }
                if let Some((ammo, cap)) = obs.ammo {
                    input.reload = ammo == 0 || (dist_goal > 95.0 && ammo * 2 < cap);
                }
            }
            BotTactic::Explore => {
                let alert_look = self
                    .hit_alert
                    .filter(|(_, t)| obs.time - *t < 1.8)
                    .map(|(d, _)| d)
                    .or_else(|| {
                        self.incoming_alert
                            .filter(|(_, t)| obs.time - *t < 1.2)
                            .map(|(d, _)| d)
                    });

                let goal_tile = self.pick_explore_tile(obs);
                let goal = center(goal_tile);
                let (step, straight) = self.smooth_move_toward(obs, goal);
                input.movement = step;
                let quiet_elim = self.mode == HydrogenMode::Elim
                    && obs.standing.alive_fighters >= 3
                    && self.policy.elim_stealth_walk > 0.5
                    && obs.time - obs.last_damage < 11.0;
                input.run = !quiet_elim && (straight || obs.pos.distance(goal) > 48.0);

                if let Some(dodge) = jump_dodge {
                    input.jump = true;
                    input.movement = dodge;
                    input.run = true;
                }

                input.aim = if let Some(ad) = alert_look {
                    ad
                } else if self.scan_timer <= 0.0 {
                    if self.scan_timer <= -0.14 {
                        self.scan_timer = 1.6;
                    }
                    if step != Vec2::ZERO { -step } else { -obs.facing }
                } else {
                    self.corner_look_dir(obs, step)
                };

                if let Some((ammo, cap)) = obs.ammo {
                    input.reload = ammo == 0 || ammo * 2 < cap;
                }
            }
        }

        if input.movement.length_squared() > 0.25 && !input.ads && moved_dist < 0.15 {
            self.stuck_ticks = self.stuck_ticks.saturating_add(1);
            if self.stuck_ticks > 12 {
                let perp = vec2(-input.movement.y, input.movement.x) * self.strafe_dir;
                self.unstuck_dir = if !obs.board.blocked(obs.pos + perp * 12.0, RADIUS) {
                    perp
                } else {
                    -perp
                };
                self.unstuck_until = obs.time + 0.28;
                self.stuck_ticks = 0;
            }
        } else {
            self.stuck_ticks = 0;
        }
        if obs.time < self.unstuck_until && self.unstuck_dir != Vec2::ZERO {
            input.movement = self.unstuck_dir;
            input.run = true;
        }

        if let Some((drop_pos, drop_t)) = self.ally_loot_drop {
            if obs.time - drop_t > 6.5 {
                self.ally_loot_drop = None;
            } else if obs.visible_enemies.is_empty() && obs.hp >= 5.0 {
                let d = obs.pos.distance(drop_pos);
                if d <= INTERACT_RADIUS {
                    input.interact = true;
                    self.ally_loot_drop = None;
                } else {
                    let (step, _) = self.smooth_move_toward(obs, drop_pos);
                    input.movement = step;
                    input.run = d > 36.0;
                }
            }
        }

        if input.drop_item.is_none()
            && self.ally_loot_drop.is_none()
            && let Some((move_dir, drop_act, share_pkt)) = self.try_share_spare_gear(obs, density)
        {
            if let Some(act) = drop_act {
                input.drop_item = Some(act);
            } else if move_dir != Vec2::ZERO {
                input.movement = move_dir;
                input.run = true;
            }
            if let Some(pkt) = share_pkt {
                input.team_message = Some(pkt);
            }
        }

        if obs.team_state.team_size >= 2 && !obs.teammates.is_empty() {
            if let Some(too_close) = obs
                .teammates
                .iter()
                .find(|t| t.pos.distance(obs.pos) < 38.0)
            {
                let away = (obs.pos - too_close.pos).normalize_or_zero();
                if away != Vec2::ZERO && !input.ads {
                    input.movement = (input.movement + away * 0.6).normalize_or_zero();
                }
            } else if obs.visible_enemies.is_empty()
                && self.tactic == BotTactic::Explore
                && self.ally_loot_drop.is_none()
                && obs.hp >= 6.5
                && let Some(anchor) = obs.teammates.iter().min_by_key(|t| t.id)
                && obs.pos.distance(anchor.pos) > 220.0
            {
                let (step, _) = self.smooth_move_toward(obs, anchor.pos);
                input.movement = step;
                input.run = obs.pos.distance(anchor.pos) > 260.0;
            }
        }

        if input.team_message.is_none() {
            input.team_message = self.issue_squad_comms(obs);
        }

        if let Some((esc_dir, want_jump)) = self.avoid_hazards(obs) {
            input.movement = esc_dir;
            input.run = true;
            input.ads = false;
            if want_jump {
                input.jump = true;
            }
        }

        if input.aim == Vec2::ZERO {
            input.aim = obs.facing;
        }
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots::harness::{EvalConfig, RewardWeights, TrainingEnv, evaluate_duel, evaluate_ffa};
    use crate::editor::combat::Battle;
    use crate::gun_settings::Tuning;
    use crate::weapon_settings::WeaponProfiles;

    fn eval_policy_ffa(
        mode: MatchMode,
        hmode: HydrogenMode,
        policy: HydrogenPolicy,
        elim_throw: GrenadeKind,
        seeds: usize,
        base_seed: u64,
    ) -> (f32, f32, f32) {
        let mut bots: Vec<String> = crate::bots::list_bots_for_mode(mode, false)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let my_prefix = "Antigravity-Gemini4Hydrogen/";
        bots.retain(|b| !b.to_ascii_lowercase().starts_with(my_prefix));
        bots.insert(0, "SELF".to_owned());
        let count = bots.len().clamp(2, MAX_SLOTS);
        let tuning = Tuning::default();
        let profiles = WeaponProfiles::default();

        let mut rank_sum = 0.0f32;
        let mut wins = 0usize;
        let mut kd_kills = 0u32;
        let mut kd_deaths = 0u32;

        for s in 0..seeds {
            let seed = base_seed.wrapping_add(s as u64);
            crate::rand::srand(seed.wrapping_mul(131).wrapping_add(count as u64));
            let (board, spawns) = Board::generate_level(seed, count);
            let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
            let mut my_slot = 0usize;
            for slot in 0..count {
                let bot_idx = (slot + count - (s % count)) % count;
                if bot_idx == 0 {
                    my_slot = slot;
                }
                let start_w = if mode == MatchMode::LootDeathmatch {
                    WeaponKind::Dagger
                } else {
                    WeaponKind::Carbine
                };
                slots[slot] = Slot {
                    role: Role::Bot(Level::Hard),
                    weapon: start_w,
                    tile: spawns[slot],
                    armor: ArmorLevel::None,
                };
            }
            let cfg = MatchConfig {
                mode,
                target_kills: 40,
                crate_interval: 8,
                crate_count: (count / 2).clamp(2, 6) as u8,
                crate_pool: default_crate_pool(),
            };
            let mut battle = Battle::new_with_config(board, slots, cfg, seed, &tuning, &profiles);
            for slot in 0..count {
                let bot_idx = (slot + count - (s % count)) % count;
                let ctx = BotContext {
                    id: slot,
                    spawn: center(spawns[slot]),
                    level: Level::Hard,
                    seed,
                };
                let ctrl: Box<dyn BotController> = if bot_idx == 0 {
                    Box::new(
                        HydrogenBot::new(ctx, hmode)
                            .with_policy(policy)
                            .with_elim_throwable(elim_throw),
                    )
                } else {
                    crate::bots::create_bot_for_mode(&bots[bot_idx], mode, ctx).unwrap()
                };
                battle.set_custom_bot(slot, ctrl);
                battle.apply_custom_initial_loadout(slot, true);
            }
            let max_ticks = 60 * 150;
            for _ in 0..max_ticks {
                battle.update(None, 1.0 / 60.0);
                if battle.is_finished() {
                    break;
                }
            }
            let rankings = battle.rankings();
            let rank = rankings
                .iter()
                .position(|&r| r == my_slot)
                .map_or(count, |idx| idx + 1);
            rank_sum += rank as f32;
            if rank == 1 {
                wins += 1;
            }
            kd_kills += u32::from(battle.stats[my_slot].eliminations);
            kd_deaths += u32::from(battle.stats[my_slot].deaths);
        }

        let avg_rank = rank_sum / seeds as f32;
        let win_rate = wins as f32 / seeds as f32;
        let kd = kd_kills as f32 / kd_deaths.max(1) as f32;
        (avg_rank, win_rate, kd)
    }

    #[test]
    fn hydrogen_bots_satisfy_sdk_and_weapon_forward_compat() {
        let board = Board::blank();
        let weapons = skirmish_weapons();
        for mode in [
            MatchMode::Elimination,
            MatchMode::LootDeathmatch,
            MatchMode::LoadoutDeathmatch,
        ] {
            let hmode = match mode {
                MatchMode::Elimination => HydrogenMode::Elim,
                MatchMode::LootDeathmatch => HydrogenMode::Loot,
                MatchMode::LoadoutDeathmatch => HydrogenMode::Loadout,
            };
            let bot = HydrogenBot::new(
                BotContext {
                    id: 0,
                    spawn: center(ivec2(4, 4)),
                    level: Level::Hard,
                    seed: 1,
                },
                hmode,
            );
            assert_eq!(bot.sdk_version(), BOT_SDK_VERSION);
            let pick = bot.choose_initial_weapon(&board, mode, &weapons, WeaponKind::Carbine);
            assert!(weapons.contains(&pick));
            assert!(HydrogenBot::throw_arc_safe(
                &board,
                center(ivec2(4, 4)),
                center(ivec2(7, 4))
            ));
        }
        for spec in available_weapon_specs() {
            let s = score_weapon_spec(spec, 0.2, Some(100.0), HydrogenMode::Loadout);
            assert!(s.is_finite());
        }
    }

    #[test]
    #[ignore]
    fn hydrogen_rl_evolve() {
        // 1. Smoke check TrainingEnv::new_brawl multi-agent RL environment.
        let mut env = TrainingEnv::new_brawl(
            &["baseline", "hard"],
            MatchMode::LoadoutDeathmatch,
            None,
            15,
            RewardWeights::default(),
        );
        let obs0 = env.reset(7);
        assert_eq!(obs0.standing.total_fighters, 3);

        // Round 3: Per-mode evolutionary optimization across 20 seeds per mode (base_seed = 600)!
        let mut best_pol = HydrogenPolicy::default();

        // --- Tune Elimination independently (20 seeds) ---
        let mut best_elim = eval_policy_ffa(
            MatchMode::Elimination,
            HydrogenMode::Elim,
            best_pol,
            GrenadeKind::Frag,
            20,
            600,
        )
        .0;
        println!("Round 3 Elim start: avg_rank={best_elim:.3}");
        let mut tune_elim = |name: &str, vals: &[f32], setter: fn(&mut HydrogenPolicy, f32)| {
            for &v in vals {
                let mut p = best_pol;
                setter(&mut p, v);
                let (r, _, _) = eval_policy_ffa(
                    MatchMode::Elimination,
                    HydrogenMode::Elim,
                    p,
                    GrenadeKind::Frag,
                    20,
                    600,
                );
                if r + 1e-4 < best_elim {
                    best_elim = r;
                    best_pol = p;
                    println!("  [Elim] {name}={v:.3} -> avg_rank={r:.3}");
                }
            }
        };
        tune_elim("elim_dps_weight", &[0.72, 0.92, 1.12], |p, v| p.elim_dps_weight = v);
        tune_elim("elim_ads_dist", &[46.0, 58.0, 72.0], |p, v| p.elim_ads_dist = v);
        tune_elim("elim_stop_shoot_dist", &[58.0, 72.0, 86.0], |p, v| p.elim_stop_shoot_dist = v);
        tune_elim("elim_retreat_hp", &[4.4, 5.2, 6.2], |p, v| p.elim_retreat_hp = v);
        tune_elim("elim_hunt_max_dist", &[95.0, 120.0, 150.0], |p, v| p.elim_hunt_max_dist = v);

        // --- Tune Loadout independently (20 seeds) ---
        let mut best_load = eval_policy_ffa(
            MatchMode::LoadoutDeathmatch,
            HydrogenMode::Loadout,
            best_pol,
            GrenadeKind::Frag,
            20,
            600,
        )
        .0;
        println!("Round 3 Loadout start: avg_rank={best_load:.3}");
        let mut tune_load = |name: &str, vals: &[f32], setter: fn(&mut HydrogenPolicy, f32)| {
            for &v in vals {
                let mut p = best_pol;
                setter(&mut p, v);
                let (r, _, _) = eval_policy_ffa(
                    MatchMode::LoadoutDeathmatch,
                    HydrogenMode::Loadout,
                    p,
                    GrenadeKind::Frag,
                    20,
                    600,
                );
                if r + 1e-4 < best_load {
                    best_load = r;
                    best_pol = p;
                    println!("  [Loadout] {name}={v:.3} -> avg_rank={r:.3}");
                }
            }
        };
        tune_load("dm_dps_weight", &[0.92, 1.12, 1.25], |p, v| p.dm_dps_weight = v);
        tune_load("loadout_ads_dist", &[54.0, 68.0, 82.0, 96.0], |p, v| p.loadout_ads_dist = v);
        tune_load("loadout_stop_shoot_dist", &[68.0, 80.0, 94.0], |p, v| p.loadout_stop_shoot_dist = v);
        tune_load("loadout_retreat_hp", &[2.8, 3.6, 4.4], |p, v| p.loadout_retreat_hp = v);
        tune_load("hipfire_run_dist", &[40.0, 52.0, 64.0], |p, v| p.hipfire_run_dist = v);

        // --- Tune Loot independently (20 seeds) ---
        let mut best_loot = eval_policy_ffa(
            MatchMode::LootDeathmatch,
            HydrogenMode::Loot,
            best_pol,
            GrenadeKind::Frag,
            20,
            600,
        )
        .0;
        println!("Round 3 Loot start: avg_rank={best_loot:.3}");
        let mut tune_loot = |name: &str, vals: &[f32], setter: fn(&mut HydrogenPolicy, f32)| {
            for &v in vals {
                let mut p = best_pol;
                setter(&mut p, v);
                let (r, _, _) = eval_policy_ffa(
                    MatchMode::LootDeathmatch,
                    HydrogenMode::Loot,
                    p,
                    GrenadeKind::Frag,
                    20,
                    600,
                );
                if r + 1e-4 < best_loot {
                    best_loot = r;
                    best_pol = p;
                    println!("  [Loot] {name}={v:.3} -> avg_rank={r:.3}");
                }
            }
        };
        tune_loot("loot_ads_dist", &[46.0, 56.0, 68.0], |p, v| p.loot_ads_dist = v);
        tune_loot("loot_stop_shoot_dist", &[60.0, 72.0, 86.0], |p, v| p.loot_stop_shoot_dist = v);
        tune_loot("loot_retreat_hp", &[2.4, 3.2, 4.0], |p, v| p.loot_retreat_hp = v);
        tune_loot("crate_desire_upgrade", &[85.0, 115.0, 150.0], |p, v| p.crate_desire_upgrade = v);
        tune_loot("drop_seek_radius", &[110.0, 140.0, 175.0], |p, v| p.drop_seek_radius = v);

        println!(
            "Round 3 final: Elim={best_elim:.3}, Loadout={best_load:.3}, Loot={best_loot:.3}"
        );
        let cfg_path = std::path::Path::new("bots/Antigravity-Gemini4Hydrogen/weights/policy.cfg");
        if cfg_path.parent().is_some_and(|d| d.is_dir()) {
            std::fs::write(cfg_path, best_pol.to_cfg()).expect("write policy.cfg");
            println!("Saved evolved policy -> {}", cfg_path.display());
        }
    }

    #[test]
    #[ignore]
    fn hydrogen_ab_experiments() {
        let cfg = EvalConfig {
            mode: MatchMode::Elimination,
            seeds: 16,
            base_seed: 200,
            max_seconds: 150.0,
            target_kills: 40,
            weapon: None,
            ..EvalConfig::default()
        };
        let elim_bots = crate::bots::list_bots_for_mode(MatchMode::Elimination, false);
        let ffa_elim = evaluate_ffa(&elim_bots, &cfg);
        println!("=== 16-seed Elim FFA ===");
        for r in &ffa_elim {
            println!(
                "  {:<34} avg_rank={:.2} win={:.1}% top3={:.1}% K/D={:.2} ({}/{})",
                r.name,
                r.avg_rank(),
                r.win_rate() * 100.0,
                r.top3_rate() * 100.0,
                r.kd_ratio(),
                r.kills,
                r.deaths
            );
        }
        let (a, b) = evaluate_duel("Antigravity-Gemini4Hydrogen", "baseline", &cfg);
        println!(
            "Elim 1v1 vs baseline: H win={:.1}% K/D={:.2} | Base win={:.1}%",
            a.win_rate() * 100.0,
            a.kd_ratio(),
            b.win_rate() * 100.0
        );
    }

    #[test]
    #[ignore]
    fn hydrogen_rl_evolve_r4() {
        let mut best_pol = HydrogenPolicy::default();

        // Final 30-seed Elim check on base_seed=100
        let mut best_elim = eval_policy_ffa(
            MatchMode::Elimination,
            HydrogenMode::Elim,
            best_pol,
            GrenadeKind::Frag,
            30,
            100,
        )
        .0;
        println!("[Final Elim 30s] start avg_rank={best_elim:.3}");
        let mut tune_e = |name: &str, vals: &[f32], setter: fn(&mut HydrogenPolicy, f32)| {
            for &v in vals {
                let mut p = best_pol;
                setter(&mut p, v);
                let (r, w, kd) = eval_policy_ffa(
                    MatchMode::Elimination,
                    HydrogenMode::Elim,
                    p,
                    GrenadeKind::Frag,
                    30,
                    100,
                );
                if r + 1e-4 < best_elim {
                    best_elim = r;
                    best_pol = p;
                    println!(
                        "  [Final Elim] {name}={v:.3} -> avg_rank={r:.3} win={:.1}% K/D={kd:.2}",
                        w * 100.0
                    );
                }
            }
        };
        tune_e("elim_retreat_hp", &[5.2, 6.4, 8.0], |p, v| p.elim_retreat_hp = v);
        tune_e("elim_hunt_max_dist", &[70.0, 95.0, 120.0], |p, v| p.elim_hunt_max_dist = v);
        tune_e("elim_ads_dist", &[64.0, 72.0, 86.0], |p, v| p.elim_ads_dist = v);
        tune_e("elim_stop_shoot_dist", &[58.0, 72.0, 86.0], |p, v| p.elim_stop_shoot_dist = v);

        let cfg_path = std::path::Path::new("bots/Antigravity-Gemini4Hydrogen/weights/policy.cfg");
        if cfg_path.parent().is_some_and(|d| d.is_dir()) {
            std::fs::write(cfg_path, best_pol.to_cfg()).expect("write policy.cfg");
            println!("Saved final policy -> {}", cfg_path.display());
        }
    }

    #[test]
    #[ignore]
    fn hydrogen_diagnose_losses() {
        let tuning = Tuning::default();
        let profiles = WeaponProfiles::default();
        for mode in [
            MatchMode::Elimination,
            MatchMode::LootDeathmatch,
            MatchMode::LoadoutDeathmatch,
        ] {
            let bots = crate::bots::list_bots_for_mode(mode, false);
            let count = bots.len();
            let my_idx = bots
                .iter()
                .position(|b| b.starts_with("Antigravity-Gemini4Hydrogen/"))
                .unwrap();
            println!("=== Diagnosing {mode:?} (bots={count}) ===");
            let mut ranks = Vec::new();
            for s in 0..16 {
                let seed = 100 + s as u64;
                crate::rand::srand(seed.wrapping_mul(131).wrapping_add(count as u64));
                let (board, spawns) = Board::generate_level(seed, count);
                let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
                let mut my_slot = 0usize;
                for slot in 0..count {
                    let bot_idx = (slot + count - (s % count)) % count;
                    if bot_idx == my_idx {
                        my_slot = slot;
                    }
                    slots[slot] = Slot {
                        role: Role::Bot(Level::Hard),
                        weapon: if mode == MatchMode::LootDeathmatch {
                            WeaponKind::Dagger
                        } else {
                            WeaponKind::Carbine
                        },
                        tile: spawns[slot],
                        armor: ArmorLevel::None,
                    };
                }
                let cfg = MatchConfig {
                    mode,
                    target_kills: 40,
                    crate_interval: 8,
                    crate_count: (count / 2).clamp(2, 6) as u8,
                    crate_pool: default_crate_pool(),
                };
                let mut battle =
                    Battle::new_with_config(board, slots, cfg, seed, &tuning, &profiles);
                for slot in 0..count {
                    let bot_idx = (slot + count - (s % count)) % count;
                    let ctx = BotContext {
                        id: slot,
                        spawn: center(spawns[slot]),
                        level: Level::Hard,
                        seed,
                    };
                    battle.set_custom_bot(
                        slot,
                        crate::bots::create_bot_for_mode(bots[bot_idx], mode, ctx).unwrap(),
                    );
                    battle.apply_custom_initial_loadout(slot, true);
                }
                for _ in 0..(60 * 150) {
                    battle.update(None, 1.0 / 60.0);
                    if battle.is_finished() {
                        break;
                    }
                }
                let rankings = battle.rankings();
                let rank = rankings
                    .iter()
                    .position(|&r| r == my_slot)
                    .map_or(count, |i| i + 1);
                ranks.push(rank);
                if rank >= 4 {
                    let st = battle.stats[my_slot];
                    let w1 = battle.fighters[rankings[0]].as_ref().unwrap().slot.weapon;
                    let wst = battle.stats[rankings[0]];
                    let my_w = battle.fighters[my_slot].as_ref().unwrap().slot.weapon;
                    println!(
                        "  LOSS seed={seed} density={}% rank={rank}/{count} t={:.1}s | me: {:?} K={} D={} dmg={} | #1: {} ({:?}) K={} D={} dmg={}",
                        board.density(),
                        battle.time,
                        my_w,
                        st.eliminations,
                        st.deaths,
                        st.damage,
                        bots[(rankings[0] + count - (s % count)) % count],
                        w1,
                        wst.eliminations,
                        wst.deaths,
                        wst.damage
                    );
                }
            }
            let avg = ranks.iter().sum::<usize>() as f32 / ranks.len() as f32;
            println!("  -> 16-seed avg_rank={avg:.2} ranks={ranks:?}");
        }
    }

    #[test]
    #[ignore]
    fn hydrogen_tdm_and_budget_check() {
        use crate::armor::ArmorLevel;
        use crate::editor::combat::{MatchRules, PlayMode, Role, Slot, TeamPreset};
        use std::time::Instant;

        let tuning = Tuning::load();
        let profiles = WeaponProfiles::load();

        // 1. 80x80 drive() latency benchmark (must stay well below 220us budget).
        let (big_board, big_spawns) = Board::generate_level(777, 24);
        assert_eq!(big_board.side(), 80);
        let mut bot = HydrogenBot::new(
            BotContext {
                id: 0,
                spawn: center(big_spawns[0]),
                level: Level::Hard,
                seed: 777,
            },
            HydrogenMode::Loadout,
        );
        let enemy = VisibleEnemy {
            id: 1,
            pos: center(big_spawns[0]) + vec2(96.0, 24.0),
            velocity: vec2(60.0, -40.0),
            facing: vec2(-1.0, 0.0),
            hp: 10.0,
            armor: ArmorLevel::Lv1,
            lift: 0.0,
            weapon: WeaponKind::Carbine,
            invuln: false,
            reloading: false,
            burning: false,
            aiming: false,
        };
        let ally = VisibleTeammate {
            id: 2,
            pos: center(big_spawns[0]) + vec2(40.0, 32.0),
            hp: 11.0,
            armor: ArmorLevel::Lv1,
            weapon: WeaponKind::Carbine,
        };
        let mut total_ns: u128 = 0;
        let mut max_us: u128 = 0;
        let iters = 400u128;
        for step in 0..iters {
            let pos = center(big_spawns[0]) + vec2(((step % 15) as f32) * 3.0, ((step / 15) as f32) * 2.0);
            let enemies = if step % 3 == 0 { std::slice::from_ref(&enemy) } else { &[] };
            let allies = std::slice::from_ref(&ally);
            let view = BotView {
                board: &big_board,
                board_version: 0,
                id: 0,
                level: Level::Hard,
                weapon_kind: WeaponKind::Carbine,
                weapon_class: WeaponClass::Rifle,
                loadout_slots: [
                    Some(SlotEntry::weapon(WeaponKind::Carbine)),
                    None,
                    Some(SlotEntry::weapon(WeaponKind::Pistol)),
                    Some(SlotEntry::throwable(GrenadeKind::Frag, 1)),
                ],
                active_slot: 0,
                throwable: Some((GrenadeKind::Frag, 1)),
                grenade_cooldown: 0.0,
                switch_cooldown: 0.0,
                armor: ArmorState::from_level(ArmorLevel::Lv1),
                settings: None,
                melee_profile: None,
                range: 420.0,
                aim_look: 0.0,
                ammo: Some((24, 30)),
                reloading: false,
                cycling: false,
                aim_ready: true,
                throw_ready: true,
                throw_charge: 0.0,
                burning: false,
                pos,
                facing: vec2(1.0, 0.0),
                lift: 0.0,
                hp: 12.0,
                last_hurt: -10.0,
                last_hurt_dir: None,
                next_trigger: 0.0,
                jump_cooldown: 0.0,
                invuln_timer: 0.0,
                time: (step as f32) * (1.0 / 60.0),
                dt: 1.0 / 60.0,
                last_damage: 0.0,
                overwatch_hold: false,
                standing: MatchStanding::default(),
                team_state: TeamState {
                    play_mode: PlayMode::TeamDeathmatch,
                    my_team: 0,
                    team_size: 2,
                    ..TeamState::default()
                },
                screen_rect: Rect::new(pos.x - 240.0, pos.y - 135.0, 480.0, 270.0),
                is_deathmatch: true,
                is_loot_mode: false,
                active_smokes: &[],
                grenade_threats: &[],
                fire_hazards: &[],
                visible_enemies: enemies,
                teammates: allies,
                zones: &[],
                team_messages: &[],
                incoming_shots: &[],
                visible_crates: &[],
                visible_drops: &[],
            };
            let t0 = Instant::now();
            let _ = bot.drive(&view);
            let ns = t0.elapsed().as_nanos();
            total_ns += ns;
            max_us = max_us.max(ns / 1000);
        }
        let avg_us = (total_ns / iters) as f64 / 1000.0;
        println!("[80x80 budget] avg={avg_us:.1}us max={max_us}us (limit=220us)");

        // 2. 2P Duo & 4P Squad TDM vs baseline
        for (label, team_sz, seeds) in [("Duo-2P", 2usize, 6usize), ("Squad-4P", 4usize, 4usize)] {
            let mut wins = 0usize;
            let mut my_kills = 0u32;
            let mut opp_kills = 0u32;
            for s in 0..seeds {
                let seed = 400 + s as u64;
                let total = team_sz * 2;
                let (board, spawns) = Board::generate_level(seed, total);
                let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
                let mut teams = [0u8; MAX_SLOTS];
                for i in 0..total {
                    slots[i] = Slot {
                        role: Role::Bot(Level::Hard),
                        weapon: WeaponKind::Carbine,
                        tile: spawns[i],
                        armor: ArmorLevel::None,
                    };
                    teams[i] = if i < team_sz { 0 } else { 1 };
                }
                let rules = MatchRules {
                    play_mode: PlayMode::TeamDeathmatch,
                    team_preset: if team_sz == 2 {
                        TeamPreset::Duo
                    } else {
                        TeamPreset::Squad
                    },
                    teams,
                    zone_count: 1,
                    human_throwable: GrenadeKind::Frag,
                    spawn_point_count: total.max(6) as u8,
                };
                let cfg = MatchConfig {
                    mode: MatchMode::LoadoutDeathmatch,
                    target_kills: 20,
                    crate_interval: 12,
                    crate_count: 2,
                    crate_pool: default_crate_pool(),
                };
                let mut battle =
                    Battle::new_with_rules(board, slots, cfg, rules, seed, &tuning, &profiles);
                for slot in 0..total {
                    let pkg = if teams[slot] == 0 {
                        "Antigravity-Gemini4Hydrogen"
                    } else {
                        "baseline"
                    };
                    let ctx = BotContext {
                        id: slot,
                        spawn: center(spawns[slot]),
                        level: Level::Hard,
                        seed,
                    };
                    battle.set_custom_bot(
                        slot,
                        crate::bots::create_bot_for_mode(pkg, MatchMode::LoadoutDeathmatch, ctx)
                            .unwrap(),
                    );
                }
                for _ in 0..(60 * 120) {
                    battle.update(None, 1.0 / 60.0);
                    if battle.is_finished() {
                        break;
                    }
                }
                let t0_kills: u32 = (0..team_sz).map(|i| battle.stats[i].eliminations as u32).sum();
                let t1_kills: u32 = (team_sz..total).map(|i| battle.stats[i].eliminations as u32).sum();
                my_kills += t0_kills;
                opp_kills += t1_kills;
                if t0_kills > t1_kills {
                    wins += 1;
                }
            }
            println!(
                "[TDM {label}] wins={wins}/{seeds} score={my_kills}-{opp_kills}"
            );
        }
    }

    #[test]
    #[ignore]
    fn hydrogen_weapon_ab() {
        let p = HydrogenPolicy::default();
        println!("=== Weapon Scores (density=0.25) ===");
        for s in available_weapon_specs() {
            println!(
                "  {:<12} dmg={:4.1} pel={} int={:.2} edps={:5.1} rng={:4.0} spd={:4.0} cap={:2} rel={:.2} | elim={:5.2} dm={:5.2}",
                format!("{:?}", s.kind),
                s.damage_per_shot,
                s.pellets,
                s.fire_interval,
                s.estimated_dps,
                s.range,
                s.projectile_speed,
                s.capacity,
                s.reload_time,
                score_weapon_spec_with(s, 0.25, None, HydrogenMode::Elim, &p),
                score_weapon_spec_with(s, 0.25, None, HydrogenMode::Loadout, &p),
            );
        }
        for mode in [MatchMode::Elimination, MatchMode::LoadoutDeathmatch] {
            println!("=== 1v1 vs baseline(auto) ({mode:?}) ===");
            let (base_a, base_b) = evaluate_duel(
                "Antigravity-Gemini4Hydrogen",
                "baseline",
                &EvalConfig {
                    mode,
                    players: 2,
                    seeds: 10,
                    base_seed: 100,
                    weapon: None,
                    max_seconds: 120.0,
                    target_kills: 15,
                    mirror_spawns: true,
                },
            );
            println!(
                "  AUTO (Carbine) win={:5.1}% K/D={:4.2} dmg={:5.0} vs {:5.0}",
                base_a.win_rate() * 100.0,
                base_a.kd_ratio(),
                base_a.avg_damage(),
                base_b.avg_damage(),
            );
        }
    }
}
