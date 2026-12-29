//! Transport flight and player-controlled insertion. Heights are metres,
//! horizontal positions are world pixels. No client supplies a landing point.
use super::*;
use crate::{arena::PLAYER_RADIUS, editor::board::cell};
use serde::{Deserialize, Serialize};

pub const ALTITUDE: f32 = 720.;
pub const AUTO_OPEN: f32 = 126.;
pub const DURATION: f32 = 28.;
pub const ARM_DELAY: f32 = 0.45;
const FINAL: f32 = 10.;
#[cfg(any(feature = "client", test))]
pub(crate) mod navigation;
#[cfg(any(feature = "client", test))]
pub(crate) mod sites;

fn rates(open: bool, dive: bool) -> (f32, f32) {
    match (open, dive) {
        (false, true) => (165., 137.),
        (false, false) => (314., 66.),
        (true, true) => (117., 34.),
        (true, false) => (184., 18.),
    }
}

fn acceleration(open: bool) -> f32 {
    if open { 760. } else { 995. }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Cabin,
    Freefall,
    Canopy,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Jumper {
    pub slot: u8,
    pub phase: Phase,
    pub xy: [f32; 2],
    pub velocity: [f32; 2],
    pub altitude: f32,
    pub elapsed: f32,
    pub guide: Option<[f32; 2]>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Flight {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub clock: f32,
    pub crew: Vec<Jumper>,
}
#[derive(Default, Clone, Copy)]
pub struct Stick {
    pub axis: Vec2,
    pub jump: bool,
    pub dive: bool,
}

fn safe(b: &Board, t: IVec2) -> bool {
    let p = center(t);
    b.in_bounds(t)
        && t.min_element() >= 4
        && t.max_element() < 380
        && !b.blocked(p, PLAYER_RADIUS)
        && !b.water(p)
        && !b.on_cruise(p)
        && !matches!(b.material(t.x, t.y), b'i' | b'd' | b'G' | b'=')
}
// While over a roof, canal or inlet, don't turn a pilot back toward the
// nearest bank if the current heading can still clear it. Use only stick
// direction and public terrain. A private map pin never steers the pilot.
fn clear_ahead(b: &Board, pos: Vec2, axis: Vec2, reach: f32) -> bool {
    let Some(dir) = axis.try_normalize() else { return false };
    let mut distance = reach;
    while distance > 0. {
        if safe(b, cell(pos + dir * distance)) {
            return true;
        }
        distance -= TILE * 0.4;
    }
    false
}

fn approach(b: &Board, p: Vec2, avoid: &[Vec2]) -> Vec2 {
    let t = cell(p);
    for r in 0i32..384 {
        let mut best = None;
        let mut score = f32::MAX;
        for x in -r..=r {
            for y in [r - x.abs(), x.abs() - r] {
                let q = t + ivec2(x, y);
                if !safe(b, q) {
                    continue;
                }
                let u = center(q);
                if avoid
                    .iter()
                    .any(|v| v.distance_squared(u) < (RADIUS * 2. + 3.).powi(2))
                {
                    continue;
                }
                let d = u.distance_squared(p);
                if d < score {
                    best = Some(u);
                    score = d;
                }
            }
        }
        if let Some(q) = best {
            return q;
        }
    }
    unreachable!("surveyed map has no safe landing site")
}
impl Flight {
    pub fn new(board: &Board, seed: u64) -> Self {
        let mut roll = Roll(seed ^ 0x6172_6368_c1a5_b27e);
        let axis = Vec2::from_angle((roll.next() % 360) as f32 * std::f32::consts::TAU / 360.);
        let mid = Vec2::splat(board.size() * 0.5)
            + axis.perp() * ((roll.next() % 71) as f32 - 35.) * TILE;
        let end = |d: Vec2| {
            let mut p = mid;
            for _ in 0..384 {
                let q = p + d * TILE;
                if q.min_element() < 19. * TILE || q.max_element() > 365. * TILE {
                    break;
                }
                p = q;
            }
            approach(board, p, &[]).to_array()
        };
        Self {
            from: end(-axis),
            to: end(axis),
            clock: 0.,
            crew: vec![],
        }
    }
    pub fn plane(&self) -> Vec2 {
        Vec2::from_array(self.from).lerp(Vec2::from_array(self.to), (self.clock / DURATION).min(1.))
    }
    pub fn axis(&self) -> Vec2 {
        (Vec2::from_array(self.to) - Vec2::from_array(self.from)).normalize()
    }
    pub fn rider(&self, i: usize) -> Option<&Jumper> {
        self.crew.iter().find(|a| a.slot as usize == i)
    }
    pub fn board(&mut self, i: usize) {
        self.crew.push(Jumper {
            slot: i as u8,
            phase: Phase::Cabin,
            xy: self.from,
            velocity: [0.; 2],
            altitude: ALTITUDE,
            elapsed: 0.,
            guide: None,
        });
    }
}
impl Jumper {
    pub fn pos(self) -> Vec2 {
        Vec2::from_array(self.xy)
    }
    // Both prediction and authority use the same acceleration, air brake and
    // boundary clamp. Only the authority commits the final contact.
    pub fn advance(
        &mut self,
        dt: f32,
        plane: Vec2,
        end: bool,
        input: Stick,
        b: &Board,
        avoid: &[Vec2],
    ) -> bool {
        if self.phase == Phase::Cabin {
            self.xy = plane.to_array();
            if input.jump || end {
                self.phase = Phase::Freefall;
            }
            return false;
        }
        self.elapsed += dt;
        if self.phase == Phase::Freefall
            && (self.altitude <= AUTO_OPEN || (self.elapsed >= ARM_DELAY && input.jump))
        {
            self.phase = Phase::Canopy;
        }
        let opened = self.phase == Phase::Canopy;
        let (speed, sink) = rates(opened, input.dive);
        let p = self.pos();
        let mut desired = input.axis.clamp_length_max(1.) * speed;
        let mut sink = sink;
        if opened
            && self.guide.is_none()
            && self.altitude < 105.
            && (self.altitude < FINAL
                || (!safe(b, cell(p))
                    && !clear_ahead(b, p, input.axis, (self.altitude - FINAL) * speed / sink)))
        {
            let q = approach(b, p, avoid);
            // Preserve steering over obstacles that can be cleared before
            // touchdown. Commit earlier over the open sea, at a finite speed.
            if self.altitude < FINAL || q.distance(p) + 68. > self.altitude * speed / sink {
                self.guide = Some(q.to_array());
            }
        }
        let mut v = Vec2::from_array(self.velocity);
        if let Some(target) = self.guide {
            let mut q = Vec2::from_array(target);
            if avoid
                .iter()
                .any(|o| o.distance_squared(q) < (RADIUS * 2. + 3.).powi(2))
                || !safe(b, cell(q))
            {
                q = approach(b, q, avoid);
                self.guide = Some(q.to_array());
            }
            let delta = q - p;
            let limit: f32 = if delta.length() > 5. * TILE {
                238.
            } else {
                178.
            };
            desired = delta.normalize_or_zero() * limit.min(delta.length() / dt.max(0.001));
            sink = sink.min((self.altitude * limit / (delta.length() + 8.)).max(1.));
            v = desired;
        } else {
            v += (desired - v).clamp_length_max(dt * acceleration(opened));
        }
        let pos = (p + v * dt).clamp(Vec2::splat(4.5 * TILE), Vec2::splat(board_limit(b)));
        self.xy = pos.to_array();
        self.velocity = v.to_array();
        self.altitude = (self.altitude - sink * dt).max(0.);
        self.altitude <= 0.
            && safe(b, cell(pos))
            // The ground controller remembers this exact point on its first
            // frame. A tile centre fitting does not guarantee a human fits
            // near the edge of that tile, especially under a tree canopy.
            && !b.blocked(pos, PLAYER_RADIUS)
            && avoid
                .iter()
                .all(|q| q.distance_squared(pos) >= (RADIUS * 2. + 2.).powi(2))
    }
}
fn board_limit(b: &Board) -> f32 {
    b.size() - 4.5 * TILE
}

impl Battle {
    pub fn begin_airlift(&mut self) {
        if self.survival.is_none() || self.board.survey().is_none() || self.prep_timer <= 0. {
            return;
        }
        self.deploy_survival(21.);
        self.selected_spawn.fill(None);
        let r = self.survival.as_mut().unwrap();
        let mut route = Flight::new(&self.board, r.seed);
        for (i, f) in self.fighters.iter_mut().enumerate() {
            let Some(f) = f
                .as_mut()
                .filter(|f| f.slot.role == Role::Human && f.hp > 0.)
            else {
                continue;
            };
            route.board(i);
            f.pos = route.plane();
            f.previous = f.pos;
            f.camera_offset = initial_camera_offset(f.pos, self.board.size());
        }
        r.flight = Some(route);
    }
    pub fn flight(&self) -> Option<&Flight> {
        self.survival.as_ref()?.flight.as_ref()
    }
    pub fn airborne(&self, i: usize) -> bool {
        self.flight().is_some_and(|r| r.rider(i).is_some())
    }
    pub fn local_in_air(&self) -> bool {
        self.inventory_owner().is_some_and(|i| self.airborne(i))
    }
    pub(crate) fn step_airlift(&mut self, dt: f32) {
        let Some(mut route) = self.survival.as_mut().and_then(|r| r.flight.take()) else {
            return;
        };
        route.clock += dt;
        let plane = route.plane();
        let end = route.clock >= DURATION;
        let mut avoid: Vec<_> = self
            .fighters
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                f.as_ref()
                    .filter(|f| f.hp > 0. && route.rider(i).is_none())
                    .map(|f| f.pos)
            })
            .collect();
        let mut requests = Vec::new();
        route.crew.retain_mut(|a| {
            let i = a.slot as usize;
            let Some(f) = self.fighters[i].as_mut().filter(|f| f.hp > 0.) else {
                return false;
            };
            let input = self.human_inputs[i].take().unwrap_or_default();
            let stick = Stick {
                axis: input.movement,
                jump: input.jump,
                dive: input.run,
            };
            let landed = a.advance(dt, plane, end, stick, &self.board, &avoid);
            f.pos = a.pos();
            f.previous = f.pos;
            f.velocity = Vec2::ZERO;
            f.camera_offset = initial_camera_offset(f.pos, self.board.size());
            if landed {
                avoid.push(f.pos);
            } else if self.server_authoritative {
                requests.push((
                    i,
                    BotInput {
                        movement: input.movement,
                        run: input.run,
                        ..Default::default()
                    },
                ));
            }
            !landed
        });
        if !route.crew.is_empty() {
            self.survival.as_mut().unwrap().flight = Some(route);
        }
        for (i, u) in requests {
            self.human_inputs[i] = Some(u);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Controls, Game};
    #[test]
    fn airlift_frost_root_requires_human_clearance() {
        let board = crate::editor::ruins::Ruin::Frost.board();
        // Real 16-seat UDP, seed 8729998614641159858, slot 13.
        let contact = vec2(5611.3384, 976.09875);
        assert!(safe(&board, cell(contact)));
        assert!(!board.blocked(contact, RADIUS) && board.blocked(contact, PLAYER_RADIUS));
        let mut route = Flight::new(&board, 8729998614641159858);
        route.board(13);
        let mut pilot = route.crew[0];
        pilot.phase = Phase::Canopy;
        pilot.altitude = 0.;
        pilot.guide = Some(center(cell(contact)).to_array());
        let dir = (center(cell(contact)) - contact).normalize();
        pilot.xy = (contact - dir * 178. / 60.).to_array();
        let input = Stick {
            jump: false,
            dive: true,
            axis: Vec2::ZERO,
        };
        assert!(!pilot.advance(1. / 60., Vec2::ZERO, false, input, &board, &[]));
        assert!(contact.distance(pilot.pos()) < 0.01);
        for _ in 0..32 {
            if pilot.advance(1. / 60., Vec2::ZERO, false, input, &board, &[]) {
                assert!(!board.blocked(pilot.pos(), PLAYER_RADIUS));
                assert!(contact.distance(pilot.pos()) < 32.);
                return;
            }
        }
        panic!("touchdown did not clear the obstacle");
    }

    #[test]
    fn airlift_controlled_paths() {
        for ruin in [Ruin::Archipelago, Ruin::Delta, Ruin::Frost] {
            let board = ruin.board();
            let mut latest = 0f32;
            let mut shifts = 0f32;
            let seeds =
                128 + std::env::var("AIRLIFT_EXTRA_SEEDS").map_or(0, |v| v.parse::<u64>().unwrap());
            for seed in 0..seeds {
                let mut flight = Flight::new(&board, seed);
                assert_eq!(flight.from, Flight::new(&board, seed).from);
                assert!(flight.plane().distance(Vec2::from_array(flight.to)) > 225. * TILE);
                flight.board(0);
                let mut results = Vec::new();
                for mode in 0..5 {
                    let mut a = flight.crew[0];
                    let at = seed as f32 % 26.;
                    let p = Vec2::from_array(flight.from)
                        .lerp(Vec2::from_array(flight.to), at / DURATION);
                    let dir = Vec2::from_angle(seed as f32 * 0.349);
                    let mut done = false;
                    for tick in 0..5400 {
                        let input = Stick {
                            jump: (mode != 4 && tick == 0) || mode == 2 && tick == 40,
                            axis: if mode >= 3 { Vec2::ZERO } else { dir },
                            dive: mode == 0,
                        };
                        let last = a.pos();
                        let at_end = mode == 4;
                        done = a.advance(
                            1. / 60.,
                            if at_end {
                                Vec2::from_array(flight.to)
                            } else {
                                p
                            },
                            at_end,
                            input,
                            &board,
                            &[],
                        );
                        if tick > 0 {
                            assert!(
                                last.distance(a.pos()) < 5.3,
                                "{ruin:?} {seed} {mode} {tick}"
                            );
                        }
                        if done {
                            break;
                        }
                    }
                    assert!(done, "{ruin:?} seed={seed} {mode} {a:?}");
                    assert!(safe(&board, cell(a.pos())));
                    latest = latest.max(a.elapsed);
                    results.push(a);
                }
                assert!(results[2].elapsed > results[0].elapsed);
                shifts += results[2].pos().distance(results[0].pos()) / TILE;
            }
            println!(
                "{ruin:?}: {} trajectories, longest descent {latest:.2}s, mean separation {:.2} tiles",
                seeds * 5,
                shifts / seeds as f32
            );
        }
    }
    #[test]
    fn airlift_landing_and_restart() {
        for ruin in [Ruin::Archipelago, Ruin::Delta, Ruin::Frost] {
            let mut g = Box::new(Game::for_map(solo_on(ruin)));
            let b = g.battle.as_mut().unwrap();
            b.begin_airlift();
            let f = b.flight().unwrap();
            let angle = f.axis();
            let mut points = vec![Vec2::splat(0.), Vec2::splat(384. * TILE), f.plane()];
            points.extend(b.board.house_doors().iter().take(8).map(|&t| center(t)));
            points.extend(b.survival.as_ref().unwrap().boats.iter().map(|v| v.pos()));
            if ruin == Ruin::Frost {
                points.push(center(
                    (4..380)
                        .flat_map(|x| (4..380).map(move |y| ivec2(x, y)))
                        .find(|&t| b.board.ice(t))
                        .unwrap(),
                ));
            }
            for p in points {
                let mut occupied = Vec::new();
                for i in 0..12 {
                    let mut a = f.crew[0];
                    a.phase = Phase::Canopy;
                    a.altitude = 8.;
                    a.xy = p
                        .clamp(Vec2::splat(TILE * 4.5), Vec2::splat(board_limit(&b.board)))
                        .to_array();
                    let mut done = false;
                    for _ in 0..2400 {
                        let last = a.pos();
                        done = a.advance(
                            1. / 60.,
                            angle,
                            false,
                            Stick::default(),
                            &b.board,
                            &occupied,
                        );
                        assert!(last.distance(a.pos()) < 4.1);
                        if done {
                            break;
                        }
                    }
                    assert!(
                        done && !b.board.water(a.pos())
                            && !b.aboard(a.pos())
                            && !b.board.blocked(a.pos(), RADIUS),
                        "{ruin:?} {p:?} {i} {a:?}"
                    );
                    assert!(occupied.iter().all(|q| q.distance(a.pos()) > 2. * RADIUS));
                    occupied.push(a.pos());
                }
            }
            let Map::Skirmish(s) = g.restart_map() else {
                panic!()
            };
            assert_eq!(s.board.survey(), ruin.board().survey());
        }
    }
    #[test]
    fn airlift_normal_controls() {
        for server in [false, true] {
            let mut g = Box::new(Game::for_map(solo_on(Ruin::Archipelago)));
            let b = g.battle.as_mut().unwrap();
            if server {
                b.enable_server_authoritative();
            }
            b.begin_airlift();
            let mut landed = false;
            for tick in 0..3600 {
                let jump = tick == 390 || tick == 391;
                if server {
                    g.battle.as_mut().unwrap().set_slot_input(
                        0,
                        BotInput {
                            movement: Vec2::X,
                            jump,
                            run: true,
                            interact: true,
                            pressed: true,
                            held: true,
                            ..Default::default()
                        },
                    );
                }
                g.update_step(
                    1. / 60.,
                    Controls {
                        movement: Vec2::X,
                        jump,
                        run: true,
                        attack: true,
                        attack_pressed: true,
                        pick_up: true,
                        ..Default::default()
                    },
                    false,
                    false,
                );
                let b = g.battle.as_ref().unwrap();
                assert!(!b.is_finished() && b.survivors() == 1);
                let f = b.fighters[0].as_ref().unwrap();
                assert_eq!(f.hp, max_hp());
                if !server {
                    assert_eq!(f.pos, g.player.pos);
                }
                assert!(f.inventory.items.is_empty() && f.loadout.active_weapon().is_none());
                if !b.airborne(0) {
                    assert!(safe(&b.board, cell(f.pos)));
                    landed = true;
                    break;
                }
                if tick == 399 {
                    assert_eq!(b.flight().unwrap().crew[0].phase, Phase::Freefall);
                }
            }
            assert!(landed);
        }
    }
}
