//! Velocity cues use only the local jumper. The amber chevron follows
//! horizontal drift, while the mint marker in the chart points at the pin.
use super::*;

pub(super) fn drift(a: &Jumper, size: f32) -> Vec2 {
    let p = a.pos();
    let mut v = Vec2::from_array(a.velocity);
    // A held outward input can leave airspeed nonzero at a map limit.
    let rim = 4.5 * crate::editor::board::TILE;
    for i in 0..2 {
        if (p[i] <= rim && v[i] < 0.) || (p[i] >= size - rim && v[i] > 0.) {
            v[i] = 0.;
        }
    }
    v
}

pub(super) fn heading(v: Vec2) -> Option<u16> {
    (v.length_squared() >= 1.)
        .then(|| ((v.to_angle().to_degrees() + 90.).round() as i32).rem_euclid(360) as u16)
}

const INK: u32 = 0x101e34;
fn stroke(a: Vec2, b: Vec2, w: f32, ink: u32) {
    line(a.round(), b.round(), w, col(ink));
}
fn limb(a: Vec2, b: Vec2, c: Vec2, ink: u32) {
    for (w, color) in [(5., INK), (3., ink)] {
        stroke(a, b, w, color);
        stroke(b, c, w, color);
    }
    stroke(c + (b - c) * 0.37, c, 4., INK);
    stroke(c + (b - c) * 0.32, c, 2., 0x42506d);
}

fn fall(p: Vec2, heading: f32, v: Vec2, bank: f32, t: f32, theme: u32) {
    let f = Vec2::from_angle(heading + bank * 0.42);
    let side = f.perp();
    let reach = (v.length() / 310.).min(1.);
    let roll_sq = 1.0 - bank.abs() * 0.28;
    let at = |x: f32, y: f32| p + side * (x * roll_sq) - f * (y - x * bank * 0.22);
    // Straight legs and a narrower arm span at high horizontal speed;
    // banking rolls one wing forward/down and flares the opposite shoulder.
    for s in [-1., 1.] {
        let wing_dip = s * bank;
        let shake = (5.4 * t + s * 1.6).sin();
        let knee = at(s * (5.5 - reach * 2.), 6. + wing_dip * 1.5);
        let boot = at(
            s * (8. - reach * 4.5 + shake),
            10. + reach * 3. + wing_dip * 2.5,
        );
        limb(at(s * 2., 2.), knee, boot, 0x34466b);
        stroke(boot, boot + side * s * 2., 3., INK);
        let elbow = at(s * (9. - wing_dip * 1.2), 1. + shake + wing_dip * 2.2);
        let glove = at(
            s * (14. - reach * 3. - wing_dip * 1.8),
            -5. + shake + reach * 7. + wing_dip * 3.6,
        );
        limb(at(s * 4., -3.), elbow, glove, theme);
        stroke(elbow, elbow + (glove - elbow) * 0.32, 3., 0xffd396);
    }
    // Pixel art in the local forward frame. Two shoulder buckles, helmet
    // seam and folded pack remain legible even over ice or a dark channel.
    let band = |x: f32, y: f32, w: f32, h: f32, ink| {
        let a = at(x, y);
        let b = at(x + w, y);
        let c = at(x + w, y + h);
        let d = at(x, y + h);
        draw_triangle(a, b, c, col(ink));
        draw_triangle(a, c, d, col(ink));
    };
    band(-6., -5., 12., 11., INK);
    band(-5., -4., 10., 8., theme);
    band(-4., -4., 8., 10., 0x28354c);
    band(-3., -3., 6., 7., 0xa34332);
    band(-3., -3., 6., 4., 0xff9841);
    band(-2., -2., 4., 1., 0xffd986);
    for x in [-5., 4.] {
        band(x, -3., 1., 7., 0xe6ecd8);
        band(x, 0., 1., 2., 0x516d89);
    }
    band(-5., -12., 10., 8., INK);
    band(-4., -13., 8., 10., INK);
    band(-4., -11., 8., 6., theme);
    band(-3., -12., 6., 2., 0x98eaf2);
    band(-2., -12., 2., 1., 0xf1ffff);
    band(-1., -10., 2., 5., 0xe4ebef);
    band(-5., -9., 1., 3., 0xe79a43);
    band(4., -9., 1., 3., 0xe79a43);
}

// Purely visual. Late viewers who did not see the jump start with a full
// canopy. Use the flight clock so pausing or skipping draws preserves timing.
pub(super) fn inflation(last: &mut Option<(u8, f32)>, a: &Jumper) -> f32 {
    match a.phase {
        Phase::Cabin => *last = None,
        Phase::Freefall => *last = Some((a.slot, a.elapsed)),
        Phase::Canopy => {
            if let Some((slot, start)) = *last
                && slot == a.slot
                && a.elapsed >= start
            {
                let t = ((a.elapsed - start) / 0.34).min(1.);
                return t * t * (3. - 2. * t);
            }
            return 1.;
        }
    }
    0.
}

fn canopy(foot: Vec2, v: Vec2, roll: f32, t: f32, theme: u32, spread: f32) {
    let bank = (roll * 0.85 + (v.x / 220.) * 0.35).clamp(-1.2, 1.2);
    let lift = (v.y / 184.).clamp(-1., 1.);
    let flaring = v.length() < 42.;
    let top = foot + vec2(bank * 7.5, -34. - 7. * spread + lift * 2.5 + (t * 3.8).sin());
    let rib = |x: f32| {
        top + vec2(
            x * (0.16 + spread * 0.84),
            (x * x / 121.).round() * spread + bank * x * 0.24,
        )
    };
    for s in [-1., 1.] {
        let toggle_pull = if flaring { 3.5 } else { (s * roll).max(0.) * 3.5 };
        let hand = foot + vec2(s * 8., -16. + s * bank * 2. + toggle_pull);
        for k in [6., 18., 29., 36.] {
            let node = rib(s * k) + Vec2::Y * 4.;
            stroke(hand, node, 1.65, 0x243748);
            stroke(hand, node, 0.68, 0xffefc0);
        }
        stroke(hand, hand + Vec2::Y * 4., 2., 0xf2be48);
        limb(foot + vec2(0., -10.), foot + vec2(s * 6., -8.), hand, theme);
        let boot = foot + vec2(s * 4. - bank * 3.2, -1. + (t * 4. + s).sin());
        limb(
            foot + vec2(0., -7.),
            foot + vec2(5. * s - bank * 1.2, -5.),
            boot,
            0x445573,
        );
    }
    for j in -6i32..=6 {
        let u = rib(j as f32 * 6.) - vec2(3., 12.);
        let panel = |x: f32, y: f32, w: f32, h: f32, c| {
            draw_rectangle((u.x + x).round(), (u.y + y).round(), w, h, col(c))
        };
        let (hi, base, lo) = match j.abs() {
            0 | 4 => (0xfff6d5, 0xf5dca5, 0xa27155),
            5 | 6 => (0x79ede4, 0x258e9b, 0x17516b),
            _ => (0xffb452, 0xf2642b, 0xa33229),
        };
        // Inflated cells, recessed intake and a dark stitched trailing edge.
        panel(-1., 0., 8., 17., INK);
        panel(0., -1., 6., 2., INK);
        panel(0., 0., 6., 15., lo);
        panel(0., 1., 5., 11., base);
        panel(1., 1., 4., 3., hi);
        panel(1., 10., 4., 1., hi);
        panel(1., 12., 4., 3., 0x273542);
        panel(1., 12., 3., 1., lo);
    }
    let block = |x: f32, y: f32, w: f32, h: f32, c| {
        draw_rectangle((foot.x + x).round(), (foot.y + y).round(), w, h, col(c))
    };
    block(-5., -14., 10., 10., INK);
    block(-4., -12., 8., 6., theme);
    for s in [-1., 1.] {
        stroke(
            foot + vec2(s * 4., -12.),
            foot + vec2(s * 1., -6.),
            1.5,
            0xfcc052,
        );
    }
    block(-6., -20., 12., 8., INK);
    block(-4., -22., 8., 11., INK);
    block(-5., -19., 10., 6., theme);
    block(-4., -21., 8., 3., theme);
    block(-1., -21., 2., 4., 0xf5f7e4);
    block(-5., -18., 10., 4., INK);
    block(-4., -17., 8., 2., 0x47a9c9);
    block(-3. + bank.round(), -17., 3., 1., 0xc1fcff);
}

pub(super) fn pilot(
    a: &Jumper,
    p: Vec2,
    t: f32,
    v: Vec2,
    skin: crate::hero::HeroSkin,
    spread: f32,
) {
    let theme = [0x6574ab, 0xb15897, 0x419db5, 0x5477ac, 0xb34f40][skin.index()];
    let shade = p + vec2(6., 7.) * (a.altitude / 48.).min(1.);
    draw_ellipse(
        shade.x,
        shade.y,
        9.,
        4.,
        0.,
        Color::new(0.03, 0.09, 0.14, 0.42),
    );
    let foot = p - Vec2::Y * (a.altitude * 0.7).min(14.);
    if a.phase == Phase::Freefall {
        fall(foot - Vec2::Y * 8., a.heading, v, a.bank, t, theme);
    } else {
        canopy(foot, v, a.bank, t, theme, spread);
    }
    if a.guide.is_none() {
        // Subtle heading tick showing mouse-aimed nose direction even when braking.
        let nose = Vec2::from_angle(a.heading);
        let nose_tip = p + nose * 24.;
        stroke(p + nose * 17., nose_tip, 2.6, INK);
        stroke(p + nose * 18., nose_tip, 1.2, 0x8bf9df);
    }
    if v.length_squared() >= 16. * 16. && a.guide.is_none() {
        let f = v.normalize();
        // Separate from the character even when travelling north.
        let tip = p + f * 20. + Vec2::Y * 14.;
        for (w, c) in [(4., INK), (2., 0xffcb66)] {
            for s in [-1., 1.] {
                stroke(tip, tip - f * 5. + f.perp() * s * 4., w, c);
            }
        }
    }
}

#[test]
fn airlift_drift_stops_at_edges_and_wraps_bearing() {
    let mut j = Jumper {
        slot: 0,
        phase: Phase::Freefall,
        xy: [144., 144.],
        velocity: [-165., -165.],
        altitude: 300.,
        elapsed: 3.,
        guide: None,
        heading: 0.,
        bank: 0.,
    };
    let mut last = None;
    assert_eq!(inflation(&mut last, &j), 0.);
    j.phase = Phase::Canopy;
    j.elapsed += 0.17;
    assert!((inflation(&mut last, &j) - 0.5).abs() < 0.001);
    j.elapsed += 0.18;
    assert_eq!(inflation(&mut last, &j), 1.);
    j.phase = Phase::Cabin;
    assert_eq!(inflation(&mut last, &j), 0.);
    j.phase = Phase::Canopy;
    assert_eq!(inflation(&mut last, &j), 1.);
    let size = 384. * 32.;
    assert_eq!(heading(drift(&j, size)), None);
    j.velocity = [165., -165.];
    assert_eq!(heading(drift(&j, size)), Some(90));
    j.xy = [size - 144.; 2];
    j.velocity = [12., 210.];
    assert_eq!(heading(drift(&j, size)), None);
    for i in 0..360 {
        let f = Vec2::from_angle((i as f32 - 90.).to_radians());
        assert_eq!(heading(f * 314.), Some(i));
    }
    assert_eq!(heading(vec2(-0.01, -314.)), Some(0));
    assert_eq!(heading(Vec2::ZERO), None);
}
