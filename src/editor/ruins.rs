//! Geometry, not a reserved seed, identifies an intact ruin.
use super::board::{Board, CellKind::*, MAX_SLOTS};
use crate::sim_math::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ruin {
    Kiln,
    Court,
    Bridge,
}
impl Ruin {
    pub const ALL: [Self; 3] = [Self::Kiln, Self::Court, Self::Bridge];
    pub fn title(self) -> &'static str {
        match self {
            Self::Kiln => "灰烬窑",
            Self::Court => "三灯庭",
            Self::Bridge => "断星桥",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Kiln => "2-6人 · 近战绕袭",
            Self::Court => "4-12人 · 三线夺点",
            Self::Bridge => "6-16人 · 长短交锋",
        }
    }
    pub fn next(current: Option<Self>) -> Option<Self> {
        match current {
            None => Some(Self::Kiln),
            Some(Self::Kiln) => Some(Self::Court),
            Some(Self::Court) => Some(Self::Bridge),
            _ => None,
        }
    }
    fn mid(self) -> i32 {
        match self {
            Self::Kiln => 20,
            Self::Court => 22,
            Self::Bridge => 24,
        }
    }
    pub fn identify(b: &Board) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|r| b.side() == (2 * r.mid() + 1) as usize && b == &r.board())
    }
    pub fn points(self, n: usize) -> Vec<IVec2> {
        let m = self.mid();
        let mut pts = Vec::with_capacity(MAX_SLOTS);
        // Keep every duel pair equidistant from *each* altar, including rotations.
        for offset in [2, 6, 10, 14] {
            for y in [m - offset, m + offset] {
                pts.extend([ivec2(2, y), ivec2(2 * m - 2, y)]);
            }
        }
        for offset in [10, 6, 14, 2] {
            for y in [2, 2 * m - 2] {
                pts.extend([ivec2(m - offset, y), ivec2(m + offset, y)]);
            }
        }
        pts.truncate(n.clamp(2, MAX_SLOTS));
        pts
    }
    pub fn board(self) -> Board {
        let m = self.mid();
        let mut b = Board::blank_with_side((2 * m + 1) as usize);
        for i in 0..=2 * m {
            for p in [ivec2(0, i), ivec2(i, 0), ivec2(2 * m, i), ivec2(i, 2 * m)] {
                b.set_cell(p, Boundary);
            }
        }
        // Rear gallery and two side doors behind each blast screen.
        for p in self.points(MAX_SLOTS) {
            let v = if p.x == 2 || p.x == 2 * m - 2 {
                ivec2((m - p.x).signum(), 0)
            } else {
                ivec2(0, (m - p.y).signum())
            };
            let d = ivec2(v.y, v.x);
            for i in -1..=1 {
                b.set_cell(p + 2 * v + i * d, StoneHigh);
            }
            b.set_cell(p + v, StoneHigh);
            for i in [-2, 2] {
                let cap = p + i * d;
                if (cap - ivec2(m, m)).dot(d).abs() < 16 {
                    b.set_cell(cap - v, StoneHigh);
                }
                b.set_cell(cap, StoneHigh);
            }
        }
        // Quarter plans reflected through both axes. Coordinates relative to the altar.
        let mut block = |x: i32, y: i32, w: i32, h: i32, k| {
            for i in x..x + w {
                for j in y..y + h {
                    for sx in [-1, 1] {
                        for sy in [-1, 1] {
                            b.set_cell(ivec2(m + i * sx, m + j * sy), k);
                        }
                    }
                }
            }
        };
        // Diagonal baffles between adjacent banks.
        if self == Self::Kiln {
            for a in [4, 6] {
                block(m - a, m - a, 1, 1, StoneHigh);
            }
        } else {
            let a = if self == Self::Court { 5 } else { 6 };
            block(m - a, m - a, 1, 1, StoneHigh);
        }
        match self {
            Self::Kiln => {
                for (x, y) in [(2, 2), (8, 2), (2, 8), (8, 8)] {
                    block(x, y, 3, 1, StoneHigh);
                    block(x, y + 1, 1, 2, StoneHigh);
                    block(x + 3, y + 3, 2, 1, StoneLow);
                    block(x + 4, y + 1, 1, 1, WoodHigh);
                }
                block(5, 0, 1, 1, StoneHigh);
                block(11, 0, 1, 1, StoneHigh);
                block(14, 3, 1, 4, StoneHigh);
                block(14, 10, 1, 4, StoneHigh);
                block(3, 14, 4, 1, StoneHigh);
                block(9, 14, 4, 1, StoneHigh);
                block(0, 3, 1, 1, StoneLow);
                block(0, 9, 1, 1, StoneHigh);
            }
            Self::Court => {
                for x in [3, 9, 15] {
                    block(x, 3, 3, 1, StoneHigh);
                    block(x, 9, 3, 1, StoneHigh);
                }
                block(6, 1, 1, 1, WoodLow);
                block(12, 5, 1, 3, StoneHigh);
                block(5, 6, 2, 1, StoneLow);
                block(2, 7, 1, 1, WoodHigh);
                block(14, 0, 1, 2, StoneHigh);
                block(9, 0, 1, 1, StoneLow);
                block(8, 12, 1, 4, StoneHigh);
                block(3, 13, 3, 1, StoneHigh);
                block(12, 13, 4, 1, StoneHigh);
                block(15, 14, 1, 3, StoneHigh);
                block(2, 16, 2, 1, WoodLow);
                block(0, 10, 1, 1, StoneHigh);
            }
            Self::Bridge => {
                block(2, 2, 8, 1, StoneHigh);
                block(13, 2, 4, 1, StoneHigh);
                block(5, 0, 1, 1, WoodLow);
                block(18, 0, 1, 2, StoneHigh);
                block(11, 5, 1, 2, StoneLow);
                block(4, 6, 3, 1, StoneHigh);
                block(15, 6, 4, 1, StoneHigh);
                block(2, 8, 1, 4, StoneHigh);
                block(7, 9, 1, 5, StoneHigh);
                block(8, 13, 4, 1, StoneHigh);
                block(11, 9, 5, 1, StoneHigh);
                block(15, 10, 1, 3, StoneHigh);
                block(18, 11, 1, 5, StoneHigh);
                block(12, 16, 4, 1, WoodHigh);
                block(3, 15, 2, 4, StoneHigh);
                block(7, 17, 2, 1, StoneLow);
                block(0, 15, 1, 1, StoneHigh);
                block(0, 4, 1, 1, WoodLow);
            }
        }
        b
    }
    #[cfg(feature = "client")]
    pub fn packet(self) -> crate::net::protocol::CustomMap {
        let (side, cells) = crate::net::protocol::encode_board_rle(&self.board());
        crate::net::protocol::CustomMap {
            side,
            cells,
            spawns: self
                .points(MAX_SLOTS)
                .iter()
                .map(|p| (p.x as i16, p.y as i16))
                .collect(),
            deployment: None,
        }
    }
}

#[cfg(all(test, feature = "client"))]
mod tests {
    use super::*;
    use crate::editor::{
        board::{RADIUS, center, index},
        fog,
    };
    #[test]
    fn ruins_geometry() {
        for r in Ruin::ALL {
            let b = r.board();
            let ps = r.points(32);
            let m = r.mid();
            let d = b.distances(ivec2(m, m));
            println!("{r:?} {}", b.encode());
            let mut seen = vec![];
            for (i, &p) in ps.iter().enumerate() {
                println!("{} {} {}", i + 1, p.x, p.y);
                assert!(!b.blocked(center(p), RADIUS));
                for &q in &ps[..i] {
                    let start = center(p);
                    let delta = center(q) - start;
                    let steps = delta.length().ceil() as usize;
                    for height in [crate::weapon::GRIP_HEIGHT, 20.] {
                        assert!((1..steps).any(|j| {
                            b.blocked_projectile(
                                start + delta * (j as f32 / steps as f32),
                                0.,
                                height,
                            )
                            .is_some()
                        }));
                    }
                    if fog::has_line_of_sight(&b, center(p), center(q), true) {
                        seen.push((p, q));
                    }
                }
            }
            println!("LOS {seen:?}");
            assert!(seen.is_empty());
            for y in 0..2 * m {
                for x in 0..2 * m {
                    let p = ivec2(x, y);
                    assert_eq!(b.cell_kind(p), b.cell_kind(ivec2(2 * m - x, y)));
                    assert_eq!(b.cell_kind(p), b.cell_kind(ivec2(x, 2 * m - y)));
                    if !b.wall(p) {
                        for dir in [IVec2::X, IVec2::Y] {
                            if !b.wall(p + dir) {
                                let mut pos = center(p);
                                for _ in 0..16 {
                                    pos = b.move_body(pos, dir.as_vec2() * 2.);
                                }
                                assert_eq!(pos, center(p + dir));
                            }
                        }
                    }
                    if !b.wall(p) && d[index(p)] == u16::MAX {
                        panic!("isolated {p:?}");
                    }
                }
            }
            assert_eq!(Board::decode(&b.encode()), Some(b));
            for n in 2..=32 {
                assert_eq!(
                    super::super::combat::preview_random_spawn_points(&b, n, 11),
                    ps[..n]
                );
            }
            assert_eq!(r.packet().decode(), Some((b, ps)));
        }
    }

    #[test]
    fn ruins_udp() {
        use crate::{
            authority,
            net::{client::NetClient, protocol::*},
        };
        use std::{
            net::{SocketAddr, UdpSocket},
            thread,
            time::{Duration, Instant},
        };
        fn until(cs: &mut [NetClient], ok: impl Fn(&[NetClient]) -> bool) {
            let start = Instant::now();
            loop {
                for c in cs.iter_mut() {
                    c.poll();
                }
                if ok(cs) {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "timeout {:?}",
                    cs.iter().map(|c| &c.last_error).collect::<Vec<_>>()
                );
                thread::sleep(Duration::from_millis(3));
            }
        }
        for lan in [true, false] {
            let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
            socket.set_nonblocking(true).unwrap();
            let addr = socket.local_addr().unwrap().to_string();
            let mut cs: [NetClient; 3] =
                std::array::from_fn(|_| NetClient::connect(&addr).unwrap());
            let owner =
                SocketAddr::from(([127, 0, 0, 1], cs[0].socket.local_addr().unwrap().port()));
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = thread::Builder::new()
                .stack_size(8 << 20)
                .spawn(move || {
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
            let mut cfg = RoomConfig {
                fog_of_war: false,
                ..Default::default()
            };
            let mut profile = crate::profile::Profile::legacy();
            profile.combat.cp_target_score = 20.;
            profile.combat.cp_score_rate = 20.;
            let scope = crate::profile::enter(Some(std::sync::Arc::new(profile)));
            cs[0].create_room("A".into(), 0, cfg);
            drop(scope);
            until(&mut cs, |c| c[0].lobby.is_some());
            let code = cs[0].lobby.as_ref().unwrap().code.clone();
            cs[1].join_room(code.clone(), "B".into(), 1);
            until(&mut cs, |c| c[1].lobby.is_some());
            for (round, ruin) in [
                Some(Ruin::Kiln),
                Some(Ruin::Court),
                Some(Ruin::Bridge),
                None,
            ]
            .into_iter()
            .enumerate()
            {
                let count = if round == 0 { 2 } else { 3 };
                cfg.control_point = round == 1;
                if ruin.is_none() {
                    cfg.seed += 1;
                }
                cs[0].host_set_config(cfg);
                until(&mut cs, |c| {
                    c[..count].iter().all(|p| {
                        p.lobby.as_ref().is_some_and(|l| {
                            l.config.seed == cfg.seed && l.config.control_point == cfg.control_point
                        })
                    })
                });
                if let Some(r) = ruin {
                    cs[0].send(&ClientPacket::HostSetCustomMap(r.packet()));
                }
                until(&mut cs, |c| {
                    c[..count].iter().all(|p| {
                        p.lobby.as_ref().is_some_and(|l| {
                            l.custom_map.as_ref().map(|m| m.side)
                                == ruin.map(|r| r.board().side() as u8)
                        })
                    })
                });
                for (i, p) in cs[..2].iter().enumerate() {
                    p.update_player(i as u8, Some(i as u8), true);
                }
                until(&mut cs, |c| {
                    c[0].lobby
                        .as_ref()
                        .unwrap()
                        .slots
                        .iter()
                        .all(|s| s.ready || s.spectator)
                });
                assert!(
                    cs[0]
                        .lobby
                        .as_ref()
                        .unwrap()
                        .slots
                        .iter()
                        .all(|s| s.is_human)
                );
                cs[0].host_start_match();
                until(&mut cs, |c| {
                    c[..2].iter().all(|p| p.pending_match_start.is_some())
                });
                if round == 0 {
                    cs[2].join_as(code.clone(), "C".into(), 2, true);
                }
                until(&mut cs, |c| {
                    c.iter().all(|p| p.pending_match_start.is_some())
                });
                let expected =
                    ruin.map_or_else(|| Board::generate_level(cfg.seed, 8).0, |r| r.board());
                for (i, p) in cs.iter().enumerate() {
                    let a = p.pending_match_start.as_ref().unwrap();
                    assert_eq!(a.spectator, i == 2);
                    assert_eq!(decode_board_rle(a.board_side, &a.board_rle), expected);
                    assert_eq!(
                        a.spawn_points,
                        cs[0].pending_match_start.as_ref().unwrap().spawn_points
                    );
                    if i < 2 {
                        p.send_prep_action(NetPrepAction::RequestDeploy);
                    }
                }
                until(&mut cs, |c| {
                    c.iter().all(|p| {
                        p.latest_snapshot.as_ref().is_some_and(|s| {
                            s.fighters.len() == 2 && s.fighters.iter().all(|f| f.hp > 0.)
                        })
                    })
                });
                println!("lan={lan} round={round} {ruin:?} all deployed");
                if round == 1 {
                    // Recorded human movement through the west dogleg and north nave.
                    for (x, y) in [
                        (2, 21),
                        (3, 21),
                        (3, 22),
                        (6, 22),
                        (6, 20),
                        (22, 20),
                        (22, 22),
                    ] {
                        let goal = center(ivec2(x, y));
                        let start = Instant::now();
                        loop {
                            for c in &mut cs {
                                c.poll();
                            }
                            let snapshot = cs[0].latest_snapshot.as_ref().unwrap();
                            if snapshot.match_ended {
                                break;
                            }
                            let f = snapshot
                                .fighters
                                .iter()
                                .find(|f| f.slot == snapshot.local_slot)
                                .unwrap();
                            let delta = goal - vec2(f.x, f.y);
                            if delta.length() < 5. {
                                break;
                            }
                            assert!(
                                start.elapsed() < Duration::from_secs(16),
                                "goal {goal:?}, delta {delta:?}"
                            );
                            let axis = delta.normalize() * 100.;
                            cs[0].send_input(NetInput {
                                move_x: axis.x as i8,
                                move_y: axis.y as i8,
                                aim_x: 1.,
                                ..Default::default()
                            });
                            thread::sleep(Duration::from_millis(15));
                        }
                    }
                    cs[0].send_input(NetInput::default());
                    until(&mut cs, |c| {
                        c.iter().all(|p| {
                            p.latest_snapshot
                                .as_ref()
                                .is_some_and(|s| s.match_ended && s.winner_team == Some(0))
                        })
                    });
                    println!("lan={lan} three clients confirmed control victory");
                }
                cs[0].host_return_lobby();
                until(&mut cs, |c| c.iter().all(|p| p.pending_return_lobby));
            }
            tx.send(()).unwrap();
            worker.join().unwrap();
        }
    }
}
