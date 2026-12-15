use super::*;
use crate::armor::ArmorLevel;
use crate::editor::{
    MatchConfig, MatchRules, Role, Setup, Slot,
    board::{Board, MAX_SLOTS},
};

const DT: f32 = 1. / 60.;

fn fixture() -> Setup {
    let mut slots = [Slot::empty(ivec2(0, 0)); MAX_SLOTS];
    for (i, x) in [8, 18].into_iter().enumerate() {
        slots[i] = Slot {
            role: Role::Human,
            weapon: WeaponKind::Carbine,
            tile: ivec2(x, 10),
            armor: ArmorLevel::Lv1,
        };
    }
    let config = MatchConfig::default();
    Setup {
        seed: 1234567,
        slots,
        board: Board::blank_with_side(24),
        fog_of_war: false,
        config,
        rules: MatchRules::legacy(&slots, config),
    }
}

fn sample(t: usize) -> Controls {
    let view = MapView {
        offset: vec2(32. + (t.saturating_sub(67).min(25)) as f32, 201.),
        rotation: if t > 60 { 1.7 } else { 0. },
        zoom: if t > 60 { 1.25 } else { 1. },
    };
    Controls {
        movement: if (62..95).contains(&t) {
            Vec2::X
        } else {
            Vec2::ZERO
        },
        aim_at: Some(AimTarget::Screen(vec2(384., 105.), view)),
        jump: matches!(t, 15 | 60),
        attack: t == 35,
        attack_pressed: t == 35,
        reload: t == 105,
        ..Default::default()
    }
}

fn local_trace(mut observe: impl FnMut(usize, &Game)) {
    crate::rand::srand(1234567);
    let mut game = Game::for_map(Map::Skirmish(fixture()));
    for t in 0..210 {
        crate::rand::srand(1000 + t as u64);
        game.advance_frame(DT, sample(t), |_| {});
        let p = &game.player;
        let shot = game
            .pellets
            .first()
            .map(|b| (b.origin, b.direction, b.distance, b.height));
        println!(
            "frame {t} {:?} {} {:?} {} {:?} {:?}",
            p.pos,
            p.height,
            p.aim,
            p.carbine.rounds(),
            p.carbine.reload_progress(),
            shot
        );
        if let Some(tracer) = game.tracers.last().filter(|line| line.age == 0.) {
            println!("local_segment {t} {:?} {:?}", tracer.from, tracer.to);
        }
        observe(t, &game);
    }
}

#[test]
fn unified_play_original_solo_trace() {
    // Independent measurements from 1233553. The full 210-frame trace is also
    // emitted for a serial replay, since parallel tests share macroquad's RNG.
    local_trace(|t, game| {
        let p = &game.player;
        match t {
            15 => assert!((p.height - 2.0333335).abs() < 0.0001),
            35 => assert!((p.height - 22.283329).abs() < 0.0001),
            45 => assert!((p.height - 17.824993).abs() < 0.0001),
            59 => assert_eq!(p.height, 0.),
            60 => assert!((p.height - 2.0333335).abs() < 0.0001),
            85 => assert!(p.pos.distance(vec2(299.10034, 335.96527)) < 0.001),
            130 => assert!((p.carbine.reload_progress().unwrap() - 0.34722185).abs() < 0.0001),
            209 => {
                assert!(p.pos.distance(vec2(310.20038, 335.96527)) < 0.001);
                assert_eq!(p.carbine.rounds(), 30);
            }
            _ => {}
        }
    });
}

#[test]
fn unified_play_tracks_original_jump_and_remote_authority() {
    use crate::editor::ai::BotInput;
    let mut remote = Game::for_map(Map::Skirmish(fixture()));
    remote
        .battle
        .as_mut()
        .unwrap()
        .enable_server_authoritative();
    let mut jumps = 0;
    let mut lands = 0;
    local_trace(|t, game| {
        let c = sample(t);
        let Some(AimTarget::Screen(pointer, view)) = c.aim_at else {
            unreachable!()
        };
        let battle = remote.battle.as_mut().unwrap();
        battle.set_slot_input(
            0,
            BotInput {
                movement: c.movement,
                jump: c.jump,
                held: c.attack,
                pressed: c.attack_pressed,
                reload: c.reload,
                ..Default::default()
            },
        );
        battle.set_slot_pointer(0, Some(view.world_at(pointer)));
        crate::rand::srand(1000 + t as u64);
        remote.advance_frame(DT, Controls::default(), |_| {});
        let battle = remote.battle.as_ref().unwrap();
        let f = battle.fighters[0].as_ref().unwrap();
        let p = &game.player;
        assert_eq!(p.height, f.lift(), "height at {t}");
        assert!(
            p.pos.distance(f.pos) < 0.001,
            "position at {t}: {:?} {:?}",
            p.pos,
            f.pos
        );
        assert!(p.aim.distance(f.facing) < 0.0001, "aim at {t}");
        assert_eq!(p.carbine.rounds() as u16, f.ammo_and_cap().0, "ammo at {t}");
        assert_eq!(
            p.carbine.reload_progress(),
            f.reload_phase(),
            "reload at {t}"
        );
        for (slot, cue) in &battle.cues {
            if *slot == 0 {
                match cue {
                    crate::editor::combat::WeaponCue::Action(SoundCue::Jump) => jumps += 1,
                    crate::editor::combat::WeaponCue::Action(SoundCue::Land) => lands += 1,
                    _ => {}
                }
            }
        }
        if t > 5 {
            let center = view.screen_at(p.render_grip_origin());
            let radius = center.distance(pointer);
            let endpoint = center + view.screen_direction(f.facing) * radius;
            assert!(
                endpoint.distance(pointer) < 0.001,
                "arc at {t}: {endpoint:?}"
            );
        }
        if t == 35 {
            // Recorded from 1233553, same inputs and default tuning.
            assert!((p.height - 22.283329).abs() < 0.0001);
            assert!(p.aim.distance(vec2(0.99990356, 0.01388755)) < 0.0001);
            let old = (view.world_at(pointer) - (p.pos - Vec2::Y * GRIP_HEIGHT)).normalize();
            assert!((old - p.aim).length() * 144. > 20.);
            assert_eq!(p.carbine.rounds(), 29);
        }
        if let Some(line) = battle.trails.last().filter(|line| line.age == 0.) {
            let offset = Vec2::Y * line.height;
            println!(
                "remote_segment {t} {:?} {:?}",
                line.from - offset,
                line.to - offset
            );
        }
        if (35..=37).contains(&t) {
            let b = battle.bullets_snapshot().first().unwrap();
            let pellet = game.pellets.first().unwrap();
            assert_eq!(b.height, pellet.height);
            assert_eq!(b.traveled, pellet.distance);
            assert_eq!(b.height, 32.28333);
        }
        if let Some(b) = battle.bullets_snapshot().first() {
            println!(
                "remote {t} {:?} {:?} {} {}",
                b.pos, b.dir, b.traveled, b.height
            );
        }
    });
    assert_eq!((jumps, lands), (2, 2));
}

fn wall_fixture() -> Setup {
    let mut setup = fixture();
    setup.slots[1].role = Role::Bot(crate::editor::Level::Easy);
    for y in 2..22 {
        setup
            .board
            .set_cell(ivec2(15, y), crate::editor::board::CellKind::StoneHigh);
    }
    setup
}

#[test]
fn unified_play_wall_landing() {
    let mut game = Game::for_map(Map::Skirmish(wall_fixture()));
    let mut last = None;
    for t in 0..42 {
        crate::rand::srand(1000 + t as u64);
        game.update_step(DT, sample(t), true, false);
        if let Some(line) = game.tracers.last().filter(|line| line.age == 0.) {
            println!("wall_local {t} {:?} {:?}", line.from, line.to);
            last = Some(line.to);
        }
    }
    let end = last.unwrap();
    assert!((475.0..=480.).contains(&end.x), "{end:?}");

    let mut remote = Game::for_map(Map::Skirmish(wall_fixture()));
    remote
        .battle
        .as_mut()
        .unwrap()
        .enable_server_authoritative();
    let mut last = None;
    for t in 0..42 {
        let c = sample(t);
        let Some(AimTarget::Screen(pointer, view)) = c.aim_at else {
            unreachable!()
        };
        let battle = remote.battle.as_mut().unwrap();
        battle.set_slot_input(
            0,
            crate::editor::ai::BotInput {
                jump: c.jump,
                held: c.attack,
                pressed: c.attack_pressed,
                ..Default::default()
            },
        );
        battle.set_slot_pointer(0, Some(view.world_at(pointer)));
        crate::rand::srand(1000 + t as u64);
        remote.advance_frame(DT, Controls::default(), |_| {});
        if let Some(line) = remote
            .battle
            .as_ref()
            .unwrap()
            .trails
            .last()
            .filter(|l| l.age == 0. && l.is_player)
        {
            let lift = Vec2::Y * line.height;
            println!(
                "wall_remote {t} {:?} {:?}",
                line.from - lift,
                line.to - lift
            );
            last = Some(line.to - lift);
        }
    }
    let end = last.unwrap();
    assert!((475.0..=480.).contains(&end.x), "{end:?}");
}
