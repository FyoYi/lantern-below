pub mod backdrop;
pub mod nav;
mod codex_stats;
pub mod config;
pub mod pages;
mod preview;
pub mod settings_page;
pub mod widgets;

use self::{
    config::{AppSettings, CareerStats},
    pages::{CodexState, DeploymentsState, GuideState, draw_and_update_stats},
    settings_page::SettingsState,
    widgets::{
        AQUA, BORDER_DIM, BORDER_GOLD, ButtonStyle, ConfirmModal, ConfirmResult, GOLD,
        IVORY, UiHoverTracker, UiInput, draw_accent_divider, draw_corner_ticks,
        draw_hairline_rect, draw_radial_glow, draw_rpg_panel, draw_scrim,
        draw_vgrad_rect, rpg_button, with_alpha,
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

const NAV_ITEMS:[(&str,&str,f32);9]=[
    ("Lobby","大厅",34.),("Hero","角色",34.),("Armory","武器图鉴",51.),
    ("Workshop","配置商店",55.),("Maps","地图存档",49.),("Stats","战绩",36.),
    ("?","?",21.),("Options","设置",46.),("×","×",22.),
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
    QuickJoin(bool,String),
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
 pub multi:bool,pub lan:bool,pub character:bool,pub pose:usize,pub skin:crate::hero::HeroSkin,pub nick:String,pub naming:bool,pub code:String,
 pub anim:crate::hero::HeroAnimation,pub profile_name:String,
    pub status: [String; 2],
    pub selection: usize,
    preview: Option<(usize, Texture2D)>,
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
            multi:false,lan:false,character:false,pose:0,skin:Default::default(),nick:String::new(),naming:false,code:String::new(),anim:Default::default(),profile_name:String::new(),
            status: ["尚未发现房间".into(), "等待连接".into()],
            selection: 0,
            preview: None,
            stack: MenuStack::default(),
            settings_state: SettingsState::default(),
            deployments: DeploymentsState::default(),
            codex: CodexState::default(),
            guide: GuideState::default(),
            hover: UiHoverTracker::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.stack.is_open()
    }

    pub fn editing_text(&self) -> bool {
        self.naming || self.multi && !self.character && self.stack.top()==Some(MenuPage::MainMenu)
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
        let page=self.stack.top();
        self.character=page==Some(MenuPage::Character);
        let chrome=self.stack.from_lobby()&&matches!(page,Some(MenuPage::MainMenu|MenuPage::Character|MenuPage::Codex|MenuPage::Settings|MenuPage::Deployments|MenuPage::Guide|MenuPage::Stats|MenuPage::Workshop));
        let inset=chrome&&!matches!(page,Some(MenuPage::MainMenu|MenuPage::Character|MenuPage::Workshop));
        let physical=ctx.pointer;
        if inset{ctx.pointer=nav::body(physical);}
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
            Some(MenuPage::Solo | MenuPage::Multiplayer) => {
                let solo = self.stack.top() == Some(MenuPage::Solo);
                draw_scrim(0.82);
                draw_rpg_panel(
                    Rect::new(13., 11., 454., 248.),
                    open_t,
                    Some(if solo {
                        settings.language.text("SOLO","单人游戏    /    SOLO")
                    } else {
                        settings.language.text("NETWORK","多人模式    /    NETWORK")
                    }),
                );
                let mut button = |r, title: &str, style, id| {
                    rpg_button(
                        r,
                        title,
                        style,
                        false,
                        ctx.pointer,
                        page_click,
                        &mut self.hover,
                        id,
                    )
                    .0
                };
                if page_esc
                    || button(
                        Rect::new(26., 224., 81., 21.),
                        settings.language.text("BACK","返回"),
                        ButtonStyle::Ghost,
                        807,
                    )
                {
                    self.stack.pop();
                } else if solo {
                    for (i, (title, tag)) in [
                        (settings.language.text("Mist Valley","雾汀河谷"), settings.language.text("01    SURVIVAL","01    生存演练")),
                        (settings.language.text("Custom","自定义对战"), settings.language.text("02    EDITOR","02    战术编辑器")),
                        (settings.language.text("Training","综合训练基地"), settings.language.text("03    PRACTICE","03    五区训练")),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = card(i);
                        let on = self.selection == i;
                        draw_vgrad_rect(
                            r,
                            if on {
                                color_u8!(82, 61, 37, 245)
                            } else {
                                color_u8!(31, 45, 57, 245)
                            },
                            color_u8!(12, 21, 31, 245),
                        );
                        draw_hairline_rect(r, if on { GOLD } else { BORDER_DIM });
                        label_shadow(tag, r.x + 10., r.y + 7., 0.58, if on { GOLD } else { AQUA });
                        label_shadow(title, r.x + 10., r.y + 23., 0.94, IVORY);
                        if r.contains(ctx.pointer) {
                            draw_corner_ticks(r, 5., IVORY);
                            if page_click {
                                self.selection = i;
                            }
                        }
                    }
                    let i = self.selection;
                    if self.preview.as_ref().is_none_or(|(n, _)| *n != i) {
                        self.preview = Some((i, survey(i)));
                    }
                    let zone = Rect::new(176., 47., 278., 159.);
                    draw_vgrad_rect(zone, color_u8!(24, 42, 47, 250), color_u8!(11, 20, 30, 252));
                    let tex = &self.preview.as_ref().unwrap().1;
                    draw_texture_ex(
                        tex,
                        181.,
                        51.,
                        WHITE,
                        DrawTextureParams {
                            dest_size: Some(vec2(151., 151.)),
                            ..Default::default()
                        },
                    );
                    draw_hairline_rect(zone, BORDER_GOLD);
                    draw_corner_ticks(zone, 4., GOLD);
                    let lines = [
                        [
                            settings.language.text("Mist Valley","雾汀河谷"),
                            "384 × 384",
                            settings.language.text("Blind pick 20s","20 秒盲选"),
                            settings.language.text("Scavenge","空手搜集"),
                            settings.language.text("Outer loot","外围富区"),
                            settings.language.text("Six phases","六阶段缩圈"),
                        ],
                        [
                            settings.language.text("Ash Kiln","灰烬窑"),
                            settings.language.text("Teams / Zones","团竞 · 占点"),
                            settings.language.text("Ruins","手工遗迹"),
                            settings.language.text("Eclipse Dock","蚀月坞"),
                            settings.language.text("User maps","自定义地图"),
                            settings.language.text("Presets","预设管理"),
                        ],
                        [
                            settings.language.text("Training","训练基地"),
                            settings.language.text("Armory","军械库"),
                            settings.language.text("Range","测伤靶场"),
                            settings.language.text("Acoustics","听声暗室"),
                            settings.language.text("Arena","模拟赛场"),
                            settings.language.text("Destruction","道具破坏区"),
                        ],
                    ][i];
                    for (j, t) in lines.iter().enumerate() {
                        label_shadow(
                            t,
                            345.,
                            60. + j as f32 * 23.,
                            if j == 0 { 0.9 } else { 0.72 },
                            if j == 0 { GOLD } else { IVORY },
                        );
                    }
                    if button(
                        Rect::new(305., 218., 149., 28.),
                        [settings.language.text("PLAY","开始游戏"), settings.language.text("OPEN EDITOR","进入编辑器"), settings.language.text("TRAIN","开始训练")][i],
                        ButtonStyle::Hero,
                        821,
                    ) {
                        command = match i {
                            0 => MenuCommand::Survival,
                            1 => MenuCommand::OpenEditor(None),
                            _ => MenuCommand::StartTraining,
                        };
                    }
                } else {
                    for i in 0..2 {
                        let x = 26. + i as f32 * 219.;
                        let r = Rect::new(x, 47., 209., 163.);
                        draw_vgrad_rect(
                            r,
                            if i == 0 {
                                color_u8!(26, 55, 64, 248)
                            } else {
                                color_u8!(60, 46, 37, 248)
                            },
                            color_u8!(12, 20, 32, 252),
                        );
                        draw_hairline_rect(r, BORDER_GOLD);
                        draw_corner_ticks(r, 4., GOLD);
                        label_shadow(
                            ["01   /   LAN", "02   /   ONLINE"][i],
                            x + 12.,
                            58.,
                            0.64,
                            AQUA,
                        );
                        label_shadow(["局域网开黑", "公网服务器"][i], x + 12., 76., 1.07, IVORY);
                        draw_accent_divider(x + 12., 101., 185., BORDER_GOLD);
                        label_shadow(
                            "团竞   ·   占点   ·   雾汀生存单排",
                            x + 12.,
                            110.,
                            0.64,
                            GOLD,
                        );
                        label_shadow(&self.status[i], x + 12., 137., 0.62, AQUA);
                        if button(
                            Rect::new(x + 10., 171., 90., 25.),
                            "快速建房",
                            ButtonStyle::Hero,
                            832 + i as u64,
                        ) {
                            command = MenuCommand::QuickHost(i == 0);
                        }
                        if button(
                            Rect::new(x + 108., 171., 90., 25.),
                            "房间列表",
                            ButtonStyle::Primary,
                            835 + i as u64,
                        ) {
                            command = if i == 0 {
                                MenuCommand::OpenLan
                            } else {
                                MenuCommand::OpenOnline
                            };
                        }
                    }
                    if button(
                        Rect::new(377., 224., 77., 21.),
                        "设置",
                        ButtonStyle::Ghost,
                        808,
                    ) {
                        self.stack.push(MenuPage::Settings);
                    }
                }
            }
            Some(MenuPage::Workshop)=>{if !has_confirm{command=MenuCommand::Hub;}},
            Some(MenuPage::MainMenu|MenuPage::Character) => {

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

        if inset{nav::end();ctx.pointer=physical;}
        if chrome && let Some(i)=nav::header(page.unwrap(),physical,settings.language,page_click && open_t>0.3 && self.settings_state.listening.is_none() && !self.stack.has_confirm()){
            command=self.go(i);
            sfx_queue.push(UiSfx::Click);
        }
        if matches!(command,MenuCommand::Hub)&&self.stack.from_lobby(){self.stack.navigate(MenuPage::Workshop);}
        self.character=self.stack.top()==Some(MenuPage::Character);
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
        let tr=|en,zh|language.text(en,zh);
        let mut btn=|x,y,w,h,title:&str,active:bool,id:u64|{
            let r=Rect::new(x,y,w,h);let over=r.contains(pointer);
            let c=if active{GOLD}else if over{AQUA}else{IVORY};
            draw_rectangle(x,y,w,h,if id==99{GOLD}else{color_u8!(9,18,28,222)});
            if active || over {draw_rectangle(x,y+h-1.5,w,1.5,c);}
            let a=((w-5.)/width(title,1.).max(1.)).min(if id==99{1.1}else{0.71});
            label_shadow(title,x+(w-width(title,a))*0.5,y+(h-height(title,a))*0.5,a,if id==99{BLACK}else{c});
            let hit=over && click && open_t>0.3;
            if hit{sfx_queue.push(UiSfx::Click);}hit
        };
        if self.character{
            if esc_pressed&&self.naming{self.naming=false;}else if btn(12.,32.,80.,20.,tr("< BACK","< 返回"),false,1)||esc_pressed{self.stack.pop();self.character=false;self.naming=false;}
            for (i,&skin) in crate::hero::HeroSkin::ALL.iter().enumerate(){
                if btn(42.,55.+i as f32*32.,105.,29.,skin.label(language),self.skin==skin,2)||(click&&Rect::new(9.,55.+i as f32*32.,33.,29.).contains(pointer)){self.skin=skin;}
            }
            for (i,name) in [tr("Idle","待机"),tr("Run","奔跑"),tr("Armed","持枪")].iter().enumerate(){
                if btn(179.+i as f32*51.,229.,49.,21.,name,self.pose==i,3){self.pose=i;}
            }
            label_shadow(tr("CALL SIGN","玩家昵称"),354.,127.,0.75,GOLD);
            if btn(351.,146.,116.,22.,&format!("{}  {}",self.nick,if self.naming{"_"}else{" /"}),self.naming,4){self.naming=!self.naming;}
            if self.naming{
                while let Some(c)=get_char_pressed(){if !c.is_control()&&self.nick.chars().count()<12{self.nick.push(c);}}
                if is_key_pressed(KeyCode::Backspace){self.nick.pop();}
                if is_key_pressed(KeyCode::Enter){self.naming=false;}
            }
            return MenuCommand::None
        }
        let count=crate::editor::combat::guards::total(&crate::profile::local());
        if btn(10.,34.,129.,17.,&format!("{}  ·  {} {}",self.profile_name,tr("Guards","守卫"),count),false,5){return MenuCommand::Hub}
        if esc_pressed{self.stack.open_confirm(ConfirmAction::QuitGame)}
        if btn(13.,162.,63.,19.,tr("Solo","单人"),!self.multi,11){self.multi=false;}
        if btn(78.,162.,63.,19.,tr("Online","多人"),self.multi,12){self.multi=true;}
        if self.multi{
            while let Some(c)=get_char_pressed(){if c.is_ascii_alphanumeric()&&self.code.len()<4{self.code.push(c.to_ascii_uppercase());}}
            if is_key_pressed(KeyCode::Backspace){self.code.pop();}
            let join=btn(13.,139.,128.,20.,&format!("{}    {}   >",tr("Join","房号加入"),if self.code.is_empty(){"----"}else{&self.code}),self.code.len()==4,18);
            if (join||is_key_pressed(KeyCode::Enter))&&self.code.len()==4{return MenuCommand::QuickJoin(self.lan,std::mem::take(&mut self.code))}
            if btn(13.,183.,63.,18.,tr("Public","公网服务器"),!self.lan,13){self.lan=false}
            if btn(78.,183.,63.,18.,"LAN",self.lan,14){self.lan=true}
            if btn(13.,203.,128.,20.,tr("Find room / Join","浏览房间 / 房号加入"),false,15){return if self.lan{MenuCommand::OpenLan}else{MenuCommand::OpenOnline}}
            if btn(13.,225.,128.,31.,tr("CREATE","创建房间"),true,99){return MenuCommand::QuickHost(self.lan)}
        }else{
            let title=[tr("Mist Valley","雾汀河谷生存"),tr("Custom","自定义对战"),tr("Training","综合训练基地")][self.selection];
            if btn(13.,184.,128.,38.,&format!("{}    >",title),false,16){self.stack.push(MenuPage::Solo);}
            if btn(13.,225.,128.,31.,tr("PLAY","开始游戏"),true,99){return [MenuCommand::Survival,MenuCommand::OpenEditor(None),MenuCommand::StartTraining].into_iter().nth(self.selection).unwrap()}
        }
        label_shadow(self.skin.label(language),220.,218.,0.72,IVORY);
        label_shadow(&crate::update::badge(),348.,249.,0.5,GOLD);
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
    let mut x=114.;
    for (en,zh,w) in NAV_ITEMS {
        assert!(x+w<=480.);
        for text in [en,zh]{
            assert!(text.chars().all(|c| font.lookup_glyph_index(c)!=0),"{text}");
            let natural=text.chars().map(|c|font.metrics(c,11.).advance_width).sum::<f32>();
            assert!(natural*0.60 < w-4.,"{text}");
        }
        x+=w+1.;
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
    Rect::new(26., 47. + i as f32 * 55., 138., 49.)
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
    assert_eq!((image.width, image.height), (384,384));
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
