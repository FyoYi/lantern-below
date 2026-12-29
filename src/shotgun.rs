use crate::gun_settings::ShotClock;
use crate::carbine::shouldered_pose;
use crate::gun_settings::{Aim, Field, FireControl, FireMode, GunSettings, random_direction};
use crate::weapon::HeldPose;
use crate::sim_math::*;

pub const SPRITE_SCALE: f32 = 0.90;
pub const GRIP: Vec2 = Vec2::new(12.0, 5.5);
pub const MUZZLE: Vec2 = Vec2::new(38.5, 2.5);

enum Action {
    Ready,
    Cycling { elapsed: f64, duration: f32 },
    Loading { remaining: f32, duration: f32 },
}

pub enum Cue {
    Pump,
    ShellLoaded,
}

pub struct Shotgun {
    pub rounds: u8,
    pub reserve: Option<u16>,
    pub recoil_mult: f32,
    pub spread_mult: f32,
    pub reload_mult: f32,
    pub extra_rounds: u8,
    kick_age: f32,
    action: Action,
    cooldown: ShotClock,
    pub fire_control: FireControl,
    pub settings: GunSettings,
    pub(crate) bare: Option<GunSettings>,
    pub aim: Aim,
}

impl Shotgun {
    pub fn new(settings: GunSettings, reserve: Option<u16>, rounds: Option<u8>) -> Self {
        Self {
            rounds: rounds
                .unwrap_or(settings.capacity())
                .min(settings.capacity()),
            reserve,
            recoil_mult: 1.0,
            spread_mult: 1.0,
            reload_mult: 1.0,
            extra_rounds: 0,
            bare: None,
            kick_age: f32::INFINITY,
            action: Action::Ready,
            cooldown: ShotClock::default(),
            fire_control: FireControl::new(FireMode::Single, settings),
            settings,
            aim: Aim::default(),
        }
    }

    pub(crate) fn fit_kit(&mut self, kit: crate::attachments::WeaponAttachments) {
        let base = self.bare.take().unwrap_or(self.settings);
        self.settings = base;
        if kit.slots.iter().any(Option::is_some) {
            self.bare = Some(base);
            let mut fx = kit.effects();
            // Shotguns store the per-shell duration in ReloadTime.
            fx.reload_time = fx.round_load;
            self.settings = base.fitted(fx);
        }
        self.rounds = self.rounds.min(self.effective_capacity());
        if self.loading() && self.rounds == self.effective_capacity() {
            self.action = Action::Ready;
        }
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
        if self.loading() && self.rounds == cap {
            self.action = Action::Ready;
        }
        self.bare = None;
        self.settings = settings;
        self.fire_control.reconcile(settings);
    }

    pub fn advance(&mut self, dt: f32) -> Option<Cue> {
        self.cooldown.advance(dt);
        self.kick_age += dt;
        match self.action {
            Action::Cycling { elapsed, duration } => {
                let after = elapsed + f64::from(dt);
                let pump = (duration * 0.26).min(0.17);
                self.action = if (after as f32) < duration {
                    Action::Cycling {
                        elapsed: after,
                        duration,
                    }
                } else {
                    Action::Ready
                };
                ((elapsed as f32) < pump && after as f32 >= pump).then_some(Cue::Pump)
            }
            Action::Loading { remaining, .. } if dt >= remaining => {
                self.rounds += 1;
                if let Some(reserve) = &mut self.reserve {
                    *reserve -= 1;
                }
                self.action = if self.rounds < self.effective_capacity() && self.reserve != Some(0) {
                    self.load_shell(dt - remaining)
                } else {
                    Action::Ready
                };
                Some(Cue::ShellLoaded)
            }
            Action::Loading {
                remaining,
                duration,
            } => {
                self.action = Action::Loading {
                    remaining: remaining - dt,
                    duration,
                };
                None
            }
            Action::Ready => None,
        }
    }

    pub fn spread_angle(&self) -> f32 {
        self.aim.half_angle(self.settings) * 2.0 * self.spread_mult
    }

    #[cfg(feature = "client")]
    pub(crate) fn sync_reload(&mut self, phase: Option<f32>) {
        if let Some(p) = phase {
            self.action = self.load_shell(p * self.settings[Field::ReloadTime]);
        } else if self.loading() {
            self.action = Action::Ready;
        }
    }

    pub fn cancel_reload(&mut self) {
        if self.loading() {
            self.action = Action::Ready;
        }
    }

    pub fn start_reload(&mut self) {
        if self.rounds < self.effective_capacity()
            && self.reserve != Some(0)
            && matches!(self.action, Action::Ready)
        {
            self.action = self.load_shell(0.0);
        }
    }

    fn load_shell(&self, elapsed: f32) -> Action {
        let duration = (self.settings[Field::ReloadTime] * self.reload_mult).max(0.12);
        Action::Loading {
            remaining: (duration - elapsed).max(0.0),
            duration,
        }
    }

    pub fn reload_progress(&self) -> Option<f32> {
        match self.action {
            Action::Loading {
                remaining,
                duration,
            } => Some(1.0 - remaining / duration),
            _ => None,
        }
    }

    pub fn fire(&mut self, aim: Vec2) -> Option<Vec2> {
        let mode = self.fire_control.mode()?;
        if self.rounds == 0 || self.cycling() || !self.cooldown.ready() {
            return None;
        }
        let baseline = random_direction(aim, self.aim.half_angle(self.settings) * self.spread_mult);
        self.rounds -= 1;
        self.aim.fired(self.settings);
        self.kick_age = -self.settings[Field::RecoveryDelay];
        let interval = self
            .fire_control
            .after_shot(mode, self.settings, self.rounds);
        self.cooldown.start(interval);
        self.action = Action::Cycling {
            elapsed: 0.0,
            duration: interval.min(0.65),
        };
        Some(baseline)
    }

    pub fn cycling(&self) -> bool {
        matches!(self.action, Action::Cycling { .. })
    }

    pub fn loading(&self) -> bool {
        matches!(self.action, Action::Loading { .. })
    }

    pub fn set_rounds(&mut self, rounds: u8) {
        self.rounds = rounds.min(self.effective_capacity());
    }

    pub fn set_reserve(&mut self, reserve: Option<u16>) {
        self.reserve = reserve;
    }

    pub fn trigger_shot_visual(&mut self) {
        self.aim.fired(self.settings);
        self.kick_age = -self.settings[Field::RecoveryDelay];
        self.action = Action::Cycling {
            elapsed: 0.0,
            duration: 0.42,
        };
    }

    pub fn holster(&mut self) {
        self.kick_age = f32::INFINITY;
        self.fire_control.cancel_burst();
        self.aim = Aim::default();
        if matches!(self.action, Action::Loading { .. }) {
            self.action = Action::Ready;
        }
    }

    pub fn pose(&self, mut pose: HeldPose, facing_left: bool) -> HeldPose {
        let side = if facing_left { -1.0 } else { 1.0 };
        pose = shouldered_pose(pose, facing_left, self.aim.pose_progress());
        let kick = (1. - self.kick_age.max(0.) * self.settings[Field::Recovery] / 0.14).max(0.);
        pose.offset -=
            pose.direction * self.settings[Field::Recoil] * self.recoil_mult * (5. / 3.) * kick;
        match self.action {
            Action::Cycling { elapsed, .. } => {
                let elapsed = elapsed as f32;
                let pump = (1.0 - ((elapsed - 0.28) / 0.12).abs()).max(0.0);
                let recoil = self.settings[Field::Recoil] * self.recoil_mult;
                pose.offset -= pose.direction * recoil * ((2.0 / 3.0) * pump);
            }
            Action::Loading {
                remaining,
                duration,
            } => {
                let insert = ((1.0 - remaining / duration) * std::f32::consts::PI).sin();
                pose.offset += vec2(-(3.0 + 2.0 * insert) * side, 2.0 + insert);
                pose.direction = pose
                    .direction
                    .rotate(Vec2::from_angle(-side * (0.34 + 0.18 * insert)));
            }
            Action::Ready => {}
        }
        pose
    }
}
