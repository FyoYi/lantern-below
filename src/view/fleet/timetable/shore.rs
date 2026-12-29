//! One public walking map for the island survey. Never use the live fog,
//! destroyed walls, players, inventory or positions of vessels as shortcuts.
use super::*;
use crate::editor::{
    board::{cell, center},
    ruins::Ruin,
};
use std::{cmp::Reverse, collections::BinaryHeap, sync::OnceLock};

const SIDE: usize = 384;
const NONE: u8 = u8::MAX;
const AXES: [IVec2; 8] = [
    ivec2(1, 0),
    ivec2(-1, 0),
    ivec2(0, 1),
    ivec2(0, -1),
    ivec2(1, 1),
    ivec2(-1, -1),
    ivec2(1, -1),
    ivec2(-1, 1),
];
fn key(t: IVec2) -> usize {
    t.y as usize * SIDE + t.x as usize
}
fn tile(i: usize) -> IVec2 {
    ivec2((i % SIDE) as i32, (i / SIDE) as i32)
}

#[derive(Clone, Copy)]
struct Step {
    pier: u8,
    back: u8,
    distance: u16,
}
struct Paths(Vec<Step>);
impl Paths {
    fn build(only: Option<usize>) -> Self {
        let b = Ruin::Archipelago.board();
        let cost: Vec<u8> = (0..SIDE * SIDE)
            .map(|i| {
                let t = tile(i);
                if t.min_element() == 0 || t.max_element() >= SIDE as i32 - 1 {
                    return 0;
                }
                match b.material(t.x, t.y) {
                    b'd' => 18, // May need to open it.
                    b'W' | b'~' | b'D' => 0,
                    _ if b.wall(t) => 0,
                    b'r' | b'p' | b'K' | b'=' => 9,
                    b'i' => 15, // Prefer arterial paths over indoor shortcuts.
                    _ => 10,
                }
            })
            .collect();
        let mut nodes = vec![
            Step {
                pier: NONE,
                back: NONE,
                distance: 0
            };
            cost.len()
        ];
        let mut best = vec![u32::MAX; cost.len()];
        let mut queue = BinaryHeap::new();
        for pier in (0..16)
            .step_by(2)
            .chain(16..24)
            .filter(|&v| only.is_none_or(|s| v == s))
        {
            let i = key(cell(at(chart().gangways[pier])));
            nodes[i].pier = pier as u8;
            best[i] = 0;
            queue.push(Reverse((0u32, i)));
        }
        while let Some(Reverse((weight, i))) = queue.pop() {
            if weight != best[i] {
                continue;
            }
            let t = tile(i);
            for (dir, d) in AXES.iter().enumerate() {
                let u = t + *d;
                let j = key(u);
                if cost[j] == 0 {
                    continue;
                }
                if dir >= 4 && (cost[key(ivec2(t.x, u.y))] == 0 || cost[key(ivec2(u.x, t.y))] == 0)
                {
                    continue;
                }
                let len = if dir < 4 { 10 } else { 14 };
                let new = weight + len * u32::from(cost[j]);
                if new < best[j] {
                    best[j] = new;
                    nodes[j] = Step {
                        pier: nodes[i].pier,
                        back: dir as u8,
                        distance: nodes[i].distance + len as u16,
                    };
                    queue.push(Reverse((new, j)));
                }
            }
        }
        Self(nodes)
    }
}
#[derive(Default)]
pub(in crate::view) struct Pinned(Option<(usize, Paths)>);
pub(super) struct Walk<'a> {
    index: usize,
    paths: &'a Paths,
}
pub(super) fn route(pos: Vec2, pier: Option<usize>, pin: &mut Pinned) -> Option<Walk<'_>> {
    static PATHS: OnceLock<Paths> = OnceLock::new();
    let p = cell(pos);
    if p.min_element() < 0 || p.max_element() >= SIDE as i32 {
        return None;
    }
    let paths = if let Some(stop) = pier {
        if pin.0.as_ref().is_none_or(|(id, _)| *id != stop) {
            pin.0 = Some((stop, Paths::build(Some(stop))));
        }
        &pin.0.as_ref()?.1
    } else {
        PATHS.get_or_init(|| Paths::build(None))
    };
    let index = key(p);
    (paths.0[index].pier != NONE).then_some(Walk { paths, index })
}
#[cfg(feature = "review")]
pub fn review_pier_route(pos: Vec2) -> Vec<Vec2> {
    let mut pin = Pinned::default();
    let walk = route(pos, None, &mut pin).unwrap();
    assert_eq!(walk.stop(), 0);
    let mut pts = vec![];
    let mut i = walk.index;
    while let Some(&d) = AXES.get(walk.paths.0[i].back as usize) {
        let next = tile(i) - d;
        pts.push(center(next));
        i = key(next);
    }
    pts
}
impl Walk<'_> {
    pub(super) fn stop(&self) -> usize {
        self.paths.0[self.index].pier as usize
    }
    pub(super) fn distance(&self) -> u16 {
        self.paths.0[self.index].distance.div_ceil(10)
    }
    pub(super) fn dots(&self, project: impl Fn(Vec2) -> Vec2) {
        let mut i = self.index;
        let start = project(center(tile(i)));
        let mut last = start;
        while let Some(&d) = AXES.get(self.paths.0[i].back as usize) {
            let next = tile(i) - d;
            i = key(next);
            let p = project(center(next));
            if last.distance(p) > 2.65 && start.distance(p) > 6. && self.paths.0[i].distance > 14 {
                draw_circle(p.x, p.y, 1.05, INK);
                draw_circle(p.x, p.y, 0.66, WHITE);
                last = p;
            }
        }
    }
}

#[test]
fn landscapes_shore_footpaths() {
    let begin = std::time::Instant::now();
    let paths = Paths::build(None);
    let mut pin = Pinned::default();
    println!("island paths built in {:?}", begin.elapsed());
    let mut coverage = [0usize; 24];
    let mut longer = 0;
    let mut across = 0;
    let mut edges = 0;
    let mut b = Ruin::Archipelago.board();
    // Open each interactive door on this test board and check all nine
    // samples even on edges that meet a jamb.
    for t in b.house_doors().to_vec() {
        b.set_cell(t, crate::editor::board::CellKind::Floor);
    }
    let mut components = vec![0u16; SIDE * SIDE];
    let mut label = 0;
    for i in 0..paths.0.len() {
        if paths.0[i].pier == NONE || components[i] != 0 {
            continue;
        }
        label += 1;
        let mut stack = vec![i];
        components[i] = label;
        while let Some(j) = stack.pop() {
            for d in &AXES[..4] {
                let k = key(tile(j) + *d);
                if paths.0[k].pier != NONE && components[k] == 0 {
                    components[k] = label;
                    stack.push(k);
                }
            }
        }
    }
    for (i, node) in paths.0.iter().enumerate().filter(|(_, n)| n.pier != NONE) {
        let t = tile(i);
        let p = center(t);
        let old = super::nearest(p);
        if old != node.pier as usize {
            longer += 1;
        }
        if components[i] != components[key(cell(at(chart().gangways[old])))] {
            across += 1;
        }
        coverage[node.pier as usize] += 1;
        assert!(!b.water(p));
        if node.back == NONE {
            assert_eq!(at(chart().gangways[node.pier as usize]), p);
            assert_eq!(node.distance, 0);
            continue;
        }
        let to = t - AXES[node.back as usize];
        let next = paths.0[key(to)];
        assert_eq!(next.pier, node.pier);
        assert!(next.distance < node.distance);
        for k in 0..=8 {
            let v = p.lerp(center(to), k as f32 / 8.);
            assert!(!b.water(v));
            assert!(!b.blocked(v, 5.), "{t:?} {to:?} at {v:?}");
        }
        edges += 1;
    }
    println!(
        "dry origins {}, edges {edges}, components {label}, changed {longer}, old across {across}, coverage {coverage:?}",
        coverage.iter().sum::<usize>()
    );
    assert_eq!(coverage.iter().filter(|&&n| n > 0).count(), 16);
    for t in [
        ivec2(136, 93),
        ivec2(40, 118),
        ivec2(67, 193),
        ivec2(324, 197),
        ivec2(105, 311),
    ] {
        let from = center(t);
        let walk = route(from, None, &mut pin).unwrap();
        let old = super::nearest(from);
        println!(
            "{t:?} {old} to {} distance {}",
            walk.stop(),
            walk.distance()
        );
        assert_ne!(
            components[key(t)],
            components[key(cell(at(chart().gangways[old])))]
        );
        assert_eq!(
            components[key(t)],
            components[key(cell(at(chart().gangways[walk.stop()])))]
        );
    }
    assert!(route(center(ivec2(184, 112)), None, &mut pin).is_none());
    let mut pairs = 0;
    for i in (0..16).step_by(2).chain(16..24) {
        let source = cell(at(chart().gangways[i]));
        for j in (0..16).step_by(2).chain(16..24) {
            let from = at(chart().gangways[j]);
            let walk = route(from, Some(i), &mut pin);
            assert_eq!(
                walk.is_some(),
                components[key(cell(from))] == components[key(source)]
            );
            if let Some(walk) = walk {
                assert_eq!(walk.stop(), i);
                assert_eq!(walk.distance() == 0, i == j);
                pairs += 1;
            }
        }
    }
    println!("16x16 quay pairs {pairs} dry routes");
}
