//! Continuous insertion-to-ferry review. Only reads the posted walking
//! route, aircraft geometry and public ship motion. Sends ordinary controls.
use super::*;
use survival::fleet::{at, chart};

pub fn landing() -> Vec2 {
    center(ivec2(136, 93))
}
pub const RELEASE: i32 = 24 * 60;
pub fn seed(b: &Board) -> u64 {
    (1..1024)
        .find(|&seed| {
            let r = survival::airlift::Flight::new(b, seed);
            let p = Vec2::from_array(r.from).lerp(Vec2::from_array(r.to), 24. / 28.);
            (16. * TILE..29. * TILE).contains(&landing().distance(p))
        })
        .unwrap()
}
pub struct Journey {
    target: Vec2,
    steps: Vec<Vec2>,
    leg: usize,
    ship: Option<usize>,
    phase: usize,
    pub arrived: bool,
}
impl Journey {
    pub fn new(target: Vec2) -> Self {
        Self {
            target,
            steps: review_pier_route(target),
            leg: 0,
            ship: None,
            phase: 0,
            arrived: false,
        }
    }
    pub fn walk(&mut self, b: &editor::combat::Battle, p: Vec2, dt: i32) -> game::Controls {
        let mut c = game::Controls::default();
        assert!(!b.board.water(p) || b.aboard(p), "entered water at {p:?}");
        if dt == 0 {
            assert!(p.distance(self.target) < 1.);
        }
        if dt < 105 {
            return c;
        }
        let stops = &chart().gangways;
        let pier = at(stops[0]);
        let to = at(stops[1]);
        let fleet = &b.survival.as_ref().unwrap().boats;
        let target = if self.leg + 1 < self.steps.len() {
            let target = self.steps[self.leg];
            if target.distance(p) < 4. {
                self.leg += 1;
            }
            c.pick_up = b.board.wall(cell(target)) && dt % 10 == 0;
            c.run = true;
            target
        } else {
            if self.ship.is_none() {
                self.ship = fleet
                    .iter()
                    .position(|v| v.ramp() == 1. && v.pier() == pier);
            }
            if let Some(id) = self.ship {
                let v = &fleet[id];
                let deck = v.deck();
                let q = match self.phase {
                    0 => vec2(0., 54.),
                    1 if v.pier() != to || v.ramp() != 1. => return c,
                    1 => vec2(46., 54.),
                    2 => vec2(46., -54.),
                    3 => vec2(0., -54.),
                    _ => deck.local(to) - Vec2::Y * 40.,
                };
                if p.distance(deck.world(q)) < 4. {
                    self.phase += 1;
                    if self.phase == 5 {
                        assert!(!b.aboard(p));
                        self.arrived = true;
                    }
                }
                deck.world(q)
            } else {
                pier + Vec2::Y * 12.
            }
        };
        let diff = target - p;
        c.movement = diff.clamp_length_max(6.) / 6.;
        if diff.length() > 0.5 {
            c.aim_at = Some(game::AimTarget::Direction(diff.normalize()));
        }
        c
    }
}
