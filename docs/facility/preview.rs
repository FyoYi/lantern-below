use lantern_below::{
    arena::*, game::Game, gear_art::GearSprites, hero::HeroArt, localization::Language,
    profile::Profile, view::*, weapon_art::WeaponSprites,
};
use macroquad::prelude::*;
#[macroquad::main("Preview")]
async fn main() {
    let hero = HeroArt::load();
    let weapons = WeaponSprites::load();
    let gear = GearSprites::load();
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    let target = render_target(1440, 810);
    camera.render_target = Some(target.clone());
    let zoom = camera.zoom;
    lantern_below::pixel_text::set_raster_scale(3);
    for (i, name, x, y) in [
        (0, "armory", 0, 0),
        (1, "range", 0, 0),
        (1, "impact", 31, 19),
        (2, "acoustic", 0, 0),
        (3, "arena", 0, 0),
        (4, "lab", 32, 37),
        (4, "blast", 37, 36),
        (1, "map", 0, 0),
        (0, "terminal", 0, 0),
        (1, "rail", 36, 15),
        (1, "lane", 24, 33),
        (0, "window", 16, 4),
        (3, "cover", 11, 36),
        (0, "shell", 3, 2),
        (1, "distance", 24, 24),
        (1, "longshot", 24, 15),
    ] {
        let p = Profile::factory();
        let mut g = Game::with_tuning(Map::Training, p.tuning, p.targets, p.weapons);
        g.teleport(i);
        if x != 0 {
            g.player.pos = vec2(x as f32 + 0.5, y as f32 + 0.5) * 32.;
        }
        if name == "cover" {
            g.exercise_action(3);
        }
        if name == "map" {
            g.exercise_action(6);
        }
        g.player.aim = if i == 3 { Vec2::Y } else { -Vec2::Y };
        for _ in 0..5 {
            g.advance_frame(1. / 60., Default::default(), |_| {});
        }
        if name == "impact" {
            let target = vec2(976., 548.);
            g.update(
                1. / 60.,
                lantern_below::game::Controls {
                    attack: true,
                    attack_pressed: true,
                    aim_at: Some(lantern_below::game::AimTarget::World(target)),
                    ..Default::default()
                },
            );
            for _ in 0..6 {
                g.update(1. / 60., Default::default());
            }
        }
        if name == "longshot" {
            let target = vec2(784., 68.);
            g.update(
                1. / 60.,
                lantern_below::game::Controls {
                    attack: true,
                    attack_pressed: true,
                    aim_at: Some(lantern_below::game::AimTarget::World(target)),
                    ..Default::default()
                },
            );
            for _ in 0..24 {
                g.update(1. / 60., Default::default());
            }
        }
        let view = MapView::follow(g.map, g.player.pos).pixel_aligned();
        draw_match(
            &mut camera,
            zoom,
            vec2(240., 135.),
            &hero,
            &gear,
            &mut fog,
            &g,
            &weapons,
            false,
            (
                (!matches!(name, "map" | "terminal")).then_some(vec2(206., 96.)),
                vec2(12., 12.),
            ),
            view,
            Language::SimplifiedChinese,
            (matches!(name, "map" | "terminal"), &Default::default()),
            &Default::default(),
            (false, 0.),
            &mut cache,
            Default::default(),
        );
        set_default_camera();
        target
            .texture
            .get_texture_data()
            .export_png(&format!("docs/facility/{name}.png"));
    }
}
