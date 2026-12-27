use macroquad::prelude::*;

use crate::ammo::AmmoCaliber;
use crate::armor::ArmorLevel;
use crate::attachments::AttachmentKind;
use crate::grenade::GrenadeKind;
use crate::inventory::BackpackKind;

const PIXEL_DIM: u16 = 24;

pub struct GearSprites {
    armor: [Texture2D; 3],
    backpacks: [Texture2D; 3],
    ammo: [Texture2D; AmmoCaliber::ALL.len()],
    attachments: [Texture2D; AttachmentKind::ALL.len()],
    grenades: [Texture2D; GrenadeKind::ALL.len()],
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
        let grenades = GrenadeKind::ALL.map(|g| texture_from_image(&build_grenade_image(g)));
        Self {
            armor,
            backpacks,
            ammo,
            attachments,
            grenades,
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

    pub fn draw_grenade(&self, kind: GrenadeKind, center: Vec2, bounds: Vec2, tint: Color) {
        draw_fitted_texture(&self.grenades[grenade_index(kind)], center, bounds, tint);
    }
}

fn grenade_index(kind: GrenadeKind) -> usize {
    match kind {
        GrenadeKind::Frag => 0,
        GrenadeKind::Smoke => 1,
        GrenadeKind::Incendiary => 2,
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

fn outline_image(body: Image) -> Image {
    outline_image_with_color(body, color_u8!(12, 16, 24, 255))
}

fn outline_image_with_color(mut body: Image, outline: Color) -> Image {
    let w = i32::from(PIXEL_DIM);
    let h = i32::from(PIXEL_DIM);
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
        FlashHider => &["#####", "#o...", "#g...", "#####"],
        Choke => &[".###", "#o+#", "#g:#", ".###"],
        Scope2 => &["..##...", "######b", "#o:+:#b", "#######", "..##..."],
        AngledGrip => &["#####", "#tt#.", ".#+#.", "..##."],
        LightGrip => &["####", ".#+#", ".#t.", ".##."],
        LightStock => &["######", "#o..+#", "#..##.", "#t#...", "##...."],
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

fn build_grenade_image(kind: GrenadeKind) -> Image {
    let mut img = Image::gen_image_color(PIXEL_DIM, PIXEL_DIM, BLANK);
    let steel = color_u8!(126, 138, 154, 255);
    let steel_hi = color_u8!(186, 200, 214, 255);
    let steel_spec = color_u8!(222, 232, 242, 255);
    let steel_dark = color_u8!(76, 88, 102, 255);
    let steel_deep = color_u8!(56, 66, 78, 255);
    let brass = color_u8!(230, 180, 80, 255);
    let brass_hi = color_u8!(244, 208, 118, 255);
    let brass_dark = color_u8!(178, 132, 46, 255);
    let charcoal = color_u8!(31, 38, 48, 255);

    match kind {
        GrenadeKind::Frag => {
            // Olive-drab segmented pineapple / M67 body with fuse neck, lever spoon, brass pull-ring.
            let olive = color_u8!(82, 112, 62, 255);
            let olive_mid = color_u8!(108, 140, 84, 255);
            let olive_hi = color_u8!(152, 182, 120, 255);
            let olive_spec = color_u8!(196, 218, 168, 255);
            let olive_dark = color_u8!(52, 72, 40, 255);
            let groove = color_u8!(38, 52, 28, 255);

            // Fuse neck & top striker cap
            fill_rect(&mut img, 9, 4, 5, 2, steel);
            fill_rect(&mut img, 9, 4, 2, 1, steel_hi);
            fill_rect(&mut img, 10, 6, 3, 3, steel_dark);
            paint(&mut img, 10, 6, steel_hi);
            paint(&mut img, 10, 7, steel);

            // Brass safety pull-ring (left of neck)
            fill_rect(&mut img, 5, 5, 4, 1, brass_hi);
            fill_rect(&mut img, 5, 8, 4, 1, brass_dark);
            fill_rect(&mut img, 5, 6, 1, 2, brass);
            fill_rect(&mut img, 8, 6, 1, 2, brass);
            paint(&mut img, 9, 6, steel_hi);

            // Rounded pineapple body
            fill_rect(&mut img, 8, 9, 7, 1, olive_mid);
            fill_rect(&mut img, 7, 10, 9, 9, olive);
            fill_rect(&mut img, 6, 11, 11, 7, olive);
            fill_rect(&mut img, 8, 19, 7, 1, olive_dark);
            fill_rect(&mut img, 10, 20, 3, 1, steel_dark);

            // Lit left face + specular highlight
            fill_rect(&mut img, 7, 11, 3, 6, olive_mid);
            fill_rect(&mut img, 8, 10, 2, 1, olive_hi);
            fill_rect(&mut img, 8, 11, 1, 4, olive_hi);
            paint(&mut img, 8, 11, olive_spec);
            paint(&mut img, 9, 10, olive_spec);

            // Right/bottom shadow
            fill_rect(&mut img, 14, 11, 2, 7, olive_dark);
            fill_rect(&mut img, 13, 17, 3, 2, olive_dark);
            paint(&mut img, 16, 13, olive_dark);
            paint(&mut img, 16, 14, olive_dark);
            paint(&mut img, 16, 15, olive_dark);
            paint(&mut img, 16, 16, olive_dark);

            // Segmented pineapple waffle grooves
            fill_rect(&mut img, 6, 12, 10, 1, groove);
            fill_rect(&mut img, 6, 15, 10, 1, groove);
            fill_rect(&mut img, 9, 10, 1, 9, groove);
            fill_rect(&mut img, 13, 10, 1, 9, groove);

            // Raised segment top highlights
            fill_rect(&mut img, 7, 11, 2, 1, olive_hi);
            fill_rect(&mut img, 10, 11, 2, 1, olive_hi);
            fill_rect(&mut img, 7, 13, 2, 1, olive_hi);
            fill_rect(&mut img, 10, 13, 2, 1, olive_mid);
            fill_rect(&mut img, 10, 16, 2, 1, olive_mid);

            // Subtle specular dots on upper-left raised segments
            paint(&mut img, 8, 11, olive_spec);
            paint(&mut img, 8, 13, olive_hi);

            // Metallic waist seam collar
            fill_rect(&mut img, 8, 9, 7, 1, steel);
            fill_rect(&mut img, 8, 9, 2, 1, steel_hi);
            paint(&mut img, 14, 9, steel_dark);

            // Metallic spoon lever curving along the right flank
            fill_rect(&mut img, 13, 4, 2, 2, steel_hi);
            paint(&mut img, 15, 5, steel);
            paint(&mut img, 15, 6, steel_hi);
            paint(&mut img, 16, 7, steel);
            paint(&mut img, 16, 8, steel_hi);
            fill_rect(&mut img, 17, 9, 1, 5, steel);
            paint(&mut img, 17, 9, steel_hi);
            paint(&mut img, 17, 10, steel_hi);
            paint(&mut img, 17, 14, steel_dark);
            paint(&mut img, 16, 15, steel_dark);
        }
        GrenadeKind::Smoke => {
            // Brushed steel cylindrical canister with top vent cap, blue/slate band, pull-pin ring.
            let band = color_u8!(58, 92, 126, 255);
            let band_hi = color_u8!(98, 142, 184, 255);
            let band_stripe = color_u8!(168, 200, 226, 255);
            let band_dark = color_u8!(38, 62, 86, 255);

            // Top vent cap
            fill_rect(&mut img, 8, 4, 8, 2, steel);
            fill_rect(&mut img, 8, 4, 4, 1, steel_hi);
            paint(&mut img, 9, 4, charcoal);
            paint(&mut img, 11, 4, charcoal);
            paint(&mut img, 13, 4, charcoal);
            fill_rect(&mut img, 9, 3, 6, 1, steel_dark);

            // Brass pull-pin ring (left)
            fill_rect(&mut img, 4, 4, 3, 1, brass_hi);
            fill_rect(&mut img, 4, 7, 3, 1, brass_dark);
            fill_rect(&mut img, 4, 5, 1, 2, brass);
            fill_rect(&mut img, 6, 5, 1, 2, brass);
            paint(&mut img, 7, 5, steel_hi);

            // Main cylindrical steel body
            fill_rect(&mut img, 7, 6, 10, 14, steel);
            fill_rect(&mut img, 8, 6, 2, 13, steel_hi);
            fill_rect(&mut img, 9, 7, 1, 12, steel_spec);
            fill_rect(&mut img, 14, 6, 2, 13, steel_dark);
            fill_rect(&mut img, 16, 6, 1, 13, steel_deep);

            // Upper bevel collar
            fill_rect(&mut img, 7, 6, 10, 1, steel_dark);
            fill_rect(&mut img, 8, 6, 3, 1, steel_hi);

            // Tactical dark blue/slate identification band
            fill_rect(&mut img, 7, 11, 10, 5, band);
            fill_rect(&mut img, 8, 11, 2, 5, band_hi);
            fill_rect(&mut img, 14, 11, 3, 5, band_dark);
            fill_rect(&mut img, 7, 13, 10, 1, band_stripe);
            fill_rect(&mut img, 14, 13, 3, 1, band_hi);
            // Tiny stencil marks on upper band
            paint(&mut img, 11, 12, charcoal);
            paint(&mut img, 13, 12, charcoal);

            // Bottom crimped rim
            fill_rect(&mut img, 7, 19, 10, 2, steel_dark);
            fill_rect(&mut img, 8, 19, 6, 1, steel_hi);
            fill_rect(&mut img, 7, 20, 10, 1, steel_deep);

            // Side striker lever (spoon)
            fill_rect(&mut img, 16, 4, 2, 2, steel_hi);
            fill_rect(&mut img, 17, 6, 1, 6, steel);
            paint(&mut img, 17, 6, steel_hi);
            paint(&mut img, 17, 12, steel_dark);
        }
        GrenadeKind::Incendiary => {
            // Crimson-orange thermite canister with hazard amber stripe, metallic igniter cap, flame band.
            let body = color_u8!(196, 66, 48, 255);
            let body_hi = color_u8!(232, 102, 58, 255);
            let body_spec = color_u8!(248, 148, 88, 255);
            let body_dark = color_u8!(126, 36, 26, 255);
            let body_deep = color_u8!(88, 24, 18, 255);
            let flame = color_u8!(244, 112, 42, 255);
            let flame_hi = color_u8!(255, 168, 72, 255);
            let flame_dark = color_u8!(168, 60, 24, 255);

            // Bright metallic igniter cap & striker button
            fill_rect(&mut img, 10, 3, 4, 1, flame);
            fill_rect(&mut img, 8, 4, 8, 2, steel_hi);
            fill_rect(&mut img, 8, 4, 3, 1, steel_spec);
            fill_rect(&mut img, 14, 4, 2, 2, steel_dark);
            fill_rect(&mut img, 7, 6, 10, 1, steel_dark);
            fill_rect(&mut img, 8, 6, 3, 1, steel_hi);

            // Brass pull-ring (left)
            fill_rect(&mut img, 4, 4, 3, 1, brass_hi);
            fill_rect(&mut img, 4, 7, 3, 1, brass_dark);
            fill_rect(&mut img, 4, 5, 1, 2, brass);
            fill_rect(&mut img, 6, 5, 1, 2, brass);
            paint(&mut img, 7, 5, steel_hi);

            // Crimson-orange canister body
            fill_rect(&mut img, 7, 7, 10, 12, body);
            fill_rect(&mut img, 8, 7, 2, 12, body_hi);
            fill_rect(&mut img, 9, 7, 1, 11, body_spec);
            fill_rect(&mut img, 14, 7, 2, 12, body_dark);
            fill_rect(&mut img, 16, 7, 1, 12, body_deep);

            // Hazard amber stripe band with dark diagonal chevron ticks
            fill_rect(&mut img, 7, 11, 10, 4, brass);
            fill_rect(&mut img, 8, 11, 2, 4, brass_hi);
            fill_rect(&mut img, 14, 11, 3, 4, brass_dark);
            for d in 0..4 {
                paint(&mut img, 8 + d, 14 - d, charcoal);
                paint(&mut img, 12 + d, 14 - d, charcoal);
            }
            paint(&mut img, 7, 12, charcoal);

            // Flame-orange accent band below hazard stripe
            fill_rect(&mut img, 7, 16, 10, 2, flame);
            fill_rect(&mut img, 8, 16, 3, 2, flame_hi);
            fill_rect(&mut img, 14, 16, 3, 2, flame_dark);

            // Heavy crimped steel base rim
            fill_rect(&mut img, 7, 19, 10, 2, steel_dark);
            fill_rect(&mut img, 8, 19, 6, 1, steel_hi);
            fill_rect(&mut img, 7, 20, 10, 1, steel_deep);

            // Side igniter latch / lever
            fill_rect(&mut img, 16, 4, 2, 2, steel_hi);
            fill_rect(&mut img, 17, 6, 1, 7, steel);
            paint(&mut img, 17, 6, steel_hi);
            paint(&mut img, 17, 13, steel_dark);
            paint(&mut img, 18, 6, steel_dark);
        }
    }

    outline_image_with_color(img, color_u8!(13, 17, 23, 255))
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
        let grenades = GrenadeKind::ALL.map(build_grenade_image);
        for (i, img) in grenades.iter().enumerate() {
            assert_eq!((img.width, img.height), (PIXEL_DIM, PIXEL_DIM));
            let opaque = img.get_image_data().iter().filter(|px| px[3] > 0).count();
            assert!(opaque > 120, "grenade {:?} too sparse: {opaque}", GrenadeKind::ALL[i]);
            assert!(grenades[..i].iter().all(|other| other.bytes != img.bytes));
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
