use crate::arena::Map;
use crate::sim_math::*;

pub const GRIP_HEIGHT: f32 = 10.0;
pub const WEAPON_SCALE: f32 = 1.25;
pub const HEALTH_UNITS_PER_POINT: u16 = 100;
pub const THRUST_RANGE_SCALE: f32 = 1.30;
#[cfg(test)]
pub const DAGGER_DAMAGE: u8 = 2;
pub const DAGGER_TIP_FROM_GRIP: f32 = 10.5 * WEAPON_SCALE;
pub const DAGGER_REACH: f32 = (19.0 + DAGGER_TIP_FROM_GRIP) * THRUST_RANGE_SCALE;
#[cfg(test)]
pub const DAGGER_THRUST: MeleeHit = MeleeHit {
    reach: DAGGER_REACH,
    width: 2.0,
    damage: DAGGER_DAMAGE,
    recoil: 8.0,
};
const WINDUP: f32 = 0.06;
const THRUST_END: f32 = 0.13;
const RECOVERY_END: f32 = 0.27;

pub struct FirearmAsset {
    pub kind: WeaponKind,
    pub id: &'static str,
    pub group: &'static str,
    pub image: &'static [u8],
    pub shots: &'static [&'static [u8]],
}
impl FirearmAsset {
    pub fn size(&self) -> Vec2 {
        vec2(
            u32::from_be_bytes(self.image[16..20].try_into().unwrap()) as f32,
            u32::from_be_bytes(self.image[20..24].try_into().unwrap()) as f32,
        )
    }
    pub fn grip(&self) -> Vec2 {
        match (self.group, self.id) {
            ("smgs", "v9") => vec2(6.5, 5.5),
            ("shotguns", "s686") => vec2(10.0, 5.5),
            ("shotguns", "s12k") => vec2(9.5, 7.0),
            ("rifles", "akm") => vec2(9.5, 7.0),
            ("rifles", "m16a4") => vec2(9.5, 7.5),
            ("rifles", "groza") => vec2(17.5, 9.0),
            ("smgs", "pp19_bizon") => vec2(8.5, 7.0),
            ("smgs", "mp5") => vec2(9.5, 7.0),
            ("dmrs", "mini_14") => vec2(10.5, 5.5),
            ("dmrs", "slr") => vec2(9.5, 7.0),
            ("dmrs", "mk14") => vec2(10.0, 7.0),
            _ => self.size() * vec2(if self.group == "pistols" { 0.22 } else { 0.32 }, 0.65),
        }
    }
}
include!(concat!(env!("OUT_DIR"), "/weapons.rs"));

impl WeaponKind {
    pub fn asset_index(self) -> Option<usize> {
        FIREARMS.iter().position(|entry| entry.kind == self)
    }
    pub fn magazine_art(self) -> Option<(Rect, Vec2)> {
        if self == Self::Carbine {
            return Some((crate::carbine::MAGAZINE_SOURCE, crate::carbine::GRIP));
        }
        let asset = &FIREARMS[self.asset_index()?];
        // Factory pixel coordinates below the receiver. The attachment
        // baseplate travels with this region, never with the receiver.
        let (x, y, w, h) = match self {
            Self::Catalog2 => (10, 7, 4, 4),
            Self::Akm => (17, 6, 6, 5),
            Self::M16A4 => (16, 7, 4, 4),
            Self::Groza => (7, 8, 6, 5),
            Self::Mini14 => (16, 7, 4, 3),
            Self::Mk14 => (18, 5, 4, 5),
            Self::Slr => (16, 6, 4, 4),
            Self::Mp5 => (16, 6, 6, 5),
            Self::Pp19Bizon => (13, 6, 12, 4),
            Self::S12K => (17, 6, 6, 5),
            Self::Frost => (16, 6, 6, 4),
            _ => return None,
        };
        Some((Rect::new(x as f32, y as f32, w as f32, h as f32), asset.grip()))
    }

    pub fn from_gun(gun: crate::gun_settings::Gun) -> Self {
        match gun {
            crate::gun_settings::Gun::Carbine => Self::Carbine,
            crate::gun_settings::Gun::Shotgun => Self::Shotgun,
            crate::gun_settings::Gun::Crossbow => Self::Crossbow,
            crate::gun_settings::Gun::Catalog(i) => FIREARMS
                .get(i)
                .map_or(Self::Carbine, |a| a.kind),
        }
    }

    /// Fixed-hit-count damage against gun-destructible obstacles:
    /// - Rifles, SMGs, Pistols: 10 shots to destroy
    /// - Crossbow & Snipers (Rifle / Frost): 2 shots to destroy
    /// - Shotgun: 3 full blasts (distributed across pellets)
    /// - Melee: 4 strikes
    pub fn obstacle_hit_units(self, max_hp: u16, pellets: f32) -> u32 {
        let max_hp = u32::from(max_hp);
        if max_hp == 0 {
            return 0;
        }
        if self == Self::Crossbow || SNIPERS.contains(&self) {
            return max_hp.div_ceil(2);
        }
        if DMRS.contains(&self) {
            return max_hp.div_ceil(5);
        }
        if SHOTGUNS.contains(&self) {
            let total_blast = max_hp.div_ceil(3);
            let n = (pellets.round() as u32).max(1);
            return total_blast.div_ceil(n);
        }
        if matches!(self, Self::Dagger | Self::Saber | Self::Spear) {
            return max_hp.div_ceil(4);
        }
        max_hp.div_ceil(10)
    }

    pub fn magazine_fed(self) -> bool {
        self == Self::Carbine || self.asset_index().is_some()
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Dagger => "IRON DAGGER",
            Self::Saber => "SABER",
            Self::Spear => "SPEAR",
            Self::Crossbow => "CROSSBOW",
            Self::Carbine => "ASSAULT RIFLE",
            Self::Rifle => "SNIPER",
            Self::Shotgun => "PUMP SHOTGUN",
            _ => FIREARMS[self.asset_index().unwrap()].id,
        }
    }

    pub fn pose(
        self,
        aim: Vec2,
        facing_left: bool,
        dagger: &Dagger,
        dagger_reach: f32,
    ) -> HeldPose {
        let side = if facing_left { -1.0 } else { 1.0 };
        let (offset, direction) = match self {
            Self::Dagger => (vec2(11.0, 2.0), aim.rotate(Vec2::from_angle(side * 0.36))),
            Self::Saber => (vec2(10.0, 1.0), vec2(side, -0.85)),
            Self::Spear => (vec2(8.0, 0.0), vec2(side * 0.24, -1.0)),
            Self::Crossbow => (vec2(9.0, 0.5), aim),
            Self::Pistol => (vec2(11.0, 1.0), aim),
            _ if self.magazine_fed() => (vec2(8.0, 0.0), aim),
            Self::Rifle => (vec2(9.0, -3.0), aim),
            Self::Shotgun => (vec2(8.0, 1.0), aim),
            _ => (vec2(8.0, 0.0), aim),
        };
        let idle = HeldPose {
            offset: vec2(offset.x * side, offset.y),
            direction,
        };
        if self == Self::Saber
            && let Some(t) = dagger.slash_phase()
        {
            let direction = aim.rotate(Vec2::from_angle(
                (t - 0.5) * side * crate::balance::combat_balance().slash_arc_deg.to_radians(),
            ));
            return HeldPose {
                offset: direction * 10.,
                direction,
            };
        }
        if self == Self::Dagger {
            dagger.thrust_pose(idle, aim, dagger_reach)
        } else {
            idle
        }
    }
}

#[derive(Default, Debug, serde::Serialize, serde::Deserialize, Clone, Copy)]
pub struct Dagger {
    thrust_elapsed: Option<f32>,
}

#[derive(Clone, Copy)]
pub struct HeldPose {
    pub offset: Vec2,
    pub direction: Vec2,
}

#[derive(Clone, Copy)]
pub struct MeleeHit {
    pub reach: f32,
    pub width: f32,
    pub damage: u8,
    pub recoil: f32,
}

pub enum Attack {
    Thrust(MeleeHit),
    Throw(ThrowPower),
    FireCarbine(Vec2),
    FireShotgun(Vec2),
    FireCrossbow(Vec2),
}

pub const fn health_units(points: u8) -> u16 {
    points as u16 * HEALTH_UNITS_PER_POINT
}

pub struct ThrowPower {
    pub speed: f32,
    pub range: f32,
    pub damage: u8,
    pub tip_distance: f32,
}

impl Dagger {
    pub fn advance(&mut self, dt: f32, attack: bool) -> bool {
        self.advance_blade(dt, attack, false)
    }
    pub fn advance_blade(&mut self, dt: f32, attack: bool, saber: bool) -> bool {
        if attack && self.thrust_elapsed.is_none() {
            self.thrust_elapsed = Some(0.0);
        }

        let Some(before) = self.thrust_elapsed else {
            return false;
        };
        let elapsed = before + dt;
        let strike = before < THRUST_END && elapsed >= THRUST_END;
        self.thrust_elapsed = (elapsed
            < if saber {
                crate::balance::combat_balance().slash_cooldown
            } else {
                RECOVERY_END
            })
        .then_some(elapsed);
        strike
    }

    pub fn slash_phase(&self) -> Option<f32> {
        // Recovery may be much longer than the visible sweep.
        self.thrust_elapsed.filter(|&t| t <= 0.22).map(|t| t / 0.22)
    }
    pub fn is_thrusting(&self) -> bool {
        self.thrust_elapsed.is_some()
    }

    fn thrust_pose(&self, idle: HeldPose, aim: Vec2, reach: f32) -> HeldPose {
        let Some(elapsed) = self.thrust_elapsed else {
            return idle;
        };

        let align = (elapsed / WINDUP).min(1.0);
        let extend = ((elapsed - WINDUP) / (THRUST_END - WINDUP)).clamp(0.0, 1.0);
        let recover = ((elapsed - THRUST_END) / (RECOVERY_END - THRUST_END)).max(0.0);
        let forward = aim * (6.0 + (reach - DAGGER_TIP_FROM_GRIP - 6.0) * extend);
        HeldPose {
            offset: idle.offset.lerp(forward, align * (1.0 - recover)),
            direction: aim,
        }
    }

    pub fn trail(&self) -> Option<f32> {
        let elapsed = self.thrust_elapsed?;
        let appear = ((elapsed - WINDUP) / (THRUST_END - WINDUP)).clamp(0.0, 1.0);
        let fade = (1.0 - (elapsed - THRUST_END) / 0.055).clamp(0.0, 1.0);
        let opacity = appear * fade;
        (opacity > 0.0).then_some(opacity)
    }
}

pub fn thrust_hit_distance(
    map: Map,
    hit: MeleeHit,
    origin: Vec2,
    aim: Vec2,
    height: f32,
    target: Vec2,
    radius: f32,
) -> Option<f32> {
    let offset = target - origin;
    let along = offset.dot(aim);
    let across = offset.perp_dot(aim);
    let overlap = (radius + hit.width).powi(2) - across * across;
    if along < 0.0 || overlap < 0.0 {
        return None;
    }
    let distance = (along - overlap.sqrt()).max(0.0);
    if distance > hit.reach {
        return None;
    }
    weapon_path_clear(map, origin, origin + aim * distance, height, hit.width).then_some(distance)
}

pub fn weapon_path_clear(map: Map, from: Vec2, to: Vec2, height: f32, width: f32) -> bool {
    let steps = (from.distance(to) / 2.0).ceil().max(1.0) as usize;
    (1..=steps).all(|step| {
        map.blocked_projectile(from.lerp(to, step as f32 / steps as f32), width, height)
            .is_none()
    })
}

pub fn in_arc(aim: Vec2, delta: Vec2, reach: f32, arc: f32) -> bool {
    delta.length_squared() <= reach * reach
        && (delta == Vec2::ZERO
            || aim.normalize_or_zero().dot(delta.normalize()) + 1e-6
                >= (arc * 0.5).to_radians().cos())
}
pub fn slash_hits(map: Map, origin: Vec2, aim: Vec2, height: f32, reach: f32, pos: Vec2) -> bool {
    in_arc(
        aim,
        pos - origin,
        reach,
        crate::balance::combat_balance().slash_arc_deg,
    ) && weapon_path_clear(map, origin, pos, height, 0.5)
}
pub fn slash_tiles(map: Map, origin: Vec2, aim: Vec2, height: f32, reach: f32) -> Vec<IVec2> {
    use crate::editor::board::{cell, center};
    let mut out = Vec::new();
    if let Map::Skirmish(s) = map {
        let lo = cell(origin - Vec2::splat(reach)).max(IVec2::ZERO);
        let hi = cell(origin + Vec2::splat(reach))
            .min(IVec2::splat(crate::editor::board::SIDE as i32 - 1));
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                let tile = ivec2(x, y);
                let delta = center(tile) - origin;
                if !s.board.cell_kind(tile).destructible()
                    || !in_arc(
                        aim,
                        delta,
                        reach,
                        crate::balance::combat_balance().slash_arc_deg,
                    )
                {
                    continue;
                }
                let steps = delta.length().ceil() as usize;
                if (1..=steps).find_map(|i| {
                    map.blocked_projectile(origin + delta * (i as f32 / steps as f32), 0.5, height)
                }) == Some(tile)
                {
                    out.push(tile)
                }
            }
        }
    }
    out
}
#[test]
fn balance_slash_edges() {
    for angle in [-60f32, 0., 60., 61., 180.] {
        assert_eq!(
            in_arc(
                Vec2::X,
                Vec2::from_angle(angle.to_radians()) * 20.,
                40.,
                120.
            ),
            angle.abs() <= 60.
        );
    }
    assert!(!in_arc(Vec2::X, Vec2::X * 41., 40., 120.));
}
