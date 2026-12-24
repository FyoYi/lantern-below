use crate::menu::widgets::GOLD;
use crate::{
    editor::{
        combat::guards::{self, Member, Post},
        delta,
    },
    hero::{HeroArt, HeroSkin},
    menu::widgets::*,
    pixel_text::{label_shadow, width},
    weapon::WeaponKind,
};
use macroquad::prelude::*;
const MAP: Rect = Rect::new(233., 24., 236., 236.);
pub const TAB: Rect = Rect::new(104., 27., 70., 15.);
pub struct Draft {
    pub posts: Vec<Post>,
    pub group: usize,
    pub member: usize,
    slider: Option<usize>,
    pub crc: u32,
    pub names: crate::weapon_settings::WeaponProfiles,
    scroll: usize,
    row_motion: f32,
    pub renaming: Option<String>,
    zoom: f32,
    origin: Vec2,
    drag: Option<usize>,
    pan: Option<Vec2>,
    map: Texture2D,
    art: HeroArt,
    pub notice: &'static str,
    confirm_clear: bool,
    confirm_delete: Option<usize>,
}
impl Draft {
    pub fn new() -> Self {
        Self {
            posts: crate::profile::local(),
            group: 0,
            member: 0,
            slider: None,
            crc: 0,
            names: Default::default(),
            scroll: 0,
            row_motion: 0.,
            renaming: None,
            zoom: 1.,
            origin: Vec2::ZERO,
            drag: None,
            pan: None,
            map: crate::menu::survey(0),
            art: HeroArt::load(),
            notice: "",
            confirm_clear: false,
            confirm_delete: None,
        }
    }
    pub fn focus(&mut self) {
        self.scroll = self
            .scroll
            .min(self.group)
            .max(self.group.saturating_sub(2));
        if let Some(q) = self.posts.get(self.group)
            && !q.points.is_empty()
        {
            self.zoom = 4.;
            self.origin = (q.tile(0).as_vec2() / 384. - Vec2::splat(0.125))
                .clamp(Vec2::ZERO, Vec2::splat(0.75));
        }
    }
    fn buttons(&self, lang: crate::localization::Language) -> Vec<(Rect, String)> {
        let a = self.posts.get(self.group);
        let tr = |e, z| lang.text(e, z);
        let mut buttons = vec![(Rect::new(-20., 0., 0., 0.), String::new()); 21];
        for (k, x, y, w, h, t) in [
            (0, 8., 25., 64., 15., tr("+ Post", "+ 驻地")),
            (1, 75., 25., 64., 15., tr("+ Path", "+ 路线")),
            (16, 142., 25., 79., 15., tr("Example", "随机示例")),
            (3, 416., 242., 50., 15., tr("Reset", "复位视图")),
            (18, 8., 244., 79., 21., tr("Save", "保存生效")),
            (19, 90., 244., 64., 21., tr("Discard", "放弃修改")),
            (17, 157., 244., 64., 21., tr("Clear", "清空守卫")),
            (20, 415., 3., 54., 17., tr("Back", "返回")),
        ] {
            buttons[k] = (Rect::new(x, y, w, h), t.into());
        }
        if let Some(q) = a {
            buttons[7] = (
                Rect::new(159., 85., 62., 15.),
                if q.zone {
                    tr("Undo", "撤销顶点")
                } else {
                    tr("Undo", "撤销航点")
                }
                .into(),
            );
            if q.zone {
                let title = if let Some(n) = &self.renaming {
                    format!("{n}|")
                } else if q.name.is_empty() {
                    tr("Name post", "输入驻地名称").into()
                } else {
                    q.name.clone()
                };
                buttons[8] = (Rect::new(8., 85., 148., 15.), title);
            } else {
                buttons[8] = (
                    Rect::new(8., 85., 72., 15.),
                    if q.cycle {
                        tr("Loop", "闭合")
                    } else {
                        tr("Return", "往返")
                    }
                    .into(),
                );
                buttons[9] = (
                    Rect::new(83., 85., 73., 15.),
                    if q.spread {
                        tr("Spread", "分散")
                    } else {
                        tr("Squad", "结队")
                    }
                    .into(),
                );
            }
            for (k, x, w, t) in [
                (10, 8., 12., "<"),
                (12, 108., 12., ">"),
                (13, 122., 13., "+"),
                (14, 137., 13., "-"),
                (15, 152., 69., tr("Apply all", "应用到本组全部")),
            ] {
                buttons[k] = (Rect::new(x, 103., w, 15.), t.into());
            }
        }
        if let Some(m) = a.and_then(|p| p.members.get(self.member)) {
            let gun = |i: usize| m.guns[i].map_or(tr("None", "空"), |w| self.names.name(w, lang));
            let values = [
                HeroSkin::ALL[m.skin as usize].label(lang).to_string(),
                format!("{}", m.hp),
                format!("{:.1}×", m.damage as f32 / 10.),
                format!("{} {}", lang.text("Armor", "护甲"), m.armor),
                format!("{} {}", lang.text("Pack", "背包"), m.pack),
                format!("{} {}", lang.text("Main", "主"), gun(0)),
                format!("{} {}", lang.text("Side", "副"), gun(1)),
                format!("{} {}", lang.text("Ammo1", "主弹"), m.ammo[0]),
                format!("{} {}", lang.text("Ammo2", "副弹"), m.ammo[1]),
                format!("{} {}", lang.text("Bandage", "绷带"), m.meds[0]),
                format!("{} {}", lang.text("Medkit", "急救"), m.meds[1]),
                format!("{} {}", lang.text("Drink", "饮料"), m.meds[2]),
                format!("{} {}", lang.text("Frag", "破片"), m.throws[0]),
                format!("{} {}", lang.text("Smoke", "烟雾"), m.throws[1]),
                format!("{} {}", lang.text("Fire", "燃烧"), m.throws[2]),
            ];
            for (i, name) in values.into_iter().enumerate() {
                let r = match i {
                    0 => Rect::new(36., 121., 185., 18.),
                    1 | 2 => Rect::new(8., 140. + (i - 1) as f32 * 15., 213., 14.),
                    5 | 6 => Rect::new(8. + (i - 5) as f32 * 108., 172., 105., 16.),
                    3 | 4 | 7 | 8 => {
                        let j = if i < 5 { i - 3 } else { i - 5 };
                        Rect::new(
                            8. + (j % 2) as f32 * 108.,
                            190. + (j / 2) as f32 * 13.,
                            105.,
                            12.,
                        )
                    }
                    _ => Rect::new(
                        8. + ((i - 9) % 3) as f32 * 72.,
                        216. + ((i - 9) / 3) as f32 * 13.,
                        69.,
                        12.,
                    ),
                };
                buttons.push((r, name));
            }
        }
        buttons
    }
    fn first_member(&self) -> usize {
        self.member / 5 * 5
    }
    fn group_rows(&self) -> impl Iterator<Item = (usize, Rect)> {
        (self.scroll..self.posts.len())
            .take(3)
            .enumerate()
            .map(|(i, k)| {
                (
                    k,
                    Rect::new(8., 42. + 14. * i as f32 + self.row_motion, 213., 13.),
                )
            })
    }
    fn members(&self) -> impl Iterator<Item = (usize, Rect)> {
        let first = self.first_member();
        (first..self.posts.get(self.group).map_or(0, |q| q.members.len()))
            .take(5)
            .enumerate()
            .map(|(i, k)| (k, Rect::new(21. + 17. * i as f32, 103., 16., 15.)))
    }
    pub fn update(&mut self, p: Vec2) -> crate::gun_menu::Event {
        use crate::gun_menu::Event;
        let left = is_mouse_button_pressed(MouseButton::Left);
        let right = is_mouse_button_pressed(MouseButton::Right);
        let board = &delta::map().board;
        let n = guards::total(&self.posts);
        let esc = is_key_pressed(KeyCode::Escape);
        if let Some(name) = self.renaming.as_mut() {
            while let Some(c) = get_char_pressed() {
                if !c.is_control() && name.chars().count() < 12 {
                    name.push(c);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                name.pop();
            }
            if esc {
                self.renaming = None;
                return Event::None;
            }
            if is_key_pressed(KeyCode::Enter) || left {
                self.posts[self.group].name = name.trim().to_string();
                self.renaming = None;
            } else {
                return Event::None;
            }
        }
        let wheel = mouse_wheel().1;
        let down = is_mouse_button_down(MouseButton::Left);
        if !down || left {
            self.slider = None;
        }
        if left
            && Rect::new(47., 140., 132., 29.).contains(p)
            && self.posts.get(self.group).is_some()
        {
            self.slider = Some(if p.y < 155. { 0 } else { 1 });
        }
        if let Some(k) = self.slider {
            if let Some(m) = self
                .posts
                .get_mut(self.group)
                .and_then(|q| q.members.get_mut(self.member))
            {
                let t = ((p.x - 47.) / 132.).clamp(0., 1.);
                if k == 0 {
                    m.hp = 20 + (180. * t).round() as u16;
                } else {
                    m.damage = 1 + (14. * t).round() as u8;
                }
                self.notice = "";
            }
            return Event::None;
        }
        self.row_motion *= (1. - get_frame_time() * 18.).max(0.);
        if wheel != 0. && Rect::new(8., 41., 213., 43.).contains(p) {
            let prev = self.scroll;
            self.scroll = (self.scroll as i32 - wheel.signum() as i32)
                .clamp(0, self.posts.len().saturating_sub(3) as i32)
                as usize;
            self.row_motion = (self.scroll as f32 - prev as f32) * 1.5;
        }
        if wheel != 0.
            && Rect::new(8., 102., 142., 17.).contains(p)
            && let Some(q) = self.posts.get(self.group)
        {
            self.member =
                (self.member as i32 - wheel.signum() as i32).clamp(0, q.count as i32 - 1) as usize;
        }
        if left {
            let row = self.group_rows().find(|(_, r)| r.contains(p));
            if let Some((k, _)) = row {
                self.confirm_clear = false;
                if p.x >= 204. {
                    if self.confirm_delete == Some(k) {
                        self.posts.remove(k);
                        self.scroll = self.scroll.min(self.posts.len().saturating_sub(3));
                        self.confirm_delete = None;
                    } else {
                        self.confirm_delete = Some(k);
                        self.notice = "再点一次 × 确认删除该守卫组";
                        return Event::None;
                    }
                } else {
                    self.confirm_delete = None;
                }
                self.group = k.min(self.posts.len().saturating_sub(1));
                self.member = 0;
                self.focus();
                self.notice = "";
                return Event::None;
            }
            let member = self.members().find(|(_, r)| r.contains(p));
            if let Some((k, _)) = member {
                self.confirm_clear = false;
                self.confirm_delete = None;
                self.member = k;
                return Event::None;
            }
        }
        if esc {
            return Event::CloseGuards;
        }
        if !is_mouse_button_down(MouseButton::Left) {
            self.drag = None;
        }
        if !is_mouse_button_down(MouseButton::Middle) {
            self.pan = None;
        }
        if MAP.contains(p) && !(p.y >= 241. && p.x >= 415.) {
            if left || right || self.drag.is_some() {
                self.notice = "";
            }
            let cursor = (p - MAP.point()) / MAP.w;
            let at = self.origin + cursor / self.zoom;
            self.zoom = (self.zoom * 1.18f32.powf(mouse_wheel().1)).clamp(1., 16.);
            self.origin = at - cursor / self.zoom;
            if is_mouse_button_down(MouseButton::Middle)
                && let Some(last) = self.pan.replace(p)
            {
                self.origin += (last - p) / (self.zoom * MAP.w);
            }
            self.origin = self
                .origin
                .clamp(Vec2::ZERO, Vec2::splat(1. - 1. / self.zoom));
            if let Some(q) = self.posts.get_mut(self.group) {
                if right {
                    q.points.pop();
                    self.drag = None;
                }
                let t = (at * 384.)
                    .floor()
                    .as_ivec2()
                    .clamp(IVec2::ZERO, IVec2::splat(383));
                let tile = if q.zone {
                    Some([t.x as u16, t.y as u16])
                } else {
                    guards::snap(board, t)
                };
                if left {
                    self.drag = q.points.iter().position(|&[x, y]| {
                        (vec2(x as f32 + 0.5, y as f32 + 0.5) / 384. - at).length()
                            * self.zoom
                            * MAP.w
                            < 4.
                    });
                    if self.drag.is_none()
                        && q.points.len() < 16
                        && let Some(v) = tile
                    {
                        q.points.push(v);
                    }
                }
                if let Some(i) = self.drag
                    && let Some(v) = tile
                    && let Some(pt) = q.points.get_mut(i)
                {
                    *pt = v;
                }
            }
        } else if left
            && let Some((k, (rect, _))) = self
                .buttons(crate::localization::Language::English)
                .iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(p))
        {
            self.drag = None;
            self.notice = "";
            let len = self.posts.len();
            match k {
                0 | 1 if n < 20 => {
                    self.group = len;
                    self.scroll = len.saturating_sub(2);
                    self.member = 0;
                    self.posts.push(Post {
                        name: String::new(),
                        zone: k == 0,
                        cycle: false,
                        spread: false,
                        count: 1,
                        members: vec![Member::default()],
                        radius: 5,
                        points: vec![],
                    });
                }
                3 => {
                    self.origin = Vec2::ZERO;
                    self.zoom = 1.;
                }
                8 | 9 if len > 0 && self.posts[self.group].zone => {
                    while get_char_pressed().is_some() {}
                    self.renaming = Some(self.posts[self.group].name.clone());
                }
                16 => {
                    self.confirm_clear = false;
                    self.confirm_delete = None;
                    self.posts = guards::defaults(board, crate::editor::combat::survival::seed());
                    self.group = 0;
                    self.scroll = 0;
                    self.member = 0;
                }
                17 => {
                    self.confirm_delete = None;
                    if self.posts.is_empty() {
                        self.confirm_clear = false;
                    } else if self.confirm_clear {
                        self.posts.clear();
                        self.group = 0;
                        self.scroll = 0;
                        self.member = 0;
                        self.confirm_clear = false;
                    } else {
                        self.confirm_clear = true;
                        self.notice = "再点一次「清空守卫」确认清空";
                    }
                }
                18 => {
                    self.confirm_clear = false;
                    self.confirm_delete = None;
                    if guards::valid_plan(&self.posts) {
                        return Event::Guards(self.posts.clone());
                    } else {
                        self.notice = "检查自交、可行走格和路线连通性";
                    }
                }
                19 => {
                    self.posts = crate::profile::local();
                    self.group = 0;
                    self.scroll = 0;
                    self.member = 0;
                }
                20 => return Event::CloseGuards,
                _ => {
                    if let Some(q) = self.posts.get_mut(self.group) {
                        let j = self.member;
                        let size = q.members.len();
                        match k {
                            7 => {
                                q.points.pop();
                            }
                            8 if !q.zone => q.cycle = p.x >= rect.center().x,
                            9 if !q.zone => q.spread = p.x >= rect.center().x,
                            10..=12 => {
                                self.member = (j + if k == 10 { size - 1 } else { 1 }) % size
                            }
                            13 if n < 20 => {
                                q.members.push(Member::default());
                                q.count += 1;
                                self.member = size;
                            }
                            14 if size > 1 => {
                                q.members.remove(j);
                                q.count -= 1;
                                self.member = 0;
                            }
                            15 => {
                                let m = q.members[j];
                                q.members.fill(m);
                            }
                            21.. => {
                                let m = &mut q.members[j];
                                let d = if p.x < rect.x + 12. {
                                    -1
                                } else if p.x > rect.right() - 12. {
                                    1
                                } else {
                                    return Event::None;
                                };
                                let step = |x: u8, max: i32| (x as i32 + d).clamp(0, max) as u8;
                                match k - 21 {
                                    0 => m.skin = (m.skin as i32 + d).rem_euclid(5) as u8,
                                    1 => m.hp = (m.hp as i32 + d * 5).clamp(20, 200) as u16,
                                    2 => m.damage = (m.damage as i32 + d).clamp(1, 15) as u8,
                                    3 => m.armor = step(m.armor, 3),
                                    4 => m.pack = step(m.pack, 3),
                                    5 | 6 => {
                                        let i = k - 26;
                                        let list: Vec<_> = std::iter::once(None)
                                            .chain(
                                                WeaponKind::ALL
                                                    .into_iter()
                                                    .filter(|&w| {
                                                        if i == 0 {
                                                            crate::ammo::AmmoCaliber::for_weapon(w)
                                                                .is_some()
                                                        } else {
                                                            crate::grenade::is_sidearm_weapon(w)
                                                        }
                                                    })
                                                    .map(Some),
                                            )
                                            .collect();
                                        let old =
                                            list.iter().position(|w| *w == m.guns[i]).unwrap_or(0);
                                        m.guns[i] = list[(old as i32 + d)
                                            .rem_euclid(list.len() as i32)
                                            as usize];
                                    }
                                    7 | 8 => {
                                        let x = &mut m.ammo[k - 28];
                                        *x = (*x as i32 + d * 5).clamp(0, 500) as u16;
                                    }
                                    9..=11 => m.meds[k - 30] = step(m.meds[k - 30], 20),
                                    _ => m.throws[k - 33] = step(m.throws[k - 33], 10),
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        Event::None
    }
    pub fn draw(&self, p: Vec2, lang: crate::localization::Language) {
        let tr = |e, z| lang.text(e, z);
        let text = |r: Rect, t: &str, c: Color, max: f32| {
            let a = max.min((r.w - 3.) / width(t, 1.).max(1.));
            label_shadow(
                t,
                r.center().x - width(t, a) * 0.5,
                r.center().y - crate::pixel_text::height(t, a) * 0.5,
                a,
                c,
            );
        };
        let block = |r: Rect, c: Color| draw_rectangle(r.x, r.y, r.w, r.h, c);
        crate::menu::backdrop::landscape(0, get_time() as f32);
        block(Rect::new(0., 0., 480., 270.), color_u8!(7, 17, 26, 227));
        for (i, t) in [
            tr("Weapons", "枪械调参"),
            tr("Balance", "战斗平衡"),
            tr("Valley", "河谷布防"),
        ]
        .iter()
        .enumerate()
        {
            let x = 8. + 73. * i as f32;
            text(
                Rect::new(x, 2., 67., 18.),
                t,
                if i == 2 { GOLD } else { IVORY },
                0.76,
            );
            if i == 2 {
                draw_rectangle(x, 20., 67., 1., GOLD);
            }
        }
        text(
            Rect::new(278., 2., 126., 18.),
            &format!(
                "{}   {} / 20",
                tr("Guards", "总守卫"),
                guards::total(&self.posts)
            ),
            AQUA,
            0.77,
        );
        let current = self.posts.get(self.group);
        let unit = current.and_then(|q| q.members.get(self.member));
        let total = guards::total(&self.posts);
        let stepper = |r: Rect, plus: bool, enabled: bool| {
            let hot = enabled && r.contains(p);
            let ink = if !enabled {
                MUTED
            } else if hot {
                IVORY
            } else {
                AQUA
            };
            block(
                r,
                with_alpha(
                    ink,
                    if hot {
                        0.34
                    } else if enabled {
                        0.12
                    } else {
                        0.045
                    },
                ),
            );
            draw_hairline_rect(r, with_alpha(ink, if hot { 0.85 } else { 0.22 }));
            let c = r.center();
            draw_rectangle(c.x - 3., c.y - 0.65, 6., 1.3, ink);
            if plus {
                draw_rectangle(c.x - 0.65, c.y - 3., 1.3, 6., ink);
            }
        };
        for (k, (r, t)) in self.buttons(lang).into_iter().enumerate() {
            if k == 13 || k == 14 {
                stepper(
                    r,
                    k == 13,
                    if k == 13 {
                        total < 20
                    } else {
                        current.is_some_and(|q| q.count > 1)
                    },
                );
                continue;
            }
            if r.w == 0. {
                continue;
            }
            let c = match k {
                0 => GOLD,
                1 | 13 | 15 => AQUA,
                17 => CORAL,
                18 => BLACK,
                _ => IVORY,
            };
            let hot = r.contains(p);
            if k == 18 {
                draw_vgrad_rect(r, if hot { IVORY } else { HERO_TOP }, HERO_BOT);
            } else {
                let bg = if k == 17 {
                    Color::from_hex(0x48242c)
                } else if k == 15 || k == 1 {
                    Color::from_hex(0x144644)
                } else {
                    Color::from_hex(0x152735)
                };
                block(r, if hot { lerp_color(bg, c, 0.14) } else { bg });
                if k < 21 {
                    draw_hairline_rect(
                        r,
                        if hot || matches!(k, 0 | 1 | 15 | 17) {
                            c
                        } else {
                            HAIRLINE
                        },
                    );
                }
            }
            if matches!(k, 8 | 9)
                && let Some(q) = current.filter(|q| !q.zone)
            {
                let (names, active) = if k == 8 {
                    ([tr("Return", "往返"), tr("Loop", "闭合")], q.cycle)
                } else {
                    ([tr("Squad", "结队"), tr("Spread", "分散")], q.spread)
                };
                for (i, name) in names.iter().enumerate() {
                    let half = Rect::new(r.x + i as f32 * r.w / 2., r.y, r.w / 2., r.h);
                    if i == usize::from(active) {
                        block(half, with_alpha(AQUA, 0.17));
                        draw_rectangle(half.x, half.bottom() - 1., half.w, 1., AQUA);
                    }
                    text(
                        half,
                        name,
                        if i == usize::from(active) {
                            AQUA
                        } else {
                            MUTED
                        },
                        0.59,
                    );
                }
            } else if k >= 21 {
                let m = unit.unwrap();
                let limits = match k {
                    22 => Some((m.hp, 20, 200)),
                    23 => Some((m.damage as u16, 1, 15)),
                    24 => Some((m.armor as u16, 0, 3)),
                    25 => Some((m.pack as u16, 0, 3)),
                    28 | 29 => Some((m.ammo[k - 28], 0, 500)),
                    30..=32 => Some((m.meds[k - 30] as u16, 0, 20)),
                    33..=35 => Some((m.throws[k - 33] as u16, 0, 10)),
                    _ => None,
                };
                for (x, plus) in [(r.x, false), (r.right() - 12., true)] {
                    let button = Rect::new(x, r.y, 12., r.h);
                    if let Some((value, min, max)) = limits {
                        stepper(button, plus, if plus { value < max } else { value > min });
                    } else {
                        block(
                            button,
                            with_alpha(AQUA, if button.contains(p) { 0.25 } else { 0.08 }),
                        );
                        text(button, if plus { ">" } else { "<" }, AQUA, 0.75);
                    }
                }
                if matches!(k, 22 | 23) {
                    let m = unit.unwrap();
                    let f = if k == 22 {
                        (m.hp as f32 - 20.) / 180.
                    } else {
                        (m.damage as f32 - 1.) / 14.
                    };
                    text(
                        Rect::new(20., r.y, 26., r.h),
                        if k == 22 {
                            tr("HP", "生命")
                        } else {
                            tr("DMG", "伤害")
                        },
                        IVORY,
                        0.62,
                    );
                    draw_rectangle(47., r.y + 6., 132., 2., BORDER_DIM);
                    draw_rectangle(47., r.y + 6., 132. * f, 2., AQUA);
                    draw_rectangle(45.5 + 132. * f, r.y + 3., 3., 8., GOLD);
                    text(Rect::new(179., r.y, 30., r.h), &t, GOLD, 0.65);
                } else {
                    text(Rect::new(r.x + 12., r.y, r.w - 24., r.h), &t, c, 0.64);
                }
            } else {
                text(r, &t, c, if k == 18 { 0.8 } else { 0.64 });
            }
        }
        if self.posts != crate::profile::local() {
            text(
                Rect::new(72., 242., 14., 12.),
                "*",
                CORAL,
                0.92,
            );
        }
        for (k, r) in self.group_rows() {
            let q = &self.posts[k];
            let c = if q.zone { GOLD } else { AQUA };
            block(
                r,
                if k == self.group {
                    with_alpha(c, 0.23)
                } else if r.contains(p) {
                    CARD_TOP
                } else {
                    WELL_BG
                },
            );
            draw_rectangle(r.x, r.y, 2., r.h, c);
            let name = format!(
                "{:02}    {}   {}",
                k + 1,
                if q.zone {
                    tr("Post", "驻地")
                } else {
                    tr("Path", "路线")
                },
                q.name
            );
            label_shadow(&name, 14., r.y + 2., (139. / width(&name, 1.)).min(0.62), c);
            text(
                Rect::new(156., r.y, 43., 13.),
                &format!(
                    "{} {}",
                    q.count,
                    tr(if q.count == 1 { "unit" } else { "units" }, "人")
                ),
                IVORY,
                0.6,
            );
            text(Rect::new(204., r.y, 17., 13.), "×", CORAL, 0.75);
        }
        if self.posts.len() > 3 {
            let h = 42. / self.posts.len() as f32;
            draw_rectangle(223., 42. + h * self.scroll as f32, 1., h * 3., AQUA);
        }
        for (k, r) in self.members() {
            let selected = self.member == k;
            block(
                r,
                if selected {
                    GOLD
                } else if r.contains(p) {
                    CARD_TOP
                } else {
                    PANEL_INNER
                },
            );
            text(
                r,
                &format!("#{}", k + 1),
                if selected { INK } else { IVORY },
                0.58,
            );
        }
        if let Some(m) = unit {
            self.art.stage(
                HeroSkin::ALL[m.skin as usize],
                &Default::default(),
                vec2(21., 139.),
                0.61,
            );
        } else {
            text(
                Rect::new(9., 100., 210., 24.),
                tr("Add a post or path to start", "添加驻地或路线，开始布防"),
                MUTED,
                0.72,
            );
        }
        draw_texture_ex(
            &self.map,
            MAP.x,
            MAP.y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(
                    self.origin.x * 384.,
                    self.origin.y * 384.,
                    384. / self.zoom,
                    384. / self.zoom,
                )),
                dest_size: Some(MAP.size()),
                ..Default::default()
            },
        );
        let project = |x: f32, y: f32| {
            MAP.point() + ((vec2(x, y) + 0.5) / 384. - self.origin) * MAP.w * self.zoom
        };
        for (index, (x, y, t)) in delta::TOWNS.into_iter().enumerate() {
            let text = lang.text(
                [
                    "Pine", "Mill", "Port", "Clay", "Fields", "Beacon", "Salt", "Quarry", "Reeds",
                    "South",
                ][index],
                t,
            );
            let a = project(x as f32, y as f32);
            if !MAP.contains(a) {
                continue;
            }
            let w = width(text, 0.56) + 4.;
            for dy in [-15., 6., -28., 20.] {
                let r = Rect::new(
                    (a.x - w / 2.).clamp(MAP.x, MAP.right() - w),
                    a.y + dy,
                    w,
                    10.,
                );
                if r.y < MAP.y || r.bottom() > MAP.bottom() {
                    continue;
                }
                let blocked = Rect::new(r.x - 9., r.y - 4., r.w + 13., r.h + 13.);
                if self
                    .posts
                    .iter()
                    .flat_map(|q| &q.points)
                    .any(|v| blocked.contains(project(v[0] as f32, v[1] as f32)))
                {
                    continue;
                }
                draw_rectangle(r.x, r.y, w, 10., color_u8!(9, 18, 27, 187));
                label_shadow(text, r.x + 2., r.y + 1., 0.56, IVORY);
                break;
            }
        }
        for (i, q) in self.posts.iter().enumerate() {
            let selected = self.group == i;
            let col = if selected && (q.points.len() < 2 || !q.valid(&delta::map().board)) {
                CORAL
            } else if selected {
                GOLD
            } else if q.zone {
                ORANGE
            } else {
                AQUA
            };
            let pts: Vec<_> = q
                .points
                .iter()
                .map(|&[x, y]| project(x as f32, y as f32))
                .collect();
            if q.zone && pts.len() > 2 {
                if selected && q.simple() {
                    chase_outline(&pts, 5. * MAP.w * self.zoom / 384., col);
                }
                for y in 24..260 {
                    let y = y as f32;
                    let mut xs = vec![];
                    for j in 0..pts.len() {
                        let a = pts[j];
                        let b = pts[(j + 1) % pts.len()];
                        if (a.y > y) != (b.y > y) {
                            xs.push(
                                (a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y))
                                    .clamp(MAP.x, MAP.right()),
                            );
                        }
                    }
                    xs.sort_by(f32::total_cmp);
                    for pair in xs.chunks_exact(2) {
                        draw_rectangle(pair[0], y, pair[1] - pair[0], 1., with_alpha(col, 0.26));
                    }
                }
            }
            for (j, &a) in pts.iter().enumerate() {
                if j + 1 < pts.len() || q.zone || q.cycle {
                    let b = pts[(j + 1) % pts.len()];
                    let d = b - a;
                    let mut lo = 0f32;
                    let mut hi = 1f32;
                    for (v, w, l, h) in [
                        (a.x, d.x, MAP.x, MAP.right()),
                        (a.y, d.y, MAP.y, MAP.bottom()),
                    ] {
                        if w.abs() > 0.001 {
                            let r = (l - v) / w;
                            let s = (h - v) / w;
                            lo = lo.max(r.min(s));
                            hi = hi.min(r.max(s));
                        } else if v < l || v > h {
                            hi = -1.;
                        }
                    }
                    if hi > lo {
                        let u = a + d * lo;
                        let v = a + d * hi;
                        draw_line(u.x, u.y, v.x, v.y, if selected { 1.8 } else { 0.9 }, col);
                        if !q.zone {
                            let m = (u + v) * 0.5;
                            let r = d.normalize_or_zero() * 2.;
                            draw_triangle(m + r, m - r + r.perp(), m - r - r.perp(), col);
                        }
                    }
                }
                if MAP.contains(a) {
                    draw_circle(a.x, a.y, 2., col);
                    if selected {
                        label_shadow(
                            &(j + 1).to_string(),
                            (a.x + 2.).min(MAP.right() - 9.),
                            (a.y - 7.).max(MAP.y),
                            0.52,
                            WHITE,
                        );
                    }
                }
            }
        }
        block(Rect::new(235., 241., 180., 17.), color_u8!(8, 16, 25, 226));
        text(
            Rect::new(236., 241., 179., 17.),
            &format!(
                "{:.1}×  {}",
                self.zoom,
                tr(
                    "Wheel zoom · L place/drag · R undo · M pan",
                    "滚轮缩放 · 左键落点/拖点 · 右键撤销 · 中键平移"
                )
            ),
            IVORY,
            0.6,
        );
        let r = Rect::new(416., 242., 50., 15.);
        block(r, if r.contains(p) { CARD_TOP } else { WELL_BG });
        text(r, tr("Reset", "复位视图"), AQUA, 0.61);
        draw_hairline_rect(MAP, HAIRLINE);
        let issue = current
            .filter(|q| q.points.len() < 2 || !q.valid(&delta::map().board))
            .map(|q| {
                if !q.zone {
                    tr("Add connected walkable points", "请添加可通行且连通的航点")
                } else if q.points.len() < 3 {
                    tr("Need three vertices", "驻地至少需要三个顶点")
                } else if !q.simple() {
                    tr("Crossing or degenerate polygon", "边界自交、重叠或面积为零")
                } else {
                    tr("Too few walkable tiles", "驻地内可通行格不足")
                }
            });
        let msg = match self.notice {
            "已保存生效" => format!("{} · CRC {:08X}", tr("Saved", "配置已保存"), self.crc),
            "保存失败，请检查当前方案" => {
                tr("Save failed. Check profile", "保存失败，请检查当前方案").into()
            }
            "" => String::new(),
            _ => tr("Invalid group. Check points", "存在无效组，请检查各组落点").into(),
        };
        if issue.is_some() || !msg.is_empty() {
            block(Rect::new(240., 30., 222., 17.), WELL_BG);
            text(
                Rect::new(240., 30., 222., 17.),
                issue.unwrap_or(&msg),
                if issue.is_none() && self.notice == "已保存生效" {
                    AQUA
                } else {
                    CORAL
                },
                0.7,
            );
        }
    }
}

// Trace the exposed parts of the radius-five capsules around all edges.
// The nearest-segment check clips inward arcs and concave intersections.
fn chase_outline(pts: &[Vec2], radius: f32, col: Color) {
    let edges = || pts.iter().copied().zip(pts.iter().copied().cycle().skip(1));
    let dot = |p: Vec2| {
        if !MAP.contains(p) {
            return;
        }
        let mut inside = false;
        for (a, b) in edges() {
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
            let d = b - a;
            if p.distance(a + d * ((p - a).dot(d) / d.length_squared()).clamp(0., 1.))
                < radius - 0.05
            {
                return;
            }
        }
        if !inside {
            draw_circle(p.x, p.y, 0.55, with_alpha(col, 0.86));
        }
    };
    for (a, b) in edges() {
        let d = (b - a).normalize_or_zero();
        for j in 0..(a.distance(b) * 2.) as usize {
            if j % 12 < 7 {
                let p = a + d * j as f32 * 0.5;
                dot(p + d.perp() * radius);
                dot(p - d.perp() * radius);
            }
        }
        for j in 0..(radius * std::f32::consts::TAU * 2.) as usize {
            if j % 12 < 7 {
                dot(a + Vec2::from_angle(j as f32 * 0.5 / radius) * radius);
            }
        }
    }
}
