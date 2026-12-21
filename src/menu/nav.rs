//! Shared lobby navigation. The same transform is used for drawing and hit testing.
use super::*;
thread_local! {
 static IN_PAGE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
 static MARK:std::cell::Cell<f32>=const{std::cell::Cell::new(-1.)};
}
pub fn full_page() -> bool {
    IN_PAGE.get()
}
pub fn body(pointer: Vec2) -> Vec2 {
    IN_PAGE.set(true);
    let scale = 240. / 270.;
    let transform =
        Mat4::from_translation(vec3(0., 30., 0.)) * Mat4::from_scale(vec3(1., scale, 1.));
    unsafe {
        get_internal_gl().quad_gl.push_model_matrix(transform);
    }
    vec2(pointer.x, (pointer.y - 30.) / scale)
}
pub fn end() {
    IN_PAGE.set(false);
    unsafe {
        get_internal_gl().quad_gl.pop_model_matrix();
    }
}
fn lantern() {
    let art = [
        "    aaa    ",
        "   a   a   ",
        "   a   a   ",
        "  aaaaaaa  ",
        " aooooooooa",
        "aaaaaaaaaaa",
        "  awwwwwa  ",
        "  awgggwa  ",
        "  awgogwa  ",
        "  awgogwa  ",
        "  awgggwa  ",
        "  awwwwwa  ",
        " aaaaaaaaa ",
        "  aaaaaaa  ",
        "     o     ",
        "    gog    ",
    ];
    for (j, line) in art.iter().enumerate() {
        for (i, c) in line.chars().enumerate() {
            let color = match c {
                'a' => GOLD,
                'o' => color_u8!(233, 114, 44, 255),
                'g' => color_u8!(255, 211, 82, 255),
                'w' => IVORY,
                _ => continue,
            };
            draw_rectangle(8. + i as f32 * 1.3, 4. + j as f32 * 1.3, 1.4, 1.4, color);
        }
    }
}
fn icon(i: usize, c: Vec2, color: Color) {
    if i == 6 {
        draw_circle_lines(c.x, c.y, 6.6, 0.85, color);
        label_shadow(
            "?",
            c.x - width("?", 0.7) / 2.,
            c.y - height("?", 0.7) / 2.,
            0.7,
            color,
        );
    } else if i == 7 {
        draw_circle_lines(c.x, c.y, 5., 1., color);
        draw_circle_lines(c.x, c.y, 2., 1., color);
        for j in 0..8 {
            let d = Vec2::from_angle(j as f32 * std::f32::consts::FRAC_PI_4);
            let a = c + d * 4.5;
            let b = c + d * 6.7;
            draw_line(a.x, a.y, b.x, b.y, 1.35, color);
        }
    } else {
        for j in 0..24 {
            let at = |k: f32| c + Vec2::from_angle(-1. + k * 5.14 / 24.) * 5.8;
            let a = at(j as f32);
            let b = at(j as f32 + 1.);
            draw_line(a.x, a.y, b.x, b.y, 1.1, color);
        }
        draw_line(c.x, c.y - 7., c.x, c.y, 1.2, color);
    }
}
impl MenuStack {
    pub fn from_lobby(&self) -> bool {
        self.pages.first() == Some(&MenuPage::MainMenu)
    }
    pub fn navigate(&mut self, page: MenuPage) {
        if self.top() == Some(page) {
            return;
        }
        if page == MenuPage::MainMenu {
            self.replace(page)
        } else {
            self.push(page)
        }
    }
}
pub fn header(page: MenuPage, p: Vec2, lang: Language, click: bool) -> Option<usize> {
    draw_rectangle(0., 0., 480., 30., color_u8!(6, 15, 24, 228));
    draw_rectangle(0., 29., 480., 1., color_u8!(180, 205, 220, 36));
    lantern();
    let title = lang.text("LANTERN BELOW", "灯下遗迹");
    label_shadow(title, 27., 9., (81. / width(title, 1.)).min(0.85), GOLD);
    let mut x = 114.;
    let mut hit = None;
    let pages = [
        MenuPage::MainMenu,
        MenuPage::Character,
        MenuPage::Codex,
        MenuPage::Workshop,
        MenuPage::Deployments,
        MenuPage::Stats,
        MenuPage::Guide,
        MenuPage::Settings,
    ];
    for (i, (en, zh, w)) in NAV_ITEMS.into_iter().enumerate() {
        let rect = Rect::new(x, 2., w, 26.);
        let active = pages.get(i) == Some(&page)
            || i == 0 && matches!(page, MenuPage::Solo | MenuPage::Multiplayer);
        let over = rect.contains(p);
        let col = if active {
            GOLD
        } else if over {
            AQUA
        } else {
            IVORY
        };
        if active {
            let target = rect.center().x;
            let x = if MARK.get() < 0. || cfg!(feature = "review") {
                target
            } else {
                MARK.get() + (target - MARK.get()) * (get_frame_time() * 19.).min(1.)
            };
            MARK.set(x);
            draw_radial_glow(vec2(x, 26.), 18., with_alpha(GOLD, 0.12), 20);
            draw_rectangle(x - w * 0.4, 27., w * 0.8, 1., GOLD);
        } else if over {
            draw_rectangle(x + 4., 27., w - 8., 0.7, AQUA);
        }
        if i >= 6 {
            icon(i, rect.center(), col)
        } else {
            let text = lang.text(en, zh);
            let a = ((w - 5.) / width(text, 1.)).min(0.74);
            label_shadow(
                text,
                x + (w - width(text, a)) / 2.,
                (30. - height(text, a)) / 2.,
                a,
                col,
            );
        }
        if click && over {
            hit = Some(i);
        }
        x += w + 1.;
    }
    hit
}
impl MenuSystem {
    pub fn go(&mut self, i: usize) -> MenuCommand {
        self.naming = false;
        if i == 8 {
            self.stack.open_confirm(ConfirmAction::QuitGame);
            return MenuCommand::None;
        }
        let page = [
            MenuPage::MainMenu,
            MenuPage::Character,
            MenuPage::Codex,
            MenuPage::Workshop,
            MenuPage::Deployments,
            MenuPage::Stats,
            MenuPage::Guide,
            MenuPage::Settings,
        ][i];
        self.stack.navigate(page);
        self.character = page == MenuPage::Character;
        if page == MenuPage::Workshop {
            MenuCommand::Hub
        } else {
            MenuCommand::None
        }
    }
}
