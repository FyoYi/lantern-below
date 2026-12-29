use super::*;
use crate::editor::combat::survival::fleet::{Boat, at, chart};
fn paint(n: u32) -> Color {
    Color::from_hex(n)
}
pub fn ship(b: &Boat, t: f32) {
    let p = b.pos();
    let f = Vec2::from_angle(b.angle);
    let g = vec2(-f.y, f.x);
    let pt = |x: f32, y: f32| (p + f * x + g * y).round();
    let big = b.line.is_some();
    let (l, w) = if big { (57., 34.) } else { (40., 19.) };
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
    if k > 0.01 {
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
    for (inset, c, dy) in [
        (2., 0x11394a, 5.),
        (0., 0x162734, 0.),
        (-2., if big { 0x157c89 } else { 0xe44529 }, 0.),
        (-5., 0xffe9b8, 0.),
        (-7., 0x805136, 0.),
    ] {
        for x in (-l as i32..l as i32).step_by(2) {
            let x = x as f32;
            let y = w + inset
                - ((x - l * if big { 0.66 } else { 0.46 }).max(0.) * if big { 0.60 } else { 0.88 })
                    .floor()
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
            rect(
                -l + 8.,
                y as f32,
                l * 1.48,
                3.,
                if big { 0xc08752 } else { 0xb97543 },
            );
        }
    }
    for s in [-1., 1.] {
        for x in [-0.75, -0.25, 0.25, 0.53] {
            let q = pt(x * l, w * s);
            draw_circle(q.x, q.y, if big { 4. } else { 2. }, paint(0x152534));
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
    if big {
        rect(-12., -18., 24., 36., 0x192f3a);
        rect(-10., -16., 20., 32., 0xf6dec1);
        for y in [-14., -4., 6.] {
            rect(5., y, 4., 8., 0x214358);
            rect(6., y, 1., 7., 0x74c9d1);
        }
        rect(-11., -17., 15., 34., 0x9d3826);
        rect(-10., -16., 12., 31., 0xe56837);
        for y in [-13., -5., 3., 11.] {
            rect(-9., y, 10., 1., 0xffb65e);
        }
        rect(-8., -6., 8., 12., 0x253344);
        rect(-6., -4., 4., 8., 0x62717a);
        rect(37., -15., 9., 30., 0x3d342b);
        rect(38., -14., 7., 28., 0xa66e44);
        for y in [-12., -6., 0., 6.] {
            rect(38., y, 7., 2., 0xe7af68);
        }
        rect(-54., -14., 7., 28., 0x203b49);
        for j in 0..6 {
            rect(-53., -12. + 4. * j as f32, 5., 2., 0xe5be83);
        }
        for side in [-1., 1.] {
            rect(-38., side * 27. - 2., 73., 4., 0x25495b);
            rect(-36., side * 27. - 1., 69., 2., 0xffd27c);
            rect(42., side * 20. - 4., 5., 8., 0x203943);
        }
        rect(-44., -8., 6., 16., 0x273646);
        rect(-43., -6., 3., 12., 0x546a70);
        for s in [-1., 1.] {
            let q = pt(-44., s * 23.);
            draw_circle_lines(q.x, q.y, 4., 2., paint(0xff773e));
            draw_rectangle(q.x - 1., q.y - 4., 2., 2., WHITE);
        }
    } else {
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
pub fn rail(b: &Boat) {
    let f = Vec2::from_angle(b.angle);
    let g = vec2(-f.y, f.x);
    let (l, w) = if b.line.is_some() {
        (57., 34.)
    } else {
        (40., 19.)
    };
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
            draw_rectangle(p.x - 10., p.y - 23., 17., 10., paint(0xffb543));
            draw_rectangle(p.x - 7., p.y - 21., 11., 2., WHITE);
        }
        if visible.contains(p) {
            outlined_label(
                &format!("{:02}", i / 2 + 1),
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
        for (_, _, path) in &chart().routes {
            for pair in path.windows(2) {
                let p = screen(at(pair[0]));
                let q = screen(at(pair[1]));
                draw_line(p.x, p.y, q.x, q.y, 0.62, with_alpha(paint(0xa9ecf4), 0.64));
            }
        }
        for v in b
            .survival
            .iter()
            .flat_map(|r| &r.boats)
            .filter(|v| v.line.is_some())
        {
            let p = screen(v.pos());
            let dir = Vec2::from_angle(v.angle);
            draw_triangle(
                p + dir * 2.4,
                p + dir.perp() * 1.3 - dir,
                p - dir.perp() * 1.3 - dir,
                WHITE,
            );
        }
    }
    for &[x, y, _, _, _, _] in &chart().ports {
        let p = screen(at([x, y]));
        let r = if large { 1.7 } else { 0.72 };
        draw_circle(p.x, p.y, r + 0.5, INK);
        draw_circle(p.x, p.y, r, ACCENT_GOLD);
    }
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
    let riding = b.vessel(slot);
    let Some(v) = riding.or_else(|| {
        b.boarding(game.player.pos, game.player.aim)
            .map(|i| &r.boats[i])
    }) else {
        return;
    };
    let text = if let Some(i) = v.line {
        let action = if riding.is_some() {
            lang.text("F Leave", "F 下船")
        } else {
            lang.text("F Board", "F 登船")
        };
        format!(
            "{}   {:02}  >  {}   {}",
            action,
            i + 1,
            chart().names[v.next()],
            if v.wait > 0. {
                format!("{:.0}s", v.wait.ceil())
            } else {
                lang.text("Sailing", "航行中").into()
            }
        )
    } else if riding.is_none() {
        lang.text("F Board launch", "F 登上快艇").into()
    } else if v.seats[0] == Some(slot as u8) {
        lang.text("WASD Steer   F Leave", "WASD 驾驶   松开减速   F 下船")
            .into()
    } else {
        lang.text("Passenger   F Leave", "同乘中   F 下船").into()
    };
    let text = text.replace("F ", &format!("[{key}] "));
    let w = width(&text, 0.58);
    draw_rectangle(
        (WIDTH - w) * 0.5 - 5.,
        HEIGHT - 64.,
        w + 10.,
        14.,
        with_alpha(INK, 0.87),
    );
    center_label(&text, HEIGHT - 62., 0.58, ACCENT_GOLD);
}
