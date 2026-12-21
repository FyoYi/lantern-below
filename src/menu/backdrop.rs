//! Dusk at the three deployment sites. All coordinates use the 480 x 270 game canvas.
use super::*;
use crate::hero::{HeroAnimation, HeroArt, HeroSkin};
use widgets::{draw_hgrad_rect, lerp_color};
pub fn landscape(mode: usize, t: f32) {
    let (sky, light, ground) = [
        (0x233352, 0xffac62, 0x143542),
        (0x341f33, 0xf16531, 0x322534),
        (0x122037, 0x6edfff, 0x20304a),
    ][mode];
    let col = |hex: u32| Color::from_hex(hex);
    let lit = col(light);
    let ink = col(0x080f1a);
    draw_vgrad_rect(Rect::new(0., 0., 480., 149.), col(sky), lit);
    draw_circle(322., 91., 24., lerp_color(lit, WHITE, 0.6));
    draw_radial_glow(vec2(322., 91.), 89., with_alpha(lit, 0.35), 36);
    let hash = |i: i32| ((i * 739 + 31) * (i * 19 + 23) % 101) as f32 / 101.;
    for k in 0..3 {
        let c = lerp_color(col(ground), lit, 0.32 - k as f32 * 0.13);
        for i in 0..120 {
            let x = i as f32 * 4.;
            let y = (98. + 17. * k as f32 + 13. * (x * 0.026 + k as f32).sin()
                - hash(i + k * 31) * 9.)
                .floor();
            draw_rectangle(x, y, 4., 160. - y, c);
        }
    }
    draw_vgrad_rect(Rect::new(0., 147., 480., 123.), col(ground), ink);
    if mode == 0 {
        for i in 0..170 {
            let x = hash(i) * 476.;
            let y = 148. + hash(i + 53) * 34.;
            draw_rectangle(
                x,
                y,
                3. + hash(i + 11) * 15.,
                1.,
                with_alpha(lit, if (x - 317.).abs() < 34. { 0.55 } else { 0.13 }),
            );
        }
        for i in 0..46 {
            let x = hash(i) * 480.;
            let h = 20. + hash(i + 33) * 110.;
            if (x - 270.).abs() < 76. {
                continue;
            }
            let y = 151. + hash(i + 11) * 22.;
            draw_rectangle(x - 2., y - h, 4., h, ink);
            for j in 0..19 {
                let d = j as f32;
                let w = (d * 0.8 + hash(i + j) * 5.).floor();
                draw_rectangle(
                    x - w + (t + i as f32).sin() * (1. - d / 20.),
                    y - h + d * h / 28.,
                    w * 2.,
                    h / 25.,
                    lerp_color(ink, col(ground), hash(i) * 0.68),
                );
            }
        }
        for (x, y) in [(132., 157.), (378., 171.)] {
            draw_triangle(
                vec2(x - 46., y),
                vec2(x, y - 47.),
                vec2(x + 46., y),
                col(0x754334),
            );
            draw_triangle(
                vec2(x - 24., y),
                vec2(x, y - 46.),
                vec2(x + 46., y),
                col(0x312536),
            );
            draw_triangle(
                vec2(x - 10., y),
                vec2(x, y - 32.),
                vec2(x + 12., y),
                col(0xe48841),
            );
        }
    } else {
        for i in 0..18 {
            let x = i as f32 * 30.;
            let y = if mode == 1 { 59. + hash(i) * 72. } else { 68. };
            if (x - 255.).abs() < 63. {
                continue;
            }
            draw_rectangle(x, y, 28., 183. - y, ink);
            draw_rectangle(x, y, 4., 183. - y, col(ground));
            for j in 0..4 {
                draw_rectangle(
                    x + 6.,
                    y + 7. + j as f32 * 11.,
                    if mode == 1 { 5. } else { 19. },
                    2.,
                    with_alpha(lit, hash(i + j)),
                );
            }
            if mode == 2 {
                draw_line(x, y, x + 28., 160., 2., col(ground));
            }
        }
    }
    if mode == 0 {
        for i in 0..15 {
            for j in 0..3 {
                crate::view::valley::ground_at(
                    384,
                    ivec2(145 + i, 172 + j),
                    vec2(i as f32 * 32., 179. + j as f32 * 32.),
                );
            }
        }
        draw_rectangle(0., 179., 480., 91., color_u8!(6, 12, 17, 166));
    }
    for y in 0..13 {
        let h = y as f32;
        let w = 96. + h * 12.;
        draw_rectangle(
            253. - w,
            181. + h * 7.,
            w * 2.,
            6.,
            lerp_color(ink, col(ground), 0.52 + hash(y) * 0.4),
        );
        draw_rectangle(253. - w, 181. + h * 7., w * 2., 1., with_alpha(lit, 0.13));
    }
    for x in [57., 178., 345., 443.] {
        let y = if x < 80. || x > 420. { 92. } else { 133. };
        draw_rectangle(x - 2., y, 4., 189. - y, ink);
        draw_rectangle(x - 3., y, 19., 3., ink);
        draw_rectangle(x + 8., y + 4., 7., 10., lit);
        draw_rectangle(x + 9., y + 5., 4., 7., WHITE);
        draw_radial_glow(
            vec2(x + 11., y + 9.),
            38. + (t * 3. + x).sin() * 3.,
            with_alpha(lit, 0.56),
            24,
        );
    }
    draw_radial_glow(vec2(254., 187.), 89., with_alpha(lit, 0.26), 36);
    for i in 0..85 {
        let x = hash(i) * 480. + (t + i as f32).sin() * 6.;
        let y = (hash(i + 7) * 244. - t * (6. + hash(i) * 12.)).rem_euclid(244.);
        draw_rectangle(x, y, 1.5, 1.5, with_alpha(lit, hash(i + 3)));
    }
    draw_hgrad_rect(
        Rect::new(0., 0., 150., 270.),
        with_alpha(ink, 0.86),
        with_alpha(ink, 0.),
    );
    draw_hgrad_rect(
        Rect::new(369., 0., 111., 270.),
        with_alpha(ink, 0.),
        with_alpha(ink, 0.8),
    );
    draw_vgrad_rect(Rect::new(0., 203., 480., 67.), with_alpha(ink, 0.), ink);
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
    landscape(menu_sys.selection, time);
    if menu_sys.character {
        for (i, &skin) in HeroSkin::ALL.iter().enumerate() {
            let y = 55. + i as f32 * 32.;
            draw_rectangle(9., y, 33., 29., color_u8!(16, 27, 39, 245));
            hero.stage(skin, &menu_sys.anim, vec2(26., y + 27.), 0.78);
        }
    }
    let running = menu_sys.character && menu_sys.pose == 1;
    menu_sys.anim.advance(dt, running, running, false);
    let size = if menu_sys.character { 3.4 } else { 2.9 };
    let breath = (time * 3.).sin() * 1.2;
    actor(
        hero,
        menu_sys.skin,
        &menu_sys.anim,
        vec2(254., 207. + breath),
        size,
    );
    if !menu_sys.character || menu_sys.pose == 2 {
        weapons.draw_sprite_box(
            crate::weapon::WeaponKind::Carbine,
            vec2(276., 174. + breath),
            vec2(67., 24.),
            3.,
            false,
            WHITE,
        );
    }
}
