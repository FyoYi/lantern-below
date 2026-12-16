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
        Self::Foregrip,
        Self::Optic,
        Self::Magazine,
        Self::Stock,
        Self::Tactical,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Muzzle, Language::English) => "MUZZLE",
            (Self::Muzzle, Language::SimplifiedChinese) => "枪口",
            (Self::Foregrip, Language::English) => "GRIP",
            (Self::Foregrip, Language::SimplifiedChinese) => "握把",
            (Self::Optic, Language::English) => "OPTIC",
            (Self::Optic, Language::SimplifiedChinese) => "瞄具",
            (Self::Magazine, Language::English) => "MAG",
            (Self::Magazine, Language::SimplifiedChinese) => "弹匣",
            (Self::Stock, Language::English) => "STOCK",
            (Self::Stock, Language::SimplifiedChinese) => "枪托",
            (Self::Tactical, Language::English) => "TACT",
            (Self::Tactical, Language::SimplifiedChinese) => "战术",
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
            (Self::Tactical, Language::SimplifiedChinese) => "战",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum AttachmentKind {
    MuzzleBrake = 0,
    VerticalGrip = 1,
}

impl AttachmentKind {
    pub const ALL: [Self; 2] = [Self::MuzzleBrake, Self::VerticalGrip];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn slot(self) -> AttachmentSlot {
        match self {
            Self::MuzzleBrake => AttachmentSlot::Muzzle,
            Self::VerticalGrip => AttachmentSlot::Foregrip,
        }
    }

    pub const fn name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::MuzzleBrake, Language::English) => "MUZZLE BRAKE",
            (Self::MuzzleBrake, Language::SimplifiedChinese) => "枪口制退器",
            (Self::VerticalGrip, Language::English) => "VERTICAL GRIP",
            (Self::VerticalGrip, Language::SimplifiedChinese) => "垂直握把",
        }
    }

    pub const fn short_name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::MuzzleBrake, Language::English) => "BRAKE",
            (Self::MuzzleBrake, Language::SimplifiedChinese) => "制退器",
            (Self::VerticalGrip, Language::English) => "V-GRIP",
            (Self::VerticalGrip, Language::SimplifiedChinese) => "直握把",
        }
    }

    pub const fn stat_hint(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::MuzzleBrake, Language::English) => "-15% RECOIL  -10% SPREAD",
            (Self::MuzzleBrake, Language::SimplifiedChinese) => "后坐力 -15%  散布 -10%",
            (Self::VerticalGrip, Language::English) => "-20% RECOIL",
            (Self::VerticalGrip, Language::SimplifiedChinese) => "后坐力 -20%",
        }
    }

    pub fn recoil_multiplier(self) -> f32 {
        match self {
            Self::MuzzleBrake => f32::from(crate::balance::combat_balance().brake_recoil) / 100.,
            Self::VerticalGrip => f32::from(crate::balance::combat_balance().grip_recoil) / 100.,
        }
    }

    pub fn spread_multiplier(self) -> f32 {
        match self {
            Self::MuzzleBrake => f32::from(crate::balance::combat_balance().brake_spread) / 100.,
            Self::VerticalGrip => f32::from(crate::balance::combat_balance().grip_spread) / 100.,
        }
    }

    pub const fn weight(self) -> u16 {
        match self {
            Self::MuzzleBrake => 8,
            Self::VerticalGrip => 10,
        }
    }

    pub const fn accent_color(self) -> Color {
        match self {
            Self::MuzzleBrake => Color::new(0.86, 0.72, 0.36, 1.0),
            Self::VerticalGrip => Color::new(0.46, 0.80, 0.64, 1.0),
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

    pub const fn get(&self, slot: AttachmentSlot) -> Option<AttachmentKind> {
        self.slots[slot.index()]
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

    pub fn recoil_multiplier(&self) -> f32 {
        let mut mult = 1.0;
        for kind in self.slots.into_iter().flatten() {
            mult *= kind.recoil_multiplier();
        }
        mult
    }

    pub fn spread_multiplier(&self) -> f32 {
        let mut mult = 1.0;
        for kind in self.slots.into_iter().flatten() {
            mult *= kind.spread_multiplier();
        }
        mult
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grip_and_brake_modifiers_stack_and_respect_slot_locks() {
        let mut kit = WeaponAttachments::new();
        let all_open = [true; ATTACHMENT_SLOTS];

        assert_eq!(kit.recoil_multiplier(), 1.0);
        assert_eq!(kit.spread_multiplier(), 1.0);

        assert_eq!(kit.install(AttachmentKind::VerticalGrip, all_open), Ok(None));
        assert!((kit.recoil_multiplier() - 0.80).abs() < 1e-5);
        assert!((kit.spread_multiplier() - 1.00).abs() < 1e-5);

        assert_eq!(kit.install(AttachmentKind::MuzzleBrake, all_open), Ok(None));
        assert!((kit.recoil_multiplier() - 0.68).abs() < 1e-5);
        assert!((kit.spread_multiplier() - 0.90).abs() < 1e-5);

        // Locked slot rejects installation without modifying existing items.
        let mut lock_muzzle = [true; ATTACHMENT_SLOTS];
        lock_muzzle[AttachmentSlot::Muzzle.index()] = false;
        assert_eq!(
            kit.install(AttachmentKind::MuzzleBrake, lock_muzzle),
            Err(AttachmentKind::MuzzleBrake)
        );
        assert_eq!(kit.get(AttachmentSlot::Muzzle), Some(AttachmentKind::MuzzleBrake));
    }
}
