use crate::sim_math::*;

use crate::arena::Map;
use crate::armor::ArmorLevel;
use crate::attachments::WeaponAttachments;
#[cfg(test)]
use crate::editor::board::HIGH_WALL_THROW_CLEAR;
use crate::editor::fog::SmokeOccluder;
use crate::weapon::{HEALTH_UNITS_PER_POINT, WeaponKind};

pub const MAX_THROW_RANGE: f32 = 220.0;
pub const MIN_THROW_RANGE: f32 = 18.0;
pub const GRENADE_RADIUS: f32 = 3.2;
pub const GRENADE_THROW_START_HEIGHT: f32 = 12.0;

pub const MAX_THROWABLE_STACK: u8 = 3;
pub const CRATE_THROWABLE_COUNT: u8 = 1;
pub const PIN_PULL_TIME: f32 = 0.42;

pub const FRAG_FUSE: f32 = 2.5;
pub const SMOKE_FUSE: f32 = 2.2;
pub const FRAG_RADIUS: f32 = 76.0;
pub const FRAG_MAX_DAMAGE: f32 = 9.5;
pub const FRAG_MIN_DAMAGE: f32 = 2.8;
pub const FRAG_WOOD_RADIUS: f32 = 52.0;
pub const FRAG_WOOD_DAMAGE: u32 = 550;

pub const SMOKE_RADIUS: f32 = 72.0;
#[allow(dead_code)]
pub const SMOKE_DURATION: f32 = 11.0;

pub const FIRE_CELL: f32 = 16.0;
pub const FIRE_SPREAD_RADIUS: f32 = 66.0;
pub const FIRE_STEP_DELAY: f32 = 0.085;
pub const FIRE_MAX_PATCHES: usize = 26;
#[allow(dead_code)]
pub const FIRE_DURATION: f32 = 6.5;
#[allow(dead_code)]
pub const FIRE_DPS: f32 = 1.75;
#[allow(dead_code)]
pub const BURN_DURATION: f32 = 3.0;
#[allow(dead_code)]
pub const BURN_DPS: f32 = 0.85;
pub const FIRE_TICK_INTERVAL: f32 = 0.35;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
pub enum GrenadeKind {
    Frag,
    Smoke,
    Incendiary,
}

impl GrenadeKind {
    pub const ALL: [GrenadeKind; 3] = [
        GrenadeKind::Frag,
        GrenadeKind::Smoke,
        GrenadeKind::Incendiary,
    ];

    pub const fn accent_color(self) -> Color {
        match self {
            Self::Frag => Color::new(0.45, 0.72, 0.40, 1.0),
            Self::Smoke => Color::new(0.70, 0.76, 0.84, 1.0),
            Self::Incendiary => Color::new(0.98, 0.50, 0.16, 1.0),
        }
    }

    pub const fn has_pin_cook(self) -> bool {
        matches!(self, Self::Frag | Self::Smoke)
    }

    pub fn cook_duration(self) -> f32 {
        let bal = crate::balance::combat_balance();
        match self {
            Self::Frag => bal.frag_fuse,
            Self::Smoke => bal.smoke_fuse,
            Self::Incendiary => 0.0,
        }
    }

    pub const fn stops_on_ground_impact(self) -> bool {
        matches!(self, Self::Smoke | Self::Incendiary)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum SlotItem {
    Weapon(WeaponKind),
    Throwable(GrenadeKind),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrateItem {
    Weapon(WeaponKind),
    Throwable(GrenadeKind),
    Armor(ArmorLevel),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub struct SlotEntry {
    pub item: SlotItem,
    pub count: u8,
    pub ammo: Option<u8>,
    pub attachments: WeaponAttachments,
}

impl SlotEntry {
    pub const fn weapon(kind: WeaponKind) -> Self {
        Self {
            item: SlotItem::Weapon(kind),
            count: 1,
            ammo: None,
            attachments: WeaponAttachments::new(),
        }
    }

    pub const fn weapon_with(
        kind: WeaponKind,
        ammo: Option<u8>,
        attachments: WeaponAttachments,
    ) -> Self {
        Self {
            item: SlotItem::Weapon(kind),
            count: 1,
            ammo,
            attachments,
        }
    }

    pub fn throwable(kind: GrenadeKind, count: u8) -> Self {
        Self {
            item: SlotItem::Throwable(kind),
            count: count.clamp(1, crate::balance::combat_balance().stack_limit as u8),
            ammo: None,
            attachments: WeaponAttachments::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PickupResult {
    pub picked_up: bool,
    pub switched_to_slot: bool,
    pub displaced: Option<SlotEntry>,
}

pub const COMBAT_SLOTS: usize = 4;
pub const SLOT_PRIMARY_1: usize = 0;
pub const SLOT_PRIMARY_2: usize = 1;
pub const SLOT_SIDEARM: usize = 2;
pub const SLOT_THROWABLE: usize = 3;

pub fn is_sidearm_weapon(kind: WeaponKind) -> bool {
    matches!(
        kind,
        WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear | WeaponKind::Pistol
    ) || kind
        .asset_index()
        .is_some_and(|i| crate::weapon::FIREARMS[i].group == "pistols")
}

pub fn slot_accepts(slot_idx: usize, item: SlotItem) -> bool {
    match slot_idx {
        SLOT_PRIMARY_1 | SLOT_PRIMARY_2 => {
            matches!(item, SlotItem::Weapon(kind) if !is_sidearm_weapon(kind))
        }
        SLOT_SIDEARM => matches!(item, SlotItem::Weapon(kind) if is_sidearm_weapon(kind)),
        SLOT_THROWABLE => matches!(item, SlotItem::Throwable(_)),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Loadout {
    /// The sidearm is still equipped and selectable but its model is in the world.
    pub thrown: bool,
    pub slots: [Option<SlotEntry>; COMBAT_SLOTS],
    pub active: usize,
}

impl Default for Loadout {
    fn default() -> Self {
        Self::single_weapon(WeaponKind::Pistol)
    }
}

impl Loadout {
    pub fn single_weapon(kind: WeaponKind) -> Self {
        let mut slots = [None; COMBAT_SLOTS];
        let active = if is_sidearm_weapon(kind) {
            SLOT_SIDEARM
        } else {
            SLOT_PRIMARY_1
        };
        slots[active] = Some(SlotEntry::weapon(kind));
        Self { slots, active, thrown: false }
    }

    pub const fn empty() -> Self {
        Self {
            thrown: false,
            slots: [None; COMBAT_SLOTS],
            active: 0,
        }
    }

    pub fn reserved(&self, slot: usize) -> bool {
        self.thrown && slot == SLOT_SIDEARM
    }

    pub fn active_entry(&self) -> Option<SlotEntry> {
        self.slots[self.active.min(COMBAT_SLOTS - 1)]
    }

    pub fn active_item(&self) -> Option<SlotItem> {
        self.active_entry().map(|e| e.item)
    }

    pub fn active_weapon(&self) -> Option<WeaponKind> {
        match self.active_item() {
            Some(SlotItem::Weapon(kind)) => Some(kind),
            _ => None,
        }
    }

    pub fn active_throwable(&self) -> Option<(GrenadeKind, u8)> {
        match self.active_entry() {
            Some(SlotEntry {
                item: SlotItem::Throwable(kind),
                count,
                ..
            }) => Some((kind, count)),
            _ => None,
        }
    }

    pub fn slot(&self, idx: usize) -> Option<SlotEntry> {
        self.slots.get(idx).copied().flatten()
    }

    pub fn has_throwable(&self, kind: GrenadeKind) -> bool {
        self.slots.iter().any(|slot| {
            matches!(
                slot,
                Some(SlotEntry {
                    item: SlotItem::Throwable(k),
                    count,
                    ..
                }) if *k == kind && *count > 0
            )
        })
    }

    pub fn set_active_ammo(&mut self, ammo: u8) {
        let idx = self.active.min(COMBAT_SLOTS - 1);
        if let Some(entry) = &mut self.slots[idx]
            && matches!(entry.item, SlotItem::Weapon(_))
        {
            entry.ammo = Some(ammo);
        }
    }

    pub fn active_attachments(&self) -> WeaponAttachments {
        self.active_entry()
            .filter(|e| matches!(e.item, SlotItem::Weapon(_)))
            .map_or_else(WeaponAttachments::new, |e| e.attachments)
    }

    pub fn slot_attachments_mut(&mut self, idx: usize) -> Option<&mut WeaponAttachments> {
        if self.reserved(idx) { return None; }
        let entry = self.slots.get_mut(idx)?.as_mut()?;
        matches!(entry.item, SlotItem::Weapon(_)).then_some(&mut entry.attachments)
    }

    pub fn select_slot(&mut self, idx: usize) -> bool {
        let idx = idx.min(COMBAT_SLOTS - 1);
        if idx == self.active || self.slots[idx].is_none() {
            return false;
        }
        self.active = idx;
        true
    }

    pub fn next_slot_in_dir(&self, dir: i8) -> Option<usize> {
        let step = if dir < 0 { COMBAT_SLOTS - 1 } else { 1 };
        let cur = self.active.min(COMBAT_SLOTS - 1);
        (1..COMBAT_SLOTS)
            .map(|offset| (cur + offset * step) % COMBAT_SLOTS)
            .find(|&idx| self.slots[idx].is_some())
    }

    pub fn cycle_slot(&mut self, dir: i8) -> bool {
        let Some(next) = self.next_slot_in_dir(dir) else {
            return false;
        };
        self.active = next;
        true
    }

    pub fn toggle_slot(&mut self) -> bool {
        self.cycle_slot(1)
    }

    /// Consumes 1 unit from the active throwable slot and auto-switches to the first occupied slot if it becomes empty.
    pub fn consume_active_throwable(&mut self) -> Option<GrenadeKind> {
        let idx = self.active.min(COMBAT_SLOTS - 1);
        let Some(entry) = &mut self.slots[idx] else {
            return None;
        };
        let SlotItem::Throwable(kind) = entry.item else {
            return None;
        };
        if entry.count > 1 {
            entry.count -= 1;
            return Some(kind);
        }
        self.slots[idx] = None;
        if let Some(next) = self.slots.iter().position(|s| s.is_some()) {
            self.active = next;
        }
        Some(kind)
    }

    /// Routes weapons/throwables across the 4 combat slots (`Primary1`, `Primary2`, `Sidearm`, `Throwable`).
    pub fn pickup(&mut self, incoming: SlotEntry) -> PickupResult {
        match incoming.item {
            SlotItem::Throwable(kind) => {
                if let Some(existing) = &mut self.slots[SLOT_THROWABLE]
                    && existing.item == SlotItem::Throwable(kind)
                {
                    let space = (crate::balance::combat_balance().stack_limit as u8)
                        .saturating_sub(existing.count);
                    if space == 0 {
                        return PickupResult {
                            picked_up: false,
                            switched_to_slot: false,
                            displaced: Some(incoming),
                        };
                    }
                    let take = incoming.count.min(space);
                    existing.count += take;
                    let leftover = incoming.count - take;
                    let switched = self.active != SLOT_THROWABLE;
                    return PickupResult {
                        picked_up: true,
                        switched_to_slot: switched && false,
                        displaced: (leftover > 0).then(|| SlotEntry::throwable(kind, leftover)),
                    };
                }
                let displaced = self.slots[SLOT_THROWABLE].replace(incoming);
                let switched = self.active != SLOT_THROWABLE;
                self.active = SLOT_THROWABLE;
                PickupResult {
                    picked_up: true,
                    switched_to_slot: switched,
                    displaced,
                }
            }
            SlotItem::Weapon(w) if is_sidearm_weapon(w) => {
                if self.thrown {
                    return PickupResult { picked_up: false, switched_to_slot: false, displaced: Some(incoming) };
                }
                let displaced = self.slots[SLOT_SIDEARM].replace(incoming);
                let switched = self.active != SLOT_SIDEARM;
                self.active = SLOT_SIDEARM;
                PickupResult {
                    picked_up: true,
                    switched_to_slot: switched,
                    displaced,
                }
            }
            SlotItem::Weapon(_) => {
                let target = if self.slots[SLOT_PRIMARY_1].is_none() {
                    SLOT_PRIMARY_1
                } else if self.slots[SLOT_PRIMARY_2].is_none() {
                    SLOT_PRIMARY_2
                } else if self.active <= SLOT_PRIMARY_2 {
                    self.active
                } else {
                    SLOT_PRIMARY_1
                };
                let displaced = self.slots[target].replace(incoming);
                let switched = self.active != target;
                self.active = target;
                PickupResult {
                    picked_up: true,
                    switched_to_slot: switched,
                    displaced,
                }
            }
        }
    }

    pub fn drop_active(&mut self) -> Option<SlotEntry> {
        if self.reserved(self.active) { return None; }
        let idx = self.active.min(COMBAT_SLOTS - 1);
        let dropped = self.slots[idx].take();
        if dropped.is_some()
            && let Some(next) = self.slots.iter().position(|s| s.is_some())
        {
            self.active = next;
        }
        dropped
    }

    /// Bot-specific pickup: fills empty primary/sidearm/throwable slots without forcibly
    /// switching away from an already-equipped firearm, or replaces `replace_slot` when full.
    pub fn pickup_for_bot(
        &mut self,
        incoming: SlotEntry,
        replace_slot: Option<usize>,
    ) -> PickupResult {
        let holding_firearm = self
            .active_weapon()
            .is_some_and(|w| !matches!(w, WeaponKind::Dagger | WeaponKind::Spear | WeaponKind::Saber));
        match incoming.item {
            SlotItem::Throwable(kind) => {
                if let Some(existing) = &mut self.slots[SLOT_THROWABLE]
                    && existing.item == SlotItem::Throwable(kind)
                {
                    let space = (crate::balance::combat_balance().stack_limit as u8)
                        .saturating_sub(existing.count);
                    if space == 0 {
                        return PickupResult {
                            picked_up: false,
                            switched_to_slot: false,
                            displaced: Some(incoming),
                        };
                    }
                    let take = incoming.count.min(space);
                    existing.count += take;
                    let leftover = incoming.count - take;
                    return PickupResult {
                        picked_up: true,
                        switched_to_slot: false,
                        displaced: (leftover > 0).then(|| SlotEntry::throwable(kind, leftover)),
                    };
                }
                let displaced = self.slots[SLOT_THROWABLE].replace(incoming);
                PickupResult {
                    picked_up: true,
                    switched_to_slot: false,
                    displaced,
                }
            }
            SlotItem::Weapon(w) if is_sidearm_weapon(w) => {
                let target = if matches!(replace_slot, Some(s) if s <= SLOT_SIDEARM)
                    && self.slots[SLOT_SIDEARM].is_some()
                {
                    replace_slot.unwrap()
                } else {
                    SLOT_SIDEARM
                };
                let displaced = self.slots[target].replace(incoming);
                let mut switched = false;
                if !holding_firearm && target != self.active {
                    self.active = target;
                    switched = true;
                }
                PickupResult {
                    picked_up: true,
                    switched_to_slot: switched,
                    displaced,
                }
            }
            SlotItem::Weapon(_) => {
                let melee_slot = [SLOT_PRIMARY_1, SLOT_PRIMARY_2].into_iter().find(|&idx| {
                    matches!(
                        self.slots[idx],
                        Some(SlotEntry {
                            item: SlotItem::Weapon(WeaponKind::Dagger | WeaponKind::Spear | WeaponKind::Saber),
                            ..
                        })
                    )
                });
                let target = if let Some(s) = melee_slot {
                    s
                } else if self.slots[SLOT_PRIMARY_1].is_none() {
                    SLOT_PRIMARY_1
                } else if self.slots[SLOT_PRIMARY_2].is_none() {
                    SLOT_PRIMARY_2
                } else if let Some(s) = replace_slot.filter(|&s| s <= SLOT_PRIMARY_2) {
                    s
                } else if self.active == SLOT_PRIMARY_1 {
                    SLOT_PRIMARY_2
                } else {
                    SLOT_PRIMARY_1
                };
                let displaced = self.slots[target].replace(incoming);
                let mut switched = false;
                if !holding_firearm {
                    switched = self.active != target;
                    self.active = target;
                }
                PickupResult {
                    picked_up: true,
                    switched_to_slot: switched,
                    displaced,
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct GrenadeHandState {
    pub aiming: bool,
    pub pulling_pin: bool,
    pub pin_progress: f32,
    pub pin_pulled: bool,
    pub fuse_remaining: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HandStepEvent {
    pub pin_pull_started: bool,
    pub hand_detonated: bool,
    pub threw: bool,
}

#[cfg(test)]
impl GrenadeHandState {
    pub fn is_cooking(&self) -> bool {
        self.pin_pulled
    }
}

impl GrenadeHandState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn cook_fraction(&self, kind: GrenadeKind) -> f32 {
        let total = kind.cook_duration();
        if !self.pin_pulled || total <= 0.0 {
            return 0.0;
        }
        (1.0 - self.fuse_remaining / total).clamp(0.0, 1.0)
    }

    pub fn update(
        &mut self,
        kind: Option<GrenadeKind>,
        attack_held: bool,
        attack_released: bool,
        aim_pressed: bool,
        dt: f32,
    ) -> HandStepEvent {
        let Some(kind) = kind else {
            self.reset();
            return HandStepEvent::default();
        };

        let mut ev = HandStepEvent::default();
        let was_aiming = self.aiming;
        self.aiming = attack_held;

        if aim_pressed && kind.has_pin_cook() && !self.pulling_pin && !self.pin_pulled {
            self.pulling_pin = true;
            self.pin_progress = 0.0;
            ev.pin_pull_started = true;
        }

        if self.pulling_pin {
            self.pin_progress += dt;
            if self.pin_progress >= crate::balance::combat_balance().pin_pull_time {
                self.pulling_pin = false;
                self.pin_progress = crate::balance::combat_balance().pin_pull_time;
                self.pin_pulled = true;
                self.fuse_remaining = kind.cook_duration();
            }
        }

        if self.pin_pulled {
            self.fuse_remaining = (self.fuse_remaining - dt).max(0.0);
            if self.fuse_remaining <= 0.0 {
                ev.hand_detonated = true;
                self.reset();
                return ev;
            }
        }

        if attack_released && was_aiming {
            ev.threw = true;
        }
        ev
    }

    pub fn take_throw_fuse(&mut self, kind: GrenadeKind) -> f32 {
        let fuse = if self.pin_pulled {
            self.fuse_remaining.max(0.05)
        } else {
            kind.cook_duration()
        };
        self.reset();
        fuse
    }

    pub fn cancel_or_live_fuse(&mut self) -> Option<f32> {
        let live = self.pin_pulled.then(|| self.fuse_remaining.max(0.05));
        self.reset();
        live
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct BurnState {
    pub remaining: f32,
    pub accum_units: f32,
    pub tick_timer: f32,
    pub owner: Option<usize>,
}

impl BurnState {
    pub fn is_burning(&self) -> bool {
        self.remaining > 0.0
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Advances fire / lingering burn and emits discrete damage pulses every `FIRE_TICK_INTERVAL`.
    pub fn step_fire_damage(
        &mut self,
        dt: f32,
        in_fire: bool,
        fire_owner: Option<usize>,
    ) -> (u32, Option<usize>) {
        let bal = crate::balance::combat_balance();
        if in_fire {
            if self.remaining <= 0.0 {
                self.tick_timer = 0.05;
            }
            self.remaining = self.remaining.max(bal.burn_duration);
            if fire_owner.is_some() {
                self.owner = fire_owner;
            }
        }
        if self.remaining <= 0.0 || dt <= 0.0 {
            return (0, None);
        }
        let rate = if in_fire { bal.fire_dps } else { bal.burn_dps };
        let step = dt.min(self.remaining);
        self.remaining = (self.remaining - dt).max(0.0);
        self.accum_units += rate * step * f32::from(HEALTH_UNITS_PER_POINT);
        self.tick_timer -= dt;

        if self.tick_timer <= 0.0 || self.remaining <= 0.0 {
            self.tick_timer =
                (self.tick_timer + crate::balance::combat_balance().fire_tick_interval).max(0.05);
            let units = self.accum_units.floor() as u32;
            self.accum_units -= units as f32;
            let owner = self.owner;
            if self.remaining <= 0.0 {
                self.clear();
            }
            return (units, owner);
        }
        (0, None)
    }
}

#[derive(Clone, Debug)]
pub struct ActiveGrenade {
    pub(crate) flight_id: u32,
    pub owner: Option<usize>,
    pub kind: GrenadeKind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub height: f32,
    pub vz: f32,
    pub gravity: f32,
    pub fuse: f32,
    pub bounces: u8,
    pub spin: f32,
    pub stopped: bool,
}

#[derive(Clone, Debug)]
pub struct SmokeCloud {
    pub pos: Vec2,
    pub radius: f32,
    pub remaining: f32,
    pub max_duration: f32,
}

impl SmokeCloud {
    pub fn current_radius(&self) -> f32 {
        let age = (self.max_duration - self.remaining).max(0.0);
        let bloom = (age / 0.45).clamp(0.28, 1.0);
        let fade = (self.remaining / 1.1).clamp(0.0, 1.0);
        self.radius * bloom * if self.remaining < 1.1 { fade } else { 1.0 }
    }

    pub fn opacity(&self) -> f32 {
        let age = (self.max_duration - self.remaining).max(0.0);
        let bloom = (age / 0.35).clamp(0.35, 1.0);
        let fade = (self.remaining / 1.2).clamp(0.0, 1.0);
        bloom * if self.remaining < 1.2 { fade } else { 1.0 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FirePatch {
    pub pos: Vec2,
    pub radius: f32,
    pub delay: f32,
    pub remaining: f32,
    pub active: bool,
    pub seed: u8,
}

#[derive(Clone, Debug)]
pub struct FireZone {
    pub owner: Option<usize>,
    pub origin: Vec2,
    pub elapsed: f32,
    pub remaining: f32,
    pub patches: Vec<FirePatch>,
    pub next_spread: f32,
}

impl FireZone {
    pub fn contains(&self, pos: Vec2, body_radius: f32) -> bool {
        self.patches.iter().any(|p| {
            p.active && pos.distance_squared(p.pos) <= (p.radius + body_radius).powi(2)
        })
    }

    pub fn active_patch_positions(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.patches.iter().filter(|p| p.active).map(|p| p.pos)
    }
}

#[derive(Clone, Debug)]
pub struct ExplosionBurst {
    pub pos: Vec2,
    pub radius: f32,
    pub remaining: f32,
    pub max_duration: f32,
}

#[derive(Clone, Debug)]
pub struct GrenadeDetonation {
    pub owner: Option<usize>,
    pub kind: GrenadeKind,
    pub pos: Vec2,
}

#[derive(Default, Clone, Debug)]
pub struct GrenadeStepEvents {
    pub bounces: Vec<(Vec2, GrenadeKind)>,
    pub detonations: Vec<GrenadeDetonation>,
}

#[derive(Clone, Debug)]
pub struct ArcPreview {
    pub points: Vec<Vec2>,
    pub landing: Vec2,
    #[cfg(test)]
    pub clears_high_wall: bool,
}

#[derive(Default, Clone, Debug)]
pub struct GrenadeWorld {
    next_flight: u32,
    pub active: Vec<ActiveGrenade>,
    pub smokes: Vec<SmokeCloud>,
    pub fires: Vec<FireZone>,
    pub explosions: Vec<ExplosionBurst>,
}

impl GrenadeWorld {
    #[cfg(test)]
    pub fn spawn_throw(
        &mut self,
        owner: Option<usize>,
        kind: GrenadeKind,
        from: Vec2,
        target: Vec2,
        thrower_vel: Vec2,
    ) -> Vec2 {
        self.spawn_throw_with_fuse(owner, kind, from, target, thrower_vel, None)
    }

    pub fn spawn_throw_with_fuse(
        &mut self,
        owner: Option<usize>,
        kind: GrenadeKind,
        from: Vec2,
        target: Vec2,
        thrower_vel: Vec2,
        fuse_override: Option<f32>,
    ) -> Vec2 {
        let (vel, vz, gravity, clamped_target) =
            launch_kinematics(from, target, thrower_vel * 0.25);
        let fuse = fuse_override.unwrap_or_else(|| kind.cook_duration()).max(0.05);
        self.next_flight = self.next_flight.wrapping_add(1);
        self.active.push(ActiveGrenade {
            flight_id: self.next_flight,
            owner,
            kind,
            pos: from,
            vel,
            height: GRENADE_THROW_START_HEIGHT,
            vz,
            gravity,
            fuse,
            bounces: 0,
            spin: 0.0,
            stopped: false,
        });
        clamped_target
    }

    pub fn detonate_immediate(
        &mut self,
        kind: GrenadeKind,
        pos: Vec2,
        owner: Option<usize>,
        map: Map,
    ) -> GrenadeDetonation {
        let detonation = GrenadeDetonation { owner, kind, pos };
        self.apply_detonation(&detonation, map);
        detonation
    }

    pub fn step(&mut self, map: Map, dt: f32) -> GrenadeStepEvents {
        let mut events = GrenadeStepEvents::default();

        for g in &mut self.active {
            step_grenade_physics(g, map, dt, Some(&mut events.bounces));
            if !g.kind.stops_on_ground_impact() || g.kind == GrenadeKind::Smoke {
                g.fuse -= dt;
            }
        }

        let mut remaining = Vec::with_capacity(self.active.len());
        let mut new_detonations = Vec::new();
        for g in self.active.drain(..) {
            let detonate = match g.kind {
                GrenadeKind::Frag => g.fuse <= 0.0,
                GrenadeKind::Smoke => g.height <= 0.0 || g.fuse <= 0.0,
                GrenadeKind::Incendiary => g.height <= 0.0,
            };
            if detonate {
                new_detonations.push(GrenadeDetonation {
                    owner: g.owner,
                    kind: g.kind,
                    pos: g.pos,
                });
            } else {
                remaining.push(g);
            }
        }
        self.active = remaining;

        for det in new_detonations {
            self.apply_detonation(&det, map);
            events.detonations.push(det);
        }

        for smoke in &mut self.smokes {
            smoke.remaining -= dt;
        }
        self.smokes.retain(|s| s.remaining > 0.0);

        for fire in &mut self.fires {
            fire.advance(&map, dt);
        }
        self.fires.retain(|f| f.remaining > 0.0);

        for burst in &mut self.explosions {
            burst.remaining -= dt;
        }
        self.explosions.retain(|b| b.remaining > 0.0);

        events
    }

    fn apply_detonation(&mut self, det: &GrenadeDetonation, map: Map) {
        let bal = crate::balance::combat_balance();
        match det.kind {
            GrenadeKind::Frag => {
                self.explosions.push(ExplosionBurst {
                    pos: det.pos,
                    radius: bal.frag_radius,
                    remaining: 0.42,
                    max_duration: 0.42,
                });
            }
            GrenadeKind::Smoke => {
                self.smokes.push(SmokeCloud {
                    pos: det.pos,
                    radius: bal.smoke_radius,
                    remaining: bal.smoke_duration,
                    max_duration: bal.smoke_duration,
                });
                self.explosions.push(ExplosionBurst {
                    pos: det.pos,
                    radius: 20.0,
                    remaining: 0.25,
                    max_duration: 0.25,
                });
            }
            GrenadeKind::Incendiary => {
                let patches = build_terrain_fire_patches(det.pos, map);
                self.fires.push(FireZone {
                    owner: det.owner,
                    origin: det.pos,
                    elapsed: 0.0,
                    remaining: bal.fire_duration,
                    next_spread: bal.fire_step_delay.max(0.01),
                    patches,
                });
                self.explosions.push(ExplosionBurst {
                    pos: det.pos,
                    radius: 22.0,
                    remaining: 0.30,
                    max_duration: 0.30,
                });
            }
        }
    }

    pub fn smoke_occluders(&self) -> Vec<SmokeOccluder> {
        self.smokes
            .iter()
            .filter_map(|s| {
                let r = s.current_radius();
                (r > 4.0).then_some(SmokeOccluder {
                    center: s.pos,
                    radius: r,
                })
            })
            .collect()
    }

    pub fn point_in_smoke(&self, pos: Vec2) -> bool {
        self.smokes.iter().any(|s| {
            let r = s.current_radius();
            r > 4.0 && pos.distance_squared(s.pos) <= r * r
        })
    }

    pub fn point_in_fire(&self, pos: Vec2, body_radius: f32) -> Option<Option<usize>> {
        self.fires
            .iter()
            .find(|f| f.contains(pos, body_radius))
            .map(|f| f.owner)
    }
}

pub fn launch_kinematics(from: Vec2, target: Vec2, bonus_vel: Vec2) -> (Vec2, f32, f32, Vec2) {
    let mut delta = target - from;
    let raw_dist = delta.length();
    if raw_dist < 0.001 {
        delta = Vec2::X * crate::balance::combat_balance().min_throw_range;
    } else if raw_dist > crate::balance::combat_balance().max_throw_range {
        delta *= crate::balance::combat_balance().max_throw_range / raw_dist;
    } else if raw_dist < crate::balance::combat_balance().min_throw_range {
        delta *= crate::balance::combat_balance().min_throw_range / raw_dist;
    }
    let clamped_target = from + delta;
    let dist = delta.length();
    let flight_time = (0.36 + dist / 290.0).clamp(0.40, 0.98);
    // Peak height cleanly clears HIGH_WALL_THROW_CLEAR (16.0) at any throw range.
    let apex_height = (28.0 + dist * 0.16).clamp(28.0, 62.0);
    let rise = (apex_height - GRENADE_THROW_START_HEIGHT).max(4.0);
    let s = rise.sqrt() + apex_height.sqrt();
    let gravity = 2.0 * s * s / (flight_time * flight_time);
    let vz = (2.0 * gravity * rise).sqrt();
    let vel = delta / flight_time + bonus_vel;
    (vel, vz, gravity, clamped_target)
}

fn step_grenade_physics(
    g: &mut ActiveGrenade,
    map: Map,
    dt: f32,
    mut bounces: Option<&mut Vec<(Vec2, GrenadeKind)>>,
) {
    if g.stopped {
        return;
    }

    let substeps = ((g.vel.length() * dt) / 4.0).ceil().clamp(1.0, 8.0) as usize;
    let sub_dt = dt / substeps as f32;
    let mut emitted_bounce = false;

    for _ in 0..substeps {
        g.vz -= g.gravity * sub_dt;
        let next_h = g.height + g.vz * sub_dt;
        if next_h <= 0.0 {
            g.height = 0.0;
            if g.kind.stops_on_ground_impact() {
                g.vel = Vec2::ZERO;
                g.vz = 0.0;
                g.stopped = true;
                return;
            }
            if g.vz.abs() > 42.0 {
                g.vz = -g.vz * 0.36;
                g.vel *= 0.62;
                g.bounces = g.bounces.saturating_add(1);
                if !emitted_bounce && let Some(log) = bounces.as_deref_mut() {
                    log.push((g.pos, g.kind));
                    emitted_bounce = true;
                }
            } else {
                g.vz = 0.0;
                g.vel *= (1.0 - sub_dt * 6.0).max(0.0);
                if g.vel.length_squared() < 36.0 {
                    g.vel = Vec2::ZERO;
                    g.stopped = true;
                    return;
                }
            }
        } else {
            g.height = next_h;
        }

        if g.vel.length_squared() > 0.01 {
            let mut hit_wall = false;
            let mut audible_wall_impact = false;
            let try_x = vec2(g.pos.x + g.vel.x * sub_dt, g.pos.y);
            if map
                .blocked_throwable(try_x, GRENADE_RADIUS, g.height)
                .is_none()
            {
                g.pos.x = try_x.x;
            } else {
                if g.vel.x.abs() >= 22.0 {
                    audible_wall_impact = true;
                }
                g.vel.x = -g.vel.x * 0.45;
                hit_wall = true;
            }
            let try_y = vec2(g.pos.x, g.pos.y + g.vel.y * sub_dt);
            if map
                .blocked_throwable(try_y, GRENADE_RADIUS, g.height)
                .is_none()
            {
                g.pos.y = try_y.y;
            } else {
                if g.vel.y.abs() >= 22.0 {
                    audible_wall_impact = true;
                }
                g.vel.y = -g.vel.y * 0.45;
                hit_wall = true;
            }
            if hit_wall {
                g.bounces = g.bounces.saturating_add(1);
                if audible_wall_impact && !emitted_bounce && let Some(log) = bounces.as_deref_mut() {
                    log.push((g.pos, g.kind));
                    emitted_bounce = true;
                }
                if g.vel.length_squared() < 16.0 {
                    g.vel = Vec2::ZERO;
                }
            }
            g.spin += g.vel.length() * sub_dt * 0.08;
        }
    }
}

pub fn predict_arc(kind: GrenadeKind, from: Vec2, target: Vec2, map: Map) -> ArcPreview {
    let (vel, vz, gravity, _) = launch_kinematics(from, target, Vec2::ZERO);
    let mut sim = ActiveGrenade {
        flight_id: 0,
        owner: None,
        kind,
        pos: from,
        vel,
        height: GRENADE_THROW_START_HEIGHT,
        vz,
        gravity,
        fuse: kind.cook_duration().max(1.2),
        bounces: 0,
        spin: 0.0,
        stopped: false,
    };
    let mut points = Vec::with_capacity(28);
    #[cfg(test)]
    let mut clears_high_wall = false;
    let dt = 1.0 / 30.0;
    for step_idx in 0..42 {
        let visual = sim.pos - vec2(0.0, sim.height * 0.85);
        points.push(visual);
        #[cfg(test)]
        if sim.height >= HIGH_WALL_THROW_CLEAR {
            clears_high_wall = true;
        }
        step_grenade_physics(&mut sim, map, dt, None);
        if sim.stopped || (kind.stops_on_ground_impact() && sim.height <= 0.0) {
            points.push(sim.pos);
            break;
        }
        if step_idx > 4 && sim.bounces >= 1 && sim.height <= 0.0 && sim.vel.length_squared() < 16.0
        {
            break;
        }
    }
    ArcPreview {
        points,
        landing: sim.pos,
        #[cfg(test)]
        clears_high_wall,
    }
}

fn cell_center(cell: IVec2) -> Vec2 {
    vec2(
        (cell.x as f32 + 0.5) * FIRE_CELL,
        (cell.y as f32 + 0.5) * FIRE_CELL,
    )
}

fn world_to_fire_cell(pos: Vec2) -> IVec2 {
    ivec2(
        (pos.x / FIRE_CELL).floor() as i32,
        (pos.y / FIRE_CELL).floor() as i32,
    )
}

fn fire_cell_open(pos: Vec2, map: &Map) -> bool {
    if let Map::Skirmish(setup) = map {
        let b = &setup.board;
        return b.in_bounds(crate::editor::board::cell(pos)) && (!b.deep(pos) || b.on_cruise(pos)) && !b.blocked(pos, 1.);
    }
    !map.blocked(pos, 1., 2.)
}

fn wood(pos:Vec2,map:&Map)->bool {
    let Map::Skirmish(setup)=map else{return false};
    let t=crate::editor::board::cell(pos);
    b"iABdbcl=".iter().any(|&m|setup.board.material_is(t,m))
}

fn ignite(cell: IVec2, delay: f32) -> FirePatch {
    let hash = ((cell.x.wrapping_mul(73856093)) ^ (cell.y.wrapping_mul(19349663))) as u8;
    FirePatch {
        pos: cell_center(cell),
        // Render and transmit the same footprint as the original damage test.
        radius: FIRE_CELL * 0.56,
        seed: hash,
        delay,
        active: true,
        remaining: crate::balance::combat_balance().fire_duration,
    }
}

pub fn build_terrain_fire_patches(origin: Vec2, map: Map) -> Vec<FirePatch> {
    let cell = world_to_fire_cell(origin);
    if !fire_cell_open(cell_center(cell), &map) {
        return Vec::new();
    }
    vec![ignite(cell, 0.)]
}

impl FireZone {
    fn advance(&mut self, map: &Map, dt: f32) {
        let bal = crate::balance::combat_balance();
        self.elapsed += dt;
        let step = bal.fire_step_delay.max(0.01);
        while self.next_spread <= self.elapsed && !self.patches.is_empty() {
            let t = self.next_spread;
            self.next_spread += step;
            let mut seen: std::collections::HashSet<_> = self
                .patches
                .iter()
                .map(|p| world_to_fire_cell(p.pos))
                .collect();
            let count = self.patches.len();
            for i in 0..count {
                let p = self.patches[i];
                if t - p.delay >= bal.fire_duration || !fire_cell_open(p.pos, map) {
                    continue;
                }
                let c = world_to_fire_cell(p.pos);
                for (x, y) in [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (1, -1),
                    (-1, 1),
                    (-1, -1),
                ] {
                    let n = c + ivec2(x, y);
                    if seen.contains(&n) {
                        continue;
                    }
                    let q = cell_center(n);
                    let d = q.distance(self.origin);
                    if d > 2. * bal.fire_spread_radius || !fire_cell_open(q, map) {
                        continue;
                    }
                    if d > bal.fire_spread_radius
                        && (!wood(p.pos, map) || !wood(q, map) || t - p.delay < 2. * step)
                    {
                        continue;
                    }
                    if x != 0
                        && y != 0
                        && (!fire_cell_open(vec2(p.pos.x, q.y), map)
                            || !fire_cell_open(vec2(q.x, p.pos.y), map))
                    {
                        continue;
                    }
                    seen.insert(n);
                    self.patches.push(ignite(n, t));
                }
            }
        }
        self.remaining = 0.;
        for p in &mut self.patches {
            p.remaining = (bal.fire_duration + p.delay - self.elapsed).max(0.);
            p.active = p.remaining > 0.;
            self.remaining = self.remaining.max(p.remaining);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Setup;
    use crate::editor::board::{Board, CellKind, center};
    use crate::editor::combat::{MatchConfig, Slot};

    fn test_setup(board: Board) -> Setup {
        let slots = std::array::from_fn(|_| Slot::empty(ivec2(2, 2)));
        let config = MatchConfig::default();
        Setup {
            seed: 1,
            board,
            slots,
            fog_of_war: true,
            config,
            rules: crate::editor::combat::MatchRules::legacy(&slots, config),
        }
    }

    #[test]
    fn archipelago_bridge_fire() {
        let board = crate::editor::ruins::Ruin::Archipelago.board();
        let map = Map::Skirmish(test_setup(board));
        let origin = center(ivec2(264, 183)) - Vec2::splat(8.);
        assert!(board.is_wood_floor(origin));
        let mut world = GrenadeWorld::default();
        world.detonate_immediate(GrenadeKind::Incendiary, origin, None, map);
        world.step(map, 3.);
        let r = crate::balance::combat_balance().fire_spread_radius;
        let far = world.fires[0]
            .patches
            .iter()
            .map(|p| p.pos.distance(origin))
            .fold(0., f32::max);
        assert!(far >= 128. && far <= 2. * r);
    }

    #[test]
    fn parity_wood_grows_reopens_and_expires_in_waves() {
        let mut board = Board::blank_with_side(384);
        let origin = center(ivec2(275, 23)) - Vec2::splat(8.);
        let mut world = GrenadeWorld::default();
        let gate = ivec2(277, 23);
        for y in 17..=29 {
            board.set_cell(ivec2(277, y), CellKind::StoneHigh);
        }
        let map = Map::Skirmish(test_setup(board));
        world.detonate_immediate(GrenadeKind::Incendiary, origin, None, map);
        world.step(map, 1.);
        assert!(world.fires[0].patches.iter().all(|p| p.pos.x < 277. * 32.));
        board.set_cell(gate, CellKind::Floor);
        let map = Map::Skirmish(test_setup(board));
        world.step(map, 2.);
        let fire = &world.fires[0];
        let far = fire.patches.iter().max_by_key(|p| p.pos.x as i32).unwrap();
        assert!(far.pos.x - origin.x >= 128.);
        assert!(fire.patches.iter().all(|p| p.pos.distance(origin) <= 132.));
        let life = crate::balance::combat_balance().fire_duration;
        world.step(map, life - 3. + 0.01);
        let fire = &world.fires[0];
        assert!(!fire.patches[0].active);
        assert!(
            fire.patches
                .iter()
                .any(|p| p.active && p.pos.x - origin.x >= 128.)
        );
        world.step(map, life);
        assert!(world.fires.is_empty());
    }

    #[test]
    fn parity_fire_flat_deep_and_door() {
        let mut board = Board::blank_with_side(384);
        let door = ivec2(275, 22);
        board.set_cell(door, CellKind::StoneHigh);
        let map = Map::Skirmish(test_setup(board));
        assert!(!fire_cell_open(center(door), &map));
        assert!(!fire_cell_open(center(ivec2(206, 3)), &map));
        assert!(build_terrain_fire_patches(center(ivec2(206, 3)), map).is_empty());
        let map = Map::Skirmish(test_setup(Board::blank()));
        let mut world = GrenadeWorld::default();
        let origin = center(ivec2(8, 8)) - Vec2::splat(8.);
        world.detonate_immediate(GrenadeKind::Incendiary, origin, None, map);
        world.step(map, 1.);
        let patches = &world.fires[0].patches;
        assert!(patches.len() > 26);
        assert!(patches.iter().all(|p| p.pos.distance(origin) <= 66.));
        assert!(patches.iter().any(|p| p.pos.distance(origin) >= 64.));
    }

    #[test]
    fn loadout_four_slot_stacking_switching_and_empty_consume() {
        let mut l = Loadout::single_weapon(WeaponKind::Rifle);
        assert_eq!(l.active, SLOT_PRIMARY_1);
        // Pickup Shotgun into Primary2, Pistol into Sidearm, Smoke into Throwable.
        let p2 = l.pickup(SlotEntry::weapon(WeaponKind::Shotgun));
        assert!(p2.picked_up && p2.switched_to_slot);
        assert_eq!(l.active, SLOT_PRIMARY_2);
        let side = l.pickup(SlotEntry::weapon(WeaponKind::Dagger));
        assert!(side.picked_up && side.switched_to_slot);
        assert_eq!(l.active, SLOT_SIDEARM);

        let r1 = l.pickup(SlotEntry::throwable(GrenadeKind::Smoke, 2));
        assert!(r1.picked_up && r1.switched_to_slot);
        assert_eq!(l.active, SLOT_THROWABLE);
        assert_eq!(l.active_throwable(), Some((GrenadeKind::Smoke, 2)));

        // Topping up Smoke stacks up to 3 and returns overflow.
        let r2 = l.pickup(SlotEntry::throwable(GrenadeKind::Smoke, 2));
        assert!(r2.picked_up);
        assert_eq!(l.slot(SLOT_THROWABLE).unwrap().count, 3);
        assert_eq!(r2.displaced.unwrap().count, 1);

        // Consuming all 3 auto-switches back to Rifle in Primary1.
        assert_eq!(l.consume_active_throwable(), Some(GrenadeKind::Smoke));
        assert_eq!(l.consume_active_throwable(), Some(GrenadeKind::Smoke));
        assert_eq!(l.active, SLOT_THROWABLE);
        assert_eq!(l.consume_active_throwable(), Some(GrenadeKind::Smoke));
        assert_eq!(l.slot(SLOT_THROWABLE), None);
        assert_eq!(l.active, SLOT_PRIMARY_1);
        assert_eq!(l.active_weapon(), Some(WeaponKind::Rifle));

        // Cycling moves cleanly across all occupied slots (0 -> 1 -> 2 -> 0).
        assert!(l.cycle_slot(1));
        assert_eq!(l.active, SLOT_PRIMARY_2);
        assert!(l.cycle_slot(1));
        assert_eq!(l.active, SLOT_SIDEARM);
        assert!(l.cycle_slot(1));
        assert_eq!(l.active, SLOT_PRIMARY_1);
    }

    #[test]
    fn pin_pull_cooks_and_detonates_in_hand_on_timeout() {
        let mut hand = GrenadeHandState::default();
        let ev1 = hand.update(Some(GrenadeKind::Frag), false, false, true, 0.016);
        assert!(ev1.pin_pull_started);
        assert!(!hand.is_cooking());

        let mut elapsed = 0.0;
        let mut detonated = false;
        while elapsed < 3.5 {
            let ev = hand.update(Some(GrenadeKind::Frag), false, false, false, 0.05);
            elapsed += 0.05;
            if ev.hand_detonated {
                detonated = true;
                break;
            }
        }
        assert!(detonated);
        assert!(
            (elapsed - (crate::balance::combat_balance().pin_pull_time + FRAG_FUSE)).abs() < 0.12
        );
    }

    #[test]
    fn throwables_clear_interior_high_walls_but_stay_inside_boundary() {
        let mut board = Board::blank();
        board.set_cell(ivec2(10, 9), CellKind::StoneHigh);
        board.set_cell(ivec2(10, 10), CellKind::StoneHigh);
        let setup = test_setup(board);
        let map = Map::Skirmish(setup);
        let start = center(ivec2(8, 10));
        let target = center(ivec2(12, 10));

        let preview = predict_arc(GrenadeKind::Frag, start, target, map);
        assert!(preview.clears_high_wall);
        assert!(preview.landing.x > center(ivec2(10, 10)).x + 12.0);
    }

    #[test]
    fn smoke_detonates_immediately_on_touching_ground() {
        let mut world = GrenadeWorld::default();
        world.spawn_throw(
            Some(0),
            GrenadeKind::Smoke,
            vec2(120.0, 120.0),
            vec2(240.0, 120.0),
            Vec2::ZERO,
        );
        let mut popped_time = None;
        for step in 1..=90 {
            let ev = world.step(Map::Training, 1.0 / 60.0);
            if !ev.detonations.is_empty() {
                popped_time = Some(step as f32 / 60.0);
                break;
            }
        }
        let t = popped_time.expect("smoke must bloom on ground landing");
        assert!(t < 1.0 && !world.smokes.is_empty());
    }

    #[test]
    fn incendiary_fire_spreads_gradually_and_never_crosses_walls() {
        let mut board = Board::blank();
        for y in 7..=13 {
            board.set_cell(ivec2(10, y), CellKind::StoneHigh);
        }
        let setup = test_setup(board);
        let map = Map::Skirmish(setup);
        let mut world = GrenadeWorld::default();
        world.detonate_immediate(
            GrenadeKind::Incendiary,
            center(ivec2(9, 10)),
            Some(0),
            map,
        );

        let initially_active = world.fires[0].patches.iter().filter(|p| p.active).count();
        assert_eq!(initially_active, 1);

        for _ in 0..25 {
            world.step(map, 1.0 / 30.0);
        }
        let after_active = world.fires[0].patches.iter().filter(|p| p.active).count();
        assert!(after_active > initially_active);

        let wall_right_edge = 11.0 * 32.0;
        assert!(
            world.fires[0]
                .patches
                .iter()
                .all(|p| p.pos.x < wall_right_edge - 2.0),
            "fire spread must not tunnel across a solid wall"
        );
    }

    #[test]
    fn burn_state_continues_damaging_after_leaving_fire() {
        let mut burn = BurnState::default();
        // Enter fire for 1 frame, then step at 60Hz after leaving fire.
        let mut total_units = 0u32;
        let mut pulses = 0usize;
        let dt = 1.0 / 60.0;
        let (u0, o0) = burn.step_fire_damage(dt, true, Some(2));
        if u0 > 0 {
            assert_eq!(o0, Some(2));
            total_units += u0;
            pulses += 1;
        }
        assert!(burn.is_burning());
        for _ in 0..185 {
            let (u, owner) = burn.step_fire_damage(dt, false, None);
            if u > 0 {
                assert_eq!(owner, Some(2));
                total_units += u;
                pulses += 1;
            }
        }
        assert!(!burn.is_burning());
        let expected = (BURN_DURATION * BURN_DPS * 100.0).round() as u32;
        assert!(
            total_units + 8 >= expected && total_units <= expected + 8,
            "expected ~{expected} burn units over 3s, got {total_units}"
        );
        assert!(
            (6..=12).contains(&pulses),
            "expected discrete damage pulses (6..=12), got {pulses}"
        );
    }
}
