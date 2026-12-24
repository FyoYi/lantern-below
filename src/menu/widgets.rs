use crate::arena::{HEIGHT, WIDTH};
use crate::audio::UiSfx;
use crate::localization::Language;
use crate::pixel_text::{height, label_shadow, width};
use macroquad::prelude::*;
use std::collections::HashMap;

pub const INK: Color = color_u8!(7, 10, 17, 255);
pub const SCRIM: Color = color_u8!(4, 7, 12, 204);
pub const PANEL_INNER: Color = color_u8!(24, 34, 51, 248);
pub const BORDER_GOLD: Color = color_u8!(230, 182, 98, 255);
pub const BORDER_DIM: Color = color_u8!(46, 61, 82, 255);
pub const IVORY: Color = color_u8!(240, 236, 225, 255);
pub const GOLD: Color = color_u8!(255, 206, 122, 255);
pub const AQUA: Color = color_u8!(92, 234, 214, 255);
pub const CORAL: Color = color_u8!(244, 112, 118, 255);
pub const MUTED: Color = color_u8!(148, 169, 186, 255);

pub const PANEL_TOP: Color = color_u8!(28, 35, 41, 244);
pub const PANEL_BOT: Color = color_u8!(10, 17, 24, 248);
pub const CARD_TOP: Color = color_u8!(31, 44, 64, 245);
pub const CARD_BOT: Color = color_u8!(20, 30, 45, 248);
pub const WELL_BG: Color = color_u8!(10, 15, 24, 245);
pub const HAIRLINE: Color = color_u8!(176, 204, 232, 42);
pub const SPECULAR: Color = color_u8!(255, 244, 222, 32);
pub const HERO_TOP: Color = color_u8!(255, 214, 130, 255);
pub const HERO_BOT: Color = color_u8!(214, 138, 52, 255);

pub fn with_alpha(color: Color, alpha: f32) -> Color {
    Color {
        a: color.a * alpha.clamp(0.0, 1.0),
        ..color
    }
}

pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn draw_vgrad_rect(r: Rect, top: Color, bottom: Color) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let mesh = Mesh {
        vertices: vec![
            Vertex::new(r.x, r.y, 0.0, 0.0, 0.0, top),
            Vertex::new(r.right(), r.y, 0.0, 1.0, 0.0, top),
            Vertex::new(r.right(), r.bottom(), 0.0, 1.0, 1.0, bottom),
            Vertex::new(r.x, r.bottom(), 0.0, 0.0, 1.0, bottom),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    };
    draw_mesh(&mesh);
}

pub fn draw_hgrad_rect(r: Rect, left: Color, right: Color) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let mesh = Mesh {
        vertices: vec![
            Vertex::new(r.x, r.y, 0.0, 0.0, 0.0, left),
            Vertex::new(r.right(), r.y, 0.0, 1.0, 0.0, right),
            Vertex::new(r.right(), r.bottom(), 0.0, 1.0, 1.0, right),
            Vertex::new(r.x, r.bottom(), 0.0, 0.0, 1.0, left),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
    };
    draw_mesh(&mesh);
}

pub fn draw_radial_glow(center: Vec2, radius: f32, inner: Color, segments: usize) {
    if radius <= 0.5 || inner.a <= 0.002 {
        return;
    }
    let segs = segments.max(12);
    let outer = Color::new(inner.r, inner.g, inner.b, 0.0);
    let mut vertices = Vec::with_capacity(segs + 2);
    let mut indices = Vec::with_capacity(segs * 3);
    vertices.push(Vertex::new(center.x, center.y, 0.0, 0.5, 0.5, inner));
    for i in 0..=segs {
        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let x = center.x + ang.cos() * radius;
        let y = center.y + ang.sin() * radius;
        vertices.push(Vertex::new(x, y, 0.0, 0.0, 0.0, outer));
    }
    for i in 1..=segs as u16 {
        indices.push(0);
        indices.push(i);
        indices.push(i + 1);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

pub fn draw_soft_shadow(r: Rect, spread: f32, alpha: f32) {
    if alpha <= 0.005 || spread <= 0.0 {
        return;
    }
    for step in 1..=3 {
        let frac = step as f32 / 3.0;
        let s = spread * frac;
        let a = alpha * (1.0 - frac * 0.65) * 0.42;
        draw_rectangle(
            r.x - s * 0.7,
            r.y + 1.0 - s * 0.25,
            r.w + s * 1.4,
            r.h + s * 1.25,
            Color::new(0.01, 0.02, 0.04, a.clamp(0.0, 1.0)),
        );
    }
}

pub fn draw_hairline_rect(r: Rect, color: Color) {
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 0.65, color);
}

pub fn draw_corner_ticks(r: Rect, len: f32, color: Color) {
    let l = len.min(r.w * 0.35).min(r.h * 0.35);
    let x0 = r.x + 0.5;
    let y0 = r.y + 0.5;
    let x1 = r.right() - 0.5;
    let y1 = r.bottom() - 0.5;
    for (cx, cy, dx, dy) in [
        (x0, y0, 1.0, 1.0),
        (x1, y0, -1.0, 1.0),
        (x0, y1, 1.0, -1.0),
        (x1, y1, -1.0, -1.0),
    ] {
        draw_line(cx, cy, cx + dx * l, cy, 0.75, color);
        draw_line(cx, cy, cx, cy + dy * l, 0.75, color);
    }
}

pub fn draw_accent_divider(x: f32, y: f32, w: f32, center_color: Color) {
    if w <= 2.0 {
        return;
    }
    let half = w * 0.5;
    let fade = Color::new(center_color.r, center_color.g, center_color.b, 0.0);
    draw_hgrad_rect(Rect::new(x, y, half, 0.85), fade, center_color);
    draw_hgrad_rect(Rect::new(x + half, y, half, 0.85), center_color, fade);
}

pub fn platform_accent(raw_or_short: &str) -> Color {
    let lower = raw_or_short.to_ascii_lowercase();
    let plat = lower.split('-').next().unwrap_or(lower.as_str());
    match plat {
        "agy" | "antigravity" => color_u8!(76, 230, 210, 255),
        "wb" | "workbuddy" | "workbudy" => color_u8!(245, 172, 84, 255),
        "dsh" | "deepseekharness" => color_u8!(163, 139, 255, 255),
        "codex" => color_u8!(106, 230, 138, 255),
        _ => color_u8!(141, 164, 184, 255),
    }
}

pub fn draw_lantern_embers(time: f32) {
    let pulse_a = 0.85 + 0.15 * (time * 1.6).sin();
    draw_radial_glow(
        vec2(48.0, 42.0),
        118.0,
        Color::new(1.0, 0.72, 0.32, 0.10 * pulse_a),
        24,
    );
    for i in 0..22u32 {
        let seed = i.wrapping_mul(2_654_435_761).wrapping_add(1013904223);
        let rx = ((seed >> 8) & 0xFF) as f32 / 255.0;
        let ry = ((seed >> 16) & 0xFF) as f32 / 255.0;
        let spd = 4.0 + ((seed >> 24) & 0x1F) as f32 * 0.38;
        let px_base = rx * WIDTH;
        let y = HEIGHT - ((ry * HEIGHT + time * spd).rem_euclid(HEIGHT + 16.0)) + 8.0;
        let x = (px_base + (time * (0.45 + rx * 0.6) + i as f32).sin() * 6.5).rem_euclid(WIDTH);
        let twinkle = 0.35 + 0.65 * (0.5 + 0.5 * (time * (1.8 + rx * 2.2) + i as f32 * 1.7).sin());
        let alpha = (0.14 + (i % 4) as f32 * 0.06) * twinkle;
        let is_aqua = i.is_multiple_of(5);
        let col = if is_aqua {
            Color::new(0.40, 0.92, 0.84, alpha)
        } else {
            Color::new(1.0, 0.80, 0.44, alpha)
        };
        let rad = 0.55 + (i % 3) as f32 * 0.25;
        if i.is_multiple_of(4) {
            draw_radial_glow(
                vec2(x, y),
                rad * 4.0,
                Color::new(col.r, col.g, col.b, alpha * 0.30),
                10,
            );
        }
        draw_circle(x, y, rad, col);
    }
}

#[derive(Default)]
pub struct UiHoverTracker {
    hovered_prev: Option<u64>,
    hovered_curr: Option<u64>,
    anim: HashMap<u64, f32>,
}

impl UiHoverTracker {
    pub fn begin_frame(&mut self) {
        self.hovered_curr = None;
    }

    pub fn end_frame(&mut self) {
        self.hovered_prev = self.hovered_curr;
    }

    pub fn mark_hover(&mut self, id: u64) -> Option<UiSfx> {
        self.hovered_curr = Some(id);
        (self.hovered_prev != Some(id)).then_some(UiSfx::Hover)
    }

    pub fn hover_t(&mut self, id: u64, hovered: bool) -> f32 {
        let dt = get_frame_time().min(0.05).max(1.0 / 240.0);
        let target = if hovered { 1.0 } else { 0.0 };
        let entry = self.anim.entry(id).or_insert(0.0);
        let step = (dt * 12.0).min(1.0);
        *entry = (*entry + (target - *entry) * step).clamp(0.0, 1.0);
        *entry
    }
}

/// Draws a nocturnal obsidian glass panel with specular highlight, corner ticks, and optional title badge.
pub fn draw_rpg_panel(bounds: Rect, open_t: f32, title: Option<&str>) -> Rect {
    let ease = ease_out_cubic(open_t);
    let alpha = ease.clamp(0.0, 1.0);
    let w = (bounds.w * (0.94 + 0.06 * ease)).round().max(16.0);
    let h = (bounds.h * (0.86 + 0.14 * ease)).round().max(16.0);
    let r = Rect::new(
        (bounds.x + (bounds.w - w) * 0.5).round(),
        (bounds.y + (bounds.h - h) * 0.5).round(),
        w,
        h,
    );

    draw_soft_shadow(r, 4.5, 0.40 * alpha);
    draw_vgrad_rect(r, with_alpha(PANEL_TOP, alpha), with_alpha(PANEL_BOT, alpha));
    draw_hairline_rect(r, with_alpha(HAIRLINE, alpha));
    draw_rectangle(
        r.x + 1.0,
        r.y + 0.6,
        (r.w - 2.0).max(0.0),
        0.7,
        with_alpha(SPECULAR, alpha),
    );
    draw_accent_divider(
        r.x + r.w * 0.14,
        r.y + 0.4,
        r.w * 0.72,
        with_alpha(BORDER_GOLD, 0.70 * alpha),
    );
    draw_corner_ticks(r, 4.0, with_alpha(BORDER_GOLD, 0.78 * alpha));

    if let Some(title) = title
        && ease > 0.45
    {
        draw_vgrad_rect(Rect::new(r.x,r.y,r.w,14.),with_alpha(INK,0.94),with_alpha(INK,0.0));
        draw_rectangle(r.x+3.,r.y,5.,5.,GOLD);
        draw_rectangle(r.right()-8.,r.y,5.,5.,GOLD);
        let tw = width(title, 0.94) + 22.0;
        let tx = (r.x + (r.w - tw) * 0.5).round();
        let ty = (r.y - 6.0).round();
        let pill = Rect::new(tx, ty, tw, 12.0);
        draw_soft_shadow(pill, 2.0, 0.35 * alpha);
        draw_vgrad_rect(
            pill,
            with_alpha(color_u8!(26, 37, 56, 255), alpha),
            with_alpha(color_u8!(14, 21, 34, 255), alpha),
        );
        draw_hairline_rect(pill, with_alpha(BORDER_GOLD, 0.78 * alpha));
        draw_rectangle(
            tx + 4.0,
            ty + 5.0,
            2.0,
            2.0,
            with_alpha(GOLD, 0.9 * alpha),
        );
        draw_rectangle(
            pill.right() - 6.0,
            ty + 5.0,
            2.0,
            2.0,
            with_alpha(GOLD, 0.9 * alpha),
        );
        let lh = height(title, 0.94);
        label_shadow(
            title,
            (tx + (tw - width(title, 0.94)) * 0.5).round(),
            (ty + (12.0 - lh) * 0.5).round(),
            0.94,
            with_alpha(GOLD, alpha),
        );
    }

    r
}

pub fn draw_scrim(alpha: f32) {
    draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, with_alpha(SCRIM, alpha));
}

#[derive(Clone, Copy)]
pub struct UiInput {
    pub pointer: Vec2,
    pub click: bool,
    pub down: bool,
    pub esc: bool,
    pub open_t: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Normal,
    Primary,
    Danger,
    Disabled,
    Hero,
    Ghost,
}

#[allow(clippy::too_many_arguments)]
pub fn rpg_button(
    bounds: Rect,
    text: &str,
    style: ButtonStyle,
    selected: bool,
    pointer: Vec2,
    click: bool,
    hover: &mut UiHoverTracker,
    id: u64,
) -> (bool, Option<UiSfx>) {
    let disabled = style == ButtonStyle::Disabled;
    let hovered = !disabled && bounds.contains(pointer);
    let mut sfx = if hovered { hover.mark_hover(id) } else { None };
    let ht = if disabled {
        0.0
    } else {
        hover.hover_t(id, hovered)
    };
    let active_t = if selected { 1.0 } else { ht };
    let shift = match style {
        ButtonStyle::Hero | ButtonStyle::Disabled => 0.0,
        ButtonStyle::Ghost => 1.5 * ht,
        _ => 0.7 * ht,
    };
    let draw_rect = Rect::new(bounds.x + shift, bounds.y, bounds.w, bounds.h);

    match style {
        ButtonStyle::Hero => {
            draw_radial_glow(
                draw_rect.center(),
                (draw_rect.w * 0.28).min(draw_rect.h * 0.90),
                Color::new(1.0, 0.74, 0.30, 0.12 + 0.10 * ht),
                20,
            );
            draw_soft_shadow(draw_rect, 2.5, 0.34);
            let top = lerp_color(HERO_TOP, color_u8!(255, 232, 168, 255), ht);
            let bot = lerp_color(HERO_BOT, color_u8!(234, 162, 74, 255), ht);
            draw_vgrad_rect(draw_rect, top, bot);
            draw_hairline_rect(
                draw_rect,
                lerp_color(color_u8!(255, 224, 152, 220), IVORY, ht),
            );
            draw_rectangle(
                draw_rect.x + 1.0,
                draw_rect.y + 0.6,
                (draw_rect.w - 2.0).max(0.0),
                0.8,
                color_u8!(255, 246, 214, 160),
            );
        }
        ButtonStyle::Ghost => {
            if selected || ht > 0.02 {
                let wash_l = Color::new(1.0, 0.80, 0.44, 0.16 * active_t);
                let wash_r = Color::new(1.0, 0.80, 0.44, 0.01 * active_t);
                draw_hgrad_rect(draw_rect, wash_l, wash_r);
                draw_hairline_rect(draw_rect, Color::new(0.92, 0.74, 0.40, 0.30 * active_t));
                draw_rectangle(
                    draw_rect.x + 1.0,
                    draw_rect.y + 3.0,
                    2.0,
                    (draw_rect.h - 6.0).max(2.0),
                    with_alpha(GOLD, 0.85 * active_t),
                );
            } else {
                draw_rectangle(draw_rect.x, draw_rect.y, draw_rect.w, draw_rect.h, color_u8!(255, 255, 255, 4));
            }
        }
        ButtonStyle::Disabled => {
            draw_rectangle(draw_rect.x, draw_rect.y, draw_rect.w, draw_rect.h, color_u8!(15, 20, 30, 195));
            draw_hairline_rect(draw_rect, color_u8!(120, 140, 165, 28));
        }
        ButtonStyle::Primary => {
            draw_soft_shadow(draw_rect, 1.8, 0.24);
            let top = lerp_color(color_u8!(24, 72, 78, 248), color_u8!(36, 102, 110, 255), active_t);
            let bot = lerp_color(color_u8!(14, 45, 52, 248), color_u8!(22, 66, 74, 255), active_t);
            draw_vgrad_rect(draw_rect, top, bot);
            draw_hairline_rect(
                draw_rect,
                lerp_color(with_alpha(AQUA, 0.58), AQUA, active_t),
            );
            draw_rectangle(
                draw_rect.x + 1.0,
                draw_rect.y + 0.6,
                (draw_rect.w - 2.0).max(0.0),
                0.7,
                Color::new(0.70, 0.98, 0.94, 0.18 + 0.14 * active_t),
            );
            draw_rectangle(
                draw_rect.x + 1.5,
                draw_rect.y + 3.0,
                2.0,
                (draw_rect.h - 6.0).max(2.0),
                AQUA,
            );
        }
        ButtonStyle::Danger => {
            draw_soft_shadow(draw_rect, 1.5, 0.20);
            let top = lerp_color(color_u8!(56, 22, 29, 232), color_u8!(104, 34, 44, 248), active_t);
            let bot = lerp_color(color_u8!(36, 14, 20, 238), color_u8!(72, 22, 30, 250), active_t);
            draw_vgrad_rect(draw_rect, top, bot);
            draw_hairline_rect(
                draw_rect,
                lerp_color(color_u8!(200, 90, 98, 70), CORAL, active_t),
            );
            draw_rectangle(
                draw_rect.x + 1.0,
                draw_rect.y + 0.6,
                (draw_rect.w - 2.0).max(0.0),
                0.7,
                Color::new(1.0, 0.65, 0.68, 0.08 + 0.16 * active_t),
            );
        }
        ButtonStyle::Normal => {
            draw_soft_shadow(draw_rect, 1.5, 0.22);
            let top = lerp_color(CARD_TOP, color_u8!(44, 62, 88, 252), active_t);
            let bot = lerp_color(CARD_BOT, color_u8!(28, 41, 60, 252), active_t);
            draw_vgrad_rect(draw_rect, top, bot);
            draw_hairline_rect(
                draw_rect,
                lerp_color(HAIRLINE, with_alpha(BORDER_GOLD, 0.88), active_t),
            );
            draw_rectangle(
                draw_rect.x + 1.0,
                draw_rect.y + 0.6,
                (draw_rect.w - 2.0).max(0.0),
                0.7,
                Color::new(1.0, 0.96, 0.88, 0.08 + 0.12 * active_t),
            );
            if selected {
                draw_rectangle(
                    draw_rect.x + 1.5,
                    draw_rect.y + 3.0,
                    2.0,
                    (draw_rect.h - 6.0).max(2.0),
                    GOLD,
                );
            }
        }
    }

    if hovered&&is_mouse_button_down(MouseButton::Left){draw_rectangle(draw_rect.x,draw_rect.y,draw_rect.w,draw_rect.h,with_alpha(BLACK,0.18));}
    let text_color = if disabled {
        color_u8!(102, 118, 134, 210)
    } else {
        match style {
            ButtonStyle::Hero => INK,
            ButtonStyle::Primary => IVORY,
            ButtonStyle::Danger => lerp_color(color_u8!(228, 178, 182, 235), IVORY, active_t),
            ButtonStyle::Ghost => lerp_color(MUTED, IVORY, active_t),
            ButtonStyle::Normal => lerp_color(IVORY, GOLD, active_t * 0.55),
            ButtonStyle::Disabled => MUTED,
        }
    };

    let tw = width(text, 1.0);
    let scale = ((draw_rect.w - 10.0).max(8.0) / tw.max(1.0)).min(1.0);
    let sw = width(text, scale);
    let sh = height(text, scale);
    let tx = (draw_rect.x + (draw_rect.w - sw) * 0.5).round();
    let ty = (draw_rect.y + (draw_rect.h - sh) * 0.5).round();
    if style == ButtonStyle::Hero {
        crate::pixel_text::label(text, tx, ty, scale, text_color);
    } else {
        label_shadow(text, tx, ty, scale, text_color);
    }

    let triggered = hovered && click;
    if triggered {
        sfx = Some(UiSfx::Click);
    }
    (triggered, sfx)
}

pub fn rpg_tabs(
    rects: &[Rect],
    labels: &[&str],
    active: usize,
    pointer: Vec2,
    click: bool,
    hover: &mut UiHoverTracker,
    base_id: u64,
) -> (Option<usize>, Option<UiSfx>) {
    let mut picked = None;
    let mut sfx = None;
    if !rects.is_empty() {
        let min_x = rects.iter().map(|r| r.x).fold(f32::INFINITY, f32::min);
        let min_y = rects.iter().map(|r| r.y).fold(f32::INFINITY, f32::min);
        let max_r = rects.iter().map(|r| r.right()).fold(f32::NEG_INFINITY, f32::max);
        let max_b = rects.iter().map(|r| r.bottom()).fold(f32::NEG_INFINITY, f32::max);
        let trough = Rect::new(
            min_x - 1.5,
            min_y - 1.5,
            (max_r - min_x) + 3.0,
            (max_b - min_y) + 3.0,
        );
        draw_rectangle(trough.x, trough.y, trough.w, trough.h, WELL_BG);
        draw_hairline_rect(trough, HAIRLINE);
    }
    for (idx, (&r, &text)) in rects.iter().zip(labels.iter()).enumerate() {
        let is_active = idx == active;
        let hovered = r.contains(pointer);
        if hovered
            && let Some(h) = hover.mark_hover(base_id + idx as u64)
            && sfx.is_none()
        {
            sfx = Some(h);
        }
        let ht = hover.hover_t(base_id + idx as u64, hovered);
        if is_active {
            draw_vgrad_rect(r, CARD_TOP, CARD_BOT);
            draw_hairline_rect(r, with_alpha(BORDER_GOLD, 0.72));
            draw_rectangle(r.x + 2.0, r.bottom() - 1.6, r.w - 4.0, 1.6, GOLD);
        } else if ht > 0.02 {
            draw_rectangle(
                r.x,
                r.y,
                r.w,
                r.h,
                Color::new(0.20, 0.30, 0.42, 0.35 * ht),
            );
        }
        let tw = width(text, 1.0);
        let sc = ((r.w - 8.0).max(8.0) / tw.max(1.0)).min(1.0);
        label_shadow(
            text,
            (r.x + (r.w - width(text, sc)) * 0.5).round(),
            (r.y + (r.h - height(text, sc)) * 0.5).round(),
            sc,
            if is_active {
                IVORY
            } else {
                lerp_color(MUTED, IVORY, ht)
            },
        );
        if hovered && click && !is_active {
            picked = Some(idx);
            sfx = Some(UiSfx::Tab);
        }
    }
    (picked, sfx)
}

#[allow(clippy::too_many_arguments)]
pub fn rpg_slider(
    bounds: Rect,
    value: &mut u8,
    max_val: u8,
    label_text: &str,
    pointer: Vec2,
    down: bool,
    pressed: bool,
    dragged: &mut Option<u64>,
    hover: &mut UiHoverTracker,
    id: u64,
) -> (bool, bool, Option<UiSfx>) {
    let split = bounds.x + bounds.w * 0.44;
    let track = Rect::new(split, bounds.y + 4.5, bounds.right() - split - 34.0, bounds.h - 9.0);
    let hit = Rect::new(track.x - 2.0, bounds.y, track.w + 4.0, bounds.h);
    let hovered = hit.contains(pointer);
    let mut sfx = if hovered { hover.mark_hover(id) } else { None };
    let mut changed = false;
    let mut released = false;

    if hovered && pressed {
        *dragged = Some(id);
        sfx = Some(UiSfx::Click);
    }
    if *dragged == Some(id) {
        if down {
            let frac = ((pointer.x - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
            let next = (frac * f32::from(max_val)).round() as u8;
            if next != *value {
                *value = next;
                changed = true;
            }
        } else {
            *dragged = None;
            released = true;
            sfx = Some(UiSfx::Click);
        }
    }

    let th = height(label_text, 1.0);
    label_shadow(
        label_text,
        bounds.x,
        (bounds.y + (bounds.h - th) * 0.5).round(),
        1.0,
        IVORY,
    );
    draw_rectangle(track.x, track.y, track.w, track.h, WELL_BG);
    draw_hairline_rect(
        track,
        if hovered || *dragged == Some(id) {
            with_alpha(BORDER_GOLD, 0.85)
        } else {
            HAIRLINE
        },
    );
    let frac = f32::from(*value) / f32::from(max_val.max(1));
    let fill_w = ((track.w - 2.0) * frac).round();
    if fill_w > 0.0 {
        draw_hgrad_rect(
            Rect::new(track.x + 1.0, track.y + 1.0, fill_w, track.h - 2.0),
            color_u8!(46, 154, 152, 255),
            AQUA,
        );
    }
    let knob_x = (track.x + (track.w - 4.0) * frac).round();
    draw_soft_shadow(Rect::new(knob_x, track.y - 1.5, 4.0, track.h + 3.0), 1.5, 0.35);
    draw_vgrad_rect(
        Rect::new(knob_x, track.y - 1.5, 4.0, track.h + 3.0),
        HERO_TOP,
        HERO_BOT,
    );
    draw_hairline_rect(Rect::new(knob_x, track.y - 1.5, 4.0, track.h + 3.0), IVORY);

    let val_text = format!("{value}%");
    label_shadow(
        &val_text,
        track.right() + 6.0,
        (bounds.y + (bounds.h - height(&val_text, 1.0)) * 0.5).round(),
        1.0,
        GOLD,
    );

    (changed, released, sfx)
}

#[allow(clippy::too_many_arguments)]
pub fn rpg_toggle(
    bounds: Rect,
    on: &mut bool,
    label_text: &str,
    off_text: &str,
    on_text: &str,
    pointer: Vec2,
    click: bool,
    hover: &mut UiHoverTracker,
    id: u64,
) -> (bool, Option<UiSfx>) {
    let th = height(label_text, 1.0);
    label_shadow(
        label_text,
        bounds.x,
        (bounds.y + (bounds.h - th) * 0.5).round(),
        1.0,
        IVORY,
    );
    let pill = Rect::new(bounds.right() - 78.0, bounds.y + 1.0, 78.0, bounds.h - 2.0);
    let (clicked, sfx) = rpg_button(
        pill,
        if *on { on_text } else { off_text },
        if *on {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Normal
        },
        *on,
        pointer,
        click,
        hover,
        id,
    );
    if clicked {
        *on = !*on;
    }
    (clicked, sfx)
}

pub fn rpg_cycle(
    bounds: Rect,
    caption: &str,
    value_text: &str,
    pointer: Vec2,
    click: bool,
    hover: &mut UiHoverTracker,
    id: u64,
) -> (isize, Option<UiSfx>) {
    label_shadow(
        caption,
        bounds.x,
        (bounds.y + (bounds.h - height(caption, 1.0)) * 0.5).round(),
        1.0,
        IVORY,
    );
    let ctrl_w = (bounds.w * 0.52).round().max(110.0);
    let ctrl_x = bounds.right() - ctrl_w;
    let left_r = Rect::new(ctrl_x, bounds.y + 1.0, 18.0, bounds.h - 2.0);
    let mid_r = Rect::new(ctrl_x + 20.0, bounds.y + 1.0, ctrl_w - 40.0, bounds.h - 2.0);
    let right_r = Rect::new(bounds.right() - 18.0, bounds.y + 1.0, 18.0, bounds.h - 2.0);

    let (dec, sfx_l) = rpg_button(left_r, "<", ButtonStyle::Normal, false, pointer, click, hover, id);
    let (inc_mid, sfx_m) = rpg_button(
        mid_r,
        value_text,
        ButtonStyle::Normal,
        false,
        pointer,
        click,
        hover,
        id + 1,
    );
    let (inc_r, sfx_r) = rpg_button(
        right_r,
        ">",
        ButtonStyle::Normal,
        false,
        pointer,
        click,
        hover,
        id + 2,
    );

    let delta = if dec {
        -1
    } else if inc_mid || inc_r {
        1
    } else {
        0
    };
    let sfx = sfx_l.or(sfx_m).or(sfx_r);
    (delta, sfx)
}

pub fn rpg_scrollbar(track: Rect, scroll: usize, visible: usize, total: usize) {
    if total <= visible || total == 0 {
        return;
    }
    draw_rectangle(track.x, track.y, track.w, track.h, WELL_BG);
    draw_hairline_rect(track, HAIRLINE);
    let thumb_h = ((track.h - 2.0) * (visible as f32 / total as f32))
        .max(12.0)
        .min(track.h - 2.0);
    let max_scroll = total - visible;
    let frac = (scroll as f32 / max_scroll as f32).clamp(0.0, 1.0);
    let thumb_y = (track.y + 1.0 + (track.h - 2.0 - thumb_h) * frac).round();
    draw_vgrad_rect(
        Rect::new(track.x + 1.0, thumb_y, track.w - 2.0, thumb_h),
        HERO_TOP,
        HERO_BOT,
    );
}

#[derive(Clone, Copy)]
pub struct ConfirmModal {
    pub title: &'static str,
    pub title_zh: &'static str,
    pub body: &'static str,
    pub body_zh: &'static str,
    pub confirm_en: &'static str,
    pub confirm_zh: &'static str,
    pub danger: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConfirmResult {
    Pending,
    Confirmed,
    Cancelled,
}

impl ConfirmModal {
    pub fn draw_and_update(
        &self,
        language: Language,
        open_t: f32,
        pointer: Vec2,
        click: bool,
        esc_pressed: bool,
        hover: &mut UiHoverTracker,
    ) -> (ConfirmResult, Option<UiSfx>) {
        if esc_pressed {
            return (ConfirmResult::Cancelled, Some(UiSfx::Cancel));
        }

        draw_scrim(0.78 * ease_out_cubic(open_t));
        let panel_rect = Rect::new(112.0, 74.0, 256.0, 122.0);
        let animated = draw_rpg_panel(
            panel_rect,
            open_t,
            Some(language.text(self.title, self.title_zh)),
        );

        let mut sfx = None;
        if open_t < 0.35 {
            return (ConfirmResult::Pending, sfx);
        }

        if self.danger {
            draw_accent_divider(
                animated.x + 18.0,
                animated.y + 1.2,
                animated.w - 36.0,
                with_alpha(CORAL, 0.85),
            );
        }

        let body = language.text(self.body, self.body_zh);
        let max_line = 228.0;
        let lines = wrap_text(body, max_line);
        let mut y = (animated.y + 26.0).round();
        for line in lines.iter().take(3) {
            let lw = width(line, 1.0);
            label_shadow(
                line,
                (animated.x + (animated.w - lw) * 0.5).round(),
                y,
                1.0,
                IVORY,
            );
            y += 14.0;
        }

        let btn_w = 96.0;
        let btn_h = 20.0;
        let btn_y = animated.bottom() - 32.0;
        let confirm_r = Rect::new(animated.x + 22.0, btn_y, btn_w, btn_h);
        let cancel_r = Rect::new(animated.right() - 22.0 - btn_w, btn_y, btn_w, btn_h);

        let (ok, ok_sfx) = rpg_button(
            confirm_r,
            language.text(self.confirm_en, self.confirm_zh),
            if self.danger {
                ButtonStyle::Danger
            } else {
                ButtonStyle::Primary
            },
            false,
            pointer,
            click,
            hover,
            9001,
        );
        let (no, no_sfx) = rpg_button(
            cancel_r,
            language.text("CANCEL", "取消"),
            ButtonStyle::Normal,
            false,
            pointer,
            click,
            hover,
            9002,
        );
        if ok {
            return (ConfirmResult::Confirmed, Some(UiSfx::Confirm));
        }
        if no {
            return (ConfirmResult::Cancelled, Some(UiSfx::Cancel));
        }
        sfx = ok_sfx.or(no_sfx);
        (ConfirmResult::Pending, sfx)
    }
}

fn wrap_text(text: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut current = String::new();
        for ch in para.chars() {
            current.push(ch);
            if width(&current, 1.0) > max_width {
                let last = current.pop();
                if !current.is_empty() {
                    lines.push(current);
                }
                current = String::new();
                if let Some(c) = last
                    && c != ' '
                {
                    current.push(c);
                }
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    lines
}
