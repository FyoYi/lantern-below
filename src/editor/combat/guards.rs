//! Survival patrols use ordinary fighter arms, inventory, collision and damage.
use super::*;
use crate::editor::{
    board::{TILE, cell},
    delta,
};
use std::collections::{HashMap, VecDeque};

pub const FIRST: usize = 16;
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Post {
    #[serde(default = "one")]
    pub count: u8,
    pub points: Vec<[u16; 2]>,
    pub radius: u8,
    pub cycle: bool,
}
fn one() -> u8 {
    1
}
pub fn total(posts: &[Post]) -> usize {
    posts.iter().map(|p| p.count as usize).sum()
}
pub fn roster(posts: &[Post]) -> impl Iterator<Item = &Post> {
    posts
        .iter()
        .flat_map(|p| std::iter::repeat_n(p, p.count as usize))
}
impl Post {
    pub fn itinerary(&self, b: &Board) -> Vec<IVec2> {
        let start = self.tile(0);
        if self.points.len() > 1 {
            let mut points: Vec<_> = (0..self.points.len()).map(|i| self.tile(i)).collect();
            if self.cycle {
                points.push(start);
            }
            return points;
        }
        let mut v = vec![start];
        for d in [IVec2::X, IVec2::Y, -IVec2::X, -IVec2::Y] {
            let t = start + d * (self.radius as i32 * 3 / 4);
            if let Some([x, y]) = snap(b, t) {
                let t = ivec2(x.into(), y.into());
                if self.allows(center(t)) && !v.contains(&t) && !path(b, self, start, t).is_empty()
                {
                    v.push(t);
                }
            }
        }
        if v.len() == 1
            && let Some(t) = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                .into_iter()
                .map(|d| start + d)
                .find(|&p| walkable(b, p))
        {
            v.push(t);
        }
        v.push(start);
        v
    }
    pub fn preview(&self, b: &Board) -> Vec<IVec2> {
        let mut v = vec![self.tile(0)];
        for pair in self.itinerary(b).windows(2) {
            v.extend(path(b, self, pair[0], pair[1]).into_iter().rev());
        }
        v
    }

    pub fn tile(&self, i: usize) -> IVec2 {
        let [x, y] = self.points[i];
        ivec2(x.into(), y.into())
    }
    pub(super) fn allows(&self, p: Vec2) -> bool {
        let radius = self.radius as f32 * TILE;
        let n = self.points.len();
        (0..n).any(|i| {
            let a = center(self.tile(i));
            let b = if i + 1 < n || self.cycle {
                center(self.tile((i + 1) % n))
            } else {
                a
            };
            let d = b - a;
            p.distance(a + d * ((p - a).dot(d) / d.length_squared().max(1.)).clamp(0., 1.))
                <= radius
        })
    }
    pub fn valid(&self, b: &Board) -> bool {
        let n = self.points.len();
        (1..=16).contains(&self.count)
            && (1..=16).contains(&n)
            && (3..=18).contains(&self.radius)
            && (0..n).all(|i| walkable(b, self.tile(i)) && !b.wall(self.tile(i)))
            && (n > 1
                || [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                    .into_iter()
                    .any(|d| walkable(b, self.tile(0) + d)))
            && (1..n + usize::from(self.cycle)).all(|i| {
                let a = self.tile(i - 1);
                let z = self.tile(i % n);
                (a - z).length_squared() <= 48 * 48 && (a == z || !path(b, self, a, z).is_empty())
            })
    }
}
fn walkable(b: &Board, t: IVec2) -> bool {
    b.in_bounds(t) && (!b.wall(t) || b.material_is(t, b'd')) && !b.deep(center(t))
}
pub fn snap(b: &Board, t: IVec2) -> Option<[u16; 2]> {
    (0i32..=8)
        .flat_map(|r| {
            (-r..=r).flat_map(move |x| [-(r - x.abs()), r - x.abs()].map(move |y| t + ivec2(x, y)))
        })
        .find(|&q| walkable(b, q) && !b.wall(q))
        .map(|q| [q.x as u16, q.y as u16])
}
pub fn defaults(board: &Board, seed: u64) -> Vec<Post> {
    let mut rng = seed;
    let mut roll = || {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((rng >> 32) % 11) as i32 - 5
    };
    let mut posts = Vec::new();
    for (x, y, _) in delta::TOWNS {
        if let Some(p) = snap(board, ivec2(x + roll(), y + roll())) {
            posts.push(Post {
                count: 1,
                points: vec![p],
                radius: 14,
                cycle: false,
            });
        }
    }
    for (x, y) in [
        (92, 118),
        (175, 211),
        (281, 271),
        (106, 272),
        (326, 93),
        (105, 65),
    ] {
        let t = ivec2(x + roll(), y + roll());
        let points = [t, t + ivec2(13, 4), t + ivec2(21, -6)]
            .into_iter()
            .filter_map(|p| snap(board, p))
            .collect();
        let post = Post {
            count: 1,
            points,
            radius: 7,
            cycle: false,
        };
        if post.points.len() > 1 && post.valid(board) {
            posts.push(post);
        }
    }
    posts
}
// Bounded, cached cardinal routes. Door thresholds are traversable edges.
fn path(b: &Board, post: &Post, start: IVec2, goal: IVec2) -> Vec<IVec2> {
    let mut parent = HashMap::from([(start, start)]);
    let mut open = VecDeque::from([start]);
    while let Some(t) = open.pop_front() {
        if t == goal {
            let mut route = vec![];
            let mut q = t;
            while q != start {
                route.push(q);
                q = parent[&q];
            }
            return route;
        }
        if parent.len() > 4096 {
            break;
        }
        for d in [IVec2::X, IVec2::Y, -IVec2::X, -IVec2::Y] {
            let q = t + d;
            if !parent.contains_key(&q) && walkable(b, q) && post.allows(center(q)) {
                parent.insert(q, t);
                open.push_back(q);
            }
        }
    }
    vec![]
}
#[derive(Default)]
pub struct Patrol {
    pub alert: u8,
    pub target: Option<usize>,
    pub percent: u8,
    cooldown: f32,
    progress: [f32; MAX_SLOTS],
    memory: [f32; MAX_SLOTS],
    search: Option<(Vec2, f32)>,
    pub(super) stops: Vec<IVec2>,
    pub(super) depart: f32,
    next: usize,
    reverse: bool,
    route: Vec<IVec2>,
    goal: Option<IVec2>,
    door: Option<IVec2>,
    retry: f32,
}
impl Patrol {
    pub(super) fn provoke(&mut self, i: usize) {
        self.progress[i] = 4.;
        self.memory[i] = 6.;
    }
    pub(super) fn hear(&mut self, event: SoundEvent, pos: Vec2) {
        self.search = Some((event.pos, 4.));
        if let Some(i) = event.source.filter(|&i| i < FIRST)
            && event.pos.distance(pos) < 140.
            && matches!(
                event.kind,
                SoundKind::Gunshot
                    | SoundKind::HeavyShot
                    | SoundKind::Grenade
                    | SoundKind::Explosion
            )
        {
            self.provoke(i);
        }
    }
    fn observe(&mut self, target: Option<usize>, dt: f32) {
        self.alert = 0;
        self.target = target;
        self.cooldown = (self.cooldown - dt).max(0.);
        for i in 0..FIRST {
            if target == Some(i) {
                self.progress[i] = (self.progress[i] + dt).min(4.);
                self.percent = (self.progress[i] * 25.) as u8;
                self.memory[i] = 4.;
                self.alert = if self.progress[i] >= 4. {
                    4
                } else {
                    1 + (self.progress[i] * 0.75) as u8
                };
            } else if self.memory[i] > 0. {
                self.memory[i] -= dt
            } else {
                self.progress[i] = (self.progress[i] - dt * 0.5).max(0.);
            }
        }
    }
}
impl Battle {
    pub fn guard_warnings(&self, slot: usize) -> Vec<(u8, u8, u8)> {
        let Some(me) = self
            .fighters
            .get(slot)
            .and_then(Option::as_ref)
            .filter(|f| f.alive())
        else {
            return vec![];
        };
        self.fighters[FIRST..]
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let f = f.as_ref()?;
                let g = &f.patrol;
                if !f.alive() || g.target != Some(slot) || !(1..=3).contains(&g.alert) {
                    return None;
                }
                let bearing =
                    ((f.pos - me.pos).to_angle() * 16. / std::f32::consts::TAU).round() as i32;
                Some((i as u8, bearing.rem_euclid(16) as u8, g.percent))
            })
            .collect()
    }
    pub fn local_warnings(&self) -> Vec<(u8, u8, u8)> {
        let Some(r) = &self.survival else {
            return vec![];
        };
        if r.online_alive.is_some() {
            r.warnings.clone()
        } else {
            self.guard_warnings(0)
        }
    }
    pub fn patrol_positions(&self) -> Vec<[f32; 2]> {
        self.fighters[FIRST..]
            .iter()
            .flatten()
            .filter(|f| f.alive())
            .map(|f| f.pos.to_array())
            .collect()
    }

    pub(super) fn patrol_inputs(&mut self, dt: f32) -> [BotInput; MAX_SLOTS] {
        let mut out = [BotInput::default(); MAX_SLOTS];
        let Some(round) = &self.survival else {
            return out;
        };
        let smoke = self.grenades.smoke_occluders();
        let mut doors = Vec::new();
        for (k, post) in roster(&round.posts).enumerate() {
            let i = FIRST + k;
            let Some(f) = self.fighters[i].as_ref().filter(|f| f.alive()) else {
                continue;
            };
            let pos = f.pos;
            let low = f.ammo_and_cap().0 < 4;
            let target = self.fighters[..FIRST]
                .iter()
                .enumerate()
                .filter_map(|(j, v)| {
                    let v = v.as_ref()?;
                    let delta = v.pos - pos;
                    (v.alive()
                        && !v.concealed()
                        && delta.length() < 305.
                        && post.allows(v.pos)
                        && (delta.length() < 80. || delta.normalize_or_zero().dot(f.facing) > -0.1)
                        && fog::has_los_with_smoke(&self.board, pos, v.pos, false, &smoke))
                    .then_some((j, v.pos, v.velocity))
                })
                .min_by_key(|t| pos.distance_squared(t.1) as i32);
            let f = self.fighters[i].as_mut().unwrap();
            let g = &mut f.patrol;
            g.observe(target.map(|t| t.0), dt);
            let cmd = &mut out[i];
            cmd.reload = low;
            if let Some((j, p, v)) = target {
                g.search = Some((p, 4.));
                let delta = p - pos;
                cmd.aim = (delta + v * (delta.length() / 1100.)).normalize_or_zero();
                cmd.ads = true;
                cmd.held = g.alert == 4 && g.cooldown <= 0.;
                if cmd.held {
                    g.cooldown = 0.29;
                }
                cmd.pressed = cmd.held;
                if g.alert == 4 {
                    let side = if ((self.time * 1.6) as usize + j + k) % 2 == 0 {
                        1.
                    } else {
                        -1.
                    };
                    cmd.movement = cmd.aim.perp() * side * 0.65
                        + cmd.aim
                            * if low || delta.length() < 108. {
                                -0.65
                            } else {
                                0.2
                            };
                    if low || f.arm.is_reloading() {
                        // Retreat towards the nearest reachable sight break during reload.
                        let mut best = f32::MAX;
                        for d in [cmd.aim.perp(), -cmd.aim.perp(), -cmd.aim] {
                            for n in 1..=3 {
                                let q = pos + d * TILE * n as f32;
                                if !post.allows(q)
                                    || self.board.blocked(q, RADIUS)
                                    || self.board.deep(q)
                                {
                                    break;
                                }
                                if !fog::has_line_of_sight(&self.board, q, p, false)
                                    && pos.distance(q) < best
                                {
                                    cmd.movement = d;
                                    best = pos.distance(q);
                                }
                            }
                        }
                    }
                    if !post.allows(pos + cmd.movement * 12.)
                        || self.board.deep(pos + cmd.movement * 12.)
                    {
                        cmd.movement = Vec2::ZERO;
                    }
                }
                continue;
            }
            if let Some((p, s)) = g.search {
                g.search = (s > dt && post.allows(p)).then_some((p, s - dt));
            }
            if let Some(t) = g.door {
                let dist = center(t).distance(pos);
                if dist > 25. && dist < 44. && !self.board.wall(t) && g.route.last() != Some(&t) {
                    doors.push((i, t, true));
                    g.door = None;
                }
            }
            let here = cell(pos);
            if g.depart > 0. {
                g.depart -= dt;
                continue;
            }
            let n = post.points.len();
            let goal = if let Some((p, _)) = g.search {
                cell(p)
            } else if n > 1 {
                if center(post.tile(g.next)).distance(pos) < 5. {
                    if post.cycle {
                        g.next = (g.next + 1) % n
                    } else {
                        if g.next == 0 {
                            g.reverse = false
                        } else if g.next + 1 == n {
                            g.reverse = true
                        }
                        if g.reverse { g.next -= 1 } else { g.next += 1 }
                    }
                }
                post.tile(g.next)
            } else {
                if g.stops.is_empty() {
                    g.stops = post.itinerary(&self.board);
                }
                if center(g.stops[g.next]).distance(pos) < 5. {
                    g.next = (g.next + 1) % g.stops.len();
                }
                g.stops[g.next]
            };
            g.retry -= dt;
            if g.goal != Some(goal) || g.retry <= 0. && g.route.is_empty() {
                g.goal = Some(goal);
                g.route = path(&self.board, post, here, goal);
                g.retry = 0.6;
            }
            if g.route
                .last()
                .is_some_and(|&t| center(t).distance(pos) < 3.)
            {
                g.route.pop();
            }
            if let Some(&t) = g.route.last() {
                if self.board.material_is(t, b'd')
                    && self.board.wall(t)
                    && pos.distance(center(t)) <= 43.
                {
                    doors.push((i, t, false));
                    g.door = Some(t);
                }
                cmd.movement = (center(t) - pos).normalize_or_zero();
                cmd.aim = cmd.movement;
            } else if let Some((p, _)) = g.search {
                cmd.aim = (p - pos).normalize_or_zero();
            }
        }
        for (i, t, close) in doors {
            if self.board.wall(t) != close {
                self.toggle_threshold(i, t);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    #[test]
    fn valley_guard_house_routes() {
        let valley = delta::map();
        for &(x, y, w, h) in &valley.homes {
            let goal = ivec2(x + w / 2, y + h / 2);
            let post = Post {
                count: 1,
                points: vec![[goal.x as u16, goal.y as u16]],
                radius: 18,
                cycle: false,
            };
            for &door in delta::doors()
                .iter()
                .filter(|d| (x..x + w).contains(&d.x) && (y..y + h).contains(&d.y))
            {
                let outward = if door.x == x {
                    -IVec2::X
                } else if door.x == x + w - 1 {
                    IVec2::X
                } else if door.y == y {
                    -IVec2::Y
                } else {
                    IVec2::Y
                };
                let route = path(&valley.board, &post, door + outward, goal);
                assert!(
                    !route.is_empty() && route.contains(&door),
                    "guard door {door:?}"
                );
            }
        }
    }
    #[test]
    fn watch_memory_and_reset() {
        let mut g = Patrol::default();
        for _ in 0..90 {
            g.observe(Some(0), 1. / 60.);
        }
        assert_eq!(g.alert, 2);
        let before = g.progress[0];
        for _ in 0..180 {
            g.observe(None, 1. / 60.);
        }
        assert_eq!(g.progress[0], before);
        for _ in 0..155 {
            g.observe(Some(0), 1. / 60.);
        }
        assert_eq!(g.alert, 4);
        for _ in 0..800 {
            g.observe(None, 1. / 60.);
        }
        assert_eq!(g.progress[0], 0.);
        g.provoke(1);
        g.observe(Some(1), 0.01);
        assert_eq!(g.alert, 4);
    }
    #[test]
    fn patrol_live_fire() {
        let mut g = Game::for_map(survival::solo());
        let b = g.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts = vec![Post {
            count: 1,
            points: vec![[300, 300]],
            radius: 8,
            cycle: false,
        }];
        for x in 292..309 {
            for y in 292..309 {
                b.board.set_cell(ivec2(x, y), CellKind::Floor);
            }
        }
        b.set_human_spawn_choice(SpawnChoice::Point(0));
        b.request_human_respawn();
        b.deploy_survival(21.);
        let pos = center(ivec2(304, 300));
        b.fighters[FIRST].as_mut().unwrap().facing = Vec2::X;
        assert_eq!(b.survivors(), 1);
        let human = b.fighters[0].as_mut().unwrap();
        human.pos = pos;
        human.cover.hidden = true;
        b.patrol_inputs(3.);
        assert_eq!(b.fighters[FIRST].as_ref().unwrap().patrol.alert, 0);
        b.fighters[0].as_mut().unwrap().cover.hidden = false;
        b.board.set_cell(ivec2(302, 300), CellKind::StoneHigh);
        b.patrol_inputs(3.);
        assert_eq!(b.fighters[FIRST].as_ref().unwrap().patrol.alert, 0);
        b.board.set_cell(ivec2(302, 300), CellKind::Floor);
        b.grenades.smokes.push(crate::grenade::SmokeCloud {
            pos: center(ivec2(302, 300)),
            radius: 35.,
            remaining: 5.,
            max_duration: 8.,
        });
        b.patrol_inputs(3.);
        assert_eq!(b.fighters[FIRST].as_ref().unwrap().patrol.alert, 0);
        b.grenades.smokes.clear();
        b.fighters[0].as_mut().unwrap().pos = center(ivec2(309, 300));
        b.patrol_inputs(3.);
        assert_eq!(b.fighters[FIRST].as_ref().unwrap().patrol.alert, 0);
        for tick in 0..900 {
            b.update_step(Some((pos, 0., -Vec2::X)), 1. / 60., true);
            if tick == 230 {
                assert_eq!(b.human().unwrap().hp, max_hp());
                assert_eq!(b.fighters[FIRST].as_ref().unwrap().patrol.alert, 3);
            }
            if b.survivors() == 0 {
                println!("killed at tick {tick}");
                return;
            }
        }
        panic!(
            "guard failed to kill: hp={}, alert={}",
            b.human().unwrap().hp,
            b.fighters[FIRST].as_ref().unwrap().patrol.alert
        );
    }

    #[test]
    fn guard_break_contact_and_inventory() {
        let mut game = Game::for_map(survival::solo());
        let b = game.battle.as_mut().unwrap();
        let post = Post {
            count: 1,
            points: vec![[38, 12], [45, 12]],
            radius: 5,
            cycle: false,
        };
        b.survival.as_mut().unwrap().posts = vec![post.clone()];
        b.deploy_survival(21.);
        let at = center(ivec2(41, 12));
        b.fighters[0].as_mut().unwrap().pos = at;
        b.fighters[FIRST].as_mut().unwrap().facing = Vec2::X;
        let initial = b.fighters[FIRST].as_ref().unwrap().arm.rounds().unwrap();
        let mut alerts = Vec::new();
        for frame in 0..310 {
            b.update_step(Some((at, 0., Vec2::X)), 1. / 60., true);
            let guard = b.fighters[FIRST].as_ref().unwrap();
            if alerts.last() != Some(&guard.patrol.alert) {
                alerts.push(guard.patrol.alert);
            }
            if guard.arm.rounds().unwrap() < initial {
                assert!((239..=255).contains(&frame), "first round {frame}");
                println!("first guard round {frame}");
                break;
            }
        }
        assert_eq!(alerts, [1, 2, 3, 4]);
        let rounds = b.fighters[FIRST].as_ref().unwrap().arm.rounds().unwrap();
        assert!(rounds < initial);
        let mut resumed = false;
        for i in 0..800 {
            b.update_step(Some((center(ivec2(54, 12)), 0., Vec2::X)), 1. / 60., true);
            let guard = b.fighters[FIRST].as_ref().unwrap();
            assert!(post.allows(guard.pos));
            assert_eq!(guard.patrol.alert, 0);
            if i > 260 && guard.pos.distance(center(post.tile(1))) < 7. {
                resumed = true;
            }
        }
        let guard = b.fighters[FIRST].as_ref().unwrap();
        assert!(resumed && guard.patrol.search.is_none() && guard.patrol.progress[0] == 0.);
        let reserve = guard
            .inventory
            .ammo_count(AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap());
        assert_eq!(guard.arm.rounds(), Some(rounds));
        assert_eq!(reserve, 60);
        b.player_hit(FIRST, 1000000, DamageSource::Bullet);
        let mut magazines = vec![];
        let mut loose = 0;
        for d in b.drops.iter().filter(|d| d.death.is_some()) {
            match d.item {
                DropItem::Slot(s) if s.item == SlotItem::Weapon(WeaponKind::Carbine) => {
                    magazines.push(s.ammo)
                }
                DropItem::Ammo { caliber, count }
                    if Some(caliber) == AmmoCaliber::for_weapon(WeaponKind::Carbine) =>
                {
                    loose += count
                }
                _ => {}
            }
        }
        assert_eq!(magazines, [Some(rounds)]);
        assert_eq!(loose, reserve);
        println!(
            "warning {alerts:?}, disengaged outside route, returned to waypoint, magazine {initial}->{rounds}, dropped {magazines:?} + {loose}"
        );
    }

    #[test]
    fn threshold_search_and_loot() {
        let mut g = Game::for_map(survival::solo());
        let b = g.battle.as_mut().unwrap();
        let post = Post {
            count: 1,
            points: vec![[31, 41], [31, 46]],
            radius: 5,
            cycle: false,
        };
        assert!(post.valid(&b.board));
        b.survival.as_mut().unwrap().posts = vec![post.clone()];
        b.deploy_survival(21.);
        let t = ivec2(31, 43);
        let inside = center(ivec2(31, 46));
        b.notify_sound_event(SoundEvent::new(
            Some(0),
            center(ivec2(31, 42)),
            SoundKind::RunStep,
        ));
        assert!(b.fighters[FIRST].as_ref().unwrap().patrol.search.is_some());
        let far = center(ivec2(45, 45));
        // A short search expires before the patrol resumes its cross-door route.
        b.fighters[FIRST]
            .as_mut()
            .unwrap()
            .patrol
            .search
            .as_mut()
            .unwrap()
            .1 = 0.3;
        let mut opened = false;
        let mut entered = false;
        for _ in 0..400 {
            b.update_step(Some((far, 0., -Vec2::X)), 1. / 60., true);
            let f = b.fighters[FIRST].as_ref().unwrap();
            assert!(post.allows(f.pos) && f.patrol.alert == 0);
            opened |= !b.board.wall(t);
            entered |= cell(f.pos).y > 43;
            if entered && b.board.wall(t) {
                break;
            }
        }
        assert!(opened && entered && b.board.wall(t));
        println!("heard step, opened {t:?}, entered, closed behind patrol");
        let version = b.board_version;
        for _ in 0..400 {
            b.update_step(Some((far, 0., -Vec2::X)), 1. / 60., true);
            if b.board_version >= version + 2 && b.board.wall(t) {
                break;
            }
        }
        assert!(b.board_version >= version + 2 && b.board.wall(t));
        println!("return crossing reopened and closed threshold");
        b.fighters[FIRST].as_mut().unwrap().pos = inside + Vec2::X * 32.;
        b.fighters[FIRST].as_mut().unwrap().facing = -Vec2::X;
        let human = b.fighters[0].as_mut().unwrap();
        human.pos = inside;
        human.diving = true;
        assert!(!b.patrol_inputs(0.1)[FIRST].held);
        assert_eq!(b.fighters[FIRST].as_ref().unwrap().patrol.alert, 0);
        b.fighters[0].as_mut().unwrap().diving = false;
        b.player_hit(FIRST, 100, DamageSource::Bullet);
        assert!(b.patrol_inputs(0.1)[FIRST].held);
        b.player_hit(FIRST, 1000000, DamageSource::Bullet);
        assert!(
            b.drops
                .iter()
                .any(|d| d.death.is_some() && matches!(d.item, DropItem::Slot(_)))
        );
        assert!(
            b.drops
                .iter()
                .any(|d| d.death.is_some() && matches!(d.item, DropItem::Ammo { .. }))
        );
    }
    #[test]
    fn valley_guard_pair() {
        let mut g = Game::for_map(survival::solo());
        let b = g.battle.as_mut().unwrap();
        let mut post: Post = serde_json::from_str(
            r#"{"points":[[38,12],[45,12],[43,17]],"radius":10,"cycle":true}"#,
        )
        .unwrap();
        assert_eq!(post.count, 1);
        post.count = 2;
        assert!(post.valid(&b.board));
        let route = post.preview(&b.board);
        assert!(
            route
                .windows(2)
                .all(|p| (p[0] - p[1]).length_squared() == 1)
        );
        b.survival.as_mut().unwrap().posts = vec![post];
        b.deploy_survival(21.);
        assert_eq!(b.patrol_positions().len(), 2);
        for src in [
            DamageSource::Bullet,
            DamageSource::Throwable,
            DamageSource::Melee,
        ] {
            assert_eq!(
                b.score_hit_with_cause(FIRST, FIRST + 1, 10000, Vec2::X, src, None, false),
                0
            );
        }
        for _ in 0..240 {
            b.update_step(Some((center(ivec2(230, 290)), 0., Vec2::X)), 1. / 60., true);
            for i in FIRST..FIRST + 2 {
                let f = b.fighters[i].as_ref().unwrap();
                assert!(f.patrol.target.is_none() && f.hp == max_hp());
            }
        }
        assert!(
            b.fighters[FIRST]
                .as_ref()
                .unwrap()
                .pos
                .distance(center(route[0]))
                > 5.
        );
    }
    #[test]
    fn storm_neutral() {
        let mut g = Game::for_map(survival::solo());
        let b = g.battle.as_mut().unwrap();
        b.deploy_survival(21.);
        assert_eq!(b.survivors(), 1);
        b.time = survival::END;
        for _ in 0..8 {
            b.storm_damage(1.);
        }
        assert!(b.fighters[..FIRST].iter().flatten().all(|f| !f.alive()));
        assert!(b.fighters[FIRST..].iter().flatten().any(|f| f.alive()));
        assert!(b.winner().is_none() && b.is_finished());
    }
}
