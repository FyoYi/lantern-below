//! The squad list reads only the same public-to-team data used by the pins.
//! Copy a destination once: another player's next ping cannot steer the user.
use super::*;

fn members(b: &Battle, me: usize) -> impl Iterator<Item = usize> + '_ {
    (0..crate::editor::combat::guards::FIRST)
        .filter(move |&i| i != me && b.same_team(me, i) && b.fighters[i].is_some())
        .take(3)
}

fn row(index: usize) -> Rect {
    Rect::new(9., 89. + index as f32 * 36., 108., 34.)
}

pub(in crate::view) fn pin_at(b: &Battle, me: usize, point: Vec2) -> Option<Vec2> {
    if !b.airborne(me) {
        return None;
    }
    let (_, i) = members(b, me)
        .enumerate()
        .find(|(j, _)| row(*j).contains(point))?;
    b.fighters[i].as_ref().filter(|f| f.alive())?;
    b.marks[i]
}

pub(super) fn list(b: &Battle, me: usize, lang: Language, bounds: Rect) {
    let Some(flight) = b.flight() else { return };
    if members(b, me).next().is_none() {
        return;
    }
    let dark = Color::new(0.03, 0.09, 0.14, 0.94);
    let soft = col(0xaec5d2);
    rect(9., 72., 108., 16., dark);
    label(lang.text("SQUAD DROP", "小队空降"), 15., 76., 0.67, WHITE);
    let mut taken = Vec::<Vec2>::new();
    for (j, i) in members(b, me).enumerate() {
        let area = row(j);
        let f = b.fighters[i].as_ref().unwrap();
        let ink = if f.alive() {
            crate::editor::ACCENTS[i]
        } else {
            soft
        };
        let jmp = flight.rider(i);
        let phase = if !f.alive() {
            lang.text("Out", "淘汰")
        } else {
            match jmp.map(|a| a.phase) {
                Some(Phase::Cabin) => lang.text("Cabin", "机舱"),
                Some(Phase::Freefall) => lang.text("Fall", "下落"),
                Some(Phase::Canopy) => lang.text("Chute", "开伞"),
                None => lang.text("Ground", "落地"),
            }
        };
        let mut name = b.slot_name(i).unwrap_or("").to_owned();
        let mut who = format!("#{}  {name}", i + 1);
        while width(&who, 0.60) > 48. && name.pop().is_some() {
            who = format!("#{}  {name}..", i + 1);
        }
        let status = match jmp {
            Some(a) if a.phase != Phase::Cabin => format!("{phase} {:.0}m", a.altitude),
            _ => phase.to_owned(),
        };
        let status_w = width(&status, 0.59);
        rect(area.x, area.y, area.w, area.h, dark);
        rect(area.x, area.y, 2., area.h, ink);
        label(
            &who,
            area.x + 6.,
            area.y + 5.,
            (48. / width(&who, 1.).max(1.)).min(0.65),
            ink,
        );
        label(
            &status,
            area.right() - status_w - 5.,
            area.y + 5.,
            0.59,
            WHITE,
        );
        let pin = b.marks[i].filter(|_| f.alive());
        let synced = pin.is_some_and(|m| b.marks[me].is_some_and(|v| v.distance(m) < 1.));
        let water = pin.is_some_and(|m| b.board.water(m));
        let hint = if let Some(m) = pin {
            let t = crate::editor::board::cell(m);
            let tag = if synced {
                lang.text("Copied", "已采用")
            } else if water {
                lang.text("Water", "水上标点")
            } else {
                lang.text("Pin", "标点")
            };
            format!("{tag}   {} / {}", t.x, t.y)
        } else {
            lang.text("No pin", "未标点").to_owned()
        };
        label(
            &hint,
            area.x + 6.,
            area.y + 19.,
            0.6,
            if synced {
                ACCENT_GOLD
            } else if water {
                col(0xff957a)
            } else {
                soft
            },
        );
        if !f.alive() || jmp.is_some_and(|a| a.phase == Phase::Cabin) {
            continue;
        }
        let from = bounds.point() + jmp.map_or(f.pos, |a| a.pos()) * (bounds.w / b.board.size());
        let within = |p: Vec2| {
            atlas::FIELD.contains(p - Vec2::splat(5.)) && atlas::FIELD.contains(p + Vec2::splat(5.))
        };
        if !atlas::FIELD.contains(from) {
            continue;
        }
        let Some(at) = [
            vec2(8., 6.),
            vec2(-8., 6.),
            vec2(9., -7.),
            vec2(-9., -7.),
            vec2(0., 13.),
        ]
        .into_iter()
        .map(|d| d + from)
        .find(|&p| within(p) && taken.iter().all(|q| q.distance(p) > 9.)) else {
            continue;
        };
        taken.push(at);
        line(from, at, 0.9, ink);
        draw_circle(at.x, at.y, 4.8, dark);
        draw_circle_lines(at.x, at.y, 4.5, 0.8, ink);
        let id = (i + 1).to_string();
        label(
            &id,
            (at.x - width(&id, 0.6) * 0.5).round(),
            (at.y - 2.5).round(),
            0.6,
            WHITE,
        );
    }
    let help = lang.text("RMB row to copy pin", "右键队友栏采用标点");
    let help_y = row(members(b, me).count()).y;
    rect(9., help_y, 108., 16., dark);
    label(help, 15., help_y + 4., 0.57, ACCENT_GOLD);
}

#[test]
fn airlift_pin_is_team_only_and_never_moves_the_player() {
    use crate::{arena::Map, editor::combat::survival};
    let Map::Skirmish(mut setup) = survival::solo() else {
        unreachable!()
    };
    let seat = setup.slots[0];
    setup.slots[..16].fill(seat);
    setup.rules.team_preset = crate::editor::combat::TeamPreset::Squad;
    let mut g = Box::new(Game::for_map(Map::Skirmish(setup)));
    let b = g.battle.as_mut().unwrap();
    b.begin_airlift();
    for i in 0..16 {
        b.marks[i] = Some(vec2(i as f32 * 32. + 38., 960.));
    }
    for me in 0..16 {
        let before = b.fighters[me].as_ref().unwrap().pos;
        let ids = members(b, me).collect::<Vec<_>>();
        assert_eq!(ids.len(), 3);
        for (k, &i) in ids.iter().enumerate() {
            assert_eq!(i / 4, me / 4);
            let m = pin_at(b, me, row(k).point() + Vec2::splat(4.)).unwrap();
            assert_eq!(Some(m), b.marks[i]);
            assert!(intel::toggle(Some(m), m).is_none());
        }
        assert_eq!(b.fighters[me].as_ref().unwrap().pos, before);
        assert!(pin_at(b, me, row(3).point() + Vec2::splat(4.)).is_none());
    }
    b.fighters[1].as_mut().unwrap().hp = 0.;
    assert!(pin_at(b, 0, row(0).point() + Vec2::splat(4.)).is_none());
}
