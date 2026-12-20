use super::*;
use crate::editor::board::center;
const ORIGIN: Vec2 = Vec2::new(222., 13.);
pub(super) const SIDE: f32 = 244.;
const EDIT: Rect = Rect::new(22., 102., 174., 22.);
const PREVIEW: Rect = Rect::new(22., 129., 174., 20.);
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
        button(EDIT, "[G] 返回落点选择");
        draw_posts(b);
        return;
    }
    if round.editable {
        button(EDIT, "[G] 编辑卫兵部署与巡逻路线");
        button(
            PREVIEW,
            if round.preview {
                "[开] 卫兵防区与路线"
            } else {
                "[关] 卫兵防区与路线"
            },
        );
        label_shadow(
            "橙圈 驻守    青线 巡逻    白点 卫兵",
            23.,
            155.,
            0.66,
            IVORY,
        );
    } else {
        label_shadow("空手出发，进屋搜集装备", 23., 123., 0.75, IVORY);
    }
    label_shadow(
        if round.online_alive.is_none() {
            "点击圆点选择落点，确认后出发"
        } else {
            "点击落点，确认后等待其他玩家"
        },
        23.,
        171.,
        0.68,
        MUTED,
    );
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

    if round.editable && round.preview {
        routes(b, ORIGIN, SIDE, false);
    }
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
fn valley_guard_buttons() {
    let mut g = Game::for_map(crate::editor::combat::survival::solo());
    let b = g.battle.as_mut().unwrap();
    let click = |b: &mut Battle, button: Rect| {
        edit_frame(
            b,
            button.center(),
            |_| false,
            |m| m == MouseButton::Left,
            false,
            0.,
            None,
        )
    };
    assert!(b.survival.as_ref().unwrap().preview && !b.survival.as_ref().unwrap().debug_routes);
    assert!(click(b, PREVIEW));
    assert!(!b.survival.as_ref().unwrap().preview);
    assert!(click(b, EDIT) && b.survival.as_ref().unwrap().edit.is_some());
    assert!(click(b, EDIT) && b.survival.as_ref().unwrap().edit.is_none());
    b.survival.as_mut().unwrap().editable = false;
    assert!(!click(b, EDIT) && !click(b, PREVIEW));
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
    thread_local! {static CACHE:std::cell::RefCell<[Option<Cached>;16]>=std::cell::RefCell::new(std::array::from_fn(|_|None));}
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

fn draw_posts(b: &Battle) {
    let r = b.survival.as_ref().unwrap();
    for (j, line) in [
        "空白拖圈 · 拖圆心或边缘调整",
        "右键添航点 · 拖点移动 · L 闭合",
        "Ins 插点 · U 删点 · Z 撤销",
        "+ / - 人数 · Delete 删除 · X 清空",
        "F2 命名 F5 存 F8 选 F9 读",
        &format!(
            "{} {}",
            if r.naming {
                "输入后回车"
            } else {
                "预设"
            },
            if r.preset.is_empty() {
                "默认"
            } else {
                &r.preset
            }
        ),
        &r.notice,
    ]
    .iter()
    .enumerate()
    {
        label_shadow(line, 22., 128. + j as f32 * 14., 0.72, IVORY);
    }
    label_shadow(
        &format!(
            "卫兵 {}/16   选中 {} 人",
            crate::editor::combat::guards::total(&r.posts),
            r.edit.and_then(|i| r.posts.get(i)).map_or(0, |p| p.count)
        ),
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
        route_lines(b, k, post, ORIGIN, SIDE, c);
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
    use crate::editor::combat::guards::{self, Post};
    if let Some(r) = b
        .survival
        .as_mut()
        .filter(|r| r.editable && b.prep_timer > 0.)
        && let Some(mut k) = r.edit
    {
        if is_key_pressed(KeyCode::F2) {
            r.naming = true;
            r.preset.clear();
            while get_char_pressed().is_some() {}
            return true;
        }
        if r.naming {
            while let Some(c) = get_char_pressed() {
                if c.is_alphanumeric() && r.preset.chars().count() < 14 {
                    r.preset.push(c);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                r.preset.pop();
            }
            if is_key_pressed(KeyCode::Enter) {
                r.naming = false;
            }
            return true;
        }
        let t = ((p - ORIGIN) * b.board.side() as f32 / SIDE)
            .floor()
            .as_ivec2();
        if !is_mouse_button_down(MouseButton::Left) {
            r.drag = None;
        }
        if b.board.in_bounds(t)
            && (is_mouse_button_down(MouseButton::Left)
                || is_key_pressed(KeyCode::Insert)
                || is_key_pressed(KeyCode::U))
        {
            let old = r.posts.clone();
            if is_mouse_button_pressed(MouseButton::Left) {
                let hit = r
                    .posts
                    .iter()
                    .enumerate()
                    .flat_map(|(j, q)| {
                        (0..q.points.len()).map(move |i| (j, i, (q.tile(i) - t).length_squared()))
                    })
                    .min_by_key(|x| x.2);
                if let Some((j, i, 0..=4)) = hit {
                    k = j;
                    r.drag = Some(i);
                } else if r.posts.get(k).is_some_and(|q| {
                    ((q.tile(0) - t).as_vec2().length() - q.radius as f32).abs() < 3.
                }) {
                    r.drag = Some(99);
                } else if guards::total(&r.posts) < 16 {
                    k = r.posts.len();
                    r.posts.push(Post {
                        count: 1,
                        points: vec![[t.x as u16, t.y as u16]],
                        radius: 3,
                        cycle: false,
                    });
                    r.drag = Some(99);
                } else {
                    r.notice = "已达 16 人上限".into();
                }
            }
            if let Some(q) = r.posts.get_mut(k) {
                let near = (0..q.points.len())
                    .min_by_key(|&i| (q.tile(i) - t).length_squared())
                    .unwrap();
                if is_key_pressed(KeyCode::U) && q.points.len() > 1 {
                    q.points.remove(near);
                } else if is_key_pressed(KeyCode::Insert) {
                    q.points.insert(near + 1, [t.x as u16, t.y as u16]);
                } else if let Some(i) = r.drag {
                    if i == 99 {
                        q.radius = (q.tile(0) - t).as_vec2().length().round().clamp(3., 18.) as u8;
                    } else if !is_mouse_button_pressed(MouseButton::Left) && i < q.points.len() {
                        q.points[i] = [t.x as u16, t.y as u16];
                    }
                }
            }
            if old != r.posts {
                if r.posts.iter().all(|q| q.valid(&b.board)) {
                    r.revision += 1;
                    r.notice.clear();
                } else {
                    r.posts = old;
                    r.notice = "不可达或航点超限".into();
                }
            }
            r.edit = Some(k.min(r.posts.len().saturating_sub(1)));
            return true;
        }
    }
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
    if clicked(MouseButton::Left) && PREVIEW.contains(p) && r.edit.is_none() {
        r.preview = !r.preview;
        return true;
    }
    if pressed(KeyCode::G) || clicked(MouseButton::Left) && EDIT.contains(p) {
        return toggle_editor(b);
    }
    let Some(mut k) = r.edit else { return false };
    let old = r.posts.clone();
    if pressed(KeyCode::F8) {
        let dir = std::env::var_os("APPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let mut names = vec![String::new()];
        if let Ok(files) = std::fs::read_dir(dir) {
            for e in files.flatten() {
                let f = e.file_name();
                if let Some(n) = f
                    .to_str()
                    .and_then(|v| v.strip_prefix("lantern-guards-"))
                    .and_then(|v| v.strip_suffix(".json"))
                    && n.chars().all(char::is_alphanumeric)
                    && n.chars().count() <= 14
                {
                    names.push(n.to_owned());
                }
            }
        }
        names.sort();
        r.preset = names
            .iter()
            .find(|n| *n > &r.preset)
            .cloned()
            .unwrap_or_default();
        r.notice = "F9 载入所选预设".into();
    }
    let name = r.preset.clone();
    let file = || {
        preset.map(std::path::Path::to_owned).unwrap_or_else(|| {
            std::env::var_os("APPDATA")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join(if name.is_empty() {
                    "lantern-guards.json".into()
                } else {
                    format!("lantern-guards-{name}.json")
                })
        })
    };
    if pressed(KeyCode::F5)
        && let Ok(data) = serde_json::to_vec(&r.posts)
    {
        r.notice = if std::fs::write(file(), data).is_ok() {
            "已保存"
        } else {
            "保存失败"
        }
        .into();
    }
    if pressed(KeyCode::F9) {
        if let Ok(data) = std::fs::read(file())
            && let Ok(posts) = serde_json::from_slice::<Vec<Post>>(&data)
        {
            r.posts = posts;
            r.notice = "已读取".into();
        } else {
            r.notice = "未找到有效预设".into();
        }
    }
    if let Some(post) = r.posts.get_mut(k) {
        if pressed(KeyCode::Equal) || pressed(KeyCode::KpAdd) {
            post.count += 1;
        }
        if pressed(KeyCode::Minus) || pressed(KeyCode::KpSubtract) {
            post.count = post.count.saturating_sub(1).max(1);
        }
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
                count: 1,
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
        if guards::total(&r.posts) <= 16
            && r.posts.len() <= 16
            && r.posts.iter().all(|p| p.valid(&b.board))
        {
            r.revision += 1;
        } else {
            r.notice = "不可达或超过部署上限".into();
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
            count: 1,
            points: vec![[21, 12]],
            radius: 9,
            cycle: false,
        },
        Post {
            count: 1,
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

pub(super) fn debug_button(b: &Battle) {
    if let Some(r) = b.survival.as_ref().filter(|r| r.editable) {
        button(
            DEBUG,
            if r.debug_routes {
                "[开] 卫兵路线 · 白点为当前位置"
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
        let c = if post.points.len() > 1 { AQUA } else { CORAL };
        let radius = post.radius as f32 * extent / b.board.side() as f32;
        for (width, col) in [(2., INK), (1., c)] {
            draw_circle_lines(p.x, p.y, radius, width, col);
        }
        route_lines(b, k, post, origin, extent, c);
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
            draw_circle(p.x, p.y, 2.8, INK);
            draw_circle(p.x, p.y, 1.8, WHITE);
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
