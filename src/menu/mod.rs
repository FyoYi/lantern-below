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
        AQUA, BORDER_DIM, ButtonStyle, ConfirmModal, ConfirmResult, GOLD, IVORY, UiHoverTracker,
        UiInput, draw_hairline_rect, draw_radial_glow, draw_rpg_panel, draw_scrim, draw_vgrad_rect,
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

const NAV_ITEMS: [(&str, &str, f32); 9] = [
    ("Lobby", "大厅", 34.),
    ("Hero", "角色", 34.),
    ("Armory", "武器图鉴", 51.),
    ("Workshop", "配置商店", 55.),
    ("Maps", "地图存档", 49.),
    ("Stats", "战绩", 36.),
    ("?", "?", 21.),
    ("Options", "设置", 46.),
    ("×", "×", 22.),
];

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
    QuickHost(bool),
    QuickJoin(bool, String),
    OpenOnline,
    OpenLan,
    OpenEditor(Option<Setup>),
    StartTraining,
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
    pub anim: crate::hero::HeroAnimation,
    pub profile_name: String,
    pub status: [String; 2],
    pub selection: usize,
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
            anim: Default::default(),
            profile_name: String::new(),
            status: ["尚未发现房间".into(), "等待连接".into()],
            selection: 0,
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
        self.naming || self.multi && !self.character && self.stack.top() == Some(MenuPage::MainMenu)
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
            Some(MenuPage::Codex) => {
                let (sfx, back) = self.codex.draw_and_update(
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
                if back {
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
            draw_rectangle(0., 30., 480., 240., with_alpha(BLACK, 0.45 * (1. - open_t)));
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
        language: Language,
        open_t: f32,
        sfx_queue: &mut Vec<UiSfx>,
    ) -> MenuCommand {
        let tr = |en, zh| language.text(en, zh);
        let expanded = self.stack.top() == Some(MenuPage::Solo);
        let network = self.stack.top() == Some(MenuPage::Multiplayer);
        self.hover_mode = None;
        if network {
            self.multi = true;
        }
        let center = |r: Rect, t: &str, c: Color, a: f32| {
            let a = a.min((r.w - 4.) / width(t, 1.).max(1.));
            label_shadow(
                t,
                r.center().x - width(t, a) * 0.5,
                r.center().y - height(t, a) * 0.5,
                a,
                c,
            );
        };
        let mut btn = |x, y, w, h, title: &str, active: bool, id: u64| {
            let r = Rect::new(x, y, w, h);
            let over = r.contains(pointer);
            let hvr = self.hover.hover_t(id, over);
            let c = if active {
                GOLD
            } else if over {
                AQUA
            } else {
                IVORY
            };
            if id == 99 {
                draw_vgrad_rect(
                    r,
                    widgets::lerp_color(color_u8!(255, 212, 124, 255), IVORY, hvr),
                    color_u8!(220, 145, 53, 255),
                );
            } else {
                draw_rectangle(
                    x,
                    y,
                    w,
                    h,
                    widgets::lerp_color(color_u8!(9, 21, 31, 231), color_u8!(29, 65, 73, 250), hvr),
                );
            }
            draw_hairline_rect(r, if active || over { c } else { widgets::HAIRLINE });
            if active {
                draw_rectangle(x, y + h - 1., w, 1., c);
            }
            if over && is_mouse_button_down(MouseButton::Left) {
                draw_rectangle(x, y, w, h, with_alpha(BLACK, 0.2));
            }
            center(
                r,
                title,
                if id == 99 { BLACK } else { c },
                if id == 99 { 1.15 } else { 0.72 },
            );
            let hit = over && click && open_t > 0.3;
            if hit {
                sfx_queue.push(UiSfx::Click);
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
            label_shadow(tr("CALL SIGN", "玩家昵称"), 298., 47., 0.68, AQUA);
            label_shadow(
                tr("APPEARANCE   /   05", "出战形象   /   05"),
                298.,
                92.,
                0.68,
                AQUA,
            );
            for (i, &skin) in crate::hero::HeroSkin::ALL.iter().enumerate() {
                let r = backdrop::portrait(i);
                let on = self.skin == skin;
                draw_hairline_rect(
                    r,
                    if on {
                        GOLD
                    } else if r.contains(pointer) {
                        AQUA
                    } else {
                        widgets::HAIRLINE
                    },
                );
                if on {
                    let x = r.right() - 9.;
                    draw_line(x, r.y + 4., x + 2., r.y + 6., 1., GOLD);
                    draw_line(x + 2., r.y + 6., x + 6., r.y + 2., 1., GOLD);
                }
                let name = [
                    tr("Maid", "原版女仆"),
                    tr("Neon", "霓虹"),
                    tr("Hydrogen", "氢"),
                    tr("Astra", "星芒"),
                    tr("Antlers", "鹿角"),
                ][i];
                center(
                    Rect::new(r.x + 29., r.y + 4., 49., 14.),
                    name,
                    if on { GOLD } else { IVORY },
                    0.67,
                );
                center(
                    Rect::new(r.x + 29., r.y + 18., 49., 13.),
                    ["DeepSeek", "Gemini", "Gemini", "GPT", "MiniMax"][i],
                    if on { IVORY } else { AQUA },
                    0.52,
                );
                if click && r.contains(pointer) {
                    self.skin = skin;
                }
            }
            center(
                Rect::new(298., 228., 164., 24.),
                &format!(
                    "{}  ·  {}",
                    tr("Active", "当前出战中"),
                    self.skin.label(language)
                ),
                GOLD,
                0.65,
            );
            for (i, name) in [tr("Idle", "待机"), tr("Run", "奔跑"), tr("Armed", "持枪")]
                .iter()
                .enumerate()
            {
                if btn(
                    86. + i as f32 * 52.,
                    237.,
                    50.,
                    20.,
                    name,
                    self.pose == i,
                    30 + i as u64,
                ) {
                    self.pose = i;
                }
            }
            if self.pose == 2 {
                let all = crate::weapon::WeaponKind::ALL;
                if btn(86., 213., 22., 19., "<", false, 41) {
                    self.weapon = (self.weapon + all.len() - 1) % all.len();
                }
                if btn(218., 213., 22., 19., ">", false, 42) {
                    self.weapon = (self.weapon + 1) % all.len();
                }
                btn(
                    109.,
                    213.,
                    108.,
                    19.,
                    WeaponProfiles::default().name(all[self.weapon], language),
                    false,
                    43,
                );
            }
            let caret = if self.naming && get_time() % 1. < 0.5 {
                "|"
            } else {
                ""
            };
            if btn(
                298.,
                61.,
                164.,
                23.,
                &format!("{}{caret}", self.nick),
                self.naming,
                4,
            ) {
                self.naming = true;
            } else if click {
                self.naming = false;
            }
            if self.naming {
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
        let count = crate::editor::combat::guards::total(&crate::profile::local());
        if btn(
            10.,
            34.,
            129.,
            17.,
            &format!(
                "{}  ·  {} {}",
                if matches!(self.profile_name.as_str(), "Valley" | "" | "Official") {
                    tr("Official", "官方配置")
                } else {
                    &self.profile_name
                },
                tr("Guards", "守卫"),
                count
            ),
            false,
            5,
        ) {
            return MenuCommand::Hub;
        }
        if (expanded || network) && esc_pressed {
            self.stack.pop();
            return MenuCommand::None;
        }
        if esc_pressed {
            self.stack.open_confirm(ConfirmAction::QuitGame)
        }
        if btn(13., 162., 63., 19., tr("Solo", "单人"), !self.multi, 11) {
            self.multi = false;
            if expanded || network {
                self.stack.pop();
            }
        }
        if btn(78., 162., 63., 19., tr("Online", "多人"), self.multi, 12) {
            self.multi = true;
            if expanded {
                self.stack.pop();
            }
        }
        if self.multi {
            let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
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
                    }
                }
            }
            while let Some(c) = get_char_pressed() {
                if !ctrl && c.is_ascii_alphanumeric() && self.code.len() < 4 {
                    self.code.push(c.to_ascii_uppercase());
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                self.code.pop();
            }
            let caret = if self.code.len() < 4 && (get_time() * 2.0) as u32 % 2 == 0 {
                "_"
            } else {
                ""
            };
            let code_disp = if self.code.is_empty() {
                format!("----{caret}")
            } else {
                format!("{}{caret}", self.code)
            };
            let join = btn(
                13.,
                139.,
                128.,
                20.,
                &format!("{}  {code_disp}  >", tr("Join", "房号加入")),
                self.code.len() == 4,
                18,
            );
            if (join || is_key_pressed(KeyCode::Enter)) && self.code.len() == 4 {
                return MenuCommand::QuickJoin(self.lan, std::mem::take(&mut self.code));
            }
            if btn(
                13.,
                183.,
                63.,
                18.,
                tr("Public", "公网服务器"),
                !self.lan,
                13,
            ) {
                self.lan = false
            }
            if btn(78., 183., 63., 18., tr("LAN", "局域网"), self.lan, 14) {
                self.lan = true
            }
            if btn(78., 205., 63., 36., tr("Browse", "房间列表"), false, 15) {
                return if self.lan {
                    MenuCommand::OpenLan
                } else {
                    MenuCommand::OpenOnline
                };
            }
            if btn(13., 205., 63., 36., tr("Create", "创建房间"), true, 99) {
                return MenuCommand::QuickHost(self.lan);
            }
        } else {
            let titles = [
                tr("Mist Valley", "雾汀河谷生存"),
                tr("Custom", "自定义对战"),
                tr("Training", "综合训练基地"),
            ];
            let selected = self.selection;
            let mut tile = |r: Rect, i: usize, id: u64| {
                let hit = btn(r.x, r.y, r.w, r.h, "", expanded && selected == i, id);
                if id != 16 && r.contains(pointer) {
                    draw_rectangle(r.x, r.y, 2., r.h, AQUA);
                }
                backdrop::picture(i, Rect::new(r.x + 4., r.center().y - 11., 39., 22.), 1.);
                center(
                    Rect::new(r.x + 45., r.y, r.w - 48., r.h - 9.),
                    titles[i],
                    IVORY,
                    0.7,
                );
                center(
                    Rect::new(r.x + 45., r.bottom() - 14., r.w - 48., 12.),
                    if id == 16 {
                        if expanded {
                            tr("Hide  v", "收起  v")
                        } else {
                            tr("Switch  ^", "切换  ^")
                        }
                    } else {
                        [
                            tr("Survival", "生存演练"),
                            tr("Editor", "战术编辑器"),
                            tr("Practice", "自由练习"),
                        ][i]
                    },
                    AQUA,
                    0.52,
                );
                hit
            };
            if expanded {
                for i in 0..3 {
                    let mut r = card(i);
                    let reveal = widgets::ease_out_cubic(open_t);
                    r.y += (3 - i) as f32 * 8. * (1. - reveal);
                    r.h -= 8. * (1. - reveal);
                    if r.contains(pointer) {
                        self.hover_mode = Some(i);
                    }
                    if tile(r, i, 50 + i as u64) {
                        self.selection = i;
                        self.stack.pop();
                    }
                }
            }
            if tile(Rect::new(13., 184., 128., 38.), self.selection, 16) {
                if expanded {
                    self.stack.pop();
                } else {
                    self.stack.push(MenuPage::Solo);
                }
            }
            if btn(13., 225., 128., 31., tr("PLAY", "开始游戏"), true, 99) {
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
            IVORY,
            0.67,
        );
        label_shadow(&crate::update::badge(), 348., 249., 0.5, GOLD);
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
        draw_scrim(0.68 * widgets::ease_out_cubic(open_t));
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
            ("RESUME GAME", "继续游戏", ButtonStyle::Primary, 0),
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
        let _ = (AQUA, BORDER_DIM, IVORY);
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
    let mut x = 114.;
    for (en, zh, w) in NAV_ITEMS {
        assert!(x + w <= 480.);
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
        x += w + 1.;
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
    Rect::new(13., 55. + i as f32 * 35., 128., 33.)
}
fn survey_image(i: usize) -> Image {
    use crate::editor::{board::CellKind::*, ruins::Ruin};
    let b = match i {
        0 => Ruin::Delta.board(),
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
                if i == 0 {
                    crate::view::valley::swatch(b.side(), t.x, t.y)
                } else {
                    match b.cell_kind(t) {
                        Floor => color_u8!(59, 82, 80, 255),
                        Void => BLACK,
                        WoodHigh | WoodLow => GOLD,
                        StoneLow => AQUA,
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
