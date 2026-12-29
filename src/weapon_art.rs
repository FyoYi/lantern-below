use crate::attachments::{AttachmentSlot, WeaponAttachments};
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

#[derive(Clone)]
struct Sprite {
    texture: Texture2D,
    grip: Vec2,
}

// Use the visible pixels of the same bare texture as the codex. In particular,
// Frost retains transparent rows where the detachable optic used to be.
fn visible_pixels(image: &Image) -> Rect {
    let mut lo = vec2(image.width as f32, image.height as f32);
    let mut hi = Vec2::ZERO;
    for (i, pixel) in image.get_image_data().iter().enumerate() {
        if pixel[3] != 0 {
            let w = usize::from(image.width);
            let p = vec2((i % w) as f32, (i / w) as f32);
            lo = lo.min(p);
            hi = hi.max(p + Vec2::ONE);
        }
    }
    Rect::new(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y)
}

fn selector_rect(source: Rect, cell: Rect, raster: f32) -> Rect {
    let native = vec2(source.w, source.h);
    let room = vec2(cell.w - 4., cell.h - 3.) * raster;
    // Snap both the origin and the scale in render-target pixels. Small blades
    // and sidearms stay distinct from the longer weapons.
    let fit = (room / native).min_element().min(2. * raster);
    let size = native * if fit >= 1. { fit.floor() } else { fit };
    let corner = (cell.center() * raster - size * 0.5).round();
    Rect::new(corner.x / raster, corner.y / raster, size.x / raster, size.y / raster)
}

struct HeldSprite {
    visible: Rect,
    sprite: Sprite,
    silhouette_outline: Texture2D,
    silhouette_fill: Texture2D,
    detachable: Option<(Sprite, [Texture2D; 3])>,
}

pub struct WeaponSprites {
    assembled: std::cell::RefCell<std::collections::HashMap<(usize, u16, bool), Sprite>>,
    held: [HeldSprite; WeaponKind::ALL.len()],
}

fn factory_image(kind: WeaponKind) -> Image {
    let mut raw = if kind == WeaponKind::Crossbow {
        crate::crossbow::build_crossbow_sprite_image()
    } else {
        Image::from_file_with_format(art(kind).png, Some(ImageFormat::Png))
            .expect("embedded weapon sprite is a PNG")
    };
    if kind == WeaponKind::Shotgun {
        for pixel in raw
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
    raw
}

fn load_weapon_image(kind: WeaponKind) -> Image {
    let mut body = factory_image(kind);
    // Only Frost's old scope and its two feet sit above the receiver here.
    if kind == WeaponKind::Frost {
        for y in 0..3 {
            for x in 13..25 {
                body.set_pixel(x, y, BLANK);
            }
        }
    }
    body
}

// Only the raised sight tips, in factory sprite coordinates. Keep the V-9
// rail, rifle bolt housing, Frost muzzle collar and crossbow limbs intact.
fn fold_iron_sights(kind: WeaponKind, body: &mut Image) {
    use WeaponKind::*;
    let spans: &[(u32, u32, u32)] = match kind {
        Pistol => &[(3, 4, 0), (12, 13, 0)],
        Catalog2 => &[(8, 8, 0), (17, 17, 0)],
        Carbine => &[(7, 9, 0), (14, 15, 0)],
        Rifle => &[(13, 15, 0), (33, 34, 1)],
        Shotgun => &[(15, 16, 0), (34, 34, 0)],
        S686 => &[(15, 16, 1), (31, 32, 1)],
        S12K => &[(30, 31, 0)],
        Akm => &[(26, 27, 0)],
        M16A4 => &[
            (7, 17, 0),
            (7, 17, 1),
            (7, 17, 2),
            (24, 26, 0),
            (24, 26, 1),
        ],
        Pp19Bizon => &[(24, 25, 0)],
        Mp5 => &[(10, 11, 0), (20, 21, 0)],
        Mini14 => &[(12, 16, 1), (30, 31, 1)],
        Slr => &[(17, 19, 0), (31, 32, 0)],
        Mk14 => &[(34, 35, 0)],
        _ => &[],
    };
    for &(left, right, y) in spans {
        for x in left..=right {
            body.set_pixel(x, y, BLANK);
        }
    }
}

fn fold_factory_foregrip(kind: WeaponKind, body: &mut Image) {
    if kind == WeaponKind::Groza {
        for y in 7..=11 {
            for x in 25..=29 {
                body.set_pixel(x, y, BLANK);
            }
        }
    }
}

// Original sprite coordinates in serialized order. Magazine and stock mark
// the baseplate and butt pad, not the start of a second magazine or stock.
fn mounts(kind: WeaponKind) -> [(i32, i32); 6] {
    use WeaponKind::*;
    match kind {
        Frost => [(43, 2), (23, 7), (19, 3), (15, 9), (0, 4), (26, 6)],
        Rifle => [(36, 1), (21, 6), (21, 2), (16, 6), (0, 3), (25, 5)],
        Carbine => [(25, 2), (19, 6), (11, 1), (15, 10), (0, 4), (21, 5)],
        Shotgun => [(38, 0), (23, 7), (20, 1), (34, 4), (0, 4), (26, 6)],
        Catalog2 => [(19, 2), (14, 6), (12, 0), (10, 10), (0, 3), (16, 4)],
        Pistol => [(15, 1), (8, 5), (8, 1), (0, 9), (1, 4), (11, 4)],
        Crossbow => [(18, 4), (14, 8), (6, 3), (6, 8), (0, 4), (15, 6)],
        S686 => [(33, 2), (20, 7), (18, 3), (13, 4), (0, 4), (27, 5)],
        S12K => [(32, 1), (23, 5), (17, 2), (18, 9), (0, 2), (26, 3)],
        Akm => [(31, 2), (23, 5), (15, 2), (19, 9), (0, 3), (25, 3)],
        M16A4 => [(31, 3), (21, 6), (13, 4), (16, 9), (0, 3), (25, 4)],
        Groza => [(30, 4), (25, 6), (18, 1), (8, 11), (0, 4), (25, 3)],
        Pp19Bizon => [(26, 2), (21, 10), (15, 2), (15, 7), (0, 2), (23, 3)],
        Mp5 => [(25, 2), (22, 5), (15, 2), (19, 9), (0, 2), (22, 3)],
        Mini14 => [(33, 2), (22, 6), (17, 3), (16, 8), (0, 3), (27, 4)],
        Slr => [(36, 2), (23, 5), (17, 2), (16, 8), (0, 2), (28, 3)],
        Mk14 => [(37, 1), (22, 4), (18, 1), (18, 8), (0, 2), (30, 2)],
        _ => [(0, 0); 6],
    }
}

// A short sleeve follows the factory feed direction. The shotgun has a
// horizontal tube and the pistol feeds through its grip.
fn mounted_part(kind: WeaponKind, a: crate::attachments::AttachmentKind) -> Image {
    use crate::attachments::AttachmentKind::*;
    use WeaponKind::*;
    let rows: &[&str] = match (a, kind) {
        // Mounted optics are compact silhouettes, independent of the loot icons.
        (RedDot, Pistol | Catalog2 | Crossbow | Mp5 | Pp19Bizon) => &["...b", "r..:", "####"],
        (RedDot, _) => &[".....b", "#r...:", "##::##"],
        (Scope2, Crossbow) => &["####b", "#o:+b", "...##"],
        (Scope2, _) => &["####b", "#o:+b", ".###."],
        (LightStock, Pistol) => &["#t", "##"],
        (LightStock, Catalog2 | Mp5) => &["##", "#+", "#t"],
        (LightStock, Crossbow | Carbine | S12K | Pp19Bizon) => &["#t#", "#+.", "#.."],
        (LightStock, _) => &["#t##", "#.+.", "##.."],
        (AngledGrip, _) => &["####", "#t#.", ".##."],
        (LightGrip, _) => &["###", ".#t", ".##"],
        (Scope4, Pistol) => &["####+", ":+:#b", ".###."],
        (Scope4, Catalog2 | Carbine | Groza | Pp19Bizon | Mp5) => &["#####+", "#o::#b", "..###."],
        (Scope4, Shotgun | S686 | S12K) => &[".#####+", "#o:::#b", ".####.."],
        (Scope4, Crossbow) => &["#####+", "#o::#b", "....##"],
        (Scope4, _) => &["######b", "#:+:::#", "..###.."],
        (Scope8, Pistol) => &[".....##", "#####+b", "#+::###", "..###.."],
        (Scope8, Catalog2) => &["......##", "######+b", "#:+::###", "...###.."],
        (Scope8, Crossbow) => &["......##", "######+b", "#:+::###", "......##"],
        (Scope8, Carbine | Groza | Pp19Bizon | Mp5) => {
            &[".......##", "#######+b", "#:+:::###", "..##.##.."]
        }
        (Scope8, Shotgun | S686 | S12K) => &[".......###", "#######:+b", "#:+:::####", "..##..##.."],
        (Scope8, _) => &["........##", "########:b", "#:+::::###", "..##..##.."],
        // Shallow housings leave the foregrip's mounting plate clear.
        (Laser, Pistol) => &["#++#", "..#r"],
        (Laser, Carbine | S12K | Akm | M16A4 | Mini14 | Mk14) => &["#o:r", "...#"],
        (Laser, Catalog2 | Crossbow | S686 | Groza | Pp19Bizon | Mp5) => &["###", "#+r"],
        (Laser, Rifle | Slr) => &["#####", ".#+:r", ".###."],
        (Laser, _) => &["######", "..#+:r", "..###."],
        (Extended, Shotgun | S686 | Pp19Bizon) => &["#+g#", "####"],
        (Quick, Shotgun | S686 | Pp19Bizon) => &["t#", "t#"],
        (Extended, Frost) => &[".#+:#", "#+g#.", "###.."],
        (Extended, Catalog2 | Pistol | Mp5) => &["#g:#", "####"],
        (Extended, _) => &["#+:#", "#g:#", "####"],
        (Quick, _) => &["#tt#"],
        (Stock, Pistol) => &["#g", "#+"],
        (Stock, Crossbow | Carbine | S12K | Pp19Bizon) => &["#o+", "#g.", "##."],
        (Stock, Catalog2 | Mp5) => &["#o", "#+", "#g", "##"],
        (Stock, _) => &["#o++", "#+..", "#g..", "##.."],
        (VerticalGrip, Catalog2) => &["####", "#t#.", "#:#.", "#+#.", "###."],
        _ => return crate::gear_art::part_image(a),
    };
    crate::gear_art::part_pixels(rows)
}

fn compose(kind: WeaponKind, kit: WeaponAttachments, detached: bool) -> (Image, Vec2) {
    let mut body = load_weapon_image(kind);
    if detached && let Some((region, _)) = kind.magazine_art() {
        body = separate_magazine(body, region).0;
    }
    let mut layers = Vec::new();
    let (mut x0, mut y0, mut x1, mut y1) = (0, 0, body.width as i32, body.height as i32);
    for a in kit.slots.into_iter().flatten() {
        let part = mounted_part(kind, a);
        let (mut x, mut y) = mounts(kind)[a.slot().index()];
        if a.slot() == AttachmentSlot::Foregrip {
            fold_factory_foregrip(kind, &mut body);
        }
        if a.slot() == AttachmentSlot::Optic {
            use crate::attachments::AttachmentKind::{RedDot, Scope8};
            use WeaponKind::{Catalog2, Pistol, Shotgun};
            // These low red dots share the original rail with the iron sights.
            if !matches!((kind, a), (Pistol | Catalog2 | Shotgun, RedDot)) {
                fold_iron_sights(kind, &mut body);
            }
            x += match (kind, a) {
                (Catalog2 | Shotgun, RedDot) => -1,
                (WeaponKind::Crossbow, Scope8) => -1,
                (WeaponKind::Crossbow, RedDot) => 1,
                _ => 0,
            };
            x -= part.width as i32 / 2;
            y -= part.height as i32;
        }
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + part.width as i32);
        y1 = y1.max(y + part.height as i32);
        layers.push((part, x, y));
    }
    let mut out = Image::gen_image_color((x1 - x0) as u16, (y1 - y0) as u16, BLANK);
    for (layer, x, y) in std::iter::once((body, 0, 0)).chain(layers) {
        for j in 0..layer.height as u32 {
            for i in 0..layer.width as u32 {
                let c = layer.get_pixel(i, j);
                if c.a > 0. {
                    out.set_pixel((x - x0) as u32 + i, (y - y0) as u32 + j, c);
                }
            }
        }
    }
    (out, art(kind).grip - vec2(x0 as f32, y0 as f32))
}
impl WeaponSprites {
    fn fitted(&self, kind: WeaponKind, kit: WeaponAttachments) -> Sprite {
        self.fitted_body(kind, kit, false)
    }
    fn fitted_body(&self, kind: WeaponKind, kit: WeaponAttachments, detached: bool) -> Sprite {
        let mask = kit.slots.iter().flatten().fold(0, |m, a| m | a.bit());
        if mask == 0 {
            let held = &self.held[kind as usize];
            if detached && let Some((body, _)) = &held.detachable {
                return body.clone();
            }
            return held.sprite.clone();
        }
        let mut cache = self.assembled.borrow_mut();
        cache
            .entry((kind as usize, mask, detached))
            .or_insert_with(|| {
                let (img, grip) = compose(kind, kit, detached);
                let texture = Texture2D::from_image(&img);
                texture.set_filter(FilterMode::Nearest);
                Sprite { texture, grip }
            })
            .clone()
    }
    pub fn load() -> Self {
        let held = WeaponKind::ALL.map(|kind| {
            let spec = art(kind);
            let image = load_weapon_image(kind);
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            let detachable = kind.magazine_art().map(|(region, grip)| {
                let (body, magazine) = separate_magazine(image.clone(), region);
                let body = Texture2D::from_image(&body);
                use crate::attachments::AttachmentKind::{Extended, Quick};
                let magazine = [None, Some(Extended), Some(Quick)].map(|plate| {
                    let pixels = magazine_layer(kind, region, &magazine, plate);
                    let texture = Texture2D::from_image(&pixels);
                    texture.set_filter(FilterMode::Nearest);
                    texture
                });
                body.set_filter(FilterMode::Nearest);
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
                visible: visible_pixels(&image),
                sprite: Sprite {
                    texture,
                    grip: spec.grip,
                },
                silhouette_outline,
                silhouette_fill,
                detachable,
            }
        });
        Self {
            held,
            assembled: Default::default(),
        }
    }

    pub fn draw(&self, kind: WeaponKind, origin: Vec2, pose: HeldPose, flip: bool, tint: Color) {
        self.draw_kit(kind, Default::default(), origin, pose, flip, tint)
    }
    pub fn draw_kit(
        &self,
        kind: WeaponKind,
        kit: WeaponAttachments,
        origin: Vec2,
        pose: HeldPose,
        flip: bool,
        tint: Color,
    ) {
        let scale = match kind {
            WeaponKind::Spear => vec2(WEAPON_SCALE * LENGTH_SCALE, WEAPON_SCALE),
            WeaponKind::Shotgun => Vec2::splat(shotgun::SPRITE_SCALE),
            _ => Vec2::splat(WEAPON_SCALE),
        };
        self.fitted(kind, kit).draw(origin, pose, flip, tint, scale);
    }

    /// Both halves use the same fitted texture. The hinge remains at the
    /// bottom of the breech even when an optic adds transparent rows.
    pub(crate) fn draw_break_action(
        &self,
        kit: WeaponAttachments,
        origin: Vec2,
        pose: HeldPose,
        left: bool,
        tint: Color,
        progress: f32,
        rounds: u8,
    ) {
        let kind = WeaponKind::S686;
        let sprite = self.fitted(kind, kit);
        let shift = sprite.grip - art(kind).grip;
        let split = 14. + shift.x;
        let hinge_y = 7. + shift.y;
        let (pin, axis) = crate::carbine::break_action(origin, pose, left, progress);
        let sign = if left { -1. } else { 1. };
        let forward = axis * sign;
        let down = forward.perp();
        let h = sprite.texture.height();
        let w = sprite.texture.width();
        for (x, span, direction) in [(0., split, pose.direction), (split, w - split, axis)] {
            let dx = if left { split - (x + span) } else { x - split };
            let corner = pin + vec2(dx, -hinge_y) * WEAPON_SCALE;
            draw_texture_ex(
                &sprite.texture,
                corner.x,
                corner.y,
                tint,
                DrawTextureParams {
                    source: Some(Rect::new(x, 0., span, h)),
                    dest_size: Some(vec2(span, h) * WEAPON_SCALE),
                    pivot: Some(pin),
                    rotation: (direction * sign).to_angle(),
                    flip_x: left,
                    ..Default::default()
                },
            );
        }
        if !(0.33..0.76).contains(&progress) { return; }
        for i in 0..rounds.min(2) {
            let t = ((progress - 0.33 - 0.08 * i as f32) / 0.33).clamp(0., 1.);
            if t <= 0. || t >= 1. { continue; }
            let chamber = pin - down * (4.6 - i as f32 * 2.6);
            let ease = t * t * (3. - 2. * t);
            let tail = chamber - (axis * 8. + down * 9.) * (1. - ease);
            let tip = tail + axis * 4.2;
            for (start, end, width, color) in [
                (tail - axis, tip, 3., color_u8!(29, 25, 31, 255)),
                (tail, tip, 1.8, color_u8!(206, 64, 39, 255)),
                (tail - axis, tail + axis * 0.5, 2.2, color_u8!(248, 192, 81, 255)),
            ] {
                draw_line(start.x, start.y, end.x, end.y, width, Color {a: tint.a, ..color});
            }
        }
    }

    pub fn draw_display(&self, kind: WeaponKind, center: Vec2, direction: Vec2) {
        self.display_kit(kind, Default::default(), center, direction)
    }
    pub fn display_kit(
        &self,
        kind: WeaponKind,
        kit: WeaponAttachments,
        center: Vec2,
        direction: Vec2,
    ) {
        let sprite = self.fitted(kind, kit);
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

    pub(crate) fn draw_selector(&self, kind: WeaponKind, cell: Rect) {
        let held = &self.held[kind as usize];
        let dest = selector_rect(held.visible, cell, crate::pixel_text::raster_scale());
        draw_texture_ex(
            &held.sprite.texture,
            dest.x,
            dest.y,
            WHITE,
            DrawTextureParams {
                source: Some(held.visible),
                dest_size: Some(vec2(dest.w, dest.h)),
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
        self.box_kit(
            kind,
            Default::default(),
            center,
            bounds,
            max_scale,
            rotated,
            tint,
        )
    }
    pub fn box_kit(
        &self,
        kind: WeaponKind,
        kit: WeaponAttachments,
        center: Vec2,
        bounds: Vec2,
        max_scale: f32,
        rotated: bool,
        tint: Color,
    ) {
        let texture = &self.fitted(kind, kit).texture;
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

    pub fn draw_hud(
        &self,
        kind: WeaponKind,
        kit: WeaponAttachments,
        center: Vec2,
        bounds: Vec2,
        scale: f32,
        outline: Color,
        fill: Color,
    ) {
        if kit.slots.iter().any(Option::is_some) {
            self.box_kit(kind, kit, center, bounds, scale, false, WHITE);
        } else {
            self.draw_silhouette_box(kind, center, bounds, scale, outline, fill);
        }
    }
    pub fn draw_without_magazine(
        &self,
        kind: WeaponKind,
        mut kit: WeaponAttachments,
        origin: Vec2,
        pose: HeldPose,
        flip: bool,
        tint: Color,
    ) {
        kit.remove(AttachmentSlot::Magazine);
        self.fitted_body(kind, kit, true)
            .draw(origin, pose, flip, tint, Vec2::splat(WEAPON_SCALE));
    }

    pub fn draw_magazine(
        &self,
        kind: WeaponKind,
        plate: Option<crate::attachments::AttachmentKind>,
        flip: bool,
        center: Vec2,
        angle: f32,
        tint: Color,
    ) {
        use crate::attachments::AttachmentKind::{Extended, Quick};
        let variant = match plate {
            Some(Extended) => 1,
            Some(Quick) => 2,
            _ => 0,
        };
        let texture = &self.held[kind as usize].detachable.as_ref().unwrap().1[variant];
        let size = texture.size() * WEAPON_SCALE;
        draw_texture_ex(
            texture,
            center.x - size.x * 0.5,
            center.y - size.y * 0.5,
            tint,
            DrawTextureParams {
                dest_size: Some(size),
                pivot: Some(center),
                flip_x: flip,
                rotation: angle,
                ..Default::default()
            },
        );
    }
}

fn placement(
    origin: Vec2,
    pose: HeldPose,
    flip: bool,
    scale: Vec2,
    width: f32,
    grip: Vec2,
) -> (Vec2, Vec2, f32) {
    let pivot = origin + pose.offset;
    let direction = if flip {
        -pose.direction
    } else {
        pose.direction
    };
    let grip = if flip {
        vec2(width - grip.x, grip.y)
    } else {
        grip
    };
    (pivot, pivot - grip * scale, direction.y.atan2(direction.x))
}

impl Sprite {
    fn draw(&self, origin: Vec2, pose: HeldPose, flip: bool, tint: Color, scale: Vec2) {
        let (pivot, corner, rotation) =
            placement(origin, pose, flip, scale, self.texture.width(), self.grip);
        draw_texture_ex(
            &self.texture,
            corner.x,
            corner.y,
            tint,
            DrawTextureParams {
                dest_size: Some(self.texture.size() * scale),
                pivot: Some(pivot),
                flip_x: flip,
                rotation,
                ..Default::default()
            },
        );
    }
}

// Symmetric padding keeps the same socket pivot for every baseplate.
const MAG_PAD: i32 = 2;

fn magazine_layer(
    kind: WeaponKind,
    region: Rect,
    source: &Image,
    plate: Option<crate::attachments::AttachmentKind>,
) -> Image {
    let mut layer = Image::gen_image_color(
        source.width + 2 * MAG_PAD as u16,
        source.height + 2 * MAG_PAD as u16,
        BLANK,
    );
    let mut blit = |part: &Image, x: i32, y: i32| {
        for j in 0..part.height as u32 {
            for i in 0..part.width as u32 {
                let c = part.get_pixel(i, j);
                if c.a > 0. {
                    layer.set_pixel((x + MAG_PAD) as u32 + i, (y + MAG_PAD) as u32 + j, c);
                }
            }
        }
    };
    blit(source, 0, 0);
    if let Some(plate) = plate {
        let (x, y) = mounts(kind)[AttachmentSlot::Magazine.index()];
        blit(&mounted_part(kind, plate), x - region.x as i32, y - region.y as i32);
    }
    layer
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
    fn magazine_layers_reassemble_for_every_socket_and_direction() {
        use crate::attachments::AttachmentKind::*;
        let mut kinds = 0;
        for kind in WeaponKind::ALL {
            let Some((region, grip)) = kind.magazine_art() else { continue };
            kinds += 1;
            assert_eq!(grip, art(kind).grip, "{kind:?}");
            let raw = load_weapon_image(kind).sub_image(region);
            for plate in [None, Some(Quick), Some(Extended)] {
                let layer = magazine_layer(kind, region, &raw, plate);
                for fore in [None, Some(VerticalGrip), Some(AngledGrip), Some(LightGrip)] {
                    let mut kit = WeaponAttachments::new();
                    for a in [fore, Some(Scope4), Some(Laser), Some(Suppressor)].into_iter().flatten() {
                        kit.install(a, [true; 6]).unwrap();
                    }
                    let (empty, pivot) = compose(kind, kit, true);
                    if let Some(a) = plate { kit.install(a, [true; 6]).unwrap(); }
                    let (full, seated) = compose(kind, kit, false);
                    assert_eq!(pivot, seated);
                    let start = (vec2(region.x, region.y) + seated - grip).as_ivec2() - IVec2::splat(MAG_PAD);
                    for y in 0..full.height as i32 {
                        for x in 0..full.width as i32 {
                            let p = ivec2(x, y) - start;
                            let sample = |img: &Image, x: i32, y: i32| {
                                if (0..img.width as i32).contains(&x) && (0..img.height as i32).contains(&y) {
                                    img.get_pixel(x as u32, y as u32)
                                } else { BLANK }
                            };
                            let c = sample(&layer, p.x, p.y);
                            let result = if c.a > 0. { c } else { sample(&empty, x, y) };
                            assert_eq!(result, sample(&full, x, y), "{kind:?} {plate:?} {fore:?} at {x},{y}");
                        }
                    }
                }
                for i in 0..72 {
                    let aim = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 72.);
                    let left = aim.x < 0.;
                    let pose = HeldPose { direction: aim, offset: vec2(2.25, -3.6) };
                    let origin = vec2(111.3, 150.1);
                    let (center, angle) = crate::carbine::magazine_pose((region, grip), origin, pose, left, 0.);
                    let local = region.center() - grip;
                    let aligned = origin + pose.offset + Vec2::from_angle(angle).rotate(
                        vec2(if left { -local.x } else { local.x }, local.y) * WEAPON_SCALE
                    );
                    assert!(aligned.distance(center) < 0.0001, "{kind:?} {i}");
                    let mut kit = WeaponAttachments::new();
                    if let Some(a) = plate { kit.install(a, [true; 6]).unwrap(); }
                    let mut fx = crate::carbine::CarbineEffects::default();
                    fx.drop_magazine_visuals(kind, kit, origin, pose, left, 10.);
                    let m = &fx.magazines[0];
                    assert_eq!(m.magazine_left, left);
                    assert_eq!(m.magazine_plate, plate);
                    assert_eq!(m.magazine_kind, Some(kind));
                    let offset = crate::carbine::reload_offset(kind, left, 0.2);
                    assert!((m.ground - Vec2::Y * m.height).distance(center + offset) < 0.0001);
                }
            }
        }
        assert_eq!(kinds, 12);
    }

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
            let fill_count = fill.get_image_data().iter().filter(|px| px[3] > 0).count();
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
        // Verify all 10 new v26 weapons have crisp binary alpha, opaque grips, and clean 6-slot composition.
        use crate::attachments::AttachmentKind::*;
        let new_guns = [
            (WeaponKind::S686, (34, 9)),
            (WeaponKind::S12K, (33, 11)),
            (WeaponKind::Akm, (32, 11)),
            (WeaponKind::M16A4, (32, 11)),
            (WeaponKind::Groza, (31, 13)),
            (WeaponKind::Pp19Bizon, (28, 10)),
            (WeaponKind::Mp5, (26, 11)),
            (WeaponKind::Mini14, (34, 10)),
            (WeaponKind::Slr, (37, 10)),
            (WeaponKind::Mk14, (38, 10)),
        ];
        for (kind, size) in new_guns {
            let spec = art(kind);
            let image = load_weapon_image(kind);
            assert_eq!((image.width, image.height), size, "{}", kind.label());
            assert!(
                image
                    .get_image_data()
                    .iter()
                    .all(|px| matches!(px[3], 0 | 255)),
                "{}",
                kind.label()
            );
            assert_eq!(
                image.get_pixel(spec.grip.x as u32, spec.grip.y as u32).a,
                1.0,
                "grip transparent for {}",
                kind.label()
            );
            let mut full = WeaponAttachments::new();
            for a in [Suppressor, VerticalGrip, Scope4, Extended, Stock, Laser] {
                full.install(a, [true; 6]).unwrap();
            }
            let (out, grip) = compose(kind, full, false);
            assert!(out.width >= size.0 && out.height >= size.1);
            assert!(grip.x >= 0. && grip.y >= 0.);
        }
        // M16A4 folds carry handle when mounting an optic.
        let mut m16_optic = WeaponAttachments::new();
        m16_optic.install(RedDot, [true; 6]).unwrap();
        let (m16_img, _) = compose(WeaponKind::M16A4, m16_optic, false);
        assert_eq!(m16_img.get_pixel(8, 0).a, 0.0);
        // Groza folds factory front grip when mounting a custom foregrip.
        let mut groza_grip = WeaponAttachments::new();
        groza_grip.install(LightGrip, [true; 6]).unwrap();
        let (groza_img, _) = compose(WeaponKind::Groza, groza_grip, false);
        assert_eq!(groza_img.get_pixel(27, 10).a, 0.0);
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
                let pose = kind.pose(
                    if flip { -Vec2::X } else { Vec2::X },
                    flip,
                    &Default::default(),
                    0.,
                );
                std::fs::write(
                    dir.join(format!("{kind:?}-{flip}.txt")),
                    format!(
                        "{} {} {} {} {}",
                        grip.x, grip.y, pose.offset.x, pose.offset.y, WEAPON_SCALE
                    ),
                )
                .unwrap();
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn preview_image(kind: WeaponKind, kit: WeaponAttachments) -> Image {
    compose(kind, kit, false).0
}

#[test]
fn iron_sight_layers_restore_after_swaps() {
    use crate::attachments::AttachmentKind::*;
    use WeaponKind::*;
    for (kind, tips) in [
        (Pistol, &[(3, 0), (4, 0), (12, 0), (13, 0)][..]),
        (Catalog2, &[(8, 0), (17, 0)]),
        (Carbine, &[(7, 0), (8, 0), (9, 0), (14, 0), (15, 0)]),
        (Rifle, &[(13, 0), (14, 0), (15, 0), (33, 1), (34, 1)]),
        (Shotgun, &[(15, 0), (16, 0), (34, 0)]),
        (Frost, &[]),
        (Crossbow, &[]),
    ] {
        let bare = load_weapon_image(kind);
        let mut folded = bare.clone();
        fold_iron_sights(kind, &mut folded);
        for y in 0..bare.height as u32 {
            for x in 0..bare.width as u32 {
                let original = bare.get_pixel(x, y);
                let expected = if tips.contains(&(x, y)) {
                    assert_eq!(original.a, 1.);
                    BLANK
                } else {
                    original
                };
                assert_eq!(folded.get_pixel(x, y), expected, "{kind:?} at {x},{y}");
            }
        }
        for detached in [false, true] {
            for extras in [&[][..], &[Stock, Laser, Suppressor, VerticalGrip]] {
                let mut kit = WeaponAttachments::new();
                for &a in extras {
                    kit.install(a, [true; 6]).unwrap();
                }
                let (before, grip) = compose(kind, kit, detached);
                let mut enabled = [true; 6];
                enabled[AttachmentSlot::Optic.index()] = false;
                assert_eq!(kit.install(RedDot, enabled), Err(RedDot));
                assert_eq!(compose(kind, kit, detached).0.bytes, before.bytes);
                for a in [RedDot, Scope4, Scope8, RedDot] {
                    kit.install(a, [true; 6]).unwrap();
                    let (img, pivot) = compose(kind, kit, detached);
                    let offset = pivot - art(kind).grip;
                    let optic = mounted_part(kind, a);
                    let (cx, base) = match (kind, a) {
                        (Catalog2, RedDot) => (11, 0),
                        (Shotgun, RedDot) => (19, 1),
                        _ => mounts(kind)[AttachmentSlot::Optic.index()],
                    };
                    for &(x, y) in tips {
                        // The carbine and shotgun bases can cover a sight pixel.
                        let i = x as i32 - cx + optic.width as i32 / 2;
                        let j = y as i32 - base + optic.height as i32;
                        let expected = if (0..optic.width as i32).contains(&i)
                            && (0..optic.height as i32).contains(&j)
                            && optic.get_pixel(i as u32, j as u32).a > 0.
                        {
                            optic.get_pixel(i as u32, j as u32)
                        } else if a == RedDot && matches!(kind, Pistol | Catalog2 | Shotgun) {
                            bare.get_pixel(x, y)
                        } else {
                            BLANK
                        };
                        assert_eq!(
                            img.get_pixel(x + offset.x as u32, y + offset.y as u32),
                            expected,
                            "{kind:?} {a:?} at {x},{y}"
                        );
                    }
                    let mut fresh = WeaponAttachments::new();
                    for &part in extras.iter().chain([a].iter()) {
                        fresh.install(part, [true; 6]).unwrap();
                    }
                    assert_eq!(img.bytes, compose(kind, fresh, detached).0.bytes);
                }
                assert_eq!(kit.remove(AttachmentSlot::Optic), Some(RedDot));
                let (after, pivot) = compose(kind, kit, detached);
                assert_eq!(pivot, grip);
                assert_eq!(after.bytes, before.bytes);
            }
        }
    }
}

#[test]
fn laser_clears_foregrip_and_magazine() {
    use crate::attachments::AttachmentKind::*;
    for kind in WeaponKind::ALL.into_iter().skip(3) {
        let (x, y) = mounts(kind)[Laser.slot().index()];
        let lamp = mounted_part(kind, Laser);
        for detached in [false, true] {
            let mut kit = WeaponAttachments::new();
            for part in [VerticalGrip, Suppressor, Scope8, Stock] {
                kit.install(part, [true; 6]).unwrap();
            }
            if !detached {
                kit.install(Extended, [true; 6]).unwrap();
            }
            let (before, pivot) = compose(kind, kit, detached);
            kit.install(Laser, [true; 6]).unwrap();
            let (after, grip) = compose(kind, kit, detached);
            assert_eq!(pivot, grip);
            let offset = grip - art(kind).grip;
            for j in 0..lamp.height as i32 {
                for i in 0..lamp.width as i32 {
                    let color = lamp.get_pixel(i as u32, j as u32);
                    if color.a == 0. {
                        continue;
                    }
                    for part in [
                        VerticalGrip,
                        AngledGrip,
                        LightGrip,
                        Suppressor,
                        FlashHider,
                        Choke,
                        Extended,
                        Quick,
                    ] {
                        let (px, py) = mounts(kind)[part.slot().index()];
                        let other = mounted_part(kind, part);
                        let (u, v) = ((x + i - px) as u32, (y + j - py) as u32);
                        if u < other.width as u32 && v < other.height as u32 {
                            assert_eq!(other.get_pixel(u, v).a, 0., "{kind:?} {part:?}");
                        }
                    }
                    let u = (x + i) as u32 + offset.x as u32;
                    let v = (y + j) as u32 + offset.y as u32;
                    assert_eq!(after.get_pixel(u, v), color, "{kind:?}");
                }
            }
            kit.remove(Laser.slot());
            assert_eq!(compose(kind, kit, detached).0.bytes, before.bytes);
        }
    }
}

#[test]
fn attachment_offscreen_layers() {
    use crate::attachments::AttachmentKind::*;
    let output = std::env::var_os("LANTERN_ART_OUT").map(std::path::PathBuf::from);
    for a in crate::attachments::AttachmentKind::ALL {
        if let Some(out) = &output {
            crate::gear_art::build_attachment_image(a)
                .export_png(out.join(format!("{a:?}.png")).to_str().unwrap());
        }
    }
    for kind in WeaponKind::ALL.into_iter().skip(3) {
        let bare = load_weapon_image(kind);
        if let Some(out) = &output {
            for flip in [false, true] {
                let aim = if flip { -Vec2::X } else { Vec2::X };
                let pose = kind.pose(aim, flip, &Default::default(), 0.);
                let scale = if kind == WeaponKind::Shotgun {
                    shotgun::SPRITE_SCALE
                } else {
                    WEAPON_SCALE
                };
                std::fs::write(
                    out.join(format!("{kind:?}-held-{flip}.txt")),
                    format!("{} {} {}", pose.offset.x, pose.offset.y, scale),
                )
                .unwrap();
            }
        }
        for part in crate::attachments::AttachmentKind::ALL {
            let mut kit = WeaponAttachments::new();
            kit.install(part, [true; 6]).unwrap();
            let (fitted, pivot) = compose(kind, kit, false);
            if let Some(out) = &output {
                let path = out.join(format!("{kind:?}-{part:?}"));
                fitted.export_png(path.with_extension("png").to_str().unwrap());
                std::fs::write(path.with_extension("txt"), format!("{} {}", pivot.x, pivot.y))
                    .unwrap();
            }
            assert_ne!(fitted.bytes, bare.bytes, "{kind:?} {part:?}");
            if matches!(part, Extended | Quick | Stock) {
                assert_eq!(pivot, art(kind).grip);
                assert!(fitted.height <= bare.height + 2);
                assert_eq!(fitted.width, bare.width);
                for y in 0..bare.height as u32 {
                    for x in 0..bare.width as u32 {
                        if bare.get_pixel(x, y).a > 0. {
                            assert!(fitted.get_pixel(x, y).a > 0.);
                        }
                    }
                }
            }
        }
        for (name, parts) in [
            ("original", &[][..]),
            ("bare", &[][..]),
            ("dot", &[RedDot]),
            ("extended", &[Extended]),
            ("quick", &[Quick]),
            ("removed", &[Extended, Scope8, Stock]),
            ("scope", &[Scope8]),
            (
                "full",
                &[Scope8, Suppressor, VerticalGrip, Extended, Stock, Laser],
            ),
            (
                "alt",
                &[RedDot, MuzzleBrake, VerticalGrip, Quick, Stock, Laser],
            ),
            ("mid", &[Scope4]),
            (
                "light",
                &[Scope2, FlashHider, LightGrip, Extended, LightStock, Laser],
            ),
            (
                "angled",
                &[Scope2, Choke, AngledGrip, Quick, LightStock, Laser],
            ),
            ("grip-laser", &[VerticalGrip, Laser]),
            ("mid-laser", &[Scope4, VerticalGrip, Laser]),
        ] {
            let mut kit = WeaponAttachments::new();
            for &a in parts {
                kit.install(a, [true; 6]).unwrap();
            }
            if name == "removed" {
                for &a in parts {
                    assert_eq!(kit.remove(a.slot()), Some(a));
                }
            }
            let (img, grip) = if name == "original" {
                (factory_image(kind), art(kind).grip)
            } else {
                compose(kind, kit, false)
            };
            if name == "bare" || name == "removed" {
                let original = factory_image(kind);
                assert_eq!(grip, art(kind).grip);
                assert_eq!((img.width, img.height), (original.width, original.height));
                for y in 0..img.height as u32 {
                    for x in 0..img.width as u32 {
                        let expected =
                            if kind == WeaponKind::Frost && (13..25).contains(&x) && y < 3 {
                                BLANK
                            } else {
                                original.get_pixel(x, y)
                            };
                        assert_eq!(img.get_pixel(x, y), expected, "{kind:?} at {x},{y}");
                    }
                }
            }
            if matches!(name, "full" | "light" | "angled")
                && let Some((region, _)) = kind.magazine_art()
            {
                let mut reloading = kit;
                reloading.remove(AttachmentSlot::Magazine);
                let (body, pivot) = compose(kind, reloading, true);
                let offset = pivot - art(kind).grip;
                for j in 0..region.h as u32 {
                    for i in 0..region.w as u32 {
                        assert_eq!(
                            body.get_pixel(
                                (region.x + offset.x) as u32 + i,
                                (region.y + offset.y) as u32 + j
                            )
                            .a,
                            0.
                        );
                    }
                }
            }
            if let Some(out) = &output {
                img.export_png(out.join(format!("{kind:?}-{name}.png")).to_str().unwrap());
                std::fs::write(
                    out.join(format!("{kind:?}-{name}.txt")),
                    format!("{} {}", grip.x, grip.y),
                )
                .unwrap();
            }
            if name == "removed" {
                continue;
            }
            if name == "dot" {
                let mut swapped = kit;
                for scope in [Scope4, Scope8] {
                    assert_eq!(swapped.install(scope, [true; 6]), Ok(Some(RedDot)));
                    let mut single = WeaponAttachments::new();
                    single.install(scope, [true; 6]).unwrap();
                    assert_eq!(
                        compose(kind, swapped, false).0.bytes,
                        compose(kind, single, false).0.bytes
                    );
                    assert_eq!(swapped.install(RedDot, [true; 6]), Ok(Some(scope)));
                    assert_eq!(compose(kind, swapped, false).0.bytes, img.bytes);
                }
            }
            for &a in parts {
                assert_eq!(kit.remove(a.slot()), Some(a));
            }
            assert_eq!(
                compose(kind, kit, false).0.bytes,
                load_weapon_image(kind).bytes
            );
        }
    }
}

#[test]
fn selector_icons_native_pixels() {
    let out = std::env::var_os("LANTERN_SELECTOR_OUT").map(std::path::PathBuf::from);
    for kind in WeaponKind::ALL {
        let image = load_weapon_image(kind);
        let codex = preview_image(kind, Default::default());
        assert_eq!(image.bytes, codex.bytes);
        let src = visible_pixels(&image);
        assert!(src.w > 0. && src.h > 0.);
        for scale in 1..=8 {
            let raster = scale as f32;
            let cell = Rect::new(0., 0., 51., 23.);
            let dest = selector_rect(src, cell, raster);
            let ratio = dest.w * raster / src.w;
            assert!((ratio - ratio.round()).abs() < 0.001 && ratio >= 1.);
            assert!((ratio - dest.h * raster / src.h).abs() < 0.001);
            assert!(dest.x >= 1. && dest.y >= 1.);
            assert!(dest.right() <= 50. && dest.bottom() <= 22.);
            assert!((dest.center() - cell.center()).abs().max_element() * raster <= 0.501);
            if scale == 3 {
                println!("{kind:?} {src:?} -> {dest:?} {ratio}x");
                if let Some(out) = &out {
                    // Top-down RGBA, unlike export_png's render-target row order.
                    std::fs::write(out.join(format!("{kind:?}.rgba")), &image.bytes).unwrap();
                    let meta = [image.width as f32, image.height as f32, src.x, src.y, src.w,
                        src.h, dest.x * raster, dest.y * raster, ratio].map(|v| v.round() as u32);
                    std::fs::write(out.join(format!("{kind:?}.json")), serde_json::to_vec(&meta).unwrap()).unwrap();
                }
            }
        }
    }
}

#[test]
fn parity_raster_vs_launch() {
    use crate::{
        game::Game, arena::Map, weapon::GRIP_HEIGHT, attachments::AttachmentKind::*,
        grenade::Loadout,
    };
    let mut profiles = crate::weapon_settings::WeaponProfiles::default();
    for kind in WeaponKind::ALL {
        profiles.select_parts(kind, AttachmentSlot::Tactical, Laser.bit());
    }
    let mut game = Game::with_tuning(
        Map::Training,
        Default::default(),
        Default::default(),
        profiles,
    );
    let map = game.live_map();
    let b = game.battle.as_ref().unwrap();
    let p = &mut game.player;
    let mut cases = 0;
    for kind in [
        WeaponKind::Carbine,
        WeaponKind::Shotgun,
        WeaponKind::Crossbow,
    ]
    .into_iter()
    .chain(crate::weapon::FIREARMS.iter().map(|a| a.kind))
    {
        for part in [
            None,
            Some(MuzzleBrake),
            Some(Suppressor),
            Some(FlashHider),
            Some(Choke),
        ] {
            p.loadout = Loadout::single_weapon(kind);
            p.apply_active_slot(true);
            let slot = p.loadout.active;
            let kit = p.loadout.slot_attachments_mut(slot).unwrap();
            kit.slots[AttachmentSlot::Muzzle.index()] = part;
            kit.slots[AttachmentSlot::Tactical.index()] = Some(Laser);
            let kit = *kit;
            let (img, grip) = compose(kind, kit, false);
            let col = (0..img.width as u32)
                .rev()
                .find(|&x| (0..img.height as u32).any(|y| img.get_pixel(x, y).a > 0.))
                .unwrap();
            let rows: Vec<_> = (0..img.height as u32)
                .filter(|&y| img.get_pixel(col, y).a > 0.)
                .collect();
            let edge = vec2(
                col as f32 + 1.,
                (rows[0] + rows.last().unwrap() + 1) as f32 / 2.,
            );
            let scale = Vec2::splat(if kind == WeaponKind::Shotgun {
                shotgun::SPRITE_SCALE
            } else {
                WEAPON_SCALE
            });
            p.shotgun.spread_mult = 0.;
            p.carbine.spread_mult = 0.;
            p.crossbow.spread_mult = 0.;
            for &skin in crate::hero::HeroSkin::ALL {
                p.skin=skin;
                for deg in (0..=360).map(|i|i as f32).chain([89.999,90.001,269.999,270.001]) {
                    let d=Vec2::from_angle(deg.to_radians());
                    p.aim=d;
                    let left=d.x<0.;p.facing_left=left;
                    let pose=p.weapon_pose(kind);
                    let origin=crate::carbine::aligned_grip(p.render_grip_origin(),skin,left,kind,kit,pose);
                    let (pivot,corner,angle)=placement(origin,pose,left,scale,img.width as f32,grip);
                    let texel=if left{vec2(img.width as f32-edge.x,edge.y)}else{edge};
                    let painted=pivot+(corner+texel*scale-pivot).rotate(Vec2::from_angle(angle));
                    let check=|pos:Vec2,dir:Vec2|{
                        let err=painted.distance(pos-Vec2::Y*GRIP_HEIGHT);
                        assert!(err<0.001,"{kind:?} {part:?} {deg} {err} {edge:?}");
                        assert!(dir.normalize().distance(d)<0.00001);
                    };
                    let beam=b.laser(0,Some(p)).unwrap();
                    assert!(beam.start.distance(painted)<0.001);
                    let pos=p.pos;
                    let mut emitted=0;
                    match kind{
                        WeaponKind::Shotgun=>{p.launch_shell(map,1,d,None,|pellet|{check(pellet.origin,pellet.direction);emitted+=1;});}
                        WeaponKind::Crossbow=>p.launch_bolts(map,d,|bolt|{check(bolt.pos,bolt.vel);emitted+=1;}),
                        _=>p.launch_magazine(1,|pellet,flash|{
                            check(pellet.origin+pellet.visible_after*pellet.direction,pellet.direction);
                            if let Some(s)=flash{assert!(s.muzzle.distance(painted)<0.001);assert_eq!(s.intensity==0.,matches!(part,Some(Suppressor|FlashHider)));}
                            emitted+=1;
                        },d),
                    }
                    p.pos = pos;
                    assert!(emitted > 0);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, (3 + crate::weapon::FIREARMS.len()) * 5 * 5 * 365);
}
