use super::codex_stats::{self, Row};
use super::widgets::{
    AQUA, BORDER_DIM, BORDER_GOLD, ButtonStyle, GOLD, IVORY, MUTED, UiHoverTracker, UiInput,
    rpg_button,
};
use crate::{
    attachments::{AttachmentKind, AttachmentSlot, WeaponAttachments},
    audio::UiSfx,
    gear_art::GearSprites,
    localization::Language,
    pixel_text::{height, label, width},
    weapon::WeaponKind,
    weapon_art::WeaponSprites,
    weapon_settings::{WeaponProfiles, default_attachment_slots},
};
use macroquad::prelude::*;

#[derive(Default)]
pub(super) struct Preview {
    details: bool,
    popup: Option<(WeaponKind, AttachmentSlot, u16)>,
    kits: [WeaponAttachments; WeaponKind::ALL.len()],
}

pub(super) struct Frame {
    weapon: WeaponKind,
    detail: Rect,
    pub active: bool,
    pub kit: WeaponAttachments,
    toggle: Option<Rect>,
    reset: Option<Rect>,
    allowed: u16,
    popup: Option<Picker>,
}

fn mask(w: WeaponKind, p: &WeaponProfiles) -> u16 {
    AttachmentKind::ALL
        .into_iter()
        .filter(|&a| p.allows(w, a))
        .fold(0, |m, a| m | a.bit())
}

fn enabled(slot: AttachmentSlot, allowed: u16) -> bool {
    AttachmentKind::category(slot).any(|a| allowed & a.bit() != 0)
}

fn cell(detail: Rect, slot: AttachmentSlot) -> Rect {
    let i = slot.display_index();
    Rect::new(
        detail.right() - 123. + (i % 2) as f32 * 60.,
        detail.y + 5. + (i / 2) as f32 * 24.,
        22.,
        22.,
    )
}

struct Picker {
    slot: AttachmentSlot,
    bounds: Rect,
    options: Vec<(Option<AttachmentKind>, Rect)>,
}

impl Picker {
    fn new(detail: Rect, slot: AttachmentSlot, allowed: u16) -> Self {
        // Place picker over the upper weapon preview box so all stat comparison bars stay unobstructed.
        let bounds = Rect::new(detail.x + 6., detail.y + 6., 180., 66.);
        let items = || {
            AttachmentKind::category(slot)
                .filter(|a| allowed & a.bit() != 0)
                .map(Some)
                .chain([None])
        };
        let count = items().count();
        let step = 38.0f32.min((bounds.w - 10.) / count.max(1) as f32);
        let options = items()
            .enumerate()
            .map(|(i, a)| {
                let x = bounds.center().x - (count as f32 * step - 4.) / 2. + i as f32 * step;
                (a, Rect::new(x, bounds.y + 18., (step - 4.).min(32.), 30.))
            })
            .collect();
        Self {
            slot,
            bounds,
            options,
        }
    }

    fn preview_kit(&self, mut kit: WeaponAttachments, pointer: Vec2) -> WeaponAttachments {
        if let Some(&(item, _)) = self.options.iter().find(|(_, r)| r.contains(pointer)) {
            kit.slots[self.slot.index()] = item;
        }
        kit
    }
}

impl Preview {
    #[cfg(feature = "review")]
    pub(super) fn setup_review(&mut self, case: &str, w: WeaponKind, p: &WeaponProfiles) {
        let detail = Rect::new(142., 19., 320., 199.);
        let mut click = |r: Rect| {
            self.update(
                w,
                p,
                detail,
                UiInput {
                    pointer: r.center(),
                    click: true,
                    down: false,
                    esc: false,
                    open_t: 1.,
                },
            )
        };
        if case == "codex-detail" {
            click(Rect::new(142., 223., 90., 20.));
            return;
        }
        for slot in AttachmentSlot::ALL {
            let popup = click(cell(detail, slot)).popup.unwrap();
            if case == "codex-popup" {
                return;
            }
            let frame = click(popup.options[0].1);
            assert!(frame.kit.get(slot).is_some());
        }
        if case == "codex-clear" {
            let frame = click(Rect::new(238., 223., 68., 20.));
            assert!(frame.kit.slots.iter().all(Option::is_none));
        }
    }
    pub(super) fn show_overview(&mut self) {
        self.details = false;
        self.popup = None;
    }

    pub(super) fn page_input(&self, ui: UiInput) -> UiInput {
        if self.popup.is_some() {
            UiInput {
                click: false,
                down: false,
                esc: false,
                pointer: vec2(-1., -1.),
                ..ui
            }
        } else {
            ui
        }
    }

    pub(super) fn revalidate(&mut self, profiles: &WeaponProfiles) {
        if self
            .popup
            .is_some_and(|(w, _, old)| mask(w, profiles) != old)
        {
            self.popup = None;
        }
        for w in WeaponKind::ALL {
            let kit = &mut self.kits[w as usize];
            for slot in AttachmentSlot::ALL {
                if let Some(a) = kit.get(slot)
                    && (a.slot() != slot || !profiles.allows(w, a))
                {
                    kit.remove(slot);
                }
            }
        }
    }

    pub(super) fn update(
        &mut self,
        w: WeaponKind,
        profiles: &WeaponProfiles,
        detail: Rect,
        ui: UiInput,
    ) -> Frame {
        let captured = self.popup.is_some();
        self.revalidate(profiles);
        let allowed = mask(w, profiles);
        let supports = default_attachment_slots(w).into_iter().any(|v| v);
        let footer = detail.bottom() + 5.;
        let toggle = supports.then(|| Rect::new(detail.x, footer, 90., 20.));
        let clicked = |r: Rect| !captured && ui.click && !ui.esc && r.contains(ui.pointer);
        if toggle.is_some_and(clicked) {
            self.details = !self.details;
        }
        let active = supports && !self.details;
        let reset = (active && allowed != 0).then(|| Rect::new(detail.x + 96., footer, 68., 20.));
        let kit = &mut self.kits[w as usize];
        if reset.is_some_and(clicked) {
            *kit = WeaponAttachments::new();
        }
        if !active || ui.esc || self.popup.is_some_and(|(owner, _, _)| owner != w) {
            self.popup = None;
        } else if let Some((_, slot, _)) = self.popup {
            if ui.click {
                let picker = Picker::new(detail, slot, allowed);
                if let Some(&(item, _)) =
                    picker.options.iter().find(|(_, r)| r.contains(ui.pointer))
                {
                    if let Some(a) = item {
                        kit.install(a, profiles.attachment_slots(w))
                            .expect("allowed slot");
                    } else {
                        kit.remove(slot);
                    }
                    self.popup = None;
                } else if !picker.bounds.contains(ui.pointer) {
                    self.popup = None;
                }
            }
        } else if let Some(slot) = AttachmentSlot::ALL
            .into_iter()
            .find(|&slot| enabled(slot, allowed) && clicked(cell(detail, slot)))
        {
            self.popup = Some((w, slot, allowed));
        }
        let preview_kit = self
            .popup
            .as_ref()
            .map_or(*kit, |(_, slot, _)| Picker::new(detail, *slot, allowed).preview_kit(*kit, ui.pointer));
        Frame {
            weapon: w,
            detail,
            active,
            kit: preview_kit,
            toggle,
            reset,
            allowed,
            popup: self
                .popup
                .map(|(_, slot, _)| Picker::new(detail, slot, allowed)),
        }
    }
}

impl Frame {
    fn art(&self) -> Rect {
        let d = self.detail;
        Rect::new(d.x + 5., d.y + 4., d.w - 134., 72.)
    }

    pub(super) fn rows(
        &self,
        t: &crate::gun_settings::Tuning,
        p: &WeaponProfiles,
        l: Language,
        lookup: codex_stats::Lookup,
    ) -> Vec<Row> {
        codex_stats::rows(self.weapon, self.kit, t, p, l, lookup)
    }

    pub(super) fn draw(
        &self,
        lang: Language,
        ui: UiInput,
        popup_pointer: Vec2,
        weapons: &WeaponSprites,
        gear: &GearSprites,
        rows: &[Row],
        name: &str,
        hover: &mut UiHoverTracker,
    ) -> Option<UiSfx> {
        let toggle = self.toggle?;
        let title = if self.active {
            lang.text("DETAILS", "详细信息")
        } else {
            lang.text("BACK TO KIT", "返回试装")
        };
        let mut sfx = rpg_button(
            toggle,
            title,
            ButtonStyle::Primary,
            false,
            ui.pointer,
            ui.click,
            hover,
            530,
        )
        .1;
        if !self.active {
            return sfx;
        }
        let art = self.art();
        lightbox(art);
        weapons.box_kit(
            self.weapon,
            self.kit,
            art.center(),
            art.size() - vec2(14., 11.),
            6.,
            false,
            WHITE,
        );
        let d = self.detail;
        fit(name, d.x + 8., d.y + 88., 96., 1.03, GOLD);
        let count = self.kit.slots.iter().flatten().count();
        let slots = AttachmentSlot::ALL
            .into_iter()
            .filter(|&s| enabled(s, self.allowed))
            .count();
        let summary = if slots == 0 {
            lang.text("ALL SLOTS OFF", "配件槽全部关闭").to_owned()
        } else {
            format!("{}  {count} / {slots}", lang.text("EQUIPPED", "已装配件"))
        };
        fit(&summary, d.x + 109., d.y + 88., 86., 0.72, IVORY);
        let key = if rows.iter().any(|r| r.better.is_some()) {
            lang.text("Kit", "装配")
        } else {
            lang.text("Kit = stock", "装配无变化")
        };
        for (x, t, c) in [
            (d.x + 202., lang.text("Stock", "原厂"), GOLD),
            (d.x + 249., key, AQUA),
        ] {
            draw_rectangle(x, d.y + 87., 7., 1.7, c);
            fit(
                t,
                x + 10.,
                d.y + 88.,
                if x > d.x + 240. { 52. } else { 34. },
                0.6,
                c,
            );
        }
        draw_line(
            d.x + 7.,
            d.y + 99.,
            d.right() - 7.,
            d.y + 99.,
            1.,
            BORDER_DIM,
        );
        for (i, row) in rows.iter().enumerate() {
            let x = d.x + 8. + (i % 2) as f32 * 155.;
            let y = d.y + 102. + (i / 2) as f32 * 18.;
            draw_row(row, Rect::new(x, y, 146., 17.));
        }
        let mut hint = if self.allowed == 0 {
            lang.text("PREVIEW ONLY", "仅预览")
        } else {
            lang.text("SELECT SLOT", "点击配件格试装")
        };
        if let Some(r) = self.reset {
            let action = rpg_button(
                r,
                lang.text("CLEAR", "一键裸枪"),
                ButtonStyle::Normal,
                false,
                ui.pointer,
                ui.click,
                hover,
                531,
            );
            sfx = sfx.or(action.1);
        }
        for slot in AttachmentSlot::ALL {
            let r = cell(d, slot);
            let on = enabled(slot, self.allowed);
            let installed = self.kit.get(slot);
            let hot = self.popup.is_none() && r.contains(ui.pointer);
            let focus = self.popup.as_ref().is_some_and(|m| m.slot == slot);
            if hot {
                hint = if !on {
                    lang.text("OFF", "已关闭")
                } else {
                    installed.map_or(slot.label(lang), |a| a.name(lang))
                };
                if on {
                    sfx = sfx.or(hover.mark_hover(540 + slot.index() as u64));
                }
            }
            let border = if !on {
                Color::new(0.45, 0.24, 0.24, 0.85)
            } else if focus || hot {
                GOLD
            } else if installed.is_some() {
                color_u8!(102, 198, 228, 255)
            } else {
                color_u8!(44, 56, 72, 185)
            };
            let bg = if on {
                color_u8!(14, 20, 28, 210)
            } else {
                color_u8!(18, 12, 16, 220)
            };
            draw_rectangle(r.x, r.y, r.w, r.h, bg);
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 1., border);
            if let Some(a) = installed {
                gear.draw_attachment(a, r.center(), r.size() - vec2(2., 2.), WHITE);
            } else {
                let mark = if on { slot.short_label(lang) } else { "x" };
                let scale = if on { 0.91 } else { 1.12 };
                label(
                    mark,
                    r.center().x - width(mark, scale) / 2.,
                    r.center().y - height(mark, scale) / 2.,
                    scale,
                    if on {
                        MUTED
                    } else {
                        color_u8!(210, 100, 100, 255)
                    },
                );
            }
            fit(
                slot.label(lang),
                r.right() + 3.,
                r.center().y,
                32.,
                0.76,
                if !on {
                    MUTED
                } else if focus {
                    GOLD
                } else if installed.is_some() {
                    AQUA
                } else {
                    IVORY
                },
            );
        }
        fit(hint, toggle.x - 126., toggle.y + 10., 116., 1., MUTED);
        if let Some(picker) = &self.popup {
            picker.draw(lang, gear, self.kit, popup_pointer);
        }
        sfx
    }
}

impl Picker {
    fn draw(&self, lang: Language, gear: &GearSprites, kit: WeaponAttachments, pointer: Vec2) {
        let b = self.bounds;
        draw_rectangle(b.x + 2., b.y + 2., b.w, b.h, color_u8!(0, 0, 0, 150));
        draw_rectangle(b.x, b.y, b.w, b.h, color_u8!(22, 32, 47, 255));
        draw_rectangle_lines(b.x, b.y, b.w, b.h, 1., BORDER_GOLD);
        let mut title = self.slot.label(lang);
        for &(item, r) in &self.options {
            let selected = kit.get(self.slot) == item;
            let hot = r.contains(pointer);
            if hot {
                title = item.map_or(lang.text("NONE", "不装"), |a| a.name(lang));
            }
            draw_rectangle(
                r.x,
                r.y,
                r.w,
                r.h,
                if selected {
                    color_u8!(24, 76, 82, 255)
                } else {
                    color_u8!(12, 19, 28, 255)
                },
            );
            draw_rectangle_lines(
                r.x,
                r.y,
                r.w,
                r.h,
                if selected { 2. } else { 1. },
                if selected {
                    GOLD
                } else if hot {
                    AQUA
                } else {
                    BORDER_DIM
                },
            );
            if let Some(a) = item {
                gear.draw_attachment(a, r.center(), vec2(26., 26.), WHITE);
            } else {
                let c = r.center();
                let red = color_u8!(199, 57, 65, 255);
                draw_rectangle(c.x - 10., c.y - 7., 20., 14., red);
                draw_rectangle(c.x - 7., c.y - 10., 14., 20., red);
                for x in [-7., 7.] {
                    for y in [-7., 7.] {
                        draw_circle(c.x + x, c.y + y, 2.5, red);
                    }
                }
                draw_line(c.x - 5., c.y + 5., c.x + 5., c.y - 5., 2.2, WHITE);
            }
            let tag = item.map_or(lang.text("NONE", "卸下"), |a| a.short_name(lang));
            let tc = if hot {
                AQUA
            } else if selected {
                GOLD
            } else {
                IVORY
            };
            let s = ((r.w + 4.) / width(tag, 1.).max(1.)).min(0.68);
            label(tag, r.center().x - width(tag, s) * 0.5, r.bottom() + 2., s, tc);
        }
        fit(title, b.x + 7., b.y + 9., b.w - 14., 0.92, GOLD);
    }
}

pub(super) fn fit(text: &str, x: f32, cy: f32, limit: f32, max: f32, color: Color) {
    let s = (limit / width(text, 1.).max(1.)).min(max);
    label(text, x, cy - height(text, s) * 0.5, s, color);
}

pub(super) fn lightbox(r: Rect) {
    use super::widgets::*;
    draw_vgrad_rect(r, color_u8!(12, 27, 40, 255), color_u8!(29, 56, 70, 255));
    for i in 0..16 {
        let t = 1. - i as f32 / 17.;
        draw_ellipse(
            r.center().x,
            r.center().y,
            r.w * t * 0.49,
            r.h * t * 0.49,
            0.,
            color_u8!(127, 226, 222, 10),
        );
    }
    draw_accent_divider(r.x + 9., r.bottom() - 5., r.w - 18., with_alpha(AQUA, 0.35));
    draw_corner_ticks(r, 4., with_alpha(GOLD, 0.64));
}
pub(super) fn draw_row(row: &Row, r: Rect) {
    let mut r = r;
    if let Some((base, current, scale)) = row.gauge {
        let span = scale.max(base).max(current);
        for (y, v, c) in [
            (r.bottom() - 4.5, base, GOLD),
            (r.bottom() - 2., current, AQUA),
        ] {
            draw_rectangle(r.x, y, r.w, 1.45, BORDER_DIM);
            draw_rectangle(r.x, y, r.w * v.max(0.) / span, 1.45, c);
        }
        r.h -= 5.;
    }
    let color = match row.better {
        Some(true) => AQUA,
        Some(false) => color_u8!(255, 147, 123, 255),
        None => IVORY,
    };
    let split = width(row.title, 0.78).min(r.w * 0.4) + 5.;
    fit(row.title, r.x, r.center().y, split - 5., 0.78, MUTED);
    let s = ((r.w - split) / width(&row.value, 1.).max(1.)).min(0.82);
    label(
        &row.value,
        r.right() - width(&row.value, s),
        r.center().y - height(&row.value, s) / 2.,
        s,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use AttachmentKind::*;
    use AttachmentSlot::Optic;
    use WeaponKind::{Carbine, Rifle};

    fn input(state: &mut Preview, w: WeaponKind, p: &WeaponProfiles, at: Option<Rect>) -> Frame {
        let ui = UiInput {
            pointer: at.map_or(Vec2::ZERO, |b| b.center()),
            click: at.is_some(),
            down: false,
            esc: false,
            open_t: 1.,
        };
        state.update(w, p, Rect::new(145., 27., 320., 199.), ui)
    }

    fn choose(
        state: &mut Preview,
        w: WeaponKind,
        p: &WeaponProfiles,
        slot: AttachmentSlot,
        item: Option<AttachmentKind>,
    ) -> Frame {
        let f = input(state, w, p, None);
        let f = input(state, w, p, Some(cell(f.detail, slot)));
        let picker = f.popup.unwrap();
        let r = picker.options.iter().find(|(a, _)| *a == item).unwrap().1;
        let result = input(state, w, p, Some(r));
        assert!(result.popup.is_none());
        result
    }

    fn export(frame: &Frame, tag: &str) {
        let lookup = if tag == "test-only" {
            simulated as codex_stats::Lookup
        } else {
            codex_stats::live_changes
        };
        let rows = frame.rows(
            &Default::default(),
            &Default::default(),
            Language::SimplifiedChinese,
            lookup,
        );
        let Some(path) = std::env::var_os("LANTERN_ART_OUT") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        crate::weapon_art::preview_image(frame.weapon, frame.kit)
            .export_png(path.join(format!("{tag}.png")).to_str().unwrap());
        let mut stats = String::new();
        for r in rows.iter() {
            stats.push_str(&format!("{}\t{}\t{:?}\n", r.title, r.value, r.better));
        }
        std::fs::write(path.join(format!("{tag}-stats.tsv")), stats).unwrap();
        let mut layout = String::new();
        for slot in AttachmentSlot::ALL {
            let r = cell(frame.detail, slot);
            layout.push_str(&format!(
                "{}\t{}\t{}\t{}\t{:?}\n",
                slot.label(Language::SimplifiedChinese),
                r.x,
                r.y,
                enabled(slot, frame.allowed),
                frame.kit.get(slot)
            ));
        }
        if let Some(picker) = &frame.popup {
            for (a, r) in &picker.options {
                layout.push_str(&format!(
                    "option\t{}\t{}\t{}\t{:?}\n",
                    r.x,
                    r.y,
                    *a == frame.kit.get(picker.slot),
                    a
                ));
            }
        }
        std::fs::write(path.join(format!("{tag}.tsv")), layout).unwrap();
    }

    fn simulated(
        a: AttachmentKind,
        _: &crate::attachments::AttachmentProperties,
    ) -> codex_stats::Changes {
        use codex_stats::Changes;
        match a {
            Suppressor => Changes {
                damage: -2.,
                range: 25.,
                ..Default::default()
            },
            VerticalGrip => Changes {
                damage: 3.,
                spread: -0.2,
                ..Default::default()
            },
            Extended => Changes {
                rounds: 8,
                reload: 0.3,
                ..Default::default()
            },
            Quick => Changes {
                reload: -0.2,
                ..Default::default()
            },
            Scope8 => Changes {
                range: 50.,
                ..Default::default()
            },
            Stock => Changes {
                rpm: -30.,
                ..Default::default()
            },
            _ => Default::default(),
        }
    }

    #[test]
    fn live_stat_comparisons() {
        use crate::gun_settings::{Field, Tuning};
        let mut p = WeaponProfiles::default();
        let mut t = Tuning::default();
        let mut state = Preview::default();
        let mut f = input(&mut state, Carbine, &p, None);
        let view =
            |f: &Frame, p: &WeaponProfiles| f.rows(&t, p, Language::SimplifiedChinese, simulated);
        let base = view(&f, &p);
        export(&f, "bare");
        for a in [Suppressor, Scope8, VerticalGrip, Extended, Stock, Laser] {
            f = choose(&mut state, Carbine, &p, a.slot(), Some(a));
        }
        export(&f, "test-only");
        let r = view(&f, &p);
        assert_eq!(r[0].value, "10 -> 11 (+1)");
        assert_eq!(r[1].better, Some(false));
        assert_eq!(r[2].value, "30 -> 38发 (+8)");
        assert_eq!(r[3].better, Some(false));
        assert_eq!(r[4].value, "390 -> 465 px (+75)");
        assert_eq!(r[5].better, Some(true));
        let live = f.rows(
            &t,
            &p,
            Language::SimplifiedChinese,
            codex_stats::live_changes,
        );
        // Live attachment effects now produce real capacity, spread, reload, and ADS look deltas.
        assert_eq!(live[2].better, Some(true));
        assert_eq!(live[5].better, Some(true));
        assert_eq!(live[0].gauge, Some((10., 10., 100.)));
        assert_eq!(r[0].gauge, Some((10., 11., 100.)));
        for _ in 0..20 {
            f = choose(&mut state, Carbine, &p, Quick.slot(), Some(Quick));
            let q = view(&f, &p);
            assert_eq!(q[2].value, base[2].value);
            assert_eq!(q[3].value, "1.2 -> 1 s (-0.2)");
            assert_eq!(q[3].better, Some(true));
            f = choose(&mut state, Carbine, &p, Quick.slot(), None);
            assert_eq!(view(&f, &p)[3].value, base[3].value);
        }
        let other = input(&mut state, Rifle, &p, None);
        assert!(view(&other, &p).iter().all(|r| r.better.is_none()));
        p.select_parts(Carbine, Optic, Scope4.bit());
        f = input(&mut state, Carbine, &p, None);
        assert_eq!(view(&f, &p)[4].value, "390 -> 415 px (+25)");
        assert_eq!(f.kit.get(Optic), None);
        f = input(&mut state, Carbine, &p, f.reset);
        assert!(
            view(&f, &p)
                .iter()
                .zip(&base)
                .all(|(a, b)| a.value == b.value)
        );
        t.carbine.set(Field::Damage, 19.5);
        assert_eq!(
            f.rows(&t, &p, Language::English, simulated)[0].value,
            "19.5"
        );
        t.shotgun.set(Field::Pellets, 9.);
        let shot = input(&mut state, WeaponKind::Shotgun, &p, None);
        assert!(
            shot.rows(&t, &p, Language::English, simulated)[0]
                .value
                .ends_with("x9")
        );
        let bow = input(&mut state, WeaponKind::Crossbow, &p, None);
        assert_eq!(
            bow.rows(&t, &p, Language::English, simulated)[5].title,
            "SPEED"
        );
    }

    #[test]
    fn clicks_and_live_rules() {
        let mut p = WeaponProfiles::default();
        let mut state = Preview::default();
        let start = input(&mut state, Carbine, &p, None);
        assert!(start.active);
        let mut f = start;
        for a in [Suppressor, Scope8, VerticalGrip, Extended, Stock, Laser] {
            f = choose(&mut state, Carbine, &p, a.slot(), Some(a));
        }
        assert!(f.kit.slots.iter().all(Option::is_some));
        export(&f, "six");
        let mut expected = f.kit;
        for a in [Scope4, Scope4, Scope8] {
            f = choose(
                &mut state,
                Carbine,
                &p,
                a.slot(),
                (expected.get(Optic) != Some(a)).then_some(a),
            );
            if expected.get(Optic) == Some(a) {
                expected.remove(Optic);
            } else {
                expected.install(a, [true; 6]).unwrap();
            }
            assert_eq!(f.kit, expected);
        }
        let other = input(&mut state, Rifle, &p, None);
        assert_eq!(other.kit, WeaponAttachments::new());
        let other = choose(&mut state, Rifle, &p, Optic, Some(Scope8));
        assert_eq!(other.kit.get(Optic), Some(Scope8));
        let closed = input(&mut state, Rifle, &p, other.toggle);
        assert!(!closed.active && closed.popup.is_none());
        p.select_parts(Carbine, Optic, RedDot.bit() | Scope4.bit());
        state.revalidate(&p);
        let again = input(&mut state, Carbine, &p, closed.toggle);
        expected.remove(Optic);
        assert_eq!(again.kit, expected);
        assert!(again.allowed & Scope8.bit() == 0);
        export(&again, "limited");
        let other = input(&mut state, Rifle, &p, None);
        assert_eq!(other.kit.get(Optic), Some(Scope8));
        assert!(other.allowed & Scope8.bit() != 0);
        p.select_parts(Carbine, Optic, 0);
        let off = input(&mut state, Carbine, &p, Some(cell(f.detail, Optic)));
        assert!(off.popup.is_none() && !enabled(Optic, off.allowed));
        assert_eq!(off.kit, expected);
        export(&off, "slot-off");
        for slot in AttachmentSlot::ALL {
            p.select_parts(Carbine, slot, 0);
        }
        let empty = input(&mut state, Carbine, &p, Some(cell(f.detail, Laser.slot())));
        assert!(empty.allowed == 0 && empty.reset.is_none());
        assert_eq!(empty.kit, WeaponAttachments::new());
        export(&empty, "all-off");
        p = WeaponProfiles::default();
        assert_eq!(
            input(&mut state, Carbine, &p, None).kit,
            WeaponAttachments::new()
        );
        let reset = input(&mut state, Rifle, &p, other.reset);
        assert_eq!(reset.kit, WeaponAttachments::new());
    }

    #[test]
    fn popup_routing_and_permissions() {
        let mut p = WeaponProfiles::default();
        let mut state = Preview::default();
        let start = choose(&mut state, Carbine, &p, Optic, Some(Scope8));
        let open = Some(cell(start.detail, Optic));
        let modal = input(&mut state, Carbine, &p, open);
        export(&modal, "picker");
        assert_eq!(modal.popup.unwrap().options.len(), 4);
        for esc in [false, true] {
            let ui = UiInput {
                pointer: start.reset.unwrap().center(),
                click: !esc,
                down: true,
                esc,
                open_t: 1.,
            };
            let page = state.page_input(ui);
            assert!(!page.click && !page.esc && !page.down && page.pointer.x < 0.);
            let closed = state.update(Carbine, &p, start.detail, ui);
            assert!(closed.popup.is_none() && closed.kit == start.kit && closed.active);
            assert_eq!(state.page_input(ui).esc, esc);
            input(&mut state, Carbine, &p, open);
        }
        p.select_parts(Carbine, Optic, Scope4.bit());
        let stale = input(&mut state, Carbine, &p, None);
        assert!(stale.popup.is_none() && stale.kit.get(Optic).is_none());
        let limited = input(&mut state, Carbine, &p, open);
        let choices = limited.popup.unwrap().options;
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].0, Some(Scope4));
        assert!(choices[1].0.is_none());
        let switched = input(&mut state, Rifle, &p, None);
        assert!(switched.popup.is_none());
        let other = input(&mut state, Rifle, &p, open);
        assert_eq!(other.popup.unwrap().options.len(), 4);
    }

    #[test]
    fn layouts_and_weapon_switches() {
        let mut state = Preview::default();
        let p = WeaponProfiles::default();
        let font = fontdue::Font::from_bytes(
            include_bytes!("../../assets/fonts/lantern-ui-sc.ttf").as_slice(),
            Default::default(),
        )
        .unwrap();

        let mut guns = 0;
        for w in WeaponKind::ALL {
            let mut f = input(&mut state, w, &p, None);
            if let Some(out) = std::env::var_os("LANTERN_ART_OUT") {
                let file = std::path::PathBuf::from(out).join(format!("thumb-{w:?}.png"));
                crate::weapon_art::preview_image(w, Default::default())
                    .export_png(file.to_str().unwrap());
            }
            for lang in [Language::English, Language::SimplifiedChinese] {
                let rows = f.rows(&Default::default(), &p, lang, codex_stats::live_changes);
                assert!(!rows.is_empty() && rows.len() <= 10);
                for row in rows {
                    for c in row.title.chars().chain(row.value.chars()) {
                        assert_ne!(font.lookup_glyph_index(c), 0, "{w:?} {c}");
                    }
                }
            }
            if !f.active {
                assert!(f.toggle.is_none() && f.allowed == 0);
                continue;
            }
            guns += 1;
            assert_eq!(f.allowed.count_ones(), 10);
            for a in AttachmentKind::ALL {
                let slot = cell(f.detail, a.slot());
                assert!(slot.x > f.art().right() && slot.right() < f.detail.right());
                let picker = input(&mut state, w, &p, Some(slot)).popup.unwrap();
                let r = picker
                    .options
                    .iter()
                    .find(|(item, _)| *item == Some(a))
                    .unwrap()
                    .1;
                assert!(
                    picker.bounds.right() < f.detail.right()
                        && picker.bounds.bottom() < f.detail.bottom()
                );
                for (_, option) in &picker.options {
                    assert!(option.x >= picker.bounds.x && option.right() <= picker.bounds.right());
                    assert!(
                        option.y >= picker.bounds.y && option.bottom() <= picker.bounds.bottom()
                    );
                }
                assert!(
                    r.y >= f.detail.y
                        && r.bottom() <= f.art().bottom() + 2.
                        && r.right() < f.detail.right()
                );
                for lang in [Language::English, Language::SimplifiedChinese] {
                    let size = a
                        .name(lang)
                        .chars()
                        .map(|c| {
                            assert_ne!(font.lookup_glyph_index(c), 0, "{c}");
                            font.metrics(c, 11.).advance_width
                        })
                        .sum::<f32>();
                    assert!(size < picker.bounds.w - 14.);
                }
                for screen in [vec2(360., 640.), vec2(640., 360.), vec2(1280., 720.)] {
                    let (origin, scale) = crate::client_app::fit_viewport(
                        crate::menu::config::ScaleMode::FitNearest,
                        screen,
                    );
                    let pos = origin + r.center() * scale;
                    assert!(pos.min_element() >= 0. && (screen - pos).min_element() > 0.);
                    assert!(r.contains((pos - origin) / scale));
                }
                f = input(&mut state, w, &p, Some(r));
                assert_eq!(f.kit.get(a.slot()), Some(a));
            }
            assert!(f.kit.slots.iter().all(Option::is_some));
            assert_eq!(
                input(&mut state, w, &p, f.reset).kit,
                WeaponAttachments::new()
            );
        }
        assert_eq!(guns, 7);
        for c in
            "详细信息返回试装配件试装武器信息仅预览再点卸下一键裸枪配件槽全部关闭已关闭".chars()
        {
            assert_ne!(font.lookup_glyph_index(c), 0, "{c}");
        }
    }
}
