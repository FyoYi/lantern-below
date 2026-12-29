//! Absolute authority positions. Route data is shared, only visible seats go on the wire.
use super::*;
use crate::editor::board::cell;
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
pub struct Chart {
    pub names: Vec<String>,
    pub gangways: Vec<[i32; 2]>,
    // berth, gangway, tender mooring in tile coordinates
    pub ports: Vec<[i32; 6]>,
    // Opening departure and time between successive departures, in seconds.
    pub timetable: Vec<[f32; 2]>,
    pub routes: Vec<(usize, usize, Vec<[i32; 2]>)>,
}
pub fn chart() -> &'static Chart {
    static C: std::sync::OnceLock<Chart> = std::sync::OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("../../routes.json")).unwrap())
}
pub fn at([x, y]: [i32; 2]) -> Vec2 {
    center(ivec2(x, y))
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Boat {
    pub line: Option<u8>,
    pub home: u8,
    pub xy: [f32; 2],
    pub angle: f32,
    pub speed: f32,
    pub wait: f32,
    pub back: bool,
    pub seats: [Option<u8>; 4],
    #[serde(skip)]
    leg: usize,
    #[serde(skip)]
    idle: f32,
    #[serde(skip)]
    sailing: f32,
}
impl Boat {
    pub fn pos(&self) -> Vec2 {
        Vec2::from_array(self.xy)
    }
    pub fn next(&self) -> usize {
        let (a, b, _) = &chart().routes[self.line.unwrap() as usize];
        if self.back { *a } else { *b }
    }
    pub fn seat(&self, i: usize) -> Vec2 {
        let f = Vec2::from_angle(self.angle);
        let (x, y) = if self.line.is_some() {
            [(26., -17.), (26., 17.), (-26., -17.), (-26., 17.)][i]
        } else {
            [(15., 0.), (-18., 0.)][i]
        };
        self.pos() + f * x + vec2(-f.y, f.x) * y
    }
    fn contains(&self, p: Vec2, border: f32) -> bool {
        let f = Vec2::from_angle(self.angle);
        let d = p - self.pos();
        let (x, y) = if self.line.is_some() {
            (57., 34.)
        } else {
            (40., 19.)
        };
        d.dot(f).abs() < x + border && d.perp_dot(f).abs() < y + border
    }
    fn shuttle(&mut self, dt: f32) {
        let (_, _, path) = &chart().routes[self.line.unwrap() as usize];
        let goal = at(path[self.leg]);
        let delta = goal - self.pos();
        let dir = delta.normalize_or_zero();
        let turn = dir.to_angle() - self.angle;
        self.angle += turn.sin().atan2(turn.cos()).clamp(-dt * 3., dt * 3.);
        // Retain fractional departure time. Rounding at every stop would
        // gradually erase the stagger between intersecting lines.
        let dt = if self.wait > 0. {
            let remaining = dt - self.wait;
            self.wait = (-remaining).max(0.);
            self.speed = 0.;
            if remaining <= 0. {
                return;
            }
            remaining
        } else {
            dt
        };
        self.sailing += dt;
        self.speed = (self.speed + dt * 170.).min(270.);
        if delta.length() <= dt * self.speed {
            self.xy = goal.to_array();
            if self.leg == 0 || self.leg + 1 == path.len() {
                self.back = !self.back;
                self.speed = 0.;
                self.wait = chart().timetable[self.line.unwrap() as usize][1] - self.sailing;
                self.sailing = 0.;
            }
            if self.back {
                self.leg -= 1
            } else {
                self.leg += 1
            }
        } else {
            self.xy = (self.pos() + dir * self.speed * dt).to_array();
        }
    }
    fn steer(&mut self, b: &Board, input: Vec2, dt: f32) {
        let delta = input.to_angle() - self.angle;
        let turn = delta.sin().atan2(delta.cos());
        let gas = input.length_squared() > 0.01;
        if gas {
            self.angle += turn.clamp(-dt * 3.8, dt * 3.8);
        }
        let target = if gas { 350. * turn.cos().max(0.) } else { 0. };
        self.speed += (target - self.speed).clamp(-dt * 405., dt * 200.);
        let forward = Vec2::from_angle(self.angle);
        let steps = (self.speed * dt / 6.).ceil().max(1.) as usize;
        for _ in 0..steps {
            let p = self.pos() + forward * self.speed * dt / steps as f32;
            if !clear(b, p) {
                self.speed = 0.;
                break;
            }
            self.xy = p.to_array();
        }
    }
}
fn clear(b: &Board, p: Vec2) -> bool {
    let t = cell(p);
    (-2..=2).all(|x| {
        (-2..=2).all(|y| {
            let q = t + ivec2(x, y);
            b.in_bounds(q) && (b.water(center(q)) || (center(q) - p).abs().max_element() > 58.)
        })
    })
}
pub fn fresh() -> Vec<Boat> {
    let c = chart();
    let mut v = vec![];
    for (i, (a, _, path)) in c.routes.iter().enumerate() {
        let back = i % 2 == 1;
        let k = if back { path.len() - 1 } else { 0 };
        let leg = if back { k - 1 } else { 1 };
        v.push(Boat {
            line: Some(i as u8),
            home: *a as u8,
            xy: at(path[k]).to_array(),
            angle: (at(path[leg]) - at(path[k])).to_angle(),
            speed: 0.,
            wait: c.timetable[i][0],
            back,
            seats: [None; 4],
            leg,
            idle: 0.,
            sailing: 0.,
        });
    }
    for (i, &[x, y, _, _, u, vv]) in c.ports.iter().enumerate() {
        v.push(Boat {
            line: None,
            home: i as u8,
            xy: at([u, vv]).to_array(),
            angle: (at([x, y]) - at([u, vv])).to_angle(),
            speed: 0.,
            wait: 0.,
            back: false,
            seats: [None; 4],
            leg: 0,
            idle: 0.,
            sailing: 0.,
        });
    }
    v
}
impl Battle {
    pub fn aboard(&self, p: Vec2) -> bool {
        self.survival.iter().flat_map(|r| &r.boats).any(|v| {
            v.pos().distance_squared(p) < 1600.
                && v.seats
                    .iter()
                    .enumerate()
                    .any(|(k, s)| s.is_some() && v.seat(k).distance_squared(p) < 16.)
        })
    }
    pub fn vessel(&self, slot: usize) -> Option<&Boat> {
        self.survival
            .as_ref()?
            .boats
            .iter()
            .find(|b| b.seats.contains(&Some(slot as u8)))
    }
    pub fn boarding(&self, pos: Vec2, aim: Vec2) -> Option<usize> {
        self.survival
            .as_ref()?
            .boats
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                let ferry = b.line.is_some();
                (if ferry { b.wait > 0. } else { b.speed < 65. })
                    && b.pos().distance(pos) < if ferry { 132. } else { 116. }
                    && b.seats[..if ferry { 4 } else { 2 }].contains(&None)
                    && (1..6).all(|i| !self.board.wall(cell(pos.lerp(b.pos(), i as f32 / 6.))))
            })
            .min_by_key(|(_, b)| {
                ((b.pos().distance(pos) - Vec2::from_angle(b.angle).dot(aim) * 24.) * 10.) as i32
            })
            .map(|(i, _)| i)
    }
    pub fn toggle_boat(&mut self, slot: usize) -> Option<Vec2> {
        let f = self.fighters[slot].as_ref()?;
        if f.hp <= 0. || self.prep_timer > 0. || f.lift > 0. {
            return None;
        }
        let pos = f.pos;
        let aim = f.facing;
        let out = if let Some(b) = self.vessel(slot) {
            let p = b.pos();
            let mut best = None;
            for y in -4..=4 {
                for x in -4..=4 {
                    let q = cell(p) + ivec2(x, y);
                    let v = center(q);
                    if !self.board.in_bounds(q)
                        || v.distance(p) > 132.
                        || self
                            .survival
                            .iter()
                            .flat_map(|r| &r.boats)
                            .any(|hull| hull.contains(v, 7.))
                        || self.board.blocked(v, RADIUS)
                        || self
                            .fighters
                            .iter()
                            .flatten()
                            .any(|other| other.hp > 0. && other.pos.distance(v) < 26.)
                        || (1..8).any(|k| self.board.wall(cell(p.lerp(v, k as f32 / 8.))))
                    {
                        continue;
                    }
                    let score = if self.board.water(v) { 300. } else { 0. } + v.distance(p)
                        - aim.dot(v - p) * 0.25;
                    if best.is_none_or(|(s, _)| score < s) {
                        best = Some((score, v));
                    }
                }
            }
            let (_, v) = best?;
            for seat in self
                .survival
                .as_mut()?
                .boats
                .iter_mut()
                .flat_map(|b| &mut b.seats)
            {
                if *seat == Some(slot as u8) {
                    *seat = None;
                }
            }
            v
        } else {
            let i = self.boarding(pos, aim)?;
            let b = &mut self.survival.as_mut()?.boats[i];
            let k = b.seats.iter().position(Option::is_none)?;
            b.seats[k] = Some(slot as u8);
            b.seat(k)
        };
        let f = self.fighters[slot].as_mut()?;
        f.pos = out;
        f.previous = out;
        f.diving = false;
        Some(out)
    }
    pub fn step_fleet(&mut self, dt: f32) {
        let Some(r) = self.survival.as_mut() else {
            return;
        };
        for b in &mut r.boats {
            for s in &mut b.seats {
                if s.is_some_and(|i| {
                    self.fighters[i as usize]
                        .as_ref()
                        .is_none_or(|f| f.hp <= 0.)
                }) {
                    *s = None;
                }
            }
            if b.line.is_some() {
                b.shuttle(dt);
            } else {
                if b.seats[0].is_none() {
                    b.seats.swap(0, 1)
                }
                let input = b.seats[0].map_or(Vec2::ZERO, |i| {
                    if self.server_authoritative {
                        self.human_inputs[i as usize].unwrap_or_default().movement
                    } else {
                        r.helm
                    }
                });
                if b.seats[0].is_none() {
                    b.idle += dt
                } else {
                    b.idle = 0.
                }
                if b.idle >= 35. {
                    let [_, _, _, _, x, y] = chart().ports[b.home as usize];
                    b.xy = at([x, y]).to_array();
                    b.idle = 0.;
                }
                if b.speed > 0. || input != Vec2::ZERO {
                    b.steer(&self.board, input, dt);
                }
            }
        }
        // Scheduled ferries have priority. Move a launch sideways into open
        // water at a crossing, never lock two pilots in a mutual hard stop.
        for i in 0..r.boats.len() {
            let (traffic, rest) = r.boats.split_at_mut(i);
            let b = &mut rest[0];
            if b.line.is_none() {
                for other in traffic {
                    let d = b.pos() - other.pos();
                    let separation = if other.line.is_some() { 104. } else { 82. };
                    if d.length_squared() >= separation * separation {
                        continue;
                    }
                    let axis = Vec2::from_angle(other.angle).perp();
                    let outward = d.try_normalize().unwrap_or(axis);
                    for dir in [outward, axis, -axis, -outward] {
                        let p = b.pos() + dir * (separation - d.length()).min(320. * dt);
                        if clear(&self.board, p) && p.distance(other.pos()) > d.length() {
                            b.xy = p.to_array();
                            break;
                        }
                    }
                }
            }
        }
        for b in &r.boats {
            for (k, s) in b.seats.iter().enumerate() {
                if let Some(i) = s {
                    let f = self.fighters[*i as usize].as_mut().unwrap();
                    f.previous = f.pos;
                    f.pos = b.seat(k);
                    f.velocity = Vec2::from_angle(b.angle) * b.speed;
                    f.diving = false;
                    f.lift = 0.;
                    f.vertical_speed = 0.;
                }
            }
        }
    }
}
#[test]
fn landscapes_all_crossings() {
    let b = Ruin::Archipelago.board();
    let mut boats = fresh();
    for (i, gang) in chart().gangways.iter().enumerate() {
        let path = &chart().routes[i / 2].2;
        let berth = at(if i % 2 == 0 {
            path[0]
        } else {
            *path.last().unwrap()
        });
        let dock = at(*gang);
        assert!(!b.water(dock) && !b.blocked(dock, RADIUS) && berth.distance(dock) < 132.);
        assert!(
            (1..8).all(|k| !b.wall(cell(dock.lerp(berth, k as f32 / 8.)))),
            "dock {i}"
        );
    }
    let start = std::time::Instant::now();
    let mut longest = 0f32;
    for v in &mut boats {
        if v.line.is_none() {
            for n in 0..8 {
                let mut boat = v.clone();
                let dir = Vec2::from_angle(n as f32 * std::f32::consts::FRAC_PI_4);
                for _ in 0..180 {
                    boat.steer(&b, dir, 1. / 60.);
                    assert!(clear(&b, boat.pos()));
                }
            }
            continue;
        }
        let mut stops = 0;
        let mut time = 0.;
        for _ in 0..5000 {
            let back = v.back;
            v.shuttle(1. / 60.);
            let t = cell(v.pos());
            assert!(
                (-1..=1).all(|x| (-1..=1).all(|y| b.water(center(t + ivec2(x, y))))),
                "{:?} {t:?}",
                v.line
            );
            if v.wait <= 0. {
                time += 1. / 60.;
            }
            if back != v.back {
                stops += 1;
                longest = longest.max(time);
                time = 0.;
                if stops == 2 {
                    break;
                }
            }
        }
        assert_eq!(stops, 2);
    }
    println!(
        "20 round trips, max crossing {longest:.2}s, 120 helm bearings, {:?}",
        start.elapsed()
    );
}
