use crate::carbine::GRIP as CARBINE_GRIP;
use crate::shotgun;
use crate::spear::LENGTH_SCALE;
use crate::weapon::{HeldPose, WEAPON_SCALE, WeaponKind};
use macroquad::prelude::*;

struct Art {
    png: &'static [u8],
    grip: Vec2,
}

fn art(kind: WeaponKind) -> Art {
    let (png, grip): (&[u8], _) = match kind {
        WeaponKind::Dagger => (
            include_bytes!("../assets/weapons/coarse/dagger.png"),
            vec2(4.0, 2.5),
        ),
        WeaponKind::Saber => (
            include_bytes!("../assets/weapons/coarse/saber.png"),
            vec2(3.5, 3.0),
        ),
        WeaponKind::Spear => (
            include_bytes!("../assets/weapons/coarse/spear.png"),
            vec2(18.0, 2.5),
        ),
        WeaponKind::Crossbow => (&[], vec2(6.5, 5.5)),
        WeaponKind::Carbine => (
            include_bytes!("../assets/weapons/coarse/carbine.png"),
            CARBINE_GRIP,
        ),
        WeaponKind::Rifle => (
            include_bytes!("../assets/weapons/coarse/rifle.png"),
            vec2(12.0, 5.5),
        ),
        WeaponKind::Shotgun => (
            include_bytes!("../assets/weapons/coarse/shotgun.png"),
            shotgun::GRIP,
        ),
        kind => {
            let asset = &crate::weapon::FIREARMS[kind.asset_index().unwrap()];
            (asset.image, asset.grip())
        }
    };
    Art { png, grip }
}

struct Sprite {
    texture: Texture2D,
    grip: Vec2,
}

struct HeldSprite {
    sprite: Sprite,
    silhouette_outline: Texture2D,
    silhouette_fill: Texture2D,
    detachable: Option<(Sprite, Texture2D)>,
}

pub struct WeaponSprites {
    held: [HeldSprite; WeaponKind::ALL.len()],
}

fn load_weapon_image(kind: WeaponKind) -> Image {
    if kind == WeaponKind::Crossbow {
        crate::crossbow::build_crossbow_sprite_image()
    } else {
        Image::from_file_with_format(art(kind).png, Some(ImageFormat::Png))
            .expect("embedded weapon sprite is a PNG")
    }
}

impl WeaponSprites {
    pub fn load() -> Self {
        let held = WeaponKind::ALL.map(|kind| {
            let spec = art(kind);
            let mut image = load_weapon_image(kind);
            if kind == WeaponKind::Shotgun {
                for pixel in image
                    .get_image_data_mut()
                    .iter_mut()
                    .filter(|pixel| pixel[3] != 0)
                {
                    let color = match (pixel[0], pixel[1], pixel[2]) {
                        (0, 0, 0) => [16, 23, 34],
                        (105, 106, 106) => [76, 101, 122],
                        (133, 133, 133) => [146, 171, 185],
                        (155, 173, 183) => [225, 235, 234],
                        (102, 57, 49) => [105, 62, 49],
                        (143, 86, 59) => [195, 143, 78],
                        _ => continue,
                    };
                    pixel[..3].copy_from_slice(&color);
                }
            }
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            let detachable = kind.magazine_art().map(|(region, grip)| {
                let (body, magazine) = separate_magazine(image.clone(), region);
                let body = Texture2D::from_image(&body);
                let magazine = Texture2D::from_image(&magazine);
                body.set_filter(FilterMode::Nearest);
                magazine.set_filter(FilterMode::Nearest);
                (
                    Sprite {
                        texture: body,
                        grip,
                    },
                    magazine,
                )
            });
            let (outline_img, fill_img) = build_silhouette_images(&image);
            let silhouette_outline = Texture2D::from_image(&outline_img);
            let silhouette_fill = Texture2D::from_image(&fill_img);
            silhouette_outline.set_filter(FilterMode::Nearest);
            silhouette_fill.set_filter(FilterMode::Nearest);
            HeldSprite {
                sprite: Sprite {
                    texture,
                    grip: spec.grip,
                },
                silhouette_outline,
                silhouette_fill,
                detachable,
            }
        });
        Self { held }
    }

    pub fn draw(&self, kind: WeaponKind, origin: Vec2, pose: HeldPose, flip: bool, tint: Color) {
        let scale = match kind {
            WeaponKind::Spear => vec2(WEAPON_SCALE * LENGTH_SCALE, WEAPON_SCALE),
            WeaponKind::Shotgun => Vec2::splat(shotgun::SPRITE_SCALE),
            _ => Vec2::splat(WEAPON_SCALE),
        };
        self.held[kind as usize]
            .sprite
            .draw(origin, pose, flip, tint, scale);
    }

    pub fn draw_display(&self, kind: WeaponKind, center: Vec2, direction: Vec2) {
        let sprite = &self.held[kind as usize].sprite;
        let scale = if kind == WeaponKind::Shotgun {
            shotgun::SPRITE_SCALE / WEAPON_SCALE
        } else {
            1.0
        };
        let flip = direction.x < 0.0;
        let from_center = sprite.grip - sprite.texture.size() * 0.5;
        let angle = if flip { -direction } else { direction };
        let shift = vec2(
            if flip { -from_center.x } else { from_center.x },
            from_center.y,
        );
        sprite.draw(
            center + shift.rotate(angle) * scale,
            HeldPose {
                offset: Vec2::ZERO,
                direction,
            },
            flip,
            WHITE,
            Vec2::splat(scale),
        );
    }

    pub fn silhouette_size(&self, kind: WeaponKind, bounds: Vec2, max_scale: f32) -> Vec2 {
        let texture = &self.held[kind as usize].silhouette_outline;
        let raw = (bounds / texture.size()).min_element().min(max_scale);
        let fit = if raw >= 0.99 && max_scale >= 1.0 {
            1.0
        } else {
            raw
        };
        (texture.size() * fit).round().max(Vec2::ONE)
    }

    pub fn draw_silhouette(&self, kind: WeaponKind, center: Vec2, tint: Color) {
        self.draw_silhouette_box(
            kind,
            center,
            vec2(30.0, 12.0),
            1.0,
            Color::new(0.03, 0.05, 0.08, 0.9),
            tint,
        );
    }

    pub fn draw_silhouette_box(
        &self,
        kind: WeaponKind,
        center: Vec2,
        bounds: Vec2,
        max_scale: f32,
        outline: Color,
        fill: Color,
    ) {
        let held = &self.held[kind as usize];
        let size = self.silhouette_size(kind, bounds, max_scale);
        let corner = (center - size * 0.5).round();
        draw_texture_ex(
            &held.silhouette_outline,
            corner.x,
            corner.y,
            outline,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
        draw_texture_ex(
            &held.silhouette_fill,
            corner.x,
            corner.y,
            fill,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
    }

    pub fn draw_sprite_box(
        &self,
        kind: WeaponKind,
        center: Vec2,
        bounds: Vec2,
        max_scale: f32,
        rotated: bool,
        tint: Color,
    ) {
        let texture = &self.held[kind as usize].sprite.texture;
        let fit_bounds = if rotated {
            vec2(bounds.y, bounds.x)
        } else {
            bounds
        };
        let raw = (fit_bounds / texture.size()).min_element().min(max_scale);
        let size = (texture.size() * raw).round().max(Vec2::ONE);
        let corner = (center - size * 0.5).round();
        draw_texture_ex(
            texture,
            corner.x,
            corner.y,
            tint,
            DrawTextureParams {
                dest_size: Some(size),
                rotation: if rotated {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.0
                },
                ..Default::default()
            },
        );
    }

    pub fn draw_without_magazine(
        &self,
        kind: WeaponKind,
        origin: Vec2,
        pose: HeldPose,
        flip: bool,
        tint: Color,
    ) {
        self.held[kind as usize]
            .detachable
            .as_ref()
            .unwrap()
            .0
            .draw(origin, pose, flip, tint, Vec2::splat(WEAPON_SCALE));
    }

    pub fn draw_magazine(&self, kind: WeaponKind, center: Vec2, angle: f32, tint: Color) {
        let texture = &self.held[kind as usize].detachable.as_ref().unwrap().1;
        let size = texture.size() * WEAPON_SCALE;
        draw_texture_ex(
            texture,
            center.x - size.x * 0.5,
            center.y - size.y * 0.5,
            tint,
            DrawTextureParams {
                dest_size: Some(size),
                pivot: Some(center),
                rotation: angle,
                ..Default::default()
            },
        );
    }
}

impl Sprite {
    fn draw(&self, origin: Vec2, pose: HeldPose, flip: bool, tint: Color, scale: Vec2) {
        let pivot = (origin + pose.offset).round();
        let direction = if flip {
            -pose.direction
        } else {
            pose.direction
        };
        let grip = (if flip {
            vec2(self.texture.width() - self.grip.x, self.grip.y)
        } else {
            self.grip
        }) * scale;
        let corner = pivot - grip;
        draw_texture_ex(
            &self.texture,
            corner.x,
            corner.y,
            tint,
            DrawTextureParams {
                dest_size: Some(self.texture.size() * scale),
                pivot: Some(pivot),
                flip_x: flip,
                rotation: direction.y.atan2(direction.x),
                ..Default::default()
            },
        );
    }
}

fn separate_magazine(mut body: Image, region: Rect) -> (Image, Image) {
    let magazine = body.sub_image(region);
    for y in region.y as u32..region.bottom() as u32 {
        for x in region.x as u32..region.right() as u32 {
            body.set_pixel(x, y, BLANK);
        }
    }
    (body, magazine)
}

fn build_silhouette_images(source: &Image) -> (Image, Image) {
    let w = source.width as usize;
    let h = source.height as usize;
    let src = source.get_image_data();
    let mut outline = Image::gen_image_color(source.width, source.height, BLANK);
    let mut fill = Image::gen_image_color(source.width, source.height, BLANK);
    for y in 0..h {
        for x in 0..w {
            let px = src[y * w + x];
            if px[3] == 0 {
                continue;
            }
            outline.set_pixel(x as u32, y as u32, WHITE);
            let is_dark = px[0].max(px[1]).max(px[2]) < 48;
            let touches_edge = x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || src[y * w + (x - 1)][3] == 0
                || src[y * w + (x + 1)][3] == 0
                || src[(y - 1) * w + x][3] == 0
                || src[(y + 1) * w + x][3] == 0;
            if !(is_dark && touches_edge) {
                fill.set_pixel(x as u32, y as u32, WHITE);
            }
        }
    }
    (outline, fill)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separated_magazine_leaves_the_receiver_in_the_rifle_sprite() {
        let source =
            Image::from_file_with_format(art(WeaponKind::Carbine).png, Some(ImageFormat::Png))
                .unwrap();
        let (body, magazine) = separate_magazine(source, crate::carbine::MAGAZINE_SOURCE);
        assert_eq!(body.get_pixel(16, 8).a, 0.0);
        assert_eq!(body.get_pixel(16, 6).a, 1.0);
        assert_eq!(magazine.get_pixel(1, 1).a, 1.0);
    }

    #[test]
    fn silhouettes_preserve_exact_contour_and_non_empty_interior_for_all_weapons() {
        for kind in WeaponKind::ALL {
            let image = load_weapon_image(kind);
            let (outline, fill) = build_silhouette_images(&image);
            let outline_count = outline
                .get_image_data()
                .iter()
                .filter(|px| px[3] > 0)
                .count();
            let fill_count = fill
                .get_image_data()
                .iter()
                .filter(|px| px[3] > 0)
                .count();
            assert!(outline_count > 0, "empty outline for {}", kind.label());
            assert!(fill_count > 0, "empty fill for {}", kind.label());
            assert!(
                outline_count > fill_count,
                "expected 1px dark border stripped from interior fill for {}",
                kind.label()
            );
        }
    }

    #[test]
    fn native_weapon_sprites_preserve_crisp_edges_and_grip_positions() {
        let sizes = [
            (15, 5),
            (32, 6),
            (39, 5),
            (20, 12),
            (16, 10),
            (26, 11),
            (37, 9),
            (39, 8),
        ];
        for (kind, size) in WeaponKind::ALL.into_iter().zip(sizes) {
            let spec = art(kind);
            let image = load_weapon_image(kind);
            let pixels = image.get_image_data();
            assert_eq!((image.width, image.height), size, "{}", kind.label());
            assert!(pixels.iter().any(|pixel| pixel[3] == 0), "{}", kind.label());
            assert!(
                pixels.iter().all(|pixel| matches!(pixel[3], 0 | 255)),
                "{}",
                kind.label()
            );
            assert_eq!(
                image.get_pixel(spec.grip.x as u32, spec.grip.y as u32).a,
                1.0,
                "{}",
                kind.label()
            );
        }
    }
}

#[test]
fn frost_weapon_preview() {
    for kind in [WeaponKind::Rifle, WeaponKind::Frost] {
        let image = load_weapon_image(kind);
        let (edge, fill) = build_silhouette_images(&image);
        let grip = art(kind).grip;
        assert_eq!(image.get_pixel(grip.x as u32, grip.y as u32).a, 1.);
        if let Some(out) = std::env::var_os("LANTERN_ART_OUT") {
            let dir = std::path::Path::new(&out);
            for (tag, layer) in [("sprite", image), ("edge", edge), ("fill", fill)] {
                std::fs::write(dir.join(format!("{kind:?}-{tag}.rgba")), layer.bytes).unwrap();
            }
            for flip in [false, true] {
                let pose = kind.pose(if flip { -Vec2::X } else { Vec2::X }, flip, &Default::default(), 0.);
                std::fs::write(dir.join(format!("{kind:?}-{flip}.txt")),
                    format!("{} {} {} {} {}", grip.x, grip.y, pose.offset.x, pose.offset.y, WEAPON_SCALE)).unwrap();
            }
        }
    }
}
