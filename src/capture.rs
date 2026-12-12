use crate::{
    arena::HEIGHT,
    localization::{Language, settings_dir},
    pixel_text::{label, width},
};
use macroquad::prelude::*;
use std::{
    fs,
    io::{self, BufWriter},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub struct Capture {
    notice: Option<(bool, f64)>,
}
impl Capture {
    pub fn update(&mut self, canvas: &Texture2D, origin: Vec2, scale: f32, lang: Language) {
        if is_key_pressed(KeyCode::F12) {
            let saved = save(canvas.get_texture_data()).is_ok();
            self.notice = Some((saved, get_time() + 1.5));
        }
        if let Some((ok, until)) = self.notice
            && get_time() < until
        {
            let message = if ok {
                lang.text("SCREENSHOT SAVED", "截图已保存")
            } else {
                lang.text("SCREENSHOT FAILED", "截图保存失败")
            };
            let p = origin + vec2(8., HEIGHT - 40.) * scale;
            draw_rectangle(
                p.x - 3. * scale,
                p.y - 2. * scale,
                width(message, scale) + 6. * scale,
                14. * scale,
                color_u8!(15, 26, 33, 230),
            );
            label(message, p.x, p.y, scale, WHITE);
        }
    }
}

fn save(image: Image) -> io::Result<()> {
    let dir = settings_dir().join("screenshots");
    fs::create_dir_all(&dir)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let final_file = dir.join(format!("lantern-{stamp}-{}.png", std::process::id()));
    let temp = final_file.with_extension("tmp");
    let file = fs::File::create_new(&temp)?;
    let write = || -> io::Result<()> {
        let mut encoder = png::Encoder::new(
            BufWriter::new(file),
            u32::from(image.width),
            u32::from(image.height),
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        let stride = usize::from(image.width) * 4;
        let mut pixels = Vec::with_capacity(image.bytes.len());
        for row in image.bytes.chunks_exact(stride).rev() {
            pixels.extend_from_slice(row);
        }
        writer.write_image_data(&pixels)?;
        writer.finish()?;
        fs::rename(&temp, &final_file)
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
