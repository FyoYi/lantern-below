use crate::arena::{HEIGHT, WIDTH};
use crate::audio::UiSfx;
use crate::localization::Language;
use crate::pixel_text::{height, label, label_shadow, width};
use macroquad::prelude::*;
use std::cell::Cell;
use std::collections::HashMap;

// ============================================================================
// Tactical Flat Dark-Charcoal + Warm-Lantern-Gold Design System Tokens
// ============================================================================
pub const BG_SCRIM: Color = color_u8!(10, 14, 20, 212);
pub const SURFACE_0: Color = color_u8!(13, 17, 23, 255); // #0D1117 deep well / base
pub const SURFACE_1: Color = color_u8!(20, 25, 32, 255); // #141920 primary panel
pub const SURFACE_2: Color = color_u8!(27, 34, 44, 255); // #1B222C secondary card / button
pub const SURFACE_HOVER: Color = color_u8!(35, 44, 56, 255); // #232C38 hover / active card
pub const BORDER_SUBTLE: Color = color_u8!(44, 53, 66, 255); // #2C3542 default 1px hairline
pub const BORDER_ACTIVE: Color = color_u8!(75, 88, 107, 255); // #4B586B focus / hover border
pub const TEXT_PRIMARY: Color = color_u8!(236, 239, 244, 255); // #ECEFF4
pub const TEXT_SECONDARY: Color = color_u8!(154, 165, 180, 255); // #9AA5B4
pub const TEXT_MUTED: Color = color_u8!(108, 120, 134, 255); // #6C7886
pub const TEXT_DISABLED: Color = color_u8!(91, 101, 115, 255); // #5B6573 crisp flat disabled
pub const ACCENT_GOLD: Color = color_u8!(230, 180, 80, 255); // #E6B450 primary accent
pub const ACCENT_GOLD_HI: Color = color_u8!(240, 194, 100, 255); // #F0C264 hover accent
pub const ACCENT_GOLD_PRESS: Color = color_u8!(201, 154, 62, 255);
pub const SEMANTIC_DANGER: Color = color_u8!(217, 83, 83, 255); // #D95353 danger / low-HP
pub const SEMANTIC_DANGER_BG: Color = color_u8!(58, 26, 30, 244);
pub const SEMANTIC_DANGER_HOVER: Color = color_u8!(88, 34, 40, 252);
pub const SEMANTIC_OXYGEN: Color = color_u8!(108, 196, 216, 255); // #6CC4D8 water / oxygen ONLY
pub const SEMANTIC_OK: Color = color_u8!(94, 196, 148, 255);

// Legacy constant aliases mapped directly onto the unified flat palette.
pub const INK: Color = SURFACE_0;
pub const SCRIM: Color = BG_SCRIM;
pub const PANEL_INNER: Color = SURFACE_1;
pub const BORDER_GOLD: Color = ACCENT_GOLD;
pub const BORDER_DIM: Color = BORDER_SUBTLE;
pub const IVORY: Color = TEXT_PRIMARY;
pub const GOLD: Color = ACCENT_GOLD;
pub const AQUA: Color = SEMANTIC_OXYGEN;
pub const CORAL: Color = SEMANTIC_DANGER;
pub const MUTED: Color = TEXT_SECONDARY;

pub const PANEL_TOP: Color = SURFACE_1;
pub const PANEL_BOT: Color = SURFACE_1;
pub const CARD_TOP: Color = SURFACE_2;
pub const CARD_BOT: Color = SURFACE_2;
pub const WELL_BG: Color = SURFACE_0;
pub const HAIRLINE: Color = BORDER_SUBTLE;
pub const SPECULAR: Color = Color::new(1.0, 1.0, 1.0, 0.0);
pub const HERO_TOP: Color = ACCENT_GOLD;
pub const HERO_BOT: Color = ACCENT_GOLD;

// Shared frame-level HUD overlay state (backpack/map visibility) and contextual micro-tips mask
// so callers can coordinate without breaking draw_match / draw_ui signatures.
thread_local! {
    static HUD_OVERLAY_STATE: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    static SEEN_TIPS_MASK: Cell<u16> = const { Cell::new(0) };
    static TIPS_DIRTY: Cell<bool> = const { Cell::new(false) };
}

pub fn set_hud_overlay_state(bag_open: bool, map_open: bool) {
    HUD_OVERLAY_STATE.set((bag_open, map_open));
}

pub fn hud_overlay_state() -> (bool, bool) {
    HUD_OVERLAY_STATE.get()
}

pub fn sync_seen_tips_mask(mask: u16) {
    SEEN_TIPS_MASK.set(mask);
}

pub fn seen_tips_mask() -> u16 {
    SEEN_TIPS_MASK.get()
}

pub fn mark_tip_seen(bit: u16) {
    let cur = SEEN_TIPS_MASK.get();
    if cur & bit == 0 {
        SEEN_TIPS_MASK.set(cur | bit);
        TIPS_DIRTY.set(true);
    }
}

pub fn take_dirty_tips_mask() -> Option<u16> {
    if TIPS_DIRTY.replace(false) {
        Some(SEEN_TIPS_MASK.get())
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicroIcon {
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    ChevronRight,
    Close,
    Check,
    Wrench,
    Refresh,
    Dot,
}

/// Crisp 2px connected pixel micro-icons replacing crude scattered 1px dots & ASCII `< >`.
pub fn draw_micro_icon(icon: MicroIcon, center: Vec2, color: Color) {
    let bits: &[&str] = match icon {
        MicroIcon::ChevronDown => &[
            "XX   XX",
            " XX XX ",
            "  XXX  ",
            "   X   ",
        ],
        MicroIcon::ChevronUp => &[
            "   X   ",
            "  XXX  ",
            " XX XX ",
            "XX   XX",
        ],
        MicroIcon::ChevronLeft => &[
            "   XX",
            "  XX ",
            " XX  ",
            "XX   ",
            " XX  ",
            "  XX ",
            "   XX",
        ],
        MicroIcon::ChevronRight => &[
            "XX   ",
            " XX  ",
            "  XX ",
            "   XX",
            "  XX ",
            " XX  ",
            "XX   ",
        ],
        MicroIcon::Close => &[
            "XX   XX",
            " XX XX ",
            "  XXX  ",
            "  XXX  ",
            " XX XX ",
            "XX   XX",
        ],
        MicroIcon::Check => &[
            "     XX",
            "    XX ",
            "XX XX  ",
            " XXX   ",
            "  X    ",
        ],
        MicroIcon::Wrench => &[
            "   XXX ",
            "  XX XX",
            "  XXXX ",
            " XX    ",
            "XX     ",
            "XX     ",
        ],
        MicroIcon::Refresh => &[
            " XXXX ",
            "XX  XX",
            "X   XX",
            "X     ",
            "XX  XX",
            " XXXX ",
        ],
        MicroIcon::Dot => &[
            " XX ",
            "XXXX",
            "XXXX",
            " XX ",
        ],
    };
    let h = bits.len() as f32;
    let w = bits.first().map_or(0, |l| l.len()) as f32;
    let ox = (center.x - w * 0.5).round();
    let oy = (center.y - h * 0.5).round();
    for (r, line) in bits.iter().enumerate() {
        for (c, b) in line.bytes().enumerate() {
            if b == b'X' {
                draw_rectangle(ox + c as f32, oy + r as f32, 1.0, 1.0, color);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Success,
    Warn,
    Danger,
}

/// Unified top-center flat tactical toast banner with 2px left semantic stripe.
pub fn draw_flat_toast(text: &str, tone: ToastTone, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.01 || text.is_empty() {
        return;
    }
    let accent = match tone {
        ToastTone::Info => ACCENT_GOLD,
        ToastTone::Success => SEMANTIC_OK,
        ToastTone::Warn => ACCENT_GOLD_HI,
        ToastTone::Danger => SEMANTIC_DANGER,
    };
    let sc = (380.0 / width(text, 1.0).max(1.0)).min(0.68);
    let tw = width(text, sc);
    let th = height(text, sc);
    let w = (tw + 18.0).clamp(64.0, 412.0).round();
    let h = 15.0;
    let r = Rect::new(((WIDTH - w) * 0.5).round(), 34.0, w, h);
    draw_flat_panel(r, with_alpha(SURFACE_1, 0.94 * a), with_alpha(BORDER_SUBTLE, a));
    draw_rectangle(r.x + 1.0, r.y + 1.0, 2.0, r.h - 2.0, with_alpha(accent, a));
    label(
        text,
        (r.x + 9.0 + (r.w - 14.0 - tw) * 0.5).round(),
        (r.y + (r.h - th) * 0.5).round(),
        sc,
        with_alpha(TEXT_PRIMARY, a),
    );
}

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

/// Crisp integer-snapped flat surface box with 1px hairline border.
pub fn draw_flat_panel(bounds: Rect, fill: Color, border: Color) {
    let r = Rect::new(
        bounds.x.round(),
        bounds.y.round(),
        bounds.w.round(),
        bounds.h.round(),
    );
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    draw_rectangle(r.x, r.y, r.w, r.h, fill);
    if border.a > 0.004 {
        draw_hairline_rect(r, border);
    }
}

/// Flattened vertical fill: preserves pure alpha fade scrims (e.g. edge legibility backing),
/// while turning legacy opaque UI panel/button gradients into clean flat fills.
pub fn draw_vgrad_rect(r: Rect, top: Color, bottom: Color) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    if (top.a - bottom.a).abs() > 0.30 {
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
    } else {
        draw_rectangle(r.x.round(), r.y.round(), r.w.round(), r.h.round(), top);
    }
}

/// Horizontal gradient preserved strictly for soft edge scrims (e.g. HUD snow backing).
pub fn draw_hgrad_rect(r: Rect, left: Color, right: Color) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    if (left.a - right.a).abs() > 0.25 {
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
    } else {
        draw_rectangle(r.x.round(), r.y.round(), r.w.round(), r.h.round(), left);
    }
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

/// No-op in flat tactical style (zero drop shadows).
pub fn draw_soft_shadow(_r: Rect, _spread: f32, _alpha: f32) {}

pub fn draw_hairline_rect(r: Rect, color: Color) {
    let x = r.x.round();
    let y = r.y.round();
    let w = r.w.round();
    let h = r.h.round();
    if w <= 0.0 || h <= 0.0 || color.a <= 0.004 {
        return;
    }
    draw_rectangle_lines(x, y, w, h, 1.0, color);
}

/// No-op in flat tactical style (zero decorative gold L-corners).
pub fn draw_corner_ticks(_r: Rect, _len: f32, _color: Color) {}

/// Flat 1px crisp divider hairline.
pub fn draw_accent_divider(x: f32, y: f32, w: f32, color: Color) {
    if w <= 1.0 {
        return;
    }
    draw_rectangle(x.round(), y.round(), w.round(), 1.0, with_alpha(color, 0.55));
}

pub fn platform_accent(raw_or_short: &str) -> Color {
    let lower = raw_or_short.to_ascii_lowercase();
    let plat = lower.split('-').next().unwrap_or(lower.as_str());
    match plat {
        "agy" | "antigravity" => SEMANTIC_OXYGEN,
        "wb" | "workbuddy" | "workbudy" => ACCENT_GOLD,
        "dsh" | "deepseekharness" => color_u8!(158, 144, 214, 255),
        "codex" => SEMANTIC_OK,
        _ => TEXT_SECONDARY,
    }
}

/// Subtle warm atmospheric dust motes for lobby / backdrop scenes (no heavy bloom).
pub fn draw_lantern_embers(time: f32) {
    for i in 0..16u32 {
        let seed = i.wrapping_mul(2_654_435_761).wrapping_add(1013904223);
        let rx = ((seed >> 8) & 0xFF) as f32 / 255.0;
        let ry = ((seed >> 16) & 0xFF) as f32 / 255.0;
        let spd = 3.5 + ((seed >> 24) & 0x1F) as f32 * 0.30;
        let px_base = rx * WIDTH;
        let y = HEIGHT - ((ry * HEIGHT + time * spd).rem_euclid(HEIGHT + 16.0)) + 8.0;
        let x = (px_base + (time * (0.40 + rx * 0.5) + i as f32).sin() * 5.0).rem_euclid(WIDTH);
        let twinkle = 0.35 + 0.65 * (0.5 + 0.5 * (time * (1.6 + rx * 1.8) + i as f32 * 1.7).sin());
        let alpha = (0.10 + (i % 3) as f32 * 0.05) * twinkle;
        let col = Color::new(0.90, 0.71, 0.31, alpha);
        let size = if i.is_multiple_of(3) { 1.5 } else { 1.0 };
        draw_rectangle(x.round(), y.round(), size, size, col);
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
        let step = (dt * 14.0).min(1.0);
        *entry = (*entry + (target - *entry) * step).clamp(0.0, 1.0);
        *entry
    }
}

/// Draws a flat dark-charcoal tactical panel with crisp 1px border and optional flat title header.
pub fn draw_rpg_panel(bounds: Rect, open_t: f32, title: Option<&str>) -> Rect {
    let ease = ease_out_cubic(open_t);
    let alpha = ease.clamp(0.0, 1.0);
    let w = (bounds.w * (0.97 + 0.03 * ease)).round().max(16.0);
    let h = (bounds.h * (0.94 + 0.06 * ease)).round().max(16.0);
    let r = Rect::new(
        (bounds.x + (bounds.w - w) * 0.5).round(),
        (bounds.y + (bounds.h - h) * 0.5).round(),
        w,
        h,
    );

    draw_flat_panel(r, with_alpha(SURFACE_1, alpha), with_alpha(BORDER_SUBTLE, alpha));
    // Only draw top accent hairline when there is no header bar (eliminates 1px corner nubs).
    if title.is_none() {
        draw_rectangle(
            r.x + 1.0,
            r.y + 1.0,
            (r.w - 2.0).max(0.0),
            1.0,
            with_alpha(BORDER_ACTIVE, 0.72 * alpha),
        );
    }

    if let Some(title) = title
        && ease > 0.45
    {
        // Integrated flat 15px top header strip (zero protruding external pill).
        let hdr = Rect::new(r.x + 1.0, r.y + 1.0, (r.w - 2.0).max(0.0), 15.0);
        draw_rectangle(hdr.x, hdr.y, hdr.w, hdr.h, with_alpha(SURFACE_2, alpha));
        draw_rectangle(
            hdr.x,
            hdr.bottom(),
            hdr.w,
            1.0,
            with_alpha(BORDER_SUBTLE, alpha),
        );
        draw_rectangle(
            hdr.x,
            hdr.y,
            2.0,
            hdr.h,
            with_alpha(ACCENT_GOLD, alpha),
        );
        let scale = 0.78;
        let fit = ((hdr.w - 16.0).max(8.0) / crate::pixel_text::width_bold(title, 1.0).max(1.0)).min(scale);
        let sw = crate::pixel_text::width_bold(title, fit);
        let sh = crate::pixel_text::height_bold(title, fit);
        crate::pixel_text::label_bold(
            title,
            (hdr.x + (hdr.w - sw) * 0.5).round(),
            (hdr.y + (hdr.h - sh) * 0.5).round(),
            fit,
            with_alpha(ACCENT_GOLD, alpha),
        );
    }

    r
}

pub fn draw_scrim(alpha: f32) {
    draw_rectangle(0.0, 0.0, WIDTH, HEIGHT, with_alpha(BG_SCRIM, alpha));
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
    let pressed = hovered && is_mouse_button_down(MouseButton::Left);
    let draw_rect = Rect::new(
        bounds.x.round(),
        bounds.y.round(),
        bounds.w.round(),
        bounds.h.round(),
    );

    match style {
        ButtonStyle::Hero => {
            let fill = if pressed {
                ACCENT_GOLD_PRESS
            } else {
                lerp_color(ACCENT_GOLD, ACCENT_GOLD_HI, ht)
            };
            let border = lerp_color(ACCENT_GOLD, ACCENT_GOLD_HI, ht);
            draw_flat_panel(draw_rect, fill, border);
        }
        ButtonStyle::Ghost => {
            let fill = if pressed {
                SURFACE_0
            } else {
                lerp_color(SURFACE_1, SURFACE_HOVER, active_t)
            };
            let border = if selected {
                ACCENT_GOLD
            } else {
                lerp_color(BORDER_SUBTLE, BORDER_ACTIVE, ht)
            };
            draw_flat_panel(draw_rect, fill, border);
        }
        ButtonStyle::Disabled => {
            draw_flat_panel(draw_rect, SURFACE_0, BORDER_SUBTLE);
        }
        ButtonStyle::Primary => {
            let fill = if pressed {
                SURFACE_1
            } else {
                lerp_color(SURFACE_2, SURFACE_HOVER, active_t)
            };
            let border = lerp_color(with_alpha(ACCENT_GOLD, 0.78), ACCENT_GOLD_HI, active_t);
            draw_flat_panel(draw_rect, fill, border);
            if selected {
                draw_rectangle(
                    draw_rect.x + 1.0,
                    draw_rect.y + 3.0,
                    2.0,
                    (draw_rect.h - 6.0).max(2.0),
                    ACCENT_GOLD,
                );
            }
        }
        ButtonStyle::Danger => {
            let fill = if pressed {
                color_u8!(46, 20, 24, 248)
            } else {
                lerp_color(SEMANTIC_DANGER_BG, SEMANTIC_DANGER_HOVER, active_t)
            };
            let border = lerp_color(
                with_alpha(SEMANTIC_DANGER, 0.72),
                SEMANTIC_DANGER,
                active_t,
            );
            draw_flat_panel(draw_rect, fill, border);
        }
        ButtonStyle::Normal => {
            let fill = if pressed {
                SURFACE_1
            } else {
                lerp_color(SURFACE_2, SURFACE_HOVER, active_t)
            };
            let border = if selected {
                ACCENT_GOLD
            } else {
                lerp_color(BORDER_SUBTLE, BORDER_ACTIVE, ht)
            };
            draw_flat_panel(draw_rect, fill, border);
            if selected {
                draw_rectangle(
                    draw_rect.x + 1.0,
                    draw_rect.y + 3.0,
                    2.0,
                    (draw_rect.h - 6.0).max(2.0),
                    ACCENT_GOLD,
                );
            }
        }
    }

    let text_color = if disabled {
        TEXT_DISABLED
    } else {
        match style {
            ButtonStyle::Hero => SURFACE_0,
            ButtonStyle::Primary => lerp_color(TEXT_PRIMARY, ACCENT_GOLD_HI, active_t * 0.45),
            ButtonStyle::Danger => lerp_color(color_u8!(236, 176, 176, 255), TEXT_PRIMARY, active_t),
            ButtonStyle::Ghost => lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, active_t),
            ButtonStyle::Normal => {
                if selected {
                    ACCENT_GOLD
                } else {
                    lerp_color(TEXT_PRIMARY, TEXT_PRIMARY, active_t)
                }
            }
            ButtonStyle::Disabled => TEXT_DISABLED,
        }
    };

    let use_bold = matches!(style, ButtonStyle::Hero | ButtonStyle::Primary) || selected;
    let tw = if use_bold {
        crate::pixel_text::width_bold(text, 1.0).max(1.0)
    } else {
        width(text, 1.0).max(1.0)
    };
    let th = if use_bold {
        crate::pixel_text::height_bold(text, 1.0).max(1.0)
    } else {
        height(text, 1.0).max(1.0)
    };
    let pad_l = if selected && matches!(style, ButtonStyle::Primary | ButtonStyle::Normal) {
        6.0
    } else {
        4.0
    };
    let pad_r = 4.0;
    let avail_w = (draw_rect.w - pad_l - pad_r).max(6.0);
    let max_scale = if draw_rect.h <= 19.0 {
        0.72
    } else if matches!(style, ButtonStyle::Hero) {
        0.92
    } else {
        0.84
    };
    let scale = (avail_w / tw)
        .min((draw_rect.h - 4.0).max(6.0) / th)
        .min(max_scale);
    let sw = if use_bold {
        crate::pixel_text::width_bold(text, scale)
    } else {
        width(text, scale)
    };
    let sh = if use_bold {
        crate::pixel_text::height_bold(text, scale)
    } else {
        height(text, scale)
    };
    let tx = (draw_rect.x + pad_l + (avail_w - sw) * 0.5).round();
    let ty = (draw_rect.y + (draw_rect.h - sh) * 0.5).round();
    if matches!(style, ButtonStyle::Hero) {
        crate::pixel_text::label_bold(text, tx, ty, scale, text_color);
    } else if matches!(style, ButtonStyle::Disabled) {
        label(text, tx, ty, scale, text_color);
    } else if use_bold {
        crate::pixel_text::label_bold_shadow(text, tx, ty, scale, text_color);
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
            (min_x - 1.0).round(),
            (min_y - 1.0).round(),
            ((max_r - min_x) + 2.0).round(),
            ((max_b - min_y) + 2.0).round(),
        );
        draw_flat_panel(trough, SURFACE_0, BORDER_SUBTLE);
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
        let rr = Rect::new(r.x.round(), r.y.round(), r.w.round(), r.h.round());
        if is_active {
            draw_flat_panel(rr, SURFACE_2, BORDER_ACTIVE);
            draw_rectangle(rr.x + 1.0, rr.bottom() - 2.0, (rr.w - 2.0).max(0.0), 2.0, ACCENT_GOLD);
        } else if ht > 0.02 {
            draw_rectangle(rr.x, rr.y, rr.w, rr.h, with_alpha(SURFACE_HOVER, 0.75 * ht));
        }
        let tw = width(text, 1.0).max(1.0);
        let th = height(text, 1.0).max(1.0);
        let sc = ((rr.w - 6.0).max(6.0) / tw)
            .min((rr.h - 4.0).max(6.0) / th)
            .min(1.0);
        label_shadow(
            text,
            (rr.x + (rr.w - width(text, sc)) * 0.5).round(),
            (rr.y + (rr.h - height(text, sc)) * 0.5).round(),
            sc,
            if is_active {
                TEXT_PRIMARY
            } else {
                lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, ht)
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
    let split = (bounds.x + bounds.w * 0.44).round();
    let track_h = 4.0;
    let track_y = (bounds.y + (bounds.h - track_h) * 0.5).round();
    let track = Rect::new(split, track_y, (bounds.right() - split - 34.0).max(20.0).round(), track_h);
    let hit = Rect::new(track.x - 3.0, bounds.y, track.w + 6.0, bounds.h);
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
        bounds.x.round(),
        (bounds.y + (bounds.h - th) * 0.5).round(),
        1.0,
        TEXT_PRIMARY,
    );
    draw_flat_panel(
        track,
        SURFACE_0,
        if hovered || *dragged == Some(id) {
            BORDER_ACTIVE
        } else {
            BORDER_SUBTLE
        },
    );
    let frac = f32::from(*value) / f32::from(max_val.max(1));
    let fill_w = ((track.w - 2.0) * frac).round();
    if fill_w > 0.0 {
        draw_rectangle(
            track.x + 1.0,
            track.y + 1.0,
            fill_w,
            (track.h - 2.0).max(1.0),
            ACCENT_GOLD,
        );
    }
    let knob_x = (track.x + (track.w - 4.0) * frac).round();
    let knob = Rect::new(knob_x, (track.y - 3.0).round(), 4.0, track.h + 6.0);
    draw_flat_panel(knob, TEXT_PRIMARY, ACCENT_GOLD);

    let val_text = format!("{value}%");
    label_shadow(
        &val_text,
        track.right() + 6.0,
        (bounds.y + (bounds.h - height(&val_text, 1.0)) * 0.5).round(),
        1.0,
        ACCENT_GOLD,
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
        bounds.x.round(),
        (bounds.y + (bounds.h - th) * 0.5).round(),
        1.0,
        TEXT_PRIMARY,
    );
    let pill = Rect::new(
        (bounds.right() - 78.0).round(),
        (bounds.y + 1.0).round(),
        78.0,
        (bounds.h - 2.0).round(),
    );
    let hovered = pill.contains(pointer);
    let mut sfx = if hovered { hover.mark_hover(id) } else { None };
    let ht = hover.hover_t(id, hovered);
    let fill = if *on {
        lerp_color(color_u8!(46, 40, 26, 246), color_u8!(58, 50, 32, 252), ht)
    } else {
        lerp_color(SURFACE_0, SURFACE_2, ht)
    };
    let border = if *on {
        lerp_color(ACCENT_GOLD, ACCENT_GOLD_HI, ht)
    } else {
        lerp_color(BORDER_SUBTLE, BORDER_ACTIVE, ht)
    };
    draw_flat_panel(pill, fill, border);
    // Crisp status indicator block on left side of switch.
    let dot_col = if *on { ACCENT_GOLD } else { TEXT_DISABLED };
    draw_rectangle(
        pill.x + 5.0,
        (pill.y + (pill.h - 5.0) * 0.5).round(),
        5.0,
        5.0,
        dot_col,
    );
    let text = if *on { on_text } else { off_text };
    let tw = width(text, 1.0).max(1.0);
    let text_h = height(text, 1.0).max(1.0);
    let sc = ((pill.w - 18.0).max(8.0) / tw)
        .min((pill.h - 4.0).max(6.0) / text_h)
        .min(1.0);
    let tx = (pill.x + 14.0 + (pill.w - 18.0 - width(text, sc)) * 0.5).round();
    let ty = (pill.y + (pill.h - height(text, sc)) * 0.5).round();
    label_shadow(
        text,
        tx,
        ty,
        sc,
        if *on { ACCENT_GOLD_HI } else { TEXT_SECONDARY },
    );

    let clicked = hovered && click;
    if clicked {
        *on = !*on;
        sfx = Some(UiSfx::Click);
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
        bounds.x.round(),
        (bounds.y + (bounds.h - height(caption, 1.0)) * 0.5).round(),
        1.0,
        TEXT_PRIMARY,
    );
    let ctrl_w = (bounds.w * 0.52).round().max(110.0);
    let ctrl_x = (bounds.right() - ctrl_w).round();
    let left_r = Rect::new(ctrl_x, bounds.y + 1.0, 18.0, bounds.h - 2.0);
    let mid_r = Rect::new(ctrl_x + 20.0, bounds.y + 1.0, ctrl_w - 40.0, bounds.h - 2.0);
    let right_r = Rect::new(bounds.right() - 18.0, bounds.y + 1.0, 18.0, bounds.h - 2.0);

    let (dec, sfx_l) = rpg_button(left_r, "", ButtonStyle::Normal, false, pointer, click, hover, id);
    draw_micro_icon(
        MicroIcon::ChevronLeft,
        left_r.center(),
        if left_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
    );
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
        "",
        ButtonStyle::Normal,
        false,
        pointer,
        click,
        hover,
        id + 2,
    );
    draw_micro_icon(
        MicroIcon::ChevronRight,
        right_r.center(),
        if right_r.contains(pointer) { ACCENT_GOLD } else { TEXT_PRIMARY },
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
    let w = 4.0;
    let tr = Rect::new(
        (track.x + (track.w - w).max(0.0) * 0.5).round(),
        track.y.round(),
        w,
        track.h.round(),
    );
    draw_flat_panel(tr, SURFACE_0, BORDER_SUBTLE);
    let inner_h = (tr.h - 2.0).max(4.0);
    let thumb_h = (inner_h * (visible as f32 / total as f32))
        .max(12.0)
        .min(inner_h)
        .round();
    let max_scroll = total - visible;
    let frac = (scroll as f32 / max_scroll as f32).clamp(0.0, 1.0);
    let thumb_y = (tr.y + 1.0 + (inner_h - thumb_h) * frac).round();
    draw_rectangle(
        tr.x + 1.0,
        thumb_y,
        (tr.w - 2.0).max(1.0),
        thumb_h,
        with_alpha(ACCENT_GOLD, 0.82),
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

        draw_scrim(0.84 * ease_out_cubic(open_t));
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
            draw_rectangle(
                animated.x + 1.0,
                animated.y,
                (animated.w - 2.0).max(0.0),
                2.0,
                SEMANTIC_DANGER,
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
                TEXT_PRIMARY,
            );
            y += 14.0;
        }

        let btn_w = 96.0;
        let btn_h = 20.0;
        let btn_y = (animated.bottom() - 32.0).round();
        let confirm_r = Rect::new((animated.x + 22.0).round(), btn_y, btn_w, btn_h);
        let cancel_r = Rect::new((animated.right() - 22.0 - btn_w).round(), btn_y, btn_w, btn_h);

        let (ok, ok_sfx) = rpg_button(
            confirm_r,
            language.text(self.confirm_en, self.confirm_zh),
            if self.danger {
                ButtonStyle::Danger
            } else {
                ButtonStyle::Hero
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
