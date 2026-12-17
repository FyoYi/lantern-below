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
    open: bool,
    kits: [WeaponAttachments; WeaponKind::ALL.len()],
}

pub(super) struct Frame {
    weapon: WeaponKind,
    detail: Rect,
    pub active: bool,
    pub kit: WeaponAttachments,
    toggle: Option<Rect>,
    reset: Option<Rect>,
    choices: Vec<(AttachmentKind, Rect)>,
}

impl Preview {
    pub(super) fn revalidate(&mut self, profiles: &WeaponProfiles) {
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
        self.revalidate(profiles);
        let supports = default_attachment_slots(w).into_iter().any(|v| v);
        let footer = detail.bottom() + 10.;
        let toggle = supports.then(|| Rect::new(detail.x, footer, 90., 20.));
        let clicked = |r: Rect| ui.click && r.contains(ui.pointer);
        if toggle.is_some_and(clicked) {
            self.open = !self.open;
        }
        let active = supports && self.open;
        let mut choices = Vec::new();
        let kit = &mut self.kits[w as usize];
        if active {
            for slot in AttachmentSlot::ALL {
                let allowed = || AttachmentKind::category(slot).filter(|&a| profiles.allows(w, a));
                let step = (detail.w - 52.) / allowed().count().max(1) as f32;
                for (idx, a) in allowed().enumerate() {
                    let rect = Rect::new(
                        detail.x + 48. + step * idx as f32,
                        detail.y + 55. + slot.display_index() as f32 * 20.,
                        step - 3.,
                        18.,
                    );
                    if clicked(rect) {
                        if kit.get(slot) == Some(a) {
                            kit.remove(slot);
                        } else {
                            kit.install(a, profiles.attachment_slots(w))
                                .expect("allowed slot");
                        }
                    }
                    choices.push((a, rect));
                }
            }
        }
        let reset =
            (active && !choices.is_empty()).then(|| Rect::new(detail.x + 96., footer, 68., 20.));
        if reset.is_some_and(clicked) {
            *kit = WeaponAttachments::new();
        }
        Frame {
            weapon: w,
            detail,
            active,
            kit: *kit,
            toggle,
            reset,
            choices,
        }
    }
}

impl Frame {
    fn art(&self) -> Rect {
        let d = self.detail;
        Rect::new(d.x + 6., d.y + 5., d.w - 12., 46.)
    }

    pub(super) fn draw(
        &self,
        lang: Language,
        ui: UiInput,
        weapons: &WeaponSprites,
        gear: &GearSprites,
        hover: &mut UiHoverTracker,
    ) -> Option<UiSfx> {
        let toggle = self.toggle?;
        let title = if self.active {
            lang.text("STATS", "武器信息")
        } else {
            lang.text("ATTACHMENTS", "配件试装")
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
        draw_rectangle(art.x, art.y, art.w, art.h, color_u8!(42, 59, 75, 255));
        draw_rectangle_lines(art.x, art.y, art.w, art.h, 1., BORDER_GOLD);
        weapons.box_kit(
            self.weapon,
            self.kit,
            art.center(),
            art.size() - vec2(10., 6.),
            4.,
            false,
            WHITE,
        );
        let hint = if self.choices.is_empty() {
            lang.text("ALL SLOTS OFF", "配件槽全部关闭")
        } else {
            lang.text("PREVIEW ONLY", "仅预览 · 再点卸下")
        };
        label(hint, toggle.x - 140., toggle.y + 5., 1., MUTED);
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
            let y = self.detail.y + 59. + slot.display_index() as f32 * 20.;
            let on = self.kit.get(slot).is_some();
            label(
                slot.label(lang),
                self.detail.x + 7.,
                y,
                0.92,
                if on { GOLD } else { MUTED },
            );
            if !self.choices.iter().any(|(a, _)| a.slot() == slot) {
                label(
                    lang.text("OFF", "已关闭"),
                    self.detail.x + 54.,
                    y,
                    0.92,
                    MUTED,
                );
            }
        }
        for &(a, r) in &self.choices {
            let selected = self.kit.get(a.slot()) == Some(a);
            let hot = r.contains(ui.pointer);
            if hot {
                let sound = hover.mark_hover(540 + a.index() as u64);
                sfx = if ui.click {
                    Some(UiSfx::Click)
                } else {
                    sfx.or(sound)
                };
            }
            let bg = if selected {
                color_u8!(22, 77, 80, 255)
            } else if hot {
                color_u8!(45, 59, 76, 255)
            } else {
                color_u8!(30, 40, 56, 255)
            };
            draw_rectangle(r.x, r.y, r.w, r.h, bg);
            draw_rectangle_lines(
                r.x,
                r.y,
                r.w,
                r.h,
                1.,
                if selected {
                    BORDER_GOLD
                } else if hot {
                    AQUA
                } else {
                    BORDER_DIM
                },
            );
            gear.draw_attachment(a, vec2(r.x + 11., r.center().y), vec2(18., 18.), WHITE);
            let text = a.name(lang);
            let scale = ((r.w - 25.) / width(text, 1.).max(1.)).min(1.);
            label(
                text,
                r.x + 22.,
                r.center().y - height(text, scale) / 2.,
                scale,
                if selected { GOLD } else { IVORY },
            );
        }
        sfx
    }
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
        state.update(w, p, Rect::new(176., 34., 270., 178.), ui)
    }

    fn button(frame: &Frame, item: AttachmentKind) -> Rect {
        frame.choices.iter().find(|(a, _)| *a == item).unwrap().1
    }

    fn export(frame: &Frame, tag: &str) {
        let Some(path) = std::env::var_os("LANTERN_ART_OUT") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        crate::weapon_art::preview_image(frame.weapon, frame.kit)
            .export_png(path.join(format!("{tag}.png")).to_str().unwrap());
        let mut layout = String::new();
        for &(a, r) in &frame.choices {
            let selected = frame.kit.get(a.slot()) == Some(a);
            layout.push_str(&format!(
                "{a:?}\t{}\t{}\t{}\t{}\t{}\t{selected}\n",
                a.name(Language::SimplifiedChinese),
                r.x,
                r.y,
                r.w,
                r.h
            ));
        }
        std::fs::write(path.join(format!("{tag}.tsv")), layout).unwrap();
    }

    #[test]
    fn clicks_and_live_rules() {
        let mut p = WeaponProfiles::default();
        let mut state = Preview::default();
        let start = input(&mut state, Carbine, &p, None);
        assert!(!start.active);
        let mut f = input(&mut state, Carbine, &p, start.toggle);
        for a in [Suppressor, Scope8, VerticalGrip, Extended, Stock, Laser] {
            f = input(&mut state, Carbine, &p, Some(button(&f, a)));
        }
        assert!(f.kit.slots.iter().all(Option::is_some));
        export(&f, "six");
        let mut expected = f.kit;
        for a in [Scope4, Scope4, Scope8] {
            f = input(&mut state, Carbine, &p, Some(button(&f, a)));
            if expected.get(Optic) == Some(a) {
                expected.remove(Optic);
            } else {
                expected.install(a, [true; 6]).unwrap();
            }
            assert_eq!(f.kit, expected);
        }
        let other = input(&mut state, Rifle, &p, None);
        assert_eq!(other.kit, WeaponAttachments::new());
        let other = input(&mut state, Rifle, &p, Some(button(&other, Scope8)));
        assert_eq!(other.kit.get(Optic), Some(Scope8));
        let closed = input(&mut state, Rifle, &p, other.toggle);
        assert!(!closed.active && closed.choices.is_empty());
        p.select_parts(Carbine, Optic, RedDot.bit() | Scope4.bit());
        state.revalidate(&p);
        let again = input(&mut state, Carbine, &p, closed.toggle);
        expected.remove(Optic);
        assert_eq!(again.kit, expected);
        assert!(again.choices.iter().all(|(a, _)| *a != Scope8));
        export(&again, "limited");
        let other = input(&mut state, Rifle, &p, None);
        assert_eq!(other.kit.get(Optic), Some(Scope8));
        assert!(other.choices.iter().any(|(a, _)| *a == Scope8));
        p.select_parts(Carbine, Optic, 0);
        let off = input(&mut state, Carbine, &p, Some(button(&f, Scope8)));
        assert!(off.choices.iter().all(|(a, _)| a.slot() != Optic));
        assert_eq!(off.kit, expected);
        export(&off, "slot-off");
        for slot in AttachmentSlot::ALL {
            p.select_parts(Carbine, slot, 0);
        }
        let empty = input(&mut state, Carbine, &p, Some(button(&f, Laser)));
        assert!(empty.choices.is_empty() && empty.reset.is_none());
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
    fn layouts_and_weapon_switches() {
        let mut state = Preview::default();
        let p = WeaponProfiles::default();
        let font = fontdue::Font::from_bytes(
            include_bytes!("../../assets/fonts/lantern-ui-sc.ttf").as_slice(),
            Default::default(),
        )
        .unwrap();
        let first = input(&mut state, Carbine, &p, None);
        input(&mut state, Carbine, &p, first.toggle);
        let mut guns = 0;
        for w in WeaponKind::ALL {
            let mut f = input(&mut state, w, &p, None);
            if !f.active {
                assert!(f.toggle.is_none() && f.choices.is_empty());
                continue;
            }
            guns += 1;
            assert_eq!(f.choices.len(), 10);
            for a in AttachmentKind::ALL {
                let r = button(&f, a);
                assert!(
                    r.y > f.art().bottom()
                        && r.bottom() < f.detail.bottom()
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
                    assert!(size * 0.75 < r.w - 25.);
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
        for c in "配件试装武器信息仅预览再点卸下一键裸枪配件槽全部关闭已关闭".chars()
        {
            assert_ne!(font.lookup_glyph_index(c), 0, "{c}");
        }
    }
}
