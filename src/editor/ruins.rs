//! Geometry, not a reserved seed, identifies an intact ruin.
use super::board::{Board, CellKind::*, MAX_SLOTS};
use crate::sim_math::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ruin {
    Kiln,
    Court,
    Bridge,
    Moon,
    Delta,
    Archipelago,
    Frost,
}
impl Ruin {
    pub const ALL: [Self; 7] = [
        Self::Kiln,
        Self::Court,
        Self::Bridge,
        Self::Moon,
        Self::Delta,
        Self::Archipelago,
        Self::Frost,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Kiln => "灰烬窑",
            Self::Court => "三灯庭",
            Self::Bridge => "断星桥",
            Self::Moon => "蚀月坞",
            Self::Frost => "霜镜雪原",
            Self::Archipelago => "苍溟群岛",
            Self::Delta => "雾汀河谷",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Kiln => "2-6人 · 近战绕袭",
            Self::Court => "4-12人 · 三线夺点",
            Self::Bridge => "6-16人 · 长短交锋",
            Self::Moon => "推荐4v4 · 双区转线",
            Self::Frost => "8–32人 · 峡谷与冻溪",
            Self::Archipelago => "8–32人 · 群岛水战",
            Self::Delta => "8–32人 · 河谷远征",
        }
    }
    pub fn next(current: Option<Self>) -> Option<Self> {
        match current {
            None => Some(Self::Kiln),
            Some(Self::Kiln) => Some(Self::Court),
            Some(Self::Court) => Some(Self::Bridge),
            Some(Self::Bridge) => Some(Self::Moon),
            Some(Self::Moon) => Some(Self::Delta),
            Some(Self::Delta) => Some(Self::Archipelago),
            Some(Self::Archipelago)=>Some(Self::Frost),
            _ => None,
        }
    }
    fn mid(self) -> i32 {
        match self {
            Self::Kiln => 25,
            Self::Court => 26,
            Self::Bridge => 28,
            Self::Moon => 24,
            Self::Frost | Self::Archipelago | Self::Delta => 192,
        }
    }
    pub fn identify(b: &Board) -> Option<Self> {
        if let Some(survey) = b.survey() {
            let ruin = match survey {
                super::delta::Survey::Delta => Self::Delta,
                super::delta::Survey::Frost => Self::Frost,
                super::delta::Survey::Archipelago => Self::Archipelago,
            };
            return (b == &survey.map().board).then_some(ruin);
        }
        Self::ALL
            .into_iter()
            .find(|r| b.side() == (2 * r.mid() + 1) as usize && b == &r.board())
    }

    pub fn points(self, n: usize) -> Vec<IVec2> {
        let m = self.mid();
        if self==Self::Frost{return super::delta::Survey::Frost.points(n)}
        if self == Self::Archipelago {return super::delta::Survey::Archipelago.points(n)}
        if self == Self::Delta {
            return super::delta::points(n);
        }
        let mut pts = Vec::with_capacity(MAX_SLOTS);
        if self == Self::Moon {
            // Four mirrored pairs in the gatehouses. Extra seats use screened outposts.
            for (x, y) in [
                (6, 21),
                (3, 26),
                (3, 21),
                (6, 26),
                (9, 11),
                (7, 38),
                (13, 9),
                (10, 35),
                (18, 18),
                (10, 28),
                (17, 8),
                (16, 38),
                (15, 22),
                (19, 43),
                (20, 32),
                (20, 3),
            ] {
                pts.extend([ivec2(x, y), ivec2(2 * m - x, y)]);
            }
            pts.truncate(n.clamp(2, MAX_SLOTS));
            return pts;
        }
        // Keep every duel pair equidistant from *each* altar, including rotations.
        // Open four widely separated sectors before filling the gaps between them.
        let transverse = if self == Self::Court {
            [10, 6, 14, 2]
        } else {
            [14, 6, 2, 10]
        };
        for (offset, across) in [6, 14, 2, 10].into_iter().zip(transverse) {
            for y in [m - offset, m + offset] {
                pts.extend([ivec2(2, y), ivec2(2 * m - 2, y)]);
            }
            for y in [2, 2 * m - 2] {
                pts.extend([ivec2(m - across, y), ivec2(m + across, y)]);
            }
        }
        pts.truncate(n.clamp(2, MAX_SLOTS));
        pts
    }
    /// Point index -> active slot. Preserve paired starts for two teams, including odd counts.
    pub(super) fn deployment(self, teams: &[u8; MAX_SLOTS], mut slots: Vec<usize>) -> Vec<usize> {
        slots.sort_by_key(|&i| (teams[i], i));
        let mut groups = slots.iter().map(|&i| teams[i]).collect::<Vec<_>>();
        groups.dedup();
        if groups.len() <= 2 {
            let mut ranks = [0; MAX_SLOTS];
            for group in groups {
                for (rank, &slot) in slots.iter().filter(|&&i| teams[i] == group).enumerate() {
                    ranks[slot] = rank;
                }
            }
            slots.sort_by_key(|&i| (ranks[i], teams[i]));
        } else if groups.len() < slots.len() {
            // Give each squad a contiguous arc. Put the largest gaps between enemies.
            let ps = self.points(slots.len());
            let m = self.mid();
            let mut ring: Vec<_> = (0..slots.len()).collect();
            ring.sort_by_key(|&i| {
                let p = ps[i];
                if p.y == 2 {
                    p.x
                } else if p.x == 2 * m - 2 {
                    2 * m + p.y
                } else if p.y == 2 * m - 2 {
                    6 * m - p.x
                } else {
                    8 * m - p.y
                }
            });
            let n = ring.len();
            let phase = (0..n)
                .max_by_key(|&shift| {
                    let mut min = i32::MAX;
                    let mut sum = 0;
                    for i in 0..n {
                        if teams[slots[i]] != teams[slots[(i + 1) % n]] {
                            let gap = (ps[ring[(i + shift) % n]] - ps[ring[(i + shift + 1) % n]])
                                .length_squared();
                            min = min.min(gap);
                            sum += gap;
                        }
                    }
                    (min, sum)
                })
                .unwrap();
            let sorted = slots.clone();
            for (i, slot) in sorted.into_iter().enumerate() {
                slots[ring[(i + phase) % n]] = slot;
            }
        }
        slots
    }
    pub(super) fn inward(self, p: IVec2) -> IVec2 {
        let m = self.mid();
        if self==Self::Frost || self == Self::Archipelago || self == Self::Delta || self == Self::Moon || p.x == 2 || p.x == 2 * m - 2 {
            ivec2((m - p.x).signum(), 0)
        } else {
            ivec2(0, (m - p.y).signum())
        }
    }
    pub fn board(self) -> Board {
        if self == Self::Delta {
            return super::delta::map().board;
        } else if self==Self::Frost {return super::delta::Survey::Frost.map().board;
        } else if self==Self::Archipelago {return super::delta::Survey::Archipelago.map().board;
        }
        if self == Self::Moon {
            // Hand-drawn in Board's native cell alphabet. Ignore platform line endings.
            const CELLS: &str = include_str!("moon.txt");
            return Board::decode(&CELLS.lines().collect::<String>()).expect("invalid Moon plan");
        }
        let m = self.mid();
        let mut b = Board::blank_with_side((2 * m + 1) as usize);
        for i in 0..=2 * m {
            for p in [ivec2(0, i), ivec2(i, 0), ivec2(2 * m, i), ivec2(i, 2 * m)] {
                b.set_cell(p, Boundary);
            }
        }
        // Seal the shared rear gallery. Both side doors turn behind independent stone screens.
        for i in 1..=6 {
            for j in 1..=m - 16 {
                for x in [i, 2 * m - i] {
                    for y in [j, 2 * m - j] {
                        b.set_cell(ivec2(x, y), StoneHigh);
                        b.set_cell(ivec2(y, x), StoneHigh);
                    }
                }
            }
        }
        for p in self.points(MAX_SLOTS) {
            let v = self.inward(p);
            let d = ivec2(v.y, v.x);
            for depth in [1, 2, 3, 5] {
                b.set_cell(p + v * depth, StoneHigh);
            }
            for sign in [-1, 1] {
                for depth in -1..=4 {
                    b.set_cell(p + v * depth + d * (sign * 2), StoneHigh);
                }
                b.set_cell(p + v * 6 + d * sign, StoneHigh);
            }
        }
        // Quarter plans reflected through both axes. Coordinates relative to the altar.
        let mut block = |x: i32, y: i32, w: i32, h: i32, k| {
            for i in x..x + w {
                for j in y..y + h {
                    for sx in [-1, 1] {
                        for sy in [-1, 1] {
                            b.set_cell(ivec2(m + i * sx, m + j * sy), k);
                        }
                    }
                }
            }
        };
        // Split the corner return lanes, outside the mouths of both adjacent banks.
        let corner = if self == Self::Kiln { 8 } else { 9 };
        block(m - corner, m - corner, 1, 1, StoneHigh);
        match self {
            Self::Moon | Self::Delta | Self::Archipelago | Self::Frost => unreachable!(),
            Self::Kiln => {
                for (x, y) in [(2, 2), (8, 2), (2, 8), (8, 8)] {
                    block(x, y, 3, 1, StoneHigh);
                    block(x, y + 1, 1, 2, StoneHigh);
                    block(x + 3, y + 3, 2, 1, StoneLow);
                    block(x + 4, y + 1, 1, 1, WoodHigh);
                }
                block(5, 0, 1, 1, StoneHigh);
                block(11, 0, 1, 1, StoneHigh);
                block(14, 3, 1, 4, StoneHigh);
                block(14, 10, 1, 4, StoneHigh);
                block(3, 14, 4, 1, StoneHigh);
                block(9, 14, 4, 1, StoneHigh);
                block(0, 3, 1, 1, StoneLow);
                block(0, 9, 1, 1, StoneHigh);
            }
            Self::Court => {
                for x in [3, 9, 15] {
                    block(x, 3, 3, 1, StoneHigh);
                    block(x, 9, 3, 1, StoneHigh);
                }
                block(6, 1, 1, 1, WoodLow);
                block(12, 5, 1, 3, StoneHigh);
                block(5, 6, 2, 1, StoneLow);
                block(2, 7, 1, 1, WoodHigh);
                block(14, 0, 1, 2, StoneHigh);
                block(9, 0, 1, 1, StoneLow);
                block(8, 12, 1, 4, StoneHigh);
                block(3, 13, 3, 1, StoneHigh);
                block(12, 13, 4, 1, StoneHigh);
                block(15, 14, 1, 3, StoneHigh);
                block(2, 16, 2, 1, WoodLow);
                block(0, 10, 1, 1, StoneHigh);
            }
            Self::Bridge => {
                block(2, 2, 8, 1, StoneHigh);
                block(13, 2, 4, 1, StoneHigh);
                block(5, 0, 1, 1, WoodLow);
                block(18, 0, 1, 2, StoneHigh);
                block(11, 5, 1, 2, StoneLow);
                block(4, 6, 3, 1, StoneHigh);
                block(15, 6, 4, 1, StoneHigh);
                block(2, 8, 1, 4, StoneHigh);
                block(7, 9, 1, 5, StoneHigh);
                block(8, 13, 4, 1, StoneHigh);
                block(11, 9, 5, 1, StoneHigh);
                block(15, 10, 1, 3, StoneHigh);
                block(18, 11, 1, 5, StoneHigh);
                block(12, 16, 4, 1, WoodHigh);
                block(3, 15, 2, 4, StoneHigh);
                block(7, 17, 2, 1, StoneLow);
                block(0, 15, 1, 1, StoneHigh);
                block(0, 4, 1, 1, WoodLow);
            }
        }
        b
    }
    pub fn packet(self) -> crate::net::protocol::CustomMap {
        let (side, cells) = crate::net::protocol::encode_board_rle(&self.board());
        crate::net::protocol::CustomMap {
            side,
            cells,
            spawns: self
                .points(MAX_SLOTS)
                .iter()
                .map(|p| (p.x as i16, p.y as i16))
                .collect(),
            deployment: None,
        }
    }
}

#[cfg(all(test, feature = "client"))]
#[path="ruins/lag.rs"]
mod lag;

#[cfg(all(test, feature = "client"))]
#[path="ruins/harbor.rs"]
mod harbor;
#[cfg(all(test, feature = "client"))]
#[path="ruins/broadside.rs"]
mod broadside;

#[cfg(all(test, feature = "client"))]
#[path="ruins/muster.rs"]
mod muster;

#[cfg(all(test, feature = "client"))]
#[path="ruins/expedition.rs"]
mod expedition;
#[cfg(all(test, feature = "client"))]
#[path="ruins/storm.rs"]
mod storm;
#[cfg(all(test, feature = "client"))]
#[path="ruins/transfer.rs"]
mod transfer;

#[cfg(all(test, feature = "client"))]
mod tests {
    use super::*;
    use crate::editor::{
        board::{RADIUS, center, index},
        fog,
    };
    #[test]
    fn ruins_geometry() {
        // Symmetry and duel sight lines apply to the four mirrored arenas.
        for r in [Ruin::Kiln,Ruin::Court,Ruin::Bridge,Ruin::Moon] {
            let b = r.board();
            let ps = r.points(32);
            let m = r.mid();
            let d = b.distances(ivec2(m, m));
            println!("{r:?} {}", b.encode());
            let mut seen = vec![];
            for (i, &p) in ps.iter().enumerate() {
                println!("{} {} {}", i + 1, p.x, p.y);
                assert!(!b.blocked(center(p), RADIUS));
                for &q in &ps[..i] {
                    let start = center(p);
                    let delta = center(q) - start;
                    let steps = delta.length().ceil() as usize;
                    for height in [crate::weapon::GRIP_HEIGHT, 20.] {
                        assert!((1..steps).any(|j| {
                            b.blocked_projectile(
                                start + delta * (j as f32 / steps as f32),
                                0.,
                                height,
                            )
                            .is_some()
                        }));
                    }
                    if fog::has_line_of_sight(&b, center(p), center(q), true) {
                        seen.push((p, q));
                    }
                }
            }
            println!("LOS {seen:?}");
            assert!(seen.is_empty());
            for y in 0..2 * m {
                for x in 0..2 * m {
                    let p = ivec2(x, y);
                    assert_eq!(b.cell_kind(p), b.cell_kind(ivec2(2 * m - x, y)));
                    if r != Ruin::Moon {
                        assert_eq!(b.cell_kind(p), b.cell_kind(ivec2(x, 2 * m - y)));
                    }
                    if !b.wall(p) {
                        for dir in [IVec2::X, IVec2::Y] {
                            if !b.wall(p + dir) {
                                let mut pos = center(p);
                                for _ in 0..16 {
                                    pos = b.move_body(pos, dir.as_vec2() * 2.);
                                }
                                assert_eq!(pos, center(p + dir));
                            }
                        }
                    }
                    if !b.wall(p) && d[index(p)] == u16::MAX {
                        panic!("isolated {p:?}");
                    }
                }
            }
            assert_eq!(Board::decode(&b.encode()), Some(b));
            for n in 2..=32 {
                assert_eq!(
                    super::super::combat::preview_random_spawn_points(&b, n, 11),
                    ps[..n]
                );
            }
            use crate::editor::{MatchRules, PlayMode, Role, Slot, TeamPreset};
            for n in 2..=32 {
                let mut slots = [Slot::empty(IVec2::ZERO); MAX_SLOTS];
                for i in 0..n {
                    slots[i].role = Role::Human;
                    slots[i].tile = ps[i];
                }
                for (name, mode, preset, min) in [
                    ("Solo", PlayMode::TeamDeathmatch, TeamPreset::Solo, 2),
                    ("Duo", PlayMode::TeamDeathmatch, TeamPreset::Duo, 4),
                    ("Squad", PlayMode::TeamDeathmatch, TeamPreset::Squad, 8),
                    ("CP", PlayMode::ControlPoint, TeamPreset::Squad, 2),
                ] {
                    if n < min {
                        continue;
                    }
                    let mut rules = MatchRules {
                        play_mode: mode,
                        team_preset: preset,
                        ..Default::default()
                    };
                    rules.apply_for_board(&b, &slots);
                    let order = r.deployment(&rules.teams, (0..n).collect());
                    let mut check = order.clone();
                    check.sort_unstable();
                    assert_eq!(check, (0..n).collect::<Vec<_>>());
                    if name == "CP" || (name == "Squad" && n == 8) {
                        assert!(
                            order
                                .iter()
                                .enumerate()
                                .all(|(i, &slot)| rules.teams[slot] as usize == i % 2)
                        );
                    }
                    let seats = order
                        .iter()
                        .map(|&i| format!("{}:{}", i, rules.teams[i]))
                        .collect::<Vec<_>>()
                        .join(" ");
                    println!("ORDER {r:?} {n} {name} {seats}");
                }
            }
            assert_eq!(r.packet().decode(), Some((b, ps)));
        }
    }

    #[test]
    fn survival_udp() {
        exercise_rooms(true, false);
    }
    // Stage six holds the previous circle until 552 s. A fixed offset from
    // the eventual focus may stay safe beyond this test's 550 s deadline.
    // Pick a reachable cell that exits in the last six seconds of stage five.
    fn ring_route(b: &crate::editor::combat::Battle) -> ([usize; 3], [IVec2; 2]) {
        use crate::editor::board::cell;
        let r = b.survival.as_ref().unwrap();
        let before = r.zone(531.);
        let last = r.zone(537.);
        assert_eq!((before.stage, last.stage), (5, 6));
        let origin = cell(last.center);
        let mut seats: Vec<_> = (0..20).collect();
        seats.sort_by_key(|&i| (b.spawn_points[i] - origin).length_squared());
        let far = seats.pop().unwrap();
        // A house containing the focus can be isolated by closed doors.
        // A route from the first spawn does not imply one from the second.
        let mut pick = |winner: bool| {
            for (n, &seat) in seats.iter().enumerate() {
                let dist = b.board.distances(b.spawn_points[seat]);
                let goal = (-6..=6)
                    .flat_map(|x| (-6..=6).map(move |y| origin + ivec2(x, y)))
                    .filter(|&p| b.board.in_bounds(p) && dist[index(p)] < u16::MAX
                        && !b.board.deep(center(p)))
                    .filter(|&p| {
                        let d = center(p).distance(last.center);
                        if winner {
                            d < last.radius - 10.
                        } else {
                            center(p).distance(before.center) < before.radius - 10.
                                && d > last.radius + 10.
                        }
                    })
                    .min_by_key(|&p| (p - cell(r.focus)).length_squared());
                if let Some(goal) = goal {
                    seats.remove(n);
                    return (seat, goal);
                }
            }
            panic!("no reachable closing circle goal for winner={winner}");
        };
        let (a, safe) = pick(true);
        let (b, exposed) = pick(false);
        ([a, b, far], [safe, exposed])
    }

    #[test]
    fn final_ring_goal_exits_before_the_hold() {
        use crate::editor::{board::cell, combat::survival::solo};
        let crate::arena::Map::Skirmish(mut setup) = solo() else { unreachable!() };
        for seed in [17614594701752284917, 14675678231378856199, 14998048693581062209] {
            setup.seed = seed;
            let game = crate::game::Game::for_map(crate::arena::Map::Skirmish(setup.clone()));
            let b = game.battle.as_ref().unwrap();
            let r = b.survival.as_ref().unwrap();
            let focus = cell(r.focus);
            let old = focus + ivec2(3, 0);
            let (picks, [safe, goal]) = ring_route(b);
            for (i, target) in [safe, goal].into_iter().enumerate() {
                assert_ne!(b.board.distances(target)[index(b.spawn_points[picks[i]])], u16::MAX);
            }
            let life = |tile| {
                let mut hp = 100u32;
                for t in 505..=550 {
                    let z = r.zone(t as f32);
                    if center(tile).distance(z.center) > z.radius {
                        hp = hp.saturating_sub(z.damage);
                        if hp == 0 { return Some(t); }
                    }
                }
                None
            };
            println!("seed={} old={old:?} new={goal:?} death={:?}", r.seed, life(goal));
            if seed == 14675678231378856199 {
                assert_eq!(b.board.distances(focus)[index(ivec2(326, 217))], u16::MAX);
            } else {
                assert_eq!(life(old), None);
            }
            assert_eq!(life(safe), None);
            assert!(matches!(life(goal), Some(537..=541)));
        }
    }

    #[test]
    fn valley_udp_full_clock() {
        exercise_rooms(true, true);
    }
    #[test]
    fn ruins_udp() {
        exercise_rooms(false, false);
    }
    fn exercise_rooms(survival: bool, full: bool) {
        exercise_rooms_on(survival, full, false, None);
    }

    #[test]
    fn archipelago_udp_switch() {
        exercise_rooms_on(true, false, true, None);
    }

    #[test]
    fn landscapes_udp_cargo() {
        exercise_rooms_on(true,false,true,Some(ivec2(173,71)));
    }

    #[test]
    fn landscapes_udp_riders(){
        for p in [ivec2(93,90),ivec2(79,71),ivec2(181,184)]{
            exercise_rooms_on(true,false,true,Some(p));
        }
    }
    fn exercise_rooms_on(survival: bool, full: bool, islands: bool, berth:Option<IVec2>) {
        exercise_transport(survival,full,islands,berth,None)
    }
    #[test]
    fn airlift_udp_split() {
        for map in [Ruin::Delta,Ruin::Archipelago,Ruin::Frost] {
            exercise_transport(true,false,true,None,Some(map));
        }
    }
    fn exercise_transport(survival:bool,full:bool,islands:bool,berth:Option<IVec2>,insertion:Option<Ruin>) {
        transport_link(survival, full, islands, berth, insertion, false, None, Scenario::Regular);
    }

    #[test]
    fn airlift_udp_delayed_and_reordered() {
        for map in [Ruin::Delta, Ruin::Archipelago, Ruin::Frost] {
            transport_link(true, false, true, None, Some(map), true, None, Scenario::Regular);
        }
    }

    #[test]
    fn landscapes_udp_all_quays() {
        use crate::editor::combat::survival::fleet::chart;
        // The north beach call changes sides. Full sweep covers all ports and both shuttles' directions.
        let stops = std::env::var("LANTERN_QUAYS").unwrap_or_else(|_| "0".into());
        for value in stops.split(',') {
            let stop = value.parse::<usize>().unwrap();
            let [x,y] = chart().gangways[stop];
            println!("starting call {stop}, pier {x},{y}");
            transport_link(true, false, true, Some(ivec2(x,y)), None, false, Some(stop), Scenario::Regular);
        }
    }
    #[test]
    fn airlift_udp_house_pickup() {
        for map in [Ruin::Archipelago, Ruin::Frost, Ruin::Delta] {
            transport_link(true, false, true, None, Some(map), false, None, Scenario::House);
        }
    }
    #[derive(Clone, Copy)]
    enum Scenario {
        Regular,
        House,
        Handoff,
        Storm,
        Transfer(usize),
        Broadside,
        CrowdedDoor,
    }

    #[test]
    fn survival_udp_crowded_threshold() {
        transport_link(true, false, false, None, None, false, None, Scenario::CrowdedDoor);
    }

    #[test]
    fn landscapes_udp_moving_cover() {
        for stop in [0, 16] {
            let [x, y] = crate::editor::combat::survival::fleet::chart().gangways[stop];
            transport_link(
                true,
                false,
                true,
                Some(ivec2(x, y)),
                None,
                false,
                Some(stop),
                Scenario::Broadside,
            );
        }
    }

    #[test]
    fn airlift_udp_house_handoff() {
        for map in [Ruin::Archipelago,Ruin::Frost,Ruin::Delta] {
            transport_link(true,false,true,None,Some(map),false,None,Scenario::Handoff);
        }
    }
    #[test]
    fn airlift_port_transfer() {
        let ports = std::env::var("AIRLIFT_PORTS").unwrap_or_else(|_| "2,17".into());
        for value in ports.split(',') {
            let stop = value.parse::<usize>().unwrap();
            transport_link(true,false,true,None,Some(Ruin::Archipelago),false,None,Scenario::Transfer(stop));
        }
    }
    #[test]
    fn airlift_udp_endgame() {
        for map in [Ruin::Delta,Ruin::Archipelago,Ruin::Frost] {
            transport_link(true,false,true,None,Some(map),false,None,Scenario::Storm);
        }
    }
    fn transport_link(survival:bool,full:bool,islands:bool,berth:Option<IVec2>,insertion:Option<Ruin>,impaired:bool,transit:Option<usize>,scenario:Scenario) {
        let house=matches!(scenario,Scenario::House|Scenario::Handoff);
        let clock=matches!(scenario,Scenario::Storm);
        let crowded = matches!(scenario, Scenario::CrowdedDoor);
        use crate::{
            authority,
            net::{client::NetClient, protocol::*},
        };
        use std::{
            net::{SocketAddr, UdpSocket},
            thread,
            time::{Duration, Instant},
        };
        #[track_caller]
        fn until(cs: &mut [NetClient], mut ok: impl FnMut(&mut [NetClient]) -> bool) {
            let start = Instant::now();
            loop {
                for c in cs.iter_mut() {
                    c.poll();
                }
                if ok(cs) {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "timeout {:?}",
                    cs.iter().map(|c| &c.last_error).collect::<Vec<_>>()
                );
                thread::sleep(Duration::from_millis(3));
            }
        }
        for lan in [true, false].into_iter().filter(|lan| !full || !lan) {
            let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
            socket.set_nonblocking(true).unwrap();
            let addr = socket.local_addr().unwrap().to_string();
            let mut cs: Vec<_> = (0..3).map(|_| NetClient::connect(&addr).unwrap()).collect();
            let (relay, owner) = if impaired {
                let (link, client, owner) = lag::Relay::start(socket.local_addr().unwrap());
                cs[0] = client;
                (Some(link), owner)
            } else {
                (None, SocketAddr::from(([127, 0, 0, 1], cs[0].socket.local_addr().unwrap().port())))
            };
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = thread::Builder::new()
                .stack_size(32 << 20)
                .spawn(move || {
                    crate::editor::combat::survival::TEST_GROUND_START.set(insertion.is_none());
                    crate::editor::combat::survival::TEST_BERTH.set(berth);
                    if survival && !islands && !full && insertion.is_none() {
                        let seeds = ["LANTERN_LANE_SEED", "LANTERN_REMATCH_SEED"].map(|key| {
                            std::env::var(key).ok().map(|s| s.parse().expect("UDP replay seed"))
                        });
                        crate::editor::combat::survival::TEST_LANE_SEEDS.set(if crowded {
                            [Some(4586390174220567272), Some(15163766535457102522)]
                        } else { seeds });
                    }
                    if matches!(scenario,Scenario::Broadside) {
                        crate::editor::combat::survival::TEST_AIRLIFT_SEED.set(Some(137));
                        crate::editor::combat::TEST_AIRDROP.set(Some(crate::weapon::WeaponKind::Mk14));
                    }
                    if let Scenario::Transfer(stop)=scenario {
                        crate::editor::combat::survival::TEST_AIRLIFT_SEED.set(Some(transfer::plan(stop).0));
                    }
                    if clock {
                        crate::editor::combat::survival::TEST_AIRLIFT_SEED.set(insertion.map(storm::seed));
                    }
                    if house {
                        crate::editor::combat::survival::TEST_AIRLIFT_SEED.set(insertion.map(expedition::seed));
                    }
                    if lan {
                        authority::serve(
                            socket,
                            Some(authority::Local {
                                owner,
                                stop: rx,
                                addresses: vec![],
                                empty_lobby: true,
                            }),
                        )
                    } else {
                        authority::serve_loop(socket, None, Some(rx))
                    }
                })
                .unwrap();
            let mut cfg = RoomConfig {
                fog_of_war: house || clock,
                ..Default::default()
            };
            let mut profile = crate::profile::Profile::legacy();
            profile.combat.cp_target_score = 20.;
            profile.combat.cp_score_rate = 20.;
            let scope = crate::profile::enter(Some(std::sync::Arc::new(profile)));
            cs[0].create_room("A".into(), 0, cfg);
            drop(scope);
            until(&mut cs, |c| c[0].lobby.is_some());
            let code = cs[0].lobby.as_ref().unwrap().code.clone();
            cs[1].join_room(code.clone(), "B".into(), 1);
            until(&mut cs, |c| c[1].lobby.is_some());
            if islands {
                let players=if transit.is_some(){2}else if berth.is_some_and(|p|matches!(p.x,93|173)){6}else{2};
                for i in 2..players{
                    cs.push(NetClient::connect(&addr).unwrap());
                    cs[i].join_room(code.clone(),format!("crew{i}"),1);
                    until(&mut cs,|c|c[i].lobby.is_some());
                }
                let frost=berth.is_some_and(|p|p.x==181);
                if berth.is_some() || insertion.is_some(){
                    cs[players].join_as(code.clone(),"watch".into(),0,true);
                    until(&mut cs,|c|c[players].lobby.is_some());
                }
                cfg.survival = true;
                cs[0].host_set_config(cfg);
                until(&mut cs, |peers| peers[..players].iter().all(|peer| {
                    peer.valley_v2 && peer.lobby.as_ref().unwrap().config.is_survival()
                }));
                for ruin in [Ruin::Archipelago, Ruin::Frost, Ruin::Delta, Ruin::Archipelago] {
                    cs[0].send(&ClientPacket::HostSetCustomMap(ruin.packet()));
                    until(&mut cs, |peers| peers[..players].iter().all(|peer| {
                        peer.lobby.as_ref().unwrap().custom_map.as_ref()
                            .is_some_and(|m| m.cells == ruin.packet().cells)
                    }));
                }
                if frost {
                    cs[0].send(&ClientPacket::HostSetCustomMap(Ruin::Frost.packet()));
                    until(&mut cs,|c|c.iter().all(|peer|peer.lobby.as_ref().unwrap().custom_map.as_ref().is_some_and(CustomMap::is_frost)));
                }
                if let Some(r)=insertion {
                    cs[0].send(&ClientPacket::HostSetCustomMap(r.packet()));
                    until(&mut cs, |peers| peers.iter().all(|peer|peer.lobby.as_ref().unwrap().custom_map.as_ref().is_some_and(|m|m.cells==r.packet().cells)));
                }
                cfg.team_preset = 1;
                cs[0].host_set_config(cfg);
                for c in &cs[1..players]{c.update_player(1,None,true);}
                until(&mut cs, |peers| peers[..players].iter().all(|peer| {
                    let lobby = peer.lobby.as_ref().unwrap();
                    lobby.config.team_preset == 1 && if berth.is_some() || insertion.is_some(){lobby.slots.iter().filter(|s|!s.spectator).all(|s|s.ready)}else{lobby.slots.iter().all(|s| s.ready)}
                }));
                cs[0].host_start_match();
                until(&mut cs, |peers| peers[..players].iter().all(|peer| {
                    peer.pending_match_start.is_some() && peer.latest_snapshot.is_some()
                }));
                if let Scenario::Transfer(stop)=scenario {
                    transfer::run(&mut cs,stop,lan);
                    tx.send(()).unwrap();
                    worker.join().unwrap();
                    continue;
                }
                if clock {
                    storm::run(&mut cs, insertion.unwrap(), lan);
                    tx.send(()).unwrap();
                    worker.join().unwrap();
                    continue;
                }
                if house {
                    expedition::run(&mut cs, insertion.unwrap(), lan, matches!(scenario,Scenario::Handoff));
                    tx.send(()).unwrap();
                    worker.join().unwrap();
                    continue;
                }
                if let Some(ruin)=insertion {
                    use crate::editor::combat::survival::airlift::Phase;
                    until(&mut cs,|c|c.iter().all(|p|p.latest_snapshot.as_ref().is_some_and(|s|s.transport.is_some())));
                    let init=cs[0].pending_match_start.as_ref().unwrap();
                    let board=decode_board_rle(init.board_side,&init.board_rle);
                    assert_eq!(board.survey(),ruin.board().survey());
                    let match_id=init.match_id;
                    let route=cs[0].latest_snapshot.as_ref().unwrap().transport.as_ref().unwrap().clone();
                    for (i,peer) in cs.iter().enumerate(){
                        let snap=peer.latest_snapshot.as_ref().unwrap();
                        let f=snap.transport.as_ref().unwrap();
                        assert_eq!((f.from,f.to),(route.from,route.to));
                        assert_eq!(snap.prep_timer,0.);
                        if i<players {
                            assert_eq!(f.rider(i).unwrap().phase,Phase::Cabin);
                            peer.send(&ClientPacket::Deploy{match_id,seq:1,point:3,ready:true});
                        }else{ assert_eq!(f.crew.len(),players); }
                    }
                    until(&mut cs,|c|c[0].latest_snapshot.as_ref().unwrap().transport.as_ref().unwrap().clock>=1.);
                    let first_edge = cs[0].send_input(NetInput{flags:INPUT_JUMP|INPUT_PRESSED|INPUT_INTERACT,..Default::default()});
                    let mut last_sent = Instant::now();
                    until(&mut cs,|c|{
                        if impaired && last_sent.elapsed() >= Duration::from_millis(16) {
                            c[0].send_input(NetInput::default());
                            last_sent = Instant::now();
                        }
                        let snap=c[players].latest_snapshot.as_ref().unwrap();
                        let r=snap.transport.as_ref().unwrap();
                        r.rider(0).is_some_and(|a|a.phase==Phase::Freefall) && r.rider(1).unwrap().phase==Phase::Cabin
                    });
                    let late=cs.len();
                    cs.push(NetClient::connect(&addr).unwrap());
                    cs[late].join_as(code.clone(),"late-watch".into(),0,true);
                    until(&mut cs,|c|c[late].pending_match_start.as_ref().is_some_and(|m|m.spectator)
                        && c[late].latest_snapshot.as_ref().and_then(|s|s.transport.as_ref())
                            .is_some_and(|r| r.from==route.from && r.to==route.to && r.clock>=1.
                            && r.rider(0).is_some_and(|a|a.phase==Phase::Freefall)
                            && r.rider(1).is_some_and(|a|a.phase==Phase::Cabin)));
                    for cutoff in [4.,7.] {
                        until(&mut cs,|c|{
                            c[0].send_input(NetInput{flags:INPUT_RUN|INPUT_HELD|INPUT_INTERACT,..Default::default()});
                            let snap=c[players].latest_snapshot.as_ref().unwrap();
                            let r=snap.transport.as_ref().unwrap();
                            if impaired {
                                assert_eq!(snap.local_shots, 0);
                                if r.clock >= 2. && r.clock < 4. {
                                    assert_eq!(r.rider(0).unwrap().phase, Phase::Freefall);
                                }
                                let local = c[0].latest_snapshot.as_ref().unwrap();
                                if r.clock > 2. {
                                    assert!(local.ack_input_seq >= first_edge);
                                    assert_eq!(local.local_shots, 0);
                                }
                            }
                            r.clock>=cutoff
                        });
                    }
                    cs[1].send_input(NetInput{flags:INPUT_JUMP,..Default::default()});
                    until(&mut cs, |c|{
                        let snap=c[1].latest_snapshot.as_ref().unwrap();
                        snap.transport.as_ref().unwrap().rider(1).unwrap().elapsed>0.7
                    });
                    cs[1].send_input(NetInput{flags:INPUT_JUMP,..Default::default()});
                    until(&mut cs, |c| c[1].latest_snapshot.as_ref().unwrap().transport.as_ref().unwrap().rider(1).unwrap().phase==Phase::Canopy);
                    for time in [11.,16.,21.,26.,31.,36.,41.,46.,51.,56.,61.] {
                        until(&mut cs,|c|{
                            c[1].send_input(NetInput{flags:INPUT_RUN,..Default::default()});
                            let snap=c[players].latest_snapshot.as_ref().unwrap();
                            snap.transport.as_ref().is_none_or(|r|r.clock>=time)
                        });
                        if cs[players].latest_snapshot.as_ref().unwrap().transport.is_none(){break;}
                    }
                    until(&mut cs,|c|c.iter().all(|p|p.latest_snapshot.as_ref().unwrap().transport.is_none()));
                    let s=cs[players].latest_snapshot.as_ref().unwrap();
                    let positions:Vec<_>=(0..players).map(|i|{
                        let f=s.fighters.iter().find(|f|f.slot as usize==i).unwrap();
                        let p=vec2(f.x,f.y);
                        assert!(f.hp>0.&&!board.water(p)&&!board.blocked(p,5.));
                        p
                    }).collect();
                    assert!(positions[0].distance(positions[1])>400.);
                    println!("airlift UDP {ruin:?} lan={lan}, {positions:?}");
                    if let Some(link) = relay {
                        let stats = link.finish();
                        println!("impaired {ruin:?} LAN={lan} {stats:?}");
                        assert_eq!(stats.lost_edges, 3);
                        assert!(stats.lost > 0 && stats.repeated > 0 && stats.reordered > 0);
                    }
                    cs[1].leave_room();
                    cs[1].join_as(code.clone(),"returning".into(),1,true);
                    until(&mut cs,|c|c[1].pending_match_start.as_ref().is_some_and(|m|m.spectator));
                    tx.send(()).unwrap();
                    worker.join().unwrap();
                    continue;
                }
                for (i, peer) in cs[..players].iter().enumerate() {
                    let init = peer.pending_match_start.as_ref().unwrap();
                    let board = decode_board_rle(init.board_side, &init.board_rle);
                    if frost {assert_eq!(board.survey(), Some(crate::editor::delta::Survey::Frost));}else{assert_eq!(board.survey(), Some(crate::editor::delta::Survey::Archipelago));}
                    assert_eq!(init.spawn_points.len(), 20);
                    let snap = peer.latest_snapshot.as_ref().unwrap();
                    if frost{assert_eq!(snap.shut.len(),150);}else{assert_eq!(snap.shut.len(), 179);}
                    assert_eq!(snap.guard_plan.is_some(), i == 0);
                    peer.send(&ClientPacket::Deploy {
                        match_id: init.match_id, seq: 1, point: i as u8, ready: true,
                    });
                }
                until(&mut cs, |peers| peers[..players].iter().all(|peer| {
                    peer.latest_snapshot.as_ref().is_some_and(|s| s.prep_timer == 0. && s.air.flight.is_some())
                }));
                assert_eq!(cs[0].latest_snapshot.as_ref().unwrap().guard_positions.len(), 10);
                assert!(cs[1].latest_snapshot.as_ref().unwrap().guard_positions.is_empty());
                if matches!(scenario,Scenario::Broadside) {
                    broadside::run(&mut cs,transit.unwrap(),lan);
                    tx.send(()).unwrap();
                    worker.join().unwrap();
                    continue;
                }
                if let Some(p)=berth{
                    if frost{
                        cs[0].send_input(NetInput{move_x:100,..Default::default()});
                        until(&mut cs,|c|c[0].latest_snapshot.as_ref().unwrap().local_motion.ice[0]>25.);
                        cs[0].send_input(NetInput::default());
                        until(&mut cs,|c|c[0].latest_snapshot.as_ref().unwrap().local_motion.ice[0]<5.);
                    }else{
                        if let Some(stop)=transit {
                            harbor::cross(&mut cs,stop);
                        } else if p.x==173 {
                            // C1 leaves eastbound, turns through 180 degrees,
                            // then berths port-side again. Walk in from the quay.
                            until(&mut cs, |peers| {
                                let mut ready=true;
                                for (i,c) in peers[..players].iter_mut().enumerate() {
                                    let s=c.latest_snapshot.as_ref().unwrap();
                                    let Some(f)=s.fighters.iter().find(|f|f.slot as usize==i) else{return false};
                                    let d=s.boats[4].deck();
                                    let pos=vec2(f.x,f.y);
                                    let x=if d.local(pos).y < -65. {0.} else {(i as f32-2.5)*17.};
                                    let delta=d.world(vec2(x,-56.))-pos;
                                    let dir=if delta.length()>6. {
                                        ready=false;
                                        delta.normalize()*100.
                                    } else {Vec2::ZERO};
                                    c.send_input(NetInput{move_x:dir.x as i8,move_y:dir.y as i8,..Default::default()});
                                }
                                ready
                            });
                            for cutoff in [10.,5.,0.] {
                                until(&mut cs,|c| c.iter().all(|peer|
                                    peer.latest_snapshot.as_ref().unwrap().boats[4].wait<=cutoff));
                            }
                            for y in [87.,104.,119.,124.] {
                                until(&mut cs, |c| c.iter().all(|peer| {
                                    let s=peer.latest_snapshot.as_ref().unwrap();
                                    let v=&s.boats[4];
                                    let d=v.deck();
                                    v.pos().y >= y*32. && v.seats==[None;2] &&
                                    (0..players as u8).all(|id| s.fighters.iter().any(|f| {
                                        let pos=vec2(f.x,f.y);
                                        let goal=vec2((id as f32-2.5)*17.,-56.);
                                        f.slot==id && !f.diving && d.holds(pos) && d.local(pos).distance(goal)<10.
                                    }))
                                }));
                            }
                            until(&mut cs, |c|c.iter().all(|peer|{
                                let v=&peer.latest_snapshot.as_ref().unwrap().boats[4];
                                v.back && v.speed==0. && v.ramp()==1. && v.deck().axis().x < -0.9999
                            }));
                            for end in [vec2(0.,-56.),vec2(0.,-232.)] {
                                until(&mut cs, |peers| {
                                    let c=&mut peers[0];
                                    let s=c.latest_snapshot.as_ref().unwrap();
                                    let d=s.boats[4].deck();
                                    let f=s.fighters.iter().find(|f|f.slot==0).unwrap();
                                    let pos=vec2(f.x,f.y);
                                    let delta=d.world(end)-pos;
                                    let done=delta.length()<5.;
                                    let dir=if done {Vec2::ZERO} else {delta.normalize()*100.};
                                    if done && end.y < -200. {assert!(!d.holds(pos)&&!d.walkway(pos));}
                                    c.send_input(NetInput{move_x:dir.x as i8,move_y:dir.y as i8,..Default::default()});
                                    done
                                });
                            }
                            println!("UDP C1 six unseated riders rounded cape, walked to North Gate");
                        }else if p.x==93 {
                            until(&mut cs,|peers|{
                                let mut both=true;
                                for (i,c) in peers[..players].iter_mut().enumerate(){
                                    let s=c.latest_snapshot.as_ref().unwrap();
                                    let Some(f)=s.fighters.iter().find(|f|f.slot as usize==i) else{return false;};
                                    let v=&s.boats[0];
                                    let pos=vec2(f.x,f.y);
                                    let dest=v.deck().world(vec2(if v.deck().local(pos).y>51.{0.}else{(i as f32-2.5)*18.},35.));
                                    let delta=dest-pos;
                                    if delta.length()>7. {
                                        both=false;
                                        let dir=delta.normalize()*100.;
                                        c.send_input(NetInput{move_x:dir.x as i8, move_y:dir.y as i8,..Default::default()});
                                    }else{c.send_input(NetInput::default());}
                                }
                                both
                            });
                            until(&mut cs,|c|c.iter().all(|peer|{
                                let s=peer.latest_snapshot.as_ref().unwrap();
                                let v=&s.boats[0];
                                v.speed>35. && (0..players as u8).all(|id|s.fighters.iter().any(|f|f.slot==id && v.deck().holds(vec2(f.x,f.y))))
                            }));
                            // Verify the moving frame at cruise speed, the return
                            // to zero speed at the second berth and walking off it.
                            for mark in [112.,138.]{
                                until(&mut cs,|c|c.iter().all(|peer|{
                                    let s=peer.latest_snapshot.as_ref().unwrap();
                                    let v=&s.boats[0];
                                    v.pos().x>mark*32. && (0..players as u8).all(|id|s.fighters.iter().any(|f|f.slot==id && v.deck().holds(vec2(f.x,f.y))))
                                }));
                            }
                            until(&mut cs,|c|c.iter().all(|peer|{
                                let v=&peer.latest_snapshot.as_ref().unwrap().boats[0];
                                v.leg==1 && v.ramp()==1.
                            }));
                            let mut stage=0;
                            until(&mut cs,|c|{
                                let peer=&mut c[0];
                                let s=peer.latest_snapshot.as_ref().unwrap();
                                let f=s.fighters.iter().find(|f|f.slot==0).unwrap();
                                let v=&s.boats[0];
                                let pos=vec2(f.x,f.y);
                                let target=match stage {
                                    0=>v.deck().world(vec2(38.,35.)),
                                    1=>v.deck().world(vec2(38.,-36.)),
                                    2=>v.deck().world(vec2(7.,-38.)),
                                    3=>v.pier(),
                                    _=>center(ivec2(154,73))
                                };
                                let delta=target-pos;
                                if delta.length()<6. {
                                    stage+=1;
                                    if stage==5{
                                        let landed=!v.deck().holds(pos)&&!v.deck().walkway(pos);
                                        peer.send_input(NetInput::default());
                                        return landed;
                                    }
                                }
                                let dir=delta.normalize_or_zero()*100.;
                                peer.send_input(NetInput{move_x:dir.x as i8,move_y:dir.y as i8,..Default::default()});
                                false
                            });
                            // Second player jumps over the seaward rail and swims back
                            // against the side. Neither dive nor interact may attach them.
                            let mut jumped=false;
                            until(&mut cs,|peers|{
                                let c=&mut peers[1];
                                let s=c.latest_snapshot.as_ref().unwrap();
                                let f=s.fighters.iter().find(|f|f.slot==1).unwrap();
                                let d=s.boats[0].deck();
                                let dir=d.axis().perp()*100.;
                                jumped |= f.lift>0.;
                                let outside=d.local(vec2(f.x,f.y)).y>102.;
                                c.send_input(NetInput{move_x:dir.x as i8,move_y:dir.y as i8,flags:INPUT_JUMP,..Default::default()});
                                outside
                            });
                            assert!(jumped);
                            let mut wet=None;
                            until(&mut cs,|peers|{
                                let c=&mut peers[1];
                                let s=c.latest_snapshot.as_ref().unwrap();
                                let f=s.fighters.iter().find(|f|f.slot==1).unwrap();
                                let d=s.boats[0].deck();
                                let p=vec2(f.x,f.y);
                                assert!(!d.holds(p)&&!d.walkway(p));
                                let dir=-d.axis().perp()*100.;
                                let tested=f.diving && d.local(p).y<84. && wet.get_or_insert(Instant::now()).elapsed()>Duration::from_millis(600);
                                c.send_input(NetInput{move_x:dir.x as i8,move_y:dir.y as i8,flags:INPUT_DIVE|INPUT_INTERACT,..Default::default()});
                                tested
                            });
                            println!("UDP jumped, dove and remained outside the hull");
                        }else{
                        for c in &mut cs[..2]{c.send_input(NetInput{flags:INPUT_INTERACT,..Default::default()});}
                        until(&mut cs,|c|c.iter().all(|peer|peer.latest_snapshot.as_ref().is_some_and(|s|s.boats.iter().any(|v|v.seats.contains(&Some(0)) && v.seats.contains(&Some(1))))));
                        if p.x==79{
                            let driver=cs[0].latest_snapshot.as_ref().unwrap().boats.iter().find(|v|v.seats.contains(&Some(0))).unwrap().seats[0].unwrap() as usize;
                            cs[driver].send_input(NetInput{move_x:100,..Default::default()});
                        }
                        until(&mut cs,|c|c.iter().all(|peer|peer.latest_snapshot.as_ref().unwrap().boats.iter().any(|v|v.seats.contains(&Some(0)) && v.speed>35.)));
                        }
                        cs[1].leave_room();
                        until(&mut cs,|c|c[players].latest_snapshot.as_ref().unwrap().boats.iter().all(|v|!v.seats.contains(&Some(1))));
                        cs[1].join_as(code.clone(),"returning".into(),1,true);
                        until(&mut cs,|c|c[1].pending_match_start.as_ref().is_some_and(|m|m.spectator)
                            && c[1].latest_snapshot.as_ref().is_some_and(|s|s.boats.len()>=20 && s.boats.iter().all(|v|!v.seats.contains(&Some(1)))));
                        println!("lan {lan} berth {p:?} {players} players + spectator, disconnect cleared, returned as spectator");
                    }
                }
                tx.send(()).unwrap();
                worker.join().unwrap();
                continue;
            }
            if survival {
                if full {
                    cs.push(NetClient::connect(&addr).unwrap());
                    cs[2].join_as(code.clone(), "watch".into(), 0, true);
                    until(&mut cs, |c| c[2].lobby.is_some());
                    cs[3].join_room(code.clone(), "C".into(), 1);
                    until(&mut cs, |c| c[3].lobby.is_some());
                    full_round(&mut cs, cfg);
                } else {
                    survival_rounds(lan, &mut cs, code, cfg, &addr, crowded);
                }
                tx.send(()).unwrap();
                worker.join().unwrap();
                continue;
            }
            // Real sockets and the normal server clock. Only movement and room packets;
            // no access to authority state, damage overrides or clock manipulation.
            fn full_round(cs: &mut [NetClient], mut cfg: RoomConfig) {
                use crate::editor::combat::survival::solo;
                cfg.survival = true;
                cs[0].host_set_config(cfg);
                until(cs, |c| {
                    c.iter().all(|p| p.lobby.as_ref().unwrap().config.survival)
                });
                let mut last = 0;
                for round in 0..2 {
                    for i in [1, 3] {
                        cs[i].update_player(1, None, true);
                    }
                    until(cs, |c| {
                        c[0].lobby
                            .as_ref()
                            .unwrap()
                            .slots
                            .iter()
                            .all(|s| s.spectator || s.ready)
                    });
                    cs[0].host_start_match();
                    until(cs, |c| {
                        c.iter()
                            .all(|p| p.pending_match_start.is_some() && p.latest_snapshot.is_some())
                    });
                    let init = cs[0].pending_match_start.clone().unwrap();
                    let match_id = init.match_id;
                    assert_ne!(last, init.seed);
                    last = init.seed;
                    println!("full clock round={round} match={match_id} seed={last}");
                    if round == 1 {
                        assert!(
                            cs.iter()
                                .all(|p| p.latest_snapshot.as_ref().is_some_and(|s| s.prep_timer
                                    > 0.
                                    && s.observing.is_none()
                                    && s.observe_ack == 0
                                    && !s.match_ended))
                        );
                        return;
                    }
                    let crate::arena::Map::Skirmish(mut setup) = solo() else {
                        unreachable!()
                    };
                    setup.seed = last;
                    let profile = crate::profile::Profile::legacy();
                    let mirror = crate::game::Game::with_tuning(
                        crate::arena::Map::Skirmish(setup),
                        profile.tuning,
                        profile.targets,
                        profile.weapons,
                    );
                    let b = mirror.battle.as_ref().unwrap();
                    let r = b.survival.as_ref().unwrap();
                    let (picks, goals) = ring_route(b);
                    let paths = goals.map(|p| b.board.distances(p));
                    println!(
                        "goals={goals:?}, spawns={:?}",
                        picks.map(|i| b.spawn_points[i])
                    );
                    let mut retry = Instant::now();
                    until(cs, |c| {
                        if Instant::now() >= retry {
                            for (i, k) in [(0, 0), (1, 1), (3, 2)] {
                                c[i].send(&ClientPacket::Deploy {
                                    match_id,
                                    seq: 1,
                                    point: picks[k] as u8,
                                    ready: true,
                                });
                            }
                            retry = Instant::now() + Duration::from_millis(120);
                        }
                        c.iter()
                            .all(|p| p.latest_snapshot.as_ref().unwrap().alive_count == 3)
                    });
                    let start = Instant::now();
                    let mut step = [b.spawn_points[picks[0]], b.spawn_points[picks[1]]];
                    let mut done = [false; 2];
                    let mut old = (0, 0, [0.; 3]);
                    let mut death_follow = false;
                    cs[2].send(&ClientPacket::Observe {
                        match_id,
                        seq: 1,
                        target: Some(3),
                    });
                    loop {
                        for p in cs.iter_mut() {
                            p.poll();
                        }
                        let s = cs[2].latest_snapshot.clone().unwrap();
                        let hp = [0, 1, 3]
                            .map(|i| s.fighters.iter().find(|f| f.slot == i).map_or(0., |f| f.hp));
                        let state = (r.zone(s.time).stage, s.alive_count, hp);
                        if state != old {
                            println!(
                                "wall={:.2} sim={:.2} stage={} alive={} hp={hp:?} follow={:?}",
                                start.elapsed().as_secs_f32(),
                                s.time,
                                state.0,
                                state.1,
                                s.observing
                            );
                            old = state;
                        }
                        assert!(start.elapsed().as_secs() < 550);
                        if s.match_ended {
                            break;
                        }
                        if hp[2] > 0. && s.time > 2. {
                            assert_eq!(s.observing, Some(3));
                        }
                        if hp[2] <= 0. && !death_follow {
                            assert_eq!(s.observing, Some(0));
                            cs[3].send(&ClientPacket::Observe {
                                match_id,
                                seq: 1,
                                target: Some(1),
                            });
                            death_follow = true;
                        }
                        for i in 0..2 {
                            if done[i] {
                                continue;
                            }
                            let f = s.fighters.iter().find(|f| f.slot == i as u8).unwrap();
                            let pos = vec2(f.x, f.y);
                            if pos.distance(center(step[i])) < 5. {
                                if step[i] == goals[i] {
                                    done[i] = true;
                                    println!("seat {i} arrived {pos:?} sim={}", s.time);
                                } else {
                                    step[i] = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                                        .map(|d| step[i] + d)
                                        .into_iter()
                                        .find(|&p| paths[i][index(p)] < paths[i][index(step[i])])
                                        .unwrap();
                                }
                            }
                            let axis = if done[i] {
                                Vec2::ZERO
                            } else {
                                (center(step[i]) - pos).normalize() * 100.
                            };
                            cs[i].send_input(NetInput {
                                move_x: axis.x as i8,
                                move_y: axis.y as i8,
                                aim_x: 1.,
                                switch_slot: 255,
                                ..Default::default()
                            });
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                    assert!(
                        done == [true, true]
                            && death_follow
                            && old.0 == 6
                            && old.2[0] > 0.
                            && old.2[1] == 0.
                    );
                    until(cs, |c| {
                        c.iter().all(|p| {
                            p.latest_snapshot.as_ref().is_some_and(|s| {
                                s.match_ended && s.winner_team == Some(0) && s.alive_count == 1
                            })
                        })
                    });
                    let dead = cs[3].latest_snapshot.as_ref().unwrap();
                    assert_eq!((dead.observe_ack, dead.observing), (1, Some(0)));
                    println!("all 4 clients agree on winner 0, eliminated observer now follows 0");
                    cs[0].host_return_lobby();
                    until(cs, |c| c.iter().all(|p| p.pending_return_lobby));
                }
            }
            fn save_frame(lan: bool, label: &str, seed: u64, snap: &WorldSnapshot) {
                if !lan && let Some(dir) = std::env::var_os("VALLEY_CAPTURE") {
                    let bytes = encode_packet(&(seed, snap)).unwrap();
                    std::fs::write(
                        std::path::PathBuf::from(dir).join(format!("{label}.bin")),
                        bytes,
                    )
                    .unwrap();
                }
            }
            fn survival_rounds(
                lan: bool,
                cs: &mut [NetClient],
                code: String,
                mut cfg: RoomConfig,
                addr: &str,
                crowded: bool,
            ) {
                cs[2].join_as(code.clone(), "watch".into(), 0, true);
                until(cs, |c| c[2].lobby.is_some());
                cfg.survival = true;
                cs[0].host_set_config(cfg);
                until(cs, |c| {
                    c.iter().all(|p| p.lobby.as_ref().unwrap().config.survival)
                });
                let mut last = 0;
                for round in 0..2 {
                    cs[1].update_player(1, None, true);
                    until(cs, |c| {
                        c[0].lobby
                            .as_ref()
                            .unwrap()
                            .slots
                            .iter()
                            .all(|s| s.spectator || s.ready)
                    });
                    cs[0].host_start_match();
                    until(cs, |c| {
                        c.iter()
                            .all(|p| p.pending_match_start.is_some() && p.latest_snapshot.is_some())
                    });
                    let init = cs[0].pending_match_start.clone().unwrap();
                    let match_id = init.match_id;
                    assert_ne!(init.seed, last);
                    last = init.seed;
                    assert_eq!(init.spawn_points.len(), 20);
                    assert_eq!(init.board_side,384);
                    let (revision,posts)=(0,vec![]);
                    until(cs,|c|c[0].latest_snapshot.as_ref().is_some_and(|s|s.tick>5));
                    assert!(cs[0].latest_snapshot.as_ref().unwrap().guard_plan.as_ref().is_some_and(|(v,p)|*v==0&&p.is_empty()));
                    let before=cs.iter().map(|p|p.latest_snapshot.as_ref().unwrap().prep_timer).collect::<Vec<_>>();
                    assert!(before.iter().all(|&t|t>0.&&t<=20.));
                    until(cs,|c|c.iter().enumerate().all(|(i,peer)|peer.latest_snapshot.as_ref().is_some_and(|s|s.prep_timer>0. && if i==0 {s.guard_plan.as_ref().is_some_and(|(v,p)|*v==revision&&p==&posts)} else {s.guard_plan.is_none() && s.guard_positions.is_empty()})));
                    for peer in cs.iter() {
                        let snap = peer.latest_snapshot.as_ref().unwrap();
                        println!("timer before {before:?} slot={} after {}",snap.local_slot,snap.prep_timer);
                        assert!((0.0..=20.).contains(&snap.prep_timer));
                        assert_eq!(snap.shut.len(), crate::editor::delta::doors().len());
                        assert!(snap.shattered.is_empty());
                    }
                    assert!(cs[2].pending_match_start.as_ref().unwrap().spectator);
                    // Simulate losing the guest's first request. Retry the same
                    // sequence at the client cadence until both have an ACK.
                    let mut attempt = 0;
                    let mut next = Instant::now();
                    until(cs, |c| {
                        if Instant::now() >= next {
                            for (i, peer) in c.iter().enumerate() {
                                if attempt == 0 && i == 1 {
                                    continue;
                                }
                                peer.send(&ClientPacket::Deploy {
                                    match_id,
                                    seq: 1,
                                    point: 4,
                                    ready: false,
                                });
                            }
                            next = Instant::now() + Duration::from_millis(120);
                            attempt += 1;
                        }
                        c[..2]
                            .iter()
                            .all(|p| p.latest_snapshot.as_ref().unwrap().deploy_ack == 1)
                    });
                    assert!(attempt >= 2);
                    println!("lost first guest choice, acknowledged after {attempt} attempts");
                    assert_eq!(
                        cs[..2]
                            .iter()
                            .filter(|c| c
                                .latest_snapshot
                                .as_ref()
                                .unwrap()
                                .local_selected_spawn
                                .is_some())
                            .count(),
                        2
                    );
                    for snap in cs.iter().map(|c| c.latest_snapshot.as_ref().unwrap()) {
                        assert!(snap.ally_spawns.iter().all(|&(i, _)| i == snap.local_slot));
                    }
                    use crate::editor::{board::cell, combat::survival::solo};
                    let crate::arena::Map::Skirmish(mut setup) = solo() else {
                        unreachable!()
                    };
                    setup.seed = last;
                    let profile = crate::profile::Profile::legacy();
                    let mirror = crate::game::Game::with_tuning(
                        crate::arena::Map::Skirmish(setup),
                        profile.tuning,
                        profile.targets,
                        profile.weapons,
                    );
                    let b = mirror.battle.as_ref().unwrap();
                    let r = b.survival.as_ref().unwrap();
                    assert_eq!(
                        init.survival_geometry,
                        Some([r.rich[0], r.rich[1], r.focus].map(|p| p.to_array()))
                    );
                    let middle = Vec2::splat(b.board.size() * 0.5);
                    use crate::{editor::{delta, combat::DropItem}, grenade::SlotItem};
                    // The rematch exercises a clear door. A weapon can spawn
                    // inside a component where *every* threshold has loot.
                    // Select the spawn with the same clearance test as the walk;
                    // also replay that crowded room as an independent fixture.
                    let door_goal = |from: &[u16]| {
                        crate::editor::delta::doors().iter().flat_map(|&d| {
                            [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y].map(|v| (d, d + v))
                        }).filter(|&(d, p)| from[index(p)] != u16::MAX && {
                            let at = center(d) + (p - d).as_vec2() * 24.;
                            b.interact_door(at) == Some(d) && if crowded {
                                b.drops.iter().any(|drop| drop.pos.distance(at) <= 8.)
                            } else {
                                b.drops.iter().all(|drop| drop.pos.distance(at) > 28.)
                            }
                        }).min_by_key(|&(_, p)| from[index(p)])
                    };
                    let (k, gun, _) = b
                        .spawn_points
                        .iter()
                        .enumerate()
                        .flat_map(|(k, &p)| {
                            b.drops
                                .windows(2)
                                .map(move |g| (k, g[0], center(p).distance(g[0].pos)))
                        })
                        .filter(|(k, g, distance)| *k != 4 && g.pos.distance(middle) > 950.
                            && *distance < 320.
                            // The fixture needs >=30 paired rounds, one projectile
                            // per trigger and a full cover + pane in a magazine.
                            && matches!(g.item, DropItem::Slot(s) if matches!(s.item, SlotItem::Weapon(w) if w.magazine_fed() && crate::ammo::AmmoCaliber::for_weapon(w).is_some() && {
                                let gun=w.asset_index().map_or(profile.tuning.carbine, |i| profile.tuning.catalog[i]);
                                gun[crate::gun_settings::Field::Pellets] == 1.
                                    && u32::from(gun.capacity()) > 800u32.div_ceil(w.obstacle_hit_units(800, 1.))
                            }))
                            && {
                                let from = b.board.distances(cell(g.pos));
                                from[index(b.spawn_points[*k])] != u16::MAX
                                    && (round == 0 || crowded || door_goal(&from).is_some())
                            })
                        .min_by(|a, b| a.2.total_cmp(&b.2))
                        .unwrap();
                    let second = (0..20)
                        .filter(|&j| j != 4 && center(b.spawn_points[j]).distance(gun.pos) > 1200.)
                        .min_by_key(|&j| {
                            b.drops
                                .iter()
                                .map(|d| center(b.spawn_points[j]).distance(d.pos) as u32)
                                .min()
                                .unwrap()
                        })
                        .unwrap();
                    let picks = [k, second];
                    for (i, c) in cs[..2].iter().enumerate() {
                        c.send(&ClientPacket::Deploy {
                            match_id,
                            seq: 2,
                            point: picks[i] as u8,
                            ready: true,
                        });
                        c.send(&ClientPacket::Deploy {
                            match_id,
                            seq: 1,
                            point: 5,
                            ready: false,
                        });
                    }
                    next = Instant::now() + Duration::from_millis(120);
                    until(cs, |c| {
                        if Instant::now() >= next {
                            for (i, peer) in c[..2].iter().enumerate() {
                                if peer.latest_snapshot.as_ref().unwrap().deploy_ack < 2 {
                                    peer.send(&ClientPacket::Deploy {
                                        match_id,
                                        seq: 2,
                                        point: picks[i] as u8,
                                        ready: true,
                                    });
                                }
                            }
                            next = Instant::now() + Duration::from_millis(120);
                        }
                        c.iter()
                            .all(|p| p.latest_snapshot.as_ref().unwrap().alive_count == 2)
                    });
                    for c in cs.iter() {
                        let snap = c.latest_snapshot.as_ref().unwrap();
                        assert!(
                            snap.local_loadout.iter().all(Option::is_none)
                                && snap.inventory.backpack.is_none()
                        );
                        if snap.local_slot == cs[2].latest_snapshot.as_ref().unwrap().local_slot {
                            let guards:Vec<_>=snap.fighters.iter().filter(|f|f.slot>=16).collect();
                            assert_eq!(guards.len(), posts.len());
                            for (g,post) in guards.iter().zip(&posts) {
                                assert!(vec2(g.x,g.y).distance(center(post.tile(0)))<12.);
                            }
                            println!("LAN={lan} spectator sees {} deployed guards after ready",guards.len());
                        }
                        for f in snap.fighters.iter().filter(|f| f.slot<16) {
                            let (x, y) = init.spawn_points[picks[f.slot as usize]];
                            assert_eq!(vec2(f.x, f.y), center(ivec2(x.into(), y.into())));
                            assert!(f.held.is_none());
                        }
                        println!(
                            "survival LAN={lan} round={round} seed={last} viewer={} bytes={} drops={}",
                            snap.local_slot,
                            encode_packet(snap).unwrap().len(),
                            snap.drops.len()
                        );
                    }
                    if round == 1 {
                        // Walk to the nearest reachable threshold and toggle twice.
                        let start = b.spawn_points[k];
                        let from = b.board.distances(start);
                        let (door, goal) = door_goal(&from).unwrap();
                        if crowded {
                            assert_eq!(start, ivec2(46, 205));
                            assert_eq!(from.iter().filter(|&&v| v < u16::MAX).count(), 63);
                            for (d, step) in [(ivec2(44,200), IVec2::Y), (ivec2(47,210), -IVec2::Y)] {
                                assert!(b.drops.iter().any(|item| item.pos == center(d + step)));
                                assert_eq!(b.interact_door(center(d + step)), None);
                                assert_eq!(b.interact_door(center(d) + step.as_vec2() * 24.), Some(d));
                            }
                        }
                        let dist = b.board.distances(goal);
                        let mut t = start;
                        while t != goal {
                            t = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                                .map(|v| t + v)
                                .into_iter()
                                .find(|&p| dist[index(p)] < dist[index(t)])
                                .unwrap();
                            let start = Instant::now();
                            loop {
                                for peer in cs.iter_mut() {
                                    peer.poll();
                                }
                                let f = cs[0]
                                    .latest_snapshot
                                    .as_ref()
                                    .unwrap()
                                    .fighters
                                    .iter()
                                    .find(|f| f.slot == 0)
                                    .unwrap();
                                let v = center(t) - vec2(f.x, f.y);
                                let done = v.length() < 4.;
                                let axis = if done {
                                    Vec2::ZERO
                                } else {
                                    v.normalize() * 100.
                                };
                                cs[0].send_input(NetInput {
                                    move_x: axis.x as i8,
                                    move_y: axis.y as i8,
                                    aim_x: 1.,
                                    ..Default::default()
                                });
                                if done {
                                    break;
                                }
                                assert!(start.elapsed().as_secs() < 5, "{t:?} {v:?}");
                                thread::sleep(Duration::from_millis(10));
                            }
                        }
                        until(cs, |c| {
                            let f = c[0]
                                .latest_snapshot
                                .as_ref()
                                .unwrap()
                                .fighters
                                .iter()
                                .find(|f| f.slot == 0)
                                .unwrap();
                            let v = center(door) - vec2(f.x, f.y);
                            let done = v.length() <= 25. && v.length() > 22.;
                            let axis = if done {
                                Vec2::ZERO
                            } else {
                                v.normalize() * ((v.length() - 24.) * 9.).clamp(-60., 60.)
                            };
                            c[0].send_input(NetInput {
                                move_x: axis.x as i8,
                                move_y: axis.y as i8,
                                aim_x: 1.,
                                switch_slot: 255,
                                ..Default::default()
                            });
                            done
                        });
                        for seq in [1, 2] {
                            let toggle = ClientPacket::InventoryAction {
                                match_id,
                                seq,
                                action: crate::inventory_action::InventoryAction::Interact,
                            };
                            cs[0].send(&toggle);
                            cs[0].send(&toggle);
                            until(cs, |c| {
                                c[0].latest_snapshot.as_ref().unwrap().inventory_ack == seq
                                    && c.iter().all(|p| {
                                        p.latest_snapshot
                                            .as_ref()
                                            .unwrap()
                                            .shut
                                            .contains(&[door.x as u16, door.y as u16])
                                            == (seq == 2)
                                    })
                            });
                            if crowded {
                                let snap = cs[0].latest_snapshot.as_ref().unwrap();
                                assert!(snap.local_loadout.iter().all(Option::is_none));
                                let at = center(goal);
                                assert!(snap.drops.iter().any(|d| vec2(d.x,d.y).distance(at) < 0.1));
                            }
                            println!(
                                "LAN={lan} door {door:?} closed={} verified on all seats",
                                seq == 2
                            );
                            if seq == 1 {
                                let mut late = NetClient::connect(addr).unwrap();
                                late.join_as(code.clone(), "late-door".into(), 0, true);
                                until(std::slice::from_mut(&mut late), |c| c[0].latest_snapshot.as_ref()
                                    .is_some_and(|s| !s.shut.contains(&[door.x as u16, door.y as u16])));
                                late.leave_room();
                            }
                        }
                        cs[1].leave_room();
                        until(cs, |c| {
                            [0, 2].iter().all(|&i| {
                                c[i].latest_snapshot
                                    .as_ref()
                                    .is_some_and(|s| s.match_ended && s.winner_team == Some(0))
                            })
                        });
                    } else {
                        // Drive the real UDP seat down the tile path and retry the same inventory command.
                        let to = cell(gun.pos);
                        let dist = b.board.distances(to);
                        let mut tile = b.spawn_points[k];
                        let start = Instant::now();
                        while tile != to {
                            tile = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                                .map(|d| tile + d)
                                .into_iter()
                                .find(|&p| dist[index(p)] < dist[index(tile)])
                                .unwrap();
                            loop {
                                for c in cs.iter_mut() {
                                    c.poll();
                                }
                                let snap = cs[0].latest_snapshot.as_ref().unwrap();
                                let f = snap.fighters.iter().find(|f| f.slot == 0).unwrap();
                                let delta = center(tile) - vec2(f.x, f.y);
                                if delta.length() < 5. {
                                    break;
                                }
                                assert!(
                                    start.elapsed() < Duration::from_secs(35),
                                    "{tile:?} {delta:?}"
                                );
                                let axis = delta.normalize() * 100.;
                                cs[0].send_input(NetInput {
                                    move_x: axis.x as i8,
                                    move_y: axis.y as i8,
                                    aim_x: 1.,
                                    switch_slot: 255,
                                    ..Default::default()
                                });
                                thread::sleep(Duration::from_millis(10));
                            }
                        }
                        cs[0].send_input(NetInput {
                            switch_slot: 255,
                            ..Default::default()
                        });
                        // Wait for the stop packet to settle before switching views.
                        until(cs, |c| {
                            c[2].latest_snapshot.as_ref().is_some_and(|s| {
                                s.fighters
                                    .iter()
                                    .any(|f| f.slot == 0 && vec2(f.x, f.y).distance(gun.pos) < 12.)
                            })
                        });
                        let observe = |seq, target| ClientPacket::Observe {
                            match_id,
                            seq,
                            target,
                        };
                        assert!(cs[2].latest_snapshot.as_ref().unwrap().drops.is_empty());
                        cs[0].send(&observe(1, Some(1)));
                        cs[2].send(&observe(80, Some(255)));
                        cs[2].send(&observe(81, Some(2)));
                        cs[2].send(&ClientPacket::Observe {
                            match_id: match_id + 1,
                            seq: 82,
                            target: Some(1),
                        });
                        for (seq, target, label) in
                            [(1, 0, "watch"), (2, 1, "switch"), (3, 0, "return")]
                        {
                            let mut next = Instant::now();
                            until(cs, |c| {
                                if Instant::now() >= next {
                                    c[2].send(&observe(seq, Some(target)));
                                    c[2].send(&observe(seq - 1, Some(1 - target)));
                                    next = Instant::now() + Duration::from_millis(120);
                                }
                                c[2].latest_snapshot.as_ref().is_some_and(|s| {
                                    s.observe_ack == seq && s.observing == Some(target)
                                })
                            });
                            let s = cs[2].latest_snapshot.as_ref().unwrap();
                            let player = cs[0].latest_snapshot.as_ref().unwrap();
                            assert_eq!((player.observing, player.observe_ack), (None, 0));
                            assert!(player.drops.iter().any(|d| d.id == gun.id));
                            let f = s.fighters.iter().find(|f| f.slot == target).unwrap();
                            let pos = vec2(f.x, f.y);
                            let ids = s.drops.iter().map(|d| d.id).collect::<Vec<_>>();
                            let expected = b
                                .drops
                                .iter()
                                .filter(|d| d.pos.distance_squared(pos) <= 420. * 420.)
                                .map(|d| d.id)
                                .collect::<Vec<_>>();
                            assert_eq!(ids, expected);
                            assert_eq!(ids.contains(&gun.id), target == 0);
                            if target == 0 {
                                assert!(pos.distance(middle) > 900.);
                            }
                            println!(
                                "{label} viewer=2 target={target} at={pos:?} legacy_center_distance={} ids={ids:?} gun={} bytes={}",
                                pos.distance(middle),
                                gun.id,
                                encode_packet(s).unwrap().len()
                            );
                            save_frame(lan, label, last, s);
                        }
                        let take = ClientPacket::InventoryAction {
                            match_id,
                            seq: 1,
                            action: crate::inventory_action::InventoryAction::Interact,
                        };
                        cs[2].send(&take);
                        cs[2].send(&observe(4, Some(0)));
                        until(cs, |c| {
                            c[2].latest_snapshot
                                .as_ref()
                                .is_some_and(|s| s.observe_ack == 4)
                        });
                        let watch = cs[2].latest_snapshot.as_ref().unwrap();
                        assert_eq!(watch.inventory_ack, 0);
                        assert!(watch.drops.iter().any(|d| d.id == gun.id));
                        assert!(watch.local_loadout.iter().all(Option::is_none));
                        cs[0].send(&take);
                        cs[0].send(&take);
                        until(cs, |c| {
                            c[0].latest_snapshot.as_ref().is_some_and(|s| {
                                s.inventory_ack == 1
                                    && s.local_loadout.iter().any(Option::is_some)
                                    && s.drops.iter().all(|d| d.id != gun.id)
                            })
                        });
                        until(cs, |c| {
                            c[2].latest_snapshot.as_ref().is_some_and(|s| {
                                s.observing == Some(0) && s.drops.iter().all(|d| d.id != gun.id)
                            })
                        });
                        let watch = cs[2].latest_snapshot.as_ref().unwrap();
                        println!(
                            "pickup observer rejected, owner accepted, observer remaining ids={:?}",
                            watch.drops.iter().map(|d| d.id).collect::<Vec<_>>()
                        );
                        save_frame(lan, "taken", last, watch);
                        cs[2].send(&observe(5, None));
                        until(cs, |c| {
                            c[2].latest_snapshot.as_ref().is_some_and(|s| {
                                s.observe_ack == 5 && s.observing.is_none() && s.drops.is_empty()
                            })
                        });
                        until(cs, |c| {
                            c[0].latest_snapshot
                                .as_ref()
                                .unwrap()
                                .local_motion
                                .switch_left
                                <= 0.
                        });
                        assert_eq!(cs[0].latest_snapshot.as_ref().unwrap().local_ammo, 0);
                        let ammo = b.drops.windows(2).find(|g| g[0].id == gun.id).unwrap()[1];
                        // Pick up at the ammo cell even if the stop packet left us outside its radius.
                        until(cs, |c| {
                            let f = c[0].latest_snapshot.as_ref().unwrap().fighters.iter()
                                .find(|f| f.slot == 0).unwrap();
                            let v = ammo.pos - vec2(f.x, f.y);
                            let done = v.length() < 5.;
                            let axis = if done { Vec2::ZERO } else { v.normalize() * 100. };
                            c[0].send_input(NetInput {
                                move_x: axis.x as i8,
                                move_y: axis.y as i8,
                                aim_x: 1.,
                                switch_slot: 255,
                                ..Default::default()
                            });
                            done
                        });
                        cs[0].send(&ClientPacket::InventoryAction {
                            match_id,
                            seq: 2,
                            action: crate::inventory_action::InventoryAction::Quick(
                                crate::inventory_action::PendingOrigin::Vicinity(
                                    crate::game::VicinityRef::SkirmishDrop(ammo.id),
                                ),
                            ),
                        });
                        until(cs, |c| {
                            c[0].latest_snapshot
                                .as_ref()
                                .is_some_and(|s| s.inventory_ack == 2 && s.local_reserve_ammo >= 30)
                        });
                        cs[0].send_input(NetInput {
                            flags: INPUT_RELOAD,
                            aim_x: 1.,
                            ..Default::default()
                        });
                        until(cs, |c| {
                            c[0].latest_snapshot
                                .as_ref()
                                .is_some_and(|s| s.local_ammo > 0)
                        });
                        // Shoot both a real furnishing and a pane from a reachable firing lane.
                        let furnishings=delta::map().art.iter().enumerate()
                            .filter(|(_,key)| b"bcB".contains(key))
                            .map(|(i,_)|ivec2((i%delta::N) as i32,(i/delta::N) as i32))
                            .collect::<Vec<_>>();
                        let mut tile = cell(ammo.pos);
                        let mut ready = None;
                        for (wood,targets) in [(true,furnishings.as_slice()),(false,delta::panes())] {
                        let from = b.board.distances(tile);
                        let (pane, goal) = targets
                            .iter()
                            .flat_map(|&p| {
                                [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y].map(move |v| (p, p + v * 2))
                            })
                            .filter(|&(p,q)| !b.board.wall((p+q)/2) && from[index(q)]!=u16::MAX)
                            .min_by_key(|&(_, q)| from[index(q)])
                            .unwrap();
                        let dist = b.board.distances(goal);
                        while tile != goal {
                            tile = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                                .map(|v| tile + v)
                                .into_iter()
                                .find(|&t| dist[index(t)] < dist[index(tile)])
                                .unwrap();
                            until(cs, |c| {
                                let f = c[0]
                                    .latest_snapshot
                                    .as_ref()
                                    .unwrap()
                                    .fighters
                                    .iter()
                                    .find(|f| f.slot == 0)
                                    .unwrap();
                                let v = center(tile) - vec2(f.x, f.y);
                                let done = v.length() < 4.;
                                let axis = if done {
                                    Vec2::ZERO
                                } else {
                                    v.normalize() * 100.
                                };
                                c[0].send_input(NetInput {
                                    move_x: axis.x as i8,
                                    move_y: axis.y as i8,
                                    aim_x: 1.,
                                    switch_slot: 255,
                                    ..Default::default()
                                });
                                done
                            });
                        }
                        let DropItem::Slot(slot) = gun.item else { unreachable!() };
                        let SlotItem::Weapon(kind) = slot.item else { unreachable!() };
                        let durability = b.board.obstacle_max_hp(pane);
                        let per_hit = kind.obstacle_hit_units(durability, 1.);
                        if wood { assert!(per_hit > 0 && durability > 0); }
                        let triggers = if wood { u32::from(durability).div_ceil(per_hit) } else { 1 };
                        for hit in 1..=triggers {
                            let start_shots=cs[0].latest_snapshot.as_ref().unwrap().local_shots;
                            let snap = cs[0].latest_snapshot.as_ref().unwrap();
                            let settings = kind.asset_index().map_or(profile.tuning.carbine, |i| profile.tuning.catalog[i]);
                            let mode = fire_mode_from_u8(snap.local_fire_mode).unwrap();
                            let interval = settings[mode.interval_field()];
                            let gap = (interval * SIM_HZ).ceil() as u32;
                            // Issue each subsequent trigger only when the first shot's
                            // cooldown permits it. Keep the response budget below
                            // unchanged and verify release during the whole gap.
                            if let Some((tick, rounds, shots)) = ready {
                                until(cs, |c| {
                                    let state = c[0].latest_snapshot.as_ref().unwrap();
                                    assert_eq!((state.local_ammo, state.local_shots), (rounds, shots));
                                    state.tick >= tick
                                });
                            }
                            // Optional first-aim replay for a reported miss at tick 284.
                            // Do not change the trigger budget or any later cooldown.
                            if ready.is_none() && !crowded {
                                if let Ok(value) = std::env::var("LANTERN_LANE_AIM_TICK") {
                                    let at = value.parse::<u32>().expect("UDP first aim tick");
                                    until(cs, |c| c[0].latest_snapshot.as_ref().unwrap().tick >= at);
                                }
                            }
                            let start = cs[0].latest_snapshot.as_ref().unwrap().tick;
                            println!("lane wood={wood} weapon={kind:?} interval={interval} start={start}");
                            let aim = (pane - goal).as_vec2().normalize();
                            // Turn and settle before firing. A single close-range shot from one
                            // tile away can start beyond the sill with a long muzzle.
                            let target = center(pane) - Vec2::Y * crate::weapon::GRIP_HEIGHT;
                            for _ in 0..20 {
                                cs[0].send_input(NetInput {
                                    flags: INPUT_POINTER, aim_x:aim.x, aim_y:aim.y,
                                    throw_tx:target.x, throw_ty:target.y, ..Default::default()
                                });
                                for c in cs.iter_mut() { c.poll(); }
                                thread::sleep(Duration::from_millis(20));
                            }
                            let before = cs[0].latest_snapshot.as_ref().unwrap();
                            let shooter = before.fighters.iter().find(|f| f.slot == 0).unwrap();
                            println!("pre-trigger tick {} slot {} at {:?} hp {} ammo {} reload {:?} bolt {:?}",
                                before.tick, before.local_active_slot, (shooter.x, shooter.y),
                                shooter.hp, before.local_ammo, shooter.reload, shooter.bolt);
                            for _ in 0..20 {
                                cs[0].send_input(NetInput {
                                    flags: INPUT_PRESSED | INPUT_HELD | INPUT_POINTER,
                                    throw_tx:target.x, throw_ty:target.y,
                                    aim_x: aim.x,
                                    aim_y: aim.y,
                                    switch_slot: 255,
                                    ..Default::default()
                                });
                                thread::sleep(Duration::from_millis(30));
                                for c in cs.iter_mut() {
                                    c.poll();
                                }
                                if cs[0].latest_snapshot.as_ref().unwrap().local_shots > start_shots {
                                    break;
                                }
                            }
                            let snap = cs[0].latest_snapshot.as_ref().unwrap().clone();
                            let fighter=snap.fighters.iter().find(|f| f.slot==0).unwrap();
                            println!("trigger tick {} slot {} at {:?} hp {} ammo {} reserve {} reload {:?} bolt {:?} target {:?} goal {:?}",snap.tick,snap.local_active_slot,(fighter.x,fighter.y),fighter.hp,snap.local_ammo,snap.local_reserve_ammo,fighter.reload,fighter.bolt,pane,goal);
                            assert!(snap.local_shots > start_shots);
                            ready = Some((snap.tick + gap, snap.local_ammo, snap.local_shots));
                            println!("lane end={} ammo={} shots={}",snap.tick,snap.local_ammo,snap.local_shots);
                            println!(
                                "UDP walked to {tile:?}, took {} once, fired {} shots, ammo {}, payload {}",
                                gun.id,
                                snap.local_shots,
                                snap.local_ammo,
                                encode_packet(&snap).unwrap().len()
                            );
                            cs[0].send_input(NetInput { aim_x: aim.x, aim_y: aim.y, switch_slot: 255, ..Default::default() });
                            assert_eq!(snap.local_shots, start_shots + 1);
                            if wood {
                                let hp = u32::from(durability).saturating_sub(per_hit * hit);
                                println!("hit {hit}/{triggers} at {pane:?}, expected {hp}/{durability}, tiles {:?}", snap.damaged_tiles.iter().map(|d|(d.x,d.y,d.hp)).collect::<Vec<_>>());
                                until(cs, |c| c.iter().all(|peer| {
                                    peer.latest_snapshot.as_ref().is_some_and(|s| s.damaged_tiles.iter().any(|d|
                                        d.x == pane.x as i16 && d.y == pane.y as i16 && u32::from(d.hp) == hp))
                                }));
                            }
                        }
                        if wood {
                            let synced=|p:&NetClient|p.latest_snapshot.as_ref().is_some_and(|s|
                                s.damaged_tiles.iter().any(|d|d.x==pane.x as i16 && d.y==pane.y as i16 && d.hp==0));
                            until(cs,|c|c.iter().all(synced));
                            let mut late=NetClient::connect(addr).unwrap();
                            late.join_as(code.clone(),"late-wood".into(),0,true);
                            until(std::slice::from_mut(&mut late),|c|synced(&c[0]));
                            println!("LAN={lan} furniture {pane:?} destroyed, synced both players, observer and late spectator");
                            late.leave_room();
                            continue
                        }
                        let id = b.board.pane_id(pane).unwrap() as u16;
                        let synced = |p: &NetClient| p.latest_snapshot.as_ref().is_some_and(|s|
                            s.shattered.iter().any(|&(pane,_)|pane==id));
                        until(cs, |c| c.iter().all(synced));
                        let mut late = NetClient::connect(addr).unwrap();
                        late.join_as(code.clone(), "late".into(), 0, true);
                        until(std::slice::from_mut(&mut late), |c| synced(&c[0]));
                        assert!(late.pending_match_start.as_ref().unwrap().spectator);
                        println!(
                            "LAN={lan} pane {pane:?} synced to both players, observer and late spectator"
                        );
                        late.leave_room();
                        }
                        cs[0].host_return_lobby();
                        until(cs, |c| c.iter().all(|p| p.pending_return_lobby));
                    }
                }
            }
            for (round, ruin) in [
                Some(Ruin::Kiln),
                Some(Ruin::Court),
                Some(Ruin::Court),
                Some(Ruin::Bridge),
                None,
                Some(Ruin::Moon),
                Some(Ruin::Delta),
                Some(Ruin::Delta),
                None,
            ]
            .into_iter()
            .enumerate()
            {
                let late = round == 6;
                if late {
                    cs.pop().unwrap().leave_room();
                    until(&mut cs, |c| c[0].lobby.as_ref().unwrap().slots.len() == 7);
                }
                let four = round >= 5 && !late;
                if late {
                    cfg.team_preset = 0;
                }
                if four {
                    cfg.team_preset = 2;
                    for i in cs.len()..8 {
                        let mut c = NetClient::connect(&addr).unwrap();
                        c.join_room(code.clone(), format!("seat{i}"), 0);
                        cs.push(c);
                        until(&mut cs, |c| c[i].lobby.is_some());
                    }
                }
                let count = if round == 0 { 2 } else { cs.len() };
                cfg.control_point = round == 1;
                if ruin.is_none() {
                    cfg.seed += 1;
                }
                cs[0].host_set_config(cfg);
                until(&mut cs, |c| {
                    c[..count].iter().all(|p| {
                        p.lobby.as_ref().is_some_and(|l| {
                            l.config.seed == cfg.seed && l.config.control_point == cfg.control_point
                        })
                    })
                });
                if let Some(r) = ruin {
                    cs[0].send(&ClientPacket::HostSetCustomMap(r.packet()));
                }
                until(&mut cs, |c| {
                    c[..count].iter().all(|p| {
                        p.lobby.as_ref().is_some_and(|l| {
                            l.custom_map.as_ref().map(|m| m.side)
                                == ruin.map(|r| r.board().side() as u16)
                        })
                    })
                });
                if round == 6 {
                    assert!(cs.iter().all(|c| c.valley_v2));
                    let old = UdpSocket::bind("127.0.0.1:0").unwrap();
                    old.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                    for pkt in [ClientPacket::ValleyV1, ClientPacket::JoinRoom {
                        code: code.clone(), nickname: "legacy".into(), skin: 0, spectate: true,
                    }] {
                        old.send_to(&encode_packet(&pkt).unwrap(), &addr).unwrap();
                    }
                    let mut buf = [0; 4096];
                    let len = old.recv(&mut buf).unwrap();
                    assert!(matches!(decode_packet::<ServerPacket>(&buf[..len]),Some(ServerPacket::Error(e)) if e.contains("河谷")));
                    let mut peer = NetClient::connect(&old.local_addr().unwrap().to_string()).unwrap();
                    let mut snap = cs[0].lobby.clone().unwrap();
                    let map = snap.custom_map.as_mut().unwrap();
                    map.side = 193;
                    map.cells = vec![(0,193),(1,254)];
                    old.send_to(&encode_packet(&ServerPacket::Lobby(snap)).unwrap(),
                        SocketAddr::from(([127,0,0,1],peer.socket.local_addr().unwrap().port()))).unwrap();
                    until(std::slice::from_mut(&mut peer), |c| c[0].last_error.is_some());
                    assert!(peer.lobby.is_none() && peer.last_error.unwrap().contains("旧版"));
                    println!("V1 rejected in both directions lan={lan}");
                }
                let active = if late {
                    7
                } else if four {
                    8
                } else if round == 3 {
                    3
                } else {
                    2
                };
                if round >= 3 {
                    cs[2].send(&ClientPacket::Spectate(active == 2));
                    if round == 7 {
                        cs[7].send(&ClientPacket::Spectate(false));
                    }
                    until(&mut cs, |c| {
                        c.iter().all(|p| {
                            p.lobby.as_ref().is_some_and(|l| {
                                l.slots.iter().filter(|s| !s.spectator).count() == active
                            })
                        })
                    });
                }
                for (i, p) in cs[..active].iter().enumerate() {
                    p.update_player((i % 3) as u8, if four { None } else { Some(i as u8) }, true);
                }
                until(&mut cs, |c| {
                    c[0].lobby
                        .as_ref()
                        .unwrap()
                        .slots
                        .iter()
                        .all(|s| s.ready || s.spectator)
                });
                assert!(
                    cs[0]
                        .lobby
                        .as_ref()
                        .unwrap()
                        .slots
                        .iter()
                        .all(|s| s.is_human)
                );
                cs[0].host_start_match();
                until(&mut cs, |c| {
                    c[..2].iter().all(|p| p.pending_match_start.is_some())
                });
                if late {
                    let mut observer = NetClient::connect(&addr).unwrap();
                    observer.join_as(code.clone(), "watch".into(), 0, true);
                    cs.push(observer);
                }
                if round == 0 {
                    cs[2].join_as(code.clone(), "C".into(), 2, true);
                }
                until(&mut cs, |c| {
                    c.iter().all(|p| p.pending_match_start.is_some())
                });
                let expected =
                    ruin.map_or_else(|| Board::generate_level(cfg.seed, 8).0, |r| r.board());
                for (i, p) in cs.iter().enumerate() {
                    let a = p.pending_match_start.as_ref().unwrap();
                    assert_eq!(a.spectator, i >= active);
                    if let Some(r) = ruin {
                        let preview = r
                            .points(active)
                            .iter()
                            .map(|p| (p.x as i16, p.y as i16))
                            .collect::<Vec<_>>();
                        assert_eq!(a.spawn_points, preview);
                    } else {
                        let preview = crate::editor::combat::preview_random_spawn_points(
                            &expected, active, cfg.seed,
                        );
                        assert_eq!(
                            a.spawn_points,
                            preview
                                .iter()
                                .map(|p| (p.x as i16, p.y as i16))
                                .collect::<Vec<_>>()
                        );
                    }
                    assert_eq!(decode_board_rle(a.board_side, &a.board_rle), expected);
                    assert_eq!(
                        a.spawn_points,
                        cs[0].pending_match_start.as_ref().unwrap().spawn_points
                    );
                    if i < active {
                        p.send_prep_action(NetPrepAction::RequestDeploy);
                    }
                }
                until(&mut cs, |c| {
                    c.iter().all(|p| {
                        p.latest_snapshot.as_ref().is_some_and(|s| {
                            s.fighters.len() == active && s.fighters.iter().all(|f| f.hp > 0.)
                        })
                    })
                });
                if let Some(r) = ruin {
                    let points = r.points(active);
                    for p in &cs {
                        if r == Ruin::Delta {
                            let snapshot = p.latest_snapshot.as_ref().unwrap();
                            assert_eq!(snapshot.shut.len(), crate::editor::delta::doors().len());
                            assert!(snapshot.shattered.is_empty());
                        }
                        for f in &p.latest_snapshot.as_ref().unwrap().fighters {
                            let i = f.slot as usize;
                            let point = if four && ruin.is_some() {
                                let a = p.pending_match_start.as_ref().unwrap();
                                assert!(a.slots.iter().any(|s| s.slot == f.slot
                                    && s.is_human
                                    && s.team as usize == i / 4));
                                (i % 4) * 2 + i / 4
                            } else {
                                i
                            };
                            assert_eq!(vec2(f.x, f.y), center(points[point]));
                        }
                    }
                }
                println!("lan={lan} round={round} {ruin:?} {active} humans deployed");
                if round == 7 {
                    for waypoint in [Some([125., 135.]), Some([250., 205.]), None] {
                        cs[0].send_input(NetInput {
                            waypoint,
                            ..Default::default()
                        });
                        until(&mut cs, |c| {
                            c[1..4].iter().all(|p| {
                                p.latest_snapshot
                                    .as_ref()
                                    .unwrap()
                                    .waypoints
                                    .first()
                                    .map(|w| w.1)
                                    == waypoint
                            })
                        });
                        assert!(
                            cs[4..].iter().all(|p| p
                                .latest_snapshot
                                .as_ref()
                                .unwrap()
                                .waypoints
                                .is_empty())
                        );
                        println!("LAN={lan} mark={waypoint:?} teammates=3 opponents=4 hidden");
                    }
                }
                if ruin == Some(Ruin::Delta) {
                    let start = center(Ruin::Delta.points(active)[0]);
                    let init = cs[0].pending_match_start.as_ref().unwrap();
                    println!(
                        "WIRE lan={lan} late={late} init_body={} lobby_body={}",
                        encode_packet(init).unwrap().len(),
                        encode_packet(cs[0].lobby.as_ref().unwrap()).unwrap().len()
                    );
                    let now = Instant::now();
                    loop {
                        for c in &mut cs {
                            c.poll();
                        }
                        if cs.iter().all(|c| {
                            c.latest_snapshot
                                .as_ref()
                                .unwrap()
                                .fighters
                                .iter()
                                .any(|f| f.slot == 0 && f.y >= start.y + 20.)
                        }) {
                            break;
                        }
                        assert!(now.elapsed() < Duration::from_secs(5));
                        cs[0].send_input(NetInput {
                            move_y: 100,
                            aim_y: 1.,
                            ..Default::default()
                        });
                        thread::sleep(Duration::from_millis(15));
                    }
                    cs[0].send_input(NetInput::default());
                    println!("WALK lan={lan} all clients confirmed downstream movement");
                }
                if round == 1 || round == 2 {
                    // Script the two human seats through opposite stone doors to the same aisle.
                    let walkers = if round == 1 { 1 } else { 2 };
                    for (x, y) in [
                        (2, 21),
                        (7, 21),
                        (7, 22),
                        (12, 22),
                        (12, 24),
                        (if round == 1 { 26 } else { 24 }, 24),
                    ] {
                        let start = Instant::now();
                        loop {
                            for c in &mut cs {
                                c.poll();
                            }
                            let mut ready = true;
                            for (i, c) in cs[..walkers].iter_mut().enumerate() {
                                let goal = center(ivec2(if i == 0 { x } else { 52 - x }, y));
                                let snap = c.latest_snapshot.as_ref().unwrap();
                                let f = snap
                                    .fighters
                                    .iter()
                                    .find(|f| f.slot == snap.local_slot)
                                    .unwrap();
                                let delta = goal - vec2(f.x, f.y);
                                assert!(
                                    start.elapsed() < Duration::from_secs(14),
                                    "goal {goal:?} delta {delta:?}"
                                );
                                let axis = if delta.length() < 5. {
                                    Vec2::ZERO
                                } else {
                                    ready = false;
                                    delta.normalize() * 100.
                                };
                                c.send_input(NetInput {
                                    move_x: axis.x as i8,
                                    move_y: axis.y as i8,
                                    aim_x: 1.,
                                    ..Default::default()
                                });
                            }
                            if ready {
                                break;
                            }
                            thread::sleep(Duration::from_millis(15));
                        }
                    }
                }
                if round == 2 {
                    let start = Instant::now();
                    for frame in 0..480 {
                        for c in &mut cs {
                            c.poll();
                        }
                        let snap = cs[0].latest_snapshot.as_ref().unwrap();
                        let f = snap.fighters.iter().find(|f| f.slot == 1).unwrap();
                        if f.hp <= 0. {
                            break;
                        }
                        let a = snap.fighters.iter().find(|f| f.slot == 0).unwrap();
                        let d = vec2(f.x - a.x, f.y - a.y).normalize();
                        let flags = match frame % 12 {
                            0 => INPUT_HELD | INPUT_PRESSED,
                            1..=7 => INPUT_HELD,
                            _ => 0,
                        };
                        cs[0].send_input(NetInput {
                            aim_x: d.x,
                            aim_y: d.y,
                            flags,
                            ..Default::default()
                        });
                        thread::sleep(Duration::from_millis(16));
                    }
                    cs[0].send_input(NetInput::default());
                    until(&mut cs, |c| {
                        c.iter().all(|p| {
                            p.latest_snapshot
                                .as_ref()
                                .unwrap()
                                .fighters
                                .iter()
                                .any(|f| f.slot == 1 && f.hp <= 0.)
                        })
                    });
                    until(&mut cs, |c| {
                        c[1].latest_snapshot.as_ref().unwrap().local_respawn_timer <= 0.
                    });
                    cs[1].send_prep_action(NetPrepAction::RequestDeploy);
                    until(&mut cs, |c| {
                        c.iter().all(|p| {
                            p.latest_snapshot
                                .as_ref()
                                .unwrap()
                                .fighters
                                .iter()
                                .any(|f| {
                                    f.slot == 1
                                        && f.hp > 0.
                                        && Ruin::Court
                                            .points(2)
                                            .iter()
                                            .any(|&t| center(t) == vec2(f.x, f.y))
                                })
                        })
                    });
                    println!(
                        "lan={lan} all three clients confirmed death and respawn {:?}",
                        start.elapsed()
                    );
                }
                if round == 1 {
                    until(&mut cs, |c| {
                        c.iter().all(|p| {
                            p.latest_snapshot
                                .as_ref()
                                .is_some_and(|s| s.match_ended && s.winner_team == Some(0))
                        })
                    });
                    println!("lan={lan} three clients confirmed control victory");
                }
                cs[0].host_return_lobby();
                until(&mut cs, |c| c.iter().all(|p| p.pending_return_lobby));
            }
            tx.send(()).unwrap();
            worker.join().unwrap();
        }
    }
}
