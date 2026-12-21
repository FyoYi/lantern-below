use super::*;
use crate::net::directory::{Entry, State};

const ROWS: usize = 5;
#[derive(Default)]
pub(super) struct RoomPage {
    pub invalid: bool,
    page: usize,
    visible: Vec<String>,
}

fn row(panel: Rect, i: usize) -> Rect {
    Rect::new(
        panel.x + 6.,
        panel.y + 25. + i as f32 * 27.,
        panel.w - 12.,
        25.,
    )
}

fn details(r: &Entry,lang:Language) -> (String, String, &'static str) {
    let mode = if r.survival {
        lang.text("Survival","生存")
    } else if r.control_point {
        lang.text("Control","据点")
    } else {
        lang.text("TDM","团队死斗")
    };
    let map = if r.survival {
        lang.text("Valley","雾汀河谷").to_owned()
    } else if r.custom {
        lang.text("Custom","自定义").to_owned()
    } else {
        format!("{} {}",lang.text("Random","随机"), r.map_players)
    };
    let title = format!("{}  {}  · {}  {}", r.code,r.host, mode, map);
    let counts = format!(
        "{} {}/{}   {} {}   {} {}   AI {}",lang.text("Seats","真人"),
        u16::from(r.players) + u16::from(r.spectators),
        r.capacity,
        lang.text("Play","玩家"),r.players,
        lang.text("Watch","观战"),r.spectators,
        r.bots
    );
    let tag = match r.state {
        State::Open => lang.text("Join","等待 · 加入"),
        State::Full => lang.text("Full","席位已满"),
        State::HumanLimit => lang.text("Full","真人已满"),
        State::Playing => lang.text("Watch","对战 · 观战"),
        State::Finished => lang.text("Ended","结算中"),
    };
    (title, counts, tag)
}

fn fit(text: &str, x: f32, y: f32, space: f32, size: f32, color: Color) {
    let scale = size.min(size * space / width(text, size).max(1.));
    label(text, x, y, scale, color);
}

fn find<'a>(rooms: &'a [Entry], code: &str) -> Option<&'a Entry> {
    rooms
        .binary_search_by(|r| r.code.as_str().cmp(code))
        .ok()
        .map(|i| &rooms[i])
}

impl RoomPage {
    // Pin codes while hovering. Keep updating their availability, and
    // leave a closed row in place until the pointer moves off the list.
    fn select(
        &mut self,
        rooms: &[Entry],
        panel: Rect,
        pointer: Vec2,
        click: bool,
    ) -> Option<String> {
        self.page = self.page.min(rooms.len().saturating_sub(1) / ROWS);
        let hovered = (0..ROWS).find(|&i| row(panel, i).contains(pointer));
        if rooms.is_empty() || hovered.is_none() || self.visible.is_empty() {
            let codes = rooms
                .iter()
                .skip(self.page * ROWS)
                .take(ROWS)
                .map(|r| &r.code);
            if !self.visible.iter().eq(codes.clone()) {
                self.visible = codes.cloned().collect();
            }
            return None;
        }
        let code = self.visible.get(hovered?)?;
        let room = find(rooms, code)?;
        (click && matches!(room.state, State::Open | State::Playing)).then(|| code.clone())
    }

    pub fn draw(
        &mut self,
        c: &NetClient,
        panel: Rect,
        pointer: Vec2,
        click: bool,
        hover: &mut UiHoverTracker,lang:Language,
    ) -> Option<String> {
        let x = panel.x + 8.;
        let y = panel.bottom() - 34.;
        let status = c.directory_status();
        let pages = c.rooms.len().div_ceil(ROWS).max(1);
        let available = matches!(status, Status::Ready | Status::Loading);
        let rooms = if available { &c.rooms[..] } else { &[] };
        if pages > 1 && available {
            for (i, txt) in ["<", ">"].into_iter().enumerate() {
                let rect = Rect::new(panel.right() - 100. + i as f32 * 72., y, 22., 14.);
                if rpg_button(
                    rect,
                    txt,
                    ButtonStyle::Ghost,
                    false,
                    pointer,
                    click,
                    hover,
                    9008 + i as u64,
                )
                .0
                {
                    self.page = if i == 0 {
                        (self.page + pages - 1) % pages
                    } else {
                        (self.page + 1) % pages
                    };
                }
            }
        }
        let target = self.select(rooms, panel, pointer, click);
        draw_accent_divider(x, panel.y + 21., panel.w - 16., HAIRLINE);
        if rooms.is_empty() {
            let msg = match status {
                Status::Connecting => lang.text("Connecting...","正在连接服务器…"),
                Status::Offline => lang.text("Reconnecting...","连接已断开，正在重试"),
                Status::Loading => lang.text("Searching...","正在查询房间…"),
                Status::Ready => lang.text("No rooms yet","当前没有房间，可在右侧创建"),
                Status::Timeout => lang.text("Directory unavailable","列表超时，服务器可能不支持房间列表"),
            };
            label(
                msg,
                x,
                panel.y + 55.,
                0.66,
                if status == Status::Timeout {
                    CORAL
                } else {
                    IVORY
                },
            );
            if status == Status::Timeout {
                label(lang.text("Create or join by code","仍可创建房间或用房间号加入"), x, panel.y + 71., 0.58, MUTED);
            }
        } else {
            for (i, code) in self.visible.iter().enumerate() {
                let rect = row(panel, i);
                let hot = rect.contains(pointer);
                draw_vgrad_rect(
                    rect,
                    if hot {
                        color_u8!(26, 40, 62, 240)
                    } else {
                        color_u8!(16, 24, 38, 220)
                    },
                    color_u8!(12, 18, 28, 235),
                );
                draw_hairline_rect(rect, if hot { GOLD } else { HAIRLINE });
                let Some(r) = find(rooms, code) else {
                    label(
                        &format!("{code}    房间已关闭 · 移开指针更新"),
                        x + 3.,
                        rect.y + 9.,
                        0.59,
                        MUTED,
                    );
                    continue;
                };
                let (title, counts, tag) = details(r,lang);
                draw_rectangle(rect.x,rect.y,1.5,rect.h,if hot{GOLD}else{AQUA});
                draw_rectangle(rect.right()-53.,rect.y+4.,51.,17.,with_alpha(AQUA,0.09));
                fit(&title, x + 3., rect.y + 4., rect.w - 65., 0.64, IVORY);
                fit(&format!("{}ms · {counts}",c.ping_ms), x + 3., rect.y + 15., rect.w - 65., 0.56, MUTED);
                label(
                    tag,
                    rect.right() - width(tag, 0.59) - 5.,
                    rect.y + 9.,
                    0.59,
                    if r.state == State::Open { AQUA } else { CORAL },
                );
            }
            let suffix = if status == Status::Loading {
                lang.text(" / refreshing"," · 刷新中")
            } else {
                ""
            };
            label(
                &format!("{} {}{}",rooms.len(),lang.text("rooms","间"),suffix),
                x,
                y + 4.,
                0.56,
                AQUA,
            );
            if pages > 1 {
                fit(
                    &format!("{}/{}", self.page + 1, pages),
                    panel.right() - 75.,
                    y + 4.,
                    44.,
                    0.53,
                    IVORY,
                );
            }
        }
        if c.entering_room() {
            label(lang.text("Joining...","正在进入房间…"), x, y + 20., 0.58, GOLD);
        } else if let Some(err) = &c.last_error {
            fit(err, x, y + 20., panel.w - 16., 0.56, CORAL);
        }
        target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_rooms_menu_layout_and_pinned_selection() {
        let panel = Rect::new(236., 46., 218., 200.);
        let mut rooms: Vec<_> = (0..13)
            .map(|i| Entry {host:"River".into(),
                code: format!("{i:04}"),
                players: 7,
                spectators: 1,
                bots: 24,
                capacity: 8,
                survival: false,
                control_point: false,
                custom: false,
                map_players: 32,
                state: State::Open,
            })
            .collect();
        for scale in [1., 1.5, 2., 3., 4.] {
            let mut page = RoomPage::default();
            for n in 0..3 {
                page.page = n;
                page.select(&rooms, panel, Vec2::ZERO, false);
                for i in 0..ROWS {
                    let rect = row(panel, i);
                    assert!(
                        rect.x >= panel.x
                            && rect.right() <= panel.right()
                            && rect.y >= panel.y + 22.
                            && rect.bottom() < panel.bottom() - 34.
                    );
                    let pt = vec2((rect.x + 3.) * scale, (rect.y + 8.) * scale) / scale;
                    assert_eq!(
                        page.select(&rooms, panel, pt, true),
                        rooms.get(n * ROWS + i).map(|r| r.code.clone())
                    );
                }
            }
        }
        let mut page = RoomPage::default();
        page.select(&rooms, panel, Vec2::ZERO, false);
        let cursor = vec2(250., row(panel, 2).y + 3.);
        rooms.remove(0);
        assert_eq!(
            page.select(&rooms, panel, cursor, true).as_deref(),
            Some("0002")
        );
        rooms[1].state = State::Finished;
        assert!(page.select(&rooms, panel, cursor, true).is_none());
        assert_eq!(details(&rooms[1],Language::SimplifiedChinese).2, "结算中");
        rooms.remove(1);
        assert!(page.select(&rooms, panel, cursor, true).is_none());
        page.select(&rooms, panel, Vec2::ZERO, false);
        assert_eq!(
            page.select(&rooms, panel, cursor, true).as_deref(),
            Some("0004")
        );
    }
    #[test]
    fn server_rooms_menu_switch_and_exit() {
        let mut controller = OnlineController::new(HeroSkin::default());
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        controller.server_addr_text = socket.local_addr().unwrap().to_string();
        controller.reconnect();
        assert!(controller.client.is_some());
        controller.browser_page.page = 4;
        controller.server_addr_text = String::new();
        controller.reconnect();
        assert!(controller.client.is_none() && controller.browser_page.invalid);
        assert_eq!(controller.browser_page.page, 0);
        controller.leave_all();
        assert!(!controller.browser_page.invalid);
    }
}
