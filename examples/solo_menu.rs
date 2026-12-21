// Exercise Macroquad's real event queue. Run on the private review desktop.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
use macroquad::prelude::*;
#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn PostMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> i32;

}

#[cfg(windows)]
#[macroquad::main("Lantern solo menu validation")]
async fn main() {
    use lantern_below::{
        menu::{config::*, *},
        *,
    };
    let out = std::env::args().nth(1).unwrap();
    let log = format!("{out}/errors.log");
    std::panic::set_hook(Box::new(move |e| {
        let _ = std::fs::write(&log, e.to_string());
    }));
    let gear = gear_art::GearSprites::load();
    let weapons = weapon_art::WeaponSprites::load();
    let mut settings = AppSettings::default();
    let mut menu = MenuSystem::new();
    let p = profile::Profile::legacy();
    let rt = render_target(1440, 810);
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    camera.render_target = Some(rt.clone());
    pixel_text::set_raster_scale(3);
    request_new_screen_size(1440., 810.);
    next_frame().await;
    let title: Vec<u16> = "Lantern solo menu validation"
        .encode_utf16()
        .chain([0])
        .collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    assert_eq!(pid, std::process::id());
    let post = |msg, w, l| assert_ne!(unsafe { PostMessageW(hwnd, msg, w, l) }, 0);

    let mut game = None;
    for (step, x, y) in [
        ("main", 0, 0),
        ("multiplayer", 98, 169),
        ("single", 40, 169),
        ("characters", 164, 15),
        ("gemini", 418, 124),
        ("nickname", 389, 71),
        ("typed", 0, 0),
        ("character-back", 130, 15),
        ("solo", 70, 201),
        ("hover-kiln", 70, 105),
        ("kiln", 70, 105),
        ("reopen1", 70, 202),
        ("training", 70, 139),
        ("reopen2", 70, 202),
        ("delta", 70, 68),
        ("start", 72, 239),
        ("back", 86, 112),
        ("pause", 0, 0),
        ("leave", 240, 177),
        ("confirm", 175, 173),
        ("returned", 0, 0),
    ] {
        let scale = (screen_width() / 480.).min(screen_height() / 270.);
        let origin = (vec2(screen_width(), screen_height()) - vec2(480., 270.) * scale) / 2.;
        let mouse = origin + vec2(x as f32, y as f32) * scale;
        post(
            512,
            0,
            mouse.x.round() as isize | ((mouse.y.round() as isize) << 16),
        );
        if step == "typed" {
            post(258, 82, 1);
        }
        if x > 0 && step != "hover-kiln" {
            post(513, 0, 0);
        }
        next_frame().await;
        let pointer = (Vec2::from(mouse_position()) - origin) / scale;
        set_camera(&camera);
        clear_background(BLACK);
        if step == "pause" {
            menu.stack.push(MenuPage::Pause(PauseContext {
                online: false,
                is_skirmish: false,
            }));
        }
        let (cmd, _) = menu.draw_and_update(
            FrameMenuContext {
                dt: 1.,
                pointer,
                esc_allowed: true,
                weapons: &weapons,
                gear: &gear,
                tuning: &p.tuning,
                profiles: &p.weapons,
                stats: Default::default(),
            },
            &mut settings,
        );
        match step {
            "multiplayer" => assert!(menu.multi),
            "single" => assert!(!menu.multi),
            "characters" => assert!(menu.character),
            "gemini" => assert_eq!(menu.skin, hero::HeroSkin::GeminiBig),
            "nickname" => assert!(menu.naming),
            "typed" => assert!(menu.nick.ends_with('R')),
            "character-back" => assert!(!menu.character && !menu.naming),
            "solo" => assert_eq!(menu.stack.top(), Some(MenuPage::Solo)),
            "hover-kiln" => {
                assert_eq!(menu.preview_mode(), Some(1));
                assert_eq!(menu.selection, 0);
            }
            "kiln" => assert_eq!(menu.selection, 1),
            "training" => assert_eq!(menu.selection, 2),
            "delta" => assert_eq!(menu.selection, 0),
            "start" => {
                assert!(matches!(cmd, MenuCommand::Survival));
                menu.stack.clear();
                game = Some(Box::new(game::Game::with_tuning(
                    editor::combat::survival::solo(),
                    p.tuning,
                    p.targets,
                    p.weapons.clone(),
                )));
            }
            "back" => {
                let g = game.as_mut().unwrap();
                let b = g.battle.as_mut().unwrap();
                assert_eq!(b.prep_timer, 20.);
                if step == "back" {
                    b.set_human_spawn_choice(editor::combat::SpawnChoice::Point(0));
                    b.request_human_respawn();
                    g.update(1. / 60., Default::default());
                    assert!(g.battle.as_ref().unwrap().prep_timer <= 0.);
                }
            }
            "leave" => assert!(menu.stack.has_confirm()),
            "confirm" => {
                assert!(matches!(cmd, MenuCommand::ReturnToMainMenu));
                menu.stack.replace(MenuPage::MainMenu);
            }
            "returned" => assert_eq!(menu.stack.top(), Some(MenuPage::MainMenu)),
            _ => {}
        }
        post(514, 0, 0);
        set_default_camera();
        next_frame().await;
        if matches!(step, "main" | "kiln" | "training" | "delta" | "returned") {
            rt.texture
                .get_texture_data()
                .export_png(&format!("{out}/{step}.png"));
        }
        std::fs::write(
            format!("{out}/menu-{step}.ok"),
            format!("{pointer:?} {:?}", menu.stack.top()),
        )
        .unwrap();
    }

    #[cfg(feature = "review")]
    {
        use MenuPage::*;
        let mut shop = hub::offline(profile::Store(
            std::env::temp_dir().join("review23-profiles"),
        ));
        let mut trace = String::new();
        let probe = if std::env::var_os("LANTERN_REVIEW_TREND").is_some() {
            let audio = audio::GameAudio::load().await;
            let sample = macroquad::audio::load_sound_from_bytes(include_bytes!(
                "../assets/valley22/default_grass_footstep.1.wav"
            ))
            .await
            .unwrap();
            Some((hero::HeroArt::load(), sample, audio))
        } else {
            None
        };
        let rounds = if probe.is_some() { 30 } else { 1 };
        for round in 0..=rounds {
            if let Some((hero, _, _)) = &probe {
                if round == 0 || round == rounds {
                    std::fs::write(format!("{out}/idle-{round}.ok"), "start").unwrap();
                    let start = std::time::Instant::now();
                    let mut samples = Vec::new();
                    for _ in 0..500 {
                        let tick = std::time::Instant::now();
                        set_camera(&camera);
                        menu.character = false;
                        menu::backdrop::stage(&mut menu, hero, &weapons, 1. / 30., get_time() as _);
                        menu.draw_and_update(
                            FrameMenuContext {
                                dt: 1. / 30.,
                                pointer: vec2(-1., -1.),
                                esc_allowed: true,
                                weapons: &weapons,
                                gear: &gear,
                                tuning: &p.tuning,
                                profiles: &p.weapons,
                                stats: Default::default(),
                            },
                            &mut settings,
                        );
                        set_default_camera();
                        draw_texture_ex(
                            &rt.texture,
                            0.,
                            0.,
                            WHITE,
                            DrawTextureParams {
                                flip_y: true,
                                ..Default::default()
                            },
                        );
                        next_frame().await;
                        samples.push(tick.elapsed().as_secs_f64() * 1000.);
                    }
                    samples.sort_by(f64::total_cmp);
                    std::fs::write(format!("{out}/timing-{round}.txt"),format!("500 frames / {:.4}s / {:.2} FPS / median {:.3}ms / p95 {:.3}ms / max {:.3}ms",start.elapsed().as_secs_f64(),500./start.elapsed().as_secs_f64(),samples[250],samples[475],samples[499])).unwrap();
                }
                if round < rounds {
                    std::fs::write(format!("{out}/cycle-{round:02}.ok"), "start").unwrap();
                }
            }
            if round == rounds {
                break;
            }
            for (x, y, want) in [
                (166, 13, Character),
                (207, 13, Codex),
                (259, 13, Workshop),
                (312, 13, Deployments),
                (358, 13, Stats),
                (388, 13, Guide),
                (422, 13, Settings),
                (0, 0, Guide),
                (0, 0, Stats),
                (0, 0, Deployments),
                (0, 0, Workshop),
                (0, 0, Codex),
                (0, 0, Character),
                (130, 15, MainMenu),
            ] {
                let prev = menu.stack.top().unwrap();
                if x == 0 {
                    post(256, 27, 0x10001);
                } else {
                    post(513, 0, 0);
                }
                next_frame().await;
                set_camera(&camera);
                let pointer = vec2(x as f32, y as f32);
                if let Some((hero, sample, _audio)) = &probe {
                    menu.character = prev == Character;
                    menu::backdrop::stage(&mut menu, hero, &weapons, 1. / 30., get_time() as _);
                    // Exercise real Play messages without audible playback, even on a machine with speakers.
                    macroquad::audio::play_sound(
                        sample,
                        macroquad::audio::PlaySoundParams {
                            looped: false,
                            volume: 0.,
                        },
                    );
                }
                if prev == Workshop {
                    shop.open = true;
                    shop.draw_lobby(pointer, &p, &mut menu, settings.language);
                } else {
                    menu.draw_and_update(
                        FrameMenuContext {
                            dt: 1.,
                            pointer,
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
                assert_eq!(menu.stack.top(), Some(want), "from {prev:?} at {pointer:?}");
                trace += &format!("{prev:?} -> {want:?} ({x},{y})\n");
                if x == 0 {
                    post(257, 27, 0xc0010001u32 as isize);
                } else {
                    post(514, 0, 0);
                }
                set_default_camera();
                next_frame().await;
            }
        }
        std::fs::write(format!("{out}/navigation.ok"), trace).unwrap();
    }

    let mut dev = gun_menu::Menu::new(p.tuning, settings.language);
    dev.open_developer(p.tuning, &p.weapons, p.targets);
    let mut saved = false;
    for (step, x, y) in [
        ("open", 125, 34),
        ("example", 172, 33),
        ("groups", 105, 61),
        ("wheel-groups", 110, 51),
        ("pick-scrolled", 110, 76),
        ("add-route", 97, 33),
        ("loop", 64, 91),
        ("spread", 139, 91),
        ("reject", 38, 251),
        ("clear", 186, 251),
        ("discard", 105, 251),
        ("reset-view", 438, 250),
        ("new", 36, 32),
        ("a", 400, 192),
        ("b", 420, 192),
        ("c", 420, 214),
        ("d", 400, 214),
        ("rename", 105, 93),
        ("enter-name", 0, 0),
        ("ok-name", 224, 92),
        ("add", 128, 109),
        ("add-again", 128, 109),
        ("members", 46, 109),
        ("wheel-members", 42, 110),
        ("select-first", 27, 109),
        ("skin", 216, 129),
        ("slider", 110, 146),
        ("drag", 166, 146),
        ("damage", 170, 161),
        ("apply", 180, 110),
        ("save", 28, 250),
        ("clear-again", 180, 252),
        ("restore", 105, 251),
        ("return", 435, 12),
    ] {
        if step == "enter-name" {
            for c in "Pine".bytes() {
                post(258, c as usize, 1);
            }
        } else if step.starts_with("wheel-") {
            post(0x20a, (-120i16 as u16 as usize) << 16, 0);
        } else if step != "drag" {
            post(513, 0, 0);
        }
        next_frame().await;
        let event = dev.update(vec2(x as f32, y as f32), p.tuning, p.targets, &p.weapons);
        match step {
            "pick-scrolled" => assert_eq!(dev.guards.as_ref().unwrap().group, 3),
            "wheel-members" => assert_eq!(dev.guards.as_ref().unwrap().member, 2),
            "spread" => {
                let d = dev.guards.as_ref().unwrap();
                let q = &d.posts[d.group];
                assert!(q.spread && q.cycle && !q.zone);
            }
            "reject" => assert!(
                matches!(event, gun_menu::Event::None)
                    && !dev.guards.as_ref().unwrap().notice.is_empty()
            ),
            "groups" => assert_eq!(dev.guards.as_ref().unwrap().group, 1),
            "members" => assert_eq!(dev.guards.as_ref().unwrap().member, 1),
            "slider" => assert_eq!(dev.guards.as_ref().unwrap().posts[0].members[0].hp, 106),
            "drag" => assert_eq!(dev.guards.as_ref().unwrap().posts[0].members[0].hp, 182),
            "damage" => assert_eq!(dev.guards.as_ref().unwrap().posts[0].members[0].damage, 14),
            "select-first" => assert_eq!(dev.guards.as_ref().unwrap().member, 0),
            "ok-name" => assert_eq!(dev.guards.as_ref().unwrap().posts[0].name, "Pine"),
            "open" => assert!(dev.guards.is_some()),
            "example" => assert!(!dev.guards.as_ref().unwrap().posts.is_empty()),
            "clear" | "clear-again" | "discard" => {
                assert!(dev.guards.as_ref().unwrap().posts.is_empty())
            }
            "save" => {
                let gun_menu::Event::Guards(posts) = event else {
                    panic!("invalid plan {:?}", dev.guards.as_ref().unwrap().posts)
                };
                assert_eq!(posts.len(), 1);
                assert_eq!(posts[0].points.len(), 4);
                let mut current = p.clone();
                current.guards = posts.clone();
                assert_ne!(current.crc(), p.crc());
                let store = profile::Store(std::env::temp_dir().join("draft-test"));
                store.save("Review", &current, false).unwrap();
                let q = store.select("Review").unwrap();
                assert_eq!(q.crc(), current.crc());
                assert_eq!(q.guards[0].name, "Pine");
                assert_eq!(q.guards[0].members.len(), 3);
                assert!(
                    q.guards[0]
                        .members
                        .iter()
                        .all(|m| m.skin == 1 && m.hp == 182 && m.damage == 14)
                );
                assert_eq!(
                    (q.stats().guards, q.stats().posts, q.stats().paths),
                    (3, 1, 0)
                );
                std::fs::write(
                    format!("{out}/named.ok"),
                    format!("Pine 3 members, skin 1, crc {:08X}", q.crc()),
                )
                .unwrap();
                profile::set_local(q.guards);
                saved = true;
            }
            "restore" => assert_eq!(dev.guards.as_ref().unwrap().posts, profile::local()),
            "return" => assert!(matches!(event, gun_menu::Event::CloseGuards)),
            _ => {}
        }
        if !saved {
            assert!(profile::local().is_empty());
        }
        if step != "slider" {
            post(514, 0, 0);
        }
        next_frame().await;
        std::fs::write(
            format!("{out}/draft-{step}.ok"),
            format!("active={} saved={saved}", profile::local().len()),
        )
        .unwrap();
    }
    // Use native window events for both languages. The renderer and hit test
    // consume the same logical pointer, including on letterboxed desktops.
    for (tag, lang) in [
        ("zh", localization::Language::SimplifiedChinese),
        ("en", localization::Language::English),
    ] {
        let mut d = guard_editor::Draft::new();
        let vertices = d.posts[0].points.clone();
        d.focus();
        let scale = (screen_width() / 480.).min(screen_height() / 270.);
        let origin = (vec2(screen_width(), screen_height()) - vec2(480., 270.) * scale) / 2.;
        macro_rules! click {
            ($x:expr,$y:expr) => {{
                let at = origin + vec2($x as f32, $y as f32) * scale;
                let msg = at.x.round() as isize | ((at.y.round() as isize) << 16);
                post(512, 0, msg);
                post(513, 1, msg);
                next_frame().await;
                let pointer = (Vec2::from(mouse_position()) - origin) / scale;
                assert!(pointer.distance(vec2($x as f32, $y as f32)) < 1.);
                let event = d.update(pointer);
                assert_eq!(d.posts[0].points, vertices);
                post(514, 0, msg);
                next_frame().await;
                event
            }};
        }
        macro_rules! shot {
            ($name:expr) => {{
                set_camera(&camera);
                clear_background(BLACK);
                d.draw(Vec2::ZERO, lang);
                set_default_camera();
                next_frame().await;
                rt.texture
                    .get_texture_data()
                    .export_png(&format!("{out}/guard-{}-{tag}.png", $name));
            }};
        }
        let mut base = d.posts[0].members[0];
        base.hp = 125;
        base.damage = 11;
        base.armor = 2;
        base.pack = 2;
        base.ammo = [85, 40];
        base.meds = [5, 4, 3];
        base.throws = [3, 4, 5];
        d.posts[0].members.fill(base);
        let coords = [
            (14, 147, 201),
            (14, 162, 201),
            (14, 196, 93),
            (122, 196, 93),
            (14, 209, 93),
            (122, 209, 93),
            (14, 222, 57),
            (86, 222, 57),
            (158, 222, 57),
            (14, 235, 57),
            (86, 235, 57),
            (158, 235, 57),
        ];
        shot!("before");
        click!(143, 110);
        assert_eq!(d.posts[0].count, 2);
        for (x, y, _) in coords {
            click!(x, y);
        }
        let mut expected = base;
        expected.hp = 120;
        expected.damage = 10;
        expected.armor = 1;
        expected.pack = 1;
        expected.ammo = [80, 35];
        expected.meds = [4, 3, 2];
        expected.throws = [2, 3, 4];
        assert_eq!(d.posts[0].members[0], expected);
        shot!("after");
        let gun_menu::Event::Guards(guards) = click!(40, 254) else {
            panic!("save rejected");
        };
        let mut current = p.clone();
        current.guards = guards;
        let store = profile::Store(std::env::temp_dir().join("stepper-test"));
        let name = format!("Review-{tag}");
        store.save(&name, &current, false).unwrap();
        let restored = store.select(&name).unwrap();
        assert_eq!(restored.guards, current.guards);
        assert_eq!(restored.crc(), current.crc());
        for (x, y, dx) in coords {
            click!(x + dx, y);
        }
        assert_eq!(d.posts[0].members[0], base);
        for upper in [false, true] {
            let mut limit = base;
            limit.hp = if upper { 200 } else { 20 };
            limit.damage = if upper { 15 } else { 1 };
            limit.armor = if upper { 3 } else { 0 };
            limit.pack = limit.armor;
            limit.ammo = [if upper { 500 } else { 0 }; 2];
            limit.meds = [if upper { 20 } else { 0 }; 3];
            limit.throws = [if upper { 10 } else { 0 }; 3];
            let n = if upper { 20 } else { 1 };
            d.posts[0].count = n;
            d.posts[0].members = vec![limit; n as usize];
            let saved = d.posts.clone();
            click!(if upper { 128 } else { 143 }, 110);
            for (x, y, dx) in coords {
                click!(if upper { x + dx } else { x }, y);
            }
            assert_eq!(d.posts, saved);
            shot!(if upper { "max" } else { "min" });
        }
        std::fs::write(format!("{out}/stepper-{tag}.ok"),format!("member 3 -> 2; before {base:?}; after {expected:?}; plus restored; lower and upper saturated; vertices preserved; profile round trip CRC {:08X}",current.crc())).unwrap();
    }
    #[cfg(feature = "review")]
    if let Ok(port) = std::env::var("LANTERN_REVIEW_PORT") {
        online::exercise_room(port.parse().unwrap(), &out, post).await;
    }
}
