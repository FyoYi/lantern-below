//! Static, world-aligned pixel art. Raised furnishings are painted by the
//! destructible-cover pass. Flat details always precede actors and loot.
use super::*;
use crate::editor::{board::Board, delta};
const INK: u32 = 0x34242a;
const OAK: u32 = 0x89492e;
const HONEY: u32 = 0xc48143;
const SUN: u32 = 0xf0bd72;
const LINEN: u32 = 0xffe5b9;
const SEA: u32 = 0x32616a;
const JADE: u32 = 0x65aaa0;
const RED: u32 = 0xad4336;
#[derive(Clone, Copy)]
struct Art(i32, i32);
impl Art {
    fn at(self, x: i32, y: i32) -> Self {
        Self(self.0 + x, self.1 + y)
    }
    fn r(self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        draw_rectangle(
            (self.0 + x) as f32,
            (self.1 + y) as f32,
            w as f32,
            h as f32,
            rgb(c),
        )
    }
    fn shade(self, w: i32, h: i32) {
        draw_rectangle(
            (self.0 + 2) as f32,
            (self.1 + 4) as f32,
            w as f32,
            h as f32,
            Color::new(0.09, 0.05, 0.09, 0.42),
        )
    }
    fn oval(self, w: i32, h: i32, c: u32) {
        self.r(4, 0, w - 8, h, c);
        self.r(2, 1, w - 4, h - 2, c);
        self.r(0, 3, w, h - 6, c)
    }
    fn wood(self, w: i32, h: i32) {
        self.shade(w, h);
        self.r(0, 0, w, h, INK);
        self.r(2, 2, w - 4, h - 5, OAK);
        for y in (2..h - 5).step_by(6) {
            self.r(2, y, w - 4, 4, HONEY);
            self.r(2, y, w - 4, 1, SUN)
        }
    }
    fn lantern(self) {
        self.r(4, -6, 4, 6, INK);
        self.r(0, 0, 12, 15, INK);
        self.r(2, 2, 8, 10, 0xd56329);
        self.r(3, 3, 6, 7, 0xffc63a);
        self.r(5, 3, 2, 7, LINEN);
        for y in [1, 12] {
            self.r(1, y, 10, 1, SUN)
        }
    }
    fn barrel(self) {
        self.shade(21, 24);
        self.oval(21, 24, INK);
        self.at(2, 1).oval(17, 21, OAK);
        for i in [3, 7, 12, 16] {
            self.r(i, 7, 2, 13, HONEY)
        }
        for y in [10, 17] {
            self.r(1, y, 19, 3, 0x374044);
            self.r(3, y, 12, 1, 0x949880)
        }
        self.at(1, 0).oval(19, 10, SUN);
        self.at(3, 1).oval(15, 8, OAK);
        self.r(5, 3, 10, 2, HONEY);
        self.r(12, 5, 3, 2, INK)
    }
    fn parcel(self, w: i32, h: i32, c: u32) {
        self.shade(w, h);
        self.r(0, 0, w, h, INK);
        self.r(2, 2, w - 4, h - 4, OAK);
        self.r(2, 2, w - 4, h - 8, c);
        self.r(3, 2, w - 6, 2, SUN);
        for x in [5, w - 8] {
            self.r(x - 1, 1, 4, h - 2, 0x603c2b);
            self.r(x, 2, 2, h - 4, 0xe8c280)
        }
        self.r(1, h / 2, w - 2, 2, LINEN);
        self.r(w / 2 - 2, h / 2 - 2, 5, 5, OAK);
        self.r(w / 2 - 1, h / 2 - 1, 3, 3, SUN);
    }
    fn page(self) {
        self.r(0, 2, 16, 13, OAK);
        self.r(1, 0, 15, 13, 0xe5c189);
        self.r(1, 0, 14, 11, LINEN);
        for j in 0..3 {
            self.r(3, 2 + j * 3, 9 - 2 * j, 1, 0x906543)
        }
        self.r(11, 8, 3, 3, RED)
    }
    fn desk(self) {
        self.wood(32, 26);
        self.at(3, 5).page();
        self.r(21, 12, 8, 8, INK);
        self.r(23, 12, 4, 2, 0x91b6aa);
        for i in 0..7 {
            self.r(23 + i, 11 - i * 2, 2, 3, LINEN);
            if i > 2 {
                self.r(24 + i, 11 - i * 2, 3, 2, 0xa6c9bf)
            }
        }
        self.r(3, 21, 26, 3, OAK);
        self.r(13, 21, 5, 2, SUN)
    }
    fn shelf(self, med: bool) {
        self.wood(32, 36);
        for j in [3, 17] {
            self.r(2, j, 28, 12, INK);
            if med {
                for (i, c) in [JADE, LINEN, 0x8ca885, 0xca7752].into_iter().enumerate() {
                    let x = 4 + i as i32 * 6;
                    self.r(x, j + 5, 5, 6, c);
                    self.r(x + 1, j + 2, 3, 3, c);
                    self.r(x + 1, j + 1, 3, 2, HONEY);
                    self.r(x + 1, j + 7, 3, 2, LINEN)
                }
            } else {
                for (i, c) in [RED, HONEY, SEA, 0x77824a, 0xb3734e, 0x995250, JADE]
                    .into_iter()
                    .enumerate()
                {
                    let x = 3 + i as i32 * 4;
                    let v = (i as i32 + j) % 4;
                    self.r(x, j + v, 3, 11 - v, c);
                    self.r(x, j + v + 2, 3, 1, SUN);
                    self.r(x, j + 9, 2, 1, LINEN)
                }
            }
        }
        self.r(2, 30, 28, 2, SUN)
    }
    fn blanket(self, c: u32, med: bool) {
        self.r(0, 0, 30, 32, INK);
        self.r(2, 1, 26, 30, c);
        self.r(2, 2, 3, 29, 0x25424d);
        self.r(24, 2, 3, 29, JADE);
        for y in [4, 25] {
            self.r(1, y, 28, 2, if med { LINEN } else { SUN });
        }
        if med {
            self.r(9, 12, 12, 5, LINEN);
            self.r(13, 8, 4, 13, LINEN)
        } else {
            for i in -4i32..=4 {
                let w = 5 - i.abs();
                self.r(15 - w, 14 + i * 2, w * 2, 2, SUN)
            }
            self.r(13, 12, 4, 6, RED)
        }
        self.r(-1, 29, 32, 4, HONEY);
        self.r(-1, 29, 32, 1, SUN)
    }
    fn hearth(self) {
        self.r(10, -8, 12, 14, INK);
        self.r(13, -8, 5, 12, 0x6b6156);
        self.wood(32, 30);
        self.r(2, 3, 28, 24, 0x494043);
        for x in [2, 24] {
            for y in [5, 12, 19] {
                self.r(x, y, 6, 6, 0x938177);
                self.r(x, y, 5, 2, 0xc2a087)
            }
        }
        self.r(8, 6, 16, 20, 0x291f24);
        for (x, h) in [(9, 10), (13, 16), (17, 7), (20, 12)] {
            self.r(x, 25 - h, 3, h, 0xd54122);
            self.r(x, 29 - h, 3, h - 4, 0xff9c27)
        }
        self.r(13, 19, 6, 5, 0xffed87);
        self.r(1, 0, 30, 4, HONEY);
        self.r(2, 0, 27, 1, SUN)
    }
    fn mug(self) {
        self.r(0, 2, 10, 8, INK);
        self.r(1, 1, 6, 8, HONEY);
        self.r(2, 4, 2, 5, SUN);
        self.r(0, 0, 8, 3, LINEN);
        self.r(1, -1, 4, 2, LINEN);
        self.r(7, 4, 2, 3, SUN)
    }
    fn plant(self, flower: u32) {
        self.r(4, 9, 12, 8, OAK);
        self.r(3, 9, 14, 3, HONEY);
        self.r(5, 12, 3, 4, 0xcc7042);
        for (x, y) in [(0, 3), (10, 1), (6, -4), (14, 5), (4, 5)] {
            self.r(x, y, 6, 5, 0x305738);
            self.r(x + 1, y, 5, 2, 0x8ba54c);
            self.r(x + 2, y - 2, 3, 3, flower)
        }
    }
    fn net(self) {
        for i in 0..12 {
            for j in 0..6 {
                let x = i * 4;
                let y = j * 7 + (i % 2) * 3;
                self.r(x, y, 4, 1, 0x9baf8d);
                self.r(x, y + 1, 1, 3, 0x688883);
            }
            if i % 2 == 0 {
                self.r(i * 4, -2, 5, 4, if i % 4 == 0 { 0xd77143 } else { LINEN })
            }
        }
    }
    fn coil(self) {
        for i in [0, 3, 6] {
            self.at(i, i).oval(28 - 2 * i, 22 - 2 * i, 0xd2a05e);
            self.at(i + 2, i + 2).oval(24 - 2 * i, 18 - 2 * i, 0x6c4832)
        }
        self.r(12, 9, 18, 2, SUN);
        self.r(27, 11, 3, 5, SUN)
    }
}
fn is_bed(x: i32, y: i32, u: i32) -> bool {
    u <= 3 || (u == 4 && (1..4).all(|j| delta::art(x + j, y + 1) != b'b'))
}
pub fn furniture(p: IVec2) {
    let a = Art(p.x * 32, p.y * 32);
    let Some((i, &(x, y, w, _))) = delta::map()
        .homes
        .iter()
        .enumerate()
        .find(|(_, (x, y, w, h))| p.x >= *x && p.y >= *y && p.x < x + w && p.y < y + h)
    else {
        a.parcel(30, 30, HONEY);
        return;
    };
    let u = p.x - x;
    let top = p.y == y + 1;
    match i % 5 {
        0 | 3 if top && is_bed(x, y, u) => {
            a.wood(32, 32);
            a.r(2, 4, 28, 28, 0xc9b28d);
            a.at(4, 5).oval(24, 13, LINEN);
            a.r(5, 15, 21, 2, 0xdbbb92);
            a.r(2, 19, 28, 13, if i % 5 == 3 { JADE } else { SEA });
            a.r(2, 19, 28, 4, LINEN);
            a.r(5, 24, 2, 8, 0x56908f)
        }
        0 if top && u == w - 2 => a.hearth(),
        0 => {
            a.wood(32, 28);
            a.r(3, 17, 26, 8, OAK);
            a.r(12, 19, 7, 2, SUN);
            a.at(5, -2).lantern();
            a.at(19, 6).r(0, 0, 9, 8, RED)
        }
        1 if top && u != w - 2 || !top && u == 1 => a.at(0, -5).shelf(false),
        1 => a.at(0, 3).desk(),
        2 if top && u < w - 2 => {
            a.wood(32, 29);
            a.at(6, 6).mug();
            a.at(21, 10).mug();
            a.r(2, 22, 28, 3, OAK)
        }
        2 => a.at(5, 3).barrel(),
        3 if top && u == w - 2 => a.at(0, -4).shelf(true),
        3 => {
            a.wood(32, 29);
            a.r(2, 1, 28, 21, LINEN);
            a.r(13, 4, 6, 15, RED);
            a.r(8, 9, 16, 5, RED);
            a.r(12, 24, 8, 2, SUN)
        }
        _ if u == w - 2 => a.at(5, 3).barrel(),
        _ => a
            .at(1, 1)
            .parcel(30, 28, if u == 1 { HONEY } else { 0x968250 }),
    }
}
impl Art {
    fn feast(self) {
        for (x, y) in [(14, -12), (14, 32), (-12, 10), (42, 10)] {
            let a = self.at(x, y);
            a.oval(18, 16, INK);
            a.at(2, 2).oval(14, 12, HONEY);
            a.r(5, 4, 8, 8, RED);
            a.r(4, 6, 10, 2, SUN)
        }
        self.oval(48, 36, 0x4b2925);
        self.at(2, 1).oval(44, 32, 0xbf7343);
        self.r(15, 1, 18, 32, RED);
        for x in [17, 29] {
            self.r(x, 2, 2, 29, SUN)
        }
        self.at(13, 8).oval(22, 15, LINEN);
        self.at(16, 10).oval(16, 11, OAK);
        for i in 0..3 {
            self.r(17 + 5 * i, 12 - i, 3, 6, 0xea9b47)
        }
        self.at(4, 6).mug();
        self.at(34, 19).mug()
    }
    fn rug(self, w: i32, h: i32, c: u32) {
        for i in (0..w).step_by(5) {
            self.r(i, -3, 2, h + 6, 0xb89661)
        }
        self.r(0, 0, w, h, c);
        for y in [3, h - 5] {
            self.r(0, y, w, 2, 0xe0ac64)
        }
        for x in (4..w - 4).step_by(12) {
            for j in -2i32..=2 {
                let k = 2 - j.abs();
                self.r(x - k, h / 2 + j * 2, 2 * k + 2, 2, 0xc89357)
            }
        }
    }
    fn reading_chart(self) {
        self.r(0, 2, 61, 42, 0x583827);
        self.r(1, 1, 59, 39, 0xd0a469);
        self.r(4, 3, 53, 35, 0xecd099);
        for j in 0i32..12 {
            let x = 22 + ((j * 4) % 14 - 7).abs();
            self.r(x, 3 + j * 3, 6, 3, 0x659296);
            self.r(x + 4, 4 + j * 3, 2, 1, 0x9fc3af);
            self.r(8 + j % 3 * 4, 6 + j * 2, 3, 2, 0x999051)
        }
        for x in [0, 56] {
            self.r(x, -2, 6, 46, 0xa57546);
            self.r(x + 1, -2, 3, 44, LINEN)
        }
        for j in 0..6 {
            self.r(44 - j, 6 + 2 * j, 2 * j + 1, 2, RED);
            self.r(44, 6 + 2 * j, j + 1, 2, OAK)
        }
        for y in [26, 30, 34] {
            self.r(36, y, 13, 1, OAK)
        }
    }
    fn room(self, b: &Board, i: usize, x: i32, y: i32, w: i32, h: i32) {
        let right = (w - 1) * 32;
        let lower = (h - 2) * 32;
        let dy = (x * 3 + y * 7) % 17;
        let color = [0x296473, 0x8e4334, 0x575a74, 0x486348][(i / 5 + x as usize) % 4];
        for u in 1..w - 1 {
            let tile = ivec2(x + u, y + 1);
            if delta::art(tile.x, tile.y) != b'b' || !b.wall(tile) {
                continue;
            }
            let a = self.at(u * 32, 64);
            match i % 5 {
                0 | 3 if is_bed(x, y, u) => {
                    a.at(1, -2)
                        .blanket(if i % 5 == 3 { JADE } else { color }, i % 5 == 3);
                    if i % 5 == 0 {
                        a.at(0, 42).rug(49, 25, color);
                        for x in [9, 20] {
                            a.r(x, 49, 7, 12, INK);
                            a.r(x, 49, 7, 7, 0xc9854c);
                            a.r(x, 51, 7, 2, LINEN)
                        }
                    } else {
                        let rail = a.at(38, -26);
                        rail.r(0, 0, 4, 76, 0x394f53);
                        rail.r(0, 0, 2, 76, LINEN);
                        for j in 0..8 {
                            rail.r(2, j * 8, 10 + j % 3, 9, SEA);
                            rail.r(2, j * 8, 8, 6, JADE);
                            rail.r(3, j * 8, 8, 2, 0xc1e2cc)
                        }
                        rail.r(-3, 71, 10, 5, 0x42575a)
                    }
                }
                0 if u == w - 2 => {
                    for x in 0..3 {
                        for y in 0..2 {
                            a.r(-14 + x * 15, y * 12, 14, 11, 0x514343);
                            a.r(-14 + x * 15, y * 12, 14, 2, 0x917266)
                        }
                    }
                    for j in 0..4 {
                        a.r(-13 + j * 8, 9 + j % 2 * 4, 3, 2, 0xec8135)
                    }
                    a.at(-27, -14).plant(0xffc15d)
                }
                1 if u == w - 2 => {
                    a.at(-34, -25).wood(36, 23);
                    a.at(-27, -22).page();
                    a.at(-8, 5).page();
                    a.at(-22, 14).page()
                }
                2 if u < w - 2 => {
                    a.at(0, -32).wood(32, 29);
                    for x in [7, 21] {
                        a.r(x, -13, 5, 8, SEA);
                        a.r(x + 1, -18, 3, 5, JADE)
                    }
                }
                3 if u == w - 2 => {
                    a.at(-23, -13).plant(0xf4e187);
                    a.at(-13, 8).page()
                }
                4 if u == 1 => {
                    a.at(2, 2).parcel(36, 25, 0xba8a5b);
                    a.at(34, -14).parcel(23, 22, 0x8d844d)
                }
                _ => (),
            }
        }
        match i % 5 {
            0 => {
                // Hearth light and a fan of braided wool in front of the fire.
                let fire = self.at(right - 40, 70);
                for j in 0..6 {
                    draw_rectangle(
                        (fire.0 - 55 + j * 8) as f32,
                        (fire.1 - 23 + j * 2) as f32,
                        (95 - 8 * j) as f32,
                        (106 - 12 * j) as f32,
                        Color::new(1., 0.55, 0.12, 0.045),
                    )
                }
                let wool = self.at(right - 116, 113 + dy);
                for (j, col) in [0x482d28, 0xb7653b, 0xe3ac63, 0x874132, 0xce8342, 0x893e36]
                    .into_iter()
                    .enumerate()
                {
                    let d = j as i32 * 4;
                    wool.at(d, d).oval(86 - 2 * d, 52 - 2 * d, col)
                }
                wool.at(34, 19).oval(18, 13, SUN);
                self.at(right - 74, lower - 66 - dy).rug(70, 34, color);
                self.at(right - 64, lower - 64 - dy).plant(0xffaa62);
                self.at(right - 38, lower - 60 - dy).page();
                self.at(37, lower - 18).plant(0xf3bb75);
            }
            1 => {
                let a = self.at(38, 108 + dy);
                a.rug(58, 64, color);
                a.at(6, 10).desk();
                a.at(31, 30).page();
                a.at(12, 42).page();
                let desk = self.at(right - 121, 139 + dy);
                desk.reading_chart();
                desk.at(-12, 31).page();
                let scroll = self.at(right - 54, 146 + dy);
                for j in 0..4 {
                    scroll.r(j * 10, 3 * (j % 2), 9, 32, 0xc89962);
                    scroll.r(j * 10 + 2, 3 * (j % 2), 5, 32, LINEN);
                    scroll.r(j * 10, 13, 9, 4, RED)
                }
                self.at(right - 35, 89 + dy).plant(0xe2be79)
            }
            2 => {
                // The counter cloth runs between the actual bar sections.
                let bar = self.at(33, 40);
                bar.wood(95, 22);
                for x in [37, 46, 56] {
                    bar.r(x, 3, 7, 13, 0x224b44);
                    bar.r(x + 2, -3, 3, 7, SEA);
                    bar.r(x + 1, 8, 5, 4, LINEN);
                    bar.r(x + 1, -4, 5, 2, SUN)
                }
                for j in 0..3 {
                    let a = self.at(40 + 32 * j, 67);
                    a.oval(19, 16, INK);
                    a.at(2, 2).oval(15, 12, RED);
                    a.r(4, 3, 11, 2, SUN)
                }
                self.at(50, 132 + dy).feast();
                self.at(right - 75, 104 + dy).feast();
                if h >= 12 {
                    self.at(right - 92, lower - 95).feast()
                }
                self.at(right - 58, 47).barrel();
                self.at(right - 40, 61).barrel()
            }
            3 => {
                // Fold-out treatment pallet with a linen bolster and privacy track.
                let cot = self.at(right - 158, 104 + dy);
                cot.r(0, 0, 74, 38, 0x445e60);
                cot.r(2, 2, 70, 34, 0xc6cec0);
                cot.r(5, 4, 47, 30, JADE);
                cot.r(9, 4, 3, 30, SEA);
                cot.at(55, 5).oval(14, 28, LINEN);
                cot.r(23, 17, 16, 5, LINEN);
                cot.r(29, 11, 5, 16, LINEN);
                cot.r(-3, -15, 81, 4, 0x364f51);
                for j in 0..9 {
                    cot.r(8 * j, -13, 8, 10 + j % 2 * 2, SEA);
                    cot.r(8 * j, -12, 5, 8, JADE);
                    cot.r(8 * j, -12, 2, 7, 0xcce0cc)
                }
                cot.at(38, 40).page();
                for y in [96, lower - 42] {
                    let a = self.at(right - 68, y);
                    a.r(0, 0, 64, 3, SEA);
                    a.r(0, 5, 64, 1, SEA);
                }
                let a = self.at(right - 54, 115 + dy);
                a.r(-3, -3, 33, 33, SEA);
                a.r(0, 0, 27, 27, 0xbbbda2);
                a.r(10, 3, 7, 21, RED);
                a.r(3, 10, 21, 7, RED);
                for u in (2..w - 3).step_by(2) {
                    self.r(u * 32, lower - 9, 32, 2, SEA)
                }
                self.at(38, lower - 43).plant(0xffeee1)
            }
            _ => {
                let a = self.at(right - 68, 80 + dy);
                a.net();
                a.at(20, 31).coil();
                let gear = self.at(36, 135 + dy);
                gear.coil();
                gear.at(20, 13).barrel();
                gear.at(41, 3).barrel();
                gear.at(2, 26).parcel(24, 22, 0xab824e);
                gear.at(53, 30).parcel(36, 27, 0x968357);
                for j in 0..4 {
                    let a = self.at(45 + j * 5, lower - 85 + j * 5);
                    a.r(0, 0, 3, 61, 0x543525);
                    a.r(1, 0, 1, 58, SUN);
                    a.r(-2, 40, 7, 18, HONEY)
                }
                for j in 0..2 {
                    self.at(right - 46 - j * 26, lower - 30).barrel()
                }
            }
        }
    }
    fn garden(self) {
        for j in 0..2 {
            let a = self.at(0, j * 24);
            a.r(0, 0, 88, 19, 0x65442e);
            a.r(1, 17, 86, 2, HONEY);
            for k in 0..6 {
                let p = a.at(3 + 14 * k, 3 + (k + j) % 2 * 3);
                p.oval(12, 10, 0x344d2e);
                p.r(3, 0, 6, 9, 0x6b923a);
                p.r(0, 1, 5, 4, 0xaeba52);
                p.r(7, 3, 5, 3, 0x94b547);
                p.r(5, 6, 4, 4, if j == 0 { 0xcd713d } else { 0xe0ce77 })
            }
        }
        for j in 0..9 {
            self.r(j * 10, -10, 5, 12, OAK);
            self.r(j * 10, -10, 5, 3, SUN)
        }
        self.r(0, -6, 87, 3, HONEY)
    }
    fn well(self) {
        self.shade(42, 36);
        self.oval(42, 36, 0x4f4440);
        self.oval(42, 26, 0xaaa18a);
        self.at(5, 3).oval(32, 19, INK);
        self.at(8, 8).oval(26, 12, SEA);
        for i in 0i32..5 {
            self.r(3 + i * 8, 24 - i.abs_diff(2) as i32, 6, 8, 0x867765)
        }
        for x in [2, 34] {
            self.r(x, -14, 5, 32, OAK);
            self.r(x, -14, 2, 32, SUN)
        }
        self.r(0, -7, 42, 4, INK);
        self.r(18, -7, 8, 5, HONEY);
        self.r(21, -3, 2, 19, SUN);
        for i in 0..6 {
            self.r(
                3 - i,
                -25 + 2 * i,
                36 + 2 * i,
                3,
                if i % 2 == 0 { RED } else { 0xce6943 },
            )
        }
        self.r(-2, -13, 46, 3, INK)
    }
    fn awning(self, c: u32) {
        self.at(0, 15).wood(83, 29);
        for j in 0..4 {
            let a = self.at(4 + j * 19, 22);
            a.r(0, 0, 17, 15, OAK);
            for k in 0..5 {
                a.r(
                    2 + k % 3 * 5,
                    2 + k / 3 * 6,
                    4,
                    5,
                    [0xbe4a36, 0xe9b841, 0x87a24b, 0xd9813c][j as usize],
                );
                a.r(2 + k % 3 * 5, 2 + k / 3 * 6, 3, 1, LINEN)
            }
        }
        for x in [1, 77] {
            self.r(x, -4, 5, 43, INK);
            self.r(x, -4, 2, 43, HONEY)
        }
        for j in 0..9 {
            let x = j * 9;
            let col = if j % 2 == 0 { c } else { LINEN };
            self.r(x, -6, 10, 24, INK);
            self.r(x, -5, 9, 20, col);
            self.r(x + 1, 14, 7, 3, col);
            self.r(x, 9, 9, 2, 0xd29862);
            self.r(x, -4, 9, 2, SUN)
        }
        self.at(-6, 11).lantern()
    }
    fn boat(self) {
        for j in 0..24 {
            let w = (12 - (j - 12i32).abs()).min(7) * 2;
            self.r(17 - w, j * 4 + 4, w * 2 + 4, 4, 0x1d4853);
            self.r(15 - w, j * 4, w * 2 + 4, 4, INK);
            self.r(16 - w, j * 4, w * 2 + 2, 4, SUN);
            if w > 4 {
                self.r(19 - w, j * 4, w * 2 - 4, 4, OAK)
            }
        }
        for y in [24, 46, 68] {
            self.r(5, y, 24, 6, HONEY);
            self.r(5, y, 24, 2, SUN)
        }
        self.at(4, 31).coil();
        for j in 0..18 {
            self.r(6 + j, 13 + j * 4, 3, 5, 0xedc48c)
        }
        self.r(21, 74, 7, 15, 0xd29a55)
    }
}
pub fn details(b: &Board, first: IVec2, last: IVec2) {
    let visible = |x, y, w, h| x + w >= first.x && y + h >= first.y && x <= last.x && y <= last.y;
    for (i, &(x, y, w, h)) in delta::map().homes.iter().enumerate() {
        if !visible(x - 1, y - 1, w + 4, h + 6) {
            continue;
        }
        let a = Art(x * 32, y * 32);
        if visible(x, y, w, h) {
            a.room(b, i, x, y, w, h)
        }
        let apron = a.at(7, h * 32 + 14);
        let clear = |u, v| {
            matches!(
                delta::art(x + u, y + h + v),
                b'p' | b'r' | b'g' | b'.' | b'S'
            )
        };
        if !(0..w).all(|u| (0..3).all(|v| clear(u, v))) {
            continue;
        }
        // Keep a full tile-wide approach in front of each south door.
        let free = |left: i32, right: i32| {
            (0..w).all(|u| {
                delta::art(x + u, y + h - 1) != b'd'
                    || (u + 1) * 32 <= left + 7
                    || u * 32 >= right + 7
            })
        };
        if i % 5 == 4 {
            apron.at(6, 15).parcel(34, 25, HONEY);
            apron.at(44, 23).barrel();
            if free(w * 32 - 80, w * 32 - 12) {
                apron.at(w * 32 - 80, 16).net();
                apron.at(w * 32 - 47, 46).coil()
            }
        } else if i % 3 == 0 {
            let sign = apron.at(108, 18);
            sign.r(0, -13, 4, 56, INK);
            sign.r(1, -13, 2, 56, HONEY);
            sign.r(-4, -14, 27, 4, INK);
            sign.at(9, -8).lantern();
            sign.r(-9, 13, 24, 10, OAK);
            sign.r(-8, 14, 22, 7, SUN);
            for j in 0..3 {
                sign.r(j * 3 + 1, 15 + j, 4, 4, RED)
            }
            apron.at(4, 0).awning(if i % 2 == 0 { RED } else { SEA });
            if free(w * 32 - 102, w * 32 - 9) {
                apron
                    .at(w * 32 - 96, 9)
                    .awning(if i % 2 == 0 { SEA } else { RED });
                apron.at(w * 32 - 166, 43).barrel();
            } else {
                apron.at(w * 32 - 59, 12).barrel();
                apron.at(w * 32 - 34, 22).plant(0xfaac45);
            }
            apron.at(89, 18).plant(0xffce60);
        } else {
            apron.at(5, 6).garden();
            apron.at(w * 32 - 75, 27).well();
            apron.at(w * 32 - 102, 44).plant(0xffbd52);
            apron.at(99, 26).barrel();
            if w >= 12 && free(w * 32 - 226, w * 32 - 142) {
                let line = apron.at(w * 32 - 226, 4);
                for x in [0, 78] {
                    line.r(x, 0, 3, 38, INK);
                    line.r(x, 0, 2, 35, HONEY)
                }
                for i in 0..8 {
                    line.r(i * 10, 4 + (4i32 - (i - 4i32).abs()), 10, 2, INK)
                }
                for (j, c) in [SEA, LINEN, RED, JADE].into_iter().enumerate() {
                    let p = line.at(8 + j as i32 * 17, 7 + (j % 2) as i32);
                    p.r(0, 0, 16, 7, c);
                    p.r(3, 0, 10, 16, c);
                    p.r(5, 2, 2, 13, 0xa1b4a1);
                    p.r(3, -2, 2, 4, SUN)
                }
            }
        }
    }
    if visible(199, 352, 10, 11) {
        let a = Art(204 * 32, 354 * 32);
        a.at(-111, 15).net();
        a.at(-81, 46).coil();
        a.at(-37, -3).barrel();
        a.at(-58, -14).barrel();
        a.at(-142, -5).parcel(34, 26, HONEY);
        a.at(-165, -20).parcel(28, 29, 0x948154);
        a.at(73, 89).boat();
        a.at(-43, 129).boat();
        for (x, y) in [(0, 73), (56, 47)] {
            let p = a.at(x, y);
            p.r(0, -39, 5, 55, INK);
            p.r(0, -39, 2, 55, HONEY);
            p.at(-4, -33).lantern()
        }
    }
}
