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
struct Stationary;
impl crate::bots::sdk::BotController for Stationary {
    fn name(&self) -> &'static str {
        "stationary"
    }
    fn drive(&mut self, _: &crate::bots::sdk::BotView<'_>) -> crate::editor::ai::BotInput {
        Default::default()
    }
}

fn continuous_fixture(server: bool, legacy: bool) -> Game {
    let mut s = fixture();
    s.slots[0].tile = ivec2(0, 10);
    s.slots[1].role = Role::Bot(crate::editor::Level::Easy);
    s.slots[1].tile = ivec2(2, 10);
    s.slots[1].armor = ArmorLevel::Lv2;
    s.config.mode = crate::editor::combat::MatchMode::LoadoutDeathmatch;
    s.config.target_kills = 5;
    s.rules = MatchRules::legacy(&s.slots, s.config);
    let mut g = Game::with_tuning(
        Map::Skirmish(s),
        {
            let mut t = Tuning::load();
            if legacy {
                t.carbine.set(Field::Damage, 10.);
                t.carbine.set(Field::AutoInterval, 0.1);
            }
            t
        },
        TargetSettings::default(),
        WeaponProfiles::factory(),
    );
    let b = g.battle.as_mut().unwrap();
    b.set_custom_bot(1, Box::new(Stationary));
    // Back against the arena edge so recoil cannot lengthen the flight.
    g.player.pos.x = 6.;
    g.player.last_clear_pos = g.player.pos;
    let shooter = b.fighters[0].as_mut().unwrap();
    shooter.pos = g.player.pos;
    shooter.previous = shooter.pos;
    if server {
        b.enable_server_authoritative();
    }
    g
}

#[test]
fn trigger_release_does_not_emit_a_makeup_shot() {
    use crate::editor::ai::BotInput;
    // Keep the original feet pointer. Hits are allowed to miss the silhouette,
    // but no hit or miss may ever schedule another trigger or consume ammo.
    for (legacy, interval) in [(true, 6), (false, 7)] {
        let mut solo = continuous_fixture(false, legacy);
        let mut remote = continuous_fixture(true, legacy);
        let aim = solo.battle.as_ref().unwrap().fighters[1]
            .as_ref()
            .unwrap()
            .pos;
        let mut shots = 0;
        for t in 0..120 {
            let held = t <= 84;
            if held && t % interval == 0 {
                shots += 1;
            }
            solo.advance_frame(
                DT,
                Controls {
                    attack: held,
                    attack_pressed: t == 0,
                    aim_at: Some(AimTarget::Pointer(aim)),
                    ..Default::default()
                },
                |_| {},
            );
            let b = remote.battle.as_mut().unwrap();
            b.set_slot_input(
                0,
                BotInput {
                    held,
                    pressed: t == 0,
                    aim: Vec2::X,
                    ..Default::default()
                },
            );
            b.set_slot_pointer(0, Some(aim));
            remote.advance_frame(DT, Default::default(), |_| {});
            let a = solo.battle.as_ref().unwrap();
            let b = remote.battle.as_ref().unwrap();
            let rounds = b.fighters[0].as_ref().unwrap().ammo_and_cap().0;
            assert_eq!(rounds, 30 - shots, "server ammo at {t}");
            assert_eq!(
                u16::from(solo.player.carbine.rounds()),
                rounds,
                "local ammo at {t}"
            );
            assert_eq!(solo.launch_id, u64::from(shots));
            assert_eq!(a.impacts, b.impacts, "contact at {t}");
            assert_eq!(a.stats[0].damage, b.stats[0].damage, "damage at {t}");
            if t % interval == 0 || t == 85 || t == 119 {
                println!(
                    "release legacy={legacy} tick={t} held={held} rounds={rounds} damage={}",
                    a.stats[0].damage
                );
            }
        }
    }
}

#[test]
fn server_authoritative_balance_continuous_duel() {
    for (damage_per_hit, step, count, legacy) in [(550, 6, 19, true), (825, 7, 13, false)] {
        for server in [false, true] {
            let mut g = continuous_fixture(server, legacy);
            let b = g.battle.as_ref().unwrap();
            let target = b.fighters[1].as_ref().unwrap();
            assert_eq!(
                (target.hp, target.armor.level, target.armor.durability_units),
                (100., ArmorLevel::Lv2, 10000)
            );
            // Measure continuous fire against the torso. Feet are the lower
            // edge of the pixel mask, so legal hip spread can miss below it.
            let aim = target.pos - Vec2::Y * crate::weapon::GRIP_HEIGHT;
            let mut shots = Vec::new();
            let mut hits = Vec::new();
            let mut ammo = 30;
            let mut damage = 0;
            for tick in 0..150 {
                let mut controls = Controls::default();
                if server {
                    let b = g.battle.as_mut().unwrap();
                    b.set_slot_input(
                        0,
                        crate::editor::ai::BotInput {
                            held: true,
                            pressed: tick == 0,
                            aim: Vec2::X,
                            ..Default::default()
                        },
                    );
                    b.set_slot_pointer(0, Some(aim));
                } else {
                    controls.attack = true;
                    controls.attack_pressed = tick == 0;
                    controls.aim_at = Some(AimTarget::Pointer(aim));
                }
                g.advance_frame(DT, controls, |_| {});
                let b = g.battle.as_ref().unwrap();
                let rounds = if server {
                    b.fighters[0].as_ref().unwrap().ammo_and_cap().0
                } else {
                    u16::from(g.player.carbine.rounds())
                };
                if rounds < ammo {
                    shots.push(tick);
                    ammo = rounds;
                }
                if b.stats[0].damage > damage {
                    hits.push(tick);
                    damage = b.stats[0].damage;
                    assert_eq!(damage, (damage_per_hit * hits.len() as u32).min(10000));
                }
                if b.stats[0].eliminations == 1 {
                    break;
                }
            }
            println!("DUEL server={server} shots={shots:?} hits={hits:?} damage={damage}");
            assert_eq!(shots, (0..).step_by(step).take(count).collect::<Vec<_>>());
            assert_eq!(hits.len(), count);
            assert_eq!(hits, (2..).step_by(step).take(count).collect::<Vec<_>>());
            assert_eq!(hits[count - 1] - hits[0], (step * (count - 1)) as i32);
            assert_eq!(damage, 10000);
            assert_eq!(g.battle.as_ref().unwrap().stats[0].eliminations, 1);
        }
    }
}

fn target_game() -> Game {
    let mut s = fixture();
    s.slots[1].role = Role::Bot(crate::editor::Level::Easy);
    s.slots[1].tile = ivec2(14, 10);
    s.config.mode = crate::editor::combat::MatchMode::LoadoutDeathmatch;
    s.config.target_kills = 5;
    s.rules = MatchRules::legacy(&s.slots, s.config);
    crate::rand::srand(s.seed);
    // Keep the historical deterministic replay fixture independent of live defaults.
    let mut tuning = Tuning::default();
    tuning.carbine.set(Field::Damage, 1.6);
    tuning.carbine.set(Field::AutoInterval, 0.14);
    let mut g = Game::with_tuning(Map::Skirmish(s), tuning, TargetSettings::default(), WeaponProfiles::default());
    g.battle
        .as_mut()
        .unwrap()
        .set_custom_bot(1, Box::new(Stationary));
    g
}

fn target_input(t: usize) -> Controls {
    let mut c = sample(t);
    c.reload = false;
    c.attack = t == 35 || (100..265).contains(&t);
    c.attack_pressed = matches!(t, 35 | 100);
    if t >= 95 {
        c.aim_at = Some(AimTarget::Screen(
            vec2(384., 105.),
            MapView {
                offset: vec2(32., 223.),
                rotation: 0.,
                zoom: 1.,
            },
        ));
    }
    c
}

// Reference trajectory from input, sprite measurements and an independent
// seeded draw. Never consult ShotOrigin, Pellet, RoundVolley or the hit log.
#[derive(Default)]
struct ReplayReference {
    pressure: crate::gun_settings::Aim,
    shots: u64,
    flight: Option<(Vec2, Vec2, f32, f32)>,
    segment: Option<(Vec2, Vec2)>,
    damage: u32,
    absorbed: u32,
}

impl ReplayReference {
    fn step(
        &mut self,
        t: usize,
        fire: bool,
        p: &Player,
        target: &crate::editor::combat::Fighter,
    ) -> Option<u32> {
        let gun = p.carbine.settings;
        self.pressure.advance(DT, false, p.height > 0., 1.);
        if fire {
            self.shots += 1;
            let sample = |lane: u64, half: f32| {
                let rng = quad_rand::RandGenerator::new();
                rng.srand(1234567 ^ (self.shots << 1) ^ lane);
                rng.gen_range(-half, half)
            };
            let hip = sample(0, self.pressure.half_angle(gun));
            let cone = sample(1, gun[Field::MuzzleSpread].to_radians() * 0.5);
            self.pressure.fired(gun);
            let lift = Vec2::Y * (10. + p.height);
            let anchor = (p.pos - lift).round();
            let Some(AimTarget::Screen(mouse, view)) = target_input(t).aim_at else {
                unreachable!()
            };
            let axis = (view.world_at(mouse) - anchor).normalize();
            assert!(p.aim.distance(axis) < 0.00001, "axis {t}");
            // Right-facing default skin, hand x=-3.5, ready offset 8+3.
            // The native carbine bore runs from column 8 to edge 26.
            let kick = (axis * 2. + Vec2::Y * 0.4) * gun[Field::Recoil];
            let tip = anchor + axis * ((vec2(7.5, 0.) - kick).dot(axis) + 18. * 1.25);
            let dir = axis
                .rotate(Vec2::from_angle(hip))
                .rotate(Vec2::from_angle(cone));
            let hidden = (tip + lift - p.pos).dot(dir).max(0.);
            self.flight = Some((tip - dir * hidden, dir, hidden, 0.));
        }
        let (origin, dir, hidden, distance) = self.flight.take()?;
        let stride = gun[Field::Speed] * DT;
        let from = origin + dir * distance;
        let to = origin + dir * (distance + stride);
        let contact = crate::hero::frame_contour_hit_fraction_skin(
            crate::hero::HeroSkin::for_role(target.slot.role),
            target.animation.frame(),
            target.facing.x < 0.,
            target.pos,
            target.pos,
            from,
            to,
            0.75,
        );
        let traveled = distance + stride * contact.unwrap_or(1.);
        self.segment = Some((origin + dir * distance.max(hidden), origin + dir * traveled));
        if contact.is_none() || self.damage == 1200 {
            self.flight = Some((origin, dir, hidden, traveled));
            return None;
        }
        let raw = (160. * gun.curve.sample(traveled / gun[Field::Range])).round() as u32;
        let reduction = ((raw * 20 + 50) / 100).min(500 - self.absorbed);
        self.absorbed += reduction;
        self.damage = (self.damage + raw - reduction).min(1200);
        Some(self.damage)
    }
}

#[test]
fn unified_play_stationary_target() {
    // Macroquad shares a process-wide RNG. Keep the historical seed sequence
    // independent of the other tests, including when cargo runs them in parallel.
    const CHILD: &str = "LANTERN_STATIONARY_REPLAY";
    if std::env::var_os(CHILD).is_none() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut child, 0x08000000);
        let status = child
            .env(CHILD, "1")
            .args([
                "--exact",
                "game::play_trace::unified_play_stationary_target",
                "--nocapture",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    // Runs in this replay's private child process only.
    let mut legacy = crate::balance::combat_balance();
    legacy.max_hp = 12.;
    legacy.armor_bullet_reduction_pct[1] = 20;
    legacy.armor_durability_points[1] = 5;
    crate::balance::set_combat_balance(legacy);
    // The old replay predates per-shot seeds and the corrected muzzle.
    let mut reference = ReplayReference::default();
    let mut expected = Vec::new();
    let mut death = None;
    let mut hits = Vec::new();
    let mut shots = Vec::new();
    let mut g = target_game();
    let mut remote = target_game();
    remote
        .battle
        .as_mut()
        .unwrap()
        .enable_server_authoritative();
    let mut hp = 0.;
    let mut ammo = 30;
    for t in 0..620 {
        crate::rand::srand(1000 + t as u64);
        g.advance_frame(DT, target_input(t), |_| {});
        let c = target_input(t);
        let Some(AimTarget::Screen(mouse, view)) = c.aim_at else {
            unreachable!()
        };
        let battle = remote.battle.as_mut().unwrap();
        battle.set_slot_input(
            0,
            crate::editor::ai::BotInput {
                movement: c.movement,
                jump: c.jump,
                held: c.attack,
                pressed: c.attack_pressed,
                ..Default::default()
            },
        );
        battle.set_slot_pointer(0, Some(view.world_at(mouse)));
        crate::rand::srand(1000 + t as u64);
        remote.advance_frame(DT, Default::default(), |_| {});
        let r = remote.battle.as_ref().unwrap();
        let rf = r.fighters[1].as_ref().unwrap();
        let shooter = r.fighters[0].as_ref().unwrap();
        let b = g.battle.as_ref().unwrap();
        let f = b.fighters[1].as_ref().unwrap();
        let p = &g.player;
        let rounds = p.carbine.rounds();
        let fired = t == 35 || ((100..265).contains(&t) && (t - 100) % 9 == 0);
        if let Some(damage) = reference.step(t, fired, p, f) {
            expected.push((t, damage));
            if damage == 1200 {
                assert!(death.replace(t).is_none());
            }
        }
        let killed = death == Some(t);
        assert_eq!(b.stats[0].damage, reference.damage, "damage at frame {t}");
        assert_eq!(u64::from(30 - rounds), reference.shots, "ammo at frame {t}");
        let feedback = g
            .sounds
            .iter()
            .filter(|s| matches!(s, SoundCue::EnemyDeath { .. } | SoundCue::HitEnemy { .. }))
            .count();
        if hp != f.hp || ammo != rounds || feedback > 0 || matches!(t, 15 | 35 | 60 | 85 | 95 | 209)
        {
            println!(
                "target {t} pos={:?} lift={} aim={:?} ammo={} victim={:?} facing={:?} hp={} dmg={} kills={} feedback={} respawn={}",
                p.pos,
                p.height,
                p.aim,
                rounds,
                f.pos,
                f.facing,
                f.hp,
                b.stats[0].damage,
                b.stats[0].eliminations,
                feedback,
                f.respawn_timer
            );
        }
        if t < 50 {
            for l in g.tracers.iter().filter(|l| l.age == 0.) {
                println!("segment {t} {:?} {:?}", l.from, l.to);
            }
        }
        if !r.impacts.is_empty() || !r.cues.is_empty() || matches!(t, 35 | 85 | 518) {
            println!(
                "remote {t} pos={:?} aim={:?} ammo={} victim={:?} hp={} damage={} kills={} impacts={:?} cues={}",
                shooter.pos,
                shooter.facing,
                shooter.ammo_and_cap().0,
                rf.pos,
                rf.hp,
                r.stats[0].damage,
                r.stats[0].eliminations,
                r.impacts,
                r.cues.len()
            );
        }
        let confirms: Vec<_> = g
            .sounds
            .iter()
            .filter_map(|s| match s {
                SoundCue::HitConfirm => Some(false),
                SoundCue::KillConfirm => Some(true),
                _ => None,
            })
            .collect();
        assert_eq!(confirms.len(), feedback);
        if feedback != 0 {
            assert_eq!(confirms, [killed]);
            assert_eq!(g.hit_marker.as_ref().unwrap().kill, killed);
        }
        assert_eq!(b.impacts, r.impacts, "impacts at {t}");
        assert_eq!(b.impacts.len(), feedback, "feedback at {t}");
        assert_eq!(f.hp, rf.hp, "health at {t}");
        assert_eq!(f.respawn_timer, rf.respawn_timer, "timer at {t}");
        assert_eq!(f.pos, rf.pos, "victim position at {t}");
        assert_eq!(f.facing, rf.facing, "pose at {t}");
        assert_eq!(f.lift(), rf.lift());
        assert_eq!(f.slot.armor, rf.slot.armor);
        assert_eq!(b.stats[0].damage, r.stats[0].damage);
        assert_eq!(b.stats[0].eliminations, r.stats[0].eliminations);
        assert_eq!(shooter.ammo_and_cap().0, u16::from(rounds));
        assert_eq!(p.height, shooter.lift());
        assert!(
            p.pos.distance(shooter.pos) < 0.001 && p.aim.distance(shooter.facing) < 0.0001,
            "shooter at {t}"
        );
        let local_shots = g
            .carbine_effects
            .sounds
            .iter()
            .filter(|s| matches!(s, CarbineSound::Shot))
            .count();
        let remote_shots = r
            .cues
            .iter()
            .filter(|(i, s)| {
                *i == 0 && matches!(s, crate::editor::combat::WeaponCue::Gun(CarbineSound::Shot))
            })
            .count();
        assert_eq!(local_shots, remote_shots);
        assert_eq!(local_shots, usize::from(ammo - rounds));
        if local_shots > 0 {
            shots.push(t);
        }
        if feedback > 0 {
            assert_eq!(
                b.impacts,
                [(
                    0,
                    1,
                    b.stats[0].damage - hits.last().map_or(0, |p: &(usize, u32)| p.1)
                )]
            );
            hits.push((t, b.stats[0].damage));
        }
        assert_eq!(b.kill_feed.len(), usize::from(death.is_some()));
        assert_eq!(r.kill_feed.len(), b.kill_feed.len());
        assert_eq!(
            g.sounds
                .iter()
                .filter(|s| matches!(s, SoundCue::EnemyDeath { .. }))
                .count(),
            usize::from(killed)
        );
        assert_eq!(f.hp == 0., death.is_some_and(|tick| t < tick + 300));
        if death.is_some_and(|tick| t == tick + 300) {
            assert_eq!((f.pos, f.hp), (vec2(752., 688.), 12.));
        }
        if t == 35 || t == 36 {
            let l = g.tracers.last().unwrap();
            let line = r
                .trails
                .iter()
                .find(|l| l.is_player && l.age == 0.)
                .unwrap();
            let lift = Vec2::Y * line.height;
            assert!(
                l.from.distance(line.from - lift) < 0.0001
                    && l.to.distance(line.to - lift) < 0.0001
            );
            let (start, end) = reference.segment.unwrap();
            assert!(l.to.distance(end) < 0.0001, "frame {t} end {:?} vs {end:?}", l.to);
            assert!(l.from.distance(start) < 0.0001, "frame {t} start {:?} vs {start:?}", l.from);
            println!(
                "remote_segment_target {t} {:?} {:?}",
                line.from - lift,
                line.to - lift
            );
        }
        hp = f.hp;
        ammo = rounds;
    }
    assert_eq!(hits, expected);
    assert!(death.is_some_and(|t| t + 300 < 620));
    assert_eq!(hits.len(), 15);
    assert_eq!(hits.last().unwrap().1, 1200);
    assert_eq!(
        shots,
        std::iter::once(35)
            .chain((100..265).step_by(9))
            .collect::<Vec<_>>()
    );
    assert_eq!(ammo, 10);
}

#[test]
fn unified_play_initial_turn() {
    let mut g = target_game();
    g.player.aim = vec2(-0.76094157, 0.64882046);
    g.player.facing_left = true;
    for tick in 0..24 {
        let c = sample(0);
        g.update_step(DT, c, true, false);
        let p = &g.player;
        let delta = vec2(416., 306.) - p.render_grip_origin();
        let error = p.aim * delta.length() - delta;
        if tick == 5 {
            assert!((error.y - 164.94347).abs() < 0.0001);
        }
        if tick >= 16 {
            assert!(error.length() < 0.0001);
        }
        println!("turn {tick} {:?} {:?}", p.aim, error);
    }
}

#[test]
fn ballistic_frames() {
    use crate::editor::ai::BotInput;
    for weapon in [
        WeaponKind::Carbine,
        WeaponKind::Shotgun,
        WeaponKind::Crossbow,
    ] {
        let mut setup = fixture();
        setup.slots[0].weapon = weapon;
        crate::rand::srand(1234567);
        let mut g = Game::for_map(Map::Skirmish(setup));
        g.battle.as_mut().unwrap().enable_server_authoritative();
        for t in 0..70 {
            let b = g.battle.as_mut().unwrap();
            b.set_slot_pointer(0, Some(vec2(600., 324.)));
            b.set_slot_input(
                0,
                BotInput {
                    held: t == 35,
                    pressed: t == 35,
                    ..Default::default()
                },
            );
            g.advance_frame(DT, Controls::default(), |_| {});
            let b = g.battle.as_ref().unwrap();
            if t >= 34 {
                println!(
                    "frame,{weapon:?},{t},{:?},{:?},{},{}",
                    b.bullets_snapshot().first().map(|p| p.pos.x),
                    b.trails
                        .iter()
                        .filter(|l| l.age < 0.045)
                        .map(|l| l.to.x)
                        .collect::<Vec<_>>(),
                    b.fighters[1].as_ref().unwrap().hp,
                    b.fighters[0].as_ref().unwrap().ammo_and_cap().0
                );
            }
        }
    }
}

#[test]
fn ballistic_parity() {
    use crate::editor::ai::BotInput;
    let profile = crate::profile::Profile::legacy();
    let _scope = crate::profile::enter(Some(std::sync::Arc::new(profile.clone())));
    for (w, burst) in [
        (WeaponKind::Carbine, false),
        (WeaponKind::Carbine, true),
        (WeaponKind::Shotgun, false),
        (WeaponKind::Rifle, false),
        (WeaponKind::Frost, false),
        (WeaponKind::Crossbow, false),
    ] {
        let mut setup = fixture();
        setup.slots[0].weapon = w;
        setup.slots[1].tile = ivec2(18, 18);
        let mut game = Box::new(Game::with_tuning(
            Map::Skirmish(setup),
            profile.tuning,
            profile.targets,
            profile.weapons.clone(),
        ));
        game.player.equip_fresh(w);
        if burst {
            game.player
                .carbine
                .settings
                .set_mode_enabled(crate::gun_settings::FireMode::Burst, true);
            game.player
                .carbine
                .set_fire_mode(crate::gun_settings::FireMode::Burst);
        }
        let mut remote = Box::new(Game::with_tuning(
            Map::Skirmish(setup),
            profile.tuning,
            profile.targets,
            profile.weapons.clone(),
        ));
        let b = remote.battle.as_mut().unwrap();
        b.enable_server_authoritative();
        b.fixture_gun(w, burst);
        let mut lines = 0;
        let mut worst = 0f32;
        for tick in 0..150 {
            let pressed = tick == 35;
            let held = pressed || (!burst && (35..75).contains(&tick));
            let pointer = vec2(690., 324.);
            game.advance_frame(
                DT,
                Controls {
                    attack: held,
                    attack_pressed: pressed,
                    aim_at: Some(AimTarget::Pointer(pointer)),
                    ..Default::default()
                },
                |_| {},
            );
            let b = remote.battle.as_mut().unwrap();
            b.set_slot_pointer(0, Some(pointer));
            b.set_slot_input(
                0,
                BotInput {
                    held,
                    pressed,
                    ..Default::default()
                },
            );
            remote.advance_frame(DT, Default::default(), |_| {});
            let b = remote.battle.as_ref().unwrap();
            let local: Vec<_> = game.tracers.iter().filter(|p| p.age == 0.).collect();
            let network: Vec<_> = b.trails.iter().filter(|p| p.age == 0.).collect();
            assert_eq!(
                local.len(),
                network.len(),
                "{w:?} burst={burst} tick={tick}"
            );
            for (l, r) in local.iter().zip(network) {
                worst = worst.max(l.to.distance(r.to - Vec2::Y * r.height));
                lines += 1;
            }
            if w == WeaponKind::Crossbow {
                assert_eq!(game.crossbow_bolts.len(), b.bullets_snapshot().len());
                for (l, r) in game.crossbow_bolts.iter().zip(b.bullets_snapshot()) {
                    worst = worst.max(l.pos.distance(r.pos));
                    lines += 1;
                }
            }
        }
        println!("parity,{w:?},{burst},{},{lines},{worst}", game.launch_id);
        assert_eq!(
            game.launch_id,
            remote.battle.as_ref().unwrap().launches[0] as u64
        );
        assert!(lines > 0 && worst < 0.01);
        if burst {
            assert_eq!(game.launch_id, 3);
        }
    }
}

#[cfg(feature = "client")]
#[path = "ballistic_udp.rs"]
mod udp;

#[test]
fn ballistic_throw_and_wall() {
    use crate::editor::ai::BotInput;
    for w in [
        WeaponKind::Spear,
        WeaponKind::Carbine,
        WeaponKind::Shotgun,
        WeaponKind::Crossbow,
    ] {
        let mut setup = fixture();
        setup.slots[0].weapon = w;
        for y in 1..23 {
            setup
                .board
                .set_cell(ivec2(11, y), crate::editor::board::CellKind::StoneHigh);
        }
        let mut game = Box::new(Game::for_map(Map::Skirmish(setup)));
        let mut remote = Box::new(Game::for_map(Map::Skirmish(setup)));
        remote
            .battle
            .as_mut()
            .unwrap()
            .enable_server_authoritative();
        let mut terminal = 0;
        let mut samples = 0;
        for tick in 0..100 {
            let fire = tick == 35;
            let pointer = vec2(690., 324.);
            let charge = fire && w == WeaponKind::Spear;
            let held = fire && !charge;
            game.advance_frame(
                DT,
                Controls {
                    attack: held,
                    attack_pressed: fire,
                    charge,
                    aim_at: Some(AimTarget::Pointer(pointer)),
                    ..Default::default()
                },
                |_| {},
            );
            let b = remote.battle.as_mut().unwrap();
            b.set_slot_pointer(0, Some(pointer));
            b.set_slot_input(
                0,
                BotInput {
                    held,
                    pressed: fire,
                    ads: charge,
                    ..Default::default()
                },
            );
            remote.advance_frame(DT, Controls::default(), |_| {});
            let b = remote.battle.as_ref().unwrap();
            for path in &b.paths {
                assert!(path.x1 <= 352.001);
                terminal += usize::from(path.terminal);
                samples += 1;
            }
            if w == WeaponKind::Spear {
                if let ThrowLocation::Flying(f) = &game.spear_location {
                    assert!(f.tip.distance(b.bullets_snapshot()[0].pos) < 0.01);
                } else {
                    assert!(b.bullets_snapshot().is_empty());
                }
            }
        }
        println!("wall,{w:?},{samples},{terminal}");
        assert!(terminal > 0);
        assert!(
            remote
                .battle
                .as_ref()
                .unwrap()
                .bullets_snapshot()
                .is_empty()
        );
        assert_eq!(
            remote.battle.as_ref().unwrap().fighters[1]
                .as_ref()
                .unwrap()
                .hp,
            100.
        );
    }
}

#[test]
fn ballistic_fixed_render_schedules() {
    use crate::editor::ai::BotInput;
    for fps in [30, 60, 144, 0] {
        let mut solo = Box::new(Game::for_map(Map::Skirmish(fixture())));
        let mut remote = Box::new(Game::for_map(Map::Skirmish(fixture())));
        remote
            .battle
            .as_mut()
            .unwrap()
            .enable_server_authoritative();
        let pointer = vec2(592., 336. - GRIP_HEIGHT);
        let schedule = if fps == 0 {
            vec![0.004, 0.012, 0.100, 0.044, 0.090, 0.125, 0.125]
        } else {
            vec![1. / fps as f32; fps / 2]
        };
        let mut tick = 0;
        let mut ends = vec![];
        for segment in 0..5 {
            for (index, &elapsed) in schedule.iter().enumerate() {
                let input = Controls {
                    aim_at: Some(AimTarget::Pointer(pointer)),
                    attack_pressed: index == 0 && (1..4).contains(&segment),
                    ..Default::default()
                };
                solo.advance_frame(elapsed, input, |g| {
                    let b = remote.battle.as_mut().unwrap();
                    let pressed = matches!(tick, 30 | 60 | 90);
                    b.set_slot_input(
                        0,
                        BotInput {
                            pressed,
                            held: pressed,
                            ..Default::default()
                        },
                    );
                    b.set_slot_pointer(0, Some(pointer));
                    remote.advance_frame(DT, Controls::default(), |_| {});
                    let a = g.battle.as_ref().unwrap();
                    let b = remote.battle.as_ref().unwrap();
                    let f = b.fighters[0].as_ref().unwrap();
                    assert_eq!(
                        g.player.carbine.rounds() as u16,
                        f.ammo_and_cap().0,
                        "ammo {fps} {tick}"
                    );
                    let left = a.fighters[1].as_ref().unwrap();
                    let right = b.fighters[1].as_ref().unwrap();
                    assert_eq!(
                        (left.hp, left.armor),
                        (right.hp, right.armor),
                        "damage {fps} {tick}"
                    );
                    let bullets = b.bullets_snapshot();
                    assert_eq!(g.pellets.len(), bullets.len(), "live {tick}");
                    for (p, r) in g.pellets.iter().zip(bullets) {
                        assert_eq!(
                            (p.direction, p.distance, p.height),
                            (r.dir, r.traveled, r.height)
                        );
                    }
                    let end = g.pellets.is_empty() && g.tracers.iter().any(|t| t.age == 0.);
                    assert_eq!(end, b.paths.iter().any(|p| p.terminal), "end {tick}");
                    if end {
                        let path = b.paths.last().unwrap();
                        let line = g.tracers.last().unwrap();
                        assert_eq!(line.to, vec2(path.x1, path.y1 - path.height), "endpoint {tick}");
                        ends.push((tick, left.hp, left.armor.durability_units));
                    }
                    tick += 1;
                });
            }
            assert_eq!(tick, (segment + 1) * 30);
        }
        println!("fixed,{fps},{tick},{ends:?}");
        assert_eq!(ends.len(), 3);
        assert!(ends[2].1 < 100. && ends[2].2 < 10000);
    }
}

#[test]
fn ballistic_training_pause_and_edge() {
    let profile = crate::profile::Profile::factory();
    let mut g = Game::with_tuning(Map::Training, profile.tuning, profile.targets, profile.weapons);
    assert!(g.drill().is_some());
    g.player.equip_fresh(WeaponKind::Carbine);
    let input = Controls {
        attack_pressed: true,
        jump: true,
        movement: Vec2::X,
        aim_at: Some(AimTarget::Direction(Vec2::Y)),
        ..Default::default()
    };
    let old = (g.player.pos, g.player.height, g.player.aim);
    g.advance_frame(DT * 0.4, input, |_| panic!());
    #[cfg(feature = "client")]
    g.with_render_pose(|r| {
        assert!(r.player.pos.x > old.0.x && r.player.height > 0.);
        assert_ne!(r.player.aim, old.2);
    });
    assert_eq!((g.player.pos, g.player.height, g.player.aim), old);
    g.suspend_input();
    let mut ticks = 0;
    g.advance_frame(60., Controls::default(), |_| ticks += 1);
    assert_eq!(ticks, 1);
    assert_eq!(g.player.height, 0.);
    let ammo = g.player.carbine.rounds();
    g.advance_frame(DT * 0.4, input, |_| panic!());
    g.advance_frame(
        0.1,
        Controls {
            attack_released: true,
            ..Default::default()
        },
        |_| ticks += 1,
    );
    assert_eq!(ticks, 7);
    assert_eq!(g.player.carbine.rounds(), ammo - 1);
    assert!(g.player.height > 0.);
}
