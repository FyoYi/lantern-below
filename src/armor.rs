use crate::localization::Language;
use crate::weapon::HEALTH_UNITS_PER_POINT;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum ArmorLevel {
    #[default]
    None = 0,
    Lv1 = 1,
    Lv2 = 2,
    Lv3 = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageSource {
    Bullet,
    Bolt,
    Melee,
    Throwable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct ArmorState {
    pub level: ArmorLevel,
    pub durability_units: u32,
}

impl DamageSource {
    pub fn projectile(kind: crate::weapon::WeaponKind) -> Self {
        if kind == crate::weapon::WeaponKind::Crossbow { Self::Bolt } else { Self::Bullet }
    }
}

impl ArmorLevel {
    pub const ALL_VESTS: [Self; 3] = [Self::Lv1, Self::Lv2, Self::Lv3];

    pub const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Lv1,
            2 => Self::Lv2,
            3 => Self::Lv3,
            0 => Self::None,
            _ => Self::Lv3,
        }
    }

    pub const fn tier(self) -> u8 {
        self as u8
    }

    pub fn max_durability_units(self) -> u32 {
        crate::balance::combat_balance().armor_durability_points[self.tier() as usize]
            * u32::from(HEALTH_UNITS_PER_POINT)
    }

    pub fn bullet_reduction_pct(self) -> u32 {
        crate::balance::combat_balance().armor_bullet_reduction_pct[self.tier() as usize]
    }

    pub fn reduction_pct(self, source: DamageSource) -> u32 {
        let bal = crate::balance::combat_balance();
        let idx = self.tier() as usize;
        match source {
            DamageSource::Bullet => bal.armor_bullet_reduction_pct[idx],
            DamageSource::Bolt | DamageSource::Melee => bal.armor_melee_reduction_pct[idx],
            DamageSource::Throwable => bal.armor_throwable_reduction_pct[idx],
        }
    }

    pub const fn name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::None, Language::English) => "No Armor",
            (Self::None, Language::SimplifiedChinese) => "无护甲",
            (Self::Lv1, Language::English) => "Lv.1 Armor",
            (Self::Lv1, Language::SimplifiedChinese) => "1级护甲",
            (Self::Lv2, Language::English) => "Lv.2 Armor",
            (Self::Lv2, Language::SimplifiedChinese) => "2级护甲",
            (Self::Lv3, Language::English) => "Lv.3 Armor",
            (Self::Lv3, Language::SimplifiedChinese) => "3级护甲",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Lv1 => "1",
            Self::Lv2 => "2",
            Self::Lv3 => "3",
        }
    }
}

impl ArmorState {
    pub const NONE: Self = Self {
        level: ArmorLevel::None,
        durability_units: 0,
    };

    pub fn from_level(level: ArmorLevel) -> Self {
        Self {
            level,
            durability_units: level.max_durability_units(),
        }
    }

    pub const fn is_intact(self) -> bool {
        !matches!(self.level, ArmorLevel::None) && self.durability_units > 0
    }

    pub fn durability_ratio(self) -> f32 {
        if !self.is_intact() {
            return 0.0;
        }
        let max = self.level.max_durability_units().max(1);
        (self.durability_units as f32 / max as f32).clamp(0.0, 1.0)
    }

    pub fn is_upgrade_over(self, current: Self) -> bool {
        self.is_intact()
            && (!current.is_intact()
                || self.level > current.level
                || (self.level == current.level && self.durability_units > current.durability_units))
    }

    /// Applies incoming raw damage units against the armor vest, returning `(hp_damage, absorbed)`.
    pub fn absorb(&mut self, raw_units: u32, source: DamageSource) -> (u32, u32) {
        if !self.is_intact() || raw_units == 0 {
            return (raw_units, 0);
        }
        let pct = self.level.reduction_pct(source);
        if pct == 0 {
            return (raw_units, 0);
        }
        let desired = ((u64::from(raw_units) * u64::from(pct) + 50) / 100) as u32;
        let absorbed = desired.min(self.durability_units).min(raw_units);
        self.durability_units -= absorbed;
        if self.durability_units == 0 {
            self.level = ArmorLevel::None;
        }
        (raw_units - absorbed, absorbed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armor_tiers_reduce_bullet_damage_and_deduct_absorbed_durability() {
        let mut lv1 = ArmorState::from_level(ArmorLevel::Lv1);
        assert_eq!(lv1.durability_units, 10000);
        assert_eq!(lv1.absorb(1000, DamageSource::Bullet), (700, 300));
        assert_eq!(lv1.level, ArmorLevel::Lv1);
        assert_eq!(lv1.durability_units, 9700);

        let mut lv2 = ArmorState::from_level(ArmorLevel::Lv2);
        assert_eq!(lv2.durability_units, 10000);
        assert_eq!(lv2.absorb(1000, DamageSource::Bullet), (550, 450));
        assert_eq!(lv2.durability_units, 9550);

        let mut lv3 = ArmorState::from_level(ArmorLevel::Lv3);
        assert_eq!(lv3.durability_units, 10000);
        assert_eq!(lv3.absorb(1000, DamageSource::Bullet), (400, 600));
        assert_eq!(lv3.durability_units, 9400);
    }

    #[test]
    fn armor_caps_absorption_at_remaining_durability_and_breaks() {
        let mut vest = ArmorState {
            level: ArmorLevel::Lv1,
            durability_units: 150,
        };
        assert_eq!(vest.absorb(1000, DamageSource::Bullet), (850, 150));
        assert_eq!(vest.level, ArmorLevel::None);
        assert_eq!(vest.durability_units, 0);
        assert!(!vest.is_intact());
        assert_eq!(vest.absorb(500, DamageSource::Bullet), (500, 0));
    }

    #[test]
    fn melee_and_throwables_apply_partial_armor_reduction() {
        let mut lv1 = ArmorState::from_level(ArmorLevel::Lv1);
        assert_eq!(lv1.absorb(1000, DamageSource::Melee), (850, 150));
        assert_eq!(lv1.durability_units, 9850);
        assert_eq!(lv1.absorb(1000, DamageSource::Throwable), (900, 100));
        assert_eq!(lv1.durability_units, 9750);

        let mut lv2 = ArmorState::from_level(ArmorLevel::Lv2);
        assert_eq!(lv2.absorb(1000, DamageSource::Melee), (770, 230));
        assert_eq!(lv2.durability_units, 9770);
        assert_eq!(lv2.absorb(1000, DamageSource::Throwable), (800, 200));
        assert_eq!(lv2.durability_units, 9570);

        let mut lv3 = ArmorState::from_level(ArmorLevel::Lv3);
        assert_eq!(lv3.absorb(1000, DamageSource::Melee), (700, 300));
        assert_eq!(lv3.durability_units, 9700);
        assert_eq!(lv3.absorb(1000, DamageSource::Throwable), (700, 300));
        assert_eq!(lv3.durability_units, 9400);
    }
}
