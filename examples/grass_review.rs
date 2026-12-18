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
    s.slots[1] = s.slots[0];
    let mut g = Game::with_tuning(Map::Skirmish(s), p.tuning, p.targets, p.weapons.clone());
    let b = g.battle.as_mut().unwrap();
    b.enable_server_authoritative();
    for i in 0..2 {
        b.set_slot_spawn_choice(i, SpawnChoice::Point(i));
        b.request_slot_respawn(i);
    }
    g.update_step(1. / 60., Default::default(), false, false);
    for (prefix, tile) in [("", ivec2(92, 31)), ("tall-", ivec2(158, 30))] {
        let b = g.battle.as_mut().unwrap();
        let pos = center(tile);
        for i in 0..2 {
            let f = b.fighters[i].as_mut().unwrap();
            f.pos = pos + Vec2::X * (i as f32 * 96. - 64.);
            f.previous = f.pos;
            f.facing = Vec2::X;
        }
        g.player.pos = pos - Vec2::X * 64.;
        g.player.aim = Vec2::X;
        g.player.weapon = None;
        g.player.loadout = b.fighters[0].as_ref().unwrap().loadout;
        for (name, ticks, team) in [
            ("enemy-hidden", 121, false),
            ("ally-hidden", 0, true),
            ("enemy-turn", 1, false),
            ("enemy-119", 119, false),
            ("enemy-120", 1, false),
        ] {
            g.battle.as_mut().unwrap().rules.teams[1] = if team { 0 } else { 1 };
            for _ in 0..ticks {
                let b = g.battle.as_mut().unwrap();
                b.set_slot_input(
                    1,
                    authority::net_input_to_seat(net::protocol::NetInput {
                        aim_x: if name == "enemy-hidden" { 1. } else { -1. },
                        ..Default::default()
                    }),
                );
                g.update_step(1. / 60., Default::default(), false, false);
            }
            g.refresh_fog();
            let b = g.battle.as_ref().unwrap();
            assert_eq!(
                b.hidden_from(0, 1),
                matches!(name, "enemy-hidden" | "enemy-120")
            );
            set_camera(&camera);
            clear_background(color_u8!(14, 23, 31, 255));
            {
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
                    (false, &settings.keybinds),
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
                .export_png(&format!("{out}/{prefix}{name}.png"));
        }
    }
}
