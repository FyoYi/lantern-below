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
        ("gemini", 72, 101),
        ("nickname", 389, 152),
        ("typed", 0, 0),
        ("character-back", 44, 42),
        ("solo", 70, 201),
        ("kiln", 70, 123),
        ("training", 70, 180),
        ("delta", 70, 68),
        ("start", 370, 232),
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
        if x > 0 {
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
                    for _ in 0..500 {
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
                        std::thread::sleep(std::time::Duration::from_millis(30));
                    }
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
                (44, 42, MainMenu),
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
                    std::thread::sleep(std::time::Duration::from_millis(30));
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
        ("example", 107, 96),
        ("groups", 105, 46),
        ("next-page", 104, 232),
        ("choose-path", 120, 212),
        ("clear", 180, 96),
        ("discard", 105, 246),
        ("reset-view", 190, 32),
        ("new", 36, 32),
        ("a", 399, 189),
        ("b", 420, 189),
        ("c", 420, 212),
        ("d", 399, 212),
        ("rename", 105, 63),
        ("enter-name", 0, 0),
        ("ok-name", 30, 144),
        ("add", 152, 79),
        ("add-again", 152, 79),
        ("members", 68, 79),
        ("select-first", 60, 68),
        ("skin", 32, 112),
        ("apply", 35, 94),
        ("save", 28, 246),
        ("clear-again", 180, 96),
        ("restore", 105, 246),
        ("return", 176, 246),
    ] {
        if step == "enter-name" {
            for c in "Pine".bytes() {
                post(258, c as usize, 1);
            }
        } else {
            post(513, 0, 0);
        }
        next_frame().await;
        let event = dev.update(vec2(x as f32, y as f32), p.tuning, p.targets, &p.weapons);
        match step {
            "groups" => assert_eq!(dev.guards.as_ref().unwrap().list, Some(false)),
            "choose-path" => {
                let d = dev.guards.as_ref().unwrap();
                assert!(!d.posts[d.group].zone);
            }
            "members" => assert_eq!(dev.guards.as_ref().unwrap().list, Some(true)),
            "select-first" => assert_eq!(dev.guards.as_ref().unwrap().member, 0),
            "ok-name" => assert_eq!(dev.guards.as_ref().unwrap().posts[0].name, "Pine"),
            "open" => assert!(dev.guards.is_some()),
            "example" => assert!(!dev.guards.as_ref().unwrap().posts.is_empty()),
            "clear" | "clear-again" | "discard" => {
                assert!(dev.guards.as_ref().unwrap().posts.is_empty())
            }
            "save" => {
                let gun_menu::Event::Guards(posts) = event else {
                    panic!("invalid plan")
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
                assert!(q.guards[0].members.iter().all(|m| m.skin == 1));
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
        post(514, 0, 0);
        next_frame().await;
        std::fs::write(
            format!("{out}/draft-{step}.ok"),
            format!("active={} saved={saved}", profile::local().len()),
        )
        .unwrap();
    }
    #[cfg(feature = "review")]
    if let Ok(port) = std::env::var("LANTERN_REVIEW_PORT") {
        online::exercise_room(port.parse().unwrap(), &out, post).await;
    }
}
