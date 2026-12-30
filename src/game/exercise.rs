use super::*;
use crate::editor::combat::facility;
impl Game {
    pub fn exercise_settings(&mut self, targets: TargetSettings) {
        if let Some(d) = self.drill_mut() {
            d.targets = targets;
            d.reset();
            if d.room == 1 {
                self.change_room();
            }
        }
    }
    pub fn return_to_editor(&self, from_editor: bool) -> bool {
        if self
            .battle
            .as_ref()
            .is_some_and(|b| b.rules.battle().elimination)
        {
            return false;
        }
        if self.drill().is_some() {
            from_editor
        } else {
            self.battle.is_some()
        }
    }
    pub fn restart_map(&self) -> Map {
        if self
            .battle
            .as_ref()
            .is_some_and(|b| b.rules.battle().elimination)
        {
            use crate::editor::{delta::Survey, ruins::Ruin};
            let ruin=match self.battle.as_ref().and_then(|b| b.board.survey()) {
                Some(Survey::Archipelago)=>Ruin::Archipelago,
                Some(Survey::Frost)=>Ruin::Frost,
                _=>Ruin::Delta,
            };
            return crate::editor::combat::survival::solo_on(ruin);
        }
        if self.drill().is_some() {
            Map::Training
        } else {
            self.map
        }
    }

    pub fn drill(&self) -> Option<&facility::Facility> {
        self.battle.as_ref()?.facility.as_deref()
    }
    pub fn drill_mut(&mut self) -> Option<&mut facility::Facility> {
        self.battle.as_mut()?.facility.as_deref_mut()
    }
    pub fn teleport(&mut self, i: usize) {
        if i >= 5 || self.drill().is_none() {
            return;
        }
        self.player.pos = facility::dock(i);
        self.player.last_clear_pos = self.player.pos;
        self.player.vertical_speed = 0.;
        self.player.height = 0.;
        self.change_room();
    }
    pub(super) fn change_room(&mut self) {
        let p = self.player.pos;
        let b = self.battle.as_mut().unwrap();
        let d = b.facility.as_mut().unwrap();
        d.room = facility::zone(p);
        if d.room != 3 {
            d.last_vest = self.player.armor.level;
        }
        d.ear.clear_round();
        d.flight = Default::default();
        d.flash = 0.;
        self.fog = Some(crate::editor::fog::FogOfWar::new(d.fog_on()));
        self.pellets.clear();
        self.crossbow_bolts.clear();
        self.tracers.clear();
        self.sound_prints.clear();
        self.sound_waves.clear();
        self.damage_popups.clear();
        self.player.grenade_hand.reset();
        self.grenade_preview = None;
        self.spear_location = ThrowLocation::Carried;
        self.dagger_location = ThrowLocation::Carried;
        self.player.loadout.thrown = false;
        self.smoke_veil = 0.;
        self.sparks.clear();
        self.hit_marker = None;
        self.kill_banner = None;
        b.change_exercise(p);
        self.refresh_fog();
    }
    pub fn exercise_action(&mut self, index: usize) {
        let Some(room) = self.drill().map(|d| d.room) else {
            return;
        };
        match (room, index) {
            (_, 6) => {
                let d = self.drill_mut().unwrap();
                d.ammo = !d.ammo;
            }
            (_, 7) => {
                let d = self.drill_mut().unwrap();
                d.throws = !d.throws;
            }
            (_, 8 | 9) => {
                // Quick-cycle through all 20 weapons from any zone in the Training Base
                let list = facility::ARMORY_WEAPONS;
                let cur = self
                    .player
                    .weapon
                    .and_then(|w| list.iter().position(|&k| k == w))
                    .unwrap_or(0);
                let next_idx = if index == 8 {
                    (cur + list.len() - 1) % list.len()
                } else {
                    (cur + 1) % list.len()
                };
                let kind = list[next_idx];
                let slot = if crate::grenade::is_sidearm_weapon(kind) {
                    crate::grenade::SLOT_SIDEARM
                } else {
                    crate::grenade::SLOT_PRIMARY_1
                };
                self.player.loadout.slots[slot] = Some(crate::grenade::SlotEntry::weapon(kind));
                self.player.loadout.active = slot;
                self.player.loadout.thrown = false;
                self.player.equip_fresh(kind);
                if let Some(caliber) = AmmoCaliber::for_weapon(kind) {
                    match kind {
                        WeaponKind::Shotgun => {
                            self.player.shotgun.rounds = self.player.shotgun.settings.capacity();
                        }
                        WeaponKind::Crossbow => {
                            self.player.crossbow.rounds = self.player.crossbow.settings.capacity();
                        }
                        _ => {
                            self.player
                                .carbine
                                .set_rounds(self.player.carbine.settings.capacity());
                        }
                    }
                    self.player.save_active_ammo();
                    if self.player.inventory.ammo_count(caliber) < caliber.pickup_box_count() {
                        self.player.inventory.add_item(InvItemKind::Ammo {
                            caliber,
                            count: (caliber.pickup_box_count() * 2).max(60),
                        });
                    }
                    self.player.sync_inventory_reserve();
                }
                if let Some(b) = self.battle.as_mut()
                    && let Some(f) = b.fighters[0].as_mut()
                {
                    f.loadout = self.player.loadout;
                    f.slot.weapon = kind;
                }
            }
            (0, 3) => {
                // Auto-kit active weapon with recommended compatible attachments
                let slot = self.player.loadout.active;
                if let Some(kind) = self.player.weapon {
                    use crate::attachments::AttachmentKind::*;
                    let preferred = [
                        Choke, MuzzleBrake, Suppressor,
                        Scope4, RedDot,
                        VerticalGrip, AngledGrip,
                        Extended, Quick,
                        Stock, LightStock,
                        Laser,
                    ];
                    let mut filled = [false; crate::attachments::ATTACHMENT_SLOTS];
                    for att in preferred {
                        let s_idx = att.slot().index();
                        if !filled[s_idx] && self.player.profiles.allows(kind, att) {
                            let _ = self.inv_install_attachment(slot, att);
                            filled[s_idx] = true;
                        }
                    }
                    self.exercise_action(0);
                }
            }
            (0, 0) => {
                if let Some(caliber) = self.player.weapon.and_then(AmmoCaliber::for_weapon) {
                    match self.player.weapon.unwrap() {
                        WeaponKind::Shotgun => {
                            self.player.shotgun.rounds = self.player.shotgun.settings.capacity()
                        }
                        WeaponKind::Crossbow => {
                            self.player.crossbow.rounds = self.player.crossbow.settings.capacity()
                        }
                        _ => self
                            .player
                            .carbine
                            .set_rounds(self.player.carbine.settings.capacity()),
                    }
                    self.player.save_active_ammo();
                    for _ in 0..16 {
                        if self
                            .player
                            .inventory
                            .add_item(InvItemKind::Ammo {
                                caliber,
                                count: caliber.max_stack(),
                            })
                            .is_some()
                        {
                            break;
                        }
                    }
                    self.player.sync_inventory_reserve();
                }
            }
            (0, 1) => self.player.inventory.clear(),
            (0, 2) => {
                let b = self.battle.as_mut().unwrap();
                b.fighters[0].as_mut().unwrap().hp = crate::balance::combat_balance().max_hp;
                self.player.armor =
                    crate::armor::ArmorState::from_level(crate::armor::ArmorLevel::Lv3);
                b.sync_human_armor(self.player.armor);
            }
            (1, 4 | 5) => {
                let d = self.drill_mut().unwrap();
                let n = facility::MARKS.len();
                let i = (d.station + if index == 4 { n - 1 } else { 1 }) % n;
                d.station = i;
                let p = facility::datum() + Vec2::Y * f32::from(facility::MARKS[i]);
                self.player.pos = p;
                self.player.last_clear_pos = p;
                self.player.height = 0.;
                self.player.vertical_speed = 0.;
                self.change_room();
            }
            (4, 0) => self.battle.as_mut().unwrap().restore_wood(),
            _ => {
                let d = self.drill_mut().unwrap();
                match (room, index) {
                    (1, 0) => d.tier = (d.tier + 1) % 4,
                    (1, 1) => d.breakable = !d.breakable,
                    (1, 2) => {}
                    (2, 0) => d.ear.mode = (d.ear.mode + 1) % 5,
                    (2, 1) => d.ear.two = !d.ear.two,
                    (2, 2) => d.ear.blind = !d.ear.blind,
                    (3, 0) => d.count = d.count % 4 + 1,
                    (3, 1) => d.pace = (d.pace + 1) % 3,
                    (3, 2) => d.vest = (d.vest + 1) % 4,
                    (3, 3) => d.fog = !d.fog,
                    (3, 4) => d.steps = !d.steps,
                    (3, 5) => d.counter = (d.counter + 1) % 3,
                    _ => return,
                }
                if room == 1 {
                    d.reset();
                }
                self.change_room();
            }
        }
    }
}
