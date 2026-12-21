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
const MAP: Rect = Rect::new(224., 12., 248., 248.);
pub const TAB: Rect = Rect::new(104., 27., 70., 15.);
pub struct Draft {
    pub posts: Vec<Post>,
    pub group: usize,
    pub member: usize,
    pub list: Option<bool>,
    scroll: usize,
    pub renaming: Option<String>,
    zoom: f32,
    origin: Vec2,
    drag: Option<usize>,
    pan: Option<Vec2>,
    map: Texture2D,
    art: HeroArt,
    pub notice: &'static str,
}
impl Draft {
    pub fn new() -> Self {
        Self {
            posts: crate::profile::local(),
            group: 0,
            member: 0,
            list: None,
            scroll: 0,
            renaming: None,
            zoom: 1.,
            origin: Vec2::ZERO,
            drag: None,
            pan: None,
            map: crate::menu::survey(0),
            art: HeroArt::load(),
            notice: "",
        }
    }
    pub fn focus(&mut self) {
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
        let mut buttons = vec![];
        let mut row = |y: f32, names: Vec<String>| {
            let w = 208. / names.len() as f32;
            for (i, name) in names.into_iter().enumerate() {
                buttons.push((Rect::new(9. + w * i as f32, y, w - 2., 14.), name));
            }
        };
        row(
            24.,
            vec![
                lang.text("+ Post", "+ 驻地").into(),
                lang.text("+ Path", "+ 路线").into(),
                lang.text("Delete", "删除组").into(),
                lang.text("Reset", "复位").into(),
            ],
        );
        row(
            40.,
            vec![
                "<".into(),
                a.map_or(lang.text("Empty", "空白").into(), |p| {
                    format!(
                        "{} {}/{}",
                        if p.zone {
                            lang.text("Post", "驻地")
                        } else {
                            lang.text("Path", "路线")
                        },
                        self.group + 1,
                        self.posts.len()
                    )
                }),
                ">".into(),
            ],
        );
        row(
            56.,
            vec![
                lang.text("Undo", "撤销点").into(),
                if a.is_some_and(|p| p.cycle) {
                    lang.text("Loop", "闭合")
                } else {
                    lang.text("Return", "往返")
                }
                .into(),
                if a.is_some_and(|p| p.spread) {
                    lang.text("Spread", "分散")
                } else {
                    lang.text("Squad", "结队")
                }
                .into(),
            ],
        );
        row(
            72.,
            vec![
                "<".into(),
                format!(
                    "{} {}/{}",
                    lang.text("Unit", "守卫"),
                    if a.is_some() { self.member + 1 } else { 0 },
                    a.map_or(0, |p| p.count)
                ),
                ">".into(),
                lang.text("+ Unit", "+ 人").into(),
                lang.text("- Unit", "- 人").into(),
            ],
        );
        row(
            88.,
            vec![
                lang.text("Copy to group", "应用到本组全部").into(),
                lang.text("Example", "随机示例").into(),
                lang.text("Clear all", "清空全部").into(),
            ],
        );
        row(
            240.,
            vec![
                lang.text("Save", "保存生效").into(),
                lang.text("Discard", "放弃修改").into(),
                lang.text("Back", "返回").into(),
            ],
        );
        if let Some(post) = a.filter(|q| q.zone) {
            buttons[8].1 = lang.text("Rename", "驻地命名").into();
            buttons[9].1 = if post.name.is_empty() {
                format!("#{:02}", self.group + 1)
            } else {
                post.name.clone()
            };
        }
        if a.is_some() {
            buttons[5].1 = format!("{}  {}", lang.text("List", "列表"), buttons[5].1);
            buttons[11].1 = format!("{} {}", lang.text("List", "列表"), buttons[11].1);
        }
        if let Some(m) = a.and_then(|p| p.members.get(self.member)) {
            let gun = |i: usize| m.guns[i].map_or(lang.text("None", "空"), |w| w.label());
            let values = [
                HeroSkin::ALL[m.skin as usize].label(lang).to_string(),
                format!("HP {}", m.hp),
                format!("{} ×{:.1}", lang.text("DMG", "伤害"), m.damage as f32 / 10.),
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
                buttons.push((
                    Rect::new(
                        9. + 69. * (i % 3) as f32,
                        106. + 17. * (i / 3) as f32,
                        67.,
                        15.,
                    ),
                    name,
                ));
            }
        }
        buttons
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
            if esc || left && Rect::new(113., 138., 98., 22.).contains(p) {
                self.renaming = None;
            } else if is_key_pressed(KeyCode::Enter)
                || left && Rect::new(12., 138., 96., 22.).contains(p)
            {
                self.posts[self.group].name = name.trim().to_string();
                self.renaming = None;
            }
            return Event::None;
        }
        if let Some(members) = self.list {
            let size = if members {
                self.posts[self.group].members.len()
            } else {
                self.posts.len()
            };
            let wheel = mouse_wheel().1.signum() as i32;
            let turn = if mouse_wheel().1 != 0. {
                -wheel
            } else if left && p.y >= 222. && p.y <= 240. {
                if p.x < 75. {
                    -8
                } else if p.x < 145. {
                    8
                } else {
                    0
                }
            } else {
                0
            };
            self.scroll =
                (self.scroll as i32 + turn).clamp(0, size.saturating_sub(8) as i32) as usize;
            if esc || left && (p.x > 217. || p.y < 42. || p.y >= 222. && p.x >= 145.) {
                self.list = None;
            } else if left && (62.0..222.).contains(&p.y) {
                let i = self.scroll + ((p.y - 62.) / 20.) as usize;
                if i < size {
                    if members {
                        self.member = i;
                    } else {
                        self.group = i;
                        self.member = 0;
                        self.focus();
                    }
                    self.list = None;
                }
            }
            return Event::None;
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
        if MAP.contains(p) {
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
                            * 248.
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
        } else if (left || right)
            && let Some(k) = self
                .buttons(crate::localization::Language::English)
                .iter()
                .position(|(r, _)| r.contains(p))
        {
            self.drag = None;
            self.notice = "";
            let len = self.posts.len();
            match k {
                0 | 1 if n < 20 => {
                    self.group = len;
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
                2 if len > 0 => {
                    self.posts.remove(self.group);
                    self.group = 0;
                    self.member = 0;
                }
                3 => {
                    self.origin = Vec2::ZERO;
                    self.zoom = 1.;
                }
                5 | 11 if len > 0 => {
                    self.list = Some(k == 11);
                    self.scroll = if k == 11 { self.member } else { self.group }.saturating_sub(4);
                }
                8 | 9 if len > 0 && self.posts[self.group].zone => {
                    while get_char_pressed().is_some() {}
                    self.renaming = Some(self.posts[self.group].name.clone());
                }
                4 | 6 if len > 0 => {
                    self.group = (self.group + if k == 4 { len - 1 } else { 1 }) % len;
                    self.member = 0;
                    self.focus();
                }
                16 => {
                    self.posts = guards::defaults(board, crate::editor::combat::survival::seed());
                    self.group = 0;
                    self.member = 0;
                }
                17 => {
                    self.posts.clear();
                    self.group = 0;
                    self.member = 0;
                }
                18 => {
                    if guards::valid_plan(&self.posts) {
                        return Event::Guards(self.posts.clone());
                    } else {
                        self.notice = "检查自交、可行走格和路线连通性";
                    }
                }
                19 => {
                    self.posts = crate::profile::local();
                    self.group = 0;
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
                            8 if !q.zone => q.cycle = !q.cycle,
                            9 if !q.zone => q.spread = !q.spread,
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
                                let d = if right { -1 } else { 1 };
                                let step =
                                    |x: u8, max: i32| (x as i32 + d).rem_euclid(max + 1) as u8;
                                match k - 21 {
                                    0 => m.skin = step(m.skin, 4),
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
        draw_rectangle(0., 0., 480., 270., color_u8!(9, 17, 26, 255));
        label_shadow(
            &format!(
                "{}  {} / 20",
                lang.text("VALLEY   /   GUARDS", "河谷布防   /   总守卫"),
                guards::total(&self.posts)
            ),
            10.,
            6.,
            0.91,
            GOLD,
        );
        for (k, (r, s)) in self.buttons(lang).iter().enumerate() {
            draw_rectangle(
                r.x,
                r.y,
                r.w,
                r.h,
                if r.contains(p) {
                    color_u8!(74, 90, 97, 255)
                } else {
                    color_u8!(28, 45, 59, 255)
                },
            );
            let a = ((r.w - 4.) / width(s, 1.).max(1.)).min(0.67);
            label_shadow(
                s,
                r.x + (r.w - width(s, a)) * 0.5,
                r.y + 2.,
                a,
                if k == 18 {
                    GOLD
                } else if k == 5 || k == 11 {
                    AQUA
                } else {
                    IVORY
                },
            );
        }
        if let Some(m) = self
            .posts
            .get(self.group)
            .and_then(|a| a.members.get(self.member))
        {
            self.art.draw_frame_skin(
                HeroSkin::ALL[m.skin as usize],
                0,
                0,
                vec2(27., 232.),
                false,
                WHITE,
            );
        }
        label_shadow(
            lang.text(
                "L/R adjust   /   Drag points",
                "左键增加 / 右键减少 · 拖动顶点",
            ),
            48.,
            194.,
            0.6,
            IVORY,
        );
        label_shadow(
            lang.text(
                "Wheel zoom   MMB pan   RMB undo",
                "滚轮缩放 · 中键平移 · 右键撤销",
            ),
            48.,
            207.,
            0.6,
            MUTED,
        );
        label_shadow(
            match self.notice {
                "" => "",
                "已保存生效" => lang.text("Saved and active", self.notice),
                "保存失败，请检查当前方案" => lang.text("Could not save active profile", self.notice),
                _ => lang.text("Check crossings, ground and paths", self.notice),
            },
            48.,
            221.,
            0.6,
            GOLD,
        );
        if let Some(members) = self.list {
            draw_rectangle(6., 40., 212., 201., color_u8!(10, 21, 32, 255));
            let post = &self.posts[self.group];
            let size = if members {
                post.members.len()
            } else {
                self.posts.len()
            };
            let sel = if members { self.member } else { self.group };
            label_shadow(
                &format!(
                    "{}    {} / {}",
                    if members {
                        lang.text("MEMBERS", "本组成员")
                    } else {
                        lang.text("POSTS  /  PATHS", "驻地与巡逻路线")
                    },
                    sel + 1,
                    size
                ),
                12.,
                44.,
                0.8,
                GOLD,
            );
            let offset = self.scroll.min(size.saturating_sub(8));
            for i in offset..size.min(offset + 8) {
                let y = 62. + (i - offset) as f32 * 20.;
                let text = if members {
                    let m = post.members[i];
                    format!(
                        "#{:02}   {}   HP {}   ×{:.1}",
                        i + 1,
                        HeroSkin::ALL[m.skin as usize].label(lang),
                        m.hp,
                        m.damage as f32 / 10.
                    )
                } else {
                    let q = &self.posts[i];
                    format!(
                        "#{:02}   {}   {}    {} {}",
                        i + 1,
                        if q.zone {
                            lang.text("Post", "驻地")
                        } else {
                            lang.text("Path", "路线")
                        },
                        q.name,
                        q.count,
                        lang.text("units", "人")
                    )
                };
                let r = Rect::new(9., y, 205., 18.);
                draw_rectangle(
                    r.x,
                    y,
                    r.w,
                    r.h,
                    if i == sel {
                        color_u8!(93, 65, 32, 255)
                    } else if r.contains(p) {
                        color_u8!(42, 72, 81, 255)
                    } else {
                        color_u8!(23, 41, 54, 255)
                    },
                );
                label_shadow(
                    &text,
                    13.,
                    y + 3.,
                    (196. / width(&text, 1.)).min(0.73),
                    if i == sel { GOLD } else { IVORY },
                );
            }
            for (i, t) in [
                lang.text("< Prev", "上页"),
                lang.text("Next >", "下页"),
                lang.text("Close", "收起"),
            ]
            .iter()
            .enumerate()
            {
                label_shadow(t, 14. + i as f32 * 69., 225., 0.7, AQUA);
            }
        }
        if let Some(name) = &self.renaming {
            draw_rectangle(7., 45., 210., 138., color_u8!(9, 20, 31, 255));
            label_shadow(
                lang.text("Post name   /   12 max", "驻地名称   /   最多 12 字"),
                14.,
                66.,
                0.8,
                GOLD,
            );
            draw_rectangle(12., 96., 199., 25., color_u8!(30, 50, 65, 255));
            label_shadow(&format!("{name}_"), 16., 101., 0.85, IVORY);
            label_shadow(lang.text("OK", "确定"), 31., 141., 0.83, AQUA);
            label_shadow(lang.text("Cancel", "取消"), 135., 141., 0.83, IVORY);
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
            let col = if q.zone && q.points.len() >= 3 && !q.simple() {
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
                for y in 12..260 {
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
        draw_hairline_rect(MAP, GOLD);
    }
}
