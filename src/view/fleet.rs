mod ocean;
pub(super) mod memory;
pub(super) mod timetable;
use super::*;
use crate::editor::combat::survival::fleet::{Boat, CLOSE, EXTEND, at, chart};
fn paint(n: u32) -> Color {
    Color::from_hex(n)
}
pub fn ship(b: &Boat, t: f32, eye: Option<Vec2>) {
    let p = b.pos();
    let f = Vec2::from_angle(b.angle) * if b.line.is_some() && b.back { -1. } else { 1. };
    let g = vec2(-f.y, f.x);
    let pt = |x: f32, y: f32| (p + f * x + g * y).round();
    let big = b.line.is_some();
    let (l, w) = if big {
        (
            if b.back {
                226.
            } else if b.ring() {
                213.
            } else {
                198.
            },
            80.,
        )
    } else {
        (40., 19.)
    };
    let line = |a: Vec2, b: Vec2, s, c| draw_line(a.x, a.y, b.x, b.y, s, c);
    let rect = |x: f32, y: f32, h: f32, v: f32, c| {
        let a = pt(x, y);
        let b = pt(x + h, y);
        let d = pt(x, y + v);
        let e = pt(x + h, y + v);
        draw_triangle(a, b, d, paint(c));
        draw_triangle(d, b, e, paint(c));
    };
    // Sample actual stern positions, including network interpolation, so the wake
    // follows a bend even after the bow is pointing in a different direction.
    thread_local! {
        static TRAILS:std::cell::RefCell<std::collections::HashMap<(Option<u8>,u8),std::collections::VecDeque<(Vec2,f32)>>> = Default::default();
    }
    let stern = pt(-l, 0.);
    TRAILS.with(|all| {
        let mut all = all.borrow_mut();
        let q = all.entry((b.line, b.home)).or_default();
        if q.front()
            .is_some_and(|(a, stamp)| t < *stamp || a.distance(stern) > 48.)
        {
            q.clear();
        }
        q.retain(|(_, stamp)| t - *stamp < 0.72);
        if b.speed > 45. && q.front().is_none_or(|(a, _)| a.distance(stern) > 5.) {
            q.push_front((stern, t));
        }
        q.truncate(44);
        for ((a, stamp), (z, _)) in q.iter().zip(q.iter().skip(1)) {
            let age = t - *stamp;
            let n = (*a - *z).normalize_or_zero().perp();
            for side in [-1., 1.] {
                let v = n * side * (4. + age * 32.);
                line(
                    *a + v,
                    *z + v,
                    3.,
                    with_alpha(paint(0xc0fcf7), (0.72 - age) * 0.64),
                );
            }
        }
    });
    let k = b.speed / 300.;
    if !big && k > 0.01 {
        for side in [-1., 1.] {
            for j in 0..22 {
                let u = (j as f32 + t * 17.).rem_euclid(22.);
                let a = pt(
                    l * 0.64 - u * (3.5 + k * 2.),
                    side * (w * 0.8 + u * 1.3 + (u * 1.6 + t * 3.).sin() * 1.5),
                );
                line(
                    a,
                    a - f * (3. + k * 3.),
                    1. + (j % 3) as f32,
                    with_alpha(WHITE, k * (1. - u / 24.) * 0.8),
                );
                let a = pt(-l - u * 1.5, (u * 2.1).sin() * 4. + side * u * 0.52);
                line(
                    a,
                    a - f * 5.,
                    3.,
                    with_alpha(paint(0xacf9ee), k * (1. - u / 24.) * 0.7),
                );
            }
        }
    }
    if big {
        return liner(b, t, eye);
    }
    for (inset, c, dy) in [
        (2., 0x11394a, 5.),
        (0., 0x162734, 0.),
        (-2., 0xe44529, 0.),
        (-5., 0xffe9b8, 0.),
        (-7., 0x805136, 0.),
    ] {
        for x in (-l as i32..l as i32).step_by(2) {
            let x = x as f32;
            let y = w + inset
                - ((x - l * 0.46).max(0.) * 0.88).floor()
                - ((-x - l * 0.86).max(0.) * 0.55).floor();
            if y > 0. && x >= -l - inset && x < l + inset {
                let a = pt(x, -y) + vec2(0., dy);
                let z = pt(x, y) + vec2(0., dy);
                line(a, z, 2.6, paint(c));
            }
        }
    }
    for y in -(w as i32 - 8)..w as i32 - 8 {
        if y % 4 == 0 {
            rect(-l + 8., y as f32, l * 1.48, 3., 0xb97543);
        }
    }
    for s in [-1., 1.] {
        for x in [-0.75, -0.25, 0.25, 0.53] {
            let q = pt(x * l, w * s);
            draw_circle(q.x, q.y, 2., paint(0x152534));
            draw_circle(q.x, q.y, 1.4, paint(0x658088));
        }
        rect(
            l * 0.51,
            s * (w - 3.) - 1.,
            4.,
            3.,
            if s < 0. { 0xf9643f } else { 0x5de8aa },
        );
    }
    {
        for x in [-26., 6.] {
            rect(x, -8., 5., 16., 0x3c3429);
            rect(x, -8., 3., 15., 0xe2a462);
        }
        rect(-48., -7., 14., 14., 0x142631);
        rect(-46., -5., 10., 10., 0x4e6574);
        rect(-45., -4., 3., 8., 0xd4d6be);
        for side in [-1., 1.] {
            rect(-33., side * 14. - 1., 47., 3., 0xed4928);
            rect(-30., side * 14., 18., 1., 0xffcc74);
        }
        rect(-32., -5., 10., 10., 0x17252c);
        rect(-30., -4., 7., 8., 0x536976);
        rect(-29., -3., 2., 6., 0xe7dac3);
        rect(23., -9., 4., 18., 0x164254);
        rect(26., -8., 2., 16., 0x8be1de);
    }
}
fn liner(b: &Boat, t: f32, eye: Option<Vec2>) {
    let p = b.pos();
    let line = |a: Vec2, z: Vec2, w, c| draw_line(a.x, a.y, z.x, z.y, w, paint(c));
    ocean::draw(b, t, eye);
    // Extend from the opening amidships only while stationary.
    if let Some(end) = b.ramp_tip() {
        let start = b.gate();
        let dir = (b.pier() - start).normalize();
        for (w, c) in [(66., 0x142d3d), (62., 0xe7c28a), (56., 0x945b3b)] {
            line(start, end, w, c);
        }
        for i in 0..(start.distance(end) / 6.) as usize {
            let q = start + dir * (i as f32 * 6. + 3.);
            line(q - dir.perp() * 28., q + dir.perp() * 28., 5., 0xc18a52);
            if i % 3 == 0 {
                for s in [-30., 30.] {
                    let a = q + dir.perp() * s;
                    line(a, a - Vec2::Y * 8., 3., 0x2f4249);
                }
            }
        }
        for s in [-30., 30.] {
            let v = dir.perp() * s - Vec2::Y * 8.;
            line(start + v, end + v, 2., 0xffda83);
        }
    }
    let threshold = || {
        if b.ramp() > 0. {
            let out = (b.gate() - p).normalize();
            let span = out.perp();
            let color = if b.ramp() == 1. { 0x81e8ac } else { 0xffb144 };
            for i in 0..5 {
                let a = p + out * (61. + i as f32 * 6.);
                line(a - span * 31., a + span * 31., 6., 0x503928);
                line(a - span * 29., a + span * 29., 5., 0xc18a52);
            }
            for s in [-1., 1.] {
                let a = p + out * 68. + span * s * 31.;
                line(a - out * 9., a + out * 14., 3., 0x213742);
                draw_rectangle(a.x - 2., a.y - 7., 5., 5., paint(color));
            }
        }
    };
    threshold();
    // Only a person aboard sees the approach chevrons. Never draw a false bridge.
    if b.wait <= 0.
        && eye.is_some_and(|q| b.deck().holds(q))
        && let Some((_, side, seconds)) = b.arrival()
        && seconds <= 6.
    {
        let d = b.deck();
        let n = d.axis().perp() * side;
        for i in 0..2 {
            let tip = p + n * (54. + 9. * i as f32);
            for sign in [-1., 1.] {
                let a = tip - n * 5. + d.axis() * sign * 9.;
                line(a, tip, 4., 0x1b3944);
                line(a, tip, 2., 0xffdc81);
            }
        }
    }
}
pub fn rail(b: &Boat) {
    if b.line.is_some() {
        let d = b.deck();
        for i in 0..d.hull().len() {
            let (x, y) = d.hull()[i];
            let (u, v) = d.hull()[(i + 1) % d.hull().len()];
            let a = d.world(vec2(x, y));
            let z = d.world(vec2(u, v));
            let n = (a.distance(z) / 10.).ceil() as usize;
            for j in 0..n {
                let p = a.lerp(z, j as f32 / n as f32);
                let q = a.lerp(z, (j + 1) as f32 / n as f32);
                if b.ramp() > 0. && ((p + q) * 0.5).distance(b.gate()) < 34. {
                    continue;
                }
                draw_rectangle(p.x - 1., p.y - 6., 2., 7., paint(0x153c4b));
                draw_line(p.x, p.y - 6., q.x, q.y - 6., 2., paint(0xfff9df));
            }
        }
        return;
    }
    let f = Vec2::from_angle(b.angle);
    let g = vec2(-f.y, f.x);
    let (l, w) = (40., 19.);
    let side = g.y.signum();
    let pt = |x: f32| b.pos() + f * x + g * (side * (w - 2.));
    let a = pt(-l * 0.82);
    let z = pt(l * 0.45);
    if g.y.abs() > 0.25 {
        for j in 0..=5 {
            let q = a.lerp(z, j as f32 / 5.);
            draw_rectangle(q.x - 1., q.y - 5., 2., 6., paint(0x173445));
        }
        draw_line(a.x, a.y - 5., z.x, z.y - 5., 2., paint(0xffedbf));
    }
}
pub fn ports(visible: Rect) {
    for (i, &[x, y]) in chart().gangways.iter().enumerate() {
        if i < 16 && i % 2 == 1 {
            continue;
        }
        let p = at([x, y]);
        if visible.contains(p) {
            draw_rectangle(p.x - 12., p.y - 12., 24., 24., paint(0x442e28));
            for i in 0..5 {
                draw_rectangle(
                    p.x - 11.,
                    p.y - 11. + i as f32 * 4.6,
                    22.,
                    4.,
                    paint(0xba814b),
                );
            }
            draw_rectangle(p.x - 10., p.y - 23., 3., 30., paint(0x392927));
            draw_rectangle(
                p.x - 10.,
                p.y - 23.,
                17.,
                10.,
                paint(if i < 16 { 0x1db4d0 } else { 0xffb543 }),
            );
            draw_rectangle(p.x - 7., p.y - 21., 11., 2., WHITE);
        }
        if visible.contains(p) {
            outlined_label(
                &if i < 16 {
                    format!("R{}", (i / 2 + i % 2) % 8 + 1)
                } else {
                    format!("C{}", i / 2 - 7)
                },
                p.x - 5.,
                p.y - 10.,
                0.44,
                WHITE,
            );
        }
    }
    for &[_, _, _, _, u, v] in &chart().ports {
        let q = at([u, v]);
        if visible.contains(q) {
            draw_circle(q.x, q.y, 4., paint(0xe95b36));
            draw_rectangle(q.x - 3., q.y - 1., 6., 2., WHITE);
        }
    }
}
pub fn chart_overlay(b: &Battle, origin: Vec2, unit: f32, large: bool) {
    let screen = |v: Vec2| origin + v * (unit / 32.);
    if large {
        for (leg, (_, _, path)) in chart().routes.iter().enumerate() {
            // One direction marker per leg. Use triangles even on fonts without arrows.
            if let Some(w) = path
                .windows(2)
                .max_by_key(|w| at(w[0]).distance_squared(at(w[1])) as i32)
            {
                let a = screen(at(w[0]));
                let z = screen(at(w[1]));
                let dir = (z - a).normalize();
                if z.distance(a) > 14. {
                    for sign in [1., -1.] {
                        if leg < 8 && sign < 0. {
                            continue;
                        }
                        let axis = dir * sign;
                        let mid = (a + z) * 0.5 + axis * 3.;
                        draw_triangle(
                            mid + axis * 2.,
                            mid - axis * 2. + axis.perp() * 2.,
                            mid - axis * 2. - axis.perp() * 2.,
                            paint(if leg < 8 { 0x76eff7 } else { 0xffbd50 }),
                        );
                    }
                }
            }
            for pair in path.windows(2) {
                let p = screen(at(pair[0]));
                let q = screen(at(pair[1]));
                draw_line(
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    0.62,
                    with_alpha(paint(if leg < 8 { 0x76eff7 } else { 0xffbd50 }), 0.64),
                );
            }
        }
        for v in b
            .survival
            .iter()
            .flat_map(|r| &r.boats)
            .filter(|v| v.line.is_some())
        {
            let p = screen(v.pos());
            let dir = Vec2::from_angle(v.angle) * if v.back { -1. } else { 1. };
            draw_triangle(
                p + dir * 2.4,
                p + dir.perp() * 1.3 - dir,
                p - dir.perp() * 1.3 - dir,
                WHITE,
            );
        }
    }
    for (i, &[x, y]) in chart().gangways.iter().enumerate() {
        let p = screen(at([x, y]));
        let r = if large { 1.7 } else { 0.72 };
        draw_circle(p.x, p.y, r + 0.5, INK);
        draw_circle(
            p.x,
            p.y,
            r,
            if i < 16 { paint(0x42e1f1) } else { ACCENT_GOLD },
        );
    }
}
// Keep navigation beside the minimap, away from both the passage across
// the ship and the damage/interaction feedback around the crosshair.
fn status(title: &str, detail: &str, accent: Color) {
    let left = 68.;
    let top = 17.;
    let size = |text: &str| 0.58 * (103. / width(text, 0.58).max(103.)).min(1.);
    let a = size(title);
    let b = size(detail);
    let w = width(title, a).max(width(detail, b)).ceil() + 10.;
    draw_rectangle(left, top, w, 23., with_alpha(INK, 0.82));
    draw_rectangle(left, top, 1.5, 23., accent);
    label(title, left + 5., top + 2., a, accent);
    label(detail, left + 5., top + 12., b, TEXT_PRIMARY);
}

pub fn prompt(game: &Game, lang: Language, key: &str) {
    let Some(b) = game.battle.as_ref() else {
        return;
    };
    let Some(slot) = b.inventory_owner() else {
        return;
    };
    let Some(r) = b.survival.as_ref().filter(|r| !r.boats.is_empty()) else {
        return;
    };
    if b.airborne(slot) {
        return;
    }
    let riding = b.vessel(slot);
    let pos = game.player.pos;
    let liner = r.boats.iter().filter(|v| v.line.is_some()).find(|v| {
        v.deck().holds(pos)
            || v.deck().walkway(pos)
            || (v.wait > 0. && !b.board.water(pos) && pos.distance(v.pier()) < 64.)
    });
    let Some(v) = riding
        .or(liner)
        .or_else(|| {
            (!game.player.diving)
                .then(|| b.boarding(pos, game.player.aim).map(|i| &r.boats[i]))
                .flatten()
        })
    else {
        if !b.board.water(pos)
            && let Some(stop) = chart()
                .gangways
                .iter()
                .position(|&p| at(p).distance(pos) < 64.)
            && let Some(call) = crate::editor::combat::survival::fleet::call(&r.boats, stop)
        {
            let ring = stop < 16;
            let name = if ring {
                lang.text("Loop", "环线邮轮")
            } else {
                lang.text("Cargo", "接驳货轮")
            };
            let next = timetable::name(call.to, lang);
            status(
                &format!("{name} > {next}"),
                &format!(
                    "{} {:.0}s",
                    lang.text("Boards in", "距开放登船"),
                    call.opens.ceil()
                ),
                if ring { paint(0x66e7ee) } else { ACCENT_GOLD },
            );
        }
        return;
    };
    let Some(i) = v.line else {
        let (title, detail) = if riding.is_none() {
            (
                lang.text("Launch", "双人快艇"),
                format!("[{key}] {}", lang.text("Board", "登上快艇")),
            )
        } else {
            let role = if v.seats[0] == Some(slot as u8) {
                lang.text("WASD steer", "WASD 驾驶 松开减速")
            } else {
                lang.text("Passenger", "快艇同乘")
            };
            (role, format!("[{key}] {}", lang.text("Leave", "下船")))
        };
        status(title, &detail, ACCENT_GOLD);
        return;
    };
    let (service, color) = if v.ring() {
        (
            format!("{} R{}", lang.text("Loop", "环线"), v.leg + 1),
            paint(0x66e7ee),
        )
    } else {
        (
            format!("{} C{}", lang.text("Cargo", "货轮"), i - 7),
            ACCENT_GOLD,
        )
    };
    let next = timetable::name(v.next(), lang);
    let (stop, side, remaining) = v.arrival().unwrap();
    if v.wait <= 0. {
        let exit = timetable::side_name(side, lang);
        status(
            &format!("{service} > {next}"),
            &format!("{exit}  {:.0}s", (remaining + EXTEND).ceil()),
            color,
        );
        return;
    }
    let on = v.deck().holds(pos);
    let open = v.ramp() == 1.;
    let urgent = open && v.wait - CLOSE < 2.5;
    let action = if !open {
        lang.text("Ramp moving", "跳板收放中")
    } else if urgent {
        lang.text("Clear gangway", "即将收板，请离开跳板")
    } else if !on && v.deck().walkway(pos) {
        lang.text("Two-way gangway", "跳板双向通行")
    } else if on {
        lang.text("Walk ashore", "沿跳板步行离船")
    } else {
        lang.text("Walk aboard", "沿跳板步行登船")
    };
    let from = if stop < 16 { stop / 2 } else { stop - 8 };
    let here = timetable::name(from, lang);
    let detail = if open {
        format!(
            "{action}  {} {:.0}s",
            lang.text("Closes", "收板"),
            (v.wait - CLOSE).ceil()
        )
    } else {
        action.to_string()
    };
    status(
        &format!("{service}  {here} > {next}"),
        &detail,
        if urgent { paint(0xff9271) } else { color },
    );
}
