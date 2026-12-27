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
}
#[derive(Clone, Copy, Default)]
pub struct AttachmentProperties {}

#[derive(Clone, Copy, Debug)]
pub struct AttachmentEffects {
    pub recoil_mult: f32,
    pub spread_mult: f32,
    pub sound_mult: f32,
    pub reload_mult: f32,
    pub aim_time_mult: f32,
    pub aim_look_bonus: f32,
    pub extended_mag: bool,
}

impl Default for AttachmentEffects {
    fn default() -> Self {
        Self {
            recoil_mult: 1.0,
            spread_mult: 1.0,
            sound_mult: 1.0,
            reload_mult: 1.0,
            aim_time_mult: 1.0,
            aim_look_bonus: 0.0,
            extended_mag: false,
        }
    }
}

impl AttachmentEffects {
    pub fn extra_rounds(self, base_cap: u8) -> u8 {
        if !self.extended_mag || base_cap == 0 {
            return 0;
        }
        if base_cap <= 2 {
            1
        } else if base_cap <= 8 {
            2
        } else {
            ((f32::from(base_cap) * 0.30).round() as u8).clamp(3, 10)
        }
    }
}

impl AttachmentKind {
    pub const ALL: [Self; 10] = [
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
            Self::Laser => AttachmentSlot::Tactical,
        }
    }
    pub fn category(slot: AttachmentSlot) -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(move |a| a.slot() == slot)
    }
    pub const fn name(self, lang: Language) -> &'static str {
        match (self, lang) {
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
    pub const fn stat_hint(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::MuzzleBrake, Language::English) => "-15% RECOIL · -8% SPREAD",
            (Self::MuzzleBrake, Language::SimplifiedChinese) => "-15% 后坐 · -8% 散布",
            (Self::VerticalGrip, Language::English) => "-18% RECOIL · -10% SPREAD",
            (Self::VerticalGrip, Language::SimplifiedChinese) => "-18% 后坐 · -10% 散布",
            (Self::Suppressor, Language::English) => "-55% SOUND · -6% SPREAD",
            (Self::Suppressor, Language::SimplifiedChinese) => "-55% 枪声 · -6% 散布",
            (Self::RedDot, Language::English) => "-15% ADS · +24PX LOOK",
            (Self::RedDot, Language::SimplifiedChinese) => "-15% 举镜 · +24px 视野",
            (Self::Scope4, Language::English) => "+72PX ADS LOOK",
            (Self::Scope4, Language::SimplifiedChinese) => "+72px 开镜视野",
            (Self::Scope8, Language::English) => "+135PX ADS LOOK",
            (Self::Scope8, Language::SimplifiedChinese) => "+135px 开镜视野",
            (Self::Extended, Language::English) => "+30% MAG · +12% RELOAD",
            (Self::Extended, Language::SimplifiedChinese) => "+30% 弹容 · +12% 换弹",
            (Self::Quick, Language::English) => "-22% RELOAD TIME",
            (Self::Quick, Language::SimplifiedChinese) => "-22% 换弹时间",
            (Self::Stock, Language::English) => "-12% RECOIL · -12% ADS",
            (Self::Stock, Language::SimplifiedChinese) => "-12% 后坐 · -12% 举镜",
            (Self::Laser, Language::English) => "-15% SPREAD",
            (Self::Laser, Language::SimplifiedChinese) => "-15% 枪口散布",
        }
    }
    pub const fn effects(self) -> AttachmentEffects {
        let mut e = AttachmentEffects {
            recoil_mult: 1.0,
            spread_mult: 1.0,
            sound_mult: 1.0,
            reload_mult: 1.0,
            aim_time_mult: 1.0,
            aim_look_bonus: 0.0,
            extended_mag: false,
        };
        match self {
            Self::MuzzleBrake => {
                e.recoil_mult = 0.85;
                e.spread_mult = 0.92;
            }
            Self::VerticalGrip => {
                e.recoil_mult = 0.82;
                e.spread_mult = 0.90;
            }
            Self::Suppressor => {
                e.sound_mult = 0.45;
                e.spread_mult = 0.94;
            }
            Self::RedDot => {
                e.aim_time_mult = 0.85;
                e.aim_look_bonus = 24.0;
            }
            Self::Scope4 => {
                e.aim_look_bonus = 72.0;
            }
            Self::Scope8 => {
                e.aim_look_bonus = 135.0;
            }
            Self::Extended => {
                e.extended_mag = true;
                e.reload_mult = 1.12;
            }
            Self::Quick => {
                e.reload_mult = 0.78;
            }
            Self::Stock => {
                e.recoil_mult = 0.88;
                e.aim_time_mult = 0.88;
            }
            Self::Laser => {
                e.spread_mult = 0.85;
            }
        }
        e
    }
    pub const fn muzzle_extension_px(self) -> f32 {
        match self {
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
        let mut out = AttachmentEffects::default();
        for a in self.slots.into_iter().flatten() {
            let e = a.effects();
            out.recoil_mult *= e.recoil_mult;
            out.spread_mult *= e.spread_mult;
            out.sound_mult *= e.sound_mult;
            out.reload_mult *= e.reload_mult;
            out.aim_time_mult *= e.aim_time_mult;
            out.aim_look_bonus += e.aim_look_bonus;
            out.extended_mag |= e.extended_mag;
        }
        out.recoil_mult = out.recoil_mult.clamp(0.45, 1.5);
        out.spread_mult = out.spread_mult.clamp(0.45, 1.5);
        out.sound_mult = out.sound_mult.clamp(0.35, 1.0);
        out.reload_mult = out.reload_mult.clamp(0.55, 1.5);
        out.aim_time_mult = out.aim_time_mult.clamp(0.60, 1.5);
        out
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
