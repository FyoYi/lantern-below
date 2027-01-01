//! High-altitude camera draws the public terrain survey only. Ground
//! actors, indoor loot, laser sights and attack previews are never rendered.
use super::*;
pub(super) mod intel;
pub(super) mod pier;
pub(super) mod squad;
use crate::editor::combat::survival::airlift::{ALTITUDE, DURATION, Flight, Jumper, Phase};
use crate::editor::combat::survival::airlift::{
    ARM_DELAY,
    navigation::{Course, Strategy},
};
pub(crate) const FOCUS: Vec2 = Vec2::new(WIDTH * 0.5, HEIGHT * 0.54);

fn advice(course: &Course, a: &Jumper, lang: Language) -> (String, Color) {
    let teal = col(0x8bf9df);
    if a.guide.is_some() {
        return (lang.text("Final approach", "着陆修正").into(), teal);
    }
    if a.phase != Phase::Cabin && course.range < 2. * 32. {
        return (
            lang.text("At pin · hold S to brake", "已接近 · 按 S 减速着陆").into(),
            teal,
        );
    }
    let (action, color) = match course.strategy {
        Strategy::Dive if a.phase == Phase::Canopy => (lang.text("Descend", "加速下降"), teal),
        Strategy::Dive => (lang.text("Dive", "俯冲"), teal),
        Strategy::Standard if a.phase == Phase::Canopy => (lang.text("Glide", "平飞"), teal),
        Strategy::Standard => (lang.text("Auto chute", "自动开伞"), teal),
        Strategy::Glide => (lang.text("Open early", "提早开伞"), ACCENT_GOLD),
        Strategy::Beyond => {
            return (
                lang.text("Beyond glide range", "预计滑翔距离不足").into(),
                col(0xff987b),
            );
        }
    };
    if a.phase != Phase::Cabin {
        return (action.into(), color);
    }
    let when = if course.wait > 0.05 {
        format!("{} {:.1}s", lang.text("Wait", "再等"), course.wait)
    } else {
        lang.text("Exit now", "现在离机").into()
    };
    (format!("{when}  /  {action}"), color)
}

fn course_panel(course: Option<&Course>, a: &Jumper, lang: Language, water: bool) {
    let x = 362.;
    let y = 34.;
    let dark = Color::new(0.03, 0.09, 0.14, 0.94);
    let title = lang.text("PERSONAL PIN", "个人航标");
    let fit = |text: &str, dy: f32, c: Color| {
        label(
            text,
            x + 7.,
            y + dy,
            (96. / width(text, 1.).max(1.)).min(0.59),
            c,
        );
    };
    let Some(course) = course else {
        draw_rectangle(x, y, 111., 39., dark);
        fit(title, 6., ACCENT_GOLD);
        fit(
            lang.text("Pin to plan an exit", "标点后显示离机建议"),
            22.,
            WHITE,
        );
        return;
    };
    draw_rectangle(x, y, 111., 119., dark);
    draw_rectangle(x, y, 2., 119., ACCENT_GOLD);
    fit(title, 6., ACCENT_GOLD);
    let (text, ink) = advice(course, a, lang);
    fit(&text, 21., ink);
    let unit = lang.text("tiles", "格");
    fit(
        &format!(
            "{} {:.0} {unit}",
            lang.text("Range", "标点距离"),
            course.range / 32.
        ),
        36.,
        WHITE,
    );
    line(
        vec2(x + 7., y + 49.),
        vec2(x + 102., y + 49.),
        0.8,
        col(0x496478),
    );
    fit(lang.text("EST. REACH", "预计可飞距离"), 55., col(0x98afbf));
    for (i, title) in [
        lang.text("Dive", "俯冲"),
        lang.text("Auto", "常规"),
        lang.text("Early", "早开伞"),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 2 && a.phase == Phase::Canopy {
            break;
        }
        let dist = course.reach[i] / 32.;
        let dy = 69. + i as f32 * 12.;
        fit(&format!("{title}  {dist:.0} {unit}"), dy, WHITE);
        let left = x + 73.;
        draw_rectangle(left, y + dy + 4., 29., 2., col(0x344859));
        draw_rectangle(
            left,
            y + dy + 4.,
            29. * (dist / (course.reach[2] / 32.).max(1.)).min(1.),
            2.,
            ink,
        );
    }
    if water {
        fit(
            lang.text("Water · aim ashore", "水上标点 · 请向岸修正"),
            106.,
            col(0xff987b),
        );
    } else if a.phase == Phase::Cabin {
        fit(
            lang.text("Diamond: exit", "菱形为建议离机点"),
            106.,
            col(0x87ddda),
        );
    }
}

fn course_line(c: &Course, j: &Jumper, origin: Vec2, unit: f32) {
    let at = origin + c.entry.unwrap_or_else(|| j.pos()) * unit;
    let aim = origin + c.target * unit;
    let color = if c.strategy == Strategy::Beyond {
        col(0xff987b)
    } else {
        col(0x8bf9df)
    };
    let len = aim.distance(at);
    let dir = (aim - at).normalize_or_zero();
    for i in 1..(len / 6.) as i32 {
        let q = at + dir * (i as f32 * 6.);
        line(q, q + dir * 3., 2.5, col(0x113445));
        line(q, q + dir * 3., 1., color);
    }
    if c.entry.is_some() {
        for axis in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
            line(at + axis * 6., at + axis.perp() * 6., 3., col(0x103143));
            line(at + axis * 6., at + axis.perp() * 6., 1.4, color);
        }
    }
}

fn col(n: u32) -> Color {
    Color::from_hex(n)
}
fn line(a: Vec2, b: Vec2, w: f32, c: Color) {
    draw_line(a.x, a.y, b.x, b.y, w, c)
}
fn plane(p: Vec2, f: Vec2, t: f32, scale: f32, alpha: f32) {
    let at = |x: f32, y: f32| p + (f * x + f.perp() * y) * scale;
    let tint = |c: u32| with_alpha(col(c), alpha);
    let plate = |x: f32, y: f32, w: f32, h: f32, c: u32| {
        let (a, b, d, e) = (at(x, y), at(x + w, y), at(x, y + h), at(x + w, y + h));
        let col = tint(c);
        draw_triangle(a, b, d, col);
        draw_triangle(d, b, e, col);
    };
    for sign in [-1., 1.] {
        let wing = |x, y, w, h, c| plate(x, if sign > 0. { y } else { -y - h }, w, h, c);
        // Tapered wings assembled from overlapping pixel strips.
        for j in 0..12 {
            let y = 6. + j as f32 * 3.;
            let x = -7. - (j as f32 * 0.5).floor();
            wing(x - 1., y, 19. - j as f32 * 0.65, 4., 0x102132);
            wing(
                x,
                y,
                17. - j as f32 * 0.65,
                3.,
                if j == 10 || j == 7 {
                    0xf07041
                } else {
                    0x839c9f
                },
            );
            wing(x + 13. - j as f32 * 0.65, y, 3., 3., 0xd5e3d9);
            wing(x + 1., y, 2., 3., 0x415a6b);
        }
        wing(
            -11.,
            41.,
            6.,
            2.,
            if sign > 0. { 0x79ffdc } else { 0xff5840 },
        );
        for y in [15., 29.] {
            let x = if y < 20. { 1. } else { -5. };
            wing(x - 10., y - 4., 18., 8., 0x1a2e40);
            wing(x - 8., y - 3., 14., 6., 0x516776);
            wing(x - 7., y - 2., 12., 2., 0xc4d7d5);
            wing(x + 5., y - 3., 3., 6., 0xf8ae52);
            let motor = at(x + 9., y * sign);
            let r = (t * 46. + y).cos();
            line(
                motor - f.perp() * r * scale * 8.,
                motor + f.perp() * r * scale * 8.,
                1.8 * scale,
                Color::new(0.93, 0.99, 1., 0.72 * alpha),
            );
            draw_circle(motor.x, motor.y, 1.75 * scale, tint(0x213445));
        }
        wing(-35., 3., 10., 14., 0x132637);
        wing(-34., 4., 8., 12., 0x839da4);
        wing(-34., 12., 8., 3., 0xf07243);
        wing(-35., 16., 7., 2., 0xb9d2d4);
    }
    for x in -36i32..=34 {
        let h = if x < -11 {
            4. + ((x + 36) / 6) as f32
        } else if x > 23 {
            9. - ((x - 23) / 2) as f32
        } else {
            9.
        };
        let u = x as f32;
        plate(u, -h - 1., 1.4, h * 2. + 2., 0x102332);
        plate(u, -h, 1.4, h * 2., 0x657f89);
        plate(u, -h + 1., 1.4, h * 1.52, 0xc3d4cf);
        plate(u, -h + 2., 1.4, 2., 0xf4f3de);
    }
    plate(-35., -2., 17., 4., 0x193748);
    plate(-33., -1., 12., 2., 0xed6940);
    plate(-16., -7., 4., 14., 0xe46539);
    plate(22., -6., 5., 12., 0x152d40);
    plate(23., -5., 3., 4., 0x3c7a8e);
    plate(23., 1., 3., 4., 0x4ca5b1);
    plate(21., -1., 7., 1., 0xeae7cb);
    for i in 0..6 {
        for y in [-6., 4.] {
            plate(-10. + i as f32 * 5., y, 2., 2., 0x203442);
        }
    }
    plate(1., -4., 3., 8., 0xf7f9e0);
    plate(-1., -2., 7., 3., 0xf7f9e0);
}
pub(super) mod canopy;
fn track(b: &Battle, route: &Flight, origin: Vec2, unit: f32, slot: usize) {
    let start = origin + Vec2::from_array(route.from) * unit;
    let end = origin + Vec2::from_array(route.to) * unit;
    let at = origin + route.plane() * unit;
    line(start, end, 2.7, col(0x132e42));
    for j in 0..22 {
        line(
            start.lerp(end, j as f32 / 22.),
            start.lerp(end, (j as f32 + 0.6) / 22.),
            1.25,
            col(0xffd575),
        );
    }
    line(start, at, 1.45, col(0x7cdacc));
    for p in [start, end] {
        draw_circle(p.x, p.y, 2.3, col(0xffd575));
    }
    let f = route.axis();
    if route.clock <= DURATION {
        line(at - f * 4., at + f * 5., 2., WHITE);
        line(at - f.perp() * 5., at + f.perp() * 5., 1.75, WHITE);
        line(
            at - f * 3. - f.perp() * 2.,
            at - f * 3. + f.perp() * 2.,
            1.5,
            WHITE,
        );
    }
    for a in &route.crew {
        if a.phase == Phase::Cabin || !b.same_team(slot, a.slot as usize) {
            continue;
        }
        let p = origin + a.pos() * unit;
        draw_circle(p.x, p.y, 3., col(0x0c1a2a));
        draw_circle(
            p.x,
            p.y,
            2.,
            if a.slot as usize == slot {
                ACCENT_GOLD
            } else {
                crate::editor::ACCENTS[a.slot as usize]
            },
        );
    }
}
// A separate chart would lose the shape of the villages during descent.
// Bake a five-sample-per-tile overhead view once per survey from public art.
// Nothing in this texture depends on loot, players, glass state or smoke.
pub(super) struct Overhead(crate::editor::delta::Survey, Texture2D);
impl Overhead {
    pub(super) fn chart(&self, survey: crate::editor::delta::Survey) -> Option<Texture2D> {
        (self.0 == survey).then(|| self.1.clone())
    }
}
fn draw_overhead(b: &Battle, cache: &mut MinimapCache, origin: Vec2, extent: f32, alpha: f32) {
    let Some(survey) = b.board.survey() else {
        return;
    };
    if cache.overhead.as_ref().is_none_or(|q| q.0 != survey) {
        use crate::editor::delta::Survey;
        let snow = survey == Survey::Frost;
        const N: usize = 5;
        const S: usize = 384 * N;
        let mut im = Image::gen_image_color(S as u16, S as u16, WHITE);
        for y in 0..384usize {
            for x in 0..384usize {
                let k = survey.art(x as i32, y as i32);
                let seed = (x * 2003 + y * 947 + x * y * 37) % 997;
                let floor = if snow { 0xb7cfd5 } else { 0x54753f };
                for j in 0..N {
                    for i in 0..N {
                        let gx = x * N + i;
                        let gy = y * N + j;
                        let salt = (gx * 8191 + gy * 997 + gx * gy * 1777 + seed) % 313;
                        let high = j < 2;
                        let edge = i == 0 || j == 0 || i == 4 || j == 4;
                        let ink = match k {
                            b'W' => {
                                if salt % 23 == 0 && i > 1 {
                                    0x377c92
                                } else {
                                    0x175675
                                }
                            }
                            b'~' => {
                                if salt % 6 == 0 {
                                    0x79b8b2
                                } else {
                                    0x488f91
                                }
                            }
                            b'K' | b'=' => {
                                if j % 2 == 0 {
                                    0xd3b377
                                } else {
                                    0x845337
                                }
                            }
                            b's' => {
                                if salt % 4 == 0 {
                                    0xc0ad75
                                } else {
                                    0xa99561
                                }
                            }
                            b'I' => {
                                if salt % 8 == 0 {
                                    0xb5e0df
                                } else {
                                    0x6db3cb
                                }
                            }
                            b'q' => {
                                if j % 2 == 0 {
                                    0xbcc557
                                } else {
                                    0x67854c
                                }
                            }
                            b'j' => 0x608b8f,
                            b'h' => 0xb18b52,
                            b'r' | b'p' => {
                                if salt % 5 == 0 {
                                    0xad8f61
                                } else {
                                    0x886f4c
                                }
                            }
                            b'P' | b'x' => {
                                if salt % 6 == 0 {
                                    0xb8c9ca
                                } else {
                                    0x90a5b2
                                }
                            }
                            b'G' | b'd' => {
                                if edge {
                                    0x604336
                                } else {
                                    0x8ac9c9
                                }
                            }
                            b'H' | b'J' => {
                                if j == 0 {
                                    0xf1c88e
                                } else if j == 4 {
                                    0x4a3832
                                } else if snow {
                                    0x938282
                                } else {
                                    0x996343
                                }
                            }
                            b'i' | b'a' | b'b' | b'c' | b'A' | b'B' => {
                                if gy % 5 == 0 {
                                    0x61412e
                                } else if gx % 8 == 0 {
                                    0x865535
                                } else {
                                    0x986947
                                }
                            }
                            b't' => {
                                if i.abs_diff(2) + j.abs_diff(2) > 3 {
                                    floor
                                } else if snow {
                                    if high { 0xe6f1e9 } else { 0x315458 }
                                } else if j == 4 {
                                    0x14382d
                                } else if high {
                                    0x51824d
                                } else {
                                    0x245535
                                }
                            }
                            b'o' | b'l' | b'k' | b'Y' | b'T' | b'N' => {
                                if snow && high {
                                    0xe1eff0
                                } else if high {
                                    0x858d79
                                } else {
                                    0x445554
                                }
                            }
                            b'M' => 0x895b44,
                            b'X' => 0xebfafb,
                            b'f' => {
                                if salt % 3 == 0 {
                                    0xe9c752
                                } else {
                                    0x8a773e
                                }
                            }
                            b'm' => {
                                if salt % 4 == 0 {
                                    0x94b356
                                } else {
                                    0x507544
                                }
                            }
                            b'u' => 0x345a3d,
                            b'D' | b'#' | b'Z' => 0x102638,
                            _ => floor,
                        };
                        let shade = (salt % 15) as i32 - 7;
                        let a = 4 * (gy * S + gx);
                        for (ch, shift) in [16, 8, 0].into_iter().enumerate() {
                            im.bytes[a + ch] = (((ink >> shift) & 255) + shade).clamp(0, 255) as u8;
                        }
                    }
                }
            }
        }
        let texture = Texture2D::from_image(&im);
        texture.set_filter(FilterMode::Nearest);
        cache.overhead = Some(Overhead(survey, texture));
    }
    draw_texture_ex(
        &cache.overhead.as_ref().unwrap().1,
        origin.x,
        origin.y,
        Color::new(1., 1., 1., alpha),
        DrawTextureParams {
            dest_size: Some(Vec2::splat(extent)),
            ..Default::default()
        },
    );
}
pub(super) fn show(
    game: &Game,
    b: &Battle,
    slot: usize,
    a: &Jumper,
    cache: &mut MinimapCache,
    lang: Language,
    keys: &KeyBindings,
    map: bool,
    camera: &mut Camera2D,
    base: Vec2,
    mid: Vec2,
    pointer: Vec2,
) {
    let r = b.flight().unwrap();
    let course = b.marks[slot].map(|mark| Course::plan(r, *a, mark));
    let p = a.pos();
    let velocity = canopy::drift(a, b.board.size());
    let spread = canopy::inflation(&mut cache.last_freefall, a);
    let vis_t = get_time() as f32;
    let vis_dt = get_frame_time().clamp(0.0, 0.05);
    if a.phase == Phase::Cabin {
        cache.canopy_vis.reset();
    } else {
        cache.canopy_vis.update(a, velocity, vis_dt);
    }
    let dive_fx = cache.canopy_vis.dive_blend();
    let flare_fx = cache.canopy_vis.flare_blend();
    let cam_off = if a.phase == Phase::Cabin {
        Vec2::ZERO
    } else {
        cache.canopy_vis.camera_offset()
    };
    let z = a.altitude / ALTITUDE;
    let focus = FOCUS - cam_off;
    let zoom = (1. / (1. + z * 10.5)) * (1.0 + dive_fx * 0.045);
    let extent = b.board.size() * zoom;
    let origin = focus - p * zoom;
    clear_background(col(0x142d40));
    let blend = ((0.62 - zoom) / 0.20).clamp(0., 1.);
    if blend < 1. {
        camera.zoom = base * zoom;
        camera.target = p + (mid - focus) / zoom;
        set_camera(camera);
        let lo = ((p - focus / zoom) / 32.)
            .floor()
            .as_ivec2()
            .max(IVec2::ZERO);
        let hi = ((p + (vec2(WIDTH, HEIGHT) - focus) / zoom) / 32. + Vec2::ONE)
            .ceil()
            .as_ivec2()
            .min(ivec2(384, 384));
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                valley::ground(&b.board, ivec2(x, y));
            }
        }
        if let Some(s) = &b.survival {
            // Only scheduled ships have publicly knowable positions.
            for boat in s.boats.iter().filter(|v| v.line.is_some()) {
                if boat.pos().distance(p) < 1200. {
                    fleet::ship(boat, b.time, None);
                }
            }
        }
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                valley::wall(b, ivec2(x, y));
            }
        }
        camera.zoom = base;
        camera.target = mid;
        set_camera(camera);
    }
    if blend > 0. {
        draw_overhead(b, cache, origin, extent, blend);
    }
    draw_rectangle(
        0.,
        0.,
        WIDTH,
        HEIGHT,
        Color::new(0.52, 0.77, 0.88, 0.17 * z),
    );
    let f = r.axis();
    let t = r.clock;
    // Two-layer parallax clouds so descending from 720m -> 110m feels like dropping through the sky.
    if z > 0.12 {
        for (layer, parallax, count, alpha_scale) in [
            (0usize, 1.35f32, 12usize, 0.068f32),
            (1usize, 2.05f32, 8usize, 0.055f32),
        ] {
            let layer_fade = if layer == 1 {
                ((z - 0.28) / 0.25).clamp(0.0, 1.0)
            } else {
                ((z - 0.12) / 0.18).clamp(0.0, 1.0)
            };
            if layer_fade <= 0.01 {
                continue;
            }
            for i in 0..count {
                let seed = i + layer * 19;
                let c = (vec2((seed * 917 % 613) as f32, (seed * 331 % 389) as f32)
                    - p * zoom * parallax
                    + Vec2::X * vis_t * (3.2 + layer as f32 * 2.4))
                    .rem_euclid(vec2(620., 410.))
                    - vec2(70., 76.);
                for j in 0..4 {
                    draw_rectangle(
                        c.x + j as f32 * 9.,
                        c.y - ((seed + j) % 4) as f32 * 4.,
                        52. - j as f32 * 7.,
                        9. + j as f32 * 2.,
                        Color::new(0.92, 0.98, 1., z * alpha_scale * layer_fade),
                    );
                }
            }
        }
    }
    if !map { atlas::marks(b, origin, extent, None); }
    if let Some(point) = a.guide {
        let q = origin + Vec2::from_array(point) * zoom;
        let radius = 5. + 1.5 * (vis_t * 8.).sin();
        for dir in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
            let start = q + dir * radius;
            line(start, start + dir*4., 3., col(0x112a3b));
            line(start, start + dir*4., 1.5, col(0x8bf9df));
        }
    }
    let draw_contrails = |p_plane: Vec2, scale: f32, alpha: f32| {
        for s in [-1., 1.] {
            for j in 0..18 {
                let a_pt = p_plane
                    - f * ((16. + j as f32 * 8.) * scale)
                    + f.perp() * (s * 26. * scale);
                line(
                    a_pt,
                    a_pt - f * (9. * scale),
                    (1. + j as f32 * 0.24) * scale,
                    Color::new(0.9, 0.99, 1., (0.65 - j as f32 * 0.035) * alpha),
                );
            }
        }
    };
    if a.phase == Phase::Cabin {
        draw_contrails(focus, 1.0, 1.0);
        plane(focus, f, vis_t, 1.18, 1.0);
    } else {
        // Velocity- & dive-reactive airflow streaks: calm when flaring, intense Mach lines when diving!
        if a.phase == Phase::Freefall {
            let speed_norm = (velocity.length() / 314.0).clamp(0.0, 1.0);
            let streak_count = (14.0 + dive_fx * 18.0 + speed_norm * 6.0 - flare_fx * 6.0)
                .clamp(8.0, 34.0) as usize;
            let flow_speed = 115.0 + speed_norm * 55.0 + dive_fx * 155.0 - flare_fx * 55.0;
            let streak_alpha = (0.24 + dive_fx * 0.30 + speed_norm * 0.12 - flare_fx * 0.12)
                .clamp(0.10, 0.62);
            let streak_len = 1.06 + dive_fx * 0.10;
            for i in 0..streak_count {
                let v = Vec2::from_angle(i as f32 * 2.399_963);
                let d = (vis_t * flow_speed + (i * 87) as f32) % 145.;
                let start = focus + v * (32. + d);
                let end = focus + v * (36. + d * streak_len + dive_fx * 10.0);
                line(
                    start,
                    end,
                    if dive_fx > 0.4 && i % 3 == 0 { 1.35 } else { 1.0 },
                    Color::new(0.88, 0.96, 1., streak_alpha),
                );
            }
        } else if dive_fx > 0.15 {
            // Subtle upward vertical airflow lines when holding Shift to descend quickly under canopy
            let count = (6.0 + dive_fx * 12.0) as usize;
            for i in 0..count {
                let sx = ((i * 197 + 41) % 440) as f32 + 20.0;
                let sy = HEIGHT - ((vis_t * (140.0 + dive_fx * 90.0) + (i * 73) as f32) % (HEIGHT + 40.0)) + 20.0;
                line(
                    vec2(sx, sy),
                    vec2(sx, sy + 12.0 + dive_fx * 14.0),
                    1.0,
                    Color::new(0.90, 0.97, 1.0, dive_fx * 0.28),
                );
            }
        }

        canopy::pilot(
            &mut cache.canopy_vis,
            a,
            focus,
            vis_t,
            vis_dt,
            b.slot_skins[slot],
            spread,
        );

        // Keep the transport plane visibly flying overhead & receding for 3.0s after jump!
        if a.elapsed < 3.0 && r.clock <= DURATION + 1.5 {
            let fade = if a.elapsed > 1.2 {
                (1.0 - (a.elapsed - 1.2) / 1.8).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let plane_scale = (1.18 - a.elapsed * 0.18).clamp(0.60, 1.18);
            // Smoothly pull ahead along flight axis + real relative world delta so the jump-out feels seamless!
            let rel_world = (r.plane() - p) * (zoom * 1.65);
            let plane_pos = focus + rel_world + f * (a.elapsed * 26.0);
            if plane_pos.x > -120.0
                && plane_pos.x < WIDTH + 120.0
                && plane_pos.y > -120.0
                && plane_pos.y < HEIGHT + 120.0
            {
                draw_contrails(plane_pos, plane_scale / 1.18, fade * 0.72);
                plane(plane_pos, f, vis_t, plane_scale, fade);
            }
        }
    }
    let fwd_key = keys.get(BindAction::MoveUp).label(lang);
    let left_key = keys.get(BindAction::MoveLeft).label(lang);
    let brake_key = keys.get(BindAction::MoveDown).label(lang);
    let right_key = keys.get(BindAction::MoveRight).label(lang);
    let jump = keys.get(BindAction::Jump).label(lang);
    let run = keys.get(BindAction::Run).label(lang);
    let atlas_key = keys.get(BindAction::Map).label(lang);
    let phase = match a.phase {
        Phase::Cabin => lang.text("TRANSPORT", "运输机"),
        Phase::Freefall => lang.text("FREEFALL", "自由落体"),
        Phase::Canopy if a.guide.is_some() => lang.text("FINAL APPROACH", "着陆修正"),
        Phase::Canopy => lang.text("CANOPY", "伞降滑翔"),
    };
    let heading = if a.phase == Phase::Cabin {
        f
    } else if velocity.length_squared() >= 16. {
        velocity
    } else {
        Vec2::from_angle(a.heading)
    };
    let bearing = canopy::heading(heading)
        .map_or_else(|| "---".to_string(), |degrees| format!("{degrees:03}°"));
    let navy = Color::new(0.03, 0.09, 0.14, 0.91);
    draw_rectangle(9., 9., 94., 34., navy);
    draw_rectangle(9., 9., 2., 34., ACCENT_GOLD);
    label(phase, 17., 14., 0.69, WHITE);
    label(
        &format!("{:.0} m    {bearing}", a.altitude.ceil()),
        17.,
        28.,
        0.61,
        ACCENT_GOLD,
    );
    if a.phase == Phase::Cabin {
        let left = (DURATION - t).max(0.);
        draw_rectangle(9., 45., 94., 3., navy);
        draw_rectangle(9., 45., 94. * left / DURATION, 3., ACCENT_GOLD);
        outlined_label(
            &format!("{}  {:.1}s", lang.text("Exit in", "自动离机"), left),
            12.,
            52.,
            0.55,
            WHITE,
        );
    } else if !map {
        let speed = format!("{:.1} {}", velocity.length() / 32., lang.text("tiles/s", "格/秒"));
        let width = width(&speed, 0.57);
        draw_rectangle(21., 51., width + 9., 13., navy);
        label(&speed, 25., 53., 0.57, ACCENT_GOLD);
        draw_rectangle(10., 51., 6., 116., navy);
        draw_rectangle(11., 52. + 114. * (1. - z), 4., 114. * z, ACCENT_GOLD);
        draw_rectangle(9., 145., 9., 1., WHITE);
    }
    // Compass tick points at the personal navigation pin, never at another
    // player. Read range even when the pin has scrolled off the camera.
    if !map && let Some(mark) = b.marks[slot] {
        let diff = mark - p;
        let dir = diff.normalize_or_zero();
        let angle = (dir.to_angle().to_degrees() + 90.).rem_euclid(360.);
        let distance = diff.length() / 32.;
        let text = format!(
            "{}   {:03.0}°   {:.0} {}",
            lang.text("PIN", "标点"),
            angle,
            distance,
            lang.text("tiles", "格")
        );
        let w = width(&text, 0.56);
        draw_rectangle(WIDTH * 0.5 - w * 0.5 - 7., 9., w + 14., 15., navy);
        center_label(&text, 12., 0.56, col(0x8bf9df));
        if let Some(hint) = &course {
            let (message, ink) = advice(hint, a, lang);
            let width = width(&message, 0.57);
            draw_rectangle(WIDTH * 0.5 - width * 0.5 - 7., 24., width + 14., 15., navy);
            center_label(&message, 27., 0.57, ink);
        }
        if distance > 2. {
            let point = focus + dir * 66.;
            draw_triangle(
                point + dir * 5.,
                point - dir * 4. + dir.perp() * 5.,
                point - dir * 4. - dir.perp() * 5.,
                col(0x152734),
            );
            draw_triangle(
                point + dir * 3.,
                point - dir * 3. + dir.perp() * 3.,
                point - dir * 3. - dir.perp() * 3.,
                col(0x8bf9df),
            );
        }
    }
    for ally in r.crew.iter().filter(|m| !map && b.same_team(slot, m.slot as usize)) {
        if ally.slot as usize == slot || ally.phase == Phase::Cabin {
            continue;
        }
        let at = origin + ally.pos() * zoom;
        if at.distance(focus) < 24.
            || at.x < 8.
            || at.x > WIDTH - 8.
            || at.y < 12.
            || at.y > HEIGHT - 15.
        {
            continue;
        }
        canopy::mini_ally(
            ally,
            at,
            a.altitude,
            b.slot_skins[ally.slot as usize],
            vis_t,
            crate::editor::ACCENTS[ally.slot as usize],
        );
        outlined_label(
            &format!("{}  {:.0}m", ally.slot + 1, ally.altitude),
            at.x + 8.,
            at.y - 4.,
            0.52,
            WHITE,
        );
    }
    let hint = match a.phase {
        Phase::Cabin => format!(
            "[{jump}] {}      [{atlas_key}] {}",
            lang.text("Jump", "离机"),
            lang.text("Route and marker", "航线与标点")
        ),
        Phase::Freefall if a.elapsed < ARM_DELAY => {
            lang.text("Clear of the aircraft", "已离机").to_string()
        }
        Phase::Freefall => format!(
            "{}  [{fwd_key}] {}  [{left_key}/{right_key}] {}  [{brake_key}] {}  [{run}] {}  [{jump}] {}",
            lang.text("Mouse Aim", "鼠标朝向"),
            lang.text("Forward", "前进"),
            lang.text("Roll", "滚转偏转"),
            lang.text("Brake", "减速"),
            lang.text("Dive", "俯冲"),
            lang.text("Chute", "开伞")
        ),
        Phase::Canopy if a.guide.is_some() => lang
            .text("Guiding to clear terrain", "正在引导至安全着陆点")
            .to_string(),
        Phase::Canopy => format!(
            "{}  [{fwd_key}] {}  [{left_key}/{right_key}] {}  [{brake_key}] {}  [{run}] {}  [{atlas_key}] {}",
            lang.text("Mouse Aim", "鼠标朝向"),
            lang.text("Glide", "前进"),
            lang.text("Bank", "滚转偏转"),
            lang.text("Flare", "减速"),
            lang.text("Descend", "加速降落"),
            lang.text("Map", "地图")
        ),
    };
    let size = (420. / width(&hint, 1.).max(1.)).min(0.64);
    let w = width(&hint, size);
    draw_rectangle((WIDTH - w) * 0.5 - 9., HEIGHT - 31., w + 18., 20., navy);
    center_label(&hint, HEIGHT - 26., size, WHITE);
    let field = if map {
        atlas::FIELD
    } else {
        Rect::new(WIDTH - 93., 9., 84., 84.)
    };
    let bounds = if map { atlas::bounds(field) } else { field };
    if map {
        draw_rectangle(0., 0., WIDTH, HEIGHT, Color::new(0.02, 0.04, 0.08, 0.4));
        draw_rectangle(124., 4., 232., 258., navy);
        label(lang.text("DROP ROUTE", "跳伞航线"), 132., 8., 0.65, WHITE);
        atlas::legend(132., 244., lang);
    }
    draw_rectangle(field.x - 2., field.y - 2., field.w + 4., field.h + 4., navy);
    if map {
        atlas::clip(Some(field));
    }
    cache.draw_terrain(game, b, bounds.point(), bounds.w, true, map, lang);
    let unit = bounds.w / b.board.size();
    for (i, f) in b.fighters.iter().enumerate() {
        if !b.airborne(i)
            && b.same_team(i, slot)
            && let Some(f) = f.as_ref().filter(|f| f.alive())
        {
            let p = bounds.point() + f.pos * unit;
            draw_rectangle(p.x - 2., p.y - 2., 4., 4., crate::editor::ACCENTS[i]);
        }
    }
    if map && let Some(hint) = &course {
        course_line(hint, a, bounds.point(), unit);
    }
    if map { intel::pins(b,slot,bounds); }
    track(b, r, bounds.point(), unit, slot);
    atlas::marks_in_clip(b, bounds.point(), bounds.w, Some(field), None);
    if map {
        atlas::clip(None);
        squad::list(b, slot, lang, bounds);
        intel::list(b,r,a,slot,lang);
        pier::show(b,slot,pointer,bounds,lang);
        course_panel(
            course.as_ref(),
            a,
            lang,
            course.as_ref().is_some_and(|h| b.board.water(h.target)),
        );
    }
}
