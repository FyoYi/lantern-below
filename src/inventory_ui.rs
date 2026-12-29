use crate::inventory_action::*;
use macroquad::prelude::*;

use crate::ammo::AmmoCaliber;
use crate::arena::{HEIGHT, WIDTH};
use crate::armor::ArmorLevel;
use crate::attachments::{AttachmentKind, AttachmentSlot};
use crate::game::{Game, VicinityDisplay, VicinityEntry};
use crate::gear_art::GearSprites;
use crate::grenade::{
    GrenadeKind, SLOT_PRIMARY_1, SLOT_PRIMARY_2, SLOT_SIDEARM, SLOT_THROWABLE, SlotItem,
};
use crate::inventory::InvItemKind;
use crate::localization::Language;
use crate::menu::widgets::{
    ACCENT_GOLD, BG_SCRIM, BORDER_ACTIVE, BORDER_SUBTLE, SEMANTIC_DANGER, SEMANTIC_DANGER_BG,
    SEMANTIC_OK, SURFACE_0, SURFACE_1, SURFACE_2, SURFACE_HOVER, TEXT_DISABLED, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, draw_flat_panel, with_alpha,
};
use crate::pixel_text::{label, label_shadow, width};
use crate::weapon::{HEALTH_UNITS_PER_POINT, WeaponKind};
use crate::weapon_art::WeaponSprites;

const DRAG_THRESHOLD: f32 = 3.0;
const ROW_H: f32 = 22.0;
const ROW_GAP: f32 = 2.0;
const ROW_PITCH: f32 = ROW_H + ROW_GAP;
const SCROLLBAR_W: f32 = 3.0;

const VICINITY_LIST_RECT: Rect = Rect::new(12.0, 33.0, 120.0, 214.0);

const BAG_LIST_RECT: Rect = Rect::new(144.0, 52.0, 160.0, 8.0 * ROW_PITCH - ROW_GAP);

const INACTIVE_THROWABLE_TINT: Color = Color::new(0.82, 0.84, 0.88, 0.92);


#[derive(Clone, Copy)]
struct PendingPress {
    origin: PendingOrigin,
    pressed_at: Vec2,
    item: InvItemKind,
}


#[derive(Default)]
pub struct InventoryUi {
    pub open: bool,
    pub(crate) actions: crate::action_queue::Actions,
    pub online: bool,
    pub outgoing: Option<InventoryAction>,
    source: Option<PendingOrigin>,
    cache: Option<Option<(u64, u64)>>,
    cache_tabs: Vec<String>,
    cache_idx: usize,
    cache_multi: bool,
    vicinity_scroll: f32,
    bag_scroll: f32,
    pending: Option<PendingPress>,
    drag: Option<DragState>,
    last_click: Option<(f64, PendingOrigin)>,
}

impl PendingPress {
    fn release_online(self, pointer: Vec2) -> Option<InventoryAction> {
        // A slow frame can contain the entire movement between press and release.
        if pointer.distance(self.pressed_at) >= DRAG_THRESHOLD {
            Some(InventoryAction::Drag(self.origin, pointer.to_array()))
        } else if let PendingOrigin::CombatSlot(i) = self.origin
            && combat_slot_hit_rect(i).contains(pointer)
        {
            Some(InventoryAction::Select(i))
        } else {
            None
        }
    }
}

impl InventoryUi {
    pub fn toggle(&mut self, game: &mut Game) {
        if self.open {
            self.close(game);
        } else {
            self.open = true;
            self.cache = None;
            self.vicinity_scroll = 0.0;
            self.bag_scroll = 0.0;
            self.pending = None;
            self.drag = None;
            self.last_click = None;
        }
    }

    pub fn close(&mut self, _game: &mut Game) {
        self.pending = None;
        self.drag = None;
        self.source = None;
        self.last_click = None;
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

        let mut vicinity = game.vicinity_items();
        self.cache_tabs.clear();
        self.cache_idx = 0;
        self.cache_multi = false;
        if let Some(b) = &game.battle {
            let caches: std::collections::HashMap<_, _> = b
                .drops
                .iter()
                .filter_map(|d| d.death.map(|key| (d.id, key)))
                .collect();
            let group = |e: &VicinityEntry| match e.reference {
                crate::game::VicinityRef::SkirmishDrop(id) => caches.get(&id).copied(),
                _ => None,
            };
            let mut groups = Vec::new();
            for e in &vicinity {
                let key = group(e);
                if !groups.contains(&key) {
                    groups.push(key);
                }
            }
            if groups.iter().any(Option::is_some) {
                let nearest = groups.iter().copied().find(|k|matches!(k,Some((u64::MAX,_)))).unwrap_or(groups[0]);
                groups.sort_unstable();
                let mut idx = groups
                    .iter()
                    .position(|k| Some(*k) == self.cache)
                    .unwrap_or_else(|| groups.iter().position(|k| *k == nearest).unwrap());
                self.cache_multi = groups.len() > 1;
                if !suppress_input && self.cache_multi && self.drag.is_none() {
                    if is_key_pressed(KeyCode::Q) {
                        idx = (idx + groups.len() - 1) % groups.len();
                        self.vicinity_scroll = 0.;
                    } else if is_key_pressed(KeyCode::E) {
                        idx = (idx + 1) % groups.len();
                        self.vicinity_scroll = 0.;
                    } else if is_mouse_button_pressed(MouseButton::Left) {
                        if let Some(picked) = hit_vicinity_tab(groups.len(), pointer) {
                            match picked {
                                TabHit::Index(i) => {
                                    idx = i;
                                    self.vicinity_scroll = 0.;
                                }
                                TabHit::Prev => {
                                    idx = (idx + groups.len() - 1) % groups.len();
                                    self.vicinity_scroll = 0.;
                                }
                                TabHit::Next => {
                                    idx = (idx + 1) % groups.len();
                                    self.vicinity_scroll = 0.;
                                }
                                TabHit::Current => {}
                            }
                        } else if VICINITY_RECT.contains(pointer)
                            && pointer.y < VICINITY_LIST_RECT.y
                        {
                            idx = (idx + 1) % groups.len();
                            self.vicinity_scroll = 0.;
                        }
                    }
                }
                if self.cache != Some(groups[idx]) {
                    self.vicinity_scroll = 0.;
                }
                self.cache = Some(groups[idx]);
                self.cache_idx = idx;
                let mut crate_num = 0usize;
                self.cache_tabs = groups
                    .iter()
                    .map(|g| {
                        if matches!(g,Some((u64::MAX,_))) {language.text("AIR","空投箱").to_owned()} else if g.is_some() {
                            crate_num += 1;
                            if groups.len() > 4 {
                                format!("{}{}", language.text("C", "箱"), crate_num)
                            } else {
                                format!("{}{}", language.text("BOX", "箱"), crate_num)
                            }
                        } else {
                            language.text("FLR", "地面").to_owned()
                        }
                    })
                    .collect();
                vicinity.retain(|e| group(e) == groups[idx]);
                vicinity.sort_by_key(|e| match e.reference {
                    crate::game::VicinityRef::SkirmishDrop(id) => id,
                    _ => 0,
                });
            } else {
                self.cache = None;
            }
        }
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
            &vicinity,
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
            let step = ROW_PITCH;
            if VICINITY_RECT.contains(pointer) {
                self.vicinity_scroll =
                    (self.vicinity_scroll - wheel.signum() * step).clamp(0.0, max_vscroll);
            } else if BAG_RECT.contains(pointer) {
                self.bag_scroll =
                    (self.bag_scroll - wheel.signum() * ROW_PITCH).clamp(0.0, max_bscroll);
            }
        }

        if self.drag.is_some() {
            if is_mouse_button_pressed(MouseButton::Right) {
                self.drag = None;
                self.source = None;
                self.pending = None;
                return;
            }
            if is_mouse_button_released(MouseButton::Left) || !is_mouse_button_down(MouseButton::Left)
            {
                self.drag = None;
                if self.online {
                    self.outgoing = self
                        .source
                        .take()
                        .map(|src| InventoryAction::Drag(src, pointer.to_array()));
                } else {
                    if let Some(src) = self.source.take() {
                        InventoryAction::Drag(src, pointer.to_array()).apply(game);
                    }
                }
                self.pending = None;
            }
            return;
        }

        if let Some(pending) = self.pending {
            if !is_mouse_button_down(MouseButton::Left) {
                self.pending = None;
                let released_on_slot = match pending.origin {
                    PendingOrigin::CombatSlot(idx) => combat_slot_visual_rect(game, idx).contains(pointer),
                    _ => false,
                };
                if self.actions.enabled
                    && let Some(InventoryAction::Select(i)) = pending.release_online(pointer)
                {
                    self.actions.clicked_slot = Some(i);
                } else if self.online {
                    let act = pending.release_online(pointer).or_else(|| {
                        if pointer.distance(pending.pressed_at) < DRAG_THRESHOLD && released_on_slot
                            && let PendingOrigin::CombatSlot(idx) = pending.origin
                        {
                            Some(InventoryAction::Select(idx))
                        } else {
                            None
                        }
                    });
                    self.outgoing = act;
                } else if released_on_slot
                    && let PendingOrigin::CombatSlot(idx) = pending.origin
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
        let ctrl_down =
            is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let source = if let Some(entry) = hit_vicinity(vicinity, self.vicinity_scroll, pointer) {
            PendingOrigin::Vicinity(entry.reference)
        } else if let Some(id) = hit_bag_item(game, self.bag_scroll, pointer) {
            PendingOrigin::BagItem(id)
        } else if let Some(slot) = (0..4).find_map(|idx| {
            let mod_hit = slot_supports_any_mod(game, idx)
                .then(|| hit_mod_slot(idx, pointer))
                .flatten();
            mod_hit
                .map(|mod_slot| PendingOrigin::ModSlot {
                    slot_idx: idx,
                    mod_slot,
                })
                .or_else(|| {
                    combat_slot_visual_rect(game, idx)
                        .contains(pointer)
                        .then_some(PendingOrigin::CombatSlot(idx))
                })
        }) {
            slot
        } else if ARMOR_RECT.contains(pointer) {
            PendingOrigin::ArmorSlot
        } else if PACK_GEAR_RECT.contains(pointer) {
            PendingOrigin::BackpackSlot
        } else {
            return;
        };
        if ctrl_down && let PendingOrigin::BagItem(id) = source {
            let drop_pt = [VICINITY_LIST_RECT.x + 12.0, VICINITY_LIST_RECT.y + 12.0];
            let action = InventoryAction::Drag(PendingOrigin::BagItem(id), drop_pt);
            if self.online {
                self.outgoing = Some(action);
            } else {
                action.apply(game);
            }
            return;
        }
        if let PendingOrigin::BagItem(id) = source
            && let Some(InvItemKind::Med(m, _)) = game.player.inventory.items.iter()
                .find(|e| e.id == id).map(|e| e.kind)
        {
            self.actions.clicked = Some((m, id));
            return;
        }
        let action = InventoryAction::Quick(source);
        if self.online {
            self.outgoing = Some(action);
        } else {
            action.apply(game);
        }
    }

    fn handle_left_press(&mut self, game: &mut Game, vicinity: &[VicinityEntry], pointer: Vec2) {
        let ctrl_down =
            is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let now = get_time();
        if let Some(entry) = hit_vicinity(vicinity, self.vicinity_scroll, pointer) {
            match entry.display {
                VicinityDisplay::Crate => {
                    self.last_click = None;
                    let action = InventoryAction::Quick(PendingOrigin::Vicinity(entry.reference));
                    if self.online {
                        self.outgoing = Some(action);
                        return;
                    }
                    action.apply(game);
                }
                VicinityDisplay::Item(item) => {
                    let origin = PendingOrigin::Vicinity(entry.reference);
                    let is_double = self.last_click.is_some_and(|(t, prev)| {
                        (now - t) >= 0.0
                            && (now - t) <= 0.32
                            && same_vicinity_origin(prev, origin)
                    });
                    let ctrl_ammo = ctrl_down && matches!(item, InvItemKind::Ammo { .. });
                    if is_double || ctrl_ammo {
                        self.last_click = None;
                        let action = InventoryAction::Quick(origin);
                        if self.online {
                            self.outgoing = Some(action);
                        } else {
                            action.apply(game);
                        }
                        return;
                    }
                    self.last_click = Some((now, origin));
                    self.pending = Some(PendingPress {
                        origin,
                        pressed_at: pointer,
                        item,
                    });
                }
            }
            return;
        }

        self.last_click = None;
        let alt_down = is_key_down(KeyCode::LeftAlt) || is_key_down(KeyCode::RightAlt);
        if let Some(bag_id) = hit_bag_item(game, self.bag_scroll, pointer)
            && let Some(entry) = game.player.inventory.items.iter().find(|it| it.id == bag_id)
        {
            let drop_pt = [VICINITY_LIST_RECT.x + 12.0, VICINITY_LIST_RECT.y + 12.0];
            if alt_down {
                let action = InventoryAction::Drag(PendingOrigin::BagItem(bag_id), drop_pt);
                if self.online {
                    self.outgoing = Some(action);
                } else {
                    action.apply(game);
                }
                return;
            }
            if ctrl_down
                && matches!(
                    entry.kind,
                    InvItemKind::Ammo { .. }
                        | InvItemKind::Med(..)
                        | InvItemKind::Throwable { .. }
                )
            {
                if self.online {
                    self.outgoing =
                        Some(InventoryAction::Drag(PendingOrigin::BagItem(bag_id), drop_pt));
                } else {
                    game.inv_split_bag_item(bag_id);
                }
                return;
            }
            self.pending = Some(PendingPress {
                origin: PendingOrigin::BagItem(bag_id),
                pressed_at: pointer,
                item: entry.kind,
            });
            return;
        }

        for idx in 0..4 {
            if slot_supports_any_mod(game, idx)
                && let Some(mod_slot) = hit_mod_slot(idx, pointer)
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
            if combat_slot_visual_rect(game, idx).contains(pointer)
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
        if matches!(pending.origin, PendingOrigin::CombatSlot(i) | PendingOrigin::ModSlot { slot_idx: i, .. } if game.player.loadout.reserved(i))
        {
            return;
        }
        self.source = Some(pending.origin);
        let origin = match pending.origin {
            PendingOrigin::BagItem(_) => DragOrigin::BagItem,
            PendingOrigin::CombatSlot(i) => DragOrigin::CombatSlot(i),
            PendingOrigin::ModSlot { slot_idx, .. } => DragOrigin::ModSlot(slot_idx),
            PendingOrigin::ArmorSlot => DragOrigin::ArmorSlot,
            PendingOrigin::BackpackSlot => DragOrigin::BackpackSlot,
            PendingOrigin::Vicinity(v) => DragOrigin::Vicinity(v),
        };
        self.drag = Some(DragState {
            origin,
            item: pending.item,
        });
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
        draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, BG_SCRIM);

        label(
            language.text("INVENTORY", "战术背包"),
            8.0,
            3.0,
            0.9,
            ACCENT_GOLD,
        );
        crate::view::draw_alive_kills_on_bag(game, language);
        let inv_key = crate::view::inventory_key_label();
        let keycaps = match language {
            Language::English => format!("LMB DRAG / RMB USE / CTRL SPLIT / ALT DROP / {inv_key} CLOSE"),
            Language::SimplifiedChinese => {
                format!("LMB 拖拽 / RMB 快捷 / CTRL 拆分 / ALT 丢弃 / {inv_key} 关闭")
            }
        };
        let ksc = (260.0 / width(&keycaps, 1.0).max(1.0)).min(0.62);
        let kw = width(&keycaps, ksc);
        let pill = Rect::new(WIDTH - 10.0 - kw - 6.0, 2.0, kw + 6.0, 10.5);
        draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(13, 17, 23, 198));
        draw_rectangle_lines(pill.x, pill.y, pill.w, pill.h, 0.75, BORDER_SUBTLE);
        label_shadow(
            &keycaps,
            WIDTH - 10.0 - kw - 3.0,
            4.0,
            ksc,
            TEXT_SECONDARY,
        );
        let hovered_att = if self.drag.is_none() {
            hovered_attachment(game, vicinity, self.vicinity_scroll, self.bag_scroll, pointer)
        } else {
            None
        };
        self.draw_vicinity_panel(game, (weapons, gear), language, pointer, vicinity, drop_target);
        self.draw_bag_panel(game, (weapons, gear), language, pointer, drop_target);
        self.draw_right_panels(
            game,
            (weapons, gear),
            language,
            pointer,
            drop_target,
            hovered_att,
        );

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
        let border = if drop_hovered {
            ACCENT_GOLD
        } else {
            BORDER_SUBTLE
        };
        draw_box(VICINITY_RECT, SURFACE_1, border);

        if self.cache_multi && self.cache_tabs.len() > 1 {
            self.draw_vicinity_tabs(pointer);
        } else {
            let header_title = self
                .cache_tabs
                .first()
                .map(|s| s.as_str())
                .unwrap_or_else(|| language.text("VICINITY", "地面物资"));
            label(
                header_title,
                VICINITY_RECT.x + 5.0,
                VICINITY_RECT.y + 4.0,
                0.85,
                TEXT_PRIMARY,
            );
            let count_s = format!("{}", vicinity.len());
            label(
                &count_s,
                VICINITY_RECT.right() - 5.0 - width(&count_s, 0.68),
                VICINITY_RECT.y + 5.0,
                0.68,
                TEXT_MUTED,
            );
        }
        draw_rectangle(
            VICINITY_RECT.x + 4.0,
            VICINITY_RECT.y + 16.0,
            VICINITY_RECT.w - 8.0,
            1.0,
            BORDER_SUBTLE,
        );

        let max_vscroll = list_max_scroll(vicinity.len(), VICINITY_LIST_RECT.h);
        let row_w = VICINITY_LIST_RECT.w - if max_vscroll > 0.5 { 5.0 } else { 0.0 };
        for (idx, entry) in vicinity.iter().enumerate() {
            let y = VICINITY_LIST_RECT.y + idx as f32 * ROW_PITCH - self.vicinity_scroll;
            if y < VICINITY_LIST_RECT.y || y + ROW_H > VICINITY_LIST_RECT.bottom() {
                continue;
            }
            let row = Rect::new(VICINITY_LIST_RECT.x, y, row_w, ROW_H);
            let hovered =
                self.drag.is_none() && row.contains(pointer) && VICINITY_LIST_RECT.contains(pointer);
            draw_box(
                row,
                if hovered { SURFACE_HOVER } else { SURFACE_0 },
                if hovered { BORDER_ACTIVE } else { BORDER_SUBTLE },
            );
            draw_list_row_content(
                game,
                (weapons, gear),
                language,
                row,
                entry.display,
                true,
                None,
            );
        }
        if max_vscroll > 0.5 {
            let track = Rect::new(
                VICINITY_LIST_RECT.right() - SCROLLBAR_W,
                VICINITY_LIST_RECT.y,
                SCROLLBAR_W,
                VICINITY_LIST_RECT.h,
            );
            draw_flat_scrollbar(track, self.vicinity_scroll, max_vscroll, VICINITY_LIST_RECT.h, vicinity.len());
        }

        if vicinity.is_empty() && !drop_hovered {
            let empty = language.text("EMPTY", "附近无物资");
            let tw = width(empty, 0.72);
            label(
                empty,
                (VICINITY_RECT.x + (VICINITY_RECT.w - tw) * 0.5).round(),
                VICINITY_RECT.y + 114.0,
                0.72,
                TEXT_MUTED,
            );
        }

        if drop_hovered {
            draw_box(
                Rect::new(
                    VICINITY_RECT.x + 2.0,
                    VICINITY_RECT.y + 18.0,
                    VICINITY_RECT.w - 4.0,
                    VICINITY_RECT.h - 20.0,
                ),
                with_alpha(ACCENT_GOLD, 0.14),
                ACCENT_GOLD,
            );
            let msg = language.text("RELEASE TO DROP", "松开丢弃");
            let tw = width(msg, 0.8);
            label(
                msg,
                (VICINITY_RECT.x + (VICINITY_RECT.w - tw) * 0.5).round(),
                VICINITY_RECT.y + 122.0,
                0.8,
                ACCENT_GOLD,
            );
        } else if game.player.inventory.pickup_blocked_until
            > game.battle.as_ref().map_or(game.time, |b| b.time)
        {
            let msg = language.text("BAG FULL", "背包空间不足");
            label(
                msg,
                VICINITY_RECT.x + 5.0,
                VICINITY_RECT.bottom() - 11.0,
                0.68,
                SEMANTIC_DANGER,
            );
        } else if self.cache_multi {
            let msg = language.text("Q / E SWITCH", "Q / E 切箱");
            label(
                msg,
                VICINITY_RECT.x + 5.0,
                VICINITY_RECT.bottom() - 11.0,
                0.66,
                TEXT_MUTED,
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
            Some(DropTarget::Bag { valid: true }) => SEMANTIC_OK,
            Some(DropTarget::Bag { valid: false }) => SEMANTIC_DANGER,
            _ => BORDER_SUBTLE,
        };
        draw_box(BAG_RECT, SURFACE_1, border);

        label(
            language.text("BACKPACK", "背包"),
            BAG_RECT.x + 6.0,
            BAG_RECT.y + 4.0,
            0.85,
            TEXT_PRIMARY,
        );
        let used = game.player.inventory.used_capacity();
        let max_cap = game.player.inventory.max_capacity();
        let cap_s = format!("{used}/{max_cap}");
        let cap_col = if used > max_cap.saturating_mul(85) / 100 {
            SEMANTIC_DANGER
        } else {
            ACCENT_GOLD
        };
        label(
            &cap_s,
            BAG_RECT.right() - 6.0 - width(&cap_s, 0.76),
            BAG_RECT.y + 5.0,
            0.76,
            cap_col,
        );

        // Capacity meter bar (with projected addition preview during drag).
        let bar = Rect::new(BAG_RECT.x + 5.0, BAG_RECT.y + 17.0, BAG_RECT.w - 10.0, 5.0);
        draw_box(bar, SURFACE_0, BORDER_SUBTLE);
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
                    if valid { SEMANTIC_OK } else { SEMANTIC_DANGER },
                );
            }
        }

        // Compact column header / med keycap strip (unified across all modes).
        let hint_l = if self.actions.conflicting_keys {
            language.text("KEY CONFLICT · RMB MED", "快捷键占用 · RMB 用药")
        } else {
            language.text("5 BANDAGE · 6 KIT · 7 DRINK", "5 绷带 · 6 急救 · 7 饮料")
        };
        let hint_r = language.text("WT", "重");
        label(hint_l, BAG_RECT.x + 6.0, BAG_RECT.y + 26.0, 0.64, TEXT_MUTED);
        label(
            hint_r,
            BAG_RECT.right() - 6.0 - width(hint_r, 0.64),
            BAG_RECT.y + 26.0,
            0.64,
            TEXT_MUTED,
        );

        let max_bscroll = list_max_scroll(game.player.inventory.items.len(), BAG_LIST_RECT.h);
        let row_w = BAG_LIST_RECT.w - if max_bscroll > 0.5 { 5.0 } else { 0.0 };
        let active_using = game.player.inventory.treatment.using;
        for (idx, entry) in game.player.inventory.items.iter().enumerate() {
            let y = BAG_LIST_RECT.y + idx as f32 * ROW_PITCH - self.bag_scroll;
            if y < BAG_LIST_RECT.y || y + ROW_H > BAG_LIST_RECT.bottom() {
                continue;
            }
            let row = Rect::new(BAG_LIST_RECT.x, y, row_w, ROW_H);
            let hovered =
                self.drag.is_none() && row.contains(pointer) && BAG_LIST_RECT.contains(pointer);
            let using_progress = active_using.and_then(|(id, _, left, total)| {
                (id == entry.id && total > 0)
                    .then(|| (1.0 - left as f32 / total as f32).clamp(0.0, 1.0))
            });
            draw_box(
                row,
                if hovered { SURFACE_HOVER } else { SURFACE_0 },
                if using_progress.is_some() {
                    ACCENT_GOLD
                } else if hovered {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                },
            );
            draw_list_row_content(
                game,
                (weapons, gear),
                language,
                row,
                VicinityDisplay::Item(entry.kind),
                false,
                using_progress,
            );
        }
        if max_bscroll > 0.5 {
            let track = Rect::new(
                BAG_LIST_RECT.right() - SCROLLBAR_W,
                BAG_LIST_RECT.y,
                SCROLLBAR_W,
                BAG_LIST_RECT.h,
            );
            draw_flat_scrollbar(
                track,
                self.bag_scroll,
                max_bscroll,
                BAG_LIST_RECT.h,
                game.player.inventory.items.len(),
            );
        }

        if game.player.inventory.items.is_empty() {
            let msg = language.text("EMPTY", "背包空");
            let tw = width(msg, 0.74);
            label(
                msg,
                (BAG_RECT.x + (BAG_RECT.w - tw) * 0.5).round(),
                BAG_RECT.y + 132.0,
                0.74,
                TEXT_MUTED,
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
            let banner = Rect::new(BAG_RECT.x + 4.0, BAG_RECT.bottom() - 36.0, BAG_RECT.w - 8.0, 13.0);
            draw_box(banner, SEMANTIC_DANGER_BG, SEMANTIC_DANGER);
            let tw = width(&msg, 0.68);
            label(
                &msg,
                (banner.x + (banner.w - tw) * 0.5).round(),
                banner.y + 3.5,
                0.68,
                SEMANTIC_DANGER,
            );
        }

        // Keep live HP + 70% notch + PUBG 4-stage Boost bar visible inside bottom strip of BAG_RECT
        draw_bag_vitals_strip(game, BAG_RECT);
    }

    fn draw_right_panels(
        &self,
        game: &Game,
        (weapons, gear): (&WeaponSprites, &GearSprites),
        language: Language,
        pointer: Vec2,
        drop_target: Option<DropTarget>,
        hovered_att: Option<AttachmentKind>,
    ) {
        // Top gear row: Armor | Backpack (expanded cleanly; helmet hidden until implemented)
        let armor_border = match drop_target {
            Some(DropTarget::ArmorSlot { valid: true }) => SEMANTIC_OK,
            Some(DropTarget::ArmorSlot { valid: false }) => SEMANTIC_DANGER,
            _ if self.drag.is_none() && ARMOR_RECT.contains(pointer) => BORDER_ACTIVE,
            _ => BORDER_SUBTLE,
        };
        draw_box(ARMOR_RECT, SURFACE_1, armor_border);
        label(
            language.text("ARMOR", "防弹衣"),
            ARMOR_RECT.x + 5.0,
            ARMOR_RECT.y + 4.0,
            0.76,
            if game.player.armor.is_intact() {
                ACCENT_GOLD
            } else {
                TEXT_MUTED
            },
        );
        let armor_bar =
            Rect::new(ARMOR_RECT.right() - 7.0, ARMOR_RECT.y + 6.0, 4.0, ARMOR_RECT.h - 12.0);
        if game.player.armor.is_intact() {
            gear.draw_armor(
                game.player.armor.level,
                vec2(ARMOR_RECT.x + 22.0, ARMOR_RECT.y + 30.0),
                vec2(26.0, 26.0),
                WHITE,
            );
            let dur_pts =
                (game.player.armor.durability_units as f32 / f32::from(HEALTH_UNITS_PER_POINT))
                    .ceil() as u32;
            let pct = crate::balance::combat_balance().armor_bullet_reduction_pct[game.player.armor.level.tier() as usize];
            label(&format!("L{} -{}%", game.player.armor.level.tier(), pct), ARMOR_RECT.x + 38.0, ARMOR_RECT.y + 20.0, 0.66, ACCENT_GOLD);
            label(&format!("{dur_pts}"), ARMOR_RECT.x + 38.0, ARMOR_RECT.y + 33.0, 0.68, TEXT_PRIMARY);
            draw_vertical_durability_bar(
                armor_bar,
                game.player.armor.durability_ratio(),
                armor_color(game.player.armor.level),
            );
        } else {
            draw_box(
                Rect::new(ARMOR_RECT.x + 25.0, ARMOR_RECT.y + 18.0, 22.0, 22.0),
                SURFACE_0,
                BORDER_SUBTLE,
            );
            label(
                language.text("NONE", "未装备"),
                ARMOR_RECT.x + 22.0,
                ARMOR_RECT.bottom() - 11.0,
                0.66,
                TEXT_MUTED,
            );
            draw_vertical_durability_bar(armor_bar, 0.0, TEXT_DISABLED);
        }

        let pack_border = match drop_target {
            Some(DropTarget::BackpackSlot { valid: true }) => SEMANTIC_OK,
            Some(DropTarget::BackpackSlot { valid: false }) => SEMANTIC_DANGER,
            _ if self.drag.is_none() && PACK_GEAR_RECT.contains(pointer) => BORDER_ACTIVE,
            _ => BORDER_SUBTLE,
        };
        draw_box(PACK_GEAR_RECT, SURFACE_1, pack_border);
        label(
            language.text("PACK", "战术背包"),
            PACK_GEAR_RECT.x + 5.0,
            PACK_GEAR_RECT.y + 4.0,
            0.76,
            if game.player.inventory.backpack.is_some() {
                ACCENT_GOLD
            } else {
                TEXT_MUTED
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
                vec2(PACK_GEAR_RECT.x + 22.0, PACK_GEAR_RECT.y + 30.0),
                vec2(26.0, 26.0),
                tint,
            );
            label(&format!("L{}", kind.tier()), PACK_GEAR_RECT.x + 40.0, PACK_GEAR_RECT.y + 20.0, 0.70, ACCENT_GOLD);
            label(&format!("+{}", kind.capacity_bonus()), PACK_GEAR_RECT.x + 40.0, PACK_GEAR_RECT.y + 33.0, 0.68, TEXT_PRIMARY);
        } else {
            draw_box(
                Rect::new(PACK_GEAR_RECT.x + 28.0, PACK_GEAR_RECT.y + 18.0, 22.0, 22.0),
                SURFACE_0,
                BORDER_SUBTLE,
            );
            label(
                language.text("NONE", "未装备"),
                PACK_GEAR_RECT.x + 25.0,
                PACK_GEAR_RECT.bottom() - 11.0,
                0.66,
                TEXT_MUTED,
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
            let border = combat_slot_border(
                game,
                slot_idx,
                hit_rect,
                pointer,
                drop_target,
                hovered_att,
            );
            draw_box(row_rect, SURFACE_1, border);
            let active = game.player.loadout.active == slot_idx;
            if active {
                draw_rectangle(row_rect.x + 1.0, row_rect.y + 2.0, 2.0, row_rect.h - 4.0, ACCENT_GOLD);
            }
            label(
                title,
                row_rect.x + 7.0,
                row_rect.y + 3.0,
                0.76,
                if active { ACCENT_GOLD } else { TEXT_SECONDARY },
            );
            draw_combat_slot_contents(game, (weapons, gear), language, hit_rect, slot_idx);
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

        // Sidearm row + conditional 3x2 mod grid (hidden completely when empty or melee)
        let sidearm_has_mods = slot_supports_any_mod(game, SLOT_SIDEARM);
        let sidearm_row = Rect::new(312.0, 176.0, 160.0, 42.0);
        let sidearm_hit = combat_slot_visual_rect(game, SLOT_SIDEARM);
        let sidearm_border = combat_slot_border(
            game,
            SLOT_SIDEARM,
            sidearm_hit,
            pointer,
            drop_target,
            hovered_att,
        );
        draw_box(sidearm_row, SURFACE_1, sidearm_border);
        let side_active = game.player.loadout.active == SLOT_SIDEARM;
        if side_active {
            draw_rectangle(
                sidearm_row.x + 1.0,
                sidearm_row.y + 2.0,
                2.0,
                sidearm_row.h - 4.0,
                ACCENT_GOLD,
            );
        }
        label(
            language.text("[3] SIDEARM", "[3] 副武器"),
            sidearm_row.x + 7.0,
            sidearm_row.y + 3.0,
            0.74,
            if side_active { ACCENT_GOLD } else { TEXT_SECONDARY },
        );
        if game.player.loadout.slot(SLOT_SIDEARM).is_none() {
            label(
                language.text("MELEE / PISTOL", "冷兵器 / 手枪"),
                sidearm_row.x + 7.0,
                sidearm_row.y + 21.0,
                0.68,
                TEXT_MUTED,
            );
        } else {
            draw_combat_slot_contents(game, (weapons, gear), language, sidearm_hit, SLOT_SIDEARM);
            if game.player.loadout.thrown {
                label(language.text("THROWN", "已投出"), sidearm_hit.right() - 32., sidearm_hit.y + 3., 0.65, SEMANTIC_DANGER);
            }
        }
        if sidearm_has_mods {
            draw_weapon_mod_grid(
                game,
                gear,
                language,
                SLOT_SIDEARM,
                pointer,
                self.drag,
                drop_target,
            );
        }

        // Throwable row
        let throw_row = combat_slot_hit_rect(SLOT_THROWABLE);
        let throw_border = combat_slot_border(
            game,
            SLOT_THROWABLE,
            throw_row,
            pointer,
            drop_target,
            None,
        );
        draw_box(throw_row, SURFACE_1, throw_border);
        let throw_active = game.player.loadout.active == SLOT_THROWABLE;
        if throw_active {
            draw_rectangle(throw_row.x + 1.0, throw_row.y + 2.0, 2.0, throw_row.h - 4.0, ACCENT_GOLD);
        }
        label(
            language.text("[4] THROWABLE", "[4] 手雷位"),
            throw_row.x + 7.0,
            throw_row.y + 3.0,
            0.74,
            if throw_active { ACCENT_GOLD } else { TEXT_SECONDARY },
        );
        if game.player.loadout.slot(SLOT_THROWABLE).is_none() {
            label(
                language.text("FRAG / SMOKE / FIRE", "手雷 / 烟雾 / 燃烧"),
                throw_row.x + 7.0,
                throw_row.y + 21.0,
                0.68,
                TEXT_MUTED,
            );
        } else {
            draw_combat_slot_contents(game, (weapons, gear), language, throw_row, SLOT_THROWABLE);
        }
    }

    fn draw_vicinity_tabs(&self, pointer: Vec2) {
        let count = self.cache_tabs.len();
        let rects = vicinity_tab_rects(count);
        for &(rect, hit) in &rects {
            let (display, active) = match hit {
                TabHit::Index(i) => (self.cache_tabs[i].clone(), i == self.cache_idx),
                TabHit::Current => (
                    format!(
                        "{} {}/{}",
                        self.cache_tabs[self.cache_idx],
                        self.cache_idx + 1,
                        count
                    ),
                    true,
                ),
                TabHit::Prev => ("Q<".to_owned(), false),
                TabHit::Next => (">E".to_owned(), false),
            };
            let hovered = self.drag.is_none() && rect.contains(pointer);
            let fill = if active {
                SURFACE_2
            } else if hovered {
                SURFACE_HOVER
            } else {
                SURFACE_0
            };
            let border = if active {
                ACCENT_GOLD
            } else if hovered {
                BORDER_ACTIVE
            } else {
                BORDER_SUBTLE
            };
            draw_box(rect, fill, border);
            if active {
                draw_rectangle(
                    rect.x + 1.0,
                    rect.bottom() - 2.0,
                    (rect.w - 2.0).max(0.0),
                    1.0,
                    ACCENT_GOLD,
                );
            }
            let scale = ((rect.w - 4.0).max(8.0) / width(&display, 1.0).max(1.0)).min(0.68);
            let tw = width(&display, scale);
            label(
                &display,
                (rect.x + (rect.w - tw) * 0.5).round(),
                rect.y + 3.0,
                scale,
                if active {
                    ACCENT_GOLD
                } else if hovered {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                },
            );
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
            Some(DropTarget::Ground) => ACCENT_GOLD,
            Some(DropTarget::Bag { valid: true })
            | Some(DropTarget::CombatSlot { valid: true, .. })
            | Some(DropTarget::ModSlot { valid: true, .. })
            | Some(DropTarget::ArmorSlot { valid: true })
            | Some(DropTarget::BackpackSlot { valid: true }) => SEMANTIC_OK,
            Some(DropTarget::Bag { valid: false })
            | Some(DropTarget::CombatSlot { valid: false, .. })
            | Some(DropTarget::ModSlot { valid: false, .. })
            | Some(DropTarget::ArmorSlot { valid: false })
            | Some(DropTarget::BackpackSlot { valid: false }) => SEMANTIC_DANGER,
            _ => TEXT_PRIMARY,
        };
        draw_box(rect, with_alpha(SURFACE_2, 0.92), edge);
        draw_inv_item_visual(weapons, gear, rect, drag.item);
        let wt = drag.item.total_weight().to_string();
        label(
            &wt,
            rect.right() - width(&wt, 0.65) - 2.0,
            rect.bottom() - 7.0,
            0.65,
            ACCENT_GOLD,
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
                    None,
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
        } else if let Some((slot_idx, mod_slot)) = (0..3)
            .filter(|&i| slot_supports_any_mod(game, i))
            .find_map(|i| hit_mod_slot(i, pointer).map(|m| (i, m)))
        {
            game.player.loadout.slot(slot_idx).map(|entry| {
                if let Some(att) = entry.attachments.get(mod_slot) {
                    (
                        att.name(language),
                        language.text("RMB REMOVE", "右键卸下").to_owned(),
                        None,
                    )
                } else {
                    (
                        mod_slot.label(language),
                        language.text("EMPTY MOD SLOT", "空配件槽").to_owned(),
                        None,
                    )
                }
            })
        } else if let Some(slot_idx) =
            (0..4).find(|&i| combat_slot_visual_rect(game, i).contains(pointer))
        {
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

        let Some((title, sub, warn)) = hovered else {
            return;
        };
        let pad = 4.0;
        if let Some(a) = AttachmentKind::ALL
            .into_iter()
            .find(|a| a.name(language) == title)
        {
            let t = a.tuning();
            let mut rows = vec![(format!("{title}   {sub}"), ACCENT_GOLD)];
            for good in [true, false] {
                let summary = t.summary(language, good);
                let mut line = String::new();
                for word in summary.split_whitespace() {
                    if width(&format!("{line} {word}"), 0.72) > 220. {
                        rows.push((
                            std::mem::take(&mut line),
                            if good { SEMANTIC_OK } else { SEMANTIC_DANGER },
                        ));
                    }
                    line.push_str(word);
                    line.push(' ');
                }
                if !line.is_empty() {
                    rows.push((line, if good { SEMANTIC_OK } else { SEMANTIC_DANGER }));
                }
            }
            let w = rows.iter().map(|(s, _)| width(s, 0.72)).fold(0., f32::max) + 10.;
            let h = rows.len() as f32 * 11. + 6.;
            let x = (pointer.x + 8.).clamp(4., WIDTH - w - 4.);
            let y = (pointer.y + 10.).clamp(4., HEIGHT - h - 4.);
            draw_box(Rect::new(x, y, w, h), SURFACE_1, ACCENT_GOLD);
            for (i, (line, c)) in rows.iter().enumerate() {
                label(line, x + 4., y + 3. + i as f32 * 11., 0.72, *c);
            }
            return;
        }
        let warn_w = warn.as_deref().map_or(0.0, |w| width(w, 0.66));
        let tw = width(title, 0.78)
            .max(width(&sub, 0.68))
            .max(warn_w)
            + pad * 2.0;
        let th = if warn.is_some() {
            33.0
        } else if sub.is_empty() {
            14.0
        } else {
            23.0
        };
        let tx = (pointer.x + 8.0).clamp(4.0, WIDTH - tw - 4.0);
        let ty = (pointer.y + 10.0).clamp(4.0, HEIGHT - th - 4.0);
        let tip = Rect::new(tx.round(), ty.round(), tw.ceil(), th);
        draw_box(tip, SURFACE_1, if warn.is_some() { SEMANTIC_DANGER } else { ACCENT_GOLD });
        label(title, tip.x + pad, tip.y + 3.0, 0.78, TEXT_PRIMARY);
        if !sub.is_empty() {
            label(&sub, tip.x + pad, tip.y + 13.0, 0.68, TEXT_SECONDARY);
        }
        if let Some(wtxt) = warn {
            label(wtxt, tip.x + pad, tip.y + 23.0, 0.66, SEMANTIC_DANGER);
        }
    }
}

#[derive(Clone, Copy)]
enum TabHit {
    Index(usize),
    Current,
    Prev,
    Next,
}

fn vicinity_tab_rects(count: usize) -> Vec<(Rect, TabHit)> {
    let x0 = VICINITY_RECT.x + 3.0;
    let y = VICINITY_RECT.y + 2.0;
    let total_w = VICINITY_RECT.w - 6.0;
    let h = 13.0;
    if count <= 1 {
        return Vec::new();
    }
    if count > 4 {
        let btn_w = 20.0;
        let mid_w = total_w - btn_w * 2.0 - 4.0;
        return vec![
            (Rect::new(x0, y, btn_w, h), TabHit::Prev),
            (Rect::new(x0 + btn_w + 2.0, y, mid_w, h), TabHit::Current),
            (Rect::new(x0 + btn_w + 4.0 + mid_w, y, btn_w, h), TabHit::Next),
        ];
    }
    let gap = 2.0;
    let w = ((total_w - gap * (count - 1) as f32) / count as f32).floor();
    (0..count)
        .map(|i| {
            let rx = x0 + i as f32 * (w + gap);
            let rw = if i + 1 == count {
                x0 + total_w - rx
            } else {
                w
            };
            (Rect::new(rx, y, rw, h), TabHit::Index(i))
        })
        .collect()
}

fn hit_vicinity_tab(count: usize, pointer: Vec2) -> Option<TabHit> {
    vicinity_tab_rects(count)
        .into_iter()
        .find(|(r, _)| r.contains(pointer))
        .map(|(_, hit)| hit)
}

fn draw_flat_scrollbar(track: Rect, scroll: f32, max_scroll: f32, view_h: f32, count: usize) {
    let x = track.x.round();
    let y = track.y.round();
    let w = track.w.round().max(3.0);
    let h = track.h.round();
    draw_rectangle(x, y, w, h, SURFACE_0);
    let total_h = (count as f32 * ROW_PITCH).max(1.0);
    let thumb_h = (h * (view_h / total_h)).clamp(14.0, h).round();
    let thumb_y = (y + (h - thumb_h) * (scroll / max_scroll.max(1.0)).clamp(0.0, 1.0)).round();
    draw_rectangle(x, thumb_y, w, thumb_h, with_alpha(ACCENT_GOLD, 0.85));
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

fn same_vicinity_origin(a: PendingOrigin, b: PendingOrigin) -> bool {
    matches!(
        (a, b),
        (PendingOrigin::Vicinity(x), PendingOrigin::Vicinity(y)) if x == y
    )
}

fn hovered_attachment(
    game: &Game,
    vicinity: &[VicinityEntry],
    vscroll: f32,
    bscroll: f32,
    pointer: Vec2,
) -> Option<AttachmentKind> {
    if let Some(entry) = hit_vicinity(vicinity, vscroll, pointer)
        && let VicinityDisplay::Item(InvItemKind::Attachment(att)) = entry.display
    {
        return Some(att);
    }
    if let Some(id) = hit_bag_item(game, bscroll, pointer)
        && let Some(entry) = game.player.inventory.items.iter().find(|it| it.id == id)
        && let InvItemKind::Attachment(att) = entry.kind
    {
        return Some(att);
    }
    None
}

fn slot_compatible_with_att(game: &Game, slot_idx: usize, att: AttachmentKind) -> bool {
    matches!(
        game.player.loadout.slot(slot_idx).map(|s| s.item),
        Some(SlotItem::Weapon(w)) if game.player.profiles.allows(w, att)
    )
}

fn draw_bag_vitals_strip(game: &Game, bag_rect: Rect) {
    let ratio = game.player_health_ratio().clamp(0.0, 1.0);
    let boost_frac = game.player.inventory.treatment.boost_fraction();
    let has_boost = game.player.inventory.treatment.boost > 0;
    draw_rectangle(
        bag_rect.x + 5.0,
        bag_rect.bottom() - 19.0,
        bag_rect.w - 10.0,
        1.0,
        BORDER_SUBTLE,
    );
    let hp_x = bag_rect.x + 5.0;
    let hp_y = bag_rect.bottom() - 15.0;
    let hp_w = bag_rect.w - 10.0;
    let hp_h = 6.0;
    draw_rectangle(hp_x, hp_y, hp_w, hp_h, color_u8!(12, 16, 22, 210));
    let fw = (hp_w * ratio).round().clamp(0.0, hp_w);
    if fw > 0.0 {
        let low = ratio > 0.0 && ratio <= 0.28;
        let fill_col = if low {
            SEMANTIC_DANGER
        } else {
            color_u8!(248, 246, 238, 255)
        };
        draw_rectangle(hp_x, hp_y, fw, hp_h, fill_col);
    }
    let notch70 = hp_x + (hp_w * crate::inventory::Treatment::HEAL_CAP_RATIO).round();
    draw_rectangle(notch70, hp_y, 0.75, hp_h, color_u8!(14, 19, 28, 220));
    draw_rectangle_lines(
        hp_x - 0.5,
        hp_y - 0.5,
        hp_w + 1.0,
        hp_h + 1.0,
        0.75,
        BORDER_SUBTLE,
    );
    if has_boost {
        let boost_y = hp_y + hp_h + 2.5;
        let boost_h = 2.5;
        draw_rectangle(hp_x, boost_y, hp_w, boost_h, color_u8!(12, 16, 22, 190));
        let segs: [(f32, f32, Color); 4] = [
            (0.00, 0.20, color_u8!(230, 180, 80, 255)),
            (0.20, 0.60, color_u8!(242, 164, 56, 255)),
            (0.60, 0.90, color_u8!(246, 130, 36, 255)),
            (0.90, 1.00, color_u8!(255, 94, 36, 255)),
        ];
        for (start, end, col) in segs {
            if boost_frac <= start {
                break;
            }
            let x0 = hp_x + (hp_w * start).round();
            let x1 = hp_x + (hp_w * boost_frac.min(end)).round();
            if x1 > x0 {
                draw_rectangle(x0, boost_y, x1 - x0, boost_h, col);
            }
        }
        for split in [0.20f32, 0.60, 0.90] {
            draw_rectangle(
                hp_x + (hp_w * split).round(),
                boost_y,
                0.75,
                boost_h,
                color_u8!(12, 16, 22, 230),
            );
        }
        draw_rectangle_lines(
            hp_x - 0.5,
            boost_y - 0.5,
            hp_w + 1.0,
            boost_h + 1.0,
            0.5,
            color_u8!(12, 16, 22, 210),
        );
    }
}

fn combat_slot_border(
    game: &Game,
    slot_idx: usize,
    rect: Rect,
    pointer: Vec2,
    drop_target: Option<DropTarget>,
    hovered_att: Option<AttachmentKind>,
) -> Color {
    match drop_target {
        Some(DropTarget::CombatSlot { idx, valid }) if idx == slot_idx => {
            if valid {
                SEMANTIC_OK
            } else {
                SEMANTIC_DANGER
            }
        }
        _ if hovered_att.is_some_and(|a| slot_compatible_with_att(game, slot_idx, a)) => {
            let pulse = 0.60 + 0.40 * (game.time * 9.0).sin().abs();
            with_alpha(ACCENT_GOLD, pulse)
        }
        _ if rect.contains(pointer) => BORDER_ACTIVE,
        _ if game.player.loadout.active == slot_idx => ACCENT_GOLD,
        _ => BORDER_SUBTLE,
    }
}

fn draw_combat_slot_contents(
    game: &Game,
    (weapons, gear): (&WeaponSprites, &GearSprites),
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
        INACTIVE_THROWABLE_TINT
    };
    match entry.item {
        SlotItem::Weapon(kind) => {
            let center = vec2(rect.x + rect.w * 0.5, rect.y + rect.h * 0.52);
            weapons.box_kit(
                kind,
                entry.attachments,
                center,
                vec2(rect.w - 16.0, rect.h - 20.0),
                1.35,
                false,
                tint,
            );
            let name = game.player.profiles.name(kind, language);
            label(name, rect.x + 6.0, rect.bottom() - 10.0, 0.68, TEXT_PRIMARY);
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
                    TEXT_SECONDARY,
                );
            } else if let Some(cal) = AmmoCaliber::for_weapon(kind) {
                let res = game.player.inventory.ammo_count(cal);
                let s = format!("{res} {}", cal.short_name(language));
                label(
                    &s,
                    rect.right() - width(&s, 0.64) - 4.0,
                    rect.bottom() - 10.0,
                    0.64,
                    TEXT_MUTED,
                );
            }
        }
        SlotItem::Throwable(gkind) => {
            gear.draw_grenade(
                gkind,
                vec2(rect.x + rect.w * 0.5, rect.y + 21.0),
                vec2(24.0, 24.0),
                tint,
            );
            let name = match (gkind, language) {
                (GrenadeKind::Frag, Language::English) => "FRAG",
                (GrenadeKind::Frag, Language::SimplifiedChinese) => "破片手雷",
                (GrenadeKind::Smoke, Language::English) => "SMOKE",
                (GrenadeKind::Smoke, Language::SimplifiedChinese) => "烟雾弹",
                (GrenadeKind::Incendiary, Language::English) => "MOLOTOV",
                (GrenadeKind::Incendiary, Language::SimplifiedChinese) => "燃烧瓶",
            };
            label(name, rect.x + 7.0, rect.bottom() - 10.0, 0.68, TEXT_PRIMARY);
            let s = format!("×{}", entry.count);
            label(
                &s,
                rect.right() - width(&s, 0.75) - 6.0,
                rect.bottom() - 10.0,
                0.75,
                ACCENT_GOLD,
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
    is_vicinity: bool,
    using_progress: Option<f32>,
) {
    let icon_rect = Rect::new(row.x + 2.0, row.y + 2.0, 26.0, row.h - 4.0);
    let text_x = icon_rect.right() + 4.0;
    match display {
        VicinityDisplay::Crate => {
            draw_box(icon_rect, with_alpha(ACCENT_GOLD, 0.16), ACCENT_GOLD);
            label("+", icon_rect.x + 10.0, icon_rect.y + 5.0, 0.9, ACCENT_GOLD);
            label(
                language.text("SUPPLY CRATE", "补给箱"),
                text_x,
                row.y + 4.0,
                0.72,
                ACCENT_GOLD,
            );
            label(
                language.text("CLICK OPEN", "点击开启"),
                text_x,
                row.y + 13.0,
                0.62,
                TEXT_MUTED,
            );
        }
        VicinityDisplay::Item(item) => {
            draw_inv_item_visual(weapons, gear, icon_rect, item);
            if is_vicinity {
                draw_vicinity_badge(game, icon_rect, item);
            }
            let wt = item.total_weight().to_string();
            let wt_w = width(&wt, 0.65);
            let max_w = (row.right() - text_x - wt_w - 6.0).max(20.0);
            let (title, sub) = describe_item_compact(game, language, item);
            let title_sc = (max_w / width(title, 1.0).max(1.0)).min(0.70);
            label(title, text_x, row.y + 3.0, title_sc, TEXT_PRIMARY);
            if !sub.is_empty() {
                let sub_sc = (max_w / width(&sub, 1.0).max(1.0)).min(0.62);
                label(&sub, text_x, row.y + 12.0, sub_sc, TEXT_SECONDARY);
            }
            label(
                &wt,
                row.right() - wt_w - 4.0,
                row.y + 12.0,
                0.65,
                ACCENT_GOLD,
            );
            if let Some(prog) = using_progress {
                let fill_w = ((row.w - 2.0) * prog).round().clamp(0.0, row.w - 2.0);
                draw_rectangle(row.x + 1.0, row.bottom() - 2.5, fill_w, 2.0, ACCENT_GOLD);
            }
        }
    }
}

fn draw_vicinity_badge(game: &Game, icon_rect: Rect, item: InvItemKind) {
    let is_upgrade = match item {
        InvItemKind::Armor(vest) => {
            vest.is_intact() && vest.level.tier() > game.player.armor.level.tier()
        }
        InvItemKind::Backpack(kind) => {
            let cur_tier = game.player.inventory.backpack.map_or(0, |b| b.tier());
            kind.tier() > cur_tier
        }
        _ => false,
    };
    if is_upgrade {
        // Crisp green upward triangle (▲) top-right of icon box
        let cx = icon_rect.right() - 4.0;
        let top = icon_rect.y + 1.0;
        draw_triangle(
            vec2(cx, top),
            vec2(cx - 2.5, top + 4.0),
            vec2(cx + 2.5, top + 4.0),
            SEMANTIC_OK,
        );
        return;
    }
    let is_compatible = match item {
        InvItemKind::Ammo { caliber, .. } => (0..3).any(|idx| {
            matches!(
                game.player.loadout.slot(idx).map(|s| s.item),
                Some(SlotItem::Weapon(w)) if AmmoCaliber::for_weapon(w) == Some(caliber)
            )
        }),
        InvItemKind::Attachment(att) => (0..3).any(|idx| {
            game.player.loadout.slot(idx).is_some_and(|s| {
                matches!(s.item, SlotItem::Weapon(w) if game.player.profiles.allows(w, att))
                    && s.attachments.get(att.slot()).is_none()
            })
        }),
        _ => false,
    };
    if is_compatible {
        // Crisp gold 3x3 dot (●) top-right of icon box
        draw_rectangle(icon_rect.right() - 4.0, icon_rect.y + 1.0, 3.0, 3.0, ACCENT_GOLD);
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
        InvItemKind::Weapon {
            kind, attachments, ..
        } => {
            weapons.box_kit(kind, attachments, center, bounds, 1.5, false, WHITE);
        }
        InvItemKind::Throwable { kind, .. } => {
            gear.draw_grenade(kind, center, bounds, WHITE);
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
        InvItemKind::Med(m, _) => medical_icon(center, m),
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
    if slot_idx == SLOT_SIDEARM && !slot_supports_any_mod(game, SLOT_SIDEARM) {
        return;
    }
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
            matches!(d.item, InvItemKind::Attachment(a) if a.slot() == mod_slot && weapon_kind.is_some_and(|w| game.player.profiles.allows(w, a)))
        });
        let border = if hovered && matches!(drop_target, Some(DropTarget::ModSlot { valid: false, .. }))
        {
            SEMANTIC_DANGER
        } else if open && compatible_drag {
            SEMANTIC_OK
        } else if hovered && weapon_kind.is_some() && open {
            ACCENT_GOLD
        } else if installed.is_some() {
            ACCENT_GOLD
        } else if weapon_kind.is_some() && !open {
            with_alpha(BORDER_SUBTLE, 0.45)
        } else {
            BORDER_SUBTLE
        };
        let bg = if weapon_kind.is_some() && !open {
            with_alpha(SURFACE_0, 0.55)
        } else if installed.is_some() {
            SURFACE_2
        } else {
            SURFACE_0
        };
        draw_flat_panel(cell, bg, border);

        if let Some(att) = installed {
            let center = vec2(cell.x + cell.w * 0.5, cell.y + cell.h * 0.5);
            gear.draw_attachment(
                att,
                center,
                vec2(cell.w - 2.0, cell.h - 2.0),
                WHITE,
            );
        } else if weapon_kind.is_some() && !open {
            let mark = "-";
            let tw = width(mark, 0.58);
            label(
                mark,
                (cell.x + (cell.w - tw) * 0.5).round(),
                (cell.y + cell.h * 0.5 - 3.5).round(),
                0.58,
                with_alpha(TEXT_DISABLED, 0.65),
            );
        } else {
            let tag = mod_slot.short_label(language);
            let tw = width(tag, 0.50);
            label(
                tag,
                (cell.x + (cell.w - tw) * 0.5).round(),
                (cell.y + cell.h * 0.5 - 3.0).round(),
                0.50,
                with_alpha(TEXT_MUTED, 0.85),
            );
        }
    }
}

fn draw_vertical_durability_bar(bar: Rect, ratio: f32, fill: Color) {
    draw_rectangle(bar.x, bar.y, bar.w, bar.h, SURFACE_0);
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
    draw_rectangle_lines(bar.x, bar.y, bar.w, bar.h, 1.0, BORDER_SUBTLE);
}

#[allow(dead_code)]
fn draw_helmet_placeholder(pos: Vec2) {
    let w = 18.0;
    let h = 15.0;
    draw_rectangle_lines(pos.x, pos.y + 3.0, w, h - 3.0, 1.0, BORDER_SUBTLE);
    draw_rectangle(pos.x + 2.0, pos.y + 1.0, w - 4.0, 2.0, BORDER_SUBTLE);
    draw_rectangle(pos.x + 4.0, pos.y + 9.0, w - 8.0, 4.0, SURFACE_0);
}

fn armor_color(level: ArmorLevel) -> Color {
    match level {
        ArmorLevel::None => TEXT_MUTED,
        ArmorLevel::Lv1 => TEXT_SECONDARY,
        ArmorLevel::Lv2 => SEMANTIC_OK,
        ArmorLevel::Lv3 => ACCENT_GOLD,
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
            (title, format!("×{count}"))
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
            (caliber.short_name(language), format!("×{count}"))
        }
        InvItemKind::Med(m, n) => {
            let eff = match m {
                crate::inventory::Medicine::Drink => {
                    language.text("+40% Boost", "+40%能量").to_owned()
                }
                _ => m.localized_effect(language),
            };
            (m.localized(language), format!("×{n} {eff}"))
        }
        InvItemKind::Attachment(att) => (
            att.short_name(language),
            att.slot().short_label(language).to_string(),
        ),
    }
}

fn describe_item(
    game: &Game,
    language: Language,
    item: InvItemKind,
) -> (&str, String, Option<&'static str>) {
    let wt = item.total_weight();
    let wt_lbl = language.text("WT", "重");
    match item {
        InvItemKind::Weapon { kind, ammo, .. } => {
            let title = game.player.profiles.name(kind, language);
            let sub = match ammo {
                Some(r) => format!("{wt_lbl} {wt}  {} {r}", language.text("AMMO", "余弹")),
                None => format!("{wt_lbl} {wt}"),
            };
            (title, sub, None)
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
            (title, format!("×{count}  {wt_lbl} {wt}"), None)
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
                None,
            )
        }
        InvItemKind::Backpack(kind) => (
            kind.name(language),
            format!("+{}  {wt_lbl} {wt}", kind.capacity_bonus()),
            None,
        ),
        InvItemKind::Ammo { caliber, count } => (
            caliber.name(language),
            format!("×{count}  {wt_lbl} {wt}"),
            None,
        ),
        InvItemKind::Med(m, n) => {
            let bal = crate::balance::combat_balance();
            let cast_s = match m {
                crate::inventory::Medicine::Bandage => bal.bandage_time,
                crate::inventory::Medicine::Kit => bal.kit_time,
                crate::inventory::Medicine::Drink => bal.drink_time,
            };
            let warn = if matches!(
                m,
                crate::inventory::Medicine::Bandage | crate::inventory::Medicine::Kit
            ) && game.player_health_ratio() >= crate::inventory::Treatment::HEAL_CAP_RATIO
            {
                Some(language.text(
                    "At 70% cap · Use Energy Drink",
                    "已达 70% 上限 · 请用能量饮料",
                ))
            } else {
                None
            };
            (
                m.localized(language),
                format!(
                    "×{n} {}  {cast_s:.1}s  {wt_lbl} {wt}",
                    m.localized_effect(language)
                ),
                warn,
            )
        }
        InvItemKind::Attachment(att) => (
            att.name(language),
            format!("{wt_lbl} {wt}"),
            None,
        ),
    }
}

fn draw_box(rect: Rect, fill: Color, border: Color) {
    draw_flat_panel(rect, fill, border);
}

#[cfg(test)]
mod online_input_tests {
    use super::*;

    #[test]
    fn server_authoritative_bag_header_is_outside_scrollable_hit_area() {
        let rect = BAG_LIST_RECT;
        for count in [1, 8, 9, 24] {
            let scroll = list_max_scroll(count, rect.h);
            assert_eq!(scroll % ROW_PITCH, 0.);
            assert_eq!(hit_list_idx(rect, count, scroll, vec2(160., 44.)), None);
            assert_eq!(hit_list_idx(rect, count, scroll, vec2(160., rect.y + 1.)),
                Some(count.saturating_sub(8)));
            assert_eq!(hit_list_idx(rect, count, scroll, vec2(160., rect.y + ROW_H + 1.)), None);
        }
    }

    #[test]
    fn server_authoritative_drag_release_without_motion_frame() {
        let pending = PendingPress {
            origin: PendingOrigin::CombatSlot(3),
            pressed_at: vec2(350., 235.),
            item: InvItemKind::Throwable { kind: GrenadeKind::Frag, count: 1 },
        };
        assert!(matches!(pending.release_online(vec2(351., 235.)), Some(InventoryAction::Select(3))));
        assert!(matches!(pending.release_online(vec2(40., 60.)),
            Some(InventoryAction::Drag(PendingOrigin::CombatSlot(3), [40., 60.]))));
    }
}

pub fn medical_icon(p: Vec2, m: crate::inventory::Medicine) {
    medical_icon_sized(p, m, 16.0);
}

pub fn medical_icon_sized(p: Vec2, m: crate::inventory::Medicine, size: f32) {
    thread_local! {
        static ICONS: [Texture2D; 3] = [
            include_bytes!("../assets/medicine/bandage.png").as_slice(),
            include_bytes!("../assets/medicine/kit.png").as_slice(),
            include_bytes!("../assets/medicine/drink.png").as_slice(),
        ].map(|bytes| {
            let tex = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
            tex.set_filter(FilterMode::Nearest);
            tex
        });
    }
    let half = size * 0.5;
    ICONS.with(|icons| {
        draw_texture_ex(
            &icons[m as usize],
            (p.x - half).round(),
            (p.y - half).round(),
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(size, size)),
                ..Default::default()
            },
        );
    });
}
