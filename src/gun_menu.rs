use crate::arena::{HEIGHT, WIDTH};
use crate::attachments::{AttachmentKind, AttachmentSlot};
use crate::balance::{BalanceField, CombatBalance, combat_balance};
use crate::gun_settings::{Field, FireMode, Gun, GunSettings, Tuning};
use crate::localization::Language;
use crate::menu::widgets::{
    ACCENT_GOLD, ACCENT_GOLD_HI, ACCENT_GOLD_PRESS, BG_SCRIM, BORDER_ACTIVE, BORDER_SUBTLE,
    SEMANTIC_OK, SEMANTIC_DANGER, SEMANTIC_DANGER_BG, SEMANTIC_DANGER_HOVER, SURFACE_0, SURFACE_1, SURFACE_2,
    SURFACE_HOVER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, draw_flat_panel, with_alpha,
};
use crate::pixel_text::{height, label, width};
use crate::training::{TargetField, TargetSettings};
use crate::weapon::WeaponKind;
use crate::weapon_art::WeaponSprites;
use crate::weapon_settings::{
    CATEGORIES, MAX_ATTACK_SOUND, MAX_RELOAD_SOUND, MeleeField, Module,
    WeaponProfiles,
};
use macroquad::prelude::*;

const RESUME: Rect = Rect::new(158.0, 99.0, 164.0, 20.0);
const DEVELOPER: Rect = Rect::new(158.0, 125.0, 164.0, 20.0);
const LANGUAGE: Rect = Rect::new(158.0, 151.0, 164.0, 20.0);
const VOLUME: Rect = Rect::new(225., 231., 97., 14.);
const HOME: Rect = Rect::new(158., 203., 164., 20.);
const RESTART: Rect = Rect::new(158.0, 177.0, 164.0, 20.0);
const CHINESE: Rect = Rect::new(158.0, 110.0, 164.0, 20.0);
const ENGLISH: Rect = Rect::new(158.0, 136.0, 164.0, 20.0);
const LANGUAGE_BACK: Rect = Rect::new(158.0, 172.0, 164.0, 20.0);

// Shared full-screen 3-tab Developer Mode top bar (matches guard_editor.rs exactly)
const TOP_TAB_WEAPONS: Rect = Rect::new(8.0, 3.0, 67.0, 18.0);
const TOP_TAB_BALANCE: Rect = Rect::new(81.0, 3.0, 67.0, 18.0);

// 5-Region Developer Weapon Settings layout (full-screen panel below 0..24 top bar)
const DEV_SURFACE: Rect = Rect::new(4.0, 24.0, 472.0, 242.0);
const REGION1_RECT: Rect = Rect::new(22.0, 46.0, 436.0, 18.0);
const REGION2_RECT: Rect = Rect::new(22.0, 67.0, 56.0, 149.0);
const REGION3_RECT: Rect = Rect::new(82.0, 67.0, 66.0, 149.0);
const SYSTEM_GROUPS_RECT: Rect = Rect::new(22.0, 67.0, 124.0, 149.0);
const REGION4_NAME_RECT: Rect = Rect::new(192.0, 68.0, 263.0, 15.0);
const REGION4_VIEW: Rect = Rect::new(154.0, 86.0, 302.0, 116.0);
const PLOT: Rect = Rect::new(182.0, 94.0, 260.0, 68.0);

// Unified top-right Back button + Region 5 bottom action bar
const BACK: Rect = Rect::new(414.0, 3.0, 56.0, 18.0);
const RELOAD: Rect = Rect::new(22.0, 232.0, 52.0, 18.0);
const RULES: Rect = Rect::new(78.0, 232.0, 58.0, 18.0);
const WEAPON_DEFAULTS: Rect = Rect::new(166.0, 232.0, 96.0, 18.0);
const DEFAULTS: Rect = Rect::new(268.0, 232.0, 96.0, 18.0);
const APPLY: Rect = Rect::new(370.0, 232.0, 88.0, 18.0);

// Sub-header debug visualization toggles inside Developer Mode
const DEV_OPT_SOUND_WAVES: Rect = Rect::new(178.0, 29.0, 88.0, 15.0);
const DEV_OPT_CROSSHAIR_DIST: Rect = Rect::new(270.0, 29.0, 88.0, 15.0);
const DEV_OPT_NO_PLAYER_FOG: Rect = Rect::new(362.0, 29.0, 94.0, 15.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DevOverlayOptions {
    pub show_sound_waves: bool,
    pub show_crosshair_distance: bool,
    pub disable_player_fog: bool,
}

const BALLISTICS_FIELDS: [Field; 4] = [
    Field::Damage,
    Field::Pellets,
    Field::Speed,
    Field::Range,
];

const HANDLING_BASE_FIELDS: [Field; 12] = [
    Field::Capacity,
    Field::ReloadTime,
    Field::Weight,
    Field::AimTime,
    Field::AimLook,
    Field::MoveScale,
    Field::AdsMove,
    Field::ReloadMove,
    Field::AdsTurn,
    Field::Zoom,
    Field::DrawTime,
    Field::StowTime,
];

const HANDLING_SNIPER_FIELDS: [Field; 13] = [
    Field::Capacity,
    Field::ReloadTime,
    Field::RoundLoadTime,
    Field::Weight,
    Field::AimTime,
    Field::AimLook,
    Field::MoveScale,
    Field::AdsMove,
    Field::ReloadMove,
    Field::AdsTurn,
    Field::Zoom,
    Field::DrawTime,
    Field::StowTime,
];

const RECOIL_SPREAD_FIELDS: [Field; 25] = [
    Field::Recoil,
    Field::CameraShake,
    Field::Offset,
    Field::MuzzleSpread,
    Field::IdleMin,
    Field::IdleMax,
    Field::WalkMin,
    Field::WalkMax,
    Field::RunMin,
    Field::RunMax,
    Field::AimIdleMin,
    Field::AimIdleMax,
    Field::AimWalkMin,
    Field::AimWalkMax,
    Field::AirSpread,
    Field::Recovery,
    Field::RecoveryDelay,
    Field::Bloom,
    Field::Decay,
    Field::DecayDelay,
    Field::HipSpread,
    Field::AdsSpread,
    Field::Push,
    Field::Stability,
    Field::Flash,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum GunTab {
    Ballistics,
    Handling,
    Modes,
    RecoilSpread,
    Curve,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Ballistics,
    Handling,
    Modes,
    RecoilSpread,
    Curve,
    Melee(Module),
    Sound,
    Attachments,
}

impl Section {
    fn label(self, _weapon: WeaponKind, language: Language) -> &'static str {
        match self {
            Self::Ballistics => language.text("BALLISTICS", "弹道伤害"),
            Self::Handling => language.text("HANDLING", "装填机动"),
            Self::Modes => language.text("RATES", "模式射速"),
            Self::RecoilSpread => language.text("SPREAD", "后坐散布"),
            Self::Curve => language.text("CURVE", "伤害曲线"),
            Self::Melee(m) => m.label(language),
            Self::Sound => language.text("SOUND", "声噪设置"),
            Self::Attachments => language.text("MODS", "配件槽位"),
        }
    }

    fn as_gun_tab(self) -> Option<GunTab> {
        match self {
            Self::Ballistics => Some(GunTab::Ballistics),
            Self::Handling => Some(GunTab::Handling),
            Self::Modes => Some(GunTab::Modes),
            Self::RecoilSpread => Some(GunTab::RecoilSpread),
            Self::Curve => Some(GunTab::Curve),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollZone {
    Region1,
    Region2,
    Region3,
    Region4,
}

#[derive(Clone, Copy)]
struct DragScroll {
    zone: ScrollZone,
    start_pos: Vec2,
    start_scroll: f32,
    moved: bool,
}

enum Page {
    Closed,
    Pause,
    Developer,
    Language,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SystemTab {
    Basic,
    Sound,
    Armor,
    Throwables,
    ControlPoint,
    Shop,
}

impl SystemTab {
    const ALL: [Self; 6] = [
        Self::Basic,
        Self::Sound,
        Self::Armor,
        Self::Throwables,
        Self::ControlPoint,
        Self::Shop,
    ];

    fn label(self, language: Language) -> &'static str {
        match self {
            Self::Basic => language.text("BASIC", "基础设置"),
            Self::Sound => language.text("SOUND", "声音设置"),
            Self::Armor => language.text("ARMOR", "护甲设置"),
            Self::Throwables => language.text("GRENADES", "投掷物"),
            Self::ControlPoint => language.text("CONTROL PT", "占点规则"),
            Self::Shop => language.text("SHOP", "商城价格"),
        }
    }

    fn groups(self) -> &'static [SystemGroup] {
        use SystemGroup::*;
        match self {
            Self::Basic => &[Movement, Combat, AmmoBox, Mods, Targets],
            Self::Sound => &[Footsteps, WorldSfx],
            Self::Armor => &[ArmorBullet, ArmorMelee, ArmorThrow, ArmorDurability],
            Self::Throwables => &[Frag, Smoke, Incendiary],
            Self::ControlPoint => &[CpZones, CpEconomy],
            Self::Shop => &[ShopWeapons, ShopGear],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SystemGroup {
    #[cfg(test)]
    AmmoStart,
    AmmoBox,
    Mods,
    Targets,
    Movement,
    Combat,
    Footsteps,
    WorldSfx,
    ArmorBullet,
    ArmorMelee,
    ArmorThrow,
    ArmorDurability,
    Frag,
    Smoke,
    Incendiary,
    CpZones,
    CpEconomy,
    ShopWeapons,
    ShopGear,
}

impl SystemGroup {
    fn label(self, language: Language) -> &'static str {
        match self {
            #[cfg(test)]
            Self::AmmoStart => language.text("RESERVE", "初始备弹"),
            Self::AmmoBox => language.text("AMMO BOX", "补给弹量"),
            Self::Mods => language.text("ATTACHMENTS", "配件调参"),
            Self::Targets => language.text("TARGETS", "训练标靶"),
            Self::Movement => language.text("MOVEMENT", "移动跳跃"),
            Self::Combat => language.text("COMBAT", "战斗回复"),
            Self::Footsteps => language.text("MOVEMENT SND", "移动声噪"),
            Self::WorldSfx => language.text("WORLD SFX", "爆炸与空投"),
            Self::ArmorBullet => language.text("BULLET %", "枪械减伤%"),
            Self::ArmorMelee => language.text("MELEE %", "冷兵器减伤%"),
            Self::ArmorThrow => language.text("THROW %", "投掷减伤%"),
            Self::ArmorDurability => language.text("DURABILITY", "护甲耐久"),
            Self::Frag => language.text("FRAG", "破片手雷"),
            Self::Smoke => language.text("SMOKE", "烟雾弹"),
            Self::Incendiary => language.text("INCENDIARY", "燃烧弹"),
            Self::CpZones => language.text("ZONES", "区域积分"),
            Self::CpEconomy => language.text("ECONOMY", "金币经济"),
            Self::ShopWeapons => language.text("WEAPONS", "武器价格"),
            Self::ShopGear => language.text("GEAR & AMMO", "护甲投掷弹药"),
        }
    }

    fn fields(self) -> &'static [BalanceField] {
        use BalanceField::*;
        match self {
            #[cfg(test)]
            Self::AmmoStart => &[
                AmmoStart9,
                AmmoStart556,
                AmmoStart762,
                AmmoStartShell,
                AmmoStartBolt,
            ],
            Self::AmmoBox => &[AmmoBox9, AmmoBox556, AmmoBox762, AmmoBoxShell, AmmoBoxBolt],
            Self::Mods => &[],
            Self::Targets => &[],
            Self::Movement => &[
                WalkSpeed, RunSpeed, AimWalkScale, JumpSpeed, Gravity,
                AdsView, AdsTurn, AirScale, ReloadScale, Burden, Pack1, Pack2, Pack3,
            ],
            Self::Combat => &[
                MaxHp,
                SpawnInvuln,
                RespawnDelay,
                TdmWeaponLockLives,
                RegenDelay,
                BandageHp,
                BandageTime,
                KitTime,
                DrinkTime,
                DrinkDuration,
                DrinkRate,
                RegenRate,
                StreakGold,
                FriendlyThrow,
                FriendlyMelee,
                FriendlyBullet,
                RegenCap,
                HitMergeWindow,
            ],
            Self::Footsteps => &[
                SoundWalkStep,
                SoundRunStep,
                SoundJumpLand,
                SoundDetourPenalty,
                LossLow,
                LossTree,
                LossGlass,
                LossDoor,
                LossWood,
                LossStone,
                LossShell,
                SoundSpeed,
            ],
            Self::WorldSfx => &[
                SoundGrenadeBounce,
                SoundGrenade,
                SoundExplosion,
                SoundCrate,
            ],
            Self::ArmorBullet => &[ArmorBulletLv1, ArmorBulletLv2, ArmorBulletLv3],
            Self::ArmorMelee => &[ArmorMeleeLv1, ArmorMeleeLv2, ArmorMeleeLv3],
            Self::ArmorThrow => &[ArmorThrowLv1, ArmorThrowLv2, ArmorThrowLv3],
            Self::ArmorDurability => &[
                ArmorDurabilityLv1,
                ArmorDurabilityLv2,
                ArmorDurabilityLv3,
            ],
            Self::Frag => &[
                FragMaxDamage, FragMinDamage, FragRadius, FragFuse,
                FragWoodDamage, FragWoodRadius, StackLimit, MaxThrowRange, MinThrowRange, PinPullTime,
            ],
            Self::Smoke => &[SmokeRadius, SmokeDuration, SmokeFuse, SmokeBlindDuration],
            Self::Incendiary => &[
                FireDps,
                BurnDps,
                FireDuration,
                BurnDuration,
                FireSpreadRadius,
                FireTickInterval,
                FireMaxPatches,
                FireStepDelay,
            ],
            Self::CpZones => &[
                CpTargetScore,
                CpScoreRate,
                CpZoneDuration,
                CpZoneRadius,
            ],
            Self::CpEconomy => &[CpStartGold, CpKillGold, CpZoneGoldRate],
            Self::ShopWeapons => &[
                ShopPricePistol,
                ShopPriceDagger,
                ShopPriceSpear,
                ShopPriceSmg,
                ShopPriceShotgun,
                ShopPriceCrossbow,
                ShopPriceCarbine,
                ShopPriceSniper,
            ],
            Self::ShopGear => &[
                ShopPriceArmorLv1,
                ShopPriceArmorLv2,
                ShopPriceArmorLv3,
                ShopPriceFrag,
                ShopPriceSmoke,
                ShopPriceIncendiary,
                ShopPriceAmmo,
            ],
        }
    }
}

pub enum Event {
    Guards(Vec<crate::editor::combat::guards::Post>),CloseGuards,
    None,
    Changed,
    Restart,
    Home,
    SetVolume(u8),
    Apply(Tuning, WeaponProfiles, CombatBalance, TargetSettings),
    ApplyTargets(TargetSettings),
    Rules,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Setting {
    Part(usize),
    Gun(Field),
    Rate(FireMode),
    Melee(MeleeField),
    AttackSound,
    ReloadSound,
    Name,
    Target(TargetField),
    Balance(BalanceField),
}

impl Setting {
    fn label(self, language: Language) -> &'static str {
        match self {
            Self::Rate(m) => match m {
                FireMode::Auto => language.text("AUTO R/S", "自动发/秒"),
                FireMode::Burst => language.text("BURST AVG R/S", "连发均发/秒"),
                FireMode::Single => language.text("SINGLE R/S", "单发发/秒"),
            },
            Self::Gun(field) => field.label(language),
            Self::Melee(field) => field.label(language),
            Self::Part(i) => {
                let (_, en, zh, ..) = crate::attachments::FIELDS[i];
                language.text(en, zh)
            }
            Self::AttackSound => language.text("ATK SOUND", "攻击声距px"),
            Self::ReloadSound => language.text("RLD SOUND", "换弹声距px"),
            Self::Name => language.text("NAME", "武器名称"),
            Self::Target(field) => field.label(language),
            Self::Balance(field) => field.label(language),
        }
    }

    fn step(self) -> f32 {
        match self {
            Self::Rate(_) => 0.1,
            Self::Gun(field) => field.limits().2,
            Self::Melee(field) => field.limits().2,
            Self::Part(22) => 0.01,
            Self::Part(_) => 1.,
            Self::AttackSound => 25.0,
            Self::ReloadSound => 20.0,
            Self::Name => unreachable!("text field"),
            Self::Target(field) => field.limits().2,
            Self::Balance(field) => field.limits().2,
        }
    }
}

struct Edit {
    field: Setting,
    input: String,
    replace: bool,
}

pub struct Menu {
    pub guards: Option<crate::guard_editor::Draft>,
    guard_tab_active: bool,
    page: Page,
    category: usize,
    weapon: WeaponKind,
    section: Section,
    scroll_cat: f32,
    scroll_weapons: f32,
    scroll_sections: f32,
    scroll_detail: f32,
    drag_scroll: Option<DragScroll>,
    dragged: Option<usize>,
    profiles: WeaponProfiles,
    choosing: Option<(AttachmentSlot, u16)>,
    property: AttachmentKind,
    parts: crate::attachments::AttachmentProfiles,
    pub parts_dirty: bool,
    part_drag: Option<(usize, f32, f32)>,
    draft: Tuning,
    balance_draft: CombatBalance,
    system_group: SystemGroup,
    target_draft: TargetSettings,
    from_console: bool,
    pub allow_rules: bool,
    edit: Option<Edit>,
    notice: &'static str,
    language: Language,
    language_save_failed: bool,
    overlay: DevOverlayOptions,
}

impl Menu {
    pub fn new(tuning: Tuning, language: Language) -> Self {
        Self {
            page: Page::Closed,
            guards: None,
            guard_tab_active: false,
            category: 0,
            weapon: WeaponKind::Carbine,
            section: Section::Ballistics,
            scroll_cat: 0.0,
            scroll_weapons: 0.0,
            scroll_sections: 0.0,
            scroll_detail: 0.0,
            drag_scroll: None,
            dragged: None,
            profiles: WeaponProfiles::default(),
            choosing: None,
            parts: crate::attachments::AttachmentProfiles::local(),
            parts_dirty: false,
            part_drag: None,
            property: AttachmentKind::MuzzleBrake,
            draft: tuning,
            balance_draft: combat_balance(),
            system_group: SystemGroup::Movement,
            target_draft: TargetSettings::default(),
            from_console: false,
            allow_rules: false,
            edit: None,
            notice: "",
            language,
            language_save_failed: false,
            overlay: DevOverlayOptions::default(),
        }
    }

    pub const fn overlay_options(&self) -> DevOverlayOptions {
        self.overlay
    }

    pub fn open(&self) -> bool {
        !matches!(self.page, Page::Closed)
    }

    pub fn developer(&self) -> bool {
        matches!(self.page, Page::Developer)
    }

    pub fn resume_draft(&mut self) {
        self.page = Page::Developer;
    }
    pub fn close(&mut self) {
        self.guards = None;
        self.guard_tab_active = false;
        self.choosing = None;
        self.dragged = None;
        self.drag_scroll = None;
        self.edit = None;
        self.from_console = false;
        self.page = Page::Closed;
    }

    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    pub fn open_developer(&mut self, tuning: Tuning, profiles: &WeaponProfiles, targets: TargetSettings) {
        self.target_draft = targets;
        self.draft = tuning;
        self.profiles = profiles.clone();
        self.parts = crate::attachments::AttachmentProfiles::local();
        self.balance_draft = combat_balance();
        self.from_console = false;
        self.edit = None;
        self.notice = "";
        self.drag_scroll = None;
        self.ensure_valid_section();
        self.page = Page::Developer;
    }

    fn system_tab(&self) -> Option<SystemTab> {
        self.category
            .checked_sub(CATEGORIES.len())
            .and_then(|idx| SystemTab::ALL.get(idx).copied())
    }

    fn total_categories() -> usize {
        CATEGORIES.len() + SystemTab::ALL.len()
    }

    pub fn open_targets(&mut self, settings: TargetSettings) {
        self.page = Page::Developer;
        self.target_draft = settings;
        self.from_console = true;
        self.drag_scroll = None;
        self.notice = "";
    }

    fn back_from_settings(&mut self) {
        self.dragged = None;
        self.drag_scroll = None;
        self.close();
    }

    fn gun(&self) -> Option<Gun> {
        match self.weapon {
            WeaponKind::Carbine => Some(Gun::Carbine),
            WeaponKind::Shotgun => Some(Gun::Shotgun),
            WeaponKind::Crossbow => Some(Gun::Crossbow),
            kind => kind.asset_index().map(Gun::Catalog),
        }
    }

    fn sections(&self) -> Vec<Section> {
        if self.gun().is_some() {
            vec![
                Section::Ballistics,
                Section::Handling,
                Section::Modes,
                Section::RecoilSpread,
                Section::Curve,
                Section::Sound,
                Section::Attachments,
            ]
        } else {
            let mut list: Vec<Section> = self
                .melee_modules()
                .iter()
                .copied()
                .map(Section::Melee)
                .collect();
            list.push(Section::Sound);
            list
        }
    }

    fn ensure_valid_section(&mut self) {
        let valid = self.sections();
        if !valid.contains(&self.section) {
            self.section = valid[0];
        }
    }

    fn melee_modules(&self) -> &'static [Module] {
        if self.weapon == WeaponKind::Spear {
            &Module::ALL
        } else if self.weapon == WeaponKind::Saber {
            &Module::ALL[..1]
        } else {
            &Module::ALL[..2]
        }
    }

    fn ammo_fields(&self) -> Option<[BalanceField; 2]> {
        Some(match self.weapon {
            WeaponKind::Carbine => [
                BalanceField::CarbineStartingAmmo,
                BalanceField::CarbineCaliber,
            ],
            WeaponKind::Shotgun => [
                BalanceField::ShotgunStartingAmmo,
                BalanceField::ShotgunCaliber,
            ],
            WeaponKind::Crossbow => [
                BalanceField::CrossbowStartingAmmo,
                BalanceField::CrossbowCaliber,
            ],
            WeaponKind::Pistol => [
                BalanceField::PistolStartingAmmo,
                BalanceField::PistolCaliber,
            ],
            WeaponKind::Rifle => [BalanceField::RifleStartingAmmo, BalanceField::RifleCaliber],
            WeaponKind::Catalog2 => [
                BalanceField::Catalog2StartingAmmo,
                BalanceField::Catalog2Caliber,
            ],
            WeaponKind::Frost => [
                BalanceField::FrostStartingAmmo,
                BalanceField::FrostCaliber,
            ],
            _ => return None,
        })
    }
    fn mods(&self) -> bool {
        !self.from_console && self.system_tab().is_some() && self.system_group == SystemGroup::Mods
    }

    fn mod_cell(a: AttachmentKind) -> Rect {
        let i = AttachmentKind::category(a.slot())
            .position(|v| v == a)
            .unwrap();
        Rect::new(
            171. + i as f32 * 30.,
            87. + a.slot().display_index() as f32 * 19.,
            29.,
            18.,
        )
    }

    fn detail_fields(&self) -> Vec<Setting> {
        if self.mods(){return (0..crate::attachments::FIELDS.len()).map(Setting::Part).collect()}
        if self.from_console || (self.system_tab().is_some() && self.system_group == SystemGroup::Targets) {
            return TargetField::ALL.into_iter().map(Setting::Target).collect();
        }
        if self.system_tab().is_some() {
            return self
                .system_group
                .fields()
                .iter()
                .copied()
                .map(Setting::Balance)
                .collect();
        }
        match self.section {
            Section::Sound => vec![Setting::AttackSound, Setting::ReloadSound],
            Section::Attachments | Section::Curve => Vec::new(),
            Section::Ballistics => BALLISTICS_FIELDS.into_iter().map(Setting::Gun).collect(),
            Section::Handling => {
                let Some(gun) = self.gun() else {
                    return Vec::new();
                };
                let pair = self.ammo_fields();
                pair.into_iter()
                    .flatten()
                    .map(Setting::Balance)
                    .chain(handling_fields(gun).iter().copied().map(Setting::Gun))
                    .collect()
            }
            Section::RecoilSpread => RECOIL_SPREAD_FIELDS.into_iter().map(Setting::Gun).collect(),
            Section::Modes => {
                let Some(gun) = self.gun() else {
                    return Vec::new();
                };
                let settings = self.gun_settings(gun);
                let mut out = Vec::new();
                for mode in FireMode::ALL
                    .into_iter()
                    .filter(|mode| mode.supported(gun) && settings.mode_enabled(*mode))
                {
                    out.push(Setting::Rate(mode));
                    match mode {
                        FireMode::Burst => {
                            out.push(Setting::Gun(Field::BurstSpacing));
                            out.push(Setting::Gun(Field::BurstInterval));
                        }
                        _ => out.push(Setting::Gun(mode.interval_field())),
                    }
                }
                out
            }
            Section::Melee(module) => {
                if self.profiles.melee(self.weapon).enabled(module) {
                    module
                        .fields()
                        .iter()
                        .copied()
                        .map(Setting::Melee)
                        .chain(
                            (self.weapon == WeaponKind::Saber)
                                .then_some(Setting::Balance(BalanceField::SlashCooldown)),
                        )
                        .chain(
                            (self.weapon == WeaponKind::Saber)
                                .then_some(Setting::Balance(BalanceField::SlashArcDeg)),
                        )
                        .collect()
                } else {
                    Vec::new()
                }
            }
        }
    }

    fn max_cat_scroll(&self) -> f32 {
        let total = Self::total_categories() as f32 * 73.0 - 3.0;
        (total - REGION1_RECT.w).max(0.0)
    }

    fn max_weapon_scroll(&self) -> f32 {
        if self.system_tab().is_some() {
            return 0.0;
        }
        let count = CATEGORIES[self.category].2.len();
        let total = if count == 0 {
            0.0
        } else {
            count as f32 * 25.0 - 2.0
        };
        (total - REGION2_RECT.h).max(0.0)
    }

    fn max_section_scroll(&self) -> f32 {
        if let Some(tab) = self.system_tab() {
            let count = tab.groups().len();
            let total = if count == 0 {
                0.0
            } else {
                count as f32 * 25.0 - 3.0
            };
            return (total - SYSTEM_GROUPS_RECT.h).max(0.0);
        }
        let count = self.sections().len();
        let total = if count == 0 {
            0.0
        } else {
            count as f32 * 21.0 - 3.0
        };
        (total - REGION3_RECT.h).max(0.0)
    }

    fn max_detail_scroll(&self) -> f32 {
        if self.from_console {
            return 0.0;
        }
        let len = self.detail_fields().len();
        if self.system_tab().is_some() {
            let content_h = 4.0 + len as f32 * 20.0 + 4.0;
            return (content_h - REGION4_VIEW.h).max(0.0);
        }
        let content_h = match self.section {
            Section::Modes => {
                if len == 0 {
                    54.0
                } else {
                    34.0 + len as f32 * 20.0
                }
            }
            Section::Sound => 82.0,
            Section::Attachments | Section::Curve => 112.0,
            _ => 4.0 + len.div_ceil(2) as f32 * 19.0 + 2.0,
        };
        (content_h - REGION4_VIEW.h).max(0.0)
    }

    fn clamp_scrolls(&mut self) {
        self.scroll_cat = self.scroll_cat.clamp(0.0, self.max_cat_scroll());
        self.scroll_weapons = self.scroll_weapons.clamp(0.0, self.max_weapon_scroll());
        self.scroll_sections = self.scroll_sections.clamp(0.0, self.max_section_scroll());
        self.scroll_detail = self.scroll_detail.clamp(0.0, self.max_detail_scroll());
    }

    fn gun_settings(&self, gun: Gun) -> GunSettings {
        match gun {
            Gun::Catalog(i) => self.draft.catalog[i],
            Gun::Carbine => self.draft.carbine,
            Gun::Shotgun => self.draft.shotgun,
            Gun::Crossbow => self.draft.crossbow,
        }
    }

    fn detail_controls(&self, index: usize, field: Setting) -> (Rect, Rect, Rect, Vec2) {
        if self.from_console {
            let x = 28.0;
            let y = 85.0 + index as f32 * 18.0;
            return (
                Rect::new(x + 83.0, y, 16.0, 16.0),
                Rect::new(x + 101.0, y, 44.0, 16.0),
                Rect::new(x + 147.0, y, 16.0, 16.0),
                vec2(x, y),
            );
        }
        if let Setting::Part(_) = field {
            let y = REGION4_VIEW.y + 4. + index as f32 * 20. - self.scroll_detail;
            return (
                Rect::new(375., y, 15., 16.),
                Rect::new(391., y, 43., 16.),
                Rect::new(435., y, 15., 16.),
                vec2(294., y),
            );
        }
        if self.system_tab().is_some() && matches!(field, Setting::Balance(_) | Setting::Target(_))
        {
            let y = REGION4_VIEW.y + 4.0 + index as f32 * 20.0 - self.scroll_detail;
            return (
                Rect::new(288.0, y, 16.0, 16.0),
                Rect::new(306.0, y, 56.0, 16.0),
                Rect::new(364.0, y, 16.0, 16.0),
                vec2(158.0, y),
            );
        }
        if matches!(self.section, Section::Sound) {
            let y = REGION4_VIEW.y + 6.0 + index as f32 * 40.0 - self.scroll_detail;
            return (
                Rect::new(244.0, y, 16.0, 16.0),
                Rect::new(262.0, y, 52.0, 16.0),
                Rect::new(316.0, y, 16.0, 16.0),
                vec2(158.0, y),
            );
        }
        if matches!(self.section, Section::Modes) {
            let y_base = REGION4_VIEW.y + 34.0 - self.scroll_detail;
            let y = y_base + index as f32 * 20.0;
            let _ = field;
            return (
                Rect::new(280.0, y, 16.0, 15.0),
                Rect::new(298.0, y, 54.0, 15.0),
                Rect::new(354.0, y, 16.0, 15.0),
                vec2(158.0, y),
            );
        }
        // Two compact columns inside REGION4_VIEW (x = 156..452)
        let col = index % 2;
        let row = index / 2;
        let x = 156.0 + col as f32 * 150.0;
        let y = REGION4_VIEW.y + 4.0 + row as f32 * 19.0 - self.scroll_detail;
        (
            Rect::new(x + 71.0, y, 14.0, 15.0),
            Rect::new(x + 86.0, y, 42.0, 15.0),
            Rect::new(x + 129.0, y, 14.0, 15.0),
            vec2(x, y),
        )
    }

    fn value(&self, setting: Setting) -> f32 {
        match setting {
            Setting::Rate(m) => self.gun_settings(self.gun().unwrap()).rate(m),
            Setting::Gun(field) => match self.gun().expect("firearm field") {
                Gun::Carbine => self.draft.carbine[field],
                Gun::Shotgun => self.draft.shotgun[field],
                Gun::Crossbow => self.draft.crossbow[field],
                Gun::Catalog(i) => self.draft.catalog[i][field],
            },
            Setting::Melee(field) => self.profiles.melee(self.weapon).value(field),
            Setting::Part(i) => self.parts.0[self.property.index()].0[i],
            Setting::AttackSound => self.profiles.attack_sound(self.weapon),
            Setting::ReloadSound => self.profiles.reload_sound(self.weapon),
            Setting::Target(field) => self.target_draft.get(field),
            Setting::Balance(field) => field.get(&self.balance_draft),
            Setting::Name => unreachable!("text field"),
        }
    }

    fn set_value(&mut self, setting: Setting, value: f32) {
        match setting {
            Setting::Rate(m) => self.draft.gun_mut(self.gun().unwrap()).set_rate(m, value),
            Setting::Gun(field) => {
                let gun = self.gun().expect("firearm field");
                self.draft.gun_mut(gun).set(field, value);
            }
            Setting::Melee(field) => self.profiles.melee_mut(self.weapon).set(field, value),
            Setting::Part(i) => {
                let (_, _, _, lo, hi, _) = crate::attachments::FIELDS[i];
                if value.is_finite() {
                    self.parts.0[self.property.index()].0[i] = value.clamp(lo, hi);
                    self.parts_dirty = true;
                }
            }
            Setting::AttackSound => self.profiles.set_attack_sound(self.weapon, value),
            Setting::ReloadSound => self.profiles.set_reload_sound(self.weapon, value),
            Setting::Target(field) => self.target_draft.set(field, value),
            Setting::Balance(field) => field.set(&mut self.balance_draft, value),
            Setting::Name => unreachable!("text field"),
        }
    }

    pub fn publish_parts(&mut self) -> bool {
        self.parts_dirty = false;
        self.parts.activate();
        crate::profile::atomic(
            &crate::balance::config_root().join("attachments.json"),
            self.parts.json().to_pretty_string().as_bytes(),
        )
        .is_ok()
    }

    pub fn editing_name(&self) -> bool {
        (self.guard_tab_active && self.guards.as_ref().is_some_and(|d| d.renaming.is_some()))
            || self
                .edit
                .as_ref()
                .is_some_and(|edit| edit.field == Setting::Name)
    }

    pub fn report_saved(&mut self, saved: bool) {
        self.notice = if saved {
            self.language.text("APPLIED AND SAVED", "已保存，出生配置下次部署生效")
        } else {
            self.language
                .text("APPLIED / SAVE FAILED", "已应用，保存失败")
        };
    }

    fn finish_edit(&mut self) {
        if let Some(edit) = self.edit.take() {
            if edit.field == Setting::Name {
                if !edit.replace {
                    self.profiles.set_name(self.weapon, &edit.input);
                }
            } else if let Ok(value) = edit.input.parse() {
                self.set_value(edit.field, value);
            }
        }
    }

    pub fn update(
        &mut self,
        pointer: Vec2,
        tuning: Tuning,
        target_settings: TargetSettings,
        profiles: &WeaponProfiles,
    ) -> Event {
        if self.guard_tab_active && let Some(d) = &mut self.guards {
            if d.renaming.is_none()
                && is_mouse_button_pressed(MouseButton::Left)
                && (TOP_TAB_WEAPONS.contains(pointer) || TOP_TAB_BALANCE.contains(pointer))
            {
                // Keep self.guards draft alive when switching top tabs so unsaved edits aren't lost!
                self.guard_tab_active = false;
                if TOP_TAB_WEAPONS.contains(pointer) {
                    self.category = 0;
                    self.weapon = CATEGORIES[0].2[0];
                    self.ensure_valid_section();
                } else {
                    self.category = CATEGORIES.len();
                    self.system_group = SystemTab::ALL[0].groups()[0];
                }
                self.scroll_detail = 0.;
                self.scroll_sections = 0.;
                self.scroll_weapons = 0.;
                self.clamp_scrolls();
                return Event::Changed;
            }
            let ev = d.update(pointer);
            if matches!(ev, Event::CloseGuards) {
                self.close();
                return Event::Changed;
            }
            return ev;
        }
        if self.developer()
            && !self.from_console
            && is_mouse_button_pressed(MouseButton::Left)
        {
            if crate::guard_editor::TAB.contains(pointer) {
                if self.guards.is_none() {
                    let mut draft = crate::guard_editor::Draft::new();
                    draft.names = profiles.clone();
                    self.guards = Some(draft);
                } else if let Some(d) = &mut self.guards {
                    d.names = profiles.clone();
                }
                self.guard_tab_active = true;
                return Event::Changed;
            }
            if TOP_TAB_WEAPONS.contains(pointer) {
                if self.system_tab().is_some() {
                    self.category = 0;
                    self.weapon = CATEGORIES[0].2[0];
                    self.scroll_weapons = 0.0;
                    self.scroll_sections = 0.0;
                    self.scroll_detail = 0.0;
                    self.ensure_valid_section();
                    self.clamp_scrolls();
                    self.notice = "";
                    return Event::Changed;
                }
                return Event::None;
            }
            if TOP_TAB_BALANCE.contains(pointer) {
                if self.system_tab().is_none() {
                    self.category = CATEGORIES.len();
                    self.system_group = SystemTab::ALL[0].groups()[0];
                    self.scroll_weapons = 0.0;
                    self.scroll_sections = 0.0;
                    self.scroll_detail = 0.0;
                    self.clamp_scrolls();
                    self.notice = "";
                    return Event::Changed;
                }
                return Event::None;
            }
        }
        if !self.open() {
            return Event::None;
        }
        if is_key_pressed(KeyCode::Escape) {
            if self.choosing.take().is_some() {
                return Event::None;
            }
            if self.edit.take().is_some() {
                return Event::None;
            }
            self.back_from_settings();
            return Event::Changed;
        }
        let press = is_mouse_button_pressed(MouseButton::Left);
        if matches!(self.page, Page::Pause) && press {
            if VOLUME.contains(pointer) {
                let step = ((pointer.x - VOLUME.x) / (VOLUME.w - 1.) * 10.)
                    .round()
                    .clamp(0., 10.) as u8;
                return Event::SetVolume(step * 10);
            }
            if RESUME.contains(pointer) {
                self.close();
                return Event::Changed;
            }
            if DEVELOPER.contains(pointer) {
                self.draft = tuning;
                self.profiles = profiles.clone();
                self.parts = crate::attachments::AttachmentProfiles::local();
                self.balance_draft = combat_balance();
                self.target_draft = target_settings;
                self.notice = "";
                self.drag_scroll = None;
                self.ensure_valid_section();
                self.page = Page::Developer;
                return Event::Changed;
            }
            if LANGUAGE.contains(pointer) {
                self.page = Page::Language;
                return Event::Changed;
            }
            if HOME.contains(pointer) {
                self.close();
                return Event::Home;
            }
            if RESTART.contains(pointer) {
                self.close();
                return Event::Restart;
            }
        }
        if matches!(self.page, Page::Language) && press {
            if LANGUAGE_BACK.contains(pointer) {
                self.page = Page::Pause;
                return Event::Changed;
            }
            if CHINESE.contains(pointer) || ENGLISH.contains(pointer) {
                self.language = if CHINESE.contains(pointer) {
                    Language::SimplifiedChinese
                } else {
                    Language::English
                };
                self.language_save_failed = self.language.save().is_err();
                return Event::Changed;
            }
        }
        if !self.developer() {
            return Event::None;
        }

        // Mouse wheel scrolling for Regions 1..4
        if !self.from_console {
            let (wx, wy) = mouse_wheel();
            if wx.abs() > 0.01 || wy.abs() > 0.01 {
                let wheel = if REGION1_RECT.contains(pointer) && wx.abs() > wy.abs() {
                    wx
                } else {
                    wy
                };
                if REGION1_RECT.contains(pointer) {
                    self.scroll_cat += -wheel.signum() * 36.5;
                } else if self.system_tab().is_some() && SYSTEM_GROUPS_RECT.contains(pointer) {
                    self.scroll_sections += -wheel.signum() * 18.0;
                } else if self.system_tab().is_none() && REGION2_RECT.contains(pointer) {
                    self.scroll_weapons += -wheel.signum() * 18.0;
                } else if self.system_tab().is_none() && REGION3_RECT.contains(pointer) {
                    self.scroll_sections += -wheel.signum() * 18.0;
                } else if REGION4_VIEW.contains(pointer) {
                    self.scroll_detail += -wheel.signum() * 18.0;
                }
                self.clamp_scrolls();
            }
        }

        if let Some(edit) = &mut self.edit {
            let name = edit.field == Setting::Name;
            let control = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
            if name
                && control
                && is_key_pressed(KeyCode::V)
                && let Some(text) = macroquad::miniquad::window::clipboard_get()
            {
                if edit.replace {
                    edit.input.clear();
                }
                edit.replace = false;
                let room = 20_usize.saturating_sub(edit.input.chars().count());
                edit.input
                    .extend(text.chars().filter(|c| !c.is_control()).take(room));
            }
            while let Some(character) = get_char_pressed() {
                if name && !control && !character.is_control() {
                    if edit.replace {
                        edit.input.clear();
                    }
                    edit.replace = false;
                    if edit.input.chars().count() < 20 {
                        edit.input.push(character);
                    }
                } else if !name
                    && edit.input.len() < 9
                    && (character.is_ascii_digit()
                        || character == '.'
                        || (matches!(edit.field, Setting::Part(_))
                            && character == '-'
                            && edit.input.is_empty()))
                {
                    edit.input.push(character);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                if edit.replace {
                    edit.input.clear();
                } else {
                    edit.input.pop();
                }
                edit.replace = false;
            }
            if is_key_pressed(KeyCode::Enter) || press {
                self.finish_edit();
            }
        }

        if press {
            if DEV_OPT_SOUND_WAVES.contains(pointer) {
                self.overlay.show_sound_waves = !self.overlay.show_sound_waves;
                return Event::Changed;
            }
            if DEV_OPT_CROSSHAIR_DIST.contains(pointer) {
                self.overlay.show_crosshair_distance = !self.overlay.show_crosshair_distance;
                return Event::Changed;
            }
            if DEV_OPT_NO_PLAYER_FOG.contains(pointer) {
                self.overlay.disable_player_fog = !self.overlay.disable_player_fog;
                return Event::Changed;
            }
        }

        // Damage curve control point dragging takes priority over Region 4 scroll drag.
        if self.section == Section::Curve
            && self.system_tab().is_none()
            && !self.from_console
            && let Some(gun) = self.gun()
        {
            if press {
                self.dragged = self
                    .gun_settings(gun)
                    .curve
                    .points
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| (i, plot_point(p).distance(pointer)))
                    .filter(|(_, d)| *d <= 6.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i);
            }
            if let Some(i) = self.dragged {
                if is_mouse_button_down(MouseButton::Left) {
                    self.drag_curve_point(gun, i, pointer);
                    return Event::None;
                }
                self.dragged = None;
                return Event::None;
            }
        }

        if self.mods() {
            if press {
                for (i, field) in self.detail_fields().into_iter().enumerate() {
                    let cell = self.detail_controls(i, field).1;
                    if cell.y >= REGION4_VIEW.y
                        && cell.bottom() <= REGION4_VIEW.bottom()
                        && cell.contains(pointer)
                    {
                        self.part_drag = Some((i, pointer.x, self.value(field)));
                    }
                }
            }
            if let Some((i, x, v)) = self.part_drag {
                if is_mouse_button_down(MouseButton::Left) {
                    let steps = ((pointer.x - x) / 3.).trunc();
                    if steps != 0. || (!press && self.drag_scroll.is_none()) {
                        self.set_value(Setting::Part(i), v + steps * Setting::Part(i).step());
                        self.drag_scroll = None;
                        if steps != 0. {
                            return Event::None;
                        }
                    }
                } else {
                    self.part_drag = None;
                }
            }
        }
        // Left-button drag scrolling vs click detection across Regions 1..4
        if !self.from_console && press && self.drag_scroll.is_none() {
            if REGION1_RECT.contains(pointer) {
                self.drag_scroll = Some(DragScroll {
                    zone: ScrollZone::Region1,
                    start_pos: pointer,
                    start_scroll: self.scroll_cat,
                    moved: false,
                });
            } else if self.system_tab().is_some() && SYSTEM_GROUPS_RECT.contains(pointer) {
                self.drag_scroll = Some(DragScroll {
                    zone: ScrollZone::Region3,
                    start_pos: pointer,
                    start_scroll: self.scroll_sections,
                    moved: false,
                });
            } else if self.system_tab().is_none() && REGION2_RECT.contains(pointer) {
                self.drag_scroll = Some(DragScroll {
                    zone: ScrollZone::Region2,
                    start_pos: pointer,
                    start_scroll: self.scroll_weapons,
                    moved: false,
                });
            } else if self.system_tab().is_none() && REGION3_RECT.contains(pointer) {
                self.drag_scroll = Some(DragScroll {
                    zone: ScrollZone::Region3,
                    start_pos: pointer,
                    start_scroll: self.scroll_sections,
                    moved: false,
                });
            } else if REGION4_VIEW.contains(pointer) {
                self.drag_scroll = Some(DragScroll {
                    zone: ScrollZone::Region4,
                    start_pos: pointer,
                    start_scroll: self.scroll_detail,
                    moved: false,
                });
            }
        }

        if let Some(mut ds) = self.drag_scroll {
            if is_mouse_button_down(MouseButton::Left) {
                if pointer.distance(ds.start_pos) >= 3.0 {
                    ds.moved = true;
                }
                if ds.moved {
                    match ds.zone {
                        ScrollZone::Region1 => {
                            self.scroll_cat = ds.start_scroll - (pointer.x - ds.start_pos.x);
                        }
                        ScrollZone::Region2 => {
                            self.scroll_weapons = ds.start_scroll - (pointer.y - ds.start_pos.y);
                        }
                        ScrollZone::Region3 => {
                            self.scroll_sections = ds.start_scroll - (pointer.y - ds.start_pos.y);
                        }
                        ScrollZone::Region4 => {
                            self.scroll_detail = ds.start_scroll - (pointer.y - ds.start_pos.y);
                        }
                    }
                    self.clamp_scrolls();
                }
                self.drag_scroll = Some(ds);
                return Event::None;
            }
            self.drag_scroll = None;
            if ds.moved {
                return Event::None;
            }
            return self.handle_developer_click(pointer);
        }

        if self.from_console && press {
            return self.handle_developer_click(pointer);
        }

        // Bottom bar and name bar are outside scroll zones; handle immediate press for instant feedback.
        if press
            && (BACK.contains(pointer)
                || RELOAD.contains(pointer)
                || RULES.contains(pointer)
                || WEAPON_DEFAULTS.contains(pointer)
                || DEFAULTS.contains(pointer)
                || APPLY.contains(pointer)
                || (self.system_tab().is_none() && REGION4_NAME_RECT.contains(pointer)))
        {
            return self.handle_developer_click(pointer);
        }

        Event::None
    }

    fn drag_curve_point(&mut self, gun: Gun, index: usize, pointer: Vec2) {
        self.draft.gun_mut(gun).curve.move_point(
            index,
            vec2(
                (pointer.x - PLOT.x) / PLOT.w,
                (PLOT.bottom() - pointer.y) / PLOT.h,
            ),
        );
        self.notice = "";
    }

    fn part_cell(i: usize) -> Rect {
        Rect::new(
            157. + (i % 3) as f32 * 99.,
            88. + (i / 3) as f32 * 22.,
            96.,
            20.,
        )
    }
    fn handle_developer_click(&mut self, pointer: Vec2) -> Event {
        if let Some((slot, bits)) = self.choosing {
            for (i, a) in AttachmentKind::category(slot).enumerate() {
                if Self::part_cell(i).contains(pointer) {
                    self.choosing = Some((slot, bits ^ a.bit()));
                    return Event::None;
                }
            }
            if Self::part_cell(6).contains(pointer) {
                self.choosing = Some((slot, 0));
            }
            if Self::part_cell(7).contains(pointer) {
                self.choosing = None;
            }
            if Self::part_cell(8).contains(pointer) {
                self.profiles.select_parts(self.weapon, slot, bits);
                self.choosing = None;
            }
            return Event::None;
        }
        if !self.from_console
            && self.system_tab().is_some()
            && self.system_group == SystemGroup::Mods
        {
            for a in AttachmentKind::ALL {
                if Self::mod_cell(a).contains(pointer) {
                    self.property = a;
                    return Event::None;
                }
            }
        }
        if BACK.contains(pointer) {
            self.back_from_settings();
            return Event::Changed;
        }
        if RELOAD.contains(pointer) {
            let store = crate::profile::Store(crate::balance::config_root().join("profiles"));
            if let Some(p) = store
                .active()
                .and_then(|n| store.path(&n).ok())
                .and_then(|path| crate::profile::Profile::read(&path).ok())
            {
                self.target_draft = p.targets;
                if !self.from_console {
                    self.draft = p.tuning;
                    self.parts = p.attachments;
                    self.profiles = p.weapons;
                    self.balance_draft = p.combat;
                    self.clamp_scrolls();
                }
                return Event::Changed;
            }
            self.target_draft = TargetSettings::load();
            if !self.from_console {
                self.draft = Tuning::load();
                self.parts = crate::attachments::AttachmentProfiles::load();
                self.profiles = WeaponProfiles::load();
                self.balance_draft = CombatBalance::load();
                self.clamp_scrolls();
            }
            self.notice = self.language.text("RELOADED / APPLY TO USE", "已从磁盘重读，等待应用");
            return Event::None;
        }
        if !self.from_console && self.allow_rules && RULES.contains(pointer) {
            self.close();
            return Event::Rules;
        }
        if !self.from_console {
            if REGION1_RECT.contains(pointer) {
                for index in 0..Self::total_categories() {
                    let r = self.category_button(index);
                    if r.x >= REGION1_RECT.x - 1.0
                        && r.right() <= REGION1_RECT.right() + 1.0
                        && r.contains(pointer)
                    {
                        if let Some(&(_, _, items)) = CATEGORIES.get(index) {
                            if !items.is_empty() {
                                if self.category != index {
                                    self.category = index;
                                    self.scroll_weapons = 0.0;
                                    self.scroll_sections = 0.0;
                                    self.scroll_detail = 0.0;
                                    self.weapon = items[0];
                                    self.ensure_valid_section();
                                    self.clamp_scrolls();
                                }
                                self.notice = "";
                            }
                        } else if let Some(sys_tab) =
                            SystemTab::ALL.get(index - CATEGORIES.len()).copied()
                        {
                            if self.category != index {
                                self.category = index;
                                self.system_group = sys_tab.groups()[0];
                                self.scroll_weapons = 0.0;
                                self.scroll_sections = 0.0;
                                self.scroll_detail = 0.0;
                                self.clamp_scrolls();
                            }
                            self.notice = "";
                        }
                        return Event::None;
                    }
                }
            }
            if let Some(sys_tab) = self.system_tab() {
                if SYSTEM_GROUPS_RECT.contains(pointer) {
                    for (idx, &grp) in sys_tab.groups().iter().enumerate() {
                        if self.system_group_button(idx).contains(pointer) {
                            if self.system_group != grp {
                                self.system_group = grp;
                                self.scroll_detail = 0.0;
                                self.clamp_scrolls();
                            }
                            self.notice = "";
                            return Event::None;
                        }
                    }
                }
            } else {
                if REGION2_RECT.contains(pointer) {
                    for (index, &weapon) in CATEGORIES[self.category].2.iter().enumerate() {
                        if self.weapon_button(index).contains(pointer) {
                            if self.weapon != weapon {
                                self.weapon = weapon;
                                self.scroll_sections = 0.0;
                                self.scroll_detail = 0.0;
                                self.ensure_valid_section();
                                self.clamp_scrolls();
                                self.notice = "";
                            }
                            return Event::None;
                        }
                    }
                }
                if REGION3_RECT.contains(pointer) {
                    let secs = self.sections();
                    for (idx, sec) in secs.into_iter().enumerate() {
                        let cell = self.section_button(idx);
                        if cell.contains(pointer) {
                            if let Section::Melee(module) = sec {
                                let toggle = Rect::new(cell.x, cell.y, 15.0, cell.h);
                                if toggle.contains(pointer) {
                                    self.profiles.melee_mut(self.weapon).toggle(module);
                                }
                            }
                            if self.section != sec {
                                self.section = sec;
                                self.scroll_detail = 0.0;
                                self.clamp_scrolls();
                            }
                            self.notice = "";
                            return Event::None;
                        }
                    }
                }
                if REGION4_NAME_RECT.contains(pointer) {
                    while get_char_pressed().is_some() {}
                    self.edit = Some(Edit {
                        field: Setting::Name,
                        input: self.profiles.name(self.weapon, self.language).to_owned(),
                        replace: true,
                    });
                    return Event::None;
                }
                if REGION4_VIEW.contains(pointer) {
                    if self.section == Section::Modes
                        && let Some(gun) = self.gun()
                    {
                        for (index, mode) in FireMode::ALL
                            .into_iter()
                            .filter(|mode| mode.supported(gun))
                            .enumerate()
                        {
                            if self.fire_mode_button(index).contains(pointer) {
                                let settings = self.draft.gun_mut(gun);
                                settings.set_mode_enabled(mode, !settings.mode_enabled(mode));
                                self.clamp_scrolls();
                                self.notice = "";
                                return Event::None;
                            }
                        }
                    }
                    if self.section == Section::Attachments {
                        for slot in AttachmentSlot::ALL {
                            if self.attachment_toggle_button(slot).contains(pointer) {
                                let selected = AttachmentKind::category(slot)
                                    .filter(|a| self.profiles.allows(self.weapon, *a))
                                    .fold(0, |m, a| m | a.bit());
                                self.choosing = Some((slot, selected));
                                self.notice = "";
                                return Event::None;
                            }
                        }
                    }
                }
            }
        }

        let is_system = !self.from_console && self.system_tab().is_some();
        let reset_all = (!self.from_console && (is_system || self.gun().is_some()))
            && WEAPON_DEFAULTS.contains(pointer);
        if DEFAULTS.contains(pointer) || reset_all {
            if !is_system && !self.from_console && self.weapon == WeaponKind::Saber {
                let d = CombatBalance::factory();
                self.balance_draft.slash_arc_deg = d.slash_arc_deg;
                self.balance_draft.slash_cooldown = d.slash_cooldown;
            }
            if self.from_console {
                self.target_draft = TargetSettings::default();
            } else if self.mods() {
                let defaults = crate::attachments::AttachmentProfiles::default();
                if reset_all {
                    self.parts = defaults;
                } else {
                    self.parts.0[self.property.index()] = defaults.0[self.property.index()];
                }
                self.parts_dirty = true;
            } else if is_system {
                let defaults = CombatBalance::factory();
                if reset_all {
                    self.balance_draft = defaults;
                    self.target_draft = TargetSettings::default();
                } else if self.system_group == SystemGroup::Targets {
                    self.target_draft = TargetSettings::default();
                } else {
                    for &field in self.system_group.fields() {
                        field.set(&mut self.balance_draft, field.get(&defaults));
                    }
                }
            } else if let Some(gun) = self.gun() {
                if reset_all || self.section == Section::Handling {
                    let defaults = CombatBalance::factory();
                    for field in self.ammo_fields().into_iter().flatten() {
                        field.set(&mut self.balance_draft, field.get(&defaults));
                    }
                }
                if reset_all {
                    self.profiles.set_name(self.weapon, "");
                    self.profiles.reset_audio_mods(self.weapon);
                    *self.draft.gun_mut(gun) = GunSettings::factory(gun);
                } else if let Some(tab) = self.section.as_gun_tab() {
                    restore_gun_tab(self.draft.gun_mut(gun), gun, tab);
                } else if self.section == Section::Attachments {
                    self.profiles.reset_parts(self.weapon);
                } else {
                    let factory = WeaponProfiles::factory();
                    self.profiles
                        .set_attack_sound(self.weapon, factory.attack_sound(self.weapon));
                    self.profiles
                        .set_reload_sound(self.weapon, factory.reload_sound(self.weapon));
                }
            } else {
                self.profiles.set_name(self.weapon, "");
                self.profiles.reset_audio_mods(self.weapon);
                *self.profiles.melee_mut(self.weapon) = WeaponProfiles::factory().melee(self.weapon);
            }
            self.notice = self
                .language
                .text("DEFAULTS SELECTED", "已恢复默认值，等待应用");
            return Event::None;
        } else if APPLY.contains(pointer) {
            return if self.from_console {
                Event::ApplyTargets(self.target_draft)
            } else {
                self.parts_dirty=true;
                Event::Apply(self.draft, self.profiles.clone(), self.balance_draft, self.target_draft)
            };
        }

        let fields = self.detail_fields();
        for (index, field) in fields.into_iter().enumerate() {
            let (minus, entry, plus, _) = self.detail_controls(index, field);
            if !self.from_console
                && (minus.y < REGION4_VIEW.y - 1.0 || minus.bottom() > REGION4_VIEW.bottom() + 1.0)
            {
                continue;
            }
            if minus.contains(pointer) || plus.contains(pointer) {
                let step = field.step() * if plus.contains(pointer) { 1.0 } else { -1.0 };
                self.set_value(
                    field,
                    (10000.0 * (self.value(field) + step)).round() / 10000.0,
                );
                self.notice = "";
                return Event::None;
            } else if entry.contains(pointer) {
                while get_char_pressed().is_some() {}
                self.edit = Some(Edit {
                    field,
                    input: String::new(),
                    replace: false,
                });
                self.notice = "";
                return Event::None;
            }
        }
        Event::None
    }

    fn category_button(&self, index: usize) -> Rect {
        Rect::new(
            REGION1_RECT.x + index as f32 * 73.0 - self.scroll_cat,
            REGION1_RECT.y + 1.0,
            70.0,
            15.0,
        )
    }

    fn system_group_button(&self, index: usize) -> Rect {
        Rect::new(
            SYSTEM_GROUPS_RECT.x + 2.0,
            SYSTEM_GROUPS_RECT.y + 2.0 + index as f32 * 25.0 - self.scroll_sections,
            SYSTEM_GROUPS_RECT.w - 6.0,
            22.0,
        )
    }

    fn weapon_button(&self, index: usize) -> Rect {
        Rect::new(
            REGION2_RECT.x + 1.0,
            REGION2_RECT.y + 1.0 + index as f32 * 25.0 - self.scroll_weapons,
            51.0,
            23.0,
        )
    }

    fn section_button(&self, index: usize) -> Rect {
        Rect::new(
            REGION3_RECT.x + 1.0,
            REGION3_RECT.y + 1.0 + index as f32 * 21.0 - self.scroll_sections,
            61.0,
            18.0,
        )
    }

    fn fire_mode_button(&self, index: usize) -> Rect {
        Rect::new(
            REGION4_VIEW.x + 4.0 + index as f32 * 98.0,
            REGION4_VIEW.y + 6.0 - self.scroll_detail,
            92.0,
            18.0,
        )
    }

    fn attachment_toggle_button(&self, slot: AttachmentSlot) -> Rect {
        let i = slot.display_index();
        let col = (i % 3) as f32;
        let row = (i / 3) as f32;
        Rect::new(
            REGION4_VIEW.x + 6.0 + col * 97.0,
            REGION4_VIEW.y + 22.0 + row * 44.0 - self.scroll_detail,
            92.0,
            38.0,
        )
    }

    pub fn draw(
        &self,
        pointer: Vec2,
        gear: &crate::gear_art::GearSprites,
        weapons: &WeaponSprites,
        in_match: bool,
        volume: u8,
    ) {
        if !self.open() {
            return;
        }
        draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, BG_SCRIM);
        let tr = |en, zh| self.language.text(en, zh);
        if matches!(self.page, Page::Language) {
            surface(Rect::new(140.0, 73.0, 200.0, 129.0));
            centered(tr("LANGUAGE", "界面语言"), 240.0, 88.0, 1.0, TEXT_PRIMARY);
            button(
                CHINESE,
                "简体中文",
                pointer,
                self.language == Language::SimplifiedChinese,
            );
            button(
                ENGLISH,
                "ENGLISH",
                pointer,
                self.language == Language::English,
            );
            if self.language_save_failed {
                centered(
                    tr("SAVE FAILED", "语言选择未能保存"),
                    240.0,
                    159.0,
                    1.0,
                    SEMANTIC_DANGER,
                );
            }
            button(LANGUAGE_BACK, tr("BACK", "返回"), pointer, false);
            return;
        }
        if !self.developer() {
            surface(Rect::new(140.0, 66.0, 200.0, 186.0));
            centered(tr("PAUSED", "已暂停"), 240.0, 80.0, 1.0, TEXT_PRIMARY);
            hero_button(RESUME, tr("RESUME", "继续游戏"), pointer);
            button(DEVELOPER, tr("DEVELOPER MODE", "开发者模式"), pointer, false);
            button(LANGUAGE, "语言 / LANGUAGE", pointer, false);
            button(
                HOME,
                if in_match {
                    tr("EDIT MATCH", "返回布置")
                } else {
                    tr("ARENA EDITOR", "返回编辑模式")
                },
                pointer,
                false,
            );
            button(RESTART, tr("RESTART", "重新开始"), pointer, false);
            label(
                &format!("{} {}%", tr("SFX", "音效"), volume),
                158.,
                235.,
                1.,
                TEXT_PRIMARY,
            );
            let vol_track = Rect::new(VOLUME.x, VOLUME.y + 5., VOLUME.w, 4.);
            draw_flat_panel(vol_track, SURFACE_0, BORDER_SUBTLE);
            let fill = ((VOLUME.w - 2.) * f32::from(volume) / 100.).round();
            if fill > 0. {
                draw_rectangle(VOLUME.x + 1., VOLUME.y + 6., fill, 2., ACCENT_GOLD);
            }
            let knob_x = (VOLUME.x + (VOLUME.w - 4.) * f32::from(volume) / 100.).round();
            draw_flat_panel(Rect::new(knob_x, VOLUME.y + 2., 4., 10.), TEXT_PRIMARY, ACCENT_GOLD);
            return;
        }

        if self.guard_tab_active && let Some(d) = &self.guards {
            d.draw(pointer, self.language);
            return;
        }
        // Full-screen shell matching guard_editor.rs (0..480, y=0..24 top bar)
        draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, with_alpha(SURFACE_0, 0.94));
        draw_rectangle(0.0, 0.0, WIDTH, 24.0, SURFACE_1);
        draw_rectangle(0.0, 23.0, WIDTH, 1.0, BORDER_SUBTLE);
        if self.from_console {
            label(tr("TARGET SETTINGS", "标靶设置"), 10.0, 8.0, 0.85, TEXT_PRIMARY);
        } else {
            let active_tab = usize::from(self.system_tab().is_some());
            for (i, (tab_r, t)) in [
                (TOP_TAB_WEAPONS, tr("Weapons", "枪械调参")),
                (TOP_TAB_BALANCE, tr("Balance", "战斗平衡")),
                (crate::guard_editor::TAB, tr("Valley", "河谷布防")),
            ]
            .into_iter()
            .enumerate()
            {
                let active = i == active_tab;
                let hot = tab_r.contains(pointer);
                if active {
                    draw_flat_panel(tab_r, SURFACE_2, BORDER_ACTIVE);
                    draw_rectangle(tab_r.x + 1.0, 19.0, tab_r.w - 2.0, 2.0, ACCENT_GOLD);
                } else if hot {
                    draw_rectangle(tab_r.x, tab_r.y, tab_r.w, tab_r.h, SURFACE_HOVER);
                }
                let sc = 0.76f32.min((tab_r.w - 3.0) / width(t, 1.0).max(1.0));
                centered(
                    t,
                    tab_r.center().x,
                    tab_r.center().y - height(t, sc) * 0.5,
                    sc,
                    if active || hot {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                );
            }
        }
        button(BACK, tr("BACK", "返回"), pointer, false);

        surface(DEV_SURFACE);
        if !self.from_console {
            let heading = if self.system_tab().is_some() {
                tr("COMBAT BALANCE", "战斗平衡")
            } else {
                tr("GUN LAB", "枪械调参")
            };
            label(heading, 24.0, 32.0, 0.78, TEXT_SECONDARY);
        }
        draw_dev_toggle(
            DEV_OPT_SOUND_WAVES,
            tr("SOUND WAVES", "声纹传播线"),
            pointer,
            self.overlay.show_sound_waves,
        );
        draw_dev_toggle(
            DEV_OPT_CROSSHAIR_DIST,
            tr("AIM DIST", "准心测距"),
            pointer,
            self.overlay.show_crosshair_distance,
        );
        draw_dev_toggle(
            DEV_OPT_NO_PLAYER_FOG,
            tr("NO PLAYER FOG", "关玩家迷雾"),
            pointer,
            self.overlay.disable_player_fog,
        );

        if !self.from_console {
            // Region 1: Category bar box (Weapon categories + scrollable System tabs)
            draw_flat_panel(REGION1_RECT, SURFACE_0, BORDER_SUBTLE);
            for index in 0..Self::total_categories() {
                let r = self.category_button(index);
                if r.x >= REGION1_RECT.x - 1.0 && r.right() <= REGION1_RECT.right() + 1.0 {
                    let tab_label = if let Some(&(en, zh, _)) = CATEGORIES.get(index) {
                        tr(en, zh)
                    } else {
                        SystemTab::ALL[index - CATEGORIES.len()].label(self.language)
                    };
                    tab_button(r, tab_label, pointer, self.category == index);
                }
            }
            draw_h_scrollbar(
                Rect::new(
                    REGION1_RECT.x + 1.0,
                    REGION1_RECT.bottom() - 2.0,
                    REGION1_RECT.w - 2.0,
                    2.0,
                ),
                self.scroll_cat,
                self.max_cat_scroll(),
            );

            if let Some(sys_tab) = self.system_tab() {
                draw_line(150.0, 66.0, 150.0, 218.0, 1.0, BORDER_SUBTLE);
                for (idx, &grp) in sys_tab.groups().iter().enumerate() {
                    let cell = self.system_group_button(idx);
                    if cell.y < SYSTEM_GROUPS_RECT.y - 1.0
                        || cell.bottom() > SYSTEM_GROUPS_RECT.bottom() + 1.0
                    {
                        continue;
                    }
                    button(cell, grp.label(self.language), pointer, self.system_group == grp);
                }
                label(
                    self.system_group.label(self.language),
                    156.0,
                    70.0,
                    1.05,
                    ACCENT_GOLD,
                );
                let hint_right = tr("WHEEL TO SWITCH TABS", "顶部栏可滚轮/拖动滑动");
                label(
                    hint_right,
                    454.0 - width(hint_right, 0.8),
                    71.5,
                    0.8,
                    TEXT_SECONDARY,
                );
                draw_line(154.0, 84.0, 456.0, 84.0, 1.0, BORDER_SUBTLE);
                draw_v_scrollbar(
                    Rect::new(REGION4_VIEW.right() - 2.0, REGION4_VIEW.y, 2.0, REGION4_VIEW.h),
                    self.scroll_detail,
                    self.max_detail_scroll(),
                );
            } else {
                // Dividers separating Regions 2 / 3 / 4
                draw_line(80.0, 66.0, 80.0, 218.0, 1.0, BORDER_SUBTLE);
                draw_line(150.0, 66.0, 150.0, 218.0, 1.0, BORDER_SUBTLE);

                // Region 2: Bare weapon icons (51x23 cards + scrollbar)
                for (index, &weapon) in CATEGORIES[self.category].2.iter().enumerate() {
                    let cell = self.weapon_button(index);
                    if cell.y < REGION2_RECT.y - 1.0 || cell.bottom() > REGION2_RECT.bottom() + 1.0 {
                        continue;
                    }
                    let selected = weapon == self.weapon;
                    let hovered = cell.contains(pointer);
                    draw_flat_panel(
                        cell,
                        if selected || hovered { SURFACE_HOVER } else { SURFACE_2 },
                        if selected {
                            ACCENT_GOLD
                        } else if hovered {
                            BORDER_ACTIVE
                        } else {
                            BORDER_SUBTLE
                        },
                    );
                    weapons.draw_selector(weapon, cell);
                }
                draw_v_scrollbar(
                    Rect::new(REGION2_RECT.right() - 2.0, REGION2_RECT.y, 2.0, REGION2_RECT.h),
                    self.scroll_weapons,
                    self.max_weapon_scroll(),
                );

                // Region 3: Vertical section tabs (separating Sound and Attachments cleanly)
                let secs = self.sections();
                for (idx, sec) in secs.into_iter().enumerate() {
                    let cell = self.section_button(idx);
                    if cell.y < REGION3_RECT.y - 1.0 || cell.bottom() > REGION3_RECT.bottom() + 1.0 {
                        continue;
                    }
                    let active = self.section == sec;
                    if let Section::Melee(module) = sec {
                        button(cell, "", pointer, active);
                        let enabled = self.profiles.melee(self.weapon).enabled(module);
                        checkbox(cell.x + 3.0, cell.y + 3.5, enabled);
                        let text = sec.label(self.weapon, self.language);
                        let tx = cell.x + 17.0;
                        let max_w = (cell.w - 19.0).max(8.0);
                        let sc = (max_w / width(text, 1.0).max(1.0)).min(0.88);
                        label(
                            text,
                            tx,
                            (cell.y + (cell.h - height(text, sc)) * 0.5).round(),
                            sc,
                            if active { ACCENT_GOLD } else { TEXT_PRIMARY },
                        );
                    } else {
                        button(cell, sec.label(self.weapon, self.language), pointer, active);
                    }
                }
                draw_v_scrollbar(
                    Rect::new(REGION3_RECT.right() - 2.0, REGION3_RECT.y, 2.0, REGION3_RECT.h),
                    self.scroll_sections,
                    self.max_section_scroll(),
                );

                // Region 4 Top: Weapon Name
                label(
                    Setting::Name.label(self.language),
                    155.0,
                    71.0,
                    0.9,
                    TEXT_SECONDARY,
                );
                let current = self.profiles.name(self.weapon, self.language);
                if let Some(edit) = self
                    .edit
                    .as_ref()
                    .filter(|edit| edit.field == Setting::Name)
                {
                    let value = format!("{}_", edit.input);
                    input_cell(REGION4_NAME_RECT, &value, pointer, true);
                } else {
                    input_cell(REGION4_NAME_RECT, current, pointer, false);
                }

                // Region 4 Main Scrollable Body
                self.draw_region4_body(pointer);
                draw_v_scrollbar(
                    Rect::new(REGION4_VIEW.right() - 2.0, REGION4_VIEW.y, 2.0, REGION4_VIEW.h),
                    self.scroll_detail,
                    self.max_detail_scroll(),
                );
            }
        }

        if !self.from_console
            && self.system_tab().is_some()
            && self.system_group == SystemGroup::Mods
        {
            draw_rectangle(154., 67., 302., 16., SURFACE_0);
            let t = self.parts.0[self.property.index()];
            let tag = match self.property {
                AttachmentKind::Suppressor => tr(" SUPP", " 消音"),
                AttachmentKind::Laser => tr(" LASER 224px", " 可见红激光224px"),
                _ => "",
            };
            let dark = if t.0[23] <= -99. {
                tr(" NO FLASH", " 零火光")
            } else {
                ""
            };
            let title = format!(
                "{} / {}{}{}",
                self.property.slot().label(self.language),
                self.property.name(self.language),
                tag,
                dark
            );
            label(
                &title,
                155.,
                70.,
                (183. / width(&title, 1.)).min(0.86),
                ACCENT_GOLD,
            );
            let score = t.handling();
            label(
                &format!("{} {score:+.1}%", tr("Handling", "操作性评分")),
                341.,
                70.,
                0.8,
                if score >= 0. {
                    SEMANTIC_OK
                } else {
                    SEMANTIC_DANGER
                },
            );
            for slot in AttachmentSlot::ALL {
                label(
                    slot.short_label(self.language),
                    155.,
                    92. + 19. * slot.display_index() as f32,
                    0.7,
                    ACCENT_GOLD,
                );
                for a in AttachmentKind::category(slot) {
                    let b = Self::mod_cell(a);
                    button(b, "", pointer, self.property == a);
                    gear.draw_attachment(a, vec2(b.center().x, b.y + 5.), vec2(16., 9.), WHITE);
                    let name = a.short_name(self.language);
                    label(
                        name,
                        b.x + 2.,
                        b.y + 9.,
                        (25. / width(name, 1.)).min(0.66),
                        TEXT_PRIMARY,
                    );
                }
            }
        }
        // Shared field parameter rows (Target console OR Region 4 parameters/sound/modes/spread/melee/system)
        let mut range_hint = None;
        let fields = self.detail_fields();
        for (index, field) in fields.into_iter().enumerate() {
            let (minus, cell, plus, origin) = self.detail_controls(index, field);
            if !self.from_console
                && (minus.y < REGION4_VIEW.y - 1.0 || minus.bottom() > REGION4_VIEW.bottom() + 1.0)
            {
                continue;
            }
            let part_title;
            let title = match (field, self.weapon) {
                (Setting::Part(i), _) => {
                    let group = match i {
                        0..=7 => "A",
                        8..=11 => "B",
                        12..=17 => "C",
                        _ => "D",
                    };
                    part_title = format!(
                        "{group} {}{}",
                        field.label(self.language),
                        if matches!(i, 21 | 22) { "" } else { "%" }
                    );
                    &part_title
                }
                (Setting::Gun(Field::MuzzleSpread), WeaponKind::Crossbow) => {
                    self.language.text("EXTRA BOLTS °", "副箭散布度")
                }
                (Setting::Gun(Field::ReloadTime), WeaponKind::Shotgun) => {
                    self.language.text("SHELL S", "逐发装填秒")
                }
                (Setting::Gun(Field::ReloadTime), WeaponKind::Crossbow) => {
                    self.language.text("COCK S", "上弦秒")
                }
                (Setting::Gun(Field::ReloadTime), WeaponKind::Rifle | WeaponKind::Frost) => {
                    self.language.text("EMPTY S", "空仓换弹秒")
                }
                _ => field.label(self.language),
            };
            if self.gun().is_some() && self.system_tab().is_none() && !self.from_console
                && (Rect::new(origin.x, cell.y, plus.right()-origin.x, cell.h).contains(pointer)
                    || self.edit.as_ref().is_some_and(|e| e.field==field))
            {
                let limits = match field {
                    Setting::Gun(f) => Some(f.limits()),
                    Setting::Rate(_) => Some(Field::Rate.limits()),
                    Setting::Balance(f) => Some(f.limits()),
                    Setting::AttackSound => Some((0., MAX_ATTACK_SOUND, 25.)),
                    Setting::ReloadSound => Some((0., MAX_RELOAD_SOUND, 20.)),
                    _ => None,
                };
                if let Some((lo, hi, step)) = limits {
                    range_hint = Some(format!("{title}  {lo} – {hi}    ±{step}"));
                }
            }
            let label_w = if self.mods() {
                79.
            } else if self.from_console {
                80.0
            } else if self.system_tab().is_some()
                && matches!(field, Setting::Balance(_) | Setting::Target(_))
            {
                124.0
            } else if matches!(self.section, Section::Sound) {
                82.0
            } else if matches!(self.section, Section::Modes) {
                116.0
            } else {
                69.0
            };
            let sc = (label_w / width(title, 1.0).max(1.0)).min(0.95);
            label(
                title,
                origin.x,
                origin.y + ((cell.h - height(title, sc)) * 0.5).round(),
                sc,
                TEXT_PRIMARY,
            );
            button(minus, "-", pointer, false);
            button(plus, "+", pointer, false);
            let edit = self.edit.as_ref().filter(|edit| edit.field == field);
            let value = match edit {
                Some(edit) => format!("{}_", edit.input),
                None => {
                    let rounded = format!("{:.4}", self.value(field));
                    rounded
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                }
            };
            input_cell(cell, &value, pointer, edit.is_some());
        }

        if self.from_console {
            label(
                tr("100% KEEPS ORIGINAL SPEED", "速度为百分比，零可停住移动靶"),
                28.0,
                160.0,
                1.0,
                TEXT_SECONDARY,
            );
        }

        // Region 4 Footer Status Notice
        let notice_text = if self.mods() && self.notice.is_empty() {
            tr(
                "A Handling   B Recoil   C Spread   D Ballistics / Vision / Sound",
                "A 操控机动   B 后坐稳定   C 精准扩散   D 弹道视野声光",
            )
        } else if !self.notice.is_empty() {
            self.notice
        } else if self.from_console {
            tr("CLICK A VALUE TO TYPE / ENTER", "点击数字后输入，按回车确认")
        } else if let Some(sys_tab) = self.system_tab() {
            match sys_tab {
                SystemTab::Basic => tr(
                    "MOVEMENT · JUMP · SPAWN INVULN · REGEN · HIT WINDOW",
                    "生命按比例更新，备弹下次发放生效，配件按槽位生效",
                ),
                SystemTab::Sound => tr(
                    "0 = SILENT · RADIUS WHERE SOUND DROPS TO 0 (WRAPS WALLS)",
                    "0 = 静音 · 脚步/跳跃/手雷等传播半径与绕墙额外衰减",
                ),
                SystemTab::Armor => tr(
                    "ARMOR DAMAGE REDUCTION % & DURABILITY POINTS (SAVED TO JSON)",
                    "冷兵器含十字弩，耐久按剩余比例更新",
                ),
                SystemTab::Throwables => tr(
                    "FRAG · SMOKE · INCENDIARY TUNING (SAVED TO JSON)",
                    "破片手雷、烟雾弹与燃烧弹的伤害/范围/引信/持续时间",
                ),
                SystemTab::ControlPoint => tr(
                    "TARGET SCORE · CAPTURE RATE · ZONE TIMER · GOLD INCOME",
                    "占点目标积分、积分速度、区域存在时长、半径与金币收益",
                ),
                SystemTab::Shop => tr(
                    "CONTROL POINT RESPAWN SHOP PRICES (SAVED TO JSON)",
                    "占点模式复活商城中武器、护甲与投掷物的金币售价",
                ),
            }
        } else {
            match self.section {
                Section::Ballistics => tr(
                    "DAMAGE · PELLETS · PROJECTILE SPEED · MAX RANGE",
                    "基础弹丸伤害 · 每次发射弹丸数 · 初速与射程",
                ),
                Section::Modes => tr(
                    "R/S FOLLOWS GAPS · BURST = 3 / (2 INNER + OUTER)",
                    "发/秒与间隔联动 · 三连发均速 = 3 ÷ (2 × 组内 + 组间)",
                ),
                Section::Handling => tr(
                    "SCALE × GLOBAL · ZOOM IS SEPARATE FROM LOOK",
                    "移速与转速乘全局值 · 前探移动镜头，倍率放大视野",
                ),
                Section::RecoilSpread => tr(
                    "RECOIL · MUZZLE SPREAD · POSTURE MIN/MAX (SCROLL)",
                    "姿势值乘基础偏移 · 稳定100%无扰动 · 击退按整发分摊",
                ),
                Section::Curve => tr(
                    "DRAG CONTROL POINTS TO EDIT DAMAGE CURVE",
                    "拖动控制点调整各距离段伤害倍率",
                ),
                Section::Sound => tr(
                    "0 = SILENT · RADIUS WHERE SOUND DROPS TO 0",
                    "0 = 完全静音 · 数值即声波线性衰减至 0 的半径",
                ),
                Section::Attachments => tr(
                    "SELECT PARTS · NONE DISABLES SLOT",
                    "点击选择允许的配件 · 全不选即关闭该槽",
                ),
                _ => tr(
                    "CLICK TO EDIT · WHEEL/DRAG TO SCROLL",
                    "点击数字输入回车 · 滚轮或按住左键上下拖动滚动",
                ),
            }
        };
        let notice_text = range_hint.as_deref().unwrap_or(notice_text);
        let scale = (294. / width(notice_text, 1.).max(1.)).min(0.9);
        let notice_col = if !self.notice.is_empty() || range_hint.is_some() {
            ACCENT_GOLD
        } else {
            TEXT_SECONDARY
        };
        label(
            notice_text,
            if self.from_console { 28.0 } else { 155.0 },
            207.0,
            scale,
            notice_col,
        );

        // Region 5 Bottom Buttons (Back is unified in the top-right bar)
        draw_line(14.0, 224.0, 466.0, 224.0, 1.0, BORDER_SUBTLE);
        button(RELOAD, tr("Load", "重读"), pointer, false);
        if self.allow_rules && !self.from_console {
            button(RULES, tr("Rules", "对局规则"), pointer, false);
        }
        if !self.from_console && self.system_tab().is_some() {
            danger_button(
                WEAPON_DEFAULTS,
                if self.mods() {
                    tr("Reset all mods", "全部配件恢复默认")
                } else {
                    tr("Reset all", "全部恢复默认")
                },
                pointer,
            );
            danger_button(DEFAULTS, if self.mods(){tr("Reset mod","恢复该配件默认")}else{tr("Reset tab", "本页恢复默认")}, pointer);
        } else if !self.from_console && self.gun().is_some() {
            danger_button(
                WEAPON_DEFAULTS,
                tr("Reset weapon", "整把恢复默认"),
                pointer,
            );
            danger_button(DEFAULTS, tr("Reset tab", "本页恢复默认"), pointer);
        } else {
            danger_button(DEFAULTS, tr("DEFAULTS", "恢复默认"), pointer);
        }
        hero_button(APPLY, tr("APPLY", "应用并保存"), pointer);
    }

    fn draw_region4_body(&self, pointer: Vec2) {
        let tr = |en, zh| self.language.text(en, zh);
        match self.section {
            Section::Curve => {
                let Some(gun) = self.gun() else {
                    return;
                };
                let settings = self.gun_settings(gun);
                draw_flat_panel(PLOT, SURFACE_0, BORDER_SUBTLE);
                for row in 0..=2 {
                    let y = PLOT.y + row as f32 * PLOT.h * 0.5;
                    draw_line(PLOT.x, y, PLOT.right(), y, 1., BORDER_SUBTLE);
                    label(&format!("{}%", 100 - 50 * row), 156.0, y - 4.0, 0.78, TEXT_SECONDARY);
                }
                let curve = settings.curve;
                let mut prev = plot_point(curve.points[0]);
                for px in 1..=PLOT.w as usize {
                    let x = px as f32 / PLOT.w;
                    let next = plot_point(vec2(x, curve.sample(x)));
                    draw_line(prev.x, prev.y, next.x, next.y, 1.5, ACCENT_GOLD);
                    prev = next;
                }
                for (i, p) in curve.points.into_iter().enumerate() {
                    let at = plot_point(p);
                    draw_circle(at.x, at.y, 3.4, SURFACE_0);
                    draw_circle(
                        at.x,
                        at.y,
                        2.4,
                        if self.dragged == Some(i) || at.distance(pointer) < 5. {
                            ACCENT_GOLD_HI
                        } else {
                            TEXT_PRIMARY
                        },
                    );
                }
                label("0", PLOT.x, PLOT.bottom() + 3., 0.85, TEXT_SECONDARY);
                let end = format!("{} {}", tr("RANGE", "射程"), settings[Field::Range]);
                label(
                    &end,
                    PLOT.right() - width(&end, 0.85),
                    PLOT.bottom() + 3.,
                    0.85,
                    TEXT_SECONDARY,
                );
                if let Some(i) = self.dragged {
                    let p = curve.points[i];
                    let value = format!(
                        "{} {:.1}   {} {:.0}% ({:.2})",
                        tr("DIST", "距离"),
                        p.x * settings[Field::Range],
                        tr("DMG", "伤害"),
                        p.y * 100.,
                        p.y * settings[Field::Damage]
                    );
                    label(&value, PLOT.x, PLOT.bottom() + 16.0, 0.88, ACCENT_GOLD);
                }
            }
            Section::Modes => {
                let Some(gun) = self.gun() else {
                    return;
                };
                let settings = self.gun_settings(gun);
                for (index, mode) in FireMode::ALL
                    .into_iter()
                    .filter(|mode| mode.supported(gun))
                    .enumerate()
                {
                    let cell = self.fire_mode_button(index);
                    if cell.y < REGION4_VIEW.y - 1.0 || cell.bottom() > REGION4_VIEW.bottom() + 1.0
                    {
                        continue;
                    }
                    let checked = settings.mode_enabled(mode);
                    button(cell, "", pointer, checked);
                    crate::view::mode_icon(
                        cell.x + 22.0,
                        cell.y + 3.0,
                        mode,
                        if checked { ACCENT_GOLD } else { TEXT_SECONDARY },
                        if checked { SURFACE_HOVER } else { SURFACE_0 },
                    );
                    checkbox(cell.x + 4.0, cell.y + 3.5, checked);
                    if checked {
                        let interval = settings[mode.interval_field()];
                        let rpm = match mode {
                            FireMode::Burst => {
                                180.0 / (2.0 * settings[Field::BurstSpacing] + interval)
                            }
                            _ => 60.0 / interval,
                        };
                        let rate = format!("{:.0}", rpm);
                        label(
                            &rate,
                            cell.x + 56.0,
                            cell.y + 4.0,
                            0.85,
                            if checked { ACCENT_GOLD } else { TEXT_SECONDARY },
                        );
                    }
                }
                if !FireMode::ALL
                    .into_iter()
                    .any(|mode| settings.mode_enabled(mode))
                {
                    label(
                        tr("FIRING DISABLED", "未启用任何射击模式"),
                        158.0,
                        REGION4_VIEW.y + 38.0,
                        0.95,
                        SEMANTIC_DANGER,
                    );
                }
            }
            Section::Melee(module) => {
                if !self.profiles.melee(self.weapon).enabled(module) {
                    label(
                        tr("CHECK LEFT MODULE TO ENABLE", "请在左侧列表勾选此模组后调整参数"),
                        158.0,
                        REGION4_VIEW.y + 24.0,
                        0.95,
                        ACCENT_GOLD,
                    );
                }
            }
            Section::Sound => {
                // Visual acoustic propagation gauges below each slider
                for (idx, (val, max_val, col)) in [
                    (self.profiles.attack_sound(self.weapon), MAX_ATTACK_SOUND, SEMANTIC_DANGER),
                    (self.profiles.reload_sound(self.weapon), MAX_RELOAD_SOUND, ACCENT_GOLD),
                ]
                .into_iter()
                .enumerate()
                {
                    let bar_y = REGION4_VIEW.y + 26.0 + idx as f32 * 40.0 - self.scroll_detail;
                    if bar_y >= REGION4_VIEW.y && bar_y + 6.0 <= REGION4_VIEW.bottom() {
                        let bar = Rect::new(158.0, bar_y, 286.0, 5.0);
                        draw_flat_panel(bar, SURFACE_0, BORDER_SUBTLE);
                        let fill_w = ((bar.w - 2.0) * (val / max_val).clamp(0.0, 1.0)).round();
                        if fill_w > 0.0 {
                            draw_rectangle(bar.x + 1.0, bar.y + 1.0, fill_w, bar.h - 2.0, col);
                        }
                        let hint = format!("{:.0} / {:.0} px", val, max_val);
                        label(&hint, 344.0, bar_y - 17.0, 0.85, TEXT_SECONDARY);
                    }
                }
            }
            Section::Attachments => {
                if let Some((slot, bits)) = self.choosing {
                    for (i, a) in AttachmentKind::category(slot).enumerate() {
                        button(
                            Self::part_cell(i),
                            a.name(self.language),
                            pointer,
                            bits & a.bit() != 0,
                        );
                    }
                    label(
                        &format!(
                            "{} · {} {}",
                            slot.label(self.language),
                            tr("SELECTED", "已选"),
                            bits.count_ones()
                        ),
                        160.,
                        120.,
                        1.,
                        ACCENT_GOLD,
                    );
                    button(
                        Self::part_cell(6),
                        tr("NONE", "全部关闭"),
                        pointer,
                        bits == 0,
                    );
                    button(Self::part_cell(7), tr("CANCEL", "取消"), pointer, false);
                    hero_button(Self::part_cell(8), tr("APPLY", "应用选择"), pointer);
                    return;
                }
                let title_y = REGION4_VIEW.y + 5.0 - self.scroll_detail;
                if title_y >= REGION4_VIEW.y && title_y + 10.0 <= REGION4_VIEW.bottom() {
                    label(
                        tr(
                            "6 FIXED WEAPON ATTACHMENT SLOTS",
                            "配件白名单 · 点击槽位多选",
                        ),
                        160.0,
                        title_y,
                        0.92,
                        TEXT_PRIMARY,
                    );
                }
                for slot in AttachmentSlot::ALL {
                    let cell = self.attachment_toggle_button(slot);
                    if cell.y < REGION4_VIEW.y - 1.0 || cell.bottom() > REGION4_VIEW.bottom() + 1.0
                    {
                        continue;
                    }
                    let selection = format!(
                        "{} / {}",
                        AttachmentKind::category(slot)
                            .filter(|a| self.profiles.allows(self.weapon, *a))
                            .count(),
                        AttachmentKind::category(slot).count()
                    );
                    let open = self.profiles.attachment_slot_enabled(self.weapon, slot);
                    let hovered = cell.contains(pointer);
                    let border = if hovered {
                        BORDER_ACTIVE
                    } else if open {
                        ACCENT_GOLD
                    } else {
                        SEMANTIC_DANGER
                    };
                    draw_flat_panel(
                        cell,
                        if hovered {
                            SURFACE_HOVER
                        } else if open {
                            SURFACE_2
                        } else {
                            SURFACE_0
                        },
                        border,
                    );
                    centered(
                        slot.label(self.language),
                        cell.x + cell.w * 0.5,
                        cell.y + 6.0,
                        0.95,
                        if open { TEXT_PRIMARY } else { TEXT_MUTED },
                    );
                    centered(
                        if open {
                            &selection
                        } else {
                            tr("LOCKED x", "已锁定 ×")
                        },
                        cell.x + cell.w * 0.5,
                        cell.y + 21.0,
                        0.82,
                        if open { ACCENT_GOLD } else { SEMANTIC_DANGER },
                    );
                }
            }
            Section::Ballistics | Section::Handling | Section::RecoilSpread => {}
        }
    }
}

fn draw_v_scrollbar(track: Rect, scroll: f32, max_scroll: f32) {
    if max_scroll <= 0.5 {
        return;
    }
    draw_flat_panel(track, SURFACE_0, BORDER_SUBTLE);
    let view_ratio = (track.h / (track.h + max_scroll)).clamp(0.18, 1.0);
    let thumb_h = (track.h * view_ratio).max(8.0);
    let pos_ratio = (scroll / max_scroll).clamp(0.0, 1.0);
    let thumb_y = track.y + (track.h - thumb_h) * pos_ratio;
    draw_rectangle(track.x, thumb_y, track.w, thumb_h, with_alpha(ACCENT_GOLD, 0.82));
}

fn draw_h_scrollbar(track: Rect, scroll: f32, max_scroll: f32) {
    if max_scroll <= 0.5 {
        return;
    }
    draw_flat_panel(track, SURFACE_0, BORDER_SUBTLE);
    let view_ratio = (track.w / (track.w + max_scroll)).clamp(0.18, 1.0);
    let thumb_w = (track.w * view_ratio).max(12.0);
    let pos_ratio = (scroll / max_scroll).clamp(0.0, 1.0);
    let thumb_x = track.x + (track.w - thumb_w) * pos_ratio;
    draw_rectangle(thumb_x, track.y, thumb_w, track.h, with_alpha(ACCENT_GOLD, 0.82));
}

fn handling_fields(gun: Gun) -> &'static [Field] {
    if matches!(gun, Gun::Catalog(i) if crate::weapon::FIREARMS[i].group == "snipers") {
        &HANDLING_SNIPER_FIELDS
    } else {
        &HANDLING_BASE_FIELDS
    }
}

fn restore_gun_tab(settings: &mut GunSettings, gun: Gun, tab: GunTab) {
    let defaults = GunSettings::factory(gun);
    match tab {
        GunTab::Ballistics => {
            for f in BALLISTICS_FIELDS {
                settings.set(f, defaults[f]);
            }
        }
        GunTab::Handling => {
            for &f in handling_fields(gun) {
                settings.set(f, defaults[f]);
            }
        }
        GunTab::Modes => {
            for mode in FireMode::ALL {
                settings.set_mode_enabled(mode, defaults.mode_enabled(mode));
                let f = mode.interval_field();
                settings.set(f, defaults[f]);
            }
            settings.set(Field::BurstSpacing, defaults[Field::BurstSpacing]);
        }
        GunTab::RecoilSpread => {
            for f in RECOIL_SPREAD_FIELDS {
                settings.set(f, defaults[f]);
            }
        }
        GunTab::Curve => settings.curve = defaults.curve,
    }
}

fn plot_point(p: Vec2) -> Vec2 {
    vec2(PLOT.x + p.x * PLOT.w, PLOT.bottom() - p.y * PLOT.h)
}

fn checkbox(x: f32, y: f32, checked: bool) {
    draw_flat_panel(
        Rect::new(x, y, 11.0, 11.0),
        SURFACE_0,
        if checked { ACCENT_GOLD } else { BORDER_ACTIVE },
    );
    if checked {
        draw_line(x + 2.0, y + 5.0, x + 5.0, y + 8.0, 1.0, ACCENT_GOLD);
        draw_line(x + 5.0, y + 8.0, x + 9.0, y + 2.0, 1.0, ACCENT_GOLD);
    }
}

fn draw_dev_toggle(rect: Rect, text: &str, pointer: Vec2, checked: bool) {
    let hovered = rect.contains(pointer);
    let border = if hovered {
        BORDER_ACTIVE
    } else if checked {
        ACCENT_GOLD
    } else {
        BORDER_SUBTLE
    };
    draw_flat_panel(
        rect,
        if hovered || checked {
            SURFACE_HOVER
        } else {
            SURFACE_0
        },
        border,
    );
    checkbox(rect.x + 2.0, rect.y + 2.0, checked);
    let tx = rect.x + 16.0;
    let max_w = (rect.w - 19.0).max(8.0);
    let sc = (max_w / width(text, 1.0).max(1.0)).min(0.88);
    label(
        text,
        tx,
        (rect.y + (rect.h - height(text, sc)) * 0.5).round(),
        sc,
        if checked { ACCENT_GOLD } else { TEXT_SECONDARY },
    );
}

fn surface(rect: Rect) {
    draw_flat_panel(rect, SURFACE_1, BORDER_SUBTLE);
}

fn button(rect: Rect, name: &str, pointer: Vec2, active: bool) {
    let hovered = rect.contains(pointer);
    let pressed = hovered && is_mouse_button_down(MouseButton::Left);
    let fill = if pressed {
        SURFACE_1
    } else if active || hovered {
        SURFACE_HOVER
    } else {
        SURFACE_2
    };
    let border = if active {
        ACCENT_GOLD
    } else if hovered {
        BORDER_ACTIVE
    } else {
        BORDER_SUBTLE
    };
    draw_flat_panel(rect, fill, border);
    if !name.is_empty() {
        let scale = ((rect.w - 4.0) / width(name, 1.0).max(1.0)).min(1.0);
        centered(
            name,
            rect.x + rect.w * 0.5,
            rect.y + (rect.h - height(name, scale)) * 0.5,
            scale,
            if active { ACCENT_GOLD } else { TEXT_PRIMARY },
        );
    }
}

fn tab_button(rect: Rect, name: &str, pointer: Vec2, active: bool) {
    let hovered = rect.contains(pointer);
    if active {
        draw_flat_panel(rect, SURFACE_2, BORDER_ACTIVE);
        draw_rectangle(
            rect.x + 1.0,
            rect.bottom() - 2.0,
            (rect.w - 2.0).max(0.0),
            2.0,
            ACCENT_GOLD,
        );
    } else if hovered {
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, SURFACE_HOVER);
    }
    if !name.is_empty() {
        let scale = ((rect.w - 4.0) / width(name, 1.0).max(1.0)).min(1.0);
        centered(
            name,
            rect.x + rect.w * 0.5,
            rect.y + (rect.h - height(name, scale)) * 0.5,
            scale,
            if active || hovered {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        );
    }
}

fn input_cell(rect: Rect, value: &str, pointer: Vec2, editing: bool) {
    let hovered = rect.contains(pointer);
    draw_flat_panel(
        rect,
        SURFACE_0,
        if editing {
            ACCENT_GOLD
        } else if hovered {
            BORDER_ACTIVE
        } else {
            BORDER_SUBTLE
        },
    );
    if !value.is_empty() {
        let scale = ((rect.w - 4.0) / width(value, 1.0).max(1.0)).min(1.0);
        centered(
            value,
            rect.x + rect.w * 0.5,
            rect.y + (rect.h - height(value, scale)) * 0.5,
            scale,
            if editing { ACCENT_GOLD } else { TEXT_PRIMARY },
        );
    }
}

fn danger_button(rect: Rect, name: &str, pointer: Vec2) {
    let hovered = rect.contains(pointer);
    let pressed = hovered && is_mouse_button_down(MouseButton::Left);
    let fill = if pressed {
        color_u8!(46, 20, 24, 248)
    } else if hovered {
        SEMANTIC_DANGER_HOVER
    } else {
        SEMANTIC_DANGER_BG
    };
    let border = if hovered {
        SEMANTIC_DANGER
    } else {
        with_alpha(SEMANTIC_DANGER, 0.72)
    };
    draw_flat_panel(rect, fill, border);
    if !name.is_empty() {
        let scale = ((rect.w - 4.0) / width(name, 1.0).max(1.0)).min(1.0);
        centered(
            name,
            rect.x + rect.w * 0.5,
            rect.y + (rect.h - height(name, scale)) * 0.5,
            scale,
            if hovered {
                TEXT_PRIMARY
            } else {
                color_u8!(236, 176, 176, 255)
            },
        );
    }
}

fn hero_button(rect: Rect, name: &str, pointer: Vec2) {
    let hovered = rect.contains(pointer);
    let pressed = hovered && is_mouse_button_down(MouseButton::Left);
    let fill = if pressed {
        ACCENT_GOLD_PRESS
    } else if hovered {
        ACCENT_GOLD_HI
    } else {
        ACCENT_GOLD
    };
    draw_flat_panel(rect, fill, fill);
    if !name.is_empty() {
        let scale = ((rect.w - 4.0) / width(name, 1.0).max(1.0)).min(1.0);
        centered(
            name,
            rect.x + rect.w * 0.5,
            rect.y + (rect.h - height(name, scale)) * 0.5,
            scale,
            SURFACE_0,
        );
    }
}

fn centered(name: &str, x: f32, y: f32, scale: f32, color: Color) {
    label(
        name,
        (x - width(name, scale) * 0.5).round(),
        y.round(),
        scale,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn developer_balance_roundtrip() {
        use crate::{ammo::AmmoCaliber, armor::ArmorLevel, attachments::AttachmentKind, balance::set_combat_balance};
        use std::fs;
        // Isolate process-wide balance, relative config paths and legacy settings.
        let dir = std::env::temp_dir().join(format!("lantern-menu-{}", std::process::id()));
        if std::env::var_os("LANTERN_MENU_TEST_CHILD").is_none() {
            fs::create_dir(&dir).unwrap();
            fs::create_dir(dir.join("config")).unwrap();
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);
            let status = cmd.current_dir(&dir).env("LOCALAPPDATA", &dir)
                .env("LANTERN_MENU_TEST_CHILD", "1")
                .args(["--exact", "gun_menu::tests::developer_balance_roundtrip", "--nocapture"])
                .status().unwrap();
            fs::remove_dir_all(dir).unwrap();
            assert!(status.success());
            return;
        }
        let file = "config/weapons/carbine.json";
        fs::create_dir("config/weapons").unwrap();
        fs::write(
            file,
            r#"{"damage":7.2,"rate":5,"muzzle_spread":0.6123456789,"custom":47}"#,
        )
        .unwrap();
        fs::write(
            "config/combat.json",
            r#"{"smoke_blind_duration":0.8754321,"brake_spread":43,"grip_recoil":28}"#,
        )
        .unwrap();
        fs::write(
            "config/weapons/melee.json",
            r#"{"attachment_slots":{"snipers/sniper":[true,false,true,true,true,true]}}"#,
        )
        .unwrap();
        let shotgun = crate::balance::embedded_weapon_json("shotgun.json").unwrap();
        fs::write("config/weapons/shotgun.json", shotgun).unwrap();
        let tuning = Tuning::load();
        assert_eq!(tuning.carbine[Field::AutoInterval], 0.2);
        assert_eq!(tuning.carbine[Field::Damage], 7.2);
        let profiles = WeaponProfiles::load();
        assert!(profiles.allows(WeaponKind::Rifle, AttachmentKind::Scope8));
        assert!(!profiles.allows(WeaponKind::Rifle, AttachmentKind::VerticalGrip));
        let targets = TargetSettings::default();
        set_combat_balance(CombatBalance::load());
        let mut menu = Menu::new(tuning, Language::SimplifiedChinese);
        menu.open_developer(tuning, &profiles, targets);
        menu.category = CATEGORIES.len();
        menu.system_group = SystemGroup::Combat;
        menu.set_value(Setting::Balance(BalanceField::MaxHp), 250.);
        menu.handle_developer_click(BACK.center());
        menu.open_developer(tuning, &profiles, targets);
        assert_eq!(menu.balance_draft.max_hp, 100.);
        for (tab, &category) in SystemTab::ALL.iter().enumerate() {
            menu.category = CATEGORIES.len() + tab;
            for (index, &group) in category.groups().iter().enumerate() {
                menu.system_group = group;
                menu.scroll_sections = menu.max_section_scroll();
                assert!(menu.system_group_button(index).bottom() <= SYSTEM_GROUPS_RECT.bottom());
                let fields = menu.detail_fields();
                if group == SystemGroup::Mods {
                    assert_eq!(fields.len(), 26);
                    for a in AttachmentKind::ALL {
                        menu.handle_developer_click(Menu::mod_cell(a).center());
                        assert_eq!(menu.property, a);
                    }
                    continue;
                }
                assert!(!fields.is_empty());
                for (index, field) in fields.into_iter().enumerate() {
                    menu.scroll_detail = (index as f32 * 20.).min(menu.max_detail_scroll());
                    let (_,cell,plus,_) = menu.detail_controls(index,field);
                    assert!(cell.y >= REGION4_VIEW.y && cell.bottom() <= REGION4_VIEW.bottom());
                    let original = menu.value(field);
                    menu.handle_developer_click(plus.center());
                    assert!(menu.value(field) >= original);
                    if menu.value(field) == original {
                        let minus = menu.detail_controls(index, field).0;
                        menu.handle_developer_click(minus.center());
                        assert!(menu.value(field) < original, "unresponsive field {tab}/{index}");
                    }
                    menu.set_value(field,original);
                }
            }
        }
        menu.category = CATEGORIES.len();
        for (group, field, value) in [
            (SystemGroup::Combat, BalanceField::MaxHp, 150.),
            (SystemGroup::AmmoStart, BalanceField::AmmoStart556, 71.),
            (SystemGroup::AmmoBox, BalanceField::AmmoBoxBolt, 9.),
            (
                SystemGroup::ArmorDurability,
                BalanceField::ArmorDurabilityLv2,
                181.,
            ),
        ] {
            menu.system_group = group;
            let setting = Setting::Balance(field);
            assert!(menu.detail_fields().contains(&setting));
            menu.set_value(setting,value);
            menu.handle_developer_click(DEFAULTS.center());
            assert_eq!(menu.value(setting), field.get(&CombatBalance::factory()));
            menu.set_value(setting,value);
        }
        menu.system_group = SystemGroup::Targets;
        menu.set_value(Setting::Target(TargetField::Health), 222.);
        menu.category = 0;
        menu.weapon = WeaponKind::Frost;
        menu.set_value(Setting::Gun(Field::Damage), 163.);
        menu.set_value(Setting::Balance(BalanceField::FrostStartingAmmo), 10.);
        menu.weapon = WeaponKind::Carbine;
        menu.set_value(Setting::Gun(Field::AutoInterval), 0.12345678);
        menu.weapon = WeaponKind::Saber;
        menu.set_value(Setting::Melee(MeleeField::Damage), 15.);
        menu.profiles.select_parts(
            WeaponKind::Frost,
            AttachmentSlot::Optic,
            AttachmentKind::Scope8.bit(),
        );
        let Event::Apply(t, p, b, targets) = menu.handle_developer_click(APPLY.center()) else {
            panic!()
        };
        t.save().unwrap();
        p.save().unwrap();
        b.save().unwrap();
        targets.save().unwrap();
        let loaded = CombatBalance::load();
        set_combat_balance(loaded);
        assert_eq!(crate::editor::combat::max_hp(),150.);
        assert_eq!(ArmorLevel::Lv2.max_durability_units(),18100);
        assert_eq!(AmmoCaliber::Mm556.starting_count(),71);
        assert_eq!(AmmoCaliber::Bolt.pickup_box_count(),9);

        assert_eq!(TargetSettings::load().health(),22200);
        assert_eq!(WeaponProfiles::load().saber.thrust().damage,15);
        assert_eq!(Tuning::load().carbine[Field::AutoInterval],0.12345678);
        assert_eq!(Tuning::load().carbine[Field::SingleInterval],0.2);
        assert_eq!(loaded.smoke_blind_duration,0.8754321);
        assert_eq!(Tuning::load().catalog[WeaponKind::Frost.asset_index().unwrap()][Field::Damage], 163.);
        assert_eq!(loaded.frost_starting_ammo, 10.);
        menu.handle_developer_click(RELOAD.center());
        assert_eq!(menu.balance_draft.max_hp, 150.);
        assert!(
            menu.profiles
                .allows(WeaponKind::Frost, AttachmentKind::Scope8)
        );
        assert!(
            !menu
                .profiles
                .allows(WeaponKind::Frost, AttachmentKind::RedDot)
        );
        let raw = fs::read_to_string(file).unwrap();
        assert!(raw.contains("0.6123456789") && raw.contains("custom"));
        assert_eq!(fs::read_to_string("config/weapons/shotgun.json").unwrap(), shotgun);
        let before = Tuning::load();
        assert_eq!(before.carbine.curve.points, tuning.carbine.curve.points);
        for field in [Field::Capacity, Field::Pellets, Field::MuzzleSpread] {
            assert_eq!(before.carbine[field], tuning.carbine[field]);
        }

        menu.category = 0;
        menu.weapon = WeaponKind::Carbine;
        menu.scroll_detail = 0.;
        for (section, field) in [
            (Section::Handling, Field::Capacity),
            (Section::Ballistics, Field::Pellets),
            (Section::RecoilSpread, Field::MuzzleSpread),
        ] {
            menu.section = section;
            let setting = Setting::Gun(field);
            let index = menu.detail_fields().iter().position(|&f| f == setting).unwrap();
            let plus = menu.detail_controls(index, setting).2;
            menu.handle_developer_click(plus.center());
            assert!(menu.value(setting) > before.carbine[field]);
        }
        menu.section = Section::Modes;
        assert!(menu.detail_fields().contains(&Setting::Gun(Field::AutoInterval)));
        menu.edit = Some(Edit {field: Setting::Gun(Field::AutoInterval),
            input: "0.1001".into(), replace: false});
        menu.finish_edit();
        menu.set_value(Setting::Gun(Field::Zoom), 2.75);
        menu.set_value(Setting::Gun(Field::Bloom), 0.42);
        menu.section = Section::Curve;
        menu.drag_curve_point(Gun::Carbine, 2, plot_point(vec2(0.4, 0.51)));
        let Event::Apply(changed, ..) = menu.handle_developer_click(APPLY.center()) else {panic!()};
        assert_ne!(changed.carbine.curve.points, before.carbine.curve.points);
        changed.save().unwrap();
        let after = Tuning::load();
        assert_eq!(after.carbine[Field::AutoInterval], 0.1001);
        assert_eq!(after.carbine[Field::SingleInterval], 0.2);
        assert_eq!(after.carbine[Field::Zoom], 2.75);
        assert_eq!(after.carbine[Field::Bloom], 0.42);
        assert_eq!(after.carbine.curve.points, changed.carbine.curve.points);
        for field in [Field::Capacity, Field::Pellets, Field::MuzzleSpread] {
            assert_eq!(after.carbine[field], changed.carbine[field]);
        }
        assert_eq!(after.carbine[Field::Damage], 7.2);
        assert_eq!(fs::read_to_string("config/weapons/shotgun.json").unwrap(), shotgun);
        menu.handle_developer_click(DEFAULTS.center());
        assert_eq!(menu.draft.carbine.curve.points, GunSettings::factory(Gun::Carbine).curve.points);
        assert_eq!(menu.draft.carbine.capacity(), after.carbine.capacity());
        menu.handle_developer_click(BACK.center());
        assert_eq!(Tuning::load().carbine.curve.points, after.carbine.curve.points);
    }

    #[test]
    fn developer_balance_ammo_and_saber_controls() {
        let tuning = Tuning::load();
        let mut menu = Menu::new(tuning, Language::SimplifiedChinese);
        menu.open_developer(
            tuning,
            &WeaponProfiles::factory(),
            TargetSettings::default(),
        );
        for kind in WeaponKind::ALL {
            menu.weapon = kind;
            if menu.gun().is_some() {
                menu.section = Section::Handling;
            } else if kind == WeaponKind::Saber {
                menu.section = Section::Melee(Module::Thrust);
            } else {
                continue;
            }
            let mut fields = 0;
            for (i, setting) in menu.detail_fields().into_iter().enumerate() {
                if !matches!(setting, Setting::Balance(_)) {
                    continue;
                }
                fields += 1;
                let old = menu.value(setting);
                let (minus, _, plus, _) = menu.detail_controls(i, setting);
                menu.handle_developer_click(plus.center());
                if menu.value(setting) == old {
                    menu.handle_developer_click(minus.center());
                }
                assert_ne!(old, menu.value(setting), "{kind:?}");
            }
            let expected = if menu.ammo_fields().is_some() || kind == WeaponKind::Saber {
                2
            } else {
                0
            };
            assert_eq!(fields, expected);
        }
    }

    #[test]
    fn resetting_rate_preserves_damage_spread_and_curve() {
        let mut gun = GunSettings::defaults(Gun::Carbine);
        gun.set(Field::Damage, 7.25);
        gun.set(Field::MuzzleSpread, 8.);
        gun.set(Field::BurstSpacing, 0.31);
        gun.set_mode_enabled(FireMode::Burst, false);
        gun.curve.move_point(2, vec2(0.4, 0.51));
        let curve = gun.curve.points;
        restore_gun_tab(&mut gun, Gun::Carbine, GunTab::Modes);
        assert!(gun.mode_enabled(FireMode::Burst));
        assert_eq!(
            gun[Field::BurstSpacing],
            GunSettings::factory(Gun::Carbine)[Field::BurstSpacing]
        );
        assert_eq!(gun[Field::Damage], 7.25);
        assert_eq!(gun[Field::MuzzleSpread], 8.);
        assert_eq!(gun.curve.points, curve);
        restore_gun_tab(&mut gun, Gun::Carbine, GunTab::Ballistics);
        assert_eq!(gun[Field::MuzzleSpread], 8.);
        assert_eq!(gun.curve.points, curve);
        restore_gun_tab(&mut gun, Gun::Carbine, GunTab::Handling);
        assert_eq!(gun[Field::MuzzleSpread], 8.);
        assert_eq!(gun.curve.points, curve);
    }
}

#[test]
fn attachment_menu_click_cancel_apply_and_share() {
    use AttachmentKind::*;
    let mut p = crate::profile::Profile::legacy();
    let mut menu = Menu::new(p.tuning, Language::English);
    menu.open_developer(p.tuning, &p.weapons, p.targets);
    menu.weapon = WeaponKind::Frost;
    menu.section = Section::Attachments;
    menu.category = CATEGORIES
        .iter()
        .position(|(_, _, weapons)| weapons.contains(&menu.weapon))
        .unwrap();
    for slot in AttachmentSlot::ALL {
        let cell = menu.attachment_toggle_button(slot).center();
        menu.handle_developer_click(cell);
        assert_eq!(menu.choosing.unwrap().0, slot);
        menu.handle_developer_click(Menu::part_cell(6).center());
        menu.handle_developer_click(Menu::part_cell(7).center());
        assert!(menu.profiles.attachment_slot_enabled(menu.weapon, slot));
        menu.handle_developer_click(cell);
        menu.handle_developer_click(Menu::part_cell(6).center());
        menu.handle_developer_click(Menu::part_cell(8).center());
        for a in AttachmentKind::category(slot) {
            assert!(!menu.profiles.allows(menu.weapon, a));
        }
    }
    menu.handle_developer_click(
        menu.attachment_toggle_button(AttachmentSlot::Optic)
            .center(),
    );
    for i in [0, 2, 8] {
        menu.handle_developer_click(Menu::part_cell(i).center());
    }
    let Event::Apply(_, settings, _, _) = menu.handle_developer_click(APPLY.center()) else {
        panic!()
    };
    p.weapons = settings;
    let restored = crate::profile::Profile::unpack(&p.compress(), p.crc()).unwrap();
    for a in AttachmentKind::ALL {
        assert_eq!(
            restored.weapons.allows(WeaponKind::Frost, a),
            matches!(a, RedDot | Scope8)
        );
        assert!(restored.weapons.allows(WeaponKind::Rifle, a));
    }
    assert_eq!(AttachmentSlot::ALL.map(|s| s.index()), [0, 2, 1, 3, 4, 5]);
}

#[test]
fn gun_lab_menu() {
    use WeaponKind::*;
    let mut menu = Menu::new(Tuning::load(), Language::SimplifiedChinese);
    for w in [Carbine, Shotgun, Crossbow, Pistol, Rifle, Catalog2, Frost] {
        menu.weapon = w;
        let g = menu.gun().unwrap();
        for mode in FireMode::ALL {
            menu.draft.gun_mut(g).set_mode_enabled(mode, true);
        }
        let mut count = 0;
        for section in [
            Section::Ballistics,
            Section::Handling,
            Section::Modes,
            Section::RecoilSpread,
            Section::Sound,
        ] {
            menu.section = section;
            for (i, f) in menu.detail_fields().into_iter().enumerate() {
                menu.scroll_detail = 0.;
                let rect = menu.detail_controls(i, f).1;
                menu.scroll_detail =
                    (rect.y - REGION4_VIEW.y - 2.).clamp(0., menu.max_detail_scroll());
                let (minus, cell, plus, _) = menu.detail_controls(i, f);
                assert!(
                    cell.y >= REGION4_VIEW.y - 1.
                        && cell.bottom() <= REGION4_VIEW.bottom() + 1.
                        && plus.right() <= REGION4_VIEW.right() + 1.
                        && minus.x >= REGION4_VIEW.x - 1.
                );
                let old = menu.value(f);
                let v = if old > 0.1 { old * 0.63 } else { old + 0.31 };
                menu.edit = Some(Edit {
                    field: f,
                    input: v.to_string(),
                    replace: false,
                });
                menu.finish_edit();
                if menu.value(f) == old {
                    menu.set_value(f, old + 1.);
                }
                assert_ne!(menu.value(f), old, "{w:?} {}", f.label(menu.language));
                count += 1;
            }
        }
        let s = menu.gun_settings(g);
        for i in 0..6 {
            let point = s.curve.points[i];
            menu.drag_curve_point(g, i, plot_point(vec2(point.x, 0.35)));
            assert!((menu.gun_settings(g).curve.sample(point.x) - 0.35).abs() < 0.001);
        }
        restore_gun_tab(menu.draft.gun_mut(g), g, GunTab::Curve);
        for m in FireMode::ALL {
            menu.draft.gun_mut(g).set_mode_enabled(m, false);
            menu.section = Section::Modes;
            assert!(!menu.detail_fields().contains(&Setting::Rate(m)));
            menu.draft.gun_mut(g).set_mode_enabled(m, true);
        }
        for f in [Setting::AttackSound, Setting::ReloadSound] {
            let radius = menu.value(f);
            assert!(
                crate::sound_print::SoundKind::intensity_for_loudness(radius, radius - 1.)
                    .is_some()
            );
            assert!(
                crate::sound_print::SoundKind::intensity_for_loudness(radius, radius + 1.)
                    .is_none()
            );
        }
        assert_eq!(s[Field::Zoom], 2.);
        for tab in [
            GunTab::Ballistics,
            GunTab::Handling,
            GunTab::Modes,
            GunTab::RecoilSpread,
        ] {
            restore_gun_tab(menu.draft.gun_mut(g), g, tab);
        }
        let d = GunSettings::factory(g);
        for f in Field::ALL {
            if f != Field::Rate {
                assert_eq!(menu.gun_settings(g)[f], d[f], "{}", f.json_key());
            }
        }
        println!("{w:?} {count} edits, all visible and reset");
    }
}

#[test]
fn selector_icons_click_and_scroll() {
    for lang in [Language::English, Language::SimplifiedChinese] {
        let t = Tuning::default();
        let mut menu = Menu::new(t, lang);
        menu.open_developer(t, &WeaponProfiles::default(), TargetSettings::default());
        let mut count = 0;
        for (category, &(_, _, weapons)) in CATEGORIES.iter().enumerate() {
            menu.scroll_cat = (category as f32 * 73.).min(menu.max_cat_scroll());
            menu.handle_developer_click(menu.category_button(category).center());
            assert_eq!(menu.category, category);
            menu.scroll_weapons = 999.;
            menu.clamp_scrolls();
            assert_eq!(menu.scroll_weapons, menu.max_weapon_scroll());
            for (index, &weapon) in weapons.iter().enumerate().rev() {
                let cell = menu.weapon_button(index);
                assert_eq!((cell.w, cell.h), (51., 23.));
                assert!(cell.y >= REGION2_RECT.y && cell.bottom() <= REGION2_RECT.bottom());
                menu.handle_developer_click(cell.center());
                assert_eq!(menu.weapon, weapon);
                assert!(menu.sections().contains(&menu.section));
                menu.handle_developer_click(vec2(cell.x + 1., cell.y + 1.));
                assert_eq!(menu.weapon, weapon);
                count += 1;
            }
        }
        assert_eq!(count, WeaponKind::ALL.len());
        println!("{count} weapons, category scroll and selection OK");
    }
}
