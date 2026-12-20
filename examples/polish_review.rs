use lantern_below::{
    arena::*,
    editor::{
        board::*,
        combat::{SpawnChoice, survival},
    },
    game::Game,
    menu::config::*,
    view::*,
    *,
};
use macroquad::prelude::*;
#[macroquad::main("Valley review")]
async fn main() {
    let out = std::env::args().nth(1).unwrap();
    let log = format!("{out}/render-error.log");
    std::panic::set_hook(Box::new(move |e| {
        let _ = std::fs::write(&log, e.to_string());
    }));
    std::fs::create_dir_all(&out).unwrap();
    let hero = hero::HeroArt::load();
    let gear = gear_art::GearSprites::load();
    let weapons = weapon_art::WeaponSprites::load();
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let settings = AppSettings::default();
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    let z = camera.zoom;
    let c = camera.target;
    let rt = render_target(1440, 810);
    camera.render_target = Some(rt.clone());
    pixel_text::set_raster_scale(3);
    let p = profile::Profile::legacy();
    let Map::Skirmish(mut s) = survival::solo() else {
        unreachable!()
    };
    s.seed = 137;
    let mut g = Game::with_tuning(Map::Skirmish(s), p.tuning, p.targets, p.weapons.clone());

    for name in [
        "deploy", "editor", "house", "yard", "damaged", "broken", "river", "forest", "map", "bag",
        "healing", "standing", "hidden", "warning", "orange", "red", "dive",
    ] {
        set_camera(&camera);
        clear_background(color_u8!(14, 23, 31, 255));
        let at = match name {
            "standing" | "hidden" => ivec2(164, 125),
            "warning" | "orange" | "red" => ivec2(165, 125),
            "damaged" | "broken" | "yard" => ivec2(34, 52),
            "house" => ivec2(34, 46),
            "dive" => ivec2(253, 46),
            "river" => ivec2(224, 84),
            "forest" => ivec2(81, 101),
            _ => ivec2(20, 29),
        };
        let b = g.battle.as_mut().unwrap();
        if name == "house" {
            assert!(lantern_below::view::survival::toggle_editor(b));
            b.set_human_spawn_choice(SpawnChoice::Point(0));
            b.request_human_respawn();
            g.update(1. / 60., Default::default());
        }
        let b = g.battle.as_mut().unwrap();
        let pos = center(at);
        if name == "map" {
            b.marks[0] = Some(center(ivec2(93, 36)));
            atlas::focus(vec2(0.5, 0.5), 1.);
        }

        if name == "editor" {
            assert!(lantern_below::view::survival::toggle_editor(b));
            assert_eq!(b.prep_timer, 120.);
        }
        if name != "deploy" && name != "editor" {
            g.player.pos = pos;
            b.fighters[0].as_mut().unwrap().pos = pos;
            b.time = 96.;
            g.dev_overlay.disable_player_fog = !matches!(name, "warning" | "orange" | "red");
        }
        if name == "map" {
            b.survival.as_mut().unwrap().debug_routes = true;
        }
        if name == "damaged" || name == "broken" {
            for t in [
                ivec2(30, 51),
                ivec2(31, 51),
                ivec2(29, 55),
                ivec2(30, 55),
                ivec2(38, 51),
            ] {
                let hp = b.obstacle_hp(t);
                assert!(hp > 0);
                assert_eq!(
                    b.damage_obstacle(
                        t,
                        if name == "damaged" {
                            u32::from(hp) / 2
                        } else {
                            u32::from(hp)
                        }
                    ),
                    (true, name == "broken")
                );
            }
        }
        if matches!(name, "standing" | "hidden" | "warning" | "orange" | "red") {
            g.player.equip_fresh(weapon::WeaponKind::Carbine);
            g.player.loadout = grenade::Loadout::single_weapon(weapon::WeaponKind::Carbine);

            if name == "warning" {
                g.dev_overlay.disable_player_fog = false;
                b.survival.as_mut().unwrap().posts[0].points = vec![[169, 125]];
                let guard = b.fighters[16].as_mut().unwrap();
                guard.pos = center(ivec2(169, 125));
                guard.facing = -Vec2::X;
                guard.patrol = Default::default();
            }
            for _ in 0..match name {
                "hidden" => 150,
                "warning" => 36,
                "orange" => 76,
                "red" => 98,
                _ => 4,
            } {
                g.update(
                    1. / 60.,
                    game::Controls {
                        charge: matches!(name, "warning" | "orange" | "red"),
                        ..Default::default()
                    },
                );
            }
            let battle = g.battle.as_ref().unwrap();
            assert_eq!(battle.human().unwrap().concealed(), name == "hidden");
            if matches!(name, "warning" | "orange" | "red") {
                assert!(
                    !battle.local_warnings().is_empty(),
                    "{name} pos {:?} guard {:?} alert {}",
                    g.player.pos,
                    battle.fighters[16].as_ref().unwrap().pos,
                    battle.fighters[16].as_ref().unwrap().patrol.alert
                );
            }
        }
        if name == "bag" {
            use inventory::{InvItemKind, Medicine};
            for m in Medicine::ALL {
                g.player.inventory.add_item(InvItemKind::Med(m, 3));
            }
            g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().hp = 35.;
        }
        if name == "healing" {
            let id = g.player.inventory.items[1].id;
            assert!(g.inv_quick_move_container(id));
            for _ in 0..150 {
                g.update(1. / 60., Default::default());
            }
        }
        if name == "dive" {
            g.dev_overlay.disable_player_fog = true;
            for _ in 0..240 {
                g.update(
                    1. / 60.,
                    game::Controls {
                        dive: true,
                        ..Default::default()
                    },
                );
            }
        }
        let v = MapView {
            offset: pos - c,
            rotation: 0.,
            zoom: if matches!(name, "warning" | "orange" | "red") {
                1.4
            } else {
                1.
            },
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
        if name == "bag" {
            let mut bag = inventory_ui::InventoryUi::default();
            bag.open = true;
            bag.update_and_draw(&mut g, &weapons, &gear, settings.language, Vec2::ZERO, true);
        }
        set_default_camera();
        next_frame().await;
        rt.texture
            .get_texture_data()
            .export_png(&format!("{out}/{name}.png"));
    }
}
