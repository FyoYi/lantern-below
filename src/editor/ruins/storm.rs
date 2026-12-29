//! Real-time whole match, including the insertion. No time scaling, deploy
//! packets, healing, forced deaths or game-state writes on the server.
use super::Ruin;
use crate::{
    arena::Map,
    editor::{
        board::{cell, center},
        combat::survival::{
            self,
            airlift::{
                Flight,
                navigation::{Course, Strategy},
            },
        },
    },
    game::Game,
    net::{client::NetClient, protocol::*},
    sim_math::*,
};
use std::{
    thread,
    time::{Duration, Instant},
};

fn game(map: Ruin, seed: u64) -> Game {
    let Map::Skirmish(mut setup) = survival::solo_on(map) else {
        unreachable!()
    };
    setup.seed = seed;
    Game::for_map(Map::Skirmish(setup))
}

fn plan(map: Ruin, seed: u64) -> Option<[(Vec2, f32); 2]> {
    let g = game(map, seed);
    let b = g.battle.as_ref().unwrap();
    let r = b.survival.as_ref().unwrap();
    let p = cell(r.focus);
    let mut route = Flight::new(&b.board, seed);
    route.board(0);
    // Stay out of patrol range. This exercises storm timing, not gunfights.
    if r.posts
        .iter()
        .flat_map(|post| &post.points)
        .any(|&[x, y]| (p - ivec2(x as i32, y as i32)).length_squared() < 32 * 32)
    {
        return None;
    }
    let pick = |t: IVec2| {
        let pos = center(t);
        let c = Course::plan(&route, route.crew[0], pos);
        (!b.board.water(pos)
            && !b.board.blocked(pos, 12.)
            && !matches!(b.board.material(t.x, t.y), b'i' | b'G' | b'd' | b'=')
            && c.strategy == Strategy::Dive
            && c.wait > 1.
            && c.wait < 26.)
            .then_some((pos, c.wait))
    };
    let winner = pick(p)?;
    let before = r.zone(531.);
    let last = r.zone(537.);
    let loser = (-5..=5)
        .flat_map(|x| (-5..=5).map(move |y| p + ivec2(x, y)))
        .filter(|&t| {
            center(t).distance(before.center) < before.radius - 10.
                && center(t).distance(last.center) > last.radius + 10.
        })
        .find_map(pick)?;
    Some([winner, loser])
}
pub(super) fn seed(map: Ruin) -> u64 {
    (1..=1024).find(|&n| plan(map, n).is_some()).unwrap()
}

#[test]
fn closing_routes() {
    for map in [Ruin::Delta, Ruin::Archipelago, Ruin::Frost] {
        let n = seed(map);
        println!("{map:?} seed {n} {:?}", plan(map, n).unwrap());
    }
}

pub(super) fn run(cs: &mut [NetClient], map: Ruin, lan: bool) {
    let init = cs[0].pending_match_start.as_ref().unwrap();
    let n = init.seed;
    let g = game(map, n);
    let b = g.battle.as_ref().unwrap();
    let r = b.survival.as_ref().unwrap();
    let goals = plan(map, n).unwrap();
    println!("{map:?} LAN={lan} seed {n} goals {goals:?}");
    let start = Instant::now();
    let mut ground = [false; 2];
    let mut deployed = [false; 2];
    let mut stages = [false; 6];
    let mut crates = [false; 4];
    let mut last = [-1.; 2];
    let mut finished = [false; 3];
    loop {
        assert!(
            start.elapsed().as_secs() < 565,
            "{map:?} {last:?} {finished:?}"
        );
        for (i, c) in cs.iter_mut().enumerate() {
            c.poll();
            let Some(s) = &c.latest_snapshot else {
                continue;
            };
            if s.match_ended {
                assert!(
                    s.time >= 537. && s.winner_team == Some(0) && s.alive_count == 1,
                    "{map:?} {i} {} {:?}",
                    s.time,
                    s.winner_team
                );
                finished[i] = true;
                continue;
            }
            if i == 2 {
                let zone = r.zone(s.time);
                if !stages[zone.stage - 1] {
                    println!(
                        "{map:?} LAN={lan} t={} stage={} crates={}",
                        s.time,
                        zone.stage,
                        s.air.crates.len()
                    );
                    stages[zone.stage - 1] = true;
                }
                for cargo in &s.air.crates {
                    let z = r.zone(cargo.released);
                    let p = Vec2::from_array(cargo.point);
                    assert!(!b.board.water(p) && p.distance(z.center) < z.radius);
                    if cargo.landed {
                        crates[z.stage - 1] = true;
                    }
                }
                continue;
            }
            if s.time == last[i] {
                continue;
            }
            last[i] = s.time;
            let (goal, wait) = goals[i];
            let mut flags = 0;
            let axis = if let Some(a) = s.transport.as_ref().and_then(|f| f.rider(i)) {
                assert!(!ground[i]);
                if !deployed[i] && s.time >= wait - 0.035 {
                    flags |= INPUT_JUMP;
                    deployed[i] = true;
                }
                flags |= INPUT_RUN;
                (goal - a.pos() - Vec2::from_array(a.velocity) * 0.12).clamp_length_max(52.) / 52.
            } else {
                let f = s.fighters.iter().find(|f| f.slot == i as u8).unwrap();
                let pos = vec2(f.x, f.y);
                if !ground[i] {
                    println!("seat {i} touchdown {} at {pos:?}", s.time);
                    assert!(deployed[i] && goal.distance(pos) < 1.);
                    ground[i] = true;
                }
                assert!(
                    s.time > 531. || f.hp == 100.,
                    "seat {i} t={} hp={}",
                    s.time,
                    f.hp
                );
                Vec2::ZERO
            };
            c.send_input(NetInput {
                move_x: (axis.x * 100.).round() as i8,
                move_y: (axis.y * 100.).round() as i8,
                aim_x: 1.,
                switch_slot: 255,
                flags,
                ..Default::default()
            });
        }
        if finished == [true; 3] {
            break;
        }
        thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(ground, [true; 2]);
    assert_eq!(stages, [true; 6]);
    assert_eq!(crates, [true; 4]);
    println!("{map:?} LAN={lan} all peers confirmed winner {last:?}");
}
