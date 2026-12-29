use crate::sim_math::*;

pub const WIDTH: f32 = 480.0;
pub const HEIGHT: f32 = 270.0;
const COMBAT_FLOOR: Rect = Rect::new(24.0, 57.0, 432.0, 168.0);
pub const TRAINING_FLOOR: Rect = Rect::new(6.0, -96.0, 468.0, 459.0);
const PLAY_VIEW: Rect = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
pub const ENTRY: Vec2 = Vec2::new(240.0, 187.0);
pub const TRAINING_LINE_Y: f32 = 231.0;
pub const TRAINING_BENCH_Y: f32 = 327.0;
pub const TARGET_CONSOLE_POS: Vec2 = Vec2::new(26.0, TRAINING_LINE_Y + 9.0);
pub const PLAYER_RADIUS: f32 = 5.0;
pub const SLOT_WIDTH: f32 = 440.0 / crate::weapon::WeaponKind::ALL.len() as f32;
pub fn bench_position(index: usize) -> Vec2 {
    vec2(20.0 + (index as f32 + 0.5) * SLOT_WIDTH, TRAINING_BENCH_Y)
}
const TRAINING_PROPS: [Obstacle; 2] = [
    Obstacle {
        rect: Rect::new(20.0, TRAINING_BENCH_Y - 6.0, 440.0, 13.0),
        height: 8.0,
    },
    Obstacle {
        rect: Rect::new(
            TARGET_CONSOLE_POS.x - 9.0,
            TARGET_CONSOLE_POS.y - 4.0,
            18.0,
            9.0,
        ),
        height: 9.0,
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Map {
    Skirmish(crate::editor::Setup),
    Combat,
    Training,
}

#[derive(Clone, Copy)]
pub struct MapView {
    pub offset: Vec2,
    pub rotation: f32,
    pub zoom: f32,
}

pub fn clamp_camera_axis(val: f32, world: f32, view: f32) -> f32 {
    if world + 16.0 <= view {
        (world - view) * 0.5
    } else {
        val.clamp(-8.0, world + 8.0 - view)
    }
}

impl MapView {
    pub fn follow(map: Map, player: Vec2) -> Self {
        if let Map::Skirmish(setup) = map {
            let span = vec2(WIDTH, HEIGHT);
            let world_size = setup.board.size();
            return Self {
                offset: vec2(
                    clamp_camera_axis(player.x - span.x * 0.5, world_size, span.x),
                    clamp_camera_axis(player.y - span.y * 0.5, world_size, span.y),
                ),
                rotation: 0.,
                zoom: 1.0,
            };
        }
        if map == Map::Combat {
            return Self {
                offset: Vec2::ZERO,
                rotation: 0.0,
                zoom: 1.0,
            };
        }
        let floor = TRAINING_FLOOR;
        let span = vec2(PLAY_VIEW.w, PLAY_VIEW.h);
        let padding = Vec2::splat(6.0);
        let near_limit = (player.y - span.y * 0.5).clamp(floor.y, 48.0);
        let first = vec2(floor.x, near_limit) - padding;
        let last = vec2(floor.right(), floor.bottom()) + padding - span;
        // Reveal the far targets as the player walks from the benches to the firing line.
        let look_ahead = ((TRAINING_BENCH_Y - 26.0 - player.y) * 1.3).clamp(0.0, 88.0);
        let origin = (player - span * 0.5 - Vec2::Y * look_ahead).clamp(first, last);
        Self {
            offset: origin - vec2(PLAY_VIEW.x, PLAY_VIEW.y),
            rotation: 0.0,
            zoom: 1.0,
        }
    }

    pub fn ease_toward(&mut self, target: Self, map: Map, dt: f32) {
        let weight = 1.0 - (-6.0 * dt).exp();
        let delta = (target.offset - self.offset) * weight;
        self.offset += match map {
            Map::Skirmish(_) => delta,
            _ => delta.clamp_length_max(126.0 * dt),
        };
    }

    pub fn pixel_aligned(self) -> Self {
        Self {
            offset: self.offset.round(),
            ..self
        }
    }

    pub fn world_at(self, screen: Vec2) -> Vec2 {
        let center = vec2(WIDTH, HEIGHT) * 0.5;
        let z = self.zoom.max(0.1);
        center
            + self.offset
            + ((screen - center) / z).rotate(Vec2::from_angle(-self.rotation.to_radians()))
    }

    pub fn screen_at(self, world: Vec2) -> Vec2 {
        let center = vec2(WIDTH, HEIGHT) * 0.5;
        let z = self.zoom.max(0.1);
        center + self.screen_direction(world - self.offset - center) * z
    }

    pub fn screen_direction(self, direction: Vec2) -> Vec2 {
        direction.rotate(Vec2::from_angle(self.rotation.to_radians()))
    }

    pub fn visible(self) -> Rect {
        let z = self.zoom.max(0.1);
        let half = vec2(PLAY_VIEW.w, PLAY_VIEW.h) * (0.5 / z);
        let axes = Vec2::from_angle(self.rotation.to_radians());
        let extent = axes.abs() * half.x + axes.perp().abs() * half.y;
        let origin = self.world_at(vec2(PLAY_VIEW.w, PLAY_VIEW.h) * 0.5) - extent;
        Rect::new(origin.x, origin.y, extent.x * 2.0, extent.y * 2.0)
    }

    pub fn pointer_target(self, map: Map, screen: Vec2) -> Option<Vec2> {
        let world = self.world_at(screen);
        (PLAY_VIEW.contains(screen) && map.contains_world(world)).then_some(world)
    }
}

#[derive(Default)]
pub struct CameraShake {
    degrees: f32,
    remaining: f32,
    duration: f32,
}

impl CameraShake {
    pub fn start(&mut self, degrees: f32, duration: f32) {
        self.degrees = degrees;
        self.remaining = duration;
        self.duration = duration;
    }

    pub fn advance(&mut self, dt: f32) {
        self.remaining = (self.remaining - dt).max(0.0);
    }

    pub fn rotation(&self) -> f32 {
        if self.remaining <= 0.0 {
            return 0.0;
        }
        let remaining = self.remaining / self.duration;
        let phase = (1.0 - remaining) * std::f32::consts::TAU;
        self.degrees * phase.cos() * remaining.powi(2)
    }
}

impl Map {
    fn bounds(self) -> Option<Rect> {
        match self {
            Self::Skirmish(setup) => Some(Rect::new(
                0.,
                0.,
                setup.board.size(),
                setup.board.size(),
            )),
            Self::Combat => Some(COMBAT_FLOOR),
            Self::Training => Some(TRAINING_FLOOR),
        }
    }

    pub fn contains_world(self, point: Vec2) -> bool {
        point.is_finite() && self.bounds().is_none_or(|floor| floor.contains(point))
    }

    pub fn entry(self) -> Vec2 {
        match self {
            Self::Skirmish(s) => s.human_pos(),
            Self::Combat => ENTRY,
            Self::Training => vec2(240.0, TRAINING_BENCH_Y - 29.0),
        }
    }

    pub fn obstacles(self) -> &'static [Obstacle] {
        match self {
            Self::Skirmish(_) => &[],
            Self::Combat => &OBSTACLES,
            Self::Training => &TRAINING_PROPS,
        }
    }

    pub fn is_wood_floor(self, pos: Vec2) -> bool {
        matches!(self, Self::Skirmish(s) if s.board.is_wood_floor(pos))
    }

    pub fn is_deep_water(self, pos: Vec2) -> bool {
        matches!(self, Self::Skirmish(s) if s.board.deep(pos) && !s.board.on_cruise(pos))
    }

    pub fn on_low_jumpable(self, pos: Vec2, radius: f32) -> bool {
        if let Self::Skirmish(s) = self {
            return s.board.on_low_jumpable(pos, radius);
        }
        self.blocked(pos, radius, 0.0) && !self.blocked(pos, radius, 10.0)
    }

    pub fn low_obstacle_glide_dir(self, pos: Vec2, air_vel: Vec2, radius: f32) -> Option<Vec2> {
        if let Self::Skirmish(s) = self {
            return s.board.low_obstacle_glide_dir(pos, air_vel, radius);
        }
        if air_vel.length_squared() > 4.0 {
            let dir = air_vel.normalize();
            for step in 1..=10 {
                let probe = pos + dir * (step as f32 * 4.0);
                if self.blocked(probe, radius, 10.0) {
                    break;
                }
                if !self.blocked(probe, radius, 0.0) {
                    return Some(dir);
                }
            }
        }
        for dir in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            for step in 1..=10 {
                let probe = pos + dir * (step as f32 * 4.0);
                if !self.blocked(probe, radius, 0.0) {
                    return Some(dir);
                }
            }
        }
        None
    }

    pub fn blocked(self, pos: Vec2, radius: f32, height: f32) -> bool {
        if let Self::Skirmish(s) = self {
            return s.board.body_blocked(pos, radius, height);
        }
        self.obstacles().iter().any(|obstacle| {
            if height >= obstacle.height {
                return false;
            }
            let rect = obstacle.rect;
            let nearest = pos.clamp(vec2(rect.x, rect.y), vec2(rect.right(), rect.bottom()));
            pos.distance_squared(nearest) < radius * radius
        })
    }

    pub fn blocked_projectile(self, pos: Vec2, radius: f32, height: f32) -> Option<IVec2> {
        if let Self::Skirmish(s) = self {
            return s.board.blocked_projectile(pos, radius, height);
        }
        self.blocked(pos, radius, height).then_some(IVec2::ZERO)
    }

    pub fn blocked_throwable(self, pos: Vec2, radius: f32, height: f32) -> Option<IVec2> {
        if let Self::Skirmish(s) = self {
            return s.board.blocked_throwable(pos, radius, height);
        }
        if let Some(floor) = self.bounds()
            && (pos.x - radius < floor.x
                || pos.x + radius > floor.right()
                || pos.y - radius < floor.y
                || pos.y + radius > floor.bottom())
        {
            return Some(IVec2::ZERO);
        }
        self.obstacles()
            .iter()
            .any(|obstacle| {
                let clear_height = obstacle
                    .height
                    .min(crate::editor::board::HIGH_WALL_THROW_CLEAR);
                if height >= clear_height {
                    return false;
                }
                let rect = obstacle.rect;
                let nearest = pos.clamp(vec2(rect.x, rect.y), vec2(rect.right(), rect.bottom()));
                pos.distance_squared(nearest) < radius * radius
            })
            .then_some(IVec2::ZERO)
    }

    pub fn clamp_to_floor(self, point: Vec2, margin: f32) -> Vec2 {
        let Some(floor) = self.bounds() else {
            return point;
        };
        point.clamp(
            vec2(floor.x + margin, floor.y + margin),
            vec2(floor.right() - margin, floor.bottom() - margin),
        )
    }

    pub fn move_body(self, pos: Vec2, delta: Vec2, radius: f32, height: f32) -> Vec2 {
        let target = self.clamp_to_floor(pos + delta, radius);
        let mut result = pos;
        // Fast charges and tuned recoil can cover more than a whole obstacle in a tick.
        let steps = ((target - pos).abs().max_element() / 6.).ceil().max(1.) as usize;
        let step = (target - pos) / steps as f32;
        for _ in 0..steps {
            let previous_step=result;
            let mut moved_x = false;
            let mut moved_y = false;
            if step.x.abs() > 1e-6 {
                let horizontal = result + Vec2::X * step.x;
                if !self.blocked(horizontal, radius, height) {
                    result.x = horizontal.x;
                    moved_x = true;
                }
            }
            if step.y.abs() > 1e-6 {
                let vertical = result + Vec2::Y * step.y;
                if !self.blocked(vertical, radius, height) {
                    result.y = vertical.y;
                    moved_y = true;
                }
            }
            // Smooth corner-slip when grazing an obstacle corner or doorframe.
            if !moved_x && step.x.abs() > 1e-4 && !moved_y {
                if let Some(slid) = try_corner_slide(
                    result,
                    Vec2::X * step.x,
                    Vec2::Y,
                    |p| self.blocked(p, radius, height) || self.clamp_to_floor(p, radius) != p,
                ) {
                    result = slid;
                }
            } else if !moved_y && step.y.abs() > 1e-4 && !moved_x {
                if let Some(slid) = try_corner_slide(
                    result,
                    Vec2::Y * step.y,
                    Vec2::X,
                    |p| self.blocked(p, radius, height) || self.clamp_to_floor(p, radius) != p,
                ) {
                    result = slid;
                }
            }
            if let Self::Skirmish(s)=self && s.board.deck_count>0 && s.board.water(previous_step)
                && !s.board.on_cruise(previous_step) && s.board.on_cruise(result) {return previous_step;}
        }
        result
    }
}

pub(crate) fn try_corner_slide(
    pos: Vec2,
    blocked_step: Vec2,
    perp: Vec2,
    blocked: impl Fn(Vec2) -> bool,
) -> Option<Vec2> {
    const MAX_SLIP: i32 = 13;
    let mag = blocked_step.length();
    if mag < 1e-4 {
        return None;
    }
    let probe = |sign: f32| -> Option<f32> {
        for i in 1..=MAX_SLIP {
            let d = i as f32;
            let shifted = pos + perp * (sign * d);
            if blocked(shifted) {
                return None;
            }
            if !blocked(shifted + blocked_step) {
                return Some(d);
            }
        }
        None
    };
    let (pos_d, neg_d) = (probe(1.0), probe(-1.0));
    let (sign, dist) = match (pos_d, neg_d) {
        (Some(p), None) => (1.0, p),
        (None, Some(n)) => (-1.0, n),
        (Some(p), Some(n)) if (p - n).abs() >= 1.0 => {
            if p < n {
                (1.0, p)
            } else {
                (-1.0, n)
            }
        }
        _ => return None,
    };
    let nudge = mag.min(dist);
    let candidate = pos + perp * (sign * nudge);
    (!blocked(candidate)).then_some(candidate)
}

#[derive(Clone, Copy)]
pub struct Obstacle {
    pub rect: Rect,
    pub height: f32,
}

const OBSTACLES: [Obstacle; 4] = [
    Obstacle {
        rect: Rect::new(99.0, 97.0, 20.0, 15.0),
        height: 32.0,
    },
    Obstacle {
        rect: Rect::new(361.0, 97.0, 20.0, 15.0),
        height: 32.0,
    },
    Obstacle {
        rect: Rect::new(141.0, 159.0, 28.0, 12.0),
        height: 7.0,
    },
    Obstacle {
        rect: Rect::new(310.0, 159.0, 28.0, 12.0),
        height: 7.0,
    },
];

pub const SPAWN_POINTS: [Vec2; 10] = [
    Vec2::new(64.0, 82.0),
    Vec2::new(416.0, 82.0),
    Vec2::new(240.0, 82.0),
    Vec2::new(68.0, 202.0),
    Vec2::new(412.0, 202.0),
    Vec2::new(151.0, 80.0),
    Vec2::new(328.0, 80.0),
    Vec2::new(52.0, 143.0),
    Vec2::new(428.0, 143.0),
    Vec2::new(240.0, 141.0),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_knockback_stops_at_near_face_and_keeps_tangential_motion() {
        let start = vec2(73., 102.);
        let end = Map::Combat.move_body(start, vec2(65., 8.), PLAYER_RADIUS, 0.);
        assert!(end.x < OBSTACLES[0].rect.x && end.y > start.y + 7.9);
        assert!(!Map::Combat.blocked(end, PLAYER_RADIUS, 0.));
        let above = Map::Combat.move_body(start, Vec2::X * 65., PLAYER_RADIUS, 34.);
        assert!(above.distance(start + Vec2::X * 65.) < 0.001);
    }

    #[test]
    fn training_camera_follows_and_maps_mouse_positions_in_world_space() {
        let player = vec2(240.0, TRAINING_LINE_Y);
        let view = MapView::follow(Map::Training, player);
        let pointer = view.screen_at(player) + vec2(90.0, -25.0);
        assert_eq!(
            view.pointer_target(Map::Training, pointer),
            Some(player + vec2(90.0, -25.0))
        );
        assert!(view.visible().contains(vec2(240.0, 51.0)));
        let entry_view = MapView::follow(Map::Training, Map::Training.entry()).visible();
        assert!(entry_view.contains(vec2(240.0, TRAINING_LINE_Y)));
        assert!(entry_view.contains(vec2(240.0, TRAINING_BENCH_Y + 13.0)));
        assert!(
            view.pointer_target(Map::Training, vec2(240.0, 13.0))
                .is_some()
        );
        assert!(
            view.pointer_target(Map::Training, vec2(240.0, -1.0))
                .is_none()
        );

        let floor = TRAINING_FLOOR;
        let corner = MapView::follow(Map::Training, vec2(floor.right(), floor.bottom()));
        assert_eq!(corner.visible().right(), floor.right() + 6.0);
        assert_eq!(corner.visible().bottom(), floor.bottom() + 6.0);
        assert_eq!(MapView::follow(Map::Combat, player).offset, Vec2::ZERO);
    }
}
