use super::*;
use crate::game::{AimTarget, Controls, Game, Player, ThrowLocation};
use crate::weapon::Attack;

/// Persistent per-seat state. The fighter owns equipment, ammo and inventory between
/// ticks so that pickups, death and inventory commands always see the latest values.
pub(super) struct HumanSeat {
    player: Player,
    pointer: Option<Vec2>,
    pub(super) rounds: Vec<(Vec2, Vec2, f32)>,
    pub(super) blocked: Option<IVec2>,
}

impl HumanSeat {
    pub(super) fn new(tuning: Tuning, profiles: WeaponProfiles) -> Self {
        Self {
            player: Player::new(Map::Combat, tuning, profiles),
            pointer: None,
            rounds: Vec::new(),
            blocked: None,
        }
    }

    pub(super) fn step(
        &mut self,
        f: &mut Fighter,
        map: Map,
        input: BotInput,
        dt: f32,
        point_blank: impl FnOnce(Vec2, Vec2, f32) -> Option<f32>,
        mut emit: impl FnMut(WeaponCue),
    ) -> Option<FiredShot> {
        let p = &mut self.player;
        let weapon = f
            .loadout
            .active_weapon()
            .filter(|_| !f.loadout.reserved(f.loadout.active));
        if let Arm::Blade { profile, .. } = &f.arm {
            if weapon == Some(WeaponKind::Dagger) {
                p.profiles.dagger = *profile;
            }
            if weapon == Some(WeaponKind::Spear) {
                p.profiles.spear = *profile;
            }
        }
        p.weapon = weapon;
        p.pos = f.pos;
        p.last_clear_pos = f.pos;
        p.height = f.lift;
        p.vertical_speed = f.vertical_speed;
        p.aim = f.facing;
        if self.pointer.is_none() && input.aim.length_squared() > 0.1 {
            p.aim = input.aim.normalize();
        }
        p.facing_left = p.aim.x < 0.;
        p.loadout = f.loadout;
        std::mem::swap(&mut p.animation, &mut f.animation);
        std::mem::swap(&mut p.inventory, &mut f.inventory);
        match &mut f.arm {
            Arm::Magazine(g) if weapon == Some(WeaponKind::Crossbow) => {
                let cb = f.crossbow.get_or_insert_with(|| {
                    crate::crossbow::Crossbow::from_saved(g.settings, Some(g.rounds()), g.reserve)
                });
                std::mem::swap(&mut p.crossbow, cb);
            }
            Arm::Magazine(g) => std::mem::swap(&mut p.carbine, g),
            Arm::Shells(g) => std::mem::swap(&mut p.shotgun, g),
            Arm::Blade { .. } if weapon == Some(WeaponKind::Dagger) => {
                std::mem::swap(&mut p.dagger_throw, &mut f.melee);
                std::mem::swap(&mut p.dagger, &mut f.dagger);
            }
            Arm::Blade { .. } => std::mem::swap(&mut p.spear, &mut f.melee),
        }
        let ready = f.switch_cooldown <= 0. && weapon.is_some();
        let controls = Controls {
            movement: input.movement.clamp_length_max(1.),
            run: input.run,
            jump: input.jump,
            aim_at: Some(
                self.pointer
                    .map_or(AimTarget::Direction(p.aim), AimTarget::Pointer),
            ),
            attack: ready && input.held,
            attack_pressed: ready && input.pressed,
            charge: ready && input.ads,
            reload: ready && input.reload,
            ..Default::default()
        };
        let mut effects = crate::carbine::CarbineEffects::default();
        let mut sounds = Vec::new();
        let charge = if weapon == Some(WeaponKind::Dagger) {
            p.dagger_throw.charge_fraction()
        } else {
            p.spear.charge_fraction()
        };
        let attack = Game::step_human(
            map,
            p,
            &ThrowLocation::Carried,
            &ThrowLocation::Carried,
            &mut effects,
            &mut sounds,
            &mut Vec::new(),
            dt,
            controls,
        );
        self.rounds.clear();
        self.blocked = None;
        match attack.as_ref().filter(|_| ready) {
            Some(Attack::FireCarbine(base)) => {
                let (_, origin, direction, distance) = p.launch_round(*base);
                self.rounds.push((origin, direction, distance));
            }
            Some(Attack::FireCrossbow(base)) => {
                p.launch_bolts(map, *base, |b| {
                    self.rounds.push((b.pos, b.vel.normalize_or_zero(), 0.))
                });
            }
            Some(Attack::FireShotgun(base)) => {
                let (_, muzzle, len, wall, tile) = p.shell_origin(map);
                let scale = if let Some(pos) = wall {
                    emit(WeaponCue::Action(SoundCue::BulletWallHit { pos }));
                    self.blocked = tile;
                    1.
                } else {
                    let contact = if len > 0.01 {
                        point_blank(p.pos, muzzle, p.height + GRIP_HEIGHT)
                    } else {
                        None
                    };
                    p.shell_pattern(*base, muzzle, contact, |o, d, v| {
                        self.rounds.push((o, d, v))
                    });
                    p.shotgun.recoil_mult
                };
                p.pos = map.move_body(
                    p.pos,
                    -p.aim * (p.shotgun.settings[Field::Recoil] * scale),
                    crate::arena::PLAYER_RADIUS,
                    p.height,
                );
            }
            _ => {}
        }
        f.previous = f.pos;
        f.pos = p.pos;
        f.velocity = (p.pos - f.previous) / dt.max(0.001);
        f.lift = p.height;
        f.vertical_speed = p.vertical_speed;
        f.facing = p.aim;
        std::mem::swap(&mut p.animation, &mut f.animation);
        f.running = controls.run
            && controls.movement != Vec2::ZERO
            && !(p.carbine.aim.ready() || p.shotgun.aim.ready() || p.crossbow.aim.ready());
        std::mem::swap(&mut p.inventory, &mut f.inventory);
        match &mut f.arm {
            Arm::Magazine(g) if weapon == Some(WeaponKind::Crossbow) => {
                g.set_rounds(p.crossbow.rounds);
                g.reserve = p.crossbow.reserve;
                g.recoil_mult = p.crossbow.recoil_mult;
                g.spread_mult = p.crossbow.spread_mult;
                std::mem::swap(&mut p.crossbow, f.crossbow.as_mut().unwrap());
            }
            Arm::Magazine(g) => std::mem::swap(&mut p.carbine, g),
            Arm::Shells(g) => std::mem::swap(&mut p.shotgun, g),
            Arm::Blade { .. } if weapon == Some(WeaponKind::Dagger) => {
                std::mem::swap(&mut p.dagger_throw, &mut f.melee);
                std::mem::swap(&mut p.dagger, &mut f.dagger);
            }
            Arm::Blade { braced, .. } => {
                *braced = p.spear.is_braced();
                std::mem::swap(&mut p.spear, &mut f.melee);
            }
        }
        if weapon.is_some()
            && let Some(rounds) = f.arm.rounds()
        {
            f.loadout.set_active_ammo(rounds);
        }
        for sound in effects.sounds {
            emit(WeaponCue::Gun(sound));
        }
        for sound in sounds {
            if !matches!(
                sound,
                SoundCue::CrossbowFire | SoundCue::SpearThrust | SoundCue::DaggerSwing
            ) {
                emit(WeaponCue::Action(sound));
            }
        }
        match attack.filter(|_| ready)? {
            Attack::FireCarbine(d) | Attack::FireShotgun(d) | Attack::FireCrossbow(d) => {
                Some(FiredShot::Gun(d))
            }
            Attack::Thrust(_) => Some(FiredShot::BladeThrust(f.facing)),
            Attack::Throw(power) => {
                emit(WeaponCue::Action(SoundCue::SpearThrow {
                    power: charge.unwrap_or(0.),
                }));
                Some(FiredShot::BladeThrow {
                    release_distance: (power.tip_distance - (crate::arena::PLAYER_RADIUS + 1.))
                        .max(0.),
                    dir: f.facing,
                    speed: power.speed,
                    range: power.range,
                    damage: f32::from(power.damage),
                })
            }
        }
    }
}

impl Battle {
    pub fn set_slot_pointer(&mut self, slot: usize, target: Option<Vec2>) {
        if let Some(seat) = self.seats.get_mut(slot).and_then(Option::as_mut) {
            seat.pointer = target.filter(|p| p.length_squared().is_finite());
        }
    }
}
