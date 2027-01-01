//! Static approaches to the two already-public supply buildings.
//! The chart must not inspect actual items, doors, guards or occupants.
use super::*;
use std::sync::OnceLock;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Site {
    pub home: Vec2,
    pub door: Vec2,
    pub pad: Vec2,
    pub walk: u8,
}

pub(crate) fn approaches(survey: delta::Survey) -> &'static [Site] {
    use delta::Survey::*;
    static TABLE: [OnceLock<Vec<Site>>; 3] = [const { OnceLock::new() }; 3];
    let index = match survey {
        Delta => 0,
        Archipelago => 1,
        Frost => 2,
    };
    TABLE[index].get_or_init(|| {
        let atlas = survey.map();
        let board = &atlas.board;
        atlas
            .homes
            .iter()
            .filter_map(|&(x, y, w, h)| {
                let home = center(ivec2(x + w / 2, y + h / 2));
                let dirs = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y];
                let mut queue = Vec::new();
                for &t in board.house_doors() {
                    if !(x..x + w).contains(&t.x) || !(y..y + h).contains(&t.y) {
                        continue;
                    }
                    for d in dirs {
                        let inside = t - d;
                        let outside = t + d;
                        if board.material(inside.x, inside.y) == b'i'
                            && board.material(outside.x, outside.y) != b'i'
                        {
                            queue.push((outside, t, 1u8));
                        }
                    }
                }
                // Several stilt houses have only timber walks at their threshold.
                // Trace the walk back to land instead of placing a pin over a channel.
                let mut i = 0;
                while i < queue.len() {
                    let (p, door, n) = queue[i];
                    i += 1;
                    if safe(board, p) {
                        return Some(Site {
                            home,
                            door: center(door),
                            pad: center(p),
                            walk: n,
                        });
                    }
                    if n >= 24
                        || board.material(p.x, p.y) != b'='
                        || board.blocked(center(p), RADIUS)
                    {
                        continue;
                    }
                    for d in dirs {
                        let q = p + d;
                        if !queue.iter().any(|&(t, _, _)| q == t) {
                            queue.push((q, door, n + 1));
                        }
                    }
                }
                None
            })
            .collect()
    })
}

#[cfg(any(feature = "client", test))]
pub(crate) fn pair(survey: delta::Survey, rich: [Vec2; 2]) -> Option<[Site; 2]> {
    let all = approaches(survey);
    let find = |p| all.iter().find(|s| s.home == p).copied();
    Some([find(rich[0])?, find(rich[1])?])
}

#[test]
fn airlift_public_sites() {
    use super::navigation::{Course, Strategy};
    let n = 256 + std::env::var("SITE_EXTRA_SEEDS").map_or(0, |v| v.parse::<u64>().unwrap());
    for ruin in [Ruin::Archipelago, Ruin::Frost, Ruin::Delta] {
        let b = ruin.board();
        let survey = b.survey().unwrap();
        let all = approaches(survey);
        let homes = &survey.map().homes;
        let mut longest = 0;
        for &(x, y, w, h) in homes {
            let home = center(ivec2(x + w / 2, y + h / 2));
            let site = all
                .iter()
                .find(|s| s.home == home)
                .unwrap_or_else(|| panic!("{ruin:?} missing {x} {y}"));
            assert!(safe(&b, cell(site.pad)));
            assert!(b.house_doors().contains(&cell(site.door)));
            longest = longest.max(site.walk);
        }
        let mut profiles = [0usize; 4];
        let mut both_far = 0;
        let mut close = 0;
        let mut same = 0;
        for seed in 0..n {
            let rich = sectors(&b, &mut Roll(seed), 20).0;
            let pair = pair(survey, rich).unwrap();
            let mut route = Flight::new(&b, seed);
            route.board(0);
            let mut far = 0;
            for site in pair {
                let c = Course::plan(&route, route.crew[0], site.pad);
                profiles[c.strategy as usize] += 1;
                if c.strategy == Strategy::Beyond {
                    far += 1;
                }
            }
            both_far += usize::from(far == 2);
            close += usize::from(pair[0].pad.distance(pair[1].pad) < TILE * 21.);
            same += usize::from(pair[0].pad == pair[1].pad);
        }
        println!(
            "{ruin:?}: {n} seeds, {} houses, {} off timber, longest walk {longest}, strategies {profiles:?}, both far {both_far}, close {close}, identical {same}",
            all.len(),
            all.iter().filter(|s| s.walk > 1).count()
        );
        assert_eq!(same, 0);
    }
}
