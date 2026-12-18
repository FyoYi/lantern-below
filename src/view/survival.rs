use super::*;
use crate::editor::board::center;
const ORIGIN: Vec2 = Vec2::new(222., 13.);
const SIDE: f32 = 244.;
const CONFIRM: Rect = Rect::new(22., 211., 174., 28.);
pub(super) fn confirm(p: Vec2) -> bool {
    CONFIRM.contains(p)
}
fn project(b: &Battle, k: usize) -> Vec2 {
    ORIGIN + center(b.spawn_points[k]) * SIDE / b.board.size()
}
pub(super) fn point(b: &Battle, p: Vec2) -> Option<SpawnChoice> {
    (0..b.spawn_points.len())
        .filter(|&i| project(b, i).distance(p) < 7.)
        .min_by(|&i, &j| {
            project(b, i)
                .distance(p)
                .total_cmp(&project(b, j).distance(p))
        })
        .map(SpawnChoice::Point)
}
pub(super) fn deploy(game: &Game, b: &Battle, p: Vec2, cache: &mut MinimapCache) {
    let round = b.survival.as_ref().unwrap();
    rect(0., 0., WIDTH, HEIGHT, color_u8!(5, 11, 19, 246));
    let panel = Rect::new(10., 12., 198., 246.);
    draw_vgrad_rect(panel, PANEL_TOP, PANEL_BOT);
    draw_hairline_rect(panel, BORDER_GOLD);
    draw_corner_ticks(panel, 5., GOLD);
    label_shadow("雾汀河谷", 22., 26., 1.45, IVORY);
    label_shadow("生存模式    /    个人单排", 23., 51., 0.82, GOLD);
    draw_accent_divider(22., 72., 174., BORDER_GOLD);
    label_shadow(
        &format!("部署倒计时    {:02} s", b.prep_timer.ceil()),
        23.,
        84.,
        1.05,
        AQUA,
    );
    label_shadow("选择线上空位，确认后仍可改选", 23., 114., 0.73, IVORY);
    label_shadow("全员确认开始，超时自动分配", 23., 129., 0.73, MUTED);
    label_shadow("空手出发，进屋搜集装备", 23., 150., 0.73, IVORY);
    label_shadow("留在安全区，活到最后", 23., 165., 0.73, IVORY);
    let (ready, total) = b.prep_ready_counts();
    label_shadow(
        &format!("已确认  {ready} / {total}       红色为占用"),
        23.,
        188.,
        0.7,
        GOLD,
    );
    let mine = b.human_selected_spawn();
    let msg = if b.human().is_none() {
        "观战席".into()
    } else if let Some(SpawnChoice::Point(i)) = mine {
        format!(
            "{}    {:02}",
            if b.is_human_prep_ready() {
                "已确认"
            } else {
                "确认出生点"
            },
            i + 1
        )
    } else {
        "请点击地图上的圆点".into()
    };
    draw_vgrad_rect(
        CONFIRM,
        if CONFIRM.contains(p) {
            BORDER_GOLD
        } else {
            PANEL_TOP
        },
        PANEL_BOT,
    );
    draw_hairline_rect(CONFIRM, AQUA);
    label_shadow(&msg, 109. - width(&msg, 0.9) * 0.5, 218., 0.9, AQUA);
    cache.draw_terrain(game, b, ORIGIN, SIDE, true);
    let [a, c] = round.line.map(|v| ORIGIN + v * SIDE / b.board.size());
    draw_line(a.x, a.y, c.x, c.y, 2., INK);
    draw_line(a.x, a.y, c.x, c.y, 1., GOLD);
    let hover = point(b, p);
    for i in 0..b.spawn_points.len() {
        let at = project(b, i);
        let k = Some(SpawnChoice::Point(i));
        let color = if mine == k {
            GOLD
        } else if b.selected_spawn.contains(&k) {
            CORAL
        } else {
            AQUA
        };
        if mine == k || hover == k {
            draw_circle_lines(at.x, at.y, 4.5, 1., IVORY);
        }
        draw_circle(at.x, at.y, 3.3, INK);
        draw_circle(at.x, at.y, 2.3, color);
    }
}
pub(super) fn circles(b: &Battle, map: Option<(Vec2, f32)>) {
    let Some(r) = &b.survival else { return };
    let z = r.zone(b.time);
    for (c, radius, color) in [(z.center, z.radius, AQUA), (z.target, z.next, GOLD)] {
        if let Some((origin, extent)) = map
            && radius * extent < 1.5 * b.board.size()
        {
            let marker = origin + c * extent / b.board.size();
            draw_circle(marker.x, marker.y, 1.5, color);
            continue;
        }
        let mut prev: Option<Vec2> = None;
        let segments = if map.is_some() { 180 } else { 512 };
        for i in 0..=segments {
            let pos =
                c + Vec2::from_angle(i as f32 * std::f32::consts::TAU / segments as f32) * radius;
            if map.is_some() && (pos.min_element() < 0. || pos.max_element() > b.board.size()) {
                prev = None;
                continue;
            }
            let v = map.map_or(pos, |(o, s)| o + pos * s / b.board.size());
            if let Some(a) = prev {
                draw_line(
                    a.x,
                    a.y,
                    v.x,
                    v.y,
                    if map.is_some() { 0.95 } else { 2. },
                    color,
                );
            }
            prev = Some(v);
        }
    }
}
pub(super) fn hud(b: &Battle, pos: Vec2, origin: Vec2) {
    let z = b.survival.as_ref().unwrap().zone(b.time);
    let outside = pos.distance(z.center) > z.radius;
    let (x, y) = (origin.x, origin.y);
    rect(
        x,
        y,
        100.,
        if outside { 44. } else { 30. },
        color_u8!(8, 13, 22, 211),
    );
    label_shadow(
        &format!("存活 {}    第 {} 圈", b.survivors(), z.stage),
        x + 4.,
        y + 3.,
        0.7,
        IVORY,
    );
    label_shadow(
        &format!(
            "{}  {:02} s",
            if z.moving {
                "缩圈中"
            } else {
                "下次缩圈"
            },
            z.seconds.ceil()
        ),
        x + 4.,
        y + 16.,
        0.72,
        AQUA,
    );
    if outside {
        let dir = (z.center - pos).normalize_or_zero();
        let a = origin + vec2(86., 31.);
        draw_triangle(
            a + dir * 7.,
            a - dir * 5. + dir.perp() * 4.,
            a - dir * 5. - dir.perp() * 4.,
            CORAL,
        );
        label_shadow(
            &format!("圈外  -{} HP/s", z.damage),
            x + 4.,
            y + 29.,
            0.72,
            CORAL,
        );
    }
}

#[test]
fn survival_click_targets() {
    let p = crate::profile::Profile::legacy();
    let g = Game::with_tuning(
        crate::editor::combat::survival::solo(),
        p.tuning,
        p.targets,
        p.weapons,
    );
    let b = g.battle.as_ref().unwrap();
    for i in 0..b.spawn_points.len() {
        assert_eq!(
            super::respawn_spawn_hit(b, project(b, i)),
            Some(SpawnChoice::Point(i))
        );
    }
    assert!(super::respawn_confirm_hit(b, vec2(100., 220.)));
}
