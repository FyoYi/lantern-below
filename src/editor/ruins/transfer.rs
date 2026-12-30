//! Exercise the seam between the airplane, shore and ship. All three peers
//! stay in the same match, with no deployment, actor writes or time scaling.
use super::{Ruin, harbor};
use crate::{
    editor::combat::survival::{
        airlift::Flight,
        fleet::{at, call, chart},
    },
    net::{client::NetClient, protocol::*},
    sim_math::*,
};
use std::{
    thread,
    time::{Duration, Instant},
};

fn targets(stop: usize) -> (Vec2, Vec2, [Vec2; 2]) {
    let c = chart();
    let path = &c.routes[stop / 2].2;
    let berth = at(if stop % 2 == 0 {
        path[0]
    } else {
        *path.last().unwrap()
    });
    let pier = at(c.gangways[stop]);
    let normal = (pier - berth).normalize();
    let base = pier + normal * 96.;
    (
        pier,
        normal,
        [base + normal.perp() * 32., base - normal.perp() * 32.],
    )
}
pub(super) fn plan(stop: usize) -> (u64, f32) {
    let board = Ruin::Archipelago.board();
    let (_, _, [a, b]) = targets(stop);
    // First try the usual middle portion, then departures near a map
    // edge. A shore west of the first waypoint projects outside the line
    // segment, but can be reached by turning back after exiting.
    for window in [0.12..0.89, 0.035..0.965] {
        for seed in 1..=1024 {
            let flight = Flight::new(&board, seed);
            let start = Vec2::from_array(flight.from);
            let leg = Vec2::from_array(flight.to) - start;
            let along = leg.dot((a + b) * 0.5 - start) / leg.length_squared();
            let along = along.clamp(window.start, window.end);
            let projected = start + leg * along;
            if a.distance(projected).max(b.distance(projected)) < 27. * 32. {
                return (seed, 28. * along);
            }
        }
    }
    panic!("no direct flight {stop}")
}

pub(super) fn run(cs: &mut [NetClient], stop: usize, lan: bool) {
    let (seed, release) = plan(stop);
    let (pier, n, goals) = targets(stop);
    println!("jump to {stop} LAN={lan} seed {seed}, release {release}, goals {goals:?}");
    assert_eq!(cs[0].pending_match_start.as_ref().unwrap().seed, seed);
    let start = Instant::now();
    let mut capture = super::broadside::Trace::new("LANTERN_TRANSFER_TRACE");
    let mut jumped = [false; 2];
    let mut down = [false; 2];
    let mut last = [-1.; 2];
    let mut held = [false; 2];
    loop {
        assert!(
            start.elapsed().as_secs() < 51,
            "{stop} {last:?} {down:?} {held:?}"
        );
        capture.poll(cs);
        for (i, peer) in cs.iter_mut().enumerate() {
            if i == 2 {
                continue;
            }
            let s = peer.latest_snapshot.as_ref().unwrap();
            if last[i] == s.time {
                continue;
            }
            last[i] = s.time;
            let f = s.fighters.iter().find(|f| f.slot as usize == i).unwrap();
            let p = vec2(f.x, f.y);
            assert!(
                f.hp > 0. && !f.diving,
                "seat {i} at {p:?} t={} hp={}",
                s.time,
                f.hp
            );
            let mut flags = 0;
            let dir = if let Some(a) = s.transport.as_ref().and_then(|f| f.rider(i)) {
                if !jumped[i] && s.time >= release - 0.035 {
                    flags |= INPUT_JUMP;
                    jumped[i] = true;
                }
                flags |= INPUT_RUN;
                (goals[i] - a.pos() - Vec2::from_array(a.velocity) * 0.12).clamp_length_max(52.)
                    / 52.
            } else {
                if !down[i] {
                    assert!(jumped[i] && p.distance(goals[i]) < 1., "t={} {p:?}", s.time);
                    down[i] = true;
                    println!("call {stop} seat {i} touched {} {p:?}", s.time);
                }
                // Stay back from the lip until both pilots have made the walk.
                let v = pier + n * 16. + n.perp() * (if i == 0 { -10. } else { 10. }) - p;
                held[i] = v.length() < 4.;
                if held[i] {
                    Vec2::ZERO
                } else {
                    v.clamp_length_max(12.) / 12.
                }
            };
            peer.send_input(NetInput {
                move_x: (dir.x * 100.).round() as i8,
                move_y: (dir.y * 100.).round() as i8,
                aim_x: 1.,
                switch_slot: 255,
                flags,
                ..Default::default()
            });
        }
        if held == [true; 2] {
            let s = cs[0].latest_snapshot.as_ref().unwrap();
            let schedule = call(&s.boats, stop).unwrap();
            if schedule.closes > 3. {
                println!("walking to {stop} time {} {schedule:?}", s.time);
                break;
            }
        }
        thread::sleep(Duration::from_millis(4));
    }
    harbor::recorded_cross(cs, stop, &mut capture);
    capture.save(cs, lan, format!("transfer-{stop}"));
}

#[test]
fn airlift_quay_plans() {
    use crate::editor::combat::survival::airlift::Stick;
    let b = Ruin::Archipelago.board();
    for stop in (0..16).step_by(2).chain(16..24) {
        let (seed, release) = plan(stop);
        println!("port {stop} seed {seed} exit {release}");
        let (_, _, goals) = targets(stop);
        let mut f = Flight::new(&b, seed);
        f.board(0);
        for delay in [-0.1, 0., 0.1] {
            f.clock = release + delay;
            let mut landed = vec![];
            for goal in goals {
                let mut a = f.crew[0];
                let mut done = false;
                for tick in 0..600 {
                    let input = Stick {
                        dive: true,
                        jump: tick == 0,
                        axis: (goal - a.pos() - Vec2::from_array(a.velocity) * 0.12)
                            .clamp_length_max(52.)
                            / 52.,
                        aim: None,
                    };
                    if a.advance(1. / 60., f.plane(), false, input, &b, &landed) {
                        done = true;
                        break;
                    }
                }
                assert!(
                    done && goal.distance(a.pos()) < 1.
                        && !b.water(a.pos())
                        && !b.blocked(a.pos(), 5.),
                    "port {stop} seed {seed} {delay} {goal:?} {a:?}"
                );
                landed.push(a.pos());
            }
        }
    }
}
