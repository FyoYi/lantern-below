use super::{
    Setup, board,
    combat::{Level, Role, Slot},
};
use crate::{
    arena::Map,
    game::{AimTarget, Controls, Game, Phase},
    weapon::WeaponKind,
};
use crate::sim_math::*;

fn match_setup(seed: u64, human: Option<usize>) -> Setup {
    let weapons: Vec<_> = WeaponKind::ALL
        .into_iter()
        .filter(|kind| {
            kind.magazine_fed()
                || matches!(
                    kind,
                    WeaponKind::Shotgun | WeaponKind::Dagger | WeaponKind::Spear
                )
        })
        .collect();
    let levels = [Level::Easy, Level::Medium, Level::Hard];
    let slots = std::array::from_fn(|i| {
        let tile = board::cell(board::corner(i % 4));
        if i >= 4 {
            return Slot::empty(tile);
        }
        let roll = (seed.rotate_left(13) ^ ((i as u64 + 1).wrapping_mul(0x517cc1b727220a95)))
            .wrapping_mul(0x9e3779b97f4a7c15);
        Slot {
            role: if human == Some(i) {
                Role::Human
            } else {
                Role::Bot(levels[(i + seed as usize % 3) % 3])
            },
            weapon: weapons[((roll >> 32) as usize) % weapons.len()],
            tile,
            armor: crate::armor::ArmorLevel::None,
        }
    });
    let mut board = board::Board::generate(seed);
    if seed % 4 == 1 {
        for i in 0..12 {
            let tile = ivec2(
                ((seed % 20 + i * 7) % 20) as i32,
                (((seed / 20) % 20 + i * 3) % 20) as i32,
            );
            board.paint(tile, !board.wall(tile));
        }
    }
    let config = super::MatchConfig::default();
    Setup {
        seed,
        slots,
        board,
        fog_of_war: false,
        config,
        rules: super::combat::MatchRules::legacy(&slots, config),
    }
}

#[test]
fn deployment_uses_game_controls_resets_spawn_and_preserves_loadout() {
    for i in 0..4 {
        let mut setup = match_setup(15, Some(i));
        setup.slots[i].weapon = WeaponKind::Carbine;
        let map = Map::Skirmish(setup);
        let mut game = Game::for_map(map);
        assert_eq!(game.player.pos, board::corner(i));
        assert_eq!(game.player.weapon, Some(WeaponKind::Carbine));
        assert!(game.has_live_player());
        game.update(
            1. / 60.,
            Controls {
                jump: true,
                movement: Vec2::X,
                ..Default::default()
            },
        );
        assert!(game.player.height > 0.);
        assert!(game.player.pos.x > map.entry().x);
        game.update(
            1. / 60.,
            Controls {
                attack: true,
                attack_pressed: true,
                ..Default::default()
            },
        );
        assert!(game.player.carbine.rounds() < game.player.carbine.settings.capacity());
        let restarted = Game::for_map(map);
        assert_eq!(restarted.player.pos, board::corner(i));
        assert_eq!(
            restarted.player.carbine.rounds(),
            restarted.player.carbine.settings.capacity()
        );
    }
}

#[test]
fn deployed_match_and_restart_use_the_edited_cover() {
    let mut setup = match_setup(119, Some(0));
    let all =
        (0..board::SIDE.pow(2)).map(|i| ivec2((i % board::SIDE) as i32, (i / board::SIDE) as i32));
    let removed = all.clone().find(|&p| setup.board.wall(p)).unwrap();
    assert!(setup.board.paint(removed, false));
    let placed = all
        .filter(|&p| p != removed)
        .find(|&p| !setup.board.wall(p) && setup.board.paint(p, true))
        .unwrap();
    let map = Map::Skirmish(setup);
    for _ in 0..2 {
        let game = Game::for_map(map);
        assert!(game.map.blocked(board::center(placed), board::RADIUS, 0.));
        assert!(!game.map.blocked(board::center(removed), board::RADIUS, 0.));
    }
}

#[test]
fn result_credits_effective_damage_once_and_does_not_replay_last_frame_audio() {
    let mut setup = match_setup(31, Some(0));
    for slot in &mut setup.slots[2..] {
        slot.role = Role::Empty;
    }
    let mut game = Game::for_map(Map::Skirmish(setup));
    let b = game.battle.as_mut().unwrap();
    assert_eq!(b.player_hit(1, 105, crate::armor::DamageSource::Bullet), 105);
    assert_eq!(b.player_hit(1, 15000, crate::armor::DamageSource::Bullet), 9895);
    assert_eq!(b.player_hit(1, 25, crate::armor::DamageSource::Bullet), 0);
    assert_eq!(b.stats[0].damage, 10000);
    assert_eq!(b.stats[0].eliminations, 1);
    game.update(1. / 60., Default::default());
    assert!(matches!(game.phase, Phase::Won));
    game.battle.as_mut().unwrap().cues.push((
        1,
        super::combat::WeaponCue::Gun(crate::carbine::CarbineSound::Shot),
    ));
    game.update(1. / 60., Default::default());
    assert!(game.battle.as_ref().unwrap().cues.is_empty());
}

#[cfg(feature = "client")]
#[test]
fn fast_brush_drag_is_continuous_and_undoes_as_one_stroke() {
    let mut board = board::Board::generate(800);
    let original = board;
    let mut brush = super::Brush::default();
    let slots = std::array::from_fn(|i| Slot::empty(board::cell(board::corner(i % 4))));
    brush.paint(&mut board, slots, ivec2(0, 8), board::CellKind::Floor);
    brush.paint(&mut board, slots, ivec2(19, 8), board::CellKind::Floor);
    brush.finish(board, slots);
    assert!((0..20).all(|x| !board.wall(ivec2(x, 8))));
    assert!(original != board);
    let cleared = board;
    let mut dummy_slots = slots;
    brush.undo(&mut board, &mut dummy_slots);
    assert!(board == original);
    brush.redo(&mut board, &mut dummy_slots);
    assert!(board == cleared);
    brush.undo(&mut board, &mut dummy_slots);
    brush.paint(&mut board, slots, ivec2(0, 9), board::CellKind::Floor);
    brush.paint(&mut board, slots, ivec2(19, 9), board::CellKind::Floor);
    brush.finish(board, slots);
    let fork = board;
    brush.redo(&mut board, &mut dummy_slots);
    assert!(board == fork);
}
#[test]
fn slow_frames_keep_elapsed_game_time_and_consume_a_tap_only_once() {
    let input = Controls {
        attack_pressed: true,
        jump: true,
        run: true,
        movement: Vec2::X,
        reload: true,
        cycle_fire_mode: true,
        pick_up: true,
        ..Default::default()
    };
    let steps: Vec<_> = input.frame_steps(0.1).collect();
    assert_eq!(steps.len(), 3);
    assert!((steps.iter().map(|s| s.0).sum::<f32>() - 0.1f32).abs() < 0.00001);
    assert!(steps[0].1.attack && steps[0].1.jump);
    assert!(steps[1..].iter().all(|(_, s)| s.run
        && s.movement == Vec2::X
        && !s.attack
        && !s.attack_pressed
        && !s.jump
        && !s.reload
        && !s.cycle_fire_mode
        && !s.pick_up));
    assert_eq!(input.frame_steps(60.).count(), 4);
}
#[test]
fn pursuers_in_parallel_corridors_finish_seed_44387() {
    let seed = 44387;
    rand::srand(seed);
    let mut game = Game::for_map(Map::Skirmish(match_setup(seed, None)));
    for _ in 0..(90 * 120) {
        game.update(1. / 90., Controls::default());
        if matches!(game.phase, Phase::Won | Phase::Lost) {
            break;
        }
    }
    assert!(game.battle.as_ref().unwrap().survivors() <= 1);
}
#[test]
fn equal_speed_opponents_can_finish_a_ring_corridor_chase() {
    let seed = 58349;
    rand::srand(seed);
    let mut game = Game::for_map(Map::Skirmish(match_setup(seed, None)));
    for _ in 0..(45 * 120) {
        game.update(1. / 45., Controls::default());
        if matches!(game.phase, Phase::Won | Phase::Lost) {
            break;
        }
    }
    assert!(game.battle.as_ref().unwrap().survivors() <= 1);
}

// Opt-in batches exercise the real game update without opening a window.
// A failure prints a seed that can be replayed in isolation.
#[test]
#[ignore]
fn seeded_live_match_endurance() {
    let param = |key: &str, fallback| {
        std::env::var(key)
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(fallback)
    };
    let first = param("LANTERN_QA_FIRST", 0);
    let count = param("LANTERN_QA_COUNT", 16);
    let mut frames = 0u64;
    let mut longest = 0f32;
    let mut wins = [0; board::MAX_SLOTS];
    let trace = std::env::var_os("LANTERN_QA_TRACE").is_some();
    for seed in first..first + count {
        rand::srand(seed);
        let human = (seed % 3 == 0).then_some(((seed / 3) % 4) as usize);
        let setup = match_setup(seed, human);
        let map = Map::Skirmish(setup);
        let mut tuning = crate::gun_settings::Tuning::default();
        if seed % 7 == 2 {
            use crate::gun_settings::{Field, FireMode, Gun};
            let count = tuning.catalog.len();
            for (i, gun) in [Gun::Carbine, Gun::Shotgun]
                .into_iter()
                .chain((0..count).map(Gun::Catalog))
                .enumerate()
            {
                let n = seed.rotate_right(i as u32 * 3);
                let config = tuning.gun_mut(gun);
                let modes: Vec<_> = FireMode::ALL
                    .into_iter()
                    .filter(|m| m.supported(gun))
                    .collect();
                let selected = modes[n as usize % modes.len()];
                for mode in modes {
                    config.set_mode_enabled(mode, mode == selected);
                }
                config.set(Field::Capacity, 3. + (n % 14) as f32);
                config.set(Field::Speed, 900. + (n % 3200) as f32);
                config.set(Field::MuzzleSpread, (n % 50) as f32 * 0.1);
                config.set(Field::ReloadTime, 0.25 + (n % 70) as f32 * 0.01);
                config.set(Field::AimTime, 0.08 + (n % 55) as f32 * 0.01);
            }
        }
        let mut game = Game::with_tuning(map, tuning, Default::default(), Default::default());
        let hz = [15u32, 30, 45, 60, 90, 120][(seed as usize / 2) % 6];
        let dt = 1. / hz as f32;
        for tick in 0..hz * 180 {
            let mut controls = Controls::default();
            if human.is_some() && game.has_live_player() {
                let target = game
                    .battle
                    .as_ref()
                    .unwrap()
                    .fighters
                    .iter()
                    .flatten()
                    .filter(|f| matches!(f.slot.role, Role::Bot(_)) && f.hp > 0.)
                    .min_by(|a, b| {
                        game.player
                            .pos
                            .distance_squared(a.pos)
                            .total_cmp(&game.player.pos.distance_squared(b.pos))
                    });
                if let Some(target) = target {
                    controls.aim_at = Some(AimTarget::World(
                        target.pos - Vec2::Y * crate::weapon::GRIP_HEIGHT,
                    ));
                    controls.movement =
                        Vec2::from_angle(((tick / hz) % 8) as f32 * std::f32::consts::FRAC_PI_4);
                    controls.attack = tick % 7 != 0;
                    controls.attack_pressed = tick % 7 == 1;
                    controls.charge = tick / hz % 3 != 0;
                    controls.reload = tick % (hz * 3) == 0;
                    controls.jump = tick % (hz * 2) == 1;
                    controls.run = tick / hz % 2 == 0;
                    controls.pick_up = tick % hz == 0;
                }
            }
            // The moving-player phase stress-tests input and pursuit. Finish at
            // a stationary target so successful kiting is not reported as a deadlock.
            if game.time >= 60. {
                controls.movement = Vec2::ZERO;
                controls.jump = false;
                controls.charge = false;
            }
            for (step, input) in controls.frame_steps(dt) {
                game.update(step, input);
                frames += 1;
            }
            if trace
                && (tick % (hz * 5) == 0 || (hz * 15..hz * 16).contains(&tick) && tick % 5 == 0)
            {
                println!(
                    "{:.1}s {:?}",
                    game.time,
                    game.battle.as_ref().unwrap().fighters.each_ref().map(|f| f
                        .as_ref()
                        .filter(|f| f.hp > 0.)
                        .map(|f| (f.pos, f.hp, f.ammo(), f.navigation())))
                );
            }
            for f in game.battle.as_ref().unwrap().fighters.iter().flatten() {
                assert!(
                    f.pos.is_finite() && f.hp.is_finite() && map.contains_world(f.pos),
                    "invalid fighter at seed {seed}, tick {tick}"
                );
                assert!(
                    !map.blocked(f.pos, board::RADIUS - 0.01, 0.),
                    "inside wall at seed {seed}, tick {tick}"
                );
            }
            if matches!(game.phase, Phase::Won | Phase::Lost) {
                break;
            }
        }
        let battle = game.battle.as_ref().unwrap();
        assert!(
            battle.survivors() <= 1,
            "unfinished seed {seed}, roles and health {:?}",
            battle
                .fighters
                .each_ref()
                .map(|f| f.as_ref().map(|f| (f.slot.weapon, f.hp, f.pos)))
        );
        if let Some(i) = battle
            .fighters
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.hp > 0.))
        {
            wins[i] += 1;
        }
        longest = longest.max(game.time);
    }
    println!(
        "seeds={first}..{} games={count} frames={frames} longest={longest:.1}s wins={wins:?}",
        first + count
    );
}
