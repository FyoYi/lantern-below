use lantern_below::{
    editor::{
        board::*,
        combat::{guards, survival},
    },
    menu::config::*,
    view::*,
    *,
};
use macroquad::prelude::*;
#[macroquad::main("Lantern review 24")]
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
    let m = guards::Member {
        pack: 3,
        armor: 3,
        meds: [3, 1, 1],
        throws: [1, 2, 1],
        ..Default::default()
    };
    profile::set_local(vec![guards::Post {
        name: String::new(),
        zone: false,
        spread: false,
        cycle: false,
        radius: 5,
        count: 1,
        members: vec![m],
        points: vec![[38, 12], [45, 12]],
    }]);
    let p = profile::Profile::legacy();
    let mut g = game::Game::with_tuning(survival::solo(), p.tuning, p.targets, p.weapons);
    g.dev_overlay.disable_player_fog = true;
    let b = g.battle.as_mut().unwrap();
    b.update_step(None, 21., false);
    let pos = center(ivec2(38, 12));
    let me = pos + vec2(23., 0.);
    g.player.pos = me;
    b.fighters[0].as_mut().unwrap().pos = me;
    let f = b.fighters[guards::FIRST].as_mut().unwrap();
    f.pos = pos;
    f.hp = 1.;
    f.inventory.add_item(inventory::InvItemKind::Attachment(
        attachments::AttachmentKind::MuzzleBrake,
    ));
    b.player_hit(guards::FIRST, 500, armor::DamageSource::Bullet);
    let items: Vec<_> = b
        .drops
        .iter()
        .filter(|d| d.death.is_some())
        .map(|d| (d.id, d.item))
        .collect();
    assert!(items.len() >= 6, "{:?}", items);
    g.player.inventory.clear();
    g.player
        .inventory
        .equip_backpack(inventory::BackpackKind::Lv2);
    g.player.loadout = grenade::Loadout::single_weapon(weapon::WeaponKind::Carbine);
    g.player.apply_active_slot(true);
    let mut old = armor::ArmorState::from_level(armor::ArmorLevel::Lv1);
    old.durability_units = 7312;
    g.inv_equip_armor(old);
    let mut ui = inventory_ui::InventoryUi::default();
    ui.toggle(&mut g);
    for (name, scale) in [
        ("原尺寸", 1),
        ("放大", 12),
        ("河谷现场", 3),
        ("开箱换装前", 3),
        ("自动换装后", 3),
    ] {
        let icon = scale != 3;
        let (w, h) = if icon { (40, 32) } else { (480, 270) };
        let rt = render_target(w * scale, h * scale);
        let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., w as f32, h as f32));
        camera.render_target = Some(rt.clone());
        pixel_text::set_raster_scale(scale);
        set_camera(&camera);
        clear_background(color_u8!(79, 104, 75, 255));
        if icon {
            draw_loot_cache(vec2(20., 21.), true);
        } else {
            if name == "自动换装后" {
                use editor::combat::DropItem::*;
                for &(id, item) in &items {
                    if matches!(
                        item,
                        Armor(_)
                            | Attachment(_)
                            | Slot(grenade::SlotEntry {
                                item: grenade::SlotItem::Throwable(_),
                                ..
                            })
                    ) {
                        g.inv_quick_move_vicinity(game::VicinityRef::SkirmishDrop(id));
                    }
                }
                assert!(g.player.armor.level > old.level);
                // Replaced Lv1 armor is cleanly returned to chest/ground instead of occupying bag weight.
                assert!(
                    g.battle
                        .as_ref()
                        .unwrap()
                        .drops
                        .iter()
                        .any(|d| d.item == editor::combat::DropItem::Armor(old))
                );
            }
            let z = camera.zoom;
            let cc = camera.target;
            let v = arena::MapView {
                offset: pos - cc,
                rotation: 0.,
                zoom: 1.,
            };
            menu::widgets::set_hud_overlay_state(name != "河谷现场", false);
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
            if name != "河谷现场" {
                ui.update_and_draw(&mut g, &weapons, &gear, lang, Vec2::ZERO, true);
            }
        }
        set_default_camera();
        next_frame().await;
        rt.texture
            .get_texture_data()
            .export_png(&format!("{out}/{name}.png"));
    }
}
