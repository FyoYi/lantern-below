use super::*;
use crate::editor::board::center;
const ORIGIN: Vec2 = Vec2::new(222., 13.);
pub(super) const SIDE: f32 = 244.;
pub(super) const DEBUG: Rect = Rect::new(28., 174., 176., 22.);
fn button(r: Rect, title: &str) {
    draw_vgrad_rect(r, PANEL_TOP, PANEL_BOT);
    draw_hairline_rect(r, GOLD);
    label_shadow(title, r.x + 6., r.y + 4., 0.76, GOLD);
}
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
pub(super) fn deploy(game: &Game, b: &Battle, p: Vec2, cache: &mut MinimapCache,lang:Language) {
    let round = b.survival.as_ref().unwrap();
    rect(0., 0., WIDTH, HEIGHT, color_u8!(5, 11, 19, 246));
    let panel = Rect::new(10., 12., 198., 246.);
    draw_vgrad_rect(panel, PANEL_TOP, PANEL_BOT);
    draw_hairline_rect(panel, BORDER_GOLD);
    draw_corner_ticks(panel, 5., GOLD);
    label_shadow(lang.text("Mist Valley","雾汀河谷"), 22., 26., 1.45, IVORY);
    label_shadow(lang.text("Survival  /  Solo","生存模式    /    个人单排"), 23., 51., 0.82, GOLD);
    draw_accent_divider(22., 72., 174., BORDER_GOLD);
    label_shadow(
        &format!("{}    {:02} s",lang.text("Drop in","部署倒计时"), b.prep_timer.ceil()),
        23.,
        84.,
        1.05,
        AQUA,
    );
    let (ready, total) = b.prep_ready_counts();
    let guards_n = crate::editor::combat::guards::total(&round.posts);
    label_shadow(
        &format!(
            "{} {ready}/{total}  ·  {} {guards_n}",
            lang.text("Ready", "已确认"),
            lang.text("Guards", "守卫")
        ),
        23.,
        154.,
        0.68,
        if guards_n > 0 { AQUA } else { GOLD },
    );
    label_shadow(
        if round.online_alive.is_none() {
            lang.text("Pick dot & confirm (auto-drop on timeout)", "点击圆点选点，超时自动随机落点")
        } else {
            lang.text("Choose a dot, confirm and wait", "点击落点，确认后等待其他玩家")
        },
        23.,
        171.,
        0.64,
        MUTED,
    );
    label_shadow(
        lang.text("Red = high loot & guards", "红点 = 高级物资与高危区域"),
        23.,
        188.,
        0.68,
        CORAL,
    );
    let mine = b.human_selected_spawn();
    let msg = if b.human().is_none() {
        lang.text("Spectator","观战席").into()
    } else if let Some(SpawnChoice::Point(i)) = mine {
        format!(
            "{}    {:02}",
            if b.is_human_prep_ready() {
                lang.text("Ready","已确认")
            } else {
                lang.text("Confirm","确认出生点")
            },
            i + 1
        )
    } else {
        lang.text("Pick a drop point","请点击地图上的圆点").into()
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

    let hover = point(b, p);
    for i in 0..b.spawn_points.len() {
        let at = project(b, i);
        let k = Some(SpawnChoice::Point(i));
        let color = if mine == k {
            GOLD
        } else if round.rich.contains(&center(b.spawn_points[i])) {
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
pub(super) fn compact(b: &Battle, pos: Vec2, c: Vec2) {
    let z = b.survival.as_ref().unwrap().zone(b.time);
    let outside = pos.distance(z.center) > z.radius;
    let tone = if z.moving { GOLD } else { AQUA };
    draw_circle(
        c.x,
        c.y,
        3.2,
        if outside {
            color_u8!(187, 38, 25, 255)
        } else {
            WELL_BG
        },
    );
    let point = |i: usize| Vec2::from_angle((i as f32 / 32. - 0.25) * std::f32::consts::TAU);
    for i in 0..32 {
        let a = point(i);
        let d = point(i + 1);
        let color = if (i as f32) < 32. * z.progress {
            tone
        } else {
            with_alpha(tone, 0.35)
        };
        draw_triangle(c + a * 2.35, c + a * 3.12, c + d * 3.12, color);
        draw_triangle(c + a * 2.35, c + d * 3.12, c + d * 2.35, color);
    }
    if outside {
        let d = (z.center - pos).normalize_or_zero();
        for sign in [-1., 1.] {
            draw_triangle(
                c + d * 2.2,
                c - d * 1.5 + d.perp() * sign * 1.55,
                c - d * 0.6,
                WHITE,
            );
        }
    } else if z.moving {
        for sign in [-1., 1.] {
            let d = Vec2::X * sign;
            draw_triangle(
                c + d * 0.2,
                c + d * 1.65 + Vec2::Y,
                c + d * 1.65 - Vec2::Y,
                tone,
            );
        }
    } else {
        for dx in [-1.2, 0.4] {
            draw_rectangle(c.x + dx, c.y - 1.22, 0.8, 2.44, tone);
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
        64.,
        if outside { 51. } else { 36. },
        color_u8!(8, 13, 22, 211),
    );
    label_shadow(
        &format!("存活 {}  第{}圈", b.survivors(), z.stage),
        x + 4.,
        y + 3.,
        0.62,
        IVORY,
    );
    label_shadow(
        &format!(
            "{} {:02}:{:02}",
            if z.moving { "收缩" } else { "等待" },
            z.seconds.ceil() as u32 / 60,
            z.seconds.ceil() as u32 % 60
        ),
        x + 4.,
        y + 16.,
        0.62,
        AQUA,
    );
    for i in 0..56 {
        let t = i as f32 / 56.;
        rect(
            x + 4. + i as f32,
            y + 29.,
            1.,
            3.,
            if t < z.progress {
                Color::new(0.2 + t * 0.6, 0.75, 1. - t * 0.5, 1.)
            } else {
                MUTED
            },
        );
    }
    let mark = x + 4. + 56. * (pos.distance(z.center) / z.radius.max(1.)).min(1.);
    rect(mark, y + 27., 2., 7., IVORY);
    if outside {
        draw_hairline_rect(
            Rect::new(x, y, 64., 51.),
            Color::new(1., 0.2, 0.12, 0.65 + 0.35 * (b.time * 7.).sin()),
        );
        let dir = (z.center - pos).normalize_or_zero();
        let a = origin + vec2(56., 42.);
        draw_triangle(
            a + dir * 7.,
            a - dir * 5. + dir.perp() * 4.,
            a - dir * 5. - dir.perp() * 4.,
            CORAL,
        );
        label_shadow(
            &format!(
                "{:.0} 格",
                (pos.distance(z.center) - z.radius) / crate::editor::board::TILE
            ),
            x + 4.,
            y + 36.,
            0.62,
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

// Share the same cardinal path search as live patrols. Rebuild only on edits or board changes.
fn route_lines(
    b: &Battle,
    k: usize,
    post: &crate::editor::combat::guards::Post,
    origin: Vec2,
    extent: f32,
    c: Color,
) {
    use crate::editor::combat::guards::Post;
    type Cached = (u64, Post, Vec<IVec2>);
    thread_local! {static CACHE:std::cell::RefCell<[Option<Cached>;20]>=std::cell::RefCell::new(std::array::from_fn(|_|None));}
    CACHE.with_borrow_mut(|cache| {
        let version = b.board_version as u64;
        let Some(slot) = cache.get_mut(k) else { return };
        if slot
            .as_ref()
            .is_none_or(|(v, p, _)| *v != version || p != post)
        {
            *slot = Some((version, post.clone(), post.preview(&b.board)));
        }
        for pair in slot.as_ref().unwrap().2.windows(2) {
            let [p, q] = [pair[0], pair[1]].map(|t| origin + center(t) * extent / b.board.size());
            draw_line(p.x, p.y, q.x, q.y, 1.3, c);
        }
    });
}

pub(super) fn debug_button(b: &Battle) {
    if let Some(r) = b.survival.as_ref().filter(|r| r.editable) {
        button(
            DEBUG,
            if r.debug_routes {
                "[开] 卫兵路线 · 橙点为当前位置"
            } else {
                "[关] 显示卫兵点位与巡逻路线"
            },
        );
    }
}
pub(super) fn routes(b: &Battle, origin: Vec2, extent: f32, live: bool) {
    let Some(r) = b
        .survival
        .as_ref()
        .filter(|r| r.editable && (!live || r.debug_routes))
    else {
        return;
    };
    let project = |p| origin + p * (extent / b.board.size());
    for (k, post) in r.posts.iter().enumerate() {
        let at = |i| project(center(post.tile(i)));
        let p = at(0);
        let c = if post.zone {CORAL}else{AQUA};
        if post.zone{for j in 0..post.points.len(){let a=at(j);let b=at((j+1)%post.points.len());draw_line(a.x,a.y,b.x,b.y,1.4,c);}}else{route_lines(b, k, post, origin, extent, c);}
        draw_circle(p.x, p.y, 2.6, INK);
        draw_circle(p.x, p.y, 1.7, if live { c } else { IVORY });
    }
    if live {
        let positions = if r.online_alive.is_some() {
            r.guard_positions.clone()
        } else {
            b.patrol_positions()
        };
        for q in positions {
            let p = project(Vec2::from_array(q));
            draw_circle(p.x, p.y, 2.6, INK);
            draw_circle(p.x, p.y, 1.7, color_u8!(255, 138, 48, 255));
        }
    }
}

pub(super) fn warning_hud(b: &Battle, view: MapView, time: f32) {
    let Some(me) = b.human() else { return };
    let mut stack = [0; 16];
    for (_, sector, percent) in b.local_warnings() {
        let dir = Vec2::from_angle(sector as f32 * std::f32::consts::TAU / 16.);
        let d = (view.screen_at(me.pos + dir * 100.) - view.screen_at(me.pos)).normalize_or_zero();
        let lane = &mut stack[sector as usize];
        let extent = 1. / (d.abs() / vec2(214., 102.)).max_element().max(0.001);
        let p = vec2(240., 135.) + d * (extent - (*lane as f32 * 23.).min(69.));
        *lane += 1;
        warning(p, percent, time);
        let tip = p + d * 17.;
        draw_triangle(
            tip,
            tip - d * 6. + d.perp() * 4.,
            tip - d * 6. - d.perp() * 4.,
            IVORY,
        );
    }
}
pub(super) fn warning(p: Vec2, percent: u8, time: f32) {
    let c = match percent {
        0..=33 => GOLD,
        34..=66 => color_u8!(255, 135, 32, 255),
        _ => CORAL,
    };
    let pulse = (time * if percent > 66 { 26. } else { 10. }).sin();
    draw_circle(p.x, p.y, 9. + pulse, INK);
    draw_circle_lines(p.x, p.y, 9. + pulse, 1.5, c);
    rect(p.x - 1.5, p.y - 6., 3., 7., c);
    rect(p.x - 1.5, p.y + 3., 3., 3., c);
    rect(p.x - 12., p.y + 10., 24., 4., INK);
    rect(p.x - 11., p.y + 11., 22. * percent as f32 / 100., 2., c);
}
