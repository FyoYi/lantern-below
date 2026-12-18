//! One terrain key for the lobby, tactical maps and the world.
use crate::editor::delta::art;
use macroquad::prelude::*;
fn rgb(c: u32) -> Color {
    Color::from_hex(c)
}
pub fn swatch(x: i32, y: i32) -> Color {
    rgb(match art(x, y) {
        b'W' => 0x146388,
        b'~' => 0x75d5ce,
        b'=' => 0xffcc72,
        b's' => 0xb3a779,
        b'r' => 0x978362,
        b't' => 0x203f37,
        b'o' | b'k' | b'#' => 0x617376,
        b'H' | b'J' => 0xe29861,
        b'i' | b'd' | b'c' | b'b' => 0x593c34,
        b'f' => 0x888042,
        _ => 0x45654b,
    })
}
pub fn ground(p: IVec2) {
    let a = art(p.x, p.y);
    let x = p.x as f32 * 32.;
    let y = p.y as f32 * 32.;
    let mut seed = (p.x * 541 + p.y * 367) as u32;
    let mut rand = |n: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 9) % n) as f32
    };
    let r = |u: f32, v: f32, w: f32, h: f32, c| draw_rectangle(x + u, y + v, w, h, rgb(c));
    match a {
        b'W' | b'~' => {
            let deep = a == b'W';
            r(0., 0., 32., 32., if deep { 0x175675 } else { 0x488f91 });
            for _ in 0..7 {
                let u = rand(22);
                let v = rand(30);
                r(
                    u,
                    v,
                    rand(7) + 4.,
                    2.,
                    if deep { 0x276e88 } else { 0x79b5a5 },
                );
            }
            r(rand(15), rand(28), 10., 1., 0x9cdadc);
            if !deep {
                for j in 0..3 {
                    let v = 5. + j as f32 * 9.;
                    let u = rand(18);
                    r(u, v + 2., 10., 5., 0x326369);
                    r(u, v, 9., 4., 0xcab88b);
                }
            }
        }
        b'=' => {
            r(0., 0., 32., 32., 0x49382e);
            for j in 0..4 {
                let u = j as f32 * 8.;
                r(u, 0., 7., 32., 0xab7040);
                r(u, 0., 2., 32., 0xd99d55);
                r(u + 3., rand(16), 1., 11., 0x855532);
            }
            for j in [0., 27.] {
                r(0., j, 32., 4., 0x654231);
                r(0., j, 32., 1., 0xffc466);
                r(7., j, 2., 2., 0x272e31);
            }
        }
        b'i' | b'd' | b'c' | b'b' => {
            r(0., 0., 32., 32., 0x3c2b28);
            for j in 0..4 {
                let v = j as f32 * 8.;
                r(
                    0.,
                    v,
                    32.,
                    7.,
                    if rand(3) == 0. { 0x80583d } else { 0x714b36 },
                );
                r(0., v, 32., 1., 0x966545);
                r(rand(18), v + 3., 10., 1., 0x5c3d31);
            }
            if a == b'd' {
                r(0., 0., 32., 32., 0xb8864e);
                for j in [3., 26.] {
                    r(0., j, 32., 2., 0xffcd78);
                }
            } else if p.y % 4 == 0 {
                r(0., 0., 32., 24., 0x5c3930);
                r(0., 3., 32., 17., 0x8b4035);
                r(0., 5., 32., 2., 0xdf9760);
                r(0., 16., 32., 2., 0xdf9760);
            }
        }
        _ => {
            let sand = matches!(a, b's' | b'r');
            r(
                0.,
                0.,
                32.,
                32.,
                if sand {
                    if a == b's' { 0xac9967 } else { 0x8a734f }
                } else if a == b'f' {
                    0x726736
                } else if (p.x / 8 + p.y / 6) % 3 == 0 {
                    0x344f39
                } else {
                    0x385a40
                },
            );
            for _ in 0..11 {
                let u = rand(29);
                let v = rand(29);
                if sand {
                    r(
                        u,
                        v,
                        4.,
                        2.,
                        if rand(2) == 0. { 0xab905f } else { 0x746347 },
                    );
                } else {
                    r(u, v, 3., 2., 0x253e33);
                    r(
                        u + 1.,
                        v - 2.,
                        2.,
                        3.,
                        if a == b'f' { 0xc8af4d } else { 0x68844c },
                    );
                }
            }
            if a == b'f' {
                for j in 0..4 {
                    let u = j as f32 * 8.;
                    r(u, 0., 3., 32., 0x4e4f2e);
                    for v in [4., 14., 24.] {
                        r(u + 3., v, 5., 3., 0xc3993f);
                        r(u + 4., v - 3., 2., 4., 0xf2cf61);
                    }
                }
            }
            if a == b's' {
                for _ in 0..5 {
                    let u = rand(26);
                    let v = rand(22);
                    r(u, v, 2., 10., 0x546638);
                    r(u, v - 4., 3., 6., 0xf6d88c);
                }
            }
        }
    }
}
pub fn wall(p: IVec2) -> bool {
    let x = p.x as f32 * 32.;
    let y = p.y as f32 * 32.;
    let r = |u: f32, v: f32, w: f32, h: f32, c| draw_rectangle(x + u, y + v, w, h, rgb(c));
    match art(p.x, p.y) {
        b't' => {
            r(1., 8., 31., 24., 0x1c342e);
            r(11., 9., 10., 21., 0x543937);
            r(13., 18., 4., 11., 0xab7445);
            for (u, v, w) in [
                (0., 8., 32.),
                (3., -2., 26.),
                (7., -12., 18.),
                (11., -18., 10.),
            ] {
                r(u, v, w, 12., 0x132f2b);
                r(u + 2., v, w - 4., 9., 0x215443);
                r(
                    u + 3.,
                    v,
                    w - 7.,
                    4.,
                    if (p.x + p.y) % 4 == 0 {
                        0x849744
                    } else {
                        0x43845a
                    },
                );
                r(u + 5., v, 4., 2., 0x9ec46b);
            }
        }
        b'H' | b'J' => {
            r(0., -8., 32., 40., 0x2f2629);
            r(1., 7., 30., 22., 0xb9926b);
            r(3., 12., 26., 14., 0x846349);
            for u in [0., 27.] {
                r(u, 0., 5., 32., 0x523330);
                r(u, 0., 1., 30., 0xd1995c);
            }
            for v in [-10., -4., 2.] {
                r(0., v, 32., 6., 0x3b3331);
                for j in 0..4 {
                    let u = j as f32 * 8.;
                    r(
                        u,
                        v,
                        7.,
                        5.,
                        if art(p.x, p.y) == b'H' {
                            0x405767
                        } else {
                            0x994231
                        },
                    );
                    r(u, v, 7., 1., 0xd49460);
                }
            }
            if (p.x + p.y) % 5 == 0 {
                r(10., 10., 12., 16., 0x633422);
                r(11., 12., 10., 11., 0xdf6d28);
                r(13., 13., 6., 8., 0xffdb79);
            }
        }
        b'b' => {
            r(0., 0., 32., 32., 0x392421);
            r(2., 0., 28., 32., 0xa06946);
            r(4., 0., 24., 32., 0x306272);
            r(6., 0., 3., 32., 0x619892);
            if art(p.x, p.y - 1) != b'b' {
                r(6., 2., 20., 11., 0xffdfac);
                r(4., 16., 24., 4., 0xd3a45a);
            } else {
                r(2., 28., 28., 4., 0x6c4330);
            }
        }
        b'o' | b'k' => {
            r(1., 6., 31., 26., 0x2b3d3b);
            r(2., 3., 27., 23., 0x536360);
            r(5., 0., 21., 18., 0x849185);
            r(6., 0., 18., 4., 0xaab4a0);
            r(18., 16., 12., 11., 0x687472);
            r(19., 16., 10., 2., 0x9daba2);
        }
        _ => return false,
    }
    true
}
