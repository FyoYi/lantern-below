use crate::menu::widgets::{
    ACCENT_GOLD, ACCENT_GOLD_HI, BORDER_ACTIVE, BORDER_SUBTLE, SURFACE_0, SURFACE_2,
    SURFACE_HOVER, TEXT_DISABLED, TEXT_PRIMARY, draw_flat_panel, with_alpha,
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
        draw_flat_panel(
            r,
            with_alpha(SURFACE_0, 0.85),
            with_alpha(BORDER_SUBTLE, 0.65),
        );
    } else if primary {
        let fill = if hover { ACCENT_GOLD_HI } else { ACCENT_GOLD };
        draw_flat_panel(r, fill, fill);
    } else {
        draw_flat_panel(
            r,
            if hover { SURFACE_HOVER } else { SURFACE_2 },
            if hover { BORDER_ACTIVE } else { BORDER_SUBTLE },
        );
    }

    let tw = width(name, 1.0);
    let sc = ((r.w - 10.0).max(8.0) / tw.max(1.0)).min(1.0);
    let sw = width(name, sc);
    let sh = height(name, sc);
    let tx = (r.x + (r.w - sw) * 0.5).round();
    let ty = (r.y + (r.h - sh) * 0.5).round();
    if primary && enabled {
        label(name, tx, ty, sc, SURFACE_0);
    } else if enabled {
        label_shadow(name, tx, ty, sc, if hover { ACCENT_GOLD } else { TEXT_PRIMARY });
    } else {
        label(name, tx, ty, sc, TEXT_DISABLED);
    }
}
