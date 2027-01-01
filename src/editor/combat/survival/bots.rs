//! Hard-difficulty Battle Royale contestant AI for Survival mode (`0..guards::FIRST`).
//!
//! Full fair-play lifecycle:
//! 1. Transport plane drop planning & parachute steering (`sites::approaches` + `navigation::Course`).
//! 2. House sweeping, door opening, weapon/armor/backpack/ammo/med/grenade/attachment looting.
//! 3. Safe-zone rotation, airdrop/death-crate opportunism, and storm evacuation.
//! 4. PUBG-style healing (Bandage/Kit to 70% + Energy Drink boost to 100% & speed buff).
//! 5. Hard-tier combat: 120° FOV + smoke + LOS + hearing, optimal weapon switching, ballistic lead,
//!    ADS, cover-peeking while reloading, tactical Frag/Smoke/Incendiary usage, and squad intel sharing.

use super::{
    airlift::{
        ARM_DELAY, DURATION, Flight, Jumper, Phase, Stick,
        navigation::{Course, Strategy},
        sites,
    },
    *,
};
use crate::{
    ammo::AmmoCaliber,
    armor::ArmorLevel,
    attachments::{AttachmentKind, AttachmentSlot},
    editor::{
        board::{RADIUS, TILE, cell, center},
        combat::guards,
        fog,
    },
    grenade::{
        self, GrenadeKind, SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM, SLOT_THROWABLE,
        SlotEntry, SlotItem,
    },
    gun_settings::Field,
    inventory::{InvItemKind, Medicine},
    sound_print::{SoundEvent, SoundKind},
    weapon::WeaponKind,
};
use std::collections::{BinaryHeap, HashMap};

const MAX_ASTAR_NODES: usize = 900;
const SUBGOAL_TILES: f32 = 22.0;

#[derive(Clone)]
pub struct SurvivalBot {
    // Airlift insertion plan
    pub drop_target: Option<Vec2>,
    pub drop_door: Option<Vec2>,
    pub drop_release_clock: f32,
    pub drop_strategy: u8, // 0 = Dive, 1 = Standard, 2 = Glide
    pub drop_opened: bool,

    // Navigation & looting progress
    route: Vec<IVec2>,
    goal: Option<IVec2>,
    repath_timer: f32,
    door_to_close: Option<IVec2>,
    loot_home_idx: Option<usize>,
    visited_homes: u128,
    home_dwell: f32,
    last_pos: Vec2,
    stuck_timer: f32,
    unstuck_dir: Vec2,
    unstuck_timer: f32,
    roam_anchor: Option<Vec2>,

    // Fair perception & combat memory
    known_target: Option<(usize, Vec2, Vec2, f32)>,
    heard_pos: Option<(Vec2, f32)>,
    fire_cooldown: f32,
    burst_timer: f32,
    strafe_sign: f32,
    strafe_timer: f32,
    throw_cooldown: f32,
    scan_angle: f32,
    think_timer: f32,
    cached_cmd: BotInput,
}

impl Default for SurvivalBot {
    fn default() -> Self {
        Self {
            drop_target: None,
            drop_door: None,
            drop_release_clock: 2.0,
            drop_strategy: 1,
            drop_opened: false,
            route: Vec::new(),
            goal: None,
            repath_timer: 0.0,
            door_to_close: None,
            loot_home_idx: None,
            visited_homes: 0,
            home_dwell: 0.0,
            last_pos: Vec2::ZERO,
            stuck_timer: 0.0,
            unstuck_dir: Vec2::ZERO,
            unstuck_timer: 0.0,
            roam_anchor: None,
            known_target: None,
            heard_pos: None,
            fire_cooldown: 0.0,
            burst_timer: 0.0,
            strafe_sign: 1.0,
            strafe_timer: 0.0,
            throw_cooldown: 0.0,
            scan_angle: 0.0,
            think_timer: 0.0,
            cached_cmd: BotInput::default(),
        }
    }
}

impl SurvivalBot {
    pub(crate) fn on_sound(&mut self, event: SoundEvent, my_pos: Vec2) {
        let priority_range = match event.kind {
            SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Explosion => 460.0,
            SoundKind::Grenade | SoundKind::Reload | SoundKind::Crate => 240.0,
            SoundKind::RunStep => 165.0,
            SoundKind::WalkStep => 95.0,
            _ => 120.0,
        };
        let dist = event.pos.distance(my_pos);
        if dist <= priority_range {
            let ttl = match event.kind {
                SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Explosion => 5.5,
                _ => 3.5,
            };
            // Prefer closer or louder threats over stale distant noises.
            let replace = self
                .heard_pos
                .is_none_or(|(old, old_ttl)| old_ttl < 1.5 || dist < old.distance(my_pos) + 40.0);
            if replace {
                self.heard_pos = Some((event.pos, ttl));
                self.think_timer = 0.0;
            }
        }
    }

    pub(crate) fn on_hit(&mut self, from_dir: Vec2, my_pos: Vec2) {
        if let Some(dir) = from_dir.try_normalize() {
            // `from_dir` points along bullet travel or attacker vector; look back toward threat.
            let threat = my_pos - dir * 180.0;
            self.heard_pos = Some((threat, 5.0));
            self.think_timer = 0.0;
        }
    }
}

/// Deterministic weapon tier ranking for Hard Battle Royale looting decisions.
fn weapon_tier(kind: WeaponKind) -> i32 {
    use WeaponKind::*;
    match kind {
        Groza => 100,
        Mk14 => 99,
        Frost => 98,
        Carbine => 89,
        Akm => 88,
        M16A4 => 85,
        Slr => 85,
        Mini14 => 84,
        Mp5 => 81,
        Pp19Bizon => 80,
        Catalog2 => 79,
        Rifle => 78,
        S12K => 74,
        Shotgun => 69,
        S686 => 67,
        Crossbow => 64,
        Pistol => 42,
        Spear => 28,
        Saber => 26,
        Dagger => 22,
    }
}

fn is_long_range_weapon(kind: WeaponKind) -> bool {
    matches!(
        kind,
        WeaponKind::Rifle
            | WeaponKind::Frost
            | WeaponKind::Mk14
            | WeaponKind::Mini14
            | WeaponKind::Slr
            | WeaponKind::Crossbow
    ) || crate::weapon::DMRS.contains(&kind)
}

fn is_close_range_weapon(kind: WeaponKind) -> bool {
    matches!(
        WeaponClass::from_weapon(kind),
        WeaponClass::Shotgun | WeaponClass::Smg | WeaponClass::Spear | WeaponClass::Dagger
    )
}

fn desired_ammo_cap(caliber: AmmoCaliber) -> u16 {
    match caliber {
        AmmoCaliber::Mm556 | AmmoCaliber::Mm762 => 180,
        AmmoCaliber::Mm9 => 150,
        AmmoCaliber::Gauge12 => 36,
        AmmoCaliber::Bolt => 18,
        AmmoCaliber::Magnum => 35,
    }
}

fn attachment_score(weapon: WeaponKind, att: AttachmentKind) -> i32 {
    use AttachmentKind::*;
    let long = is_long_range_weapon(weapon);
    match att {
        Suppressor => 34,
        MuzzleBrake => 32,
        Choke => 30,
        FlashHider => 22,
        Scope8 => if long { 36 } else { 10 },
        Scope4 => if long { 34 } else { 28 },
        Scope2 => if long { 26 } else { 30 },
        RedDot => if long { 18 } else { 26 },
        VerticalGrip => 30,
        AngledGrip => 28,
        LightGrip => 24,
        Extended => 32,
        Quick => 28,
        Stock => 30,
        LightStock => 26,
        Laser => 26,
    }
}

fn bot_walkable(b: &Board, t: IVec2) -> bool {
    if !b.in_bounds(t) || t.min_element() < 2 || t.max_element() >= b.side() as i32 - 2 {
        return false;
    }
    if b.material_is(t, b'd') {
        return true;
    }
    let p = center(t);
    !b.wall(t) && !b.blocked(p, RADIUS) && !b.deep(p)
}

fn snap_walkable(b: &Board, t: IVec2) -> Option<IVec2> {
    if bot_walkable(b, t) {
        return Some(t);
    }
    for r in 1i32..=10 {
        for dx in -r..=r {
            let dy = r - dx.abs();
            for sy in [-dy, dy] {
                let q = t + ivec2(dx, sy);
                if bot_walkable(b, q) {
                    return Some(q);
                }
            }
        }
    }
    None
}

/// Fast bounded cardinal A* with automatic sub-goal projection for 384×384 maps.
fn survival_path(b: &Board, start: IVec2, raw_goal: IVec2) -> Vec<IVec2> {
    let mut goal = raw_goal;
    let diff = (raw_goal - start).as_vec2();
    let dist = diff.length();
    if dist < 1.2 {
        return Vec::new();
    }
    if dist > SUBGOAL_TILES {
        let step = start.as_vec2() + diff.normalize() * SUBGOAL_TILES;
        goal = ivec2(step.x.round() as i32, step.y.round() as i32);
    }
    let Some(goal) = snap_walkable(b, goal) else {
        return Vec::new();
    };
    if goal == start {
        return Vec::new();
    }

    use std::cmp::Reverse;
    let mut parent: HashMap<IVec2, (IVec2, i32)> = HashMap::with_capacity(256);
    parent.insert(start, (start, 0));
    let mut open = BinaryHeap::with_capacity(256);
    let h0 = (goal.x - start.x).abs() + (goal.y - start.y).abs();
    open.push(Reverse((h0, 0i32, start.x, start.y)));

    let mut best_node = start;
    let mut best_h = h0;

    while let Some(Reverse((_, neg_g, x, y))) = open.pop() {
        let t = ivec2(x, y);
        let g = -neg_g;
        if parent.get(&t).is_none_or(|p| p.1 != g) {
            continue;
        }
        let h = (goal.x - t.x).abs() + (goal.y - t.y).abs();
        if h < best_h {
            best_h = h;
            best_node = t;
        }
        if t == goal {
            best_node = t;
            break;
        }
        if parent.len() >= MAX_ASTAR_NODES {
            break;
        }
        for d in [IVec2::X, IVec2::Y, -IVec2::X, -IVec2::Y] {
            let q = t + d;
            if !bot_walkable(b, q) {
                continue;
            }
            let step_cost = if b.material_is(q, b'd') {
                3
            } else if b.shallow(center(q)) {
                5
            } else if b.ice(q) {
                3
            } else {
                2
            };
            let next_g = g + step_cost;
            if parent.get(&q).is_none_or(|p| p.1 > next_g) {
                parent.insert(q, (t, next_g));
                let qh = ((goal.x - q.x).abs() + (goal.y - q.y).abs()) * 2;
                open.push(Reverse((next_g + qh, -next_g, q.x, q.y)));
            }
        }
    }

    if best_node == start {
        return Vec::new();
    }
    let mut route = Vec::new();
    let mut cur = best_node;
    while cur != start {
        route.push(cur);
        cur = parent[&cur].0;
    }
    route
}

/// Plans dispersed, reachable house landing targets for all Survival contestant bots
/// (bot squadmates share a compound; solo bots spread across the flight path).
pub(crate) fn plan_bot_drops(
    board: &Board,
    route: &Flight,
    fighters: &[Option<Fighter>; MAX_SLOTS],
    teams: &[u8; MAX_SLOTS],
    seed: u64,
    bot_ai: &mut [SurvivalBot; guards::FIRST],
) {
    let Some(survey) = board.survey() else {
        return;
    };
    let all_sites = sites::approaches(survey);
    if all_sites.is_empty() {
        return;
    }
    let mut dummy = Flight {
        from: route.from,
        to: route.to,
        clock: 0.0,
        crew: Vec::new(),
    };
    dummy.board(0);
    let jumper0 = dummy.crew[0];

    // Collect reachable house sites along this flight path, preferring faster Dive/Standard
    // drops so rival bots hit the ground briskly rather than gliding for 35+ seconds.
    let mut candidates: Vec<(usize, sites::Site, Course)> = all_sites
        .iter()
        .enumerate()
        .filter_map(|(idx, &site)| {
            let course = Course::plan(route, jumper0, site.pad);
            (matches!(course.strategy, Strategy::Dive | Strategy::Standard)
                && course.entry.is_some())
            .then_some((idx, site, course))
        })
        .collect();
    if candidates.len() < guards::FIRST {
        for (idx, &site) in all_sites.iter().enumerate() {
            if candidates.iter().any(|(ci, _, _)| *ci == idx) {
                continue;
            }
            let course = Course::plan(route, jumper0, site.pad);
            if course.strategy != Strategy::Beyond && course.entry.is_some() {
                candidates.push((idx, site, course));
            }
        }
    }
    if candidates.is_empty() {
        // Fallback: accept all sites and let the plane drop near closest approach.
        candidates = all_sites
            .iter()
            .enumerate()
            .map(|(idx, &site)| (idx, site, Course::plan(route, jumper0, site.pad)))
            .collect();
    }

    let mut roll = Roll(seed ^ 0x424f_545f_4452_4f50);
    for i in (1..candidates.len()).rev() {
        candidates.swap(i, roll.next() % (i + 1));
    }

    // Group bots by team so Duo/Squad bot teammates drop into the same compound.
    let mut team_anchor: HashMap<u8, (Vec2, usize)> = HashMap::new();
    let mut used_sites: Vec<Vec2> = Vec::new();

    for i in 0..guards::FIRST {
        bot_ai[i] = SurvivalBot::default();
        let Some(f) = fighters[i].as_ref() else {
            continue;
        };
        if !f.slot.role.is_bot() || f.hp <= 0.0 {
            continue;
        }
        bot_ai[i].strafe_sign = if (i + roll.next()) % 2 == 0 { 1.0 } else { -1.0 };
        bot_ai[i].scan_angle = (roll.next() % 360) as f32 * std::f32::consts::TAU / 360.0;

        let team = teams[i];
        let chosen = if let Some(&(anchor_pad, _)) = team_anchor.get(&team) {
            // Squadmate: pick a nearby house within the same compound (or same pad with slight offset).
            candidates
                .iter()
                .filter(|(_, s, _)| {
                    s.pad.distance(anchor_pad) <= TILE * 18.0
                        && !used_sites
                            .iter()
                            .any(|&u| u.distance_squared(s.pad) < (TILE * 2.0).powi(2))
                })
                .min_by(|a, b| {
                    a.1.pad
                        .distance_squared(anchor_pad)
                        .total_cmp(&b.1.pad.distance_squared(anchor_pad))
                })
                .or_else(|| {
                    candidates.iter().min_by(|a, b| {
                        a.1.pad
                            .distance_squared(anchor_pad)
                            .total_cmp(&b.1.pad.distance_squared(anchor_pad))
                    })
                })
                .copied()
        } else {
            // New team / solo rival: pick a well-dispersed house away from already-claimed drops.
            let best = candidates
                .iter()
                .enumerate()
                .max_by(|(_, (_, sa, _)), (_, (_, sb, _))| {
                    let min_a = used_sites
                        .iter()
                        .map(|&u| u.distance_squared(sa.pad))
                        .fold(f32::MAX, f32::min);
                    let min_b = used_sites
                        .iter()
                        .map(|&u| u.distance_squared(sb.pad))
                        .fold(f32::MAX, f32::min);
                    min_a.total_cmp(&min_b)
                })
                .map(|(_, &c)| c);
            if let Some((site_idx, site, _)) = best {
                team_anchor.insert(team, (site.pad, site_idx));
            }
            best
        };

        if let Some((site_idx, site, course)) = chosen {
            used_sites.push(site.pad);
            let jitter = (roll.next() % 100) as f32 * 0.0035; // 0..0.35s natural jump reaction
            bot_ai[i].drop_target = Some(site.pad);
            bot_ai[i].drop_door = Some(site.door);
            bot_ai[i].loot_home_idx = Some(site_idx);
            bot_ai[i].drop_release_clock = (course.wait + jitter).clamp(0.4, DURATION - 0.6);
            bot_ai[i].drop_strategy = match course.strategy {
                Strategy::Dive => 0,
                Strategy::Standard => 1,
                Strategy::Glide | Strategy::Beyond => 2,
            };
        }
    }
}

/// Computes authoritative parachute/skydiving `Stick` input for a bot jumper.
pub(crate) fn bot_airlift_stick(
    route: &Flight,
    jumper: &Jumper,
    ai: &mut SurvivalBot,
) -> Stick {
    let target = ai.drop_target.unwrap_or_else(|| {
        Vec2::from_array(route.from).lerp(Vec2::from_array(route.to), 0.5)
    });
    match jumper.phase {
        Phase::Cabin => {
            let jump = route.clock >= ai.drop_release_clock;
            Stick {
                axis: Vec2::ZERO,
                aim: None,
                jump,
                dive: false,
            }
        }
        Phase::Freefall => {
            let delta = target - jumper.pos() - Vec2::from_array(jumper.velocity) * 0.12;
            let axis = delta.clamp_length_max(52.0) / 52.0;
            let early_open = ai.drop_strategy == 2 && !ai.drop_opened && jumper.elapsed >= ARM_DELAY + 0.06;
            if early_open {
                ai.drop_opened = true;
            }
            let dive = ai.drop_strategy == 0 || delta.length() < TILE * 3.5;
            Stick {
                axis,
                aim: None,
                jump: early_open,
                dive,
            }
        }
        Phase::Canopy => {
            let delta = target - jumper.pos() - Vec2::from_array(jumper.velocity) * 0.10;
            let axis = delta.clamp_length_max(46.0) / 46.0;
            let dive = delta.length() < TILE * 3.0;
            Stick {
                axis,
                aim: None,
                jump: false,
                dive,
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ActorSnap {
    slot: usize,
    pos: Vec2,
    vel: Vec2,
    team: u8,
    concealed: bool,
    is_guard: bool,
}

impl Battle {
    /// Computes authoritative ground-combat & Battle Royale survival actions for all
    /// living contestant bots (`0..guards::FIRST`).
    pub(in crate::editor::combat) fn survival_bot_inputs(&mut self, dt: f32) -> [BotInput; MAX_SLOTS] {
        let mut out = [BotInput::default(); MAX_SLOTS];
        if self.survival.is_none() || self.prep_timer > 0.0 {
            return out;
        }
        let Some(survey) = self.board.survey() else {
            return out;
        };
        let all_sites = sites::approaches(survey);
        let smoke = self.grenades.smoke_occluders();

        // Snapshot living actors (contestants + guards) & airborne set.
        let mut airborne = [false; guards::FIRST];
        if let Some(route) = self.flight() {
            for j in &route.crew {
                if usize::from(j.slot) < guards::FIRST {
                    airborne[usize::from(j.slot)] = true;
                }
            }
        }
        let mut actors = Vec::with_capacity(MAX_SLOTS);
        let mut human_positions = Vec::new();
        for i in 0..MAX_SLOTS {
            let Some(f) = self.fighters[i].as_ref() else {
                continue;
            };
            if !f.alive() || (i < guards::FIRST && airborne[i]) {
                continue;
            }
            if i < guards::FIRST && f.slot.role == Role::Human {
                human_positions.push(f.pos);
            }
            actors.push(ActorSnap {
                slot: i,
                pos: f.pos,
                vel: f.velocity,
                team: self.team_of(i),
                concealed: f.concealed(),
                is_guard: i >= guards::FIRST,
            });
        }

        let (zone, landed_cargos, mut bot_ai) = {
            let round = self.survival.as_mut().unwrap();
            let zone = round.zone(self.time);
            let cargos: Vec<Vec2> = round
                .air
                .crates
                .iter()
                .filter(|c| c.landed && c.emptied.is_none())
                .map(|c| Vec2::from_array(c.point))
                .collect();
            let ai = std::mem::take(&mut round.bot_ai);
            (zone, cargos, ai)
        };

        let mut doors_to_toggle: Vec<(usize, IVec2, bool)> = Vec::new();
        let mut squad_sightings: Vec<(u8, Vec2)> = Vec::new();

        for i in 0..guards::FIRST {
            if airborne[i] {
                continue;
            }
            let Some((pos, facing, hp, burning, smoke_blinded, in_deep, lift, active_slot)) =
                self.fighters[i].as_ref().and_then(|f| {
                    (f.alive() && f.slot.role.is_bot()).then_some((
                        f.pos,
                        f.facing,
                        f.hp,
                        f.burn.is_burning(),
                        f.smoke_blind > 0.0,
                        self.board.deep(f.pos),
                        f.lift,
                        f.loadout.active,
                    ))
                })
            else {
                continue;
            };

            let ai = &mut bot_ai[i];
            ai.repath_timer = (ai.repath_timer - dt).max(0.0);
            ai.fire_cooldown = (ai.fire_cooldown - dt).max(0.0);
            ai.burst_timer = (ai.burst_timer - dt).max(0.0);
            ai.throw_cooldown = (ai.throw_cooldown - dt).max(0.0);
            ai.strafe_timer = (ai.strafe_timer - dt).max(0.0);
            ai.unstuck_timer = (ai.unstuck_timer - dt).max(0.0);
            ai.think_timer = (ai.think_timer - dt).max(0.0);

            if let Some((_, _, _, ttl)) = &mut ai.known_target {
                *ttl -= dt;
                if *ttl <= 0.0 {
                    ai.known_target = None;
                }
            }
            if let Some((_, ttl)) = &mut ai.heard_pos {
                *ttl -= dt;
                if *ttl <= 0.0 {
                    ai.heard_pos = None;
                }
            }

            // 1. Fair Hard Vision Scan (120° FOV + Smoke + LOS + Close-range awareness)
            let my_team = self.team_of(i);
            let active_w = self.fighters[i]
                .as_ref()
                .and_then(|f| f.loadout.active_weapon());
            let sight_range = if active_w.is_some_and(is_long_range_weapon) {
                540.0
            } else {
                440.0
            };

            let mut best_target: Option<(ActorSnap, f32)> = None;
            if !smoke_blinded {
                for &other in &actors {
                    if other.slot == i || other.team == my_team || other.concealed {
                        continue;
                    }
                    let dist = pos.distance(other.pos);
                    if dist > sight_range {
                        continue;
                    }
                    let visible = (dist <= 52.0
                        && fog::has_los_with_smoke(&self.board, pos, other.pos, lift > 0.0, &smoke))
                        || fog::can_see_with_smoke(
                            &self.board,
                            pos,
                            facing,
                            lift > 0.0,
                            &smoke,
                            other.pos,
                        );
                    if !visible {
                        continue;
                    }
                    // Weight rival contestants slightly higher than distant stationary guards.
                    let priority = dist + if other.is_guard { 85.0 } else { 0.0 };
                    if best_target.is_none_or(|(_, bp)| priority < bp) {
                        best_target = Some((other, priority));
                    }
                }
            }
            if let Some((tgt, _)) = best_target {
                ai.known_target = Some((tgt.slot, tgt.pos, tgt.vel, 4.5));
                ai.heard_pos = Some((tgt.pos, 4.5));
                squad_sightings.push((my_team, tgt.pos));
            }

            // 2. Immediate Ground Loot Collection (weapons, armor, bags, ammo, meds, grenades, attachments)
            let close_combat = best_target.is_some_and(|(t, _)| pos.distance(t.pos) < 175.0);
            if !close_combat {
                self.survival_bot_loot_nearby(i, pos);
            }

            // 3. PUBG-Style Meds & Boost Tick (ALWAYS tick boost energy regen!)
            let (using_med, want_med) = {
                let f = self.fighters[i].as_mut().unwrap();
                let cancel_med = burning || close_combat;
                if !cancel_med && f.inventory.treatment.using.is_none() {
                    let need_heal = f.hp < max_hp() * 0.68;
                    let need_boost = f.hp < max_hp() * 0.94
                        || f.inventory.treatment.boost < 3_000;
                    let chosen_med = if need_heal {
                        // Prefer Kit when below 48 HP, otherwise Bandage (fallback to either).
                        let order = if f.hp < 48.0 {
                            [Medicine::Kit, Medicine::Bandage]
                        } else {
                            [Medicine::Bandage, Medicine::Kit]
                        };
                        order.into_iter().find_map(|m| {
                            f.inventory.items.iter().find_map(|e| {
                                matches!(e.kind, InvItemKind::Med(k, c) if k == m && c > 0)
                                    .then_some((e.id, m))
                            })
                        })
                    } else if need_boost && best_target.is_none() {
                        f.inventory.items.iter().find_map(|e| {
                            matches!(e.kind, InvItemKind::Med(Medicine::Drink, c) if c > 0)
                                .then_some((e.id, Medicine::Drink))
                        })
                    } else {
                        None
                    };
                    if let Some((id, med)) = chosen_med {
                        f.inventory.start_med_for(id, med, f.hp, max_hp());
                    }
                }
                f.inventory.tick_med_for(&mut f.hp, cancel_med, max_hp());
                (f.inventory.treatment.using.is_some(), f.hp < max_hp() * 0.68)
            };

            if using_med {
                // Hold still while applying Kit/Bandage/Drink; still track known threat direction.
                let mut cmd = BotInput::default();
                if let Some((_, tpos, _, _)) = ai.known_target {
                    cmd.aim = (tpos - pos).normalize_or_zero();
                } else {
                    cmd.aim = facing;
                }
                out[i] = cmd;
                continue;
            }

            // 4. Distance-Tiered LOD Cadence (full 60 Hz in combat or near any human)
            let near_human = cfg!(test)
                || human_positions
                    .iter()
                    .any(|&hp_pos| hp_pos.distance_squared(pos) <= 560.0 * 560.0);
            if best_target.is_none() && !near_human && ai.think_timer > 0.0 {
                let mut cached = ai.cached_cmd;
                cached.pressed = false;
                cached.jump = false;
                cached.reload = false;
                cached.switch_slot = None;
                cached.throw_grenade = None;
                out[i] = cached;
                continue;
            }
            ai.think_timer = if best_target.is_some() || near_human {
                0.0
            } else {
                0.08
            };

            // 5. Deep Water Safety & Optimal Weapon Slot Selection
            let mut cmd = BotInput::default();
            let target_dist = best_target.map_or(220.0, |(t, _)| pos.distance(t.pos));
            if in_deep && lift <= 0.0 {
                if active_slot != SLOT_SIDEARM
                    && self.fighters[i]
                        .as_ref()
                        .is_some_and(|f| f.loadout.slot(SLOT_SIDEARM).is_some())
                {
                    cmd.switch_slot = Some(SLOT_SIDEARM);
                }
            } else if let Some(best_slot) = self.survival_bot_pick_weapon_slot(i, target_dist)
                && best_slot != active_slot
            {
                cmd.switch_slot = Some(best_slot);
            }

            // 6. Combat Execution (when a hostile target is in sight)
            let has_firearm = self.survival_bot_has_loaded_gun(i);
            if let Some((tgt, _)) = best_target {
                let (active_rounds, reserve, reloading, bullet_speed, weapon, has_active_weapon) = {
                    let f = self.fighters[i].as_ref().unwrap();
                    let active_rounds = f.arm.rounds();
                    let reserve = f
                        .loadout
                        .active_weapon()
                        .and_then(AmmoCaliber::for_weapon)
                        .map_or(0, |c| f.inventory.ammo_count(c));
                    let reloading = f.arm.is_reloading();
                    let bullet_speed = f
                        .arm
                        .settings()
                        .map_or(900.0, |s| s[Field::Speed].max(320.0));
                    (
                        active_rounds,
                        reserve,
                        reloading,
                        bullet_speed,
                        f.slot.weapon,
                        f.loadout.active_weapon().is_some(),
                    )
                };
                let delta = tgt.pos - pos;
                let dist = delta.length().max(1.0);
                let mag_empty = active_rounds == Some(0);

                // Reload if magazine empty & reserve available.
                if mag_empty && reserve > 0 && !reloading && !burning {
                    cmd.reload = true;
                }

                // Ballistic velocity lead + slight human-like Hard micro-dispersion.
                let lead_t = (dist / bullet_speed).clamp(0.0, 0.55);
                let lead_pos = tgt.pos + tgt.vel * lead_t;
                let base_dir = (lead_pos - pos).normalize_or_zero();
                let jitter_angle = ((self.time * 7.3 + i as f32 * 1.9).sin() * 0.028)
                    * (dist / 360.0).clamp(0.35, 1.0);
                let aim_dir = Vec2::from_angle(base_dir.to_angle() + jitter_angle);
                cmd.aim = aim_dir;

                // Defensive Smoke when low HP and taking fire!
                if hp < 58.0
                    && ai.throw_cooldown <= 0.0
                    && self.survival_bot_try_throw(i, GrenadeKind::Smoke, pos + aim_dir * 38.0, &actors)
                {
                    ai.throw_cooldown = 7.5;
                }

                // Fire discipline: check friendly-fire clearance, ammo, range, and weapon type.
                let can_fire = has_firearm
                    && !mag_empty
                    && !reloading
                    && (!in_deep || active_slot == SLOT_SIDEARM)
                    && self.survival_bot_clear_of_allies(i, pos, aim_dir, dist, &actors);
                if can_fire {
                    let is_auto = matches!(
                        weapon,
                        WeaponKind::Carbine
                            | WeaponKind::Akm
                            | WeaponKind::Groza
                            | WeaponKind::Mp5
                            | WeaponKind::Pp19Bizon
                            | WeaponKind::Catalog2
                            | WeaponKind::Mk14
                    );
                    cmd.ads = dist > 105.0 || is_long_range_weapon(weapon);
                    if is_auto {
                        cmd.held = true;
                        cmd.pressed = ai.fire_cooldown <= 0.0;
                        if cmd.pressed {
                            ai.fire_cooldown = 0.08;
                        }
                    } else if ai.fire_cooldown <= 0.0 {
                        cmd.held = true;
                        cmd.pressed = true;
                        ai.fire_cooldown = if is_long_range_weapon(weapon) {
                            0.28
                        } else {
                            0.20
                        };
                    }
                } else if !has_firearm && dist < 44.0 && has_active_weapon {
                    // Desperate melee defense if cornered unarmed.
                    cmd.held = true;
                    cmd.pressed = true;
                }

                // Tactical Strafe / Kite / Cover-Peek movement
                if ai.strafe_timer <= 0.0 {
                    ai.strafe_sign = -ai.strafe_sign;
                    ai.strafe_timer = 0.55 + ((i * 37 + (self.time * 10.0) as usize) % 7) as f32 * 0.12;
                }
                let need_cover = mag_empty || reloading || !has_firearm || (want_med && hp < 52.0);
                if need_cover {
                    // Duck toward nearest walkable sight-breaking tile!
                    let mut best_dir = -base_dir;
                    let mut best_dist = f32::MAX;
                    for dir in [base_dir.perp() * ai.strafe_sign, -base_dir.perp() * ai.strafe_sign, -base_dir] {
                        for step in 1..=3 {
                            let probe = pos + dir * (TILE * step as f32);
                            if self.board.blocked(probe, RADIUS) || self.board.deep(probe) {
                                break;
                            }
                            if !fog::has_line_of_sight(&self.board, probe, tgt.pos, false)
                                && (step as f32) < best_dist
                            {
                                best_dir = dir;
                                best_dist = step as f32;
                            }
                        }
                    }
                    cmd.movement = best_dir;
                    cmd.run = !has_firearm || hp < 45.0;
                } else {
                    let ideal = if is_long_range_weapon(weapon) {
                        285.0
                    } else if is_close_range_weapon(weapon) {
                        105.0
                    } else {
                        195.0
                    };
                    let radial = if dist > ideal + 45.0 {
                        0.45
                    } else if dist < ideal - 40.0 {
                        -0.60
                    } else {
                        0.0
                    };
                    let mut mv = (base_dir.perp() * ai.strafe_sign * 0.80 + base_dir * radial)
                        .normalize_or_zero();
                    // Don't strafe into a wall or deep water.
                    if self.board.blocked(pos + mv * 14.0, RADIUS) || self.board.deep(pos + mv * 14.0) {
                        ai.strafe_sign = -ai.strafe_sign;
                        mv = (base_dir.perp() * ai.strafe_sign * 0.80 - base_dir * 0.25)
                            .normalize_or_zero();
                    }
                    cmd.movement = mv;
                }
                ai.cached_cmd = cmd;
                out[i] = cmd;
                continue;
            }

            // 7. Out-of-LOS Tactical Grenade on Known Enemy Behind Cover
            if let Some((_, tpos, _, ttl)) = ai.known_target
                && ttl > 2.0
                && ai.throw_cooldown <= 0.0
            {
                let d = pos.distance(tpos);
                if (105.0..=210.0).contains(&d) {
                    let threw = self.survival_bot_try_throw(i, GrenadeKind::Frag, tpos, &actors)
                        || self.survival_bot_try_throw(i, GrenadeKind::Incendiary, tpos, &actors);
                    if threw {
                        ai.throw_cooldown = 8.0;
                    }
                }
            }

            // 8. Top-up Reload between Fights
            {
                let f = self.fighters[i].as_ref().unwrap();
                if !burning
                    && !f.arm.is_reloading()
                    && let Some(rounds) = f.arm.rounds()
                    && let Some(cap) = f.arm.settings().map(|s| s.capacity())
                    && rounds * 2 < cap
                    && f.loadout
                        .active_weapon()
                        .and_then(AmmoCaliber::for_weapon)
                        .is_some_and(|c| f.inventory.ammo_count(c) > 0)
                {
                    cmd.reload = true;
                }
            }

            // 9. High-Level Battle Royale Objective Selection (Storm -> Loot/Airdrop -> Hunt -> Rotate)
            let outside_current = zone.radius <= 0.0 || pos.distance(zone.center) > (zone.radius - 56.0).max(24.0);
            let outside_next = pos.distance(zone.target) > (zone.next - 64.0).max(24.0);
            let storm_urgent = outside_current || (outside_next && (zone.moving || zone.seconds < 24.0));

            let needs_gear = self.survival_bot_needs_gear(i);
            let mut objective: Option<(Vec2, bool)> = None; // (world_target, sprint)

            if storm_urgent {
                // Rotate cleanly inside the next safe zone with per-bot radial scatter.
                let angle = (i as f32 * 2.39996) + (self.time * 0.01);
                let safe_r = (zone.next * 0.55).clamp(24.0, 260.0);
                let dest = (zone.target + Vec2::from_angle(angle) * safe_r)
                    .clamp(Vec2::splat(4.0 * TILE), Vec2::splat(self.board.size() - 4.0 * TILE));
                objective = Some((dest, true));
            } else {
                // Check landed airdrop crates nearby inside safe zone.
                if let Some(&crate_pos) = landed_cargos.iter().find(|&&cp| {
                    cp.distance(pos) <= 360.0
                        && cp.distance(zone.center) <= zone.radius
                }) && (has_firearm || crate_pos.distance(pos) < 160.0)
                {
                    objective = Some((crate_pos, true));
                }

                // Check desirable ground loot nearby (weapons, armor upgrades, backpacks, ammo, meds).
                if objective.is_none() && (needs_gear || !has_firearm) {
                    if let Some(loot_pos) = self.survival_bot_find_nearby_loot(i, pos, &zone) {
                        objective = Some((loot_pos, !has_firearm));
                    }
                }

                // Sweep assigned / nearest unvisited house inside safe zone when needing gear.
                if objective.is_none() && (needs_gear || !has_firearm) {
                    if let Some(h_idx) = ai.loot_home_idx {
                        if let Some(site) = all_sites.get(h_idx) {
                            if pos.distance(site.home) < TILE * 3.0 {
                                ai.home_dwell += dt;
                                if ai.home_dwell >= 2.2 {
                                    if h_idx < 128 {
                                        ai.visited_homes |= 1u128 << h_idx;
                                    }
                                    ai.loot_home_idx = None;
                                    ai.home_dwell = 0.0;
                                }
                            }
                        } else {
                            ai.loot_home_idx = None;
                        }
                    }
                    if ai.loot_home_idx.is_none() {
                        ai.home_dwell = 0.0;
                        ai.loot_home_idx = all_sites
                            .iter()
                            .enumerate()
                            .filter(|&(idx, s)| {
                                (idx >= 128 || (ai.visited_homes & (1u128 << idx)) == 0)
                                    && s.home.distance(zone.center) <= (zone.radius - 32.0).max(64.0)
                            })
                            .min_by(|(_, a), (_, b)| {
                                a.home
                                    .distance_squared(pos)
                                    .total_cmp(&b.home.distance_squared(pos))
                            })
                            .map(|(idx, _)| idx);
                    }
                    if let Some(h_idx) = ai.loot_home_idx
                        && let Some(site) = all_sites.get(h_idx)
                    {
                        let target_pt = if pos.distance(site.door) > TILE * 2.2
                            && pos.distance(site.home) > TILE * 3.2
                        {
                            site.door
                        } else {
                            site.home
                        };
                        objective = Some((target_pt, !has_firearm));
                    }
                }

                // Combat-ready: investigate nearby gunshots / squad callouts inside safe zone.
                if objective.is_none()
                    && has_firearm
                    && hp >= 62.0
                    && let Some((sound_p, _)) = ai.heard_pos
                    && sound_p.distance(pos) <= 380.0
                    && sound_p.distance(zone.center) <= zone.radius
                {
                    objective = Some((sound_p, sound_p.distance(pos) > 150.0));
                }

                // Default: patrol / rotate to a tactical cover position inside the next safe circle.
                if objective.is_none() {
                    let need_new_anchor = ai.roam_anchor.is_none_or(|a| {
                        a.distance(pos) < TILE * 2.5
                            || a.distance(zone.target) > (zone.next * 0.85).max(48.0)
                    });
                    if need_new_anchor {
                        let angle = (i as f32 * 2.39996) + (self.time * 0.13);
                        let r = (zone.next * 0.62).clamp(24.0, 320.0);
                        let cand = (zone.target + Vec2::from_angle(angle) * r)
                            .clamp(Vec2::splat(4.0 * TILE), Vec2::splat(self.board.size() - 4.0 * TILE));
                        ai.roam_anchor = Some(
                            snap_walkable(&self.board, cell(cand))
                                .map_or(zone.target, center),
                        );
                    }
                    if let Some(anchor) = ai.roam_anchor {
                        objective = Some((anchor, anchor.distance(pos) > 180.0));
                    }
                }
            }

            // 10. Bounded A* Path Execution + Door Opening + Stuck Recovery
            if let Some(t) = ai.door_to_close {
                let d = center(t).distance(pos);
                if d > 26.0 && d < 43.0 && !self.board.wall(t) && ai.route.last() != Some(&t) {
                    doors_to_toggle.push((i, t, true));
                    ai.door_to_close = None;
                } else if d >= 44.0 {
                    ai.door_to_close = None;
                }
            }

            if let Some((goal_world, sprint)) = objective {
                let here = cell(pos);
                let goal_cell = cell(goal_world);

                // Detect stuck motion and trigger sidestep / low-obstacle jump.
                if pos.distance_squared(ai.last_pos) < 4.0 {
                    ai.stuck_timer += dt;
                    if ai.stuck_timer > 0.45 {
                        let perp = (goal_world - pos).normalize_or_zero().perp() * ai.strafe_sign;
                        ai.strafe_sign = -ai.strafe_sign;
                        ai.unstuck_dir = if perp.length_squared() > 0.1 { perp } else { Vec2::X };
                        ai.unstuck_timer = 0.35;
                        ai.stuck_timer = 0.0;
                        ai.route.clear();
                        cmd.jump = true;
                    }
                } else {
                    ai.stuck_timer = (ai.stuck_timer - dt * 2.0).max(0.0);
                }
                ai.last_pos = pos;

                if ai.unstuck_timer > 0.0 {
                    cmd.movement = ai.unstuck_dir;
                    cmd.aim = ai.unstuck_dir;
                } else if pos.distance(goal_world) <= TILE * 1.4
                    && fog::has_line_of_sight(&self.board, pos, goal_world, false)
                    && !self.board.deep(goal_world)
                {
                    cmd.movement = (goal_world - pos).normalize_or_zero();
                    cmd.run = sprint && !self.board.shallow(pos);
                } else {
                    let need_repath = ai.goal != Some(goal_cell)
                        || (ai.route.is_empty() && ai.repath_timer <= 0.0)
                        || ai.repath_timer <= 0.0
                            && ai
                                .route
                                .last()
                                .is_some_and(|&n| center(n).distance(pos) > TILE * 2.5);
                    if need_repath {
                        ai.goal = Some(goal_cell);
                        ai.route = survival_path(&self.board, here, goal_cell);
                        ai.repath_timer = 0.75;
                    }
                    while ai
                        .route
                        .last()
                        .is_some_and(|&t| center(t).distance(pos) < 10.0)
                    {
                        ai.route.pop();
                    }
                    if let Some(&next_t) = ai.route.last() {
                        if self.board.material_is(next_t, b'd')
                            && self.board.wall(next_t)
                            && pos.distance(center(next_t)) <= 43.0
                        {
                            doors_to_toggle.push((i, next_t, false));
                            ai.door_to_close = Some(next_t);
                        }
                        cmd.movement = (center(next_t) - pos).normalize_or_zero();
                        cmd.run = sprint && !self.board.shallow(pos);
                    } else {
                        // Direct fallback with low-obstacle vault check.
                        let dir = (goal_world - pos).normalize_or_zero();
                        let ahead = cell(pos + dir * (TILE * 0.75));
                        if self.board.material_is(ahead, b'd') && self.board.wall(ahead) {
                            doors_to_toggle.push((i, ahead, false));
                        } else if self.board.is_low_jumpable(ahead) {
                            cmd.jump = true;
                        }
                        cmd.movement = dir;
                        cmd.run = sprint && !self.board.shallow(pos);
                    }
                }

                // Natural sweeping gaze while moving (or orient toward last heard sound).
                if let Some((sp, _)) = ai.heard_pos {
                    cmd.aim = (sp - pos).normalize_or_zero();
                } else if cmd.movement.length_squared() > 0.05 {
                    let sweep = (self.time * 1.4 + i as f32 * 0.9).sin() * 0.42;
                    cmd.aim = Vec2::from_angle(cmd.movement.to_angle() + sweep);
                } else {
                    ai.scan_angle += dt * 1.1;
                    cmd.aim = Vec2::from_angle(ai.scan_angle);
                }
            } else {
                ai.scan_angle += dt * 1.1;
                cmd.aim = Vec2::from_angle(ai.scan_angle);
            }

            ai.cached_cmd = cmd;
            out[i] = cmd;
        }

        // Share fresh sightings among bot squadmates within 420px.
        for (team, spot) in squad_sightings {
            for i in 0..guards::FIRST {
                if self.fighters[i]
                    .as_ref()
                    .is_some_and(|f| f.alive() && f.slot.role.is_bot() && self.team_of(i) == team)
                {
                    let fpos = self.fighters[i].as_ref().unwrap().pos;
                    if fpos.distance(spot) <= 420.0 && bot_ai[i].known_target.is_none() {
                        bot_ai[i].heard_pos = Some((spot, 4.0));
                    }
                }
            }
        }

        // Put `bot_ai` back before door toggles (which may emit sound events into `bot_ai`!).
        self.survival.as_mut().unwrap().bot_ai = bot_ai;
        for (i, t, close) in doors_to_toggle {
            if self.board.wall(t) != close {
                self.toggle_threshold(i, t);
            }
        }
        out
    }

    fn survival_bot_has_loaded_gun(&self, i: usize) -> bool {
        let Some(f) = self.fighters[i].as_ref() else {
            return false;
        };
        for s in [SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM] {
            let Some(entry) = f.loadout.slot(s) else {
                continue;
            };
            let SlotItem::Weapon(w) = entry.item else {
                continue;
            };
            let Some(cal) = AmmoCaliber::for_weapon(w) else {
                continue;
            };
            let mag = if s == f.loadout.active {
                f.arm.rounds().unwrap_or(0)
            } else {
                entry.ammo.unwrap_or(0)
            };
            if mag > 0 || f.inventory.ammo_count(cal) > 0 {
                return true;
            }
        }
        false
    }

    fn survival_bot_pick_weapon_slot(&self, i: usize, target_dist: f32) -> Option<usize> {
        let f = self.fighters[i].as_ref()?;
        let mut best: Option<(usize, i32)> = None;
        for s in [SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM] {
            let Some(entry) = f.loadout.slot(s) else {
                continue;
            };
            let SlotItem::Weapon(w) = entry.item else {
                continue;
            };
            let (has_ammo, mag_bonus) = if let Some(cal) = AmmoCaliber::for_weapon(w) {
                let mag = if s == f.loadout.active {
                    f.arm.rounds().unwrap_or(0)
                } else {
                    entry.ammo.unwrap_or(0)
                };
                let reserve = f.inventory.ammo_count(cal);
                (mag > 0 || reserve > 0, if mag > 0 { 15 } else { 0 })
            } else {
                (true, 0)
            };
            if !has_ammo {
                continue;
            }
            let mut score = weapon_tier(w) + mag_bonus;
            if target_dist > 280.0 && is_long_range_weapon(w) {
                score += 18;
            } else if target_dist < 135.0 && is_close_range_weapon(w) {
                score += 16;
            } else if target_dist < 135.0 && matches!(w, WeaponKind::Rifle | WeaponKind::Frost | WeaponKind::Crossbow) {
                score -= 18;
            }
            if best.is_none_or(|(_, bs)| score > bs) {
                best = Some((s, score));
            }
        }
        best.map(|(s, _)| s)
    }

    fn survival_bot_needs_gear(&self, i: usize) -> bool {
        let Some(f) = self.fighters[i].as_ref() else {
            return false;
        };
        let p1 = f.loadout.slot(SLOT_PRIMARY_1);
        let p2 = f.loadout.slot(SLOT_PRIMARY_2);
        if p1.is_none() || !self.survival_bot_has_loaded_gun(i) {
            return true;
        }
        let low_ammo = p1
            .and_then(|e| match e.item {
                SlotItem::Weapon(w) => AmmoCaliber::for_weapon(w),
                _ => None,
            })
            .is_some_and(|c| f.inventory.ammo_count(c) < 45);
        let meds_count: u8 = f
            .inventory
            .items
            .iter()
            .filter_map(|e| match e.kind {
                InvItemKind::Med(_, c) => Some(c),
                _ => None,
            })
            .sum();
        p2.is_none()
            || low_ammo
            || f.armor.level < ArmorLevel::Lv2
            || f.inventory.backpack.is_none()
            || meds_count < 2
    }

    fn survival_bot_wants_drop(&self, i: usize, item: &DropItem) -> i32 {
        let Some(f) = self.fighters[i].as_ref() else {
            return 0;
        };
        match *item {
            DropItem::Armor(vest) => {
                if vest.level > f.armor.level {
                    90 + (vest.level as i32) * 15
                } else if vest.level == f.armor.level
                    && vest.durability_units
                        > f.armor.durability_units + 20 * u32::from(HEALTH_UNITS_PER_POINT)
                {
                    45
                } else {
                    0
                }
            }
            DropItem::Backpack(kind) => {
                if f.inventory.backpack.is_none_or(|b| kind.tier() > b.tier()) {
                    75 + i32::from(kind.tier()) * 10
                } else {
                    0
                }
            }
            DropItem::Slot(entry) => match entry.item {
                SlotItem::Weapon(w) => {
                    let score = weapon_tier(w);
                    if grenade::is_sidearm_weapon(w) {
                        if f.loadout.slot(SLOT_SIDEARM).is_none() {
                            if self.survival_bot_has_loaded_gun(i) { 18 } else { 55 }
                        } else if let Some(SlotEntry {
                            item: SlotItem::Weapon(cur),
                            ..
                        }) = f.loadout.slot(SLOT_SIDEARM)
                            && score >= weapon_tier(cur) + 10
                        {
                            22
                        } else {
                            0
                        }
                    } else {
                        let p1 = f.loadout.slot(SLOT_PRIMARY_1);
                        let p2 = f.loadout.slot(SLOT_PRIMARY_2);
                        if p1.is_none() {
                            120 + score
                        } else if p2.is_none() {
                            let s1 = match p1.unwrap().item {
                                SlotItem::Weapon(w1) => w1,
                                _ => w,
                            };
                            let comp_bonus = if is_long_range_weapon(w) != is_long_range_weapon(s1) {
                                18
                            } else {
                                0
                            };
                            65 + score / 2 + comp_bonus
                        } else {
                            let w1 = match p1.unwrap().item {
                                SlotItem::Weapon(k) => k,
                                _ => w,
                            };
                            let w2 = match p2.unwrap().item {
                                SlotItem::Weapon(k) => k,
                                _ => w,
                            };
                            let worst = weapon_tier(w1).min(weapon_tier(w2));
                            if score >= worst + 8 {
                                50 + (score - worst) * 2
                            } else {
                                0
                            }
                        }
                    }
                }
                SlotItem::Throwable(kind) => {
                    let owned: u8 = f
                        .inventory
                        .items
                        .iter()
                        .filter_map(|e| match e.kind {
                            InvItemKind::Throwable { kind: k, count } if k == kind => Some(count),
                            _ => None,
                        })
                        .sum::<u8>()
                        + match f.loadout.slot(SLOT_THROWABLE) {
                            Some(SlotEntry {
                                item: SlotItem::Throwable(k),
                                count,
                                ..
                            }) if k == kind => count,
                            _ => 0,
                        };
                    let limit = match kind {
                        GrenadeKind::Frag => 2,
                        GrenadeKind::Smoke => 2,
                        GrenadeKind::Incendiary => 1,
                    };
                    if owned < limit && f.inventory.remaining_capacity() >= 12 {
                        34
                    } else {
                        0
                    }
                }
            },
            DropItem::Ammo { caliber, count } => {
                if count == 0 {
                    return 0;
                }
                let matches_gun = [SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM]
                    .into_iter()
                    .filter_map(|s| f.loadout.slot(s))
                    .any(|e| {
                        matches!(e.item, SlotItem::Weapon(w) if AmmoCaliber::for_weapon(w) == Some(caliber))
                    });
                let cur = f.inventory.ammo_count(caliber);
                let cap = desired_ammo_cap(caliber);
                if matches_gun && cur < cap && f.inventory.remaining_capacity() >= 4 {
                    if cur < 30 { 115 } else { 52 }
                } else if !self.survival_bot_has_loaded_gun(i)
                    && matches!(caliber, AmmoCaliber::Mm556 | AmmoCaliber::Mm762 | AmmoCaliber::Mm9)
                    && cur < 60
                    && f.inventory.remaining_capacity() >= 12
                {
                    26
                } else {
                    0
                }
            }
            DropItem::Med(med, count) => {
                if count == 0 || f.inventory.remaining_capacity() < 5 {
                    return 0;
                }
                let cur: u8 = f
                    .inventory
                    .items
                    .iter()
                    .filter_map(|e| match e.kind {
                        InvItemKind::Med(m, c) if m == med => Some(c),
                        _ => None,
                    })
                    .sum();
                let limit = match med {
                    Medicine::Kit => 3,
                    Medicine::Bandage => 6,
                    Medicine::Drink => 4,
                };
                if cur < limit {
                    if cur == 0 { 60 } else { 32 }
                } else {
                    0
                }
            }
            DropItem::Attachment(att) => {
                for s in [SLOT_PRIMARY_1, SLOT_PRIMARY_2] {
                    if let Some(SlotEntry {
                        item: SlotItem::Weapon(w),
                        attachments,
                        ..
                    }) = f.loadout.slot(s)
                        && self.profiles.allows(w, att)
                    {
                        let existing = attachments.get(att.slot());
                        if existing.is_none_or(|cur| {
                            attachment_score(w, att) > attachment_score(w, cur) + 3
                        }) {
                            return 42;
                        }
                    }
                }
                0
            }
        }
    }

    fn survival_bot_find_nearby_loot(&self, i: usize, pos: Vec2, zone: &Zone) -> Option<Vec2> {
        let mut best: Option<(Vec2, f32)> = None;
        for d in &self.drops {
            if d.landing.is_some() {
                continue;
            }
            let dist = pos.distance(d.pos);
            if dist > 260.0 || d.pos.distance(zone.center) > zone.radius {
                continue;
            }
            let value = self.survival_bot_wants_drop(i, &d.item);
            if value <= 0 {
                continue;
            }
            let score = value as f32 - dist * 0.35 + if d.death.is_some() { 20.0 } else { 0.0 };
            if best.is_none_or(|(_, bs)| score > bs) {
                best = Some((d.pos, score));
            }
        }
        best.map(|(p, _)| p)
    }

    /// Picks up all desirable reachable ground drops around `pos`, updating armor, backpack,
    /// weapons, attachments, ammo, meds, and throwables via the exact same rules as players.
    fn survival_bot_loot_nearby(&mut self, i: usize, pos: Vec2) {
        let mut equipped_weapon: Option<WeaponKind> = None;
        let mut displaced_items: Vec<DropItem> = Vec::new();
        let mut idx = 0usize;
        let mut taken_this_tick = 0usize;
        while idx < self.drops.len() && taken_this_tick < 3 {
            let d = &self.drops[idx];
            if d.landing.is_some() || !self.loot_reachable(pos, d.pos) {
                idx += 1;
                continue;
            }
            if self.survival_bot_wants_drop(i, &d.item) <= 0 {
                idx += 1;
                continue;
            }
            let drop_item = self.drops[idx].item;
            let mut consume_drop = false;
            let mut updated_drop: Option<DropItem> = None;

            match drop_item {
                DropItem::Armor(vest) => {
                    let f = self.fighters[i].as_mut().unwrap();
                    let old = f.armor;
                    f.armor = vest;
                    if old.is_intact() {
                        displaced_items.push(DropItem::Armor(old));
                    }
                    consume_drop = true;
                }
                DropItem::Backpack(kind) => {
                    let f = self.fighters[i].as_mut().unwrap();
                    let (old, spilled) = f.inventory.equip_backpack(kind);
                    if let Some(old_bp) = old {
                        displaced_items.push(DropItem::Backpack(old_bp));
                    }
                    for sp in spilled {
                        displaced_items.push(sp.to_drop_item());
                    }
                    consume_drop = true;
                }
                DropItem::Ammo { caliber, count } => {
                    let f = self.fighters[i].as_mut().unwrap();
                    let cap = desired_ammo_cap(caliber);
                    let cur = f.inventory.ammo_count(caliber);
                    let want = count.min(cap.saturating_sub(cur));
                    if want > 0 {
                        let rem_from_add = f
                            .inventory
                            .add_item(InvItemKind::Ammo {
                                caliber,
                                count: want,
                            })
                            .map_or(0, |r| match r {
                                InvItemKind::Ammo { count: c, .. } => c,
                                _ => 0,
                            });
                        let took = want.saturating_sub(rem_from_add);
                        if took > 0 {
                            let left = count - took;
                            if left == 0 {
                                consume_drop = true;
                            } else {
                                updated_drop = Some(DropItem::Ammo {
                                    caliber,
                                    count: left,
                                });
                            }
                        }
                    }
                }
                DropItem::Med(med, count) => {
                    let f = self.fighters[i].as_mut().unwrap();
                    let rem = f.inventory.add_item(InvItemKind::Med(med, count));
                    match rem {
                        None => consume_drop = true,
                        Some(InvItemKind::Med(m, left)) if left < count => {
                            updated_drop = Some(DropItem::Med(m, left));
                        }
                        _ => {}
                    }
                }
                DropItem::Attachment(att) => {
                    let mut installed = false;
                    let mut popped = None;
                    let mut hit_active = false;
                    {
                        let f = self.fighters[i].as_mut().unwrap();
                        for s in [SLOT_PRIMARY_1, SLOT_PRIMARY_2] {
                            if let Some(entry) = f.loadout.slots[s].as_mut()
                                && let SlotItem::Weapon(w) = entry.item
                                && self.profiles.allows(w, att)
                            {
                                let existing = entry.attachments.get(att.slot());
                                if existing.is_none_or(|cur| {
                                    attachment_score(w, att) > attachment_score(w, cur) + 3
                                }) {
                                    let mut enabled = [false; 6];
                                    enabled[att.slot().index()] = true;
                                    if let Ok(prev) = entry.attachments.install(att, enabled) {
                                        popped = prev;
                                        installed = true;
                                        hit_active = s == f.loadout.active;
                                        break;
                                    }
                                }
                            }
                        }
                        if hit_active {
                            f.fit_active();
                        }
                    }
                    if installed {
                        consume_drop = true;
                        if let Some(old_att) = popped {
                            displaced_items.push(DropItem::Attachment(old_att));
                        }
                    }
                }
                DropItem::Slot(entry) => match entry.item {
                    SlotItem::Throwable(kind) => {
                        let f = self.fighters[i].as_mut().unwrap();
                        if f.loadout.slots[SLOT_THROWABLE].is_none() {
                            f.loadout.slots[SLOT_THROWABLE] = Some(entry);
                            consume_drop = true;
                        } else {
                            let rem = f.inventory.add_item(InvItemKind::Throwable {
                                kind,
                                count: entry.count,
                            });
                            match rem {
                                None => consume_drop = true,
                                Some(InvItemKind::Throwable { count: left, .. })
                                    if left < entry.count =>
                                {
                                    updated_drop = Some(DropItem::Slot(SlotEntry::throwable(
                                        kind, left,
                                    )));
                                }
                                _ => {}
                            }
                        }
                    }
                    SlotItem::Weapon(w) => {
                        let f = self.fighters[i].as_mut().unwrap();
                        let target_slot = if grenade::is_sidearm_weapon(w) {
                            SLOT_SIDEARM
                        } else if f.loadout.slots[SLOT_PRIMARY_1].is_none() {
                            SLOT_PRIMARY_1
                        } else if f.loadout.slots[SLOT_PRIMARY_2].is_none() {
                            SLOT_PRIMARY_2
                        } else {
                            let t1 = match f.loadout.slots[SLOT_PRIMARY_1].unwrap().item {
                                SlotItem::Weapon(k) => weapon_tier(k),
                                _ => 0,
                            };
                            let t2 = match f.loadout.slots[SLOT_PRIMARY_2].unwrap().item {
                                SlotItem::Weapon(k) => weapon_tier(k),
                                _ => 0,
                            };
                            if t1 <= t2 {
                                SLOT_PRIMARY_1
                            } else {
                                SLOT_PRIMARY_2
                            }
                        };
                        let had_active = f.loadout.active_weapon().is_some();
                        if target_slot == f.loadout.active
                            && let Some(rounds) = f.arm.rounds()
                        {
                            f.loadout.set_active_ammo(rounds);
                        }
                        let mut incoming = entry;
                        if let Some(mut old) = f.loadout.slots[target_slot].replace(incoming) {
                            // Transfer compatible attachments from replaced gun to new gun!
                            for slot_kind in AttachmentSlot::ALL {
                                if incoming.attachments.get(slot_kind).is_none()
                                    && let Some(att) = old.attachments.get(slot_kind)
                                    && self.profiles.allows(w, att)
                                {
                                    old.attachments.remove(slot_kind);
                                    let mut enabled = [false; 6];
                                    enabled[slot_kind.index()] = true;
                                    let _ = incoming.attachments.install(att, enabled);
                                }
                            }
                            f.loadout.slots[target_slot] = Some(incoming);
                            displaced_items.push(DropItem::Slot(old));
                        }
                        if !had_active || target_slot == f.loadout.active {
                            f.loadout.active = target_slot;
                            f.reset_special();
                            f.slot.weapon = w;
                            f.arm = Arm::new_with_ammo(w, incoming.ammo, &self.tuning, &self.profiles);
                            f.restore_mode();
                            equipped_weapon = Some(w);
                        }
                        consume_drop = true;
                    }
                },
            }

            if consume_drop {
                self.drops.swap_remove(idx);
                taken_this_tick += 1;
            } else if let Some(new_item) = updated_drop {
                self.drops[idx].item = new_item;
                taken_this_tick += 1;
                idx += 1;
            } else {
                idx += 1;
            }
        }

        for item in displaced_items {
            self.place_loot(pos, pos, item, None);
        }
        if let Some(w) = equipped_weapon {
            self.cues.push((i, WeaponCue::Action(SoundCue::Equip(w))));
        }
    }

    fn survival_bot_try_throw(
        &mut self,
        i: usize,
        kind: GrenadeKind,
        target: Vec2,
        actors: &[ActorSnap],
    ) -> bool {
        let my_team = self.team_of(i);
        // Never throw Frag or Incendiary onto teammates or self.
        if kind != GrenadeKind::Smoke
            && actors
                .iter()
                .any(|a| a.team == my_team && a.pos.distance(target) < 95.0)
        {
            return false;
        }
        let pos = self.fighters[i].as_ref().unwrap().pos;
        let f = self.fighters[i].as_mut().unwrap();
        let consumed = if let Some(SlotEntry {
            item: SlotItem::Throwable(k),
            count,
            ..
        }) = f.loadout.slots[SLOT_THROWABLE]
            && k == kind
            && count > 0
        {
            if count > 1 {
                f.loadout.slots[SLOT_THROWABLE].as_mut().unwrap().count -= 1;
            } else {
                f.loadout.slots[SLOT_THROWABLE] = None;
            }
            true
        } else if let Some(bag_idx) = f.inventory.items.iter().position(
            |e| matches!(e.kind, InvItemKind::Throwable { kind: k, count: 1.. } if k == kind),
        ) {
            if let InvItemKind::Throwable { count, .. } = &mut f.inventory.items[bag_idx].kind {
                *count -= 1;
                if *count == 0 {
                    f.inventory.items.remove(bag_idx);
                }
            }
            true
        } else {
            false
        };
        if !consumed {
            return false;
        }
        self.grenades
            .spawn_throw_with_fuse(Some(i), kind, pos, target, Vec2::ZERO, None);
        self.cues.push((i, WeaponCue::Action(SoundCue::GrenadeThrow)));
        true
    }

    fn survival_bot_clear_of_allies(
        &self,
        i: usize,
        pos: Vec2,
        dir: Vec2,
        target_dist: f32,
        actors: &[ActorSnap],
    ) -> bool {
        let my_team = self.team_of(i);
        for a in actors {
            if a.slot == i || a.team != my_team {
                continue;
            }
            let to_ally = a.pos - pos;
            let along = to_ally.dot(dir);
            if along > 0.0 && along < target_dist {
                let perp = to_ally.perp_dot(dir).abs();
                if perp < RADIUS * 2.2 {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        editor::ruins::Ruin,
        game::Game,
        net::protocol::SIM_STEP,
    };

    #[test]
    fn survival_duo_and_squad_never_put_bots_on_human_team() {
        for preset in [
            TeamPreset::Solo,
            TeamPreset::Duo,
            TeamPreset::Squad,
            TeamPreset::Custom,
        ] {
            for human_count in [1usize, 2, 3, 4, 5, 6] {
                let Map::Skirmish(mut setup) = super::super::solo_on(Ruin::Delta) else {
                    unreachable!()
                };
                setup.seed = 4201 + human_count as u64;
                setup.rules.team_preset = preset;
                let human_slot = setup.slots[0];
                for i in 0..human_count {
                    setup.slots[i] = human_slot;
                    setup.rules.teams[i] = (i / 2) as u8;
                }
                super::super::backfill_survival_slots(&mut setup.slots, &[false; MAX_SLOTS]);

                let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
                let b = g.battle.as_mut().unwrap();
                b.begin_airlift();
                assert_eq!(b.survivors(), guards::FIRST);

                let human_teams: Vec<u8> = (0..human_count).map(|i| b.team_of(i)).collect();
                for i in human_count..guards::FIRST {
                    let f = b.fighters[i].as_ref().expect("backfilled bot");
                    assert_eq!(f.slot.role, Role::Bot(Level::Hard));
                    assert!(
                        !human_teams.contains(&b.team_of(i)),
                        "preset={preset:?} humans={human_count} bot slot {i} shared team {} with humans {human_teams:?}",
                        b.team_of(i)
                    );
                    assert!(!b.same_team(i, guards::FIRST));
                }
                if preset == TeamPreset::Duo && human_count == 2 {
                    assert_eq!(b.team_of(0), b.team_of(1));
                }
                if preset == TeamPreset::Squad && human_count == 3 {
                    assert_eq!(b.team_of(0), b.team_of(1));
                    assert_eq!(b.team_of(1), b.team_of(2));
                }
            }
        }
    }

    #[test]
    fn survival_solo_filled_24_contestants_airlift_and_lifecycle() {
        for ruin in [Ruin::Delta, Ruin::Archipelago, Ruin::Frost] {
            let Map::Skirmish(mut setup) = super::super::solo_filled(ruin) else {
                unreachable!()
            };
            setup.seed = 7771;
            let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
            let b = g.battle.as_mut().unwrap();
            for i in 1..guards::FIRST {
                assert_eq!(
                    b.fighters[i].as_ref().unwrap().slot.role,
                    Role::Bot(Level::Hard)
                );
                assert!(b.slot_name(i).is_some());
                assert!(!b.same_team(0, i));
                assert!(!b.same_team(i, guards::FIRST));
            }
            b.enable_server_authoritative();
            b.begin_airlift();
            assert_eq!(b.survivors(), 24, "{ruin:?} initial contestants");
            {
                let route = b.flight().expect("airlift active");
                assert_eq!(route.crew.len(), 24, "{ruin:?} all 24 board transport");
            }
            let distinct_targets: std::collections::HashSet<(i32, i32)> = b
                .survival
                .as_ref()
                .unwrap()
                .bot_ai[1..guards::FIRST]
                .iter()
                .filter_map(|ai| ai.drop_target.map(|p| (p.x as i32 / 32, p.y as i32 / 32)))
                .collect();
            assert!(
                distinct_targets.len() >= 10,
                "{ruin:?} bots should disperse across compounds, got {}",
                distinct_targets.len()
            );

            // Simulate until all 24 contestants touch down (max 75s), then 22s of ground looting & combat.
            let mut air_ticks = 0usize;
            while b.flight().is_some() && air_ticks < 4500 {
                if air_ticks == 60 {
                    b.set_slot_input(
                        0,
                        BotInput {
                            jump: true,
                            run: true,
                            ..Default::default()
                        },
                    );
                } else {
                    b.set_slot_input(
                        0,
                        BotInput {
                            run: true,
                            ..Default::default()
                        },
                    );
                }
                b.update(None, SIM_STEP);
                air_ticks += 1;
            }
            assert!(
                b.flight().is_none(),
                "{ruin:?} all 24 contestants must finish parachuting within 75s (remaining: {:?})",
                b.flight().map(|r| r.crew.len())
            );
            for _ in 0..1320 {
                b.set_slot_input(0, BotInput::default());
                b.update(None, SIM_STEP);
            }
            let mut landed_bots = 0usize;
            let mut armed_bots = 0usize;
            for i in 1..guards::FIRST {
                let f = b.fighters[i].as_ref().unwrap();
                if f.alive() {
                    landed_bots += 1;
                    assert!(
                        !b.board.blocked(f.pos, RADIUS),
                        "{ruin:?} bot {i} stuck in obstacle at {:?}",
                        f.pos
                    );
                    if f.loadout.active_weapon().is_some() {
                        armed_bots += 1;
                    }
                }
            }
            assert!(
                landed_bots >= 10,
                "{ruin:?} expected living bots on ground, got {landed_bots}"
            );
            if ruin == Ruin::Delta {
                assert!(
                    armed_bots >= 8,
                    "Delta Survival Hard bots should open doors & loot firearms, got {armed_bots}/{landed_bots}"
                );
            }
        }
    }
}
