use super::*;
use crate::{
    editor::board::{cell, index},
    inventory::Medicine,
};
use serde::{Deserialize, Serialize};

pub(super) fn paired(w: WeaponKind, air: bool) -> u16 {
    if w == WeaponKind::Crossbow {
        return 10;
    }
    if crate::weapon::DMRS.contains(&w) {
        return if air { 40 } else { 30 };
    }
    match WeaponClass::from_weapon(w) {
        WeaponClass::Shotgun => 16,
        WeaponClass::Sniper if air => 20,
        WeaponClass::Sniper | WeaponClass::Pistol => 30,
        _ => 60,
    }
}
fn firearm(w: WeaponKind, air: bool) -> [DropItem; 2] {
    let mut e = SlotEntry::weapon(w);
    e.ammo = Some(0);
    [
        DropItem::Slot(e),
        DropItem::Ammo {
            caliber: AmmoCaliber::for_weapon(w).unwrap(),
            count: paired(w, air),
        },
    ]
}
fn loose(r: &mut Roll) -> DropItem {
    use AmmoCaliber::*;
    let caliber = r.pick(&[Mm9, Mm556, Mm762, Gauge12, Bolt]);
    let (min, n) = match caliber {
        Gauge12 => (8, 13),
        Bolt => (3, 8),
        _ => (20, 51),
    };
    DropItem::Ammo {
        caliber,
        count: min + (r.next() % n) as u16,
    }
}
fn med(r: &mut Roll) -> DropItem {
    let m = r.pick(&Medicine::ALL);
    DropItem::Med(m, if m == Medicine::Bandage { 3 } else { 1 })
}
fn grenade(r: &mut Roll) -> DropItem {
    DropItem::Slot(SlotEntry::throwable(
        r.pick(&[
            GrenadeKind::Frag,
            GrenadeKind::Smoke,
            GrenadeKind::Incendiary,
        ]),
        1,
    ))
}
fn part(r: &mut Roll) -> DropItem {
    DropItem::Attachment(r.pick(&AttachmentKind::ALL))
}
pub(super) fn tier(area: usize, rich: bool) -> usize {
    if rich || area >= 86 {
        2
    } else if area >= 68 {
        1
    } else {
        0
    }
}
impl Battle {
    pub(super) fn stock_homes(&mut self, r: &mut Roll, rich: [Vec2; 2]) {
        use WeaponKind::*;
        let guns: Vec<_> = [
            Carbine, Pistol, Shotgun, Rifle, Crossbow, Catalog2, S686, S12K, Akm, M16A4,
            Pp19Bizon, Mp5, Mini14, Slr,
        ]
        .into_iter()
        .filter(|w| {
            !AIRDROP_WEAPONS.contains(w)
                && AmmoCaliber::for_weapon(*w).is_some_and(|a| a != AmmoCaliber::Magnum)
        })
        .collect();
        let survey=self.board.survey().unwrap();
        for &(x, y, w, h) in &survey.map().homes {
            let mut floor: Vec<_> = (x + 1..x + w - 1)
                .flat_map(|u| (y + 1..y + h - 1).map(move |v| ivec2(u, v)))
                .filter(|&p| reachable(survey,p) && !self.board.blocked(center(p), RADIUS))
                .collect();
            let t = tier(
                floor.len(),
                rich.contains(&center(ivec2(x + w / 2, y + h / 2))),
            );
            // Keep insertion squares free so a newly dropped item at a player's
            // feet cannot tie a pre-existing weapon during quick pickup.
            floor.retain(|p| survey.art(p.x,p.y)==b'i' && !self.spawn_points.contains(p));
            let n = t + usize::from(r.next() % 3 != 0);
            for _ in 0..n {
                let start = r.next() % floor.len();
                let i = (0..floor.len())
                    .map(|i| (i + start) % floor.len())
                    .find(|&i| floor.iter().any(|&p| (p - floor[i]).length_squared() == 1))
                    .unwrap();
                let a = floor.swap_remove(i);
                let j = floor
                    .iter()
                    .position(|&p| (p - a).length_squared() == 1)
                    .unwrap();
                let b = floor.swap_remove(j);
                let [gun, ammo] = firearm(r.pick(&guns), false);
                self.push_ground_drop(center(a), gun);
                self.push_ground_drop(center(b), ammo);
            }
            let armor = DropItem::Armor(ArmorState::from_level(r.pick(&[
                ArmorLevel::Lv1,
                ArmorLevel::Lv1,
                ArmorLevel::Lv2,
            ])));
            let bag = DropItem::Backpack(if t == 2 && r.next() % 16 == 0 {
                BackpackKind::Lv3
            } else {
                r.pick(&[BackpackKind::Lv1, BackpackKind::Lv2])
            });
            let mut extra = vec![];
            let piles = if t == 0 && n == 1 {
                0
            } else {
                t.saturating_sub(1) + r.next() % 2 + usize::from(t == 0)
            };
            for _ in 0..piles {
                extra.push(loose(r))
            }
            if t == 0 {
                for _ in 0..=r.next() % 2 {
                    let options = [armor, bag, med(r), grenade(r), part(r)];
                    extra.push(r.pick(&options))
                }
            } else {
                for _ in 0..t + usize::from(r.next() % 3 != 0) {
                    extra.push(part(r))
                }
                for _ in 0..t + usize::from(r.next() % 3 != 0) {
                    extra.push(med(r))
                }
                for _ in 0..=r.next() % 2 {
                    extra.push(grenade(r))
                }
                if t == 2 {
                    extra.extend([armor, bag])
                } else {
                    extra.push(r.pick(&[armor, bag]))
                }
                if t == 2 || r.next() % 3 == 0 {
                    extra.push(DropItem::Slot(SlotEntry::weapon(
                        r.pick(&[Dagger, Saber, Spear]),
                    )))
                }
            }
            for item in extra {
                self.push_ground_drop(center(floor.swap_remove(r.next() % floor.len())), item)
            }
        }
    }
    pub(in crate::editor::combat) fn airdrop_items(
        &mut self,
        pool: &[WeaponKind],
    ) -> Vec<DropItem> {
        use AttachmentKind::*;
        let w = pool[self.next_u64() as usize % pool.len()];
        let high = [
            Scope8,
            Scope4,
            Suppressor,
            MuzzleBrake,
            Extended,
            Quick,
            VerticalGrip,
            Stock,
            Laser,
        ];
        let fits: Vec<_> = high
            .iter()
            .copied()
            .filter(|&a| self.profiles.allows(w, a))
            .collect();
        let choices = if fits.is_empty() { &high[..] } else { &fits };
        let [gun, ammo] = firearm(w, true);
        vec![
            gun,
            ammo,
            DropItem::Armor(ArmorState::from_level(ArmorLevel::Lv3)),
            DropItem::Backpack(BackpackKind::Lv3),
            DropItem::Med(Medicine::Kit, 2),
            DropItem::Attachment(choices[self.next_u64() as usize % choices.len()]),
        ]
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
// Only released cargo crosses the wire. The authority keeps upcoming sites private.
pub struct Airspace {
    pub flight: Option<Flight>,
    pub crates: Vec<Cargo>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Flight {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub start: f32,
}
pub const TRANSIT: f32 = 22.;
pub const DESCENT: f32 = 7.;
impl Flight {
    pub fn position(&self, time: f32) -> Vec2 {
        Vec2::from(self.from).lerp(self.to.into(), (time - self.start) / TRANSIT)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cargo {
    pub point: [f32; 2],
    pub released: f32,
    pub landed: bool,
    pub emptied: Option<f32>,
    // Reserved cache owner, followed by the unique cargo number within this match.
    pub key: (u64, u64),
}
impl Cargo {
    pub fn height(&self, time: f32) -> f32 {
        (1. - (time - self.released) / DESCENT).clamp(0., 1.)
    }
    pub fn smoke(&self, time: f32) -> f32 {
        if !self.landed {
            return 0.;
        }
        ((self.released + DESCENT + 55. - time) / 4.)
            .min(self.emptied.map_or(1., |t| 1. + t - time))
            .clamp(0., 1.)
    }
}
fn open(board: &Board, p: Vec2, z: &Zone, dist: &[u16]) -> bool {
    let t = cell(p);
    p.distance(z.center) <= z.radius
        && p.distance(z.target) <= z.next
        && p.min_element() > TILE
        && p.max_element() < board.size() - TILE
        && !board.ice(cell(p)) && !board.water(p)
        && !board.blocked(p, TILE)
        && dist[index(t)] != u16::MAX
        && !board.survey().unwrap().map()
            .homes
            .iter()
            .any(|&(x, y, w, h)| (x..x + w).contains(&t.x) && (y..y + h).contains(&t.y))
}
fn edge(p: Vec2, d: Vec2, size: f32) -> Vec2 {
    let bounds = vec2(
        if d.x > 0. { size } else { 0. },
        if d.y > 0. { size } else { 0. },
    );
    p + d * (((bounds - p) / d).min_element() + TILE)
}
impl Battle {
    pub fn nearby_airdrop(&self, p: Vec2) -> bool {
        self.survival.as_ref().is_some_and(|r| {
            r.air
                .crates
                .iter()
                .any(|c| c.landed && c.emptied.is_none() && self.loot_reachable(p, c.point.into()))
        })
    }
    pub(crate) fn step_airspace(&mut self) {
        let now = self.time;
        let Some(r) = self.survival.as_mut() else {
            return;
        };
        let z = r.zone(now);
        if z.stage <= 4 && z.stage > r.launched {
            let islands = self.board.survey() == Some(delta::Survey::Archipelago);
            let dist = self.board.distances(if islands {
                ivec2(184, 174)
            } else {
                ivec2(192, 192)
            });
            let mut rng = Roll(r.seed.wrapping_add(z.stage as u64));
            let mut site = None;
            let mut single = None;
            let double = z.stage == 3 && rng.next() % 3 == 0;
            for _ in 0..(if islands { 4096 } else { 2048 }) {
                let p = center(cell(
                    z.target
                        + vec2(rng.next() as f32, rng.next() as f32) * (2. * z.next / u32::MAX as f32)
                        - Vec2::splat(z.next),
                ));
                if !open(&self.board, p, &z, &dist) {
                    continue;
                }
                let d = Vec2::from_angle(rng.next() as f32 * std::f32::consts::TAU / u32::MAX as f32);
                let a = edge(p, -d, self.board.size());
                let b = edge(p, d, self.board.size());
                let q = p + (b - a) * (2.5 / TRANSIT);
                // If no pair fits, keep the first valid single site for this stage.
                single.get_or_insert((p, a, b, q));
                if double && !open(&self.board, q, &z, &dist) {
                    continue;
                }
                site = Some((p, a, b, q));
                break;
            }
            // Exhaustive fallback in the next circle, only when random probes missed dry land.
            if islands && site.is_none() && single.is_none() {
                let lo = cell(z.target - Vec2::splat(z.next)).max(IVec2::ZERO);
                let hi = cell(z.target + Vec2::splat(z.next)).min(IVec2::splat(383));
                if let Some(p) = (lo.y..=hi.y)
                    .flat_map(|y| (lo.x..=hi.x).map(move |x| center(ivec2(x, y))))
                    .find(|&p| open(&self.board, p, &z, &dist))
                {
                    let d = Vec2::from_angle(1.);
                    single = Some((
                        p,
                        edge(p, -d, self.board.size()),
                        edge(p, d, self.board.size()),
                        p,
                    ));
                }
            }
            let double = double && site.is_some();
            if let Some((p, a, b, q)) = site.or(single) {
                r.launched = z.stage;
                r.air.flight = Some(Flight {
                    from: a.into(),
                    to: b.into(),
                    start: now,
                });
                let release = now + TRANSIT * p.distance(a) / a.distance(b);
                r.pending.push((release, p));
                if double {
                    r.pending.push((release + 2.5, q))
                }
            }
        }
        if r.air
            .flight
            .as_ref()
            .is_some_and(|f| now > f.start + TRANSIT + 4.)
        {
            r.air.flight = None
        }
        r.pending.retain(|&(released, p)| {
            if now < released {
                return true;
            }
            r.air.crates.push(Cargo {
                point: p.into(),
                released,
                landed: false,
                emptied: None,
                key: (u64::MAX, r.air.crates.len() as u64),
            });
            false
        });
        let mut land = vec![];
        for c in &mut r.air.crates {
            if !c.landed && c.height(now) == 0. {
                c.landed = true;
                land.push((Vec2::from(c.point), c.key));
            } else if c.landed
                && c.emptied.is_none()
                && !self.drops.iter().any(|d| d.death == Some(c.key))
            {
                c.emptied = Some(now);
            }
        }
        for (p, key) in land {
            for item in self.airdrop_items(AIRDROP_WEAPONS) {
                self.place_loot(p, p, item, Some(key))
            }
        }
    }
}
