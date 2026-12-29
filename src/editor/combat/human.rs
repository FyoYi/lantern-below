use super::*;
use crate::game::{AimTarget, Controls, Game, Player, ThrowLocation};
use crate::weapon::Attack;

/// Persistent per-seat state. The fighter owns equipment, ammo and inventory between
/// ticks so that pickups, death and inventory commands always see the latest values.
pub(super) struct HumanSeat {
    pub(super) player: Player,
    pointer: Option<Vec2>,
    pub(super) rounds: Vec<crate::game::Pellet>,
    pub(super) blocked: Option<IVec2>,
}

impl HumanSeat {
    pub(super) fn interrupt_ads(&mut self) {
        self.player.interrupt_ads();
    }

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
        (seed, slot, id): (u64, usize, u32),
        point_blank: impl FnOnce(Vec2, Vec2, f32) -> Option<f32>,
        mut emit: impl FnMut(WeaponCue),
    ) -> Option<FiredShot> {
        let p = &mut self.player;
        let weapon = f
            .loadout
            .active_weapon()
            .filter(|_| !f.loadout.reserved(f.loadout.active));
        if let Arm::Blade { profile, .. } = &f.arm {
            if let Some(kind @ (WeaponKind::Dagger | WeaponKind::Saber | WeaponKind::Spear)) = weapon {
                *p.profiles.melee_mut(kind) = *profile;
            }
        }
        p.burn = f.burn;
        p.weapon = weapon;
        p.pos = f.pos;
        // Never replace the landing fallback with the top of low cover.
        p.remember_floor(map);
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
                    let mut cb = crate::crossbow::Crossbow::from_saved(
                        g.settings,
                        Some(g.rounds()),
                        g.reserve,
                    );
                    cb.bare = g.bare;
                    if let Some(mode) = g.fire_control.mode() {
                        cb.fire_control.set_mode(mode, g.settings);
                    }
                    cb
                });
                std::mem::swap(&mut p.crossbow, cb);
            }
            Arm::Magazine(g) => std::mem::swap(&mut p.carbine, g),
            Arm::Shells(g) => std::mem::swap(&mut p.shotgun, g),
            Arm::Blade { .. } if matches!(weapon, Some(WeaponKind::Dagger | WeaponKind::Saber)) => {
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
            dive: input.dive,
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
        let launch = u64::from(id);
        let _base = crate::gun_settings::spread_scope(seed, slot, launch, false);
        let attack = Game::step_human(
            false,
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
        if attack.is_some() || controls.switch_slot.is_some() {
            p.inventory.treatment.using = None;
        }
        f.diving=p.diving;
        f.oxygen=p.oxygen;
        f.cover.sample(p, controls, matches!(attack,Some(Attack::FireCarbine(_) | Attack::FireShotgun(_) | Attack::FireCrossbow(_))));
        let _muzzle = crate::gun_settings::spread_scope(seed, slot, launch, true);
        self.rounds.clear();
        self.blocked = None;
        match attack.as_ref().filter(|_| ready) {
            Some(Attack::FireCarbine(base)) => {
                p.launch_magazine(launch, |round, _| self.rounds.push(round), *base);
            }
            Some(Attack::FireCrossbow(base)) => {
                p.launch_bolts(map, *base, |b| {
                    self.rounds.push(crate::game::Pellet {
                        launch, origin: b.pos, direction: b.vel.normalize_or_zero(),
                        distance: 0., visible_after: 0., height: b.height,
                        gun: crate::gun_settings::Gun::Crossbow, settings: b.settings,
                    });
                });
            }
            Some(Attack::FireShotgun(base)) => {
                let (_, muzzle, len, _, _) = p.shell_origin(map);
                let contact = if len > 0.01 {
                    point_blank(p.pos, muzzle, p.height + GRIP_HEIGHT)
                } else { None };
                let (_, wall, tile) = p.launch_shell(map, launch, *base, contact, |round| self.rounds.push(round));
                if let Some(pos) = wall {
                    emit(WeaponCue::Action(SoundCue::BulletWallHit { pos }));
                    self.blocked = tile;
                }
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
                g.fit_kit(f.loadout.active_attachments());
                g.set_rounds(p.crossbow.rounds);
                g.reserve = p.crossbow.reserve;
                g.recoil_mult = p.crossbow.recoil_mult;
                g.spread_mult = p.crossbow.spread_mult;
                std::mem::swap(&mut p.crossbow, f.crossbow.as_mut().unwrap());
            }
            Arm::Magazine(g) => std::mem::swap(&mut p.carbine, g),
            Arm::Shells(g) => std::mem::swap(&mut p.shotgun, g),
            Arm::Blade { .. } if matches!(weapon, Some(WeaponKind::Dagger | WeaponKind::Saber)) => {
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
                let (flight, cue) = p.prepare_throw(weapon?, power);
                emit(WeaponCue::Action(cue));
                Some(FiredShot::BladeThrow {
                    tip: Some(flight.tip),
                    release_distance: flight.release_distance,
                    dir: flight.direction,
                    speed: flight.speed,
                    range: flight.remaining,
                    damage: f32::from(flight.damage),
                })
            }
        }
    }
}

impl Battle {
    pub fn ice_motion(&self,slot:usize)->[f32;2]{self.seats.get(slot).and_then(Option::as_ref).map_or([0.;2],|seat|seat.player.ice_velocity.to_array())}
    pub fn local_motion(&self, slot: usize) -> Option<(f32, Vec2)> {
        let seat = self.seats.get(slot)?.as_ref()?;
        let f = self.fighters.get(slot)?.as_ref()?;
        Some((f.vertical_speed, if f.lift > 0. { seat.player.last_clear_pos } else { f.pos }))
    }

    pub fn set_slot_pointer(&mut self, slot: usize, target: Option<Vec2>) {
        if let Some(seat) = self.seats.get_mut(slot).and_then(Option::as_mut) {
            seat.pointer = target.filter(|p| p.length_squared().is_finite());
        }
    }
}

impl Battle {
    pub(super) fn advance_human_rounds(&mut self, dt: f32) {
        use crate::game::{BoltVolley, CrossbowBolt, Pellet, RoundVolley, TargetId};
        if !self.bullets.iter().any(|b| b.human_launch.is_some()) {
            return;
        }
        let map = self.map_view();
        let mut bullets = std::mem::take(&mut self.bullets);
        let mut trails = std::mem::take(&mut self.trails);
        let mut paths = std::mem::take(&mut self.paths);
        let mut volleys: [RoundVolley; MAX_SLOTS] = std::array::from_fn(|_| Default::default());
        let mut bolts: [BoltVolley; MAX_SLOTS] = std::array::from_fn(|_| Default::default());
        bullets.retain_mut(|b| {
            let Some((origin, gun, shot, lane, _)) = b.human_launch else {
                return true;
            };
            let settings = b.settings.expect("human round settings");
            if gun == crate::gun_settings::Gun::Crossbow {
                let mut bolt = CrossbowBolt {
                    launch: shot.into(),
                    settings,
                    pos: b.pos,
                    vel: b.dir * b.speed,
                    height: b.height,
                    distance: b.traveled,
                };
                let flying = bolts[b.owner].advance(
                    &mut bolt,
                    settings,
                    map,
                    dt,
                    self.human_targets(Some(b.owner), true),
                );
                paths.push(segment(b, shot, lane, b.pos, bolt.pos, !flying));
                b.traveled = bolt.distance;
                b.pos = bolt.pos;
                return flying;
            }
            let mut pellet = Pellet {
                launch: shot.into(),
                origin,
                direction: b.dir,
                distance: b.traveled,
                visible_after: b.visible_after,
                height: b.height,
                gun,
                settings,
            };
            let lift = Vec2::Y * b.height;
            let mut segment_start = None;
            let flying = volleys[b.owner].advance(
                &mut pellet,
                map,
                dt,
                self.human_targets(Some(b.owner), true),
                |line| {
                    segment_start = Some(line.from + lift);
                    trails.push(Trail {
                        from: line.from + lift,
                        to: line.to + lift,
                        age: line.age,
                        height: b.height,
                        is_player: true,
                    })
                },
            );
            b.traveled = pellet.distance;
            b.pos = origin + b.dir * b.traveled;
            if let Some(start) = segment_start {
                paths.push(segment(b, shot, lane, start, b.pos, !flying));
            }
            flying
        });
        self.paths = paths;
        self.trails = trails;
        self.bullets = bullets;
        // Resolve all contacts against the same pre-damage poses, then commit per owner.
        for (owner, mut volley) in volleys.into_iter().enumerate() {
            for group in volley.groups() {
                let TargetId::Fighter(target) = group[0].0 else {
                    unreachable!()
                };
                let damage = group.iter().map(|hit| u32::from(hit.1)).sum();
                if self.human_hit(owner, target, damage, DamageSource::Bullet) > 0 {
                    self.projectile_impact(target, group.iter().map(|h| h.2 * h.4).sum());
                }
            }
            for t in volley.panes {
                self.shatter(t, self.time);
            }
            for (tile, units) in volley.wood_hits {
                self.projectile_damage(tile, units);
            }
            if let Some(pos) = volley.wall_hit {
                self.world_cues.push(SoundCue::BulletWallHit { pos });
            }
        }

        for (owner, volley) in bolts.into_iter().enumerate() {
            for (target, pos, dir, damage, push, _) in volley.hits {
                let TargetId::Fighter(target) = target else {
                    unreachable!()
                };
                if self.human_hit(owner, target, damage, DamageSource::Bolt) > 0 {
                    self.projectile_impact(target, dir * push);
                }
                self.world_cues.push(SoundCue::BoltImpact { pos });
            }
            for (tile, units) in volley.wood_hits {
                self.projectile_damage(tile, units);
            }
            for pos in volley.wall_hits {
                self.world_cues.push(SoundCue::BoltImpact { pos });
            }
        }
    }
}

impl Projectile {
    pub(super) fn is_human_throw(&self) -> bool {
        self.owner_is_human && matches!(self.special, Some(WeaponKind::Spear | WeaponKind::Dagger))
    }
}

impl Battle {
    pub(super) fn advance_human_throws(&mut self, dt: f32) {
        use crate::game::{FlyingWeapon, TargetId, ThrowContact, thrown_tip};
        if !self.bullets.iter().any(Projectile::is_human_throw) {
            return;
        }
        let map = self.map_view();
        let mut bullets = std::mem::take(&mut self.bullets);
        let mut paths = std::mem::take(&mut self.paths);
        let mut landed = Vec::new();
        bullets.retain_mut(|b| {
            if !b.is_human_throw() {
                return true;
            }
            let kind = b.special.unwrap();
            let mut flight = FlyingWeapon {
                kind,
                tip: b.pos,
                direction: b.dir,
                height: b.height,
                release_distance: std::mem::take(&mut b.release_distance),
                remaining: b.range - b.traveled,
                speed: b.speed,
                damage: b.damage as u8,
                push: 0.,
            };
            let contact = flight.advance(map, dt, || self.human_targets(Some(b.owner), true));
            paths.push(segment(b, 0, 0, b.pos, flight.tip, !matches!(contact, ThrowContact::Flying)));
            b.pos = flight.tip;
            b.traveled = b.range - flight.remaining;
            if matches!(contact, ThrowContact::Flying) {
                return true;
            }
            let grip = map.clamp_to_floor(
                flight.tip - b.dir * thrown_tip(kind),
                crate::arena::PLAYER_RADIUS,
            );
            landed.push((b.owner, flight, contact, grip));
            false
        });
        self.bullets = bullets;
        self.paths = paths;
        for (owner, flight, contact, grip) in landed {
            let damage = u32::from(crate::weapon::health_units(flight.damage));
            match contact {
                ThrowContact::Body(TargetId::Fighter(target)) => {
                    self.human_hit(owner, target, damage, DamageSource::Melee);
                }
                ThrowContact::Wall(tile) => {
                    if let Some(tile) = tile
                        && self.board.obstacle_accepts_damage(
                            tile,
                            crate::editor::board::ObstacleDamageKind::Melee,
                        )
                    {
                        let max_hp = self.board.obstacle_max_hp(tile);
                        let melee_dmg = flight.kind.obstacle_hit_units(max_hp, 1.0);
                        self.damage_obstacle_with_kind(
                            tile,
                            melee_dmg,
                            crate::editor::board::ObstacleDamageKind::Melee,
                        );
                    }
                    self.world_cues
                        .push(SoundCue::SpearWallHit { pos: flight.tip });
                }
                _ => {}
            }
            self.push_ground_drop(grip, DropItem::Slot(SlotEntry::weapon(flight.kind)));
            let drop = self.drops.last_mut().unwrap();
            drop.pos = grip;
            drop.landing = Some((owner, flight.direction, flight.height));
        }
    }
}

fn segment(p: &Projectile, shot: u32, lane: u16, from: Vec2, to: Vec2, terminal: bool) -> crate::net::protocol::NetTrail {
    crate::net::protocol::NetTrail {
        weapon: p.human_launch.map(|v| v.4).or(p.special).unwrap_or(WeaponKind::Carbine),
        tick: 0, owner: p.owner as u8, shot, lane, terminal,
        special: p.special, x0: from.x, y0: from.y, x1: to.x, y1: to.y,
        height: p.height, is_human: true,
    }
}
