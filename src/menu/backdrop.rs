//! Dusk at the three deployment sites. All coordinates use the 480 x 270 game canvas.
use super::*;
use crate::hero::{HeroAnimation, HeroArt, HeroSkin};
use widgets::{
    BORDER_SUBTLE, SURFACE_1, SURFACE_2, draw_flat_panel, draw_hgrad_rect, draw_radial_glow,
    draw_vgrad_rect,
};
fn upload_scene(bytes: &[u8]) -> Texture2D {
    let tex = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
    tex.set_filter(FilterMode::Nearest);
    #[cfg(feature = "review")]
    eprintln!("scene upload {}x{}", tex.width(), tex.height());
    tex
}

thread_local! {
    static SCENES:[Texture2D;3]=[
        include_bytes!("../../assets/lobby/valley.png").as_slice(),
        include_bytes!("../../assets/lobby/kiln.png").as_slice(),
        include_bytes!("../../assets/lobby/base.png").as_slice()
    ].map(upload_scene);
}
pub fn picture(i: usize, r: Rect, a: f32) {
    SCENES.with(|set| {
        draw_texture_ex(
            &set[i],
            r.x,
            r.y,
            with_alpha(WHITE, a),
            DrawTextureParams {
                dest_size: Some(r.size()),
                ..Default::default()
            },
        )
    });
}
pub fn landscape(mode: usize, t: f32) {
    scene(mode, t, [0.; 3]);
}
fn scene(mode: usize, t: f32, mix: [f32; 3]) {
    let frame = Rect::new(0., 0., 480., 270.);
    let mut sum = 0.;
    for (i, w) in mix.into_iter().enumerate() {
        if w > 0. {
            sum += w;
            picture(i, frame, w / sum);
        }
    }
    if sum == 0. {
        picture(mode, frame, 1.);
    }
    let ink = Color::from_hex(0x07111d);
    let light = Color::from_hex([0xffca63, 0xff7136, 0x8ceafa][mode]);
    let lamps = [
        [(207., 152.), (414., 158.)],
        [(148., 105.), (391., 95.)],
        [(81., 68.), (346., 64.)],
    ];
    for (x, y) in lamps[mode] {
        draw_radial_glow(
            vec2(x, y),
            42.,
            with_alpha(light, 0.16 + 0.06 * (t * [2., 8., 1.][mode] + x).sin()),
            24,
        );
    }
    if mode == 2 {
        for x in [171., 294.] {
            draw_triangle(
                vec2(x, 39.),
                vec2(x - 47., 180.),
                vec2(x + 21., 180.),
                with_alpha(light, 0.045),
            );
        }
    }
    for j in 0..48 {
        let f = j as f32;
        let x = (f * 139. + 14. * (f + t * 0.55).sin()).rem_euclid(480.);
        let y = 65. + (f * 83. - t * [4., 18., 2.][mode] * (1. + f % 3.)).rem_euclid(168.);
        draw_rectangle(
            x,
            y,
            1.,
            if mode == 1 { 2. } else { 1. },
            with_alpha(light, 0.32 + 0.29 * (t * 2. + f).sin()),
        );
    }
    draw_vgrad_rect(Rect::new(0., 0., 480., 40.), ink, with_alpha(ink, 0.));
    draw_vgrad_rect(
        Rect::new(0., 190., 480., 80.),
        with_alpha(ink, 0.),
        with_alpha(ink, 0.7),
    );
    for x in [0., 370.] {
        let a = with_alpha(ink, 0.44);
        let b = with_alpha(ink, 0.);
        draw_hgrad_rect(
            Rect::new(x, 0., 110., 270.),
            if x == 0. { a } else { b },
            if x == 0. { b } else { a },
        );
    }
}
pub fn portrait(i: usize) -> Rect {
    Rect::new(
        298. + (i % 2) as f32 * 84.,
        107. + (i / 2) as f32 * 39.,
        80.,
        36.,
    )
}
pub fn actor(art: &HeroArt, skin: HeroSkin, anim: &HeroAnimation, p: Vec2, s: f32) {
    draw_ellipse(p.x, p.y, 14. * s, 2.5 * s, 0., Color::new(0., 0., 0., 0.48));
    art.stage(skin, anim, p, s);
}

pub fn stage(
    menu_sys: &mut MenuSystem,
    hero: &HeroArt,
    weapons: &WeaponSprites,
    dt: f32,
    time: f32,
) {
    let m = menu_sys;
    let mode = if m.character {
        0
    } else {
        m.hover_mode.unwrap_or(m.selection)
    };
    if m.mix == [0.; 3] {
        m.mix[mode] = 1.;
    }
    let old = 1. - m.mix[mode];
    if old > 0. {
        let step = (dt / 0.22).min(old);
        for w in &mut m.mix {
            *w *= 1. - step / old;
        }
        m.mix[mode] = 1. - old + step;
    }
    scene(mode, time, m.mix);
    if !matches!(
        m.stack.top(),
        Some(MenuPage::MainMenu | MenuPage::Solo | MenuPage::Multiplayer | MenuPage::Character)
    ) {
        draw_rectangle(0., 0., 480., 270., color_u8!(10, 17, 24, 178));
        return;
    }
    let run = m.character && m.pose == 1;
    m.anim.advance(dt, run, run, false);
    if m.character {
        let r = Rect::new(290., 40., 180., 220.);
        draw_flat_panel(r, with_alpha(SURFACE_1, 0.94), BORDER_SUBTLE);
        for (i, &skin) in HeroSkin::ALL.iter().enumerate() {
            let r = portrait(i);
            draw_rectangle(
                r.x,
                r.y,
                r.w,
                r.h,
                if skin == m.skin {
                    color_u8!(48, 40, 26, 236)
                } else {
                    with_alpha(SURFACE_2, 0.92)
                },
            );
            hero.stage(
                skin,
                &Default::default(),
                vec2(r.x + 19., r.bottom() - 4.),
                0.85,
            );
        }
    }
    let x = if m.character { 163. } else { 245. };
    let y = 198.;
    let glow_col = Color::from_hex([0xffc15e, 0xff7838, 0x76e0f5][mode]);
    draw_radial_glow(vec2(x, y - 16.), 52., with_alpha(glow_col, 0.22), 32);
    // Crisp 2x integer pixel scale avoids non-integer nearest-neighbor shimmer.
    actor(hero, m.skin, &m.anim, vec2(x, y), 2.0);
    if !m.character || m.pose == 2 {
        let kind = if m.character {
            crate::weapon::WeaponKind::ALL[m.weapon]
        } else {
            crate::weapon::WeaponKind::Carbine
        };
        let weapon_scale = if kind == crate::weapon::WeaponKind::Shotgun {
            1.8
        } else {
            2.0
        };
        weapons.draw_sprite_box(
            kind,
            vec2(x + 14., y - 16.),
            vec2(96., 32.),
            weapon_scale,
            false,
            WHITE,
        );
    }
}
