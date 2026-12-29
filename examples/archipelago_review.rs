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
    let rt = render_target(1440, 810);
    camera.render_target = Some(rt.clone());
    pixel_text::set_raster_scale(3);
    let p = profile::Profile::legacy();
    let Map::Skirmish(mut s) = survival::solo_on(editor::ruins::Ruin::Archipelago) else {
        unreachable!()
    };
    s.seed = 137;
    let mut g = Game::with_tuning(Map::Skirmish(s), p.tuning, p.targets, p.weapons.clone());
    let mut menu = MenuSystem::new();
    settings.language = localization::Language::SimplifiedChinese;
    let mut audio = audio::GameAudio::load().await;
    for name in [
        "solo-valley",
        "solo-islands",
        "room-valley",
        "room-islands",
        "room-rules",
        "deploy",
        "village",
        "map",
        "shore",
        "north",
    ] {
        set_camera(&camera);
        clear_background(color_u8!(14, 23, 31, 255));
        if name.starts_with("room") {
            online::review(
                if name == "room-islands" {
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
            menu.islands = name == "solo-islands";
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
            let at = match name {
                "north" => ivec2(186, 60),
                "shore" => ivec2(286, 177),
                _ => ivec2(264, 183),
            };
            if name == "village" {
                let b = g.battle.as_mut().unwrap();
                b.set_human_spawn_choice(SpawnChoice::Point(0));
                b.request_human_respawn();
                g.update(1. / 60., Default::default());
            }
            let b = g.battle.as_mut().unwrap();
            let pos = center(at);
            g.player.pos = pos;
            b.fighters[0].as_mut().unwrap().pos = pos;
            b.time = 96.;
            g.dev_overlay.disable_player_fog = true;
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
