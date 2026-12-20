//! Exercise Macroquad's real event queue. Run on the private review desktop.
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
    fn MapVirtualKeyW(code: u32, mode: u32) -> u32;
}

#[cfg(windows)]
#[macroquad::main("Lantern guard input validation")]
async fn main() {
    use lantern_below::{
        arena::Map,
        editor::combat::{guards::Post, survival},
        game::Game,
        profile::Profile,
    };
    let app = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap())
        .canonicalize()
        .unwrap();
    assert!(app.starts_with(std::path::Path::new("target").canonicalize().unwrap()));
    let preset = app.join("lantern-guards.json");
    let replay = std::env::var_os("RIVER_REPLAY").is_some();
    assert_eq!(preset.exists(), replay);
    let out = std::env::args().nth(1).unwrap();
    let p = Profile::legacy();
    let Map::Skirmish(mut setup) = survival::solo() else {
        unreachable!()
    };
    setup.seed = 137;
    let mut game = Game::with_tuning(Map::Skirmish(setup), p.tuning, p.targets, p.weapons);
    let b = game.battle.as_mut().unwrap();
    let defaults = b.survival.as_ref().unwrap().posts.clone();
    request_new_screen_size(1440., 810.);
    next_frame().await;
    let title: Vec<u16> = "Lantern guard input validation"
        .encode_utf16()
        .chain([0])
        .collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    assert_eq!(pid, std::process::id());
    let post = |msg, w, l| assert_ne!(unsafe { PostMessageW(hwnd, msg, w, l) }, 0);
    let key = |vk: u32, down: bool| {
        let scan = unsafe { MapVirtualKeyW(vk, 0) } | if vk == 46 { 256 } else { 0 };
        post(
            if down { 256 } else { 257 },
            vk as usize,
            (scan as isize) << 16 | 1,
        );
    };
    let panic_out = out.clone();
    std::panic::set_hook(Box::new(move |err| {
        let _ = std::fs::write(format!("{panic_out}.err"), err.to_string());
    }));
    let mut log = String::new();
    let expected = vec![
        Post {
            count: 1,
            points: vec![[21, 12]],
            radius: 9,
            cycle: false,
        },
        Post {
            count: 2,
            points: vec![[38, 12], [45, 12], [43, 17]],
            radius: 10,
            cycle: true,
        },
    ];
    if replay {
        for vk in [71, 119, 120, 187, 189] {
            key(vk, true);
            next_frame().await;
            assert!(lantern_below::view::survival::edit(b, vec2(110., 110.)));
            key(vk, false);
            next_frame().await;
        }
        let r = b.survival.as_ref().unwrap();
        assert_eq!(r.preset, "a");
        assert_eq!(r.posts, expected);
        assert!(lantern_below::view::survival::toggle_editor(b));
        assert!(b.set_human_spawn_choice(lantern_below::editor::combat::SpawnChoice::Point(0)));
        assert!(b.request_human_respawn());
        b.update_step(None, 1. / 60., true);
        assert_eq!(b.patrol_positions().len(), 3);
        std::fs::remove_file(app.join("lantern-guards-a.json")).unwrap();
        std::fs::remove_file(preset).unwrap();
        std::fs::write(
            out,
            "PASS restarted client, F8 named selection, F9 load, 3 deployed",
        )
        .unwrap();
        return;
    }
    for (action, x, y) in [
        ("G", 12, 12),
        ("R", 12, 12),
        ("D", 12, 12),
        ("X", 12, 12),
        ("drag", 21, 12),
        ("wheel", 21, 12),
        ("N", 38, 12),
        ("N", 50, 12),
        ("del", 50, 12),
        ("left", 38, 12),
        ("right", 43, 12),
        ("right", 43, 17),
        ("right", 44, 18),
        ("Z", 44, 18),
        ("point", 43, 12),
        ("plus", 45, 12),
        ("L", 45, 12),
        ("L", 45, 12),
        ("L", 45, 12),
        ("F2", 12, 12),
        ("char", 12, 12),
        ("enter", 12, 12),
        ("F5", 12, 12),
        ("F2", 12, 12),
        ("enter", 12, 12),
        ("F5", 12, 12),
        ("F8", 12, 12),
        ("X", 12, 12),
        ("F9", 12, 12),
        ("G", 12, 12),
    ] {
        let scale = (screen_width() / 480.).min(screen_height() / 270.);
        let origin = (vec2(screen_width(), screen_height()) - vec2(480., 270.) * scale) / 2.;
        let mouse =
            origin + (vec2(222., 13.) + (vec2(x as f32, y as f32) + 0.5) * 244. / 384.) * scale;
        post(
            512,
            0,
            (mouse.x.round() as isize) | ((mouse.y.round() as isize) << 16),
        );
        let vk = match action {
            "plus" => 187,
            "del" => 46,
            "F2" => 113,
            "F8" => 119,
            "enter" => 13,
            "F5" => 116,
            "F9" => 120,
            _ => action.as_bytes()[0] as u32,
        };
        match action {
            "shift-left" => {
                key(16, true);
                post(513, 0, 0);
            }
            "char" => post(258, 97, 1),
            "left" | "drag" | "point" => post(513, 0, 0),
            "right" => post(516, 0, 0),
            "wheel" => post(522, 0xff88_0000, 0),
            _ => key(vk, true),
        }
        next_frame().await;
        let pointer = (Vec2::from(mouse_position()) - origin) / scale;
        assert!(lantern_below::view::survival::edit(b, pointer), "{action}");
        if action == "drag" || action == "point" {
            let x = if action == "drag" { 31. } else { 45. };
            let mouse = origin + (vec2(222., 13.) + vec2(x + 0.5, 12.5) * 244. / 384.) * scale;
            post(
                512,
                1,
                (mouse.x.round() as isize) | ((mouse.y.round() as isize) << 16),
            );
            next_frame().await;
            assert!(lantern_below::view::survival::edit(
                b,
                (Vec2::from(mouse_position()) - origin) / scale
            ));
        }
        let r = b.survival.as_ref().unwrap();
        if action == "G" {
            assert_eq!(b.prep_timer, 120.);
            log.push_str(&format!("timer={} edit={:?}\n", b.prep_timer, r.edit));
        }
        log.push_str(&format!(
            "{action} {pointer:?} rev={} posts={} {:?}\n",
            r.revision,
            r.posts.len(),
            r.posts.get(1)
        ));
        std::fs::write(&out, &log).unwrap();
        match action {
            "shift-left" => {
                key(16, false);
                post(514, 0, 0);
            }
            "char" => {}
            "left" | "drag" | "point" => post(514, 0, 0),
            "right" => post(517, 0, 0),
            "wheel" => {}
            _ => key(vk, false),
        }
        match action {
            "R" => assert_ne!(r.posts, defaults),
            "D" => assert_eq!(r.posts, defaults),
            "X" => assert!(r.posts.is_empty()),
            "del" => assert_eq!(r.posts.len(), 2),
            "F5" | "F9" => assert_eq!(r.posts, expected),
            _ => {}
        }
        next_frame().await;
    }
    assert_eq!(b.survival.as_ref().unwrap().edit, None);
    assert_eq!(
        serde_json::from_slice::<Vec<Post>>(&std::fs::read(&preset).unwrap()).unwrap(),
        expected
    );
    let named = app.join("lantern-guards-a.json");
    assert_eq!(
        serde_json::from_slice::<Vec<Post>>(&std::fs::read(&named).unwrap()).unwrap(),
        expected
    );
    if std::env::var_os("RIVER_KEEP").is_none() {
        std::fs::remove_file(named).unwrap();
        std::fs::remove_file(preset).unwrap();
    }
    use lantern_below::{
        menu::config::{BindAction, KeyBindings},
        view::atlas,
    };
    let mut mode = atlas::MapInput::default();
    let bindings = KeyBindings::default();
    for (vk, want) in [(77, false), (20, true), (20, false)] {
        key(vk, true);
        next_frame().await;
        let pressed = bindings.is_pressed(BindAction::Map);
        assert_eq!(
            mode.active_update(true, pressed, false, vec2(300., 100.)).0,
            want
        );
        key(vk, false);
        next_frame().await;
    }
    let raw = vec2(330., 130.);
    post(516, 0, 0);
    next_frame().await;
    let mark = atlas::active_input(&mut game, true, raw, 0).unwrap();
    post(517, 0, 0);
    post(522, 0x0078_0000, 0);
    next_frame().await;
    let area = Rect::new(246., 41., 200., 200.);
    assert_eq!(atlas::active_input(&mut game, true, raw, 0), Some(mark));
    let zoomed = atlas::bounds(area);
    assert!(zoomed.w > area.w);
    post(513, 0, 0);
    next_frame().await;
    atlas::active_input(&mut game, true, raw, 0);
    next_frame().await;
    atlas::active_input(&mut game, true, raw + vec2(5., 5.), 0);
    assert_ne!(zoomed, atlas::bounds(area));
    post(514, 0, 0);
    next_frame().await;
    log.push_str("PASS private desktop drag, waypoint, count, preset, M ignored, Caps Lock toggle, mark, zoom, pan");
    std::fs::write(out, log).unwrap();
}
