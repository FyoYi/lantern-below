mod animation;
#[cfg(feature = "client")]
mod hydrogen;

pub use animation::{Footstep, HeroAnimation, HeroFrame};

use animation::FRAME_SIZE;
use crate::sim_math::*;
#[cfg(feature = "client")]
use macroquad::prelude::{DrawTextureParams, FilterMode, Image, ImageFormat, Texture2D, WHITE, draw_texture_ex};
use std::sync::OnceLock;

const FOOT_BASELINE: f32 = 37.0;
const RIGHT_ANCHOR_X: f32 = 25.0;
const SHEET_BYTES: &[u8] = include_bytes!("../assets/hero-animations/spritesheets/feiyu_all_sheet.png");
const GEMINI_BIG_BYTES: &[u8] =
    include_bytes!("../assets/hero-animations/spritesheets/gemini_big_sheet.png");
const GEMINI_SMALL_BYTES: &[u8] =
    include_bytes!("../assets/hero-animations/spritesheets/gemini_small_sheet.png");
const GPT_ASTRA_BYTES: &[u8] =
    include_bytes!("../assets/hero-animations/spritesheets/gpt_astra_sheet.png");
const MINIMAX_BYTES: &[u8] =
    include_bytes!("../assets/hero-animations/spritesheets/minimax_sheet.png");
const FRAME_DIM: usize = 40;
const SHEET_ROWS: usize = 5;
const SHEET_COLS: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeroSkin {
    #[default]
    Default,
    GeminiBig,
    GeminiSmall,
    GptAstra,
    MiniMax,
}

impl HeroSkin {
    pub const ALL: &'static [Self] = &[
        Self::Default,
        Self::GeminiBig,
        Self::GeminiSmall,
        Self::GptAstra,
        Self::MiniMax,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }

    pub fn prev(self) -> Self {
        let len = Self::ALL.len();
        Self::ALL[(self.index() + len - 1) % len]
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn label(self, language: crate::localization::Language) -> &'static str {
        match self {
            Self::Default => language.text("DeepSeek / Maid", "DeepSeek / 原版女仆"),
            Self::GeminiBig => language.text("Gemini / Neon", "Gemini / 霓虹"),
            Self::GeminiSmall => language.text("Gemini / Hydrogen", "Gemini / 氢"),
            Self::GptAstra => language.text("GPT / Astra", "GPT / 星芒"),
            Self::MiniMax => language.text("MiniMax / Antlers", "MiniMax / 鹿角"),
        }
    }

    /// Horizontal foot-center anchor in facing-right 40x40 frame coords.
    /// Aligns EVERY skin (`feiyu_all_sheet.png` feet at x=24.0; custom skins anchored at x=25.0 to give
    /// 25px of unobstructed left canvas room for billowing Run hair & cat tails!) so all characters' feet
    /// sit dead-center inside the ground ring in BOTH facing directions!
    pub fn right_anchor_x(self) -> f32 {
        match self {
            Self::Default => 24.0,
            Self::GeminiBig | Self::GeminiSmall | Self::GptAstra | Self::MiniMax => RIGHT_ANCHOR_X,
        }
    }

    /// Per-character visual weapon/throwable hand grip offset relative to canonical `GRIP_HEIGHT`.
    /// Pulls weapons inward toward chest center for a natural two-handed chibi carry while keeping
    /// every weapon type (hip-fire, ADS-up, shotgun, pistol) cleanly at chest level above the feet.
    pub fn grip_offset(self, facing_left: bool) -> Vec2 {
        let (fwd, dy) = match self {
            Self::Default => (-3.5, 0.0),
            Self::GeminiBig => (-3.5, 0.0),
            Self::GeminiSmall => (-4.5, 0.5),
            Self::GptAstra => (-3.0, -0.5),
            Self::MiniMax => (-3.5, 0.0),
        };
        vec2(if facing_left { -fwd } else { fwd }, dy)
    }

    /// Core body/head hit-contour crop `(min_x, max_x, min_y, max_y)` in facing-right 40x40 frame coords.
    /// Excludes purely decorative extremities (cat tails, tall deer antlers, far-left billowing hair tips)
    /// so every AI-chan has a fair, visually accurate body+head hitbox centered on `right_anchor_x = 25`.
    fn fair_hit_bounds(self) -> Option<(usize, usize, usize, usize)> {
        match self {
            Self::Default => None, // Preserve exact canonical feiyu hitbox
            Self::GeminiBig => Some((17, 34, 6, 37)),
            Self::GeminiSmall => Some((17, 34, 8, 37)),
            Self::GptAstra => Some((17, 34, 4, 37)),
            Self::MiniMax => Some((17, 34, 9, 37)),
        }
    }

    pub fn for_role(role: crate::editor::combat::Role) -> Self {
        match role {
            crate::editor::combat::Role::Author(pkg) => {
                let lower = pkg.to_ascii_lowercase();
                if lower.contains("gemini") {
                    if lower.contains("hydrogen")
                        || lower.contains("flash")
                        || lower.contains("mini")
                        || lower.contains("lite")
                        || lower.contains("small")
                    {
                        Self::GeminiSmall
                    } else {
                        Self::GeminiBig
                    }
                } else if lower.contains("gpt")
                    || lower.contains("codex")
                    || lower.contains("astra")
                {
                    Self::GptAstra
                } else if lower.contains("minimax") {
                    Self::MiniMax
                } else {
                    Self::Default
                }
            }
            _ => Self::Default,
        }
    }
}

#[derive(Clone, Copy)]
struct FrameMask {
    rows: [u64; FRAME_DIM],
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    non_empty: bool,
}

impl FrameMask {
    fn contains_near(&self, sx: f32, sy: f32, pad: f32) -> bool {
        let ix0 = (sx - pad).floor() as i32;
        let ix1 = (sx + pad).floor() as i32;
        let iy0 = (sy - pad).floor() as i32;
        let iy1 = (sy + pad).floor() as i32;
        let pad_sq = pad * pad;
        for py in iy0.max(0)..=iy1.min((FRAME_DIM - 1) as i32) {
            let row_bits = self.rows[py as usize];
            if row_bits == 0 {
                continue;
            }
            for px in ix0.max(0)..=ix1.min((FRAME_DIM - 1) as i32) {
                if (row_bits >> (px as u32)) & 1 == 0 {
                    continue;
                }
                let dx = sx - sx.clamp(px as f32, (px + 1) as f32);
                let dy = sy - sy.clamp(py as f32, (py + 1) as f32);
                if dx * dx + dy * dy <= pad_sq {
                    return true;
                }
            }
        }
        false
    }
}

fn decode_sheet_masks(sheet_bytes: &[u8]) -> [[FrameMask; SHEET_COLS]; SHEET_ROWS] {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(sheet_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().expect("valid hero spritesheet PNG");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .expect("decode hero spritesheet frame");
    let bytes = &buf[..info.buffer_size()];
    let stride_w = info.width as usize;
    let stride_h = info.height as usize;
    let channel_bytes = match info.bit_depth {
        png::BitDepth::Sixteen => 2,
        _ => 1,
    };
    let samples = info.color_type.samples();
    let bpp = samples * channel_bytes;

    let empty = FrameMask {
        rows: [0; FRAME_DIM],
        min_x: 0.0,
        max_x: 0.0,
        min_y: 0.0,
        max_y: 0.0,
        non_empty: false,
    };
    let mut grid = [[empty; SHEET_COLS]; SHEET_ROWS];

    for (row_idx, row_masks) in grid.iter_mut().enumerate() {
        for (col_idx, mask) in row_masks.iter_mut().enumerate() {
            let mut rows = [0u64; FRAME_DIM];
            let mut min_x = FRAME_DIM;
            let mut max_x = 0usize;
            let mut min_y = FRAME_DIM;
            let mut max_y = 0usize;
            let mut non_empty = false;

            for (py, row_bits) in rows.iter_mut().enumerate() {
                let sy = row_idx * FRAME_DIM + py;
                if sy >= stride_h {
                    continue;
                }
                let mut bits = 0u64;
                for px in 0..FRAME_DIM {
                    let sx = col_idx * FRAME_DIM + px;
                    if sx >= stride_w {
                        continue;
                    }
                    let off = (sy * stride_w + sx) * bpp;
                    let opaque = match info.color_type {
                        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha => {
                            let alpha_off = off + (samples - 1) * channel_bytes;
                            bytes[alpha_off] >= 16
                        }
                        _ => bytes[off..off + bpp].iter().any(|&v| v > 0),
                    };
                    if opaque {
                        bits |= 1u64 << (px as u32);
                        min_x = min_x.min(px);
                        max_x = max_x.max(px + 1);
                        min_y = min_y.min(py);
                        max_y = max_y.max(py + 1);
                        non_empty = true;
                    }
                }
                *row_bits = bits;
            }

            *mask = FrameMask {
                rows,
                min_x: min_x as f32,
                max_x: max_x as f32,
                min_y: min_y as f32,
                max_y: max_y as f32,
                non_empty,
            };
        }
    }
    grid
}

fn sprite_masks() -> &'static [[FrameMask; SHEET_COLS]; SHEET_ROWS] {
    static MASKS: OnceLock<[[FrameMask; SHEET_COLS]; SHEET_ROWS]> = OnceLock::new();
    MASKS.get_or_init(|| decode_sheet_masks(SHEET_BYTES))
}

fn trim_mask_to_fair_core(
    mut grid: [[FrameMask; SHEET_COLS]; SHEET_ROWS],
    bounds: (usize, usize, usize, usize),
) -> [[FrameMask; SHEET_COLS]; SHEET_ROWS] {
    let (cx0, cx1, cy0, cy1) = bounds;
    let mut x_mask = 0u64;
    for px in cx0..=cx1.min(FRAME_DIM - 1) {
        x_mask |= 1u64 << (px as u32);
    }
    for row in &mut grid {
        for mask in row {
            let mut min_x = FRAME_DIM;
            let mut max_x = 0usize;
            let mut min_y = FRAME_DIM;
            let mut max_y = 0usize;
            let mut non_empty = false;
            for py in 0..FRAME_DIM {
                if py < cy0 || py > cy1 {
                    mask.rows[py] = 0;
                    continue;
                }
                let bits = mask.rows[py] & x_mask;
                mask.rows[py] = bits;
                if bits != 0 {
                    for px in cx0..=cx1.min(FRAME_DIM - 1) {
                        if (bits >> (px as u32)) & 1 != 0 {
                            min_x = min_x.min(px);
                            max_x = max_x.max(px + 1);
                            min_y = min_y.min(py);
                            max_y = max_y.max(py + 1);
                            non_empty = true;
                        }
                    }
                }
            }
            mask.min_x = min_x as f32;
            mask.max_x = max_x as f32;
            mask.min_y = min_y as f32;
            mask.max_y = max_y as f32;
            mask.non_empty = non_empty;
        }
    }
    grid
}

fn skin_hit_masks(skin: HeroSkin) -> &'static [[FrameMask; SHEET_COLS]; SHEET_ROWS] {
    match skin {
        HeroSkin::Default => sprite_masks(),
        HeroSkin::GeminiBig => {
            static M: OnceLock<[[FrameMask; SHEET_COLS]; SHEET_ROWS]> = OnceLock::new();
            M.get_or_init(|| {
                let raw = decode_sheet_masks(GEMINI_BIG_BYTES);
                trim_mask_to_fair_core(raw, skin.fair_hit_bounds().unwrap())
            })
        }
        HeroSkin::GeminiSmall => {
            static M: OnceLock<[[FrameMask; SHEET_COLS]; SHEET_ROWS]> = OnceLock::new();
            M.get_or_init(|| {
                let raw = decode_sheet_masks(GEMINI_SMALL_BYTES);
                trim_mask_to_fair_core(raw, skin.fair_hit_bounds().unwrap())
            })
        }
        HeroSkin::GptAstra => {
            static M: OnceLock<[[FrameMask; SHEET_COLS]; SHEET_ROWS]> = OnceLock::new();
            M.get_or_init(|| {
                let raw = decode_sheet_masks(GPT_ASTRA_BYTES);
                trim_mask_to_fair_core(raw, skin.fair_hit_bounds().unwrap())
            })
        }
        HeroSkin::MiniMax => {
            static M: OnceLock<[[FrameMask; SHEET_COLS]; SHEET_ROWS]> = OnceLock::new();
            M.get_or_init(|| {
                let raw = decode_sheet_masks(MINIMAX_BYTES);
                trim_mask_to_fair_core(raw, skin.fair_hit_bounds().unwrap())
            })
        }
    }
}

fn frame_top_left(skin: HeroSkin, frame: HeroFrame, facing_left: bool, feet: Vec2) -> Vec2 {
    let right_anchor = skin.right_anchor_x();
    let anchor_x = if facing_left {
        FRAME_SIZE - right_anchor
    } else {
        right_anchor
    };
    vec2(
        feet.x - anchor_x,
        feet.y - FOOT_BASELINE - frame.lift + frame.squash,
    )
}

fn segment_aabb(a: Vec2, b: Vec2, min: Vec2, max: Vec2) -> Option<(f32, f32)> {
    let d = b - a;
    let mut tmin = 0.0f32;
    let mut tmax = 1.0f32;
    for (start, delta, bmin, bmax) in [(a.x, d.x, min.x, max.x), (a.y, d.y, min.y, max.y)] {
        if delta.abs() < 1e-6 {
            if start < bmin || start > bmax {
                return None;
            }
        } else {
            let inv = 1.0 / delta;
            let t1 = (bmin - start) * inv;
            let t2 = (bmax - start) * inv;
            tmin = tmin.max(t1.min(t2));
            tmax = tmax.min(t1.max(t2));
            if tmin > tmax {
                return None;
            }
        }
    }
    Some((tmin, tmax))
}

/// Checks if a bullet segment in visual-space (`world - Vec2::Y * bullet_height`) grazes any opaque pixel
/// of the rendered sprite frame (accounting for skin, facing, lift, and squash) while moving `prev_feet -> curr_feet`.
#[allow(clippy::too_many_arguments)]
pub fn frame_contour_hit_fraction_skin(
    skin: HeroSkin,
    frame: HeroFrame,
    facing_left: bool,
    prev_feet: Vec2,
    curr_feet: Vec2,
    seg_from_visual: Vec2,
    seg_to_visual: Vec2,
    pad: f32,
) -> Option<f32> {
    let row = (frame.row as usize).min(SHEET_ROWS - 1);
    let col = usize::from(frame.column).min(SHEET_COLS - 1);
    let mask = &skin_hit_masks(skin)[row][col];
    if !mask.non_empty {
        return None;
    }

    let dest_h = (FRAME_SIZE - frame.squash).max(1.0);
    let r0 = seg_from_visual - frame_top_left(skin, frame, facing_left, prev_feet);
    let r1 = seg_to_visual - frame_top_left(skin, frame, facing_left, curr_feet);

    let (bx0, bx1) = if facing_left {
        (FRAME_SIZE - mask.max_x, FRAME_SIZE - mask.min_x)
    } else {
        (mask.min_x, mask.max_x)
    };
    let y_scale = dest_h / FRAME_SIZE;
    let by0 = mask.min_y * y_scale;
    let by1 = mask.max_y * y_scale;

    let (t0, t1) = segment_aabb(
        r0,
        r1,
        vec2(bx0 - pad, by0 - pad),
        vec2(bx1 + pad, by1 + pad),
    )?;

    let span_len = r0.distance(r1) * (t1 - t0).max(0.0);
    let steps = (span_len / 0.5).ceil().max(1.0) as usize;
    for step in 0..=steps {
        let frac = t0 + (t1 - t0) * (step as f32 / steps as f32);
        let local = r0.lerp(r1, frac);
        let sx = if facing_left {
            FRAME_SIZE - 1e-3 - local.x
        } else {
            local.x
        };
        let sy = local.y / y_scale;
        if mask.contains_near(sx, sy, pad) {
            return Some(frac);
        }
    }
    None
}

#[allow(dead_code)]
pub fn frame_contour_hit_fraction(
    frame: HeroFrame,
    facing_left: bool,
    prev_feet: Vec2,
    curr_feet: Vec2,
    seg_from_visual: Vec2,
    seg_to_visual: Vec2,
    pad: f32,
) -> Option<f32> {
    frame_contour_hit_fraction_skin(
        HeroSkin::Default,
        frame,
        facing_left,
        prev_feet,
        curr_feet,
        seg_from_visual,
        seg_to_visual,
        pad,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn contour_hit_fraction_skin(
    skin: HeroSkin,
    animation: &HeroAnimation,
    facing_left: bool,
    prev_feet: Vec2,
    curr_feet: Vec2,
    seg_from_visual: Vec2,
    seg_to_visual: Vec2,
    pad: f32,
) -> Option<f32> {
    frame_contour_hit_fraction_skin(
        skin,
        animation.frame(),
        facing_left,
        prev_feet,
        curr_feet,
        seg_from_visual,
        seg_to_visual,
        pad,
    )
}

#[allow(dead_code)]
pub fn contour_hit_fraction(
    animation: &HeroAnimation,
    facing_left: bool,
    prev_feet: Vec2,
    curr_feet: Vec2,
    seg_from_visual: Vec2,
    seg_to_visual: Vec2,
    pad: f32,
) -> Option<f32> {
    contour_hit_fraction_skin(
        HeroSkin::Default,
        animation,
        facing_left,
        prev_feet,
        curr_feet,
        seg_from_visual,
        seg_to_visual,
        pad,
    )
}

#[cfg(feature = "client")]
struct HeroSpriteSet {
    sheet: Texture2D,
    outline: Texture2D,
}

#[cfg(feature = "client")]
impl HeroSpriteSet {
    fn from_png_bytes(bytes: &[u8], masks: &[[FrameMask; SHEET_COLS]; SHEET_ROWS]) -> Self {
        let sheet = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
        Self::with_outline(sheet, masks)
    }

    fn with_outline(sheet: Texture2D, masks: &[[FrameMask; SHEET_COLS]; SHEET_ROWS]) -> Self {
        sheet.set_filter(FilterMode::Nearest);

        let mut outline_img = Image::gen_image_color(
            (SHEET_COLS * FRAME_DIM) as u16,
            (SHEET_ROWS * FRAME_DIM) as u16,
            Color::new(0.0, 0.0, 0.0, 0.0),
        );
        for (row_idx, row_masks) in masks.iter().enumerate() {
            for (col_idx, mask) in row_masks.iter().enumerate() {
                if !mask.non_empty {
                    continue;
                }
                for py in 0..FRAME_DIM {
                    for px in 0..FRAME_DIM {
                        if (mask.rows[py] >> (px as u32)) & 1 != 0 {
                            continue;
                        }
                        let mut adj = false;
                        if px > 0 && ((mask.rows[py] >> ((px - 1) as u32)) & 1 != 0) {
                            adj = true;
                        } else if px + 1 < FRAME_DIM
                            && ((mask.rows[py] >> ((px + 1) as u32)) & 1 != 0)
                        {
                            adj = true;
                        } else if py > 0 && ((mask.rows[py - 1] >> (px as u32)) & 1 != 0) {
                            adj = true;
                        } else if py + 1 < FRAME_DIM
                            && ((mask.rows[py + 1] >> (px as u32)) & 1 != 0)
                        {
                            adj = true;
                        }
                        if adj {
                            outline_img.set_pixel(
                                (col_idx * FRAME_DIM + px) as u32,
                                (row_idx * FRAME_DIM + py) as u32,
                                WHITE,
                            );
                        }
                    }
                }
            }
        }
        let outline = Texture2D::from_image(&outline_img);
        outline.set_filter(FilterMode::Nearest);
        Self { sheet, outline }
    }

    fn load_embedded(bytes: &[u8]) -> Self {
        let masks = decode_sheet_masks(bytes);
        Self::from_png_bytes(bytes, &masks)
    }
}

#[cfg(feature = "client")]
pub struct HeroArt {
    default: HeroSpriteSet,
    gemini_big: HeroSpriteSet,
    gemini_small: HeroSpriteSet,
    gpt_astra: HeroSpriteSet,
    minimax: HeroSpriteSet,
}

#[cfg(feature = "client")]
impl HeroArt {
    pub fn load() -> Self {
        Self {
            default: HeroSpriteSet::from_png_bytes(SHEET_BYTES, sprite_masks()),
            gemini_big: HeroSpriteSet::load_embedded(GEMINI_BIG_BYTES),
            gemini_small: hydrogen::load(),
            gpt_astra: HeroSpriteSet::load_embedded(GPT_ASTRA_BYTES),
            minimax: HeroSpriteSet::load_embedded(MINIMAX_BYTES),
        }
    }

    fn set_for(&self, skin: HeroSkin) -> &HeroSpriteSet {
        match skin {
            HeroSkin::Default => &self.default,
            HeroSkin::GeminiBig => &self.gemini_big,
            HeroSkin::GeminiSmall => &self.gemini_small,
            HeroSkin::GptAstra => &self.gpt_astra,
            HeroSkin::MiniMax => &self.minimax,
        }
    }

    pub fn stage(&self,skin:HeroSkin,anim:&HeroAnimation,feet:Vec2,scale:f32){
        let mut frame=anim.frame();if anim.blink(){frame.column=0;}
        let origin=feet+frame_top_left(skin,frame,false,Vec2::ZERO)*scale;
        draw_texture_ex(&self.set_for(skin).sheet,origin.x,origin.y,WHITE,DrawTextureParams{
            source:Some(Rect::new(frame.column as f32*FRAME_SIZE,frame.row as u8 as f32*FRAME_SIZE,FRAME_SIZE,FRAME_SIZE)),
            dest_size:Some(vec2(FRAME_SIZE,FRAME_SIZE-frame.squash)*scale),..Default::default()
        });
        // Idle sheets animate cloth and hair. Closed lids align with column zero.
        if anim.blink(){
            let (x,y,w,r,rw,tone)=match skin{
                HeroSkin::Default=>(21.,19.,3.,29.,2.,color_u8!(251,235,244,255)),
                HeroSkin::GeminiBig=>(21.,18.,3.,29.,2.,color_u8!(255,233,223,255)),
                HeroSkin::GeminiSmall=>(22.,19.,4.,29.,2.,color_u8!(255,228,208,255)),
                HeroSkin::GptAstra=>(23.,14.,3.,30.,2.,color_u8!(255,231,215,255)),
                HeroSkin::MiniMax=>(22.,19.,3.,29.,2.,color_u8!(253,229,211,255))
            };
            for(left,n) in [(x,w),(r,rw)]{
                let p=origin+vec2(left,y)*scale;
                macroquad::prelude::draw_rectangle(p.x,p.y,n*scale,if skin==HeroSkin::Default||skin==HeroSkin::MiniMax{3.*scale}else{4.*scale},tone);
                macroquad::prelude::draw_rectangle(p.x,p.y+2.*scale,n*scale,scale,color_u8!(69,39,57,255));
            }
        }
    }
    fn draw_layer(
        &self,
        skin: HeroSkin,
        tex: &Texture2D,
        animation: &HeroAnimation,
        feet: Vec2,
        facing_left: bool,
        tint: Color,
        submerge: f32,
    ) {
        let frame = animation.frame();
        let top_left = frame_top_left(skin, frame, facing_left, feet);
        let full_h = FRAME_SIZE - frame.squash;
        let clip_h = if submerge > 0.0 {
            (feet.y - submerge - top_left.y).clamp(1.0, full_h)
        } else {
            full_h
        };
        let src_h = if submerge > 0.0 {
            (clip_h * FRAME_SIZE / full_h).clamp(1.0, FRAME_SIZE)
        } else {
            FRAME_SIZE
        };
        draw_texture_ex(
            tex,
            top_left.x,
            top_left.y,
            tint,
            DrawTextureParams {
                source: Some(Rect::new(
                    f32::from(frame.column) * FRAME_SIZE,
                    f32::from(frame.row as u8) * FRAME_SIZE,
                    FRAME_SIZE,
                    src_h,
                )),
                dest_size: Some(vec2(FRAME_SIZE, clip_h)),
                flip_x: facing_left,
                ..Default::default()
            },
        );
    }

    #[allow(dead_code)]
    pub fn draw(&self, animation: &HeroAnimation, feet: Vec2, facing_left: bool, tint: Color) {
        self.draw_skin(HeroSkin::Default, animation, feet, facing_left, tint);
    }

    pub fn draw_skin(
        &self,
        skin: HeroSkin,
        animation: &HeroAnimation,
        feet: Vec2,
        facing_left: bool,
        tint: Color,
    ) {
        self.draw_layer(
            skin,
            &self.set_for(skin).sheet,
            animation,
            feet,
            facing_left,
            tint,
            0.0,
        );
    }

    pub fn wade(&self, skin: HeroSkin, anim: &HeroAnimation, pos: Vec2, left: bool, tint: Color) {
        self.wade_depth(skin, anim, pos, left, tint, 10.0);
    }

    pub fn wade_depth(
        &self,
        skin: HeroSkin,
        anim: &HeroAnimation,
        pos: Vec2,
        left: bool,
        tint: Color,
        depth: f32,
    ) {
        self.draw_layer(
            skin,
            &self.set_for(skin).sheet,
            anim,
            pos,
            left,
            tint,
            depth.max(0.0),
        );
    }
    pub fn draw_airborne_skin(
        &self,
        skin: HeroSkin,
        row: u8,
        col: u8,
        feet: Vec2,
        facing_left: bool,
        rotation: f32,
        scale: Vec2,
        rim_tint: Option<Color>,
    ) {
        let clip = match row {
            1 => animation::Clip::Walk,
            2 => animation::Clip::Run,
            3 => animation::Clip::Start,
            4 => animation::Clip::Stop,
            _ => animation::Clip::Idle,
        };
        let col = col.min((SHEET_COLS - 1) as u8);
        let anchor_x = if facing_left {
            FRAME_SIZE - skin.right_anchor_x()
        } else {
            skin.right_anchor_x()
        };
        let dest = vec2(FRAME_SIZE * scale.x, FRAME_SIZE * scale.y);
        let top_left = vec2(feet.x - anchor_x * scale.x, feet.y - FOOT_BASELINE * scale.y);
        let pivot = vec2(feet.x, feet.y - 14.0 * scale.y);
        let src = Rect::new(
            f32::from(col) * FRAME_SIZE,
            f32::from(clip as u8) * FRAME_SIZE,
            FRAME_SIZE,
            FRAME_SIZE,
        );
        let set = self.set_for(skin);
        if let Some(rim) = rim_tint {
            draw_texture_ex(
                &set.outline,
                top_left.x,
                top_left.y,
                rim,
                DrawTextureParams {
                    source: Some(src),
                    dest_size: Some(dest),
                    flip_x: facing_left,
                    rotation,
                    pivot: Some(pivot),
                    ..Default::default()
                },
            );
        }
        draw_texture_ex(
            &set.sheet,
            top_left.x,
            top_left.y,
            WHITE,
            DrawTextureParams {
                source: Some(src),
                dest_size: Some(dest),
                flip_x: facing_left,
                rotation,
                pivot: Some(pivot),
                ..Default::default()
            },
        );
    }

    pub fn draw_frame_skin(
        &self,
        skin: HeroSkin,
        row: u8,
        col: u8,
        feet: Vec2,
        facing_left: bool,
        tint: Color,
    ) {
        let clip = match row {
            1 => animation::Clip::Walk,
            2 => animation::Clip::Run,
            3 => animation::Clip::Start,
            4 => animation::Clip::Stop,
            _ => animation::Clip::Idle,
        };
        let frame = HeroFrame {
            row: clip,
            column: col.min((SHEET_COLS - 1) as u8),
            lift: 0.0,
            squash: 0.0,
        };
        let top_left = frame_top_left(skin, frame, facing_left, feet);
        draw_texture_ex(
            &self.set_for(skin).sheet,
            top_left.x,
            top_left.y,
            tint,
            DrawTextureParams {
                source: Some(Rect::new(
                    f32::from(frame.column) * FRAME_SIZE,
                    f32::from(frame.row as u8) * FRAME_SIZE,
                    FRAME_SIZE,
                    FRAME_SIZE,
                )),
                dest_size: Some(vec2(FRAME_SIZE, FRAME_SIZE)),
                flip_x: facing_left,
                ..Default::default()
            },
        );
    }

    #[allow(dead_code)]
    pub fn draw_outline(
        &self,
        animation: &HeroAnimation,
        feet: Vec2,
        facing_left: bool,
        color: Color,
    ) {
        self.draw_outline_skin(HeroSkin::Default, animation, feet, facing_left, color);
    }

    pub fn draw_outline_skin(
        &self,
        skin: HeroSkin,
        animation: &HeroAnimation,
        feet: Vec2,
        facing_left: bool,
        color: Color,
    ) {
        self.draw_layer(
            skin,
            &self.set_for(skin).outline,
            animation,
            feet,
            facing_left,
            color,
            0.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_contour_grazes_head_and_edges_while_ignoring_empty_corners() {
        let anim = HeroAnimation::default();
        let feet = vec2(200.0, 200.0);
        // Aiming through head region (~28px above feet) should hit the sprite mask.
        let head_hit = contour_hit_fraction(
            &anim,
            false,
            feet,
            feet,
            vec2(170.0, feet.y - 26.0),
            vec2(230.0, feet.y - 26.0),
            0.75,
        );
        assert!(head_hit.is_some(), "bullet grazing head silhouette should hit");

        // Passing far above hat top (42px above feet) should cleanly miss.
        let sky_miss = contour_hit_fraction(
            &anim,
            false,
            feet,
            feet,
            vec2(170.0, feet.y - 42.0),
            vec2(230.0, feet.y - 42.0),
            0.75,
        );
        assert!(sky_miss.is_none());

        // Passing below feet should miss.
        let floor_miss = contour_hit_fraction(
            &anim,
            false,
            feet,
            feet,
            vec2(170.0, feet.y + 8.0),
            vec2(230.0, feet.y + 8.0),
            0.75,
        );
        assert!(floor_miss.is_none());
    }

    #[test]
    fn custom_skins_hit_core_body_and_ignore_decorative_tails_or_antlers() {
        let anim = HeroAnimation::default();
        let feet = vec2(200.0, 200.0);

        for &skin in HeroSkin::ALL {
            let core_hit = contour_hit_fraction_skin(
                skin,
                &anim,
                false,
                feet,
                feet,
                vec2(170.0, feet.y - 16.0),
                vec2(230.0, feet.y - 16.0),
                0.75,
            );
            assert!(
                core_hit.is_some(),
                "{skin:?} should register a bullet passing through core body/head"
            );
        }

        // MiniMax's tall deer antlers (y < 9 in 40x40 frame, i.e., >= 29px above feet baseline 37)
        // and far-left trailing ribbon (x < 13) should NOT unfairly count as hits.
        let antler_miss = contour_hit_fraction_skin(
            HeroSkin::MiniMax,
            &anim,
            false,
            feet,
            feet,
            vec2(170.0, feet.y - 34.0),
            vec2(230.0, feet.y - 34.0),
            0.5,
        );
        assert!(
            antler_miss.is_none(),
            "MiniMax tall antler tip should not enlarge vertical hitbox"
        );

        let ribbon_miss = contour_hit_fraction_skin(
            HeroSkin::MiniMax,
            &anim,
            false,
            feet,
            feet,
            vec2(feet.x - 16.0, feet.y - 24.0),
            vec2(feet.x - 16.0, feet.y),
            0.5,
        );
        assert!(
            ribbon_miss.is_none(),
            "MiniMax far-left ribbon should not enlarge horizontal hitbox"
        );

        // Gemini cat tails extending far left (x < 13, i.e. <= feet.x - 8 in facing-right frame)
        // should NOT unfairly count as hits.
        for skin in [HeroSkin::GeminiBig, HeroSkin::GeminiSmall] {
            let tail_miss = contour_hit_fraction_skin(
                skin,
                &anim,
                false,
                feet,
                feet,
                vec2(feet.x - 15.0, feet.y - 10.0),
                vec2(feet.x - 15.0, feet.y - 1.0),
                0.5,
            );
            assert!(
                tail_miss.is_none(),
                "{skin:?} far-left tail tip should not count as a hit"
            );
        }
    }
}
