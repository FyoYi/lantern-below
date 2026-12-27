use lantern_below::{menu::config::*, view::*, *};
use macroquad::prelude::*;
#[macroquad::main("Lantern review 24")]
async fn main() {
    let out = std::env::args().nth(1).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let log = format!("{out}/errors.log");
    std::panic::set_hook(Box::new(move |e| {
        let _ = std::fs::write(&log, e.to_string());
    }));
    let hero = hero::HeroArt::load();
    let gear = gear_art::GearSprites::load();
    let weapons = weapon_art::WeaponSprites::load();
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let settings = AppSettings::default();
    let lang = localization::Language::SimplifiedChinese;

    let p = profile::Profile::legacy();
    let mut g = game::Game::with_tuning(arena::Map::Training, p.tuning, p.targets, p.weapons);
    g.dev_overlay.disable_player_fog = true;
    let wood = std::env::args().nth(2).as_deref() == Some("wood");
    let mut measurements = String::from("stage,tick,active,farthest_px\n");
    let mut elapsed = 0;
    if wood {
        // Reproduce the corridor fixture from the fire test with native valley materials.
        let board = editor::board::Board::blank_with_side(384);
        if let arena::Map::Skirmish(ref mut setup) = g.map {
            setup.board = board;
        }
        let battle = g.battle.as_mut().unwrap();
        battle.board = board;
        battle.facility = None;
        g.player.pos = editor::board::center(ivec2(275, 23)) - Vec2::splat(8.) - vec2(65., 70.);
    }
    let pos = g.player.pos;
    g.player.aim = Vec2::X;
    g.player.facing_left = false;
    g.player.loadout = grenade::Loadout::single_weapon(weapon::WeaponKind::Carbine);
    g.player.apply_active_slot(true);
    for part in [
        attachments::AttachmentKind::Laser,
        attachments::AttachmentKind::Suppressor,
    ] {
        g.inv_install_attachment(g.player.loadout.active, part)
            .unwrap();
    }
    let map = g.live_map();
    let world = &mut g.battle.as_mut().unwrap().grenades;
    world.detonate_immediate(
        grenade::GrenadeKind::Incendiary,
        pos + vec2(65., 70.),
        None,
        map,
    );
    for (name, ticks) in [("start", 0), ("spread", 80), ("fade", 314), ("late", 40)] {
        elapsed += ticks;
        let world = &mut g.battle.as_mut().unwrap().grenades;
        for _ in 0..ticks {
            world.step(map, 1. / 60.);
        }
        let count = world
            .fires
            .iter()
            .flat_map(|f| &f.patches)
            .filter(|p| p.active)
            .count();
        let far = world
            .fires
            .iter()
            .flat_map(|f| &f.patches)
            .filter(|p| p.active)
            .map(|p| p.pos.distance(pos + vec2(65., 70.)))
            .fold(0f32, f32::max);
        measurements.push_str(&format!("{name},{elapsed},{count},{far:.3}\n"));
        std::fs::write(format!("{out}/trace.csv"), &measurements).unwrap();
        let scale = 3;
        let (w, h) = (480, 270);
        let rt = render_target(w * scale, h * scale);
        let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., w as f32, h as f32));
        camera.render_target = Some(rt.clone());
        pixel_text::set_raster_scale(scale);
        set_camera(&camera);
        clear_background(color_u8!(79, 104, 75, 255));
        let z = camera.zoom;
        let cc = camera.target;
        let v = arena::MapView {
            offset: pos - cc + if wood { vec2(65., 70.) } else { Vec2::ZERO },
            rotation: 0.,
            zoom: 1.,
        };
        draw_match(
            &mut camera,
            z,
            cc,
            &hero,
            &gear,
            &mut fog,
            &g,
            &weapons,
            false,
            (None, Vec2::ZERO),
            v,
            lang,
            (false, &settings.keybinds),
            &Default::default(),
            (false, 1.),
            &mut cache,
            Default::default(),
        );
        set_default_camera();
        next_frame().await;
        rt.texture
            .get_texture_data()
            .export_png(&format!("{out}/{name}.png"));
    }
}
