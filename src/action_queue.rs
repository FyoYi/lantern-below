//! Local intent only. Each dispatched operation follows its normal authority path.
use crate::{
    game::{Controls, Game},
    inventory::{InvItemKind, MedBlock, Medicine},
    inventory_action::{InventoryAction, PendingOrigin},
    localization::Language,
    menu::config::{AppSettings, BindAction, InputBind},
    pixel_text::{label, width},
};
use macroquad::prelude::*;
use std::{collections::VecDeque, time::Instant};

const LIMIT: usize = 5;
const MED_KEYS: [KeyCode; 3] = [KeyCode::Key5, KeyCode::Key6, KeyCode::Key7];

fn unbound(settings: &AppSettings, key: KeyCode) -> bool {
    !BindAction::ALL
        .into_iter()
        .any(|a| settings.keybinds.get(a) == InputBind::Key(key))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Intent {
    Med(Medicine, Option<u32>),
    Reload,
    Slot(usize),
}

#[derive(Clone, Copy)]
pub(crate) struct Authority {
    pub next_input: u32,
    pub acknowledged: u32,
    pub inventory_pending: bool,
    pub reloading: bool,
}

#[derive(Default)]
pub(crate) struct Actions {
    pub enabled: bool,
    pub conflicting_keys: bool,
    pending: VecDeque<Intent>,
    pub clicked: Option<(Medicine, u32)>,
    pub clicked_slot: Option<usize>,
    notice: Option<(&'static str, Instant)>,
    previous: Option<(u32, u8)>,
    wait_input: u32,
    requested: bool,
    last_tick: Option<f32>,
}

impl Actions {
    fn notify(&mut self, msg: &'static str) {
        self.notice = Some((msg, Instant::now()));
    }

    fn push(&mut self, action: Intent) -> bool {
        if self.pending.len() >= LIMIT {
            return false;
        }
        self.pending.push_back(action);
        true
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn configure(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.clicked_slot = None;
            self.pending.clear();
        }
    }

    pub fn update(
        &mut self,
        game: &Game,
        settings: &AppSettings,
        input: &mut Controls,
        keys: bool,
        hp: f32,
        net: Option<Authority>,
    ) -> Option<InventoryAction> {
        let free = |key| unbound(settings, key);
        self.conflicting_keys = MED_KEYS.into_iter().any(|key| !free(key));
        let clear = settings.action_queue
            && (!keys || free(KeyCode::Backspace))
            && is_key_pressed(KeyCode::Backspace);
        if clear {
            self.pending.clear();
            self.clicked = None;
            self.clicked_slot = None;
            self.notify(settings.language.text("Queue cleared", "待执行动作已清空"));
            return None;
        }
        if let Some(i) = self.clicked_slot.take() {
            input.switch_slot = Some(i);
        }
        let mut med = self.clicked.take().map(|(m, id)| Intent::Med(m, Some(id)));
        if keys {
            if free(KeyCode::H) && is_key_pressed(KeyCode::H){
                let bag=&game.player.inventory;
                med=bag.treatment.using.map(|(id,m,_,_)|Intent::Med(m,Some(id))).or_else(||
                    [Medicine::Kit,Medicine::Bandage,Medicine::Drink].into_iter().find(|&m|
                        m.blocked(hp,crate::editor::combat::max_hp(),bag.treatment.boost).is_none()
                        && bag.items.iter().any(|e|matches!(e.kind,InvItemKind::Med(k,1..) if k==m))
                    ).map(|m|Intent::Med(m,None)));
            }
            for (m, key) in Medicine::ALL.into_iter().zip(MED_KEYS) {
                if free(key) && is_key_pressed(key) {
                    med = Some(Intent::Med(m, None));
                    break;
                }
            }
            if med.is_none() && free(KeyCode::H) && is_key_pressed(KeyCode::H) {
                med = self.pick_optimal_med(game, settings.language, hp);
            }
        }
        self.advance(game, settings, input, keys, hp, net, med)
    }

    fn pick_optimal_med(&mut self, game: &Game, lang: Language, hp: f32) -> Option<Intent> {
        let bag = &game.player.inventory;
        let has = |m: Medicine| {
            bag.items
                .iter()
                .any(|e| matches!(e.kind, InvItemKind::Med(k, 1..) if k == m))
        };
        let max = crate::editor::combat::max_hp();
        let ratio = if max > 0. { hp / max } else { 0. };
        let boost_full = bag.treatment.boost >= crate::inventory::Treatment::BOOST_MAX;
        let can_drink = has(Medicine::Drink) && !boost_full;
        let chosen = if ratio < 0.45 {
            if has(Medicine::Kit) {
                Some(Medicine::Kit)
            } else if has(Medicine::Bandage) {
                Some(Medicine::Bandage)
            } else if can_drink {
                Some(Medicine::Drink)
            } else {
                None
            }
        } else if ratio < crate::inventory::Treatment::HEAL_CAP_RATIO {
            if has(Medicine::Bandage) {
                Some(Medicine::Bandage)
            } else if has(Medicine::Kit) {
                Some(Medicine::Kit)
            } else if can_drink {
                Some(Medicine::Drink)
            } else {
                None
            }
        } else if can_drink {
            Some(Medicine::Drink)
        } else {
            if has(Medicine::Drink) && boost_full {
                self.notify(lang.text("Boost bar is full", "能量条已满"));
            } else if ratio < 1.0 && !boost_full {
                self.notify(lang.text(
                    "70% cap · need Energy Drink",
                    "已达 70% 上限 · 需要能量饮料",
                ));
            } else {
                self.notify(lang.text("No medicine left", "背包中没有该药品"));
            }
            return None;
        };
        chosen.map(|m| Intent::Med(m, None))
    }

    #[allow(clippy::too_many_arguments)]
    fn advance(
        &mut self,
        game: &Game,
        settings: &AppSettings,
        input: &mut Controls,
        keys: bool,
        hp: f32,
        net: Option<Authority>,
        med: Option<Intent>,
    ) -> Option<InventoryAction> {
        let p = &game.player;
        let bag = &p.inventory;
        let t = &bag.treatment;
        let lang = settings.language;
        let enabled = settings.action_queue;
        self.configure(enabled);
        let count = |id| {
            bag.items
                .iter()
                .find_map(|e| match e.kind {
                    InvItemKind::Med(_, n) if e.id == id => Some(n),
                    _ => None,
                })
                .unwrap_or(0)
        };
        if let Some((id, n)) = self.previous.take()
            && t.using.is_none()
            && count(id) >= n
        {
            if game.is_player_burning() {
                self.notify(lang.text(
                    "Treatment interrupted by fire",
                    "着火中断了用药",
                ));
            } else {
                self.notify(lang.text(
                    "Treatment interrupted · stand still",
                    "用药中断，请站稳后重试",
                ));
            }
        }
        self.previous = t.using.map(|(id, _, _, _)| (id, count(id)));
        let blocked = net.is_some_and(|n| n.inventory_pending || n.acknowledged < self.wait_input);
        if self.requested && !blocked {
            self.requested = false;
            if t.using.is_none() {
                if game.is_player_burning() {
                    self.notify(lang.text("Cannot heal while burning", "着火时无法用药"));
                } else {
                    self.notify(
                        lang.text("Treatment failed · stand still", "用药未生效，请站稳后重试"),
                    );
                }
            }
        }
        let med = if med.is_some() && game.is_player_burning() {
            self.notify(lang.text("Cannot heal while burning", "着火时无法用药"));
            None
        } else {
            med
        };
        let next = if enabled {
            if t.using.is_some() && (input.attack || input.attack_pressed) {
                // Firing immediately breaks healing and clears queued actions instead of locking the player out.
                self.pending.clear();
                return None;
            }
            let slot = input.switch_slot.take().or_else(|| {
                let dir = std::mem::take(&mut input.scroll_slot);
                (dir != 0 && p.scroll_cooldown <= 0.)
                    .then(|| p.loadout.next_slot_in_dir(dir))
                    .flatten()
            });
            for action in [
                med,
                slot.map(Intent::Slot),
                std::mem::take(&mut input.reload).then_some(Intent::Reload),
            ]
            .into_iter()
            .flatten()
            {
                if !self.push(action) {
                    self.notify(lang.text("Queue full (5)", "队列已满（5）"));
                }
            }
            if blocked
                || t.using.is_some()
                || p.is_switching()
                || p.spear.is_thrusting()
                || p.dagger.is_thrusting()
                || p.grenade_hand.pin_pulled
                || p.grenade_hand.pulling_pin
                || net.map_or_else(
                    || {
                        p.carbine.reload_progress().is_some()
                            || p.shotgun.reload_progress().is_some()
                            || p.crossbow.reload_progress().is_some()
                    },
                    |n| n.reloading,
                )
                || net.is_none() && self.last_tick == Some(game.time)
                || !keys && matches!(self.pending.front(), Some(Intent::Reload))
            {
                return None;
            }
            self.pending.pop_front()?
        } else {
            med?
        };
        match next {
            Intent::Med(m, id) => {
                let entry = bag.items.iter().find(|e| {
                    id.is_none_or(|i| e.id == i) && matches!(e.kind,InvItemKind::Med(k,1..) if k==m)
                });
                let Some(e) = entry else {
                    self.notify(lang.text("No medicine left", "背包中没有该药品"));
                    return None;
                };
                if blocked {
                    self.notify(lang.text("Waiting for server", "等待服务器确认"));
                    return None;
                }
                if t.using.is_none() {
                    let max = crate::editor::combat::max_hp();
                    if let Some(reason) = m.blocked(hp, max, t.boost) {
                        self.notify(match reason {
                            MedBlock::Dead => lang.text("Cannot use while down", "倒地后无法用药"),
                            MedBlock::Full => {
                                lang.text("Already at full health", "生命已满，无需用药")
                            }
                            MedBlock::KitLimit => lang.text(
                                "Bandage/First aid cap at 70% — use Energy Drink",
                                "绷带与急救包最高补至 70%，请用能量饮料回满",
                            ),
                            MedBlock::Boosted => {
                                lang.text("Boost bar is full", "能量条已满")
                            }
                        });
                        return None;
                    }
                    self.requested = true;
                } else if t.using.is_some_and(|(current, _, _, _)| current != e.id) {
                    self.notify(lang.text(
                        "Busy · repeat current medicine to cancel",
                        "用药中，再按当前药品取消",
                    ));
                    return None;
                } else {
                    self.previous = None;
                    self.notify(lang.text("Treatment cancelled", "已取消用药"));
                }
                return Some(InventoryAction::Quick(PendingOrigin::BagItem(e.id)));
            }
            Intent::Reload => {
                if p.weapon
                    .and_then(crate::ammo::AmmoCaliber::for_weapon)
                    .is_none()
                {
                    self.notify(lang.text("No firearm equipped", "当前武器无法换弹"));
                    return None;
                }
                input.reload = true;
            }
            Intent::Slot(i) => {
                if p.loadout.slot(i).is_none() || i == p.loadout.active {
                    self.notify(lang.text("Slot empty or already active", "武器槽为空或已装备"));
                    return None;
                }
                if !keys {
                    return Some(InventoryAction::Select(i));
                }
                input.switch_slot = Some(i);
            }
        }
        if let Some(n) = net {
            self.wait_input = n.next_input;
        } else {
            self.last_tick = Some(game.time);
        }
        None
    }

    pub fn draw(&self, game: &Game, lang: Language, open: bool) {
        use crate::menu::widgets::{
            ACCENT_GOLD, BORDER_SUBTLE, TEXT_PRIMARY, TEXT_SECONDARY, draw_hairline_rect,
        };
        // Keep closed-HUD queue line strictly single-line at y = 212.0 (clear of drowning pill
        // at y = 184 and kill banner at y = 224). When backpack is open, float cleanly in top center
        // above BAG_RECT (y < 14) so it never covers the synced mini HP+Boost bar inside BAG_RECT.
        let y = if open { 3.0 } else { 212.0 };
        let line = |text: &str, y: f32, color| {
            let sc = if open { 0.62 } else { 0.72 };
            let w = width(text, sc);
            let h = if open { 10.0 } else { 11.0 };
            let r = Rect::new(
                (240. - w * 0.5 - 4.).round(),
                (y - 1.5).round(),
                (w + 8.).round(),
                h,
            );
            draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(13, 17, 23, 198));
            draw_hairline_rect(r, BORDER_SUBTLE);
            label(text, (240. - w * 0.5).round(), y, sc, color);
        };
        let queue_txt = if !self.pending.is_empty() {
            let names = self
                .pending
                .iter()
                .map(|a| match a {
                    Intent::Med(m, _) => lang
                        .text(["Bandage", "Kit", "Drink"][*m as usize], m.name())
                        .to_string(),
                    Intent::Reload => lang.text("Reload", "换弹").to_string(),
                    Intent::Slot(i) => format!("#{}", i + 1),
                })
                .collect::<Vec<_>>()
                .join(" > ");
            Some(format!("{} {} [Backspace]", lang.text("Next", "待执行"), names))
        } else {
            None
        };
        if let Some((msg, start)) = self.notice
            && start.elapsed().as_secs_f32() < 1.7
        {
            line(msg, y, ACCENT_GOLD);
        } else if open && let Some((_, m, left, _)) = game.player.inventory.treatment.using {
            line(
                &format!("{}  {:.1}s", m.localized(lang), left as f32 / 60.),
                y,
                TEXT_PRIMARY,
            );
        } else if let Some(q) = queue_txt {
            line(&q, y, TEXT_SECONDARY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ammo::AmmoCaliber,
        arena::Map,
        editor::combat::{DropItem, SpawnChoice, survival},
        grenade::SlotEntry,
        net::protocol::SIM_STEP,
        profile::Profile,
        weapon::WeaponKind,
    };

    #[test]
    fn custom_binding_takes_priority() {
        let mut settings = AppSettings::default();
        assert!(MED_KEYS.into_iter().all(|key| unbound(&settings, key)));
        settings
            .keybinds
            .set_with_swap(BindAction::Reload, InputBind::Key(KeyCode::Key6));
        assert!(!unbound(&settings, KeyCode::Key6));
        assert!(unbound(&settings, KeyCode::Key5));
    }

    #[test]
    fn bounded_and_cleared() {
        let mut q = Actions::default();
        assert!(!AppSettings::decode_from_str("camera_rotation = true").action_queue);
        for _ in 0..LIMIT {
            assert!(q.push(Intent::Reload));
        }
        assert!(!q.push(Intent::Slot(1)));
        q.configure(false);
        assert!(q.pending.is_empty());
        q.push(Intent::Reload);
        q.wait_input = 9;
        q.reset();
        assert!(q.pending.is_empty() && q.wait_input == 0);
    }

    #[test]
    fn wait_for_ack_and_weapon_phase() {
        let mut q = Actions::default();
        let settings = AppSettings {
            action_queue: true,
            ..Default::default()
        };
        let mut g = Game::new();
        g.player.weapon = Some(WeaponKind::Carbine);
        q.push(Intent::Reload);
        q.push(Intent::Reload);
        for (ack, inventory, reloading, expected) in [
            (0, true, false, false),
            (0, false, false, true),
            (0, false, false, false),
            (2, false, true, false),
            (2, false, false, true),
        ] {
            let mut input = Controls {
                attack: true,
                charge: true,
                movement: Vec2::X,
                ..Default::default()
            };
            q.advance(
                &g,
                &settings,
                &mut input,
                true,
                50.,
                Some(Authority {
                    next_input: 2,
                    acknowledged: ack,
                    inventory_pending: inventory,
                    reloading,
                }),
                None,
            );
            assert_eq!(input.reload, expected);
            assert!(input.attack && input.charge && input.movement == Vec2::X);
        }
        assert!(q.pending.is_empty());
    }

    #[test]
    fn injured_human_mixed_fifo() {
        let Map::Skirmish(mut setup) = survival::solo() else {
            unreachable!()
        };
        setup.seed = 137;
        let p = Profile::legacy();
        let mut g = Box::new(Game::with_tuning(
            Map::Skirmish(setup),
            p.tuning,
            p.targets,
            p.weapons,
        ));
        let b = g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts.clear();
        b.set_slot_spawn_choice(0, SpawnChoice::Point(0));
        b.request_slot_respawn(0);
        g.update_step(SIM_STEP, Default::default(), false, false);
        let b = g.battle.as_mut().unwrap();
        let f = b.fighters[0].as_mut().unwrap();
        f.hp = 20.;
        let at = f.pos;
        let caliber = AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap();
        let mut rifle = SlotEntry::weapon(WeaponKind::Carbine);
        rifle.ammo = Some(15);
        for item in [
            DropItem::Med(Medicine::Bandage, 2),
            DropItem::Ammo { caliber, count: 15 },
            DropItem::Slot(rifle),
            DropItem::Slot(SlotEntry::weapon(WeaponKind::Shotgun)),
        ] {
            g.battle.as_mut().unwrap().push_ground_drop(at, item);
            g.pick_up_skirmish_item();
        }
        assert_eq!(g.player.loadout.active, 1);
        let settings = AppSettings {
            action_queue: true,
            ..Default::default()
        };
        let mut q = Actions::default();
        let mut trace = vec![];
        for tick in 0..800 {
            let hp = g.battle.as_ref().unwrap().human().unwrap().hp;
            let mut input = Controls {
                switch_slot: match tick {
                    1 => Some(0),
                    3 => Some(1),
                    _ => None,
                },
                reload: tick == 2,
                ..Default::default()
            };
            let med = match tick {
                0 | 5 => Some(Intent::Med(Medicine::Bandage, None)),
                4 => Some(Intent::Med(Medicine::Kit, Some(999))),
                _ => None,
            };
            if let Some(a) = q.advance(&g, &settings, &mut input, true, hp, None, med) {
                trace.push("med");
                a.apply(&mut g);
            }
            if input.reload {
                trace.push("reload");
            }
            if input.switch_slot == Some(0) {
                trace.push("rifle");
            }
            if input.switch_slot == Some(1) {
                assert_eq!(g.player.carbine.rounds(), 30);
                trace.push("shotgun");
            }
            g.update_step(SIM_STEP, input, false, false);
        }
        assert_eq!(trace, ["med", "rifle", "reload", "shotgun", "med"]);
        assert_eq!(g.battle.as_ref().unwrap().human().unwrap().hp, 44.);
        assert_eq!(g.player.inventory.ammo_count(caliber), 0);
        assert!(q.pending.is_empty());
    }
}
