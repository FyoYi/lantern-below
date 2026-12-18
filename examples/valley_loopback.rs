//! Real human seats only. Run against lantern-server --loopback.
use lantern_below::net::{client::NetClient, protocol::*};
use std::time::{Duration, Instant};
fn wait(cs: &mut [NetClient], f: impl Fn(&[NetClient]) -> bool) {
    let start = Instant::now();
    loop {
        for c in cs.iter_mut() {
            c.poll();
        }
        if f(cs) {
            return;
        }
        assert!(
            start.elapsed().as_secs() < 30,
            "{:?}",
            cs.iter().map(|c| &c.last_error).collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(4));
    }
}
fn main() {
    let port = std::env::args().nth(1).unwrap().parse::<u16>().unwrap();
    let mut cs: Vec<_> = (0..3)
        .map(|_| NetClient::connect(&format!("127.0.0.1:{port}")).unwrap())
        .collect();
    cs[0].create_room(
        "River".into(),
        0,
        RoomConfig {
            survival: true,
            ..Default::default()
        },
    );
    wait(&mut cs, |c| c[0].lobby.is_some());
    let code = cs[0].lobby.as_ref().unwrap().code.clone();
    cs[1].join_room(code.clone(), "Oak".into(), 1);
    wait(&mut cs, |c| c[1].lobby.is_some());
    cs[2].join_as(code, "Watch".into(), 2, true);
    wait(&mut cs, |c| {
        c.iter().all(|p| {
            p.lobby
                .as_ref()
                .is_some_and(|l| l.slots.len() == 3 && l.slots.iter().all(|s| s.is_human))
        })
    });
    cs[1].update_player(1, None, true);
    wait(&mut cs, |c| {
        c[0].lobby
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .all(|s| s.ready || s.spectator)
    });
    cs[0].host_start_match();
    wait(&mut cs, |c| {
        c.iter()
            .all(|p| p.pending_match_start.is_some() && p.latest_snapshot.is_some())
    });
    let init = cs[0].pending_match_start.as_ref().unwrap();
    let match_id = init.match_id;
    println!(
        "v{} seed={} sites={} humans=2 watch=1",
        PROTOCOL_VERSION,
        init.seed,
        init.spawn_points.len()
    );
    for c in &cs[..2] {
        c.send(&ClientPacket::Deploy {
            match_id,
            seq: 1,
            point: 3,
            ready: false,
        });
    }
    wait(&mut cs, |c| {
        c[..2]
            .iter()
            .all(|p| p.latest_snapshot.as_ref().unwrap().deploy_ack == 1)
    });
    for c in &cs {
        let s = c.latest_snapshot.as_ref().unwrap();
        assert_eq!(s.shut.len(), lantern_below::editor::delta::doors().len());
        assert!(s.shattered.is_empty());
        assert!(s.ally_spawns.iter().all(|p| p.0 == s.local_slot));
        println!(
            "seat {} private {:?} public {:?}",
            s.local_slot, s.local_selected_spawn, s.ally_spawns
        );
    }
    let start = Instant::now();
    wait(&mut cs, |c| {
        c.iter()
            .all(|p| p.latest_snapshot.as_ref().unwrap().alive_count == 2)
    });
    let s = cs[2].latest_snapshot.as_ref().unwrap();
    let f = &s.fighters;
    let distance = (f[0].x - f[1].x).hypot(f[0].y - f[1].y);
    println!(
        "timeout {:.3}s separation {}px snap {} bytes",
        start.elapsed().as_secs_f32(),
        distance,
        encode_packet(s).unwrap().len()
    );
    assert!(distance >= 128. && start.elapsed().as_secs_f32() > 18.);
    cs[0].host_return_lobby();
    wait(&mut cs, |c| c.iter().all(|p| p.pending_return_lobby));
    for c in &mut cs {
        c.leave_room();
    }
}
