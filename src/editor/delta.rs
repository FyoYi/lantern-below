//! Authored survival maps. Materials are derived from an immutable survey, damage lives on Board.
use super::board::{Board, CellKind::*, MAX_SLOTS};
use crate::sim_math::*;
pub const N: usize = 384;
pub const CROSS: [i32; 8] = [23, 56, 89, 128, 150, 176, 209, 237];
pub const TOWNS: [(i32, i32, &str); 10] = [
    (49, 58, "松塔寨"),
    (140, 55, "旧磨坊"),
    (298, 41, "北港"),
    (329, 118, "赤瓦镇"),
    (59, 169, "梯田"),
    (152, 173, "灯站"),
    (298, 226, "盐仓"),
    (70, 265, "石场"),
    (137, 335, "苇洲"),
    (317, 332, "南埠"),
];
pub fn channel(y: i32) -> (i32, i32) {
    let (_, l, r) = [
        (23, 151, 172),
        (56, 146, 167),
        (89, 125, 139),
        (128, 147, 165),
        (150, 156, 165),
        (176, 120, 138),
        (209, 143, 177),
        (237, 119, 171),
    ]
    .into_iter()
    .find(|c| c.0 == y)
    .unwrap();
    ((l + r) / 2, (r - l) / 2)
}
pub fn points(n: usize) -> Vec<IVec2> {
    [
        (76, 132),
        (179, 131),
        (61, 79),
        (180, 92),
        (68, 181),
        (186, 178),
        (23, 60),
        (214, 58),
        (46, 150),
        (213, 129),
        (14, 219),
        (229, 229),
        (15, 14),
        (220, 11),
        (125, 7),
        (175, 14),
        (13, 114),
        (239, 125),
        (16, 191),
        (243, 176),
        (71, 43),
        (186, 60),
        (99, 226),
        (198, 197),
        (38, 247),
        (216, 240),
        (89, 169),
        (172, 158),
        (31, 6),
        (237, 36),
        (15, 236),
        (247, 223),
    ]
    .into_iter()
    .take(n.clamp(2, MAX_SLOTS))
    .map(|(x, y)| ivec2(x*3/2+1, y*3/2+1))
    .collect()
}
pub struct Valley {
    pub board: Board,
    pub art: Vec<u8>,
    pub homes: Vec<(i32, i32, i32, i32)>,
}
pub fn map() -> &'static Valley {
    static V: std::sync::OnceLock<Valley> = std::sync::OnceLock::new();
    V.get_or_init(build)
}
fn legacy_sites(key: u8) -> &'static [IVec2] {
    static WINDOWS: std::sync::OnceLock<Vec<IVec2>> = std::sync::OnceLock::new();
    static DOORS: std::sync::OnceLock<Vec<IVec2>> = std::sync::OnceLock::new();
    let cache = if key == b'd' {&DOORS} else {&WINDOWS};
    cache.get_or_init(|| (0..255).flat_map(|y|(0..255).map(move |x|ivec2(x,y)))
        .filter(|p|material(255,p.x,p.y)==key).collect())
}
pub fn house_panes(side: usize) -> &'static [IVec2] {
    if side==255 {legacy_sites(b'G')} else {panes()}
}
pub fn panes() -> &'static [IVec2] {
    static PANES: std::sync::OnceLock<Vec<IVec2>> = std::sync::OnceLock::new();
    PANES.get_or_init(|| {
        let panes: Vec<_> = map()
            .art
            .iter()
            .enumerate()
            .filter(|(_, a)| **a == b'G')
            .map(|(i, _)| ivec2((i % N) as i32, (i / N) as i32))
            .collect();
        assert!(panes.len() <= 320);
        panes
    })
}
pub fn with_open_doors(mut board: Board) -> Board {
    for &t in board.house_doors() {
        assert!(board.wall(t));
        board.set_cell(t, Floor);
    }
    board
}
pub fn house_doors(side: usize) -> &'static [IVec2] {
    match side {
        N => doors(),
        255 => legacy_sites(b'd'),
        193 => {
            static LEGACY: std::sync::OnceLock<Vec<IVec2>> = std::sync::OnceLock::new();
            LEGACY.get_or_init(|| {
                (0..193)
                    .flat_map(|y| (0..193).map(move |x| ivec2(x, y)))
                    .filter(|p| material(193, p.x, p.y) == b'd')
                    .collect()
            })
        }
        _ => &[],
    }
}
pub fn doors() -> &'static [IVec2] {
    static D: std::sync::OnceLock<Vec<IVec2>> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        map()
            .art
            .iter()
            .enumerate()
            .filter(|(_, a)| **a == b'd')
            .map(|(i, _)| ivec2((i % N) as i32, (i / N) as i32))
            .collect()
    })
}
pub fn art(x: i32, y: i32) -> u8 {
    map().art[y as usize * N + x as usize]
}

// V1 saves carry their complete board. Retain the old material layer separately.
pub fn cover(side: usize, t: IVec2) -> bool {
    matches!(side, 193 | 255 | 384) && t.x >= 0 && t.y >= 0 && t.x < side as i32 && t.y < side as i32
        && matches!(material(side, t.x, t.y), b'f' | b'm')
}

pub fn material(side: usize, x: i32, y: i32) -> u8 {
    if side == 255 {
        static OLD: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        OLD.get_or_init(||include_str!("valley255.txt").lines().flat_map(str::bytes).collect())[y as usize*255+x as usize]
    } else if side == 193 {
        static OLD: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        OLD.get_or_init(|| {
            include_str!("valley193.txt")
                .lines()
                .flat_map(str::bytes)
                .collect()
        })[y as usize * 193 + x as usize]
    } else {
        art(x, y)
    }
}
fn terrain(a: u8) -> super::board::CellKind {
    match a {
        b'#' | b'D' => Boundary,
        b'W' => Floor,
        b'A' | b'Q' | b'Z' => StoneHigh,
        b'B' => WoodHigh,
        b'V' | b'C' | b'F' | b'E' | b'L' => WoodLow,
        b'd' | b't' | b'k' | b'H' | b'J' | b'Y' | b'N' => StoneHigh,
        b'G' | b'o' | b'T' => StoneLow,
        b'c' | b'b' | b'l' => WoodLow,
        _ => Floor,
    }
}
fn grid(source:&str) -> (Board,Vec<u8>) {
    let mut board = Board::blank_with_side(N);
    let art: Vec<_> = source
        .lines()
        .flat_map(str::bytes)
        .collect();
    assert_eq!(art.len(), N * N);
    for (i, &a) in art.iter().enumerate() {
        board.set_cell(ivec2((i % N) as i32, (i / N) as i32), terrain(a));
    }
    (board,art)
}
fn build() -> Valley {
    let (board,art)=grid(include_str!("valley_v2.txt"));
    Valley {
        board,
        art,
        homes: vec![
            (28, 43, 13, 11),
            (47, 49, 11, 11),
            (35, 67, 12, 14),
            (58, 77, 15, 10),
            (74, 46, 10, 13),
            (16, 86, 11, 10),
            (109, 35, 12, 11),
            (124, 62, 15, 12),
            (145, 37, 11, 14),
            (160, 56, 12, 10),
            (143, 85, 10, 11),
            (272, 22, 15, 10),
            (292, 35, 12, 12),
            (313, 23, 10, 15),
            (283, 55, 14, 11),
            (259, 62, 12, 11),
            (329, 47, 16, 10),
            (304, 92, 10, 15),
            (323, 106, 12, 11),
            (346, 89, 15, 12),
            (343, 125, 11, 13),
            (314, 136, 11, 10),
            (287, 119, 13, 11),
            (349, 146, 14, 10),
            (28, 146, 11, 11),
            (52, 170, 14, 12),
            (76, 145, 11, 11),
            (74, 184, 12, 14),
            (41, 200, 10, 11),
            (134, 157, 14, 10),
            (158, 167, 11, 11),
            (143, 182, 15, 12),
            (116, 176, 11, 13),
            (172, 149, 10, 12),
            (292, 199, 17, 12),
            (320, 212, 13, 10),
            (314, 230, 11, 14),
            (268, 220, 14, 13),
            (272, 242, 11, 10),
            (34, 229, 10, 13),
            (47, 266, 12, 11),
            (70, 244, 16, 11),
            (80, 268, 12, 15),
            (100, 251, 11, 12),
            (58, 293, 14, 11),
            (106, 313, 13, 10),
            (124, 337, 10, 13),
            (149, 319, 15, 12),
            (161, 343, 13, 10),
            (137, 356, 12, 11),
            (290, 323, 13, 14),
            (320, 308, 12, 10),
            (340, 323, 16, 11),
            (302, 349, 13, 11),
            (277, 346, 10, 13),
            (355, 295, 11, 13),
        ],
    }
}
#[cfg(all(test, feature = "client"))]
#[test]
fn ruins_delta() {
    use super::{
        board::{RADIUS, center, index},
        fog::{FogOfWar, has_line_of_sight},
        ruins::Ruin,
    };
    use crate::net::protocol::*;
    println!("Board bytes {}", std::mem::size_of::<Board>());
    let v = map();
    for i in 0..N * N {
        let p = ivec2((i % N) as i32, (i / N) as i32);
        if matches!(v.art[i], b't' | b'k' | b'l' | b'o') {
            let high = matches!(v.art[i], b't' | b'k');
            let probe = if v.art[i] == b't' {
                let r = Board::tree_root_rect(p);
                vec2(r.x + r.w * 0.5, r.y + r.h * 0.5)
            } else {
                center(p)
            };
            assert!(v.board.blocked(probe, RADIUS));
            assert!(v.board.opaque(p, false));
            assert_eq!(v.board.opaque(p, true), high);
            assert!(v.board.blocked_projectile(probe, 0., 10.).is_some());
            assert_eq!(
                v.board.blocked_projectile(probe, 0., 18.).is_some(),
                high
            );
        } else if !v.board.wall(p) {
            assert!(!v.board.blocked(center(p), RADIUS));
        }
    }

    let b = &with_open_doors(v.board);
    let dist = b.distances(ivec2(127, 127));
    for y in 1..383 {
        for x in 1..383 {
            let p = ivec2(x, y);
            if !b.wall(p) {
                assert_ne!(dist[index(p)], u16::MAX);
            }
        }
    }
    let mut legacy = Ruin::Delta.packet();
    legacy.side = 193;
    legacy.cells = vec![(0, 193), (1, 254)];
    assert!(legacy.decode().is_none());
    legacy.side = 255;
    assert!(legacy.decode().is_none());

    for row in v.art.chunks(N) {
        println!("VAL {}", std::str::from_utf8(row).unwrap());
    }
    for p in points(32) {
        println!("START {} {} {}", p.x, p.y, dist[index(p)]);
    }
    let walk = |a: IVec2, c: IVec2| {
        let mut p = center(a);
        let dir = (center(c) - p).normalize();
        for _ in 0..((center(c) - p).length() / 2.) as usize {
            p = b.move_body(p, dir * 2.);
            assert!(!b.blocked(p, RADIUS));
        }
        assert_eq!(p, center(c));
    };
    // Follow a real shortest cardinal path in two-unit collision steps.
    let traverse = |from: IVec2, to: IVec2| {
        let d = b.distances(to);
        let mut p = from;
        let steps = d[index(p)];
        assert_ne!(steps, u16::MAX);
        while p != to {
            let q = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                .into_iter()
                .map(|v| p + v)
                .find(|&q| d[index(q)] == d[index(p)] - 1)
                .unwrap();
            walk(p, q);
            p = q;
        }
        steps
    };
    for (a, c) in [
        (ivec2(3, 193), ivec2(381, 193)),
        (ivec2(91, 3), ivec2(91, 381)),
    ] {
        let steps = traverse(a, c);
        println!(
            "WALK {a:?} {c:?} {steps} tiles {:.3} seconds at 132",
            f32::from(steps) * 32. / 132.
        );
    }
    for (i, p) in points(32).into_iter().enumerate() {
        for q in &points(32)[..i] {
            if center(p).distance(center(*q)) < 640. {
                assert!(
                    !has_line_of_sight(b, center(p), center(*q), true),
                    "{p:?} {q:?}"
                );
            }
        }
    }
    let mut doors = 0;
    for &(x, y, w, h) in &v.homes {
        println!("HOME {x} {y} {w} {h}");
        // Verify the walk between opposite exterior thresholds stays indoors.
        let mut seen = std::collections::HashSet::new();
        let entries: Vec<_> = (x..x + w)
            .flat_map(|u| (y..y + h).map(move |v| ivec2(u, v)))
            .filter(|p| art(p.x, p.y) == b'd')
            .collect();
        assert!(entries.len() >= 2);
        let mut todo = vec![entries[0]];
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            for d in [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y] {
                let q = p + d;
                if (x..x + w).contains(&q.x)
                    && (y..y + h).contains(&q.y)
                    && !b.wall(q)
                    && !seen.contains(&q)
                {
                    walk(p, q);
                    todo.push(q);
                }
            }
        }
        for u in x+1..x+w-1 {
            for v in y+1..y+h-1 {
                let t=ivec2(u,v);
                assert!(b.wall(t)||seen.contains(&t),"isolated interior {t:?}");
            }
        }
        for &p in panes().iter().filter(|p|(x..x+w).contains(&p.x)&&(y..y+h).contains(&p.y)) {
            let d=if p.y==y {IVec2::Y} else if p.y==y+h-1 {-IVec2::Y} else if p.x==x {IVec2::X} else {-IVec2::X};
            assert!(seen.contains(&(p+d)) && !b.wall(p-d),"window {p:?}");
        }
        for p in entries {
            assert!(seen.contains(&p));
            let d = if p.y == y {
                IVec2::Y
            } else if p.y == y + h - 1 {
                -IVec2::Y
            } else if p.x == x {
                IVec2::X
            } else {
                -IVec2::X
            };
            doors += 1;
            walk(p - d, p + d);
            walk(p + d, p - d);
            assert!(has_line_of_sight(b, center(p - d), center(p + d), false));
            assert!(
                b.clearance_with_hit(center(p - d), d.as_vec2(), 64., 10.)
                    .1
                    .is_none()
            );
            assert_ne!(dist[index(p + d)], u16::MAX);
        }
        let wall = (x+1..x+w-1).map(|u|ivec2(u,y))
            .find(|p|matches!(material(N,p.x,p.y), b'H'|b'J')).unwrap();
        assert!(!has_line_of_sight(
            b,
            center(wall - IVec2::Y),
            center(wall + IVec2::Y),
            true
        ));
        assert!(
            b.blocked_projectile(center(wall), 0., 20.).is_some()
                && b.blocked(center(wall), RADIUS)
        );
    }
    for y in CROSS {
        let (x, w) = channel(y);
        let (x,w,y)=(x*3/2+1,w*3/2,y*3/2+1);
        let a = ivec2(x - w - 2, y);
        let c = ivec2(x + w + 2, y);
        walk(a, c);
        walk(c, a);
    }
    let (x, w) = (217, 12);
    let a = ivec2(x - w - 1, 4);
    let c = ivec2(x + w + 1, 4);
    assert!(has_line_of_sight(b, center(a), center(c), false));
    assert!(
        b.clearance_with_hit(center(a), Vec2::X, center(a).distance(center(c)), 10.)
            .1
            .is_none()
    );
    for i in x - w..=x + w {
        let p = center(ivec2(i, 4));
        assert!(b.water(p) && !b.blocked(p, RADIUS));
        assert!(
            b.blocked_projectile(p, 1., 10.).is_none() && b.blocked_throwable(p, 1., 10.).is_none()
        );
    }
    println!("SURVEY {} houses {doors} doors", v.homes.len());
    for r in [Ruin::Moon, Ruin::Delta] {
        let packet = r.packet();
        let size = encode_packet(&ClientPacket::HostSetCustomMap(packet.clone()))
            .unwrap()
            .len();
        let b = r.board();
        assert_eq!(packet.decode().unwrap().0, b);
        let mut fog = FogOfWar::new(true);
        let now = std::time::Instant::now();
        for _ in 0..40 {
            fog.update(&b, 0, center(r.points(2)[0]), Vec2::X, false);
        }
        let us = now.elapsed().as_micros() / 40;
        let now = std::time::Instant::now();
        for _ in 0..40 {
            std::hint::black_box(b.distances(r.points(2)[0]));
        }
        println!(
            "BENCH {r:?} packet {size} fog_us {us} bfs_us {}",
            now.elapsed().as_micros() / 40
        );
    }
}

#[cfg(test)]
pub(super) fn legacy_board() -> Board {
    let mut board = Board::blank_with_side(193);
    for y in 0..193 {
        for x in 0..193 {
            board.set_cell(ivec2(x, y), terrain(material(193, x, y)));
        }
    }
    board
}

#[test]
fn valley_coast_and_density(){
    let v=map();
    let count=|keys:&[u8]|v.art.iter().filter(|b|keys.contains(b)).count();
    assert_eq!(count(b"="),711);
    assert_eq!(v.homes.len(),56);
    for y in 1..383 {
        for x in 1..383 {
            if !matches!(art(x,y),b'W'|b'~'){continue}
            let shore=(-2..=2).any(|dx|(-2..=2).any(|dy|dx*dx+dy*dy<=5 &&
                (0..384).contains(&(x+dx)) && (0..384).contains(&(y+dy)) &&
                !b"W~=D#".contains(&art(x+dx,y+dy))));
            assert_eq!(art(x,y)==b'~',shore,"water {x},{y}");
        }
    }
    assert!(count(b"t")*255*255>5133*N*N);
    assert!(count(b"okl")*255*255>(1944+390+342)*N*N);
    assert!(count(b"fm")*255*255>(3349+1857)*N*N);
    println!("trees={} cover={} grass={} shallow={} deep={} furniture={} doors={} windows={}",count(b"t"),count(b"okl"),count(b"fm"),count(b"~"),count(b"W"),count(b"bcABQCVFEL"),doors().len(),panes().len());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Survey {
    Delta,
    Archipelago,
    Frost,
}

#[derive(serde::Deserialize)]
struct Atlas<'a> {
    homes: Vec<(i32, i32, i32, i32)>,
    #[serde(borrow)]
    towns: [(i32, i32, &'a str); 10],
    spawns: [(i32, i32); 32],
}
fn atlas() -> &'static Atlas<'static> {
    static META: std::sync::OnceLock<Atlas<'static>> = std::sync::OnceLock::new();
    META.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../docs/tasks/archipelago/archipelago_meta.json"
        ))
        .unwrap()
    })
}
fn frost() -> &'static Atlas<'static> {
    static META: std::sync::OnceLock<Atlas<'static>> = std::sync::OnceLock::new();
    META.get_or_init(||serde_json::from_str(include_str!("frost.json")).unwrap())
}
impl Survey {
    pub fn map(self) -> &'static Valley {
        if self == Self::Delta {
            return map();
        }
        if self==Self::Frost {
            static SNOW:std::sync::OnceLock<Valley>=std::sync::OnceLock::new();
            return SNOW.get_or_init(||{let (board,art)=grid(include_str!("frost384.txt"));Valley{board,art,homes:frost().homes.clone()}})
        }
        static ISLANDS: std::sync::OnceLock<Valley> = std::sync::OnceLock::new();
        ISLANDS.get_or_init(|| {
            let (board, art) = grid(include_str!("islands_v2.txt"));
            Valley {
                board,
                art,
                homes: atlas().homes.clone(),
            }
        })
    }
    pub fn towns(self) -> [(i32, i32, &'static str); 10] {
        match self {
            Self::Delta => TOWNS,
            Self::Archipelago => atlas().towns,
            Self::Frost => frost().towns,
        }
    }
    pub fn points(self, n: usize) -> Vec<IVec2> {
        if self == Self::Delta {
            return points(n);
        }
        (if self==Self::Frost { frost() } else { atlas() })
            .spawns
            .iter()
            .take(n.clamp(2, 32))
            .map(|&(x, y)| ivec2(x, y))
            .collect()
    }
    pub fn art(self, x: i32, y: i32) -> u8 {
        self.map().art[y as usize * N + x as usize]
    }
    fn island_sites(self, key: u8) -> &'static [IVec2] {
        static WINDOWS: std::sync::OnceLock<Vec<IVec2>> = std::sync::OnceLock::new();
        static DOORS: std::sync::OnceLock<Vec<IVec2>> = std::sync::OnceLock::new();
        static SNOW:[std::sync::OnceLock<Vec<IVec2>>;2]=[const {std::sync::OnceLock::new()};2];
        let cache = if self==Self::Frost { &SNOW[(key==b'd') as usize] }else if key == b'd' { &DOORS } else { &WINDOWS };
        cache.get_or_init(|| {
            self.map()
                .art
                .iter()
                .enumerate()
                .filter(|(_, a)| **a == key)
                .map(|(i, _)| ivec2((i % N) as i32, (i / N) as i32))
                .collect()
        })
    }
}
impl Board {
    pub fn survey(&self) -> Option<Survey> {
        (self.side() == N).then(|| {
            if self.cell_kind(ivec2(1,0))==StoneHigh { Survey::Frost } else if self.cell_kind(ivec2(4, 3)) == Boundary {
                Survey::Archipelago
            } else {
                Survey::Delta
            }
        })
    }
    pub fn material(&self, x: i32, y: i32) -> u8 {
        match self.survey() {
            Some(s) if self.cell_kind(ivec2(0,0))==Boundary => {
                static OLD:[std::sync::OnceLock<Vec<u8>>;2]=[const {std::sync::OnceLock::new()};2];
                let island=s==Survey::Archipelago;
                OLD[island as usize].get_or_init(||(if island{include_str!("archipelago384.txt")}else{include_str!("valley384.txt")}).lines().flat_map(str::bytes).collect())[y as usize*N+x as usize]
            }
            Some(s) => s.art(x, y),
            None => material(self.side(), x, y),
        }
    }
    pub fn cover(&self, t: IVec2) -> bool {
        matches!(self.side(), 193 | 255 | N)
            && self.in_bounds(t)
            && matches!(self.material(t.x, t.y), b'f' | b'm')
    }
    pub fn house_doors(&self) -> &'static [IVec2] {
        match self.survey() {
            Some(s @ (Survey::Archipelago|Survey::Frost)) => s.island_sites(b'd'),
            _ => house_doors(self.side()),
        }
    }
    pub fn house_panes(&self) -> &'static [IVec2] {
        match self.survey() {
            Some(s @ (Survey::Archipelago|Survey::Frost)) => s.island_sites(b'G'),
            _ => house_panes(self.side()),
        }
    }
    pub fn ice(&self,t:IVec2)->bool { self.survey()==Some(Survey::Frost) && self.in_bounds(t) && self.material(t.x,t.y)==b'I' }
    pub fn snow(&self, t: IVec2) -> bool {
        self.survey()==Some(Survey::Frost) || self.survey() == Some(Survey::Delta) && t.y < 74
    }
}
