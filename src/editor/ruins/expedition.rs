//! Replay the filmed supply-house approaches over actual room sockets. Only
//! the seed is pinned. Travel, interaction and reload are ordinary inputs.
use super::Ruin;
use crate::{
    editor::{
        board::{CellKind, center},
        combat::{DropItem, Interaction, survival},
    },
    game::Game,
    grenade::SlotItem,
    net::{client::NetClient, protocol::*},
    sim_math::*,
};
use std::{
    thread,
    time::{Duration, Instant},
};

pub(super) fn seed(map: Ruin) -> u64 {
    match map {
        Ruin::Archipelago => 161,
        Ruin::Frost => 12,
        Ruin::Delta => 3,
        _ => unreachable!(),
    }
}

pub(super) fn run(cs: &mut [NetClient], map: Ruin, lan: bool, handoff: bool) {
    let (release, door, landing, path, loaded) = match map {
        Ruin::Archipelago => (
            228,
            ivec2(314, 191),
            ivec2(311, 192),
            vec![(314, 192), (314, 190), (314, 187), (316, 187), (315, 187)],
            20,
        ),
        Ruin::Frost => (
            333,
            ivec2(248, 308),
            ivec2(247, 308),
            vec![(247, 308), (249, 308), (253, 308), (253, 307), (252, 307)],
            10,
        ),
        Ruin::Delta => (
            613,
            ivec2(55, 170),
            ivec2(55, 169),
            vec![(55, 169), (55, 171), (57, 171), (57, 177), (56, 177)],
            30,
        ),
        _ => unreachable!(),
    };
    let init = cs[0].pending_match_start.as_ref().unwrap();
    assert_eq!(init.seed, seed(map));
    assert!(init.config.fog_of_war);
    let mut g = Box::new(Game::for_map(survival::solo_on(map)));
    let b = g.battle.as_mut().unwrap();
    b.begin_airlift();
    b.drops.clear();
    b.survival.as_mut().unwrap().flight = None;
    let start = Instant::now();
    let mut jumped = false;
    let mut capture = super::broadside::Trace::new("LANTERN_HOUSE_TRACE");
    let mut leg = 0;
    let mut before = None;
    let mut gun = None;
    let mut reached = false;
    let mut last = -1.;
    let mut trigger = -1.;
    let mut second_jump = false;
    let second = landing
        + match map {
            Ruin::Archipelago => IVec2::X,
            Ruin::Frost => -IVec2::X,
            Ruin::Delta => -IVec2::Y,
            _ => unreachable!(),
        };
    loop {
        capture.poll(cs);
        if handoff
            && let Some(s) = cs[1].latest_snapshot.as_ref()
            && let Some(a) = s.transport.as_ref().and_then(|r| r.rider(1))
        {
            let mut flags = if map == Ruin::Archipelago {
                INPUT_RUN
            } else {
                0
            };
            if !second_jump && s.time * 60. >= release as f32 - 2. {
                flags |= INPUT_JUMP;
                second_jump = true;
            }
            let axis = (center(second) - a.pos() - Vec2::from_array(a.velocity) * 0.12)
                .clamp_length_max(52.)
                / 52.;
            cs[1].send_input(NetInput {
                move_x: (axis.x * 100.).round() as i8,
                move_y: (axis.y * 100.).round() as i8,
                aim_x: 1.,
                flags,
                switch_slot: 255,
                ..Default::default()
            });
        }
        let s = cs[0].latest_snapshot.as_ref().unwrap();
        let f = s.fighters.iter().find(|f| f.slot == 0).unwrap();
        let p = vec2(f.x, f.y);
        assert!(
            start.elapsed().as_secs() < 65,
            "{map:?} at {p:?} leg {leg} gun {gun:?} waiting {before:?} t {}",
            s.time
        );
        if last == s.time {
            thread::sleep(Duration::from_millis(3));
            continue;
        }
        last = s.time;
        let mut flags = 0;
        let axis = if let Some(a) = s.transport.as_ref().and_then(|r| r.rider(0)) {
            assert!(s.drops.is_empty());
            if !jumped && s.time * 60. >= release as f32 - 2. {
                flags |= INPUT_JUMP;
                jumped = true;
            }
            if map == Ruin::Archipelago {
                flags |= INPUT_RUN;
            }
            (center(landing) - a.pos() - Vec2::from_array(a.velocity) * 0.12).clamp_length_max(52.)
                / 52.
        } else {
            if !reached {
                assert!(
                    jumped && p.distance(center(landing)) < 32.,
                    "touch {map:?} {p:?}"
                );
                println!(
                    "{map:?} LAN={lan} ground {} error {}",
                    s.time,
                    p.distance(center(landing))
                );
                reached = true;
            }
            b.drops = s.drops.iter().map(crate::online::ground_drop).collect();
            let actor = b.fighters[0].as_mut().unwrap();
            actor.pos = p;
            actor.loadout.slots = s.local_loadout.map(|v| v.map(|w| w.to_engine()));
            actor.loadout.active = s.local_active_slot as usize;
            let held = actor.loadout;
            let closed = s.shut.contains(&[door.x as u16, door.y as u16]);
            b.board.set_cell(
                door,
                if closed {
                    CellKind::StoneHigh
                } else {
                    CellKind::Floor
                },
            );
            if let Some(id) = before
                && b.drops.iter().all(|d| d.id != id)
            {
                before = None;
                if leg == path.len() - 2 {
                    assert_eq!(held.active_weapon(), gun);
                    leg += 1;
                } else {
                    assert!(s.local_reserve_ammo >= loaded && s.local_reserve_ammo != u16::MAX);
                    leg += 1;
                }
            }
            if leg == path.len() {
                if s.local_ammo == loaded {
                    assert_eq!(held.active_weapon(), gun);
                    let watch = cs[2].latest_snapshot.as_ref().unwrap();
                    assert!(
                        watch
                            .fighters
                            .iter()
                            .any(|v| v.slot == 0 && v.held == gun.map(SlotItem::Weapon))
                    );
                    println!(
                        "{map:?} LAN={lan} weapon {gun:?} loaded {loaded}, reserve {} at {}",
                        s.local_reserve_ammo, s.time
                    );
                    if handoff {
                        assert!(second_jump);
                        pass_gun(cs, landing, &path, gun.unwrap(), loaded, &mut capture);
                    }
                    break;
                }
                if s.time - trigger > 0.45 && f.reload.is_none() {
                    flags |= INPUT_RELOAD;
                    trigger = s.time;
                }
                Vec2::ZERO
            } else {
                let (x, y) = path[leg];
                let offset = center(ivec2(x, y)) - p;
                if offset.length() < 5. && leg < path.len() - 2 {
                    if leg != 0 || !closed {
                        leg += 1;
                    } else if s.time - trigger > 0.3 {
                        assert_eq!(b.interaction_at(p, &held), Some(Interaction::Door(door)));
                        flags |= INPUT_INTERACT;
                        trigger = s.time;
                    }
                } else if offset.length() < 4. && leg >= path.len() - 2 && s.time - trigger > 0.35 {
                    let Some(Interaction::Ground(i)) = b.interaction_at(p, &held) else {
                        panic!("unexpected prompt {map:?} at {p:?}")
                    };
                    let d = b.drops[i];
                    match d.item {
                        DropItem::Slot(e) if leg == path.len() - 2 => {
                            let SlotItem::Weapon(w) = e.item else {
                                panic!()
                            };
                            gun = Some(w);
                        }
                        DropItem::Ammo { caliber, .. } if leg == path.len() - 1 => assert_eq!(
                            Some(caliber),
                            gun.and_then(crate::ammo::AmmoCaliber::for_weapon)
                        ),
                        item => panic!("unexpected {item:?} at {p:?}"),
                    }
                    println!(
                        "{map:?} LAN={lan} prompt {} {:?} t {}",
                        d.id, d.item, s.time
                    );
                    before = Some(d.id);
                    flags |= INPUT_INTERACT;
                    trigger = s.time;
                }
                offset.clamp_length_max(12.) / 12.
            }
        };
        cs[0].send_input(NetInput {
            move_x: (axis.x * 100.).round() as i8,
            move_y: (axis.y * 100.).round() as i8,
            aim_x: 1.,
            flags,
            switch_slot: 255,
            ..Default::default()
        });
    }
    capture.save(cs, lan, format!("house-{map:?}-{handoff}"));
}

/// A second pilot actually walks in after the owner has loaded the gun.
/// Duplicate drag/interaction datagrams must neither duplicate nor eat it.
fn pass_gun(
    cs: &mut [NetClient],
    landing: IVec2,
    path: &[(i32, i32)],
    gun: crate::weapon::WeaponKind,
    loaded: u16,
    capture: &mut super::broadside::Trace,
) {
    use crate::inventory_action::{InventoryAction, PendingOrigin};
    let start = Instant::now();
    let initial = cs[0].latest_snapshot.as_ref().unwrap();
    let id = initial.match_id;
    let slot = initial.local_active_slot as usize;
    let entry = initial.local_loadout[slot].unwrap().to_engine();
    assert_eq!(entry.ammo, Some(loaded as u8));
    let first = initial.fighters.iter().find(|f| f.slot == 0).unwrap();
    let place = vec2(first.x, first.y);
    let command = |i: usize, action| ClientPacket::InventoryAction {
        match_id: id,
        seq: i as u32,
        action,
    };
    let give = command(
        1,
        InventoryAction::Drag(PendingOrigin::CombatSlot(slot), [48., 120.]),
    );
    let take = command(1, InventoryAction::Interact);
    let mut way = vec![center(landing)];
    way.extend(path.iter().map(|&(x, y)| center(ivec2(x, y))));
    *way.last_mut().unwrap() = place;
    let mut point = 0;
    let mut ground = None;
    let mut previous = -1.;
    let mut wanted = false;
    let mut confirmed: Option<f32> = None;
    loop {
        capture.poll(cs);
        let a = cs[0].latest_snapshot.as_ref().unwrap();
        let b = cs[1].latest_snapshot.as_ref().unwrap();
        let viewer = cs[2].latest_snapshot.as_ref().unwrap();
        let second = b.fighters.iter().find(|f| f.slot == 1).unwrap();
        let p = vec2(second.x, second.y);
        assert!(
            start.elapsed().as_secs() < 22,
            "point {point}, at {p:?}, path {way:?} ground {ground:?} want {wanted} ack {} {}",
            a.inventory_ack,
            b.inventory_ack
        );
        assert!(second.hp > 0.);
        if previous == b.time {
            thread::sleep(Duration::from_millis(3));
            continue;
        }
        previous = b.time;
        if a.inventory_ack < 1 {
            cs[0].send(&give);
            cs[0].send(&give);
            continue;
        }
        assert!(a.local_loadout[slot].is_none());
        if ground.is_none() {
            let same: Vec<_> = a
                .drops
                .iter()
                .filter(|d| {
                    vec2(d.x, d.y).distance(place) < 2.
                        && matches!(d.to_item(),DropItem::Slot(e) if e==entry)
                })
                .collect();
            assert_eq!(same.len(), 1, "drop {entry:?} at {place:?}");
            ground = Some(same[0].id);
        }
        if b.inventory_ack == 1 {
            assert_eq!(b.local_ammo, loaded);
            assert_eq!(
                b.local_loadout[b.local_active_slot as usize]
                    .unwrap()
                    .to_engine(),
                entry
            );
            if [a, b, viewer]
                .iter()
                .any(|s| s.drops.iter().any(|d| Some(d.id) == ground))
            {
                continue;
            }
            if viewer.fighters.iter().any(|f| {
                f.slot == 1
                    && f.held == Some(SlotItem::Weapon(gun))
                    && f.held_attachments == entry.attachments
            }) {
                if let Some(at) = confirmed {
                    if b.time >= at + 1. {
                        println!("handoff {gun:?} rounds {loaded} id {ground:?} t {at} observed by spectator, stable until {}", b.time);
                        break;
                    }
                } else {
                    confirmed = Some(b.time);
                    // A retry already in the network must not resurrect the
                    // dropped copy or repeat the previous pickup a second time.
                    cs[1].send_input(NetInput::default());
                    cs[1].send(&take);
                    cs[0].send(&give);
                }
            }
            continue;
        }
        let delta = way[point] - p;
        if point + 1 == way.len() && delta.length() < 19. {
            assert!(b.drops.iter().any(
                |d| Some(d.id) == ground && matches!(d.to_item(),DropItem::Slot(e) if e==entry)
            ));
            cs[1].send(&take);
            cs[1].send(&take);
            wanted = true;
        } else if delta.length() < 4. {
            point += 1;
        }
        let axis = delta.clamp_length_max(12.) / 12.;
        cs[1].send_input(NetInput {
            move_x: (axis.x * 100.).round() as i8,
            move_y: (axis.y * 100.).round() as i8,
            aim_x: 1.,
            switch_slot: 255,
            ..Default::default()
        });
    }
}
