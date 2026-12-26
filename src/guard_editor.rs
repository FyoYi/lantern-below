use crate::{
    editor::{
        combat::guards::{self, Member, Post},
        delta,
    },
    hero::{HeroArt, HeroSkin},
    menu::widgets::{
        ACCENT_GOLD, ACCENT_GOLD_HI, ACCENT_GOLD_PRESS, BORDER_ACTIVE, BORDER_SUBTLE, MicroIcon,
        SEMANTIC_DANGER, SEMANTIC_DANGER_BG, SEMANTIC_DANGER_HOVER, SEMANTIC_OK, SURFACE_0,
        SURFACE_1, SURFACE_2, SURFACE_HOVER, TEXT_DISABLED, TEXT_PRIMARY, TEXT_SECONDARY,
        draw_flat_panel, draw_hairline_rect, draw_micro_icon, with_alpha,
    },
    pixel_text::{label, label_shadow, width},
    weapon::WeaponKind,
};
use macroquad::prelude::*;
const MAP: Rect = Rect::new(233., 24., 236., 236.);
pub const TAB: Rect = Rect::new(154., 3., 67., 18.);
const UNIT_TABS: [Rect; 2] = [
    Rect::new(8., 121., 106., 15.),
    Rect::new(115., 121., 106., 15.),
];
pub struct Draft {
    pub posts: Vec<Post>,
    pub group: usize,
    pub member: usize,
    unit_tab: usize,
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
    confirm_example_until: Option<f64>,
    confirm_discard_until: Option<f64>,
    confirm_exit_until: Option<f64>,
}
impl Draft {
    pub fn new() -> Self {
        Self {
            posts: crate::profile::local(),
            group: 0,
            member: 0,
            unit_tab: 0,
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
            confirm_example_until: None,
            confirm_discard_until: None,
            confirm_exit_until: None,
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
        let now = get_time();
        let ex_confirming = self.confirm_example_until.is_some_and(|u| now < u);
        let disc_confirming = self.confirm_discard_until.is_some_and(|u| now < u);
        for (k, x, y, w, h, t) in [
            (0, 8., 25., 64., 15., tr("+ Post", "+ 驻地")),
            (1, 75., 25., 64., 15., tr("+ Path", "+ 路线")),
            (
                16,
                142.,
                25.,
                79.,
                15.,
                if ex_confirming {
                    tr("Confirm?", "确认随机?")
                } else {
                    tr("Example", "随机示例")
                },
            ),
            (3, 416., 242., 50., 15., tr("Reset", "复位视图")),
            (18, 8., 244., 79., 21., tr("Save", "保存生效")),
            (
                19,
                90.,
                244.,
                64.,
                21.,
                if disc_confirming {
                    tr("Confirm?", "确认放弃?")
                } else {
                    tr("Discard", "放弃修改")
                },
            ),
            (17, 157., 244., 64., 21., tr("Clear", "清空守卫")),
            (20, 414., 3., 56., 18., tr("Back", "返回")),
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
            let mcount = q.members.len();
            if mcount > 5 {
                for (k, x, w, t) in [
                    (10, 8., 12., "<"),
                    (12, 108., 12., ">"),
                    (13, 122., 13., "+"),
                    (14, 137., 13., "-"),
                    (15, 152., 69., tr("Apply all", "应用到本组全部")),
                ] {
                    buttons[k] = (Rect::new(x, 103., w, 15.), t.into());
                }
            } else {
                let pill_end = 8. + mcount as f32 * 17.;
                for (k, x, w, t) in [
                    (13, pill_end + 2., 13., "+"),
                    (14, pill_end + 17., 13., "-"),
                    (15, pill_end + 32., 69., tr("Apply all", "应用到本组全部")),
                ] {
                    buttons[k] = (Rect::new(x, 103., w, 15.), t.into());
                }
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
                let r = if self.unit_tab == 0 {
                    match i {
                        0 => Rect::new(36., 141., 185., 18.),
                        1 => Rect::new(8., 162., 213., 16.),
                        2 => Rect::new(8., 180., 213., 16.),
                        5 | 6 => Rect::new(8. + (i - 5) as f32 * 108., 199., 105., 17.),
                        3 => Rect::new(8., 219., 213., 17.),
                        _ => Rect::new(-20., 0., 0., 0.),
                    }
                } else {
                    match i {
                        4 => Rect::new(8., 142., 213., 18.),
                        7 | 8 => Rect::new(8. + (i - 7) as f32 * 108., 168., 105., 18.),
                        9..=11 => Rect::new(8. + (i - 9) as f32 * 72., 194., 69., 18.),
                        12..=14 => Rect::new(8. + (i - 12) as f32 * 72., 220., 69., 18.),
                        _ => Rect::new(-20., 0., 0., 0.),
                    }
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
        let q = self.posts.get(self.group);
        let start_x = if q.is_some_and(|p| p.members.len() > 5) {
            21.
        } else {
            8.
        };
        (first..q.map_or(0, |q| q.members.len()))
            .take(5)
            .enumerate()
            .map(move |(i, k)| (k, Rect::new(start_x + 17. * i as f32, 103., 16., 15.)))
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
            && self.unit_tab == 0
            && Rect::new(47., 162., 132., 34.).contains(p)
            && self.posts.get(self.group).is_some()
        {
            self.slider = Some(if p.y < 179. { 0 } else { 1 });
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
            if self.posts.get(self.group).is_some()
                && let Some(idx) = UNIT_TABS.iter().position(|r| r.contains(p))
            {
                self.unit_tab = idx;
                self.slider = None;
                return Event::None;
            }
        }
        if esc {
            let now = get_time();
            if self.posts == crate::profile::local()
                || self.confirm_exit_until.is_some_and(|u| now < u)
            {
                self.confirm_exit_until = None;
                return Event::CloseGuards;
            }
            self.confirm_exit_until = Some(now + 2.5);
            self.notice = "再按一次确认放弃未保存布防";
            return Event::None;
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
                    self.confirm_discard_until = None;
                    self.confirm_exit_until = None;
                    let now = get_time();
                    if self.confirm_example_until.is_some_and(|u| now < u) {
                        self.confirm_example_until = None;
                        self.posts = guards::defaults(board, crate::editor::combat::survival::seed());
                        self.group = 0;
                        self.scroll = 0;
                        self.member = 0;
                    } else {
                        self.confirm_example_until = Some(now + 2.5);
                        self.notice = "再点一次「随机示例」确认覆盖";
                    }
                }
                17 => {
                    self.confirm_delete = None;
                    self.confirm_example_until = None;
                    self.confirm_discard_until = None;
                    self.confirm_exit_until = None;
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
                    self.confirm_example_until = None;
                    self.confirm_discard_until = None;
                    self.confirm_exit_until = None;
                    if guards::valid_plan(&self.posts) {
                        return Event::Guards(self.posts.clone());
                    } else {
                        self.notice = "检查自交、可行走格和路线连通性";
                    }
                }
                19 => {
                    self.confirm_clear = false;
                    self.confirm_delete = None;
                    self.confirm_example_until = None;
                    self.confirm_exit_until = None;
                    let now = get_time();
                    if self.confirm_discard_until.is_some_and(|u| now < u) {
                        self.confirm_discard_until = None;
                        self.posts = crate::profile::local();
                        self.group = 0;
                        self.scroll = 0;
                        self.member = 0;
                    } else {
                        self.confirm_discard_until = Some(now + 2.5);
                        self.notice = "再点一次「放弃修改」确认还原";
                    }
                }
                20 => {
                    let now = get_time();
                    if self.posts == crate::profile::local()
                        || self.confirm_exit_until.is_some_and(|u| now < u)
                    {
                        self.confirm_exit_until = None;
                        return Event::CloseGuards;
                    }
                    self.confirm_exit_until = Some(now + 2.5);
                    self.notice = "再按一次确认放弃未保存布防";
                }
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
        block(Rect::new(0., 0., 480., 270.), with_alpha(SURFACE_0, 0.92));
        // Top navigation bar (shared 0..480, y=0..24 shell with gun_menu.rs)
        block(Rect::new(0., 0., 480., 24.), SURFACE_1);
        draw_rectangle(0., 23., 480., 1., BORDER_SUBTLE);
        // Left inspector column container
        draw_flat_panel(Rect::new(4., 24., 225., 244.), SURFACE_1, BORDER_SUBTLE);
        for (i, t) in [
            tr("Weapons", "枪械调参"),
            tr("Balance", "战斗平衡"),
            tr("Valley", "河谷布防"),
        ]
        .iter()
        .enumerate()
        {
            let x = 8. + 73. * i as f32;
            let tab_r = Rect::new(x, 3., 67., 18.);
            let active = i == 2;
            let hot = tab_r.contains(p);
            if active {
                draw_flat_panel(tab_r, SURFACE_2, BORDER_ACTIVE);
                draw_rectangle(x + 1., 19., 65., 2., ACCENT_GOLD);
            } else if hot {
                block(tab_r, SURFACE_HOVER);
            }
            text(
                tab_r,
                t,
                if active || hot {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                },
                0.76,
            );
        }
        text(
            Rect::new(278., 3., 126., 18.),
            &format!(
                "{}   {} / 20",
                tr("Guards", "总守卫"),
                guards::total(&self.posts)
            ),
            ACCENT_GOLD,
            0.77,
        );
        let current = self.posts.get(self.group);
        let unit = current.and_then(|q| q.members.get(self.member));
        let total = guards::total(&self.posts);
        if unit.is_some() {
            draw_flat_panel(Rect::new(7., 120., 215., 17.), SURFACE_0, BORDER_SUBTLE);
            let tab_labels = [
                tr("Base & Gear", "基础与武装"),
                tr("Supplies", "补给"),
            ];
            for (idx, (&tr_rect, &lbl)) in UNIT_TABS.iter().zip(tab_labels.iter()).enumerate() {
                let active = self.unit_tab == idx;
                let hot = tr_rect.contains(p);
                if active {
                    draw_flat_panel(tr_rect, SURFACE_2, BORDER_ACTIVE);
                    draw_rectangle(
                        tr_rect.x + 1.,
                        tr_rect.bottom() - 2.,
                        tr_rect.w - 2.,
                        2.,
                        ACCENT_GOLD,
                    );
                } else if hot {
                    block(tr_rect, SURFACE_HOVER);
                }
                text(
                    tr_rect,
                    lbl,
                    if active {
                        ACCENT_GOLD
                    } else if hot {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                    0.66,
                );
            }
            if self.unit_tab == 1 {
                for y in [164., 190., 216.] {
                    draw_line(8., y, 221., y, 1., BORDER_SUBTLE);
                }
            }
        }
        let stepper = |r: Rect, plus: bool, enabled: bool| {
            let hot = enabled && r.contains(p);
            let fill = if !enabled {
                SURFACE_0
            } else if hot {
                SURFACE_HOVER
            } else {
                SURFACE_2
            };
            let border = if !enabled {
                with_alpha(BORDER_SUBTLE, 0.55)
            } else if hot {
                BORDER_ACTIVE
            } else {
                BORDER_SUBTLE
            };
            let ink = if !enabled {
                TEXT_DISABLED
            } else if hot {
                ACCENT_GOLD
            } else {
                TEXT_PRIMARY
            };
            draw_flat_panel(r, fill, border);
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
            let hot = r.contains(p);
            let pressed = hot && is_mouse_button_down(MouseButton::Left);
            let is_clear = k == 17;
            let is_save = k == 18;
            let is_confirming_ex =
                k == 16 && self.confirm_example_until.is_some_and(|u| get_time() < u);
            let is_confirming_disc =
                k == 19 && self.confirm_discard_until.is_some_and(|u| get_time() < u);
            let c = match k {
                0 | 1 => {
                    if hot {
                        ACCENT_GOLD
                    } else {
                        TEXT_PRIMARY
                    }
                }
                15 => ACCENT_GOLD,
                16 if is_confirming_ex => ACCENT_GOLD,
                19 if is_confirming_disc => ACCENT_GOLD,
                17 => {
                    if hot || self.confirm_clear {
                        TEXT_PRIMARY
                    } else {
                        color_u8!(236, 176, 176, 255)
                    }
                }
                18 => SURFACE_0,
                _ => TEXT_PRIMARY,
            };
            if is_save {
                let fill = if pressed {
                    ACCENT_GOLD_PRESS
                } else if hot {
                    ACCENT_GOLD_HI
                } else {
                    ACCENT_GOLD
                };
                draw_flat_panel(r, fill, fill);
            } else if is_clear {
                let fill = if pressed {
                    color_u8!(46, 20, 24, 248)
                } else if hot || self.confirm_clear {
                    SEMANTIC_DANGER_HOVER
                } else {
                    SEMANTIC_DANGER_BG
                };
                let border = if hot || self.confirm_clear {
                    SEMANTIC_DANGER
                } else {
                    with_alpha(SEMANTIC_DANGER, 0.72)
                };
                draw_flat_panel(r, fill, border);
            } else if matches!(k, 8 | 9) && current.is_some_and(|q| !q.zone) {
                draw_flat_panel(r, SURFACE_0, BORDER_SUBTLE);
            } else if k < 21 {
                let fill = if pressed {
                    SURFACE_1
                } else if hot {
                    SURFACE_HOVER
                } else {
                    SURFACE_2
                };
                let border = if is_confirming_ex || is_confirming_disc {
                    ACCENT_GOLD
                } else if matches!(k, 0 | 1) {
                    if hot {
                        ACCENT_GOLD
                    } else {
                        BORDER_SUBTLE
                    }
                } else if hot {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                };
                draw_flat_panel(r, fill, border);
            } else if !matches!(k, 22 | 23) {
                draw_flat_panel(r, SURFACE_0, if hot { BORDER_ACTIVE } else { BORDER_SUBTLE });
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
                    let is_on = i == usize::from(active);
                    if is_on {
                        block(half, SURFACE_HOVER);
                        draw_rectangle(half.x + 1., half.bottom() - 2., half.w - 2., 2., ACCENT_GOLD);
                    }
                    text(
                        half,
                        name,
                        if is_on { ACCENT_GOLD } else { TEXT_SECONDARY },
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
                        let bhot = button.contains(p);
                        draw_flat_panel(
                            button,
                            if bhot { SURFACE_HOVER } else { SURFACE_2 },
                            if bhot { BORDER_ACTIVE } else { BORDER_SUBTLE },
                        );
                        draw_micro_icon(
                            if plus {
                                MicroIcon::ChevronRight
                            } else {
                                MicroIcon::ChevronLeft
                            },
                            button.center(),
                            if bhot { ACCENT_GOLD } else { TEXT_PRIMARY },
                        );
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
                        TEXT_PRIMARY,
                        0.62,
                    );
                    let track = Rect::new(47., (r.y + (r.h - 4.) * 0.5).round(), 132., 4.);
                    draw_flat_panel(track, SURFACE_0, BORDER_SUBTLE);
                    let fill_w = ((track.w - 2.) * f).round();
                    if fill_w > 0. {
                        draw_rectangle(track.x + 1., track.y + 1., fill_w, 2., ACCENT_GOLD);
                    }
                    let knob_x = (track.x + (track.w - 4.) * f).round();
                    draw_flat_panel(
                        Rect::new(knob_x, (track.y - 3.).round(), 4., 10.),
                        TEXT_PRIMARY,
                        ACCENT_GOLD,
                    );
                    text(Rect::new(179., r.y, 30., r.h), &t, ACCENT_GOLD, 0.65);
                } else {
                    text(Rect::new(r.x + 12., r.y, r.w - 24., r.h), &t, TEXT_PRIMARY, 0.64);
                }
            } else if matches!(k, 10 | 12) {
                draw_micro_icon(
                    if k == 10 {
                        MicroIcon::ChevronLeft
                    } else {
                        MicroIcon::ChevronRight
                    },
                    r.center(),
                    if hot { ACCENT_GOLD } else { TEXT_PRIMARY },
                );
            } else if is_save {
                let dirty = self.posts != crate::profile::local();
                let a = 0.8f32.min((r.w - if dirty { 11. } else { 3. }) / width(&t, 1.).max(1.));
                let tw = width(&t, a);
                let tx = (r.center().x - tw * 0.5 - if dirty { 3. } else { 0. }).round();
                let ty = (r.center().y - crate::pixel_text::height(&t, a) * 0.5).round();
                label(&t, tx, ty, a, c);
                if dirty {
                    draw_rectangle(
                        (tx + tw + 4.).round(),
                        (r.center().y - 1.5).round(),
                        3.,
                        3.,
                        SURFACE_0,
                    );
                }
            } else {
                text(r, &t, c, 0.64);
            }
        }
        for (k, r) in self.group_rows() {
            let q = &self.posts[k];
            let is_sel = k == self.group;
            let row_hov = r.contains(p);
            let accent = if q.zone { ACCENT_GOLD } else { SEMANTIC_OK };
            draw_flat_panel(
                r,
                if is_sel || row_hov {
                    SURFACE_HOVER
                } else {
                    SURFACE_0
                },
                if is_sel {
                    ACCENT_GOLD
                } else if row_hov {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                },
            );
            draw_rectangle(
                r.x + 1.,
                r.y + 2.,
                2.,
                r.h - 4.,
                if is_sel { ACCENT_GOLD } else { accent },
            );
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
            label_shadow(
                &name,
                14.,
                r.y + 2.,
                (139. / width(&name, 1.)).min(0.62),
                if is_sel { TEXT_PRIMARY } else { accent },
            );
            text(
                Rect::new(156., r.y, 43., 13.),
                &format!(
                    "{} {}",
                    q.count,
                    tr(if q.count == 1 { "unit" } else { "units" }, "人")
                ),
                TEXT_SECONDARY,
                0.6,
            );
            let del_r = Rect::new(204., r.y + 1., 16., r.h - 2.);
            if self.confirm_delete == Some(k) {
                draw_flat_panel(del_r, SEMANTIC_DANGER_HOVER, SEMANTIC_DANGER);
                draw_micro_icon(MicroIcon::Close, del_r.center(), TEXT_PRIMARY);
            } else {
                draw_micro_icon(MicroIcon::Close, del_r.center(), SEMANTIC_DANGER);
            }
        }
        if self.posts.len() > 3 {
            let track = Rect::new(223., 42., 3., 42.);
            draw_flat_panel(track, SURFACE_0, BORDER_SUBTLE);
            let h = 40. / self.posts.len() as f32;
            draw_rectangle(
                224.,
                43. + h * self.scroll as f32,
                1.,
                h * 3.,
                with_alpha(ACCENT_GOLD, 0.82),
            );
        }
        for (k, r) in self.members() {
            let selected = self.member == k;
            let hov = r.contains(p);
            draw_flat_panel(
                r,
                if selected || hov {
                    SURFACE_HOVER
                } else {
                    SURFACE_2
                },
                if selected {
                    ACCENT_GOLD
                } else if hov {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                },
            );
            text(
                r,
                &format!("#{}", k + 1),
                if selected { ACCENT_GOLD } else { TEXT_PRIMARY },
                0.58,
            );
        }
        if let Some(m) = unit {
            if self.unit_tab == 0 {
                self.art.stage(
                    HeroSkin::ALL[m.skin as usize],
                    &Default::default(),
                    vec2(21., 159.),
                    0.61,
                );
            }
        } else {
            text(
                Rect::new(9., 128., 210., 40.),
                tr("Add a post or path to start", "添加驻地或路线，开始布防"),
                TEXT_SECONDARY,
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
        for (i, q) in self.posts.iter().enumerate() {
            let selected = self.group == i;
            let col = if selected && (q.points.len() < 2 || !q.valid(&delta::map().board)) {
                SEMANTIC_DANGER
            } else if selected {
                ACCENT_GOLD_HI
            } else if q.zone {
                ACCENT_GOLD
            } else {
                SEMANTIC_OK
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
                        let idx_str = (j + 1).to_string();
                        let bw = if idx_str.len() > 1 { 12. } else { 9. };
                        let bh = 9.;
                        let bx = (a.x + 2.).min(MAP.right() - bw - 1.).max(MAP.x + 1.).round();
                        let by = (a.y - bh - 1.).max(MAP.y + 1.).round();
                        let badge = Rect::new(bx, by, bw, bh);
                        draw_flat_panel(badge, color_u8!(13, 17, 23, 215), BORDER_SUBTLE);
                        let sc = 0.52;
                        let nw = width(&idx_str, sc);
                        let nh = crate::pixel_text::height(&idx_str, sc);
                        label(
                            &idx_str,
                            (badge.center().x - nw * 0.5).round(),
                            (badge.center().y - nh * 0.5).round(),
                            sc,
                            TEXT_PRIMARY,
                        );
                    }
                }
            }
        }
        // Draw all 10 landmark name capsules above polygons, outlines & patrol lines.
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
                draw_rectangle(r.x, r.y, w, 10., with_alpha(SURFACE_0, 0.85));
                label_shadow(text, r.x + 2., r.y + 1., 0.56, TEXT_PRIMARY);
                break;
            }
        }
        draw_flat_panel(
            Rect::new(235., 241., 180., 17.),
            with_alpha(SURFACE_0, 0.92),
            BORDER_SUBTLE,
        );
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
            TEXT_SECONDARY,
            0.6,
        );
        let r = Rect::new(416., 242., 50., 15.);
        let r_hov = r.contains(p);
        draw_flat_panel(
            r,
            if r_hov { SURFACE_HOVER } else { SURFACE_2 },
            if r_hov { BORDER_ACTIVE } else { BORDER_SUBTLE },
        );
        text(
            r,
            tr("Reset", "复位视图"),
            if r_hov { ACCENT_GOLD } else { TEXT_PRIMARY },
            0.61,
        );
        draw_hairline_rect(MAP, BORDER_SUBTLE);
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
            "再点一次 × 确认删除该守卫组" => {
                tr("Click × again to delete group", "再点一次 × 确认删除该守卫组").into()
            }
            "再点一次「清空守卫」确认清空" => {
                tr("Click Clear again to remove all", "再点一次「清空守卫」确认清空").into()
            }
            "再点一次「随机示例」确认覆盖" => {
                tr("Click Example again to replace", "再点一次「随机示例」确认覆盖").into()
            }
            "再点一次「放弃修改」确认还原" => {
                tr("Click Discard again to revert", "再点一次「放弃修改」确认还原").into()
            }
            "再按一次确认放弃未保存布防" => {
                tr("Confirm discard?", "再按一次确认放弃未保存布防").into()
            }
            "检查自交、可行走格和路线连通性" => {
                tr("Invalid group. Check points", "存在无效组，请检查各组落点").into()
            }
            "" => String::new(),
            other => other.into(),
        };
        if issue.is_some() || !msg.is_empty() {
            let ok = issue.is_none() && self.notice == "已保存生效";
            let warn = issue.is_none()
                && matches!(
                    self.notice,
                    "再点一次 × 确认删除该守卫组"
                        | "再点一次「清空守卫」确认清空"
                        | "再点一次「随机示例」确认覆盖"
                        | "再点一次「放弃修改」确认还原"
                        | "再按一次确认放弃未保存布防"
                );
            let banner = Rect::new(240., 30., 222., 17.);
            let (fill, border, stripe) = if ok {
                (with_alpha(SURFACE_1, 0.96), BORDER_ACTIVE, SEMANTIC_OK)
            } else if warn {
                (with_alpha(SURFACE_1, 0.96), BORDER_ACTIVE, ACCENT_GOLD)
            } else {
                (SEMANTIC_DANGER_BG, SEMANTIC_DANGER, SEMANTIC_DANGER)
            };
            draw_flat_panel(banner, fill, border);
            draw_rectangle(banner.x + 1., banner.y + 1., 2., banner.h - 2., stripe);
            let body = issue.unwrap_or(&msg);
            let sc = 0.68f32.min((banner.w - 11.) / width(body, 1.).max(1.));
            label(
                body,
                (banner.x + 6. + (banner.w - 9. - width(body, sc)) * 0.5).round(),
                (banner.center().y - crate::pixel_text::height(body, sc) * 0.5).round(),
                sc,
                TEXT_PRIMARY,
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
