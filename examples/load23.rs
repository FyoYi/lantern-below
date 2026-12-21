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
    use lantern_below::{
        editor::{combat::guards, delta},
        profile,
    };
    let mut p = profile::Profile::legacy();
    p.guards = guards::defaults(&delta::map().board, 71);
    for i in 0..20 - guards::total(&p.guards) {
        p.guards[i].count += 1;
        p.guards[i].members.push(Default::default());
    }
    for m in p.guards.iter_mut().flat_map(|g| &mut g.members) {
        m.pack = 3;
        m.armor = 3;
        m.meds = [3, 2, 2];
        m.throws = [2, 2, 2];
        m.guns[1] = Some(lantern_below::weapon::WeaponKind::Pistol);
        m.ammo = [120, 40];
    }
    assert_eq!(guards::total(&p.guards), 20);
    assert!(guards::valid_plan(&p.guards));
    let id = p.crc();
    let decoded = profile::Profile::unpack(&p.compress(), id).unwrap();
    assert_eq!(decoded.guards, p.guards);
    println!(
        "profile {id:08X} raw={} compressed={}",
        p.bytes().len(),
        p.compress().len()
    );
    let _scope = profile::enter(Some(std::sync::Arc::new(p)));
    let mut cs: Vec<_> = (0..16)
        .map(|_| NetClient::connect(&format!("127.0.0.1:{port}")).unwrap())
        .collect();
    cs[0].create_room("River".into(), 0, RoomConfig::default());
    wait(&mut cs, |c| c[0].lobby.is_some());
    let code = cs[0].lobby.as_ref().unwrap().code.clone();
    cs[0].host_set_config(RoomConfig {
        survival: true,
        ..Default::default()
    });
    wait(&mut cs, |c| c[0].lobby.as_ref().unwrap().config.survival);
    for i in 1..16 {
        cs[i].join_room(code.clone(), format!("Human{i}"), (i % 5) as u8);
        wait(&mut cs, |c| c[i].lobby.is_some());
        cs[i].update_player((i % 5) as u8, None, true);
    }
    wait(&mut cs, |c| {
        c.iter().all(|v| {
            v.lobby.as_ref().is_some_and(|l| {
                l.profile_crc == id
                    && l.slots.len() == 16
                    && l.slots.iter().all(|h| h.ready && h.is_human)
            }) && v.download.profile.as_ref().is_some_and(|p| p.crc() == id)
        })
    });
    println!("v23 synchronized 16 humans all ready");
    cs[0].host_start_match();
    wait(&mut cs, |c| {
        c.iter()
            .all(|p| p.pending_match_start.is_some() && p.latest_snapshot.is_some())
    });
    let match_id = cs[0].pending_match_start.as_ref().unwrap().match_id;
    for (i, c) in cs.iter().enumerate() {
        let snap = c.latest_snapshot.as_ref().unwrap();
        assert!(snap.prep_timer <= 20.);
        assert_eq!(snap.guard_plan.is_some(), i == 0);
        c.send(&ClientPacket::Deploy {
            match_id,
            seq: 1,
            point: i as u8,
            ready: true,
        });
    }
    wait(&mut cs, |c| {
        c[0].latest_snapshot
            .as_ref()
            .is_some_and(|s| s.alive_count == 16 && s.guard_positions.len() == 20)
    });
    let start = Instant::now();
    wait(&mut cs, |_| start.elapsed().as_secs() >= 12);
    let s = cs[0].latest_snapshot.as_ref().unwrap();
    println!(
        "tick={} players={} guards={} snapshot={} bytes",
        s.tick,
        s.alive_count,
        s.guard_positions.len(),
        encode_packet(s).unwrap().len()
    );
    assert!(cs[1..].iter().all(|c| {
        c.latest_snapshot
            .as_ref()
            .is_some_and(|s| s.guard_positions.is_empty() && s.guard_plan.is_none())
    }));
    cs[0].host_return_lobby();
    wait(&mut cs, |c| c.iter().all(|v| v.pending_return_lobby));
    for c in cs.iter_mut().rev() {
        c.leave_room();
    }
    println!("returned and left");
}
