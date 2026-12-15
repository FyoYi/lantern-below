use lantern_below::net::{
    client::NetClient,
    protocol::{
        INPUT_HELD, INPUT_PRESSED, NetInput, NetPrepAction, RoomConfig,
    },
};
use std::{
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

struct ServerGuard(Child);
impl Drop for ServerGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        thread::sleep(Duration::from_millis(12));
    }
    false
}

#[test]
fn udp_two_clients_plus_bot_full_match_loop() {
    let exe = std::path::Path::new("target/release/lantern-server.exe");
    assert!(
        exe.exists(),
        "Build lantern-server first: cargo build --release --no-default-features --features server --bin lantern-server"
    );

    let port = 17877u16;
    let child = Command::new(exe)
        .arg("--port")
        .arg(port.to_string())
        .spawn()
        .expect("spawn lantern-server");
    let _guard = ServerGuard(child);
    thread::sleep(Duration::from_millis(150));

    let addr = format!("127.0.0.1:{port}");
    let mut host = NetClient::connect(&addr).expect("host connect");
    let mut guest = NetClient::connect(&addr).expect("guest connect");

    assert!(
        wait_until(Duration::from_secs(3), || {
            host.poll();
            guest.poll();
            host.connected && guest.connected
        }),
        "both clients must receive Pong from server"
    );

    // Host creates a room and adds 1 AI bot
    let mut cfg = RoomConfig::default();
    cfg.seed = 424242;
    cfg.target_kills = 10;
    host.create_room("HostPlayer".to_owned(), 1, cfg);
    assert!(
        wait_until(Duration::from_secs(3), || {
            host.poll();
            host.lobby.is_some()
        }),
        "host must receive LobbyState"
    );
    let room_code = host.lobby.as_ref().unwrap().code.clone();
    let initial_bots = host
        .lobby
        .as_ref()
        .unwrap()
        .slots
        .iter()
        .filter(|s| !s.is_human)
        .count();
    assert_eq!(room_code.len(), 4);

    host.host_add_bot(1, 1);

    // Guest sees room in browser and joins by code
    guest.request_room_list();
    assert!(
        wait_until(Duration::from_secs(3), || {
            guest.poll();
            guest.rooms.iter().any(|r| r.code == room_code)
        }),
        "guest must see newly created room"
    );

    guest.join_room(room_code.clone(), "FriendPlayer".to_owned(), 2);
    assert!(
        wait_until(Duration::from_secs(3), || {
            host.poll();
            guest.poll();
            let g_ok = guest.lobby.as_ref().is_some_and(|l| {
                l.slots.iter().filter(|s| s.is_human).count() == 2
            });
            let h_ok = host.lobby.as_ref().is_some_and(|l| {
                l.slots.iter().filter(|s| s.is_human).count() == 2
                    && l.slots.iter().filter(|s| !s.is_human).count() == initial_bots + 1
            });
            g_ok && h_ok
        }),
        "both humans + added bot must appear in room lobby"
    );

    // Host starts match
    host.host_start_match();
    assert!(
        wait_until(Duration::from_secs(4), || {
            host.poll();
            guest.poll();
            host.pending_match_start.is_some() && guest.pending_match_start.is_some()
        }),
        "both clients must receive MatchStart"
    );

    let host_init = host.pending_match_start.take().unwrap();
    let guest_init = guest.pending_match_start.take().unwrap();
    assert_eq!(host_init.room_code, room_code);
    assert_eq!(guest_init.room_code, room_code);
    assert_ne!(host_init.local_slot, guest_init.local_slot);
    assert_eq!(host_init.slots.len(), 2 + initial_bots + 1);

    // Both deploy from prep overlay
    host.send_prep_action(NetPrepAction::RequestDeploy);
    guest.send_prep_action(NetPrepAction::RequestDeploy);

    assert!(
        wait_until(Duration::from_secs(4), || {
            host.poll();
            guest.poll();
            let h_alive = host.latest_snapshot.as_ref().is_some_and(|s| {
                s.fighters
                    .iter()
                    .any(|f| f.slot == host_init.local_slot && f.hp > 0.0)
            });
            let g_alive = guest.latest_snapshot.as_ref().is_some_and(|s| {
                s.fighters
                    .iter()
                    .any(|f| f.slot == guest_init.local_slot && f.hp > 0.0)
            });
            h_alive && g_alive
        }),
        "both players must deploy and appear alive in WorldSnapshot"
    );

    // Record host start position, send movement + shooting input, verify movement & snapshot updates
    let start_pos = host
        .latest_snapshot
        .as_ref()
        .unwrap()
        .fighters
        .iter()
        .find(|f| f.slot == host_init.local_slot)
        .map(|f| (f.x, f.y))
        .unwrap();

    let moved = wait_until(Duration::from_secs(2), || {
        host.send_input(NetInput {
            move_x: 100,
            move_y: 40,
            aim_x: 1.0,
            aim_y: 0.0,
            flags: INPUT_HELD | INPUT_PRESSED,
            switch_slot: 255,
            ..Default::default()
        });
        host.poll();
        guest.poll();
        host.latest_snapshot.as_ref().is_some_and(|s| {
            s.fighters
                .iter()
                .find(|f| f.slot == host_init.local_slot)
                .is_some_and(|f| {
                    let dx = f.x - start_pos.0;
                    let dy = f.y - start_pos.1;
                    dx * dx + dy * dy > 4.0
                })
        })
    });
    assert!(moved, "host fighter must move authoritatively on server after NetInput");

    // Host returns everyone to lobby
    host.host_return_lobby();
    assert!(
        wait_until(Duration::from_secs(3), || {
            host.poll();
            guest.poll();
            host.pending_return_lobby && guest.pending_return_lobby
        }),
        "both clients must receive ReturnToLobby"
    );
}

#[test]
#[ignore]
fn udp_remote_server_live_smoke() {
    let addr = std::env::var("LANTERN_REMOTE_ADDR")
        .unwrap_or_else(|_| lantern_below::net::DEFAULT_SERVER_ADDR.to_owned());
    let mut host = NetClient::connect(&addr).expect("host connect");
    let mut guest = NetClient::connect(&addr).expect("guest connect");

    assert!(
        wait_until(Duration::from_secs(4), || {
            host.poll();
            guest.poll();
            host.connected && guest.connected
        }),
        "failed to receive Pong from {addr} (check Aliyun UDP 7777 firewall rule!)"
    );
    println!("[remote-smoke] connected to {addr}! host RTT={}ms, guest RTT={}ms", host.ping_ms, guest.ping_ms);

    let mut cfg = RoomConfig::default();
    cfg.seed = 20261215;
    cfg.target_kills = 10;
    host.create_room("SmokeHost".to_owned(), 1, cfg);
    assert!(
        wait_until(Duration::from_secs(4), || {
            host.poll();
            host.lobby.is_some()
        }),
        "host must create room on remote server"
    );
    let code = host.lobby.as_ref().unwrap().code.clone();
    println!("[remote-smoke] created room {code}");

    guest.join_room(code.clone(), "SmokeGuest".to_owned(), 2);
    assert!(
        wait_until(Duration::from_secs(4), || {
            host.poll();
            guest.poll();
            guest.lobby.as_ref().is_some_and(|l| l.code == code)
        }),
        "guest must join room {code}"
    );

    host.host_start_match();
    assert!(
        wait_until(Duration::from_secs(4), || {
            host.poll();
            guest.poll();
            host.pending_match_start.is_some() && guest.pending_match_start.is_some()
        }),
        "both clients must receive MatchStart from remote server"
    );
    let h_init = host.pending_match_start.take().unwrap();
    let g_init = guest.pending_match_start.take().unwrap();

    host.send_prep_action(NetPrepAction::RequestDeploy);
    guest.send_prep_action(NetPrepAction::RequestDeploy);
    assert!(
        wait_until(Duration::from_secs(4), || {
            host.poll();
            guest.poll();
            let h_ok = host.latest_snapshot.as_ref().is_some_and(|s| {
                s.fighters.iter().any(|f| f.slot == h_init.local_slot && f.hp > 0.0)
            });
            let g_ok = guest.latest_snapshot.as_ref().is_some_and(|s| {
                s.fighters.iter().any(|f| f.slot == g_init.local_slot && f.hp > 0.0)
            });
            h_ok && g_ok
        }),
        "both clients must deploy and receive live WorldSnapshot"
    );
    println!(
        "[remote-smoke] live match tick={} fighters={} ping={}ms!",
        host.latest_snapshot.as_ref().unwrap().tick,
        host.latest_snapshot.as_ref().unwrap().fighters.len(),
        host.ping_ms
    );

    host.leave_room();
    guest.leave_room();
}
