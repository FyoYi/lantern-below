use super::*;
use crate::editor::combat::survival::fleet::{Boat, at, chart};
fn paint(n: u32) -> Color {
    Color::from_hex(n)
}
pub fn ship(b: &Boat, t: f32) {
    let p = b.pos();
    let f = Vec2::from_angle(b.angle) * if b.line.is_some() && b.back { -1. } else { 1. };
    let g = vec2(-f.y, f.x);
    let pt = |x: f32, y: f32| (p + f * x + g * y).round();
    let big = b.line.is_some();
    let (l, w) = if big { (114., 56.) } else { (40., 19.) };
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
    if big {
        return liner(b, t);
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
fn liner(b: &Boat, t: f32) {
    use crate::editor::deck::CABINS;
    let d = b.deck();
    let p = b.pos();
    let pos = |x: f32, y: f32| d.world(vec2(x * 1.22, y * 1.40)).round();
    let line = |a: Vec2, z: Vec2, w, c| draw_line(a.x, a.y, z.x, z.y, w, paint(c));
    let panel = |x: f32, y: f32, w: f32, h: f32, c| {
        let (a, z, r, s) = (pos(x, y), pos(x + w, y), pos(x, y + h), pos(x + w, y + h));
        draw_triangle(a, z, r, paint(c));
        draw_triangle(r, z, s, paint(c));
    };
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
    // Curved steel sides built from the same polygon as the walking surface.
    for (scale, dy, c) in [
        (1.02, 9., 0x133846),
        (1., 7., 0x102438),
        (1., 5., 0xad4633),
        (1., 2., 0x204455),
        (1., 0., 0xf9ecd1),
        (0.958, 0., 0x27424c),
        (0.926, 0., 0x885339),
    ] {
        let point = |(x, y): (f32, f32)| pos(x * scale, y * scale) + vec2(0., dy);
        for i in 0..d.hull().len() {
            draw_triangle(
                p,
                point(d.hull()[i]),
                point(d.hull()[(i + 1) % d.hull().len()]),
                paint(c),
            );
        }
    }
    let threshold = || {
        if b.ramp() > 0. {
            let out = (b.gate() - p).normalize();
            let span = out.perp();
            let color = if b.ramp() == 1. {0x81e8ac} else {0xffb144};
            for i in 0..5 {
                let a=p + out*(61.+i as f32*6.);
                line(a-span*31.,a+span*31.,6.,0x503928);
                line(a-span*29.,a+span*29.,5.,0xc18a52);
            }
            for s in [-1.,1.] {
                let a=p+out*68.+span*s*31.;
                line(a-out*9.,a+out*14.,3.,0x213742);
                draw_rectangle(a.x-2.,a.y-7.,5.,5.,paint(color));
            }
        }
    };
    if d.cargo {
        panel(-101., -50., 198., 100., 0x49626a);
        for j in -5..=5 {
            panel(-100., j as f32 * 8., 195., 1., 0x304650);
        }
        for j in -4..=4 {
            panel(j as f32 * 22., -49., 1., 98., 0x607980);
        }
    } else {
        for j in -12i32..=12 {
            let y = j as f32 * 4.;
            let x = -104. + (y.abs() - 26.).max(0.) * 0.78;
            let end = 108. - (y.abs() - 12.).max(0.) * 1.12;
            panel(
                x,
                y - 1.,
                end - x,
                3.45,
                [0xc58d55, 0xcc985e, 0xd3a064, 0xbf844b][j.rem_euclid(4) as usize],
            );
            for n in 0..3 {
                let u = x + 13. + (j * 13).rem_euclid(28) as f32 + 48. * n as f32;
                panel(u, y, 1., 2., 0x955f3c);
            }
        }
    }
    if d.cargo {
        for sign in [-1., 1.] {
            panel(-94., sign * 48. - 3., 165., 6., 0x254450);
            for j in 0..15 {
                panel(-94. + j as f32 * 11., sign * 48. - 2., 6., 4., 0xe9ae3b);
            }
        }
        threshold();
        for (i, a) in d.covers().iter().enumerate() {
            let (x, y, w, h) = (a.x / 1.22, a.y / 1.4, a.w / 1.22, a.h / 1.4);
            let (side, top) = [
                (0x923721, 0xe26c39),
                (0x234d68, 0x438aa0),
                (0x795329, 0xeaa838),
                (0x285353, 0x56a79b),
                (0x6b2c29, 0xb54031),
            ][i];
            panel(x - 1., y - 1., w + 2., h + 3., 0x162736);
            panel(x, y, w, h, side);
            panel(x, y, w, h - 4., top);
            for j in 0..8 {
                panel(x + 2. + j as f32 * (w - 3.) / 8., y + 1., 1.4, h - 5., side);
            }
            panel(x + 3., y + 2., 7., 4., 0xf6e8c7);
            panel(x + 4., y + 3., 5., 1., 0x273547);
            for k in [1., w - 2.] {
                panel(x + k, y, 1., h, 0xf4bc68);
            }
        }
        return;
    }
    threshold();
    for sign in [-1., 1.] {
        for x in [-85., -39., 21., 64.] {
            panel(x, sign * 50. - 2., 19., 4., 0x273e48);
            panel(x + 1., sign * 50. - 1., 17., 2., 0xffeee0);
        }
        // Davits and rescue launches, orange covers and ivory lashings.
        for x in [-79., 25.] {
            let y = sign * 48.;
            panel(x - 2., y - 3., 27., 7., 0x493625);
            panel(x, y - 4., 22., 8., 0xffe4b7);
            panel(x + 1., y - 3., 20., 6., 0xd94326);
            panel(x + 3., y - 2., 16., 2., 0xff9b45);
            for j in [4., 15.] {
                panel(x + j, y - 4., 2., 9., 0xe6eee0);
            }
        }
        for x in [-97., -43., 10., 80.] {
            let q = pos(x, sign * 44.);
            draw_circle(q.x, q.y, 4., paint(0xfff7db));
            draw_circle(q.x, q.y, 2., paint(0xa74429));
            draw_rectangle(q.x - 1., q.y - 4., 2., 8., paint(0xef5730));
        }
        panel(-87., sign * 25., 17., 1., 0xf0d191);
        for j in 0..5 {
            panel(80. + j as f32 * 4., sign * 14., 2., sign * 8., 0xfde6ae);
        }
    }
    for rect in &CABINS[1..] {
        let a = Rect::new(rect.x / 1.22, rect.y / 1.4, rect.w / 1.22, rect.h / 1.4);
        panel(a.x, a.y, a.w, a.h, 0x382f31);
        panel(a.x + 1., a.y + 1., a.w - 2., a.h - 4., 0x235566);
        panel(a.x + 2., a.y + 2., a.w - 4., a.h - 6., 0x83a8a8);
        for j in 0..4 {
            panel(a.x + 3., a.y + 3. + j as f32 * 3., 12., 1., 0xb8cebf);
        }
        panel(a.x + 4., a.y, 2., a.h - 3., 0x314955);
        panel(a.x + 12., a.y, 2., a.h - 3., 0x314955);
    }
    // Tiered observation saloon, glass bridge and paired red stacks.
    panel(-35., -15., 58., 30., 0x25323d);
    panel(-34., -14., 56., 27., 0xe1d5b6);
    for side in [-1., 1.] {
        for i in 0..9 {
            let x = -31. + i as f32 * 5.;
            panel(x, side * 11. - 2., 4., 4., 0x123849);
            panel(x, side * 11. - 2., 3., 1., 0x6fd6de);
        }
    }
    panel(-31., -9., 42., 18., 0xf6f4de);
    panel(10., -13., 10., 25., 0x24485a);
    for i in 0..4 {
        panel(12., -11. + 6. * i as f32, 7., 4., 0x6cc5cf);
    }
    panel(8., -11., 6., 21., 0xfff8e7);
    for x in [-25., -10.] {
        panel(x - 1., -6., 11., 14., 0x843628);
        panel(x, -7., 9., 11., 0xe15531);
        panel(x, -4., 9., 3., 0xffdd9d);
        panel(x - 1., -8., 11., 5., 0x1c303d);
        panel(x + 1., -7., 7., 2., 0x536877);
        for j in 0..4 {
            let u = (t * 1.4 + j as f32 * 0.25).fract();
            let q = pos(x + 4. - u * b.speed * 0.07, -9.) - Vec2::Y * (u * 23.);
            draw_rectangle(
                q.x,
                q.y,
                3. + 5. * u,
                3. + 4. * u,
                with_alpha(WHITE, (1. - u) * 0.37),
            );
        }
    }
    let mast = pos(95., 0.);
    line(mast, mast - Vec2::Y * 18., 2., 0x283d42);
    draw_rectangle(mast.x, mast.y - 18., 11., 6., paint(0xe73e27));
    draw_rectangle(mast.x, mast.y - 16., 10., 2., WHITE);
}

pub fn rail(b: &Boat) {
    if b.line.is_some() {
        let d = b.deck();
        for i in 0..d.hull().len() {
            let (x, y) = d.hull()[i];
            let (u, v) = d.hull()[(i + 1) % d.hull().len()];
            let a = d.world(vec2(x * 1.22, y * 1.40));
            let z = d.world(vec2(u * 1.22, v * 1.40));
            let n = (a.distance(z) / 10.).ceil() as usize;
            for j in 0..n {
                let p = a.lerp(z, j as f32 / n as f32);
                let q = a.lerp(z, (j + 1) as f32 / n as f32);
                if b.ramp() > 0. && ((p+q)*0.5).distance(b.gate()) < 34. {
                    continue;
                }
                draw_rectangle(p.x - 1., p.y - 6., 2., 7., paint(0x153c4b));
                draw_line(p.x, p.y - 6., q.x, q.y - 6., 2., paint(0xfff9df));
                if q.x < p.x && j % 2 == 1 {
                    draw_circle(p.x, p.y + 3., 2., paint(0x081826));
                    draw_circle(p.x, p.y + 3., 1., paint(0x91cdc0));
                }
            }
        }
        return;
    }
    let f = Vec2::from_angle(b.angle);
    let g = vec2(-f.y, f.x);
    let (l, w) = if b.line.is_some() {
        (114., 56.)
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
            if let Some(w) = path.windows(2).max_by_key(|w| at(w[0]).distance_squared(at(w[1])) as i32) {
                let a = screen(at(w[0]));
                let z = screen(at(w[1]));
                let dir = (z - a).normalize();
                if z.distance(a)>14. {
                    for sign in [1., -1.] {
                        if leg < 8 && sign < 0. { continue; }
                        let axis = dir*sign;
                        let mid = (a+z)*0.5 + axis*3.;
                        draw_triangle(mid+axis*2.,mid-axis*2.+axis.perp()*2.,mid-axis*2.-axis.perp()*2.,
                            paint(if leg < 8 {0x76eff7} else {0xffbd50}));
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
    let pos = game.player.pos;
    let liner = r.boats.iter().filter(|v| v.line.is_some()).find(|v| {
        v.deck().holds(pos)
            || v.deck().walkway(pos)
            || (v.wait > 0. && !b.board.water(pos) && pos.distance(v.pier()) < 64.)
    });
    let Some(v) = riding
        .or(liner)
        .or_else(|| b.boarding(pos, game.player.aim).map(|i| &r.boats[i]))
    else {
        if !b.board.water(pos)
            && let Some(stop) = chart()
                .gangways
                .iter()
                .position(|&p| at(p).distance(pos) < 64.)
            && let Some(seconds) = r
                .boats
                .iter()
                .filter_map(|v| v.eta(stop))
                .min_by(f32::total_cmp)
        {
            let (from, to, _) = &chart().routes[stop / 2];
            let target = if stop < 16 {
                chart().routes[(stop / 2 + stop % 2) % 8].1
            } else if stop % 2 == 0 {
                *to
            } else {
                *from
            };
            let text = format!(
                "{}  >  {}   {:.0}s",
                if stop < 16 {
                    lang.text("Cruise", "环岛邮轮")
                } else {
                    lang.text("Cargo", "接驳货轮")
                },
                chart().names[target],
                seconds.ceil()
            );
            center_label(&text, HEIGHT - 62., 0.58, ACCENT_GOLD);
        }
        return;
    };
    let text = if let Some(i) = v.line {
        let action = if v.wait <= 0. {
            lang.text("At sea", "航行中")
        } else if v.ramp() < 1. {
            lang.text("Ramp moving", "跳板收放中")
        } else if v.wait < 2.5 {
            lang.text("Gangway closing soon", "即将收板，请离开跳板")
        } else if v.deck().holds(pos) {
            lang.text("Walk ashore", "沿跳板步行离船")
        } else {
            lang.text("Walk aboard", "沿跳板步行登船")
        };
        let wait = if v.wait > 0. {
            format!("  {:.0}s", v.wait.ceil())
        } else {
            String::new()
        };
        format!(
            "{}   {}  >  {}{}",
            if v.ring() {
                format!("{} R{}", lang.text("Loop", "环线"), v.leg + 1)
            } else {
                format!("{} C{}", lang.text("Cargo", "货轮"), i - 7)
            },
            action,
            chart().names[v.next()],
            wait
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
