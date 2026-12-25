use crate::localization::{Language, settings_dir};
use macroquad::prelude::{KeyCode, MouseButton, is_key_down, is_key_pressed, is_mouse_button_down, is_mouse_button_pressed};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResolutionPreset {
    #[default]
    R960x540,
    R1280x720,
    R1440x810,
    R1920x1080,
}

impl ResolutionPreset {
    pub const ALL: [Self; 4] = [
        Self::R960x540,
        Self::R1280x720,
        Self::R1440x810,
        Self::R1920x1080,
    ];

    pub const fn dimensions(self) -> (f32, f32) {
        match self {
            Self::R960x540 => (960.0, 540.0),
            Self::R1280x720 => (1280.0, 720.0),
            Self::R1440x810 => (1440.0, 810.0),
            Self::R1920x1080 => (1920.0, 1080.0),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::R960x540 => "960 x 540 (2x)",
            Self::R1280x720 => "1280 x 720",
            Self::R1440x810 => "1440 x 810 (3x)",
            Self::R1920x1080 => "1920 x 1080 (4x)",
        }
    }

    pub fn cycle(self, delta: isize) -> Self {
        let len = Self::ALL.len() as isize;
        let idx = Self::ALL.iter().position(|&p| p == self).unwrap_or(0) as isize;
        Self::ALL[(idx + delta).rem_euclid(len) as usize]
    }

    fn encode(self) -> &'static str {
        match self {
            Self::R960x540 => "960x540",
            Self::R1280x720 => "1280x720",
            Self::R1440x810 => "1440x810",
            Self::R1920x1080 => "1920x1080",
        }
    }

    fn decode(raw: &str) -> Option<Self> {
        match raw.trim() {
            "960x540" => Some(Self::R960x540),
            "1280x720" => Some(Self::R1280x720),
            "1440x810" => Some(Self::R1440x810),
            "1920x1080" => Some(Self::R1920x1080),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScaleMode {
    #[default]
    IntegerNearest,
    FitNearest,
    FitLinear,
}

impl ScaleMode {
    pub const ALL: [Self; 3] = [Self::IntegerNearest, Self::FitNearest, Self::FitLinear];

    pub fn label(self, language: Language) -> &'static str {
        match self {
            Self::IntegerNearest => language.text("PIXEL INTEGER", "整数倍锐利"),
            Self::FitNearest => language.text("FIT SHARP", "自适应锐利"),
            Self::FitLinear => language.text("FIT SMOOTH", "自适应平滑"),
        }
    }

    pub fn cycle(self, delta: isize) -> Self {
        let len = Self::ALL.len() as isize;
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0) as isize;
        Self::ALL[(idx + delta).rem_euclid(len) as usize]
    }

    fn encode(self) -> &'static str {
        match self {
            Self::IntegerNearest => "integer_nearest",
            Self::FitNearest => "fit_nearest",
            Self::FitLinear => "fit_linear",
        }
    }

    fn decode(raw: &str) -> Option<Self> {
        match raw.trim() {
            "integer_nearest" => Some(Self::IntegerNearest),
            "fit_nearest" => Some(Self::FitNearest),
            "fit_linear" => Some(Self::FitLinear),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum BindAction {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    Run,
    Jump,
    Dive,
    Attack,
    Aim,
    Reload,
    Interact,
    FireMode,
    Map,
    Slot1,
    Slot2,
    Slot3,
    Slot4,
    Inventory,
}

impl BindAction {
    pub const ALL: [Self; 18] = [
        Self::MoveUp,
        Self::MoveDown,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Run,
        Self::Jump,
        Self::Dive,
        Self::Attack,
        Self::Aim,
        Self::Reload,
        Self::Interact,
        Self::FireMode,
        Self::Map,
        Self::Slot1,
        Self::Slot2,
        Self::Slot3,
        Self::Slot4,
        Self::Inventory,
    ];

    pub fn label(self, language: Language) -> &'static str {
        match self {
            Self::MoveUp => language.text("MOVE UP", "向上移动"),
            Self::MoveDown => language.text("MOVE DOWN", "向下移动"),
            Self::MoveLeft => language.text("MOVE LEFT", "向左移动"),
            Self::MoveRight => language.text("MOVE RIGHT", "向右移动"),
            Self::Run => language.text("SPRINT", "奔跑"),
            Self::Dive => language.text("HOLD TO DIVE", "按住潜水"),
            Self::Jump => language.text("JUMP", "跳跃"),
            Self::Attack => language.text("FIRE / THROW", "开火 / 投掷"),
            Self::Aim => language.text("AIM / PULL PIN", "瞄准 / 蓄力 / 拔环"),
            Self::Reload => language.text("RELOAD", "换弹"),
            Self::Interact => language.text("INTERACT / LOOT", "互动 / 拾取"),
            Self::FireMode => language.text("FIRE MODE", "切换射击模式"),
            Self::Map => language.text("TOGGLE MAP", "开关地图"),
            Self::Slot1 => language.text("PRIMARY 1", "主武器 1"),
            Self::Slot2 => language.text("PRIMARY 2", "主武器 2"),
            Self::Slot3 => language.text("SIDEARM", "副武器 / 冷兵器"),
            Self::Slot4 => language.text("GRENADE SLOT", "手雷槽位"),
            Self::Inventory => language.text("BACKPACK / INV", "打开背包"),
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::MoveUp => "bind_up",
            Self::MoveDown => "bind_down",
            Self::MoveLeft => "bind_left",
            Self::MoveRight => "bind_right",
            Self::Run => "bind_run",
            Self::Jump => "bind_jump",
            Self::Dive => "bind_dive",
            Self::Attack => "bind_attack",
            Self::Aim => "bind_aim",
            Self::Reload => "bind_reload",
            Self::Interact => "bind_interact",
            Self::FireMode => "bind_mode",
            Self::Map => "bind_map",
            Self::Slot1 => "bind_slot_1",
            Self::Slot2 => "bind_slot_2",
            Self::Slot3 => "bind_slot_3",
            Self::Slot4 => "bind_slot_4",
            Self::Inventory => "bind_inventory",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputBind {
    Key(KeyCode),
    Mouse(MouseButton),
}

const KEY_TABLE: &[(&str, &str, KeyCode)] = &[
    ("W", "W", KeyCode::W),
    ("S", "S", KeyCode::S),
    ("A", "A", KeyCode::A),
    ("D", "D", KeyCode::D),
    ("Q", "Q", KeyCode::Q),
    ("E", "E", KeyCode::E),
    ("R", "R", KeyCode::R),
    ("T", "T", KeyCode::T),
    ("Y", "Y", KeyCode::Y),
    ("U", "U", KeyCode::U),
    ("I", "I", KeyCode::I),
    ("O", "O", KeyCode::O),
    ("P", "P", KeyCode::P),
    ("F", "F", KeyCode::F),
    ("G", "G", KeyCode::G),
    ("H", "H", KeyCode::H),
    ("J", "J", KeyCode::J),
    ("K", "K", KeyCode::K),
    ("L", "L", KeyCode::L),
    ("Z", "Z", KeyCode::Z),
    ("X", "X", KeyCode::X),
    ("C", "C", KeyCode::C),
    ("V", "V", KeyCode::V),
    ("B", "B", KeyCode::B),
    ("N", "N", KeyCode::N),
    ("M", "M", KeyCode::M),
    ("0", "0", KeyCode::Key0),
    ("1", "1", KeyCode::Key1),
    ("2", "2", KeyCode::Key2),
    ("3", "3", KeyCode::Key3),
    ("4", "4", KeyCode::Key4),
    ("5", "5", KeyCode::Key5),
    ("6", "6", KeyCode::Key6),
    ("7", "7", KeyCode::Key7),
    ("8", "8", KeyCode::Key8),
    ("9", "9", KeyCode::Key9),
    ("SPACE", "空格", KeyCode::Space),
    ("LSHIFT", "左Shift", KeyCode::LeftShift),
    ("RSHIFT", "右Shift", KeyCode::RightShift),
    ("LCTRL", "左Ctrl", KeyCode::LeftControl),
    ("RCTRL", "右Ctrl", KeyCode::RightControl),
    ("LALT", "左Alt", KeyCode::LeftAlt),
    ("RALT", "右Alt", KeyCode::RightAlt),
    ("TAB", "Tab", KeyCode::Tab),
    ("ENTER", "回车", KeyCode::Enter),
    ("UP", "上方向", KeyCode::Up),
    ("DOWN", "下方向", KeyCode::Down),
    ("LEFT", "左方向", KeyCode::Left),
    ("RIGHT", "右方向", KeyCode::Right),
    ("COMMA", ",", KeyCode::Comma),
    ("PERIOD", ".", KeyCode::Period),
    ("SLASH", "/", KeyCode::Slash),
    ("SEMICOLON", ";", KeyCode::Semicolon),
    ("APOSTROPHE", "'", KeyCode::Apostrophe),
    ("LBRACKET", "[", KeyCode::LeftBracket),
    ("RBRACKET", "]", KeyCode::RightBracket),
    ("MINUS", "-", KeyCode::Minus),
    ("EQUAL", "=", KeyCode::Equal),
    ("BACKSPACE", "退格", KeyCode::Backspace),
    ("CAPS", "大写锁定", KeyCode::CapsLock),
    ("F1", "F1", KeyCode::F1),
    ("F2", "F2", KeyCode::F2),
    ("F3", "F3", KeyCode::F3),
    ("F4", "F4", KeyCode::F4),
    ("F6", "F6", KeyCode::F6),
    ("F7", "F7", KeyCode::F7),
    ("F8", "F8", KeyCode::F8),
    ("F9", "F9", KeyCode::F9),
    ("F10", "F10", KeyCode::F10),
];

impl InputBind {
    pub fn is_down(self) -> bool {
        match self {
            Self::Key(k) => is_key_down(k),
            Self::Mouse(m) => is_mouse_button_down(m),
        }
    }

    pub fn is_pressed(self) -> bool {
        match self {
            Self::Key(k) => is_key_pressed(k),
            Self::Mouse(m) => is_mouse_button_pressed(m),
        }
    }

    pub fn is_mouse(self) -> bool {
        matches!(self, Self::Mouse(_))
    }

    pub fn label(self, language: Language) -> &'static str {
        match self {
            Self::Mouse(MouseButton::Left) => language.text("LMB", "鼠标左键"),
            Self::Mouse(MouseButton::Right) => language.text("RMB", "鼠标右键"),
            Self::Mouse(MouseButton::Middle) => language.text("MMB", "鼠标中键"),
            Self::Mouse(MouseButton::Unknown) => language.text("MOUSE?", "鼠标按键"),
            Self::Key(k) => KEY_TABLE
                .iter()
                .find(|entry| entry.2 == k)
                .map_or("KEY", |entry| language.text(entry.0, entry.1)),
        }
    }

    fn encode(self) -> &'static str {
        match self {
            Self::Mouse(MouseButton::Left) => "MouseLeft",
            Self::Mouse(MouseButton::Right) => "MouseRight",
            Self::Mouse(MouseButton::Middle) => "MouseMiddle",
            Self::Mouse(MouseButton::Unknown) => "MouseLeft",
            Self::Key(k) => KEY_TABLE
                .iter()
                .find(|entry| entry.2 == k)
                .map_or("W", |entry| entry.0),
        }
    }

    fn decode(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        match raw {
            "MouseLeft" => return Some(Self::Mouse(MouseButton::Left)),
            "MouseRight" => return Some(Self::Mouse(MouseButton::Right)),
            "MouseMiddle" => return Some(Self::Mouse(MouseButton::Middle)),
            _ => {}
        }
        KEY_TABLE
            .iter()
            .find(|entry| entry.0.eq_ignore_ascii_case(raw))
            .map(|entry| Self::Key(entry.2))
    }

    pub fn capture_pressed() -> Option<Self> {
        for &(_, _, key) in KEY_TABLE {
            if is_key_pressed(key) {
                return Some(Self::Key(key));
            }
        }
        for btn in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            if is_mouse_button_pressed(btn) {
                return Some(Self::Mouse(btn));
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyBindings([InputBind; BindAction::ALL.len()]);

impl Default for KeyBindings {
    fn default() -> Self {
        Self([
            InputBind::Key(KeyCode::W),
            InputBind::Key(KeyCode::S),
            InputBind::Key(KeyCode::A),
            InputBind::Key(KeyCode::D),
            InputBind::Key(KeyCode::LeftShift),
            InputBind::Key(KeyCode::Space),
            InputBind::Key(KeyCode::C),
            InputBind::Mouse(MouseButton::Left),
            InputBind::Mouse(MouseButton::Right),
            InputBind::Key(KeyCode::R),
            InputBind::Key(KeyCode::F),
            InputBind::Key(KeyCode::B),
            InputBind::Key(KeyCode::CapsLock),
            InputBind::Key(KeyCode::Key1),
            InputBind::Key(KeyCode::Key2),
            InputBind::Key(KeyCode::Key3),
            InputBind::Key(KeyCode::Key4),
            InputBind::Key(KeyCode::Tab),
        ])
    }
}

impl KeyBindings {
    pub fn get(self, action: BindAction) -> InputBind {
        self.0[action as usize]
    }

    pub fn is_down(self, action: BindAction) -> bool {
        self.get(action).is_down()
    }

    pub fn is_pressed(self, action: BindAction) -> bool {
        self.get(action).is_pressed()
    }

    /// Assigns `bind` to `action`. If another action held `bind`, swaps their bindings and returns it.
    pub fn set_with_swap(&mut self, action: BindAction, bind: InputBind) -> Option<BindAction> {
        let prev = self.0[action as usize];
        if prev == bind {
            return None;
        }
        let conflict = BindAction::ALL
            .into_iter()
            .find(|&other| other != action && self.0[other as usize] == bind);
        self.0[action as usize] = bind;
        if let Some(other) = conflict {
            self.0[other as usize] = prev;
        }
        conflict
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
    }
}

/// Fixed-capacity UTF-8 text wrapper so `AppSettings` remains `Copy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedText<const N: usize> {
    len: u8,
    buf: [u8; N],
}

impl<const N: usize> Default for FixedText<N> {
    fn default() -> Self {
        Self {
            len: 0,
            buf: [0; N],
        }
    }
}

impl<const N: usize> FixedText<N> {
    pub fn as_str(&self) -> &str {
        let n = usize::from(self.len).min(N);
        std::str::from_utf8(&self.buf[..n]).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn set(&mut self, value: &str) {
        self.buf = [0; N];
        let mut used = 0usize;
        for ch in value.chars() {
            if ch.is_control() {
                continue;
            }
            let clen = ch.len_utf8();
            if used + clen > N || used + clen > usize::from(u8::MAX) {
                break;
            }
            ch.encode_utf8(&mut self.buf[used..used + clen]);
            used += clen;
        }
        self.len = used as u8;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppSettings {
    pub master_volume: u8,
    pub sfx_volume: u8,
    pub muted: bool,
    pub fullscreen: bool,
    pub resolution: ResolutionPreset,
    pub scale_mode: ScaleMode,
    pub language: Language,
    pub camera_rotation: bool,
    pub action_queue: bool,
    pub nickname: FixedText<48>,
    pub hero_skin: u8,
    pub last_server_addr: FixedText<64>,
    pub seen_tips: u16,
    pub keybinds: KeyBindings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            master_volume: 100,
            sfx_volume: 100,
            muted: false,
            fullscreen: false,
            resolution: ResolutionPreset::R960x540,
            scale_mode: ScaleMode::IntegerNearest,
            language: Language::SimplifiedChinese,
            camera_rotation: true,
            action_queue: false,
            nickname: FixedText::default(),
            hero_skin: 0,
            last_server_addr: FixedText::default(),
            seen_tips: 0,
            keybinds: KeyBindings::default(),
        }
    }
}

impl AppSettings {
    fn config_path() -> PathBuf {
        settings_dir().join("settings-v1.cfg")
    }

    pub fn reset_audio(&mut self) {
        self.master_volume = 100;
        self.sfx_volume = 100;
        self.muted = false;
    }

    pub fn reset_display(&mut self) {
        self.fullscreen = false;
        self.resolution = ResolutionPreset::R960x540;
        self.scale_mode = ScaleMode::IntegerNearest;
    }

    pub fn reset_gameplay(&mut self) {
        self.camera_rotation = true;
        self.action_queue = false;
        self.seen_tips = 0;
    }

    pub fn reset_keybinds(&mut self) {
        self.keybinds.reset_defaults();
    }

    pub fn encode(&self) -> String {
        let mut out = format!(
            "master_volume = {}\nsfx_volume = {}\nmuted = {}\nfullscreen = {}\nresolution = {}\nscale_mode = {}\nlanguage = {}\ncamera_rotation = {}\n",
            self.master_volume.min(100),
            self.sfx_volume.min(100),
            self.muted,
            self.fullscreen,
            self.resolution.encode(),
            self.scale_mode.encode(),
            self.language.text("en", "zh-CN"),
            self.camera_rotation,
        );
        out.push_str(&format!("action_queue = {}\n", self.action_queue));
        out.push_str(&format!(
            "nickname = {}\nhero_skin = {}\nlast_server_addr = {}\nseen_tips = {}\n",
            self.nickname.as_str(),
            self.hero_skin,
            self.last_server_addr.as_str(),
            self.seen_tips
        ));
        out.push_str("map_toggle_v22=1\n");
        for action in BindAction::ALL {
            out.push_str(&format!(
                "{} = {}\n",
                action.key(),
                self.keybinds.get(action).encode()
            ));
        }
        out
    }

    pub fn decode_from_str(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            match k {
                "master_volume" => {
                    if let Ok(val) = v.parse::<u8>() {
                        settings.master_volume = val.min(100);
                    }
                }
                "sfx_volume" => {
                    if let Ok(val) = v.parse::<u8>() {
                        settings.sfx_volume = val.min(100);
                    }
                }
                "muted" => {
                    if let Ok(val) = v.parse::<bool>() {
                        settings.muted = val;
                    }
                }
                "fullscreen" => {
                    if let Ok(val) = v.parse::<bool>() {
                        settings.fullscreen = val;
                    }
                }
                "resolution" => {
                    if let Some(res) = ResolutionPreset::decode(v) {
                        settings.resolution = res;
                    }
                }
                "scale_mode" => {
                    if let Some(mode) = ScaleMode::decode(v) {
                        settings.scale_mode = mode;
                    }
                }
                "language" => {
                    settings.language = match v {
                        "en" => Language::English,
                        "zh-CN" => Language::SimplifiedChinese,
                        _ => settings.language,
                    };
                }
                "action_queue" => settings.action_queue = v.parse().unwrap_or(false),
                "nickname" => {
                    settings.nickname.set(v);
                }
                "hero_skin" => {
                    if let Ok(val) = v.parse::<u8>() {
                        settings.hero_skin = val;
                    }
                }
                "last_server_addr" => {
                    settings.last_server_addr.set(v);
                }
                "seen_tips" => {
                    if let Ok(val) = v.parse::<u16>() {
                        settings.seen_tips = val;
                    }
                }
                "camera_rotation" => {
                    if let Ok(val) = v.parse::<bool>() {
                        settings.camera_rotation = val;
                    }
                }
                _ => {
                    if let Some(action) = BindAction::ALL.into_iter().find(|a| a.key() == k)
                        && let Some(bind) = InputBind::decode(v)
                    {
                        settings.keybinds.0[action as usize] = bind;
                    }
                }
            }
        }
        if settings.keybinds.get(BindAction::Map)==InputBind::Key(KeyCode::M)
            && !settings.keybinds.0.contains(&InputBind::Key(KeyCode::CapsLock))
            && !text.contains("map_toggle_v22=") {
            settings.keybinds.set_with_swap(BindAction::Map,InputBind::Key(KeyCode::CapsLock));
        }
        settings
    }

    pub fn load() -> Self {
        if let Ok(raw) = fs::read_to_string(Self::config_path()) {
            return Self::decode_from_str(&raw);
        }
        let mut migrated = Self {
            language: Language::load(),
            ..Self::default()
        };
        if let Ok(vol) = fs::read_to_string(settings_dir().join("volume.cfg"))
            && let Ok(v) = vol.trim().parse::<u8>()
        {
            migrated.master_volume = v.min(100);
        }
        migrated
    }

    pub fn save(&self) -> io::Result<()> {
        let dir = settings_dir();
        fs::create_dir_all(&dir)?;
        let temp = dir.join(format!("settings-v1-{}.tmp", std::process::id()));
        fs::write(&temp, self.encode())?;
        fs::rename(temp, Self::config_path())?;
        let _ = self.language.save();
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CareerStats {
    pub matches_played: u32,
    pub skirmish_played: u32,
    pub training_visits: u32,
    pub total_kills: u32,
    pub total_deaths: u32,
    pub wins: u32,
    pub best_match_damage: u32,
    pub best_training_dps: f32,
}

impl CareerStats {
    fn stats_path() -> PathBuf {
        settings_dir().join("stats-v1.cfg")
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn encode(&self) -> String {
        format!(
            "matches_played = {}\nskirmish_played = {}\ntraining_visits = {}\ntotal_kills = {}\ntotal_deaths = {}\nwins = {}\nbest_match_damage = {}\nbest_training_dps = {:.1}\n",
            self.matches_played,
            self.skirmish_played,
            self.training_visits,
            self.total_kills,
            self.total_deaths,
            self.wins,
            self.best_match_damage,
            self.best_training_dps.max(0.0),
        )
    }

    pub fn decode_from_str(text: &str) -> Self {
        let mut stats = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            match k {
                "matches_played" => {
                    if let Ok(n) = v.parse() {
                        stats.matches_played = n;
                    }
                }
                "skirmish_played" => {
                    if let Ok(n) = v.parse() {
                        stats.skirmish_played = n;
                    }
                }
                "training_visits" => {
                    if let Ok(n) = v.parse() {
                        stats.training_visits = n;
                    }
                }
                "total_kills" => {
                    if let Ok(n) = v.parse() {
                        stats.total_kills = n;
                    }
                }
                "total_deaths" => {
                    if let Ok(n) = v.parse() {
                        stats.total_deaths = n;
                    }
                }
                "wins" => {
                    if let Ok(n) = v.parse() {
                        stats.wins = n;
                    }
                }
                "best_match_damage" => {
                    if let Ok(n) = v.parse() {
                        stats.best_match_damage = n;
                    }
                }
                "best_training_dps" => {
                    if let Ok(n) = v.parse::<f32>()
                        && n.is_finite()
                        && n >= 0.0
                    {
                        stats.best_training_dps = n;
                    }
                }
                _ => {}
            }
        }
        stats
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::stats_path())
            .map(|raw| Self::decode_from_str(&raw))
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let dir = settings_dir();
        fs::create_dir_all(&dir)?;
        let temp = dir.join(format!("stats-v1-{}.tmp", std::process::id()));
        fs::write(&temp, self.encode())?;
        fs::rename(temp, Self::stats_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_and_custom_map_keys() {
        let mut s = AppSettings::default();
        assert_eq!(
            s.keybinds.get(BindAction::Map),
            InputBind::Key(KeyCode::CapsLock)
        );
        assert_eq!(AppSettings::decode_from_str("bind_map = M").keybinds.get(BindAction::Map),InputBind::Key(KeyCode::CapsLock));
        for k in [KeyCode::M, KeyCode::K, KeyCode::CapsLock] {
            s.keybinds.set_with_swap(BindAction::Map, InputBind::Key(k));
            assert_eq!(
                AppSettings::decode_from_str(&s.encode())
                    .keybinds
                    .get(BindAction::Map),
                InputBind::Key(k)
            );
        }
    }
    #[test]
    fn settings_round_trip_and_corrupt_fallback() {
        let mut settings = AppSettings {
            master_volume: 72,
            sfx_volume: 64,
            muted: true,
            fullscreen: true,
            resolution: ResolutionPreset::R1440x810,
            scale_mode: ScaleMode::FitLinear,
            language: Language::English,
            camera_rotation: false,
            action_queue: true,
            hero_skin: 2,
            seen_tips: 0b1011,
            keybinds: KeyBindings::default(),
            ..AppSettings::default()
        };
        settings.nickname.set("LanternTester");
        settings.last_server_addr.set("47.108.134.79:7777");
        let swapped = settings
            .keybinds
            .set_with_swap(BindAction::Jump, InputBind::Key(KeyCode::F));
        assert_eq!(swapped, Some(BindAction::Interact));
        assert_eq!(settings.keybinds.get(BindAction::Jump), InputBind::Key(KeyCode::F));
        assert_eq!(
            settings.keybinds.get(BindAction::Interact),
            InputBind::Key(KeyCode::Space)
        );

        let encoded = settings.encode();
        let decoded = AppSettings::decode_from_str(&encoded);
        assert_eq!(decoded, settings);

        // Corrupt lines gracefully fall back to valid defaults without panicking.
        let damaged = AppSettings::decode_from_str("master_volume = invalid\nbadline\nresolution = nope\n");
        assert_eq!(damaged.master_volume, 100);
        assert_eq!(damaged.resolution, ResolutionPreset::R960x540);
        assert_eq!(
            damaged.keybinds.get(BindAction::Slot1),
            InputBind::Key(KeyCode::Key1)
        );
        assert_eq!(
            damaged.keybinds.get(BindAction::Slot2),
            InputBind::Key(KeyCode::Key2)
        );
    }

    #[test]
    fn career_stats_round_trip_and_corrupt_fallback() {
        let stats = CareerStats {
            matches_played: 14,
            skirmish_played: 11,
            training_visits: 6,
            total_kills: 89,
            total_deaths: 23,
            wins: 9,
            best_match_damage: 3420,
            best_training_dps: 145.6,
        };
        let decoded = CareerStats::decode_from_str(&stats.encode());
        assert_eq!(decoded.matches_played, 14);
        assert_eq!(decoded.skirmish_played, 11);
        assert_eq!(decoded.training_visits, 6);
        assert_eq!(decoded.total_kills, 89);
        assert_eq!(decoded.total_deaths, 23);
        assert_eq!(decoded.wins, 9);
        assert_eq!(decoded.best_match_damage, 3420);
        assert!((decoded.best_training_dps - 145.6).abs() < 0.15);

        let corrupt = CareerStats::decode_from_str("best_training_dps = NaN\nmatches_played = xyz\n");
        assert_eq!(corrupt, CareerStats::default());
    }
}
