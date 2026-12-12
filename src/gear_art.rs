use macroquad::prelude::*;

use crate::ammo::AmmoCaliber;
use crate::armor::ArmorLevel;
use crate::attachments::AttachmentKind;
use crate::inventory::BackpackKind;

const PIXEL_DIM: u16 = 24;

pub struct GearSprites {
    armor: [Texture2D; 3],
    backpacks: [Texture2D; 3],
    ammo: [Texture2D; 5],
    attachments: [Texture2D; 2],
}

impl GearSprites {
    pub fn load() -> Self {
        let armor = [
            texture_from_image(&build_armor_image(ArmorLevel::Lv1)),
            texture_from_image(&build_armor_image(ArmorLevel::Lv2)),
            texture_from_image(&build_armor_image(ArmorLevel::Lv3)),
        ];
        let backpacks = [
            texture_from_image(&build_backpack_image(BackpackKind::Lv1)),
            texture_from_image(&build_backpack_image(BackpackKind::Lv2)),
            texture_from_image(&build_backpack_image(BackpackKind::Lv3)),
        ];
        let ammo = [
            texture_from_image(&build_ammo_image(AmmoCaliber::Mm9)),
            texture_from_image(&build_ammo_image(AmmoCaliber::Mm556)),
            texture_from_image(&build_ammo_image(AmmoCaliber::Mm762)),
            texture_from_image(&build_ammo_image(AmmoCaliber::Gauge12)),
            texture_from_image(&build_ammo_image(AmmoCaliber::Bolt)),
        ];
        let attachments = [
            texture_from_image(&build_attachment_image(AttachmentKind::MuzzleBrake)),
            texture_from_image(&build_attachment_image(AttachmentKind::VerticalGrip)),
        ];
        Self {
            armor,
            backpacks,
            ammo,
            attachments,
        }
    }

    pub fn draw_armor(&self, level: ArmorLevel, center: Vec2, bounds: Vec2, tint: Color) {
        let idx = match level {
            ArmorLevel::None => return,
            ArmorLevel::Lv1 => 0,
            ArmorLevel::Lv2 => 1,
            ArmorLevel::Lv3 => 2,
        };
        draw_fitted_texture(&self.armor[idx], center, bounds, tint);
    }

    pub fn draw_backpack(&self, kind: BackpackKind, center: Vec2, bounds: Vec2, tint: Color) {
        draw_fitted_texture(&self.backpacks[kind.index()], center, bounds, tint);
    }

    pub fn draw_ammo(&self, caliber: AmmoCaliber, center: Vec2, bounds: Vec2, tint: Color) {
        draw_fitted_texture(&self.ammo[caliber.index()], center, bounds, tint);
    }

    pub fn draw_attachment(
        &self,
        attachment: AttachmentKind,
        center: Vec2,
        bounds: Vec2,
        tint: Color,
    ) {
        draw_fitted_texture(&self.attachments[attachment.index()], center, bounds, tint);
    }
}

fn texture_from_image(image: &Image) -> Texture2D {
    let tex = Texture2D::from_image(image);
    tex.set_filter(FilterMode::Nearest);
    tex
}

fn draw_fitted_texture(texture: &Texture2D, center: Vec2, bounds: Vec2, tint: Color) {
    let raw = (bounds / texture.size()).min_element();
    let size = (texture.size() * raw).round().max(Vec2::ONE);
    let corner = (center - size * 0.5).round();
    draw_texture_ex(
        texture,
        corner.x,
        corner.y,
        tint,
        DrawTextureParams {
            dest_size: Some(size),
            ..Default::default()
        },
    );
}

fn paint(img: &mut Image, x: i32, y: i32, col: Color) {
    if x >= 0 && y >= 0 && x < i32::from(PIXEL_DIM) && y < i32::from(PIXEL_DIM) {
        img.set_pixel(x as u32, y as u32, col);
    }
}

fn fill_rect(img: &mut Image, x: i32, y: i32, w: i32, h: i32, col: Color) {
    for py in y..y + h {
        for px in x..x + w {
            paint(img, px, py, col);
        }
    }
}

fn outline_image(mut body: Image) -> Image {
    let w = i32::from(PIXEL_DIM);
    let h = i32::from(PIXEL_DIM);
    let outline = color_u8!(12, 16, 24, 255);
    let snapshot = body.clone();
    for y in 0..h {
        for x in 0..w {
            if snapshot.get_pixel(x as u32, y as u32).a > 0.0 {
                continue;
            }
            let touches = [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().any(|(dx, dy)| {
                let nx = x + dx;
                let ny = y + dy;
                nx >= 0
                    && ny >= 0
                    && nx < w
                    && ny < h
                    && snapshot.get_pixel(nx as u32, ny as u32).a > 0.0
            });
            if touches {
                body.set_pixel(x as u32, y as u32, outline);
            }
        }
    }
    body
}

fn build_armor_image(level: ArmorLevel) -> Image {
    let mut img = Image::gen_image_color(PIXEL_DIM, PIXEL_DIM, BLANK);
    let (base, dark, hi, trim) = match level {
        ArmorLevel::Lv1 => (
            color_u8!(146, 164, 182, 255),
            color_u8!(88, 104, 122, 255),
            color_u8!(198, 214, 226, 255),
            color_u8!(182, 198, 212, 255),
        ),
        ArmorLevel::Lv2 => (
            color_u8!(66, 134, 162, 255),
            color_u8!(38, 84, 108, 255),
            color_u8!(114, 202, 228, 255),
            color_u8!(102, 198, 228, 255),
        ),
        ArmorLevel::Lv3 | ArmorLevel::None => (
            color_u8!(72, 82, 66, 255),
            color_u8!(44, 52, 42, 255),
            color_u8!(122, 136, 108, 255),
            color_u8!(242, 196, 98, 255),
        ),
    };
    let strap = color_u8!(38, 46, 56, 255);

    // Shoulder straps
    fill_rect(&mut img, 5, 2, 4, 5, base);
    fill_rect(&mut img, 15, 2, 4, 5, base);
    fill_rect(&mut img, 6, 2, 2, 3, hi);
    fill_rect(&mut img, 16, 2, 2, 3, hi);

    // Main torso armor shell
    fill_rect(&mut img, 4, 6, 16, 14, base);
    fill_rect(&mut img, 3, 9, 18, 9, base);
    fill_rect(&mut img, 4, 17, 16, 3, dark);
    fill_rect(&mut img, 17, 9, 3, 9, dark);

    // SAPI front plate bevel
    fill_rect(&mut img, 7, 8, 10, 8, hi);
    fill_rect(&mut img, 8, 9, 8, 6, base);
    fill_rect(&mut img, 8, 9, 8, 1, trim);

    match level {
        ArmorLevel::Lv1 => {
            fill_rect(&mut img, 5, 13, 14, 1, strap);
            fill_rect(&mut img, 5, 16, 14, 1, strap);
        }
        ArmorLevel::Lv2 => {
            fill_rect(&mut img, 6, 13, 12, 2, strap);
            fill_rect(&mut img, 6, 16, 12, 2, dark);
            fill_rect(&mut img, 9, 13, 6, 4, trim);
            fill_rect(&mut img, 10, 14, 4, 2, dark);
        }
        ArmorLevel::Lv3 | ArmorLevel::None => {
            // Collar guard + shoulder pauldrons + groin flap
            fill_rect(&mut img, 8, 4, 8, 3, dark);
            fill_rect(&mut img, 9, 5, 6, 2, trim);
            fill_rect(&mut img, 2, 5, 4, 5, dark);
            fill_rect(&mut img, 18, 5, 4, 5, dark);
            fill_rect(&mut img, 2, 6, 2, 2, trim);
            fill_rect(&mut img, 20, 6, 2, 2, trim);
            fill_rect(&mut img, 6, 12, 12, 1, strap);
            fill_rect(&mut img, 6, 15, 12, 1, strap);
            fill_rect(&mut img, 8, 19, 8, 3, dark);
            fill_rect(&mut img, 9, 20, 6, 1, trim);
        }
    }

    outline_image(img)
}

fn build_backpack_image(kind: BackpackKind) -> Image {
    let mut img = Image::gen_image_color(PIXEL_DIM, PIXEL_DIM, BLANK);
    let (base, mid, dark, accent) = match kind {
        BackpackKind::Lv1 => (
            color_u8!(176, 150, 108, 255),
            color_u8!(202, 176, 132, 255),
            color_u8!(114, 94, 64, 255),
            color_u8!(56, 62, 70, 255),
        ),
        BackpackKind::Lv2 => (
            color_u8!(86, 114, 70, 255),
            color_u8!(112, 144, 92, 255),
            color_u8!(52, 72, 42, 255),
            color_u8!(210, 178, 96, 255),
        ),
        BackpackKind::Lv3 => (
            color_u8!(58, 76, 98, 255),
            color_u8!(82, 106, 132, 255),
            color_u8!(34, 46, 62, 255),
            color_u8!(242, 196, 98, 255),
        ),
    };

    // Grab handle
    fill_rect(&mut img, 9, 2, 6, 2, accent);

    match kind {
        BackpackKind::Lv1 => {
            fill_rect(&mut img, 6, 4, 12, 16, base);
            fill_rect(&mut img, 7, 5, 10, 6, mid);
            fill_rect(&mut img, 7, 12, 10, 6, mid);
            fill_rect(&mut img, 6, 18, 12, 2, dark);
            fill_rect(&mut img, 8, 13, 8, 1, accent);
        }
        BackpackKind::Lv2 => {
            fill_rect(&mut img, 5, 4, 14, 17, base);
            fill_rect(&mut img, 3, 8, 2, 10, dark);
            fill_rect(&mut img, 19, 8, 2, 10, dark);
            fill_rect(&mut img, 6, 5, 12, 5, mid);
            fill_rect(&mut img, 6, 11, 12, 7, mid);
            fill_rect(&mut img, 5, 18, 14, 3, dark);
            fill_rect(&mut img, 8, 9, 2, 3, accent);
            fill_rect(&mut img, 14, 9, 2, 3, accent);
        }
        BackpackKind::Lv3 => {
            // Heavy frame rails + hood + dual side pods + lower sleeping roll
            fill_rect(&mut img, 4, 3, 16, 18, base);
            fill_rect(&mut img, 2, 6, 3, 12, dark);
            fill_rect(&mut img, 19, 6, 3, 12, dark);
            fill_rect(&mut img, 5, 4, 14, 4, mid);
            fill_rect(&mut img, 6, 9, 12, 8, mid);
            fill_rect(&mut img, 6, 18, 12, 4, dark);
            fill_rect(&mut img, 7, 19, 10, 2, color_u8!(102, 198, 228, 255));
            fill_rect(&mut img, 7, 7, 2, 4, accent);
            fill_rect(&mut img, 15, 7, 2, 4, accent);
        }
    }

    outline_image(img)
}

fn build_ammo_image(caliber: AmmoCaliber) -> Image {
    let mut img = Image::gen_image_color(PIXEL_DIM, PIXEL_DIM, Color::new(0.0, 0.0, 0.0, 0.0));
    let brass = color_u8!(222, 184, 88, 255);
    let brass_dark = color_u8!(158, 122, 46, 255);
    let copper = color_u8!(202, 118, 68, 255);
    let box_dark = color_u8!(48, 52, 58, 255);
    let box_mid = color_u8!(74, 80, 88, 255);

    match caliber {
        AmmoCaliber::Mm9 => {
            // Compact 9x19mm cardboard box + 3 visible brass-cased rounds
            fill_rect(&mut img, 5, 9, 14, 11, box_dark);
            fill_rect(&mut img, 6, 10, 12, 9, box_mid);
            fill_rect(&mut img, 6, 13, 12, 2, color_u8!(224, 184, 72, 255));
            for x in [7, 11, 15] {
                fill_rect(&mut img, x, 5, 2, 4, brass);
                fill_rect(&mut img, x, 4, 2, 1, copper);
                fill_rect(&mut img, x, 8, 2, 1, brass_dark);
            }
        }
        AmmoCaliber::Mm556 => {
            // Tall NATO green carton + 3 bottlenecked spitzer cartridges
            let olive = color_u8!(68, 110, 74, 255);
            let olive_lit = color_u8!(98, 156, 104, 255);
            fill_rect(&mut img, 5, 10, 14, 10, olive);
            fill_rect(&mut img, 6, 11, 12, 8, olive_lit);
            fill_rect(&mut img, 6, 14, 12, 2, color_u8!(108, 214, 136, 255));
            for x in [7, 11, 15] {
                fill_rect(&mut img, x, 6, 2, 4, brass);
                fill_rect(&mut img, x, 4, 2, 2, copper);
                paint(&mut img, x, 3, color_u8!(92, 198, 108, 255));
            }
        }
        AmmoCaliber::Mm762 => {
            // Heavy 7.62x51mm long rifle rounds in bronze-trimmed box
            fill_rect(&mut img, 4, 11, 16, 9, box_dark);
            fill_rect(&mut img, 5, 12, 14, 7, color_u8!(110, 82, 54, 255));
            fill_rect(&mut img, 5, 15, 14, 2, color_u8!(224, 142, 68, 255));
            for x in [6, 11, 16] {
                fill_rect(&mut img, x, 5, 2, 6, brass);
                fill_rect(&mut img, x, 3, 2, 2, copper);
                paint(&mut img, x, 2, color_u8!(242, 198, 124, 255));
                fill_rect(&mut img, x, 10, 2, 1, brass_dark);
            }
        }
        AmmoCaliber::Gauge12 => {
            // Crimson ribbed 12-gauge shells with heavy brass rims
            let red = color_u8!(196, 54, 52, 255);
            let red_lit = color_u8!(230, 84, 78, 255);
            fill_rect(&mut img, 5, 12, 14, 8, box_dark);
            fill_rect(&mut img, 6, 13, 12, 6, color_u8!(118, 42, 44, 255));
            for x in [6, 10, 14] {
                fill_rect(&mut img, x, 5, 3, 5, red);
                fill_rect(&mut img, x + 1, 5, 1, 5, red_lit);
                fill_rect(&mut img, x, 10, 3, 2, brass);
                fill_rect(&mut img, x, 4, 3, 1, color_u8!(234, 224, 198, 255));
            }
        }
        AmmoCaliber::Bolt => {
            // Carbon crossbow bolts with steel broadheads and cyan fletching
            let shaft = color_u8!(56, 62, 72, 255);
            let fletch = color_u8!(98, 206, 232, 255);
            let tip = color_u8!(214, 224, 236, 255);
            fill_rect(&mut img, 5, 13, 14, 7, box_dark);
            fill_rect(&mut img, 6, 14, 12, 5, color_u8!(46, 78, 96, 255));
            for x in [7, 11, 15] {
                fill_rect(&mut img, x, 5, 2, 8, shaft);
                fill_rect(&mut img, x, 3, 2, 2, tip);
                paint(&mut img, x.saturating_sub(1), 4, tip);
                paint(&mut img, x + 2, 4, tip);
                fill_rect(&mut img, x.saturating_sub(1), 10, 4, 2, fletch);
            }
        }
    }

    outline_image(img)
}

fn build_attachment_image(kind: AttachmentKind) -> Image {
    let mut img = Image::gen_image_color(PIXEL_DIM, PIXEL_DIM, Color::new(0.0, 0.0, 0.0, 0.0));
    let steel = color_u8!(88, 96, 108, 255);
    let steel_dark = color_u8!(46, 52, 62, 255);
    let steel_lit = color_u8!(144, 156, 174, 255);

    match kind {
        AttachmentKind::MuzzleBrake => {
            let bronze = color_u8!(216, 176, 86, 255);
            // Threaded mounting collar on left
            fill_rect(&mut img, 4, 9, 4, 6, steel_dark);
            fill_rect(&mut img, 5, 10, 2, 4, bronze);
            // Machined compensator block with dual upper/lower port baffles
            fill_rect(&mut img, 8, 8, 12, 8, steel);
            fill_rect(&mut img, 8, 8, 12, 2, steel_lit);
            fill_rect(&mut img, 8, 14, 12, 2, steel_dark);
            // Three milled gas baffle slots
            for x in [10, 13, 16] {
                fill_rect(&mut img, x, 9, 2, 6, color_u8!(26, 30, 38, 255));
                paint(&mut img, x, 11, bronze);
            }
            // Bore exit
            fill_rect(&mut img, 19, 10, 2, 4, steel_dark);
        }
        AttachmentKind::VerticalGrip => {
            let polymer = color_u8!(64, 72, 82, 255);
            let polymer_lit = color_u8!(98, 108, 122, 255);
            let accent = color_u8!(108, 206, 162, 255);
            // Picatinny rail mount + quick-detach clamp
            fill_rect(&mut img, 6, 4, 12, 3, steel);
            fill_rect(&mut img, 7, 4, 10, 1, steel_lit);
            fill_rect(&mut img, 15, 5, 3, 2, accent);
            // Tapered grip collar
            fill_rect(&mut img, 8, 7, 8, 3, steel_dark);
            // Knurled vertical body + rounded base cap
            fill_rect(&mut img, 9, 10, 6, 10, polymer);
            fill_rect(&mut img, 10, 10, 2, 9, polymer_lit);
            for y in [12, 15, 18] {
                fill_rect(&mut img, 9, y, 6, 1, steel_dark);
            }
            fill_rect(&mut img, 8, 20, 8, 2, steel_dark);
        }
    }

    outline_image(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_gear_pixel_sprites_are_non_empty_with_clean_bounds() {
        for lv in ArmorLevel::ALL_VESTS {
            let img = build_armor_image(lv);
            let opaque = img.get_image_data().iter().filter(|px| px[3] > 0).count();
            assert!(opaque > 60, "armor {:?} too sparse: {opaque}", lv);
        }
        for kind in BackpackKind::ALL {
            let img = build_backpack_image(kind);
            let opaque = img.get_image_data().iter().filter(|px| px[3] > 0).count();
            assert!(opaque > 60, "backpack {:?} too sparse: {opaque}", kind);
        }
        for caliber in AmmoCaliber::ALL {
            let img = build_ammo_image(caliber);
            let opaque = img.get_image_data().iter().filter(|px| px[3] > 0).count();
            assert!(opaque > 45, "ammo {:?} too sparse: {opaque}", caliber);
        }
        for att in AttachmentKind::ALL {
            let img = build_attachment_image(att);
            let opaque = img.get_image_data().iter().filter(|px| px[3] > 0).count();
            assert!(opaque > 40, "attachment {:?} too sparse: {opaque}", att);
        }
    }
}
