#[cfg(test)]
use crate::weapon::WeaponKind;
use crate::weapon::{Attack, HeldPose, ThrowPower, WEAPON_SCALE};
use crate::weapon_settings::{MeleeField as Field, MeleeProfile, Module};
use crate::sim_math::*;

const THRUST_IMPACT: f32 = 0.11;
const THRUST_END: f32 = 0.34;
pub const LENGTH_SCALE: f32 = 1.15;
pub const TIP_FROM_GRIP: f32 = 20.5 * (WEAPON_SCALE * LENGTH_SCALE);
pub const TIP_RADIUS: f32 = 2.0;

#[derive(Default, Debug, serde::Serialize, serde::Deserialize, Clone, Copy)]
pub struct Spear {
    mode: Mode,
}

#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
enum Mode {
    #[default]
    Ready,
    Pressing(f32),
    Braced,
    Thrusting(f32),
    Charging(f32),
}

impl Spear {
    pub(crate) fn busy(&self) -> bool {
        !matches!(self.mode, Mode::Ready)
    }

    #[cfg(test)]
    pub fn advance(&mut self, dt: f32, held: bool, pressed: bool, charge: bool) -> Option<Attack> {
        self.advance_configured(
            dt,
            held,
            pressed,
            charge,
            MeleeProfile::defaults(WeaponKind::Spear),
        )
    }

    pub fn advance_configured(
        &mut self,
        dt: f32,
        held: bool,
        pressed: bool,
        charge: bool,
        profile: MeleeProfile,
    ) -> Option<Attack> {
        if let Some(attack) = self.advance_throw(dt, pressed, charge, profile, TIP_FROM_GRIP) {
            return attack;
        }
        let thrust = profile.enabled(Module::Thrust);
        let brace = profile.enabled(Module::Brace);
        let (mode, attack) = match self.mode {
            Mode::Ready if pressed && brace => (Mode::Pressing(dt), None),
            Mode::Ready if pressed && thrust => (Mode::Thrusting(0.0), None),
            Mode::Braced if !held => (Mode::Ready, None),
            Mode::Pressing(_) if !held => (
                if thrust {
                    Mode::Thrusting(0.0)
                } else {
                    Mode::Ready
                },
                None,
            ),
            Mode::Pressing(seconds) if seconds + dt >= profile.value(Field::Hold) => {
                (Mode::Braced, None)
            }
            Mode::Pressing(seconds) => (Mode::Pressing(seconds + dt), None),
            Mode::Thrusting(before) => {
                let elapsed = before + dt * 100.0 / profile.value(Field::ThrustTime);
                let hit = (before < THRUST_IMPACT && elapsed >= THRUST_IMPACT)
                    .then(|| Attack::Thrust(profile.thrust()));
                let mode = if elapsed >= THRUST_END {
                    Mode::Ready
                } else {
                    Mode::Thrusting(elapsed)
                };
                (mode, hit)
            }
            mode => (mode, None),
        };
        self.mode = mode;
        attack
    }

    pub fn advance_throw(
        &mut self,
        dt: f32,
        pressed: bool,
        charge: bool,
        profile: MeleeProfile,
        tip: f32,
    ) -> Option<Option<Attack>> {
        let charging = self.charge_fraction();
        if !profile.enabled(Module::Throw) || !(charge || pressed && charging.is_some()) {
            if charging.is_some() {
                self.mode = Mode::Ready;
            }
            return None;
        }
        let fraction = charging.unwrap_or(0.0);
        if pressed {
            self.mode = Mode::Ready;
            return Some(Some(Attack::Throw(configured_throw(
                profile, fraction, tip,
            ))));
        }
        self.mode = Mode::Charging((fraction + dt / profile.value(Field::Charge)).min(1.0));
        Some(None)
    }

    #[cfg(test)]
    pub fn braced_tip(&self, feet: Vec2, aim: Vec2) -> Option<Vec2> {
        self.is_braced().then_some(brace_tip_at(feet, aim))
    }

    pub fn is_braced(&self) -> bool {
        matches!(self.mode, Mode::Braced)
    }

    pub fn is_thrusting(&self) -> bool {
        matches!(self.mode, Mode::Thrusting(_))
    }

    pub fn charge_fraction(&self) -> Option<f32> {
        match self.mode {
            Mode::Charging(fraction) => Some(fraction),
            _ => None,
        }
    }

    pub fn pose(&self, idle: HeldPose, aim: Vec2, profile: MeleeProfile) -> HeldPose {
        let offset = match self.mode {
            Mode::Braced => aim * (profile.value(Field::BraceReach) - TIP_FROM_GRIP),
            Mode::Charging(fraction) => aim * charge_grip(fraction),
            Mode::Thrusting(elapsed) => {
                let extend = (elapsed / THRUST_IMPACT).min(1.0);
                let recover = ((elapsed - THRUST_IMPACT) / (THRUST_END - THRUST_IMPACT)).max(0.0);
                let forward =
                    aim * (7.0 + (profile.value(Field::Reach) - TIP_FROM_GRIP - 7.0) * extend);
                idle.offset.lerp(forward, 1.0 - recover)
            }
            _ => return idle,
        };
        HeldPose {
            offset,
            direction: aim,
        }
    }
}

#[cfg(test)]
fn brace_tip_at(feet: Vec2, aim: Vec2) -> Vec2 {
    feet + aim * (12.0 + TIP_FROM_GRIP)
}

#[cfg(test)]
fn throw_power(fraction: f32) -> ThrowPower {
    configured_throw(
        MeleeProfile::defaults(WeaponKind::Spear),
        fraction,
        TIP_FROM_GRIP,
    )
}

fn configured_throw(profile: MeleeProfile, fraction: f32, tip: f32) -> ThrowPower {
    let lerp = |min, max| profile.value(min) + (profile.value(max) - profile.value(min)) * fraction;
    ThrowPower {
        speed: lerp(Field::MinSpeed, Field::MaxSpeed),
        range: lerp(Field::MinRange, Field::MaxRange),
        damage: lerp(Field::MinDamage, Field::MaxDamage).round() as u8,
        tip_distance: charge_grip(fraction) + tip,
    }
}

fn charge_grip(fraction: f32) -> f32 {
    5.0 - 11.0 * fraction
}

// Positions are relative to an enemy's center so the sweep accounts for both motions.
pub fn contact_fraction(start: Vec2, end: Vec2, radius: f32) -> Option<f32> {
    let delta = end - start;
    let gap = start.length_squared() - radius * radius;
    if gap <= 0.0 {
        return Some(0.0);
    }
    let length_squared = delta.length_squared();
    let approach = start.dot(delta);
    let discriminant = approach * approach - length_squared * gap;
    if approach >= 0.0 || discriminant < 0.0 {
        return None;
    }
    let contact = (-approach - discriminant.sqrt()) / length_squared;
    (0.0..=1.0).contains(&contact).then_some(contact)
}

#[cfg(test)]
fn brace_contact(start: Vec2, end: Vec2, radius: f32, dt: f32) -> Option<(f32, u8)> {
    brace_contact_tuned(start, end, radius, dt, 26.0)
}

pub fn brace_contact_tuned(
    start: Vec2,
    end: Vec2,
    radius: f32,
    dt: f32,
    minimum: f32,
) -> Option<(f32, u8)> {
    if start.length_squared() <= radius * radius || dt <= 0.0 {
        return None;
    }
    let contact = contact_fraction(start, end, radius)?;
    let normal = start.lerp(end, contact).normalize_or_zero();
    let closing_speed = -(end - start).dot(normal) / dt;
    if closing_speed < minimum {
        return None;
    }
    let damage = 1 + ((closing_speed - minimum) / 55.0).min(4.0) as u8;
    Some((contact, damage))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tapping_thrusts_once_and_holding_braces() {
        let mut spear = Spear::default();
        assert!(spear.advance(0.02, true, true, false).is_none());
        assert!(spear.advance(0.02, false, false, false).is_none());
        let strikes = (0..20)
            .filter(|_| {
                matches!(
                    spear.advance(0.02, false, false, false),
                    Some(Attack::Thrust(_))
                )
            })
            .count();
        assert_eq!(strikes, 1);

        for frame in 0..14 {
            assert!(spear.advance(0.02, true, frame == 0, false).is_none());
        }
        assert!(spear.braced_tip(Vec2::ZERO, Vec2::X).is_some());
        assert!(spear.advance(0.02, false, false, false).is_none());
        assert!(spear.braced_tip(Vec2::ZERO, Vec2::X).is_none());
    }

    #[test]
    fn left_press_during_charge_launches_and_more_charge_increases_all_stats() {
        let mut spear = Spear::default();
        for _ in 0..10 {
            assert!(spear.advance(0.02, true, false, true).is_none());
        }
        let Some(Attack::Throw(quick)) = spear.advance(0.02, true, true, true) else {
            panic!("quick throw");
        };

        for _ in 0..75 {
            assert!(spear.advance(0.02, false, false, true).is_none());
        }
        assert_eq!(spear.charge_fraction(), Some(1.0));
        let Some(Attack::Throw(full)) = spear.advance(0.02, true, true, true) else {
            panic!("full throw");
        };
        assert!(full.speed > quick.speed && full.damage > quick.damage && full.range > quick.range);

        spear.advance(0.02, true, false, true);
        spear.advance(0.02, true, false, false);
        assert_eq!(spear.charge_fraction(), None);
    }

    #[test]
    fn brace_damage_requires_a_new_contact_and_scales_with_closing_speed() {
        let before = vec2(-12.0, 0.0);
        let after = vec2(-7.0, 0.0);
        let (_, slow) = brace_contact(before, after, 9.0, 0.1).unwrap();
        let (_, fast) = brace_contact(before, after, 9.0, 0.02).unwrap();
        assert!(fast > slow);
        assert!(brace_contact(before, after, 9.0, 0.3).is_none());
        assert!(brace_contact(after, after, 9.0, 0.02).is_none());
        assert!(brace_contact(before, vec2(-12.0, 5.0), 9.0, 0.02).is_none());
    }

    #[test]
    fn a_throw_can_use_the_charge_when_the_button_releases_in_the_same_frame() {
        let mut spear = Spear::default();
        spear.advance(0.6, false, false, true);
        let Some(Attack::Throw(power)) = spear.advance(1.0 / 60.0, true, true, false) else {
            panic!("the same-frame throw uses the stored charge");
        };
        assert!(power.speed > throw_power(0.0).speed);
        assert!(spear.charge_fraction().is_none());
    }
}
