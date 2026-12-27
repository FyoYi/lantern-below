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
        self.name(lang)
    }
    pub const fn stat_hint(self, lang: Language) -> &'static str {
        match lang {
            Language::English => "COSMETIC ONLY",
            _ => "仅外观 · 暂无属性",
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
