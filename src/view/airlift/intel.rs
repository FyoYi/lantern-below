//! Only the two public house coordinates from MatchInit. No live loot or actors.
use super::*;
use crate::editor::{
    board::cell,
    combat::survival::airlift::sites::{Site, pair},
};
fn sites(b: &Battle) -> Option<[Site; 2]> {
    pair(b.board.survey()?, b.survival.as_ref()?.rich)
}
fn row(i: usize) -> Rect {
    Rect::new(362., 178. + i as f32 * 29., 111., 28.)
}
fn key(i: usize) -> &'static str {
    if i == 0 { "A" } else { "B" }
}
fn badge(map: Rect, sites: &[Site; 2], i: usize) -> Vec2 {
    let p = map.point() + sites[i].pad * (map.w / (384. * 32.));
    let left = sites[0].pad.x <= sites[1].pad.x;
    let dir = if left == (i == 0) { -1. } else { 1. };
    let q = p + vec2(dir * 7., if p.y < atlas::FIELD.y + 13. { 9. } else { -9. });
    vec2(
        q.x.clamp(atlas::FIELD.x + 5., atlas::FIELD.right() - 5.),
        q.y,
    )
}
pub(in crate::view) fn site_at(b: &Battle, p: Vec2, map: Rect) -> Option<Vec2> {
    let sites = sites(b)?;
    (0..2)
        .find(|&i| {
            row(i).contains(p)
                || (atlas::FIELD.contains(p)
                    && atlas::FIELD.contains(map.point() + sites[i].pad * (map.w / b.board.size()))
                    && p.distance(badge(map, &sites, i)) <= 5.)
        })
        .map(|i| sites[i].pad)
}
pub(in crate::view) fn toggle(m: Option<Vec2>, target: Vec2) -> Option<Vec2> {
    (!m.is_some_and(|v| v.distance(target) < 1.)).then_some(target)
}
fn shade(b: &Battle, slot: usize, site: Site) -> Color {
    if b.marks[slot].is_some_and(|m| m.distance(site.pad) < 1.) {
        col(0x85f0ce)
    } else {
        col(0xff9069)
    }
}
pub(super) fn pins(b: &Battle, slot: usize, map: Rect) {
    let Some(sites) = sites(b) else {
        return;
    };
    let project = |p| map.point() + p * (map.w / b.board.size());
    for (i, &site) in sites.iter().enumerate() {
        let p = project(site.pad);
        if !atlas::FIELD.contains(p) {
            continue;
        }
        let q = badge(map, &sites, i);
        let accent = shade(b, slot, site);
        if map.w > 420. {
            line(p, project(site.door), 1.2, WHITE);
            draw_circle_lines(project(site.home).x, project(site.home).y, 4., 1., accent);
        }
        line(p, q, 1.6, INK);
        line(p, q, 0.75, accent);
        draw_circle(p.x, p.y, 2., INK);
        draw_circle(p.x, p.y, 1.1, accent);
        draw_rectangle(q.x - 5., q.y - 5., 10., 10., INK);
        draw_rectangle(q.x - 4., q.y - 4., 8., 8., accent);
        label(key(i), q.x - width(key(i), 0.55) * 0.5, q.y - 4., 0.55, INK);
    }
}
pub(super) fn list(b: &Battle, r: &Flight, a: &Jumper, slot: usize, lang: Language) {
    let Some(sites) = sites(b) else {
        return;
    };
    let x = 362.;
    draw_rectangle(x, 159., 111., 94., Color::new(0.03, 0.09, 0.14, 0.94));
    label(
        lang.text("SUPPLY HOUSES", "高级物资屋"),
        x + 6.,
        163.,
        0.61,
        col(0xffad82),
    );
    for (i, site) in sites.into_iter().enumerate() {
        let y = row(i).y;
        let accent = shade(b, slot, site);
        let course = Course::plan(r, *a, site.pad);
        let town = survival::sector_name(b, cell(site.home), lang);
        let area = if site.walk > 1 {
            format!("{town} {}{}", site.walk, lang.text("t walk", "格步行"))
        } else {
            town.to_string()
        };
        let (hint, ink) = advice(&course, a, lang);
        draw_rectangle(x, y, 111., 27., col(0x162e3e));
        draw_rectangle(x, y, 2., 27., accent);
        label(key(i), x + 6., y + 3., 0.61, accent);
        label(
            &area,
            x + 18.,
            y + 3.,
            (58. / width(&area, 1.)).min(0.55),
            WHITE,
        );
        let dist = format!("{:.0}{}", course.range / 32., lang.text("t", "格"));
        label(
            &dist,
            x + 106. - width(&dist, 0.5),
            y + 3.,
            0.5,
            TEXT_SECONDARY,
        );
        label(
            &hint,
            x + 6.,
            y + 15.,
            (98. / width(&hint, 1.).max(1.)).min(0.52),
            ink,
        );
    }
    let t = lang.text("RMB row: pin entrance", "右键条目标记屋外落点");
    label(t, x + 6., 240., (98. / width(t, 1.)).min(0.54), WHITE);
}

#[test]
fn airlift_public_site_cards_only_move_the_pin() {
    use crate::editor::{combat::survival::solo_on, ruins::Ruin};
    for ruin in [Ruin::Archipelago, Ruin::Delta, Ruin::Frost] {
        let mut g = Box::new(Game::for_map(solo_on(ruin)));
        let b = g.battle.as_mut().unwrap();
        b.begin_airlift();
        let route = b.flight().unwrap().clone();
        let original = bincode::serialize(&route).unwrap();
        let all = sites(b).unwrap();
        for (i, site) in all.iter().enumerate() {
            let p = row(i).point() + vec2(8., 8.);
            assert_eq!(site_at(b, p, atlas::FIELD), Some(site.pad));
            assert_eq!(
                site_at(b, badge(atlas::FIELD, &all, i), atlas::FIELD),
                Some(site.pad)
            );
            b.marks[0] = toggle(b.marks[0], site.pad);
            assert_eq!(b.marks[0], Some(site.pad));
            assert_eq!(bincode::serialize(b.flight().unwrap()).unwrap(), original);
            b.marks[0] = toggle(b.marks[0], site.pad);
            assert!(b.marks[0].is_none());
            let map = Rect::new(
                240. - site.pad.x * 1296. / b.board.size(),
                130. - site.pad.y * 1296. / b.board.size(),
                1296.,
                1296.,
            );
            assert_eq!(site_at(b, badge(map, &all, i), map), Some(site.pad));
            b.drops.clear();
            b.survival.as_mut().unwrap().posts.clear();
            assert_eq!(site_at(b, p, map), Some(site.pad));
        }
    }
}
