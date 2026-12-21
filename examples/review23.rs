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
    let hydrogen = std::env::var_os("LANTERN_HYDROGEN").is_some();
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
        if hydrogen && scale == 2 {
            break;
        }
        let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
        let z = camera.zoom;
        let center_camera = camera.target;
        let raster = if std::env::var_os("LANTERN_REVIEW_HD").is_some() {
            3
        } else {
            scale
        };
        let rt = render_target(480 * raster, 270 * raster);
        camera.render_target = Some(rt.clone());
        pixel_text::set_raster_scale(raster);
        settings.language = if scale == 3 {
            localization::Language::SimplifiedChinese
        } else {
            localization::Language::English
        };
        if hydrogen {
            let skin = hero::HeroSkin::GeminiSmall;
            for left in [false, true] {
                set_camera(&camera);
                clear_background(color_u8!(82, 152, 131, 255));
                for (row, count) in [6, 8, 6, 3, 4].into_iter().enumerate() {
                    for col in 0..count {
                        hero.draw_frame_skin(
                            skin,
                            row as u8,
                            col,
                            vec2(
                                if left { 15. } else { 25. } + col as f32 * 42.,
                                40. + row as f32 * 42.,
                            ),
                            left,
                            WHITE,
                        );
                    }
                }
                set_default_camera();
                next_frame().await;
                rt.texture
                    .get_texture_data()
                    .export_png(&format!("{out}/frames-{left}.png"));
            }
            let mut anim = hero::HeroAnimation::default();
            set_camera(&camera);
            clear_background(color_u8!(70, 106, 123, 255));
            for (i, (dt, moving, run)) in [
                (0.1, false, false),
                (1.59, false, false),
                (0.09, false, false),
                (0.06, true, false),
                (0.2, true, false),
                (0.1, true, true),
                (0.12, true, true),
                (0.08, false, false),
                (0.3, false, false),
            ]
            .into_iter()
            .enumerate()
            {
                anim.advance(dt, moving, run, false);
                assert_eq!(anim.blink(), i == 1);
                let x = 27. + 52. * i as f32;
                hero.stage(skin, &anim, vec2(x, 58.), 1.4);
                for left in [false, true] {
                    let feet = vec2(x, if left { 156. } else { 108. });
                    hero.draw_skin(skin, &anim, feet, left, WHITE);
                    let armed_feet = feet + vec2(0., 96.);
                    hero.draw_skin(skin, &anim, armed_feet, left, WHITE);
                    let kind = weapon::WeaponKind::Carbine;
                    let aim = if left { -Vec2::X } else { Vec2::X };
                    weapons.draw(
                        kind,
                        armed_feet - Vec2::Y * weapon::GRIP_HEIGHT + skin.grip_offset(left),
                        kind.pose(aim, left, &Default::default(), 0.),
                        left,
                        WHITE,
                    );
                }
            }
            set_default_camera();
            next_frame().await;
            rt.texture
                .get_texture_data()
                .export_png(&format!("{out}/switch.png"));
        }
        for name in [
            "valley",
            "valley-motion",
            "kiln",
            "base",
            "character",
            "run",
            "armed",
            "armed1",
            "armed2",
            "armed3",
            "armed4",
            "multi",
            "modes",
            "hover-mid",
            "hover-kiln",
            "hover-base",
            "settings-display",
            "settings-language",
            "settings-keys",
            "settings-gameplay",
            "guide-rules",
            "pause-guide",
            "pause-settings",
            "blade",
            "browser",
            "browser-empty",
            "browser-full",
            "lan-empty",
            "lan-full",
            "lan",
            "room",
            "room-motion",
            "drawer",
            "drawer-end",
            "rules",
            "store",
            "local",
            "zone",
            "groups",
            "members",
            "routes",
            "codex",
            "codex-long",
            "codex-short",
            "codex-popup",
            "codex-kit",
            "codex-clear",
            "codex-detail",
            "codex-disabled",
            "codex-blade",
            "settings",
            "guide",
            "stats",
            "maps",
            "deploy",
            "report",
            "medical",
            "throw",
        ] {
            if hydrogen
                && !matches!(
                    name,
                    "character"
                        | "run"
                        | "armed"
                        | "valley"
                        | "zone"
                        | "room"
                        | "room-motion"
                        | "drawer"
                        | "report"
                        | "valley-motion"
                )
            {
                continue;
            }
            if std::env::var_os("LANTERN_UI_ONLY").is_some()
                && matches!(name, "deploy" | "report" | "medical" | "throw")
            {
                continue;
            }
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
            if hydrogen {
                m.skin = hero::HeroSkin::GeminiSmall;
            }
            m.nick = "River".into();
            m.profile_name = "Valley".into();
            match name {
                "lan" | "lan-full" | "lan-empty" | "browser-full" | "browser-empty" | "browser"
                | "room" | "room-motion" | "drawer" | "drawer-end" | "rules" => {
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
                        d.member = if hydrogen { 2 } else { 1 };
                        if name == "groups" {
                            d.posts[0].points.swap(1, 2);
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
                    assert_eq!(guards::valid_plan(&d.posts), name != "groups");
                    d.focus();
                    d.draw(Vec2::ZERO, settings.language);
                }
                "deploy" | "report" | "medical" | "throw" => {
                    let mut cfg = guards::Member::default();
                    if hydrogen {
                        cfg.skin = 2;
                    }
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
                        if hydrogen {
                            for i in 16..19 {
                                assert_eq!(b.slot_skins[i], hero::HeroSkin::GeminiSmall);
                                b.fighters[i].as_mut().unwrap().facing =
                                    if i == 17 { -Vec2::X } else { Vec2::X };
                            }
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
                    if name == "blade" {
                        m.character = true;
                        m.weapon = weapon::WeaponKind::Dagger as usize;
                    }
                    if name.starts_with("armed") && !hydrogen {
                        m.character = true;
                        m.skin = hero::HeroSkin::ALL[name[5..].parse().unwrap_or(0)];
                    }
                    if m.character {
                        m.stack.push(MenuPage::Character);
                    }
                    m.pose = match name {
                        "run" => 1,
                        _ if name.starts_with("armed") || name == "blade" => 2,
                        _ => 0,
                    };
                    m.multi = name == "multi";
                    if name.starts_with("pause-") {
                        m.stack.replace(MenuPage::Pause(PauseContext {
                            online: false,
                            is_skirmish: false,
                        }));
                    }
                    m.settings_state.tab = match name {
                        "settings-display" => SettingsTab::Display,
                        "settings-keys" => SettingsTab::Keybinds,
                        "settings-language" => SettingsTab::Language,
                        "settings-gameplay" => SettingsTab::Gameplay,
                        _ => SettingsTab::Audio,
                    };
                    if name == "guide-rules" {
                        m.guide.tab = 1;
                    }
                    let mut profiles = p.weapons.clone();
                    match name {
                        "codex-long" => m.codex.selected = weapon::WeaponKind::Rifle,
                        "codex-short" => m.codex.selected = weapon::WeaponKind::Pistol,
                        "codex-blade" => m.codex.selected = weapon::WeaponKind::Dagger,
                        "codex-disabled" => {
                            for slot in attachments::AttachmentSlot::ALL {
                                profiles.select_parts(m.codex.selected, slot, 0);
                            }
                        }
                        "codex-popup" | "codex-kit" | "codex-clear" | "codex-detail" => {
                            m.codex.review_case(name, &profiles)
                        }
                        _ => {}
                    }
                    let page = match name {
                        _ if name.starts_with("codex-") => MenuPage::Codex,
                        "guide-rules" | "pause-guide" => MenuPage::Guide,
                        "pause-settings" => MenuPage::Settings,
                        _ if name.starts_with("settings-") => MenuPage::Settings,
                        _ if name.starts_with("hover-") => MenuPage::Solo,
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
                    let pointer = match name {
                        "hover-mid" | "hover-kiln" => vec2(73., 104.),
                        "hover-base" => vec2(73., 141.),
                        _ => Vec2::ZERO,
                    };
                    let steps = if name == "hover-mid" {
                        2
                    } else if name.starts_with("hover-") {
                        3
                    } else {
                        1
                    };
                    for i in 0..steps {
                        backdrop::stage(&mut m, &hero, &weapons, if i == 0 { t } else { 0.11 }, t);
                        m.draw_and_update(
                            FrameMenuContext {
                                dt: 1.,
                                pointer,
                                esc_allowed: true,
                                weapons: &weapons,
                                gear: &gear,
                                tuning: &p.tuning,
                                profiles: &profiles,
                                stats: Default::default(),
                            },
                            &mut settings,
                        );
                    }
                    if steps > 1 {
                        assert_eq!(m.selection, 0);
                        assert_eq!(
                            m.preview_mode(),
                            Some(if name == "hover-base" { 2 } else { 1 })
                        );
                    }
                }
            }
            set_default_camera();
            next_frame().await;
            rt.texture
                .get_texture_data()
                .export_png(&format!("{out}/{name}-{scale}.png"));
        }
    }
    if std::env::var_os("LANTERN_REVIEW_GLYPHS").is_some() {
        // Retire several pages and check that a previously cached label still renders.
        let rt = render_target(960, 540);
        let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
        camera.render_target = Some(rt.clone());
        let mut reference = None;
        for i in 0..=65 {
            set_camera(&camera);
            clear_background(BLACK);
            if i == 0 || i == 65 {
                pixel_text::label("雾汀河谷 123 abc · 站台", 12., 15., 1., WHITE);
            } else {
                let first = 0x4e00 + (i - 1) * 64;
                for row in 0..4 {
                    let line: String = (0..16)
                        .filter_map(|n| char::from_u32(first + row * 16 + n))
                        .collect();
                    pixel_text::label(&line, 5., 22. * row as f32, 1., WHITE);
                }
            }
            set_default_camera();
            next_frame().await;
            if i == 0 || i == 65 {
                let image = rt.texture.get_texture_data();
                assert!(image.bytes.chunks_exact(4).filter(|p| p[0] > 128).count() > 200);
                if let Some(before) = reference.as_ref() {
                    let delta = image
                        .bytes
                        .iter()
                        .zip(before)
                        .map(|(a, b): (&u8, &u8)| a.abs_diff(*b))
                        .max()
                        .unwrap();
                    println!("4096 distinct CJK characters, reference max channel delta {delta}");
                    assert!(delta <= 2);
                }
                reference = Some(image.bytes);
            }
        }
    }
}
