//! Read the same candidate as the interaction key. Never query the loot
//! table to guess the contents of an unopened or out-of-reach container.
use super::*;
use crate::{ammo::AmmoCaliber, editor::combat::Interaction};

fn description(game: &Game, item: DropItem, lang: Language) -> String {
    match item {
        DropItem::Slot(e) => match e.item {
            SlotItem::Weapon(w) => {
                let name = game.player.profiles.name(w, lang);
                if let Some(c) = AmmoCaliber::for_weapon(w) {
                    format!("{name}  {}", c.short_name(lang))
                } else {
                    name.to_owned()
                }
            }
            SlotItem::Throwable(g) => grenade_label(g, lang).to_owned(),
        },
        DropItem::Med(m, n) => format!("{} x{n}", m.localized(lang)),
        DropItem::Armor(a) => a.level.name(lang).to_owned(),
        DropItem::Backpack(b) => b.name(lang).to_owned(),
        DropItem::Attachment(a) => a.name(lang).to_owned(),
        DropItem::Ammo { caliber, count } => format!("{} x{count}", caliber.short_name(lang)),
    }
}

pub(super) fn prompt(
    game: &Game,
    b: &Battle,
    lang: Language,
    binds: &KeyBindings,
    view: MapView,
    weapons: &WeaponSprites,
) {
    let p = &game.player;
    let Some(seat) = b.inventory_owner() else {
        return;
    };
    if b.prep_timer > 0. || b.vessel(seat).is_some() || b.boarding(p.pos, p.aim).is_some() {
        return;
    }
    let Some(target) = b.interaction_at(p.pos, &p.loadout) else {
        return;
    };
    let key = game
        .online_interact
        .unwrap_or_else(|| binds.get(BindAction::Interact).label(lang));
    let bag = binds.get(BindAction::Inventory).label(lang);
    let mut blocked = false;
    let mut focus = None;
    let mut gun = None;
    let text = match target {
        Interaction::Door(t) => {
            let verb = if b.board.wall(t) {
                lang.text("Open door", "开门")
            } else {
                lang.text("Close door", "关门")
            };
            format!("[{key}] {verb}")
        }
        Interaction::Recover(i) => format!(
            "[{key}] {} {}",
            lang.text("Recover", "收回"),
            description(game, b.drops[i].item, lang)
        ),
        Interaction::Crate(_) => format!("[{key}] {}", lang.text("Open crate", "开启补给箱")),
        Interaction::Ground(i) => {
            let d = &b.drops[i];

            if let Some(cache) = d.death {
                let air = b
                    .survival
                    .as_ref()
                    .is_some_and(|r| r.air.crates.iter().any(|c| c.key == cache));
                let name = if air {
                    lang.text("Airdrop", "搜刮空投")
                } else {
                    lang.text("Loot", "搜刮战利品")
                };
                format!("[{key} / {bag}] {name}")
            } else {
                focus = Some(view.screen_at(d.pos));
                let name = description(game, d.item, lang);
                if let DropItem::Slot(entry) = d.item
                    && matches!(entry.item, SlotItem::Weapon(_))
                {
                    gun = Some(entry);
                } else {
                    blocked =
                        p.inventory.pickup_blocked_until > b.time && still_blocked(game, d.item);
                }
                if blocked {
                    format!("[{bag}] {name}")
                } else {
                    format!("[{key}] {name}")
                }
            }
        }
    };
    if let Some(at) = focus {
        let pulse = 0.5 + 0.5 * (game.time * 5.).sin();
        draw_circle_lines(
            at.x,
            at.y,
            8. + pulse * 1.5,
            0.9,
            with_alpha(GOLD, 0.48 + 0.35 * pulse),
        );
    }
    if let Some(entry) = gun {
        weapon_offer(game, weapons, entry, lang, key);
        return;
    }
    let text = if blocked {
        format!("{}  {text}", lang.text("Bag full", "背包已满"))
    } else {
        text
    };
    let scale = 0.76;
    let w = width(&text, scale);
    let x = ((WIDTH - w) * 0.5).round();
    let pill = Rect::new(x - 5., 172., (w + 10.).round(), 14.);
    draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(13, 17, 23, 210));
    draw_hairline_rect(pill, BORDER_SUBTLE);
    label(
        &text,
        x,
        175.,
        scale,
        if blocked {
            SEMANTIC_DANGER
        } else {
            ACCENT_GOLD
        },
    );
}

// A failed pickup belongs to the previous item. While that short toast is
// active, check whether this candidate can still equip or stack even in a full bag.
fn still_blocked(game: &Game, item: DropItem) -> bool {
    let p = &game.player;
    let held = p.loadout;
    match item {
        DropItem::Backpack(new)
            if p.inventory
                .backpack
                .is_none_or(|old| old.tier() < new.tier()) =>
        {
            return false;
        }
        DropItem::Armor(a) if a.is_upgrade_over(p.armor) => {
            return p.armor.is_intact()
                && !p
                    .inventory
                    .can_fit(crate::inventory::InvItemKind::Armor(p.armor));
        }
        DropItem::Attachment(a)
            if !p.diving
                && !held.reserved(held.active)
                && p.weapon.is_some_and(|w| {
                    held.active_weapon() == Some(w)
                        && p.profiles.allows(w, a)
                        && p.profiles.attachment_slots(w)[a.slot().index()]
                        && held.active_attachments().get(a.slot()).is_none()
                }) =>
        {
            return false;
        }
        DropItem::Slot(SlotEntry {
            item: SlotItem::Throwable(_),
            ..
        }) if held.slot(crate::grenade::SLOT_THROWABLE).is_none() => return false,
        DropItem::Slot(SlotEntry {
            item: SlotItem::Weapon(_),
            ..
        }) => return false,
        _ => {}
    }
    let item = crate::inventory::InvItemKind::from_drop_item(item);
    p.inventory.clone().add_item(item) == Some(item)
}

// Simulate the same slot choice on a copy. The simulation owns both the
// actual exchange and any displaced loot. Never open a sealed cache here.
fn exchange(game: &Game, entry: SlotEntry) -> crate::grenade::PickupResult {
    let mut held = game.player.loadout;
    held.pickup(entry)
}
fn weapon_offer(game: &Game, sprites: &WeaponSprites, entry: SlotEntry, lang: Language, key: &str) {
    let SlotItem::Weapon(w) = entry.item else {
        return;
    };
    let result = exchange(game, entry);
    let title = description(game, DropItem::Slot(entry), lang);
    let verb = if !result.picked_up {
        lang.text("Sidearm in flight", "副手已掷出")
    } else if result.displaced.is_some() {
        lang.text("Swap", "换取")
    } else {
        lang.text("Equip", "装备")
    };
    let title = if result.picked_up {
        format!("[{key}] {verb}  {title}")
    } else {
        format!("{verb}  {title}")
    };
    let mut details = Vec::new();
    if let Some(c) = AmmoCaliber::for_weapon(w) {
        if let Some(n) = entry.ammo {
            details.push(format!("{} {n}", lang.text("Loaded", "枪内")));
        }
        details.push(format!(
            "{} {}",
            lang.text("Bag", "备弹"),
            game.player.inventory.ammo_count(c)
        ));
    }
    for a in entry.attachments.slots.iter().flatten() {
        details.push(a.short_name(lang).into());
    }
    let details = details.join("  ");
    let old = result.displaced.filter(|_| result.picked_up);
    let status = old.and_then(|e| match e.item {
        SlotItem::Weapon(k) => {
            let n = e.attachments.slots.iter().flatten().count();
            let mut info = format!(
                "{} {}",
                lang.text("Drop", "放下"),
                game.player.profiles.name(k, lang)
            );
            if n > 0 {
                info.push_str(&format!("  {} x{n}", lang.text("Parts", "配件")));
            }
            Some(info)
        }
        _ => None,
    });
    let h = if status.is_some() {
        35.
    } else if details.is_empty() {
        17.
    } else {
        25.
    };
    let wtext = width(&title, 0.72)
        .max(width(&details, 0.59))
        .max(width(status.as_deref().unwrap_or(""), 0.62))
        .clamp(82., 158.);
    let area = Rect::new(((WIDTH - wtext - 60.) * 0.5).round(), 170., wtext + 60., h);
    draw_flat_panel(area, with_alpha(SURFACE_1, 0.95), BORDER_SUBTLE);
    let tint = if !result.picked_up {
        SEMANTIC_DANGER
    } else if status.is_some() {
        GOLD
    } else {
        AQUA
    };
    rect(area.x, area.y, 1.5, h, tint);
    sprites.box_kit(
        w,
        entry.attachments,
        vec2(area.x + 27., area.center().y),
        vec2(44., h - 5.),
        1.25,
        false,
        WHITE,
    );
    let row = |t: &str, y: f32, scale: f32, c: Color| {
        label(
            t,
            area.x + 54.,
            area.y + y,
            (wtext / width(t, 1.).max(1.)).min(scale),
            c,
        )
    };
    row(&title, 3., 0.72, tint);
    if !details.is_empty() {
        row(&details, 14., 0.59, IVORY);
    }
    if let Some(status) = status {
        row(&status, 24., 0.62, CORAL);
    }
}

use crate::gun_settings::FireMode;

fn action(
    lang: Language,
    key: &str,
    rounds: u8,
    reserve: Option<u16>,
    mode: Option<FireMode>,
    reload: Option<f32>,
) -> (String, Color) {
    if let Some(progress) = reload {
        let pct = (progress.clamp(0., 1.) * 100.).floor() as u8;
        return (format!("{} {pct}%", lang.text("Loading", "装填")), GOLD);
    }
    if rounds == 0 {
        return if reserve == Some(0) {
            (lang.text("Empty", "缺弹").into(), SEMANTIC_DANGER)
        } else {
            (format!("[{key}] {}", lang.text("Reload", "换弹")), GOLD)
        };
    }
    let label = match mode {
        Some(FireMode::Single) => lang.text("Single", "单发"),
        Some(FireMode::Burst) => lang.text("Burst", "连发"),
        Some(FireMode::Auto) => lang.text("Auto", "全自动"),
        None => lang.text("Safe", "停火"),
    };
    (label.into(), IVORY)
}

pub(super) fn weapon_status(
    game: &Game,
    weapon: WeaponKind,
    lang: Language,
    binds: &KeyBindings,
    y: f32,
    (rounds, reserve, mode, reload): (u8, Option<u16>, Option<FireMode>, Option<f32>),
) {
    let Some(c) = AmmoCaliber::for_weapon(weapon) else {
        return;
    };
    let (status, tint) = action(
        lang,
        binds.get(BindAction::Reload).label(lang),
        rounds,
        reserve,
        mode,
        reload,
    );
    let name = game.player.profiles.name(weapon, lang);
    let caliber = c.short_name(lang);
    let right = WIDTH - 91.;
    let w = width(&status, 0.75);
    let title = format!("{name}   {caliber}");
    let tw = width(&title, 0.72);
    rect(
        right - w.max(tw) - 4.,
        y,
        w.max(tw) + 8.,
        22.,
        color_u8!(10, 16, 22, 170),
    );
    label(&title, (right - tw).round(), y + 2., 0.72, IVORY);
    label(&status, (right - w).round(), y + 12., 0.75, tint);
}

#[test]
fn survival_pickup_ammo_and_rebind() {
    let zh = Language::SimplifiedChinese;
    let en = Language::English;
    assert_eq!(action(zh, "B", 0, Some(30), None, None).0, "[B] 换弹");
    assert_eq!(action(en, "T", 0, None, None, None).0, "[T] Reload");
    assert_eq!(action(zh, "B", 0, Some(0), None, None).0, "缺弹");
    assert_eq!(action(zh, "B", 0, Some(0), None, Some(0.5)).0, "装填 50%");
    for (m, desc) in [
        (FireMode::Auto, "Auto"),
        (FireMode::Burst, "Burst"),
        (FireMode::Single, "Single"),
    ] {
        assert_eq!(action(en, "T", 1, Some(0), Some(m), None).0, desc);
    }
}

#[test]
fn survival_pickup_loaded_exchange() {
    use crate::{
        attachments::{AttachmentKind as Part, WeaponAttachments},
        editor::{
            combat::{SpawnChoice, survival::solo_on},
            ruins::Ruin,
        },
        grenade::{Loadout, is_sidearm_weapon},
        inventory::{BackpackKind, InvItemKind},
        net::protocol::NetDrop,
    };
    let mut cases = 0;
    for ruin in [Ruin::Delta, Ruin::Archipelago, Ruin::Frost] {
        for authority in [false, true] {
            let mut g = Box::new(Game::for_map(solo_on(ruin)));
            let b = g.battle.as_mut().unwrap();
            if authority {
                b.enable_server_authoritative();
            }
            b.set_slot_spawn_choice(0, SpawnChoice::Point(0));
            b.request_slot_respawn(0);
            b.prep_timer = 0.001;
            g.update_step(1. / 60., Default::default(), false, true);
            let b = g.battle.as_mut().unwrap();
            let pos = b.fighters[0].as_ref().unwrap().pos;
            assert!(b.fighters[0].as_ref().unwrap().alive());
            let profiles = g.player.profiles.clone();
            let mut table = vec![];
            for w in WeaponKind::ALL {
                if AmmoCaliber::for_weapon(w).is_none() {
                    continue;
                }
                let mut kit = WeaponAttachments::new();
                for a in [
                    Part::Extended,
                    Part::Suppressor,
                    Part::RedDot,
                    Part::VerticalGrip,
                    Part::Stock,
                ] {
                    if profiles.allows(w, a) {
                        kit.install(a, profiles.attachment_slots(w)).unwrap();
                    }
                }
                let cap = kit
                    .effects()
                    .capacity(g.player.gun_for(w).unwrap().capacity());
                table.push(SlotEntry::weapon_with(w, Some(cap), kit));
            }
            assert_eq!(table.len(), 17);
            let interact = |g: &mut Game| {
                if authority {
                    g.slot_inventory(0, None)
                } else {
                    g.pick_up_skirmish_item()
                }
            };
            for &incoming in &table {
                let SlotItem::Weapon(w) = incoming.item else {
                    unreachable!()
                };
                let b = g.battle.as_mut().unwrap();
                b.drops.clear();
                let mut loadout = Loadout::empty();
                let old = if is_sidearm_weapon(w) {
                    SlotEntry::weapon(WeaponKind::Dagger)
                } else {
                    loadout.slots[1] = Some(SlotEntry::weapon_with(
                        WeaponKind::Mp5,
                        Some(9),
                        Default::default(),
                    ));
                    SlotEntry::weapon_with(WeaponKind::Carbine, Some(7), Default::default())
                };
                loadout.pickup(old);
                g.player.loadout = loadout;
                g.player.apply_active_slot(false);
                g.player.inventory.add_item(InvItemKind::Ammo {
                    caliber: AmmoCaliber::Mm762,
                    count: 9999,
                });
                assert_eq!(g.player.inventory.remaining_capacity(), 0);
                g.player.inventory.pickup_blocked_until = b.time + 1.8;
                b.fighters[0].as_mut().unwrap().inventory = g.player.inventory.clone();
                b.set_inventory_slot(Some(0));
                b.sync_human_loadout(loadout);
                b.set_inventory_slot(None);
                let d = DropItem::Slot(incoming);
                b.restore_human_drop(pos, d);
                let wire = NetDrop::from_item(1, pos.x, pos.y, 0., 10., d);
                let wire: NetDrop =
                    bincode::deserialize(&bincode::serialize(&wire).unwrap()).unwrap();
                assert!(matches!(wire.to_item(),DropItem::Slot(e) if e==incoming));
                assert!(!still_blocked(&g, d));
                assert!(!still_blocked(&g, DropItem::Backpack(BackpackKind::Lv1)));
                assert!(still_blocked(
                    &g,
                    DropItem::Ammo {
                        caliber: AmmoCaliber::Mm556,
                        count: 30
                    }
                ));
                let result = exchange(&g, incoming);
                assert!(result.picked_up);
                assert_eq!(result.displaced, Some(old));
                assert_eq!(g.player.loadout, loadout);
                interact(&mut g);
                let b = g.battle.as_ref().unwrap();
                let f = b.fighters[0].as_ref().unwrap();
                assert_eq!(
                    f.loadout.active_entry(),
                    Some(incoming),
                    "{ruin:?} {authority} {w:?}"
                );
                if authority {
                    assert_eq!(f.ammo_and_cap().0, incoming.ammo.unwrap() as u16, "{w:?}");
                }
                assert_eq!(b.drops.len(), 1);
                assert!(matches!(b.drops[0].item,DropItem::Slot(e) if e==old));
                interact(&mut g);
                let b = g.battle.as_ref().unwrap();
                assert_eq!(b.fighters[0].as_ref().unwrap().loadout, loadout);
                assert_eq!(b.drops.len(), 1);
                assert!(
                    matches!(b.drops[0].item,DropItem::Slot(e) if e==incoming),
                    "{ruin:?} {authority} {w:?} {:?}",
                    b.drops[0].item
                );
                cases += 1;
            }
            g.player.loadout = Loadout::single_weapon(WeaponKind::Spear);
            g.player.loadout.thrown = true;
            assert!(!exchange(&g, SlotEntry::weapon(WeaponKind::Pistol)).picked_up);
        }
    }
    assert_eq!(cases, 102);
}
