//! All horizontal measurements are deck-local world pixels. Vertical offsets
//! point up the screen even when the ship turns. The opaque bases are the
//! exact shot blockers. Draw these before actors so no roof can hide a rider.
use super::*;
use crate::editor::deck::Deck;

struct Yard(Deck);

fn quad(a: Vec2, b: Vec2, c: Vec2, d: Vec2, tint: Color) {
    draw_triangle(a, b, c, tint);
    draw_triangle(a, c, d, tint);
}
fn stroke(a: Vec2, b: Vec2, width: f32, c: u32) {
    draw_line(a.x, a.y, b.x, b.y, width, paint(c));
}

impl Yard {
    fn point(&self, x: f32, y: f32, z: f32) -> Vec2 {
        (self.0.world(vec2(x, y)) - Vec2::Y * z).round()
    }
    fn panel(&self, x: f32, y: f32, w: f32, h: f32, z: f32, c: u32) {
        quad(
            self.point(x, y, z),
            self.point(x + w, y, z),
            self.point(x + w, y + h, z),
            self.point(x, y + h, z),
            paint(c),
        );
    }
    fn tier(&self, r: [f32; 4], z: f32, lift: f32, face: u32, side: u32, roof: u32) {
        let [x, y, w, h] = r;
        let ring = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        for j in 0..4 {
            let (x, y) = ring[j];
            let (u, v) = ring[(j + 1) % 4];
            let a = self.point(x, y, z);
            let b = self.point(u, v, z);
            if b.x >= a.x {
                continue;
            }
            let dz = Vec2::Y * lift;
            quad(
                a,
                b,
                b - dz,
                a - dz,
                paint(if j % 2 == 0 { face } else { side }),
            );
            stroke(a, b, 2., 0x102633);
            stroke(a, a - dz, 1.5, 0x163543);
        }
        self.panel(x, y, w, h, z + lift, 0x18313c);
        self.panel(x + 1., y + 1., w - 2., h - 2., z + lift, roof);
    }
    // Four exposed sides share a continuous ribbon of glass. Visible side
    // selection depends on the camera, not the current travel direction.
    fn gallery(&self, [x, y, w, h]: [f32; 4], z: f32) {
        let ring = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        for j in 0..4 {
            let (x, y) = ring[j];
            let (u, v) = ring[(j + 1) % 4];
            let a = self.point(x, y, z);
            let b = self.point(u, v, z);
            if b.x >= a.x {
                continue;
            }
            let n = (a.distance(b) / 6.).floor() as usize;
            for i in 0..n {
                let p = a.lerp(b, (i as f32 + 0.12) / n as f32);
                let q = a.lerp(b, (i as f32 + 0.88) / n as f32);
                quad(p, q, q - Vec2::Y * 5., p - Vec2::Y * 5., paint(0x102f43));
                stroke(
                    p - Vec2::Y * 4.,
                    q - Vec2::Y * 4.,
                    1.,
                    if i % 3 == 0 { 0x78e4de } else { 0x3186a0 },
                );
            }
        }
    }
    fn mast(&self, x: f32, y: f32, z: f32, h: f32, t: f32) {
        let p = self.point(x, y, z);
        let top = p - Vec2::Y * h;
        stroke(p, top, 3., 0x162f39);
        stroke(p - Vec2::X, top - Vec2::X, 1., 0xffedba);
        let bar = top + Vec2::Y * 7.;
        stroke(bar - Vec2::X * 8., bar + Vec2::X * 8., 2., 0x162f39);
        stroke(bar - Vec2::X * 7., p, 1., 0x263944);
        stroke(bar + Vec2::X * 7., p, 1., 0x263944);
        draw_rectangle(
            top.x - 2.,
            top.y - 2.,
            4.,
            3.,
            paint(if t.fract() < 0.7 { 0xe44729 } else { 0xffe296 }),
        );
    }
    fn bridge(&self, r: [f32; 4], cargo: bool, t: f32) {
        let [x, y, w, h] = r;
        self.tier(r, 0., 10., 0xb5c8c9, 0x73939f, 0xf9f3df);
        self.gallery(r, 2.);
        let mid = [x + 3., y + 4., w - 6., h - 8.];
        self.tier(mid, 10., 10., 0xdce9e4, 0xa0b6ba, 0xfef8de);
        self.gallery(mid, 12.);
        let high = [x + 8., y + 2., w - 12., h - 4.];
        self.tier(high, 20., 9., 0xa1c7c5, 0x708993, 0xfefbe8);
        self.gallery(high, 22.);
        self.panel(x + w - 12., y + 4., 6., h - 8., 29., 0x132c47);
        for i in 0..7 {
            self.panel(
                x + w - 11.,
                y + 6. + i as f32 * (h - 12.) / 7.,
                4.,
                5.,
                29.,
                if i % 2 == 0 { 0x29919f } else { 0x206782 },
            );
        }
        self.panel(x + 11., y + 6., w - 26., h - 12., 29., 0xd3ded6);
        for s in [-1., 1.] {
            let p = self.point(x + 16., s * 15., 31.);
            draw_circle(p.x, p.y, 5., paint(0x35505b));
            draw_circle(p.x, p.y - 2., 4., paint(0xf8f6e4));
            draw_circle(p.x - 1., p.y - 3., 2., WHITE);
            self.panel(
                x + 6.,
                s * (h * 0.5 - 2.) - 1.,
                5.,
                2.,
                29.,
                if s < 0. { 0xff5437 } else { 0x32cc94 },
            );
        }
        self.mast(x + 17., 0., 30., if cargo { 33. } else { 22. }, t);
    }
    fn funnel(&self, x: f32, y: f32, z: f32, t: f32, speed: f32) {
        let p = self.point(x, y, z);
        let q = p - Vec2::Y * 19. - self.0.axis() * 4.;
        for (a, b, w, c) in [
            (p, q, 18., 0x162f3b),
            (p, q, 15., 0xce4229),
            (p.lerp(q, 0.44), p.lerp(q, 0.65), 15., 0xffd487),
            (p.lerp(q, 0.76), q, 17., 0x152937),
        ] {
            stroke(a, b, w, c)
        }
        draw_ellipse(q.x, q.y, 9., 4., 0., paint(0x304c54));
        draw_ellipse(q.x, q.y, 6., 3., 0., paint(0x091f29));
        for j in 0..7 {
            let age = (t * 0.7 + j as f32 / 7.).fract();
            let a = q - self.0.axis() * age * speed * 0.15 - Vec2::Y * (age * 18. + 3.);
            draw_rectangle(
                a.x - 3.,
                a.y - 3.,
                5. + age * 6.,
                4. + age * 6.,
                with_alpha(paint(0xb0c9c6), 0.33 * (1. - age)),
            );
        }
    }
    fn container(&self, r: [f32; 4], i: usize) {
        let [x, y, w, h] = r;
        let (top, shade, rib) = [
            (0xdf5940, 0x732e2e, 0xff8362),
            (0x339997, 0x185260, 0x69c4b5),
            (0xe9a534, 0x884521, 0xffce61),
            (0x3b82a4, 0x25415d, 0x69b1c7),
            (0xe87930, 0x923823, 0xffa458),
        ][i];
        let z = if i % 2 == 0 { 12. } else { 8. };
        self.tier(r, 0., z, shade, 0x1d3949, top);
        for j in 0..((w - 6.) / 4.) as usize {
            let a = x + 3. + j as f32 * 4.;
            self.panel(a, y + 2., 1., h - 4., z, shade);
            self.panel(a + 1., y + 2., 1., h - 4., z, rib);
        }
        self.panel(x + 3., y + 4., 10., 5., z, 0xece4bd);
        self.panel(x + 5., y + 5., 6., 2., z, 0x244252);
        for s in [x + 1., x + w - 3.] {
            self.panel(s, y + 1., 2., h - 2., z, 0x304555);
        }
    }
    fn superstructure(&self, b: &Boat, t: f32, eye: Option<Vec2>) {
        let d = self.0;
        let mut blocks = d.covers().iter().enumerate().collect::<Vec<_>>();
        blocks.sort_by_key(|(_, r)| self.point(r.x + r.w * 0.5, r.y + r.h * 0.5, 0.).y as i32);
        for (i, r) in blocks {
            let rect = [r.x, r.y, r.w, r.h];
            let x = r.x;
            let y = r.y;
            let p = self.point(x, y, 0.);
            let q = self.point(x + r.w, y, 0.);
            let u = self.point(x + r.w, y + r.h, 0.);
            let v = self.point(x, y + r.h, 0.);
            let sh = vec2(4., 5.);
            quad(
                p + sh,
                q + sh,
                u + sh,
                v + sh,
                with_alpha(paint(0x11131a), 0.38),
            );
            // Only the local or explicitly followed character can cause a
            // cutaway. An unseen opponent must not change the ship silhouette.
            let lift = match (d.cargo, i) {
                (true, 5) | (false, 3) => 42.,
                (false, 0) => 36.,
                (true, 6) => 22.,
                _ => 12.,
            };
            let behind = eye.is_some_and(|feet| {
                d.holds(feet)
                    && (1..=6).any(|k| {
                        let test = d.local(feet + Vec2::Y * (lift * k as f32 / 6.));
                        test.x >= x - 4.
                            && test.x <= x + r.w + 4.
                            && test.y >= y - 4.
                            && test.y <= y + r.h + 4.
                    })
            });
            if behind {
                // Keep the footprint, panel seams and raised sill visible.
                self.panel(x, y, r.w, r.h, 0., 0x142e40);
                self.panel(
                    x + 2.,
                    y + 2.,
                    r.w - 4.,
                    r.h - 4.,
                    0.,
                    if d.cargo { 0x405364 } else { 0x617880 },
                );
                for j in 0..((r.w - 6.) / 6.) as usize {
                    self.panel(x + 4. + 6. * j as f32, y + 3., 2., r.h - 6., 0., 0x283f52);
                }
                for (a, b) in [(p, q), (q, u), (u, v), (v, p)] {
                    stroke(a, b, 2., 0xffd778);
                }
                continue;
            }
            match (d.cargo, i) {
                (true, 0..5) => self.container(rect, i),
                (true, 5) | (false, 3) => {
                    self.bridge(rect, d.cargo, t);
                    if d.cargo {
                        self.funnel(-166., 19., 24., t, b.speed);
                    }
                }
                (true, _) => {
                    self.tier(rect, 0., 6., 0x556d70, 0x304251, 0xe8b64b);
                    self.panel(x + 3., y + 3., r.w - 6., r.h - 6., 6., 0x5d7576);
                    for dy in [-11., 11.] {
                        let p = self.point(x + 12., dy, 6.);
                        draw_circle(p.x, p.y, 7., paint(0x172c3c));
                        draw_circle(p.x, p.y - 2., 5., paint(0xcaa876));
                        draw_circle(p.x, p.y - 2., 3., paint(0x344554));
                    }
                    self.mast(x + 8., 0., 7., 24., t);
                }
                (false, 0) => {
                    self.tier(rect, 0., 11., 0xcdd8ce, 0x8aa5ad, 0xfff9e3);
                    self.gallery(rect, 3.);
                    let upper = [x + 4., y + 4., r.w - 8., r.h - 8.];
                    self.tier(upper, 11., 8., 0x4189a0, 0x295060, 0xfffcf1);
                    self.gallery(upper, 12.);
                    self.panel(x + 7., y + 7., r.w - 14., r.h - 14., 19., 0xb7c8be);
                    for dx in [18., 47.] {
                        self.funnel(x + dx, 0., 19., t, b.speed);
                    }
                }
                (false, 1..3) => {
                    self.tier(rect, 0., 7., 0x8397a0, 0x425969, 0xe2ded0);
                    for j in 0..5 {
                        self.panel(x + 3., y + 3. + 4. * j as f32, r.w - 6., 2., 7., 0x446471);
                    }
                }
                (false, _) => {
                    self.tier(rect, 0., 9., 0x9cb7bb, 0x697e86, 0xfff9de);
                    self.gallery(rect, 2.);
                    self.panel(x + 4., y + 4., r.w - 8., r.h - 8., 9., 0x396076);
                    for k in 0..5 {
                        self.panel(x + 6. + k as f32 * 7., y + 6., 5., r.h - 12., 9., 0x69b4b5);
                    }
                }
            }
        }
    }
    fn wash(&self, b: &Boat, t: f32) {
        let k = (b.speed / 180.).min(1.);
        if k < 0.01 {
            return;
        }
        let sign = if b.back { -1. } else { 1. };
        let bow = if b.back {
            198.
        } else if self.0.cargo {
            226.
        } else {
            234.
        };
        let stern = if b.back {
            226.
        } else if self.0.cargo {
            198.
        } else {
            213.
        };
        for side in [-1., 1.] {
            // Start outside the shaded waterline. Two broken crests fan
            // away from the stem, following the curve of the actual hull.
            let forward = self.0.axis() * sign;
            let outward = self.0.axis().perp() * side;
            let line = |x: f32| {
                self.point(sign * x, side * self.width(sign * x), -9.)
                    + Vec2::Y * (outward.y.max(0.) * 10.)
            };
            for j in 0..32 {
                let u = (j as f32 / 32. + t * 1.2).fract();
                let x = bow - u * 91.;
                let shift = forward * (9. * (1. - u)) + outward * (3. + u * 18. * k);
                let p = line(x) + shift;
                let q = line(x - 6.) + shift;
                let alpha = (1. - u * u) * k;
                draw_line(
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    8.,
                    with_alpha(paint(0x39a6bd), 0.51 * alpha),
                );
                draw_line(
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    2. + (j % 3) as f32,
                    with_alpha(paint(0xd7fff5), 0.91 * alpha),
                );
                let r = p + outward * (5. + (u * 25. + side + t * 7.).sin() * 4.);
                draw_rectangle(r.x, r.y, 3., 2., with_alpha(WHITE, alpha));
            }
            for j in 0..78 {
                let u = (j as f32 * 0.618034 + t * 0.52).fract();
                let x = bow - u * (bow + stern);
                let a = self.width(sign * x);
                let w = (u * 9.).min(1.);
                let wave = (u * 63. + t * 4. + side).sin();
                let spray = if u < 0.22 { 1. } else { 0.54 };
                let p = self.point(
                    sign * x,
                    side * (a + 2. + k * w * (8. + 4. * wave)),
                    -10. - outward.y.max(0.) * 10.,
                );
                let q = self.point(
                    sign * (x - 7.),
                    side * (self.width(sign * (x - 7.)) + 4. + k * w * (9. + 4. * wave)),
                    -10. - outward.y.max(0.) * 10.,
                );
                draw_line(
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    1. + (j % 4) as f32,
                    with_alpha(paint(0xb9f4ea), k * spray * 0.85),
                );
                if j % 2 == 0 {
                    let b = p + self.0.axis().perp() * side * (4. + wave * 5.);
                    draw_rectangle(b.x, b.y, 2., 2., with_alpha(WHITE, k * 0.76));
                }
            }
            for j in 0..36 {
                let u = (t * 1.4 + j as f32 / 36.).fract();
                let x = -stern - u * k * 115.;
                let y = side * (23. + u * 26. + (u * 33. + side + t).sin() * 5.);
                let p = self.point(x * sign, y, -8.);
                let q = p - self.0.axis() * sign * (3. + u * 14.);
                draw_line(
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    3. + (j % 5) as f32,
                    with_alpha(paint(0xaff9ee), k * (1. - u) * 0.6),
                );
            }
        }
    }
    fn width(&self, x: f32) -> f32 {
        let h = self.0.hull();
        for pair in h[..h.len() / 2].windows(2) {
            let [(a, b), (c, d)] = [pair[0], pair[1]];
            if x <= c {
                return -b - (d - b) * ((x - a) / (c - a)).max(0.);
            }
        }
        5.
    }
    fn hull(&self, b: &Boat) {
        let h = self.0.hull();
        let cargo = self.0.cargo;
        let color = if cargo { 0x315461 } else { 0xfffae6 };
        let deck = if cargo { 0x48666a } else { 0xbe8753 };
        let fill = |scale: f32, dy: f32, c: u32| {
            for j in 0..h.len() {
                let p = |k: usize| {
                    let (x, y) = h[k % h.len()];
                    // The raised bow turns inward at the waterline. Taper
                    // its shadow too, leaving the narrowest quay visibly wet.
                    let taper = ((x.abs() - 132.) / 66.).clamp(0.,1.);
                    let s = scale - (scale - 1.).max(0.) * taper;
                    self.point(x * s, y * s, -dy * (1. - 0.55 * taper))
                };
                draw_triangle(self.0.pos() + Vec2::Y * dy, p(j), p(j + 1), paint(c));
            }
        };
        fill(1.018, 18., 0x123b4b);
        fill(1.007, 15., 0x091e32);
        fill(1., 12., if cargo { 0xbc432b } else { 0x183754 });
        fill(1., 8., if cargo { 0x163743 } else { 0xb3c8c7 });
        fill(1., 1., 0x112733);
        fill(1., 0., color);
        fill(0.962, 0., if cargo { 0xc67f38 } else { 0x415768 });
        fill(0.947, 0., deck);
        // Follow the taper with individual plank ends. The two forward
        // mooring capstans and hawse runs frame a clear line to the bow.
        let mut y: f32 = if cargo { -65. } else { -70. };
        while y < 72. {
            let mut x0: f32 = -209.;
            let mut x1: f32 = 228.;
            while x0 < 0. && self.width(x0 / 0.94) * 0.94 < y.abs() + 1. {
                x0 += 2.;
            }
            while x1 > 0. && self.width(x1 / 0.94) * 0.94 < y.abs() + 1. {
                x1 -= 2.;
            }
            x0 = x0.max(if cargo { -185. } else { -199. });
            self.panel(
                x0,
                y,
                x1 - x0,
                1.,
                0.,
                if cargo { 0x324c55 } else { 0x94653f },
            );
            let n = ((x1 - x0) / 53.) as i32;
            for j in 0..n {
                let x = x0 + 17. + j as f32 * 53. + (y * 2.).rem_euclid(31.);
                self.panel(
                    x,
                    y + 1.,
                    1.,
                    if cargo { 12. } else { 4. },
                    0.,
                    if cargo { 0x648186 } else { 0xa9734b },
                );
            }
            y += if cargo { 13. } else { 5. };
        }
        for s in [-1., 1.] {
            for j in 0..2 {
                let x = -182. + j as f32 * 349.;
                let p = self.point(x, s * 22., 1.);
                let q = self.point(x + x.signum() * 15., s * 29., 1.);
                stroke(p, q, 3., 0x21343d);
                draw_circle(p.x, p.y, 5., paint(0x1b353f));
                draw_circle(p.x, p.y - 2., 3., paint(0xa6c0b9));
                draw_circle(p.x, p.y - 2., 1.5, paint(0x243a43));
            }
            if cargo {
                for k in -15i32..=12 {
                    if k.abs() < 4 && b.ramp() > 0. && s * (self.0.local(b.gate()).y) > 0. {
                        continue;
                    }
                    self.panel(k as f32 * 10., s * 67. - 2., 6., 4., 0., 0xf9bc4a);
                }
            } else {
                self.panel(-139., s * 56., 251., 2., 0., 0xffd9a0);
                for x in [-122., -68., 70.] {
                    let y = 66. * s;
                    self.panel(x - 19., y - 6., 38., 12., 0., 0x304451);
                    for dx in [-13., 13.] {
                        self.panel(x + dx - 1., y - 9., 3., 18., 0., 0xf5f0de);
                    }
                    for (w, v, c) in [
                        (28., 12., 0xe8602a),
                        (34., 7., 0xf78034),
                        (24., 7., 0xffc26f),
                        (19., 6., 0xc94a27),
                    ] {
                        self.panel(x - w / 2., y - v / 2., w, v, 3., c);
                    }
                    for dx in [-7., 6.] {
                        self.panel(x + dx, y - 4., 2., 8., 3., 0xffeed4);
                    }
                }
            }
        }
        for j in 0..h.len() {
            let (x, y) = h[j];
            let (u, v) = h[(j + 1) % h.len()];
            let a = self.point(x, y, -4.);
            let z = self.point(u, v, -4.);
            if z.x >= a.x {
                continue;
            }
            let n = (a.distance(z) / 11.) as i32;
            for i in 0..n {
                let p = a.lerp(z, (i as f32 + 0.5) / n as f32);
                draw_rectangle(p.x - 2., p.y - 2., 4., 4., paint(0x081f30));
                draw_rectangle(
                    p.x - 1.,
                    p.y - 1.,
                    2.,
                    2.,
                    paint(if cargo { 0xcb7e38 } else { 0x73b8c3 }),
                );
            }
        }
    }
}
pub(super) fn draw(b: &Boat, t: f32, eye: Option<Vec2>) {
    let yard = Yard(b.deck());
    yard.wash(b, t);
    yard.hull(b);
    yard.superstructure(b, t, eye);
}
