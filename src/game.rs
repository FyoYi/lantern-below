use crate::ammo::AmmoCaliber;
use crate::sim_math::*;
use crate::arena::{Map, MapView, PLAYER_RADIUS, SPAWN_POINTS, TARGET_CONSOLE_POS};
use crate::armor::{ArmorState, DamageSource};
#[cfg(test)]
use crate::armor::ArmorLevel;
use crate::attachments::{AttachmentKind, AttachmentSlot};
use crate::carbine::{self, Carbine, CarbineEffects, CarbineSound, ShotOrigin};
use crate::crossbow::{Crossbow, CrossbowSound};
use crate::grenade::{
    self, BurnState, COMBAT_SLOTS, GrenadeHandState, GrenadeKind, GrenadeWorld, Loadout,
    SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM, SLOT_THROWABLE, SlotEntry, SlotItem,
};
use crate::gun_settings::{Field, FireControl, FireMode, Gun, GunSettings, Tuning};
use crate::hero::{Footstep, HeroAnimation};
use crate::inventory::{BackpackKind, InvItemKind, PlayerInventory};
use crate::shotgun::{self, Shotgun};
use crate::sound_print::{
    SoundEvent, SoundKind, SoundPrint, SoundWaveVis, advance_sound_prints, advance_sound_waves,
    push_sound_print, push_sound_print_on_board, spawn_sound_wave,
};
use crate::spear::{Spear, TIP_FROM_GRIP, TIP_RADIUS, brace_contact_tuned, contact_fraction};
mod exercise;
use crate::editor::combat::facility;
use crate::training::{
    GroundWeapon, Pickup, TARGET_RADIUS, TargetSettings, TrainingRange, TrainingVicinity,
    WEAPON_RESET_TIME,
};
#[cfg(test)]
use crate::weapon::DAGGER_THRUST;
use crate::weapon::{
    Attack, DAGGER_TIP_FROM_GRIP, Dagger, GRIP_HEIGHT, HeldPose, MeleeHit, ThrowPower, WeaponKind,
    health_units, thrust_hit_distance, weapon_path_clear,
};
use crate::weapon_settings::{MeleeField, Module, WeaponProfiles};

pub const MAX_HEALTH: u8 = 5;
pub const WAVES: u8 = 3;
const BASE_AGILITY: u8 = 50;
const MAX_AGILITY: u8 = 100;
#[cfg(test)]
const WALK_SPEED: f32 = 74.0;
#[cfg(test)]
const AIM_WALK_SCALE: f32 = 0.4;
#[cfg(test)]
const RUN_SPEED: f32 = 128.0;
pub const ENEMY_SPAWN_TIME: f32 = 0.42;
pub const ENEMY_BOLT_HEIGHT: f32 = 5.0;
pub const DAMAGE_POPUP_TIME: f32 = 0.85;
pub(crate) const SPEAR_FALL_SPEED: f32 = 80.0;
pub(crate) const SPEAR_PICKUP_RADIUS: f32 = 20.0;
const POINTER_DEAD_ZONE: f32 = 4.0;

#[derive(Clone, Copy)]
pub enum AimTarget {
    Screen(Vec2, MapView),
    World(Vec2),
    /// Absolute cursor target, projected by the client with the view used for drawing.
    Pointer(Vec2),
    Direction(Vec2),
}

#[derive(Default, Clone, Copy)]
pub struct Controls {
    pub movement: Vec2,
    pub aim_at: Option<AimTarget>,
    pub air_aim: Option<Vec2>,
    pub run: bool,
    pub jump: bool,
    pub dive: bool,
    pub attack: bool,
    pub attack_pressed: bool,
    pub attack_released: bool,
    pub charge: bool,
    pub aim_pressed: bool,
    pub reload: bool,
    pub cycle_fire_mode: bool,
    pub pick_up: bool,
    pub equip: Option<WeaponKind>,
    pub switch_slot: Option<usize>,
    pub scroll_slot: i8,
}

#[derive(Default)]
pub(crate) struct AuthorityClock {
    fraction: f64,
    input: Controls,
}

impl AuthorityClock {
    // Continuous axes use the latest sample. A tap that fits entirely between
    // two ticks survives until the first tick and is never replayed on catch-up.
    pub(crate) fn steps(
        &mut self,
        elapsed: f32,
        mut sample: Controls,
    ) -> impl Iterator<Item = (f32, Controls)> + use<> {
        use crate::net::protocol::{SIM_HZ, SIM_STEP};
        let previous = self.input;
        sample.attack_pressed |= previous.attack_pressed;
        sample.attack_released |= previous.attack_released;
        sample.aim_pressed |= previous.aim_pressed;
        sample.jump |= previous.jump;
        sample.reload |= previous.reload;
        sample.cycle_fire_mode |= previous.cycle_fire_mode;
        sample.pick_up |= previous.pick_up;
        sample.equip = sample.equip.or(previous.equip);
        sample.switch_slot = sample.switch_slot.or(previous.switch_slot);
        if sample.scroll_slot == 0 {
            sample.scroll_slot = previous.scroll_slot;
        }
        self.input = sample;
        let elapsed = if elapsed > 0.25 {
            SIM_STEP
        } else {
            elapsed.clamp(0., 0.125)
        };
        self.fraction += f64::from(elapsed) * f64::from(SIM_HZ);
        let count = (self.fraction + 1e-6).floor() as usize;
        self.fraction = (self.fraction - count as f64).max(0.);
        let held = Controls {
            movement: sample.movement,
            aim_at: sample.aim_at,
            run: sample.run,
            attack: sample.attack,
            charge: sample.charge,
            ..Default::default()
        };
        if count > 0 {
            self.input = held;
        }
        sample.attack |= sample.attack_pressed;
        (0..count).map(move |i| (SIM_STEP, if i == 0 { sample } else { held }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Incoming,
    Fighting,
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VicinityRef {
    SkirmishCrate(u32),
    SkirmishDrop(u32),
    TrainingGroundItem(usize),
    TrainingGroundArmor(usize),
    TrainingGroundBackpack(usize),
    TrainingGroundAmmo(usize),
    TrainingGroundAttachment(usize),
    TrainingBench(usize),
    TrainingRack(usize),
    TrainingArmorStand(usize),
    TrainingBackpackStand(usize),
    TrainingAmmoRack(usize),
    TrainingAttachmentStand(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VicinityDisplay {
    Crate,
    Item(InvItemKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VicinityEntry {
    pub reference: VicinityRef,
    pub display: VicinityDisplay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquippedSlotRef {
    Combat(usize),
    Armor,
    Backpack,
}

pub struct Player {
    pub pos: Vec2,
    pub aim: Vec2,
    pub(crate) skin: crate::hero::HeroSkin,
    pub diving: bool,
    pub oxygen: f32,
    pub facing_left: bool,
    pub height: f32,
    pub health: u8,
    pub agility: u8,
    pub invulnerable: f32,
    pub weapon: Option<WeaponKind>,
    pub dagger: Dagger,
    pub dagger_throw: Spear,
    pub spear: Spear,
    pub profiles: WeaponProfiles,
    pub carbine: Carbine,
    magazine_slot: usize,
    holstered: Vec<Carbine>,
    pub shotgun: Shotgun,
    pub crossbow: Crossbow,
    pub(crate) vertical_speed: f32,
    pub(crate) air_velocity: Vec2,
    pub(crate) vault_glide: f32,
    pub(crate) pre_water_slot: Option<usize>,
    pub animation: HeroAnimation,
    pub(crate) on_deck: bool,
    previous_air_sample: Option<Vec2>,
    pub(crate) ice_velocity:Vec2,
    pub(crate) last_clear_pos: Vec2,
    last_hurt_time: f32,
    // Fraction missing from the last displayed heart in legacy combat.
    heart_debt: f32,
    pub loadout: Loadout,
    pub grenade_hand: GrenadeHandState,
    pub burn: BurnState,
    pub in_smoke: bool,
    pub smoke_blind: f32,
    water_slot: Option<usize>,
    pub(crate) airborne_velocity: Option<Vec2>,
    pub switch_timer: f32,
    stow_left: f32,
    pub switch_duration: f32,
    pub scroll_cooldown: f32,
    pub armor: ArmorState,
    pub inventory: PlayerInventory,
}

impl Player {
    pub fn interrupt_ads(&mut self) {
        self.carbine.aim.interrupt();
        self.shotgun.aim.interrupt();
        self.crossbow.aim.interrupt();
    }

    pub(crate) fn relocated(&self,pos:Vec2)->bool {
        self.previous_air_sample.is_some_and(|p| p.distance_squared(pos) > (2. * crate::editor::board::TILE).powi(2))
    }

    /// Pure locomotion shared by the authority and local input replay. Only the
    /// authoritative caller consumes the returned edges as gameplay events.
    pub(crate) fn step_vertical(
        &mut self,
        map: Map,
        jump: bool,
        takeoff_vel: Vec2,
        dt: f32,
    ) -> (bool, bool) {
        let in_deep = !self.on_deck && matches!(&map, Map::Skirmish(s) if s.board.deep(self.pos));
        // A relocation can carry an obsolete jump across the map. Ordinary jumps
        // across a shoreline keep their arc until the character actually lands.
        let relocated = self.relocated(self.pos);
        self.previous_air_sample=Some(self.pos);
        if in_deep && (relocated || (self.height <= 0. && self.vault_glide <= 0.)) {
            self.height = 0.;
            self.vertical_speed = 0.;
            self.air_velocity = Vec2::ZERO;
            self.vault_glide = 0.;
            return (false, false);
        }
        let was_airborne = self.height > 0. || self.vault_glide > 0.;
        let jumped = jump && !was_airborne && !self.burn.is_burning();
        let bal = crate::balance::combat_balance();
        if jumped {
            self.airborne_velocity = None;
            self.vertical_speed = bal.jump_speed;
            self.air_velocity = takeoff_vel;
            self.vault_glide = 0.;
        }
        let vault_h = if matches!(map, Map::Skirmish(_)) { 1.5 } else { 7.5 };
        if self.vault_glide > 0. {
            self.vault_glide = (self.vault_glide - dt).max(0.);
            if !map.blocked(self.pos, PLAYER_RADIUS, 0.) {
                self.height = 0.;
                self.vertical_speed = 0.;
                self.vault_glide = 0.;
                self.air_velocity = Vec2::ZERO;
                return (false, true);
            }
            if self.vault_glide <= 0. {
                self.height = 0.;
                self.vertical_speed = 0.;
                self.air_velocity = Vec2::ZERO;
                self.pos = if let Map::Skirmish(s) = &map {
                    s.board
                        .sill_landing(self.pos, self.last_clear_pos, PLAYER_RADIUS)
                        .unwrap_or(self.last_clear_pos)
                } else {
                    self.last_clear_pos
                };
                return (false, true);
            }
            // If a high wall blocks our current glide direction, smoothly redirect to nearest open edge.
            let ahead = self.pos + self.air_velocity.normalize_or_zero() * 3.0;
            if map.blocked(ahead, PLAYER_RADIUS, vault_h)
                && let Some(alt) = map.low_obstacle_glide_dir(self.pos, Vec2::ZERO, PLAYER_RADIUS)
            {
                self.air_velocity = alt * self.air_velocity.length().max(92.0);
            }
            self.height = vault_h;
            self.vertical_speed = 0.;
            return (false, false);
        }
        if was_airborne || self.vertical_speed > 0. {
            self.height = (self.height + self.vertical_speed * dt).max(0.);
            self.vertical_speed -= bal.gravity * dt;
        }
        if map.blocked(self.pos, PLAYER_RADIUS, self.height) {
            // Once the centre has crossed a shattered window on descent, settle
            // on the clear far edge. Do not start a second full vault over it.
            if was_airborne && self.vertical_speed<0. && let Map::Skirmish(s)=&map
                && s.board.survey().is_some() && s.board.broken_pane(crate::editor::board::cell(self.pos))
                && let Some(end)=s.board.sill_landing(self.pos,self.last_clear_pos,PLAYER_RADIUS){
                self.pos=end;
                self.vertical_speed=0.;
                self.height=0.;
                self.air_velocity=Vec2::ZERO;
                return (false,true);
            }
            if was_airborne
                && self.air_velocity.length_squared() > 4.0
                && map.on_low_jumpable(self.pos, PLAYER_RADIUS)
                && let Some(dir) =
                    map.low_obstacle_glide_dir(self.pos, self.air_velocity, PLAYER_RADIUS)
            {
                let glide_speed = self.air_velocity.length().max(92.0);
                self.air_velocity = dir * glide_speed;
                self.height = vault_h;
                self.vertical_speed = 0.;
                self.vault_glide = 0.45;
                return (false, false);
            }
            self.pos = self.last_clear_pos;
        }
        let landed = was_airborne && self.height == 0. && self.vault_glide <= 0.;
        if landed || (!was_airborne && !jumped) {
            self.vertical_speed = 0.;
            self.air_velocity = Vec2::ZERO;
        }
        (jumped, landed)
    }

    pub(crate) fn move_intent(&mut self, map: Map, velocity: Vec2, dt: f32) -> Vec2 {
        let before = self.pos;
        let airborne = self.height > 0. || self.vault_glide > 0.;
        let desired = if airborne {
            self.air_velocity
        } else {
            velocity
        };
        let velocity = if !self.on_deck && !airborne && matches!(&map, Map::Skirmish(s) if s.board.deep(before)) {
            desired / 3.
        } else {
            desired
        };
        let ice=!airborne && matches!(&map,Map::Skirmish(s) if s.board.ice(crate::editor::board::cell(before)));
        let velocity=if ice {
            let ice_k = if velocity.length_squared() > 1.0 { 3.2 } else { 1.45 };
            self.ice_velocity+=(velocity-self.ice_velocity)*(1.-(-dt*ice_k).exp());
            self.ice_velocity
        }else{self.ice_velocity=if airborne{Vec2::ZERO}else{velocity};velocity};
        self.pos = map.move_body(before, velocity * dt, PLAYER_RADIUS, self.height);
        if ice && dt>0.{self.ice_velocity=(self.pos-before)/dt;}
        self.pos - before
    }

    pub(crate) fn remember_floor(&mut self, map: Map) {
        if !map.blocked(self.pos, PLAYER_RADIUS, 0.) {
            self.last_clear_pos = self.pos;
        }
    }

    pub(crate) fn new(map: Map, tuning: Tuning, profiles: WeaponProfiles) -> Self {
        let entry = map.entry();
        let initial_loadout = if map == Map::Combat {
            Loadout::single_weapon(WeaponKind::default())
        } else {
            Loadout::empty()
        };
        Self {
            pos: entry,
            aim: -Vec2::Y,
            skin: Default::default(),
            diving:false, oxygen:1.,
            facing_left: false,
            height: 0.0,
            health: MAX_HEALTH,
            agility: BASE_AGILITY,
            invulnerable: 0.0,
            weapon: (map == Map::Combat).then(WeaponKind::default),
            dagger: Dagger::default(),
            dagger_throw: Spear::default(),
            spear: Spear::default(),
            profiles,
            magazine_slot: tuning.catalog.len(),
            holstered: tuning
                .catalog
                .into_iter()
                .chain([tuning.carbine])
                .enumerate()
                .map(|(i, settings)| {
                    let mut gun = Carbine::new(
                        settings,
                        (map == Map::Combat).then_some(3 * u16::from(settings.capacity())),
                        None,
                    );
                    let mode = if crate::weapon::FIREARMS
                        .get(i)
                        .is_some_and(|asset| asset.group == "smgs")
                    {
                        FireMode::Auto
                    } else {
                        FireMode::Single
                    };
                    gun.fire_control = FireControl::new(mode, settings);
                    gun
                })
                .collect(),
            carbine: Carbine::new(tuning.carbine, (map == Map::Combat).then_some(90), None),
            shotgun: Shotgun::new(tuning.shotgun, (map == Map::Combat).then_some(24), None),
            crossbow: Crossbow::new(tuning.crossbow, (map == Map::Combat).then_some(20), None),
            vertical_speed: 0.0,
            air_velocity: Vec2::ZERO,
            vault_glide: 0.0,
            pre_water_slot: None,
            animation: HeroAnimation::default(),
            on_deck:false,
            previous_air_sample:None,
            ice_velocity:Vec2::ZERO,
            last_clear_pos: entry,
            last_hurt_time: -100.0,
            heart_debt: 0.0,
            loadout: initial_loadout,
            grenade_hand: GrenadeHandState::default(),
            burn: BurnState::default(),
            in_smoke: false,
            smoke_blind: 0.0,
            water_slot: None,
            airborne_velocity: None,
            switch_timer: 0.0,
            stow_left: 0.,
            switch_duration: 0.0,
            scroll_cooldown: 0.0,
            armor: ArmorState::NONE,
            inventory: PlayerInventory::new(),
        }
    }

    pub fn is_switching(&self) -> bool {
        self.switch_timer > 0.0
    }

    pub fn switch_progress(&self) -> f32 {
        if self.switch_duration > 0.0 {
            (1.0 - self.switch_timer / self.switch_duration).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    pub(crate) fn switch_duration_for(item: Option<SlotItem>) -> f32 {
        match item {
            None => 0.0,
            Some(SlotItem::Throwable(_)) => 0.24,
            Some(SlotItem::Weapon(WeaponKind::Dagger)) => 0.22,
            Some(SlotItem::Weapon(w)) => match w.asset_index() {
                Some(i) if crate::weapon::FIREARMS[i].group == "pistols" => 0.24,
                Some(i) if crate::weapon::FIREARMS[i].group == "smgs" => 0.26,
                _ => 0.32,
            },
        }
    }

    fn bare_gun(&self, w: WeaponKind) -> Option<GunSettings> {
        let bare = match w {
            WeaponKind::Shotgun => self.shotgun.bare,
            WeaponKind::Crossbow => self.crossbow.bare,
            w if w.magazine_fed() => {
                let i = w.asset_index().unwrap_or(self.holstered.len() - 1);
                if i == self.magazine_slot {
                    self.carbine.bare
                } else {
                    self.holstered[i].bare
                }
            }
            _ => None,
        };
        bare.or_else(|| self.gun_for(w))
    }

    pub(crate) fn gun_for(&self, w: WeaponKind) -> Option<GunSettings> {
        match w {
            WeaponKind::Shotgun => Some(self.shotgun.settings),
            WeaponKind::Crossbow => Some(self.crossbow.settings),
            w if w.magazine_fed() => {
                let i = w.asset_index().unwrap_or(self.holstered.len() - 1);
                Some(if i == self.magazine_slot {
                    self.carbine.settings
                } else {
                    self.holstered[i].settings
                })
            }
            _ => None,
        }
    }
    pub(crate) fn active_stat(&self, field: Field, fallback: f32) -> f32 {
        self.weapon
            .and_then(|w| self.gun_for(w))
            .map_or(fallback, |s| s[field])
    }
    pub(crate) fn advance_switch(&mut self, dt: f32) {
        self.stow_left = (self.stow_left - dt).max(0.);
        self.switch_timer = (self.switch_timer - dt).max(0.);
    }
    pub(crate) fn start_switch(&mut self) {
        self.stow_left = self
            .stow_left
            .min(self.switch_timer)
            .max(self.active_stat(Field::StowTime, 0.));
        let dur = self.stow_left
            + self
                .loadout
                .active_weapon()
                .and_then(|w| self.bare_gun(w))
                .map(|s| s.fitted(self.loadout.active_attachments().effects()))
                .map_or_else(
                    || Self::switch_duration_for(self.loadout.active_item()),
                    |s| s[Field::DrawTime],
                );
        self.switch_duration = dur;
        self.switch_timer = dur;
    }

    pub fn active_throwable(&self) -> Option<(GrenadeKind, u8)> {
        self.loadout.active_throwable()
    }

    // Also used during predicted slot changes, before the next authority snapshot.
    pub(crate) fn sync_inventory_reserve(&mut self) -> Option<(AmmoCaliber, u16)> {
        let weapon = self.weapon?;
        let cal = AmmoCaliber::for_weapon(weapon)?;
        let count = self.inventory.ammo_count(cal);
        match weapon {
            WeaponKind::Shotgun => self.shotgun.reserve = Some(count),
            WeaponKind::Crossbow => self.crossbow.reserve = Some(count),
            _ if weapon.magazine_fed() => self.carbine.reserve = Some(count),
            _ => return None,
        }
        Some((cal, count))
    }

    pub fn save_active_ammo(&mut self) {
        let rounds = match self.weapon {
            Some(k) if k.magazine_fed() => Some(self.carbine.rounds()),
            Some(WeaponKind::Shotgun) => Some(self.shotgun.rounds),
            Some(WeaponKind::Crossbow) => Some(self.crossbow.ammo_in_rail()),
            _ => None,
        };
        if let Some(r) = rounds {
            self.loadout.set_active_ammo(r);
        }
    }

    pub(crate) fn refresh_kit(&mut self) {
        let kit = self.loadout.active_attachments();
        match self.weapon {
            Some(WeaponKind::Shotgun) => self.shotgun.fit_kit(kit),
            Some(WeaponKind::Crossbow) => self.crossbow.fit_kit(kit),
            Some(w) if w.magazine_fed() => self.carbine.fit_kit(kit),
            _ => {}
        }
    }

    pub fn apply_active_slot(&mut self, fresh_if_none: bool) {
        self.dagger = Dagger::default();
        self.dagger_throw = Spear::default();
        self.spear = Spear::default();
        self.carbine.holster();
        self.shotgun.holster();
        self.crossbow.holster();
        let Some(entry) = self.loadout.active_entry() else {
            self.weapon = None;
            return;
        };
        match entry.item {
            SlotItem::Weapon(kind) => {
                if entry.ammo.is_none() && fresh_if_none {
                    self.equip_fresh(kind);
                } else {
                    self.equip(kind);
                    self.refresh_kit();
                    if let Some(r) = entry.ammo {
                        if kind.magazine_fed() {
                            self.carbine.set_rounds(r);
                        } else if kind == WeaponKind::Shotgun {
                            self.shotgun.rounds = r.min(self.shotgun.settings.capacity());
                        } else if kind == WeaponKind::Crossbow {
                            self.crossbow.rounds = r.min(self.crossbow.effective_capacity());
                        }
                    }
                }
                self.save_active_ammo();
            }
            SlotItem::Throwable(_) => {
                self.weapon = None;
            }
        }
    }

    fn grip_origin(&self) -> Vec2 {
        self.pos - Vec2::Y * (GRIP_HEIGHT + self.height)
    }

    pub(crate) fn prepare_throw(&self, kind: WeaponKind, power: ThrowPower) -> (FlyingWeapon, SoundCue) {
        let profile = self.profiles.melee(kind);
        let min_speed = profile.value(MeleeField::MinSpeed);
        let speed_span = profile.value(MeleeField::MaxSpeed) - min_speed;
        let cue = SoundCue::SpearThrow {
            power: if speed_span > 0.0 {
                ((power.speed - min_speed) / speed_span).clamp(0.0, 1.0)
            } else {
                0.0
            },
        };
        let flight = FlyingWeapon {
            kind,
            tip: self.pos + self.aim * (PLAYER_RADIUS + 1.0),
            direction: self.aim,
            height: GRIP_HEIGHT + self.height,
            release_distance: (power.tip_distance - (PLAYER_RADIUS + 1.0)).max(0.0),
            remaining: power.range,
            speed: power.speed,
            damage: power.damage,
            push: profile.value(MeleeField::ThrowPush),
        };
        (flight, cue)
    }

    pub(crate) fn muzzle(&self, kind: WeaponKind) -> ShotOrigin {
        let pose = self.weapon_pose(kind);
        let kit = self.loadout.active_attachments();
        let origin = carbine::aligned_grip(
            self.render_grip_origin(),
            self.skin,
            self.facing_left,
            kind,
            kit,
            pose,
        );
        ShotOrigin::fitted(
            kind,
            origin,
            pose,
            self.facing_left,
            GRIP_HEIGHT + self.height,
            kit,
        )
    }

    pub(crate) fn launch_bolts(
        &mut self,
        map: Map,
        direction: Vec2,
        mut emit: impl FnMut(CrossbowBolt),
    ) {
        let dir = direction.normalize_or_zero();
        if dir == Vec2::ZERO {
            return;
        }
        let settings = self.crossbow.settings;
        let speed = settings[Field::Speed];
        let pellets = (settings[Field::Pellets] as usize).max(1);
        let height = GRIP_HEIGHT + self.height;
        let spread_mult = self.crossbow.spread_mult;
        // The leading bolt follows the sight line. Additional bolts fan out.
        for idx in 0..pellets {
            let shot_dir = if idx == 0 {
                dir
            } else {
                settings.muzzle_direction_scaled(dir, spread_mult)
            };
            let muzzle_world = self.muzzle(WeaponKind::Crossbow).muzzle + Vec2::Y * height;
            let barrel = muzzle_world - self.pos;
            if bolt_clearance(map, self.pos, barrel.normalize_or_zero(), barrel.length(), height).0
                < barrel.length() - 0.001 {
                continue;
            }
            emit(CrossbowBolt {
                launch: 0,
                settings,
                pos: muzzle_world,
                vel: shot_dir * speed,
                height,
                distance: 0.0,
            });
        }
        self.pos = map.move_body(
            self.pos,
            -dir * (settings[Field::Recoil] * 0.45 * self.crossbow.recoil_mult),
            PLAYER_RADIUS,
            self.height,
        );
    }

    pub(crate) fn shell_origin(
        &self,
        live_map: Map,
    ) -> (ShotOrigin, Vec2, f32, Option<Vec2>, Option<IVec2>) {
        let height = GRIP_HEIGHT + self.height;
        let shot = self
            .muzzle(WeaponKind::Shotgun)
            .with_flash(self.shotgun.settings[Field::Flash]);
        let muzzle_on_floor = shot.muzzle + Vec2::Y * height;
        let barrel = muzzle_on_floor - self.pos;
        let barrel_len = barrel.length();

        let mut blocked_point = None;
        let mut blocked_tile = None;
        if barrel_len > 0.01 {
            let dir = barrel / barrel_len;
            let steps = (barrel_len / 2.0).ceil().max(1.0) as usize;
            let step = barrel_len / steps as f32;
            for idx in 0..=steps {
                let pt = self.pos + dir * (idx as f32 * step);
                if !live_map.contains_world(pt) {
                    blocked_point = Some(pt);
                    break;
                }
                if let Some(tile) = live_map.blocked_projectile(pt, 0.75, height) {
                    blocked_point = Some(pt);
                    blocked_tile = Some(tile);
                    break;
                }
            }
        }

        (
            shot,
            muzzle_on_floor,
            barrel_len,
            blocked_point,
            blocked_tile,
        )
    }

    pub(crate) fn shell_pattern(
        &self,
        baseline: Vec2,
        muzzle_on_floor: Vec2,
        point_blank_t: Option<f32>,
        mut emit: impl FnMut(Vec2, Vec2, f32),
    ) {
        let settings = self.shotgun.settings;
        let spread_origin = point_blank_t.map_or(muzzle_on_floor, |t| {
            self.pos.lerp(muzzle_on_floor, (t - 0.05).max(0.0))
        });

        for _ in 0..settings[Field::Pellets] as usize {
            let direction = settings.muzzle_direction_scaled(baseline, self.shotgun.spread_mult);
            let visible_after = if point_blank_t.is_some() {
                (muzzle_on_floor - spread_origin).dot(direction).max(0.0)
            } else {
                0.0
            };
            emit(spread_origin, direction, visible_after);
        }
    }

    pub(crate) fn launch_magazine(&self, id: u64, mut emit: impl FnMut(Pellet, Option<ShotOrigin>), baseline: Vec2) {
        for n in 0..self.carbine.settings[Field::Pellets] as usize {
            let (shot, origin, direction, visible_after) = self.launch_round(baseline);
            emit(Pellet {
                launch: id, origin, direction, distance: 0., visible_after,
                height: GRIP_HEIGHT + self.height,
                gun: self.weapon.and_then(WeaponKind::asset_index).map_or(Gun::Carbine, Gun::Catalog),
                settings: self.carbine.settings,
            }, (n == 0).then_some(shot));
        }
    }

    pub(crate) fn launch_shell(&mut self, map: Map, id: u64, base: Vec2,
        contact: Option<f32>, mut emit: impl FnMut(Pellet)) -> (ShotOrigin, Option<Vec2>, Option<IVec2>) {
        let (shot, muzzle, _, blocked, tile) = self.shell_origin(map);
        let settings = self.shotgun.settings;
        if blocked.is_none() {
            self.shell_pattern(base, muzzle, contact, |origin, direction, visible_after| {
                emit(Pellet {
                    launch: id, origin, direction, distance: 0., visible_after,
                    height: GRIP_HEIGHT + self.height, gun: Gun::Shotgun, settings,
                });
            });
        }
        let scale = if blocked.is_some() { 1. } else { self.shotgun.recoil_mult };
        self.pos = map.move_body(self.pos, -self.aim * (settings[Field::Recoil] * scale),
            PLAYER_RADIUS, self.height);
        (shot, blocked, tile)
    }

    pub(crate) fn bore_path(&self, muzzle_on_floor: Vec2, direction: Vec2) -> (Vec2, f32) {
        let distance = (muzzle_on_floor - self.pos).dot(direction).max(0.);
        (muzzle_on_floor - direction * distance, distance)
    }

    pub(crate) fn launch_round(&self, baseline: Vec2) -> (ShotOrigin, Vec2, Vec2, f32) {
        let player = self;
        let kind = player.weapon.unwrap();
        let height = GRIP_HEIGHT + player.height;
        let shot = self
            .muzzle(kind)
            .with_flash(player.carbine.settings[Field::Flash]);
        let muzzle_on_floor = shot.muzzle + Vec2::Y * height;
        let direction = player
            .carbine
            .settings
            .muzzle_direction_scaled(baseline, player.carbine.spread_mult);
        let (origin, barrel_distance) = player.bore_path(muzzle_on_floor, direction);
        (shot, origin, direction, barrel_distance)
    }

    pub(crate) fn movement_speed(&self, run: bool, movement: Vec2) -> (f32, bool) {
        let bal = crate::balance::combat_balance();
        let agility = f32::from(self.agility.min(MAX_AGILITY)) / f32::from(MAX_AGILITY);
        let aiming =
            self.carbine.aim.ready() || self.shotgun.aim.ready() || self.crossbow.aim.ready();
        let weight_scale = match self.weapon {
            Some(kind) if kind.magazine_fed() => self.carbine.settings.move_scale(),
            Some(WeaponKind::Shotgun) => self.shotgun.settings.move_scale(),
            Some(WeaponKind::Crossbow) => self.crossbow.settings.move_scale(),
            _ => 1.0,
        };
        let movement_scale = (0.75 + agility * 0.5)
            * weight_scale
            * if self.carbine.reload_progress().is_some()
                || self.shotgun.reload_progress().is_some()
                || self.crossbow.reload_progress().is_some()
            {
                bal.reload_scale * self.active_stat(Field::ReloadMove, 1.)
            } else {
                1.
            }
            * (1.
                - bal.burden / 100. * self.inventory.used_capacity() as f32
                    / self.inventory.max_capacity() as f32)
                .max(0.1);
        let healing = self.inventory.treatment.using.is_some();
        let running = run && movement != Vec2::ZERO && !aiming && !healing;
        let boost_scale = if healing {
            1.0
        } else {
            self.inventory.treatment.boost_speed_scale()
        };
        let speed = if healing {
            bal.walk_speed * 0.30
        } else if running {
            if self.spear.is_braced() {
                bal.run_speed * self.profiles.spear.value(MeleeField::ChargeSpeed) / 100.0
            } else {
                bal.run_speed
            }
        } else if aiming {
            bal.walk_speed * bal.aim_walk_scale * self.active_stat(Field::AdsMove, 1.)
        } else {
            bal.walk_speed
        } * movement_scale
            * boost_scale;
        (speed, running)
    }

    pub(crate) fn track_pointer(&mut self, target: Vec2, dt: f32, turn_scale: f32) {
        self.turn_to(
            target - self.render_grip_origin(),
            POINTER_DEAD_ZONE,
            dt,
            turn_scale,
        );
    }

    fn aim_input(&mut self, controls: Controls, dt: f32, turn_scale: f32) {
        match controls.aim_at {
            Some(AimTarget::Screen(pointer, view)) => {
                self.track_pointer(view.world_at(pointer), dt, turn_scale)
            }
            Some(AimTarget::Pointer(target)) => self.track_pointer(target, dt, turn_scale),
            Some(AimTarget::World(target)) => {
                self.turn_to(target - self.grip_origin(), 0.1, dt, turn_scale)
            }
            Some(AimTarget::Direction(dir)) => self.turn_to(dir, 0.1, dt, turn_scale),
            None => self.turn_to(controls.movement, 0.1, dt, turn_scale),
        }
    }

    fn turn_to(&mut self, aim: Vec2, dead_zone: f32, dt: f32, turn_scale: f32) {
        if aim.length_squared() > dead_zone * dead_zone {
            let agility = f32::from(self.agility.min(MAX_AGILITY)) / f32::from(MAX_AGILITY);
            let rate = (300.0 + agility * 480.0).to_radians()
                * turn_scale
                * if self.carbine.aim.ready()
                    || self.shotgun.aim.ready()
                    || self.crossbow.aim.ready()
                {
                    crate::balance::combat_balance().ads_turn * self.active_stat(Field::AdsTurn, 1.)
                } else {
                    1.
                };
            self.aim = turn_toward(self.aim, aim.normalize(), rate * dt);
        }
        if self.aim.x.abs() > 0.12 {
            self.facing_left = self.aim.x < 0.0;
        }
    }

    pub fn render_grip_origin(&self) -> Vec2 {
        self.grip_origin().round()
    }

    pub fn equip(&mut self, kind: WeaponKind) {
        self.carbine.holster();
        if kind.magazine_fed() {
            let next = kind.asset_index().unwrap_or(self.holstered.len() - 1);
            if self.magazine_slot != next {
                self.carbine.fire_control.cancel_burst();
                self.carbine.aim = Default::default();
                std::mem::swap(&mut self.carbine, &mut self.holstered[self.magazine_slot]);
                std::mem::swap(&mut self.carbine, &mut self.holstered[next]);
                self.magazine_slot = next;
            }
        }
        self.carbine.group = kind
            .asset_index()
            .map_or("rifles", |i| crate::weapon::FIREARMS[i].group);
        self.weapon = Some(kind);
        self.dagger = Dagger::default();
        self.dagger_throw = Spear::default();
        self.spear = Spear::default();
        self.carbine.fire_control.cancel_burst();
        self.shotgun.fire_control.cancel_burst();
    }

    pub fn equip_fresh(&mut self, kind: WeaponKind) {
        if kind.magazine_fed() {
            let slot = kind.asset_index().unwrap_or(self.holstered.len() - 1);
            let settings = if slot == self.magazine_slot {
                self.carbine.bare.unwrap_or(self.carbine.settings)
            } else {
                self.holstered[slot]
                    .bare
                    .unwrap_or(self.holstered[slot].settings)
            };
            let mode = if slot == self.magazine_slot {
                self.carbine.fire_control.mode()
            } else {
                self.holstered[slot].fire_control.mode()
            }
            .unwrap_or_else(|| {
                if kind
                    .asset_index()
                    .is_some_and(|i| crate::weapon::FIREARMS[i].group == "smgs")
                {
                    FireMode::Auto
                } else {
                    FireMode::Single
                }
            });
            let mut fresh = Carbine::new(settings, None, None);
            fresh.fire_control = FireControl::new(mode, settings);
            if slot == self.magazine_slot {
                self.carbine = fresh;
            } else {
                self.holstered[slot] = fresh;
            }
        } else if kind == WeaponKind::Shotgun {
            let mode = self.shotgun.fire_control.mode().unwrap_or(FireMode::Single);
            let mut fresh = Shotgun::new(
                self.shotgun.bare.unwrap_or(self.shotgun.settings),
                None,
                None,
            );
            fresh.fire_control =
                FireControl::new(mode, self.shotgun.bare.unwrap_or(self.shotgun.settings));
            self.shotgun = fresh;
        } else if kind == WeaponKind::Crossbow {
            self.crossbow = Crossbow::fresh(self.crossbow.bare.unwrap_or(self.crossbow.settings));
        }
        self.equip(kind);
        self.refresh_kit();
    }

    pub fn weapon_pose(&self, kind: WeaponKind) -> HeldPose {
        let idle = kind.pose(
            self.aim,
            self.facing_left,
            &self.dagger,
            if kind == WeaponKind::Saber { self.profiles.saber } else { self.profiles.dagger }.value(MeleeField::Reach),
        );
        match kind {
            WeaponKind::Spear => self.spear.pose(idle, self.aim, self.profiles.spear),
            WeaponKind::Dagger => self.dagger_throw.pose(idle, self.aim, self.profiles.dagger),
            kind if kind.magazine_fed() => self.carbine.pose(idle, self.facing_left),
            WeaponKind::Shotgun => self.shotgun.pose(idle, self.facing_left),
            WeaponKind::Crossbow => self.crossbow.pose(idle, self.facing_left),
            _ => idle,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyKind {
    Skitter,
    Sentinel,
}

pub struct Enemy {
    pub kind: EnemyKind,
    pub pos: Vec2,
    previous_pos: Vec2,
    pub hit: f32,
    pub age: f32,
    pub windup: f32,
    health: u16,
    cooldown: f32,
    sidestep: f32,
    pub burn: BurnState,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TargetId {
    Enemy(usize),
    Training(usize),
    Fighter(usize),
}

pub(crate) struct Damageable {
    id: TargetId,
    pos: Vec2,
    previous_pos: Vec2,
    radius: f32,
    contour: Option<(crate::hero::HeroFrame, crate::hero::HeroSkin, bool, f32)>,
}

impl Enemy {
    fn radius(&self) -> f32 {
        match self.kind {
            EnemyKind::Skitter => 7.0,
            EnemyKind::Sentinel => 9.0,
        }
    }
}

pub struct Bolt {
    pub pos: Vec2,
    pub velocity: Vec2,
    life: f32,
}

pub struct FlyingWeapon {
    pub kind: WeaponKind,
    pub tip: Vec2,
    pub direction: Vec2,
    pub height: f32,
    pub(crate) release_distance: f32,
    pub(crate) remaining: f32,
    pub(crate) speed: f32,
    pub(crate) damage: u8,
    pub(crate) push: f32,
}

pub(crate) enum ThrowContact {
    Flying,
    Ground,
    Wall(Option<IVec2>),
    Body(TargetId),
}

impl FlyingWeapon {
    pub(crate) fn advance<I: Iterator<Item = Damageable>>(
        &mut self,
        live_map: Map,
        dt: f32,
        targets: impl Fn() -> I,
    ) -> ThrowContact {
        let radius = if self.kind == WeaponKind::Dagger {
            1.5
        } else {
            TIP_RADIUS
        };
        let travel =
            (self.speed * dt + std::mem::take(&mut self.release_distance)).min(self.remaining);
        let steps = (travel / 2.0).ceil().max(1.0) as usize;
        let step = travel / steps as f32;
        for segment in 0..steps {
            let from = self.tip;
            let to = from + self.direction * step;
            let hit_tile = live_map.blocked_projectile(to, radius, self.height);
            if !live_map.contains_world(to) || hit_tile.is_some() {
                return ThrowContact::Wall(hit_tile);
            }
            let before = segment as f32 / steps as f32;
            let after = (segment + 1) as f32 / steps as f32;
            let target = targets()
                .filter_map(|target| {
                    contact_fraction(
                        from - target.previous_pos.lerp(target.pos, before),
                        to - target.previous_pos.lerp(target.pos, after),
                        target.radius + radius,
                    )
                    .map(|fraction| (target.id, fraction))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((id, fraction)) = target {
                self.tip = from.lerp(to, fraction);
                return ThrowContact::Body(id);
            }
            self.tip = to;
        }
        self.remaining -= travel;
        if self.remaining <= f32::EPSILON {
            ThrowContact::Ground
        } else {
            ThrowContact::Flying
        }
    }
}

impl ThrowLocation {
    #[cfg(feature = "client")]
    pub(crate) fn network_flight(
        kind: WeaponKind,
        tip: Vec2,
        direction: Vec2,
        height: f32,
    ) -> Self {
        Self::Flying(FlyingWeapon {
            kind,
            tip,
            direction,
            height,
            release_distance: 0.,
            remaining: 0.,
            speed: 0.,
            damage: 0,
            push: 0.,
        })
    }
}

pub struct LandedWeapon {
    pub kind: WeaponKind,
    pub grip: Vec2,
    pub direction: Vec2,
    pub height: f32,
}

pub fn thrown_tip(kind: WeaponKind) -> f32 {
    if kind == WeaponKind::Dagger {
        DAGGER_TIP_FROM_GRIP
    } else {
        TIP_FROM_GRIP
    }
}

impl LandedWeapon {
    fn can_pick_up(&self, player: &Player) -> bool {
        self.height == 0.0
            && player.height < 6.0
            && player.pos.distance_squared(self.grip) <= SPEAR_PICKUP_RADIUS.powi(2)
    }
}

#[derive(Default)]
pub enum ThrowLocation {
    #[default]
    Carried,
    Flying(FlyingWeapon),
    Dropped(LandedWeapon),
}

#[derive(Clone, Copy)]
pub enum SparkKind {
    Player,
    Enemy,
    Dust,
}

pub struct Spark {
    pub pos: Vec2,
    pub life: f32,
    pub kind: SparkKind,
    velocity: Vec2,
}

pub struct DamagePopup {
    pub origin: Vec2,
    pub amount: u16,
    pub age: f32,
    pub velocity: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub struct HitMarker {
    pub age: f32,
    pub ttl: f32,
    pub kill: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillVictim {
    Fighter(usize),
    Enemy(EnemyKind),
}

#[derive(Clone, Copy, Debug)]
pub struct KillBanner {
    pub victim: KillVictim,
    pub total_kills: u32,
    pub streak: u32,
    pub age: f32,
    pub ttl: f32,
}

pub(crate) struct Pellet {
    pub(crate) launch: u64,
    pub(crate) origin: Vec2,
    pub(crate) direction: Vec2,
    pub(crate) distance: f32,
    pub(crate) visible_after: f32,
    pub(crate) height: f32,
    pub(crate) gun: Gun,
    pub(crate) settings: GunSettings,
}

#[derive(Default)]
pub(crate) struct RoundVolley {
    pub(crate) panes: Vec<IVec2>,
    hits: Vec<(TargetId, u16, Vec2, Gun, f32, u64, f32)>,
    pub(crate) wood_hits: Vec<(IVec2, u32)>,
    pub(crate) wall_hit: Option<Vec2>,
}

impl RoundVolley {
    pub(crate) fn advance(
        &mut self,
        pellet: &mut Pellet,
        live_map: Map,
        dt: f32,
        targets: impl Iterator<Item = Damageable>,
        mut trace: impl FnMut(Tracer),
    ) -> bool {
        let speed = pellet.settings[Field::Speed];
        let range = pellet.settings[Field::Range];
        let travel = (speed * dt).min(range - pellet.distance);
        let from = pellet.origin + pellet.direction * pellet.distance;
        let (open, hit_tile) =
            round_clearance(live_map, from, pellet.direction, travel, pellet.height);
        let to = from + pellet.direction * open;
        let time_fraction = (open / (speed * dt)).clamp(0.0, 1.0);
        let target = targets
            .filter_map(|target| {
                let end = target.previous_pos.lerp(target.pos, time_fraction);
                let fraction = round_contact(
                    from,
                    to,
                    pellet.height,
                    target.previous_pos,
                    end,
                    target.radius,
                    target.contour,
                );
                fraction.map(|fraction| (target.id, fraction))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let visible_from = pellet.visible_after.max(pellet.distance);
        let advance = target.map_or(open, |(_, fraction)| open * fraction);
        pellet.distance += advance;
        let end = pellet.origin + pellet.direction * pellet.distance;
        if let Map::Skirmish(s) = &live_map {
            let wall = if target.is_none() { hit_tile } else { None };
            s.board
                .round_panes(from, end, pellet.height, wall, &mut self.panes);
        }
        if pellet.distance > visible_from {
            let lift = Vec2::Y * pellet.height;
            trace(Tracer {
                from: pellet.origin + pellet.direction * visible_from - lift,
                to: end - lift,
                age: 0.0,
            });
        }
        if let Some((id, _)) = target {
            let factor = pellet.settings.curve.sample(pellet.distance / range);
            let damage = (pellet.settings[Field::Damage]
                * f32::from(crate::weapon::HEALTH_UNITS_PER_POINT)
                * factor)
                .round() as u16;
            if damage > 0 {
                self.hits.push((
                    id,
                    damage,
                    pellet.direction,
                    pellet.gun,
                    pellet.settings[Field::Push] / pellet.settings[Field::Pellets],
                    pellet.launch,
                    pellet.distance,
                ));
            }
            false
        } else if open < travel {
            if let Some(tile) = hit_tile
                && let Map::Skirmish(setup) = live_map
                && setup
                    .board
                    .obstacle_accepts_damage(tile, crate::editor::board::ObstacleDamageKind::Gun)
            {
                let max_hp = setup.board.obstacle_max_hp(tile);
                let weapon = WeaponKind::from_gun(pellet.gun);
                let damage = weapon.obstacle_hit_units(max_hp, pellet.settings[Field::Pellets]);
                if damage > 0 {
                    if let Some(entry) = self.wood_hits.iter_mut().find(|(t, _)| *t == tile) {
                        entry.1 += damage;
                    } else {
                        self.wood_hits.push((tile, damage));
                    }
                }
            }
            self.wall_hit = Some(end);
            false
        } else {
            pellet.distance + f32::EPSILON < range
        }
    }

    pub(crate) fn groups(
        &mut self,
    ) -> impl Iterator<Item = &[(TargetId, u16, Vec2, Gun, f32, u64, f32)]> {
        self.hits
            .sort_by_key(|hit| (std::cmp::Reverse(hit.0), hit.5));
        self.hits.chunk_by(|a, b| a.0 == b.0 && a.5 == b.5)
    }
}

impl crate::editor::combat::Battle {
    pub(crate) fn human_targets(
        &self,
        owner: Option<usize>,
        include_allies: bool,
    ) -> impl Iterator<Item = Damageable> {
        self.fighters
            .iter()
            .enumerate()
            .filter_map(move |(index, f)| {
                let f = f.as_ref()?;
                if Some(index) == owner
                    || f.hp <= 0.
                    || (!include_allies && owner.is_some_and(|h| self.same_team(h, index)))
                {
                    return None;
                }
                let skin = if f.slot.role.is_bot() {
                    crate::hero::HeroSkin::for_role(f.slot.role)
                } else {
                    self.skin_of(index)
                };
                Some(Damageable {
                    id: TargetId::Fighter(index),
                    pos: f.pos,
                    previous_pos: f.previous,
                    radius: crate::editor::board::RADIUS,
                    contour: Some((f.animation.frame(), skin, f.facing.x < 0., f.lift())),
                })
            })
    }
}

#[derive(Default)]
pub(crate) struct BoltVolley {
    pub(crate) hits: Vec<(TargetId, Vec2, Vec2, u32, f32, u64)>,
    pub(crate) wood_hits: Vec<(IVec2, u32)>,
    pub(crate) wall_hits: Vec<Vec2>,
}

impl BoltVolley {
    pub(crate) fn advance(
        &mut self,
        bolt: &mut CrossbowBolt,
        settings: GunSettings,
        live_map: Map,
        dt: f32,
        targets: impl Iterator<Item = Damageable>,
    ) -> bool {
        let max_range = settings[Field::Range].max(8.0);
        let base_damage = settings[Field::Damage];
        let remaining = (max_range - bolt.distance).max(0.0);
        let step = bolt.vel * dt;
        let step_len = step.length().min(remaining);
        if step_len <= 0.001 {
            return false;
        }
        let dir = step.normalize_or_zero();
        let from = bolt.pos;
        let (open, blocked_tile) = bolt_clearance(live_map, from, dir, step_len, bolt.height);
        let to = from + dir * open;
        let hit_dist = bolt.distance + open;
        let curve_factor = settings
            .curve
            .sample((hit_dist / max_range).clamp(0.0, 1.0));
        let hit_dmg =
            (base_damage * f32::from(crate::weapon::HEALTH_UNITS_PER_POINT) * curve_factor).round()
                as u32;
        let target_hit = targets
            .filter_map(|target| {
                contact_fraction(from - target.previous_pos, to - target.pos, target.radius)
                    .map(|f| (target.id, f))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));

        if let Some((id, frac)) = target_hit {
            let hit_pos = from + dir * (open * frac);
            bolt.pos = hit_pos;
            if hit_dmg > 0 {
                self.hits.push((
                    id,
                    hit_pos,
                    dir,
                    hit_dmg,
                    settings[Field::Push] / settings[Field::Pellets],
                    bolt.launch,
                ));
            }
            return false;
        }
        if let Some(tile_opt) = blocked_tile {
            if let Some(tile) = tile_opt
                && let Map::Skirmish(setup) = live_map
                && setup
                    .board
                    .obstacle_accepts_damage(tile, crate::editor::board::ObstacleDamageKind::Gun)
                && hit_dmg > 0
            {
                let max_hp = setup.board.obstacle_max_hp(tile);
                let bolt_dmg = WeaponKind::Crossbow.obstacle_hit_units(max_hp, 1.0);
                if bolt_dmg > 0 {
                    self.wood_hits.push((tile, bolt_dmg));
                }
            }
            bolt.pos = to;
            self.wall_hits.push(to);
            return false;
        }
        bolt.pos = to;
        bolt.distance += open;
        bolt.distance + f32::EPSILON < max_range
    }
}

pub struct CrossbowBolt {
    pub(crate) launch: u64,
    pub settings: GunSettings,
    pub pos: Vec2,
    pub vel: Vec2,
    pub height: f32,
    pub distance: f32,
}

pub struct Tracer {
    pub from: Vec2,
    pub to: Vec2,
    pub age: f32,
}

pub use crate::sound_cue::SoundCue;

pub struct Game {
    clock: AuthorityClock,
    launch_id: u64,
    pub map: Map,
    pub player: Player,
    pub player_skin: crate::hero::HeroSkin,
    pub enemies: Vec<Enemy>,
    pub training: Option<TrainingRange>,
    pub battle: Option<Box<crate::editor::combat::Battle>>,
    pub fog: Option<crate::editor::fog::FogOfWar>,
    pub scene_vision: Option<crate::editor::fog::SceneVision>,
    pub bolts: Vec<Bolt>,
    pub crossbow_bolts: Vec<CrossbowBolt>,
    pub spear_location: ThrowLocation,
    pub dagger_location: ThrowLocation,
    pub training_throws: Vec<ThrowLocation>,
    pub carbine_effects: CarbineEffects,
    pub grenades: GrenadeWorld,
    pub grenade_preview: Option<(GrenadeKind, Vec2)>,
    pub sounds: Vec<SoundCue>,
    pub sound_prints: Vec<SoundPrint>,
    pub sound_waves: Vec<SoundWaveVis>,
    #[cfg(feature = "client")]
    pub online_interact: Option<&'static str>,
    pub dev_overlay: crate::gun_menu::DevOverlayOptions,
    pub smoke_veil: f32,
    pub sparks: Vec<Spark>,
    pub damage_popups: Vec<DamagePopup>,
    pub hit_marker: Option<HitMarker>,
    pub kill_banner: Option<KillBanner>,
    kill_streak: u32,
    last_kill_time: f32,
    pellets: Vec<Pellet>,
    pub tracers: Vec<Tracer>,
    pub phase: Phase,
    pub wave: u8,
    pub defeated: usize,
    pub countdown: f32,
    pub time: f32,
    pub health_trail: f32,
    health_trail_hold: f32,
    pub last_hit_from: Option<(Vec2, f32)>,
    wave_announced: bool,
}

impl Game {
    /// Apply an authenticated seat's command synchronously. The player used
    /// here is scratch space only and is excluded from the dedicated tick.
    pub fn slot_inventory(
        &mut self,
        slot: usize,
        action: Option<crate::inventory_action::InventoryAction>,
    ) {
        use crate::editor::{Role, combat::WeaponCue};
        let game = self;
        let Some(battle) = game.battle.as_mut().filter(|b| b.server_authoritative) else {
            return;
        };
        if battle.airborne(slot) {return;}
        let Some(f) = battle.fighters.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        if f.hp <= 0.
            || f.slot.role != Role::Human
            || battle.prep_timer > 0.
            || f.grenade_hand.pin_pulled
            || f.grenade_hand.pulling_pin
        {
            return;
        }
        game.player.profiles = battle.profiles.clone();
        game.player.pos = f.pos;
        game.player.aim = f.facing;
        game.player.armor = f.armor;
        game.player.diving = f.diving;
        let old = f.loadout.active_item();
        f.save_inventory_rounds();
        game.player.loadout = f.loadout;
        game.player.inventory = std::mem::take(&mut f.inventory);
        game.player.apply_active_slot(true);
        let stow = game.player.active_stat(Field::StowTime, 0.);
        battle.set_inventory_slot(Some(slot));
        if let Some(action) = action {
            action.apply(game)
        } else {
            game.pick_up_skirmish_item()
        }
        let battle = game.battle.as_mut().unwrap();
        battle.sync_human_loadout(game.player.loadout);
        let f = battle.fighters[slot].as_mut().unwrap();
        if f.loadout.active_item() != old {
            f.finish_inventory_switch(stow);
        }
        f.inventory = std::mem::take(&mut game.player.inventory);
        f.armor = game.player.armor;
        battle.set_inventory_slot(None);
        for cue in game.sounds.drain(..) {
            battle.cues.push((slot, WeaponCue::Action(cue)));
        }
    }

    #[cfg(test)]
    pub fn new() -> Self {
        Self::for_map(Map::Combat)
    }

    #[cfg(test)]
    pub fn for_map(map: Map) -> Self {
        // Historical chamber fixtures only. Production always enters via with_tuning.
        Self::construct(
            map,
            Tuning::default(),
            TargetSettings::default(),
            WeaponProfiles::default(),
        )
    }

    pub fn with_tuning(
        map: Map,
        tuning: Tuning,
        targets: TargetSettings,
        profiles: WeaponProfiles,
    ) -> Self {
        if map != Map::Training {
            return Self::construct(map, tuning, targets, profiles);
        }
        let mut g = Self::construct(Map::Skirmish(facility::setup()), tuning, targets, profiles);
        g.battle.as_mut().unwrap().facility = Some(Box::new(facility::Facility::new(targets)));
        g.teleport(0);
        g
    }
    fn construct(
        map: Map,
        tuning: Tuning,
        targets: TargetSettings,
        profiles: WeaponProfiles,
    ) -> Self {
        let battle = if let Map::Skirmish(setup) = map {
            Some(Box::new(crate::editor::combat::Battle::from_setup(
                setup, &tuning, &profiles,
            )))
        } else {
            None
        };
        let mut player = Player::new(map, tuning, profiles);
        if let Some(hf) = battle.as_ref().and_then(|b| b.human()) {
            if let Map::Skirmish(setup) = &map
                && setup
                    .board
                    .material_is(crate::editor::board::cell(player.pos), b'd')
            {
                player.pos = hf.pos;
                player.last_clear_pos = hf.pos;
            }
            player.armor = hf.armor;
            if hf.hp <= 0.0 {
                player.health = 0;
            }
        }
        let fog = if let Map::Skirmish(setup) = map {
            if let Some(_i) = setup.human() {
                if let Some(b) = &battle
                    && let Some(hf) = b.human()
                {
                    if b.rules.battle().elimination {
                        player.loadout = Loadout::empty();
                        player.weapon = None;
                        player.inventory = PlayerInventory::new();
                    } else {
                        let start_weapon = hf.slot.weapon;
                        player.loadout = hf.loadout;
                        player.equip_fresh(start_weapon);
                        player.save_active_ammo();
                        if b.rules.play_mode != crate::editor::combat::PlayMode::Legacy {
                            player.inventory.equip_backpack(BackpackKind::Lv1);
                        }
                        if let Some(cal) = AmmoCaliber::for_weapon(start_weapon) {
                            let _ = player.inventory.add_item(InvItemKind::Ammo {
                                caliber: cal,
                                count: AmmoCaliber::reserve(start_weapon),
                            });
                        }
                    }
                }
                let inward =
                    (Vec2::splat(setup.board.size() * 0.5) - player.pos).normalize_or_zero();
                if inward != Vec2::ZERO {
                    player.aim = inward;
                    player.facing_left = player.aim.x < 0.0;
                }
            }
            Some(crate::editor::fog::FogOfWar::new(setup.fog_of_war))
        } else {
            player.save_active_ammo();
            None
        };
        let scene_vision = match map {
            Map::Combat => Some(crate::editor::fog::SceneVision::new(Rect::new(
                0.0,
                0.0,
                crate::arena::WIDTH,
                crate::arena::HEIGHT,
            ))),
            Map::Training => Some(crate::editor::fog::SceneVision::new(Rect::new(
                0.0,
                -104.0,
                crate::arena::WIDTH,
                476.0,
            ))),
            _ => None,
        };
        let mut game = Self {
            clock: Default::default(),
            launch_id: 0,
            map,
            player,
            player_skin: crate::hero::HeroSkin::Default,
            battle,
            fog,
            scene_vision,
            enemies: Vec::new(),
            training: (map == Map::Training).then(|| TrainingRange::new(targets)),
            bolts: Vec::new(),
            crossbow_bolts: Vec::new(),
            spear_location: ThrowLocation::default(),
            dagger_location: ThrowLocation::default(),
            training_throws: Vec::new(),
            carbine_effects: CarbineEffects::default(),
            grenades: GrenadeWorld::default(),
            grenade_preview: None,
            sounds: Vec::new(),
            sound_prints: Vec::new(),
            sound_waves: Vec::new(),
            #[cfg(feature = "client")]
            online_interact: None,
            dev_overlay: crate::gun_menu::DevOverlayOptions::default(),
            smoke_veil: 0.0,
            sparks: Vec::new(),
            damage_popups: Vec::new(),
            hit_marker: None,
            kill_banner: None,
            kill_streak: 0,
            last_kill_time: -10.0,
            pellets: Vec::new(),
            tracers: Vec::new(),
            phase: if map != Map::Combat {
                Phase::Fighting
            } else {
                Phase::Incoming
            },
            wave: 1,
            defeated: 0,
            countdown: 1.5,
            time: 0.0,
            health_trail: 1.0,
            health_trail_hold: 0.0,
            last_hit_from: None,
            wave_announced: false,
        };
        game.refresh_fog();
        game
    }

    pub fn live_map(&self) -> Map {
        if let (Map::Skirmish(setup), Some(b)) = (self.map, &self.battle) {
            Map::Skirmish(crate::editor::Setup {
                board: b.board,
                ..setup
            })
        } else {
            self.map
        }
    }

    pub fn active_grenades(&self) -> &GrenadeWorld {
        self.battle.as_ref().map_or(&self.grenades, |b| &b.grenades)
    }

    pub fn is_player_burning(&self) -> bool {
        if let Some(b) = &self.battle {
            b.human().is_some_and(|f| f.burn.is_burning())
        } else {
            self.player.burn.is_burning()
        }
    }

    pub fn observer_smoke_blind_fraction(&self) -> f32 {
        let (in_smoke, remaining) = if self.has_live_player() {
            (self.player.in_smoke, self.player.smoke_blind)
        } else if let Some((_, f)) = self.battle.as_ref().and_then(|b| b.observed()) {
            (f.in_smoke, f.smoke_blind)
        } else {
            return 0.0;
        };
        if in_smoke {
            return 1.0;
        }
        let dur = crate::balance::combat_balance().smoke_blind_duration;
        if dur <= 0.0 || remaining <= 0.0 {
            0.0
        } else {
            (remaining / dur).clamp(0.0, 1.0)
        }
    }

    pub fn refresh_fog(&mut self) {
        // An aerial pass may reveal terrain, never ground exploration or targets.
        if self.battle.as_ref().is_some_and(|b|b.local_in_air()) { return; }
        let mut smokes = self.active_grenades().smoke_occluders();
        let blinded = self.observer_smoke_blind_fraction() > 0.0;
        if let Map::Skirmish(setup) = self.map {
            if self.fog.is_none() {
                return;
            }
            let live_board = self
                .battle
                .as_ref()
                .map_or(&setup.board, |b| &b.board);
            let (slot, eye, facing, jumping) = if self.has_live_player() {
                (
                    setup.human().unwrap_or(0),
                    self.player.pos,
                    self.player.aim,
                    self.player.height > 0.0,
                )
            } else if let Some((i, f)) = self.battle.as_ref().and_then(|b| b.observed()) {
                (i, f.pos, f.facing, f.jumping())
            } else {
                return;
            };
            if blinded {
                smokes.push(crate::editor::fog::SmokeOccluder {
                    center: eye,
                    radius: 18.0,
                });
            }
            if let Some(fog) = &mut self.fog {
                fog.update_with_smoke(live_board, slot, eye, facing, jumping, &smokes);
            }
        } else if matches!(self.map, Map::Combat | Map::Training)
            && let Some(vision) = &mut self.scene_vision
        {
            if blinded {
                smokes.push(crate::editor::fog::SmokeOccluder {
                    center: self.player.pos,
                    radius: 18.0,
                });
            }
            vision.update_with_smoke(
                self.map.obstacles(),
                self.player.pos,
                self.player.aim,
                self.player.height > 0.0,
                &smokes,
            );
        }
    }

    pub fn has_live_player(&self) -> bool {
        self.battle
            .as_ref()
            .is_none_or(|b| b.human().is_some_and(|f| f.hp > 0.))
    }

    pub fn is_player_regenerating(&self) -> bool {
        if let Some(b) = &self.battle {
            b.rules.battle().regen && b.human().is_some_and(|f| f.is_regenerating(b.time))
        } else {
            let b = crate::balance::combat_balance();
            self.player.health > 0
                && b.regen_rate > 0.
                && self.player_health_ratio() < b.regen_cap / 100.
                && self.time - self.player.last_hurt_time >= b.regen_delay
        }
    }

    pub fn player_health_ratio(&self) -> f32 {
        if let Some(b) = &self.battle {
            b.human()
                .map_or(0.0, |f| (f.hp / crate::editor::combat::max_hp()).clamp(0.0, 1.0))
        } else {
            ((f32::from(self.player.health) - self.player.heart_debt) / f32::from(MAX_HEALTH))
                .clamp(0.0, 1.0)
        }
    }
    pub fn camera_subject(&self) -> Vec2 {
        if !self.has_live_player()
            && let Some((_, f)) = self.battle.as_ref().and_then(|b| b.observed())
        {
            return f.pos;
        }
        self.player.pos
    }

    pub fn rescale_vitals(&mut self, old: &crate::balance::CombatBalance, new: &crate::balance::CombatBalance) {
        let rescale = |vest: &mut crate::armor::ArmorState| {
            let i = vest.level.tier() as usize;
            let before = old.armor_durability_points[i];
            let after = new.armor_durability_points[i];
            if before != after && vest.is_intact() {
                vest.durability_units = (vest.durability_units as f32 * after as f32 / before.max(1) as f32).round() as u32;
                if vest.durability_units == 0 {
                    *vest = crate::armor::ArmorState::NONE;
                }
            }
        };
        rescale(&mut self.player.armor);
        if let Some(range) = &mut self.training {
            for target in &mut range.targets {
                rescale(&mut target.armor);
            }
        }
        if let Some(battle) = &mut self.battle {
            let sandbox = battle.battle_rules().sandbox;
            for (i, slot) in battle.fighters.iter_mut().enumerate() {
                let Some(f) = slot.as_mut() else { continue };
                if f.hp > 0. && old.max_hp != new.max_hp && !(sandbox && (1..=3).contains(&i)) {
                    f.hp = (f.hp / old.max_hp * new.max_hp).clamp(0.01, new.max_hp);
                }
                rescale(&mut f.armor);
            }
        }
    }

    pub fn apply_tuning(&mut self, tuning: Tuning) {
        if let Some(b) = &mut self.battle {
            b.apply_tuning(&tuning);
        }
        for (slot, settings) in tuning
            .catalog
            .into_iter()
            .chain([tuning.carbine])
            .enumerate()
        {
            if slot == self.player.magazine_slot {
                self.player.carbine.apply_settings(settings);
            } else {
                self.player.holstered[slot].apply_settings(settings);
            }
        }
        self.player.shotgun.apply_settings(tuning.shotgun);
        self.player.crossbow.apply_settings(tuning.crossbow);
    }

    pub fn apply_profiles(&mut self, profiles: WeaponProfiles) {
        if let Some(b) = &mut self.battle {
            b.apply_profiles(&profiles);
        }
        if !self.battle.as_ref().is_some_and(|b| b.server_authoritative) {
            for item in self
                .player
                .inventory
                .reconcile_parts(&mut self.player.loadout, &profiles)
            {
                self.inv_drop_to_ground(InvItemKind::from_drop_item(item));
            }
            if let Some(b) = &mut self.battle {
                b.sync_human_loadout(self.player.loadout);
            }
            if let Some(range) = &mut self.training {
                let mut loose = Vec::new();
                for d in &mut range.dropped {
                    if let SlotItem::Weapon(w) = d.entry.item {
                        let mut parts = Vec::new();
                        d.entry.attachments.detach_invalid(w, &profiles, &mut parts);
                        loose.extend(parts.into_iter().map(|a| (a, d.pos)));
                    }
                }
                for (a, pos) in loose {
                    range.drop_attachment(a, pos, self.time);
                }
            }
        }
        self.player.profiles = profiles;
        self.player.dagger = Dagger::default();
        self.player.dagger_throw = Spear::default();
        self.player.spear = Spear::default();
    }

    pub fn can_use_target_console(&self) -> bool {
        self.drill().is_some_and(|d| {
            self.player.height < 6.
                && d.room == 1
                && self.player.pos.distance(facility::dock(1)) < 32.
        }) || self.map == Map::Training
            && self.player.height < 6.0
            && self.player.pos.distance_squared(TARGET_CONSOLE_POS) <= 24.0 * 24.0
    }

    #[allow(dead_code)]
    pub fn update(&mut self, dt: f32, controls: Controls) {
        self.update_step(dt, controls, true, true);
    }

    pub(crate) fn advance_feedback(&mut self, dt: f32) {
        for popup in &mut self.damage_popups {
            popup.age += dt;
        }
        self.damage_popups
            .retain(|popup| popup.age < DAMAGE_POPUP_TIME);
        if let Some(marker) = &mut self.hit_marker {
            marker.age += dt;
            if marker.age >= marker.ttl {
                self.hit_marker = None;
            }
        }
        if let Some(banner) = &mut self.kill_banner {
            banner.age += dt;
            if banner.age >= banner.ttl {
                self.kill_banner = None;
            }
        }
    }

    #[cfg(any(feature = "client", test))]
    pub(crate) fn suspend_input(&mut self) {
        self.clock = AuthorityClock::default();
    }

    // A fractional pose is visible only during drawing. Neither contacts nor
    // the next authoritative tick may consume a speculative position or aim.
    #[cfg(feature = "client")]
    pub(crate) fn with_render_pose<R>(&mut self, draw: impl FnOnce(&Game) -> R) -> R {
        let dt = self.clock.fraction as f32 * crate::net::protocol::SIM_STEP;
        if dt <= 1e-6
            || !self.has_live_player()
            || matches!(self.phase, Phase::Won | Phase::Lost)
            || self.battle.as_ref().is_some_and(|b| b.prep_timer > 0.)
        {
            return draw(self);
        }
        let map = self.live_map();
        let c = self.clock.input;
        let p = &mut self.player;
        let old = (
            p.pos,
            p.height,
            p.vertical_speed,
            p.air_velocity,
            p.vault_glide,
            p.aim,
            p.facing_left,
        );
        let in_water = !p.on_deck && matches!(&map, Map::Skirmish(s) if s.board.water(p.pos));
        let (speed, running) = p.movement_speed(c.run && !in_water, c.movement);
        p.step_vertical(map, c.jump, c.movement * speed, dt);
        p.move_intent(map, c.movement * speed, dt);
        let scale = if running && p.spear.is_braced() {
            p.profiles.spear.value(MeleeField::Turn) / 100.
        } else {
            1.
        };
        p.aim_input(c, dt, scale);
        let result = draw(self);
        let p = &mut self.player;
        (
            p.pos,
            p.height,
            p.vertical_speed,
            p.air_velocity,
            p.vault_glide,
            p.aim,
            p.facing_left,
        ) = old;
        result
    }

    /// Solo, training and hosted rooms use the same fixed-tick authority.
    /// Consume events before the next tick clears them.
    pub fn advance_frame(
        &mut self,
        elapsed: f32,
        controls: Controls,
        mut consume: impl FnMut(&Game),
    ) {
        for (dt, input) in self.clock.steps(elapsed, controls) {
            self.update_step(dt, input, true, false);
            consume(self);
        }
        if !self.battle.as_ref().is_some_and(|b| b.server_authoritative) {
            self.refresh_fog();
        }
    }

    pub fn update_step(
        &mut self,
        dt: f32,
        controls: Controls,
        allow_ai_think: bool,
        refresh_fog_now: bool,
    ) {
        let mut controls=controls;
        if let Some(b)=self.battle.as_mut().filter(|b|!b.server_authoritative){
            if let Some(r)=b.survival.as_mut(){r.helm=controls.movement;}
            self.player.on_deck=b.inventory_owner().is_some_and(|i|b.vessel(i).is_some());
            let launch=self.player.on_deck;
            self.player.on_deck|=b.board.on_cruise(self.player.pos);
            if launch{
                controls.movement=Vec2::ZERO;controls.jump=false;controls.dive=false;
            }
        }
        self.carbine_effects.sounds.clear();
        self.sounds.clear();
        if matches!(self.phase, Phase::Won | Phase::Lost) {
            if let Some(b) = &mut self.battle {
                b.cues.clear();
            }
            return;
        }

        if self
            .drill()
            .is_some_and(|d| d.room != facility::zone(self.player.pos))
        {
            self.change_room();
        }
        self.time += dt;
        advance_sound_prints(&mut self.sound_prints, dt);
        if self.dev_overlay.show_sound_waves {
            advance_sound_waves(&mut self.sound_waves, dt);
        } else {
            self.sound_waves.clear();
        }
        if let Some(d) = self.battle.as_mut().and_then(|b| b.facility.as_mut()) {
            d.meter.retain_flying(|id| {
                self.pellets.iter().any(|p| p.launch == id)
                    || self.crossbow_bolts.iter().any(|p| p.launch == id)
            });
        }
        self.carbine_effects.advance(self.map, dt);
        if let Some(range) = &mut self.training {
            range.advance(self.time, dt);
        }
        self.advance_feedback(dt);
        for trace in &mut self.tracers {
            trace.age += dt;
        }
        self.tracers.retain(|trace| trace.age < carbine::TRACE_TIME);
        let previous_tip = self.player.pos
            + self.player.aim * self.player.profiles.spear.value(MeleeField::BraceReach);
        // In a dedicated world every seat is stepped by Battle. The scratch
        // player used for inventory commands must never receive a second tick.
        let dedicated = self.battle.as_ref().is_some_and(|b| b.server_authoritative);
        let flying = !dedicated && self.battle.as_ref().is_some_and(|b|b.local_in_air());
        if flying && let Some(b)=self.battle.as_mut() && let Some(i)=b.inventory_owner() {
            let mut stick=b.human_inputs[i].take().unwrap_or_default();
            stick.movement=controls.movement;
            stick.aim=controls.air_aim.unwrap_or(Vec2::ZERO);
            stick.jump=controls.jump;
            stick.run=controls.run;
            b.human_inputs[i]=Some(stick);
            controls=Controls::default();
        }
        let active = !dedicated && !flying && self.has_live_player();
        let live_map = self.live_map();
        self.player.skin = self.player_skin;
        if let Some(f) = self.battle.as_ref().and_then(|b| b.human()) {
            self.player.burn = f.burn;
        }
        self.player.advance_switch(dt);
        self.player.scroll_cooldown = (self.player.scroll_cooldown - dt).max(0.0);

        let swimming = self
            .battle
            .as_ref()
            .is_some_and(|b| !self.player.on_deck && b.board.deep(self.player.pos));
        let target_slot = if active && swimming {
            self.player
                .water_slot
                .get_or_insert(self.player.loadout.active);
            None
        } else if active && let Some(slot) = self.player.water_slot.take() {
            self.player.loadout.slot(slot).map(|_| slot)
        } else if active {
            if let Some(idx) = controls.switch_slot {
                let idx = idx.min(COMBAT_SLOTS - 1);
                (idx != self.player.loadout.active && self.player.loadout.slot(idx).is_some())
                    .then_some(idx)
            } else if controls.scroll_slot != 0 && self.player.scroll_cooldown <= 0.0 {
                self.player.loadout.next_slot_in_dir(controls.scroll_slot)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(next_idx) = target_slot
            && self.select_combat_slot(next_idx)
            && controls.scroll_slot != 0
        {
            self.player.scroll_cooldown = 0.24;
        }
        let throw_target = match controls.aim_at {
            Some(AimTarget::Screen(pointer, view)) => view.world_at(pointer),
            Some(AimTarget::World(world) | AimTarget::Pointer(world)) => world,
            Some(AimTarget::Direction(dir)) => self.player.pos + dir * 115.0,
            None => self.player.pos + self.player.aim * 115.0,
        };
        let mut hand_frag_detonations: Vec<grenade::GrenadeDetonation> = Vec::new();
        if active
            && !self
                .battle
                .as_ref()
                .is_some_and(|b| !self.player.on_deck && b.board.deep(self.player.pos))
            && !self.player.is_switching()
            && let Some((gkind, _)) = self.player.active_throwable()
        {
            let hand_ev = self.player.grenade_hand.update(
                Some(gkind),
                controls.attack,
                controls.attack_released,
                controls.aim_pressed,
                dt,
            );
            self.grenade_preview = self
                .player
                .grenade_hand
                .aiming
                .then_some((gkind, throw_target));
            if hand_ev.pin_pull_started {
                self.sounds.push(SoundCue::GrenadePinPull);
            }
            if hand_ev.hand_detonated {
                self.consume_throwable();
                self.player.apply_active_slot(false);
                if let Some(b) = &mut self.battle {
                    b.sync_human_loadout(self.player.loadout);
                    if let Some(f) = b
                        .fighters
                        .iter_mut()
                        .flatten()
                        .find(|f| f.slot.role == crate::editor::Role::Human)
                    {
                        f.inventory.clone_from(&self.player.inventory);
                    }
                    b.detonate_human_grenade_in_hand(gkind, self.player.pos);
                } else {
                    let det = self.grenades.detonate_immediate(
                        gkind,
                        self.player.pos,
                        None,
                        live_map,
                    );
                    hand_frag_detonations.push(det);
                }
                self.grenade_preview = None;
            } else if hand_ev.threw {
                let fuse = self.player.grenade_hand.take_throw_fuse(gkind);
                self.consume_throwable();
                self.player.apply_active_slot(false);
                if let Some(b) = &mut self.battle {
                    b.sync_human_loadout(self.player.loadout);
                    b.mark_human_attacked();
                    b.throw_human_grenade(
                        gkind,
                        self.player.pos,
                        throw_target,
                        Vec2::ZERO,
                        Some(fuse),
                    );
                } else {
                    self.grenades.spawn_throw_with_fuse(
                        None,
                        gkind,
                        self.player.pos,
                        throw_target,
                        Vec2::ZERO,
                        Some(fuse),
                    );
                }
                self.sounds.push(SoundCue::GrenadeThrow);
                self.grenade_preview = None;
            }
        } else {
            self.player.grenade_hand.reset();
            self.grenade_preview = None;
        }

        let pick_up = active && controls.pick_up;
        if pick_up {
            if let Map::Skirmish(setup) = self.map
                && setup.human().is_some()
                && self.battle.is_some()
            {
                self.pick_up_skirmish_item();
            } else {
                self.pick_up_training_item();
            }
        }
        let combat_controls = if self.player.is_switching() {
            Controls {
                attack: false,
                attack_pressed: false,
                attack_released: false,
                charge: false,
                aim_pressed: false,
                reload: false,
                cycle_fire_mode: false,
                ..controls
            }
        } else {
            controls
        };
        let mut attack = if active {
            self.update_player(dt, combat_controls)
        } else {
            None
        };
        let mut skirmish_hit_feedback = false;
        let mut skirmish_kill_feedback: Option<(KillVictim, u32)> = None;
        if let Map::Skirmish(_) = self.map
            && let Some(b) = &mut self.battle
        {
            if !dedicated && !flying && b.human().is_some_and(|f| f.hp > 0.) {
                if let Some(f) = b
                    .fighters
                    .iter_mut()
                    .flatten()
                    .find(|f| f.slot.role == crate::editor::Role::Human)
                {
                    f.diving = self.player.diving;
                    f.oxygen = self.player.oxygen;
                    f.cover.sample(&self.player, combat_controls, matches!(attack,Some(Attack::FireCarbine(_) | Attack::FireShotgun(_) | Attack::FireCrossbow(_))));
                    if attack.is_some() || combat_controls.switch_slot.is_some() {
                        self.player.inventory.treatment.using = None;
                    }
                    f.inventory.clone_from(&self.player.inventory);
                }
                self.player.save_active_ammo();
                let mut mirrored = self.player.loadout;
                if let Some(SlotEntry {
                    item: SlotItem::Weapon(w),
                    ..
                }) = mirrored.slots[SLOT_SIDEARM]
                {
                    mirrored.thrown = match w {
                        WeaponKind::Spear => !matches!(self.spear_location, ThrowLocation::Carried),
                        WeaponKind::Dagger => {
                            !matches!(self.dagger_location, ThrowLocation::Carried)
                        }
                        _ => false,
                    };
                }
                b.sync_human_loadout(mirrored);
            }
            if !dedicated && (attack.is_some() || self.player.spear.is_braced()) {
                b.cancel_human_invuln();
            }
            b.update_step(
                active.then_some((self.player.pos, self.player.height, self.player.aim)),
                dt,
                allow_ai_think,
            );
            if flying && let Some(f)=b.human() {
                self.player.pos=f.pos;
                self.player.last_clear_pos=f.pos;
                self.player.on_deck=false;
                self.player.diving=false;
                self.player.oxygen=1.;
                self.player.loadout=f.loadout;
            }
            b.advance_cover(dt);
            if dt > 0. {
                let owner = b.inventory_owner();
                let max_creep = (crate::balance::combat_balance().walk_speed * 0.48 * dt).max(0.65);
                let max_creep_sq = max_creep * max_creep;
                for (i, slot) in b.fighters.iter_mut().enumerate() {
                    if b.rules.battle().guards && i >= crate::editor::combat::guards::FIRST {
                        continue;
                    }
                    let Some(f) = slot else { continue };
                    let interrupt = f.previous.distance_squared(f.pos) > max_creep_sq
                        || f.lift() > 0.
                        || f.diving
                        || f.burn.is_burning();
                    f.inventory.tick_med(&mut f.hp,interrupt);
                    if !dedicated && Some(i)==owner && f.hp>0. {
                        self.player.inventory.clone_from(&f.inventory);
                    }
                }
            }
            if !dedicated
                && b.rules.battle().elimination
                && self.player.health == 0
                && let Some(f) = b.human().filter(|f| f.hp > 0.)
            {
                self.player.pos = f.pos;
                self.player.last_clear_pos = f.pos;
                self.player.aim = f.facing;
            }
            if !dedicated
                && active
                && let Some(f) = b.human().filter(|f| f.hp > 0.)
            {
                if b.facility
                    .as_ref()
                    .is_some_and(|d| d.retreat > 0. && f.pos == facility::dock(3))
                {
                    self.player.last_clear_pos = f.pos;
                    self.player.height = 0.;
                    self.player.vertical_speed = 0.;
                }
                self.player.pos = f.pos;
                self.player.aim = f.facing;
            }
            if dedicated {
                // The transport drains the same battle events after this step.
                return;
            }
            if let Some((pos, facing, weapon)) = b.human_respawned.take() {
                let extra_packs = std::mem::take(&mut b.human_respawn_ammo_packs);
                self.player.pos = pos;
                self.player.last_clear_pos = pos;
                self.player.height = 0.0;
                self.player.vertical_speed = 0.0;
                self.player.health = MAX_HEALTH;
                self.player.invulnerable = 0.0;
                self.player.aim = facing;
                self.player.facing_left = facing.x < 0.0;
                self.player.loadout = b
                    .human()
                    .map_or_else(|| Loadout::single_weapon(weapon), |f| f.loadout);
                self.player.equip_fresh(weapon);
                self.player.save_active_ammo();
                self.player.grenade_hand.reset();
                self.player.water_slot = None;
                self.player.switch_timer = 0.0;
                self.player.switch_duration = 0.0;
                self.player.scroll_cooldown = 0.0;
                self.player.inventory.clear();
                if b.rules.play_mode != crate::editor::combat::PlayMode::Legacy {
                    self.player.inventory.equip_backpack(BackpackKind::Lv1);
                }
                if let Some(cal) = AmmoCaliber::for_weapon(weapon) {
                    let _ = self.player.inventory.add_item(InvItemKind::Ammo {
                        caliber: cal,
                        count: AmmoCaliber::reserve(weapon),
                    });
                    for _ in 0..extra_packs {
                        let _ = self.player.inventory.add_item(InvItemKind::Ammo {
                            caliber: cal,
                            count: cal.pickup_box_count(),
                        });
                    }
                }
                self.crossbow_bolts.clear();
                self.player.burn.clear();
                self.player.armor = b.human().map_or(ArmorState::NONE, |f| f.armor);
                self.spear_location = ThrowLocation::Carried;
                self.dagger_location = ThrowLocation::Carried;
                self.sounds.push(SoundCue::Equip(weapon));
            }
            self.player.armor = b.human().map_or(ArmorState::NONE, |f| f.armor);
            for &cue in &b.world_cues {
                self.sounds.push(cue);
                if let SoundCue::FragExplode { pos } = cue {
                    burst(&mut self.sparks, pos, SparkKind::Dust, 18);
                    burst(&mut self.sparks, pos - Vec2::Y * 4.0, SparkKind::Enemy, 10);
                }
            }
            for &tile in &b.destroyed_tiles {
                let pos = crate::editor::board::center(tile);
                burst(&mut self.sparks, pos, SparkKind::Dust, 12);
                self.sounds.push(SoundCue::BulletWallHit { pos });
            }
            use crate::editor::combat::WeaponCue;
            for &(id, cue) in &b.cues {
                let f = b.fighters[id].as_ref().unwrap();
                let shot_height = GRIP_HEIGHT + f.lift();
                let grip = carbine::aligned_grip(
                    (f.pos - Vec2::Y * shot_height).round(),
                    b.skin_of(id),
                    f.facing.x < 0.,
                    f.slot.weapon,
                    f.loadout.active_attachments(),
                    f.pose(),
                );
                let origin = || {
                    ShotOrigin::fitted(
                        f.slot.weapon,
                        grip,
                        f.pose(),
                        f.facing.x < 0.,
                        shot_height,
                        f.loadout.active_attachments(),
                    )
                    .with_flash(
                        self.player
                            .gun_for(f.slot.weapon)
                            .map_or(1., |s| s[Field::Flash]),
                    )
                };
                match cue {
                    WeaponCue::Gun(CarbineSound::Shot | CarbineSound::SuppressedShot) => {
                        self.carbine_effects.spawn_shot_visuals(origin())
                    }
                    WeaponCue::Action(SoundCue::CrossbowFire) => {
                        self.carbine_effects.flash_only(&origin())
                    }
                    WeaponCue::Action(SoundCue::ShotgunBlast | SoundCue::SuppressedShotgunBlast) => {
                        self.carbine_effects.spawn_muzzle(&origin())
                    }
                    WeaponCue::Gun(CarbineSound::MagazineRelease) => {
                        self.carbine_effects.drop_magazine_visuals(
                            f.slot.weapon,
                            f.loadout.active_attachments(),
                            grip,
                            f.pose(),
                            f.facing.x < 0.,
                            shot_height,
                        )
                    }
                    _ => {}
                }
            }
            let human_slot = if let Map::Skirmish(setup) = self.map {
                setup.human()
            } else {
                None
            };
            let mut hurt_player = false;
            let mut hit_from: Option<Vec2> = None;
            for &(attacker, i, units) in &b.impacts {
                if units == 0 {
                    continue;
                }
                let f = b.fighters[i].as_ref().unwrap();
                self.damage_popups
                    .push(make_damage_popup(f.pos, units as u16));
                burst(&mut self.sparks, f.pos - Vec2::Y * 8., SparkKind::Enemy, 3);
                if Some(i) == human_slot {
                    hurt_player = true;
                    // Only record genuine hostile entity attacks (never burn/zone/drown/self).
                    if attacker != i
                        && !b.same_team(attacker, i)
                        && let Some(src) = b.fighters.get(attacker).and_then(|s| s.as_ref())
                    {
                        let in_fire = b.grenades.point_in_fire(f.pos, PLAYER_RADIUS).is_some();
                        if !in_fire || b.time - src.last_attack < 0.3 {
                            hit_from = Some(src.pos);
                        }
                    }
                } else if Some(attacker) == human_slot
                    && attacker != i
                    && !b.same_team(attacker, i)
                {
                    if f.hp <= 0.0 && b.stats[i].eliminated_by.is_some_and(|(killer,_)| killer == attacker) {
                        self.sounds.push(SoundCue::EnemyDeath { pos: f.pos });
                        self.sounds.push(SoundCue::KillConfirm);
                        skirmish_kill_feedback = Some((
                            KillVictim::Fighter(i),
                            u32::from(b.stats[attacker].eliminations),
                        ));
                    } else {
                        skirmish_hit_feedback = true;
                        self.sounds.push(SoundCue::HitEnemy {
                            pos: f.pos,
                            heavy: false,
                        });
                        self.sounds.push(SoundCue::HitConfirm);
                    }
                }
            }
            // The fighter mirror was drained by the lethal hit. Discard its local copy.
            if let Some(f) = b
                .human()
                .filter(|f| f.hp <= 0. && f.loadout.slots.iter().all(Option::is_none))
            {
                self.player.inventory.clear();
                self.player.loadout = f.loadout;
                attack = None;
                self.player.weapon = None;
                self.spear_location = ThrowLocation::Carried;
                self.dagger_location = ThrowLocation::Carried;
                self.player.grenade_hand.reset();
            }
            if human_slot.is_some_and(|i| b.fire_hurt_slots[i]) {
                self.player.interrupt_ads();
            }
            if hurt_player {
                if let Some(pos) = hit_from {
                    self.last_hit_from = Some((pos, self.time));
                }
                if self.player.invulnerable <= 0. {
                    self.sounds.push(SoundCue::PlayerHurt);
                }
                self.player.invulnerable = 0.12;
            }
            if let Some(f) = b.human() && f.hp <= 0.0 {
                self.last_hit_from = None;
            }
            if let Some(f) = b.human() {
                self.player.health =
                    (f.hp * f32::from(MAX_HEALTH) / crate::editor::combat::max_hp()).ceil() as u8;
            }
        }
        if let Some((victim, total_kills)) = skirmish_kill_feedback {
            self.trigger_hit_marker(true);
            self.trigger_kill_banner(victim, total_kills);
        } else if skirmish_hit_feedback {
            self.trigger_hit_marker(false);
        }
        if self.phase == Phase::Incoming {
            if !self.wave_announced && (self.wave == 1 || self.countdown <= 1.25) {
                self.wave_announced = true;
                self.sounds.push(SoundCue::WaveIncoming);
            }
            self.countdown -= dt;
            if self.countdown <= 0.0 {
                self.spawn_wave();
            }
        }
        let attack_sound = match &attack {
            Some(Attack::FireCarbine(_)) => Some(SoundKind::from_weapon(
                self.player.weapon.unwrap_or(WeaponKind::Carbine),
            )),
            Some(Attack::FireShotgun(_)) => Some(SoundKind::HeavyShot),
            Some(Attack::Throw(_) | Attack::Thrust(_)) => Some(SoundKind::Melee),
            Some(Attack::FireCrossbow(_)) => Some(SoundKind::Melee),
            None => None,
        };
        match attack {
            Some(Attack::Thrust(hit)) => self.thrust(hit, self.player.aim),
            Some(Attack::Throw(power)) => {
                self.launch_throw(self.player.weapon.expect("throwing a held weapon"), power)
            }
            Some(Attack::FireCarbine(direction)) => self.fire_carbine(direction),
            Some(Attack::FireShotgun(direction)) => self.fire_shotgun(direction),
            Some(Attack::FireCrossbow(direction)) => self.fire_crossbow(direction),
            None => {}
        }
        if let Map::Skirmish(setup) = self.map
            && let Some(b) = &mut self.battle
        {
            if active && let Some(human_slot) = setup.human() {
                if attack_sound.is_some() {
                    b.mark_human_attacked();
                }
                let active_weapon = self.player.weapon.unwrap_or(WeaponKind::Carbine);
                let mut push_human = |kind, loudness: f32| {
                    b.notify_sound_event(SoundEvent::with_loudness(
                        Some(human_slot),
                        self.player.pos,
                        kind,
                        loudness,
                    ));
                };
                if let Some(kind) = attack_sound {
                    let sound_mult = self.player.loadout.active_attachments().effects().attack_sound;
                    push_human(kind, self.player.profiles.attack_sound(active_weapon) * sound_mult);
                }
                if self
                    .carbine_effects
                    .sounds
                    .iter()
                    .any(|c| matches!(c, CarbineSound::ReloadStart))
                    || self.sounds.iter().any(|c| {
                        matches!(
                            c,
                            SoundCue::ShotgunShellLoad
                                | SoundCue::SniperRoundLoad
                                | SoundCue::CrossbowDraw
                        )
                    })
                {
                    push_human(
                        SoundKind::Reload,
                        self.player.profiles.reload_sound(active_weapon)
                            * self
                                .player
                                .loadout
                                .active_attachments()
                                .effects()
                                .reload_sound,
                    );
                }
                if self
                    .sounds
                    .iter()
                    .any(|c| matches!(c, SoundCue::SpearBrace))
                {
                    push_human(SoundKind::Melee, self.player.profiles.attack_sound(active_weapon));
                }
                if self
                    .sounds
                    .iter()
                    .any(|c| matches!(c, SoundCue::Jump | SoundCue::Land))
                {
                    push_human(SoundKind::JumpLand, SoundKind::JumpLand.max_dist());
                }
                if self
                    .sounds
                    .iter()
                    .any(|c| matches!(c, SoundCue::Footstep { running: true }))
                {
                    push_human(SoundKind::RunStep, SoundKind::RunStep.max_dist());
                } else if self
                    .sounds
                    .iter()
                    .any(|c| matches!(c, SoundCue::Footstep { running: false }))
                {
                    push_human(SoundKind::WalkStep, SoundKind::WalkStep.max_dist());
                }
            }

            if self.dev_overlay.show_sound_waves {
                for &ev in &b.sound_events {
                    spawn_sound_wave(&mut self.sound_waves, Some(&b.board), ev);
                }
            }
            let obs = if active {
                Some((setup.human(), self.player.pos))
            } else {
                b.observed().map(|(i, f)| (Some(i), f.pos))
            };
            if let Some((obs_slot, obs_pos)) = obs {
                for &ev in &b.sound_events {
                    if b.facility
                        .as_ref()
                        .is_some_and(|d| d.room == 2 && d.ear.blind)
                    {
                        continue;
                    }
                    push_sound_print_on_board(
                        &b.board,
                        &mut self.sound_prints,
                        obs_slot,
                        obs_pos,
                        ev,
                    );
                }
            }
        } else if active && self.dev_overlay.show_sound_waves {
            let active_weapon = self.player.weapon.unwrap_or(WeaponKind::Carbine);
            let mut spawn_player_wave = |kind, loudness: f32| {
                spawn_sound_wave(
                    &mut self.sound_waves,
                    None,
                    SoundEvent::with_loudness(None, self.player.pos, kind, loudness),
                );
            };
            if let Some(kind) = attack_sound {
                let sound_mult = self.player.loadout.active_attachments().effects().attack_sound;
                spawn_player_wave(kind, self.player.profiles.attack_sound(active_weapon) * sound_mult);
            }
            if self
                .carbine_effects
                .sounds
                .iter()
                .any(|c| matches!(c, CarbineSound::ReloadStart))
                || self.sounds.iter().any(|c| {
                    matches!(
                        c,
                        SoundCue::ShotgunShellLoad
                            | SoundCue::SniperRoundLoad
                            | SoundCue::CrossbowDraw
                    )
                })
            {
                spawn_player_wave(
                    SoundKind::Reload,
                    self.player.profiles.reload_sound(active_weapon)
                        * self
                            .player
                            .loadout
                            .active_attachments()
                            .effects()
                            .reload_sound,
                );
            }
            if self
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::SpearBrace))
            {
                spawn_player_wave(
                    SoundKind::Melee,
                    self.player.profiles.attack_sound(active_weapon),
                );
            }
            if self
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::Jump | SoundCue::Land))
            {
                spawn_player_wave(SoundKind::JumpLand, SoundKind::JumpLand.max_dist());
            }
            if self
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::Footstep { running: true }))
            {
                spawn_player_wave(SoundKind::RunStep, SoundKind::RunStep.max_dist());
            } else if self
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::Footstep { running: false }))
            {
                spawn_player_wave(SoundKind::WalkStep, SoundKind::WalkStep.max_dist());
            }
        }
        self.update_enemies(dt);
        self.advance_pellets(dt);
        self.advance_crossbow_bolts(dt);
        if active {
            self.update_braced_spear(previous_tip, dt);
        }
        let pick_dagger = pick_up
            && self
                .combat_pickup()
                .is_some_and(|(kind, _)| kind == WeaponKind::Dagger);
        self.update_spear_location(dt, pick_up && !pick_dagger);
        let dagger = std::mem::take(&mut self.dagger_location);
        self.dagger_location = self.advance_throw_location(dagger, dt, pick_dagger);
        self.update_training_throws(dt);
        self.update_bolts(dt);
        if self.battle.is_none() {
            let live_map = self.live_map();
            let grenade_events = self.grenades.step(live_map, dt);
            let mut grenade_hits: Vec<(TargetId, u32, Vec2, bool)> = Vec::new();
            let mut push_hit = |id: TargetId, units: u32, recoil: Vec2, heavy: bool| {
                if units == 0 {
                    return;
                }
                if let Some(existing) = grenade_hits.iter_mut().find(|h| h.0 == id) {
                    existing.1 += units;
                    if recoil.length_squared() > existing.2.length_squared() {
                        existing.2 = recoil;
                    }
                    existing.3 |= heavy;
                } else {
                    grenade_hits.push((id, units, recoil, heavy));
                }
            };
            for (pos, _) in grenade_events.bounces {
                self.sounds.push(SoundCue::GrenadeBounce { pos });
                if self.dev_overlay.show_sound_waves {
                    spawn_sound_wave(
                        &mut self.sound_waves,
                        None,
                        SoundEvent::new(None, pos, SoundKind::GrenadeBounce),
                    );
                }
            }
            for det in hand_frag_detonations.into_iter().chain(grenade_events.detonations) {
                match det.kind {
                    GrenadeKind::Frag => {
                        self.sounds.push(SoundCue::FragExplode { pos: det.pos });
                        if self.dev_overlay.show_sound_waves {
                            spawn_sound_wave(
                                &mut self.sound_waves,
                                None,
                                SoundEvent::new(None, det.pos, SoundKind::Explosion),
                            );
                        }
                        burst(&mut self.sparks, det.pos, SparkKind::Dust, 18);
                        burst(
                            &mut self.sparks,
                            det.pos - Vec2::Y * 4.0,
                            SparkKind::Enemy,
                            10,
                        );
                        let bal = crate::balance::combat_balance();
                        let targets: Vec<_> =
                            self.targets().map(|t| (t.id, t.pos, t.radius)).collect();
                        for (id, tpos, tradius) in targets {
                            let d = tpos.distance(det.pos);
                            if d <= bal.frag_radius + tradius {
                                let frac = (1.0 - d / bal.frag_radius).clamp(0.0, 1.0);
                                let dmg = bal.frag_min_damage
                                    + (bal.frag_max_damage - bal.frag_min_damage) * frac;
                                let units = (dmg
                                    * f32::from(crate::weapon::HEALTH_UNITS_PER_POINT))
                                .round() as u32;
                                let recoil = (tpos - det.pos).normalize_or_zero() * 8.0;
                                push_hit(id, units, recoil, true);
                            }
                        }
                        let distance = self.player.pos.distance(det.pos);
                        if active
                            && self.map == Map::Combat
                            && distance <= bal.frag_radius + PLAYER_RADIUS
                            && damage_points(
                                &mut self.player,
                                &mut self.sparks,
                                self.time,
                                bal.frag_min_damage
                                    + (bal.frag_max_damage - bal.frag_min_damage)
                                        * (1. - distance / bal.frag_radius).clamp(0., 1.),
                                true,
                            )
                        {
                            self.last_hit_from = Some((det.pos, self.time));
                            self.sounds.push(SoundCue::PlayerHurt);
                        }
                    }
                    GrenadeKind::Smoke => {
                        self.sounds.push(SoundCue::SmokeDeploy { pos: det.pos });
                        if self.dev_overlay.show_sound_waves {
                            spawn_sound_wave(
                                &mut self.sound_waves,
                                None,
                                SoundEvent::new(None, det.pos, SoundKind::Grenade),
                            );
                        }
                    }
                    GrenadeKind::Incendiary => {
                        self.sounds.push(SoundCue::FireIgnite { pos: det.pos });
                        if self.dev_overlay.show_sound_waves {
                            spawn_sound_wave(
                                &mut self.sound_waves,
                                None,
                                SoundEvent::new(None, det.pos, SoundKind::Grenade),
                            );
                        }
                    }
                }
            }

            // Active floor fire contact & lingering burn on discrete intervals.
            for (idx, enemy) in self.enemies.iter_mut().enumerate() {
                if enemy.age < ENEMY_SPAWN_TIME {
                    continue;
                }
                let in_fire = self.grenades.point_in_fire(enemy.pos, enemy.radius()).is_some();
                let (units, _) = enemy.burn.step_fire_damage(dt, in_fire, None);
                if units > 0 {
                    push_hit(TargetId::Enemy(idx), units, Vec2::ZERO, false);
                }
            }
            if let Some(range) = &mut self.training {
                for (idx, target) in range.targets.iter_mut().enumerate() {
                    if target.knocked_at.is_none() {
                        let in_fire = self.grenades.point_in_fire(target.pos, TARGET_RADIUS).is_some();
                        let (units, _) = target.burn.step_fire_damage(dt, in_fire, None);
                        if units > 0 {
                            push_hit(TargetId::Training(idx), units, Vec2::ZERO, false);
                        }
                    }
                }
            }
            if active && self.map == Map::Combat {
                let in_fire = self.player.height <= 8.0
                    && self.grenades.point_in_fire(self.player.pos, PLAYER_RADIUS).is_some();
                let (punits, _) = self.player.burn.step_fire_damage(dt, in_fire, None);
                if punits > 0 {
                    self.player.interrupt_ads();
                    if damage_points(
                        &mut self.player,
                        &mut self.sparks,
                        self.time,
                        punits as f32 / f32::from(crate::weapon::HEALTH_UNITS_PER_POINT),
                        false,
                    ) {
                        self.sounds.push(SoundCue::PlayerHurt);
                    }
                }
            }

            grenade_hits.sort_by_key(|h| std::cmp::Reverse(h.0));
            for (id, units, recoil, heavy) in grenade_hits {
                let (pos, dealt) =
                    self.apply_target_damage(id, units, recoil, heavy, DamageSource::Throwable);
                if dealt > 0 {
                    self.push_damage_popup(pos, dealt as u16);
                }
            }
        }

        self.advance_sparks(dt);

        if active {
            let now_in_smoke = self.active_grenades().point_in_smoke(self.player.pos);
            let blind_dur = crate::balance::combat_balance().smoke_blind_duration;
            self.player.in_smoke = now_in_smoke;
            if now_in_smoke {
                self.player.smoke_blind = blind_dur;
            } else if self.player.smoke_blind > 0.0 {
                self.player.smoke_blind = (self.player.smoke_blind - dt).max(0.0);
            }
        } else {
            self.player.in_smoke = false;
            self.player.smoke_blind = 0.0;
        }
        if refresh_fog_now {
            self.refresh_fog();
        }
        let target_veil = (self.observer_smoke_blind_fraction() / 0.45).clamp(0.0, 1.0);
        let max_step = dt / 0.28;
        if target_veil > self.smoke_veil {
            self.smoke_veil = (self.smoke_veil + max_step).min(target_veil);
        } else {
            self.smoke_veil = (self.smoke_veil - max_step).max(target_veil);
        }

        // Resolve contact, projectiles and fire before healing. A lethal hit
        // cannot be rescued by the fractional recovery of the same tick.
        if self.map == Map::Combat && self.is_player_regenerating() {
            let bal = crate::balance::combat_balance();
            let active_dt =
                (self.time - self.player.last_hurt_time - bal.regen_delay).clamp(0., dt);
            let hp = self.player_health_ratio() * bal.max_hp;
            let healed = (hp + bal.regen_rate * active_dt).min(bal.regen_limit());
            set_hearts(
                &mut self.player,
                healed / bal.max_hp * f32::from(MAX_HEALTH),
            );
        }

        if let (Map::Skirmish(setup), Some(b)) = (self.map, &self.battle) {
            if b.is_finished() {
                let won = match b.winning_team() {
                    Some(wt) => setup.human().is_none_or(|h| b.team_of(h) == wt),
                    None => setup.human().is_none(),
                };
                self.phase = if won { Phase::Won } else { Phase::Lost };
            }
        } else if self.player.health == 0 {
            self.phase = Phase::Lost;
            self.sounds.push(SoundCue::Defeat);
        } else if self.map == Map::Combat
            && self.phase == Phase::Fighting
            && self.enemies.is_empty()
        {
            self.bolts.clear();
            if self.wave == WAVES {
                self.phase = Phase::Won;
                self.sounds.push(SoundCue::Victory);
            } else {
                self.wave += 1;
                self.countdown = 2.3;
                self.phase = Phase::Incoming;
                self.wave_announced = false;
                let bonus = f32::from(self.player.health) - self.player.heart_debt + 1.;
                set_hearts(&mut self.player, bonus);
                let prev_active = self.player.loadout.active;
                if self.player.loadout.slots.iter().any(|s| s.is_none())
                    || self.player.loadout.has_throwable(GrenadeKind::Frag)
                {
                    let _ = self
                        .player
                        .loadout
                        .pickup(SlotEntry::throwable(GrenadeKind::Frag, 1));
                    self.player.loadout.active = prev_active.min(COMBAT_SLOTS - 1);
                    if self.player.loadout.slot(self.player.loadout.active).is_none() {
                        self.player.loadout.toggle_slot();
                    }
                    self.player.apply_active_slot(false);
                }
                self.sounds.push(SoundCue::WaveClear);
            }
        }
        let ratio = self.player_health_ratio();
        if ratio < self.health_trail {
            if self.health_trail_hold > 0.0 {
                self.health_trail_hold = (self.health_trail_hold - dt).max(0.0);
            } else {
                self.health_trail = (self.health_trail - dt * 0.65).max(ratio);
            }
        } else {
            self.health_trail = ratio;
            self.health_trail_hold = 0.22;
        }
    }

    fn sync_deep_water_weapon(&mut self) {
        let in_deep = self
            .battle
            .as_ref()
            .is_some_and(|b| !self.player.on_deck && b.board.deep(self.player.pos));
        if in_deep && self.player.height <= 0. {
            if self.player.loadout.active != SLOT_SIDEARM {
                self.player.pre_water_slot = Some(self.player.loadout.active);
                self.player.save_active_ammo();
                self.player.loadout.active = SLOT_SIDEARM;
                self.player.apply_active_slot(false);
                self.player.grenade_hand.reset();
                if let Some(b) = &mut self.battle {
                    b.sync_human_loadout(self.player.loadout);
                }
            }
        } else if !in_deep
            && let Some(prev) = self.player.pre_water_slot.take()
            && self.player.loadout.active == SLOT_SIDEARM
            && prev != SLOT_SIDEARM
            && self.player.loadout.slot(prev).is_some()
        {
            self.player.save_active_ammo();
            self.player.loadout.active = prev;
            self.player.apply_active_slot(false);
            self.player.grenade_hand.reset();
            self.player.start_switch();
            if let Some(b) = &mut self.battle {
                b.sync_human_loadout(self.player.loadout);
            }
            if let Some(w) = self.player.weapon {
                self.sounds.push(SoundCue::Equip(w));
            }
        }
    }

    fn update_player(&mut self, dt: f32, controls: Controls) -> Option<Attack> {
        let map = self.live_map();
        let _spread = self.spread_scope(false);
        self.sync_deep_water_weapon();
        let attack = Self::step_human(
            self.drill().is_some_and(|d| d.ammo),
            map,
            &mut self.player,
            &self.spear_location,
            &self.dagger_location,
            &mut self.carbine_effects,
            &mut self.sounds,
            &mut self.sparks,
            dt,
            controls,
        );
        self.sync_deep_water_weapon();
        attack
    }

    // The embedded game and each remote human run this once per simulation step.
    // Slot ownership, reconciliation and the resolution of attacks belong to the world.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_human(
        unlimited: bool,
        map: Map,
        player: &mut Player,
        spear_location: &ThrowLocation,
        dagger_location: &ThrowLocation,
        carbine_effects: &mut CarbineEffects,
        sounds: &mut Vec<SoundCue>,
        sparks: &mut Vec<Spark>,
        dt: f32,
        controls: Controls,
    ) -> Option<Attack> {
        if let Some(kind) = controls
            .equip
            .filter(|&kind| map == Map::Combat && Some(kind) != player.weapon)
        {
            player.save_active_ammo();
            let target_slot = if crate::grenade::is_sidearm_weapon(kind) {
                SLOT_SIDEARM
            } else if player.loadout.active <= SLOT_PRIMARY_2 {
                player.loadout.active
            } else {
                SLOT_PRIMARY_1
            };
            player.loadout.slots[target_slot] = Some(SlotEntry::weapon(kind));
            player.loadout.active = target_slot;
            player.equip(kind);
            player.save_active_ammo();
            sounds.push(SoundCue::Equip(kind));
        }
        player.invulnerable = (player.invulnerable - dt).max(0.0);

        let burning = player.burn.is_burning();
        if burning {
            player.carbine.cancel_reload();
            player.shotgun.cancel_reload();
            player.crossbow.cancel_reload();
        }
        let in_shallow = !player.on_deck && matches!(&map, Map::Skirmish(s) if s.board.shallow(player.pos));
        let effective_run = controls.run && !in_shallow;
        player.refresh_kit();
        let (pre_speed, _) = player.movement_speed(effective_run, controls.movement);
        let (jumped, landed) =
            player.step_vertical(map, controls.jump, controls.movement * pre_speed, dt);
        if jumped {
            sounds.push(SoundCue::Jump);
        }
        let airborne = player.height > 0.0;
        let carbine_request = player.weapon.is_some_and(WeaponKind::magazine_fed)
            && controls.charge
            && !player.burn.is_burning()
            && player.carbine.reload_progress().is_none();
        let shotgun_request = player.weapon == Some(WeaponKind::Shotgun)
            && controls.charge
            && !player.burn.is_burning()
            && !player.shotgun.loading();
        let crossbow_request = player.weapon == Some(WeaponKind::Crossbow)
            && controls.charge
            && !player.burn.is_burning()
            && player.crossbow.reload_progress().is_none();

        let carbine_time = (player.carbine.settings[Field::AimTime]).max(0.05);
        let shotgun_time = (player.shotgun.settings[Field::AimTime]).max(0.05);
        let crossbow_time = (player.crossbow.settings[Field::AimTime]).max(0.05);
        let was_aiming = player.carbine.is_aiming();
        player
            .carbine
            .aim
            .advance(dt, carbine_request, airborne, carbine_time);
        player
            .shotgun
            .aim
            .advance(dt, shotgun_request, airborne, shotgun_time);
        player
            .crossbow
            .aim
            .advance(dt, crossbow_request, airborne, crossbow_time);
        let (speed, running) = player.movement_speed(effective_run, controls.movement);
        let step = player.move_intent(map, controls.movement * speed, dt);
        let mut controls = controls;
        if burning {
            controls.reload = false;
        }
        let deep_grounded =
            !player.on_deck && player.height <= 0. && matches!(&map, Map::Skirmish(s) if s.board.deep(player.pos));
        player.diving = deep_grounded && controls.dive;
        player.oxygen = (player.oxygen + if player.diving { -dt / 12. } else { dt / 5. }).clamp(0., 1.);
        if deep_grounded {
            player.height = 0.;
            player.vertical_speed = 0.;
            player.air_velocity = Vec2::ZERO;
            player.vault_glide = 0.;
        }
        if player.diving
            || (deep_grounded && !player.weapon.is_some_and(crate::grenade::is_sidearm_weapon))
        {
            controls.attack = false;
            controls.attack_pressed = false;
            controls.charge = false;
            player.carbine.fire_control.cancel_burst();
            player.shotgun.fire_control.cancel_burst();
            player.crossbow.fire_control.cancel_burst();
        }
        let moving = step.length_squared() > 0.0001;

        let inv_before = (map != Map::Combat)
            .then(|| player.sync_inventory_reserve())
            .flatten();
        if unlimited {
            player.carbine.reserve = None;
            player.shotgun.reserve = None;
            player.crossbow.reserve = None;
        }
        let active_cal = inv_before.map(|(cal, _)| cal);

        player.carbine.aim.set_movement(moving, running);
        let carbine_step = player.carbine.advance(dt);
        player.shotgun.aim.set_movement(moving, running);
        let shotgun_cue = player.shotgun.advance(dt);

        if let Some((cal, before)) = inv_before {
            let after = if player.weapon.is_some_and(WeaponKind::magazine_fed) {
                player.carbine.reserve.unwrap_or(before)
            } else if player.weapon == Some(WeaponKind::Shotgun) {
                player.shotgun.reserve.unwrap_or(before)
            } else {
                before
            };
            let consumed = before.saturating_sub(after);
            if consumed > 0 {
                player.inventory.consume_ammo(cal, consumed);
            }
        }
        if player.weapon.is_some_and(WeaponKind::magazine_fed)
            && !was_aiming
            && player.carbine.is_aiming()
            && player.carbine.reload_progress().is_none()
        {
            sounds.push(SoundCue::CarbineAim);
        }
        if carbine_step.recoil != Vec2::ZERO {
            player.pos = map.move_body(
                player.pos,
                carbine_step.recoil,
                PLAYER_RADIUS,
                player.height,
            );
        }
        player.remember_floor(map);
        if landed {
            burst(sparks, player.pos, SparkKind::Dust, 9);
            sounds.push(SoundCue::Land);
        }
        let facing_x = if player.facing_left { -1.0 } else { 1.0 };
        let backpedaling = moving && step.x * facing_x < -0.05;
        match player.animation.advance_with_motion(
            dt,
            moving,
            running,
            player.height > 0.0,
            backpedaling,
        ) {
            Some(Footstep::Run) => {
                burst(
                    sparks,
                    player.pos - step.normalize_or_zero() * 5.0,
                    SparkKind::Dust,
                    2,
                );
                sounds.push(SoundCue::Footstep { running: true });
            }
            Some(Footstep::Walk) => {
                sounds.push(SoundCue::Footstep { running: false });
            }
            None => {}
        }

        let attack = match player.weapon {
            Some(kind @ (WeaponKind::Dagger | WeaponKind::Saber)) if kind == WeaponKind::Saber || matches!(*dagger_location, ThrowLocation::Carried) => {
                let profile = player.profiles.melee(kind);
                let previous = player.dagger_throw.charge_fraction();
                if let Some(attack) = player.dagger_throw.advance_throw(
                    dt,
                    controls.attack_pressed,
                    controls.charge,
                    profile,
                    DAGGER_TIP_FROM_GRIP,
                ) {
                    player.dagger = Dagger::default();
                    charge_sounds(sounds, previous, player.dagger_throw.charge_fraction());
                    attack
                } else if profile.enabled(Module::Thrust) {
                    let was_thrusting = player.dagger.is_thrusting();
                    let hit = player.dagger.advance_blade(
                        dt * 100.0 / profile.value(MeleeField::ThrustTime),
                        controls.attack,
                        kind == WeaponKind::Saber,
                    );
                    if !was_thrusting && (hit || player.dagger.is_thrusting()) {
                        sounds.push(SoundCue::DaggerSwing);
                    }
                    hit.then(|| Attack::Thrust(profile.thrust()))
                } else {
                    None
                }
            }
            Some(WeaponKind::Spear) if matches!(*spear_location, ThrowLocation::Carried) => {
                let was_braced = player.spear.is_braced();
                let prev_charge = player.spear.charge_fraction();
                let was_thrusting = player.spear.is_thrusting();
                let atk = player.spear.advance_configured(
                    dt,
                    controls.attack,
                    controls.attack_pressed,
                    controls.charge,
                    player.profiles.spear,
                );
                if !was_thrusting && player.spear.is_thrusting() {
                    sounds.push(SoundCue::SpearThrust);
                }
                if !was_braced && player.spear.is_braced() {
                    sounds.push(SoundCue::SpearBrace);
                }
                charge_sounds(sounds, prev_charge, player.spear.charge_fraction());
                atk
            }
            _ => None,
        };

        let turn_scale = if running && player.spear.is_braced() {
            player.profiles.spear.value(MeleeField::Turn) / 100.0
        } else {
            1.0
        };
        player.aim_input(controls, dt, turn_scale);
        if player.weapon == Some(WeaponKind::Crossbow) {
            if controls.cycle_fire_mode
                && player.crossbow.fire_control.cycle(player.crossbow.settings)
            {
                sounds.push(SoundCue::ModeSelector);
            }
            player.crossbow.aim.set_movement(moving, running);
            let cb_before = player.crossbow.reserve;
            let (fired_dir, cb_sounds) = player.crossbow.advance(
                dt,
                player.aim,
                controls.attack,
                controls.attack_pressed,
                controls.reload,
            );
            if burning {
                player.crossbow.cancel_reload();
            }
            if let Some(cal) = active_cal
                && let (Some(b), Some(a)) = (cb_before, player.crossbow.reserve)
                && b > a
            {
                player.inventory.consume_ammo(cal, b - a);
            }
            for cs in cb_sounds {
                sounds.push(match cs {
                    CrossbowSound::Fire => SoundCue::CrossbowFire,
                    CrossbowSound::Draw => SoundCue::CrossbowDraw,
                    CrossbowSound::Latch => SoundCue::CrossbowLatch,
                    CrossbowSound::DryFire => SoundCue::CarbineDryFire,
                });
            }
            return fired_dir.map(Attack::FireCrossbow);
        }
        if player.weapon.is_some_and(WeaponKind::magazine_fed) {
            if controls.cycle_fire_mode
                && player.carbine.fire_control.cycle(player.carbine.settings)
            {
                sounds.push(SoundCue::ModeSelector);
            }
            for _ in 0..carbine_step.rounds_inserted {
                sounds.push(SoundCue::SniperRoundLoad);
            }
            if carbine_step.bolt_open {
                carbine_effects.sounds.push(CarbineSound::BoltOpen);
            }
            if carbine_step.bolt_close {
                carbine_effects.sounds.push(CarbineSound::BoltClose);
            }
            if carbine_step.magazine_released {
                let kind = player.weapon.unwrap();
                let kit = player.loadout.active_attachments();
                let pose = player.weapon_pose(kind);
                let grip = carbine::aligned_grip(
                    player.render_grip_origin(), player.skin, player.facing_left, kind, kit, pose,
                );
                carbine_effects.drop_magazine(
                    kind,
                    kit,
                    grip,
                    pose,
                    player.facing_left,
                    GRIP_HEIGHT + player.height,
                );
            }
            if carbine_step.magazine_inserting {
                carbine_effects.sounds.push(CarbineSound::MagazineInsert);
            }
            if carbine_step.magazine_seated {
                carbine_effects.sounds.push(CarbineSound::MagazineSeat);
            }
            if !burning
                && (carbine_step.queued_reload_started
                    || (controls.reload && player.carbine.start_reload()))
            {
                carbine_effects.sounds.push(CarbineSound::ReloadStart);
            }
            if controls.attack_pressed
                && player.carbine.fire_control.mode().is_some()
                && player.carbine.rounds() == 0
                && player.carbine.reload_progress().is_none()
            {
                sounds.push(SoundCue::CarbineDryFire);
            }
            if player
                .carbine
                .fire_control
                .wants_shot(controls.attack, controls.attack_pressed)
            {
                return player.carbine.fire(player.aim).map(Attack::FireCarbine);
            }
        }
        if player.weapon == Some(WeaponKind::Shotgun) {
            if controls.cycle_fire_mode
                && player.shotgun.fire_control.cycle(player.shotgun.settings)
            {
                sounds.push(SoundCue::ModeSelector);
            }
            if let Some(cue) = shotgun_cue {
                sounds.push(match cue {
                    shotgun::Cue::Pump => SoundCue::ShotgunPump,
                    shotgun::Cue::ShellLoaded => SoundCue::ShotgunShellLoad,
                });
            }
            if !burning && controls.reload {
                player.shotgun.start_reload();
            }
            if player
                .shotgun
                .fire_control
                .wants_shot(controls.attack, controls.attack_pressed)
            {
                if let Some(baseline) = player.shotgun.fire(player.aim) {
                    return Some(Attack::FireShotgun(baseline));
                }
                if controls.attack_pressed
                    && player.shotgun.rounds == 0
                    && !player.shotgun.cycling()
                    && !player.shotgun.loading()
                {
                    sounds.push(SoundCue::ShotgunDryFire);
                }
            }
        }
        attack
    }

    fn targets(&self) -> impl Iterator<Item = Damageable> + '_ {
        self.targets_filtered(false)
    }

    fn targets_filtered(&self, include_allies: bool) -> impl Iterator<Item = Damageable> + '_ {
        let enemies = self
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, enemy)| enemy.age >= ENEMY_SPAWN_TIME)
            .map(|(index, enemy)| Damageable {
                id: TargetId::Enemy(index),
                pos: enemy.pos,
                previous_pos: enemy.previous_pos,
                radius: enemy.radius(),
                contour: None,
            });
        enemies
            .chain(
                self.training
                    .iter()
                    .flat_map(|range| range.targets.iter())
                    .chain(self.drill().into_iter().flat_map(|d| d.plates.iter()))
                    .enumerate()
                    .filter(|(_, target)| target.knocked_at.is_none())
                    .map(|(index, target)| Damageable {
                        id: TargetId::Training(index),
                        pos: target.pos,
                        previous_pos: target.previous_pos,
                        radius: TARGET_RADIUS,
                        contour: None,
                    }),
            )
            .chain({
                let human_slot = if let Map::Skirmish(setup) = self.map {
                    setup.human()
                } else {
                    None
                };
                self.battle.iter().flat_map(move |b| b.human_targets(human_slot, include_allies))
            })
    }

    fn spread_scope(&self, muzzle: bool) -> Option<crate::gun_settings::SpreadScope> {
        let Map::Skirmish(setup) = self.map else { return None };
        Some(crate::gun_settings::spread_scope(setup.seed, setup.human()?, self.launch_id + 1, muzzle))
    }

    fn fire_crossbow(&mut self, direction: Vec2) {
        let _spread = self.spread_scope(true);
        self.launch_id += 1;
        let p = &self.player;
        if p.crossbow.settings[Field::Flash] > 0. {
            self.carbine_effects.flash_only(
                &p.muzzle(WeaponKind::Crossbow)
                    .with_flash(p.crossbow.settings[Field::Flash]),
            );
        }
        self.player.launch_bolts(self.live_map(), direction, |mut bolt| {
            bolt.launch = self.launch_id;
            self.crossbow_bolts.push(bolt)
        });
    }

    fn advance_crossbow_bolts(&mut self, dt: f32) {
        if dt <= 0.0 || self.crossbow_bolts.is_empty() {
            return;
        }
        let live_map = self.live_map();
        let mut bolts = std::mem::take(&mut self.crossbow_bolts);
        let mut volley = BoltVolley::default();
        bolts.retain_mut(|bolt| {
            volley.advance(
                bolt,
                bolt.settings,
                live_map,
                dt,
                self.targets_filtered(true),
            )
        });
        self.crossbow_bolts = bolts;

        for (id, hit_pos, dir, dmg, push, launch) in volley.hits {
            if let Some(d) = self.drill_mut() {
                d.shot = launch;
            }
            let (pos, dealt) =
                self.apply_target_damage(id, dmg, dir * (3.5 + push), true, DamageSource::Bolt);
            if dealt > 0 {
                self.projectile_impact(id, dir * push);
            }
            if let Some(d) = self.drill_mut() {
                d.shot = 0;
            }
            self.sounds.push(SoundCue::BoltImpact { pos: hit_pos });
            if dealt > 0 {
                self.push_damage_popup(pos, dealt as u16);
            }
        }
        for (tile, dmg) in volley.wood_hits {
            self.damage_skirmish_obstacle(tile, dmg);
        }
        for pos in volley.wall_hits {
            burst(&mut self.sparks, pos - Vec2::Y * 4.0, SparkKind::Dust, 4);
            self.sounds.push(SoundCue::BoltImpact { pos });
        }
    }

    fn fire_carbine(&mut self, baseline: Vec2) {
        let _spread = self.spread_scope(true);
        self.launch_id += 1;
        self.start_flight();
        self.player.launch_magazine(self.launch_id, |pellet, shot| {
            self.pellets.push(pellet);
            if let Some(shot) = shot { self.carbine_effects.spawn(shot); }
        }, baseline);
    }

    fn start_flight(&mut self) {
        let id = self.launch_id;
        if let Some(d) = self.drill_mut().filter(|d| d.room == 1) {
            d.flight = facility::Flight { id, pending: true, ..Default::default() };
        }
    }
    fn fire_shotgun(&mut self, baseline: Vec2) {
        let _spread = self.spread_scope(true);
        self.launch_id += 1;
        let live_map = self.live_map();
        let height = GRIP_HEIGHT + self.player.height;
        let _settings = self.player.shotgun.settings;
        let (_, muzzle, len, _, _) = self.player.shell_origin(live_map);
        let contact = if len > 0.01 {
            self.targets_filtered(true).filter_map(|t| round_contact(self.player.pos, muzzle,
                height, t.previous_pos, t.pos, t.radius, t.contour)).min_by(f32::total_cmp)
        } else { None };
        let (shot, blocked_point, blocked_tile) = self.player.launch_shell(
            live_map, self.launch_id, baseline, contact, |p| self.pellets.push(p));
        if let Some(hit_pt) = blocked_point {
            if let (Some(t), Some(b)) = (blocked_tile, &mut self.battle) {
                b.shatter(t, b.time);
            }
            if let Some(tile) = blocked_tile
                && let Map::Skirmish(setup) = live_map
                && setup
                    .board
                    .obstacle_accepts_damage(tile, crate::editor::board::ObstacleDamageKind::Gun)
            {
                let max_hp = setup.board.obstacle_max_hp(tile);
                let dmg = WeaponKind::Shotgun.obstacle_hit_units(max_hp, 1.0);
                if dmg > 0 {
                    self.damage_skirmish_obstacle(tile, dmg);
                }
            }
            let blast_cue = if shot.suppressed {
                SoundCue::SuppressedShotgunBlast
            } else {
                SoundCue::ShotgunBlast
            };
            self.sounds.push(blast_cue);
            self.sounds.push(SoundCue::BulletWallHit { pos: hit_pt });
        } else {
            self.start_flight();
            self.sounds.push(if shot.suppressed {
                SoundCue::SuppressedShotgunBlast
            } else {
                SoundCue::ShotgunBlast
            });
        }
        self.carbine_effects.spawn_muzzle(&shot);
    }

    fn projectile_impact(&mut self, id: TargetId, push: Vec2) {
        if let TargetId::Fighter(i) = id
            && let Some(b) = &mut self.battle
        {
            b.projectile_impact(i, push);
        }
    }
    fn advance_pellets(&mut self, dt: f32) {
        if dt <= 0.0 || self.pellets.is_empty() {
            return;
        }
        let live_map = self.live_map();
        let mut pellets = std::mem::take(&mut self.pellets);
        let mut volley = RoundVolley::default();
        let mut tracers = std::mem::take(&mut self.tracers);
        pellets.retain_mut(|pellet| {
            let flying = volley.advance(pellet, live_map, dt, self.targets_filtered(true), |line| tracers.push(line));
            if !flying && let Some(d) = self.drill_mut()
                && d.flight.id == pellet.launch && d.flight.raw == 0 {
                d.flight.distance = pellet.distance;
            }
            flying
        });
        self.tracers = tracers;
        self.pellets = pellets;
        for group in volley.groups() {
            let (id, _, direction, _, _, launch, _) = group[0];
            if let Some(d) = self.drill_mut() {
                d.shot = launch;
            }
            let shotgun = group.iter().any(|hit| hit.3 == Gun::Shotgun);
            let mut remaining = self.apply_target_damage(
                id,
                group.iter().map(|hit| u32::from(hit.1)).sum(),
                direction * if shotgun { 4.0 } else { 2.0 }
                    + group.iter().map(|h| h.2 * h.4).sum::<Vec2>(),
                shotgun && group.len() >= 3,
                DamageSource::Bullet,
            );
            if remaining.1 > 0 {
                self.projectile_impact(id, group.iter().map(|h| h.2 * h.4).sum());
            }
            if let Some(d) = self.drill_mut() {
                d.shot = 0;
            }
            if let Some(d) = self.drill_mut()
                && id == TargetId::Fighter(1) && d.flight.id == launch {
                d.flight.raw += group.iter().map(|h| u32::from(h.1)).sum::<u32>();
                d.flight.hp += remaining.1;
                d.flight.distance = group[0].6;
            }
            for &(_, damage, _, _, _, _, _) in group {
                let amount = remaining.1.min(u32::from(damage));
                if amount == 0 {
                    break;
                }
                remaining.1 -= amount;
                self.push_damage_popup(remaining.0, amount as u16);
            }
        }
        if let Some(b) = &mut self.battle {
            for t in volley.panes {
                b.shatter(t, b.time);
            }
        }
        for (tile, damage) in volley.wood_hits {
            self.damage_skirmish_obstacle(tile, damage);
        }
        if let Some(b) = self.battle.as_mut() && let Some(d) = b.facility.as_mut() {
            d.flight.pending = self.pellets.iter().any(|p| p.launch == d.flight.id);
        }
        if let Some(pos) = volley.wall_hit {
            self.sounds.push(SoundCue::BulletWallHit { pos });
        }
    }

    pub(crate) fn advance_sparks(&mut self,dt:f32) {
        for spark in &mut self.sparks {
            spark.life -= dt;
            spark.pos += spark.velocity * dt;
            spark.velocity *= 1.0 - dt * 3.0;
        }
        self.sparks.retain(|spark| spark.life > 0.0);
    }

    fn damage_skirmish_obstacle(&mut self, tile: IVec2, damage: u32) {
        let Some(b) = &mut self.battle else {
            return;
        };
        let (hit, destroyed) = b.projectile_damage(tile, damage);
        if !hit {
            return;
        }
        let pos = crate::editor::board::center(tile);
        self.push_damage_popup(pos, damage.min(u32::from(u16::MAX)) as u16);
        burst(
            &mut self.sparks,
            pos - Vec2::Y * 6.0,
            SparkKind::Dust,
            if destroyed { 14 } else { 5 },
        );
    }

    fn thrust(&mut self, hit: MeleeHit, aim: Vec2) {
        let live_map = self.live_map();
        let origin = self.player.pos;
        let height = GRIP_HEIGHT + self.player.height;
        if self.player.weapon == Some(WeaponKind::Saber) {
            let targets: Vec<_> = self
                .targets()
                .filter(|t| {
                    crate::weapon::slash_hits(live_map, origin, aim, height, hit.reach, t.pos)
                })
                .collect();
            let tiles = crate::weapon::slash_tiles(live_map, origin, aim, height, hit.reach);
            for t in targets {
                let push = (t.pos - origin).normalize_or_zero() * hit.recoil;
                self.hit_target(
                    t.id,
                    health_units(hit.damage),
                    push,
                    false,
                    DamageSource::Melee,
                );
                if let TargetId::Fighter(i) = t.id
                    && let Some(b) = &mut self.battle
                {
                    b.slash_push(i, push);
                }
            }
            for tile in tiles {
                if let Map::Skirmish(setup) = live_map
                    && setup
                        .board
                        .obstacle_accepts_damage(tile, crate::editor::board::ObstacleDamageKind::Melee)
                {
                    let max_hp = setup.board.obstacle_max_hp(tile);
                    let dmg = WeaponKind::Saber.obstacle_hit_units(max_hp, 1.0);
                    self.damage_skirmish_obstacle(tile, dmg);
                }
            }
            return;
        }
        let target = self
            .targets_filtered(crate::balance::combat_balance().friendly_melee > 0.)
            .filter_map(|target| {
                thrust_hit_distance(
                    live_map,
                    hit,
                    origin,
                    aim,
                    height,
                    target.pos,
                    target.radius,
                )
                .map(|distance| (target.id, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = target {
            self.hit_target(
                id,
                health_units(hit.damage),
                aim * hit.recoil,
                false,
                DamageSource::Melee,
            );
            return;
        }
        let steps = (hit.reach / 2.0).ceil().max(1.0) as usize;
        for step in 1..=steps {
            let point = origin + aim * (hit.reach * step as f32 / steps as f32);
            if let Some(tile) = live_map.blocked_projectile(point, hit.width, height) {
                if let Map::Skirmish(setup) = live_map
                    && setup
                        .board
                        .obstacle_accepts_damage(tile, crate::editor::board::ObstacleDamageKind::Melee)
                {
                    let max_hp = setup.board.obstacle_max_hp(tile);
                    let dmg = self
                        .player
                        .weapon
                        .unwrap_or(WeaponKind::Dagger)
                        .obstacle_hit_units(max_hp, 1.0);
                    self.damage_skirmish_obstacle(tile, dmg);
                    self.sounds.push(SoundCue::BulletWallHit {
                        pos: crate::editor::board::center(tile),
                    });
                }
                break;
            }
        }
    }

    fn hit_target(
        &mut self,
        id: TargetId,
        damage: u16,
        recoil: Vec2,
        heavy: bool,
        source: DamageSource,
    ) {
        let (position, dealt) =
            self.apply_target_damage(id, u32::from(damage), recoil, heavy, source);
        if dealt > 0 {
            self.push_damage_popup(position, dealt as u16);
        }
    }

    fn push_damage_popup(&mut self, position: Vec2, amount: u16) {
        self.damage_popups.push(make_damage_popup(position, amount));
    }

    pub(crate) fn confirm_hit(&mut self, kill: Option<(KillVictim, u32)>) -> SoundCue {
        self.trigger_hit_marker(kill.is_some());
        if let Some((victim, total)) = kill {
            self.trigger_kill_banner(victim, total);
            SoundCue::KillConfirm
        } else {
            SoundCue::HitConfirm
        }
    }

    #[cfg(feature = "client")]
    pub(crate) fn reset_kill_streak(&mut self) {
        self.kill_streak = 0;
    }

    fn trigger_hit_marker(&mut self, kill: bool) {
        if !kill && self.hit_marker.is_some_and(|m| m.kill && m.age < 0.14) {
            return;
        }
        self.hit_marker = Some(HitMarker {
            age: 0.0,
            ttl: if kill { 0.28 } else { 0.16 },
            kill,
        });
    }

    fn trigger_kill_banner(&mut self, victim: KillVictim, total_kills: u32) {
        if self.time - self.last_kill_time <= 6.0 {
            self.kill_streak += 1;
        } else {
            self.kill_streak = 1;
        }
        self.last_kill_time = self.time;
        self.kill_banner = Some(KillBanner {
            victim,
            total_kills,
            streak: self.kill_streak,
            age: 0.0,
            ttl: 2.6,
        });
    }

    fn apply_target_damage(
        &mut self,
        id: TargetId,
        damage: u32,
        recoil: Vec2,
        heavy: bool,
        source: DamageSource,
    ) -> (Vec2, u32) {
        let (position, dealt, killed, kill_info) = match id {
            TargetId::Enemy(index) => {
                let enemy = &mut self.enemies[index];
                let enemy_kind = enemy.kind;
                let position = enemy.pos;
                let dealt = damage.min(u32::from(enemy.health)) as u16;
                enemy.health -= dealt;
                let killed = enemy.health == 0;
                if killed {
                    self.enemies.remove(index);
                    self.defeated += 1;
                    self.sounds.push(SoundCue::EnemyDeath { pos: position });
                } else {
                    enemy.hit = 0.1;
                    let steps = (recoil.length() / 8.).ceil().max(1.) as usize;
                    for _ in 0..steps {
                        enemy.pos = self.map.move_body(
                            enemy.pos,
                            recoil / steps as f32,
                            enemy.radius(),
                            0.,
                        );
                    }
                    self.sounds.push(SoundCue::HitEnemy {
                        pos: position,
                        heavy,
                    });
                }
                (
                    position,
                    u32::from(dealt),
                    killed,
                    killed.then_some((KillVictim::Enemy(enemy_kind), self.defeated as u32)),
                )
            }
            TargetId::Fighter(index) => {
                let battle = self.battle.as_mut().unwrap();
                let dealt = battle.player_hit(index, damage, source);
                let pos = battle.fighters[index].as_ref().unwrap().pos;
                let killed = battle.fighters[index].as_ref().unwrap().hp == 0.;
                let total_kills = battle
                    .fighters
                    .iter()
                    .enumerate()
                    .find_map(|(i, slot)| {
                        slot.as_ref()
                            .filter(|hf| hf.slot.role == crate::editor::combat::Role::Human)
                            .map(|_| u32::from(battle.stats[i].eliminations))
                    })
                    .unwrap_or(1);
                if dealt > 0 {
                    self.sounds.push(if killed {
                        SoundCue::EnemyDeath { pos }
                    } else {
                        SoundCue::HitEnemy { pos, heavy }
                    });
                }
                (
                    pos,
                    dealt,
                    killed,
                    killed.then_some((KillVictim::Fighter(index), total_kills)),
                )
            }
            TargetId::Training(index) => {
                let (dealt, pos, moving) =
                    if let Some(d) = self.battle.as_mut().and_then(|b| b.facility.as_mut()) {
                        let plate = &mut d.plates[index];
                        let dealt = plate.hit(self.time, damage, recoil, source);
                        if dealt > 0 {
                            d.meter.recent.push_back((self.time, dealt));
                        }
                        (dealt, plate.pos, plate.track().is_some())
                    } else {
                        let range = self.training.as_mut().expect("training range exists");
                        let dealt = range.hit(index, self.time, damage, recoil, source);
                        (
                            dealt,
                            range.targets[index].pos,
                            range.targets[index].track().is_some(),
                        )
                    };
                self.sounds
                    .push(SoundCue::HitTrainingTarget { pos, moving, heavy });
                (pos, dealt, false, None)
            }
        };
        let impact = position - Vec2::Y * 8.0;
        if dealt > 0 {
            let cue = self.confirm_hit(kill_info);
            if !matches!(id, TargetId::Training(_)) {
                self.sounds.push(cue);
            }
            if killed {
                burst(&mut self.sparks, impact, SparkKind::Enemy, 15);
            } else {
                burst(&mut self.sparks, impact, SparkKind::Player, 7);
            }
        }
        (position, dealt)
    }

    fn update_braced_spear(&mut self, previous_tip: Vec2, dt: f32) {
        if !self.player.spear.is_braced() {
            return;
        }
        let profile = self.player.profiles.spear;
        let radius = profile.value(MeleeField::BraceWidth);
        let tip = self.player.pos + self.player.aim * profile.value(MeleeField::BraceReach);
        let height = GRIP_HEIGHT + self.player.height;
        let live_map = self.live_map();
        let hits: Vec<_> = self
            .targets()
            .filter_map(|target| {
                let (fraction, damage) = brace_contact_tuned(
                    previous_tip - target.previous_pos,
                    tip - target.pos,
                    target.radius + radius,
                    dt,
                    profile.value(MeleeField::MinContact),
                )?;
                let contact = previous_tip.lerp(tip, fraction);
                (live_map.contains_world(contact)
                    && weapon_path_clear(live_map, self.player.pos, contact, height, radius))
                .then_some((target.id, damage))
            })
            .collect();
        for (id, damage) in hits.into_iter().rev() {
            let recoil = self.player.aim * (7.0 + 2.0 * f32::from(damage));
            let damage = (f32::from(health_units(damage)) * profile.value(MeleeField::BraceDamage)
                / 100.0)
                .round() as u16;
            self.hit_target(id, damage, recoil, damage >= 300, DamageSource::Melee);
        }
    }

    #[cfg(test)]
    fn launch_spear(&mut self, power: ThrowPower) {
        self.launch_throw(WeaponKind::Spear, power);
    }

    fn launch_throw(&mut self, kind: WeaponKind, power: ThrowPower) {
        let (flight, cue) = self.player.prepare_throw(kind, power);
        self.sounds.push(cue);
        let spear = ThrowLocation::Flying(flight);
        if self.map == Map::Training {
            self.player.loadout.drop_active();
            self.player.apply_active_slot(false);
            self.training_throws.push(spear);
        } else if kind == WeaponKind::Dagger {
            self.dagger_location = spear;
        } else {
            self.spear_location = spear;
        }
    }

    pub fn pick_up_skirmish_item(&mut self) {
        if self.battle.as_ref().is_some_and(|b|b.local_in_air()) { return; }
        let Some(b) = &mut self.battle else { return };
        if let Some(slot) = b.inventory_owner() {
            if let Some(f) = b.fighters[slot].as_mut().filter(|f| f.hp > 0.) {
                f.pos = self.player.pos;
                f.facing = self.player.aim;
                f.diving = self.player.diving;
            }
            if let Some(pos) = b.toggle_boat(slot) {
                self.player.on_deck = b.vessel(slot).is_some();
                self.player.pos = pos;
                self.player.last_clear_pos = pos;
                self.player.diving = false;
                return;
            }
        }
        // The slot already owns this item. Recovery only makes it usable again,
        // even when another slot is selected or the backpack has no room.
        if self.player.loadout.thrown && b.recover_personal_throw().is_some() {

            self.player.loadout.thrown = false;
            return;
        }
        self.player.inventory.pickup_blocked_until = 0.;
        if let Some((at, picked_opt, _)) = b.take_nearest_human_interact() {

            if let Some(picked) = picked_opt {
                match picked {
                    crate::editor::combat::DropItem::Slot(entry)
                        if matches!(entry.item, SlotItem::Weapon(_)) =>
                    {
                        self.player.save_active_ammo();
                        let res = self.player.loadout.pickup(entry);
                        if res.picked_up {
                            self.player.grenade_hand.reset();
                            self.player.apply_active_slot(true);
                            self.player.sync_inventory_reserve();
                            b.sync_human_loadout(self.player.loadout);
                            if let Some(old) = res.displaced {
                                b.drop_displaced(
                                    self.player.pos,
                                    crate::editor::combat::DropItem::Slot(old),
                                );
                            }
                            self.spear_location = ThrowLocation::Carried;
                            self.dagger_location = ThrowLocation::Carried;
                            if let SlotItem::Weapon(w) = entry.item {
                                self.sounds.push(SoundCue::Equip(w));
                            }
                        } else {
                            b.refund_pickup(at, crate::editor::combat::DropItem::Slot(entry));
                        }
                    }
                    crate::editor::combat::DropItem::Backpack(kind)
                        if self.player.inventory.backpack.is_none() =>
                    {
                        self.inv_equip_backpack(kind);
                    }
                    other => {
                        self.receive_loot(InvItemKind::from_drop_item(other), at);
                    }
                }
            }
        }
    }

    fn pick_up_training_item(&mut self) {
        if let Some(idx) = self
            .training
            .as_ref()
            .and_then(|r| r.dropped_backpack_near(self.player.pos, self.player.height, self.time))
        {
            let dropped = self
                .training
                .as_mut()
                .unwrap()
                .dropped_backpacks
                .swap_remove(idx);
            if self.player.inventory.backpack.is_none() {
                self.inv_equip_backpack(dropped.kind);
                self.sounds.push(SoundCue::SpearPickup);
            } else if let Some(rem) = self
                .player
                .inventory
                .add_item(InvItemKind::Backpack(dropped.kind))
            {
                if let InvItemKind::Backpack(k) = rem {
                    self.training
                        .as_mut()
                        .unwrap()
                        .drop_backpack(k, dropped.pos, self.time);
                }
            } else {
                self.sounds.push(SoundCue::SpearPickup);
            }
            return;
        }
        if let Some(idx) = self
            .training
            .as_ref()
            .and_then(|r| r.dropped_armor_near(self.player.pos, self.player.height, self.time))
        {
            let dropped = self
                .training
                .as_mut()
                .unwrap()
                .dropped_armor
                .swap_remove(idx);
            if let Some(InvItemKind::Armor(vest)) = self
                .player
                .inventory
                .add_item(InvItemKind::Armor(dropped.armor))
            {
                self.training
                    .as_mut()
                    .unwrap()
                    .drop_armor(vest, dropped.pos, self.time);
            } else {
                self.sounds.push(SoundCue::SpearPickup);
            }
            return;
        }
        if let Some(idx) = self
            .training
            .as_ref()
            .and_then(|r| r.dropped_ammo_near(self.player.pos, self.player.height, self.time))
        {
            let dropped = self.training.as_mut().unwrap().dropped_ammo.swap_remove(idx);
            if let Some(InvItemKind::Ammo { caliber, count }) = self
                .player
                .inventory
                .add_item(InvItemKind::Ammo {
                    caliber: dropped.caliber,
                    count: dropped.count,
                })
            {
                self.training
                    .as_mut()
                    .unwrap()
                    .drop_ammo(caliber, count, dropped.pos, self.time);
            } else {
                self.sounds.push(SoundCue::SpearPickup);
            }
            return;
        }
        if let Some(idx) = self
            .training
            .as_ref()
            .and_then(|r| r.dropped_attachment_near(self.player.pos, self.player.height, self.time))
        {
            let dropped = self
                .training
                .as_mut()
                .unwrap()
                .dropped_attachments
                .swap_remove(idx);
            if let Some(InvItemKind::Attachment(kind)) = self
                .player
                .inventory
                .add_item(InvItemKind::Attachment(dropped.kind))
            {
                self.training
                    .as_mut()
                    .unwrap()
                    .drop_attachment(kind, dropped.pos, self.time);
            } else {
                self.sounds.push(SoundCue::SpearPickup);
            }
            return;
        }
        if let Some((_, cal)) = self
            .training
            .as_ref()
            .and_then(|r| r.ammo_rack_near(self.player.pos, self.player.height))
        {
            let _ = self.player.inventory.add_item(InvItemKind::Ammo {
                caliber: cal,
                count: cal.pickup_box_count(),
            });
            self.sounds.push(SoundCue::SpearPickup);
            return;
        }
        if let Some((_, kind)) = self
            .training
            .as_ref()
            .and_then(|r| {
                let p = self.player.pos;
                let h = self.player.height;
                let stand = r.attachment_stand_near(p, h)?;
                // An adjacent rack must not intercept pickup of a closer dropped gun.
                if r.pickup_near(p, h, self.time)
                    .is_some_and(|(at, _)| p.distance_squared(at) <= p.distance_squared(stand.0))
                {
                    return None;
                }
                Some(stand)
            })
        {
            let _ = self.player.inventory.add_item(InvItemKind::Attachment(kind));
            self.sounds.push(SoundCue::SpearPickup);
            return;
        }
        if let Some((_, kind)) = self
            .training
            .as_ref()
            .and_then(|r| r.backpack_stand_near(self.player.pos, self.player.height))
        {
            if self.player.inventory.backpack == Some(kind) {
                let _ = self.inv_take_backpack();
            } else {
                let _ = self.inv_equip_backpack(kind);
            }
            self.sounds.push(SoundCue::SpearPickup);
            return;
        }
        if let Some((_, lv)) = self
            .training
            .as_ref()
            .and_then(|r| r.armor_stand_near(self.player.pos, self.player.height))
        {
            let full = ArmorState::from_level(lv);
            if self
                .player
                .inventory
                .add_item(InvItemKind::Armor(full))
                .is_some()
            {
                self.player.armor = if self.player.armor == full {
                    ArmorState::NONE
                } else {
                    full
                };
            }
            self.sounds.push(SoundCue::SpearPickup);
            return;
        }
        let Some(range) = &mut self.training else {
            return;
        };
        let player = &mut self.player;
        let Some((at, pickup)) = range.pickup_near(player.pos, player.height, self.time) else {
            return;
        };
        let incoming = range.take_item(pickup, self.time);
        if let SlotItem::Throwable(gkind) = incoming.item {
            if let Some(rem) = player.inventory.add_item(InvItemKind::Throwable {
                kind: gkind,
                count: incoming.count.max(1),
            }) {
                if matches!(pickup, Pickup::Ground(_))
                    && let Some(entry) = rem.to_slot_entry()
                {
                    range.dropped.push(GroundWeapon {
                        entry,
                        pos: at,
                        direction: Vec2::X,
                        expires_at: self.time + WEAPON_RESET_TIME,
                    });
                }
            } else {
                self.sounds.push(SoundCue::SpearPickup);
            }
            return;
        }
        player.save_active_ammo();
        let res = player.loadout.pickup(incoming);
        if !res.picked_up {
            if matches!(pickup, Pickup::Ground(_)) {
                range.dropped.push(GroundWeapon {
                    entry: incoming,
                    pos: at,
                    direction: Vec2::X,
                    expires_at: self.time + WEAPON_RESET_TIME,
                });
            }
            return;
        }
        if let Some(displaced) = res.displaced {
            let away = (player.pos - at).try_normalize().unwrap_or(Vec2::X);
            let pos = self
                .map
                .clamp_to_floor(player.pos + away * 11.0, PLAYER_RADIUS);
            let pos = if self.map.blocked(pos, 2.0, 0.0) {
                player.pos
            } else {
                pos
            };
            range.dropped.push(GroundWeapon {
                entry: displaced,
                pos,
                direction: Vec2::X,
                expires_at: self.time + WEAPON_RESET_TIME,
            });
        }
        player.grenade_hand.reset();
        player.apply_active_slot(true);
        let cue = match incoming.item {
            SlotItem::Weapon(kind) => {
                if matches!(pickup, Pickup::Ground(_)) && kind == WeaponKind::Spear {
                    SoundCue::SpearPickup
                } else {
                    SoundCue::Equip(kind)
                }
            }
            SlotItem::Throwable(_) => SoundCue::SpearPickup,
        };
        self.sounds.push(cue);
    }

    fn consume_throwable(&mut self) {
        if !self.drill().is_some_and(|d| d.throws) {
            self.player.loadout.consume_active_throwable();
        }
    }

    pub fn select_combat_slot(&mut self, next_idx: usize) -> bool {
        if next_idx != SLOT_SIDEARM
            && self.player.height <= 0.
            && self.battle.as_ref().is_some_and(|b| !self.player.on_deck && b.board.deep(self.player.pos))
        {
            return false;
        }
        if self.battle.as_ref().is_none_or(|b| self.player.on_deck || !b.board.deep(self.player.pos)) {
            self.player.pre_water_slot = None;
        }
        let next_idx = next_idx.min(COMBAT_SLOTS - 1);
        if next_idx == self.player.loadout.active || self.player.loadout.slot(next_idx).is_none() {
            return false;
        }
        if let Some((live_kind, _)) = self.player.active_throwable()
            && let Some(live_fuse) = self.player.grenade_hand.cancel_or_live_fuse()
        {
            let drop_target = self.player.pos + self.player.aim * 20.0;
            self.consume_throwable();
            self.player.apply_active_slot(false);
            if let Some(b) = &mut self.battle {
                b.sync_human_loadout(self.player.loadout);
                b.throw_human_grenade(
                    live_kind,
                    self.player.pos,
                    drop_target,
                    Vec2::ZERO,
                    Some(live_fuse),
                );
            } else {
                self.grenades.spawn_throw_with_fuse(
                    None,
                    live_kind,
                    self.player.pos,
                    drop_target,
                    Vec2::ZERO,
                    Some(live_fuse),
                );
            }
            self.sounds.push(SoundCue::GrenadeThrow);
        } else {
            self.player.grenade_hand.reset();
        }
        self.player.save_active_ammo();
        if self.player.loadout.select_slot(next_idx) {
            self.player.start_switch();
            self.player.apply_active_slot(false);
            if let Some(w) = self.player.weapon {
                self.sounds.push(SoundCue::Equip(w));
            }
            if let Some(b) = &mut self.battle {
                b.sync_human_loadout(self.player.loadout);
            }
            return true;
        }
        false
    }

    pub fn vicinity_items(&self) -> Vec<VicinityEntry> {
        let mut out = Vec::new();
        if let Some(b) = &self.battle
            && let Some(hf) = b.human()
        {
            let max_sq = (crate::editor::combat::INTERACT_RADIUS * 1.45).powi(2);
            let mut entries: Vec<(f32, VicinityEntry)> = Vec::new();
            for cr in &b.crates {
                let d = hf.pos.distance_squared(cr.pos);
                if d <= max_sq {
                    entries.push((
                        d,
                        VicinityEntry {
                            reference: VicinityRef::SkirmishCrate(cr.id),
                            display: VicinityDisplay::Crate,
                        },
                    ));
                }
            }
            for dr in b.drops.iter().filter(|d| d.landing.is_none()) {
                let d = hf.pos.distance_squared(dr.pos);
                if hf.alive() && b.loot_reachable(hf.pos, dr.pos) && dr.id != u32::MAX {
                    entries.push((
                        d,
                        VicinityEntry {
                            reference: VicinityRef::SkirmishDrop(dr.id),
                            display: VicinityDisplay::Item(InvItemKind::from_drop_item(dr.item)),
                        },
                    ));
                }
            }
            entries.sort_by(|a, b| a.0.total_cmp(&b.0));
            out.extend(entries.into_iter().map(|(_, e)| e));
        } else if let Some(range) = &self.training {
            for v in range.nearby_vicinity(self.player.pos, self.player.height, self.time) {
                let entry = match v {
                    TrainingVicinity::GroundItem(i) => VicinityEntry {
                        reference: VicinityRef::TrainingGroundItem(i),
                        display: VicinityDisplay::Item(InvItemKind::from_slot_entry(
                            range.dropped[i].entry,
                        )),
                    },
                    TrainingVicinity::GroundArmor(i) => VicinityEntry {
                        reference: VicinityRef::TrainingGroundArmor(i),
                        display: VicinityDisplay::Item(InvItemKind::Armor(
                            range.dropped_armor[i].armor,
                        )),
                    },
                    TrainingVicinity::GroundBackpack(i) => VicinityEntry {
                        reference: VicinityRef::TrainingGroundBackpack(i),
                        display: VicinityDisplay::Item(InvItemKind::Backpack(
                            range.dropped_backpacks[i].kind,
                        )),
                    },
                    TrainingVicinity::GroundAmmo(i) => VicinityEntry {
                        reference: VicinityRef::TrainingGroundAmmo(i),
                        display: VicinityDisplay::Item(InvItemKind::Ammo {
                            caliber: range.dropped_ammo[i].caliber,
                            count: range.dropped_ammo[i].count,
                        }),
                    },
                    TrainingVicinity::GroundAttachment(i) => VicinityEntry {
                        reference: VicinityRef::TrainingGroundAttachment(i),
                        display: VicinityDisplay::Item(InvItemKind::Attachment(
                            range.dropped_attachments[i].kind,
                        )),
                    },
                    TrainingVicinity::Bench(i) => VicinityEntry {
                        reference: VicinityRef::TrainingBench(i),
                        display: VicinityDisplay::Item(InvItemKind::Weapon {
                            kind: range.benches[i].kind,
                            ammo: None,
                            attachments: crate::attachments::WeaponAttachments::new(),
                        }),
                    },
                    TrainingVicinity::Rack(i) => VicinityEntry {
                        reference: VicinityRef::TrainingRack(i),
                        display: VicinityDisplay::Item(InvItemKind::Throwable {
                            kind: range.grenade_racks[i].kind,
                            count: 1,
                        }),
                    },
                    TrainingVicinity::ArmorStand(i) => VicinityEntry {
                        reference: VicinityRef::TrainingArmorStand(i),
                        display: VicinityDisplay::Item(InvItemKind::Armor(
                            ArmorState::from_level(range.armor_stands[i].level),
                        )),
                    },
                    TrainingVicinity::BackpackStand(i) => VicinityEntry {
                        reference: VicinityRef::TrainingBackpackStand(i),
                        display: VicinityDisplay::Item(InvItemKind::Backpack(
                            range.backpack_stands[i].kind,
                        )),
                    },
                    TrainingVicinity::AmmoRack(i) => {
                        let cal = range.ammo_racks[i].caliber;
                        VicinityEntry {
                            reference: VicinityRef::TrainingAmmoRack(i),
                            display: VicinityDisplay::Item(InvItemKind::Ammo {
                                caliber: cal,
                                count: cal.pickup_box_count(),
                            }),
                        }
                    }
                    TrainingVicinity::AttachmentStand(i) => VicinityEntry {
                        reference: VicinityRef::TrainingAttachmentStand(i),
                        display: VicinityDisplay::Item(InvItemKind::Attachment(
                            range.attachment_stands[i].kind,
                        )),
                    },
                };
                out.push(entry);
            }
        }
        out
    }

    pub fn inv_drop_to_ground(&mut self, item: InvItemKind) {
        if let Some(b) = &mut self.battle {
            b.drop_human_item(item.to_drop_item());
        } else if let Some(range) = &mut self.training {
            let pos = self
                .map
                .clamp_to_floor(self.player.pos + self.player.aim * 10.0, PLAYER_RADIUS);
            match item {
                InvItemKind::Armor(vest) => range.drop_armor(vest, pos, self.time),
                InvItemKind::Backpack(kind) => range.drop_backpack(kind, pos, self.time),
                InvItemKind::Ammo { caliber, count } => {
                    range.drop_ammo(caliber, count, pos, self.time)
                }
                InvItemKind::Attachment(kind) => range.drop_attachment(kind, pos, self.time),
                other => {
                    if let Some(entry) = other.to_slot_entry() {
                        range.dropped.push(GroundWeapon {
                            entry,
                            pos,
                            direction: Vec2::X,
                            expires_at: self.time + WEAPON_RESET_TIME,
                        });
                    }
                }
            }
        }
    }

    pub fn inv_take_from_vicinity(&mut self, vref: VicinityRef) -> Option<InvItemKind> {
        if let Some(b) = &mut self.battle {
            match vref {
                VicinityRef::SkirmishDrop(id) => {
                    b.take_ground_drop(id).map(InvItemKind::from_drop_item)
                }
                VicinityRef::SkirmishCrate(id) => {
                    b.open_crate_by_id(id).map(InvItemKind::from_drop_item)
                }
                _ => None,
            }
        } else if let Some(range) = &mut self.training {
            match vref {
                VicinityRef::TrainingGroundItem(i) if i < range.dropped.len() => {
                    if let SlotItem::Throwable(gkind) = range.dropped[i].entry.item
                        && range.dropped[i].entry.count > 1
                    {
                        range.dropped[i].entry.count -= 1;
                        return Some(InvItemKind::Throwable {
                            kind: gkind,
                            count: 1,
                        });
                    }
                    Some(InvItemKind::from_slot_entry(range.dropped.remove(i).entry))
                }
                VicinityRef::TrainingGroundArmor(i) if i < range.dropped_armor.len() => {
                    Some(InvItemKind::Armor(range.dropped_armor.remove(i).armor))
                }
                VicinityRef::TrainingGroundBackpack(i) if i < range.dropped_backpacks.len() => {
                    Some(InvItemKind::Backpack(range.dropped_backpacks.remove(i).kind))
                }
                VicinityRef::TrainingGroundAmmo(i) if i < range.dropped_ammo.len() => {
                    let g = range.dropped_ammo.remove(i);
                    Some(InvItemKind::Ammo {
                        caliber: g.caliber,
                        count: g.count,
                    })
                }
                VicinityRef::TrainingGroundAttachment(i)
                    if i < range.dropped_attachments.len() =>
                {
                    Some(InvItemKind::Attachment(
                        range.dropped_attachments.remove(i).kind,
                    ))
                }
                VicinityRef::TrainingBench(i) if i < range.benches.len() => {
                    let bench = &mut range.benches[i];
                    if self.time < bench.ready_at {
                        return None;
                    }
                    bench.ready_at = self.time + WEAPON_RESET_TIME;
                    Some(InvItemKind::Weapon {
                        kind: bench.kind,
                        ammo: None,
                        attachments: crate::attachments::WeaponAttachments::new(),
                    })
                }
                VicinityRef::TrainingRack(i) if i < range.grenade_racks.len() => {
                    Some(InvItemKind::Throwable {
                        kind: range.grenade_racks[i].kind,
                        count: 1,
                    })
                }
                VicinityRef::TrainingArmorStand(i) if i < range.armor_stands.len() => Some(
                    InvItemKind::Armor(ArmorState::from_level(range.armor_stands[i].level)),
                ),
                VicinityRef::TrainingBackpackStand(i) if i < range.backpack_stands.len() => {
                    Some(InvItemKind::Backpack(range.backpack_stands[i].kind))
                }
                VicinityRef::TrainingAmmoRack(i) if i < range.ammo_racks.len() => {
                    let cal = range.ammo_racks[i].caliber;
                    Some(InvItemKind::Ammo {
                        caliber: cal,
                        count: cal.pickup_box_count(),
                    })
                }
                VicinityRef::TrainingAttachmentStand(i)
                    if i < range.attachment_stands.len() =>
                {
                    Some(InvItemKind::Attachment(range.attachment_stands[i].kind))
                }
                _ => None,
            }
        } else {
            None
        }
    }

    pub fn inv_equip_to_slot(
        &mut self,
        slot_idx: usize,
        item: InvItemKind,
    ) -> Result<Option<InvItemKind>, InvItemKind> {
        if let InvItemKind::Weapon {
            kind, attachments, ..
        } = item
            && attachments.slots.iter().enumerate().any(|(i, a)| {
                a.is_some_and(|a| a.slot().index() != i || !self.player.profiles.allows(kind, a))
            })
        {
            return Err(item);
        }
        let Some(entry) = item.to_slot_entry() else {
            return Err(item);
        };
        if self.player.loadout.reserved(slot_idx) || !crate::grenade::slot_accepts(slot_idx, entry.item) {
            return Err(item);
        }
        self.player.save_active_ammo();

        if slot_idx == SLOT_THROWABLE
            && let InvItemKind::Throwable { kind, count } = item
            && let Some(existing) = &mut self.player.loadout.slots[SLOT_THROWABLE]
            && existing.item == SlotItem::Throwable(kind)
        {
            let space =
                (crate::balance::combat_balance().stack_limit as u8).saturating_sub(existing.count);
            if space == 0 {
                return Err(item);
            }
            let take = count.min(space);
            existing.count += take;
            let left = count - take;
            if let Some(b) = &mut self.battle {
                b.sync_human_loadout(self.player.loadout);
            }
            self.sounds.push(SoundCue::SpearPickup);
            return Ok((left > 0).then_some(InvItemKind::Throwable { kind, count: left }));
        }

        let was_empty_hand = self.player.loadout.active_entry().is_none();
        let prev = self.player.loadout.slots[slot_idx].replace(entry);
        if was_empty_hand {
            self.player.loadout.active = slot_idx;
        }
        if self.player.loadout.active == slot_idx {
            self.player.grenade_hand.reset();
            self.player.start_switch();
            self.player.apply_active_slot(true);
            self.player.sync_inventory_reserve();
        }
        if let Some(b) = &mut self.battle {
            b.sync_human_loadout(self.player.loadout);
        }
        match entry.item {
            SlotItem::Weapon(w) => self.sounds.push(SoundCue::Equip(w)),
            SlotItem::Throwable(_) => self.sounds.push(SoundCue::SpearPickup),
        }
        Ok(prev.map(InvItemKind::from_slot_entry))
    }

    pub fn inv_take_from_slot(&mut self, slot_idx: usize) -> Option<InvItemKind> {
        if slot_idx >= COMBAT_SLOTS || self.player.loadout.reserved(slot_idx) {
            return None;
        }
        self.player.save_active_ammo();
        let prev = self.player.loadout.slots[slot_idx].take()?;
        if self.player.loadout.active == slot_idx {
            self.player.grenade_hand.reset();
            if let Some(next) = self.player.loadout.slots.iter().position(|s| s.is_some()) {
                self.player.loadout.active = next;
            }
            self.player.apply_active_slot(false);
        }
        if let Some(b) = &mut self.battle {
            b.sync_human_loadout(self.player.loadout);
        }
        Some(InvItemKind::from_slot_entry(prev))
    }

    pub fn inv_equip_armor(&mut self, vest: ArmorState) -> Option<ArmorState> {
        if !vest.is_intact() {
            return None;
        }
        let prev = self.player.armor;
        self.player.armor = vest;
        if let Some(b) = &mut self.battle {
            b.sync_human_armor(self.player.armor);
        }
        self.sounds.push(SoundCue::SpearPickup);
        prev.is_intact().then_some(prev)
    }

    pub fn inv_take_armor(&mut self) -> Option<ArmorState> {
        if !self.player.armor.is_intact() {
            return None;
        }
        let prev = self.player.armor;
        self.player.armor = ArmorState::NONE;
        if let Some(b) = &mut self.battle {
            b.sync_human_armor(ArmorState::NONE);
        }
        Some(prev)
    }

    pub fn inv_store_or_drop(&mut self, item: InvItemKind) {
        if let Some(leftover) = self.player.inventory.add_item(item) {
            self.inv_drop_to_ground(leftover);
        }
    }

    pub fn inv_equip_backpack(&mut self, kind: BackpackKind) -> Option<BackpackKind> {
        let (prev, spilled) = self.player.inventory.equip_backpack(kind);
        for item in spilled {
            self.inv_drop_to_ground(item);
        }
        self.sounds.push(SoundCue::SpearPickup);
        prev
    }

    pub fn inv_take_backpack(&mut self) -> Option<BackpackKind> {
        let (old, spilled) = self.player.inventory.unequip_backpack()?;
        for item in spilled {
            self.inv_drop_to_ground(item);
        }
        Some(old)
    }

    fn reconcile_capacity(&mut self, slot: usize) {
        let Some(entry) = self.player.loadout.slot(slot) else {
            return;
        };
        let SlotItem::Weapon(w) = entry.item else {
            return;
        };
        let Some(base) = self.player.bare_gun(w) else {
            return;
        };
        let cap = entry.attachments.effects().capacity(base.capacity());
        let rounds = if slot == self.player.loadout.active {
            self.player.save_active_ammo();
            self.player.refresh_kit();
            self.player.loadout.slot(slot).and_then(|e| e.ammo)
        } else {
            entry.ammo
        };
        if let Some(r) = rounds
            && r > cap
        {
            self.player.loadout.slots[slot].as_mut().unwrap().ammo = Some(cap);
            if let Some(caliber) = AmmoCaliber::for_weapon(w) {
                if let Some(rest) = self.player.inventory.add_item(InvItemKind::Ammo {
                    caliber,
                    count: (r - cap).into(),
                }) {
                    self.inv_drop_to_ground(rest);
                }
            }
        }
    }

    pub fn inv_install_attachment(
        &mut self,
        slot_idx: usize,
        att: AttachmentKind,
    ) -> Result<Option<AttachmentKind>, AttachmentKind> {
        let Some(SlotEntry {
            item: SlotItem::Weapon(kind),
            ..
        }) = self.player.loadout.slot(slot_idx)
        else {
            return Err(att);
        };
        if !self.player.profiles.allows(kind, att) {
            return Err(att);
        }
        let enabled = self.player.profiles.attachment_slots(kind);
        let Some(kit) = self.player.loadout.slot_attachments_mut(slot_idx) else {
            return Err(att);
        };
        let prev = kit.install(att, enabled)?;
        self.reconcile_capacity(slot_idx);
        if let Some(b) = &mut self.battle {
            b.sync_human_loadout(self.player.loadout);
        }
        self.sounds.push(SoundCue::SpearPickup);
        Ok(prev)
    }

    pub fn inv_remove_attachment(
        &mut self,
        slot_idx: usize,
        slot: AttachmentSlot,
    ) -> Option<AttachmentKind> {
        let kit = self.player.loadout.slot_attachments_mut(slot_idx)?;
        let removed = kit.remove(slot)?;
        self.reconcile_capacity(slot_idx);
        if let Some(b) = &mut self.battle {
            b.sync_human_loadout(self.player.loadout);
        }
        self.sounds.push(SoundCue::SpearPickup);
        Some(removed)
    }

    pub(crate) fn report_bag_full(&mut self) {
        self.player.inventory.pickup_blocked_until =
            self.battle.as_ref().map_or(self.time, |b| b.time) + 1.8;
    }

    // Only implicit pickup uses this path. Explicit drag destinations take precedence.
    fn receive_loot(&mut self, item: InvItemKind, at: Vec2) -> bool {
        use InvItemKind::*;
        self.player.inventory.pickup_blocked_until = 0.;
        let active = self.player.loadout.active;
        let remainder = match item {
            Backpack(kind)
                if self
                    .player
                    .inventory
                    .backpack
                    .is_none_or(|old| old.tier() < kind.tier()) =>
            {
                if let Some(old) = self.inv_equip_backpack(kind) {
                    if self.battle.as_mut().is_some_and(|b| {
                        b.return_to_death_cache(Backpack(old).to_drop_item())
                    }) {
                        return true;
                    }
                    if let Some(extra) = self.player.inventory.add_item(Backpack(old)) {
                        if let Some(b) = &mut self.battle {
                            b.drop_displaced(self.player.pos, extra.to_drop_item());
                        } else {
                            self.inv_drop_to_ground(extra);
                        }
                    }
                }
                return true;
            }
            Armor(a) if a.is_upgrade_over(self.player.armor) => {
                let old = self.player.armor;
                if old.is_intact() && self.battle.as_mut().is_some_and(|b| {
                    b.return_to_death_cache(Armor(old).to_drop_item())
                }) {
                    self.inv_equip_armor(a);
                    return true;
                }
                if old.is_intact() && self.player.inventory.add_item(Armor(old)).is_some() {
                    if let Some(b) = self.battle.as_mut().filter(|b| b.rack_pickup()) {
                        b.drop_displaced(self.player.pos, Armor(old).to_drop_item());
                        self.inv_equip_armor(a);
                        return true;
                    }
                    Some(item)
                } else {
                    self.inv_equip_armor(a);
                    return true;
                }
            }
            Attachment(a)
                if !self.player.diving
                    && self.player.weapon.is_some()
                    && self.player.loadout.active_weapon() == self.player.weapon
                    && !self.player.loadout.reserved(active)
                    && self.player.loadout.active_attachments().slots[a.slot().index()].is_none()
                    && self.inv_install_attachment(active, a).is_ok() =>
            {
                return true;
            }
            Throwable { .. }
                if self.player.loadout.slot(SLOT_THROWABLE).is_none()
                    && self.inv_equip_to_slot(SLOT_THROWABLE, item).is_ok() =>
            {
                return true;
            }
            _ => self.player.inventory.add_item(item),
        };
        if let Some(rem) = remainder {
            self.report_bag_full();
            self.battle
                .as_mut()
                .unwrap()
                .refund_pickup(at, rem.to_drop_item());
            return rem != item;
        }
        self.sounds.push(SoundCue::SpearPickup);
        true
    }

    pub fn inv_quick_move_vicinity(&mut self, vref: VicinityRef) -> bool {
        let Some(item) = self.inv_take_from_vicinity(vref) else {
            return false;
        };
        self.player.inventory.pickup_blocked_until = 0.;
        match item {
            InvItemKind::Weapon { kind, .. } => {
                let candidate = if crate::grenade::is_sidearm_weapon(kind) {
                    self.player
                        .loadout
                        .slot(SLOT_SIDEARM)
                        .is_none()
                        .then_some(SLOT_SIDEARM)
                } else if self.player.loadout.slot(SLOT_PRIMARY_1).is_none() {
                    Some(SLOT_PRIMARY_1)
                } else if self.player.loadout.slot(SLOT_PRIMARY_2).is_none() {
                    Some(SLOT_PRIMARY_2)
                } else {
                    None
                };
                if let Some(slot_idx) = candidate {
                    if self.inv_equip_to_slot(slot_idx, item).is_ok() {
                        return true;
                    }
                }
            }
            InvItemKind::Backpack(kind)
                if self
                    .player
                    .inventory
                    .backpack
                    .is_none_or(|cur| kind.tier() > cur.tier()) =>
            {
                if let Some(old) = self.inv_equip_backpack(kind) {
                    if let Some(b) = &mut self.battle {
                        b.restore_human_drop(self.player.pos, crate::editor::combat::DropItem::Backpack(old));
                    } else {
                        self.inv_drop_to_ground(InvItemKind::Backpack(old));
                    }
                }
                return true;
            }
            InvItemKind::Armor(_)
            | InvItemKind::Throwable { .. }
            | InvItemKind::Backpack(_)
            | InvItemKind::Ammo { .. }
            | InvItemKind::Med(..) | InvItemKind::Attachment(_) => {}
        }
        if matches!(vref, VicinityRef::SkirmishDrop(_) | VicinityRef::SkirmishCrate(_)) {
            return self.receive_loot(item, self.player.pos);
        }
        self.inv_store_or_drop(item);
        true
    }

    pub fn inv_quick_move_container(&mut self, item_id: u32) -> bool {
        if let Some(InvItemKind::Med(m,_))=self.player.inventory.items.iter().find(|e|e.id==item_id).map(|e|e.kind) {
            let Some(b)=self.battle.as_ref().filter(|b|b.prep_timer<=0.) else{return false};
            let Some(f)=b.inventory_owner().and_then(|i|b.fighters[i].as_ref()) else{return false};
            if f.burn.is_burning() || self.player.burn.is_burning() {
                return false;
            }
            return self.player.inventory.start_med(item_id,m,f.hp);
        }
        let Some(entry) = self.player.inventory.take_item(item_id) else {
            return false;
        };
        match entry.kind {
            InvItemKind::Armor(vest) => {
                if let Some(old) = self.inv_equip_armor(vest) {
                    self.inv_store_or_drop(InvItemKind::Armor(old));
                }
                true
            }
            InvItemKind::Backpack(kind) => {
                if let Some(old) = self.inv_equip_backpack(kind) {
                    self.inv_store_or_drop(InvItemKind::Backpack(old));
                }
                true
            }
            InvItemKind::Weapon { kind, .. } => {
                let target_slot = if crate::grenade::is_sidearm_weapon(kind) {
                    SLOT_SIDEARM
                } else if self.player.loadout.slot(SLOT_PRIMARY_1).is_none() {
                    SLOT_PRIMARY_1
                } else if self.player.loadout.slot(SLOT_PRIMARY_2).is_none() {
                    SLOT_PRIMARY_2
                } else if self.player.loadout.active <= SLOT_PRIMARY_2 {
                    self.player.loadout.active
                } else {
                    SLOT_PRIMARY_1
                };
                match self.inv_equip_to_slot(target_slot, entry.kind) {
                    Ok(Some(displaced)) => {
                        self.inv_store_or_drop(displaced);
                        true
                    }
                    Ok(None) => true,
                    Err(orig) => {
                        self.inv_store_or_drop(orig);
                        false
                    }
                }
            }
            InvItemKind::Throwable { .. } => match self.inv_equip_to_slot(SLOT_THROWABLE, entry.kind)
            {
                Ok(Some(rem)) => {
                    self.inv_store_or_drop(rem);
                    true
                }
                Ok(None) => true,
                Err(_) => {
                    let prev = self.inv_take_from_slot(SLOT_THROWABLE);
                    let _ = self.inv_equip_to_slot(SLOT_THROWABLE, entry.kind);
                    if let Some(old) = prev {
                        self.inv_store_or_drop(old);
                    }
                    true
                }
            },
            InvItemKind::Med(..) | InvItemKind::Ammo { .. } => {
                self.inv_store_or_drop(entry.kind);
                false
            }
            InvItemKind::Attachment(att) => {
                let mut candidates = Vec::new();
                if self.player.loadout.active <= SLOT_SIDEARM {
                    candidates.push(self.player.loadout.active);
                }
                for idx in [SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM] {
                    if !candidates.contains(&idx) {
                        candidates.push(idx);
                    }
                }
                for slot_idx in candidates {
                    match self.inv_install_attachment(slot_idx, att) {
                        Ok(Some(prev)) => {
                            self.inv_store_or_drop(InvItemKind::Attachment(prev));
                            return true;
                        }
                        Ok(None) => return true,
                        Err(_) => continue,
                    }
                }
                self.inv_store_or_drop(InvItemKind::Attachment(att));
                false
            }
        }
    }

    /// Splits half of a stackable bag item (ammo, med, or throwable) onto the ground.
    pub fn inv_split_bag_item(&mut self, item_id: u32) -> bool {
        let Some(entry) = self.player.inventory.take_item(item_id) else {
            return false;
        };
        let split = match entry.kind {
            InvItemKind::Ammo { caliber, count } if count >= 2 => {
                let half = count / 2;
                let keep = count - half;
                Some((
                    InvItemKind::Ammo { caliber, count: keep },
                    InvItemKind::Ammo { caliber, count: half },
                ))
            }
            InvItemKind::Med(m, count) if count >= 2 => {
                let half = count / 2;
                let keep = count - half;
                Some((InvItemKind::Med(m, keep), InvItemKind::Med(m, half)))
            }
            InvItemKind::Throwable { kind, count } if count >= 2 => {
                let half = count / 2;
                let keep = count - half;
                Some((
                    InvItemKind::Throwable { kind, count: keep },
                    InvItemKind::Throwable { kind, count: half },
                ))
            }
            _ => None,
        };
        if let Some((keep, drop_half)) = split {
            self.inv_store_or_drop(keep);
            self.inv_drop_to_ground(drop_half);
            true
        } else {
            self.inv_drop_to_ground(entry.kind);
            true
        }
    }

    pub fn inv_quick_move_equipped(&mut self, source: EquippedSlotRef) -> bool {
        match source {
            EquippedSlotRef::Armor => {
                let Some(vest) = self.inv_take_armor() else {
                    return false;
                };
                if let Some(rem) = self.player.inventory.add_item(InvItemKind::Armor(vest))
                    && let InvItemKind::Armor(back) = rem
                {
                    self.inv_equip_armor(back);
                    return false;
                }
                true
            }
            EquippedSlotRef::Backpack => {
                let Some(kind) = self.player.inventory.backpack else {
                    return false;
                };
                if self.player.inventory.used_capacity() + kind.weight()
                    > crate::inventory::BASE_CAPACITY
                {
                    return false;
                }
                let Some((removed, _)) = self.player.inventory.unequip_backpack() else {
                    return false;
                };
                let _ = self.player.inventory.add_item(InvItemKind::Backpack(removed));
                true
            }
            EquippedSlotRef::Combat(idx) => {
                let Some(item) = self.inv_take_from_slot(idx) else {
                    return false;
                };
                if let Some(rem) = self.player.inventory.add_item(item) {
                    if let InvItemKind::Throwable { kind, count } = rem
                        && let InvItemKind::Throwable { count: orig, .. } = item
                        && count < orig
                    {
                        let _ = self
                            .inv_equip_to_slot(idx, InvItemKind::Throwable { kind, count });
                        return true;
                    }
                    let _ = self.inv_equip_to_slot(idx, rem);
                    return false;
                }
                true
            }
        }
    }

    #[cfg(test)]
    pub fn can_pick_up_spear(&self) -> bool {
        matches!(&self.spear_location, ThrowLocation::Dropped(spear) if spear.can_pick_up(&self.player))
    }

    pub fn combat_pickup(&self) -> Option<(WeaponKind, Vec2)> {
        [&self.spear_location, &self.dagger_location]
            .into_iter()
            .filter_map(|location| match location {
                ThrowLocation::Dropped(item) if item.can_pick_up(&self.player) => {
                    Some((item.kind, item.grip))
                }
                _ => None,
            })
            .min_by(|a, b| {
                self.player
                    .pos
                    .distance_squared(a.1)
                    .total_cmp(&self.player.pos.distance_squared(b.1))
            })
    }

    fn update_spear_location(&mut self, dt: f32, pick_up: bool) {
        let location = std::mem::take(&mut self.spear_location);
        self.spear_location = self.advance_throw_location(location, dt, pick_up);
    }

    fn update_training_throws(&mut self, dt: f32) {
        if self.training_throws.is_empty() {
            return;
        }
        let mut spears = std::mem::take(&mut self.training_throws);
        spears.retain_mut(|location| {
            *location = self.advance_throw_location(std::mem::take(location), dt, false);
            if let ThrowLocation::Dropped(spear) = location
                && spear.height == 0.0
            {
                self.training.as_mut().unwrap().dropped.push(GroundWeapon {
                    entry: SlotEntry::weapon(spear.kind),
                    pos: spear.grip,
                    direction: spear.direction,
                    expires_at: self.time + WEAPON_RESET_TIME,
                });
                return false;
            }
            true
        });
        self.training_throws = spears;
    }

    fn advance_throw_location(
        &mut self,
        location: ThrowLocation,
        dt: f32,
        pick_up: bool,
    ) -> ThrowLocation {
        match location {
            ThrowLocation::Flying(mut spear) => {
                if self.advance_thrown_weapon(&mut spear, dt) {
                    ThrowLocation::Dropped(LandedWeapon {
                        kind: spear.kind,
                        grip: self.map.clamp_to_floor(
                            spear.tip - spear.direction * thrown_tip(spear.kind),
                            PLAYER_RADIUS,
                        ),
                        direction: spear.direction,
                        height: spear.height,
                    })
                } else {
                    ThrowLocation::Flying(spear)
                }
            }
            ThrowLocation::Dropped(mut spear) => {
                let was_falling = spear.height > 0.0;
                spear.height = (spear.height - SPEAR_FALL_SPEED * dt).max(0.0);
                if was_falling && spear.height == 0.0 {
                    burst(&mut self.sparks, spear.grip, SparkKind::Dust, 4);
                    self.sounds.push(SoundCue::SpearDrop { pos: spear.grip });
                }
                if pick_up && spear.can_pick_up(&self.player) {
                    self.sounds.push(SoundCue::SpearPickup);
                    ThrowLocation::Carried
                } else {
                    ThrowLocation::Dropped(spear)
                }
            }
            ThrowLocation::Carried => ThrowLocation::Carried,
        }
    }

    fn advance_thrown_weapon(&mut self, spear: &mut FlyingWeapon, dt: f32) -> bool {
        let live_map = self.live_map();
        match spear.advance(live_map, dt, || self.targets_filtered(true)) {
            ThrowContact::Wall(hit_tile) => {
                let from = spear.tip;
                if let Some(tile) = hit_tile
                    && let Map::Skirmish(setup) = live_map
                    && setup
                        .board
                        .obstacle_accepts_damage(tile, crate::editor::board::ObstacleDamageKind::Melee)
                {
                    let max_hp = setup.board.obstacle_max_hp(tile);
                    let dmg = spear.kind.obstacle_hit_units(max_hp, 1.0);
                    self.damage_skirmish_obstacle(tile, dmg);
                }
                burst(
                    &mut self.sparks,
                    from - Vec2::Y * spear.height,
                    SparkKind::Dust,
                    5,
                );
                self.sounds.push(SoundCue::SpearWallHit { pos: from });
            }
            ThrowContact::Body(id) => {
                self.hit_target(
                    id,
                    health_units(spear.damage),
                    spear.direction * spear.push,
                    spear.damage >= 4,
                    DamageSource::Melee,
                );
            }
            ThrowContact::Ground => {}
            ThrowContact::Flying => return false,
        }
        true
    }

    fn spawn_wave(&mut self) {
        let count = 2 + self.wave as usize * 2;
        for (index, &pos) in SPAWN_POINTS.iter().take(count).enumerate() {
            let kind = if self.wave > 1 && index % 3 == 1 {
                EnemyKind::Sentinel
            } else {
                EnemyKind::Skitter
            };
            self.enemies.push(Enemy {
                kind,
                pos,
                previous_pos: pos,
                hit: 0.0,
                age: 0.0,
                health: health_units(if kind == EnemyKind::Sentinel { 4 } else { 2 }),
                windup: 0.0,
                cooldown: 0.75 + index as f32 * 0.18,
                sidestep: if index % 2 == 0 { 1.0 } else { -1.0 },
                burn: BurnState::default(),
            });
            burst(&mut self.sparks, pos, SparkKind::Enemy, 10);
        }
        self.sounds.push(SoundCue::EnemySpawn);
        self.phase = Phase::Fighting;
    }

    fn update_enemies(&mut self, dt: f32) {
        for index in 0..self.enemies.len() {
            let pos = self.enemies[index].pos;
            let separation: Vec2 = self
                .enemies
                .iter()
                .enumerate()
                .filter(|(other_index, _)| *other_index != index)
                .map(|(_, other)| pos - other.pos)
                .filter(|offset| offset.length_squared() < 17.0 * 17.0)
                .map(|offset| offset.normalize_or_zero() * ((17.0 - offset.length()) / 17.0))
                .sum();
            let enemy = &mut self.enemies[index];
            enemy.previous_pos = pos;
            enemy.age += dt;
            enemy.hit = (enemy.hit - dt).max(0.0);
            if enemy.age < ENEMY_SPAWN_TIME {
                continue;
            }
            let prev_age = enemy.age - dt;
            if ((prev_age * 2.2) as u32) < ((enemy.age * 2.2) as u32) {
                let ev = SoundEvent::new(None, pos, SoundKind::WalkStep);
                push_sound_print(&mut self.sound_prints, None, self.player.pos, ev);
                if self.dev_overlay.show_sound_waves {
                    spawn_sound_wave(&mut self.sound_waves, None, ev);
                }
            }

            let to_player = self.player.pos - pos;
            let distance = to_player.length();
            let direction = to_player.normalize_or_zero();
            let mut advance = 1.0;
            let mut speed = 33.0 + f32::from(self.wave) * 4.0;
            if enemy.kind == EnemyKind::Sentinel {
                speed = 31.0;
                advance = ((distance - 79.0) / 23.0).clamp(-0.8, 1.0);
                enemy.cooldown -= dt;
                if enemy.windup > 0.0 {
                    enemy.windup -= dt;
                    advance = 0.0;
                    if enemy.windup <= 0.0 {
                        self.bolts.push(Bolt {
                            pos: pos + direction * 9.0,
                            velocity: direction * 101.0,
                            life: 3.2,
                        });
                        self.sounds.push(SoundCue::SentinelFire { pos });
                        let ev = SoundEvent::new(None, pos, SoundKind::Gunshot);
                        push_sound_print(&mut self.sound_prints, None, self.player.pos, ev);
                        if self.dev_overlay.show_sound_waves {
                            spawn_sound_wave(&mut self.sound_waves, None, ev);
                        }
                        enemy.cooldown = 1.35;
                    }
                } else if enemy.cooldown <= 0.0 && distance < 145.0 {
                    enemy.windup = 0.43;
                    self.sounds.push(SoundCue::SentinelWindup { pos });
                }
            }

            let motion = (direction * advance + separation).clamp_length_max(1.0) * speed * dt;
            let radius = enemy.radius();
            enemy.pos = self.map.move_body(pos, motion, radius, 0.0);
            if enemy.pos.distance_squared(pos) < motion.length_squared() * 0.16 {
                let side = vec2(-motion.y, motion.x) * enemy.sidestep;
                enemy.pos = self.map.move_body(pos, side, radius, 0.0);
                if enemy.pos == pos {
                    enemy.sidestep *= -1.0;
                }
            }
            if enemy.pos.distance_squared(self.player.pos) < (radius + PLAYER_RADIUS).powi(2)
                && damage_player(&mut self.player, &mut self.sparks, self.time)
            {
                self.last_hit_from = Some((enemy.pos, self.time));
                self.sounds.push(SoundCue::PlayerHurt);
            }
        }
    }

    fn update_bolts(&mut self, dt: f32) {
        let map = self.map;
        let time = self.time;
        let Self {
            bolts,
            player,
            sparks,
            sounds,
            last_hit_from,
            ..
        } = self;
        bolts.retain_mut(|bolt| {
            bolt.life -= dt;
            if bolt.life <= 0.0 {
                return false;
            }

            // Substeps keep fast bolts from crossing a target between two frames.
            let delta = bolt.velocity * dt;
            let steps = (delta.length() / 3.0).ceil().max(1.0) as usize;
            for _ in 0..steps {
                bolt.pos += delta / steps as f32;
                if !map.contains_world(bolt.pos) || map.blocked(bolt.pos, 2.0, ENEMY_BOLT_HEIGHT) {
                    burst(
                        sparks,
                        bolt.pos - Vec2::Y * ENEMY_BOLT_HEIGHT,
                        SparkKind::Dust,
                        3,
                    );
                    sounds.push(SoundCue::BoltImpact { pos: bolt.pos });
                    return false;
                }
                if player.height < 9.0 && bolt.pos.distance_squared(player.pos) < 64.0 {
                    if damage_player(player, sparks, time) {
                        *last_hit_from = Some((
                            bolt.pos - bolt.velocity.normalize_or_zero() * 48.0,
                            time,
                        ));
                        sounds.push(SoundCue::PlayerHurt);
                    }
                    return false;
                }
            }
            true
        });
    }
}

fn make_damage_popup(position: Vec2, amount: u16) -> DamagePopup {
    let side = if rand::gen_range(0, 2) == 0 {
        -1.0
    } else {
        1.0
    };
    DamagePopup {
        origin: position - Vec2::Y * 10.0,
        amount,
        age: 0.0,
        velocity: vec2(
            side * rand::gen_range(16.0, 53.0),
            -rand::gen_range(68.0, 98.0),
        ),
    }
}

fn charge_sounds(sounds: &mut Vec<SoundCue>, previous: Option<f32>, current: Option<f32>) {
    if previous.is_none() && current.is_some() {
        sounds.push(SoundCue::SpearChargeStart);
    }
    if previous.is_some_and(|charge| charge < 1.0) && current == Some(1.0) {
        sounds.push(SoundCue::SpearChargeFull);
    }
}

pub(crate) fn turn_toward(current: Vec2, desired: Vec2, max_turn: f32) -> Vec2 {
    let angle = current.perp_dot(desired).atan2(current.dot(desired));
    if angle.abs() <= max_turn {
        desired
    } else {
        current.rotate(Vec2::from_angle(angle.clamp(-max_turn, max_turn)))
    }
}

fn set_hearts(player: &mut Player, hearts: f32) {
    let value = hearts.clamp(0., f32::from(MAX_HEALTH));
    player.health = value.ceil() as u8;
    player.heart_debt = f32::from(player.health) - value;
}

fn damage_player(player: &mut Player, sparks: &mut Vec<Spark>, time: f32) -> bool {
    damage_points(
        player,
        sparks,
        time,
        crate::balance::combat_balance().max_hp / f32::from(MAX_HEALTH),
        true,
    )
}

fn damage_points(
    player: &mut Player,
    sparks: &mut Vec<Spark>,
    time: f32,
    points: f32,
    impact: bool,
) -> bool {
    if points <= 0.
        || player.height >= 9.0
        || (impact && player.invulnerable > 0.)
        || player.health == 0
    {
        return false;
    }
    let remaining = f32::from(player.health)
        - player.heart_debt
        - points * f32::from(MAX_HEALTH) / crate::balance::combat_balance().max_hp;
    set_hearts(player, remaining);
    if impact {
        player.invulnerable = 0.95;
    }
    player.last_hurt_time = time;
    burst(
        sparks,
        player.pos - Vec2::Y * (10.0 + player.height),
        SparkKind::Enemy,
        13,
    );
    true
}

pub(crate) fn burst(sparks: &mut Vec<Spark>, pos: Vec2, kind: SparkKind, count: usize) {
    for _ in 0..count {
        let angle = rand::gen_range(0.0, std::f32::consts::TAU);
        let speed = rand::gen_range(9.0, 48.0);
        sparks.push(Spark {
            pos,
            life: rand::gen_range(0.12, 0.43),
            kind,
            velocity: vec2(angle.cos(), angle.sin()) * speed,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{ENTRY, bench_position};

    fn approach_bench(game: &mut Game, kind: WeaponKind) {
        game.player.pos = bench_position(kind as usize) - Vec2::Y * 15.0;
    }

    #[test]
    fn server_authoritative_attachment_drag_roundtrip_and_remove() {
        use crate::inventory_action::{InventoryAction, PendingOrigin, mod_cell_rect};
        use crate::net::protocol::{NetSlotEntry, encode_packet, decode_packet};
        let mut game = training_with_weapon(WeaponKind::Carbine);
        game.player.inventory.equip_backpack(BackpackKind::Lv3);
        let idx = game.player.loadout.active;
        for att in AttachmentKind::ALL {
            let item = InvItemKind::Attachment(att);
            assert!(game.player.inventory.add_item(item).is_none());
            let id = game.player.inventory.items.iter().find(|e| e.kind == item).unwrap().id;
            let cell = mod_cell_rect(idx, att.slot()).unwrap();
            let drag = InventoryAction::Drag(PendingOrigin::BagItem(id), [cell.x + 1., cell.y + 1.]);
            let bytes = encode_packet(&drag).unwrap();
            decode_packet::<InventoryAction>(&bytes).unwrap().apply(&mut game);
            let slot = NetSlotEntry::from_engine(game.player.loadout.active_entry().unwrap());
            let wire = encode_packet(&slot).unwrap();
            let replica = decode_packet::<NetSlotEntry>(&wire).unwrap().to_engine();
            assert_eq!(replica.attachments.get(att.slot()), Some(att));
            assert!(!game.player.inventory.items.iter().any(|e| e.id == id));
            InventoryAction::Quick(PendingOrigin::ModSlot {slot_idx: idx, mod_slot: att.slot()}).apply(&mut game);
            assert_eq!(game.player.loadout.active_attachments().get(att.slot()), None);
            assert_eq!(game.player.inventory.items.iter().filter(|e| e.kind == item).count(), 1);
        }
    }

    #[test]
    fn offline_death_mirror_keeps_one_scope_on_frost_and_one_loose() {
        use crate::attachments::WeaponAttachments;
        use crate::editor::{
            Setup,
            board::{Board, MAX_SLOTS},
            combat::{DropItem, MatchRules, Role, Slot},
        };
        let mut slots: [Slot; MAX_SLOTS] = std::array::from_fn(|_| Slot::empty(ivec2(1, 1)));
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 5),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Human,
            tile: ivec2(16, 5),
            ..slots[0]
        };
        let config = crate::editor::MatchConfig::default();
        let setup = Setup {
            seed: 12,
            board: Board::blank(),
            slots,
            fog_of_war: false,
            config,
            rules: MatchRules::legacy(&slots, config),
        };
        let mut game = Game::for_map(Map::Skirmish(setup));
        let mut kit = WeaponAttachments::new();
        let scope = AttachmentKind::Scope8;
        kit.install(scope, [true; 6]).unwrap();
        let gun = SlotEntry::weapon_with(WeaponKind::Frost, Some(2), kit);
        game.player.loadout.slots[0] = Some(gun);
        game.player.loadout.active = 0;
        game.player.apply_active_slot(true);
        game.player.inventory.clear();
        game.player
            .inventory
            .add_item(InvItemKind::Attachment(scope));
        game.update_step(1. / 60., Controls::default(), false, false);
        let b = game.battle.as_mut().unwrap();
        b.fighters[0].as_mut().unwrap().invuln_timer = 0.;
        assert!(b.player_hit(0, 50000, DamageSource::Bullet) > 0);
        game.update_step(1. / 60., Controls::default(), false, false);
        let b = game.battle.as_ref().unwrap();
        assert_eq!(b.drops.len(), 2);
        assert_eq!(
            b.drops
                .iter()
                .filter(|d| matches!(d.item,DropItem::Slot(e) if e==gun))
                .count(),
            1
        );
        assert_eq!(
            b.drops
                .iter()
                .filter(|d| matches!(d.item,DropItem::Attachment(a) if a==scope))
                .count(),
            1
        );
        assert!(game.player.inventory.items.is_empty());
        assert!(game.player.loadout.slots.iter().all(Option::is_none));
    }

    #[test]
    fn attachment_hot_change_and_full_bag() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let idx = game.player.loadout.active;
        game.player.inventory.clear();
        let a = AttachmentKind::Scope8;
        game.inv_install_attachment(idx, a).unwrap();
        while game
            .player
            .inventory
            .add_item(InvItemKind::Attachment(AttachmentKind::Laser))
            .is_none()
        {}
        let mut profiles = game.player.profiles.clone();
        profiles.select_parts(WeaponKind::Carbine, a.slot(), AttachmentKind::RedDot.bit());
        game.apply_profiles(profiles.clone());
        game.apply_profiles(profiles);
        assert_eq!(game.inv_install_attachment(idx, a), Err(a));
        assert_eq!(game.player.loadout.active_attachments().get(a.slot()), None);
        assert_eq!(
            game.training
                .as_ref()
                .unwrap()
                .dropped_attachments
                .iter()
                .filter(|d| d.kind == a)
                .count(),
            1
        );
        assert_eq!(
            game.inv_install_attachment(idx, AttachmentKind::RedDot),
            Ok(None)
        );
    }

    fn training_with_weapon(kind: WeaponKind) -> Game {
        let mut game = Game::for_map(Map::Training);
        approach_bench(&mut game, kind);
        game.update(
            0.0,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, Some(kind));
        game
    }

    #[cfg(feature = "client")]
    #[test]
    fn gun_lab_client() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let p = &mut game.player;
        let base = p.movement_speed(false, Vec2::X).0;
        assert_eq!(p.carbine.settings[Field::Flash],1.);
        assert_eq!(p.shotgun.settings[Field::DrawTime],0.32);
        assert_eq!(p.carbine.settings[Field::StowTime],0.);
        p.carbine.aim.advance(1.,true,false,0.2);
        let normal = p.movement_speed(false,Vec2::X).0/base;
        assert!((normal-crate::balance::combat_balance().aim_walk_scale).abs()<0.001);
        p.carbine.aim=Default::default();
        for (f, v) in [
            (Field::MoveScale, 0.8),
            (Field::AdsMove, 0.5),
            (Field::ReloadMove, 0.6),
            (Field::Zoom, 2.5),
            (Field::AdsTurn, 0.25),
            (Field::AimLook, 75.),
            (Field::CameraShake, 2.),
            (Field::Flash, 3.),
            (Field::Pellets, 4.),
            (Field::Speed, 2222.),
            (Field::Range, 300.),
            (Field::StowTime, 0.45),
        ] {
            p.carbine.settings.set(f, v);
        }
        assert!((p.movement_speed(false, Vec2::X).0 / base - 0.8).abs() < 0.001);
        p.carbine.aim.advance(1., true, false, 0.2);
        let ads = p.movement_speed(false, Vec2::X).0 / base;
        assert!((ads - 0.4 * crate::balance::combat_balance().aim_walk_scale).abs() < 0.001);
        p.aim = Vec2::X;
        p.track_pointer(p.render_grip_origin() + Vec2::Y * 100., 0.01, 1.);
        let angle = p.aim.y.asin();
        p.carbine.settings.set(Field::AdsTurn, 1.);
        p.aim = Vec2::X;
        p.track_pointer(p.render_grip_origin() + Vec2::Y * 100., 0.01, 1.);
        assert!((p.aim.y.asin() / angle - 4.).abs() < 0.001);
        let pos = p.pos;
        let mut view = MapView::follow(game.map, pos);
        let pt = vec2(390., 120.);
        crate::client_app::follow_player(&mut view, &game, pos, true, pt, 0.1);
        assert_eq!(view.zoom, 2.5);
        assert!(view.screen_at(view.world_at(pt)).distance(pt) < 0.001);
        let mut shake = crate::arena::CameraShake::default();
        crate::client_app::shot_shake(&mut shake, &game, WeaponKind::Carbine);
        assert_eq!(shake.rotation(), 2.);
        game.fire_carbine(Vec2::X);
        assert_eq!(game.carbine_effects.shots[0].intensity, 3.);
        assert_eq!(game.pellets.len(), 4);
        game.advance_pellets(0.001);
        assert!((game.pellets[0].distance - 2.222).abs() < 0.001);
        let p = &mut game.player;
        p.carbine.aim = Default::default();
        p.carbine.set_rounds(1);
        p.carbine.set_reserve(Some(30));
        assert!(p.carbine.start_reload());
        assert!(
            (p.movement_speed(false, Vec2::X).0 / base
                - 0.48 * crate::balance::combat_balance().reload_scale)
                .abs()
                < 0.001
        );
        p.shotgun.settings.set(Field::DrawTime, 0.65);
        p.loadout = Loadout::single_weapon(WeaponKind::Shotgun);
        p.start_switch();
        p.apply_active_slot(false);
        assert!((p.switch_timer - 1.1).abs() < 0.001);
        assert!(p.carbine.reload_progress().is_none());
        p.advance_switch(0.1);
        p.loadout = Loadout::single_weapon(WeaponKind::Carbine);
        p.start_switch();
        assert!((p.switch_timer - 0.67).abs() < 0.001);
        p.apply_active_slot(false);
        let rounds = p.carbine.rounds();
        game.update(
            0.01,
            Controls {
                attack: true,
                attack_pressed: true,
                reload: true,
                ..Default::default()
            },
        );
        assert_eq!(game.player.carbine.rounds(), rounds);
        assert!(game.player.carbine.reload_progress().is_none());
        println!(
            "walk=.8 ads={ads} reload=.48 turn=.25 zoom=2.5 shake=2 flash=3 switch=1.1 flight=2.222"
        );
    }
    #[test]
    fn gun_lab_seven_clocks() {
        use WeaponKind::*;
        for w in [Carbine, Shotgun, Crossbow, Pistol, Rifle, Catalog2, Frost] {
            for mode in FireMode::ALL {
                let mut t = Tuning::load();
                let g = match w {
                    Carbine => Gun::Carbine,
                    Shotgun => Gun::Shotgun,
                    Crossbow => Gun::Crossbow,
                    _ => Gun::Catalog(w.asset_index().unwrap()),
                };
                let s = t.gun_mut(g);
                for m in FireMode::ALL {
                    s.set_mode_enabled(m, m == mode);
                }
                s.set(Field::Capacity, 12.);
                s.set(Field::Offset, 0.);
                s.set(Field::BurstSpacing, 0.05);
                s.set_rate(mode, 10.);
                let mut p = Player::new(Map::Combat, t, WeaponProfiles::default());
                p.equip_fresh(w);
                p.aim = Vec2::X;
                let mut ticks = Vec::new();
                for tick in 0..20 {
                    let pressed = match mode {
                        FireMode::Auto => tick == 0,
                        FireMode::Single => tick % 6 == 0,
                        FireMode::Burst => tick % 18 == 0,
                    };
                    let controls = Controls {
                        attack: true,
                        attack_pressed: pressed,
                        aim_at: Some(AimTarget::Direction(Vec2::Y)),
                        ..Default::default()
                    };
                    let shot = Game::step_human(
                        false,
                        Map::Combat,
                        &mut p,
                        &ThrowLocation::Carried,
                        &ThrowLocation::Carried,
                        &mut CarbineEffects::default(),
                        &mut Vec::new(),
                        &mut Vec::new(),
                        crate::net::protocol::SIM_STEP,
                        controls,
                    );
                    if let Some(Attack::FireCarbine(dir) | Attack::FireCrossbow(dir) | Attack::FireShotgun(dir)) = shot {
                        assert!(dir.distance(p.aim) < 0.001);
                        ticks.push(tick);
                    }
                }
                println!("{w:?} {} {ticks:?}", mode.letter());
                assert_eq!(ticks, if mode == FireMode::Burst { [0, 3, 6, 18] } else { [0, 6, 12, 18] });
            }
        }
    }

    #[cfg(feature="client")]
    #[test]
    fn gun_lab_seven_views() {
        use WeaponKind::*;
        let mut game=Game::for_map(Map::Combat);
        let mut tuning=Tuning::load();
        let weapons=[Carbine,Shotgun,Crossbow,Pistol,Rifle,Catalog2,Frost];
        for (i,w) in weapons.into_iter().enumerate() {
            let g=match w {
                Carbine=>Gun::Carbine, Shotgun=>Gun::Shotgun,Crossbow=>Gun::Crossbow,
                _=>Gun::Catalog(w.asset_index().unwrap()),
            };
            let s=tuning.gun_mut(g);
            s.set(Field::Zoom,1.5+i as f32/4.);
            s.set(Field::AimTime,0.2);
            s.set(Field::AimLook,120.);
            s.set(Field::Weight,2.);
            s.set(Field::MoveScale,0.56);
        }
        game.apply_tuning(tuning);
        for (i,w) in weapons.into_iter().enumerate() {
            let p=&mut game.player;
            p.equip(w);
            let s=p.gun_for(w).unwrap();
            assert!((s.move_scale()-0.5).abs()<0.001);
            let aim=match w {
                Shotgun=>&mut p.shotgun.aim,Crossbow=>&mut p.crossbow.aim,_=>&mut p.carbine.aim,
            };
            aim.advance(0.1,true,false,s[Field::AimTime]);
            assert!((aim.pose_progress()-0.5).abs()<0.001);
            aim.advance(0.1,true,false,s[Field::AimTime]);
            let pos=p.pos;
            let mut view=MapView::follow(game.map,pos);
            let pt=vec2(399.,130.);
            assert_eq!(view.zoom,1.);
            crate::client_app::follow_player(&mut view,&game,pos,true,pt,0.1);
            assert_eq!(view.zoom,1.5+i as f32/4.);
            assert!(view.screen_at(view.world_at(pt)).distance(pt)<0.001);
            println!("{w:?} zoom 1 -> {}, offset {:?}",view.zoom,view.offset);
            crate::client_app::follow_player(&mut view,&game,pos,false,pt,0.1);
            assert_eq!(view.zoom,1.);
        }
    }

    #[test]
    fn frost_training_magnum_reload() {
        let mut game = training_with_weapon(WeaponKind::Rifle);
        approach_bench(&mut game, WeaponKind::Frost);
        game.update(1., Controls { pick_up: true, ..Default::default() });
        assert_eq!(game.player.weapon, Some(WeaponKind::Frost));
        let dt = 1. / 60.;
        game.player.inventory.clear();
        game.player.inventory.add_item(InvItemKind::Ammo { caliber: AmmoCaliber::Mm762, count: 9 });
        for _ in 0..60 { game.update(dt, Controls::default()); }
        game.update(dt, Controls { attack: true, attack_pressed: true, ..Default::default() });
        assert_eq!(game.player.carbine.rounds(), 3);
        for _ in 0..150 { game.update(dt, Controls::default()); }
        game.update(dt, Controls { reload: true, ..Default::default() });
        for _ in 0..130 { game.update(dt, Controls::default()); }
        assert_eq!(game.player.carbine.rounds(), 3);
        game.player.pos = game.training.as_ref().unwrap().ammo_racks[5].pos;
        game.update(dt, Controls { pick_up: true, ..Default::default() });
        assert_eq!(game.player.inventory.ammo_count(AmmoCaliber::Magnum), 8);
        game.update(dt, Controls { reload: true, ..Default::default() });
        for _ in 0..130 { game.update(dt, Controls::default()); }
        assert_eq!(game.player.carbine.rounds(), 4);
        assert_eq!(game.player.inventory.ammo_count(AmmoCaliber::Magnum), 7);
        assert_eq!(game.player.inventory.ammo_count(AmmoCaliber::Mm762), 9);
    }

    #[test]
    fn training_weapon_swaps_and_bench_refills_have_separate_timers() {
        let mut game = Game::for_map(Map::Training);
        let interact = || Controls {
            pick_up: true,
            ..Controls::default()
        };
        game.update(
            0.0,
            Controls {
                pick_up: true,
                equip: Some(WeaponKind::Carbine),
                attack: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, None);
        assert!(game.carbine_effects.shots.is_empty());

        approach_bench(&mut game, WeaponKind::Carbine);
        game.update(0.0, interact());
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));
        // Second primary goes into empty primary slot 2 without dropping slot 1.
        approach_bench(&mut game, WeaponKind::Shotgun);
        game.update(1.0, interact());
        assert_eq!(game.player.weapon, Some(WeaponKind::Shotgun));
        assert!(game.training.as_ref().unwrap().dropped.is_empty());

        // Third primary with both primary slots full drops active Shotgun onto ground and equips Rifle.
        approach_bench(&mut game, WeaponKind::Rifle);
        game.update(1.0, interact());
        assert_eq!(game.player.weapon, Some(WeaponKind::Rifle));

        let range = game.training.as_ref().unwrap();
        assert_eq!(range.benches[WeaponKind::Carbine as usize].ready_at, 10.0);
        assert_eq!(range.benches[WeaponKind::Shotgun as usize].ready_at, 11.0);
        assert_eq!(range.dropped.len(), 1);
        assert_eq!(
            range.dropped[0].entry.item,
            SlotItem::Weapon(WeaponKind::Shotgun)
        );
        assert_eq!(range.dropped[0].expires_at, 12.0);

        approach_bench(&mut game, WeaponKind::Carbine);
        game.update(7.99, interact());
        assert_eq!(game.player.weapon, Some(WeaponKind::Rifle));
        game.update(10.0 - game.time, interact());
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));
        assert_eq!(game.training.as_ref().unwrap().dropped.len(), 2);

        game.update(2.05, Controls::default());
        let range = game.training.as_ref().unwrap();
        assert_eq!(range.dropped.len(), 1);
        assert_eq!(
            range.dropped[0].entry.item,
            SlotItem::Weapon(WeaponKind::Rifle)
        );
    }

    #[test]
    fn a_ground_carbine_can_be_recovered_with_its_remaining_ammo() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        game.update(
            1.0 / 60.0,
            Controls {
                attack: true,
                ..Controls::default()
            },
        );
        let rounds = game.player.carbine.rounds();
        assert_eq!(rounds, carbine::MAGAZINE_CAPACITY - 1);

        // Fill primary slot 2 with Shotgun, switch back to slot 0 (Carbine), then replace slot 0 with Rifle so Carbine drops.
        approach_bench(&mut game, WeaponKind::Shotgun);
        game.update(
            0.0,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        game.update(
            0.0,
            Controls {
                switch_slot: Some(0),
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));

        approach_bench(&mut game, WeaponKind::Rifle);
        game.update(
            0.0,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        let dropped = &game.training.as_ref().unwrap().dropped[0];
        assert_eq!(dropped.entry.item, SlotItem::Weapon(WeaponKind::Carbine));
        game.player.pos = dropped.pos;
        game.update(
            0.0,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));
        assert_eq!(game.player.carbine.rounds(), rounds);
        assert_eq!(
            game.training.as_ref().unwrap().dropped[0].entry.item,
            SlotItem::Weapon(WeaponKind::Rifle)
        );
    }

    #[test]
    fn training_spear_throw_empties_hands_and_lands_as_a_timed_pickup() {
        let mut game = training_with_weapon(WeaponKind::Spear);
        game.player.pos = vec2(176.0, 240.0);
        let dt = 1.0 / 60.0;
        game.update(
            dt,
            Controls {
                attack: true,
                attack_pressed: true,
                charge: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, None);
        assert!(matches!(
            game.training_throws.as_slice(),
            [ThrowLocation::Flying(_)]
        ));

        // Fill both slots before picking dropped Spear so swapping drops Dagger.
        approach_bench(&mut game, WeaponKind::Dagger);
        game.update(
            dt,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, Some(WeaponKind::Dagger));
        approach_bench(&mut game, WeaponKind::Carbine);
        game.update(
            dt,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        for _ in 0..60 {
            game.update(dt, Controls::default());
        }
        assert!(game.training_throws.is_empty());
        let dropped = &game.training.as_ref().unwrap().dropped[0];
        assert_eq!(dropped.entry.item, SlotItem::Weapon(WeaponKind::Spear));
        assert!(dropped.expires_at > game.time + 9.0);

        game.player.pos = dropped.pos;
        game.update(
            dt,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, Some(WeaponKind::Spear));
        assert_eq!(
            game.training.as_ref().unwrap().dropped[0].entry.item,
            SlotItem::Weapon(WeaponKind::Dagger)
        );
    }

    #[test]
    fn two_slot_loadout_preserves_ammo_and_supports_grenade_racks_and_cook_throw() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        game.update(
            1.0 / 60.0,
            Controls {
                attack: true,
                ..Controls::default()
            },
        );
        let carbine_rounds = game.player.carbine.rounds();

        // Pick 3 single Frags from Training grenade rack -> goes to pockets by default, then move to throwable slot.
        let rack_pos = game.training.as_ref().unwrap().grenade_racks[0].pos;
        game.player.pos = rack_pos - Vec2::Y * 12.0;
        for _ in 0..3 {
            game.update(
                0.0,
                Controls {
                    pick_up: true,
                    ..Controls::default()
                },
            );
        }
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));
        assert_eq!(game.player.loadout.slot(SLOT_THROWABLE), None);
        assert_eq!(
            game.player.inventory.items[0].kind,
            InvItemKind::Throwable {
                kind: GrenadeKind::Frag,
                count: 3
            }
        );
        let bag_id = game.player.inventory.items[0].id;
        assert!(game.inv_quick_move_container(bag_id));
        assert!(game.select_combat_slot(SLOT_THROWABLE));
        assert_eq!(
            game.player.active_throwable(),
            Some((GrenadeKind::Frag, 3))
        );
        assert_eq!(game.player.weapon, None);
        for _ in 0..20 {
            game.update(0.016, Controls::default());
        }

        // RMB pulls pin, wait 0.5s, aim LMB and release LMB to throw cooked Frag.
        let target = game.player.pos + Vec2::X * 90.0;
        game.update(
            0.016,
            Controls {
                aim_pressed: true,
                aim_at: Some(AimTarget::World(target)),
                ..Controls::default()
            },
        );
        for _ in 0..32 {
            game.update(
                0.016,
                Controls {
                    attack: true,
                    aim_at: Some(AimTarget::World(target)),
                    ..Controls::default()
                },
            );
        }
        assert!(game.player.grenade_hand.is_cooking());
        game.update(
            0.016,
            Controls {
                attack_released: true,
                aim_at: Some(AimTarget::World(target)),
                ..Controls::default()
            },
        );
        assert_eq!(game.grenades.active.len(), 1);
        assert_eq!(
            game.player.active_throwable(),
            Some((GrenadeKind::Frag, 2))
        );

        // Scroll back to Carbine in slot 0 and verify remaining ammo stayed intact.
        game.update(
            0.0,
            Controls {
                scroll_slot: 1,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));
        assert_eq!(game.player.carbine.rounds(), carbine_rounds);
    }

    fn enemy_at(pos: Vec2, health: u8) -> Enemy {
        Enemy {
            kind: EnemyKind::Skitter,
            pos,
            previous_pos: pos,
            health: health_units(health),
            hit: 0.0,
            age: 1.0,
            windup: 0.0,
            cooldown: 0.0,
            sidestep: 1.0,
            burn: BurnState::default(),
        }
    }

    #[test]
    fn rifle_aim_stays_stable_during_movement_recoil_and_reload() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let _ = game.player.inventory.add_item(InvItemKind::Ammo {
            caliber: AmmoCaliber::Mm556,
            count: 30,
        });
        game.player.pos = vec2(240.3, 100.6);
        game.player.aim = Vec2::X;
        let origin = game.player.render_grip_origin();
        let aim_time = game.player.carbine.settings[Field::AimTime];
        game.player
            .carbine
            .aim
            .advance(aim_time, true, false, aim_time);
        let dt = 1.0 / 60.0;

        for frame in 0..100 {
            let after_move = game.player.pos + Vec2::Y * (WALK_SPEED * AIM_WALK_SCALE * dt);
            let grip = (after_move - Vec2::Y * GRIP_HEIGHT).round();
            let view = MapView::follow(game.map, after_move).pixel_aligned();
            let pointer = view.screen_at(grip + Vec2::X * 150.0);
            game.update(
                dt,
                Controls {
                    movement: Vec2::Y,
                    aim_at: Some(AimTarget::Screen(pointer, view)),
                    charge: true,
                    attack: frame < 12,
                    reload: frame == 12,
                    ..Controls::default()
                },
            );
            assert!(game.player.aim.distance(Vec2::X) < 0.02, "frame {frame}");
            if frame == 12 {
                assert!(game.player.carbine.reload_progress().is_some());
            }
        }

        assert!(game.player.pos.x < origin.x);
        assert!(game.player.pos.y > 140.0);
        assert_eq!(game.player.carbine.rounds(), carbine::MAGAZINE_CAPACITY);
        assert_eq!(game.carbine_effects.magazines.len(), 1);
    }

    #[test]
    fn dagger_hits_only_the_first_enemy_on_the_thrust_line() {
        let mut game = Game::new();
        game.phase = Phase::Fighting;
        game.player.aim = Vec2::X;
        let pos = game.player.pos;
        game.enemies = vec![
            enemy_at(pos + vec2(32.0, 0.0), 2),
            enemy_at(pos + vec2(19.0, 0.0), 10),
            enemy_at(pos + vec2(16.0, 17.0), 2),
            enemy_at(pos + vec2(-24.0, 0.0), 2),
            enemy_at(pos + vec2(70.0, 0.0), 2),
        ];

        for _ in 0..16 {
            game.update(
                1.0 / 60.0,
                Controls {
                    attack: true,
                    aim_at: Some(AimTarget::World(game.player.grip_origin() + Vec2::X * 30.0)),
                    ..Controls::default()
                },
            );
        }

        assert_eq!(
            game.enemies
                .iter()
                .map(|enemy| enemy.health)
                .collect::<Vec<_>>(),
            [health_units(2); 5]
        );
        assert_eq!(game.defeated, 0);
        assert!(game.bolts.is_empty());
    }

    #[test]
    fn agility_increases_walking_running_and_turn_rate() {
        for run in [false, true] {
            let dt = 0.1;
            let speed = if run { RUN_SPEED } else { WALK_SPEED };
            let mut slow = Game::new();
            slow.player.agility = 0;
            let mut fast = Game::new();
            fast.player.agility = MAX_AGILITY;

            for game in [&mut slow, &mut fast] {
                game.update_player(
                    dt,
                    Controls {
                        movement: Vec2::X,
                        run,
                        ..Controls::default()
                    },
                );
            }

            assert!((slow.player.pos.x - ENTRY.x - speed * dt * 0.75).abs() < 0.001);
            assert!((fast.player.pos.x - ENTRY.x - speed * dt * 1.25).abs() < 0.001);
            assert!(fast.player.aim.dot(Vec2::X) > slow.player.aim.dot(Vec2::X));
        }
    }

    #[test]
    fn turns_take_the_shortest_path_without_overshooting() {
        let current = Vec2::from_angle(170_f32.to_radians());
        let target = Vec2::from_angle((-170_f32).to_radians());
        let first = turn_toward(current, target, 5_f32.to_radians());
        assert!(first.distance(Vec2::from_angle(175_f32.to_radians())) < 0.0001);
        assert_eq!(turn_toward(first, target, 20_f32.to_radians()), target);
    }

    #[test]
    fn stab_uses_the_actual_heading_while_it_turns_toward_the_mouse() {
        let mut game = Game::new();
        game.player.agility = 0;
        game.player.aim = Vec2::X;
        let target = game.player.grip_origin() + Vec2::Y * 40.0;
        let mut strike = None;
        for _ in 0..10 {
            if let Some(Attack::Thrust(_)) = game.update_player(
                1.0 / 60.0,
                Controls {
                    attack: true,
                    aim_at: Some(AimTarget::World(target)),
                    ..Controls::default()
                },
            ) {
                assert!(strike.replace(game.player.aim).is_none());
            }
        }

        let strike_heading = strike.expect("the dagger has reached the impact frame");
        assert!(strike_heading.y > 0.0 && strike_heading.y < game.player.aim.y);
        assert!(game.player.aim.y < 1.0);
    }

    #[test]
    fn an_enemy_off_the_thrust_line_is_untouched() {
        let mut game = Game::new();
        game.enemies = vec![enemy_at(game.player.pos + vec2(19.0, 13.0), 2)];

        game.thrust(DAGGER_THRUST, Vec2::X);

        assert_eq!(game.enemies[0].health, health_units(2));
    }

    #[test]
    fn developer_balance_saber_bench_attack() {
        let mut game = training_with_weapon(WeaponKind::Saber);
        let target = game.training.as_ref().unwrap().targets[0].pos;
        game.player.pos = target + Vec2::Y * 24.;
        game.player.aim = -Vec2::Y;
        for _ in 0..60 {
            game.update(1. / 60., Controls {
                attack: true,
                aim_at: Some(AimTarget::World(target)),
                ..Controls::default()
            });
        }
        assert_eq!(game.training.as_ref().unwrap().total, 1000);
    }

    #[test]
    fn developer_balance_pellet_count_uses_one_round() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        game.player.carbine.settings.set(Field::Pellets, 3.);
        game.fire_carbine(Vec2::X);
        assert_eq!(game.pellets.len(), 3);
        assert_eq!(game.carbine_effects.shots.len(), 1);
    }

    #[test]
    fn carbine_hits_immediately_before_the_player_moves_backward() {
        let mut game = Game::new();
        let position = vec2(160.0, 139.0);
        game.player.pos = position;
        game.player.aim = Vec2::X;
        let ready_offset = game.player.weapon_pose(WeaponKind::Carbine).offset.x;
        game.enemies = vec![
            enemy_at(vec2(261.0, 135.0), 14),
            enemy_at(vec2(302.0, 139.0), 4),
        ];

        // This checks hit/recoil ordering. Keep the same shot when other tests draw RNG.
        let _spread = crate::gun_settings::spread_scope(0, 0, 1, false);
        game.update(
            1.0 / 60.0,
            Controls {
                equip: Some(WeaponKind::Carbine),
                attack: true,
                ..Controls::default()
            },
        );

        let damage = health_units(14) - game.enemies[0].health;
        assert!((1..=carbine::BASE_DAMAGE).contains(&damage));
        assert_eq!(game.enemies[1].health, health_units(4));
        assert_eq!(game.player.pos, position);
        assert!(game.player.weapon_pose(WeaponKind::Carbine).offset.x < ready_offset - 4.0);
        let shot = &game.carbine_effects.shots[0];
        let impact = game.tracers[0].to;
        assert!(impact.x > shot.muzzle.x && impact.x < game.enemies[0].pos.x);
        assert_eq!(game.carbine_effects.smoke.len(), 3);
        assert_eq!(game.carbine_effects.casings.len(), 1);
        assert_eq!(game.damage_popups[0].amount, damage);

        for _ in 0..2 {
            game.update(1.0 / 60.0, Controls::default());
        }
        assert_eq!(game.player.pos, position);
        game.update(1.0 / 60.0, Controls::default());
        assert!(game.player.pos.x < position.x);
    }

    #[test]
    fn aiming_reduces_walk_speed_by_sixty_percent_and_uses_the_aimed_spread() {
        let mut game = Game::new();
        let start = game.player.pos;
        let dt = 1.0 / 60.0;
        let aim_time = game.player.carbine.settings[Field::AimTime];
        game.update_player(
            aim_time,
            Controls {
                equip: Some(WeaponKind::Carbine),
                run: true,
                charge: true,
                ..Controls::default()
            },
        );
        assert!((game.player.carbine.spread_angle().to_degrees() - 1.2).abs() < 0.001);
        assert_eq!(game.player.pos, start);

        game.update_player(
            dt,
            Controls {
                movement: Vec2::X,
                run: true,
                charge: true,
                ..Controls::default()
            },
        );
        assert!((game.player.carbine.spread_angle().to_degrees() - 4.2).abs() < 0.001);
        assert!((game.player.pos.x - start.x - WALK_SPEED * 0.4 * dt).abs() < 0.001);

        let before_run = game.player.pos;
        game.update_player(
            dt,
            Controls {
                movement: Vec2::X,
                run: true,
                ..Controls::default()
            },
        );
        assert!((4.2..9.0).contains(&game.player.carbine.spread_angle().to_degrees()));
        assert!((game.player.pos.x - before_run.x - RUN_SPEED * dt).abs() < 0.001);
    }

    #[test]
    fn a_lethal_hit_still_shows_the_health_removed() {
        let mut game = Game::new();
        game.enemies = vec![enemy_at(game.player.pos + Vec2::X * 20.0, 1)];
        game.thrust(DAGGER_THRUST, Vec2::X);

        assert!(game.enemies.is_empty());
        assert_eq!(game.damage_popups.len(), 1);
        assert_eq!(game.damage_popups[0].amount, health_units(1));
        for _ in 0..60 {
            game.update(1.0 / 60.0, Controls::default());
        }
        assert!(game.damage_popups.is_empty());
    }

    #[test]
    fn a_pillar_blocks_the_rifle_even_if_the_muzzle_extends_over_it() {
        let mut game = Game::new();
        game.player.pos = vec2(82.0, 104.0);
        game.player.aim = Vec2::X;
        game.enemies = vec![enemy_at(vec2(139.0, 104.0), 4)];

        game.update(
            1.0 / 60.0,
            Controls {
                equip: Some(WeaponKind::Carbine),
                attack: true,
                ..Controls::default()
            },
        );

        assert_eq!(game.enemies[0].health, health_units(4));
        let shot = &game.carbine_effects.shots[0];
        assert!(shot.muzzle.x > 99.0);
        assert!(game.tracers.is_empty());
    }

    #[test]
    fn ordinary_dagger_and_spear_thrusts_reach_thirty_percent_farther() {
        let mut spear = Spear::default();
        spear.advance(0.02, true, true, false);
        spear.advance(0.02, false, false, false);
        let Some(Attack::Thrust(spear_hit)) = spear.advance(0.12, false, false, false) else {
            panic!("a spear tap produces an ordinary thrust");
        };
        let origin = vec2(240.0, 139.0);
        let dagger_previous_reach = 19.0 + 10.5 * crate::weapon::WEAPON_SCALE;
        let spear_previous_reach = 21.0 + TIP_FROM_GRIP;
        for (hit, previous) in [
            (DAGGER_THRUST, dagger_previous_reach),
            (spear_hit, spear_previous_reach),
        ] {
            assert!((hit.reach - previous * 1.30).abs() < 0.001);
            assert!(
                thrust_hit_distance(
                    Map::Combat,
                    hit,
                    origin,
                    Vec2::X,
                    GRIP_HEIGHT,
                    origin + Vec2::X * (previous * 1.20),
                    0.0
                )
                .is_some()
            );
            assert!(
                thrust_hit_distance(
                    Map::Combat,
                    hit,
                    origin,
                    Vec2::X,
                    GRIP_HEIGHT,
                    origin + Vec2::X * (hit.reach + hit.width + 1.0),
                    0.0
                )
                .is_none()
            );
        }
    }

    #[test]
    fn preview_equipment_cancels_a_pending_dagger_attack() {
        let mut game = Game::new();
        game.phase = Phase::Fighting;
        game.enemies = vec![enemy_at(game.player.pos + Vec2::X * 23.0, 2)];
        let aim = game.player.grip_origin() + Vec2::X * 40.0;
        game.update(
            1.0 / 60.0,
            Controls {
                attack: true,
                aim_at: Some(AimTarget::World(aim)),
                ..Controls::default()
            },
        );
        for _ in 0..11 {
            game.update(
                1.0 / 60.0,
                Controls {
                    attack: true,
                    aim_at: Some(AimTarget::World(aim)),
                    equip: Some(WeaponKind::Crossbow),
                    ..Controls::default()
                },
            );
        }
        assert_eq!(game.player.weapon, Some(WeaponKind::Crossbow));
        assert!(game.player.dagger.trail().is_none());
        assert_eq!(game.enemies[0].health, health_units(2));
    }

    #[test]
    fn attachment_training_launch_reload_sound_and_detach() {
        let mut profile = crate::profile::Profile::factory();
        let a = AttachmentKind::LightStock;
        profile.attachments.0[a.index()].0 = [
            -20., -25., -30., -10., 10., 12., 13., 14., -15., -16., 17., 18., -19., -20., -21.,
            -22., -23., 24., 50., 25., 30., 65., -0.2, -100., -40., 25.,
        ];
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(profile)));
        let mut g = training_with_weapon(WeaponKind::Carbine);
        let base = g.player.carbine.settings;
        let speed = g.player.movement_speed(false, Vec2::X).0;
        let slot = g.player.loadout.active;
        g.inv_install_attachment(slot, a).unwrap();
        let fit = g.player.carbine.settings;
        use Field::*;
        for (f, m) in [
            (AimTime, 0.8),
            (ReloadTime, 0.75),
            (RoundLoadTime, 0.7),
            (DrawTime, 0.9),
            (StowTime, 0.9),
            (MoveScale, 1.1),
            (AdsMove, 1.12),
            (ReloadMove, 1.13),
            (AdsTurn, 1.14),
            (Recoil, 0.85),
            (CameraShake, 0.84),
            (Recovery, 1.17),
            (Stability, 1.18),
            (MuzzleSpread, 0.81),
            (HipSpread, 0.8),
            (AdsSpread, 0.79),
            (WalkMin, 0.78),
            (WalkMax, 0.78),
            (RunMin, 0.78),
            (RunMax, 0.78),
            (AimWalkMin, 0.78),
            (AimWalkMax, 0.78),
            (AirSpread, 0.78),
            (Bloom, 0.77),
            (Decay, 1.24),
            (Range, 1.25),
            (Speed, 1.3),
            (Damage, 1.),
            (Pellets, 1.),
        ] {
            assert!(
                (fit[f] - base[f] * m).abs() < 0.0002,
                "field {}",
                f as usize
            );
        }
        assert!((g.player.movement_speed(false, Vec2::X).0 - speed * 1.1).abs() < 0.001);
        assert_eq!(fit[AimLook], base[AimLook] + 65.);
        assert_eq!(fit[Zoom], (base[Zoom] - 0.2).clamp(0.65, 2.5));
        assert_eq!(fit.capacity(), (base.capacity() as f32 * 1.5).round() as u8);
        #[cfg(feature="client")]
        {
            let mut view=crate::arena::MapView::follow(g.map,g.player.pos);
            g.player.carbine.aim.advance(fit[AimTime]+0.05,true,false,fit[AimTime]);
            crate::client_app::follow_player(&mut view,&g,g.player.pos,true,vec2(380.,120.),0.1);
            assert_eq!(view.zoom,fit[Zoom]);
            g.player.carbine.aim=Default::default();
        }
        let mut emitted = 0;
        g.player.launch_magazine(
            1,
            |p, shot| {
                assert_eq!(p.settings[Range], fit[Range]);
                assert_eq!(p.settings[Speed], fit[Speed]);
                if let Some(o) = shot {
                    assert_eq!(o.intensity, 0.);
                }
                emitted += 1;
            },
            Vec2::X,
        );
        assert_eq!(emitted, base[Pellets] as usize);
        g.dev_overlay.show_sound_waves = true;
        g.update(
            1. / 60.,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Default::default()
            },
        );
        let attack = g.player.profiles.attack_sound(WeaponKind::Carbine) * 0.6;
        assert!(
            g.sound_waves
                .iter()
                .any(|w| (w.loudness - attack).abs() < 0.001)
        );
        g.player.inventory.add_item(InvItemKind::Ammo {
            caliber: AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap(),
            count: 50,
        });
        g.update(
            1. / 60.,
            Controls {
                reload: true,
                ..Default::default()
            },
        );
        let reload = g.player.profiles.reload_sound(WeaponKind::Carbine) * 1.25;
        assert!(
            g.sound_waves
                .iter()
                .any(|w| (w.loudness - reload).abs() < 0.001)
        );
        g.player.carbine.advance(fit[ReloadTime] + 0.01);
        assert_eq!(g.player.carbine.rounds(), fit.capacity());
        g.inv_remove_attachment(slot, AttachmentSlot::Stock)
            .unwrap();
        assert_eq!(g.player.carbine.rounds(), base.capacity());
        assert_eq!(
            g.player.loadout.active_entry().unwrap().ammo,
            Some(base.capacity())
        );
        for f in Field::ALL {
            assert_eq!(g.player.carbine.settings[f], base[f]);
        }
    }

    #[test]
    fn vertical_grip_and_muzzle_brake_stack_without_changing_intrinsic_spread() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let dt = 1.0 / 60.0;
        game.update(dt, Controls::default());
        assert!((game.player.carbine.recoil_mult - 1.0).abs() < 1e-5);
        assert!((game.player.carbine.spread_mult - 1.0).abs() < 1e-5);

        let open = [true; crate::attachments::ATTACHMENT_SLOTS];
        let kit = game.player.loadout.slot_attachments_mut(0).unwrap();
        assert_eq!(kit.install(AttachmentKind::VerticalGrip, open), Ok(None));
        assert_eq!(kit.install(AttachmentKind::MuzzleBrake, open), Ok(None));
        game.update(dt, Controls::default());
        let g = &game.player.carbine;
        let base = g.bare.unwrap();
        assert_eq!(
            g.settings[Field::Recoil],
            base[Field::Recoil] * (0.78 * 0.78)
        );
        assert_eq!(g.settings[Field::MuzzleSpread], base[Field::MuzzleSpread]);
        assert_eq!(
            g.settings[Field::Bloom],
            base[Field::Bloom] * ((1. - 20. / 100.) * (1. - 16. / 100.))
        );
    }

    #[test]
    fn training_ammo_racks_attachment_stands_crossbow_and_dev_slot_locks() {
        let mut game = training_with_weapon(WeaponKind::Crossbow);
        assert_eq!(game.player.weapon, Some(WeaponKind::Crossbow));

        // Walk to Carbon Bolt ammo rack and loot via F interact.
        let bolt_rack_pos = game.training.as_ref().unwrap().ammo_racks[AmmoCaliber::Bolt.index()].pos;
        game.player.pos = bolt_rack_pos;
        game.update(
            0.0,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        assert_eq!(
            game.player.inventory.ammo_count(AmmoCaliber::Bolt),
            AmmoCaliber::Bolt.pickup_box_count()
        );

        // Fire crossbow toward stationary target -> spawns CrossbowBolt, then hits target cleanly.
        let fixed = game.training.as_ref().unwrap().targets[0].pos;
        game.player.pos = fixed + Vec2::Y * 50.0;
        game.player.aim = -Vec2::Y;
        game.update(
            1.0 / 60.0,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.crossbow_bolts.len(), 1);
        for _ in 0..15 {
            game.update(1.0 / 60.0, Controls::default());
        }
        assert!(game.crossbow_bolts.is_empty());
        assert!(game.training.as_ref().unwrap().total > 0);

        // Dev Mode locking Muzzle slot prevents installing MuzzleBrake, while Foregrip stays open.
        game.player
            .profiles
            .toggle_attachment_slot(WeaponKind::Crossbow, AttachmentSlot::Muzzle);
        assert_eq!(
            game.inv_install_attachment(0, AttachmentKind::MuzzleBrake),
            Err(AttachmentKind::MuzzleBrake)
        );
        assert_eq!(
            game.inv_install_attachment(0, AttachmentKind::VerticalGrip),
            Ok(None)
        );
    }

    #[test]
    fn held_attack_repeats_and_last_kill_advances_the_wave() {
        let mut game = Game::new();
        game.phase = Phase::Fighting;
        game.player.aim = Vec2::X;
        game.enemies = vec![enemy_at(game.player.pos + Vec2::X * 23.0, 4)];
        let aim = game.player.grip_origin() + Vec2::X * 40.0;

        for _ in 0..30 {
            game.update(
                1.0 / 60.0,
                Controls {
                    attack: true,
                    aim_at: Some(AimTarget::World(aim)),
                    ..Controls::default()
                },
            );
        }

        assert!(game.phase == Phase::Incoming);
        assert_eq!(game.wave, 2);
        assert_eq!(game.defeated, 1);
    }

    #[test]
    fn stone_pillar_blocks_the_blade() {
        let mut game = Game::new();
        game.player.pos = vec2(94.0, 104.0);
        game.enemies = vec![enemy_at(vec2(126.0, 104.0), 2)];

        game.thrust(DAGGER_THRUST, Vec2::X);
        assert_eq!(game.enemies[0].health, health_units(2));
        assert_eq!(game.defeated, 0);

        game.player.pos.y = 120.0;
        game.enemies[0].pos.y = 120.0;
        game.thrust(DAGGER_THRUST, Vec2::X);
        assert!(game.enemies.is_empty());
        assert_eq!(game.defeated, 1);
    }

    #[test]
    fn a_moving_enemy_can_run_onto_a_stationary_braced_tip() {
        let mut game = Game::new();
        game.player.pos = vec2(110.0, 139.0);
        game.player.aim = Vec2::X;
        game.player.weapon = Some(WeaponKind::Spear);
        for frame in 0..14 {
            game.player.spear.advance(0.02, true, frame == 0, false);
        }

        let tip = game
            .player
            .spear
            .braced_tip(game.player.pos, game.player.aim)
            .unwrap();
        let mut enemy = enemy_at(tip + Vec2::X * 8.5, 5);
        enemy.previous_pos = tip + Vec2::X * 11.0;
        game.enemies.push(enemy);
        game.update_braced_spear(tip, 0.02);
        assert_eq!(game.enemies[0].health, health_units(3));

        game.enemies[0].previous_pos = tip + Vec2::X * 8.5;
        game.enemies[0].pos = tip + Vec2::X * 7.0;
        game.update_braced_spear(tip, 0.02);
        assert_eq!(game.enemies[0].health, health_units(3));
    }

    #[test]
    fn a_thrown_spear_hits_the_first_enemy_and_requires_a_nearby_pickup() {
        let mut game = Game::new();
        game.player.pos = vec2(110.0, 139.0);
        game.player.aim = Vec2::X;
        game.enemies = vec![
            enemy_at(vec2(170.0, 139.0), 5),
            enemy_at(vec2(188.0, 139.0), 5),
            enemy_at(vec2(142.0, 154.0), 5),
        ];
        game.launch_spear(ThrowPower {
            speed: 360.0,
            range: 250.0,
            damage: 3,
            tip_distance: 25.0,
        });

        for _ in 0..40 {
            game.update_spear_location(1.0 / 60.0, false);
        }

        assert_eq!(
            game.enemies
                .iter()
                .map(|enemy| enemy.health)
                .collect::<Vec<_>>(),
            [2, 5, 5].map(health_units)
        );
        game.update_spear_location(1.0 / 60.0, true);
        let ThrowLocation::Dropped(spear) = &game.spear_location else {
            panic!("spear stays on the ground from far away");
        };
        assert_eq!(spear.height, 0.0);
        game.player.pos = spear.grip;
        game.update_spear_location(1.0 / 60.0, false);
        assert!(game.can_pick_up_spear());
        game.update_spear_location(1.0 / 60.0, true);
        assert!(matches!(game.spear_location, ThrowLocation::Carried));
    }

    #[test]
    fn training_range_tracks_near_and_far_hits_without_enemy_waves() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let dt = 1.0 / 60.0;
        game.player.carbine.settings.set(Field::Offset, 0.0);
        let mut targets = TargetSettings::default();
        targets.set(crate::training::TargetField::Health, 100.);
        game.training = Some(crate::training::TrainingRange::new(targets));
        let far_target = game.training.as_ref().unwrap().targets[10].pos;
        game.player.pos = vec2(far_target.x, 268.0);
        let shoot = || Controls {
            attack: true,
            charge: true,
            ..Controls::default()
        };

        game.update(dt, shoot());
        game.update(dt, Controls::default());
        let target = game.training.as_ref().unwrap();
        let far_damage = game.damage_popups[0].amount;
        assert!((carbine::MIN_DAMAGE..carbine::BASE_DAMAGE).contains(&far_damage));
        let far_damage = u64::from(far_damage);
        assert_eq!((target.total, target.dps), (far_damage, far_damage));

        for _ in 0..110 {
            game.update(dt, Controls::default());
        }
        assert!(game.enemies.is_empty());
        assert!(game.phase == Phase::Fighting);
        let target = game.training.as_ref().unwrap();
        assert_eq!((target.total, target.dps), (far_damage, 0));

        game.player.pos = far_target + Vec2::Y * 52.0;
        game.update(dt, shoot());
        let target = game.training.as_ref().unwrap();
        let near_damage = u64::from(carbine::BASE_DAMAGE);
        assert_eq!(
            (target.total, target.dps),
            (far_damage + near_damage, near_damage)
        );
        assert_eq!(target.targets[10].pos, far_target);
        assert!(game.enemies.is_empty());
    }

    #[test]
    fn a_moving_training_target_reports_damage_at_its_current_position() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let dt = 1.0 / 60.0;
        for _ in 0..30 {
            game.update(dt, Controls::default());
        }
        let moving = game.training.as_ref().unwrap().targets[3].pos;
        // Keep the moving contact inside the full-damage segment for every spread roll.
        game.player.pos = moving + Vec2::Y * 50.0;
        game.update(
            dt,
            Controls {
                attack: true,
                charge: true,
                ..Controls::default()
            },
        );

        let range = game.training.as_ref().unwrap();
        assert!(range.targets[3].flash > 0.0);
        assert!(range.targets[3].pos.x > moving.x);
        assert_eq!(range.total, u64::from(carbine::BASE_DAMAGE));
        assert_eq!(range.targets[0].flash, 0.0);
    }

    #[test]
    fn reload_training_layers_follow_socket() {
        let mut count = 0;
        for w in WeaponKind::ALL.into_iter().filter(|w| w.magazine_art().is_some() || *w == WeaponKind::S686) {
            let mut game = Box::new(Game::for_map(Map::Training));
            let caliber = AmmoCaliber::for_weapon(w).unwrap();
            game.player.inventory.clear();
            assert_eq!(game.player.inventory.add_item(InvItemKind::Ammo { caliber, count: 8 }), None);
            game.player.loadout = Loadout::single_weapon(w);
            game.player.apply_active_slot(true);
            game.player.carbine.set_rounds(0);
            let mut detached = false;
            let mut inserting = false;
            for tick in 0..480 {
                game.update(1. / 60., Controls {
                    reload: tick == 0,
                    aim_at: Some(AimTarget::Direction(-Vec2::X)),
                    ..Default::default()
                });
                let gun = &game.player.carbine;
                detached |= gun.magazine_detached();
                inserting |= gun.magazine_insertion().is_some();
                if tick > 0 && gun.reload_progress().is_none() { break; }
            }
            let gun = &game.player.carbine;
            assert!(detached && inserting && gun.reload_progress().is_none(), "{w:?}");
            let expected = gun.effective_capacity().min(8);
            assert_eq!(gun.rounds(), expected, "{w:?}");
            assert_eq!(game.player.inventory.ammo_count(caliber), 8 - expected as u16);
            assert_eq!(game.carbine_effects.magazines.len(), 1, "{w:?}");
            let spent = &game.carbine_effects.magazines[0];
            assert_eq!(spent.magazine_kind, Some(w));
            assert!(spent.magazine_left, "{w:?}");
            count += 1;
        }
        assert_eq!(count, 13);
    }

    #[test]
    fn carbine_reload_tilts_the_rifle_and_drops_one_magazine() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let _ = game.player.inventory.add_item(InvItemKind::Ammo {
            caliber: AmmoCaliber::Mm556,
            count: 30,
        });
        game.player.pos = vec2(240.0, 221.0);
        game.player.aim = Vec2::X;
        let dt = 1.0 / 60.0;
        game.update(
            dt,
            Controls {
                attack: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.carbine.rounds(), carbine::MAGAZINE_CAPACITY - 1);
        game.update(
            dt,
            Controls {
                reload: true,
                ..Controls::default()
            },
        );
        assert!(
            game.carbine_effects
                .sounds
                .iter()
                .any(|cue| matches!(cue, CarbineSound::ReloadStart))
        );
        let mut reload_cues = Vec::new();
        for _ in 0..18 {
            game.update(
                dt,
                Controls {
                    reload: true,
                    ..Controls::default()
                },
            );
            reload_cues.extend(game.carbine_effects.sounds.iter().copied());
        }
        assert!(game.player.weapon_pose(WeaponKind::Carbine).direction.y < -0.4);
        assert!(game.player.carbine.magazine_detached());
        assert_eq!(game.carbine_effects.magazines.len(), 1);
        assert!(game.carbine_effects.magazines[0].height > 0.0);

        for _ in 0..65 {
            game.update(dt, Controls::default());
            reload_cues.extend(game.carbine_effects.sounds.iter().copied());
        }
        assert_eq!(game.player.carbine.rounds(), carbine::MAGAZINE_CAPACITY);
        assert_eq!(
            game.player.weapon_pose(WeaponKind::Carbine).direction,
            Vec2::X
        );
        assert!(!game.player.carbine.magazine_detached());
        assert_eq!(game.carbine_effects.magazines.len(), 1);
        assert_eq!(game.carbine_effects.magazines[0].height, 0.0);
        assert!(
            reload_cues
                .iter()
                .any(|cue| matches!(cue, CarbineSound::MagazineImpact { .. }))
        );
        reload_cues.retain(|cue| {
            !matches!(
                cue,
                CarbineSound::CasingImpact { .. } | CarbineSound::MagazineImpact { .. }
            )
        });
        assert!(matches!(
            reload_cues.as_slice(),
            [
                CarbineSound::MagazineRelease,
                CarbineSound::MagazineInsert,
                CarbineSound::MagazineSeat
            ]
        ));
    }

    #[test]
    fn spear_stops_at_its_range_or_a_pillar() {
        for (start, range, expected) in [
            (vec2(76.0, 135.0), 27.0, 109.0),
            (vec2(76.0, 104.0), 200.0, 97.0),
        ] {
            let mut game = Game::new();
            game.player.pos = start;
            game.player.aim = Vec2::X;
            game.launch_spear(ThrowPower {
                speed: 290.0,
                range,
                damage: 4,
                tip_distance: 24.0,
            });
            for _ in 0..40 {
                game.update_spear_location(1.0 / 60.0, false);
                if matches!(game.spear_location, ThrowLocation::Dropped(_)) {
                    break;
                }
            }
            let ThrowLocation::Dropped(spear) = game.spear_location else {
                panic!("spear drops when the flight ends");
            };
            assert!((spear.grip.x + TIP_FROM_GRIP - expected).abs() < 2.1);
        }
    }

    #[test]
    fn a_left_press_with_charge_launches_through_the_normal_game_update() {
        let mut game = Game::new();
        game.player.aim = Vec2::X;
        for _ in 0..12 {
            game.update(
                1.0 / 60.0,
                Controls {
                    equip: Some(WeaponKind::Spear),
                    charge: true,
                    ..Controls::default()
                },
            );
        }
        assert!(
            game.player
                .spear
                .charge_fraction()
                .is_some_and(|charge| charge > 0.0)
        );
        game.update(
            1.0 / 60.0,
            Controls {
                attack: true,
                attack_pressed: true,
                charge: true,
                ..Controls::default()
            },
        );
        assert!(matches!(game.spear_location, ThrowLocation::Flying(_)));
        for _ in 0..70 {
            game.update(
                1.0 / 60.0,
                Controls {
                    attack: true,
                    attack_pressed: true,
                    charge: true,
                    ..Controls::default()
                },
            );
        }
        assert!(matches!(game.spear_location, ThrowLocation::Dropped(_)));
        assert!(game.player.spear.charge_fraction().is_none());
    }

    #[test]
    fn only_a_braced_spear_charge_reduces_turn_rate_by_ninety_eight_percent() {
        let mut walk = Game::new();
        let mut run = Game::new();
        let mut braced_walk = Game::new();
        let mut braced_charge = Game::new();
        let mut braced_stationary = Game::new();
        for game in [&mut braced_walk, &mut braced_charge, &mut braced_stationary] {
            game.player.weapon = Some(WeaponKind::Spear);
            for frame in 0..14 {
                game.player.spear.advance(0.02, true, frame == 0, false);
            }
        }
        let start = walk.player.aim;
        let target = walk.player.grip_origin() + Vec2::X * 100.0;
        for (game, run, movement, attack) in [
            (&mut walk, false, Vec2::X, false),
            (&mut run, true, Vec2::X, false),
            (&mut braced_walk, false, Vec2::X, true),
            (&mut braced_charge, true, Vec2::X, true),
            (&mut braced_stationary, true, Vec2::ZERO, true),
        ] {
            game.update_player(
                1.0 / 60.0,
                Controls {
                    run,
                    movement,
                    attack,
                    aim_at: Some(AimTarget::World(target)),
                    ..Controls::default()
                },
            );
        }
        let turned = |game: &Game| {
            start
                .perp_dot(game.player.aim)
                .atan2(start.dot(game.player.aim))
        };
        assert!((turned(&braced_charge) - turned(&walk) * 0.02).abs() < 0.0001);
        for game in [&run, &braced_walk, &braced_stationary] {
            assert!((turned(game) - turned(&walk)).abs() < 0.0001);
        }
        assert!(braced_charge.player.pos.x > walk.player.pos.x);
    }

    #[test]
    fn locomotion_jump_land_and_weapon_equip_emit_sound_cues() {
        let mut game = Game::for_map(Map::Training);
        approach_bench(&mut game, WeaponKind::Carbine);
        let dt = 1.0 / 60.0;
        let mut cues = Vec::new();

        game.update(
            dt,
            Controls {
                pick_up: true,
                jump: true,
                ..Controls::default()
            },
        );
        cues.extend(game.sounds.iter().copied());
        assert!(
            cues.iter()
                .any(|c| matches!(c, SoundCue::Equip(WeaponKind::Carbine)))
        );
        assert!(cues.iter().any(|c| matches!(c, SoundCue::Jump)));

        for _ in 0..60 {
            game.update(dt, Controls::default());
            cues.extend(game.sounds.iter().copied());
        }
        assert!(cues.iter().any(|c| matches!(c, SoundCue::Land)));

        game.player.pos = vec2(80.0, 248.0);
        cues.clear();
        for _ in 0..70 {
            game.update(
                dt,
                Controls {
                    movement: Vec2::X,
                    ..Controls::default()
                },
            );
            cues.extend(game.sounds.iter().copied());
        }
        assert!(
            cues.iter()
                .any(|c| matches!(c, SoundCue::Footstep { running: false }))
        );

        cues.clear();
        for _ in 0..45 {
            game.update(
                dt,
                Controls {
                    movement: Vec2::X,
                    run: true,
                    ..Controls::default()
                },
            );
            cues.extend(game.sounds.iter().copied());
        }
        assert!(
            cues.iter()
                .any(|c| matches!(c, SoundCue::Footstep { running: true }))
        );
    }

    #[test]
    fn dagger_and_spear_actions_emit_distinct_sound_cues() {
        let mut game = training_with_weapon(WeaponKind::Dagger);
        let dt = 1.0 / 60.0;
        let mut cues = Vec::new();

        // Dagger swing
        game.update(
            dt,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Controls::default()
            },
        );
        cues.extend(game.sounds.iter().copied());
        assert!(cues.iter().any(|c| matches!(c, SoundCue::DaggerSwing)));

        // Spear tap -> thrust
        cues.clear();
        approach_bench(&mut game, WeaponKind::Spear);
        game.update(
            dt,
            Controls {
                pick_up: true,
                attack: true,
                attack_pressed: true,
                ..Controls::default()
            },
        );
        cues.extend(game.sounds.iter().copied());
        game.update(dt, Controls::default());
        cues.extend(game.sounds.iter().copied());
        assert!(cues.iter().any(|c| matches!(c, SoundCue::SpearThrust)));
        for _ in 0..30 {
            game.update(dt, Controls::default());
        }

        // Spear hold -> brace
        cues.clear();
        for frame in 0..20 {
            game.update(
                dt,
                Controls {
                    attack: true,
                    attack_pressed: frame == 0,
                    ..Controls::default()
                },
            );
            cues.extend(game.sounds.iter().copied());
        }
        assert!(cues.iter().any(|c| matches!(c, SoundCue::SpearBrace)));
        game.update(dt, Controls::default());

        // Spear charge start, full charge, throw, wall hit, drop & pickup
        let mut combat = Game::new();
        combat.player.pos = vec2(76.0, 104.0);
        combat.player.aim = Vec2::X;
        cues.clear();
        for frame in 0..80 {
            combat.update(
                dt,
                Controls {
                    equip: (frame == 0).then_some(WeaponKind::Spear),
                    charge: true,
                    ..Controls::default()
                },
            );
            cues.extend(combat.sounds.iter().copied());
        }
        assert!(cues.iter().any(|c| matches!(c, SoundCue::SpearChargeStart)));
        assert!(cues.iter().any(|c| matches!(c, SoundCue::SpearChargeFull)));

        cues.clear();
        combat.update(
            dt,
            Controls {
                attack: true,
                attack_pressed: true,
                charge: true,
                ..Controls::default()
            },
        );
        cues.extend(combat.sounds.iter().copied());
        assert!(
            cues.iter()
                .any(|c| matches!(c, SoundCue::SpearThrow { power } if *power > 0.9))
        );

        for _ in 0..80 {
            combat.update(dt, Controls::default());
            cues.extend(combat.sounds.iter().copied());
        }
        assert!(
            cues.iter()
                .any(|c| matches!(c, SoundCue::SpearWallHit { .. }))
        );
        assert!(cues.iter().any(|c| matches!(c, SoundCue::SpearDrop { .. })));

        let ThrowLocation::Dropped(spear) = &combat.spear_location else {
            panic!("expected dropped spear");
        };
        combat.player.pos = spear.grip;
        combat.update(
            dt,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        assert!(
            combat
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::SpearPickup))
        );
    }

    #[test]
    fn carbine_dry_fire_aim_wall_hit_and_training_targets_emit_sound_cues() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        game.player.carbine.settings.set(Field::Offset, 0.0);
        let aim_time = game.player.carbine.settings[Field::AimTime];
        let dt = 1.0 / 60.0;

        // ADS aim sound
        game.update(
            aim_time,
            Controls {
                charge: true,
                ..Controls::default()
            },
        );
        assert!(
            game.sounds
                .iter()
                .any(|c| matches!(c, SoundCue::CarbineAim))
        );

        // Hit stationary target
        let fixed = game.training.as_ref().unwrap().targets[0].pos;
        game.player.pos = fixed + Vec2::Y * 60.0;
        game.update(
            dt,
            Controls {
                attack: true,
                charge: true,
                ..Controls::default()
            },
        );
        assert!(game.sounds.iter().any(|c| matches!(
            c,
            SoundCue::HitTrainingTarget {
                moving: false,
                heavy: false,
                ..
            }
        )));

        // Hit moving target
        for _ in 0..10 {
            game.update(dt, Controls::default());
        }
        let moving = game.training.as_ref().unwrap().targets[3].pos;
        game.player.pos = moving + Vec2::Y * 60.0;
        game.update(
            dt,
            Controls {
                attack: true,
                charge: true,
                ..Controls::default()
            },
        );
        assert!(game.sounds.iter().any(|c| matches!(
            c,
            SoundCue::HitTrainingTarget {
                moving: true,
                heavy: false,
                ..
            }
        )));

        // Empty mag -> dry fire
        for _ in 0..carbine::MAGAZINE_CAPACITY {
            game.update(
                dt,
                Controls {
                    attack: true,
                    ..Controls::default()
                },
            );
            for _ in 0..10 {
                game.update(dt, Controls::default());
            }
        }
        assert_eq!(game.player.carbine.rounds(), 0);
        game.update(
            dt,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Controls::default()
            },
        );
        assert!(
            game.sounds
                .iter()
                .any(|c| matches!(c, SoundCue::CarbineDryFire))
        );

        // Pillar wall hit in combat map
        let mut combat = Game::new();
        combat.player.pos = vec2(82.0, 104.0);
        combat.player.aim = Vec2::X;
        combat.update(
            dt,
            Controls {
                equip: Some(WeaponKind::Carbine),
                attack: true,
                ..Controls::default()
            },
        );
        assert!(
            combat
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::BulletWallHit { .. }))
        );
    }

    #[test]
    fn combat_waves_sentinels_player_hurt_victory_and_defeat_emit_sound_cues() {
        let mut game = Game::new();
        let dt = 1.0 / 60.0;
        let mut cues = Vec::new();

        // Wave 1 incoming + spawn
        for _ in 0..100 {
            game.update(dt, Controls::default());
            cues.extend(game.sounds.iter().copied());
        }
        assert!(cues.iter().any(|c| matches!(c, SoundCue::WaveIncoming)));
        assert!(cues.iter().any(|c| matches!(c, SoundCue::EnemySpawn)));
        assert_eq!(game.phase, Phase::Fighting);

        // Enemy hit & death + wave clear
        cues.clear();
        let mut sentinel = enemy_at(game.player.pos + Vec2::X * 85.0, 12);
        sentinel.kind = EnemyKind::Sentinel;
        game.enemies = vec![sentinel];
        game.player.aim = Vec2::X;
        game.update(
            dt,
            Controls {
                equip: Some(WeaponKind::Carbine),
                attack: true,
                ..Controls::default()
            },
        );
        cues.extend(game.sounds.iter().copied());
        assert!(cues.iter().any(|c| matches!(c, SoundCue::HitEnemy { .. })));

        // Sentinel windup -> fire -> player hurt / bolt impact
        game.enemies[0].cooldown = 0.0;
        game.player.pos = game.enemies[0].pos - Vec2::X * 90.0;
        for _ in 0..85 {
            game.update(dt, Controls::default());
            cues.extend(game.sounds.iter().copied());
        }
        assert!(
            cues.iter()
                .any(|c| matches!(c, SoundCue::SentinelWindup { .. }))
        );
        assert!(
            cues.iter()
                .any(|c| matches!(c, SoundCue::SentinelFire { .. }))
        );
        assert!(cues.iter().any(|c| matches!(c, SoundCue::PlayerHurt)));

        // Bolt wall impact
        let mut wall_bolt = Game::new();
        wall_bolt.phase = Phase::Fighting;
        let mut s = enemy_at(vec2(82.0, 104.0), 4);
        s.kind = EnemyKind::Sentinel;
        s.windup = 0.01;
        wall_bolt.enemies = vec![s];
        wall_bolt.player.pos = vec2(150.0, 104.0);
        let mut bolt_cues = Vec::new();
        for _ in 0..30 {
            wall_bolt.update(dt, Controls::default());
            bolt_cues.extend(wall_bolt.sounds.iter().copied());
        }
        assert!(
            bolt_cues
                .iter()
                .any(|c| matches!(c, SoundCue::BoltImpact { .. }))
        );

        // Kill last enemy -> WaveClear, and on wave 3 -> Victory
        let mut clear_game = Game::new();
        clear_game.phase = Phase::Fighting;
        clear_game.player.aim = Vec2::X;
        clear_game.enemies = vec![enemy_at(clear_game.player.pos + Vec2::X * 20.0, 1)];
        clear_game.update(
            dt,
            Controls {
                equip: Some(WeaponKind::Carbine),
                attack: true,
                ..Controls::default()
            },
        );
        assert!(
            clear_game
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::EnemyDeath { .. }))
        );
        assert!(
            clear_game
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::WaveClear))
        );

        clear_game.phase = Phase::Fighting;
        clear_game.wave = WAVES;
        clear_game.enemies = vec![enemy_at(clear_game.player.pos + Vec2::X * 20.0, 1)];
        clear_game.player.carbine.advance(0.2);
        clear_game.update(
            dt,
            Controls {
                attack: true,
                ..Controls::default()
            },
        );
        assert_eq!(clear_game.phase, Phase::Won);
        assert!(
            clear_game
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::Victory))
        );

        // Defeat
        let mut loss_game = Game::new();
        loss_game.phase = Phase::Fighting;
        loss_game.player.health = 1;
        loss_game.enemies = vec![enemy_at(loss_game.player.pos, 2)];
        loss_game.update(dt, Controls::default());
        assert_eq!(loss_game.phase, Phase::Lost);
        assert!(
            loss_game
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::PlayerHurt))
        );
        assert!(
            loss_game
                .sounds
                .iter()
                .any(|c| matches!(c, SoundCue::Defeat))
        );
    }

    #[test]
    fn jumping_shots_clear_low_cover_and_wood_breaks_while_stone_holds() {
        use crate::editor::Setup;
        use crate::editor::board::{Board, CellKind, MAX_SLOTS, center};
        use crate::editor::combat::{Level, Role, Slot};

        let cover_board = |cover: CellKind| {
            let mut board = Board::blank();
            board.set_cell(ivec2(7, 10), cover);
            board.set_cell(ivec2(8, 9), CellKind::Boundary);
            board.set_cell(ivec2(8, 11), CellKind::Boundary);
            board.set_cell(ivec2(9, 10), CellKind::Boundary);
            board
        };
        let mut slots: [Slot; MAX_SLOTS] =
            std::array::from_fn(|_| Slot::empty(ivec2(1, 1)));
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(5, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(8, 10),
            armor: ArmorLevel::None,
        };
        let make_setup = |board: Board| Setup {
            seed: 9,
            board,
            slots,
            fog_of_war: false,
            config: crate::editor::MatchConfig::default(),
            rules: crate::editor::combat::MatchRules::legacy(
                &slots,
                crate::editor::MatchConfig::default(),
            ),
        };
        let zero_spread = |gun: &mut Carbine| {
            gun.settings.set(Field::Offset, 0.0);
            gun.settings.set(Field::MuzzleSpread, 0.0);
            gun.settings.set(Field::AirSpread, 0.0);
            gun.settings.set(Field::IdleMax, 0.0);
            gun.settings.set(Field::IdleMin, 0.0);
        };
        let align_shooter = |g: &mut Game| {
            zero_spread(&mut g.player.carbine);
            g.player.pos = center(ivec2(5, 10));
            g.player.track_pointer(g.player.render_grip_origin() + Vec2::X * 96., 1., 1.);
            g.player.aim = Vec2::X;
        };
        let low_setup = make_setup(cover_board(CellKind::StoneLow));
        let mut game = Game::for_map(Map::Skirmish(low_setup));
        align_shooter(&mut game);
        let rival_pos = center(ivec2(8, 10));

        // Standing shot is blocked by StoneLow cover
        let initial_hp = game.battle.as_ref().unwrap().fighters[1]
            .as_ref()
            .unwrap()
            .hp;
        for f in 0..10 {
            game.update(
                1. / 60.,
                Controls {
                    attack: f == 0,
                    attack_pressed: f == 0,
                    ..Default::default()
                },
            );
        }
        assert!(game.player.carbine.rounds() < 30);
        assert_eq!(
            game.battle.as_ref().unwrap().fighters[1]
                .as_ref()
                .unwrap()
                .hp,
            initial_hp
        );
        assert_eq!(
            game.battle.as_ref().unwrap().board.cell_kind(ivec2(7, 10)),
            CellKind::StoneLow
        );

        // Jumping shot clears StoneLow cover and hits rival behind it
        let mut jump_shot = Game::for_map(Map::Skirmish(low_setup));
        align_shooter(&mut jump_shot);
        for f in 0..12 {
            jump_shot.update(
                1. / 60.,
                Controls {
                    jump: f == 0,
                    attack: f == 1,
                    attack_pressed: f == 1,
                    ..Default::default()
                },
            );
        }
        assert!(jump_shot.player.carbine.rounds() < 30);
        assert!(
            jump_shot.battle.as_ref().unwrap().fighters[1]
                .as_ref()
                .unwrap()
                .hp
                < initial_hp
        );

        // Tall obstacle (StoneHigh) still blocks bullets even when jumping
        let high_setup = make_setup(cover_board(CellKind::StoneHigh));
        let mut high_game = Game::for_map(Map::Skirmish(high_setup));
        align_shooter(&mut high_game);
        for f in 0..12 {
            high_game.update(
                1. / 60.,
                Controls {
                    jump: f == 0,
                    attack: f == 1,
                    attack_pressed: f == 1,
                    ..Default::default()
                },
            );
        }
        assert!(high_game.player.carbine.rounds() < 30);
        assert_eq!(
            high_game.battle.as_ref().unwrap().fighters[1]
                .as_ref()
                .unwrap()
                .hp,
            initial_hp
        );

        // Destructible WoodLow breaks from sustained gunfire and opens path/vision
        let mut wood_board = Board::blank();
        let wood_tile = ivec2(7, 10);
        wood_board.set_cell(wood_tile, CellKind::WoodLow);
        let wood_setup = make_setup(wood_board);
        let mut wood_game = Game::for_map(Map::Skirmish(wood_setup));
        zero_spread(&mut wood_game.player.carbine);
        wood_game.player.aim = Vec2::X;
        for f in 0..90 {
            wood_game.update(
                1. / 60.,
                Controls {
                    attack: true,
                    attack_pressed: f == 0,
                    ..Default::default()
                },
            );
            if wood_game.battle.as_ref().unwrap().board.cell_kind(wood_tile) == CellKind::Floor {
                break;
            }
        }
        assert_eq!(
            wood_game.battle.as_ref().unwrap().board.cell_kind(wood_tile),
            CellKind::Floor
        );
        assert!(wood_game.fog.as_ref().unwrap().can_see_point(
            &wood_game.battle.as_ref().unwrap().board,
            rival_pos
        ));
    }

    #[test]
    fn all_modes_enable_120_degree_vision() {
        let mut training = Game::for_map(Map::Training);
        assert!(training.scene_vision.is_some());
        training.player.aim = -Vec2::Y;
        training.refresh_fog();
        let vision = training.scene_vision.as_ref().unwrap();
        assert!(vision.can_see_point(training.map.obstacles(), training.player.pos - Vec2::Y * 40.0));
        assert!(!vision.can_see_point(training.map.obstacles(), training.player.pos + Vec2::Y * 40.0));

        let combat = Game::for_map(Map::Combat);
        assert!(combat.scene_vision.is_some());
    }

    #[test]
    fn repair_legacy_fire_and_burn() {
        let mut p = crate::profile::Profile::legacy();
        p.combat.max_hp = 100.;
        p.combat.regen_rate = 0.;
        p.combat.fire_dps = 20.;
        p.combat.burn_dps = 10.;
        p.combat.fire_tick_interval = 0.05;
        p.combat.burn_duration = 2.;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let mut g = Game::for_map(Map::Combat);
        g.phase = Phase::Incoming;
        g.countdown = 30.;
        g.grenades
            .detonate_immediate(GrenadeKind::Incendiary, g.player.pos, None, g.map);
        for expected in [0.90, 0.85] {
            for _ in 0..30 {
                g.update(1. / 60., Controls::default());
            }
            assert!((g.player_health_ratio() - expected).abs() < 0.01);
            g.grenades.fires.clear();
        }
    }

    #[test]
    fn repair_legacy_frag_damage() {
        let mut p = crate::profile::Profile::legacy();
        p.combat.max_hp = 100.;
        p.combat.frag_max_damage = 21.;
        p.combat.frag_min_damage = 21.;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let mut g = Game::for_map(Map::Combat);
        g.phase = Phase::Incoming;
        g.countdown = 30.;
        let pos = g.player.pos;
        g.grenades
            .spawn_throw_with_fuse(None, GrenadeKind::Frag, pos, pos, Vec2::ZERO, Some(0.05));
        for _ in 0..12 {
            g.update(1. / 60., Controls::default());
        }
        assert!((g.player_health_ratio() - 0.79).abs() < 0.001);
    }

    #[test]
    fn repair_legacy_damage_delay_cap_and_reset() {
        let mut p = crate::profile::Profile::legacy();
        p.combat.max_hp = 100.;
        p.combat.regen_delay = 1.;
        p.combat.regen_rate = 10.;
        p.combat.regen_cap = 83.;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let mut g = Game::for_map(Map::Combat);
        g.phase = Phase::Incoming;
        g.countdown = 30.;
        assert!(damage_points(
            &mut g.player,
            &mut g.sparks,
            g.time,
            21.,
            true
        ));
        let advance = |g: &mut Game, ticks| {
            for _ in 0..ticks {
                g.update(1. / 60., Controls::default());
            }
        };
        advance(&mut g, 72);
        assert!((g.player_health_ratio() - 0.81).abs() < 0.001);
        assert!(damage_points(
            &mut g.player,
            &mut g.sparks,
            g.time,
            3.,
            false
        ));
        advance(&mut g, 55);
        assert!(!g.is_player_regenerating());
        assert!((g.player_health_ratio() - 0.78).abs() < 0.001);
        advance(&mut g, 60);
        assert!((g.player_health_ratio() - 0.83).abs() < 0.001);
        assert!(!g.is_player_regenerating());
    }

    #[test]
    fn repair_zero_regen_legacy_combat() {
        let mut p = crate::profile::Profile::legacy();
        p.combat.regen_rate = 0.;
        p.combat.regen_cap = 10.;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let mut g = Game::for_map(Map::Combat);
        g.phase = Phase::Incoming;
        g.countdown = 30.;
        assert!(damage_player(&mut g.player, &mut g.sparks, g.time));
        for _ in 0..510 {
            g.update(1. / 60., Controls::default());
        }
        assert_eq!(g.player.health, 4);
        assert!(!g.is_player_regenerating());
    }

    #[test]
    fn combat_player_regenerates_health_after_five_seconds_out_of_combat() {
        let mut p = crate::profile::Profile::legacy();
        p.combat.regen_delay = 5.;
        p.combat.regen_rate = p.combat.max_hp / 15.;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let mut game = Game::for_map(Map::Combat);
        game.phase = Phase::Incoming;
        game.countdown = 30.0;
        assert!(damage_player(&mut game.player, &mut game.sparks, game.time));
        assert_eq!(game.player.health, MAX_HEALTH - 1);

        // Inside 5 seconds out of combat: still missing a heart.
        for _ in 0..4 * 60 + 50 {
            game.update(1.0 / 60.0, Controls::default());
        }
        assert_eq!(game.player.health, MAX_HEALTH - 1);
        assert!(!game.is_player_regenerating());

        // Past 5s + 3s heal interval: restores 1 heart cleanly.
        for _ in 0..3 * 60 + 20 {
            game.update(1.0 / 60.0, Controls::default());
        }
        assert_eq!(game.player.health, MAX_HEALTH);
        assert!((game.player_health_ratio() - 1.).abs() < 0.001);
    }

    #[test]
    fn slot_switch_takes_draw_time_and_scroll_wheel_debounces() {
        let mut game = training_with_weapon(WeaponKind::Carbine);
        let bench_pos = game.training.as_ref().unwrap().benches[WeaponKind::Shotgun as usize].pos;
        game.player.pos = bench_pos - Vec2::Y * 12.0;
        game.update(
            0.0,
            Controls {
                pick_up: true,
                ..Controls::default()
            },
        );
        // Picked up Shotgun into slot 1; Carbine is in slot 0.
        assert_eq!(game.player.loadout.active, 1);
        assert_eq!(game.player.weapon, Some(WeaponKind::Shotgun));

        // Rapid scroll bursts across 3 consecutive frames should switch only ONCE (1 -> 0).
        for _ in 0..3 {
            game.update(
                0.016,
                Controls {
                    scroll_slot: 1,
                    ..Controls::default()
                },
            );
        }
        assert_eq!(game.player.loadout.active, 0);
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));
        assert!(game.player.is_switching());

        // Attempting to fire before draw completes consumes 0 rounds.
        let before = game.player.carbine.rounds();
        game.update(
            0.016,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.carbine.rounds(), before);
        assert!(game.player.is_switching());

        // Advance past switch duration and verify firing works again.
        for _ in 0..25 {
            game.update(0.016, Controls::default());
        }
        assert!(!game.player.is_switching());
        game.update(
            0.016,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Controls::default()
            },
        );
        assert_eq!(game.player.carbine.rounds(), before - 1);
    }

    #[test]
    fn shotgun_pellets_spread_directly_from_muzzle_and_respect_barrel_cover() {
        // 1. Unobstructed shot: every pellet & tracer spreads cleanly outward from exact shotgun muzzle flash.
        let mut game = training_with_weapon(WeaponKind::Shotgun);
        game.player.pos = vec2(240.0, 200.0);
        game.player.aim = Vec2::X;
        game.player.facing_left = false;
        let aim_world = game.player.render_grip_origin() + Vec2::X * 120.0;
        game.update(
            1.0 / 60.0,
            Controls {
                attack: true,
                attack_pressed: true,
                aim_at: Some(AimTarget::World(aim_world)),
                ..Controls::default()
            },
        );
        let muzzle = game.carbine_effects.shots[0].muzzle;
        assert!(game.tracers.len() >= 4);
        for trace in &game.tracers {
            assert!(
                trace.from.distance(muzzle) < 0.75,
                "shotgun tracer {:?} must originate from muzzle {:?}",
                trace.from,
                muzzle
            );
        }
        let angles: Vec<f32> = game
            .tracers
            .iter()
            .map(|t| (t.to - t.from).angle_between(Vec2::X))
            .collect();
        let min_a = angles.iter().copied().fold(f32::INFINITY, f32::min);
        let max_a = angles.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(max_a - min_a > 0.05, "shotgun pellets should fan into a cone");

        // 2. Pillar right in front of shooter blocks shotgun even if barrel muzzle extends past it.
        let mut blocked = Game::new();
        blocked.player.pos = vec2(82.0, 104.0);
        blocked.player.aim = Vec2::X;
        blocked.enemies = vec![enemy_at(vec2(139.0, 104.0), 4)];
        blocked.update(
            1.0 / 60.0,
            Controls {
                equip: Some(WeaponKind::Shotgun),
                attack: true,
                attack_pressed: true,
                ..Controls::default()
            },
        );
        assert_eq!(blocked.enemies[0].health, health_units(4));
        assert!(blocked.tracers.is_empty());
    }

    #[test]
    fn pubg_inventory_capacity_store_equip_and_drop_to_ground() {
        let mut game = Game::for_map(Map::Training);
        assert_eq!(game.player.inventory.backpack, None);
        assert_eq!(
            game.player.inventory.max_capacity(),
            crate::inventory::BASE_CAPACITY
        );

        // Equip Lv.3 Backpack from Training stand via vicinity -> 300 capacity.
        let pack_stand = game.training.as_ref().unwrap().backpack_stands[2].pos;
        game.player.pos = pack_stand - Vec2::Y * 12.0;
        let pack_ref = game
            .vicinity_items()
            .into_iter()
            .find(|v| matches!(v.reference, VicinityRef::TrainingBackpackStand(_)))
            .expect("nearby backpack stand should appear in vicinity")
            .reference;
        assert!(game.inv_quick_move_vicinity(pack_ref));
        assert_eq!(game.player.inventory.backpack, Some(BackpackKind::Lv3));
        assert_eq!(game.player.inventory.max_capacity(), 300);

        // Stand beside Lv2 armor stand: quick-looting stores Lv2 armor (45 weight) into flat list by default,
        // and RMB from inventory equips it onto the body armor slot.
        let stand_pos = game.training.as_ref().unwrap().armor_stands[1].pos;
        game.player.pos = stand_pos - Vec2::Y * 12.0;
        let armor_entry = game
            .vicinity_items()
            .into_iter()
            .find(|v| matches!(v.display, VicinityDisplay::Item(InvItemKind::Armor(_))))
            .expect("nearby armor stand should appear in vicinity");
        assert!(game.inv_quick_move_vicinity(armor_entry.reference));
        assert_eq!(game.player.armor.level, ArmorLevel::None);
        let bag_armor_id = game.player.inventory.items[0].id;
        assert!(game.inv_quick_move_container(bag_armor_id));
        assert_eq!(game.player.armor.level, ArmorLevel::Lv2);

        // Quick-take Carbine into primary slot 1, Shotgun into primary slot 2, then Rifle goes into bag list.
        approach_bench(&mut game, WeaponKind::Carbine);
        let carbine_ref = game
            .vicinity_items()
            .into_iter()
            .find(|v| {
                matches!(
                    v.display,
                    VicinityDisplay::Item(InvItemKind::Weapon {
                        kind: WeaponKind::Carbine,
                        ..
                    })
                )
            })
            .unwrap()
            .reference;
        assert!(game.inv_quick_move_vicinity(carbine_ref));
        assert_eq!(
            game.player.loadout.slot(crate::grenade::SLOT_PRIMARY_1).map(|s| s.item),
            Some(SlotItem::Weapon(WeaponKind::Carbine))
        );

        approach_bench(&mut game, WeaponKind::Shotgun);
        let shotgun_ref = game
            .vicinity_items()
            .into_iter()
            .find(|v| {
                matches!(
                    v.display,
                    VicinityDisplay::Item(InvItemKind::Weapon {
                        kind: WeaponKind::Shotgun,
                        ..
                    })
                )
            })
            .unwrap()
            .reference;
        assert!(game.inv_quick_move_vicinity(shotgun_ref));
        assert_eq!(
            game.player.loadout.slot(crate::grenade::SLOT_PRIMARY_2).map(|s| s.item),
            Some(SlotItem::Weapon(WeaponKind::Shotgun))
        );

        approach_bench(&mut game, WeaponKind::Rifle);
        let rifle_ref = game
            .vicinity_items()
            .into_iter()
            .find(|v| {
                matches!(
                    v.display,
                    VicinityDisplay::Item(InvItemKind::Weapon {
                        kind: WeaponKind::Rifle,
                        ..
                    })
                )
            })
            .unwrap()
            .reference;
        assert!(game.inv_quick_move_vicinity(rifle_ref));
        assert_eq!(game.player.inventory.items.len(), 1);
        assert_eq!(game.player.inventory.used_capacity(), 55);

        // Sidearm slot enforces melee/pistol only and accepts Dagger/Pistol.
        assert!(
            game.inv_equip_to_slot(
                crate::grenade::SLOT_SIDEARM,
                InvItemKind::Weapon {
                    kind: WeaponKind::Carbine,
                    ammo: None,
                    attachments: crate::attachments::WeaponAttachments::new(),
                },
            )
            .is_err()
        );
        assert!(
            game.inv_equip_to_slot(
                crate::grenade::SLOT_SIDEARM,
                InvItemKind::Weapon {
                    kind: WeaponKind::Dagger,
                    ammo: None,
                    attachments: crate::attachments::WeaponAttachments::new(),
                },
            )
            .is_ok()
        );
        assert_eq!(
            game.player.loadout.slot(crate::grenade::SLOT_SIDEARM).map(|s| s.item),
            Some(SlotItem::Weapon(WeaponKind::Dagger))
        );

        // Quick-take Frag from rack gives 1 Frag into bag list by default, then RMB moves it into throwable slot.
        let rack_pos = game.training.as_ref().unwrap().grenade_racks[0].pos;
        game.player.pos = rack_pos - Vec2::Y * 12.0;
        let frag_ref = game
            .vicinity_items()
            .into_iter()
            .find(|v| {
                matches!(
                    v.display,
                    VicinityDisplay::Item(InvItemKind::Throwable {
                        kind: GrenadeKind::Frag,
                        ..
                    })
                )
            })
            .unwrap()
            .reference;
        assert!(game.inv_quick_move_vicinity(frag_ref));
        assert_eq!(game.player.loadout.slot(crate::grenade::SLOT_THROWABLE), None);
        let frag_id = game.player.inventory.items[1].id;
        assert!(game.inv_quick_move_container(frag_id));
        assert_eq!(
            game.player.loadout.slot(crate::grenade::SLOT_THROWABLE),
            Some(SlotEntry::throwable(GrenadeKind::Frag, 1))
        );

        // Dropping weapon, armor, and backpack spawns Training ground drops & recovers cleanly via vicinity.
        let taken_armor = game.inv_take_armor().expect("vest should come off cleanly");
        game.inv_drop_to_ground(InvItemKind::Armor(taken_armor));
        let taken_pack = game.inv_take_backpack().expect("pack should come off cleanly");
        game.inv_drop_to_ground(InvItemKind::Backpack(taken_pack));
        // Rifle (55 weight) exceeded BASE_CAPACITY (50) when backpack came off, so it also dropped cleanly.
        let range = game.training.as_ref().unwrap();
        assert_eq!(range.dropped_armor.len(), 1);
        assert_eq!(range.dropped_backpacks.len(), 1);
        assert_eq!(range.dropped.len(), 1);

        let drop_armor_ref = game
            .vicinity_items()
            .into_iter()
            .find(|v| matches!(v.reference, VicinityRef::TrainingGroundArmor(_)))
            .unwrap()
            .reference;
        assert!(matches!(
            game.inv_take_from_vicinity(drop_armor_ref),
            Some(InvItemKind::Armor(a)) if a.level == ArmorLevel::Lv2
        ));
    }
}

pub(crate) fn bolt_clearance(
    live_map: Map,
    from: Vec2,
    dir: Vec2,
    step_len: f32,
    height: f32,
) -> (f32, Option<Option<IVec2>>) {
    projectile_clearance(live_map, from, dir, step_len, height, 1.)
}

/// The airborne body uses the floor radius. A grounded target uses the animated
/// skin contour, with both endpoints projected at the round's flight height.
pub(crate) fn round_contact(
    from: Vec2,
    to: Vec2,
    height: f32,
    previous: Vec2,
    current: Vec2,
    radius: f32,
    contour: Option<(crate::hero::HeroFrame, crate::hero::HeroSkin, bool, f32)>,
) -> Option<f32> {
    if let Some((frame, skin, left, lift)) = contour {
        if lift <= 0. {
            let offset = Vec2::Y * height;
            return crate::hero::frame_contour_hit_fraction_skin(
                skin,
                frame,
                left,
                previous,
                current,
                from - offset,
                to - offset,
                0.75,
            );
        }
        if height <= crate::editor::board::LOW_OBSTACLE_HEIGHT && lift > 9. {
            return None;
        }
    }
    contact_fraction(from - previous, to - current, radius)
}

pub(crate) fn round_clearance(
    map: Map,
    from: Vec2,
    dir: Vec2,
    travel: f32,
    height: f32,
) -> (f32, Option<IVec2>) {
    let (open, obstacle) = projectile_clearance(map, from, dir, travel, height, 0.75);
    (open, obstacle.flatten())
}

// Stop at the last clear sample. A blocked sample itself may already be inside
// cover and must never extend the target sweep or become a visible endpoint.
fn projectile_clearance(
    map: Map, from: Vec2, dir: Vec2, travel: f32, height: f32, radius: f32,
) -> (f32, Option<Option<IVec2>>) {
    let steps = (travel / 2.0).ceil().max(1.0) as usize;
    let step = travel / steps as f32;
    for index in 0..=steps {
        let point = from + dir * (index as f32 * step);
        let clear = index.saturating_sub(1) as f32 * step;
        if !map.contains_world(point) {
            return (clear, Some(None));
        }
        if let Some(tile) = map.blocked_projectile(point, radius, height) {
            return (clear, Some(Some(tile)));
        }
    }
    (travel, None)
}

#[cfg(test)]
#[path = "play_trace.rs"]
mod play_trace;

#[cfg(all(test, feature="client"))]
#[test]
fn sight_projection_matrix() {
    let mut g = Game::new();
    let map=g.live_map();
    let p=&mut g.player;
    let mut worst=0f32;
    let mut count=0;
    for kind in [WeaponKind::Carbine,WeaponKind::Crossbow,WeaponKind::Shotgun].into_iter().chain(crate::weapon::FIREARMS.iter().map(|a|a.kind)) {
        p.equip(kind);
        p.carbine.spread_mult=0.;
        p.shotgun.spread_mult=0.;
        p.crossbow.spread_mult=0.;
        for i in 0..8 {
            for (h,moving,ads) in [(0.,false,false),(0.,true,false),(0.,false,true),(0.,true,true),(8.25,true,false)] {
                for state in [&mut p.carbine.aim,&mut p.shotgun.aim,&mut p.crossbow.aim]{
                    state.advance(2.,ads,h>0.,0.1);
                    state.set_movement(moving,false);
                }
                p.height=h;
                let d=Vec2::from_angle(i as f32*std::f32::consts::FRAC_PI_4);
                let cursor=p.render_grip_origin()+d*180.;
                p.aim=d;
                p.track_pointer(cursor,1.,1.);
                let mut check=|origin:Vec2,dir:Vec2|{
                    let delta=cursor+Vec2::Y*(GRIP_HEIGHT+h)-origin;
                    let error=dir.normalize().perp_dot(delta);
                    if kind==WeaponKind::Carbine && i==0 {println!("h={h} signed error={error}");}
                    worst=worst.max(error.abs());
                    count+=1;
                };
                match kind {
                    WeaponKind::Shotgun=>{let (_,m,..)=p.shell_origin(map);p.shell_pattern(p.aim,m,None,|o,v,_|check(o,v));}
                    WeaponKind::Crossbow=>{let pos=p.pos;p.launch_bolts(map,p.aim,|b|check(b.pos,b.vel));p.pos=pos;}
                    _=>{let (_,o,v,_)=p.launch_round(p.aim);check(o,v);}
                }
            }
        }
    }
    println!("{count} rays, worst={worst}");
    assert!(worst<0.003);
}

#[cfg(test)]
#[test]
fn wood_fire_gradual_spread_fire_ads_interrupt_and_jump_inertia_vault() {
    use crate::editor::{
        Level, MatchConfig, MatchRules, Role, Setup, Slot,
        board::{Board, CellKind, MAX_SLOTS, TILE, center},
        delta,
    };
    use crate::grenade::{GrenadeKind, GrenadeWorld};
    use crate::profile::Profile;

    // 1. Wood-floor fire: initial burst stays at normal radius, then slowly spreads up to 2x across wood planks.
    let valley = delta::map();
    let wood_tile = valley
        .homes
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 5 != 3)
        .find_map(|(_, &(x, y, w, h))| {
            let c = ivec2(x + w / 2, y + h / 2);
            (valley.board.cell_kind(c) == CellKind::Floor
                && valley.board.is_wood_floor(center(c)))
            .then_some(c)
        })
        .expect("wood floor room");
    let origin = center(wood_tile);
    let mut slots = [Slot::empty(ivec2(10, 10)); MAX_SLOTS];
    slots[0].role = Role::Human;
    slots[1] = Slot::empty(ivec2(20, 20));
    slots[1].role = Role::Bot(Level::Easy);
    let setup = Setup {
        seed: 1,
        board: valley.board,
        slots,
        fog_of_war: false,
        config: MatchConfig::default(),
        rules: MatchRules::legacy(&slots, MatchConfig::default()),
    };
    let map = Map::Skirmish(setup);
    let base_r = crate::balance::combat_balance().fire_spread_radius;
    let mut gw = GrenadeWorld::default();
    gw.detonate_immediate(GrenadeKind::Incendiary, origin, Some(0), map);
    // Right after initial burst (0.25s), only normal-radius patches are active.
    for _ in 0..5 {
        gw.step(map, 0.05);
    }
    let early_max = gw.fires[0]
        .active_patch_positions()
        .map(|p| p.distance(origin))
        .fold(0.0f32, f32::max);
    assert!(
        early_max <= base_r + 12.0,
        "initial burst should match normal radius {base_r}, got {early_max}"
    );
    // After creeping across wood planks (2.6s more), fire expands noticeably past base_r.
    for _ in 0..52 {
        gw.step(map, 0.05);
    }
    let late_max = gw.fires[0]
        .active_patch_positions()
        .map(|p| p.distance(origin))
        .fold(0.0f32, f32::max);
    assert!(
        late_max > early_max + 12.0 && late_max > base_r * 1.15,
        "wood floor fire should slowly creep wider: early={early_max}, late={late_max}"
    );

    // 2. Taking fire damage interrupts ADS even while still holding right-click.
    let mut board = Board::blank();
    let mut s2 = [Slot::empty(ivec2(3, 5)); MAX_SLOTS];
    s2[0] = Slot {
        role: Role::Human,
        weapon: WeaponKind::Carbine,
        tile: ivec2(5, 5),
        armor: crate::armor::ArmorLevel::None,
    };
    s2[1] = Slot {
        role: Role::Bot(Level::Easy),
        weapon: WeaponKind::Carbine,
        tile: ivec2(16, 16),
        armor: crate::armor::ArmorLevel::None,
    };
    board.set_cell(ivec2(8, 5), CellKind::StoneLow);
    let setup2 = Setup {
        seed: 7,
        board,
        slots: s2,
        fog_of_war: false,
        config: MatchConfig::default(),
        rules: MatchRules::legacy(&s2, MatchConfig::default()),
    };
    let p = Profile::factory();
    let mut g = Game::with_tuning(Map::Skirmish(setup2), p.tuning, p.targets, p.weapons);
    g.player.equip(WeaponKind::Carbine);
    let dt = 1.0 / 60.0;
    let ads_ctrl = Controls {
        charge: true,
        ..Controls::default()
    };
    // Scope fully in.
    for _ in 0..40 {
        g.update(dt, ads_ctrl);
    }
    assert!(g.player.carbine.aim.ready(), "player should be fully scoped before fire");
    // Detonate incendiary right under the player and advance until a fire damage tick hits.
    let me = g.player.pos;
    let mv = g.battle.as_ref().unwrap().map_view();
    g.battle
        .as_mut()
        .unwrap()
        .grenades
        .detonate_immediate(GrenadeKind::Incendiary, me, Some(1), mv);
    let mut interrupted = false;
    for _ in 0..35 {
        g.update(dt, ads_ctrl);
        if !g.player.carbine.aim.ready() && g.player.carbine.aim.pose_progress() == 0.0 {
            interrupted = true;
            break;
        }
    }
    assert!(interrupted, "fire damage tick must interrupt ADS even while holding RMB");

    // 3a. Jump inertia: takeoff moving +X, then holding -X + +Y mid-air cannot change direction.
    g.battle.as_mut().unwrap().grenades.fires.clear();
    g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().burn.clear();
    g.player.burn.clear();
    g.player.pos = center(ivec2(4, 10));
    g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = g.player.pos;
    g.player.remember_floor(g.live_map());
    let start_y = g.player.pos.y;
    g.update(
        dt,
        Controls {
            movement: Vec2::X,
            jump: true,
            ..Controls::default()
        },
    );
    assert!(g.player.height > 0.0);
    let mut prev_x = g.player.pos.x;
    for _ in 0..35 {
        if g.player.height <= 0.0 {
            break;
        }
        g.update(
            dt,
            Controls {
                movement: vec2(-1.0, 1.0).normalize(),
                ..Controls::default()
            },
        );
        assert!(g.player.pos.x >= prev_x - 0.001, "must keep +X inertia mid-air");
        assert!((g.player.pos.y - start_y).abs() < 0.01, "must not steer Y mid-air");
        prev_x = g.player.pos.x;
    }

    // 3a-2. Standing jump (zero takeoff velocity): holding directional keys mid-air must NOT move horizontally.
    for _ in 0..30 {
        g.update(dt, Controls::default());
        if g.player.height == 0.0 {
            break;
        }
    }
    let stand_origin = g.player.pos;
    g.update(
        dt,
        Controls {
            movement: Vec2::ZERO,
            jump: true,
            ..Controls::default()
        },
    );
    assert!(g.player.height > 0.0);
    for _ in 0..35 {
        if g.player.height <= 0.0 {
            break;
        }
        g.update(
            dt,
            Controls {
                movement: vec2(1.0, 1.0).normalize(),
                ..Controls::default()
            },
        );
        assert!(
            g.player.pos.distance(stand_origin) < 0.01,
            "standing jump must not allow mid-air directional steering: origin={stand_origin}, pos={}",
            g.player.pos
        );
    }

    // 3b. Smooth low-obstacle vault: jumping slightly short onto StoneLow glides smoothly over with ZERO backward bounce.
    let crate_tile = ivec2(8, 5);
    let crate_left = crate_tile.x as f32 * TILE;
    let crate_right = crate_left + TILE;
    g.player.pos = vec2(crate_left - 18.0, center(crate_tile).y);
    g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = g.player.pos;
    g.player.height = 0.0;
    g.player.vertical_speed = 0.0;
    g.player.vault_glide = 0.0;
    g.player.air_velocity = Vec2::ZERO;
    g.player.remember_floor(g.live_map());
    g.update(
        dt,
        Controls {
            movement: Vec2::X,
            jump: true,
            ..Controls::default()
        },
    );
    let mut max_x = g.player.pos.x;
    for _ in 0..80 {
        g.update(dt, Controls::default());
        assert!(
            g.player.pos.x >= max_x - 0.01,
            "vaulting over low obstacle must never bounce backward (pos={}, max={max_x})",
            g.player.pos.x
        );
        max_x = max_x.max(g.player.pos.x);
        if g.player.height == 0.0 && g.player.vault_glide == 0.0 {
            break;
        }
    }
    assert!(
        g.player.pos.x > crate_right,
        "player should smoothly finish vault on far side of StoneLow (pos={}, right={crate_right})",
        g.player.pos.x
    );
    assert!(!g.live_map().blocked(g.player.pos, PLAYER_RADIUS, 0.0));
}

#[cfg(test)]
#[test]
fn water_shallow_no_run_jump_into_deep_restore_weapon_and_muzzle_attachments() {
    use crate::attachments::AttachmentKind;
    use crate::carbine::{CarbineEffects, CarbineSound};
    use crate::editor::{
        Level, MatchConfig, MatchRules, Role, Setup, Slot,
        board::{MAX_SLOTS, TILE, center},
        delta,
    };
    use crate::profile::Profile;

    let valley = delta::map();
    // Find a shallow tile directly west of a deep tile, plus a nearby open dry land tile.
    let (shallow_tile, deep_tile) = (60..320)
        .flat_map(|y| (60..320).map(move |x| ivec2(x, y)))
        .find_map(|t| {
            let d = t + IVec2::X;
            let ok = delta::art(t.x, t.y) == b'~'
                && delta::art(d.x, d.y) == b'W'
                && !valley.board.wall(t)
                && !valley.board.wall(d);
            ok.then_some((t, d))
        })
        .expect("shallow -> deep horizontal pair");
    let land_tile = (60..320)
        .flat_map(|y| (60..320).map(move |x| ivec2(x, y)))
        .find(|&l| {
            !valley.board.water(center(l))
                && !valley.board.wall(l)
                && !valley.board.wall(l + IVec2::X)
                && !valley.board.water(center(l + IVec2::X))
        })
        .expect("open dry land tile");

    let mut slots = [Slot::empty(land_tile); MAX_SLOTS];
    slots[0] = Slot {
        role: Role::Human,
        weapon: WeaponKind::Carbine,
        tile: land_tile,
        armor: crate::armor::ArmorLevel::None,
    };
    slots[1] = Slot {
        role: Role::Bot(Level::Easy),
        weapon: WeaponKind::Carbine,
        tile: ivec2(10, 10),
        armor: crate::armor::ArmorLevel::None,
    };
    let setup = Setup {
        seed: 9,
        board: valley.board,
        slots,
        fog_of_war: false,
        config: MatchConfig::default(),
        rules: MatchRules::legacy(&slots, MatchConfig::default()),
    };
    let p = Profile::factory();
    let mut g = Game::with_tuning(Map::Skirmish(setup), p.tuning, p.targets, p.weapons);
    let dt = 1.0 / 60.0;

    // 1. Shallow water walk speed == land walk speed, and sprint (run=true) is disabled in shallow water.
    let land_start = center(land_tile);
    g.player.pos = land_start;
    g.update(
        dt,
        Controls {
            movement: Vec2::X,
            run: false,
            ..Controls::default()
        },
    );
    let land_walk_dx = g.player.pos.x - land_start.x;

    let shallow_start = center(shallow_tile);
    g.player.pos = shallow_start;
    g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = shallow_start;
    g.update(
        dt,
        Controls {
            movement: Vec2::X,
            run: true,
            ..Controls::default()
        },
    );
    let shallow_run_dx = g.player.pos.x - shallow_start.x;
    assert!(
        (shallow_run_dx - land_walk_dx).abs() < 0.02,
        "shallow water must walk at exact land walk speed (no sprint): land={land_walk_dx}, shallow={shallow_run_dx}"
    );

    // 2. Jumping from shallow water into deep water stays airborne across the boundary!
    let edge = vec2(deep_tile.x as f32 * TILE - 3.0, center(shallow_tile).y);
    g.player.pos = edge;
    g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = edge;
    g.player.height = 0.0;
    g.player.vertical_speed = 0.0;
    g.player.air_velocity = Vec2::ZERO;
    g.update(
        dt,
        Controls {
            movement: Vec2::X,
            jump: true,
            ..Controls::default()
        },
    );
    let mut crossed_deep_airborne = false;
    for _ in 0..20 {
        g.update(dt, Controls::default());
        if g.battle.as_ref().unwrap().board.deep(g.player.pos) && g.player.height > 1.0 {
            crossed_deep_airborne = true;
            break;
        }
    }
    assert!(
        crossed_deep_airborne,
        "jumping from shallow into deep water must not snap height to 0 mid-air"
    );

    // Finish landing into deep water -> cannot jump again once grounded in deep water, and primary is stowed.
    for _ in 0..60 {
        g.update(dt, Controls::default());
        if g.player.height == 0.0 {
            break;
        }
    }
    assert_eq!(g.player.height, 0.0);
    assert!(g.battle.as_ref().unwrap().board.deep(g.player.pos));
    assert_eq!(g.player.loadout.active, SLOT_SIDEARM, "primary weapon must stow in deep water");
    g.update(
        dt,
        Controls {
            jump: true,
            ..Controls::default()
        },
    );
    assert_eq!(g.player.height, 0.0, "must not be able to jump when grounded in deep water");

    // 3. Leaving deep water automatically restores the exact primary weapon held before entering!
    g.player.pos = center(shallow_tile);
    g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = g.player.pos;
    g.update(dt, Controls::default());
    assert_eq!(
        g.player.loadout.active, SLOT_PRIMARY_1,
        "leaving deep water must automatically restore previous primary weapon slot"
    );
    assert_eq!(g.player.weapon, Some(WeaponKind::Carbine));

    // 4. Muzzle attachments: MuzzleBrake & Suppressor shift bullet muzzle tip forward;
    //    Suppressor also eliminates muzzle flash and emits SuppressedShot audio.
    g.player.aim = Vec2::X;
    let (bare_shot, _, _, _) = g.player.launch_round(Vec2::X);
    let mut brake_effects = CarbineEffects::default();
    assert!(g.inv_install_attachment(SLOT_PRIMARY_1, AttachmentKind::MuzzleBrake).is_ok());
    let (brake_shot, _, _, _) = g.player.launch_round(Vec2::X);
    let brake_x = brake_shot.muzzle.x;
    assert!(
        brake_x > bare_shot.muzzle.x + 2.0,
        "compensator must shift muzzle forward"
    );
    assert!(!brake_shot.suppressed && brake_shot.intensity > 0.0);
    brake_effects.spawn(brake_shot);
    assert_eq!(brake_effects.shots.len(), 1);
    assert!(matches!(brake_effects.sounds.as_slice(), [CarbineSound::Shot]));

    let mut supp_effects = CarbineEffects::default();
    assert!(g.inv_install_attachment(SLOT_PRIMARY_1, AttachmentKind::Suppressor).is_ok());
    let (supp_shot, _, _, _) = g.player.launch_round(Vec2::X);
    assert!(
        supp_shot.muzzle.x > brake_x,
        "suppressor must shift muzzle further forward"
    );
    assert!(supp_shot.suppressed && supp_shot.intensity == 0.0);
    supp_effects.spawn(supp_shot);
    assert!(supp_effects.shots.is_empty(), "suppressor must eliminate muzzle flash");
    assert!(matches!(supp_effects.sounds.as_slice(), [CarbineSound::SuppressedShot]));
}

#[cfg(test)]
mod parity_tests {
    use super::*;
    use crate::{
        attachments::AttachmentKind::Laser,
        editor::{board::*, combat::survival},
        inventory::Medicine,
    };
    fn world(map: Map) -> Game {
        Game::with_tuning(
            map,
            Default::default(),
            Default::default(),
            Default::default(),
        )
    }
    #[test]
    fn inventory_audio_and_damage() {
        for mode in 0..3 {
            let mut g = world(match mode {
                0 => Map::Training,
                1 => Map::Skirmish(facility::setup()),
                _ => survival::solo(),
            });
            assert!(g.training.is_none());
            let b = g.battle.as_mut().unwrap();
            b.prep_timer = 0.;
            let f = b.fighters[0].as_mut().unwrap();
            f.hp = 20.;
            let pos = f.pos;
            g.player.inventory = PlayerInventory::new();
            assert_eq!(
                g.player.inventory.max_capacity(),
                crate::inventory::BASE_CAPACITY
            );
            g.player.loadout = Loadout::single_weapon(WeaponKind::Carbine);
            g.player.apply_active_slot(true);
            g.player.armor = ArmorState::NONE;
            for item in [
                InvItemKind::Backpack(BackpackKind::Lv1),
                InvItemKind::Backpack(BackpackKind::Lv3),
                InvItemKind::Attachment(Laser),
                InvItemKind::Armor(ArmorState::from_level(crate::armor::ArmorLevel::Lv3)),
                InvItemKind::Ammo {
                    caliber: AmmoCaliber::Mm556,
                    count: 11,
                },
            ] {
                assert!(g.receive_loot(item, pos));
            }
            assert_eq!(g.player.inventory.backpack, Some(BackpackKind::Lv3));
            assert_eq!(g.player.armor.level, crate::armor::ArmorLevel::Lv3);
            assert!(
                g.player
                    .loadout
                    .active_attachments()
                    .slots
                    .contains(&Some(Laser))
            );
            assert_eq!(
                g.player.sync_inventory_reserve(),
                Some((AmmoCaliber::Mm556, 11))
            );
            assert!(g.sounds.iter().any(|s| matches!(s, SoundCue::SpearPickup)));
            let mut hp = 20.;
            let speed = g.player.movement_speed(false, Vec2::X).0;
            for m in [
                Medicine::Bandage,
                Medicine::Kit,
                Medicine::Drink,
                Medicine::Drink,
            ] {
                let bag = &mut g.player.inventory;
                assert_eq!(bag.add_item(InvItemKind::Med(m, 1)), None);
                let id = bag.items.last().unwrap().id;
                g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().hp = hp;
                assert!(g.inv_quick_move_container(id));
                let bag = &mut g.player.inventory;
                let ticks = bag.treatment.using.unwrap().2;
                for _ in 0..ticks {
                    bag.tick_med(&mut hp, false);
                }
                assert!(bag.treatment.using.is_none());
                match m {
                    Medicine::Bandage => assert!(hp > 20.),
                    Medicine::Kit => assert_eq!(hp, 70.),
                    Medicine::Drink => assert!(bag.treatment.boost > 0),
                }
            }
            assert!(g.player.movement_speed(false, Vec2::X).0 > speed);
            for _ in 0..60 {
                g.player.inventory.tick_med(&mut hp, false);
            }
            assert!(hp > 70.);
            let b = g.battle.as_mut().unwrap();
            let tile = ivec2(10, 6);
            b.board.set_cell(tile, CellKind::WoodHigh);
            b.obstacle_hp[index(tile)] = CellKind::WoodHigh.max_hp();
            for _ in 0..2 {
                assert_eq!(b.damage_obstacle(tile, 1), (true, false));
            }
            assert_eq!(
                b.wounded_obstacles.iter().filter(|&&t| t == tile).count(),
                1
            );
        }
    }

    #[test]
    fn laser_range_walls_allies_and_stow() {
        let mut g = world(Map::Training);
        let b = g.battle.as_mut().unwrap();
        b.board = Board::blank();
        let p = &mut g.player;
        p.pos = center(ivec2(4, 4));
        p.aim = Vec2::X;
        p.facing_left = false;
        p.loadout = Loadout::single_weapon(WeaponKind::Carbine);
        p.apply_active_slot(true);
        assert!(b.laser(0, Some(p)).is_none());
        let slot = p.loadout.active;
        p.loadout.slot_attachments_mut(slot).unwrap().slots[Laser.slot().index()] = Some(Laser);
        let beam = b.laser(0, Some(p)).unwrap();
        assert!(!beam.hit);
        assert_eq!(
            beam.start.distance(beam.end),
            crate::laser::LASER_BEAM_RANGE
        );
        let wall = ivec2(9, 4);
        b.board.set_cell(wall, CellKind::StoneHigh);
        let hit = b.laser(0, Some(p)).unwrap();
        assert!(hit.hit);
        assert!((hit.end.x - 287.25).abs() < 0.01);
        let remote = b.fighters[1].as_mut().unwrap();
        remote.pos = p.pos + Vec2::X * 80.;
        remote.hp = 100.;
        remote.facing = Vec2::X;
        remote.loadout = p.loadout;
        let body = b.laser(0, Some(p)).unwrap();
        assert!(body.hit && (205. ..235.).contains(&body.end.x));
        assert!(b.laser(1, None).is_some());
        p.diving = true;
        assert!(b.laser(0, Some(p)).is_none());
        p.diving = false;
        p.weapon = None;
        assert!(b.laser(0, Some(p)).is_none());
    }
}

#[test]
fn parity_burning_interrupts_ads() {
    let mut g = Game::new();
    g.player.equip_fresh(WeaponKind::Carbine);
    g.player.carbine.aim.advance(2., true, false, 0.1);
    assert!(g.player.carbine.aim.ready());
    g.player.burn.remaining = 2.;
    for _ in 0..60 {
        g.update_player(
            1. / 60.,
            Controls {
                charge: true,
                ..Default::default()
            },
        );
    }
    assert_eq!(g.player.carbine.aim.pose_progress(), 0.);
}

#[test]
fn storm_damage_preserves_med_and_reload_while_burning_blocks_med_reload_jump() {
    use crate::armor::DamageSource;
    use crate::editor::{
        board::{Board, CellKind, MAX_SLOTS, TILE, center},
        combat::{KillCause, survival},
    };
    use crate::inventory::Medicine;

    let mut g = Game::with_tuning(
        survival::solo(),
        Default::default(),
        Default::default(),
        Default::default(),
    );
    let b = g.battle.as_mut().unwrap();
    b.board = Board::blank();
    b.prep_timer = 0.;
    let start = center(ivec2(10, 10));
    g.player.pos = start;
    g.player.last_clear_pos = start;
    b.fighters[0].as_mut().unwrap().pos = start;
    b.fighters[0].as_mut().unwrap().previous = start;
    b.fighters[0].as_mut().unwrap().hp = 40.;
    g.player.loadout = Loadout::single_weapon(WeaponKind::Carbine);
    g.player.apply_active_slot(true);
    g.player.carbine.set_rounds(10);
    let _ = g.player.inventory.add_item(InvItemKind::Ammo {
        caliber: AmmoCaliber::Mm556,
        count: 60,
    });
    let _ = g.player.inventory.add_item(InvItemKind::Med(Medicine::Kit, 2));
    let med_id = g
        .player
        .inventory
        .items
        .iter()
        .find(|e| matches!(e.kind, InvItemKind::Med(Medicine::Kit, _)))
        .unwrap()
        .id;

    // 1. Storm damage & bullet damage must NOT interrupt active medicine or active reload.
    assert!(g.inv_quick_move_container(med_id));
    assert!(g.player.inventory.treatment.using.is_some());
    assert!(g.player.carbine.start_reload());
    assert!(g.player.carbine.reload_progress().is_some());
    g.battle.as_mut().unwrap().score_hit_with_cause(
        0,
        0,
        500,
        Vec2::ZERO,
        DamageSource::Bullet,
        Some(KillCause::Storm),
        false,
    );
    g.battle.as_mut().unwrap().score_hit(
        1,
        0,
        500,
        Vec2::X,
        DamageSource::Bullet,
    );
    let dt = 1.0 / 60.0;
    g.update(dt, Controls::default());
    assert!(
        g.player.inventory.treatment.using.is_some(),
        "non-lethal storm/bullet damage must NOT cancel active medicine"
    );
    assert!(
        g.player.carbine.reload_progress().is_some(),
        "non-lethal storm/bullet damage must NOT cancel active reload"
    );

    // 2. Burning immediately cancels active medicine & active reload, and blocks starting med, reload, or jump.
    g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().burn.remaining = 2.0;
    g.player.burn.remaining = 2.0;
    g.update(
        dt,
        Controls {
            jump: true,
            reload: true,
            ..Controls::default()
        },
    );
    assert!(
        g.player.inventory.treatment.using.is_none(),
        "burning must cancel active medicine"
    );
    assert!(
        g.player.carbine.reload_progress().is_none(),
        "burning must cancel active reload"
    );
    assert_eq!(g.player.height, 0.0, "burning must block jumping");
    assert!(
        !g.inv_quick_move_container(med_id),
        "burning must block starting medicine"
    );

    // Also verify Shotgun & Crossbow cannot reload while burning.
    g.player.equip_fresh(WeaponKind::Shotgun);
    g.player.shotgun.rounds = 1;
    g.update(
        dt,
        Controls {
            reload: true,
            jump: true,
            ..Controls::default()
        },
    );
    assert!(!g.player.shotgun.loading(), "burning must block shotgun reload");
    assert_eq!(g.player.height, 0.0, "burning must block jump");

    g.player.equip_fresh(WeaponKind::Crossbow);
    g.player.crossbow.rounds = 0;
    g.update(
        dt,
        Controls {
            reload: true,
            attack_pressed: true,
            ..Controls::default()
        },
    );
    assert!(
        g.player.crossbow.reload_progress().is_none(),
        "burning must block crossbow reload and empty-click auto-reload"
    );

    // 3. Obstacle corner sliding: grazing a crate edge while moving +X slides smoothly around it,
    //    while hitting dead-center against a solid wall does not jitter or clip through.
    let mut board = Board::blank();
    board.set_cell(ivec2(12, 10), CellKind::StoneHigh);
    for y in 6..=14 {
        board.set_cell(ivec2(20, y), CellKind::StoneHigh);
    }
    let slots = [crate::editor::Slot::empty(ivec2(5, 5)); MAX_SLOTS];
    let map = Map::Skirmish(crate::editor::Setup {
        seed: 1,
        board,
        slots,
        fog_of_war: false,
        config: crate::editor::MatchConfig::default(),
        rules: crate::editor::MatchRules::legacy(&slots, crate::editor::MatchConfig::default()),
    });
    // Crate is tile (12, 10) => x in [384, 416], y in [320, 352].
    // Start just left of crate, 4px inside its bottom corner (y = 355, radius = 7 => overlaps by 4px).
    let mut pos = vec2(12.0 * TILE - PLAYER_RADIUS - 0.5, 11.0 * TILE + 3.0);
    for _ in 0..25 {
        pos = map.move_body(pos, vec2(2.5, 0.0), PLAYER_RADIUS, 0.0);
    }
    assert!(
        pos.x > 12.0 * TILE + 4.0,
        "grazing a crate corner must smoothly slide around and clear it, got pos={pos}"
    );
    assert!(!map.blocked(pos, PLAYER_RADIUS, 0.0));

    // Dead-center against the continuous vertical wall at x=20: must stop cleanly with zero Y drift.
    let wall_start = vec2(20.0 * TILE - PLAYER_RADIUS - 1.0, 10.5 * TILE);
    let mut wall_pos = wall_start;
    for _ in 0..10 {
        wall_pos = map.move_body(wall_pos, vec2(2.5, 0.0), PLAYER_RADIUS, 0.0);
    }
    assert!(
        (wall_pos.y - wall_start.y).abs() < 0.01,
        "dead-center wall collision must not drift vertically: {wall_pos}"
    );
    assert!(wall_pos.x < 20.0 * TILE - PLAYER_RADIUS + 0.01);
}
