//! Mistwater valley. Materials are derived from an immutable survey, damage lives on Board.
use super::board::{Board, CellKind::*, MAX_SLOTS};
use crate::sim_math::*;
pub const N: usize = 193;
pub const CROSS: [i32; 7] = [15, 44, 71, 96, 124, 150, 177];
pub const TOWNS: [(i32, i32, &str); 10] = [
    (29, 25, "松塔寨"),
    (68, 39, "旧磨坊"),
    (151, 22, "北港"),
    (156, 63, "赤瓦镇"),
    (32, 85, "梯田"),
    (75, 97, "灯站"),
    (153, 113, "盐仓"),
    (42, 139, "石场"),
    (70, 171, "苇洲"),
    (143, 163, "南埠"),
];
pub fn channel(y: i32) -> (i32, i32) {
    let a = [94, 105, 112, 103, 96, 105, 114, 118, 108, 99, 101, 111, 106];
    let i = (y.clamp(0, 191) / 16) as usize;
    (
        a[i] + (a[i + 1] - a[i]) * (y % 16) / 16,
        3 + (y / 9 % 5 - 2).abs(),
    )
}
pub fn points(n: usize) -> Vec<IVec2> {
    let mut ps = vec![];
    for (x, y) in [
        (56, 93),
        (54, 129),
        (50, 56),
        (21, 110),
        (75, 67),
        (20, 41),
        (53, 155),
        (20, 168),
        (70, 12),
        (12, 68),
        (14, 128),
        (38, 12),
        (80, 138),
        (38, 181),
        (65, 111),
        (30, 65),
    ] {
        // Offset some western starts to compensate for eastern river detours.
        let west = match (x, y) {
            (54, 129) => (49, 129),
            (50, 56) => (44, 52),
            (75, 67) => (66, 64),
            (20, 41) => (13, 38),
            (20, 168) => (17, 171),
            (70, 12) => (66, 10),
            (38, 12) => (34, 8),
            (80, 138) => (75, 143),
            (65, 111) => (61, 114),
            p => p,
        };
        ps.extend([ivec2(west.0, west.1), ivec2(192 - x, y)]);
    }
    ps.truncate(n.clamp(2, MAX_SLOTS));
    ps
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
pub fn art(x: i32, y: i32) -> u8 {
    map().art[y as usize * N + x as usize]
}
fn build() -> Valley {
    let mut board = Board::blank_with_side(N);
    let mut art = vec![b'.'; N * N];
    let mut homes = vec![];
    let mut random = 197324u32;
    let mut rand = |n: i32| {
        random = random.wrapping_mul(1664525).wrapping_add(1013904223);
        ((random >> 8) % n as u32) as i32
    };
    for y in 0..193 {
        let (r, w) = channel(y);
        for x in 0..193 {
            let p = ivec2(x, y);
            let d = (x - r).abs();
            let cross = CROSS.iter().position(|v: &i32| (y - *v).abs() <= 1);
            let road =
                cross.is_some() || [28, 60, 135, 167].iter().any(|a: &i32| (x - *a).abs() <= 1);
            let k = if x == 0 || y == 0 || x == 192 || y == 192 {
                board.set_cell(p, Boundary);
                b'#'
            } else if d <= w + 1 {
                if let Some(i) = cross {
                    if i % 3 == 1 { b'~' } else { b'=' }
                } else if d <= w {
                    board.set_cell(p, Void);
                    b'W'
                } else {
                    b's'
                }
            } else if road {
                b'r'
            } else if (x < 55 && y > 69 && y < 110) || (x > 125 && y > 135) {
                b'f'
            } else {
                b'.'
            };
            art[(y * 193 + x) as usize] = k;
        }
    }
    // Small woods, boulders and farm hedges. Keep the roads open.
    for _ in 0..460 {
        let cx = rand(185) + 4;
        let cy = rand(185) + 4;
        let forest = rand(3) != 0;
        for _ in 0..7 {
            let x = cx + rand(9) - 4;
            let y = cy + rand(9) - 4;
            let i = (y * 193 + x) as usize;
            if !matches!(art[i], b'.' | b'f') || (x - 96).abs() < 4 && (y - 96).abs() < 17 {
                continue;
            }
            let p = ivec2(x, y);
            if forest {
                art[i] = b't';
                board.set_cell(p, StoneHigh)
            } else {
                art[i] = b'o';
                board.set_cell(p, StoneLow)
            }
        }
    }
    // Long dry-stone terraces, an old quarry and the ruined arches of the east road.
    for (cx, cy, len) in [
        (9, 76, 31),
        (17, 103, 30),
        (26, 121, 32),
        (118, 53, 35),
        (126, 132, 43),
        (136, 183, 26),
    ] {
        for n in 0..len {
            let p = ivec2(cx + n, cy + n / 9);
            let i = (p.y * 193 + p.x) as usize;
            if n % 10 < 7 && matches!(art[i], b'.' | b'f' | b't' | b'o') {
                board.set_cell(p, StoneLow);
                art[i] = b'o';
            }
        }
    }
    let points = points(32);
    for (j, &(cx, cy, _)) in TOWNS.iter().enumerate() {
        for (k, (dx, dy)) in [(-16, -12), (-4, -13), (9, -10), (-15, 3), (-3, 4), (10, 3)]
            .into_iter()
            .enumerate()
        {
            // Stagger the harbour terraces and wind the mill and quarry lanes.
            let dx = dx
                + match j {
                    1 | 7 if k >= 3 => 4,
                    2 | 9 if k < 3 => -4,
                    4 if k >= 3 => -5,
                    _ => 0,
                };
            let dy = dy
                + match j {
                    2 | 6 | 9 => [0, 3, -2, 0, 3, -2][k],
                    0 | 3 => [-3, 1, 0, -3, 1, 0][k],
                    _ => 0,
                };
            let x = cx + dx;
            let y = cy + dy;
            let w = if (k + j) % 3 == 0 { 10 } else { 8 };
            let h = if k % 2 == 0 { 8 } else { 9 };
            if points
                .iter()
                .any(|p| (x - 3..=x + w + 2).contains(&p.x) && (y - 3..=y + h + 2).contains(&p.y))
            {
                continue;
            }
            if (y - 1..=y + h).any(|v| {
                (x - 1..=x + w)
                    .any(|u| matches!(art[(v * 193 + u) as usize], b'W' | b'=' | b'~' | b's'))
            }) {
                continue;
            }
            homes.push((x, y, w, h));
            for v in -1..=h {
                for u in -1..=w {
                    let p = ivec2(x + u, y + v);
                    let i = (p.y * 193 + p.x) as usize;
                    let (kind, a) = if u < 0 || v < 0 || u >= w || v >= h {
                        (Floor, b'r')
                    } else if u == 0 || u == w - 1 || v == 0 || v == h - 1 {
                        if (v == 0 && u == 2)
                            || (v == h - 1 && u == w - 3)
                            || (w == 10 && u == 0 && v == 4)
                        {
                            (Floor, b'd')
                        } else {
                            (StoneHigh, if j % 2 == 0 { b'H' } else { b'J' })
                        }
                    } else if u == w / 2 && (if (j + k) % 2 == 0 { v <= 3 } else { v >= h - 4 }) {
                        (StoneHigh, b'H')
                    } else if u == w - 2 && (v == 1 || v == 2) {
                        (WoodLow, b'b')
                    } else if (u == 1 && v == 2) || (u == w - 2 && v == h - 3) {
                        (WoodLow, b'c')
                    } else {
                        (Floor, b'i')
                    };
                    board.set_cell(p, kind);
                    art[i] = a;
                }
            }
        }
    }
    for p in points {
        for dx in -3..=3 {
            for dy in -3..=3 {
                let q = p + ivec2(dx, dy);
                let i = (q.y * 193 + q.x) as usize;
                if matches!(art[i], b't' | b'o') {
                    art[i] = b'.';
                    board.set_cell(q, Floor)
                }
            }
        }
        for dy in [-3, 3] {
            for dx in -2..=2 {
                let q = p + ivec2(dx, dy);
                board.set_cell(q, StoneHigh);
                art[(q.y * 193 + q.x) as usize] = b'k';
            }
        }
        for dx in [-2, 2] {
            for dy in -1..=1 {
                let q = p + ivec2(dx, dy);
                board.set_cell(q, StoneHigh);
                art[(q.y * 193 + q.x) as usize] = b'k';
            }
        }
    }
    // Remove tiny inaccessible grass pockets inside dense woods.
    let d = board.distances(ivec2(96, 96));
    for y in 1..192 {
        for x in 1..192 {
            let p = ivec2(x, y);
            if !board.wall(p) && d[super::board::index(p)] == u16::MAX {
                board.set_cell(p, StoneHigh);
                art[(y * 193 + x) as usize] = b't';
            }
        }
    }
    Valley { board, art, homes }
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
    let v = map();
    let b = &v.board;
    let dist = b.distances(ivec2(96, 96));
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
        (ivec2(1, 96), ivec2(191, 96)),
        (ivec2(60, 1), ivec2(60, 191)),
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
        let mut todo = vec![ivec2(x + 2, y)];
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
        assert!(seen.contains(&ivec2(x + w - 3, y + h - 1)));
        for (p, d) in [
            (ivec2(x + 2, y), IVec2::Y),
            (ivec2(x + w - 3, y + h - 1), -IVec2::Y),
            (ivec2(x, y + 4), IVec2::X),
        ] {
            if art(p.x, p.y) != b'd' {
                continue;
            }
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
        let wall = ivec2(x + 3, y);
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
    let (x, w) = channel(84);
    let a = ivec2(x - w - 1, 84);
    let c = ivec2(x + w + 1, 84);
    assert!(has_line_of_sight(b, center(a), center(c), false));
    assert!(
        b.clearance_with_hit(center(a), Vec2::X, center(a).distance(center(c)), 10.)
            .1
            .is_none()
    );
    for i in x - w..=x + w {
        let p = center(ivec2(i, 84));
        assert!(b.blocked(p, RADIUS));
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
