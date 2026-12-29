//! Two human UDP controllers walk onto the same vessel from a fixed
//! shoreline fixture. No onboard position writes or damage injection.
use crate::{
    net::{client::NetClient, protocol::*},
    sim_math::*,
    weapon::WeaponKind,
};
use std::{
    thread,
    time::{Duration, Instant},
};

pub(super) fn run(peers: &mut [NetClient], stop: usize, lan: bool) {
    let cargo = stop == 16;
    let ship = if cargo { 4 } else { 0 };
    let sign = if cargo { -1. } else { 1. };
    let corridor = if cargo { -34. } else { 46. };
    let departure = if cargo { 15. } else { 7. };
    let side = sign * 53.;
    let mut capture = Trace::new("LANTERN_BROADSIDE_TRACE");
    let begin = Instant::now();
    let mut tick = 0;
    let mut leg = [0usize; 2];
    let mut requested = 0;
    let mut fire_time = 0.;
    let mut advance = false;
    let mut ammo = None;
    let mut last = [Vec2::ZERO; 2];
    let mut samples = 0;
    loop {
        capture.poll(peers);
        let s = peers[0].latest_snapshot.as_ref().unwrap();
        assert!(
            begin.elapsed().as_secs() < 42 && s.time < departure + 11.8,
            "stop {stop} {leg:?} at {last:?} shots {requested} confirmed {} ammo {} t {}",
            s.local_shots,
            s.local_ammo,
            s.time
        );
        if s.tick == tick {
            thread::sleep(Duration::from_millis(4));
            continue;
        }
        tick = s.tick;
        let v = &s.boats[ship];
        let d = v.deck();
        let actor = |slot| s.fighters.iter().find(|f| f.slot == slot).unwrap();
        let positions = [actor(0), actor(1)].map(|f| vec2(f.x, f.y));
        last = positions.map(|p| d.local(p));
        if s.time > 0.5 {
            assert_eq!(
                actor(0).held,
                Some(crate::grenade::SlotItem::Weapon(WeaponKind::Mk14))
            );
            let full = *ammo.get_or_insert(s.local_ammo);
            assert!(full >= 5);
            assert_eq!(s.local_ammo + s.local_shots as u16, full);
        }
        let hp = actor(1).hp;
        if !advance {
            assert_eq!(hp, 100., "{stop} leaked through cover {last:?}");
        }
        if v.speed > 1. {
            assert!(positions.iter().all(|&p| d.holds(p)));
            assert_eq!(v.seats, [None; 2]);
            samples += 1;
        }
        if requested == 3 && s.local_shots == 3 && s.time - fire_time > 0.45 && !advance {
            println!(
                "quay {stop} LAN={lan} hp {hp} after 3 hits on cover at {last:?} t {}",
                s.time
            );
            advance = true;
        }
        if hp < 100. && requested > 3 {
            if peers.iter().all(|c| {
                let world = c.latest_snapshot.as_ref().unwrap();
                world.fighters.iter().any(|f| f.slot == 1 && f.hp == hp)
            }) {
                assert!(samples >= 30 && s.local_shots >= 4 && hp > 0.);
                println!(
                    "quay {stop} LAN={lan} after flank {last:?}, hp {hp} shots {} at {} synchronized over {samples} moving samples",
                    s.local_shots, s.time
                );
                break;
            }
            continue;
        }
        let crossed = leg[1] == 4 && leg[0] == 1;
        let dir = (positions[1] - positions[0]).normalize_or_zero();
        let firing = if !advance {
            crossed && v.speed > 1. && s.time > departure + 0.55 && requested < 3
        } else {
            last.iter().all(|p| (p.x - corridor).abs() < 3.) && requested < 6
        };
        let fire = firing && s.local_shots == requested && s.time - fire_time > 0.45;
        if fire {
            assert_eq!(
                d.solid(positions[0].lerp(positions[1], 0.5), 1.)
                    || (1..20)
                        .any(|k| d.solid(positions[0].lerp(positions[1], k as f32 / 20.), 1.)),
                !advance
            );
            requested += 1;
            fire_time = s.time;
        }
        for i in 0..2 {
            let path = if i == 0 {
                [vec2(0., side); 4]
            } else {
                [
                    vec2(0., side),
                    vec2(corridor, side),
                    vec2(corridor, -side),
                    vec2(0., -side),
                ]
            };
            let target = if advance {
                vec2(corridor, if i == 0 { side } else { -side })
            } else {
                path[leg[i].min(3)]
            };
            let offset = d.world(target) - positions[i];
            if !advance && offset.length() < 2. {
                leg[i] = (leg[i] + 1).min(if i == 0 { 1 } else { 4 });
            }
            let axis = offset.clamp_length_max(12.) / 12.;
            let aim = if i == 0 { dir } else { -dir };
            peers[i].send_input(NetInput {
                move_x: (axis.x * 100.).round() as i8,
                move_y: (axis.y * 100.).round() as i8,
                aim_x: aim.x,
                aim_y: aim.y,
                flags: if i == 0 && fire {
                    INPUT_PRESSED | INPUT_HELD
                } else {
                    0
                },
                switch_slot: 255,
                ..Default::default()
            });
        }
    }

    if capture.path.is_some() {
        // Continue recording the hit confirmation with triggers released.
        for peer in &mut peers[..2] {
            peer.send_input(NetInput::default());
        }
        let until = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < until {
            capture.poll(peers);
            thread::sleep(Duration::from_millis(3));
        }
        capture.save(peers, lan, stop);
    }
}

/// Test-only paired recordings. Capture the receiver's filtered world,
/// including reliable events, before consuming the next input.
#[derive(Default)]
pub(super) struct Trace {
    path: Option<std::ffi::OsString>,
    streams: [Vec<(WorldSnapshot, Vec<NetEvent>)>; 2],
}
impl Trace {
    pub(super) fn new(variable: &str) -> Self {
        Self {
            path: std::env::var_os(variable),
            ..Self::default()
        }
    }
    pub(super) fn poll(&mut self, peers: &mut [NetClient]) {
        for (i, c) in peers.iter_mut().enumerate() {
            c.poll();
            if self.path.is_none() || i >= self.streams.len() {
                continue;
            }
            let events = c.take_events();
            let snap = c.latest_snapshot.as_ref().unwrap();
            if !events.is_empty()
                || self.streams[i]
                    .last()
                    .is_none_or(|(s, _): &(WorldSnapshot, Vec<NetEvent>)| s.tick < snap.tick)
            {
                self.streams[i].push((snap.clone(), events));
            }
        }
    }
    pub(super) fn save(self, peers: &[NetClient], lan: bool, name: impl std::fmt::Display) {
        let Some(path) = self.path else {
            return;
        };
        let mode = if lan { "lan" } else { "dedicated" };
        for (seat, frames) in self.streams.into_iter().enumerate() {
            let init = peers[seat].pending_match_start.as_ref().unwrap();
            let file = std::path::Path::new(&path).join(format!("{mode}-{name}-{seat}.bin"));
            println!("{file:?} {} snapshots", frames.len());
            std::fs::write(file, bincode::serialize(&(init, frames)).unwrap()).unwrap();
        }
    }
}
