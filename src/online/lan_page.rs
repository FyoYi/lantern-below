use super::*;

impl OnlineController {
    pub(super) fn draw_lan(
        &mut self,
        pointer: Vec2,
        now: f32,
        audio: &mut GameAudio,lang:Language,
    ) -> OnlineOutcome {
        if is_mouse_button_pressed(MouseButton::Left)&&Rect::new(110.,20.,80.,18.).contains(pointer){self.leave_all();self.enter(self.selected_skin);return OnlineOutcome::Stay}
        let lan = self.lan.as_mut().unwrap();
        let click = is_mouse_button_pressed(MouseButton::Left);
        let esc = is_key_pressed(KeyCode::Escape);
        let skin = skin_to_u8(self.selected_skin);
        clear_background(color_u8!(10, 14, 22, 255));
        let panel = Rect::new(14., 12., 452., 246.);
        draw_soft_shadow(panel, 5., 0.45);
        draw_vgrad_rect(panel, color_u8!(15, 22, 34, 245), color_u8!(9, 14, 24, 252));
        draw_hairline_rect(panel, BORDER_GOLD);
        draw_corner_ticks(panel, 4., GOLD);
        label_shadow(lang.text("Public >","公网 >"),116.,22.,0.78,AQUA);label_shadow(lang.text("LAN","局域网联机"), 26., 22., 0.88, GOLD);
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
        if lan.busy() {
            label_shadow(lang.text("Joining...","正在连接房间…"), 175., 106., 0.8, AQUA);
            if button(197., 140., 86., lang.text("Cancel","取消"), ButtonStyle::Danger, 9510) || esc {
                lan.cancel(&mut self.client, "已取消连接");
            }
            return OnlineOutcome::Stay;
        }
        if button(394., 20., 60., lang.text("Back","返回"), ButtonStyle::Ghost, 9501) || esc {
            return OnlineOutcome::ExitToMainMenu;
        }
        if button(204., 20., 104., lang.text("Create","创建房间"), ButtonStyle::Hero, 9502) {
            self.editing = TextField::None;
            match lan.host(skin) {
                Ok(c) => self.client = Some(c),
                Err(e) => lan.message = e,
            }
            return OnlineOutcome::Stay;
        }
        if button(317., 20., 68., lang.text("Refresh","刷新"), ButtonStyle::Primary, 9503) {
            lan.scan(true)
        }
        draw_accent_divider(26., 45., 428., BORDER_GOLD);
        label(
            lang.text("Local rooms / Trusted private networks only","附近房间    ·    仅在可信的私有网络中联机"),
            27.,
            53.,
            0.54,
            AQUA,
        );
        let pages = lan.rooms.len().div_ceil(5).max(1);
        lan.page = lan.page.min(pages - 1);
        if pages > 1 {
            if button(355., 49., 24., "<", ButtonStyle::Ghost, 9504) {
                lan.page = (lan.page + pages - 1) % pages
            }
            label(
                &format!("{}/{}", lan.page + 1, pages),
                385.,
                53.,
                0.52,
                IVORY,
            );
            if button(430., 49., 24., ">", ButtonStyle::Ghost, 9505) {
                lan.page = (lan.page + 1) % pages
            }
        }
        if lan.rooms.is_empty() {
            label(
                lang.text("Create a room or enter the host address","尚未发现房间，请先创建房间或输入房主地址"),
                97.,
                113.,
                0.64,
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
            let y = 70. + i as f32 * 22.;
            label(&format!("LAN {}", r.code), 28., y + 4., 0.6, GOLD);
            label(&r.addr.to_string(), 104., y + 4., 0.54, IVORY);
            label(
                &format!("{}/{}", r.humans, r.capacity),
                255.,
                y + 4.,
                0.55,
                AQUA,
            );
            let status = if !r.compatible {
                lang.text("Mismatch","版本不同")
            } else if r.playing {
                lang.text("Playing","对局中")
            } else if r.issue().is_some() {
                lang.text("Full","已满")
            } else {
                lang.text("Lobby","等待中")
            };
            label(status, 310., y + 4., 0.52, MUTED);
            if button(382., y, 72., lang.text("Join","加入"), ButtonStyle::Primary, 9520 + i as u64) {
                self.editing = TextField::None;
                match lan.join(&r, skin) {
                    Ok(c) => self.client = Some(c),
                    Err(e) => lan.message = e,
                }
                return OnlineOutcome::Stay;
            }
        }
        draw_accent_divider(26., 183., 428., HAIRLINE);
        label(
            lang.text("Host IPv4 / optional port (192.168.1.8:7778)","房主 IPv4 地址    ·    端口可省略，例如 192.168.1.8:7778"),
            27.,
            190.,
            0.53,
            MUTED,
        );
        let input = Rect::new(26., 205., 290., 19.);
        if click {
            self.editing = if input.contains(pointer) {
                TextField::LanAddr
            } else {
                TextField::None
            }
        }
        draw_text_input_box(input, &lan.input, self.editing == TextField::LanAddr, now);
        if button(326., 205., 128., lang.text("Direct join","直接加入"), ButtonStyle::Primary, 9506) {
            if let Err(e) = lan.direct(skin) {
                lan.message = e
            }
        }
        let msg: String = lan
            .message
            .chars()
            .filter(|c| !c.is_control())
            .take(38)
            .collect();
        label(&msg, 27., 234., 0.55, CORAL);
        OnlineOutcome::Stay
    }
}
