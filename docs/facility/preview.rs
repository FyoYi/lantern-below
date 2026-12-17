use lantern_below::{
    arena::*, game::Game, gear_art::GearSprites, hero::HeroArt, localization::Language,
    profile::Profile, view::*, weapon_art::WeaponSprites,
};
use macroquad::prelude::*;
#[macroquad::main("Preview")]
async fn main() {
    let hero = HeroArt::load();
    let weapons = WeaponSprites::load();
    let gear = GearSprites::load();
    let mut fog = FogRenderer::new();
    let mut cache = MinimapCache::new();
    let mut camera = Camera2D::from_display_rect(Rect::new(0., 0., 480., 270.));
    let target = render_target(1440, 810);
    camera.render_target = Some(target.clone());
    let zoom = camera.zoom;
    lantern_below::pixel_text::set_raster_scale(3);
    // Reset the offscreen graphics context between batches to bound the atlas lifetime.
    let details = std::env::args().any(|a| a == "--details");
    let mut second_batch = false;
    for (i, name, x, y) in [
        (0, "armory", 0, 0),
        (0, "racks", 13, 4),
        (0, "after-wait", 0, 0),
        (1, "classic", 34, 6),
        (1, "classic-hit", 29, 10),
        (5, "armor", 0, 0),
        (5, "armor-watch", 0, 0),
        (5, "armor-respawn", 0, 0),
        (5, "armor-hidden", 0, 0),
        (5, "armor-broken", 0, 0),
        (1, "range", 0, 0),
        (1, "impact", 31, 19),
        (2, "acoustic", 0, 0),
        (3, "arena", 0, 0),
        (4, "lab", 32, 37),
        (4, "blast", 37, 36),
        (1, "map", 0, 0),
        (0, "terminal", 0, 0),
        (1, "rail", 36, 15),
        (1, "lane", 24, 33),
        (0, "window", 21, 4),
        (3, "cover", 11, 36),
        (0, "shell", 3, 2),
        (1, "distance", 24, 24),
        (1, "longshot", 24, 15),
    ] {
        second_batch |= name == "terminal";
        if second_batch != details {
            continue;
        }
        let p = Profile::factory();
        let map = if i == 5 {
            use lantern_below::editor::{
                MatchRules, Role, Slot,
                board::{Board, CellKind},
            };
            let mut setup = lantern_below::editor::combat::facility::setup();
            setup.board = Board::blank_with_side(20);
            setup.slots.fill(Slot::empty(IVec2::ZERO));
            for j in 0..2 {
                setup.slots[j].role = Role::Human;
                setup.slots[j].tile = ivec2(8 + 4 * j as i32, 10);
            }
            if name == "armor-watch" {
                setup.config.mode = lantern_below::editor::MatchMode::Elimination;
            }
            setup.rules = MatchRules::legacy(&setup.slots, setup.config);
            setup.fog_of_war = true;
            if name == "armor-hidden" {
                for y in 8..13 {
                    setup.board.set_cell(ivec2(10, y), CellKind::StoneHigh);
                }
            }
            Map::Skirmish(setup)
        } else {
            Map::Training
        };
        let mut g = Game::with_tuning(map, p.tuning, p.targets, p.weapons);
        if i == 5 {
            use lantern_below::armor::{ArmorLevel, ArmorState};
            let mut vest = ArmorState::from_level(ArmorLevel::Lv2);
            vest.durability_units /= 2;
            g.inv_equip_armor(vest);
            let f = g.battle.as_mut().unwrap().fighters[1].as_mut().unwrap();
            f.armor = ArmorState::from_level(ArmorLevel::Lv3);
            f.armor.durability_units = f.armor.durability_units * 3 / 4;
            if name == "armor-broken" {
                f.armor
                    .absorb(1_000_000, lantern_below::armor::DamageSource::Bullet);
                g.inv_take_armor();
            }
        } else {
            g.teleport(i);
        }
        if name == "after-wait" {
            for _ in 0..1800 {
                g.update(1. / 60., Default::default());
            }
        }

        if x != 0 {
            g.player.pos = vec2(x as f32 + 0.5, y as f32 + 0.5) * 32.;
        }
        if name == "classic" {
            g.player.pos.y -= 10.;
        }
        if name == "cover" {
            g.exercise_action(3);
        }
        if name == "map" {
            g.exercise_action(6);
        }
        g.player.aim = if i == 5 {
            Vec2::X
        } else if i == 3 {
            Vec2::Y
        } else {
            -Vec2::Y
        };
        for _ in 0..5 {
            g.advance_frame(1. / 60., Default::default(), |_| {});
        }
        if matches!(name, "impact" | "classic-hit") {
            let target = if name == "impact" {
                vec2(976., 548.)
            } else {
                g.drill().unwrap().plates[0].pos - Vec2::Y * 12.
            };
            g.update(
                1. / 60.,
                lantern_below::game::Controls {
                    attack: true,
                    attack_pressed: true,
                    aim_at: Some(lantern_below::game::AimTarget::World(target)),
                    ..Default::default()
                },
            );
            for _ in 0..6 {
                g.update(1. / 60., Default::default());
            }
        }
        if name == "longshot" {
            let target = vec2(784., 68.);
            g.update(
                1. / 60.,
                lantern_below::game::Controls {
                    attack: true,
                    attack_pressed: true,
                    aim_at: Some(lantern_below::game::AimTarget::World(target)),
                    ..Default::default()
                },
            );
            for _ in 0..24 {
                g.update(1. / 60., Default::default());
            }
        }
        if matches!(name, "armor-watch" | "armor-respawn") {
            g.battle.as_mut().unwrap().fighters[0].as_mut().unwrap().hp = 0.;
            g.player.health = 0;
            g.refresh_fog();
        }
        let view = MapView::follow(g.map, g.camera_subject()).pixel_aligned();
        draw_match(
            &mut camera,
            zoom,
            vec2(240., 135.),
            &hero,
            &gear,
            &mut fog,
            &g,
            &weapons,
            false,
            (
                (!matches!(name, "map" | "terminal")).then_some(vec2(206., 96.)),
                vec2(12., 12.),
            ),
            view,
            Language::SimplifiedChinese,
            (matches!(name, "map" | "terminal"), &Default::default()),
            &Default::default(),
            (false, 0.),
            &mut cache,
            Default::default(),
        );
        set_default_camera();
        target
            .texture
            .get_texture_data()
            .export_png(&format!("docs/facility/{name}.png"));
    }
}
