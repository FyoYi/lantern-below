use macroquad::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

thread_local! {
    static RASTER_SCALE: Cell<f32> = const { Cell::new(1.0) };
    static CACHE: RefCell<GlyphCache> = RefCell::new(GlyphCache::new());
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

// Parse the embedded font once. Pages never move glyphs after submission.
// Upload just the new glyph, not an entire atlas for every new label.
const SIDE: usize = 1024;
const PAGE_LIMIT: usize = 3;
struct GlyphPage {
    texture: Texture2D,
    x: usize,
    y: usize,
    row: usize,
}
impl GlyphPage {
    fn new() -> Self {
        let texture = Texture2D::from_rgba8(SIDE as _, SIDE as _, &vec![0; SIDE * SIDE * 4]);
        texture.set_filter(FilterMode::Linear);
        Self {
            texture,
            x: 2,
            y: 2,
            row: 0,
        }
    }
    fn reserve(&mut self, w: usize, h: usize) -> Option<Rect> {
        if self.x + w + 2 > SIDE {
            self.x = 2;
            self.y += self.row + 4;
            self.row = 0;
        }
        if self.y + h + 2 > SIDE || w + 4 > SIDE {
            return None;
        }
        let rect = Rect::new(self.x as _, self.y as _, w as _, h as _);
        self.x += w + 4;
        self.row = self.row.max(h);
        Some(rect)
    }
}
#[derive(Clone, Copy)]
struct Glyph {
    metrics: fontdue::Metrics,
    page: usize,
    rect: Rect,
}
struct GlyphCache {
    font: fontdue::Font,
    pages: Vec<GlyphPage>,
    glyphs: HashMap<(char, u16), Glyph>,
}
impl GlyphCache {
    fn new() -> Self {
        Self {
            font: fontdue::Font::from_bytes(
                &include_bytes!("../assets/fonts/lantern-ui-sc.ttf")[..],
                Default::default(),
            )
            .expect("embedded UI font"),
            pages: vec![],
            glyphs: HashMap::new(),
        }
    }
    fn glyph(&mut self, c: char, size: u16) -> Glyph {
        if let Some(g) = self.glyphs.get(&(c, size)) {
            return *g;
        }
        let (metrics, alpha) = self.font.rasterize(c, size as f32);
        let (w, h) = (metrics.width, metrics.height);
        let rect = self
            .pages
            .last_mut()
            .and_then(|p| p.reserve(w, h))
            .unwrap_or_else(|| {
                if self.pages.len() == PAGE_LIMIT {
                    // All older draw commands must finish before their texture is retired.
                    unsafe {
                        get_internal_gl().flush();
                    }
                    self.pages.remove(0);
                    self.glyphs.retain(|_, g| {
                        if g.page == 0 {
                            false
                        } else {
                            g.page -= 1;
                            true
                        }
                    });
                }
                let mut page = GlyphPage::new();
                let r = page.reserve(w, h).expect("UI glyph fits an empty page");
                self.pages.push(page);
                r
            });
        let page = self.pages.len() - 1;
        if w > 0 && h > 0 {
            let image = Image {
                width: w as _,
                height: h as _,
                bytes: alpha.into_iter().flat_map(|a| [255, 255, 255, a]).collect(),
            };
            self.pages[page]
                .texture
                .update_part(&image, rect.x as _, rect.y as _, w as _, h as _);
        }
        let g = Glyph {
            metrics,
            rect,
            page,
        };
        self.glyphs.insert((c, size), g);
        g
    }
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

fn cjk_metrics(text: &str, scale: f32) -> (u16, f32, TextDimensions) {
    let dpi = miniquad::window::dpi_scale();
    let (size, f) = cjk_font_params(scale, dpi);
    let px = (size as f32 * dpi).ceil() as u16;
    let mut width = 0.;
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    CACHE.with_borrow_mut(|cache| {
        for c in text.chars() {
            let m = cache.glyph(c, px).metrics;
            width += m.advance_width * f;
            let y = m.ymin as f32 * f;
            low = low.min(y);
            high = high.max(m.height as f32 * f + y);
        }
    });
    if text.is_empty() {
        low = 0.;
        high = 0.;
    }
    (
        px,
        f,
        TextDimensions {
            width: width / dpi,
            height: (high - low) / dpi,
            offset_y: high / dpi,
        },
    )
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
        let (px, f, dims) = cjk_metrics(text, scale);
        let dpi = miniquad::window::dpi_scale();
        let snap = RASTER_SCALE.get().max(1.);
        let align = |point: f32| (point * snap).round() / snap;
        let (left, baseline) = (align(x), align(y + dims.offset_y));
        CACHE.with_borrow_mut(|cache| {
            let mut advance = 0.;
            let mut prev = None;
            for c in text.chars() {
                let g = cache.glyph(c, px);
                let m = g.metrics;
                let kern = prev
                    .and_then(|a| cache.font.horizontal_kern(a, c, px as f32))
                    .unwrap_or_default();
                if m.width > 0 && m.height > 0 {
                    let x = (m.xmin as f32 * f + advance) / dpi + left + kern / dpi;
                    let y = (-g.rect.h * f - m.ymin as f32 * f) / dpi + baseline;
                    draw_texture_ex(
                        &cache.pages[g.page].texture,
                        x,
                        y,
                        color,
                        DrawTextureParams {
                            dest_size: Some(vec2(g.rect.w / dpi * f, g.rect.h / dpi * f)),
                            source: Some(g.rect),
                            pivot: Some(vec2(x, y)),
                            ..Default::default()
                        },
                    );
                }
                advance += m.advance_width * f + kern;
                prev = Some(c);
            }
        });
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
            let mut sizes = std::collections::HashSet::new();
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
