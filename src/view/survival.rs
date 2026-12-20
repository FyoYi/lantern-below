use super::*;
use crate::editor::board::center;
const ORIGIN: Vec2 = Vec2::new(222., 13.);
pub(super) const SIDE: f32 = 244.;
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
    if round.edit.is_some() {
        cache.draw_terrain(game, b, ORIGIN, SIDE, true);
        draw_posts(b);
        return;
    }
    if round.editable {
        label_shadow("[G] 编辑卫兵部署", 23., 101., 0.72, GOLD);
    }
    label_shadow("全图盲选，同区错位降落", 23., 114., 0.73, IVORY);
    label_shadow("全员确认开始，超时自动分配", 23., 129., 0.73, MUTED);
    label_shadow("空手出发，进屋搜集装备", 23., 150., 0.73, IVORY);
    label_shadow("留在安全区，活到最后", 23., 165., 0.73, IVORY);
    let (ready, total) = b.prep_ready_counts();
    label_shadow(
        &format!("已确认  {ready} / {total}       红色为富区"),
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

fn draw_posts(b: &Battle) {
    let r = b.survival.as_ref().unwrap();
    for (j, line) in [
        "左键选择 / 移动圆心   N 新增",
        "右键追加航点   L 闭合/往返",
        "Shift 左键调航点   Z 撤销",
        "滚轮改半径   Delete 删除",
        "R 重抽   X 清空   D 默认",
        "F5 保存预设    F9 读取",
        "G 返回出生选择",
    ]
    .iter()
    .enumerate()
    {
        label_shadow(line, 22., 111. + j as f32 * 15., 0.72, IVORY);
    }
    label_shadow(
        &format!("卫兵  {}/16", r.posts.len()),
        22.,
        222.,
        0.86,
        AQUA,
    );
    let ink = Color::from_hex(0x11202a);
    let mut used = Vec::new();
    let mut tags = Vec::new();
    for (k, post) in r.posts.iter().enumerate() {
        let route = post.points.len() > 1;
        let c = if Some(k) == r.edit {
            GOLD
        } else if route {
            AQUA
        } else {
            CORAL
        };
        let at = |i| ORIGIN + center(post.tile(i)) * SIDE / b.board.size();
        let start = at(0);
        let radius = post.radius as f32 * SIDE / b.board.side() as f32;
        used.push(Rect::new(
            start.x - radius,
            start.y - radius,
            2. * radius,
            2. * radius,
        ));
        draw_circle_lines(start.x, start.y, radius, 1.9, ink);
        draw_circle_lines(start.x, start.y, radius, 0.95, c);
        for i in 0..post.points.len() {
            let p = at(i);
            if i > 0 || (post.cycle && route) {
                let q = at(if i == 0 { post.points.len() - 1 } else { i - 1 });
                if p != q {
                    draw_line(p.x, p.y, q.x, q.y, 2.8, ink);
                    draw_line(p.x, p.y, q.x, q.y, 1.35, c);
                    let steps = (p.distance(q) / 3.).ceil() as usize;
                    for j in 1..steps {
                        let t = p.lerp(q, j as f32 / steps as f32);
                        used.push(Rect::new(t.x - 1.5, t.y - 1.5, 3., 3.));
                    }
                }
            }
        }
        for i in 0..post.points.len() {
            let p = at(i);
            draw_circle(p.x, p.y, 3., ink);
            draw_circle(p.x, p.y, if i == 0 { 2.2 } else { 1.55 }, c);
            used.push(Rect::new(p.x - 3., p.y - 3., 6., 6.));
            if route {
                tags.push((p, (i + 1).to_string(), c, 0.72, 7.));
            }
        }
    }
    for (x, y, name) in crate::editor::delta::TOWNS {
        tags.push((
            ORIGIN + vec2(x as f32, y as f32) * SIDE / 384.,
            name.into(),
            IVORY,
            0.68,
            17.,
        ));
    }
    // Reserve the actual markers and route strokes first. Only labels move.
    for (p, text, c, scale, d) in tags {
        let w = width(&text, scale).ceil() + 4.;
        let h = crate::pixel_text::height(&text, scale).ceil() + 2.;
        let mut best = None;
        'search: for offset in [d, d + 6., d + 12., d + 19., d + 27.] {
            for x in [0., 0.78, -0.78, 1.5, -1.5] {
                for y in [-1., 1.] {
                    let t = Rect::new(
                        (p.x + x * offset - w / 2.)
                            .round()
                            .clamp(ORIGIN.x, ORIGIN.x + SIDE - w),
                        (p.y + y * offset - h / 2.)
                            .round()
                            .clamp(ORIGIN.y, ORIGIN.y + SIDE - h),
                        w,
                        h,
                    );
                    let count = used.iter().filter(|u| t.overlaps(u)).count();
                    if best.is_none_or(|(n, _)| count < n) {
                        best = Some((count, t));
                    }
                    if count == 0 {
                        break 'search;
                    }
                }
            }
        }
        let (_, t) = best.unwrap();
        used.push(t);
        draw_rectangle(t.x, t.y, t.w, t.h, ink);
        label(&text, t.x + 2., t.y + 1., scale, c);
    }
}

pub fn toggle_editor(b: &mut Battle) -> bool {
    let Some(r) = b.survival.as_mut() else {
        return false;
    };
    if !r.editable || b.prep_timer <= 0. {
        return false;
    }
    if r.edit.take().is_none() {
        r.edit = Some(0);
        r.revision += 1;
        b.prep_timer = b.prep_timer.max(120.);
    }
    true
}
pub fn edit(b: &mut Battle, p: Vec2) -> bool {
    edit_frame(
        b,
        p,
        is_key_pressed,
        is_mouse_button_pressed,
        is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift),
        mouse_wheel().1,
        None,
    )
}

fn edit_frame(
    b: &mut Battle,
    p: Vec2,
    pressed: impl Fn(KeyCode) -> bool,
    clicked: impl Fn(MouseButton) -> bool,
    adjust: bool,
    wheel: f32,
    preset: Option<&std::path::Path>,
) -> bool {
    use crate::editor::combat::guards::{self, Post};
    let Some(r) = b.survival.as_mut() else {
        return false;
    };
    if !r.editable || b.prep_timer <= 0. {
        return false;
    }
    if pressed(KeyCode::G) {
        return toggle_editor(b);
    }
    let Some(mut k) = r.edit else { return false };
    let old = r.posts.clone();
    let file = || {
        preset.map(std::path::Path::to_owned).unwrap_or_else(|| {
            std::env::var_os("APPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("lantern-guards.json")
        })
    };
    if pressed(KeyCode::F5)
        && let Ok(data) = serde_json::to_vec(&r.posts)
    {
        let _ = std::fs::write(file(), data);
    }
    if pressed(KeyCode::F9)
        && let Ok(data) = std::fs::read(file())
        && let Ok(posts) = serde_json::from_slice::<Vec<Post>>(&data)
    {
        r.posts = posts;
    }
    if pressed(KeyCode::X) {
        r.posts.clear();
    }
    if pressed(KeyCode::R) || pressed(KeyCode::D) {
        r.posts = guards::defaults(
            &b.board,
            if pressed(KeyCode::D) {
                r.seed
            } else {
                crate::editor::combat::survival::seed()
            },
        );
    }
    if pressed(KeyCode::Delete) && k < r.posts.len() {
        r.posts.remove(k);
    }
    let t = ((p - ORIGIN) * b.board.side() as f32 / SIDE)
        .floor()
        .as_ivec2();
    if b.board.in_bounds(t)
        && let Some(pt) = guards::snap(&b.board, t)
    {
        if pressed(KeyCode::N) && r.posts.len() < 16 {
            k = r.posts.len();
            r.posts.push(Post {
                points: vec![pt],
                radius: 10,
                cycle: false,
            });
        } else if clicked(MouseButton::Left) && adjust {
            if let Some(post) = r.posts.get_mut(k)
                && let Some(i) =
                    (1..post.points.len()).min_by_key(|&i| (post.tile(i) - t).length_squared())
            {
                post.points[i] = pt;
            }
        } else if clicked(MouseButton::Left) {
            if let Some(i) = r
                .posts
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.points.is_empty() && (s.tile(0) - t).length_squared() < 49)
                .min_by_key(|(_, s)| (s.tile(0) - t).length_squared())
                .map(|(i, _)| i)
            {
                k = i;
            } else if let Some(post) = r.posts.get_mut(k)
                && !post.points.is_empty()
            {
                post.points[0] = pt;
            }
        } else if clicked(MouseButton::Right)
            && let Some(post) = r.posts.get_mut(k)
        {
            post.points.push(pt);
        }
    }
    if let Some(post) = r.posts.get_mut(k) {
        if pressed(KeyCode::Z) && post.points.len() > 1 {
            post.points.pop();
        }
        if pressed(KeyCode::L) {
            post.cycle = !post.cycle;
        }

        post.radius = (post.radius as i32
            + if wheel > 0. {
                1
            } else if wheel < 0. {
                -1
            } else {
                0
            })
        .clamp(3, 18) as u8;
    }
    if old != r.posts {
        if r.posts.len() <= 16 && r.posts.iter().all(|p| p.valid(&b.board)) {
            r.revision += 1;
        } else {
            r.posts = old;
        }
    }
    r.edit = Some(k.min(r.posts.len().saturating_sub(1)));
    true
}

#[cfg(test)]
pub(crate) fn exercise_editor(
    seed: u64,
    empty: bool,
) -> (u32, Vec<crate::editor::combat::guards::Post>) {
    use crate::editor::combat::guards::{FIRST, Post};
    use KeyCode::*;
    let Map::Skirmish(mut setup) = crate::editor::combat::survival::solo() else {
        unreachable!()
    };
    setup.seed = seed;
    let mut game = Game::for_map(Map::Skirmish(setup));
    let b = game.battle.as_mut().unwrap();
    let path = std::env::temp_dir().join(format!(
        "lantern-{}-{}.json",
        std::process::id(),
        crate::editor::combat::survival::seed()
    ));
    let defaults = b.survival.as_ref().unwrap().posts.clone();
    let frame = |b: &mut Battle,
                 key: Option<KeyCode>,
                 button: Option<MouseButton>,
                 shift: bool,
                 wheel: f32,
                 x: i32,
                 y: i32| {
        let p = ORIGIN + center(ivec2(x, y)) * SIDE / b.board.size();
        edit_frame(
            b,
            p,
            |k| Some(k) == key,
            |m| Some(m) == button,
            shift,
            wheel,
            Some(&path),
        )
    };
    let key = |b: &mut Battle, k| assert!(frame(b, Some(k), None, false, 0., 12, 12));
    b.survival.as_mut().unwrap().editable = false;
    assert!(!frame(b, Some(G), None, false, 0., 12, 12));
    b.survival.as_mut().unwrap().editable = true;
    key(b, G);
    assert_eq!(b.prep_timer, 120.);
    key(b, R);
    assert_ne!(b.survival.as_ref().unwrap().posts, defaults);
    key(b, D);
    assert_eq!(b.survival.as_ref().unwrap().posts, defaults);
    key(b, X);
    key(b, N);
    frame(b, None, Some(MouseButton::Left), false, 0., 21, 12);
    frame(b, None, None, false, 1., 21, 12);
    frame(b, None, None, false, -1., 21, 12);
    frame(b, None, None, false, -1., 21, 12);
    frame(b, Some(N), None, false, 0., 38, 12);
    frame(b, Some(N), None, false, 0., 50, 12);
    key(b, Delete);
    frame(b, None, Some(MouseButton::Left), false, 0., 38, 12);
    for (x, y) in [(43, 12), (43, 17), (44, 18)] {
        frame(b, None, Some(MouseButton::Right), false, 0., x, y);
    }
    key(b, Z);
    frame(b, None, Some(MouseButton::Left), true, 0., 45, 12);
    key(b, L);
    assert!(b.survival.as_ref().unwrap().posts[1].cycle);
    key(b, L);
    assert!(!b.survival.as_ref().unwrap().posts[1].cycle);
    key(b, L);
    let expected = vec![
        Post {
            points: vec![[21, 12]],
            radius: 9,
            cycle: false,
        },
        Post {
            points: vec![[38, 12], [45, 12], [43, 17]],
            radius: 10,
            cycle: true,
        },
    ];
    assert_eq!(b.survival.as_ref().unwrap().posts, expected);
    key(b, F5);
    key(b, X);
    assert!(b.survival.as_ref().unwrap().posts.is_empty());
    key(b, F9);
    assert_eq!(b.survival.as_ref().unwrap().posts, expected);
    std::fs::remove_file(&path).unwrap();
    if empty {
        key(b, X);
    }
    key(b, G);
    let r = b.survival.as_ref().unwrap();
    assert_eq!(r.edit, None);
    let (revision, posts) = (r.revision, r.posts.clone());
    assert!(b.set_human_spawn_choice(SpawnChoice::Point(1)));
    assert!(b.request_human_respawn());
    b.update_step(None, 1. / 60., true);
    assert_eq!(b.prep_timer, 0.);
    assert!(!frame(b, Some(G), None, false, 0., 12, 12));
    let live: Vec<_> = b.fighters[FIRST..]
        .iter()
        .flatten()
        .filter(|f| f.alive())
        .collect();
    assert_eq!(live.len(), posts.len());
    for (f, p) in live.iter().zip(&posts) {
        assert_eq!(f.pos, center(p.tile(0)));
    }
    println!(
        "editor keys, buttons, wheel, preset, ready: seed={seed} revision={revision} deployed={posts:?}"
    );
    (revision, posts)
}

#[test]
fn guard_editor_input() {
    for clear in [false, true] {
        exercise_editor(137, clear);
    }
}
