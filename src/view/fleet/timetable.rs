//! Inspect public services without sending a ping or revealing passengers.
use super::*;
mod shore;
#[cfg(feature="review")]
pub use shore::review_pier_route;
use crate::editor::combat::survival::fleet::call;
pub(in crate::view) use shore::Pinned;

pub(in crate::view) fn nearest(p: Vec2) -> usize {
    (0..16)
        .step_by(2)
        .chain(16..24)
        .min_by(|&i, &j| {
            at(chart().gangways[i])
                .distance_squared(p)
                .total_cmp(&at(chart().gangways[j]).distance_squared(p))
        })
        .unwrap()
}
pub(in crate::view) fn name(i: usize, lang: Language) -> &'static str {
    let names = [
        "North Beach",
        "Pine Cape",
        "East Bay",
        "Stilt Town",
        "Heron Bay",
        "Beacon",
        "Fort",
        "West Market",
        "South Cape",
        "North Gate",
        "North Wharf",
        "East Gate",
        "West Light",
        "South Gate",
        "Fishing Pier",
        "West Gate",
    ];
    if lang == Language::English {
        names[i]
    } else {
        &chart().names[i]
    }
}
pub(super) fn side_name(side: f32, lang: Language) -> &'static str {
    if side < 0. {
        lang.text("Port exit", "左舷离船")
    } else {
        lang.text("Starboard exit", "右舷离船")
    }
}

pub(in crate::view) fn show(
    b: &Battle,
    game: &Game,
    pointer: Vec2,
    map: Rect,
    lang: Language,
    pinned: &mut Pinned,
) {
    let Some(s) = b.survival.as_ref().filter(|s| !s.boats.is_empty()) else {
        return;
    };
    let pos = game.camera_subject();
    let project = |p: Vec2| map.point() + p * (map.w / b.board.size());
    let pick = |q: Vec2, radius: f32| {
        let i = nearest(q);
        (project(at(chart().gangways[i])).distance(project(q)) <= radius).then_some(i)
    };
    let hovered = atlas::FIELD
        .contains(pointer)
        .then(|| (pointer - map.point()) * b.board.size() / map.w)
        .and_then(|p| pick(p, 7.));
    let mark = b
        .inventory_owner()
        .and_then(|i| b.marks[i])
        .and_then(|p| pick(p, (map.w * 6. / 384.).max(5.)));
    let aboard = s
        .boats
        .iter()
        .find(|v| v.line.is_some() && v.wait <= 0. && v.deck().holds(pos))
        .and_then(Boat::arrival)
        .filter(|_| hovered.is_none() && mark.is_none());
    let checking = hovered.is_none() || hovered == mark;
    let shore = checking && aboard.is_none() && !b.aboard(pos) && !b.board.water(pos);
    let walk = if shore {
        shore::route(pos, mark, pinned)
    } else {
        None
    };
    let no_path = shore && mark.is_some() && walk.is_none();
    let (stop, source) = if let Some(i) = hovered.filter(|_| !checking) {
        (i, lang.text("Selected", "正在查看"))
    } else if let Some(i) = mark {
        (i, lang.text("Pinned", "标记码头"))
    } else if let Some((stop, _, _)) = aboard {
        (stop, lang.text("Under way", "正在搭乘"))
    } else if let Some(w) = &walk {
        (w.stop(), lang.text("On foot", "可步行抵达"))
    } else {
        (nearest(pos), lang.text("By distance", "直线最近"))
    };
    let Some(c) = call(&s.boats, stop) else {
        return;
    };
    let ring = stop < 16;
    let leg = stop / 2;
    let accent = if ring { paint(0x76eff7) } else { ACCENT_GOLD };
    let from = project(at(chart().gangways[stop]));
    let to = project(at(chart().gangways[stop ^ 1]));
    atlas::clip(Some(atlas::FIELD));
    if let Some(w) = &walk {
        w.dots(project);
    }
    for pair in chart().routes[leg].2.windows(2) {
        let p = project(at(pair[0]));
        let q = project(at(pair[1]));
        draw_line(p.x, p.y, q.x, q.y, 1.15, accent);
    }
    for (p, rad, col) in [(from, 4.5, WHITE), (to, 3.5, accent)] {
        draw_circle_lines(p.x, p.y, rad, 1.25, INK);
        draw_circle_lines(p.x, p.y, rad, 0.68, col);
    }
    atlas::clip(None);
    let x = 363.;
    let y = 65.;
    draw_flat_panel(
        Rect::new(x - 5., y - 6., 115., 131.),
        SURFACE_1,
        BORDER_SUBTLE,
    );
    rect(x - 5., y - 6., 115., 1., accent);
    let row = |t: &str, h: f32, scale: f32, col: Color| {
        let size = scale.min(104. * scale / width(t, scale).max(1.));
        label(t, x, y + h, size, col);
    };
    let route = if ring {
        format!("R{}  {}", leg + 1, lang.text("Island loop", "环岛邮轮"))
    } else {
        format!("C{}  {}", leg - 7, lang.text("Shuttle", "接驳货轮"))
    };
    row(&route, 0., 0.74, accent);
    row(source, 15., 0.53, TEXT_SECONDARY);
    if let Some(w) = &walk {
        let dist = format!("~{} {}", w.distance(), lang.text("tiles", "格"));
        label(&dist, x + 104. - width(&dist, 0.55), y + 15., 0.55, accent);
    }
    row(
        &format!("{}  >  {}", name(c.from, lang), name(c.to, lang)),
        25.,
        0.76,
        WHITE,
    );
    rect(x, y + 40., 104., 0.5, BORDER_SUBTLE);
    let timing = |text: &str, seconds: f32, h: f32, col: Color| {
        row(text, h, 0.6, col);
        let stamp = format!("{:.0}s", seconds.ceil());
        label(&stamp, x + 104. - width(&stamp, 0.64), y + h, 0.64, col);
    };
    if let Some((_, side, remaining)) = aboard {
        timing(
            lang.text("Arrive in", "距抵达下一站"),
            remaining,
            46.,
            accent,
        );
        timing(
            lang.text("Ramp opens", "距放板"),
            remaining + EXTEND,
            60.,
            WHITE,
        );
        row(side_name(side, lang), 74., 0.63, accent);
    } else {
        if c.opens > 0. {
            timing(lang.text("Board in", "距放板"), c.opens, 46., accent);
        } else {
            timing(
                lang.text("Closes in", "收板倒计时"),
                c.closes,
                46.,
                if c.closes < 2.5 {
                    paint(0xff926d)
                } else {
                    accent
                },
            );
        }
        timing(
            lang.text("Arrive in", "距抵达下一站"),
            c.arrives,
            60.,
            WHITE,
        );
        timing(
            lang.text("Next boarding", "下一班放板"),
            c.following,
            74.,
            TEXT_SECONDARY,
        );
    }
    rect(x, y + 89., 104., 0.5, BORDER_SUBTLE);
    row(
        lang.text("Hover a pier to inspect", "悬停码头查看班次"),
        96.,
        0.53,
        TEXT_SECONDARY,
    );
    if let Some(w) = walk.filter(|w| {
        w.distance() > 3 && game.has_live_player() && pos.distance(game.player.pos) < 32.
    }) {
        let speed = game.player.movement_speed(true, Vec2::X).0;
        let eta = (w.distance() as f32 * crate::editor::board::TILE / speed.max(1.)).ceil();
        let tight = eta + 2. > c.closes;
        let mut estimate = format!("{} ~{eta:.0}s", lang.text("To pier", "预计到站"));
        if tight {
            estimate.push_str(lang.text(" / Tight", " · 本班偏紧"));
        }
        row(
            &estimate,
            109.,
            0.6,
            if tight { paint(0xffb77a) } else { accent },
        );
    } else if no_path {
        row(
            lang.text("No dry route", "未找到干地路线"),
            109.,
            0.6,
            paint(0xffb77a),
        );
    } else {
        row(
            lang.text("Walk from shore only", "放板后从岸上步行登船"),
            109.,
            0.53,
            TEXT_SECONDARY,
        );
    }
}
