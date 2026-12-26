use macroquad::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

thread_local! {
    static RASTER_SCALE: Cell<f32> = const { Cell::new(2.0) };
    static CACHE: RefCell<GlyphCache> = RefCell::new(GlyphCache::new());
}

/// Crisp physical-pixel raster buckets for MiSans Regular + Semibold.
/// Matching each label's physical height on the active canvas keeps strokes razor sharp
/// across 960x540, 1280x720, 1080p, 2K, and 4K HiDPI displays while bounding atlas usage.
const RASTER_BUCKETS: [u16; 16] = [
    12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 42, 48, 56, 64, 72, 84,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Bold,
}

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
    regular: fontdue::Font,
    bold: fontdue::Font,
    pages: Vec<GlyphPage>,
    glyphs: HashMap<(char, u16, FontWeight), Glyph>,
}

impl GlyphCache {
    fn new() -> Self {
        Self {
            regular: fontdue::Font::from_bytes(
                &include_bytes!("../assets/fonts/lantern-ui-sc.ttf")[..],
                Default::default(),
            )
            .expect("embedded regular UI font"),
            bold: fontdue::Font::from_bytes(
                &include_bytes!("../assets/fonts/lantern-ui-sc-bold.ttf")[..],
                Default::default(),
            )
            .expect("embedded semibold UI font"),
            pages: vec![],
            glyphs: HashMap::new(),
        }
    }

    fn font_for(&self, weight: FontWeight) -> &fontdue::Font {
        match weight {
            FontWeight::Regular => &self.regular,
            FontWeight::Bold => &self.bold,
        }
    }

    fn glyph(&mut self, c: char, size: u16, weight: FontWeight) -> Glyph {
        if let Some(g) = self.glyphs.get(&(c, size, weight)) {
            return *g;
        }
        let (metrics, alpha) = self.font_for(weight).rasterize(c, size as f32);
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
        self.glyphs.insert((c, size, weight), g);
        g
    }
}

fn weight_for_scale(scale: f32) -> FontWeight {
    if scale >= 0.80 {
        FontWeight::Bold
    } else {
        FontWeight::Regular
    }
}

fn pick_bucket(target_px: f32) -> u16 {
    let target = target_px.clamp(10.0, 84.0);
    // Prefer the nearest bucket >= target - 0.6 so glyphs never get stretched blurry.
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

fn cjk_metrics(text: &str, scale: f32, weight: FontWeight) -> (u16, f32, TextDimensions) {
    let snap = RASTER_SCALE.get().max(1.0);
    let (px, logical_per_px) = cjk_font_params(scale, snap);
    let mut w = 0.0f32;
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    CACHE.with_borrow_mut(|cache| {
        let mut prev = None;
        for c in text.chars() {
            let kern = prev
                .and_then(|a| cache.font_for(weight).horizontal_kern(a, c, px as f32))
                .unwrap_or_default();
            let m = cache.glyph(c, px, weight).metrics;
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
    cjk_metrics(text, scale, weight_for_scale(scale)).2.width
}

pub fn height(text: &str, scale: f32) -> f32 {
    cjk_metrics(text, scale, weight_for_scale(scale)).2.height
}

pub fn width_bold(text: &str, scale: f32) -> f32 {
    cjk_metrics(text, scale, FontWeight::Bold).2.width
}

pub fn height_bold(text: &str, scale: f32) -> f32 {
    cjk_metrics(text, scale, FontWeight::Bold).2.height
}

pub fn label_shadow(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    draw_label_shadow_weighted(text, x, y, scale, color, weight_for_scale(scale));
}

pub fn label_bold_shadow(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    draw_label_shadow_weighted(text, x, y, scale, color, FontWeight::Bold);
}

pub fn label(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    draw_label_weighted(text, x, y, scale, color, weight_for_scale(scale));
}

pub fn label_bold(text: &str, x: f32, y: f32, scale: f32, color: Color) {
    draw_label_weighted(text, x, y, scale, color, FontWeight::Bold);
}

fn draw_label_shadow_weighted(
    text: &str,
    x: f32,
    y: f32,
    scale: f32,
    color: Color,
    weight: FontWeight,
) {
    let snap = RASTER_SCALE.get().max(1.0);
    // Crisp 1-to-2 physical pixel vertical drop shadow (never fractional muddy smear).
    let dy = ((0.55 * snap).round().max(1.0)) / snap;
    draw_label_weighted(
        text,
        x,
        y + dy,
        scale,
        Color::new(0.02, 0.03, 0.06, color.a * 0.62),
        weight,
    );
    draw_label_weighted(text, x, y, scale, color, weight);
}

fn draw_label_weighted(
    text: &str,
    x: f32,
    y: f32,
    scale: f32,
    color: Color,
    weight: FontWeight,
) {
    if text.is_empty() {
        return;
    }
    let (px, logical_per_px, dims) = cjk_metrics(text, scale, weight);
    let snap = RASTER_SCALE.get().max(1.0);
    let align = |point: f32| (point * snap).round() / snap;
    let left = align(x);
    let baseline = align(y + dims.offset_y);
    let exact_one_to_one = ((logical_per_px * snap) - 1.0).abs() <= 0.035;
    CACHE.with_borrow_mut(|cache| {
        let mut advance = 0.0f32;
        let mut prev = None;
        for c in text.chars() {
            let g = cache.glyph(c, px, weight);
            let m = g.metrics;
            let kern = prev
                .and_then(|a| cache.font_for(weight).horizontal_kern(a, c, px as f32))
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

    #[test]
    fn dual_weight_fonts_cover_infinity_and_core_symbols() {
        for bytes in [
            &include_bytes!("../assets/fonts/lantern-ui-sc.ttf")[..],
            &include_bytes!("../assets/fonts/lantern-ui-sc-bold.ttf")[..],
        ] {
            let font = fontdue::Font::from_bytes(bytes, Default::default()).unwrap();
            for ch in "灯下遗迹雾汀河谷∞×·°…—✓".chars() {
                assert_ne!(font.lookup_glyph_index(ch), 0, "missing {ch}");
            }
        }
    }
}
