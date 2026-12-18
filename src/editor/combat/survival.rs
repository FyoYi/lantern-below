//! Valley solo survival. Geometry in world pixels, times in authority seconds.
use super::*;
use crate::editor::{Setup, board::TILE, delta, ruins::Ruin};

pub fn seed() -> u64 {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0; 8];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("system entropy");
    u64::from_le_bytes(bytes)
}
pub fn solo() -> Map {
    let mut slots = [Slot::empty(IVec2::ZERO); MAX_SLOTS];
    slots[0] = Slot {
        tile: ivec2(127, 127),
        role: Role::Human,
        weapon: WeaponKind::Carbine,
        armor: ArmorLevel::None,
    };
    Map::Skirmish(Setup {
        slots,
        seed: seed(),
        board: Ruin::Delta.board(),
        fog_of_war: true,
        config: Default::default(),
        rules: MatchRules {
            play_mode: PlayMode::Survival,
            ..Default::default()
        },
    })
}
struct Roll(u64);
impl Roll {
    fn next(&mut self) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((x ^ (x >> 31)) >> 32) as usize
    }
    fn unit(&mut self) -> f32 {
        self.next() as f32 / u32::MAX as f32
    }
    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.next() % list.len()]
    }
}

// Clip the full rectangle against the positive half-plane, including water.
fn clip(size: f32, n: Vec2, d: f32) -> Option<([Vec2; 2], f32)> {
    let mut a = Vec2::ZERO;
    let mut poly = Vec::new();
    let mut cuts = Vec::new();
    for b in [
        Vec2::X * size,
        Vec2::splat(size),
        Vec2::Y * size,
        Vec2::ZERO,
    ] {
        let (u, v) = (a.dot(n) - d, b.dot(n) - d);
        if (u < 0.) != (v < 0.) {
            let p = a.lerp(b, u / (u - v));
            cuts.push(p);
            poly.push(p);
        }
        if v >= 0. {
            poly.push(b);
        }
        a = b;
    }
    let area = poly
        .iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(a, b)| a.perp_dot(*b))
        .sum::<f32>()
        .abs()
        * 0.5;
    let rest = size * size - area;
    (cuts.len() == 2 && area.max(rest) <= 1.999 * area.min(rest))
        .then(|| ([cuts[0], cuts[1]], area / rest))
}
fn route(board: &Board, r: &mut Roll, count: usize) -> ([Vec2; 2], Vec<IVec2>) {
    let s = board.size();
    for pass in 0..513 {
        let n = if pass == 512 {
            Vec2::Y
        } else {
            Vec2::from_angle(r.unit() * std::f32::consts::TAU)
        };
        let offset = if pass == 512 {
            128.5 * TILE
        } else {
            s * (Vec2::splat(0.5).dot(n) + 0.38 * (r.unit() - 0.5))
        };
        let Some(([a, b], _)) = clip(s, n, offset) else {
            continue;
        };
        let step = (b - a) / count as f32;
        let mut points = Vec::new();
        for i in 0..count {
            let target = a + step * (i as f32 + 0.5);
            let mut best = None;
            let mut score = f32::MAX;
            for j in -5i32..=5 {
                for k in -5i32..=5 {
                    let p = (target / TILE).floor().as_ivec2() + ivec2(j, k);
                    let diff = center(p) - target;
                    let cost = diff.length_squared() + 3. * diff.dot(n).powi(2);
                    if cost < score
                        && diff.length() < step.length() * 0.38
                        && diff.dot(n).abs() < TILE * 2.
                        && !board.blocked(center(p), RADIUS)
                    {
                        best = Some(p);
                        score = cost;
                    }
                }
            }
            let Some(p) = best else { break };
            points.push(p);
        }
        if points.len() == count {
            return ([a, b], points);
        }
    }
    unreachable!("fixed valley bridge route")
}

pub struct Round {
    pub online_alive: Option<u8>,
    pub line: [Vec2; 2],
    pub players: usize,
    pub focus: Vec2,
    pulse: f32,
}
pub struct Zone {
    pub center: Vec2,
    pub radius: f32,
    pub target: Vec2,
    pub next: f32,
    pub seconds: f32,
    pub moving: bool,
    pub damage: u32,
    pub stage: usize,
}
// wait, move, destination radius in tiles, damage per second
const STAGES: [(f32, f32, f32, u32); 6] = [
    (85., 90., 90., 1),
    (50., 65., 52., 2),
    (35., 45., 28., 4),
    (20., 30., 12., 7),
    (12., 20., 4., 12),
    (15., 15., 0., 25),
];
pub const END: f32 = {
    let mut i = 0;
    let mut seconds = 0.;
    while i < STAGES.len() {
        seconds += STAGES[i].0 + STAGES[i].1;
        i += 1;
    }
    seconds
};
impl Round {
    pub fn zone(&self, mut time: f32) -> Zone {
        let start = Vec2::splat(delta::N as f32 * TILE / 2.);
        let mut radius = 181. * TILE;
        let mut center = start;
        for (i, (wait, duration, tiles, damage)) in STAGES.into_iter().enumerate() {
            let next = tiles * TILE;
            let target = start.lerp(self.focus, 1. - tiles / 181.);
            if time < wait + duration || i + 1 == STAGES.len() {
                let t = ((time - wait) / duration).clamp(0., 1.);
                return Zone {
                    stage: i + 1,
                    center: center.lerp(target, t),
                    radius: radius + (next - radius) * t,
                    target,
                    next,
                    seconds: (if time < wait { wait } else { wait + duration } - time).max(0.),
                    moving: time >= wait,
                    damage,
                };
            }
            time -= wait + duration;
            radius = next;
            center = target;
        }
        unreachable!()
    }
}
impl Battle {
    pub(super) fn init_survival(&mut self, seed: u64) {
        let mut r = Roll(seed);
        let players = self.fighters.iter().flatten().count();
        let (line, points) = route(&self.board, &mut r, players.max(20));
        self.spawn_points = points;
        self.selected_spawn.fill(None);
        self.prep_timer = 25.;
        for f in self.fighters.iter_mut().flatten() {
            f.loadout = Loadout::empty();
            f.armor = ArmorState::NONE;
            f.inventory.clear();
        }
        let mut focus = center(ivec2(127, 127));
        for _ in 0..256 {
            let p = ivec2(32 + (r.next() % 191) as i32, 32 + (r.next() % 191) as i32);
            if !self.board.blocked(center(p), TILE * 1.5) {
                focus = center(p);
                break;
            }
        }
        self.survival = Some(Round {
            online_alive: None,
            line,
            players,
            focus,
            pulse: 0.,
        });
        for &(x, y, w, h) in &delta::map().homes {
            let mut floor = (x + 1..x + w - 1)
                .flat_map(|u| (y + 1..y + h - 1).map(move |v| ivec2(u, v)))
                .filter(|&p| !self.board.blocked(center(p), RADIUS))
                .collect::<Vec<_>>();
            let gun = r.pick(&[
                WeaponKind::Carbine,
                WeaponKind::Pistol,
                WeaponKind::Shotgun,
                WeaponKind::Rifle,
                WeaponKind::Crossbow,
            ]);
            let caliber = AmmoCaliber::for_weapon(gun).unwrap();
            let pool = [
                DropItem::Backpack(r.pick(&[
                    BackpackKind::Lv1,
                    BackpackKind::Lv2,
                    BackpackKind::Lv3,
                ])),
                DropItem::Armor(ArmorState::from_level(r.pick(&[
                    ArmorLevel::Lv1,
                    ArmorLevel::Lv2,
                    ArmorLevel::Lv3,
                ]))),
            ];
            let extra = r.pick(&pool);
            let items = [
                DropItem::Slot(SlotEntry::weapon(gun)),
                DropItem::Ammo {
                    caliber,
                    count: caliber.pickup_box_count(),
                },
                extra,
                DropItem::Attachment(r.pick(&AttachmentKind::ALL)),
                DropItem::Slot(SlotEntry::throwable(
                    r.pick(&[GrenadeKind::Frag, GrenadeKind::Smoke]),
                    1,
                )),
            ];
            for item in items {
                let p = floor.swap_remove(r.next() % floor.len());
                self.push_ground_drop(center(p), item);
            }
        }
    }
    pub(super) fn deploy_survival(&mut self, dt: f32) {
        self.prep_timer = (self.prep_timer - dt).max(0.);
        if self.prep_timer > 0. && !self.all_active_prep_ready() {
            return;
        }
        self.prep_timer = 0.;
        for i in 0..MAX_SLOTS {
            let Some(f) = self.fighters[i].as_mut() else {
                continue;
            };
            let k = match self.selected_spawn[i] {
                Some(SpawnChoice::Point(k)) => k,
                _ => (0..self.spawn_points.len())
                    .map(|j| (j + i * 7) % self.spawn_points.len())
                    .find(|&k| !self.selected_spawn.contains(&Some(SpawnChoice::Point(k))))
                    .unwrap(),
            };
            self.selected_spawn[i] = Some(SpawnChoice::Point(k));
            f.pos = center(self.spawn_points[k]);
            f.previous = f.pos;
            f.hp = max_hp();
            f.camera_offset = initial_camera_offset(f.pos, self.board.size());
            f.facing = (self.survival.as_ref().unwrap().focus - f.pos)
                .try_normalize()
                .unwrap_or(Vec2::X);
        }
    }
    pub(crate) fn forfeit(&mut self, i: usize) {
        self.selected_spawn[i] = None;
        self.score_hit_with_cause(
            i,
            i,
            u32::MAX,
            Vec2::ZERO,
            DamageSource::Bullet,
            Some(KillCause::Storm),
            false,
        );
    }
    pub(super) fn storm_damage(&mut self, dt: f32) {
        let round = self.survival.as_mut().unwrap();
        round.pulse += dt;
        if round.pulse + 0.00001 < 1. {
            return;
        }
        round.pulse -= 1.;
        let z = round.zone(self.time);
        for i in 0..MAX_SLOTS {
            if self.fighters[i].as_ref().is_some_and(|f| {
                f.hp > 0. && (z.radius <= 0. || f.pos.distance(z.center) > z.radius)
            }) {
                self.score_hit_with_cause(
                    i,
                    i,
                    z.damage * u32::from(HEALTH_UNITS_PER_POINT),
                    Vec2::ZERO,
                    DamageSource::Bullet,
                    Some(KillCause::Storm),
                    false,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        editor::board::{cell, index},
        game::{Controls, Game, Phase},
        net::protocol::SIM_STEP,
        profile::Profile,
    };
    fn game(seed: u64, online: bool) -> Box<Game> {
        let Map::Skirmish(mut setup) = solo() else {
            unreachable!()
        };
        setup.seed = seed;
        if online {
            setup.slots[1] = setup.slots[0];
        }
        let p = Profile::legacy();
        let mut g = Box::new(Game::with_tuning(
            Map::Skirmish(setup),
            p.tuning,
            p.targets,
            p.weapons,
        ));
        if online {
            g.battle.as_mut().unwrap().enable_server_authoritative();
        }
        g
    }
    #[test]
    fn survival_geometry() {
        let board = Ruin::Delta.board();
        let dist = board.distances(ivec2(127, 127));
        let mut worst = 1f32;
        let mut gap = f32::MAX;
        let mut max_gap = 0f32;
        for seed in 0..4096 {
            let count = if seed % 2 == 0 { 20 } else { 32 };
            let ([a, b], points) = route(&board, &mut Roll(seed), count);
            let n = (b - a).normalize().perp();
            let ratio = clip(board.size(), n, a.dot(n)).unwrap().1;
            worst = worst.max(ratio.max(1. / ratio));
            assert_eq!(points.len(), count);
            for &p in &points {
                assert!(!board.blocked(center(p), RADIUS) && dist[index(p)] < u16::MAX);
                assert!((center(p) - a).dot(n).abs() < 2.01 * TILE);
            }
            for pair in points.windows(2) {
                let d = center(pair[0]).distance(center(pair[1])) / TILE;
                gap = gap.min(d);
                max_gap = max_gap.max(d);
                assert!(d > 1.);
            }
        }
        println!("4096 routes worst area ratio {worst} gap in tiles {gap}..{max_gap}");
        for seed in 0..128 {
            let g = game(seed, false);
            let b = g.battle.as_ref().unwrap();
            assert_eq!(b.drops.len(), 56 * 5);
            for (&(x, y, w, h), group) in delta::map().homes.iter().zip(b.drops.chunks_exact(5)) {
                for d in group {
                    let p = cell(d.pos);
                    assert!(
                        (x + 1..x + w - 1).contains(&p.x)
                            && (y + 1..y + h - 1).contains(&p.y)
                            && dist[index(p)] < u16::MAX
                    );
                }
                let DropItem::Slot(slot) = group[0].item else {
                    panic!()
                };
                let SlotItem::Weapon(gun) = slot.item else {
                    panic!()
                };
                assert!(
                    matches!(group[1].item,DropItem::Ammo{caliber,..} if Some(caliber)==AmmoCaliber::for_weapon(gun))
                );
            }
            let round = b.survival.as_ref().unwrap();
            assert!(!board.blocked(round.focus, RADIUS));
            let mut old = round.zone(0.);
            for t in 1..=END as usize {
                let z = round.zone(t as f32);
                assert!(z.radius + old.center.distance(z.center) <= old.radius + 0.01);
                assert!(z.center.distance(round.focus) <= z.radius + 0.01);
                old = z;
            }
        }
        println!("128 rounds, 7168 homes, 35840 items, nested circles and reachable focus");
    }
    fn step(g: &mut Game, input: Controls) {
        g.update_step(SIM_STEP, input, false, false);
    }
    fn walk(g: &mut Game, to: Vec2, server: bool) {
        let b = g.battle.as_ref().unwrap();
        let dist = b.board.distances(cell(to));
        let mut tile = cell(b.human().unwrap().pos);
        let mut ticks = 0;
        while tile != cell(to) {
            tile = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                .map(|d| tile + d)
                .into_iter()
                .find(|&p| dist[index(p)] < dist[index(tile)])
                .unwrap();
            loop {
                let b = g.battle.as_mut().unwrap();
                let delta = center(tile) - b.human().unwrap().pos;
                if delta.length() < 2.5 {
                    break;
                }
                let axis = delta.normalize();
                if server {
                    b.set_slot_input(
                        0,
                        BotInput {
                            movement: axis,
                            aim: axis,
                            run: true,
                            ..Default::default()
                        },
                    );
                }
                step(
                    g,
                    Controls {
                        movement: axis,
                        run: true,
                        ..Default::default()
                    },
                );
                ticks += 1;
                assert!(ticks < 6000);
            }
        }
        println!("walk {ticks} ticks to {tile:?}");
    }
    #[test]
    fn survival_humans() {
        for server in [false, true] {
            let mut g = game(137, server);
            let b = g.battle.as_mut().unwrap();
            let (gun,ammo,k)=b.drops.chunks_exact(5).filter(|ds|matches!(ds[0].item,DropItem::Slot(e) if e.item==SlotItem::Weapon(WeaponKind::Carbine))).flat_map(|ds|b.spawn_points.iter().enumerate().map(move |(k,&p)|(ds[0].pos,ds[1].pos,k,center(p).distance(ds[0].pos)))).min_by(|a,b|a.3.total_cmp(&b.3)).map(|(a,b,k,_)|(a,b,k)).unwrap();
            assert!(b.set_slot_spawn_choice(0, SpawnChoice::Point(k)));
            if server {
                assert!(!b.set_slot_spawn_choice(1, SpawnChoice::Point(k)));
                assert!(b.set_slot_spawn_choice(1, SpawnChoice::Point((k + 1) % 20)));
                b.request_slot_respawn(1);
            }
            b.request_slot_respawn(0);
            step(&mut g, Default::default());
            let b = g.battle.as_ref().unwrap();
            assert!(!b.is_finished() && b.human().unwrap().hp > 0.);
            assert!(
                b.human().unwrap().loadout.slots.iter().all(Option::is_none)
                    && b.human().unwrap().inventory.backpack.is_none()
            );
            if !server {
                assert_eq!(g.player.pos, b.human().unwrap().pos);
                assert_eq!(g.player.weapon, None);
            }
            for at in [gun, ammo] {
                walk(&mut g, at, server);
                if server {
                    g.slot_inventory(0, None);
                } else {
                    g.pick_up_skirmish_item();
                }
            }
            for t in 0..120 {
                if server {
                    g.battle.as_mut().unwrap().set_slot_input(
                        0,
                        BotInput {
                            aim: Vec2::X,
                            held: t >= 80,
                            pressed: t == 80,
                            ..Default::default()
                        },
                    );
                }
                step(
                    &mut g,
                    Controls {
                        attack: t >= 80,
                        attack_pressed: t == 80,
                        ..Default::default()
                    },
                );
            }
            let b = g.battle.as_mut().unwrap();
            let f = b.human().unwrap();
            assert_eq!(f.loadout.active_weapon(), Some(WeaponKind::Carbine));
            assert!(
                f.inventory.backpack.is_none()
                    && f.inventory
                        .ammo_count(AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap())
                        > 0
            );
            println!(
                "server={server} ammo after firing={:?} drops={}",
                f.ammo(),
                b.drops.len()
            );
            assert_eq!(b.drops.len(), 278);
            assert!(
                b.launches[0] > 0
                    || !server && g.player.carbine.rounds() < g.player.carbine.settings.capacity()
            );
            let before = f
                .inventory
                .ammo_count(AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap());
            for t in 0..240 {
                if server {
                    g.battle.as_mut().unwrap().set_slot_input(
                        0,
                        BotInput {
                            aim: Vec2::X,
                            reload: t == 0,
                            ..Default::default()
                        },
                    );
                }
                step(
                    &mut g,
                    Controls {
                        reload: t == 0,
                        ..Default::default()
                    },
                );
            }
            let b = g.battle.as_mut().unwrap();
            let f = b.human().unwrap();
            assert!(
                f.inventory
                    .ammo_count(AmmoCaliber::for_weapon(WeaponKind::Carbine).unwrap())
                    < before
            );
            println!("reloaded without pack {:?}", f.ammo());
            b.time = 455.;
            let focus = b.survival.as_ref().unwrap().focus;
            if server {
                b.fighters[1].as_mut().unwrap().pos = focus;
            }
            for _ in 0..61 {
                step(&mut g, Default::default());
            }
            assert!(g.battle.as_ref().unwrap().human().unwrap().hp < max_hp());
            for _ in 0..300 {
                step(&mut g, Default::default());
            }
            let b = g.battle.as_mut().unwrap();
            assert!(b.is_finished() && !b.request_slot_respawn(0));
            if server {
                assert_eq!(b.winner(), Some(1));
            } else {
                assert!(g.phase == Phase::Lost);
            }
            assert!(
                b.drops
                    .iter()
                    .any(|d| d.death.is_some() && matches!(d.item, DropItem::Slot(_)))
            );
        }
    }

    #[test]
    fn survival_full_clock() {
        let mut g = game(137, false);
        let b = g.battle.as_mut().unwrap();
        let focus = b.survival.as_ref().unwrap().focus;
        let k = b
            .spawn_points
            .iter()
            .position(|p| (p.x < 100) != (focus.x < 100. * TILE))
            .unwrap_or(0);
        b.set_human_spawn_choice(SpawnChoice::Point(k));
        b.request_human_respawn();
        step(&mut g, Default::default());
        walk(&mut g, focus, false);
        let mut stage = 0;
        for _ in 0..30000 {
            step(&mut g, Default::default());
            let b = g.battle.as_ref().unwrap();
            let zone = b.survival.as_ref().unwrap().zone(b.time);
            if zone.stage != stage {
                stage = zone.stage;
                println!(
                    "continuous 60 Hz stage {stage} time {} hp {}",
                    b.time,
                    b.human().unwrap().hp
                );
            }
            if g.phase == Phase::Won {
                break;
            }
        }
        let b = g.battle.as_ref().unwrap();
        assert!(g.phase == Phase::Won && b.time >= END && b.time < END + 0.1);
        assert!(b.crates.is_empty() && b.zones.is_empty() && b.drops.len() == 280);
        println!(
            "solo survived {} s, all {} floor items persisted",
            b.time,
            b.drops.len()
        );
    }
    #[test]
    fn survival_conflicts_and_finish() {
        use crate::{
            game::VicinityRef,
            inventory_action::{InventoryAction, PendingOrigin},
        };
        let mut g = game(44, true);
        let b = g.battle.as_mut().unwrap();
        assert!(b.set_slot_spawn_choice(0, SpawnChoice::Point(2)));
        b.request_slot_respawn(0);
        assert!(b.set_slot_spawn_choice(0, SpawnChoice::Point(7)));
        assert!(!b.prep_ready[0]);
        b.prep_timer = SIM_STEP;
        step(&mut g, Default::default());
        let b = g.battle.as_mut().unwrap();
        assert_ne!(b.selected_spawn[0], b.selected_spawn[1]);
        let d = b.drops[0];
        for f in b.fighters.iter_mut().flatten() {
            f.pos = d.pos;
        }
        let action =
            InventoryAction::Quick(PendingOrigin::Vicinity(VicinityRef::SkirmishDrop(d.id)));
        for i in [0, 1, 0] {
            g.slot_inventory(i, Some(action));
        }
        let b = g.battle.as_mut().unwrap();
        assert_eq!(b.drops.len(), 279);
        assert_eq!(
            b.fighters
                .iter()
                .flatten()
                .filter(|f| f.loadout.active_weapon().is_some())
                .count(),
            1
        );
        let f = b.fighters[0].as_mut().unwrap();
        let slot = f.loadout.slots[f.loadout.active].as_mut().unwrap();
        slot.attachments
            .install(AttachmentKind::Laser, [true; 6])
            .unwrap();
        f.armor = ArmorState::from_level(ArmorLevel::Lv3);
        let durability = f.armor.durability_units;
        b.time = 460.;
        let focus = b.survival.as_ref().unwrap().focus;
        for f in b.fighters.iter_mut().flatten() {
            f.pos = center(ivec2(127, 127));
        }
        for _ in 0..60 {
            step(&mut g, Default::default());
        }
        let b = g.battle.as_mut().unwrap();
        let f = b.human().unwrap();
        assert_eq!(f.hp, max_hp() - 25.);
        assert_eq!(f.armor.durability_units, durability);
        for f in b.fighters.iter_mut().flatten() {
            f.pos = focus;
        }
        for _ in 0..360 {
            step(&mut g, Default::default());
        }
        let b = g.battle.as_mut().unwrap();
        assert_eq!(b.human().unwrap().hp, max_hp() - 25.);
        for f in b.fighters.iter_mut().flatten() {
            f.pos = center(ivec2(127, 127));
            f.hp = 1.;
        }
        for _ in 0..60 {
            step(&mut g, Default::default());
        }
        let b = g.battle.as_ref().unwrap();
        assert!(b.is_finished() && b.winner().is_none() && b.survivors() == 0);
        assert_eq!(b.drops.iter().filter(|d|matches!(d.item,DropItem::Slot(e) if e.attachments.slots.contains(&Some(AttachmentKind::Laser)))).count(),1);
        println!(
            "timeout, contention, armor bypass, reentry, no regen, simultaneous draw, single whole gun drop passed"
        );
        let mut g = game(555, false);
        let b = g.battle.as_mut().unwrap();
        b.prep_timer = SIM_STEP;
        step(&mut g, Default::default());
        let b = g.battle.as_mut().unwrap();
        g.player.pos = b.survival.as_ref().unwrap().focus;
        b.time = END - 0.05;
        for _ in 0..6 {
            step(&mut g, Default::default());
        }
        assert!(g.phase == Phase::Won);
        let Map::Skirmish(s) = g.restart_map() else {
            panic!()
        };
        assert_ne!(s.seed, 555);
    }
}
