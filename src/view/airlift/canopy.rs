//! Bespoke pixel-art skydiving & parachute canopy renderer backed by dedicated
//! 6-frame 5-hero sprite sheets (`canopies.png`, `divers_canopy.png`, `divers_freefall.png`)
//! with multi-stage exit/deploy choreography and 2nd-order spring pendulum physics.
use super::*;
use crate::hero::HeroSkin;

const CANOPY_SHEET_BYTES: &[u8] = include_bytes!("../../../assets/airlift/canopies.png");
const HANG_SHEET_BYTES: &[u8] = include_bytes!("../../../assets/airlift/divers_canopy.png");
const FALL_SHEET_BYTES: &[u8] = include_bytes!("../../../assets/airlift/divers_freefall.png");

const FRAMES: usize = 6;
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

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Elastic back-out curve for juicy parachute canopy bloom on deployment.
fn bloom_ease(u: f32) -> f32 {
    let t = u.clamp(0.0, 1.0);
    if t >= 1.0 {
        return 1.0;
    }
    let c1 = 1.85;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Render-rate interpolated visual + 2nd-order spring pendulum state so exit
/// rolls, steep dives, opening snatch shock, banking swings, and flare landings
/// feel silky smooth and deeply physical at any monitor refresh rate.
#[derive(Default)]
pub(crate) struct VisualState {
    initialized: bool,
    last_slot: u8,
    prev_phase: Option<Phase>,
    prev_alt: f32,
    heading: f32,
    bank: f32,
    vel: Vec2,
    accel: Vec2,
    sink_rate: f32,
    dive_blend: f32,
    flare_blend: f32,
    facing_left: bool,
    anim_phase: f32,
    deploy_age: f32,
    shock_fired: bool,
    // 2nd-order spring pendulum under canopy
    pend_x: f32,
    pend_vx: f32,
    pend_y: f32,
    pend_vy: f32,
    pend_pitch: f32,
    pend_vpitch: f32,
    // Kinetic camera lead/recoil offset (screen px)
    cam_offset: Vec2,
    cam_kick_y: f32,
    cam_kick_vy: f32,
}

impl VisualState {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn camera_offset(&self) -> Vec2 {
        self.cam_offset + Vec2::Y * self.cam_kick_y
    }

    pub(super) fn dive_blend(&self) -> f32 {
        self.dive_blend
    }

    pub(super) fn flare_blend(&self) -> f32 {
        self.flare_blend
    }

    pub(super) fn update(&mut self, a: &Jumper, raw_vel: Vec2, dt: f32) {
        let dt = dt.clamp(0.001, 0.045);
        if !self.initialized || self.last_slot != a.slot {
            self.reset();
            self.initialized = true;
            self.last_slot = a.slot;
            self.prev_phase = Some(a.phase);
            self.prev_alt = a.altitude;
            self.heading = a.heading;
            self.bank = a.bank;
            self.vel = raw_vel;
            self.sink_rate = if a.phase == Phase::Canopy { 18.0 } else { 66.0 };
            self.facing_left = Vec2::from_angle(a.heading).x < 0.0;
            self.deploy_age = if a.phase == Phase::Canopy { 2.0 } else { 0.0 };
            self.shock_fired = a.phase == Phase::Canopy;
            return;
        }

        // Detect phase transitions for multi-stage choreography.
        if self.prev_phase == Some(Phase::Freefall) && a.phase == Phase::Canopy {
            self.deploy_age = 0.0;
            self.shock_fired = false;
            // Brief pilot-chute tug before main canopy catches air.
            self.pend_vy -= 22.0;
        } else if a.phase == Phase::Freefall {
            self.deploy_age = 0.0;
            self.shock_fired = false;
        }
        self.prev_phase = Some(a.phase);

        // Estimate actual vertical sink rate (works identically in solo, online, and spectator).
        let alt_drop = (self.prev_alt - a.altitude).max(0.0);
        if alt_drop > 0.0001 {
            let inst_sink = (alt_drop / dt).clamp(4.0, 220.0);
            let sk = 1.0 - (-10.0 * dt).exp();
            self.sink_rate += (inst_sink - self.sink_rate) * sk;
        }
        self.prev_alt = a.altitude;

        // Smooth heading, bank, velocity, and horizontal acceleration.
        let prev_vel = self.vel;
        let k = 1.0 - (-16.0 * dt).exp();
        let err = ((a.heading - self.heading + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU))
            - std::f32::consts::PI;
        self.heading += err * k;
        self.bank += (a.bank - self.bank) * (1.0 - (-14.0 * dt).exp());
        self.vel += (raw_vel - self.vel) * k;

        let inst_accel = ((self.vel - prev_vel) / dt).clamp_length_max(1200.0);
        self.accel += (inst_accel - self.accel) * (1.0 - (-9.0 * dt).exp());

        // Determine facing with hysteresis so she never flickers flying straight up/down.
        let dir = if self.vel.length_squared() > 14.0 * 14.0 {
            self.vel.normalize()
        } else {
            Vec2::from_angle(self.heading + self.bank * 0.42)
        };
        if dir.x < -0.18 {
            self.facing_left = true;
        } else if dir.x > 0.18 {
            self.facing_left = false;
        }

        // Smoothly infer Dive (Shift) and Flare/Brake (S or pre-touchdown) intensity.
        let speed = self.vel.length();
        let (target_dive, target_flare) = if a.phase == Phase::Freefall {
            let dive = smoothstep(88.0, 125.0, self.sink_rate);
            let flare = if dive > 0.25 {
                0.0
            } else {
                smoothstep(95.0, 42.0, speed)
            };
            (dive, flare)
        } else {
            let dive = smoothstep(23.0, 31.5, self.sink_rate);
            let brake_flare = if dive > 0.25 {
                0.0
            } else {
                smoothstep(52.0, 22.0, speed)
            };
            let landing_flare = smoothstep(16.0, 2.5, a.altitude);
            (dive, brake_flare.max(landing_flare))
        };
        let state_k = 1.0 - (-9.5 * dt).exp();
        self.dive_blend += (target_dive - self.dive_blend) * state_k;
        self.flare_blend += (target_flare - self.flare_blend) * state_k;

        // Multi-stage canopy opening shock impulse right when canopy catches air (~0.17s).
        if a.phase == Phase::Canopy {
            self.deploy_age = (self.deploy_age + dt).min(3.0);
            if !self.shock_fired && self.deploy_age >= 0.17 {
                self.shock_fired = true;
                self.pend_vy -= 108.0;
                let dir_sign = if self.facing_left { 1.0 } else { -1.0 };
                self.pend_vx += dir_sign * 34.0 - self.bank * 28.0;
                self.pend_vpitch += 52.0;
                self.cam_kick_vy += 76.0;
            }
        }

        // Sub-stepped 2nd-order damped spring pendulum for natural inertia & rebound.
        let lateral_drive =
            -self.bank * 9.5 - (self.accel.x / 460.0).clamp(-1.3, 1.3) * 5.2;
        let vertical_drive = self.flare_blend * 2.4 - self.dive_blend * 2.2;
        let pitch_drive = self.flare_blend * 5.5 - self.dive_blend * 4.5
            + (self.accel.y / 460.0).clamp(-1.0, 1.0) * 3.0;

        let sub = dt * 0.5;
        for _ in 0..2 {
            // Lateral pendulum (slightly underdamped -> crisp 1-cycle swing on release)
            let ax = (lateral_drive - self.pend_x) * 32.0 - self.pend_vx * 5.1;
            self.pend_vx += ax * sub;
            self.pend_x = (self.pend_x + self.pend_vx * sub).clamp(-16.0, 16.0);

            // Vertical riser elasticity (rebounds sharply on opening shock)
            let ay = (vertical_drive - self.pend_y) * 52.0 - self.pend_vy * 7.6;
            self.pend_vy += ay * sub;
            self.pend_y = (self.pend_y + self.pend_vy * sub).clamp(-14.0, 10.0);

            // Fore/aft flare & dive swing
            let ap = (pitch_drive - self.pend_pitch) * 34.0 - self.pend_vpitch * 6.0;
            self.pend_vpitch += ap * sub;
            self.pend_pitch = (self.pend_pitch + self.pend_vpitch * sub).clamp(-10.0, 12.0);

            // Camera opening-shock vertical spring
            let ack = (-self.cam_kick_y) * 44.0 - self.cam_kick_vy * 7.8;
            self.cam_kick_vy += ack * sub;
            self.cam_kick_y = (self.cam_kick_y + self.cam_kick_vy * sub).clamp(-10.0, 12.0);
        }

        // Subtle kinetic camera lead/lag (character shifts slightly off-center into high-speed moves).
        let target_cam = if a.phase == Phase::Freefall {
            let lead = (self.vel / 314.0) * 7.0;
            let bank_lag = Vec2::from_angle(self.heading).perp() * (-self.bank * 4.5);
            (lead + bank_lag).clamp_length_max(9.5)
        } else {
            let lead = (self.vel / 184.0) * 5.0;
            let bank_lag = vec2(-self.bank * 4.0, 0.0);
            (lead + bank_lag).clamp_length_max(7.0)
        };
        self.cam_offset += (target_cam - self.cam_offset) * (1.0 - (-5.5 * dt).exp());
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
    cord_back: u32,
    ribbon_l: u32,
    ribbon_r: u32,
    particle_a: u32,
    particle_b: u32,
    glow: u32,
    pilot_chute: u32,
    particles: ParticleStyle,
    /// Exact pixel-verified left & right raised-handle offsets from `(HANG_W/2, HANG_H/2)`.
    hand_l: (f32, f32),
    hand_r: (f32, f32),
    /// Canopy underside half-span & vertical anchor offset from `CANOPY_H/2`.
    canopy_span: f32,
    canopy_under_y: f32,
}

fn fx_for(skin: HeroSkin) -> SkinFx {
    match skin {
        HeroSkin::Default => SkinFx {
            cord: 0xeaf2ff,
            cord_back: 0x8ea9d8,
            ribbon_l: 0x5c85ed,
            ribbon_r: 0x99bfff,
            particle_a: 0xf4f8ff,
            particle_b: 0x8bb8ff,
            glow: 0x9ec4ff,
            pilot_chute: 0x628df2,
            particles: ParticleStyle::LaceMote,
            hand_l: (-10.3, -3.3),
            hand_r: (15.0, -3.5),
            canopy_span: 24.5,
            canopy_under_y: 6.0,
        },
        HeroSkin::GeminiBig => SkinFx {
            cord: 0xc8f7ff,
            cord_back: 0x7a96d6,
            ribbon_l: 0x45ebff,
            ribbon_r: 0xff62c8,
            particle_a: 0x6ef7ff,
            particle_b: 0xff7ad9,
            glow: 0x82f5ff,
            pilot_chute: 0x78c8ff,
            particles: ParticleStyle::StarSparkle,
            hand_l: (-8.5, -3.5),
            hand_r: (15.5, -3.5),
            canopy_span: 28.0,
            canopy_under_y: 8.0,
        },
        HeroSkin::GeminiSmall => SkinFx {
            cord: 0xffe8b5,
            cord_back: 0xa68978,
            ribbon_l: 0xff6b9d,
            ribbon_r: 0xffd15c,
            particle_a: 0xffe27a,
            particle_b: 0xff7ba8,
            glow: 0xffa6c2,
            pilot_chute: 0xe04f8a,
            particles: ParticleStyle::StarSparkle,
            hand_l: (-9.8, -2.5),
            hand_r: (12.8, -2.5),
            canopy_span: 28.0,
            canopy_under_y: 7.0,
        },
        HeroSkin::GptAstra => SkinFx {
            cord: 0xe6fded,
            cord_back: 0x84b59c,
            ribbon_l: 0x6cdba9,
            ribbon_r: 0xfff2a6,
            particle_a: 0xc4fce0,
            particle_b: 0xfff6c4,
            glow: 0x9bf5cb,
            pilot_chute: 0x7ce3b4,
            particles: ParticleStyle::BlossomPetal,
            hand_l: (-9.0, -3.5),
            hand_r: (15.2, -3.2),
            canopy_span: 25.0,
            canopy_under_y: 7.0,
        },
        HeroSkin::MiniMax => SkinFx {
            cord: 0xffdba3,
            cord_back: 0xa86f60,
            ribbon_l: 0xe6394c,
            ribbon_r: 0xffbd4d,
            particle_a: 0xffd066,
            particle_b: 0xff5c6c,
            glow: 0xff8a7a,
            pilot_chute: 0xe84848,
            particles: ParticleStyle::LanternEmber,
            hand_l: (-9.5, -2.5),
            hand_r: (14.5, -2.5),
            canopy_span: 18.0,
            canopy_under_y: 3.5,
        },
    }
}

fn rotate_around(pt: Vec2, pivot: Vec2, angle: f32) -> Vec2 {
    let d = pt - pivot;
    let (s, c) = angle.sin_cos();
    pivot + vec2(d.x * c - d.y * s, d.x * s + d.y * c)
}

/// Draw a silky 9-segment flowing ribbon streaming along `trail_dir` with smooth taper & wave.
fn draw_ribbon(
    anchor: Vec2,
    trail_dir: Vec2,
    len: f32,
    t: f32,
    phase: f32,
    color: u32,
    wave_amp: f32,
    freq: f32,
    alpha_mult: f32,
) {
    let dir = trail_dir.normalize_or_zero();
    if dir.length_squared() < 0.01 || len < 2.0 {
        return;
    }
    let perp = dir.perp();
    let mut prev = anchor;
    const SEGS: usize = 9;
    for seg in 1..=SEGS {
        let u = seg as f32 / SEGS as f32;
        let wave = (t * freq - u * 5.2 + phase).sin() * (0.9 + u * wave_amp);
        let next = anchor + dir * (len * u) + perp * wave;
        let w = (2.25 - u * 1.4).max(0.7);
        let alpha = ((1.0 - u * 0.62) * alpha_mult).clamp(0.0, 1.0);
        line(prev, next, w + 1.05, with_alpha(col(INK), alpha * 0.78));
        line(prev, next, w, with_alpha(col(color), alpha));
        prev = next;
    }
}

fn draw_particle_glyph(p: Vec2, t: f32, fi: f32, fx: SkinFx, hex: u32, alpha: f32) {
    let c = with_alpha(col(hex), alpha);
    match fx.particles {
        ParticleStyle::StarSparkle => {
            draw_rectangle(p.x - 2.0, p.y, 5.0, 1.0, c);
            draw_rectangle(p.x, p.y - 2.0, 1.0, 5.0, c);
            draw_rectangle(p.x, p.y, 1.0, 1.0, with_alpha(WHITE, alpha));
        }
        ParticleStyle::BlossomPetal => {
            let rot_flip = ((t * 5.5 + fi) as i32) % 2 == 0;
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

fn draw_sky_particles(
    origin: Vec2,
    trail_dir: Vec2,
    t: f32,
    fx: SkinFx,
    count: usize,
    spread_w: f32,
    speed_scale: f32,
) {
    let dir = if trail_dir.length_squared() > 0.01 {
        trail_dir.normalize()
    } else {
        -Vec2::Y
    };
    let perp = dir.perp();
    for i in 0..count {
        let fi = i as f32;
        let rate = (1.15 + (i % 3) as f32 * 0.22) * speed_scale;
        let life = (t * rate + fi * 0.37).fract();
        let dist = 7.0 + life * (28.0 + speed_scale * 14.0);
        let lateral = ((fi * 2.31 + t * 2.4).sin()) * (spread_w * (0.32 + life * 0.68));
        let p = origin + dir * dist + perp * lateral;
        let alpha = ((1.0 - life) * (life * 5.0).min(1.0) * 0.88).clamp(0.0, 1.0);
        let hex = if i % 2 == 0 {
            fx.particle_a
        } else {
            fx.particle_b
        };
        draw_particle_glyph(p, t, fi, fx, hex, alpha);
    }
}

/// Radial celebratory burst when canopy pops open or hero snaps out of exit roll!
fn draw_radial_burst(center: Vec2, u: f32, t: f32, fx: SkinFx, count: usize, max_r: f32) {
    if !(0.01..0.99).contains(&u) {
        return;
    }
    let ease = 1.0 - (1.0 - u).powi(3);
    let alpha = ((1.0 - u) * 1.15).clamp(0.0, 1.0);
    for i in 0..count {
        let fi = i as f32;
        let ang = fi * std::f32::consts::TAU / count as f32 + (i % 2) as f32 * 0.14;
        let r = 6.0 + ease * max_r * (0.78 + (i % 3) as f32 * 0.14);
        let pos = center + vec2(ang.cos() * r, ang.sin() * r * 0.62);
        let hex = if i % 2 == 0 {
            fx.particle_a
        } else {
            fx.particle_b
        };
        draw_particle_glyph(pos, t, fi, fx, hex, alpha);
    }
}

/// Draw a gently curved quadratic-Bezier suspension cord (straightens when taut).
fn draw_cord(a: Vec2, b: Vec2, bow: Vec2, w: f32, color: Color, ink_alpha: f32) {
    if bow.length_squared() < 0.08 {
        line(a, b, w + 0.8, with_alpha(col(INK), ink_alpha));
        line(a, b, w, color);
        return;
    }
    let mid = (a + b) * 0.5 + bow;
    let p1 = a * 0.5625 + mid * 0.375 + b * 0.0625;
    let p2 = a * 0.25 + mid * 0.50 + b * 0.25;
    let p3 = a * 0.0625 + mid * 0.375 + b * 0.5625;
    let pts = [a, p1, p2, p3, b];
    for seg in pts.windows(2) {
        line(seg[0], seg[1], w + 0.8, with_alpha(col(INK), ink_alpha));
    }
    for seg in pts.windows(2) {
        line(seg[0], seg[1], w, color);
    }
}

fn fall(
    sheets: &AirliftSheets,
    vis: &mut VisualState,
    a: &Jumper,
    skin: HeroSkin,
    p: Vec2,
    t: f32,
    dt: f32,
    fx: SkinFx,
) {
    let flight_angle = vis.heading + vis.bank * 0.48;
    let f = if vis.vel.length_squared() > 16.0 * 16.0 {
        vis.vel.normalize()
    } else {
        Vec2::from_angle(flight_angle)
    };
    let trail = -f;
    let wing = f.perp();
    let speed = vis.vel.length();
    let speed_norm = (speed / 314.0).clamp(0.0, 1.0);
    let dive = vis.dive_blend;
    let flare = vis.flare_blend;

    // 1. Aircraft ramp exit choreography (0.00 -> 0.62s): scale up, energetic dive-roll spin, snap open!
    let exit_u = (a.elapsed / 0.62).clamp(0.0, 1.0);
    let exiting = exit_u < 0.999;
    let facing_left = vis.facing_left;
    let h_sign = if facing_left { -1.0 } else { 1.0 };

    let (exit_scale, exit_spin, exit_offset) = if exiting {
        let launch_scale = 0.54 + 0.46 * smoothstep(0.0, 0.58, exit_u);
        let snap_overshoot = if exit_u > 0.52 {
            1.0 + ((exit_u - 0.52) / 0.48 * std::f32::consts::PI).sin() * 0.09
        } else {
            1.0
        };
        let spin_t = smoothstep(0.06, 0.54, exit_u);
        let spin = (1.0 - spin_t) * std::f32::consts::TAU * 0.85 * h_sign;
        let leap_arc = (1.0 - smoothstep(0.0, 0.52, exit_u)) * -12.0;
        (launch_scale * snap_overshoot, spin, vec2(0.0, leap_arc))
    } else {
        (1.0, 0.0, Vec2::ZERO)
    };

    // Cabin exit wind puffs + snap-open sparkle ring
    if exiting {
        if exit_u < 0.48 {
            let puff_u = exit_u / 0.48;
            for i in 0..3 {
                let fi = i as f32;
                let po = p + trail * (8.0 + puff_u * (16.0 + fi * 9.0)) + wing * ((fi - 1.0) * 6.5);
                let pr = (5.0 + puff_u * 8.0) * (1.0 - fi * 0.14);
                draw_circle(
                    po.x,
                    po.y,
                    pr,
                    Color::new(0.92, 0.97, 1.0, (1.0 - puff_u) * 0.28),
                );
            }
        }
        if exit_u > 0.42 {
            let ring_u = ((exit_u - 0.42) / 0.52).clamp(0.0, 1.0);
            draw_ellipse_lines(
                p.x,
                p.y,
                10.0 + ring_u * 22.0,
                7.0 + ring_u * 16.0,
                0.0,
                1.3,
                with_alpha(col(fx.glow), (1.0 - ring_u) * 0.65),
            );
            draw_radial_burst(p, ring_u, t, fx, 8, 22.0);
        }
    }

    // 2. Sky particles & asymmetric twin wingtip ribbons (outer wing shines brighter in a bank!)
    let energy = (speed_norm * 0.65 + dive * 0.65).clamp(0.15, 1.35);
    let p_count = if dive > 0.45 { 11 } else if flare > 0.45 { 5 } else { 8 };
    draw_sky_particles(p + exit_offset, trail, t, fx, p_count, 11.0 + flare * 5.0, energy);

    let rlen_base = (12.0 + speed_norm * 14.0 + dive * 12.0 - flare * 5.0).max(7.0);
    let l_boost = 1.0 + vis.bank.max(0.0) * 0.35;
    let r_boost = 1.0 + (-vis.bank).max(0.0) * 0.35;
    let r_freq = 10.5 + energy * 7.5;
    let r_amp = 2.6 + dive * 1.4 + flare * 1.2;
    draw_ribbon(
        p + exit_offset + wing * 6.5 - f * 2.5,
        trail,
        rlen_base * l_boost,
        t,
        0.0,
        fx.ribbon_l,
        r_amp,
        r_freq,
        (0.82 + vis.bank.max(0.0) * 0.18).min(1.0),
    );
    draw_ribbon(
        p + exit_offset - wing * 6.5 - f * 2.5,
        trail,
        rlen_base * r_boost,
        t,
        2.3,
        fx.ribbon_r,
        r_amp,
        r_freq,
        (0.82 + (-vis.bank).max(0.0) * 0.18).min(1.0),
    );

    // 3. Monotonic 6-frame freefall wind-whip & leg flutter animation
    let fps = 6.5 + speed_norm * 4.5 + dive * 5.5 - flare * 1.8;
    vis.anim_phase = (vis.anim_phase + dt * fps.max(5.0)).rem_euclid(FRAMES as f32);
    let col_idx = (vis.anim_phase as usize % FRAMES) as f32;
    let row_idx = skin.index() as f32;

    // 4. Expressive 360° body orientation (keeps cute face readable while visibly pitching N/S/E/W + bank + dive!)
    let local_pitch = f.y.atan2(f.x.abs()); // -pi/2 (north) .. +pi/2 (south)
    let track_rot = local_pitch * 0.54 * h_sign;
    let base_rot = (track_rot + vis.bank * 0.25 + dive * 0.16 * h_sign) * (1.0 - flare * 0.55)
        + vis.bank * 0.16 * flare;
    let rot = base_rot.clamp(-0.92, 0.92) + exit_spin;

    // Distinct posture squash-stretch: sleek tucked Dive vs wide flat Air-Brake vs 3D Barrel-Bank!
    let roll_sq = 1.0 - vis.bank.abs() * 0.18;
    let sx = (1.0 + speed_norm * 0.05 + dive * 0.13 + flare * 0.08) * roll_sq * exit_scale;
    let sy = (1.0 - speed_norm * 0.03 - dive * 0.12 + flare * 0.07) * exit_scale;
    let dest = vec2(FALL_W * sx, FALL_H * sy);

    let rumble = if dive > 0.35 {
        vec2(
            (t * 43.0).sin() * 0.55 * dive,
            (t * 51.0).cos() * 0.55 * dive,
        )
    } else {
        Vec2::ZERO
    };
    let bob = vec2(0.0, (t * (6.8 + dive * 3.0)).sin() * (1.1 - dive * 0.4));
    let center = p + exit_offset + bob + rumble;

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

    // 5. Aerodynamic visual feedback:
    //    - Air-brake (S): twin expanding upward air-cushion vortex rings
    //    - Steep dive (Shift): crisp double Mach shock-cone + shoulder vapor
    //    - High-speed cruise (W): clean slipstream V-cone ahead
    if flare > 0.30 && !exiting {
        for k in 0..2 {
            let phase = (t * 2.2 + k as f32 * 0.5).fract();
            let rad = 11.0 + phase * 11.0;
            let a_ring = (1.0 - phase) * flare * 0.42;
            draw_ellipse_lines(
                center.x,
                center.y + 2.0,
                rad,
                rad * 0.68,
                vis.bank * 0.18,
                1.25,
                with_alpha(WHITE, a_ring),
            );
        }
    }
    let cone_strength = ((speed_norm - 0.42) * 0.85 + dive * 0.95).clamp(0.0, 1.0);
    if cone_strength > 0.08 && !exiting {
        let nose = center + f * (15.5 + dive * 2.5);
        let spread = 11.0 - dive * 2.5;
        let outer_c = with_alpha(col(fx.glow), cone_strength * 0.85);
        line(nose + wing * spread - f * 6.0, nose + f * 3.5, 1.4, outer_c);
        line(nose - wing * spread - f * 6.0, nose + f * 3.5, 1.4, outer_c);
        if dive > 0.25 {
            // Secondary crisp white Mach cone when holding Shift to nose-dive!
            let inner_c = with_alpha(WHITE, dive * 0.72);
            let nose2 = nose + f * 4.5;
            line(nose2 + wing * (spread * 0.68) - f * 5.0, nose2 + f * 3.0, 1.1, inner_c);
            line(nose2 - wing * (spread * 0.68) - f * 5.0, nose2 + f * 3.0, 1.1, inner_c);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn canopy(
    sheets: &AirliftSheets,
    vis: &mut VisualState,
    a: &Jumper,
    skin: HeroSkin,
    foot: Vec2,
    t: f32,
    dt: f32,
    fx: SkinFx,
    spread: f32,
) {
    let roll = vis.bank;
    let v = vis.vel;
    let speed = v.length();
    let speed_norm = (speed / 184.0).clamp(0.0, 1.0);
    let dive = vis.dive_blend;
    let flare = vis.flare_blend;

    // Effective multi-stage deployment clock (falls back to `spread` if late-viewer joined in Canopy).
    let deploy_age = if spread >= 0.999 && vis.deploy_age >= 1.0 {
        2.0
    } else {
        vis.deploy_age
    };

    // --- STAGE 1 (0.00 -> 0.17s): Pilot Chute Launch & Bridle Shoot-Out ---
    if deploy_age < 0.17 {
        let u = (deploy_age / 0.17).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - u).powi(2);
        let hero_pos = foot + vec2(0.0, -10.0 + vis.pend_y * 0.3);
        let bag_pos = hero_pos + vec2(roll * 4.0, -10.0 - ease * 34.0);

        // Ejection air-puffs at backpack
        for k in 0..3 {
            let pf = hero_pos + vec2((k as f32 - 1.0) * 4.0, -4.0 - ease * (8.0 + k as f32 * 5.0));
            draw_circle(
                pf.x,
                pf.y,
                3.5 + ease * 3.0,
                Color::new(0.95, 0.98, 1.0, (1.0 - u) * 0.42),
            );
        }

        // Taut white bridle shooting upward to pilot chute
        draw_cord(
            hero_pos + vec2(0.0, -4.0),
            bag_pos,
            vec2((t * 28.0).sin() * 1.4, 0.0),
            1.1,
            col(fx.cord),
            0.82,
        );

        // Compact packed canopy bag + mini pilot chute puff at top
        draw_ellipse(bag_pos.x, bag_pos.y + 4.0, 4.5, 7.5 * (0.5 + 0.5 * ease), 0.0, col(INK));
        draw_ellipse(bag_pos.x, bag_pos.y + 4.0, 3.2, 6.2 * (0.5 + 0.5 * ease), 0.0, col(fx.cord));
        draw_ellipse(bag_pos.x, bag_pos.y - 5.0, 7.5 * ease + 2.0, 4.2 * ease + 1.5, 0.0, col(INK));
        draw_ellipse(
            bag_pos.x,
            bag_pos.y - 5.0,
            6.2 * ease + 1.4,
            3.1 * ease + 1.0,
            0.0,
            col(fx.pilot_chute),
        );

        // Smooth transition from freefall posture into raised-hands hanging posture!
        let row_idx = skin.index() as f32;
        if u < 0.62 {
            let f_col = (vis.anim_phase as usize % FRAMES) as f32;
            let h_sign = if vis.facing_left { -1.0 } else { 1.0 };
            let pull_up = (1.0 - u / 0.62) * 0.35 * h_sign;
            draw_texture_ex(
                &sheets.freefall,
                hero_pos.x - FALL_W * 0.5,
                hero_pos.y - FALL_H * 0.5,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(f_col * FALL_W, row_idx * FALL_H, FALL_W, FALL_H)),
                    dest_size: Some(vec2(FALL_W * (1.0 - u * 0.08), FALL_H * (1.0 + u * 0.08))),
                    flip_x: vis.facing_left,
                    rotation: pull_up,
                    pivot: Some(hero_pos),
                    ..Default::default()
                },
            );
        } else {
            let h_col = (vis.anim_phase as usize % FRAMES) as f32;
            draw_texture_ex(
                &sheets.hanging,
                hero_pos.x - HANG_W * 0.5,
                hero_pos.y - HANG_H * 0.5,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(h_col * HANG_W, row_idx * HANG_H, HANG_W, HANG_H)),
                    dest_size: Some(vec2(HANG_W * 0.94, HANG_H * 1.06)),
                    rotation: -roll * 0.14,
                    pivot: Some(hero_pos),
                    ..Default::default()
                },
            );
        }
        return;
    }

    // --- STAGE 2 (0.17 -> 0.58s) & STAGE 3 (Steady Glide / Bank / Flare / Dive) ---
    let bloom_u = ((deploy_age - 0.17) / 0.38).clamp(0.0, 1.0);
    let bloom = bloom_ease(bloom_u);
    let opening = bloom_u < 0.999;

    let bank = (roll * 0.92 + (v.x / 230.0) * 0.28).clamp(-1.2, 1.2);
    let lift = (v.y / 184.0).clamp(-1.0, 1.0);

    // Aerodynamic canopy morphing: elastic pop on open, wide/flat on S-flare, tight/tall on Shift-dive!
    let base_sx = 1.0 + flare * 0.08 - dive * 0.06;
    let base_sy = 1.0 - flare * 0.11 + dive * 0.07;
    let can_sx = ((0.16 + 0.84 * bloom) * base_sx).max(0.16);
    let can_sy = if opening {
        let snatch_stretch = (1.0 - smoothstep(0.0, 0.35, bloom_u)) * 0.36;
        let pop_squash = (bloom - 1.0).max(0.0) * 0.42;
        ((1.0 + snatch_stretch - pop_squash) * base_sy).max(0.55)
    } else {
        base_sy
    };

    // Real 2nd-order spring pendulum motion beneath the canopy!
    let gentle_sway = (t * 2.2).sin() * (1.2 - dive * 0.5);
    let gentle_bob = (t * 3.1).sin() * 0.85;
    let swing_x = vis.pend_x + gentle_sway;
    let hero_center = foot
        + vec2(
            swing_x,
            -11.0 + vis.pend_y * 0.72 + vis.pend_pitch * 0.22 + gentle_bob,
        );
    // Pilot leans naturally along the pendulum line connecting her to the canopy!
    let hero_rot = (swing_x * 0.024 - bank * 0.07 + gentle_sway * 0.02).clamp(-0.36, 0.36);

    let flare_drop = flare * 3.4;
    let dive_rise = dive * 2.5;
    let can_center = foot
        + vec2(
            bank * 8.2 - vis.pend_x * 0.18,
            -44.5 - 5.0 * bloom.min(1.05) + lift * 2.2 + flare_drop - dive_rise
                + vis.pend_y * 0.22
                + gentle_bob * 0.9,
        );
    let can_rot = (bank * 0.28 + vis.pend_x * 0.008).clamp(-0.38, 0.38);

    // Opening shockwave ring + celebratory character-themed particle burst!
    if deploy_age < 0.72 {
        let pop_u = ((deploy_age - 0.17) / 0.55).clamp(0.0, 1.0);
        let r = 10.0 + pop_u * 32.0;
        draw_ellipse_lines(
            can_center.x,
            can_center.y + 4.0,
            r,
            r * 0.42,
            can_rot,
            1.6,
            with_alpha(col(fx.glow), (1.0 - pop_u) * 0.92),
        );
        draw_radial_burst(can_center + Vec2::Y * 4.0, pop_u, t, fx, 12, 30.0);
    }

    // Trailing wingtip ribbons & ambient particles:
    // During Shift-dive, strong vertical airflow pulls ribbons & particles almost straight UP!
    let trail = if dive > 0.25 {
        let horiz = if speed > 10.0 { -v.normalize() } else { Vec2::ZERO };
        (horiz * (1.0 - dive * 0.65) + vec2(-bank * 0.18, -1.0) * (0.45 + dive * 0.85))
            .normalize_or_zero()
    } else if speed > 10.0 {
        (-v.normalize() * 0.85 + vec2(0.0, 0.25)).normalize_or_zero()
    } else {
        vec2(-bank * 0.22, 1.0).normalize()
    };

    if bloom_u > 0.30 {
        let tip_x = (fx.canopy_span + 3.0) * can_sx;
        let tip_y = (fx.canopy_under_y + 2.5) * can_sy;
        let left_tip = rotate_around(can_center + vec2(-tip_x, tip_y), can_center, can_rot);
        let right_tip = rotate_around(can_center + vec2(tip_x, tip_y), can_center, can_rot);
        let rlen = (12.0 + speed_norm * 10.0 + dive * 9.0 - flare * 3.0).max(8.0);
        let r_freq = 9.0 + speed_norm * 4.0 + dive * 6.0;
        draw_ribbon(
            left_tip,
            trail,
            rlen * (1.0 + roll.max(0.0) * 0.25),
            t,
            0.4,
            fx.ribbon_l,
            3.0 + dive * 1.2,
            r_freq,
            0.92,
        );
        draw_ribbon(
            right_tip,
            trail,
            rlen * (1.0 + (-roll).max(0.0) * 0.25),
            t,
            2.7,
            fx.ribbon_r,
            3.0 + dive * 1.2,
            r_freq,
            0.92,
        );
        draw_sky_particles(
            can_center + Vec2::Y * 7.0,
            trail,
            t,
            fx,
            if dive > 0.45 { 8 } else { 6 },
            25.0,
            0.75 + speed_norm * 0.4 + dive * 0.55,
        );

        // Soft white air-flare wisps curling off wingtips when braking with S or flaring for landing!
        if flare > 0.30 {
            for (tip, side) in [(left_tip, -1.0f32), (right_tip, 1.0f32)] {
                let wisp_u = (t * 2.8 + if side > 0.0 { 0.5 } else { 0.0 }).fract();
                let wp = tip + vec2(side * (2.0 + wisp_u * 8.0), -2.0 - wisp_u * 9.0);
                draw_circle(
                    wp.x,
                    wp.y,
                    2.5 + wisp_u * 3.2,
                    Color::new(0.95, 0.99, 1.0, (1.0 - wisp_u) * flare * 0.36),
                );
            }
        }
    }

    // Exact raised golden-toggle coordinates with ASYMMETRIC steering pull!
    // Pulling left (roll < 0) visibly lowers left toggle; pulling right lowers right; S-flare lowers both!
    let l_pull = (-roll).max(0.0) * 2.6 - roll.max(0.0) * 0.9 + flare * 2.8;
    let r_pull = roll.max(0.0) * 2.6 - (-roll).max(0.0) * 0.9 + flare * 2.8;
    let lh_local = hero_center + vec2(fx.hand_l.0, fx.hand_l.1 + l_pull);
    let rh_local = hero_center + vec2(fx.hand_r.0, fx.hand_r.1 + r_pull);
    let lh = rotate_around(lh_local, hero_center, hero_rot);
    let rh = rotate_around(rh_local, hero_center, hero_rot);

    // Subtle slack bow during opening or flaring, razor-taut when diving.
    let bow_mag = if opening {
        (1.0 - bloom_u) * 3.0
    } else {
        flare * 1.6 * (1.0 - dive)
    };

    // Layer A: Back-row suspension lines (drawn BEHIND hero for crisp 3D depth)
    for (hand, fracs) in [(lh, [-0.82f32, -0.26]), (rh, [0.26f32, 0.82])] {
        for fr in fracs {
            let ox = fr * fx.canopy_span;
            let arch_y = fx.canopy_under_y + fr * fr * 2.2 - 1.5;
            let top_pt = rotate_around(
                can_center + vec2(ox * can_sx, arch_y * can_sy),
                can_center,
                can_rot,
            );
            let bow = vec2(fr.signum() * bow_mag, bow_mag * 0.35);
            draw_cord(hand, top_pt, bow, 0.62, with_alpha(col(fx.cord_back), 0.82), 0.55);
        }
    }

    // Layer B: Monotonic 6-frame hanging chibi sprite (kicking feet + waving tail/hair + crisp face!)
    let fps = 5.4 + speed_norm * 3.2 + dive * 3.8 - flare * 1.1;
    vis.anim_phase = (vis.anim_phase + dt * fps.max(4.2)).rem_euclid(FRAMES as f32);
    let col_idx = (vis.anim_phase as usize % FRAMES) as f32;
    let row_idx = skin.index() as f32;

    // Subtle stretch during opening shock yank, slight leg-tuck during steep dive!
    let hero_sx = 1.0 - (vis.pend_vy / 340.0).clamp(-0.08, 0.10) + flare * 0.03;
    let hero_sy = 1.0 + (vis.pend_vy / 340.0).clamp(-0.08, 0.12) - dive * 0.04;
    let hero_dest = vec2(HANG_W * hero_sx, HANG_H * hero_sy);

    draw_texture_ex(
        &sheets.hanging,
        hero_center.x - hero_dest.x * 0.5,
        hero_center.y - hero_dest.y * 0.5,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(col_idx * HANG_W, row_idx * HANG_H, HANG_W, HANG_H)),
            dest_size: Some(hero_dest),
            rotation: hero_rot,
            pivot: Some(hero_center),
            ..Default::default()
        },
    );

    // Subtle overhead canopy cast shade across her shoulders when canopy is open.
    if bloom_u > 0.55 {
        draw_ellipse(
            hero_center.x,
            hero_center.y - 8.0,
            10.0,
            4.0,
            hero_rot,
            Color::new(0.05, 0.09, 0.18, (bloom_u - 0.55) * 0.24),
        );
    }

    // Layer C: Front-row taut control lines locked onto her golden toggles!
    for (hand, fracs) in [(lh, [-1.0f32, -0.52, -0.14]), (rh, [0.14f32, 0.52, 1.0])] {
        for fr in fracs {
            let ox = fr * fx.canopy_span;
            let arch_y = fx.canopy_under_y + fr * fr * 3.0;
            let top_pt = rotate_around(
                can_center + vec2(ox * can_sx, arch_y * can_sy),
                can_center,
                can_rot,
            );
            let bow = vec2(fr.signum() * bow_mag * 0.85, bow_mag * 0.25);
            draw_cord(hand, top_pt, bow, 0.78, col(fx.cord), 0.78);
        }
    }

    // Layer D: Bespoke 6-frame billowing canopy sprite overhead!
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

    // Subtle ground rotor-dust swirl right below her feet during final 14m landing approach!
    if a.altitude < 14.0 && a.altitude > 0.1 {
        let low_u = (1.0 - a.altitude / 14.0).clamp(0.0, 1.0);
        for k in 0..4 {
            let ang = t * 5.0 + k as f32 * std::f32::consts::FRAC_PI_2;
            let rad = 5.0 + low_u * 10.0;
            let dp = foot + vec2(ang.cos() * rad, 8.0 + ang.sin() * rad * 0.42);
            draw_circle(
                dp.x,
                dp.y,
                1.8 + low_u * 1.8,
                Color::new(0.88, 0.90, 0.86, low_u * 0.32),
            );
        }
    }
}

/// Sleek unified tactical flight compass arc around the jumper (replaces the old
/// clashing floating stick + overlapping feet chevron).
fn draw_tactical_compass(center: Vec2, vis: &VisualState) {
    let r = 27.0;
    let heading_ang = vis.heading;
    let nose = Vec2::from_angle(heading_ang);

    // Faint tactical heading arc (±24° around mouse heading)
    const ARC_SEGS: usize = 6;
    let half_arc = 0.42;
    for s in 0..ARC_SEGS {
        let u0 = -half_arc + (s as f32 / ARC_SEGS as f32) * (half_arc * 2.0);
        let u1 = -half_arc + ((s + 1) as f32 / ARC_SEGS as f32) * (half_arc * 2.0);
        let a0 = center + Vec2::from_angle(heading_ang + u0) * r;
        let a1 = center + Vec2::from_angle(heading_ang + u1) * r;
        let edge_fade = 1.0 - ((u0 + u1) * 0.5 / half_arc).abs();
        line(a0, a1, 1.1, with_alpha(col(0x8bf9df), 0.16 + edge_fade * 0.28));
    }

    // Crisp miniature teal nose pointer
    let tip = center + nose * (r + 4.5);
    let base_l = center + nose * (r - 0.5) + nose.perp() * 3.0;
    let base_r = center + nose * (r - 0.5) - nose.perp() * 3.0;
    draw_triangle(
        tip + nose * 1.0,
        base_l + nose.perp() * 0.9 - nose * 0.8,
        base_r - nose.perp() * 0.9 - nose * 0.8,
        with_alpha(col(INK), 0.85),
    );
    draw_triangle(tip, base_l, base_r, col(0x8bf9df));

    // When banking/carving causes actual velocity to curve away from mouse heading,
    // show a sleek gold velocity chevron sliding smoothly along the same ring!
    if vis.vel.length_squared() >= 22.0 * 22.0 {
        let vdir = vis.vel.normalize();
        let diff = ((vdir.to_angle() - heading_ang + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU))
            - std::f32::consts::PI;
        let show = smoothstep(0.08, 0.26, diff.abs());
        if show > 0.02 {
            let vtip = center + vdir * (r + 4.0);
            let vl = center + vdir * (r - 0.5) + vdir.perp() * 2.8;
            let vr = center + vdir * (r - 0.5) - vdir.perp() * 2.8;
            draw_triangle(vtip, vl, vr, with_alpha(col(0xffcb66), show * 0.92));
        }
    }
}

/// Miniature airborne teammate silhouette (replaces tiny 4px dots with real tiny chutes/divers!).
pub(super) fn mini_ally(
    a: &Jumper,
    screen_pos: Vec2,
    viewer_alt: f32,
    skin: HeroSkin,
    t: f32,
    accent: Color,
) {
    let rel_scale = (0.42 + ((a.altitude - viewer_alt) / 500.0) * 0.16).clamp(0.32, 0.62);
    let col_idx = ((t * 6.0 + a.slot as f32 * 1.7) as usize % FRAMES) as f32;
    let row_idx = skin.index() as f32;
    let fx = fx_for(skin);

    with_sheets(|sheets| {
        if a.phase == Phase::Canopy {
            let sway = (t * 2.6 + a.slot as f32).sin() * 1.8 * rel_scale;
            let hero_p = screen_pos + vec2(sway, 0.0);
            let can_p = screen_pos + vec2(a.bank * 4.0 * rel_scale, -24.0 * rel_scale);
            // Tiny risers
            for side in [-1.0f32, 1.0] {
                line(
                    hero_p + vec2(side * 4.0 * rel_scale, -2.0 * rel_scale),
                    can_p + vec2(side * 16.0 * rel_scale, 4.0 * rel_scale),
                    0.8,
                    with_alpha(col(fx.cord), 0.78),
                );
            }
            let h_dest = vec2(HANG_W * rel_scale, HANG_H * rel_scale);
            draw_texture_ex(
                &sheets.hanging,
                hero_p.x - h_dest.x * 0.5,
                hero_p.y - h_dest.y * 0.5,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(col_idx * HANG_W, row_idx * HANG_H, HANG_W, HANG_H)),
                    dest_size: Some(h_dest),
                    ..Default::default()
                },
            );
            let c_dest = vec2(CANOPY_W * rel_scale, CANOPY_H * rel_scale);
            draw_texture_ex(
                &sheets.canopies,
                can_p.x - c_dest.x * 0.5,
                can_p.y - c_dest.y * 0.5,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(col_idx * CANOPY_W, row_idx * CANOPY_H, CANOPY_W, CANOPY_H)),
                    dest_size: Some(c_dest),
                    rotation: a.bank * 0.22,
                    pivot: Some(can_p),
                    ..Default::default()
                },
            );
        } else {
            let f_dest = vec2(FALL_W * rel_scale, FALL_H * rel_scale);
            let flip = Vec2::from_angle(a.heading).x < 0.0;
            draw_texture_ex(
                &sheets.freefall,
                screen_pos.x - f_dest.x * 0.5,
                screen_pos.y - f_dest.y * 0.5,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(col_idx * FALL_W, row_idx * FALL_H, FALL_W, FALL_H)),
                    dest_size: Some(f_dest),
                    flip_x: flip,
                    ..Default::default()
                },
            );
        }
    });
    // Subtle teammate pip below mini chute
    draw_circle(screen_pos.x, screen_pos.y + 10.0 * rel_scale, 2.5, col(INK));
    draw_circle(screen_pos.x, screen_pos.y + 10.0 * rel_scale, 1.5, accent);
}

/// Ground-level post-touchdown landing animation rendered in `draw_world`:
/// radial dust/snow puff + hero's personal canopy drifting downwind, deflating
/// onto the ground with slackening cords, and gently dissolving away (`0..1.25s`).
pub(crate) fn draw_touchdown_canopy(
    world_pos: Vec2,
    drift_vel: Vec2,
    bank: f32,
    skin: HeroSkin,
    snow: bool,
    age: f32,
) {
    if !(0.0..1.25).contains(&age) {
        return;
    }
    let fx = fx_for(skin);

    // 1. Radial ground dust / snow touchdown ring (0.00 -> 0.55s)
    if age < 0.55 {
        let u = (age / 0.55).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - u).powi(3);
        let dust_col = if snow {
            Color::new(0.92, 0.97, 1.0, (1.0 - u) * 0.72)
        } else {
            Color::new(0.86, 0.82, 0.70, (1.0 - u) * 0.65)
        };
        draw_ellipse_lines(
            world_pos.x,
            world_pos.y + 2.0,
            6.0 + ease * 20.0,
            3.0 + ease * 9.5,
            0.0,
            1.4,
            with_alpha(dust_col, dust_col.a * 0.75),
        );
        for i in 0..8 {
            let ang = i as f32 * std::f32::consts::FRAC_PI_4 + 0.2;
            let r = 5.0 + ease * (15.0 + (i % 2) as f32 * 5.0);
            let p = world_pos + vec2(ang.cos() * r, 2.0 + ang.sin() * r * 0.45);
            draw_circle(p.x, p.y, (3.2 - u * 1.8).max(0.8), dust_col);
        }
    }

    // 2. Deflating canopy crumple & downwind settle (0.00 -> 1.22s)
    let u = (age / 1.22).clamp(0.0, 1.0);
    let drop_ease = 1.0 - (1.0 - (u / 0.52).clamp(0.0, 1.0)).powi(2);
    let fade = if u > 0.58 {
        1.0 - smoothstep(0.58, 1.0, u)
    } else {
        1.0
    };

    let wind_dir = if drift_vel.length_squared() > 16.0 {
        drift_vel.normalize()
    } else {
        vec2(if bank >= 0.0 { 1.0 } else { -1.0 }, -0.35).normalize()
    };
    let drift_dist = (drift_vel.length() * 0.14).clamp(14.0, 30.0) * drop_ease;
    let can_pos = world_pos + wind_dir * drift_dist + vec2(0.0, -34.0 * (1.0 - drop_ease) - 3.0);

    // Flatten vertically & billow wider as silk collapses onto terrain
    let sx = 0.84 + 0.22 * drop_ease;
    let sy = (0.86 - 0.62 * drop_ease).max(0.22);
    let rot = bank * 0.24 * (1.0 - drop_ease) + wind_dir.x * 0.14 * drop_ease;

    // Ground shadow under deflating silk
    draw_ellipse(
        can_pos.x,
        can_pos.y + 5.0 * sy + 2.0,
        24.0 * sx,
        5.5,
        0.0,
        Color::new(0.04, 0.07, 0.12, 0.28 * fade),
    );

    // Slackening cords trailing back toward touchdown spot
    let cord_alpha = fade * (1.0 - drop_ease * 0.45);
    if cord_alpha > 0.04 {
        for side in [-1.0f32, 0.0, 1.0] {
            let top = can_pos + vec2(side * 14.0 * sx, 2.0);
            let bow = vec2(side * 4.0, 6.0 * drop_ease);
            draw_cord(
                world_pos + vec2(side * 3.0, -2.0),
                top,
                bow,
                0.7,
                with_alpha(col(fx.cord), cord_alpha * 0.82),
                cord_alpha * 0.45,
            );
        }
    }

    // Bespoke canopy sprite collapsing gently
    let frame_idx = ((age * 5.0) as usize % FRAMES) as f32;
    let row_idx = skin.index() as f32;
    let dest = vec2(CANOPY_W * sx * 0.78, CANOPY_H * sy * 0.78);
    with_sheets(|sheets| {
        draw_texture_ex(
            &sheets.canopies,
            can_pos.x - dest.x * 0.5,
            can_pos.y - dest.y * 0.5,
            Color::new(1.0, 1.0, 1.0, fade * 0.94),
            DrawTextureParams {
                source: Some(Rect::new(
                    frame_idx * CANOPY_W,
                    row_idx * CANOPY_H,
                    CANOPY_W,
                    CANOPY_H,
                )),
                dest_size: Some(dest),
                rotation: rot,
                pivot: Some(can_pos),
                ..Default::default()
            },
        );
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn pilot(
    vis: &mut VisualState,
    a: &Jumper,
    p: Vec2,
    t: f32,
    dt: f32,
    skin: HeroSkin,
    spread: f32,
) {
    let fx = fx_for(skin);

    // Height-converging ground shadow: soft & offset up high, crisp & right under feet below 100m!
    let alt_ratio = (a.altitude / 110.0).clamp(0.0, 1.0);
    let shade = p + vec2(2.0 + alt_ratio * 10.0, 4.0 + alt_ratio * 11.0);
    let shade_rx = if a.phase == Phase::Canopy {
        15.0 - alt_ratio * 5.5
    } else {
        11.0 - alt_ratio * 4.0
    };
    let shade_ry = shade_rx * 0.44;
    let shade_alpha = 0.44 - alt_ratio * 0.24;
    draw_ellipse(
        shade.x,
        shade.y,
        shade_rx,
        shade_ry,
        0.0,
        Color::new(0.03, 0.08, 0.13, shade_alpha),
    );

    let foot = p - Vec2::Y * (a.altitude * 0.65).min(14.0);
    if a.guide.is_none() {
        draw_tactical_compass(foot - Vec2::Y * 7.0, vis);
    }

    with_sheets(|sheets| {
        if a.phase == Phase::Freefall {
            fall(sheets, vis, a, skin, foot - Vec2::Y * 8.0, t, dt, fx);
        } else {
            canopy(sheets, vis, a, skin, foot, t, dt, fx, spread);
        }
    });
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

#[test]
fn airlift_visual_state_tracks_dive_flare_and_opening_shock() {
    let mut vis = VisualState::default();
    let mut j = Jumper {
        slot: 0,
        phase: Phase::Freefall,
        xy: [4000., 4000.],
        velocity: [314., 0.],
        altitude: 700.,
        elapsed: 0.0,
        guide: None,
        heading: 0.,
        bank: 0.,
    };
    let dt = 1. / 60.;
    vis.update(&j, Vec2::from_array(j.velocity), dt);
    // Simulate Shift-dive at 137 m/s sink
    for _ in 0..30 {
        j.altitude -= 137.0 * dt;
        j.elapsed += dt;
        vis.update(&j, vec2(165.0, 0.0), dt);
    }
    assert!(
        vis.dive_blend() > 0.7,
        "137 m/s sink should register as steep dive, got {}",
        vis.dive_blend()
    );

    // Transition Freefall -> Canopy and step past 0.17s opening shock
    j.phase = Phase::Canopy;
    for _ in 0..16 {
        j.altitude -= 18.0 * dt;
        j.elapsed += dt;
        j.bank = 0.85;
        vis.update(&j, vec2(140.0, 40.0), dt);
    }
    assert!(vis.shock_fired, "canopy deployment should trigger opening shock");
    assert!(
        vis.pend_x.is_finite() && vis.pend_y.is_finite() && vis.camera_offset().is_finite(),
        "spring pendulum must stay finite"
    );

    // Simulate S-brake flare at low speed
    j.bank = 0.0;
    for _ in 0..45 {
        j.altitude -= 15.5 * dt;
        j.elapsed += dt;
        vis.update(&j, vec2(14.0, 0.0), dt);
    }
    assert!(
        vis.flare_blend() > 0.65,
        "slow canopy glide should register as flare/brake, got {}",
        vis.flare_blend()
    );
}
