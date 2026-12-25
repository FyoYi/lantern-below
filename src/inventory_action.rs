use crate::{
    attachments::AttachmentSlot,
    game::{EquippedSlotRef, Game, VicinityDisplay, VicinityRef},
    grenade::*,
    inventory::{BASE_CAPACITY, InvItemKind},
    sim_math::*,
};
pub(crate) const VICINITY_RECT: Rect = Rect::new(8.0, 14.0, 128.0, 250.0);
pub(crate) const BAG_RECT: Rect = Rect::new(140.0, 14.0, 168.0, 250.0);
pub(crate) const ARMOR_RECT: Rect = Rect::new(312.0, 14.0, 78.0, 56.0);
pub(crate) const PACK_GEAR_RECT: Rect = Rect::new(394.0, 14.0, 78.0, 56.0);
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum PendingOrigin {
    BagItem(u32),
    CombatSlot(usize),
    ModSlot {
        slot_idx: usize,
        mod_slot: AttachmentSlot,
    },
    ArmorSlot,
    BackpackSlot,
    Vicinity(VicinityRef),
}
#[derive(Clone, Copy)]
pub(crate) enum DragOrigin {
    BagItem,
    CombatSlot(usize),
    ModSlot(usize),
    ArmorSlot,
    BackpackSlot,
    Vicinity(VicinityRef),
}

#[derive(Clone, Copy)]
pub(crate) struct DragState {
    pub(crate) origin: DragOrigin,
    pub(crate) item: InvItemKind,
}

#[derive(Clone, Copy)]
pub(crate) enum DropTarget {
    Ground,
    Bag { valid: bool },
    CombatSlot { idx: usize, valid: bool },
    ModSlot { slot_idx: usize, valid: bool },
    ArmorSlot { valid: bool },
    BackpackSlot { valid: bool },
    None,
}
pub(crate) fn slot_supports_any_mod(game: &Game, slot_idx: usize) -> bool {
    matches!(
        game.player.loadout.slot(slot_idx).map(|s| s.item),
        Some(SlotItem::Weapon(w))
            if crate::attachments::AttachmentSlot::ALL
                .into_iter()
                .any(|ms| game.player.profiles.attachment_slot_enabled(w, ms))
    )
}

pub(crate) fn combat_slot_hit_rect(slot_idx: usize) -> Rect {
    match slot_idx {
        SLOT_PRIMARY_1 => Rect::new(312.0, 74.0, 128.0, 48.0),
        SLOT_PRIMARY_2 => Rect::new(312.0, 125.0, 128.0, 48.0),
        SLOT_SIDEARM => Rect::new(312.0, 176.0, 118.0, 42.0),
        _ => Rect::new(312.0, 221.0, 160.0, 43.0),
    }
}

pub(crate) fn combat_slot_visual_rect(game: &Game, slot_idx: usize) -> Rect {
    if slot_idx == SLOT_SIDEARM && !slot_supports_any_mod(game, SLOT_SIDEARM) {
        Rect::new(312.0, 176.0, 160.0, 42.0)
    } else {
        combat_slot_hit_rect(slot_idx)
    }
}

pub(crate) fn mod_cell_rect(slot_idx: usize, mod_slot: AttachmentSlot) -> Option<Rect> {
    let i = mod_slot.display_index();
    match slot_idx {
        SLOT_PRIMARY_1 => {
            let (c, r) = ((i % 2) as f32, (i / 2) as f32);
            Some(Rect::new(443.0 + c * 13.0, 78.0 + r * 13.0, 13.0, 13.0))
        }
        SLOT_PRIMARY_2 => {
            let (c, r) = ((i % 2) as f32, (i / 2) as f32);
            Some(Rect::new(443.0 + c * 13.0, 129.0 + r * 13.0, 13.0, 13.0))
        }
        SLOT_SIDEARM => {
            let (c, r) = ((i % 3) as f32, (i / 3) as f32);
            Some(Rect::new(432.0 + c * 12.0, 188.0 + r * 12.0, 12.0, 12.0))
        }
        _ => None,
    }
}

pub(crate) fn hit_mod_slot(slot_idx: usize, pointer: Vec2) -> Option<AttachmentSlot> {
    AttachmentSlot::ALL
        .into_iter()
        .find(|&ms| mod_cell_rect(slot_idx, ms).is_some_and(|r| r.contains(pointer)))
}

pub(crate) fn resolve_drop_target(game: &Game, drag: DragState, pointer: Vec2) -> DropTarget {
    if VICINITY_RECT.contains(pointer) && !matches!(drag.origin, DragOrigin::Vicinity(_)) {
        return DropTarget::Ground;
    }

    if BAG_RECT.contains(pointer) {
        let valid = match drag.origin {
            DragOrigin::BagItem => true,
            DragOrigin::BackpackSlot => {
                game.player.inventory.used_capacity() + drag.item.total_weight() <= BASE_CAPACITY
            }
            _ => game.player.inventory.can_fit(drag.item),
        };
        return DropTarget::Bag { valid };
    }

    for idx in 0..4 {
        if game.player.loadout.reserved(idx) {
            continue;
        }
        if slot_supports_any_mod(game, idx)
            && let Some(mod_slot) = hit_mod_slot(idx, pointer)
        {
            let valid = if let InvItemKind::Attachment(att) = drag.item {
                att.slot() == mod_slot
                    && matches!(
                        game.player.loadout.slot(idx).map(|s| s.item),
                        Some(SlotItem::Weapon(w)) if game.player.profiles.allows(w, att)
                    )
            } else {
                false
            };
            return DropTarget::ModSlot {
                slot_idx: idx,
                valid,
            };
        }
        if combat_slot_visual_rect(game, idx).contains(pointer) {
            if let InvItemKind::Attachment(att) = drag.item {
                let valid = matches!(
                    game.player.loadout.slot(idx).map(|s| s.item),
                    Some(SlotItem::Weapon(w)) if game.player.profiles.allows(w, att)
                );
                return DropTarget::ModSlot {
                    slot_idx: idx,
                    valid,
                };
            }
            let valid = drag
                .item
                .to_slot_entry()
                .is_some_and(|e| slot_accepts(idx, e.item))
                && check_throwable_slot_room(game, idx, drag.item);
            return DropTarget::CombatSlot { idx, valid };
        }
    }

    if ARMOR_RECT.contains(pointer) {
        let valid = matches!(drag.item, InvItemKind::Armor(v) if v.is_intact());
        return DropTarget::ArmorSlot { valid };
    }

    if PACK_GEAR_RECT.contains(pointer) {
        let valid = matches!(drag.item, InvItemKind::Backpack(_))
            && !matches!(drag.origin, DragOrigin::BackpackSlot);
        return DropTarget::BackpackSlot { valid };
    }

    DropTarget::None
}

pub(crate) fn check_throwable_slot_room(game: &Game, idx: usize, item: InvItemKind) -> bool {
    if idx != SLOT_THROWABLE {
        return true;
    }
    if let InvItemKind::Throwable { kind, .. } = item
        && let Some(existing) = game.player.loadout.slot(SLOT_THROWABLE)
        && existing.item == SlotItem::Throwable(kind)
    {
        return existing.count < crate::balance::combat_balance().stack_limit as u8;
    }
    true
}

pub(crate) fn execute_drop(game: &mut Game, drag: DragState, pointer: Vec2) {
    let target = resolve_drop_target(game, drag, pointer);
    match target {
        DropTarget::Ground => match drag.origin {
            DragOrigin::BackpackSlot => {
                if let Some(kind) = game.inv_take_backpack() {
                    game.inv_drop_to_ground(InvItemKind::Backpack(kind));
                }
            }
            _ => game.inv_drop_to_ground(drag.item),
        },
        DropTarget::Bag { valid: true } => {
            let Some(item) = take_drag_item(game, drag) else {
                return;
            };
            if let Some(rem) = game.player.inventory.add_item(item) {
                return_leftover(game, drag.origin, rem);
            }
        }
        DropTarget::CombatSlot { idx, valid: true } => {
            let Some(item) = take_drag_item(game, drag) else {
                return;
            };
            match game.inv_equip_to_slot(idx, item) {
                Ok(None) => {}
                Ok(Some(displaced)) => return_leftover(game, drag.origin, displaced),
                Err(returned) => {
                    if matches!(
                        drag.origin,
                        DragOrigin::Vicinity(crate::game::VicinityRef::SkirmishDrop(_))
                    ) {
                        if let Some(b) = &mut game.battle {
                            b.refund_pickup(game.player.pos, returned.to_drop_item());
                        }
                    } else {
                        restore_drag_with_item(game, drag.origin, returned);
                    }
                }
            }
        }
        DropTarget::ModSlot {
            slot_idx,
            valid: true,
        } => {
            let Some(item) = take_drag_item(game, drag) else {
                return;
            };
            if let InvItemKind::Attachment(att) = item {
                match game.inv_install_attachment(slot_idx, att) {
                    Ok(None) => {}
                    Ok(Some(prev)) => {
                        return_leftover(game, drag.origin, InvItemKind::Attachment(prev))
                    }
                    Err(back) => {
                        restore_drag_with_item(game, drag.origin, InvItemKind::Attachment(back))
                    }
                }
            } else {
                restore_drag_with_item(game, drag.origin, item);
            }
        }
        DropTarget::ArmorSlot { valid: true } => {
            let from_vicinity = matches!(drag.origin, DragOrigin::Vicinity(_));
            let Some(item) = take_drag_item(game, drag) else {
                return;
            };
            if let InvItemKind::Armor(vest) = item {
                if let Some(prev) = game.inv_equip_armor(vest) {
                    if from_vicinity {
                        game.inv_drop_to_ground(InvItemKind::Armor(prev));
                    } else {
                        return_leftover(game, drag.origin, InvItemKind::Armor(prev));
                    }
                }
            } else {
                restore_drag_with_item(game, drag.origin, item);
            }
        }
        DropTarget::BackpackSlot { valid: true } => {
            let from_vicinity = matches!(drag.origin, DragOrigin::Vicinity(_));
            let Some(item) = take_drag_item(game, drag) else {
                return;
            };
            if let InvItemKind::Backpack(kind) = item {
                if let Some(prev) = game.inv_equip_backpack(kind) {
                    if from_vicinity {
                        game.inv_drop_to_ground(InvItemKind::Backpack(prev));
                    } else {
                        return_leftover(game, drag.origin, InvItemKind::Backpack(prev));
                    }
                }
            } else {
                restore_drag_with_item(game, drag.origin, item);
            }
        }
        _ => restore_drag(game, drag),
    }
}

pub(crate) fn take_drag_item(game: &mut Game, drag: DragState) -> Option<InvItemKind> {
    match drag.origin {
        DragOrigin::Vicinity(vref) => game.inv_take_from_vicinity(vref),
        DragOrigin::BackpackSlot => game.inv_take_backpack().map(InvItemKind::Backpack),
        _ => Some(drag.item),
    }
}

pub(crate) fn return_leftover(game: &mut Game, origin: DragOrigin, leftover: InvItemKind) {
    match origin {
        DragOrigin::CombatSlot(src_idx) => {
            if let Ok(None) = game.inv_equip_to_slot(src_idx, leftover) {
                return;
            }
        }
        DragOrigin::ArmorSlot => {
            if let InvItemKind::Armor(vest) = leftover
                && !game.player.armor.is_intact()
            {
                let _ = game.inv_equip_armor(vest);
                return;
            }
        }
        DragOrigin::BagItem
        | DragOrigin::BackpackSlot
        | DragOrigin::Vicinity(_)
        | DragOrigin::ModSlot(_) => {}
    }
    game.inv_store_or_drop(leftover);
}

pub(crate) fn restore_drag(game: &mut Game, drag: DragState) {
    restore_drag_with_item(game, drag.origin, drag.item);
}

pub(crate) fn restore_drag_with_item(game: &mut Game, origin: DragOrigin, item: InvItemKind) {
    match origin {
        DragOrigin::Vicinity(_) | DragOrigin::BackpackSlot => {}
        DragOrigin::BagItem => game.inv_store_or_drop(item),
        DragOrigin::CombatSlot(idx) => {
            if let Err(back) = game.inv_equip_to_slot(idx, item) {
                game.inv_store_or_drop(back);
            }
        }
        DragOrigin::ModSlot(slot_idx) => {
            if let InvItemKind::Attachment(att) = item {
                if let Err(back) = game.inv_install_attachment(slot_idx, att) {
                    game.inv_store_or_drop(InvItemKind::Attachment(back));
                }
            } else {
                game.inv_store_or_drop(item);
            }
        }
        DragOrigin::ArmorSlot => {
            if let InvItemKind::Armor(vest) = item {
                if let Some(prev) = game.inv_equip_armor(vest) {
                    game.inv_store_or_drop(InvItemKind::Armor(prev));
                }
            } else {
                game.inv_store_or_drop(item);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum InventoryAction {
    Interact,
    Select(usize),
    Quick(PendingOrigin),
    Drag(PendingOrigin, [f32; 2]),
}

impl InventoryAction {
    pub fn apply(self, game: &mut Game) {
        self.execute(game);
    }

    fn execute(self, game: &mut Game) {
        use PendingOrigin::*;
        let src = match self {
            Self::Interact => {
                game.pick_up_skirmish_item();
                return;
            }
            Self::Select(i) => {
                if i < 4 {
                    game.select_combat_slot(i);
                }
                return;
            }
            Self::Quick(src) | Self::Drag(src, _) => src,
        };
        if matches!(src, CombatSlot(i) | ModSlot {slot_idx:i,..} if i>=4) {
            return;
        }
        let nearby = if let Vicinity(v) = src {
            let Some(e) = game.vicinity_items().into_iter().find(|e| e.reference == v) else {
                return;
            };
            Some(e.display)
        } else {
            None
        };
        let Self::Drag(_, xy) = self else {
            match src {
                Vicinity(v) => {
                    game.inv_quick_move_vicinity(v);
                }
                BagItem(id) => {
                    game.inv_quick_move_container(id);
                }
                CombatSlot(i) => {
                    game.inv_quick_move_equipped(EquippedSlotRef::Combat(i));
                }
                ArmorSlot => {
                    game.inv_quick_move_equipped(EquippedSlotRef::Armor);
                }
                BackpackSlot => {
                    game.inv_quick_move_equipped(EquippedSlotRef::Backpack);
                }
                ModSlot { slot_idx, mod_slot } => {
                    if let Some(a) = game.inv_remove_attachment(slot_idx, mod_slot) {
                        game.inv_store_or_drop(InvItemKind::Attachment(a));
                    }
                }
            }
            return;
        };
        let pointer = Vec2::from_array(xy);
        if !pointer.is_finite() {
            return;
        }
        let source = match src {
            Vicinity(v) => match nearby {
                Some(VicinityDisplay::Item(item)) => Some((DragOrigin::Vicinity(v), item)),
                _ => None,
            },
            BagItem(id) => game
                .player
                .inventory
                .take_item(id)
                .map(|e| (DragOrigin::BagItem, e.kind)),
            CombatSlot(i) => game
                .inv_take_from_slot(i)
                .map(|item| (DragOrigin::CombatSlot(i), item)),
            ModSlot { slot_idx, mod_slot } => game
                .inv_remove_attachment(slot_idx, mod_slot)
                .map(|a| (DragOrigin::ModSlot(slot_idx), InvItemKind::Attachment(a))),
            ArmorSlot => game
                .inv_take_armor()
                .map(|a| (DragOrigin::ArmorSlot, InvItemKind::Armor(a))),
            BackpackSlot => game
                .player
                .inventory
                .backpack
                .map(|p| (DragOrigin::BackpackSlot, InvItemKind::Backpack(p))),
        };
        if let Some((origin, item)) = source {
            execute_drop(game, DragState { origin, item }, pointer)
        }
    }
}
