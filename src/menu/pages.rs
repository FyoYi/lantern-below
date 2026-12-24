use super::{
    ConfirmAction, MenuCommand,
    config::{AppSettings, BindAction, CareerStats},
    widgets::{
        AQUA, BORDER_DIM, BORDER_GOLD, ButtonStyle, CARD_BOT, CARD_TOP, GOLD, HAIRLINE, INK, IVORY,
        MUTED, PANEL_INNER, SPECULAR, UiHoverTracker, UiInput, WELL_BG, draw_hairline_rect,
        draw_rpg_panel, draw_scrim, draw_vgrad_rect, rpg_button, rpg_scrollbar, rpg_tabs,
        with_alpha,
    },
};
use crate::audio::UiSfx;
use crate::editor::{MatchMode, Role, preset};
use crate::gun_settings::Tuning;
use crate::localization::Language;
use crate::pixel_text::{height, label, label_shadow, width};
use crate::weapon::WeaponKind;
use crate::weapon_art::WeaponSprites;
use crate::weapon_settings::WeaponProfiles;
use macroquad::prelude::*;

#[derive(Default)]
pub struct DeploymentsState {
    notice: Option<(String, f64)>,
}

impl DeploymentsState {
    pub fn show_notice(&mut self, msg: String) {
        self.notice = Some((msg, get_time() + 2.2));
    }

    pub fn draw_and_update(
        &mut self,
        language: Language,
        ui: UiInput,
        _profiles: &WeaponProfiles,
        hover: &mut UiHoverTracker,
    ) -> (MenuCommand, Option<ConfirmAction>, Option<UiSfx>, bool) {
        let UiInput {
            pointer,
            click,
            esc: esc_pressed,
            open_t,
            ..
        } = ui;
        if !super::nav::full_page() {
            draw_scrim(0.76 * super::widgets::ease_out_cubic(open_t));
        }
        let panel = if super::nav::full_page() {
            Rect::new(4., 2., 472., 266.)
        } else {
            draw_rpg_panel(
                Rect::new(24.0, 18.0, 432.0, 234.0),
                open_t,
                Some(language.text("ARENA DEPLOYMENTS", "编辑模式布置存档")),
            )
        };
        if esc_pressed {
            return (MenuCommand::None, None, Some(UiSfx::Cancel), true);
        }
        if open_t < 0.35 {
            return (MenuCommand::None, None, None, false);
        }

        let mut cmd = MenuCommand::None;
        let mut confirm = None;
        let mut sfx = None;
        let mut back = false;

        for slot in 0..preset::COUNT {
            let card = Rect::new(
                panel.x + 12.0,
                panel.y + 16.0 + slot as f32 * 30.0,
                panel.w - 24.0,
                27.0,
            );
            let meta = preset::metadata(slot);
            let has_data = meta.is_some();
            draw_vgrad_rect(card, CARD_TOP, CARD_BOT);
            draw_hairline_rect(
                card,
                if has_data {
                    with_alpha(BORDER_GOLD, 0.55)
                } else {
                    HAIRLINE
                },
            );
            draw_rectangle(
                card.x + 1.0,
                card.y + 0.6,
                (card.w - 2.0).max(0.0),
                0.7,
                SPECULAR,
            );
            draw_rectangle(
                card.x + 1.0,
                card.y + 3.0,
                2.0,
                card.h - 6.0,
                if has_data { GOLD } else { BORDER_DIM },
            );

            let badge_r = Rect::new(card.x + 6.0, card.y + 5.5, 17.0, 16.0);
            draw_rectangle(badge_r.x, badge_r.y, badge_r.w, badge_r.h, WELL_BG);
            draw_hairline_rect(
                badge_r,
                if has_data {
                    with_alpha(BORDER_GOLD, 0.72)
                } else {
                    HAIRLINE
                },
            );
            let slot_title = format!("#{}", slot + 1);
            let stw = width(&slot_title, 0.84);
            label_shadow(
                &slot_title,
                (badge_r.x + (badge_r.w - stw) * 0.5).round(),
                badge_r.y + 3.0,
                0.84,
                if has_data { GOLD } else { MUTED },
            );

            if let Some((setup, stamp)) = &meta {
                let fighters_n = setup.slots.iter().filter(|s| s.role != Role::Empty).count();
                let mode_text = match setup.config.mode {
                    MatchMode::Elimination => language.text("ELIM", "淘汰"),
                    MatchMode::LootDeathmatch => language.text("LOOT", "空投"),
                    MatchMode::LoadoutDeathmatch => language.text("TDM", "团竞"),
                };
                let head_info = format!(
                    "{fighters_n}{} · {mode_text} · {} · {stamp}",
                    language.text("P", "人"),
                    crate::editor::board::tier_label(setup.board.side())
                );
                let hs = (178.0 / width(&head_info, 1.0).max(1.0)).min(0.76);
                label_shadow(&head_info, card.x + 28.0, card.y + 9.0, hs, IVORY);
            } else {
                let empty_txt = language.text("EMPTY SLOT", "空槽位 · 可保存当前布置");
                let es = (178.0 / width(empty_txt, 1.0).max(1.0)).min(0.74);
                label_shadow(empty_txt, card.x + 28.0, card.y + 9.0, es, MUTED);
            }

            let by = card.y + 4.0;
            let edit_r = Rect::new(card.right() - 200.0, by, 46.0, 19.0);
            let play_r = Rect::new(card.right() - 150.0, by, 46.0, 19.0);
            let save_r = Rect::new(card.right() - 100.0, by, 46.0, 19.0);
            let clear_r = Rect::new(card.right() - 50.0, by, 44.0, 19.0);

            let (e_hit, s0) = rpg_button(
                edit_r,
                language.text("EDIT", "编辑"),
                if has_data {
                    ButtonStyle::Normal
                } else {
                    ButtonStyle::Disabled
                },
                false,
                pointer,
                click,
                hover,
                400 + slot as u64 * 10,
            );
            let (p_hit, s1) = rpg_button(
                play_r,
                language.text("PLAY", "开局"),
                if has_data {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Disabled
                },
                false,
                pointer,
                click,
                hover,
                401 + slot as u64 * 10,
            );
            let (sv_hit, s2) = rpg_button(
                save_r,
                language.text("SAVE", "保存"),
                ButtonStyle::Normal,
                false,
                pointer,
                click,
                hover,
                402 + slot as u64 * 10,
            );
            let (cl_hit, s3) = rpg_button(
                clear_r,
                language.text("DEL", "清空"),
                if has_data {
                    ButtonStyle::Danger
                } else {
                    ButtonStyle::Disabled
                },
                false,
                pointer,
                click,
                hover,
                403 + slot as u64 * 10,
            );
            sfx = sfx.or(s0).or(s1).or(s2).or(s3);

            if e_hit {
                cmd = MenuCommand::LoadPresetToEditor(slot);
            } else if p_hit {
                cmd = MenuCommand::PlayPreset(slot);
            } else if sv_hit {
                if has_data {
                    confirm = Some(ConfirmAction::OverwritePreset(slot));
                } else {
                    cmd = MenuCommand::SavePreset(slot);
                }
            } else if cl_hit {
                confirm = Some(ConfirmAction::ClearPreset(slot));
            }
        }

        if let Some((msg, until)) = &self.notice {
            if get_time() < *until {
                label(msg, panel.x + 14.0, panel.bottom() - 26.0, 1.0, AQUA);
            } else {
                self.notice = None;
            }
        } else {
            label(
                language.text(
                    "Saves map seed, walls, spawns, fighters & deathmatch rules.",
                    "包含地形、掩体、角色武器配置及团竞规则。",
                ),
                panel.x + 14.0,
                panel.bottom() - 26.0,
                1.0,
                MUTED,
            );
        }

        let back_r = Rect::new(panel.right() - 100.0, panel.bottom() - 32.0, 88.0, 20.0);
        let (b_hit, sb) = if super::nav::full_page() {
            (false, None)
        } else {
            rpg_button(
                back_r,
                language.text("BACK", "返回"),
                ButtonStyle::Normal,
                false,
                pointer,
                click,
                hover,
                490,
            )
        };
        sfx = sfx.or(sb);
        if b_hit {
            sfx = Some(UiSfx::Cancel);
            back = true;
        }

        (cmd, confirm, sfx, back)
    }
}

pub struct CodexState {
    pub scroll: usize,
    pub selected: WeaponKind,
    preview: super::preview::Preview,
}

impl Default for CodexState {
    fn default() -> Self {
        Self {
            scroll: 0,
            selected: WeaponKind::Carbine,
            preview: Default::default(),
        }
    }
}

impl CodexState {
    #[cfg(feature = "review")]
    pub fn review_case(&mut self, case: &str, p: &WeaponProfiles) {
        self.preview.setup_review(case, self.selected, p);
    }
    pub(crate) fn revalidate(&mut self, profiles: &WeaponProfiles) {
        self.preview.revalidate(profiles);
    }

    pub fn draw_and_update(
        &mut self,
        language: Language,
        ui: UiInput,
        weapons: &WeaponSprites,
        gear: &crate::gear_art::GearSprites,
        tuning: &Tuning,
        profiles: &WeaponProfiles,
        hover: &mut UiHoverTracker,
    ) -> (Option<UiSfx>, bool) {
        let page_ui = self.preview.page_input(ui);
        let UiInput {
            pointer,
            click,
            esc: esc_pressed,
            open_t,
            ..
        } = page_ui;
        if !super::nav::full_page() {
            draw_scrim(0.76 * super::widgets::ease_out_cubic(open_t));
        }
        let panel = if super::nav::full_page() {
            Rect::new(4., 2., 472., 266.)
        } else {
            draw_rpg_panel(
                Rect::new(7., 10., 466., 250.),
                open_t.max(0.7),
                Some(language.text("WEAPON CODEX", "武器图鉴")),
            )
        };
        if esc_pressed {
            self.preview.show_overview();
            return (Some(UiSfx::Cancel), true);
        }
        if open_t < 0.35 {
            return (None, false);
        }

        let mut sfx = None;
        let all = WeaponKind::ALL;
        let visible = 8usize;
        let list_rect = Rect::new(panel.x + 8., panel.y + 17., 124., 199.);
        draw_rectangle(
            list_rect.x,
            list_rect.y,
            list_rect.w,
            list_rect.h,
            color_u8!(13, 18, 28, 235),
        );
        draw_rectangle_lines(
            list_rect.x,
            list_rect.y,
            list_rect.w,
            list_rect.h,
            1.0,
            BORDER_DIM,
        );

        let max_scroll = all.len().saturating_sub(visible);
        if list_rect.contains(pointer) {
            let wheel = mouse_wheel().1;
            if wheel > 0.0 && self.scroll > 0 {
                self.scroll -= 1;
            } else if wheel < 0.0 && self.scroll < max_scroll {
                self.scroll += 1;
            }
        }
        self.scroll = self.scroll.min(max_scroll);

        for row in 0..visible {
            let idx = self.scroll + row;
            let Some(&kind) = all.get(idx) else {
                break;
            };
            let btn = Rect::new(
                list_rect.x + 4.0,
                list_rect.y + 4.0 + row as f32 * 24.,
                list_rect.w - 18.,
                22.,
            );
            let (hit, bsfx) = rpg_button(
                btn,
                " ",
                if self.selected == kind {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Normal
                },
                self.selected == kind,
                pointer,
                click,
                hover,
                500 + idx as u64,
            );
            weapons.draw_sprite_box(
                kind,
                vec2(btn.x + 26., btn.center().y),
                vec2(43., 16.),
                1.6,
                false,
                WHITE,
            );
            super::preview::fit(
                profiles.name(kind, language),
                btn.x + 51.,
                btn.center().y,
                btn.w - 54.,
                1.,
                if self.selected == kind { GOLD } else { IVORY },
            );
            sfx = sfx.or(bsfx);
            if hit {
                self.preview.show_overview();
                self.selected = kind;
            }
        }
        rpg_scrollbar(
            Rect::new(
                list_rect.right() - 11.0,
                list_rect.y + 4.0,
                7.0,
                list_rect.h - 8.0,
            ),
            self.scroll,
            visible,
            all.len(),
        );

        let detail = Rect::new(
            list_rect.right() + 6.,
            list_rect.y,
            panel.right() - list_rect.right() - 14.,
            list_rect.h,
        );
        draw_rectangle(detail.x, detail.y, detail.w, detail.h, PANEL_INNER);
        draw_rectangle_lines(detail.x, detail.y, detail.w, detail.h, 1.0, BORDER_DIM);

        let frame = self.preview.update(self.selected, profiles, detail, ui);
        let rows = frame.rows(tuning, profiles, language, super::codex_stats::live_changes);
        sfx = sfx.or(frame.draw(
            language,
            page_ui,
            ui.pointer,
            weapons,
            gear,
            &rows,
            profiles.name(self.selected, language),
            hover,
        ));
        if !frame.active {
            self.draw_info(detail, language, weapons, &rows, profiles, frame.kit);
        }

        let back_r = Rect::new(panel.right() - 100.0, detail.bottom() + 5., 88.0, 20.0);
        let (b_hit, sb) = if super::nav::full_page() {
            (false, None)
        } else {
            rpg_button(
                back_r,
                language.text("BACK", "返回"),
                ButtonStyle::Normal,
                false,
                pointer,
                click,
                hover,
                599,
            )
        };
        sfx = sfx.or(sb);
        if b_hit {
            self.preview.show_overview();
            return (Some(UiSfx::Cancel), true);
        }
        (sfx, false)
    }

    fn draw_info(
        &self,
        detail: Rect,
        language: Language,
        weapons: &WeaponSprites,
        rows: &[super::codex_stats::Row],
        profiles: &WeaponProfiles,
        kit: crate::attachments::WeaponAttachments,
    ) {
        let art_box = Rect::new(detail.x + 8.0, detail.y + 8.0, detail.w - 16.0, 52.0);
        super::preview::lightbox(Rect::new(art_box.x, art_box.y, 126., art_box.h));
        weapons.box_kit(
            self.selected,
            kit,
            vec2(art_box.x + 63., art_box.center().y),
            vec2(114., 44.),
            5.,
            false,
            WHITE,
        );
        let (class_label, desc) = weapon_codex_info(self.selected, language);
        super::preview::fit(
            profiles.name(self.selected, language),
            art_box.x + 133.,
            art_box.y + 17.,
            art_box.w - 139.,
            1.2,
            GOLD,
        );
        super::preview::fit(
            class_label,
            art_box.x + 133.,
            art_box.y + 36.,
            art_box.w - 139.,
            1.,
            AQUA,
        );
        super::preview::fit(
            desc,
            detail.x + 10.,
            art_box.bottom() + 14.,
            detail.w - 20.,
            1.,
            IVORY,
        );
        let cell = (detail.w - 30.) * 0.5;
        for (i, row) in rows.iter().enumerate() {
            super::preview::draw_row(
                row,
                Rect::new(
                    detail.x + 10. + (i % 2) as f32 * (cell + 10.),
                    detail.y + 90. + (i / 2) as f32 * 20.,
                    cell,
                    18.,
                ),
            );
        }
    }
}

fn weapon_codex_info(kind: WeaponKind, language: Language) -> (&'static str, &'static str) {
    match kind {
        WeaponKind::Dagger => (
            language.text("MELEE · LIGHT", "近战 · 轻型匕首"),
            language.text(
                "Fast thrust & silent movement; respawns equipped in Loot TDM.",
                "攻速快且移动轻量；空投团竞复活时的默认随身武器。",
            ),
        ),
        WeaponKind::Spear => (
            language.text("MELEE · POLEARM", "近战 · 举矛投掷"),
            language.text(
                "Long reach thrust, sprint brace charge, and charged throw.",
                "攻击距离远，支持疾跑举矛突刺与蓄力远程投掷。",
            ),
        ),
        WeaponKind::Saber => (
            language.text("BLADE · RESERVE", "刃器 · 图鉴收录"),
            language.text(
                "Balanced curved blade built for close-quarters duels.",
                "轻量近距离弧刃，均衡挥砍与突刺姿态。",
            ),
        ),
        WeaponKind::Crossbow => (
            language.text("CROSSBOW · PRECISION", "十字弩 · 低噪精密"),
            language.text(
                "Silent tactical crossbow launching high-velocity carbon bolts.",
                "低声噪重型战术十字弩，发射高穿透碳纤维重弩箭。",
            ),
        ),
        WeaponKind::Carbine => (
            language.text("ASSAULT RIFLE", "突击步枪"),
            language.text(
                "All-round auto/burst/single rifle for mid-range firefights.",
                "支持全自动/连发/单点，中距离交火主力步枪。",
            ),
        ),
        WeaponKind::Frost => (
            language.text("AIRDROP · HEAVY SNIPER", "空投专属 · 重型狙击枪"),
            language.text(
                "Slow bolt action. Collect the matching .300 Magnum rounds from the drop.",
                "栓动重狙，射击间隔长。记得拾取空投中的马格南弹。",
            ),
        ),
        WeaponKind::Rifle => (
            language.text("BOLT SNIPER", "栓动狙击枪"),
            language.text(
                "High-impact rifle; ADS extends camera scout reach downrange.",
                "高单发威力；开镜可前推视野主动探点。",
            ),
        ),
        WeaponKind::Shotgun => (
            language.text("PUMP SHOTGUN", "泵动霰弹枪"),
            language.text(
                "Close-range blast with interruptible shell loading.",
                "近距离弹丸爆发；支持逐发装填打断。",
            ),
        ),
        _ => match kind.asset_index().map(|i| crate::weapon::FIREARMS[i].group) {
            Some("pistols") => (
                language.text("SIDEARM · PISTOL", "副武器 · 手枪"),
                language.text(
                    "Crisp handling & fast reload for agile corner skirmishes.",
                    "机动灵活且换弹迅速，适合近距离游击与补枪。",
                ),
            ),
            Some("smgs") => (
                language.text("SUBMACHINE GUN", "冲锋枪"),
                language.text(
                    "High fire-rate close-range automatic weapon with light agility.",
                    "超高射速近战压制武器，持枪移速几乎无惩罚。",
                ),
            ),
            Some("snipers") => (
                language.text("MARKSMAN SNIPER", "狙击步枪"),
                language.text(
                    "Long barrel precision rifle with extended ADS scout vision.",
                    "超远射程狙击枪，开镜大幅延伸前向视野范围。",
                ),
            ),
            _ => (
                language.text("FIREARM", "枪械"),
                language.text(
                    "Versatile firearm configured via Developer Weapon Tuning.",
                    "通用枪械，支持在开发者武器设置中细调弹道与散射。",
                ),
            ),
        },
    }
}

pub fn draw_and_update_stats(
    language: Language,
    stats: CareerStats,
    open_t: f32,
    pointer: Vec2,
    click: bool,
    esc_pressed: bool,
    hover: &mut UiHoverTracker,
) -> (Option<ConfirmAction>, Option<UiSfx>, bool) {
    if !super::nav::full_page() {
        draw_scrim(0.76 * super::widgets::ease_out_cubic(open_t));
    }
    let panel = if super::nav::full_page() {
        Rect::new(4., 2., 472., 266.)
    } else {
        draw_rpg_panel(
            Rect::new(42.0, 22.0, 396.0, 226.0),
            open_t,
            Some(language.text("CAREER STATISTICS", "战绩统计")),
        )
    };
    if esc_pressed {
        return (None, Some(UiSfx::Cancel), true);
    }
    if open_t < 0.35 {
        return (None, None, false);
    }

    let win_rate = if stats.matches_played > 0 {
        format!(
            "{:.0}%",
            (stats.wins as f32 / stats.matches_played as f32) * 100.0
        )
    } else {
        "--".to_owned()
    };

    let entries = [
        (
            language.text("TOTAL MATCHES", "总游玩局数"),
            stats.matches_played.to_string(),
            IVORY,
        ),
        (
            language.text("ARENA SKIRMISHES", "混战 / 团竞局数"),
            stats.skirmish_played.to_string(),
            AQUA,
        ),
        (
            language.text("VICTORIES (WIN RATE)", "胜场（胜率）"),
            format!("{} ({win_rate})", stats.wins),
            GOLD,
        ),
        (
            language.text("TRAINING VISITS", "进入训练场次数"),
            stats.training_visits.to_string(),
            IVORY,
        ),
        (
            language.text("TOTAL ELIMINATIONS", "累计击败人数"),
            stats.total_kills.to_string(),
            AQUA,
        ),
        (
            language.text("TOTAL DEATHS", "累计阵亡次数"),
            stats.total_deaths.to_string(),
            MUTED,
        ),
        (
            language.text("BEST MATCH DAMAGE", "单局最高伤害"),
            stats.best_match_damage.to_string(),
            GOLD,
        ),
        (
            language.text("PEAK TRAINING DPS", "靶场最高 DPS"),
            format!("{:.1}", stats.best_training_dps),
            AQUA,
        ),
    ];

    for (idx, (caption, value, color)) in entries.into_iter().enumerate() {
        let col = idx % 4;
        let row = idx / 4;
        let w = (panel.w - 44.) / 4.;
        let tile = Rect::new(
            panel.x + 10. + col as f32 * (w + 8.),
            panel.y + 18. + row as f32 * 87.,
            w,
            79.,
        );
        draw_vgrad_rect(tile, super::widgets::with_alpha(color, 0.16), PANEL_INNER);
        draw_rectangle(tile.x, tile.y, w, 1., color);
        label(
            caption,
            tile.x + 6.,
            tile.y + 9.,
            ((w - 12.) / crate::pixel_text::width(caption, 1.)).min(0.7),
            IVORY,
        );
        label(
            &value,
            tile.x + 6.,
            tile.y + 31.,
            ((w - 12.) / crate::pixel_text::width(&value, 1.)).min(1.85),
            color,
        );
    }

    let reset_r = Rect::new(panel.x + 14.0, panel.bottom() - 32.0, 130.0, 20.0);
    let back_r = Rect::new(panel.right() - 102.0, panel.bottom() - 32.0, 88.0, 20.0);
    let (rst_hit, s0) = rpg_button(
        reset_r,
        language.text("RESET STATS", "重置战绩"),
        ButtonStyle::Danger,
        false,
        pointer,
        click,
        hover,
        610,
    );
    let (back_hit, s1) = if super::nav::full_page() {
        (false, None)
    } else {
        rpg_button(
            back_r,
            language.text("BACK", "返回"),
            ButtonStyle::Normal,
            false,
            pointer,
            click,
            hover,
            611,
        )
    };
    let sfx = if back_hit {
        Some(UiSfx::Cancel)
    } else {
        s0.or(s1)
    };
    (rst_hit.then_some(ConfirmAction::ResetStats), sfx, back_hit)
}

#[derive(Default)]
pub struct GuideState {
    pub tab: usize,
}

impl GuideState {
    pub fn draw_and_update(
        &mut self,
        settings: &AppSettings,
        ui: UiInput,
        hover: &mut UiHoverTracker,
    ) -> (Option<UiSfx>, bool) {
        let UiInput {
            pointer,
            click,
            esc: esc_pressed,
            open_t,
            ..
        } = ui;
        let lang = settings.language;
        if !super::nav::full_page() {
            draw_scrim(0.76 * super::widgets::ease_out_cubic(open_t));
        }
        let panel = if super::nav::full_page() {
            Rect::new(4., 2., 472., 266.)
        } else {
            draw_rpg_panel(
                Rect::new(26.0, 18.0, 428.0, 234.0),
                open_t,
                Some(lang.text("CONTROLS & FIELD GUIDE", "操作说明与玩法指南")),
            )
        };
        if esc_pressed {
            return (Some(UiSfx::Cancel), true);
        }
        if open_t < 0.35 {
            return (None, false);
        }

        let mut sfx = None;
        let tabs = [
            Rect::new(panel.x + 14.0, panel.y + 16.0, 140.0, 17.0),
            Rect::new(panel.x + 160.0, panel.y + 16.0, 140.0, 17.0),
        ];
        let tab_labels = [
            lang.text("KEYBINDINGS", "当前按键表"),
            lang.text("GAMEPLAY RULES", "战斗机制说明"),
        ];
        let (picked, tsfx) = rpg_tabs(&tabs, &tab_labels, self.tab, pointer, click, hover, 700);
        sfx = sfx.or(tsfx);
        if let Some(t) = picked {
            self.tab = t;
        }

        let body = Rect::new(
            panel.x + 14.0,
            panel.y + 38.0,
            panel.w - 28.0,
            panel.h - 78.0,
        );
        draw_rectangle(body.x, body.y, body.w, body.h, color_u8!(13, 18, 28, 230));
        draw_rectangle_lines(body.x, body.y, body.w, body.h, 1.0, BORDER_DIM);

        if self.tab == 0 {
            let rows = BindAction::ALL.len().div_ceil(2);
            for (idx, action) in BindAction::ALL.into_iter().enumerate() {
                let col = idx / rows;
                let row = idx % rows;
                let x = body.x + 8.0 + col as f32 * 198.0;
                let y = body.y + 4.0 + row as f32 * 14.0;
                let cell = Rect::new(x, y, 188.0, 12.5);
                draw_rectangle(cell.x, cell.y, cell.w, cell.h, PANEL_INNER);
                label(action.label(lang), cell.x + 5.0, cell.y + 2.0, 0.9, IVORY);
                let key = settings.keybinds.get(action).label(lang);
                let kw = width(key, 0.9);
                label(key, cell.right() - kw - 5.0, cell.y + 2.0, 0.9, AQUA);
            }
            label(
                lang.text(
                    "ESC: Pause · TAB: Bag/Loot · 5/6/7: Meds · C: Dive · F: Door/Loot · LMB/RMB: Throw/Pin",
                    "ESC：暂停 · TAB：背包/开箱 · 5/6/7：快捷用药 · C：潜水 · F：开门/拾取",
                ),
                body.x + 10.0,
                body.bottom() - 12.0,
                0.86,
                GOLD,
            );
        } else {
            let notes = [
                (
                    lang.text("VALLEY SURVIVAL & LOOT", "雾汀河谷生存与搜刮"),
                    lang.text(
                        "F opens doors or loots; TAB opens chests & auto-upgrades armor/packs.\nRed drop zones hold high-tier gear & guards; watch for Frost airdrops.",
                        "按 F 开关门/拾取，TAB 开箱并自动升级护甲/背包与替换旧装备。\n红区高物资高守卫，中后期安全区内会刷新含「霜降」与3级防具的空投。",
                    ),
                ),
                (
                    lang.text("STEALTH, WATER & MEDS", "草丛隐蔽、潜水与快捷用药"),
                    lang.text(
                        "Stay still 2s in tall grass to conceal; hold C in deep water to dive (watch O2).\nPress 5 Bandage / 6 First Aid / 7 Drink (slow-walk OK; fire/swap interrupts).",
                        "高草丛静止 2 秒隐蔽；深水按住 C 潜入水底避弹（注意氧气，仅可用副武器）。\n5 绷带 / 6 急救包 / 7 饮料：用药可慢走，开火或切枪会立刻打断。",
                    ),
                ),
                (
                    lang.text("VISION, SOUND & ATTACHMENTS", "视野、声学与武器配件"),
                    lang.text(
                        "120 deg vision; jump to peer over low cover. Sound penetrates & diffracts.\n6-slot attachments boost recoil, spread, reload, mag size, zoom & stealth.",
                        "120° 扇形视野，跳起可越低矮掩体观察；声音支持透墙衰减与绕射定位。\n6 槽配件提供真实后坐、散布、消音、换弹、扩容与开镜视野加成。",
                    ),
                ),
                (
                    lang.text("THROWABLES & DESTRUCTION", "战术投掷物与可破坏掩体"),
                    lang.text(
                        "LMB throws over walls; RMB primes frag/smoke; Molotov spreads & burns.\nWood crates and house furniture shatter under gunfire & explosions.",
                        "左键越墙抛投，右键拔环定爆；燃烧瓶沿地面蔓延灼烧。\n木箱与室内木质家具可被枪弹与爆炸击碎。",
                    ),
                ),
                (
                    lang.text("TDM / CUSTOM REGEN", "团竞与自定义模式规则"),
                    lang.text(
                        "TDM/CP: 5s respawn + 3s shield + 5s out-of-combat regen (Valley uses meds).\nDev Mode (Settings -> Gameplay) customizes guns, balance & Valley guards.",
                        "团竞/占点：5秒复活带3秒无敌，脱战5秒缓回（河谷生存靠药品恢复）。\n可在「设置 → 游戏性 → 开发者模式」自定义枪械参数与河谷守卫布防。",
                    ),
                ),
            ];
            let mut y = body.y + 4.;
            let gap = if super::nav::full_page() { 5. } else { 2. };
            for (title, text) in notes {
                let h = 14. + 10. * text.lines().count() as f32;
                draw_rectangle(body.x + 8., y, body.w - 16., h, PANEL_INNER);
                label(title, body.x + 14., y + 1., 0.89, GOLD);
                for (line, t) in text.lines().enumerate() {
                    let scale = ((body.w - 30.) / width(t, 1.)).min(0.86);
                    label(t, body.x + 14., y + 12. + 10. * line as f32, scale, IVORY);
                }
                y += h + gap;
            }
        }

        let _ = (INK, height);
        let back_r = Rect::new(panel.right() - 100.0, panel.bottom() - 32.0, 88.0, 20.0);
        let (b_hit, sb) = if super::nav::full_page() {
            (false, None)
        } else {
            rpg_button(
                back_r,
                lang.text("RETURN TO GAME", "返回游戏"),
                ButtonStyle::Normal,
                false,
                pointer,
                click,
                hover,
                799,
            )
        };
        sfx = sfx.or(sb);
        if b_hit {
            return (Some(UiSfx::Cancel), true);
        }
        (sfx, false)
    }
}
