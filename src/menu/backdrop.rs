use crate::arena::{HEIGHT, Map, MapView, WIDTH, clamp_camera_axis};
use crate::armor::ArmorLevel;
use crate::editor::{
    MatchConfig, MatchMode, MatchRules, PlayMode, Role, Setup, Slot, TeamPreset,
    board::{Board, MAX_SLOTS},
    combat::{Level, default_crate_pool, tactical_spawn_count},
};
use crate::game::{Controls, Game, Phase};
use crate::gear_art::GearSprites;
use crate::grenade::GrenadeKind;
use crate::gun_settings::Tuning;
use crate::hero::HeroArt;
use crate::localization::Language;
use crate::menu::widgets::draw_lantern_embers;
use crate::training::TargetSettings;
use crate::view::{self, FogRenderer};
use crate::weapon::WeaponKind;
use crate::weapon_art::WeaponSprites;
use crate::weapon_settings::WeaponProfiles;
use macroquad::prelude::*;

const BLUR_W: f32 = WIDTH;
const BLUR_H: f32 = HEIGHT;

const BLUR_VERTEX: &str = r#"#version 100
precision mediump float;
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying mediump vec2 uv;
varying lowp vec4 color;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

const BLUR_H_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying mediump vec2 uv;
varying lowp vec4 color;

uniform sampler2D Texture;

void main() {
    float dx = 0.85 / 480.0;
    vec4 sum = texture2D(Texture, clamp(uv, 0.002, 0.998)) * 0.227027;
    sum += texture2D(Texture, clamp(uv + vec2(dx * 1.0, 0.0), 0.002, 0.998)) * 0.194595;
    sum += texture2D(Texture, clamp(uv - vec2(dx * 1.0, 0.0), 0.002, 0.998)) * 0.194595;
    sum += texture2D(Texture, clamp(uv + vec2(dx * 2.0, 0.0), 0.002, 0.998)) * 0.121622;
    sum += texture2D(Texture, clamp(uv - vec2(dx * 2.0, 0.0), 0.002, 0.998)) * 0.121622;
    sum += texture2D(Texture, clamp(uv + vec2(dx * 3.0, 0.0), 0.002, 0.998)) * 0.054054;
    sum += texture2D(Texture, clamp(uv - vec2(dx * 3.0, 0.0), 0.002, 0.998)) * 0.054054;
    sum += texture2D(Texture, clamp(uv + vec2(dx * 4.0, 0.0), 0.002, 0.998)) * 0.016216;
    sum += texture2D(Texture, clamp(uv - vec2(dx * 4.0, 0.0), 0.002, 0.998)) * 0.016216;
    gl_FragColor = vec4(sum.rgb, 1.0) * color;
}"#;

const FROSTED_V_FRAGMENT: &str = r#"#version 100
precision mediump float;
varying mediump vec2 uv;
varying lowp vec4 color;

uniform sampler2D Texture;

void main() {
    float dy = 0.85 / 270.0;
    vec4 sum = texture2D(Texture, clamp(uv, 0.002, 0.998)) * 0.227027;
    sum += texture2D(Texture, clamp(uv + vec2(0.0, dy * 1.0), 0.002, 0.998)) * 0.194595;
    sum += texture2D(Texture, clamp(uv - vec2(0.0, dy * 1.0), 0.002, 0.998)) * 0.194595;
    sum += texture2D(Texture, clamp(uv + vec2(0.0, dy * 2.0), 0.002, 0.998)) * 0.121622;
    sum += texture2D(Texture, clamp(uv - vec2(0.0, dy * 2.0), 0.002, 0.998)) * 0.121622;
    sum += texture2D(Texture, clamp(uv + vec2(0.0, dy * 3.0), 0.002, 0.998)) * 0.054054;
    sum += texture2D(Texture, clamp(uv - vec2(0.0, dy * 3.0), 0.002, 0.998)) * 0.054054;
    sum += texture2D(Texture, clamp(uv + vec2(0.0, dy * 4.0), 0.002, 0.998)) * 0.016216;
    sum += texture2D(Texture, clamp(uv - vec2(0.0, dy * 4.0), 0.002, 0.998)) * 0.016216;

    // Clean light frosted-glass tint, minimal etched-glass grain, and symmetric vignette
    float grain = fract(sin(dot(uv * vec2(480.0, 270.0), vec2(12.9898, 78.233))) * 43758.5453);
    vec3 frosted = mix(sum.rgb, vec3(0.05, 0.08, 0.13), 0.10) + (grain - 0.5) * 0.008;
    vec2 centered = uv - vec2(0.5, 0.5);
    float vig = dot(centered, centered) * 0.42;
    frosted *= clamp(1.0 - vig, 0.62, 1.0);
    gl_FragColor = vec4(frosted, 1.0) * color;
}"#;

pub struct MenuBackdrop {
    seed: u64,
    game: Game,
    camera_pos: Vec2,
    elapsed: f32,
    scene_rt: RenderTarget,
    blur_rt: RenderTarget,
    blur_h: Option<Material>,
    frosted_v: Option<Material>,
}

impl MenuBackdrop {
    pub fn new(
        seed: u64,
        tuning: Tuning,
        targets: TargetSettings,
        profiles: &WeaponProfiles,
    ) -> Self {
        let scene_rt = render_target(WIDTH as u32, HEIGHT as u32);
        scene_rt.texture.set_filter(FilterMode::Linear);
        let blur_rt = render_target(BLUR_W as u32, BLUR_H as u32);
        blur_rt.texture.set_filter(FilterMode::Linear);

        let blur_h = load_material(
            ShaderSource::Glsl {
                vertex: BLUR_VERTEX,
                fragment: BLUR_H_FRAGMENT,
            },
            MaterialParams::default(),
        )
        .ok();
        let frosted_v = load_material(
            ShaderSource::Glsl {
                vertex: BLUR_VERTEX,
                fragment: FROSTED_V_FRAGMENT,
            },
            MaterialParams::default(),
        )
        .ok();

        let (game, camera_pos) = spawn_demo_game(seed, tuning, targets, profiles);
        Self {
            seed,
            game,
            camera_pos,
            elapsed: 0.0,
            scene_rt,
            blur_rt,
            blur_h,
            frosted_v,
        }
    }

    pub fn update(
        &mut self,
        dt: f32,
        tuning: Tuning,
        targets: TargetSettings,
        profiles: &WeaponProfiles,
    ) {
        let step_dt = dt.clamp(0.0, 0.05);
        self.elapsed += step_dt;
        self.game.update(step_dt, Controls::default());
        self.game.sounds.clear();

        if matches!(self.game.phase, Phase::Won | Phase::Lost) || self.elapsed > 95.0 {
            self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let (next_game, next_cam) = spawn_demo_game(self.seed, tuning, targets, profiles);
            self.game = next_game;
            self.camera_pos = next_cam;
            self.elapsed = 0.0;
            return;
        }

        if let Some(target) = self.focus_target() {
            let blend = 1.0 - (-1.6 * step_dt).exp();
            self.camera_pos = self.camera_pos.lerp(target, blend);
        }
    }

    fn focus_target(&self) -> Option<Vec2> {
        let b = self.game.battle.as_ref()?;
        let mut best_pair: Option<(f32, Vec2)> = None;
        let mut sum = Vec2::ZERO;
        let mut count = 0usize;
        for (i, slot) in b.fighters.iter().enumerate() {
            let Some(fi) = slot.as_ref().filter(|f| f.hp > 0.0) else {
                continue;
            };
            sum += fi.pos;
            count += 1;
            let ti = b.team_of(i);
            for (j, other_slot) in b.fighters.iter().enumerate().skip(i + 1) {
                let Some(fj) = other_slot.as_ref().filter(|f| f.hp > 0.0) else {
                    continue;
                };
                if b.team_of(j) == ti {
                    continue;
                }
                let d2 = fi.pos.distance_squared(fj.pos);
                let mid = (fi.pos + fj.pos) * 0.5;
                if best_pair.is_none_or(|(best_d2, _)| d2 < best_d2) {
                    best_pair = Some((d2, mid));
                }
            }
        }
        best_pair.map(|(_, mid)| mid).or_else(|| {
            if count > 0 {
                Some(sum / count as f32)
            } else {
                Some(Vec2::splat(b.board.size() * 0.5))
            }
        })
    }

    pub fn draw(
        &mut self,
        canvas_camera: &Camera2D,
        hero: &HeroArt,
        weapons: &WeaponSprites,
        gear: &GearSprites,
        language: Language,
        fog_renderer: &mut FogRenderer,
    ) {
        let world_size = self
            .game
            .battle
            .as_ref()
            .map_or(WIDTH, |b| b.board.size());
        let world_view = MapView {
            offset: vec2(
                clamp_camera_axis(self.camera_pos.x - WIDTH * 0.5, world_size, WIDTH),
                clamp_camera_axis(self.camera_pos.y - HEIGHT * 0.5, world_size, HEIGHT),
            ),
            rotation: 0.0,
            zoom: 1.0,
        };

        // Pass 0: Render crisp un-fogged simulated battle world into scene_rt
        let mut scene_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        scene_cam.target = vec2(WIDTH * 0.5, HEIGHT * 0.5) + world_view.offset;
        scene_cam.render_target = Some(self.scene_rt.clone());
        set_camera(&scene_cam);
        view::draw_world(
            &self.game,
            hero,
            weapons,
            gear,
            world_view.visible(),
            language,
            fog_renderer,
            true,
        );

        // Pass 1: Horizontal Gaussian downsample pass into blur_rt
        let mut blur_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, BLUR_W, BLUR_H));
        blur_cam.render_target = Some(self.blur_rt.clone());
        set_camera(&blur_cam);
        clear_background(color_u8!(7, 10, 17, 255));
        if let Some(mat) = &self.blur_h {
            gl_use_material(mat);
        }
        draw_texture_ex(
            &self.scene_rt.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(BLUR_W, BLUR_H)),
                flip_y: true,
                ..Default::default()
            },
        );
        gl_use_default_material();

        // Pass 2: Vertical Gaussian + frosted-glass grain/tint/vignette onto canvas_camera
        set_camera(canvas_camera);
        clear_background(color_u8!(7, 10, 17, 255));
        if let Some(mat) = &self.frosted_v {
            gl_use_material(mat);
        }
        draw_texture_ex(
            &self.blur_rt.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(WIDTH, HEIGHT)),
                flip_y: true,
                ..Default::default()
            },
        );
        gl_use_default_material();

        // Subtle atmospheric lantern motes over the frosted backdrop
        draw_lantern_embers(get_time() as f32);
    }
}

fn spawn_demo_game(
    seed: u64,
    tuning: Tuning,
    targets: TargetSettings,
    profiles: &WeaponProfiles,
) -> (Game, Vec2) {
    let count = 8usize;
    let (board, spawns) = Board::generate_level(seed, count);
    let mut slots: [Slot; MAX_SLOTS] =
        std::array::from_fn(|i| Slot::empty(spawns[i % spawns.len()]));
    let authors = crate::bots::list_packages();
    let fallback_levels = [Level::Hard, Level::Medium, Level::Hard];
    for (i, &tile) in spawns.iter().take(count).enumerate() {
        let role = if !authors.is_empty() {
            Role::Author(authors[(i + (seed as usize)) % authors.len()])
        } else {
            Role::Bot(fallback_levels[i % fallback_levels.len()])
        };
        slots[i] = Slot {
            role,
            weapon: WeaponKind::Carbine,
            tile,
            armor: ArmorLevel::None,
        };
    }
    let config = MatchConfig {
        mode: MatchMode::LoadoutDeathmatch,
        target_kills: 80,
        crate_interval: 18,
        crate_count: 2,
        crate_pool: default_crate_pool(),
    };
    let mut rules = MatchRules {
        play_mode: PlayMode::TeamDeathmatch,
        team_preset: TeamPreset::Squad,
        teams: [0; MAX_SLOTS],
        zone_count: 1,
        human_throwable: GrenadeKind::Frag,
        spawn_point_count: tactical_spawn_count(count) as u8,
    };
    rules.apply_preset(&slots);
    let setup = Setup {
        seed,
        board,
        slots,
        fog_of_war: true,
        config,
        rules,
    };
    let mut game = Game::with_tuning(Map::Skirmish(setup), tuning, targets, profiles.clone());
    if let Some(b) = &mut game.battle {
        b.prep_timer = 0.0;
    }
    for _ in 0..55 {
        game.update(1.0 / 30.0, Controls::default());
    }
    game.sounds.clear();
    let center_pos = Vec2::splat(setup.board.size() * 0.5);
    (game, center_pos)
}
