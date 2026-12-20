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
        "deploy",
        "editor",
        "house",
        "archive",
        "tavern",
        "clinic",
        "warehouse",
        "yard",
        "street",
        "quay",
        "river",
        "snow",
        "bay",
        "patrol",
        "threshold",
        "watch",
        "map",
        "jump",
        "dive",
        "bench",
        "drowned",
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
                "house" | "archive" | "tavern" | "clinic" | "warehouse" => {
                    let k = ["house", "archive", "tavern", "clinic", "warehouse"]
                        .iter()
                        .position(|&s| s == name)
                        .unwrap();
                    let (x, y, w, h) = editor::delta::map().homes[k];
                    ivec2(x + w / 2, y + (h / 2).min(3))
                }
                "yard" => ivec2(58, 183),
                "street" => ivec2(328, 118),
                "quay" => ivec2(205, 355),
                "bay" => ivec2(204, 357),
                "snow" => ivec2(49, 44),
                "patrol" | "threshold" => ivec2(31, 43),
                "watch" => ivec2(31, 45),
                "dive" | "drowned" => ivec2(253, 46),
                "bench" => ivec2(33, 47),
                "editor" => ivec2(33, 47),
                "jump" => ivec2(220, 84),
                "lamp" => ivec2(34, 34),
                "river" => ivec2(253, 46),
                "forest" => ivec2(35, 11),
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
                g.dev_overlay.disable_player_fog = name != "bench";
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
            if name == "dive" || name == "drowned" {
                for _ in 0..if name == "dive" { 360 } else { 1100 } {
                    g.update(
                        1. / 60.,
                        game::Controls {
                            dive: true,
                            ..Default::default()
                        },
                    );
                }
            }
            if name == "drowned" {
                assert_eq!(
                    g.battle.as_ref().unwrap().stats[0].environment.unwrap().0,
                    editor::combat::KillCause::Drowning
                );
            }
            if matches!(name, "patrol" | "threshold") {
                let b = g.battle.as_mut().unwrap();
                b.survival.as_mut().unwrap().posts[0].points = vec![[31, 41], [31, 46]];
                let f = b.fighters[16].as_mut().unwrap();
                f.pos = center(ivec2(31, 41));
                f.patrol = Default::default();
                g.player.pos = center(ivec2(49, 45));
                for _ in 0..180 {
                    g.update(1. / 60., Default::default());
                    let b = g.battle.as_ref().unwrap();
                    if name == "patrol" || !b.board.wall(at) {
                        break;
                    }
                }
                assert_eq!(g.battle.as_ref().unwrap().board.wall(at), name == "patrol");
            }
            if name == "watch" {
                let b = g.battle.as_mut().unwrap();
                b.survival.as_mut().unwrap().posts[0].points = vec![[32, 45]];
                let f = b.fighters[16].as_mut().unwrap();
                f.pos = center(ivec2(35, 45));
                f.facing = -Vec2::X;
                f.patrol = Default::default();
                for _ in 0..100 {
                    g.update(1. / 60., Default::default());
                }
            }
            if name == "watch" {
                assert!(
                    g.battle.as_ref().unwrap().fighters[16]
                        .as_ref()
                        .unwrap()
                        .patrol
                        .alert
                        > 0
                );
            }
            let v = MapView {
                offset: pos - c,
                rotation: 0.,
                zoom: 1.,
            };
            let start = std::time::Instant::now();
            for _ in 0..if name == "bench" { 180 } else { 1 } {
                if name == "bench" {
                    set_camera(&camera);
                    clear_background(BLACK);
                    g.update(1. / 60., Default::default());
                }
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
                if name == "bench" {
                    set_default_camera();
                    next_frame().await;
                }
            }
            if name == "bench" {
                std::fs::write(
                    format!("{out}/fps.txt"),
                    format!(
                        "180 frames in {:?}, fps {}",
                        start.elapsed(),
                        180. / start.elapsed().as_secs_f32()
                    ),
                )
                .unwrap();
            }
        }
        set_default_camera();
        next_frame().await;
        rt.texture
            .get_texture_data()
            .export_png(&format!("{out}/{name}.png"));
    }
}
