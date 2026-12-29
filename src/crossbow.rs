use crate::gun_settings::ShotClock;
use crate::carbine::shouldered_pose;
use crate::gun_settings::{Aim, Field, FireControl, FireMode, Gun, GunSettings, random_direction};
use crate::weapon::HeldPose;
use crate::sim_math::*;

pub const MUZZLE_OFFSET: f32 = 13.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrossbowSound {
    Fire,
    Draw,
    Latch,
    DryFire,
}

pub struct Crossbow {
    pub settings: GunSettings,
    pub(crate) bare: Option<GunSettings>,
    pub aim: Aim,
    pub rounds: u8,
    pub fire_control: FireControl,
    pub reserve: Option<u16>,
    cooldown: ShotClock,
    reload_elapsed: Option<f32>,
    draw_cued: bool,
    pub fire_anim: f32,
    recoil_offset: f32,
    recoil_hold: f32,
    pub recoil_mult: f32,
    pub spread_mult: f32,
    pub reload_mult: f32,
    pub extra_rounds: u8,
}

impl Default for Crossbow {
    fn default() -> Self {
        Self::fresh(GunSettings::defaults(Gun::Crossbow))
    }
}

impl Crossbow {
    pub fn new(settings: GunSettings, reserve: Option<u16>, rounds: Option<u8>) -> Self {
        let cap = settings.capacity().max(1);
        Self {
            settings,
            aim: Aim::default(),
            rounds: rounds.unwrap_or(cap).min(cap),
            fire_control: FireControl::new(FireMode::Single, settings),
            reserve,
            cooldown: ShotClock::default(),
            reload_elapsed: None,
            draw_cued: false,
            fire_anim: 0.0,
            recoil_offset: 0.0,
            recoil_hold: 0.,
            recoil_mult: 1.0,
            spread_mult: 1.0,
            reload_mult: 1.0,
            extra_rounds: 0,
            bare: None,
        }
    }

    pub fn fresh(settings: GunSettings) -> Self {
        Self::new(settings, None, None)
    }

    pub fn from_saved(settings: GunSettings, ammo: Option<u8>, reserve: Option<u16>) -> Self {
        Self::new(settings, reserve, ammo)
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
        self.settings.capacity().max(1).saturating_add(self.extra_rounds)
    }

    pub fn apply_settings(&mut self, settings: GunSettings) {
        let cap = settings.capacity().max(1).saturating_add(self.extra_rounds);
        let excess = self.rounds.saturating_sub(cap);
        self.rounds -= excess;
        if let Some(reserve) = &mut self.reserve {
            *reserve += u16::from(excess);
        }
        self.bare = None;
        self.settings = settings;
        self.fire_control.reconcile(settings);
    }

    pub fn ammo_in_rail(&self) -> u8 {
        self.rounds
    }

    #[cfg(test)]
    pub fn is_reloading(&self) -> bool {
        self.reload_elapsed.is_some()
    }

    pub fn reload_progress(&self) -> Option<f32> {
        let dur = (self.settings[Field::ReloadTime] * self.reload_mult).max(0.05);
        self.reload_elapsed.map(|t| (t / dur).clamp(0.0, 1.0))
    }

    pub fn draw_pull_ratio(&self) -> f32 {
        if let Some(p) = self.reload_progress() {
            (p * 1.12).clamp(0.0, 1.0)
        } else if self.rounds > 0 {
            1.0
        } else {
            (self.fire_anim / 0.16).clamp(0.0, 1.0) * 0.18
        }
    }

    pub fn fire_vibration(&self) -> f32 {
        (self.fire_anim / 0.18).clamp(0.0, 1.0)
    }

    pub fn spread_angle(&self) -> f32 {
        self.aim.half_angle(self.settings) * 2.0 * self.spread_mult.clamp(0.4, 1.5)
    }

    pub fn pose(&self, mut pose: HeldPose, facing_left: bool) -> HeldPose {
        pose = shouldered_pose(pose, facing_left, self.aim.pose_progress());
        pose.offset -= pose.direction * self.recoil_offset;
        pose
    }

    pub(crate) fn trigger_shot_visual(&mut self) {
        self.aim.fired(self.settings);
        self.recoil_hold = self.settings[Field::RecoveryDelay];
        self.fire_anim = 0.18;
        self.recoil_offset = (1.4 + self.settings[Field::Recoil] * 0.55)
            * self.recoil_mult.clamp(0.4, 1.5);
    }

    pub fn holster(&mut self) {
        self.aim = Default::default();
        self.recoil_offset = 0.;
        self.fire_anim = 0.;
        self.reload_elapsed = None;
        self.draw_cued = false;
        self.fire_control.cancel_burst();
    }

    fn has_reserve(&self) -> bool {
        self.reserve.is_none_or(|r| r > 0)
    }

    #[cfg(feature = "client")]
    pub(crate) fn sync_reload(&mut self, phase: Option<f32>) {
        self.reload_elapsed = phase.map(|p| p * self.settings[Field::ReloadTime].max(0.05));
    }

    pub fn cancel_reload(&mut self) {
        self.reload_elapsed = None;
        self.draw_cued = false;
    }

    pub fn begin_reload(&mut self) -> bool {
        let cap = self.effective_capacity();
        if self.rounds >= cap || self.reload_elapsed.is_some() || !self.has_reserve() {
            return false;
        }
        self.reload_elapsed = Some(0.0);
        self.draw_cued = false;
        true
    }

    /// Returns `(fired_bolt_direction, sounds_emitted)`.
    pub fn advance(
        &mut self,
        dt: f32,
        aim_dir: Vec2,
        fire_held: bool,
        fire_pressed: bool,
        reload_pressed: bool,
    ) -> (Option<Vec2>, Vec<CrossbowSound>) {
        let mut sounds = Vec::new();
        self.cooldown.advance(dt);
        self.fire_anim = (self.fire_anim - dt).max(0.0);
        self.recoil_offset = (self.recoil_offset
            - (dt - self.recoil_hold).max(0.) * 16.0 * self.settings[Field::Recovery])
            .max(0.0);
        self.recoil_hold = (self.recoil_hold - dt).max(0.);

        if let Some(elapsed) = &mut self.reload_elapsed {
            if !self.draw_cued {
                self.draw_cued = true;
                sounds.push(CrossbowSound::Draw);
            }
            *elapsed += dt;
            let reload_time = (self.settings[Field::ReloadTime] * self.reload_mult).max(0.05);
            if *elapsed >= reload_time {
                self.reload_elapsed = None;
                let cap = self.effective_capacity();
                let space = cap.saturating_sub(self.rounds);
                let loaded = self
                    .reserve
                    .map_or(space, |r| r.min(u16::from(space)) as u8);
                if loaded > 0 {
                    self.rounds += loaded;
                    if let Some(r) = &mut self.reserve {
                        *r = r.saturating_sub(u16::from(loaded));
                    }
                    sounds.push(CrossbowSound::Latch);
                }
            }
            return (None, sounds);
        }

        if reload_pressed && self.rounds < self.effective_capacity() {
            if self.begin_reload() {
                self.draw_cued = true;
                sounds.push(CrossbowSound::Draw);
            }
            return (None, sounds);
        }

        let wants = self.fire_control.wants_shot(fire_held, fire_pressed);
        if wants {
            if self.rounds > 0 {
                if let Some(mode) = self.fire_control.mode()
                    && self.cooldown.ready()
                {
                    self.rounds -= 1;
                    self.trigger_shot_visual();
                    let interval = self.fire_control.after_shot(mode, self.settings, self.rounds);
                    self.cooldown.start(interval);
                    let half = self.aim.half_angle(self.settings) * self.spread_mult.clamp(0.4, 1.5);
                    let dir = random_direction(aim_dir.normalize_or_zero(), half);
                    sounds.push(CrossbowSound::Fire);
                    return (Some(dir), sounds);
                }
            } else if fire_pressed {
                if self.has_reserve() {
                    if self.begin_reload() {
                        self.draw_cued = true;
                        sounds.push(CrossbowSound::Draw);
                    }
                } else {
                    sounds.push(CrossbowSound::DryFire);
                }
            }
        }

        (None, sounds)
    }
}

#[cfg(feature = "client")]
pub fn build_crossbow_sprite_image() -> macroquad::texture::Image {
    use macroquad::prelude::{Color, Image};
    let mut img = Image::gen_image_color(20, 12, Color::new(0.0, 0.0, 0.0, 0.0));
    let outline = Color::from_rgba(14, 16, 22, 255);
    let wood_dark = Color::from_rgba(92, 54, 34, 255);
    let wood_mid = Color::from_rgba(138, 84, 52, 255);
    let steel_dark = Color::from_rgba(52, 58, 68, 255);
    let steel_mid = Color::from_rgba(98, 108, 124, 255);
    let steel_lit = Color::from_rgba(154, 168, 188, 255);
    let limb_dark = Color::from_rgba(38, 44, 54, 255);
    let limb_lit = Color::from_rgba(74, 86, 104, 255);
    let accent = Color::from_rgba(96, 198, 224, 255);

    let set = |im: &mut Image, x: u16, y: u16, c: Color| {
        if x < 20 && y < 12 {
            im.set_pixel(u32::from(x), u32::from(y), c);
        }
    };

    // Stock & pistol grip + flight rail (rows 4..=7 centered around y=5.5)
    for x in 1..6 {
        set(&mut img, x, 5, wood_mid);
        set(&mut img, x, 6, wood_dark);
    }
    set(&mut img, 1, 4, wood_dark);
    set(&mut img, 2, 4, wood_mid);
    set(&mut img, 4, 7, wood_dark);
    set(&mut img, 5, 7, wood_dark);

    // Receiver latch box & trigger assembly
    for x in 6..15 {
        set(&mut img, x, 5, steel_mid);
        set(&mut img, x, 6, steel_dark);
    }
    for x in 8..16 {
        set(&mut img, x, 4, steel_lit);
    }
    // Scope rail / latch accent dot
    set(&mut img, 7, 4, accent);
    set(&mut img, 8, 4, accent);
    set(&mut img, 7, 7, steel_dark);

    // Swept recurve prod limbs (top y=1..4, bottom y=7..10)
    for &(y_arm, y_mid) in &[(3u16, 4u16), (8u16, 7u16)] {
        set(&mut img, 13, y_mid, limb_lit);
        set(&mut img, 14, y_mid, limb_dark);
        set(&mut img, 12, y_arm, limb_lit);
        set(&mut img, 13, y_arm, limb_dark);
    }
    set(&mut img, 11, 2, limb_lit);
    set(&mut img, 12, 2, limb_dark);
    set(&mut img, 10, 1, steel_lit);
    set(&mut img, 11, 1, limb_dark);

    set(&mut img, 11, 9, limb_lit);
    set(&mut img, 12, 9, limb_dark);
    set(&mut img, 10, 10, steel_lit);
    set(&mut img, 11, 10, limb_dark);

    // Front foot stirrup
    for y in 4..=7 {
        set(&mut img, 17, y, steel_dark);
    }
    set(&mut img, 16, 4, steel_mid);
    set(&mut img, 16, 7, steel_mid);

    // Subtle 1px dark silhouette outline around opaque core
    let src = img.clone();
    for y in 0..12u16 {
        for x in 0..20u16 {
            if src.get_pixel(u32::from(x), u32::from(y)).a > 0.0 {
                continue;
            }
            let neighbors = [
                x.checked_sub(1).map(|nx| (nx, y)),
                (x + 1 < 20).then_some((x + 1, y)),
                y.checked_sub(1).map(|ny| (x, ny)),
                (y + 1 < 12).then_some((x, y + 1)),
            ];
            if neighbors.into_iter().flatten().any(|(nx, ny)| {
                src.get_pixel(u32::from(nx), u32::from(ny)).a > 0.0
            }) {
                img.set_pixel(u32::from(x), u32::from(y), outline);
            }
        }
    }

    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossbow_fires_bolt_then_reloads_and_consumes_reserve() {
        let settings = GunSettings::defaults(Gun::Crossbow);
        let mut cb = Crossbow::from_saved(settings, Some(1), Some(2));
        let (dir, sounds) = cb.advance(1.0 / 60.0, Vec2::X, true, true, false);
        assert!(dir.is_some());
        assert_eq!(sounds, vec![CrossbowSound::Fire]);
        assert_eq!(cb.rounds, 0);
        assert_eq!(cb.ammo_in_rail(), 0);

        let (dir2, sounds2) = cb.advance(1.0 / 60.0, Vec2::X, true, true, false);
        assert!(dir2.is_none());
        assert_eq!(sounds2, vec![CrossbowSound::Draw]);
        assert!(cb.is_reloading());

        let reload_t = settings[Field::ReloadTime];
        let (_, sounds3) = cb.advance(reload_t, Vec2::X, false, false, false);
        assert_eq!(sounds3, vec![CrossbowSound::Latch]);
        assert_eq!(cb.rounds, 1);
        assert_eq!(cb.reserve, Some(1));
    }

    #[cfg(feature = "client")]
    #[test]
    fn crossbow_pixel_sprite_has_clean_silhouette() {
        let img = build_crossbow_sprite_image();
        let opaque = img.get_image_data().iter().filter(|px| px[3] > 0).count();
        assert!(opaque > 55, "crossbow sprite too sparse: {opaque}");
        assert_eq!(img.get_pixel(6, 5).a, 1.0);
    }
}
