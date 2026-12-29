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
pub const CABINS: [Rect; 6] = [
    Rect::new(-42.7, -21., 70.76, 42.),
    Rect::new(63.44, -47.6, 21.96, 28.),
    Rect::new(-92.72, 21., 21.96, 26.6),
    Rect::new(110., -31., 44., 62.),
    Rect::new(-160., -43., 46., 28.),
    Rect::new(-160., 15., 46., 28.),
];
pub const CARGO: [Rect; 7] = [
    Rect::new(-112., -44., 42., 24.),
    Rect::new(-85., 10., 44., 26.),
    Rect::new(-27., -29., 48., 23.),
    Rect::new(34., 9., 47., 23.),
    Rect::new(66., -43., 39., 22.),
    Rect::new(-172., -32., 42., 64.),
    Rect::new(128., -22., 24., 44.),
];
// World pixels. Bow is +X. Both convex rings have flat amidships
// sections at ±80 where the same gangway meets either broadside.
pub const HULL_RADIUS: f32 = 235.;
const COVER_RADIUS: f32 = 176.;
const OUTLINE: [(f32, f32); 18] = [
    (-213., -36.),
    (-199., -60.),
    (-175., -73.),
    (-136., -80.),
    (90., -80.),
    (139., -70.),
    (176., -54.),
    (209., -30.),
    (234., -5.),
    (234., 5.),
    (209., 30.),
    (176., 54.),
    (139., 70.),
    (90., 80.),
    (-136., 80.),
    (-175., 73.),
    (-199., 60.),
    (-213., 36.),
];
const FREIGHT: [(f32, f32); 16] = [
    (-198., -49.),
    (-185., -69.),
    (-155., -80.),
    (101., -80.),
    (153., -69.),
    (188., -50.),
    (215., -23.),
    (226., -6.),
    (226., 6.),
    (215., 23.),
    (188., 50.),
    (153., 69.),
    (101., 80.),
    (-155., 80.),
    (-185., 69.),
    (-198., 49.),
];
impl Deck {
    pub fn hull(self) -> &'static [(f32, f32)] {
        if self.cargo { &FREIGHT } else { &OUTLINE }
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
        if self.pos().distance_squared(p) > HULL_RADIUS * HULL_RADIUS {
            return false;
        }
        let v = self.local(p);
        let mut prev = Vec2::from(*self.hull().last().unwrap());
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
        if self.pos().distance_squared(p) > (COVER_RADIUS + r).powi(2) {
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
        if d.dot(dir) < -COVER_RADIUS || d.perp_dot(dir).abs() > COVER_RADIUS {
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

// Sample the real radius, with narrow skirting spaces at the bow excluded.
// Both side gates must reach fore and aft along *each* broadside without
// crossing a deckhouse. The wall and shot tests use these same transforms.
#[test]
fn landscapes_promenades() {
    use crate::editor::board::RADIUS;
    for cargo in [false, true] {
        for k in 0..16 {
            let d = Deck::new(
                vec2(5200., 3600.),
                k as f32 * std::f32::consts::PI / 8.,
                None,
                cargo,
            );
            let open = |x, y| {
                let p = d.world(vec2(x, y));
                d.holds(p) && !d.solid(p, RADIUS)
            };
            for side in [-1., 1.] {
                for x in -161..=155 {
                    assert!(open(x as f32, side * 55.), "blocked {cargo} {k} {side} {x}");
                }
                for y in 55..=76 {
                    assert!(open(0., side * y as f32));
                }
            }
            for x in if cargo {
                [-121., -34., 115.]
            } else {
                [-103., 44., 97.]
            } {
                for y in -55..=55 {
                    assert!(open(x, y as f32), "blocked crossing at {x},{y}");
                }
            }
            for r in d.covers() {
                let p = d.world(r.center());
                for v in [d.axis(), d.axis().perp()] {
                    let origin = p - v * 75.;
                    let t = d.hit(origin, v).unwrap();
                    assert!(t >= 0. && t < 75.);
                    assert!(d.solid(origin + v * (t + 0.1), 0.01));
                }
            }
        }
    }
}
