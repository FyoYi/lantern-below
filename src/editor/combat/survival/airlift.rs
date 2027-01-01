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
pub(crate) mod navigation;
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

fn wrap_angle(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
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
    pub heading: f32,
    pub bank: f32,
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
    pub aim: Option<Vec2>,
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
        let heading = self.axis().to_angle();
        self.crew.push(Jumper {
            slot: i as u8,
            phase: Phase::Cabin,
            xy: self.from,
            velocity: [0.; 2],
            altitude: ALTITUDE,
            elapsed: 0.,
            guide: None,
            heading,
            bank: 0.,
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
            self.bank = 0.;
            if let Some(dir) = input.aim.and_then(|v| v.try_normalize()) {
                self.heading = dir.to_angle();
            }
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
        let (speed, mut sink) = rates(opened, input.dive);
        let p = self.pos();
        let (mut desired, steer_dir, vel_rate) =
            if let Some(mouse_dir) = input.aim.and_then(|v| v.try_normalize()) {
                // Mouse controls facing heading; W accelerates forward, S air-brakes/flares,
                // A/D rolls the body/canopy to induce a smooth natural banking curve.
                let forward_in = (-input.axis.y).clamp(0., 1.);
                let brake_in = input.axis.y.clamp(0., 1.);
                let roll_in = input.axis.x.clamp(-1., 1.);

                let target_heading = mouse_dir.to_angle();
                let err = wrap_angle(target_heading - self.heading);
                let yaw_k = if opened { 5.8 } else { 7.8 };
                let yaw_step = err * (1.0 - (-yaw_k * dt).exp());
                let max_yaw = if opened { 4.2 } else { 5.8 } * dt;
                self.heading = wrap_angle(self.heading + yaw_step.clamp(-max_yaw, max_yaw));

                let target_bank = if roll_in.abs() > 0.01 {
                    roll_in
                } else {
                    (err / 0.95).clamp(-0.32, 0.32)
                };
                let bank_k = if opened { 6.8 } else { 8.8 };
                let bank_step = (target_bank - self.bank) * (1.0 - (-bank_k * dt).exp());
                let max_bank_step = if opened { 5.0 } else { 6.4 } * dt;
                self.bank = (self.bank + bank_step.clamp(-max_bank_step, max_bank_step))
                    .clamp(-1., 1.);

                let max_deflect = if opened { 0.92 } else { 0.82 };
                let flight_dir = Vec2::from_angle(self.heading + self.bank * max_deflect);

                let speed_ratio = if brake_in > 0.01 {
                    let neutral = if opened { 0.42 } else { 0.30 };
                    let min_ratio = if opened { 0.06 } else { 0.10 };
                    if opened {
                        sink *= 1.0 - 0.14 * brake_in;
                    }
                    neutral + (min_ratio - neutral) * brake_in
                } else if forward_in > 0.01 {
                    let neutral = if opened { 0.42 } else { 0.30 };
                    let full = 1.0 - 0.08 * self.bank.abs();
                    neutral + (full - neutral) * forward_in
                } else if roll_in.abs() > 0.01 {
                    0.72 * (1.0 - 0.06 * self.bank.abs())
                } else if opened {
                    0.42
                } else {
                    0.30
                };

                let vel_k = if brake_in > 0.01 {
                    if opened { 5.8 } else { 6.5 }
                } else if self.bank.abs() > 0.15 {
                    if opened { 3.8 } else { 4.4 }
                } else if opened {
                    4.6
                } else {
                    5.4
                };
                (flight_dir * (speed * speed_ratio), flight_dir, Some(vel_k))
            } else {
                let d = input.axis.clamp_length_max(1.) * speed;
                if d.length_squared() >= 1. {
                    self.heading = d.to_angle();
                }
                self.bank *= (-6.0 * dt).exp();
                (d, input.axis, None)
            };
        if opened
            && self.guide.is_none()
            && self.altitude < 105.
            && (self.altitude < FINAL
                || (!safe(b, cell(p))
                    && !clear_ahead(b, p, steer_dir, (self.altitude - FINAL) * speed / sink)))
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
            if v.length_squared() >= 1. {
                self.heading = v.to_angle();
            }
            self.bank *= (-6.0 * dt).exp();
        } else if let Some(vel_k) = vel_rate {
            let blend = 1.0 - (-vel_k * dt).exp();
            v += (desired - v) * blend;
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
        for (i, f) in self.fighters[..guards::FIRST].iter_mut().enumerate() {
            let Some(f) = f.as_mut().filter(|f| f.hp > 0.) else {
                continue;
            };
            route.board(i);
            f.pos = route.plane();
            f.previous = f.pos;
            f.camera_offset = initial_camera_offset(f.pos, self.board.size());
        }
        bots::plan_bot_drops(
            &self.board,
            &route,
            &self.fighters,
            &self.rules.teams,
            r.seed,
            &mut r.bot_ai,
        );
        if let Some(survey) = self.board.survey() {
            let homes: Vec<crate::bots::survival_sdk::HouseSite> = sites::approaches(survey)
                .iter()
                .enumerate()
                .map(|(index, s)| crate::bots::survival_sdk::HouseSite {
                    index,
                    home: s.home,
                    door: s.door,
                    pad: s.pad,
                })
                .collect();
            let mut team_targets: std::collections::HashMap<u8, Vec<Vec2>> =
                std::collections::HashMap::new();
            for i in 0..guards::FIRST {
                if let Some(ctrl) = r.custom_bots[i].as_mut() {
                    let team = self.rules.teams[i];
                    let allies = team_targets.get(&team).map(Vec::as_slice).unwrap_or(&[]);
                    let view = crate::bots::survival_sdk::AirliftPlanView {
                        slot: i,
                        team,
                        seed: r.seed,
                        survey,
                        board: &self.board,
                        flight: &route,
                        homes: &homes,
                        ally_targets: allies,
                    };
                    if let Some(pad) = ctrl.plan_drop(&view) {
                        r.bot_ai[i].drop_target = Some(pad);
                    }
                    if let Some(pad) = r.bot_ai[i].drop_target {
                        team_targets.entry(team).or_default().push(pad);
                    }
                }
            }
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
        let mut bot_ai = std::mem::take(&mut self.survival.as_mut().unwrap().bot_ai);
        let mut custom_bots = std::mem::replace(
            &mut self.survival.as_mut().unwrap().custom_bots,
            std::array::from_fn(|_| None),
        );
        let route_ref = Flight {
            from: route.from,
            to: route.to,
            clock: route.clock,
            crew: Vec::new(),
        };
        route.crew.retain_mut(|a| {
            let i = a.slot as usize;
            let Some(f) = self.fighters[i].as_mut().filter(|f| f.hp > 0.) else {
                return false;
            };
            let is_bot = f.slot.role.is_bot();
            let (stick, saved_input) = if is_bot && i < guards::FIRST {
                if let Some(ctrl) = custom_bots[i].as_mut() {
                    let view = crate::bots::survival_sdk::AirliftView {
                        slot: i,
                        team: self.rules.teams[i],
                        dt,
                        flight: &route_ref,
                        jumper: *a,
                        planned_target: bot_ai[i].drop_target,
                        board: &self.board,
                    };
                    (ctrl.drive_airlift(&view), None)
                } else {
                    (bots::bot_airlift_stick(&route_ref, a, &mut bot_ai[i]), None)
                }
            } else {
                let input = self.human_inputs[i].take().unwrap_or_default();
                let stick = Stick {
                    axis: input.movement,
                    aim: input.aim.try_normalize(),
                    jump: input.jump,
                    dive: input.run,
                };
                (stick, Some(input))
            };
            let landed = a.advance(dt, plane, end, stick, &self.board, &avoid);
            f.pos = a.pos();
            f.previous = f.pos;
            f.velocity = Vec2::ZERO;
            f.air_velocity = Vec2::ZERO;
            f.ice_velocity = Vec2::ZERO;
            f.camera_offset = initial_camera_offset(f.pos, self.board.size());
            if landed {
                avoid.push(f.pos);
            } else if self.server_authoritative
                && let Some(input) = saved_input
            {
                requests.push((
                    i,
                    BotInput {
                        movement: input.movement,
                        aim: input.aim,
                        run: input.run,
                        ..Default::default()
                    },
                ));
            }
            !landed
        });
        let round = self.survival.as_mut().unwrap();
        round.bot_ai = bot_ai;
        round.custom_bots = custom_bots;
        if !route.crew.is_empty() {
            round.flight = Some(route);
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
            aim: None,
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
                            aim: None,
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

    #[test]
    fn airlift_mouse_roll_and_brake_dynamics() {
        let board = Ruin::Delta.board();
        let mut route = Flight::new(&board, 42);
        route.board(0);
        let mut j = route.crew[0];
        let dt = 1. / 60.;
        let north = -Vec2::Y;

        // 1. Exit cabin facing north (mouse straight up) and press W to accelerate forward.
        for tick in 0..45 {
            j.advance(
                dt,
                route.plane(),
                false,
                Stick {
                    axis: vec2(0., -1.),
                    aim: Some(north),
                    jump: tick == 0,
                    dive: false,
                },
                &board,
                &[],
            );
        }
        assert_eq!(j.phase, Phase::Freefall);
        let v_fwd = Vec2::from_array(j.velocity);
        assert!(v_fwd.length() > 260., "W should reach strong forward speed: {v_fwd:?}");
        assert!(
            v_fwd.normalize().dot(north) > 0.96,
            "W with mouse north should fly north: {v_fwd:?}"
        );

        // 2. Press D (roll right): bank builds gradually (not instant snap) and curves velocity right-forward.
        j.advance(
            dt,
            route.plane(),
            false,
            Stick {
                axis: vec2(1., -1.),
                aim: Some(north),
                jump: false,
                dive: false,
            },
            &board,
            &[],
        );
        assert!(
            j.bank > 0.01 && j.bank < 0.35,
            "first tick of D should roll gradually, got bank={}",
            j.bank
        );
        for _ in 0..30 {
            j.advance(
                dt,
                route.plane(),
                false,
                Stick {
                    axis: vec2(1., -1.),
                    aim: Some(north),
                    jump: false,
                    dive: false,
                },
                &board,
                &[],
            );
        }
        assert!(j.bank > 0.95, "sustained D should bank fully right: {}", j.bank);
        let v_banked = Vec2::from_array(j.velocity);
        assert!(
            v_banked.x > 120. && v_banked.y < -120.,
            "banked right turn should carve northeast, not pure strafe: {v_banked:?}"
        );

        // 3. Release A/D and hold S (brake): bank levels out and speed drops sharply.
        for _ in 0..45 {
            j.advance(
                dt,
                route.plane(),
                false,
                Stick {
                    axis: vec2(0., 1.),
                    aim: Some(north),
                    jump: false,
                    dive: false,
                },
                &board,
                &[],
            );
        }
        assert!(j.bank.abs() < 0.05, "bank should level out when A/D released: {}", j.bank);
        let v_braked = Vec2::from_array(j.velocity);
        assert!(
            v_braked.length() < 60.,
            "holding S should decelerate sharply: {v_braked:?}"
        );
    }
}
