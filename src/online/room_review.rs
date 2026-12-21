use super::*;
// Private desktop only. All sockets point to a dedicated loopback server.
pub async fn exercise_room(port: u16, out: &str, post: impl Fn(u32, usize, isize)) {
    let mut audio = GameAudio::load().await;
    audio.apply_settings(0, 0, true);
    let art = HeroArt::load();
    let mut p = crate::profile::Profile::legacy();
    p.guards = crate::editor::combat::guards::defaults(&crate::editor::delta::map().board, 71);
    p.guards[0].name = "松塔".into();
    let crc = p.crc();
    let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
    let mut host = OnlineController::new(HeroSkin::Default);
    let mut guest = OnlineController::new(HeroSkin::GeminiBig);
    host.server_addr_text = format!("127.0.0.1:{port}");
    guest.server_addr_text = host.server_addr_text.clone();
    host.nickname_text = "River".into();
    guest.nickname_text = "Nova".into();
    host.quick(false, HeroSkin::Default);
    macro_rules! wait {
        ($test:expr) => {{
            let start = std::time::Instant::now();
            loop {
                for c in [&mut host, &mut guest] {
                    if let Some(n) = &mut c.client {
                        n.poll();
                    }
                }
                if $test {
                    break;
                }
                assert!(
                    start.elapsed().as_secs() < 8,
                    "timeout {}",
                    stringify!($test)
                );
                next_frame().await;
            }
        }};
    }
    macro_rules! lobby {
        ($c:expr) => {
            $c.client.as_ref().unwrap().lobby.as_ref().unwrap()
        };
    }
    macro_rules! click {
        ($c:expr,$x:expr,$y:expr) => {{
            post(513, 0, 0);
            next_frame().await;
            $c.draw_room_lobby(
                vec2($x, $y),
                get_time() as f32,
                Language::SimplifiedChinese,
                &art,
                &mut audio,
            );
            post(514, 0, 0);
            next_frame().await;
        }};
    }
    wait!(host.client.as_ref().unwrap().lobby.is_some());
    let code = lobby!(host).code.clone();
    click!(host, 60., 202.);
    assert!(host.drawer);
    click!(host, 350., 57.);
    wait!(lobby!(host).config.control_point);
    click!(host, 350., 57.);
    wait!(lobby!(host).config.survival);
    click!(host, 430., 25.);
    assert!(!host.drawer);
    macro_rules! browse {
        ($x:expr,$y:expr) => {{
            post(513, 1, 0);
            next_frame().await;
            let p = vec2($x, $y);
            if guest.lan.is_some() {
                guest.draw_lan(
                    p,
                    get_time() as f32,
                    &mut audio,
                    Language::SimplifiedChinese,
                );
            } else {
                guest.draw_browser(p, get_time() as f32, Language::English, &art, &mut audio);
            }
            post(514, 0, 0);
            next_frame().await;
        }};
    }
    macro_rules! type_text {
        ($text:expr) => {{
            for ch in $text.chars() {
                post(258, ch as usize, 0);
            }
            next_frame().await;
            guest.handle_text_input();
        }};
    }
    guest.enter(HeroSkin::GeminiBig);
    browse!(165., 16.);
    assert!(guest.lan.is_some());
    browse!(325., 75.);
    type_text!("abcd5");
    assert_eq!(guest.room_code_text, "ABCD");
    browse!(330., 130.);
    type_text!(guest.server_addr_text);
    assert_eq!(guest.lan.as_ref().unwrap().input, guest.server_addr_text);

    browse!(100., 17.);
    assert!(guest.lan.is_none());
    assert!(guest.room_code_text.is_empty());
    wait!(guest.client.as_ref().is_some_and(|c| c.connected));
    browse!(430., 16.);
    browse!(330., 218.);
    type_text!(code);
    assert_eq!(guest.room_code_text, code);
    browse!(430., 218.);
    std::fs::write(format!("{out}/browser.ok"),format!("public -> LAN; WM_CHAR abcd5 -> ABCD; address {}; public refresh; entered {code} and clicked Join",guest.server_addr_text)).unwrap();
    wait!(
        guest.client.as_ref().unwrap().lobby.is_some()
            && lobby!(host).slots.len() == 2
            && guest
                .client
                .as_ref()
                .unwrap()
                .download
                .profile
                .as_ref()
                .is_some_and(|p| p.crc() == crc && p.guards[0].name == "松塔")
    );
    assert!(lobby!(guest).config.survival);
    click!(host, 420., 44.);
    assert!(host.seats_open);
    for i in 1..=6 {
        post(0x20a, (-120i16 as u16 as usize) << 16, 0);
        next_frame().await;
        host.draw_room_lobby(
            vec2(370., 142.),
            get_time() as f32,
            Language::SimplifiedChinese,
            &art,
            &mut audio,
        );
        assert_eq!(host.seat_scroll, i);
    }
    click!(host, 420., 44.);
    assert!(!host.seats_open);
    for ready in [true, false, true] {
        click!(guest, 65., 230.);
        wait!(
            lobby!(host)
                .slots
                .iter()
                .any(|s| s.name == "Nova" && s.ready == ready)
                && lobby!(guest)
                    .slots
                    .iter()
                    .any(|s| s.name == "Nova" && s.ready == ready)
        );
    }
    click!(guest, 45., 16.);
    wait!(!guest.client.as_ref().unwrap().lobby.is_some() && lobby!(host).slots.len() == 1);
    click!(host, 45., 16.);
    assert!(!host.client.as_ref().unwrap().lobby.is_some());
    std::fs::write(format!("{out}/room.ok"),format!("UDP {code} host River / guest Nova / control -> valley / join / synchronized {crc:08X} / seats 1-10 to 7-16 & close / ready true false true / guest left / host left")).unwrap();
}
