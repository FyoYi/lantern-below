use macroquad::prelude::*;

use crate::ammo::AmmoCaliber;
use crate::armor::ArmorLevel;
use crate::attachments::AttachmentKind;
use crate::inventory::BackpackKind;

const PIXEL_DIM: u16 = 24;

pub struct GearSprites {
    armor: [Texture2D; 3],
    backpacks: [Texture2D; 3],
    ammo: [Texture2D; AmmoCaliber::ALL.len()],
    attachments: [Texture2D; AttachmentKind::ALL.len()],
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
        let ammo = AmmoCaliber::ALL.map(|cal| texture_from_image(&build_ammo_image(cal)));
        let attachments =
            AttachmentKind::ALL.map(|a| texture_from_image(&build_attachment_image(a)));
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

// One texel per ground pixel. Keep the tip, shoulder and rim on distinct rows.
fn build_ammo_image(caliber: AmmoCaliber) -> Image {
    let rows = match caliber {
        AmmoCaliber::Mm9 => [
            "...........", "...........", "..##.##.##.", ".#oc#oc#oc#", ".#yg#yg#yg#",
            ".#wg#wg#wg#", "###########", "#yyggggggb#", "#bb#ww#bbb#", "#bbbbbbbba#", ".#########.",
        ],
        AmmoCaliber::Mm556 => [
            ".....#.....", "..#.#l#.#..", ".#l##o##l#.", ".#o##y##o#.", ".#y##g##y#.",
            ".#g##g##g#.", "###########", "#llvvvvvva#", "#vvaalaava#", "#vaalaavaa#", ".#########.",
        ],
        AmmoCaliber::Mm762 => [
            "...#...#...", "..#o#.#o#..", "..#c#.#c#..", "..#y#.#y#..", ".#wyg#wyg#.",
            ".#ygb#ygb#.", ".#ygb#ygb#.", ".#bbb#bbb#.", "#ygggggggb#", "#cccooocca#", ".#########.",
        ],
        AmmoCaliber::Gauge12 => [
            "...........", ".####.####.", "#wwss#wwss#", "#prrd#prrd#", "#prrd#prrd#",
            "#rddd#rddd#", "#prrd#prrd#", "#prrd#prrd#", "#bbbb#bbbb#", "#wygg#wygg#", ".####.####.",
        ],
        AmmoCaliber::Bolt => [
            "...#...#...", "..#w#.#w#..", ".#ws###ws#.", "#wsssaisss#", ".##s###s##.",
            "..#i#.#i#..", "..#i#.#i#..", ".#ti###it#.", ".#uti#itu#.", ".#u##.##u#.", ".##.....##.",
        ],
        AmmoCaliber::Magnum => [
            ".....#.....", "....#w#....", "...#wti#...", "...#tsi#...", "...#isi#...",
            "..#wwtsi#..", "..#wttsi#..", "..#wttsi#..", "..#ggyyg#..", "..#wttsi#..", "..#######..",
        ],
    };
    let mut image = Image::gen_image_color(11, 11, BLANK);
    for (y, row) in rows.iter().enumerate() {
        assert_eq!(row.len(), 11);
        for (x, code) in row.bytes().enumerate() {
            let rgb = match code {
                b'.' => continue,
                b'#' => 0x101722, b'a' => 0x293340, b'b' => 0x86502d,
                b'g' => 0xd99039, b'y' => 0xffd875, b'w' => 0xf0faf4,
                b'c' => 0xb75531, b'o' => 0xfa9351, b'l' => 0xb8ed82,
                b'v' => 0x48875e, b'p' => 0xff9780, b'r' => 0xe04740,
                b'd' => 0x8d2e39, b's' => 0x89a7bc, b'i' => 0x44617e,
                b't' => 0x8ce4f6, b'u' => 0x278aa8,
                _ => unreachable!(),
            };
            image.set_pixel(x as u32, y as u32, Color::from_hex(rgb));
        }
    }
    image
}

// The same pixel designs are used by the inventory and weapon compositor.
pub(crate) fn part_image(kind: AttachmentKind) -> Image {
    use AttachmentKind::*;
    let rows: &[&str] = match kind {
        MuzzleBrake => &[".#######", "#+o#o#o#", "#g+#g#+#", ".#######"],
        Suppressor => &[".##########", "#o++++++++#", "#g+::::::+#", ".##########"],
        VerticalGrip => &["#####", ".#t#.", ".#+#.", ".#:#.", ".#+#.", ".###."],
        // Open reflex sight. The entire weapon flips, so the pane faces right here.
        RedDot => &[
            "........+#",
            "........o#",
            ".++.....b#",
            "#::r...b#.",
            "#++::::+#.",
            ".#######..",
        ],
        Scope4 => &[
            ".......###",
            "########ob",
            "#b++g+++ob",
            "##########",
            "..#:.#:...",
        ],
        Scope8 => &[
            "..........####",
            "####.##..#oo+b",
            "#bo#######++gb",
            "#b++o+g+++:::b",
            "##############",
            "...#:#.#:#....",
        ],
        Extended => &[
            "#####", "#o++#", "#g::#", "#o++#", ".#++#", ".#::#", ".####",
        ],
        Quick => &["#####", "#o++#", "#ttt#", "#:::#", "#####"],
        Stock => &[
            "####....", "#ooo####", "#+::::+#", "#:.####.", "#g##....", "###.....",
        ],
        Laser => &["######", "#o+++r", "#::grr", "#####."],
    };
    part_pixels(rows)
}

pub(crate) fn part_pixels(rows: &[&str]) -> Image {
    let mut img = Image::gen_image_color(rows[0].len() as u16, rows.len() as u16, BLANK);
    for (y, row) in rows.iter().enumerate() {
        for (x, p) in row.bytes().enumerate() {
            let [r, g, b] = match p {
                b'#' => [17, 24, 36],
                b':' => [51, 65, 84],
                b'+' => [96, 120, 146],
                b'o' => [191, 215, 222],
                b't' => [91, 217, 169],
                b'g' => [244, 183, 73],
                b'r' => [255, 49, 62],
                b'b' => [87, 214, 255],
                _ => continue,
            };
            img.set_pixel(x as u32, y as u32, Color::from_rgba(r, g, b, 255));
        }
    }
    img
}
pub(crate) fn build_attachment_image(kind: AttachmentKind) -> Image {
    let src = part_image(kind);
    let side = match kind {
        // Keep the single emitter pixel visible at both 10 and 11 px on the ground.
        AttachmentKind::RedDot => 22,
        AttachmentKind::Scope8 => 30,
        _ => PIXEL_DIM,
    };
    let scale = (side as usize - 2) / src.width().max(src.height());
    let mut img = Image::gen_image_color(side, side, BLANK);
    for y in 0..src.height() * scale {
        for x in 0..src.width() * scale {
            img.set_pixel(
                (x + (side as usize - src.width() * scale) / 2) as u32,
                (y + (side as usize - src.height() * scale) / 2) as u32,
                src.get_pixel((x / scale) as u32, (y / scale) as u32),
            );
        }
    }
    img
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

#[test]
fn frost_ammo_sprites() {
    let images = AmmoCaliber::ALL.map(build_ammo_image);
    for (i, image) in images.iter().enumerate() {
        assert_eq!((image.width, image.height), (11, 11));
        assert!(images[..i].iter().all(|other| other.bytes != image.bytes));
        if let Some(out) = std::env::var_os("LANTERN_ART_OUT") {
            std::fs::write(std::path::Path::new(&out).join(format!("ammo{i}.rgba")), &image.bytes).unwrap();
        }
    }
}
