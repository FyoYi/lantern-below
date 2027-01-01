pub mod facility;
mod human;
mod concealment;
pub mod survival;
pub mod guards;
use super::{
    ai::{
        self, BotBrain, BotDropAction, BotInput, BotView, ControlZoneInfo, CrateInfo, DropInfo,
        FireHazard, GrenadeThreat, IncomingShot, ShopSnapshot, TEAM_MSG_COOLDOWN,
        TEAM_MSG_HUD_TTL, TEAM_MSG_MAX_INBOX, TEAM_PACKET_BYTES, TeamMessage, TeamPacket,
        TeamState, VisibleEnemy, VisibleTeammate, WeaponClass,
    },
    board::{
        Board, CellKind, LOW_OBSTACLE_HEIGHT, MAX_SLOTS, ObstacleDamageKind, RADIUS, SIDE, TILE,
        center,
    },
    fog,
};
use crate::{
    ammo::AmmoCaliber,
    arena::{HEIGHT, Map, WIDTH},
    armor::{ArmorLevel, ArmorState, DamageSource},
    attachments::AttachmentKind,
    carbine::{Carbine, ShotOrigin},
    grenade::{self, BurnState, CrateItem, GrenadeKind, GrenadeWorld, Loadout, SlotEntry, SlotItem},
    gun_settings::{Field, GunSettings, Tuning},
    hero::{Footstep, HeroSkin},
    inventory::BackpackKind,
    shotgun::Shotgun,
    sound_print::{SoundEvent, SoundKind},
    spear::contact_fraction,
    weapon::{GRIP_HEIGHT, HEALTH_UNITS_PER_POINT, WeaponKind},
    weapon_settings::{MeleeField, MeleeProfile, Module, WeaponProfiles},
};
use crate::{carbine::CarbineSound, sound_cue::SoundCue};
use crate::sim_math::*;

const _: () = assert!(WeaponKind::ALL.len() <= 56);

#[derive(Clone, Copy)]
pub enum WeaponCue {
    Gun(CarbineSound),
    Action(SoundCue),
}

pub const HP: f32 = 100.;
pub fn max_hp() -> f32 {
    crate::balance::combat_balance().max_hp
}
#[allow(dead_code)]
pub const REGEN_DELAY: f32 = 5.0;
#[allow(dead_code)]
pub const REGEN_RATE: f32 = 0.8;
#[allow(dead_code)]
pub const RESPAWN_DELAY: f32 = 5.0;
#[allow(dead_code)]
pub const SPAWN_INVULN: f32 = 1.0;
pub const GROUND_DROP_TTL: f32 = 10.0;
pub const INTERACT_RADIUS: f32 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchMode {
    #[default]
    Elimination,
    LootDeathmatch,
    LoadoutDeathmatch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayMode {
    #[default]
    TeamDeathmatch,
    ControlPoint,
    Legacy,
    Survival,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamPreset {
    #[default]
    Solo,
    Duo,
    Squad,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnChoice {
    Point(usize),
    Ally(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchRules {
    pub play_mode: PlayMode,
    pub team_preset: TeamPreset,
    pub teams: [u8; MAX_SLOTS],
    pub zone_count: u8,
    pub human_throwable: GrenadeKind,
    pub spawn_point_count: u8,
}

impl Default for MatchRules {
    fn default() -> Self {
        Self {
            play_mode: PlayMode::TeamDeathmatch,
            team_preset: TeamPreset::Solo,
            teams: std::array::from_fn(|i| i as u8),
            zone_count: 1,
            human_throwable: GrenadeKind::Frag,
            spawn_point_count: 8,
        }
    }
}

#[derive(Clone, Copy)]
pub struct BattleRules {
    pub guards: bool,
    pub regen: bool,
    pub enemy_outline: bool,
    pub enemy_status: bool,
    pub enemy_radar: bool,
    pub ground_ttl: f32,
    pub ground_limit: Option<usize>,
    pub elimination: bool,
    pub sandbox: bool,
    pub use_crate_pool: bool,
}

impl MatchRules {
    pub fn battle(&self) -> BattleRules {
        let valley = self.play_mode == PlayMode::Survival;
        BattleRules {
            sandbox: false,
            use_crate_pool: false,
            guards: valley,
            regen: !valley,
            enemy_outline: !valley,
            enemy_status: !valley,
            enemy_radar: !valley,
            elimination: valley,
            ground_limit: (!valley).then_some(64),
            ground_ttl: if valley { f32::MAX } else { GROUND_DROP_TTL },
        }
    }

    pub fn legacy(slots: &[Slot; MAX_SLOTS], config: MatchConfig) -> Self {
        let _ = (slots, config);
        Self {
            play_mode: PlayMode::Legacy,
            team_preset: TeamPreset::Solo,
            teams: std::array::from_fn(|i| i as u8),
            zone_count: 1,
            human_throwable: GrenadeKind::Frag,
            spawn_point_count: 8,
        }
    }

    pub fn apply_for_board(&mut self, board: &Board, slots: &[Slot; MAX_SLOTS]) {
        self.apply_preset(slots);
        // Control scoring has exactly two counters. Large ruins still need two sides.
        if self.play_mode == PlayMode::ControlPoint && super::ruins::Ruin::identify(board).is_some() {
            let active = slots.iter().filter(|s| s.role != Role::Empty).count();
            for (rank, (i, _)) in slots.iter().enumerate().filter(|(_, s)| s.role != Role::Empty).enumerate() {
                self.teams[i] = u8::from(rank >= active.div_ceil(2));
            }
        }
    }

    pub fn apply_preset(&mut self, slots: &[Slot; MAX_SLOTS]) {
        if self.play_mode == PlayMode::Survival {
            let max_contestant_team = (MAX_SLOTS - 2) as u8; // Reserve MAX_SLOTS - 1 for stationary guards.
            let mut humans = Vec::new();
            let mut bots = Vec::new();
            for i in 0..guards::FIRST {
                match slots[i].role {
                    Role::Human => humans.push(i),
                    Role::Bot(_) | Role::Author(_) => bots.push(i),
                    Role::Empty => {}
                }
            }
            if bots.is_empty() {
                let n = humans.len().max(1);
                match self.team_preset {
                    TeamPreset::Solo => {
                        for (idx, &slot) in humans.iter().enumerate() {
                            self.teams[slot] = idx as u8;
                        }
                    }
                    TeamPreset::Duo => {
                        if humans.len() >= 4 {
                            for (idx, &slot) in humans.iter().enumerate() {
                                self.teams[slot] = (idx / 2) as u8;
                            }
                        } else {
                            self.team_preset = TeamPreset::Solo;
                            for (idx, &slot) in humans.iter().enumerate() {
                                self.teams[slot] = idx as u8;
                            }
                        }
                    }
                    TeamPreset::Squad => {
                        if humans.len() >= 8 {
                            for (idx, &slot) in humans.iter().enumerate() {
                                self.teams[slot] = (idx / 4) as u8;
                            }
                        } else if humans.len() >= 4 {
                            self.team_preset = TeamPreset::Duo;
                            for (idx, &slot) in humans.iter().enumerate() {
                                self.teams[slot] = (idx / 2) as u8;
                            }
                        } else {
                            self.team_preset = TeamPreset::Solo;
                            for (idx, &slot) in humans.iter().enumerate() {
                                self.teams[slot] = idx as u8;
                            }
                        }
                    }
                    TeamPreset::Custom => {
                        let max_team = (n as u8).saturating_sub(1).min(max_contestant_team);
                        for &slot in &humans {
                            self.teams[slot] = self.teams[slot].min(max_team);
                        }
                    }
                }
                return;
            }
            // Survival with bot backfill: NEVER assign any bot to a human player's team.
            match self.team_preset {
                TeamPreset::Solo => {
                    for (idx, &slot) in humans.iter().enumerate() {
                        self.teams[slot] = idx as u8;
                    }
                    let base = humans.len() as u8;
                    for (idx, &slot) in bots.iter().enumerate() {
                        self.teams[slot] = (base + idx as u8).min(max_contestant_team);
                    }
                }
                TeamPreset::Duo => {
                    for (idx, &slot) in humans.iter().enumerate() {
                        self.teams[slot] = (idx / 2) as u8;
                    }
                    let enemy_base = if humans.is_empty() {
                        0
                    } else {
                        ((humans.len() - 1) / 2 + 1) as u8
                    };
                    for (idx, &slot) in bots.iter().enumerate() {
                        self.teams[slot] = (enemy_base + (idx / 2) as u8).min(max_contestant_team);
                    }
                }
                TeamPreset::Squad => {
                    for (idx, &slot) in humans.iter().enumerate() {
                        self.teams[slot] = (idx / 4) as u8;
                    }
                    let enemy_base = if humans.is_empty() {
                        0
                    } else {
                        ((humans.len() - 1) / 4 + 1) as u8
                    };
                    for (idx, &slot) in bots.iter().enumerate() {
                        self.teams[slot] = (enemy_base + (idx / 4) as u8).min(max_contestant_team);
                    }
                }
                TeamPreset::Custom => {
                    let mut human_mask = 0u64;
                    let mut counts = [0usize; MAX_SLOTS];
                    let mut max_group = 1usize;
                    for &slot in &humans {
                        let t = self.teams[slot].min(max_contestant_team);
                        self.teams[slot] = t;
                        human_mask |= 1u64 << t;
                        counts[usize::from(t)] += 1;
                        max_group = max_group.max(counts[usize::from(t)]);
                    }
                    let group_size = max_group.clamp(1, 4);
                    let enemy_teams: Vec<u8> = (0..=max_contestant_team)
                        .filter(|&t| (human_mask & (1u64 << t)) == 0)
                        .collect();
                    for (idx, &slot) in bots.iter().enumerate() {
                        self.teams[slot] = enemy_teams[(idx / group_size) % enemy_teams.len()];
                    }
                }
            }
            return;
        }
        let active: Vec<usize> = (0..MAX_SLOTS)
            .filter(|&i| slots[i].role != Role::Empty)
            .collect();
        let n = active.len().max(1);
        if self.play_mode == PlayMode::ControlPoint {
            self.team_preset = TeamPreset::Squad;
            let use_quad = active.len() >= 8;
            let half = n.div_ceil(2);
            for (idx, &slot) in active.iter().enumerate() {
                self.teams[slot] = if use_quad {
                    (idx / 4) as u8
                } else {
                    u8::from(idx >= half)
                };
            }
            return;
        }
        match self.team_preset {
            TeamPreset::Solo => {
                for (idx, &slot) in active.iter().enumerate() {
                    self.teams[slot] = idx as u8;
                }
            }
            TeamPreset::Duo => {
                if active.len() >= 4 {
                    for (idx, &slot) in active.iter().enumerate() {
                        self.teams[slot] = (idx / 2) as u8;
                    }
                } else {
                    self.team_preset = TeamPreset::Solo;
                    for (idx, &slot) in active.iter().enumerate() {
                        self.teams[slot] = idx as u8;
                    }
                }
            }
            TeamPreset::Squad => {
                if active.len() >= 8 {
                    for (idx, &slot) in active.iter().enumerate() {
                        self.teams[slot] = (idx / 4) as u8;
                    }
                } else if active.len() >= 4 {
                    self.team_preset = TeamPreset::Duo;
                    for (idx, &slot) in active.iter().enumerate() {
                        self.teams[slot] = (idx / 2) as u8;
                    }
                } else {
                    self.team_preset = TeamPreset::Solo;
                    for (idx, &slot) in active.iter().enumerate() {
                        self.teams[slot] = idx as u8;
                    }
                }
            }
            TeamPreset::Custom => {
                let max_team = (n as u8).saturating_sub(1);
                for &slot in &active {
                    self.teams[slot] = self.teams[slot].min(max_team);
                }
            }
        }
    }
}

pub const AIRDROP_WEAPONS: &[WeaponKind] = &[
    WeaponKind::Frost,
    WeaponKind::Groza,
    WeaponKind::Mk14,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ShopItem {
    Weapon(WeaponKind),
    Armor(ArmorLevel),
    Throwable(GrenadeKind),
    Ammo,
}

#[derive(Clone, Copy, Debug)]
pub struct ControlZone {
    pub id: u32,
    pub pos: Vec2,
    pub radius: f32,
    pub remaining: f32,
    pub max_duration: f32,
    pub owner: Option<u8>,
    pub contested: bool,
    pub team_counts: [u8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchConfig {
    pub mode: MatchMode,
    pub target_kills: u16,
    pub crate_interval: u16,
    pub crate_count: u8,
    pub crate_pool: u64,
}

// Inject an airdrop gun only on the loopback test's authority thread after deployment.
// The production weapon picker and network validation keep their normal restrictions.
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_AIRDROP: std::cell::Cell<Option<WeaponKind>> = const { std::cell::Cell::new(None) };
}
#[cfg(test)]
impl Battle {
    pub(crate) fn test_airdrop(&mut self) {
        if self.prep_timer > 0. || TEST_AIRDROP.get().is_none() {
            return;
        }
        if let Some(f) = self.fighters[0].as_mut().filter(|f| f.alive()) {
            let w = TEST_AIRDROP.take().unwrap();
            assert!(AIRDROP_WEAPONS.contains(&w));
            f.slot.weapon = w;
            f.loadout = Loadout::single_weapon(w);
            f.arm = Arm::new(w, &self.tuning, &self.profiles);
        }
    }
}

pub fn skirmish_weapons() -> Vec<WeaponKind> {
    WeaponKind::ALL
        .into_iter()
        .filter(|k| !AIRDROP_WEAPONS.contains(k))
        .filter(|k| {
            k.magazine_fed()
                || matches!(
                    k,
                    WeaponKind::Shotgun
                        | WeaponKind::Crossbow
                        | WeaponKind::Dagger
                        | WeaponKind::Saber
                        | WeaponKind::Spear
                )
        })
        .collect()
}

// Preserve the original AI choice pool and seeded loot order. A designer
// may explicitly place a saber, including on a bot slot.
pub fn bot_weapons() -> Vec<WeaponKind> {
    skirmish_weapons()
        .into_iter()
        .filter(|&w| w != WeaponKind::Saber)
        .collect()
}
pub fn skirmish_crate_items() -> Vec<CrateItem> {
    let mut items: Vec<CrateItem> = skirmish_weapons()
        .into_iter()
        .map(CrateItem::Weapon)
        .collect();
    items.extend(GrenadeKind::ALL.into_iter().map(CrateItem::Throwable));
    items.extend(ArmorLevel::ALL_VESTS.into_iter().map(CrateItem::Armor));
    items
}

pub const fn weapon_bit(kind: WeaponKind) -> u64 {
    1u64 << (kind as usize)
}

pub const fn crate_item_bit(item: CrateItem) -> u64 {
    match item {
        CrateItem::Weapon(kind) => weapon_bit(kind),
        CrateItem::Throwable(kind) => 1u64 << (56 + kind as usize),
        CrateItem::Armor(level) => 1u64 << (59 + (level.tier().saturating_sub(1) as usize)),
    }
}

pub fn pool_contains_item(pool: u64, item: CrateItem) -> bool {
    (pool & crate_item_bit(item)) != 0
}

// Exclusions leave both original default masks and custom legacy pools intact.
pub const fn excluded_part(a: AttachmentKind) -> u64 {
    1u64 << (32 + a.index())
}
pub fn default_crate_pool() -> u64 {
    let mut mask = 0u64;
    for kind in skirmish_weapons() {
        if !matches!(kind, WeaponKind::Dagger | WeaponKind::Saber) {
            mask |= weapon_bit(kind);
        }
    }
    for g in GrenadeKind::ALL {
        mask |= crate_item_bit(CrateItem::Throwable(g));
    }
    for lv in ArmorLevel::ALL_VESTS {
        mask |= crate_item_bit(CrateItem::Armor(lv));
    }
    mask
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            mode: MatchMode::Elimination,
            target_kills: 100,
            crate_interval: 15,
            crate_count: 3,
            crate_pool: default_crate_pool(),
        }
    }
}

fn clamp_cam_axis(val: f32, world: f32, view: f32) -> f32 {
    if world + 16.0 <= view {
        (world - view) * 0.5
    } else {
        val.clamp(-8.0, world + 8.0 - view)
    }
}

fn initial_camera_offset(pos: Vec2, world_size: f32) -> Vec2 {
    let span = vec2(WIDTH, HEIGHT);
    vec2(
        clamp_cam_axis(pos.x - span.x * 0.5, world_size, span.x),
        clamp_cam_axis(pos.y - span.y * 0.5, world_size, span.y),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Easy,
    Medium,
    Hard,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Empty,
    Human,
    Bot(Level),
    Author(&'static str),
}
impl Role {
    pub const fn is_bot(self) -> bool {
        matches!(self, Self::Bot(_) | Self::Author(_))
    }

    pub const fn bot_level(self) -> Option<Level> {
        match self {
            Self::Bot(level) => Some(level),
            Self::Author(_) => Some(Level::Hard),
            Self::Empty | Self::Human => None,
        }
    }

    pub const fn author(self) -> Option<&'static str> {
        match self {
            Self::Author(name) => Some(name),
            Self::Empty | Self::Human | Self::Bot(_) => None,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub role: Role,
    pub weapon: WeaponKind,
    pub tile: IVec2,
    pub armor: ArmorLevel,
}
impl Slot {
    pub const fn empty(tile: IVec2) -> Self {
        Self {
            role: Role::Empty,
            weapon: WeaponKind::Carbine,
            tile,
            armor: ArmorLevel::None,
        }
    }
}

enum FiredShot {
    Gun(Vec2),
    BladeThrust(Vec2),
    BladeThrow {
        tip: Option<Vec2>,
        release_distance: f32,
        dir: Vec2,
        speed: f32,
        range: f32,
        damage: f32,
    },
}

enum Arm {
    Magazine(Carbine),
    Shells(Shotgun),
    Blade {
        profile: MeleeProfile,
        reach: f32,
        width: f32,
        damage: f32,
        interval: f32,
        cooldown: f32,
        throw_charge: f32,
        throw_cooldown: f32,
        braced: bool,
        brace_hit_cooldown: f32,
    },
}
impl Arm {
    fn new(kind: WeaponKind, tuning: &Tuning, profiles: &WeaponProfiles) -> Self {
        Self::new_with_ammo(kind, None, tuning, profiles)
    }

    fn new_with_ammo(
        kind: WeaponKind,
        ammo: Option<u8>,
        tuning: &Tuning,
        profiles: &WeaponProfiles,
    ) -> Self {
        if kind == WeaponKind::Shotgun {
            return Self::Shells(Shotgun::new(tuning.shotgun, None, ammo));
        }
        if kind == WeaponKind::Crossbow {
            let mut gun = Carbine::new(tuning.crossbow, None, ammo);
            gun.group = "crossbow";
            return Self::Magazine(gun);
        }
        if kind.magazine_fed() {
            let i = kind.asset_index();
            let mut gun = Carbine::new(i.map_or(tuning.carbine, |i| tuning.catalog[i]), None, ammo);
            gun.group = i.map_or("rifles", |i| crate::weapon::FIREARMS[i].group);
            if gun.group == "pistols" {
                gun.set_fire_mode(crate::gun_settings::FireMode::Single);
            }
            return Self::Magazine(gun);
        }
        let profile = profiles.melee(kind);
        let hit = profile.thrust();
        Self::Blade {
            profile,
            reach: hit.reach,
            width: hit.width,
            damage: if profile.enabled(Module::Thrust) {
                f32::from(hit.damage)
            } else {
                0.
            },
            interval: 0.30 * profile.value(MeleeField::ThrustTime) / 100.,
            cooldown: 0.,
            throw_charge: 0.,
            throw_cooldown: 0.,
            braced: false,
            brace_hit_cooldown: 0.,
        }
    }

    fn rounds(&self) -> Option<u8> {
        match self {
            Self::Magazine(g) => Some(g.rounds()),
            Self::Shells(g) => Some(g.rounds),
            Self::Blade { .. } => None,
        }
    }
    fn settings(&self) -> Option<GunSettings> {
        match self {
            Self::Magazine(g) => Some(g.settings),
            Self::Shells(g) => Some(g.settings),
            _ => None,
        }
    }
    fn melee_profile(&self) -> Option<MeleeProfile> {
        match self {
            Self::Blade { profile, .. } => Some(*profile),
            _ => None,
        }
    }
    fn range(&self) -> f32 {
        match self {
            Self::Blade { reach, .. } => *reach,
            _ => self.settings().unwrap()[Field::Range],
        }
    }
    fn is_reloading(&self) -> bool {
        match self {
            Self::Magazine(g) => g.reload_progress().is_some(),
            Self::Shells(g) => g.loading(),
            Self::Blade { .. } => false,
        }
    }
    fn is_aiming(&self) -> bool {
        match self {
            Self::Magazine(g) => g.is_aiming(),
            Self::Shells(g) => g.aim.ready(),
            Self::Blade {
                throw_charge,
                braced,
                ..
            } => *throw_charge > 0. || *braced,
        }
    }
    fn trigger(
        &mut self,
        input: BotInput,
        dir: Vec2,
        airborne: bool,
        dt: f32,
        saber: Option<&mut crate::weapon::Dagger>,
        mut emit: impl FnMut(WeaponCue),
    ) -> Option<FiredShot> {
        match self {
            Self::Blade {
                profile,
                cooldown,
                interval,
                throw_charge,
                throw_cooldown,
                braced,
                brace_hit_cooldown,
                ..
            } => {
                if let Some(blade) = saber {
                    let step = dt * 100. / profile.value(MeleeField::ThrustTime);
                    return (profile.enabled(Module::Thrust)
                        && blade.advance_blade(step, input.held, true))
                    .then_some(FiredShot::BladeThrust(dir));
                }
                *cooldown = (*cooldown - dt).max(0.);
                *throw_cooldown = (*throw_cooldown - dt).max(0.);
                *brace_hit_cooldown = (*brace_hit_cooldown - dt).max(0.);

                if input.melee_throw && *throw_cooldown <= 0. && profile.enabled(Module::Throw) {
                    *braced = false;
                    let charge_time = profile.value(MeleeField::Charge).max(0.05);
                    *throw_charge = (*throw_charge + dt / charge_time).min(1.0);
                    if input.pressed && *throw_charge >= 0.35 {
                        let frac = *throw_charge;
                        *throw_charge = 0.;
                        *throw_cooldown = 1.4;
                        let lerp = |min, max| {
                            profile.value(min) + (profile.value(max) - profile.value(min)) * frac
                        };
                        emit(WeaponCue::Action(SoundCue::SpearThrow { power: frac }));
                        return Some(FiredShot::BladeThrow {
                            tip: None,
                            release_distance: 0.,
                            dir,
                            speed: lerp(MeleeField::MinSpeed, MeleeField::MaxSpeed),
                            range: lerp(MeleeField::MinRange, MeleeField::MaxRange),
                            damage: lerp(MeleeField::MinDamage, MeleeField::MaxDamage),
                        });
                    }
                    return None;
                }
                *throw_charge = 0.;

                if input.melee_brace && input.run && profile.enabled(Module::Brace) {
                    if !*braced {
                        emit(WeaponCue::Action(SoundCue::SpearBrace));
                    }
                    *braced = true;
                    return None;
                }
                *braced = false;

                if input.held && *cooldown == 0. && profile.enabled(Module::Thrust) {
                    *cooldown = *interval;
                    Some(FiredShot::BladeThrust(dir))
                } else {
                    None
                }
            }
            Self::Magazine(g) => {
                let step = g.advance(dt);
                for (happened, cue) in [
                    (step.bolt_open, CarbineSound::BoltOpen),
                    (step.bolt_close, CarbineSound::BoltClose),
                    (step.magazine_released, CarbineSound::MagazineRelease),
                    (step.magazine_inserting, CarbineSound::MagazineInsert),
                    (step.magazine_seated, CarbineSound::MagazineSeat),
                ] {
                    if happened {
                        emit(WeaponCue::Gun(cue));
                    }
                }
                for _ in 0..step.rounds_inserted {
                    emit(WeaponCue::Action(SoundCue::SniperRoundLoad));
                }
                g.aim.set_movement(input.movement != Vec2::ZERO, input.run);
                g.aim
                    .advance(dt, input.ads, airborne, g.settings[Field::AimTime]);
                if step.queued_reload_started || (input.reload && g.start_reload()) {
                    emit(WeaponCue::Gun(CarbineSound::ReloadStart));
                }
                if g.fire_control.wants_shot(input.held, input.pressed) {
                    g.fire(dir).map(FiredShot::Gun)
                } else {
                    None
                }
            }
            Self::Shells(g) => {
                if let Some(cue) = g.advance(dt) {
                    emit(WeaponCue::Action(match cue {
                        crate::shotgun::Cue::Pump => SoundCue::ShotgunPump,
                        crate::shotgun::Cue::ShellLoaded => SoundCue::ShotgunShellLoad,
                    }));
                }
                g.aim.set_movement(input.movement != Vec2::ZERO, input.run);
                g.aim
                    .advance(dt, input.ads, airborne, g.settings[Field::AimTime]);
                if input.reload {
                    g.start_reload();
                }
                if g.fire_control.wants_shot(input.held, input.pressed) {
                    g.fire(dir).map(FiredShot::Gun)
                } else {
                    None
                }
            }
        }
    }
}

pub struct Fighter {
    pub patrol: guards::Patrol,
    pub diving: bool,
    pub oxygen: f32,
    drown: f32,
    pub(crate) cover: concealment::Cover,
    loot_owner: u64,
    death_batch: u64,
    pub melee: crate::spear::Spear,
    pub dagger: crate::weapon::Dagger,
    pub crossbow: Option<crate::crossbow::Crossbow>,
    pub grenade_hand: grenade::GrenadeHandState,
    fire_modes: [Option<crate::gun_settings::FireMode>; WeaponKind::ALL.len()],
    pub remote_pose: Option<crate::weapon::HeldPose>,
    pub slot: Slot,
    pub pos: Vec2,
    pub facing: Vec2,
    pub hp: f32,
    pub flash: f32,
    pub animation: crate::hero::HeroAnimation,
    pub previous: Vec2,
    lift: f32,
    vertical_speed: f32,
    air_velocity: Vec2,
    ice_velocity: Vec2,
    jump_cooldown: f32,
    last_hurt: f32,
    last_hurt_dir: Option<Vec2>,
    pub last_attack: f32,
    damage_window_timer: f32,
    damage_window_max: u32,
    pub respawn_timer: f32,
    pub invuln_timer: f32,
    pub pending_weapon: WeaponKind,
    pub camera_offset: Vec2,
    running: bool,
    velocity: Vec2,
    arm: Arm,
    next_trigger: f32,
    gun_trigger: Option<crate::gun_settings::ShotClock>,
    grenade_cooldown: f32,
    switch_cooldown: f32,
    stow_left: f32,
    drop_cooldown: f32,
    pub inventory: crate::inventory::PlayerInventory,
    pub loadout: Loadout,
    pub pre_water_slot: Option<usize>,
    pub armor: ArmorState,
    pub burn: BurnState,
    pub in_smoke: bool,
    pub smoke_blind: f32,
    brain: Box<BotBrain>,
    custom_bot: Option<Box<dyn crate::bots::sdk::BotController>>,
    last_bot_input: ai::BotInput,
    think_cooldown_ticks: u8,
    last_think_us: u32,
}
impl Fighter {
    pub(crate) fn save_inventory_rounds(&mut self) {
        if let Some(rounds) = self.arm.rounds() {
            self.loadout.set_active_ammo(rounds);
        }
    }

    pub fn finish_inventory_switch(&mut self, stow: f32) {
        self.reset_special();
        self.grenade_hand.reset();
        self.begin_switch(stow);
    }

    pub(crate) fn switch_left(&self) -> f32 {
        if self.hp > 0. { self.switch_cooldown } else { 0. }
    }
    fn fit_active(&mut self) {
        let kit = self.loadout.active_attachments();
        match &mut self.arm {
            Arm::Magazine(g) => g.fit_kit(kit),
            Arm::Shells(g) => g.fit_kit(kit),
            _ => {}
        }
    }

    fn begin_switch(&mut self, stow: f32) {
        self.fit_active();
        self.stow_left = self.stow_left.min(self.switch_cooldown).max(stow);
        self.switch_cooldown = self.stow_left + self.draw_duration();
    }
    fn draw_duration(&self) -> f32 {
        self.loadout
            .active_weapon()
            .and_then(|_| self.arm.settings())
            .map_or_else(
                || crate::game::Player::switch_duration_for(self.active_item()),
                |s| s[Field::DrawTime],
            )
    }
    fn restore_mode(&mut self) {
        self.fit_active();
        if let Some(ammo) = self.loadout.active_entry().and_then(|e| e.ammo) {
            match &mut self.arm {
                Arm::Magazine(g) => g.set_rounds(ammo),
                Arm::Shells(g) => g.rounds = ammo.min(g.effective_capacity()),
                _ => {}
            }
        }
        use crate::gun_settings::FireMode;
        let w = self.slot.weapon;
        if let Arm::Magazine(g) = &mut self.arm {
            let mode = self.fire_modes[w as usize].unwrap_or_else(|| {
                if w == WeaponKind::Carbine || g.group == "smgs" {
                    FireMode::Auto
                } else {
                    FireMode::Single
                }
            });
            g.set_fire_mode(mode);
        } else if let Arm::Shells(g) = &mut self.arm
            && let Some(mode) = self.fire_modes[w as usize]
        {
            g.fire_control.set_mode(mode, g.settings);
        }
    }
    pub fn cancel_trigger(&mut self) {
        if let Some(cb) = self.crossbow.as_mut() {
            cb.fire_control.cancel_burst();
        }
        match &mut self.arm {
            Arm::Magazine(g) => g.fire_control.cancel_burst(),
            Arm::Shells(g) => g.fire_control.cancel_burst(),
            Arm::Blade { .. } => {}
        }
    }

    pub fn reset_special(&mut self) {
        self.melee = Default::default();
        self.dagger = Default::default();
        self.crossbow = None;
    }
    pub fn active_item(&self) -> Option<SlotItem> {
        if self.diving || self.loadout.reserved(self.loadout.active) { return None; }
        self.loadout.active_item()
    }
    pub fn alive(&self) -> bool {
        self.hp > 0.
    }
    pub fn screen_rect(&self) -> Rect {
        Rect::new(self.camera_offset.x, self.camera_offset.y, WIDTH, HEIGHT)
    }
    pub fn jumping(&self) -> bool {
        self.lift > 0.
    }
    pub fn lift(&self) -> f32 {
        self.lift
    }

    pub fn velocity(&self) -> Vec2 {
        self.velocity
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn ammo_and_cap(&self) -> (u16, u16) {
        let rounds = self.arm.rounds().map_or(0, u16::from);
        let cap = self.arm.settings().map_or(0, |s| u16::from(s.capacity()));
        (rounds, cap)
    }

    pub fn fire_mode(&self) -> Option<crate::gun_settings::FireMode> {
        if let Some(cb) = &self.crossbow {
            return cb.fire_control.mode();
        }
        match &self.arm {
            Arm::Magazine(g) => g.fire_control.mode(),
            Arm::Shells(g) => g.fire_control.mode(),
            Arm::Blade { .. } => None,
        }
    }

    pub fn reserve_ammo(&self) -> Option<u16> {
        match &self.arm {
            Arm::Magazine(g) => g.reserve,
            Arm::Shells(g) => g.reserve,
            Arm::Blade { .. } => None,
        }
    }

    pub fn cycle_fire_mode(&mut self) -> bool {
        if let Some(cb) = &mut self.crossbow {
            return cb.fire_control.cycle(cb.settings);
        }
        match &mut self.arm {
            Arm::Magazine(g) => g.fire_control.cycle(g.settings),
            Arm::Shells(g) => g.fire_control.cycle(g.settings),
            Arm::Blade { .. } => false,
        }
    }

    pub fn is_reloading(&self) -> bool {
        self.crossbow
            .as_ref()
            .is_some_and(|cb| cb.reload_progress().is_some())
            || self.arm.is_reloading()
    }

    pub fn interrupt_ads(&mut self) {
        if let Some(cb) = &mut self.crossbow {
            cb.aim.interrupt();
        }
        match &mut self.arm {
            Arm::Magazine(g) => g.aim.interrupt(),
            Arm::Shells(g) => g.aim.interrupt(),
            Arm::Blade { .. } => {}
        }
    }

    pub fn aim_pose_val(&self) -> f32 {
        if let Some(cb) = &self.crossbow {
            return cb.aim.pose_progress();
        }
        match &self.arm {
            Arm::Magazine(g) => g.aim.pose_progress(),
            Arm::Shells(g) => g.aim.pose_progress(),
            Arm::Blade { .. } => 0.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_net_visual(
        &mut self,
        pos: Vec2,
        aim: Vec2,
        hp: f32,
        lift: f32,
        weapon: WeaponKind,
        throwable: Option<(GrenadeKind, u8)>,
        armor: ArmorState,
        running: bool,
        burning: bool,
        in_smoke: bool,
        invuln: bool,
        dt: f32,
        tuning: &Tuning,
        profiles: &WeaponProfiles,
    ) {
        if hp < self.hp - 0.05 && hp > 0.0 {
            self.flash = 0.14;
        } else {
            self.flash = (self.flash - dt).max(0.0);
        }
        let delta = pos - self.pos;
        let moved = delta.length_squared() > 0.01;
        let facing = if aim.length_squared() > 0.01 {
            aim.normalize()
        } else {
            self.facing
        };
        let backpedal = moved && delta.x * facing.x < -0.05;
        self.previous = self.pos;
        self.pos = pos;
        self.facing = facing;
        self.hp = hp;
        self.lift = lift;
        self.running = running;
        self.armor = armor;
        self.in_smoke = in_smoke;
        self.invuln_timer = if invuln { 0.8 } else { 0.0 };
        self.burn.remaining = if burning { 0.5 } else { 0.0 };
        if self.slot.weapon != weapon {
            self.slot.weapon = weapon;
            self.arm = Arm::new(weapon, tuning, profiles);
            let mut next_loadout = Loadout::single_weapon(weapon);
            if let Some((gk, cnt)) = throwable.filter(|(_, c)| *c > 0) {
                next_loadout.slots[grenade::SLOT_THROWABLE] = Some(SlotEntry::throwable(gk, cnt));
            }
            self.loadout = next_loadout;
        } else {
            self.loadout.slots[grenade::SLOT_THROWABLE] =
                throwable.filter(|(_, c)| *c > 0).map(|(gk, cnt)| SlotEntry::throwable(gk, cnt));
        }
        if dt > 0.0 {
            self.animation
                .advance_with_motion(dt, moved, running && moved, lift > 0.0, backpedal);
        }
    }
    pub fn is_regenerating(&self, now: f32) -> bool {
        self.hp > 0.
            && crate::balance::combat_balance().regen_rate > 0.
            && self.hp < crate::balance::combat_balance().regen_limit()
            && now - self.last_hurt >= crate::balance::combat_balance().regen_delay
    }
    #[cfg(test)]
    pub fn navigation(&self) -> (Option<usize>, Option<Vec2>, f32) {
        self.brain.navigation()
    }
    #[cfg(test)]
    pub fn known_enemy_position(&self) -> Option<Vec2> {
        self.brain.known_enemy_position()
    }
    #[cfg(test)]
    pub fn is_retreating(&self) -> bool {
        self.brain.is_retreating()
    }
    #[cfg(test)]
    pub fn is_peeking(&self) -> bool {
        self.brain.is_peeking()
    }
    #[cfg(test)]
    pub fn is_looting(&self) -> bool {
        self.brain.is_looting()
    }
    #[cfg(test)]
    pub fn opponent_profile(&self, slot: usize) -> (u32, f32, f32) {
        self.brain.opponent_profile(slot)
    }

    pub fn bow(&self) -> Option<&crate::crossbow::Crossbow> {
        self.crossbow.as_ref()
    }

    pub fn reload_phase(&self) -> Option<f32> {
        if let Some(cb) = &self.crossbow { return cb.reload_progress(); }
        match &self.arm {
            Arm::Magazine(g) => g.reload_progress(),
            Arm::Shells(g) => g.reload_progress(),
            Arm::Blade { .. } => None,
        }
    }

    #[cfg(feature = "client")]
    pub(crate) fn sync_remote_arm(&mut self, state: &crate::net::protocol::NetFighter) {
        self.dagger = state.dagger;
        self.crossbow = None;
        match &mut self.arm {
            Arm::Magazine(g) => {
                g.set_rounds(state.rounds);
                if self.slot.weapon == WeaponKind::Crossbow {
                    let mut cb = crate::crossbow::Crossbow::from_saved(g.settings, Some(state.rounds), None);
                    cb.sync_reload(state.reload);
                    cb.fire_anim = state.bow_anim;
                    self.crossbow = Some(cb);
                } else {
                    g.sync_action(state.reload, state.single_load, state.bolt);
                }
            }
            Arm::Shells(g) => {
                g.set_rounds(state.rounds);
                g.sync_reload(state.reload);
            }
            Arm::Blade { .. } => {}
        }
    }

    pub fn gun(&self) -> Option<&Carbine> {
        if let Arm::Magazine(g) = &self.arm {
            Some(g)
        } else {
            None
        }
    }
    pub fn shotgun(&self) -> Option<&Shotgun> {
        if let Arm::Shells(g) = &self.arm {
            Some(g)
        } else {
            None
        }
    }
    pub fn pose(&self) -> crate::weapon::HeldPose {
        if let Some(p) = self.remote_pose {
            return p;
        }
        let left = self.facing.x < 0.;
        let Some(kind) = self.loadout.active_weapon() else {
            return crate::weapon::HeldPose {
                direction: self.facing,
                offset: vec2(if left { -6.0 } else { 6.0 }, 2.0),
            };
        };
        let idle = kind.pose(self.facing, left, &Default::default(), 0.);
        if let Some(cb) = &self.crossbow {
            return cb.pose(idle, left);
        }
        if kind == WeaponKind::Saber && self.dagger.is_thrusting() {
            return kind.pose(self.facing, left, &self.dagger, self.arm.range());
        }
        if self.slot.role == Role::Human
            && let Arm::Blade { profile, .. } = &self.arm
            && (self.melee.charge_fraction().is_some()
                || self.melee.is_braced()
                || self.melee.is_thrusting()
                || self.dagger.is_thrusting())
        {
            return self.melee.pose(
                kind.pose(
                    self.facing,
                    left,
                    &self.dagger,
                    profile.value(MeleeField::Reach),
                ),
                self.facing,
                *profile,
            );
        }
        match &self.arm {
            Arm::Magazine(g) => g.pose(idle, left),
            Arm::Shells(g) => g.pose(idle, left),
            Arm::Blade {
                profile,
                interval,
                cooldown,
                throw_charge,
                braced,
                ..
            } => {
                if *throw_charge > 0. {
                    return crate::weapon::HeldPose {
                        direction: self.facing,
                        offset: self.facing * (5. - 11. * *throw_charge),
                    };
                }
                if *braced {
                    return crate::weapon::HeldPose {
                        direction: self.facing,
                        offset: self.facing
                            * (profile.value(MeleeField::BraceReach)
                                - crate::spear::TIP_FROM_GRIP),
                    };
                }
                let t = (1. - cooldown / interval).clamp(0., 1.);
                crate::weapon::HeldPose {
                    direction: self.facing,
                    offset: self.facing * (7. + 9. * (t * std::f32::consts::PI).sin()),
                }
            }
        }
    }
    pub fn ammo(&self) -> Option<(u8, u8)> {
        match &self.arm {
            Arm::Magazine(g) => Some((g.rounds(), g.settings.capacity())),
            Arm::Shells(g) => Some((g.rounds, g.settings.capacity())),
            _ => None,
        }
    }
}

pub struct Projectile {
    // Immutable launch point for human rounds. Snapshot position is updated separately.
    human_launch: Option<(Vec2, crate::gun_settings::Gun, u32, u16, WeaponKind)>,
    pub release_distance: f32,
    pub special: Option<WeaponKind>,
    pub owner: usize,
    pub pos: Vec2,
    pub dir: Vec2,
    pub traveled: f32,
    pub visible_after: f32,
    pub owner_is_human: bool,
    pub range: f32,
    pub speed: f32,
    pub damage: f32,
    pub width: f32,
    pub height: f32,
    pub settings: Option<GunSettings>,
    pub source: DamageSource,
}
pub struct Trail {
    pub from: Vec2,
    pub to: Vec2,
    pub age: f32,
    pub height: f32,
    pub is_player: bool,
}
#[derive(Default, Clone, Copy)]
pub struct MatchStats {
    pub damage: u32,
    pub eliminations: u16,
    pub deaths: u16,
    pub eliminated_by: Option<(usize, f32)>,
    pub environment: Option<(KillCause, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillCause {
    Weapon(WeaponKind),
    Frag,
    Incendiary,
    Melee,
    Storm,
    Drowning,
}
impl KillCause {
    pub fn environmental(self) -> bool {
        matches!(self, Self::Storm | Self::Drowning)
    }
}

#[derive(Clone, Copy)]
pub struct KillEvent {
    pub killer: usize,
    pub victim: usize,
    pub cause: KillCause,
    pub time: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interaction {
    Recover(usize),
    Door(IVec2),
    Crate(usize),
    Ground(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropItem {
    Med(crate::inventory::Medicine,u8),
    Slot(SlotEntry),
    Armor(ArmorState),
    Backpack(BackpackKind),
    Ammo { caliber: AmmoCaliber, count: u16 },
    Attachment(AttachmentKind),
}

#[derive(Clone, Copy)]
pub struct GroundDrop {
    pub death: Option<(u64, u64)>,
    // A combat throw remains reserved to its owner, outside ordinary loot and backpacks.
    pub landing: Option<(usize, Vec2, f32)>,
    pub id: u32,
    pub origin: Vec2,
    pub pos: Vec2,
    pub item: DropItem,
    pub ttl: f32,
    pub age: f32,
}

impl GroundDrop {
    fn rack(&self) -> bool {
        self.death.is_none() && self.landing.is_none() && self.ttl == f32::MAX
    }
}

#[derive(Clone, Copy)]
pub struct SupplyCrate {
    pub id: u32,
    pub tile: IVec2,
    pub pos: Vec2,
    pub age: f32,
}

pub struct Battle {
    pub survival: Option<survival::Round>,
    ruin: Option<super::ruins::Ruin>,
    pub facility: Option<Box<facility::Facility>>,
    pub board: Board,
    pub board_version: u32,
    pub shattered: Vec<(u16, f32)>,
    ai_tick_counter: u32,
    pub config: MatchConfig,
    pub rules: MatchRules,
    tuning: Tuning,
    pub(crate) profiles: WeaponProfiles,
    pub obstacle_hp: Vec<u16>,
    pub scorched: std::collections::HashSet<IVec2>,
    pub visible_lasers: Vec<crate::laser::Beam>,
    pub wounded_obstacles: Vec<IVec2>,
    pub destroyed_tiles: Vec<IVec2>,
    fire_env_accum: f32,
    pub stats: [MatchStats; MAX_SLOTS],
    streak: [u16; MAX_SLOTS],
    pub kill_feed: Vec<KillEvent>,
    pub fighters: [Option<Fighter>; MAX_SLOTS],
    pub drops: Vec<GroundDrop>,
    pub crates: Vec<SupplyCrate>,
    pub zones: Vec<ControlZone>,
    pub team_scores: [f32; MAX_SLOTS],
    pub gold: [u32; MAX_SLOTS],
    gold_accum: [f32; MAX_SLOTS],
    pub owned_weapon: [WeaponKind; MAX_SLOTS],
    pub weapon_lockout: [[u8; 64]; MAX_SLOTS],
    spawned_weapon: [WeaponKind; MAX_SLOTS],
    pub pending_armor: [ArmorLevel; MAX_SLOTS],
    pub pending_throwable: [Option<GrenadeKind>; MAX_SLOTS],
    pub pending_ammo_packs: [u8; MAX_SLOTS],
    pub human_respawn_ammo_packs: u8,
    pub human_skin: HeroSkin,
    pub server_authoritative: bool,
    inventory_slot: Option<usize>,
    pickup_source: Option<GroundDrop>,
    pub slot_skins: [HeroSkin; MAX_SLOTS],
    pub slot_names: [Option<String>; MAX_SLOTS],
    seats: [Option<Box<human::HumanSeat>>; MAX_SLOTS],
    pub human_inputs: [Option<BotInput>; MAX_SLOTS],
    human_deploy_requested: bool,
    human_deploy_requested_slots: [bool; MAX_SLOTS],
    human_initial_deploy: bool,
    human_initial_deploy_slots: [bool; MAX_SLOTS],
    last_team_msg_at: [f32; MAX_SLOTS],
    pending_team_msgs: Vec<TeamMessage>,
    delivered_team_msgs: Vec<TeamMessage>,
    pub team_chat_log: Vec<TeamMessage>,
    pub grenades: GrenadeWorld,
    pub trails: Vec<Trail>,
    pub cues: Vec<(usize, WeaponCue)>,
    pub world_cues: Vec<SoundCue>,
    pub sound_events: Vec<SoundEvent>,
    pub impacts: Vec<(usize, usize, u32)>,
    pub fire_hurt_slots: [bool; MAX_SLOTS],
    pub human_respawned: Option<(Vec2, Vec2, WeaponKind)>,
    pub time: f32,
    observed_slot: usize,
    last_damage: f32,
    crate_timer: f32,
    zone_beacon_timer: f32,
    rng_state: u64,
    next_entity_id: u32,
    bullets: Vec<Projectile>,
    spread_seed: u64,
    pub(crate) launches: [u32; MAX_SLOTS],
    pub(crate) paths: Vec<crate::net::protocol::NetTrail>,
    pub spawn_points: Vec<IVec2>,
    pub marks: [Option<Vec2>; MAX_SLOTS],
    pub selected_spawn: [Option<SpawnChoice>; MAX_SLOTS],
    pub prep_timer: f32,
    pub prep_ready: [bool; MAX_SLOTS],
    bot_prep_delay: [f32; MAX_SLOTS],
}
impl Battle {
    #[cfg(test)]
    pub fn new(
        board: Board,
        slots: [Slot; MAX_SLOTS],
        tuning: &Tuning,
        profiles: &WeaponProfiles,
    ) -> Self {
        Self::new_with_config(board, slots, MatchConfig::default(), 0, tuning, profiles)
    }

    pub fn new_with_config(
        board: Board,
        slots: [Slot; MAX_SLOTS],
        config: MatchConfig,
        seed: u64,
        tuning: &Tuning,
        profiles: &WeaponProfiles,
    ) -> Self {
        let rules = MatchRules::legacy(&slots, config);
        Self::new_with_rules(board, slots, config, rules, seed, tuning, profiles)
    }

    pub fn from_setup(setup: super::Setup, tuning: &Tuning, profiles: &WeaponProfiles) -> Self {
        Self::new_with_rules(
            setup.board,
            setup.slots,
            setup.config,
            setup.rules,
            setup.seed,
            tuning,
            profiles,
        )
    }

    pub fn new_with_rules(
        mut board: Board,
        mut slots: [Slot; MAX_SLOTS],
        mut config: MatchConfig,
        mut rules: MatchRules,
        seed: u64,
        tuning: &Tuning,
        profiles: &WeaponProfiles,
    ) -> Self {
        board.reset_house_state();
        // Old presets could place a spawn on a threshold that used to be floor.
        for i in 0..slots.len() {
            let t = slots[i].tile;
            if slots[i].role != Role::Empty && board.material_is(t, b'd') {
                if let Some(p) = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y].into_iter()
                    .map(|d| t + d).find(|&p| !board.wall(p)
                        && slots.iter().all(|s| s.role == Role::Empty || s.tile != p)) {
                    slots[i].tile = p;
                }
            }
        }
        if rules.play_mode != PlayMode::Legacy {
            rules.apply_for_board(&board, &slots);
            config.mode = match rules.play_mode {
                PlayMode::TeamDeathmatch => MatchMode::LoadoutDeathmatch,
                PlayMode::ControlPoint => MatchMode::LoadoutDeathmatch,
                PlayMode::Survival => MatchMode::Elimination,
                PlayMode::Legacy => config.mode,
            };
        }
        let bal = crate::balance::combat_balance();
        let mut obstacle_hp = vec![0u16; crate::editor::board::CELLS];
        let side = board.side() as i32;
        for y in 0..side {
            for x in 0..side {
                let tile = ivec2(x, y);
                obstacle_hp[y as usize * SIDE + x as usize] = board.obstacle_max_hp(tile);
            }
        }
        let world_size = board.size();
        let arena_center = Vec2::splat(world_size / 2.);
        let mut owned_weapon = [WeaponKind::Pistol; MAX_SLOTS];
        for slot in &mut slots {
            if AIRDROP_WEAPONS.contains(&slot.weapon) {
                slot.weapon = WeaponKind::Carbine;
            }
        }
        let spawned_weapon: [WeaponKind; MAX_SLOTS] =
            std::array::from_fn(|i| slots[i].weapon);
        let pending_armor = [ArmorLevel::None; MAX_SLOTS];
        let mut pending_throwable = [None; MAX_SLOTS];
        let pending_ammo_packs = [0u8; MAX_SLOTS];
        let mut gold = [0u32; MAX_SLOTS];
        let mut human_initial_deploy = false;
        let prep_phase = rules.play_mode == PlayMode::Survival
            || !cfg!(test) && rules.play_mode != PlayMode::Legacy;
        let mut init_rng = seed ^ 0x9e37_79b9_7f4a_7c15;
        if init_rng == 0 {
            init_rng = 1;
        }
        let active_players = slots.iter().filter(|s| s.role != Role::Empty).count().max(2);
        let spawn_points = if rules.play_mode == PlayMode::Legacy {
            Vec::new()
        } else {
            preview_random_spawn_points(&board, active_players, seed)
        };
        let mut selected_spawn: [Option<SpawnChoice>; MAX_SLOTS] = [None; MAX_SLOTS];
        let prep_ready = if prep_phase {
            [false; MAX_SLOTS]
        } else {
            [true; MAX_SLOTS]
        };
        let mut bot_prep_delay = [0.0f32; MAX_SLOTS];
        if prep_phase {
            for i in 0..MAX_SLOTS {
                match slots[i].role {
                    Role::Empty => {}
                    Role::Human => {
                        if !spawn_points.is_empty() {
                            selected_spawn[i] = Some(SpawnChoice::Point(0));
                        }
                    }
                    Role::Bot(_) | Role::Author(_) => {
                        init_rng = init_rng
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        bot_prep_delay[i] = 1.0 + ((init_rng % 26) as f32) * 0.1;
                    }
                }
            }
        } else if !spawn_points.is_empty() {
            let mut team_pt: [Option<usize>; MAX_SLOTS] = [None; MAX_SLOTS];
            let mut next_pt = (init_rng as usize) % spawn_points.len();
            for i in 0..MAX_SLOTS {
                if slots[i].role == Role::Empty {
                    continue;
                }
                let t = usize::from(rules.teams[i]).min(MAX_SLOTS - 1);
                let pt = match team_pt[t] {
                    Some(existing) => existing,
                    None => {
                        let chosen = next_pt % spawn_points.len();
                        team_pt[t] = Some(chosen);
                        next_pt += 1;
                        chosen
                    }
                };
                selected_spawn[i] = Some(SpawnChoice::Point(pt));
            }
        }

        let ruin = super::ruins::Ruin::identify(&board).filter(|_| !spawn_points.is_empty());
        if let Some(map) = ruin {
            let active = (0..MAX_SLOTS).filter(|&i| slots[i].role != Role::Empty).collect();
            let order = map.deployment(&rules.teams, active);
            for (idx, i) in order.into_iter().enumerate() {
                selected_spawn[i] = Some(SpawnChoice::Point(idx));
                slots[i].tile = spawn_points[idx];
            }
        }
        if rules.play_mode==PlayMode::Survival && board.survey().is_some() {
            for i in guards::FIRST..MAX_SLOTS {
                if slots[i].role==Role::Empty {
                    slots[i]=Slot{tile:ivec2(192,192),weapon:WeaponKind::Carbine,role:Role::Bot(Level::Hard),armor:ArmorLevel::Lv1};
                    rules.teams[i] = (MAX_SLOTS - 1) as u8;
                }
            }
        }
        let fighters = std::array::from_fn(|i| {
            let mut slot = slots[i];
            if slot.role == Role::Empty {
                return None;
            }
            match rules.play_mode {
                PlayMode::TeamDeathmatch => {
                    slot.armor = ArmorLevel::Lv1;
                    if slot.role == Role::Human {
                        pending_throwable[i] = Some(rules.human_throwable);
                        human_initial_deploy = true;
                    }
                }
                PlayMode::ControlPoint => {
                    slot.weapon = WeaponKind::Pistol;
                    slot.armor = ArmorLevel::None;
                    owned_weapon[i] = WeaponKind::Pistol;
                    gold[i] = bal.cp_start_gold;
                }
                PlayMode::Legacy | PlayMode::Survival => {
                    owned_weapon[i] = slot.weapon;
                }
            }
            slots[i] = slot;
            let spawn = center(slot.tile);
            let bot_mode = config.mode;
            let custom_bot = match slot.role {
                _ if rules.play_mode == PlayMode::Survival => None,
                Role::Bot(level) => crate::bots::create_bot_for_difficulty(
                    bot_mode,
                    level,
                    crate::bots::sdk::BotContext {
                        id: i,
                        spawn,
                        level,
                        seed,
                    },
                ),
                Role::Author(author) => crate::bots::create_bot_for_mode(
                    author,
                    bot_mode,
                    crate::bots::sdk::BotContext {
                        id: i,
                        spawn,
                        level: Level::Hard,
                        seed,
                    },
                ),
                Role::Human | Role::Empty => None,
            };
            let mut loadout = Loadout::single_weapon(slot.weapon);
            if rules.play_mode == PlayMode::TeamDeathmatch && slot.role == Role::Human {
                loadout.slots[grenade::SLOT_THROWABLE] =
                    Some(SlotEntry::throwable(rules.human_throwable, 1));
            }
            owned_weapon[i] = slot.weapon;
            let initial_hp = if (rules.play_mode == PlayMode::TeamDeathmatch && slot.role == Role::Human)
                || prep_phase
            {
                0.0
            } else {
                max_hp()
            };
            static NEXT_OWNER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            Some(Fighter {
                patrol:Default::default(),
                diving:false, oxygen:1., drown:0.,
                cover: Default::default(),
                loot_owner: NEXT_OWNER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                death_batch: 0,
                slot,
                pos: spawn,
                facing: (arena_center - spawn).try_normalize().unwrap_or(Vec2::X),
                velocity: Vec2::ZERO,
                hp: initial_hp,
                flash: 0.,
                animation: Default::default(),
                previous: spawn,
                lift: 0.,
                vertical_speed: 0.,
                air_velocity: Vec2::ZERO,
                ice_velocity: Vec2::ZERO,
                jump_cooldown: 0.,
                last_hurt: -100.,
                last_hurt_dir: None,
                last_attack: -100.,
                damage_window_timer: 0.,
                damage_window_max: 0,
                respawn_timer: 0.,
                invuln_timer: 0.,
                pending_weapon: slot.weapon,
                camera_offset: initial_camera_offset(spawn, world_size),
                running: false,
                arm: Arm::new(slot.weapon, tuning, profiles),
                next_trigger: 0.,
                gun_trigger: None,
                grenade_cooldown: 0.,
                switch_cooldown: 0.,
                stow_left: 0.,
                drop_cooldown: 0.,
                grenade_hand: Default::default(),
                fire_modes: [None; WeaponKind::ALL.len()],
                melee: Default::default(),
                dagger: Default::default(),
                crossbow: None,
                remote_pose: None,
                inventory: Default::default(),
                loadout,
                pre_water_slot: None,
                armor: ArmorState::from_level(slot.armor),
                burn: BurnState::default(),
                in_smoke: false,
                smoke_blind: 0.,
                brain: Box::new(BotBrain::new(i, spawn)),
                custom_bot,
                last_bot_input: ai::BotInput::default(),
                think_cooldown_ticks: if cfg!(test) { 0 } else { (i % 3) as u8 },
                last_think_us: 0,
            })
        });
        let rng_state = seed ^ 0x9e37_79b9_7f4a_7c15;
        let crate_timer = (f32::from(config.crate_interval.max(1)) * 0.4).min(5.0);
        let mut battle = Self {
            ruin,
            facility: None,
            board,
            board_version: 0,
            shattered: Vec::new(),
            ai_tick_counter: 0,
            config,
            rules,
            tuning: *tuning,
            profiles: profiles.clone(),
            obstacle_hp,
            scorched: Default::default(),
            visible_lasers: Vec::new(),
            wounded_obstacles: Vec::new(),
            destroyed_tiles: Vec::new(),
            fire_env_accum: 0.0,
            fighters,
            stats: [MatchStats::default(); MAX_SLOTS],
            streak: [0; MAX_SLOTS],
            kill_feed: Vec::new(),
            drops: Vec::new(),
            crates: Vec::new(),
            zones: Vec::new(),
            team_scores: [0.0; MAX_SLOTS],
            gold,
            gold_accum: [0.0; MAX_SLOTS],
            owned_weapon,
            weapon_lockout: [[0; 64]; MAX_SLOTS],
            spawned_weapon,
            pending_armor,
            pending_throwable,
            pending_ammo_packs,
            human_respawn_ammo_packs: 0,
            human_skin: HeroSkin::Default,
            server_authoritative: false,
            inventory_slot: None,
            pickup_source: None,
            slot_skins: std::array::from_fn(|i| HeroSkin::for_role(slots[i].role)),
            slot_names: std::array::from_fn(|_| None),
            seats: std::array::from_fn(|_| None),
            human_inputs: [None; MAX_SLOTS],
            human_deploy_requested: false,
            human_deploy_requested_slots: [false; MAX_SLOTS],
            human_initial_deploy,
            human_initial_deploy_slots: std::array::from_fn(|i| {
                rules.play_mode == PlayMode::TeamDeathmatch && slots[i].role == Role::Human
            }),
            last_team_msg_at: [-10.0; MAX_SLOTS],
            pending_team_msgs: Vec::new(),
            delivered_team_msgs: Vec::new(),
            team_chat_log: Vec::new(),
            grenades: GrenadeWorld::default(),
            trails: Vec::new(),
            cues: Vec::new(),
            world_cues: Vec::new(),
            sound_events: Vec::new(),
            impacts: Vec::new(),
            fire_hurt_slots: [false; MAX_SLOTS],
            human_respawned: None,
            time: 0.,
            observed_slot: 0,
            last_damage: 0.,
            crate_timer,
            zone_beacon_timer: 0.4,
            rng_state: if rng_state == 0 { 1 } else { rng_state },
            next_entity_id: 1,
            bullets: Vec::new(),
            spread_seed: seed,
            launches: [0; MAX_SLOTS],
            paths: Vec::new(),
            spawn_points,
            marks: [None; MAX_SLOTS],
            selected_spawn,
            prep_timer: if prep_phase { 15.0 } else { 0.0 },
            prep_ready,
            bot_prep_delay,
            survival: None,
        };
        if !prep_phase {
            for i in 0..MAX_SLOTS {
                match battle.rules.play_mode {
                    PlayMode::TeamDeathmatch => {
                        if let Some(f) = battle.fighters[i].as_ref()
                            && f.slot.role.is_bot()
                        {
                            battle.init_tdm_bot_loadout(i);
                        }
                    }
                    PlayMode::ControlPoint | PlayMode::Legacy | PlayMode::Survival => {
                        if PlayMode::Legacy == battle.rules.play_mode
                            && battle.fighters[i]
                                .as_ref()
                                .is_some_and(|f| f.custom_bot.is_some())
                        {
                            battle.apply_custom_initial_loadout(i, true);
                        }
                    }
                }
            }
        }
        if battle.rules.play_mode == PlayMode::ControlPoint {
            let zone_n = usize::from(battle.rules.zone_count.clamp(1, 3));
            for _ in 0..zone_n {
                battle.spawn_control_zone(None);
            }
        }
        if rules.play_mode == PlayMode::Survival {
            battle.init_survival(seed);
        }
        battle
    }

    pub fn team_of(&self, slot: usize) -> u8 {
        self.rules.teams.get(slot).copied().unwrap_or(slot as u8)
    }

    pub fn same_team(&self, a: usize, b: usize) -> bool {
        a == b
            || (self.rules.battle().guards && a >= guards::FIRST && b >= guards::FIRST)
            || (self.rules.play_mode != PlayMode::Legacy && self.team_of(a) == self.team_of(b))
    }

    pub fn has_multi_member_teams(&self) -> bool {
        if self.rules.play_mode == PlayMode::ControlPoint {
            return true;
        }
        let seats = match self.rules.play_mode {
            PlayMode::Survival => guards::FIRST,
            PlayMode::TeamDeathmatch => MAX_SLOTS,
            _ => return false,
        };
        let mut counts = [0u8; MAX_SLOTS];
        for i in 0..seats {
            if self.fighters[i].is_some() {
                let t = usize::from(self.team_of(i)).min(MAX_SLOTS - 1);
                counts[t] += 1;
                if counts[t] >= 2 {
                    return true;
                }
            }
        }
        false
    }

    pub fn team_kills(&self, team: u8) -> u16 {
        let mut sum = 0u16;
        for i in 0..MAX_SLOTS {
            if self.fighters[i].is_some() && self.team_of(i) == team {
                sum = sum.saturating_add(self.stats[i].eliminations);
            }
        }
        sum
    }

    pub fn team_damage(&self, team: u8) -> u32 {
        let mut sum = 0u32;
        for i in 0..MAX_SLOTS {
            if self.fighters[i].is_some() && self.team_of(i) == team {
                sum = sum.saturating_add(self.stats[i].damage);
            }
        }
        sum
    }

    pub fn team_deaths(&self, team: u8) -> u16 {
        let mut sum = 0u16;
        for i in 0..MAX_SLOTS {
            if self.fighters[i].is_some() && self.team_of(i) == team {
                sum = sum.saturating_add(self.stats[i].deaths);
            }
        }
        sum
    }

    pub fn active_teams(&self) -> Vec<u8> {
        let mut teams = Vec::new();
        for i in 0..MAX_SLOTS {
            if self.fighters[i].is_some() {
                let t = self.team_of(i);
                if !teams.contains(&t) {
                    teams.push(t);
                }
            }
        }
        teams.sort_unstable();
        teams
    }

    pub fn winning_team(&self) -> Option<u8> {
        let teams = self.active_teams();
        if teams.is_empty() {
            return None;
        }
        match self.rules.play_mode {
            PlayMode::ControlPoint => teams
                .into_iter()
                .max_by(|&a, &b| {
                    self.team_scores[usize::from(a)]
                        .total_cmp(&self.team_scores[usize::from(b)])
                        .then_with(|| self.team_kills(a).cmp(&self.team_kills(b)))
                        .then_with(|| self.team_damage(a).cmp(&self.team_damage(b)))
                        .then_with(|| b.cmp(&a))
                }),
            PlayMode::TeamDeathmatch => teams
                .into_iter()
                .max_by_key(|&t| {
                    (
                        self.team_kills(t),
                        self.team_damage(t),
                        u16::MAX.saturating_sub(self.team_deaths(t)),
                    )
                }),
            PlayMode::Legacy | PlayMode::Survival => self.winner().map(|w| self.team_of(w)),
        }
    }

    fn init_tdm_bot_loadout(&mut self, slot: usize) {
        let available = self.unlocked_weapons_for(slot);
        let teammate_weapons = self.teammate_weapons_for(slot);
        let (chosen_weapon, chosen_throwable) = {
            let Some(f) = self.fighters[slot].as_ref() else {
                return;
            };
            let fallback = available.first().copied().unwrap_or(WeaponKind::Carbine);
            let weapon = if let Some(custom) = f.custom_bot.as_ref() {
                let mut pick = custom.choose_tdm_respawn_weapon(
                    f.slot.role.bot_level().unwrap_or(Level::Medium),
                    &self.board,
                    &available,
                    &teammate_weapons,
                    fallback,
                    &self.stats,
                );
                if !available.contains(&pick) {
                    pick =
                        custom.choose_initial_weapon(&self.board, self.config.mode, &available, fallback);
                }
                if available.contains(&pick) {
                    pick
                } else {
                    fallback
                }
            } else if let Some(lv) = f.slot.role.bot_level() {
                f.brain
                    .choose_respawn_weapon(lv, &self.board, fallback, &self.stats)
            } else {
                fallback
            };
            let throwable = if let Some(custom) = f.custom_bot.as_ref() {
                custom
                    .choose_initial_throwable(&self.board, self.config.mode)
                    .unwrap_or_else(|| {
                        custom.choose_respawn_throwable(
                            &self.board,
                            self.config.mode,
                            GrenadeKind::ALL[slot % GrenadeKind::ALL.len()],
                        )
                    })
            } else {
                let d = self.board.density();
                if d <= 18 {
                    GrenadeKind::Smoke
                } else if d >= 28 {
                    GrenadeKind::Incendiary
                } else {
                    GrenadeKind::Frag
                }
            };
            (weapon, throwable)
        };
        if let Some(f) = self.fighters[slot].as_mut() {
            f.slot.weapon = chosen_weapon;
            f.pending_weapon = chosen_weapon;
            f.loadout = Loadout::single_weapon(chosen_weapon);
            f.loadout.slots[grenade::SLOT_THROWABLE] =
                Some(SlotEntry::throwable(chosen_throwable, 1));
            f.arm = Arm::new(chosen_weapon, &self.tuning, &self.profiles);
        }
        self.owned_weapon[slot] = chosen_weapon;
        self.spawned_weapon[slot] = chosen_weapon;
        self.pending_throwable[slot] = Some(chosen_throwable);
    }

    pub fn weapon_lock_remaining(&self, slot: usize, weapon: WeaponKind) -> u8 {
        if slot >= MAX_SLOTS || self.rules.play_mode != PlayMode::TeamDeathmatch {
            return 0;
        }
        let idx = weapon as usize;
        if idx < 64 {
            self.weapon_lockout[slot][idx]
        } else {
            0
        }
    }

    pub fn is_weapon_locked(&self, slot: usize, weapon: WeaponKind) -> bool {
        self.weapon_lock_remaining(slot, weapon) > 0
    }

    pub fn human_weapon_lock_remaining(&self, weapon: WeaponKind) -> u8 {
        let Some(slot) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        else {
            return 0;
        };
        self.weapon_lock_remaining(slot, weapon)
    }

    pub fn unlocked_weapons_for(&self, slot: usize) -> Vec<WeaponKind> {
        let all = if self
            .fighters
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(|f| f.slot.role.is_bot())
        {
            bot_weapons()
        } else {
            skirmish_weapons()
        };
        if self.rules.play_mode != PlayMode::TeamDeathmatch || slot >= MAX_SLOTS {
            return all;
        }
        let unlocked: Vec<WeaponKind> = all
            .iter()
            .copied()
            .filter(|&w| !self.is_weapon_locked(slot, w))
            .collect();
        if unlocked.is_empty() { all } else { unlocked }
    }

    pub fn locked_weapons_mask(&self, slot: usize) -> u64 {
        if slot >= MAX_SLOTS || self.rules.play_mode != PlayMode::TeamDeathmatch {
            return 0;
        }
        let mut mask = 0u64;
        for w in skirmish_weapons() {
            if self.is_weapon_locked(slot, w) {
                mask |= weapon_bit(w);
            }
        }
        mask
    }

    fn teammate_weapons_for(&self, slot: usize) -> Vec<WeaponKind> {
        let my_team = self.team_of(slot);
        let mut out = Vec::new();
        for (j, slot_opt) in self.fighters.iter().enumerate() {
            if j != slot
                && self.team_of(j) == my_team
                && let Some(f) = slot_opt.as_ref()
            {
                out.push(f.slot.weapon);
            }
        }
        out
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    pub fn is_deathmatch(&self) -> bool {
        match self.rules.play_mode {
            PlayMode::TeamDeathmatch | PlayMode::ControlPoint => true,
            PlayMode::Survival => false,
            PlayMode::Legacy => !matches!(self.config.mode, MatchMode::Elimination),
        }
    }

    pub fn total_kills(&self) -> u16 {
        self.stats.iter().map(|s| s.eliminations).sum()
    }

    pub fn battle_rules(&self) -> BattleRules {
        BattleRules {
            sandbox: self.facility.is_some(),
            use_crate_pool: self.config.mode == MatchMode::LootDeathmatch
                || self.config.crate_pool != default_crate_pool(),
            ..self.rules.battle()
        }
    }

    pub fn is_finished(&self) -> bool {
        if self.battle_rules().sandbox {
            return false;
        }
        if self.prep_timer > 0.0 {
            return false;
        }
        match self.rules.play_mode {
            PlayMode::ControlPoint => {
                let target = crate::balance::combat_balance().cp_target_score;
                self.active_teams()
                    .into_iter()
                    .any(|t| self.team_scores[usize::from(t)] >= target)
            }
            PlayMode::TeamDeathmatch => self
                .active_teams()
                .into_iter()
                .any(|t| self.team_kills(t) >= self.config.target_kills),
            PlayMode::Survival => match self.survivors() {
                0 => true,
                1 => self
                    .survival
                    .as_ref()
                    .is_some_and(|round| round.players > 1 || self.time >= survival::END),
                // Only the authority has a complete roster. Never infer a
                // win from the subset of fighters visible through client fog.
                _ => self.survival.as_ref().is_some_and(|r| r.online_alive.is_none())
                    && self.winner().is_some_and(|first| {
                        self.fighters[..guards::FIRST].iter().enumerate().all(|(i, f)| {
                            !f.as_ref().is_some_and(Fighter::alive) || self.same_team(first, i)
                        })
                    }),
            },
            PlayMode::Legacy => {
                if self.is_deathmatch() {
                    self.total_kills() >= self.config.target_kills
                } else {
                    self.survivors() <= 1
                }
            }
        }
    }

    pub fn rankings_into(&self, out: &mut [usize; MAX_SLOTS]) -> usize {
        let mut count = 0usize;
        for (i, slot) in self.fighters.iter().enumerate() {
            if slot.is_some() && !(self.rules.battle().guards && i >= guards::FIRST) {
                out[count] = i;
                count += 1;
            }
        }
        let dm = self.is_deathmatch();
        out[..count].sort_by(|&a, &b| {
            let sa = self.stats[a];
            let sb = self.stats[b];
            if dm {
                sb.eliminations
                    .cmp(&sa.eliminations)
                    .then_with(|| sb.damage.cmp(&sa.damage))
                    .then_with(|| sa.deaths.cmp(&sb.deaths))
                    .then_with(|| a.cmp(&b))
            } else {
                let alive_a = self.fighters[a].as_ref().is_some_and(Fighter::alive);
                let alive_b = self.fighters[b].as_ref().is_some_and(Fighter::alive);
                let time_a = if alive_a {
                    f32::INFINITY
                } else {
                    sa.eliminated_by.map(|(_, t)| t).or_else(|| sa.environment.map(|(_, t)| t)).unwrap_or(0.)
                };
                let time_b = if alive_b {
                    f32::INFINITY
                } else {
                    sb.eliminated_by.map(|(_, t)| t).or_else(|| sb.environment.map(|(_, t)| t)).unwrap_or(0.)
                };
                alive_b
                    .cmp(&alive_a)
                    .then_with(|| time_b.total_cmp(&time_a))
                    .then_with(|| sb.eliminations.cmp(&sa.eliminations))
                    .then_with(|| sb.damage.cmp(&sa.damage))
                    .then_with(|| a.cmp(&b))
            }
        });
        count
    }

    #[allow(dead_code)]
    pub fn rankings(&self) -> Vec<usize> {
        let mut out = [0usize; MAX_SLOTS];
        let count = self.rankings_into(&mut out);
        out[..count].to_vec()
    }

    pub fn winner(&self) -> Option<usize> {
        if self.rules.battle().guards {
            return self.fighters[..guards::FIRST]
                .iter()
                .position(|f| f.as_ref().is_some_and(Fighter::alive));
        }
        if !self.is_deathmatch() {
            return self
                .fighters
                .iter()
                .position(|f| f.as_ref().is_some_and(Fighter::alive));
        }
        self.fighters
            .iter()
            .enumerate()
            .filter(|(_, f)| f.is_some())
            .max_by_key(|(i, _)| {
                let s = self.stats[*i];
                (s.eliminations, s.damage, u16::MAX.saturating_sub(s.deaths))
            })
            .map(|(i, _)| i)
    }

    pub fn shatter(&mut self, tile: IVec2, time: f32) -> bool {
        if !self.board.break_pane(tile) {
            return false;
        }
        self.shattered
            .push((self.board.pane_id(tile).unwrap() as u16, time));
        self.board_version = self.board_version.wrapping_add(1);
        true
    }

    pub fn obstacle_hp(&self, tile: IVec2) -> u16 {
        if self.board.in_bounds(tile) {
            self.obstacle_hp[tile.y as usize * SIDE + tile.x as usize]
        } else {
            0
        }
    }

    pub fn is_scorched(&self, tile: IVec2) -> bool {
        self.scorched.contains(&tile)
    }

    pub fn scorch_tile(&mut self, tile: IVec2) {
        if self.board.in_bounds(tile) && !self.board.deep(center(tile)) {
            self.scorched.insert(tile);
        }
    }

    pub fn projectile_damage(&mut self, t: IVec2, units: u32) -> (bool, bool) {
        self.damage_obstacle_with_kind(t, units, ObstacleDamageKind::Gun)
    }

    pub fn damage_obstacle(&mut self, tile: IVec2, units: u32) -> (bool, bool) {
        self.damage_obstacle_with_kind(tile, units, ObstacleDamageKind::Gun)
    }

    pub fn damage_obstacle_with_kind(
        &mut self,
        tile: IVec2,
        units: u32,
        kind: ObstacleDamageKind,
    ) -> (bool, bool) {
        if self
            .facility
            .as_ref()
            .is_some_and(|d| d.room != facility::zone(center(tile)))
        {
            return (false, false);
        }
        if !self.board.in_bounds(tile)
            || !self.board.obstacle_accepts_damage(tile, kind)
            || units == 0
        {
            return (false, false);
        }
        let idx = tile.y as usize * SIDE + tile.x as usize;
        let hp = self.obstacle_hp[idx];
        if hp == 0 {
            return (false, false);
        }
        let max_hp = self.board.obstacle_max_hp(tile);
        let next = u32::from(hp).saturating_sub(units) as u16;
        if hp == max_hp {
            self.wounded_obstacles.push(tile);
        }
        self.obstacle_hp[idx] = next;
        if next == 0 {
            self.board.set_cell(tile, CellKind::Floor);
            self.board_version = self.board_version.wrapping_add(1);
            self.destroyed_tiles.push(tile);
            if kind == ObstacleDamageKind::Fire {
                self.scorch_tile(tile);
            }
            return (true, true);
        }
        (true, false)
    }

    pub fn observed(&self) -> Option<(usize, &Fighter)> {
        let owner = self.inventory_owner().filter(|&i| self.follow_squad_only(i));
        self.observed_for(self.observed_slot, owner)
    }

    pub(crate) fn follow_squad_only(&self, seat: usize) -> bool {
        self.rules.play_mode == PlayMode::Survival && self.prep_timer <= 0.
            && self.fighters.get(seat).and_then(Option::as_ref).is_some_and(|f| !f.alive())
            && self.fighters[..guards::FIRST].iter().enumerate().any(|(i, f)| {
                self.same_team(seat, i) && f.as_ref().is_some_and(Fighter::alive)
            })
    }

    pub(crate) fn observed_for(&self, start: usize, owner: Option<usize>) -> Option<(usize, &Fighter)> {
        (0..self.fighters.len())
            .map(|offset| (start + offset) % self.fighters.len())
            .filter(|&i| owner.is_none_or(|seat| self.same_team(seat, i)))
            .find_map(|i| {
                self.fighters[i]
                    .as_ref()
                    .filter(|f| f.hp > 0.)
                    .map(|f| (i, f))
            })
    }

    pub fn next_observer(&mut self) {
        if let Some((i, _)) = self.observed() {
            self.observed_slot = (i + 1) % self.fighters.len();
        }
    }

    pub fn apply_tuning(&mut self, tuning: &Tuning) {
        self.tuning = *tuning;
        for fighter in self.fighters.iter_mut().flatten() {
            match &mut fighter.arm {
                Arm::Magazine(g) if fighter.slot.weapon == WeaponKind::Crossbow => {
                    g.apply_settings(tuning.crossbow);
                    if let Some(bow) = &mut fighter.crossbow {
                        bow.apply_settings(tuning.crossbow);
                    }
                }
                Arm::Magazine(g) => g.apply_settings(
                    fighter
                        .slot
                        .weapon
                        .asset_index()
                        .map_or(tuning.carbine, |i| tuning.catalog[i]),
                ),
                Arm::Shells(g) => g.apply_settings(tuning.shotgun),
                Arm::Blade { .. } => {}
            }
        }
    }

    pub fn apply_profiles(&mut self, profiles: &WeaponProfiles) {
        self.profiles = profiles.clone();
        let mut overflow = Vec::new();
        for d in &mut self.drops {
            if let DropItem::Slot(e) = &mut d.item
                && let SlotItem::Weapon(w) = e.item
            {
                let mut loose = Vec::new();
                e.attachments.detach_invalid(w, profiles, &mut loose);
                overflow.extend(
                    loose
                        .into_iter()
                        .map(|a| (d.pos, DropItem::Attachment(a), d.death)),
                );
            }
        }
        for f in self.fighters.iter_mut().flatten() {
            if self.server_authoritative || f.slot.role != Role::Human {
                overflow.extend(
                    f.inventory
                        .reconcile_parts(&mut f.loadout, profiles)
                        .into_iter()
                        .map(|item| (f.pos, item, None)),
                );
            }
        }
        for (pos, item, batch) in overflow {
            self.place_loot(pos, pos, item, batch);
        }
        for fighter in self.fighters.iter_mut().flatten() {
            if let Arm::Blade {
                profile,
                damage,
                reach,
                width,
                interval,
                ..
            } = &mut fighter.arm
            {
                let weapon = fighter.loadout.active_weapon().unwrap_or(fighter.slot.weapon);
                let updated = profiles.melee(weapon);
                let hit = updated.thrust();
                *profile = updated;
                *damage = if updated.enabled(Module::Thrust) {
                    f32::from(hit.damage)
                } else {
                    0.
                };
                *reach = hit.reach;
                *width = hit.width;
                *interval = 0.3 * updated.value(MeleeField::ThrustTime) / 100.;
            }
        }
    }

    #[allow(dead_code)]
    pub(crate) fn set_custom_bot(
        &mut self,
        slot: usize,
        bot: Box<dyn crate::bots::sdk::BotController>,
    ) {
        if let Some(f) = self.fighters.get_mut(slot).and_then(Option::as_mut) {
            f.custom_bot = Some(bot);
        }
    }

    #[allow(dead_code)]
    pub(crate) fn apply_custom_initial_loadout(&mut self, slot: usize, choose_weapon: bool) {
        if self.config.mode == MatchMode::LootDeathmatch {
            return;
        }
        let Some(f) = self.fighters.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        if f.custom_bot.is_none() {
            return;
        }
        let available = bot_weapons();
        let fallback = f.slot.weapon;
        let chosen_weapon = if choose_weapon {
            let pick = f
                .custom_bot
                .as_ref()
                .expect("checked")
                .choose_initial_weapon(&self.board, self.config.mode, &available, fallback);
            if available.contains(&pick) {
                pick
            } else {
                fallback
            }
        } else {
            fallback
        };
        if chosen_weapon != f.slot.weapon {
            f.slot.weapon = chosen_weapon;
            f.pending_weapon = chosen_weapon;
            f.loadout = Loadout::single_weapon(chosen_weapon);
            f.arm = Arm::new(chosen_weapon, &self.tuning, &self.profiles);
        }
        let chosen_throwable = f
            .custom_bot
            .as_ref()
            .expect("checked")
            .choose_initial_throwable(&self.board, self.config.mode);
        if let Some(kind) = chosen_throwable {
            f.loadout.slots[grenade::SLOT_THROWABLE] = Some(SlotEntry::throwable(kind, 1));
        }
    }

    pub fn notify_sound_event(&mut self, event: SoundEvent) {
        self.sound_events.push(event);
        for j in 0..MAX_SLOTS {
            if event.source == Some(j) {
                continue;
            }
            if let Some(src) = event.source
                && self.same_team(src, j)
            {
                continue;
            }
            let Some((level, pos, hp, has_custom)) = self.fighters[j].as_ref().and_then(|f| {
                f.slot
                    .role
                    .bot_level()
                    .map(|lv| (lv, f.pos, f.hp, f.custom_bot.is_some()))
            }) else {
                continue;
            };
            if hp <= 0. {
                continue;
            }
            if let Some((apparent_pos, _)) =
                crate::sound_print::propagate_sound_on_board(&self.board, pos, event)
            {
                let routed = SoundEvent::with_loudness(
                    event.source,
                    apparent_pos,
                    event.kind,
                    event.loudness,
                );
                if self.rules.battle().guards && j >= guards::FIRST {
                    if let Some(other) = self.fighters[j].as_mut() {
                        other.patrol.hear(routed, pos);
                    }
                } else if self.survival.is_some() && j < guards::FIRST {
                    if let Some(round) = self.survival.as_mut() {
                        round.bot_ai[j].on_sound(routed, pos);
                        if let Some(ctrl) = round.custom_bots[j].as_mut() {
                            ctrl.on_sound(routed, pos);
                        }
                    }
                } else if let Some(other) = self.fighters[j].as_mut() {
                    if has_custom {
                        if let Some(custom) = other.custom_bot.as_mut() {
                            custom.on_sound(level, pos, routed, self.time);
                        }
                    } else {
                        other.brain.on_sound(level, pos, routed, self.time);
                    }
                }
            }
        }
    }

    pub fn cancel_human_invuln(&mut self) {
        if let Some(f) = self
            .fighters
            .iter_mut()
            .flatten()
            .find(|f| f.slot.role == Role::Human)
        {
            f.invuln_timer = 0.0;
        }
    }

    #[cfg(test)]
    pub(crate) fn fixture_gun(&mut self, w: WeaponKind, burst: bool) {
        let f = self.fighters[0].as_mut().unwrap();
        f.slot.weapon = w;
        f.loadout = Loadout::single_weapon(w);
        f.arm = Arm::new(w, &self.tuning, &self.profiles);
        if burst && let Arm::Magazine(g) = &mut f.arm {
            g.settings.set_mode_enabled(crate::gun_settings::FireMode::Burst, true);
            g.set_fire_mode(crate::gun_settings::FireMode::Burst);
        }
    }

    pub fn enable_server_authoritative(&mut self) {
        self.server_authoritative = true;
        for (i, f) in self.fighters.iter_mut().enumerate() {
            if let Some(f) = f.as_mut().filter(|f| f.slot.role == Role::Human) {
                if self.rules.play_mode == PlayMode::Legacy
                    && self.seats[i].is_none()
                    && let Some(caliber) = AmmoCaliber::for_weapon(f.slot.weapon)
                {
                    let _ = f.inventory.add_item(crate::inventory::InvItemKind::Ammo {
                        caliber,
                        count: AmmoCaliber::reserve(f.slot.weapon),
                    });
                }
                self.seats[i] = Some(Box::new(human::HumanSeat::new(
                    self.tuning,
                    self.profiles.clone(),
                )));
            }
        }
    }

    pub fn set_slot_skin(&mut self, slot: usize, skin: HeroSkin) {
        if slot < MAX_SLOTS {
            self.slot_skins[slot] = skin;
        }
    }

    pub fn set_slot_name(&mut self, slot: usize, name: Option<String>) {
        if slot < MAX_SLOTS {
            self.slot_names[slot] = name;
        }
    }

    pub fn slot_name(&self, slot: usize) -> Option<&str> {
        self.slot_names.get(slot).and_then(|s| s.as_deref())
    }

    pub fn skin_of(&self, slot: usize) -> HeroSkin {
        if slot >= MAX_SLOTS {
            return HeroSkin::Default;
        }
        if self.server_authoritative || (self.rules.battle().guards && slot >= guards::FIRST) {
            return self.slot_skins[slot];
        }
        let Some(f) = self.fighters[slot].as_ref() else {
            return self.slot_skins[slot];
        };
        if f.slot.role == Role::Human {
            self.human_skin
        } else {
            HeroSkin::for_role(f.slot.role)
        }
    }

    pub fn sync_online_local_respawn(
        &mut self,
        local_slot: usize,
        respawn_timer: f32,
        pending_weapon: WeaponKind,
        pending_throwable: GrenadeKind,
        selected_spawn: Option<SpawnChoice>,
        locked_mask: u64,
    ) {
        if local_slot >= MAX_SLOTS {
            return;
        }
        if let Some(f) = self.fighters[local_slot].as_mut() {
            f.respawn_timer = respawn_timer;
            f.pending_weapon = pending_weapon;
        }
        self.owned_weapon[local_slot] = pending_weapon;
        self.pending_throwable[local_slot] = Some(pending_throwable);
        self.rules.human_throwable = pending_throwable;
        self.selected_spawn[local_slot] = selected_spawn;
        for w_idx in 0..64 {
            self.weapon_lockout[local_slot][w_idx] = if (locked_mask >> w_idx) & 1 != 0 {
                1
            } else {
                0
            };
        }
    }

    pub fn set_slot_input(&mut self, slot: usize, input: BotInput) {
        if slot < MAX_SLOTS {
            // Merge one-shot edge triggers if multiple packets arrive within one tick.
            if let Some(prev) = self.human_inputs[slot] {
                let mut merged = input;
                merged.pressed |= prev.pressed;
                merged.jump |= prev.jump;
                merged.reload |= prev.reload;
                merged.interact |= prev.interact;
                if merged.switch_slot.is_none() {
                    merged.switch_slot = prev.switch_slot;
                }
                if merged.throw_grenade.is_none() {
                    merged.throw_grenade = prev.throw_grenade;
                }
                if merged.drop_item.is_none() {
                    merged.drop_item = prev.drop_item;
                }
                if merged.team_message.is_none() {
                    merged.team_message = prev.team_message;
                }
                self.human_inputs[slot] = Some(merged);
            } else {
                self.human_inputs[slot] = Some(input);
            }
        }
    }

    pub fn bullets_snapshot(&self) -> &[Projectile] {
        &self.bullets
    }

    pub fn cycle_slot_fire_mode(&mut self, slot: usize) {
        if let Some(f) = self.fighters.get_mut(slot).and_then(|s| s.as_mut()) {
            if f.hp > 0. && f.loadout.active_weapon().is_some() && f.cycle_fire_mode() {
                f.fire_modes[f.slot.weapon as usize] = f.fire_mode();
                self.cues
                    .push((slot, WeaponCue::Action(SoundCue::ModeSelector)));
            }
        }
    }

    pub fn drop_slot_spare_weapon(&mut self, slot: usize) {
        if slot >= MAX_SLOTS {
            return;
        }
        let Some(f) = self.fighters[slot].as_mut() else {
            return;
        };
        if f.hp <= 0.0 || f.loadout.slots[f.loadout.active].is_none() {
            return;
        }
        let spare_slot = if f.loadout.active == grenade::SLOT_PRIMARY_1 {
            grenade::SLOT_PRIMARY_2
        } else {
            grenade::SLOT_PRIMARY_1
        };
        if let Some(spare) = f.loadout.slots[spare_slot].take() {
            let origin = f.pos;
            let drop_pos = f.pos + f.facing.normalize_or_zero() * 18.0;
            self.push_popped_drop(origin, drop_pos, DropItem::Slot(spare));
        }
    }

    pub fn set_slot_respawn_weapon(&mut self, slot: usize, kind: WeaponKind) -> bool {
        if AIRDROP_WEAPONS.contains(&kind) || slot >= MAX_SLOTS || self.fighters[slot].is_none() {
            return false;
        }
        if self.rules.play_mode == PlayMode::TeamDeathmatch && self.is_weapon_locked(slot, kind) {
            return false;
        }
        if let Some(f) = self.fighters[slot].as_mut() {
            f.pending_weapon = kind;
        }
        if self.rules.play_mode != PlayMode::ControlPoint {
            self.owned_weapon[slot] = kind;
        }
        true
    }

    pub fn set_slot_respawn_throwable(&mut self, slot: usize, kind: GrenadeKind) {
        if slot < MAX_SLOTS && self.fighters[slot].is_some() {
            self.pending_throwable[slot] = Some(kind);
        }
    }

    pub fn set_human_respawn_weapon(&mut self, kind: WeaponKind) -> bool {
        if let Some(i) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        {
            return self.set_slot_respawn_weapon(i, kind);
        }
        false
    }

    pub fn set_human_respawn_throwable(&mut self, kind: GrenadeKind) {
        if let Some(i) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        {
            self.set_slot_respawn_throwable(i, kind);
        }
        self.rules.human_throwable = kind;
    }

    pub fn shop_price(item: ShopItem) -> u32 {
        let bal = crate::balance::combat_balance();
        match item {
            ShopItem::Weapon(w) => bal.weapon_shop_price(w),
            ShopItem::Armor(lv) => bal.armor_shop_price(lv),
            ShopItem::Throwable(g) => bal.throwable_shop_price(g),
            ShopItem::Ammo => bal.shop_price_ammo,
        }
    }

    pub fn buy_shop_item(&mut self, slot: usize, item: ShopItem) -> bool {
        if slot >= MAX_SLOTS || self.rules.play_mode != PlayMode::ControlPoint {
            return false;
        }
        // Control Point Shop is only accessible while dead / awaiting respawn confirmation.
        if self.fighters[slot]
            .as_ref()
            .is_some_and(|f| f.slot.role == Role::Human && f.hp > 0.0)
        {
            return false;
        }
        let price = Self::shop_price(item);
        if self.gold[slot] < price {
            return false;
        }
        let Some(alive) = self.fighters[slot].as_ref().map(|f| f.hp > 0.0) else {
            return false;
        };
        match item {
            ShopItem::Weapon(w) => {
                if AIRDROP_WEAPONS.contains(&w) || self.owned_weapon[slot] == w {
                    return false;
                }
                self.gold[slot] -= price;
                self.owned_weapon[slot] = w;
                if let Some(f) = self.fighters[slot].as_mut() {
                    f.pending_weapon = w;
                    if alive {
                        f.slot.weapon = w;
                        f.arm = Arm::new(w, &self.tuning, &self.profiles);
                        let keep_throw = f.loadout.slots[grenade::SLOT_THROWABLE];
                        f.loadout = Loadout::single_weapon(w);
                        f.loadout.slots[grenade::SLOT_THROWABLE] = keep_throw;
                    }
                }
                true
            }
            ShopItem::Armor(lv) => {
                let current_tier = if alive {
                    self.fighters[slot]
                        .as_ref()
                        .map_or(0, |f| f.armor.level.tier())
                        .max(self.pending_armor[slot].tier())
                } else {
                    self.pending_armor[slot].tier()
                };
                if lv.tier() <= current_tier {
                    return false;
                }
                self.gold[slot] -= price;
                self.pending_armor[slot] = lv;
                if alive && let Some(f) = self.fighters[slot].as_mut() {
                    f.armor = ArmorState::from_level(lv);
                }
                true
            }
            ShopItem::Throwable(g) => {
                let already = if alive {
                    self.fighters[slot]
                        .as_ref()
                        .and_then(|f| f.loadout.slots[grenade::SLOT_THROWABLE])
                        .is_some()
                        || self.pending_throwable[slot].is_some()
                } else {
                    self.pending_throwable[slot].is_some()
                };
                if already {
                    return false;
                }
                self.gold[slot] -= price;
                if alive && let Some(f) = self.fighters[slot].as_mut() {
                    f.loadout.slots[grenade::SLOT_THROWABLE] = Some(SlotEntry::throwable(g, 1));
                } else {
                    self.pending_throwable[slot] = Some(g);
                }
                true
            }
            ShopItem::Ammo => {
                if AmmoCaliber::for_weapon(self.owned_weapon[slot]).is_none()
                    || self.pending_ammo_packs[slot] >= 4
                {
                    return false;
                }
                self.gold[slot] -= price;
                self.pending_ammo_packs[slot] += 1;
                true
            }
        }
    }

    pub fn buy_human_shop_item(&mut self, item: ShopItem) -> bool {
        let Some(slot) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        else {
            return false;
        };
        self.buy_shop_item(slot, item)
    }

    #[allow(dead_code)]
    pub fn is_human_initial_deploy(&self) -> bool {
        self.human_initial_deploy
    }

    pub fn is_prep_phase(&self) -> bool {
        self.prep_timer > 0.0
    }

    pub fn mark_human_attacked(&mut self) {
        let now = self.time;
        if let Some(f) = self
            .fighters
            .iter_mut()
            .flatten()
            .find(|f| f.slot.role == Role::Human && f.hp > 0.0)
        {
            f.last_attack = now;
        }
    }

    pub fn is_ally_in_combat(&self, slot: usize) -> bool {
        let Some(f) = self.fighters.get(slot).and_then(|s| s.as_ref()) else {
            return true;
        };
        if f.hp <= 0.0 {
            return true;
        }
        if self.time - f.last_hurt < 4.0 || self.time - f.last_attack < 3.5 {
            return true;
        }
        let danger_sq = 145.0 * 145.0;
        for (j, other) in self.fighters.iter().enumerate() {
            if j == slot || self.same_team(slot, j) {
                continue;
            }
            if let Some(of) = other.as_ref().filter(|o| o.hp > 0.0)
                && f.pos.distance_squared(of.pos) <= danger_sq
                && fog::has_line_of_sight(&self.board, f.pos, of.pos, true)
            {
                return true;
            }
        }
        false
    }

    pub fn teammate_spotted_enemies(&self, team: u8) -> Vec<usize> {
        let smokes = self.grenades.smoke_occluders();
        let mut spotted = Vec::new();
        for (ej, eslot) in self.fighters.iter().enumerate() {
            let Some(ef) = eslot.as_ref().filter(|f| f.hp > 0.0) else {
                continue;
            };
            if self.rules.teams[ej] == team {
                continue;
            }
            let seen = self.fighters.iter().enumerate().any(|(aj, aslot)| {
                self.rules.teams[aj] == team
                    && aslot.as_ref().is_some_and(|af| {
                        af.hp > 0.0
                            && fog::can_see_with_smoke(
                                &self.board,
                                af.pos,
                                af.facing,
                                af.lift > 0.0,
                                &smokes,
                                ef.pos,
                            )
                    })
            });
            if seen {
                spotted.push(ej);
            }
        }
        spotted
    }

    pub fn human_selected_spawn(&self) -> Option<SpawnChoice> {
        let hi = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))?;
        self.selected_spawn[hi]
    }

    pub fn set_slot_spawn_choice(&mut self, slot: usize, choice: SpawnChoice) -> bool {
        if slot >= MAX_SLOTS || self.fighters[slot].is_none() {
            return false;
        }
        if self.rules.battle().elimination {
            if self.prep_timer <= 0.
                || !matches!(choice,SpawnChoice::Point(i) if i<self.spawn_points.len())
            {
                return false;
            }
            if self.selected_spawn[slot] != Some(choice) {
                self.prep_ready[slot] = false;
            }
        }
        match choice {
            SpawnChoice::Point(idx) => {
                if idx >= self.spawn_points.len() {
                    return false;
                }
                self.selected_spawn[slot] = Some(SpawnChoice::Point(idx));
                true
            }
            SpawnChoice::Ally(ally) => {
                if self.prep_timer > 0.0
                    || ally == slot
                    || ally >= MAX_SLOTS
                    || !self.same_team(slot, ally)
                    || self.is_ally_in_combat(ally)
                {
                    return false;
                }
                self.selected_spawn[slot] = Some(SpawnChoice::Ally(ally));
                true
            }
        }
    }

    pub fn set_human_spawn_choice(&mut self, choice: SpawnChoice) -> bool {
        let Some(hi) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        else {
            return false;
        };
        self.set_slot_spawn_choice(hi, choice)
    }

    pub fn human_pending_ammo_packs(&self) -> u8 {
        self.fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
            .map_or(0, |i| self.pending_ammo_packs[i])
    }

    pub fn prep_ready_counts(&self) -> (usize, usize) {
        let mut ready = 0usize;
        let mut total = 0usize;
        for (i, slot) in self.fighters.iter().enumerate() {
            if slot.is_some() && !(self.rules.battle().guards && i >= guards::FIRST) {
                total += 1;
                if self.prep_ready[i] {
                    ready += 1;
                }
            }
        }
        (ready, total)
    }

    pub fn all_active_prep_ready(&self) -> bool {
        self.fighters
            .iter()
            .enumerate()
            .all(|(i, slot)| slot.is_none() || self.prep_ready[i] || (self.rules.battle().guards && i>=guards::FIRST))
    }

    pub fn is_human_prep_ready(&self) -> bool {
        self.fighters
            .iter()
            .enumerate()
            .find_map(|(i, slot)| {
                slot.as_ref()
                    .filter(|f| f.slot.role == Role::Human)
                    .map(|_| self.prep_ready[i])
            })
            .unwrap_or(false)
    }

    #[cfg(test)]
    pub fn enable_prep_phase_for_test(&mut self, duration: f32) {
        self.prep_timer = duration;
        self.human_deploy_requested = false;
        self.prep_ready = [false; MAX_SLOTS];
        self.selected_spawn = [None; MAX_SLOTS];
        self.bot_prep_delay = [0.0; MAX_SLOTS];
        for i in 0..MAX_SLOTS {
            if let Some(f) = self.fighters[i].as_mut() {
                f.hp = 0.0;
                if f.slot.role == Role::Human {
                    if !self.spawn_points.is_empty() {
                        self.selected_spawn[i] = Some(SpawnChoice::Point(0));
                    }
                } else {
                    self.bot_prep_delay[i] = 0.3 + (i as f32) * 0.2;
                }
            }
        }
    }

    pub fn request_slot_respawn(&mut self, slot: usize) -> bool {
        if self.rules.battle().elimination {
            if slot >= MAX_SLOTS || self.prep_timer <= 0. || self.selected_spawn[slot].is_none() {
                return false;
            }
            self.prep_ready[slot] = true;
            return true;
        }
        if (!self.is_deathmatch() && self.prep_timer <= 0.0) || slot >= MAX_SLOTS {
            return false;
        }
        let Some(f) = self.fighters[slot].as_ref() else {
            return false;
        };
        if self.prep_timer > 0.0 {
            if self.selected_spawn[slot].is_none() && !self.spawn_points.is_empty() {
                self.selected_spawn[slot] = Some(SpawnChoice::Point(slot % self.spawn_points.len()));
            }
            self.prep_ready[slot] = true;
            if self.all_active_prep_ready() {
                self.prep_timer = 0.0;
                self.human_deploy_requested = true;
                for i in 0..MAX_SLOTS {
                    if self.fighters[i]
                        .as_ref()
                        .is_some_and(|ft| ft.slot.role == Role::Human)
                    {
                        self.human_deploy_requested_slots[i] = true;
                    }
                }
            }
            return true;
        }
        if f.hp > 0.0 || f.respawn_timer > 0.0 {
            return false;
        }
        if let Some(SpawnChoice::Ally(ally)) = self.selected_spawn[slot]
            && self.is_ally_in_combat(ally)
        {
            return false;
        }
        self.human_deploy_requested = true;
        self.human_deploy_requested_slots[slot] = true;
        true
    }

    pub fn request_human_respawn(&mut self) -> bool {
        let Some(hi) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        else {
            return false;
        };
        self.request_slot_respawn(hi)
    }

    pub(crate) fn send_team_message(&mut self, sender: usize, mut packet: TeamPacket) -> bool {
        if sender >= MAX_SLOTS || self.rules.play_mode == PlayMode::Legacy {
            return false;
        }
        let Some(sender_f) = self.fighters[sender].as_ref() else {
            return false;
        };
        if sender_f.hp <= 0.0 || self.time - self.last_team_msg_at[sender] < TEAM_MSG_COOLDOWN {
            return false;
        }
        let team = self.team_of(sender);
        let queued_for_team = self
            .pending_team_msgs
            .iter()
            .filter(|m| m.team == team)
            .count();
        if queued_for_team >= TEAM_MSG_MAX_INBOX {
            return false;
        }
        packet.payload_len = packet.payload_len.min(TEAM_PACKET_BYTES as u8);
        let msg = TeamMessage {
            sender,
            team,
            time: self.time,
            packet,
        };
        self.last_team_msg_at[sender] = self.time;
        self.pending_team_msgs.push(msg);
        self.team_chat_log.push(msg);
        if self.team_chat_log.len() > 64 {
            self.team_chat_log.remove(0);
        }
        true
    }

    #[cfg(any(feature = "client", test))]
    pub(crate) fn send_human_team_message(&mut self, packet: TeamPacket) -> bool {
        let Some(slot) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        else {
            return false;
        };
        self.send_team_message(slot, packet)
    }

    #[cfg(feature = "client")]
    pub(crate) fn upgrade_human_recent_ping(&mut self, packet: TeamPacket) -> bool {
        let Some(slot) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        else {
            return false;
        };
        if let Some(last) = self
            .team_chat_log
            .iter_mut()
            .rev()
            .find(|m| m.sender == slot)
            && self.time - last.time <= 0.45
        {
            last.packet = packet;
            last.time = self.time;
            let updated = *last;
            self.last_team_msg_at[slot] = self.time;
            self.pending_team_msgs.push(updated);
            return true;
        }
        self.send_team_message(slot, packet)
    }

    fn team_score_summary(&self, slot: usize) -> TeamState {
        let my_team = self.team_of(slot);
        let score_of = |t: u8| match self.rules.play_mode {
            PlayMode::ControlPoint => self.team_scores[usize::from(t)],
            PlayMode::TeamDeathmatch => f32::from(self.team_kills(t)),
            PlayMode::Legacy | PlayMode::Survival => f32::from(self.stats[slot].eliminations),
        };
        let my_team_score = score_of(my_team);
        let enemy_top_score = self
            .active_teams()
            .into_iter()
            .filter(|&t| t != my_team)
            .map(score_of)
            .fold(0.0_f32, f32::max);
        let target_score = match self.rules.play_mode {
            PlayMode::ControlPoint => crate::balance::combat_balance().cp_target_score,
            PlayMode::TeamDeathmatch | PlayMode::Legacy | PlayMode::Survival => {
                f32::from(self.config.target_kills)
            }
        };
        let team_size = self
            .fighters
            .iter()
            .enumerate()
            .filter(|(j, f)| f.is_some() && self.team_of(*j) == my_team)
            .count()
            .min(255) as u8;
        TeamState {
            play_mode: self.rules.play_mode,
            my_team,
            team_size: team_size.max(1),
            my_team_score,
            enemy_top_score,
            target_score,
            my_gold: self.gold[slot],
            locked_weapons: self.locked_weapons_mask(slot),
        }
    }

    fn bot_shop_purchase(&mut self, slot: usize) {
        if self.rules.play_mode != PlayMode::ControlPoint {
            return;
        }
        let mut preferred_weapons = [
            WeaponKind::Rifle,
            WeaponKind::Carbine,
            WeaponKind::Shotgun,
            WeaponKind::Crossbow,
            WeaponKind::Spear,
        ]
        .to_vec();
        for w in skirmish_weapons() {
            if w != WeaponKind::Pistol && w != WeaponKind::Dagger && !preferred_weapons.contains(&w)
            {
                preferred_weapons.push(w);
            }
        }
        let cur_w = self.owned_weapon[slot];
        if cur_w == WeaponKind::Pistol || cur_w == WeaponKind::Dagger {
            let mut affordable: Vec<(u32, WeaponKind)> = preferred_weapons
                .into_iter()
                .filter_map(|w| {
                    let p = Self::shop_price(ShopItem::Weapon(w));
                    (p > 0 && p <= self.gold[slot]).then_some((p, w))
                })
                .collect();
            affordable.sort_by(|a, b| b.0.cmp(&a.0));
            if let Some(&(_, pick)) = affordable.first() {
                let _ = self.buy_shop_item(slot, ShopItem::Weapon(pick));
            }
        }
        for lv in [ArmorLevel::Lv3, ArmorLevel::Lv2, ArmorLevel::Lv1] {
            if self.buy_shop_item(slot, ShopItem::Armor(lv)) {
                break;
            }
        }
        let g = GrenadeKind::ALL[slot % GrenadeKind::ALL.len()];
        let _ = self.buy_shop_item(slot, ShopItem::Throwable(g));
        if AmmoCaliber::for_weapon(self.owned_weapon[slot]).is_some() {
            let _ = self.buy_shop_item(slot, ShopItem::Ammo);
        }
    }

    pub fn human_respawn_remaining(&self) -> Option<f32> {
        if self.prep_timer > 0.0 {
            return Some(self.prep_timer);
        }
        if !self.is_deathmatch() {
            return None;
        }
        self.human()
            .filter(|f| f.hp <= 0.)
            .map(|f| f.respawn_timer.max(0.))
    }

    pub fn map_view(&self) -> Map {
        Map::Skirmish(crate::editor::Setup {
            seed: 0,
            board: self.board,
            slots: [Slot::empty(IVec2::ZERO); MAX_SLOTS],
            fog_of_war: true,
            config: self.config,
            rules: self.rules,
        })
    }

    fn toggle_threshold(&mut self,human_slot:usize,t:IVec2)->bool {
        let Some(f)=self.fighters[human_slot].as_ref() else{return false};
        let f_pos=f.pos;
        if !self.board.material_is(t,b'd') || center(t).distance(f_pos)>44. {return false;}
            let close = !self.board.wall(t);
            if close
                && self
                    .fighters
                    .iter()
                    .flatten()
                    .any(|f| f.hp > 0. && (center(t) - f.pos).abs().max_element() <= 16. + crate::arena::PLAYER_RADIUS)
            {
                return false;
            }
            self.board.set_cell(
                t,
                if close {
                    CellKind::StoneHigh
                } else {
                    CellKind::Floor
                },
            );
            self.board_version = self.board_version.wrapping_add(1);
            let mut sound=SoundEvent::new(Some(human_slot), f_pos, SoundKind::Crate);
            sound.door=if close {2}else{1};
            self.notify_sound_event(sound);
        true
    }
    pub fn loot_reachable(&self, from: Vec2, pos: Vec2) -> bool {
        from.distance_squared(pos) <= (INTERACT_RADIUS * 1.45).powi(2)
            && fog::has_line_of_sight(&self.board, from, pos, false)
    }

    pub fn interact_door(&self, pos: Vec2) -> Option<IVec2> {
        let t = self.board.door_near(pos)?;
        if self.obstacle_hp(t) == 0 && self.wounded_obstacles.contains(&t) {
            return None;
        }
        let distance = center(t).distance(pos);
        // The old 18 px priority radius was inside a closed door (16 px
        // half-tile plus 5 px body). At a survival threshold, leave a short
        // usable strip for opening/closing even with a full bag. Stepping
        // back to the next tile selects loot again. Inside an open door the
        // player blocks closing it, so allow a pickup there too.
        let on_threshold = if self.survival.is_some() {
            let gap = (center(t) - pos).abs().max_element() - TILE * 0.5 - crate::arena::PLAYER_RADIUS;
            (0.0..=4.0).contains(&gap) && distance <= 25.
        } else {
            distance <= 18.
        };
        let loot_first = !on_threshold
            && self.drops.iter().any(|d| {
                d.landing.is_none()
                    && self.loot_reachable(pos, d.pos)
                    && d.pos.distance(pos) < distance
                    && d.pos.distance_squared(pos) <= INTERACT_RADIUS * INTERACT_RADIUS
            });
        (!loot_first).then_some(t)
    }

    fn personal_throw_index(&self, seat: usize) -> Option<usize> {
        let actor = self.fighters[seat].as_ref()?;
        if !actor.loadout.thrown || actor.hp <= 0. || actor.lift >= 6. {
            return None;
        }
        self.drops.iter().enumerate().filter(|(_, d)| {
            d.landing.is_some_and(|(owner, _, height)| owner == seat && height == 0.)
                && d.pos.distance_squared(actor.pos) <= crate::game::SPEAR_PICKUP_RADIUS.powi(2)
        }).min_by(|(_, a), (_, b)| a.pos.distance_squared(actor.pos)
            .total_cmp(&b.pos.distance_squared(actor.pos))).map(|(i, _)| i)
    }

    // Read-only selection for the interaction prompt and the authority. The
    // client can preview against its predicted position, never submit an index.
    pub(crate) fn interaction_at(&self, pos: Vec2, held: &Loadout) -> Option<Interaction> {
        let seat = self.inventory_owner()?;
        if self.airborne(seat) || !self.fighters[seat].as_ref()?.alive() { return None; }
        if let Some(i) = self.personal_throw_index(seat) {
            return Some(Interaction::Recover(i));
        }
        if let Some(t) = self.interact_door(pos) {
            return Some(Interaction::Door(t));
        }
        let max_sq = INTERACT_RADIUS * INTERACT_RADIUS;
        if let Some((i, _)) = self.crates.iter().enumerate()
            .filter(|(_, c)| c.pos.distance_squared(pos) <= max_sq)
            .min_by(|(_, a), (_, b)| a.pos.distance_squared(pos).total_cmp(&b.pos.distance_squared(pos)))
        {
            return Some(Interaction::Crate(i));
        }
        let active = held.active_weapon().and_then(AmmoCaliber::for_weapon);
        let priority = |d: &GroundDrop| {
            if d.rack() { return 0; }
            match d.item {
                DropItem::Slot(SlotEntry { item: SlotItem::Weapon(w), .. })
                    if !held.slots.iter().flatten().any(|e| e.item == SlotItem::Weapon(w)) => 1,
                DropItem::Ammo { caliber, .. } if active == Some(caliber) => 2,
                _ => 3,
            }
        };
        self.drops.iter().enumerate()
            .filter(|(_, d)| d.landing.is_none() && d.pos.distance_squared(pos) <= max_sq
                && self.loot_reachable(pos, d.pos))
            .min_by(|(_, a), (_, b)| a.pos.distance_squared(pos)
                .total_cmp(&b.pos.distance_squared(pos))
                .then_with(|| priority(a).cmp(&priority(b))))
            .map(|(i, _)| Interaction::Ground(i))
    }

    fn roll_crate_item(&mut self) -> CrateItem {
        let all = skirmish_crate_items();
        let mut pool: Vec<CrateItem> = all
            .iter()
            .copied()
            .filter(|&item| pool_contains_item(self.config.crate_pool, item))
            .collect();
        if pool.is_empty() {
            pool = bot_weapons().into_iter().map(CrateItem::Weapon).collect();
        }
        if pool.is_empty() {
            return CrateItem::Weapon(WeaponKind::Carbine);
        }
        let roll = self.next_u64() as usize;
        pool[roll % pool.len()]
    }

    fn roll_part(&mut self) -> Option<DropItem> {
        let pool = self.config.crate_pool;
        let mut parts = AttachmentKind::ALL
            .into_iter()
            .filter(|&a| pool & excluded_part(a) == 0);
        let n = parts.clone().count();
        if n == 0 {
            return None;
        }
        parts
            .nth(self.next_u64() as usize % n)
            .map(DropItem::Attachment)
    }

    #[cfg(test)]
    fn roll_human_crate_item(&mut self) -> DropItem {
        let roll = self.next_u64();
        if roll.is_multiple_of(6) {
            let pick = (self.next_u64() as usize) % BackpackKind::ALL.len();
            return DropItem::Backpack(BackpackKind::ALL[pick]);
        }
        if roll.is_multiple_of(5)
            && let Some(part) = self.roll_part()
        {
            return part;
        }
        if roll.is_multiple_of(4) {
            let pick = (self.next_u64() as usize) % AmmoCaliber::Magnum.index();
            let cal = AmmoCaliber::ALL[pick];
            return DropItem::Ammo {
                caliber: cal,
                count: cal.pickup_box_count(),
            };
        }
        match self.roll_crate_item() {
            CrateItem::Weapon(w) => DropItem::Slot(SlotEntry::weapon(w)),
            CrateItem::Throwable(g) => {
                DropItem::Slot(SlotEntry::throwable(g, grenade::CRATE_THROWABLE_COUNT))
            }
            CrateItem::Armor(lv) => DropItem::Armor(ArmorState::from_level(lv)),
        }
    }

    pub(crate) fn roll_airdrop_loot(&mut self, opener_weapon: WeaponKind) -> Vec<DropItem> {
        let mut items = Vec::new();
        if self.survival.is_some() {
            return self.airdrop_items(AIRDROP_WEAPONS);
        }
        // 1. Sequential armor check (55% chance: Lv2 65%, Lv3 35%).
        if (self.next_u64() % 100) < 55 {
            let lv = if (self.next_u64() % 100) < 65 {
                ArmorLevel::Lv2
            } else {
                ArmorLevel::Lv3
            };
            items.push(DropItem::Armor(ArmorState::from_level(lv)));
        }
        // TDM uses a separate bonus roll. Preserve opt-outs in custom crate pools.
        let standard = (self.config.crate_pool & !(1023u64 << 32)) == default_crate_pool();
        let enabled: Vec<_> = AIRDROP_WEAPONS.iter().copied()
            .filter(|&w| standard || self.config.crate_pool & weapon_bit(w) != 0).collect();
        if !enabled.is_empty() && self.next_u64() % 100 < 50 {
            let pick = enabled[self.next_u64() as usize % enabled.len()];
            items.push(DropItem::Slot(SlotEntry::weapon(pick)));
            let count = AmmoCaliber::reserve(pick);
            if count > 0 && let Some(cal) = AmmoCaliber::for_weapon(pick) {
                items.push(DropItem::Ammo {
                    caliber: cal,
                    count,
                });
            }
        }
        // 3. Sequential throwables check (65% chance: 1..=2 distinct types totaling 1..=3 grenades).
        if (self.next_u64() % 100) < 65 {
            let total = 1 + (self.next_u64() % 3) as u8;
            let type_count = if total > 1 && (self.next_u64() % 2) == 1 {
                2
            } else {
                1
            };
            let mut order = GrenadeKind::ALL;
            for i in (1..order.len()).rev() {
                let j = (self.next_u64() as usize) % (i + 1);
                order.swap(i, j);
            }
            if type_count == 1 {
                items.push(DropItem::Slot(SlotEntry::throwable(order[0], total)));
            } else {
                let first = 1 + ((self.next_u64() as u8) % (total - 1));
                let second = total - first;
                items.push(DropItem::Slot(SlotEntry::throwable(order[0], first)));
                items.push(DropItem::Slot(SlotEntry::throwable(order[1], second)));
            }
        }
        // 4. Opener weapon reserve ammo check (60% chance: 20..=40 rounds for currently held gun).
        if let Some(cal) = AmmoCaliber::for_weapon(opener_weapon)
            && cal != AmmoCaliber::Magnum
            && (self.next_u64() % 100) < 60
        {
            let count = 20 + (self.next_u64() % 21) as u16;
            items.push(DropItem::Ammo {
                caliber: cal,
                count,
            });
        }
        // 5. Minimum guarantee (Lv2 armor or 1..=2 grenades).
        if items.is_empty() {
            if (self.next_u64() % 2) == 0 {
                items.push(DropItem::Armor(ArmorState::from_level(ArmorLevel::Lv2)));
            } else {
                let g = GrenadeKind::ALL[(self.next_u64() as usize) % GrenadeKind::ALL.len()];
                let n = 1 + (self.next_u64() % 2) as u8;
                items.push(DropItem::Slot(SlotEntry::throwable(g, n)));
            }
        }
        if self.next_u64().is_multiple_of(5)
            && let Some(part) = self.roll_part()
        {
            items.push(part);
        }
        items
    }

    pub(crate) fn push_popped_drop(&mut self, origin: Vec2, target: Vec2, item: DropItem) {
        self.place_loot(origin, target, item, None);
    }

    fn place_loot(
        &mut self,
        origin: Vec2,
        target: Vec2,
        item: DropItem,
        death: Option<(u64, u64)>,
    ) {
        if death.is_none()
            && let Some(limit) = self.rules.battle().ground_limit
        {
            let ordinary = |d: &&GroundDrop| d.death.is_none() && d.landing.is_none() && !d.rack();
            if self.drops.iter().filter(ordinary).count() >= limit
                && let Some(i) = self.drops.iter().position(|d| ordinary(&d))
            {
                self.drops.remove(i);
            }
        }
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        let drop_pos = self.board.move_body(origin, target - origin);
        self.drops.push(GroundDrop {
            death,
            landing: None,
            id,
            origin,
            pos: drop_pos,
            item,
            ttl: if death.is_some() {
                f32::MAX
            } else {
                self.rules.battle().ground_ttl
            },
            age: 0.0,
        });
    }

    pub(crate) fn push_ground_drop(&mut self, pos: Vec2, item: DropItem) {
        self.push_popped_drop(pos, pos, item);
    }

    fn execute_bot_drop(&mut self, slot: usize, action: BotDropAction) {
        if slot >= MAX_SLOTS {
            return;
        }
        let drop = {
            let Some(f) = self.fighters[slot].as_mut() else {
                return;
            };
            if f.hp <= 0.0 || f.drop_cooldown > 0.0 {
                return;
            }
            let origin = f.pos;
            let target = f.pos + f.facing.normalize_or_zero() * 18.0;
            match action {
                BotDropAction::Slot(idx) => {
                    if idx >= grenade::COMBAT_SLOTS || f.loadout.slots[idx].is_none() {
                        return;
                    }
                    if idx < grenade::SLOT_THROWABLE {
                        let alt = (0..grenade::SLOT_THROWABLE)
                            .find(|&s| {
                                s != idx
                                    && matches!(
                                        f.loadout.slots[s],
                                        Some(SlotEntry {
                                            item: SlotItem::Weapon(_),
                                            ..
                                        })
                                    )
                            });
                        let Some(alt_slot) = alt else {
                            return;
                        };
                        if f.loadout.active == idx
                            && let Some(rounds) = f.arm.rounds()
                        {
                            f.loadout.set_active_ammo(rounds);
                        }
                        let Some(dropped) = f.loadout.slots[idx].take() else {
                            return;
                        };
                        if f.loadout.active == idx
                            && let Some(SlotEntry {
                                item: SlotItem::Weapon(next_w),
                                ammo: next_ammo,
                                ..
                            }) = f.loadout.slots[alt_slot]
                        {
                            f.loadout.select_slot(alt_slot);
                            f.slot.weapon = next_w;
                            f.arm = Arm::new_with_ammo(next_w, next_ammo, &self.tuning, &self.profiles);
                        }
                        f.drop_cooldown = 1.5;
                        Some((origin, target, DropItem::Slot(dropped)))
                    } else {
                        let Some(dropped) = f.loadout.slots[idx].take() else {
                            return;
                        };
                        f.drop_cooldown = 1.5;
                        Some((origin, target, DropItem::Slot(dropped)))
                    }
                }
                BotDropAction::Armor => {
                    if !f.armor.is_intact() {
                        return;
                    }
                    let vest = f.armor;
                    f.armor = ArmorState::NONE;
                    f.drop_cooldown = 1.5;
                    Some((origin, target, DropItem::Armor(vest)))
                }
            }
        };
        if let Some((origin, target, item)) = drop {
            self.push_popped_drop(origin, target, item);
            self.cues
                .push((slot, WeaponCue::Action(SoundCue::SpearPickup)));
        }
    }

    fn pop_crate_loot_to_ground(&mut self, crate_pos: Vec2, items: Vec<DropItem>) {
        let count = items.len().max(1);
        let base_ang = (self.next_u64() as f32 / 1000.0).rem_euclid(std::f32::consts::TAU);
        for (idx, item) in items.into_iter().enumerate() {
            let ang = base_ang + (idx as f32 / count as f32) * std::f32::consts::TAU;
            let dist = 14.0 + ((idx % 2) as f32) * 5.0;
            let target = crate_pos + Vec2::from_angle(ang) * dist;
            self.push_popped_drop(crate_pos, target, item);
        }
    }

    /// Picks up the nearest supply crate or ground item into 4-slot loadout or armor slot, dropping displaced items.
    #[allow(dead_code)]
    pub fn interact_fighter(&mut self, slot: usize) -> Option<DropItem> {
        self.interact_fighter_with_replace(slot, None)
    }

    pub fn interact_fighter_with_replace(
        &mut self,
        slot: usize,
        replace_slot: Option<usize>,
    ) -> Option<DropItem> {
        let (f_pos, is_human, f_armor, allow_throwables) = {
            let f = self.fighters.get(slot)?.as_ref().filter(|f| f.hp > 0.)?;
            let human = f.slot.role == Role::Human;
            let throwables = human
                || f.custom_bot
                    .as_ref()
                    .is_some_and(|bot| bot.allows_throwables());
            (f.pos, human, f.armor, throwables)
        };
        let max_sq = INTERACT_RADIUS * INTERACT_RADIUS;

        let crate_idx = self
            .crates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.pos.distance_squared(f_pos) <= max_sq)
            .min_by(|(_, a), (_, b)| {
                a.pos
                    .distance_squared(f_pos)
                    .total_cmp(&b.pos.distance_squared(f_pos))
            })
            .map(|(i, _)| i);

        self.pickup_source = None;
        let opening = crate_idx.is_some();
        if let Some(idx) = crate_idx {
            let cr = self.crates.swap_remove(idx);
            self.notify_sound_event(SoundEvent::new(Some(slot), cr.pos, SoundKind::Crate));
            self.scatter_crate(cr.pos, Some(slot));
        }
        // A fighter interaction includes a loot intent. Resolve it against the
        // actual scattered entities, so accepted loot is removed exactly once.
        let incoming = {
            let drop_idx = self
                .drops
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    d.landing.is_none() && d.pos.distance_squared(f_pos) <= max_sq && self.loot_reachable(f_pos, d.pos)
                        && match d.item {
                            DropItem::Slot(entry) => {
                                is_human
                                    || matches!(entry.item, SlotItem::Weapon(_))
                                    || (allow_throwables
                                        && matches!(entry.item, SlotItem::Throwable(_)))
                            }
                            DropItem::Armor(vest) => is_human || vest.is_upgrade_over(f_armor),
                            DropItem::Ammo { caliber: AmmoCaliber::Magnum, .. } => !is_human,
                            DropItem::Backpack(_)
                            | DropItem::Ammo { .. }
                            | DropItem::Med(..) | DropItem::Attachment(_) => false,
                        }
                })
                .min_by(|(_, a), (_, b)| {
                    let priority=|d:&GroundDrop| opening && matches!(d.item,DropItem::Slot(SlotEntry{item:SlotItem::Weapon(_),..}));
                    priority(b).cmp(&priority(a)).then_with(||a.pos
                        .distance_squared(f_pos)
                        .total_cmp(&b.pos.distance_squared(f_pos)))
                })
                .map(|(i, _)| i)?;
            self.pickup_source = Some(self.drops[drop_idx]);
            self.drops.swap_remove(drop_idx).item
        };

        match incoming {
            DropItem::Armor(vest) => {
                if !is_human && !vest.is_upgrade_over(f_armor) {
                    self.push_ground_drop(f_pos, DropItem::Armor(vest));
                    return None;
                }
                let prev = {
                    let f = self.fighters[slot].as_mut()?;
                    let old = f.armor;
                    f.armor = vest;
                    old
                };
                if prev.is_intact() {
                    self.push_ground_drop(f_pos, DropItem::Armor(prev));
                }
                Some(DropItem::Armor(vest))
            }
            DropItem::Slot(entry) => {
                if !is_human
                    && matches!(entry.item, SlotItem::Throwable(_))
                    && !allow_throwables
                {
                    self.push_ground_drop(f_pos, DropItem::Slot(entry));
                    return None;
                }
                let (accepted, displaced) = {
                    let f = self.fighters[slot].as_mut()?;
                    if let Some(rounds) = f.arm.rounds() {
                        f.loadout.set_active_ammo(rounds);
                    }
                    let old_active = f.loadout.active;
                    let res = if is_human {
                        f.loadout.pickup(entry)
                    } else {
                        f.loadout.pickup_for_bot(entry, replace_slot)
                    };
                    if res.picked_up
                        && let Some(active_entry) = f.loadout.active_entry()
                        && let SlotItem::Weapon(w) = active_entry.item
                        && (w != f.slot.weapon
                            || old_active != f.loadout.active
                            || active_entry.ammo != f.arm.rounds())
                    {
                        f.slot.weapon = w;
                        f.arm =
                            Arm::new_with_ammo(w, active_entry.ammo, &self.tuning, &self.profiles);
                    }
                    (res.picked_up, res.displaced)
                };
                if let Some(old) = displaced {
                    if !accepted
                        || (matches!(entry.item, SlotItem::Throwable(_)) && old.item == entry.item)
                    {
                        self.refund_pickup(f_pos, DropItem::Slot(old));
                    } else {
                        self.push_ground_drop(f_pos, DropItem::Slot(old));
                    }
                }
                accepted.then_some(DropItem::Slot(entry))
            }
            DropItem::Ammo { caliber: AmmoCaliber::Magnum, count } if !is_human => {
                let ammo = crate::inventory::InvItemKind::Ammo { caliber: AmmoCaliber::Magnum, count };
                if let Some(rest) = self.fighters[slot].as_mut()?.inventory.add_item(ammo) {
                    self.refund_pickup(f_pos, rest.to_drop_item());
                }
                Some(incoming)
            }
            DropItem::Backpack(_) | DropItem::Ammo { .. } | DropItem::Med(..) | DropItem::Attachment(_) => None,
        }
    }

    /// Select the owner for synchronous single-player inventory operations.
    pub fn set_inventory_slot(&mut self, slot: Option<usize>) {
        self.inventory_slot = slot.filter(|&i| i < MAX_SLOTS);
    }

    pub(crate) fn inventory_owner(&self) -> Option<usize> {
        self.inventory_slot.or_else(|| {
            self.fighters
                .iter()
                .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        })
    }

    pub fn sync_human_loadout(&mut self, loadout: Loadout) {
        if let Some(i) = self.inventory_owner()
            && let Some(f) = self.fighters[i].as_mut().filter(|f| f.hp > 0.)
        {
            let previous = f.loadout.active_item();
            f.loadout = loadout;
            if loadout.active_weapon() == Some(f.slot.weapon) {
                f.fit_active();
            }
            if !self.server_authoritative
                && loadout.active_weapon() == Some(f.slot.weapon)
                && let Some(rounds) = loadout.active_entry().and_then(|e| e.ammo)
                && let Arm::Magazine(g) = &mut f.arm
            {
                g.set_rounds(rounds);
            }
            if let Some(entry) = loadout.active_entry()
                && let SlotItem::Weapon(w) = entry.item
                && (f.slot.weapon != w
                    || (self.inventory_slot.is_some()
                        && (previous != Some(entry.item) || entry.ammo != f.arm.rounds())))
            {
                f.slot.weapon = w;
                f.arm = Arm::new_with_ammo(w, entry.ammo, &self.tuning, &self.profiles);
                if self.inventory_slot.is_some() {
                    f.restore_mode();
                }
            }
        }
    }

    pub fn sync_human_armor(&mut self, armor: ArmorState) {
        if let Some(i) = self.inventory_owner()
            && let Some(f) = self.fighters[i].as_mut().filter(|f| f.hp > 0.)
        {
            f.armor = armor;
            if let Some(d) = &mut self.facility {
                d.last_vest = armor.level;
            }
        }
    }

    // Automatic upgrades from a death cache are exchanges. Keep the old
    // equipment in that exact cache, but issue a new item ID so a delayed
    // request for the upgrade cannot claim its replacement. Airdrops use
    // the reserved owner u64::MAX and retain their original emptying rules.
    pub(crate) fn return_to_death_cache(&mut self, item: DropItem) -> bool {
        let Some(src) = self.pickup_source.filter(|d| {
            d.death.is_some_and(|(owner, _)| owner != u64::MAX)
        }) else { return false };
        self.pickup_source = None;
        self.place_loot(src.pos, src.pos, item, src.death);
        true
    }

    pub(crate) fn rack_pickup(&self) -> bool {
        self.pickup_source.is_some_and(|s| s.rack())
    }

    pub(crate) fn drop_displaced(&mut self, pos: Vec2, item: DropItem) {
        let mut at = pos;
        if self.rack_pickup() {
            // Keep the rack reachable even if its user has no free bag space.
            for i in 0..8 {
                let p = pos
                    + Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4) * INTERACT_RADIUS;
                if self.loot_reachable(pos, p)
                    && self
                        .drops
                        .iter()
                        .all(|d| !d.rack() || d.pos.distance(p) >= INTERACT_RADIUS)
                {
                    at = p;
                    break;
                }
            }
        }
        self.restore_human_drop(at, item);
    }

    pub fn drop_human_item(&mut self, item: DropItem) {
        if let Some(pos) = self
            .human()
            .filter(|f| f.hp > 0.)
            .map(|f| f.pos)
        {
            self.push_ground_drop(pos, item);
        }
    }

    pub fn take_ground_drop(&mut self, drop_id: u32) -> Option<DropItem> {
        let idx = self
            .drops
            .iter()
            .position(|d| d.id == drop_id && d.landing.is_none()
                && self.human().is_some_and(|f| f.alive() && self.loot_reachable(f.pos, d.pos)))?;
        self.pickup_source = Some(self.drops[idx]);
        if let DropItem::Slot(SlotEntry {
            item: SlotItem::Throwable(g),
            count,
            ..
        }) = self.drops[idx].item
            && count > 1
        {
            self.drops[idx].item = DropItem::Slot(SlotEntry::throwable(g, count - 1));
            return Some(DropItem::Slot(SlotEntry::throwable(g, 1)));
        }
        Some(self.drops.swap_remove(idx).item)
    }

    pub fn recover_personal_throw(&mut self) -> Option<(Vec2, Option<DropItem>, bool)> {
        let human_slot = self.inventory_owner()?;
        let idx = self.personal_throw_index(human_slot)?;
        let d = self.drops.swap_remove(idx);
        self.fighters[human_slot].as_mut()?.loadout.thrown = false;
        self.cues.push((human_slot, WeaponCue::Action(SoundCue::SpearPickup)));
        Some((d.pos, Some(d.item), false))
    }

    pub fn take_nearest_human_interact(&mut self) -> Option<(Vec2, Option<DropItem>, bool)> {
        if self.local_in_air() { return None; }
        self.pickup_source = None;
        let seat = self.inventory_owner()?;
        let actor = self.fighters[seat].as_ref()?;
        let pos = actor.pos;
        match self.interaction_at(pos, &actor.loadout)? {
            Interaction::Recover(_) => self.recover_personal_throw(),
            Interaction::Door(t) => self.toggle_threshold(seat, t).then_some((pos, None, true)),
            Interaction::Crate(index) => {
                let cr = self.crates.swap_remove(index);
                self.notify_sound_event(SoundEvent::new(Some(seat), pos, SoundKind::Crate));
                self.scatter_crate(cr.pos, Some(seat));
                Some((cr.pos, None, true))
            }
            Interaction::Ground(index) => {
                let d = self.drops[index];
                Some((d.pos, Some(self.take_ground_drop(d.id)?), false))
            }
        }
    }

    // Only for an unaccepted remainder, never for a displaced or re-dropped item.
    pub fn refund_pickup(&mut self, pos: Vec2, item: DropItem) {
        if self.pickup_source.is_some_and(|s| s.rack()) {
            // Partial or refused pickup: the rack replenishes itself, never spill a second copy.
            self.pickup_source = None;
            return;
        }
        if let Some(mut src) = self.pickup_source.take() {
            if let Some(d) = self.drops.iter_mut().find(|d| d.id == src.id) {
                if let (DropItem::Slot(e), DropItem::Slot(extra)) = (&mut d.item, item) {
                    e.count += extra.count;
                }
            } else {
                src.item = item;
                self.drops.push(src);
            }
        } else {
            self.restore_human_drop(pos, item);
        }
    }

    pub fn restore_human_drop(&mut self, pos: Vec2, item: DropItem) {
        if let DropItem::Slot(SlotEntry {
            item: SlotItem::Throwable(g),
            count,
            ..
        }) = item
            && let Some(existing) = self.drops.iter_mut().find(|d| {
                d.death.is_none() && !d.rack() && d.pos.distance_squared(pos) <= 16.0f32.powi(2)
                    && matches!(
                        d.item,
                        DropItem::Slot(SlotEntry {
                            item: SlotItem::Throwable(eg),
                            count: ec,
                            ..
                        }) if eg == g && ec + count <= crate::balance::combat_balance().stack_limit as u8
                    )
            })
            && let DropItem::Slot(entry) = &mut existing.item
        {
            entry.count += count;
            return;
        }
        self.push_ground_drop(pos, item);
    }

    pub fn open_crate_by_id(&mut self, crate_id: u32) -> Option<DropItem> {
        self.pickup_source = None;
        let idx = self.crates.iter().position(|c| c.id == crate_id)?;
        let cr = self.crates.swap_remove(idx);
        let human_slot = self.inventory_owner();
        self.notify_sound_event(SoundEvent::new(human_slot, cr.pos, SoundKind::Crate));
        self.scatter_crate(cr.pos, human_slot);
        None
    }

    fn scatter_crate(&mut self, pos: Vec2, slot: Option<usize>) {
        let held = slot
            .and_then(|i| self.fighters[i].as_ref())
            .map(|f| f.loadout.active_weapon().unwrap_or(f.slot.weapon))
            .unwrap_or(WeaponKind::Carbine);
        // A custom pool must not leak excluded weapons through a bonus roll.
        // All pools materialize their contents in the same ground-drop pipeline.
        let items = if self.battle_rules().use_crate_pool {
            let mut loot = Vec::new();
            match self.roll_crate_item() {
                CrateItem::Weapon(w) => {
                    loot.push(DropItem::Slot(SlotEntry::weapon(w)));
                    if let Some(caliber) = AmmoCaliber::for_weapon(w) {
                        loot.push(DropItem::Ammo {
                            caliber,
                            count: caliber.pickup_box_count(),
                        });
                    }
                }
                CrateItem::Armor(a) => loot.push(DropItem::Armor(ArmorState::from_level(a))),
                CrateItem::Throwable(g) => loot.push(DropItem::Slot(SlotEntry::throwable(
                    g,
                    grenade::CRATE_THROWABLE_COUNT,
                ))),
            }
            if self.next_u64().is_multiple_of(5)
                && let Some(part) = self.roll_part()
            {
                loot.push(part);
            }
            loot
        } else {
            self.roll_airdrop_loot(held)
        };
        self.pop_crate_loot_to_ground(pos, items);
    }

    pub fn throw_human_grenade(
        &mut self,
        kind: GrenadeKind,
        origin: Vec2,
        target: Vec2,
        thrower_vel: Vec2,
        fuse: Option<f32>,
    ) -> bool {
        let Some(slot) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human && f.hp > 0.))
        else {
            return false;
        };
        if let Some(f) = self.fighters[slot].as_mut() {
            f.invuln_timer = 0.0;
        }
        self.grenades
            .spawn_throw_with_fuse(Some(slot), kind, origin, target, thrower_vel, fuse);
        self.notify_sound_event(SoundEvent::new(Some(slot), origin, SoundKind::Grenade));
        true
    }

    pub fn detonate_human_grenade_in_hand(&mut self, kind: GrenadeKind, pos: Vec2) -> bool {
        let Some(slot) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human && f.hp > 0.))
        else {
            return false;
        };
        if let Some(f) = self.fighters[slot].as_mut() {
            f.invuln_timer = 0.0;
        }
        let det = self
            .grenades
            .detonate_immediate(kind, pos, Some(slot), self.map_view());
        self.resolve_detonation(&det);
        true
    }

    /// Picks a random safe Floor respawn tile that minimizes crowding and enemy line-of-sight.
    fn pick_safest_spawn_point_idx(&self, slot_idx: usize) -> usize {
        if self.spawn_points.is_empty() {
            return 0;
        }
        let world_size = self.board.size();
        let mut best_idx = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, &tile) in self.spawn_points.iter().enumerate() {
            let p = center(tile);
            let mut min_dist = world_size * 2.0;
            let mut crowd_penalty = 0.0f32;
            let mut los_exposed = 0u32;
            for (j, other) in self.fighters.iter().enumerate() {
                if j == slot_idx || self.same_team(slot_idx, j) {
                    continue;
                }
                let Some(of) = other.as_ref().filter(|f| f.hp > 0.) else {
                    continue;
                };
                let d = of.pos.distance(p);
                min_dist = min_dist.min(d);
                if d < 120.0 {
                    crowd_penalty += (120.0 - d) * 1.4;
                }
                if fog::has_line_of_sight(&self.board, p, of.pos, true) {
                    los_exposed += 1;
                }
            }
            let fire_penalty = if self.grenades.point_in_fire(p, RADIUS).is_some() {
                400.0
            } else {
                0.0
            };
            let ally_bonus = self
                .fighters
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != slot_idx && self.same_team(slot_idx, *j))
                .filter_map(|(_, o)| o.as_ref().filter(|of| of.hp > 0.))
                .map(|of| (220.0 - of.pos.distance(p)).max(0.0) * 0.25)
                .sum::<f32>();
            let score = min_dist - crowd_penalty - fire_penalty - (los_exposed as f32) * 180.0
                + ally_bonus;
            if score > best_score {
                best_score = score;
                best_idx = idx;
            }
        }
        best_idx
    }

    fn nearest_open_tile_to(&self, target: IVec2, allow_center: bool) -> Option<IVec2> {
        let side = self.board.side() as i32;
        let offsets = [
            ivec2(1, 0),
            ivec2(-1, 0),
            ivec2(0, 1),
            ivec2(0, -1),
            ivec2(1, 1),
            ivec2(-1, 1),
            ivec2(1, -1),
            ivec2(-1, -1),
            ivec2(2, 0),
            ivec2(-2, 0),
            ivec2(0, 2),
            ivec2(0, -2),
        ];
        if allow_center && target.x >= 0 && target.y >= 0 && target.x < side && target.y < side
            && self.board.cell_kind(target) == CellKind::Floor
            && self.grenades.point_in_fire(center(target), RADIUS).is_none()
        {
            return Some(target);
        }
        for d in offsets {
            let t = target + d;
            if t.x >= 0
                && t.y >= 0
                && t.x < side
                && t.y < side
                && self.board.cell_kind(t) == CellKind::Floor
                && self.grenades.point_in_fire(center(t), RADIUS).is_none()
            {
                return Some(t);
            }
        }
        None
    }

    // Keep a safe selection. Otherwise prefer a clear pair of doors over a watched
    // flank, without treating enemies behind the next bay's stone partition as campers.
    fn ruin_spawn(&self, ruin: super::ruins::Ruin, slot: usize, requested: usize) -> usize {
        let mut best = None;
        for i in 0..self.spawn_points.len() {
            let k = (requested + i) % self.spawn_points.len();
            let tile = self.spawn_points[k];
            let p = center(tile);
            let inward = ruin.inward(tile);
            let side = ivec2(inward.y, inward.x);
            let doors = [center(tile - side), center(tile + side)];
            let mut free = self.grenades.point_in_fire(p, RADIUS).is_none();
            let mut hidden = true;
            let mut clear = doors.map(|q| self.grenades.point_in_fire(q, RADIUS).is_none());
            let mut nearest = self.board.size() * 2.;
            for (j, other) in self.fighters.iter().enumerate() {
                let Some(f) = other.as_ref().filter(|f| f.hp > 0.) else { continue };
                if j == slot { continue; }
                let d = f.pos.distance(p);
                free &= d > RADIUS * 2.;
                if self.same_team(slot, j) { continue; }
                nearest = nearest.min(d);
                // Open water can have kilometre-long sightlines beyond the combat camera.
                if self.board.survey().is_some() {
                    if d > 18. * TILE { continue; }
                    // On open maps an enemy behind the nearest corner can rush the spawn.
                    hidden &= d >= 6. * TILE;
                }
                hidden &= d >= 96. && !fog::has_line_of_sight(&self.board, p, f.pos, true);
                for (door, ok) in doors.iter().zip(&mut clear) {
                    *ok &= !fog::has_line_of_sight(&self.board, *door, f.pos, true);
                }
            }
            let open = clear.into_iter().filter(|&x| x).count();
            if i == 0 && free && hidden && open == 2 { return k; }
            let score = (free, hidden, open, nearest as i32);
            if best.is_none_or(|(prev, _)| score > prev) {
                best = Some((score, k));
            }
        }
        best.map_or(requested, |(_, k)| k)
    }

    fn resolve_spawn_tile(&mut self, slot_idx: usize) -> IVec2 {
        match self.selected_spawn[slot_idx] {
            Some(SpawnChoice::Ally(ally)) if !self.is_ally_in_combat(ally) => {
                if let Some(af) = self.fighters[ally].as_ref()
                    && let Some(t) =
                        self.nearest_open_tile_to(crate::editor::board::cell(af.pos), false)
                {
                    return t;
                }
            }
            Some(SpawnChoice::Point(idx)) if idx < self.spawn_points.len() => {
                if let Some(ruin) = self.ruin {
                    // The first simultaneous atlas deployment already has a unique
                    // per-team assignment. Do not relocate later slots just because
                    // an earlier slot has been placed this same tick.
                    let opening = self.board.survey().is_some() && self.human_initial_deploy_slots[slot_idx]
                        && self.time <= 1. / 30.
                        && self.fighters[slot_idx].as_ref().is_some_and(|f|f.slot.tile==self.spawn_points[idx]);
                    let k = if opening {idx} else {self.ruin_spawn(ruin, slot_idx, idx)};
                    self.selected_spawn[slot_idx] = Some(SpawnChoice::Point(k));
                    let tile = self.spawn_points[k];
                    return self.nearest_open_tile_to(tile, true).unwrap_or(tile);
                }
                let anchor = self.spawn_points[idx];
                if let Some(t) = self.nearest_open_tile_to(anchor, true) {
                    return t;
                }
            }
            _ => {}
        }
        if !self.spawn_points.is_empty() {
            let idx = self.pick_safest_spawn_point_idx(slot_idx);
            self.selected_spawn[slot_idx] = Some(SpawnChoice::Point(idx));
            let anchor = self.spawn_points[idx];
            if let Some(t) = self.nearest_open_tile_to(anchor, true) {
                return t;
            }
        }
        self.pick_safe_respawn_tile(slot_idx)
    }

    pub fn pick_safe_respawn_tile(&mut self, slot_idx: usize) -> IVec2 {
        let side = self.board.side() as i32;
        let world_size = self.board.size();
        let mut candidates: Vec<(f32, IVec2)> = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let tile = ivec2(x, y);
                if self.board.cell_kind(tile) != CellKind::Floor {
                    continue;
                }
                let p = center(tile);
                let mut min_dist = world_size * 2.0;
                let mut crowd_penalty = 0.0f32;
                let mut los_exposed = 0u32;
                for (j, other) in self.fighters.iter().enumerate() {
                    if j == slot_idx || self.same_team(slot_idx, j) {
                        continue;
                    }
                    let Some(of) = other.as_ref().filter(|f| f.hp > 0.) else {
                        continue;
                    };
                    let d = p.distance(of.pos);
                    min_dist = min_dist.min(d);
                    if d < 160.0 {
                        crowd_penalty += 160.0 - d;
                    }
                    if fog::has_line_of_sight(&self.board, of.pos, p, false) {
                        los_exposed += 1;
                    }
                }
                let crate_penalty = if self.crates.iter().any(|c| c.tile == tile) {
                    24.0
                } else {
                    0.0
                };
                let fire_penalty = if self.grenades.point_in_fire(p, RADIUS).is_some() {
                    400.0
                } else {
                    0.0
                };
                let score = min_dist * 1.6
                    - crowd_penalty * 0.85
                    - (los_exposed as f32) * 95.0
                    - crate_penalty
                    - fire_penalty;
                candidates.push((score, tile));
            }
        }
        if candidates.is_empty() {
            return ivec2(side / 2, side / 2);
        }
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
        let top_n = candidates.len().min(4);
        let pick = (self.next_u64() as usize) % top_n;
        candidates[pick].1
    }

    fn max_active_crates(&self) -> usize {
        if self.rules.play_mode == PlayMode::TeamDeathmatch {
            return (usize::from(self.config.crate_count) * 2).clamp(2, 10);
        }
        let slots = self.fighters.iter().flatten().count();
        (slots * 2).clamp(16, 48)
    }

    fn spawn_control_zone(&mut self, avoid_pos: Option<Vec2>) {
        let bal = crate::balance::combat_balance();
        let radius = bal.cp_zone_radius;
        let duration = bal.cp_zone_duration;
        let mut sum0 = Vec2::ZERO;
        let mut cnt0 = 0u32;
        let mut sum1 = Vec2::ZERO;
        let mut cnt1 = 0u32;
        for i in 0..MAX_SLOTS {
            let Some(f) = self.fighters[i].as_ref() else {
                continue;
            };
            let pos = if f.hp > 0. {
                f.pos
            } else {
                center(f.slot.tile)
            };
            if self.team_of(i) == 0 {
                sum0 += pos;
                cnt0 += 1;
            } else {
                sum1 += pos;
                cnt1 += 1;
            }
        }
        let world_mid = Vec2::splat(self.board.size() * 0.5);
        let c0 = if cnt0 > 0 {
            sum0 / cnt0 as f32
        } else {
            world_mid
        };
        let c1 = if cnt1 > 0 {
            sum1 / cnt1 as f32
        } else {
            world_mid
        };
        let pair_mid = (c0 + c1) * 0.5;
        let side = self.board.side() as i32;
        let mut candidates: Vec<(f32, Vec2)> = Vec::new();
        for y in 1..side - 1 {
            for x in 1..side - 1 {
                let tile = ivec2(x, y);
                if self.board.cell_kind(tile) != CellKind::Floor {
                    continue;
                }
                let p = center(tile);
                if let Some(av) = avoid_pos
                    && p.distance(av) < radius * 1.4
                {
                    continue;
                }
                if self.zones.iter().any(|z| z.pos.distance(p) < radius * 2.1) {
                    continue;
                }
                let imbalance = (p.distance(c0) - p.distance(c1)).abs();
                let center_bias = p.distance(pair_mid) * 0.35;
                candidates.push((imbalance + center_bias, p));
            }
        }
        let altars = [0., -6., 6., -12., 12.].map(|y| world_mid + vec2(0., y * super::board::TILE));
        let altar = self.ruin.and_then(|_| altars.into_iter().find(|p| {
            !self.board.blocked(*p,RADIUS) && avoid_pos.is_none_or(|a| p.distance(a) >= radius * 1.4)
                && self.zones.iter().all(|z| z.pos.distance(*p) >= radius * 2.1)
        }));
        let pos = if let Some(p) = altar {
            p
        } else if candidates.is_empty() {
            world_mid
        } else {
            candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
            let top_n = candidates.len().min(6);
            candidates[(self.next_u64() as usize) % top_n].1
        };
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        self.zones.push(ControlZone {
            id,
            pos,
            radius,
            remaining: duration,
            max_duration: duration,
            owner: None,
            contested: false,
            team_counts: [0, 0],
        });
    }

    fn step_control_points(&mut self, dt: f32) {
        if self.rules.play_mode != PlayMode::ControlPoint {
            return;
        }
        let bal = crate::balance::combat_balance();
        let target_count = usize::from(self.rules.zone_count.clamp(1, 3));
        let mut expired_positions = Vec::new();
        self.zones.retain_mut(|z| {
            z.remaining -= dt;
            if z.remaining <= 0.0 {
                expired_positions.push(z.pos);
                false
            } else {
                true
            }
        });
        for av in expired_positions {
            self.spawn_control_zone(Some(av));
        }
        while self.zones.len() < target_count {
            self.spawn_control_zone(None);
        }

        for z in &mut self.zones {
            let mut counts = [0u8; 2];
            let r_sq = z.radius * z.radius;
            for (i, f) in self.fighters.iter().enumerate() {
                if let Some(f) = f.as_ref()
                    && f.hp > 0.
                    && f.pos.distance_squared(z.pos) <= r_sq
                {
                    let team = usize::from(self.rules.teams[i].min(1));
                    counts[team] = counts[team].saturating_add(1);
                }
            }
            z.team_counts = counts;
            if counts[0] > counts[1] {
                z.owner = Some(0);
                z.contested = counts[1] > 0;
                self.team_scores[0] =
                    (self.team_scores[0] + bal.cp_score_rate * dt).min(bal.cp_target_score);
            } else if counts[1] > counts[0] {
                z.owner = Some(1);
                z.contested = counts[0] > 0;
                self.team_scores[1] =
                    (self.team_scores[1] + bal.cp_score_rate * dt).min(bal.cp_target_score);
            } else {
                z.owner = None;
                z.contested = counts[0] > 0;
            }
        }

        // Award periodic objective gold while standing inside any active zone.
        if bal.cp_zone_gold_rate > 0.0 {
            for i in 0..MAX_SLOTS {
                let inside = self.fighters[i].as_ref().is_some_and(|f| {
                    f.hp > 0.
                        && self
                            .zones
                            .iter()
                            .any(|z| f.pos.distance_squared(z.pos) <= z.radius * z.radius)
                });
                if inside {
                    self.gold_accum[i] += bal.cp_zone_gold_rate * dt;
                    let whole = self.gold_accum[i].floor() as u32;
                    if whole > 0 {
                        self.gold_accum[i] -= whole as f32;
                        self.gold[i] = self.gold[i].saturating_add(whole);
                    }
                }
            }
        }

        // Objective acoustic beacon guides both built-in and custom bots toward active zones.
        self.zone_beacon_timer -= dt;
        if self.zone_beacon_timer <= 0.0 && !self.zones.is_empty() {
            self.zone_beacon_timer = 1.8;
            let beacon_loudness = self.board.size() * 1.8;
            for i in 0..MAX_SLOTS {
                let Some((level, f_pos, hp, has_custom)) = self.fighters[i].as_ref().and_then(|f| {
                    f.slot
                        .role
                        .bot_level()
                        .map(|lv| (lv, f.pos, f.hp, f.custom_bot.is_some()))
                }) else {
                    continue;
                };
                if hp <= 0. {
                    continue;
                }
                let Some(z) = self
                    .zones
                    .iter()
                    .min_by(|a, b| a.pos.distance_squared(f_pos).total_cmp(&b.pos.distance_squared(f_pos)))
                else {
                    continue;
                };
                if f_pos.distance(z.pos) <= z.radius * 0.6 {
                    continue;
                }
                let ev = SoundEvent::with_loudness(None, z.pos, SoundKind::Crate, beacon_loudness);
                if let Some((apparent_pos, _)) =
                    crate::sound_print::propagate_sound_on_board(&self.board, f_pos, ev)
                {
                    let routed = SoundEvent::with_loudness(
                        None,
                        apparent_pos,
                        SoundKind::Crate,
                        beacon_loudness,
                    );
                    if let Some(f) = self.fighters[i].as_mut() {
                        if has_custom {
                            if let Some(custom) = f.custom_bot.as_mut() {
                                custom.on_sound(level, f_pos, routed, self.time);
                            }
                        } else {
                            f.brain.on_sound(level, f_pos, routed, self.time);
                        }
                    }
                }
            }
        }
    }

    fn spawn_crates(&mut self, count: usize) {
        let max_active = self.max_active_crates();
        if self.crates.len() >= max_active || count == 0 {
            return;
        }
        let side = self.board.side() as i32;
        let mut floor_tiles = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let tile = ivec2(x, y);
                if self.board.cell_kind(tile) == CellKind::Floor
                    && (self.ruin.is_none() || x.min(y).min(side-1-x).min(side-1-y) >= 6)
                    && (self.board.survey().is_none()
                        || (matches!(self.board.material(x,y), b'i' | b'r' | b'f' | b'p')
                            && self.spawn_points.iter().all(|s| (tile - *s).length_squared() > 36)))
                    && !self.crates.iter().any(|c| c.tile == tile)
                {
                    floor_tiles.push(tile);
                }
            }
        }
        for _ in 0..count {
            if self.crates.len() >= max_active || floor_tiles.is_empty() {
                break;
            }
            let samples = floor_tiles.len().min(16);
            let mut best_pos_idx = (self.next_u64() as usize) % floor_tiles.len();
            if !self.crates.is_empty() {
                let mut best_min_d2 = -1.0f32;
                for _ in 0..samples {
                    let idx = (self.next_u64() as usize) % floor_tiles.len();
                    let p = center(floor_tiles[idx]);
                    let min_d2 = self
                        .crates
                        .iter()
                        .map(|c| c.pos.distance_squared(p))
                        .min_by(f32::total_cmp)
                        .unwrap_or(f32::MAX);
                    if min_d2 > best_min_d2 {
                        best_min_d2 = min_d2;
                        best_pos_idx = idx;
                    }
                }
            }
            let tile = floor_tiles.swap_remove(best_pos_idx);
            let pos = center(tile);
            let id = self.next_entity_id;
            self.next_entity_id += 1;
            self.crates.push(SupplyCrate {
                id,
                tile,
                pos,
                age: 0.,
            });
            self.notify_sound_event(SoundEvent::new(None, pos, SoundKind::Crate));
        }
    }

    pub fn slash_push(&mut self, i: usize, delta: Vec2) {
        let map = self.map_view();
        if let Some(f) = &mut self.fighters[i]
            && f.invuln_timer <= 0.
            && f.hp > 0.
        {
            f.pos = map.move_body(f.pos, delta, RADIUS, f.lift);
        }
    }
    fn slash(
        &mut self,
        owner: usize,
        pos: Vec2,
        aim: Vec2,
        height: f32,
        hit: crate::weapon::MeleeHit,
    ) {
        let map = self.map_view();
        let tiles = crate::weapon::slash_tiles(map, pos, aim, height, hit.reach);
        let damage = u32::from(crate::weapon::health_units(hit.damage));
        for i in 0..self.fighters.len() {
            if i == owner || self.same_team(owner, i) {
                continue;
            }
            let Some(f) = &self.fighters[i] else { continue };
            let target = f.pos;
            if f.hp > 0.
                && crate::weapon::slash_hits(map, pos, aim, height, hit.reach, target)
                && self.human_hit(owner, i, damage, DamageSource::Melee) > 0
            {
                self.slash_push(i, (target - pos).normalize_or_zero() * hit.recoil);
            }
        }
        for t in tiles {
            if self.board.obstacle_accepts_damage(t, ObstacleDamageKind::Melee) {
                let max_hp = self.board.obstacle_max_hp(t);
                let melee_dmg = WeaponKind::Saber.obstacle_hit_units(max_hp, 1.0);
                self.damage_obstacle_with_kind(t, melee_dmg, ObstacleDamageKind::Melee);
            }
        }
    }
    pub fn player_hit(&mut self, target: usize, damage: u32, source: DamageSource) -> u32 {
        let Some(owner) = self
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.slot.role == Role::Human))
        else {
            return 0;
        };
        self.human_hit(owner, target, damage, source)
    }

    pub(crate) fn projectile_impact(&mut self, target: usize, push: Vec2) {
        let Some(f) = self.fighters[target].as_mut().filter(|f| f.hp > 0.) else {
            return;
        };
        let steps = (push.length() / 2.).ceil() as usize;
        for _ in 0..steps {
            f.pos = self.board.move_body(f.pos, push / steps as f32);
        }
        if let Some(settings) = f.loadout.active_weapon().and_then(|_| f.arm.settings()) {
            let kick = (100. - settings[Field::Stability]) * 0.18;
            if kick > 0. {
                f.facing = f.facing.rotate(Vec2::from_angle(kick.to_radians()));
            }
        }
    }
    fn human_hit(&mut self, owner: usize, target: usize, damage: u32, source: DamageSource) -> u32 {
        let from_dir = match (self.fighters[owner].as_ref(), self.fighters[target].as_ref()) {
            (Some(a), Some(b)) => (a.pos - b.pos).normalize_or_zero(),
            _ => Vec2::ZERO,
        };
        let credited = self.score_hit(owner, target, damage, from_dir, source);
        if credited > 0 {
            self.impacts.push((owner, target, credited));
            self.last_damage = self.time;
        }
        credited
    }

    pub(crate) fn score_hit(
        &mut self,
        owner: usize,
        target: usize,
        units: u32,
        from_dir: Vec2,
        source: DamageSource,
    ) -> u32 {
        self.score_hit_internal(owner, target, units, from_dir, source, true)
    }

    fn score_hit_internal(
        &mut self,
        owner: usize,
        target: usize,
        units: u32,
        from_dir: Vec2,
        source: DamageSource,
        apply_window: bool,
    ) -> u32 {
        self.score_hit_with_cause(owner, target, units, from_dir, source, None, apply_window)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn score_hit_with_cause(
        &mut self,
        owner: usize,
        target: usize,
        units: u32,
        from_dir: Vec2,
        source: DamageSource,
        explicit_cause: Option<KillCause>,
        apply_window: bool,
    ) -> u32 {
        let bal = crate::balance::combat_balance();
        if self.rules.battle().guards && owner >= guards::FIRST && target >= guards::FIRST {
            return 0;
        }
        let units = if self.rules.battle().guards
            && owner >= guards::FIRST
            && let Some(Some(f)) = self.fighters.get(owner)
        {
            (units as f32 * f.patrol.damage as f32 / 10.).round() as u32
        } else {
            units
        };
        let units = if owner != target && self.same_team(owner, target) {
            let pct = match source {
                DamageSource::Throwable => bal.friendly_throw,
                DamageSource::Melee => bal.friendly_melee,
                _ => bal.friendly_bullet,
            };
            (units as f32 * pct / 100.).round() as u32
        } else {
            units
        };
        let (dealt, health, victim_pos, victim_slots, victim_armor) = {
            let Some(f) = self.fighters[target].as_mut() else {
                return 0;
            };
            if f.invuln_timer > 0.0 || f.hp <= 0.0 || units == 0 {
                return 0;
            }
            let effective_units = if apply_window && bal.hit_merge_window > 0.0 {
                if f.damage_window_timer > 0.0 {
                    if units <= f.damage_window_max {
                        return 0;
                    }
                    let delta = units - f.damage_window_max;
                    f.damage_window_max = units;
                    delta
                } else {
                    f.damage_window_timer = bal.hit_merge_window;
                    f.damage_window_max = units;
                    units
                }
            } else {
                units
            };
            let health = (f.hp * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32;
            if target == 0
                && let Some(d) = &mut self.facility
                && d.room == 3
            {
                if d.retreat > 0. {
                    return 0;
                }
                if f.armor.is_intact() {
                    d.last_vest = f.armor.level;
                }
            }
            let (hp_units, absorbed) = if explicit_cause.is_some_and(KillCause::environmental) {
                (effective_units, 0)
            } else {
                f.armor.absorb(effective_units, source)
            };
            let dealt = hp_units.min(health);
            if dealt > 0 || absorbed > 0 {
                f.flash = 0.13;
                f.last_hurt = self.time;
                f.last_hurt_dir = from_dir.try_normalize();
                if f.slot.role.is_bot() {
                    if let Some(round) = self.survival.as_mut()
                        && target < guards::FIRST
                    {
                        round.bot_ai[target].on_hit(from_dir, f.pos);
                        if let Some(ctrl) = round.custom_bots[target].as_mut() {
                            ctrl.on_hit(from_dir, f.pos, dealt);
                        }
                    } else if let Some(custom) = f.custom_bot.as_mut() {
                        custom.on_hit(from_dir, self.time);
                    } else {
                        f.brain.on_hit(from_dir, self.time);
                    }
                }
            }
            if dealt > 0 {
                f.hp = (health - dealt) as f32 / f32::from(HEALTH_UNITS_PER_POINT);
            }
            if let Some(d) = &mut self.facility {
                if d.room == 1 && (8..=11).contains(&target) {
                    d.meter.recent.push_back((self.time, dealt));
                }
                if target == 1 {
                    let broke = absorbed > 0 && !f.armor.is_intact();
                    d.meter
                        .record(self.time, d.shot, dealt, absorbed, broke, dealt == health);
                    if !d.breakable || dealt == health {
                        f.armor = d.armor(1);
                    }
                    if dealt == health {
                        f.hp = 100.;
                        f.damage_window_timer = 0.;
                    }
                } else if dealt == health {
                    if target == 0 {
                        if d.room == 3 {
                            f.pos = facility::dock(3);
                            f.previous = f.pos;
                            f.velocity = Vec2::ZERO;
                            f.burn.clear();
                            f.armor = ArmorState::from_level(d.last_vest);
                            d.retreat = 1.6;
                            d.fire = 1.8;
                        }
                        f.hp = bal.max_hp;
                        f.damage_window_timer = 0.;
                    } else {
                        if d.room == 2 && owner == 0 {
                            d.clears += 1;
                            d.split = d.elapsed;
                            d.elapsed = 0.;
                            d.feedback = 1.5;
                            d.ear.cleared(f.pos);
                        }
                        d.respawn[target] = if d.room == 2 {
                            0.
                        } else if target <= 3 {
                            d.targets.recovery()
                        } else {
                            1.
                        };
                        if owner == 0 {
                            self.stats[0].eliminations =
                                self.stats[0].eliminations.saturating_add(1);
                        }
                    }
                }
                return dealt;
            }
            let victim_armor = if dealt == health && dealt > 0 {
                if (self.server_authoritative || f.slot.role != Role::Human)
                    && let Some(rounds) = f.arm.rounds()
                {
                    f.loadout.set_active_ammo(rounds);
                }
                if f.loadout.thrown {
                    f.loadout.slots[grenade::SLOT_SIDEARM] = None;
                    f.loadout.thrown = false;
                    self.drops.retain(|d| !d.landing.is_some_and(|(owner, _, _)| owner == target));
                    self.bullets.retain(|p| p.owner != target
                        || !matches!(p.special, Some(WeaponKind::Spear | WeaponKind::Dagger)));
                }
                f.burn.clear();
                f.inventory.treatment = Default::default();
                let left = f.armor.is_intact().then_some(f.armor);
                f.armor = ArmorState::NONE;
                left
            } else {
                None
            };
            (dealt, health, f.pos, f.loadout.slots, victim_armor)
        };
        if dealt > 0 {
            if self.rules.battle().guards
                && target >= guards::FIRST
                && owner < guards::FIRST
                && let Some(f) = &mut self.fighters[target]
            {
                // A guard abandons its current treatment to return fire.
                // Human healing under damage and storm ticks are unchanged.
                f.inventory.treatment.using = None;
                f.patrol.provoke(owner);
            }
            if owner != target && !self.same_team(owner, target) {
                self.stats[owner].damage += dealt;
            }
            if dealt == health {
                if owner != target && !self.same_team(owner, target) {
                    self.streak[owner] = self.streak[owner].saturating_add(1);
                    self.stats[owner].eliminations += 1;
                    if self.rules.play_mode == PlayMode::ControlPoint {
                        self.gold[owner] = self.gold[owner]
                            .saturating_add(bal.cp_kill_gold)
                            .saturating_add(
                                u32::from(self.streak[owner] - 1) * bal.streak_gold as u32,
                            );
                    }
                }
                // A final elimination can end simulation before the next fleet tick.
                if let Some(round)=self.survival.as_mut(){
                    for seat in round.boats.iter_mut().flat_map(|boat|&mut boat.seats){
                        if *seat==Some(target as u8){*seat=None;}
                    }
                }
                self.streak[target] = 0;
                self.stats[target].deaths = self.stats[target].deaths.saturating_add(1);
                let environment = explicit_cause.filter(|c| c.environmental());
                self.stats[target].environment = environment.map(|cause| (cause, self.time));
                self.stats[target].eliminated_by = environment.is_none().then_some((owner, self.time));
                let killer_weapon = self.fighters[owner]
                    .as_ref()
                    .and_then(|f| f.loadout.active_weapon().or(Some(f.slot.weapon)))
                    .unwrap_or(WeaponKind::Carbine);
                let cause = explicit_cause.unwrap_or(match source {
                    DamageSource::Melee => KillCause::Melee,
                    DamageSource::Throwable => KillCause::Frag,
                    DamageSource::Bolt => KillCause::Weapon(WeaponKind::Crossbow),
                    DamageSource::Bullet => KillCause::Weapon(killer_weapon),
                });
                self.kill_feed.push(KillEvent {
                    killer: owner,
                    victim: target,
                    cause,
                    time: self.time,
                });
                if self.kill_feed.len() > MAX_SLOTS {
                    self.kill_feed.remove(0);
                }
                for (id, slot) in self.fighters.iter_mut().enumerate() {
                    if let Some(bot) = slot.as_mut()
                        && bot.slot.role.is_bot()
                    {
                        if let Some(custom) = bot.custom_bot.as_mut() {
                            custom.on_kill_event(id, owner, target, killer_weapon);
                        } else {
                            bot.brain.on_kill_event(id, owner, target, killer_weapon);
                        }
                    }
                }
                if self.is_deathmatch()
                    && let Some(victim) = self.fighters[target].as_mut()
                {
                    victim.respawn_timer = bal.respawn_delay;
                    if victim.slot.role == Role::Human {
                        self.human_deploy_requested = false;
                        self.human_initial_deploy = false;
                    }
                }
                if self.rules.play_mode == PlayMode::TeamDeathmatch {
                    for v in &mut self.weapon_lockout[target] {
                        if *v > 0 {
                            *v -= 1;
                        }
                    }
                    let used_idx = self.spawned_weapon[target] as usize;
                    if used_idx < 64 && bal.tdm_weapon_lock_lives > 0 {
                        self.weapon_lockout[target][used_idx] = bal.tdm_weapon_lock_lives;
                    }
                    let unlocked = self.unlocked_weapons_for(target);
                    let pending_locked = self.fighters[target].as_ref().is_some_and(|v| {
                        v.slot.role == Role::Human && self.is_weapon_locked(target, v.pending_weapon)
                    });
                    if pending_locked
                        && let Some(victim) = self.fighters[target].as_mut()
                        && let Some(&first_ok) = unlocked.first()
                    {
                        victim.pending_weapon = first_ok;
                    }
                }
                let victim = self.fighters[target].as_mut().unwrap();
                victim.death_batch += 1;
                let batch = (victim.loot_owner, victim.death_batch);
                victim.loadout.slots = [None; 4];
                let inventory = victim.inventory.take_death_loot();
                self.drops
                    .retain(|d| !d.death.is_some_and(|(owner, _)| owner == batch.0));
                for item in victim_slots
                    .into_iter()
                    .flatten()
                    .map(DropItem::Slot)
                    .chain(victim_armor.map(DropItem::Armor))
                    .chain(inventory)
                {
                    self.place_loot(victim_pos, victim_pos, item, Some(batch));
                }
            }
        }
        dealt
    }

    pub fn survivors(&self) -> usize {
        if let Some(n) = self.survival.as_ref().and_then(|r| r.online_alive) {
            return n as usize;
        }
        self.fighters.iter().enumerate().filter(|(i,f)| f.as_ref().is_some_and(|f|
            (f.hp>0. || self.airborne(*i)) && (!self.rules.battle().elimination || *i < guards::FIRST))).count()
    }

    pub fn human(&self) -> Option<&Fighter> {
        if let Some(slot) = self.inventory_slot {
            return self.fighters.get(slot)?.as_ref();
        }
        self.fighters
            .iter()
            .flatten()
            .find(|f| f.slot.role == Role::Human)
    }

    pub fn update(&mut self, player: Option<(Vec2, f32, Vec2)>, dt: f32) {
        self.update_step(player, dt, true);
    }

    fn step_prep_phase(&mut self, dt: f32) -> bool {
        if dt > 0.0 {
            self.prep_timer = (self.prep_timer - dt).max(0.0);
        }
        for i in 0..MAX_SLOTS {
            let is_bot = self.fighters[i]
                .as_ref()
                .is_some_and(|f| f.slot.role.is_bot());
            if !is_bot || self.prep_ready[i] {
                continue;
            }
            if dt > 0.0 {
                self.bot_prep_delay[i] = (self.bot_prep_delay[i] - dt).max(0.0);
            }
            if self.bot_prep_delay[i] > 0.0 && self.prep_timer > 0.0 {
                continue;
            }
            if self.rules.play_mode == PlayMode::TeamDeathmatch {
                self.init_tdm_bot_loadout(i);
            }
            if self.ruin.is_none() && !self.spawn_points.is_empty() {
                let ally_choices: Vec<usize> = (0..MAX_SLOTS)
                    .filter(|&j| j != i && self.fighters[j].is_some() && self.same_team(i, j))
                    .filter_map(|j| match self.selected_spawn[j] {
                        Some(SpawnChoice::Point(idx)) => Some(idx),
                        _ => None,
                    })
                    .collect();
                let weapon = self.fighters[i]
                    .as_ref()
                    .map_or(WeaponKind::Carbine, |f| f.pending_weapon);
                let pt = if let Some(custom) = self.fighters[i]
                    .as_mut()
                    .and_then(|f| f.custom_bot.as_mut())
                {
                    custom.choose_opening_spawn_point(
                        &self.board,
                        &self.spawn_points,
                        &ally_choices,
                        weapon,
                    )
                } else {
                    crate::bots::sdk::default_opening_spawn_choice(
                        &self.board,
                        &self.spawn_points,
                        &ally_choices,
                        weapon,
                    )
                }
                .min(self.spawn_points.len() - 1);
                self.selected_spawn[i] = Some(SpawnChoice::Point(pt));
            }
            self.prep_ready[i] = true;
        }
        if self.all_active_prep_ready() || self.prep_timer <= 0.0 {
            for i in 0..MAX_SLOTS {
                if self.fighters[i].is_none() {
                    continue;
                }
                if self.selected_spawn[i].is_none() && !self.spawn_points.is_empty() {
                    self.selected_spawn[i] = Some(SpawnChoice::Point(i % self.spawn_points.len()));
                }
                self.prep_ready[i] = true;
            }
            self.prep_timer = 0.0;
            self.human_deploy_requested = true;
            for i in 0..MAX_SLOTS {
                if self.fighters[i]
                    .as_ref()
                    .is_some_and(|f| f.slot.role == Role::Human)
                {
                    self.human_deploy_requested_slots[i] = true;
                }
            }
            true
        } else {
            false
        }
    }

    pub fn update_step(
        &mut self,
        player: Option<(Vec2, f32, Vec2)>,
        dt: f32,
        allow_ai_think: bool,
    ) {
        if self.flight().is_none() {
            return self.step_ground(player,dt,allow_ai_think);
        }
        // Keep aircraft occupants out of ground targeting, movement, loot
        // and damage. They remain in the survival count throughout the tick.
        let mut flying=Vec::new();
        for i in 0..MAX_SLOTS {
            if self.airborne(i) && let Some(f)=self.fighters[i].as_mut() {
                flying.push((i,f.hp,self.human_inputs[i].take()));
                f.hp=0.;
            }
        }
        self.step_ground(player,dt,allow_ai_think);
        for (i,hp,input) in flying {
            if let Some(f)=self.fighters[i].as_mut() { f.hp=hp; }
            self.human_inputs[i]=input;
        }
        self.step_airlift(dt);
    }

    fn step_ground(&mut self,player:Option<(Vec2,f32,Vec2)>,dt:f32,allow_ai_think:bool) {
        self.paths.clear();
        self.impacts.clear();
        self.destroyed_tiles.clear();
        self.human_respawned = None;
        self.sound_events.clear();
        self.world_cues.clear();
        if self.rules.battle().elimination {
            if self.prep_timer > 0. {
                self.deploy_survival(dt);
                return;
            }
            self.storm_damage(dt);
            self.drowning_damage(dt);
        }
        if self.prep_timer > 0.0 && !self.step_prep_phase(dt) {
            return;
        }
        // The local player is stepped by Game. Idle human seats still need
        // the same animated hit contour and previous pose as a neutral input
        // on the server. The training facility owns its own target motions.
        if !self.server_authoritative && self.facility.is_none() {
            for f in self
                .fighters
                .iter_mut()
                .flatten()
                .filter(|f| f.slot.role == Role::Human)
                .skip(1)
            {
                if f.hp > 0. {
                    f.previous = f.pos;
                    f.animation.advance(dt, false, false, f.lift > 0.);
                }
            }
        }
        let world_size = self.board.size();
        if let Some((pos, lift, facing)) = player
            && let Some(f) = self
                .fighters
                .iter_mut()
                .flatten()
                .find(|f| f.slot.role == Role::Human && f.hp > 0.)
        {
            f.previous = f.pos;
            f.velocity = (pos - f.pos) / dt.max(0.001);
            f.pos = pos;
            f.lift = lift;
            if facing.length_squared() > 0.01 {
                f.facing = facing.normalize();
            }
            f.camera_offset = initial_camera_offset(f.pos, world_size);
        }
        self.cues.clear();
        self.fire_hurt_slots = [false; MAX_SLOTS];
        if dt <= 0. || self.is_finished() {
            return;
        }
        self.time += dt;
        self.drill_tick(dt);
        self.team_chat_log
            .retain(|m| self.time - m.time <= TEAM_MSG_HUD_TTL);
        self.delivered_team_msgs.clear();
        if !self.pending_team_msgs.is_empty() {
            let msgs = std::mem::take(&mut self.pending_team_msgs);
            for &msg in &msgs {
                for j in 0..MAX_SLOTS {
                    if j == msg.sender || self.team_of(j) != msg.team {
                        continue;
                    }
                    if let Some(ally) = self.fighters[j].as_mut()
                        && ally.hp > 0.0
                        && ally.slot.role.is_bot()
                    {
                        if let Some(custom) = ally.custom_bot.as_mut() {
                            custom.on_team_message(msg);
                        } else {
                            ally.brain.on_team_message(msg);
                        }
                    }
                }
            }
            self.delivered_team_msgs = msgs;
        }
        self.trails.retain_mut(|t| {
            t.age += dt;
            t.age < 0.07
        });
        self.drops.retain_mut(|d| {
            d.age += dt;
            if let Some((owner, _, height)) = &mut d.landing {
                if self.fighters[*owner].as_ref().is_none_or(|f| f.hp <= 0.) {
                    return false;
                }
                if *height > 0. {
                    *height = (*height - crate::game::SPEAR_FALL_SPEED * dt).max(0.);
                    if *height == 0. {
                        self.world_cues.push(SoundCue::SpearDrop { pos: d.pos });
                    }
                }
                return true;
            }
            if d.death.is_some() || d.rack() {
                return true;
            }
            d.ttl -= dt;
            d.ttl > 0.0
        });
        for cr in &mut self.crates {
            cr.age += dt;
        }
        let bal = crate::balance::combat_balance();
        match self.rules.play_mode {
            PlayMode::TeamDeathmatch => {
                self.crate_timer -= dt;
                if self.crate_timer <= 0.0 {
                    let count = usize::from(self.config.crate_count).clamp(1, 6);
                    self.spawn_crates(count);
                    self.crate_timer = f32::from(self.config.crate_interval.max(5));
                }
            }
            PlayMode::ControlPoint => {
                self.step_control_points(dt);
            }
            PlayMode::Legacy | PlayMode::Survival => {
                if self.survival.is_some() && self.prep_timer <= 0.0 {
                    self.step_fleet(dt);
                    self.step_airspace();
                } else if self.config.mode == MatchMode::LootDeathmatch {
                    self.crate_timer -= dt;
                    if self.crate_timer <= 0.0 {
                        let active_players = self.fighters.iter().flatten().count();
                        let count = usize::from(self.config.crate_count)
                            .max((active_players + 1) / 2)
                            .clamp(2, 16);
                        self.spawn_crates(count);
                        self.crate_timer = f32::from(self.config.crate_interval.max(5));
                    }
                }
            }
        }

        // Advance spawn invulnerability, hit-merge window, death respawns, and out-of-combat regen.
        let dm = self.is_deathmatch();
        let legacy_mode = self.config.mode;
        let play_mode = self.rules.play_mode;
        for i in 0..MAX_SLOTS {
            if i > 0 && self.battle_rules().sandbox {
                continue;
            }
            let needs_respawn = if let Some(f) = self.fighters[i].as_mut() {
                if f.hp > 0. {
                    f.invuln_timer = (f.invuln_timer - dt).max(0.0);
                    f.damage_window_timer = (f.damage_window_timer - dt).max(0.0);
                    if f.damage_window_timer <= 0.0 {
                        f.damage_window_max = 0;
                    }
                    if self.rules.battle().regen
                        && f.hp < bal.regen_limit()
                        && self.time - f.last_hurt >= bal.regen_delay
                    {
                        f.hp = (f.hp + bal.regen_rate * dt).min(bal.regen_limit());
                    }
                    false
                } else if dm {
                    f.respawn_timer = (f.respawn_timer - dt).max(0.0);
                    if f.slot.role == Role::Human && play_mode != PlayMode::Legacy {
                        let requested = if self.server_authoritative {
                            self.human_deploy_requested_slots[i]
                        } else {
                            self.human_deploy_requested
                        };
                        f.respawn_timer <= 0.0 && requested
                    } else {
                        f.respawn_timer <= 0.0
                    }
                } else {
                    false
                }
            } else {
                false
            };

            if needs_respawn {
                let is_human = self.fighters[i]
                    .as_ref()
                    .is_some_and(|f| f.slot.role == Role::Human);
                let spawn_tile = if self.spawn_points.is_empty() {
                    if is_human
                        && (if self.server_authoritative {
                            self.human_initial_deploy_slots[i]
                        } else {
                            self.human_initial_deploy
                        })
                        && let Some(home_tile) = self.fighters[i].as_ref().map(|f| f.slot.tile)
                        && self.board.cell_kind(home_tile) == CellKind::Floor
                    {
                        home_tile
                    } else {
                        self.pick_safe_respawn_tile(i)
                    }
                } else if is_human {
                    self.resolve_spawn_tile(i)
                } else {
                    if self.time > 0.5 && self.selected_spawn[i].is_some() {
                        let safe_ally = if self.has_multi_member_teams()
                            && self.next_u64().is_multiple_of(2)
                        {
                            (0..MAX_SLOTS).find(|&j| {
                                j != i
                                    && self.same_team(i, j)
                                    && !self.is_ally_in_combat(j)
                            })
                        } else {
                            None
                        };
                        self.selected_spawn[i] = Some(if let Some(ally) = safe_ally {
                            SpawnChoice::Ally(ally)
                        } else {
                            SpawnChoice::Point(self.pick_safest_spawn_point_idx(i))
                        });
                    }
                    self.resolve_spawn_tile(i)
                };
                let spawn = center(spawn_tile);
                let stats_copy = self.stats;
                let arena_center = Vec2::splat(self.board.size() * 0.5);
                if play_mode == PlayMode::ControlPoint
                    && self.fighters[i]
                        .as_ref()
                        .is_some_and(|f| f.slot.role.is_bot())
                {
                    let summary = self.team_score_summary(i);
                    let snap = ShopSnapshot {
                        gold: self.gold[i],
                        owned_weapon: self.owned_weapon[i],
                        pending_armor: self.pending_armor[i],
                        pending_throwable: self.pending_throwable[i],
                        pending_ammo_packs: self.pending_ammo_packs[i],
                        my_team_score: summary.my_team_score,
                        enemy_top_score: summary.enemy_top_score,
                        target_score: summary.target_score,
                    };
                    let custom_plan = self.fighters[i]
                        .as_mut()
                        .and_then(|f| f.custom_bot.as_mut())
                        .and_then(|c| c.choose_shop_purchases(&self.board, snap));
                    if let Some(items) = custom_plan {
                        for item in items {
                            let _ = self.buy_shop_item(i, item);
                        }
                    } else {
                        self.bot_shop_purchase(i);
                    }
                }
                let owned_w = self.owned_weapon[i];
                let bought_armor = self.pending_armor[i];
                let bought_throw = self.pending_throwable[i];
                let human_throw = self.rules.human_throwable;
                let unlocked = self.unlocked_weapons_for(i);
                let teammate_weapons = self.teammate_weapons_for(i);
                let mut picked_weapon_for_slot = None;
                if let Some(f) = self.fighters[i].as_mut() {
                    let next_weapon = match play_mode {
                        PlayMode::ControlPoint => owned_w,
                        PlayMode::TeamDeathmatch => match f.slot.role {
                            Role::Human => {
                                if unlocked.contains(&f.pending_weapon) {
                                    f.pending_weapon
                                } else {
                                    unlocked.first().copied().unwrap_or(f.pending_weapon)
                                }
                            }
                            Role::Bot(_) | Role::Author(_)
                                if let Some(level) = f.slot.role.bot_level() =>
                            {
                                if self.time <= 0.5 && unlocked.contains(&f.pending_weapon) {
                                    f.pending_weapon
                                } else {
                                    let fallback = unlocked.first().copied().unwrap_or(f.slot.weapon);
                                    let pick = if let Some(custom) = f.custom_bot.as_ref() {
                                        custom.choose_tdm_respawn_weapon(
                                            level,
                                            &self.board,
                                            &unlocked,
                                            &teammate_weapons,
                                            fallback,
                                            &stats_copy,
                                        )
                                    } else {
                                        f.brain
                                            .choose_respawn_weapon(level, &self.board, fallback, &stats_copy)
                                    };
                                    if unlocked.contains(&pick) { pick } else { fallback }
                                }
                            }
                            Role::Empty | Role::Bot(_) | Role::Author(_) => {
                                unlocked.first().copied().unwrap_or(f.slot.weapon)
                            }
                        },
                        PlayMode::Legacy | PlayMode::Survival => match legacy_mode {
                            MatchMode::Elimination => f.slot.weapon,
                            MatchMode::LootDeathmatch => WeaponKind::Dagger,
                            MatchMode::LoadoutDeathmatch => match f.slot.role {
                                Role::Human => f.pending_weapon,
                                Role::Bot(_) | Role::Author(_)
                                    if let Some(level) = f.slot.role.bot_level() =>
                                {
                                    if let Some(custom) = f.custom_bot.as_ref() {
                                        custom.choose_respawn_weapon(
                                            level,
                                            &self.board,
                                            f.slot.weapon,
                                            &stats_copy,
                                        )
                                    } else {
                                        f.brain.choose_respawn_weapon(
                                            level,
                                            &self.board,
                                            f.slot.weapon,
                                            &stats_copy,
                                        )
                                    }
                                }
                                Role::Empty | Role::Bot(_) | Role::Author(_) => f.slot.weapon,
                            },
                        },
                    };
                    let next_weapon = if AIRDROP_WEAPONS.contains(&next_weapon) {
                        WeaponKind::Carbine
                    } else {
                        next_weapon
                    };
                    f.slot.weapon = next_weapon;
                    f.pos = spawn;
                    f.previous = spawn;
                    f.velocity = Vec2::ZERO;
                    f.facing = (arena_center - spawn).try_normalize().unwrap_or(Vec2::X);
                    f.hp = max_hp();
                    f.flash = 0.0;
                    f.lift = 0.0;
                    f.vertical_speed = 0.0;
                    f.air_velocity = Vec2::ZERO;
                    f.ice_velocity = Vec2::ZERO;
                    f.jump_cooldown = 0.0;
                    f.last_hurt = self.time - 100.0;
                    f.last_hurt_dir = None;
                    f.last_attack = self.time - 100.0;
                    f.damage_window_timer = 0.0;
                    f.damage_window_max = 0;
                    f.cover = Default::default();
                    f.respawn_timer = 0.0;
                    f.invuln_timer = bal.spawn_invuln;
                    f.camera_offset = initial_camera_offset(spawn, world_size);
                    f.next_trigger = 0.;
                    f.gun_trigger = None;
                    f.grenade_cooldown = 0.0;
                    f.switch_cooldown = 0.0;
                    f.drop_cooldown = 0.0;
                    f.pending_weapon = next_weapon;
                    picked_weapon_for_slot = Some(next_weapon);
                    f.loadout = Loadout::single_weapon(next_weapon);
                    f.armor = match play_mode {
                        PlayMode::TeamDeathmatch => ArmorState::from_level(ArmorLevel::Lv1),
                        PlayMode::ControlPoint => ArmorState::from_level(bought_armor),
                        PlayMode::Legacy | PlayMode::Survival => {
                            if legacy_mode == MatchMode::LootDeathmatch {
                                ArmorState::NONE
                            } else {
                                ArmorState::from_level(f.slot.armor)
                            }
                        }
                    };
                    f.burn.clear();
                    f.in_smoke = false;
                    f.smoke_blind = 0.0;
                    f.dagger = Default::default();
                    f.arm = Arm::new(next_weapon, &self.tuning, &self.profiles);
                    match play_mode {
                        PlayMode::TeamDeathmatch => {
                            let default_g = {
                                let d = self.board.density();
                                if d <= 18 {
                                    GrenadeKind::Smoke
                                } else if d >= 28 {
                                    GrenadeKind::Incendiary
                                } else {
                                    GrenadeKind::Frag
                                }
                            };
                            let throwable = if f.slot.role == Role::Human {
                                bought_throw.unwrap_or(human_throw)
                            } else if let Some(kind) = bought_throw {
                                kind
                            } else if let Some(custom) = f.custom_bot.as_ref() {
                                custom.choose_respawn_throwable(&self.board, legacy_mode, default_g)
                            } else {
                                default_g
                            };
                            f.loadout.slots[grenade::SLOT_THROWABLE] =
                                Some(SlotEntry::throwable(throwable, 1));
                        }
                        PlayMode::ControlPoint => {
                            if let Some(kind) = bought_throw {
                                f.loadout.slots[grenade::SLOT_THROWABLE] =
                                    Some(SlotEntry::throwable(kind, 1));
                            }
                        }
                        PlayMode::Legacy | PlayMode::Survival => {
                            if legacy_mode == MatchMode::LoadoutDeathmatch
                                && let Some(custom) = f.custom_bot.as_ref()
                                && let Some(kind) =
                                    custom.choose_initial_throwable(&self.board, legacy_mode)
                            {
                                f.loadout.slots[grenade::SLOT_THROWABLE] =
                                    Some(SlotEntry::throwable(kind, 1));
                            }
                        }
                    }
                    if let Some(custom) = f.custom_bot.as_mut() {
                        custom.on_respawn(spawn);
                    } else {
                        f.brain.on_respawn(spawn);
                    }
                    f.think_cooldown_ticks = if cfg!(test) { 0 } else { (i % 3) as u8 };
                    if f.slot.role == Role::Human {
                        self.human_respawned = Some((spawn, f.facing, next_weapon));
                    }
                }
                if let Some(w) = picked_weapon_for_slot {
                    self.spawned_weapon[i] = w;
                    self.owned_weapon[i] = w;
                }
                if is_human {
                    if self.server_authoritative
                        && let Some(f) = &mut self.fighters[i]
                    {
                        f.loadout.thrown = false;
                        f.reset_special();
                        f.restore_mode();
                        f.grenade_hand.reset();
                        f.inventory.clear();
                        if play_mode != PlayMode::Legacy {
                            f.inventory.equip_backpack(BackpackKind::Lv1);
                        }
                        if let Some(caliber) = AmmoCaliber::for_weapon(f.slot.weapon) {
                            let count = AmmoCaliber::reserve(f.slot.weapon)
                                + u16::from(self.pending_ammo_packs[i])
                                    * caliber.pickup_box_count();
                            f.inventory
                                .add_item(crate::inventory::InvItemKind::Ammo { caliber, count });
                        }
                        f.switch_cooldown = 0.;
                        self.human_inputs[i] = None;
                        self.set_slot_pointer(i, None);
                    }
                    self.human_respawn_ammo_packs = self.pending_ammo_packs[i];
                    self.pending_ammo_packs[i] = 0;
                    self.human_deploy_requested = false;
                    self.human_initial_deploy = false;
                    self.human_deploy_requested_slots[i] = false;
                    self.human_initial_deploy_slots[i] = false;
                } else {
                    self.pending_ammo_packs[i] = 0;
                    if play_mode == PlayMode::TeamDeathmatch {
                        self.pending_throwable[i] = None;
                    }
                }
                if play_mode == PlayMode::ControlPoint {
                    self.pending_armor[i] = ArmorLevel::None;
                    self.pending_throwable[i] = None;
                }
            }
        }

        #[derive(Clone, Copy)]
        struct Snap {
            frame: crate::hero::HeroFrame,
            skin: HeroSkin,
            previous: Vec2,
            pos: Vec2,
            velocity: Vec2,
            facing: Vec2,
            hp: f32,
            armor: ArmorLevel,
            lift: f32,
            weapon: WeaponKind,
            invuln: bool,
            reloading: bool,
            burning: bool,
            aiming: bool,
        }
        let snaps: [Option<Snap>; MAX_SLOTS] = std::array::from_fn(|i| {
            self.fighters[i]
                .as_ref()
                .filter(|f| f.hp > 0.)
                .map(|f| Snap {
                    frame: f.animation.frame(),
                    skin: self.skin_of(i),
                    previous: f.previous,
                    pos: f.pos,
                    velocity: f.velocity,
                    facing: f.facing,
                    hp: f.hp,
                    armor: f.armor.level,
                    lift: f.lift,
                    weapon: f.slot.weapon,
                    invuln: f.invuln_timer > 0.0,
                    reloading: f.arm.is_reloading(),
                    burning: f.burn.is_burning(),
                    aiming: f.arm.is_aiming(),
                })
        });

        let mut sound_buf: [Option<SoundEvent>; MAX_SLOTS * 4] = [None; MAX_SLOTS * 4];
        let mut sound_count = 0usize;
        let mut push_sound = |src: usize, pos: Vec2, kind: SoundKind, loudness: f32| {
            if sound_count < sound_buf.len() {
                sound_buf[sound_count] = Some(SoundEvent::with_loudness(
                    Some(src),
                    pos,
                    kind,
                    loudness,
                ));
                sound_count += 1;
            }
        };

        let mut brace_attacks: [(usize, f32, f32, f32); MAX_SLOTS] =
            [(usize::MAX, 0., 0., 0.); MAX_SLOTS];
        let mut brace_count = 0usize;
        let mut slashes = Vec::new();
        let mut hand_detonations = Vec::new();
        let mut bot_interactions: [Option<(usize, Option<usize>)>; MAX_SLOTS] = [None; MAX_SLOTS];
        let mut interact_count = 0usize;
        let mut radio_buf: [Option<(usize, TeamPacket)>; MAX_SLOTS] = [None; MAX_SLOTS];
        let mut radio_count = 0usize;
        let mut drop_actions: [Option<(usize, BotDropAction)>; MAX_SLOTS] = [None; MAX_SLOTS];
        let mut drop_action_count = 0usize;
        let team_summaries: [TeamState; MAX_SLOTS] =
            std::array::from_fn(|slot| self.team_score_summary(slot));
        let mut zone_buf = [ControlZoneInfo {
            id: 0,
            pos: Vec2::ZERO,
            radius: 0.0,
            remaining: 0.0,
            max_duration: 1.0,
            owner: None,
            contested: false,
            team_counts: [0; 2],
        }; 4];
        let mut zone_len = 0usize;
        for z in &self.zones {
            if zone_len < zone_buf.len() {
                zone_buf[zone_len] = ControlZoneInfo {
                    id: z.id,
                    pos: z.pos,
                    radius: z.radius,
                    remaining: z.remaining,
                    max_duration: z.max_duration,
                    owner: z.owner,
                    contested: z.contested,
                    team_counts: z.team_counts,
                };
                zone_len += 1;
            }
        }
        let mut barrel_wood_hits: [(IVec2, u32); MAX_SLOTS] = [(IVec2::ZERO, 0); MAX_SLOTS];
        let mut barrel_wood_count = 0usize;

        let overwatch_slot = if !dm
            && self.time - self.last_damage > 11.0
            && self.survivors() == 2
            && !self.human().is_some_and(|f| f.hp > 0.)
        {
            self.fighters
                .iter()
                .enumerate()
                .filter_map(|(id, slot)| slot.as_ref().filter(|f| f.hp > 0.).map(|_| id))
                .min()
        } else {
            None
        };

        let orders=self.patrol_inputs(dt);
        let survival_orders = self.survival_bot_inputs(dt);
        let active_smokes = self.grenades.smoke_occluders();
        let mut threat_buf = [GrenadeThreat {
            pos: Vec2::ZERO,
            velocity: Vec2::ZERO,
            kind: GrenadeKind::Frag,
            fuse: 0.,
            radius: 0.,
        }; 16];
        let mut threat_len = 0usize;
        for g in &self.grenades.active {
            if threat_len < threat_buf.len() {
                let rad = match g.kind {
                    GrenadeKind::Frag => bal.frag_radius,
                    GrenadeKind::Smoke => bal.smoke_radius,
                    GrenadeKind::Incendiary => bal.fire_spread_radius,
                };
                threat_buf[threat_len] = GrenadeThreat {
                    pos: g.pos,
                    velocity: g.vel,
                    kind: g.kind,
                    fuse: g.fuse,
                    radius: rad,
                };
                threat_len += 1;
            }
        }
        let mut fire_buf = [FireHazard {
            pos: Vec2::ZERO,
            radius: 0.,
            remaining: 0.,
        }; 64];
        let mut fire_len = 0usize;
        'fire_collect: for fz in &self.grenades.fires {
            for patch in fz.active_patch_positions() {
                if fire_len >= fire_buf.len() {
                    break 'fire_collect;
                }
                fire_buf[fire_len] = FireHazard {
                    pos: patch,
                    radius: grenade::FIRE_CELL * 0.9,
                    remaining: fz.remaining,
                };
                fire_len += 1;
            }
        }

        let mut rank_order = [0usize; MAX_SLOTS];
        let total_fighters = self.rankings_into(&mut rank_order);
        let mut rank_of = [0usize; MAX_SLOTS];
        for (idx, &slot) in rank_order[..total_fighters].iter().enumerate() {
            rank_of[slot] = idx + 1;
        }
        let alive_fighters = self.survivors();
        let leader_kills = self
            .stats
            .iter()
            .map(|s| s.eliminations)
            .max()
            .unwrap_or(0);
        let total_kills = self.total_kills();
        let standings: [ai::MatchStanding; MAX_SLOTS] = std::array::from_fn(|i| ai::MatchStanding {
            mode: self.config.mode,
            rank: rank_of[i],
            total_fighters,
            alive_fighters,
            kills: self.stats[i].eliminations,
            deaths: self.stats[i].deaths,
            damage_dealt: self.stats[i].damage,
            leader_kills,
            total_kills,
            target_kills: if dm { self.config.target_kills } else { 1 },
        });

        let alive_bots = self
            .fighters
            .iter()
            .filter(|slot| {
                slot.as_ref()
                    .is_some_and(|f| f.hp > 0. && f.slot.role.is_bot())
            })
            .count();
        let base_skip: u8 = if cfg!(test) {
            0
        } else if alive_bots > 16 {
            3
        } else if alive_bots > 8 {
            2
        } else if alive_bots >= 4 {
            1
        } else {
            0
        };
        const PER_BOT_BUDGET_US: u32 = 220;
        const FRAME_AI_BUDGET_US: u32 = 2_000;
        self.ai_tick_counter = self.ai_tick_counter.wrapping_add(1);
        let rot = if cfg!(test) {
            0
        } else {
            (self.ai_tick_counter as usize) % MAX_SLOTS
        };
        let mut frame_ai_us: u32 = 0;

        let human_map = self.map_view();
        let (tail, head) = self.fighters.split_at_mut(rot);
        for (i, slot) in head
            .iter_mut()
            .enumerate()
            .map(|(k, s)| (rot + k, s))
            .chain(tail.iter_mut().enumerate())
        {
            let Some(f) = slot.as_mut() else {
                continue;
            };
            if f.hp <= 0. {
                continue;
            }
            let is_server_human = self.server_authoritative && f.slot.role == Role::Human;
            let walking_deck=self.board.on_cruise(f.pos);
            let riding = self
                .survival
                .as_ref()
                .is_some_and(|r| r.boats.iter().any(|b| b.seats.contains(&Some(i as u8))));
            let level = if let Some(lvl) = f.slot.role.bot_level() {
                lvl
            } else if is_server_human {
                Level::Hard
            } else {
                continue;
            };

            // Update bot virtual player-monitor camera (480x270 + Sniper AimLook pan).
            let aim_lead = match &f.arm {
                Arm::Magazine(g) => {
                    f.facing.normalize_or_zero() * (g.settings[Field::AimLook] * g.aim.pose_progress())
                }
                Arm::Shells(g) => {
                    f.facing.normalize_or_zero() * (g.settings[Field::AimLook] * g.aim.pose_progress())
                }
                Arm::Blade { .. } => Vec2::ZERO,
            };
            let span = vec2(WIDTH, HEIGHT);
            let world_size = self.board.size();
            let raw = f.pos - span * 0.5 + aim_lead;
            let cam_target = vec2(
                clamp_cam_axis(raw.x, world_size, span.x),
                clamp_cam_axis(raw.y, world_size, span.y),
            );
            let cam_weight = 1.0 - (-6.0 * dt).exp();
            f.camera_offset += (cam_target - f.camera_offset) * cam_weight;

            let skip_think = if cfg!(test) {
                false
            } else if !allow_ai_think {
                true
            } else if f.think_cooldown_ticks > 0 {
                f.think_cooldown_ticks -= 1;
                true
            } else {
                frame_ai_us >= FRAME_AI_BUDGET_US
            };

            if let Some(clock) = &mut f.gun_trigger {
                clock.advance(dt);
                f.next_trigger = clock.remaining().max(-1.);
            } else {
                f.next_trigger = (f.next_trigger - dt).max(-1.0);
            }
            f.grenade_cooldown = (f.grenade_cooldown - dt).max(0.0);
            f.switch_cooldown = (f.switch_cooldown - dt).max(0.0);
            f.stow_left = (f.stow_left - dt).max(0.);
            f.drop_cooldown = (f.drop_cooldown - dt).max(0.0);

            let input = if self.rules.battle().guards && i >= guards::FIRST {
                orders[i]
            } else if self.survival.is_some() && i < guards::FIRST && f.slot.role.is_bot() {
                survival_orders[i]
            } else if is_server_human {
                let raw = self.human_inputs[i].unwrap_or_default();
                // Keep continuous state (movement, run, aim, ads, held) between packets while
                // consuming single-tick edge triggers once.
                self.human_inputs[i] = Some(BotInput {
                    movement: raw.movement,
                    run: raw.run,
                    aim: raw.aim,
                    ads: raw.ads,
                    held: raw.held,
                    dive: raw.dive,
                    ..BotInput::default()
                });
                if riding {
                    BotInput{movement:Vec2::ZERO,jump:false,dive:false,..raw}
                }else{raw}
            } else if skip_think {
                let mut cached = f.last_bot_input;
                cached.pressed = false;
                cached.jump = false;
                cached.interact = false;
                cached.reload = false;
                cached.switch_slot = None;
                cached.pickup_replace_slot = None;
                cached.throw_grenade = None;
                cached.team_message = None;
                cached.drop_item = None;
                cached
            } else {
                let t0 = std::time::Instant::now();
                let screen = f.screen_rect();
                let screen_vis = Rect::new(
                    screen.x - RADIUS,
                    screen.y - RADIUS,
                    screen.w + RADIUS * 2.0,
                    screen.h + RADIUS * 2.0,
                );

            // Bot vision is bound by BOTH 120° FOV+obstacles AND the 480x270 monitor screen.
            let mut vis_buf = [VisibleEnemy {
                id: 0,
                pos: Vec2::ZERO,
                velocity: Vec2::ZERO,
                facing: Vec2::X,
                hp: 0.,
                armor: ArmorLevel::None,
                lift: 0.,
                weapon: WeaponKind::Carbine,
                invuln: false,
                reloading: false,
                burning: false,
                aiming: false,
            }; MAX_SLOTS];
            let mut vis_len = 0usize;
            let smoke_blinded = f.smoke_blind > 0.0;
            if !smoke_blinded {
                let my_team = self.rules.teams[i];
                let legacy = self.rules.play_mode == PlayMode::Legacy;
                for (j, snap) in snaps.iter().enumerate() {
                    if j == i || (!legacy && self.rules.teams[j] == my_team) {
                        continue;
                    }
                    let Some(s) = snap else {
                        continue;
                    };
                    if screen_vis.contains(s.pos)
                        && (fog::can_see_with_smoke(
                            &self.board,
                            f.pos,
                            f.facing,
                            f.lift > 0.,
                            &active_smokes,
                            s.pos,
                        ) || (f.pos.distance_squared(s.pos) <= (RADIUS * 2.1).powi(2)
                            && fog::has_los_with_smoke(
                                &self.board,
                                f.pos,
                                s.pos,
                                f.lift > 0.,
                                &active_smokes,
                            )))
                    {
                        vis_buf[vis_len] = VisibleEnemy {
                            id: j,
                            pos: s.pos,
                            velocity: s.velocity,
                            facing: s.facing,
                            hp: s.hp,
                            armor: s.armor,
                            lift: s.lift,
                            weapon: s.weapon,
                            invuln: s.invuln,
                            reloading: s.reloading,
                            burning: s.burning,
                            aiming: s.aiming,
                        };
                        vis_len += 1;
                    }
                }
            }

            let mut shot_buf = [IncomingShot {
                pos: Vec2::ZERO,
                dir: Vec2::X,
                speed: 0.,
                height: GRIP_HEIGHT,
            }; 16];
            let mut shot_len = 0usize;
            if !smoke_blinded {
                let my_team = self.rules.teams[i];
                let legacy = self.rules.play_mode == PlayMode::Legacy;
                for b in &self.bullets {
                    if b.owner == i
                        || (!legacy && self.rules.teams[b.owner] == my_team)
                        || shot_len >= shot_buf.len()
                    {
                        continue;
                    }
                    if screen_vis.contains(b.pos)
                        && f.pos.distance_squared(b.pos) <= 220.0 * 220.0
                        && fog::can_see_with_smoke(
                            &self.board,
                            f.pos,
                            f.facing,
                            f.lift > 0.,
                            &active_smokes,
                            b.pos,
                        )
                    {
                        shot_buf[shot_len] = IncomingShot {
                            pos: b.pos,
                            dir: b.dir,
                            speed: b.speed,
                            height: b.height,
                        };
                        shot_len += 1;
                    }
                }
            }

            let mut crate_buf = [CrateInfo { pos: Vec2::ZERO }; 16];
            let mut crate_len = 0usize;
            if !smoke_blinded {
                for cr in &self.crates {
                    if crate_len >= crate_buf.len() {
                        break;
                    }
                    if screen_vis.contains(cr.pos)
                        && (fog::can_see_with_smoke(
                            &self.board,
                            f.pos,
                            f.facing,
                            f.lift > 0.,
                            &active_smokes,
                            cr.pos,
                        ) || f.pos.distance_squared(cr.pos) <= (INTERACT_RADIUS * 1.4).powi(2))
                    {
                        crate_buf[crate_len] = CrateInfo { pos: cr.pos };
                        crate_len += 1;
                    }
                }
            }

                let mut drop_buf = Vec::new();
                if !smoke_blinded {
                    for dr in self.drops.iter().filter(|d| d.landing.is_none()) {
                        let (drop_weapon, drop_throwable, drop_armor, drop_ammo) = match dr.item {
                            DropItem::Slot(SlotEntry {
                                item: SlotItem::Weapon(w),
                                ..
                            }) => (Some(w), None, None, None),
                            DropItem::Slot(SlotEntry {
                                item: SlotItem::Throwable(g),
                                count,
                                ..
                            }) => (None, Some((g, count)), None, None),
                            DropItem::Armor(vest) => (None, None, Some(vest), None),
                            DropItem::Ammo { caliber, count } => {
                                (None, None, None, Some((caliber, count)))
                            }
                            _ => continue,
                        };
                        if screen_vis.contains(dr.pos)
                            && (fog::can_see_with_smoke(
                                &self.board,
                                f.pos,
                                f.facing,
                                f.lift > 0.,
                                &active_smokes,
                                dr.pos,
                            ) || f.pos.distance_squared(dr.pos)
                                <= (INTERACT_RADIUS * 1.4).powi(2))
                        {
                            drop_buf.push(DropInfo {
                                pos: dr.pos,
                                weapon: drop_weapon,
                                throwable: drop_throwable,
                                armor: drop_armor,
                                ammo: drop_ammo,
                                ttl: dr.ttl,
                            });
                        }
                    }
                }

            let mut teammate_buf = [VisibleTeammate {
                id: 0,
                pos: Vec2::ZERO,
                hp: 0.,
                armor: ArmorLevel::None,
                weapon: WeaponKind::Carbine,
            }; MAX_SLOTS];
            let mut teammate_len = 0usize;
            if self.rules.play_mode != PlayMode::Legacy {
                let my_team = self.rules.teams[i];
                for (j, snap) in snaps.iter().enumerate() {
                    let Some(s) = snap else {
                        continue;
                    };
                    if j == i || self.rules.teams[j] != my_team {
                        continue;
                    }
                    if teammate_len < teammate_buf.len() {
                        teammate_buf[teammate_len] = VisibleTeammate {
                            id: j,
                            pos: s.pos,
                            hp: s.hp,
                            armor: s.armor,
                            weapon: s.weapon,
                        };
                        teammate_len += 1;
                    }
                }
            }

            let my_team = team_summaries[i].my_team;
            let mut msg_buf = [TeamMessage {
                sender: 0,
                team: 0,
                time: 0.0,
                packet: TeamPacket::quick(ai::TeamSignal::Regroup, None, None),
            }; TEAM_MSG_MAX_INBOX];
            let mut msg_len = 0usize;
            for &m in &self.delivered_team_msgs {
                if m.team == my_team && m.sender != i && msg_len < msg_buf.len() {
                    msg_buf[msg_len] = m;
                    msg_len += 1;
                }
            }

            let aim_look = f.arm.settings().map_or(0.0, |s| s[Field::AimLook]);
            let (ammo, reloading, cycling, aim_ready, throw_ready, throw_charge) = match &f.arm {
                Arm::Magazine(g) => (
                    Some((g.rounds(), g.settings.capacity())),
                    g.reload_progress().is_some(),
                    g.bolt_progress().is_some(),
                    g.is_aiming(),
                    false,
                    0.,
                ),
                Arm::Shells(g) => (
                    Some((g.rounds, g.settings.capacity())),
                    g.loading(),
                    g.cycling(),
                    g.aim.ready(),
                    false,
                    0.,
                ),
                Arm::Blade {
                    throw_cooldown,
                    throw_charge,
                    ..
                } => (None, false, false, true, *throw_cooldown <= 0., *throw_charge),
            };
            let throwable = match f.loadout.slots[grenade::SLOT_THROWABLE] {
                Some(SlotEntry {
                    item: SlotItem::Throwable(g),
                    count,
                    ..
                }) if count > 0 => Some((g, count)),
                _ => None,
            };

            let view = BotView {
                board: &self.board,
                board_version: self.board_version,
                id: i,
                level,
                weapon_kind: f.slot.weapon,
                weapon_class: WeaponClass::from_weapon(f.slot.weapon),
                loadout_slots: f.loadout.slots,
                active_slot: f.loadout.active,
                throwable,
                grenade_cooldown: f.grenade_cooldown,
                switch_cooldown: f.switch_cooldown,
                armor: f.armor,
                settings: f.arm.settings(),
                melee_profile: f.arm.melee_profile(),
                range: f.arm.range(),
                aim_look,
                ammo,
                reloading,
                cycling,
                aim_ready,
                throw_ready,
                throw_charge,
                burning: f.burn.is_burning(),
                pos: f.pos,
                facing: f.facing,
                lift: f.lift,
                hp: f.hp,
                last_hurt: f.last_hurt,
                last_hurt_dir: f.last_hurt_dir,
                next_trigger: f.next_trigger,
                jump_cooldown: f.jump_cooldown,
                invuln_timer: f.invuln_timer,
                time: self.time,
                dt,
                last_damage: self.last_damage,
                overwatch_hold: overwatch_slot == Some(i),
                standing: standings[i],
                team_state: team_summaries[i],
                screen_rect: screen,
                is_deathmatch: dm,
                is_loot_mode: self.config.mode == MatchMode::LootDeathmatch,
                active_smokes: &active_smokes,
                grenade_threats: &threat_buf[..threat_len],
                fire_hazards: &fire_buf[..fire_len],
                visible_enemies: &vis_buf[..vis_len],
                teammates: &teammate_buf[..teammate_len],
                zones: &zone_buf[..zone_len],
                team_messages: &msg_buf[..msg_len],
                incoming_shots: &shot_buf[..shot_len],
                visible_crates: &crate_buf[..crate_len],
                visible_drops: &drop_buf,
            };
                let fresh_input = if let Some(custom) = f.custom_bot.as_mut() {
                    custom.drive(&view)
                } else {
                    f.brain.drive(&view)
                };
                let elapsed_us = t0.elapsed().as_micros().min(u32::MAX as u128) as u32;
                frame_ai_us = frame_ai_us.saturating_add(elapsed_us);
                f.last_think_us = elapsed_us;
                f.last_bot_input = fresh_input;
                let extra = if elapsed_us > PER_BOT_BUDGET_US {
                    (elapsed_us / PER_BOT_BUDGET_US).min(12) as u8
                } else {
                    0
                };
                f.think_cooldown_ticks = base_skip.max(extra);
                fresh_input
            };
            if let Some(pkt) = input.team_message
                && radio_count < radio_buf.len()
            {
                radio_buf[radio_count] = Some((i, pkt));
                radio_count += 1;
            }
            if let Some(act) = input.drop_item
                && f.drop_cooldown <= 0.0
                && drop_action_count < drop_actions.len()
            {
                drop_actions[drop_action_count] = Some((i, act));
                drop_action_count += 1;
            }
            if is_server_human {

                if self.board.deep(f.pos) && self.seats[i].as_ref().is_some_and(|s|s.player.relocated(f.pos)) {
                    f.lift=0.;
                    f.vertical_speed=0.;
                }
                let in_deep_grounded = !riding && !walking_deck && f.lift <= 0. && self.board.deep(f.pos);
                let target = if in_deep_grounded {
                    if f.loadout.active != grenade::SLOT_SIDEARM {
                        f.pre_water_slot = Some(f.loadout.active);
                    }
                    if f.loadout.slot(grenade::SLOT_SIDEARM).is_none()
                        && f.loadout.active != grenade::SLOT_SIDEARM
                    {
                        if let Some(n) = f.arm.rounds() {
                            f.loadout.set_active_ammo(n);
                        }
                        f.loadout.active = grenade::SLOT_SIDEARM;
                        f.reset_special();
                    }
                    Some(grenade::SLOT_SIDEARM)
                } else if riding || walking_deck || !self.board.deep(f.pos) {
                    if input.switch_slot.is_some() {
                        f.pre_water_slot = None;
                        input.switch_slot
                    } else if let Some(prev) = f.pre_water_slot.take()
                        && f.loadout.active == grenade::SLOT_SIDEARM
                        && prev != grenade::SLOT_SIDEARM
                        && f.loadout.slot(prev).is_some()
                    {
                        Some(prev)
                    } else {
                        None
                    }
                } else {
                    input.switch_slot
                };
                if let Some(target) = target.filter(|&s| s < grenade::COMBAT_SLOTS)
                    && target != f.loadout.active
                    && let Some(entry) = f.loadout.slot(target)
                {
                    if f.loadout.active_weapon().is_some()
                        && let Some(rounds) = f.arm.rounds()
                    {
                        f.loadout.set_active_ammo(rounds);
                    }
                    if let Some((kind, _)) = f.loadout.active_throwable()
                        && let Some(fuse) = f.grenade_hand.cancel_or_live_fuse()
                    {
                        self.grenades.spawn_throw_with_fuse(
                            Some(i),
                            kind,
                            f.pos,
                            f.pos + f.facing * 20.,
                            Vec2::ZERO,
                            Some(fuse),
                        );
                        f.loadout.consume_active_throwable();
                    }
                    let stow = f
                        .loadout
                        .active_weapon()
                        .and_then(|_| f.arm.settings())
                        .map_or(0., |s| s[Field::StowTime]);
                    f.reset_special();
                    f.loadout.select_slot(target);
                    if let SlotItem::Weapon(w) = entry.item {
                        f.slot.weapon = w;
                        f.arm = Arm::new_with_ammo(w, entry.ammo, &self.tuning, &self.profiles);
                        f.restore_mode();
                        self.cues.push((i, WeaponCue::Action(SoundCue::Equip(w))));
                    }
                    f.begin_switch(stow);
                }
            } else if let Some(target_slot) = input.switch_slot
                && f.switch_cooldown <= 0.0
                && target_slot < grenade::SLOT_THROWABLE
                && target_slot != f.loadout.active
                && let Some(SlotEntry {
                    item: SlotItem::Weapon(next_w),
                    ammo: next_ammo,
                    ..
                }) = f.loadout.slots[target_slot]
            {
                if let Some(rounds) = f.arm.rounds() {
                    f.loadout.set_active_ammo(rounds);
                }
                if f.loadout.select_slot(target_slot) {
                    f.reset_special();
                    f.slot.weapon = next_w;
                    f.arm = Arm::new_with_ammo(next_w, next_ammo, &self.tuning, &self.profiles);
                    f.restore_mode();
                    f.switch_cooldown = 0.35;
                    self.cues
                        .push((i, WeaponCue::Action(SoundCue::Equip(next_w))));
                }
            }
            let mut throw = input.throw_grenade;
            if is_server_human {
                throw = None;
                if !riding && !walking_deck && self.board.deep(f.pos) {
                    f.grenade_hand.reset();
                } else if let Some((kind, _)) = f.loadout.active_throwable()
                    && f.switch_cooldown <= 0.
                {
                    let release = input.throw_grenade.filter(|req| req.kind == kind);
                    let event = f.grenade_hand.update(
                        Some(kind),
                        input.held,
                        release.is_some(),
                        input.ads,
                        dt,
                    );
                    if event.hand_detonated {
                        hand_detonations.push((i, kind, f.pos));
                        f.invuln_timer = 0.;
                        f.loadout.consume_active_throwable();
                        if let Some(entry) = f.loadout.active_entry()
                            && let SlotItem::Weapon(w) = entry.item
                        {
                            f.slot.weapon = w;
                            f.arm = Arm::new_with_ammo(w, entry.ammo, &self.tuning, &self.profiles);
                            f.restore_mode();
                        }
                    } else if event.threw
                        && let Some(mut req) = release
                    {
                        req.fuse = Some(f.grenade_hand.take_throw_fuse(kind));
                        throw = Some(req);
                    }
                }
            }
            if let Some(req) = throw
                && f.grenade_cooldown <= 0.0
                && let Some(SlotEntry {
                    item: SlotItem::Throwable(owned),
                    count,
                    ..
                }) = f.loadout.slots[grenade::SLOT_THROWABLE]
                && owned == req.kind
                && count > 0
            {
                if is_server_human {
                    f.loadout.consume_active_throwable();
                    if let Some(entry) = f.loadout.active_entry()
                        && let SlotItem::Weapon(w) = entry.item
                    {
                        f.slot.weapon = w;
                        f.arm = Arm::new_with_ammo(w, entry.ammo, &self.tuning, &self.profiles);
                        f.restore_mode();
                    }
                } else if count > 1 {
                    if let Some(entry) = &mut f.loadout.slots[grenade::SLOT_THROWABLE] {
                        entry.count = count - 1;
                    }
                } else {
                    f.loadout.slots[grenade::SLOT_THROWABLE] = None;
                }
                f.invuln_timer = 0.0;
                f.last_attack = self.time;
                if !is_server_human {
                    f.grenade_cooldown = 0.85;
                }
                let clamped_fuse = match req.kind {
                    GrenadeKind::Incendiary => None,
                    GrenadeKind::Frag | GrenadeKind::Smoke => req.fuse.map(|t| {
                        t.clamp(
                            if is_server_human { 0.05 } else { 0.35 },
                            req.kind.cook_duration(),
                        )
                    }),
                };
                self.grenades.spawn_throw_with_fuse(
                    Some(i),
                    req.kind,
                    f.pos,
                    req.target,
                    if is_server_human {
                        Vec2::ZERO
                    } else {
                        f.velocity
                    },
                    clamped_fuse,
                );
                self.cues
                    .push((i, WeaponCue::Action(SoundCue::GrenadeThrow)));
                push_sound(i, f.pos, SoundKind::Grenade, SoundKind::Grenade.max_dist());
            }
            if input.interact && interact_count < bot_interactions.len() {
                bot_interactions[interact_count] = Some((i, input.pickup_replace_slot));
                interact_count += 1;
            }
            if input.held || input.pressed {
                f.invuln_timer = 0.0;
            }

            let mut triggered_reload = false;
            let mut triggered_brace = false;
            let mut emit = |cue| {
                triggered_reload |= matches!(
                    cue,
                    WeaponCue::Gun(CarbineSound::ReloadStart)
                        | WeaponCue::Action(
                            SoundCue::ShotgunShellLoad
                                | SoundCue::SniperRoundLoad
                                | SoundCue::CrossbowDraw
                        )
                );
                triggered_brace |= matches!(cue, WeaponCue::Action(SoundCue::SpearBrace));
                self.cues.push((i, cue));
            };
            f.flash = (f.flash - dt).max(0.);
            let shot = if is_server_human {
                let seat = self.seats[i].as_mut().expect("authoritative human seat");
                let pos = f.pos;
                let point_blank = |from: Vec2, to: Vec2, height: f32| {
                    snaps
                        .iter()
                        .enumerate()
                        .filter_map(|(other, snap)| {
                            let target = (*snap)?;
                            if other == i {
                                return None;
                            }
                            crate::game::round_contact(
                                from,
                                to,
                                height,
                                target.previous,
                                target.pos,
                                RADIUS,
                                Some((
                                    target.frame,
                                    target.skin,
                                    target.facing.x < 0.,
                                    target.lift,
                                )),
                            )
                        })
                        .min_by(f32::total_cmp)
                };
                seat.player.skin=self.slot_skins[i];
                seat.player.on_deck=riding || walking_deck;
                seat.step(f, human_map, input, dt, (self.spread_seed, i, self.launches[i] + 1), point_blank, |cue| {
                    let kind = match cue {
                        WeaponCue::Action(SoundCue::Jump | SoundCue::Land) => Some(SoundKind::JumpLand),
                        WeaponCue::Action(SoundCue::Footstep { running: true }) => Some(SoundKind::RunStep),
                        WeaponCue::Action(SoundCue::Footstep { running: false }) => Some(SoundKind::WalkStep),
                        _ => None,
                    };
                    if let Some(k) = kind {
                        push_sound(i, pos, k, k.max_dist());
                    }
                    emit(cue);
                })
            } else {
                let bal = crate::balance::combat_balance();
                f.fit_active();
                let was_airborne = f.lift > 0.;
                let in_deep = !riding && !walking_deck && self.board.deep(f.pos);
                let in_shallow = !riding && !walking_deck && self.board.shallow(f.pos);
                let healing = f.inventory.treatment.using.is_some();
                let (walk_speed, run_speed) = ai::move_speeds(level);
                let aiming = f.arm.is_aiming();
                let reload_mult = if f.arm.is_reloading() {
                    bal.reload_scale
                        * f.arm.settings().map_or(1., |s| s[Field::ReloadMove])
                } else {
                    1.
                };
                let burden_mult = (1.
                    - bal.burden / 100. * f.inventory.used_capacity() as f32
                        / f.inventory.max_capacity().max(1) as f32)
                    .max(0.1);
                let weight_scale =
                    f.arm.settings().map_or(1., |s| s.move_scale()) * reload_mult * burden_mult;
                let running = input.run
                    && !aiming
                    && !healing
                    && !in_shallow
                    && !in_deep
                    && input.movement.length_squared() > 0.01;
                let braced_now = matches!(&f.arm, Arm::Blade { braced: true, .. });
                let boost_scale = if healing {
                    1.0
                } else {
                    f.inventory.treatment.boost_speed_scale()
                };
                let move_speed = if healing {
                    walk_speed * 0.30
                } else if running {
                    if braced_now && let Some(profile) = f.arm.melee_profile() {
                        run_speed * profile.value(MeleeField::ChargeSpeed) / 100.
                    } else {
                        run_speed
                    }
                } else if aiming {
                    walk_speed
                        * bal.aim_walk_scale
                        * f.arm.settings().map_or(1., |s| s[Field::AdsMove])
                } else {
                    walk_speed
                } * weight_scale
                    * boost_scale;
                let move_dir = input.movement.clamp_length_max(1.0);

                f.jump_cooldown = (f.jump_cooldown - dt).max(0.);
                if in_deep && !was_airborne {
                    f.lift = 0.;
                    f.vertical_speed = 0.;
                    f.air_velocity = Vec2::ZERO;
                } else if input.jump
                    && !was_airborne
                    && !in_deep
                    && !f.burn.is_burning()
                    && f.jump_cooldown <= 0.
                {
                    f.vertical_speed = bal.jump_speed;
                    f.air_velocity = move_dir * move_speed;
                    emit(WeaponCue::Action(SoundCue::Jump));
                    push_sound(
                        i,
                        f.pos,
                        SoundKind::JumpLand,
                        SoundKind::JumpLand.max_dist(),
                    );
                }
                if was_airborne || f.vertical_speed > 0. {
                    f.lift = (f.lift + f.vertical_speed * dt).max(0.);
                    f.vertical_speed -= bal.gravity * dt;
                }
                if was_airborne && f.lift == 0. {
                    f.vertical_speed = 0.;
                    f.air_velocity = Vec2::ZERO;
                    f.jump_cooldown = 0.25;
                    emit(WeaponCue::Action(SoundCue::Land));
                    push_sound(
                        i,
                        f.pos,
                        SoundKind::JumpLand,
                        SoundKind::JumpLand.max_dist(),
                    );
                }

                let old = f.pos;
                f.previous = old;
                let airborne = !riding && f.lift > 0.;
                if riding {
                    f.air_velocity = Vec2::ZERO;
                    f.ice_velocity = Vec2::ZERO;
                    f.running = false;
                } else {
                    let desired_vel = if airborne {
                        f.air_velocity
                    } else {
                        move_dir * move_speed
                    };
                    let water_vel = if !walking_deck && !airborne && self.board.deep(old) {
                        desired_vel / 3.
                    } else {
                        desired_vel
                    };
                    let on_ice = !airborne && self.board.ice(super::board::cell(old));
                    let step_vel = if on_ice {
                        let ice_k = if water_vel.length_squared() > 1.0 { 3.2 } else { 1.45 };
                        f.ice_velocity +=
                            (water_vel - f.ice_velocity) * (1. - (-dt * ice_k).exp());
                        f.ice_velocity
                    } else {
                        f.ice_velocity = if airborne { Vec2::ZERO } else { water_vel };
                        water_vel
                    };
                    f.pos = self.board.move_body(old, step_vel * dt);
                    if on_ice && dt > 0. {
                        f.ice_velocity = (f.pos - old) / dt;
                    }
                    f.velocity = (f.pos - old) / dt;
                    f.running = running && !airborne;
                }
                let moving = f.pos.distance_squared(old) > 0.0001;
                let facing_x = if f.facing.x < 0.0 { -1.0 } else { 1.0 };
                let backpedaling = moving && f.velocity.x * facing_x < -4.0;
                match f.animation.advance_with_motion(
                    dt,
                    moving,
                    f.running,
                    airborne,
                    backpedaling,
                ) {
                    Some(Footstep::Run) => {
                        push_sound(i, f.pos, SoundKind::RunStep, SoundKind::RunStep.max_dist())
                    }
                    Some(Footstep::Walk) => {
                        push_sound(i, f.pos, SoundKind::WalkStep, SoundKind::WalkStep.max_dist())
                    }
                    None => {}
                }
                // Match human player angular turn physics (BASE_AGILITY=50 -> 540 deg/s hipfire,
                // scaled by ads_turn * Field::AdsTurn when ADS and spear brace turn scale).
                if input.aim.length_squared() > 0.1 {
                    let dir = input.aim.normalize();
                    if f.facing.length_squared() > 0.1 {
                        let base_rate = 540.0_f32.to_radians();
                        let brace_scale = if f.running && braced_now {
                            f.arm
                                .melee_profile()
                                .map_or(1., |p| p.value(MeleeField::Turn) / 100.)
                        } else {
                            1.
                        };
                        let ads_scale = if aiming {
                            f.arm
                                .settings()
                                .map_or(1., |s| bal.ads_turn * s[Field::AdsTurn])
                        } else {
                            1.
                        };
                        f.facing = crate::game::turn_toward(
                            f.facing,
                            dir,
                            base_rate * brace_scale * ads_scale * dt,
                        );
                    } else {
                        f.facing = dir;
                    }
                }
                let saber = (f.slot.weapon == WeaponKind::Saber).then_some(&mut f.dagger);
                // Ordinary arena bots retain virtual reserves. Guards, Survival contestant bots,
                // and scarce Magnum airdrop guns consume real looted inventory ammo.
                let guard = self.rules.battle().guards && i >= guards::FIRST;
                let survival_contestant = self.survival.is_some() && i < guards::FIRST;
                let real_ammo = guard || survival_contestant;
                let caliber = if real_ammo {
                    AmmoCaliber::for_weapon(f.slot.weapon).unwrap_or(AmmoCaliber::Magnum)
                } else {
                    AmmoCaliber::Magnum
                };
                let finite = real_ammo
                    || (AIRDROP_WEAPONS.contains(&f.slot.weapon)
                        && AmmoCaliber::for_weapon(f.slot.weapon) == Some(caliber));
                if real_ammo && let Arm::Shells(g) = &mut f.arm {
                    g.set_reserve(Some(f.inventory.ammo_count(caliber)));
                }
                if finite && let Arm::Magazine(g) = &mut f.arm {
                    g.set_reserve(Some(f.inventory.ammo_count(caliber)));
                }
                let mut bot_input = input;
                if f.burn.is_burning() {
                    bot_input.reload = false;
                    match &mut f.arm {
                        Arm::Magazine(g) => g.cancel_reload(),
                        Arm::Shells(g) => g.cancel_reload(),
                        Arm::Blade { .. } => {}
                    }
                }
                let fired = if survival_contestant && f.loadout.active_weapon().is_none() {
                    None
                } else {
                    f.arm.trigger(bot_input, f.facing, f.lift > 0., dt, saber, emit)
                };
                if finite && let Some(left) = f.reserve_ammo() {
                    let spent = f.inventory.ammo_count(caliber).saturating_sub(left);
                    if spent > 0 {
                        f.inventory.consume_ammo(caliber, spent);
                    }
                }
                fired
            };
            if triggered_reload {
                push_sound(
                    i,
                    f.pos,
                    SoundKind::Reload,
                    self.profiles.reload_sound(f.slot.weapon)
                        * f.loadout.active_attachments().effects().reload_sound,
                );
            }
            if triggered_brace {
                f.invuln_timer = 0.0;
                push_sound(
                    i,
                    f.pos,
                    SoundKind::Melee,
                    self.profiles.attack_sound(f.slot.weapon),
                );
            }
            if let Arm::Blade {
                braced: true,
                profile,
                brace_hit_cooldown,
                ..
            } = &mut f.arm
                && *brace_hit_cooldown <= 0.
                && f.velocity.length() >= profile.value(MeleeField::MinContact)
            {
                let reach = profile.value(MeleeField::BraceReach);
                let width = profile.value(MeleeField::BraceWidth);
                let dmg =
                    profile.value(MeleeField::BraceBase) * profile.value(MeleeField::BraceDamage) / 100.;
                brace_attacks[brace_count] = (i, reach, width, dmg);
                brace_count += 1;
            }

            let Some(fired) = shot else {
                continue;
            };
            // Firing or attacking immediately removes spawn invulnerability!
            f.invuln_timer = 0.0;
            f.last_attack = self.time;

            let shot_height = GRIP_HEIGHT + f.lift;
            let cadence = if is_server_human {
                0.0
            } else {
                ai::skill_profile(level).cadence
            };
            match fired {
                FiredShot::Gun(base) => {
                    let recovery = match &f.arm {
                        Arm::Magazine(g) => g
                            .fire_control
                            .mode()
                            .map_or(0., |m| g.settings[m.interval_field()]),
                        Arm::Shells(g) => g
                            .fire_control
                            .mode()
                            .map_or(0., |m| g.settings[m.interval_field()]),
                        Arm::Blade { .. } => 0.,
                    };
                    f.next_trigger = recovery * (1. + cadence) + cadence;
                    f.gun_trigger.get_or_insert_default().start(f.next_trigger);
                    let kit = f.loadout.active_attachments();
                    let suppressed = kit.is_suppressed();
                    let cue = if f.slot.weapon == WeaponKind::Shotgun {
                        WeaponCue::Action(if suppressed {
                            SoundCue::SuppressedShotgunBlast
                        } else {
                            SoundCue::ShotgunBlast
                        })
                    } else if f.slot.weapon == WeaponKind::Crossbow {
                        WeaponCue::Action(SoundCue::CrossbowFire)
                    } else {
                        WeaponCue::Gun(if suppressed {
                            CarbineSound::SuppressedShot
                        } else {
                            CarbineSound::Shot
                        })
                    };
                    self.cues.push((i, cue));
                    push_sound(
                        i,
                        f.pos,
                        SoundKind::from_weapon(f.slot.weapon),
                        self.profiles.attack_sound(f.slot.weapon) * kit.effects().attack_sound,
                    );
                    let s = f.arm.settings().unwrap();
                    // The bot convergence heuristic must never steer a human shot.
                    if let Some(seat) = &mut self.seats[i] {
                        if let Some(tile) = seat.blocked.take()
                            && (self.board.obstacle_accepts_damage(tile, ObstacleDamageKind::Gun)
                                || self.board.material_is(tile, b'G'))
                            && barrel_wood_count < barrel_wood_hits.len()
                        {
                            let max_hp = self.board.obstacle_max_hp(tile);
                            let units = f.slot.weapon.obstacle_hit_units(max_hp, 1.0);
                            barrel_wood_hits[barrel_wood_count] = (tile, units);
                            barrel_wood_count += 1;
                        }
                        self.launches[i] += 1;
                        for (lane, pellet) in seat.rounds.drain(..).enumerate() {
                            let pos = pellet.origin;
                            let dir = pellet.direction;
                            let visible_after = pellet.visible_after;
                            let s = pellet.settings;
                            self.bullets.push(Projectile {
                                human_launch: Some((pos, pellet.gun, self.launches[i], lane as u16, f.slot.weapon)),
                                release_distance: 0.,
                                special: (f.slot.weapon == WeaponKind::Crossbow)
                                    .then_some(f.slot.weapon),
                                owner: i,
                                pos,
                                dir,
                                traveled: 0.,
                                visible_after,
                                owner_is_human: true,
                                range: s[Field::Range],
                                speed: s[Field::Speed],
                                damage: s[Field::Damage],
                                width: 0.,
                                height: shot_height,
                                settings: Some(s),
                                source: DamageSource::projectile(f.slot.weapon),
                            });
                        }
                        continue;
                    }
                    let grip = crate::carbine::aligned_grip(
                        (f.pos - Vec2::Y * shot_height).round(),
                        snaps[i].unwrap().skin,
                        f.facing.x < 0.,
                        f.slot.weapon,
                        f.loadout.active_attachments(),
                        f.pose(),
                    );
                    let shot = ShotOrigin::fitted(
                        f.slot.weapon,
                        grip,
                        f.pose(),
                        f.facing.x < 0.,
                        shot_height,
                        f.loadout.active_attachments(),
                    );
                    let muzzle_on_floor = shot.muzzle + Vec2::Y * shot_height;
                    let muzzle_base = base;
                    let is_human = f.slot.role == Role::Human;
                    let pellets = s[Field::Pellets] as usize;
                    if pellets > 1 {
                        let barrel = muzzle_on_floor - f.pos;
                        let barrel_len = barrel.length();
                        let mut barrel_blocked = false;
                        if barrel_len > 0.01 {
                            let (open, wall_tile) = self.board.clearance_with_hit(
                                f.pos,
                                barrel / barrel_len,
                                barrel_len,
                                shot_height,
                            );
                            if open < barrel_len {
                                barrel_blocked = true;
                                if let Some(tile) = wall_tile
                                    && (self.board.obstacle_accepts_damage(tile, ObstacleDamageKind::Gun)
                                        || self.board.material_is(tile, b'G'))
                                    && barrel_wood_count < barrel_wood_hits.len()
                                {
                                    let max_hp = self.board.obstacle_max_hp(tile);
                                    let units = f.slot.weapon.obstacle_hit_units(max_hp, 1.0);
                                    barrel_wood_hits[barrel_wood_count] = (tile, units);
                                    barrel_wood_count += 1;
                                }
                            }
                        }
                        if !barrel_blocked {
                            let point_blank = snaps.iter().enumerate().any(|(oi, of)| {
                                of.is_some_and(|other| {
                                    oi != i
                                        && contact_fraction(
                                            f.pos - other.pos,
                                            muzzle_on_floor - other.pos,
                                            RADIUS,
                                        )
                                        .is_some()
                                })
                            });
                            for _ in 0..pellets {
                                let dir = s.muzzle_direction_scaled(muzzle_base, 1.0);
                                if point_blank {
                                    let barrel_distance =
                                        (muzzle_on_floor - f.pos).dot(dir).max(0.0);
                                    let cand_pos = muzzle_on_floor - dir * barrel_distance;
                                    let spawn_pos = if barrel_distance > 0.01
                                        && self
                                            .board
                                            .clearance_with_hit(
                                                cand_pos,
                                                dir,
                                                barrel_distance,
                                                shot_height,
                                            )
                                            .0
                                            < barrel_distance - 0.25
                                    {
                                        f.pos
                                    } else {
                                        cand_pos
                                    };
                                    self.bullets.push(Projectile {
                                        human_launch: None,
                                        release_distance: 0.,
                                        special: (f.slot.weapon == WeaponKind::Crossbow)
                                            .then_some(WeaponKind::Crossbow),
                                        owner: i,
                                        pos: spawn_pos,
                                        dir,
                                        traveled: 0.,
                                        visible_after: barrel_distance,
                                        owner_is_human: is_human,
                                        range: f.arm.range(),
                                        speed: s[Field::Speed],
                                        damage: s[Field::Damage],
                                        width: 0.,
                                        height: shot_height,
                                        settings: Some(s),
                                        source: DamageSource::projectile(f.slot.weapon),
                                    });
                                } else {
                                    self.bullets.push(Projectile {
                                        human_launch: None,
                                        release_distance: 0.,
                                        special: (f.slot.weapon == WeaponKind::Crossbow)
                                            .then_some(WeaponKind::Crossbow),
                                        owner: i,
                                        pos: muzzle_on_floor,
                                        dir,
                                        traveled: 0.,
                                        visible_after: 0.,
                                        owner_is_human: is_human,
                                        range: f.arm.range(),
                                        speed: s[Field::Speed],
                                        damage: s[Field::Damage],
                                        width: 0.,
                                        height: shot_height,
                                        settings: Some(s),
                                        source: DamageSource::projectile(f.slot.weapon),
                                    });
                                }
                            }
                        }
                    } else {
                        for _ in 0..pellets {
                            let dir = s.muzzle_direction_scaled(muzzle_base, 1.0);
                            let visible_after = (muzzle_on_floor - f.pos).dot(dir).max(0.);
                            let spawn_pos = muzzle_on_floor - dir * visible_after;
                            self.bullets.push(Projectile {
                                human_launch: None,
                                release_distance: 0.,
                                special: (f.slot.weapon == WeaponKind::Crossbow)
                                    .then_some(WeaponKind::Crossbow),
                                owner: i,
                                pos: spawn_pos,
                                dir,
                                traveled: 0.,
                                visible_after,
                                owner_is_human: is_human,
                                range: f.arm.range(),
                                speed: s[Field::Speed],
                                damage: s[Field::Damage],
                                width: 0.,
                                height: shot_height,
                                settings: Some(s),
                                source: DamageSource::projectile(f.slot.weapon),
                            });
                        }
                    }
                }
                FiredShot::BladeThrust(base) => {
                    if f.slot.weapon == WeaponKind::Saber
                        && let Arm::Blade { profile, .. } = &f.arm
                    {
                        slashes.push((i, f.pos, base, shot_height, profile.thrust()));
                        self.cues
                            .push((i, WeaponCue::Action(SoundCue::DaggerSwing)));
                        push_sound(i, f.pos, SoundKind::Melee, SoundKind::Melee.max_dist());
                        continue;
                    }
                    if let Arm::Blade {
                        interval,
                        damage,
                        width,
                        reach,
                        ..
                    } = &f.arm
                    {
                        f.gun_trigger = None;
                        f.next_trigger = *interval * (1. + cadence) + cadence;
                        let cue = WeaponCue::Action(if f.slot.weapon == WeaponKind::Dagger {
                            SoundCue::DaggerSwing
                        } else {
                            SoundCue::SpearThrust
                        });
                        self.cues.push((i, cue));
                        push_sound(i, f.pos, SoundKind::Melee, SoundKind::Melee.max_dist());
                        self.bullets.push(Projectile {
                            human_launch: None,
                            release_distance: 0.,
                            special: None,
                            owner: i,
                            pos: f.pos,
                            dir: base,
                            traveled: 0.,
                            visible_after: 0.,
                            owner_is_human: f.slot.role == Role::Human,
                            range: *reach,
                            speed: 2000.,
                            damage: *damage,
                            width: *width,
                            height: shot_height,
                            settings: None,
                            source: DamageSource::Melee,
                        });
                    }
                }
                FiredShot::BladeThrow {
                    tip,
                    release_distance,
                    dir,
                    speed,
                    range,
                    damage,
                } => {
                    f.gun_trigger = None;
                    f.next_trigger = 0.22;
                    push_sound(i, f.pos, SoundKind::Melee, SoundKind::Melee.max_dist());
                    self.bullets.push(Projectile {
                        human_launch: None,
                        release_distance,
                        special: Some(f.slot.weapon),
                        owner: i,
                        pos: tip.unwrap_or(f.pos),
                        dir,
                        traveled: 0.,
                        visible_after: 0.,
                        owner_is_human: f.slot.role == Role::Human,
                        range,
                        speed,
                        damage,
                        width: if is_server_human && f.slot.weapon == WeaponKind::Dagger {
                            1.5
                        } else { crate::spear::TIP_RADIUS },
                        height: shot_height,
                        settings: None,
                        source: DamageSource::Melee,
                    });
                    if is_server_human {
                        f.loadout.thrown = true;
                        f.reset_special();
                    }
                }
            }
        }

        for (owner, pos, aim, height, hit) in slashes {
            self.slash(owner, pos, aim, height, hit);
        }
        for (slot, kind, pos) in hand_detonations {
            let det = self
                .grenades
                .detonate_immediate(kind, pos, Some(slot), self.map_view());
            self.resolve_detonation(&det);
        }
        // Process barrel contacts once the fighter borrows are released.
        for &(tile, units) in &barrel_wood_hits[..barrel_wood_count] {
            self.shatter(tile, self.time);
            self.projectile_damage(tile, units);
        }

        // Process bot supply crate / ground drop pickups.
        for &entry in &bot_interactions[..interact_count] {
            if let Some((slot, replace_slot)) = entry {
                let _ = self.interact_fighter_with_replace(slot, replace_slot);
            }
        }
        // Process bot item drops/sharing onto the floor.
        for &entry in &drop_actions[..drop_action_count] {
            if let Some((slot, action)) = entry {
                self.execute_bot_drop(slot, action);
            }
        }

        // Resolve Spear braced sprint charge collisions.
        let mut impact_dirs = [Vec2::ZERO; 64];
        let mut pushes = [Vec2::ZERO; 64];
        let mut hit_records: [(usize, usize, u32, DamageSource); 64] =
            [(0, 0, 0, DamageSource::Bullet); 64];
        let mut hit_count = 0usize;

        for &(owner, reach, width, damage) in &brace_attacks[..brace_count] {
            let Some(att) = self.fighters[owner].as_ref() else {
                continue;
            };
            let tip = att.pos + att.facing * reach;
            let hit_target = self
                .fighters
                .iter()
                .enumerate()
                .find_map(|(target, f)| {
                    let f = f.as_ref()?;
                    if target == owner
                        || self.same_team(owner, target)
                        || f.hp <= 0.
                        || (f.lift > 9. && att.lift <= 1.)
                    {
                        return None;
                    }
                    (f.pos.distance(tip) <= RADIUS + width
                        && fog::has_line_of_sight(&self.board, att.pos, f.pos, att.lift > 0.))
                    .then_some((target, (att.pos - f.pos).normalize_or_zero()))
                });
            if let Some((target, from_dir)) = hit_target
                && hit_count < hit_records.len()
            {
                let units = (damage * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32;
                impact_dirs[hit_count] = from_dir;
                hit_records[hit_count] = (owner, target, units, DamageSource::Melee);
                hit_count += 1;
                if let Some(att) = self.fighters[owner].as_mut()
                    && let Arm::Blade {
                        brace_hit_cooldown, ..
                    } = &mut att.arm
                {
                    *brace_hit_cooldown = 0.45;
                }
                self.cues
                    .push((owner, WeaponCue::Action(SoundCue::SpearThrust)));
            }
        }

        // Deliver sound-prints to other live bots and to the HUD event queue.
        for ev in sound_buf[..sound_count].iter().flatten().copied() {
            self.notify_sound_event(ev);
        }
        // Enqueue same-team radio broadcasts emitted this tick for delivery next tick.
        for (sender, pkt) in radio_buf[..radio_count].iter().flatten().copied() {
            let _ = self.send_team_message(sender, pkt);
        }

        let same_team_lut: [[bool; MAX_SLOTS]; MAX_SLOTS] =
            std::array::from_fn(|a| std::array::from_fn(|b| self.same_team(a, b)));
        let mut wood_hits = Vec::new();
        let mut pane_hits = Vec::new();
        self.bullets.retain_mut(|b| {
            if b.human_launch.is_some() || b.is_human_throw() {
                // Human rounds run after world effects, as in Game::update_step.
                return true;
            }
            let step = (b.range - b.traveled).min(b.speed * dt + std::mem::take(&mut b.release_distance));
            let (open, wall_tile) = self.board.clearance_with_hit(b.pos, b.dir, step, b.height);
            let end = b.pos + b.dir * open;
            let tick_fraction = (open / (b.speed * dt)).clamp(0., 1.);
            let elevated = b.height > LOW_OBSTACLE_HEIGHT;
            let hit = self
                .fighters
                .iter()
                .enumerate()
                .filter_map(|(i, f)| {
                    let f = f.as_ref()?;
                    let friendly = same_team_lut
                        .get(b.owner)
                        .and_then(|row| row.get(i))
                        .copied()
                        .unwrap_or(false);
                    let allow_friendly_block =
                        matches!(b.source, DamageSource::Bullet | DamageSource::Bolt);
                    if i == b.owner
                        || (!allow_friendly_block
                            && friendly
                            && crate::balance::combat_balance().friendly_melee == 0.)
                        || f.hp <= 0.
                    {
                        return None;
                    }
                    let target_end = f.previous.lerp(f.pos, tick_fraction);
                    if b.width > 0. {
                        if (!elevated && f.lift > 9.)
                            || !fog::has_line_of_sight(&self.board, b.pos, f.pos, elevated)
                        {
                            return None;
                        }
                        contact_fraction(b.pos - f.previous, end - target_end, RADIUS + b.width)
                            .map(|fraction| (i, fraction))
                    } else {
                        let skin = if f.slot.role == Role::Human {
                            if self.server_authoritative {
                                self.slot_skins[i]
                            } else {
                                self.human_skin
                            }
                        } else {
                            HeroSkin::for_role(f.slot.role)
                        };
                        crate::game::round_contact(
                            b.pos,
                            end,
                            b.height,
                            f.previous,
                            target_end,
                            RADIUS,
                            Some((f.animation.frame(), skin, f.facing.x < 0., f.lift)),
                        )
                        .map(|fraction| (i, fraction))
                    }
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let distance = open * hit.map_or(1., |(_, t)| t);
            let prev_traveled = b.traveled;
            let from = b.pos;
            b.pos += b.dir * distance;
            if matches!(b.source, DamageSource::Bullet) {
                let wall = if hit.is_none() { wall_tile } else { None };
                self.board
                    .round_panes(from, b.pos, b.height, wall, &mut pane_hits);
            }
            b.traveled += distance;
            let vis_from = b.visible_after.max(prev_traveled);
            if b.traveled > vis_from && !(self.server_authoritative && b.owner_is_human && b.special.is_some()) {
                let trail_from = from + b.dir * (vis_from - prev_traveled);
                self.trails.push(Trail {
                    from: trail_from,
                    to: b.pos,
                    age: 0.,
                    height: b.height,
                    is_player: b.owner_is_human,
                });
            }
            if let Some((i, _)) = hit {
                let friendly = same_team_lut
                    .get(b.owner)
                    .and_then(|row| row.get(i))
                    .copied()
                    .unwrap_or(false);
                if !friendly
                    || crate::balance::combat_balance().friendly_bullet > 0.
                    || crate::balance::combat_balance().friendly_melee > 0.
                {
                    let amount = b.damage
                        * b.settings
                            .map_or(1., |s| s.curve.sample(b.traveled / b.range));
                    let units = (amount * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32;
                    let push = b
                        .settings
                        .map_or(Vec2::ZERO, |s| b.dir * (s[Field::Push] / s[Field::Pellets]));
                    if let Some(idx) =
                        hit_records[..hit_count].iter().position(|&(o, t, _, src)| {
                            o == b.owner
                                && t == i
                                && src == b.source
                                && matches!(b.source, DamageSource::Bullet | DamageSource::Bolt)
                        })
                    {
                        pushes[idx] += push;
                        hit_records[idx].2 = hit_records[idx].2.saturating_add(units);
                    } else if hit_count < hit_records.len() {
                        pushes[hit_count] = push;
                        impact_dirs[hit_count] = -b.dir;
                        hit_records[hit_count] = (b.owner, i, units, b.source);
                        hit_count += 1;
                    }
                }
            } else if open < step
                && let Some(tile) = wall_tile
                && self.board.obstacle_accepts_damage(tile, ObstacleDamageKind::Gun)
            {
                let units = if let Some(s) = b.settings {
                    let max_hp = self.board.obstacle_max_hp(tile);
                    let w = b
                        .special
                        .or_else(|| {
                            self.fighters
                                .get(b.owner)
                                .and_then(|slot| slot.as_ref())
                                .map(|f| f.slot.weapon)
                        })
                        .unwrap_or(WeaponKind::Carbine);
                    w.obstacle_hit_units(max_hp, s[Field::Pellets])
                } else {
                    (b.damage * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32
                };
                wood_hits.push((tile, units));
            }
            hit.is_none() && open >= step && b.traveled + 0.001 < b.range
        });
        for t in pane_hits {
            self.shatter(t, self.time);
        }
        for (tile, units) in wood_hits {
            self.projectile_damage(tile, units);
        }
        for (idx, (&(owner, target, units, source), &from_dir)) in hit_records[..hit_count]
            .iter()
            .zip(&impact_dirs[..hit_count])
            .enumerate()
        {
            let amount = self.score_hit(owner, target, units, from_dir, source);
            if amount > 0 && matches!(source, DamageSource::Bullet | DamageSource::Bolt) {
                self.projectile_impact(target, pushes[idx]);
            }
            self.impacts.push((owner, target, amount));
            if amount > 0 {
                self.last_damage = self.time;
            }
        }

        // Step active thrown grenades, smoke clouds, and terrain-conforming incendiary fire.
        let map = self.map_view();
        let grenade_events = self.grenades.step(map, dt);
        for (pos, _) in grenade_events.bounces {
            self.world_cues.push(SoundCue::GrenadeBounce { pos });
            self.notify_sound_event(SoundEvent::new(None, pos, SoundKind::GrenadeBounce));
        }
        for det in grenade_events.detonations {
            self.resolve_detonation(&det);
        }

        // Apply active floor fire and lingering burn on a discrete pulse interval.
        for target in 0..MAX_SLOTS {
            let Some(f_pos) = self.fighters[target]
                .as_ref()
                .filter(|f| f.hp > 0.)
                .map(|f| f.pos)
            else {
                continue;
            };
            let now_in_smoke = self.grenades.point_in_smoke(f_pos);
            let smoke_blind_dur = crate::balance::combat_balance().smoke_blind_duration;
            if let Some(f) = self.fighters[target].as_mut().filter(|f| f.hp > 0.) {
                f.in_smoke = now_in_smoke;
                if now_in_smoke {
                    f.smoke_blind = smoke_blind_dur;
                } else if f.smoke_blind > 0.0 {
                    f.smoke_blind = (f.smoke_blind - dt).max(0.0);
                }
            }
            let fire_owner = self.grenades.point_in_fire(f_pos, RADIUS);
            let in_fire = fire_owner.is_some();
            let owner = fire_owner.flatten();
            let burn_tick = self.fighters[target]
                .as_mut()
                .filter(|f| f.hp > 0.)
                .map(|f| f.burn.step_fire_damage(dt, in_fire, owner));
            if let Some((units, owner)) = burn_tick
                && units > 0
            {
                let credited = owner.unwrap_or(target);
                let dealt = self.score_hit_with_cause(
                    credited,
                    target,
                    units,
                    Vec2::ZERO,
                    DamageSource::Throwable,
                    Some(KillCause::Incendiary),
                    false,
                );
                if dealt > 0 {
                    self.impacts.push((credited, target, dealt));
                    self.fire_hurt_slots[target] = true;
                    if let Some(f) = self.fighters[target].as_mut() {
                        f.interrupt_ads();
                    }
                    if let Some(seat) = self.seats[target].as_mut() {
                        seat.interrupt_ads();
                    }
                    self.last_damage = self.time;
                }
            }
        }
        self.step_fire_environment(dt);
        if self.server_authoritative {
            self.advance_human_rounds(dt);
            self.advance_human_throws(dt);
        }
    }

    #[cfg(test)]
    fn burn_terrain(&mut self, dt: f32) {
        self.step_fire_environment(dt);
    }

    fn step_fire_environment(&mut self, dt: f32) {
        if self.grenades.fires.is_empty() {
            self.fire_env_accum = 0.0;
            return;
        }
        const FIRE_ENV_TICK: f32 = 0.25;
        self.fire_env_accum += dt;
        if self.fire_env_accum < FIRE_ENV_TICK {
            return;
        }
        let ticks = (self.fire_env_accum / FIRE_ENV_TICK).floor() as u32;
        self.fire_env_accum -= ticks as f32 * FIRE_ENV_TICK;

        let active_positions: Vec<Vec2> = self
            .grenades
            .fires
            .iter()
            .flat_map(|f| f.active_patch_positions())
            .collect();
        if active_positions.is_empty() {
            return;
        }
        let mut burned_obstacles = std::collections::HashSet::new();
        for p in active_positions {
            let ct = crate::editor::board::cell(p);
            self.scorch_tile(ct);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let tile = ct + ivec2(dx, dy);
                    if !self.board.in_bounds(tile)
                        || !self.board.is_burnable_obstacle(tile)
                        || burned_obstacles.contains(&tile)
                    {
                        continue;
                    }
                    let near = if self.board.is_tree(tile) {
                        Board::circle_hits_rect(p, TILE * 0.78, Board::tree_root_rect(tile))
                    } else {
                        center(tile).distance(p) <= TILE * 0.92
                    };
                    if near {
                        burned_obstacles.insert(tile);
                    }
                }
            }
        }
        for tile in burned_obstacles {
            let per_tick = if self.board.is_tree(tile) {
                let tree_size = (tile.x * 13 + tile.y * 17 + tile.x * tile.y).rem_euclid(3);
                let in_snow = self.board.snow(tile);
                // Saplings and medium dry trees burn down in ~2s; massive/snow-covered trees resist fire.
                if tree_size <= 1 && !in_snow { 60 } else { 14 }
            } else {
                // Wooden obstacles (crates, logs, furniture, doors) burn down quickly in fire.
                110
            };
            self.damage_obstacle_with_kind(tile, per_tick * ticks, ObstacleDamageKind::Fire);
        }
    }

    fn resolve_detonation(&mut self, det: &grenade::GrenadeDetonation) {
        let pos = det.pos;
        let owner = det.owner;
        match det.kind {
            GrenadeKind::Frag => {
                self.world_cues.push(SoundCue::FragExplode { pos });
                self.notify_sound_event(SoundEvent::new(owner, pos, SoundKind::Explosion));
                let radius = crate::balance::combat_balance().frag_wood_radius;
                let base_dmg = crate::balance::combat_balance().frag_wood_damage as u32;
                let min_t = crate::editor::board::cell(pos - Vec2::splat(radius)).max(IVec2::ZERO);
                let max_t = crate::editor::board::cell(pos + Vec2::splat(radius))
                    .min(IVec2::splat(self.board.side() as i32 - 1));
                for ty in min_t.y..=max_t.y {
                    for tx in min_t.x..=max_t.x {
                        let tile = ivec2(tx, ty);
                        let dist = if self.board.is_tree(tile) {
                            let r = Board::tree_root_rect(tile);
                            pos.distance(vec2(r.x + r.w * 0.5, r.y + r.h * 0.5))
                        } else {
                            center(tile).distance(pos)
                        };
                        if dist <= radius {
                            if self.board.material_is(tile, b'G') {
                                self.shatter(tile, self.time);
                            }
                            if self.board.obstacle_accepts_damage(tile, ObstacleDamageKind::Frag) {
                                self.damage_obstacle_with_kind(
                                    tile,
                                    base_dmg,
                                    ObstacleDamageKind::Frag,
                                );
                            }
                        }
                    }
                }
                if let Some(d) = &mut self.facility {
                    let bal = crate::balance::combat_balance();
                    for plate in &mut d.plates {
                        let delta = plate.pos - pos;
                        let dist = delta.length();
                        if dist <= bal.frag_radius + crate::training::TARGET_RADIUS
                            && fog::has_line_of_sight(&self.board, pos, plate.pos, true)
                        {
                            let frac = (1. - dist / bal.frag_radius).clamp(0., 1.);
                            let damage = bal.frag_min_damage
                                + (bal.frag_max_damage - bal.frag_min_damage) * frac;
                            let dealt = plate.hit(
                                self.time,
                                (damage * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32,
                                delta,
                                DamageSource::Throwable,
                            );
                            if dealt > 0 {
                                d.meter.recent.push_back((self.time, dealt));
                            }
                        }
                    }
                }
                for target in 0..MAX_SLOTS {
                    let Some(f) = self.fighters[target].as_ref() else {
                        continue;
                    };
                    if f.hp <= 0. {
                        continue;
                    }
                    let bal = crate::balance::combat_balance();
                    let dist = f.pos.distance(pos);
                    if dist > bal.frag_radius + RADIUS {
                        continue;
                    }
                    if !fog::has_line_of_sight(&self.board, pos, f.pos, true) {
                        continue;
                    }
                    let cover_mult = if fog::has_line_of_sight(&self.board, pos, f.pos, false) {
                        1.0
                    } else {
                        0.65
                    };
                    let frac = (1.0 - dist / bal.frag_radius).clamp(0.0, 1.0);
                    let mut dmg = bal.frag_min_damage
                        + (bal.frag_max_damage - bal.frag_min_damage) * frac;
                    dmg *= cover_mult;
                    if owner == Some(target) {
                        dmg *= 0.75;
                    }
                    let units = (dmg * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32;
                    let from_dir = (pos - f.pos).normalize_or_zero();
                    let credited = owner.unwrap_or(target);
                    let dealt = self.score_hit_with_cause(
                        credited,
                        target,
                        units,
                        from_dir,
                        DamageSource::Throwable,
                        Some(KillCause::Frag),
                        true,
                    );
                    if dealt > 0 {
                        self.impacts.push((credited, target, dealt));
                        self.last_damage = self.time;
                    }
                }
            }
            GrenadeKind::Smoke => {
                self.world_cues.push(SoundCue::SmokeDeploy { pos });
                self.notify_sound_event(SoundEvent::new(owner, pos, SoundKind::Grenade));
            }
            GrenadeKind::Incendiary => {
                self.world_cues.push(SoundCue::FireIgnite { pos });
                self.notify_sound_event(SoundEvent::new(owner, pos, SoundKind::Grenade));
            }
        }
    }
}

pub fn tactical_spawn_count(player_count: usize) -> usize {
    player_count.clamp(2, MAX_SLOTS)
}

pub fn preview_random_spawn_points(board: &Board, player_count: usize, seed: u64) -> Vec<IVec2> {
    if let Some(r) = super::ruins::Ruin::identify(board) { return r.points(player_count); }
    let mut rng = seed ^ 0x517c_c1b7_2722_0a95;
    if rng == 0 {
        rng = 1;
    }
    generate_random_spawn_points(board, tactical_spawn_count(player_count), &mut rng)
}

fn generate_random_spawn_points(board: &Board, count: usize, rng: &mut u64) -> Vec<IVec2> {
    let side = board.side() as i32;
    let mut floors = Vec::new();
    for y in 1..(side - 1) {
        for x in 1..(side - 1) {
            let t = ivec2(x, y);
            if board.cell_kind(t) == CellKind::Floor {
                floors.push(t);
            }
        }
    }
    if floors.is_empty() {
        return vec![ivec2(side / 2, side / 2)];
    }
    let target = count.clamp(1, floors.len());
    let mut next_rand = || {
        *rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *rng
    };
    let mut chosen = Vec::with_capacity(target);
    let first_idx = (next_rand() as usize) % floors.len();
    chosen.push(floors[first_idx]);
    while chosen.len() < target {
        let mut best_tile = floors[0];
        let mut best_score = -1i64;
        for &cand in &floors {
            if chosen.contains(&cand) {
                continue;
            }
            let min_d2 = chosen
                .iter()
                .map(|&p| {
                    let d = p - cand;
                    i64::from(d.x * d.x + d.y * d.y)
                })
                .min()
                .unwrap_or(0);
            let jitter = (next_rand() % 5) as i64;
            let score = min_d2 * 4 + jitter;
            if score > best_score {
                best_score = score;
                best_tile = cand;
            }
        }
        chosen.push(best_tile);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::super::board::corner;
    use super::*;

    fn test_slots() -> [Slot; MAX_SLOTS] {
        std::array::from_fn(|i| Slot::empty(super::super::board::cell(corner(i % 4))))
    }

    #[test]
    fn rival_projectile_meets_a_moving_player_at_the_same_instant() {
        let board = Board::generate(0);
        let mut slots = test_slots();
        slots[0].role = Role::Human;
        slots[3].role = Role::Bot(Level::Easy);
        let crosses = |range| {
            let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
            let start = corner(0);
            battle.bullets.push(Projectile {
                human_launch: None,
                release_distance: 0.,
                special: None,
                owner: 3,
                pos: start + vec2(-28., 8.),
                dir: Vec2::X,
                traveled: 0.,
                visible_after: 0.,
                owner_is_human: false,
                range,
                speed: 1440.,
                damage: 1.,
                width: 0.,
                height: GRIP_HEIGHT,
                settings: None,
                source: DamageSource::Bullet,
            });
            battle.update(Some((start + vec2(0., 16.), 0., Vec2::X)), 1. / 30.);
            battle.fighters[0].as_ref().unwrap().hp
        };
        assert_eq!(crosses(56.), HP - 1.);
        assert_eq!(crosses(6.), HP);
    }

    #[test]
    fn wood_obstacles_break_from_bullets_while_stone_stays_intact() {
        let mut board = Board::blank();
        let wood_tile = ivec2(5, 5);
        let stone_tile = ivec2(5, 7);
        board.set_cell(wood_tile, CellKind::WoodLow);
        board.set_cell(stone_tile, CellKind::StoneLow);
        let mut slots = test_slots();
        slots[0].role = Role::Human;
        slots[1].role = Role::Bot(Level::Hard);
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        battle.bullets.push(Projectile {
            human_launch: None,
            release_distance: 0.,
            special: None,
            owner: 1,
            pos: center(ivec2(3, 5)),
            dir: Vec2::X,
            traveled: 0.,
            visible_after: 0.,
            owner_is_human: false,
            range: 400.,
            speed: 4000.,
            damage: 6.,
            width: 0.,
            height: GRIP_HEIGHT,
            settings: None,
            source: DamageSource::Bullet,
        });
        battle.bullets.push(Projectile {
            human_launch: None,
            release_distance: 0.,
            special: None,
            owner: 1,
            pos: center(ivec2(3, 7)),
            dir: Vec2::X,
            traveled: 0.,
            visible_after: 0.,
            owner_is_human: false,
            range: 400.,
            speed: 4000.,
            damage: 6.,
            width: 0.,
            height: GRIP_HEIGHT,
            settings: None,
            source: DamageSource::Bullet,
        });
        battle.update(None, 1. / 30.);
        assert_eq!(battle.board.cell_kind(wood_tile), CellKind::Floor);
        assert_eq!(battle.obstacle_hp(wood_tile), 0);
        assert_eq!(battle.board.cell_kind(stone_tile), CellKind::StoneLow);
    }

    #[test]
    fn out_of_combat_regen_waits_five_seconds_then_heals_slowly() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0].role = Role::Human;
        slots[1].role = Role::Bot(Level::Easy);
        // Separate behind a high wall so no shots happen during regen test.
        let mut walled = board;
        for y in 0..SIDE as i32 {
            walled.set_cell(ivec2(10, y), CellKind::StoneHigh);
        }
        let mut battle = Battle::new(walled, slots, &Tuning::default(), &WeaponProfiles::default());
        battle.player_hit(1, 400, DamageSource::Bullet); // 100 -> 96 HP
        let damaged_hp = battle.fighters[1].as_ref().unwrap().hp;
        assert!((damaged_hp - (HP - 4.)).abs() < 0.01);

        // Before 5 seconds elapse, no regeneration occurs.
        for _ in 0..4 * 60 + 50 {
            battle.update(None, 1. / 60.);
        }
        assert!(
            (battle.fighters[1].as_ref().unwrap().hp - damaged_hp).abs() < 0.01,
            "regen must wait 5 seconds before starting"
        );

        // After 5 seconds total + 2.5s more out of combat, HP recovers slowly.
        for _ in 0..160 {
            battle.update(None, 1. / 60.);
        }
        let after_regen = battle.fighters[1].as_ref().unwrap().hp;
        assert!(
            after_regen > damaged_hp + 1.0 && after_regen < HP,
            "expected slow partial regen, got {after_regen}"
        );

        // Taking new damage resets the 5-second timer.
        battle.player_hit(1, 100, DamageSource::Bullet);
        let reset_hp = battle.fighters[1].as_ref().unwrap().hp;
        for _ in 0..4 * 60 + 40 {
            battle.update(None, 1. / 60.);
        }
        assert!((battle.fighters[1].as_ref().unwrap().hp - reset_hp).abs() < 0.01);
    }

    #[test]
    fn bots_obey_120_degree_vision_and_do_not_track_unseen_enemies_behind_them() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(14, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(10, 10),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        // Force bot 1 to face -X (away from player at x=14) with 120° FOV.
        battle.fighters[1].as_mut().unwrap().facing = Vec2::NEG_X;
        let player_pos = center(ivec2(14, 10));
        battle.update(Some((player_pos, 0., Vec2::NEG_X)), 1. / 60.);
        let bot = battle.fighters[1].as_ref().unwrap();
        assert!(
            bot.navigation().0.is_none() && bot.known_enemy_position().is_none(),
            "bot must not detect a silent enemy strictly behind its 120° cone"
        );
        assert!(battle.impacts.is_empty());
    }

    #[test]
    fn bots_jump_over_low_cover_sprint_and_use_special_weapons() {
        let mut board = Board::blank();
        for y in 0..SIDE as i32 {
            board.set_cell(ivec2(10, y), CellKind::StoneLow);
        }
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(11, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(8, 10),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        let bot = battle.fighters[1].as_mut().unwrap();
        bot.facing = Vec2::X;
        let human_pos = center(ivec2(11, 10));
        // Bot peeks over low cover, spots human, and jumps to fire over StoneLow.
        let mut jumped = false;
        let mut dealt = false;
        for _ in 0..180 {
            battle.update(Some((human_pos, 0., Vec2::NEG_X)), 1. / 60.);
            if battle.fighters[1].as_ref().unwrap().jumping() {
                jumped = true;
            }
            if battle.fighters[0].as_ref().unwrap().hp < HP {
                dealt = true;
                break;
            }
        }
        assert!(jumped, "Hard bot should jump to clear low StoneLow cover");
        assert!(dealt, "Jumping bot should hit rival over StoneLow");

        // Verify Hard Spear bot uses Spear Throw at mid range.
        let mut spear_slots = test_slots();
        spear_slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Pistol,
            tile: ivec2(14, 10),
            armor: ArmorLevel::None,
        };
        spear_slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Spear,
            tile: ivec2(8, 10),
            armor: ArmorLevel::None,
        };
        let mut spear_battle = Battle::new(
            Board::blank(),
            spear_slots,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        spear_battle.fighters[1].as_mut().unwrap().facing = Vec2::X;
        let mut threw_spear = false;
        for _ in 0..120 {
            spear_battle.update(Some((center(ivec2(14, 10)), 0., Vec2::NEG_X)), 1. / 60.);
            if spear_battle
                .cues
                .iter()
                .any(|&(id, c)| id == 1 && matches!(c, WeaponCue::Action(SoundCue::SpearThrow { .. })))
            {
                threw_spear = true;
                break;
            }
        }
        assert!(threw_spear, "Hard Spear bot should charge and throw Spear at mid range");
    }

    #[test]
    fn medium_bot_retreats_behind_cover_to_heal_when_low_hp() {
        let mut board = Board::blank();
        for y in 7..=13 {
            board.set_cell(ivec2(9, y), CellKind::StoneHigh);
        }
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(15, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Medium),
            weapon: WeaponKind::Carbine,
            tile: ivec2(11, 10),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        battle.fighters[1].as_mut().unwrap().facing = Vec2::X;
        battle.player_hit(1, 9600, DamageSource::Bullet); // Drop bot to 4.0 HP (< 4.8 retreat threshold)
        let mut retreated = false;
        let human_pos = center(ivec2(15, 10));
        for _ in 0..90 {
            battle.update(Some((human_pos, 0., Vec2::NEG_X)), 1. / 60.);
            if battle.fighters[1].as_ref().unwrap().is_retreating() {
                retreated = true;
                break;
            }
        }
        assert!(retreated, "Low-HP Medium bot should trigger Retreat tactic behind cover");
    }

    #[test]
    fn higher_difficulty_wins_mirrored_stock_weapon_duels() {
        let tuning = Tuning::default();
        let profiles = WeaponProfiles::default();
        let first = std::env::var("LANTERN_QA_DUEL_FIRST")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let trace = std::env::var("LANTERN_QA_DUEL_TRACE").ok();

        let stock_weapons: Vec<WeaponKind> = [
            WeaponKind::Carbine,
            WeaponKind::Shotgun,
            WeaponKind::Rifle,
            WeaponKind::Pistol,
            WeaponKind::Spear,
            WeaponKind::Dagger,
        ]
        .into_iter()
        .chain(
            crate::weapon::FIREARMS
                .iter()
                .find(|a| a.group == "smgs")
                .map(|a| a.kind),
        )
        .collect();

        struct WeaponStats {
            weapon: WeaponKind,
            hve: (usize, usize),
            hvm: (usize, usize),
            mve: (usize, usize),
        }
        let mut hard_vs_easy = (0usize, 0usize);
        let mut hard_vs_med = (0usize, 0usize);
        let mut med_vs_easy = (0usize, 0usize);
        let mut per_weapon: Vec<WeaponStats> = stock_weapons
            .iter()
            .map(|&weapon| WeaponStats {
                weapon,
                hve: (0, 0),
                hvm: (0, 0),
                mve: (0, 0),
            })
            .collect();

        for seed in first..first + 8 {
            let board = Board::generate(seed);
            for (wi, &weapon) in stock_weapons.iter().enumerate() {
                for (lower, higher) in [
                    (Level::Easy, Level::Hard),
                    (Level::Medium, Level::Hard),
                    (Level::Easy, Level::Medium),
                ] {
                    for (strong_slot, weak_slot) in [(0, 3), (3, 0), (1, 0), (0, 1)] {
                        rand::srand(seed.wrapping_mul(37).wrapping_add(strong_slot as u64));
                        let mut slots = test_slots();
                        for slot in &mut slots {
                            slot.weapon = weapon;
                        }
                        slots[strong_slot].role = Role::Bot(higher);
                        slots[weak_slot].role = Role::Bot(lower);
                        let mut battle = Battle::new(board, slots, &tuning, &profiles);
                        let trace = trace.as_ref().is_some_and(|c| {
                            *c == format!("{seed},{weapon:?},{higher:?},{strong_slot},{weak_slot}")
                        });
                        for tick in 0..60 * 180 {
                            battle.update(None, 1. / 60.);
                            if trace && tick % 300 == 0 {
                                let s = battle.fighters[strong_slot].as_ref().unwrap();
                                let w = battle.fighters[weak_slot].as_ref().unwrap();
                                println!(
                                    "t={:.1}s strong {:?} nav={:?} ret={} | weak {:?} nav={:?}",
                                    battle.time,
                                    s.pos,
                                    s.navigation(),
                                    s.is_retreating(),
                                    w.pos,
                                    w.navigation(),
                                );
                            }
                            if trace {
                                for &(owner, target, damage) in &battle.impacts {
                                    println!(
                                        "hit {:.2}s {}->{} {}",
                                        battle.time, owner, target, damage
                                    );
                                }
                            }
                            if battle.survivors() <= 1 {
                                break;
                            }
                        }
                        assert!(
                            battle.survivors() <= 1,
                            "timeout seed={seed} weapon={weapon:?} {higher:?}@{strong_slot}({:?}, hp={:.2}, ret={}) vs {lower:?}@{weak_slot}({:?}, hp={:.2}, ret={}) last_dmg={:.1}",
                            battle.fighters[strong_slot].as_ref().unwrap().pos,
                            battle.fighters[strong_slot].as_ref().unwrap().hp,
                            battle.fighters[strong_slot].as_ref().unwrap().is_retreating(),
                            battle.fighters[weak_slot].as_ref().unwrap().pos,
                            battle.fighters[weak_slot].as_ref().unwrap().hp,
                            battle.fighters[weak_slot].as_ref().unwrap().is_retreating(),
                            battle.last_damage,
                        );
                        let hp = |i: usize| battle.fighters[i].as_ref().unwrap().hp;
                        let strong_won = hp(strong_slot) > 0. && hp(weak_slot) == 0.;
                        let (bucket, wbucket) = match (higher, lower) {
                            (Level::Hard, Level::Easy) => (&mut hard_vs_easy, &mut per_weapon[wi].hve),
                            (Level::Hard, Level::Medium) => (&mut hard_vs_med, &mut per_weapon[wi].hvm),
                            (Level::Medium, Level::Easy) => (&mut med_vs_easy, &mut per_weapon[wi].mve),
                            _ => unreachable!(),
                        };
                        bucket.1 += 1;
                        wbucket.1 += 1;
                        if strong_won {
                            bucket.0 += 1;
                            wbucket.0 += 1;
                        }
                    }
                }
            }
        }
        for seed in first..first + 4 {
            let (board, pair_spawns) = Board::generate_level(seed.wrapping_add(500), 2);
            for (wi, &weapon) in stock_weapons.iter().enumerate() {
                for (lower, higher) in [
                    (Level::Easy, Level::Hard),
                    (Level::Medium, Level::Hard),
                    (Level::Easy, Level::Medium),
                ] {
                    for swap in [false, true] {
                        rand::srand(seed.wrapping_mul(53).wrapping_add(u64::from(swap)));
                        let (strong_slot, weak_slot) = if swap { (1, 0) } else { (0, 1) };
                        let mut slots = [Slot::empty(pair_spawns[0]); MAX_SLOTS];
                        slots[0] = Slot {
                            role: Role::Bot(if swap { lower } else { higher }),
                            weapon,
                            tile: pair_spawns[0],
                            armor: ArmorLevel::None,
                        };
                        slots[1] = Slot {
                            role: Role::Bot(if swap { higher } else { lower }),
                            weapon,
                            tile: pair_spawns[1],
                            armor: ArmorLevel::None,
                        };
                        let mut battle = Battle::new(board, slots, &tuning, &profiles);
                        for _ in 0..60 * 180 {
                            battle.update(None, 1. / 60.);
                            if battle.survivors() <= 1 {
                                break;
                            }
                        }
                        assert!(
                            battle.survivors() <= 1,
                            "level timeout seed={seed} weapon={weapon:?} {higher:?} vs {lower:?}"
                        );
                        let hp = |i: usize| battle.fighters[i].as_ref().unwrap().hp;
                        let strong_won = hp(strong_slot) > 0. && hp(weak_slot) == 0.;
                        let (bucket, wbucket) = match (higher, lower) {
                            (Level::Hard, Level::Easy) => (&mut hard_vs_easy, &mut per_weapon[wi].hve),
                            (Level::Hard, Level::Medium) => (&mut hard_vs_med, &mut per_weapon[wi].hvm),
                            (Level::Medium, Level::Easy) => (&mut med_vs_easy, &mut per_weapon[wi].mve),
                            _ => unreachable!(),
                        };
                        bucket.1 += 1;
                        wbucket.1 += 1;
                        if strong_won {
                            bucket.0 += 1;
                            wbucket.0 += 1;
                        }
                    }
                }
            }
        }
        let rate = |(w, t): (usize, usize)| (w as f32 * 100.0) / t.max(1) as f32;
        for s in &per_weapon {
            println!(
                "  {:?}: HvE={}/{} ({:.1}%), HvM={}/{} ({:.1}%), MvE={}/{} ({:.1}%)",
                s.weapon,
                s.hve.0,
                s.hve.1,
                rate(s.hve),
                s.hvm.0,
                s.hvm.1,
                rate(s.hvm),
                s.mve.0,
                s.mve.1,
                rate(s.mve),
            );
        }
        println!(
            "Mirrored duel rates: Hard vs Easy = {}/{} ({:.1}%), Hard vs Medium = {}/{} ({:.1}%), Medium vs Easy = {}/{} ({:.1}%)",
            hard_vs_easy.0,
            hard_vs_easy.1,
            rate(hard_vs_easy),
            hard_vs_med.0,
            hard_vs_med.1,
            rate(hard_vs_med),
            med_vs_easy.0,
            med_vs_easy.1,
            rate(med_vs_easy),
        );
        assert!(
            rate(hard_vs_easy) >= 98.0,
            "Hard vs Easy must be >= 98%, got {:.1}%",
            rate(hard_vs_easy)
        );
        assert!(
            rate(hard_vs_med) >= 80.0,
            "Hard vs Medium must be >= 80%, got {:.1}%",
            rate(hard_vs_med)
        );
        assert!(
            rate(med_vs_easy) >= 80.0,
            "Medium vs Easy must be >= 80%, got {:.1}%",
            rate(med_vs_easy)
        );
    }

    #[test]
    fn bot_vision_is_bounded_by_player_screen_size_and_sniper_ads_scouts_farther() {
        let board = Board::blank();
        // Vertical gap: y = 144 to y = 368 (dy = 224 > HEIGHT/2 + RADIUS = 141px).
        // Unobstructed inside 120° FOV, yet strictly outside a non-scoped 480x270 screen!
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(10, 11),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(10, 4),
            armor: ArmorLevel::None,
        };
        let mut carbine_battle =
            Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        carbine_battle.fighters[1].as_mut().unwrap().facing = Vec2::Y;
        let human_pos = center(ivec2(10, 11));
        for _ in 0..30 {
            carbine_battle.update(Some((human_pos, 0., -Vec2::Y)), 1. / 60.);
        }
        let carbine_bot = carbine_battle.fighters[1].as_ref().unwrap();
        assert!(
            carbine_bot.navigation().0.is_none() && carbine_bot.known_enemy_position().is_none(),
            "Carbine bot must not see an off-screen enemy outside 480x270 viewport"
        );

        // With Sniper (`WeaponKind::Rifle`, AimLook = 145.0), active ADS pans virtual camera downrange.
        slots[1].weapon = WeaponKind::Rifle;
        let mut sniper_battle =
            Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        sniper_battle.fighters[1].as_mut().unwrap().facing = Vec2::Y;
        let initial_cam_y = sniper_battle.fighters[1].as_ref().unwrap().camera_offset.y;
        let mut max_cam_y = initial_cam_y;
        let mut spotted = false;
        for _ in 0..75 {
            sniper_battle.update(Some((human_pos, 0., -Vec2::Y)), 1. / 60.);
            let bot = sniper_battle.fighters[1].as_ref().unwrap();
            max_cam_y = max_cam_y.max(bot.camera_offset.y);
            if bot.navigation().0 == Some(0) {
                spotted = true;
                break;
            }
        }
        assert!(
            max_cam_y > initial_cam_y + 40.0,
            "Sniper ADS should scout-pan camera forward ({initial_cam_y} -> {max_cam_y})"
        );
        assert!(
            spotted,
            "Sniper should detect distant off-screen enemy by actively scoping down the lane"
        );
    }

    #[test]
    fn sound_print_triggers_reload_punish_and_respects_distance_cutoff() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(13, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(10, 10),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        battle.fighters[1].as_mut().unwrap().facing = Vec2::NEG_X;

        // WalkStep beyond 82px max_dist is completely unheard.
        battle.notify_sound_event(SoundEvent::new(
            Some(0),
            center(ivec2(14, 10)), // 128px > 82px
            SoundKind::WalkStep,
        ));
        assert!(battle.fighters[1].as_ref().unwrap().known_enemy_position().is_none());

        // Reload within 145px immediately alerts Hard bot behind its back to punish-push.
        battle.notify_sound_event(SoundEvent::new(
            Some(0),
            center(ivec2(13, 10)), // 96px <= 145px
            SoundKind::Reload,
        ));
        assert!(battle.fighters[1].as_ref().unwrap().known_enemy_position().is_some());
        let p0 = center(ivec2(13, 10));
        battle.update(Some((p0, 0., Vec2::X)), 1. / 60.);
        assert_eq!(battle.fighters[1].as_ref().unwrap().navigation().0, Some(0));
    }

    #[test]
    fn hard_bot_executes_corner_peek_on_ranged_angle() {
        let mut board = Board::blank();
        board.set_cell(ivec2(10, 10), CellKind::StoneHigh);
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Rifle,
            tile: ivec2(14, 9),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Rifle,
            tile: ivec2(10, 9),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        battle.fighters[1].as_mut().unwrap().facing = Vec2::X;
        let human_pos = center(ivec2(14, 9));
        let mut peeked = false;
        for _ in 0..90 {
            battle.update(Some((human_pos, 0., Vec2::NEG_X)), 1. / 60.);
            if battle.fighters[1].as_ref().unwrap().is_peeking() {
                peeked = true;
                break;
            }
        }
        assert!(peeked, "Hard Sniper near cover edge should enter Corner Peek tactic");
    }

    #[test]
    fn loot_deathmatch_full_lifecycle() {
        let mut board = Board::blank();
        for y in 0..SIDE as i32 {
            board.set_cell(ivec2(10, y), CellKind::StoneHigh);
        }
        for x in 11..SIDE as i32 {
            board.set_cell(ivec2(x, 13), CellKind::StoneHigh);
        }
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(2, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Rifle,
            tile: ivec2(16, 10),
            armor: ArmorLevel::None,
        };
        slots[2] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Shotgun,
            tile: ivec2(17, 16),
            armor: ArmorLevel::None,
        };
        let config = MatchConfig {
            mode: MatchMode::LootDeathmatch,
            target_kills: 3,
            crate_interval: 5,
            crate_count: 2,
            crate_pool: weapon_bit(WeaponKind::Shotgun),
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            config,
            7,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );

        // Crates spawn periodically on Floor tiles (first wave <= 5s).
        for _ in 0..60 * 3 {
            battle.update(None, 1. / 60.);
            if !battle.crates.is_empty() {
                break;
            }
        }
        assert_eq!(battle.crates.len(), 2);

        // Move crate 0 onto human position and interact (F): fills empty slot 1 with pool Shotgun!
        let hpos = battle.fighters[0].as_ref().unwrap().pos;
        battle.crates[0].pos = hpos;
        let interact_res = battle.interact_fighter(0);
        assert_eq!(
            interact_res,
            Some(DropItem::Slot(SlotEntry::weapon(WeaponKind::Shotgun)))
        );
        assert_eq!(
            battle.fighters[0].as_ref().unwrap().loadout.slots[0].map(|s| s.item),
            Some(SlotItem::Weapon(WeaponKind::Carbine))
        );
        assert_eq!(
            battle.fighters[0].as_ref().unwrap().loadout.slots[1].map(|s| s.item),
            Some(SlotItem::Weapon(WeaponKind::Shotgun))
        );
        // Move crate 1 onto human while both slots are full: swaps active Shotgun for pool Shotgun and drops old one (10s TTL).
        battle.crates[0].pos = hpos;
        let _ = battle.interact_fighter(0);
        assert!(
            battle.drops.iter().any(|d| matches!(
                d.item,
                DropItem::Slot(SlotEntry {
                    item: SlotItem::Weapon(WeaponKind::Shotgun),
                    ..
                })
            ) && (d.ttl - GROUND_DROP_TTL).abs() < 0.2),
            "swapping when both slots are full must drop displaced item with 10s TTL"
        );

        // Unclaimed ground drops vanish after 10s (hold off next crate wave and bot swaps during check).
        battle.crates.clear();
        battle.crate_timer = 30.0;
        for _ in 0..60 * 10 + 10 {
            battle.update(None, 1. / 60.);
        }
        assert!(battle.drops.is_empty(), "unclaimed ground drops must expire after 10s");

        // Killing Bot 1 drops its Rifle onto ground, starts 5s respawn, increments total kills.
        let b1_units = (battle.fighters[1].as_ref().unwrap().hp * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32;
        assert_eq!(battle.player_hit(1, b1_units, DamageSource::Bullet), b1_units);
        assert_eq!(battle.total_kills(), 1);
        assert!(battle.drops.iter().any(|d| matches!(
            d.item,
            DropItem::Slot(SlotEntry {
                item: SlotItem::Weapon(WeaponKind::Rifle),
                ..
            })
        )));
        assert!(battle.fighters[1].as_ref().unwrap().respawn_timer > 4.5);

        // Advance 5.1s -> Bot 1 respawns wearing Dagger with 3s invulnerability, avoiding human proximity.
        for _ in 0..60 * 5 + 10 {
            battle.update(None, 1. / 60.);
        }
        let respawned = battle.fighters[1].as_ref().unwrap();
        assert!(respawned.alive(), "fighter should respawn after 5s");
        assert_eq!(respawned.slot.weapon, WeaponKind::Dagger, "LootDeathmatch respawns must equip Dagger");
        assert!(
            respawned.invuln_timer > 0.5 && respawned.invuln_timer <= 1.0,
            "fresh respawn must have 1s spawn shield, got {}",
            respawned.invuln_timer
        );
        assert!(respawned.pos.distance(hpos) > 64.0, "safe respawn should avoid human");

        // Damage is completely blocked during spawn invuln.
        assert_eq!(battle.player_hit(1, 500, DamageSource::Bullet), 0);

        // Firing / cancelling invuln immediately removes spawn shield.
        battle.fighters[0].as_mut().unwrap().invuln_timer = 3.0;
        battle.cancel_human_invuln();
        assert_eq!(battle.fighters[0].as_ref().unwrap().invuln_timer, 0.0);

        // Reach target_kills = 3 -> match finishes with highest killer as winner.
        battle.fighters[1].as_mut().unwrap().invuln_timer = 0.0;
        let units = (HP * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32;
        let kills_before = battle.total_kills();
        battle.player_hit(1, units, DamageSource::Bullet);
        if battle.total_kills() < 3 {
            battle.fighters[2].as_mut().unwrap().invuln_timer = 0.0;
            battle.player_hit(2, units, DamageSource::Bullet);
        }
        assert!(battle.total_kills() > kills_before);
        assert!(battle.is_finished());
        assert_eq!(battle.winner(), Some(0));
    }

    #[test]
    fn loadout_deathmatch_pre_respawn_selection_and_no_crates() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(13, 13),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Rifle,
            tile: ivec2(17, 17),
            armor: ArmorLevel::None,
        };
        let config = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: 5,
            ..MatchConfig::default()
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            config,
            19,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );

        // Expose Hard bot to rusher + jumper behavior so it builds OpponentProfile.
        battle.fighters[0].as_mut().unwrap().facing = vec2(1., 1.).normalize();
        battle.fighters[1].as_mut().unwrap().facing = vec2(-1., -1.).normalize();
        for tick in 0..20 {
            let p0 = battle.fighters[0].as_ref().unwrap().pos + vec2(1., 1.).normalize() * 1.5;
            battle.update(Some((p0, if tick % 2 == 0 { 14. } else { 0. }, vec2(1., 1.))), 1. / 60.);
        }
        assert!(battle.crates.is_empty(), "LoadoutDeathmatch must never spawn crates");

        // Simulate Hard bot learning & counter-picking.
        let (samples, _, _) = battle.fighters[1].as_ref().unwrap().opponent_profile(0);
        assert!(samples > 0);
        let picked = battle.fighters[1].as_ref().unwrap().brain.choose_respawn_weapon(
            Level::Hard,
            &board,
            WeaponKind::Shotgun,
            &battle.stats,
        );
        assert!(picked == WeaponKind::Carbine || WeaponClass::from_weapon(picked) == WeaponClass::Sniper);

        // Kill human, pick Shotgun before respawn, advance 5.1s -> equips Shotgun cleanly.
        let units = (HP * f32::from(HEALTH_UNITS_PER_POINT)).round() as u32;
        battle.score_hit(1, 0, units, Vec2::X, DamageSource::Bullet);
        assert!(battle.human_respawn_remaining().is_some());
        battle.set_human_respawn_weapon(WeaponKind::Shotgun);
        let mut got_shotgun = false;
        for _ in 0..60 * 6 {
            battle.update(None, 1. / 60.);
            if let Some((_, _, w)) = battle.human_respawned {
                got_shotgun = w == WeaponKind::Shotgun;
                break;
            }
        }
        assert!(got_shotgun, "LoadoutDeathmatch must spawn human with pre-selected Shotgun");
        assert!(battle.crates.is_empty());
    }

    #[test]
    fn hard_bot_dominates_loot_and_loadout_deathmatch() {
        let tuning = Tuning::default();
        let profiles = WeaponProfiles::default();

        for (name, mode) in [
            ("LootDM", MatchMode::LootDeathmatch),
            ("LoadoutDM", MatchMode::LoadoutDeathmatch),
        ] {
            let mut total_kills_by_slot = [0u32; 4];
            let mut saw_loot_upgrade = false;
            for seed in 0..4u64 {
                rand::srand(seed.wrapping_mul(131).wrapping_add(mode as u64 + 1));
                let (board, spawns) = Board::generate_level(seed + 100, 4);
                let mut slots = [Slot::empty(spawns[0]); MAX_SLOTS];
                let roles = [
                    Role::Bot(Level::Hard),
                    Role::Bot(Level::Medium),
                    Role::Bot(Level::Easy),
                    Role::Bot(Level::Medium),
                ];
                let start_weapon = if mode == MatchMode::LootDeathmatch {
                    WeaponKind::Dagger
                } else {
                    WeaponKind::Carbine
                };
                for i in 0..4 {
                    slots[i] = Slot {
                        role: roles[i],
                        weapon: start_weapon,
                        tile: spawns[i],
                        armor: ArmorLevel::None,
                    };
                }
                let config = MatchConfig {
                    mode,
                    target_kills: 12,
                    crate_interval: 6,
                    crate_count: 4,
                    crate_pool: default_crate_pool(),
                };
                let mut battle =
                    Battle::new_with_config(board, slots, config, seed, &tuning, &profiles);
                for _ in 0..60 * 300 {
                    battle.update(None, 1. / 60.);
                    if mode == MatchMode::LootDeathmatch
                        && battle.fighters[0]
                            .as_ref()
                            .is_some_and(|f| f.is_looting() || f.slot.weapon != WeaponKind::Dagger)
                    {
                        saw_loot_upgrade = true;
                    }
                    if battle.is_finished() {
                        break;
                    }
                }
                assert!(battle.is_finished(), "{name} seed={seed} timed out at {} kills", battle.total_kills());
                for (i, total) in total_kills_by_slot.iter_mut().enumerate() {
                    *total += u32::from(battle.stats[i].eliminations);
                }
            }
            println!(
                "{name} kills (4 seeds x 12 = 48 total): Hard={}, Med1={}, Easy={}, Med2={}",
                total_kills_by_slot[0],
                total_kills_by_slot[1],
                total_kills_by_slot[2],
                total_kills_by_slot[3]
            );
            if mode == MatchMode::LootDeathmatch {
                assert!(saw_loot_upgrade, "Hard bot should actively loot crates/drops in LootDM");
            }
            assert!(
                total_kills_by_slot[0] > total_kills_by_slot[1]
                    && total_kills_by_slot[0] > total_kills_by_slot[2]
                    && total_kills_by_slot[0] > total_kills_by_slot[3],
                "{name}: Hard must out-kill Medium and Easy bots ({total_kills_by_slot:?})"
            );
        }
    }

    #[test]
    fn enemy_gun_trail_starts_from_muzzle_and_flags_non_player() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(15, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Rifle,
            tile: ivec2(7, 10),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        battle.fighters[1].as_mut().unwrap().facing = Vec2::X;
        let human_pos = center(ivec2(15, 10));
        let mut observed_trail = None;
        for _ in 0..90 {
            battle.update(Some((human_pos, 0., Vec2::NEG_X)), 1. / 60.);
            if let Some(t) = battle.trails.iter().find(|t| !t.is_player) {
                observed_trail = Some((t.from, battle.fighters[1].as_ref().unwrap().pos));
                break;
            }
        }
        let (trail_from, bot_pos) =
            observed_trail.expect("bot Rifle shot should emit non-player red trail");
        assert!(
            trail_from.x > bot_pos.x + 12.0,
            "trail should start from forward weapon muzzle ({trail_from:?}) rather than fighter center ({bot_pos:?})"
        );
    }

    #[test]
    fn ground_contour_grazes_hit_while_airborne_jump_still_dodges() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(10, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 10),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        let p0 = battle.fighters[0].as_ref().unwrap().pos;

        // Grounded: bullet visually grazing head height (y - 26 -> world y - 16 at GRIP_HEIGHT=10) hits!
        battle.bullets.push(Projectile {
            human_launch: None,
            release_distance: 0.,
            special: None,
            owner: 1,
            pos: vec2(p0.x - 40., p0.y - 16.),
            dir: Vec2::X,
            traveled: 0.,
            visible_after: 0.,
            owner_is_human: false,
            range: 200.,
            speed: 6000.,
            damage: 2.,
            width: 0.,
            height: GRIP_HEIGHT,
            settings: None,
            source: DamageSource::Bullet,
        });
        battle.update(Some((p0, 0., Vec2::NEG_X)), 1. / 60.);
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, HP - 2.);

        // Airborne above low dodge threshold: does NOT use ground contour and dodges low bullet.
        battle.fighters[0].as_mut().unwrap().lift = 11.0;
        battle.bullets.push(Projectile {
            human_launch: None,
            release_distance: 0.,
            special: None,
            owner: 1,
            pos: vec2(p0.x - 40., p0.y),
            dir: Vec2::X,
            traveled: 0.,
            visible_after: 0.,
            owner_is_human: false,
            range: 200.,
            speed: 6000.,
            damage: 2.,
            width: 0.,
            height: GRIP_HEIGHT,
            settings: None,
            source: DamageSource::Bullet,
        });
        battle.update(Some((p0, 11.0, Vec2::NEG_X)), 1. / 60.);
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, HP - 2.);
    }

    #[test]
    fn battle_frag_smoke_and_incendiary_mechanics() {
        // 1. Frag shatters WoodLow cover and damages exposed bot while StoneHigh shields behind-wall bot.
        let mut board = Board::blank();
        let wood_tile = ivec2(10, 10);
        let stone_tile = ivec2(12, 10);
        board.set_cell(wood_tile, CellKind::WoodLow);
        board.set_cell(stone_tile, CellKind::StoneHigh);
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(6, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(11, 10),
            armor: ArmorLevel::None,
        };
        slots[2] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(13, 10),
            armor: ArmorLevel::None,
        };
        let mut battle = Battle::new(board, slots, &Tuning::default(), &WeaponProfiles::default());
        let human_pos = battle.fighters[0].as_ref().unwrap().pos;
        let blast_target = center(ivec2(11, 10));
        assert!(battle.throw_human_grenade(
            GrenadeKind::Frag,
            human_pos,
            blast_target,
            Vec2::ZERO,
            Some(0.6),
        ));
        let b2_start_hp = battle.fighters[2].as_ref().unwrap().hp;
        for _ in 0..60 * 3 {
            battle.update(Some((human_pos, 0., Vec2::X)), 1. / 60.);
        }
        assert_eq!(
            battle.board.cell_kind(wood_tile),
            CellKind::Floor,
            "frag blast should shatter adjacent wood barricade"
        );
        assert!(
            battle.fighters[1].as_ref().unwrap().hp < HP - 4.0,
            "exposed bot near frag must suffer heavy blast damage"
        );
        assert_eq!(
            battle.fighters[2].as_ref().unwrap().hp,
            b2_start_hp,
            "StoneHigh wall must block frag blast damage"
        );

        // 2. Smoke between Hard bot and Human blinds bot's enemy detection.
        let smoke_board = Board::blank();
        let mut smoke_slots = test_slots();
        smoke_slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(5, 10),
            armor: ArmorLevel::None,
        };
        smoke_slots[1] = Slot {
            role: Role::Bot(Level::Hard),
            weapon: WeaponKind::Carbine,
            tile: ivec2(12, 10),
            armor: ArmorLevel::None,
        };
        let mut smoke_battle =
            Battle::new(smoke_board, smoke_slots, &Tuning::default(), &WeaponProfiles::default());
        smoke_battle.fighters[1].as_mut().unwrap().facing = Vec2::NEG_X;
        let hp0 = smoke_battle.fighters[0].as_ref().unwrap().pos;
        let mid = center(ivec2(8, 10));
        smoke_battle.grenades.spawn_throw(
            None,
            GrenadeKind::Smoke,
            mid - Vec2::X * 32.0,
            mid,
            Vec2::ZERO,
        );
        let smoke_map = smoke_battle.map_view();
        for _ in 0..90 {
            smoke_battle.grenades.step(smoke_map, 1.0 / 60.0);
        }
        assert!(!smoke_battle.grenades.smoke_occluders().is_empty());
        for _ in 0..30 {
            smoke_battle.update(Some((hp0, 0., Vec2::X)), 1. / 60.);
        }
        let b1 = smoke_battle.fighters[1].as_ref().unwrap();
        assert!(!fog::can_see_with_smoke(
            &smoke_battle.board,
            b1.pos,
            b1.facing,
            false,
            &smoke_battle.grenades.smoke_occluders(),
            hp0
        ));
        assert!(
            b1.navigation().0.is_none(),
            "Hard bot should not have visual lock through active smoke screen"
        );

        // 2b. Stepping inside then leaving smoke leaves temporary exit blindness before vision clears.
        let mut exit_battle = Battle::new(
            Board::blank(),
            smoke_slots,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        let enemy_pos = exit_battle.fighters[0].as_ref().unwrap().pos;
        let b1_start = exit_battle.fighters[1].as_ref().unwrap().pos;
        exit_battle.grenades.spawn_throw(
            None,
            GrenadeKind::Smoke,
            b1_start - Vec2::X * 20.0,
            b1_start,
            Vec2::ZERO,
        );
        let exit_map = exit_battle.map_view();
        for _ in 0..90 {
            exit_battle.grenades.step(exit_map, 1.0 / 60.0);
        }
        exit_battle.update(Some((enemy_pos, 0.0, Vec2::X)), 1.0 / 60.0);
        assert!(exit_battle.fighters[1].as_ref().unwrap().in_smoke);
        // Move bot cleanly outside the smoke cloud facing enemy.
        {
            let b1_mut = exit_battle.fighters[1].as_mut().unwrap();
            b1_mut.pos = center(ivec2(17, 10));
            b1_mut.facing = (enemy_pos - b1_mut.pos).normalize_or_zero();
        }
        exit_battle.update(Some((enemy_pos, 0.0, Vec2::X)), 1.0 / 60.0);
        let b1_exit = exit_battle.fighters[1].as_ref().unwrap();
        assert!(!b1_exit.in_smoke);
        assert!(b1_exit.smoke_blind > 0.3, "leaving smoke must apply exit blind");
        assert!(
            b1_exit.navigation().0.is_none(),
            "exit-blinded bot must not immediately acquire target upon stepping out of smoke"
        );

        // 3. Incendiary burns grounded target over time, triggers lingering burn after fleeing, and bots never throw grenades.
        let mut fire_battle =
            Battle::new(Board::blank(), smoke_slots, &Tuning::default(), &WeaponProfiles::default());
        let bot_start = fire_battle.fighters[1].as_ref().unwrap().pos;
        let h_start = fire_battle.fighters[0].as_ref().unwrap().pos;
        fire_battle.throw_human_grenade(
            GrenadeKind::Incendiary,
            bot_start - Vec2::X * 36.0,
            bot_start,
            Vec2::ZERO,
            None,
        );
        for _ in 0..70 {
            fire_battle.update(Some((h_start, 0., Vec2::X)), 1. / 60.);
        }
        assert!(
            fire_battle.grenades.active.is_empty(),
            "bots must never spawn thrown grenades"
        );
        let b1_after = fire_battle.fighters[1].as_ref().unwrap();
        assert!(
            b1_after.pos.distance(bot_start) > 20.0 || b1_after.hp < HP,
            "Hard bot should react to or take burn damage from incendiary"
        );
    }

    #[test]
    fn skirmish_armor_absorbs_by_source_and_drops_on_elimination() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 10),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(14, 10),
            armor: ArmorLevel::Lv2,
        };
        let config = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: 5,
            ..MatchConfig::default()
        };
        let mut battle = Battle::new_with_config(
            board,
            slots,
            config,
            11,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        assert_eq!(
            battle.fighters[1].as_ref().unwrap().armor,
            ArmorState::from_level(ArmorLevel::Lv2)
        );

        // Lv.2 bullet reduction (45%, 100 durability): 5 points absorb 2.25.
        assert_eq!(battle.player_hit(1, 500, DamageSource::Bullet), 275);
        let f1 = battle.fighters[1].as_ref().unwrap();
        assert!((f1.hp - (HP - 2.75)).abs() < 0.01);
        assert_eq!(f1.armor.durability_units, 9775);

        // Lv.2 cold weapons absorb 23%.
        battle.fighters[1].as_mut().unwrap().damage_window_timer = 0.0;
        assert_eq!(battle.player_hit(1, 500, DamageSource::Melee), 385);
        let f1 = battle.fighters[1].as_ref().unwrap();
        assert!((f1.hp - (HP - 6.6)).abs() < 0.01);
        assert_eq!(f1.armor.durability_units, 9660);

        // Throwable reduction (20% for Lv.2) reduces damage & drops intact remaining Lv.2 vest on kill.
        battle.fighters[1].as_mut().unwrap().damage_window_timer = 0.0;
        assert_eq!(battle.player_hit(1, 12000, DamageSource::Throwable), 9340);
        assert_eq!(battle.fighters[1].as_ref().unwrap().hp, 0.0);
        assert!(battle.drops.iter().any(|d| {
            d.item
                == DropItem::Armor(ArmorState {
                    level: ArmorLevel::Lv2,
                    durability_units: 7260,
                })
        }));
    }

    #[test]
    fn hit_merge_window_keeps_single_highest_damage_within_window() {
        let mut slots = test_slots();
        slots[0].role = Role::Human;
        slots[1].role = Role::Bot(Level::Easy);
        let mut battle = Battle::new(
            Board::blank(),
            slots,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        // Hit 1: 300 units -> deals 300.
        assert_eq!(battle.score_hit(0, 1, 300, Vec2::NEG_X, DamageSource::Bullet), 300);
        // Hit 2 within 35ms window: 500 units -> only adds delta 200 (total lost = max = 500).
        assert_eq!(battle.score_hit(0, 1, 500, Vec2::NEG_X, DamageSource::Bullet), 200);
        // Hit 3 within window: 200 units <= 500 -> suppressed cleanly.
        assert_eq!(battle.score_hit(0, 1, 200, Vec2::NEG_X, DamageSource::Bullet), 0);
        assert!((battle.fighters[1].as_ref().unwrap().hp - (HP - 5.0)).abs() < 0.01);
    }

    #[test]
    fn full_32_player_match_runs_cleanly_on_s_80x80_map() {
        let (board, spawns) = Board::generate_level(7, MAX_SLOTS);
        assert_eq!(board.side(), 80);
        assert_eq!(spawns.len(), MAX_SLOTS);
        let slots: [Slot; MAX_SLOTS] = std::array::from_fn(|i| Slot {
            role: Role::Bot(Level::Medium),
            weapon: WeaponKind::Carbine,
            tile: spawns[i],
            armor: ArmorLevel::None,
        });
        let mut battle = Battle::new(
            board,
            slots,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        assert_eq!(battle.survivors(), MAX_SLOTS);
        for _ in 0..30 {
            battle.update(None, 1. / 60.);
        }
        assert!(battle.survivors() >= 1);
    }

    #[test]
    fn team_deathmatch_merged_airdrop_multi_loot_and_friendly_fire() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Shotgun,
            tile: ivec2(5, 5),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Medium),
            weapon: WeaponKind::Carbine,
            tile: ivec2(6, 5),
            armor: ArmorLevel::None,
        };
        slots[2] = Slot {
            role: Role::Bot(Level::Medium),
            weapon: WeaponKind::Carbine,
            tile: ivec2(14, 14),
            armor: ArmorLevel::None,
        };
        let rules = MatchRules {
            play_mode: PlayMode::TeamDeathmatch,
            team_preset: TeamPreset::Custom,
            teams: std::array::from_fn(|i| if i <= 1 { 0 } else { i as u8 }),
            zone_count: 1,
            human_throwable: GrenadeKind::Smoke,
            spawn_point_count: 8,
        };
        let cfg = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: 2,
            crate_interval: 15,
            crate_count: 2,
            crate_pool: default_crate_pool(),
        };
        let mut battle = Battle::new_with_rules(
            board,
            slots,
            cfg,
            rules,
            42,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        // Human starts TDM in pre-match deploy screen, picks weapon+throwable, and clicks Deploy.
        assert!(battle.is_human_initial_deploy());
        assert_eq!(battle.human_respawn_remaining(), Some(0.0));
        battle.set_human_respawn_weapon(WeaponKind::Rifle);
        battle.set_human_respawn_throwable(GrenadeKind::Smoke);
        assert!(battle.request_human_respawn());
        battle.update(None, 1.0 / 60.0);

        // Merged TDM spawns all fighters with Lv1 armor and human with chosen throwable.
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, HP);
        assert_eq!(battle.fighters[0].as_ref().unwrap().slot.weapon, WeaponKind::Rifle);
        assert_eq!(battle.fighters[0].as_ref().unwrap().armor.level, ArmorLevel::Lv1);
        assert_eq!(battle.fighters[1].as_ref().unwrap().armor.level, ArmorLevel::Lv1);
        assert_eq!(
            battle.fighters[0].as_ref().unwrap().loadout.slots[grenade::SLOT_THROWABLE],
            Some(SlotEntry::throwable(GrenadeKind::Smoke, 1))
        );

        // Same-team radio communication: teammate receives 32-byte packet, enemy does not, cooldown enforced.
        let pkt = TeamPacket::custom(7, b"flank_left");
        assert!(battle.send_human_team_message(pkt));
        assert!(!battle.send_human_team_message(pkt), "radio cooldown should block rapid spam");
        battle.update(None, 0.5);
        assert_eq!(battle.team_chat_log.len(), 1);
        assert_eq!(battle.team_chat_log[0].team, 0);
        assert_eq!(&battle.team_chat_log[0].packet.payload[..10], b"flank_left");

        // Advance past spawn_invuln so enemy fire deals normal damage, then verify 0 friendly fire.
        battle.update(None, 0.6);
        battle.update(None, 0.6);
        // Friendly bullets & melee deal 0 damage to same faction, while throwables (grenades/fire) DO harm teammates.
        assert_eq!(battle.score_hit(0, 1, 400, Vec2::X, DamageSource::Bullet), 0);
        assert_eq!(battle.score_hit(0, 1, 400, Vec2::X, DamageSource::Melee), 0);
        let ally_hp_before = battle.fighters[1].as_ref().unwrap().hp;
        assert!(
            battle.score_hit(0, 1, 400, Vec2::X, DamageSource::Throwable) > 0,
            "throwables and fire must deal friendly fire damage"
        );
        assert!(battle.fighters[1].as_ref().unwrap().hp < ally_hp_before);
        // Teammate blocks bullet trajectory cleanly without taking damage.
        {
            let p0 = battle.fighters[0].as_ref().unwrap().pos;
            let f1 = battle.fighters[1].as_mut().unwrap();
            f1.pos = p0 + Vec2::X * 24.0;
            f1.previous = f1.pos;
            let f2 = battle.fighters[2].as_mut().unwrap();
            f2.pos = p0 + Vec2::X * 72.0;
            f2.previous = f2.pos;
            f2.invuln_timer = 0.0;
        }
        let enemy_hp_before = battle.fighters[2].as_ref().unwrap().hp;
        let ally_hp_block = battle.fighters[1].as_ref().unwrap().hp;
        battle.bullets.push(Projectile {
            human_launch: None,
            release_distance: 0.,
            special: None,
            owner: 0,
            pos: battle.fighters[0].as_ref().unwrap().pos,
            dir: Vec2::X,
            traveled: 0.0,
            visible_after: 0.0,
            owner_is_human: true,
            range: 200.0,
            speed: 1200.0,
            damage: 5.0,
            width: 0.0,
            height: GRIP_HEIGHT,
            settings: None,
            source: DamageSource::Bullet,
        });
        battle.update(None, 0.05);
        assert!(battle.bullets.is_empty(), "teammate body should stop friendly bullet trajectory");
        assert_eq!(battle.fighters[1].as_ref().unwrap().hp, ally_hp_block, "teammate takes 0 bullet damage");
        assert_eq!(battle.fighters[2].as_ref().unwrap().hp, enemy_hp_before, "blocked bullet must not hit enemy behind teammate");
        // Enemy fire (0 -> 2) works normally.
        assert!(battle.score_hit(0, 2, 400, Vec2::X, DamageSource::Bullet) > 0);

        // Kill human and verify 5s hard lockout + 2-life weapon lockout + NO auto-respawn without confirm.
        assert!(battle.score_hit(2, 0, 25000, Vec2::X, DamageSource::Bullet) > 0);
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, 0.0);
        assert!(
            battle.human_weapon_lock_remaining(WeaponKind::Rifle) == 1,
            "Rifle must be locked for the next 1 life after dying with it"
        );
        assert!(
            !battle.set_human_respawn_weapon(WeaponKind::Rifle),
            "locked weapon must not be selectable on the next life"
        );
        assert!(battle.set_human_respawn_weapon(WeaponKind::Carbine));
        assert!(!battle.request_human_respawn(), "must block respawn before timer hits 0");
        for _ in 0..36 {
            battle.update(None, 0.2);
        }
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, 0.0, "must not auto-respawn without confirm");
        assert!(battle.request_human_respawn());
        battle.update(None, 1.0 / 60.0);
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, HP);
        assert_eq!(battle.fighters[0].as_ref().unwrap().slot.weapon, WeaponKind::Carbine);

        // Die a second time with Carbine -> Rifle unlocks on Life 3 ("两把之后解锁"), Carbine locks!
        battle.update(None, 0.6);
        battle.update(None, 0.6);
        assert!(battle.score_hit(2, 0, 25000, Vec2::X, DamageSource::Bullet) > 0);
        assert_eq!(battle.human_weapon_lock_remaining(WeaponKind::Rifle), 0);
        assert_eq!(battle.human_weapon_lock_remaining(WeaponKind::Carbine), 1);
        assert!(battle.set_human_respawn_weapon(WeaponKind::Rifle));

        // Direct Squad order with assignee & Bot spare-slot dropping onto floor.
        assert!(battle.send_team_message(
            1,
            TeamPacket::order(ai::TeamSignal::AssignFlank, Some(0), Some(vec2(120., 120.)), Some(2)),
        ));
        if let Some(f1) = battle.fighters[1].as_mut() {
            f1.loadout.slots[grenade::SLOT_PRIMARY_2] = Some(SlotEntry::weapon(WeaponKind::Shotgun));
        }
        battle.execute_bot_drop(1, BotDropAction::Slot(grenade::SLOT_PRIMARY_2));
        assert!(battle
            .drops
            .iter()
            .any(|d| matches!(d.item, DropItem::Slot(SlotEntry { item: SlotItem::Weapon(WeaponKind::Shotgun), .. }))));
        // Opening a crate rolls guaranteed multi-item airdrop loot (only Lv2/Lv3 armor, grenades, or ammo or exclusive weapons).
        for _ in 0..20 {
            let loot = battle.roll_airdrop_loot(WeaponKind::Carbine);
            assert!(!loot.is_empty(), "airdrop must never drop 0 items");
            for item in loot {
                match item {
                    DropItem::Armor(vest) => {
                        assert!(matches!(vest.level, ArmorLevel::Lv2 | ArmorLevel::Lv3));
                    }
                    DropItem::Slot(entry) => match entry.item {
                        SlotItem::Throwable(_) => assert!((1..=3).contains(&entry.count)),
                        SlotItem::Weapon(w) => assert!(AIRDROP_WEAPONS.contains(&w)),
                    },
                    DropItem::Ammo { caliber, count } => {
                        if caliber == AmmoCaliber::Magnum {
                            assert_eq!(count, 8);
                            continue;
                        }
                        assert_eq!(caliber, AmmoCaliber::Mm556);
                        assert!((20..=40).contains(&count));
                    }
                    DropItem::Med(..)=>unreachable!(),
                    DropItem::Attachment(a) => assert!(AttachmentKind::ALL.contains(&a)),
                    _ => panic!("unexpected drop type from merged airdrop"),
                }
            }
        }
    }

    #[test]
    fn control_point_fair_zone_scoring_gold_and_shop() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(3, 10),
            armor: ArmorLevel::Lv3,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Medium),
            weapon: WeaponKind::Carbine,
            tile: ivec2(16, 10),
            armor: ArmorLevel::Lv3,
        };
        let rules = MatchRules {
            play_mode: PlayMode::ControlPoint,
            team_preset: TeamPreset::Squad,
            teams: [0; MAX_SLOTS],
            zone_count: 1,
            human_throwable: GrenadeKind::Frag,
            spawn_point_count: 8,
        };
        let mut battle = Battle::new_with_rules(
            board,
            slots,
            MatchConfig::default(),
            rules,
            99,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        assert_eq!(battle.zones.len(), 1);
        assert_eq!(battle.team_of(0), 0);
        assert_eq!(battle.team_of(1), 1);
        // Human starts Control Point with Pistol, no armor, and starting gold.
        assert_eq!(battle.fighters[0].as_ref().unwrap().slot.weapon, WeaponKind::Pistol);
        assert_eq!(battle.fighters[0].as_ref().unwrap().armor.level, ArmorLevel::None);
        let bal = crate::balance::combat_balance();
        assert_eq!(battle.gold[0], bal.cp_start_gold);

        // Move Team 0 into the zone and step -> Team 0 gains capture score & zone gold.
        let z_pos = battle.zones[0].pos;
        let hp_before = battle.fighters[0].as_ref().unwrap().pos;
        let _ = hp_before;
        battle.fighters[1].as_mut().unwrap().pos = center(ivec2(18, 18));
        battle.update(Some((z_pos, 0.0, Vec2::X)), 0.5);
        assert!(battle.team_scores[0] > 0.5, "dominant team in zone must score points");
        assert!(battle.gold[0] > bal.cp_start_gold, "being inside zone must earn gold");

        // Shop is strictly locked while human is alive (no live in-match [B] purchases).
        battle.gold[0] = 600;
        assert!(
            !battle.buy_human_shop_item(ShopItem::Weapon(WeaponKind::Carbine)),
            "human must not buy while alive"
        );
        // After death, human buys weapon, armor, throwable, and ammo pack in Respawn Shop,
        // waits out the 5s hard lockout without auto-respawning, then confirms respawn.
        assert!(battle.score_hit(1, 0, 25000, Vec2::X, DamageSource::Bullet) > 0);
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, 0.0);
        assert!(battle.buy_human_shop_item(ShopItem::Weapon(WeaponKind::Carbine)));
        assert!(battle.buy_human_shop_item(ShopItem::Armor(ArmorLevel::Lv1)));
        assert!(battle.buy_human_shop_item(ShopItem::Throwable(GrenadeKind::Frag)));
        assert!(battle.buy_human_shop_item(ShopItem::Ammo));
        assert_eq!(battle.human_pending_ammo_packs(), 1);
        assert!(!battle.request_human_respawn(), "must block respawn before 5s lockout finishes");
        for _ in 0..36 {
            battle.update(None, 0.2);
        }
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, 0.0, "must wait for manual respawn confirm");
        assert!(battle.request_human_respawn());
        battle.update(None, 1.0 / 60.0);
        assert_eq!(battle.fighters[0].as_ref().unwrap().hp, HP);
        assert_eq!(battle.fighters[0].as_ref().unwrap().slot.weapon, WeaponKind::Carbine);
        assert_eq!(battle.fighters[0].as_ref().unwrap().armor.level, ArmorLevel::Lv1);
        assert_eq!(battle.human_respawn_ammo_packs, 1);
    }

    #[test]
    fn baseline_squad_coordination_and_lockout() {
        let board = Board::generate(17);
        let far = board.side() as i32 - 2;
        let squad_tiles = [
            ivec2(1, 1),
            ivec2(2, 1),
            ivec2(1, 2),
            ivec2(2, 2),
            ivec2(far - 1, far - 1),
            ivec2(far, far - 1),
            ivec2(far - 1, far),
            ivec2(far, far),
        ];
        let mut slots = test_slots();
        let pkg = crate::bots::resolve_package_name("baseline/loadout")
            .unwrap_or("baseline");
        for i in 0..8 {
            slots[i] = Slot {
                role: if i < 4 {
                    Role::Author(pkg)
                } else {
                    Role::Bot(Level::Medium)
                },
                weapon: WeaponKind::Carbine,
                tile: squad_tiles[i],
                armor: ArmorLevel::None,
            };
        }
        let mut rules = MatchRules {
            play_mode: PlayMode::TeamDeathmatch,
            team_preset: TeamPreset::Squad,
            teams: [0; MAX_SLOTS],
            zone_count: 1,
            human_throwable: GrenadeKind::Frag,
            spawn_point_count: 8,
        };
        rules.apply_preset(&slots);
        assert_eq!((0..4).map(|i| rules.teams[i]).collect::<Vec<_>>(), vec![0, 0, 0, 0]);
        assert_eq!((4..8).map(|i| rules.teams[i]).collect::<Vec<_>>(), vec![1, 1, 1, 1]);

        let cfg = MatchConfig {
            mode: MatchMode::LoadoutDeathmatch,
            target_kills: 8,
            crate_interval: 22,
            crate_count: 2,
            crate_pool: default_crate_pool(),
        };
        let mut battle = Battle::new_with_rules(
            board,
            slots,
            cfg,
            rules,
            17,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        let mut saw_team_radio = false;
        for _ in 0..(60 * 35) {
            battle.update(None, 1.0 / 60.0);
            if battle.team_chat_log.iter().any(|m| m.team == 0) {
                saw_team_radio = true;
            }
            if battle.is_finished() {
                break;
            }
        }
        assert!(saw_team_radio, "baseline squad should coordinate via team radio");
        assert!(
            battle.team_kills(0) >= battle.team_kills(1),
            "baseline 4P squad (kills={}) must beat or match Medium squad (kills={})",
            battle.team_kills(0),
            battle.team_kills(1)
        );
    }

    #[test]
    fn battlefield_random_spawns_combat_check_and_ally_spotted_enemies() {
        let board = Board::blank();
        let mut slots = test_slots();
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(2, 2),
            armor: ArmorLevel::None,
        };
        slots[1] = Slot {
            role: Role::Bot(Level::Medium),
            weapon: WeaponKind::Carbine,
            tile: ivec2(4, 10),
            armor: ArmorLevel::None,
        };
        slots[2] = Slot {
            role: Role::Bot(Level::Medium),
            weapon: WeaponKind::Carbine,
            tile: ivec2(14, 10),
            armor: ArmorLevel::None,
        };
        let rules = MatchRules {
            play_mode: PlayMode::TeamDeathmatch,
            team_preset: TeamPreset::Custom,
            teams: std::array::from_fn(|i| if i <= 1 { 0 } else { i as u8 }),
            zone_count: 1,
            human_throwable: GrenadeKind::Frag,
            spawn_point_count: 10,
        };
        let mut battle = Battle::new_with_rules(
            board,
            slots,
            MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 20,
                crate_interval: 20,
                crate_count: 2,
                crate_pool: default_crate_pool(),
            },
            rules,
            77,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        assert_eq!(battle.spawn_points.len(), 3);
        assert_eq!(
            battle.spawn_points,
            preview_random_spawn_points(&board, 3, 77)
        );
        // Teammate 1 sees Enemy 2 across open floor -> teammate_spotted_enemies includes slot 2.
        if let Some(f1) = battle.fighters[1].as_mut() {
            f1.pos = center(ivec2(4, 10));
            f1.facing = Vec2::X;
        }
        if let Some(f2) = battle.fighters[2].as_mut() {
            f2.pos = center(ivec2(7, 10));
        }
        assert!(battle.teammate_spotted_enemies(0).contains(&2));
        // Ally 1 within 145px of Enemy 2 with LOS (3 tiles = 96px) -> in combat; moves far away -> safe to spawn on.
        assert!(battle.is_ally_in_combat(1));
        assert!(!battle.set_human_spawn_choice(SpawnChoice::Ally(1)));
        if let Some(f2) = battle.fighters[2].as_mut() {
            f2.pos = center(ivec2(18, 18));
        }
        assert!(!battle.is_ally_in_combat(1));
        assert!(battle.set_human_spawn_choice(SpawnChoice::Ally(1)));
        assert_eq!(battle.human_selected_spawn(), Some(SpawnChoice::Ally(1)));
    }

    #[test]
    fn bot_only_and_mixed_prep_waits_until_all_ready_then_individual_respawns() {
        let board = Board::blank();
        let t = &Tuning::default();
        let p = &WeaponProfiles::default();

        // Part A: Bot-only match (no human) must run full pre-match map pick & ready flow.
        let mut bot_only_slots = test_slots();
        for i in 0..4 {
            bot_only_slots[i] = Slot {
                role: Role::Bot(Level::Medium),
                weapon: WeaponKind::Carbine,
                tile: ivec2(2 + i as i32 * 3, 2),
                armor: ArmorLevel::None,
            };
        }
        let mut bot_rules = MatchRules {
            play_mode: PlayMode::TeamDeathmatch,
            team_preset: TeamPreset::Duo,
            teams: std::array::from_fn(|i| (i / 2) as u8),
            zone_count: 1,
            human_throwable: GrenadeKind::Frag,
            spawn_point_count: 4,
        };
        bot_rules.apply_preset(&bot_only_slots);
        let mut bot_battle = Battle::new_with_rules(
            board,
            bot_only_slots,
            MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 20,
                crate_interval: 20,
                crate_count: 2,
                crate_pool: default_crate_pool(),
            },
            bot_rules,
            101,
            t,
            p,
        );
        bot_battle.enable_prep_phase_for_test(15.0);
        assert!(bot_battle.is_prep_phase());
        assert_eq!(bot_battle.prep_ready_counts(), (0, 4));
        assert_eq!(bot_battle.survivors(), 0);

        // Step 0.2s -> no bot finished selecting yet; still in prep, nobody deployed.
        bot_battle.update(None, 0.2);
        assert!(bot_battle.is_prep_phase());
        assert_eq!(bot_battle.prep_ready_counts(), (0, 4));
        assert_eq!(bot_battle.survivors(), 0);

        // Step 0.25s -> slot 0 becomes ready, others still selecting -> Wave 1 waits.
        bot_battle.update(None, 0.25);
        assert!(bot_battle.is_prep_phase());
        assert_eq!(bot_battle.prep_ready_counts(), (1, 4));
        assert_eq!(bot_battle.survivors(), 0);

        // Step 0.6s -> all 4 bots picked spawn points & became ready -> Wave 1 starts together!
        bot_battle.update(None, 0.6);
        assert!(!bot_battle.is_prep_phase());
        assert!(bot_battle.all_active_prep_ready());
        assert_eq!(bot_battle.survivors(), 4);
        for i in 0..4 {
            assert!(bot_battle.selected_spawn[i].is_some());
        }

        // Part B: Mixed human + bots waits until human AND all bots are ready; later deaths are individual.
        let mut mixed_slots = test_slots();
        mixed_slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(2, 2),
            armor: ArmorLevel::None,
        };
        for i in 1..3 {
            mixed_slots[i] = Slot {
                role: Role::Bot(Level::Medium),
                weapon: WeaponKind::Carbine,
                tile: ivec2(4 + i as i32 * 3, 2),
                armor: ArmorLevel::None,
            };
        }
        let mixed_rules = MatchRules {
            play_mode: PlayMode::TeamDeathmatch,
            team_preset: TeamPreset::Solo,
            teams: std::array::from_fn(|i| i as u8),
            zone_count: 1,
            human_throwable: GrenadeKind::Frag,
            spawn_point_count: 3,
        };
        let mut mixed = Battle::new_with_rules(
            board,
            mixed_slots,
            MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 20,
                crate_interval: 20,
                crate_count: 2,
                crate_pool: default_crate_pool(),
            },
            mixed_rules,
            202,
            t,
            p,
        );
        mixed.enable_prep_phase_for_test(15.0);
        // Human clicks Ready immediately -> must still wait for the 2 bots.
        assert!(mixed.request_human_respawn());
        assert!(mixed.is_human_prep_ready());
        assert_eq!(mixed.prep_ready_counts(), (1, 3));
        assert!(mixed.is_prep_phase());

        mixed.update(None, 0.55);
        assert!(mixed.is_prep_phase());
        assert_eq!(mixed.prep_ready_counts(), (2, 3));
        assert_eq!(mixed.survivors(), 0);

        mixed.update(None, 0.25);
        assert!(!mixed.is_prep_phase());
        assert_eq!(mixed.prep_ready_counts(), (3, 3));
        assert_eq!(mixed.survivors(), 3);

        // Subsequent death respawns only that player individually without re-entering prep phase.
        if let Some(f1) = mixed.fighters[1].as_mut() {
            f1.hp = 0.0;
            f1.respawn_timer = 1.0;
        }
        mixed.update(None, 0.4);
        assert!(!mixed.is_prep_phase());
        assert_eq!(mixed.fighters[1].as_ref().unwrap().hp, 0.0);
        assert!(mixed.fighters[0].as_ref().unwrap().hp > 0.0);
        assert!(mixed.fighters[2].as_ref().unwrap().hp > 0.0);

        mixed.update(None, 0.7);
        assert!(mixed.fighters[1].as_ref().unwrap().hp > 0.0);
    }

    #[test]
    fn server_authoritative_magazines_shells_and_bolts_spend_only_their_caliber() {
        for w in WeaponKind::ALL.into_iter().filter(|w| AmmoCaliber::for_weapon(*w).is_some()) {
            let mut battle = network_duel();
            let cal = AmmoCaliber::for_weapon(w).unwrap();
            let f = battle.fighters[0].as_mut().unwrap();
            f.loadout = Loadout::single_weapon(w);
            f.slot.weapon = w;
            f.arm = Arm::new_with_ammo(w, Some(0), &battle.tuning, &battle.profiles);
            f.inventory.clear();
            for caliber in AmmoCaliber::ALL {
                assert!(
                    f.inventory
                        .add_item(crate::inventory::InvItemKind::Ammo { caliber, count: 3 })
                        .is_none()
                );
            }
            battle.set_slot_input(
                0,
                BotInput {
                    reload: true,
                    aim: Vec2::X,
                    ..Default::default()
                },
            );
            for _ in 0..480 {
                battle.update(None, 1. / 60.);
            }
            let f = battle.fighters[0].as_ref().unwrap();
            let rounds = u16::from(f.arm.rounds().unwrap());
            assert!(rounds > 0, "{w:?}");
            for caliber in AmmoCaliber::ALL {
                assert_eq!(
                    f.inventory.ammo_count(caliber),
                    if cal == caliber { 3 - rounds } else { 3 },
                    "{w:?}"
                );
            }
            battle.set_slot_input(
                0,
                BotInput {
                    held: true,
                    pressed: true,
                    aim: Vec2::X,
                    ..Default::default()
                },
            );
            battle.update(None, 1. / 60.);
            let f = battle.fighters[0].as_ref().unwrap();
            assert_eq!(u16::from(f.arm.rounds().unwrap()), rounds - 1, "{w:?}");
            if w == WeaponKind::Crossbow {
                assert!(
                    battle
                        .bullets_snapshot()
                        .iter()
                        .any(|p| p.special == Some(w))
                );
            }
        }
    }

    #[test]
    fn server_authoritative_grenade_pin_and_switch_drop() {
        let mut battle = network_duel();
        let f = battle.fighters[0].as_mut().unwrap();
        let main = f.loadout.active;
        f.loadout.slots[3] = Some(SlotEntry::throwable(GrenadeKind::Frag, 1));
        battle.set_slot_input(
            0,
            BotInput {
                switch_slot: Some(3),
                ..Default::default()
            },
        );
        for _ in 0..20 {
            battle.update(None, 1. / 60.);
        }
        battle.set_slot_input(
            0,
            BotInput {
                held: true,
                ads: true,
                ..Default::default()
            },
        );
        for _ in 0..42 {
            battle.update(None, 1. / 60.);
        }
        assert!(battle.fighters[0].as_ref().unwrap().grenade_hand.pin_pulled);
        battle.set_slot_input(
            0,
            BotInput {
                switch_slot: Some(main),
                ..Default::default()
            },
        );
        battle.update(None, 1. / 60.);
        let f = battle.fighters[0].as_ref().unwrap();
        assert!(f.loadout.slots[3].is_none());
        assert_eq!(f.loadout.active, main);
        assert_eq!(battle.grenades.active.len(), 1);
        assert!(battle.grenades.active[0].fuse < GrenadeKind::Frag.cook_duration());
    }

    #[test]
    fn server_authoritative_control_death_respawn_and_finish() {
        let mut battle = network_duel();
        battle.rules.play_mode = PlayMode::ControlPoint;
        battle.rules.teams[0] = 0;
        battle.rules.teams[1] = 1;
        battle.spawn_control_zone(None);
        battle.fighters[0].as_mut().unwrap().invuln_timer = 0.;
        assert!(battle.score_hit(1, 0, 25000, Vec2::X, DamageSource::Bullet) > 0);
        assert!(!battle.request_slot_respawn(0));
        for _ in 0..320 {
            battle.update(None, 1./60.);
        }
        assert!(battle.request_slot_respawn(0));
        battle.update(None, 1./60.);
        assert!(battle.fighters[0].as_ref().unwrap().hp > 0.);
        let pos = battle.zones[0].pos;
        battle.fighters[0].as_mut().unwrap().pos = pos;
        let other = if pos.x > battle.board.size()/2. { 2 } else { 17 };
        battle.fighters[1].as_mut().unwrap().pos = center(ivec2(other, 3));
        battle.team_scores[0] = crate::balance::combat_balance().cp_target_score - 0.01;
        for _ in 0..60 {
            battle.update(None, 1./60.);
            if battle.is_finished() { break; }
        }
        assert!(battle.is_finished());
        assert_eq!(battle.winning_team(), Some(0));
    }

    #[test]
    fn archipelago_human_presets() {
        use crate::editor::ruins::Ruin;
        assert_eq!(Ruin::next(Some(Ruin::Delta)), Some(Ruin::Archipelago));
        for ruin in [Ruin::Archipelago,Ruin::Frost]{
        for mode in [PlayMode::TeamDeathmatch, PlayMode::ControlPoint] {
            for n in [2, 8, 16, 32] {
                let mut slots = test_slots();
                for (slot, tile) in slots.iter_mut().zip(ruin.points(n)) {
                    slot.role = Role::Human;
                    slot.tile = tile;
                }
                let rules = MatchRules { play_mode: mode, zone_count: 3, ..Default::default() };
                let mut b = Battle::new_with_rules(ruin.board(),slots,MatchConfig::default(),
                    rules,77,&Tuning::default(),&WeaponProfiles::default());
                b.enable_server_authoritative();
                if mode == PlayMode::TeamDeathmatch {
                    for i in 0..n {assert!(b.request_slot_respawn(i));}
                }
                b.update(None,1./60.);
                for i in 0..n {
                    let f = b.fighters[i].as_ref().unwrap();
                    assert!(f.hp>0. && !b.board.blocked(f.pos,RADIUS) && !b.board.water(f.pos));
                    assert!(b.fighters[..i].iter().flatten().all(|o|o.pos.distance(f.pos)>2.*RADIUS));
                }
            }
        }
        }
    }

    #[test]
    fn ruins_human_rounds() {
        for ruin in crate::editor::ruins::Ruin::ALL {
            for mode in [PlayMode::TeamDeathmatch, PlayMode::ControlPoint] {
                for count in [2, 3, 4, 7, 8, 9, 16, 17, 24, 32] {
                    let mut slots = test_slots();
                    for (slot, tile) in slots.iter_mut().zip(ruin.points(count)) {
                        slot.role = Role::Human;
                        slot.tile = tile;
                    }
                    let mut rules = MatchRules { play_mode: mode, zone_count: 3, ..Default::default() };
                    let moon = matches!(ruin,crate::editor::ruins::Ruin::Moon|crate::editor::ruins::Ruin::Delta|crate::editor::ruins::Ruin::Archipelago);
                    if moon && count == 8 { rules.team_preset = TeamPreset::Squad; }
                    let config = MatchConfig { target_kills: 2, ..Default::default() };
                    let mut b = Battle::new_with_rules(ruin.board(), slots, config, rules, 77,
                        &Tuning::default(), &WeaponProfiles::default());
                    b.enable_server_authoritative();
                    if mode == PlayMode::ControlPoint {
                        assert_eq!(b.active_teams().len(), 2);
                        assert_eq!(b.zones.len(), 3);
                        assert!(b.zones.iter().all(|z| !b.board.blocked(z.pos, RADIUS)));
                    } else {
                        for i in 0..count { assert!(b.request_slot_respawn(i)); }
                    }
                    b.update(None, 1./60.);
                    for i in 0..count {
                        let f = b.fighters[i].as_ref().unwrap();
                        assert!(f.hp > 0. && !b.board.blocked(f.pos, RADIUS));
                        assert!(b.fighters[..i].iter().flatten().all(|o| o.pos.distance(f.pos) > 2.*RADIUS));
                    }
                    let order = ruin.deployment(&b.rules.teams, (0..count).collect());
                    for (point, slot) in order.into_iter().enumerate() {
                        assert_eq!(b.fighters[slot].as_ref().unwrap().pos, center(b.spawn_points[point]));
                    }
                    if moon && count == 8 && mode == PlayMode::TeamDeathmatch {
                        assert_eq!(&b.rules.teams[..8], &[0,0,0,0,1,1,1,1]);
                        for slot in [0, 4] {
                            b.fighters[slot].as_mut().unwrap().invuln_timer = 0.;
                            assert!(b.score_hit(slot ^ 4, slot, 25000, Vec2::X, DamageSource::Bullet) > 0);
                        }
                        for _ in 0..320 { b.update(None, 1./60.); }
                        for slot in [0, 4] {
                            let point = slot / 4;
                            assert!(b.set_slot_spawn_choice(slot, SpawnChoice::Point(point)));
                            assert!(b.request_slot_respawn(slot));
                            b.update(None, 1./60.);
                            assert_eq!(b.fighters[slot].as_ref().unwrap().pos, center(b.spawn_points[point]));
                        }
                    }
                    if count == 32 && mode == PlayMode::TeamDeathmatch {
                        // Replay every selectable point with an occupant, either watched door,
                        // and a protected point beyond the partition. No AI seats.
                        for f in b.fighters.iter_mut().flatten() { f.hp = 0.; }
                        for (idx, &p) in b.spawn_points.iter().enumerate() {
                            let v = ruin.inward(p);
                            let side = ivec2(v.y, v.x);
                            let depth = if moon { 0 } else { 5 };
                            for t in [p, p + v*depth + side, p + v*depth - side] {
                                let enemy = b.fighters[1].as_mut().unwrap();
                                enemy.hp = 100.;
                                enemy.pos = center(t);
                                assert_ne!(b.ruin_spawn(ruin, 0, idx), idx);
                            }
                            b.fighters[1].as_mut().unwrap().pos = center(b.spawn_points[idx^1]);
                            assert_eq!(b.ruin_spawn(ruin, 0, idx), idx);
                        }
                    }
                    if count != 2 { continue; }
                    b.fighters[0].as_mut().unwrap().invuln_timer = 0.;
                    assert!(b.score_hit(1, 0, 25000, Vec2::X, DamageSource::Bullet) > 0);
                    assert!(!b.request_slot_respawn(0));
                    for _ in 0..320 { b.update(None, 1./60.); }
                    assert!(b.set_slot_spawn_choice(0, SpawnChoice::Point(1)));
                    assert!(b.request_slot_respawn(0));
                    b.update(None, 1./60.);
                    assert_eq!(b.fighters[0].as_ref().unwrap().pos, center(b.spawn_points[0]));
                    if mode == PlayMode::ControlPoint {
                        b.fighters[1].as_mut().unwrap().pos = b.zones[0].pos;
                        b.team_scores[1] = crate::balance::combat_balance().cp_target_score - 0.01;
                        b.update(None, 1./60.);
                    } else {
                        b.fighters[0].as_mut().unwrap().invuln_timer = 0.;
                        b.score_hit(1, 0, 25000, Vec2::X, DamageSource::Bullet);
                    }
                    assert!(b.is_finished());
                    assert_eq!(b.winning_team(), Some(1));
                }
            }
        }
    }

    include!("combat/balance_tests.rs");

    #[test]
    fn gun_lab_humans() {
        let mut b = network_duel();
        let start = center(ivec2(11, 10));
        for i in 0..2 {
            let f = b.fighters[i].as_mut().unwrap();
            assert!(f.slot.role == Role::Human);
            f.pos = start - Vec2::X * (1 - i) as f32 * 32.;
            f.previous = f.pos;
            f.invuln_timer = 0.;
            f.facing = Vec2::X;
            f.armor = ArmorState::NONE;
            if let Arm::Magazine(g) = &mut f.arm {
                g.settings
                    .set(Field::Stability, if i == 1 { 50. } else { 100. });
            }
        }
        let before=b.fighters[0].as_ref().unwrap().pos;
        b.projectile_impact(0,Vec2::ZERO);
        assert_eq!(b.fighters[0].as_ref().unwrap().pos,before);
        assert_eq!(b.fighters[0].as_ref().unwrap().facing,Vec2::X);
        let mut settings = b.tuning.carbine;
        settings.set(Field::Push, 12.);
        settings.set(Field::Pellets, 4.);
        settings.set(Field::Damage, 2.);
        for _ in 0..4 {
            let pos = start - Vec2::X * 32.;
            b.bullets.push(Projectile {
                human_launch: Some((pos, crate::gun_settings::Gun::Carbine, 1, 0, WeaponKind::Carbine)),
                release_distance: 0.,
                special: None,
                owner: 0,
                pos,
                dir: Vec2::X,
                traveled: 0.,
                visible_after: 0.,
                owner_is_human: true,
                range: 500.,
                speed: 6000.,
                damage: 2.,
                width: 0.,
                height: 0.,
                settings: Some(settings),
                source: DamageSource::Bullet,
            });
        }
        b.advance_human_rounds(1. / 60.);
        let f = b.fighters[1].as_ref().unwrap();
        println!(
            "four pellets: hp={} push={} kick={}",
            f.hp,
            f.pos.x - start.x,
            f.facing.y.asin().to_degrees()
        );
        assert_eq!(f.pos, start + Vec2::X * 12.);
        assert!((f.facing.y.asin().to_degrees() - 9.).abs() < 0.01);
        b.projectile_impact(1, -Vec2::X * 1000.);
        let f = b.fighters[1].as_mut().unwrap();
        assert!(f.pos.x > 0.);
        let last = f.pos;
        f.hp = 0.;
        b.projectile_impact(1, Vec2::X * 10.);
        assert_eq!(b.fighters[1].as_ref().unwrap().pos, last);
    }
    fn network_duel() -> Battle {
        let mut slots = test_slots();
        for i in 0..2 {
            slots[i] = Slot {
                role: Role::Human,
                weapon: WeaponKind::Carbine,
                tile: ivec2(6 + i as i32 * 10, 10),
                armor: ArmorLevel::Lv1,
            };
        }
        let mut battle = Battle::new_with_rules(
            Board::blank(),
            slots,
            MatchConfig::default(),
            MatchRules::default(),
            777,
            &Tuning::default(),
            &WeaponProfiles::default(),
        );
        battle.enable_server_authoritative();
        for i in 0..2 {
            assert!(battle.request_slot_respawn(i));
        }
        battle.update(None, 1. / 60.);
        battle
    }

    #[test]
    fn server_authoritative_repeated_input_one_shot_one_impact_and_kit_effects() {
        use crate::attachments::{AttachmentKind, WeaponAttachments};
        let mut battle = network_duel();
        for i in 0..2 {
            let f = battle.fighters[i].as_mut().unwrap();
            f.pos = center(ivec2(10 + i as i32, 10));
            f.previous = f.pos;
            f.invuln_timer = 0.;
            f.armor = ArmorState::NONE;
        }
        let f = battle.fighters[0].as_mut().unwrap();
        let mut kit = WeaponAttachments::new();
        for a in AttachmentKind::ALL {
            kit.slots[a.slot().index()] = Some(a);
        }
        *f.loadout.slot_attachments_mut(0).unwrap() = kit;
        let before = f.arm.rounds().unwrap();
        let hp = battle.fighters[1].as_ref().unwrap().hp;
        for _ in 0..3 {
            battle.set_slot_input(0, BotInput {
                aim: Vec2::X, pressed: true, ..Default::default()
            });
        }
        let mut impacts = Vec::new();
        for _ in 0..30 {
            battle.update(None, 1. / 60.);
            impacts.extend_from_slice(&battle.impacts);
        }
        let f = battle.fighters[0].as_ref().unwrap();
        assert_eq!(f.arm.rounds(), Some(before - 1));
        let Arm::Magazine(g) = &f.arm else { panic!("expected magazine") };
        let base=g.bare.unwrap();
        let fitted=base.fitted(kit.effects());
        assert_eq!(g.settings[Field::Recoil],fitted[Field::Recoil]);
        assert_eq!(g.settings[Field::MuzzleSpread],fitted[Field::MuzzleSpread]);
        assert_eq!(impacts.len(), 1);
        let (attacker, victim, damage) = impacts[0];
        assert_eq!((attacker, victim), (0, 1));
        assert!(damage > 0);
        assert_eq!(battle.stats[0].damage, damage);
        assert!(battle.fighters[1].as_ref().unwrap().hp < hp);
    }

    #[test]
    fn server_authoritative_weapon_catalog_switch_and_ammo() {
        use crate::{
            attachments::WeaponAttachments,
            net::protocol::{NetDrop, NetSlotEntry, weapon_from_u8, weapon_to_u8},
        };
        let mut battle = network_duel();
        for &w in WeaponKind::ALL.iter() {
            assert_eq!(weapon_from_u8(weapon_to_u8(w)), w);
            let mut kit = WeaponAttachments::new();
            for att in AttachmentKind::ALL {
                kit.install(att, [true; 6]).unwrap();
            }
            let rounds = AmmoCaliber::for_weapon(w).map(|_| 1);
            let entry = SlotEntry::weapon_with(w, rounds, kit);
            assert_eq!(NetSlotEntry::from_engine(entry).to_engine(), entry);
            let drop = NetDrop::from_item(1, 0., 0., 0., 30., DropItem::Slot(entry));
            assert!(matches!(drop.to_item(),DropItem::Slot(e) if e==entry));
            // The ten-weapon expansion reserved Groza and Mk14 alongside Frost.
            // Assert the independent allow-list, then exercise every weapon on
            // the wire and in hand, including all supply-only weapons.
            let special = matches!(w, WeaponKind::Frost | WeaponKind::Groza | WeaponKind::Mk14);
            assert_eq!(AIRDROP_WEAPONS.contains(&w), special, "{w:?}");
            assert_eq!(skirmish_weapons().iter().filter(|&&item| item == w).count(),
                usize::from(!special), "{w:?}");
            let f = battle.fighters[0].as_mut().unwrap();
            f.loadout = Loadout::single_weapon(w);
            let idx = f.loadout.active;
            f.loadout.slots[idx] = Some(entry);
            f.loadout.slots[3] = Some(SlotEntry::throwable(GrenadeKind::Frag, 1));
            f.loadout.active = 3;
            f.inventory.clear();
            if let Some(caliber) = AmmoCaliber::for_weapon(w) {
                f.inventory
                    .add_item(crate::inventory::InvItemKind::Ammo { caliber, count: 7 });
            }
            battle.set_slot_input(
                0,
                BotInput {
                    switch_slot: Some(idx),
                    ..Default::default()
                },
            );
            for _ in 0..24 {
                battle.update(None, 1. / 60.);
            }
            let f = battle.fighters[0].as_ref().unwrap();
            assert_eq!(f.active_item(), Some(SlotItem::Weapon(w)));
            assert_eq!(f.arm.rounds(), rounds, "{w:?}");
            if rounds.is_some() {
                assert_eq!(f.reserve_ammo(), Some(7), "{w:?}");
                if let Arm::Magazine(g) = &f.arm {
                    assert_eq!(g.recoil_mult, 1.0);
                    assert_eq!(g.spread_mult, 1.0);
                }
            }
        }
    }

    #[test]
    fn server_authoritative_death_kit_owner_transfer_and_empty_batch() {
        use crate::{
            attachments::WeaponAttachments,
            inventory::InvItemKind,
            net::protocol::{NetDrop, decode_packet, encode_packet},
        };
        for mode in [
            PlayMode::ControlPoint,
            PlayMode::TeamDeathmatch,
            PlayMode::Legacy,
        ] {
            let mut b = network_duel();
            b.rules.play_mode = mode;
            let w = WeaponKind::Frost;
            let scope = AttachmentKind::Scope8;
            let mut kit = WeaponAttachments::new();
            kit.install(scope, [true; 6]).unwrap();
            let gun = SlotEntry::weapon_with(w, Some(0), kit);
            let f = b.fighters[1].as_mut().unwrap();
            f.invuln_timer = 0.;
            f.armor = ArmorState::NONE;
            f.slot.weapon = w;
            f.loadout = Loadout::single_weapon(w);
            f.loadout.slots[0] = Some(gun);
            f.arm = Arm::new_with_ammo(w, Some(0), &b.tuning, &b.profiles);
            f.inventory.clear();
            f.inventory.equip_backpack(BackpackKind::Lv3);
            assert!(
                f.inventory
                    .add_item(InvItemKind::Attachment(scope))
                    .is_none()
            );
            for caliber in AmmoCaliber::ALL {
                assert!(
                    f.inventory
                        .add_item(InvItemKind::Ammo { caliber, count: 3 })
                        .is_none()
                );
            }
            let owner = f.loot_owner;
            assert!(b.score_hit(0, 1, 50000, Vec2::X, DamageSource::Bullet) > 0);
            assert_eq!(b.score_hit(0, 1, 50000, Vec2::X, DamageSource::Bullet), 0);
            assert_eq!(b.drops.len(), 9);
            let data: Vec<_> = b
                .drops
                .iter()
                .map(|d| NetDrop::from_item(d.id, d.pos.x, d.pos.y, d.age, d.ttl, d.item))
                .collect();
            let wire: Vec<NetDrop> = decode_packet(&encode_packet(&data).unwrap()).unwrap();
            assert_eq!(
                wire.iter()
                    .filter(|d| matches!(d.to_item(),DropItem::Attachment(a) if a==scope))
                    .count(),
                1
            );
            assert_eq!(
                wire.iter()
                    .filter(|d| matches!(d.to_item(),DropItem::Slot(e) if e==gun))
                    .count(),
                1
            );
            for cal in AmmoCaliber::ALL {
                assert!(wire.iter().any(
                    |d| matches!(d.to_item(),DropItem::Ammo{caliber,count:3} if caliber==cal)
                ));
            }
            let drop = wire.iter().find(|d| d.kind_tag == 0).unwrap();
            let pos = vec2(drop.x, drop.y);
            b.fighters[0].as_mut().unwrap().pos = pos;
            let mut game = Box::new(crate::game::Game::for_map(crate::arena::Map::Combat));
            game.battle = Some(Box::new(b));
            game.slot_inventory(0, None);
            let b = game.battle.as_mut().unwrap();
            assert!(!b.drops.iter().any(|d| d.id == drop.id));
            let new = b.fighters[0].as_mut().unwrap();
            assert_eq!(new.loadout.active_entry(), Some(gun));
            assert_eq!(new.arm.rounds(), Some(0));
            assert_eq!(crate::authority::snapshot_fighter(0, new).held_attachments, kit);
            new.invuln_timer = 0.;
            new.armor = ArmorState::NONE;
            b.push_ground_drop(pos, DropItem::Attachment(scope));
            let old = b.fighters[1].as_mut().unwrap();
            old.pos = pos;
            old.hp = max_hp();
            old.damage_window_timer = 0.;
            assert_eq!(old.inventory.items.len(), 0);
            assert!(old.inventory.backpack.is_none());
            assert!(b.score_hit(0, 1, 50000, Vec2::X, DamageSource::Bullet) > 0);
            assert!(
                b.drops
                    .iter()
                    .all(|d| d.death.is_none_or(|(o, _)| o != owner))
            );
            assert_eq!(b.drops.len(), 1);
            assert!(b.score_hit(1, 0, 50000, Vec2::X, DamageSource::Bullet) > 0);
            assert!(
                b.drops
                    .iter()
                    .any(|d| matches!(d.item,DropItem::Slot(e) if e==gun) && d.death.is_some())
            );
        }
    }

    #[test]
    fn server_authoritative_bot_bag_and_spare_kit_survive_respawn() {
        use crate::{attachments::WeaponAttachments, inventory::InvItemKind};
        let mut b = network_duel();
        let f = b.fighters[1].as_mut().unwrap();
        f.invuln_timer = 0.;
        f.slot.role = Role::Bot(Level::Easy);
        f.inventory.clear();
        f.inventory.equip_backpack(BackpackKind::Lv3);
        let mut kit = WeaponAttachments::new();
        for a in AttachmentKind::ALL {
            kit.install(a, [true; 6]).unwrap();
        }
        let spare = SlotEntry::weapon_with(WeaponKind::Frost, Some(2), kit);
        f.loadout.slots[1] = Some(spare);
        f.loadout.slots[3] = Some(SlotEntry::throwable(GrenadeKind::Smoke, 2));
        assert!(
            f.inventory
                .add_item(InvItemKind::from_slot_entry(spare))
                .is_none()
        );
        let pos = f.pos;
        assert!(b.score_hit(0, 1, 50000, Vec2::X, DamageSource::Bullet) > 0);
        assert!(
            !b.drops
                .iter()
                .any(|d| matches!(d.item, DropItem::Ammo { .. } | DropItem::Attachment(_)))
        );
        for _ in 0..90 {
            b.push_ground_drop(pos, DropItem::Attachment(AttachmentKind::Laser));
        }
        for _ in 0..1200 {
            b.update_step(None, 1. / 60., false);
        }
        assert!(b.fighters[1].as_ref().unwrap().hp > 0.);
        assert_eq!(
            b.drops
                .iter()
                .filter(|d| matches!(d.item,DropItem::Slot(e) if e==spare))
                .count(),
            2
        );
        assert!(
            b.drops
                .iter()
                .any(|d| matches!(d.item,DropItem::Slot(e) if e.count==2))
        );
        assert!(b.drops.iter().all(|d| d.death.is_some()));
    }

    #[test]
    fn cache_death_during_actions() {
        use crate::inventory::{InvItemKind, Medicine};
        for reload in [false, true] {
            let mut b = network_duel();
            let f = b.fighters[1].as_mut().unwrap();
            f.hp = 10.;
            f.invuln_timer = 0.;
            f.armor = ArmorState::NONE;
            f.inventory.clear();

            f.inventory.equip_backpack(BackpackKind::Lv2);
            let med = InvItemKind::Med(Medicine::Kit, 1);
            let ammo = InvItemKind::Ammo { caliber: AmmoCaliber::Mm556, count: 19 };
            assert!(f.inventory.add_item(med).is_none());
            assert!(f.inventory.add_item(ammo).is_none());
            let Arm::Magazine(gun) = &mut f.arm else { panic!() };
            gun.set_rounds(7);
            if reload {
                gun.set_reserve(Some(19));
                assert!(gun.start_reload());
            } else {
                assert!(f.inventory.start_med(f.inventory.items[0].id, Medicine::Kit, f.hp));
            }
            let pos = f.pos;
            assert!(b.score_hit(0, 1, 50000, Vec2::X, DamageSource::Bullet) > 0);
            let key = b.drops[0].death.unwrap();
            assert!(b.drops.iter().all(|d| d.death == Some(key) && d.pos == pos));
            for item in [ammo.to_drop_item(), med.to_drop_item(), DropItem::Backpack(BackpackKind::Lv2)] {
                assert_eq!(b.drops.iter().filter(|d| d.item == item).count(), 1);
            }
            assert!(b.drops.iter().any(|d| matches!(d.item, DropItem::Slot(e) if e.ammo == Some(7))));
            let f = b.fighters[1].as_ref().unwrap();
            assert!(f.inventory.items.is_empty() && f.inventory.treatment.using.is_none());
        }
    }

    #[test]
    fn cache_exchange_keeps_identity_and_full_bag() {
        use crate::game::{Game, VicinityRef};
        use crate::inventory::InvItemKind;
        use crate::inventory_action::{InventoryAction, PendingOrigin};
        let mut game = Box::new(Game::for_map(crate::arena::Map::Combat));
        let pos = center(ivec2(9, 9));
        let worn = ArmorState::from_level(ArmorLevel::Lv1);
        let best = ArmorState::from_level(ArmorLevel::Lv3);
        for cache in [None, Some((u64::MAX, 1)), Some((106, 3))] {
            let mut b = network_duel();
            let f = b.fighters[0].as_mut().unwrap();
            f.pos = pos;
            f.armor = worn;
            f.inventory.clear();
            let filler = InvItemKind::from_drop_item(DropItem::Slot(SlotEntry::weapon(WeaponKind::Carbine)));
            assert_eq!(f.inventory.add_item(filler), None);
            assert!(f.inventory.remaining_capacity() < InvItemKind::Armor(worn).total_weight());
            let at = pos + Vec2::X * 5.;
            b.place_loot(at, at, DropItem::Armor(best), cache);
            let id = b.drops.last().unwrap().id;
            let take = InventoryAction::Quick(PendingOrigin::Vicinity(VicinityRef::SkirmishDrop(id)));
            game.battle = Some(Box::new(b));
            game.slot_inventory(0, Some(take));
            game.slot_inventory(0, Some(take));
            let b = game.battle.as_ref().unwrap();
            let f = b.fighters[0].as_ref().unwrap();
            assert_eq!(f.inventory.items.len(), 1);
            assert_eq!(f.inventory.items[0].kind, filler);
            assert_eq!(b.drops.len(), 1);
            let d = b.drops[0];
            assert_eq!(d.death, cache);
            assert_eq!(d.pos, at);
            if cache == Some((106, 3)) {
                assert_eq!(f.armor, best);
                assert_eq!(d.item, DropItem::Armor(worn));
                assert_ne!(d.id, id);
            } else {
                assert_eq!(f.armor, worn);
                assert_eq!(d.item, DropItem::Armor(best));
                assert_eq!(d.id, id);
            }
        }
    }

    #[test]
    fn cache_pickup_two_humans() {
        use crate::{
            game::{Game, VicinityRef},
            inventory_action::{InventoryAction, PendingOrigin},
        };
        let mut b = network_duel();
        let pos = center(ivec2(9, 9));
        for f in b.fighters.iter_mut().flatten() {
            f.pos = pos;
            f.inventory.clear();
            f.armor = ArmorState::NONE;
            f.loadout = Loadout::single_weapon(WeaponKind::Carbine);
        }
        let mut game = Box::new(Game::for_map(crate::arena::Map::Combat));
        game.battle = Some(Box::new(b));
        let insert = |g: &mut Game, item| {
            let b = g.battle.as_mut().unwrap();
            b.place_loot(pos, pos, item, Some((90, 1)));
            InventoryAction::Quick(PendingOrigin::Vicinity(VicinityRef::SkirmishDrop(
                b.drops.last().unwrap().id,
            )))
        };
        let mut worn = ArmorState::from_level(ArmorLevel::Lv1);
        worn.durability_units -= 123;
        let take = insert(&mut game, DropItem::Armor(worn));
        for i in [0, 1, 0] {
            game.slot_inventory(i, Some(take));
        }
        let b = game.battle.as_mut().unwrap();
        assert!(b.drops.is_empty());
        assert_eq!(b.fighters[0].as_ref().unwrap().armor, worn);
        assert_eq!(b.fighters[1].as_ref().unwrap().armor, ArmorState::NONE);
        let better = ArmorState::from_level(ArmorLevel::Lv1);
        let take = insert(&mut game, DropItem::Armor(better));
        game.slot_inventory(0, None);
        game.slot_inventory(1, Some(take));
        let b = game.battle.as_mut().unwrap();
        let f = b.fighters[0].as_ref().unwrap();
        assert_eq!(f.armor, better);
        // Replaced armor is returned to chest/ground rather than occupying bag space.
        assert!(f.inventory.items.is_empty());
        assert_eq!(b.drops.len(), 1);
        assert_eq!(b.drops[0].item, DropItem::Armor(worn));
        assert_eq!(b.drops[0].death, Some((90, 1)));
        assert_eq!(b.fighters[1].as_ref().unwrap().armor, ArmorState::NONE);
        let best = ArmorState::from_level(ArmorLevel::Lv3);
        let take = insert(&mut game, DropItem::Armor(best));
        game.slot_inventory(0, Some(take));
        let b = game.battle.as_mut().unwrap();
        assert_eq!(b.fighters[0].as_ref().unwrap().armor, best);
        assert!(b.drops.iter().any(|d| d.item == DropItem::Armor(better)));
        b.drops.clear();
        // Lv2 -> Lv3 backpack auto-upgrade swaps directly and returns Lv2.
        b.fighters[0]
            .as_mut()
            .unwrap()
            .inventory
            .equip_backpack(BackpackKind::Lv2);
        let take_pack = insert(&mut game, DropItem::Backpack(BackpackKind::Lv3));
        game.slot_inventory(0, Some(take_pack));
        let b = game.battle.as_mut().unwrap();
        assert_eq!(
            b.fighters[0].as_ref().unwrap().inventory.backpack,
            Some(BackpackKind::Lv3)
        );
        assert!(
            b.drops
                .iter()
                .any(|d| d.item == DropItem::Backpack(BackpackKind::Lv2))
        );
        b.drops.clear();
        let att = AttachmentKind::MuzzleBrake;
        for item in [
            DropItem::Attachment(att),
            DropItem::Slot(SlotEntry::throwable(GrenadeKind::Smoke, 1)),
        ] {
            let take = insert(&mut game, item);
            game.slot_inventory(0, Some(take));
        }
        let b = game.battle.as_mut().unwrap();
        let f = b.fighters[0].as_ref().unwrap();
        assert_eq!(f.loadout.active_attachments().get(att.slot()), Some(att));
        assert_eq!(
            f.loadout.slots[3],
            Some(SlotEntry::throwable(GrenadeKind::Smoke, 1))
        );
        assert!(b.drops.is_empty());
        let f = b.fighters[0].as_mut().unwrap();
        f.inventory.equip_backpack(BackpackKind::Lv3);
        let broken = ArmorState {
            level: ArmorLevel::Lv3,
            durability_units: 0,
        };
        for item in [
            DropItem::Attachment(AttachmentKind::Suppressor),
            DropItem::Armor(broken),
            DropItem::Slot(SlotEntry::throwable(GrenadeKind::Frag, 1)),
        ] {
            let take = insert(&mut game, item);
            game.slot_inventory(0, Some(take));
        }
        let b = game.battle.as_mut().unwrap();
        let f = b.fighters[0].as_mut().unwrap();
        assert_eq!(f.inventory.items.len(), 3);
        assert_eq!(f.loadout.active_attachments().get(att.slot()), Some(att));
        assert_eq!(
            f.loadout.slots[3],
            Some(SlotEntry::throwable(GrenadeKind::Smoke, 1))
        );
        assert_eq!(f.armor, best);
        f.loadout.active = 3;
        let take = insert(&mut game, DropItem::Attachment(AttachmentKind::RedDot));
        game.slot_inventory(0, Some(take));
        let b = game.battle.as_mut().unwrap();
        assert_eq!(b.fighters[0].as_ref().unwrap().inventory.items.len(), 4);
        b.board.set_cell(ivec2(10, 9), CellKind::StoneHigh);
        assert!(!b.loot_reachable(pos, pos + Vec2::X * 30.));
    }

    #[test]
    fn server_authoritative_partial_pickup_and_seat_reuse() {
        use crate::{
            game::{Game, VicinityRef},
            inventory::InvItemKind,
            inventory_action::{InventoryAction, PendingOrigin},
        };
        let mut b = network_duel();
        let pos = b.fighters[0].as_ref().unwrap().pos;
        let f = b.fighters[1].as_mut().unwrap();
        f.invuln_timer = 0.;
        f.hp = 1.;
        f.pos = pos;
        f.armor = ArmorState::from_level(ArmorLevel::Lv1);
        let mut expected = f.armor;
        expected.absorb(200, DamageSource::Bullet);
        f.inventory.clear();
        let mag = AmmoCaliber::Magnum;
        f.inventory.add_item(InvItemKind::Ammo {
            caliber: mag,
            count: 7,
        });
        let first = f.loot_owner;
        b.score_hit(0, 1, 200, Vec2::X, DamageSource::Bullet);
        assert!(
            b.drops
                .iter()
                .any(|d| matches!(d.item,DropItem::Armor(v) if v==expected))
        );
        let ammo = *b
            .drops
            .iter()
            .find(|d| matches!(d.item, DropItem::Ammo { .. }))
            .unwrap();
        let f = b.fighters[0].as_mut().unwrap();
        f.inventory.clear();
        f.inventory.add_item(InvItemKind::Ammo {
            caliber: mag,
            count: 23,
        });
        let mut game = Box::new(Game::for_map(crate::arena::Map::Combat));
        game.battle = Some(Box::new(b));
        for _ in 0..2 {
            game.slot_inventory(
                0,
                Some(InventoryAction::Quick(PendingOrigin::Vicinity(
                    VicinityRef::SkirmishDrop(ammo.id),
                ))),
            );
            let b = game.battle.as_ref().unwrap();
            assert_eq!(
                b.fighters[0].as_ref().unwrap().inventory.ammo_count(mag),
                25
            );
            assert!(b.drops.iter().any(|d| d.id == ammo.id
                && d.death == ammo.death
                && matches!(d.item, DropItem::Ammo { count: 5, .. })));
        }
        let b = game.battle.as_mut().unwrap();
        b.fighters[1] = network_duel().fighters[1].take();
        let next = b.fighters[1].as_mut().unwrap();
        next.invuln_timer = 0.;
        next.pos = pos;
        assert_ne!(next.loot_owner, first);
        b.score_hit(0, 1, 50000, Vec2::X, DamageSource::Bullet);
        assert!(b.drops.iter().any(|d| d.id == ammo.id));
        assert!(
            b.drops
                .iter()
                .any(|d| d.death.is_some_and(|(owner, _)| owner != first))
        );
        for a in AttachmentKind::ALL {
            b.config.crate_pool |= excluded_part(a);
        }
        assert!(b.roll_part().is_none());
        for a in AttachmentKind::ALL {
            b.config.crate_pool ^= excluded_part(a);
            assert!(matches!(b.roll_part(),Some(DropItem::Attachment(actual)) if actual==a));
            b.config.crate_pool ^= excluded_part(a);
        }
    }

    fn thrown_duel(w: WeaponKind, full: bool) -> Battle {
        let mut battle = network_duel();
        if w == WeaponKind::Dagger && !battle.profiles.dagger.enabled(Module::Throw) {
            battle.profiles.dagger.toggle(Module::Throw);
        }
        let f = battle.fighters[0].as_mut().unwrap();
        f.pos = center(ivec2(10, 10));
        f.loadout = Loadout::single_weapon(w);
        f.slot.weapon = w;
        f.arm = Arm::new(w, &battle.tuning, &battle.profiles);
        if full {
            f.loadout.slots[0] = Some(SlotEntry::weapon(WeaponKind::Carbine));
            f.loadout.slots[1] = Some(SlotEntry::weapon(WeaponKind::Rifle));
            f.loadout.slots[3] = Some(SlotEntry::throwable(GrenadeKind::Frag, 1));
        }
        battle.set_slot_input(0, BotInput {
            aim: -Vec2::Y, ads: true, pressed: true, ..Default::default()
        });
        battle.update(None, 1. / 60.);
        battle
    }

    #[test]
    fn server_authoritative_throw_reserves_slot_and_recovers_in_place() {
        use crate::{game::Game, inventory::InvItemKind, inventory_action::{InventoryAction, PendingOrigin}};
        for w in [WeaponKind::Dagger, WeaponKind::Spear] {
            for full in [false, true] {
                let mut battle = thrown_duel(w, full);
                let original = battle.fighters[0].as_ref().unwrap().loadout;
                assert!(original.thrown);
                assert_eq!(original.active, grenade::SLOT_SIDEARM);
                assert_eq!(original.active_weapon(), Some(w));
                assert_eq!(battle.bullets_snapshot().len(), 1);
                if full {
                    for i in [0, grenade::SLOT_SIDEARM, 1] {
                        battle.set_slot_input(0, BotInput {switch_slot: Some(i), ..Default::default()});
                        for _ in 0..25 { battle.update(None, 1./60.); }
                        let f = battle.fighters[0].as_ref().unwrap();
                        assert_eq!(f.loadout.active, i);
                        assert!(f.loadout.thrown);
                        if i == grenade::SLOT_SIDEARM {
                            assert!(f.active_item().is_none());
                            battle.set_slot_input(0, BotInput {aim: Vec2::X, ads: true,
                                pressed: true, ..Default::default()});
                            battle.update(None, 1./60.);
                            assert!(battle.bullets_snapshot().is_empty());
                        }
                    }
                }
                for _ in 0..120 { battle.update(None, 1./60.); }
                assert_eq!(battle.drops.iter().filter(|d| d.landing.is_some()).count(), 1);
                let d = *battle.drops.iter().find(|d| d.landing.is_some()).unwrap();
                let f = battle.fighters[0].as_mut().unwrap();
                f.pos = d.pos;
                let mut game = Box::new(Game::for_map(Map::Combat));
                game.player.loadout = f.loadout;
                game.player.pos = d.pos;
                game.player.inventory.clear();
                game.player.inventory.add_item(InvItemKind::Ammo {caliber: AmmoCaliber::Bolt, count: 250});
                assert_eq!(game.player.inventory.remaining_capacity(), 0);
                battle.set_inventory_slot(Some(0));
                game.battle = Some(Box::new(battle));
                let before = game.player.loadout;
                for action in [
                    InventoryAction::Quick(PendingOrigin::CombatSlot(2)),
                    InventoryAction::Drag(PendingOrigin::CombatSlot(2), [40., 60.]),
                    InventoryAction::Drag(PendingOrigin::CombatSlot(2), [170., 80.]),
                ] {
                    action.apply(&mut game);
                    assert_eq!(game.player.loadout, before);
                }
                assert!(!game.player.loadout.pickup(SlotEntry::weapon(WeaponKind::Pistol)).picked_up);
                assert!(game.vicinity_items().is_empty());
                game.pick_up_skirmish_item();
                assert_eq!(game.player.loadout.slots, before.slots);
                assert_eq!(game.player.loadout.active, before.active);
                assert!(!game.player.loadout.thrown);
                assert!(game.battle.as_ref().unwrap().drops.is_empty());
                assert_eq!(game.player.inventory.remaining_capacity(), 0);
            }
        }
    }

    #[test]
    fn server_authoritative_throw_cleanup_on_death_and_respawn() {
        for ticks in [0, 120] {
            let mut b = thrown_duel(WeaponKind::Spear, true);
            for _ in 0..ticks { b.update(None, 1./60.); }
            b.fighters[0].as_mut().unwrap().invuln_timer = 0.;
            assert!(b.score_hit(1, 0, 25000, Vec2::X, DamageSource::Bullet) > 0);
            assert!(!b.fighters[0].as_ref().unwrap().loadout.thrown);
            assert!(b.bullets_snapshot().iter().all(|p| p.special != Some(WeaponKind::Spear)));
            assert!(b.drops.iter().all(|d| !matches!(d.item, DropItem::Slot(e)
                if e.item == SlotItem::Weapon(WeaponKind::Spear))));
            for _ in 0..320 { b.update(None, 1./60.); }
            assert!(b.request_slot_respawn(0));
            b.update(None, 1./60.);
            let f = b.fighters[0].as_ref().unwrap();
            assert!(f.hp > 0. && !f.loadout.thrown && f.active_item().is_some());
        }
    }

    #[test]
    fn server_authoritative_throw_lands_and_cannot_be_repeated_empty_handed() {
        for w in [WeaponKind::Spear, WeaponKind::Dagger] {
            let mut battle = network_duel();
            if w == WeaponKind::Dagger {
                assert!(!battle.profiles.dagger.enabled(Module::Throw));
                battle.profiles.dagger.toggle(Module::Throw);
            }
            let f = battle.fighters[0].as_mut().unwrap();
            f.pos = center(ivec2(10, 10));
            f.loadout = Loadout::single_weapon(w);
            f.slot.weapon = w;
            f.arm = Arm::new(w, &battle.tuning, &battle.profiles);
            battle.set_slot_input(
                0,
                BotInput {
                    aim: Vec2::X,
                    ads: true,
                    pressed: true,
                    ..Default::default()
                },
            );
            battle.update(None, 1. / 60.);
            assert!(
                battle
                    .bullets_snapshot()
                    .iter()
                    .any(|p| p.special == Some(w)),
                "{w:?}"
            );
            assert!(battle.fighters[0].as_ref().unwrap().active_item().is_none());
            for _ in 0..120 {
                battle.update(None, 1. / 60.);
            }
            assert_eq!(
                battle
                    .drops
                    .iter()
                    .filter(|d| matches!(d.item,DropItem::Slot(e) if e.item==SlotItem::Weapon(w)))
                    .count(),
                1
            );
            let d = *battle.drops.iter().find(|d| d.landing.is_some()).unwrap();
            assert_eq!(d.landing.unwrap().2, 0.);
            for slot in [1, 0] {
                battle.fighters[slot].as_mut().unwrap().pos = d.pos;
            }
            battle.set_inventory_slot(Some(1));
            assert!(battle.take_ground_drop(d.id).is_none());
            assert!(battle.take_nearest_human_interact().is_none());
            battle.set_inventory_slot(Some(0));
            assert!(matches!(battle.take_nearest_human_interact(),
                Some((_, Some(DropItem::Slot(e)), false)) if e.item == SlotItem::Weapon(w)));
            assert!(battle.take_nearest_human_interact().is_none());
        }
    }

    #[test]
    fn server_authoritative_multi_human_moves_shoots_and_scores() {
        let board = Board::blank();
        let mut slots = [Slot::empty(ivec2(0, 0)); MAX_SLOTS];
        slots[0] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(5, 10),
            armor: ArmorLevel::Lv1,
        };
        slots[1] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(10, 10),
            armor: ArmorLevel::Lv1,
        };
        slots[2] = Slot {
            role: Role::Bot(Level::Easy),
            weapon: WeaponKind::Carbine,
            tile: ivec2(15, 10),
            armor: ArmorLevel::Lv1,
        };
        let mut rules = MatchRules::default();
        rules.play_mode = PlayMode::TeamDeathmatch;
        rules.team_preset = TeamPreset::Solo;
        let t = Tuning::default();
        let p = WeaponProfiles::default();
        let mut battle = Battle::new_with_rules(
            board,
            slots,
            MatchConfig {
                mode: MatchMode::LoadoutDeathmatch,
                target_kills: 5,
                crate_interval: 30,
                crate_count: 1,
                crate_pool: default_crate_pool(),
            },
            rules,
            777,
            &t,
            &p,
        );
        battle.enable_server_authoritative();
        battle.set_slot_skin(0, HeroSkin::GeminiBig);
        battle.set_slot_skin(1, HeroSkin::GptAstra);
        battle.set_slot_name(0, Some("Alice".into()));
        battle.set_slot_name(1, Some("Bob".into()));
        // Deploy both humans via per-slot respawn request (matching real TDM start!)
        assert!(battle.request_slot_respawn(0));
        assert!(battle.request_slot_respawn(1));
        battle.update(None, 1.0 / 60.0);
        assert!(battle.fighters[0].as_ref().unwrap().hp > 0.0);
        assert!(battle.fighters[1].as_ref().unwrap().hp > 0.0);
        // Place both humans facing each other in clear view and clear spawn invulnerability.
        let p0 = center(ivec2(6, 10));
        let p1 = center(ivec2(10, 10));
        if let Some(f0) = battle.fighters[0].as_mut() {
            f0.pos = p0;
            f0.previous = p0;
            f0.invuln_timer = 0.0;
        }
        if let Some(f1) = battle.fighters[1].as_mut() {
            f1.pos = p1;
            f1.previous = p1;
            f1.invuln_timer = 0.0;
        }
        let start_x0 = battle.fighters[0].as_ref().unwrap().pos.x;
        // Drive Human 0 to walk east and shoot directly at Human 1.
        for _ in 0..40 {
            battle.set_slot_input(
                0,
                BotInput {
                    movement: vec2(1.0, 0.0),
                    aim: vec2(1.0, 0.0),
                    pressed: true,
                    held: true,
                    ..BotInput::default()
                },
            );
            battle.update(None, 1.0 / 60.0);
        }
        assert!(
            battle.fighters[0].as_ref().unwrap().pos.x > start_x0 + 5.0,
            "server-authoritative human 0 should move under remote input"
        );
        assert!(
            battle.stats[0].damage > 0,
            "server-authoritative human 0 bullets should damage human 1"
        );
    }
}

#[test]
fn parity_burn_opens_wood_and_leaves_scorch() {
    let mut s = facility::setup();
    s.board = crate::editor::board::Board::blank();
    let t = ivec2(7, 7);
    for y in 4..=10 {
        s.board.set_cell(ivec2(7, y), CellKind::StoneHigh);
    }
    s.board.set_cell(t, CellKind::WoodLow);
    let mut b = Battle::new(
        s.board,
        s.slots,
        &Tuning::default(),
        &WeaponProfiles::default(),
    );
    let pos = center(t) - Vec2::X * 32.;
    let map = b.map_view();
    b.grenades
        .detonate_immediate(GrenadeKind::Incendiary, pos, None, map);
    for i in 0..360 {
        b.grenades.step(b.map_view(), 1. / 60.);
        b.burn_terrain(1. / 60.);
        if i == 50 {
            assert!(b.board.wall(t));
            assert!(!b.scorched.contains(&(t + IVec2::X)));
        }
    }
    assert!(!b.board.wall(t));
    assert!(b.scorched.contains(&(t + IVec2::X)));
    assert!(b.wounded_obstacles.contains(&t));
}

#[test]
fn bot_physical_parity_matches_human_turn_speed_water_and_jump_inertia() {
    use crate::bots::sdk::{BotContext, BotController};
    use crate::editor::ai::BotView;

    // 1. Bot attempting a 180-degree snap must obey the exact human 540 deg/s hipfire turn rate
    // (cannot snap in 1 tick; takes ~20 ticks = 0.333s to rotate 180 deg) AND cannot reverse mid-air!
    struct SnapAndJumpBot {
        tick: u32,
    }
    impl BotController for SnapAndJumpBot {
        fn name(&self) -> &'static str {
            "snap_jump_test"
        }
        fn drive(&mut self, _obs: &BotView<'_>) -> BotInput {
            self.tick += 1;
            if self.tick == 1 {
                // Take off moving +X while demanding an instant 180-deg flip from +X to -X.
                BotInput {
                    movement: Vec2::X,
                    run: true,
                    jump: true,
                    aim: -Vec2::X,
                    ..BotInput::default()
                }
            } else {
                // Immediately try to reverse to -X while airborne & keep aiming -X.
                BotInput {
                    movement: -Vec2::X,
                    run: true,
                    aim: -Vec2::X,
                    ..BotInput::default()
                }
            }
        }
    }

    let board = Board::blank();
    let mut slots = [Slot::empty(ivec2(0, 0)); MAX_SLOTS];
    slots[0] = Slot {
        role: Role::Bot(Level::Hard),
        weapon: WeaponKind::Carbine,
        tile: ivec2(10, 10),
        armor: ArmorLevel::None,
    };
    slots[1] = Slot {
        role: Role::Bot(Level::Hard),
        weapon: WeaponKind::Carbine,
        tile: ivec2(18, 18),
        armor: ArmorLevel::None,
    };
    let tuning = Tuning::default();
    let profiles = WeaponProfiles::default();
    let mut b = Battle::new(board, slots, &tuning, &profiles);
    {
        let f = b.fighters[0].as_mut().unwrap();
        f.facing = Vec2::X;
        f.custom_bot = Some(Box::new(SnapAndJumpBot { tick: 0 }));
    }

    let dt = 1.0 / 60.0;
    let max_step_rad = 540.0_f32.to_radians() * dt;
    b.update(None, dt);
    let f1 = b.fighters[0].as_ref().unwrap();
    let turned_1 = Vec2::X.angle_between(f1.facing).abs();
    assert!(
        (turned_1 - max_step_rad).abs() < 0.01,
        "bot 1-tick hipfire turn must match human 540 deg/s ({max_step_rad:.4} rad), got {turned_1:.4} rad"
    );
    assert!(f1.lift > 0.0, "bot must be airborne after jump");
    let pos_after_takeoff = f1.pos;

    // Next 4 ticks while airborne: despite commanding movement = -Vec2::X, inertia keeps moving +X!
    for _ in 0..4 {
        b.update(None, dt);
    }
    let f5 = b.fighters[0].as_ref().unwrap();
    assert!(
        f5.pos.x > pos_after_takeoff.x + 2.0,
        "airborne bot must preserve takeoff +X inertia and not reverse mid-air ({} -> {})",
        pos_after_takeoff.x,
        f5.pos.x
    );
    assert!(
        f5.facing.x > -0.9,
        "bot must NOT have completed a 180-deg turn in only 5 ticks (facing={:?})",
        f5.facing
    );

    // After 22 ticks total (~0.37s > 0.333s), the 540 deg/s turn completes cleanly to -Vec2::X!
    for _ in 0..17 {
        b.update(None, dt);
    }
    let f22 = b.fighters[0].as_ref().unwrap();
    assert!(
        f22.facing.x < -0.98,
        "bot should finish 180-deg turn after ~0.37s at 540 deg/s (facing={:?})",
        f22.facing
    );

    // 2. Verify BotContext unused import suppression & human-parity base speeds across all levels.
    let _ = BotContext {
        id: 0,
        spawn: Vec2::ZERO,
        level: Level::Hard,
        seed: 1,
    };
    let bal = crate::balance::combat_balance();
    for lvl in [Level::Easy, Level::Medium, Level::Hard] {
        assert_eq!(ai::move_speeds(lvl), (bal.walk_speed, bal.run_speed));
    }
}
