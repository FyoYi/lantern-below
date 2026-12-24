use super::{
    SettingsTab,
    config::{AppSettings, BindAction, InputBind},
    widgets::{
        AQUA, BORDER_DIM, ButtonStyle, CORAL, GOLD, INK, IVORY, MUTED, PANEL_INNER, UiHoverTracker,
        UiInput, draw_rpg_panel, draw_scrim, rpg_button, rpg_cycle, rpg_scrollbar, rpg_slider,
        rpg_tabs, rpg_toggle,
    },
};
use crate::audio::UiSfx;
use crate::localization::Language;
use crate::pixel_text::{height, label};
use macroquad::prelude::*;

pub struct SettingsState {
    pub online: bool,
    pub tab: SettingsTab,
    pub bind_scroll: usize,
    pub listening: Option<BindAction>,
    pub notice: Option<(String, f64)>,
    dragged: Option<u64>,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            online: false,
            tab: SettingsTab::Audio,
            bind_scroll: 0,
            listening: None,
            notice: None,
            dragged: None,
        }
    }
}

#[derive(Default)]
pub struct SettingsOutcome {
    pub sfx: Option<UiSfx>,
    pub settings_changed: bool,
    pub resolution_changed: bool,
    pub fullscreen_changed: bool,
    pub open_hub: bool,
    pub open_dev_weapons: bool,
    pub request_reset: bool,
    pub back: bool,
}

impl SettingsState {
    pub fn draw_and_update(
        &mut self,
        settings: &mut AppSettings,
        ui: UiInput,
        hover: &mut UiHoverTracker,
    ) -> SettingsOutcome {
        let UiInput {
            pointer,
            click,
            down,
            esc: esc_pressed,
            open_t,
        } = ui;
        let pressed = click;
        let mut out = SettingsOutcome::default();
        let lang = settings.language;

        if !super::nav::full_page() {
            draw_scrim(0.76 * super::widgets::ease_out_cubic(open_t));
        }
        let panel = if super::nav::full_page() {
            Rect::new(4., 2., 472., 266.)
        } else {
            draw_rpg_panel(
                Rect::new(34.0, 20.0, 412.0, 230.0),
                open_t,
                Some(lang.text("SETTINGS", "系统设置")),
            )
        };
        if open_t < 0.35 {
            return out;
        }

        // Listening for custom keybind overrides normal Esc/mouse clicks first.
        if let Some(action) = self.listening {
            if esc_pressed {
                self.listening = None;
                self.notice = Some((
                    lang.text("REBIND CANCELLED", "已取消改键").to_owned(),
                    get_time() + 1.8,
                ));
                out.sfx = Some(UiSfx::Cancel);
                return out;
            }
            if let Some(bind) = InputBind::capture_pressed() {
                let swapped = settings.keybinds.set_with_swap(action, bind);
                self.listening = None;
                out.settings_changed = true;
                out.sfx = Some(UiSfx::Confirm);
                let msg = if let Some(other) = swapped {
                    format!(
                        "{}: {} <-> {}",
                        lang.text("SWAPPED", "按键已互换"),
                        action.label(lang),
                        other.label(lang)
                    )
                } else {
                    format!(
                        "{}: {} -> {}",
                        lang.text("BOUND", "已绑定"),
                        action.label(lang),
                        bind.label(lang)
                    )
                };
                self.notice = Some((msg, get_time() + 2.4));
                return out;
            }
        } else if esc_pressed {
            out.sfx = Some(UiSfx::Cancel);
            out.back = true;
            return out;
        }

        let tab_labels = [
            lang.text("AUDIO", "音频"),
            lang.text("DISPLAY", "画面"),
            lang.text("LANGUAGE", "语言"),
            lang.text("KEYBINDS", "按键"),
            lang.text("GAMEPLAY", "游戏性"),
        ];
        let tab_w = 74.0;
        let gap = 4.0;
        let tab_x0 = panel.x + 12.0;
        let tab_y = panel.y + 16.0;
        let tab_rects: [Rect; 5] = std::array::from_fn(|i| {
            if super::nav::full_page() {
                Rect::new(tab_x0, tab_y + i as f32 * 32., 74., 26.)
            } else {
                Rect::new(tab_x0 + i as f32 * (tab_w + gap), tab_y, tab_w, 17.0)
            }
        });
        let (picked_tab, tab_sfx) = rpg_tabs(
            &tab_rects,
            &tab_labels,
            self.tab as usize,
            pointer,
            click && self.listening.is_none(),
            hover,
            100,
        );
        if let Some(sfx) = tab_sfx {
            out.sfx = Some(sfx);
        }
        if let Some(idx) = picked_tab {
            self.tab = SettingsTab::ALL[idx];
            self.dragged = None;
            self.listening = None;
        }

        let body = if super::nav::full_page() {
            Rect::new(99., 18., 365., 200.)
        } else {
            Rect::new(
                panel.x + 14.0,
                panel.y + 40.0,
                panel.w - 28.0,
                panel.h - 82.0,
            )
        };
        draw_rectangle(body.x, body.y, body.w, body.h, color_u8!(13, 18, 28, 225));
        draw_rectangle_lines(body.x, body.y, body.w, body.h, 1.0, BORDER_DIM);

        let block_input = self.listening.is_some();
        let row_click = click && !block_input;
        let row_down = down && !block_input;
        let row_pressed = pressed && !block_input;

        match self.tab {
            SettingsTab::Audio => {
                let r0 = Rect::new(body.x + 14.0, body.y + 16.0, body.w - 28.0, 22.0);
                let r1 = Rect::new(body.x + 14.0, body.y + 48.0, body.w - 28.0, 22.0);
                let r2 = Rect::new(body.x + 14.0, body.y + 82.0, body.w - 28.0, 22.0);

                let (c0, rel0, sfx0) = rpg_slider(
                    r0,
                    &mut settings.master_volume,
                    100,
                    lang.text("MASTER VOLUME", "主音量"),
                    pointer,
                    row_down,
                    row_pressed,
                    &mut self.dragged,
                    hover,
                    201,
                );
                let (c1, rel1, sfx1) = rpg_slider(
                    r1,
                    &mut settings.sfx_volume,
                    100,
                    lang.text("SFX VOLUME", "音效音量"),
                    pointer,
                    row_down,
                    row_pressed,
                    &mut self.dragged,
                    hover,
                    202,
                );
                let (c2, sfx2) = rpg_toggle(
                    r2,
                    &mut settings.muted,
                    lang.text("MUTE ALL AUDIO", "全局静音"),
                    lang.text("UNMUTED", "未静音"),
                    lang.text("MUTED", "已静音"),
                    pointer,
                    row_click,
                    hover,
                    203,
                );
                if c0 || c1 || rel0 || rel1 || c2 {
                    out.settings_changed = true;
                }
                if rel0 || rel1 || c2 {
                    out.sfx = Some(UiSfx::Click);
                } else if let Some(s) = sfx0.or(sfx1).or(sfx2) {
                    out.sfx = out.sfx.or(Some(s));
                }
                let hint = lang.text(
                    "Applies immediately across combat & menus.",
                    "主音量与音效增益实时作用于菜单与战斗音效。",
                );
                label(hint, body.x + 14.0, body.bottom() - 22.0, 1.0, MUTED);
            }
            SettingsTab::Display => {
                let r0 = Rect::new(body.x + 14.0, body.y + 16.0, body.w - 28.0, 22.0);
                let r1 = Rect::new(body.x + 14.0, body.y + 48.0, body.w - 28.0, 22.0);
                let r2 = Rect::new(body.x + 14.0, body.y + 80.0, body.w - 28.0, 22.0);

                let (c0, sfx0) = rpg_toggle(
                    r0,
                    &mut settings.fullscreen,
                    lang.text("DISPLAY MODE", "显示模式"),
                    lang.text("WINDOWED", "窗口模式"),
                    lang.text("FULLSCREEN", "全屏模式"),
                    pointer,
                    row_click,
                    hover,
                    211,
                );
                if c0 {
                    out.fullscreen_changed = true;
                    out.settings_changed = true;
                }
                let (d_res, sfx1) = rpg_cycle(
                    r1,
                    lang.text("WINDOW SIZE", "窗口分辨率"),
                    settings.resolution.label(),
                    pointer,
                    row_click,
                    hover,
                    212,
                );
                if d_res != 0 {
                    settings.resolution = settings.resolution.cycle(d_res);
                    out.resolution_changed = true;
                    out.settings_changed = true;
                }
                let (d_scale, sfx2) = rpg_cycle(
                    r2,
                    lang.text("SCALING FILTER", "缩放 / 滤镜"),
                    settings.scale_mode.label(lang),
                    pointer,
                    row_click,
                    hover,
                    216,
                );
                if d_scale != 0 {
                    settings.scale_mode = settings.scale_mode.cycle(d_scale);
                    out.settings_changed = true;
                }
                out.sfx = out.sfx.or(sfx0).or(sfx1).or(sfx2);
                label(
                    lang.text(
                        "Shortcut: F11 toggles fullscreen anytime.",
                        "提示：游戏内随时可按 F11 快速切换全屏。",
                    ),
                    body.x + 14.0,
                    body.bottom() - 22.0,
                    1.0,
                    MUTED,
                );
            }
            SettingsTab::Language => {
                let c_zh = Rect::new(body.x + 42.0, body.y + 28.0, 140.0, 32.0);
                let c_en = Rect::new(body.x + 202.0, body.y + 28.0, 140.0, 32.0);
                let (zh_hit, s0) = rpg_button(
                    c_zh,
                    "简体中文",
                    if settings.language == Language::SimplifiedChinese {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Normal
                    },
                    settings.language == Language::SimplifiedChinese,
                    pointer,
                    row_click,
                    hover,
                    221,
                );
                let (en_hit, s1) = rpg_button(
                    c_en,
                    "ENGLISH",
                    if settings.language == Language::English {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Normal
                    },
                    settings.language == Language::English,
                    pointer,
                    row_click,
                    hover,
                    222,
                );
                out.sfx = out.sfx.or(s0).or(s1);
                if zh_hit && settings.language != Language::SimplifiedChinese {
                    settings.language = Language::SimplifiedChinese;
                    out.settings_changed = true;
                    out.sfx = Some(UiSfx::Confirm);
                } else if en_hit && settings.language != Language::English {
                    settings.language = Language::English;
                    out.settings_changed = true;
                    out.sfx = Some(UiSfx::Confirm);
                }
                let hint = settings.language.text(
                    "Switches all menus, tooltips, codex, and HUD labels immediately.",
                    "切换后立即应用于主菜单、设置、武器图鉴与战斗界面文本。",
                );
                label(hint, body.x + 18.0, body.bottom() - 32.0, 1.0, MUTED);
            }
            SettingsTab::Keybinds => {
                let visible = 5usize;
                let actions = BindAction::ALL;
                let max_scroll = actions.len().saturating_sub(visible);
                if body.contains(pointer) && !block_input {
                    let wheel = mouse_wheel().1;
                    if wheel > 0.0 && self.bind_scroll > 0 {
                        self.bind_scroll -= 1;
                    } else if wheel < 0.0 && self.bind_scroll < max_scroll {
                        self.bind_scroll += 1;
                    }
                }
                self.bind_scroll = self.bind_scroll.min(max_scroll);

                for row in 0..visible {
                    let idx = self.bind_scroll + row;
                    let Some(&action) = actions.get(idx) else {
                        break;
                    };
                    let ry = body.y + 8.0 + row as f32 * 22.0;
                    let row_bg = Rect::new(body.x + 8.0, ry, body.w - 30.0, 19.0);
                    draw_rectangle(row_bg.x, row_bg.y, row_bg.w, row_bg.h, PANEL_INNER);
                    label(
                        action.label(lang),
                        row_bg.x + 8.0,
                        row_bg.y + 4.0,
                        1.0,
                        IVORY,
                    );

                    let btn = Rect::new(row_bg.right() - 102.0, ry + 1.0, 98.0, 17.0);
                    let is_listening = self.listening == Some(action);
                    let key_text = if is_listening {
                        lang.text("PRESS KEY...", "请按按键...")
                    } else {
                        settings.keybinds.get(action).label(lang)
                    };
                    let (clicked, bsfx) = rpg_button(
                        btn,
                        key_text,
                        if is_listening {
                            ButtonStyle::Primary
                        } else {
                            ButtonStyle::Normal
                        },
                        is_listening,
                        pointer,
                        row_click,
                        hover,
                        230 + idx as u64,
                    );
                    out.sfx = out.sfx.or(bsfx);
                    if clicked {
                        self.listening = Some(action);
                        self.notice = Some((
                            lang.text(
                                "PRESS ANY KEY/MOUSE OR ESC TO CANCEL",
                                "按下新键位或按 ESC 取消",
                            )
                            .to_owned(),
                            get_time() + 10.0,
                        ));
                    }
                }

                let track = Rect::new(body.right() - 14.0, body.y + 22.0, 8.0, body.h - 46.0);
                rpg_scrollbar(track, self.bind_scroll, visible, actions.len());
                let up_r = Rect::new(body.right() - 16.0, body.y + 7.0, 12.0, 13.0);
                let dn_r = Rect::new(body.right() - 16.0, body.bottom() - 22.0, 12.0, 13.0);
                let (u_hit, su) = rpg_button(
                    up_r,
                    "^",
                    ButtonStyle::Normal,
                    false,
                    pointer,
                    row_click,
                    hover,
                    260,
                );
                let (d_hit, sd) = rpg_button(
                    dn_r,
                    "v",
                    ButtonStyle::Normal,
                    false,
                    pointer,
                    row_click,
                    hover,
                    261,
                );
                out.sfx = out.sfx.or(su).or(sd);
                if u_hit && self.bind_scroll > 0 {
                    self.bind_scroll -= 1;
                }
                if d_hit && self.bind_scroll < max_scroll {
                    self.bind_scroll += 1;
                }

                if let Some((msg, until)) = &self.notice {
                    if get_time() < *until {
                        label(msg, body.x + 8.0, body.bottom() - 16.0, 1.0, AQUA);
                    } else {
                        self.notice = None;
                    }
                } else {
                    label(
                        lang.text(
                            "Duplicate keys swap automatically.",
                            "按键冲突时自动与原绑定互换",
                        ),
                        body.x + 8.0,
                        body.bottom() - 16.0,
                        1.0,
                        MUTED,
                    );
                }
            }
            SettingsTab::Gameplay => {
                let r0 = Rect::new(body.x + 14.0, body.y + 18.0, body.w - 28.0, 22.0);
                let (c0, sfx0) = rpg_toggle(
                    r0,
                    &mut settings.camera_rotation,
                    lang.text("CAMERA SHAKE ROTATION", "镜头震动旋转"),
                    lang.text("OFF", "关闭"),
                    lang.text("ON", "开启"),
                    pointer,
                    row_click,
                    hover,
                    271,
                );
                if c0 {
                    out.settings_changed = true;
                }
                label(
                    lang.text(
                        "Disable rotation for steady horizon during gunfire.",
                        "关闭后开火镜头只保留平滑位移而不旋转画面。",
                    ),
                    body.x + 14.0,
                    body.y + 48.0,
                    1.0,
                    MUTED,
                );

                let (changed, sound) = rpg_toggle(
                    Rect::new(r0.x, body.y + 70., r0.w, 22.),
                    &mut settings.action_queue,
                    lang.text("ACTION QUEUE", "动作队列"),
                    lang.text("OFF", "关闭"), lang.text("ON", "开启"),
                    pointer, row_click, hover, 274,
                );
                out.settings_changed |= changed;
                out.sfx = out.sfx.or(sound);
                let queue_help = if settings.keybinds == Default::default() {
                    lang.text("5/6/7 Meds   R Reload   1-4 Swap   Backspace Clear (5 max)",
                        "5/6/7 用药 · R 换弹 · 1-4 切换 · 退格清空（最多 5 项）")
                } else {
                    lang.text("Custom keys first · RMB for meds · Clear in bag with Backspace",
                        "自定义键优先 · 背包右键用药 · 背包内退格清空（最多 5 项）")
                };
                label(queue_help, r0.x, body.y + 99., 0.82, MUTED);
                let dev_r = Rect::new(body.x + 14.0, body.y + 118.0, 148.0, 24.0);
                if !self.online {
                    out.open_hub = rpg_button(
                        Rect::new(dev_r.right() + 4., dev_r.y, body.w - 180., 24.),
                        lang.text("PROFILES", "配置中心"),
                        ButtonStyle::Normal,
                        false,
                        pointer,
                        row_click,
                        hover,
                        273,
                    )
                    .0;
                }
                let (dev_hit, sfx1) = rpg_button(
                    dev_r,
                    if self.online {
                        lang.text("HOST PROFILE ACTIVE", "联机使用房主配置")
                    } else {
                        lang.text("DEVELOPER MODE", "开发者模式")
                    },
                    ButtonStyle::Primary,
                    false,
                    pointer,
                    row_click,
                    hover,
                    272,
                );
                out.sfx = out.sfx.or(sfx0).or(sfx1);
                if dev_hit && !self.online {
                    out.open_dev_weapons = true;
                }
            }
        }

        // Suppress unused warning on INK/CORAL/GOLD/height if compiler checks per-tab branches
        let _ = (INK, CORAL, GOLD, height);

        let reset_r = Rect::new(panel.x + 14.0, panel.bottom() - 32.0, 134.0, 20.0);
        let back_r = Rect::new(panel.right() - 110.0, panel.bottom() - 32.0, 96.0, 20.0);
        let (reset_hit, s_reset) = rpg_button(
            reset_r,
            lang.text("RESET TAB", "恢复本页默认"),
            ButtonStyle::Danger,
            false,
            pointer,
            row_click,
            hover,
            290,
        );
        let (back_hit, s_back) = if super::nav::full_page() {
            (false, None)
        } else {
            rpg_button(
                back_r,
                lang.text("RETURN TO GAME", "返回游戏"),
                ButtonStyle::Normal,
                false,
                pointer,
                row_click,
                hover,
                291,
            )
        };
        out.sfx = out.sfx.or(s_reset).or(s_back);
        if reset_hit {
            out.request_reset = true;
        }
        if back_hit {
            out.sfx = Some(UiSfx::Cancel);
            out.back = true;
        }

        out
    }
}
