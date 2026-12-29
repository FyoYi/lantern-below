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
fn is_bed(s:delta::Survey,x: i32, y: i32, u: i32) -> bool {
    u <= 3 || (u == 4 && (1..4).all(|j| s.art(x + j, y + 1) != b'b'))
}
pub fn field_crate(p: IVec2) {
    let a = Art(p.x * 32, p.y * 32);
    a.parcel(32, 29, 0x977146);
    a.r(6, 3, 17, 4, 0x525b39);
}
pub fn furniture(s:delta::Survey,p: IVec2) {
    let a = Art(p.x * 32, p.y * 32);
    match s.art(p.x, p.y) {
        b'B' if p.x % 3 == 0 => {
            let a = a.at(0, -6);
            a.wood(32, 38);
            for x in [3, 17] {
                a.r(x, 4, 12, 28, OAK);
                a.r(x + 2, 6, 8, 24, 0x75412f);
                a.r(if x == 3 { 12 } else { 18 }, 16, 2, 4, SUN);
            }
            return;
        }
        b'B' => return a.at(0, -5).shelf(p.x % 2 == 0),
        b'A' => return a.hearth(),
        b'Q' => return a.at(-5, -5).well(),
        b'C' => return a.parcel(31, 30, HONEY),
        b'V' => {
            a.wood(32, 25);
            for x in [0, 25] {
                a.at(x, 18).oval(9, 14, INK)
            }
            a.at(4, -6).barrel();
            return;
        }
        b'F' => {
            for x in [1, 24] {
                a.at(x, 0).wood(7, 31)
            }
            for y in [4, 17] {
                a.at(0, y).wood(32, 8)
            }
            return;
        }
        b'E' => {
            a.at(0, 8).wood(32, 19);
            for x in [3, 24] {
                a.r(x, 26, 5, 5, INK)
            }
            return;
        }
        b'L' => {
            a.at(0, 7).wood(32, 25);
            for x in [1, 26] {
                a.r(x, -8, 5, 24, OAK)
            }
            for x in 0..4 {
                a.r(8 * x, -12, 8, 17, if x % 2 == 0 { RED } else { LINEN })
            }
            a.at(10, 9).mug();
            return;
        }
        _ => {}
    }
    let Some((i, &(x, y, w, _))) = s.map()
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
        0 | 3 if top && is_bed(s,x, y, u) => {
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
    let s=b.survey().unwrap();
    for y in first.y.max(0)..=last.y.min(383) {
        for x in first.x.max(0)..=last.x.min(383) {
            if b"bclBCVFEL".contains(&s.art(x, y)) && !b.wall(ivec2(x, y)) {
                let a = Art(x * 32, y * 32);
                for (u, v) in [(3, 8), (19, 24), (8, 20), (17, 10)] {
                    a.r(u, v, 8, 3, OAK);
                    a.r(u + 1, v, 5, 1, SUN);
                }
            }
        }
    }
    let visible = |x, y, w, h| x + w >= first.x && y + h >= first.y && x <= last.x && y <= last.y;
    for (i, &(x, y, w, h)) in s.map().homes.iter().enumerate() {
        if !visible(x - 1, y - 1, w + 4, h + 6) {
            continue;
        }
        let a = Art(x * 32, y * 32);
        let rug = [SEA, RED, JADE, OAK][i % 4];
        if (w/2-2..=w/2+1).all(|u|(h/2-1..=h/2+1).all(|v|s.art(x+u,y+v)==b'i')){
        a.at(w * 16 - 42, h * 16 - 23).rug(84, 46, rug);
        a.at(w * 16 + 8, h * 16 + 5).page();
        }
        if s.art(x+1,y+2)==b'i'{a.at(38, 68).plant(SUN);}
        if i % 5 == 0
            && (0..3).all(|u| {
                (0..3)
                    .all(|v| matches!(s.art(x + u, y + h + 2 + v), b'g' | b'.' | b'S' | b'p'))
            })
        {
            a.at(0, h * 32 + 64).garden();
        }
    }
    if s==delta::Survey::Delta && visible(199, 352, 10, 11) {
        let a = Art(204 * 32, 354 * 32);
        a.at(-111, 15).net();
        a.at(-81, 46).coil();
        a.at(73, 89).boat();
        a.at(-43, 129).boat();
    }
}
