use macroquad::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

thread_local! {
    static RASTER_SCALE: Cell<f32> = const { Cell::new(2.0) };
    static CACHE: RefCell<GlyphCache> = RefCell::new(GlyphCache::new());
}

/// Crisp physical-pixel raster buckets for the embedded UI font.
/// Matching each label's physical height on the active HiDPI canvas keeps strokes sharp
/// across 960x540, 1280x720, 1080p, 2K, and 4K displays while bounding atlas usage.
const RASTER_BUCKETS: [u16; 16] = [
    12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 42, 48, 56, 64, 72, 84,
];

pub fn set_raster_scale(scale: u32) {
    RASTER_SCALE.set((scale.max(1)) as f32);
}

pub fn set_raster_scale_f32(scale: f32) {
    RASTER_SCALE.set(scale.clamp(1.0, 16.0));
}

pub(crate) fn raster_scale() -> f32 {
    RASTER_SCALE.get()
}

const SIDE: usize = 1024;
const PAGE_LIMIT: usize = 6;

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

fn pick_bucket(target_px: f32) -> u16 {
    let target = target_px.clamp(10.0, 84.0);
    for &b in &RASTER_BUCKETS {
        if (b as f32) + 0.6 >= target {
            return b;
        }
    }
    *RASTER_BUCKETS.last().unwrap()
}

fn cjk_font_params(scale: f32, snap: f32) -> (u16, f32) {
    let snap = snap.clamp(1.0, 16.0);
    let logical_em = (11.0 * scale).max(2.0);
    let target_px = logical_em * snap;
    let bucket_px = pick_bucket(target_px);
    let logical_per_px = logical_em / bucket_px as f32;
    (bucket_px, logical_per_px)
}

fn cjk_metrics(text: &str, scale: f32) -> (u16, f32, TextDimensions) {
    let snap = RASTER_SCALE.get().max(1.0);
    let (px, logical_per_px) = cjk_font_params(scale, snap);
    let mut w = 0.0f32;
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    CACHE.with_borrow_mut(|cache| {
        let mut prev = None;
        for c in text.chars() {
            let kern = prev
                .and_then(|a| cache.font.horizontal_kern(a, c, px as f32))
                .unwrap_or_default();
            let m = cache.glyph(c, px).metrics;
            w += (m.advance_width + kern) * logical_per_px;
            let y = m.ymin as f32 * logical_per_px;
            low = low.min(y);
            high = high.max(m.height as f32 * logical_per_px + y);
            prev = Some(c);
        }
    });
    if text.is_empty() {
        low = 0.0;
        high = 0.0;
    }
    (
        px,
        logical_per_px,
        TextDimensions {
            width: w,
            height: (high - low).max(0.0),
            offset_y: high,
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

pub fn width_bold(text: &str, scale: f32) -> f32 {
    width(text, scale)
}

pub fn height_bold(text: &str, scale: f32) -> f32 {
    height(text, scale)
}

pub fn label_shadow(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    let snap = RASTER_SCALE.get().max(1.0);
    let dy = ((0.55 * snap).round().max(1.0)) / snap;
    label(
        text,
        x,
        y + dy,
        scale,
        Color::new(0.02, 0.03, 0.06, color.a * 0.65),
    );
    label(text, x, y, scale, color);
}

pub fn label_bold_shadow(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    label_shadow(text, x, y, scale, color);
}

pub fn label_bold(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    label(text, x, y, scale, color);
}

pub fn label(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    if text.is_empty() {
        return;
    }
    if has_cjk(text) {
        let (px, logical_per_px, dims) = cjk_metrics(text, scale);
        let snap = RASTER_SCALE.get().max(1.0);
        let align = |point: f32| (point * snap).round() / snap;
        let left = align(x);
        let baseline = align(y + dims.offset_y);
        let exact_one_to_one = ((logical_per_px * snap) - 1.0).abs() <= 0.035;
        CACHE.with_borrow_mut(|cache| {
            let mut advance = 0.0f32;
            let mut prev = None;
            for c in text.chars() {
                let g = cache.glyph(c, px);
                let m = g.metrics;
                let kern = prev
                    .and_then(|a| cache.font.horizontal_kern(a, c, px as f32))
                    .unwrap_or_default();
                if m.width > 0 && m.height > 0 {
                    let gx = align(left + (advance + kern + m.xmin as f32) * logical_per_px);
                    let gy = align(baseline - (g.rect.h + m.ymin as f32) * logical_per_px);
                    let (dw, dh) = if exact_one_to_one {
                        (g.rect.w / snap, g.rect.h / snap)
                    } else {
                        (g.rect.w * logical_per_px, g.rect.h * logical_per_px)
                    };
                    draw_texture_ex(
                        &cache.pages[g.page].texture,
                        gx,
                        gy,
                        color,
                        DrawTextureParams {
                            dest_size: Some(vec2(dw, dh)),
                            source: Some(g.rect),
                            pivot: Some(vec2(gx, gy)),
                            ..Default::default()
                        },
                    );
                }
                advance += m.advance_width + kern;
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
    fn cjk_font_params_bounded_buckets_and_exact_logical_size() {
        for snap in [1.0f32, 2.0, 3.0, 4.0, 5.33] {
            let mut sizes = std::collections::HashSet::new();
            for step in 4..=24 {
                let scale = step as f32 * 0.1;
                let (bucket_px, logical_per_px) = cjk_font_params(scale, snap);
                sizes.insert(bucket_px);
                assert!(
                    bucket_px <= 84,
                    "raster height {bucket_px} too large at snap={snap}"
                );
                let logical_em = bucket_px as f32 * logical_per_px;
                assert!(
                    (logical_em - 11.0 * scale).abs() < 1e-4,
                    "logical em mismatch: {logical_em} vs {}",
                    11.0 * scale
                );
            }
            assert!(
                sizes.len() <= RASTER_BUCKETS.len(),
                "buckets must stay bounded"
            );
        }
    }
}
