//! Dynamic collision geometry. Kept separate from the serialized terrain and its cell ids.
use super::board::Board;
use crate::sim_math::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Deck {
    // Exact transmitted transform; using bits keeps Board comparable.
    pose: [u32; 3],
    ramp: [u32; 2],
}
pub const CABINS: [Rect; 3] = [
    Rect::new(-35., -15., 58., 30.),
    Rect::new(52., -34., 18., 20.),
    Rect::new(-76., 15., 18., 19.),
];
pub const OUTLINE: [(f32, f32); 10] = [
    (-115., -31.),
    (-96., -57.),
    (72., -57.),
    (101., -41.),
    (119., -16.),
    (119., 16.),
    (101., 41.),
    (72., 57.),
    (-96., 57.),
    (-115., 31.),
];
impl Deck {
    pub fn new(p: Vec2, angle: f32, gang: Option<Vec2>) -> Self {
        Self {
            pose: [p.x.to_bits(), p.y.to_bits(), angle.to_bits()],
            ramp: gang.unwrap_or(Vec2::ZERO).to_array().map(f32::to_bits),
        }
    }
    pub fn pos(self) -> Vec2 {
        vec2(f32::from_bits(self.pose[0]), f32::from_bits(self.pose[1]))
    }
    pub fn axis(self) -> Vec2 {
        Vec2::from_angle(f32::from_bits(self.pose[2]))
    }
    pub fn local(self, p: Vec2) -> Vec2 {
        let v = p - self.pos();
        let f = self.axis();
        vec2(f.dot(v), f.perp_dot(v))
    }
    pub fn world(self, p: Vec2) -> Vec2 {
        self.pos() + self.axis().rotate(p)
    }
    pub fn holds(self, p: Vec2) -> bool {
        if self.pos().distance_squared(p) > 122. * 122. {
            return false;
        }
        let v = self.local(p);
        let mut prev = vec2(-115., 31.);
        for (x, y) in OUTLINE {
            let q = vec2(x, y);
            if (q - prev).perp_dot(v - prev) < 0. {
                return false;
            }
            prev = q;
        }
        true
    }
    pub fn walkway(self, p: Vec2) -> bool {
        if self.ramp[0] == 0 {
            return false;
        }
        let a = Vec2::from_array(self.ramp.map(f32::from_bits));
        let v = self.pos() - a;
        let t = (p - a).dot(v) / v.length_squared();
        (0.0..=1.0).contains(&t) && p.distance_squared(a + t * v) < 31. * 31.
    }
    pub fn solid(self, p: Vec2, r: f32) -> bool {
        if self.pos().distance_squared(p) > (88. + r).powi(2) {
            return false;
        }
        let q = self.local(p);
        CABINS.iter().any(|a| {
            (q - a.point())
                .clamp(Vec2::ZERO, a.size())
                .distance_squared(q - a.point())
                <= r * r
        })
    }
    fn hit(self, p: Vec2, dir: Vec2) -> Option<f32> {
        let d = self.pos() - p;
        if d.dot(dir) < -90. || d.perp_dot(dir).abs() > 90. {
            return None;
        }
        let q = self.local(p);
        let f = self.axis();
        let dir = vec2(dir.dot(f), f.perp_dot(dir));
        CABINS
            .iter()
            .filter_map(|&a| Board::ray_rect_hit(q, dir, a))
            .min_by(f32::total_cmp)
    }
}
impl Board {
    pub(crate) fn cruises(&self) -> &[Deck] {
        &self.decks[..self.deck_count as usize]
    }
    pub fn on_cruise(&self, p: Vec2) -> bool {
        self.cruises().iter().any(|d| d.holds(p) || d.walkway(p))
    }
    pub(crate) fn deck_block(&self, p: Vec2, r: f32) -> bool {
        self.cruises().iter().any(|d| d.solid(p, r))
    }
    pub(crate) fn deck_ray(&self, p: Vec2, dir: Vec2) -> f32 {
        self.cruises()
            .iter()
            .filter_map(|d| d.hit(p, dir))
            .fold(f32::INFINITY, f32::min)
    }
}
