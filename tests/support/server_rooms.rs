use super::*;
use lantern_below::net::{
    directory::{State, Status},
    protocol::{ClientPacket, ServerPacket, encode_packet},
};
use std::net::UdpSocket;

fn server(path: &str) -> (ServerGuard, String) {
    let addr = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let child = server_command(path)
        .args(["--loopback", "--port", &addr.port().to_string()])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_millis(180));
    (ServerGuard(child), addr.to_string())
}
#[track_caller]
fn wait(pred: impl FnMut() -> bool) {
    assert!(wait_until(Duration::from_secs(5), pred));
}
fn connect(addr: &str) -> NetClient {
    NetClient::connect(addr).unwrap()
}
fn refresh(c: &mut NetClient) {
    c.request_room_list();
    wait(|| {
        c.poll();
        c.directory_status() == Status::Ready
    });
}
fn race(c: &mut NetClient, code: &str, msg: &str) {
    assert!(c.join_listed(code, "late".into(), 0));
    assert!(!c.join_listed(code, "again".into(), 0));
    wait(|| {
        c.poll();
        c.last_error.as_ref().is_some_and(|s| s.contains(msg))
    });
    assert!(c.lobby.is_none() && !c.entering_room());
    wait(|| {
        c.poll();
        c.directory_status() == Status::Ready
    });
}
#[test]
fn server_rooms_live_directory() {
    let (_server, addr) = server("target/release/lantern-server.exe");
    let mut viewer = connect(&addr);
    wait(|| {
        viewer.poll();
        viewer.directory_status() == Status::Ready
    });
    assert!(viewer.rooms.is_empty());
    let mut hosts: Vec<_> = (0..67)
        .map(|i| {
            let mut h = connect(&addr);
            h.create_room(
                "private-name".into(),
                1,
                RoomConfig {
                    control_point: i == 0,
                    ..Default::default()
                },
            );
            wait(|| {
                h.poll();
                h.lobby.is_some()
            });
            h
        })
        .collect();
    let mut codes: Vec<_> = hosts
        .iter()
        .map(|h| h.lobby.as_ref().unwrap().code.clone())
        .collect();
    let full = codes[0].clone();
    let playing = codes[1].clone();
    let closing = codes[2].clone();
    codes.sort();
    wait(|| {
        viewer.poll();
        viewer.rooms.len() == codes.len()
    });
    assert_eq!(
        viewer.rooms.iter().map(|r| &r.code).collect::<Vec<_>>(),
        codes.iter().collect::<Vec<_>>()
    );
    assert!(
        viewer
            .rooms
            .iter()
            .all(|r| r.players == 1 && r.state == State::Open)
    );
    assert!(
        viewer
            .rooms
            .iter()
            .find(|r| r.code == full)
            .unwrap()
            .control_point
    );
    refresh(&mut viewer);
    let guests: Vec<_> = (0..7)
        .map(|i| {
            let mut g = connect(&addr);
            g.join_room(full.clone(), format!("guest{i}"), 1);
            wait(|| {
                g.poll();
                g.lobby.is_some()
            });
            g
        })
        .collect();
    guests[0].send(&ClientPacket::Spectate(true));
    wait(|| {
        hosts[0].poll();
        hosts[0]
            .lobby
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .any(|s| s.spectator)
    });
    race(&mut viewer, &full, "已满");
    let r = viewer.rooms.iter().find(|r| r.code == full).unwrap();
    assert_eq!(
        (&r.state, r.players, r.spectators, r.capacity),
        (&State::HumanLimit, 7, 1, 8)
    );
    assert!(!viewer.join_listed(&full, "blocked".into(), 0));
    hosts[1].host_add_bot(0, 1);
    hosts[1].host_start_match();
    wait(|| {
        hosts[1].poll();
        hosts[1].pending_match_start.is_some()
    });
    race(&mut viewer, &playing, "已开局");
    let r = viewer.rooms.iter().find(|r| r.code == playing).unwrap();
    assert_eq!((&r.state, r.bots), (&State::Playing, 3));
    hosts[1].host_return_lobby();
    wait(|| {
        hosts[1].poll();
        hosts[1].pending_return_lobby
    });
    hosts[2].leave_room();
    race(&mut viewer, &closing, "不存在");
    assert_eq!(viewer.rooms.len(), 66);
    assert!(!viewer.rooms.iter().any(|r| r.code == closing));
    assert!(
        viewer
            .rooms
            .iter()
            .any(|r| r.code == playing && r.state == State::Open)
    );
    let code = viewer
        .rooms
        .iter()
        .rev()
        .find(|r| r.state == State::Open)
        .unwrap()
        .code
        .clone();
    assert!(viewer.join_listed(&code, "viewer".into(), 0));
    wait(|| {
        viewer.poll();
        viewer.lobby.is_some()
    });
    assert_eq!(viewer.lobby.as_ref().unwrap().code, code);
    assert!(viewer.rooms.is_empty());
    viewer.leave_room();
    wait(|| {
        viewer.poll();
        viewer.directory_status() == Status::Ready
    });
    assert_eq!(viewer.rooms.len(), 66);
    let (_other, addr2) = server("target/release/lantern-server.exe");
    viewer = connect(&addr2);
    wait(|| {
        viewer.poll();
        viewer.directory_status() == Status::Ready
    });
    assert!(viewer.rooms.is_empty());
}

#[test]
fn server_rooms_timeout_and_foreign_replies() {
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let mut c = connect(&sock.local_addr().unwrap().to_string());
    let mut bytes = [0; 2048];
    let (_, peer) = sock.recv_from(&mut bytes).unwrap();
    sock.send_to(
        &encode_packet(&ServerPacket::Pong { client_time_ms: 0 }).unwrap(),
        peer,
    )
    .unwrap();
    wait(|| {
        c.poll();
        c.connected
    });
    let (n, _) = sock.recv_from(&mut bytes).unwrap();
    assert_eq!(n, 1024);
    let mut reply = b"LRP7".to_vec();
    reply.extend_from_slice(&bytes[4..12]);
    reply.extend_from_slice(&1u64.to_le_bytes());
    reply.extend_from_slice(&[0; 16]);
    UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .send_to(&reply, peer)
        .unwrap();
    sock.send_to(
        &encode_packet(&ServerPacket::RoomList(vec![])).unwrap(),
        peer,
    )
    .unwrap();
    wait(|| {
        c.poll();
        c.directory_status() == Status::Timeout
    });
    assert!(c.connected);
    c.request_room_list();
    thread::sleep(Duration::from_millis(320));
    c.poll();
    sock.send_to(&reply, peer).unwrap();
    thread::sleep(Duration::from_millis(30));
    c.poll();
    assert_eq!(c.directory_status(), Status::Loading);
}

#[test]
#[ignore = "set LANTERN_V8_SERVER to a pre-directory v8 executable"]
fn server_rooms_original_v8() {
    let (_server, addr) = server(&std::env::var("LANTERN_V8_SERVER").unwrap());
    let mut host = connect(&addr);
    wait(|| {
        host.poll();
        host.directory_status() == Status::Timeout
    });
    host.create_room("host".into(), 1, RoomConfig::default());
    wait(|| {
        host.poll();
        host.lobby.is_some()
    });
    let mut guest = connect(&addr);
    guest.join_room(host.lobby.as_ref().unwrap().code.clone(), "guest".into(), 1);
    wait(|| {
        guest.poll();
        guest
            .lobby
            .as_ref()
            .is_some_and(|l| l.slots.iter().filter(|s| s.is_human).count() == 2)
    });
}

#[test]
#[ignore = "runs a real-time AI match"]
fn server_rooms_settlement() {
    use lantern_below::{
        editor::board::Board,
        net::protocol::{CustomMap, encode_board_rle},
    };
    let (_server, addr) = server("target/release/lantern-server.exe");
    let mut host = connect(&addr);
    host.create_room(
        "host".into(),
        1,
        RoomConfig {
            target_kills: 5,
            team_preset: 1,
            ..Default::default()
        },
    );
    wait(|| {
        host.poll();
        host.lobby.is_some()
    });
    let (side, cells) = encode_board_rle(&Board::blank_with_side(24));
    for i in 0..4 {
        host.host_add_bot(i, i % 2);
    }
    host.send(&ClientPacket::HostSetCustomMap(CustomMap {
        side,
        cells,
        deployment: None,
        spawns: vec![
            (3, 3),
            (19, 19),
            (3, 19),
            (19, 3),
            (3, 11),
            (19, 11),
            (11, 3),
            (11, 19),
        ],
    }));
    wait(|| {
        host.poll();
        host.lobby.as_ref().unwrap().custom_map.is_some()
    });
    host.host_start_match();
    wait(|| {
        host.poll();
        host.pending_match_start.is_some()
    });
    host.send_prep_action(NetPrepAction::RequestDeploy);
    let mut viewer = connect(&addr);
    assert!(wait_until(Duration::from_secs(150), || {
        host.poll();
        viewer.poll();
        viewer
            .rooms
            .first()
            .is_some_and(|r| r.custom && r.state == State::Finished && r.bots == 6)
    }));
    assert!(host.latest_snapshot.as_ref().unwrap().match_ended);
    let code = viewer.rooms[0].code.clone();
    assert!(!viewer.join_listed(&code, "viewer".into(), 0));
    host.host_return_lobby();
    wait(|| {
        host.poll();
        viewer.poll();
        viewer.rooms[0].state == State::Open
    });
}

#[test]
fn server_rooms_all_slots_and_legacy_preview() {
    use lantern_below::net::protocol::decode_packet;
    let (_server, addr) = server("target/release/lantern-server.exe");
    let mut host = connect(&addr);
    host.create_room("host".into(), 1, RoomConfig::default());
    wait(|| {
        host.poll();
        host.lobby.is_some()
    });
    let code = host.lobby.as_ref().unwrap().code.clone();
    for i in 3..32 {
        host.host_add_bot(0, i % 2);
        wait(|| {
            host.poll();
            host.lobby.as_ref().unwrap().slots.len() == i as usize + 1
        });
    }
    let mut viewer = connect(&addr);
    wait(|| {
        viewer.poll();
        viewer.directory_status() == Status::Ready
    });
    let r = &viewer.rooms[0];
    assert_eq!((&r.state, r.players, r.bots), (&State::Full, 1, 31));
    assert!(!viewer.join_listed(&code, "blocked".into(), 0));
    let legacy = UdpSocket::bind("127.0.0.1:0").unwrap();
    legacy
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    legacy
        .send_to(&encode_packet(&ClientPacket::ListRooms).unwrap(), &addr)
        .unwrap();
    let mut bytes = [0; 1024];
    let (n, _) = legacy.recv_from(&mut bytes).unwrap();
    let Some(ServerPacket::RoomList(list)) = decode_packet(&bytes[..n]) else {
        panic!()
    };
    assert_eq!(list[0].code, code);
    host.leave_room();
    wait(|| {
        viewer.poll();
        viewer.directory_status() == Status::Ready && viewer.rooms.is_empty()
    });
}

#[test]
fn server_rooms_disconnect_clears_directory() {
    let (guard, addr) = server("target/release/lantern-server.exe");
    let mut host = connect(&addr);
    host.create_room("host".into(), 1, RoomConfig::default());
    wait(|| {
        host.poll();
        host.lobby.is_some()
    });
    let mut viewer = connect(&addr);
    wait(|| {
        viewer.poll();
        viewer.rooms.len() == 1
    });
    drop(guard);
    assert!(wait_until(Duration::from_secs(10), || {
        viewer.poll();
        viewer.directory_status() == Status::Offline
    }));
    assert!(viewer.rooms.is_empty() && !viewer.connected);
}
