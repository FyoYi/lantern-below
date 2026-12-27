use super::codex_stats::{self, Row};
use super::widgets::{
    ACCENT_GOLD, ACCENT_GOLD_HI, BORDER_SUBTLE, ButtonStyle, SEMANTIC_DANGER,
    SEMANTIC_DANGER_BG, SEMANTIC_OK, SURFACE_0, SURFACE_1, SURFACE_2, SURFACE_HOVER,
    TEXT_DISABLED, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UiHoverTracker, UiInput,
    draw_flat_panel, rpg_button, with_alpha,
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
    test_btn: Rect,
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
        detail.x + 181. + (i % 2) as f32 * 68.,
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
        // Place picker inside the right-side mod bay beside the weapon preview so
        // BOTH the weapon visual preview AND all stat comparison bars stay fully visible.
        let bounds = Rect::new(detail.x + 178., detail.y + 4., 138., 74.);
        let items = || {
            AttachmentKind::category(slot)
                .filter(|a| allowed & a.bit() != 0)
                .map(Some)
                .chain([None])
        };
        let count = items().count();
        let step = 32.0f32.min((bounds.w - 10.) / count.max(1) as f32);
        let options = items()
            .enumerate()
            .map(|(i, a)| {
                let x = bounds.center().x - (count as f32 * step - 4.) / 2. + i as f32 * step;
                (a, Rect::new(x, bounds.y + 15., (step - 4.).min(28.), 26.))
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
        let toggle = supports.then(|| Rect::new(detail.x, footer, 76., 20.));
        let clicked = |r: Rect| !captured && ui.click && !ui.esc && r.contains(ui.pointer);
        if toggle.is_some_and(clicked) {
            self.details = !self.details;
        }
        let active = supports && !self.details;
        let reset = (active && allowed != 0).then(|| Rect::new(detail.x + 82., footer, 68., 20.));
        let test_btn = Rect::new(detail.right() - 84., footer, 84., 20.);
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
            test_btn,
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
        Rect::new(d.x + 5., d.y + 4., 169., 74.)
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
    ) -> (Option<UiSfx>, bool) {
        let mut sfx = None;
        let (test_hit, test_sfx) = rpg_button(
            self.test_btn,
            lang.text("TEST RANGE", "靶场试射"),
            ButtonStyle::Hero,
            false,
            ui.pointer,
            ui.click,
            hover,
            532,
        );
        sfx = sfx.or(test_sfx);
        let Some(toggle) = self.toggle else {
            return (sfx, test_hit);
        };
        let title = if self.active {
            lang.text("DETAILS", "详细信息")
        } else {
            lang.text("BACK TO KIT", "返回试装")
        };
        sfx = sfx.or(
            rpg_button(
                toggle,
                title,
                ButtonStyle::Normal,
                false,
                ui.pointer,
                ui.click,
                hover,
                530,
            )
            .1,
        );
        if !self.active {
            return (sfx, test_hit);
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
        fit(name, d.x + 8., d.y + 88., 96., 1.03, ACCENT_GOLD);
        let count = self.kit.slots.iter().flatten().count();
        let slots = AttachmentSlot::ALL
            .into_iter()
            .filter(|&s| enabled(s, self.allowed))
            .count();
        let summary = if slots == 0 {
            lang.text("ALL SLOTS OFF", "配件槽全部关闭").to_owned()
        } else {
            format!("{} {count}/{slots}", lang.text("MODS", "已装"))
        };
        fit(&summary, d.x + 109., d.y + 88., 78., 0.72, TEXT_PRIMARY);
        for (x, t, c, w) in [
            (d.x + 194., lang.text("Stock", "原厂"), ACCENT_GOLD, 28.),
            (d.x + 234., lang.text("Gain", "提升"), SEMANTIC_OK, 26.),
            (d.x + 272., lang.text("Loss", "削弱"), SEMANTIC_DANGER, 28.),
        ] {
            draw_rectangle(x, d.y + 87., 7., 2., c);
            fit(t, x + 9., d.y + 88., w, 0.62, c);
        }
        draw_rectangle(d.x + 7., d.y + 99., d.w - 14., 1., BORDER_SUBTLE);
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
        if self.popup.is_none() {
            for slot in AttachmentSlot::ALL {
                let r = cell(d, slot);
                let on = enabled(slot, self.allowed);
                let installed = self.kit.get(slot);
                let hot = r.contains(ui.pointer);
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
                    with_alpha(BORDER_SUBTLE, 0.45)
                } else if hot {
                    ACCENT_GOLD_HI
                } else if installed.is_some() {
                    ACCENT_GOLD
                } else {
                    BORDER_SUBTLE
                };
                let bg = if !on {
                    with_alpha(SURFACE_0, 0.55)
                } else if hot {
                    SURFACE_HOVER
                } else if installed.is_some() {
                    SURFACE_2
                } else {
                    SURFACE_0
                };
                draw_flat_panel(r, bg, border);
                if let Some(a) = installed {
                    gear.draw_attachment(a, r.center(), r.size() - vec2(2., 2.), WHITE);
                } else {
                    let mark = if on { slot.short_label(lang) } else { "-" };
                    let scale = if on { 0.88 } else { 0.95 };
                    label(
                        mark,
                        (r.center().x - width(mark, scale) / 2.).round(),
                        (r.center().y - height(mark, scale) / 2.).round(),
                        scale,
                        if on {
                            TEXT_MUTED
                        } else {
                            with_alpha(TEXT_DISABLED, 0.7)
                        },
                    );
                }
                let slot_text = installed.map_or(slot.label(lang), |a| a.short_name(lang));
                fit(
                    slot_text,
                    r.right() + 3.,
                    r.center().y,
                    41.,
                    0.74,
                    if !on {
                        TEXT_DISABLED
                    } else if hot || installed.is_some() {
                        ACCENT_GOLD
                    } else {
                        TEXT_PRIMARY
                    },
                );
            }
            let hint_x = self.reset.map_or(toggle.right() + 6., |r| r.right() + 6.);
            let hint_w = (self.test_btn.x - hint_x - 6.).max(0.);
            if hint_w > 18. {
                fit(hint, hint_x, toggle.y + 10., hint_w, 0.72, TEXT_MUTED);
            }
        }
        if let Some(picker) = &self.popup {
            picker.draw(lang, gear, self.kit, popup_pointer);
        }
        (sfx, test_hit)
    }
}

impl Picker {
    fn draw(&self, lang: Language, gear: &GearSprites, kit: WeaponAttachments, pointer: Vec2) {
        let b = self.bounds;
        draw_flat_panel(b, SURFACE_1, ACCENT_GOLD);
        let mut title = self.slot.label(lang);
        let mut hovered_item: Option<Option<AttachmentKind>> = None;
        for &(item, r) in &self.options {
            let selected = kit.get(self.slot) == item;
            let hot = r.contains(pointer);
            if hot {
                hovered_item = Some(item);
                title = item.map_or(lang.text("UNEQUIP", "卸下配件"), |a| a.name(lang));
            }
            let is_unequip = item.is_none();
            let fill = if is_unequip {
                if hot {
                    color_u8!(88, 34, 40, 252)
                } else {
                    SEMANTIC_DANGER_BG
                }
            } else if selected {
                SURFACE_2
            } else if hot {
                SURFACE_HOVER
            } else {
                SURFACE_0
            };
            let border = if is_unequip {
                if hot {
                    SEMANTIC_DANGER
                } else {
                    with_alpha(SEMANTIC_DANGER, 0.72)
                }
            } else if selected {
                ACCENT_GOLD
            } else if hot {
                ACCENT_GOLD_HI
            } else {
                BORDER_SUBTLE
            };
            draw_flat_panel(r, fill, border);
            if let Some(a) = item {
                gear.draw_attachment(a, r.center(), vec2(22., 22.), WHITE);
            } else {
                draw_pixel_unequip_icon(r.center(), if hot { TEXT_PRIMARY } else { SEMANTIC_DANGER });
            }
            let tag = item.map_or(lang.text("OFF", "卸下"), |a| a.short_name(lang));
            let tc = if is_unequip && hot {
                SEMANTIC_DANGER
            } else if hot || selected {
                ACCENT_GOLD
            } else {
                TEXT_SECONDARY
            };
            let s = ((r.w + 4.) / width(tag, 1.).max(1.)).min(0.64);
            label(
                tag,
                (r.center().x - width(tag, s) * 0.5).round(),
                (r.bottom() + 2.).round(),
                s,
                tc,
            );
        }
        fit(title, b.x + 6., b.y + 8., b.w - 12., 0.86, ACCENT_GOLD);

        // Bottom 1-line real stat hint strip inside picker.
        let hint_bar = Rect::new(b.x + 1., b.bottom() - 16., b.w - 2., 15.);
        draw_rectangle(hint_bar.x, hint_bar.y, hint_bar.w, hint_bar.h, SURFACE_0);
        draw_rectangle(hint_bar.x, hint_bar.y, hint_bar.w, 1., BORDER_SUBTLE);
        let active_item = hovered_item.unwrap_or_else(|| kit.get(self.slot));
        let (stat_line, stat_col) = match (hovered_item, active_item) {
            (Some(None), _) => (
                lang.text("REMOVE EQUIPPED MOD", "卸下当前槽位配件"),
                SEMANTIC_DANGER,
            ),
            (_, Some(a)) => {
                let t = a.tuning();
                for (i, c) in [SEMANTIC_OK, SEMANTIC_DANGER].into_iter().enumerate() {
                    fit(
                        &t.summary(lang, i == 0),
                        hint_bar.x + 4.,
                        hint_bar.y + 4. + 7. * i as f32,
                        hint_bar.w - 8.,
                        0.62,
                        c,
                    );
                }
                return;
            }
            _ => (
                lang.text("HOVER TO PREVIEW", "悬停预览属性变化"),
                TEXT_MUTED,
            ),
        };
        fit(
            stat_line,
            hint_bar.x + 4.,
            hint_bar.y + 8.,
            hint_bar.w - 8.,
            0.66,
            stat_col,
        );
    }
}

/// Crisp pixel-art dark-red unequip cross icon snapped to integer pixels.
fn draw_pixel_unequip_icon(center: Vec2, color: Color) {
    let cx = center.x.round() - 1.0;
    let cy = center.y.round() - 1.0;
    for i in -3i32..=3 {
        let fi = i as f32;
        draw_rectangle(cx + fi, cy + fi, 2.0, 2.0, color);
        draw_rectangle(cx + fi, cy - fi, 2.0, 2.0, color);
    }
}

pub(super) fn fit(text: &str, x: f32, cy: f32, limit: f32, max: f32, color: Color) {
    let s = (limit / width(text, 1.).max(1.)).min(max);
    label(text, x, cy - height(text, s) * 0.5, s, color);
}

pub(super) fn lightbox(r: Rect) {
    draw_flat_panel(r, SURFACE_0, BORDER_SUBTLE);
}
pub(super) fn draw_row(row: &Row, r: Rect) {
    let mut r = r;
    if let Some((base, current, scale)) = row.gauge {
        let span = scale.max(base).max(current).max(1.0);
        let gy = (r.bottom() - 4.0).round();
        let gw = r.w.round();
        draw_rectangle(r.x.round(), gy, gw, 3.0, SURFACE_0);
        let base_w = (gw * (base.max(0.) / span)).round().min(gw);
        let cur_w = (gw * (current.max(0.) / span)).round().min(gw);
        match row.better {
            Some(good) if cur_w > base_w => {
                if base_w > 0.0 {
                    draw_rectangle(r.x.round(), gy, base_w, 3.0, ACCENT_GOLD);
                }
                let seg_col = if good { SEMANTIC_OK } else { SEMANTIC_DANGER };
                draw_rectangle(r.x.round() + base_w, gy, cur_w - base_w, 3.0, seg_col);
            }
            Some(good) if cur_w < base_w => {
                if cur_w > 0.0 {
                    draw_rectangle(r.x.round(), gy, cur_w, 3.0, ACCENT_GOLD);
                }
                let seg_col = if good { SEMANTIC_OK } else { SEMANTIC_DANGER };
                draw_rectangle(r.x.round() + cur_w, gy, base_w - cur_w, 3.0, seg_col);
            }
            _ => {
                if base_w > 0.0 {
                    draw_rectangle(r.x.round(), gy, base_w, 3.0, with_alpha(ACCENT_GOLD, 0.88));
                }
            }
        }
        r.h -= 5.;
    }
    let color = match row.better {
        Some(true) => SEMANTIC_OK,
        Some(false) => SEMANTIC_DANGER,
        None => TEXT_PRIMARY,
    };
    let split = width(row.title, 0.78).min(r.w * 0.4) + 5.;
    fit(row.title, r.x, r.center().y, split - 5., 0.78, TEXT_SECONDARY);
    let shown = trim_floats_2dp(&row.value);
    let s = ((r.w - split) / width(&shown, 1.).max(1.)).min(0.82);
    label(
        &shown,
        r.right() - width(&shown, s),
        r.center().y - height(&shown, s) / 2.,
        s,
        color,
    );
}

fn trim_floats_2dp(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '.' && i > 0 && chars[i - 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j - (i + 1) > 2 {
                let mut start = i;
                while start > 0 && chars[start - 1].is_ascii_digit() {
                    start -= 1;
                }
                let num_str: String = chars[start..j].iter().collect();
                if let Ok(v) = num_str.parse::<f32>() {
                    let formatted = format!("{v:.2}");
                    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
                    let pop_len = i - start;
                    for _ in 0..pop_len {
                        out.pop();
                    }
                    out.push_str(trimmed);
                    i = j;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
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
        assert_eq!(modal.popup.unwrap().options.len(), 5);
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
        assert_eq!(other.popup.unwrap().options.len(), 5);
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
            assert_eq!(f.allowed.count_ones(), 16);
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
                    picker.bounds.x >= f.art().right()
                        && picker.bounds.bottom() <= f.detail.y + 99.,
                    "picker {:?} must not overlap weapon preview {:?} or stat rows",
                    picker.bounds,
                    f.art()
                );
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
                    for c in a.stat_hint(lang).chars() {
                        assert_ne!(font.lookup_glyph_index(c), 0, "{c}");
                    }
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
