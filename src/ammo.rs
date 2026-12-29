use crate::localization::Language;
use crate::weapon::WeaponKind;
use crate::sim_math::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum AmmoCaliber {
    Mm9 = 0,     // 9x19mm Parabellum (Pistols, V9 SMG)
    Mm556 = 1,   // 5.56x45mm NATO (Assault Rifle / Carbine)
    Mm762 = 2,   // 7.62x51mm NATO (Sniper Rifle)
    Gauge12 = 3, // 12 Gauge 00 Buckshot (Pump Shotgun)
    Bolt = 4,    // Carbon Crossbow Bolt (Crossbow)
    Magnum = 5,
}

impl AmmoCaliber {
    pub const ALL: [Self; 6] = [
        Self::Mm9,
        Self::Mm556,
        Self::Mm762,
        Self::Gauge12,
        Self::Bolt,
        Self::Magnum,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn for_weapon(kind: WeaponKind) -> Option<Self> {
        let b = crate::balance::combat_balance();
        let index = match kind {
            WeaponKind::Carbine => b.carbine_caliber,
            WeaponKind::Shotgun => b.shotgun_caliber,
            WeaponKind::Crossbow => b.crossbow_caliber,
            WeaponKind::Pistol => b.pistol_caliber,
            WeaponKind::Rifle => b.rifle_caliber,
            WeaponKind::Catalog2 => b.catalog2_caliber,
            WeaponKind::Frost => b.frost_caliber,
            WeaponKind::S686 | WeaponKind::S12K => return Some(Self::Gauge12),
            WeaponKind::Akm | WeaponKind::Groza | WeaponKind::Slr | WeaponKind::Mk14 => {
                return Some(Self::Mm762);
            }
            WeaponKind::M16A4 | WeaponKind::Mini14 => return Some(Self::Mm556),
            WeaponKind::Pp19Bizon | WeaponKind::Mp5 => return Some(Self::Mm9),
            _ => return None,
        };
        Self::ALL.get(index.round() as usize).copied()
    }
    pub fn reserve(kind: WeaponKind) -> u16 {
        let b = crate::balance::combat_balance();
        (match kind {
            WeaponKind::Carbine => b.carbine_starting_ammo,
            WeaponKind::Shotgun => b.shotgun_starting_ammo,
            WeaponKind::Crossbow => b.crossbow_starting_ammo,
            WeaponKind::Pistol => b.pistol_starting_ammo,
            WeaponKind::Rifle => b.rifle_starting_ammo,
            WeaponKind::Catalog2 => b.catalog2_starting_ammo,
            WeaponKind::Frost => b.frost_starting_ammo,
            WeaponKind::S686 | WeaponKind::S12K => 16.,
            WeaponKind::Akm
            | WeaponKind::M16A4
            | WeaponKind::Groza
            | WeaponKind::Pp19Bizon
            | WeaponKind::Mp5 => 90.,
            WeaponKind::Mini14 | WeaponKind::Slr | WeaponKind::Mk14 => 40.,
            _ => 0.,
        })
        .round() as u16
    }
    pub const fn name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Mm9, Language::English) => "9x19mm PARABELLUM",
            (Self::Mm9, Language::SimplifiedChinese) => "9×19mm 帕拉贝鲁姆",
            (Self::Mm556, Language::English) => "5.56x45mm NATO",
            (Self::Mm556, Language::SimplifiedChinese) => "5.56×45mm 北约弹",
            (Self::Mm762, Language::English) => "7.62x51mm NATO",
            (Self::Mm762, Language::SimplifiedChinese) => "7.62×51mm 全威力弹",
            (Self::Gauge12, Language::English) => "12 GAUGE 00 BUCK",
            (Self::Gauge12, Language::SimplifiedChinese) => "12号 00鹿弹",
            (Self::Bolt, Language::English) => "CARBON BOLT",
            (Self::Magnum, Language::English) => ".300 MAGNUM",
            (Self::Magnum, Language::SimplifiedChinese) => ".300 马格南",
            (Self::Bolt, Language::SimplifiedChinese) => "碳纤维重弩箭",
        }
    }

    pub const fn short_name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Mm9, _) => "9x19mm",
            (Self::Mm556, _) => "5.56mm",
            (Self::Mm762, _) => "7.62mm",
            (Self::Gauge12, Language::English) => "12 GA",
            (Self::Gauge12, Language::SimplifiedChinese) => "12号",
            (Self::Bolt, Language::English) => "BOLT",
            (Self::Magnum, Language::English) => ".300 MAG",
            (Self::Magnum, Language::SimplifiedChinese) => ".300 马格南",
            (Self::Bolt, Language::SimplifiedChinese) => "弩箭",
        }
    }

    pub const fn max_stack(self) -> u16 {
        match self {
            Self::Mm9 => 90,
            Self::Mm556 => 90,
            Self::Mm762 => 45,
            Self::Gauge12 => 24,
            Self::Magnum => 12,
            Self::Bolt => 18,
        }
    }

    pub fn pickup_box_count(self) -> u16 {
        let bal = crate::balance::combat_balance();
        match self {
            Self::Mm9 => bal.ammo_box_9,
            Self::Mm556 => bal.ammo_box_556,
            Self::Mm762 => bal.ammo_box_762,
            Self::Gauge12 => bal.ammo_box_shell,
            Self::Magnum => 8,
            Self::Bolt => bal.ammo_box_bolt,
        }
    }

    pub fn starting_count(self) -> u16 {
        let bal = crate::balance::combat_balance();
        match self {
            Self::Mm9 => bal.ammo_start_9,
            Self::Mm556 => bal.ammo_start_556,
            Self::Mm762 => bal.ammo_start_762,
            Self::Gauge12 => bal.ammo_start_shell,
            Self::Magnum => 0,
            Self::Bolt => bal.ammo_start_bolt,
        }
    }

    /// Bag weight occupied by `count` rounds of this caliber.
    pub const fn stack_weight(self, count: u16) -> u16 {
        if count == 0 {
            return 0;
        }
        match self {
            Self::Mm9 => count.div_ceil(2),          // 0.5 / round (30 rds = 15)
            Self::Mm556 => (count * 7).div_ceil(10), // 0.7 / round (30 rds = 21)
            Self::Mm762 => (count * 12).div_ceil(10), // 1.2 / round (15 rds = 18)
            Self::Gauge12 => (count * 15).div_ceil(10), // 1.5 / round (8 rds = 12)
            Self::Magnum => count.saturating_mul(2),
            Self::Bolt => count * 2,                 // 2.0 / bolt  (6 bolts = 12)
        }
    }

    /// Maximum additional rounds that fit inside `remaining_cap` when adding on top of `existing`.
    pub fn max_additional_fit(self, existing: u16, remaining_cap: u16) -> u16 {
        let base_w = self.stack_weight(existing);
        let mut lo = 0u16;
        let mut hi = self.max_stack().saturating_sub(existing);
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            let added = self.stack_weight(existing + mid).saturating_sub(base_w);
            if added <= remaining_cap {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }

    pub const fn accent_color(self) -> Color {
        match self {
            Self::Mm9 => Color::new(0.88, 0.74, 0.34, 1.0),     // brass
            Self::Mm556 => Color::new(0.42, 0.82, 0.54, 1.0),   // NATO green-brass
            Self::Mm762 => Color::new(0.86, 0.56, 0.30, 1.0),   // copper-bronze
            Self::Gauge12 => Color::new(0.84, 0.30, 0.28, 1.0), // crimson hull
            Self::Magnum => Color::new(0.68, 0.87, 1.0, 1.0),
            Self::Bolt => Color::new(0.42, 0.80, 0.90, 1.0),    // cyan-steel fletching
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_world_calibers_map_distinct_weapons_cleanly() {
        assert_eq!(AmmoCaliber::for_weapon(WeaponKind::Dagger), None);
        assert_eq!(AmmoCaliber::for_weapon(WeaponKind::Pistol), Some(AmmoCaliber::Mm9));
        assert_eq!(AmmoCaliber::for_weapon(WeaponKind::Carbine), Some(AmmoCaliber::Mm556));
        assert_eq!(AmmoCaliber::for_weapon(WeaponKind::Rifle), Some(AmmoCaliber::Mm762));
        assert_eq!(AmmoCaliber::for_weapon(WeaponKind::Shotgun), Some(AmmoCaliber::Gauge12));
        assert_eq!(AmmoCaliber::for_weapon(WeaponKind::Crossbow), Some(AmmoCaliber::Bolt));
    }

    #[test]
    fn max_additional_fit_respects_stack_limit_and_weight_budget() {
        let cal = AmmoCaliber::Gauge12; // 1.5 per shell -> 8 shells = 12 weight
        assert_eq!(cal.stack_weight(8), 12);
        assert_eq!(cal.max_additional_fit(0, 12), 8);
        assert_eq!(cal.max_additional_fit(8, 6), 4); // 12 * 1.5 - 12 = 6
        assert_eq!(cal.max_additional_fit(20, 100), 4); // capped at max_stack (24)
    }
}
