//! Dynamic collision geometry. Kept separate from the serialized terrain and its cell ids.
use super::board::Board;
use crate::sim_math::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Deck {
    // Exact transmitted transform; using bits keeps Board comparable.
    pose: [u32; 3],
    pub cargo: bool,
    ramp: [u32; 2],
}
pub const CABINS: [Rect; 3] = [
    Rect::new(-42.7, -21., 70.76, 42.),
    Rect::new(63.44, -47.6, 21.96, 28.),
    Rect::new(-92.72, 21., 21.96, 26.6),
];
pub const CARGO: [Rect; 5] = [
    Rect::new(-112., -44., 42., 24.),
    Rect::new(-85., 10., 44., 26.),
    Rect::new(-27., -29., 48., 23.),
    Rect::new(34., 9., 47., 23.),
    Rect::new(66., -43., 39., 22.),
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
const BARGE: [(f32, f32); 10] = [
    (-112., -44.),
    (-103., -57.),
    (95., -57.),
    (109., -48.),
    (113., -34.),
    (113., 34.),
    (109., 48.),
    (95., 57.),
    (-103., 57.),
    (-112., 44.),
];
impl Deck {
    pub fn hull(self) -> &'static [(f32, f32); 10] {
        if self.cargo { &BARGE } else { &OUTLINE }
    }
    // Apply to waterborne people only. Covers both the bow and a newly extended ramp.
    pub fn part_water(self, mut p: Vec2) -> Vec2 {
        if self.holds(p) {
            let dir = (p - self.pos()).try_normalize().unwrap_or(self.axis());
            while self.holds(p) {
                p += dir * 2.;
            }
        }
        if self.walkway(p) {
            let a = Vec2::from_array(self.ramp.map(f32::from_bits));
            let side = (self.pos() - a).normalize().perp();
            let offset = (p - a).dot(side);
            p += side * ((if offset < 0. { -32. } else { 32. }) - offset);
        }
        p
    }

    pub fn new(p: Vec2, angle: f32, gang: Option<Vec2>, cargo: bool) -> Self {
        Self {
            cargo,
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
        if self.pos().distance_squared(p) > 150. * 150. {
            return false;
        }
        let v = self.local(p) / vec2(1.22, 1.40);
        let mut prev = Vec2::from(self.hull()[9]);
        for &(x, y) in self.hull() {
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
    pub fn covers(self) -> &'static [Rect] {
        if self.cargo { &CARGO } else { &CABINS }
    }
    pub fn solid(self, p: Vec2, r: f32) -> bool {
        if self.pos().distance_squared(p) > (126. + r).powi(2) {
            return false;
        }
        let q = self.local(p);
        self.covers().iter().any(|a| {
            (q - a.point())
                .clamp(Vec2::ZERO, a.size())
                .distance_squared(q - a.point())
                <= r * r
        })
    }
    fn hit(self, p: Vec2, dir: Vec2) -> Option<f32> {
        let d = self.pos() - p;
        if d.dot(dir) < -126. || d.perp_dot(dir).abs() > 126. {
            return None;
        }
        let q = self.local(p);
        let f = self.axis();
        let dir = vec2(dir.dot(f), f.perp_dot(dir));
        self.covers()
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
