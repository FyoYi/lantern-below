use crate::localization::Language;
use crate::sim_math::Color;

pub const ATTACHMENT_SLOTS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum AttachmentSlot {
    Muzzle = 0,
    Foregrip = 1,
    Optic = 2,
    Magazine = 3,
    Stock = 4,
    Tactical = 5,
}

impl AttachmentSlot {
    pub const ALL: [Self; ATTACHMENT_SLOTS] = [
        Self::Muzzle,
        Self::Optic,
        Self::Foregrip,
        Self::Magazine,
        Self::Stock,
        Self::Tactical,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn display_index(self) -> usize {
        Self::ALL.iter().position(|&v| v == self).unwrap()
    }
    pub const fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Muzzle, Language::English) => "MUZZLE",
            (Self::Muzzle, Language::SimplifiedChinese) => "枪口",
            (Self::Foregrip, Language::English) => "GRIP",
            (Self::Foregrip, Language::SimplifiedChinese) => "握把",
            (Self::Optic, Language::English) => "OPTIC",
            (Self::Optic, Language::SimplifiedChinese) => "倍镜",
            (Self::Magazine, Language::English) => "MAG",
            (Self::Magazine, Language::SimplifiedChinese) => "弹匣",
            (Self::Stock, Language::English) => "STOCK",
            (Self::Stock, Language::SimplifiedChinese) => "枪托",
            (Self::Tactical, Language::English) => "UNDER",
            (Self::Tactical, Language::SimplifiedChinese) => "下挂",
        }
    }

    pub const fn short_label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Muzzle, Language::English) => "MZ",
            (Self::Muzzle, Language::SimplifiedChinese) => "口",
            (Self::Foregrip, Language::English) => "GR",
            (Self::Foregrip, Language::SimplifiedChinese) => "握",
            (Self::Optic, Language::English) => "OP",
            (Self::Optic, Language::SimplifiedChinese) => "瞄",
            (Self::Magazine, Language::English) => "MG",
            (Self::Magazine, Language::SimplifiedChinese) => "匣",
            (Self::Stock, Language::English) => "ST",
            (Self::Stock, Language::SimplifiedChinese) => "托",
            (Self::Tactical, Language::English) => "TC",
            (Self::Tactical, Language::SimplifiedChinese) => "挂",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum AttachmentKind {
    MuzzleBrake,
    VerticalGrip,
    Suppressor,
    RedDot,
    Scope4,
    Scope8,
    Extended,
    Quick,
    Stock,
    Laser,
    FlashHider,
    Choke,
    Scope2,
    AngledGrip,
    LightGrip,
    LightStock,
}
pub type AttachmentProperties = AttachmentTuning;

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(transparent)]
pub struct AttachmentTuning(pub [f32; 26]);
pub const FIELDS: [(&str, &str, &str, f32, f32, bool); 26] = [
    ("aim_time_pct", "AIM TIME", "举镜", -60.0, 120.0, false),
    (
        "reload_time_pct",
        "RELOAD TIME",
        "整匣换弹",
        -60.0,
        120.0,
        false,
    ),
    (
        "round_load_pct",
        "ROUND LOAD",
        "单颗装填",
        -60.0,
        120.0,
        false,
    ),
    (
        "draw_stow_pct",
        "DRAW STOW",
        "切枪收枪",
        -60.0,
        120.0,
        false,
    ),
    (
        "move_scale_pct",
        "MOVE SCALE",
        "持枪移速",
        -40.0,
        40.0,
        true,
    ),
    ("ads_move_pct", "ADS MOVE", "开镜移速", -50.0, 50.0, true),
    (
        "reload_move_pct",
        "RELOAD MOVE",
        "换弹移速",
        -50.0,
        50.0,
        true,
    ),
    ("ads_turn_pct", "ADS TURN", "开镜转速", -60.0, 60.0, true),
    ("recoil_pct", "RECOIL", "后坐力", -70.0, 100.0, false),
    (
        "camera_shake_pct",
        "CAMERA SHAKE",
        "镜头抖动",
        -70.0,
        100.0,
        false,
    ),
    ("recovery_pct", "RECOVERY", "后坐恢复", -50.0, 100.0, true),
    ("stability_pct", "STABILITY", "受击稳定", -60.0, 100.0, true),
    (
        "muzzle_spread_pct",
        "MUZZLE SPREAD",
        "固有扩散",
        -70.0,
        100.0,
        false,
    ),
    (
        "hip_spread_pct",
        "HIP SPREAD",
        "腰射扩散",
        -70.0,
        100.0,
        false,
    ),
    (
        "ads_spread_pct",
        "ADS SPREAD",
        "开镜扩散",
        -70.0,
        100.0,
        false,
    ),
    (
        "move_spread_pct",
        "MOVE SPREAD",
        "移动扩散",
        -70.0,
        100.0,
        false,
    ),
    ("bloom_pct", "BLOOM", "连射膨胀", -70.0, 100.0, false),
    ("decay_pct", "DECAY", "散布恢复", -50.0, 100.0, true),
    (
        "mag_capacity_pct",
        "MAG CAPACITY",
        "弹匣容量",
        -50.0,
        150.0,
        true,
    ),
    ("range_pct", "RANGE", "射程", -40.0, 80.0, true),
    ("speed_pct", "SPEED", "弹速", -40.0, 80.0, true),
    ("aim_look_px", "AIM LOOK PX", "前探px", 0.0, 240.0, true),
    ("zoom_delta", "ZOOM DELTA", "倍率", -0.4, 1.0, true),
    ("flash_pct", "FLASH", "火光", -100.0, 100.0, false),
    (
        "attack_sound_pct",
        "ATTACK SOUND",
        "枪声",
        -100.0,
        100.0,
        false,
    ),
    (
        "reload_sound_pct",
        "RELOAD SOUND",
        "换弹声",
        -100.0,
        100.0,
        false,
    ),
];
impl AttachmentTuning {
    pub fn handling(&self) -> f32 {
        (self.0[4..8].iter().sum::<f32>() - self.0[..4].iter().sum::<f32>()) / 8.
    }
    pub fn summary(&self, lang: Language, good: bool) -> String {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(i, &v)| {
                let (_, en, zh, _, _, up) = FIELDS[i];
                (v != 0. && (v > 0.) == (up == good)).then(|| {
                    format!(
                        "{}{:+}{}",
                        lang.text(en, zh),
                        v,
                        match i {
                            21 | 22 => "",
                            _ => "%",
                        }
                    )
                })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct AttachmentProfiles(pub Box<[AttachmentTuning; 16]>);
use crate::json_io::JsonValue as J;
impl Default for AttachmentProfiles {
    fn default() -> Self {
        Self(Box::new([
            AttachmentTuning([
                6.0, 0.0, 0.0, 6.0, -2.0, 0.0, 0.0, 0.0, -22.0, -18.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                -10.0, -20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 35.0, 18.0, 0.0,
            ]), // MuzzleBrake
            AttachmentTuning([
                10.0, 0.0, 0.0, 8.0, -3.0, 0.0, 0.0, 0.0, -22.0, -16.0, 10.0, 0.0, 0.0, 0.0, 0.0,
                0.0, -16.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]), // VerticalGrip
            AttachmentTuning([
                14.0, 6.0, 0.0, 14.0, -4.0, 0.0, 0.0, 0.0, -8.0, 0.0, 0.0, 0.0, -5.0, 0.0, 0.0,
                0.0, -6.0, 0.0, 0.0, 0.0, -10.0, 0.0, 0.0, -100.0, -60.0, 0.0,
            ]), // Suppressor
            AttachmentTuning([
                -18.0, 0.0, 0.0, -4.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -8.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 28.0, 0.0, 0.0, 0.0, 0.0,
            ]), // RedDot
            AttachmentTuning([
                16.0, 0.0, 0.0, 12.0, -4.0, -10.0, 0.0, -18.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -22.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 105.0, 0.0, 0.0, 0.0, 0.0,
            ]), // Scope4
            AttachmentTuning([
                26.0, 0.0, 0.0, 18.0, -6.0, -22.0, 0.0, -30.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -28.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 170.0, 0.0, 0.0, 0.0, 0.0,
            ]), // Scope8
            AttachmentTuning([
                10.0, 16.0, 10.0, 10.0, -4.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 35.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]), // Extended
            AttachmentTuning([
                -6.0, -26.0, -22.0, -6.0, 0.0, 0.0, 15.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 15.0,
            ]), // Quick
            AttachmentTuning([
                4.0, 0.0, 0.0, 4.0, -2.0, 0.0, 0.0, 0.0, -14.0, 0.0, 18.0, 18.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]), // Stock
            AttachmentTuning([
                -12.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -5.0, -30.0, 0.0,
                -20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]), // Laser
            AttachmentTuning([
                4.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, -10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                -8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -100.0, -15.0, 0.0,
            ]), // FlashHider
            AttachmentTuning([
                10.0, 0.0, 0.0, 10.0, -3.0, 0.0, 0.0, 0.0, 16.0, 0.0, 0.0, 0.0, -35.0, 0.0, 0.0,
                12.0, 0.0, 0.0, 0.0, 12.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0,
            ]), // Choke
            AttachmentTuning([
                9.0, 0.0, 0.0, 6.0, -2.0, 0.0, 0.0, -8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -16.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 60.0, 0.0, 0.0, 0.0, 0.0,
            ]), // Scope2
            AttachmentTuning([
                -22.0, 0.0, 0.0, -15.0, 0.0, 12.0, 0.0, 10.0, -6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]), // AngledGrip
            AttachmentTuning([
                -10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 20.0, 0.0, 0.0, -22.0,
                0.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]), // LightGrip
            AttachmentTuning([
                -16.0, 0.0, 0.0, -20.0, 8.0, 16.0, 0.0, 0.0, 10.0, 12.0, 0.0, -12.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            ]), // LightStock
        ]))
    }
}
thread_local! {static LOCAL:std::cell::RefCell<AttachmentProfiles>=Default::default();}
impl AttachmentProfiles {
    pub fn local() -> Self {
        LOCAL.with_borrow(Clone::clone)
    }
    pub fn activate(&self) {
        LOCAL.set(self.clone())
    }
    pub fn load() -> Self {
        let mut p = Self::default();
        if let Ok(s) =
            std::fs::read_to_string(crate::balance::config_root().join("attachments.json"))
        {
            if let Some(v) = J::parse(&s) {
                let _ = p.overlay(&v);
            }
        }
        p
    }
    pub fn json(&self) -> J {
        J::Object(
            AttachmentKind::ALL
                .map(|a| {
                    (
                        format!("{a:?}"),
                        J::Object(
                            FIELDS
                                .iter()
                                .zip(self.0[a.index()].0)
                                .map(|(f, v)| (f.0.into(), J::Number(v as f64)))
                                .collect(),
                        ),
                    )
                })
                .into(),
        )
    }
    pub fn overlay(&mut self, v: &J) -> Option<()> {
        let J::Object(_) = v else { return None };
        for a in AttachmentKind::ALL {
            if let Some(row) = v.get(&format!("{a:?}")) {
                let J::Object(_) = row else { return None };
                for (i, (key, _, _, lo, hi, _)) in FIELDS.into_iter().enumerate() {
                    if let Some(x) = row.get(key) {
                        let n = x.as_f32()?;
                        if !(lo..=hi).contains(&n) {
                            return None;
                        }
                        self.0[a.index()].0[i] = n;
                    }
                }
            }
        }
        Some(())
    }
}
#[derive(Clone, Copy, Debug)]
pub struct AttachmentEffects {
    pub aim_time: f32,
    pub reload_time: f32,
    pub round_load: f32,
    pub draw_stow: f32,
    pub move_scale: f32,
    pub ads_move: f32,
    pub reload_move: f32,
    pub ads_turn: f32,
    pub recoil: f32,
    pub camera_shake: f32,
    pub recovery: f32,
    pub stability: f32,
    pub muzzle_spread: f32,
    pub hip_spread: f32,
    pub ads_spread: f32,
    pub move_spread: f32,
    pub bloom: f32,
    pub decay: f32,
    pub mag_capacity: f32,
    pub range: f32,
    pub speed: f32,
    pub aim_look_px: f32,
    pub zoom_delta: f32,
    pub flash: f32,
    pub attack_sound: f32,
    pub reload_sound: f32,
}
impl AttachmentEffects {
    pub fn capacity(self, base: u8) -> u8 {
        if base == 0 {
            return 0;
        }
        let cap = (base as f32 * self.mag_capacity).round() as u8;
        if self.mag_capacity > 1. {
            cap.max(base.saturating_add(if (3..=8).contains(&base) { 2 } else { 1 }))
        } else {
            cap.max(1)
        }
    }
    pub fn flash(self) -> f32 {
        if self.flash <= 0.01 { 0. } else { self.flash }
    }
}
impl AttachmentKind {
    pub const ALL: [Self; 16] = [
        Self::MuzzleBrake,
        Self::VerticalGrip,
        Self::Suppressor,
        Self::RedDot,
        Self::Scope4,
        Self::Scope8,
        Self::Extended,
        Self::Quick,
        Self::Stock,
        Self::Laser,
        Self::FlashHider,
        Self::Choke,
        Self::Scope2,
        Self::AngledGrip,
        Self::LightGrip,
        Self::LightStock,
    ];
    pub const fn index(self) -> usize {
        self as usize
    }
    pub const fn bit(self) -> u16 {
        1 << self.index()
    }
    pub const fn slot(self) -> AttachmentSlot {
        match self {
            Self::MuzzleBrake => AttachmentSlot::Muzzle,
            Self::VerticalGrip => AttachmentSlot::Foregrip,
            Self::Suppressor => AttachmentSlot::Muzzle,
            Self::RedDot => AttachmentSlot::Optic,
            Self::Scope4 => AttachmentSlot::Optic,
            Self::Scope8 => AttachmentSlot::Optic,
            Self::Extended => AttachmentSlot::Magazine,
            Self::Quick => AttachmentSlot::Magazine,
            Self::Stock => AttachmentSlot::Stock,
            Self::FlashHider => AttachmentSlot::Muzzle,
            Self::Choke => AttachmentSlot::Muzzle,
            Self::Scope2 => AttachmentSlot::Optic,
            Self::AngledGrip => AttachmentSlot::Foregrip,
            Self::LightGrip => AttachmentSlot::Foregrip,
            Self::LightStock => AttachmentSlot::Stock,
            Self::Laser => AttachmentSlot::Tactical,
        }
    }
    pub fn category(slot: AttachmentSlot) -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(move |a| a.slot() == slot)
    }
    pub const fn name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::LightStock, Language::English) => "FOLDER",
            (Self::LightStock, _) => "轻型折叠托",
            (Self::LightGrip, Language::English) => "LIGHT GRIP",
            (Self::LightGrip, _) => "轻型握把",
            (Self::AngledGrip, Language::English) => "ANGLED",
            (Self::AngledGrip, _) => "直角握把",
            (Self::Scope2, Language::English) => "2X",
            (Self::Scope2, _) => "2倍镜",
            (Self::Choke, Language::English) => "CHOKE",
            (Self::Choke, _) => "收束器",
            (Self::FlashHider, Language::English) => "HIDER",
            (Self::FlashHider, _) => "消焰器",
            (Self::MuzzleBrake, Language::English) => "BRAKE",
            (Self::MuzzleBrake, Language::SimplifiedChinese) => "枪口制退器",
            (Self::VerticalGrip, Language::English) => "GRIP",
            (Self::VerticalGrip, Language::SimplifiedChinese) => "垂直握把",
            (Self::Suppressor, Language::English) => "SUPPRESSOR",
            (Self::Suppressor, Language::SimplifiedChinese) => "消音枪管",
            (Self::RedDot, Language::English) => "RED DOT",
            (Self::RedDot, Language::SimplifiedChinese) => "红点瞄准镜",
            (Self::Scope4, Language::English) => "4X",
            (Self::Scope4, Language::SimplifiedChinese) => "4倍镜",
            (Self::Scope8, Language::English) => "8X",
            (Self::Scope8, Language::SimplifiedChinese) => "8倍镜",
            (Self::Extended, Language::English) => "EXT MAG",
            (Self::Extended, Language::SimplifiedChinese) => "扩容弹匣",
            (Self::Quick, Language::English) => "QUICK MAG",
            (Self::Quick, Language::SimplifiedChinese) => "快速弹匣",
            (Self::Stock, Language::English) => "STOCK",
            (Self::Stock, Language::SimplifiedChinese) => "枪托",
            (Self::Laser, Language::English) => "RED LASER",
            (Self::Laser, Language::SimplifiedChinese) => "红镭射",
        }
    }
    pub const fn short_name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::LightStock, Language::English) => "FOLDER",
            (Self::LightStock, _) => "折叠",
            (Self::LightGrip, Language::English) => "LIGHT GRIP",
            (Self::LightGrip, _) => "轻握",
            (Self::AngledGrip, Language::English) => "ANGLED",
            (Self::AngledGrip, _) => "直角",
            (Self::Scope2, Language::English) => "2X",
            (Self::Scope2, _) => "2倍",
            (Self::Choke, Language::English) => "CHOKE",
            (Self::Choke, _) => "收束",
            (Self::FlashHider, Language::English) => "HIDER",
            (Self::FlashHider, _) => "消焰",
            (Self::MuzzleBrake, Language::English) => "BRAKE",
            (Self::MuzzleBrake, Language::SimplifiedChinese) => "制退",
            (Self::VerticalGrip, Language::English) => "GRIP",
            (Self::VerticalGrip, Language::SimplifiedChinese) => "握把",
            (Self::Suppressor, Language::English) => "SUPP",
            (Self::Suppressor, Language::SimplifiedChinese) => "消音",
            (Self::RedDot, Language::English) => "DOT",
            (Self::RedDot, Language::SimplifiedChinese) => "红点",
            (Self::Scope4, Language::English) => "4X",
            (Self::Scope4, Language::SimplifiedChinese) => "4倍",
            (Self::Scope8, Language::English) => "8X",
            (Self::Scope8, Language::SimplifiedChinese) => "8倍",
            (Self::Extended, Language::English) => "EXT",
            (Self::Extended, Language::SimplifiedChinese) => "扩容",
            (Self::Quick, Language::English) => "QUICK",
            (Self::Quick, Language::SimplifiedChinese) => "快扩",
            (Self::Stock, Language::English) => "STOCK",
            (Self::Stock, Language::SimplifiedChinese) => "枪托",
            (Self::Laser, Language::English) => "LASER",
            (Self::Laser, Language::SimplifiedChinese) => "镭射",
        }
    }

    pub fn tuning(self) -> AttachmentTuning {
        crate::profile::current(|p| p.attachments.0[self.index()])
            .unwrap_or_else(|| LOCAL.with_borrow(|p| p.0[self.index()]))
    }
    pub fn stat_hint(self, lang: Language) -> String {
        let t = self.tuning();
        format!("{} {}", t.summary(lang, true), t.summary(lang, false))
    }
    pub const fn muzzle_extension_px(self) -> f32 {
        match self {
            Self::Choke => 4.,
            Self::FlashHider => 5.,
            Self::MuzzleBrake => 8.0,
            Self::Suppressor => 11.0,
            _ => 0.0,
        }
    }

    pub const fn weight(self) -> u16 {
        if matches!(self, Self::VerticalGrip) {
            10
        } else {
            8
        }
    }
    pub const fn accent_color(self) -> Color {
        match self {
            Self::Laser | Self::RedDot => Color::new(1., 0.28, 0.24, 1.),
            Self::VerticalGrip | Self::Quick => Color::new(0.46, 0.80, 0.64, 1.),
            _ => Color::new(0.86, 0.72, 0.36, 1.),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WeaponAttachments {
    pub slots: [Option<AttachmentKind>; ATTACHMENT_SLOTS],
}

impl WeaponAttachments {
    pub const fn new() -> Self {
        Self {
            slots: [None; ATTACHMENT_SLOTS],
        }
    }

    pub fn suppressed(&self) -> bool {
        self.get(AttachmentSlot::Muzzle) == Some(AttachmentKind::Suppressor)
    }

    pub const fn get(&self, slot: AttachmentSlot) -> Option<AttachmentKind> {
        self.slots[slot.index()]
    }

    pub fn effects(&self) -> AttachmentEffects {
        let mut out = [1.; 26];
        out[21] = 0.;
        out[22] = 0.;
        for a in self.slots.into_iter().flatten() {
            for (i, v) in a.tuning().0.into_iter().enumerate() {
                if matches!(i, 21 | 22) {
                    out[i] += v
                } else {
                    out[i] *= 1. + v / 100.;
                }
            }
        }
        for (i, v) in out.iter_mut().enumerate() {
            if !matches!(i, 21 | 22) {
                *v = v.clamp(if i >= 23 { 0. } else { 0.05 }, 8.);
            }
        }
        AttachmentEffects {
            aim_time: out[0],
            reload_time: out[1],
            round_load: out[2],
            draw_stow: out[3],
            move_scale: out[4],
            ads_move: out[5],
            reload_move: out[6],
            ads_turn: out[7],
            recoil: out[8],
            camera_shake: out[9],
            recovery: out[10],
            stability: out[11],
            muzzle_spread: out[12],
            hip_spread: out[13],
            ads_spread: out[14],
            move_spread: out[15],
            bloom: out[16],
            decay: out[17],
            mag_capacity: out[18],
            range: out[19],
            speed: out[20],
            aim_look_px: out[21],
            zoom_delta: out[22],
            flash: out[23],
            attack_sound: out[24],
            reload_sound: out[25],
        }
    }
    pub(crate) fn detach_invalid(
        &mut self,
        w: crate::weapon::WeaponKind,
        p: &crate::weapon_settings::WeaponProfiles,
        out: &mut Vec<AttachmentKind>,
    ) {
        for slot in AttachmentSlot::ALL {
            if let Some(a) = self.get(slot)
                && (slot != a.slot() || !p.allows(w, a))
            {
                self.remove(slot);
                out.push(a);
            }
        }
    }
    pub fn install(
        &mut self,
        item: AttachmentKind,
        slot_enabled: [bool; ATTACHMENT_SLOTS],
    ) -> Result<Option<AttachmentKind>, AttachmentKind> {
        let idx = item.slot().index();
        if !slot_enabled[idx] {
            return Err(item);
        }
        Ok(self.slots[idx].replace(item))
    }

    pub const fn muzzle_extension_px(self) -> f32 {
        match self.slots[AttachmentSlot::Muzzle.index()] {
            Some(a) => a.muzzle_extension_px(),
            None => 0.0,
        }
    }

    pub const fn is_suppressed(self) -> bool {
        matches!(
            self.slots[AttachmentSlot::Muzzle.index()],
            Some(AttachmentKind::Suppressor)
        )
    }

    pub fn remove(&mut self, slot: AttachmentSlot) -> Option<AttachmentKind> {
        self.slots[slot.index()].take()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_stack_and_limits() {
        use AttachmentKind::*;
        let mut p = crate::profile::Profile::factory();
        let mut kit = WeaponAttachments::new();
        for a in [FlashHider, Scope2, LightGrip, Quick, LightStock, Laser] {
            kit.install(a, [true; 6]).unwrap();
            p.attachments.0[a.index()].0 = [0.; 26];
            p.attachments.0[a.index()].0[18] = -50.;
            p.attachments.0[a.index()].0[21] = 20.;
            p.attachments.0[a.index()].0[22] = -0.4;
        }
        let mut p2 = p.clone();
        p2.attachments.0[FlashHider.index()].0[23] = -99.;
        let base = p.tuning.carbine;
        use crate::gun_settings::Field::*;
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let fit = base.fitted(kit.effects());
        assert_eq!(fit[Zoom], 0.65);
        assert_eq!(fit[AimLook], base[AimLook] + 120.);
        assert_eq!(fit[Recoil], base[Recoil]);
        assert!(fit.capacity() > 0 && fit.capacity() < base.capacity());
        for a in kit.slots.iter().flatten() {
            p2.attachments.0[a.index()].0[22] = 1.;
        }
        let _host = crate::profile::enter(Some(std::sync::Arc::new(p2)));
        assert_eq!(base.fitted(kit.effects())[Zoom], 2.5);
        assert_eq!(kit.effects().flash(), 0.);
    }

    #[test]
    fn category_replacement_and_locks() {
        let mut kit = WeaponAttachments::new();
        let all_open = [true; ATTACHMENT_SLOTS];

        assert_eq!(
            kit.install(AttachmentKind::VerticalGrip, all_open),
            Ok(None)
        );

        assert_eq!(kit.install(AttachmentKind::MuzzleBrake, all_open), Ok(None));

        // Locked slot rejects installation without modifying existing items.
        let mut lock_muzzle = [true; ATTACHMENT_SLOTS];
        lock_muzzle[AttachmentSlot::Muzzle.index()] = false;
        assert_eq!(
            kit.install(AttachmentKind::MuzzleBrake, lock_muzzle),
            Err(AttachmentKind::MuzzleBrake)
        );
        assert_eq!(
            kit.get(AttachmentSlot::Muzzle),
            Some(AttachmentKind::MuzzleBrake)
        );
    }
}
