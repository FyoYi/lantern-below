use crate::ammo::AmmoCaliber;
use crate::armor::{ArmorLevel, ArmorState};
use crate::attachments::{AttachmentKind, WeaponAttachments};
use crate::editor::combat::DropItem;
use crate::grenade::{GrenadeKind, SlotEntry, SlotItem};
use crate::localization::Language;
use crate::weapon::WeaponKind;

pub const BASE_CAPACITY: u16 = 50;
const THROWABLE_UNIT_WEIGHT: u16 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BackpackKind {
    Lv1,
    Lv2,
    Lv3,
}

impl BackpackKind {
    pub const ALL: [Self; 3] = [Self::Lv1, Self::Lv2, Self::Lv3];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn tier(self) -> u8 {
        match self {
            Self::Lv1 => 1,
            Self::Lv2 => 2,
            Self::Lv3 => 3,
        }
    }

    pub const fn name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Lv1, Language::English) => "LV.1 BACKPACK",
            (Self::Lv1, Language::SimplifiedChinese) => "1级背包",
            (Self::Lv2, Language::English) => "LV.2 BACKPACK",
            (Self::Lv2, Language::SimplifiedChinese) => "2级背包",
            (Self::Lv3, Language::English) => "LV.3 BACKPACK",
            (Self::Lv3, Language::SimplifiedChinese) => "3级背包",
        }
    }

    pub const fn short_name(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Lv1, Language::English) => "LV.1",
            (Self::Lv1, Language::SimplifiedChinese) => "1级包",
            (Self::Lv2, Language::English) => "LV.2",
            (Self::Lv2, Language::SimplifiedChinese) => "2级包",
            (Self::Lv3, Language::English) => "LV.3",
            (Self::Lv3, Language::SimplifiedChinese) => "3级包",
        }
    }

    pub fn capacity_bonus(self) -> u16 {
        match self {
            Self::Lv1 => crate::balance::combat_balance().pack1 as u16,
            Self::Lv2 => crate::balance::combat_balance().pack2 as u16,
            Self::Lv3 => crate::balance::combat_balance().pack3 as u16,
        }
    }

    pub const fn weight(self) -> u16 {
        match self {
            Self::Lv1 => 25,
            Self::Lv2 => 35,
            Self::Lv3 => 45,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Medicine {
    Bandage,
    Kit,
    Drink,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MedBlock {
    Dead,
    Full,
    KitLimit,
    Boosted,
}

impl Medicine {
    pub(crate) fn blocked(self, hp: f32, max_hp: f32, boost: u16) -> Option<MedBlock> {
        if hp <= 0. {
            Some(MedBlock::Dead)
        } else if matches!(self, Self::Bandage | Self::Kit) {
            if hp >= max_hp {
                Some(MedBlock::Full)
            } else if hp >= max_hp * Treatment::HEAL_CAP_RATIO {
                Some(MedBlock::KitLimit)
            } else {
                None
            }
        } else if self == Self::Drink && boost >= Treatment::BOOST_MAX {
            Some(MedBlock::Boosted)
        } else {
            None
        }
    }

    pub const ALL: [Self; 3] = [Self::Bandage, Self::Kit, Self::Drink];
    pub fn name(self) -> &'static str {
        ["绷带", "急救包", "能量饮料"][self as usize]
    }
    pub fn localized(self, language: crate::localization::Language) -> &'static str {
        language.text(["Bandage", "First aid kit", "Energy drink"][self as usize], self.name())
    }

    pub fn effect(self) -> String {
        self.localized_effect(Language::SimplifiedChinese)
    }

    pub fn localized_effect(self, language: Language) -> String {
        let b = crate::balance::combat_balance();
        match self {
            Self::Bandage => format!(
                "+{} ({})",
                b.bandage_hp,
                language.text("cap 70%", "上限70%")
            ),
            Self::Kit => language.text("To 70%", "补至70%").into(),
            Self::Drink => language.text("+40% Boost (to 100%)", "+40%能量 · 回满加速").into(),
        }
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Treatment {
    pub using: Option<(u32, Medicine, u16, u16)>,
    pub boost: u16,
    // Local simulation remainder, kept out of the save and network formats.
    // Store f32 bits to preserve Treatment's exact value semantics.
    #[serde(skip)]
    regen_error: u32,
}

impl Treatment {
    /// Full PUBG-style energy bar capacity (0..=10_000 maps to 0.0%..=100.0%).
    pub const BOOST_MAX: u16 = 10_000;
    /// One energy drink fills 40% of the boost bar (exact PUBG Energy Drink gain).
    pub const DRINK_BOOST_GAIN: u16 = 4_000;
    /// Bandages and First Aid Kits can only restore HP up to 70% of max HP.
    pub const HEAL_CAP_RATIO: f32 = 0.70;

    pub fn boost_fraction(&self) -> f32 {
        (f32::from(self.boost) / f32::from(Self::BOOST_MAX)).clamp(0.0, 1.0)
    }

    /// PUBG 4-stage boost tiers:
    /// - Tier 1 (0..=20%): 0.5x regen
    /// - Tier 2 (20..=60%): 1.0x regen
    /// - Tier 3 (60..=90%): 1.5x regen + 2.5% move speed
    /// - Tier 4 (90..=100%): 2.0x regen + 6.2% move speed
    pub fn boost_tier(&self) -> u8 {
        match self.boost {
            0 => 0,
            1..=2_000 => 1,
            2_001..=6_000 => 2,
            6_001..=9_000 => 3,
            _ => 4,
        }
    }

    pub fn boost_regen_multiplier(&self) -> f32 {
        match self.boost_tier() {
            0 => 0.0,
            1 => 0.5,
            2 => 1.0,
            3 => 1.5,
            _ => 2.0,
        }
    }

    pub fn boost_speed_scale(&self) -> f32 {
        match self.boost_tier() {
            3 => 1.025,
            4 => 1.062,
            _ => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InvItemKind {
    Med(Medicine, u8),
    Weapon {
        kind: WeaponKind,
        ammo: Option<u8>,
        attachments: WeaponAttachments,
    },
    Throwable {
        kind: GrenadeKind,
        count: u8,
    },
    Armor(ArmorState),
    Backpack(BackpackKind),
    Ammo {
        caliber: AmmoCaliber,
        count: u16,
    },
    Attachment(AttachmentKind),
}

impl InvItemKind {
    pub fn unit_weight(self) -> u16 {
        match self {
            Self::Med(_, n) => u16::from(n) * 5,
            Self::Throwable { .. } => THROWABLE_UNIT_WEIGHT,
            Self::Armor(vest) => match vest.level {
                ArmorLevel::None => 0,
                ArmorLevel::Lv1 => 35,
                ArmorLevel::Lv2 => 45,
                ArmorLevel::Lv3 => 55,
            },
            Self::Backpack(kind) => kind.weight(),
            Self::Ammo { caliber, count } => caliber.stack_weight(count),
            Self::Attachment(att) => att.weight(),
            Self::Weapon {
                kind, attachments, ..
            } => {
                let base = match kind {
                    WeaponKind::Dagger | WeaponKind::Pistol => 25,
                    WeaponKind::Shotgun | WeaponKind::Saber => 40,
                    WeaponKind::Carbine | WeaponKind::Crossbow => 45,
                    WeaponKind::Rifle | WeaponKind::Spear => 55,
                    k => match k.asset_index().map(|i| crate::weapon::FIREARMS[i].group) {
                        Some("pistols") => 25,
                        Some("smgs") => 35,
                        Some("snipers") => 55,
                        _ => 45,
                    },
                };
                let extra: u16 = attachments
                    .slots
                    .into_iter()
                    .flatten()
                    .map(AttachmentKind::weight)
                    .sum();
                base + extra
            }
        }
    }

    pub fn total_weight(self) -> u16 {
        match self {
            Self::Throwable { count, .. } => THROWABLE_UNIT_WEIGHT * u16::from(count.max(1)),
            Self::Ammo { caliber, count } => caliber.stack_weight(count),
            other => other.unit_weight(),
        }
    }

    pub fn from_slot_entry(entry: SlotEntry) -> Self {
        match entry.item {
            SlotItem::Weapon(kind) => Self::Weapon {
                kind,
                ammo: entry.ammo,
                attachments: entry.attachments,
            },
            SlotItem::Throwable(kind) => Self::Throwable {
                kind,
                count: entry
                    .count
                    .clamp(1, crate::balance::combat_balance().stack_limit as u8),
            },
        }
    }

    pub fn to_slot_entry(self) -> Option<SlotEntry> {
        match self {
            Self::Weapon {
                kind,
                ammo,
                attachments,
            } => Some(SlotEntry::weapon_with(kind, ammo, attachments)),
            Self::Throwable { kind, count } => Some(SlotEntry::throwable(kind, count)),
            Self::Med(..)
            | Self::Armor(_)
            | Self::Backpack(_)
            | Self::Ammo { .. }
            | Self::Attachment(_) => None,
        }
    }

    pub fn from_drop_item(item: DropItem) -> Self {
        match item {
            DropItem::Slot(entry) => Self::from_slot_entry(entry),
            DropItem::Armor(vest) => Self::Armor(vest),
            DropItem::Backpack(kind) => Self::Backpack(kind),
            DropItem::Ammo { caliber, count } => Self::Ammo { caliber, count },
            DropItem::Med(m, n) => Self::Med(m, n),
            DropItem::Attachment(att) => Self::Attachment(att),
        }
    }

    pub fn to_drop_item(self) -> DropItem {
        match self {
            Self::Armor(vest) => DropItem::Armor(vest),
            Self::Backpack(kind) => DropItem::Backpack(kind),
            Self::Ammo { caliber, count } => DropItem::Ammo { caliber, count },
            Self::Med(m, n) => DropItem::Med(m, n),
            Self::Attachment(att) => DropItem::Attachment(att),
            other => DropItem::Slot(
                other
                    .to_slot_entry()
                    .expect("weapon/throwable maps to SlotEntry"),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BagEntry {
    pub id: u32,
    pub kind: InvItemKind,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct PlayerInventory {
    #[serde(default)]
    pub pickup_blocked_until: f32,
    #[serde(default)]
    pub treatment: Treatment,
    #[serde(default)]
    #[serde(rename = "survival")]
    legacy_mode_bit: bool, // Reserved v24 bincode position. Never consulted.
    pub backpack: Option<BackpackKind>,
    pub items: Vec<BagEntry>,
    next_id: u32,
}

impl Default for PlayerInventory {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerInventory {
    pub fn new() -> Self {
        Self {
            pickup_blocked_until: 0.,
            backpack: None,
            items: Vec::new(),
            treatment: Default::default(),
            legacy_mode_bit: false,
            next_id: 1,
        }
    }

    pub fn clear(&mut self) {
        self.pickup_blocked_until = 0.;
        self.backpack = None;
        self.treatment = Default::default();
        self.items.clear();
    }

    pub(crate) fn reconcile_parts(
        &mut self,
        loadout: &mut crate::grenade::Loadout,
        p: &crate::weapon_settings::WeaponProfiles,
    ) -> Vec<DropItem> {
        let mut loose = Vec::new();
        for e in &mut self.items {
            if let InvItemKind::Weapon {
                kind, attachments, ..
            } = &mut e.kind
            {
                attachments.detach_invalid(*kind, p, &mut loose);
            }
        }
        for e in loadout.slots.iter_mut().flatten() {
            if let SlotItem::Weapon(w) = e.item {
                e.attachments.detach_invalid(w, p, &mut loose);
            }
        }
        loose
            .into_iter()
            .filter_map(|a| self.add_item(InvItemKind::Attachment(a)))
            .map(InvItemKind::to_drop_item)
            .collect()
    }

    pub fn max_capacity(&self) -> u16 {
        BASE_CAPACITY + self.backpack.map_or(0, BackpackKind::capacity_bonus)
    }

    pub fn used_capacity(&self) -> u16 {
        self.items.iter().map(|it| it.kind.total_weight()).sum()
    }

    pub fn remaining_capacity(&self) -> u16 {
        self.max_capacity().saturating_sub(self.used_capacity())
    }

    pub fn can_fit(&self, item: InvItemKind) -> bool {
        item.total_weight() <= self.remaining_capacity()
    }

    /// Adds an item into the flat list (stacking throwables cleanly while respecting remaining capacity).
    /// Returns any remainder that did not fit.
    pub fn add_item(&mut self, item: InvItemKind) -> Option<InvItemKind> {
        if let InvItemKind::Med(m, n) = item {
            let mut left = n;
            let mut room = (self.remaining_capacity() / 5).min(n.into()) as u8;
            for e in &mut self.items {
                if let InvItemKind::Med(k, c) = &mut e.kind
                    && *k == m
                {
                    let take = room.min(10u8.saturating_sub(*c));
                    *c += take;
                    left -= take;
                    room -= take;
                }
            }
            while room > 0 {
                let take = room.min(10);
                self.items.push(BagEntry {
                    id: self.next_id,
                    kind: InvItemKind::Med(m, take),
                });
                self.next_id += 1;
                room -= take;
                left -= take;
            }
            return (left > 0).then_some(InvItemKind::Med(m, left));
        }
        if let InvItemKind::Throwable { kind, count } = item {
            let mut left = count;
            if left == 0 {
                return None;
            }
            let max_units =
                (self.remaining_capacity() / THROWABLE_UNIT_WEIGHT).min(u16::from(left)) as u8;
            if max_units == 0 {
                return Some(item);
            }
            let mut budget = max_units;
            for entry in &mut self.items {
                if budget == 0 {
                    break;
                }
                if let InvItemKind::Throwable {
                    kind: eg,
                    count: ec,
                } = &mut entry.kind
                    && *eg == kind
                    && *ec < crate::balance::combat_balance().stack_limit as u8
                {
                    let take = budget.min(crate::balance::combat_balance().stack_limit as u8 - *ec);
                    *ec += take;
                    budget -= take;
                    left -= take;
                }
            }
            if budget > 0 {
                let take = budget
                    .min(left)
                    .min(crate::balance::combat_balance().stack_limit as u8);
                if take > 0 {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.items.push(BagEntry {
                        id,
                        kind: InvItemKind::Throwable { kind, count: take },
                    });
                    left -= take;
                }
            }
            return (left > 0).then_some(InvItemKind::Throwable { kind, count: left });
        }

        if let InvItemKind::Ammo { caliber, count } = item {
            let mut left = count;
            if left == 0 {
                return None;
            }
            // Top up existing stacks first so ammo merges neatly in the bag list.
            let mut cap_left = self.remaining_capacity();
            for entry in &mut self.items {
                if left == 0 {
                    break;
                }
                if let InvItemKind::Ammo {
                    caliber: ec,
                    count: ecnt,
                } = &mut entry.kind
                    && *ec == caliber
                    && *ecnt < caliber.max_stack()
                {
                    let before_w = caliber.stack_weight(*ecnt);
                    let fit = caliber.max_additional_fit(*ecnt, cap_left).min(left);
                    if fit > 0 {
                        *ecnt += fit;
                        let delta_w = caliber.stack_weight(*ecnt).saturating_sub(before_w);
                        cap_left = cap_left.saturating_sub(delta_w);
                        left -= fit;
                    }
                }
            }
            while left > 0 {
                let fit = caliber.max_additional_fit(0, cap_left).min(left);
                if fit == 0 {
                    break;
                }
                let id = self.next_id;
                self.next_id += 1;
                self.items.push(BagEntry {
                    id,
                    kind: InvItemKind::Ammo {
                        caliber,
                        count: fit,
                    },
                });
                cap_left = cap_left.saturating_sub(caliber.stack_weight(fit));
                left -= fit;
            }
            return (left > 0).then_some(InvItemKind::Ammo {
                caliber,
                count: left,
            });
        }

        if item.total_weight() > self.remaining_capacity() {
            return Some(item);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(BagEntry { id, kind: item });
        None
    }

    pub(crate) fn take_death_loot(&mut self) -> Vec<DropItem> {
        self.treatment = Default::default();
        self.items
            .drain(..)
            .map(|e| e.kind.to_drop_item())
            .chain(self.backpack.take().map(DropItem::Backpack))
            .collect()
    }

    pub fn ammo_count(&self, caliber: AmmoCaliber) -> u16 {
        self.items
            .iter()
            .filter_map(|entry| match entry.kind {
                InvItemKind::Ammo { caliber: c, count } if c == caliber => Some(count),
                _ => None,
            })
            .sum()
    }

    pub fn consume_ammo(&mut self, caliber: AmmoCaliber, amount: u16) -> u16 {
        if amount == 0 {
            return 0;
        }
        let mut needed = amount;
        // Drain smallest matching stacks first to naturally clean up partial stacks.
        let mut indices: Vec<(usize, u16)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match e.kind {
                InvItemKind::Ammo { caliber: c, count } if c == caliber && count > 0 => {
                    Some((i, count))
                }
                _ => None,
            })
            .collect();
        indices.sort_by_key(|&(_, count)| count);
        for (idx, _) in indices {
            if needed == 0 {
                break;
            }
            if let InvItemKind::Ammo { count, .. } = &mut self.items[idx].kind {
                let take = needed.min(*count);
                *count -= take;
                needed -= take;
            }
        }
        self.items
            .retain(|e| !matches!(e.kind, InvItemKind::Ammo { count: 0, .. }));
        amount - needed
    }

    pub fn take_item(&mut self, id: u32) -> Option<BagEntry> {
        let idx = self.items.iter().position(|it| it.id == id)?;
        Some(self.items.remove(idx))
    }

    /// Equips a backpack model and spills tail items if the new capacity cannot hold everything.
    pub fn equip_backpack(
        &mut self,
        kind: BackpackKind,
    ) -> (Option<BackpackKind>, Vec<InvItemKind>) {
        let prev = self.backpack.replace(kind);
        let spilled = self.trim_to_capacity();
        (prev, spilled)
    }

    /// Unequips the backpack and spills tail items that exceed base pocket capacity.
    pub fn unequip_backpack(&mut self) -> Option<(BackpackKind, Vec<InvItemKind>)> {
        let prev = self.backpack.take()?;
        let spilled = self.trim_to_capacity();
        Some((prev, spilled))
    }

    fn trim_to_capacity(&mut self) -> Vec<InvItemKind> {
        let cap = self.max_capacity();
        let mut spilled = Vec::new();
        while self.used_capacity() > cap {
            let Some(last) = self.items.pop() else {
                break;
            };
            spilled.push(last.kind);
        }
        spilled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_capacity_and_backpack_tiers_control_weight_storage() {
        let mut inv = PlayerInventory::new();
        assert_eq!(inv.max_capacity(), BASE_CAPACITY); // 50

        // Carbine (45) fits base 50 capacity, leaving 5 remaining; Knife/Frag(12) cannot fit.
        let carbine = InvItemKind::Weapon {
            kind: WeaponKind::Carbine,
            ammo: Some(30),
            attachments: WeaponAttachments::new(),
        };
        let frag = InvItemKind::Throwable {
            kind: GrenadeKind::Frag,
            count: 1,
        };
        assert_eq!(inv.add_item(carbine), None);
        assert_eq!(inv.remaining_capacity(), 5);
        assert_eq!(inv.add_item(frag), Some(frag));

        // Equipping Lv1 (200), Lv2 (250), Lv3 (300) expands capacity cleanly.
        assert_eq!(inv.equip_backpack(BackpackKind::Lv1), (None, Vec::new()));
        assert_eq!(inv.max_capacity(), 200);
        assert_eq!(
            inv.equip_backpack(BackpackKind::Lv2),
            (Some(BackpackKind::Lv1), Vec::new())
        );
        assert_eq!(inv.max_capacity(), 250);
        assert_eq!(
            inv.equip_backpack(BackpackKind::Lv3),
            (Some(BackpackKind::Lv2), Vec::new())
        );
        assert_eq!(inv.max_capacity(), 300);

        let rifle = InvItemKind::Weapon {
            kind: WeaponKind::Rifle,
            ammo: Some(10),
            attachments: WeaponAttachments::new(),
        };
        let armor3 = InvItemKind::Armor(ArmorState::from_level(ArmorLevel::Lv3));
        assert_eq!(carbine.total_weight(), 45);
        assert_eq!(rifle.total_weight(), 55);
        assert_eq!(armor3.total_weight(), 55);
        assert_eq!(inv.add_item(rifle), None);
        assert_eq!(inv.add_item(armor3), None);
        assert_eq!(inv.used_capacity(), 155);
    }

    #[test]
    fn throwables_stack_up_to_cap_and_partial_fit_respects_weight_budget() {
        let mut inv = PlayerInventory::new();
        assert_eq!(inv.max_capacity(), 50); // Fits up to 4 throwables (48 weight <= 50).

        let stack3 = InvItemKind::Throwable {
            kind: GrenadeKind::Frag,
            count: 3,
        };
        let stack2 = InvItemKind::Throwable {
            kind: GrenadeKind::Frag,
            count: 2,
        };
        assert_eq!(inv.add_item(stack3), None);
        assert_eq!(inv.used_capacity(), 36);
        assert_eq!(inv.remaining_capacity(), 14);

        // Adding 2 more has weight budget for only 1 (12 <= 14 < 24); returns 1 leftover.
        assert_eq!(
            inv.add_item(stack2),
            Some(InvItemKind::Throwable {
                kind: GrenadeKind::Frag,
                count: 1
            })
        );
        assert_eq!(inv.items.len(), 2);
        assert_eq!(inv.used_capacity(), 48);
    }

    #[test]
    fn backpack_downgrade_spills_excess_weight_cleanly() {
        let mut inv = PlayerInventory::new();
        inv.equip_backpack(BackpackKind::Lv2); // 250 cap
        for _ in 0..4 {
            assert_eq!(
                inv.add_item(InvItemKind::Weapon {
                    kind: WeaponKind::Rifle,
                    ammo: None,
                    attachments: WeaponAttachments::new(),
                }),
                None
            );
        }
        assert_eq!(inv.used_capacity(), 220);

        // Downgrading to Lv1 (200 cap) spills 1 Rifle (55 weight), leaving 165 used.
        let (prev, spilled) = inv.equip_backpack(BackpackKind::Lv1);
        assert_eq!(prev, Some(BackpackKind::Lv2));
        assert_eq!(spilled.len(), 1);
        assert!(inv.used_capacity() <= 200);
        assert_eq!(inv.used_capacity(), 165);
    }

    #[test]
    fn ammo_stacks_merge_consume_and_respect_weight_limits() {
        let mut inv = PlayerInventory::new();
        inv.equip_backpack(BackpackKind::Lv1); // 200 cap
        assert_eq!(
            inv.add_item(InvItemKind::Ammo {
                caliber: AmmoCaliber::Mm556,
                count: 40,
            }),
            None
        );
        assert_eq!(
            inv.add_item(InvItemKind::Ammo {
                caliber: AmmoCaliber::Mm556,
                count: 70,
            }),
            None
        );
        // Should merge up to max_stack (90) + remainder stack (20) = 110 total rounds.
        assert_eq!(inv.items.len(), 2);
        assert_eq!(inv.ammo_count(AmmoCaliber::Mm556), 110);

        // Consuming 25 rounds drains the 20-round stack first, then 5 from the 90-round stack.
        assert_eq!(inv.consume_ammo(AmmoCaliber::Mm556, 25), 25);
        assert_eq!(inv.items.len(), 1);
        assert_eq!(inv.ammo_count(AmmoCaliber::Mm556), 85);
    }
}

#[test]
fn frost_magnum_bag_split_and_recover() {
    let mut bag = PlayerInventory::new();
    let caliber = AmmoCaliber::Magnum;
    assert_eq!(caliber.index(), 5);
    assert_eq!(bag.add_item(InvItemKind::Ammo { caliber, count: 25 }), None);
    assert_eq!((bag.items.len(), bag.used_capacity()), (3, 50));
    assert_eq!(bag.consume_ammo(caliber, 5), 5);
    assert_eq!(bag.ammo_count(caliber), 20);
    let bytes = bincode::serialize(&bag).unwrap();
    let mut remote: PlayerInventory = bincode::deserialize(&bytes).unwrap();
    for item in remote.take_death_loot() {
        assert!(matches!(
            item,
            DropItem::Ammo {
                caliber: AmmoCaliber::Magnum,
                count: 1..=12
            }
        ));
    }
    assert_eq!(remote.ammo_count(caliber), 0);
    assert!(remote.take_death_loot().is_empty());
}

impl PlayerInventory {
    pub fn start_med(&mut self, id: u32, m: Medicine, hp: f32) -> bool {
        self.start_med_for(id,m,hp,crate::balance::combat_balance().max_hp)
    }
    pub(crate) fn start_med_for(&mut self,id:u32,m:Medicine,hp:f32,max_hp:f32)->bool{
        let t = &mut self.treatment;
        if t.using.is_some() {
            t.using = None;
            return false;
        }
        let b = crate::balance::combat_balance();
        if m.blocked(hp, max_hp, t.boost).is_some() {
            return false;
        }
        let ticks = ([b.bandage_time, b.kit_time, b.drink_time][m as usize] * 60.).round() as u16;
        t.using = Some((id, m, ticks, ticks));
        true
    }
    // Fixed 60 Hz simulation. No reservation is removed from the bag until completion.
    pub fn tick_med(&mut self, hp: &mut f32, interrupt: bool) {
        self.tick_med_for(hp,interrupt,crate::balance::combat_balance().max_hp)
    }
    pub(crate) fn tick_med_for(&mut self,hp:&mut f32,interrupt:bool,max_hp:f32){
        if *hp <= 0. {
            self.treatment = Default::default();
            return;
        }
        if self.treatment == Treatment::default() {
            return;
        }
        let b = crate::balance::combat_balance();
        let t = &mut self.treatment;
        if t.boost > 0 {
            let regen_per_sec = b.drink_rate * t.boost_regen_multiplier();
            // Compensated summation: 60 ticks of 1 HP/s at 70 HP used to
            // accumulate to 71.00021. Never bank excess healing at the cap.
            let increment = regen_per_sec / 60.0 - f32::from_bits(t.regen_error);
            let total = *hp + increment;
            t.regen_error = if total < max_hp {
                ((total - *hp) - increment).to_bits()
            } else { 0 };
            *hp = total.min(max_hp);
            let drain = (f32::from(Treatment::DRINK_BOOST_GAIN)
                / (b.drink_duration.max(5.0) * 60.0))
                .round()
                .max(1.0) as u16;
            t.boost = t.boost.saturating_sub(drain);
            if t.boost == 0 { t.regen_error = 0; }
        }
        let Some((id, m, left, total)) = t.using.take() else {
            return;
        };
        let cap70 = max_hp * Treatment::HEAL_CAP_RATIO;
        if interrupt
            || (matches!(m, Medicine::Bandage | Medicine::Kit) && *hp >= cap70)
            || (m == Medicine::Drink && t.boost >= Treatment::BOOST_MAX)
        {
            return;
        }
        let Some(i) = self
            .items
            .iter()
            .position(|e| e.id == id && matches!(e.kind,InvItemKind::Med(k,1..) if k==m))
        else {
            return;
        };
        if left > 1 {
            t.using = Some((id, m, left - 1, total));
            return;
        }
        if let InvItemKind::Med(_, n) = &mut self.items[i].kind {
            *n -= 1;
            if *n == 0 {
                self.items.remove(i);
            }
        }
        match m {
            Medicine::Bandage => *hp = (*hp + b.bandage_hp).min(cap70),
            Medicine::Kit => *hp = (*hp).max(cap70),
            Medicine::Drink => {
                t.boost = t
                    .boost
                    .saturating_add(Treatment::DRINK_BOOST_GAIN)
                    .min(Treatment::BOOST_MAX);
            }
        }
    }
}

#[test]
fn full_health_medicine_use_and_cancel_preserves_inventory() {
    use Medicine::*;
    for med in [Bandage, Kit, Drink] {
        let mut inv = PlayerInventory::new();
        assert_eq!(inv.add_item(InvItemKind::Med(med, 1)), None);
        let picked = inv.clone();
        let id = inv.items[0].id;
        assert_eq!(inv.start_med_for(id, med, 100., 100.), med == Drink);
        if med == Drink {
            assert!(matches!(inv.treatment.using, Some((item, Drink, left, total))
                if item == id && left == total && total > 0));
            assert!(!inv.start_med_for(id, med, 100., 100.));
        }
        assert_eq!(inv, picked);
    }
}

#[test]
fn valley_medical_limits() {
    use Medicine::*;
    let mut inv = PlayerInventory::new();
    assert_eq!(inv.add_item(InvItemKind::Med(Kit, 2)), None);
    assert_eq!(inv.add_item(InvItemKind::Med(Bandage, 3)), None);
    assert_eq!(inv.add_item(InvItemKind::Med(Drink, 4)), None);

    // Both Kit and Bandage cap at 70% HP.
    let mut hp = 70.;
    assert!(!inv.start_med(1, Kit, hp));
    assert!(!inv.start_med(2, Bandage, hp));
    assert!(!inv.start_med(2, Bandage, 100.));

    // Bandage near cap clamps cleanly to 70 HP.
    let mut near = 65.;
    assert!(inv.start_med(2, Bandage, near));
    for _ in 0..300 {
        inv.tick_med(&mut near, false);
    }
    assert!((near - 70.).abs() < 0.01);

    // Energy drink works at 70% AND stacks up to 100% PUBG boost bar (40% -> 80% -> 100%).
    assert!(inv.start_med(3, Drink, hp));
    for _ in 0..300 {
        inv.tick_med(&mut hp, false);
    }
    assert!(inv.treatment.boost > 2_000 && inv.treatment.boost <= 4_000);
    assert_eq!(inv.treatment.boost_tier(), 2);

    // Stack a second drink to enter Tier 3 (+2.5% move speed).
    assert!(inv.start_med(3, Drink, hp));
    for _ in 0..300 {
        inv.tick_med(&mut hp, false);
    }
    assert!(inv.treatment.boost_tier() >= 3);
    assert!(inv.treatment.boost_speed_scale() > 1.02);

    // Stack a third drink to hit full 100% boost bar (Tier 4, +6.2% move speed).
    assert!(inv.start_med(3, Drink, hp));
    for _ in 0..300 {
        inv.tick_med(&mut hp, false);
    }
    assert_eq!(inv.treatment.boost_tier(), 4);
    assert!((inv.treatment.boost_speed_scale() - 1.062).abs() < 0.001);

    // Let boost tick until full HP 100 and eventually drain to 0.
    for _ in 0..6000 {
        inv.tick_med(&mut hp, false);
    }
    assert_eq!(hp, 100.);
    assert_eq!(inv.treatment.boost, 0);

    // Energy drink can also be used at 100% HP (PUBG pre-boost), blocked only when bar is full.
    assert!(inv.start_med(3, Drink, 100.));
    inv.tick_med(&mut hp, true);
    assert!(inv.treatment.using.is_none());
    inv.treatment.boost = Treatment::BOOST_MAX;
    assert_eq!(Drink.blocked(100., 100., inv.treatment.boost), Some(MedBlock::Boosted));
}

#[test]
fn treatment_precision_all_tiers_and_saturation() {
    let rate = crate::balance::combat_balance().drink_rate;
    for (boost, multiplier) in [(2000, 0.5), (4000, 1.), (9000, 1.5), (10000, 2.)] {
        let mut inv = PlayerInventory::new();
        inv.treatment.boost = boost;
        let mut hp = 70.;
        for _ in 0..60 { inv.tick_med_for(&mut hp, false, 100.); }
        assert_eq!(hp, 70. + multiplier * rate);
        hp = 100.;
        inv.tick_med_for(&mut hp, false, 100.);
        assert_eq!(inv.treatment.regen_error, 0);
        hp = 0.;
        inv.tick_med_for(&mut hp, false, 100.);
        assert_eq!(inv.treatment, Treatment::default());
    }
}
