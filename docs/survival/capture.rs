use lantern_below::{
    arena::{Map, MapView},
    editor::{
        board::center,
        combat::{DropItem, SpawnChoice, survival},
    },
    game::{Game, Phase},
    grenade::SlotItem,
    localization::Language,
    menu::{FrameMenuContext, MenuSystem, config::AppSettings},
    profile::Profile,
    view,
    weapon::WeaponKind,
};
use macroquad::prelude::*;
#[macroquad::main("proof")]
async fn main() {
    let lang = Language::SimplifiedChinese;
    let p = Profile::legacy();
    let hero = lantern_below::hero::HeroArt::load();
    let gear = lantern_below::gear_art::GearSprites::load();
    let weapons = lantern_below::weapon_art::WeaponSprites::load();
    let mut fog = view::FogRenderer::new();
    let mut cache = view::MinimapCache::new();
    let mut cam = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    let zoom = cam.zoom;
    let mid = cam.target;
    let rt = render_target(1440, 810);
    cam.render_target = Some(rt.clone());
    lantern_below::pixel_text::set_raster_scale(3);
    let mut settings = AppSettings::default();
    settings.language = lang;
    let mut menu = MenuSystem::new();
    let Map::Skirmish(mut s) = survival::solo() else {
        panic!()
    };
    s.seed = 137;
    let mut g = Box::new(Game::with_tuning(
        Map::Skirmish(s),
        p.tuning,
        p.targets,
        p.weapons.clone(),
    ));
    let b = g.battle.as_mut().unwrap();
    let (gun,ammo,k)=b.drops.chunks_exact(5).filter(|ds|matches!(ds[0].item,DropItem::Slot(e) if e.item==SlotItem::Weapon(WeaponKind::Carbine))).flat_map(|ds|b.spawn_points.iter().enumerate().map(move |(k,&p)|(ds[0].pos,ds[1].pos,k,center(p).distance(ds[0].pos)))).min_by(|a,b|a.3.total_cmp(&b.3)).map(|(a,b,k,_)|(a,b,k)).unwrap();
    b.set_human_spawn_choice(SpawnChoice::Point(k));
    let frames = std::env::var_os("VALLEY_CAPTURE");
    let names: &[&str] = if frames.is_some() {
        &["watch", "switch", "return", "taken"]
    } else {
        &[
            "deploy",
            "empty",
            "menu",
            "house",
            "inventory",
            "map",
            "storm",
            "end",
            "win",
            "occupied",
        ]
    };
    for &name in names {
        if frames.is_some() && std::env::var("VALLEY_FRAME").is_ok_and(|f| f != name) {
            continue;
        }
        if let Some(dir) = &frames {
            use lantern_below::{
                editor::combat::GroundDrop,
                grenade::Loadout,
                net::protocol::{WorldSnapshot, decode_packet},
            };
            let bytes =
                std::fs::read(std::path::Path::new(dir).join(format!("{name}.bin"))).unwrap();
            let (seed, snap): (u64, WorldSnapshot) = decode_packet(&bytes).unwrap();
            let mut setup = s;
            setup.seed = seed;
            setup.fog_of_war = false;
            // Empty local seat, followed by the two human seats in their wire order.
            setup.slots[1] = s.slots[0];
            setup.slots[2] = s.slots[0];
            g = Box::new(Game::with_tuning(
                Map::Skirmish(setup),
                p.tuning,
                p.targets,
                p.weapons.clone(),
            ));
            let b = g.battle.as_mut().unwrap();
            b.prep_timer = snap.prep_timer;
            b.time = snap.time;
            g.time = snap.time;
            g.phase = Phase::Fighting;
            b.fighters[0].as_mut().unwrap().hp = 0.;
            for f in &snap.fighters {
                let i = f.slot as usize + 1;
                b.slot_names[i] = Some(format!("P{}", f.slot + 1));
                let actor = b.fighters[i].as_mut().unwrap();
                actor.hp = f.hp;
                actor.pos = vec2(f.x, f.y);
                actor.facing = vec2(f.aim_x, f.aim_y);
                if let Some(SlotItem::Weapon(w)) = f.held {
                    actor.loadout = Loadout::single_weapon(w);
                }
            }
            if snap.observing == Some(1) {
                b.next_observer();
            }
            assert_eq!(
                b.observed().unwrap().0,
                usize::from(snap.observing.unwrap()) + 1
            );
            b.drops = snap
                .drops
                .iter()
                .map(|d| GroundDrop {
                    landing: None,
                    death: None,
                    id: d.id,
                    pos: vec2(d.x, d.y),
                    origin: vec2(d.x, d.y),
                    item: d.to_item(),
                    ttl: d.ttl,
                    age: d.age,
                })
                .collect();
            println!(
                "udp frame {name} tick={} target={:?} ids={:?}",
                snap.tick,
                snap.observing,
                b.drops.iter().map(|d| (d.id, d.pos)).collect::<Vec<_>>()
            );
        }
        if matches!(name, "win" | "occupied") {
            let mut fixture = s;
            fixture.seed = 541;
            if name == "occupied" {
                fixture.slots[1] = fixture.slots[0];
            }
            g = Box::new(Game::with_tuning(
                Map::Skirmish(fixture),
                p.tuning,
                p.targets,
                p.weapons.clone(),
            ));
            let b = g.battle.as_mut().unwrap();
            b.set_slot_spawn_choice(0, SpawnChoice::Point(8));
            b.request_slot_respawn(0);
            if name == "win" {
                let focus = b.survival.as_ref().unwrap().focus;
                g.update_step(1. / 60., Default::default(), false, false);
                g.player.pos = focus;
                let b = g.battle.as_mut().unwrap();
                b.fighters[0].as_mut().unwrap().pos = focus;
                b.time = 481.9;
                for _ in 0..12 {
                    g.update_step(1. / 60., Default::default(), false, false);
                }
                assert!(g.phase == Phase::Won);
            } else {
                b.set_slot_spawn_choice(1, SpawnChoice::Point(14));
                b.prep_timer = 12.;
            }
        }
        if name == "empty" {
            g.battle.as_mut().unwrap().request_human_respawn();
            g.update_step(1. / 60., Default::default(), false, true);
        }
        if name == "house" || name == "inventory" {
            let at = if name == "house" { gun } else { ammo };
            g.player.pos = at;
            g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().pos = at;
            if name == "inventory" {
                g.pick_up_skirmish_item();
            }
            g.refresh_fog();
        }
        if name == "house" {
            g.pick_up_skirmish_item();
        }
        if name == "map" {
            g.battle.as_mut().unwrap().time = 265.;
        }
        if matches!(name, "inventory" | "house") {
            for _ in 0..30 {
                g.update_step(1. / 60., Default::default(), false, false);
            }
            g.refresh_fog();
        }
        if name == "storm" || name == "end" {
            g.battle.as_mut().unwrap().time = 455.;
            for _ in 0..if name == "end" { 320 } else { 61 } {
                g.update_step(1. / 60., Default::default(), false, false);
            }
            g.refresh_fog();
        }
        if frames.is_some() {
            g.refresh_fog();
            // Prime numeric glyphs before the first frame of an isolated replay.
            set_camera(&cam);
            lantern_below::pixel_text::label("0123456789/", 0., 0., 1., WHITE);
            set_default_camera();
        }
        let mv = MapView::follow(g.map, g.camera_subject());
        if name == "menu" {
            cam.target = g.camera_subject();
            set_camera(&cam);
            view::draw_world(
                &g,
                &hero,
                &weapons,
                &gear,
                mv.visible(),
                lang,
                &mut fog,
                true,
            );
            cam.target = mid;
            set_camera(&cam);
            menu.draw_and_update(
                FrameMenuContext {
                    dt: 1.,
                    pointer: vec2(242., 78.),
                    esc_allowed: false,
                    weapons: &weapons,
                    gear: &gear,
                    tuning: &p.tuning,
                    profiles: &p.weapons,
                    stats: Default::default(),
                },
                &mut settings,
            );
        } else {
            view::draw_match(
                &mut cam,
                zoom,
                mid,
                &hero,
                &gear,
                &mut fog,
                &g,
                &weapons,
                false,
                (None, Vec2::ZERO),
                mv,
                lang,
                (name == "map", &settings.keybinds),
                &Default::default(),
                (false, 1.),
                &mut cache,
                Default::default(),
            );
            if name == "inventory" {
                let mut ui = lantern_below::inventory_ui::InventoryUi::default();
                ui.open = true;
                ui.update_and_draw(&mut g, &weapons, &gear, lang, Vec2::ZERO, true);
            }
        }
        set_default_camera();
        rt.texture
            .get_texture_data()
            .export_png(&format!("docs/survival/{name}.png"));
        println!(
            "{name} lost={} hp={}",
            g.phase == Phase::Lost,
            g.player.health
        );
        next_frame().await;
    }
}
