//! Absolute authority positions. Route data is shared, only visible seats go on the wire.
use super::*;
use crate::editor::board::cell;
use crate::editor::deck::Deck;
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
pub struct Chart {
    pub names: Vec<String>,
    pub gangways: Vec<[i32; 2]>,
    // berth, gangway, tender mooring in tile coordinates
    pub ports: Vec<[i32; 6]>,
    // Opening departure and one-way sailing time, in seconds.
    pub timetable: Vec<[f32; 2]>,
    pub routes: Vec<(usize, usize, Vec<[i32; 2]>)>,
}
// Ramp travel and safety margin are shared by collision, HUD and timetable.
pub const EXTEND: f32 = 0.5;
const MARGIN: f32 = 0.15;
pub const CLOSE: f32 = EXTEND + MARGIN;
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
    pub leg: u8,
    pub home: u8,
    pub xy: [f32; 2],
    pub angle: f32,
    pub speed: f32,
    pub wait: f32,
    pub back: bool,
    pub seats: [Option<u8>; 2],
    #[serde(skip)]
    idle: f32,
    sailing: f32,
    pub opening: bool,
}
impl Boat {
    pub fn pos(&self) -> Vec2 {
        Vec2::from_array(self.xy)
    }
    pub fn ring(&self) -> bool {
        self.line.is_some() && self.leg < 8
    }
    pub fn next(&self) -> usize {
        let (a, b, _) = &chart().routes[self.leg as usize];
        if self.back { *a } else { *b }
    }
    pub fn seat(&self, i: usize) -> Vec2 {
        debug_assert!(self.line.is_none());
        self.pos() + Vec2::from_angle(self.angle) * [15., -18.][i]
    }
    // Time until the next visit at a particular shore, including intermediate stops.
    pub fn eta(&self, stop: usize) -> Option<f32> {
        if self.line.is_none() || stop >= chart().gangways.len() {
            return None;
        }
        let leg = stop / 2;
        if self.ring() {
            if leg >= 8 {
                return None;
            }
            let next = (leg + stop % 2) % 8;
            let hops = (next + 7 + 8 - self.leg as usize) % 8;
            Some(
                self.wait - self.sailing + 30. * hops as f32 + chart().timetable[(next + 7) % 8][1],
            )
        } else if leg == self.leg as usize {
            let extra = if usize::from(self.back) == stop % 2 {
                30.
            } else {
                0.
            };
            Some(self.wait - self.sailing + extra + chart().timetable[leg][1])
        } else {
            None
        }
    }
    /// Outbound gangway and the side of the hull used after the upcoming turn.
    /// Freight shuttles reverse under power without turning the hull around.
    pub fn arrival(&self) -> Option<(usize, f32, f32)> {
        self.line?;
        let leg = self.leg as usize;
        let stop = 2 * leg + usize::from(self.back);
        let path = &chart().routes[leg].2;
        let (i, j) = if self.back {
            (0, 1)
        } else {
            (path.len() - 1, path.len() - 2)
        };
        let dir = (at(path[i]) - at(path[j])) * if self.back { -1. } else { 1. };
        let side = dir
            .perp_dot(at(chart().gangways[stop ^ 1]) - at(path[i]))
            .signum();
        Some((
            stop,
            side,
            self.wait + chart().timetable[leg][1] - self.sailing,
        ))
    }
    pub fn pier(&self) -> Vec2 {
        at(chart().gangways[2 * self.leg as usize + usize::from(self.back)])
    }
    pub fn gate(&self) -> Vec2 {
        let n = Vec2::from_angle(self.angle).perp();
        self.pos() + n * (self.pier() - self.pos()).dot(n).signum() * 76.
    }
    pub fn ramp(&self) -> f32 {
        if self.line.is_none() || self.wait <= 0. {
            return 0.;
        }
        let dwell = if self.opening {
            self.wait + 1.
        } else {
            30. - chart().timetable[if self.ring() {
                (self.leg as usize + 7) % 8
            } else {
                self.leg as usize
            }][1]
        };
        ((self.wait - MARGIN).min(dwell - self.wait) / EXTEND).clamp(0., 1.)
    }
    // The first dry tile is six cells from the centre. The telescoping
    // section spans water up to its near edge, then rests on the fixed lip.
    pub fn ramp_tip(&self) -> Option<Vec2> {
        let t = self.ramp();
        if t == 0. { return None; }
        let end = self.pier();
        if t == 1. { return Some(end); }
        let lip = end - (end - self.pos()).normalize() * 16.;
        Some(self.gate().lerp(lip, t))
    }
    pub fn deck(&self) -> Deck {
        Deck::new(
            self.pos(),
            self.angle,
            self.ramp_tip(),
            self.line.is_some() && !self.ring(),
        )
    }
    fn contains(&self, p: Vec2, border: f32) -> bool {
        if self.line.is_some() {
            return self.deck().holds(p);
        }
        let f = Vec2::from_angle(self.angle);
        let d = p - self.pos();
        d.dot(f).abs() < 40. + border && d.perp_dot(f).abs() < 19. + border
    }
    // A double-ended liner reverses thrust in port. Its hull never spins under
    // a gangway. Position comes from distance along the polyline, not frame count.
    pub(crate) fn shuttle(&mut self, dt: f32) {
        let id = self.leg as usize;
        let duration = chart().timetable[id][1];
        if self.wait >= dt {
            self.wait -= dt;
            self.speed = 0.;
            return;
        }
        self.opening = false;
        self.sailing += dt - self.wait;
        self.wait = 0.;
        let t = self.sailing.min(duration);
        let s = if t < 1.5 {
            t * t / 3.
        } else if duration - t < 1.5 {
            duration - 1.5 - (duration - t).powi(2) / 3.
        } else {
            t - 0.75
        };
        let path = &chart().routes[id].2;
        let length: f32 = path.windows(2).map(|w| at(w[0]).distance(at(w[1]))).sum();
        let frac = s / (duration - 1.5);
        let mut x = length * if self.back { 1. - frac } else { frac };
        self.speed = length / (duration - 1.5) * (t.min(duration - t) / 1.5).min(1.);
        for (j, w) in path.windows(2).enumerate() {
            let a = at(w[0]);
            let b = at(w[1]);
            let len = a.distance(b);
            if x <= len || j + 2 == path.len() {
                self.xy = a.lerp(b, (x / len).clamp(0., 1.)).to_array();
                let target = (b - a).to_angle();
                let turn = target - self.angle;
                self.angle += turn.sin().atan2(turn.cos()).clamp(-dt, dt);
                break;
            }
            x -= len;
        }
        if self.sailing >= duration {
            self.wait = 30. - self.sailing;
            self.sailing = 0.;
            self.speed = 0.;
            if self.ring() {
                self.leg = (self.leg + 1) % 8;
            } else {
                self.back = !self.back;
            }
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
pub(super) fn clear(b: &Board, p: Vec2) -> bool {
    let t = cell(p);
    (-2..=2).all(|x| {
        (-2..=2).all(|y| {
            let q = t + ivec2(x, y);
            b.in_bounds(q) && (b.water(center(q)) || (center(q) - p).abs().max_element() > 58.)
        })
    })
}
/// First boardable call, in seconds relative to the authoritative boat sample.
/// Paired ring endpoints share one quay. Cargo calls reverse at each end.
#[derive(Debug)]
pub struct Call {
    pub from: usize,
    pub to: usize,
    pub opens: f32,
    pub closes: f32,
    pub arrives: f32,
    pub following: f32,
    window: f32,
}

impl Call {
    /// First ramp window still open at the required boarding time.
    /// Both the four evenly spaced liners and cargo shuttles repeat at 60s.
    pub fn window_after(&self, ready: f32) -> (f32, f32) {
        if ready <= self.closes {
            return (self.opens, self.closes);
        }
        let extra = ((ready - self.following - self.window) / 60.).ceil().max(0.);
        let opens = self.following + extra * 60.;
        (opens, opens + self.window)
    }
}

pub fn call(boats: &[Boat], stop: usize) -> Option<Call> {
    let c = chart();
    let pier = at(*c.gangways.get(stop)?);
    let ring = stop < 16;
    let leg = if ring {
        (stop / 2 + stop % 2) % 8
    } else {
        stop / 2
    };
    let (a, b, _) = c.routes[leg];
    let (from, to) = if ring || stop % 2 == 0 {
        (a, b)
    } else {
        (b, a)
    };
    let incoming = if ring { (leg + 7) % 8 } else { leg };
    let dwell = 30. - c.timetable[incoming][1];
    let mut next = f32::INFINITY;
    let mut current = None;
    for v in boats {
        let Some(eta) = v.eta(stop) else {
            continue;
        };
        next = next.min(eta);
        if v.wait >= CLOSE && v.pier() == pier {
            let delay = if v.opening {
                0.
            } else {
                (EXTEND - dwell + v.wait).max(0.)
            };
            current = Some((delay, v.wait));
        }
    }
    if !next.is_finite() {
        return None;
    }
    let (opens, departs) = current.unwrap_or((next + EXTEND, next + dwell));
    Some(Call {
        from,
        to,
        opens,
        closes: departs - CLOSE,
        window: dwell - EXTEND - CLOSE,
        arrives: departs + c.timetable[leg][1],
        // Adjacent liners start two 30 s legs apart. A cargo round trip takes two legs.
        following: if current.is_some() {
            next + EXTEND
        } else {
            next + 60. + EXTEND
        },
    })
}

pub fn fresh() -> Vec<Boat> {
    let c = chart();
    let mut v = vec![];
    for (i, (a, _, path)) in c.routes.iter().enumerate() {
        if i < 8 && i % 2 == 1 {
            continue;
        }
        let back = false;
        let k = if back { path.len() - 1 } else { 0 };
        let leg = if back { k - 1 } else { 1 };
        v.push(Boat {
            line: Some(i as u8),
            leg: i as u8,
            home: *a as u8,
            xy: at(path[k]).to_array(),
            angle: ((at(path[leg]) - at(path[k])) * if back { -1. } else { 1. }).to_angle(),
            speed: 0.,
            wait: c.timetable[i][0],
            back,
            seats: [None; 2],
            idle: 0.,
            sailing: 0.,
            opening: true,
        });
    }
    for (i, &[x, y, _, _, u, vv]) in c.ports.iter().enumerate() {
        v.push(Boat {
            line: None,
            leg: 0,
            home: i as u8,
            xy: at([u, vv]).to_array(),
            angle: (at([x, y]) - at([u, vv])).to_angle(),
            speed: 0.,
            wait: 0.,
            back: false,
            seats: [None; 2],
            idle: 0.,
            sailing: 0.,
            opening: true,
        });
    }
    v
}
pub fn sync_decks(board: &mut Board, ships: &[Boat]) {
    board.deck_count = 0;
    for b in ships
        .iter()
        .filter(|v| v.line.is_some_and(|id| id < 20))
        .take(20)
    {
        board.decks[board.deck_count as usize] = b.deck();
        board.deck_count += 1;
    }
}
impl Battle {
    pub fn aboard(&self, p: Vec2) -> bool {
        self.board.on_cruise(p)
            || self.survival.iter().flat_map(|r| &r.boats).any(|v| {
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
        let max_dist = if self.board.deep(pos) {
            108.
        } else if self.board.shallow(pos) {
            132.
        } else {
            144.
        };
        self.survival
            .as_ref()?
            .boats
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.line.is_none()
                    && !self.board.on_cruise(pos)
                    && b.speed < 65.
                    && b.pos().distance(pos) < max_dist
                    && b.seats[..2].contains(&None)
                    && (1..6).all(|i| !self.board.wall(cell(pos.lerp(b.pos(), i as f32 / 6.))))
            })
            .min_by_key(|(_, b)| {
                ((b.pos().distance(pos) - Vec2::from_angle(b.angle).dot(aim) * 24.) * 10.) as i32
            })
            .map(|(i, _)| i)
    }
    pub fn toggle_boat(&mut self, slot: usize) -> Option<Vec2> {
        if self.airborne(slot) {return None;}
        let f = self.fighters[slot].as_ref()?;
        if f.hp <= 0. || self.prep_timer > 0. || f.lift > 0. || f.diving {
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
        let pilots: Vec<_> = r
            .boats
            .iter()
            .filter(|v| v.line.is_none())
            .flat_map(|v| v.seats.iter().flatten().copied())
            .collect();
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
                let old = b.deck();
                b.shuttle(dt);
                let new = b.deck();
                if old != new {
                    for (i, slot) in self.fighters.iter_mut().enumerate() {
                        let Some(f) = slot.as_mut().filter(|f| f.hp > 0.) else {
                            continue;
                        };
                        if pilots.contains(&(i as u8)) {
                            continue;
                        }
                        if old.holds(f.pos) {
                            let target = new.world(old.local(f.pos));
                            // Only walking relative to the deck interrupts treatment.
                            f.previous += target - f.pos;
                            f.pos = target;
                            f.diving = false;
                        } else if self.board.water(f.pos) && !old.walkway(f.pos) {
                            f.pos = new.part_water(f.pos);
                        }
                    }
                    let carry = |p: &mut Vec2| {
                        if old.holds(*p) {
                            *p = new.world(old.local(*p));
                        }
                    };
                    for grenade in &mut self.grenades.active {
                        if grenade.stopped || grenade.height <= 1. {
                            carry(&mut grenade.pos);
                        }
                    }
                    for fire in &mut self.grenades.fires {
                        carry(&mut fire.origin);
                        for patch in &mut fire.patches {
                            carry(&mut patch.pos);
                        }
                    }
                    for drop in &mut self.drops {
                        if old.holds(drop.pos) {
                            let target = new.world(old.local(drop.pos));
                            drop.origin += target - drop.pos;
                            drop.pos = target;
                        }
                    }
                }
            } else {
                if b.seats[0].is_none() {
                    b.seats.swap(0, 1)
                }
                let input = b.seats[0].map_or(Vec2::ZERO, |i| {
                    let idx = usize::from(i);
                    if idx < guards::FIRST
                        && self.fighters[idx]
                            .as_ref()
                            .is_some_and(|f| f.slot.role.is_bot())
                    {
                        r.bot_helms[idx]
                    } else if self.server_authoritative {
                        self.human_inputs[idx].unwrap_or_default().movement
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
        sync_decks(&mut self.board, &r.boats);
        // Scheduled ferries have priority. Move a launch sideways into open
        // water at a crossing, never lock two pilots in a mutual hard stop.
        for i in 0..r.boats.len() {
            let (traffic, rest) = r.boats.split_at_mut(i);
            let b = &mut rest[0];
            if b.line.is_none() {
                for other in traffic {
                    let d = b.pos() - other.pos();
                    // Round the elongated ferry to a capsule only for small-boat
                    // avoidance. A bounding circle would push moored launches ashore.
                    let d = if other.line.is_some() {
                        let axis = other.deck().axis();
                        d - axis * d.dot(axis).clamp(-143., 160.)
                    } else { d };
                    let separation = if other.line.is_some() { 141. } else { 82. };
                    if d.length_squared() >= separation * separation {
                        continue;
                    }
                    let axis = Vec2::from_angle(other.angle).perp();
                    let outward = d.try_normalize().unwrap_or(axis);
                    for dir in [outward, axis, -axis, -outward] {
                        let p = b.pos() + dir * (separation - d.length()).min(700. * dt);
                        if clear(&self.board, p) && (p-b.pos()+d).length_squared() > d.length_squared() {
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
        assert!(!b.water(dock) && !b.blocked(dock, RADIUS) && berth.distance(dock) < 236.);
        assert!(
            (1..8).all(|k| !b.wall(cell(dock.lerp(berth, k as f32 / 8.)))),
            "dock {i}"
        );
    }
    let start = std::time::Instant::now();
    let mut longest = 0f32;
    let mut minimum = f32::INFINITY;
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
        let expected = if v.ring() { 8 } else { 2 };
        for _ in 0..16000 {
            let back = (v.back, v.leg);
            let last = v.angle;
            v.shuttle(1. / 60.);
            assert!((last-v.angle).abs() <= 0.01668);
            if v.ramp() > 0. {
                assert_eq!(v.speed, 0.);
                let pier = v.pier() - v.pos();
                assert!((pier.length()-192.).abs()<0.01 && pier.dot(v.deck().axis()).abs()<0.01,
                    "berth {} back {} {:?} angle {}", v.leg,v.back,pier,v.angle);
                assert_eq!(v.deck().walkway(v.pier()),v.ramp()==1.);
                let tip = v.ramp_tip().unwrap();
                let axis = pier.normalize();
                assert!(v.deck().walkway(tip - axis));
                assert!(!v.deck().walkway(tip + axis));
            }
            let t = cell(v.pos());
            // Keep the original clear 150 px turning basin. Beyond it,
            // test the actual hull and a margin against each dry tile.
            let d = v.deck();
            let f = d.axis();
            let hull = d.hull();
            for y in -9..=9 {
                for x in -9..=9 {
                    let q = center(t + ivec2(x, y));
                    if ((q - v.pos()).abs() - Vec2::splat(16.))
                        .max(Vec2::ZERO)
                        .length()
                        < 150.
                    {
                        assert!(b.water(q), "sweep {:?} {q:?}", v.line);
                    }
                    if b.water(q) || q.distance(v.pos()) > 268. { continue; }
                    let local = d.local(q);
                    // Separating-axis theorem, including both tile normals.
                    let delta = q - v.pos();
                    let mut gap = f32::NEG_INFINITY;
                    for axis in [Vec2::X, Vec2::Y] {
                        let n = axis * axis.dot(delta).signum();
                        let support = hull.iter().map(|&p| n.dot(f.rotate(p.into())))
                            .fold(f32::NEG_INFINITY, f32::max);
                        gap = gap.max(delta.dot(n) - support - 16.);
                    }
                    for j in 0..hull.len() {
                        let a = Vec2::from(hull[j]);
                        let e = Vec2::from(hull[(j + 1) % hull.len()]) - a;
                        let n = -e.normalize().perp();
                        let half = f.rotate(n).abs() * 16.;
                        gap = gap.max((local-a).dot(n) - half.x - half.y);
                    }
                    minimum = minimum.min(gap);
                    assert!(gap > 8., "line {:?} leg {} back {} {:?} margin {gap}",v.line,v.leg,v.back,cell(q));
                }
            }
            assert!(
                (-1..=1).all(|x| (-1..=1).all(|y| b.water(center(t + ivec2(x, y))))),
                "{:?} {t:?}",
                v.line
            );
            if v.wait <= 0. {
                time += 1. / 60.;
            }
            if back != (v.back, v.leg) {
                assert!(v.wait > 6.);
                // Test after the automatic gangway has fully extended.
                assert!(v.ramp()<0.04);
                v.shuttle(0.6);
                assert_eq!(v.ramp(),1.);
                let dock = v.pier();
                let axis = v.deck().axis();
                // Centre and both passing lanes must admit a full player,
                // including across the shore seam, in both directions.
                for lane in [-15., 0., 15.] {
                    let shore = dock + axis * lane;
                    let deck = v.gate() + axis * lane - (dock - v.pos()).normalize() * 16.;
                    for (from,to) in [(shore,deck),(deck,shore)] {
                        for j in 0..=96 {
                            let p = from.lerp(to,j as f32/96.);
                            assert!(!b.blocked(p,RADIUS) && !v.deck().solid(p,RADIUS));
                            assert!(v.deck().walkway(p) || v.deck().holds(p) || !b.water(p));
                        }
                    }
                }
                for k in 0..=48 {
                    let q = dock.lerp(v.pos(), k as f32 / 48.);
                    if v.deck().holds(q) {
                        assert!(!v.deck().solid(q, RADIUS));
                        break;
                    }
                    assert!(
                        v.deck().walkway(q) && !b.blocked(q, RADIUS),
                        "ramp {:?} {q:?}",
                        v.line
                    );
                }
                stops += 1;
                longest = longest.max(time);
                time = 0.;
                if stops == expected {
                    break;
                }
            }
        }
        assert_eq!(stops, expected);
    }
    println!(
        "4 circuits and 4 round trips, max crossing {longest:.2}s, shore margin {minimum:.2}px, 120 helm bearings, {:?}",
        start.elapsed()
    );
}

#[test]
fn landscapes_every_timetable_window_matches_physical_gangways() {
    let mut v = fresh();
    assert!(call(&[], 0).is_none() && call(&v, 24).is_none());
    let dt = 1. / 60.;
    let mut visits = [0; 24];
    let mut previous = [false; 24];
    let mut predictions: [Option<f32>; 24] = [None; 24];
    let mut landings = Vec::new();
    for frame in 0..=60 * 300 {
        let now = frame as f32 * dt;
        for (stop, &p) in chart().gangways.iter().enumerate() {
            let c = call(&v, stop).unwrap();
            let on = v.iter().position(|b| b.ramp() == 1. && b.pier() == at(p));
            assert_eq!(
                on.is_some(),
                c.opens <= 0. && c.closes >= 0.,
                "{frame} {stop} {c:?}"
            );
            assert!(c.opens < c.following && c.closes < c.arrives);
            if let Some(i) = on {
                assert_eq!(c.to, v[i].next());
                if !previous[stop] {
                    visits[stop] += 1;
                    if let Some(eta) = predictions[stop] {
                        assert!((now - eta).abs() < 0.04, "{stop} {now} {eta}");
                    }
                    predictions[stop] = Some(now + c.following);
                    let (_, side, remaining) = v[i].arrival().unwrap();
                    assert!((remaining - c.arrives).abs() < 0.001);
                    landings.push((now + c.arrives, i, c.to, side));
                }
            }
            previous[stop] = on.is_some();
        }
        landings.retain(|&(eta, i, to, side)| {
            if now < eta + dt {
                return true;
            }
            assert_eq!(v[i].deck().local(v[i].pier()).y.signum(), side);
            assert!(
                v[i].wait > 0.
                    && v[i].pier() == at(chart().gangways[if to < 8 { 2 * to } else { to + 8 }])
            );
            false
        });
        for b in v.iter_mut().filter(|v| v.line.is_some()) {
            b.shuttle(dt);
        }
    }
    assert!(visits.iter().all(|&n| n >= 5), "{visits:?}");
}
