use crate::menu::widgets::{
    BORDER_GOLD, CARD_BOT, CARD_TOP, HAIRLINE, HERO_BOT, HERO_TOP, INK, IVORY, MUTED, SPECULAR,
    draw_hairline_rect, draw_radial_glow, draw_soft_shadow, draw_vgrad_rect, lerp_color,
    with_alpha,
};
use crate::pixel_text::{height, label, label_shadow, width};
use macroquad::prelude::*;

/// Shared numeric entry for the arena seed field.
pub(crate) fn edit_seed_text(input: &mut String, replace: &mut bool, editing: bool) {
    if editing {
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        if ctrl && is_key_pressed(KeyCode::A) {
            *replace = true;
        }
        if ctrl
            && is_key_pressed(KeyCode::V)
            && let Some(clip) = macroquad::miniquad::window::clipboard_get()
        {
            let raw = clip.trim();
            if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) && raw.len() <= 20 {
                if *replace {
                    input.clear();
                    *replace = false;
                }
                if input.len() + raw.len() <= 20 {
                    input.push_str(raw);
                }
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            if *replace {
                input.clear();
                *replace = false;
            } else {
                input.pop();
            }
        }
    }
    while let Some(c) = get_char_pressed() {
        if editing && c.is_ascii_digit() {
            if *replace {
                input.clear();
                *replace = false;
            }
            if input.len() < 20 {
                input.push(c);
            }
        }
    }
}

pub(crate) fn button(r: Rect, name: &str, p: Vec2, primary: bool, enabled: bool) {
    let hover = enabled && r.contains(p);
    if !enabled {
        draw_rectangle(r.x, r.y, r.w, r.h, color_u8!(14, 19, 28, 210));
        draw_hairline_rect(r, color_u8!(120, 140, 165, 32));
    } else if primary {
        draw_radial_glow(
            r.center(),
            r.w * 0.42,
            Color::new(1.0, 0.74, 0.30, if hover { 0.24 } else { 0.12 }),
            16,
        );
        draw_soft_shadow(r, 2.0, 0.30);
        let top = lerp_color(HERO_TOP, color_u8!(255, 232, 168, 255), if hover { 1.0 } else { 0.0 });
        let bot = lerp_color(HERO_BOT, color_u8!(234, 162, 74, 255), if hover { 1.0 } else { 0.0 });
        draw_vgrad_rect(r, top, bot);
        draw_hairline_rect(r, if hover { IVORY } else { with_alpha(BORDER_GOLD, 0.90) });
        draw_rectangle(
            r.x + 1.0,
            r.y + 0.6,
            (r.w - 2.0).max(0.0),
            0.7,
            color_u8!(255, 246, 214, 150),
        );
    } else {
        draw_soft_shadow(r, 1.5, 0.22);
        let top = if hover { color_u8!(44, 62, 88, 252) } else { CARD_TOP };
        let bot = if hover { color_u8!(28, 41, 60, 252) } else { CARD_BOT };
        draw_vgrad_rect(r, top, bot);
        draw_hairline_rect(r, if hover { with_alpha(BORDER_GOLD, 0.88) } else { HAIRLINE });
        draw_rectangle(
            r.x + 1.0,
            r.y + 0.6,
            (r.w - 2.0).max(0.0),
            0.7,
            SPECULAR,
        );
    }

    let tw = width(name, 1.0);
    let sc = ((r.w - 10.0).max(8.0) / tw.max(1.0)).min(1.0);
    let sw = width(name, sc);
    let sh = height(name, sc);
    let tx = (r.x + (r.w - sw) * 0.5).round();
    let ty = (r.y + (r.h - sh) * 0.5).round();
    if primary && enabled {
        label(name, tx, ty, sc, INK);
    } else if enabled {
        label_shadow(name, tx, ty, sc, if hover { HERO_TOP } else { IVORY });
    } else {
        label(name, tx, ty, sc, MUTED);
    }
}
