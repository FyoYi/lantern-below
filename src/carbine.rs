use crate::gun_settings::ShotClock;
use crate::arena::Map;
use crate::gun_settings::{Aim, Field, FireControl, FireMode, Gun, GunSettings, random_direction};
use crate::weapon::{HeldPose, WEAPON_SCALE, WeaponKind};
use crate::sim_math::*;

#[cfg(test)]
pub const BASE_DAMAGE: u16 = 1000;
#[cfg(test)]
pub const MIN_DAMAGE: u16 = 22;
pub const GRIP: Vec2 = Vec2::new(8.0, 7.0);
pub const MAGAZINE_SOURCE: Rect = Rect::new(15.0, 7.0, 4.0, 4.0);
pub const TRACE_TIME: f32 = 0.065;
pub const FLASH_TIME: f32 = 0.05;
pub const SMOKE_TIME: f32 = 0.43;
#[cfg(test)]
pub const MAGAZINE_CAPACITY: u8 = 30;
#[cfg(test)]
const RELOAD_TIME: f32 = 1.2;
#[cfg(test)]
const AIM_POSE_TIME: f32 = 0.10;
const MAGAZINE_RELEASE: f32 = 0.20;
const MAGAZINE_INSERT_START: f32 = 0.56;
const MAGAZINE_SEATED: f32 = 0.74;
const CASING_TIME: f32 = 3.4;
const MAGAZINE_TIME: f32 = 5.0;
const GUN_RECOVERY: f32 = 0.105;
const BODY_DELAY: f32 = 0.04;
const BODY_RECOVERY: f32 = 0.065;
#[cfg(test)]
const BODY_DISPLACEMENT: f32 = 2.5;

pub struct Carbine {
    pub group: &'static str,
    cooldown: ShotClock,
    bolt_shot_interval: f32,
    reload_queued: bool,
    recoil: Option<Recoil>,
    rounds: u8,
    pub reserve: Option<u16>,
    pub recoil_mult: f32,
    pub spread_mult: f32,
    pub reload_mult: f32,
    pub extra_rounds: u8,
    reload_remaining: f32,
    pub loading_singly: bool,
    pub settings: GunSettings,
    pub(crate) bare: Option<GunSettings>,
    pub aim: Aim,
    pub fire_control: FireControl,
    reload_duration: f32,
}

pub struct CarbineStep {
    pub recoil: Vec2,
    pub magazine_released: bool,
    pub magazine_inserting: bool,
    pub magazine_seated: bool,
    pub rounds_inserted: u8,
    pub bolt_open: bool,
    pub bolt_close: bool,
    pub queued_reload_started: bool,
}

pub(crate) struct Recoil {
    direction: Vec2,
    hold: f32,
    elapsed: f32,
}

impl Recoil {
    pub(crate) fn new(direction: Vec2) -> Self {
        Self {
            direction,
            hold: 0.,
            elapsed: 0.,
        }
    }

    pub(crate) fn step(
        state: &mut Option<Self>,
        dt: f32,
        distance: f32,
        settings: GunSettings,
    ) -> Vec2 {
        let mut delta = Vec2::ZERO;
        if let Some(recoil) = state.as_mut() {
            let travel = |time: f32| {
                let progress = ((time - BODY_DELAY) / BODY_RECOVERY).clamp(0.0, 1.0);
                1.0 - (1.0 - progress).powi(2)
            };
            let before = travel(recoil.elapsed);
            let wait = (settings[Field::RecoveryDelay] - recoil.hold).clamp(0., dt);
            recoil.hold += wait;
            recoil.elapsed += (dt - wait) * settings[Field::Recovery];
            delta = -recoil.direction * (distance * (travel(recoil.elapsed) - before));
            if recoil.elapsed >= GUN_RECOVERY.max(BODY_DELAY + BODY_RECOVERY) {
                *state = None;
            }
        }
        delta
    }
}

impl Default for Carbine {
    fn default() -> Self {
        Self::new(GunSettings::defaults(Gun::Carbine), None, None)
    }
}

impl Carbine {
    pub fn new(settings: GunSettings, reserve: Option<u16>, rounds: Option<u8>) -> Self {
        Self {
            group: "rifles",
            cooldown: ShotClock::default(),
            bolt_shot_interval: 0.,
            reload_queued: false,
            recoil: None,
            rounds: rounds
                .unwrap_or(settings.capacity())
                .min(settings.capacity()),
            reserve,
            recoil_mult: 1.0,
            spread_mult: 1.0,
            reload_mult: 1.0,
            extra_rounds: 0,
            bare: None,
            reload_remaining: 0.0,
            loading_singly: false,
            aim: Aim::default(),
            fire_control: FireControl::new(FireMode::Auto, settings),
            settings,
            reload_duration: settings[Field::ReloadTime],
        }
    }

    pub(crate) fn fit_kit(&mut self, kit: crate::attachments::WeaponAttachments) {
        let base = self.bare.take().unwrap_or(self.settings);
        self.settings = base;
        if kit.slots.iter().any(Option::is_some) {
            self.bare = Some(base);
            self.settings = base.fitted(kit.effects());
        }
        self.rounds = self.rounds.min(self.effective_capacity());
    }

    pub fn effective_capacity(&self) -> u8 {
        self.settings.capacity().saturating_add(self.extra_rounds)
    }

    pub fn apply_settings(&mut self, settings: GunSettings) {
        let cap = settings.capacity().saturating_add(self.extra_rounds);
        let excess = self.rounds.saturating_sub(cap);
        self.rounds -= excess;
        if let Some(reserve) = &mut self.reserve {
            *reserve += u16::from(excess);
        }
        self.bare = None;
        self.settings = settings;
        self.fire_control.reconcile(settings);
    }

    pub fn advance(&mut self, dt: f32) -> CarbineStep {
        let before_bolt = self.bolt_progress();
        self.cooldown.advance(dt);
        let after_bolt = self.bolt_progress().unwrap_or(1.);
        let crossed =
            |phase| before_bolt.is_some_and(|before| before < phase && after_bolt >= phase);
        let bolt_open = crossed(0.24);
        let bolt_close = crossed(0.76);
        if after_bolt >= 1. {
            self.bolt_shot_interval = 0.;
        }
        let mut magazine_released = false;
        let mut magazine_inserting = false;
        let mut magazine_seated = false;
        let mut rounds_inserted = 0;
        if self.loading_singly {
            self.reload_remaining -= dt;
            while self.reload_remaining <= 0.0 {
                if self.rounds < self.effective_capacity() && self.reserve != Some(0) {
                    self.rounds += 1;
                    if let Some(reserve) = &mut self.reserve {
                        *reserve -= 1;
                    }
                    rounds_inserted += 1;
                }
                if self.rounds >= self.effective_capacity() || self.reserve == Some(0) {
                    self.cancel_reload();
                    break;
                }
                self.reload_remaining += self.reload_duration;
            }
        } else if let Some(before) = self.reload_progress() {
            self.reload_remaining = (self.reload_remaining - dt).max(0.0);
            let after = self.reload_progress().unwrap_or(1.0);
            magazine_released = before < MAGAZINE_RELEASE && after >= MAGAZINE_RELEASE;
            magazine_inserting = before < MAGAZINE_INSERT_START && after >= MAGAZINE_INSERT_START;
            magazine_seated = before < MAGAZINE_SEATED && after >= MAGAZINE_SEATED;
            if self.reload_remaining == 0.0 {
                let space = self.effective_capacity().saturating_sub(self.rounds);
                let loaded = self
                    .reserve
                    .map_or(space, |reserve| reserve.min(u16::from(space)) as u8);
                self.rounds += loaded;
                if let Some(reserve) = &mut self.reserve {
                    *reserve -= u16::from(loaded);
                }
            }
        }
        let delta = Recoil::step(
            &mut self.recoil,
            dt,
            self.settings[Field::Recoil] * self.recoil_mult,
            self.settings,
        );
        let queued_reload_started = if self.reload_queued && self.bolt_shot_interval == 0. {
            self.reload_queued = false;
            self.start_reload()
        } else {
            false
        };
        CarbineStep {
            bolt_open,
            bolt_close,
            queued_reload_started,
            recoil: delta,
            magazine_released,
            magazine_inserting,
            magazine_seated,
            rounds_inserted,
        }
    }

    pub fn is_aiming(&self) -> bool {
        self.aim.ready()
    }

    pub fn spread_angle(&self) -> f32 {
        self.aim.half_angle(self.settings) * 2.0 * self.spread_mult
    }

    pub fn rounds(&self) -> u8 {
        self.rounds
    }

    pub fn set_rounds(&mut self, rounds: u8) {
        self.rounds = rounds.min(self.effective_capacity());
    }

    pub fn set_reserve(&mut self, reserve: Option<u16>) {
        self.reserve = reserve;
    }

    pub fn set_fire_mode(&mut self, mode: FireMode) {
        self.fire_control.set_mode(mode, self.settings);
    }

    pub fn trigger_shot_visual(&mut self, aim: Vec2) {
        let dir = aim.normalize_or_zero();
        if dir != Vec2::ZERO {
            self.recoil = Some(Recoil::new(dir));
        }
        self.aim.fired(self.settings);
    }

    pub fn bolt_progress(&self) -> Option<f32> {
        (self.bolt_shot_interval > 0.).then(|| {
            ((self.bolt_shot_interval - self.cooldown.remaining()) / self.bolt_shot_interval).clamp(0., 1.)
        })
    }

    pub fn bolt_pull(&self) -> Option<f32> {
        let t = self.bolt_progress()?;
        Some(((t - 0.24) / 0.24).clamp(0., 1.) * (1. - ((t - 0.58) / 0.18).clamp(0., 1.)))
    }

    pub fn holster(&mut self) {
        self.recoil = None;
        self.aim = Default::default();
        self.fire_control.cancel_burst();
        self.bolt_shot_interval = 0.;
        self.reload_queued = false;
        self.cancel_reload();
    }

    pub fn start_reload(&mut self) -> bool {
        if self.rounds < self.effective_capacity()
            && self.reload_remaining == 0.0
            && self.reserve != Some(0)
        {
            if self.bolt_shot_interval > 0. {
                self.reload_queued = true;
                self.fire_control.cancel_burst();
                return false;
            }
            self.loading_singly = self.group == "snipers" && self.rounds > 0;
            self.reload_duration = (self.settings[if self.loading_singly {
                Field::RoundLoadTime
            } else {
                Field::ReloadTime
            }] * self.reload_mult)
                .max(0.15);
            self.reload_remaining = self.reload_duration;
            self.fire_control.cancel_burst();
            return true;
        }
        false
    }

    #[cfg(feature = "client")]
    pub(crate) fn sync_action(&mut self, phase: Option<f32>, singly: bool, bolt: Option<f32>) {
        self.loading_singly = singly;
        self.reload_duration = self.settings[if singly { Field::RoundLoadTime } else { Field::ReloadTime }];
        self.reload_remaining = (1. - phase.unwrap_or(1.)) * self.reload_duration;
        self.bolt_shot_interval = if bolt.is_some() { self.settings[Field::SingleInterval] } else { 0. };
        self.cooldown.start((1. - bolt.unwrap_or(1.)) * self.bolt_shot_interval);
    }

    pub fn cancel_reload(&mut self) {
        self.loading_singly = false;
        self.reload_remaining = 0.;
    }

    pub fn reload_progress(&self) -> Option<f32> {
        (self.reload_remaining > 0.0).then_some(1.0 - self.reload_remaining / self.reload_duration)
    }

    pub fn magazine_detached(&self) -> bool {
        !self.loading_singly && self.reload_progress()
            .is_some_and(|progress| (MAGAZINE_RELEASE..MAGAZINE_SEATED).contains(&progress))
    }

    pub fn magazine_insertion(&self) -> Option<f32> {
        self.reload_progress()
            .filter(|progress| (MAGAZINE_INSERT_START..MAGAZINE_SEATED).contains(progress))
            .map(|progress| {
                (progress - MAGAZINE_INSERT_START) / (MAGAZINE_SEATED - MAGAZINE_INSERT_START)
            })
    }

    pub fn fire(&mut self, aim: Vec2) -> Option<Vec2> {
        let mode = self.fire_control.mode()?;
        if !self.cooldown.ready() || self.rounds == 0 {
            return None;
        }
        if self.loading_singly {
            self.cancel_reload();
        }
        if self.reload_remaining > 0.0 {
            return None;
        }
        let shot = random_direction(aim, self.spread_angle() * 0.5);
        self.rounds -= 1;
        self.aim.fired(self.settings);
        let interval = self.fire_control.after_shot(mode, self.settings, self.rounds);
        self.cooldown.start(interval);
        if self.group == "snipers" {
            self.bolt_shot_interval = interval;
        }
        self.recoil = Some(Recoil::new(aim));
        Some(shot)
    }

    pub fn pose(&self, mut pose: HeldPose, facing_left: bool) -> HeldPose {
        let side = if facing_left { -1.0 } else { 1.0 };
        pose = shouldered_pose(pose, facing_left, self.aim.pose_progress());
        if let Some(recoil) = &self.recoil {
            let strength = (1.0 - recoil.elapsed / GUN_RECOVERY).max(0.0).powi(2);
            pose.offset -= (recoil.direction * 2.0 + Vec2::Y * 0.4)
                * self.settings[Field::Recoil]
                * self.recoil_mult
                * strength;
        }
        if let Some(pull) = self.bolt_pull() {
            pose.offset -= pose.direction * pull * 2.8;
            pose.direction = pose.direction.rotate(Vec2::from_angle(side * pull * 0.14));
        }
        if let Some(progress) = self.reload_progress() {
            let tuck = (progress / 0.18)
                .min((1.0 - progress) / 0.22)
                .clamp(0.0, 1.0);
            if matches!(self.group, "pistols" | "snipers" | "smgs") {
                let pistol = self.group == "pistols";
                let pulse = (progress * std::f32::consts::PI).sin();
                let angle: f32 = if pistol {
                    -0.85
                } else if self.group == "smgs" {
                    -0.49 + 0.12 * ((progress - 0.55) / 0.2).clamp(0., 1.)
                } else if self.loading_singly {
                    -0.10
                } else {
                    -0.42
                };
                let presented = vec2(side * angle.cos(), angle.sin());
                let turn = pose
                    .direction
                    .perp_dot(presented)
                    .atan2(pose.direction.dot(presented));
                pose.direction = pose.direction.rotate(Vec2::from_angle(turn * tuck));
                let offset = if pistol {
                    vec2(14. * side, -3.)
                } else if self.group == "smgs" {
                    vec2(10. * side, -2.)
                } else {
                    vec2(12. * side, 1.)
                };
                pose.offset = pose.offset.lerp(offset, tuck);
                pose.offset.y += if self.loading_singly {
                    pulse * 2.5
                } else {
                    -3. * (1. - ((progress - 0.76) / 0.13).abs()).max(0.)
                };
            } else {
                let seat = (1. - ((progress - 0.78) / 0.11).abs()).max(0.);
                pose.offset +=
                    (Vec2::Y * 3. - pose.direction * 6.) * tuck + pose.direction * seat * 2.;
                pose.direction = pose.direction.rotate(Vec2::from_angle(-side * 0.66 * tuck));
            }
        }
        pose
    }
}

pub fn shouldered_pose(mut pose: HeldPose, facing_left: bool, aim_pose: f32) -> HeldPose {
    let side = if facing_left { -1.0 } else { 1.0 };
    let upward_aim = (-pose.direction.y).max(0.0);
    let ready = pose.offset + vec2(3.0 * side, 0.0);
    let shoulder = pose.offset + vec2((-2.0 + 3.0 * upward_aim) * side, -1.0 + 5.0 * upward_aim);
    pose.offset = ready.lerp(shoulder, aim_pose);
    pose
}

/// Move the presentation away from the face only while the action is open.
/// Both ends are zero so raising, interrupting and resuming fire keep the
/// original sight line. This offset never enters the ballistic calculation.
pub fn reload_offset(kind: WeaponKind, left: bool, progress: f32) -> Vec2 {
    let sign = if left { -1. } else { 1. };
    let t = (progress / MAGAZINE_RELEASE).min((1. - progress) / 0.21).clamp(0., 1.);
    let distance = match kind {
        WeaponKind::S686 => vec2(5.5, 3.5),
        WeaponKind::Groza => vec2(5., 2.75),
        WeaponKind::Pistol => vec2(0., 1.5),
        _ => vec2(3.25, 2.5),
    };
    distance * vec2(sign, 1.) * (t * t * (3. - 2. * t))
}

pub fn break_action(origin: Vec2, pose: HeldPose, left: bool, progress: f32) -> (Vec2, Vec2) {
    let sign = if left { -1. } else { 1. };
    let down = pose.direction.perp() * sign;
    // Source hinge (14,7), grip (10,5.5). Keep the original grip pose.
    let pin = origin + pose.offset + (pose.direction * 4. + down * 1.5) * WEAPON_SCALE;
    let t = ((progress - 0.05) / 0.19).min((0.91 - progress) / 0.19).clamp(0., 1.);
    let angle = sign * 0.93 * t * t * (3. - 2. * t);
    (pin, pose.direction.rotate(Vec2::from_angle(angle)))
}

pub fn magazine_pose(
    art: (Rect, Vec2),
    origin: Vec2,
    pose: HeldPose,
    facing_left: bool,
    slide: f32,
) -> (Vec2, f32) {
    let pivot = origin + pose.offset;
    let aim = pose.direction;
    let side = vec2(-aim.y, aim.x) * if facing_left { -1.0 } else { 1.0 };
    let (region, grip) = art;
    let local = region.center() - grip;
    let center = pivot + (aim * local.x + side * (local.y + slide)) * WEAPON_SCALE;
    let rotation = if facing_left { -aim } else { aim };
    (center, rotation.y.atan2(rotation.x))
}

// Coordinates measured at the outermost opaque column of each native sprite.
// The fitted four-pixel muzzle parts start at the mount and end at their right edge.
pub fn bore(kind: WeaponKind, kit: crate::attachments::WeaponAttachments) -> Vec2 {
    use WeaponKind::*;
    use crate::attachments::{AttachmentSlot, AttachmentKind::*};
    let (grip, tip, mount, scale) = match kind {
        Carbine => (GRIP, vec2(26., 4.), vec2(25., 2.), WEAPON_SCALE),
        Rifle => (vec2(12., 5.5), vec2(37., 3.5), vec2(36., 1.), WEAPON_SCALE),
        Shotgun => (
            crate::shotgun::GRIP,
            vec2(39., 2.5),
            vec2(38., 0.),
            crate::shotgun::SPRITE_SCALE,
        ),
        Crossbow => (vec2(6.5, 5.5), vec2(19., 6.), vec2(18., 4.), WEAPON_SCALE),
        Pistol | Catalog2 | Frost | S686 | S12K | Akm | M16A4 | Groza | Pp19Bizon | Mp5
        | Mini14 | Slr | Mk14 => {
            let (tip, mount) = match kind {
                Pistol => (vec2(16., 2.5), vec2(15., 1.)),
                Catalog2 => (vec2(20., 4.), vec2(19., 2.)),
                Frost => (vec2(44., 4.), vec2(43., 2.)),
                S686 => (vec2(34., 4.5), vec2(33., 2.)),
                S12K => (vec2(33., 3.5), vec2(32., 1.)),
                Akm => (vec2(32., 4.), vec2(31., 2.)),
                M16A4 => (vec2(32., 5.), vec2(31., 3.)),
                Groza => (vec2(31., 6.), vec2(30., 4.)),
                Pp19Bizon => (vec2(27., 3.5), vec2(26., 2.)),
                Mp5 => (vec2(26., 4.), vec2(25., 2.)),
                Mini14 => (vec2(34., 3.5), vec2(33., 2.)),
                Slr => (vec2(37., 3.5), vec2(36., 2.)),
                Mk14 => (vec2(38., 3.), vec2(37., 1.)),
                _ => unreachable!(),
            };
            (
                crate::weapon::FIREARMS[kind.asset_index().unwrap()].grip(),
                tip,
                mount,
                WEAPON_SCALE,
            )
        }
        _ => return Vec2::ZERO,
    };
    let tip = match kit.get(AttachmentSlot::Muzzle) {
        Some(FlashHider) => mount + vec2(5., 2.),
        Some(Choke) => mount + vec2(4., 2.),
        Some(Suppressor) => mount + vec2(11., 2.),
        Some(MuzzleBrake) => mount + vec2(8., 2.),
        _ => tip,
    };
    (tip - grip) * scale
}

// Project the grip along the barrel. Cancel only the transverse offset, so
// rotating through vertical mirrors the hands without moving the sight line.
pub fn aligned_grip(
    anchor: Vec2,
    skin: crate::hero::HeroSkin,
    left: bool,
    kind: WeaponKind,
    kit: crate::attachments::WeaponAttachments,
    pose: HeldPose,
) -> Vec2 {
    let hand = skin.grip_offset(left);
    let tip = bore(kind, kit);
    if tip == Vec2::ZERO {
        return anchor + hand;
    }
    let side = pose.direction.perp() * if left { -1. } else { 1. };
    anchor + hand - side * ((hand + pose.offset).dot(side) + tip.y)
}

pub struct ShotOrigin {
    pub intensity: f32,
    pub suppressed: bool,
    pub muzzle: Vec2,
    pub aim: Vec2,
    pub(crate) ejection_port: Vec2,
    pub(crate) ejection_side: Vec2,
    ground_y: f32,
}

impl ShotOrigin {
    pub fn with_flash(mut self, intensity: f32) -> Self {
        self.intensity = self.intensity * intensity;
        self
    }

    pub fn with_attachments(
        mut self,
        kind: WeaponKind,
        kit: crate::attachments::WeaponAttachments,
    ) -> Self {
        let ext = kit.muzzle_extension_px();
        if ext > 0.0 {
            let scale = if kind == WeaponKind::Shotgun {
                crate::shotgun::SPRITE_SCALE
            } else {
                WEAPON_SCALE
            };
            self.muzzle += self.aim * (ext * scale);
        }
        self.suppressed = kit.is_suppressed();
        self.intensity = kit.effects().flash();
        self
    }

    pub fn new(origin: Vec2, pose: HeldPose, facing_left: bool, height: f32) -> Self {
        let pivot = origin + pose.offset;
        let aim = pose.direction;
        let side = vec2(-aim.y, aim.x) * if facing_left { -1.0 } else { 1.0 };
        // Offsets are measured in the native sprite from the grip to the barrel and receiver.
        Self {
            intensity: 1.,
            suppressed: false,
            muzzle: {
                let tip = bore(WeaponKind::Carbine, Default::default());
                pivot + aim * tip.x + side * tip.y
            },
            ejection_port: pivot + (aim * 6.0 - side * 3.0) * WEAPON_SCALE,
            ejection_side: -side,
            ground_y: origin.y + height,
            aim,
        }
    }

    pub fn for_weapon(
        kind: WeaponKind,
        origin: Vec2,
        pose: HeldPose,
        facing_left: bool,
        height: f32,
    ) -> Self {
        Self::fitted(kind, origin, pose, facing_left, height, Default::default())
    }

    pub fn fitted(
        kind: WeaponKind,
        origin: Vec2,
        pose: HeldPose,
        facing_left: bool,
        height: f32,
        kit: crate::attachments::WeaponAttachments,
    ) -> Self {
        let mut shot = Self::new(origin, pose, facing_left, height);
        let tip = bore(kind, kit);
        shot.muzzle = origin + pose.offset + shot.aim * tip.x - shot.ejection_side * tip.y;
        shot.suppressed = kit.is_suppressed();
        shot.intensity = kit.effects().flash();
        shot
    }
}

pub struct ShotFlash {
    pub intensity: f32,
    pub muzzle: Vec2,
    pub aim: Vec2,
    pub age: f32,
}

pub struct Smoke {
    pub pos: Vec2,
    pub age: f32,
    velocity: Vec2,
}

pub struct LoosePart {
    pub magazine_kind: Option<WeaponKind>,
    pub magazine_plate: Option<crate::attachments::AttachmentKind>,
    pub magazine_left: bool,
    pub ground: Vec2,
    pub height: f32,
    pub angle: f32,
    pub life: f32,
    velocity: Vec2,
    vertical_speed: f32,
    spin: f32,
}

#[derive(Clone, Copy)]
pub enum CarbineSound {
    BoltOpen,
    BoltClose,
    Shot,
    SuppressedShot,
    ReloadStart,
    MagazineRelease,
    MagazineInsert,
    MagazineSeat,
    CasingImpact { pos: Vec2, speed: f32 },
    MagazineImpact { pos: Vec2, speed: f32 },
}

#[derive(Default)]
pub struct CarbineEffects {
    pub shots: Vec<ShotFlash>,
    pub smoke: Vec<Smoke>,
    pub casings: Vec<LoosePart>,
    pub magazines: Vec<LoosePart>,
    pub sounds: Vec<CarbineSound>,
}

impl CarbineEffects {
    pub fn spawn(&mut self, origin: ShotOrigin) {
        self.sounds.push(if origin.suppressed {
            CarbineSound::SuppressedShot
        } else {
            CarbineSound::Shot
        });
        self.spawn_shot_visuals(origin);
    }
    pub fn spawn_shot_visuals(&mut self, origin: ShotOrigin) {
        self.spawn_muzzle(&origin);
        // Keep the sprite at the ejection port while projecting its floor position to feet level.
        let height = (origin.ground_y - origin.ejection_port.y).max(1.0);
        let eject = origin.ejection_side * rand::gen_range(29.0, 42.0) - origin.aim * 12.0;
        self.casings.push(LoosePart {
            magazine_kind: None,
            magazine_plate: None,
            magazine_left: false,
            ground: origin.ejection_port + Vec2::Y * height,
            height,
            angle: origin.aim.y.atan2(origin.aim.x),
            life: CASING_TIME,
            velocity: vec2(eject.x, 15.0 + eject.y * 0.24),
            vertical_speed: rand::gen_range(24.0, 36.0),
            spin: rand::gen_range(8.0, 14.0),
        });
    }

    pub fn spawn_muzzle(&mut self, origin: &ShotOrigin) {
        self.flash_only(origin);
        self.spawn_smoke(origin);
    }
    pub fn flash_only(&mut self, origin: &ShotOrigin) {
        if origin.intensity <= 0.001 {
            return;
        }
        self.shots.push(ShotFlash {
            intensity: origin.intensity,
            muzzle: origin.muzzle,
            aim: origin.aim,
            age: 0.0,
        });
    }
    fn spawn_smoke(&mut self, origin: &ShotOrigin) {
        for index in 0..3 {
            let scatter = (index as f32 - 1.0) * 8.0 + rand::gen_range(-3.0, 3.0);
            self.smoke.push(Smoke {
                pos: origin.muzzle + origin.aim * (2.0 + index as f32),
                age: index as f32 * 0.025,
                velocity: origin.aim * rand::gen_range(14.0, 26.0) + origin.ejection_side * scatter
                    - Vec2::Y * 13.0,
            });
        }
    }

    pub fn drop_magazine(
        &mut self,
        kind: WeaponKind,
        kit: crate::attachments::WeaponAttachments,
        origin: Vec2,
        pose: HeldPose,
        facing_left: bool,
        height: f32,
    ) {
        self.sounds.push(CarbineSound::MagazineRelease);
        self.drop_magazine_visuals(kind, kit, origin, pose, facing_left, height);
    }
    pub fn drop_magazine_visuals(
        &mut self,
        kind: WeaponKind,
        kit: crate::attachments::WeaponAttachments,
        origin: Vec2,
        pose: HeldPose,
        facing_left: bool,
        height: f32,
    ) {
        let aim = pose.direction;
        let side = vec2(-aim.y, aim.x) * if facing_left { -1.0 } else { 1.0 };
        let origin = origin + reload_offset(kind, facing_left, MAGAZINE_RELEASE);
        let (center, angle) = if kind == WeaponKind::S686 {
            let (pin, axis) = break_action(origin, pose, facing_left, MAGAZINE_RELEASE);
            (pin - axis.perp() * if facing_left { -4. } else { 4. }, axis.y.atan2(axis.x))
        } else if let Some(art) = kind.magazine_art() {
            magazine_pose(art, origin, pose, facing_left, 0.0)
        } else {
            let pistol = kind
                .asset_index()
                .is_some_and(|i| crate::weapon::FIREARMS[i].group == "pistols");
            let center = origin
                + pose.offset
                + aim * (if pistol { 0. } else { 4. })
                + side * (if pistol { 5. } else { 4.5 });
            (center, side.y.atan2(side.x))
        };
        let height = (origin.y + height - center.y).max(1.0);
        let drift = side * 24.0 - aim * 7.0;
        self.magazines.push(LoosePart {
            magazine_kind: Some(kind),
            magazine_plate: kit.get(crate::attachments::AttachmentSlot::Magazine),
            magazine_left: facing_left,
            ground: center + Vec2::Y * height,
            height,
            angle,
            life: MAGAZINE_TIME,
            velocity: vec2(drift.x, 10.0 + drift.y * 0.24),
            vertical_speed: -12.0,
            spin: if facing_left { -6.0 } else { 6.0 },
        });
    }

    pub fn advance(&mut self, map: Map, dt: f32) {
        for shot in &mut self.shots {
            shot.age += dt;
        }
        self.shots.retain(|shot| shot.age < TRACE_TIME);
        for smoke in &mut self.smoke {
            smoke.age += dt;
            smoke.pos += smoke.velocity * dt;
            smoke.velocity *= (1.0 - dt * 2.4).max(0.0);
        }
        self.smoke.retain(|smoke| smoke.age < SMOKE_TIME);
        for casing in &mut self.casings {
            if let Some(speed) = casing.advance(map, dt) {
                self.sounds.push(CarbineSound::CasingImpact {
                    pos: casing.ground,
                    speed,
                });
            }
        }
        for magazine in &mut self.magazines {
            if let Some(speed) = magazine.advance(map, dt) {
                self.sounds.push(CarbineSound::MagazineImpact {
                    pos: magazine.ground,
                    speed,
                });
            }
        }
        self.casings.retain(|casing| casing.life > 0.0);
        self.magazines.retain(|magazine| magazine.life > 0.0);
    }
}

impl LoosePart {
    fn advance(&mut self, map: Map, dt: f32) -> Option<f32> {
        self.life -= dt;
        if self.height == 0.0 && self.vertical_speed == 0.0 {
            return None;
        }
        self.ground = map.move_body(self.ground, self.velocity * dt, 1.0, self.height);
        self.height += self.vertical_speed * dt;
        self.vertical_speed -= 230.0 * dt;
        self.angle += self.spin * dt;
        if self.height <= 0.0 {
            self.height = 0.0;
            let impact_speed = -self.vertical_speed;
            self.vertical_speed = if self.vertical_speed < -32.0 {
                -self.vertical_speed * 0.25
            } else {
                0.0
            };
            self.velocity *= 0.45;
            self.spin *= 0.55;
            return Some(impact_speed);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aiming_tucks_the_rifle_in_and_keeps_upward_aim_below_the_head() {
        let mut gun = Carbine::default();
        let idle = HeldPose {
            offset: vec2(8.0, 0.0),
            direction: Vec2::X,
        };
        let ready = gun.pose(idle, false);
        gun.aim
            .advance(AIM_POSE_TIME * 0.5, true, false, AIM_POSE_TIME);
        let raising = gun.pose(idle, false);
        gun.aim
            .advance(AIM_POSE_TIME * 0.5, true, false, AIM_POSE_TIME);
        let aimed = gun.pose(idle, false);
        assert!(aimed.offset.y < raising.offset.y && raising.offset.y < ready.offset.y);
        assert!(aimed.offset.x < raising.offset.x && raising.offset.x < ready.offset.x);
        assert_eq!(aimed.direction, idle.direction);

        let north = gun.pose(
            HeldPose {
                direction: -Vec2::Y,
                ..idle
            },
            false,
        );
        let shot = ShotOrigin::new(vec2(0.0, -10.0), north, false, 10.0);
        assert!(north.offset.x > aimed.offset.x);
        assert!(shot.muzzle.y > -33.0);

        gun.aim.advance(AIM_POSE_TIME, false, false, AIM_POSE_TIME);
        assert_eq!(gun.pose(idle, false).offset, ready.offset);
    }

    #[test]
    fn distance_falloff_keeps_full_close_damage_and_a_nonzero_floor() {
        let curve = GunSettings::defaults(Gun::Carbine).curve;
        assert_eq!(curve.sample(0.), 1.);
        assert!(curve.sample(0.5) < 0.8);
        assert_eq!(curve.sample(1.), 0.14);
    }

    #[test]
    fn weapon_kicks_before_the_player_and_recovers_between_shots() {
        let mut gun = Carbine::default();
        assert!(gun.fire(Vec2::X).is_some());
        let pose = gun.pose(
            HeldPose {
                offset: Vec2::ZERO,
                direction: Vec2::X,
            },
            false,
        );
        assert!(pose.offset.x < 0.0);
        assert_eq!(gun.advance(1.0 / 60.0).recoil, Vec2::ZERO);
        assert!(gun.fire(Vec2::X).is_none());
        assert_eq!(gun.advance(1.0 / 60.0).recoil, Vec2::ZERO);
        let mut displacement = gun.advance(1.0 / 60.0).recoil;
        assert!(displacement.x < 0.0);
        for _ in 0..8 {
            displacement += gun.advance(1.0 / 60.0).recoil;
        }
        assert!(displacement.distance(vec2(-BODY_DISPLACEMENT, 0.0)) < 0.0001);
        assert!(gun.fire(Vec2::X).is_some());
    }

    #[test]
    fn each_stance_uses_its_own_spread_range() {
        for (moved, running, aiming, min, max) in [
            (false, false, false, 1.0_f32, 1.3_f32),
            (true, false, false, 1.25, 1.6),
            (true, true, false, 1.5, 2.0),
            (false, false, true, 0.2, 0.5),
            (true, true, true, 0.7, 1.2),
        ] {
            let mut gun = Carbine::default();
            gun.aim.set_movement(moved, running);
            gun.aim.advance(AIM_POSE_TIME, aiming, false, AIM_POSE_TIME);
            assert_eq!(
                gun.spread_angle(),
                (min * gun.settings[Field::Offset]).to_radians() * 2.0
            );
            for _ in 0..12 {
                let half_angle = gun.spread_angle() * 0.5;
                let shot = gun.fire(Vec2::X).unwrap();
                assert!(shot.y.atan2(shot.x).abs() <= half_angle + f32::EPSILON);
                if half_angle == 0.0 {
                    assert_eq!(shot, Vec2::X);
                }
                assert!(gun.spread_angle() >= half_angle * 2.0);
                let dt = gun.settings[Field::AutoInterval];
                gun.aim.advance(dt, aiming, false, AIM_POSE_TIME);
                gun.advance(dt);
            }
            assert_eq!(
                gun.spread_angle(),
                (max * gun.settings[Field::Offset]).to_radians() * 2.0
            );
            gun.aim.advance(2.0, aiming, false, AIM_POSE_TIME);
            gun.advance(2.0);
            assert_eq!(
                gun.spread_angle(),
                (min * gun.settings[Field::Offset]).to_radians() * 2.0
            );
        }
    }

    #[test]
    fn empty_magazine_requires_a_completed_reload() {
        let mut gun = Carbine::default();
        for _ in 0..MAGAZINE_CAPACITY {
            assert!(gun.fire(Vec2::X).is_some());
            gun.advance(gun.settings[Field::AutoInterval]);
        }
        assert_eq!(gun.rounds(), 0);
        assert!(gun.fire(Vec2::X).is_none());
        gun.start_reload();
        assert!(gun.advance(RELOAD_TIME * 0.5).magazine_released);
        assert!(gun.magazine_detached());
        gun.start_reload();
        assert!(gun.fire(Vec2::X).is_none());
        assert!(!gun.advance(RELOAD_TIME * 0.15).magazine_released);
        assert!(gun.magazine_insertion().is_some());
        assert!(!gun.advance(RELOAD_TIME * 0.36).magazine_released);
        assert_eq!(gun.rounds(), MAGAZINE_CAPACITY);
        assert_eq!(gun.reload_progress(), None);
        assert!(gun.fire(Vec2::X).is_some());
    }

    #[test]
    fn casing_leaves_the_receiver_and_hits_the_floor_near_the_feet() {
        let feet = vec2(240.0, 149.0);
        for (aim, facing_left, grip_height) in [(Vec2::X, false, 10.0), (-Vec2::X, true, 28.0)] {
            let mut effects = CarbineEffects::default();
            let origin = ShotOrigin::new(
                feet - Vec2::Y * grip_height,
                HeldPose {
                    offset: Vec2::ZERO,
                    direction: aim,
                },
                facing_left,
                grip_height,
            );
            let port = origin.ejection_port;
            effects.spawn(origin);
            let casing = &effects.casings[0];
            assert_eq!(casing.ground - Vec2::Y * casing.height, port);
            assert_eq!(casing.ground.y, feet.y);
            assert!(matches!(effects.sounds.as_slice(), [CarbineSound::Shot]));
            effects.sounds.clear();

            for _ in 0..90 {
                effects.advance(Map::Combat, 1.0 / 60.0);
            }
            let end = effects.casings[0].ground;
            assert!(end.y > feet.y && end.distance(feet) < 25.0);
            assert_eq!(effects.casings[0].height, 0.0);
            assert!(
                matches!(effects.sounds.first(), Some(CarbineSound::CasingImpact { speed, .. }) if *speed > 32.0)
            );
            assert!(
                matches!(effects.sounds.last(), Some(CarbineSound::CasingImpact { pos, .. }) if *pos == end)
            );
            effects.sounds.clear();
            effects.advance(Map::Combat, 1.0 / 60.0);
            assert_eq!(effects.casings[0].ground, end);
            assert!(effects.sounds.is_empty());
            assert!(effects.shots.is_empty() && effects.smoke.is_empty());
        }
    }
}

#[test]
fn gun_lab_recovery_load() {
    use crate::gun_settings::Gun;
    let mut s = GunSettings::factory(Gun::Carbine);
    let sample = |s: GunSettings| {
        let mut g = Carbine::new(s, None, None);
        g.trigger_shot_visual(Vec2::X);
        g.advance(0.04);
        g.recoil.map_or(1., |r| r.elapsed)
    };
    let base = sample(s);
    s.set(Field::Recovery, 2.);
    let fast = sample(s);
    s.set(Field::RecoveryDelay, 0.05);
    let held = sample(s);
    assert_eq!([base, fast, held], [0.04, 0.08, 0.]);
    s.set(Field::Capacity, 7.);
    s.set(Field::ReloadTime, 0.4);
    s.set(Field::RoundLoadTime, 0.15);
    for (kind, rounds, duration) in [
        ("rifles", 2, 0.4),
        ("snipers", 2, 0.15),
        ("snipers", 0, 0.4),
    ] {
        let mut g = Carbine::new(s, Some(20), Some(rounds));
        g.group = kind;
        assert!(g.start_reload());
        g.advance(duration - 0.01);
        assert_eq!(g.rounds(), rounds);
        g.advance(0.011);
        assert_eq!(g.rounds(), if duration == 0.15 { 3 } else { 7 });
    }
    let mut sg = crate::shotgun::Shotgun::new(s, Some(10), Some(1));
    sg.start_reload();
    sg.advance(0.39);
    assert_eq!(sg.rounds, 1);
    sg.advance(0.02);
    assert_eq!(sg.rounds, 2);
    let mut cb = crate::crossbow::Crossbow::new(s, Some(10), Some(0));
    assert!(cb.begin_reload());
    cb.advance(0.39, Vec2::X, false, false, false);
    assert_eq!(cb.rounds, 0);
    cb.advance(0.02, Vec2::X, false, false, false);
    assert_eq!(cb.rounds, 7);
    println!(
        "recovery @40ms {base} -> {fast}, 50ms delay -> {held}; reload 0.4, sniper top-up 0.15"
    );
}
