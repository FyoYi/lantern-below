use super::*;

impl OnlineController {
    pub(super) fn draw_lan(
        &mut self,
        pointer: Vec2,
        now: f32,
        audio: &mut GameAudio,
        lang: Language,
    ) -> OnlineOutcome {
        self.lan_view(
            pointer,
            now,
            audio,
            lang,
            #[cfg(feature = "review")]
            None,
        )
    }
    pub(super) fn lan_view(
        &mut self,
        pointer: Vec2,
        now: f32,
        audio: &mut GameAudio,
        lang: Language,
        #[cfg(feature = "review")] fixture: Option<u8>,
    ) -> OnlineOutcome {
        let click = is_mouse_button_pressed(MouseButton::Left);
        let esc = is_key_pressed(KeyCode::Escape) && !self.esc_consumed;
        let submitted = std::mem::replace(&mut self.submitted_field, TextField::None);
        if click && room_page::PUBLIC.contains(pointer) {
            self.room_code_text.clear();
            self.leave_all();
            self.enter(self.selected_skin);
            return OnlineOutcome::Stay;
        }
        let lan = self.lan.as_mut().unwrap();
        let skin = skin_to_u8(self.selected_skin);
        room_page::browser_frame(lang, true, pointer, now);
        label_shadow(
            if lan.busy() || self.pending_code.is_some() {
                lang.text("Connecting...", "正在连接…")
            } else {
                lang.text("Local discovery", "本地发现")
            },
            312.,
            15.,
            0.64,
            TEXT_SECONDARY,
        );
        let mut button = |x, y, w, text: &str, style, id| {
            let (hit, sfx) = rpg_button(
                Rect::new(x, y, w, 18.),
                text,
                style,
                false,
                pointer,
                click,
                &mut self.hover,
                id,
            );
            if let Some(s) = sfx {
                audio.play_ui_sfx(s, now)
            }
            hit
        };
        let back_rect = Rect::new(10., 9., 60., 18.);
        let back_hit = button(
            10.,
            9.,
            60.,
            lang.text("  Lobby", "  返回"),
            ButtonStyle::Ghost,
            9501,
        );
        draw_micro_icon(
            MicroIcon::ChevronLeft,
            vec2(back_rect.x + 8., back_rect.center().y),
            if back_rect.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
        );
        if back_hit || esc
        {
            if lan.busy() || self.pending_code.is_some() {
                self.pending_code = None;
                lan.cancel(&mut self.client, "");
                return OnlineOutcome::Stay;
            }
            return OnlineOutcome::ExitToMainMenu;
        }
        if lan.busy() || self.pending_code.is_some() {
            label_shadow(
                lang.text("Joining...", "正在连接房间…"),
                173.,
                106.,
                0.8,
                SEMANTIC_OK,
            );
            if button(
                197.,
                140.,
                86.,
                lang.text("Cancel", "取消"),
                ButtonStyle::Danger,
                9510,
            ) {
                self.pending_code = None;
                lan.cancel(&mut self.client, "");
            }
            return OnlineOutcome::Stay;
        }
        if button(
            415.,
            9.,
            54.,
            lang.text("Refresh", "刷新"),
            ButtonStyle::Primary,
            9503,
        ) {
            lan.scan(true);
        }
        let list = room_page::LIST;
        let pages = lan.rooms.len().div_ceil(5).max(1);
        lan.page = lan.page.min(pages - 1);
        let n = lan.rooms.len();
        #[cfg(feature = "review")]
        let n = if let Some(count) = fixture {
            draw_listing(
                room_page::row(list, 0),
                pointer,
                lang,
                "GBVH",
                "192.0.2.10:7778",
                count,
                16,
                true,
                false,
            );
            1
        } else {
            n
        };
        label(
            &format!(
                "{} {}",
                n,
                lang.text(if n == 1 { "room" } else { "rooms" }, "间")
            ),
            18.,
            226.,
            0.6,
            TEXT_SECONDARY,
        );
        if pages > 1 {
            let prev_r = Rect::new(186., 221., 22., 18.);
            let prev_hit = button(186., 221., 22., "", ButtonStyle::Ghost, 9504);
            draw_micro_icon(
                MicroIcon::ChevronLeft,
                prev_r.center(),
                if prev_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
            );
            if prev_hit {
                lan.page = (lan.page + pages - 1) % pages;
            }
            label(
                &format!("{}/{}", lan.page + 1, pages),
                215.,
                226.,
                0.6,
                IVORY,
            );
            let next_r = Rect::new(257., 221., 22., 18.);
            let next_hit = button(257., 221., 22., "", ButtonStyle::Ghost, 9505);
            draw_micro_icon(
                MicroIcon::ChevronRight,
                next_r.center(),
                if next_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
            );
            if next_hit {
                lan.page = (lan.page + 1) % pages;
            }
        }
        if n == 0 {
            label_shadow(
                lang.text("No rooms found", "尚未发现房间"),
                30.,
                114.,
                0.86,
                IVORY,
            );
            label(
                lang.text(
                    "Create a room or enter the host address",
                    "可在右侧创建房间或输入房主地址",
                ),
                30.,
                135.,
                0.68,
                MUTED,
            );
        }
        for (i, r) in lan
            .rooms
            .iter()
            .skip(lan.page * 5)
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .enumerate()
        {
            let rect = room_page::row(list, i);
            let enabled = r.issue().is_none();
            draw_listing(
                rect,
                pointer,
                lang,
                &r.code,
                &r.addr.to_string(),
                r.humans,
                r.capacity,
                r.compatible,
                r.playing,
            );
            if enabled && click && rect.contains(pointer) {
                self.editing = TextField::None;
                match lan.join(&r, skin) {
                    Ok(c) => self.client = Some(c),
                    Err(e) => lan.message = e,
                }
                return OnlineOutcome::Stay;
            }
        }
        label(
            lang.text(
                "Host address shown. LAN omits name, mode, map and RTT.",
                "房主显示为地址。局域网未提供昵称、模式、地图和延迟。",
            ),
            18.,
            240.,
            0.56,
            MUTED,
        );
        let code = Rect::new(302., 62., 96., 19.);
        let addr = Rect::new(302., 110., 160., 19.);
        if click {
            self.editing = if code.contains(pointer) {
                TextField::RoomCode
            } else if addr.contains(pointer) {
                TextField::LanAddr
            } else {
                TextField::None
            };
        }
        label(
            lang.text("Quick join · 4 characters", "快速加入 · 四位房号"),
            302.,
            48.,
            0.62,
            TEXT_SECONDARY,
        );
        draw_text_input_box(
            code,
            &self.room_code_text,
            self.editing == TextField::RoomCode,
            now,
        );
        let can_join_code = self.room_code_text.len() == 4;
        if (button(
            402.,
            62.,
            60.,
            lang.text("Join", "加入"),
            if can_join_code {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Disabled
            },
            9507,
        ) || submitted == TextField::RoomCode)
            && can_join_code
        {
            self.pending_code = Some((self.room_code_text.clone(), 5.));
            lan.scan(true);
        }
        draw_accent_divider(302., 89., 160., BORDER_SUBTLE);
        label(
            lang.text("Host IPv4 · optional port", "房主地址 · 端口可省略"),
            302.,
            96.,
            0.62,
            TEXT_SECONDARY,
        );
        draw_text_input_box(addr, &lan.input, self.editing == TextField::LanAddr, now);
        if (button(
            302.,
            134.,
            160.,
            lang.text("Direct join", "地址直连"),
            ButtonStyle::Primary,
            9506,
        ) || submitted == TextField::LanAddr)
            && let Err(e) = lan.direct(skin)
        {
            lan.message = e;
        }
        draw_accent_divider(302., 160., 160., BORDER_SUBTLE);
        if button(
            302.,
            166.,
            160.,
            lang.text("Hero & Nickname >", "编辑昵称与形象 >"),
            ButtonStyle::Ghost,
            9508,
        ) {
            self.open_character_requested = true;
        }
        label(
            lang.text("Trusted private networks only", "仅在可信的私有网络中联机"),
            302.,
            196.,
            0.58,
            MUTED,
        );
        if button(
            302.,
            216.,
            160.,
            lang.text("Create LAN room", "创建局域网房间"),
            ButtonStyle::Hero,
            9502,
        ) {
            match lan.host(skin) {
                Ok(c) => self.client = Some(c),
                Err(e) => lan.message = e,
            }
        }
        let msg = match lan.message.as_str() {
            "未发现该房间" => lang.text("Room not found", "未发现该房间"),
            "房间已满" => lang.text("Room full", "房间已满"),
            "版本不一致，请使用同一版游戏" => {
                lang.text("Use the same game version", "版本不一致，请使用同一版游戏")
            }
            "请输入房主 IPv4 或 IPv4:端口" => lang.text(
                "Enter host IPv4 or IPv4:port",
                "请输入房主 IPv4 或 IPv4:端口",
            ),
            "请使用同网段的私有 IPv4 和有效端口" => lang.text(
                "Use a private address on this subnet",
                "请使用同网段的私有 IPv4 和有效端口",
            ),
            "无可用广播，请检查私有网络或直接加入" | "广播不可用，请直接加入" => {
                lang.text("Broadcast unavailable. Try direct join", &lan.message)
            }
            "未找到私有 IPv4，请连接路由器后重新进入" => {
                lang.text("No private IPv4. Join a LAN first", &lan.message)
            }
            "连接超时，请检查地址、版本和防火墙" => {
                lang.text("Timed out. Check host and firewall", &lan.message)
            }
            other => other,
        };
        label(
            msg,
            302.,
            246.,
            (158. / width(msg, 1.).max(1.)).min(0.58),
            CORAL,
        );
        OnlineOutcome::Stay
    }
}

fn draw_listing(
    rect: Rect,
    pointer: Vec2,
    lang: Language,
    code: &str,
    owner: &str,
    humans: u8,
    capacity: u8,
    compatible: bool,
    playing: bool,
) {
    let enabled = compatible && humans < capacity;
    let action = if !compatible {
        lang.text("Mismatch", "版本不同")
    } else if !enabled {
        lang.text("Full", "已满")
    } else {
        lang.text("Join", "加入")
    };
    let subtitle = if playing {
        lang.text("Playing · Map --", "对局中 · 地图 --")
    } else {
        lang.text("Lobby · Map --", "等待中 · 地图 --")
    };
    room_page::RoomCard {
        code,
        owner,
        subtitle,
        count: humans.into(),
        capacity,
        ping: None,
        action,
        enabled,
    }
    .draw(rect, pointer, lang);
}
