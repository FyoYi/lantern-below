use super::*;
use crate::menu::widgets::{
    ACCENT_GOLD, BORDER_ACTIVE, BORDER_SUBTLE, MicroIcon, SEMANTIC_DANGER, SURFACE_0,
    SURFACE_1, SURFACE_2, SURFACE_HOVER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, draw_flat_panel,
    draw_micro_icon,
};
use crate::net::directory::{Entry, State};

const ROWS: usize = 5;
#[derive(Default)]
pub(super) struct RoomPage {
    pub invalid: bool,
    page: usize,
    visible: Vec<String>,
}

pub(super) const LIST: Rect = Rect::new(10., 38., 276., 216.);
pub(super) const PUBLIC: Rect = Rect::new(76., 8., 67., 22.);
pub(super) const LOCAL: Rect = Rect::new(145., 8., 65., 22.);
pub(super) const REFRESH: Rect = Rect::new(415., 9., 54., 20.);
pub(super) const BACK: Rect = Rect::new(10., 9., 60., 20.);
pub(super) fn browser_frame(lang: Language, local: bool, p: Vec2, now: f32) {
    crate::menu::backdrop::landscape(0, now);
    draw_rectangle(0., 0., 480., 270., with_alpha(SURFACE_0, 0.82));
    draw_rectangle(0., 0., 480., 34., SURFACE_1);
    draw_rectangle(0., 33., 480., 1., BORDER_SUBTLE);
    for (r, t, active) in [
        (PUBLIC, lang.text("Public", "公网服务器"), !local),
        (LOCAL, lang.text("LAN", "局域网"), local),
    ] {
        let color = if active {
            ACCENT_GOLD
        } else if r.contains(p) {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        label_shadow(t, r.center().x - width(t, 0.76) / 2., 14., 0.76, color);
        if active {
            draw_rectangle(r.x + 3., 30., r.w - 6., 2., ACCENT_GOLD);
        } else if r.contains(p) {
            draw_rectangle(r.x + 3., 30., r.w - 6., 1., BORDER_ACTIVE);
        }
    }
    for r in [LIST, Rect::new(294., 38., 176., 216.)] {
        draw_flat_panel(r, SURFACE_1, BORDER_SUBTLE);
    }
    label_shadow(
        if local {
            lang.text("Nearby rooms", "附近房间")
        } else {
            lang.text("Public rooms", "在线房间")
        },
        19.,
        45.,
        0.82,
        TEXT_PRIMARY,
    );
    draw_accent_divider(18., 59., 260., BORDER_SUBTLE);
}
pub(super) fn row(panel: Rect, i: usize) -> Rect {
    let step = (panel.h - 60.) / ROWS as f32;
    Rect::new(
        panel.x + 6.,
        panel.y + 25. + i as f32 * step,
        panel.w - 12.,
        step - 2.,
    )
}
pub(super) struct RoomCard<'a> {
    pub code: &'a str,
    pub owner: &'a str,
    pub subtitle: &'a str,
    pub count: u16,
    pub capacity: u8,
    pub ping: Option<u32>,
    pub action: &'a str,
    pub enabled: bool,
}
impl RoomCard<'_> {
    pub fn draw(&self, r: Rect, p: Vec2, lang: Language) {
        let hot = self.enabled && r.contains(p);
        let accent = if !self.enabled {
            SEMANTIC_DANGER
        } else if hot {
            ACCENT_GOLD
        } else {
            BORDER_ACTIVE
        };
        let x = r.x + 6.;
        let y = r.y;
        draw_flat_panel(
            r,
            if hot { SURFACE_HOVER } else { SURFACE_2 },
            if hot {
                ACCENT_GOLD
            } else if !self.enabled {
                with_alpha(SEMANTIC_DANGER, 0.55)
            } else {
                BORDER_SUBTLE
            },
        );
        if hot || !self.enabled {
            draw_rectangle(r.x + 1., y + 2., 2., r.h - 4., accent);
        }
        fit(self.code, x, y + 7., 44., 1.13, ACCENT_GOLD);
        fit(self.owner, x + 48., y + 3., 92., 0.72, TEXT_PRIMARY);
        fit(self.subtitle, x + 48., y + 16., 92., 0.54, TEXT_SECONDARY);
        let sx = r.right() - 110.;
        let count = format!("{}/{}", self.count, self.capacity);
        fit(&count, sx, y + 4., 34., 0.66, TEXT_PRIMARY);
        let ping = self.ping.filter(|&ms| ms > 0).map_or_else(
            || lang.text("RTT --", "延迟 --").into(),
            |ms| format!("{ms} ms"),
        );
        fit(&ping, sx + 32., y + 5., 29., 0.5, TEXT_MUTED);
        draw_rectangle(sx, y + 19., 58., 3., SURFACE_0);
        draw_rectangle(
            sx,
            y + 19.,
            58. * (self.count as f32 / self.capacity.max(1) as f32).min(1.),
            3.,
            if !self.enabled { SEMANTIC_DANGER } else { ACCENT_GOLD },
        );
        let b = Rect::new(r.right() - 46., y + 4., 42., r.h - 8.);
        let btn_col = if !self.enabled {
            SEMANTIC_DANGER
        } else if hot {
            ACCENT_GOLD
        } else {
            TEXT_PRIMARY
        };
        draw_flat_panel(
            b,
            if hot {
                with_alpha(ACCENT_GOLD, 0.16)
            } else {
                SURFACE_0
            },
            if hot {
                ACCENT_GOLD
            } else if !self.enabled {
                with_alpha(SEMANTIC_DANGER, 0.55)
            } else {
                BORDER_SUBTLE
            },
        );
        let a = (37. / width(self.action, 1.).max(1.)).min(0.69);
        label_shadow(
            self.action,
            (b.center().x - width(self.action, a) / 2.).round(),
            (b.center().y - height(self.action, a) / 2.).round(),
            a,
            btn_col,
        );
    }
}
fn details(r: &Entry, lang: Language) -> (String, String, &'static str) {
    let title = if r.is_training() {
        lang.text("Training · Base", "训练营 · 综合训练基地").to_owned()
    } else {
        let mode = if r.is_survival() {
            lang.text("Survival", "生存")
        } else if r.is_control_point() {
            lang.text("Control", "据点")
        } else {
            lang.text("TDM", "团队死斗")
        };
        let map = if r.is_survival() {
            if r.frost{lang.text("Frost Lake","霜镜雪原").to_owned()}else if r.custom {lang.text("Archipelago","苍溟群岛").to_owned()}else{lang.text("Valley","雾汀河谷").to_owned()}
        } else if r.custom {
            lang.text("Custom", "自定义").to_owned()
        } else {
            format!("{} {}", lang.text("Random", "随机"), r.map_players)
        };
        format!("{} · {}", mode, map)
    };
    let counts = format!(
        "{} {} · {} {} · {} {}",
        lang.text("Play", "参战"),
        r.players,
        lang.text("Watch", "观战"),
        r.spectators,
        lang.text("AI", "电脑"),
        r.bots
    );
    let tag = match r.state {
        State::Open => lang.text("Join", "加入"),
        State::Full => lang.text("Full", "席位已满"),
        State::HumanLimit => lang.text("Full", "真人已满"),
        State::Playing => lang.text("Watch", "观战"),
        State::Finished => lang.text("Ended", "结算中"),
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
        hover: &mut UiHoverTracker,
        lang: Language,
    ) -> Option<String> {
        let x = panel.x + 8.;
        let y = panel.bottom() - 32.;
        let status = c.directory_status();
        let pages = c.rooms.len().div_ceil(ROWS).max(1);
        let available = matches!(status, Status::Ready | Status::Loading);
        let rooms = if available { &c.rooms[..] } else { &[] };
        if pages > 1 && available {
            for (i, icon) in [MicroIcon::ChevronLeft, MicroIcon::ChevronRight].into_iter().enumerate() {
                let rect = Rect::new(panel.right() - 100. + i as f32 * 72., y, 22., 14.);
                let hit = rpg_button(
                    rect,
                    "",
                    ButtonStyle::Ghost,
                    false,
                    pointer,
                    click,
                    hover,
                    9008 + i as u64,
                )
                .0;
                draw_micro_icon(
                    icon,
                    rect.center(),
                    if rect.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
                );
                if hit {
                    self.page = if i == 0 {
                        (self.page + pages - 1) % pages
                    } else {
                        (self.page + 1) % pages
                    };
                }
            }
        }
        let target = self.select(rooms, panel, pointer, click);

        if rooms.is_empty() {
            let msg = match status {
                Status::Connecting => lang.text("Connecting...", "正在连接服务器…"),
                Status::Offline => lang.text("Reconnecting...", "连接已断开，正在重试"),
                Status::Loading => lang.text("Searching...", "正在查询房间…"),
                Status::Ready => lang.text("No rooms yet", "当前没有房间，可在右侧创建"),
                Status::Timeout => lang.text(
                    "Directory unavailable",
                    "列表超时，服务器可能不支持房间列表",
                ),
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
                label(
                    lang.text("Create or join by code", "仍可创建房间或用房间号加入"),
                    x,
                    panel.y + 71.,
                    0.58,
                    MUTED,
                );
            }
        } else {
            for (i, code) in self.visible.iter().enumerate() {
                let rect = row(panel, i);
                let Some(r) = find(rooms, code) else {
                    fit(
                        &format!(
                            "{}    {}",
                            code,
                            lang.text(
                                "Closed · move pointer to refresh",
                                "房间已关闭 · 移开指针更新"
                            )
                        ),
                        x,
                        rect.y + 8.,
                        rect.w - 8.,
                        0.62,
                        MUTED,
                    );
                    continue;
                };
                let (mode, counts, action) = details(r, lang);
                let caption = format!("{}  ·  {}", lang.text("Host", "房主"), r.host);
                RoomCard {
                    code,
                    owner: &caption,
                    subtitle: &mode,
                    count: u16::from(r.players) + u16::from(r.spectators),
                    capacity: r.capacity,
                    ping: Some(c.ping_ms as u32),
                    action,
                    enabled: matches!(r.state, State::Open | State::Playing),
                }
                .draw(rect, pointer, lang);
                if rect.contains(pointer) && !c.entering_room() && c.last_error.is_none() {
                    fit(&counts, x, y + 18., panel.w - 15., 0.61, TEXT_SECONDARY);
                }
            }
            let suffix = if status == Status::Loading {
                lang.text(" / refreshing", " · 刷新中")
            } else {
                ""
            };
            label(
                &format!(
                    "{} {}{}",
                    rooms.len(),
                    lang.text(if rooms.len() == 1 { "room" } else { "rooms" }, "间"),
                    suffix
                ),
                x,
                y + 4.,
                0.56,
                TEXT_SECONDARY,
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
            label(
                lang.text("Joining...", "正在进入房间…"),
                x,
                y + 20.,
                0.58,
                GOLD,
            );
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
        let panel = LIST;
        let mut rooms: Vec<_> = (0..13)
            .map(|i| Entry {
                host: "River".into(),
                code: format!("{i:04}"),
                players: 7,
                spectators: 1,
                bots: 24,
                capacity: 8,
                survival: false,
                control_point: false,
                frost:false,custom: false,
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
        assert_eq!(details(&rooms[1], Language::SimplifiedChinese).2, "结算中");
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
