//! Character-bespoke skydiving & parachute canopy animations using each hero's
//! authentic pixel sprite, custom-styled parachute wing, wind ribbons & sky motes.
use super::*;
use crate::hero::{HeroArt, HeroSkin};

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
                let t = ((a.elapsed - start) / 0.34).min(1.);
                return t * t * (3. - 2. * t);
            }
            return 1.;
        }
    }
    0.
}

const INK: u32 = 0x111728;

/// Render-rate interpolated visual state so canopy tilt, ribbons, facing, and
/// character hair animation stay silky smooth at any monitor refresh rate.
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

        let dir = if self.vel.length_squared() > 25.0 * 25.0 {
            self.vel.normalize()
        } else {
            Vec2::from_angle(self.heading)
        };
        // Hysteresis prevents rapid left/right sprite flipping near pure north/south.
        if dir.x < -0.22 {
            self.facing_left = true;
        } else if dir.x > 0.22 {
            self.facing_left = false;
        }
    }
}

fn stroke(a: Vec2, b: Vec2, w: f32, ink: u32) {
    line(a, b, w, col(ink));
}

#[derive(Clone, Copy)]
enum CanopyStyle {
    MaidLace,
    NeonStar,
    HydrogenPrism,
    AstraBlossom,
    AntlerLantern,
}

#[derive(Clone, Copy)]
struct SkinTheme {
    style: CanopyStyle,
    /// (highlight, base, shadow) for center, mid, and outer canopy cells.
    center: (u32, u32, u32),
    mid: (u32, u32, u32),
    tip: (u32, u32, u32),
    trim: u32,
    cord: u32,
    ribbon_l: u32,
    ribbon_r: u32,
    particle_a: u32,
    particle_b: u32,
    pack_body: u32,
    pack_trim: u32,
    rim_glow: u32,
}

fn theme_for(skin: HeroSkin) -> SkinTheme {
    match skin {
        // DeepSeek / 原版女仆: Royal-navy & pearl-white scalloped lace canopy + satin ribbons
        HeroSkin::Default => SkinTheme {
            style: CanopyStyle::MaidLace,
            center: (0xffffff, 0xedf3ff, 0xa8bce0),
            mid: (0x7699eb, 0x3b59b5, 0x1e2e6e),
            tip: (0x4c68c4, 0x263a82, 0x15204d),
            trim: 0xf7fbff,
            cord: 0xdbe7ff,
            ribbon_l: 0x5c85ed,
            ribbon_r: 0x5c85ed,
            particle_a: 0xe6f2ff,
            particle_b: 0x8cb8ff,
            pack_body: 0x27397a,
            pack_trim: 0xf2f7ff,
            rim_glow: 0x9ec4ff,
        },
        // Gemini / 霓虹: Electric cyan -> periwinkle violet -> hot neon-magenta star canopy
        HeroSkin::GeminiBig => SkinTheme {
            style: CanopyStyle::NeonStar,
            center: (0xffa6e6, 0xe848b3, 0x8f1f6e),
            mid: (0xa8adff, 0x676fe0, 0x383c94),
            tip: (0x9cfcff, 0x2ad4e8, 0x166d8c),
            trim: 0x8efcff,
            cord: 0xc2f2ff,
            ribbon_l: 0x45ebff,
            ribbon_r: 0xff62c8,
            particle_a: 0x6ef7ff,
            particle_b: 0xff7ad9,
            pack_body: 0x332d6b,
            pack_trim: 0x5ceeff,
            rim_glow: 0x82f5ff,
        },
        // Gemini / 氢: Deep midnight-cobalt + coral-rose racing chevron + warm gold star pins
        HeroSkin::GeminiSmall => SkinTheme {
            style: CanopyStyle::HydrogenPrism,
            center: (0xffa3be, 0xe6497b, 0x8a1e47),
            mid: (0x6e7ed6, 0x3a4799, 0x1e2559),
            tip: (0xffe896, 0xf2b944, 0x94621d),
            trim: 0xffdf78,
            cord: 0xffe8b5,
            ribbon_l: 0xff6b96,
            ribbon_r: 0xffd15c,
            particle_a: 0xffe27a,
            particle_b: 0xff7ba8,
            pack_body: 0x24295c,
            pack_trim: 0xffd359,
            rim_glow: 0xff9ec0,
        },
        // GPT / 星芒: Pearl-white & emerald-mint petal canopy + golden star-blossom crest
        HeroSkin::GptAstra => SkinTheme {
            style: CanopyStyle::AstraBlossom,
            center: (0xffffff, 0xeafcf2, 0xa8d9c0),
            mid: (0xb8f5d6, 0x5cc79a, 0x2a785c),
            tip: (0x7be0b4, 0x379975, 0x1c5947),
            trim: 0xfff5c7,
            cord: 0xd9fae8,
            ribbon_l: 0x6cdba9,
            ribbon_r: 0xbefae0,
            particle_a: 0xc2fce0,
            particle_b: 0xfff6c4,
            pack_body: 0x2c785f,
            pack_trim: 0xf2fff7,
            rim_glow: 0x9bf5cb,
        },
        // MiniMax / 鹿角: Crimson-vermilion & obsidian-plum lantern canopy + antler crests & tassels
        HeroSkin::MiniMax => SkinTheme {
            style: CanopyStyle::AntlerLantern,
            center: (0xfff2b8, 0xffbe4a, 0xb56b1b),
            mid: (0xff7882, 0xd43145, 0x7d1727),
            tip: (0x6e3a54, 0x422234, 0x23111d),
            trim: 0xffcf66,
            cord: 0xffd9a3,
            ribbon_l: 0xe6394c,
            ribbon_r: 0xffb84d,
            particle_a: 0xffd066,
            particle_b: 0xff5c6c,
            pack_body: 0x471d2c,
            pack_trim: 0xffc759,
            rim_glow: 0xff8a7a,
        },
    }
}

/// Draw a silky 9-segment flowing ribbon streaming along `trail_dir` with smooth alpha taper.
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
        let wave = (t * 11.5 - u * 4.8 + phase).sin() * (1.4 + u * 4.2);
        let next = anchor + dir * (len * u) + perp * wave;
        let w = (2.5 - u * 1.5).max(0.85);
        let alpha = (1.0 - u * 0.55).clamp(0.35, 1.0);
        line(prev, next, w + 1.2, with_alpha(col(INK), alpha * 0.85));
        line(prev, next, w, with_alpha(col(color), alpha));
        prev = next;
    }
}

/// Draw character-specific drifting sky particles (stars, petals, embers, lace motes).
fn draw_sky_particles(origin: Vec2, trail_dir: Vec2, t: f32, theme: SkinTheme, count: usize, spread_w: f32) {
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
        let alpha = ((1.0 - life) * (life * 5.0).min(1.0) * 0.90).clamp(0.0, 1.0);
        let hex = if i % 2 == 0 {
            theme.particle_a
        } else {
            theme.particle_b
        };
        let c = with_alpha(col(hex), alpha);
        match theme.style {
            CanopyStyle::NeonStar | CanopyStyle::HydrogenPrism => {
                draw_rectangle(p.x - 2.0, p.y, 5.0, 1.0, c);
                draw_rectangle(p.x, p.y - 2.0, 1.0, 5.0, c);
                draw_rectangle(p.x, p.y, 1.0, 1.0, with_alpha(WHITE, alpha));
            }
            CanopyStyle::AstraBlossom => {
                let rot_flip = ((t * 5.0 + fi) as i32) % 2 == 0;
                let (w, h) = if rot_flip { (3.0, 2.0) } else { (2.0, 3.0) };
                draw_rectangle(p.x, p.y, w, h, c);
                draw_rectangle(p.x, p.y, 1.0, 1.0, with_alpha(WHITE, alpha * 0.8));
            }
            CanopyStyle::AntlerLantern => {
                draw_rectangle(p.x - 1.0, p.y - 1.0, 3.0, 3.0, with_alpha(col(hex), alpha * 0.35));
                draw_rectangle(p.x, p.y, 2.0, 2.0, c);
            }
            CanopyStyle::MaidLace => {
                draw_rectangle(p.x, p.y - 1.0, 1.0, 3.0, c);
                draw_rectangle(p.x - 1.0, p.y, 3.0, 1.0, c);
            }
        }
    }
}

/// Draw a sleek character-themed skydiving pack on the hero's back.
fn draw_pack(center: Vec2, facing_left: bool, rotation: f32, theme: SkinTheme) {
    let dir = Vec2::from_angle(rotation);
    let perp = dir.perp();
    let back_sign = if facing_left { 1.0 } else { -1.0 };
    let p = center + dir * (back_sign * 5.5) - perp * 1.0;
    let bx = p.x - 4.0;
    let by = p.y - 5.0;
    draw_rectangle(bx - 1.0, by - 1.0, 10.0, 11.0, col(INK));
    draw_rectangle(bx, by, 8.0, 9.0, col(theme.pack_body));
    draw_rectangle(bx + 1.0, by + 1.0, 6.0, 2.0, col(theme.pack_trim));
    draw_rectangle(bx + 2.0, by + 5.0, 4.0, 2.0, col(theme.trim));
}

fn fall(
    hero: &HeroArt,
    vis: &mut VisualState,
    skin: HeroSkin,
    p: Vec2,
    t: f32,
    dt: f32,
    theme: SkinTheme,
) {
    let heading = vis.heading;
    let bank = vis.bank;
    let v = vis.vel;
    let f = Vec2::from_angle(heading + bank * 0.42);
    let trail = -f;
    let speed = v.length();
    let speed_norm = (speed / 310.0).clamp(0.0, 1.0);
    let flaring = speed < 70.0;
    let facing_left = vis.facing_left;

    // 1. Character-specific sky particles & trailing wind ribbons behind the diver
    draw_sky_particles(p, trail, t, theme, 8, 12.0);
    let shoulder_perp = f.perp();
    draw_ribbon(
        p + shoulder_perp * 4.5,
        trail,
        14.0 + speed_norm * 14.0,
        t,
        0.0,
        theme.ribbon_l,
    );
    draw_ribbon(
        p - shoulder_perp * 4.5,
        trail,
        14.0 + speed_norm * 14.0,
        t,
        2.1,
        theme.ribbon_r,
    );

    // 2. Aerodynamic lean & roll tilt (never flips chibi upside-down!)
    let horizontal_sign = if facing_left { -1.0 } else { 1.0 };
    let dive_lean = horizontal_sign * (0.14 + speed_norm * 0.24) + f.y * 0.16 * horizontal_sign;
    let rotation = if flaring {
        bank * 0.18
    } else {
        (dive_lean + bank * 0.26).clamp(-0.62, 0.62)
    };
    let bob = (t * 8.0).sin() * 1.3;
    let feet = p + vec2(0.0, 14.0 + bob);

    // 3. Skydiving pack behind shoulders
    draw_pack(p + vec2(0.0, bob), facing_left, rotation, theme);

    // 4. Monotonically integrated billowing-hair animation (zero frame-skip on speed changes!)
    let fps = if flaring { 6.5 } else { 10.0 + speed_norm * 4.5 };
    vis.anim_phase = (vis.anim_phase + dt * fps).rem_euclid(6.0);
    let col_idx = (vis.anim_phase as usize % 6) as u8;
    let row = if flaring { 0 } else { 2 }; // Row 2 = Run (wildly billowing hair & tails!)
    let base_scale = if skin == HeroSkin::GeminiSmall { 0.96 } else { 1.04 };
    let scale = vec2(base_scale * (1.0 - bank.abs() * 0.12), base_scale);
    hero.draw_airborne_skin(
        skin,
        row,
        col_idx,
        feet,
        facing_left,
        rotation,
        scale,
        Some(with_alpha(col(theme.rim_glow), 0.34)),
    );

    // 5. Slipstream arc in front when diving fast, or braking air-cushion when holding S
    if flaring {
        let arc_y = p.y + 13.0;
        let pulse = (t * 9.0).sin() * 1.5;
        line(
            vec2(p.x - 11.0 - pulse, arc_y),
            vec2(p.x + 11.0 + pulse, arc_y),
            1.4,
            with_alpha(WHITE, 0.42),
        );
    } else if speed_norm > 0.55 {
        let nose = p + f * 14.0;
        let wing = f.perp();
        let a = with_alpha(col(theme.rim_glow), (speed_norm - 0.5) * 0.9);
        line(nose + wing * 9.0, nose + f * 4.0, 1.3, a);
        line(nose - wing * 9.0, nose + f * 4.0, 1.3, a);
    }
}

fn draw_canopy_crest(top: Vec2, bank: f32, t: f32, spread: f32, theme: SkinTheme) {
    if spread < 0.65 {
        return;
    }
    let c = top + vec2(0.0, -11.0);
    match theme.style {
        CanopyStyle::MaidLace => {
            let x = c.x;
            let y = c.y - 2.0;
            draw_rectangle(x - 7.0, y - 2.0, 14.0, 5.0, col(INK));
            draw_rectangle(x - 6.0, y - 1.0, 4.0, 3.0, col(theme.mid.1));
            draw_rectangle(x + 2.0, y - 1.0, 4.0, 3.0, col(theme.mid.1));
            draw_rectangle(x - 5.0, y - 1.0, 2.0, 1.0, col(theme.mid.0));
            draw_rectangle(x + 3.0, y - 1.0, 2.0, 1.0, col(theme.mid.0));
            draw_rectangle(x - 2.0, y - 1.0, 4.0, 3.0, col(theme.trim));
            draw_rectangle(x - 4.0, y + 2.0, 2.0, 3.0, col(theme.mid.1));
            draw_rectangle(x + 2.0, y + 2.0, 2.0, 3.0, col(theme.mid.1));
        }
        CanopyStyle::NeonStar => {
            let pulse = 0.72 + 0.28 * (t * 6.0).sin();
            let x = c.x;
            let y = c.y + 4.0;
            let glow = with_alpha(col(theme.trim), 0.45 * pulse);
            draw_rectangle(x - 5.0, y - 1.0, 11.0, 3.0, glow);
            draw_rectangle(x - 1.0, y - 5.0, 3.0, 11.0, glow);
            draw_rectangle(x - 4.0, y, 9.0, 1.0, col(theme.trim));
            draw_rectangle(x, y - 4.0, 1.0, 9.0, col(theme.trim));
            draw_rectangle(x - 1.0, y - 1.0, 3.0, 3.0, WHITE);
        }
        CanopyStyle::HydrogenPrism => {
            for s in [-1.0, 1.0] {
                let x = c.x + s * 11.0;
                let y = c.y + 3.0 + bank * s * 2.0;
                draw_rectangle(x - 2.0, y, 5.0, 1.0, col(theme.trim));
                draw_rectangle(x, y - 2.0, 1.0, 5.0, col(theme.trim));
                draw_rectangle(x, y, 1.0, 1.0, WHITE);
            }
        }
        CanopyStyle::AstraBlossom => {
            let x = c.x;
            let y = c.y;
            draw_rectangle(x - 4.0, y - 1.0, 9.0, 3.0, col(INK));
            draw_rectangle(x - 1.0, y - 4.0, 3.0, 9.0, col(INK));
            draw_rectangle(x - 3.0, y, 7.0, 1.0, col(theme.center.0));
            draw_rectangle(x, y - 3.0, 1.0, 7.0, col(theme.center.0));
            draw_rectangle(x - 1.0, y - 1.0, 3.0, 3.0, col(theme.trim));
        }
        CanopyStyle::AntlerLantern => {
            for s in [-1.0, 1.0] {
                let base = top + vec2(s * 16.0, -7.0 + bank * s * 3.0);
                let mid = base + vec2(s * 4.0, -6.0);
                let tip_a = mid + vec2(s * 4.0, -5.0);
                let tip_b = mid + vec2(-s * 2.0, -5.0);
                for (w, hex) in [(3.4, INK), (1.8, theme.mid.1)] {
                    stroke(base, mid, w, hex);
                    stroke(mid, tip_a, w, hex);
                    stroke(mid, tip_b, w, hex);
                }
                draw_rectangle(tip_a.x, tip_a.y, 2.0, 2.0, col(theme.mid.0));
            }
        }
    }
}

fn canopy(
    hero: &HeroArt,
    vis: &mut VisualState,
    skin: HeroSkin,
    foot: Vec2,
    t: f32,
    dt: f32,
    theme: SkinTheme,
    spread: f32,
) {
    let roll = vis.bank;
    let v = vis.vel;
    let bank = (roll * 0.85 + (v.x / 220.0) * 0.35).clamp(-1.2, 1.2);
    let lift = (v.y / 184.0).clamp(-1.0, 1.0);
    let speed = v.length();
    let flaring = speed < 42.0;
    let facing_left = vis.facing_left;

    // Gentle pendulum sway of hero below the arched canopy (sub-pixel smooth!)
    let sway_sin = (t * 2.6).sin();
    let bob_sin = (t * 3.4).sin();
    let swing = -bank * 5.0 + sway_sin * 1.1;
    let hero_feet = foot + vec2(swing, 5.0 + bob_sin * 0.85);
    let hero_rot = (-bank * 0.22 + sway_sin * 0.035).clamp(-0.34, 0.34);

    let top = foot + vec2(bank * 7.5, -43.0 - 7.0 * spread + lift * 2.2 + bob_sin);
    let rib = |x: f32| {
        top + vec2(
            x * (0.16 + spread * 0.84),
            (x * x / 128.0) * spread + bank * x * 0.24,
        )
    };

    // 1. Opening air-burst ring when canopy pops open
    if spread > 0.05 && spread < 0.98 {
        let r = 12.0 + spread * 24.0;
        draw_ellipse_lines(
            top.x,
            top.y + 4.0,
            r,
            r * 0.42,
            0.0,
            1.4,
            with_alpha(col(theme.trim), (1.0 - spread) * 0.85),
        );
    }

    // 2. Trailing wingtip ribbons & sky particles behind the canopy
    let trail = if speed > 10.0 {
        -v.normalize()
    } else {
        vec2(-bank * 0.3, 1.0).normalize()
    };
    if spread > 0.55 {
        let left_tip = rib(-36.0) + Vec2::Y * 3.0;
        let right_tip = rib(36.0) + Vec2::Y * 3.0;
        let rlen = 13.0 + (speed / 184.0).min(1.0) * 11.0;
        draw_ribbon(left_tip, trail, rlen, t, 0.4, theme.ribbon_l);
        draw_ribbon(right_tip, trail, rlen, t, 2.7, theme.ribbon_r);
        draw_sky_particles(top + Vec2::Y * 6.0, trail, t, theme, 6, 26.0);
    }

    // 3. Suspension riser cords from hero's shoulders up to the canopy ribs
    for s in [-1.0, 1.0] {
        let toggle_pull = if flaring { 2.8 } else { (s * roll).max(0.0) * 2.8 };
        let shoulder = hero_feet + vec2(s * 6.0, -15.0 + s * bank * 1.4 + toggle_pull);
        for k in [7.0, 19.0, 30.0, 36.0] {
            let node = rib(s * k) + Vec2::Y * 4.0;
            stroke(shoulder, node, 1.5, INK);
            stroke(shoulder, node, 0.7, theme.cord);
        }
    }

    // 4. Authentic chibi pixel-art character with monotonic smooth frame cadence!
    let fps = if flaring { 5.0 } else { 7.2 + (speed / 184.0).min(1.0) * 4.0 };
    vis.anim_phase = (vis.anim_phase + dt * fps).rem_euclid(6.0);
    let row = if speed > 65.0 { 2 } else { 0 };
    let col_idx = (vis.anim_phase as usize % 6) as u8;
    let base_scale = if skin == HeroSkin::GeminiSmall { 0.96 } else { 1.04 };
    hero.draw_airborne_skin(
        skin,
        row,
        col_idx,
        hero_feet,
        facing_left,
        hero_rot,
        vec2(base_scale, base_scale),
        Some(with_alpha(col(theme.rim_glow), 0.28)),
    );

    // Subtle harness chest straps across torso so risers feel anchored to the hero
    for s in [-1.0, 1.0] {
        let sh = hero_feet + vec2(s * 5.0, -15.0);
        let hip = hero_feet + vec2(s * 2.5, -9.0);
        stroke(sh, hip, 1.6, INK);
        stroke(sh, hip, 0.85, theme.trim);
    }

    // 5. Sub-pixel smooth 13-cell arched parachute canopy (zero pixel-crawl jitter!)
    for j in -6i32..=6 {
        let u = rib(j as f32 * 6.0) - vec2(3.0, 12.0);
        let panel = |x: f32, y: f32, w: f32, h: f32, c| {
            draw_rectangle(u.x + x, u.y + y, w, h, col(c))
        };
        let (hi, base, lo) = match (theme.style, j.abs()) {
            (CanopyStyle::MaidLace, 0 | 2 | 4) => theme.center,
            (CanopyStyle::MaidLace, 5 | 6) => theme.tip,
            (CanopyStyle::MaidLace, _) => theme.mid,

            (CanopyStyle::NeonStar, 0 | 1) => theme.center,
            (CanopyStyle::NeonStar, 5 | 6) => theme.tip,
            (CanopyStyle::NeonStar, _) => theme.mid,

            (CanopyStyle::HydrogenPrism, 0 | 3) => theme.center,
            (CanopyStyle::HydrogenPrism, 5 | 6) => theme.tip,
            (CanopyStyle::HydrogenPrism, _) => theme.mid,

            (CanopyStyle::AstraBlossom, 0 | 2 | 4) => theme.center,
            (CanopyStyle::AstraBlossom, 5 | 6) => theme.tip,
            (CanopyStyle::AstraBlossom, _) => theme.mid,

            (CanopyStyle::AntlerLantern, 0) => theme.center,
            (CanopyStyle::AntlerLantern, 5 | 6) => theme.tip,
            (CanopyStyle::AntlerLantern, _) => theme.mid,
        };

        panel(-1.0, 0.0, 8.0, 17.0, INK);
        panel(0.0, -1.0, 6.0, 2.0, INK);
        panel(0.0, 0.0, 6.0, 15.0, lo);
        panel(0.0, 1.0, 5.0, 11.0, base);
        panel(1.0, 1.0, 4.0, 3.0, hi);
        panel(1.0, 10.0, 4.0, 1.0, hi);
        panel(1.0, 12.0, 4.0, 3.0, 0x1b2538);
        panel(1.0, 12.0, 3.0, 1.0, lo);

        match theme.style {
            CanopyStyle::MaidLace => {
                panel(0.0, 14.0, 6.0, 2.0, theme.trim);
                panel(1.0, 16.0, 4.0, 1.0, theme.trim);
            }
            CanopyStyle::NeonStar => {
                panel(0.0, 14.0, 6.0, 1.0, theme.trim);
            }
            CanopyStyle::AstraBlossom => {
                panel(1.0, 14.0, 4.0, 2.0, if j % 2 == 0 { theme.center.0 } else { theme.mid.0 });
            }
            CanopyStyle::HydrogenPrism => {
                if j.abs() <= 4 {
                    panel(0.0, 14.0, 6.0, 1.0, theme.trim);
                }
            }
            CanopyStyle::AntlerLantern => {
                panel(0.0, 14.0, 6.0, 1.0, theme.trim);
                if j.abs() == 6 && spread > 0.7 {
                    let sway = (t * 7.2 + j as f32).sin() * 2.0 - bank * 2.5;
                    let a = vec2(u.x + 3.0, u.y + 16.0);
                    let b = a + vec2(sway, 7.0);
                    stroke(a, b, 2.2, INK);
                    stroke(a, b, 1.2, theme.ribbon_l);
                    draw_rectangle(b.x - 1.0, b.y, 3.0, 2.0, col(theme.trim));
                }
            }
        }
    }

    // 6. Signature character crest atop the canopy
    draw_canopy_crest(top, bank, t, spread, theme);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn pilot(
    hero: &HeroArt,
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
    let theme = theme_for(skin);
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
    if a.phase == Phase::Freefall {
        fall(hero, vis, skin, foot - Vec2::Y * 8.0, t, dt, theme);
    } else {
        canopy(hero, vis, skin, foot, t, dt, theme, spread);
    }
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
    j.elapsed += 0.17;
    assert!((inflation(&mut last, &j) - 0.5).abs() < 0.001);
    j.elapsed += 0.18;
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
