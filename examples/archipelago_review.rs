use lantern_below::{
    arena::*,
    editor::{
        board::*,
        combat::{SpawnChoice, survival},
    },
    game::Game,
    menu::{config::*, *},
    view::*,
    *,
};
use macroquad::prelude::*;
#[macroquad::main("Archipelago review")]
async fn main() {
    let out = std::env::args().nth(1).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let hero = hero::HeroArt::load();
    let gear = gear_art::GearSprites::load();
    let weapons = weapon_art::WeaponSprites::load();
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let mut settings = AppSettings::default();
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    let z = camera.zoom;
    let c = camera.target;
    let movie = out.contains("movie");
    let rt = if movie {
        render_target(960, 540)
    } else {
        render_target(1440, 810)
    };
    camera.render_target = Some(rt.clone());
    pixel_text::set_raster_scale(if movie { 2 } else { 3 });
    let p = profile::Profile::legacy();
    use editor::ruins::Ruin;
    let ruin = if out.contains("valley") {
        Ruin::Delta
    } else if out.contains("frost") {
        Ruin::Frost
    } else {
        Ruin::Archipelago
    };
    let Map::Skirmish(mut s) = survival::solo_on(ruin) else {
        unreachable!()
    };
    s.seed = 137;
    let crew = if !movie || ruin == Ruin::Frost {
        1
    } else if out.contains("ferry") {
        4
    } else {
        2
    };
    for i in 1..crew {
        s.slots[i] = s.slots[0];
    }
    let mut g = Game::with_tuning(Map::Skirmish(s), p.tuning, p.targets, p.weapons.clone());
    if movie {
        use std::io::Write;
        let mut log = std::fs::File::create(format!("{out}/positions.csv")).unwrap();
        let mut frames =
            std::io::BufWriter::new(std::fs::File::create(format!("{out}/frames.rgba")).unwrap());
        let ice = ruin == Ruin::Frost;
        let ferry = out.contains("ferry");
        let b = g.battle.as_mut().unwrap();
        b.set_human_spawn_choice(SpawnChoice::Point(0));
        b.request_human_respawn();
        b.prep_timer = 0.001;
        for i in 1..crew {
            b.set_slot_skin(i, hero::HeroSkin::ALL[i]);
        }
        g.update(1. / 60., Default::default());
        let start = if ice {
            ivec2(183, 186)
        } else if ferry {
            ivec2(78, 74)
        } else {
            ivec2(79, 71)
        };
        g.player.pos = center(start);
        g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = g.player.pos;
        g.dev_overlay.disable_player_fog = true;
        let mut left = false;
        for tick in 0..if ferry {
            930
        } else if ice {
            300
        } else {
            420
        } {
            let b = g.battle.as_ref().unwrap();
            let ride = b.vessel(0);
            let leave = if ferry {
                ride.is_some_and(|v| v.back && v.wait > 0. && v.wait < 6.5 && tick > 300)
            } else {
                !ice && tick == 360
            };
            let movement = if ice {
                match tick {
                    0..=85 => Vec2::X,
                    86..=140 => Vec2::Y,
                    141..=175 => Vec2::ZERO,
                    176..=255 => -Vec2::X,
                    _ => Vec2::ZERO,
                }
            } else if ferry {
                if left { Vec2::X } else { Vec2::ZERO }
            } else {
                match tick {
                    0..=32 => Vec2::ZERO,
                    33..=104 => Vec2::X,
                    105..=159 => Vec2::Y,
                    160..=320 => -Vec2::X,
                    _ => Vec2::ZERO,
                }
            };
            if leave {
                left = true;
            }
            let controls = game::Controls {
                movement,
                pick_up: (!ice && tick == 24) || leave,
                ..Default::default()
            };
            g.update_step(1. / 60., controls, false, false);
            if tick == 24 && crew > 1 {
                let b = g.battle.as_mut().unwrap();
                let p = b.vessel(0).unwrap().pos();
                for i in 1..crew {
                    b.fighters[i].as_mut().unwrap().pos = p;
                    b.toggle_boat(i).unwrap();
                    assert_eq!(b.vessel(i).unwrap().pos(), p);
                }
            }
            if tick % 4 != 0 {
                continue;
            }
            let pos = g.player.pos;
            let b = g.battle.as_ref().unwrap();
            writeln!(
                log,
                "{tick},{},{},{},{},{}",
                pos.x / 32.,
                pos.y / 32.,
                b.vessel(0).is_some(),
                b.board.water(pos),
                b.board.ice(cell(pos))
            )
            .unwrap();
            set_camera(&camera);
            clear_background(BLACK);
            let v = MapView {
                offset: pos - c,
                rotation: 0.,
                zoom: 1.,
            };
            settings.language = localization::Language::SimplifiedChinese;
            draw_match(
                &mut camera,
                z,
                c,
                &hero,
                &gear,
                &mut fog,
                &g,
                &weapons,
                false,
                (None, Vec2::ZERO),
                v,
                settings.language,
                (false, &settings.keybinds),
                &Default::default(),
                (false, 1.),
                &mut cache,
                Default::default(),
            );

            set_default_camera();
            next_frame().await;
            if matches!(
                tick,
                28 | 88
                    | 116
                    | 128
                    | 156
                    | 172
                    | 184
                    | 236
                    | 300
                    | 364
                    | 720
                    | 744
                    | 768
                    | 792
                    | 816
                    | 840
                    | 864
                    | 888
                    | 916
            ) {
                rt.texture
                    .get_texture_data()
                    .export_png(&format!("{out}/{tick}.png"));
            }
            frames
                .write_all(&rt.texture.get_texture_data().bytes)
                .unwrap();
        }
        return;
    }
    let mut menu = MenuSystem::new();
    settings.language = localization::Language::SimplifiedChinese;
    let mut audio = audio::GameAudio::load().await;
    let mut shots = vec![
        "village",
        "near",
        "wide",
        "map",
        "interior",
        "landmark",
        "footprint",
        "hall",
    ];
    if ruin == Ruin::Archipelago {
        shots.extend([
            "solo-valley",
            "solo-islands",
            "solo-frost",
            "room-valley",
            "room-islands",
            "room-frost",
            "ferry",
            "launch",
            "landing",
        ]);
    }
    let towns: Vec<_> = (1..=10).map(|n| format!("town-{n:02}")).collect();
    shots.extend(towns.iter().map(String::as_str));
    for name in shots {
        set_camera(&camera);
        clear_background(color_u8!(14, 23, 31, 255));
        if name.starts_with("room") {
            online::review(
                if name == "room-frost" {
                    "frost"
                } else if name == "room-islands" {
                    "islands"
                } else if name == "room-rules" {
                    "islands-rules"
                } else {
                    "room"
                },
                &p,
                &hero,
                &mut audio,
                2.,
                settings.language,
            );
        } else if name.starts_with("solo") {
            menu.landscape = match name {
                "solo-frost" => 2,
                "solo-islands" => 1,
                _ => 0,
            };
            menu::backdrop::stage(&mut menu, &hero, &weapons, 1., 2.);
            menu.draw_and_update(
                FrameMenuContext {
                    dt: 1.,
                    pointer: Vec2::ZERO,
                    esc_allowed: false,
                    weapons: &weapons,
                    gear: &gear,
                    tuning: &p.tuning,
                    profiles: &p.weapons,
                    stats: Default::default(),
                },
                &mut settings,
            );
        } else {
            let town = name
                .strip_prefix("town-")
                .and_then(|s| s.parse::<usize>().ok());
            let at = if let Some(i) = town {
                let board = &g.battle.as_ref().unwrap().board;
                let (x, y, _) = board.survey().unwrap().towns()[i - 1];
                let target = ivec2(x, y);
                (-8..=8)
                    .flat_map(|u| (-8..=8).map(move |v| target + ivec2(u, v)))
                    .filter(|p| !board.wall(*p) && !board.water(center(*p)))
                    .min_by_key(|p| (*p - target).length_squared())
                    .unwrap()
            } else {
                match (ruin, name) {
                    (Ruin::Delta, "footprint" | "hall") => ivec2(164, 171),
                    (Ruin::Frost, "footprint" | "hall") => ivec2(150, 31),
                    (_, "footprint" | "hall") => ivec2(173, 162),
                    (Ruin::Delta, "interior") => ivec2(164, 171),
                    (Ruin::Delta, "landmark") => ivec2(204, 354),
                    (Ruin::Delta, _) => ivec2(157, 175),
                    (Ruin::Frost, "interior") => ivec2(51, 39),
                    (Ruin::Frost, "landmark") => ivec2(145, 42),
                    (Ruin::Frost, _) => ivec2(181, 184),
                    (_, "interior") => ivec2(172, 174),
                    (_, "landmark") => ivec2(264, 183),
                    (_, "ferry") => ivec2(81, 76),
                    (_, "launch") => ivec2(82, 71),
                    (_, "landing") => ivec2(78, 74),
                    _ => ivec2(184, 112),
                }
            };
            let zoom = match name {
                "near" => 1.6,
                "footprint" => 0.46,
                "wide" => 0.5,
                _ if town.is_some() => 0.46,
                "ferry" | "launch" => 1.35,
                _ => 1.,
            };
            if name == "village" {
                let b = g.battle.as_mut().unwrap();
                b.set_human_spawn_choice(SpawnChoice::Point(0));
                b.request_human_respawn();
                g.update(1. / 60., Default::default());
            }
            let b = g.battle.as_mut().unwrap();
            let pos = center(at);
            assert!(!b.board.blocked(pos, 5.), "blocked review pose {at:?}");
            g.player.pos = pos;
            b.fighters[0].as_mut().unwrap().pos = pos;
            b.time = 96.;
            if name == "ferry" || name == "launch" {
                if b.vessel(0).is_some() {
                    b.toggle_boat(0);
                }
                b.fighters[0].as_mut().unwrap().pos = pos;
                g.player.pos = b.toggle_boat(0).unwrap();
            } else if b.vessel(0).is_some() {
                b.toggle_boat(0);
                b.fighters[0].as_mut().unwrap().pos = pos;
            }
            g.dev_overlay.disable_player_fog = true;
            let v = MapView {
                offset: pos - c,
                rotation: 0.,
                zoom,
            };
            draw_match(
                &mut camera,
                z,
                c,
                &hero,
                &gear,
                &mut fog,
                &g,
                &weapons,
                false,
                (None, Vec2::ZERO),
                v,
                settings.language,
                (name == "map", &settings.keybinds),
                &Default::default(),
                (false, 1.),
                &mut cache,
                Default::default(),
            );
        }
        set_default_camera();
        next_frame().await;
        rt.texture
            .get_texture_data()
            .export_png(&format!("{out}/{name}.png"));
    }
}
