use macroquad::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
};

thread_local! {
    static RASTER_SCALE: Cell<f32> = const { Cell::new(1.0) };
    static PAGES: RefCell<Vec<GlyphPage>> = const { RefCell::new(Vec::new()) };
}

/// Target physical glyph raster height in pixels.
/// Keeping all UI text in a single crisp raster bucket prevents Macroquad's
/// single Font atlas from caching dozens of fractional sizes per CJK glyph and
/// overflowing GPU texture limits into permanent solid-black boxes.
const CJK_RASTER_PX: f32 = 32.0;

pub fn set_raster_scale(scale: u32) {
    RASTER_SCALE.set(scale as f32);
}

pub(crate) fn raster_scale() -> f32 {
    RASTER_SCALE.get()
}

// Keep each page well below a 1024px atlas, including Macroquad's preloaded
// ASCII cache. A page owns complete labels so kerning and metrics stay intact.
struct GlyphPage {
    font: Font,
    glyphs: HashSet<(char, u16)>,
}
fn cjk_font(text: &str, size: u16) -> Font {
    PAGES.with_borrow_mut(|pages| {
        let keys = || text.chars().map(|c| (c, size));
        if let Some(p) = pages.iter().find(|p| keys().all(|c| p.glyphs.contains(&c))) {
            return p.font.clone();
        }
        unsafe {
            get_internal_gl().flush();
        }
        let n = text.chars().count();
        if pages.last().is_none_or(|p| p.glyphs.len() + n > 430) {
            if pages.len() == 6 {
                pages.remove(0);
            }
            let mut font =
                load_ttf_font_from_bytes(include_bytes!("../assets/fonts/lantern-ui-sc.ttf"))
                    .expect("embedded Chinese UI font");
            font.set_filter(FilterMode::Linear);
            pages.push(GlyphPage {
                font,
                glyphs: HashSet::new(),
            });
        }
        let p = pages.last_mut().unwrap();
        p.glyphs.extend(keys());
        p.font.clone()
    })
}

fn has_cjk(text: &str) -> bool {
    !text.contains('∞')
}

fn cjk_font_params(scale: f32, dpi: f32) -> (u16, f32) {
    let dpi = dpi.max(1.0);
    let font_size = (CJK_RASTER_PX / dpi).round().max(8.0) as u16;
    let actual_raster = (font_size as f32 * dpi).ceil().max(1.0);
    let font_scale = (11.0 * scale * dpi) / actual_raster;
    (font_size, font_scale)
}

fn cjk_metrics(text: &str, scale: f32) -> (u16, f32, TextDimensions, Font) {
    let dpi = miniquad::window::dpi_scale();
    let (size, font_scale) = cjk_font_params(scale, dpi);
    let font = cjk_font(text, size);
    let dimensions = measure_text(text, Some(&font), size, font_scale);
    (size, font_scale, dimensions, font)
}

pub fn width(text: &str, scale: f32) -> f32 {
    if has_cjk(text) {
        cjk_metrics(text, scale).2.width
    } else {
        (text.chars().count() as f32 * 6.0 - 1.0).max(0.0) * scale
    }
}

pub fn height(text: &str, scale: f32) -> f32 {
    if has_cjk(text) {
        cjk_metrics(text, scale).2.height
    } else {
        7.0 * scale
    }
}

pub fn label_shadow(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    label(
        text,
        x,
        y + 0.7,
        scale,
        Color::new(0.02, 0.03, 0.06, color.a * 0.72),
    );
    label(text, x, y, scale, color);
}

pub fn label(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    if has_cjk(text) {
        let (font_size, font_scale, dimensions, font) = cjk_metrics(text, scale);
        let snap = RASTER_SCALE.get().max(1.0);
        let align = |point: f32| (point * snap).round() / snap;
        draw_text_ex(
            text,
            align(x),
            align(y + dimensions.offset_y),
            TextParams {
                font: Some(&font),
                font_size,
                font_scale,
                color,
                ..Default::default()
            },
        );
        return;
    }
    for (index, character) in text.chars().enumerate() {
        let left = x + index as f32 * 6.0 * scale;
        for (row, bits) in glyph(character).into_iter().enumerate() {
            for column in 0..5 {
                if bits & (1 << (4 - column)) != 0 {
                    draw_rectangle(
                        left + column as f32 * scale,
                        y + row as f32 * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
    }
}

fn glyph(character: char) -> [u8; 7] {
    match character.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '<' => [1, 2, 4, 8, 4, 2, 1],
        '>' => [16, 8, 4, 2, 4, 8, 16],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '°' => [6, 9, 9, 6, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 4, 4],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '%' => [24, 25, 2, 4, 8, 19, 3],
        '∞' => [0, 0, 10, 21, 21, 10, 0],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_font_params_single_atlas_bucket_and_exact_logical_size() {
        for dpi in [1.0f32, 1.25, 1.5, 2.0] {
            let mut sizes = HashSet::new();
            for step in 4..=35 {
                let scale = step as f32 * 0.1;
                let (font_size, font_scale) = cjk_font_params(scale, dpi);
                sizes.insert(font_size);
                let actual_raster = (font_size as f32 * dpi).ceil();
                assert!(
                    actual_raster <= 36.0,
                    "raster height {actual_raster} too large at dpi={dpi}"
                );
                let logical_em = (actual_raster / dpi) * font_scale;
                assert!(
                    (logical_em - 11.0 * scale).abs() < 1e-4,
                    "logical em mismatch: {logical_em} vs {}",
                    11.0 * scale
                );
            }
            assert_eq!(
                sizes.len(),
                1,
                "all scales at dpi={dpi} must share one atlas raster size"
            );
        }
    }
}
