use crate::ammo::AmmoCaliber;
use crate::sim_math::*;
use crate::arena::{TRAINING_LINE_Y, bench_position};
use crate::armor::{ArmorLevel, ArmorState, DamageSource};
use crate::attachments::AttachmentKind;
use crate::grenade::{BurnState, GrenadeKind, SlotEntry, SlotItem};
use crate::inventory::BackpackKind;
use crate::localization::{Language, settings_dir};
use crate::weapon::{HEALTH_UNITS_PER_POINT, WeaponKind};
use std::{collections::VecDeque, fs, io};

pub const TARGET_RADIUS: f32 = 11.0;
pub const TARGET_DISTANCES: [u16; 4] = [48, 100, 156, 248];
pub const FIXED_LANES: [f32; 3] = [69.0, 142.0, 215.0];
pub const LANE_EDGES: [f32; 6] = [32.0, 105.0, 178.0, 251.0, 343.0, 435.0];
pub const WEAPON_RESET_TIME: f32 = 10.0;
const PICKUP_RADIUS: f32 = 22.0;
const IMPACT_TIME: f32 = 0.23;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum TargetField {
    Health,
    Speed,
    Recovery,
    Armor,
}

impl TargetField {
    pub const ALL: [Self; 4] = [Self::Health, Self::Speed, Self::Recovery, Self::Armor];

    pub fn label(self, language: Language) -> &'static str {
        match self {
            Self::Health => language.text("TARGET HEALTH", "标靶血量"),
            Self::Speed => language.text("MOVE SPEED %", "移动速度（%）"),
            Self::Recovery => language.text("RECOVERY S", "恢复时间（秒）"),
            Self::Armor => language.text("ARMOR LV", "护甲等级"),
        }
    }

    pub fn limits(self) -> (f32, f32, f32) {
        match self {
            Self::Health => (0.1, 1000.0, 1.0),
            Self::Speed => (0.0, 400.0, 10.0),
            Self::Recovery => (0.2, 120.0, 0.5),
            Self::Armor => (0.0, 3.0, 1.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct TargetSettings([f32; TargetField::ALL.len()]);

impl Default for TargetSettings {
    fn default() -> Self {
        Self([10.0, 100.0, 5.0, 0.0])
    }
}

impl TargetSettings {
    pub fn get(self, field: TargetField) -> f32 {
        self.0[field as usize]
    }

    pub fn set(&mut self, field: TargetField, value: f32) {
        if value.is_finite() {
            let (min, max, _) = field.limits();
            let v = if field == TargetField::Armor {
                value.round()
            } else {
                value
            };
            self.0[field as usize] = v.clamp(min, max);
        }
    }

    pub fn health(self) -> u32 {
        (self.get(TargetField::Health) * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32
    }

    pub fn recovery(self) -> f32 {
        self.get(TargetField::Recovery)
    }

    pub fn armor_level(self) -> ArmorLevel {
        ArmorLevel::from_u8(self.get(TargetField::Armor).round() as u8)
    }

    pub fn load() -> Self {
        let mut settings = Self::default();
        if let Ok(values) = fs::read_to_string(settings_dir().join("targets-v1.cfg")) {
            for (field, value) in TargetField::ALL.into_iter().zip(values.split_whitespace()) {
                if let Ok(value) = value.parse() {
                    settings.set(field, value);
                }
            }
        }
        settings
    }

    pub fn save(self) -> io::Result<()> {
        let dir = settings_dir();
        fs::create_dir_all(&dir)?;
        let temp = dir.join("targets-v1.tmp");
        let [health, speed, recovery, armor] = self.0;
        fs::write(&temp, format!("{health} {speed} {recovery} {armor}\n"))?;
        fs::rename(temp, dir.join("targets-v1.cfg"))
    }
}

pub struct WeaponBench {
    pub kind: WeaponKind,
    pub pos: Vec2,
    pub ready_at: f32,
}

pub struct GrenadeRack {
    pub kind: GrenadeKind,
    pub pos: Vec2,
}

pub struct ArmorStand {
    pub level: ArmorLevel,
    pub pos: Vec2,
}

pub struct BackpackStand {
    pub kind: BackpackKind,
    pub pos: Vec2,
}

pub struct AmmoRack {
    pub caliber: AmmoCaliber,
    pub pos: Vec2,
}

pub struct AttachmentStand {
    pub kind: AttachmentKind,
    pub pos: Vec2,
}

pub struct GroundWeapon {
    pub entry: SlotEntry,
    pub pos: Vec2,
    pub direction: Vec2,
    pub expires_at: f32,
}

pub struct GroundArmor {
    pub armor: ArmorState,
    pub pos: Vec2,
    pub expires_at: f32,
}

pub struct GroundBackpack {
    pub kind: BackpackKind,
    pub pos: Vec2,
    pub expires_at: f32,
}

pub struct GroundAmmo {
    pub caliber: AmmoCaliber,
    pub count: u16,
    pub pos: Vec2,
    pub expires_at: f32,
}

pub struct GroundAttachment {
    pub kind: AttachmentKind,
    pub pos: Vec2,
    pub expires_at: f32,
}

#[derive(Clone, Copy)]
pub enum Pickup {
    Bench(usize),
    Rack(usize),
    Ground(usize),
}

#[derive(Clone, Copy)]
pub enum TrainingVicinity {
    Bench(usize),
    Rack(usize),
    ArmorStand(usize),
    BackpackStand(usize),
    AmmoRack(usize),
    AttachmentStand(usize),
    GroundItem(usize),
    GroundArmor(usize),
    GroundBackpack(usize),
    GroundAmmo(usize),
    GroundAttachment(usize),
}

pub struct TrainingTarget {
    pub pos: Vec2,
    pub previous_pos: Vec2,
    pub flash: f32,
    pub health: u32,
    pub armor: ArmorState,
    pub knocked_at: Option<f32>,
    pub burn: BurnState,
    impact_left: f32,
    impact: Vec2,
    patrol_time: f32,
    patrol: Option<Patrol>,
}

struct Patrol {
    start: Vec2,
    end: Vec2,
    speed: f32,
    phase: f32,
}

impl Patrol {
    fn position(&self, time: f32) -> Vec2 {
        let step = time * self.speed / self.start.distance(self.end) + self.phase;
        let leg = 1.0 - (step.rem_euclid(2.0) - 1.0).abs();
        self.start.lerp(self.end, leg)
    }
}

impl TrainingTarget {
    fn stationary(pos: Vec2, health: u32, armor_level: ArmorLevel) -> Self {
        Self {
            pos,
            previous_pos: pos,
            flash: 0.0,
            health,
            armor: ArmorState::from_level(armor_level),
            knocked_at: None,
            burn: BurnState::default(),
            impact_left: 0.0,
            impact: Vec2::ZERO,
            patrol_time: 0.0,
            patrol: None,
        }
    }

    fn moving(patrol: Patrol, health: u32, armor_level: ArmorLevel) -> Self {
        let pos = patrol.position(0.0);
        Self {
            patrol: Some(patrol),
            ..Self::stationary(pos, health, armor_level)
        }
    }

    pub fn track(&self) -> Option<(Vec2, Vec2)> {
        self.patrol
            .as_ref()
            .map(|patrol| (patrol.start, patrol.end))
    }

    pub fn impact_offset(&self) -> Vec2 {
        let strength = self.impact_left / IMPACT_TIME;
        let swing = ((1.0 - strength) * std::f32::consts::TAU * 1.5).sin();
        self.impact * strength * swing
    }

    pub(crate) fn hit(&mut self, now: f32, damage: u32, recoil: Vec2, source: DamageSource) -> u32 {
        let target = self;
        if target.health == 0 || damage == 0 {
            return 0;
        }
        let (hp_damage, _) = target.armor.absorb(damage, source);
        let dealt = hp_damage.min(target.health);
        target.flash = 0.10;
        target.impact_left = IMPACT_TIME;
        let direction = recoil.normalize_or_zero();
        let strength = (1.5 + dealt as f32 / 100.0).min(6.0);
        target.impact = vec2(direction.x + 0.5, direction.y * 0.4) * strength;
        if dealt == 0 {
            return 0;
        }
        target.health -= dealt;
        if target.health == 0 {
            target.knocked_at = Some(now);
        }
        dealt
    }
    pub(crate) fn advance(&mut self, now: f32, dt: f32, settings: TargetSettings) {
        self.previous_pos = self.pos;
        self.flash = (self.flash - dt).max(0.0);
        self.impact_left = (self.impact_left - dt).max(0.0);
        if let Some(knocked_at) = self.knocked_at {
            self.burn.clear();
            if now - knocked_at >= settings.recovery() {
                self.knocked_at = None;
                self.health = settings.health();
                self.armor = ArmorState::from_level(settings.armor_level());
            }
        } else if let Some(patrol) = &self.patrol {
            self.patrol_time += dt * settings.get(TargetField::Speed) / 100.0;
            self.pos = patrol.position(self.patrol_time);
        }
    }
}

pub struct TrainingRange {
    pub settings: TargetSettings,
    pub targets: Vec<TrainingTarget>,
    pub benches: [WeaponBench; WeaponKind::ALL.len()],
    pub grenade_racks: [GrenadeRack; GrenadeKind::ALL.len()],
    pub armor_stands: [ArmorStand; 3],
    pub backpack_stands: [BackpackStand; 3],
    pub ammo_racks: [AmmoRack; AmmoCaliber::ALL.len()],
    pub attachment_stands: [AttachmentStand; AttachmentKind::ALL.len()],
    pub dropped: Vec<GroundWeapon>,
    pub dropped_armor: Vec<GroundArmor>,
    pub dropped_backpacks: Vec<GroundBackpack>,
    pub dropped_ammo: Vec<GroundAmmo>,
    pub dropped_attachments: Vec<GroundAttachment>,
    pub total: u64,
    pub dps: u64,
    recent_hits: VecDeque<(f32, u32)>,
}

pub(crate) fn classic_targets(settings: TargetSettings, line: Vec2) -> Vec<TrainingTarget> {
    let health = settings.health();
    let armor_level = settings.armor_level();
    let mut targets = Vec::with_capacity(TARGET_DISTANCES.len() * (FIXED_LANES.len() + 2));
    for (row, distance) in TARGET_DISTANCES.into_iter().enumerate() {
        let y = line.y - f32::from(distance);
        let stagger = (row as f32 - 1.0) * 21.0;
        for x in FIXED_LANES {
            targets.push(TrainingTarget::stationary(
                vec2(line.x + x + stagger, y),
                health,
                armor_level,
            ));
        }
        for lane in 3..5 {
            targets.push(TrainingTarget::moving(
                Patrol {
                    start: vec2(line.x + LANE_EDGES[lane] + 12.0, y),
                    end: vec2(line.x + LANE_EDGES[lane + 1] - 12.0, y),
                    speed: 35.0 + row as f32 * 13.0 + (lane - 3) as f32 * 8.0,
                    phase: row as f32 * 0.35 + (lane - 3) as f32 * 0.7,
                },
                health,
                armor_level,
            ));
        }
    }
    targets
}

impl TrainingRange {
    pub fn new(settings: TargetSettings) -> Self {
        let targets = classic_targets(settings, vec2(0., TRAINING_LINE_Y));
        Self {
            settings,
            targets,
            benches: std::array::from_fn(|index| WeaponBench {
                kind: WeaponKind::ALL[index],
                pos: bench_position(index),
                ready_at: 0.0,
            }),
            grenade_racks: std::array::from_fn(|index| GrenadeRack {
                kind: GrenadeKind::ALL[index],
                pos: vec2(396.0 + index as f32 * 28.0, TRAINING_LINE_Y + 9.0),
            }),
            armor_stands: std::array::from_fn(|index| ArmorStand {
                level: ArmorLevel::ALL_VESTS[index],
                pos: vec2(84.0 + index as f32 * 26.0, TRAINING_LINE_Y + 9.0),
            }),
            backpack_stands: std::array::from_fn(|index| BackpackStand {
                kind: BackpackKind::ALL[index],
                pos: vec2(224.0 + index as f32 * 30.0, TRAINING_LINE_Y + 9.0),
            }),
            ammo_racks: std::array::from_fn(|index| AmmoRack {
                caliber: AmmoCaliber::ALL[index],
                pos: vec2(120.0 + index as f32 * 35.0, TRAINING_LINE_Y + 35.0),
            }),
            attachment_stands: std::array::from_fn(|index| AttachmentStand {
                kind: AttachmentKind::ALL[index],
                // Keep the bench approach clear. The first row shares space with ammo.
                pos: if index < 5 {
                    vec2(325.0 + index as f32 * 32.0, TRAINING_LINE_Y + 34.0)
                } else {
                    vec2(40.0 + (index - 5) as f32 * 40.0, TRAINING_LINE_Y + 57.0)
                },
            }),
            dropped: Vec::new(),
            dropped_armor: Vec::new(),
            dropped_backpacks: Vec::new(),
            dropped_ammo: Vec::new(),
            dropped_attachments: Vec::new(),
            total: 0,
            dps: 0,
            recent_hits: VecDeque::new(),
        }
    }

    pub fn armor_stand_near(&self, pos: Vec2, height: f32) -> Option<(Vec2, ArmorLevel)> {
        if height >= 6.0 {
            return None;
        }
        self.armor_stands
            .iter()
            .map(|stand| (pos.distance_squared(stand.pos), stand.pos, stand.level))
            .filter(|(dist, _, _)| *dist <= PICKUP_RADIUS.powi(2))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at, lv)| (at, lv))
    }

    pub fn backpack_stand_near(&self, pos: Vec2, height: f32) -> Option<(Vec2, BackpackKind)> {
        if height >= 6.0 {
            return None;
        }
        self.backpack_stands
            .iter()
            .map(|stand| (pos.distance_squared(stand.pos), stand.pos, stand.kind))
            .filter(|(dist, _, _)| *dist <= PICKUP_RADIUS.powi(2))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at, kind)| (at, kind))
    }

    pub fn dropped_armor_near(&self, pos: Vec2, height: f32, now: f32) -> Option<usize> {
        if height >= 6.0 {
            return None;
        }
        self.dropped_armor
            .iter()
            .enumerate()
            .filter(|(_, item)| now < item.expires_at && pos.distance_squared(item.pos) <= PICKUP_RADIUS.powi(2))
            .min_by(|(_, a), (_, b)| {
                pos.distance_squared(a.pos).total_cmp(&pos.distance_squared(b.pos))
            })
            .map(|(i, _)| i)
    }

    pub fn dropped_backpack_near(&self, pos: Vec2, height: f32, now: f32) -> Option<usize> {
        if height >= 6.0 {
            return None;
        }
        self.dropped_backpacks
            .iter()
            .enumerate()
            .filter(|(_, item)| now < item.expires_at && pos.distance_squared(item.pos) <= PICKUP_RADIUS.powi(2))
            .min_by(|(_, a), (_, b)| {
                pos.distance_squared(a.pos).total_cmp(&pos.distance_squared(b.pos))
            })
            .map(|(i, _)| i)
    }

    pub fn dropped_ammo_near(&self, pos: Vec2, height: f32, now: f32) -> Option<usize> {
        if height >= 6.0 {
            return None;
        }
        self.dropped_ammo
            .iter()
            .enumerate()
            .filter(|(_, item)| now < item.expires_at && pos.distance_squared(item.pos) <= PICKUP_RADIUS.powi(2))
            .min_by(|(_, a), (_, b)| {
                pos.distance_squared(a.pos).total_cmp(&pos.distance_squared(b.pos))
            })
            .map(|(i, _)| i)
    }

    pub fn dropped_attachment_near(&self, pos: Vec2, height: f32, now: f32) -> Option<usize> {
        if height >= 6.0 {
            return None;
        }
        self.dropped_attachments
            .iter()
            .enumerate()
            .filter(|(_, item)| now < item.expires_at && pos.distance_squared(item.pos) <= PICKUP_RADIUS.powi(2))
            .min_by(|(_, a), (_, b)| {
                pos.distance_squared(a.pos).total_cmp(&pos.distance_squared(b.pos))
            })
            .map(|(i, _)| i)
    }

    pub fn ammo_rack_near(&self, pos: Vec2, height: f32) -> Option<(Vec2, AmmoCaliber)> {
        if height >= 6.0 {
            return None;
        }
        self.ammo_racks
            .iter()
            .map(|rack| (pos.distance_squared(rack.pos), rack.pos, rack.caliber))
            .filter(|(dist, _, _)| *dist <= PICKUP_RADIUS.powi(2))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at, cal)| (at, cal))
    }

    pub fn attachment_stand_near(
        &self,
        pos: Vec2,
        height: f32,
    ) -> Option<(Vec2, AttachmentKind)> {
        if height >= 6.0 {
            return None;
        }
        self.attachment_stands
            .iter()
            .map(|stand| (pos.distance_squared(stand.pos), stand.pos, stand.kind))
            .filter(|(dist, _, _)| *dist <= PICKUP_RADIUS.powi(2))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at, kind)| (at, kind))
    }

    pub fn pickup_near(&self, pos: Vec2, height: f32, now: f32) -> Option<(Vec2, Pickup)> {
        if height >= 6.0 {
            return None;
        }
        let ground = self
            .dropped
            .iter()
            .enumerate()
            .filter(|(_, item)| now < item.expires_at)
            .map(|(index, item)| (item.pos, Pickup::Ground(index)));
        let benches = self
            .benches
            .iter()
            .enumerate()
            .filter(|(_, bench)| now >= bench.ready_at)
            .map(|(index, bench)| (bench.pos, Pickup::Bench(index)));
        let racks = self
            .grenade_racks
            .iter()
            .enumerate()
            .map(|(index, rack)| (rack.pos, Pickup::Rack(index)));
        ground
            .chain(benches)
            .chain(racks)
            .map(|(at, item)| (pos.distance_squared(at), at, item))
            .filter(|(distance, _, _)| *distance <= PICKUP_RADIUS.powi(2))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at, item)| (at, item))
    }

    pub fn take_item(&mut self, pickup: Pickup, now: f32) -> SlotEntry {
        match pickup {
            Pickup::Bench(index) => {
                let bench = &mut self.benches[index];
                bench.ready_at = now + WEAPON_RESET_TIME;
                SlotEntry::weapon(bench.kind)
            }
            Pickup::Rack(index) => SlotEntry::throwable(self.grenade_racks[index].kind, 1),
            Pickup::Ground(index) => {
                if let SlotItem::Throwable(gkind) = self.dropped[index].entry.item
                    && self.dropped[index].entry.count > 1
                {
                    self.dropped[index].entry.count -= 1;
                    return SlotEntry::throwable(gkind, 1);
                }
                self.dropped.swap_remove(index).entry
            }
        }
    }

    pub fn apply_settings(&mut self, settings: TargetSettings) {
        if settings.health() != self.settings.health() {
            for target in &mut self.targets {
                if target.knocked_at.is_none() {
                    target.health = settings.health();
                }
            }
        }
        if settings.armor_level() != self.settings.armor_level() {
            let next_armor = ArmorState::from_level(settings.armor_level());
            for target in &mut self.targets {
                if target.knocked_at.is_none() {
                    target.armor = next_armor;
                }
            }
        }
        self.settings = settings;
    }

    pub fn hit(
        &mut self,
        index: usize,
        now: f32,
        damage: u32,
        recoil: Vec2,
        source: DamageSource,
    ) -> u32 {
        let dealt = self.targets[index].hit(now, damage, recoil, source);
        if dealt == 0 {
            return 0;
        }
        self.total += u64::from(dealt);
        self.dps += u64::from(dealt);
        self.recent_hits.push_back((now, dealt));
        dealt
    }

    pub fn drop_armor(&mut self, armor: ArmorState, pos: Vec2, now: f32) {
        if armor.is_intact() {
            self.dropped_armor.push(GroundArmor {
                armor,
                pos,
                expires_at: now + WEAPON_RESET_TIME,
            });
        }
    }

    pub fn drop_backpack(&mut self, kind: BackpackKind, pos: Vec2, now: f32) {
        self.dropped_backpacks.push(GroundBackpack {
            kind,
            pos,
            expires_at: now + WEAPON_RESET_TIME,
        });
    }

    pub fn drop_ammo(&mut self, caliber: AmmoCaliber, count: u16, pos: Vec2, now: f32) {
        if count > 0 {
            self.dropped_ammo.push(GroundAmmo {
                caliber,
                count,
                pos,
                expires_at: now + WEAPON_RESET_TIME,
            });
        }
    }

    pub fn drop_attachment(&mut self, kind: AttachmentKind, pos: Vec2, now: f32) {
        self.dropped_attachments.push(GroundAttachment {
            kind,
            pos,
            expires_at: now + WEAPON_RESET_TIME,
        });
    }

    pub fn nearby_vicinity(
        &self,
        pos: Vec2,
        height: f32,
        now: f32,
    ) -> Vec<TrainingVicinity> {
        if height >= 8.0 {
            return Vec::new();
        }
        let max_sq = (PICKUP_RADIUS * 1.45).powi(2);
        let mut found: Vec<(f32, TrainingVicinity)> = Vec::new();
        for (i, item) in self.dropped.iter().enumerate() {
            let d = pos.distance_squared(item.pos);
            if now < item.expires_at && d <= max_sq {
                found.push((d, TrainingVicinity::GroundItem(i)));
            }
        }
        for (i, vest) in self.dropped_armor.iter().enumerate() {
            let d = pos.distance_squared(vest.pos);
            if now < vest.expires_at && d <= max_sq {
                found.push((d, TrainingVicinity::GroundArmor(i)));
            }
        }
        for (i, pack) in self.dropped_backpacks.iter().enumerate() {
            let d = pos.distance_squared(pack.pos);
            if now < pack.expires_at && d <= max_sq {
                found.push((d, TrainingVicinity::GroundBackpack(i)));
            }
        }
        for (i, ammo) in self.dropped_ammo.iter().enumerate() {
            let d = pos.distance_squared(ammo.pos);
            if now < ammo.expires_at && d <= max_sq {
                found.push((d, TrainingVicinity::GroundAmmo(i)));
            }
        }
        for (i, att) in self.dropped_attachments.iter().enumerate() {
            let d = pos.distance_squared(att.pos);
            if now < att.expires_at && d <= max_sq {
                found.push((d, TrainingVicinity::GroundAttachment(i)));
            }
        }
        for (i, stand) in self.armor_stands.iter().enumerate() {
            let d = pos.distance_squared(stand.pos);
            if d <= max_sq {
                found.push((d, TrainingVicinity::ArmorStand(i)));
            }
        }
        for (i, stand) in self.backpack_stands.iter().enumerate() {
            let d = pos.distance_squared(stand.pos);
            if d <= max_sq {
                found.push((d, TrainingVicinity::BackpackStand(i)));
            }
        }
        for (i, rack) in self.ammo_racks.iter().enumerate() {
            let d = pos.distance_squared(rack.pos);
            if d <= max_sq {
                found.push((d, TrainingVicinity::AmmoRack(i)));
            }
        }
        for (i, stand) in self.attachment_stands.iter().enumerate() {
            let d = pos.distance_squared(stand.pos);
            if d <= max_sq {
                found.push((d, TrainingVicinity::AttachmentStand(i)));
            }
        }
        for (i, rack) in self.grenade_racks.iter().enumerate() {
            let d = pos.distance_squared(rack.pos);
            if d <= max_sq {
                found.push((d, TrainingVicinity::Rack(i)));
            }
        }
        for (i, bench) in self.benches.iter().enumerate() {
            let d = pos.distance_squared(bench.pos);
            if now >= bench.ready_at && d <= max_sq {
                found.push((d, TrainingVicinity::Bench(i)));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, v)| v).collect()
    }

    pub fn advance(&mut self, now: f32, dt: f32) {
        self.dropped.retain(|item| now < item.expires_at);
        self.dropped_armor.retain(|item| now < item.expires_at);
        self.dropped_backpacks.retain(|item| now < item.expires_at);
        self.dropped_ammo.retain(|item| now < item.expires_at);
        self.dropped_attachments.retain(|item| now < item.expires_at);
        for target in &mut self.targets {
            target.advance(now, dt, self.settings);
        }
        while let Some(&(time, damage)) = self.recent_hits.front() {
            if now - time < 1.0 {
                break;
            }
            self.recent_hits.pop_front();
            self.dps -= u64::from(damage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_damage_expires_without_changing_the_total() {
        let mut target = TrainingRange::new(TargetSettings::default());
        target.hit(0, 0.0, 100, Vec2::X, DamageSource::Bullet);
        target.hit(2, 0.5, 45, Vec2::X, DamageSource::Bullet);
        target.advance(0.9, 0.4);
        assert_eq!((target.total, target.dps), (145, 145));
        target.advance(1.0, 0.1);
        assert_eq!((target.total, target.dps), (145, 45));
        target.advance(1.5, 0.5);
        assert_eq!((target.total, target.dps), (145, 0));
    }

    #[test]
    fn target_armor_absorbs_by_source_and_resets_on_recovery() {
        let mut settings = TargetSettings::default();
        settings.set(TargetField::Health, 20.0);
        settings.set(TargetField::Armor, 1.0);
        let mut range = TrainingRange::new(settings);
        assert_eq!(range.targets[0].armor, ArmorState::from_level(ArmorLevel::Lv1));

        // 10.0 damage vs Lv.1 (30% bullet reduction, 100 durability): deals 7, absorbs 3.
        let dealt_bullet = range.hit(0, 0.0, 1000, Vec2::X, DamageSource::Bullet);
        assert_eq!(dealt_bullet, 700);
        assert_eq!(range.targets[0].health, 1300);
        assert_eq!(range.targets[0].armor.durability_units, 9700);

        // Melee reduction is 15%.
        let dealt_melee = range.hit(0, 0.1, 1000, Vec2::X, DamageSource::Melee);
        assert_eq!(dealt_melee, 850);
        assert_eq!(range.targets[0].health, 450);
        assert_eq!(range.targets[0].armor.durability_units, 9550);

        // Throwable reduction (10% for Lv.1): 5.0 throwable -> 4.5 HP, 0.5 absorbed.
        let dealt_frag = range.hit(0, 0.2, 500, Vec2::X, DamageSource::Throwable);
        assert_eq!(dealt_frag, 450);
        assert_eq!(range.targets[0].health, 0);
        assert_eq!(range.targets[0].armor.durability_units, 9500);
        assert!(range.targets[0].knocked_at.is_some());

        // Advancing past recovery restores full target HP and fresh Lv.1 vest.
        let rec = settings.recovery();
        range.advance(0.2 + rec, rec);
        assert!(range.targets[0].knocked_at.is_none());
        assert_eq!(range.targets[0].health, 2000);
        assert_eq!(range.targets[0].armor, ArmorState::from_level(ArmorLevel::Lv1));
    }

    #[test]
    fn moving_targets_patrol_back_and_forth_while_fixed_targets_stay_put() {
        let mut range = TrainingRange::new(TargetSettings::default());
        let floor = crate::arena::TRAINING_FLOOR;
        assert_eq!(
            range
                .targets
                .iter()
                .filter(|target| target.track().is_none())
                .count(),
            FIXED_LANES.len() * TARGET_DISTANCES.len()
        );
        assert_eq!(
            range
                .targets
                .iter()
                .filter(|target| target.track().is_some())
                .count(),
            2 * TARGET_DISTANCES.len()
        );
        assert!(
            range
                .targets
                .iter()
                .all(|target| floor.contains(target.pos))
        );
        for (row, distance) in range.targets.chunks_exact(5).zip(TARGET_DISTANCES) {
            let y = TRAINING_LINE_Y - f32::from(distance);
            assert!(row.iter().all(|target| target.pos.y == y));
            assert!(row[3..].iter().all(|target| {
                let (start, end) = target.track().unwrap();
                start.y == y && end.y == y && floor.contains(start) && floor.contains(end)
            }));
        }
        let fixed = range.targets[0].pos;
        let start = range.targets[3].pos;
        let (_, end) = range.targets[3].track().unwrap();
        let travel_time = start.distance(end) / 35.0;
        range.advance(travel_time, travel_time);
        assert!(range.targets[3].pos.distance(end) < 0.01);
        assert_eq!(range.targets[3].previous_pos, start);
        range.advance(travel_time * 2.0, travel_time);
        assert!(range.targets[3].pos.distance(start) < 0.01);
        assert_eq!(range.targets[0].pos, fixed);
    }
}
