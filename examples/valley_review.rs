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
#[macroquad::main("Valley review")]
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
    let rt = render_target(1440, 810);
    camera.render_target = Some(rt.clone());
    pixel_text::set_raster_scale(3);
    let p = profile::Profile::legacy();
    let Map::Skirmish(mut s) = survival::solo() else {
        unreachable!()
    };
    s.seed = 137;
    let mut g = Game::with_tuning(Map::Skirmish(s), p.tuning, p.targets, p.weapons.clone());
    let mut menu = MenuSystem::new();
    for name in [
        "main", "solo", "multi", "deploy", "house", "closed", "river", "forest", "lamp", "storm",
        "wait", "shrink", "break", "sill", "map", "jump",
    ] {
        set_camera(&camera);
        clear_background(color_u8!(14, 23, 31, 255));
        if matches!(name, "main" | "multi" | "solo") {
            if name == "solo" {
                menu.stack.push(MenuPage::Solo);
            }
            if name == "multi" {
                menu.stack.push(MenuPage::Multiplayer);
            }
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
            let at = match name {
                "jump" => ivec2(22, 30),
                "lamp" => ivec2(34, 34),
                "river" => ivec2(164, 30),
                "forest" => ivec2(35, 11),
                _ => ivec2(20, 29),
            };
            let b = g.battle.as_mut().unwrap();
            if name == "house" {
                b.set_human_spawn_choice(SpawnChoice::Point(0));
                b.request_human_respawn();
                g.update(1. / 60., Default::default());
            }
            let b = g.battle.as_mut().unwrap();
            let pos = center(at);
            if name == "house" {
                b.board.set_cell(ivec2(20, 28), CellKind::Floor);
            } else {
                b.board.set_cell(ivec2(20, 28), CellKind::StoneHigh);
            }
            if name == "map" {
                b.marks[0] = Some(center(ivec2(93, 36)));
                atlas::focus(vec2(0.35, 0.18), 4.);
            }

            if name != "deploy" {
                g.player.pos = pos;
                b.fighters[0].as_mut().unwrap().pos = pos;
                b.time = 96.;
                g.dev_overlay.disable_player_fog = true;
            }
            if name == "wait" {
                b.time = 45.;
            }
            if name == "shrink" {
                b.time = 109.;
            }
            if name == "break" || name == "sill" {
                b.shatter(ivec2(22, 28), 95.91);
                if name == "sill" {
                    b.time = 97.;
                }
            }
            if name == "storm" {
                b.time = 280.;
            }
            if name == "jump" {
                g.player.equip_fresh(weapon::WeaponKind::Carbine);
                g.player.aim = -Vec2::Y;
                g.player.loadout = grenade::Loadout::single_weapon(weapon::WeaponKind::Carbine);
                for i in 0..9 {
                    g.update(
                        1. / 60.,
                        game::Controls {
                            jump: i == 0,
                            attack: i == 7,
                            attack_pressed: i == 7,
                            aim_at: Some(game::AimTarget::Direction(-Vec2::Y)),
                            ..Default::default()
                        },
                    );
                }
            }
            let v = MapView {
                offset: pos - c,
                rotation: 0.,
                zoom: 1.,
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
