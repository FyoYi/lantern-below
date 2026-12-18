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

fn server_command(path: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    command
}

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
fn udp_slot_selection_survives_overtaken_input_and_is_consumed_once() {
    use lantern_below::net::protocol::{ClientPacket, INPUT_BLOCKED, decode_packet};
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let mut client = NetClient::connect(&socket.local_addr().unwrap().to_string()).unwrap();
    let receive = || {
        let mut buf = [0u8; 1024];
        loop {
            let (len, _) = socket.recv_from(&mut buf).unwrap();
            if let Some(ClientPacket::Input(input)) = decode_packet(&buf[..len]) {
                return input;
            }
        }
    };
    client.send_input(NetInput { switch_slot: 2, ..Default::default() });
    let mut delayed = receive();
    client.send_input(NetInput { move_x: 100, ..Default::default() });
    let mut first = receive();
    first.filter_switch(0);
    assert_eq!((first.switch_slot, first.move_x), (2, 100));
    delayed.filter_switch(first.seq);
    assert_eq!(delayed.switch_slot, 255);
    client.send_input(NetInput::default());
    let mut duplicate = receive();
    duplicate.filter_switch(first.seq);
    assert_eq!(duplicate.switch_slot, 255);
    client.send_input(NetInput { switch_slot: 3, ..Default::default() });
    assert_eq!(receive().switch_slot, 3);
    client.send_input(NetInput { flags: INPUT_BLOCKED, ..Default::default() });
    assert_eq!(receive().switch_slot, 255);
    client.send_input(NetInput::default());
    assert_eq!(receive().switch_slot, 255);
}

#[test]
fn udp_two_clients_plus_bot_full_match_loop() {
    let exe = std::path::Path::new("target/release/lantern-server.exe");
    assert!(
        exe.exists(),
        "Build lantern-server first: cargo build --release --no-default-features --features server --bin lantern-server"
    );

    let port = 17877u16;
    let child = server_command(exe)
        .arg("--loopback")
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

    use lantern_below::{
        ammo::AmmoCaliber,
        grenade::SlotItem,
        inventory::BackpackKind,
        inventory_action::{InventoryAction, PendingOrigin},
        net::protocol::ClientPacket,
    };
    let s = host.latest_snapshot.as_ref().unwrap();
    let active = s.local_active_slot;
    let main = s.local_loadout[active as usize].unwrap().to_engine();
    let SlotItem::Weapon(kind) = main.item else {
        panic!("expected weapon")
    };
    let cal = AmmoCaliber::for_weapon(kind).unwrap();
    assert_eq!(s.inventory.backpack, Some(BackpackKind::Lv1));
    assert_eq!(s.inventory.ammo_count(cal), cal.starting_count());
    assert_eq!(s.local_reserve_ammo, cal.starting_count());
    let initial = s.local_ammo;
    // A received request is not proof of a reload. The full initial
    // magazine must remain unchanged, including the reserve and phase.
    let rejected = host.send_input(NetInput {
        flags: lantern_below::net::protocol::INPUT_RELOAD,
        ..Default::default()
    });
    assert!(wait_until(Duration::from_secs(1), || {
        host.poll();
        guest.poll();
        host.latest_snapshot.as_ref().is_some_and(|s| {
            s.ack_input_seq >= rejected
                && s.local_ammo == initial
                && s.local_reserve_ammo == cal.starting_count()
                && s.fighters.iter().any(|f| f.slot == s.local_slot && f.reload.is_none())
        })
    }));
    for target in [3, active] {
        host.send_input(NetInput {
            switch_slot: target,
            ..Default::default()
        });
        assert!(wait_until(Duration::from_secs(1), || {
            host.poll();
            guest.poll();
            host.latest_snapshot.as_ref().is_some_and(|s| {
                s.local_active_slot == target
                    && s.fighters.iter().any(|f| {
                        f.slot == s.local_slot
                            && f.held
                                == s.local_loadout[target as usize].map(|v| v.to_engine().item)
                    })
            })
        }));
    }
    assert_eq!(host.latest_snapshot.as_ref().unwrap().local_ammo, initial);
    let packet = ClientPacket::InventoryAction {
        match_id: host.latest_snapshot.as_ref().unwrap().match_id,
        seq: 1,
        action: InventoryAction::Drag(PendingOrigin::CombatSlot(3), [160., 80.]),
    };
    host.send(&packet);
    host.send(&packet);
    assert!(wait_until(Duration::from_secs(1), || {
        host.poll();
        guest.poll();
        host.latest_snapshot.as_ref().is_some_and(|s| {
            s.local_loadout[3].is_none()
                && s.inventory
                    .items
                    .iter()
                    .filter(|e| {
                        matches!(
                            e.kind,
                            lantern_below::inventory::InvItemKind::Throwable { .. }
                        )
                    })
                    .count()
                    == 1
        })
    }));
    assert!(guest.latest_snapshot.as_ref().unwrap().local_loadout[3].is_some());
    let item = host
        .latest_snapshot
        .as_ref()
        .unwrap()
        .inventory
        .items
        .iter()
        .find(|e| {
            matches!(
                e.kind,
                lantern_below::inventory::InvItemKind::Throwable { .. }
            )
        })
        .unwrap()
        .id;
    host.send(&ClientPacket::InventoryAction {
        match_id: host.latest_snapshot.as_ref().unwrap().match_id,
        seq: 2,
        action: InventoryAction::Quick(PendingOrigin::BagItem(item)),
    });
    assert!(wait_until(Duration::from_secs(1), || {
        host.poll();
        host.latest_snapshot.as_ref().unwrap().local_loadout[3].is_some()
    }));

    // The second player must never operate the first human's bag or take a distant drop.
    let before = host
        .latest_snapshot
        .as_ref()
        .unwrap()
        .inventory
        .ammo_count(cal);
    let bag_id = guest.latest_snapshot.as_ref().unwrap().inventory.items[0].id;
    guest.send(&ClientPacket::InventoryAction {
        match_id: guest.latest_snapshot.as_ref().unwrap().match_id,
        seq: 1,
        action: InventoryAction::Drag(PendingOrigin::BagItem(bag_id), [30., 80.]),
    });
    assert!(wait_until(Duration::from_secs(1), || {
        guest.poll();
        host.poll();
        guest.latest_snapshot.as_ref().is_some_and(|s| {
            s.inventory_ack == 1 && s.inventory.items.is_empty() && !s.drops.is_empty()
        })
    }));
    assert_eq!(
        host.latest_snapshot
            .as_ref()
            .unwrap()
            .inventory
            .ammo_count(cal),
        before
    );
    guest.send_input(NetInput {
        flags: lantern_below::net::protocol::INPUT_INTERACT,
        switch_slot: 255,
        ..Default::default()
    });
    assert!(wait_until(Duration::from_secs(1), || {
        guest.poll();
        host.poll();
        guest
            .latest_snapshot
            .as_ref()
            .is_some_and(|s| !s.inventory.items.is_empty() && s.local_reserve_ammo > 0)
    }));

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

#[test]
fn udp_custom_control_and_spectator() {
    use lantern_below::{
        editor::{board::Board, combat::ShopItem},
        net::protocol::{ClientPacket, CustomMap, encode_board_rle},
    };
    let child = server_command("target/release/lantern-server.exe")
        .args(["--loopback", "--port", "17878"])
        .spawn()
        .unwrap();
    let _guard = ServerGuard(child);
    thread::sleep(Duration::from_millis(200));
    let mut host = NetClient::connect("127.0.0.1:17878").unwrap();
    let mut guest = NetClient::connect("127.0.0.1:17878").unwrap();
    let timeout = Duration::from_secs(4);
    assert!(wait_until(timeout, || {
        host.poll();
        guest.poll();
        host.connected && guest.connected
    }));
    host.create_room(
        "Builder".into(),
        0,
        RoomConfig {
            control_point: true,
            ..Default::default()
        },
    );
    assert!(wait_until(timeout, || {
        host.poll();
        host.lobby.is_some()
    }));
    guest.join_room(
        host.lobby.as_ref().unwrap().code.clone(),
        "Observer".into(),
        1,
    );
    assert!(wait_until(timeout, || {
        host.poll();
        guest.poll();
        guest.lobby.is_some()
    }));
    let (side, cells) = encode_board_rle(&Board::blank_with_side(24));
    let map = CustomMap {
        deployment: Some(lantern_below::net::protocol::Deployment {
            config: RoomConfig { control_point: true, fog_of_war: false, seed: 2468, ..Default::default() },
            zone_count: 2,
            throwable: lantern_below::grenade::GrenadeKind::Smoke,
            crate_pool: lantern_below::editor::combat::default_crate_pool(),
            positions: (0..4).map(|i| (lantern_below::weapon::WeaponKind::Carbine,
                lantern_below::armor::ArmorLevel::Lv1, i % 2)).collect(),
        }),
        side,
        cells,
        spawns: vec![(3, 3), (18, 18), (3, 18), (18, 3)],
    };
    guest.send(&ClientPacket::HostSetCustomMap(map.clone()));
    guest.send(&ClientPacket::Spectate(true));
    assert!(wait_until(timeout, || {
        host.poll();
        host.lobby
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .any(|s| s.spectator)
    }));
    assert!(host.lobby.as_ref().unwrap().custom_map.is_none());
    host.send(&ClientPacket::HostSetCustomMap(map.clone()));
    assert!(wait_until(timeout, || {
        host.poll();
        guest.poll();
        guest
            .lobby
            .as_ref()
            .unwrap()
            .custom_map
            .as_ref()
            .is_some_and(|m| m.spawns == map.spawns)
    }));
    host.host_start_match();
    assert!(wait_until(timeout, || {
        host.poll();
        guest.poll();
        guest.latest_snapshot.is_some() && host.latest_snapshot.is_some()
    }));
    let init = guest.pending_match_start.take().unwrap();
    assert!(init.spectator && init.config.control_point);
    assert_eq!(init.seed, 2468);
    assert!(!init.config.fog_of_war);
    assert_eq!(init.board_side, side);
    assert_eq!(init.spawn_points, map.spawns);
    assert!(init.slots.iter().all(|s| s.slot != init.local_slot));
    let s = guest.latest_snapshot.as_ref().unwrap();
    assert_eq!(s.fighters.len(), init.slots.len());
    assert!(s.inventory.items.is_empty());
    let gold = host.latest_snapshot.as_ref().unwrap().local_gold;
    assert!(gold >= lantern_below::editor::combat::Battle::shop_price(ShopItem::Ammo));
    {
        host.send_prep_action(NetPrepAction::BuyShopItem(ShopItem::Ammo));
        assert!(wait_until(timeout, || {
            host.poll();
            host.latest_snapshot
                .as_ref()
                .is_some_and(|s| s.local_gold < gold && s.ammo_packs == 1)
        }));
    }
    host.send_prep_action(NetPrepAction::RequestDeploy);
    assert!(wait_until(timeout, || {
        host.poll();
        guest.poll();
        guest.latest_snapshot.as_ref().is_some_and(|s| {
            s.prep_timer <= 0.
                && !s.control_zones.is_empty()
                && s.control_zones.len() == 2
                && s.fighters.iter().all(|f| f.hp > 0.)
        })
    }));
    host.host_return_lobby();
    assert!(wait_until(timeout, || {
        host.poll();
        guest.poll();
        host.pending_return_lobby && guest.pending_return_lobby
    }));
    for client in [&host, &guest] {
        let lobby = client.lobby.as_ref().unwrap();
        let restored = lobby.custom_map.as_ref().unwrap();
        assert_eq!(lobby.config.seed, 2468);
        assert_eq!(restored.cells, map.cells);
        assert_eq!(restored.spawns, map.spawns);
        assert_eq!(restored.deployment.as_ref().unwrap().zone_count, 2);
    }
    guest.pending_return_lobby = false;
    host.host_start_match();
    assert!(wait_until(timeout, || {
        host.poll();
        guest.poll();
        guest.pending_match_start.is_some()
    }));
    let next = guest.pending_match_start.as_ref().unwrap();
    assert_ne!(next.match_id, init.match_id);
    assert_eq!(next.seed, init.seed);
    assert_eq!(next.board_rle, init.board_rle);
    assert_eq!(next.spawn_points, init.spawn_points);
    assert!(next.config.control_point);
}

#[test]
fn udp_recover_lost_start_and_ignore_reordered_snapshots() {
    use lantern_below::net::protocol::{ServerPacket, decode_packet};
    use std::net::{SocketAddr, UdpSocket};
    let _server = ServerGuard(server_command("target/release/lantern-server.exe")
        .args(["--loopback", "--port", "17879"]).spawn().unwrap());
    thread::sleep(Duration::from_millis(220));
    let server: SocketAddr = "127.0.0.1:17879".parse().unwrap();
    let proxy = UdpSocket::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let mut player = NetClient::connect(&proxy.local_addr().unwrap().to_string()).unwrap();
    let mut client = None;
    let mut starts = 0;
    let mut queued = Vec::new();
    let mut reordered = 0;
    let mut max_tick = 0;
    let mut created = false;
    let mut started = false;
    let mut deployed = false;
    let mut buf = vec![0; 65535];
    assert!(wait_until(Duration::from_secs(8), || {
        while let Ok((len, from)) = proxy.recv_from(&mut buf) {
            let packet = &buf[..len];
            if from == server {
                // Directory pages are outside the v8 gameplay envelope.
                if packet.starts_with(b"LRP2") || packet.starts_with(b"LBC9") {
                    queued.push((Instant::now() + Duration::from_millis(85), packet.to_vec()));
                    continue;
                }
                let mut lag = 85;
                match decode_packet::<ServerPacket>(packet).unwrap() {
                    ServerPacket::MatchStart(_) => {
                        starts += 1;
                        if starts == 1 { continue; }
                    }
                    ServerPacket::Snapshot(s) if s.tick % 8 == 0 => {
                        lag += 110;
                        reordered += 1;
                    }
                    _ => {}
                }
                queued.push((Instant::now() + Duration::from_millis(lag), packet.to_vec()));
            } else {
                client = Some(from);
                proxy.send_to(packet, server).unwrap();
            }
        }
        queued.retain(|(at, data)| {
            if *at > Instant::now() { return true; }
            proxy.send_to(data, client.unwrap()).unwrap();
            false
        });
        player.poll();
        if player.connected && !created {
            player.create_room("Recovery".into(), 0, RoomConfig::default());
            created = true;
        }
        if player.lobby.is_some() && !started {
            player.host_start_match();
            started = true;
        }
        if let Some(init) = player.pending_match_start.take() {
            assert!(!deployed);
            assert_eq!(init.local_slot, player.lobby.as_ref().unwrap().your_slot);
            player.send_prep_action(NetPrepAction::RequestDeploy);
            deployed = true;
        }
        if let Some(s) = &player.latest_snapshot {
            assert!(s.tick >= max_tick);
            max_tick = s.tick;
            return deployed && s.tick > 50 && s.fighters.iter().any(|f| f.slot == s.local_slot && f.hp > 0.);
        }
        false
    }));
    assert!(starts >= 2 && reordered >= 4);
}

#[path = "support/server_rooms.rs"]
mod server_rooms;

#[test]
fn udp_profile_two_simultaneous_rooms_restore() {
    use lantern_below::gun_settings::Field;
    use lantern_below::profile::{Profile, enter};
    // Give both the client and server a real but isolated config root.
    let Some(exe) = std::env::var_os("LANTERN_PROFILE_TEST_SERVER") else {
        let temp=std::env::temp_dir().join(format!("lb-personal-{}",std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        std::fs::create_dir(temp.join("config")).unwrap();
        let status=server_command(std::env::current_exe().unwrap())
            .env("LOCALAPPDATA",&temp).env("APPDATA",&temp)
            .env("LANTERN_PROFILE_TEST_SERVER",std::fs::canonicalize("target/release/lantern-server.exe").unwrap())
            .current_dir(&temp)
            .args(["--exact","udp_profile_two_simultaneous_rooms_restore","--nocapture"])
            .status().unwrap();
        std::fs::remove_dir_all(temp).unwrap();
        assert!(status.success());
        return;
    };
    let child = server_command(&exe)
        .args(["--loopback", "--port", "17885"])
        .spawn()
        .unwrap();
    let guard = ServerGuard(child);
    thread::sleep(Duration::from_millis(250));
    let connect = || NetClient::connect("127.0.0.1:17885").unwrap();
    let mut hosts = [connect(), connect()];
    let wait = Duration::from_secs(5);
    let base = Profile::legacy();
    let values = [135., 213.];
    let dir = lantern_below::balance::config_root().join("profiles");
    let store = lantern_below::profile::Store(dir.clone());
    store.save("Mine", &base, true).unwrap();
    store.select("Mine").unwrap();
    let path = store.path("Mine").unwrap();
    let personal = std::fs::read(&path).unwrap();
    let mut codes = Vec::new();
    for (i, h) in hosts.iter_mut().enumerate() {
        let mut profile = base.clone();
        profile.combat.max_hp = values[i];
        let frost = lantern_below::weapon::WeaponKind::Frost.asset_index().unwrap();
        profile.tuning.catalog[frost].set(Field::Damage, values[i]);
        profile
            .tuning
            .carbine
            .set(Field::AutoInterval, [0.19, 0.37][i]);
        let scope = enter(Some(std::sync::Arc::new(profile)));
        h.create_room("Owner".into(), 0, RoomConfig::default());
        drop(scope);
        assert!(wait_until(wait, || {
            h.poll();
            h.download.profile.is_some()
        }));
        codes.push(h.lobby.as_ref().unwrap().code.clone());
        h.host_add_bot(1, 1);
        h.host_start_match();
    }
    assert!(wait_until(wait, || {
        for h in &mut hosts {
            h.poll();
        }
        hosts.iter().all(|h| h.pending_match_start.is_some())
    }));
    for h in &mut hosts {
        h.send_prep_action(NetPrepAction::RequestDeploy);
    }
    assert!(wait_until(wait, || {
        for h in &mut hosts {
            h.poll();
        }
        hosts.iter().enumerate().all(|(i, h)| {
            h.latest_snapshot
                .as_ref()
                .is_some_and(|s| s.fighters.iter().any(|f| f.slot == 0 && f.hp == values[i]))
        })
    }));
    let mut late = connect();
    for i in 0..2 {
        late.join_as(codes[i].clone(), "Late".into(), 1, true);
        assert!(wait_until(wait, || {
            hosts[i].poll();
            late.poll();
            late.download.profile.is_some()
                && late
                    .pending_match_start
                    .as_ref()
                    .is_some_and(|m| m.spectator)
        }));
        let remote = late.download.profile.clone().unwrap();
        assert_eq!(remote.combat.max_hp, values[i]);
        let frost = lantern_below::weapon::WeaponKind::Frost.asset_index().unwrap();
        assert_eq!(remote.tuning.catalog[frost][Field::Damage], values[i]);
        assert_eq!(remote.tuning.carbine[Field::AutoInterval], [0.19, 0.37][i]);
        {
            let _scope = enter(Some(remote));
            assert_eq!(lantern_below::editor::combat::max_hp(), values[i]);
        }
        late.leave_room();
        assert!(late.download.profile.is_none());
        assert_eq!(lantern_below::editor::combat::max_hp(), base.combat.max_hp);
        assert_eq!(std::fs::read(&path).unwrap(), personal);
    }
    drop(guard);
    assert!(wait_until(Duration::from_secs(11),||{
        hosts[0].poll();
        !hosts[0].connected && hosts[0].download.profile.is_none()
    }));
    let other=server_command(&exe).args(["--loopback","--port","17886"]).spawn().unwrap();
    let _other=ServerGuard(other);
    thread::sleep(Duration::from_millis(250));
    let mut fresh=NetClient::connect("127.0.0.1:17886").unwrap();
    fresh.create_room("New".into(),0,RoomConfig::default());
    assert!(wait_until(wait,||{fresh.poll();fresh.download.profile.is_some()}));
    assert_eq!(fresh.download.profile.as_ref().unwrap().bytes(),personal);
    fresh.leave_room();
    assert_eq!(store.startup().bytes(),personal);
    assert_eq!(std::fs::read(&path).unwrap(),personal);
    assert_eq!(std::fs::read(dir.join("active.txt")).unwrap(),b"Mine");
    assert_eq!(std::fs::read_dir(dir).unwrap().count(),2);
}
