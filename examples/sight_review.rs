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
    let mut g = Game::with_tuning(Map::Skirmish(s), p.tuning, p.targets, p.weapons.clone());
    let b = g.battle.as_mut().unwrap();
    b.set_human_spawn_choice(SpawnChoice::Point(0));
    b.request_human_respawn();
    g.update(1. / 60., Default::default());
    let pos = center(ivec2(75, 132));
    for y in 127..138 {
        for x in 66..86 {
            g.battle
                .as_mut()
                .unwrap()
                .board
                .set_cell(ivec2(x, y), CellKind::Floor);
        }
    }
    g.player.pos = pos;
    g.player.aim = Vec2::X;
    g.player.loadout = grenade::Loadout::single_weapon(weapon::WeaponKind::Carbine);
    g.player.equip_fresh(weapon::WeaponKind::Carbine);
    use gun_settings::Field;
    for field in [
        Field::Offset,
        Field::MuzzleSpread,
        Field::AirSpread,
        Field::IdleMax,
        Field::IdleMin,
    ] {
        g.player.carbine.settings.set(field, 0.);
    }
    g.dev_overlay.disable_player_fog = true;
    let target = pos + vec2(104., -10.);
    for i in 0..54 {
        g.update(
            1. / 60.,
            game::Controls {
                attack: i == 40,
                attack_pressed: i == 40,
                aim_at: Some(game::AimTarget::Pointer(target)),
                ..Default::default()
            },
        );
        if i < 44 {
            continue;
        }
        let name = format!("sight-{i}");
        set_camera(&camera);
        clear_background(BLACK);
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
                (Some(v.screen_at(target)), v.screen_at(target)),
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
            .export_png(&format!("{out}/{name}.png"));
    }
}
