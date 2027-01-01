pub mod backdrop;
mod codex_stats;
pub mod config;
pub mod nav;
pub mod pages;
mod preview;
pub mod settings_page;
pub mod widgets;

use self::{
    config::{AppSettings, CareerStats},
    pages::{CodexState, DeploymentsState, GuideState, draw_and_update_stats},
    settings_page::SettingsState,
    widgets::{
        ACCENT_GOLD, BORDER_ACTIVE, BORDER_SUBTLE, ButtonStyle, ConfirmModal, ConfirmResult,
        MicroIcon, SEMANTIC_DANGER, SEMANTIC_OXYGEN, SURFACE_0, SURFACE_1, SURFACE_2,
        SURFACE_HOVER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UiHoverTracker, UiInput,
        draw_flat_panel, draw_hairline_rect, draw_micro_icon, draw_rpg_panel, draw_scrim,
        rpg_button, with_alpha,
    },
};
use crate::arena::HEIGHT;
use crate::audio::UiSfx;
use crate::editor::Setup;
use crate::gun_settings::Tuning;
use crate::localization::Language;
use crate::pixel_text::{height, label_shadow, width};
use crate::weapon_art::WeaponSprites;
use crate::weapon_settings::WeaponProfiles;
use macroquad::prelude::*;

// Input belongs exclusively to the layer visible at the beginning of the frame.
fn route_input(modal: bool, click: bool, esc: bool) -> ((bool, bool), (bool, bool)) {
    if modal {
        ((false, false), (click, esc))
    } else {
        ((click, esc), (false, false))
    }
}

const ANIM_DURATION: f32 = 0.18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Audio,
    Display,
    Language,
    Keybinds,
    Gameplay,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::Audio,
        Self::Display,
        Self::Language,
        Self::Keybinds,
        Self::Gameplay,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PauseContext {
    pub online: bool,
    pub is_skirmish: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPage {
    Solo,
    Multiplayer,
    MainMenu,
    Character,
    Workshop,
    Pause(PauseContext),
    Settings,
    Deployments,
    Codex,
    Stats,
    Guide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    QuitGame,
    ReturnToMainMenu,
    OverwritePreset(usize),
    ClearPreset(usize),
    ResetSettingsTab,
    ResetStats,
}

pub enum MenuCommand {
    Hub,
    None,
    QuickHost(bool, usize),
    QuickJoin(bool, String),
    OpenOnline(usize),
    OpenLan(usize),
    OpenEditor(Option<Setup>),
    StartTraining,
    TestInTraining(crate::weapon::WeaponKind, crate::attachments::WeaponAttachments),
    Survival,
    Resume,
    Restart,
    ReturnToEditor,
    ReturnToMainMenu,
    SavePreset(usize),
    LoadPresetToEditor(usize),
    PlayPreset(usize),
    ClearPreset(usize),
    ResetStats,
    SettingsChanged {
        resolution_changed: bool,
        fullscreen_changed: bool,
    },
    OpenDevWeapons,
    Quit,
}

pub struct MenuStack {
    pages: Vec<MenuPage>,
    anim_t: f32,
    confirm: Option<(ConfirmAction, ConfirmModal, f32)>,
}

impl Default for MenuStack {
    fn default() -> Self {
        Self {
            pages: vec![MenuPage::MainMenu],
            anim_t: 1.0,
            confirm: None,
        }
    }
}

impl MenuStack {
    pub fn is_open(&self) -> bool {
        !self.pages.is_empty()
    }

    pub fn top(&self) -> Option<MenuPage> {
        self.pages.last().copied()
    }

    pub fn has_confirm(&self) -> bool {
        self.confirm.is_some()
    }

    pub fn push(&mut self, page: MenuPage) {
        self.pages.push(page);
        self.anim_t = 0.0;
    }

    pub fn pop(&mut self) -> Option<MenuPage> {
        let popped = self.pages.pop();
        if !self.pages.is_empty() {
            self.anim_t = 0.0;
        }
        popped
    }

    pub fn replace(&mut self, page: MenuPage) {
        self.pages.clear();
        self.pages.push(page);
        self.anim_t = 0.0;
        self.confirm = None;
    }

    pub fn clear(&mut self) {
        self.pages.clear();
        self.confirm = None;
    }

    pub fn open_confirm(&mut self, action: ConfirmAction) {
        let modal = match action {
            ConfirmAction::QuitGame => ConfirmModal {
                title: "QUIT GAME",
                title_zh: "退出游戏",
                body: "Are you sure you want to exit Lantern Below?",
                body_zh: "确认退出《灯下遗迹》并返回桌面吗？",
                confirm_en: "QUIT",
                confirm_zh: "确认退出",
                danger: true,
            },
            ConfirmAction::ReturnToMainMenu => ConfirmModal {
                title: "RETURN TO MAIN MENU",
                title_zh: "返回主菜单",
                body: "Leave the current match and return to the main menu?",
                body_zh: "确认结束当前对局并返回主菜单吗？",
                confirm_en: "LEAVE",
                confirm_zh: "确认返回",
                danger: true,
            },
            ConfirmAction::OverwritePreset(_) => ConfirmModal {
                title: "OVERWRITE SLOT",
                title_zh: "覆盖布置存档",
                body: "This slot already holds a deployment. Overwrite it with the current setup?",
                body_zh: "该槽位已有布置记录，确认使用当前编辑模式布置覆盖吗？",
                confirm_en: "OVERWRITE",
                confirm_zh: "确认覆盖",
                danger: true,
            },
            ConfirmAction::ClearPreset(_) => ConfirmModal {
                title: "CLEAR SLOT",
                title_zh: "清空布置存档",
                body: "Delete this saved deployment slot permanently?",
                body_zh: "确认清空并删除该布置存档槽位吗？",
                confirm_en: "CLEAR",
                confirm_zh: "确认清空",
                danger: true,
            },
            ConfirmAction::ResetSettingsTab => ConfirmModal {
                title: "RESET DEFAULTS",
                title_zh: "恢复本页默认",
                body: "Restore default values for all options in this settings tab?",
                body_zh: "确认将当前设置页签的所有选项恢复为默认值吗？",
                confirm_en: "RESET",
                confirm_zh: "确认恢复",
                danger: true,
            },
            ConfirmAction::ResetStats => ConfirmModal {
                title: "RESET STATISTICS",
                title_zh: "重置战绩统计",
                body: "Clear all recorded match wins, kills, damage and DPS records?",
                body_zh: "确认清空所有累计胜场、击杀、最高伤害与靶场 DPS 记录吗？",
                confirm_en: "RESET",
                confirm_zh: "确认重置",
                danger: true,
            },
        };
        self.confirm = Some((action, modal, 0.0));
    }

    pub fn advance(&mut self, dt: f32) {
        self.anim_t = (self.anim_t + dt / ANIM_DURATION).min(1.0);
        if let Some((_, _, ct)) = &mut self.confirm {
            *ct = (*ct + dt / ANIM_DURATION).min(1.0);
        }
    }
}

pub struct FrameMenuContext<'a> {
    pub dt: f32,
    pub pointer: Vec2,
    pub esc_allowed: bool,
    pub weapons: &'a WeaponSprites,
    pub gear: &'a crate::gear_art::GearSprites,
    pub tuning: &'a Tuning,
    pub profiles: &'a WeaponProfiles,
    pub stats: CareerStats,
}

pub struct MenuSystem {
    pub multi: bool,
    pub lan: bool,
    pub character: bool,
    pub pose: usize,
    pub skin: crate::hero::HeroSkin,
    pub nick: String,
    pub naming: bool,
    pub code: String,
    pub code_focused: bool,
    pub anim: crate::hero::HeroAnimation,
    pub profile_name: String,
    pub status: [String; 2],
    pub selection: usize,
    pub landscape: usize,
    pub map_picker_open: bool,
    mix: [f32; 3],
    hover_mode: Option<usize>,
    pub weapon: usize,
    pub stack: MenuStack,
    pub settings_state: SettingsState,
    pub deployments: DeploymentsState,
    pub codex: CodexState,
    pub guide: GuideState,
    hover: UiHoverTracker,
}

impl Default for MenuSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuSystem {
    pub fn new() -> Self {
        Self {
            multi: false,
            lan: false,
            character: false,
            pose: 0,
            skin: Default::default(),
            nick: String::new(),
            naming: false,
            code: String::new(),
            code_focused: false,
            anim: Default::default(),
            profile_name: String::new(),
            status: ["尚未发现房间".into(), "等待连接".into()],
            selection: 0,
            landscape: 0,
            map_picker_open: false,
            mix: [0.; 3],
            hover_mode: None,
            weapon: crate::weapon::WeaponKind::Carbine as usize,
            stack: MenuStack::default(),
            settings_state: SettingsState::default(),
            deployments: DeploymentsState::default(),
            codex: CodexState::default(),
            guide: GuideState::default(),
            hover: UiHoverTracker::default(),
        }
    }

    pub fn preview_mode(&self) -> Option<usize> {
        self.hover_mode
    }
    pub fn is_open(&self) -> bool {
        self.stack.is_open()
    }

    pub fn editing_text(&self) -> bool {
        self.naming
            || (self.code_focused
                && self.multi
                && !self.character
                && !self.stack.has_confirm()
                && matches!(self.stack.top(), Some(MenuPage::MainMenu | MenuPage::Multiplayer)))
    }

    pub fn draw_and_update(
        &mut self,
        mut ctx: FrameMenuContext<'_>,
        settings: &mut AppSettings,
    ) -> (MenuCommand, Vec<UiSfx>) {
        let mut sfx_queue = Vec::new();
        self.stack.advance(ctx.dt);
        self.hover.begin_frame();

        let has_confirm = self.stack.has_confirm();
        let page = self.stack.top();
        self.character = page == Some(MenuPage::Character);
        let chrome = self.stack.from_lobby()
            && matches!(
                page,
                Some(
                    MenuPage::MainMenu
                        | MenuPage::Solo
                        | MenuPage::Multiplayer
                        | MenuPage::Character
                        | MenuPage::Codex
                        | MenuPage::Settings
                        | MenuPage::Deployments
                        | MenuPage::Guide
                        | MenuPage::Stats
                        | MenuPage::Workshop
                )
            );
        let inset = chrome
            && !matches!(
                page,
                Some(
                    MenuPage::MainMenu
                        | MenuPage::Solo
                        | MenuPage::Multiplayer
                        | MenuPage::Character
                        | MenuPage::Workshop
                )
            );
        let physical = ctx.pointer;
        if inset {
            ctx.pointer = nav::body(physical);
        }
        let raw_click = is_mouse_button_pressed(MouseButton::Left);
        let raw_down = is_mouse_button_down(MouseButton::Left);
        let raw_esc = ctx.esc_allowed && is_key_pressed(KeyCode::Escape);

        // Suppress background page input whenever a ConfirmModal is active.
        let ((page_click, page_esc), (modal_click, modal_esc)) =
            route_input(has_confirm, raw_click, raw_esc);
        let page_down = raw_down && !has_confirm;

        let mut command = MenuCommand::None;
        let open_t = self.stack.anim_t;

        let ui_in = UiInput {
            pointer: ctx.pointer,
            click: page_click,
            down: page_down,
            esc: page_esc,
            open_t,
        };

        match self.stack.top() {
            Some(MenuPage::Workshop) => {
                if !has_confirm {
                    command = MenuCommand::Hub;
                }
            }
            Some(
                MenuPage::MainMenu | MenuPage::Solo | MenuPage::Multiplayer | MenuPage::Character,
            ) => {
                command = self.draw_main_menu(
                    ctx.pointer,
                    page_click,
                    page_esc,
                    !has_confirm,
                    settings.language,
                    open_t,
                    &mut sfx_queue,
                );
            }
            Some(MenuPage::Pause(pause_ctx)) => {
                command = self.draw_pause_menu(pause_ctx, ui_in, settings.language, &mut sfx_queue);
            }
            Some(MenuPage::Settings) => {
                let out = self
                    .settings_state
                    .draw_and_update(settings, ui_in, &mut self.hover);
                if let Some(s) = out.sfx {
                    sfx_queue.push(s);
                }
                if out.settings_changed {
                    command = MenuCommand::SettingsChanged {
                        resolution_changed: out.resolution_changed,
                        fullscreen_changed: out.fullscreen_changed,
                    };
                }
                if out.open_hub {
                    command = MenuCommand::Hub;
                } else if out.open_dev_weapons {
                    command = MenuCommand::OpenDevWeapons;
                } else if out.request_reset {
                    self.stack.open_confirm(ConfirmAction::ResetSettingsTab);
                } else if out.back {
                    self.stack.pop();
                }
            }
            Some(MenuPage::Deployments) => {
                if inset && open_t >= 0.35 {
                    let (picked, tsfx) = pages::workshop_subtabs(
                        1,
                        ctx.pointer,
                        page_click,
                        settings.language,
                        &mut self.hover,
                    );
                    if let Some(s) = tsfx {
                        sfx_queue.push(s);
                    }
                    match picked {
                        Some(0) => {
                            if let Some(top) = self.stack.pages.last_mut() {
                                *top = MenuPage::Workshop;
                            }
                            command = MenuCommand::Hub;
                        }
                        Some(2) => command = MenuCommand::OpenDevWeapons,
                        _ => {}
                    }
                }
                if matches!(self.stack.top(), Some(MenuPage::Deployments)) {
                    let (cmd, req_confirm, sfx, back) = self.deployments.draw_and_update(
                        settings.language,
                        ui_in,
                        ctx.profiles,
                        &mut self.hover,
                    );
                    if let Some(s) = sfx {
                        sfx_queue.push(s);
                    }
                    if let Some(act) = req_confirm {
                        self.stack.open_confirm(act);
                    } else if !matches!(cmd, MenuCommand::None) {
                        command = cmd;
                    } else if back {
                        self.stack.pop();
                    }
                }
            }
            Some(MenuPage::Codex) => {
                let (sfx, test_cmd, back) = self.codex.draw_and_update(
                    settings.language,
                    ui_in,
                    ctx.weapons,
                    ctx.gear,
                    ctx.tuning,
                    ctx.profiles,
                    &mut self.hover,
                );
                if let Some(s) = sfx {
                    sfx_queue.push(s);
                }
                if let Some((kind, kit)) = test_cmd {
                    command = MenuCommand::TestInTraining(kind, kit);
                } else if back {
                    self.stack.pop();
                }
            }
            Some(MenuPage::Stats) => {
                let (req_confirm, sfx, back) = draw_and_update_stats(
                    settings.language,
                    ctx.stats,
                    open_t,
                    ctx.pointer,
                    page_click,
                    page_esc,
                    &mut self.hover,
                );
                if let Some(s) = sfx {
                    sfx_queue.push(s);
                }
                if let Some(act) = req_confirm {
                    self.stack.open_confirm(act);
                } else if back {
                    self.stack.pop();
                }
            }
            Some(MenuPage::Guide) => {
                let (sfx, back) = self.guide.draw_and_update(settings, ui_in, &mut self.hover);
                if let Some(s) = sfx {
                    sfx_queue.push(s);
                }
                if back {
                    self.stack.pop();
                }
            }
            None => {}
        }

        if inset {
            nav::end();
            ctx.pointer = physical;
        }
        if chrome && open_t < 1. && page != Some(MenuPage::Solo) {
            draw_rectangle(0., 30., 480., 240., with_alpha(SURFACE_0, 0.45 * (1. - open_t)));
        }
        if chrome
            && let Some(i) = nav::header(
                page.unwrap(),
                physical,
                settings.language,
                page_click
                    && open_t > 0.3
                    && self.settings_state.listening.is_none()
                    && !self.stack.has_confirm(),
            )
        {
            command = self.go(i);
            sfx_queue.push(UiSfx::Click);
        }
        if matches!(command, MenuCommand::Hub) && self.stack.from_lobby() {
            self.stack.navigate(MenuPage::Workshop);
        }
        self.character = self.stack.top() == Some(MenuPage::Character);
        if let Some((action, modal, ct)) = self.stack.confirm {
            let (res, csfx) = modal.draw_and_update(
                settings.language,
                ct,
                ctx.pointer,
                modal_click,
                modal_esc,
                &mut self.hover,
            );
            if let Some(s) = csfx {
                sfx_queue.push(s);
            }
            match res {
                ConfirmResult::Pending => {}
                ConfirmResult::Cancelled => {
                    self.stack.confirm = None;
                }
                ConfirmResult::Confirmed => {
                    self.stack.confirm = None;
                    match action {
                        ConfirmAction::QuitGame => command = MenuCommand::Quit,
                        ConfirmAction::ReturnToMainMenu => command = MenuCommand::ReturnToMainMenu,
                        ConfirmAction::OverwritePreset(slot) => {
                            command = MenuCommand::SavePreset(slot);
                        }
                        ConfirmAction::ClearPreset(slot) => {
                            command = MenuCommand::ClearPreset(slot);
                        }
                        ConfirmAction::ResetStats => {
                            command = MenuCommand::ResetStats;
                        }
                        ConfirmAction::ResetSettingsTab => {
                            let mut res_ch = false;
                            let mut fs_ch = false;
                            match self.settings_state.tab {
                                SettingsTab::Audio => settings.reset_audio(),
                                SettingsTab::Display => {
                                    settings.reset_display();
                                    res_ch = true;
                                    fs_ch = true;
                                }
                                SettingsTab::Language => {
                                    settings.language = Language::SimplifiedChinese;
                                }
                                SettingsTab::Keybinds => settings.reset_keybinds(),
                                SettingsTab::Gameplay => settings.reset_gameplay(),
                            }
                            command = MenuCommand::SettingsChanged {
                                resolution_changed: res_ch,
                                fullscreen_changed: fs_ch,
                            };
                        }
                    }
                }
            }
        }

        self.hover.end_frame();
        (command, sfx_queue)
    }

    fn draw_main_menu(
        &mut self,
        pointer: Vec2,
        click: bool,
        esc_pressed: bool,
        allow_input: bool,
        language: Language,
        open_t: f32,
        sfx_queue: &mut Vec<UiSfx>,
    ) -> MenuCommand {
        let tr = |en, zh| language.text(en, zh);
        let expanded = self.stack.top() == Some(MenuPage::Solo);
        let network = self.stack.top() == Some(MenuPage::Multiplayer);
        let allow_click = allow_input && click && open_t > 0.3;
        self.hover_mode = None;
        if network {
            self.multi = true;
        }
        if !self.multi || expanded || self.character {
            self.code_focused = false;
        }
        let center = |r: Rect, t: &str, c: Color, a: f32| {
            let a = a.min((r.w - 4.) / width(t, 1.).max(1.));
            label_shadow(
                t,
                (r.center().x - width(t, a) * 0.5).round(),
                (r.center().y - height(t, a) * 0.5).round(),
                a,
                c,
            );
        };
        let flat_btn = |r: Rect,
                        title: &str,
                        style: ButtonStyle,
                        selected: bool,
                        id: u64,
                        hover: &mut UiHoverTracker,
                        sfx_queue: &mut Vec<UiSfx>| {
            let (hit, sfx) = rpg_button(r, title, style, selected, pointer, allow_click, hover, id);
            if let Some(s) = sfx {
                sfx_queue.push(s);
            }
            hit
        };

        if self.character {
            if esc_pressed {
                if self.naming {
                    self.naming = false;
                } else {
                    self.stack.pop();
                    self.character = false;
                }
            }
            label_shadow(tr("CALL SIGN", "玩家昵称"), 298., 47., 0.68, TEXT_SECONDARY);
            label_shadow(
                tr("APPEARANCE / 05", "出战形象 / 05"),
                298.,
                92.,
                0.68,
                TEXT_SECONDARY,
            );
            for (i, &skin) in crate::hero::HeroSkin::ALL.iter().enumerate() {
                let r = backdrop::portrait(i);
                let on = self.skin == skin;
                let over = r.contains(pointer);
                draw_hairline_rect(
                    r,
                    if on {
                        ACCENT_GOLD
                    } else if over {
                        BORDER_ACTIVE
                    } else {
                        BORDER_SUBTLE
                    },
                );
                if on {
                    draw_rectangle(r.x + 1., r.y + 1., 2., r.h - 2., ACCENT_GOLD);
                    let x = r.right() - 9.;
                    draw_line(x, r.y + 4., x + 2., r.y + 6., 1., ACCENT_GOLD);
                    draw_line(x + 2., r.y + 6., x + 6., r.y + 2., 1., ACCENT_GOLD);
                }
                let name = [
                    tr("Maid", "原版女仆"),
                    tr("Neon", "霓虹"),
                    tr("Hydrogen", "氢"),
                    tr("Astra", "星芒"),
                    tr("Antlers", "鹿角"),
                ][i];
                center(
                    Rect::new(r.x + 31., r.y + 4., 47., 14.),
                    name,
                    if on { ACCENT_GOLD } else { TEXT_PRIMARY },
                    0.67,
                );
                center(
                    Rect::new(r.x + 31., r.y + 18., 47., 13.),
                    ["DeepSeek", "Gemini", "Gemini", "GPT", "MiniMax"][i],
                    if on { TEXT_PRIMARY } else { TEXT_MUTED },
                    0.52,
                );
                if allow_click && over {
                    self.skin = skin;
                    sfx_queue.push(UiSfx::Click);
                }
            }
            center(
                Rect::new(298., 228., 164., 24.),
                &format!(
                    "{} · {}",
                    tr("Active", "当前出战中"),
                    self.skin.label(language)
                ),
                ACCENT_GOLD,
                0.65,
            );
            for (i, name) in [tr("Idle", "待机"), tr("Run", "奔跑"), tr("Armed", "持枪")]
                .iter()
                .enumerate()
            {
                let active = self.pose == i;
                if flat_btn(
                    Rect::new(86. + i as f32 * 52., 240., 50., 20.),
                    name,
                    if active {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Normal
                    },
                    active,
                    30 + i as u64,
                    &mut self.hover,
                    sfx_queue,
                ) {
                    self.pose = i;
                }
            }
            if self.pose == 2 {
                let all = crate::weapon::WeaponKind::ALL;
                let prev_r = Rect::new(86., 216., 22., 19.);
                let next_r = Rect::new(218., 216., 22., 19.);
                if flat_btn(
                    prev_r,
                    " ",
                    ButtonStyle::Normal,
                    false,
                    41,
                    &mut self.hover,
                    sfx_queue,
                ) {
                    self.weapon = (self.weapon + all.len() - 1) % all.len();
                }
                draw_micro_icon(
                    MicroIcon::ChevronLeft,
                    prev_r.center(),
                    if prev_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
                );
                if flat_btn(
                    next_r,
                    " ",
                    ButtonStyle::Normal,
                    false,
                    42,
                    &mut self.hover,
                    sfx_queue,
                ) {
                    self.weapon = (self.weapon + 1) % all.len();
                }
                draw_micro_icon(
                    MicroIcon::ChevronRight,
                    next_r.center(),
                    if next_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
                );
                flat_btn(
                    Rect::new(109., 216., 108., 19.),
                    WeaponProfiles::default().name(all[self.weapon], language),
                    ButtonStyle::Normal,
                    false,
                    43,
                    &mut self.hover,
                    sfx_queue,
                );
            }
            let caret = if self.naming && get_time() % 1. < 0.5 {
                "|"
            } else {
                ""
            };
            let nick_rect = Rect::new(298., 61., 164., 23.);
            draw_flat_panel(
                nick_rect,
                SURFACE_0,
                if self.naming {
                    ACCENT_GOLD
                } else if nick_rect.contains(pointer) {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                },
            );
            let shown_nick = if self.nick.is_empty() && !self.naming {
                tr("Enter nickname", "点击输入昵称").to_owned()
            } else {
                format!("{}{caret}", self.nick)
            };
            label_shadow(
                &shown_nick,
                nick_rect.x + 8.,
                (nick_rect.y + (nick_rect.h - height(&shown_nick, 0.72)) * 0.5).round(),
                0.72,
                if self.nick.is_empty() && !self.naming {
                    TEXT_MUTED
                } else {
                    TEXT_PRIMARY
                },
            );
            if allow_click {
                self.naming = nick_rect.contains(pointer);
                if self.naming {
                    sfx_queue.push(UiSfx::Click);
                }
            }
            if allow_input && self.naming {
                while let Some(c) = get_char_pressed() {
                    if !c.is_control() && self.nick.chars().count() < 12 {
                        self.nick.push(c);
                    }
                }
                if is_key_pressed(KeyCode::Backspace) {
                    self.nick.pop();
                }
                if is_key_pressed(KeyCode::Enter) {
                    self.naming = false;
                }
            }
            return MenuCommand::None;
        }

        // Top-right personal player badge (navigates to Character) + Stats chip
        let display_nick = if self.nick.trim().is_empty() {
            self.skin.label(language)
        } else {
            self.nick.trim()
        };
        let stats_btn = Rect::new(426., 35., 44., 19.);
        let badge_w = (width(display_nick, 0.66) + 16.).clamp(52., 104.).round();
        let badge_r = Rect::new(stats_btn.x - badge_w - 4., 35., badge_w, 19.);
        let badge_over = badge_r.contains(pointer);
        draw_flat_panel(
            badge_r,
            if badge_over { SURFACE_HOVER } else { SURFACE_1 },
            if badge_over { BORDER_ACTIVE } else { BORDER_SUBTLE },
        );
        draw_rectangle(badge_r.x + 1., badge_r.y + 4., 2., badge_r.h - 8., ACCENT_GOLD);
        let ns = ((badge_r.w - 12.) / width(display_nick, 1.).max(1.)).min(0.66);
        label_shadow(
            display_nick,
            (badge_r.x + 7. + (badge_r.w - 10. - width(display_nick, ns)) * 0.5).round(),
            (badge_r.y + (badge_r.h - height(display_nick, ns)) * 0.5).round(),
            ns,
            TEXT_PRIMARY,
        );
        if allow_click && badge_over {
            sfx_queue.push(UiSfx::Click);
            self.stack.navigate(MenuPage::Character);
            return MenuCommand::None;
        }
        if flat_btn(
            stats_btn,
            tr("Stats", "战绩"),
            ButtonStyle::Normal,
            false,
            6,
            &mut self.hover,
            sfx_queue,
        ) {
            self.stack.navigate(MenuPage::Stats);
            return MenuCommand::None;
        }

        if esc_pressed && self.code_focused {
            self.code_focused = false;
            return MenuCommand::None;
        }
        if esc_pressed && self.map_picker_open {
            self.map_picker_open = false;
            sfx_queue.push(UiSfx::Cancel);
            return MenuCommand::None;
        }
        if (expanded || network) && esc_pressed {
            self.stack.pop();
            return MenuCommand::None;
        }
        if esc_pressed {
            self.stack.open_confirm(ConfirmAction::QuitGame)
        }

        if self.selection != 0 || expanded {
            self.map_picker_open = false;
        }
        let show_map_btn = self.selection == 0 && !expanded && !self.map_picker_open;

        // Strict Parent -> Child Bottom-Left Control Module
        // Top-level `单人 | 多人` segmented switcher ALWAYS anchors the TOP of this module,
        // and BOTH Solo & Multi share the exact same 3-mode visual thumbnail selector & dedicated Survival map selector!
        let panel_rect = if self.multi {
            if expanded || self.map_picker_open {
                Rect::new(10., 84., 136., 178.)
            } else if show_map_btn {
                Rect::new(10., 96., 136., 166.)
            } else {
                Rect::new(10., 116., 136., 146.)
            }
        } else if expanded || self.map_picker_open {
            Rect::new(10., 100., 136., 162.)
        } else if show_map_btn {
            Rect::new(10., 132., 136., 130.)
        } else {
            Rect::new(10., 156., 136., 106.)
        };
        draw_flat_panel(panel_rect, with_alpha(SURFACE_1, 0.94), BORDER_SUBTLE);

        let sw_y = panel_rect.y + 4.;
        let sw_trough = Rect::new(13., sw_y, 130., 19.);
        draw_flat_panel(sw_trough, SURFACE_0, BORDER_SUBTLE);
        if flat_btn(
            Rect::new(14., sw_y + 1., 63., 17.),
            tr("Solo", "单人"),
            if !self.multi {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Ghost
            },
            !self.multi,
            11,
            &mut self.hover,
            sfx_queue,
        ) {
            self.multi = false;
            self.code_focused = false;
            self.map_picker_open = false;
            if expanded || network {
                self.stack.pop();
            }
        }
        if flat_btn(
            Rect::new(79., sw_y + 1., 63., 17.),
            tr("Multi", "多人"),
            if self.multi {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Ghost
            },
            self.multi,
            12,
            &mut self.hover,
            sfx_queue,
        ) {
            self.multi = true;
            self.map_picker_open = false;
            if expanded {
                self.stack.pop();
            }
        }

        let islands = self.landscape.min(2);
        let titles = [
            tr("Survival", "生存模式"),
            tr("Custom", "自定义对战"),
            tr("Training", "综合训练基地"),
        ];
        let subs = if self.multi {
            [
                tr("24P · Hard AI Fill", "24人满编 · 空位补困难AI"),
                tr("TDM / Control", "团竞 · 占点 · 自制图"),
                tr("Co-op Range", "联机训练营"),
            ]
        } else {
            [
                tr("24P · 23 Hard AI", "24人满编 · 23困难AI"),
                tr("Editor", "战术编辑器"),
                tr("Practice", "五区自由练习"),
            ]
        };
        let selected = self.selection;
        let tile = |r: Rect, i: usize, id: u64, is_active: bool, sfx: &mut Vec<UiSfx>| {
            let over = r.contains(pointer);
            let fill = if over { SURFACE_HOVER } else { SURFACE_2 };
            let border = if is_active {
                ACCENT_GOLD
            } else if over {
                BORDER_ACTIVE
            } else {
                BORDER_SUBTLE
            };
            draw_flat_panel(r, fill, border);
            if is_active {
                draw_rectangle(r.x + 1., r.y + 3., 2., r.h - 6., ACCENT_GOLD);
            }
            let img_h = (r.h - 5.).clamp(16., 22.);
            let img_w = (img_h * 39. / 22.).round();
            if i == 0 {
                tactical_thumbnail(r, islands);
            } else {
                backdrop::picture(
                    i,
                    Rect::new(r.x + 6., (r.center().y - img_h * 0.5).round(), img_w, img_h),
                    1.,
                );
            }
            let tx = r.x + img_w + 10.;
            let tw = r.w - img_w - 13.;
            center(
                Rect::new(tx, r.y + 1., tw, r.h * 0.56),
                titles[i],
                if is_active { ACCENT_GOLD } else { TEXT_PRIMARY },
                0.66f32.min(tw / width(titles[i], 1.).max(1.)),
            );
            if id == 16 {
                let sub_lbl = if expanded {
                    tr("Hide", "收起")
                } else {
                    tr("Switch Mode", "切换模式")
                };
                let sc = 0.50f32.min((tw - 10.) / width(sub_lbl, 1.).max(1.));
                let sw = width(sub_lbl, sc);
                let total_w = sw + 8.;
                let sx = (tx + (tw - total_w) * 0.5).round();
                let sy = (r.bottom() - 12. + (10. - height(sub_lbl, sc)) * 0.5).round();
                label_shadow(sub_lbl, sx, sy, sc, TEXT_SECONDARY);
                draw_micro_icon(
                    if expanded {
                        MicroIcon::ChevronUp
                    } else {
                        MicroIcon::ChevronDown
                    },
                    vec2(sx + sw + 5., r.bottom() - 7.),
                    if over { ACCENT_GOLD } else { TEXT_SECONDARY },
                );
            } else {
                center(
                    Rect::new(tx, r.bottom() - 12., tw, 10.),
                    subs[i],
                    TEXT_SECONDARY,
                    0.50,
                );
            }
            let hit = over && allow_click;
            if hit {
                sfx.push(UiSfx::Click);
            }
            hit
        };

        let draw_picker_header = |y: f32, title_txt: &str, sfx: &mut Vec<UiSfx>| -> bool {
            label_shadow(title_txt, 16., y + 1., 0.54, TEXT_SECONDARY);
            let close_r = Rect::new(110., y, 32., 11.);
            let hot = close_r.contains(pointer);
            label_shadow(
                tr("Hide", "收起"),
                close_r.x + 2.,
                y + 1.,
                0.50,
                if hot { ACCENT_GOLD } else { TEXT_MUTED },
            );
            draw_micro_icon(
                MicroIcon::ChevronUp,
                vec2(close_r.right() - 5., close_r.center().y),
                if hot { ACCENT_GOLD } else { TEXT_MUTED },
            );
            let hit = hot && allow_click;
            if hit {
                sfx.push(UiSfx::Click);
            }
            hit
        };

        if self.multi {
            // Child 1: Flat secondary network scope tab trough (Public | LAN)
            let net_y = sw_y + 23.;
            let net_trough = Rect::new(14., net_y, 128., 15.);
            draw_flat_panel(net_trough, SURFACE_0, BORDER_SUBTLE);
            for (ni, (is_lan, lbl, id)) in [
                (false, tr("Public", "公网"), 13u64),
                (true, tr("LAN", "局域网"), 14u64),
            ]
            .into_iter()
            .enumerate()
            {
                let nr = Rect::new(15. + ni as f32 * 63., net_y + 1., 63., 13.);
                let active = self.lan == is_lan;
                let over = nr.contains(pointer);
                if over && allow_input {
                    if let Some(h) = self.hover.mark_hover(id) {
                        sfx_queue.push(h);
                    }
                }
                if active {
                    draw_rectangle(nr.x, nr.y, nr.w, nr.h, SURFACE_2);
                    draw_rectangle(nr.x + 4., nr.bottom() - 2., nr.w - 8., 2., ACCENT_GOLD);
                } else if over {
                    draw_rectangle(nr.x, nr.y, nr.w, nr.h, SURFACE_HOVER);
                }
                center(
                    nr,
                    lbl,
                    if active {
                        ACCENT_GOLD
                    } else if over {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                    0.56,
                );
                if over && allow_click && !active {
                    self.lan = is_lan;
                    sfx_queue.push(UiSfx::Click);
                }
            }

            // Child 2: Mode Selector OR Dedicated Survival Map Selector
            if expanded {
                if draw_picker_header(126., tr("SELECT MODE", "选择游戏模式"), sfx_queue) {
                    self.stack.pop();
                }
                for i in 0..3 {
                    let r = card(i);
                    if r.contains(pointer) {
                        self.hover_mode = Some(i);
                    }
                    if tile(r, i, 50 + i as u64, selected == i, sfx_queue) {
                        self.selection = i;
                        self.map_picker_open = false;
                        self.stack.pop();
                    }
                }
            } else if self.map_picker_open {
                if draw_picker_header(126., tr("SELECT MAP", "选择生存地图"), sfx_queue) {
                    self.map_picker_open = false;
                }
                for m in 0..3 {
                    let r = card(m);
                    if draw_survival_map_card(r, m, islands == m, language, pointer) && allow_click {
                        self.landscape = m;
                        self.map_picker_open = false;
                        sfx_queue.push(UiSfx::Click);
                    }
                }
            } else {
                let mode_r = if show_map_btn {
                    Rect::new(14., 141., 128., 31.)
                } else {
                    Rect::new(14., 162., 128., 35.)
                };
                if tile(mode_r, self.selection, 16, false, sfx_queue) {
                    self.map_picker_open = false;
                    self.stack.push(MenuPage::Solo);
                }
                if show_map_btn
                    && draw_survival_map_button(
                        Rect::new(14., 176., 128., 22.),
                        islands,
                        language,
                        pointer,
                        true,
                    )
                    && allow_click
                {
                    self.map_picker_open = true;
                    sfx_queue.push(UiSfx::Click);
                }

                // Child 3: Compact Room-code quick join bar (focus-gated, paste-friendly)
                let input_r = Rect::new(14., 201., 90., 20.);
                if allow_click {
                    let was = self.code_focused;
                    self.code_focused = input_r.contains(pointer);
                    if self.code_focused && !was {
                        sfx_queue.push(UiSfx::Click);
                    }
                }
                if allow_input {
                    let ctrl =
                        is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
                    if ctrl && is_key_pressed(KeyCode::V) {
                        if let Some(clip) = macroquad::miniquad::window::clipboard_get() {
                            let clean: String = clip
                                .chars()
                                .filter(char::is_ascii_alphanumeric)
                                .take(4)
                                .map(|c| c.to_ascii_uppercase())
                                .collect();
                            if !clean.is_empty() {
                                self.code = clean;
                                self.code_focused = true;
                            }
                        }
                    }
                    if self.code_focused {
                        while let Some(c) = get_char_pressed() {
                            if !ctrl && c.is_ascii_alphanumeric() && self.code.len() < 4 {
                                self.code.push(c.to_ascii_uppercase());
                            }
                        }
                        if is_key_pressed(KeyCode::Backspace) {
                            self.code.pop();
                        }
                    }
                }
                let code_ready = self.code.len() == 4;
                draw_flat_panel(
                    input_r,
                    SURFACE_0,
                    if self.code_focused || code_ready {
                        ACCENT_GOLD
                    } else if input_r.contains(pointer) {
                        BORDER_ACTIVE
                    } else {
                        BORDER_SUBTLE
                    },
                );
                if self.code.is_empty() && !self.code_focused {
                    let ph = tr("Room code / Ctrl+V", "输入房间号 / 粘贴 Ctrl+V");
                    let ps = ((input_r.w - 8.) / width(ph, 1.).max(1.)).min(0.56);
                    label_shadow(
                        ph,
                        input_r.x + 4.,
                        (input_r.y + (input_r.h - height(ph, ps)) * 0.5).round(),
                        ps,
                        TEXT_MUTED,
                    );
                } else {
                    let caret = if self.code_focused
                        && self.code.len() < 4
                        && (get_time() * 2.0) as u32 % 2 == 0
                    {
                        "_"
                    } else {
                        ""
                    };
                    let disp = format!("{}{caret}", self.code);
                    label_shadow(
                        &disp,
                        (input_r.x + (input_r.w - width(&disp, 0.85)) * 0.5).round(),
                        (input_r.y + (input_r.h - height(&disp, 0.85)) * 0.5).round(),
                        0.85,
                        if self.code.is_empty() {
                            TEXT_MUTED
                        } else {
                            ACCENT_GOLD
                        },
                    );
                }
                let join = flat_btn(
                    Rect::new(107., 201., 35., 20.),
                    tr("Join", "加入"),
                    if code_ready {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Disabled
                    },
                    code_ready,
                    18,
                    &mut self.hover,
                    sfx_queue,
                );
                if allow_input && code_ready && (join || (self.code_focused && is_key_pressed(KeyCode::Enter))) {
                    self.code_focused = false;
                    return MenuCommand::QuickJoin(self.lan, std::mem::take(&mut self.code));
                }
            }

            // Bottom CTA: Primary Create Room (with selected mode!) + Room Browser
            if flat_btn(
                Rect::new(14., 225., 63., 33.),
                tr("Create", "创建房间"),
                ButtonStyle::Hero,
                false,
                99,
                &mut self.hover,
                sfx_queue,
            ) {
                return MenuCommand::QuickHost(self.lan, self.selection);
            }
            if flat_btn(
                Rect::new(81., 225., 61., 33.),
                tr("Browse", "房间列表"),
                ButtonStyle::Normal,
                false,
                15,
                &mut self.hover,
                sfx_queue,
            ) {
                return if self.lan {
                    MenuCommand::OpenLan(self.selection)
                } else {
                    MenuCommand::OpenOnline(self.selection)
                };
            }
        } else {
            if expanded {
                if draw_picker_header(125., tr("SELECT MODE", "选择游戏模式"), sfx_queue) {
                    self.stack.pop();
                }
                for i in 0..3 {
                    let r = card(i);
                    if r.contains(pointer) {
                        self.hover_mode = Some(i);
                    }
                    if tile(r, i, 50 + i as u64, selected == i, sfx_queue) {
                        self.selection = i;
                        self.map_picker_open = false;
                        self.stack.pop();
                    }
                }
            } else if self.map_picker_open {
                if draw_picker_header(125., tr("SELECT MAP", "选择生存地图"), sfx_queue) {
                    self.map_picker_open = false;
                }
                for m in 0..3 {
                    let r = card(m);
                    if draw_survival_map_card(r, m, islands == m, language, pointer) && allow_click {
                        self.landscape = m;
                        self.map_picker_open = false;
                        sfx_queue.push(UiSfx::Click);
                    }
                }
            } else {
                let mode_r = if show_map_btn {
                    Rect::new(14., 159., 128., 35.)
                } else {
                    Rect::new(14., 184., 128., 38.)
                };
                if tile(mode_r, self.selection, 16, false, sfx_queue) {
                    self.map_picker_open = false;
                    self.stack.push(MenuPage::Solo);
                }
                if show_map_btn
                    && draw_survival_map_button(
                        Rect::new(14., 198., 128., 25.),
                        islands,
                        language,
                        pointer,
                        true,
                    )
                    && allow_click
                {
                    self.map_picker_open = true;
                    sfx_queue.push(UiSfx::Click);
                }
            }

            if flat_btn(
                Rect::new(14., 228., 128., 30.),
                tr("PLAY", "开始游戏"),
                ButtonStyle::Hero,
                false,
                99,
                &mut self.hover,
                sfx_queue,
            ) {
                return [
                    MenuCommand::Survival,
                    MenuCommand::OpenEditor(None),
                    MenuCommand::StartTraining,
                ]
                .into_iter()
                .nth(self.selection)
                .unwrap();
            }
        }
        center(
            Rect::new(179., 204., 132., 16.),
            self.skin.label(language),
            TEXT_PRIMARY,
            0.67,
        );
        let ver = crate::update::badge();
        label_shadow(
            &ver,
            (472. - width(&ver, 0.52)).round(),
            256.,
            0.52,
            with_alpha(TEXT_SECONDARY, 0.88),
        );
        MenuCommand::None
    }

    fn draw_pause_menu(
        &mut self,
        ctx: PauseContext,
        ui: UiInput,
        language: Language,
        sfx_queue: &mut Vec<UiSfx>,
    ) -> MenuCommand {
        let UiInput {
            pointer,
            click,
            esc: esc_pressed,
            open_t,
            ..
        } = ui;
        draw_scrim(0.72 * widgets::ease_out_cubic(open_t));
        let panel_h = if ctx.is_skirmish { 188.0 } else { 164.0 };
        let panel = draw_rpg_panel(
            Rect::new(142.0, (HEIGHT - panel_h) * 0.5, 196.0, panel_h),
            open_t,
            Some(if ctx.online {
                language.text("ONLINE • LIVE", "联机对局仍在进行")
            } else {
                language.text("PAUSED", "已暂停")
            }),
        );
        if esc_pressed {
            sfx_queue.push(UiSfx::Cancel);
            return MenuCommand::Resume;
        }
        if open_t < 0.35 {
            return MenuCommand::None;
        }

        let mut rows: Vec<(&str, &str, ButtonStyle, usize)> = vec![
            ("RESUME GAME", "继续游戏", ButtonStyle::Hero, 0),
            ("RESTART", "重新开始当前对局", ButtonStyle::Normal, 1),
        ];
        if ctx.online {
            rows.pop();
        }
        if ctx.is_skirmish {
            rows.push(("RETURN TO EDITOR", "返回布置", ButtonStyle::Normal, 2));
        }
        rows.push(("SETTINGS", "系统设置", ButtonStyle::Normal, 3));
        rows.push(("CONTROLS & GUIDE", "操作说明", ButtonStyle::Normal, 4));
        rows.push(("MAIN MENU", "返回主菜单", ButtonStyle::Danger, 5));

        for (idx, (en, zh, style, action_id)) in rows.into_iter().enumerate() {
            let btn = Rect::new(
                panel.x + 14.0,
                panel.y + 18.0 + idx as f32 * 24.0,
                panel.w - 28.0,
                20.0,
            );
            let (hit, sfx) = rpg_button(
                btn,
                language.text(en, zh),
                style,
                false,
                pointer,
                click,
                &mut self.hover,
                50 + action_id as u64,
            );
            if let Some(s) = sfx {
                sfx_queue.push(s);
            }
            if hit {
                match action_id {
                    0 => return MenuCommand::Resume,
                    1 => return MenuCommand::Restart,
                    2 => return MenuCommand::ReturnToEditor,
                    3 => self.stack.push(MenuPage::Settings),
                    4 => self.stack.push(MenuPage::Guide),
                    5 => self.stack.open_confirm(ConfirmAction::ReturnToMainMenu),
                    _ => {}
                }
            }
        }
        let _ = (SEMANTIC_DANGER, SEMANTIC_OXYGEN, SURFACE_2, BORDER_SUBTLE, TEXT_PRIMARY);
        MenuCommand::None
    }
}

#[test]
fn navigation_returns_to_origin() {
    let mut s = MenuStack::default();
    s.push(MenuPage::Multiplayer);
    s.push(MenuPage::Settings);
    s.pop();
    assert_eq!(s.top(), Some(MenuPage::Multiplayer));
    s.pop();
    assert_eq!(s.top(), Some(MenuPage::MainMenu));
    s.replace(MenuPage::Pause(PauseContext {
        online: true,
        is_skirmish: false,
    }));
    s.push(MenuPage::Settings);
    s.pop();
    assert!(matches!(s.top(), Some(MenuPage::Pause(_))));
}

#[test]
fn navigation_layout_and_modal_input() {
    let font = fontdue::Font::from_bytes(
        include_bytes!("../../assets/fonts/lantern-ui-sc.ttf").as_slice(),
        Default::default(),
    )
    .unwrap();
    let mut x = 122.;
    for (en, zh, w) in nav::NAV_TABS {
        assert!(x + w <= 400.);
        for text in [en, zh] {
            assert!(
                text.chars().all(|c| font.lookup_glyph_index(c) != 0),
                "{text}"
            );
            let natural = text
                .chars()
                .map(|c| font.metrics(c, 11.).advance_width)
                .sum::<f32>();
            assert!(natural * 0.60 < w - 4., "{text}");
        }
        x += w + 6.;
    }
    for label in [
        "雾汀河谷",
        "自定义对战",
        "综合训练基地",
        "局域网开黑",
        "公网服务器",
        "外围富区",
        "六阶段缩圈",
        "进入编辑器",
        "开始训练",
        "局域网联机   LAN",
        "服务器联机   Online",
        "确认导入",
        "导出",
        "导入",
        "取消",
        "发布为官方",
        "打开下载页",
        "立即更新",
        "暂不更新",
        "一键立即拉取",
        "前往配置中心",
        "返回",
    ] {
        let width = label
            .chars()
            .map(|c| {
                assert!(font.lookup_glyph_index(c) != 0, "{c}");
                let (m, pixels) = font.rasterize(c, 11.);
                assert!(c == ' ' || pixels.iter().any(|&v| v > 0));
                m.advance_width
            })
            .sum::<f32>();
        assert!(
            width < if label.contains("联机") { 172. } else { 81. },
            "{label}"
        );
    }
    let mut stack = MenuStack::default();
    let ((_, page_esc), (_, modal_esc)) = route_input(stack.has_confirm(), false, true);
    assert!(page_esc && !modal_esc);
    stack.open_confirm(ConfirmAction::QuitGame);
    assert_eq!(
        route_input(stack.has_confirm(), true, true),
        ((false, false), (true, true))
    );
    assert_eq!(stack.top(), Some(MenuPage::MainMenu));
}

#[test]
fn navigation_editor_settings_restore() {
    let mut editor = crate::editor::Editor::new();
    let mut map = editor.setup();
    map.seed = 48725;
    map.config.target_kills = 37;
    let encoded = crate::net::protocol::encode_board_rle(&map.board);
    editor.load_setup(map);
    let mut stack = MenuStack::default();
    stack.push(MenuPage::Deployments);
    let saved = std::mem::take(&mut stack);
    stack.clear();
    stack.push(MenuPage::Settings);
    assert_eq!(stack.pop(), Some(MenuPage::Settings));
    assert!(!stack.is_open());
    let after = editor.setup();
    assert_eq!(after.seed, 48725);
    assert_eq!(after.config.target_kills, 37);
    assert_eq!(
        crate::net::protocol::encode_board_rle(&after.board),
        encoded
    );
    stack = saved;
    assert_eq!(stack.pop(), Some(MenuPage::Deployments));
    assert_eq!(stack.top(), Some(MenuPage::MainMenu));
}

fn card(i: usize) -> Rect {
    Rect::new(14., 138. + i as f32 * 27., 128., 25.)
}
pub(crate) fn tactical_thumbnail(r: Rect, islands: usize) {
    thread_local! {static MAPS:[Texture2D;3]=[survey(0),survey(3),survey(4)];}
    let h = r.h - 6.;
    let x = r.x + 5. + (34. - h) * 0.5;
    MAPS.with(|maps| {
        draw_texture_ex(
            &maps[islands as usize],
            x,
            r.y + 3.,
            WHITE,
            DrawTextureParams {
                dest_size: Some(Vec2::splat(h)),
                ..Default::default()
            },
        )
    });
}
pub(crate) fn survival_map_meta(idx: usize, lang: Language) -> (&'static str, &'static str) {
    match idx.min(2) {
        1 => (
            lang.text("Azure Archipelago", "苍溟群岛"),
            lang.text("Islands · Ships & Boats", "群岛海战 · 邮轮快艇"),
        ),
        2 => (
            lang.text("Frost Mirror", "霜镜雪原"),
            lang.text("Snow · Ice Drift", "极寒雪原 · 冰面滑行"),
        ),
        _ => (
            lang.text("Mist Valley", "雾汀河谷"),
            lang.text("River · Rice Paddies", "河谷村镇 · 稻田潜行"),
        ),
    }
}

pub(crate) fn draw_survival_map_button(
    r: Rect,
    map_idx: usize,
    lang: Language,
    pointer: Vec2,
    interactive: bool,
) -> bool {
    let over = interactive && r.contains(pointer);
    draw_flat_panel(
        r,
        if over { SURFACE_HOVER } else { SURFACE_2 },
        if over { ACCENT_GOLD } else { BORDER_SUBTLE },
    );
    draw_rectangle(r.x + 1., r.y + 3., 2., r.h - 6., ACCENT_GOLD);
    let thumb = (r.h - 6.).clamp(12., 18.);
    thread_local! {static MAPS:[Texture2D;3]=[survey(0),survey(3),survey(4)];}
    MAPS.with(|maps| {
        draw_texture_ex(
            &maps[map_idx.min(2)],
            r.x + 6.,
            (r.center().y - thumb * 0.5).round(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(Vec2::splat(thumb)),
                ..Default::default()
            },
        )
    });
    let (name, _) = survival_map_meta(map_idx, lang);
    let badge = if interactive {
        lang.text("Map", "选图")
    } else {
        lang.text("Map", "地图")
    };
    let bsc = 0.50;
    let bw = width(badge, bsc) + if interactive { 9. } else { 2. };
    let tx = r.x + 6. + thumb + 5.;
    let tw = (r.right() - bw - 6. - tx).max(20.);
    let nsc = (tw / width(name, 1.).max(1.)).min(0.60);
    label_shadow(
        name,
        tx,
        (r.center().y - height(name, nsc) * 0.5).round(),
        nsc,
        TEXT_PRIMARY,
    );
    let bx = (r.right() - bw - 4.).round();
    label_shadow(
        badge,
        bx,
        (r.center().y - height(badge, bsc) * 0.5).round(),
        bsc,
        if over { TEXT_PRIMARY } else { ACCENT_GOLD },
    );
    if interactive {
        draw_micro_icon(
            MicroIcon::ChevronDown,
            vec2(r.right() - 7., r.center().y),
            if over { TEXT_PRIMARY } else { ACCENT_GOLD },
        );
    }
    over
}

pub(crate) fn draw_survival_map_card(
    r: Rect,
    map_idx: usize,
    is_active: bool,
    lang: Language,
    pointer: Vec2,
) -> bool {
    let over = r.contains(pointer);
    draw_flat_panel(
        r,
        if over { SURFACE_HOVER } else { SURFACE_2 },
        if is_active {
            ACCENT_GOLD
        } else if over {
            BORDER_ACTIVE
        } else {
            BORDER_SUBTLE
        },
    );
    if is_active {
        draw_rectangle(r.x + 1., r.y + 3., 2., r.h - 6., ACCENT_GOLD);
    }
    tactical_thumbnail(r, map_idx.min(2));
    let (name, sub) = survival_map_meta(map_idx, lang);
    let tx = r.x + 41.;
    let tw = r.w - 44.;
    let ns = (tw / width(name, 1.).max(1.)).min(0.62);
    label_shadow(
        name,
        (tx + (tw - width(name, ns)) * 0.5).round(),
        (r.y + 2. + (r.h * 0.52 - height(name, ns)) * 0.5).round(),
        ns,
        if is_active { ACCENT_GOLD } else { TEXT_PRIMARY },
    );
    let ss = (tw / width(sub, 1.).max(1.)).min(0.46);
    label_shadow(
        sub,
        (tx + (tw - width(sub, ss)) * 0.5).round(),
        (r.bottom() - 11. + (9. - height(sub, ss)) * 0.5).round(),
        ss,
        TEXT_SECONDARY,
    );
    over
}

fn survey_image(i: usize) -> Image {
    use crate::editor::{board::CellKind::*, ruins::Ruin};
    let b = match i {
        0 => Ruin::Delta.board(),
        3 => Ruin::Archipelago.board(),
        4 => Ruin::Frost.board(),
        1 => Ruin::Kiln.board(),
        _ => crate::editor::combat::facility::setup().board,
    };
    let n = b.side() as u16;
    let mut img = Image::gen_image_color(n, n, BLACK);
    for y in 0..n {
        for x in 0..n {
            let t = ivec2(x.into(), y.into());
            img.set_pixel(
                x.into(),
                y.into(),
                if b.survey().is_some() {
                    crate::view::valley::swatch(&b, t.x, t.y)
                } else {
                    match b.cell_kind(t) {
                        Floor => color_u8!(59, 82, 80, 255),
                        Void => BLACK,
                        WoodHigh | WoodLow => ACCENT_GOLD,
                        StoneLow => SEMANTIC_OXYGEN,
                        _ => color_u8!(167, 167, 148, 255),
                    }
                },
            );
        }
    }
    img
}
#[test]
fn valley_thumbnail() {
    let image = survey_image(0);
    assert_eq!((image.width, image.height), (384, 384));
}
pub(crate) fn survey(i: usize) -> Texture2D {
    let tex = Texture2D::from_image(&survey_image(i));
    tex.set_filter(FilterMode::Nearest);
    tex
}
#[test]
fn navigation_solo_cards() {
    let mut stack = MenuStack::default();
    stack.push(MenuPage::Solo);
    for i in 0..3 {
        let r = card(i);
        assert!(r.bottom() < 218.);
        assert_eq!((0..3).filter(|&j| card(j).contains(r.center())).count(), 1);
    }
    stack.pop();
    assert_eq!(stack.top(), Some(MenuPage::MainMenu));
}
