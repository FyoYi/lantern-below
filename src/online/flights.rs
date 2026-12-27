//! Presentation-only. Predicted contacts never leave the scratch volleys.
use super::*;
use crate::game::{BoltVolley, CrossbowBolt, Pellet, RoundVolley, ThrowLocation};
use crate::net::protocol::{NetTrail, SIM_STEP};

#[derive(Default)]
pub(crate) struct Flights {
    latest: u32,
    last_gap: Option<u32>,
    jitter_until: u32,
    cursor: f64,
    queue: Vec<NetTrail>,
    local: Vec<Preview>,
    grenades: Vec<crate::net::protocol::NetGrenade>,
    arcs: Vec<(u32, Vec2, Vec2, f32, f32)>,
    arc_time: f32,
}

struct Preview {
    id: u32,
    seq: u32,
    weapon: WeaponKind,
    age: f32,
    pellets: Vec<(u16, Pellet)>,
    bolts: Vec<(u16, CrossbowBolt)>,
}

impl Flights {
    pub(super) fn reset_local(&mut self) {
        self.local.clear();
    }

    pub(crate) fn predict(
        &mut self,
        game: &mut Game,
        seed: u64,
        slot: u8,
        id: u32,
        seq: u32,
        w: WeaponKind,
        aim: Vec2,
    ) {
        let map = game.live_map();
        let p = &mut game.player;
        let launch = u64::from(id);
        let mut preview = Preview {
            id,
            seq,
            weapon: w,
            age: 0.,
            pellets: vec![],
            bolts: vec![],
        };
        let _base = crate::gun_settings::spread_scope(seed, slot.into(), launch, false);
        let spread = match w {
            WeaponKind::Shotgun => p.shotgun.spread_angle(),
            WeaponKind::Crossbow => p.crossbow.spread_angle(),
            _ => p.carbine.spread_angle(),
        };
        let base = crate::gun_settings::random_direction(aim, spread * 0.5);
        let _muzzle = crate::gun_settings::spread_scope(seed, slot.into(), launch, true);
        let pos = p.pos;
        let mut emit = |round| preview.pellets.push((preview.pellets.len() as u16, round));
        match w {
            WeaponKind::Shotgun => {
                p.launch_shell(map, launch, base, None, emit);
            }
            WeaponKind::Crossbow => p.launch_bolts(map, base, |bolt| {
                preview.bolts.push((preview.bolts.len() as u16, bolt));
            }),
            _ => p.launch_magazine(launch, |round, _| emit(round), base),
        }
        // Recoil is applied once by motion prediction.
        p.pos = pos;
        self.local.retain(|p| p.id != id);
        self.local.push(preview);
    }

    pub(super) fn reconcile(&mut self, prediction: &FirePrediction) {
        self.local.retain_mut(|preview| {
            if let Some(&(id, _, _)) = prediction
                .pending
                .iter()
                .find(|p| p.1 == preview.seq && p.2 == preview.weapon)
            {
                preview.id = id;
                return true;
            }
            preview.id <= prediction.confirmed
        });
    }

    pub(crate) fn receive(&mut self, snap: &WorldSnapshot, spectator: bool) {
        if snap.tick <= self.latest {
            return;
        }
        let gap = snap.tick - self.latest;
        let reset = self.latest == 0 || gap > 6;
        let recover = reset && self.latest != 0 && gap <= crate::net::protocol::TERMINAL_HISTORY;
        if reset {
            self.queue.clear();
            self.cursor = snap.tick.saturating_sub(2) as f64;
            self.last_gap = None;
            // An isolated eight-tick hole invalidates the old history, but
            // it is also strong evidence that the next packet may be late.
            self.jitter_until = if recover {
                snap.tick.saturating_add(60)
            } else {
                0
            };
        } else if snap.tick - self.latest > 2 {
            if self.last_gap.is_some_and(|tick| snap.tick - tick <= 60) {
                self.jitter_until = snap.tick.saturating_add(60);
            }
            self.last_gap = Some(snap.tick);
        }
        // Never wind an idle clock back. Start the first received segment
        // immediately and build jitter tolerance by pacing the flight itself.
        let idle = self.queue.is_empty();
        let first = if reset {
            snap.tick.saturating_sub(1)
        } else {
            self.latest + 1
        };
        for mut s in snap.trails.iter().copied() {
            // Show a missed endpoint once at the start of the new playback
            // window. Never rewind the cursor or bridge the unobserved gap.
            if recover && s.terminal && s.tick > self.latest && s.tick < first {
                s.tick = first;
            }
            if s.lane == u16::MAX {
                continue;
            }
            if s.tick < first || s.tick > snap.tick {
                continue;
            }
            if !spectator
                && s.owner == snap.local_slot
                && s.shot != 0
                && let Some(p) = self
                    .local
                    .iter_mut()
                    .find(|p| p.id == s.shot && p.weapon == s.weapon)
            {
                // Match by launch and pellet, even after the local flight has expired.
                if s.terminal {
                    p.pellets.retain(|(lane, _)| *lane != s.lane);
                    p.bolts.retain(|(lane, _)| *lane != s.lane);
                } else {
                    // Adopt authoritative heading at the current visual head. Do not rewind
                    // the round by an RTT or join two points through intervening cover.
                    let dir = vec2(s.x1 - s.x0, s.y1 - s.y0).normalize_or_zero();
                    if dir != Vec2::ZERO {
                        if let Some((_, round)) =
                            p.pellets.iter_mut().find(|(lane, _)| *lane == s.lane)
                        {
                            round.origin += (round.direction - dir) * round.distance;
                            round.direction = dir;
                        }
                        if let Some((_, bolt)) =
                            p.bolts.iter_mut().find(|(lane, _)| *lane == s.lane)
                        {
                            bolt.vel = dir * bolt.settings[Field::Speed];
                        }
                    }
                }
                continue;
            }
            if s.special
                .is_some_and(|w| snap.landed.iter().any(|v| v.0 == s.owner && v.1 == w))
            {
                continue;
            }
            self.queue.push(s);
        }
        self.queue.retain(|s| {
            !s.special
                .is_some_and(|w| snap.landed.iter().any(|v| v.0 == s.owner && v.1 == w))
        });
        if idle && let Some(path) = self.queue.iter().min_by_key(|p| p.tick) {
            self.cursor = self.cursor.max(f64::from(path.tick.saturating_sub(1)));
        }
        self.arcs.clear();
        self.arc_time = 0.;
        if !reset && snap.tick - self.latest == 2 {
            for g in &snap.grenades {
                if let Some(prev) = self
                    .grenades
                    .iter()
                    .find(|p| p.flight_id == g.flight_id && p.bounces == g.bounces)
                {
                    self.arcs.push((
                        g.flight_id,
                        vec2(prev.x, prev.y),
                        vec2(g.x, g.y),
                        prev.z,
                        g.z,
                    ));
                }
            }
        }
        self.grenades.clone_from(&snap.grenades);
        self.latest = snap.tick;
    }

    pub(crate) fn draw_frame(&mut self, game: &mut Game, dt: f32, slot: u8) {
        let dt = dt.clamp(0., 0.1);
        let map = game.live_map();
        let Some(b) = game.battle.as_mut() else {
            return;
        };
        self.arc_time = (self.arc_time + dt / (2. * SIM_STEP)).min(1.);
        for g in &mut b.grenades.active {
            if let Some(&(_, from, to, z0, z1)) = self.arcs.iter().find(|v| v.0 == g.flight_id) {
                g.pos = from.lerp(to, self.arc_time);
                g.height = z0 + (z1 - z0) * self.arc_time;
            }
        }
        if !self.local.is_empty() {
            let mut volley = RoundVolley::default();
            let mut bolts = BoltVolley::default();
            self.local.retain_mut(|p| {
                p.age += dt;
                p.pellets.retain_mut(|(_, r)| {
                    let mut line = None;
                    // Never spend the entire feedback frame inside the barrel. The same
                    // sweep still checks every hidden millimetre for cover and bodies.
                    let dt = if r.distance == 0. {
                        dt.max((r.visible_after + 3.) / r.settings[Field::Speed].max(1.))
                    } else {
                        dt
                    };
                    let live =
                        volley.advance(r, map, dt, b.human_targets(Some(slot.into()), true), |t| {
                            line = Some(t)
                        });
                    if let Some(t) = line {
                        let lift = Vec2::Y * r.height;
                        b.trails.push(Trail {
                            from: t.from + lift,
                            to: t.to + lift,
                            height: r.height,
                            age: 0.,
                            is_player: true,
                        });
                    }
                    live
                });
                p.bolts.retain_mut(|(_, r)| {
                    let live = bolts.advance(
                        r,
                        r.settings,
                        map,
                        dt,
                        b.human_targets(Some(slot.into()), true),
                    );
                    if live {
                        game.crossbow_bolts.push(CrossbowBolt { ..*r });
                    }
                    live
                });
                p.age < 1. || !p.pellets.is_empty() || !p.bolts.is_empty()
            });
        }
        // Interpolate only within authoritative sweep endpoints. Never extrapolate through a hit.
        let start = self.cursor;
        let backlog = self.latest as f64 - start;
        let rate = if self.latest < self.jitter_until {
            if backlog > 9. {
                1.2
            } else if backlog < 2.
                && self.queue.iter().any(|s| s.tick == self.latest && !s.terminal)
            {
                // Spread the end of the last confirmed sweep over a few
                // draws. The lower bound drains it even if the link dies.
                (backlog * 0.5).clamp(0.125, 0.8)
            } else if backlog < 5. {
                0.8
            } else {
                1.
            }
        } else if backlog > 4. {
            1.25
        } else {
            1.
        };
        self.cursor = (start + f64::from(dt / SIM_STEP) * rate).min(self.latest as f64);
        let end = self.cursor;
        for s in &self.queue {
            let t = f64::from(s.tick);
            let a = (start - t + 1.).clamp(0., 1.) as f32;
            let z = (end - t + 1.).clamp(0., 1.) as f32;
            if z <= a {
                continue;
            }
            let from = vec2(s.x0, s.y0);
            let to = vec2(s.x1, s.y1);
            let pos = from.lerp(to, z);
            if let Some(kind) = s.special {
                if t < end && !s.terminal {
                    continue;
                }
                let dir = (to - from).normalize_or_zero();
                if kind == WeaponKind::Crossbow {
                    game.crossbow_bolts.push(CrossbowBolt {
                        launch: s.shot.into(),
                        settings: game.player.crossbow.settings,
                        pos,
                        vel: dir,
                        height: s.height,
                        distance: 0.,
                    });
                } else {
                    game.training_throws
                        .push(ThrowLocation::network_flight(kind, pos, dir, s.height));
                }
            } else {
                b.trails.push(Trail {
                    from: from.lerp(to, a),
                    to: pos,
                    height: s.height,
                    age: 0.,
                    is_player: s.is_human,
                });
            }
        }
        self.queue.retain(|s| f64::from(s.tick) > end);
    }
}
