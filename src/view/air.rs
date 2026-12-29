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
fn cargo(p: Vec2, s: f32, fall: bool) {
    let canvas = color_u8!(246, 234, 198, 245);
    if fall {
        for i in -2..=2 {
            let top = p + vec2(i as f32 * 4., -15.) * s;
            draw_line(top.x, top.y, p.x, p.y, s * 0.42, canvas);
            draw_circle(top.x, top.y - 2. * s, 2.4 * s, canvas);
        }
        for i in 0..4 {
            draw_rectangle(
                p.x - (8. - i as f32) * s,
                p.y - (19. + i as f32) * s,
                (16. - 2. * i as f32) * s,
                s,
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
pub(super) fn world(b: &Battle) {
    let Some(r) = &b.survival else { return };
    for c in &r.air.crates {
        let p = Vec2::from(c.point);
        let h = c.height(b.time);
        let w = 14. + h * 15.;
        draw_ellipse(
            p.x,
            p.y + 6.,
            w,
            w * 0.4,
            0.,
            Color::new(0., 0., 0., 0.55 - h * 0.42),
        );
        let smoke = c.smoke(b.time);
        if smoke > 0. {
            for i in 0..42 {
                let t = (b.time * 0.24 + i as f32 / 42.).fract();
                let wind = (t * 10. + b.time * 1.6).sin() * 9. * t;
                draw_circle(
                    p.x + wind + t * t * 26.,
                    p.y - 8. - t * 148.,
                    4. + t * 15.,
                    Color::new(0.97, 0.06, 0.09, smoke * (1. - t) * 0.53),
                );
            }
        }
        cargo(
            p + vec2(8. * (b.time * 2.).sin() * h, -175. * h),
            2.,
            !c.landed,
        );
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
                25.,
                w + 12.,
                15.,
                Color::new(0.04, 0.06, 0.1, fade * 0.7),
            );
            label(
                msg,
                240. - w / 2.,
                28.,
                0.85,
                Color::new(1., 0.84, 0.48, fade),
            );
        }
    }
}
