use super::*;
use crate::editor::board::center;
const ORIGIN: Vec2 = Vec2::new(222., 13.);
pub(super) const SIDE: f32 = 244.;
pub(super) const DEBUG: Rect = Rect::new(204., 6., 66., 13.);
fn toggle_button(r: Rect, title: &str, active: bool) {
    let (fill, border, text_col, sq_col) = if active {
        (SURFACE_2, ACCENT_GOLD, ACCENT_GOLD, ACCENT_GOLD)
    } else {
        (SURFACE_0, BORDER_SUBTLE, TEXT_SECONDARY, TEXT_MUTED)
    };
    draw_flat_panel(r, fill, border);
    let sq = Rect::new((r.x + 6.).round(), (r.y + (r.h - 5.) * 0.5).round(), 5., 5.);
    if active {
        draw_rectangle(sq.x, sq.y, sq.w, sq.h, sq_col);
    } else {
        draw_hairline_rect(sq, sq_col);
    }
    let tx = (sq.right() + 5.).round();
    let max_w = (r.right() - tx - 5.).max(12.);
    let sc = (max_w / width(title, 1.).max(1.)).min(0.68);
    let th = crate::pixel_text::height(title, sc);
    label(
        title,
        tx,
        (r.y + (r.h - th) * 0.5).round(),
        sc,
        text_col,
    );
}
const CONFIRM: Rect = Rect::new(22., 211., 174., 28.);
pub(super) fn confirm_double(b: &Battle, p: Vec2) -> bool {
    if b.human_selected_spawn().is_none() {
        return false;
    }
    if CONFIRM.contains(p) {
        return true;
    }
    #[cfg(not(test))]
    {
        thread_local! {
            static LAST_DOT: std::cell::Cell<Option<(usize, f64)>> = const { std::cell::Cell::new(None) };
        }
        if let Some(SpawnChoice::Point(i)) = point(b, p) {
            let now = get_time();
            if let Some((prev_i, prev_t)) = LAST_DOT.get()
                && prev_i == i
                && (now - prev_t) >= 0.0
                && (now - prev_t) <= 0.34
            {
                LAST_DOT.set(None);
                return true;
            }
            LAST_DOT.set(Some((i, now)));
        } else {
            LAST_DOT.set(None);
        }
    }
    #[cfg(test)]
    let _ = b;
    false
}
fn sector_name(b: &Battle, tile: IVec2, lang: Language) -> &'static str {
    if let Some(s @ (crate::editor::delta::Survey::Archipelago|crate::editor::delta::Survey::Frost)) = b.board.survey() {
        let (i, (_, _, name)) = s
            .towns()
            .into_iter()
            .enumerate()
            .min_by_key(|(_, (x, y, _))| (tile - ivec2(*x, *y)).length_squared())
            .unwrap();
        return lang.text(if s==crate::editor::delta::Survey::Frost{FROST_NAMES[i]}else{ISLAND_NAMES[i]}, name);
    }
    let side = b.board.side() as i32;
    let cx = side / 2;
    let cy = side / 2;
    let dx = tile.x - cx;
    let dy = tile.y - cy;
    if dx.abs() < side / 8 && dy.abs() < side / 8 {
        lang.text("Central Crossing", "中心河桥")
    } else if dy < -(side / 6) {
        if dx < -(side / 8) {
            lang.text("NW Snow Ridge", "西北雪岭")
        } else if dx > side / 8 {
            lang.text("NE Snowfield", "东北雪原")
        } else {
            lang.text("North Snow Pass", "北境雪山口")
        }
    } else if dy > side / 6 {
        if dx < -(side / 8) {
            lang.text("SW Pine Woods", "西南松林")
        } else if dx > side / 8 {
            lang.text("SE Outpost", "东南哨站")
        } else {
            lang.text("South Valley", "南谷腹地")
        }
    } else if dx < 0 {
        lang.text("West Riverbank", "西岸村落")
    } else {
        lang.text("East Riverbank", "东岸高地")
    }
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
    rect(0., 0., WIDTH, HEIGHT, color_u8!(10, 14, 20, 240));
    let panel = Rect::new(10., 12., 198., 246.);
    draw_flat_panel(panel, SURFACE_1, BORDER_SUBTLE);
    let title=survey_title(b,lang);
    label(title,22.,26.,1.45f32.min(174./width(title,1.)),TEXT_PRIMARY);
    let mode_sub = match b.rules.team_preset {
        crate::editor::combat::TeamPreset::Solo => {
            lang.text("Survival  /  Solo", "生存模式  /  个人单排")
        }
        crate::editor::combat::TeamPreset::Duo => {
            lang.text("Survival  /  Duo", "生存模式  /  双人双排")
        }
        crate::editor::combat::TeamPreset::Squad => {
            lang.text("Survival  /  Squad", "生存模式  /  四人四排")
        }
        crate::editor::combat::TeamPreset::Custom => {
            lang.text("Survival  /  Custom", "生存模式  /  自定义阵营")
        }
    };
    label(mode_sub, 23., 51., 0.78, ACCENT_GOLD);
    rect(22., 69., 174., 1., BORDER_SUBTLE);
    let countdown_col = if b.prep_timer <= 5.0 { SEMANTIC_DANGER } else { ACCENT_GOLD };
    label(
        &format!("{}  {:02}s",lang.text("Drop in","部署倒计时"), b.prep_timer.ceil()),
        23.,
        82.,
        1.0,
        countdown_col,
    );
    let mine = b.human_selected_spawn();
    let hover_dot = point(b, p);
    let intel_choice = match hover_dot.or(mine) {
        Some(SpawnChoice::Point(i)) if i < b.spawn_points.len() => Some(i),
        _ => None,
    };
    // Flat Drop Intel Card filling mid-left zone (y = 102..148)
    let intel_card = Rect::new(22., 102., 174., 44.);
    draw_flat_panel(intel_card, SURFACE_0, BORDER_SUBTLE);
    if let Some(i) = intel_choice {
        let tile = b.spawn_points[i];
        let world_pos = center(tile);
        let is_rich = round.rich.contains(&world_pos);
        draw_rectangle(
            intel_card.x + 1.,
            intel_card.y + 1.,
            2.,
            intel_card.h - 2.,
            if is_rich { SEMANTIC_DANGER } else { ACCENT_GOLD },
        );
        let head = format!("#{:02}  {}", i + 1, sector_name(b, tile, lang));
        let hsc = ((intel_card.w - 14.) / width(&head, 1.).max(1.)).min(0.76);
        label(&head, intel_card.x + 7., intel_card.y + 5., hsc, TEXT_PRIMARY);
        let risk_txt = if is_rich {
            lang.text("HIGH RISK · High-tier loot & guards", "高危红区 · 高级物资与守卫")
        } else {
            lang.text("STANDARD · Safer early drop", "常规落点 · 较安全")
        };
        let rsc = ((intel_card.w - 14.) / width(risk_txt, 1.).max(1.)).min(0.60);
        label(
            risk_txt,
            intel_card.x + 7.,
            intel_card.y + 19.,
            rsc,
            if is_rich { SEMANTIC_DANGER } else { SEMANTIC_OK },
        );
        let tip = lang.text("Double-click dot or Enter/Space", "双击圆点或按 Enter/Space 确认");
        let tsc = ((intel_card.w - 14.) / width(tip, 1.).max(1.)).min(0.56);
        label(tip, intel_card.x + 7., intel_card.y + 32., tsc, TEXT_MUTED);
    } else {
        let empty = lang.text("Hover or click a drop dot", "悬停或点击右侧圆点查看区域");
        let esc = ((intel_card.w - 14.) / width(empty, 1.).max(1.)).min(0.64);
        label(empty, intel_card.x + 7., intel_card.y + 10., esc, TEXT_SECONDARY);
        let tip = lang.text("Double-click dot or Enter/Space", "双击圆点或按 Enter/Space 确认");
        let tsc = ((intel_card.w - 14.) / width(tip, 1.).max(1.)).min(0.56);
        label(tip, intel_card.x + 7., intel_card.y + 26., tsc, TEXT_MUTED);
    }
    let (ready, total) = b.prep_ready_counts();
    let plan_guards = crate::editor::combat::guards::total(&round.posts);
    let guards_n = if b.board.survey()!=Some(crate::editor::delta::Survey::Delta) {crate::editor::delta::Survey::Archipelago.towns().len()}else if plan_guards > 0 {
        plan_guards
    } else {
        crate::editor::combat::guards::total(&crate::profile::local())
    };
    label(
        &format!(
            "{} {ready}/{total}  ·  {} {guards_n}",
            lang.text("Ready", "已确认"),
            lang.text("Guards", "守卫")
        ),
        23.,
        153.,
        0.66,
        TEXT_SECONDARY,
    );
    label(
        if round.online_alive.is_none() {
            lang.text("Pick dot & confirm (auto-drop on timeout)", "点击圆点选点，超时自动随机落点")
        } else {
            lang.text("Choose a dot, confirm and wait", "点击落点，确认后等待其他玩家")
        },
        23.,
        170.,
        0.62,
        TEXT_MUTED,
    );
    label(
        lang.text("Red = high loot & guards", "红点 = 高级物资与高危区域"),
        23.,
        186.,
        0.64,
        SEMANTIC_DANGER,
    );
    let is_spectator = b.human().is_none();
    let has_pick = matches!(mine, Some(SpawnChoice::Point(_)));
    let is_ready = b.is_human_prep_ready();
    let msg = if is_spectator {
        lang.text("Spectator","观战席").into()
    } else if let Some(SpawnChoice::Point(i)) = mine {
        format!(
            "{}  {:02}",
            if is_ready {
                lang.text("Ready","已确认")
            } else {
                lang.text("Confirm","确认出生点")
            },
            i + 1
        )
    } else {
        lang.text("Pick a drop point","请点击地图上的圆点").into()
    };
    let enabled = !is_spectator && has_pick;
    let hover = enabled && CONFIRM.contains(p);
    let (btn_fill, btn_border, btn_text) = if !enabled {
        (SURFACE_0, BORDER_SUBTLE, TEXT_DISABLED)
    } else if is_ready {
        (SURFACE_2, ACCENT_GOLD, ACCENT_GOLD)
    } else if hover {
        (ACCENT_GOLD_HI, ACCENT_GOLD_HI, SURFACE_0)
    } else {
        (ACCENT_GOLD, ACCENT_GOLD, SURFACE_0)
    };
    draw_flat_panel(CONFIRM, btn_fill, btn_border);
    let ms = ((CONFIRM.w - 12.) / width(&msg, 1.).max(1.)).min(0.86);
    let th = crate::pixel_text::height(&msg, ms);
    label(
        &msg,
        (CONFIRM.x + (CONFIRM.w - width(&msg, ms)) * 0.5).round(),
        (CONFIRM.y + (CONFIRM.h - th) * 0.5).round(),
        ms,
        btn_text,
    );
    draw_flat_panel(
        Rect::new(ORIGIN.x - 1., ORIGIN.y - 1., SIDE + 2., SIDE + 2.),
        SURFACE_0,
        BORDER_SUBTLE,
    );
    cache.draw_terrain(game, b, ORIGIN, SIDE, true, true, lang);

    let my_slot = match game.map {
        Map::Skirmish(setup) => setup.human(),
        _ => None,
    };
    let my_team = my_slot.map(|i| b.team_of(i));
    let mut ally_picks: Vec<(usize, usize, usize)> = Vec::new();
    if let (Some(hi), Some(team)) = (my_slot, my_team) {
        let mut ord = 1usize;
        for slot in 0..crate::editor::combat::guards::FIRST {
            if slot == hi || b.team_of(slot) != team {
                continue;
            }
            let occupied = b.fighters[slot]
                .as_ref()
                .is_some_and(|f| f.slot.role != crate::editor::combat::Role::Empty);
            if !occupied {
                continue;
            }
            if let Some(SpawnChoice::Point(pt)) = b.selected_spawn[slot]
                && pt < b.spawn_points.len()
            {
                ally_picks.push((pt, slot, ord));
            }
            ord += 1;
        }
    }

    for i in 0..b.spawn_points.len() {
        let at = project(b, i);
        let k = Some(SpawnChoice::Point(i));
        let is_rich = round.rich.contains(&center(b.spawn_points[i]));
        let color = if mine == k {
            ACCENT_GOLD
        } else if is_rich {
            SEMANTIC_DANGER
        } else {
            color_u8!(248, 246, 238, 255)
        };
        // High-contrast double ring so northern snow drop-point dots always pop crisply.
        if mine == k || hover_dot == k {
            draw_circle(at.x, at.y, 5.2, color_u8!(10, 14, 20, 210));
            draw_circle_lines(at.x, at.y, 4.7, 1.1, if mine == k { ACCENT_GOLD_HI } else { TEXT_PRIMARY });
        }
        draw_circle(at.x, at.y, 3.8, color_u8!(10, 14, 20, 245));
        draw_circle(at.x, at.y, 2.5, color);
        // Teammate drop markers beside the chosen spawn dot for Duo/Squad coordination.
        let mut stack_i = 0usize;
        for &(pt, slot, ord) in &ally_picks {
            if pt != i {
                continue;
            }
            let tc = crate::editor::team_color(b.team_of(slot));
            let badge = format!("{ord}");
            let offset_y = stack_i as f32 * 8.0;
            let bx = (at.x + 5.5).min(ORIGIN.x + SIDE - 9.0).round();
            let by = (at.y - 4.0 + offset_y).clamp(ORIGIN.y + 1.0, ORIGIN.y + SIDE - 9.0).round();
            let br = Rect::new(bx, by, 8.0, 8.0);
            draw_rectangle(br.x, br.y, br.w, br.h, color_u8!(10, 14, 20, 235));
            draw_hairline_rect(br, tc);
            let bw = width(&badge, 0.52);
            label(&badge, (br.x + (br.w - bw) * 0.5).round(), (br.y + 1.5).round(), 0.52, tc);
            stack_i += 1;
        }
    }
}
pub(super) fn circles(b: &Battle, map: Option<(Vec2, f32)>) {
    let Some(r) = &b.survival else { return };
    let z = r.zone(b.time);
    for (c, radius, color) in [(z.center, z.radius, SEMANTIC_OXYGEN), (z.target, z.next, ACCENT_GOLD)] {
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
pub(super) fn zone_bar(b: &Battle, pos: Vec2, r: Rect, lang: Language) {
    let z = b.survival.as_ref().unwrap().zone(b.time);
    let outside = pos.distance(z.center) > z.radius;
    let r = Rect::new(r.x.round(), r.y.round(), r.w.round(), r.h.round());
    let ink = color_u8!(22, 28, 36, 245);
    let amber = color_u8!(196, 126, 16, 255);
    let crimson = color_u8!(204, 48, 52, 240);
    draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(238, 243, 248, 168));
    draw_hairline_rect(
        r,
        if outside {
            crimson
        } else {
            color_u8!(38, 48, 60, 140)
        },
    );
    // Ultra-thin line-style progress track (no filled bar) + protruding 2x6 gold tick cursor.
    let pad = 3.0;
    let dot_col = if z.moving {
        let pulse = 0.55 + 0.45 * (b.time * 6.0).sin().abs();
        with_alpha(amber, pulse)
    } else {
        color_u8!(88, 100, 114, 210)
    };
    draw_rectangle(r.x + pad, r.y + 2.5, 3.0, 3.0, dot_col);
    let track_x = r.x + pad + 5.0;
    let track_w = (r.w - pad * 2.0 - 5.0 - if outside { 9.0 } else { 0.0 }).max(10.0);
    let track_y = r.y + 3.0;
    draw_rectangle(track_x, track_y, track_w, 2.0, color_u8!(48, 60, 74, 120));
    let tick_x = (track_x + (track_w - 2.0) * z.progress.clamp(0.0, 1.0)).round();
    draw_rectangle(tick_x, track_y - 2.0, 2.0, 6.0, amber);

    if outside {
        let dir = (z.center - pos).normalize_or_zero();
        let c = vec2(r.right() - 5.5, r.y + 4.0);
        draw_triangle(
            c + dir * 3.0,
            c - dir * 2.2 + dir.perp() * 2.0,
            c - dir * 2.2 - dir.perp() * 2.0,
            crimson,
        );
    }

    let secs = z.seconds.ceil().max(0.0) as u32;
    let stage_txt = match lang {
        Language::English => format!("P{}", z.stage),
        Language::SimplifiedChinese => format!("阶段{}", z.stage),
    };
    let time_txt = format!("{:02}:{:02}", secs / 60, secs % 60);
    let sc = 0.56;
    let text_y = (r.y + 8.5).round();
    label(&stage_txt, (r.x + pad).round(), text_y, sc, ink);
    let tw = width(&time_txt, sc);
    label(
        &time_txt,
        (r.right() - pad - tw).round(),
        text_y,
        sc,
        if z.moving { amber } else { ink },
    );

    // Compact light-frosted urgency pill directly below zone_bar when outside safe zone.
    if outside {
        let dist_m = ((pos.distance(z.center) - z.radius) / crate::editor::board::TILE)
            .ceil()
            .max(1.0) as u32;
        let dir = (z.center - pos).normalize_or_zero();
        let pill_txt = match lang {
            Language::English => format!("Zone {dist_m}m"),
            Language::SimplifiedChinese => format!("进圈 {dist_m}m"),
        };
        let psc = 0.58;
        let pw = (width(&pill_txt, psc) + 14.0).max(r.w).ceil();
        let pill = Rect::new(r.x, (r.bottom() + 1.0).round(), pw, 11.0);
        draw_rectangle(pill.x, pill.y, pill.w, pill.h, color_u8!(250, 234, 234, 182));
        draw_hairline_rect(pill, crimson);
        let arrow_c = vec2(pill.x + 6.0, pill.y + pill.h * 0.5);
        draw_triangle(
            arrow_c + dir * 3.0,
            arrow_c - dir * 2.2 + dir.perp() * 2.0,
            arrow_c - dir * 2.2 - dir.perp() * 2.0,
            crimson,
        );
        label(&pill_txt, (pill.x + 11.5).round(), (pill.y + 2.5).round(), psc, color_u8!(158, 26, 32, 250));
    }
}

#[allow(dead_code)]
pub(super) fn hud(b: &Battle, pos: Vec2, origin: Vec2, lang: Language) {
    let z = b.survival.as_ref().unwrap().zone(b.time);
    let edge_dist = (pos.distance(z.center) - z.radius) / crate::editor::board::TILE;
    let outside = edge_dist > 0.0;
    let (x, y) = (origin.x.round(), origin.y.round());
    let h = 56.;
    draw_flat_panel(
        Rect::new(x, y, 176., h),
        SURFACE_0,
        if outside { SEMANTIC_DANGER } else { BORDER_SUBTLE },
    );
    let stage_txt = match lang {
        Language::English => format!("ALIVE {}  ·  ZONE {}", b.survivors(), z.stage),
        Language::SimplifiedChinese => format!("存活 {}  ·  第{}阶段", b.survivors(), z.stage),
    };
    label(&stage_txt, x + 6., y + 6., 0.66, TEXT_PRIMARY);
    let secs = z.seconds.ceil().max(0.0) as u32;
    let time_txt = format!(
        "{} {:02}:{:02}",
        if z.moving {
            lang.text("SHRINK", "收缩")
        } else {
            lang.text("WAIT", "等待")
        },
        secs / 60,
        secs % 60
    );
    let tw = width(&time_txt, 0.66);
    label(
        &time_txt,
        x + 170. - tw,
        y + 6.,
        0.66,
        if z.moving { ACCENT_GOLD } else { TEXT_SECONDARY },
    );
    // Dedicated stage/time progress bar (no distance marker mixed in).
    let track_x = x + 6.;
    let track_w = 164.;
    let track_y = y + 23.;
    rect(track_x, track_y, track_w, 2., BORDER_SUBTLE);
    let tick_x = (track_x + (track_w - 2.) * z.progress.clamp(0., 1.)).round();
    rect(tick_x, track_y - 2., 2., 6., ACCENT_GOLD);
    label(
        lang.text("Phase progress", "当前阶段时间进度"),
        x + 6.,
        y + 30.,
        0.52,
        TEXT_MUTED,
    );
    // Separate distance-to-zone-edge readout row.
    draw_rectangle(x + 6., y + 39., 164., 1., BORDER_SUBTLE);
    if outside {
        let dir = (z.center - pos).normalize_or_zero();
        let a = vec2(x + 162., y + 48.);
        draw_triangle(
            a + dir * 4.5,
            a - dir * 3.5 + dir.perp() * 2.8,
            a - dir * 3.5 - dir.perp() * 2.8,
            SEMANTIC_DANGER,
        );
        label(
            &format!(
                "{} {:.0}m",
                lang.text("OUTSIDE ZONE · To edge", "安全区外 · 距圈边"),
                edge_dist.ceil().max(1.0)
            ),
            x + 6.,
            y + 44.,
            0.58,
            SEMANTIC_DANGER,
        );
    } else {
        label(
            &format!(
                "{} {:.0}m",
                lang.text("IN ZONE · Edge dist", "安全区内 · 距安全区边缘"),
                (-edge_dist).max(0.0)
            ),
            x + 6.,
            y + 44.,
            0.58,
            SEMANTIC_OK,
        );
    }
}
#[test]
fn survival_click_targets() {
    let p = crate::profile::Profile::legacy();
    let mut g = Game::with_tuning(
        crate::editor::combat::survival::solo(),
        p.tuning,
        p.targets,
        p.weapons,
    );
    let b = g.battle.as_mut().unwrap();
    for i in 0..b.spawn_points.len() {
        assert_eq!(
            super::respawn_spawn_hit(b, project(b, i)),
            Some(SpawnChoice::Point(i))
        );
    }
    assert!(!super::respawn_confirm_hit(b, vec2(100., 220.)));
    let _ = b.set_slot_spawn_choice(0, SpawnChoice::Point(0));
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

pub(super) fn debug_button(b: &Battle, lang: Language) {
    if let Some(r) = b.survival.as_ref().filter(|r| r.editable) {
        toggle_button(
            DEBUG,
            lang.text("Guards", "卫兵路线"),
            r.debug_routes,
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
        let p = vec2(240., 135.) + d * (extent - (*lane as f32 * 20.).min(60.));
        *lane += 1;
        // Skip/avoid overlapping the top-left minimap + zone bar rect (x < 70 && y < 88).
        if p.x < 70. && p.y < 88. {
            continue;
        }
        warning(p, percent, time);
        let c = if percent > 66 {
            SEMANTIC_DANGER
        } else {
            ACCENT_GOLD
        };
        let tip = p + d * 13.5;
        draw_triangle(
            tip + d * 1.2,
            tip - d * 5.2 + d.perp() * 4.0,
            tip - d * 5.2 - d.perp() * 4.0,
            color_u8!(13, 17, 23, 195),
        );
        draw_triangle(
            tip,
            tip - d * 5. + d.perp() * 3.2,
            tip - d * 5. - d.perp() * 3.2,
            c,
        );
    }
}
pub(super) fn warning(p: Vec2, percent: u8, time: f32) {
    let c = if percent > 66 {
        SEMANTIC_DANGER
    } else {
        ACCENT_GOLD
    };
    let pulse = if percent > 66 {
        0.72 + 0.28 * (time * 18.).sin().abs()
    } else {
        0.88
    };
    let col = with_alpha(c, pulse);
    let r = 8.0;
    // Crisp dark disc backing so guard warning arc & arrow never wash out on white snow.
    draw_circle(p.x, p.y, r + 2.0, color_u8!(13, 17, 23, 188));
    draw_circle_lines(p.x, p.y, r, 1.0, with_alpha(BORDER_SUBTLE, 0.85));
    let frac = (percent as f32 / 100.).clamp(0.0, 1.0);
    let segs = (frac * 24.).ceil() as usize;
    let mut prev = p - Vec2::Y * r;
    for i in 1..=segs {
        let ang = std::f32::consts::TAU * (frac * i as f32 / segs.max(1) as f32)
            - std::f32::consts::FRAC_PI_2;
        let next = p + Vec2::from_angle(ang) * r;
        if next.distance_squared(prev) > 0.0001 {
            draw_line(prev.x, prev.y, next.x, next.y, 1.6, col);
        }
        prev = next;
    }
    rect(p.x - 1., p.y - 4.5, 2., 5.5, col);
    rect(p.x - 1., p.y + 2.5, 2., 2., col);
}
