//! Headless UDP probe. Only two human seats and a spectator, no display or audio.
use super::*;
use crate::net::{client::NetClient, protocol::*};
use std::{
    net::{SocketAddr, UdpSocket},
    thread,
    time::{Duration, Instant},
};

struct Link {
    socket: UdpSocket,
    server: SocketAddr,
    client: SocketAddr,
    pending: Vec<(Instant, SocketAddr, Vec<u8>)>,
    serial: u32,
    dropped: u32,
}
impl Link {
    fn pump(&mut self, frame: usize, mode: u32) {
        let mut buf = [0; 60000];
        while let Ok((n, src)) = self.socket.recv_from(&mut buf) {
            let to = if src == self.server {
                self.client
            } else {
                self.server
            };
            self.serial += 1;
            if (mode == 2 && self.serial % 13 == 0) || (mode == 3 && (55..85).contains(&frame)) {
                self.dropped += 1;
                continue;
            }
            let delay = match mode {
                1 => 100,
                2 => 40 + (self.serial * 47 % 121) as u64,
                _ => 0,
            };
            self.pending.push((
                Instant::now() + Duration::from_millis(delay),
                to,
                buf[..n].to_vec(),
            ));
        }
        self.pending.retain(|(due, to, bytes)| {
            if *due > Instant::now() {
                return true;
            }
            self.socket.send_to(bytes, to).unwrap();
            false
        });
    }
}
fn socket() -> UdpSocket {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    s.set_nonblocking(true).unwrap();
    s
}
#[test]
fn ballistic_udp() {
    for mode in [0, 1, 2, 2, 2, 3, 4, 5, 6, 7, 8] {
        run(mode, None);
    }
}
#[test]
fn sight_udp_matrix() {
    for mode in [0, 9] {
        for w in WeaponKind::ALL
            .into_iter()
            .filter(|w| w.magazine_fed() || matches!(w, WeaponKind::Shotgun | WeaponKind::Crossbow))
        {
            run(mode, Some(w));
        }
    }
}
fn run(mode: u32, zero: Option<WeaponKind>) {
    let hz = match mode {
        7 => 30,
        8 => 120,
        _ => 60,
    };
    let dt = 1. / hz as f32;
    let net = match mode {
        7 | 8 => 0,
        4 => 3,
        5 => 1,
        6 => 2,
        _ => mode,
    };
    let weapon = zero.unwrap_or(match mode {
        4 => WeaponKind::Crossbow,
        5 => WeaponKind::Shotgun,
        _ => WeaponKind::Carbine,
    });
    let server = socket();
    let addr = server.local_addr().unwrap();
    let relay = socket();
    let owner = relay.local_addr().unwrap();
    let host = NetClient::connect(&owner.to_string()).unwrap();
    let mut link = Link {
        socket: relay,
        server: addr,
        client: SocketAddr::from(([127, 0, 0, 1], host.socket.local_addr().unwrap().port())),
        pending: vec![],
        serial: 0,
        dropped: 0,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = thread::Builder::new()
        .stack_size(32 << 20)
        .spawn(move || {
            crate::editor::combat::TEST_AIRDROP.set(
                zero.filter(|w| crate::editor::combat::AIRDROP_WEAPONS.contains(w)),
            );
            if mode == 0 {
                crate::authority::serve(
                    server,
                    Some(crate::authority::Local {
                        owner,
                        stop: rx,
                        addresses: vec![],
                        empty_lobby: true,
                    }),
                );
            } else {
                crate::authority::serve_loop(server, None, Some(rx));
            }
        })
        .unwrap();
    let peer_socket = socket();
    let peer = NetClient::connect(&peer_socket.local_addr().unwrap().to_string()).unwrap();
    let mut remote = Link {
        socket: peer_socket,
        server: addr,
        client: SocketAddr::from(([127, 0, 0, 1], peer.socket.local_addr().unwrap().port())),
        pending: vec![],
        serial: 0,
        dropped: 0,
    };
    let mut clients = [host, peer, NetClient::connect(&addr.to_string()).unwrap()];
    let mut wait = |c: &mut [NetClient; 3], ready: fn(&[NetClient; 3]) -> bool| {
        let start = Instant::now();
        while !ready(c) {
            link.pump(0, 0);
            remote.pump(0, 0);
            for p in c.iter_mut() {
                p.poll();
            }
            assert!(
                start.elapsed().as_secs() < 8,
                "stage timeout {:?}",
                c.each_ref().map(|p| &p.last_error)
            );
            thread::sleep(Duration::from_millis(2));
        }
    };
    let mut profile = crate::profile::Profile::legacy();
    if zero.is_some() {
        profile.combat.spawn_invuln = 0.;
        let t = &mut profile.tuning;
        for g in t
            .catalog
            .iter_mut()
            .chain([&mut t.carbine, &mut t.crossbow, &mut t.shotgun])
        {
            g.set(Field::Offset, 0.);
            g.set(Field::MuzzleSpread, 0.);
        }
    }
    let scope = crate::profile::enter(Some(std::sync::Arc::new(profile.clone())));
    clients[0].create_room(
        "A".into(),
        0,
        RoomConfig {
            fog_of_war: false,
            ..Default::default()
        },
    );
    drop(scope);
    wait(&mut clients, |c| c[0].lobby.is_some());
    let code = clients[0].lobby.as_ref().unwrap().code.clone();
    clients[1].join_room(code.clone(), "B".into(), 1);
    wait(&mut clients, |c| c[1].lobby.is_some());
    clients[2].join_as(code, "C".into(), 2, true);
    wait(&mut clients, |c| {
        c.iter()
            .all(|p| p.lobby.as_ref().is_some_and(|l| l.slots.len() == 3))
    });
    let (side, cells) = encode_board_rle(&Board::blank_with_side(24));
    clients[0].send(&ClientPacket::HostSetCustomMap(CustomMap {
        side,
        cells,
        spawns: if zero.is_some() {
            let offsets = [
                (5, 0),
                (-5, 0),
                (0, 5),
                (0, -5),
                (4, 4),
                (-4, 4),
                (4, -4),
                (-4, -4),
            ];
            let (dx, dy) = offsets[(weapon_to_u8(weapon) as usize + mode as usize) % 8];
            vec![
                (10, 10),
                ((10i32 + dx) as _, (10i32 + dy) as _),
                (3, 18),
                (18, 18),
            ]
        } else {
            vec![(8, 10), (18, 10), (4, 4), (19, 19)]
        },
        deployment: None,
    }));
    wait(&mut clients, |c| {
        c[0].lobby.as_ref().unwrap().custom_map.is_some()
    });
    for (i, p) in clients.iter().enumerate() {
        p.update_player(i as u8, Some(i as u8), true);
    }
    wait(&mut clients, |c| {
        c[0].lobby
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .all(|s| s.spectator || s.ready)
    });
    let slots = &clients[0].lobby.as_ref().unwrap().slots;
    assert!(slots.iter().all(|s| s.is_human));
    assert_eq!(slots.iter().filter(|s| !s.spectator).count(), 2);
    clients[0].host_start_match();
    wait(&mut clients, |c| {
        c.iter().all(|p| p.pending_match_start.is_some())
    });
    assert!(clients[2].pending_match_start.as_ref().unwrap().spectator);
    for (i, p) in clients[..2].iter().enumerate() {
        let w = if i == 0 {
            weapon
        } else if mode == 6 {
            WeaponKind::Crossbow
        } else {
            WeaponKind::Carbine
        };
        p.send_prep_action(NetPrepAction::SelectWeapon(weapon_to_u8(w)));
        p.send_prep_action(NetPrepAction::RequestDeploy);
    }
    wait(&mut clients, |c| {
        c.iter().all(|p| {
            p.latest_snapshot.as_ref().is_some_and(|s| {
                s.prep_timer <= 0. && s.fighters.len() == 2 && s.fighters.iter().all(|f| f.hp > 0.)
            })
        })
    });
    let snap = clients[0].latest_snapshot.as_ref().unwrap();
    let f = snap.fighters.iter().find(|f| f.slot == 0).unwrap();
    let target = snap.fighters.iter().find(|f| f.slot == 1).unwrap();
    let aim = (vec2(target.x, target.y) - vec2(f.x, f.y)).normalize();
    let w = weapon_from_u8(f.weapon);
    assert_eq!(w, weapon);
    if mode == 0 && zero.is_none() {
        playback_probe(snap);
    }
    let mut games: Vec<_> = (0..3)
        .map(|i| {
            let mut game = Box::new(Game::with_tuning(
                Map::Skirmish(fixture()),
                profile.tuning,
                profile.targets,
                profile.weapons.clone(),
            ));
            game.battle.as_mut().unwrap().enable_server_authoritative();
            game.player.equip_fresh(if i == 1 {
                weapon_from_u8(target.weapon)
            } else {
                w
            });
            game.player.pos = vec2(f.x, f.y);
            game.player.aim = if i == 1 { -aim } else { aim };
            game
        })
        .collect();
    let mut probes: [crate::online::gun_input::Probe; 3] = Default::default();
    let start = Instant::now();
    let mut arrival = [usize::MAX; 3];
    let mut first = [usize::MAX; 3];
    let mut hits = 0;
    let mut frames = [0; 3];
    let mut last = [0; 3];
    let mut auth = 0;
    let mut terminal_lanes = std::collections::BTreeSet::new();
    let mut observed = std::collections::BTreeSet::new();
    let mut errors = [0f32; 2];
    let mut samples = [0; 2];
    let point = vec2(target.x, target.y);
    let mut check = |idx: usize, a: Vec2, b: Vec2| {
        if a.distance(b) > 2. {
            let e = (b - a).normalize().perp_dot(point - a).abs();
            errors[idx] = errors[idx].max(e);
            samples[idx] += 1;
        }
    };
    for frame in 0..if zero.is_some() { 108 } else { 3 * hz } {
        link.pump(frame, net);
        remote.pump(frame, net);
        let mut heads = [0.; 3];
        for (i, p) in clients.iter_mut().enumerate() {
            p.poll();
            for event in p.new_events.drain(..) {
                if i < 2
                    && let NetEventKind::Shot {
                        slot,
                        shot_id,
                        weapon,
                        ..
                    } = event.kind
                    && slot == i as u8
                {
                    probes[i].confirm(shot_id, weapon_from_u8(weapon));
                }
                if i == 2
                    && let NetEventKind::Shot {
                        slot,
                        shot_id,
                        tick,
                        ..
                    } = event.kind
                {
                    println!("shot,{mode},{slot},{shot_id},{tick},{frame}");
                    assert!(observed.insert((slot, shot_id)));
                }
                if i == 2
                    && let NetEventKind::Damage {
                        attacker: 0, units, ..
                    } = event.kind
                {
                    hits += 1;
                    println!("damage,{mode},{frame},{units}");
                }
            }
            let s = p.latest_snapshot.as_ref().unwrap();
            if !s.trails.is_empty() {
                arrival[i] = arrival[i].min(frame);
            }
            if s.tick > last[i] {
                if i == 2 {
                    if zero.is_some() {
                        for t in s.trails.iter().filter(|t| t.owner == 0 && t.shot == 1) {
                            check(1, vec2(t.x0, t.y0), vec2(t.x1, t.y1));
                        }
                    }
                    for x in s.trails.iter().filter(|x| x.owner == 0 && x.tick > last[i] && x.terminal) {
                        assert!(terminal_lanes.insert((x.shot, x.lane)), "duplicate terminal {w:?}");
                        auth += 1;
                    }
                }
                last[i] = s.tick;
                probes[i].poll(&mut games[i], s, i == 2);
            }
            let game = &mut games[i];
            game.battle.as_mut().unwrap().trails.clear();
            game.crossbow_bolts.clear();
            if i == 0 || (i == 1 && mode == 6) {
                let down = if i == 1 || mode == 4 || zero.is_some() {
                    frame == 30
                } else {
                    [30, 70, 110].iter().any(|t| frame * 60 == t * hz)
                };
                probes[i].sample(game, p, down, frame as f32 * dt, dt);
            }
            probes[i].flights.draw_frame(game, dt, i as u8);
            let trails = &game.battle.as_ref().unwrap().trails;
            if zero.is_some() && i == 0 && frame == 30 {
                for t in trails {
                    check(0, t.from, t.to);
                }
                for t in &game.crossbow_bolts {
                    check(0, t.pos, t.pos + t.vel);
                }
            }
            if let Some(x) = trails
                .last()
                .map(|t| t.to.x)
                .or_else(|| game.crossbow_bolts.last().map(|b| b.pos.x))
            {
                heads[i] = x;
                first[i] = first[i].min(frame);
                frames[i] += 1;
            }
        }
        println!(
            "udp,{mode},{frame},{},{},{},{},{},{},{}",
            last[0],
            last[1],
            last[2],
            heads[0],
            heads[1],
            heads[2],
            clients[0].latest_snapshot.as_ref().unwrap().local_shots
        );
        while start.elapsed().as_secs_f64() < (frame + 1) as f64 / hz as f64 {
            link.pump(frame, net);
            remote.pump(frame, net);
            thread::sleep(Duration::from_millis(1));
        }
    }
    let s = clients[0].latest_snapshot.as_ref().unwrap();
    println!(
        "result,{mode},{w:?},{arrival:?},{first:?},{frames:?},shots={},terminal={auth},hits={hits},dropped={}",
        s.local_shots,
        link.dropped + remote.dropped
    );
    if zero.is_some() {
        println!(
            "sight LAN={} weapon={w:?} aim={aim:?} samples={samples:?} prediction={} authority={}",
            mode == 0,
            errors[0],
            errors[1]
        );
        assert!(hits > 0, "zero spread must inflict damage");
        assert!(samples.iter().all(|n| *n > 0) && errors.iter().all(|e| *e < 0.01));
    }
    assert_eq!(first[0], hz / 2);
    assert!(first.iter().all(|t| *t < hz * 3));
    assert!(s.local_shots > 0 && s.local_shots <= 3);
    // The break-action and magazine-fed shotguns are catalog weapons.
    // Validate their configured pellet count, including each terminal ID.
    let lanes = match w {
        WeaponKind::Shotgun => profile.tuning.shotgun[Field::Pellets],
        WeaponKind::Carbine => profile.tuning.carbine[Field::Pellets],
        WeaponKind::Crossbow => profile.tuning.crossbow[Field::Pellets],
        _ => profile.tuning.catalog[w.asset_index().unwrap()][Field::Pellets],
    } as usize;
    assert!(lanes > 0);
    assert_eq!(auth, s.local_shots as usize * lanes);
    for id in 1..=s.local_shots {
        assert_eq!(terminal_lanes.iter().filter(|(shot, _)| *shot == id).count(), lanes);
    }
    if zero.is_some() {
        assert_eq!(samples[0], lanes, "first predicted volley {w:?}");
    }
    for i in 0..if mode == 6 { 2 } else { 1 } {
        let s = clients[i].latest_snapshot.as_ref().unwrap();
        let g = &games[i].player;
        let display = match g.weapon.unwrap() {
            WeaponKind::Crossbow => g.crossbow.rounds,
            WeaponKind::Shotgun => g.shotgun.rounds,
            _ => g.carbine.rounds(),
        };
        println!(
            "ids,{mode},{i},{:?},confirmed={},ammo={}/{}",
            probes[i].predicted, s.local_shots, display, s.local_ammo
        );
        assert!(probes[i].settled());
        for id in 1..=s.local_shots {
            assert!(observed.contains(&(s.local_slot, id)));
            assert!(probes[i].predicted.iter().any(|p| p.0 == id));
        }
        assert_eq!(u16::from(display), s.local_ammo);
        if mode == 6 {
            assert!(s.local_shots > 0);
        }
    }
    tx.send(()).unwrap();
    worker.join().unwrap();
}

// Supply one lost snapshot, a one-tick flight, duplicate/out-of-order packets,
// and a two-tick bolt. Exercise the exact presentation queue at 120 Hz.
fn playback_probe(template: &WorldSnapshot) {
    let mut packet = template.clone();
    let mut game = Game::for_map(Map::Skirmish(fixture()));
    let mut q = crate::online::flights::Flights::default();
    packet.tick = 10;
    packet.trails.clear();
    q.receive(&packet, true);
    q.draw_frame(&mut game, 2. * DT, 0);
    let old = packet.clone();
    packet.tick = 14;
    for tick in 11..=13 {
        let special = if tick == 11 {
            None
        } else {
            Some(WeaponKind::Crossbow)
        };
        let x = 20. * (tick - 11) as f32;
        packet.trails.push(NetTrail {
            weapon: special.unwrap_or(WeaponKind::Carbine),
            tick,
            owner: 1,
            shot: if tick == 11 { 1 } else { 2 },
            lane: 0,
            special,
            terminal: tick != 12,
            x0: x,
            y0: 100.,
            x1: x + 20.,
            y1: 100.,
            height: 10.,
            is_human: true,
        });
    }
    q.receive(&packet, true);
    q.receive(&packet, true);
    q.receive(&old, true);
    let mut heads = vec![];
    for _ in 0..12 {
        game.crossbow_bolts.clear();
        q.draw_frame(&mut game, 0.5 * DT, 0);
        heads.extend(game.crossbow_bolts.iter().map(|b| b.pos.x));
    }
    let lines = &game.battle.as_ref().unwrap().trails;
    assert_eq!(lines.len(), 2);
    assert_eq!(
        (lines[0].from.x, lines[0].to.x, lines[1].to.x),
        (0., 10., 20.)
    );
    assert_eq!(heads, [30., 40., 50., 60.]);
    println!("playback,120Hz,short=2,bolt={heads:?}");

    // After a gap the first segment must be visible immediately, even if
    // the next snapshot is late. Consume it once and never cross its end.
    packet.tick = 22;
    let mut first = packet.trails[0];
    first.tick = 22;
    first.shot = 3;
    first.terminal = false;
    packet.trails = vec![first];
    q.receive(&packet, true);
    let mut head = first.x0;
    for _ in 0..4 {
        game.battle.as_mut().unwrap().trails.clear();
        q.draw_frame(&mut game, DT, 0);
        let trail = game.battle.as_ref().unwrap().trails.last().unwrap();
        assert_eq!(trail.from.x, head);
        head = trail.to.x;
        assert!(head > trail.from.x && head <= first.x1);
    }
    assert_eq!(head, first.x1);
    q.receive(&packet, true);
    game.battle.as_mut().unwrap().trails.clear();
    q.draw_frame(&mut game, DT, 0);
    assert!(game.battle.as_ref().unwrap().trails.is_empty());

    // Three lost broadcasts. Recover only the missing final segment, never
    // the previously displayed sweep or a duplicate of the terminal packet.
    packet.tick = 30;
    let mut end = first;
    end.tick = 23;
    end.terminal = true;
    end.x0 = first.x1;
    end.x1 = first.x1 + 20.;
    assert!(!first.in_history(packet.tick));
    assert!(end.in_history(packet.tick));
    assert!(!end.in_history(end.tick + 16));
    packet.trails = vec![first, end];
    q.receive(&packet, true);
    let mut x = end.x0;
    for _ in 0..12 {
        q.receive(&packet, true);
        game.battle.as_mut().unwrap().trails.clear();
        q.draw_frame(&mut game, DT, 0);
        for t in &game.battle.as_ref().unwrap().trails {
            assert_eq!(t.from.x, x);
            assert!(t.to.x > x && t.to.x <= end.x1);
            x = t.to.x;
        }
    }
    assert_eq!(x, end.x1);
}
