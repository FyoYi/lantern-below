//! Full room, fresh rematch and team privacy via unmodified UDP clients.
use super::Ruin;
use crate::{
    authority,
    editor::board::{RADIUS, cell},
    net::{client::NetClient, protocol::*},
    sim_math::*,
};
use std::{
    net::{SocketAddr, UdpSocket},
    thread,
    time::{Duration, Instant},
};

#[track_caller]
fn until(peers: &mut [NetClient], limit: u64, mut ok: impl FnMut(&mut [NetClient]) -> bool) {
    let start = Instant::now();
    loop {
        for p in peers.iter_mut() {
            p.poll();
        }
        if ok(peers) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(limit),
            "peers {:?}",
            peers
                .iter()
                .map(|p| (
                    &p.last_error,
                    p.lobby.as_ref().map(|l| l.slots.len()),
                    p.latest_snapshot.as_ref().map(|s| (
                        s.time,
                        s.alive_count,
                        s.local_slot,
                        s.ack_input_seq,
                        s.waypoints.len(),
                        s.transport.as_ref().map(|r| r.crew.len())
                    ))
                ))
                .collect::<Vec<_>>()
        );
        thread::sleep(Duration::from_millis(6));
    }
}

#[test]
fn airlift_squads_udp() {
    exercise(false);
}

#[test]
fn airlift_udp_squad_navigation() {
    exercise(true);
}

fn exercise(split: bool) {
    let repeats =
        1 + std::env::var("AIRLIFT_MORE_ROUNDS").map_or(0, |s| s.parse::<usize>().unwrap());
    for lan in [true, false] {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let addr = socket.local_addr().unwrap().to_string();
        let mut cs: Vec<_> = (0..MAX_HUMAN_PLAYERS_PER_ROOM)
            .map(|_| NetClient::connect(&addr).unwrap())
            .collect();
        let owner = SocketAddr::from(([127, 0, 0, 1], cs[0].socket.local_addr().unwrap().port()));
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = thread::Builder::new()
            .stack_size(32 << 20)
            .spawn(move || {
                if let Ok(value) = std::env::var("LANTERN_MUSTER_SEED") {
                    crate::editor::combat::survival::TEST_AIRLIFT_SEED
                        .set(Some(value.parse().unwrap()));
                }
                if lan {
                    authority::serve(
                        socket,
                        Some(authority::Local {
                            owner,
                            stop: rx,
                            addresses: vec![],
                            empty_lobby: true,
                        }),
                    )
                } else {
                    authority::serve_loop(socket, None, Some(rx))
                }
            })
            .unwrap();
        let cfg = RoomConfig {
            survival: true,
            fog_of_war: true,
            team_preset: 2,
            ..Default::default()
        };
        cs[0].create_room("P0".into(), 0, cfg);
        until(&mut cs[..1], 8, |p| p[0].lobby.is_some());
        let code = cs[0].lobby.as_ref().unwrap().code.clone();
        cs[0].host_set_config(cfg);
        until(&mut cs[..1], 8, |p| {
            p[0].lobby.as_ref().unwrap().config.is_survival()
        });
        for i in 1..cs.len() {
            cs[i].join_room(code.clone(), format!("P{i}"), 1);
            until(&mut cs[..=i], 8, |p| {
                p.iter()
                    .all(|c| c.lobby.as_ref().is_some_and(|l| l.slots.len() == i + 1))
            });
        }
        let mut prev = None;
        for round in 0..repeats {
            for ruin in [Ruin::Archipelago, Ruin::Frost, Ruin::Delta] {
                let packet = ruin.packet();
                cs[0].send(&ClientPacket::HostSetCustomMap(packet.clone()));
                until(&mut cs, 8, |p| {
                    p.iter().all(|c| {
                        c.lobby
                            .as_ref()
                            .unwrap()
                            .custom_map
                            .as_ref()
                            .is_some_and(|m| m.cells == packet.cells)
                    })
                });
                cs[0].host_set_config(cfg);
                for c in &cs[1..] {
                    c.update_player(1, None, true);
                }
                until(&mut cs, 8, |p| {
                    p.iter().all(|c| {
                        let l = c.lobby.as_ref().unwrap();
                        l.config.team_preset == 2
                            && l.slots.len() == MAX_HUMAN_PLAYERS_PER_ROOM
                            && l.slots
                                .iter()
                                .all(|s| s.is_human && s.ready && !s.spectator)
                    })
                });
                cs[0].host_start_match();
                until(&mut cs, 10, |p| {
                    p.iter().all(|c| {
                        c.pending_match_start.is_some()
                            && c.latest_snapshot
                                .as_ref()
                                .is_some_and(|s| s.transport.is_some())
                    })
                });
                let init = cs[0].pending_match_start.as_ref().unwrap().clone();
                let b = ruin.board();
                let plan = cs[0]
                    .latest_snapshot
                    .as_ref()
                    .unwrap()
                    .transport
                    .as_ref()
                    .unwrap()
                    .clone();
                assert_ne!(Some(init.match_id), prev);
                prev = Some(init.match_id);
                let team = |id: u8| init.slots.iter().find(|f| f.slot == id).unwrap().team;
                let mark = |id: u8| [768. + id as f32 * 32., 960.];
                for c in &mut cs {
                    let m = c.pending_match_start.as_ref().unwrap();
                    assert!(m.config.fog_of_war);
                    assert_eq!(m.match_id, init.match_id);
                    assert_eq!(m.survival_geometry, init.survival_geometry);
                    assert_eq!(
                        decode_board_rle(m.board_side, &m.board_rle).survey(),
                        b.survey()
                    );
                    let s = c.latest_snapshot.as_ref().unwrap();
                    assert_eq!(s.alive_count, MAX_HUMAN_PLAYERS_PER_ROOM as u8);
                    let r = s.transport.as_ref().unwrap();
                    assert_eq!((r.from, r.to), (plan.from, plan.to));
                    assert_eq!(r.crew.len(), 4);
                    assert!(r.crew.iter().all(|v| team(v.slot) == team(s.local_slot)));
                    assert!(
                        s.drops.is_empty()
                            && s.waypoints.is_empty()
                            && s.guard_positions.is_empty()
                    );
                }
                if split {
                    capture(&mut cs, &init, lan);
                    break;
                }
                until(&mut cs, 8, |p| {
                    let mut ready = true;
                    for c in p {
                        let s = c.latest_snapshot.as_ref().unwrap();
                        let i = s.local_slot;
                        for &(j, q) in &s.waypoints {
                            assert!(i != j && team(i) == team(j) && mark(j) == q);
                        }
                        ready &= s.waypoints.len() == 3 && s.time >= 1.;
                        c.send_input(NetInput {
                            waypoint: Some(mark(i)),
                            ..Default::default()
                        });
                    }
                    ready
                });
                for c in &mut cs {
                    c.send_input(NetInput {
                        flags: INPUT_JUMP | INPUT_HELD | INPUT_INTERACT,
                        ..Default::default()
                    });
                }
                let mut arrived = vec![None; MAX_HUMAN_PLAYERS_PER_ROOM];
                until(&mut cs, 40, |p| {
                    for c in p {
                        let s = c.latest_snapshot.as_ref().unwrap();
                        let i = s.local_slot;
                        assert_eq!(s.local_shots, 0);
                        if s.transport
                            .as_ref()
                            .is_some_and(|r| r.rider(i as usize).is_some())
                        {
                            assert!(s.fighters.iter().all(|f| team(f.slot) == team(i)));
                            assert!(s.drops.is_empty() && s.guard_positions.is_empty());
                            c.send_input(NetInput {
                                flags: INPUT_RUN,
                                ..Default::default()
                            });
                        } else {
                            let f = s.fighters.iter().find(|f| f.slot == i).unwrap();
                            let q = vec2(f.x, f.y);
                            assert!(!b.water(q) && !b.blocked(q, RADIUS) && !f.diving);
                            assert!(!b.blocked(q, crate::arena::PLAYER_RADIUS), "seat {i} {q:?}");
                            arrived[i as usize].get_or_insert(q);
                        }
                    }
                    arrived.iter().all(Option::is_some)
                });
                // First contact alone can miss a correction on the next ground tick.
                let settled = cs[0].latest_snapshot.as_ref().unwrap().time + 0.25;
                until(&mut cs, 3, |peers| {
                    peers.iter().all(|c| {
                        let s = c.latest_snapshot.as_ref().unwrap();
                        let f = s.fighters.iter().find(|f| f.slot == s.local_slot).unwrap();
                        let q = vec2(f.x, f.y);
                        assert!(
                            q.distance(arrived[s.local_slot as usize].unwrap()) < 1.,
                            "{} {q:?}",
                            s.local_slot
                        );
                        s.time >= settled
                    })
                });
                let mut min = f32::INFINITY;
                for (i, &q) in arrived.iter().enumerate() {
                    for &z in &arrived[..i] {
                        min = min.min(q.unwrap().distance(z.unwrap()));
                    }
                }
                assert!(min >= RADIUS * 2. + 2., "{arrived:?}");
                println!(
                    "muster {round} LAN={lan} map={ruin:?} seed={} first at {:?}, nearest {min:.2}",
                    init.seed,
                    cell(arrived[0].unwrap())
                );
                if round + 1 == repeats && matches!(ruin, Ruin::Delta) {
                    for c in &mut cs[4..] {
                        c.leave_room();
                    }
                    until(&mut cs[..4], 8, |p| {
                        p.iter().all(|c| {
                            let s = c.latest_snapshot.as_ref().unwrap();
                            s.match_ended && s.alive_count == 4 && s.winner_team == Some(team(0))
                        })
                    });
                    break;
                }
                cs[0].host_return_lobby();
                until(&mut cs, 8, |p| {
                    p.iter()
                        .all(|c| c.pending_return_lobby && c.latest_snapshot.is_none())
                });
            }
        }
        tx.send(()).unwrap();
        worker.join().unwrap();
    }
}

fn capture(cs: &mut [NetClient], init: &MatchInit, lan: bool) {
    use crate::editor::combat::survival::airlift::Phase;
    let mut frames = Vec::new();
    let mut jump = [false; MAX_HUMAN_PLAYERS_PER_ROOM];
    let mut chute = [false; MAX_HUMAN_PLAYERS_PER_ROOM];
    let mut last = 0;
    let mut mixed = false;
    let mut landed = false;
    let mut pin = None;
    let route = cs[0]
        .latest_snapshot
        .as_ref()
        .unwrap()
        .transport
        .as_ref()
        .unwrap()
        .clone();
    let start = Vec2::from_array(route.from);
    let end = Vec2::from_array(route.to);
    let target = |index: usize| {
        let t = [0.48, 0.13, 0.26, 0.38][index % 4];
        let side = [-540., -380., 850., 390.][index % 4];
        (start.lerp(end, t) + route.axis().perp() * side + Vec2::splat((index / 4) as f32 * 64.))
            .to_array()
    };
    until(cs, 40, |clients| {
        let s = clients[0].latest_snapshot.as_ref().unwrap();
        if s.tick == last {
            return false;
        }
        last = s.tick;
        if s.time >= 18. {
            return true;
        }
        if s.time >= 7.5 && pin.is_none() {
            pin = Some(s.waypoints.iter().find(|q| q.0 == 3).unwrap().1);
        }
        let crew = &s.transport.as_ref().unwrap().crew;
        assert!(crew.iter().all(|a| a.slot < 4));
        assert!(s.fighters.iter().all(|f| f.slot < 4));
        mixed |= [Phase::Cabin, Phase::Freefall, Phase::Canopy]
            .iter()
            .all(|phase| crew.iter().any(|a| a.phase == *phase));
        landed |=
            crew.iter().all(|a| a.slot != 1) && s.fighters.iter().any(|f| f.slot == 1 && f.hp > 0.);
        frames.push((s.clone(), pin));
        for (i, c) in clients.iter_mut().enumerate() {
            let snap = c.latest_snapshot.as_ref().unwrap();
            if snap.time > 1. {
                assert_eq!(snap.waypoints.len(), 3);
                assert!(snap.waypoints.iter().all(|&(j, q)| j as usize / 4 == i / 4
                    && j as usize != i
                    && (q == target(j as usize) || (j == 0 && q == target(3)))));
            }
            let aim = if i == 0 {
                pin.unwrap_or_else(|| target(i))
            } else {
                target(i)
            };
            let mut flags = 0;
            let mut axis = Vec2::ZERO;
            if let Some(a) = snap.transport.as_ref().and_then(|r| r.rider(i)) {
                axis = (Vec2::from_array(aim) - a.pos()).normalize_or_zero();
                if !jump[i] && snap.time >= [11.5, 2.4, 5.2, 7.1][i % 4] {
                    flags |= INPUT_JUMP;
                    jump[i] = true;
                }
                if i % 4 == 2 && !chute[i] && a.phase == Phase::Freefall && a.elapsed >= 0.8 {
                    flags |= INPUT_JUMP;
                    chute[i] = true;
                }
                if i % 4 == 1 {
                    flags |= INPUT_RUN;
                }
            }
            c.send_input(NetInput {
                flags,
                waypoint: Some(aim),
                move_x: (axis.x * 100.) as i8,
                move_y: (axis.y * 100.) as i8,
                ..Default::default()
            });
        }
        false
    });
    assert!(mixed && landed && pin == Some(target(3)) && frames.len() > 240);
    println!(
        "LAN={lan} split {} snapshots, seed {}, mixed phases, ally landed",
        frames.len(),
        init.seed
    );
    if let Ok(output) = std::env::var("LANTERN_SQUAD_TRACE") {
        let path =
            std::path::Path::new(&output).join(if lan { "lan.bin" } else { "dedicated.bin" });
        std::fs::write(path, bincode::serialize(&(init, frames)).unwrap()).unwrap();
    }
}
