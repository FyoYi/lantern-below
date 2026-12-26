//! Shared flat top navigation bar and uniform-aspect-ratio page container.
use super::widgets::{
    ACCENT_GOLD, BORDER_ACTIVE, BORDER_SUBTLE, SEMANTIC_DANGER, SURFACE_0, SURFACE_1, SURFACE_2,
    SURFACE_HOVER, TEXT_PRIMARY, TEXT_SECONDARY, draw_flat_panel, with_alpha,
};
use super::*;

pub const NAV_TABS: [(&str, &str, f32); 4] = [
    ("Lobby", "大厅", 46.),
    ("Hero", "角色", 46.),
    ("Armory", "武器图鉴", 62.),
    ("Workshop", "工坊", 52.),
];

pub const NAV_BAR_H: f32 = 30.0;

thread_local! {
    static IN_PAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MARK: std::cell::Cell<f32> = const { std::cell::Cell::new(-1.) };
}

pub fn full_page() -> bool {
    IN_PAGE.get()
}

/// Uniform aspect-ratio page transform (`scale = 240/270` on BOTH X and Y, horizontally centered)
/// so circles, pixel-art sprites, and CJK typography render with 1:1 square pixels and zero squash.
pub fn body(pointer: Vec2) -> Vec2 {
    IN_PAGE.set(true);
    draw_rectangle(0., NAV_BAR_H, 480., 240., with_alpha(SURFACE_0, 0.78));
    let scale = 240. / 270.;
    let x_off = (480. - 480. * scale) * 0.5;
    let transform =
        Mat4::from_translation(vec3(x_off, NAV_BAR_H, 0.)) * Mat4::from_scale(vec3(scale, scale, 1.));
    unsafe {
        get_internal_gl().quad_gl.push_model_matrix(transform);
    }
    vec2((pointer.x - x_off) / scale, (pointer.y - NAV_BAR_H) / scale)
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
                'a' => ACCENT_GOLD,
                'o' => color_u8!(224, 128, 56, 255),
                'g' => color_u8!(245, 206, 102, 255),
                'w' => TEXT_PRIMARY,
                _ => continue,
            };
            draw_rectangle(8. + i as f32 * 1.25, 4. + j as f32 * 1.25, 1.3, 1.3, color);
        }
    }
}

fn draw_bitmap_icon(bits: &[&str], origin: Vec2, color: Color) {
    let ox = origin.x.round();
    let oy = origin.y.round();
    for (row, line) in bits.iter().enumerate() {
        for (col, ch) in line.bytes().enumerate() {
            if ch == b'X' {
                draw_rectangle(ox + col as f32, oy + row as f32, 1.0, 1.0, color);
            }
        }
    }
}

fn draw_utility_icon(idx: usize, rect: Rect, color: Color) {
    let bits: &[&str] = match idx {
        // Guide `?` (11x11)
        4 => &[
            "   XXXXX   ",
            "  XX   XX  ",
            " XX     XX ",
            "       XX  ",
            "      XX   ",
            "     XX    ",
            "     XX    ",
            "           ",
            "     XX    ",
            "     XX    ",
            "           ",
        ],
        // Clean symmetric 8-tooth gear (11x11) with crisp 3x3 center bore
        5 => &[
            "    XXX    ",
            " X  XXX  X ",
            " XXXXXXXX  ",
            "  XX   XX  ",
            "XXX     XXX",
            "XXX     XXX",
            "XXX     XXX",
            "  XX   XX  ",
            "  XXXXXXXX ",
            " X  XXX  X ",
            "    XXX    ",
        ],
        // Power / Quit (11x11)
        _ => &[
            "     X     ",
            "     X     ",
            "  X  X  X  ",
            " XX  X  XX ",
            "XX   X   XX",
            "XX       XX",
            "XX       XX",
            "XX       XX",
            " XX     XX ",
            "  XX   XX  ",
            "   XXXXX   ",
        ],
    };
    let origin = vec2(
        (rect.x + (rect.w - 11.0) * 0.5).round(),
        (rect.y + (rect.h - 11.0) * 0.5).round(),
    );
    draw_bitmap_icon(bits, origin, color);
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

/// Renders the flat 4-tab + 3-icon global top bar.
/// Return indices: 0=Lobby, 1=Hero, 2=Armory, 3=Workshop, 4=Guide(?), 5=Settings(gear), 6=Quit(power).
pub fn header(page: MenuPage, p: Vec2, lang: Language, click: bool) -> Option<usize> {
    draw_rectangle(0., 0., 480., NAV_BAR_H, SURFACE_1);
    draw_rectangle(0., NAV_BAR_H - 1., 480., 1., BORDER_SUBTLE);
    lantern();

    let title = lang.text("LANTERN BELOW", "灯下遗迹");
    let title_scale = (82. / crate::pixel_text::width_bold(title, 1.).max(1.)).min(0.84);
    crate::pixel_text::label_bold_shadow(
        title,
        26.,
        ((NAV_BAR_H - crate::pixel_text::height_bold(title, title_scale)) * 0.5).round(),
        title_scale,
        ACCENT_GOLD,
    );

    // Subtle vertical divider between brand and primary tabs.
    draw_rectangle(113., 7., 1., 16., BORDER_SUBTLE);

    let mut x = 122.;
    let mut hit = None;
    let tab_pages = [
        MenuPage::MainMenu,
        MenuPage::Character,
        MenuPage::Codex,
        MenuPage::Workshop,
    ];

    for (i, (en, zh, w)) in NAV_TABS.into_iter().enumerate() {
        let rect = Rect::new(x, 3., w, 24.);
        let active = tab_pages[i] == page
            || (i == 0 && matches!(page, MenuPage::Solo | MenuPage::Multiplayer))
            || (i == 3 && page == MenuPage::Deployments);
        let over = rect.contains(p);
        if over && !active {
            draw_flat_panel(rect, SURFACE_HOVER, BORDER_SUBTLE);
        }
        let col = if active {
            ACCENT_GOLD
        } else if over {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        if active {
            let target = rect.center().x;
            let cur = if MARK.get() < 0. || cfg!(feature = "review") {
                target
            } else {
                MARK.get() + (target - MARK.get()) * (get_frame_time() * 19.).min(1.)
            };
            MARK.set(cur);
            let bar_w = (w - 8.).max(16.).round();
            draw_rectangle((cur - bar_w * 0.5).round(), NAV_BAR_H - 2., bar_w, 2., ACCENT_GOLD);
        }
        let text = lang.text(en, zh);
        if active {
            let a = ((w - 8.) / crate::pixel_text::width_bold(text, 1.).max(1.)).min(0.78);
            crate::pixel_text::label_bold_shadow(
                text,
                (x + (w - crate::pixel_text::width_bold(text, a)) * 0.5).round(),
                ((NAV_BAR_H - crate::pixel_text::height_bold(text, a)) * 0.5).round(),
                a,
                col,
            );
        } else {
            let a = ((w - 8.) / width(text, 1.).max(1.)).min(0.78);
            label_shadow(
                text,
                (x + (w - width(text, a)) * 0.5).round(),
                ((NAV_BAR_H - height(text, a)) * 0.5).round(),
                a,
                col,
            );
        }
        if click && over {
            hit = Some(i);
        }
        x += w + 6.;
    }

    // Right utility icon cluster: ? (Guide), gear (Settings), power (Quit).
    let icon_pages = [Some(MenuPage::Guide), Some(MenuPage::Settings), None];
    for (offset, icon_page) in icon_pages.into_iter().enumerate() {
        let i = 4 + offset;
        let ix = 400. + offset as f32 * 25.;
        let rect = Rect::new(ix, 4., 21., 21.);
        let active = icon_page.is_some_and(|pg| pg == page);
        let over = rect.contains(p);
        let is_quit = i == 6;

        let fill = if active {
            SURFACE_2
        } else if over {
            SURFACE_HOVER
        } else {
            SURFACE_1
        };
        let border = if active {
            BORDER_ACTIVE
        } else if over {
            if is_quit {
                SEMANTIC_DANGER
            } else {
                BORDER_ACTIVE
            }
        } else {
            BORDER_SUBTLE
        };
        draw_flat_panel(rect, fill, border);
        if active {
            draw_rectangle(rect.x + 1., NAV_BAR_H - 2., rect.w - 2., 2., ACCENT_GOLD);
        }

        let col = if active {
            ACCENT_GOLD
        } else if over {
            if is_quit {
                SEMANTIC_DANGER
            } else {
                TEXT_PRIMARY
            }
        } else {
            TEXT_SECONDARY
        };
        draw_utility_icon(i, rect, col);
        if click && over {
            hit = Some(i);
        }
    }

    hit
}

impl MenuSystem {
    pub fn go(&mut self, i: usize) -> MenuCommand {
        self.naming = false;
        if i == 6 {
            self.stack.open_confirm(ConfirmAction::QuitGame);
            return MenuCommand::None;
        }
        let page = match i {
            0 => MenuPage::MainMenu,
            1 => MenuPage::Character,
            2 => MenuPage::Codex,
            3 => MenuPage::Workshop,
            4 => MenuPage::Guide,
            5 => MenuPage::Settings,
            _ => MenuPage::MainMenu,
        };
        self.stack.navigate(page);
        self.character = page == MenuPage::Character;
        if page == MenuPage::Workshop {
            MenuCommand::Hub
        } else {
            MenuCommand::None
        }
    }
}
