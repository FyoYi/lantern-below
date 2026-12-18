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
                2.2 => 132,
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
                                human_launch: Some((origin, gun, i as u32 + 1, 0, match gun {
                                    Gun::Catalog(index) => crate::weapon::FIREARMS[index].kind,
                                    Gun::Crossbow => WeaponKind::Crossbow,
                                    Gun::Shotgun => WeaponKind::Shotgun,
                                    Gun::Carbine => WeaponKind::Carbine,
                                })),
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
        let mut fire = |dt| {
            arm.trigger(input, Vec2::X, false, dt, None, |_| {})
                .is_some()
        };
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

#[test]
fn repair_crossbow_configured_inventory_and_hud() {
    use crate::ammo::AmmoCaliber::{Bolt, Mm9};
    for (cal, nine, bolts, expected) in [
        (Mm9, 3, 3, (2, 3, 1)),
        (Mm9, 3, 0, (2, 0, 1)),
        (Mm9, 0, 3, (0, 3, 0)),
        (Bolt, 3, 3, (3, 2, 1)),
    ] {
        let mut p = crate::profile::Profile::legacy();
        p.combat.crossbow_caliber = cal.index() as f32;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let mut b = network_duel();
        let f = b.fighters[0].as_mut().unwrap();
        let w = WeaponKind::Crossbow;
        f.loadout = Loadout::single_weapon(w);
        f.slot.weapon = w;
        f.arm = Arm::new_with_ammo(w, Some(0), &b.tuning, &b.profiles);
        f.inventory.clear();
        for (caliber, count) in [(Mm9, nine), (Bolt, bolts)] {
            if count > 0 {
                assert!(
                    f.inventory
                        .add_item(crate::inventory::InvItemKind::Ammo { caliber, count })
                        .is_none()
                );
            }
        }
        b.set_slot_input(
            0,
            BotInput {
                reload: true,
                aim: Vec2::X,
                ..Default::default()
            },
        );
        for _ in 0..480 {
            b.update(None, 1. / 60.);
        }
        let f = b.fighters[0].as_ref().unwrap();
        assert_eq!(
            (
                f.inventory.ammo_count(Mm9),
                f.inventory.ammo_count(Bolt),
                f.arm.rounds().unwrap()
            ),
            expected
        );
        assert_eq!(f.reserve_ammo(), Some(f.inventory.ammo_count(cal)));
    }
}

#[test]
fn repair_bot_saber_clock() {
    for cooldown in [0.2, 1.2] {
        let mut p = crate::profile::Profile::legacy();
        p.combat.slash_cooldown = cooldown;
        let mut arm = Arm::new(WeaponKind::Saber, &p.tuning, &p.weapons);
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let interval = crate::bots::sdk::weapon_spec(WeaponKind::Saber).fire_interval;
        assert!((interval - cooldown).abs() < 0.0001);
        let mut human = crate::weapon::Dagger::default();
        let mut bot = crate::weapon::Dagger::default();
        let mut hits = 0;
        for tick in 0..120 {
            let hit = arm
                .trigger(
                    BotInput {
                        held: true,
                        ..Default::default()
                    },
                    Vec2::X,
                    false,
                    1. / 60.,
                    Some(&mut bot),
                    |_| {},
                )
                .is_some();
            assert_eq!(
                hit,
                human.advance_blade(1. / 60., true, true),
                "tick {tick}"
            );
            assert_eq!(bot.slash_phase(), human.slash_phase());
            if tick == 30 && cooldown > 1. {
                assert!(bot.is_thrusting());
                assert!(bot.slash_phase().is_none());
            }
            hits += usize::from(hit);
        }
        assert_eq!(hits, if cooldown < 1. { 10 } else { 2 });
    }
}

#[test]
fn server_authoritative_repair_bot_saber_hit_and_pose() {
    struct Hold(Vec2);
    impl crate::bots::sdk::BotController for Hold {
        fn name(&self) -> &'static str {
            "hold"
        }
        fn drive(&mut self, _: &BotView<'_>) -> BotInput {
            BotInput {
                held: true,
                aim: self.0,
                ..Default::default()
            }
        }
    }
    for dir in [Vec2::X, -Vec2::X] {
        let mut b = network_duel();
        let origin = center(ivec2(10, 10));
        let f = b.fighters[0].as_mut().unwrap();
        f.slot.role = Role::Bot(Level::Easy);
        f.slot.weapon = WeaponKind::Saber;
        f.pos = origin;
        f.previous = origin;
        f.facing = dir;
        f.loadout = Loadout::single_weapon(WeaponKind::Saber);
        f.arm = Arm::new(WeaponKind::Saber, &b.tuning, &b.profiles);
        b.set_custom_bot(0, Box::new(Hold(dir)));
        let t = b.fighters[1].as_mut().unwrap();
        t.pos = origin + dir * 24. + Vec2::Y * 22.;
        t.previous = t.pos;
        t.invuln_timer = 0.;
        t.armor = ArmorState::default();
        let before = t.hp;
        let mut impacts = 0;
        for tick in 0..16 {
            b.update(None, 1. / 60.);
            let bot = b.fighters[0].as_ref().unwrap();
            if tick == 2 {
                let state =
                    bincode::serialize(&crate::authority::snapshot_fighter(0, bot)).unwrap();
                let remote: crate::net::protocol::NetFighter =
                    bincode::deserialize(&state).unwrap();
                assert!(remote.dagger.slash_phase().is_some());
                let visual =
                    WeaponKind::Saber.pose(dir, dir.x < 0., &remote.dagger, bot.arm.range());
                assert_eq!(
                    [remote.pose[2], remote.pose[3]],
                    [visual.direction.x, visual.direction.y]
                );
                #[cfg(feature = "client")]
                {
                    let mut replica = network_duel();
                    let f = replica.fighters[0].as_mut().unwrap();
                    f.sync_remote_arm(&remote);
                    assert_eq!(f.dagger.slash_phase(), bot.dagger.slash_phase());
                }
                assert_eq!(bot.pose().direction, visual.direction);
                assert!(visual.direction.y.abs() > 0.1);
            }
            impacts += b.impacts.len();
        }
        assert_eq!(impacts, 1);
        assert_eq!(b.fighters[1].as_ref().unwrap().hp, before - 10.);
    }
}

#[test]
fn repair_saber_never_hits_allies() {
    let mut b = network_duel();
    b.rules.play_mode = PlayMode::TeamDeathmatch;
    b.rules.teams[1] = b.rules.teams[0];
    let pos = center(ivec2(6, 10));
    let target = b.fighters[1].as_mut().unwrap();
    target.pos = pos + Vec2::X * 20.;
    target.invuln_timer = 0.;
    let before = target.hp;
    b.slash(0, pos, Vec2::X, 10., b.profiles.saber.thrust());
    assert_eq!(b.fighters[1].as_ref().unwrap().hp, before);
}
#[test]
fn repair_shared_caliber_spawn_and_box() {
    use crate::ammo::AmmoCaliber;
    let mut p = crate::profile::Profile::legacy();
    p.combat.carbine_caliber = 0.;
    p.combat.shotgun_caliber = 0.;
    p.combat.crossbow_caliber = 0.;
    p.combat.rifle_caliber = 0.;
    p.combat.pistol_caliber = 0.;
    p.combat.catalog2_caliber = 0.;
    p.combat.carbine_starting_ammo = 11.;
    p.combat.shotgun_starting_ammo = 12.;
    p.combat.crossbow_starting_ammo = 13.;
    p.combat.rifle_starting_ammo = 14.;
    p.combat.pistol_starting_ammo = 15.;
    p.combat.catalog2_starting_ammo = 16.;
    p.combat.ammo_box_9 = 7;
    let _scope = crate::profile::enter(Some(std::sync::Arc::new(p.clone())));
    for w in [
        WeaponKind::Carbine,
        WeaponKind::Shotgun,
        WeaponKind::Crossbow,
        WeaponKind::Rifle,
        WeaponKind::Pistol,
        WeaponKind::Catalog2,
    ] {
        let mut slots = test_slots();
        slots[0].role = Role::Human;
        slots[0].weapon = w;
        slots[1].role = Role::Bot(Level::Easy);
        let setup = crate::editor::Setup {
            seed: 124,
            board: Board::blank(),
            slots,
            fog_of_war: false,
            config: MatchConfig::default(),
            rules: MatchRules::default(),
        };
        let mut g = crate::game::Game::with_tuning(
            crate::arena::Map::Skirmish(setup),
            p.tuning,
            p.targets,
            p.weapons.clone(),
        );
        let cal = AmmoCaliber::for_weapon(w).unwrap();
        let before = g.player.inventory.ammo_count(cal);
        let _ = g
            .player
            .inventory
            .add_item(crate::inventory::InvItemKind::Ammo {
                caliber: cal,
                count: cal.pickup_box_count(),
            });
        let after = g.player.inventory.ammo_count(cal);
        assert_eq!(before, AmmoCaliber::reserve(w));
        assert_eq!(after, before + 7);
        if w == WeaponKind::Carbine {
            g.player.loadout.slots[crate::grenade::SLOT_SIDEARM] =
                Some(crate::grenade::SlotEntry::weapon(WeaponKind::Pistol));
            g.player.loadout.active = crate::grenade::SLOT_SIDEARM;
            g.player.apply_active_slot(false);
            let shared = AmmoCaliber::for_weapon(g.player.weapon.unwrap()).unwrap();
            assert_eq!(g.player.inventory.ammo_count(shared), after);
            assert_eq!(g.player.weapon, Some(WeaponKind::Pistol));
            g.player.sync_inventory_reserve();
            assert_eq!(g.player.carbine.reserve, Some(after));
            g.player.equip(WeaponKind::Crossbow);
            g.player.crossbow.rounds = 0;
            g.player.crossbow.reserve = Some(0);
            assert_eq!(g.player.sync_inventory_reserve(), Some((cal, after)));
            assert!(g.player.crossbow.begin_reload());
            g.player.crossbow.advance(8., Vec2::X, false, false, false);
            assert_eq!(g.player.crossbow.reserve, Some(after - 1));
        }
    }
}

#[test]
fn repair_bot_crossbow_keeps_virtual_reserve() {
    use crate::ammo::AmmoCaliber::{Bolt, Mm9};
    for cal in [Bolt, Mm9] {
        let mut p = crate::profile::Profile::legacy();
        p.combat.crossbow_caliber = cal.index() as f32;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p.clone())));
        let mut arm = Arm::new_with_ammo(WeaponKind::Crossbow, Some(0), &p.tuning, &p.weapons);
        for tick in 0..480 {
            arm.trigger(
                BotInput {
                    reload: tick == 0,
                    ..Default::default()
                },
                Vec2::X,
                false,
                1. / 60.,
                None,
                |_| {},
            );
        }
        assert_eq!(arm.rounds(), Some(p.tuning.crossbow.capacity()));
        assert!(matches!(arm, Arm::Magazine(g) if g.reserve.is_none()));
    }
}

#[test]
fn server_authoritative_frost_balance_range() {
    use crate::gun_settings::Gun;
    let gun = Gun::Catalog(WeaponKind::Frost.asset_index().unwrap());
    let s = GunSettings::factory(gun);
    assert_eq!((s[Field::Damage], s[Field::Range]), (160., 1000.));
    let source = DamageSource::Bullet;
    for role in [Role::Human, Role::Bot(Level::Easy)] {
        for distance in [48_f32, 156., 500., 900., 1000., 1020.] {
            for tier in 0..=3 {
                let mut b = network_duel();
                let f = b.fighters[1].as_mut().unwrap();
                f.slot.role = role;
                f.invuln_timer = 0.;
                f.armor = ArmorState::from_level(ArmorLevel::from_u8(tier));
                // Resume the last segment on the small duel map.
                let prior = (distance - 48.).clamp(0., 970.);
                let origin = center(ivec2(7, 10)) - Vec2::X * prior;
                f.pos = origin + Vec2::X * distance;
                f.previous = f.pos;
                for shot in 1..=2 {
                    b.fighters[1].as_mut().unwrap().damage_window_timer = 0.;
                    b.bullets.push(Projectile {
                        human_launch: Some((origin, gun, shot as u32, 0, WeaponKind::Frost)),
                        release_distance: 0.,
                        special: None,
                        owner: 0,
                        pos: origin + Vec2::X * prior,
                        dir: Vec2::X,
                        traveled: prior,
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
                    b.advance_human_rounds(1. / 60.);
                    let f = b.fighters[1].as_ref().unwrap();
                    println!("FROST {role:?} {distance} {tier} {shot} hp={} armor={}", f.hp, f.armor.durability_units);
                    if distance > 1000. {
                        assert_eq!(f.hp, 100.);
                        break;
                    }
                    assert_eq!(f.alive(), tier >= 2 && shot == 1);
                    if !f.alive() { break; }
                }
            }
        }
    }
}

#[test]
fn server_authoritative_frost_crate_lifecycle() {
    use crate::{game::Game, net::protocol::NetDrop};
    let w = WeaponKind::Frost;
    let mag = AmmoCaliber::Magnum;
    let mut b = network_duel();
    assert!(!b.set_slot_respawn_weapon(0, w));
    assert!(!bot_weapons().contains(&w));
    assert!(!skirmish_weapons().contains(&w));
    b.rules.play_mode = PlayMode::ControlPoint;
    b.gold[0] = 5000;
    b.fighters[0].as_mut().unwrap().hp = 0.;
    assert!(!b.buy_shop_item(0, ShopItem::Weapon(w)));
    b.fighters[0].as_mut().unwrap().hp = max_hp();
    b.rules.play_mode = PlayMode::TeamDeathmatch;
    b.config.crate_pool = weapon_bit(WeaponKind::Rifle);
    for _ in 0..128 {
        for item in b.roll_airdrop_loot(w).into_iter().chain([b.roll_human_crate_item()]) {
            assert!(!matches!(item, DropItem::Ammo { caliber: AmmoCaliber::Magnum, .. }
                | DropItem::Slot(SlotEntry { item: SlotItem::Weapon(WeaponKind::Frost), .. })));
        }
    }
    b.config.crate_pool = default_crate_pool();
    let gun = |d: &GroundDrop| matches!(d.item, DropItem::Slot(e) if e.item == SlotItem::Weapon(w));
    let ammo = |d: &GroundDrop| matches!(d.item, DropItem::Ammo { caliber, .. } if caliber == mag);
    for _ in 0..32 {
        b.drops.clear();
        b.crates.clear();
        b.spawn_crates(1);
        let id = b.crates[0].id;
        b.open_crate_by_id(id);
        if b.drops.iter().any(gun) { break; }
    }
    assert_eq!(b.drops.iter().filter(|d| ammo(d)).count(), 1);
    let mut game = Box::new(Game::for_map(Map::Combat));
    game.battle = Some(Box::new(b));
    let pick = |game: &mut Game, seat: usize, pred: &dyn Fn(&GroundDrop) -> bool| {
        let b = game.battle.as_mut().unwrap();
        let d = *b.drops.iter().find(|d| pred(d)).unwrap();
        let wire = NetDrop::from_item(d.id, 0., 0., 0., 30., d.item);
        let mut copy = d;
        copy.item = wire.to_item();
        assert!(pred(&copy));
        b.fighters[seat].as_mut().unwrap().pos = d.pos;
        game.slot_inventory(seat, None);
        assert!(game.battle.as_mut().unwrap().take_ground_drop(d.id).is_none());
    };
    pick(&mut game, 0, &gun);
    pick(&mut game, 0, &ammo);
    let b = game.battle.as_mut().unwrap();
    let f = b.fighters[0].as_mut().unwrap();
    assert_eq!(f.inventory.ammo_count(mag), 8);
    assert_eq!(f.loadout.active_weapon(), Some(w));
    let dt = 1. / 60.;
    for _ in 0..30 { b.update(None, dt); }
    b.set_slot_input(0, BotInput { aim: Vec2::Y, held: true, pressed: true, ..Default::default() });
    b.update(None, dt);
    assert_eq!(b.fighters[0].as_ref().unwrap().arm.rounds(), Some(3));
    b.set_slot_input(0, BotInput::default());
    for _ in 0..145 { b.update(None, dt); }
    b.set_slot_input(0, BotInput { reload: true, ..Default::default() });
    for _ in 0..120 { b.update(None, dt); }
    let f = b.fighters[0].as_mut().unwrap();
    assert_eq!(f.arm.rounds(), Some(4));
    assert_eq!(f.inventory.ammo_count(mag), 7);
    f.invuln_timer = 0.;
    b.score_hit(1, 0, 50000, Vec2::X, DamageSource::Bullet);
    assert_eq!(b.fighters[0].as_ref().unwrap().inventory.ammo_count(mag), 0);
    pick(&mut game, 1, &gun);
    pick(&mut game, 1, &ammo);
    let other = game.battle.as_ref().unwrap().fighters[1].as_ref().unwrap();
    assert_eq!(other.inventory.ammo_count(mag), 7);
    assert_eq!(other.arm.rounds(), Some(4));
}

#[test]
fn server_authoritative_frost_bot_loot_and_reload() {
    struct Reload;
    impl crate::bots::sdk::BotController for Reload {
        fn name(&self) -> &'static str { "reload" }
        fn drive(&mut self, _: &BotView<'_>) -> BotInput {
            BotInput { reload: true, aim: Vec2::X, ..Default::default() }
        }
    }
    let mut b = network_duel();
    let f = b.fighters[0].as_mut().unwrap();
    f.slot.role = Role::Bot(Level::Easy);
    f.slot.weapon = WeaponKind::Frost;
    f.loadout = Loadout::single_weapon(WeaponKind::Frost);
    f.arm = Arm::new_with_ammo(WeaponKind::Frost, Some(0), &b.tuning, &b.profiles);
    f.inventory.clear();
    let pos = f.pos;
    b.set_custom_bot(0, Box::new(Reload));
    for _ in 0..150 { b.update(None, 1. / 60.); }
    assert_eq!(b.fighters[0].as_ref().unwrap().arm.rounds(), Some(0));
    b.push_ground_drop(pos, DropItem::Ammo { caliber: AmmoCaliber::Magnum, count: 3 });
    b.interact_fighter(0);
    for _ in 0..180 { b.update(None, 1. / 60.); }
    let f = b.fighters[0].as_ref().unwrap();
    assert_eq!(f.arm.rounds(), Some(3));
    assert_eq!(f.inventory.ammo_count(AmmoCaliber::Magnum), 0);
}
