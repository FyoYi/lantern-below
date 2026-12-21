use lantern_below::{
    editor::{
        board::*,
        combat::{guards, survival},
    },
    menu::{config::*, *},
    view::*,
    *,
};
use macroquad::prelude::*;
#[macroquad::main("Lantern review 23")]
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
    let mut audio = audio::GameAudio::load().await;
    audio.apply_settings(0, 0, true);
    let mut p = profile::Profile::legacy();
    p.guards = guards::defaults(&editor::delta::map().board, 71);
    profile::set_local(p.guards.clone());
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let mut settings = AppSettings::default();
    for scale in [3, 2] {
        let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
        let z = camera.zoom;
        let center_camera = camera.target;
        let rt = render_target(480 * scale, 270 * scale);
        camera.render_target = Some(rt.clone());
        pixel_text::set_raster_scale(scale);
        settings.language = if scale == 3 {
            localization::Language::SimplifiedChinese
        } else {
            localization::Language::English
        };
        for name in [
            "valley",
            "valley-motion",
            "kiln",
            "base",
            "character",
            "run",
            "armed",
            "multi",
            "modes",
            "browser",
            "lan",
            "room",
            "room-motion",
            "drawer",
            "rules",
            "store",
            "local",
            "zone",
            "groups",
            "members",
            "routes",
            "codex",
            "settings",
            "guide",
            "stats",
            "maps",
            "deploy",
            "report",
            "medical",
            "throw",
        ] {
            camera.target = center_camera;
            camera.zoom = z;
            set_camera(&camera);
            clear_background(BLACK);
            let t = if name.ends_with("motion") {
                1.69
            } else if name == "run" {
                0.43
            } else {
                0.1
            };
            let mut m = MenuSystem::new();
            m.nick = "River".into();
            m.profile_name = "Valley".into();
            match name {
                "lan" | "browser" | "room" | "room-motion" | "drawer" | "rules" => {
                    online::review(name, &p, &hero, &mut audio, t, settings.language)
                }
                "store" | "local" => hub::review(&p, name == "local", settings.language),
                "zone" | "routes" | "groups" | "members" => {
                    let mut d = guard_editor::Draft::new();
                    d.group = if name != "routes" {
                        0
                    } else {
                        d.posts.iter().position(|a| !a.zone).unwrap()
                    };
                    if name != "routes" {
                        let q = &mut d.posts[0];
                        q.name = settings.language.text("Pine Camp", "松塔营地").into();
                        let [x, y] = q.points[0];
                        q.points = vec![
                            [x, y],
                            [x + 19, y],
                            [x + 19, y + 21],
                            [x + 11, y + 13],
                            [x, y + 21],
                        ];
                        q.count = 4;
                        q.members = vec![Default::default(); 4];
                        for (i, m) in q.members.iter_mut().enumerate() {
                            m.skin = i as u8;
                            m.hp = 100 + 15 * i as u16;
                        }
                        d.member = 1;
                        if matches!(name, "groups" | "members") {
                            d.list = Some(name == "members");
                        }
                    }
                    if name == "routes" {
                        let mut second = d.posts[d.group].clone();
                        for offset in 6..30 {
                            second.points = d.posts[d.group]
                                .points
                                .iter()
                                .map(|p| [p[0], p[1] + offset])
                                .collect();
                            if second.valid(&editor::delta::map().board) {
                                d.posts.push(second);
                                break;
                            }
                        }
                    }
                    if name == "routes" {
                        let q = &mut d.posts[d.group];
                        q.spread = true;
                        q.count = 3;
                        q.members = vec![Default::default(); 3];
                    }
                    assert!(guards::valid_plan(&d.posts));
                    d.focus();
                    d.draw(Vec2::ZERO, settings.language);
                }
                "deploy" | "report" | "medical" | "throw" => {
                    let mut cfg = guards::Member::default();
                    cfg.meds = [3, 2, 1];
                    cfg.throws = if name == "medical" { [0; 3] } else { [2, 2, 1] };
                    profile::set_local(vec![guards::Post {
                        name: String::new(),
                        zone: false,
                        spread: false,
                        cycle: false,
                        radius: 5,
                        count: 3,
                        members: vec![cfg; 3],
                        points: vec![[38, 12], [45, 12], [43, 17]],
                    }]);
                    let mut game = game::Game::with_tuning(
                        survival::solo(),
                        p.tuning,
                        p.targets,
                        p.weapons.clone(),
                    );
                    let b = game.battle.as_mut().unwrap();
                    let pos = center(ivec2(38, 12));
                    game.dev_overlay.disable_player_fog = true;
                    if name != "deploy" {
                        b.update_step(None, 21., true);
                        let human = pos + vec2(162., 0.);
                        game.player.pos = human;
                        b.fighters[0].as_mut().unwrap().pos = human;
                        for i in 0..3 {
                            let f = b.fighters[16 + i].as_mut().unwrap();
                            f.pos = pos + vec2(i as f32 * 38., i as f32 * 30.);
                            f.facing = Vec2::X;
                        }
                        b.player_hit(16, 8000, armor::DamageSource::Bullet);
                        b.update_step(Some((human, 0., -Vec2::X)), 1. / 60., true);
                        if name != "report" {
                            b.fighters[0].as_mut().unwrap().diving = true;
                            for _ in 0..if name == "medical" { 55 } else { 10 } {
                                b.update_step(Some((human, 0., -Vec2::X)), 1. / 60., true);
                            }
                        }
                    }
                    if name == "medical" {
                        assert!(
                            b.fighters[16]
                                .as_ref()
                                .unwrap()
                                .inventory
                                .treatment
                                .using
                                .is_some()
                        );
                    }
                    if name == "report" {
                        assert!(b.fighters[16].as_ref().unwrap().patrol.radio > 0.);
                    }
                    if name == "throw" {
                        assert!(!b.grenades.active.is_empty() || !b.grenades.smokes.is_empty());
                    }
                    let v = arena::MapView {
                        offset: pos + vec2(51., 0.) - center_camera,
                        rotation: 0.,
                        zoom: 1.,
                    };
                    draw_match(
                        &mut camera,
                        z,
                        center_camera,
                        &hero,
                        &gear,
                        &mut fog,
                        &game,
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
                    profile::set_local(p.guards.clone());
                }
                _ => {
                    m.selection = match name {
                        "kiln" => 1,
                        "base" => 2,
                        _ => 0,
                    };
                    m.character = matches!(name, "character" | "run" | "armed");
                    if m.character {
                        m.stack.push(MenuPage::Character);
                    }
                    m.pose = match name {
                        "run" => 1,
                        "armed" => 2,
                        _ => 0,
                    };
                    m.multi = name == "multi";
                    let page = match name {
                        "modes" => MenuPage::Solo,
                        "codex" => MenuPage::Codex,
                        "settings" => MenuPage::Settings,
                        "guide" => MenuPage::Guide,
                        "stats" => MenuPage::Stats,
                        "maps" => MenuPage::Deployments,
                        _ => MenuPage::MainMenu,
                    };
                    if page != MenuPage::MainMenu {
                        m.stack.push(page);
                    }
                    backdrop::stage(&mut m, &hero, &weapons, t, t);
                    m.draw_and_update(
                        FrameMenuContext {
                            dt: 1.,
                            pointer: Vec2::ZERO,
                            esc_allowed: true,
                            weapons: &weapons,
                            gear: &gear,
                            tuning: &p.tuning,
                            profiles: &p.weapons,
                            stats: Default::default(),
                        },
                        &mut settings,
                    );
                }
            }
            set_default_camera();
            next_frame().await;
            rt.texture
                .get_texture_data()
                .export_png(&format!("{out}/{name}-{scale}.png"));
        }
    }
}
