//! Personal course planning. Never query other jumpers, the squad, loot or
//! live blockers. A pin cannot choose a spawn or feed authoritative controls.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strategy {
    Dive,
    Standard,
    Glide,
    Beyond,
}
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Course {
    pub strategy: Strategy,
    pub reach: [f32; 3],
    pub range: f32,
    pub entry: Option<Vec2>,
    pub wait: f32,
    pub target: Vec2,
}

// Project a full-stick turn toward the pin until final approach. Integrate
// the short acceleration transient exactly at the simulation rate, then
// coast at terminal speed up to the next change of descent mode.
fn reach(j: Jumper, dir: Vec2, dive: bool, early: bool) -> f32 {
    let mut v = Vec2::from_array(j.velocity);
    let mut travel = Vec2::ZERO;
    let mut height = j.altitude;
    let mut leg = |open: bool, seconds: f32| {
        let (speed, _) = rates(open, dive);
        let desired = dir * speed;
        let mut remaining = seconds;
        while remaining > 0. && v != desired {
            let dt = remaining.min(1. / 60.);
            v += (desired - v).clamp_length_max(dt * acceleration(open));
            travel += v * dt;
            remaining -= dt;
        }
        travel += desired * remaining;
    };
    if j.phase != Phase::Canopy {
        let sink = rates(false, dive).1;
        let mut duration = ((height - AUTO_OPEN) / sink).max(0.);
        if early {
            duration = duration.min((ARM_DELAY - j.elapsed).max(0.));
        }
        leg(false, duration);
        height -= duration * sink;
    }
    leg(true, ((height - FINAL) / rates(true, dive).1).max(0.));
    // Leave braking room and a short human response window on a moving
    // plane. In flight only the turn and braking allowance are needed.
    let reserve = if j.phase == Phase::Cabin { 3.25 } else { 1.5 };
    (travel.dot(dir) - travel.perp_dot(dir).abs() - reserve * TILE).max(0.)
}

impl Course {
    /// Still-air ETA for the suggested profile. This is deliberately independent
    /// of other players, authoritative landing corrections and private terrain.
    #[cfg(feature = "client")]
    pub(crate) fn touchdown(&self, j: Jumper) -> Option<f32> {
        if self.strategy == Strategy::Beyond || j.guide.is_some() {
            return None;
        }
        let dive = self.strategy == Strategy::Dive;
        let sink = rates(false, dive).1;
        let free = if j.phase == Phase::Canopy {
            0.
        } else if self.strategy == Strategy::Glide {
            (ARM_DELAY - j.elapsed).max(0.)
        } else {
            ((j.altitude - AUTO_OPEN) / sink).max(0.)
        };
        Some(self.wait + free + (j.altitude - sink * free).max(0.) / rates(true, dive).1)
    }

    pub fn plan(route: &Flight, j: Jumper, pin: Vec2) -> Self {
        let here = j.pos();
        let delta = pin - here;
        let dir = delta.try_normalize().unwrap_or(route.axis());
        let reach = [
            reach(j, dir, true, false),
            reach(j, dir, false, false),
            reach(j, dir, false, true),
        ];
        let mut entry = None;
        let mut wait = 0.;
        let mut best = here;
        if j.phase == Phase::Cabin {
            let axis = route.axis();
            let end = Vec2::from_array(route.to);
            let remaining = (end - here).length();
            let ahead = delta.dot(axis);
            let closest = here + axis * ahead.clamp(0., remaining);
            let miss = pin.distance(closest);
            if let Some(&radius) = reach.iter().find(|&&radius| radius >= miss) {
                // First viable exit for the fastest direct descent profile.
                let abeam = delta.perp_dot(axis);
                let advance =
                    (ahead - (radius * radius - abeam * abeam).max(0.).sqrt()).clamp(0., remaining);
                best += axis * advance;
                entry = Some(best);
                wait = advance * DURATION / Vec2::from_array(route.from).distance(end);
            }
        }
        let distance = pin.distance(best);
        let strategy = if distance <= reach[0] + 0.1 {
            Strategy::Dive
        } else if distance <= reach[1] + 0.1 {
            Strategy::Standard
        } else if distance <= reach[2] + 0.1 {
            Strategy::Glide
        } else {
            Strategy::Beyond
        };
        Self {
            strategy,
            reach,
            range: delta.length(),
            entry,
            wait,
            target: pin,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airlift_course_fly_to_real_doors() {
        let seeds =
            8 + std::env::var("COURSE_EXTRA_SEEDS").map_or(0, |v| v.parse::<u64>().unwrap());
        for ruin in [Ruin::Delta, Ruin::Archipelago, Ruin::Frost] {
            let board = ruin.board();
            let mut plans = [0_u64; 4];
            let mut exact = 0;
            let mut worst = 0.;
            let mut worst_case = String::new();
            let mut misses = [0_u64; 3];
            let destinations: Vec<_> = board
                .house_doors()
                .iter()
                .map(|&t| approach(&board, center(t), &[]))
                .collect();
            for seed in 0..seeds {
                let mut route = Flight::new(&board, seed);
                route.board(0);
                for &pin in &destinations {
                    let mut j = route.crew[0];
                    let c = Course::plan(&route, j, pin);
                    assert_eq!(c.target, pin);
                    assert_eq!(c.range, j.pos().distance(pin));
                    assert!(c.reach[0] <= c.reach[1] && c.reach[1] <= c.reach[2]);
                    plans[c.strategy as usize] += 1;
                    if c.entry.is_none() {
                        continue;
                    }
                    let delay = match seed % 4 {
                        0 => -3.,
                        1 => 0.,
                        2 => 4.,
                        _ => 8.,
                    };
                    let tick = ((c.wait * 60.).ceil() + delay).clamp(0., DURATION * 60.);
                    let entry = Vec2::from_array(route.from)
                        .lerp(Vec2::from_array(route.to), tick / (60. * DURATION));
                    j.xy = entry.to_array();
                    let mut done = false;
                    for i in 0..5400 {
                        let stick = Stick {
                            jump: i == 0 || (i == 28 && c.strategy == Strategy::Glide),
                            dive: c.strategy == Strategy::Dive,
                            axis: (pin - j.pos() - Vec2::from_array(j.velocity) * 0.1)
                                .clamp_length_max(52.)
                                / 52.,
                            aim: None,
                        };
                        done = j.advance(1. / 60., entry, false, stick, &board, &[]);
                        if done {
                            break;
                        }
                    }
                    assert!(done && safe(&board, cell(j.pos())), "{ruin:?} {seed} {j:?}");
                    let error = pin.distance(j.pos()) / TILE;
                    if error > worst {
                        worst = error;
                        worst_case = format!(
                            "seed {seed} {:?} from {:?} pin {:?} actual {:?}",
                            c.strategy,
                            cell(entry),
                            cell(pin),
                            cell(j.pos())
                        );
                    }
                    if error < 0.1 {
                        exact += 1;
                    }
                    if error > 2. {
                        misses[c.strategy as usize] += 1;
                    }
                }
            }
            println!(
                "{ruin:?} routes {seeds}, doors {}, plans {plans:?}, exact {exact}, beyond two tiles {misses:?}, worst {worst:.2} {worst_case}",
                destinations.len()
            );
            assert_eq!(plans.iter().sum::<u64>(), seeds * destinations.len() as u64);
            assert!(plans[..3].iter().all(|n| *n > 0));
            assert!(worst <= 2., "{ruin:?} {worst_case}");
        }
    }

    #[test]
    fn airlift_course_envelopes_and_exit_windows() {
        let mut cases = 0;
        for ruin in [Ruin::Delta, Ruin::Archipelago, Ruin::Frost] {
            let board = ruin.board();
            for seed in 1..=96 {
                let mut r = Flight::new(&board, seed);
                r.board(0);
                let start = r.plane();
                let end = Vec2::from_array(r.to);
                let length = start.distance(end);
                for sec in [0., 7., 17., 27.9] {
                    r.clock = sec;
                    let mut j = r.crew[0];
                    j.xy = r.plane().to_array();
                    for pin in [
                        start,
                        end,
                        start.lerp(end, 0.55),
                        vec2(176., 160.),
                        vec2(12000., 12000.),
                    ] {
                        let hint = Course::plan(&r, j, pin);
                        assert!(hint.reach[0] < hint.reach[1] && hint.reach[1] < hint.reach[2]);
                        assert!(hint.wait >= 0. && hint.wait <= DURATION - sec + 0.001);
                        if let Some(q) = hint.entry {
                            assert!(
                                (q.distance(j.pos()) / length * DURATION - hint.wait).abs() < 0.001
                            );
                            assert!((q - j.pos()).dot(r.axis()) >= -0.01);
                            assert!(q.distance(pin) <= hint.reach[2] + 0.1);
                            j.xy = q.to_array();
                            let now = Course::plan(&r, j, pin);
                            assert!(now.wait < 0.01);
                            assert_ne!(now.strategy, Strategy::Beyond);
                            j.xy = r.plane().to_array();
                        } else {
                            assert_eq!(hint.strategy, Strategy::Beyond);
                        }
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 5760);
    }
}
