//! Local-only exercise rules. All bodies occupy passive human seats in Battle.
use super::*;
use crate::editor::{
    Setup,
    board::{cell, index},
};
use crate::training::{TargetField, TargetSettings};
use std::collections::VecDeque;
pub const NAMES: [&str; 5] = ["军械库", "测伤靶场", "听声暗室", "模拟赛场", "道具破坏区"];
pub const MARKS: [u16; 14] = [
    48, 100, 156, 248, 400, 480, 600, 735, 850, 950, 995, 1000, 1006, 1050,
];
pub fn datum() -> Vec2 {
    home(1)
}
pub const DOCK: [(i32, i32); 5] = [(10, 6), (31, 19), (9, 20), (9, 28), (26, 35)];
pub fn dock(room: usize) -> Vec2 {
    let (x, y) = DOCK[room];
    center(ivec2(x, y))
}
pub const ARMORY_EAST: i32 = 22;
pub const CLASSIC_LINE: Vec2 = Vec2::new(896., 344.);
pub fn zone(p: Vec2) -> usize {
    let t = cell(p);
    if t.x == 24 && (27..37).contains(&t.y) {
        return 1;
    }
    if t.y >= 27 {
        if t.x >= 22 { 4 } else { 3 }
    } else if t.y < 14 && t.x < ARMORY_EAST {
        0
    } else if t.x >= 19 {
        1
    } else if t.y >= 14 {
        2
    } else {
        0
    }
}
const HOME: [(i32, i32); 14] = [
    (10, 6),
    (24, 2),
    (26, 6),
    (36, 13),
    (4, 31),
    (15, 31),
    (4, 38),
    (15, 38),
    (31, 34),
    (32, 34),
    (33, 34),
    (31, 35),
    (32, 35),
    (33, 35),
];
fn home(i: usize) -> Vec2 {
    let (x, y) = HOME[i];
    center(ivec2(x, y))
}
fn woods() -> impl Iterator<Item = (IVec2, CellKind)> {
    (30..40)
        .flat_map(|y| {
            [28, 36].into_iter().map(move |x| {
                (
                    ivec2(x, y),
                    if y % 3 == 0 {
                        CellKind::WoodLow
                    } else {
                        CellKind::WoodHigh
                    },
                )
            })
        })
        .filter(|(p, _)| p.y != 35 && p.y != 36)
}
pub fn setup() -> Setup {
    let mut board = Board::blank_with_side(44);
    board.observation_windows = true;
    for x in 0..44 {
        for y in 0..44 {
            let edge = x == 0 || y == 0 || x == 43 || y == 43;
            let wall = (x == ARMORY_EAST && y <= 14 && !matches!(y, 6 | 7))
                || (x == 19 && (14..27).contains(&y) && !matches!(y, 23 | 24))
                || (y == 14 && x < ARMORY_EAST && !matches!(x, 3 | 4))
                || (y == 27 && !matches!(x, 9 | 10 | 24 | 39 | 40))
                || (x == 22 && y > 27 && !matches!(y, 38 | 39))
                || (matches!(x, 23 | 25) && (28..=37).contains(&y))
                || (x == 24 && y == 37)
                || (matches!(x, 7 | 11) && (19..=21).contains(&y))
                || (matches!(y, 17 | 23) && (8..=10).contains(&x))
                || (matches!(x, 6 | 16) && matches!(y, 32 | 33 | 39 | 40))
                || (matches!(x, 10 | 11) && matches!(y, 30 | 40));
            if edge || wall {
                board.set_cell(
                    ivec2(x, y),
                    if edge {
                        CellKind::Boundary
                    } else {
                        CellKind::StoneHigh
                    },
                )
            }
        }
    }
    for (p, k) in woods().chain([
        (ivec2(8, 36), CellKind::StoneLow),
        (ivec2(13, 36), CellKind::StoneLow),
        (ivec2(10, 33), CellKind::WoodHigh),
        (ivec2(11, 37), CellKind::WoodLow),
        (ivec2(39, 33), CellKind::StoneLow),
        (ivec2(39, 37), CellKind::StoneLow),
    ]) {
        board.set_cell(p, k)
    }
    let mut slots = [Slot::empty(IVec2::ZERO); MAX_SLOTS];
    for (i, &(x, y)) in HOME.iter().enumerate() {
        slots[i].role = Role::Human;
        slots[i].tile = ivec2(x, y);
    }
    let config = MatchConfig {
        mode: MatchMode::LoadoutDeathmatch,
        ..Default::default()
    };
    Setup {
        board,
        slots,
        config,
        seed: 20261217,
        fog_of_war: false,
        rules: MatchRules::legacy(&slots, config),
    }
}
#[derive(Default)]
pub struct Meter {
    pub total: u64,
    pub last: u32,
    pub absorbed: u32,
    pub hits: u32,
    pub kills: u32,
    pub ttk: Option<(f32, u32)>,
    pub broken: Option<u32>,
    pub(crate) recent: VecDeque<(f32, u32)>,
    first: f32,
    cycle: u32,
    // Keep aggregation by launch across frames and interleaved contacts.
    launches: std::collections::HashMap<u64, (u32, u32)>,
    cycle_hp: u32,
}
impl Meter {
    pub fn retain_flying(&mut self, mut flying: impl FnMut(u64) -> bool) {
        self.launches.retain(|id, _| flying(*id));
    }
    pub fn dps(&self, now: f32, span: f32) -> f32 {
        self.recent
            .iter()
            .rev()
            .take_while(|(t, _)| now - *t < span)
            .map(|(_, n)| *n as f32)
            .sum::<f32>()
            / 100.
            / span
    }
    pub(super) fn record(
        &mut self,
        now: f32,
        shot: u64,
        dealt: u32,
        absorbed: u32,
        broke: bool,
        kill: bool,
    ) {
        let fresh = shot == 0 || !self.launches.contains_key(&shot);
        if fresh {
            self.hits += 1;
        }
        if shot == 0 {
            self.last = dealt;
            self.absorbed = absorbed;
        } else {
            let pair = self.launches.entry(shot).or_default();
            pair.0 += dealt;
            pair.1 += absorbed;
            (self.last, self.absorbed) = *pair;
        }
        if self.cycle == 0 {
            self.first = now;
        }
        if fresh || self.cycle == 0 {
            self.cycle += 1;
        }
        self.total += dealt as u64;

        self.cycle_hp += dealt;
        self.recent.push_back((now, dealt));
        if broke {
            self.broken = Some(self.cycle)
        }
        if self.cycle_hp >= 10000 || kill {
            self.ttk = Some((now - self.first, self.cycle));
            self.cycle = 0;
            self.cycle_hp = 0;
        }
        if kill {
            self.kills += 1;
        }
    }
}
#[derive(Default)]
pub struct Ear {
    pub mode: usize,
    pub two: bool,
    pub blind: bool,
    pub paths: Vec<Vec<Vec2>>,
    pub reveal: f32,
    pub error: f32,
    pub degrees: f32,
    pub streak: u32,
    pub rounds: u32,
    pub sum: f32,
    pub mark: Vec2,
    clock: f32,
    seed: u32,
    origins: Vec<Vec2>,
    avoid: Option<Vec2>,
    beat: usize,
}
impl Ear {
    pub fn grade(&self) -> &'static str {
        if self.error <= 24. && self.degrees <= 15. {
            "精准"
        } else if self.error <= 60. && self.degrees <= 40. {
            "良好"
        } else {
            "偏离"
        }
    }
    pub fn judge(&mut self, p: Vec2) {
        if self.reveal > 0. {
            return;
        }
        let Some(path) = self.paths.iter().min_by(|a, b| {
            a.last()
                .unwrap()
                .distance_squared(p)
                .total_cmp(&b.last().unwrap().distance_squared(p))
        }) else {
            return;
        };
        let a = path[0];
        let b = *path.last().unwrap();
        self.mark = p;
        self.error = b.distance(p);
        self.degrees = if p == a {
            180.
        } else {
            (p - a).angle_between(b - a).abs().to_degrees()
        };
        self.sum += self.error;
        self.rounds += 1;
        self.streak = if self.grade() == "偏离" {
            0
        } else {
            self.streak + 1
        };
        self.reveal = 2.;
    }
    fn tick(
        &mut self,
        board: &Board,
        eye: Vec2,
        dt: f32,
        bodies: [Option<Vec2>; 2],
        events: &mut Vec<SoundEvent>,
    ) {
        if self.reveal > 0. {
            self.reveal -= dt;
            if self.reveal <= 0. {
                self.paths.clear();
                self.origins.clear();
                self.clock = 0.;
            }
            return;
        }
        self.clock -= dt;
        if self.clock > 0. {
            return;
        }
        self.clock = 0.72;
        if self.origins.is_empty() {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let spots = [
                (6, 20),
                (12, 20),
                (9, 16),
                (9, 24),
                (5, 18),
                (13, 22),
                (5, 22),
                (13, 18),
                (9, 15),
                (9, 25),
                (4, 20),
                (14, 20),
            ];
            for j in 0..spots.len() {
                let (x, y) = spots[(j + (self.seed >> 16) as usize) % spots.len()];
                let pos = center(ivec2(x, y));
                let axis = if x == 9 { Vec2::X } else { Vec2::Y };
                if [-16., 0., 16.].into_iter().all(|v| {
                    !crate::editor::fog::has_line_of_sight(board, eye, pos + axis * v, true)
                }) && pos.distance(eye) > 56.
                    && self.avoid.is_none_or(|p| p.distance(pos) > 28.)
                {
                    self.origins.push(pos);
                    if self.origins.len() > usize::from(self.two) {
                        break;
                    }
                }
            }
        }
        self.paths.clear();
        for (j, &origin) in self.origins.iter().enumerate() {
            let k = if self.mode == 4 {
                (self.seed as usize + self.beat + j) % 4
            } else {
                self.mode
            };
            let kind = match k {
                0 => SoundKind::WalkStep,
                1 => SoundKind::RunStep,
                2 => SoundKind::JumpLand,
                _ if self.beat % 2 == 0 => SoundKind::Gunshot,
                _ => SoundKind::Reload,
            };
            let pos = bodies[j].unwrap_or(origin);
            let e = SoundEvent::with_loudness(Some(12 + j), pos, kind, kind.max_dist().max(800.));
            let mut path = vec![eye];
            if crate::sound_print::route(board, eye, e, &mut path).is_some() && path.len() > 1 {
                events.push(e);
                self.paths.push(path)
            }
        }
        self.beat += 1;
    }
}
#[derive(Default)]
pub struct Flight {
    pub id: u64,
    pub distance: f32,
    pub raw: u32,
    pub hp: u32,
    pub pending: bool,
}
pub struct Facility {
    pub ammo: bool,
    pub throws: bool,
    pub retreat: f32,
    pub clears: u32,
    pub elapsed: f32,
    pub split: f32,
    pub feedback: f32,
    pub last_vest: ArmorLevel,
    pub flight: Flight,
    pub station: usize,
    pub room: usize,
    pub meter: Meter,
    pub targets: TargetSettings,
    pub plates: Vec<crate::training::TrainingTarget>,
    pub tier: u8,
    pub breakable: bool,
    pub count: usize,
    pub pace: usize,
    pub vest: u8,
    pub fog: bool,
    pub steps: bool,
    pub counter: usize,
    pub ear: Ear,
    pub shot: u64,
    route_time: [f32; 4],
    pub flash: f32,
    pub racks: Vec<(Vec2, DropItem)>,
    clock: f32,
    pub(super) respawn: [f32; 14],
    pub(super) fire: f32,
    restore: f32,
}
pub const ARMORY_WEAPONS: [WeaponKind; 20] = [
    // Row 1: Close-quarters & CQB (Melee · Pistol/SMG · Shotguns)
    WeaponKind::Dagger,
    WeaponKind::Saber,
    WeaponKind::Spear,
    WeaponKind::Pistol,
    WeaponKind::Catalog2,
    WeaponKind::Pp19Bizon,
    WeaponKind::Mp5,
    WeaponKind::Shotgun,
    WeaponKind::S686,
    WeaponKind::S12K,
    // Row 2: Mid-Long Range & Airdrop (AR · DMR · Sniper/Crossbow)
    WeaponKind::Carbine,
    WeaponKind::Akm,
    WeaponKind::M16A4,
    WeaponKind::Groza,
    WeaponKind::Mini14,
    WeaponKind::Slr,
    WeaponKind::Mk14,
    WeaponKind::Rifle,
    WeaponKind::Frost,
    WeaponKind::Crossbow,
];

pub const ARMORY_ATTACHMENTS: [AttachmentKind; 16] = [
    // Row 1: Muzzles (4) + Optics (4)
    AttachmentKind::MuzzleBrake,
    AttachmentKind::FlashHider,
    AttachmentKind::Suppressor,
    AttachmentKind::Choke,
    AttachmentKind::RedDot,
    AttachmentKind::Scope2,
    AttachmentKind::Scope4,
    AttachmentKind::Scope8,
    // Row 2: Foregrips (3) + Magazines (2) + Stocks (2) + Tactical (1)
    AttachmentKind::VerticalGrip,
    AttachmentKind::AngledGrip,
    AttachmentKind::LightGrip,
    AttachmentKind::Extended,
    AttachmentKind::Quick,
    AttachmentKind::Stock,
    AttachmentKind::LightStock,
    AttachmentKind::Laser,
];

pub fn armory_racks() -> Vec<(Vec2, DropItem)> {
    use crate::inventory::Medicine;
    let mut racks = Vec::with_capacity(54);
    // All 20 weapons in 2 categorized rows of 10 (64px horizontal, 56px vertical spacing)
    for (i, &w) in ARMORY_WEAPONS.iter().enumerate() {
        let col = (i % 10) as f32;
        let row = (i / 10) as f32;
        racks.push((
            vec2(64. + col * 64., 70. + row * 56.),
            DropItem::Slot(SlotEntry::weapon(w)),
        ));
    }
    // Row 3 (y=240): All 6 ammo calibers + Lv1-3 Armor + Lv1-3 Backpacks (54-56px spacing)
    for (i, caliber) in AmmoCaliber::ALL.into_iter().enumerate() {
        let count = (caliber.pickup_box_count() * 2).max(60);
        racks.push((vec2(60. + i as f32 * 54., 240.), DropItem::Ammo { caliber, count }));
    }
    for i in 0..3 {
        racks.push((
            vec2(386. + i as f32 * 54., 240.),
            DropItem::Armor(ArmorState::from_level(ArmorLevel::ALL_VESTS[i])),
        ));
        racks.push((
            vec2(550. + i as f32 * 54., 240.),
            DropItem::Backpack(BackpackKind::ALL[i]),
        ));
    }
    // Row 4 (y=296): Throwables (3) + Medicine (3)
    for i in 0..3 {
        racks.push((
            vec2(104. + i as f32 * 80., 296.),
            DropItem::Slot(SlotEntry::throwable(GrenadeKind::ALL[i], 1)),
        ));
        racks.push((
            vec2(424. + i as f32 * 80., 296.),
            DropItem::Med(Medicine::ALL[i], 5),
        ));
    }
    // Rows 5-6 (y=352, 408): All 16 attachments grouped cleanly by slot
    for (i, &att) in ARMORY_ATTACHMENTS.iter().enumerate() {
        racks.push((
            vec2(80. + (i % 8) as f32 * 78., 352. + (i / 8) as f32 * 56.),
            DropItem::Attachment(att),
        ));
    }
    racks
}

impl Facility {
    pub fn new(targets: TargetSettings) -> Self {
        let racks = armory_racks();
        Self {
            room: 0,
            station: 5,
            flight: Default::default(),
            meter: Default::default(),
            targets,
            plates: Vec::new(),
            tier: 0,
            breakable: false,
            count: 2,
            pace: 1,
            vest: 0,
            fog: true,
            steps: true,
            ammo: false,
            throws: false,
            retreat: 0.,
            clears: 0,
            elapsed: 0.,
            split: 0.,
            feedback: 0.,
            last_vest: ArmorLevel::None,
            counter: 2,
            ear: Ear {
                mode: 4,
                ..Default::default()
            },
            shot: 0,
            route_time: [0.; 4],
            flash: 0.,
            racks,
            clock: 0.,
            respawn: [0.; 14],
            fire: 1.,
            restore: 0.,
        }
    }
    pub fn visible(&self, i: usize) -> bool {
        match i {
            0 => true,
            1..=3 => self.room == 1,
            4..=7 => self.room == 3 && i < 4 + self.count,
            8..=11 if self.room == 1 => true,
            12..=13 if self.room == 2 => i - 12 < self.ear.origins.len(),
            _ => self.room == 4,
        }
    }
    pub fn fog_on(&self) -> bool {
        self.room == 2 || (self.room == 3 && self.fog)
    }
    pub fn reset(&mut self) {
        self.meter = Default::default();
        self.respawn = [0.; 14];
        self.clock = 0.;
    }
    pub(super) fn armor(&self, i: usize) -> ArmorState {
        ArmorState::from_level(match i {
            8..=11 if self.room == 1 => ArmorLevel::from_u8((i - 8) as u8),
            1 => ArmorLevel::from_u8(self.tier),
            2 | 3 => self.targets.armor_level(),
            4..=7 => ArmorLevel::from_u8(self.vest),
            _ => ArmorLevel::None,
        })
    }
    fn health(&self, i: usize) -> f32 {
        if matches!(i, 2 | 3) {
            self.targets.get(TargetField::Health)
        } else if i == 1 {
            100.
        } else {
            crate::balance::combat_balance().max_hp
        }
    }
    fn route(&self, i: usize) -> Vec2 {
        let t = self.clock;
        if self.room == 1 && (8..=11).contains(&i) {
            return center(ivec2(28 + (i as i32 - 8) * 2, 17));
        }
        if self.room == 2 {
            let p = self.ear.origins[i - 12];
            let axis = if cell(p).x == 9 { Vec2::X } else { Vec2::Y };
            return p + axis * (t * 2.4).sin().clamp(-0.8, 0.8) * 20.;
        }
        if i == 3 {
            return home(i)
                + Vec2::X * (t * self.targets.get(TargetField::Speed) * 0.008).sin() * 128.;
        }
        if !(4..=7).contains(&i) {
            return home(i);
        }
        let u = (self.route_time[i - 4] * [0.24, 0.49, 0.91][self.pace]) % 6.;
        let way = [(0., 0.), (4., 0.), (4., 1.), (4., 3.), (0., 3.), (0., 1.)];
        let n = u as usize;
        let pt = |n: usize| {
            let (x, y) = way[n % 6];
            vec2(x, if i % 2 == 0 { y } else { y * 1.1 }) * 32.
        };
        home(i)
            + pt(n).lerp(
                pt(n + 1),
                (u.fract() * if self.pace == 2 { 1.7 } else { 1.15 }).min(1.),
            )
    }
}
impl Battle {
    pub fn restore_wood(&mut self) {
        for (p, k) in woods() {
            if self
                .fighters
                .iter()
                .flatten()
                .any(|f| f.hp > 0. && cell(f.pos) == p)
            {
                continue;
            }
            self.board.set_cell(p, k);
            self.obstacle_hp[index(p)] = k.max_hp();
            self.wounded_obstacles.retain(|&t| t != p);
            self.scorched.remove(&p);
        }
        self.board_version = self.board_version.wrapping_add(1);
    }
    pub fn drill_tick(&mut self, dt: f32) {
        let Some(mut d) = self.facility.take() else {
            return;
        };
        let eye = self.fighters[0].as_ref().unwrap().pos;
        d.clock += dt;
        d.retreat = (d.retreat - dt).max(0.);
        d.feedback = (d.feedback - dt).max(0.);
        if d.room == 2 {
            d.elapsed += dt;
        }
        d.flash = (d.flash - dt).max(0.);
        while d
            .meter
            .recent
            .front()
            .is_some_and(|(t, _)| self.time - *t >= 5.)
        {
            d.meter.recent.pop_front();
        }
        if d.room == 0 {
            for &(pos, item) in &d.racks {
                if !self.drops.iter().any(|r| r.rack() && r.pos == pos) {
                    // A rack is a stable pickup, separate from the timed loot budget.
                    self.drops.push(GroundDrop {
                        id: self.next_entity_id,
                        origin: pos,
                        pos,
                        item,
                        death: None,
                        landing: None,
                        age: 0.35,
                        ttl: f32::MAX,
                    });
                    self.next_entity_id += 1;
                }
            }
        }
        for plate in &mut d.plates {
            plate.advance(self.time, dt, d.targets);
            if plate.knocked_at.is_none() {
                let fire = self
                    .grenades
                    .point_in_fire(plate.pos, crate::training::TARGET_RADIUS);
                let (units, _) = plate
                    .burn
                    .step_fire_damage(dt, fire.is_some(), fire.flatten());
                if units > 0 {
                    let dealt = plate.hit(self.time, units, Vec2::ZERO, DamageSource::Throwable);
                    d.meter.recent.push_back((self.time, dealt));
                }
            }
        }
        if d.room == 2 && dt > 0. {
            if d.ear.origins.is_empty() {
                for i in 12..=13 {
                    self.fighters[i].as_mut().unwrap().hp = 0.;
                }
            }
            let bodies = std::array::from_fn(|j| {
                self.fighters[12 + j]
                    .as_ref()
                    .filter(|f| f.hp > 0.)
                    .map(|f| f.pos)
            });
            d.ear
                .tick(&self.board, eye, dt, bodies, &mut self.sound_events);
            if d.ear.origins.is_empty() {
                d.ear.clock = 0.;
                d.ear.avoid = None;
            }
        }
        if d.room == 4 {
            d.restore += dt;
            if d.restore >= 20. {
                self.restore_wood();
                d.restore = 0.;
            }
        }
        d.fire -= dt;
        for i in 1..HOME.len() {
            let f = self.fighters[i].as_mut().unwrap();
            if !d.visible(i) {
                f.hp = 0.;
                continue;
            }
            d.respawn[i] -= dt;
            if d.respawn[i] > 0. {
                continue;
            }
            if (4..=7).contains(&i) {
                if f.hp <= 0. {
                    d.route_time[i - 4] = 0.;
                } else {
                    d.route_time[i - 4] += dt;
                }
            }
            let pos = d.route(i);
            if f.hp <= 0. || d.clock <= dt {
                f.hp = d.health(i);
                f.armor = d.armor(i);
                f.pos = if d.room == 2 {
                    d.ear.origins[i - 12]
                } else if (4..=7).contains(&i) {
                    home(i)
                } else {
                    pos
                };
                f.damage_window_timer = 0.;
                f.invuln_timer = 0.;
            }
            f.previous = f.pos;
            f.flash = (f.flash - dt).max(0.);
            f.damage_window_timer = (f.damage_window_timer - dt).max(0.);
            let delta = pos - f.pos;
            f.pos = self
                .board
                .move_body(f.pos, delta.clamp_length_max(dt * 220.));
            f.velocity = (f.pos - f.previous) / dt.max(0.001);
            f.facing = (eye - f.pos).normalize_or_zero();
            let run = f.velocity.length() > 80.;
            if let Some(step) =
                f.animation
                    .advance_with_motion(dt, f.velocity.length() > 1., run, false, false)
                && d.room == 3
                && d.steps
            {
                self.sound_events.push(SoundEvent::new(
                    Some(i),
                    f.pos,
                    if matches!(step, Footstep::Run) {
                        SoundKind::RunStep
                    } else {
                        SoundKind::WalkStep
                    },
                ));
            }
            if d.room == 3
                && d.counter > 0
                && d.fire <= 0.
                && self.board.visible(f.pos, eye)
                && f.pos.distance(eye) < 420.
            {
                d.fire = 1.25;
                d.flash = 0.25;
                self.sound_events
                    .push(SoundEvent::new(Some(i), f.pos, SoundKind::Gunshot));
                if d.counter == 2 {
                    self.bullets.push(Projectile {
                        human_launch: None,
                        release_distance: 0.,
                        special: None,
                        owner: i,
                        pos: f.pos,
                        dir: f.facing,
                        traveled: 0.,
                        visible_after: 0.,
                        owner_is_human: false,
                        range: 420.,
                        speed: 720.,
                        damage: 6.,
                        width: 0.,
                        height: GRIP_HEIGHT,
                        settings: None,
                        source: DamageSource::Bullet,
                    });
                }
            }
        }
        self.facility = Some(d);
    }
}

impl Ear {
    pub(super) fn cleared(&mut self, pos: Vec2) {
        self.avoid = Some(pos);
        self.clear_round();
    }
    pub fn clear_round(&mut self) {
        self.paths.clear();
        self.origins.clear();
        self.reveal = 0.;
        self.clock = 0.;
    }
}
impl Battle {
    pub fn change_exercise(&mut self, p: Vec2) {
        self.drops.retain(|d| d.landing.is_none());
        self.bullets.clear();
        self.trails.clear();
        self.grenades = Default::default();
        self.sound_events.clear();
        if let Some(d) = &mut self.facility {
            d.plates = if d.room == 1 {
                crate::training::classic_targets(d.targets, CLASSIC_LINE)
            } else {
                Vec::new()
            };
            // A new body cannot inherit an unfinished 100 HP cycle.
            d.meter.cycle = 0;
            d.meter.cycle_hp = 0;
            d.meter.launches.clear();
            d.respawn = [0.; 14];
            d.ear.avoid = None;
            d.fire = 1.;
            d.elapsed = 0.;
            d.feedback = 0.;
            d.retreat = 0.;
        }
        for (i, f) in self.fighters.iter_mut().enumerate() {
            if let Some(f) = f {
                f.burn = Default::default();
                f.smoke_blind = 0.;
                f.in_smoke = false;
                if i == 0 {
                    f.pos = p;
                    f.previous = p;
                } else {
                    f.hp = 0.;
                }
            }
        }
        self.drill_tick(0.);
    }
}

#[cfg(test)]
mod training_facility {
    use super::*;
    use crate::arena::Map;
    use crate::game::{AimTarget, Controls, Game};
    use crate::inventory::InvItemKind;
    use crate::profile::Profile;
    const DT: f32 = 1. / 60.;
    fn game() -> Game {
        let p = Profile::factory();
        Game::with_tuning(Map::Training, p.tuning, p.targets, p.weapons)
    }
    fn step(g: &mut Game, n: usize) {
        for _ in 0..n {
            g.advance_frame(DT, Controls::default(), |_| {});
        }
    }
    fn pickup(g: &mut Game, w: WeaponKind) {
        let p = g
            .drill()
            .unwrap()
            .racks
            .iter()
            .find(|(_, item)| matches!(item,DropItem::Slot(e) if e.item==SlotItem::Weapon(w)))
            .unwrap()
            .0;
        g.player.pos = p;
        step(g, 1);
        g.advance_frame(
            DT,
            Controls {
                pick_up: true,
                ..Default::default()
            },
            |_| {},
        );
        step(g, 40);
        assert_eq!(g.player.weapon, Some(w));
    }
    #[test]
    fn navigation_supply() {
        let mut g = game();
        assert!(matches!(g.map, Map::Skirmish(_)) && g.training.is_none());
        assert!(
            g.battle
                .as_ref()
                .unwrap()
                .board
                .connected_spawns(&[0, 1, 2, 3, 4].map(|i| cell(dock(i))))
        );
        assert_eq!(g.drill().unwrap().racks.len(), 54);
        for w in WeaponKind::ALL {
            assert!(
                g.drill()
                    .unwrap()
                    .racks
                    .iter()
                    .any(|(_, item)| matches!(item, DropItem::Slot(e) if e.item == SlotItem::Weapon(w))),
                "missing weapon {w:?} from armory racks"
            );
        }
        for n in 0..=1050 {
            let p = datum() + Vec2::Y * n as f32;
            assert_eq!(zone(p), 1);
            assert!(!g.battle.as_ref().unwrap().board.blocked(p, 5.));
        }
        for i in 0..5 {
            g.teleport(i);
            step(&mut g, 1);
            assert_eq!(g.drill().unwrap().room, i);
            assert!(!g.battle.as_ref().unwrap().board.blocked(g.player.pos, 4.));
        }
        g.teleport(0);
        pickup(&mut g, WeaponKind::Frost);
        let slot = g.player.loadout.active;
        assert!(
            g.inv_install_attachment(slot, AttachmentKind::Scope8)
                .is_ok()
        );
        g.exercise_action(1);
        g.exercise_action(0);
        assert!(g.player.inventory.ammo_count(AmmoCaliber::ALL[5]) > 0);
        g.exercise_action(2);
        assert_eq!(g.player.armor.level, ArmorLevel::Lv3);
    }
    #[test]
    fn range_shots() {
        for w in [
            WeaponKind::Frost,
            WeaponKind::Carbine,
            WeaponKind::Shotgun,
            WeaponKind::Saber,
        ] {
            let mut g = game();
            pickup(&mut g, w);
            g.teleport(1);
            let p = home(1);
            // Approach via the long lane. The expanded armory now occupies the west approach.
            g.player.pos = p + Vec2::Y * if w == WeaponKind::Saber { 21. } else { 50. };
            g.player.aim = -Vec2::Y;
            assert!(!g.battle.as_ref().unwrap().board.blocked(g.player.pos, 8.));
            let mut t = Profile::factory().tuning;
            t.carbine.set(Field::Damage, 23.);
            t.carbine.set(Field::Pellets, 4.);
            t.carbine.set(Field::Offset, 0.);
            t.carbine.set(Field::MuzzleSpread, 0.);
            g.apply_tuning(t);
            for i in 0..50 {
                g.advance_frame(
                    DT,
                    Controls {
                        attack: i == 0,
                        attack_pressed: i == 0,
                        aim_at: Some(AimTarget::World(p - Vec2::Y * 12.)),
                        ..Default::default()
                    },
                    |_| {},
                );
            }
            let m = &g.drill().unwrap().meter;
            println!("{w:?} {} {}", m.hits, m.total);
            assert_eq!(m.hits, 1, "{w:?}");
            assert!(m.total > 0);
            if w == WeaponKind::Carbine {
                assert!(m.total > 8000)
            }
            if w == WeaponKind::Frost {
                assert_eq!(m.total, 10000);
                assert_eq!(m.kills, 1)
            }
        }
    }
    #[test]
    fn armor_and_windows() {
        let mut g = game();
        g.teleport(1);
        g.exercise_action(0);
        let b = g.battle.as_mut().unwrap();
        let before = b.fighters[1].as_ref().unwrap().armor;
        let dmg = b.player_hit(1, 5000, DamageSource::Bullet);
        let d = b.facility.as_ref().unwrap();
        assert_eq!(d.meter.absorbed + dmg, 5000);
        assert!(d.meter.absorbed > 0);
        assert_eq!(b.fighters[1].as_ref().unwrap().armor, before);
        g.exercise_action(1);
        let b = g.battle.as_mut().unwrap();
        for _ in 0..3 {
            b.player_hit(1, 50000, DamageSource::Bullet);
        }
        let m = &b.facility.as_ref().unwrap().meter;
        assert_eq!(m.kills, 3);
        assert_eq!(m.ttk, Some((0., 1)));
        assert_eq!(m.dps(b.time, 1.), 300.);
        assert_eq!(m.dps(b.time, 5.), 60.);
        step(&mut g, 65);
        assert_eq!(g.drill().unwrap().meter.dps(g.time, 1.), 0.);
        g.exercise_action(2);
        assert_eq!(g.drill().unwrap().meter.total, 0);
        g.battle
            .as_mut()
            .unwrap()
            .player_hit(1, 9000, DamageSource::Bullet);
        g.teleport(2);
        g.teleport(1);
        g.battle
            .as_mut()
            .unwrap()
            .player_hit(1, 50000, DamageSource::Bullet);
        let m = &g.drill().unwrap().meter;
        assert_eq!(m.ttk, Some((0., 1)));
        assert!(m.total > 10000);
    }
    #[test]
    fn acoustic() {
        let mut g = game();
        g.teleport(2);
        g.exercise_action(1);
        g.exercise_action(2);
        step(&mut g, 50);
        assert!(g.fog.as_ref().unwrap().fog_enabled());
        assert!(g.sound_prints.is_empty());
        let d = g.drill_mut().unwrap();
        assert_eq!(d.ear.paths.len(), 2);
        let path = &d.ear.paths[0];
        assert!(path.len() > 3);
        let p = *path.last().unwrap();
        let board = setup().board;
        assert!(!board.visible(path[0], p));
        for pair in path.windows(2) {
            assert!(board.visible(pair[0], pair[1]));
        }
        d.ear.judge(p);
        assert_eq!(d.ear.error, 0.);
        assert_eq!(d.ear.grade(), "精准");
        step(&mut g, 125);
        assert_eq!(g.drill().unwrap().ear.paths.len(), 2);
        g.exercise_action(2);
        step(&mut g, 48);
        assert!(!g.sound_prints.is_empty());
    }
    #[test]
    fn arena() {
        let mut g = game();
        g.teleport(3);
        assert_eq!(g.drill().unwrap().counter, 2);
        g.exercise_action(5);
        g.exercise_action(0);
        g.exercise_action(0);
        step(&mut g, 70);
        let b = g.battle.as_mut().unwrap();
        assert!(b.bullets.is_empty());
        assert!(b.fighters[4].as_ref().unwrap().pos.distance(home(4)) > 10.);
        b.player_hit(4, 999999, DamageSource::Bullet);
        assert_eq!(b.fighters[4].as_ref().unwrap().hp, 0.);
        step(&mut g, 65);
        assert!(g.battle.as_ref().unwrap().fighters[4].as_ref().unwrap().hp > 0.);
        g.exercise_action(5);
        step(&mut g, 85);
        assert!(g.battle.as_ref().unwrap().bullets.is_empty());
        g.exercise_action(5);
        let mut seen = false;
        for _ in 0..180 {
            step(&mut g, 1);
            seen |= !g.battle.as_ref().unwrap().bullets.is_empty()
        }
        assert!(seen);
        let b = g.battle.as_mut().unwrap();
        // Exercise the live counter projectile against an almost defeated player.
        b.fighters[0].as_mut().unwrap().hp = 1.;
        let mut healed = false;
        for _ in 0..240 {
            step(&mut g, 1);
            if g.battle.as_ref().unwrap().human().unwrap().hp == max_hp() {
                healed = true;
                break;
            }
        }
        assert!(healed, "live counterfire must restore the defeated player");
        assert!(g.has_live_player());
    }
    #[test]
    fn utility() {
        let mut g = game();
        g.teleport(4);
        let b = g.battle.as_mut().unwrap();
        let p = home(8);
        let hp = b.fighters[8].as_ref().unwrap().hp;
        b.detonate_human_grenade_in_hand(GrenadeKind::Frag, p);
        assert!(b.fighters[8].as_ref().unwrap().hp < hp);
        let tile = ivec2(28, 32);
        assert!(b.damage_obstacle(tile, 10000).1);
        g.exercise_action(0);
        let b = g.battle.as_mut().unwrap();
        assert!(b.obstacle_hp(tile) > 0);
        assert!(b.damage_obstacle(tile, 10000).1);
        b.facility.as_mut().unwrap().restore = 19.99;
        b.drill_tick(DT);
        assert!(b.obstacle_hp(tile) > 0);
        b.detonate_human_grenade_in_hand(GrenadeKind::Smoke, p);
        b.detonate_human_grenade_in_hand(GrenadeKind::Incendiary, p);
        assert!(b.grenades.point_in_smoke(p) && !b.grenades.fires.is_empty());
        g.teleport(1);
        assert!(g.active_grenades().smokes.is_empty() && g.active_grenades().fires.is_empty());
        assert_eq!(g.drill().unwrap().meter.total, 0);
    }
    #[test]
    fn performance() {
        let mut g = game();
        g.teleport(3);
        g.exercise_action(0);
        g.exercise_action(0);
        let mut samples = vec![];
        for _ in 0..600 {
            let now = std::time::Instant::now();
            step(&mut g, 1);
            samples.push(now.elapsed().as_micros())
        }
        samples.sort();
        println!(
            "600 frames, us p50 {} p95 {} max {}",
            samples[300], samples[570], samples[599]
        );
    }

    #[test]
    fn routes_cadence_and_visibility() {
        let mut g = game();
        assert!(!g.return_to_editor(false));
        assert!(g.return_to_editor(true));
        assert!(g.restart_map() == Map::Training);
        g.teleport(3);
        for pace in 0..3 {
            let b = g.battle.as_mut().unwrap();
            let d = b.facility.as_mut().unwrap();
            d.pace = pace;
            for i in 4..8 {
                let speed = [0.24, 0.49, 0.91][pace];
                for t in 0..=600 {
                    d.route_time[i - 4] = t as f32 / (100. * speed);
                    let p = d.route(i);
                    assert!(!b.board.blocked(p, 4.), "{i} {p:?}");
                    if t == 600 {
                        assert!(p.distance(home(i)) < 0.01)
                    }
                }
            }
        }
        g.exercise_action(3);
        assert!(!g.fog.as_ref().unwrap().fog_enabled());
        g.exercise_action(4);
        for _ in 0..60 {
            step(&mut g, 1);
            assert!(
                g.battle
                    .as_ref()
                    .unwrap()
                    .sound_events
                    .iter()
                    .all(|e| e.source == Some(0))
            );
        }
        g.teleport(1);
        let mut t = TargetSettings::default();
        t.set(TargetField::Health, 150.);
        t.set(TargetField::Speed, 0.);
        t.set(TargetField::Recovery, 0.2);
        t.set(TargetField::Armor, 2.);
        g.exercise_settings(t);
        let b = g.battle.as_mut().unwrap();
        let f = b.fighters[3].as_ref().unwrap();
        assert_eq!(f.hp, 150.);
        assert_eq!(f.armor.level, ArmorLevel::Lv2);
        b.player_hit(3, 100000, DamageSource::Bullet);
        step(&mut g, 14);
        assert_eq!(
            g.battle.as_ref().unwrap().fighters[3].as_ref().unwrap().hp,
            150.
        );
    }
    #[test]
    fn isolation_and_angle() {
        let mut g = game();
        g.teleport(4);
        let b = g.battle.as_mut().unwrap();
        assert!(!b.damage_obstacle(ivec2(10, 33), 99999).0);
        b.fighters[0].as_mut().unwrap().smoke_blind = 10.;
        g.teleport(2);
        let b = g.battle.as_ref().unwrap();
        assert_eq!(b.human().unwrap().smoke_blind, 0.);
        let mut e = Ear::default();
        e.paths.push(vec![Vec2::ZERO, Vec2::X * 100.]);
        e.judge(Vec2::Y * 100.);
        assert!((e.degrees - 90.).abs() < 0.01);
        assert_eq!(e.grade(), "偏离");
        assert!((e.error - 141.42136).abs() < 0.01);
        for k in 0..5 {
            let mut events = vec![];
            let mut e = Ear {
                mode: k,
                ..Default::default()
            };
            e.tick(&b.board, dock(2), DT, [None; 2], &mut events);
            e.tick(&b.board, dock(2), 1., [None; 2], &mut events);
            assert_eq!(events.len(), 2);
            if k < 4 {
                assert_eq!(
                    events[0].kind,
                    [
                        SoundKind::WalkStep,
                        SoundKind::RunStep,
                        SoundKind::JumpLand,
                        SoundKind::Gunshot
                    ][k]
                );
            }
            if k == 3 {
                assert_eq!(events[1].kind, SoundKind::Reload)
            }
        }
    }
    #[test]
    fn interleaved_rounds() {
        let mut m = Meter::default();
        for id in [1, 2, 1] {
            m.record(0., id, 100, 25, false, false)
        }
        assert_eq!((m.hits, m.total, m.last, m.absorbed), (2, 300, 200, 50));
    }
    #[test]
    fn range_long() {
        use crate::arena::MapView;
        use crate::gun_settings::Field;
        let sniper = crate::weapon_settings::weapon_from_storage_key("snipers/sniper").unwrap();
        for w in [sniper, WeaponKind::Frost] {
            for n in [48, 480, 850, 1000, 1006, 1050] {
                let mut g = game();
                pickup(&mut g, w);
                g.teleport(1);
                loop {
                    g.exercise_action(5);
                    if MARKS[g.drill().unwrap().station] == n {
                        break;
                    }
                }
                let settings = g.player.carbine.settings;
                assert_eq!(settings[Field::Range], 1000.);
                #[allow(unused_mut)]
                let mut view = MapView::follow(g.map, g.player.pos);
                let pointer = view.screen_at(g.player.render_grip_origin() - Vec2::Y * 60.);
                assert!((48.0..270.).contains(&pointer.y));
                for frame in 0..135 {
                    #[cfg(feature = "client")]
                    crate::client_app::follow_player(
                        &mut view,
                        &g,
                        g.camera_subject(),
                        true,
                        pointer,
                        DT,
                    );
                    // Project the actual plate at its marked distance for muzzle convergence.
                    let pointer = view.pixel_aligned().screen_at(datum() - Vec2::Y * crate::weapon::GRIP_HEIGHT);
                    let fire = frame == 110;
                    if fire {
                        assert!(g.player.carbine.aim.ready());
                    }
                    g.advance_frame(
                        DT,
                        Controls {
                            aim_at: Some(AimTarget::Screen(pointer, view.pixel_aligned())),
                            charge: true,
                            aim_pressed: frame == 0,
                            attack: fire,
                            attack_pressed: fire,
                            ..Default::default()
                        },
                        |_| {},
                    );
                }
                let d = g.drill().unwrap();
                let shot = &d.flight;
                println!(
                    "range {w:?} mark={n} travel={:.3} raw={} hp={} hits={}",
                    shot.distance, shot.raw, shot.hp, d.meter.hits
                );
                assert!(shot.id > 0 && !shot.pending);
                if n > 1006 {
                    assert_eq!(
                        (shot.distance, shot.raw, shot.hp, d.meter.hits),
                        (1000., 0, 0, 0)
                    );
                } else {
                    assert!((shot.distance - f32::from(n)).abs() < 14.);
                    if n == 1006 {
                        assert!(shot.distance > 992.);
                    }
                    let raw = (settings[Field::Damage]
                        * 100.
                        * settings.curve.sample(shot.distance / 1000.))
                    .round() as u32;
                    assert_eq!(shot.raw, raw);
                    assert_eq!(shot.hp, raw.min(10000));
                    assert_eq!((d.meter.hits, d.meter.total), (1, u64::from(shot.hp)));
                }
            }
        }
    }

    #[test]
    fn training_supplies() {
        for w in [
            WeaponKind::Carbine,
            WeaponKind::Shotgun,
            WeaponKind::Crossbow,
            WeaponKind::Frost,
        ] {
            let mut g = game();
            pickup(&mut g, w);
            let cal = AmmoCaliber::for_weapon(w).unwrap();
            let rounds = |g: &Game| match w {
                WeaponKind::Shotgun => g.player.shotgun.rounds,
                WeaponKind::Crossbow => g.player.crossbow.rounds,
                _ => g.player.carbine.rounds(),
            };
            assert!(!g.drill().unwrap().ammo && !g.drill().unwrap().throws);
            g.exercise_action(1);
            g.exercise_action(6);
            g.teleport(1);
            let full = rounds(&g);
            for n in 0..3 {
                if n == 1 {
                    g.player.inventory.add_item(InvItemKind::Ammo {
                        caliber: cal,
                        count: 8,
                    });
                }
                if n == 2 {
                    g.exercise_action(6);
                }
                let before = g.player.inventory.ammo_count(cal);
                g.update(
                    DT,
                    Controls {
                        attack: true,
                        attack_pressed: true,
                        ..Default::default()
                    },
                );
                assert_eq!(rounds(&g) + 1, full, "{w:?} shot {n}");
                for _ in 0..260 {
                    g.update(
                        DT,
                        Controls {
                            reload: true,
                            ..Default::default()
                        },
                    );
                }
                assert_eq!(rounds(&g), full, "{w:?} reload {n}");
                assert_eq!(
                    g.player.inventory.ammo_count(cal),
                    before - u16::from(n == 2),
                    "{w:?}"
                );
            }
        }
    }
    #[test]
    fn training_throwables() {
        for kind in GrenadeKind::ALL {
            let mut g = game();
            g.exercise_action(7);
            g.teleport(4);
            assert!(g.drill().unwrap().throws && !g.drill().unwrap().ammo);
            let slot = crate::grenade::SLOT_THROWABLE;
            assert!(g.player.loadout.slots[slot].is_none());
            g.inv_equip_to_slot(slot, InvItemKind::Throwable { kind, count: 1 })
                .unwrap();
            g.select_combat_slot(slot);
            step(&mut g, 40);
            for n in 0..3 {
                if n == 2 {
                    g.exercise_action(7);
                }
                g.update(
                    DT,
                    Controls {
                        attack: true,
                        attack_pressed: true,
                        ..Default::default()
                    },
                );
                g.update(
                    DT,
                    Controls {
                        attack_released: true,
                        ..Default::default()
                    },
                );
                assert_eq!(g.battle.as_ref().unwrap().grenades.active.len(), n + 1);
                assert_eq!(g.player.active_throwable(), (n < 2).then_some((kind, 1)));
            }
        }
    }
    #[test]
    fn training_vests_and_vision() {
        let mut g = game();
        for i in 0..5 {
            g.teleport(i);
            assert_eq!(g.fog.as_ref().unwrap().fog_enabled(), matches!(i, 2 | 3));
        }
        g.teleport(1);
        let b = g.battle.as_mut().unwrap();
        for i in 8..12 {
            let mut expected = ArmorState::from_level(ArmorLevel::from_u8((i - 8) as u8));
            let (hp, _) = expected.absorb(2000, DamageSource::Bullet);
            assert_eq!(b.player_hit(i, 2000, DamageSource::Bullet), hp);
            assert_eq!(b.fighters[i].as_ref().unwrap().armor, expected);
        }
        let board = &b.board;
        let t = ivec2(22, 3);
        assert!(board.blocked(center(t), 5.));
        assert_eq!(board.blocked_projectile(center(t), 1., 99.), Some(t));
        assert!(crate::editor::fog::has_line_of_sight(
            board,
            center(t - IVec2::X),
            center(t + IVec2::X),
            false
        ));
        assert!(!crate::editor::fog::has_line_of_sight(
            board,
            center(ivec2(21, 2)),
            center(ivec2(23, 2)),
            false
        ));
        assert!(!Board::blank_with_side(44).glass(t));
        let dist = board.distances(cell(dock(0)));
        for x in 0..44 {
            for y in 0..44 {
                let t = ivec2(x, y);
                if board.cell_kind(t) == CellKind::Floor {
                    assert_ne!(dist[index(t)], u16::MAX, "unreachable {t:?}");
                    assert!(!board.blocked(center(t), 5.));
                }
            }
        }
        let low = center(ivec2(8, 36));
        assert!(board.blocked(low, 5.) && board.blocked_projectile(low, 1., 99.).is_none());
        let d = b.facility.as_mut().unwrap();
        let a = d.route(3);
        d.clock += 0.6;
        let z = d.route(3);
        assert_eq!(a.y, z.y);
        assert_ne!(a.x, z.x);
        let mut fog = crate::editor::fog::FogOfWar::new(false);
        let eye = dock(1);
        fog.update_with_smoke(
            board,
            0,
            eye,
            Vec2::X,
            false,
            &[crate::editor::fog::SmokeOccluder {
                center: eye + Vec2::X * 50.,
                radius: 15.,
            }],
        );
        assert!(!fog.smoke_clear(eye + Vec2::X * 100.));
        assert!(fog.smoke_clear(eye - Vec2::X * 100.));
    }
    #[test]
    fn training_hunt() {
        let mut g = game();
        pickup(&mut g, WeaponKind::Frost);
        g.teleport(2);
        step(&mut g, 2);
        let b = g.battle.as_ref().unwrap();
        let pos = b.fighters[12].as_ref().unwrap().pos;
        assert!(!b.board.visible(g.player.pos, pos));
        assert!(!g.drill().unwrap().ear.paths.is_empty());
        let axis = if pos.x < 304. { Vec2::X } else { -Vec2::X };
        g.player.pos = pos - axis * 50.;
        g.player.aim = axis;
        g.update(
            DT,
            Controls {
                attack: true,
                attack_pressed: true,
                aim_at: Some(AimTarget::World(pos - Vec2::Y * 12.)),
                ..Default::default()
            },
        );
        step(&mut g, 8);
        assert_eq!(
            g.drill().unwrap().clears,
            1,
            "eye {:?} target {:?} hp {} rounds {}",
            g.player.pos,
            pos,
            g.battle.as_ref().unwrap().fighters[12].as_ref().unwrap().hp,
            g.player.carbine.rounds()
        );
        let b = g.battle.as_ref().unwrap();
        let f = b.fighters[12].as_ref().unwrap();
        assert!(f.hp > 0. && !b.board.visible(g.player.pos, f.pos));
    }
    #[test]
    fn training_retreat() {
        let mut g = game();
        pickup(&mut g, WeaponKind::Frost);
        let slot = g.player.loadout.active;
        g.inv_install_attachment(slot, AttachmentKind::Scope8)
            .unwrap();
        g.exercise_action(0);
        g.exercise_action(2);
        g.teleport(3);
        step(&mut g, 2);
        g.player.carbine.set_rounds(1);
        g.player.save_active_ammo();
        let loadout = g.player.loadout;
        let stock = g.player.inventory.items.clone();
        let b = g.battle.as_mut().unwrap();
        let drops = b.drops.len();
        let f = b.fighters[0].as_mut().unwrap();
        f.pos = dock(3) + Vec2::X * 50.;
        f.armor.durability_units = 1;
        b.score_hit_internal(4, 0, 1000, Vec2::X, DamageSource::Bullet, false);
        assert!(!b.human().unwrap().armor.is_intact());
        b.score_hit_internal(4, 0, 999999, Vec2::X, DamageSource::Bullet, false);
        assert_eq!(b.human().unwrap().pos, dock(3));
        assert_eq!(
            b.human().unwrap().armor,
            ArmorState::from_level(ArmorLevel::Lv3)
        );
        assert_eq!(
            b.score_hit_internal(4, 0, 999999, Vec2::X, DamageSource::Bullet, false),
            0
        );
        assert_eq!(b.drops.len(), drops);
        assert!(b.human_respawn_remaining().is_none());
        step(&mut g, 1);
        assert_eq!(g.player.loadout, loadout);
        assert_eq!(g.player.inventory.items, stock);
        assert_eq!(g.player.carbine.rounds(), 1);
        assert!(g.inv_take_armor().is_some());
        let b = g.battle.as_mut().unwrap();
        b.facility.as_mut().unwrap().retreat = 0.;
        b.score_hit_internal(4, 0, 999999, Vec2::X, DamageSource::Throwable, false);
        assert_eq!(b.human().unwrap().armor, ArmorState::NONE);
    }

    #[test]
    fn training_real_consumption_outside_facility() {
        let p = Profile::factory();
        let mut g = Game::with_tuning(Map::Skirmish(setup()), p.tuning, p.targets, p.weapons);
        g.exercise_action(6);
        g.exercise_action(7);
        assert!(g.drill().is_none());
        let w = g.player.weapon.unwrap();
        let cal = AmmoCaliber::for_weapon(w).unwrap();
        let before = g.player.inventory.ammo_count(cal);
        g.player.carbine.set_rounds(0);
        for _ in 0..300 {
            g.update(
                DT,
                Controls {
                    reload: true,
                    ..Default::default()
                },
            );
        }
        assert!(g.player.carbine.rounds() > 0);
        assert_eq!(
            g.player.inventory.ammo_count(cal) + u16::from(g.player.carbine.rounds()),
            before
        );
        let slot = crate::grenade::SLOT_THROWABLE;
        g.inv_equip_to_slot(
            slot,
            InvItemKind::Throwable {
                kind: GrenadeKind::Frag,
                count: 1,
            },
        )
        .unwrap();
        g.select_combat_slot(slot);
        step(&mut g, 40);
        g.update(
            DT,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Default::default()
            },
        );
        g.update(
            DT,
            Controls {
                attack_released: true,
                ..Default::default()
            },
        );
        assert!(g.player.active_throwable().is_none());
        assert_eq!(g.battle.as_ref().unwrap().grenades.active.len(), 1);
    }

    #[test]
    fn training_stable_racks() {
        let mut g = game();
        let ids = |g: &Game| {
            g.battle
                .as_ref()
                .unwrap()
                .drops
                .iter()
                .filter(|r| r.rack())
                .map(|d| d.id)
                .collect::<Vec<_>>()
        };
        let first = ids(&g);
        assert_eq!(first.len(), 54);
        for frame in 1..=1805 {
            if frame == 700 {
                g.teleport(1);
            }
            if frame == 1300 {
                g.teleport(0);
            }
            g.update(DT, Controls::default());
            assert_eq!(ids(&g), first);
            if matches!(frame, 600 | 1200 | 1800) {
                println!(
                    "frame={frame} room={} stable={} first={}",
                    g.drill().unwrap().room,
                    first.len(),
                    first[0]
                );
            }
        }
        let racks = g.drill().unwrap().racks.clone();
        for (i, (p, _)) in racks.iter().enumerate() {
            assert_eq!(zone(*p), 0);
            assert!(!g.battle.as_ref().unwrap().board.blocked(*p, 8.));
            assert!(racks[..i].iter().all(|(q, _)| p.distance(*q) > 50.));
        }
        let (pos, item) = racks[0];
        g.player.pos = pos;
        step(&mut g, 1);
        let reference = g.vicinity_items()[0].reference;
        assert!(g.inv_take_from_vicinity(reference).is_some());
        assert!(g.inv_take_from_vicinity(reference).is_none());
        step(&mut g, 1);
        let b = g.battle.as_mut().unwrap();
        for _ in 0..100 {
            let id = b
                .drops
                .iter()
                .find(|d| d.rack() && d.pos == pos)
                .unwrap()
                .id;
            assert!(b.take_ground_drop(id) == Some(item));
            b.refund_pickup(pos, item);
            b.drill_tick(DT);
            assert_eq!(b.drops.len(), 54);
        }
        for _ in 0..80 {
            b.push_ground_drop(pos, item);
        }
        assert_eq!(b.drops.len(), 54 + 64);
        assert_eq!(b.drops.iter().filter(|d| d.rack()).count(), 54);
        b.update_step(None, 11., false);
        assert_eq!(b.drops.len(), 54);
        pickup(&mut g, WeaponKind::Frost);
        assert_eq!(ids(&g).len(), 54);
        g.teleport(2);
        g.teleport(0);
        assert_eq!(ids(&g).len(), 54);
    }
    #[test]
    fn training_classic_bullseyes() {
        let mut g = game();
        pickup(&mut g, WeaponKind::Carbine);
        g.teleport(1);
        let d = g.drill().unwrap();
        assert_eq!(d.plates.len(), 20);
        assert_eq!(d.plates.iter().filter(|t| t.track().is_some()).count(), 8);
        let old = crate::training::TrainingRange::new(d.targets);
        for (a, b) in d.plates.iter().zip(&old.targets) {
            assert!(
                (a.pos - CLASSIC_LINE - (b.pos - Vec2::Y * crate::arena::TRAINING_LINE_Y)).length()
                    < 0.001
            );
            assert_eq!(zone(a.pos), 1);
            assert!(!g.battle.as_ref().unwrap().board.blocked(a.pos, 13.));
        }
        let stationary = d.plates[0].pos;
        let moving = d.plates[3].pos;
        g.player.pos = stationary + Vec2::Y * 48.;
        g.player.aim = -Vec2::Y;
        g.update(
            DT,
            Controls {
                attack: true,
                attack_pressed: true,
                aim_at: Some(AimTarget::World(stationary - Vec2::Y * 12.)),
                ..Default::default()
            },
        );
        step(&mut g, 3);
        let d = g.drill().unwrap();
        assert_eq!(d.plates[0].health, 0);
        assert!(d.plates[0].knocked_at.is_some() && d.plates[0].flash > 0.);
        assert!(d.plates[0].impact_offset().length() > 0.);
        assert_ne!(d.plates[3].pos, moving);
        assert!(!g.damage_popups.is_empty());
        assert!(d.meter.dps(g.time, 1.) > 0.);
        step(&mut g, 305);
        assert!(g.drill().unwrap().plates[0].knocked_at.is_none());
        let mut targets = g.drill().unwrap().targets;
        targets.set(TargetField::Armor, 3.);
        targets.set(TargetField::Speed, 0.);
        g.exercise_settings(targets);
        let start = g.drill().unwrap().plates[3].pos;
        step(&mut g, 10);
        let plate = &g.drill().unwrap().plates[3];
        assert_eq!(start, plate.pos);
        assert_eq!(plate.armor.level, ArmorLevel::Lv3);
        g.teleport(0);
        assert!(g.drill().unwrap().plates.is_empty());
    }
}
