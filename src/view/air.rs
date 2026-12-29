use super::*;
use crate::editor::combat::survival::{Flight, TRANSIT};

fn plane(p: Vec2, f: &Flight, s: f32, c: Color) {
    let d = (Vec2::from(f.to) - Vec2::from(f.from)).normalize();
    let side = vec2(-d.y, d.x);
    // Half-span at each fuselage station from tail to nose.
    for (i, span) in [1, 4, 4, 2, 1, 1, 1, 3, 6, 9, 9, 7, 2, 2, 1, 1]
        .into_iter()
        .enumerate()
    {
        let mid = p + d * ((i as f32 - 7.) * s);
        let v = side * ((span as f32 + 0.5) * s);
        draw_line(
            mid.x - v.x,
            mid.y - v.y,
            mid.x + v.x,
            mid.y + v.y,
            s + 0.1,
            c,
        );
    }
    for k in [-6., -3., 3., 6.] {
        let e = p + side * k * s + d * 5. * s;
        draw_line(e.x, e.y, e.x + d.x * 2. * s, e.y + d.y * 2. * s, 1.4 * s, c);
    }
}
// Each character is one two-unit world pixel. Draw runs to keep the
// stepped edges sharp without a texture filter or one draw per texel.
const BOX: [&str; 16] = [
    "  ################  ",
    " #aahhaaaaaaaahhaa# ",
    "#aabssbbbbbbbbssbaa#",
    "#bbbsdbbbbbbbbsdbbb#",
    "#lllsdllllllllsdlll#",
    "#cccsdccccccccsdccc#",
    "#cc#sdcc####ccsd#cc#",
    "####sd##hssh##sd####",
    "#hhrsdrrsddsrrsdrhh#",
    "#sdRsdRR#gg#RRsdRsd#",
    "#RRRsdRR####RRsdRRR#",
    "#RRRsdRRRRRRRRsdRRR#",
    "#vvvsdvvvvvvvvsdvvv#",
    "#hhsddvvvvvvvvddshh#",
    "#sd#dd########dd#ds#",
    "####################",
];

fn sprite(p: Vec2, rows: &[&str], scale: f32) {
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0;
        let bytes = row.as_bytes();
        while x < bytes.len() {
            let start = x;
            let key = bytes[x];
            while x < bytes.len() && bytes[x] == key {
                x += 1
            }
            let rgb = match key {
                b'#' => 0x242333,
                b'a' => 0x8fd9ff,
                b'b' => 0x509bef,
                b'l' => 0x3268c5,
                b'c' => 0x21438d,
                b'h' => 0xffe9b1,
                b's' => 0xaba99b,
                b'd' => 0x514957,
                b'g' => 0xffac42,
                b'r' => 0xff7050,
                b'R' => 0xd73539,
                b'v' => 0x902439,
                b'W' => 0xfff7d7,
                b'o' => 0xefdaa2,
                b't' => 0xc19b72,
                b'u' => 0x876053,
                _ => continue,
            };
            draw_rectangle(
                p.x + start as f32 * scale,
                p.y + y as f32 * scale,
                (x - start) as f32 * scale,
                scale,
                Color::from_hex(rgb),
            );
        }
    }
}

// Five gores with sunlit crests, shaded seams and a scalloped lower hem.
const SILK: [&str; 14] = [
    "                ########                ",
    "            ####WWWWWWWW####            ",
    "         ###WWWtWWWWWWWWtWWW###         ",
    "       ##WWWWWtWWWWWWWWWWtWWWWW##       ",
    "     ##WWWWWWtoWWWWWWWWWWotWWWWWW##     ",
    "    #WWtWWWWWtoWWWWWWWWWWotWWWWWtWW#    ",
    "   #WWtoWWWWtoooWWWWWWWWoootWWWWotWW#   ",
    "  #WWtoWWWWotooooooooooooootoWWWWotWW#  ",
    "  #WotoooooottoooooooooooottooooootoW#  ",
    " #WotooooottuttttoooooottttuttoooootoW# ",
    " #ottooottu##uuuttttttttuuu##uttoootto# ",
    " #tttuttu##  ###uuuuuuuu###  ##uttuttt# ",
    " #uu##u##       ########       ##u##uu# ",
    " ###                                ### ",
];
fn parachute(box_pos: Vec2, sway: f32) {
    let crown = box_pos + vec2((sway * 5.).round(), -70.);
    for x in [-18i32, -12, -6, 6, 12, 18] {
        let start = crown + vec2(x as f32 * 2., if x.abs() == 18 { 26. } else { 22. });
        let end = box_pos + vec2(x.signum() as f32 * 11., -13.);
        // Outline first so the next stair never overpaints the cord.
        let steps = (end - start).abs().max_element().ceil() as i32;
        for (offset, width, color) in [
            (1., 2., color_u8!(41, 33, 39, 175)),
            (0., 1.5, color_u8!(255, 235, 180, 255)),
        ] {
            for k in 0..steps {
                let q = start.lerp(end, k as f32 / steps as f32).round();
                draw_rectangle(q.x + offset, q.y, width, 2., color);
            }
        }
    }
    sprite(crown - vec2(40., 0.), &SILK, 2.);
}

// Staggered birth times keep every puff's size and colour continuous as
// it cycles. The trailing fragments spread away from the rising core.
fn signal(p: Vec2, age: f32, opacity: f32) {
    // A short, steady source bridges the gap between successive puffs.
    let source = (age * 8.).min(1.) * opacity;
    draw_rectangle(
        p.x - 3.,
        p.y - 27.,
        6.,
        11.,
        Color::new(0.85, 0.08, 0.16, source * 0.84),
    );
    draw_rectangle(
        p.x - 2.,
        p.y - 23.,
        3.,
        7.,
        Color::new(1., 0.28, 0.16, source),
    );
    let life = 3.6;
    for i in 0..18 {
        let phase = i as f32 * 2.4;
        let elapsed = age - i as f32 * (life / 18.);
        if elapsed < 0. {
            continue;
        }
        let t = (elapsed / life).fract();
        let fade = (t * 16.).min(1.) * (1. - t * t) * opacity;
        let wind = t * t * 32. + (t * 10. - age * 1.4).sin() * 10. * t;
        let mid = p + vec2(wind + phase.sin() * t * 13., -18. - t * 147.);
        let size = 5. + t * 12. + phase.cos() * 2.;
        let patch = |dx: f32, dy: f32, w: f32, h: f32, rgb, alpha| {
            let corner = (mid + vec2(dx, dy) * size).round();
            let mut color = Color::from_hex(rgb);
            color.a = fade * alpha;
            draw_rectangle(
                corner.x,
                corner.y,
                (w * size).round(),
                (h * size).round(),
                color,
            );
        };
        patch(-0.65, -0.3, 1.55, 1.1, 0x8c1836, 0.52);
        patch(-0.85, -0.62, 1.48, 1.08, 0xee263b, 0.78);
        patch(-0.55, -0.96, 0.9, 0.62, 0xff473a, 0.65);
        patch(-0.88, -0.55, 0.54, 0.46, 0xff7951, 0.46);
        patch(
            phase.sin() * (0.75 + 1.25 * t),
            -1.35,
            0.45,
            0.45,
            0xff493d,
            0.64,
        );
    }
}

fn cargo_shadow(p: Vec2, h: f32) {
    let w = (22. + h * 14.).round();
    let d = (6. + h * 7.).round();
    let c = Color::new(0.04, 0.07, 0.09, 0.52 - 0.39 * h);
    draw_rectangle(p.x + 2. - w, p.y + 13. - d, 2. * w, 2. * d, c);
    for side in [-1., 1.] {
        draw_rectangle(
            p.x - w + 6.,
            p.y + 12. + side * (d + 1.),
            2. * w - 8.,
            2.,
            c,
        );
    }
}

fn cargo(p: Vec2, s: f32, fall: bool) {
    if fall {
        let canvas = color_u8!(246, 234, 198, 255);
        for side in [-1., 1.] {
            for i in 0..6 {
                let x = side * (4. + (i / 2) as f32);
                draw_rectangle(p.x + x * s, p.y - (5. + i as f32) * s, s, s, canvas);
            }
        }
        for (i, w) in [8., 7., 5., 3.].into_iter().enumerate() {
            draw_rectangle(
                p.x - w * s,
                p.y - (12. + 2. * i as f32) * s,
                2. * w * s,
                2. * s,
                canvas,
            );
        }
    }

    let rect = |x: f32, y: f32, w: f32, h: f32, c| {
        draw_rectangle(p.x + x * s, p.y + y * s, w * s, h * s, c)
    };
    rect(-6., -5., 12., 10., color_u8!(38, 32, 45, 255));
    rect(-5., -4., 10., 8., color_u8!(218, 46, 43, 255));
    rect(-5., 2., 10., 2., color_u8!(152, 29, 37, 255));
    rect(-6., -5., 12., 4., color_u8!(39, 98, 199, 255));
    rect(-5., -5., 10., 1., color_u8!(101, 179, 255, 255));
    for x in [-4., 3.] {
        rect(x, -5., 1., 10., color_u8!(170, 172, 174, 255));
    }
}
pub(super) fn map(b: &Battle, o: Vec2, extent: f32, large: bool) {
    let Some(r) = &b.survival else { return };
    let project = |p: Vec2| o + p * (extent / b.board.size());
    if let Some(f) = &r.air.flight {
        let age = b.time - f.start;
        let gold = Color::new(1., 0.78, 0.3, ((TRANSIT + 4. - age) / 4.).clamp(0., 1.));
        let a = project(f.from.into());
        let end = project(f.to.into());
        let n = (a.distance(end) / 7.).ceil() as usize;
        for i in 0..n {
            let p = a.lerp(end, i as f32 / n as f32);
            let q = a.lerp(end, (i as f32 + 0.55) / n as f32);
            draw_line(p.x, p.y, q.x, q.y, 0.9, gold);
        }
        if age < TRANSIT {
            plane(
                project(f.position(b.time)),
                f,
                if large { 0.94 } else { 0.62 },
                gold,
            )
        }
    }
    for c in &r.air.crates {
        if c.emptied.is_none() {
            cargo(
                project(c.point.into()),
                if large { 0.92 } else { 0.64 },
                !c.landed,
            )
        }
    }
}
// Put the shadow and the final approach behind the player. Switch layers
// while the cargo is still clear of a character standing at the drop site.
pub(super) fn cargo_layer(b: &Battle, visible: Rect, ground: bool) {
    let Some(r) = &b.survival else { return };
    for c in &r.air.crates {
        let p = Vec2::from(c.point);
        if !visible.overlaps(&Rect::new(p.x - 60., p.y - 250., 150., 275.)) {
            continue;
        }
        let h = c.height(b.time);
        if ground {
            cargo_shadow(p, h);
        } else {
            let smoke = c.smoke(b.time);
            if smoke > 0. {
                signal(
                    p,
                    (b.time - c.released - crate::editor::combat::survival::DESCENT).max(0.),
                    smoke,
                );
            }
        }
        let elevation = 175. * h;
        if ground != (elevation <= 56.) {
            continue;
        }
        let sway = (b.time * 2.).sin();
        let body = (p + vec2(8. * sway * h, -elevation)).round();
        if !c.landed {
            parachute(body, sway);
        }
        sprite(body - vec2(20., 16.), &BOX, 2.);
    }
    if ground {
        return;
    }
    if let Some(f) = &r.air.flight
        && b.time - f.start <= TRANSIT
    {
        plane(f.position(b.time), f, 9., color_u8!(12, 15, 26, 113));
    }
}
pub(super) fn notice(b: &Battle, lang: Language) {
    if let Some(f) = b.survival.as_ref().and_then(|r| r.air.flight.as_ref()) {
        let fade = (3. - (b.time - f.start)).clamp(0., 1.);
        if fade > 0. {
            let msg = lang.text("AIRDROP PLANE INBOUND", "空投运输机已进入空域");
            let w = width(msg, 0.85);
            draw_rectangle(
                234. - w / 2.,
                15.,
                w + 12.,
                15.,
                Color::new(0.04, 0.06, 0.1, fade * 0.7),
            );
            label(
                msg,
                240. - w / 2.,
                18.,
                0.85,
                Color::new(1., 0.84, 0.48, fade),
            );
        }
    }
}
