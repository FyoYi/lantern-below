//! Bespoke pixel-art skydiving & parachute canopy renderer backed by dedicated
//! 5-hero sprite sheets (`canopies.png`, `divers_canopy.png`, `divers_freefall.png`).
use super::*;
use crate::hero::HeroSkin;

const CANOPY_SHEET_BYTES: &[u8] = include_bytes!("../../../assets/airlift/canopies.png");
const HANG_SHEET_BYTES: &[u8] = include_bytes!("../../../assets/airlift/divers_canopy.png");
const FALL_SHEET_BYTES: &[u8] = include_bytes!("../../../assets/airlift/divers_freefall.png");

const CANOPY_W: f32 = 72.0;
const CANOPY_H: f32 = 44.0;
const HANG_W: f32 = 44.0;
const HANG_H: f32 = 44.0;
const FALL_W: f32 = 48.0;
const FALL_H: f32 = 40.0;

struct AirliftSheets {
    canopies: Texture2D,
    hanging: Texture2D,
    freefall: Texture2D,
}

fn load_nearest(bytes: &[u8]) -> Texture2D {
    let tex = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
    tex.set_filter(FilterMode::Nearest);
    tex
}

fn with_sheets<R>(f: impl FnOnce(&AirliftSheets) -> R) -> R {
    thread_local! {
        static SHEETS: AirliftSheets = AirliftSheets {
            canopies: load_nearest(CANOPY_SHEET_BYTES),
            hanging: load_nearest(HANG_SHEET_BYTES),
            freefall: load_nearest(FALL_SHEET_BYTES),
        };
    }
    SHEETS.with(f)
}

pub(super) fn drift(a: &Jumper, size: f32) -> Vec2 {
    let p = a.pos();
    let mut v = Vec2::from_array(a.velocity);
    // A held outward input can leave airspeed nonzero at a map limit.
    let rim = 4.5 * crate::editor::board::TILE;
    for i in 0..2 {
        if (p[i] <= rim && v[i] < 0.) || (p[i] >= size - rim && v[i] > 0.) {
            v[i] = 0.;
        }
    }
    v
}

pub(super) fn heading(v: Vec2) -> Option<u16> {
    (v.length_squared() >= 1.)
        .then(|| ((v.to_angle().to_degrees() + 90.).round() as i32).rem_euclid(360) as u16)
}

// Purely visual. Late viewers who did not see the jump start with a full
// canopy. Use the flight clock so pausing or skipping draws preserves timing.
pub(super) fn inflation(last: &mut Option<(u8, f32)>, a: &Jumper) -> f32 {
    match a.phase {
        Phase::Cabin => *last = None,
        Phase::Freefall => *last = Some((a.slot, a.elapsed)),
        Phase::Canopy => {
            if let Some((slot, start)) = *last
                && slot == a.slot
                && a.elapsed >= start
            {
                return ((a.elapsed - start) / 0.42).clamp(0.0, 1.0);
            }
            return 1.;
        }
    }
    0.
}

const INK: u32 = 0x141020;

/// Render-rate interpolated visual state so canopy tilt, ribbons, and sprite
/// frame phases stay silky smooth at any monitor refresh rate.
#[derive(Default)]
pub(crate) struct VisualState {
    initialized: bool,
    heading: f32,
    bank: f32,
    vel: Vec2,
    facing_left: bool,
    anim_phase: f32,
}

impl VisualState {
    pub(super) fn reset(&mut self) {
        self.initialized = false;
        self.bank = 0.0;
        self.vel = Vec2::ZERO;
        self.anim_phase = 0.0;
    }

    fn update(&mut self, a: &Jumper, raw_vel: Vec2, dt: f32) {
        if !self.initialized {
            self.initialized = true;
            self.heading = a.heading;
            self.bank = a.bank;
            self.vel = raw_vel;
            self.facing_left = Vec2::from_angle(a.heading).x < 0.0;
            return;
        }
        let k = 1.0 - (-16.0 * dt).exp();
        let err = ((a.heading - self.heading + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU))
            - std::f32::consts::PI;
        self.heading += err * k;
        self.bank += (a.bank - self.bank) * (1.0 - (-14.0 * dt).exp());
        self.vel += (raw_vel - self.vel) * k;

        let dir = Vec2::from_angle(self.heading + self.bank * 0.42);
        if dir.x < -0.22 {
            self.facing_left = true;
        } else if dir.x > 0.22 {
            self.facing_left = false;
        }
    }
}

#[derive(Clone, Copy)]
enum ParticleStyle {
    LaceMote,
    StarSparkle,
    BlossomPetal,
    LanternEmber,
}

#[derive(Clone, Copy)]
struct SkinFx {
    cord: u32,
    ribbon_l: u32,
    ribbon_r: u32,
    particle_a: u32,
    particle_b: u32,
    glow: u32,
    particles: ParticleStyle,
    /// Left & right raised-handle offsets from `HANG_W/2, HANG_H/2`.
    hand_l: (f32, f32),
    hand_r: (f32, f32),
    /// Canopy underside half-span & vertical anchor offset from `CANOPY_H/2`.
    canopy_span: f32,
    canopy_under_y: f32,
}

fn fx_for(skin: HeroSkin) -> SkinFx {
    match skin {
        HeroSkin::Default => SkinFx {
            cord: 0xe6efff,
            ribbon_l: 0x5c85ed,
            ribbon_r: 0x8db4ff,
            particle_a: 0xf0f6ff,
            particle_b: 0x8bb8ff,
            glow: 0x9ec4ff,
            particles: ParticleStyle::LaceMote,
            hand_l: (-10.3, -3.3),
            hand_r: (15.0, -3.0),
            canopy_span: 24.0,
            canopy_under_y: 6.0,
        },
        HeroSkin::GeminiBig => SkinFx {
            cord: 0xc2f6ff,
            ribbon_l: 0x45ebff,
            ribbon_r: 0xff62c8,
            particle_a: 0x6ef7ff,
            particle_b: 0xff7ad9,
            glow: 0x82f5ff,
            particles: ParticleStyle::StarSparkle,
            hand_l: (-8.3, -3.7),
            hand_r: (15.3, -3.7),
            canopy_span: 28.0,
            canopy_under_y: 8.0,
        },
        HeroSkin::GeminiSmall => SkinFx {
            cord: 0xffe8b5,
            ribbon_l: 0xff6b9d,
            ribbon_r: 0xffd15c,
            particle_a: 0xffe27a,
            particle_b: 0xff7ba8,
            glow: 0xffa6c2,
            particles: ParticleStyle::StarSparkle,
            hand_l: (-9.8, -2.5),
            hand_r: (12.5, -0.5),
            canopy_span: 28.0,
            canopy_under_y: 7.0,
        },
        HeroSkin::GptAstra => SkinFx {
            cord: 0xe0fce8,
            ribbon_l: 0x6cdba9,
            ribbon_r: 0xfff2a6,
            particle_a: 0xc4fce0,
            particle_b: 0xfff6c4,
            glow: 0x9bf5cb,
            particles: ParticleStyle::BlossomPetal,
            hand_l: (-8.8, -3.5),
            hand_r: (12.5, -0.5),
            canopy_span: 25.0,
            canopy_under_y: 7.0,
        },
        HeroSkin::MiniMax => SkinFx {
            cord: 0xffdba3,
            ribbon_l: 0xe6394c,
            ribbon_r: 0xffbd4d,
            particle_a: 0xffd066,
            particle_b: 0xff5c6c,
            glow: 0xff8a7a,
            particles: ParticleStyle::LanternEmber,
            hand_l: (-9.5, -2.5),
            hand_r: (12.5, -0.5),
            canopy_span: 17.5,
            canopy_under_y: 3.0,
        },
    }
}

fn stroke(a: Vec2, b: Vec2, w: f32, ink: u32) {
    line(a, b, w, col(ink));
}

fn rotate_around(pt: Vec2, pivot: Vec2, angle: f32) -> Vec2 {
    let d = pt - pivot;
    let (s, c) = angle.sin_cos();
    pivot + vec2(d.x * c - d.y * s, d.x * s + d.y * c)
}

/// Draw a silky 9-segment flowing ribbon streaming along `trail_dir` with smooth taper.
fn draw_ribbon(anchor: Vec2, trail_dir: Vec2, len: f32, t: f32, phase: f32, color: u32) {
    let dir = trail_dir.normalize_or_zero();
    if dir.length_squared() < 0.01 {
        return;
    }
    let perp = dir.perp();
    let mut prev = anchor;
    const SEGS: usize = 9;
    for seg in 1..=SEGS {
        let u = seg as f32 / SEGS as f32;
        let wave = (t * 11.5 - u * 4.8 + phase).sin() * (1.3 + u * 3.8);
        let next = anchor + dir * (len * u) + perp * wave;
        let w = (2.2 - u * 1.35).max(0.75);
        let alpha = (1.0 - u * 0.58).clamp(0.32, 1.0);
        line(prev, next, w + 1.1, with_alpha(col(INK), alpha * 0.80));
        line(prev, next, w, with_alpha(col(color), alpha));
        prev = next;
    }
}

fn draw_sky_particles(
    origin: Vec2,
    trail_dir: Vec2,
    t: f32,
    fx: SkinFx,
    count: usize,
    spread_w: f32,
) {
    let dir = if trail_dir.length_squared() > 0.01 {
        trail_dir.normalize()
    } else {
        -Vec2::Y
    };
    let perp = dir.perp();
    for i in 0..count {
        let fi = i as f32;
        let life = (t * (1.25 + (i % 3) as f32 * 0.20) + fi * 0.37).fract();
        let dist = 8.0 + life * 34.0;
        let lateral = ((fi * 2.31 + t * 2.0).sin()) * (spread_w * (0.35 + life * 0.65));
        let p = origin + dir * dist + perp * lateral;
        let alpha = ((1.0 - life) * (life * 5.0).min(1.0) * 0.88).clamp(0.0, 1.0);
        let hex = if i % 2 == 0 {
            fx.particle_a
        } else {
            fx.particle_b
        };
        let c = with_alpha(col(hex), alpha);
        match fx.particles {
            ParticleStyle::StarSparkle => {
                draw_rectangle(p.x - 2.0, p.y, 5.0, 1.0, c);
                draw_rectangle(p.x, p.y - 2.0, 1.0, 5.0, c);
                draw_rectangle(p.x, p.y, 1.0, 1.0, with_alpha(WHITE, alpha));
            }
            ParticleStyle::BlossomPetal => {
                let rot_flip = ((t * 5.0 + fi) as i32) % 2 == 0;
                let (w, h) = if rot_flip { (3.0, 2.0) } else { (2.0, 3.0) };
                draw_rectangle(p.x, p.y, w, h, c);
                draw_rectangle(p.x, p.y, 1.0, 1.0, with_alpha(WHITE, alpha * 0.8));
            }
            ParticleStyle::LanternEmber => {
                draw_rectangle(
                    p.x - 1.0,
                    p.y - 1.0,
                    3.0,
                    3.0,
                    with_alpha(col(hex), alpha * 0.35),
                );
                draw_rectangle(p.x, p.y, 2.0, 2.0, c);
            }
            ParticleStyle::LaceMote => {
                draw_rectangle(p.x, p.y - 1.0, 1.0, 3.0, c);
                draw_rectangle(p.x - 1.0, p.y, 3.0, 1.0, c);
            }
        }
    }
}

/// Elastic back-out curve for juicy parachute canopy bloom on deployment!
fn bloom_ease(u: f32) -> f32 {
    let t = u.clamp(0.0, 1.0);
    if t >= 1.0 {
        return 1.0;
    }
    let c1 = 1.65;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn fall(
    sheets: &AirliftSheets,
    vis: &mut VisualState,
    skin: HeroSkin,
    p: Vec2,
    t: f32,
    dt: f32,
    fx: SkinFx,
) {
    let flight_angle = vis.heading + vis.bank * 0.42;
    let f = Vec2::from_angle(flight_angle);
    let trail = -f;
    let wing = f.perp();
    let speed = vis.vel.length();
    let speed_norm = (speed / 310.0).clamp(0.0, 1.0);
    let flaring = speed < 70.0;

    // 1. Sky particles & twin wind ribbons streaming from her shoulders
    draw_sky_particles(p, trail, t, fx, 8, 12.0);
    let rlen = 13.0 + speed_norm * 16.0;
    draw_ribbon(p + wing * 6.5 - f * 2.0, trail, rlen, t, 0.0, fx.ribbon_l);
    draw_ribbon(p - wing * 6.5 - f * 2.0, trail, rlen, t, 2.2, fx.ribbon_r);

    // 2. Monotonic 4-frame overhead skydiving hair & limb wind wave
    let fps = if flaring { 6.5 } else { 8.5 + speed_norm * 5.0 };
    vis.anim_phase = (vis.anim_phase + dt * fps).rem_euclid(4.0);
    let col_idx = (vis.anim_phase as usize % 4) as f32;
    let row_idx = skin.index() as f32;

    // 3. Dedicated belly-down skydiving chibi sprite (faces right natively, flips smoothly left/right
    //    with hysteresis so her adorable face is never upside-down, and tilts naturally into dive & bank!)
    let facing_left = vis.facing_left;
    let h_sign = if facing_left { -1.0 } else { 1.0 };
    let dive_pitch = (f.y * 0.34 * h_sign + h_sign * speed_norm * 0.14).clamp(-0.42, 0.42);
    let rot = if flaring {
        vis.bank * 0.14
    } else {
        (dive_pitch + vis.bank * 0.22).clamp(-0.56, 0.56)
    };
    let roll_sq = 1.0 - vis.bank.abs() * 0.16;
    let (sx, sy) = if flaring {
        (1.04 * roll_sq, 0.96)
    } else {
        ((1.0 + speed_norm * 0.06) * roll_sq, 1.0 - speed_norm * 0.04)
    };
    let dest = vec2(FALL_W * sx, FALL_H * sy);
    let bob = vec2(0.0, (t * 7.5).sin() * 1.1);
    let center = p + bob;

    draw_texture_ex(
        &sheets.freefall,
        center.x - dest.x * 0.5,
        center.y - dest.y * 0.5,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(col_idx * FALL_W, row_idx * FALL_H, FALL_W, FALL_H)),
            dest_size: Some(dest),
            flip_x: facing_left,
            rotation: rot,
            pivot: Some(center),
            ..Default::default()
        },
    );

    // 4. Slipstream air-cone ahead when diving fast, or braking air-cushion when holding S
    if flaring {
        let pulse = (t * 8.5).sin() * 1.4;
        draw_ellipse_lines(
            center.x,
            center.y,
            15.0 + pulse,
            15.0 + pulse,
            0.0,
            1.2,
            with_alpha(WHITE, 0.32),
        );
    } else if speed_norm > 0.50 {
        let nose = center + f * 17.0;
        let a = with_alpha(col(fx.glow), (speed_norm - 0.45) * 0.95);
        line(nose + wing * 10.0 - f * 5.0, nose + f * 3.0, 1.3, a);
        line(nose - wing * 10.0 - f * 5.0, nose + f * 3.0, 1.3, a);
    }
}

fn canopy(
    sheets: &AirliftSheets,
    vis: &mut VisualState,
    skin: HeroSkin,
    foot: Vec2,
    t: f32,
    dt: f32,
    fx: SkinFx,
    spread: f32,
) {
    let roll = vis.bank;
    let v = vis.vel;
    let bank = (roll * 0.85 + (v.x / 240.0) * 0.30).clamp(-1.15, 1.15);
    let lift = (v.y / 184.0).clamp(-1.0, 1.0);
    let speed = v.length();
    let flaring = speed < 42.0;

    // 1. Juicy elastic deployment bloom (snatch stretch -> overshoot bloom -> full canopy)
    let bloom = if spread >= 0.999 {
        1.0
    } else {
        bloom_ease(((spread - 0.14) / 0.86).clamp(0.0, 1.0))
    };
    let can_sx = (0.16 + 0.84 * bloom).max(0.16);
    let can_sy = if spread < 0.25 {
        1.22 - spread * 0.88
    } else if flaring {
        0.92
    } else {
        1.0 + (bloom - 1.0).max(0.0) * 0.45
    };
    let flare_drop = if flaring { 3.2 } else { 0.0 };

    // 2. Smooth pendulum sway of chibi hanging below the curved canopy
    let sway_sin = (t * 2.5).sin();
    let bob_sin = (t * 3.3).sin();
    let swing_x = -bank * 6.0 + sway_sin * 1.1;
    let hero_center = foot + vec2(swing_x, -11.0 + bob_sin * 0.85);
    let hero_rot = (-bank * 0.20 + sway_sin * 0.035).clamp(-0.32, 0.32);

    let can_center = foot
        + vec2(
            bank * 7.5,
            -44.0 - 5.0 * spread.min(1.0) + lift * 2.0 + flare_drop + bob_sin * 0.9,
        );
    let can_rot = (bank * 0.25).clamp(-0.34, 0.34);

    // 3. Opening air-burst ring during canopy pop
    if spread > 0.06 && spread < 0.96 {
        let r = 10.0 + spread * 28.0;
        draw_ellipse_lines(
            can_center.x,
            can_center.y + 4.0,
            r,
            r * 0.42,
            can_rot,
            1.5,
            with_alpha(col(fx.glow), (1.0 - spread) * 0.90),
        );
    }

    // 4. Trailing wingtip ribbons & character sky particles
    let trail = if speed > 10.0 {
        -v.normalize()
    } else {
        vec2(-bank * 0.25, 1.0).normalize()
    };
    if spread > 0.45 {
        let tip_x = (fx.canopy_span + 3.0) * can_sx;
        let tip_y = (fx.canopy_under_y + 3.0) * can_sy;
        let left_tip = rotate_around(can_center + vec2(-tip_x, tip_y), can_center, can_rot);
        let right_tip = rotate_around(can_center + vec2(tip_x, tip_y), can_center, can_rot);
        let rlen = 13.0 + (speed / 184.0).min(1.0) * 11.0;
        draw_ribbon(left_tip, trail, rlen, t, 0.4, fx.ribbon_l);
        draw_ribbon(right_tip, trail, rlen, t, 2.7, fx.ribbon_r);
        draw_sky_particles(can_center + Vec2::Y * 8.0, trail, t, fx, 6, 26.0);
    }

    // 5. Taut suspension risers connecting EXACT raised golden handles up into canopy underside!
    let lh_local = hero_center
        + vec2(
            fx.hand_l.0,
            fx.hand_l.1 + if flaring { 1.8 } else { (-roll).max(0.0) * 1.8 },
        );
    let rh_local = hero_center
        + vec2(
            fx.hand_r.0,
            fx.hand_r.1 + if flaring { 1.8 } else { roll.max(0.0) * 1.8 },
        );
    let lh = rotate_around(lh_local, hero_center, hero_rot);
    let rh = rotate_around(rh_local, hero_center, hero_rot);

    for (hand, fracs) in [
        (lh, [-1.0f32, -0.68, -0.36, -0.14]),
        (rh, [0.14f32, 0.36, 0.68, 1.0]),
    ] {
        for fr in fracs {
            let ox = fr * fx.canopy_span;
            let arch_y = fx.canopy_under_y + fr * fr * 3.0;
            let top_pt = rotate_around(
                can_center + vec2(ox * can_sx, arch_y * can_sy),
                can_center,
                can_rot,
            );
            stroke(hand, top_pt, 1.5, INK);
            stroke(hand, top_pt, 0.72, fx.cord);
        }
    }

    // 6. Monotonic 4-frame hanging chibi & pillowy canopy sprites!
    let fps = if flaring { 4.8 } else { 6.2 + (speed / 184.0).min(1.0) * 3.8 };
    vis.anim_phase = (vis.anim_phase + dt * fps).rem_euclid(4.0);
    let col_idx = (vis.anim_phase as usize % 4) as f32;
    let row_idx = skin.index() as f32;

    // Draw dedicated hands-up hanging chibi sprite
    draw_texture_ex(
        &sheets.hanging,
        hero_center.x - HANG_W * 0.5,
        hero_center.y - HANG_H * 0.5,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(col_idx * HANG_W, row_idx * HANG_H, HANG_W, HANG_H)),
            dest_size: Some(vec2(HANG_W, HANG_H)),
            rotation: hero_rot,
            pivot: Some(hero_center),
            ..Default::default()
        },
    );

    // Draw dedicated pillowy bespoke canopy sprite overhead
    let can_dest = vec2(CANOPY_W * can_sx, CANOPY_H * can_sy);
    draw_texture_ex(
        &sheets.canopies,
        can_center.x - can_dest.x * 0.5,
        can_center.y - can_dest.y * 0.5,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(
                col_idx * CANOPY_W,
                row_idx * CANOPY_H,
                CANOPY_W,
                CANOPY_H,
            )),
            dest_size: Some(can_dest),
            rotation: can_rot,
            pivot: Some(can_center),
            ..Default::default()
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn pilot(
    vis: &mut VisualState,
    a: &Jumper,
    p: Vec2,
    t: f32,
    dt: f32,
    v: Vec2,
    skin: HeroSkin,
    spread: f32,
) {
    vis.update(a, v, dt);
    let fx = fx_for(skin);
    let shade = p + vec2(6.0, 8.0) * (a.altitude / 48.0).min(1.0);
    draw_ellipse(
        shade.x,
        shade.y,
        10.0,
        4.5,
        0.0,
        Color::new(0.03, 0.09, 0.14, 0.40),
    );
    let foot = p - Vec2::Y * (a.altitude * 0.7).min(14.0);
    with_sheets(|sheets| {
        if a.phase == Phase::Freefall {
            fall(sheets, vis, skin, foot - Vec2::Y * 8.0, t, dt, fx);
        } else {
            canopy(sheets, vis, skin, foot, t, dt, fx, spread);
        }
    });
    if a.guide.is_none() {
        let nose = Vec2::from_angle(vis.heading);
        let nose_tip = p + nose * 26.0;
        stroke(p + nose * 19.0, nose_tip, 2.6, INK);
        stroke(p + nose * 20.0, nose_tip, 1.2, 0x8bf9df);
    }
    if vis.vel.length_squared() >= 16.0 * 16.0 && a.guide.is_none() {
        let f = vis.vel.normalize();
        let tip = p + f * 22.0 + Vec2::Y * 15.0;
        for (w, c) in [(4.0, INK), (2.0, 0xffcb66)] {
            for s in [-1.0, 1.0] {
                stroke(tip, tip - f * 5.0 + f.perp() * s * 4.0, w, c);
            }
        }
    }
}

#[test]
fn airlift_drift_stops_at_edges_and_wraps_bearing() {
    let mut j = Jumper {
        slot: 0,
        phase: Phase::Freefall,
        xy: [144., 144.],
        velocity: [-165., -165.],
        altitude: 300.,
        elapsed: 3.,
        guide: None,
        heading: 0.,
        bank: 0.,
    };
    let mut last = None;
    assert_eq!(inflation(&mut last, &j), 0.);
    j.phase = Phase::Canopy;
    j.elapsed += 0.21;
    assert!((inflation(&mut last, &j) - 0.5).abs() < 0.001);
    j.elapsed += 0.22;
    assert_eq!(inflation(&mut last, &j), 1.);
    j.phase = Phase::Cabin;
    assert_eq!(inflation(&mut last, &j), 0.);
    j.phase = Phase::Canopy;
    assert_eq!(inflation(&mut last, &j), 1.);
    let size = 384. * 32.;
    assert_eq!(heading(drift(&j, size)), None);
    j.velocity = [165., -165.];
    assert_eq!(heading(drift(&j, size)), Some(90));
    j.xy = [size - 144.; 2];
    j.velocity = [12., 210.];
    assert_eq!(heading(drift(&j, size)), None);
    for i in 0..360 {
        let f = Vec2::from_angle((i as f32 - 90.).to_radians());
        assert_eq!(heading(f * 314.), Some(i));
    }
    assert_eq!(heading(vec2(-0.01, -314.)), Some(0));
    assert_eq!(heading(Vec2::ZERO), None);
}
