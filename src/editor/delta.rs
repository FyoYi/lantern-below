//! Mistwater valley. Materials are derived from an immutable survey, damage lives on Board.
use super::board::{Board, CellKind::*, MAX_SLOTS};
use crate::sim_math::*;
pub const N: usize = 255;
pub const CROSS: [i32; 8] = [23, 56, 89, 128, 150, 176, 209, 237];
pub const TOWNS: [(i32, i32, &str); 10] = [
    (32, 38, "松塔寨"),
    (93, 36, "旧磨坊"),
    (198, 27, "北港"),
    (219, 78, "赤瓦镇"),
    (39, 112, "梯田"),
    (101, 115, "灯站"),
    (198, 150, "盐仓"),
    (46, 176, "石场"),
    (91, 223, "苇洲"),
    (211, 221, "南埠"),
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
    .map(|(x, y)| ivec2(x, y))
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
#[cfg(test)]
pub fn with_open_doors(mut board: Board) -> Board {
    for &t in doors() {
        assert!(board.wall(t));
        board.set_cell(t, Floor);
    }
    board
}
pub fn house_doors(side: usize) -> &'static [IVec2] {
    match side {
        N => doors(),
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
    matches!(side, 193 | 255) && t.x >= 0 && t.y >= 0 && t.x < side as i32 && t.y < side as i32
        && matches!(material(side, t.x, t.y), b'f' | b'm')
}

pub fn material(side: usize, x: i32, y: i32) -> u8 {
    if side == 193 {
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
        b'#' => Boundary,
        b'W' => Floor,
        b'd' | b't' | b'k' | b'H' | b'J' => StoneHigh,
        b'G' | b'o' => StoneLow,
        b'c' | b'b' | b'l' => WoodLow,
        _ => Floor,
    }
}
fn build() -> Valley {
    let mut board = Board::blank_with_side(N);
    let art: Vec<_> = include_str!("valley255.txt")
        .lines()
        .flat_map(str::bytes)
        .collect();
    assert_eq!(art.len(), N * N);
    for (i, &a) in art.iter().enumerate() {
        board.set_cell(ivec2((i % N) as i32, (i / N) as i32), terrain(a));
    }
    Valley {
        board,
        art,
        homes: vec![
            (18, 28, 10, 8),
            (31, 32, 8, 8),
            (23, 44, 9, 11),
            (38, 51, 12, 7),
            (49, 30, 7, 10),
            (10, 57, 8, 7),
            (72, 23, 9, 8),
            (82, 41, 12, 9),
            (96, 24, 8, 11),
            (106, 37, 9, 7),
            (95, 56, 7, 8),
            (181, 14, 12, 7),
            (194, 23, 9, 9),
            (208, 15, 7, 12),
            (188, 36, 11, 8),
            (172, 41, 9, 8),
            (219, 31, 13, 7),
            (202, 61, 7, 12),
            (215, 70, 9, 8),
            (230, 59, 12, 9),
            (228, 83, 8, 10),
            (209, 90, 8, 7),
            (191, 79, 10, 8),
            (232, 97, 11, 7),
            (18, 97, 8, 8),
            (34, 113, 11, 9),
            (50, 96, 8, 8),
            (49, 122, 9, 11),
            (27, 133, 7, 8),
            (89, 104, 11, 7),
            (105, 111, 8, 8),
            (95, 121, 12, 9),
            (77, 117, 8, 10),
            (114, 99, 7, 9),
            (194, 132, 14, 9),
            (213, 141, 10, 7),
            (209, 153, 8, 11),
            (178, 146, 11, 10),
            (181, 161, 8, 7),
            (22, 152, 7, 10),
            (31, 177, 9, 8),
            (46, 162, 13, 8),
            (53, 178, 9, 12),
            (66, 167, 8, 9),
            (38, 195, 11, 8),
            (70, 208, 10, 7),
            (82, 224, 7, 10),
            (99, 212, 12, 9),
            (107, 228, 10, 7),
            (91, 237, 9, 8),
            (193, 215, 10, 11),
            (213, 205, 9, 7),
            (226, 215, 13, 8),
            (201, 232, 10, 8),
            (184, 230, 7, 10),
            (236, 196, 8, 10),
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
            assert!(v.board.blocked(center(p), RADIUS));
            assert!(v.board.opaque(p, false));
            assert_eq!(v.board.opaque(p, true), high);
            assert!(v.board.blocked_projectile(center(p), 0., 10.).is_some());
            assert_eq!(
                v.board.blocked_projectile(center(p), 0., 18.).is_some(),
                high
            );
        } else if !v.board.wall(p) {
            assert!(!v.board.blocked(center(p), RADIUS));
        }
    }

    let b = &with_open_doors(v.board);
    let dist = b.distances(ivec2(127, 127));
    for y in 1..254 {
        for x in 1..254 {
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
        (ivec2(1, 128), ivec2(253, 128)),
        (ivec2(60, 1), ivec2(60, 253)),
    ] {
        let steps = traverse(a, c);
        println!(
            "WALK {a:?} {c:?} {steps} tiles {:.3} seconds at 132",
            f32::from(steps) * 32. / 132.
        );
    }
    for (i, p) in points(32).into_iter().enumerate() {
        for q in &points(32)[..i] {
            assert!(
                !has_line_of_sight(b, center(p), center(*q), true),
                "{p:?} {q:?}"
            );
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
            .find(|p|matches!(material(255,p.x,p.y), b'H'|b'J')).unwrap();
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
        let a = ivec2(x - w - 2, y);
        let c = ivec2(x + w + 2, y);
        walk(a, c);
        walk(c, a);
    }
    let (x, w) = (144, 9);
    let a = ivec2(x - w - 1, 2);
    let c = ivec2(x + w + 1, 2);
    assert!(has_line_of_sight(b, center(a), center(c), false));
    assert!(
        b.clearance_with_hit(center(a), Vec2::X, center(a).distance(center(c)), 10.)
            .1
            .is_none()
    );
    for i in x - w..=x + w {
        let p = center(ivec2(i, 2));
        assert!(b.material_is(ivec2(i,2), b'W') && !b.blocked(p, RADIUS));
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
