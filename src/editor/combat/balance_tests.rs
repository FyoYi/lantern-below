#[test]
fn server_authoritative_balance_breakpoints() {
    for role in [Role::Human, Role::Bot(Level::Easy)] {
        let mut b = network_duel();
        for (source, raw, hp_loss) in [
            (DamageSource::Bullet, 1000, [1000, 700, 550, 400]),
            (DamageSource::Bolt, 7500, [7500, 6375, 5775, 5250]),
            (DamageSource::Melee, 1000, [1000, 850, 770, 700]),
            (DamageSource::Throwable, 1000, [1000, 900, 800, 700]),
        ] {
            for (tier, expected) in hp_loss.into_iter().enumerate() {
                let f = b.fighters[1].as_mut().unwrap();
                f.slot.role = role;
                f.invuln_timer = 0.;
                f.damage_window_timer = 0.;
                f.hp = max_hp();
                f.armor = ArmorState::from_level(ArmorLevel::from_u8(tier as u8));
                assert_eq!(b.score_hit(0, 1, raw, Vec2::X, source), expected);
                if tier != 0 {
                    let f = b.fighters[1].as_mut().unwrap();
                    assert_eq!(f.armor.durability_units, 10000 - (raw - expected));
                    f.armor.durability_units = 11;
                    f.hp = max_hp();
                    f.damage_window_timer = 0.;
                    assert_eq!(b.score_hit(0, 1, raw, Vec2::X, source), raw - 11);
                    assert_eq!(b.fighters[1].as_ref().unwrap().armor, ArmorState::NONE);
                }
            }
        }
        for (source, raw, level, shots, remaining) in [
            (DamageSource::Bullet, 1000, ArmorLevel::Lv2, 19, 1.),
            (DamageSource::Bullet, 9500, ArmorLevel::Lv3, 3, 10.),
            (DamageSource::Bolt, 7500, ArmorLevel::Lv3, 2, 47.5),
        ] {
            let mut b = network_duel();
            let f = b.fighters[1].as_mut().unwrap();
            assert_eq!(f.hp, 100.);
            assert_eq!(f.armor.level, ArmorLevel::Lv1);
            f.slot.role = role;
            f.invuln_timer = 0.;
            f.armor = ArmorState::from_level(level);
            for n in 1..=shots {
                b.fighters[1].as_mut().unwrap().damage_window_timer = 0.;
                assert!(b.score_hit(0, 1, raw, Vec2::X, source) > 0);
                if n == shots - 1 {
                    assert!((b.fighters[1].as_ref().unwrap().hp - remaining).abs() < 0.001);
                }
            }
            assert_eq!(b.stats[0].damage, 10000);
            assert_eq!(b.stats[0].eliminations, 1);
            if source == DamageSource::Bolt {
                assert!(matches!(
                    b.kill_feed.last().unwrap().cause,
                    KillCause::Weapon(WeaponKind::Crossbow)
                ));
            }
        }
    }
}

#[test]
fn balance_distance_and_cadence() {
    use crate::crossbow::Crossbow;
    use crate::gun_settings::{FireMode, Gun};
    let dt = 1. / 60.;
    for gun in [Gun::Carbine, Gun::Shotgun, Gun::Crossbow]
        .into_iter()
        .chain((0..crate::weapon::FIREARMS.len()).map(Gun::Catalog))
    {
        let s = GunSettings::factory(gun);
        let mode = if s.mode_enabled(FireMode::Auto) {
            FireMode::Auto
        } else {
            FireMode::Single
        };
        let gap = s[mode.interval_field()];
        let mut bow = Crossbow::fresh(s);
        let mut rifle = Carbine::new(s, None, None);
        rifle.set_fire_mode(mode);
        let mut pump = Shotgun::new(s, None, None);
        if matches!(gun, Gun::Catalog(i) if crate::weapon::FIREARMS[i].group == "snipers") {
            rifle.group = "snipers";
        }
        let mut ticks = Vec::new();
        for t in 0..4000 {
            let fired = match gun {
                Gun::Crossbow => bow.advance(dt, Vec2::X, true, true, false).0.is_some(),
                Gun::Shotgun => {
                    pump.advance(dt);
                    if pump.rounds == 0 {
                        pump.start_reload();
                    }
                    pump.fire(Vec2::X).is_some()
                }
                _ => {
                    rifle.advance(dt);
                    if rifle.rounds() == 0 {
                        rifle.start_reload();
                    }
                    rifle.fire(Vec2::X).is_some()
                }
            };
            if fired {
                ticks.push(t);
            }
            if ticks.len() == 48 {
                break;
            }
        }
        assert!(ticks.len() >= 2);
        assert_eq!(
            ticks[1],
            match gap {
                0.10 => 6,
                0.45 => 27,
                1.8 => 108,
                1.9 => 114,
                0.08 => 5,
                0.18 => 11,
                0.11 => 7,
                0.48 => 29,
                0.07 => 5,
                0.21 => 13,
                _ => panic!("unexpected {gun:?} gap {gap}"),
            }
        );
        assert!(ticks[1] as f32 * dt + 0.00001 >= gap);
        if gun == Gun::Crossbow {
            assert_eq!(
                (s[Field::Damage], gap, s[Field::ReloadTime]),
                (75., 1.9, 1.05)
            );
            assert!((114..=115).contains(&ticks[1]));
        }
        let source = if gun == Gun::Crossbow {
            DamageSource::Bolt
        } else {
            DamageSource::Bullet
        };
        for distance in [0., 48., 100., 156.] {
            // Zero denotes a synthetic full-damage comparison. Otherwise fire
            // through the same volley, hitbox and curve path as remote players.
            let mut units = (s[Field::Damage] * 100.).round() as u32 * s[Field::Pellets] as u32;
            let mut results = Vec::new();
            for tier in 0..=3 {
                let mut b = network_duel();
                let f = b.fighters[1].as_mut().unwrap();
                f.armor = ArmorState::from_level(ArmorLevel::from_u8(tier));
                f.invuln_timer = 0.;
                let origin = center(ivec2(7, 10));
                f.pos = origin + Vec2::X * distance;
                f.previous = f.pos;
                for (i, &tick) in ticks.iter().enumerate() {
                    b.fighters[1].as_mut().unwrap().damage_window_timer = 0.;
                    if distance == 0. {
                        b.score_hit(0, 1, units, Vec2::X, source);
                    } else {
                        for _ in 0..s[Field::Pellets] as usize {
                            b.bullets.push(Projectile {
                                human_launch: Some((origin, gun)),
                                release_distance: 0.,
                                special: (gun == Gun::Crossbow).then_some(WeaponKind::Crossbow),
                                owner: 0,
                                pos: origin,
                                dir: Vec2::X,
                                traveled: 0.,
                                visible_after: 0.,
                                owner_is_human: true,
                                range: s[Field::Range],
                                speed: s[Field::Speed],
                                damage: s[Field::Damage],
                                width: 0.,
                                height: GRIP_HEIGHT,
                                settings: Some(s),
                                source,
                            });
                        }
                        for _ in 0..100 {
                            b.advance_human_rounds(dt);
                            if b.bullets.is_empty() {
                                break;
                            }
                        }
                        if i == 0 && tier == 0 {
                            units = b.stats[0].damage;
                            assert!(units > 0, "{gun:?} {distance}");
                        }
                    }
                    if !b.fighters[1].as_ref().unwrap().alive() {
                        results.push((i + 1, tick));
                        break;
                    }
                }
            }
            assert_eq!(results.len(), 4);
            println!(
                "MATRIX {gun:?} {distance} {units} {gap} {} {results:?}",
                ticks[1]
            );
        }
    }
}

#[test]
fn developer_balance_rescales_live_health_and_armor() {
    let mut game = crate::game::Game::for_map(Map::Training);
    let mut battle = network_duel();
    let old = crate::balance::combat_balance();
    let mut new = old;
    new.max_hp = 150.;
    new.armor_durability_points[1] = 80;
    let f = battle.fighters[0].as_mut().unwrap();
    f.hp = 40.;
    f.armor.durability_units = 2500;
    game.player.armor = f.armor;
    game.training.as_mut().unwrap().targets[0].armor = f.armor;
    battle.fighters[1].as_mut().unwrap().hp = 0.;
    game.battle = Some(Box::new(battle));
    game.rescale_vitals(&old, &new);
    let b = game.battle.as_ref().unwrap();
    let f = b.fighters[0].as_ref().unwrap();
    assert_eq!(f.hp, 60.);
    assert_eq!(f.armor.durability_units, 2000);
    assert_eq!(game.player.armor, f.armor);
    assert_eq!(game.training.as_ref().unwrap().targets[0].armor, f.armor);
    assert_eq!(b.fighters[1].as_ref().unwrap().hp, 0.);
    let profiles = WeaponProfiles::factory();
    assert_eq!(profiles.dagger.thrust().damage, 11);
    assert_eq!(profiles.saber.thrust().damage, 10);
    assert_eq!(profiles.spear.thrust().damage, 16);
    assert_eq!(profiles.spear.value(MeleeField::BraceBase), 6.);
}

#[test]
fn balance_bot_and_custom_intervals() {
    let mut tuning = Tuning::load();
    for (gap, ticks) in [
        (0.1, 6),
        (0.08, 5),
        (0.18, 11),
        (0.1001, 7),
        (0.1_f32.next_up(), 7),
        (0.45_f32.next_up(), 28),
    ] {
        tuning.carbine.set(Field::AutoInterval, gap);
        let mut arm = Arm::new(WeaponKind::Carbine, &tuning, &WeaponProfiles::factory());
        let input = BotInput {
            held: true,
            ..Default::default()
        };
        let mut fire = |dt| arm.trigger(input, Vec2::X, false, dt, |_| {}).is_some();
        assert!(fire(0.));
        for i in 1..=ticks {
            assert_eq!(fire(1. / 60.), i == ticks, "gap={gap}, tick={i}");
        }
        assert!(fire(2.));
        assert!(!fire(0.));
        assert!(!fire(gap * 0.25));
        assert!(!fire(gap * 0.749));
        assert!(fire(gap * 0.002));
    }
}

#[test]
fn balance_saber_single_swing_cover_and_crate() {
    let mut b = network_duel();
    let origin = center(ivec2(6, 10));
    let hit = WeaponProfiles::factory().saber.thrust();
    let target = b.fighters[1].as_mut().unwrap();
    target.pos = origin + vec2(22., 22.);
    target.invuln_timer = 0.;
    target.armor = ArmorState::default();
    let before = target.hp;
    b.slash(0, origin, Vec2::X, 10., hit);
    assert_eq!(
        b.fighters[1].as_ref().unwrap().hp,
        before - f32::from(hit.damage)
    );
    let tile = ivec2(7, 10);
    b.board.set_cell(tile, CellKind::StoneHigh);
    let f = b.fighters[1].as_mut().unwrap();
    f.pos = origin + Vec2::X * 38.;
    f.damage_window_timer = 0.;
    b.slash(0, origin, Vec2::X, 10., hit);
    assert_eq!(
        b.fighters[1].as_ref().unwrap().hp,
        before - f32::from(hit.damage)
    );
    b.board.set_cell(tile, CellKind::WoodHigh);
    assert_eq!(
        crate::weapon::slash_tiles(b.map_view(), origin, Vec2::X, 10., hit.reach),
        vec![tile]
    );
}
#[test]
fn balance_profile_runtime() {
    use crate::{
        ammo::AmmoCaliber,
        profile::{Profile, enter},
    };
    let mut p = Profile::legacy();
    p.combat.pistol_caliber = 3.;
    p.combat.pistol_starting_ammo = 9.;
    p.combat.catalog2_starting_ammo = 24.;
    p.combat.regen_delay = 0.5;
    p.combat.regen_rate = 8.;
    p.combat.regen_cap = 75.;
    p.combat.fire_dps = 8.;
    p.combat.burn_dps = 3.;
    p.combat.fire_tick_interval = 0.25;
    p.combat.frag_max_damage = 34.;
    let _scope = enter(Some(std::sync::Arc::new(p)));
    assert_eq!(
        AmmoCaliber::for_weapon(WeaponKind::Pistol),
        Some(AmmoCaliber::Gauge12)
    );
    assert_eq!(AmmoCaliber::reserve(WeaponKind::Pistol), 9);
    assert_eq!(AmmoCaliber::reserve(WeaponKind::Catalog2), 24);
    let mut burn = grenade::BurnState::default();
    assert_eq!(burn.step_fire_damage(0.25, true, Some(0)).0, 200);
    assert_eq!(burn.step_fire_damage(0.25, false, None).0, 75);
    let mut b = network_duel();
    let f = b.fighters[1].as_mut().unwrap();
    f.invuln_timer = 0.;
    f.armor = ArmorState::default();
    let pos = f.pos;
    b.resolve_detonation(&grenade::GrenadeDetonation {
        owner: Some(0),
        kind: GrenadeKind::Frag,
        pos,
    });
    assert_eq!(b.fighters[1].as_ref().unwrap().hp, 66.);
    for _ in 0..24 {
        b.update(None, 1. / 60.);
    }
    assert_eq!(b.fighters[1].as_ref().unwrap().hp, 66.);
    for _ in 0..36 {
        b.update(None, 1. / 60.);
    }
    assert!((b.fighters[1].as_ref().unwrap().hp - 70.).abs() < 0.3);
    for _ in 0..90 {
        b.update(None, 1. / 60.);
    }
    assert_eq!(b.fighters[1].as_ref().unwrap().hp, 75.);
}

#[test]
fn server_authoritative_balance_saber_human_seat() {
    let mut b = network_duel();
    let pos = center(ivec2(8, 10));
    let f = b.fighters[0].as_mut().unwrap();
    f.slot.weapon = WeaponKind::Saber;
    f.pos = pos;
    f.previous = pos;
    f.facing = Vec2::X;
    f.loadout = Loadout::single_weapon(WeaponKind::Saber);
    f.arm = Arm::new(WeaponKind::Saber, &b.tuning, &b.profiles);
    let target = b.fighters[1].as_mut().unwrap();
    target.pos = pos + vec2(24., 22.);
    target.previous = target.pos;
    target.invuln_timer = 0.;
    target.armor = ArmorState::default();
    let hp = target.hp;
    let mut impacts = 0;
    for tick in 0..16 {
        b.set_slot_input(
            0,
            BotInput {
                aim: Vec2::X,
                held: true,
                pressed: tick == 0,
                ..Default::default()
            },
        );
        b.update(None, 1. / 60.);
        impacts += b.impacts.len();
    }
    assert_eq!(impacts, 1);
    assert_eq!(b.fighters[1].as_ref().unwrap().hp, hp - 10.);
}
