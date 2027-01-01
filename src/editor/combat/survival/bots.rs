//! Hard-difficulty Battle Royale contestant AI for Survival mode (`0..guards::FIRST`).
//!
//! Full fair-play tactical lifecycle:
//! 1. Transport plane drop planning & parachute steering (`sites::approaches` + `navigation::Course`),
//!    with tight compound clustering for Duo/Squad bot teams.
//! 2. Fast house sweeping, door opening, weapon/armor/backpack/ammo/med/grenade/attachment looting,
//!    and aggressive airdrop / death-crate upgrading.
//! 3. Safe-zone rotation, storm evacuation, and active grenade / fire / bullet dodging.
//! 4. PUBG-style healing (Bandage/Kit to 70% + proactive Tier 3/4 Energy Drink boost to 100%).
//! 5. High-skill Hard combat: 120° FOV + smoke + LOS + instant hit-reflex turn, tight ballistic lead,
//!    true max-RPM auto & semi-auto fire control, dry-mag close-range weapon swap, 8-dir cover-peeking,
//!    and Duo/Squad coordination (shared contact board, focus-fire, pincer flanking, buddy cover-heal).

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
    reflex_aim: Option<(Vec2, f32)>,
    tap_phase: bool,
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
            reflex_aim: None,
            tap_phase: false,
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
            SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Explosion => 520.0,
            SoundKind::Grenade | SoundKind::Reload | SoundKind::Crate => 280.0,
            SoundKind::RunStep => 195.0,
            SoundKind::WalkStep => 115.0,
            _ => 140.0,
        };
        let dist = event.pos.distance(my_pos);
        if dist <= priority_range {
            let ttl = match event.kind {
                SoundKind::Gunshot | SoundKind::HeavyShot | SoundKind::Explosion => 6.0,
                _ => 4.0,
            };
            let replace = self
                .heard_pos
                .is_none_or(|(old, old_ttl)| old_ttl < 1.8 || dist < old.distance(my_pos) + 45.0);
            if replace {
                self.heard_pos = Some((event.pos, ttl));
                if dist <= 240.0 {
                    if let Some(dir) = (event.pos - my_pos).try_normalize() {
                        self.reflex_aim = Some((dir, 0.9));
                    }
                }
                self.think_timer = 0.0;
            }
        }
    }

    pub(crate) fn on_hit(&mut self, from_dir: Vec2, my_pos: Vec2) {
        if let Some(dir) = from_dir.try_normalize() {
            // `from_dir` points along bullet travel; snap-turn immediately toward the shooter!
            let look_dir = -dir;
            let threat = my_pos + look_dir * 180.0;
            self.heard_pos = Some((threat, 6.0));
            self.reflex_aim = Some((look_dir, 1.4));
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
        Carbine => 90,
        Akm => 89,
        M16A4 => 86,
        Slr => 86,
        Mini14 => 85,
        Mp5 => 83,
        Pp19Bizon => 81,
        Catalog2 => 80,
        Rifle => 78,
        S12K => 76,
        Shotgun => 70,
        S686 => 68,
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

fn is_full_auto_weapon(kind: WeaponKind) -> bool {
    matches!(
        kind,
        WeaponKind::Carbine
            | WeaponKind::Akm
            | WeaponKind::Groza
            | WeaponKind::Mp5
            | WeaponKind::Pp19Bizon
            | WeaponKind::Catalog2
            | WeaponKind::Mk14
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
/// (Duo/Squad bot teams cluster tightly in the same compound; rival teams spread across the map).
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

    // Prefer faster Dive/Standard drops so rival bots hit the ground briskly.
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

    // Group bots by team so Duo/Squad bot teammates drop tightly into the same compound.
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
            // Squadmate: land within 12 tiles (~384px) of squad leader's house for instant backup!
            candidates
                .iter()
                .filter(|(_, s, _)| {
                    s.pad.distance(anchor_pad) <= TILE * 12.0
                        && !used_sites
                            .iter()
                            .any(|&u| u.distance_squared(s.pad) < (TILE * 1.6).powi(2))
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
            let jitter = (roll.next() % 80) as f32 * 0.0025; // Tight 0..0.20s squad jump sync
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
            let early_open = ai.drop_strategy == 2
                && !ai.drop_opened
                && jumper.elapsed >= ARM_DELAY + 0.06
                && delta.length() > TILE * 10.0;
            if early_open {
                ai.drop_opened = true;
            }
            let dive = ai.drop_strategy == 0 || delta.length() < TILE * 4.0;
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
            let dive = delta.length() < TILE * 3.5;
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
    hp: f32,
    team: u8,
    concealed: bool,
    is_guard: bool,
    reloading: bool,
    using_med: bool,
    last_hurt: f32,
    armed: bool,
}

/// Per-team Duo/Squad tactical coordination state computed once per tick from fair squad sightings.
#[derive(Clone)]
struct SquadPlan {
    members: Vec<usize>,
    leader: usize,
    centroid: Vec2,
    focus_target: Option<ActorSnap>,
    callout_pos: Option<Vec2>,
    hurt_ally: Option<(usize, Vec2)>,
    distress_pos: Option<Vec2>,
}

#[derive(Clone, Copy, PartialEq)]
enum SquadRole {
    Solo,
    /// Healthy teammate covering an injured / healing squadmate.
    CoverMedic(Vec2),
    /// Holds cover & suppresses / focus-fires the squad primary target.
    Anchor,
    /// Executes a wide left (`+1.0`) or right (`-1.0`) pincer flank around the focus target!
    Flanker(f32),
    /// Follows squad formation near leader while holding off-angle security.
    Formation(Vec2),
}

impl Battle {
    /// Computes authoritative ground-combat & Battle Royale survival actions for all
    /// living contestant bots (`0..guards::FIRST`), including full Duo/Squad coordination.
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
        let bal = crate::balance::combat_balance();

        // Pre-pass 0: Active hazards (live Frag/Incendiary grenades + active fire patches).
        let mut hazard_circles: Vec<(Vec2, f32)> = Vec::with_capacity(24);
        for g in &self.grenades.active {
            if matches!(g.kind, GrenadeKind::Frag | GrenadeKind::Incendiary) && g.fuse < 2.6 {
                let rad = match g.kind {
                    GrenadeKind::Frag => bal.frag_radius + 26.0,
                    GrenadeKind::Incendiary => bal.fire_spread_radius + 20.0,
                    GrenadeKind::Smoke => 0.0,
                };
                hazard_circles.push((g.pos, rad));
            }
        }
        for fz in &self.grenades.fires {
            for patch in fz.active_patch_positions().take(12) {
                hazard_circles.push((patch, grenade::FIRE_CELL * 1.45));
            }
        }

        // Pre-pass 1: Snapshot living grounded actors (contestants + guards).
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
            let armed = i < guards::FIRST && self.survival_bot_has_loaded_gun(i);
            actors.push(ActorSnap {
                slot: i,
                pos: f.pos,
                vel: f.velocity,
                hp: f.hp,
                team: self.team_of(i),
                concealed: f.concealed(),
                is_guard: i >= guards::FIRST,
                reloading: f.arm.is_reloading(),
                using_med: f.inventory.treatment.using.is_some(),
                last_hurt: f.last_hurt,
                armed,
            });
        }

        let (zone, landed_cargos, mut bot_ai, mut custom_bots, squad_radio_prev) = {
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
            let custom = std::mem::replace(
                &mut round.custom_bots,
                std::array::from_fn(|_| None),
            );
            let radio = std::mem::take(&mut round.squad_radio_prev);
            (zone, cargos, ai, custom, radio)
        };
        let has_any_custom = custom_bots.iter().any(Option::is_some);
        let homes_sdk: Vec<crate::bots::survival_sdk::HouseSite> = if has_any_custom {
            all_sites
                .iter()
                .enumerate()
                .map(|(index, s)| crate::bots::survival_sdk::HouseSite {
                    index,
                    home: s.home,
                    door: s.door,
                    pad: s.pad,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut next_squad_radio: Vec<(u8, crate::bots::survival_sdk::SquadRadio)> = Vec::new();

        // Pre-pass 2: Fair 120° FOV + smoke + LOS vision scan for every living contestant bot
        // BEFORE building SquadPlans so Duo/Squad teammates share live contacts on the same tick!
        let mut direct_sight: [Option<ActorSnap>; guards::FIRST] = [None; guards::FIRST];
        for i in 0..guards::FIRST {
            if airborne[i] || custom_bots[i].is_some() {
                continue;
            }
            let Some(f) = self.fighters[i]
                .as_ref()
                .filter(|f| f.alive() && f.slot.role.is_bot())
            else {
                continue;
            };
            if f.smoke_blind > 0.0 {
                continue;
            }
            let pos = f.pos;
            let facing = f.facing;
            let lift = f.lift;
            let my_team = self.team_of(i);
            let sight_range = if f.loadout.active_weapon().is_some_and(is_long_range_weapon) {
                580.0
            } else {
                475.0
            };

            let mut best: Option<(ActorSnap, f32)> = None;
            for &other in &actors {
                if other.slot == i || other.team == my_team || other.concealed {
                    continue;
                }
                let dist = pos.distance(other.pos);
                if dist > sight_range {
                    continue;
                }
                let visible = (dist <= 62.0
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
                // Hard target priority: low-HP / reloading rivals first, distant guards lower.
                let score = dist
                    - (100.0 - other.hp).clamp(0.0, 100.0) * 1.15
                    - if other.reloading { 45.0 } else { 0.0 }
                    + if other.is_guard { 95.0 } else { 0.0 };
                if best.is_none_or(|(_, bs)| score < bs) {
                    best = Some((other, score));
                }
            }
            if let Some((tgt, _)) = best {
                direct_sight[i] = Some(tgt);
                bot_ai[i].known_target = Some((tgt.slot, tgt.pos, tgt.vel, 5.5));
                bot_ai[i].heard_pos = Some((tgt.pos, 5.5));
                bot_ai[i].reflex_aim = None;
            }
        }

        // Pre-pass 3: Build Duo/Squad Tactical Coordination Plans for multi-bot teams (`members >= 2`).
        let mut squad_plans: HashMap<u8, SquadPlan> = HashMap::new();
        for &a in &actors {
            if a.slot >= guards::FIRST || !self.fighters[a.slot].as_ref().is_some_and(|f| f.slot.role.is_bot()) {
                continue;
            }
            squad_plans
                .entry(a.team)
                .or_insert_with(|| SquadPlan {
                    members: Vec::with_capacity(4),
                    leader: a.slot,
                    centroid: Vec2::ZERO,
                    focus_target: None,
                    callout_pos: None,
                    hurt_ally: None,
                    distress_pos: None,
                })
                .members
                .push(a.slot);
        }
        for plan in squad_plans.values_mut() {
            if plan.members.len() < 2 {
                continue;
            }
            let mut sum_pos = Vec2::ZERO;
            let mut best_leader = (plan.members[0], -1i32);
            let mut focus_best: Option<(ActorSnap, f32)> = None;
            let mut callout: Option<(Vec2, f32)> = None;

            for &m in &plan.members {
                let snap = actors.iter().find(|a| a.slot == m).copied().unwrap();
                sum_pos += snap.pos;
                let leader_score = if snap.armed { 1000 } else { 0 } + snap.hp as i32;
                if leader_score > best_leader.1 {
                    best_leader = (m, leader_score);
                }
                if (snap.using_med || snap.hp < 52.0)
                    && plan
                        .hurt_ally
                        .is_none_or(|(_, old_p)| snap.hp < old_p.length().min(52.0))
                {
                    plan.hurt_ally = Some((m, snap.pos));
                }
                if self.time - snap.last_hurt < 2.6 && self.time > 1.0 {
                    plan.distress_pos = Some(snap.pos);
                }
                if let Some((hp_p, ttl)) = bot_ai[m].heard_pos
                    && callout.is_none_or(|(_, best_ttl)| ttl > best_ttl)
                {
                    callout = Some((hp_p, ttl));
                }
            }
            plan.leader = best_leader.0;
            plan.centroid = sum_pos / plan.members.len() as f32;
            plan.callout_pos = callout.map(|(p, _)| p);

            // Pick a single Squad Focus-Fire Target from all squadmates' live sightings!
            for &m in &plan.members {
                if let Some(tgt) = direct_sight[m] {
                    let dist = plan.centroid.distance(tgt.pos);
                    let score = dist * 0.45
                        - (100.0 - tgt.hp).clamp(0.0, 100.0) * 1.45
                        - if tgt.reloading { 40.0 } else { 0.0 }
                        + if tgt.is_guard { 85.0 } else { 0.0 };
                    if focus_best.is_none_or(|(_, bs)| score < bs) {
                        focus_best = Some((tgt, score));
                    }
                }
            }
            plan.focus_target = focus_best.map(|(t, _)| t);

            // Immediately broadcast squad focus target / distress callout to all squadmates!
            for &m in &plan.members {
                if let Some(ft) = plan.focus_target {
                    let m_pos = actors.iter().find(|a| a.slot == m).map_or(plan.centroid, |a| a.pos);
                    if m_pos.distance(ft.pos) <= 560.0 {
                        if direct_sight[m].is_none() {
                            bot_ai[m].known_target = Some((ft.slot, ft.pos, ft.vel, 4.5));
                            bot_ai[m].heard_pos = Some((ft.pos, 4.5));
                        }
                        bot_ai[m].think_timer = 0.0;
                    }
                } else if let Some(cp) = plan.callout_pos {
                    let m_pos = actors.iter().find(|a| a.slot == m).map_or(plan.centroid, |a| a.pos);
                    if m_pos.distance(cp) <= 440.0 && bot_ai[m].heard_pos.is_none() {
                        bot_ai[m].heard_pos = Some((cp, 3.8));
                    }
                }
            }
        }

        let mut doors_to_toggle: Vec<(usize, IVec2, bool)> = Vec::new();
        let mut boat_toggles: Vec<usize> = Vec::new();
        let mut bot_helms = [Vec2::ZERO; guards::FIRST];

        for i in 0..guards::FIRST {
            if airborne[i] {
                continue;
            }
            if let Some(ctrl) = custom_bots[i].as_mut() {
                if self.fighters[i]
                    .as_ref()
                    .is_some_and(|f| f.alive() && f.slot.role.is_bot())
                {
                    out[i] = self.drive_custom_survival_bot(
                        i,
                        dt,
                        survey,
                        &zone,
                        &homes_sdk,
                        &smoke,
                        &actors,
                        &airborne,
                        &landed_cargos,
                        &squad_radio_prev,
                        ctrl.as_mut(),
                        &mut doors_to_toggle,
                        &mut next_squad_radio,
                    );
                }
                continue;
            }
            let Some((pos, facing, hp, burning, in_deep, lift, active_slot, last_hurt)) =
                self.fighters[i].as_ref().and_then(|f| {
                    (f.alive() && f.slot.role.is_bot()).then_some((
                        f.pos,
                        f.facing,
                        f.hp,
                        f.burn.is_burning(),
                        self.board.deep(f.pos),
                        f.lift,
                        f.loadout.active,
                        f.last_hurt,
                    ))
                })
            else {
                continue;
            };

            let my_team = self.team_of(i);
            let ai = &mut bot_ai[i];
            ai.repath_timer = (ai.repath_timer - dt).max(0.0);
            ai.throw_cooldown = (ai.throw_cooldown - dt).max(0.0);
            ai.strafe_timer = (ai.strafe_timer - dt).max(0.0);
            ai.unstuck_timer = (ai.unstuck_timer - dt).max(0.0);
            ai.think_timer = (ai.think_timer - dt).max(0.0);
            ai.tap_phase = !ai.tap_phase;

            // Archipelago small-boat piloting & passenger gunplay when already aboard a launch!
            if survey == delta::Survey::Archipelago
                && let Some(boat) = self.vessel(i)
            {
                let is_driver = boat.seats[0] == Some(i as u8);
                let boat_pos = boat.pos();
                let boat_speed = boat.speed;
                let dist_zone = boat_pos.distance(zone.target);
                let near_dry_shore = (-3..=3).any(|dy| {
                    (-3..=3).any(|dx| {
                        let q = cell(boat_pos) + ivec2(dx, dy);
                        self.board.in_bounds(q)
                            && !self.board.water(center(q))
                            && !self.board.blocked(center(q), RADIUS)
                            && center(q).distance(boat_pos) <= 120.0
                    })
                });
                let inside_safe_shore = near_dry_shore
                    && dist_zone <= (zone.next - 48.0).max(260.0)
                    && boat_pos.distance(zone.center) <= zone.radius;
                let should_leave = inside_safe_shore && (dist_zone < 340.0 || boat_speed < 25.0);
                if is_driver {
                    if should_leave {
                        bot_helms[i] = Vec2::ZERO;
                        if boat_speed < 55.0 {
                            boat_toggles.push(i);
                        }
                    } else {
                        let desired = (zone.target - boat_pos).normalize_or_zero();
                        let base_ang = desired.to_angle();
                        let mut best_dir = desired;
                        for deg in [0.0f32, 28.0, -28.0, 58.0, -58.0, 92.0, -92.0, 130.0, -130.0] {
                            let cand = Vec2::from_angle(base_ang + deg.to_radians());
                            if fleet::clear(&self.board, boat_pos + cand * 42.0)
                                && fleet::clear(&self.board, boat_pos + cand * 84.0)
                            {
                                best_dir = cand;
                                break;
                            }
                        }
                        bot_helms[i] = best_dir;
                    }
                }
                let mut cmd = BotInput::default();
                if let Some(tgt) = direct_sight[i] {
                    let aim_dir = (tgt.pos - pos).normalize_or_zero();
                    cmd.aim = aim_dir;
                    if self.survival_bot_has_loaded_gun(i)
                        && self.survival_bot_clear_of_allies(i, pos, aim_dir, pos.distance(tgt.pos), &actors)
                    {
                        cmd.held = true;
                        cmd.pressed = ai.tap_phase;
                    }
                } else {
                    cmd.aim = if bot_helms[i].length_squared() > 0.01 {
                        bot_helms[i]
                    } else {
                        facing
                    };
                }
                out[i] = cmd;
                continue;
            }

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
            if let Some((_, ttl)) = &mut ai.reflex_aim {
                *ttl -= dt;
                if *ttl <= 0.0 {
                    ai.reflex_aim = None;
                }
            }

            // Pick direct target: prefer squad's focus-fire target if we ALSO have clear LOS to it!
            let squad_plan = squad_plans.get(&my_team).filter(|p| p.members.len() >= 2);
            let mut best_target = direct_sight[i];
            if let Some(plan) = squad_plan
                && let Some(ft) = plan.focus_target
                && best_target.is_some_and(|bt| bt.slot != ft.slot)
                && pos.distance(ft.pos) <= 500.0
                && fog::has_los_with_smoke(&self.board, pos, ft.pos, lift > 0.0, &smoke)
            {
                best_target = Some(ft);
            }

            // Compute this bot's Duo/Squad tactical role!
            let squad_role = if let Some(plan) = squad_plan {
                let rank = plan.members.iter().position(|&m| m == i).unwrap_or(0);
                if let Some((hurt_slot, hurt_pos)) = plan.hurt_ally
                    && hurt_slot != i
                    && hp >= 65.0
                    && pos.distance(hurt_pos) <= 260.0
                    && (plan.focus_target.is_some() || plan.distress_pos.is_some())
                {
                    SquadRole::CoverMedic(hurt_pos)
                } else if plan.focus_target.is_some() || plan.distress_pos.is_some() {
                    let my_w = self.fighters[i].as_ref().and_then(|f| f.loadout.active_weapon());
                    if i == plan.leader || my_w.is_some_and(is_long_range_weapon) || hp < 58.0 {
                        SquadRole::Anchor
                    } else {
                        // True pincer crossfire: Duo #2 flanks +1; Squad #2 flanks +1, #3 flanks -1, #4 anchors/pushes!
                        let side = if rank % 2 == 1 { 1.0 } else { -1.0 };
                        SquadRole::Flanker(side)
                    }
                } else if i != plan.leader {
                    let leader_pos = actors
                        .iter()
                        .find(|a| a.slot == plan.leader)
                        .map_or(plan.centroid, |a| a.pos);
                    let ang = (rank as f32) * (std::f32::consts::TAU / plan.members.len() as f32)
                        + (self.time * 0.04);
                    let offset = Vec2::from_angle(ang) * 82.0;
                    SquadRole::Formation(
                        (leader_pos + offset)
                            .clamp(Vec2::splat(4.0 * TILE), Vec2::splat(self.board.size() - 4.0 * TILE)),
                    )
                } else {
                    SquadRole::Anchor
                }
            } else {
                SquadRole::Solo
            };

            // 1. Immediate Fast Ground Loot Collection (up to 6 items/tick when not in point-blank duel)
            let close_combat = best_target.is_some_and(|t| pos.distance(t.pos) < 175.0);
            if !close_combat {
                self.survival_bot_loot_nearby(i, pos);
            }

            // 2. Active Grenade & Fire Hazard Evasion (highest safety override!)
            let mut hazard_evade = Vec2::ZERO;
            for &(hpos, hrad) in &hazard_circles {
                let d = pos.distance(hpos);
                if d < hrad {
                    let away = (pos - hpos).try_normalize().unwrap_or(Vec2::X);
                    hazard_evade += away * (1.0 - d / hrad.max(1.0) + 0.5);
                }
            }
            let escaping_hazard = hazard_evade.length_squared() > 0.01;

            // 3. PUBG-Style Meds & Proactive Energy Boost Tick
            let (using_med, want_med) = {
                let f = self.fighters[i].as_mut().unwrap();
                let cancel_med = burning || close_combat || escaping_hazard;
                if !cancel_med && f.inventory.treatment.using.is_none() {
                    let need_heal = f.hp < max_hp() * 0.68;
                    // Proactively keep boost >= 60% (Tier 3/4 speed + continuous regen!)
                    let need_boost =
                        f.hp < max_hp() * 0.96 || f.inventory.treatment.boost < 6_000;
                    let chosen_med = if need_heal {
                        let order = if f.hp < 50.0 {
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
                let mut cmd = BotInput::default();
                if let Some((_, tpos, _, _)) = ai.known_target {
                    cmd.aim = (tpos - pos).normalize_or_zero();
                } else if let Some((rdir, _)) = ai.reflex_aim {
                    cmd.aim = rdir;
                } else {
                    cmd.aim = facing;
                }
                out[i] = cmd;
                continue;
            }

            // 4. Distance-Tiered LOD Cadence (full 60 Hz in combat, squad alert, hazard, or near humans)
            let squad_engaged = squad_plan
                .is_some_and(|p| p.focus_target.is_some() || p.distress_pos.is_some());
            let near_human = cfg!(test)
                || human_positions
                    .iter()
                    .any(|&hp_pos| hp_pos.distance_squared(pos) <= 620.0 * 620.0);
            if best_target.is_none()
                && !squad_engaged
                && !escaping_hazard
                && ai.reflex_aim.is_none()
                && !near_human
                && ai.think_timer > 0.0
            {
                let mut cached = ai.cached_cmd;
                cached.pressed = false;
                cached.jump = false;
                cached.reload = false;
                cached.switch_slot = None;
                cached.throw_grenade = None;
                out[i] = cached;
                continue;
            }
            ai.think_timer = if best_target.is_some() || squad_engaged || near_human {
                0.0
            } else {
                0.06
            };

            // 5. Deep Water Safety & Smart Weapon Selection (including Close-Range Dry-Mag Instant Swap!)
            let mut cmd = BotInput::default();
            let target_dist = best_target.map_or(220.0, |t| pos.distance(t.pos));
            if in_deep && lift <= 0.0 {
                if active_slot != SLOT_SIDEARM
                    && self.fighters[i]
                        .as_ref()
                        .is_some_and(|f| f.loadout.slot(SLOT_SIDEARM).is_some())
                {
                    cmd.switch_slot = Some(SLOT_SIDEARM);
                }
            } else if let Some(best_slot) =
                self.survival_bot_pick_weapon_slot(i, target_dist, best_target.is_some())
                && best_slot != active_slot
            {
                cmd.switch_slot = Some(best_slot);
            }

            // 6. Immediate Hazard Escape Sprint
            if escaping_hazard {
                let mut escape_dir = hazard_evade.normalize_or_zero();
                if self.board.blocked(pos + escape_dir * 18.0, RADIUS)
                    || self.board.deep(pos + escape_dir * 18.0)
                {
                    for alt in [escape_dir.perp(), -escape_dir.perp(), -escape_dir] {
                        if !self.board.blocked(pos + alt * 18.0, RADIUS)
                            && !self.board.deep(pos + alt * 18.0)
                        {
                            escape_dir = alt;
                            break;
                        }
                    }
                }
                cmd.movement = escape_dir;
                cmd.run = !self.board.shallow(pos);
                cmd.aim = best_target
                    .map(|t| (t.pos - pos).normalize_or_zero())
                    .unwrap_or(escape_dir);
                if self.board.is_low_jumpable(cell(pos + escape_dir * 20.0)) {
                    cmd.jump = true;
                }
                ai.cached_cmd = cmd;
                out[i] = cmd;
                continue;
            }

            // 7. Incoming Bullet Dodge Detection (reactive perpendicular sidestep!)
            let bullet_dodge = self.survival_bot_bullet_dodge(i, pos, my_team);

            // 8. High-Skill Hard Combat Execution (when a hostile target is in sight)
            let has_firearm = self.survival_bot_has_loaded_gun(i);
            if let Some(tgt) = best_target {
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
                        .map_or(950.0, |s| s[Field::Speed].max(340.0));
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

                // Reload only if we aren't instant-swapping to another loaded gun!
                if mag_empty && cmd.switch_slot.is_none() && reserve > 0 && !reloading && !burning {
                    cmd.reload = true;
                }

                // Tight Hard ballistic lead with realistic low micro-dispersion!
                let lead_t = (dist / bullet_speed).clamp(0.0, 0.50);
                let lead_pos = tgt.pos + tgt.vel * lead_t;
                let base_dir = (lead_pos - pos).normalize_or_zero();
                let want_ads = dist > 95.0 || is_long_range_weapon(weapon);
                let disp = if want_ads { 0.011 } else { 0.017 };
                let jitter_angle = ((self.time * 8.1 + i as f32 * 2.1).sin() * disp)
                    * (dist / 420.0).clamp(0.30, 1.0);
                let aim_dir = Vec2::from_angle(base_dir.to_angle() + jitter_angle);
                cmd.aim = aim_dir;

                // Tactical Smoke: self-rescue when hurt OR cover a wounded squadmate!
                if ai.throw_cooldown <= 0.0 {
                    if hp < 58.0 {
                        let smoke_pt = pos + base_dir * 42.0;
                        if self.survival_bot_try_throw(i, GrenadeKind::Smoke, smoke_pt, &actors) {
                            ai.throw_cooldown = 7.0;
                        }
                    } else if let SquadRole::CoverMedic(ally_pos) = squad_role {
                        let between = ally_pos.lerp(tgt.pos, 0.35);
                        if pos.distance(between) <= 210.0
                            && self.survival_bot_try_throw(i, GrenadeKind::Smoke, between, &actors)
                        {
                            ai.throw_cooldown = 7.5;
                        }
                    }
                }

                // Fire discipline: full-auto spray + true max-RPM semi-auto/DMR rapid-tap!
                let aligned = facing.dot(base_dir) >= 0.94 || dist < 60.0;
                let can_fire = has_firearm
                    && cmd.switch_slot.is_none()
                    && !mag_empty
                    && !reloading
                    && (!in_deep || active_slot == SLOT_SIDEARM)
                    && self.survival_bot_clear_of_allies(i, pos, aim_dir, dist, &actors);
                if can_fire {
                    cmd.ads = want_ads;
                    if is_full_auto_weapon(weapon) {
                        cmd.held = aligned;
                        cmd.pressed = aligned;
                    } else if aligned {
                        // Pulse trigger on alternating ticks for true weapon cyclic rate!
                        cmd.held = ai.tap_phase;
                        cmd.pressed = ai.tap_phase;
                    }
                } else if !has_firearm && dist < 44.0 && has_active_weapon {
                    cmd.held = true;
                    cmd.pressed = true;
                }

                // Tactical Movement: Bullet Dodge -> Cover-Peek -> Squad Flank / Push / Kite
                if ai.strafe_timer <= 0.0 {
                    ai.strafe_sign = -ai.strafe_sign;
                    ai.strafe_timer =
                        0.42 + ((i * 37 + (self.time * 12.0) as usize) % 7) as f32 * 0.09;
                }
                let took_recent_hit = self.time - last_hurt < 0.45 && hp < 72.0;
                let need_cover = (mag_empty && cmd.switch_slot.is_none())
                    || reloading
                    || !has_firearm
                    || (want_med && hp < 55.0)
                    || (took_recent_hit && hp < 58.0);

                if need_cover {
                    // If in a squad and injured, bias retreat toward teammates + solid cover!
                    let ally_bias = squad_plan.map(|p| p.centroid);
                    let cover_dir = self.survival_bot_find_cover_dir(pos, tgt.pos, ally_bias);
                    cmd.movement = cover_dir;
                    cmd.run = (!has_firearm || hp < 52.0 || reloading) && !self.board.shallow(pos);
                } else if let Some(dodge_dir) = bullet_dodge {
                    cmd.movement = dodge_dir;
                    cmd.run = false;
                } else {
                    let ideal = if is_long_range_weapon(weapon) {
                        295.0
                    } else if is_close_range_weapon(weapon) {
                        92.0
                    } else {
                        185.0
                    };
                    // Aggressive push when enemy is wounded or reloading!
                    let enemy_vulnerable = tgt.hp < 48.0 || tgt.reloading;
                    let (lateral_sign, radial) = match squad_role {
                        SquadRole::Flanker(side) => {
                            // Wide pincer arc around target!
                            let r = if dist > 155.0 { 0.58 } else if dist < 85.0 { -0.35 } else { 0.25 };
                            (side, if enemy_vulnerable { 0.72 } else { r })
                        }
                        SquadRole::CoverMedic(ally_pos) => {
                            // Interpose slightly between wounded ally and enemy!
                            let guard_pt = ally_pos.lerp(tgt.pos, 0.30);
                            let to_guard = (guard_pt - pos).normalize_or_zero();
                            let lat = to_guard.dot(base_dir.perp()).signum();
                            let rad = to_guard.dot(base_dir).clamp(-0.5, 0.5);
                            (if lat.abs() > 0.1 { lat } else { ai.strafe_sign }, rad)
                        }
                        _ => {
                            let r = if enemy_vulnerable && dist > 85.0 {
                                0.68
                            } else if dist > ideal + 40.0 {
                                0.45
                            } else if dist < ideal - 38.0 {
                                -0.62
                            } else {
                                0.0
                            };
                            (ai.strafe_sign, r)
                        }
                    };
                    let mut mv = (base_dir.perp() * lateral_sign * 0.85 + base_dir * radial)
                        .normalize_or_zero();
                    // Keep squadmates spaced >= 56px so they form real crossfire angles (no single-Frag clump).
                    if let Some(plan) = squad_plan {
                        for &m in &plan.members {
                            if m == i {
                                continue;
                            }
                            if let Some(ally) = actors.iter().find(|a| a.slot == m) {
                                let away = pos - ally.pos;
                                let d = away.length();
                                if d > 0.1 && d < 58.0 {
                                    mv = (mv + away.normalize() * 0.85).normalize_or_zero();
                                }
                            }
                        }
                    }
                    if self.board.blocked(pos + mv * 14.0, RADIUS) || self.board.deep(pos + mv * 14.0) {
                        ai.strafe_sign = -ai.strafe_sign;
                        mv = (base_dir.perp() * ai.strafe_sign * 0.85 - base_dir * 0.20)
                            .normalize_or_zero();
                    }
                    cmd.movement = mv;
                }
                ai.cached_cmd = cmd;
                out[i] = cmd;
                continue;
            }

            // 9. Out-of-LOS Tactical Grenade on Known Enemy / Squad Focus Target Behind Cover!
            let cover_target = squad_plan
                .and_then(|p| p.focus_target.map(|t| (t.pos, 4.0)))
                .or_else(|| ai.known_target.map(|(_, p, _, ttl)| (p, ttl)));
            if let Some((tpos, ttl)) = cover_target
                && ttl > 1.8
                && ai.throw_cooldown <= 0.0
            {
                let d = pos.distance(tpos);
                if (95.0..=215.0).contains(&d) {
                    let threw = self.survival_bot_try_throw(i, GrenadeKind::Frag, tpos, &actors)
                        || self.survival_bot_try_throw(i, GrenadeKind::Incendiary, tpos, &actors);
                    if threw {
                        ai.throw_cooldown = 7.0;
                    }
                }
            }

            // 10. Top-up Reload between Fights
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

            // 11. High-Level Battle Royale & Squad-Coordinated Objective Selection
            let outside_current = zone.radius <= 0.0
                || pos.distance(zone.center) > (zone.radius - 56.0).max(24.0);
            let outside_next = pos.distance(zone.target) > (zone.next - 64.0).max(24.0);
            let storm_urgent =
                outside_current || (outside_next && (zone.moving || zone.seconds < 24.0));

            let needs_gear = self.survival_bot_needs_gear(i);
            let mut objective: Option<(Vec2, bool)> = None; // (world_target, sprint)

            if storm_urgent {
                // On Archipelago, board a nearby small boat if deep water separates us from safe zone!
                let mut boarded_boat_goal: Option<Vec2> = None;
                if survey == delta::Survey::Archipelago {
                    let crosses_deep = (1..=5).any(|k| {
                        self.board.deep(pos.lerp(zone.target, k as f32 / 6.0))
                    });
                    if crosses_deep {
                        if let Some(r) = self.survival.as_ref() {
                            let best_boat = r
                                .boats
                                .iter()
                                .filter(|b| {
                                    b.line.is_none()
                                        && b.seats.contains(&None)
                                        && b.speed < 65.0
                                        && b.pos().distance(pos) <= 360.0
                                })
                                .min_by(|a, b| {
                                    let a_ally = a.seats[0].is_some_and(|s| self.team_of(usize::from(s)) == my_team);
                                    let b_ally = b.seats[0].is_some_and(|s| self.team_of(usize::from(s)) == my_team);
                                    b_ally
                                        .cmp(&a_ally)
                                        .then_with(|| a.pos().distance_squared(pos).total_cmp(&b.pos().distance_squared(pos)))
                                });
                            if let Some(boat) = best_boat {
                                if self.boarding(pos, facing).is_some() {
                                    boat_toggles.push(i);
                                } else {
                                    boarded_boat_goal = Some(boat.pos());
                                }
                            }
                        }
                    }
                }
                if let Some(bpos) = boarded_boat_goal {
                    objective = Some((bpos, true));
                } else {
                    // Squads rotate into the same sector inside the safe zone (with per-member spread)!
                    let team_seed = if squad_plan.is_some() { usize::from(my_team) } else { i };
                    let base_angle = (team_seed as f32 * 2.39996) + (self.time * 0.01);
                    let safe_r = (zone.next * 0.52).clamp(24.0, 260.0);
                    let member_offset = match squad_role {
                        SquadRole::Formation(_) => Vec2::from_angle(i as f32 * 1.7) * 58.0,
                        _ => Vec2::ZERO,
                    };
                    let dest = (zone.target + Vec2::from_angle(base_angle) * safe_r + member_offset)
                        .clamp(Vec2::splat(4.0 * TILE), Vec2::splat(self.board.size() - 4.0 * TILE));
                    objective = Some((dest, true));
                }
            } else {
                // Priority A: Duo/Squad Active Engagement — Pincer Flank / Reinforce Distress / Cover Medic!
                if has_firearm
                    && hp >= 58.0
                    && let Some(plan) = squad_plan
                {
                    if let SquadRole::CoverMedic(ally_pos) = squad_role {
                        let threat_p = plan
                            .focus_target
                            .map(|t| t.pos)
                            .or(plan.callout_pos)
                            .unwrap_or(ally_pos);
                        let guard_pt = ally_pos.lerp(threat_p, 0.35);
                        objective = Some((guard_pt, pos.distance(guard_pt) > 90.0));
                    } else if let Some(ft) = plan.focus_target
                        && pos.distance(ft.pos) <= 520.0
                    {
                        match squad_role {
                            SquadRole::Flanker(side) => {
                                // Compute true 62° pincer flank point around the enemy!
                                let from_enemy = (pos - ft.pos).try_normalize().unwrap_or(Vec2::X);
                                let flank_dir = Vec2::from_angle(from_enemy.to_angle() + side * 1.08);
                                let raw_flank = (ft.pos + flank_dir * 165.0).clamp(
                                    Vec2::splat(4.0 * TILE),
                                    Vec2::splat(self.board.size() - 4.0 * TILE),
                                );
                                let flank_pt = snap_walkable(&self.board, cell(raw_flank))
                                    .map_or(ft.pos, center);
                                objective = Some((flank_pt, true));
                            }
                            _ => {
                                // Anchor pushes into firing line on focus target.
                                objective = Some((ft.pos, pos.distance(ft.pos) > 220.0));
                            }
                        }
                    } else if let Some(dp) = plan.distress_pos
                        && pos.distance(dp) > 105.0
                        && pos.distance(dp) <= 480.0
                    {
                        // Sprint immediately to back up a squadmate taking fire!
                        let reinforce_pt = plan.callout_pos.unwrap_or(dp);
                        objective = Some((reinforce_pt, true));
                    }
                }

                // Priority B: Landed Airdrop Crates (up to 520px inside safe zone!)
                if objective.is_none()
                    && let Some(&crate_pos) = landed_cargos.iter().find(|&&cp| {
                        cp.distance(pos) <= 520.0 && cp.distance(zone.center) <= zone.radius
                    })
                    && (has_firearm || crate_pos.distance(pos) < 190.0)
                {
                    objective = Some((crate_pos, true));
                }

                // Priority C: Desirable Ground Loot / Death Crates nearby
                if objective.is_none() && (needs_gear || !has_firearm) {
                    if let Some(loot_pos) = self.survival_bot_find_nearby_loot(i, pos, &zone) {
                        objective = Some((loot_pos, !has_firearm || loot_pos.distance(pos) > 120.0));
                    }
                }

                // Priority D: Sweep assigned / nearest unvisited house when needing gear
                if objective.is_none() && (needs_gear || !has_firearm) {
                    if let Some(h_idx) = ai.loot_home_idx {
                        if let Some(site) = all_sites.get(h_idx) {
                            if pos.distance(site.home) < TILE * 3.0 {
                                ai.home_dwell += dt;
                                if ai.home_dwell >= 1.8 {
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
                        // In a squad, prefer unvisited houses near the squad leader!
                        let search_origin = squad_plan
                            .filter(|_| has_firearm)
                            .map_or(pos, |p| p.centroid);
                        ai.loot_home_idx = all_sites
                            .iter()
                            .enumerate()
                            .filter(|&(idx, s)| {
                                (idx >= 128 || (ai.visited_homes & (1u128 << idx)) == 0)
                                    && s.home.distance(zone.center)
                                        <= (zone.radius - 32.0).max(64.0)
                            })
                            .min_by(|(_, a), (_, b)| {
                                a.home
                                    .distance_squared(search_origin)
                                    .total_cmp(&b.home.distance_squared(search_origin))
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
                        objective = Some((target_pt, true));
                    }
                }

                // Priority E: Squad Formation Regroup (armed non-leaders stay tethered to Squad Leader!)
                if objective.is_none()
                    && has_firearm
                    && let SquadRole::Formation(form_pt) = squad_role
                    && pos.distance(form_pt) > 135.0
                {
                    objective = Some((form_pt, pos.distance(form_pt) > 210.0));
                }

                // Priority F: Combat-Ready Hunt toward Gunshots / Squad Callouts inside safe zone
                if objective.is_none()
                    && has_firearm
                    && hp >= 62.0
                    && let Some((sound_p, _)) = ai.heard_pos
                    && sound_p.distance(pos) <= 440.0
                    && sound_p.distance(zone.center) <= zone.radius
                {
                    objective = Some((sound_p, sound_p.distance(pos) > 140.0));
                }

                // Priority G: Tactical Rotation inside next safe circle (Squad Leader leads the whole team!)
                if objective.is_none() {
                    if let SquadRole::Formation(form_pt) = squad_role {
                        objective = Some((form_pt, false));
                    } else {
                        let need_new_anchor = ai.roam_anchor.is_none_or(|a| {
                            a.distance(pos) < TILE * 2.5
                                || a.distance(zone.target) > (zone.next * 0.85).max(48.0)
                        });
                        if need_new_anchor {
                            let seed_id = if squad_plan.is_some() {
                                usize::from(my_team)
                            } else {
                                i
                            };
                            let angle = (seed_id as f32 * 2.39996) + (self.time * 0.13);
                            let r = (zone.next * 0.58).clamp(24.0, 320.0);
                            let cand = (zone.target + Vec2::from_angle(angle) * r).clamp(
                                Vec2::splat(4.0 * TILE),
                                Vec2::splat(self.board.size() - 4.0 * TILE),
                            );
                            ai.roam_anchor = Some(
                                snap_walkable(&self.board, cell(cand)).map_or(zone.target, center),
                            );
                        }
                        if let Some(anchor) = ai.roam_anchor {
                            objective = Some((anchor, anchor.distance(pos) > 180.0));
                        }
                    }
                }
            }

            // 12. Bounded A* Path Execution + Door Opening + Stuck Recovery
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

                if pos.distance_squared(ai.last_pos) < 4.0 {
                    ai.stuck_timer += dt;
                    if ai.stuck_timer > 0.42 {
                        let perp = (goal_world - pos).normalize_or_zero().perp() * ai.strafe_sign;
                        ai.strafe_sign = -ai.strafe_sign;
                        ai.unstuck_dir = if perp.length_squared() > 0.1 {
                            perp
                        } else {
                            Vec2::X
                        };
                        ai.unstuck_timer = 0.32;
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
                        ai.repath_timer = 0.65;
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

                // Instant hit-reflex snap-turn -> heard/squad callout -> natural sweeping gaze
                if let Some((rdir, _)) = ai.reflex_aim {
                    cmd.aim = rdir;
                } else if let Some((sp, _)) = ai.heard_pos {
                    cmd.aim = (sp - pos).normalize_or_zero();
                } else if cmd.movement.length_squared() > 0.05 {
                    let sweep = (self.time * 1.6 + i as f32 * 0.9).sin() * 0.45;
                    cmd.aim = Vec2::from_angle(cmd.movement.to_angle() + sweep);
                } else {
                    ai.scan_angle += dt * 1.3;
                    cmd.aim = Vec2::from_angle(ai.scan_angle);
                }
            } else if let Some((rdir, _)) = ai.reflex_aim {
                cmd.aim = rdir;
            } else {
                ai.scan_angle += dt * 1.3;
                cmd.aim = Vec2::from_angle(ai.scan_angle);
            }

            ai.cached_cmd = cmd;
            out[i] = cmd;
        }

        // Restore `bot_ai`, `bot_helms`, `custom_bots`, and next-tick squad radio before toggles.
        {
            let round = self.survival.as_mut().unwrap();
            round.bot_ai = bot_ai;
            round.bot_helms = bot_helms;
            round.custom_bots = custom_bots;
            round.squad_radio_prev = next_squad_radio;
        }
        for (i, t, close) in doors_to_toggle {
            if self.board.wall(t) != close {
                self.toggle_threshold(i, t);
            }
        }
        for slot in boat_toggles {
            self.toggle_boat(slot);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn drive_custom_survival_bot(
        &mut self,
        i: usize,
        dt: f32,
        survey: delta::Survey,
        zone: &Zone,
        homes: &[crate::bots::survival_sdk::HouseSite],
        smoke: &[fog::SmokeOccluder],
        actors: &[ActorSnap],
        airborne: &[bool; guards::FIRST],
        landed_airdrops: &[Vec2],
        squad_radio_prev: &[(u8, crate::bots::survival_sdk::SquadRadio)],
        ctrl: &mut dyn crate::bots::survival_sdk::SurvivalBotController,
        doors_to_toggle: &mut Vec<(usize, IVec2, bool)>,
        next_squad_radio: &mut Vec<(u8, crate::bots::survival_sdk::SquadRadio)>,
    ) -> BotInput {
        use crate::bots::survival_sdk::{
            SurvivalAlly, SurvivalBullet, SurvivalDrop, SurvivalEnemy, SurvivalHazard,
            SurvivalView, ZoneInfo,
        };
        let my_team = self.team_of(i);
        let bal = crate::balance::combat_balance();

        // Build fair observations for custom plugin bot `i`.
        let (
            pos,
            vel,
            facing,
            hp,
            armor,
            backpack,
            remaining_bag_capacity,
            lift,
            burning,
            smoke_blind,
            last_hurt,
            last_hurt_dir,
            using_med,
            boost,
            boost_tier,
            loadout_slots,
            active_slot,
            active_weapon,
            mag_rounds,
            reloading,
            ammo_by_caliber,
            med_counts,
            throwable_counts,
        ) = {
            let f = self.fighters[i].as_ref().unwrap();
            let mag_rounds = f.arm.rounds().map(|r| {
                let cap = f.arm.settings().map_or(r, |s| s.capacity());
                (r, cap)
            });
            let mut ammo_by_caliber = [0u16; 6];
            for cal in AmmoCaliber::ALL {
                ammo_by_caliber[cal.index()] = f.inventory.ammo_count(cal);
            }
            let mut med_counts = [0u8; 3];
            let mut throwable_counts = [0u8; 3];
            for e in &f.inventory.items {
                match e.kind {
                    InvItemKind::Med(m, c) => med_counts[m as usize] = med_counts[m as usize].saturating_add(c),
                    InvItemKind::Throwable { kind, count } => {
                        throwable_counts[kind as usize] =
                            throwable_counts[kind as usize].saturating_add(count);
                    }
                    _ => {}
                }
            }
            if let Some(SlotEntry {
                item: SlotItem::Throwable(k),
                count,
                ..
            }) = f.loadout.slots[SLOT_THROWABLE]
            {
                throwable_counts[k as usize] = throwable_counts[k as usize].saturating_add(count);
            }
            (
                f.pos,
                f.velocity,
                f.facing,
                f.hp,
                f.armor,
                f.inventory.backpack,
                f.inventory.remaining_capacity(),
                f.lift,
                f.burn.is_burning(),
                f.smoke_blind > 0.0,
                f.last_hurt,
                f.last_hurt_dir,
                f.inventory.treatment.using.map(|(_, m, _, _)| m),
                f.inventory.treatment.boost,
                f.inventory.treatment.boost_tier(),
                f.loadout.slots,
                f.loadout.active,
                f.loadout.active_weapon(),
                mag_rounds,
                f.arm.is_reloading(),
                ammo_by_caliber,
                med_counts,
                throwable_counts,
            )
        };

        let sight_range = if active_weapon.is_some_and(is_long_range_weapon) {
            580.0
        } else {
            480.0
        };
        let mut visible_enemies = Vec::new();
        let mut teammates = Vec::new();
        for other_slot in 0..MAX_SLOTS {
            if other_slot == i {
                continue;
            }
            let Some(of) = self.fighters[other_slot].as_ref() else {
                continue;
            };
            let in_air = other_slot < guards::FIRST && airborne[other_slot];
            if !of.alive() && !in_air {
                continue;
            }
            let oteam = self.team_of(other_slot);
            if oteam == my_team && other_slot < guards::FIRST {
                teammates.push(SurvivalAlly {
                    slot: other_slot,
                    pos: of.pos,
                    vel: of.velocity,
                    hp: of.hp,
                    armor: of.armor.level,
                    weapon: of.loadout.active_weapon(),
                    armed: self.survival_bot_has_loaded_gun(other_slot),
                    using_med: of.inventory.treatment.using.is_some(),
                    last_hurt: of.last_hurt,
                    in_air,
                });
                continue;
            }
            if in_air || smoke_blind || of.concealed() {
                continue;
            }
            let dist = pos.distance(of.pos);
            if dist > sight_range {
                continue;
            }
            let visible = (dist <= 62.0
                && fog::has_los_with_smoke(&self.board, pos, of.pos, lift > 0.0, smoke))
                || fog::can_see_with_smoke(&self.board, pos, facing, lift > 0.0, smoke, of.pos);
            if visible {
                visible_enemies.push(SurvivalEnemy {
                    slot: other_slot,
                    team: oteam,
                    pos: of.pos,
                    vel: of.velocity,
                    hp: of.hp,
                    armor: of.armor.level,
                    weapon: of.loadout.active_weapon(),
                    reloading: of.arm.is_reloading(),
                    is_guard: other_slot >= guards::FIRST,
                });
            }
        }

        let squad_inbox: Vec<_> = squad_radio_prev
            .iter()
            .filter(|&&(t, r)| t == my_team && r.sender != i)
            .map(|&(_, r)| r)
            .collect();

        let visible_drops: Vec<_> = self
            .drops
            .iter()
            .filter(|d| d.landing.is_none() && d.pos.distance_squared(pos) <= 380.0 * 380.0)
            .map(|d| SurvivalDrop {
                id: d.id,
                pos: d.pos,
                item: d.item,
                reachable: self.loot_reachable(pos, d.pos),
                from_death_crate: d.death.is_some(),
            })
            .collect();

        let mut hazards = Vec::new();
        for g in &self.grenades.active {
            if matches!(g.kind, GrenadeKind::Frag | GrenadeKind::Incendiary)
                && g.pos.distance_squared(pos) <= 280.0 * 280.0
            {
                let radius = if g.kind == GrenadeKind::Frag {
                    bal.frag_radius
                } else {
                    bal.fire_spread_radius
                };
                hazards.push(SurvivalHazard {
                    pos: g.pos,
                    radius,
                    is_fire: false,
                    fuse_left: g.fuse,
                });
            }
        }
        for fz in &self.grenades.fires {
            for patch in fz.active_patch_positions().take(12) {
                if patch.distance_squared(pos) <= 220.0 * 220.0 {
                    hazards.push(SurvivalHazard {
                        pos: patch,
                        radius: grenade::FIRE_CELL * 1.1,
                        is_fire: true,
                        fuse_left: fz.remaining,
                    });
                }
            }
        }

        let incoming_bullets: Vec<_> = self
            .bullets
            .iter()
            .filter(|b| {
                b.owner != i
                    && self.team_of(b.owner) != my_team
                    && b.pos.distance_squared(pos) <= 200.0 * 200.0
            })
            .map(|b| SurvivalBullet {
                owner: b.owner,
                pos: b.pos,
                dir: b.dir,
                speed: b.speed,
            })
            .collect();

        let nearby_doors: Vec<(IVec2, bool)> = self
            .board
            .house_doors()
            .iter()
            .copied()
            .filter(|&t| center(t).distance_squared(pos) <= 96.0 * 96.0)
            .map(|t| (t, self.board.wall(t)))
            .collect();

        let view = SurvivalView {
            slot: i,
            team: my_team,
            time: self.time,
            dt,
            alive_contestants: self.survivors(),
            survey,
            board: &self.board,
            homes,
            pos,
            vel,
            facing,
            hp,
            max_hp: max_hp(),
            armor,
            backpack,
            remaining_bag_capacity,
            lift,
            burning,
            in_deep_water: self.board.deep(pos),
            in_shallow_water: self.board.shallow(pos),
            on_ice: self.board.ice(cell(pos)),
            smoke_blind,
            last_hurt,
            last_hurt_dir,
            using_med,
            boost,
            boost_tier,
            loadout_slots,
            active_slot,
            active_weapon,
            mag_rounds,
            reloading,
            ammo_by_caliber,
            med_counts,
            throwable_counts,
            zone: ZoneInfo {
                stage: zone.stage,
                center: zone.center,
                radius: zone.radius,
                target: zone.target,
                next_radius: zone.next,
                seconds_left: zone.seconds,
                moving: zone.moving,
                damage_dps: zone.damage,
            },
            visible_enemies: &visible_enemies,
            teammates: &teammates,
            squad_inbox: &squad_inbox,
            visible_drops: &visible_drops,
            landed_airdrops,
            hazards: &hazards,
            incoming_bullets: &incoming_bullets,
            nearby_doors: &nearby_doors,
            smokes: smoke,
        };

        let action = ctrl.drive_ground(&view);

        // Execute custom bot actions through exact fair Survival rules!
        let mut used_explicit_loot = false;
        for maybe_id in action.loot_ids {
            if let Some(drop_id) = maybe_id {
                used_explicit_loot = true;
                self.survival_bot_pickup_drop_id(i, pos, drop_id);
            }
        }
        if !used_explicit_loot && action.auto_loot {
            self.survival_bot_loot_nearby(i, pos);
        }

        if let Some(door_tile) = action.toggle_door
            && self.board.material_is(door_tile, b'd')
            && center(door_tile).distance(pos) <= 44.0
        {
            doors_to_toggle.push((i, door_tile, !self.board.wall(door_tile)));
        }

        if let Some((gkind, target)) = action.throw_grenade {
            self.survival_bot_try_throw(i, gkind, target, actors);
        }

        if let Some(mut radio) = action.radio {
            radio.sender = i;
            next_squad_radio.push((my_team, radio));
        }

        // Medical start / cancel / boost tick
        let still_treating = {
            let f = self.fighters[i].as_mut().unwrap();
            let cancel = action.cancel_med || burning;
            if !cancel
                && f.inventory.treatment.using.is_none()
                && let Some(med) = action.use_med
                && let Some(entry_id) = f.inventory.items.iter().find_map(|e| {
                    matches!(e.kind, InvItemKind::Med(k, c) if k == med && c > 0).then_some(e.id)
                })
            {
                f.inventory.start_med_for(entry_id, med, f.hp, max_hp());
            }
            f.inventory.tick_med_for(&mut f.hp, cancel, max_hp());
            f.inventory.treatment.using.is_some()
        };

        if still_treating {
            BotInput {
                aim: action.input.aim,
                ..BotInput::default()
            }
        } else {
            action.input
        }
    }

    fn survival_bot_pickup_drop_id(&mut self, i: usize, pos: Vec2, drop_id: u32) {
        let Some(idx) = self.drops.iter().position(|d| d.id == drop_id) else {
            return;
        };
        if self.drops[idx].landing.is_some() || !self.loot_reachable(pos, self.drops[idx].pos) {
            return;
        }
        let drop_item = self.drops[idx].item;
        let mut consume = false;
        let mut updated: Option<DropItem> = None;
        let mut displaced: Vec<DropItem> = Vec::new();
        let mut equipped_weapon: Option<WeaponKind> = None;

        match drop_item {
            DropItem::Armor(vest) => {
                let f = self.fighters[i].as_mut().unwrap();
                let old = f.armor;
                f.armor = vest;
                if old.is_intact() {
                    displaced.push(DropItem::Armor(old));
                }
                consume = true;
            }
            DropItem::Backpack(kind) => {
                let f = self.fighters[i].as_mut().unwrap();
                let (old, spilled) = f.inventory.equip_backpack(kind);
                if let Some(old_bp) = old {
                    displaced.push(DropItem::Backpack(old_bp));
                }
                for sp in spilled {
                    displaced.push(sp.to_drop_item());
                }
                consume = true;
            }
            DropItem::Ammo { caliber, count } => {
                let f = self.fighters[i].as_mut().unwrap();
                let rem = f.inventory.add_item(InvItemKind::Ammo { caliber, count });
                match rem {
                    None => consume = true,
                    Some(InvItemKind::Ammo { count: left, .. }) if left < count => {
                        updated = Some(DropItem::Ammo { caliber, count: left });
                    }
                    _ => {}
                }
            }
            DropItem::Med(med, count) => {
                let f = self.fighters[i].as_mut().unwrap();
                let rem = f.inventory.add_item(InvItemKind::Med(med, count));
                match rem {
                    None => consume = true,
                    Some(InvItemKind::Med(m, left)) if left < count => {
                        updated = Some(DropItem::Med(m, left));
                    }
                    _ => {}
                }
            }
            DropItem::Attachment(att) => {
                let f = self.fighters[i].as_mut().unwrap();
                for s in [SLOT_PRIMARY_1, SLOT_PRIMARY_2] {
                    if let Some(entry) = f.loadout.slots[s].as_mut()
                        && let SlotItem::Weapon(w) = entry.item
                        && self.profiles.allows(w, att)
                    {
                        let mut enabled = [false; 6];
                        enabled[att.slot().index()] = true;
                        if let Ok(prev) = entry.attachments.install(att, enabled) {
                            if s == f.loadout.active {
                                f.fit_active();
                            }
                            if let Some(old_att) = prev {
                                displaced.push(DropItem::Attachment(old_att));
                            }
                            consume = true;
                            break;
                        }
                    }
                }
            }
            DropItem::Slot(entry) => match entry.item {
                SlotItem::Throwable(kind) => {
                    let f = self.fighters[i].as_mut().unwrap();
                    if f.loadout.slots[SLOT_THROWABLE].is_none() {
                        f.loadout.slots[SLOT_THROWABLE] = Some(entry);
                        consume = true;
                    } else if let None = f.inventory.add_item(InvItemKind::Throwable {
                        kind,
                        count: entry.count,
                    }) {
                        consume = true;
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
                    } else if f.loadout.active <= SLOT_PRIMARY_2 {
                        f.loadout.active
                    } else {
                        SLOT_PRIMARY_1
                    };
                    let had_active = f.loadout.active_weapon().is_some();
                    if target_slot == f.loadout.active
                        && let Some(rounds) = f.arm.rounds()
                    {
                        f.loadout.set_active_ammo(rounds);
                    }
                    if let Some(old) = f.loadout.slots[target_slot].replace(entry) {
                        displaced.push(DropItem::Slot(old));
                    }
                    if !had_active || target_slot == f.loadout.active {
                        f.loadout.active = target_slot;
                        f.reset_special();
                        f.slot.weapon = w;
                        f.arm = Arm::new_with_ammo(w, entry.ammo, &self.tuning, &self.profiles);
                        f.restore_mode();
                        equipped_weapon = Some(w);
                    }
                    consume = true;
                }
            },
        }

        if consume {
            self.drops.swap_remove(idx);
        } else if let Some(new_item) = updated {
            self.drops[idx].item = new_item;
        }
        for item in displaced {
            self.place_loot(pos, pos, item, None);
        }
        if let Some(w) = equipped_weapon {
            self.cues.push((i, WeaponCue::Action(SoundCue::Equip(w))));
        }
    }

    /// Detects an incoming hostile projectile streaking right at `pos` and returns a clean
    /// perpendicular sidestep vector.
    fn survival_bot_bullet_dodge(&self, i: usize, pos: Vec2, my_team: u8) -> Option<Vec2> {
        for b in &self.bullets {
            if b.owner == i || self.team_of(b.owner) == my_team {
                continue;
            }
            let to_me = pos - b.pos;
            let dist_sq = to_me.length_squared();
            if dist_sq > 175.0 * 175.0 || dist_sq < 16.0 {
                continue;
            }
            let bdir = b.dir.normalize_or_zero();
            let along = to_me.dot(bdir);
            if along <= 0.0 {
                continue;
            }
            let perp = to_me.perp_dot(bdir);
            if perp.abs() < 18.0 {
                let side = if perp >= 0.0 { 1.0 } else { -1.0 };
                let dodge = bdir.perp() * side;
                if !self.board.blocked(pos + dodge * 16.0, RADIUS)
                    && !self.board.deep(pos + dodge * 16.0)
                {
                    return Some(dodge);
                }
                let alt = -dodge;
                if !self.board.blocked(pos + alt * 16.0, RADIUS)
                    && !self.board.deep(pos + alt * 16.0)
                {
                    return Some(alt);
                }
            }
        }
        None
    }

    /// Searches 8 directions up to 4 tiles for the nearest walkable dry tile that breaks
    /// line-of-sight to `threat_pos`, optionally preferring retreat toward `ally_bias`.
    fn survival_bot_find_cover_dir(
        &self,
        pos: Vec2,
        threat_pos: Vec2,
        ally_bias: Option<Vec2>,
    ) -> Vec2 {
        let away = (pos - threat_pos).try_normalize().unwrap_or(Vec2::X);
        let dirs = [
            away,
            away.perp(),
            -away.perp(),
            (away + away.perp()).normalize_or_zero(),
            (away - away.perp()).normalize_or_zero(),
            (-away + away.perp()).normalize_or_zero(),
            (-away - away.perp()).normalize_or_zero(),
            -away,
        ];
        let mut best_dir = away;
        let mut best_score = f32::MAX;
        for dir in dirs {
            for step in 1..=4 {
                let probe = pos + dir * (TILE * step as f32);
                if self.board.blocked(probe, RADIUS) || self.board.deep(probe) {
                    break;
                }
                if !fog::has_line_of_sight(&self.board, probe, threat_pos, false) {
                    let ally_pen = ally_bias.map_or(0.0, |ap| probe.distance(ap) * 0.008);
                    let score = step as f32 + ally_pen;
                    if score < best_score {
                        best_score = score;
                        best_dir = dir;
                    }
                    break;
                }
            }
        }
        best_dir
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

    fn survival_bot_pick_weapon_slot(
        &self,
        i: usize,
        target_dist: f32,
        in_combat: bool,
    ) -> Option<usize> {
        let f = self.fighters[i].as_ref()?;
        let active_dry = in_combat && f.arm.rounds() == Some(0);
        let mut best: Option<(usize, i32)> = None;
        for s in [SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM] {
            let Some(entry) = f.loadout.slot(s) else {
                continue;
            };
            let SlotItem::Weapon(w) = entry.item else {
                continue;
            };
            let (has_ammo, mag_rounds) = if let Some(cal) = AmmoCaliber::for_weapon(w) {
                let mag = if s == f.loadout.active {
                    f.arm.rounds().unwrap_or(0)
                } else {
                    entry.ammo.unwrap_or(0)
                };
                let reserve = f.inventory.ammo_count(cal);
                (mag > 0 || reserve > 0, mag)
            } else {
                (true, 1)
            };
            if !has_ammo {
                continue;
            }
            let mag_bonus = if mag_rounds > 0 {
                if active_dry && target_dist < 185.0 {
                    // Instant close-range swap to already-loaded secondary instead of reloading in the open!
                    65
                } else {
                    16
                }
            } else {
                0
            };
            let mut score = weapon_tier(w) + mag_bonus;
            if target_dist > 275.0 && is_long_range_weapon(w) {
                score += 20;
            } else if target_dist < 135.0 && is_close_range_weapon(w) {
                score += 18;
            } else if target_dist < 135.0
                && matches!(w, WeaponKind::Rifle | WeaponKind::Frost | WeaponKind::Crossbow)
            {
                score -= 20;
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
            .is_some_and(|c| f.inventory.ammo_count(c) < 55);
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
                    95 + (vest.level as i32) * 18
                } else if vest.level == f.armor.level
                    && vest.durability_units
                        > f.armor.durability_units + 20 * u32::from(HEALTH_UNITS_PER_POINT)
                {
                    48
                } else {
                    0
                }
            }
            DropItem::Backpack(kind) => {
                if f.inventory.backpack.is_none_or(|b| kind.tier() > b.tier()) {
                    78 + i32::from(kind.tier()) * 10
                } else {
                    0
                }
            }
            DropItem::Slot(entry) => match entry.item {
                SlotItem::Weapon(w) => {
                    let score = weapon_tier(w);
                    if grenade::is_sidearm_weapon(w) {
                        if f.loadout.slot(SLOT_SIDEARM).is_none() {
                            if self.survival_bot_has_loaded_gun(i) { 18 } else { 58 }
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
                            125 + score
                        } else if p2.is_none() {
                            let s1 = match p1.unwrap().item {
                                SlotItem::Weapon(w1) => w1,
                                _ => w,
                            };
                            let comp_bonus = if is_long_range_weapon(w) != is_long_range_weapon(s1) {
                                20
                            } else {
                                0
                            };
                            68 + score / 2 + comp_bonus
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
                            if score >= worst + 6 {
                                55 + (score - worst) * 2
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
                        38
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
                    if cur < 35 { 120 } else { 54 }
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
                    Medicine::Drink => 5,
                };
                if cur < limit {
                    if cur == 0 { 64 } else { 34 }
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
                            return 46;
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
            let max_r = if d.death.is_some() { 360.0 } else { 310.0 };
            if dist > max_r || d.pos.distance(zone.center) > zone.radius {
                continue;
            }
            let value = self.survival_bot_wants_drop(i, &d.item);
            if value <= 0 {
                continue;
            }
            let score = value as f32 - dist * 0.30 + if d.death.is_some() { 26.0 } else { 0.0 };
            if best.is_none_or(|(_, bs)| score > bs) {
                best = Some((d.pos, score));
            }
        }
        best.map(|(p, _)| p)
    }

    /// Picks up all desirable reachable ground drops around `pos` (up to 6 items/tick so Hard bots
    /// strip rooms and death crates swiftly), updating gear via exact player inventory rules.
    fn survival_bot_loot_nearby(&mut self, i: usize, pos: Vec2) {
        let mut equipped_weapon: Option<WeaponKind> = None;
        let mut displaced_items: Vec<DropItem> = Vec::new();
        let mut idx = 0usize;
        let mut taken_this_tick = 0usize;
        while idx < self.drops.len() && taken_this_tick < 6 {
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
    use crate::{armor::ArmorState, editor::ruins::Ruin, game::Game, net::protocol::SIM_STEP};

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

    #[test]
    fn survival_squad_bots_share_sightings_pincer_flank_and_focus_fire() {
        let Map::Skirmish(mut setup) = super::super::solo_on(Ruin::Delta) else {
            unreachable!()
        };
        setup.seed = 9009;
        setup.rules.team_preset = TeamPreset::Squad;
        // Slot 0 = Human (team 0); Slots 1..5 = 4-bot enemy squad (team 1)!
        for i in 1..5 {
            setup.slots[i] = Slot {
                tile: ivec2(192, 192),
                role: Role::Bot(Level::Hard),
                weapon: WeaponKind::Carbine,
                armor: ArmorLevel::None,
            };
        }
        let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
        let b = g.battle.as_mut().unwrap();
        b.enable_server_authoritative();
        b.deploy_survival(21.0);

        // Verify team isolation: human on team 0, all 4 bots share enemy team 1.
        assert_eq!(b.team_of(0), 0);
        for i in 1..5 {
            assert_eq!(b.team_of(i), 1);
        }

        // Find a genuinely open, unblocked, non-concealed clearing on Delta so spotter 1 has
        // verified clear LOS to the human while flankers 2..4 start behind facing away.
        let origin = (80..300)
            .flat_map(|y| (80..300).map(move |x| ivec2(x, y)))
            .find_map(|t| {
                let offsets = [
                    ivec2(0, 0),
                    ivec2(-4, 0),
                    ivec2(-7, -1),
                    ivec2(-7, 1),
                    ivec2(-8, 0),
                ];
                if !offsets
                    .iter()
                    .all(|&d| bot_walkable(&b.board, t + d) && !b.board.material_is(t + d, b'd'))
                {
                    return None;
                }
                let hp = center(t);
                let sp = center(t + ivec2(-4, 0));
                fog::can_see_with_smoke(&b.board, sp, Vec2::X, false, &[], hp).then_some(t)
            })
            .expect("Delta should have a clear 8-tile open strip");

        let place_tile = |b: &mut Battle, slot: usize, tile: IVec2, facing: Vec2| {
            let p = center(tile);
            let f = b.fighters[slot].as_mut().unwrap();
            f.pos = p;
            f.previous = p;
            f.facing = facing;
            f.hp = max_hp();
            f.invuln_timer = 0.0;
            f.loadout = Loadout::single_weapon(WeaponKind::Carbine);
            f.slot.weapon = WeaponKind::Carbine;
            f.arm = Arm::new(WeaponKind::Carbine, &b.tuning, &b.profiles);
            f.restore_mode();
            f.inventory.add_item(InvItemKind::Ammo {
                caliber: AmmoCaliber::Mm556,
                count: 90,
            });
            p
        };
        let human_pos = place_tile(b, 0, origin, -Vec2::X);
        place_tile(b, 1, origin + ivec2(-4, 0), Vec2::X); // Spotter facing human
        let p2_start = place_tile(b, 2, origin + ivec2(-7, -1), -Vec2::X); // Facing away!
        let p3_start = place_tile(b, 3, origin + ivec2(-7, 1), -Vec2::X); // Facing away!
        place_tile(b, 4, origin + ivec2(-8, 0), -Vec2::X);

        // Give human extra armor so we can observe coordinated flanking & sustained focus fire.
        b.fighters[0].as_mut().unwrap().armor = ArmorState::from_level(ArmorLevel::Lv3);

        // Tick 1: Spotter sees human -> entire squad gets focus_target broadcast immediately!
        b.set_slot_input(0, BotInput::default());
        b.update(None, SIM_STEP);
        {
            let round = b.survival.as_ref().unwrap();
            for mate in 2..=4 {
                assert!(
                    round.bot_ai[mate].known_target.is_some()
                        || round.bot_ai[mate].heard_pos.is_some(),
                    "squadmate {mate} must receive instant shared contact from spotter"
                );
            }
        }

        // Run 2.5s of coordinated squad combat -> squad must deal lethal/heavy focus damage
        // AND flankers (bots 2 & 3) must move to flank around the target!
        for _ in 0..150 {
            b.set_slot_input(0, BotInput::default());
            b.update(None, SIM_STEP);
            if !b.fighters[0].as_ref().unwrap().alive() {
                break;
            }
        }
        let h_after = b.fighters[0].as_ref().unwrap();
        assert!(
            h_after.hp < 50.0 || !h_after.alive(),
            "4-bot Hard squad with focus-fire should shred an exposed target, remaining hp={}",
            h_after.hp
        );
        let p2_moved = b.fighters[2].as_ref().unwrap().pos.distance(p2_start);
        let p3_moved = b.fighters[3].as_ref().unwrap().pos.distance(p3_start);
        assert!(
            p2_moved > 12.0 && p3_moved > 12.0,
            "flankers must actively maneuver on shared contact (moved: {p2_moved:.1}, {p3_moved:.1}, target={human_pos:?})"
        );
    }

    #[test]
    fn archipelago_boat_boarding_from_water_and_ai_piloting() {
        let Map::Skirmish(mut setup) = super::super::solo_on(Ruin::Archipelago) else {
            unreachable!()
        };
        setup.seed = 4242;
        setup.slots[1] = Slot {
            tile: ivec2(184, 174),
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            armor: ArmorLevel::None,
        };
        let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
        let b = g.battle.as_mut().unwrap();
        b.enable_server_authoritative();
        b.deploy_survival(21.0);

        // 1. Human can board a small boat from surface water next to the boat, but NOT while diving!
        let launch_idx = b
            .survival
            .as_ref()
            .unwrap()
            .boats
            .iter()
            .position(|v| v.line.is_none())
            .expect("Archipelago has small launches");
        let launch_pos = b.survival.as_ref().unwrap().boats[launch_idx].pos();
        {
            let f0 = b.fighters[0].as_mut().unwrap();
            f0.pos = launch_pos + vec2(28.0, 0.0);
            f0.previous = f0.pos;
            f0.diving = true;
        }
        assert!(
            b.toggle_boat(0).is_none(),
            "diving underwater must not board boat"
        );
        b.fighters[0].as_mut().unwrap().diving = false;
        assert!(
            b.toggle_boat(0).is_some(),
            "surface swimmer right beside small boat must be able to board"
        );
        assert!(b.vessel(0).is_some());
        assert!(b.toggle_boat(0).is_some(), "must disembark cleanly");
        assert!(b.vessel(0).is_none());

        // Move human 0 back to central island so bot 1 isn't immediately in a point-blank duel with human 0!
        {
            let f0 = b.fighters[0].as_mut().unwrap();
            f0.pos = center(ivec2(184, 174));
            f0.previous = f0.pos;
        }
        // 2. Survival AI bot placed near a moored launch across deep water from zone.target
        // must board the launch and steer it across water!
        let [_, _, px, py, _, _] = fleet::chart().ports[0];
        let pier_pos = center(ivec2(px, py));
        let launch0_start = b
            .survival
            .as_ref()
            .unwrap()
            .boats
            .iter()
            .find(|v| v.line.is_none() && v.home == 0)
            .unwrap()
            .pos();
        // Push zone focus across deep water to the south-east and fast-forward into storm urgency.
        b.survival.as_mut().unwrap().focus = center(ivec2(280, 260));
        b.time = 110.0;
        {
            let f1 = b.fighters[1].as_mut().unwrap();
            f1.pos = pier_pos;
            f1.previous = pier_pos;
            f1.facing = (launch0_start - pier_pos).normalize_or_zero();
        }
        let mut bot_boarded = false;
        let mut bot_sailed = false;
        for _ in 0..180 {
            b.set_slot_input(0, BotInput::default());
            b.update(None, SIM_STEP);
            if let Some(v) = b.vessel(1) {
                bot_boarded = true;
                if v.pos().distance(launch0_start) > 40.0 {
                    bot_sailed = true;
                    break;
                }
            }
        }
        assert!(bot_boarded, "Archipelago Survival bot must board nearby launch to cross water");
        assert!(bot_sailed, "Archipelago Survival bot must pilot the launch across water");
    }
}
