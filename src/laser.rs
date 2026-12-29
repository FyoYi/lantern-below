use crate::{
    attachments::AttachmentKind, editor::combat::Battle, sim_math::*, weapon::GRIP_HEIGHT,
};

pub const LASER_BEAM_RANGE: f32 = 224.;
#[derive(Clone, Copy, Debug)]
pub struct Beam {
    pub start: Vec2,
    pub end: Vec2,
    pub hit: bool,
}

impl Battle {
    pub fn laser(&self, i: usize, local: Option<&crate::game::Player>) -> Option<Beam> {
        let f = self.fighters.get(i)?.as_ref()?;
        if !f.alive() {
            return None;
        }
        let (pos, height, left, pose, loadout, skin) = if let Some(p) = local {
            let kind = p.weapon?;
            if p.diving || p.is_switching() || p.health == 0 {
                return None;
            }
            (
                p.pos,
                p.height + GRIP_HEIGHT,
                p.facing_left,
                p.weapon_pose(kind),
                p.loadout,
                p.skin,
            )
        } else {
            if f.diving || f.switch_left() > 0. {
                return None;
            }
            (
                f.pos,
                f.lift() + GRIP_HEIGHT,
                f.facing.x < 0.,
                f.pose(),
                f.loadout,
                self.skin_of(i),
            )
        };
        let kind = loadout.active_weapon()?;
        let kit = loadout.active_attachments();
        if loadout.reserved(loadout.active)
            || (!self.aboard(pos) && self.board.deep(pos))
            || !kit.slots.contains(&Some(AttachmentKind::Laser))
            || crate::carbine::bore(kind, kit) == Vec2::ZERO
        {
            return None;
        }
        let drop = Vec2::Y * height;
        let grip = crate::carbine::aligned_grip((pos - drop).round(), skin, left, kind, kit, pose);
        let shot = crate::carbine::ShotOrigin::fitted(kind, grip, pose, left, height, kit);
        let start = shot.muzzle + drop;
        let dir = shot.aim.try_normalize()?;
        let barrel = start - pos;
        if self
            .laser_wall(pos, barrel.normalize_or_zero(), barrel.length(), height)
            .is_some()
        {
            return None;
        }
        let mut dist = self
            .laser_wall(start, dir, LASER_BEAM_RANGE, height)
            .unwrap_or(LASER_BEAM_RANGE);
        for (j, other) in self.fighters.iter().enumerate() {
            let Some(o) = other.as_ref().filter(|o| o.alive() && i != j) else {
                continue;
            };
            if o.pos.distance_squared(start) > (dist + 40.).powi(2) {
                continue;
            }
            if let Some(t) = crate::game::round_contact(
                start,
                start + dir * dist,
                height,
                o.pos,
                o.pos,
                crate::arena::PLAYER_RADIUS,
                Some((
                    o.animation.frame(),
                    self.skin_of(j),
                    o.facing.x < 0.,
                    o.lift(),
                )),
            ) {
                dist *= t;
            }
        }
        Some(Beam {
            start: shot.muzzle,
            end: shot.muzzle + dir * dist,
            hit: dist < LASER_BEAM_RANGE,
        })
    }

    fn laser_wall(&self, start: Vec2, dir: Vec2, len: f32, height: f32) -> Option<f32> {
        let blocked = |t| {
            self.board
                .blocked_projectile(start + dir * t, 0.75, height)
                .is_some()
        };
        for n in 0..=len.ceil() as usize {
            let mut hi = (n as f32).min(len);
            if blocked(hi) {
                let mut lo = (hi - 1.).max(0.);
                for _ in 0..9 {
                    let mid = (lo + hi) * 0.5;
                    if blocked(mid) { hi = mid } else { lo = mid }
                }
                return Some(lo);
            }
        }
        None
    }
}

impl Beam {
    pub fn visible(self, mut see: impl FnMut(Vec2) -> bool, mut emit: impl FnMut(Beam)) {
        let len = self.start.distance(self.end).ceil().max(1.) as usize;
        let mut first = None;
        for n in 0..=len {
            let p = self.start.lerp(self.end, n as f32 / len as f32);
            if see(p) {
                first.get_or_insert(p);
            } else if let Some(start) = first.take() {
                emit(Beam {
                    start,
                    end: self.start.lerp(self.end, (n - 1) as f32 / len as f32),
                    hit: false,
                });
            }
        }
        if let Some(start) = first {
            emit(Beam { start, ..self });
        }
    }
}

#[cfg(feature = "client")]
pub fn draw(beam: Beam) {
    use macroquad::prelude::*;
    let Beam { start, end, hit } = beam;
    let pieces = if hit { 1 } else { 24 };
    for i in 0..pieces {
        let a = start.lerp(end, i as f32 / pieces as f32);
        let b = start.lerp(end, (i + 1) as f32 / pieces as f32);
        let alpha = if hit {
            1.
        } else {
            ((pieces - i) as f32 / 6.).min(1.)
        };
        for (w, opacity) in [(2.4, 0.14), (0.72, 0.86)] {
            draw_line(
                a.x,
                a.y,
                b.x,
                b.y,
                w,
                Color::new(1., 0.035, 0.07, opacity * alpha),
            );
        }
    }
    if hit {
        draw_circle(end.x, end.y, 2.5, color_u8!(255, 12, 16, 68));
        draw_circle(end.x, end.y, 1.2, color_u8!(255, 40, 40, 255));
    }
}
