//! No game loop, rendering, controller or AI. Recheck near-door sight lines on an 8-unit mesh.
use lantern_below::{
    arena::{HEIGHT, WIDTH, clamp_camera_axis},
    editor::{
        board::{Board, RADIUS, center},
        fog::has_line_of_sight,
        ruins::Ruin,
    },
    sim_math::{Vec2, ivec2, vec2},
};
use std::{cmp::Reverse, collections::BinaryHeap};

const WALK: f32 = 132.;
const STEP: i32 = 8;

// Millipixels for deterministic priority-queue ordering.
fn reach(b: &Board, start: Vec2, horizon: f32) -> Vec<(f32, Vec2)> {
    let n = b.side() * 32 / STEP as usize;
    let mut costs = vec![i32::MAX; n * n];
    let index = |x: i32, y: i32| (y / STEP) as usize * n + (x / STEP) as usize;
    let (x, y) = (start.x as i32, start.y as i32);
    costs[index(x, y)] = 0;
    let mut queue = BinaryHeap::from([Reverse((0, x, y))]);
    let mut cells = vec![];
    while let Some(Reverse((cost, x, y))) = queue.pop() {
        if cost != costs[index(x, y)] {
            continue;
        }
        let t = cost as f32 / (1000. * WALK);
        if t > horizon {
            break;
        }
        let p = vec2(x as f32, y as f32);
        cells.push((t, p));
        for dx in [-STEP, 0, STEP] {
            for dy in [-STEP, 0, STEP] {
                let q = vec2((x + dx) as f32, (y + dy) as f32);
                let k = index(x + dx, y + dy);
                let next = cost + ((q - p).length() * 1000.).round() as i32;
                if next < costs[k]
                    && !b.blocked(q, RADIUS)
                    && b.move_body(p, q - p) == q
                    && b.move_body(q, p - q) == p
                {
                    costs[k] = next;
                    queue.push(Reverse((next, x + dx, y + dy)));
                }
            }
        }
    }
    cells
}

fn sees(b: &Board, p: Vec2, q: Vec2) -> bool {
    let x = clamp_camera_axis(p.x - WIDTH / 2., b.size(), WIDTH);
    let y = clamp_camera_axis(p.y - HEIGHT / 2., b.size(), HEIGHT);
    (x..x + WIDTH).contains(&q.x)
        && (y..y + HEIGHT).contains(&q.y)
        && has_line_of_sight(b, p, q, true)
}

fn audit(name: &str, version: &str, b: Board, spawn: Vec<Vec2>, limit: usize) {
    let paths: Vec<_> = spawn.iter().map(|&p| reach(&b, p, 3.4)).collect();
    for (n, held) in [(3, false), (limit, false), (32, false), (32, true)] {
        let mut best = 3.401;
        let mut pair = None;
        for i in 0..n {
            for j in 0..n {
                if i == j || (!held && i > j) {
                    continue;
                }
                let span = (spawn[i] - spawn[j]).abs() - vec2(WIDTH / 2., HEIGHT / 2.);
                if span.max(Vec2::ZERO).length() > best * WALK * 2. + 240. {
                    continue;
                }
                for &(t, p) in &paths[i] {
                    if t >= best {
                        break;
                    }
                    if held {
                        if sees(&b, p, spawn[j]) {
                            best = t;
                            pair = Some((i, j));
                            break;
                        }
                        continue;
                    }
                    for &(u, q) in &paths[j] {
                        if u >= best {
                            break;
                        }
                        if (q - p).abs().x >= WIDTH || (q - p).abs().y >= HEIGHT {
                            continue;
                        }
                        if sees(&b, p, q) || sees(&b, q, p) {
                            best = t.max(u);
                            pair = Some((i, j));
                            break;
                        }
                    }
                }
            }
        }
        let (i, j) = pair.expect("contact outside search horizon");
        println!("{name},{version},{n},{held},{},{},{best:.3}", i + 1, j + 1);
    }
}

// Directed exposure against every opposing seat, regardless of the route taken.
fn moon() {
    let b = Ruin::Moon.board();
    let paths: Vec<_> = Ruin::Moon
        .points(8)
        .into_iter()
        .map(|p| reach(&b, center(p), 10.))
        .collect();
    let goals = [(24, 9), (24, 24), (24, 37)];
    println!("point,opponent,first_jump_view_s,A_s,M_s,B_s");
    for (i, own) in paths.iter().enumerate() {
        let mut best = 5.5;
        let mut enemy = None;
        for (j, other) in paths.iter().enumerate() {
            if i % 2 == j % 2 {
                continue;
            }
            for &(t, p) in own {
                if t >= best {
                    break;
                }
                for &(u, q) in other {
                    if u >= best {
                        break;
                    }
                    if (q.x - p.x).abs() >= WIDTH || (q.y - p.y).abs() >= HEIGHT {
                        continue;
                    }
                    if sees(&b, q, p) {
                        best = t.max(u);
                        enemy = Some(j + 1);
                        break;
                    }
                }
            }
        }
        let [a, m, z] = goals.map(|(x, y)| {
            own.iter()
                .find(|(_, p)| *p == center(ivec2(x, y)))
                .unwrap()
                .0
        });
        println!(
            "{},{},{best:.3},{a:.3},{m:.3},{z:.3}",
            i + 1,
            enemy.expect("no contact within 5.5 s")
        );
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--moon") {
        return moon();
    }
    println!("map,build,solo,one_stationary,i,j,first_view_s");
    let mut old = include_str!("../docs/ruins/baseline.txt").lines();
    for (r, limit) in Ruin::ALL.into_iter().zip([6, 12, 16]) {
        let name = format!("{r:?}");
        let b = Board::decode(old.next().unwrap().split_whitespace().last().unwrap()).unwrap();
        let points = old
            .by_ref()
            .take(32)
            .map(|row| {
                let mut a = row
                    .split_whitespace()
                    .skip(1)
                    .map(|s| s.parse::<i32>().unwrap());
                center(ivec2(a.next().unwrap(), a.next().unwrap()))
            })
            .collect();
        audit(&name, "336490d", b, points, limit);
        audit(
            &name,
            "current",
            r.board(),
            r.points(32).into_iter().map(center).collect(),
            limit,
        );
    }
}
