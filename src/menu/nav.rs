//! Shared lobby navigation. The same transform is used for drawing and hit testing.
use super::*;
pub fn body(pointer: Vec2) -> Vec2 {
    let scale = 240. / 270.;
    let transform =
        Mat4::from_translation(vec3(0., 30., 0.)) * Mat4::from_scale(vec3(1., scale, 1.));
    unsafe {
        get_internal_gl().quad_gl.push_model_matrix(transform);
    }
    vec2(pointer.x, (pointer.y - 30.) / scale)
}
pub fn end() {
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
    if i == 7 {
        for j in 0..8 {
            let d = Vec2::from_angle(j as f32 * std::f32::consts::FRAC_PI_4);
            draw_line(
                c.x + d.x * 4.,
                c.y + d.y * 4.,
                c.x + d.x * 8.5,
                c.y + d.y * 8.5,
                2.,
                color,
            );
        }
        draw_circle(c.x, c.y, 5., color);
        draw_circle(c.x, c.y, 2.4, color_u8!(9, 18, 28, 255));
    } else {
        draw_circle_lines(c.x, c.y + 1., 6., 1.6, color);
        draw_rectangle(c.x - 3., c.y - 7., 6., 4., color_u8!(9, 18, 28, 255));
        draw_rectangle(c.x - 1., c.y - 8., 2., 8., color);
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
    draw_rectangle(0., 0., 480., 30., color_u8!(9, 18, 28, 255));
    draw_rectangle(0., 29., 480., 1., color_u8!(126, 92, 52, 255));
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
        let active = pages.get(i) == Some(&page);
        let over = rect.contains(p);
        let col = if active {
            GOLD
        } else if over {
            AQUA
        } else {
            IVORY
        };
        if active || over {
            draw_rectangle(x, 2., w, 26., with_alpha(col, 0.09));
            draw_rectangle(x, 27., w, 2., col);
        }
        if i >= 7 {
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
