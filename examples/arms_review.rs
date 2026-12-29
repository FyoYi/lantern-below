use lantern_below::{
    attachments::{AttachmentKind::*, AttachmentSlot},
    menu::config::*,
    view::*,
    weapon::WeaponKind,
    *,
};
use macroquad::prelude::*;

// Isolated review of the real world, hero, weapon, reload, HUD and bag paths.
#[macroquad::main("Armory review")]
async fn main() {
    let out = std::env::args().nth(1).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let log = format!("{out}/errors.log");
    std::panic::set_hook(Box::new(move |e| {
        let _ = std::fs::write(&log, e.to_string());
    }));
    let hero = hero::HeroArt::load();
    let gear = gear_art::GearSprites::load();
    let weapons = weapon_art::WeaponSprites::load();
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let settings = AppSettings::default();
    let lang = localization::Language::SimplifiedChinese;
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    let z = camera.zoom;
    let cc = camera.target;
    let rt = render_target(1440, 810);
    camera.render_target = Some(rt.clone());
    pixel_text::set_raster_scale(3);
    let movie = out.contains("film");
    let mut log = String::from("gun,tick,phase,rounds,parts\n");
    for kind in WeaponKind::ALL.into_iter().skip(3) {
        if movie
            && !matches!(
                kind,
                WeaponKind::Akm | WeaponKind::Pp19Bizon | WeaponKind::S686 | WeaponKind::Groza
            )
        {
            continue;
        }
        let mut frames = movie.then(|| {
            std::io::BufWriter::new(std::fs::File::create(format!("{out}/{kind:?}.rgba")).unwrap())
        });
        let p = profile::Profile::legacy();
        let mut g = game::Game::with_tuning(arena::Map::Training, p.tuning, p.targets, p.weapons);
        let pos = g.player.pos;
        g.player.loadout = grenade::Loadout::single_weapon(kind);
        g.player.apply_active_slot(true);
        if let Some(caliber) = ammo::AmmoCaliber::for_weapon(kind) {
            g.player.inventory.clear();
            let _ = g
                .player
                .inventory
                .add_item(inventory::InvItemKind::Ammo { caliber, count: 20 });
        }
        let slot = g.player.loadout.active;
        let mut phase = 0;
        for i in 0..360 {
            let mut name = "";
            if i == 18 {
                for part in [Laser, Suppressor, Scope4, VerticalGrip, Extended, Stock] {
                    let _ = g.inv_install_attachment(slot, part);
                }
            }
            if i == 330 {
                for part in AttachmentSlot::ALL {
                    g.inv_remove_attachment(slot, part);
                }
            }
            g.update(
                1. / 60.,
                game::Controls {
                    aim_at: Some(game::AimTarget::Pointer(
                        pos + vec2(
                            if (275..330).contains(&i) || (movie && kind == WeaponKind::Groza) {
                                -152.
                            } else {
                                152.
                            },
                            -8.,
                        ),
                    )),
                    attack: i == 60,
                    attack_pressed: i == 60,
                    attack_released: i == 61,
                    reload: i == 88,
                    ..Default::default()
                },
            );
            let r = g.player.carbine.reload_progress().unwrap_or(0.);
            if phase < 4 && r >= [0.32, 0.5, 0.63, 0.75][phase] {
                name = ["released", "half", "inserting", "seated"][phase];
                phase += 1;
            }
            name = match i {
                15 => "bare",
                34 => "fitted",
                48 => "bag",
                60 => "fire",
                310 => "left",
                359 => "removed",
                _ => name,
            };
            if name.is_empty() && !(movie && i % 4 == 0) {
                continue;
            }
            log.push_str(&format!(
                "{kind:?},{i},{r:.4},{},{:?}\n",
                g.player.carbine.rounds(),
                g.player.loadout.active_attachments()
            ));
            set_camera(&camera);
            clear_background(BLACK);
            let v = arena::MapView {
                offset: pos - cc,
                rotation: 0.,
                zoom: 1.,
            };
            draw_match(
                &mut camera,
                z,
                cc,
                &hero,
                &gear,
                &mut fog,
                &g,
                &weapons,
                false,
                (None, Vec2::ZERO),
                v,
                lang,
                (false, &settings.keybinds),
                &Default::default(),
                (false, 1.),
                &mut cache,
                Default::default(),
            );
            if !movie && name == "bag" {
                set_camera(&camera);
                let mut ui = inventory_ui::InventoryUi::default();
                ui.toggle(&mut g);
                ui.update_and_draw(&mut g, &weapons, &gear, lang, vec2(-1., -1.), true);
            }
            set_default_camera();
            next_frame().await;
            let image = rt.texture.get_texture_data();
            if let Some(file) = &mut frames {
                use std::io::Write;
                if i % 4 == 0 {
                    file.write_all(&image.bytes).unwrap();
                }
            } else {
                image.export_png(&format!("{out}/{kind:?}-{name}.png"));
            }
        }
        std::fs::write(format!("{out}/trace.csv"), &log).unwrap();
    }
}
