use macroquad::prelude::*;

use crate::ammo::AmmoCaliber;
use crate::arena::{HEIGHT, WIDTH};
use crate::armor::ArmorLevel;
use crate::attachments::AttachmentSlot;
use crate::game::{EquippedSlotRef, Game, VicinityDisplay, VicinityEntry, VicinityRef};
use crate::gear_art::GearSprites;
use crate::grenade::{
    GrenadeKind, MAX_THROWABLE_STACK, SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM,
    SLOT_THROWABLE, SlotItem, slot_accepts,
};
use crate::inventory::{BASE_CAPACITY, InvItemKind};
use crate::localization::Language;
use crate::pixel_text::{label, width};
use crate::view::draw_throwable_silhouette_outlined;
use crate::weapon::{HEALTH_UNITS_PER_POINT, WeaponKind};
use crate::weapon_art::WeaponSprites;

const DRAG_THRESHOLD: f32 = 3.0;
const ROW_H: f32 = 22.0;
const ROW_GAP: f32 = 2.0;
const ROW_PITCH: f32 = ROW_H + ROW_GAP;

const VICINITY_RECT: Rect = Rect::new(8.0, 14.0, 128.0, 250.0);
const VICINITY_LIST_RECT: Rect = Rect::new(12.0, 33.0, 120.0, 214.0);

const BAG_RECT: Rect = Rect::new(140.0, 14.0, 168.0, 250.0);
const BAG_LIST_RECT: Rect = Rect::new(144.0, 43.0, 160.0, 216.0);

const HELMET_RECT: Rect = Rect::new(312.0, 14.0, 51.0, 56.0);
const ARMOR_RECT: Rect = Rect::new(366.0, 14.0, 51.0, 56.0);
const PACK_GEAR_RECT: Rect = Rect::new(420.0, 14.0, 52.0, 56.0);

const BACKDROP: Color = Color::new(0.03, 0.05, 0.08, 0.72);
const INK: Color = color_u8!(10, 15, 22, 238);
const PANEL: Color = color_u8!(18, 25, 34, 224);
const SLOT_BG: Color = color_u8!(14, 20, 28, 235);
const CELL_LINE: Color = color_u8!(52, 68, 88, 220);
const MOD_BG: Color = color_u8!(14, 20, 28, 210);
const MOD_LINE: Color = color_u8!(44, 56, 72, 185);
const EDGE: Color = color_u8!(68, 86, 108, 255);
const EDGE_HI: Color = color_u8!(132, 160, 188, 255);
const MUTED: Color = color_u8!(132, 148, 166, 255);
const IVORY: Color = color_u8!(234, 236, 228, 255);
const GOLD: Color = color_u8!(242, 196, 98, 255);
const AQUA: Color = color_u8!(102, 198, 228, 255);
const CORAL: Color = color_u8!(228, 96, 92, 255);
const VALID_EDGE: Color = color_u8!(92, 224, 174, 255);

#[derive(Clone, Copy)]
enum PendingOrigin {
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
struct PendingPress {
    origin: PendingOrigin,
    pressed_at: Vec2,
    item: InvItemKind,
}

#[derive(Clone, Copy)]
enum DragOrigin {
    BagItem,
    CombatSlot(usize),
    ModSlot(usize),
    ArmorSlot,
    BackpackSlot,
    Vicinity(VicinityRef),
}

#[derive(Clone, Copy)]
struct DragState {
    origin: DragOrigin,
    item: InvItemKind,
}

#[derive(Clone, Copy)]
enum DropTarget {
    Ground,
    Bag { valid: bool },
    CombatSlot { idx: usize, valid: bool },
    ModSlot { slot_idx: usize, valid: bool },
    ArmorSlot { valid: bool },
    BackpackSlot { valid: bool },
    None,
}

#[derive(Default)]
pub struct InventoryUi {
    pub open: bool,
    vicinity_scroll: f32,
    bag_scroll: f32,
    pending: Option<PendingPress>,
    drag: Option<DragState>,
}

impl InventoryUi {
    pub fn toggle(&mut self, game: &mut Game) {
        if self.open {
            self.close(game);
        } else {
            self.open = true;
            self.vicinity_scroll = 0.0;
            self.bag_scroll = 0.0;
            self.pending = None;
            self.drag = None;
        }
    }

    pub fn close(&mut self, game: &mut Game) {
        self.pending = None;
        if let Some(drag) = self.drag.take() {
            restore_drag(game, drag);
        }
        self.open = false;
    }

    pub fn update_and_draw(
        &mut self,
        game: &mut Game,
        weapons: &WeaponSprites,
        gear: &GearSprites,
        language: Language,
        pointer: Vec2,
        suppress_input: bool,
    ) {
        if !self.open {
            return;
        }

        let vicinity = game.vicinity_items();
        let max_vscroll = list_max_scroll(vicinity.len(), VICINITY_LIST_RECT.h);
        let max_bscroll = list_max_scroll(game.player.inventory.items.len(), BAG_LIST_RECT.h);
        self.vicinity_scroll = self.vicinity_scroll.clamp(0.0, max_vscroll);
        self.bag_scroll = self.bag_scroll.clamp(0.0, max_bscroll);

        if !suppress_input {
            self.handle_input(game, &vicinity, (max_vscroll, max_bscroll), pointer);
        } else {
            self.pending = None;
        }

        let drop_target = self.drag.map(|drag| resolve_drop_target(game, drag, pointer));

        self.draw_overlay(
            game,
            (weapons, gear),
            language,
            pointer,
            &game.vicinity_items(),
            drop_target,
        );
    }

    fn handle_input(
        &mut self,
        game: &mut Game,
        vicinity: &[VicinityEntry],
        (max_vscroll, max_bscroll): (f32, f32),
        pointer: Vec2,
    ) {
        let wheel = mouse_wheel().1;
        if wheel.abs() > 0.01 {
            let step = 20.0;
            if VICINITY_RECT.contains(pointer) {
                self.vicinity_scroll =
                    (self.vicinity_scroll - wheel.signum() * step).clamp(0.0, max_vscroll);
            } else if BAG_RECT.contains(pointer) {
                self.bag_scroll =
                    (self.bag_scroll - wheel.signum() * step).clamp(0.0, max_bscroll);
            }
        }

        if self.drag.is_some() {
            if is_mouse_button_pressed(MouseButton::Right) {
                let cancelled = self.drag.take().unwrap();
                restore_drag(game, cancelled);
                self.pending = None;
                return;
            }
            if is_mouse_button_released(MouseButton::Left) || !is_mouse_button_down(MouseButton::Left)
            {
                let finished = self.drag.take().unwrap();
                execute_drop(game, finished, pointer);
                self.pending = None;
            }
            return;
        }

        if let Some(pending) = self.pending {
            if !is_mouse_button_down(MouseButton::Left) {
                self.pending = None;
                if let PendingOrigin::CombatSlot(idx) = pending.origin
                    && combat_slot_hit_rect(idx).contains(pointer)
                {
                    game.select_combat_slot(idx);
                }
                return;
            }
            if pointer.distance(pending.pressed_at) >= DRAG_THRESHOLD {
                self.pending = None;
                self.begin_drag_from_pending(game, pending);
            }
            return;
        }

        if is_mouse_button_pressed(MouseButton::Right) {
            self.handle_right_click(game, vicinity, pointer);
            return;
        }

        if is_mouse_button_pressed(MouseButton::Left) {
            self.handle_left_press(game, vicinity, pointer);
        }
    }

    fn handle_right_click(&mut self, game: &mut Game, vicinity: &[VicinityEntry], pointer: Vec2) {
        if let Some(entry) = hit_vicinity(vicinity, self.vicinity_scroll, pointer) {
            let _ = game.inv_quick_move_vicinity(entry.reference);
            return;
        }
        if let Some(bag_id) = hit_bag_item(game, self.bag_scroll, pointer) {
            let _ = game.inv_quick_move_container(bag_id);
            return;
        }
        for idx in 0..4 {
            if let Some(mod_slot) = hit_mod_slot(idx, pointer) {
                if let Some(removed) = game.inv_remove_attachment(idx, mod_slot) {
                    game.inv_store_or_drop(InvItemKind::Attachment(removed));
                }
                return;
            }
            if combat_slot_hit_rect(idx).contains(pointer) {
                let _ = game.inv_quick_move_equipped(EquippedSlotRef::Combat(idx));
                return;
            }
        }
        if ARMOR_RECT.contains(pointer) {
            let _ = game.inv_quick_move_equipped(EquippedSlotRef::Armor);
            return;
        }
        if PACK_GEAR_RECT.contains(pointer) {
            let _ = game.inv_quick_move_equipped(EquippedSlotRef::Backpack);
        }
    }

    fn handle_left_press(&mut self, game: &mut Game, vicinity: &[VicinityEntry], pointer: Vec2) {
        if let Some(entry) = hit_vicinity(vicinity, self.vicinity_scroll, pointer) {
            match entry.display {
                VicinityDisplay::Crate => {
                    let _ = game.inv_quick_move_vicinity(entry.reference);
                }
                VicinityDisplay::Item(item) => {
                    self.pending = Some(PendingPress {
                        origin: PendingOrigin::Vicinity(entry.reference),
                        pressed_at: pointer,
                        item,
                    });
                }
            }
            return;
        }

        if let Some(bag_id) = hit_bag_item(game, self.bag_scroll, pointer)
            && let Some(entry) = game.player.inventory.items.iter().find(|it| it.id == bag_id)
        {
            self.pending = Some(PendingPress {
                origin: PendingOrigin::BagItem(bag_id),
                pressed_at: pointer,
                item: entry.kind,
            });
            return;
        }

        for idx in 0..4 {
            if let Some(mod_slot) = hit_mod_slot(idx, pointer)
                && let Some(entry) = game.player.loadout.slot(idx)
                && let Some(att) = entry.attachments.get(mod_slot)
            {
                self.pending = Some(PendingPress {
                    origin: PendingOrigin::ModSlot {
                        slot_idx: idx,
                        mod_slot,
                    },
                    pressed_at: pointer,
                    item: InvItemKind::Attachment(att),
                });
                return;
            }
            if combat_slot_hit_rect(idx).contains(pointer)
                && let Some(entry) = game.player.loadout.slot(idx)
            {
                self.pending = Some(PendingPress {
                    origin: PendingOrigin::CombatSlot(idx),
                    pressed_at: pointer,
                    item: InvItemKind::from_slot_entry(entry),
                });
                return;
            }
        }

        if ARMOR_RECT.contains(pointer) && game.player.armor.is_intact() {
            self.pending = Some(PendingPress {
                origin: PendingOrigin::ArmorSlot,
                pressed_at: pointer,
                item: InvItemKind::Armor(game.player.armor),
            });
            return;
        }

        if PACK_GEAR_RECT.contains(pointer)
            && let Some(kind) = game.player.inventory.backpack
        {
            self.pending = Some(PendingPress {
                origin: PendingOrigin::BackpackSlot,
                pressed_at: pointer,
                item: InvItemKind::Backpack(kind),
            });
        }
    }

    fn begin_drag_from_pending(&mut self, game: &mut Game, pending: PendingPress) {
        match pending.origin {
            PendingOrigin::BagItem(item_id) => {
                if let Some(taken) = game.player.inventory.take_item(item_id) {
                    self.drag = Some(DragState {
                        origin: DragOrigin::BagItem,
                        item: taken.kind,
                    });
                }
            }
            PendingOrigin::CombatSlot(idx) => {
                if let Some(taken) = game.inv_take_from_slot(idx) {
                    self.drag = Some(DragState {
                        origin: DragOrigin::CombatSlot(idx),
                        item: taken,
                    });
                }
            }
            PendingOrigin::ModSlot { slot_idx, mod_slot } => {
                if let Some(att) = game.inv_remove_attachment(slot_idx, mod_slot) {
                    self.drag = Some(DragState {
                        origin: DragOrigin::ModSlot(slot_idx),
                        item: InvItemKind::Attachment(att),
                    });
                }
            }
            PendingOrigin::ArmorSlot => {
                if let Some(vest) = game.inv_take_armor() {
                    self.drag = Some(DragState {
                        origin: DragOrigin::ArmorSlot,
                        item: InvItemKind::Armor(vest),
                    });
                }
            }
            PendingOrigin::BackpackSlot => {
                self.drag = Some(DragState {
                    origin: DragOrigin::BackpackSlot,
                    item: pending.item,
                });
            }
            PendingOrigin::Vicinity(vref) => {
                self.drag = Some(DragState {
                    origin: DragOrigin::Vicinity(vref),
                    item: pending.item,
                });
            }
        }
    }

    fn draw_overlay(
        &self,
        game: &Game,
        (weapons, gear): (&WeaponSprites, &GearSprites),
        language: Language,
        pointer: Vec2,
        vicinity: &[VicinityEntry],
        drop_target: Option<DropTarget>,
    ) {
        draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, BACKDROP);

        label(
            language.text("INVENTORY", "战术背包"),
            8.0,
            3.0,
            0.9,
            GOLD,
        );
        let hint = language.text(
            "[TAB/ESC] CLOSE  [DRAG] MOVE/DROP  [RMB] QUICK",
            "[TAB/ESC] 关闭  [拖拽] 装卸/丢弃  [右键] 快捷移动",
        );
        label(
            hint,
            WIDTH - 8.0 - width(hint, 0.72),
            4.0,
            0.72,
            MUTED,
        );

        self.draw_vicinity_panel(game, (weapons, gear), language, pointer, vicinity, drop_target);
        self.draw_bag_panel(game, (weapons, gear), language, pointer, drop_target);
        self.draw_right_panels(game, (weapons, gear), language, pointer, drop_target);

        if let Some(drag) = self.drag {
            self.draw_drag_ghost(weapons, gear, pointer, drag, drop_target);
        } else {
            self.draw_hover_tooltip(game, language, pointer, vicinity);
        }
    }

    fn draw_vicinity_panel(
        &self,
        game: &Game,
        (weapons, gear): (&WeaponSprites, &GearSprites),
        language: Language,
        pointer: Vec2,
        vicinity: &[VicinityEntry],
        drop_target: Option<DropTarget>,
    ) {
        let drop_hovered = matches!(drop_target, Some(DropTarget::Ground));
        let border = if drop_hovered { GOLD } else { EDGE };
        draw_box(VICINITY_RECT, PANEL, border);

        label(
            language.text("VICINITY", "地面物资"),
            VICINITY_RECT.x + 5.0,
            VICINITY_RECT.y + 4.0,
            0.85,
            AQUA,
        );
        let count_s = vicinity.len().to_string();
        label(
            &count_s,
            VICINITY_RECT.right() - 5.0 - width(&count_s, 0.78),
            VICINITY_RECT.y + 5.0,
            0.78,
            MUTED,
        );
        draw_line(
            VICINITY_RECT.x + 4.0,
            VICINITY_RECT.y + 15.0,
            VICINITY_RECT.right() - 4.0,
            VICINITY_RECT.y + 15.0,
            1.0,
            CELL_LINE,
        );

        for (idx, entry) in vicinity.iter().enumerate() {
            let y = VICINITY_LIST_RECT.y + idx as f32 * ROW_PITCH - self.vicinity_scroll;
            if y + ROW_H < VICINITY_LIST_RECT.y || y > VICINITY_LIST_RECT.bottom() {
                continue;
            }
            let row = Rect::new(VICINITY_LIST_RECT.x, y, VICINITY_LIST_RECT.w, ROW_H);
            let hovered =
                self.drag.is_none() && row.contains(pointer) && VICINITY_LIST_RECT.contains(pointer);
            draw_box(row, SLOT_BG, if hovered { EDGE_HI } else { CELL_LINE });
            draw_list_row_content(game, (weapons, gear), language, row, entry.display);
        }

        if vicinity.is_empty() && !drop_hovered {
            let empty = language.text("NOTHING NEARBY", "附近无物资");
            let tw = width(empty, 0.72);
            label(
                empty,
                (VICINITY_RECT.x + (VICINITY_RECT.w - tw) * 0.5).round(),
                VICINITY_RECT.y + 114.0,
                0.72,
                MUTED,
            );
        }

        if drop_hovered {
            draw_box(
                Rect::new(
                    VICINITY_RECT.x + 2.0,
                    VICINITY_RECT.y + 17.0,
                    VICINITY_RECT.w - 4.0,
                    VICINITY_RECT.h - 19.0,
                ),
                Color::new(0.95, 0.76, 0.34, 0.22),
                GOLD,
            );
            let msg = language.text("RELEASE TO DROP", "松开丢弃到地面");
            let tw = width(msg, 0.8);
            label(
                msg,
                (VICINITY_RECT.x + (VICINITY_RECT.w - tw) * 0.5).round(),
                VICINITY_RECT.y + 122.0,
                0.8,
                GOLD,
            );
        } else {
            let tip = language.text("DRAG DROP · RMB LOOT", "拖入丢弃 · 右键拾取");
            label(
                tip,
                VICINITY_RECT.x + 5.0,
                VICINITY_RECT.bottom() - 11.0,
                0.68,
                MUTED,
            );
        }
    }

    fn draw_bag_panel(
        &self,
        game: &Game,
        (weapons, gear): (&WeaponSprites, &GearSprites),
        language: Language,
        pointer: Vec2,
        drop_target: Option<DropTarget>,
    ) {
        let bag_hovered = matches!(drop_target, Some(DropTarget::Bag { .. }));
        let border = match drop_target {
            Some(DropTarget::Bag { valid: true }) => VALID_EDGE,
            Some(DropTarget::Bag { valid: false }) => CORAL,
            _ => EDGE,
        };
        draw_box(BAG_RECT, PANEL, border);

        label(
            language.text("BACKPACK", "背包"),
            BAG_RECT.x + 6.0,
            BAG_RECT.y + 4.0,
            0.85,
            IVORY,
        );
        let used = game.player.inventory.used_capacity();
        let max_cap = game.player.inventory.max_capacity();
        let cap_s = format!("{used}/{max_cap}");
        let cap_col = if used > max_cap.saturating_mul(85) / 100 {
            GOLD
        } else {
            AQUA
        };
        label(
            &cap_s,
            BAG_RECT.right() - 6.0 - width(&cap_s, 0.76),
            BAG_RECT.y + 5.0,
            0.76,
            cap_col,
        );

        // Capacity meter bar (with projected addition preview during drag).
        let bar = Rect::new(BAG_RECT.x + 5.0, BAG_RECT.y + 17.0, BAG_RECT.w - 10.0, 6.0);
        draw_box(bar, SLOT_BG, CELL_LINE);
        let max_f = f32::from(max_cap.max(1));
        let inner_w = (bar.w - 2.0).max(0.0);
        let cur_w = (inner_w * (f32::from(used) / max_f).clamp(0.0, 1.0)).round();
        if cur_w > 0.0 {
            draw_rectangle(bar.x + 1.0, bar.y + 1.0, cur_w, bar.h - 2.0, cap_col);
        }
        if bag_hovered && let Some(drag) = self.drag {
            let add = drag.item.total_weight();
            let valid = matches!(drop_target, Some(DropTarget::Bag { valid: true }));
            let next_w = (inner_w * (f32::from(used + add) / max_f).clamp(0.0, 1.0)).round();
            let seg_w = (next_w - cur_w).max(2.0).min(inner_w - cur_w);
            if seg_w > 0.0 {
                draw_rectangle(
                    bar.x + 1.0 + cur_w,
                    bar.y + 1.0,
                    seg_w,
                    bar.h - 2.0,
                    if valid { VALID_EDGE } else { CORAL },
                );
            }
        }

        // Brief weight column header line.
        let hint_l = language.text("ITEM", "物品名称");
        let hint_r = language.text("WT", "重量");
        label(hint_l, BAG_RECT.x + 6.0, BAG_RECT.y + 26.0, 0.64, MUTED);
        label(
            hint_r,
            BAG_RECT.right() - 6.0 - width(hint_r, 0.64),
            BAG_RECT.y + 26.0,
            0.64,
            MUTED,
        );

        for (idx, entry) in game.player.inventory.items.iter().enumerate() {
            let y = BAG_LIST_RECT.y + idx as f32 * ROW_PITCH - self.bag_scroll;
            if y + ROW_H < BAG_LIST_RECT.y || y > BAG_LIST_RECT.bottom() {
                continue;
            }
            let row = Rect::new(BAG_LIST_RECT.x, y, BAG_LIST_RECT.w, ROW_H);
            let hovered =
                self.drag.is_none() && row.contains(pointer) && BAG_LIST_RECT.contains(pointer);
            draw_box(row, SLOT_BG, if hovered { EDGE_HI } else { CELL_LINE });
            draw_list_row_content(
                game,
                (weapons, gear),
                language,
                row,
                VicinityDisplay::Item(entry.kind),
            );
        }

        if game.player.inventory.items.is_empty() {
            let msg = language.text("EMPTY · DRAG HERE", "背包空 · 拖拽至此");
            let tw = width(msg, 0.74);
            label(
                msg,
                (BAG_RECT.x + (BAG_RECT.w - tw) * 0.5).round(),
                BAG_RECT.y + 132.0,
                0.74,
                MUTED,
            );
        }

        if let Some(DropTarget::Bag { valid: false }) = drop_target
            && let Some(drag) = self.drag
        {
            let msg = format!(
                "{} (+{})",
                language.text("OVERWEIGHT", "容量不足"),
                drag.item.total_weight()
            );
            let banner = Rect::new(BAG_RECT.x + 4.0, BAG_RECT.bottom() - 18.0, BAG_RECT.w - 8.0, 14.0);
            draw_box(banner, Color::new(0.45, 0.12, 0.14, 0.92), CORAL);
            let tw = width(&msg, 0.7);
            label(
                &msg,
                (banner.x + (banner.w - tw) * 0.5).round(),
                banner.y + 4.0,
                0.7,
                CORAL,
            );
        }
    }

    fn draw_right_panels(
        &self,
        game: &Game,
        (weapons, gear): (&WeaponSprites, &GearSprites),
        language: Language,
        pointer: Vec2,
        drop_target: Option<DropTarget>,
    ) {
        // Top gear row: Helmet (placeholder) | Armor | Backpack
        draw_box(HELMET_RECT, PANEL, EDGE);
        label(
            language.text("HELMET", "头盔"),
            HELMET_RECT.x + 4.0,
            HELMET_RECT.y + 4.0,
            0.72,
            MUTED,
        );
        draw_helmet_placeholder(vec2(HELMET_RECT.x + 12.0, HELMET_RECT.y + 20.0));
        label(
            language.text("RES", "预留"),
            HELMET_RECT.x + 12.0,
            HELMET_RECT.bottom() - 11.0,
            0.66,
            MUTED,
        );
        draw_vertical_durability_bar(
            Rect::new(HELMET_RECT.right() - 7.0, HELMET_RECT.y + 6.0, 4.0, HELMET_RECT.h - 12.0),
            0.0,
            MUTED,
        );

        let armor_border = match drop_target {
            Some(DropTarget::ArmorSlot { valid: true }) => VALID_EDGE,
            Some(DropTarget::ArmorSlot { valid: false }) => CORAL,
            _ if self.drag.is_none() && ARMOR_RECT.contains(pointer) => EDGE_HI,
            _ => EDGE,
        };
        draw_box(ARMOR_RECT, PANEL, armor_border);
        label(
            language.text("ARMOR", "防弹衣"),
            ARMOR_RECT.x + 4.0,
            ARMOR_RECT.y + 4.0,
            0.72,
            if game.player.armor.is_intact() {
                AQUA
            } else {
                MUTED
            },
        );
        let armor_bar =
            Rect::new(ARMOR_RECT.right() - 7.0, ARMOR_RECT.y + 6.0, 4.0, ARMOR_RECT.h - 12.0);
        if game.player.armor.is_intact() {
            gear.draw_armor(
                game.player.armor.level,
                vec2(ARMOR_RECT.x + 22.0, ARMOR_RECT.y + 28.0),
                vec2(24.0, 24.0),
                WHITE,
            );
            let dur_pts =
                (game.player.armor.durability_units as f32 / f32::from(HEALTH_UNITS_PER_POINT))
                    .ceil() as u32;
            let info = format!("L{} {}", game.player.armor.level.tier(), dur_pts);
            label(&info, ARMOR_RECT.x + 4.0, ARMOR_RECT.bottom() - 11.0, 0.68, GOLD);
            draw_vertical_durability_bar(
                armor_bar,
                game.player.armor.durability_ratio(),
                armor_color(game.player.armor.level),
            );
        } else {
            draw_box(
                Rect::new(ARMOR_RECT.x + 11.0, ARMOR_RECT.y + 18.0, 20.0, 20.0),
                SLOT_BG,
                CELL_LINE,
            );
            label(
                language.text("NONE", "无"),
                ARMOR_RECT.x + 17.0,
                ARMOR_RECT.bottom() - 11.0,
                0.66,
                MUTED,
            );
            draw_vertical_durability_bar(armor_bar, 0.0, MUTED);
        }

        let pack_border = match drop_target {
            Some(DropTarget::BackpackSlot { valid: true }) => VALID_EDGE,
            Some(DropTarget::BackpackSlot { valid: false }) => CORAL,
            _ if self.drag.is_none() && PACK_GEAR_RECT.contains(pointer) => EDGE_HI,
            _ => EDGE,
        };
        draw_box(PACK_GEAR_RECT, PANEL, pack_border);
        label(
            language.text("PACK", "背包位"),
            PACK_GEAR_RECT.x + 4.0,
            PACK_GEAR_RECT.y + 4.0,
            0.72,
            if game.player.inventory.backpack.is_some() {
                AQUA
            } else {
                MUTED
            },
        );
        if let Some(kind) = game.player.inventory.backpack {
            let tint = if matches!(self.drag.map(|d| d.origin), Some(DragOrigin::BackpackSlot)) {
                Color::new(1.0, 1.0, 1.0, 0.45)
            } else {
                WHITE
            };
            gear.draw_backpack(
                kind,
                vec2(PACK_GEAR_RECT.x + 26.0, PACK_GEAR_RECT.y + 28.0),
                vec2(24.0, 24.0),
                tint,
            );
            let s = format!("L{}+{}", kind.tier(), kind.capacity_bonus());
            label(&s, PACK_GEAR_RECT.x + 4.0, PACK_GEAR_RECT.bottom() - 11.0, 0.65, GOLD);
        } else {
            draw_box(
                Rect::new(PACK_GEAR_RECT.x + 16.0, PACK_GEAR_RECT.y + 18.0, 20.0, 20.0),
                SLOT_BG,
                CELL_LINE,
            );
            label(
                language.text("NONE", "无"),
                PACK_GEAR_RECT.x + 21.0,
                PACK_GEAR_RECT.bottom() - 11.0,
                0.66,
                MUTED,
            );
        }

        // Primary 1 & Primary 2 rows + interactive 2x3 mod grids
        for &(slot_idx, row_rect, title) in &[
            (
                SLOT_PRIMARY_1,
                Rect::new(312.0, 74.0, 160.0, 48.0),
                language.text("[1] PRIMARY 1", "[1] 主武器1"),
            ),
            (
                SLOT_PRIMARY_2,
                Rect::new(312.0, 125.0, 160.0, 48.0),
                language.text("[2] PRIMARY 2", "[2] 主武器2"),
            ),
        ] {
            let hit_rect = combat_slot_hit_rect(slot_idx);
            let border = combat_slot_border(game, slot_idx, hit_rect, pointer, drop_target);
            draw_box(row_rect, PANEL, border);
            let active = game.player.loadout.active == slot_idx;
            if active {
                draw_rectangle(row_rect.x + 2.0, row_rect.y + 2.0, 2.0, row_rect.h - 4.0, GOLD);
            }
            label(
                title,
                row_rect.x + 7.0,
                row_rect.y + 3.0,
                0.76,
                if active { GOLD } else { MUTED },
            );
            draw_combat_slot_contents(game, weapons, language, hit_rect, slot_idx);
            draw_weapon_mod_grid(
                game,
                gear,
                language,
                slot_idx,
                pointer,
                self.drag,
                drop_target,
            );
        }

        // Sidearm row + interactive 3x2 mod grid
        let sidearm_row = Rect::new(312.0, 176.0, 160.0, 42.0);
        let sidearm_hit = combat_slot_hit_rect(SLOT_SIDEARM);
        let sidearm_border = combat_slot_border(game, SLOT_SIDEARM, sidearm_hit, pointer, drop_target);
        draw_box(sidearm_row, PANEL, sidearm_border);
        let side_active = game.player.loadout.active == SLOT_SIDEARM;
        if side_active {
            draw_rectangle(
                sidearm_row.x + 2.0,
                sidearm_row.y + 2.0,
                2.0,
                sidearm_row.h - 4.0,
                GOLD,
            );
        }
        label(
            language.text("[3] SIDEARM", "[3] 副武器"),
            sidearm_row.x + 7.0,
            sidearm_row.y + 3.0,
            0.74,
            if side_active { GOLD } else { MUTED },
        );
        if game.player.loadout.slot(SLOT_SIDEARM).is_none() {
            label(
                language.text("MELEE / PISTOL", "冷兵器 / 手枪"),
                sidearm_row.x + 7.0,
                sidearm_row.y + 21.0,
                0.68,
                MUTED,
            );
        } else {
            draw_combat_slot_contents(game, weapons, language, sidearm_hit, SLOT_SIDEARM);
        }
        draw_weapon_mod_grid(
            game,
            gear,
            language,
            SLOT_SIDEARM,
            pointer,
            self.drag,
            drop_target,
        );

        // Throwable row
        let throw_row = combat_slot_hit_rect(SLOT_THROWABLE);
        let throw_border = combat_slot_border(game, SLOT_THROWABLE, throw_row, pointer, drop_target);
        draw_box(throw_row, PANEL, throw_border);
        let throw_active = game.player.loadout.active == SLOT_THROWABLE;
        if throw_active {
            draw_rectangle(throw_row.x + 2.0, throw_row.y + 2.0, 2.0, throw_row.h - 4.0, GOLD);
        }
        label(
            language.text("[4] THROWABLE", "[4] 手雷位"),
            throw_row.x + 7.0,
            throw_row.y + 3.0,
            0.74,
            if throw_active { GOLD } else { MUTED },
        );
        if game.player.loadout.slot(SLOT_THROWABLE).is_none() {
            label(
                language.text("FRAG / SMOKE / FIRE", "手雷 / 烟雾 / 燃烧"),
                throw_row.x + 7.0,
                throw_row.y + 21.0,
                0.68,
                MUTED,
            );
        } else {
            draw_combat_slot_contents(game, weapons, language, throw_row, SLOT_THROWABLE);
        }
    }

    fn draw_drag_ghost(
        &self,
        weapons: &WeaponSprites,
        gear: &GearSprites,
        pointer: Vec2,
        drag: DragState,
        drop_target: Option<DropTarget>,
    ) {
        let rect = Rect::new(
            (pointer.x - 16.0).round(),
            (pointer.y - 16.0).round(),
            32.0,
            32.0,
        );
        let edge = match drop_target {
            Some(DropTarget::Ground) => GOLD,
            Some(DropTarget::Bag { valid: true })
            | Some(DropTarget::CombatSlot { valid: true, .. })
            | Some(DropTarget::ModSlot { valid: true, .. })
            | Some(DropTarget::ArmorSlot { valid: true })
            | Some(DropTarget::BackpackSlot { valid: true }) => VALID_EDGE,
            Some(DropTarget::Bag { valid: false })
            | Some(DropTarget::CombatSlot { valid: false, .. })
            | Some(DropTarget::ModSlot { valid: false, .. })
            | Some(DropTarget::ArmorSlot { valid: false })
            | Some(DropTarget::BackpackSlot { valid: false }) => CORAL,
            _ => IVORY,
        };
        draw_box(rect, Color::new(0.14, 0.20, 0.28, 0.88), edge);
        draw_inv_item_visual(weapons, gear, rect, drag.item);
        let wt = drag.item.total_weight().to_string();
        label(
            &wt,
            rect.right() - width(&wt, 0.65) - 2.0,
            rect.bottom() - 7.0,
            0.65,
            GOLD,
        );
    }

    fn draw_hover_tooltip(
        &self,
        game: &Game,
        language: Language,
        pointer: Vec2,
        vicinity: &[VicinityEntry],
    ) {
        let hovered = if let Some(entry) = hit_vicinity(vicinity, self.vicinity_scroll, pointer) {
            match entry.display {
                VicinityDisplay::Crate => Some((
                    language.text("SUPPLY CRATE", "补给箱"),
                    language.text("CLICK TO OPEN", "点击开启").to_owned(),
                )),
                VicinityDisplay::Item(item) => Some(describe_item(game, language, item)),
            }
        } else if let Some(bag_id) = hit_bag_item(game, self.bag_scroll, pointer) {
            game.player
                .inventory
                .items
                .iter()
                .find(|it| it.id == bag_id)
                .map(|e| describe_item(game, language, e.kind))
        } else if let Some(slot_idx) = (0..4).find(|&i| combat_slot_hit_rect(i).contains(pointer)) {
            game.player
                .loadout
                .slot(slot_idx)
                .map(|e| describe_item(game, language, InvItemKind::from_slot_entry(e)))
        } else if ARMOR_RECT.contains(pointer) && game.player.armor.is_intact() {
            Some(describe_item(game, language, InvItemKind::Armor(game.player.armor)))
        } else if PACK_GEAR_RECT.contains(pointer) {
            game.player
                .inventory
                .backpack
                .map(|k| describe_item(game, language, InvItemKind::Backpack(k)))
        } else {
            None
        };

        let Some((title, sub)) = hovered else {
            return;
        };
        let pad = 4.0;
        let tw = width(title, 0.78).max(width(&sub, 0.68)) + pad * 2.0;
        let th = if sub.is_empty() { 14.0 } else { 23.0 };
        let tx = (pointer.x + 8.0).clamp(4.0, WIDTH - tw - 4.0);
        let ty = (pointer.y + 10.0).clamp(4.0, HEIGHT - th - 4.0);
        let tip = Rect::new(tx.round(), ty.round(), tw.ceil(), th);
        draw_box(tip, INK, EDGE_HI);
        label(title, tip.x + pad, tip.y + 3.0, 0.78, IVORY);
        if !sub.is_empty() {
            label(&sub, tip.x + pad, tip.y + 13.0, 0.68, AQUA);
        }
    }
}

fn combat_slot_hit_rect(slot_idx: usize) -> Rect {
    match slot_idx {
        SLOT_PRIMARY_1 => Rect::new(312.0, 74.0, 128.0, 48.0),
        SLOT_PRIMARY_2 => Rect::new(312.0, 125.0, 128.0, 48.0),
        SLOT_SIDEARM => Rect::new(312.0, 176.0, 118.0, 42.0),
        _ => Rect::new(312.0, 221.0, 160.0, 43.0),
    }
}

fn mod_cell_rect(slot_idx: usize, mod_slot: AttachmentSlot) -> Option<Rect> {
    let i = mod_slot.index();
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

fn hit_mod_slot(slot_idx: usize, pointer: Vec2) -> Option<AttachmentSlot> {
    AttachmentSlot::ALL
        .into_iter()
        .find(|&ms| mod_cell_rect(slot_idx, ms).is_some_and(|r| r.contains(pointer)))
}

fn list_max_scroll(count: usize, view_h: f32) -> f32 {
    let total_h = if count == 0 {
        0.0
    } else {
        count as f32 * ROW_H + (count - 1) as f32 * ROW_GAP
    };
    (total_h - view_h).max(0.0)
}

fn hit_list_idx(rect: Rect, count: usize, scroll: f32, pointer: Vec2) -> Option<usize> {
    if !rect.contains(pointer) {
        return None;
    }
    let rel_y = pointer.y - rect.y + scroll;
    if rel_y < 0.0 {
        return None;
    }
    let idx = (rel_y / ROW_PITCH) as usize;
    let inside_row = rel_y - idx as f32 * ROW_PITCH <= ROW_H;
    (inside_row && idx < count).then_some(idx)
}

fn hit_vicinity(vicinity: &[VicinityEntry], scroll: f32, pointer: Vec2) -> Option<VicinityEntry> {
    hit_list_idx(VICINITY_LIST_RECT, vicinity.len(), scroll, pointer).map(|i| vicinity[i])
}

fn hit_bag_item(game: &Game, scroll: f32, pointer: Vec2) -> Option<u32> {
    hit_list_idx(
        BAG_LIST_RECT,
        game.player.inventory.items.len(),
        scroll,
        pointer,
    )
    .map(|i| game.player.inventory.items[i].id)
}

fn resolve_drop_target(game: &Game, drag: DragState, pointer: Vec2) -> DropTarget {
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
        if let Some(mod_slot) = hit_mod_slot(idx, pointer) {
            let valid = if let InvItemKind::Attachment(att) = drag.item {
                att.slot() == mod_slot
                    && matches!(
                        game.player.loadout.slot(idx).map(|s| s.item),
                        Some(SlotItem::Weapon(w)) if game.player.profiles.attachment_slot_enabled(w, mod_slot)
                    )
            } else {
                false
            };
            return DropTarget::ModSlot {
                slot_idx: idx,
                valid,
            };
        }
        if combat_slot_hit_rect(idx).contains(pointer) {
            if let InvItemKind::Attachment(att) = drag.item {
                let valid = matches!(
                    game.player.loadout.slot(idx).map(|s| s.item),
                    Some(SlotItem::Weapon(w)) if game.player.profiles.attachment_slot_enabled(w, att.slot())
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

fn check_throwable_slot_room(game: &Game, idx: usize, item: InvItemKind) -> bool {
    if idx != SLOT_THROWABLE {
        return true;
    }
    if let InvItemKind::Throwable { kind, .. } = item
        && let Some(existing) = game.player.loadout.slot(SLOT_THROWABLE)
        && existing.item == SlotItem::Throwable(kind)
    {
        return existing.count < MAX_THROWABLE_STACK;
    }
    true
}

fn execute_drop(game: &mut Game, drag: DragState, pointer: Vec2) {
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
                Err(returned) => restore_drag_with_item(game, drag.origin, returned),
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
                    Err(back) => restore_drag_with_item(
                        game,
                        drag.origin,
                        InvItemKind::Attachment(back),
                    ),
                }
            } else {
                restore_drag_with_item(game, drag.origin, item);
            }
        }
        DropTarget::ArmorSlot { valid: true } => {
            let Some(item) = take_drag_item(game, drag) else {
                return;
            };
            if let InvItemKind::Armor(vest) = item {
                if let Some(prev) = game.inv_equip_armor(vest) {
                    return_leftover(game, drag.origin, InvItemKind::Armor(prev));
                }
            } else {
                restore_drag_with_item(game, drag.origin, item);
            }
        }
        DropTarget::BackpackSlot { valid: true } => {
            let Some(item) = take_drag_item(game, drag) else {
                return;
            };
            if let InvItemKind::Backpack(kind) = item {
                if let Some(prev) = game.inv_equip_backpack(kind) {
                    return_leftover(game, drag.origin, InvItemKind::Backpack(prev));
                }
            } else {
                restore_drag_with_item(game, drag.origin, item);
            }
        }
        _ => restore_drag(game, drag),
    }
}

fn take_drag_item(game: &mut Game, drag: DragState) -> Option<InvItemKind> {
    match drag.origin {
        DragOrigin::Vicinity(vref) => game.inv_take_from_vicinity(vref),
        DragOrigin::BackpackSlot => game.inv_take_backpack().map(InvItemKind::Backpack),
        _ => Some(drag.item),
    }
}

fn return_leftover(game: &mut Game, origin: DragOrigin, leftover: InvItemKind) {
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

fn restore_drag(game: &mut Game, drag: DragState) {
    restore_drag_with_item(game, drag.origin, drag.item);
}

fn restore_drag_with_item(game: &mut Game, origin: DragOrigin, item: InvItemKind) {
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

fn combat_slot_border(
    game: &Game,
    slot_idx: usize,
    rect: Rect,
    pointer: Vec2,
    drop_target: Option<DropTarget>,
) -> Color {
    match drop_target {
        Some(DropTarget::CombatSlot { idx, valid }) if idx == slot_idx => {
            if valid { VALID_EDGE } else { CORAL }
        }
        _ if rect.contains(pointer) => EDGE_HI,
        _ if game.player.loadout.active == slot_idx => GOLD,
        _ => EDGE,
    }
}

fn draw_combat_slot_contents(
    game: &Game,
    weapons: &WeaponSprites,
    language: Language,
    rect: Rect,
    slot_idx: usize,
) {
    let Some(entry) = game.player.loadout.slot(slot_idx) else {
        return;
    };
    let active = game.player.loadout.active == slot_idx;
    let tint = if active {
        WHITE
    } else {
        Color::new(0.86, 0.90, 0.96, 0.92)
    };
    match entry.item {
        SlotItem::Weapon(kind) => {
            let center = vec2(rect.x + rect.w * 0.5, rect.y + rect.h * 0.52);
            weapons.draw_sprite_box(
                kind,
                center,
                vec2(rect.w - 16.0, rect.h - 20.0),
                1.35,
                false,
                tint,
            );
            let name = game.player.profiles.name(kind, language);
            label(name, rect.x + 6.0, rect.bottom() - 10.0, 0.68, IVORY);
            let ammo = if active {
                if kind.magazine_fed() {
                    Some(game.player.carbine.rounds())
                } else if kind == WeaponKind::Shotgun {
                    Some(game.player.shotgun.rounds)
                } else if kind == WeaponKind::Crossbow {
                    Some(game.player.crossbow.ammo_in_rail())
                } else {
                    None
                }
            } else {
                entry.ammo
            };
            if let Some(rounds) = ammo {
                let cal_info = AmmoCaliber::for_weapon(kind)
                    .map(|cal| (cal.short_name(language), game.player.inventory.ammo_count(cal)));
                let s = if let Some((cname, res)) = cal_info {
                    format!("{rounds}/{res} {cname}")
                } else {
                    rounds.to_string()
                };
                label(
                    &s,
                    rect.right() - width(&s, 0.64) - 4.0,
                    rect.bottom() - 10.0,
                    0.64,
                    AQUA,
                );
            } else if let Some(cal) = AmmoCaliber::for_weapon(kind) {
                let res = game.player.inventory.ammo_count(cal);
                let s = format!("{res} {}", cal.short_name(language));
                label(
                    &s,
                    rect.right() - width(&s, 0.64) - 4.0,
                    rect.bottom() - 10.0,
                    0.64,
                    MUTED,
                );
            }
        }
        SlotItem::Throwable(gkind) => {
            let tint_col = if active {
                gkind.accent_color()
            } else {
                color_u8!(196, 206, 218, 255)
            };
            draw_throwable_silhouette_outlined(
                gkind,
                vec2(rect.x + rect.w * 0.5, rect.y + 22.0),
                1.35,
                INK,
                tint_col,
            );
            let name = match (gkind, language) {
                (GrenadeKind::Frag, Language::English) => "FRAG",
                (GrenadeKind::Frag, Language::SimplifiedChinese) => "破片手雷",
                (GrenadeKind::Smoke, Language::English) => "SMOKE",
                (GrenadeKind::Smoke, Language::SimplifiedChinese) => "烟雾弹",
                (GrenadeKind::Incendiary, Language::English) => "MOLOTOV",
                (GrenadeKind::Incendiary, Language::SimplifiedChinese) => "燃烧瓶",
            };
            label(name, rect.x + 7.0, rect.bottom() - 10.0, 0.68, IVORY);
            let s = format!("x{}", entry.count);
            label(
                &s,
                rect.right() - width(&s, 0.75) - 6.0,
                rect.bottom() - 10.0,
                0.75,
                GOLD,
            );
        }
    }
}

fn draw_list_row_content(
    game: &Game,
    (weapons, gear): (&WeaponSprites, &GearSprites),
    language: Language,
    row: Rect,
    display: VicinityDisplay,
) {
    let icon_rect = Rect::new(row.x + 2.0, row.y + 2.0, 26.0, row.h - 4.0);
    let text_x = icon_rect.right() + 4.0;
    match display {
        VicinityDisplay::Crate => {
            draw_box(icon_rect, Color::new(0.28, 0.22, 0.14, 0.9), GOLD);
            label("+", icon_rect.x + 10.0, icon_rect.y + 5.0, 0.9, GOLD);
            label(
                language.text("SUPPLY CRATE", "补给箱"),
                text_x,
                row.y + 4.0,
                0.72,
                GOLD,
            );
            label(
                language.text("CLICK OPEN", "点击开启"),
                text_x,
                row.y + 13.0,
                0.62,
                MUTED,
            );
        }
        VicinityDisplay::Item(item) => {
            draw_inv_item_visual(weapons, gear, icon_rect, item);
            let (title, sub) = describe_item_compact(game, language, item);
            label(title, text_x, row.y + 3.0, 0.7, IVORY);
            if !sub.is_empty() {
                label(&sub, text_x, row.y + 12.0, 0.62, AQUA);
            }
            let wt = item.total_weight().to_string();
            label(
                &wt,
                row.right() - width(&wt, 0.65) - 4.0,
                row.y + 12.0,
                0.65,
                GOLD,
            );
        }
    }
}

fn draw_inv_item_visual(
    weapons: &WeaponSprites,
    gear: &GearSprites,
    rect: Rect,
    item: InvItemKind,
) {
    let center = vec2(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
    let bounds = vec2((rect.w - 4.0).max(6.0), (rect.h - 4.0).max(6.0));
    match item {
        InvItemKind::Weapon { kind, .. } => {
            weapons.draw_sprite_box(kind, center, bounds, 1.5, false, WHITE);
        }
        InvItemKind::Throwable { kind, .. } => {
            let scale = ((rect.w.min(rect.h) - 4.0) / 10.0).clamp(0.85, 1.35);
            draw_throwable_silhouette_outlined(kind, center, scale, INK, kind.accent_color());
        }
        InvItemKind::Armor(vest) => {
            gear.draw_armor(vest.level, center, bounds, WHITE);
        }
        InvItemKind::Backpack(kind) => {
            gear.draw_backpack(kind, center, bounds, WHITE);
        }
        InvItemKind::Ammo { caliber, .. } => {
            gear.draw_ammo(caliber, center, bounds, WHITE);
        }
        InvItemKind::Attachment(att) => {
            gear.draw_attachment(att, center, bounds, WHITE);
        }
    }
}

fn draw_weapon_mod_grid(
    game: &Game,
    gear: &GearSprites,
    language: Language,
    slot_idx: usize,
    pointer: Vec2,
    drag: Option<DragState>,
    drop_target: Option<DropTarget>,
) {
    let weapon_kind = game.player.loadout.slot(slot_idx).and_then(|s| match s.item {
        SlotItem::Weapon(w) => Some(w),
        SlotItem::Throwable(_) => None,
    });
    let kit = game
        .player
        .loadout
        .slot(slot_idx)
        .map(|s| s.attachments)
        .unwrap_or_default();

    for mod_slot in AttachmentSlot::ALL {
        let Some(cell) = mod_cell_rect(slot_idx, mod_slot) else {
            continue;
        };
        let open = weapon_kind
            .is_some_and(|w| game.player.profiles.attachment_slot_enabled(w, mod_slot));
        let installed = kit.get(mod_slot);
        let hovered = cell.contains(pointer);

        let compatible_drag = drag.is_some_and(|d| {
            matches!(d.item, InvItemKind::Attachment(a) if a.slot() == mod_slot)
        });
        let border = if hovered && matches!(drop_target, Some(DropTarget::ModSlot { valid: false, .. }))
        {
            CORAL
        } else if open && compatible_drag {
            VALID_EDGE
        } else if hovered && weapon_kind.is_some() {
            GOLD
        } else if installed.is_some() {
            AQUA
        } else if weapon_kind.is_some() && !open {
            Color::new(0.45, 0.24, 0.24, 0.85)
        } else {
            MOD_LINE
        };
        let bg = if weapon_kind.is_some() && !open {
            color_u8!(18, 12, 16, 220)
        } else {
            MOD_BG
        };
        draw_rectangle(cell.x, cell.y, cell.w, cell.h, bg);
        draw_rectangle_lines(cell.x, cell.y, cell.w, cell.h, 1.0, border);

        if let Some(att) = installed {
            let center = vec2(cell.x + cell.w * 0.5, cell.y + cell.h * 0.5);
            gear.draw_attachment(
                att,
                center,
                vec2(cell.w - 2.0, cell.h - 2.0),
                WHITE,
            );
        } else if weapon_kind.is_some() && !open {
            let mark = "x";
            let tw = width(mark, 0.58);
            label(
                mark,
                (cell.x + (cell.w - tw) * 0.5).round(),
                (cell.y + cell.h * 0.5 - 3.5).round(),
                0.58,
                color_u8!(176, 74, 74, 195),
            );
        } else {
            let tag = mod_slot.short_label(language);
            let tw = width(tag, 0.50);
            label(
                tag,
                (cell.x + (cell.w - tw) * 0.5).round(),
                (cell.y + cell.h * 0.5 - 3.0).round(),
                0.50,
                Color::new(0.46, 0.54, 0.64, 0.72),
            );
        }
    }
}

fn draw_vertical_durability_bar(bar: Rect, ratio: f32, fill: Color) {
    draw_rectangle(bar.x, bar.y, bar.w, bar.h, SLOT_BG);
    let inner_h = (bar.h - 2.0).max(0.0);
    let fill_h = (inner_h * ratio.clamp(0.0, 1.0)).round();
    if fill_h > 0.0 {
        draw_rectangle(
            bar.x + 1.0,
            bar.bottom() - 1.0 - fill_h,
            bar.w - 2.0,
            fill_h,
            fill,
        );
    }
    draw_rectangle_lines(bar.x, bar.y, bar.w, bar.h, 1.0, EDGE);
}

fn draw_helmet_placeholder(pos: Vec2) {
    let w = 18.0;
    let h = 15.0;
    draw_rectangle_lines(pos.x, pos.y + 3.0, w, h - 3.0, 1.0, CELL_LINE);
    draw_rectangle(pos.x + 2.0, pos.y + 1.0, w - 4.0, 2.0, CELL_LINE);
    draw_rectangle(pos.x + 4.0, pos.y + 9.0, w - 8.0, 4.0, SLOT_BG);
}

fn armor_color(level: ArmorLevel) -> Color {
    match level {
        ArmorLevel::None => MUTED,
        ArmorLevel::Lv1 => color_u8!(198, 214, 226, 255),
        ArmorLevel::Lv2 => AQUA,
        ArmorLevel::Lv3 => GOLD,
    }
}

fn describe_item_compact(game: &Game, language: Language, item: InvItemKind) -> (&str, String) {
    match item {
        InvItemKind::Weapon { kind, ammo, .. } => {
            let title = game.player.profiles.name(kind, language);
            let sub = ammo.map_or_else(String::new, |r| {
                format!("{} {r}", language.text("AMMO", "弹"))
            });
            (title, sub)
        }
        InvItemKind::Throwable { kind, count } => {
            let title = match (kind, language) {
                (GrenadeKind::Frag, Language::English) => "FRAG",
                (GrenadeKind::Frag, Language::SimplifiedChinese) => "破片手雷",
                (GrenadeKind::Smoke, Language::English) => "SMOKE",
                (GrenadeKind::Smoke, Language::SimplifiedChinese) => "烟雾弹",
                (GrenadeKind::Incendiary, Language::English) => "MOLOTOV",
                (GrenadeKind::Incendiary, Language::SimplifiedChinese) => "燃烧瓶",
            };
            (title, format!("x{count}"))
        }
        InvItemKind::Armor(vest) => {
            let dur_pts = (vest.durability_units as f32 / f32::from(HEALTH_UNITS_PER_POINT))
                .ceil() as u32;
            let max_pts = vest.level.max_durability_units() / u32::from(HEALTH_UNITS_PER_POINT);
            (vest.level.name(language), format!("{dur_pts}/{max_pts}"))
        }
        InvItemKind::Backpack(kind) => {
            (kind.name(language), format!("+{}", kind.capacity_bonus()))
        }
        InvItemKind::Ammo { caliber, count } => {
            (caliber.short_name(language), format!("x{count}"))
        }
        InvItemKind::Attachment(att) => (
            att.short_name(language),
            att.slot().short_label(language).to_string(),
        ),
    }
}

fn describe_item(game: &Game, language: Language, item: InvItemKind) -> (&str, String) {
    let wt = item.total_weight();
    let wt_lbl = language.text("WT", "重");
    match item {
        InvItemKind::Weapon { kind, ammo, .. } => {
            let title = game.player.profiles.name(kind, language);
            let sub = match ammo {
                Some(r) => format!("{wt_lbl} {wt}  {} {r}", language.text("AMMO", "余弹")),
                None => format!("{wt_lbl} {wt}"),
            };
            (title, sub)
        }
        InvItemKind::Throwable { kind, count } => {
            let title = match (kind, language) {
                (GrenadeKind::Frag, Language::English) => "FRAG GRENADE",
                (GrenadeKind::Frag, Language::SimplifiedChinese) => "破片手雷",
                (GrenadeKind::Smoke, Language::English) => "SMOKE GRENADE",
                (GrenadeKind::Smoke, Language::SimplifiedChinese) => "烟雾弹",
                (GrenadeKind::Incendiary, Language::English) => "MOLOTOV",
                (GrenadeKind::Incendiary, Language::SimplifiedChinese) => "燃烧瓶",
            };
            (title, format!("x{count}  {wt_lbl} {wt}"))
        }
        InvItemKind::Armor(vest) => {
            let dur_pts = (vest.durability_units as f32 / f32::from(HEALTH_UNITS_PER_POINT))
                .ceil() as u32;
            let max_pts = vest.level.max_durability_units() / u32::from(HEALTH_UNITS_PER_POINT);
            (
                vest.level.name(language),
                format!(
                    "-{}%  {dur_pts}/{max_pts}  {wt_lbl} {wt}",
                    vest.level.bullet_reduction_pct()
                ),
            )
        }
        InvItemKind::Backpack(kind) => (
            kind.name(language),
            format!("+{}  {wt_lbl} {wt}", kind.capacity_bonus()),
        ),
        InvItemKind::Ammo { caliber, count } => {
            (caliber.name(language), format!("x{count}  {wt_lbl} {wt}"))
        }
        InvItemKind::Attachment(att) => (
            att.name(language),
            format!("{}  {wt_lbl} {wt}", att.stat_hint(language)),
        ),
    }
}

fn draw_box(rect: Rect, fill: Color, border: Color) {
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, fill);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.0, border);
}
