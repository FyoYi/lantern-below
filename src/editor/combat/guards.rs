//! Survival patrols use ordinary fighter arms, inventory, collision and damage.
use super::*;
use crate::editor::{
    board::{TILE, cell},
    delta,
};
use std::collections::{BinaryHeap, HashMap};

pub const FIRST: usize = 24;
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Post {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub zone: bool,
    #[serde(default)]
    pub spread: bool,
    #[serde(default)]
    pub members: Vec<Member>,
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
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Member {
    pub skin: u8,
    pub hp: u16,
    pub damage: u8,
    pub guns: [Option<WeaponKind>; 2],
    pub armor: u8,
    pub pack: u8,
    pub ammo: [u16; 2],
    pub meds: [u8; 3],
    pub throws: [u8; 3],
}
impl Default for Member {
    fn default() -> Self {
        Self {
            skin: 0,
            hp: 100,
            damage: 10,
            guns: [Some(WeaponKind::Carbine), Some(WeaponKind::Dagger)],
            armor: 1,
            pack: 1,
            ammo: [60, 0],
            meds: [0; 3],
            throws: [0; 3],
        }
    }
}
pub fn valid_plan(posts: &[Post]) -> bool {
    posts.len() <= 20
        && total(posts) <= 20
        && posts.iter().all(|p| {
            p.name.chars().count() <= 12
                && !p.name.chars().any(char::is_control)
                && p.members.len() == p.count as usize
                && p.points.len() >= 2
                && p.members.iter().all(|m| {
                    m.ammo.iter().all(|&n| n <= 500)
                        && m.throws.iter().all(|&n| n <= 10)
                        && m.meds.iter().all(|&n| n <= 20)
                        && m.skin < 5
                        && (20..=200).contains(&m.hp)
                        && (1..=15).contains(&m.damage)
                        && m.armor <= 3
                        && m.pack <= 3
                        && m.guns[0].is_none_or(|w| AmmoCaliber::for_weapon(w).is_some())
                        && m.guns[1].is_none_or(|w| crate::grenade::is_sidearm_weapon(w))
                })
                && p.valid(&delta::map().board)
        })
}
impl Post {
    pub fn simple(&self) -> bool {
        let n = self.points.len();
        if !(3..=16).contains(&n) {
            return false;
        }
        let cross = |a: IVec2, b: IVec2, c: IVec2| (b - a).as_vec2().perp_dot((c - a).as_vec2());
        let mut area = 0.;
        for i in 0..n {
            let a = self.tile(i);
            let b = self.tile((i + 1) % n);
            if a == b {
                return false;
            }
            let c = self.tile((i + 2) % n);
            if cross(a, b, c) == 0. && (b - a).dot(c - b) < 0 {
                return false;
            }
            area += cross(IVec2::ZERO, a, b);
            for j in i + 1..n {
                if j == i + 1 || (j + 1) % n == i {
                    continue;
                }
                let c = self.tile(j);
                let d = self.tile((j + 1) % n);
                if a.min(b).cmple(c.max(d)).all()
                    && c.min(d).cmple(a.max(b)).all()
                    && cross(a, b, c) * cross(a, b, d) <= 0.
                    && cross(c, d, a) * cross(c, d, b) <= 0.
                {
                    return false;
                }
            }
        }
        area != 0.
    }
    pub fn inside(&self, p: Vec2) -> bool {
        let mut yes = false;
        for i in 0..self.points.len() {
            let a = center(self.tile(i));
            let b = center(self.tile((i + 1) % self.points.len()));
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                yes = !yes
            }
        }
        yes
    }
    pub fn floors(&self, b: &Board) -> Vec<IVec2> {
        let mut lo = ivec2(384, 384);
        let mut hi = IVec2::ZERO;
        for i in 0..self.points.len() {
            lo = lo.min(self.tile(i));
            hi = hi.max(self.tile(i));
        }
        (lo.x..=hi.x)
            .flat_map(|x| (lo.y..=hi.y).map(move |y| ivec2(x, y)))
            .filter(|&q| walkable(b, q) && !b.blocked(center(q), RADIUS) && self.inside(center(q)))
            .collect()
    }

    pub fn itinerary(&self, b: &Board) -> Vec<IVec2> {
        let start = self.tile(0);
        if self.points.len() > 1 {
            let mut points: Vec<_> = (0..self.points.len()).map(|i| self.tile(i)).collect();
            if self.cycle || self.zone {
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
        if self.zone && self.inside(p) {
            return true;
        }
        let radius = if self.points.len() == 1 {
            self.radius as f32
        } else {
            5.
        } * TILE;
        let n = self.points.len();
        (0..n).any(|i| {
            let a = center(self.tile(i));
            let b = if i + 1 < n || self.cycle || self.zone {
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
        if self.points.iter().flatten().any(|&v| v >= 384) || !(1..=20).contains(&self.count) {
            return false;
        }
        if self.zone {
            return self.simple() && self.floors(b).len() >= self.count as usize;
        }
        (1..=16).contains(&n)
            && (3..=18).contains(&self.radius)
            && (0..n).all(|i| walkable(b, self.tile(i)) && !b.wall(self.tile(i)))
            && (n > 1
                || [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                    .into_iter()
                    .any(|d| walkable(b, self.tile(0) + d)))
            && (1..n + usize::from(self.cycle)).all(|i| {
                let a = self.tile(i - 1);
                let z = self.tile(i % n);
                a != z && !path(b, self, a, z).is_empty()
            })
    }
}
fn walkable(b: &Board, t: IVec2) -> bool {
    b.in_bounds(t)
        && (!b.wall(t) || b.material_is(t, b'd'))
        && !b.ice(t) && !b.water(center(t))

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
    let islands = board.survey() != Some(delta::Survey::Delta);
    for (x, y, _) in board.survey().unwrap_or(delta::Survey::Delta).towns() {
        if let Some(p) = snap(board, ivec2(x + roll(), y + roll())).or_else(|| {
            if islands {
                snap(board, ivec2(x, y))
            } else {
                None
            }
        }) {
            posts.push(Post {
                name: String::new(),
                zone: false,
                spread: false,
                members: vec![],
                count: 1,
                points: [[-6, -6], [6, -6], [6, 6], [-6, 6]]
                    .map(|[x, y]| [(p[0] as i32 + x) as u16, (p[1] as i32 + y) as u16])
                    .to_vec(),
                radius: 14,
                cycle: false,
            });
        }
    }
    // The six additional bank patrols are specific to Mist Valley.
    for (x, y) in [
        (92, 118),
        (175, 211),
        (281, 271),
        (106, 272),
        (326, 93),
        (105, 65),
    ]
    .into_iter()
    .filter(|_| !islands)
    {
        let t = ivec2(x + roll(), y + roll());
        let points = [t, t + ivec2(13, 4), t + ivec2(21, -6)]
            .into_iter()
            .filter_map(|p| snap(board, p))
            .collect();
        let post = Post {
            name: String::new(),
            zone: false,
            spread: false,
            members: vec![],
            count: 1,
            points,
            radius: 7,
            cycle: false,
        };
        if post.points.len() > 1 && post.valid(board) {
            posts.push(post);
        }
    }
    for post in &mut posts {
        post.zone = post.radius == 14;
        post.members.push(Member::default());
    }
    posts.retain(|p| p.valid(board));
    posts.truncate(20);
    posts
}

// Bounded, cached cardinal routes. Door thresholds are traversable edges.
fn path(b: &Board, post: &Post, start: IVec2, goal: IVec2) -> Vec<IVec2> {
    // Prefer paths towards the waypoint so that long patrol legs stay inexpensive.
    use std::cmp::Reverse;
    let mut parent = HashMap::from([(start, (start, 0))]);
    let mut open = BinaryHeap::from([Reverse((0, 0, start.x, start.y))]);
    while let Some(Reverse((_, neg_cost, x, y))) = open.pop() {
        let t = ivec2(x, y);
        if parent[&t].1 != -neg_cost {
            continue;
        }
        if t == goal {
            let mut route = vec![];
            let mut q = t;
            while q != start {
                route.push(q);
                q = parent[&q].0;
            }
            return route;
        }
        if parent.len() > 4096 {
            break;
        }
        for d in [IVec2::X, IVec2::Y, -IVec2::X, -IVec2::Y] {
            let q = t + d;
            let cost = 1 - neg_cost;
            if parent.get(&q).is_none_or(|p| p.1 > cost)
                && walkable(b, q)
                && (post.allows(center(q))
                    || !post.allows(center(t))
                        && (q - goal).length_squared() < (t - goal).length_squared())
            {
                parent.insert(q, (t, cost));
                let d = (goal - q).abs();
                open.push(Reverse((cost + d.x + d.y, -cost, q.x, q.y)));
            }
        }
    }
    vec![]
}
#[derive(Default)]
pub struct Patrol {
    pub alert: u8,
    pub damage: u8,
    pub hp: u16,
    pub radio: f32,
    pub treating: bool,
    pub last: [Option<(Vec2, f32)>; FIRST],
    pub throw_delay: f32,
    pub target: Option<usize>,
    pub percent: u8,
    cooldown: f32,
    progress: [f32; FIRST],
    memory: [f32; FIRST],
    return_fire: [f32; FIRST],
    search: Option<(Vec2, f32)>,
    pub(super) stops: Vec<IVec2>,
    pub(super) depart: f32,
    pub(super) next: usize,
    reverse: bool,
    route: Vec<IVec2>,
    goal: Option<IVec2>,
    door: Option<IVec2>,
    retry: f32,
}
impl Patrol {
    pub(super) fn provoke(&mut self, i: usize) {
        self.progress[i] = 4.;
        self.memory[i] = 8.;
        self.return_fire[i] = 6.;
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
    #[cfg(test)]
    fn observe(&mut self, target: Option<usize>, dt: f32) {
        self.observe_at(target.map(|i| (i, 120.)), dt);
    }

    fn observe_at(&mut self, target: Option<(usize, f32)>, dt: f32) {
        self.alert = 0;
        self.target = target.map(|t| t.0);
        self.cooldown = (self.cooldown - dt).max(0.);
        for i in 0..FIRST {
            self.return_fire[i] = (self.return_fire[i] - dt).max(0.);
            if let Some((_, dist)) = target.filter(|t| t.0 == i) {
                // Point-blank intrusions escalate faster while mid/far distances preserve standard warning pacing.
                let rate = if dist < 75. { 2.4 } else { 1.0 };
                self.progress[i] = (self.progress[i] + dt * rate).min(4.);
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
        // Each group retains independent contacts per human. Only a current sighting
        // may refresh a contact, even when another member can still hear footsteps.
        let mut offset = FIRST;
        for post in &round.posts {
            let range = offset..offset + post.count as usize;
            offset = range.end;
            for j in 0..FIRST {
                let Some(v) = self.fighters[..FIRST][j]
                    .as_ref()
                    .filter(|v| v.alive())
                    .map(|v| (v.pos, v.concealed()))
                else {
                    for i in range.clone() {
                        if let Some(f) = &mut self.fighters[i] {
                            let g = &mut f.patrol;
                            if g.last[j].take().is_some() {
                                g.search = None;
                            }
                            g.progress[j] = 0.;
                            g.memory[j] = 0.;
                        }
                    }
                    continue;
                };
                let mut seen = None;
                let mut report = None;
                let mut previous = None;
                for i in range.clone() {
                    let Some(f) = self.fighters[i].as_mut() else {
                        continue;
                    };
                    if !f.alive() {
                        if f.patrol.memory[j] == 8. {
                            report = Some((i, f.pos));
                            f.patrol.memory[j] = 0.;
                        }
                        continue;
                    }
                    let g = &f.patrol;
                    previous = previous.or(g.last[j]);
                    let d = v.0 - f.pos;
                    // Unprovoked guards only watch their post; once actively attacked (return_fire > 0),
                    // they return fire up to 420px even if the attacker kites outside the leash.
                    let returning = g.return_fire[j] > 0.;
                    let max_range = if returning { 420. } else { 305. };
                    let sight = !v.1
                        && d.length() < max_range
                        && (returning || post.allows(v.0))
                        && (returning || d.length() < 80. || d.normalize_or_zero().dot(f.facing) > -0.1)
                        && fog::has_los_with_smoke(&self.board, f.pos, v.0, false, &smoke);
                    if sight {
                        seen = Some(v.0);
                    }
                    let rate = if d.length() < 75. { 2.4 } else { 1.0 };
                    if g.memory[j] == 8. || sight && g.progress[j] + dt * rate >= 4. && g.progress[j] > 0.
                    {
                        report = Some((
                            i,
                            if sight {
                                v.0
                            } else {
                                g.search.map_or(f.pos, |s| s.0)
                            },
                        ));
                    }
                }
                let contact = if let Some((p, t)) = previous {
                    seen.map(|q| (q, 8.))
                        .or_else(|| (t > dt).then_some((p, t - dt)))
                } else {
                    report.map(|(_, p)| (p, 8.))
                };
                if previous.is_none() && contact.is_none() {
                    continue;
                }
                for i in range.clone() {
                    let Some(f) = self.fighters[i].as_mut().filter(|f| f.alive()) else {
                        continue;
                    };
                    let g = &mut f.patrol;
                    if previous.is_none() && report.is_some_and(|r| r.0 == i) {
                        g.radio = 1.;
                        let mut radio =
                            SoundEvent::with_loudness(Some(i), f.pos, SoundKind::Crate, 240.);
                        radio.door = 3;
                        self.sound_events.push(radio);
                    }
                    g.last[j] = contact;
                    if let Some((p, t)) = contact {
                        g.progress[j] = 4.;
                        g.memory[j] = t.min(7.99);
                        g.search = Some((p, t));
                    } else {
                        g.progress[j] = 0.;
                        g.memory[j] = 0.;
                        g.search = None;
                    }
                }
            }
        }
        let allies = self.patrol_positions();
        for (k, post) in roster(&round.posts).enumerate() {
            let i = FIRST + k;
            let Some(f) = self.fighters[i].as_ref().filter(|f| f.alive()) else {
                continue;
            };
            let pos = f.pos;
            let low = f.arm.rounds().is_some_and(|n| n == 0);
            let target = self.fighters[..FIRST]
                .iter()
                .enumerate()
                .filter_map(|(j, v)| {
                    let v = v.as_ref()?;
                    let delta = v.pos - pos;
                    let returning = f.patrol.return_fire[j] > 0.;
                    let max_range = if returning { 420. } else { 305. };
                    (v.alive()
                        && !v.concealed()
                        && delta.length() < max_range
                        && (returning || post.allows(v.pos))
                        && (returning
                            || delta.length() < 80.
                            || delta.normalize_or_zero().dot(f.facing) > -0.1)
                        && fog::has_los_with_smoke(&self.board, pos, v.pos, false, &smoke))
                    .then_some((j, v.pos, v.velocity))
                })
                .min_by_key(|t| {
                    (
                        f.patrol.last[t.0].is_none(),
                        pos.distance_squared(t.1) as i32,
                    )
                });
            let f = self.fighters[i].as_mut().unwrap();
            use crate::inventory::InvItemKind as Item;
            let g = &mut f.patrol;
            g.radio = (g.radio - dt).max(0.);
            g.throw_delay = (g.throw_delay - dt).max(0.);
            let empty = f.arm.rounds() == Some(0)
                && AmmoCaliber::for_weapon(f.slot.weapon)
                    .is_none_or(|c| f.inventory.ammo_count(c) == 0);
            if (empty || self.board.deep(pos)) && f.loadout.active != 2 {
                out[i].switch_slot = Some(2);
            }
            let hurt = f.hp < g.hp as f32 * 0.75;
            if target.is_none()
                && g.throw_delay <= 0.
                && let Some((p, _)) = g.last.iter().flatten().copied().next()
            {
                let safe = (135.0..=285.).contains(&p.distance(pos))
                    && allies
                        .iter()
                        .all(|&a| Vec2::from_array(a).distance(p) > 125.);
                if let Some(index)=f.inventory.items.iter().position(|e|matches!(e.kind,Item::Throwable{kind,count:1..} if if kind==GrenadeKind::Smoke{hurt}else{safe})){
                    if let Item::Throwable{kind,count}=&mut f.inventory.items[index].kind{
                        self.grenades.spawn_throw_with_fuse(Some(i),*kind,pos,if *kind==GrenadeKind::Smoke{pos+f.facing*30.}else{p},Vec2::ZERO,None);
                        *count-=1;if *count==0{f.inventory.items.remove(index);}
                        g.throw_delay=7.;
                    }
                }
            }
            let cap = g.hp as f32;
            let mut brake = false;
            if target.is_none() && hurt && !f.burn.is_burning() && f.inventory.treatment.using.is_none() {
                for e in f.inventory.items.clone() {
                    if let Item::Med(m, _) = e.kind
                        && f.inventory.start_med_for(e.id, m, f.hp, cap)
                    {
                        brake = true;
                        break;
                    }
                }
            }
            f.inventory
                .tick_med_for(&mut f.hp, target.is_some() || f.velocity.length() > 1. || f.burn.is_burning(), cap);
            if brake || f.inventory.treatment.using.is_some() {
                continue;
            }
            g.observe_at(target.map(|t| (t.0, pos.distance(t.1))), dt);
            let cmd = &mut out[i];
            cmd.reload = low && f.arm.rounds().is_some();
            if let Some((j, p, v)) = target {
                g.search = Some((p, if g.alert == 4 { 8. } else { 4. }));
                let delta = p - pos;
                cmd.aim = (delta + v * (delta.length() / 1100.)).normalize_or_zero();
                cmd.ads = true;
                cmd.held = (!self.board.deep(pos) || f.loadout.active == 2)
                    && f.loadout.active_weapon().is_some()
                    && g.alert == 4
                    && g.cooldown <= 0.;
                if cmd.held {
                    g.cooldown = 0.29;
                }
                cmd.pressed = cmd.held;
                if g.alert == 4 && post.allows(pos) {
                    let side = if ((self.time * 1.6) as usize + j + k) % 2 == 0 {
                        1.
                    } else {
                        -1.
                    };
                    cmd.movement = cmd.aim.perp() * side * 0.65
                        + cmd.aim
                            * if f.arm.rounds().is_none() {
                                1.
                            } else if low || delta.length() < 108. {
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
                if post.allows(pos) {
                    continue;
                }
                g.search = None;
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
            if g.depart > 0. && g.search.is_none() {
                g.depart -= dt;
                continue;
            }
            let n = post.points.len();
            let goal = if let Some((p, _)) = g.search {
                let flank = cell(p) + IVec2::X * ((k % 3) as i32 - 1) * 2;
                if walkable(&self.board, flank) && post.allows(center(flank)) {
                    flank
                } else {
                    cell(p)
                }
            } else if !post.zone && n > 1 {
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
                    g.next = (g.next + 7919) % g.stops.len();
                }
                g.stops[g.next]
            };
            g.retry -= dt;
            if g.goal != Some(goal) || g.retry <= 0. && g.route.is_empty() {
                g.goal = Some(goal);
                let destination = if post.zone && g.search.is_none() && !post.inside(pos) {
                    g.stops
                        .iter()
                        .copied()
                        .min_by_key(|t| (*t - here).length_squared())
                        .unwrap_or(goal)
                } else {
                    goal
                };
                g.route = path(&self.board, post, here, destination);
                if post.zone && g.search.is_none() {
                    if g.route.is_empty()
                        || post.inside(pos) && g.route.iter().any(|&q| !post.inside(center(q)))
                    {
                        g.route.clear();
                        g.next = (g.next + 7919) % g.stops.len();
                    }
                }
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
                name: String::new(),
                zone: false,
                spread: false,
                members: vec![],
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
            name: String::new(),
            zone: false,
            spread: false,
            members: vec![],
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
            name: String::new(),
            zone: false,
            spread: false,
            members: vec![],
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
            name: String::new(),
            zone: false,
            spread: false,
            members: vec![],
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
        b.survival.as_mut().unwrap().posts = defaults(&b.board, 42);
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

    #[test]
    fn v23_geometry_load_and_contacts() {
        let mut p = crate::profile::Profile::legacy();
        assert!(p.guards.is_empty());
        let empty = p.crc();
        let old = p.package(false);
        assert!(
            crate::profile::Profile::parse(&old)
                .unwrap()
                .guards
                .is_empty()
        );
        let mut post = Post {
            name: String::new(),
            zone: true,
            spread: false,
            cycle: false,
            radius: 5,
            count: 2,
            members: vec![Member::default(); 2],
            points: vec![[292, 292], [308, 292], [308, 308], [300, 303], [292, 308]],
        };
        assert!(post.simple());
        assert!(post.allows(center(ivec2(287, 300))));
        assert!(!post.allows(center(ivec2(286, 300))));
        post.points.swap(0, 1);
        assert!(!post.simple());
        post.points.swap(0, 1);
        let floors = post.floors(&delta::map().board);
        assert!(
            floors
                .iter()
                .all(|&t| walkable(&delta::map().board, t) && post.inside(center(t)))
        );
        post.members[0].hp = 200;
        post.members[1].hp = 20;
        post.members[0].damage = 15;
        post.members[1].damage = 1;
        post.members[0].meds = [1; 3];
        post.members[0].throws = [1; 3];
        post.members[1].skin = 4;
        p.guards = vec![post.clone(); 10];
        assert!(valid_plan(&p.guards));
        p.guards.push(post.clone());
        assert!(!valid_plan(&p.guards));
        p.guards = vec![post];
        assert_ne!(p.crc(), empty);
        assert_eq!(
            crate::profile::Profile::unpack(&p.compress(), p.crc())
                .unwrap()
                .guards,
            p.guards
        );
        let _scope = crate::profile::enter(Some(std::sync::Arc::new(p)));
        let mut game = Game::for_map(survival::solo());
        let b = game.battle.as_mut().unwrap();
        b.deploy_survival(21.);
        assert_eq!(b.patrol_positions().len(), 2);
        for i in 0..2 {
            let f = b.fighters[FIRST + i].as_mut().unwrap();
            assert_eq!(f.hp, [200., 20.][i]);
            f.pos = center(ivec2(300, 300 + i as i32));
            f.facing = Vec2::X;
        }
        let known = center(ivec2(302, 300));
        b.fighters[0].as_mut().unwrap().pos = known;
        b.fighters[FIRST].as_mut().unwrap().patrol.provoke(0);
        b.patrol_inputs(0.01);
        let other = &b.fighters[FIRST + 1].as_ref().unwrap().patrol;
        assert_eq!(other.last[0].unwrap().0, known);
        assert_eq!(other.last[1], None);
        let h = b.fighters[0].as_mut().unwrap();
        h.cover.hidden = true;
        h.pos += Vec2::X * TILE;
        b.patrol_inputs(4.);
        assert_eq!(
            b.fighters[FIRST + 1].as_ref().unwrap().patrol.last[0]
                .unwrap()
                .0,
            known
        );
        let h = b.fighters[0].as_mut().unwrap();
        h.cover.hidden = false;
        h.diving = true;
        b.patrol_inputs(4.01);
        assert_eq!(b.fighters[FIRST + 1].as_ref().unwrap().patrol.last[0], None);
    }

    #[test]
    fn v23_equipment_spending_and_loot() {
        use crate::inventory::{InvItemKind as Item, Medicine};
        let mut game = Game::for_map(survival::solo());
        let b = game.battle.as_mut().unwrap();
        let m = Member {
            armor: 0,
            pack: 3,
            ammo: [0, 0],
            meds: [2, 1, 1],
            throws: [1, 1, 1],
            damage: 15,
            ..Default::default()
        };
        b.survival.as_mut().unwrap().posts = vec![Post {
            name: String::new(),
            zone: false,
            spread: false,
            cycle: false,
            radius: 5,
            count: 1,
            members: vec![m],
            points: vec![[38, 12], [45, 12]],
        }];
        b.deploy_survival(21.);
        let t = center(ivec2(38, 12));
        let p = t + Vec2::X * 180.;
        b.fighters[0].as_mut().unwrap().pos = p;
        b.fighters[0].as_mut().unwrap().diving = true;
        let f = b.fighters[FIRST].as_mut().unwrap();
        f.hp = 30.;
        f.patrol.last[0] = Some((p, 8.));
        if let Arm::Magazine(g) = &mut f.arm {
            g.set_rounds(0);
        }
        b.patrol_inputs(1. / 60.);
        assert_eq!(b.grenades.active.len(), 1);
        assert_eq!(b.grenades.active[0].kind, GrenadeKind::Frag);
        assert!(
            b.fighters[FIRST]
                .as_ref()
                .unwrap()
                .inventory
                .treatment
                .using
                .is_some()
        );
        for _ in 0..181 {
            b.patrol_inputs(1. / 60.);
        }
        let f = b.fighters[FIRST].as_ref().unwrap();
        assert!(f.hp > 30.);
        assert!(
            f.inventory
                .items
                .iter()
                .any(|e| matches!(e.kind, Item::Med(Medicine::Bandage, 1)))
        );
        assert!(!f.inventory.items.iter().any(|e| matches!(
            e.kind,
            Item::Throwable {
                kind: GrenadeKind::Frag,
                ..
            }
        )));
        b.fighters[FIRST].as_mut().unwrap().hp = 100.;
        b.patrol_inputs(0.01);
        assert_eq!(b.patrol_inputs(0.01)[FIRST].switch_slot, Some(2));
        b.fighters[0].as_mut().unwrap().diving = false;
        assert_eq!(
            b.score_hit_internal(FIRST, 0, 1000, Vec2::X, DamageSource::Bullet, false),
            1500
        );
        b.player_hit(FIRST, 100000, DamageSource::Bullet);
        assert!(b.drops.iter().any(|d|d.death.is_some()&&matches!(d.item,DropItem::Med(Medicine::Bandage,1))));
        assert!(
            b.drops
                .iter()
                .any(|d| d.death.is_some() && matches!(d.item, DropItem::Backpack(_)))
        );
    }

    #[test]
    fn v23_two_humans_route_spacing_and_live_switch() {
        let Map::Skirmish(mut setup) = survival::solo() else {
            unreachable!()
        };
        setup.seed = 71;
        setup.slots[1] = setup.slots[0];
        let mut game = Game::for_map(Map::Skirmish(setup));
        let b = game.battle.as_mut().unwrap();
        b.enable_server_authoritative();
        let member = Member {
            ammo: [0, 0],
            ..Default::default()
        };
        let mut post = Post {
            name: String::new(),
            zone: false,
            spread: false,
            cycle: false,
            radius: 5,
            count: 2,
            members: vec![member; 2],
            points: vec![[38, 12], [45, 12]],
        };
        let mut posts = vec![post.clone()];
        post.spread = true;
        post.cycle = true;
        post.points.push([43, 17]);
        posts.push(post);
        assert!(valid_plan(&posts));
        b.survival.as_mut().unwrap().posts = posts;
        b.deploy_survival(21.);
        let a = center(ivec2(38, 12));
        assert_eq!(b.fighters[FIRST + 1].as_ref().unwrap().patrol.depart, 1.);
        assert_ne!(
            b.fighters[FIRST + 2].as_ref().unwrap().pos,
            b.fighters[FIRST + 3].as_ref().unwrap().pos
        );
        for j in 0..2 {
            b.fighters[j].as_mut().unwrap().pos = a + Vec2::X * (40. + j as f32 * 18.);
        }
        let f = b.fighters[FIRST].as_mut().unwrap();
        f.patrol.provoke(0);
        if let Arm::Magazine(m) = &mut f.arm {
            m.set_rounds(0);
        }
        b.update_step(None, 1. / 60., true);
        let f = b.fighters[FIRST].as_ref().unwrap();
        assert_eq!(f.loadout.active_weapon(), Some(WeaponKind::Dagger));
        let g = &b.fighters[FIRST + 1].as_ref().unwrap().patrol;
        assert!(g.last[0].is_some() && g.last[1].is_none());
        assert!(b.fighters[FIRST + 2].as_ref().unwrap().patrol.last[0].is_none());
        b.fighters[0].as_mut().unwrap().diving = true;
        for _ in 0..245 {
            b.patrol_inputs(1. / 60.);
        }
        let g = &b.fighters[FIRST + 1].as_ref().unwrap().patrol;
        assert!(g.last[1].is_some());
        assert!(g.last[0].unwrap().1 < 4.);
    }

    #[test]
    fn treatment_guard_fire_interrupts_and_prevents_restart() {
        let mut game = Game::for_map(survival::solo());
        let b = game.battle.as_mut().unwrap();
        b.survival.as_mut().unwrap().posts = vec![Post {
            name: "Clinic".into(),
            zone: false,
            spread: false,
            members: vec![Member::default()],
            count: 1,
            points: vec![[38, 12], [45, 12]],
            radius: 5,
            cycle: false,
        }];
        b.deploy_survival(21.);
        let f = b.fighters[FIRST].as_mut().unwrap();
        assert!(f.alive());
        f.hp = 33.;
        f.inventory.clear();
        f.inventory.add_item(crate::inventory::InvItemKind::Med(crate::inventory::Medicine::Kit, 1));
        let id = f.inventory.items.last().unwrap().id;
        assert!(f.inventory.start_med(id, crate::inventory::Medicine::Kit, f.hp));
        f.burn.remaining = 1.;
        for _ in 0..3 {
            b.patrol_inputs(1. / 60.);
            let f = b.fighters[FIRST].as_mut().unwrap();
            assert!(f.inventory.treatment.using.is_none());
            assert!(f.inventory.items.iter().any(|e| e.id == id));
            f.velocity = Vec2::ZERO;
        }
    }

    #[test]
    fn v23_cover_radio_consumption_and_disengage() {
        use crate::inventory::InvItemKind as Item;
        for (index, kind) in GrenadeKind::ALL.into_iter().enumerate() {
            let mut game = Game::for_map(survival::solo());
            let b = game.battle.as_mut().unwrap();
            let mut m = Member {
                armor: 0,
                meds: [2, 1, 1],
                ..Default::default()
            };
            m.throws[index] = 2;
            let post = Post {
                name: "North".into(),
                zone: false,
                spread: false,
                members: vec![m, Member::default()],
                count: 2,
                points: vec![[38, 12], [45, 12]],
                radius: 5,
                cycle: false,
            };
            b.survival.as_mut().unwrap().posts = vec![post];
            b.deploy_survival(21.);
            let start = center(ivec2(38, 12));
            let known = start + Vec2::X * 192.;
            for x in 38..=46 {
                b.board.set_cell(ivec2(x, 12), CellKind::Floor);
            }
            for i in FIRST..FIRST + 2 {
                let f = b.fighters[i].as_mut().unwrap();
                f.pos = start;
                f.facing = Vec2::X;
            }
            b.fighters[0].as_mut().unwrap().pos = known;
            b.sound_events.clear();
            for _ in 0..179 {
                b.patrol_inputs(1. / 60.);
            }
            assert!(!b.sound_events.iter().any(|s| s.door == 3));
            for _ in 0..68 {
                b.patrol_inputs(1. / 60.);
            }
            assert_eq!(b.sound_events.iter().filter(|s| s.door == 3).count(), 1);
            assert!(
                b.fighters[FIRST..FIRST + 2]
                    .iter()
                    .flatten()
                    .any(|f| f.patrol.radio > 0.)
            );
            assert!(b.grenades.active.is_empty());
            b.board.set_cell(ivec2(42, 12), CellKind::StoneHigh);
            b.fighters[0].as_mut().unwrap().pos += Vec2::X * 32.;
            b.fighters[FIRST].as_mut().unwrap().hp = 33.;
            b.patrol_inputs(1. / 60.);
            assert_eq!(b.grenades.active.len(), 1);
            assert_eq!(b.grenades.active[0].kind, kind);
            let f = b.fighters[FIRST].as_mut().unwrap();
            assert!(
                f.inventory
                    .items
                    .iter()
                    .any(|e| matches!(e.kind,Item::Throwable{kind:k,count:1} if k==kind))
            );
            assert!(f.inventory.treatment.using.is_some());
            f.velocity = Vec2::X * 12.;
            b.patrol_inputs(1. / 60.);
            let f = b.fighters[FIRST].as_mut().unwrap();
            assert!(f.inventory.treatment.using.is_none());
            f.velocity = Vec2::ZERO;
            b.patrol_inputs(1. / 60.);
            assert!(
                b.fighters[FIRST]
                    .as_ref()
                    .unwrap()
                    .inventory
                    .treatment
                    .using
                    .is_some()
            );
            b.player_hit(FIRST, 100, DamageSource::Bullet);
            assert!(
                b.fighters[FIRST]
                    .as_ref()
                    .unwrap()
                    .inventory
                    .treatment
                    .using
                    .is_none()
            );
            for _ in 0..466 {
                b.patrol_inputs(1. / 60.);
            }
            for i in FIRST..FIRST + 2 {
                assert_eq!(
                    b.fighters[i].as_ref().unwrap().patrol.last[0].unwrap().0,
                    known
                );
            }
            for _ in 0..14 {
                b.patrol_inputs(1. / 60.);
            }
            for i in FIRST..FIRST + 2 {
                let g = &b.fighters[i].as_ref().unwrap().patrol;
                assert!(g.last[0].is_none() && g.search.is_none());
            }
            println!(
                "{kind:?}: wall occlusion, single radio + pulse, throw 2 -> 1, interrupted by movement and hit, both contacts expired at 8 s"
            );
        }
    }

    #[test]
    fn v23_pickup_damage_is_personal() {
        use crate::{
            game::VicinityRef,
            inventory_action::{InventoryAction, PendingOrigin},
        };
        let Map::Skirmish(mut setup) = survival::solo() else {
            unreachable!()
        };
        setup.slots[1] = setup.slots[0];
        setup.seed = 42;
        let mut game = Game::for_map(Map::Skirmish(setup));
        let b = game.battle.as_mut().unwrap();
        b.enable_server_authoritative();
        let m = Member {
            damage: 15,
            armor: 0,
            ..Default::default()
        };
        b.survival.as_mut().unwrap().posts = vec![Post {
            name: "Camp".into(),
            zone: false,
            spread: false,
            members: vec![m],
            count: 1,
            points: vec![[38, 12], [45, 12]],
            radius: 5,
            cycle: false,
        }];
        b.deploy_survival(21.);
        assert_eq!(
            b.score_hit_internal(FIRST, 1, 1000, Vec2::X, DamageSource::Bullet, false),
            1500
        );
        b.player_hit(FIRST, 100000, DamageSource::Bullet);
        let drop=b.drops.iter_mut().find(|d|d.death.is_some()&&matches!(d.item,DropItem::Slot(e) if e.item==SlotItem::Weapon(WeaponKind::Carbine))).unwrap();
        drop.landing = None;
        let id = drop.id;
        b.fighters[0].as_mut().unwrap().pos = drop.pos;
        game.slot_inventory(
            0,
            Some(InventoryAction::Quick(PendingOrigin::Vicinity(
                VicinityRef::SkirmishDrop(id),
            ))),
        );
        let b = game.battle.as_mut().unwrap();
        assert!(!b.drops.iter().any(|d| d.id == id));
        assert!(
            b.fighters[0]
                .as_ref()
                .unwrap()
                .loadout
                .slots
                .iter()
                .flatten()
                .any(|s| s.item == SlotItem::Weapon(WeaponKind::Carbine))
        );
        assert_eq!(
            b.score_hit_internal(0, 1, 1000, Vec2::X, DamageSource::Bullet, false),
            1000
        );
        println!("Carbine picked up via slot_inventory: guard 1500 / player 1000");
    }
}
