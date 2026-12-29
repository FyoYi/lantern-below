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

pub(super) fn prompt(game: &Game, b: &Battle, lang: Language, binds: &KeyBindings, view: MapView) {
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
            blocked = p.inventory.pickup_blocked_until > b.time;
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
